//! W3C WebDriver New Session capabilities 处理（2026-12-31）。
//!
//! 规范：<https://w3c.github.io/webdriver/#new-session>
//! - [Capabilities](https://w3c.github.io/webdriver/#dfn-capabilities) 表：
//!   标准 capability 值校验 + `alwaysMatch`/`firstMatch` 合并 + 候选匹配。
//! - [Processing capabilities](https://w3c.github.io/webdriver/#processing-capabilities)。
//!
//! WPT `webdriver/tests/classic/new_session/*`（~350 子测：invalid_capabilities 214、
//! unhandled_prompt_behavior 39、timeouts 28、create_always/firstMatch 48、merge 9、
//! response 19、default_values 6 等）此前全部因 create_session 忽略请求体而失败；
//! 本模块只做协议层校验与响应构造，不触碰 renderer。

use serde_json::{Map, Value, json};

/// 标准 capability 名称全集（其余非 `:` 前缀扩展键一律 invalid argument）。
const STANDARD_CAPABILITIES: &[&str] = &[
    "acceptInsecureCerts",
    "browserName",
    "browserVersion",
    "platformName",
    "pageLoadStrategy",
    "proxy",
    "setWindowRect",
    "timeouts",
    "strictFileInteractability",
    "unhandledPromptBehavior",
    "webSocketUrl",
];

const PAGE_LOAD_STRATEGIES: &[&str] = &["none", "eager", "normal"];
const PROMPT_HANDLERS: &[&str] = &[
    "accept",
    "accept and notify",
    "dismiss",
    "dismiss and notify",
    "ignore",
];
const PROMPT_TYPES: &[&str] = &["alert", "beforeUnload", "confirm", "default", "prompt"];
const PROXY_TYPES: &[&str] = &["pac", "direct", "autodetect", "system", "manual"];
/// timeouts 值上限 2^53-1（W3C `timeouts` 校验）。
const MAX_TIMEOUT: u64 = 9_007_199_254_740_991;
const DEFAULT_TIMEOUTS: [u64; 3] = [0, 300_000, 30_000]; // implicit, pageLoad, script

/// 解析后的会话能力：响应 `capabilities` JSON + 需要应用到会话态的显式 timeouts。
pub struct ResolvedCapabilities {
    pub capabilities: Value,
    /// 请求中显式给出的 timeouts（缺省 None 保持会话既有默认）。
    pub requested_timeouts: [Option<u64>; 3],
}

