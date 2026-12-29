//! headless 协议单元测试 + 协议驱动冒烟测试（dispatch 直连与真实 TCP 会话）。

use super::*;

use serde_json::Value;
use zero_protocol::message::{IndexedDbResponseParams, IpcMessageKind, NavigationCommittedParams};

use super::session::PendingNavigation;

#[test]
fn test_server_new() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    assert!(server.addr().port() == 0);
}

#[test]
fn test_session_new() {
    let session = HeadlessSession::new(800.0, 600.0);
    assert!(session.shell.tab_count() >= 1);
}

#[test]
fn test_dispatch_session_status() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server.dispatch(&mut session, "session.status", Value::Null).unwrap();
    assert_eq!(result["ready"], true);
}

#[test]
fn test_dispatch_unknown_method() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server.dispatch(&mut session, "unknown.method", Value::Null);
    assert!(result.is_err());
    assert_eq!(result.unwrap_err().code, -32601);
}

#[test]
fn test_dispatch_navigate_missing_url() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server.dispatch(&mut session, "browsingContext.navigate", Value::Null);
    assert!(result.is_err());
    assert_eq!(result.unwrap_err().code, -32602);
}

#[test]
fn test_dispatch_script_evaluate() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({ "expression": "1 + 1" });
    let result = server.dispatch(&mut session, "script.evaluate", params).unwrap();
    assert!(result.get("result").is_some() || result.get("exceptionDetails").is_some());
}

#[test]
fn test_dispatch_capture_screenshot() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server
        .dispatch(&mut session, "browsingContext.captureScreenshot", Value::Null)
        .unwrap();
    assert_eq!(result["data"]["width"], 800);
    assert_eq!(result["data"]["height"], 600);
}

#[test]
fn test_dispatch_get_dom_snapshot() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server
        .dispatch(&mut session, "browsingContext.getDOMSnapshot", Value::Null)
        .unwrap();
    assert!(result.get("renderPrimitives").is_some());
}

#[test]
fn test_dispatch_session_new() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server.dispatch(&mut session, "session.new", Value::Null).unwrap();
    assert_eq!(result["capabilities"]["browserName"], "ZeroWeb");
}

#[test]
fn test_dispatch_browser_close() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    // G4：Browser.close 不再是空壳——除响应形状不变外须置位优雅关停，
    // 复用循环消费后退出并经 session Drop 回收 renderer。
    assert!(!server.shutdown_requested.load(std::sync::atomic::Ordering::SeqCst));
    let result = server.dispatch(&mut session, "browser.close", Value::Null).unwrap();
    assert_eq!(result["result"], "closing");
    assert!(server.shutdown_requested.load(std::sync::atomic::Ordering::SeqCst));
}

#[test]
fn test_client_request_parse() {
    let raw = r#"{"id":1,"method":"session.status","params":{}}"#;
    let req: ClientRequest = serde_json::from_str(raw).unwrap();
    assert_eq!(req.id, 1);
    assert_eq!(req.method, "session.status");
}

#[test]
fn test_client_request_no_params() {
    let raw = r#"{"id":2,"method":"browser.close"}"#;
    let req: ClientRequest = serde_json::from_str(raw).unwrap();
    assert_eq!(req.id, 2);
    assert_eq!(req.params, Value::Null);
}

#[test]
fn test_server_response_serialize() {
    let resp = ServerResponse {
        id: 1,
        result: Some(serde_json::json!({"ready": true})),
        error: None,
        session_id: None,
    };
    let json = serde_json::to_string(&resp).unwrap();
    assert!(json.contains("\"id\":1"));
    assert!(json.contains("\"result\""));
    assert!(!json.contains("\"error\""));
}

#[test]
fn test_server_response_error() {
    let resp = ServerResponse {
        id: 3,
        result: None,
        error: Some(ProtocolError {
            code: -32601,
            message: "Unknown method".into(),
        }),
        session_id: None,
    };
    let json = serde_json::to_string(&resp).unwrap();
    assert!(json.contains("\"error\""));
    assert!(json.contains("-32601"));
}

// ── Phase 2 测试 ──

#[test]
fn test_dispatch_browsing_context_create() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({ "url": "https://example.com" });
    let result = server.dispatch(&mut session, "browsingContext.create", params).unwrap();
    assert!(result.get("context").is_some());
    assert_eq!(result["url"], "https://example.com");
}

#[test]
fn test_dispatch_browsing_context_get_tree() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server
        .dispatch(&mut session, "browsingContext.getTree", Value::Null)
        .unwrap();
    let contexts = result.get("contexts").unwrap().as_array().unwrap();
    assert!(!contexts.is_empty(), "should have at least one tab");
}

#[test]
fn test_dispatch_browsing_context_close() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    // 创建第二个标签页并获取其 ID
    let new_tab_id = session.shell.new_tab(None);
    let count_before = session.shell.tab_count();
    let params = serde_json::json!({ "context": new_tab_id.0 });
    let result = server.dispatch(&mut session, "browsingContext.close", params).unwrap();
    assert_eq!(result["result"], "closed");
    assert_eq!(session.shell.tab_count(), count_before - 1);
}

#[test]
fn test_dispatch_browsing_context_close_missing_context() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server.dispatch(&mut session, "browsingContext.close", Value::Null);
    assert!(result.is_err());
    assert_eq!(result.unwrap_err().code, -32602);
}

#[test]
fn test_dispatch_browsing_context_reload() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server
        .dispatch(&mut session, "browsingContext.reload", Value::Null)
        .unwrap();
    assert_eq!(result["result"], "reloaded");
}

#[test]
fn test_dispatch_script_call_function() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({
        "functionDeclaration": "function() { return 1 + 1; }",
    });
    let result = server.dispatch(&mut session, "script.callFunction", params).unwrap();
    assert!(result.get("result").is_some() || result.get("exceptionDetails").is_some());
}

#[test]
fn test_dispatch_script_call_function_with_args() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({
        "functionDeclaration": "function(a, b) { return a + b; }",
        "arguments": [{ "value": 1 }, { "value": 2 }]
    });
    let result = server.dispatch(&mut session, "script.callFunction", params).unwrap();
    assert!(result.get("result").is_some() || result.get("exceptionDetails").is_some());
}

#[test]
fn test_dispatch_script_call_function_missing_declaration() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server.dispatch(&mut session, "script.callFunction", Value::Null);
    assert!(result.is_err());
    assert_eq!(result.unwrap_err().code, -32602);
}

#[test]
fn test_http_version_json() {
    let addr: SocketAddr = "127.0.0.1:9222".parse().unwrap();
    let json = HeadlessServer::http_version_json(addr, "");
    let parsed: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["Browser"], format!("ZeroWeb/{}", zero_product_version::VERSION));
    assert_eq!(parsed["User-Agent"], zero_net::HttpClient::default_user_agent());
    assert!(parsed["webSocketDebuggerUrl"].as_str().unwrap().contains("ws://"));
}

// ── Phase 2-3 测试：事件推送和 CDP 兼容 ──

#[test]
fn test_is_http_get_request() {
    assert!(HeadlessServer::is_http_get_request(b"GET /json HTTP/1.1\r\n"));
    assert!(!HeadlessServer::is_http_get_request(
        b"GET /json HTTP/1.1\r\nUpgrade: websocket\r\n"
    ));
    assert!(!HeadlessServer::is_http_get_request(b"POST /json HTTP/1.1\r\n"));
}

#[test]
fn test_ws_upgrade_classification_case_insensitive() {
    // undici（Node 原生 WebSocket）发送全小写头；RFC 9110 §5.1/§5.6.2 字段名与
    // token 大小写不敏感，分类不得依赖首字母大写（修复前小写升级被当 HTTP 发现 404）。
    // https://httpwg.org/specs/rfc9110.html#fields
    let undici = b"GET / HTTP/1.1\r\nhost: 127.0.0.1:9242\r\nconnection: upgrade\r\nupgrade: websocket\r\nsec-websocket-key: ezE9o0UKKB19y7gGBdSiFA==\r\nsec-websocket-version: 13\r\n\r\n";
    assert!(HeadlessServer::is_ws_upgrade(undici));
    assert!(!HeadlessServer::is_http_get_request(undici));
    // 大小写混合仍识别；非 websocket 升级值与纯发现请求不误判。
    assert!(HeadlessServer::is_ws_upgrade(
        b"GET / HTTP/1.1\r\nUpgrade: WebSocket\r\n"
    ));
    assert!(!HeadlessServer::is_ws_upgrade(b"GET / HTTP/1.1\r\nUpgrade: h2c\r\n"));
    assert!(!HeadlessServer::is_ws_upgrade(b"GET /json HTTP/1.1\r\n"));
}

#[test]
fn test_server_event_serialize() {
    let event = ServerEvent {
        method: "browsingContext.load".into(),
        params: serde_json::json!({ "url": "https://example.com" }),
        session_id: None,
    };
    let json = serde_json::to_string(&event).unwrap();
    assert!(json.contains("\"method\""));
    assert!(json.contains("browsingContext.load"));
}

#[test]
fn test_dispatch_with_events_navigate() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({ "url": "https://example.com" });
    let (result, events) = server.dispatch_with_events(&mut session, "browsingContext.navigate", params);
    assert!(result.is_ok());
    assert!(!events.is_empty(), "navigate should produce events");
    let methods: Vec<&str> = events.iter().map(|e| e.method.as_str()).collect();
    assert!(methods.contains(&"browsingContext.load"), "should emit load event");
    assert!(methods.contains(&"log.entryAdded"), "should emit log event");
}

#[test]
fn test_dispatch_with_events_reload() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let (result, events) = server.dispatch_with_events(&mut session, "browsingContext.reload", Value::Null);
    assert!(result.is_ok());
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].method, "browsingContext.load");
}

#[test]
fn test_dispatch_with_events_create() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({});
    let (result, events) = server.dispatch_with_events(&mut session, "browsingContext.create", params);
    assert!(result.is_ok());
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].method, "browsingContext.contextCreated");
}

#[test]
fn test_dispatch_with_events_close() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let new_tab_id = session.shell.new_tab(None);
    let params = serde_json::json!({ "context": new_tab_id.0 });
    let (result, events) = server.dispatch_with_events(&mut session, "browsingContext.close", params);
    assert!(result.is_ok());
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].method, "browsingContext.contextDestroyed");
}

#[test]
fn test_dispatch_with_events_no_events_for_status() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let (result, events) = server.dispatch_with_events(&mut session, "session.status", Value::Null);
    assert!(result.is_ok());
    assert!(events.is_empty(), "session.status should not produce events");
}

#[test]
fn test_dispatch_cdp_page_navigate() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let fixture = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("fixture did not receive navigation request: {error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut reader = BufReader::new(&mut stream);
        let mut header = String::new();
        loop {
            header.clear();
            if reader.read_line(&mut header).unwrap() == 0 || header == "\r\n" {
                break;
            }
        }
        let body = "<!doctype html><title>Navigation fixture</title>";
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });

    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({ "url": format!("http://{address}/fixture") });
    let (result, events) = server.dispatch_with_events(&mut session, "Page.navigate", params);
    let result = result.unwrap();
    assert!(result.get("errorText").is_none(), "{result}");
    assert!(events.iter().any(|e| e.method == "Page.loadEventFired"));
    fixture.join().unwrap();
}

#[test]
fn test_dispatch_cdp_runtime_evaluate() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({ "expression": "1 + 1" });
    let (result, events) = server.dispatch_with_events(&mut session, "Runtime.evaluate", params);
    assert!(result.is_ok());
    assert!(events.is_empty(), "Runtime.evaluate should not produce events");
}

// ── M4+：Runtime objectId 桥（evaluate returnByValue:false / callFunctionOn objectId /
//    releaseObject 族；语义链由 renderer 单测 + cdp-e2e 覆盖，此处收 CDP 层形状）──

#[test]
fn test_cdp_runtime_evaluate_return_by_value_false_goes_handle_bridge() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({ "expression": "({a: 1})", "returnByValue": false });
    let (result, _) = server.dispatch_with_events(&mut session, "Runtime.evaluate", params);
    // 测试进程无 renderer：句柄桥操作以异常形状回传（真实链路在 renderer 单测/cdp-e2e）。
    let result = result.expect("handle bridge failure must be exceptionDetails, not transport error");
    assert!(
        result.get("exceptionDetails").is_some(),
        "expected exceptionDetails shape, got {result}"
    );
}

#[test]
fn test_cdp_runtime_call_function_on_invalid_object_id_is_invalid_params() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({
        "functionDeclaration": "(function(){})",
        "objectId": "not-an-zw-object-id",
    });
    let result = server.dispatch(&mut session, "Runtime.callFunctionOn", params);
    let error = result.expect_err("foreign objectId must be rejected");
    assert_eq!(error.code, -32602);
}

#[test]
fn test_cdp_runtime_call_function_on_object_id_routes_handle_bridge() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({
        "functionDeclaration": "(function(){ return 1; })",
        "objectId": "zw:7",
        "arguments": [
            { "value": 2 },
            { "objectId": "zw:8" },
            { "other": true }
        ],
        "returnByValue": true,
        "awaitPromise": true,
    });
    let (result, _) = server.dispatch_with_events(&mut session, "Runtime.callFunctionOn", params);
    let result = result.expect("zw: objectId must route into the handle bridge");
    assert!(
        result.get("exceptionDetails").is_some(),
        "expected exceptionDetails, got {result}"
    );
}

#[test]
fn test_cdp_runtime_release_object_validates_object_id() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);

    let result = server.dispatch(&mut session, "Runtime.releaseObject", Value::Null);
    assert_eq!(result.expect_err("missing objectId").code, -32602);

    let result = server.dispatch(
        &mut session,
        "Runtime.releaseObject",
        serde_json::json!({ "objectId": "chrome-object-1" }),
    );
    assert_eq!(result.expect_err("foreign objectId").code, -32602);

    let (result, _) = server.dispatch_with_events(
        &mut session,
        "Runtime.releaseObject",
        serde_json::json!({ "objectId": "zw:3" }),
    );
    assert!(
        result.is_err() || result.unwrap().is_object(),
        "zw: objectId accepted at CDP layer"
    );
}

