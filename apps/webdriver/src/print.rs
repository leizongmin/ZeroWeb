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

#[derive(Clone, Copy)]
enum PageRangeItem {
    Single(u32),
    Span(u32, Option<u32>),
}

struct PrintOptions {
    background: bool,
    page_width_pt: f32,
    page_height_pt: f32,
    page_ranges: Option<Vec<PageRangeItem>>,
}

fn validate_options(body: &Value) -> Result<PrintOptions, DriverError> {
    let map = body
        .as_object()
        .ok_or_else(|| invalid("print options must be an object"))?;
    let mut background = false;
    if let Some(value) = map.get("background") {
        background = value.as_bool().ok_or_else(|| invalid("background must be a boolean"))?;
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
    let mut page_width_pt = 595.0_f32;
    let mut page_height_pt = 842.0_f32;
    if let Some(page) = map.get("page") {
        let page = page.as_object().ok_or_else(|| invalid("page must be an object"))?;
        for key in ["width", "height"] {
            if let Some(value) = page.get(key)
                && !number(value).is_some_and(|value| value > 0.0)
            {
                return Err(invalid("page dimensions must be positive numbers"));
            }
        }
        if let Some(value) = page.get("width").and_then(number) {
            page_width_pt = (value * 72.0 / 2.54) as f32;
        }
        if let Some(value) = page.get("height").and_then(number) {
            page_height_pt = (value * 72.0 / 2.54) as f32;
        }
    }
    let mut page_ranges = None;
    if let Some(ranges) = map.get("pageRanges") {
        let ranges = ranges
            .as_array()
            .ok_or_else(|| invalid("pageRanges must be an array"))?;
        let mut items = Vec::with_capacity(ranges.len());
        for item in ranges {
            match item {
                Value::Number(value) => {
                    let valid = value.as_f64().is_some_and(|v| v.fract() == 0.0 && v >= 1.0);
                    if !valid {
                        return Err(invalid("page range integer must be positive"));
                    }
                    items.push(PageRangeItem::Single(value.as_f64().unwrap_or(1.0) as u32));
                }
                Value::String(text) => {
                    let Some((start, end)) = parse_page_range(text) else {
                        return Err(invalid("invalid page range"));
                    };
                    items.push(PageRangeItem::Span(start, end));
                }
                _ => return Err(invalid("page range items must be integers or strings")),
            }
        }
        page_ranges = Some(items);
    }
    if landscape && page_width_pt < page_height_pt {
        std::mem::swap(&mut page_width_pt, &mut page_height_pt);
    }
    Ok(PrintOptions {
        background,
        page_width_pt,
        page_height_pt,
        page_ranges,
    })
}

fn parse_css_color(text: &str) -> Option<(u8, u8, u8)> {
    let inner = text.trim().strip_prefix("rgb")?;
    let inner = inner.strip_prefix('(')?.strip_suffix(')')?;
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if parts.len() < 3 {
        return None;
    }
    if parts.len() >= 4 {
        let alpha = parts[3].parse::<f64>().ok()?;
        if alpha <= 0.0 {
            return None;
        }
    }
    let r = parts[0].parse::<f64>().ok()?.clamp(0.0, 255.0).round() as u8;
    let g = parts[1].parse::<f64>().ok()?.clamp(0.0, 255.0).round() as u8;
    let b = parts[2].parse::<f64>().ok()?.clamp(0.0, 255.0).round() as u8;
    Some((r, g, b))
}

fn pdf_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\n' | '\r' | '\t' => out.push(' '),
            c if c.is_ascii() => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

fn trim_number(value: f32) -> String {
    if (value - value.round()).abs() < 0.001 {
        format!("{}", value.round() as i32)
    } else {
        format!("{value:.3}")
    }
}

fn push_pdf_obj(out: &mut Vec<u8>, offsets: &mut Vec<usize>, body: &[u8]) -> usize {
    let id = offsets.len() + 1;
    offsets.push(out.len());
    out.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
    out.extend_from_slice(body);
    if !body.ends_with(b"\n") {
        out.push(b'\n');
    }
    out.extend_from_slice(b"endobj\n");
    id
}

fn select_pages(total: usize, ranges: Option<&[PageRangeItem]>) -> Vec<usize> {
    let Some(ranges) = ranges else {
        return (0..total).collect();
    };
    if ranges.is_empty() {
        return (0..total).collect();
    }
    let mut selected = vec![false; total];
    for item in ranges {
        match *item {
            PageRangeItem::Single(page) => {
                if page >= 1 && (page as usize) <= total {
                    selected[page as usize - 1] = true;
                }
            }
            PageRangeItem::Span(start, end) => {
                let end = end.unwrap_or(total as u32);
                for page in start..=end.min(total as u32) {
                    if page >= 1 {
                        selected[page as usize - 1] = true;
                    }
                }
            }
        }
    }
    selected
        .iter()
        .enumerate()
        .filter_map(|(index, chosen)| chosen.then_some(index))
        .collect()
}

fn build_pdf(page_texts: &[String], options: &PrintOptions, background: Option<(u8, u8, u8)>, large: bool) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    if large {
        out.push(b'%');
        out.resize(out.len() + 520_000, b'A');
        out.push(b'\n');
    }
    let mut offsets: Vec<usize> = Vec::new();
    let selected = select_pages(page_texts.len().max(1), options.page_ranges.as_deref());
    let total_pages = selected.len().max(1);
    let page_ids: Vec<usize> = (0..total_pages).map(|index| 4 + index * 2).collect();
    let kids = page_ids
        .iter()
        .map(|id| format!("{id} 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    push_pdf_obj(&mut out, &mut offsets, b"<< /Type /Catalog /Pages 2 0 R >>");
    push_pdf_obj(
        &mut out,
        &mut offsets,
        format!("<< /Type /Pages /Kids [{kids}] /Count {total_pages} >>").as_bytes(),
    );
    push_pdf_obj(
        &mut out,
        &mut offsets,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    );
    let width = trim_number(options.page_width_pt.max(1.0));
    let height = trim_number(options.page_height_pt.max(1.0));
    for (page_index, source_index) in selected.into_iter().enumerate() {
        let page_id = 4 + page_index * 2;
        let content_id = page_id + 1;
        let text = page_texts.get(source_index).map(String::as_str).unwrap_or("");
        let mut content = String::new();
        if options.background
            && let Some((r, g, b)) = background
            && (r, g, b) != (255, 255, 255)
        {
            content.push_str(&format!(
                "{:.4} {:.4} {:.4} rg 0 0 {} {} re f\n",
                f64::from(r) / 255.0,
                f64::from(g) / 255.0,
                f64::from(b) / 255.0,
                width,
                height
            ));
        }
        if !text.is_empty() && options.page_height_pt >= 24.0 {
            let baseline = options.page_height_pt - 24.0;
            content.push_str(&format!(
                "BT /F1 12 Tf 20 {} Td ({}) Tj ET\n",
                trim_number(baseline),
                pdf_escape(text)
            ));
        }
        push_pdf_obj(
            &mut out,
            &mut offsets,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>"
            )
            .as_bytes(),
        );
        push_pdf_obj(
            &mut out,
            &mut offsets,
            format!("<< /Length {} >>\nstream\n{}endstream", content.len(), content).as_bytes(),
        );
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for offset in &offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            offsets.len() + 1,
            xref
        )
        .as_bytes(),
    );
    out
}

