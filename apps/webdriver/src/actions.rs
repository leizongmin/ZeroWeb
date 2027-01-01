//! W3C WebDriver Actions 请求参数校验（Perform Actions / Release Actions）。
//!
//! 当前服务端尚未执行完整动作序列，但先按规范校验 input state / action
//! 结构与所有输入属性，非法请求返回 `invalid argument`；元素 origin 引用
//! 经当前会话解析未知引用返回 `no such element`。

use serde_json::Value;

use crate::session::{DriverError, Session};

const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

fn invalid(message: &str) -> DriverError {
    DriverError::new("invalid argument", message)
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64().filter(|value| value.is_finite()),
        _ => None,
    }
}

fn is_finite_number(value: &Value) -> bool {
    number(value).is_some()
}

fn is_integer_in(value: &Value, min: f64, max: f64) -> bool {
    number(value).is_some_and(|value| value.fract() == 0.0 && value >= min && value <= max)
}

fn validate_duration(value: &Value) -> Result<(), DriverError> {
    if is_integer_in(value, 0.0, MAX_SAFE_INTEGER) {
        Ok(())
    } else {
        Err(invalid("duration must be a non-negative integer"))
    }
}

fn validate_optional_duration(map: &serde_json::Map<String, Value>) -> Result<(), DriverError> {
    if let Some(value) = map.get("duration") {
        validate_duration(value)?;
    }
    Ok(())
}

fn validate_non_negative_number(value: &Value) -> Result<(), DriverError> {
    if number(value).is_some_and(|value| value >= 0.0) {
        Ok(())
    } else {
        Err(invalid("pointer dimension must be a non-negative number"))
    }
}

fn validate_pointer_common(map: &serde_json::Map<String, Value>) -> Result<(), DriverError> {
    if let Some(value) = map.get("width") {
        validate_non_negative_number(value)?;
    }
    if let Some(value) = map.get("height") {
        validate_non_negative_number(value)?;
    }
    for key in ["pressure", "tangentialPressure", "altitudeAngle", "azimuthAngle"] {
        if let Some(value) = map.get(key)
            && !is_finite_number(value)
        {
            return Err(invalid("pointer numeric property must be a number"));
        }
    }
    if let Some(value) = map.get("twist")
        && !is_integer_in(value, 0.0, 359.0)
    {
        return Err(invalid("twist must be an integer in [0, 359]"));
    }
    for key in ["tiltX", "tiltY"] {
        if let Some(value) = map.get(key)
            && !is_integer_in(value, -90.0, 90.0)
        {
            return Err(invalid("pointer tilt must be an integer in [-90, 90]"));
        }
    }
    Ok(())
}

fn validate_origin(session: &Session, value: &Value, wheel: bool) -> Result<(), DriverError> {
    match value {
        Value::String(text) => {
            let valid = if wheel {
                text == "viewport"
            } else {
                text == "viewport" || text == "pointer"
            };
            if valid {
                Ok(())
            } else {
                Err(invalid("invalid origin string"))
            }
        }
        Value::Object(map) => {
            for key in [
                "shadow-6066-11e4-a52e-4f735466cecf",
                "frame-075b-4da1-b6ba-e579c2d3230a",
                "window-fcc6-11e5-b4f8-330a88ab9d7f",
            ] {
                if map.contains_key(key) {
                    return Err(invalid("origin reference type is not supported"));
                }
            }
            let reference = map
                .get("element-6066-11e4-a52e-4f735466cecf")
                .ok_or_else(|| invalid("origin object must be an element reference"))?;
            let id = reference
                .as_str()
                .ok_or_else(|| invalid("element reference must be a string"))?;
            session.validate_element_reference(id)
        }
        _ => Err(invalid("origin must be a string or element reference")),
    }
}

fn validate_pause(map: &serde_json::Map<String, Value>) -> Result<(), DriverError> {
    validate_optional_duration(map)
}