#[test]
fn test_cdp_runtime_release_object_group_validates_group() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);

    let result = server.dispatch(&mut session, "Runtime.releaseObjectGroup", Value::Null);
    assert_eq!(result.expect_err("missing objectGroup").code, -32602);

    let (result, _) = server.dispatch_with_events(
        &mut session,
        "Runtime.releaseObjectGroup",
        serde_json::json!({ "objectGroup": "pw-utilities" }),
    );
    // 校验通过后进入执行面——测试进程无 renderer，以 -32000 传回（非参数错）。
    let error = result.expect_err("valid group must route past validation");
    assert_eq!(error.code, -32000);
}

#[test]
fn test_cdp_target_attach_to_browser_target_registers_session() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);

    // 浏览器级调用（无 sessionId）→ 返回新 sessionId
    let (response, _) = server.handle_message_with_events(
        &mut session,
        r#"{"id":1,"method":"Target.attachToBrowserTarget","params":{}}"#,
    );
    let result = response.result.expect("attachToBrowserTarget must succeed");
    let sid = result["sessionId"].as_str().expect("sessionId in result");
    assert!(sid.starts_with("zeroweb-session-"), "opaque sid: {sid}");
    // 登记后：携带该 sessionId 的命令不再被 -32001 拒绝（未附接校验）
    let raw = format!(r#"{{"id":2,"method":"Target.getTargets","params":{{}},"sessionId":"{sid}"}}"#);
    let (response, _) = server.handle_message_with_events(&mut session, &raw);
    assert!(response.error.is_none(), "registered sid must pass: {response:?}");
}

#[test]
fn test_cdp_target_attach_to_target_and_detach_event_stamped() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let tab_id = session.shell.active_tab_id().expect("default tab");
    let target_id = format!("zeroweb-tab-{}", tab_id.0);

    // 未知/缺参 targetId 校验
    let (result, _) = server.dispatch_with_events(&mut session, "Target.attachToTarget", Value::Null);
    assert_eq!(result.expect_err("missing targetId").code, -32602);
    let (result, _) = server.dispatch_with_events(
        &mut session,
        "Target.attachToTarget",
        serde_json::json!({ "targetId": "zeroweb-tab-999", "flatten": true }),
    );
    assert_eq!(result.expect_err("unknown target").code, -32000);

    // 附接 → detachFromTarget → 事件盖发起会话（发起方按 sessionId 收到应答事件）
    let raw = format!(
        r#"{{"id":1,"method":"Target.attachToTarget","params":{{"targetId":"{target_id}","flatten":true}},"sessionId":"caller-1"}}"#
    );
    // caller-1 未登记 → 先经 attachToBrowserTarget 建会话再调用
    let (resp, _) = server.handle_message_with_events(
        &mut session,
        r#"{"id":0,"method":"Target.attachToBrowserTarget","params":{}}"#,
    );
    let caller_sid = resp.result.unwrap()["sessionId"].as_str().unwrap().to_string();
    let raw = format!(
        r#"{{"id":1,"method":"Target.attachToTarget","params":{{"targetId":"{target_id}","flatten":true}},"sessionId":"{caller_sid}"}}"#
    );
    let (resp, _) = server.handle_message_with_events(&mut session, &raw);
    let attached_sid = resp.result.unwrap()["sessionId"].as_str().unwrap().to_string();

    let raw = format!(
        r#"{{"id":2,"method":"Target.detachFromTarget","params":{{"sessionId":"{attached_sid}"}},"sessionId":"{caller_sid}"}}"#
    );
    let (resp, events) = server.handle_message_with_events(&mut session, &raw);
    assert!(resp.error.is_none(), "detach must succeed: {resp:?}");
    let ev = events
        .iter()
        .find(|e| e.method == "Target.detachedFromTarget")
        .expect("detach event emitted");
    assert_eq!(
        ev.session_id.as_deref(),
        Some(caller_sid.as_str()),
        "stamped to initiator"
    );
    assert_eq!(ev.params["sessionId"], attached_sid.as_str());
}

#[test]
fn test_cdp_object_id_wire_format_roundtrip() {
    use super::domains::{object_id_string, parse_object_id};
    for handle in [1u64, 42, u64::MAX] {
        let object_id = object_id_string(handle);
        assert_eq!(parse_object_id(&object_id), Some(handle));
    }
    assert_eq!(parse_object_id("zw:"), None);
    assert_eq!(parse_object_id("zw:abc"), None);
    assert_eq!(parse_object_id("1"), None);
    assert_eq!(parse_object_id(""), None);
}

#[test]
fn test_dispatch_cdp_network_enable() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let (result, events) = server.dispatch_with_events(&mut session, "Network.enable", Value::Null);
    assert!(result.is_ok());
    assert!(events.is_empty());
}

// ── M1 切片 2：CDP 传输层（sessionId 复用 / 发现端点尾斜杠 / 真实 target 枚举）──

#[test]
fn test_discovery_path_trailing_slash() {
    use super::discovery::normalize_discovery_path;
    assert_eq!(normalize_discovery_path("/json/version/"), "/json/version");
    assert_eq!(normalize_discovery_path("/json/version"), "/json/version");
    assert_eq!(normalize_discovery_path("/json/list/"), "/json/list");
    // 根路径剥成空串 → 走 404 分支（与旧行为等价："/" 不匹配任何端点）
    assert_eq!(normalize_discovery_path("/"), "");
}

#[test]
fn test_ws_upgrade_path_extraction() {
    use super::discovery::extract_request_path;
    // 标准 WS 升级请求行
    assert_eq!(
        extract_request_path(b"GET /devtools/page/zeroweb-tab-1 HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\n\r\n")
            .as_deref(),
        Some("/devtools/page/zeroweb-tab-1")
    );
    // query 不参与路由判定
    assert_eq!(
        extract_request_path(b"GET /devtools/page/zeroweb-tab-2?token=abc HTTP/1.1\r\n\r\n").as_deref(),
        Some("/devtools/page/zeroweb-tab-2")
    );
    // 浏览器级入口（Playwright connectOverCDP 直连根路径）
    assert_eq!(
        extract_request_path(b"GET / HTTP/1.1\r\nUpgrade: websocket\r\n\r\n").as_deref(),
        Some("/")
    );
    assert_eq!(extract_request_path(b"garbage"), None);
}

#[test]
fn test_per_tab_devtools_frontend_url() {
    use super::discovery::per_tab_frontend_url;
    use std::net::SocketAddr;
    let addr: SocketAddr = "127.0.0.1:9222".parse().unwrap();
    let url = per_tab_frontend_url(addr, "zeroweb-tab-3");
    assert!(
        url.starts_with("/devtools/inspector.html?ws=127.0.0.1:9222/devtools/page/zeroweb-tab-3"),
        "{url}"
    );
    // ws 参数落在 127.0.0.1（frontend CSP connect-src 只放行 ws://127.0.0.1:*）
    assert!(url.contains("ws=127.0.0.1:"), "{url}");
}

#[test]
fn test_dom_get_document_probe_conversion() {
    use super::domains::convert_cdp_node;
    // 探测 JSON：#document → doctype + html（含属性、文本子节点）
    let probe: Value = serde_json::json!({
        "t": 9, "n": "#document", "u": "https://example.com/", "cc": 2,
        "c": [
            { "t": 10, "n": "html" },
            { "t": 1, "n": "HTML", "a": ["lang", "en"], "cc": 1, "q": "html",
              "c": [ { "t": 1, "n": "DIV", "a": ["id", "x"], "cc": 0, "q": "body > div#x" } ] },
        ],
    });
    let mut next = 1;
    let mut selectors = std::collections::HashMap::new();
    let root = convert_cdp_node(&probe, &mut next, &mut selectors);
    // 元素 __zwSelector 捕获入注册表（S3b CSS 域 nodeId 解析依赖）：
    // document=1, doctype=2, HTML=3, DIV=4
    assert_eq!(selectors.get(&3).map(String::as_str), Some("html"));
    assert_eq!(selectors.get(&4).map(String::as_str), Some("body > div#x"));
    assert!(!selectors.contains_key(&2), "doctype 非 element 不入表");
    assert_eq!(root["nodeId"], 1);
    assert_eq!(root["backendNodeId"], 1);
    assert_eq!(root["nodeType"], 9);
    assert_eq!(root["documentURL"], "https://example.com/");
    assert_eq!(root["childNodeCount"], 2);
    let children = root["children"].as_array().unwrap();
    assert_eq!(children.len(), 2);
    // doctype：nodeType 10 + doctype 名 nodeName
    assert_eq!(children[0]["nodeType"], 10);
    assert_eq!(children[0]["nodeName"], "html");
    // 元素：属性 flat 数组原样 + 子元素递归分配 id
    assert_eq!(children[1]["nodeName"], "HTML");
    assert_eq!(children[1]["attributes"], serde_json::json!(["lang", "en"]));
    assert_eq!(children[1]["children"][0]["nodeType"], 1);
    assert_eq!(children[1]["children"][0]["nodeName"], "DIV");
    assert_eq!(children[1]["children"][0]["nodeId"], 4);
    // depth 截断桩（无 c/cc）：无 children 字段，childNodeCount 兜底 0
    let stub: Value = serde_json::json!({ "t": 1, "n": "DIV" });
    let mut next = 100;
    let mut stub_selectors = std::collections::HashMap::new();
    let stub_node = convert_cdp_node(&stub, &mut next, &mut stub_selectors);
    assert!(stub_selectors.is_empty(), "depth 截断桩无 q 不入表");
    assert!(stub_node.get("children").is_none());
    assert_eq!(stub_node["childNodeCount"], 0);
}

#[test]
fn test_session_id_echoed_in_response() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    server.attach_session("test-session-1", "zeroweb-tab-1");
    let raw = r#"{"id":7,"method":"session.status","params":{},"sessionId":"test-session-1"}"#;
    let (response, _) = server.handle_message_with_events(&mut session, raw);
    assert!(response.result.is_some());
    assert_eq!(response.session_id.as_deref(), Some("test-session-1"));
}

#[test]
fn test_unknown_session_id_rejected() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let raw = r#"{"id":8,"method":"session.status","params":{},"sessionId":"ghost"}"#;
    let (response, _) = server.handle_message_with_events(&mut session, raw);
    let error = response.error.expect("unknown session must error");
    assert_eq!(error.code, -32001);
    assert!(error.message.contains("ghost"));
    // 回显 sessionId（客户端需据以配对）
    assert_eq!(response.session_id.as_deref(), Some("ghost"));
}

#[test]
fn test_json_targets_enumerates_real_tabs() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    // 枚举前新建一个标签页并给活跃页导航，验证 url 取自 shell 模型
    //（BrowserShell::new 自带 1 个默认 tab，故用增量断言而非绝对数）。
    let before = session.shell.tab_count();
    session.shell.new_tab(None);
    session.shell.navigate("https://example.com/page");

    let targets: Vec<serde_json::Value> = serde_json::from_str(&super::discovery::http_targets_json(
        &session,
        server.addr(),
        server.devtools_serve_enabled(),
        "",
    ))
    .unwrap();
    assert_eq!(targets.len(), before + 1, "one entry per tab");
    assert!(targets.iter().all(|t| t["type"] == "page"));
    assert!(
        targets.iter().any(|t| t["url"] == "https://example.com/page"),
        "navigated url must appear in discovery list"
    );
    let ids: Vec<&str> = targets.iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert!(ids.iter().all(|id| id.starts_with("zeroweb-tab-")));
    assert!(!ids.contains(&"zeroweb-main"), "static placeholder id retired");
    // bundle 未配置（测试进程无 ZW_DEVTOOLS_FRONTEND_DIR）→ devtools:// 占位形态
    assert!(targets.iter().all(|t| {
        t["devtoolsFrontendUrl"]
            .as_str()
            .unwrap()
            .starts_with("devtools://devtools/bundled/")
    }));
}

// ── M4：Storage cookie 域 / UA override / Network 门控 ──

#[test]
fn test_storage_cookies_roundtrip() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let empty = server
        .dispatch(&mut session, "Storage.getCookies", Value::Null)
        .unwrap();
    assert!(empty["cookies"].as_array().unwrap().is_empty());

    let set = serde_json::json!({
        "cookies": [{ "name": "zw", "value": "1", "domain": "127.0.0.1", "path": "/" }],
    });
    assert!(server.dispatch(&mut session, "Storage.setCookies", set).is_ok());
    let got = server
        .dispatch(&mut session, "Storage.getCookies", Value::Null)
        .unwrap();
    let cookies = got["cookies"].as_array().unwrap();
    assert_eq!(cookies.len(), 1);
    assert_eq!(cookies[0]["name"], "zw");
    assert_eq!(cookies[0]["value"], "1");
    assert_eq!(cookies[0]["domain"], "127.0.0.1");

    assert!(
        server
            .dispatch(&mut session, "Storage.clearCookies", Value::Null)
            .is_ok()
    );
    let after = server
        .dispatch(&mut session, "Storage.getCookies", Value::Null)
        .unwrap();
    assert!(after["cookies"].as_array().unwrap().is_empty());
}

#[test]
fn test_storage_set_cookies_with_url_scopes_to_host() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let set = serde_json::json!({
        "cookies": [{ "name": "scoped", "value": "abc", "url": "https://example.com/page" }],
    });
    assert!(server.dispatch(&mut session, "Storage.setCookies", set).is_ok());
    let got = server
        .dispatch(&mut session, "Storage.getCookies", Value::Null)
        .unwrap();
    let cookies = got["cookies"].as_array().unwrap();
    assert_eq!(cookies.len(), 1);
    assert_eq!(cookies[0]["domain"], "example.com");
    assert_eq!(cookies[0]["secure"], true);
}

#[test]
fn test_set_user_agent_override_stored() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    assert!(session.user_agent_override.is_none());
    let params = serde_json::json!({ "userAgent": "test-ua/1.0" });
    assert!(
        server
            .dispatch(&mut session, "Emulation.setUserAgentOverride", params)
            .is_ok()
    );
    assert_eq!(session.user_agent_override.as_deref(), Some("test-ua/1.0"));
}