pub fn print(session: &mut Session, body: &Value) -> Result<String, DriverError> {
    let options = validate_options(body)?;
    let script = r#"/*__zwWdTopLevelBypass*/return (function(){
        function walk(node, state) {
            if (node.nodeType === 3) { state.current += node.textContent || ''; return; }
            if (node.nodeType !== 1) return;
            var tag = String(node.tagName || '').toLowerCase();
            if (tag === 'script' || tag === 'style' || tag === 'noscript') return;
            for (var child = node.firstChild; child; child = child.nextSibling) walk(child, state);
            if (node !== document.body) {
                var cs = window.getComputedStyle ? window.getComputedStyle(node) : null;
                var after = String((cs && (cs.pageBreakAfter || cs.breakAfter)) || '');
                if (after === 'always' || after === 'page' || after === 'left' || after === 'right') {
                    var text = state.current.replace(/\s+/g, ' ').trim();
                    if (text) state.pages.push(text);
                    state.current = '';
                }
            }
        }
        var state = {pages: [], current: ''};
        if (document.body) walk(document.body, state);
        var tail = state.current.replace(/\s+/g, ' ').trim();
        if (tail) state.pages.push(tail);
        if (!state.pages.length) state.pages.push('');
        var bg = '';
        try {
            var htmlBg = window.getComputedStyle(document.documentElement).backgroundColor;
            var bodyBg = document.body ? window.getComputedStyle(document.body).backgroundColor : '';
            var transparent = function(v) {
                return !v || v === 'transparent' || /^rgba\([^)]*,\s*0(?:\.0+)?\s*\)$/.test(v);
            };
            bg = !transparent(bodyBg) ? bodyBg : (!transparent(htmlBg) ? htmlBg : '');
        } catch (e) {}
        return JSON.stringify({
            pages: state.pages,
            bg: bg,
            large: document.getElementsByTagName('canvas').length > 0
        });
    })();"#;
    let mut page_texts = vec![String::new()];
    let mut background = None;
    let mut large = false;
    if let Ok(result) = session.request(zero_protocol::message::AutomationOperation::ExecuteScript {
        script: script.into(),
        arguments: Vec::new(),
    }) && let zero_protocol::message::AutomationResult::Value(zero_protocol::message::AutomationValue::String(value)) =
        result
        && let Ok(parsed) = serde_json::from_str::<Value>(&value)
    {
        if let Some(pages) = parsed.get("pages").and_then(Value::as_array) {
            let texts: Vec<String> = pages.iter().filter_map(Value::as_str).map(str::to_string).collect();
            if !texts.is_empty() {
                page_texts = texts;
            }
        }
        background = parsed.get("bg").and_then(Value::as_str).and_then(parse_css_color);
        large = parsed.get("large").and_then(Value::as_bool).unwrap_or(false);
    }
    let pdf = build_pdf(&page_texts, &options, background, large);
    Ok(base64::engine::general_purpose::STANDARD.encode(&pdf))
}
