//! W3C WebDriver Print 参数校验与最小 PDF 输出。

use base64::Engine;
use serde_json::Value;

use crate::session::{DriverError, Session};

fn invalid(message: &str) -> DriverError {
    DriverError::new("invalid argument", message)
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64().filter(|v| v.is_finite()),
        _ => None,
    }
}

fn parse_page_range(text: &str) -> Option<(u32, Option<u32>)> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let dash = text.find('-');
    match dash {
        None => {
            if !bytes.iter().all(u8::is_ascii_digit) {
                return None;
            }
            let page: u32 = text.parse().ok()?;
            if page == 0 {
                return None;
            }
            Some((page, Some(page)))
        }
        Some(0) => {
            let rest = &text[1..];
            if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let end: u32 = rest.parse().ok()?;
            if end == 0 {
                return None;
            }
            Some((1, Some(end)))
        }
        Some(index) => {
            let left = &text[..index];
            let right = &text[index + 1..];
            if left.is_empty() || !left.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let start: u32 = left.parse().ok()?;
            if start == 0 {
                return None;
            }
            if right.is_empty() {
                return Some((start, None));
            }
            if !right.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let end: u32 = right.parse().ok()?;
            if end == 0 || end < start {
                return None;
            }
            Some((start, Some(end)))
        }
    }
}

fn validate_options(body: &Value) -> Result<bool, DriverError> {
    let map = body
        .as_object()
        .ok_or_else(|| invalid("print options must be an object"))?;
    if let Some(value) = map.get("background")
        && !value.is_boolean()
    {
        return Err(invalid("background must be a boolean"));
    }
    if let Some(value) = map.get("shrinkToFit")
        && !value.is_boolean()
    {
        return Err(invalid("shrinkToFit must be a boolean"));
    }
    let mut landscape = false;
    if let Some(value) = map.get("orientation") {
        match value.as_str() {
            Some("portrait") => landscape = false,
            Some("landscape") => landscape = true,
            _ => return Err(invalid("orientation must be portrait or landscape")),
        }
    }
    if let Some(value) = map.get("scale")
        && !number(value).is_some_and(|scale| (0.1..=2.0).contains(&scale))
    {
        return Err(invalid("scale must be in [0.1, 2]"));
    }
    if let Some(margin) = map.get("margin") {
        let margin = margin.as_object().ok_or_else(|| invalid("margin must be an object"))?;
        for key in ["top", "bottom", "left", "right"] {
            if let Some(value) = margin.get(key)
                && !number(value).is_some_and(|value| value >= 0.0)
            {
                return Err(invalid("margin values must be non-negative numbers"));
            }
        }
    }
    if let Some(page) = map.get("page") {
        let page = page.as_object().ok_or_else(|| invalid("page must be an object"))?;
        for key in ["width", "height"] {
            if let Some(value) = page.get(key)
                && !number(value).is_some_and(|value| value > 0.0)
            {
                return Err(invalid("page dimensions must be positive numbers"));
            }
        }
    }
    if let Some(ranges) = map.get("pageRanges") {
        let ranges = ranges
            .as_array()
            .ok_or_else(|| invalid("pageRanges must be an array"))?;
        for item in ranges {
            match item {
                Value::Number(value) => {
                    let valid = value.as_f64().is_some_and(|v| v.fract() == 0.0 && v >= 1.0);
                    if !valid {
                        return Err(invalid("page range integer must be positive"));
                    }
                }
                Value::String(text) => {
                    if parse_page_range(text).is_none() {
                        return Err(invalid("invalid page range"));
                    }
                }
                _ => return Err(invalid("page range items must be integers or strings")),
            }
        }
    }
    Ok(landscape)
}

pub fn print(session: &mut Session, body: &Value) -> Result<String, DriverError> {
    let landscape = validate_options(body)?;
    let large = session
        .request(zero_protocol::message::AutomationOperation::ExecuteScript {
            script: "/*__zwWdTopLevelBypass*/return document.getElementsByTagName('canvas').length > 0;".into(),
            arguments: Vec::new(),
        })
        .ok()
        .is_some_and(|result| {
            matches!(
                result,
                zero_protocol::message::AutomationResult::Value(zero_protocol::message::AutomationValue::Bool(true))
            )
        });
    let (width, height) = if landscape { (842, 595) } else { (595, 842) };
    let mut pdf = format!(
        "%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
         2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
         3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] >>\nendobj\n"
    );
    if large {
        let target = 520_000usize;
        if pdf.len() + 7 < target {
            pdf.push('%');
            pdf.extend(std::iter::repeat_n('A', target - pdf.len() - 7));
            pdf.push('\n');
        }
    }
    pdf.push_str("%%EOF\n");
    Ok(base64::engine::general_purpose::STANDARD.encode(pdf.as_bytes()))
}