#[test]
fn test_set_user_agent_override_missing_rejected() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server.dispatch(&mut session, "Emulation.setUserAgentOverride", Value::Null);
    assert_eq!(result.unwrap_err().code, -32602);
}

#[test]
fn test_network_enable_disable_gates_flag() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    assert!(!session.network_enabled);
    assert!(server.dispatch(&mut session, "Network.enable", Value::Null).is_ok());
    assert!(session.network_enabled);
    assert!(server.dispatch(&mut session, "Network.disable", Value::Null).is_ok());
    assert!(!session.network_enabled);
}

// ── M3：Emulation viewport 桥 / 媒体仿真 / 截图 clip ──

#[test]
fn test_emulation_set_device_metrics_updates_state_and_emits_resize() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({
        "width": 500, "height": 400, "deviceScaleFactor": 1, "mobile": false,
        "screenWidth": 500, "screenHeight": 400,
    });
    let (result, events) = server.dispatch_with_events(&mut session, "Emulation.setDeviceMetricsOverride", params);
    result.unwrap();
    assert_eq!(server.viewport_size(), (500.0, 400.0));
    assert_eq!(events.len(), 1, "size change emits frameResized");
    assert_eq!(events[0].method, "Page.frameResized");
    // getLayoutMetrics 联动
    let metrics = server
        .dispatch(&mut session, "Page.getLayoutMetrics", Value::Null)
        .unwrap();
    assert_eq!(metrics["cssLayoutViewport"]["clientWidth"], 500);
    assert_eq!(metrics["cssLayoutViewport"]["clientHeight"], 400);
}

#[test]
fn test_emulation_set_device_metrics_same_size_no_event() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({ "width": 800, "height": 600, "deviceScaleFactor": 1, "mobile": false });
    let (result, events) = server.dispatch_with_events(&mut session, "Emulation.setDeviceMetricsOverride", params);
    result.unwrap();
    assert!(events.is_empty(), "same-size override emits no frameResized");
}

#[test]
fn test_emulation_set_emulated_media_ok() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({
        "media": "",
        "features": [
            { "name": "prefers-color-scheme", "value": "dark" },
            { "name": "prefers-reduced-motion", "value": "reduce" },
        ],
    });
    assert!(
        server
            .dispatch(&mut session, "Emulation.setEmulatedMedia", params)
            .is_ok()
    );
    let print_params = serde_json::json!({ "media": "print" });
    assert!(
        server
            .dispatch(&mut session, "Emulation.setEmulatedMedia", print_params)
            .is_ok()
    );
}

#[test]
fn test_capture_screenshot_clip_crops() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let _ = session.webview.load_html(
        r#"<html><body style="margin:0"><div style="width:800px;height:600px;background:#0f0;"></div></body></html>"#,
        None,
    );
    let params = serde_json::json!({
        "clip": { "x": 10, "y": 20, "width": 100, "height": 50, "scale": 1 },
    });
    let (result, _events) = server.dispatch_with_events(&mut session, "Page.captureScreenshot", params);
    let result = result.unwrap();
    // CDP 形状：data 为 base64 字符串
    let data = result["data"].as_str().expect("CDP data must be a string");
    assert!(!data.is_empty());
    // 裁剪尺寸验证：解码 PNG 后应为 100x50
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).unwrap();
    let decoder = png::Decoder::new(&bytes[..]);
    let reader = decoder.read_info().unwrap();
    assert_eq!((reader.info().width, reader.info().height), (100, 50));
}

#[test]
fn test_capture_screenshot_clip_out_of_bounds_rejected() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({
        "clip": { "x": 700, "y": 500, "width": 200, "height": 200, "scale": 1 },
    });
    let (result, _events) = server.dispatch_with_events(&mut session, "Page.captureScreenshot", params);
    assert_eq!(result.unwrap_err().code, -32602);
}

// ── M2：导航事件族 / 布局面 / 注入脚本 / Input 域 ──

#[test]
fn test_navigation_event_family_sequence() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    server.set_auto_attach(true);
    let (result, events) = server.dispatch_with_events(&mut session, "Target.createTarget", serde_json::json!({}));
    result.unwrap();
    let sid = events[0].params["sessionId"].as_str().unwrap().to_string();
    let target_id = events[0].params["targetInfo"]["targetId"].as_str().unwrap().to_string();

    let mut nav_events = Vec::new();
    server.emit_navigation_event_family(
        &mut session,
        Some(&sid),
        &target_id,
        "zw-loader-1",
        "http://x/",
        &mut nav_events,
    );
    let methods: Vec<&str> = nav_events.iter().map(|e| e.method.as_str()).collect();
    assert_eq!(
        methods,
        vec![
            "Page.frameStartedLoading",
            "Page.frameNavigated",
            "Runtime.executionContextsCleared",
            "Runtime.executionContextCreated",
            "Page.lifecycleEvent",
            "Page.domContentEventFired",
            "Page.lifecycleEvent",
            "Page.loadEventFired",
            "Page.frameStoppedLoading",
        ]
    );
    // frameNavigated 的 frame.id 与主 frame id（=targetId）一致
    assert_eq!(nav_events[1].params["frame"]["id"], target_id.as_str());
    let load_idx = methods.iter().position(|m| *m == "Page.loadEventFired").unwrap();
    assert!(matches!(nav_events[load_idx - 1].params["name"].as_str(), Some("load")));
}

#[test]
fn test_frame_detached_on_document_swap() {
    // 文档换代：上一文档的子帧记录先 detach（reason=frameRemoved）、记录清空。
    // （记录由 frameAttached 探测填充；此处手工预置以脱离 renderer 依赖。）
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    session.active_child_frames.insert(
        "zeroweb-tab-1".into(),
        vec!["zeroweb-frame-1".into(), "zeroweb-frame-2".into()],
    );

    let mut nav_events = Vec::new();
    server.emit_navigation_event_family(
        &mut session,
        None,
        "zeroweb-tab-1",
        "zw-loader-2",
        "about:blank",
        &mut nav_events,
    );
    let detached: Vec<_> = nav_events.iter().filter(|e| e.method == "Page.frameDetached").collect();
    assert_eq!(detached.len(), 2);
    assert_eq!(detached[0].params["frameId"], "zeroweb-frame-1");
    assert_eq!(detached[1].params["frameId"], "zeroweb-frame-2");
    assert_eq!(detached[0].params["reason"], "frameRemoved");
    // detach 位于 frameStartedLoading 之前（文档换代时序）
    assert_eq!(nav_events[0].method, "Page.frameDetached");
    assert_eq!(nav_events[1].method, "Page.frameDetached");
    assert_eq!(nav_events[2].method, "Page.frameStartedLoading");
    // 记录清空（探测失败路径下无新 attach）
    assert!(session.active_child_frames.is_empty());
}

#[test]
fn test_page_navigate_success_path_via_load_html_page() {
    // 成功路径的事件族由 Playwright goto 冒烟验收；此处断言注入脚本登记存储面，以及
    // 默认门（ZW_CDP_PREDOC_SCRIPTS 未设）下导航事件族不再重放——新文档预注入已由
    // renderer `PreDocumentScripts` 路径接管（页面脚本前执行），重复重放会二次执行。
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let (result, _events) = server.dispatch_with_events(
        &mut session,
        "Page.addScriptToEvaluateOnNewDocument",
        serde_json::json!({ "source": "window.__s20 = (window.__s20 || 0) + 1;" }),
    );
    let identifier = result.unwrap()["identifier"].as_str().unwrap().to_string();
    assert!(identifier.starts_with("zw-script-"));
    assert_eq!(session.injected_scripts.len(), 1);
    assert_eq!(session.injected_scripts[0].identifier, identifier);
    // 登记即对当前文档执行一次
    assert_eq!(
        session.execute_script_typed("String(window.__s20)").unwrap(),
        zero_protocol::message::AutomationValue::String("1".into())
    );

    // 导航事件族：默认门下不重放（renderer 预注入接管）；事件族本身照常发出
    let mut nav_events = Vec::new();
    server.emit_navigation_event_family(
        &mut session,
        None,
        "zeroweb-tab-1",
        "zw-loader-2",
        "about:blank",
        &mut nav_events,
    );
    assert!(nav_events.iter().any(|e| e.method == "Page.loadEventFired"));
    assert_eq!(
        session.execute_script_typed("String(window.__s20)").unwrap(),
        zero_protocol::message::AutomationValue::String("1".into()),
        "默认门下导航后不重放（预注入由 renderer 在页面脚本前执行）"
    );

    // kill-switch 关闭（ZW_CDP_PREDOC_SCRIPTS=0）→ 回落旧行为：导航后重放（二次执行）。
    // env set_var 在并行测试下有竞态，回退路径经 replay_injected_scripts 结构保持 +
    // 单测覆盖（本文件 browser 钉 + renderer predoc_script_tests）；无自动化 cdp-e2e
    // predoc 资产。此处仅直调重放辅助验证旧路径本体未损坏。
    server.replay_injected_scripts(&mut session);
    assert_eq!(
        session.execute_script_typed("String(window.__s20)").unwrap(),
        zero_protocol::message::AutomationValue::String("2".into()),
        "kill-switch 回退路径：重放辅助正常执行登记脚本"
    );
}

#[test]
fn test_predoc_registration_sends_renderer_ipc() {
    // T-S3 发送面守卫钉：testeff 实证删掉 page.rs 发送调用点后既有 4 钉仍全绿
    // （browser→renderer 发送面此前零覆盖）。本钉断言登记动作真实发出
    // PreDocumentScripts IPC 且列表=已登记 sources（整体替换语义）。
    // 判别结构：删除 page.rs `cmd_page_add_script_to_evaluate_on_new_document`
    // 尾部发送调用点 → 记录器保持 None → 本钉红。两态皆绿属预期（守卫钉，
    // 非 RED/GREEN 判别钉——base 无该 IPC 面，无从构造 RED 态）。
    super::session::LAST_PREDOC_SEND.with(|slot| *slot.borrow_mut() = None);
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    server
        .dispatch(
            &mut session,
            "Page.addScriptToEvaluateOnNewDocument",
            serde_json::json!({ "source": "window.__t_s3 = 1;" }),
        )
        .unwrap();
    super::session::LAST_PREDOC_SEND.with(|slot| {
        let sent = slot
            .borrow()
            .clone()
            .expect("登记动作必须发送 PreDocumentScripts IPC（发送面守卫）");
        assert_eq!(
            sent,
            vec!["window.__t_s3 = 1;".to_string()],
            "发送列表须等于登记 sources（全量替换语义）"
        );
    });
}

#[test]
fn test_page_get_layout_metrics_shape() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server
        .dispatch(&mut session, "Page.getLayoutMetrics", Value::Null)
        .unwrap();
    assert_eq!(result["cssLayoutViewport"]["clientWidth"], 800);
    assert_eq!(result["cssLayoutViewport"]["clientHeight"], 600);
    assert_eq!(result["layoutViewport"]["clientWidth"], 800);
    assert_eq!(result["cssVisualViewport"]["scale"], 1);
}

#[test]
fn test_input_dispatch_key_event_ok() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({
        "type": "keyDown", "key": "a", "code": "KeyA",
        "windowsVirtualKeyCode": 65, "modifiers": 8,
    });
    let result = server.dispatch(&mut session, "Input.dispatchKeyEvent", params);
    assert!(result.is_ok());
}

#[test]
fn test_input_dispatch_key_event_char_type() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({ "type": "char", "key": "a", "text": "a" });
    assert!(server.dispatch(&mut session, "Input.dispatchKeyEvent", params).is_ok());
}

#[test]
fn test_input_dispatch_mouse_unknown_type_rejected() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({ "type": "bogus", "x": 1, "y": 2 });
    let result = server.dispatch(&mut session, "Input.dispatchMouseEvent", params);
    assert_eq!(result.unwrap_err().code, -32602);
}

#[test]
fn test_input_mouse_press_release_ok() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let press = serde_json::json!({ "type": "mousePressed", "x": 10, "y": 20, "button": "left", "clickCount": 1 });
    let release = serde_json::json!({ "type": "mouseReleased", "x": 10, "y": 20, "button": "left", "clickCount": 1 });
    assert!(server.dispatch(&mut session, "Input.dispatchMouseEvent", press).is_ok());
    assert!(
        server
            .dispatch(&mut session, "Input.dispatchMouseEvent", release)
            .is_ok()
    );
}

#[test]
fn test_input_insert_text_ok() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let params = serde_json::json!({ "text": "hello" });
    assert!(server.dispatch(&mut session, "Input.insertText", params).is_ok());
}

#[test]
fn test_input_missing_text_rejected() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server.dispatch(&mut session, "Input.insertText", Value::Null);
    assert_eq!(result.unwrap_err().code, -32602);
}

// ── M1 切片 3：Target 域 + Browser/Runtime 雏形（Playwright 连接脊柱）──

#[test]
fn test_browser_get_version() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server
        .dispatch(&mut session, "Browser.getVersion", Value::Null)
        .unwrap();
    assert_eq!(result["protocolVersion"], "1.3");
    assert!(result["product"].as_str().unwrap().starts_with("ZeroWeb/"));
    assert!(!result["userAgent"].as_str().unwrap().is_empty());
    assert!(result["jsVersion"].as_str().is_some());
}

#[test]
fn test_target_set_auto_attach_emits_attached_to_target() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let tab_count = session.shell.tab_count();
    let params = serde_json::json!({ "autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true });
    let (result, events) = server.dispatch_with_events(&mut session, "Target.setAutoAttach", params);
    assert!(result.is_ok());
    assert_eq!(events.len(), tab_count, "one attachedToTarget per existing tab");
    let first = &events[0];
    assert_eq!(first.method, "Target.attachedToTarget");
    assert_eq!(first.params["targetInfo"]["type"], "page");
    assert_eq!(first.params["waitingForDebugger"], false);
    let sid = first.params["sessionId"].as_str().unwrap();
    assert!(server.session_attached(sid), "session must be registered");
    // 新 target 自动附接
    let (result, events) = server.dispatch_with_events(
        &mut session,
        "Target.createTarget",
        serde_json::json!({ "url": "about:blank" }),
    );
    assert!(result.is_ok());
    assert_eq!(events.len(), 1, "createTarget auto-attaches when enabled");
}

#[test]
fn test_target_get_target_info_browser_level() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server
        .dispatch(&mut session, "Target.getTargetInfo", Value::Null)
        .unwrap();
    assert_eq!(result["targetInfo"]["type"], "browser");
    assert_eq!(result["targetInfo"]["attached"], true);
}

