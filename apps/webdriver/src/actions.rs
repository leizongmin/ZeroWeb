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
    use unicode_segmentation::UnicodeSegmentation;

    !value.is_empty() && value.graphemes(true).count() == 1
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
