//! ZeroWeb WebDriver 服务 — W3C WebDriver HTML 交互子集。
//!
//! 支持：
//!   GET    /status                     Status
//!   POST   /session                    New Session
//!   GET    /session/{id}               Session capabilities 回读
//!   DELETE /session/{id}               Delete Session
//!   POST   /session/{id}/url           Navigate To
//!   GET    /session/{id}/url           Get Current URL
//!   POST   /session/{id}/back|forward|refresh
//!   GET/POST /session/{id}/timeouts    Get/Set Timeouts
//!   GET    /session/{id}/title         Get Title
//!   GET    /session/{id}/source        Get Page Source
//!   POST   /session/{id}/element       Find Element
//!   POST   /session/{id}/elements      Find Elements（复数）
//!   POST   /session/{id}/element/{ref}/click
//!   POST   /session/{id}/element/{ref}/value
//!   GET    /session/{id}/element/active
//!   POST   /session/{id}/execute/sync
//!
//! 每个 session 持有独立 `zero-renderer` 子进程；页面操作经 automation IPC
//! 在 live document 上执行。HTTP 服务保持零依赖、单线程和 loopback-only。
//!
//! 协议参考：https://w3c.github.io/webdriver/#protocol
//! 用法：zero-webdriver --port 9515

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

mod actions;
mod capabilities;
mod cookies;
mod print;
mod session;
mod webauthn;

use session::{Driver, DriverError, parse_webdriver_keys};

// ── HTTP 最小实现（M0：无并发、单请求-响应）──

struct HttpRequest {
    method: String,
    path: String,
    body: Vec<u8>,
}

fn read_request(stream: &mut TcpStream) -> Option<HttpRequest> {
    let mut buf = [0u8; 8192];
    let mut data = Vec::new();
    // 读到请求头结束（\r\n\r\n）——M0 只读一次（请求体小）
    loop {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        data.extend_from_slice(&buf[..n]);
        if data.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
        if data.len() > 1 << 20 {
            return None; // 1MB 上限
        }
    }
    let header_end = data.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    let head = String::from_utf8_lossy(&data[..header_end]);
    let mut lines = head.lines();
    let request_line = lines.next()?.trim();
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();

    // Content-Length
    let mut content_length = 0usize;
    for line in lines {
        let lower = line.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            content_length = v.trim().parse().unwrap_or(0);
        }
    }
    if content_length > 1 << 20 {
        return None;
    }
    let body = data[header_end..].to_vec();
    let mut body = body;
    while body.len() < content_length {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&buf[..n]);
        if body.len() > 1 << 20 {
            return None;
        }
    }
    body.truncate(content_length);
    Some(HttpRequest { method, path, body })
}