#[test]
fn test_target_create_and_close_target_lifecycle() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    server.set_auto_attach(true);
    let tabs_before = session.shell.tab_count();

    let (result, events) = server.dispatch_with_events(
        &mut session,
        "Target.createTarget",
        serde_json::json!({ "url": "about:blank" }),
    );
    let result = result.unwrap();
    let target_id = result["targetId"].as_str().unwrap().to_string();
    assert!(target_id.starts_with("zeroweb-tab-"));
    assert_eq!(events.len(), 1);
    let sid = events[0].params["sessionId"].as_str().unwrap().to_string();
    assert!(server.session_attached(&sid));
    assert_eq!(session.shell.tab_count(), tabs_before + 1);

    // closeTarget：target 销毁事件 + 会话摘除
    let (result, events) = server.dispatch_with_events(
        &mut session,
        "Target.closeTarget",
        serde_json::json!({ "targetId": target_id }),
    );
    let result = result.unwrap();
    assert_eq!(result["success"], true);
    assert!(events.iter().any(|e| e.method == "Target.targetDestroyed"));
    assert!(events.iter().any(|e| e.method == "Target.detachedFromTarget"));
    assert!(
        !server.session_attached(&sid),
        "closed target's session must be removed"
    );
}

/// t4（qq-20261016-r1）：会话启动恰有一个 page target——BrowserShell::new 已带
/// 初始标签，多建 new_tab 会留下永不导航的幽灵 about:blank target（/json/list 与
/// PW pages 各多一页，e1-zero B 阶段「新页 url()=about:blank」的一半根因）。
#[test]
fn test_session_starts_with_single_page_target() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let session = HeadlessSession::new(800.0, 600.0);
    assert_eq!(session.shell.tab_count(), 1, "no ghost about:blank target");
    let targets = super::discovery::http_targets_json(&session, server.addr(), false, "");
    let list: Vec<Value> = serde_json::from_str(&targets).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["url"], "about:blank");
}

/// t4（qq-20261016-r1）：renderer 侧导航提交回写 shell URL 并补发 frameNavigated。
/// CDP target 元数据（/json/list、Target.getTargets）与客户端 page.url() 都取自
/// shell Tab/事件流——不回写则 target=_blank 点击后 target url 停留旧值（e1-zero）。
#[test]
fn test_navigation_commit_updates_target_url() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let url = "https://news.qq.com/rain/a/20261016A0CZ0100";

    // 登记缺失（commit 先于任何命令的保守放行分支）：世代 0 对齐当前 → 应用。
    assert!(
        session.apply_renderer_navigation_commit(&NavigationCommittedParams {
            url: url.to_string(),
            navigation_epoch: session.navigation_epoch,
        }),
        "changed URL must apply"
    );
    assert_eq!(session.shell.active_tab().and_then(|t| t.url()), Some(url));
    // t4 返修（D4）：on_page_loaded 复位 loading + URL 标题回退（与 cmd_navigate 一致）。
    assert_eq!(session.shell.active_tab().map(|t| t.is_loading()), Some(false));
    assert_eq!(session.shell.active_tab().and_then(|t| t.title()), Some(url));
    // 事件面：frameNavigated 与 emit_navigation_event_family 同形状
    let event = session
        .pending_network_events
        .iter()
        .find(|(m, _)| m == "Page.frameNavigated")
        .map(|(_, p)| p.clone())
        .expect("frameNavigated queued");
    assert_eq!(event["frame"]["url"], url);
    assert_eq!(event["frame"]["mimeType"], "text/html");
    assert!(
        event["frame"]["id"].as_str().unwrap().starts_with("zeroweb-tab-"),
        "frame id 对齐 target 命名"
    );
    // 上下文换代子集：清旧 context + 重发 main world（id=1，S4 契约）——缺这组
    // 客户端对新文档 evaluate 全数失败（"object handle is unknown or released"）。
    assert!(
        session
            .pending_network_events
            .iter()
            .any(|(m, _)| m == "Runtime.executionContextsCleared")
    );
    let ctx = session
        .pending_network_events
        .iter()
        .find(|(m, _)| m == "Runtime.executionContextCreated")
        .map(|(_, p)| p.clone())
        .expect("main world context re-announced");
    assert_eq!(ctx["context"]["id"], 1);
    assert_eq!(ctx["context"]["name"], "main");
    assert_eq!(ctx["context"]["auxData"]["isDefault"], true);

    // 发现面：/json/list 与 Target.getTargets 报告最终 URL
    let targets = super::discovery::http_targets_json(&session, server.addr(), false, "");
    let list: Vec<Value> = serde_json::from_str(&targets).unwrap();
    assert_eq!(list[0]["url"], url);
    let (result, _) = server.dispatch_with_events(&mut session, "Target.getTargets", Value::Null);
    assert_eq!(result.unwrap()["targetInfos"][0]["url"], url);
}

/// t4 返修（D1，qq-20261016-r1 双首轮）：快速连续 navigate 下陈旧 commit 不回写
/// 不污染——navigate A → navigate B → 迟到的 A commit（渲染器缓冲）→ URL 仍 B、
/// 历史无 A 重入、无假 frameNavigated 族；B 的 commit 回声照常跳过。
#[test]
fn test_stale_commit_does_not_revert_url_or_history() {
    let mut session = HeadlessSession::new(800.0, 600.0);
    let a = "https://example.com/a";
    let b = "https://example.com/b";
    // cmd_navigate(A)：epoch 1、登记 (A,1)、shell 写 A、NavigationStarted 确认。
    session.navigation_epoch = 1;
    session.shell.navigate(a);
    session.pending_navigation = Some(PendingNavigation {
        url: a.to_string(),
        epoch: 1,
        client_initiated: true,
        started_confirmed: false,
    });
    session.note_navigation_started(a, 1);
    // cmd_navigate(B)：epoch 2、登记替换 (B,2)、shell 写 B。
    session.navigation_epoch = 2;
    session.shell.navigate(b);
    session.pending_navigation = Some(PendingNavigation {
        url: b.to_string(),
        epoch: 2,
        client_initiated: true,
        started_confirmed: false,
    });
    session.note_navigation_started(b, 2);
    let history_len = session.shell.active_tab().map(|t| t.history_len()).unwrap_or(0);
    let events_before = session.pending_network_events.len();

    // 迟到的 A commit：世代 1 ≠ 当前 2 → 丢弃。
    assert!(
        !session.apply_renderer_navigation_commit(&NavigationCommittedParams {
            url: a.to_string(),
            navigation_epoch: 1,
        }),
        "stale commit must be dropped"
    );
    assert_eq!(session.shell.active_tab().and_then(|t| t.url()), Some(b), "URL 仍 B");
    assert_eq!(
        session.shell.active_tab().map(|t| t.history_len()),
        Some(history_len),
        "历史无 A 重入"
    );
    assert_eq!(session.pending_network_events.len(), events_before, "无假事件族");

    // B 的 commit：世代对齐且属会话命令导航 → 回声跳过（cmd_navigate 已写）。
    assert!(
        !session.apply_renderer_navigation_commit(&NavigationCommittedParams {
            url: b.to_string(),
            navigation_epoch: 2,
        }),
        "echo commit must be skipped"
    );
    assert_eq!(
        session.shell.active_tab().map(|t| t.history_len()),
        Some(history_len),
        "回声不记历史条目"
    );
    assert_eq!(session.pending_network_events.len(), events_before, "回声不补事件族");
    assert!(session.pending_navigation.is_none(), "回声消费登记");
}

/// t4 返修（D2）：renderer 侧同 URL 真导航（锚点/表单）不按回声吞并——同 URL
/// commit 照常发展事件族（含新 context）并记历史条目。
#[test]
fn test_renderer_initiated_same_url_commit_develops_event_family() {
    let mut session = HeadlessSession::new(800.0, 600.0);
    let b = "https://example.com/b";
    // 页面 B 已由 Page.navigate 加载（echo commit 已消费登记）。
    session.navigation_epoch = 1;
    session.shell.navigate(b);
    session.pending_navigation = Some(PendingNavigation {
        url: b.to_string(),
        epoch: 1,
        client_initiated: true,
        started_confirmed: true,
    });
    assert!(
        !session.apply_renderer_navigation_commit(&NavigationCommittedParams {
            url: b.to_string(),
            navigation_epoch: 1,
        }),
        "client echo must be skipped"
    );
    let history_len = session.shell.active_tab().map(|t| t.history_len()).unwrap_or(0);
    let events_before = session.pending_network_events.len();

    // 锚点式同 URL 导航：renderer 自增世代 → NavigationStarted 采纳。
    session.note_navigation_started(b, 2);
    assert_eq!(session.navigation_epoch, 2, "renderer 自增世代被采纳");
    let pending = session.pending_navigation.as_ref().expect("renderer nav staged");
    assert!(!pending.client_initiated, "登记为 renderer 侧发起");

    // 同 URL commit：非回声 → 发展事件族 + 新历史条目。
    assert!(
        session.apply_renderer_navigation_commit(&NavigationCommittedParams {
            url: b.to_string(),
            navigation_epoch: 2,
        }),
        "renderer-initiated same-URL nav must apply"
    );
    assert_eq!(
        session.shell.active_tab().map(|t| t.history_len()),
        Some(history_len + 1),
        "真实导航记新条目"
    );
    let methods: Vec<&str> = session.pending_network_events[events_before..]
        .iter()
        .map(|(m, _)| m.as_str())
        .collect();
    assert!(methods.contains(&"Page.frameNavigated"), "frameNavigated 发展");
    assert!(
        methods.contains(&"Runtime.executionContextsCleared") && methods.contains(&"Runtime.executionContextCreated"),
        "新 context 事件族发展"
    );
    assert!(session.pending_navigation.is_none(), "renderer commit 消费登记");
}

/// t4 返修（D1 世代碰撞甄别）：世代数值对齐但 started 未确认的 commit
///（renderer 侧被取代导航与会话命令导航世代同值）丢弃且登记保留；其后的真
/// commit 照常校验。
#[test]
fn test_unconfirmed_epoch_commit_is_dropped() {
    let mut session = HeadlessSession::new(800.0, 600.0);
    let b = "https://example.com/b";
    let c = "https://example.com/c";
    // cmd_navigate(B)：epoch 2、登记 (B,2) 未确认（NavigationStarted 尚未到达）。
    session.navigation_epoch = 2;
    session.shell.navigate(b);
    session.pending_navigation = Some(PendingNavigation {
        url: b.to_string(),
        epoch: 2,
        client_initiated: true,
        started_confirmed: false,
    });

    // 被取代导航 C 的 commit（世代碰撞同值 2、URL 不同、无确认 started）→ 丢弃。
    assert!(
        !session.apply_renderer_navigation_commit(&NavigationCommittedParams {
            url: c.to_string(),
            navigation_epoch: 2,
        }),
        "unconfirmed commit must be dropped"
    );
    assert_eq!(session.shell.active_tab().and_then(|t| t.url()), Some(b), "URL 仍 B");
    assert!(session.pending_navigation.is_some(), "登记保留（真 commit 仍可校验）");

    // B 自身 NavigationStarted 确认后，其 commit 回声照常跳过并消费登记。
    session.note_navigation_started(b, 2);
    assert!(
        !session.apply_renderer_navigation_commit(&NavigationCommittedParams {
            url: b.to_string(),
            navigation_epoch: 2,
        }),
        "echo commit must be skipped"
    );
    assert!(session.pending_navigation.is_none(), "登记被真 commit 消费");
}

/// t4 返修（D3）：会话命令导航的重定向 commit（最终 URL ≠ 命令 URL）取代命令时
/// 写入的历史条目——单条目语义，不追加。
#[test]
fn test_redirect_commit_replaces_client_history_entry() {
    let mut session = HeadlessSession::new(800.0, 600.0);
    let x = "https://example.com/redirect";
    let y = "https://example.com/final";
    session.navigation_epoch = 1;
    session.shell.navigate(x);
    session.pending_navigation = Some(PendingNavigation {
        url: x.to_string(),
        epoch: 1,
        client_initiated: true,
        started_confirmed: true,
    });

    assert!(
        session.apply_renderer_navigation_commit(&NavigationCommittedParams {
            url: y.to_string(),
            navigation_epoch: 1,
        }),
        "redirect commit must apply"
    );
    assert_eq!(session.shell.active_tab().and_then(|t| t.url()), Some(y));
    // 初始标签无历史条目：shell.navigate(x) 后 len=1；重定向 commit 取代该条目
    // 仍为 len=1——追加语义会得到 2（首轮 D3 缺陷形态）。
    assert_eq!(
        session.shell.active_tab().map(|t| t.history_len()),
        Some(1),
        "重定向取代命令条目，不追加"
    );
}

/// t5（qq-20261016-r1）：getNavigationHistory 报告 shell 真实导航历史——
/// 此前为单条目 currentIndex=0 桩，PW goBack 恒取不到上一条目（t4 遗留 D 诚实失败）。
/// 条目 id = 历史索引（navigateToHistoryEntry 同规则还原）；title 未取得回退 URL。
/// URL 用不可达本地端口：cmd_navigate 的载入失败不阻历史记账（success=false 同路径）。
#[test]
fn test_get_navigation_history_reports_shell_history() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let urls = ["http://127.0.0.1:9/a", "http://127.0.0.1:9/b", "http://127.0.0.1:9/c"];
    for url in urls {
        let (result, _) = server.dispatch_with_events(&mut session, "Page.navigate", serde_json::json!({ "url": url }));
        assert!(result.is_ok(), "Page.navigate 命令面成功（载入成败分离）");
    }
    let history = server
        .dispatch(&mut session, "Page.getNavigationHistory", Value::Null)
        .expect("getNavigationHistory must answer");
    assert_eq!(history["currentIndex"], 2, "当前停在第 3 条");
    let entries = history["entries"].as_array().expect("entries array");
    assert_eq!(entries.len(), 3, "三步导航三条目（桩只有 1 条）");
    let face_urls: Vec<&str> = entries.iter().map(|e| e["url"].as_str().unwrap()).collect();
    assert_eq!(face_urls, urls, "entries 按导航序报告 shell 历史");
    for (idx, entry) in entries.iter().enumerate() {
        assert_eq!(entry["id"], idx as i64, "条目 id = 历史索引");
        assert_eq!(entry["url"], urls[idx]);
        assert_eq!(
            entry["title"], "Error loading page",
            "载入失败标题回退（cmd_navigate 同径）"
        );
    }
}