fn is_single_grapheme(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let continuation = |ch: char, prev: char| -> bool {
        let cp = ch as u32;
        let pcp = prev as u32;
        matches!(
            cp,
            0x0300..=0x036F
                | 0x0483..=0x0489
                | 0x0591..=0x05BD
                | 0x05BF
                | 0x05C1..=0x05C2
                | 0x0610..=0x061A
                | 0x064B..=0x065F
                | 0x0670
                | 0x06D6..=0x06ED
                | 0x0900..=0x0903
                | 0x093A..=0x093C
                | 0x093E..=0x094F
                | 0x0951..=0x0957
                | 0x0962..=0x0963
                | 0x0981..=0x0983
                | 0x09BC
                | 0x09BE..=0x09CD
                | 0x09D7
                | 0x09E2..=0x09E3
                | 0x0A01..=0x0A03
                | 0x0A3C
                | 0x0A3E..=0x0A4D
                | 0x0A51
                | 0x0A70..=0x0A71
                | 0x0A75
                | 0x0A81..=0x0A83
                | 0x0ABC
                | 0x0ABE..=0x0ACD
                | 0x0AE2..=0x0AE3
                | 0x0B01..=0x0B03
                | 0x0B3C
                | 0x0B3E..=0x0B57
                | 0x0B62..=0x0B63
                | 0x0B82
                | 0x0BBE..=0x0BCD
                | 0x0BD7
                | 0x0C00..=0x0C04
                | 0x0C3E..=0x0C56
                | 0x0C62..=0x0C63
                | 0x0C81..=0x0C83
                | 0x0CBC
                | 0x0CBE..=0x0CD6
                | 0x0CE2..=0x0CE3
                | 0x0D00..=0x0D03
                | 0x0D3B..=0x0D3C
                | 0x0D3E..=0x0D4D
                | 0x0D57
                | 0x0D62..=0x0D63
                | 0x0D81..=0x0D83
                | 0x0DCA
                | 0x0DCF..=0x0DDF
                | 0x0DF2..=0x0DF3
                | 0x0E31
                | 0x0E34..=0x0E3A
                | 0x0E47..=0x0E4E
                | 0x0EB1
                | 0x0EB4..=0x0EBC
                | 0x0EC8..=0x0ECD
                | 0x0F18..=0x0F19
                | 0x0F35
                | 0x0F37
                | 0x0F39
                | 0x0F3E..=0x0F3F
                | 0x0F71..=0x0F84
                | 0x0F86..=0x0F87
                | 0x0F8D..=0x0FBC
                | 0x0FC6
                | 0x102B..=0x103E
                | 0x1056..=0x1059
                | 0x105E..=0x1060
                | 0x1062..=0x1064
                | 0x1067..=0x106D
                | 0x1071..=0x1074
                | 0x1082..=0x108D
                | 0x108F
                | 0x109A..=0x109D
                | 0x135D..=0x135F
                | 0x1712..=0x1714
                | 0x1732..=0x1734
                | 0x1752..=0x1753
                | 0x1772..=0x1773
                | 0x17B4..=0x17D3
                | 0x17DD
                | 0x180B..=0x180D
                | 0x18A9
                | 0x1920..=0x192B
                | 0x1930..=0x193B
                | 0x1A17..=0x1A1B
                | 0x1A55..=0x1A7F
                | 0x1AB0..=0x1AFF
                | 0x1B00..=0x1B04
                | 0x1B34..=0x1B44
                | 0x1B6B..=0x1B73
                | 0x1B80..=0x1B82
                | 0x1BA1..=0x1BAD
                | 0x1BE6..=0x1BF3
                | 0x1C24..=0x1C37
                | 0x1CD0..=0x1CD2
                | 0x1CD4..=0x1CE8
                | 0x1CED
                | 0x1CF2..=0x1CF4
                | 0x1DC0..=0x1DFF
                | 0x20D0..=0x20FF
                | 0x2CEF..=0x2CF1
                | 0x2D7F
                | 0x2DE0..=0x2DFF
                | 0x302A..=0x302F
                | 0x3099..=0x309A
                | 0xA66F..=0xA672
                | 0xA674..=0xA67D
                | 0xA69E..=0xA69F
                | 0xA6F0..=0xA6F1
                | 0xA802
                | 0xA806
                | 0xA80B
                | 0xA823..=0xA827
                | 0xA880..=0xA881
                | 0xA8B4..=0xA8C5
                | 0xA8E0..=0xA8F1
                | 0xA926..=0xA92D
                | 0xA947..=0xA953
                | 0xA980..=0xA983
                | 0xA9B3..=0xA9C0
                | 0xAA29..=0xAA36
                | 0xAA43
                | 0xAA4C..=0xAA4D
                | 0xAA7B..=0xAA7D
                | 0xAAB0
                | 0xAAB2..=0xAAB4
                | 0xAAB7..=0xAAB8
                | 0xAABE..=0xAABF
                | 0xAAC1
                | 0xAAEB..=0xAAEF
                | 0xAAF5..=0xAAF6
                | 0xABE3..=0xABEA
                | 0xABEC..=0xABED
                | 0xFB1E
                | 0xFE00..=0xFE0F
                | 0xFE20..=0xFE2F
                | 0x101FD
                | 0x102E0
                | 0x10376..=0x1037A
                | 0x10A01..=0x10A0F
                | 0x10A38..=0x10A3F
                | 0x10AE5..=0x10AE6
                | 0x11000..=0x11002
                | 0x11038..=0x11046
                | 0x1107F..=0x11082
                | 0x110B0..=0x110BA
                | 0x11100..=0x11102
                | 0x11127..=0x11134
                | 0x11173
                | 0x11180..=0x11182
                | 0x111B3..=0x111C0
                | 0x1122C..=0x11237
                | 0x112DF..=0x112EA
                | 0x11300..=0x11303
                | 0x1133C
                | 0x1133E..=0x1134D
                | 0x11357
                | 0x11362..=0x11374
                | 0x114B0..=0x114C3
                | 0x115AF..=0x115C0
                | 0x11630..=0x11640
                | 0x116AB..=0x116B7
                | 0x1171D..=0x1172B
                | 0x16AF0..=0x16AF4
                | 0x16B30..=0x16B36
                | 0x1BC9D..=0x1BC9E
                | 0x1D165..=0x1D169
                | 0x1D16D..=0x1D172
                | 0x1D17B..=0x1D182
                | 0x1D185..=0x1D18B
                | 0x1D1AA..=0x1D1AD
                | 0x1D242..=0x1D244
                | 0x1DA00..=0x1DA36
                | 0x1DA3B..=0x1DA6C
                | 0x1DA75
                | 0x1DA84
                | 0x1DA9B..=0x1DA9F
                | 0x1DAA1..=0x1DAAF
                | 0x1E8D0..=0x1E8D6
                | 0xE0100..=0xE01EF
                | 0x1F3FB..=0x1F3FF
                | 0x200D
        ) || (0x1100..=0x11FF).contains(&cp)
            || ((0x1F1E6..=0x1F1FF).contains(&cp) && (0x1F1E6..=0x1F1FF).contains(&pcp))
    };
    let mut prev = first;
    let mut count = 1;
    for ch in chars {
        if !continuation(ch, prev) {
            count += 1;
            if count > 1 {
                return false;
            }
        }
        prev = ch;
    }
    true
}