fn write_response(stream: &mut TcpStream, status: u16, reason: &str, body: &[u8]) {
    // W3C WebDriver §processing-model：所有响应须带 `Cache-Control: no-cache`——
    // WPT 断言 helper `assert_response_headers`（tests/support/classic/asserts.py）
    // 对每个成功/错误响应硬断言 `cache-control: no-cache` 与 JSON content-type。
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: application/json; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-cache\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, DELETE, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn json_response(stream: &mut TcpStream, value: serde_json::Value) {
    let body = serde_json::to_vec(&value).unwrap_or_default();
    write_response(stream, 200, "OK", &body);
}

fn error_response(stream: &mut TcpStream, status: u16, reason: &str, message: &str) {
    // https://w3c.github.io/webdriver/#errors — 错误响应必带 stacktrace（可为空串）。
    let body = serde_json::json!({
        "value": { "error": reason.to_lowercase(), "message": message, "stacktrace": "" }
    });
    let body = serde_json::to_vec(&body).unwrap_or_default();
    write_response(stream, status, reason, &body);
}

/// WebDriver 元素引用键（规范固定值）。
const ELEMENT_KEY: &str = "element-6066-11e4-a52e-4f735466cecf";
const SHADOW_KEY: &str = "shadow-6066-11e4-a52e-4f735466cecf";

fn parse_locator_strategy(name: &str) -> Option<zero_protocol::message::AutomationLocatorStrategy> {
    use zero_protocol::message::AutomationLocatorStrategy as Strategy;
    match name {
        "css selector" => Some(Strategy::CssSelector),
        "tag name" => Some(Strategy::TagName),
        "link text" => Some(Strategy::LinkText),
        "partial link text" => Some(Strategy::PartialLinkText),
        "xpath" => Some(Strategy::XPath),
        _ => None,
    }
}

fn parse_find_request(
    stream: &mut TcpStream,
    body: &[u8],
) -> Option<(zero_protocol::message::AutomationLocatorStrategy, String)> {
    let body = parse_json_body(stream, body)?;
    let using_name = match body.get("using").and_then(|value| value.as_str()) {
        Some(value) => value,
        None => {
            error_response(stream, 400, "invalid argument", "using must be a string");
            return None;
        }
    };
    let Some(using) = parse_locator_strategy(using_name) else {
        error_response(stream, 400, "invalid argument", "unknown locator strategy");
        return None;
    };
    let selector = match body.get("value").and_then(|value| value.as_str()) {
        Some(value) => value.to_string(),
        None => {
            error_response(stream, 400, "invalid argument", "value must be a string");
            return None;
        }
    };
    Some((using, selector))
}

fn parse_json_body(stream: &mut TcpStream, body: &[u8]) -> Option<serde_json::Value> {
    match serde_json::from_slice::<serde_json::Value>(body) {
        Ok(value) => Some(value),
        Err(_) => {
            error_response(stream, 400, "invalid argument", "invalid JSON body");
            None
        }
    }
}

fn driver_error_response(stream: &mut TcpStream, error: DriverError) {
    // https://w3c.github.io/webdriver/#processing-model — 错误码到 HTTP 状态映射：
    // timeout → 408，invalid argument → 400，会话/元素类 → 404，其余 → 500。
    let status = match error.code {
        "invalid argument"
        | "invalid selector"
        | "invalid cookie domain"
        | "invalid element state"
        | "element not interactable"
        | "element click intercepted" => 400,
        "timeout" => 408,
        "invalid session id"
        | "no such element"
        | "no such window"
        | "no such frame"
        | "no such shadow root"
        | "no such alert"
        | "no such cookie"
        | "detached shadow root"
        | "stale element reference" => 404,
        _ => 500,
    };
    error_response(stream, status, error.code, &error.message);
}

fn unexpected_alert_response(stream: &mut TcpStream, text: &str) {
    let body = serde_json::json!({
        "value": {
            "error": "unexpected alert open",
            "message": format!("unexpected alert open: {text}"),
            "data": { "text": text },
            "stacktrace": ""
        }
    });
    let body = serde_json::to_vec(&body).unwrap_or_default();
    write_response(stream, 500, "Unexpected Alert Open", &body);
}

// ── 端点路由 ──

fn handle_request(driver: &mut Driver, req: &HttpRequest, stream: &mut TcpStream) {
    let path = req.path.trim_end_matches('/');

    // 路径解析：/session 与 /session/{id}/xxx
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    // W3C user prompt handling：普通命令开始前按 unhandledPromptBehavior 处理已打开
    // 的 alert/confirm/prompt；alert 端点自身负责读取/接受/关闭，不在此自动处理。
    if let ["session", id, rest @ ..] = segments.as_slice()
        && !matches!(rest.first(), Some(&"alert"))
        && !matches!(rest, ["timeouts"])
        && !(req.method == "GET" && matches!(rest, ["window"] | ["window", "handle"] | ["window", "handles"]))
        && !(req.method == "POST" && matches!(rest, ["window"]))
        && let Some(text) = driver.handle_unhandled_prompt(id)
    {
        unexpected_alert_response(stream, &text);
        return;
    }

    match (req.method.as_str(), segments.as_slice()) {
        ("OPTIONS", _) => {
            write_response(stream, 204, "No Content", b"");
        }
        // GET /status — Status。无需 session；单会话节点已有活动会话时 ready=false。
        ("GET", ["status"]) => {
            // https://w3c.github.io/webdriver/#status
            let ready = !driver.has_active_session();
            json_response(
                stream,
                serde_json::json!({
                    "value": {
                        "ready": ready,
                        "message": if ready { "zero-webdriver is ready" } else { "a session is already running" },
                        "quit": null,
                    }
                }),
            );
        }
        // POST /session — New Session（W3C capabilities 校验/合并见 capabilities.rs）
        ("POST", ["session"]) => {
            let body = match serde_json::from_slice::<serde_json::Value>(&req.body) {
                Ok(value) => value,
                Err(_) => {
                    error_response(stream, 400, "invalid argument", "invalid JSON body");
                    return;
                }
            };
            match driver.create_session(&body) {
                Ok((id, capabilities)) => {
                    json_response(
                        stream,
                        serde_json::json!({
                            "value": {
                                "sessionId": id,
                                "capabilities": capabilities,
                            }
                        }),
                    );
                }
                Err(error) => driver_error_response(stream, error),
            }
        }
        // POST /session/{id}/url — Navigate To
        ("POST", ["session", id, "url"]) => {
            let url = match serde_json::from_slice::<serde_json::Value>(&req.body) {
                Ok(v) => v.get("url").and_then(|u| u.as_str()).unwrap_or("").to_string(),
                Err(_) => String::new(),
            };
            if url.is_empty() {
                error_response(stream, 400, "invalid argument", "missing url");
                return;
            }
            match driver.navigate(id, &url) {
                Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // GET /session/{id}/url — Get Current URL
        ("GET", ["session", id, "url"]) => match driver.url(id) {
            Ok(url) => json_response(stream, serde_json::json!({ "value": url })),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/back — Back
        ("POST", ["session", id, "back"]) => match driver.go_back(id) {
            Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/forward — Forward
        ("POST", ["session", id, "forward"]) => match driver.go_forward(id) {
            Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/refresh — Refresh
        ("POST", ["session", id, "refresh"]) => match driver.refresh(id) {
            Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
            Err(error) => driver_error_response(stream, error),
        },
        // GET /session/{id}/alert/text — Get Alert Text
        ("GET", ["session", id, "alert", "text"]) => match driver.alert_text(id) {
            Ok(text) => json_response(stream, serde_json::json!({ "value": text })),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/alert/accept — Accept Alert
        ("POST", ["session", id, "alert", "accept"]) => match driver.accept_alert(id) {
            Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/alert/dismiss — Dismiss Alert
        ("POST", ["session", id, "alert", "dismiss"]) => match driver.dismiss_alert(id) {
            Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/alert/text — Send Alert Text
        ("POST", ["session", id, "alert", "text"]) => {
            let body = match serde_json::from_slice::<serde_json::Value>(&req.body) {
                Ok(value) => value,
                Err(_) => {
                    error_response(stream, 400, "invalid argument", "invalid JSON body");
                    return;
                }
            };
            let text = match body.get("text").and_then(|value| value.as_str()) {
                Some(value) => value.to_string(),
                None => {
                    error_response(stream, 400, "invalid argument", "text must be a string");
                    return;
                }
            };
            match driver.send_alert_text(id, text) {
                Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // WebAuthn virtual authenticator endpoints
        ("POST", ["session", id, "webauthn", "authenticator"]) => {
            let body = match parse_json_body(stream, &req.body) {
                Some(value) => value,
                None => return,
            };
            match driver.add_virtual_authenticator(id, &body) {
                Ok(auth_id) => json_response(stream, serde_json::json!({ "value": auth_id })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        ("DELETE", ["session", id, "webauthn", "authenticator", auth_id]) => {
            match driver.remove_virtual_authenticator(id, auth_id) {
                Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        ("POST", ["session", id, "webauthn", "authenticator", auth_id, "credential"]) => {
            let body = match parse_json_body(stream, &req.body) {
                Some(value) => value,
                None => return,
            };
            match driver.add_credential(id, auth_id, &body) {
                Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        ("GET", ["session", id, "webauthn", "authenticator", auth_id, "credentials"]) => {
            match driver.get_credentials(id, auth_id) {
                Ok(value) => json_response(stream, serde_json::json!({ "value": value })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        ("DELETE", ["session", id, "webauthn", "authenticator", auth_id, "credentials"]) => {
            match driver.remove_all_credentials(id, auth_id) {
                Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        (
            "DELETE",
            [
                "session",
                id,
                "webauthn",
                "authenticator",
                auth_id,
                "credentials",
                cred_id,
            ],
        ) => match driver.remove_credential(id, auth_id, cred_id) {
            Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
            Err(error) => driver_error_response(stream, error),
        },
        (
            "POST",
            [
                "session",
                id,
                "webauthn",
                "authenticator",
                auth_id,
                "credentials",
                cred_id,
                "props",
            ],
        ) => {
            let body = match parse_json_body(stream, &req.body) {
                Some(value) => value,
                None => return,
            };
            match driver.set_credential_properties(id, auth_id, cred_id, &body) {
                Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        ("POST", ["session", id, "webauthn", "authenticator", auth_id, "uv"]) => {
            let body = match parse_json_body(stream, &req.body) {
                Some(value) => value,
                None => return,
            };
            match driver.set_user_verified(id, auth_id, &body) {
                Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // GET /session/{id}/cookie — Get All Cookies
        ("GET", ["session", id, "cookie"]) => match driver.get_all_cookies(id) {
            Ok(value) => json_response(stream, serde_json::json!({ "value": value })),
            Err(error) => driver_error_response(stream, error),
        },
        // GET /session/{id}/cookie/{name} — Get Named Cookie
        ("GET", ["session", id, "cookie", name]) => match driver.get_named_cookie(id, name) {
            Ok(value) => json_response(stream, serde_json::json!({ "value": value })),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/cookie — Add Cookie
        ("POST", ["session", id, "cookie"]) => {
            let body = match serde_json::from_slice::<serde_json::Value>(&req.body) {
                Ok(value) => value,
                Err(_) => {
                    error_response(stream, 400, "invalid argument", "invalid JSON body");
                    return;
                }
            };
            match driver.add_cookie(id, &body) {
                Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // DELETE /session/{id}/cookie — Delete All Cookies
        ("DELETE", ["session", id, "cookie"]) => match driver.delete_all_cookies(id) {
            Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
            Err(error) => driver_error_response(stream, error),
        },
        // DELETE /session/{id}/cookie/{name} — Delete Cookie
        ("DELETE", ["session", id, "cookie", name]) => match driver.delete_cookie(id, name) {
            Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/actions — Perform Actions（校验输入源/动作结构）
        ("POST", ["session", id, "actions"]) => {
            let body = match serde_json::from_slice::<serde_json::Value>(&req.body) {
                Ok(value) => value,
                Err(_) => {
                    error_response(stream, 400, "invalid argument", "invalid JSON body");
                    return;
                }
            };
            match driver.perform_actions(id, &body) {
                Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // DELETE /session/{id}/actions — Release Actions
        ("DELETE", ["session", id, "actions"]) => match driver.release_actions(id) {
            Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
            Err(error) => driver_error_response(stream, error),
        },
        // GET /session/{id}/timeouts — Get Timeouts
        ("GET", ["session", id, "timeouts"]) => match driver.timeouts(id) {
            Ok(timeouts) => json_response(
                stream,
                serde_json::json!({
                    "value": {
                        "script": timeouts.script.map(|value| value.as_millis() as u64),
                        "pageLoad": timeouts.page_load.map(|value| value.as_millis() as u64),
                        "implicit": timeouts.implicit.map(|value| value.as_millis() as u64),
                    }
                }),
            ),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/timeouts — Set Timeouts（字段可选，只更新出现的字段）
        ("POST", ["session", id, "timeouts"]) => {
            let body = match serde_json::from_slice::<serde_json::Value>(&req.body) {
                Ok(value) => value,
                Err(_) => {
                    error_response(stream, 400, "invalid argument", "invalid JSON body");
                    return;
                }
            };
            let Some(object) = body.as_object() else {
                error_response(stream, 400, "invalid argument", "timeouts must be an object");
                return;
            };
            let parse_ms = |key: &str| -> Result<Option<Option<std::time::Duration>>, String> {
                match object.get(key) {
                    None => Ok(None),
                    Some(serde_json::Value::Null) => Ok(Some(None)),
                    Some(value) => {
                        let ms = crate::capabilities::timeout_number(value)
                            .ok_or(format!("{key} must be an integer between 0 and 2^53-1"))?;
                        Ok(Some(Some(std::time::Duration::from_millis(ms))))
                    }
                }
            };
            let (script, page_load, implicit) = match (parse_ms("script"), parse_ms("pageLoad"), parse_ms("implicit")) {
                (Ok(script), Ok(page_load), Ok(implicit)) => (script, page_load, implicit),
                (Err(message), _, _) | (_, Err(message), _) | (_, _, Err(message)) => {
                    error_response(stream, 400, "invalid argument", &message);
                    return;
                }
            };
            match driver.set_timeouts(id, script, page_load, implicit) {
                Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // GET /session/{id}/title — Get Title
        ("GET", ["session", id, "title"]) => match driver.title(id) {
            Ok(title) => json_response(stream, serde_json::json!({ "value": title })),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/frame — Switch To Frame。
        ("POST", ["session", id, "frame"]) => {
            let body = match serde_json::from_slice::<serde_json::Value>(&req.body) {
                Ok(value) => value,
                Err(_) => {
                    error_response(stream, 400, "invalid argument", "invalid JSON body");
                    return;
                }
            };
            match driver.switch_to_frame(id, &body) {
                Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // POST /session/{id}/frame/parent — Switch To Parent Frame。
        ("POST", ["session", id, "frame", "parent"]) => match driver.switch_to_parent_frame(id) {
            Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/element — Find Element。
        ("POST", ["session", id, "element"]) => {
            let body = match serde_json::from_slice::<serde_json::Value>(&req.body) {
                Ok(value) => value,
                Err(_) => {
                    error_response(stream, 400, "invalid argument", "invalid JSON body");
                    return;
                }
            };
            let using_name = match body.get("using").and_then(|value| value.as_str()) {
                Some(value) => value,
                None => {
                    error_response(stream, 400, "invalid argument", "using must be a string");
                    return;
                }
            };
            let Some(using) = parse_locator_strategy(using_name) else {
                error_response(stream, 400, "invalid argument", "unknown locator strategy");
                return;
            };
            let selector = match body.get("value").and_then(|value| value.as_str()) {
                Some(value) => value.to_string(),
                None => {
                    error_response(stream, 400, "invalid argument", "value must be a string");
                    return;
                }
            };
            match driver.find_element(id, using, selector) {
                Ok(reference) => {
                    json_response(stream, serde_json::json!({ "value": { ELEMENT_KEY: reference } }));
                }
                Err(error) => driver_error_response(stream, error),
            }
        }
        // POST /session/{id}/elements — Find Elements（复数；空匹配返回空数组）。
        ("POST", ["session", id, "elements"]) => {
            let body = match serde_json::from_slice::<serde_json::Value>(&req.body) {
                Ok(value) => value,
                Err(_) => {
                    error_response(stream, 400, "invalid argument", "invalid JSON body");
                    return;
                }
            };
            let using_name = match body.get("using").and_then(|value| value.as_str()) {
                Some(value) => value,
                None => {
                    error_response(stream, 400, "invalid argument", "using must be a string");
                    return;
                }
            };
            let Some(using) = parse_locator_strategy(using_name) else {
                error_response(stream, 400, "invalid argument", "unknown locator strategy");
                return;
            };
            let selector = match body.get("value").and_then(|value| value.as_str()) {
                Some(value) => value.to_string(),
                None => {
                    error_response(stream, 400, "invalid argument", "value must be a string");
                    return;
                }
            };
            match driver.find_elements(id, using, selector) {
                Ok(references) => {
                    let items: Vec<serde_json::Value> = references
                        .into_iter()
                        .map(|reference| serde_json::json!({ ELEMENT_KEY: reference }))
                        .collect();
                    json_response(stream, serde_json::json!({ "value": items }));
                }
                Err(error) => driver_error_response(stream, error),
            }
        }
        // POST /session/{id}/element/{element}/element — Find Element From Element。
        ("POST", ["session", id, "element", root, "element"]) => {
            let Some((using, selector)) = parse_find_request(stream, &req.body) else {
                return;
            };
            match driver.find_element_from_element(id, root, using, selector) {
                Ok(reference) => {
                    json_response(stream, serde_json::json!({ "value": { ELEMENT_KEY: reference } }));
                }
                Err(error) => driver_error_response(stream, error),
            }
        }
        // POST /session/{id}/element/{element}/elements — Find Elements From Element。
        ("POST", ["session", id, "element", root, "elements"]) => {
            let Some((using, selector)) = parse_find_request(stream, &req.body) else {
                return;
            };
            match driver.find_elements_from_element(id, root, using, selector) {
                Ok(references) => {
                    let items: Vec<serde_json::Value> = references
                        .into_iter()
                        .map(|reference| serde_json::json!({ ELEMENT_KEY: reference }))
                        .collect();
                    json_response(stream, serde_json::json!({ "value": items }));
                }
                Err(error) => driver_error_response(stream, error),
            }
        }
        // GET /session/{id}/element/{element}/shadow — Get Element Shadow Root。
        ("GET", ["session", id, "element", reference, "shadow"]) => match driver.shadow_root(id, reference) {
            Ok(shadow_id) => {
                json_response(stream, serde_json::json!({ "value": { SHADOW_KEY: shadow_id } }));
            }
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/shadow/{shadow}/element — Find Element From Shadow Root。
        ("POST", ["session", id, "shadow", root, "element"]) => {
            let Some((using, selector)) = parse_find_request(stream, &req.body) else {
                return;
            };
            match driver.find_element_from_shadow_root(id, root, using, selector) {
                Ok(reference) => {
                    json_response(stream, serde_json::json!({ "value": { ELEMENT_KEY: reference } }));
                }
                Err(error) => driver_error_response(stream, error),
            }
        }
        // POST /session/{id}/shadow/{shadow}/elements — Find Elements From Shadow Root。
        ("POST", ["session", id, "shadow", root, "elements"]) => {
            let Some((using, selector)) = parse_find_request(stream, &req.body) else {
                return;
            };
            match driver.find_elements_from_shadow_root(id, root, using, selector) {
                Ok(references) => {
                    let items: Vec<serde_json::Value> = references
                        .into_iter()
                        .map(|reference| serde_json::json!({ ELEMENT_KEY: reference }))
                        .collect();
                    json_response(stream, serde_json::json!({ "value": items }));
                }
                Err(error) => driver_error_response(stream, error),
            }
        }
        // GET /session/{id}/source — Get Page Source。
        ("GET", ["session", id, "source"]) => match driver.page_source(id) {
            Ok(source) => json_response(stream, serde_json::json!({ "value": source })),
            Err(error) => driver_error_response(stream, error),
        },
        // GET /session/{id}/element/active — Get Active Element。
        ("GET", ["session", id, "element", "active"]) => match driver.active_element(id) {
            Ok(Some(reference)) => {
                json_response(stream, serde_json::json!({ "value": { ELEMENT_KEY: reference } }));
            }
            // W3C Get Active Element：无焦点元素 → no such element（WPT
            // get_active_element/get.py::test_no_such_element）。
            Ok(None) => error_response(stream, 404, "no such element", "no active element"),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/element/{ref}/click — Element Click。
        ("POST", ["session", id, "element", reference, "click"]) => match driver.click_element(id, reference) {
            Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/element/{ref}/value — Element Send Keys。
        ("POST", ["session", id, "element", reference, "value"]) => {
            let body = match serde_json::from_slice::<serde_json::Value>(&req.body) {
                Ok(value) => value,
                Err(_) => {
                    error_response(stream, 400, "invalid argument", "invalid JSON body");
                    return;
                }
            };
            let text = match body.get("text") {
                Some(serde_json::Value::String(text)) => text.clone(),
                Some(_) => {
                    error_response(stream, 400, "invalid argument", "text must be a string");
                    return;
                }
                None => body
                    .get("value")
                    .and_then(|value| value.as_array())
                    .map(|items| items.iter().filter_map(|item| item.as_str()).collect::<String>())
                    .unwrap_or_default(),
            };
            if text.len() > 64 * 1024 {
                error_response(stream, 400, "invalid argument", "send keys payload exceeds 64 KiB");
                return;
            }
            match driver.send_keys(id, reference, parse_webdriver_keys(&text)) {
                Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // POST /session/{id}/execute/async — Execute Async Script（callback 调用为完成条件）。
        ("POST", ["session", id, "execute", "async"]) => {
            let body = serde_json::from_slice::<serde_json::Value>(&req.body).unwrap_or_default();
            let script = body
                .get("script")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string();
            let arguments = body
                .get("args")
                .and_then(|value| value.as_array())
                .cloned()
                .unwrap_or_default();
            if script.is_empty() {
                error_response(stream, 400, "invalid argument", "missing script");
                return;
            }
            if script.len() > 512 * 1024 {
                error_response(stream, 400, "invalid argument", "script exceeds 512 KiB");
                return;
            }
            match driver.execute_script_async(id, script, arguments) {
                Ok(value) => json_response(stream, serde_json::json!({ "value": value })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // GET /session/{id}/element/{ref}/text — Get Element Text。
        ("GET", ["session", id, "element", reference, "text"]) => match driver.element_text(id, reference) {
            Ok(text) => json_response(stream, serde_json::json!({ "value": text })),
            Err(error) => driver_error_response(stream, error),
        },
        // GET /session/{id}/element/{ref}/rect — Get Element Rect。
        ("GET", ["session", id, "element", reference, "rect"]) => match driver.element_rect(id, reference) {
            Ok(rect) => json_response(stream, serde_json::json!({ "value": rect })),
            Err(error) => driver_error_response(stream, error),
        },
        // GET /session/{id}/element/{ref}/enabled — Is Element Enabled。
        ("GET", ["session", id, "element", reference, "enabled"]) => match driver.element_enabled(id, reference) {
            Ok(enabled) => json_response(stream, serde_json::json!({ "value": enabled })),
            Err(error) => driver_error_response(stream, error),
        },
        // GET /session/{id}/element/{ref}/selected — Is Element Selected。
        ("GET", ["session", id, "element", reference, "selected"]) => match driver.element_selected(id, reference) {
            Ok(selected) => json_response(stream, serde_json::json!({ "value": selected })),
            Err(error) => driver_error_response(stream, error),
        },
        // GET /session/{id}/element/{ref}/name — Get Element Tag Name。
        ("GET", ["session", id, "element", reference, "name"]) => match driver.element_tag_name(id, reference) {
            Ok(name) => json_response(stream, serde_json::json!({ "value": name })),
            Err(error) => driver_error_response(stream, error),
        },
        // GET /session/{id}/element/{ref}/computedlabel — Get Computed Label。
        ("GET", ["session", id, "element", reference, "computedlabel"]) => {
            match driver.element_computed_label(id, reference) {
                Ok(label) => json_response(stream, serde_json::json!({ "value": label })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // GET /session/{id}/element/{ref}/computedrole — Get Computed Role。
        ("GET", ["session", id, "element", reference, "computedrole"]) => {
            match driver.element_computed_role(id, reference) {
                Ok(role) => json_response(stream, serde_json::json!({ "value": role })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // GET /session/{id}/element/{ref}/attribute/{name} — Get Element Attribute。
        ("GET", ["session", id, "element", reference, "attribute", name]) => {
            match driver.element_attribute(id, reference, (*name).to_string()) {
                Ok(value) => json_response(stream, serde_json::json!({ "value": value })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // GET /session/{id}/element/{ref}/property/{name} — Get Element Property。
        ("GET", ["session", id, "element", reference, "property", name]) => {
            match driver.element_property(id, reference, (*name).to_string()) {
                Ok(value) => json_response(stream, serde_json::json!({ "value": value })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // GET /session/{id}/element/{ref}/css/{name} — Get Element CSS Value。
        ("GET", ["session", id, "element", reference, "css", name]) => {
            match driver.element_css_value(id, reference, (*name).to_string()) {
                Ok(value) => json_response(stream, serde_json::json!({ "value": value })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // GET /session/{id}/element/{ref}/screenshot — Take Element Screenshot。
        ("GET", ["session", id, "element", reference, "screenshot"]) => {
            match driver.element_screenshot(id, reference) {
                Ok(data) => json_response(stream, serde_json::json!({ "value": data })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // POST /session/{id}/element/{ref}/clear — Element Clear。
        ("POST", ["session", id, "element", reference, "clear"]) => match driver.clear_element(id, reference) {
            Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/print — W3C Print。
        ("POST", ["session", id, "print"]) => {
            let body = match serde_json::from_slice::<serde_json::Value>(&req.body) {
                Ok(value) => value,
                Err(_) => {
                    error_response(stream, 400, "invalid argument", "invalid JSON body");
                    return;
                }
            };
            match driver.print(id, &body) {
                Ok(data) => json_response(stream, serde_json::json!({ "value": data })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // GET /session/{id}/window — 当前窗口句柄（单窗口架构）。
        ("GET", ["session", id, "window"]) => match driver.window_handle(id) {
            Ok(handle) => json_response(stream, serde_json::json!({ "value": handle })),
            Err(error) => driver_error_response(stream, error),
        },
        // GET /session/{id}/screenshot — Take Screenshot（视口 PNG base64）。
        ("GET", ["session", id, "screenshot"]) => match driver.screenshot(id) {
            Ok(data) => json_response(stream, serde_json::json!({ "value": data })),
            Err(error) => driver_error_response(stream, error),
        },
        // GET /session/{id}/window/handle
        ("GET", ["session", id, "window", "handle"]) => match driver.window_handle(id) {
            Ok(handle) => json_response(stream, serde_json::json!({ "value": handle })),
            Err(error) => driver_error_response(stream, error),
        },
        // GET /session/{id}/window/handles
        ("GET", ["session", id, "window", "handles"]) => match driver.window_handles(id) {
            Ok(handles) => json_response(stream, serde_json::json!({ "value": handles })),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/window — Switch To Window（body {"handle": ...}）
        ("POST", ["session", id, "window"]) => {
            let body = match serde_json::from_slice::<serde_json::Value>(&req.body) {
                Ok(value) => value,
                Err(_) => {
                    error_response(stream, 400, "invalid argument", "invalid JSON body");
                    return;
                }
            };
            let Some(handle) = body
                .get("handle")
                .and_then(|value| value.as_str())
                .filter(|text| !text.is_empty())
            else {
                error_response(stream, 400, "invalid argument", "missing window handle");
                return;
            };
            match driver.switch_window(id, handle) {
                Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // DELETE /session/{id}/window — Close Window（返回剩余句柄；关最后窗口删会话）
        ("DELETE", ["session", id, "window"]) => match driver.close_window(id) {
            Ok(handles) => json_response(stream, serde_json::json!({ "value": handles })),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/window/new — New Window（独立 renderer，不切换当前窗口）
        ("POST", ["session", id, "window", "new"]) => {
            let body = match serde_json::from_slice::<serde_json::Value>(&req.body) {
                Ok(value) => value,
                Err(_) => {
                    error_response(stream, 400, "invalid argument", "invalid JSON body");
                    return;
                }
            };
            match driver.new_window(id, body.get("type")) {
                Ok((handle, window_type)) => json_response(
                    stream,
                    serde_json::json!({
                        "value": { "handle": handle, "type": window_type }
                    }),
                ),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // GET /session/{id}/window/rect — Window Rect。
        ("GET", ["session", id, "window", "rect"]) => match driver.window_rect(id) {
            Ok((x, y, width, height)) => json_response(
                stream,
                serde_json::json!({ "value": { "x": x, "y": y, "width": width, "height": height } }),
            ),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/window/rect — Set Window Rect（W3C 部分更新；x/y 记录回显，
        // 宽高生效于视口；非数字/负数/非法类型 → invalid argument，null/缺省保持原值）。
        ("POST", ["session", id, "window", "rect"]) => {
            let body = match serde_json::from_slice::<serde_json::Value>(&req.body) {
                Ok(value) => value,
                Err(_) => {
                    error_response(stream, 400, "invalid argument", "invalid JSON body");
                    return;
                }
            };
            let Some(object) = body.as_object() else {
                error_response(stream, 400, "invalid argument", "window rect must be an object");
                return;
            };
            let parse_coord = |key: &str, allow_negative: bool| -> Result<Option<i64>, String> {
                match object.get(key) {
                    None | Some(serde_json::Value::Null) => Ok(None),
                    Some(value) => {
                        let Some(number) = value.as_f64() else {
                            return Err(format!("{key} must be an integer"));
                        };
                        if !number.is_finite()
                            || (!allow_negative && number < 0.0)
                            || number.abs() > 9_007_199_254_740_991.0
                        {
                            return Err(format!("{key} out of range"));
                        }
                        Ok(Some(number.trunc() as i64))
                    }
                }
            };
            let (x, y, width, height) = match (
                parse_coord("x", true),
                parse_coord("y", true),
                parse_coord("width", false),
                parse_coord("height", false),
            ) {
                (Ok(x), Ok(y), Ok(width), Ok(height)) => (x, y, width, height),
                (Err(message), _, _, _)
                | (_, Err(message), _, _)
                | (_, _, Err(message), _)
                | (_, _, _, Err(message)) => {
                    error_response(stream, 400, "invalid argument", &message);
                    return;
                }
            };
            let width = width.map(|value| value.min(u32::MAX as i64) as u32);
            let height = height.map(|value| value.min(u32::MAX as i64) as u32);
            match driver.set_window_rect(id, x, y, width, height) {
                Ok((x, y, width, height)) => json_response(
                    stream,
                    serde_json::json!({ "value": { "x": x, "y": y, "width": width, "height": height } }),
                ),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // POST /session/{id}/window/maximize
        ("POST", ["session", id, "window", "maximize"]) => match driver.maximize_window(id) {
            Ok((x, y, width, height)) => json_response(
                stream,
                serde_json::json!({ "value": { "x": x, "y": y, "width": width, "height": height } }),
            ),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/window/minimize
        ("POST", ["session", id, "window", "minimize"]) => match driver.minimize_window(id) {
            Ok((x, y, width, height)) => json_response(
                stream,
                serde_json::json!({ "value": { "x": x, "y": y, "width": width, "height": height } }),
            ),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/window/fullscreen
        ("POST", ["session", id, "window", "fullscreen"]) => match driver.fullscreen_window(id) {
            Ok((x, y, width, height)) => json_response(
                stream,
                serde_json::json!({ "value": { "x": x, "y": y, "width": width, "height": height } }),
            ),
            Err(error) => driver_error_response(stream, error),
        },
        // POST /session/{id}/execute/sync — Execute Script in the live page context。
        ("POST", ["session", id, "execute", "sync"]) => {
            let body = serde_json::from_slice::<serde_json::Value>(&req.body).unwrap_or_default();
            let script = body
                .get("script")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string();
            let arguments = body
                .get("args")
                .and_then(|value| value.as_array())
                .cloned()
                .unwrap_or_default();
            if script.is_empty() {
                error_response(stream, 400, "invalid argument", "missing script");
                return;
            }
            if script.len() > 512 * 1024 {
                error_response(stream, 400, "invalid argument", "script exceeds 512 KiB");
                return;
            }
            let maybe_popup = script.contains("window.open");
            if maybe_popup {
                driver.prepare_script_popup(id);
            }
            let result = driver.execute_script(id, script, arguments);
            if maybe_popup {
                driver.finish_script_popup(id);
            }
            match result {
                Ok(value) => json_response(stream, serde_json::json!({ "value": value })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // POST /session/{id}/permissions — Permissions set
        ("POST", ["session", id, "permissions"]) => {
            let body = match parse_json_body(stream, &req.body) {
                Some(value) => value,
                None => return,
            };
            match driver.set_permission(id, &body) {
                Ok(()) => json_response(stream, serde_json::json!({ "value": null })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // GET/POST /session/{id}/privacy — Global Privacy Control
        ("GET", ["session", id, "privacy"]) => match driver.get_privacy(id) {
            Ok(gpc) => json_response(stream, serde_json::json!({ "value": { "gpc": gpc } })),
            Err(error) => driver_error_response(stream, error),
        },
        ("POST", ["session", id, "privacy"]) => {
            let body = match parse_json_body(stream, &req.body) {
                Some(value) => value,
                None => return,
            };
            match driver.set_privacy(id, &body) {
                Ok(gpc) => json_response(stream, serde_json::json!({ "value": { "gpc": gpc } })),
                Err(error) => driver_error_response(stream, error),
            }
        }
        // GET /session/{id} — Get Session Capabilities（capabilities 回读）。
        ("GET", ["session", id]) => match driver.session_capabilities(id) {
            Some(capabilities) => json_response(
                stream,
                serde_json::json!({
                    "value": {
                        "sessionId": id,
                        "capabilities": capabilities.clone(),
                    }
                }),
            ),
            None => error_response(stream, 404, "invalid session id", "session not found"),
        },
        // DELETE /session/{id} — Delete Session
        ("DELETE", ["session", id]) => {
            if driver.delete_session(id) {
                json_response(stream, serde_json::json!({ "value": null }));
            } else {
                error_response(stream, 404, "invalid session id", "session not found");
            }
        }
        _ => error_response(stream, 404, "unknown command", &format!("{} {}", req.method, req.path)),
    }
}

fn main() {
    // WebDriver 是自动化宿主：渲染子进程沿用测试模式契约（runner/自动化宿主注入
    // ZW_RENDERER_AUTOMATION=1），保留 WPT 测试端点依赖的 testdriver 钩子。
    // SAFETY: 单线程启动早期、尚未创建任何线程/会话时设置进程环境。
    unsafe {
        std::env::set_var("ZW_RENDERER_AUTOMATION", "1");
    }
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_writer(std::io::stderr)
        .init();

    let port: u16 = std::env::args()
        .position(|a| a == "--port")
        .and_then(|i| std::env::args().nth(i + 1))
        .and_then(|p| p.parse().ok())
        .unwrap_or(9515);

    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|e| {
        eprintln!("zero-webdriver: 绑定端口 {port} 失败: {e}");
        std::process::exit(1);
    });
    tracing::info!("zero-webdriver 监听 127.0.0.1:{port}（live renderer automation）");

    let mut driver = Driver::new().unwrap_or_else(|error| {
        tracing::error!("zero-webdriver 初始化失败: {}", error.message);
        std::process::exit(1);
    });
    for stream in listener.incoming() {
        match stream {
            Ok(mut stream) => {
                if let Some(req) = read_request(&mut stream) {
                    handle_request(&mut driver, &req, &mut stream);
                }
            }
            Err(e) => tracing::warn!("连接错误: {e}"),
        }
    }
}