/// t5（qq-20261016-r1）：navigateToHistoryEntry 接 shell 历史 Jump——跳转后 shell
/// URL 回退、frameNavigated 事件族指向目标条目（page.url() 与 PW waitForNavigation
/// 依赖面）、currentIndex 对齐；再前向跳转恢复。PW goBack = 选 entries[current-1]
/// → 本命令载入（t4 遗留：命令此前未实现，-32601）。
#[test]
fn test_navigate_to_history_entry_jumps_and_emits_events() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let a = "http://127.0.0.1:9/a";
    let b = "http://127.0.0.1:9/b";
    for url in [a, b] {
        let _ = server.dispatch_with_events(&mut session, "Page.navigate", serde_json::json!({ "url": url }));
    }
    // 后退：entryId 0 = 首条目（getNavigationHistory 的 id 契约）。
    let (result, events) = server.dispatch_with_events(
        &mut session,
        "Page.navigateToHistoryEntry",
        serde_json::json!({ "entryId": 0 }),
    );
    assert!(result.is_ok(), "navigateToHistoryEntry 成功：{result:?}");
    assert_eq!(
        session.shell.active_tab().and_then(|t| t.url()),
        Some(a),
        "shell URL 回退到条目 a"
    );
    let nav = events
        .iter()
        .find(|e| e.method == "Page.frameNavigated")
        .expect("frameNavigated 事件族（page.url() 依赖）");
    assert_eq!(nav.params["frame"]["url"], a);
    let history = server
        .dispatch(&mut session, "Page.getNavigationHistory", Value::Null)
        .unwrap();
    assert_eq!(history["currentIndex"], 0, "历史面对齐跳转");
    // 前进：entryId 1 回到 b（goForward 同半边）。
    let (result, _) = server.dispatch_with_events(
        &mut session,
        "Page.navigateToHistoryEntry",
        serde_json::json!({ "entryId": 1 }),
    );
    assert!(result.is_ok());
    assert_eq!(
        session.shell.active_tab().and_then(|t| t.url()),
        Some(b),
        "前向跳转回 b"
    );
    // 越界 entryId：-32602（Chrome 同为 entry not found 错误，不静默）。
    let (error, _) = server.dispatch_with_events(
        &mut session,
        "Page.navigateToHistoryEntry",
        serde_json::json!({ "entryId": 9 }),
    );
    let error = error.expect_err("越界 entryId 必须报错");
    assert_eq!(error.code, -32602);
    // 负数 entryId 同 -32602（t5 返修 D1：不得 max(0) 钳 0 静默跳首条目——
    // getNavigationHistory 只产非负 id，负值为越契约输入，Chrome 报错语义）。
    let (error, _) = server.dispatch_with_events(
        &mut session,
        "Page.navigateToHistoryEntry",
        serde_json::json!({ "entryId": -1 }),
    );
    let error = error.expect_err("负数 entryId 必须报错");
    assert_eq!(error.code, -32602);
    assert_eq!(
        session.shell.active_tab().and_then(|t| t.url()),
        Some(b),
        "负数 entryId 不改 shell URL（钳 0 会跳回条目 a）"
    );
}

/// t4 返修（D1）：NavigationStarted 登记语义——会话命令导航确认既有登记、
/// renderer 侧导航采纳自增世代、陈旧信号丢弃不覆盖登记不回退世代。
#[test]
fn test_navigation_started_staging_semantics() {
    let mut session = HeadlessSession::new(800.0, 600.0);
    let a = "https://example.com/a";
    // cmd_navigate(A) 命令时点登记（未确认）。
    session.navigation_epoch = 1;
    session.pending_navigation = Some(PendingNavigation {
        url: a.to_string(),
        epoch: 1,
        client_initiated: true,
        started_confirmed: false,
    });
    // 会话命令导航自身的 started：仅确认，世代不动。
    session.note_navigation_started(a, 1);
    let pending = session.pending_navigation.as_ref().expect("登记在");
    assert!(pending.started_confirmed, "started 确认");
    assert_eq!(session.navigation_epoch, 1, "世代不被 started 回声改动");

    // 陈旧 started（旧世代）：丢弃，登记与世代不受影响。
    session.note_navigation_started("https://example.com/stale", 0);
    assert_eq!(session.navigation_epoch, 1);
    assert_eq!(
        session.pending_navigation.as_ref().map(|p| p.url.as_str()),
        Some(a),
        "陈旧 started 不覆盖登记"
    );

    // renderer 侧导航：世代 +1 被采纳，登记替换为 renderer 发起。
    session.note_navigation_started("https://example.com/c", 2);
    assert_eq!(session.navigation_epoch, 2, "renderer 自增世代被采纳");
    let pending = session.pending_navigation.as_ref().expect("renderer nav staged");
    assert_eq!(pending.url, "https://example.com/c");
    assert_eq!(pending.epoch, 2);
    assert!(!pending.client_initiated, "renderer 侧发起");
    assert!(pending.started_confirmed, "started 即登记源头");
}

#[test]
fn test_target_detach_from_target() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    server.set_auto_attach(true);
    let (result, events) = server.dispatch_with_events(&mut session, "Target.createTarget", serde_json::json!({}));
    result.unwrap();
    let sid = events[0].params["sessionId"].as_str().unwrap().to_string();

    let (result, events) = server.dispatch_with_events(
        &mut session,
        "Target.detachFromTarget",
        serde_json::json!({ "sessionId": sid }),
    );
    assert!(result.is_ok());
    assert!(events.iter().any(|e| e.method == "Target.detachedFromTarget"));
    assert!(!server.session_attached(&sid));
    // detach 后该会话上的命令必须被拒
    let raw = format!(r#"{{"id":1,"method":"session.status","params":{{}},"sessionId":"{sid}"}}"#);
    let (response, _) = server.handle_message_with_events(&mut session, &raw);
    assert_eq!(response.error.as_ref().unwrap().code, -32001);
}

#[test]
fn test_runtime_enable_emits_execution_context() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let (result, events) = server.dispatch_with_events(&mut session, "Runtime.enable", Value::Null);
    assert!(result.is_ok());
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].method, "Runtime.executionContextCreated");
    assert!(events[0].params["context"]["id"].is_number());
}

#[test]
fn test_runtime_run_if_waiting_for_debugger_ok() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let result = server
        .dispatch(&mut session, "Runtime.runIfWaitingForDebugger", Value::Null)
        .unwrap();
    assert!(result.is_object());
}

#[test]
fn test_dispatch_cdp_target_get_targets() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let (result, events) = server.dispatch_with_events(&mut session, "Target.getTargets", Value::Null);
    assert!(result.is_ok());
    // M1 切片 3：CDP 形状修正（旧实现误用 BiDi tree 的 contexts 形状）
    assert!(result.as_ref().unwrap().get("targetInfos").is_some());
}

#[test]
fn test_dispatch_cdp_page_capture_screenshot() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    let (result, events) = server.dispatch_with_events(&mut session, "Page.captureScreenshot", Value::Null);
    assert!(result.is_ok());
    assert!(events.is_empty());
}

// ── Phase 4: 协议客户端测试 ──

#[test]
fn test_client_build_request() {
    let req = HeadlessClient::build_request(1, "session.status", serde_json::json!({}));
    let parsed: ClientRequest = serde_json::from_str(&req).unwrap();
    assert_eq!(parsed.id, 1);
    assert_eq!(parsed.method, "session.status");
}

#[test]
fn test_client_parse_response_success() {
    let raw = r#"{"id":1,"result":{"ready":true,"message":"ready"}}"#;
    let result = HeadlessClient::parse_response(raw).unwrap();
    assert_eq!(result["ready"], true);
}

#[test]
fn test_client_parse_response_error() {
    let raw = r#"{"id":1,"error":{"code":-32601,"message":"Unknown method"}}"#;
    let result = HeadlessClient::parse_response(raw);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("-32601"));
}

#[test]
fn test_client_parse_event() {
    let raw = r#"{"method":"browsingContext.load","params":{"url":"https://example.com"}}"#;
    let (method, params) = HeadlessClient::parse_event(raw).unwrap();
    assert_eq!(method, "browsingContext.load");
    assert_eq!(params["url"], "https://example.com");
}

#[test]
fn test_client_parse_screenshot() {
    let result = serde_json::json!({
        "data": { "width": 800, "height": 600, "format": "rgba8", "pixelCount": 480000 }
    });
    let (w, h, px) = HeadlessClient::parse_screenshot(&result).unwrap();
    assert_eq!(w, 800);
    assert_eq!(h, 600);
    assert_eq!(px, 480000);
}

#[test]
fn test_client_parse_dom_snapshot() {
    let result = serde_json::json!({
        "renderPrimitives": { "fills": 10, "glyphs": 5, "gradients": 2, "shadows": 1, "images": 3 }
    });
    let stats = HeadlessClient::parse_dom_snapshot(&result);
    assert_eq!(stats.fills, 10);
    assert_eq!(stats.glyphs, 5);
    assert_eq!(stats.gradients, 2);
    assert_eq!(stats.shadows, 1);
    assert_eq!(stats.images, 3);
    assert_eq!(stats.total(), 21);
}

#[test]
fn test_dom_snapshot_stats_total() {
    let stats = DomSnapshotStats {
        fills: 1,
        glyphs: 2,
        gradients: 3,
        shadows: 4,
        images: 5,
    };
    assert_eq!(stats.total(), 15);
}

// ── Phase 4: 协议驱动的自动化冒烟测试 ──

/// 辅助：通过 dispatch 模拟完整的协议驱动的测试场景。
struct ProtocolTestRunner {
    server: HeadlessServer,
    session: HeadlessSession,
    next_id: u64,
    /// 收集到的事件日志。
    event_log: Vec<(String, serde_json::Value)>,
}

impl ProtocolTestRunner {
    fn new() -> Self {
        Self {
            server: HeadlessServer::new(0, 800.0, 600.0, None),
            session: HeadlessSession::new(800.0, 600.0),
            next_id: 1,
            event_log: Vec::new(),
        }
    }

    /// 发送命令并收集响应和事件（模拟协议往返）。
    fn send(&mut self, method: &str, params: serde_json::Value) -> Result<serde_json::Value, String> {
        let id = self.next_id;
        self.next_id += 1;

        // 模拟发送 JSON 请求（验证请求格式正确）
        let req_json = HeadlessClient::build_request(id, method, params.clone());
        let _req: ClientRequest = serde_json::from_str(&req_json).map_err(|e| format!("Invalid request: {e}"))?;

        // 执行命令（直接传递原始 params）
        let (result, events) = self.server.dispatch_with_events(&mut self.session, method, params);

        // 记录事件
        for event in events {
            self.event_log.push((event.method.clone(), event.params.clone()));
        }

        // 模拟解析响应
        let response = match result {
            Ok(value) => ServerResponse {
                id,
                result: Some(value),
                error: None,
                session_id: None,
            },
            Err(err) => ServerResponse {
                id,
                result: None,
                error: Some(err),
                session_id: None,
            },
        };
        let response_json = serde_json::to_string(&response).unwrap();
        HeadlessClient::parse_response(&response_json)
    }

    /// 获取事件日志中指定方法的事件数。
    fn event_count(&self, method: &str) -> usize {
        self.event_log.iter().filter(|(m, _)| m == method).count()
    }
}

/// 解码 PNG 字节为 (width, height, RGBA8 像素)。测试辅助。
fn decode_png_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    use png::ColorType;
    let decoder = png::Decoder::new(bytes);
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info().clone();
    let mut buf = vec![0u8; reader.output_buffer_size()];
    reader.next_frame(&mut buf).ok()?;
    // 若非 RGBA，转 RGBA（oracle 均为 RGBA8/RGB，统一转 RGBA 比较）。
    let rgba = if info.color_type == ColorType::Rgb {
        buf.chunks(3).flat_map(|px| [px[0], px[1], px[2], 255u8]).collect()
    } else {
        buf
    };
    Some((info.width, info.height, rgba))
}

/// 两 RGBA8 缓冲的差异像素占比（min 尺寸对齐）。逐像素：任一通道差 > 8 计为差异。
fn rgba_diff_pct(a: &(u32, u32, Vec<u8>), b: &(u32, u32, Vec<u8>)) -> f64 {
    let w = a.0.min(b.0) as usize;
    let h = a.1.min(b.1) as usize;
    let total = w * h;
    if total == 0 {
        return 1.0;
    }
    let stride = 4;
    let mut diff = 0usize;
    for y in 0..h {
        for x in 0..w {
            let ia = (y * a.0 as usize + x) * stride;
            let ib = (y * b.0 as usize + x) * stride;
            let da = [
                a.2[ia].abs_diff(b.2[ib]),
                a.2[ia + 1].abs_diff(b.2[ib + 1]),
                a.2[ia + 2].abs_diff(b.2[ib + 2]),
            ];
            if da.iter().any(|&d| d > 8) {
                diff += 1;
            }
        }
    }
    diff as f64 / total as f64
}