fn validate_key_action(map: &serde_json::Map<String, Value>, action_type: &str) -> Result<(), DriverError> {
    match action_type {
        "pause" => validate_pause(map),
        "keyDown" | "keyUp" => {
            let value = map
                .get("value")
                .and_then(Value::as_str)
                .ok_or_else(|| invalid("key action value must be a string"))?;
            if !is_single_grapheme(value) {
                return Err(invalid("key action value must be a single character"));
            }
            Ok(())
        }
        _ => Err(invalid("invalid key action type")),
    }
}

fn validate_pointer_action(
    session: &Session,
    map: &serde_json::Map<String, Value>,
    action_type: &str,
) -> Result<(), DriverError> {
    match action_type {
        "pause" => {
            validate_pause(map)?;
        }
        "pointerDown" | "pointerUp" => {
            validate_pointer_common(map)?;
            let button = map.get("button").ok_or_else(|| invalid("pointer button is required"))?;
            if !is_integer_in(button, 0.0, MAX_SAFE_INTEGER) {
                return Err(invalid("pointer button must be a non-negative integer"));
            }
        }
        "pointerCancel" => {}
        "pointerMove" => {
            validate_pointer_common(map)?;
            for key in ["x", "y"] {
                let value = map.get(key).ok_or_else(|| invalid("pointerMove requires x and y"))?;
                if !is_finite_number(value) {
                    return Err(invalid("pointerMove coordinates must be numbers"));
                }
            }
            validate_optional_duration(map)?;
            if let Some(origin) = map.get("origin") {
                validate_origin(session, origin, false)?;
            }
        }
        _ => return Err(invalid("invalid pointer action type")),
    }
    Ok(())
}

fn validate_wheel_action(
    session: &Session,
    map: &serde_json::Map<String, Value>,
    action_type: &str,
) -> Result<(), DriverError> {
    match action_type {
        "pause" => {
            validate_pause(map)?;
        }
        "scroll" => {
            for key in ["x", "y", "deltaX", "deltaY"] {
                let value = map
                    .get(key)
                    .ok_or_else(|| invalid("scroll action requires x, y, deltaX, deltaY"))?;
                if !is_integer_in(value, -MAX_SAFE_INTEGER, MAX_SAFE_INTEGER) {
                    return Err(invalid("scroll action values must be safe integers"));
                }
            }
            validate_optional_duration(map)?;
            if let Some(origin) = map.get("origin") {
                validate_origin(session, origin, true)?;
            }
        }
        _ => return Err(invalid("invalid wheel action type")),
    }
    Ok(())
}