type CapError = (&'static str, String);

fn invalid(message: impl Into<String>) -> CapError {
    ("invalid argument", message.into())
}

/// 整数值（接受 JSON `2.0` 这类整值浮点；拒绝负数/小数/非数字/布尔/字符串）。
pub(crate) fn timeout_number(value: &Value) -> Option<u64> {
    if let Some(i) = value.as_i64() {
        if i >= 0 && (i as u64) <= MAX_TIMEOUT {
            return Some(i as u64);
        }
        return None;
    }
    if let Some(f) = value.as_f64()
        && f >= 0.0
        && f.fract() == 0.0
        && f <= MAX_TIMEOUT as f64
    {
        return Some(f as u64);
    }
    None
}

fn valid_page_load_strategy(value: &Value) -> bool {
    value.is_null()
        || value
            .as_str()
            .is_some_and(|s| PAGE_LOAD_STRATEGIES.contains(&s))
}

fn valid_timeouts(value: &Value) -> bool {
    if value.is_null() {
        return true;
    }
    let Some(map) = value.as_object() else {
        return false;
    };
    for (key, entry) in map {
        if !matches!(key.as_str(), "implicit" | "pageLoad" | "script") {
            return false;
        }
        if !entry.is_null() && timeout_number(entry).is_none() {
            return false;
        }
    }
    true
}

fn valid_prompt_handler_str(value: &Value) -> bool {
    value.as_str().is_some_and(|s| PROMPT_HANDLERS.contains(&s))
}

fn valid_unhandled_prompt_behavior(value: &Value) -> bool {
    if value.is_null() {
        return true;
    }
    if value.is_string() {
        return valid_prompt_handler_str(value);
    }
    let Some(map) = value.as_object() else {
        return false;
    };
    map.iter().all(|(key, entry)| {
        PROMPT_TYPES.contains(&key.as_str()) && valid_prompt_handler_str(entry)
    })
}

fn valid_proxy(value: &Value) -> bool {
    if value.is_null() {
        return true;
    }
    let Some(map) = value.as_object() else {
        return false;
    };
    let mut proxy_type: Option<&str> = None;
    for (key, entry) in map {
        match key.as_str() {
            "proxyType" => {
                let Some(text) = entry.as_str() else {
                    return false;
                };
                if !PROXY_TYPES.contains(&text) {
                    return false;
                }
                proxy_type = Some(text);
            }
            "proxyAutoconfigUrl" | "ftpProxy" | "httpProxy" | "sslProxy" | "socksProxy" => {
                if !entry.is_string() {
                    return false;
                }
            }
            "socksVersion" => {
                if entry.as_u64().is_none_or(|v| v > 255) {
                    return false;
                }
            }
            "noProxy" => {
                let Some(list) = entry.as_array() else {
                    return false;
                };
                if !list.iter().all(Value::is_string) {
                    return false;
                }
            }
            _ => return false,
        }
    }
    let Some(proxy_type) = proxy_type else {
        return false;
    };
    if proxy_type == "pac" {
        if !map
            .get("proxyAutoconfigUrl")
            .is_some_and(Value::is_string)
        {
            return false;
        }
    } else if map.contains_key("proxyAutoconfigUrl") {
        return false;
    }
    proxy_type == "manual"
        || ![
            "ftpProxy",
            "httpProxy",
            "sslProxy",
            "socksProxy",
            "socksVersion",
            "noProxy",
        ]
        .iter()
        .any(|key| map.contains_key(*key))
}

fn validate_capabilities(caps: &Map<String, Value>) -> Result<(), CapError> {
    for (key, value) in caps {
        // 扩展 capability：含 `:` 前缀，任意 JSON 值放行（规范 §extension-capabilities）。
        if key.contains(':') {
            continue;
        }
        if !STANDARD_CAPABILITIES.contains(&key.as_str()) {
            return Err(invalid(format!("unrecognised capability: {key}")));
        }
        let ok = match key.as_str() {
            "acceptInsecureCerts"
            | "strictFileInteractability"
            | "setWindowRect"
            | "webSocketUrl" => value.is_boolean() || value.is_null(),
            "browserName" | "browserVersion" | "platformName" => {
                value.is_string() || value.is_null()
            }
            "pageLoadStrategy" => valid_page_load_strategy(value),
            "proxy" => valid_proxy(value),
            "timeouts" => valid_timeouts(value),
            "unhandledPromptBehavior" => valid_unhandled_prompt_behavior(value),
            _ => false,
        };
        if !ok {
            return Err(invalid(format!("invalid capability value for {key}")));
        }
    }
    Ok(())
}

/// 候选合并后的 capabilities 是否匹配本实现（`browserName`/`platformName` 大小写敏感
/// ——WPT merge 测试以 `platformName.upper()` 构造不匹配候选）。`webSocketUrl: true`
/// 表示请求 BiDi 升级，当前无 BiDi 服务端 → 不匹配。
fn matches_browser(caps: &Map<String, Value>, platform: &str, browser_name: &str) -> bool {
    if let Some(name) = caps.get("browserName").and_then(Value::as_str)
        && name != browser_name
    {
        return false;
    }
    if let Some(platform_name) = caps.get("platformName").and_then(Value::as_str)
        && platform_name != platform
    {
        return false;
    }
    caps.get("webSocketUrl").and_then(Value::as_bool) != Some(true)
}

/// 解析 `POST /session` 请求体，返回响应 `capabilities` 与显式 timeouts。
pub fn resolve(
    body: &Value,
    platform: &str,
    browser_name: &str,
    browser_version: &str,
) -> Result<ResolvedCapabilities, CapError> {
    let Some(body_obj) = body.as_object() else {
        return Err(invalid("new session body must be a JSON object"));
    };
    let Some(capabilities_value) = body_obj.get("capabilities") else {
        return Err(invalid("missing capabilities"));
    };
    let Some(capabilities_obj) = capabilities_value.as_object() else {
        return Err(invalid("capabilities must be an object"));
    };

    let always_match: Map<String, Value> = match capabilities_obj.get("alwaysMatch") {
        None => Map::new(),
        Some(value) => value
            .as_object()
            .cloned()
            .ok_or_else(|| invalid("alwaysMatch must be an object"))?,
    };
    let first_match: Vec<Map<String, Value>> = match capabilities_obj.get("firstMatch") {
        None => vec![Map::new()],
        Some(value) => {
            let Some(list) = value.as_array() else {
                return Err(invalid("firstMatch must be an array"));
            };
            if list.is_empty() {
                return Err(invalid("firstMatch must not be empty"));
            }
            list.iter()
                .map(|entry| {
                    entry
                        .as_object()
                        .cloned()
                        .ok_or_else(|| invalid("firstMatch entries must be objects"))
                })
                .collect::<Result<Vec<_>, _>>()?
        }
    };

    validate_capabilities(&always_match)?;
    for candidate in &first_match {
        validate_capabilities(candidate)?;
    }

    // 合并 alwaysMatch + 各 firstMatch；同名 capability 重叠 → invalid argument
    // （WPT merge invalid_merge：timeouts 子键不同也算同名重叠）。
    // 重叠校验对全部 firstMatch 候选先行（WPT merge invalid_merge 的 firstMatch 为
    // `[{}, {key: ...}]`：即使首个空候选可匹配也必须判 invalid argument）。
    for candidate in &first_match {
        for key in candidate.keys() {
            if always_match.contains_key(key) {
                return Err(invalid(format!("duplicate capability: {key}")));
            }
        }
    }
    let mut selected: Option<Map<String, Value>> = None;
    for candidate in &first_match {
        let mut merged = always_match.clone();
        for (key, value) in candidate {
            merged.insert(key.clone(), value.clone());
        }
        if matches_browser(&merged, platform, browser_name) {
            selected = Some(merged);
            break;
        }
    }
    let Some(merged) = selected else {
        return Err(("session not created", "no matching capabilities".to_string()));
    };

    let mut requested_timeouts = [None, None, None];
    if let Some(timeouts) = merged.get("timeouts").and_then(Value::as_object) {
        requested_timeouts[0] = timeouts.get("implicit").and_then(timeout_number);
        requested_timeouts[1] = timeouts.get("pageLoad").and_then(timeout_number);
        requested_timeouts[2] = timeouts.get("script").and_then(timeout_number);
    }
    let effective_timeouts = [
        requested_timeouts[0].unwrap_or(DEFAULT_TIMEOUTS[0]),
        requested_timeouts[1].unwrap_or(DEFAULT_TIMEOUTS[1]),
        requested_timeouts[2].unwrap_or(DEFAULT_TIMEOUTS[2]),
    ];

    let mut response = Map::new();
    response.insert(
        "acceptInsecureCerts".into(),
        merged
            .get("acceptInsecureCerts")
            .and_then(Value::as_bool)
            .map(Value::Bool)
            .unwrap_or(Value::Bool(false)),
    );
    response.insert("browserName".into(), Value::String(browser_name.to_string()));
    response.insert(
        "browserVersion".into(),
        Value::String(browser_version.to_string()),
    );
    response.insert(
        "platformName".into(),
        Value::String(
            merged
                .get("platformName")
                .and_then(Value::as_str)
                .unwrap_or(platform)
                .to_string(),
        ),
    );
    response.insert(
        "pageLoadStrategy".into(),
        Value::String(
            merged
                .get("pageLoadStrategy")
                .and_then(Value::as_str)
                .unwrap_or("normal")
                .to_string(),
        ),
    );
    response.insert(
        "proxy".into(),
        merged
            .get("proxy")
            .filter(|value| value.is_object())
            .cloned()
            .unwrap_or_else(|| json!({})),
    );
    response.insert("setWindowRect".into(), Value::Bool(true));
    let mut timeout_json = json!({
        "implicit": effective_timeouts[0],
        "pageLoad": effective_timeouts[1],
        "script": effective_timeouts[2],
    });
    if let Some(timeouts) = merged.get("timeouts").and_then(Value::as_object) {
        for (key, value) in timeouts {
            if value.is_null() {
                timeout_json[key.as_str()] = Value::Null;
            } else if let Some(number) = timeout_number(value) {
                timeout_json[key.as_str()] = json!(number);
            }
        }
    }
    response.insert("timeouts".into(), timeout_json);
    response.insert(
        "strictFileInteractability".into(),
        Value::Bool(
            merged
                .get("strictFileInteractability")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        ),
    );
    response.insert(
        "unhandledPromptBehavior".into(),
        merged
            .get("unhandledPromptBehavior")
            .filter(|value| !value.is_null())
            .cloned()
            .unwrap_or_else(|| Value::String("dismiss and notify".into())),
    );
    response.insert(
        "userAgent".into(),
        Value::String(format!("ZeroWeb/{browser_version}")),
    );

    Ok(ResolvedCapabilities {
        capabilities: Value::Object(response),
        requested_timeouts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(body: Value) -> Result<ResolvedCapabilities, CapError> {
        resolve(&body, "linux", "zero-browser", "1.0.0")
    }

    #[test]
    fn defaults_response_shape() {
        let out = run(json!({"capabilities": {"alwaysMatch": {}}})).expect("valid");
        let caps = out.capabilities.as_object().unwrap();
        assert_eq!(caps["browserName"], "zero-browser");
        assert_eq!(caps["platformName"], "linux");
        assert_eq!(caps["pageLoadStrategy"], "normal");
        assert_eq!(caps["acceptInsecureCerts"], false);
        assert_eq!(caps["strictFileInteractability"], false);
        assert_eq!(caps["setWindowRect"], true);
        assert_eq!(caps["unhandledPromptBehavior"], "dismiss and notify");
        assert_eq!(
            caps["timeouts"],
            json!({"implicit": 0, "pageLoad": 300000, "script": 30000})
        );
        assert_eq!(caps["proxy"], json!({}));
        assert!(caps["userAgent"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(!caps.contains_key("webSocketUrl"));
    }

    #[test]
    fn rejects_invalid_shapes() {
        for body in [
            json!({}),
            json!({"capabilities": null}),
            json!({"capabilities": 1}),
            json!({"capabilities": "{}"}),
            json!({"capabilities": []}),
            json!({"capabilities": {"alwaysMatch": null}}),
            json!({"capabilities": {"firstMatch": []}}),
            json!({"capabilities": {"firstMatch": {}}}),
        ] {
            assert_eq!(run(body).err().map(|(c, _)| c), Some("invalid argument"));
        }
    }

    #[test]
    fn rejects_invalid_values() {
        for (key, value) in [
            ("acceptInsecureCerts", json!(1)),
            ("browserName", json!([])),
            ("pageLoadStrategy", json!("NONE")),
            ("pageLoadStrategy", json!(" eager")),
            ("timeouts", json!({"pageLoad": 2.5})),
            ("timeouts", json!({"pageLoad": -1})),
            ("timeouts", json!({"pageLoad": 9007199254740992u64})),
            ("timeouts", json!({"PAGELOAD": 10})),
            ("proxy", json!({"proxyType": "SYSTEM"})),
            ("proxy", json!({"proxy type": "pac"})),
            ("unhandledPromptBehavior", json!("accept and NOTIFY")),
            ("unhandledPromptBehavior", json!({"foo": "accept"})),
            ("automaticInspection", json!(true)),
        ] {
            let body = json!({"capabilities": {"alwaysMatch": {key: value}}});
            assert_eq!(
                run(body).err().map(|(c, _)| c),
                Some("invalid argument"),
                "expected invalid argument for {key}"
            );
        }
    }

    #[test]
    fn accepts_extension_and_valid_values() {
        let body = json!({"capabilities": {"alwaysMatch": {
            "test:extension": {"key": "value"},
            "pageLoadStrategy": "eager",
            "timeouts": {"script": 500, "pageLoad": 2.0},
        }}});
        let out = run(body).expect("valid");
        assert_eq!(out.capabilities["pageLoadStrategy"], "eager");
        assert_eq!(out.capabilities["timeouts"]["script"], 500);
        assert_eq!(out.capabilities["timeouts"]["pageLoad"], 2);
        assert_eq!(out.requested_timeouts[0], None); // pageLoad only → implicit untouched
        assert_eq!(out.requested_timeouts[1], Some(2));
        assert_eq!(out.requested_timeouts[2], Some(500));
    }

    #[test]
    fn null_timeout_value_is_echoed_but_not_applied() {
        let body = json!({"capabilities": {"alwaysMatch": {"timeouts": {"pageLoad": null}}}});
        let out = run(body).expect("valid");
        assert!(out.capabilities["timeouts"]["pageLoad"].is_null());
        assert_eq!(out.capabilities["timeouts"]["script"], 30000);
        assert_eq!(out.requested_timeouts[1], None);
    }

    #[test]
    fn overlap_in_any_candidate_is_invalid_even_if_first_matches() {
        let body = json!({"capabilities": {
            "alwaysMatch": {"acceptInsecureCerts": true},
            "firstMatch": [{}, {"acceptInsecureCerts": true}]
        }});
        assert_eq!(run(body).err().map(|(c, _)| c), Some("invalid argument"));
    }

    #[test]
    fn merges_without_overlap_and_skips_non_matching() {
        let body = json!({"capabilities": {
            "alwaysMatch": {"strictFileInteractability": true},
            "firstMatch": [
                {"platformName": "LINUX", "pageLoadStrategy": "none"},
                {"platformName": "linux", "pageLoadStrategy": "eager"}
            ]
        }});
        let out = run(body).expect("valid");
        assert_eq!(out.capabilities["platformName"], "linux");
        assert_eq!(out.capabilities["pageLoadStrategy"], "eager");
        assert_eq!(out.capabilities["strictFileInteractability"], true);
    }

    #[test]
    fn overlap_between_always_and_first_is_invalid() {
        let body = json!({"capabilities": {
            "alwaysMatch": {"timeouts": {"script": 10}},
            "firstMatch": [{"timeouts": {"pageLoad": 10}}]
        }});
        assert_eq!(run(body).err().map(|(c, _)| c), Some("invalid argument"));
    }

    #[test]
    fn mismatched_browser_name_is_session_not_created() {
        let body = json!({"capabilities": {
            "alwaysMatch": {},
            "firstMatch": [{"browserName": "zero-browser-invalid"}]
        }});
        assert_eq!(
            run(body).err().map(|(c, _)| c),
            Some("session not created")
        );
    }
}