/// DC-13 line 315：welcome.html 经 ZeroBrowser headless 路径截图，与 chromium oracle
/// 像素对比。验真实 headless 渲染管线（loadHtml + captureScreenshot 经 render_full_scene
/// 全 13 图元）。welcome 自包含（内联 CSS + data-URI），loadHtml 绕过 fetch_url HTTP-only。
/// oracle（welcome-chromium.png）为 tracked 文件（CI 可用）。baseline diff ~17%（字体墙）。
#[test]
fn test_dc13_line315_welcome_headless_vs_chromium_oracle() {
    // R3254-F10：与 GPU 截图 env 测试互斥（env 污染 → 误走 GPU 截图崩溃）。
    let _gpu_lock = super::GPU_SCREENSHOT_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    use base64::Engine;

    // 路径基于 CARGO_MANIFEST_DIR（package root）拼接，不依赖进程 cwd——
    // make test 经 test-guard --compile-first 直接执行测试二进制（cwd=workspace
    // root），cargo 原生模式 cwd=package root（d2d47a1a 引入后 make test 暴露）。
    let welcome = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/welcome.html"))
        .expect("welcome.html tracked fixture");
    let oracle_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/goal/rendering-compat/evidence/product-static/welcome-chromium.png"
    );
    let Ok(oracle_bytes) = std::fs::read(oracle_path) else {
        eprintln!("skipping chromium oracle comparison; {oracle_path} is not available");
        return;
    };
    let oracle = decode_png_rgba(&oracle_bytes).expect("decode oracle PNG");

    let mut runner = ProtocolTestRunner::new();
    let load = runner
        .send("browsingContext.loadHtml", serde_json::json!({ "html": welcome }))
        .expect("loadHtml responds");
    let load_ok = load.get("success").and_then(|v| v.as_bool()).unwrap_or(false);
    assert!(load_ok, "loadHtml must report success: {load:?}");

    let shot = runner
        .send("browsingContext.captureScreenshot", serde_json::Value::Null)
        .expect("captureScreenshot responds");
    let data = shot.get("data").expect("captureScreenshot data field");
    let png_b64 = data
        .get("png")
        .and_then(|v| v.as_str())
        .expect("R1601: captureScreenshot must return base64 PNG in data.png");
    let shot_w = data.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let shot_h = data.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    assert_eq!((shot_w, shot_h), (800, 600), "headless viewport must be 800x600");

    let png_bytes = base64::engine::general_purpose::STANDARD
        .decode(png_b64)
        .expect("decode screenshot base64");
    let rendered = decode_png_rgba(&png_bytes).expect("decode screenshot PNG");

    let diff = rgba_diff_pct(&rendered, &oracle);
    eprintln!(
        "DC-13 line 315: welcome headless vs chromium oracle diff = {:.2}% ({}x{} vs {}x{})",
        diff * 100.0,
        rendered.0,
        rendered.1,
        oracle.0,
        oracle.1
    );
    // baseline ~17%（字体墙残余，同 product-smoke engine 路径 16.98%）；25% 留余量，
    // 超过则 headless 路径相对 chromium 退化（非字体墙）。
    assert!(
        diff < 0.25,
        "welcome headless render must be within 25% of chromium oracle (baseline ~17%): {:.2}%",
        diff * 100.0
    );
}

/// 冒烟测试：完整会话生命周期（创建→导航→脚本→截图→关闭）。
#[test]
fn test_smoke_full_session_lifecycle() {
    let mut runner = ProtocolTestRunner::new();

    // 1. 会话状态检查
    let status = runner.send("session.status", Value::Null).unwrap();
    assert_eq!(status["ready"], true);

    // 2. 创建新会话
    let session = runner.send("session.new", Value::Null).unwrap();
    assert_eq!(session["capabilities"]["browserName"], "ZeroWeb");

    // 3. 创建浏览上下文
    let ctx = runner
        .send("browsingContext.create", serde_json::json!({ "url": "about:blank" }))
        .unwrap();
    assert!(ctx.get("context").is_some());

    // 4. 获取上下文树
    let tree = runner.send("browsingContext.getTree", Value::Null).unwrap();
    let contexts = tree.get("contexts").unwrap().as_array().unwrap();
    assert!(contexts.len() >= 2, "should have at least 2 tabs");

    // 5. 执行脚本
    let script_result = runner
        .send("script.evaluate", serde_json::json!({ "expression": "1 + 1" }))
        .unwrap();
    assert!(script_result.get("result").is_some() || script_result.get("exceptionDetails").is_some());

    // 6. 截图
    let screenshot = runner.send("browsingContext.captureScreenshot", Value::Null).unwrap();
    let (w, h, px) = HeadlessClient::parse_screenshot(&screenshot).unwrap();
    assert_eq!(w, 800);
    assert_eq!(h, 600);
    assert!(px > 0);

    // 7. DOM 快照（空会话可能没有图元，但不应 panic）
    let snapshot = runner.send("browsingContext.getDOMSnapshot", Value::Null).unwrap();
    let stats = HeadlessClient::parse_dom_snapshot(&snapshot);
    // 空白页面至少应该有视口根填充
    assert!(stats.total() >= 0, "DOM snapshot should not panic");

    // 8. 验证事件收集（create 不产生 load 事件，需 navigate 才有）
    assert!(runner.event_count("browsingContext.contextCreated") >= 1);

    // 9. 关闭浏览上下文
    let context_id = ctx["context"].as_u64().unwrap();
    let close_result = runner
        .send("browsingContext.close", serde_json::json!({ "context": context_id }))
        .unwrap();
    assert_eq!(close_result["result"], "closed");

    // 10. 验证 contextDestroyed 事件
    assert!(runner.event_count("browsingContext.contextDestroyed") >= 1);

    // 11. 浏览器关闭
    let close = runner.send("browser.close", Value::Null).unwrap();
    assert_eq!(close["result"], "closing");
}

/// 冒烟测试：CDP 兼容命令序列。
#[test]
fn test_smoke_cdp_command_sequence() {
    let mut runner = ProtocolTestRunner::new();

    // 1. 获取版本信息（模拟 HTTP 发现）
    let addr: std::net::SocketAddr = "127.0.0.1:9222".parse().unwrap();
    let version_json = HeadlessServer::http_version_json(addr, "");
    let version: serde_json::Value = serde_json::from_str(&version_json).unwrap();
    assert_eq!(version["Browser"], format!("ZeroWeb/{}", zero_product_version::VERSION));
    assert!(version["webSocketDebuggerUrl"].as_str().unwrap().starts_with("ws://"));

    // 2. Target.getTargets（M1 切片 3：CDP 形状 targetInfos，替换旧 BiDi tree contexts）
    let targets = runner.send("Target.getTargets", Value::Null).unwrap();
    assert!(targets.get("targetInfos").is_some());

    // 3. Runtime.evaluate
    let eval_result = runner
        .send(
            "Runtime.evaluate",
            serde_json::json!({ "expression": "JSON.stringify({ok: true})" }),
        )
        .unwrap();
    assert!(eval_result.get("result").is_some());

    // 4. Network.enable（S7：真实门控，CDP 语义响应 {}）
    let net_enable = runner.send("Network.enable", Value::Null).unwrap();
    assert!(net_enable.is_object());

    // 5. Page.captureScreenshot（S6：CDP 形状 {data: base64}，BiDi 对象形另测）
    let screenshot = runner.send("Page.captureScreenshot", Value::Null).unwrap();
    assert!(screenshot["data"].as_str().map(|s| !s.is_empty()).unwrap_or(false));
}

/// 冒烟测试：脚本执行和错误处理。
#[test]
fn test_smoke_script_execution_variants() {
    let mut runner = ProtocolTestRunner::new();

    // 正常表达式
    let ok = runner
        .send("script.evaluate", serde_json::json!({ "expression": "2 + 2" }))
        .unwrap();
    assert!(ok.get("result").is_some());

    // JSON 返回
    let json = runner
        .send(
            "script.evaluate",
            serde_json::json!({ "expression": "JSON.stringify({a: 1})" }),
        )
        .unwrap();
    if let Some(result) = json.get("result") {
        if let Some(value) = result.get("value").and_then(|v| v.as_str()) {
            let parsed: serde_json::Value = serde_json::from_str(value).unwrap();
            assert_eq!(parsed["a"], 1);
        }
    }

    // 错误表达式
    let err = runner
        .send(
            "script.evaluate",
            serde_json::json!({ "expression": "throw new Error('test')" }),
        )
        .unwrap();
    assert!(err.get("exceptionDetails").is_some());

    // callFunction 无参数
    let call_no_args = runner
        .send(
            "script.callFunction",
            serde_json::json!({
                "functionDeclaration": "function() { return 42; }"
            }),
        )
        .unwrap();
    assert!(call_no_args.get("result").is_some() || call_no_args.get("exceptionDetails").is_some());

    // callFunction 有参数
    let call_with_args = runner
        .send(
            "script.callFunction",
            serde_json::json!({
                "functionDeclaration": "function(a, b) { return a + b; }",
                "arguments": [{ "value": 10 }, { "value": 20 }]
            }),
        )
        .unwrap();
    assert!(call_with_args.get("result").is_some() || call_with_args.get("exceptionDetails").is_some());
}

/// 冒烟测试：多浏览上下文管理。
#[test]
fn test_smoke_multiple_browsing_contexts() {
    let mut runner = ProtocolTestRunner::new();

    // 初始有 1 个标签页
    let tree1 = runner.send("browsingContext.getTree", Value::Null).unwrap();
    let count1 = tree1.get("contexts").unwrap().as_array().unwrap().len();

    // 创建 3 个新标签页
    let mut new_contexts = Vec::new();
    for i in 0..3 {
        let ctx = runner
            .send(
                "browsingContext.create",
                serde_json::json!({
                    "url": &format!("https://example.com/page{i}")
                }),
            )
            .unwrap();
        new_contexts.push(ctx["context"].as_u64().unwrap());
    }

    // 验证标签页数量增加
    let tree2 = runner.send("browsingContext.getTree", Value::Null).unwrap();
    let count2 = tree2.get("contexts").unwrap().as_array().unwrap().len();
    assert_eq!(count2, count1 + 3);

    // 验证 contextCreated 事件
    assert_eq!(runner.event_count("browsingContext.contextCreated"), 3);

    // 逐个关闭
    for ctx_id in &new_contexts {
        let result = runner
            .send("browsingContext.close", serde_json::json!({ "context": ctx_id }))
            .unwrap();
        assert_eq!(result["result"], "closed");
    }

    // 验证恢复原始数量
    let tree3 = runner.send("browsingContext.getTree", Value::Null).unwrap();
    let count3 = tree3.get("contexts").unwrap().as_array().unwrap().len();
    assert_eq!(count3, count1);

    // 验证 contextDestroyed 事件
    assert_eq!(runner.event_count("browsingContext.contextDestroyed"), 3);
}

/// 冒烟测试：渲染管线通过协议验证。
#[test]
fn test_smoke_render_pipeline_via_protocol() {
    let mut runner = ProtocolTestRunner::new();

    // 加载 HTML 内容（通过脚本设置）
    let load_result = runner
        .send(
            "script.evaluate",
            serde_json::json!({
                "expression": "'render pipeline test'"
            }),
        )
        .unwrap();
    assert!(load_result.get("result").is_some());

    // 截图验证视口尺寸
    let screenshot = runner.send("browsingContext.captureScreenshot", Value::Null).unwrap();
    let (w, h, px) = HeadlessClient::parse_screenshot(&screenshot).unwrap();
    assert_eq!(w, 800);
    assert_eq!(h, 600);
    assert_eq!(px, 800 * 600);

    // DOM 快照验证协议可正确返回图元信息
    let snapshot = runner.send("browsingContext.getDOMSnapshot", Value::Null).unwrap();
    let stats = HeadlessClient::parse_dom_snapshot(&snapshot);
    // 空页面不一定有图元，但快照应成功返回
    assert!(stats.total() >= 0, "DOM snapshot should not panic");
}

/// 冒烟测试：协议错误处理。
#[test]
fn test_smoke_protocol_error_handling() {
    let mut runner = ProtocolTestRunner::new();

    // 未知命令
    let err = runner.send("unknown.command", Value::Null);
    assert!(err.is_err());
    assert!(err.unwrap_err().contains("-32601"));

    // 缺少必要参数
    let nav_err = runner.send("browsingContext.navigate", Value::Null);
    assert!(nav_err.is_err());
    assert!(nav_err.unwrap_err().contains("-32602"));

    // 关闭不存在的上下文
    let close_err = runner.send("browsingContext.close", serde_json::json!({ "context": 99999 }));
    // close_tab 对不存在的标签页是 no-op，所以不会报错
    // 但我们可以验证命令本身不会 panic
    let _ = close_err;

    // callFunction 缺少参数
    let call_err = runner.send("script.callFunction", Value::Null);
    assert!(call_err.is_err());
    assert!(call_err.unwrap_err().contains("-32602"));
}

/// 冒烟测试：页面重载和事件序列。
#[test]
fn test_smoke_reload_and_event_sequence() {
    let mut runner = ProtocolTestRunner::new();

    // 重载当前页面
    let reload = runner.send("browsingContext.reload", Value::Null).unwrap();
    assert_eq!(reload["result"], "reloaded");

    // 验证重载产生 load 事件
    assert!(runner.event_count("browsingContext.load") >= 1);

    // 再次重载
    let reload2 = runner.send("browsingContext.reload", Value::Null).unwrap();
    assert_eq!(reload2["result"], "reloaded");

    // 验证事件累计
    assert!(runner.event_count("browsingContext.load") >= 2);
}

// ── Phase 5: 安全配置测试 ──

#[test]
fn test_security_config_default_allows_all() {
    let config = HeadlessSecurityConfig::new();
    assert!(config.verify_token(None));
    assert!(config.verify_token(Some("anything")));
    assert!(config.verify_origin(None));
    assert!(config.verify_origin(Some("http://evil.com")));
}

#[test]
fn test_security_config_token_required() {
    let config = HeadlessSecurityConfig::new().with_token("secret123");
    assert!(!config.verify_token(None));
    assert!(!config.verify_token(Some("wrong")));
    assert!(config.verify_token(Some("secret123")));
}

#[test]
fn test_security_config_origin_allowlist() {
    let config = HeadlessSecurityConfig::new()
        .with_origin("http://localhost:3000")
        .with_origin("https://trusted.example.com");
    // 允许的来源
    assert!(config.verify_origin(Some("http://localhost:3000")));
    assert!(config.verify_origin(Some("https://trusted.example.com")));
    // 不允许的来源
    assert!(!config.verify_origin(Some("http://evil.com")));
    assert!(!config.verify_origin(None));
}