fn validate_source(session: &Session, value: &Value) -> Result<(), DriverError> {
    let map = value
        .as_object()
        .ok_or_else(|| invalid("action sequence must be an object"))?;
    let source_type = map
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("action sequence type must be a string"))?;
    if !["none", "key", "pointer", "wheel"].contains(&source_type) {
        return Err(invalid("invalid input source type"));
    }
    if map.get("id").and_then(Value::as_str).is_none() {
        return Err(invalid("action sequence id must be a string"));
    }
    let actions = map
        .get("actions")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("action sequence actions must be an array"))?;
    if source_type == "pointer"
        && let Some(parameters) = map.get("parameters")
    {
        let parameters = parameters
            .as_object()
            .ok_or_else(|| invalid("pointer parameters must be an object"))?;
        if let Some(pointer_type) = parameters.get("pointerType") {
            let pointer_type = pointer_type
                .as_str()
                .ok_or_else(|| invalid("pointerType must be a string"))?;
            if !["mouse", "pen", "touch"].contains(&pointer_type) {
                return Err(invalid("invalid pointerType"));
            }
        }
    }
    for action in actions {
        let action_map = action.as_object().ok_or_else(|| invalid("action must be an object"))?;
        let action_type = action_map
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("action type must be a string"))?;
        match source_type {
            "none" => {
                if action_type == "pause" {
                    validate_pause(action_map)?;
                } else {
                    return Err(invalid("invalid none action type"));
                }
            }
            "key" => validate_key_action(action_map, action_type)?,
            "pointer" => validate_pointer_action(session, action_map, action_type)?,
            "wheel" => validate_wheel_action(session, action_map, action_type)?,
            _ => return Err(invalid("invalid input source type")),
        }
    }
    Ok(())
}

/// W3C Actions 执行脚本（在 renderer 页面上下文 async 执行；键位/坐标码表由
/// WPT 规范固定值生成，负责把动作序列转成真实 DOM 事件与输入值更新）。
pub fn runtime_script() -> &'static str {
    include_str!("actions_runtime.js")
}

/// 校验 `POST /session/{id}/actions` 请求体。
pub fn validate_actions(session: &Session, body: &Value) -> Result<(), DriverError> {
    let map = body
        .as_object()
        .ok_or_else(|| invalid("actions body must be an object"))?;
    let actions = map
        .get("actions")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("actions must be an array"))?;
    for source in actions {
        validate_source(session, source)?;
    }
    Ok(())
}

/// 将元素 origin 引用替换为 renderer 可查询的选择器对象，供执行脚本定位。
pub fn prepare_actions(session: &Session, body: &Value) -> Result<Value, DriverError> {
    let mut prepared = body.clone();
    let Some(actions) = prepared.get_mut("actions").and_then(Value::as_array_mut) else {
        return Ok(prepared);
    };
    for source in actions {
        let source_type = source.get("type").and_then(Value::as_str).unwrap_or("").to_string();
        let Some(actions) = source.get_mut("actions").and_then(Value::as_array_mut) else {
            continue;
        };
        if source_type != "pointer" && source_type != "wheel" {
            continue;
        }
        for action in actions {
            let Some(map) = action.as_object_mut() else { continue };
            let origin = map.get("origin").cloned();
            if let Some(Value::Object(obj)) = origin
                && let Some(id) = obj.get("element-6066-11e4-a52e-4f735466cecf").and_then(Value::as_str)
            {
                let selector = session.element_origin_selector(id)?;
                map.insert("origin".to_string(), serde_json::json!({ "__zwSelector": selector }));
            }
        }
    }
    Ok(prepared)
}

/// 解释 actions 执行脚本的返回值并映射 W3C 错误。
pub fn check_actions_result(value: &Value) -> Result<(), DriverError> {
    let text = value.as_str().unwrap_or("");
    let parsed: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    if parsed.get("ok").and_then(Value::as_bool) == Some(true) {
        return Ok(());
    }
    let code = match parsed.get("error").and_then(Value::as_str).unwrap_or("unknown error") {
        "no such element" => "no such element",
        "move target out of bounds" => "move target out of bounds",
        "invalid argument" => "invalid argument",
        "stale element reference" => "stale element reference",
        "no such window" => "no such window",
        _ => "unknown error",
    };
    let message = parsed
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("actions failed");
    Err(DriverError::new(code, message.to_string()))
}

/// Whether an otherwise successful actions response observed `window.close()`.
pub fn actions_closed_window(value: &Value) -> bool {
    let text = value.as_str().unwrap_or("");
    let parsed: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    parsed.get("windowClosed").and_then(Value::as_bool) == Some(true)
}