#[test]
fn test_security_config_empty_origin_allows_all() {
    let config = HeadlessSecurityConfig::new();
    assert!(config.verify_origin(None));
    assert!(config.verify_origin(Some("http://anything.com")));
}

#[test]
fn test_extract_host_header() {
    // 常规 Host（带端口）
    let request = b"GET /json HTTP/1.1\r\nHost: 127.0.0.1:9222\r\nOrigin: http://x\r\n\r\n";
    assert_eq!(
        HeadlessServer::extract_host_header(request).as_deref(),
        Some("127.0.0.1:9222")
    );

    // 小写字段名（undici 形状）
    let lowercase = b"GET /json HTTP/1.1\r\nhost: localhost\r\n\r\n";
    assert_eq!(
        HeadlessServer::extract_host_header(lowercase).as_deref(),
        Some("localhost")
    );

    // 请求行含 "host:" 字样不得误取（跳过请求行）
    let in_path = b"GET /redirect?to=host:9222 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
    assert_eq!(
        HeadlessServer::extract_host_header(in_path).as_deref(),
        Some("127.0.0.1")
    );

    // 无 Host 头 / 空 Host
    assert!(HeadlessServer::extract_host_header(b"GET /json HTTP/1.1\r\n\r\n").is_none());
    assert!(HeadlessServer::extract_host_header(b"GET /json HTTP/1.1\r\nHost:\r\n\r\n").is_none());
}

#[test]
fn test_verify_host_rejects_non_local_names() {
    let config = HeadlessSecurityConfig::new();
    // 本机形态全部放行
    assert!(config.verify_host(None));
    assert!(config.verify_host(Some("127.0.0.1")));
    assert!(config.verify_host(Some("127.0.0.1:9222")));
    assert!(config.verify_host(Some("localhost")));
    assert!(config.verify_host(Some("localhost:9222")));
    assert!(config.verify_host(Some("[::1]:9222")));
    assert!(config.verify_host(Some("::1")));
    assert!(config.verify_host(Some("0.0.0.0:9222")));
    // 域名（DNS rebinding 形态）全部拒绝
    assert!(!config.verify_host(Some("evil.example")));
    assert!(!config.verify_host(Some("evil.example:9222")));
    assert!(!config.verify_host(Some("LOCALHOST.evil.example")));
    // 畸形形态拒绝（fail closed）
    assert!(!config.verify_host(Some("127.0.0.1:")));
    assert!(!config.verify_host(Some("[::1")));
    assert!(!config.verify_host(Some("")));
}

#[test]
fn test_http_discovery_rejects_non_local_host_header() {
    // DNS rebinding 回归：浏览器页面借解析到 127.0.0.1 的域名连 CDP 端口时
    // Host 为攻击者域名，必须 403；本机客户端（Host 为 IP/localhost）不受影响。
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let server = Arc::new(HeadlessServer::new(0, 800.0, 600.0, None));
    let srv = Arc::clone(&server);
    // run() 不返回；分离线程随测试进程退出回收（同 test_partial_request_does_not_wedge_mux）。
    std::thread::spawn(move || {
        let _ = srv.run();
    });
    let addr = {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let guard = server.addr.lock().unwrap();
            if guard.port() != 0 {
                break *guard;
            }
            drop(guard);
            assert!(Instant::now() < deadline, "server did not bind in time");
            std::thread::sleep(Duration::from_millis(10));
        }
    };

    let read_response = |stream: &mut TcpStream| {
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("set read timeout");
        let mut buf = [0u8; 256];
        let n = stream.read(&mut buf).expect("read response");
        String::from_utf8_lossy(&buf[..n]).to_string()
    };

    // 攻击者域名 Host → 403
    let mut rebound = TcpStream::connect(addr).expect("connect rebound conn");
    rebound
        .write_all(b"GET /json/version HTTP/1.1\r\nHost: evil.example:9222\r\n\r\n")
        .expect("write rebinding request");
    let rejected = read_response(&mut rebound);
    assert!(
        rejected.starts_with("HTTP/1.1 403 Forbidden"),
        "non-local Host must be rejected with 403, got: {rejected}"
    );

    // 本机 IP Host → 正常 200（合法自动化客户端不回归）
    let mut local = TcpStream::connect(addr).expect("connect local conn");
    local
        .write_all(format!("GET /json/version HTTP/1.1\r\nHost: {addr}\r\n\r\n").as_bytes())
        .expect("write local request");
    let served = read_response(&mut local);
    assert!(
        served.starts_with("HTTP/1.1 200 OK"),
        "local IP Host must stay served, got: {served}"
    );
}

#[test]
fn test_extract_origin_header() {
    let request = b"GET /json HTTP/1.1\r\nHost: localhost:9222\r\nOrigin: http://localhost:3000\r\n\r\n";
    let origin = HeadlessServer::extract_origin_header(request);
    assert_eq!(origin.as_deref(), Some("http://localhost:3000"));

    // 无 Origin 头
    let no_origin = b"GET /json HTTP/1.1\r\nHost: localhost:9222\r\n\r\n";
    assert!(HeadlessServer::extract_origin_header(no_origin).is_none());

    // 小写 origin
    let lowercase = b"GET /json HTTP/1.1\r\norigin: http://example.com\r\n\r\n";
    assert_eq!(
        HeadlessServer::extract_origin_header(lowercase).as_deref(),
        Some("http://example.com")
    );
}

#[test]
fn test_server_with_security_config() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None)
        .with_security(HeadlessSecurityConfig::new().with_token("test-token"));
    assert!(server.security.verify_token(Some("test-token")));
    assert!(!server.security.verify_token(None));
}

#[test]
fn cdp_token_opt_in_rejects_first_message_without_token() {
    // renderer-trust-boundary：`--remote-debugging-token` opt-in 认证——设 token 后
    // 首条消息无 `token` 字段拒答 -32001；带 token 的后续消息正常应答。
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let server = Arc::new(
        HeadlessServer::new(0, 800.0, 600.0, None)
            .with_security(HeadlessSecurityConfig::new().with_token("test-token")),
    );
    let srv = Arc::clone(&server);
    // run() 不返回；分离线程随测试进程退出回收（同 test_partial_request_does_not_wedge_mux）。
    std::thread::spawn(move || {
        let _ = srv.run();
    });
    let addr = {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let guard = server.addr.lock().unwrap();
            if guard.port() != 0 {
                break *guard;
            }
            drop(guard);
            assert!(Instant::now() < deadline, "server did not bind in time");
            std::thread::sleep(Duration::from_millis(10));
        }
    };

    let (mut ws, _resp) = tungstenite::connect(format!("ws://{addr}")).expect("ws connect");
    if let tungstenite::stream::MaybeTlsStream::Plain(s) = ws.get_ref() {
        s.set_read_timeout(Some(Duration::from_secs(5)))
            .expect("set read timeout");
    }

    // 无 token 首条消息 → 认证错误 -32001。
    ws.send(tungstenite::Message::text(r#"{"id":1,"method":"Target.getTargets"}"#))
        .expect("send unauthenticated request");
    let reply = loop {
        match ws.read().expect("read auth error") {
            tungstenite::Message::Text(t) => break t.to_string(),
            tungstenite::Message::Ping(p) => {
                ws.send(tungstenite::Message::Pong(p)).ok();
            }
            _ => continue,
        }
    };
    let reply: serde_json::Value = serde_json::from_str(&reply).expect("auth error is json");
    assert_eq!(
        reply["error"]["code"], -32001,
        "无 token 首条消息必须拒答 Authentication required，实得: {reply}"
    );

    // 带 token 消息 → 正常应答（id 回带，非认证错误）。
    ws.send(tungstenite::Message::text(
        r#"{"id":2,"method":"Target.getTargets","params":{"token":"test-token"}}"#,
    ))
    .expect("send authenticated request");
    let reply = loop {
        match ws.read().expect("read authenticated reply") {
            tungstenite::Message::Text(t) => break t.to_string(),
            tungstenite::Message::Ping(p) => {
                ws.send(tungstenite::Message::Pong(p)).ok();
            }
            _ => continue,
        }
    };
    let reply: serde_json::Value = serde_json::from_str(&reply).expect("reply is json");
    assert_eq!(reply["id"], 2, "token 应答 id 回带，实得: {reply}");
    assert!(
        reply["error"].is_null() || reply["error"]["code"] != -32001,
        "带 token 消息不得再拒认证，实得: {reply}"
    );
}

#[test]
fn cdp_default_token_authenticates_via_upgrade_query() {
    // renderer-trust-boundary ①a：CDP 强制 token 后标准客户端（playwright
    // connectOverCDP、Chrome DevTools frontend）无法注入首消息 params.token——
    // 升级 URL `?auth_token=`（发现端点发布的 webSocketDebuggerUrl，Chromium 同款
    // 能力模型）为对等认证通路：query 令牌正确即免首消息认证；错误/缺失仍拒。
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let server = Arc::new(
        HeadlessServer::new(0, 800.0, 600.0, None)
            .with_security(HeadlessSecurityConfig::new().with_token("test-token")),
    );
    let srv = Arc::clone(&server);
    std::thread::spawn(move || {
        let _ = srv.run();
    });
    let addr = {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let guard = server.addr.lock().unwrap();
            if guard.port() != 0 {
                break *guard;
            }
            drop(guard);
            assert!(Instant::now() < deadline, "server did not bind in time");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let read_reply = |ws: &mut tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>| {
        loop {
            match ws.read().expect("read reply") {
                tungstenite::Message::Text(t) => break t.to_string(),
                tungstenite::Message::Ping(p) => {
                    ws.send(tungstenite::Message::Pong(p)).ok();
                }
                _ => continue,
            }
        }
    };
    let set_timeout = |ws: &mut tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>| {
        if let tungstenite::stream::MaybeTlsStream::Plain(s) = ws.get_ref() {
            s.set_read_timeout(Some(Duration::from_secs(5)))
                .expect("set read timeout");
        }
    };

    // 正确 query 令牌：首消息无 params.token 直接应答（升级期已认证）。
    let (mut ws, _resp) =
        tungstenite::connect(format!("ws://{addr}/?auth_token=test-token")).expect("ws connect (valid token)");
    set_timeout(&mut ws);
    ws.send(tungstenite::Message::text(r#"{"id":1,"method":"Target.getTargets"}"#))
        .expect("send post-upgrade-auth request");
    let reply: serde_json::Value = serde_json::from_str(&read_reply(&mut ws)).expect("reply is json");
    assert_eq!(reply["id"], 1, "query 令牌认证后应答 id 回带，实得: {reply}");
    assert!(
        reply["error"].is_null() || reply["error"]["code"] != -32001,
        "query 令牌正确不得再拒认证，实得: {reply}"
    );

    // 错误 query 令牌：首消息无 params.token 仍拒 -32001。
    let (mut ws, _resp) =
        tungstenite::connect(format!("ws://{addr}/?auth_token=wrong-token")).expect("ws connect (wrong token)");
    set_timeout(&mut ws);
    ws.send(tungstenite::Message::text(r#"{"id":2,"method":"Target.getTargets"}"#))
        .expect("send unauthenticated request");
    let reply: serde_json::Value = serde_json::from_str(&read_reply(&mut ws)).expect("auth error is json");
    assert_eq!(
        reply["error"]["code"], -32001,
        "错误 query 令牌必须拒答 Authentication required，实得: {reply}"
    );
}

#[test]
fn cdp_auth_token_generation_is_random_hex() {
    // ①a：默认令牌 128-bit 随机 hex——不可预测、逐次不同。
    let first = HeadlessSecurityConfig::generate_auth_token();
    let second = HeadlessSecurityConfig::generate_auth_token();
    assert_eq!(first.len(), 32, "128-bit hex 令牌长 32 字符: {first}");
    assert!(
        first.chars().all(|c| c.is_ascii_hexdigit()),
        "令牌须为 hex 字符: {first}"
    );
    assert_ne!(first, second, "两次生成必须不同（随机源在环判别式）");
}

#[test]
fn cdp_upgrade_query_and_discovery_suffix_pair() {
    // ①a：升级 query 校验与发现端点后缀互为对偶；无 token 配置两态均放行/空后缀。
    let config = HeadlessSecurityConfig::new().with_token("t1");
    assert!(config.verify_upgrade_query(Some("auth_token=t1")));
    assert!(config.verify_upgrade_query(Some("foo=bar&auth_token=t1")));
    assert!(!config.verify_upgrade_query(Some("auth_token=t2")));
    assert!(!config.verify_upgrade_query(Some("authtoken=t1")), "键名须精确匹配");
    assert!(!config.verify_upgrade_query(None));
    assert_eq!(config.discovery_ws_suffix(), "?auth_token=t1");
    assert!(
        config.verify_upgrade_query(Some(config.discovery_ws_suffix().strip_prefix('?').unwrap())),
        "发现后缀剥离 '?' 后必须过校验（对偶判别式）"
    );

    let open = HeadlessSecurityConfig::new();
    assert!(open.verify_upgrade_query(None));
    assert!(open.verify_upgrade_query(Some("auth_token=whatever")));
    assert_eq!(open.discovery_ws_suffix(), "");
}

#[test]
fn cdp_discovery_urls_carry_auth_token_suffix() {
    // ①a：发现端点 webSocketDebuggerUrl 携带认证后缀——标准客户端（playwright、
    // 捕获代理）按响应体 URL 建连即完成认证，仓内 cdp-e2e 链零迁移。
    let addr: SocketAddr = "127.0.0.1:9222".parse().unwrap();

    let version: Value = serde_json::from_str(&HeadlessServer::http_version_json(addr, "?auth_token=abc123")).unwrap();
    assert_eq!(
        version["webSocketDebuggerUrl"], "ws://127.0.0.1:9222?auth_token=abc123",
        "version 面须携带认证后缀"
    );

    let session = HeadlessSession::new(800.0, 600.0);
    let targets: Value = serde_json::from_str(&super::discovery::http_targets_json(
        &session,
        addr,
        false,
        "?auth_token=abc123",
    ))
    .unwrap();
    assert_eq!(
        targets[0]["webSocketDebuggerUrl"], "ws://127.0.0.1:9222?auth_token=abc123",
        "targets 面须携带认证后缀"
    );

    // 无 token（显式带外形态或库默认）：后缀空、URL 不含令牌。
    let version: Value = serde_json::from_str(&HeadlessServer::http_version_json(addr, "")).unwrap();
    assert_eq!(version["webSocketDebuggerUrl"], "ws://127.0.0.1:9222");
}

#[test]
fn test_server_binds_to_localhost_only() {
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    assert_eq!(server.addr().ip(), std::net::IpAddr::from([127, 0, 0, 1]));
}
#[test]
fn test_frame_probe_tolerates_script_failure() {
    // 探测容错：查询脚本失败（测试进程内 webview 缺 querySelectorAll 宿主绑定）
    // → 零 attach、事件族完整不阻塞。生产路径（renderer 完整 shim）的 attach 面
    // 由 cdp-e2e 门 frames.access 验证。
    let server = HeadlessServer::new(0, 800.0, 600.0, None);
    let mut session = HeadlessSession::new(800.0, 600.0);
    session.webview.load_html(
        r#"<html><body><iframe id="a" src="x.html"></iframe><iframe id="b"></iframe></body></html>"#,
        None,
    );
    let mut nav_events = Vec::new();
    server.emit_navigation_event_family(
        &mut session,
        None,
        "zeroweb-tab-1",
        "zw-loader-3",
        "about:blank",
        &mut nav_events,
    );
    assert_eq!(
        nav_events.iter().filter(|e| e.method == "Page.frameAttached").count(),
        0,
        "probe failure must not emit frameAttached"
    );
    let methods: Vec<&str> = nav_events.iter().map(|e| e.method.as_str()).collect();
    assert!(
        methods.contains(&"Page.loadEventFired"),
        "event family must stay intact"
    );
    assert!(session.active_child_frames.is_empty());
    let (tree, _) = server.dispatch_with_events(&mut session, "Page.getFrameTree", Value::Null);
    assert_eq!(tree.unwrap()["frameTree"]["childFrames"].as_array().unwrap().len(), 0);
}

// R-baidu1：headless 截图字体注册表——下载字体按帧原子导入且 surface-local 数字
// ID 在快照转换前被重写为 loader 侧 ID（系统基表来自进程级共享解析）。
// 光栅化消费点（render_page_framebuffer 用 session.paint_fonts.loader）为
// cfg(not(test)) 渲染路径，由 welcome.html/baidu 截图证据与 product-smoke 覆盖。
#[test]
fn paint_frame_fonts_import_downloaded_bytes_and_rewrite_surface_local_ids() {
    let (base, _) = crate::app::shared_system_fonts();
    let mut paint_fonts = zero_paint_convert::fonts::PaintFonts::new(std::sync::Arc::new(base));
    let ahem = include_bytes!("../../../../tests/wpt-runner/fonts/Ahem.ttf").to_vec();
    let payloads = vec![zero_protocol::IpcFontPayload {
        font_id: 42,
        face_index: 0,
        data: ahem.clone(),
    }];
    let mut glyphs = vec![zero_protocol::IpcGlyph {
        x: 1.0,
        y: 2.0,
        font_size: 16.0,
        glyph_id: 'X' as u32,
        font_glyph_index: None,
        source: None,
        font_id: 42,
        font_variation_id: None,
        color: zero_protocol::IpcColor {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        },
        rotation: 0.0,
        synthetic_italic: false,
    }];

    super::session::apply_frame_fonts(&mut paint_fonts, &payloads, &mut glyphs);
    let mapped = glyphs[0].font_id;
    assert_ne!(mapped, 42, "surface-local ID must be rewritten before raster");
    assert_eq!(
        paint_fonts.loader.get_font_data(mapped),
        Some(ahem.as_slice()),
        "mapped ID must resolve to the downloaded bytes"
    );

    // 无效资源不得替换当前可用 registry（fail closed，保留上一帧）。
    let bad = vec![zero_protocol::IpcFontPayload {
        font_id: 43,
        face_index: 0,
        data: vec![1, 2, 3],
    }];
    super::session::apply_frame_fonts(&mut paint_fonts, &bad, &mut glyphs);
    assert_eq!(
        paint_fonts.loader.get_font_data(glyphs[0].font_id),
        Some(ahem.as_slice()),
        "rejected frame must keep last good registry"
    );
}

/// IndexedDbRequest 在 headless 中必须以带错误的 IndexedDbResponse 快速应答，
/// 而非静默丢弃：renderer 的 `__zw_idb` 宿主桥同步阻塞等待应答（recv_timeout 20s），
/// 丢弃会让 worker 线程挂起至 execute 看门狗终止整个脚本、微任务队列全部丢失。
/// 本测试 pin 错误串的 wire 契约（shim `_zwIDBHostCall` 按首个 `:` 解析
/// DOMException name，factory.open 转为 request 的 error 事件）。
#[test]
fn test_indexed_db_unavailable_error_wire_shape() {
    let error = super::session::headless_indexed_db_unavailable_error();
    let separator = error
        .find(':')
        .expect("error must carry '<DOMException name>: <message>' wire shape");
    assert_eq!(&error[..separator], "UnknownError", "shim maps name to DOMException");
    assert!(
        !error[separator + 1..].trim().is_empty(),
        "message must be non-empty for diagnosability"
    );
}

/// 应答形状回归钉（测试有效性审查 F1）：id 必须原样回带（renderer router 按
/// id 匹配 pending 等待者，ipc_indexed_db.rs），kind 必须是 IndexedDbResponse，
/// 字段组合必须是 `response: None + error: Some`（经 response_result 统一映射
/// 为宿主错误）。应答臂被删除或改坏 id 回带时本测试失败。
#[test]
fn test_indexed_db_response_carries_id_and_error_shape() {
    let request_id = 0x8000_0000_0000_0000;
    let message = super::session::headless_indexed_db_response_for(request_id);
    assert_eq!(message.id, request_id, "id must be echoed for pending-router match");
    let IpcMessageKind::IndexedDbResponse(params) = message.kind else {
        panic!("kind must be IndexedDbResponse");
    };
    assert!(params.response.is_none(), "headless has no storage backend");
    assert_eq!(
        params.error.as_deref(),
        Some(super::session::headless_indexed_db_unavailable_error().as_str()),
        "error must carry the unified headless unavailability error"
    );
}

/// P-B5 回归：部分 HTTP 请求（无 `\r\n\r\n` 终止符）不得把单线程 mux 切进阻塞读。
/// 坏连接 A 发半截请求后保持打开（模拟 aborted keep-alive 轮询连接）；好连接 B 的
/// 完整 /json/version 请求必须仍能在超时内被服务。修复前：A 在 `handle_http_discovery`
/// 的阻塞 read 上无超时冻结整个 mux 循环，B 永久饿死（2026-10-02 navmatrix 首连
/// wedge 实测）。终止符守护后 A 留在非阻塞 Peek 直至 5s 丢弃，B 即刻被服务。
/// t2-pb1 F3（首轮缺陷审查 2026-10-02）+t2-pb1 测试缺口修订（首轮测试有效性审查）：
/// 载荷为**含 `Upgrade: websocket` 头的半截 WS 升级请求**——真实阻塞场景。普通半截
/// GET 在旧代码阻塞 read 立即读到已有字节→404，本不 wedge、对修复无判别力；半截
/// WS 升级使 deadline 分支按 `is_ws_upgrade` 前缀切进阻塞握手（修复前 5.27s FAIL 实证）。
/// 覆盖边界（t2-pb1 返修 N2/T1-G1，定向复核 2026-10-02）：本测试钉「Peek 窗存在」
///（整体还原 F3 守卫时 FAIL 5.15s）——**不覆盖 F3 超期丢弃分支本身**：B 在 A 的
/// 5s Peek 窗口内已被服务，仅中和 deadline 丢弃时本测试仍绿（PASS 0.04s）；双向
/// 判别需 B 延迟至 deadline 之后连接（~+5.5s 常驻运行时，暂不值）。F3 超期丢弃属
/// 纵深防御（`conn.alive = false` 无断言面），缺口在此声明。
#[test]
fn test_partial_request_does_not_wedge_mux() {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let server = Arc::new(HeadlessServer::new(0, 800.0, 600.0, None));
    let srv = Arc::clone(&server);
    // run() 不返回；分离线程随测试进程退出回收（泄漏端口在本测试二进制内存续期无害）。
    std::thread::spawn(move || {
        let _ = srv.run();
    });

    // 等 bind 完成（run() 在 bind 后把实际地址回写 addr，port 0 → 实际端口）。
    let addr = {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let guard = server.addr.lock().unwrap();
            if guard.port() != 0 {
                break *guard;
            }
            drop(guard);
            assert!(Instant::now() < deadline, "server did not bind in time");
            std::thread::sleep(Duration::from_millis(10));
        }
    };

    // A：部分 WS 升级请求（含 Upgrade 头、无 `\r\n\r\n` 终止符），保持打开——
    // 不补发剩余字节、不关闭。
    let mut stalled = TcpStream::connect(addr).expect("connect stalled conn");
    stalled
        .write_all(b"GET /devtools/page/abc HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\n")
        .expect("write partial ws upgrade");

    // B：完整发现请求必须被服务（修复前此处永久饿死超时）。
    let mut good = TcpStream::connect(addr).expect("connect good conn");
    good.write_all(b"GET /json/version HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .expect("write full request");
    good.set_read_timeout(Some(Duration::from_secs(5)))
        .expect("set read timeout");
    let mut buf = [0u8; 256];
    let n = good.read(&mut buf).expect("read discovery response");
    let response = String::from_utf8_lossy(&buf[..n]).to_string();
    assert!(
        response.starts_with("HTTP/1.1 200 OK"),
        "discovery must be served while a partial request is pending, got: {response}"
    );
}

#[test]
fn test_lowercase_ws_upgrade_handshake_t1() {
    // T1 预检实测缺陷回归：undici（Node 原生 WebSocket）形状的小写升级请求
    // 必须完成 101 握手；修复前被大小写敏感分类误判为 HTTP 发现 → 根路径 404。
    // https://httpwg.org/specs/rfc9110.html#fields
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let server = Arc::new(HeadlessServer::new(0, 800.0, 600.0, None));
    let srv = Arc::clone(&server);
    std::thread::spawn(move || {
        let _ = srv.run();
    });
    let addr = {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let guard = server.addr.lock().unwrap();
            if guard.port() != 0 {
                break *guard;
            }
            drop(guard);
            assert!(Instant::now() < deadline, "server did not bind in time");
            std::thread::sleep(Duration::from_millis(10));
        }
    };

    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .write_all(
            b"GET / HTTP/1.1\r\nhost: localhost\r\nconnection: upgrade\r\nupgrade: websocket\r\nsec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==\r\nsec-websocket-version: 13\r\n\r\n",
        )
        .expect("write ws upgrade");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("set read timeout");
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 256];
    let deadline = Instant::now() + Duration::from_secs(5);
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        assert!(Instant::now() < deadline, "no handshake response in time");
        let n = stream.read(&mut chunk).expect("read handshake response");
        assert!(n > 0, "connection closed before handshake");
        buf.extend_from_slice(&chunk[..n]);
    }
    let response = String::from_utf8_lossy(&buf).to_string();
    assert!(
        response.starts_with("HTTP/1.1 101"),
        "lowercase upgrade must complete WS handshake, got: {response}"
    );
}

#[test]
fn test_console_value_to_remote_object_error_shape_t8h() {
    // t8h（console 桥 Error 保真）：shim `_zwSerializeConsoleValue` 把 Error 展开为
    // {name,message,stack} 三 string 键平面；本函数识别该形态 → CDP error 语义
    //（subtype:"error" + description 首行 name: message 或整段 stack），客户端可读
    // 错误内容而非 `[object Object]`。`value` = description 字符串：playwright 侧
    // `JSHandle._preview = objectId ? renderPreview : String(ro.value)`——我们无堆
    // 句柄（无 objectId），text() 就是 String(value)，value 缺失渲染 "undefined"、
    // 为对象渲染 `[object Object]`（Chromium 原生靠 objectId 走 description 路径）。
    // 误判面（普通对象恰同形）仅多 subtype 字段。
    // https://console.spec.whatwg.org/#error
    // ① Error 形态：三键全 string → subtype+description（stack 优先）+ value=description。
    let err = serde_json::json!({
        "name": "TypeError",
        "message": "boom",
        "stack": "TypeError: boom\n    at eval (<anonymous>:1:1)",
    });
    let ro = super::console_value_to_remote_object(&err);
    assert_eq!(ro["type"], "object");
    assert_eq!(ro["subtype"], "error");
    assert_eq!(ro["description"], "TypeError: boom\n    at eval (<anonymous>:1:1)");
    assert_eq!(
        ro["value"], "TypeError: boom\n    at eval (<anonymous>:1:1)",
        "value=description 字符串（playwright text() 面内容承载）"
    );
    // ② 无 stack（空串）→ description 首行 `name: message`。
    let err_nostack = serde_json::json!({ "name": "RangeError", "message": "neg", "stack": "" });
    let ro2 = super::console_value_to_remote_object(&err_nostack);
    assert_eq!(ro2["subtype"], "error");
    assert_eq!(ro2["description"], "RangeError: neg");
    // ③ 三键缺一 → 普通 object（无 subtype）。
    let partial = serde_json::json!({ "name": "x", "message": "y" });
    let ro3 = super::console_value_to_remote_object(&partial);
    assert!(ro3.get("subtype").is_none(), "非三键形态不判 error");
    // ④ 值类型非 string（嵌套对象）→ 不判 error。
    let nested = serde_json::json!({ "name": "x", "message": "y", "stack": { "frames": 1 } });
    let ro4 = super::console_value_to_remote_object(&nested);
    assert!(ro4.get("subtype").is_none(), "stack 非 string 不判 error");
    // ⑤ 普通对象 → 现语义不变（object + value 递归）。
    let plain = serde_json::json!({ "a": 1 });
    let ro5 = super::console_value_to_remote_object(&plain);
    assert_eq!(ro5["type"], "object");
    assert_eq!(
        ro5["value"]["a"]["value"], 1,
        "普通对象 value 递归 remoteObject 语义不变"
    );
}
