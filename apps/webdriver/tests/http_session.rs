//! WebDriver M0 集成测试：spawn zero-webdriver 服务，经 HTTP 协议
//! 验证 New Session / Navigate / Get Title / Delete Session 全链路。

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

static DRIVER_SPAWN_LOCK: Mutex<()> = Mutex::new(());

fn free_port() -> u16 {
    // 简单探测一个空闲端口
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    listener.local_addr().expect("addr").port()
}

/// RAII 包装：所有退出路径（含断言 panic）都 kill + wait 子进程。
struct DriverProcess(Child);

impl Drop for DriverProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_driver() -> (DriverProcess, u16) {
    // Keep the free-port probe and child bind atomic relative to sibling tests.
    let _spawn_guard = DRIVER_SPAWN_LOCK.lock().expect("driver spawn lock");
    let port = free_port();
    // lint 不追踪 DriverProcess 的 Drop（kill+wait）——RAII 保证所有路径收尾
    #[allow(clippy::zombie_processes)]
    let child = Command::new(env!("CARGO_BIN_EXE_zero-webdriver"))
        .arg("--port")
        .arg(port.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn zero-webdriver");
    // 等待服务就绪
    for _ in 0..50 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return (DriverProcess(child), port);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("zero-webdriver 未就绪");
}

/// 本地测试 HTTP 服务器：按 path 返回不同标题页（导航族 back/forward 验证用）。
fn spawn_multi_page_server() -> (std::thread::JoinHandle<()>, u16) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let handle = std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let request = String::from_utf8_lossy(&buf).to_string();
            let title = if request.starts_with("GET /second") {
                "Second Page"
            } else {
                "First Page"
            };
            let body = format!("<html><head><title>{title}</title></head><body>hi</body></html>");
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });
    (handle, port)
}

/// 本地测试 HTTP 服务器：固定返回带标题 + 按钮（onclick 改标题）的 HTML 页。
fn spawn_test_page_server_with_button() -> (std::thread::JoinHandle<()>, u16) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let handle = std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let body = "<html><head><title>WebDriver Test</title></head><body>\
                        <input id=\"name\"><input id=\"check\" type=\"checkbox\">\
                        <button id=\"btn\" onclick=\"document.title='Clicked!'\">Click me</button>\
                        </body></html>";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });
    (handle, port)
}

#[test]
fn webdriver_find_elements_and_page_source() {
    let (_driver, port) = spawn_driver();
    let (_page_server, page_port) = spawn_test_page_server_with_button();
    let (status, body) = http_request(port, "POST", "/session", Some(r#"{"capabilities":{}}"#));
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let session_id = value["value"]["sessionId"].as_str().expect("id").to_string();
    let url = format!("http://127.0.0.1:{page_port}/");
    let (status, _) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/url"),
        Some(&serde_json::json!({ "url": url }).to_string()),
    );
    assert_eq!(status, 200);

    // Find Elements（复数）：两个 input 命中，返回数组。
    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/elements"),
        Some(&serde_json::json!({ "using": "css selector", "value": "input" }).to_string()),
    );
    assert_eq!(status, 200, "Find Elements 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let items = value["value"].as_array().expect("array");
    assert_eq!(items.len(), 2, "两个 input 应命中: {body}");
    let element_key = "element-6066-11e4-a52e-4f735466cecf";
    for item in items {
        assert!(item[element_key].is_string(), "每项应含 element key: {body}");
    }

    // 空匹配 → 空数组（W3C：非错误）。
    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/elements"),
        Some(&serde_json::json!({ "using": "css selector", "value": "#missing" }).to_string()),
    );
    assert_eq!(status, 200, "空匹配应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"].as_array().map(Vec::len), Some(0));

    // Get Page Source：包含页面内容标签。
    let (status, body) = http_request(port, "GET", &format!("/session/{session_id}/source"), None);
    assert_eq!(status, 200, "Get Page Source 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let source = value["value"].as_str().expect("source string");
    assert!(source.contains("<html"), "source 应含 html 元素: {source}");
    assert!(source.contains("Click me"), "source 应含页面文本: {source}");

    // 非法策略 → 400。
    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/elements"),
        Some(&serde_json::json!({ "using": "unknown strategy", "value": "//div" }).to_string()),
    );
    assert_eq!(status, 400, "未知策略应 400: {body}");

    // 不存在的 session → 404。
    let (status, _) = http_request(port, "GET", "/session/deadbeef/source", None);
    assert_eq!(status, 404);
}

#[test]
fn webdriver_element_state_family_reads_live_document() {
    let (_driver, port) = spawn_driver();
    let (_page_server, page_port) = spawn_test_page_server_with_button();
    let (status, body) = http_request(port, "POST", "/session", Some(r#"{"capabilities":{}}"#));
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let session_id = value["value"]["sessionId"].as_str().expect("id").to_string();
    let url = format!("http://127.0.0.1:{page_port}/");
    let (status, _) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/url"),
        Some(&serde_json::json!({ "url": url }).to_string()),
    );
    assert_eq!(status, 200);

    let element_key = "element-6066-11e4-a52e-4f735466cecf";
    let find = |port: u16, session: &str, selector: &str| -> String {
        let (status, body) = http_request(
            port,
            "POST",
            &format!("/session/{session}/element"),
            Some(&serde_json::json!({ "using": "css selector", "value": selector }).to_string()),
        );
        assert_eq!(status, 200, "find {selector} 应 200: {body}");
        let value: serde_json::Value = serde_json::from_str(&body).expect("json");
        value["value"][element_key].as_str().expect("ref").to_string()
    };

    let btn_ref = find(port, &session_id, "#btn");
    let check_ref = find(port, &session_id, "#check");
    let name_ref = find(port, &session_id, "#name");

    // text：按钮渲染文本。
    let (status, body) = http_request(
        port,
        "GET",
        &format!("/session/{session_id}/element/{btn_ref}/text"),
        None,
    );
    assert_eq!(status, 200, "text 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"], "Click me");

    // rect：数值四字段。
    let (status, body) = http_request(
        port,
        "GET",
        &format!("/session/{session_id}/element/{btn_ref}/rect"),
        None,
    );
    assert_eq!(status, 200, "rect 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    for field in ["x", "y", "width", "height"] {
        assert!(value["value"][field].is_number(), "rect.{field} 应为数值: {body}");
    }

    // enabled：控件默认 true。
    let (status, body) = http_request(
        port,
        "GET",
        &format!("/session/{session_id}/element/{btn_ref}/enabled"),
        None,
    );
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"], true);

    // selected：checkbox 初始 false，click 后 true。
    let (status, body) = http_request(
        port,
        "GET",
        &format!("/session/{session_id}/element/{check_ref}/selected"),
        None,
    );
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"], false, "checkbox 初始未选中");
    let (status, _) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/element/{check_ref}/click"),
        None,
    );
    assert_eq!(status, 200);
    let (status, body) = http_request(
        port,
        "GET",
        &format!("/session/{session_id}/element/{check_ref}/selected"),
        None,
    );
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"], true, "click 后应选中");

    // attribute：button 的 id 内容属性。
    let (status, body) = http_request(
        port,
        "GET",
        &format!("/session/{session_id}/element/{btn_ref}/attribute/id"),
        None,
    );
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"], "btn");
    // 不存在的属性 → null。
    let (status, body) = http_request(
        port,
        "GET",
        &format!("/session/{session_id}/element/{btn_ref}/attribute/data-nothing"),
        None,
    );
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert!(value["value"].is_null(), "缺失属性应为 null: {body}");

    // property：input 的 value DOM 属性（send keys 后反映 live 值）。
    let (status, _) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/element/{name_ref}/value"),
        Some(&serde_json::json!({ "text": "Zoé" }).to_string()),
    );
    assert_eq!(status, 200);
    let (status, body) = http_request(
        port,
        "GET",
        &format!("/session/{session_id}/element/{name_ref}/property/value"),
        None,
    );
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"], "Zoé", "property value 应反映 live 输入: {body}");

    // css value：计算样式读回。
    let (status, body) = http_request(
        port,
        "GET",
        &format!("/session/{session_id}/element/{btn_ref}/css/display"),
        None,
    );
    assert_eq!(status, 200, "css value 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert!(value["value"].is_string(), "css value 应为字符串: {body}");

    // clear：input value 清空。
    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/element/{name_ref}/clear"),
        None,
    );
    assert_eq!(status, 200, "clear 应 200: {body}");
    let (status, body) = http_request(
        port,
        "GET",
        &format!("/session/{session_id}/element/{name_ref}/property/value"),
        None,
    );
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"], "", "clear 后 value 应为空: {body}");

    // 未知引用 → 404 no such element。
    let (status, _) = http_request(port, "GET", &format!("/session/{session_id}/element/nope/text"), None);
    assert_eq!(status, 404);
}

#[test]
fn webdriver_execute_async_script_completion_paths() {
    let (_driver, port) = spawn_driver();
    let (_page_server, page_port) = spawn_test_page_server_with_button();
    let (status, body) = http_request(port, "POST", "/session", Some(r#"{"capabilities":{}}"#));
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let session_id = value["value"]["sessionId"].as_str().expect("id").to_string();
    let url = format!("http://127.0.0.1:{page_port}/");
    let (status, _) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/url"),
        Some(&serde_json::json!({ "url": url }).to_string()),
    );
    assert_eq!(status, 200);

    // 同步调用 callback：立即完成，返回值经 callback 传递。
    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/execute/async"),
        Some(
            &serde_json::json!({
                "script": "var cb = arguments[arguments.length - 1]; cb('done');",
                "args": []
            })
            .to_string(),
        ),
    );
    assert_eq!(status, 200, "sync callback 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"], "done", "callback 返回值: {body}");

    // setTimeout 异步调用 callback：探测间隙 renderer 主循环驱动定时器。
    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/execute/async"),
        Some(
            &serde_json::json!({
                "script": "var cb = arguments[arguments.length - 1]; setTimeout(function(){ cb(42); }, 50);",
                "args": []
            })
            .to_string(),
        ),
    );
    assert_eq!(status, 200, "setTimeout callback 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"].as_f64(), Some(42.0), "异步 callback 返回值: {body}");

    // 不调用 callback → script timeout（默认 10s，覆盖路径走短超时会话；此处直接跑 10s 轮询）。
    let (status, _) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/timeouts"),
        Some(&serde_json::json!({ "script": 500 }).to_string()),
    );
    assert_eq!(status, 200);
    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/execute/async"),
        Some(
            &serde_json::json!({
                "script": "var cb = arguments[arguments.length - 1]; // never called",
                "args": []
            })
            .to_string(),
        ),
    );
    assert_eq!(status, 500, "callback 未调用应 script timeout: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"]["error"], "script timeout");

    // 空脚本 → 400。
    let (status, _) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/execute/async"),
        Some(&serde_json::json!({ "script": "" }).to_string()),
    );
    assert_eq!(status, 400);
}

#[test]
fn webdriver_window_endpoints_single_window_architecture() {
    let (_driver, port) = spawn_driver();
    let (status, body) = http_request(port, "POST", "/session", Some(r#"{"capabilities":{}}"#));
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let session_id = value["value"]["sessionId"].as_str().expect("id").to_string();

    // window/handle 与 window/handles 一致（单窗口）。
    let (status, body) = http_request(port, "GET", &format!("/session/{session_id}/window/handle"), None);
    assert_eq!(status, 200, "window handle 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let handle = value["value"].as_str().expect("handle").to_string();
    assert!(!handle.is_empty());

    let (status, body) = http_request(port, "GET", &format!("/session/{session_id}/window/handles"), None);
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"], serde_json::json!([handle]), "单窗口单句柄: {body}");

    // window/rect：初始 800x600（会话视口）。
    let (status, body) = http_request(port, "GET", &format!("/session/{session_id}/window/rect"), None);
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"]["width"], 800);
    assert_eq!(value["value"]["height"], 600);

    // set window/rect：宽度生效。
    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/window/rect"),
        Some(&serde_json::json!({ "x": 0, "y": 0, "width": 1024, "height": 768 }).to_string()),
    );
    assert_eq!(status, 200, "set window rect 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"]["width"], 1024);
    assert_eq!(value["value"]["height"], 768);

    // rect 回读反映 set（已知差距：shim innerWidth 固定 1280，不跟随视口——endpoint-matrix 注记）。
    let (status, body) = http_request(port, "GET", &format!("/session/{session_id}/window/rect"), None);
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"]["width"], 1024, "rect 回读应反映 set: {body}");
    assert_eq!(value["value"]["height"], 768);

    // maximize/fullscreen 接受（headless 单窗口状态记录）。
    let (status, _) = http_request(port, "POST", &format!("/session/{session_id}/window/maximize"), None);
    assert_eq!(status, 200);
    let (status, _) = http_request(port, "POST", &format!("/session/{session_id}/window/fullscreen"), None);
    assert_eq!(status, 200);

    // 不存在的 session → 404。
    let (status, _) = http_request(port, "GET", "/session/deadbeef/window/handles", None);
    assert_eq!(status, 404);
}

#[test]
fn webdriver_drives_live_form_controls() {
    let (_driver, port) = spawn_driver();
    let (_page_server, page_port) = spawn_test_page_server_with_button();

    // New Session
    let (status, body) = http_request(port, "POST", "/session", Some(r#"{"capabilities":{}}"#));
    assert_eq!(status, 200);
    let v: serde_json::Value = serde_json::from_str(&body).expect("json");
    let session_id = v["value"]["sessionId"].as_str().expect("sessionId").to_string();

    // Navigate
    let url = format!("http://127.0.0.1:{page_port}/");
    let (status, _) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/url"),
        Some(&serde_json::json!({ "url": url }).to_string()),
    );
    assert_eq!(status, 200);

    // Find Element 返回 session-local opaque id。
    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/element"),
        Some(&serde_json::json!({ "using": "css selector", "value": "#btn" }).to_string()),
    );
    assert_eq!(status, 200, "Find Element 应 200: {body}");
    let v: serde_json::Value = serde_json::from_str(&body).expect("json");
    let element_key = "element-6066-11e4-a52e-4f735466cecf";
    let reference = v["value"][element_key].as_str().expect("element reference").to_string();

    // 未找到元素 → no such element
    let (status, _) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/element"),
        Some(&serde_json::json!({ "using": "css selector", "value": "#missing" }).to_string()),
    );
    assert_eq!(status, 404, "不存在的元素应 404");

    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/element"),
        Some(&serde_json::json!({ "using": "css selector", "value": "#name" }).to_string()),
    );
    assert_eq!(status, 200, "Find input 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let name_ref = value["value"][element_key]
        .as_str()
        .expect("input reference")
        .to_string();

    // Send Keys 走 live renderer keydown/up；WebDriver Tab 特殊键移动真实焦点。
    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/element/{name_ref}/value"),
        Some(&serde_json::json!({ "text": "Zoé\u{E004}" }).to_string()),
    );
    assert_eq!(status, 200, "Send Keys 应 200: {body}");

    let (status, body) = http_request(port, "GET", &format!("/session/{session_id}/element/active"), None);
    assert_eq!(status, 200, "Get Active Element 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let active_ref = value["value"][element_key].as_str().expect("active reference");
    assert_ne!(active_ref, name_ref, "Tab 应把焦点移到 checkbox");

    // Execute Script 在同一个 live page context 读到输入结果。
    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/execute/sync"),
        Some(
            &serde_json::json!({
                "script": "return document.getElementById('name').value;",
                "args": []
            })
            .to_string(),
        ),
    );
    assert_eq!(status, 200);
    let v: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(v["value"], "Zoé");

    // Checkbox 与 button click 都真实改变页面状态。
    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/element/{active_ref}/click"),
        None,
    );
    assert_eq!(status, 200, "checkbox click 应 200: {body}");
    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/element/{reference}/click"),
        None,
    );
    assert_eq!(status, 200, "Element Click 应 200: {body}");

    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/execute/sync"),
        Some(
            &serde_json::json!({
                "script": "return [document.getElementById('check').checked, document.title];",
                "args": []
            })
            .to_string(),
        ),
    );
    assert_eq!(status, 200, "live state query 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"], serde_json::json!([true, "Clicked!"]));

    // 未登记 opaque id → no such element。
    let (status, _) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/element/not-there/click"),
        None,
    );
    assert_eq!(status, 404, "不存在的元素引用应 404");
}

#[test]
fn webdriver_rejects_missing_and_stale_element_references() {
    let (_driver, port) = spawn_driver();
    let (_page_server, page_port) = spawn_test_page_server_with_button();
    let (status, body) = http_request(port, "POST", "/session", Some(r#"{"capabilities":{}}"#));
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let session_id = value["value"]["sessionId"].as_str().expect("sessionId");
    let url = format!("http://127.0.0.1:{page_port}/");

    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/url"),
        Some(&serde_json::json!({ "url": url }).to_string()),
    );
    assert_eq!(status, 200, "Navigate 应 200: {body}");

    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/element"),
        Some(&serde_json::json!({ "using": "css selector", "value": "#btn" }).to_string()),
    );
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let reference = value["value"]["element-6066-11e4-a52e-4f735466cecf"]
        .as_str()
        .expect("element reference");

    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/url"),
        Some(&serde_json::json!({ "url": url }).to_string()),
    );
    assert_eq!(status, 200, "second Navigate 应 200: {body}");

    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/element/{reference}/click"),
        None,
    );
    assert_eq!(status, 404, "旧文档引用应 404: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"]["error"], "stale element reference");

    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/element"),
        Some(&serde_json::json!({ "using": "css selector", "value": "#missing" }).to_string()),
    );
    assert_eq!(status, 404, "缺失元素应 404: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"]["error"], "no such element");
}

/// 本地测试 HTTP 服务器：固定返回带标题的 HTML 页。
fn spawn_test_page_server() -> (std::thread::JoinHandle<()>, u16) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let handle = std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let body = "<html><head><title>WebDriver Test</title></head><body>hi</body></html>";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });
    (handle, port)
}

/// 连接 zero-webdriver，重试以桥接并发负载下子进程首次 accept 滞后于 TCP 握手就绪的窗口。
///
/// `spawn_driver` 的 readiness 仅检测 TCP 握手（OS backlog 接受即返），但子进程应用层 accept
/// 可能稍后才就绪；全量 `cargo test --workspace` 并发下首条 `http_request` 偶发 Connection refused。
/// 镜像 net client R3086 整请求重试的 deflake 模式（test-infra，非驱动行为变更）。
fn connect_with_retry(port: u16) -> TcpStream {
    for attempt in 0..30u32 {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(s) => return s,
            Err(_) if attempt < 29 => std::thread::sleep(std::time::Duration::from_millis(100)),
            Err(e) => panic!("connect to zero-webdriver:{port} failed after retries: {e}"),
        }
    }
    unreachable!()
}

fn http_request(port: u16, method: &str, path: &str, body: Option<&str>) -> (u16, String) {
    let mut stream = connect_with_retry(port);
    let body = body.unwrap_or("");
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    );
    stream.write_all(req.as_bytes()).expect("write");
    stream.flush().expect("flush");
    let mut resp = String::new();
    stream.read_to_string(&mut resp).expect("read");
    let status: u16 = resp
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body_start = resp.find("\r\n\r\n").map(|i| i + 4).unwrap_or(resp.len());
    (status, resp[body_start..].to_string())
}

#[test]
fn webdriver_status_and_capabilities_readback() {
    let (_driver, port) = spawn_driver();

    // GET /status — 无需 session；wire format 必含 ready/message/quit 三字段。
    let (status, body) = http_request(port, "GET", "/status", None);
    assert_eq!(status, 200, "Status 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"]["ready"], true);
    assert!(value["value"]["message"].is_string(), "message 应为字符串: {body}");
    assert!(
        value["value"].get("quit").is_some(),
        "quit 字段必须存在（可为 null）: {body}"
    );

    // GET /session/{id} — New Session 后 capabilities 回读与 New Session 一致。
    let (status, body) = http_request(port, "POST", "/session", Some(r#"{"capabilities":{}}"#));
    assert_eq!(status, 200, "New Session 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let session_id = value["value"]["sessionId"].as_str().expect("sessionId").to_string();

    let (status, body) = http_request(port, "GET", &format!("/session/{session_id}"), None);
    assert_eq!(status, 200, "Get Session Capabilities 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"]["sessionId"], session_id.as_str());
    assert_eq!(value["value"]["capabilities"]["browserName"], "zero-browser");
    assert_eq!(
        value["value"]["capabilities"]["browserVersion"],
        zero_product_version::VERSION
    );

    // 不存在的 session → 404 no such session，错误包络带 error/message/stacktrace。
    let (status, body) = http_request(port, "GET", "/session/deadbeef", None);
    assert_eq!(status, 404, "不存在的 session 应 404: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"]["error"], "invalid session id");
    assert!(value["value"]["message"].is_string(), "message 必带: {body}");
    assert!(
        value["value"].get("stacktrace").is_some(),
        "stacktrace 必带（W3C）: {body}"
    );
}

#[test]
fn webdriver_session_lifecycle() {
    let (_driver, port) = spawn_driver();

    // 1. New Session
    let (status, body) = http_request(port, "POST", "/session", Some(r#"{"capabilities":{}}"#));
    assert_eq!(status, 200, "New Session 应 200: {body}");
    let v: serde_json::Value = serde_json::from_str(&body).expect("json");
    let session_id = v["value"]["sessionId"].as_str().expect("sessionId").to_string();
    assert!(!session_id.is_empty());
    assert_eq!(v["value"]["capabilities"]["browserName"], "zero-browser");
    assert_eq!(
        v["value"]["capabilities"]["browserVersion"],
        zero_product_version::VERSION
    );

    // 2. Navigate To（本地测试页服务器）
    let (_page_server, page_port) = spawn_test_page_server();
    let url = format!("http://127.0.0.1:{page_port}/");
    let (status, body) = http_request(
        port,
        "POST",
        &format!("/session/{session_id}/url"),
        Some(&serde_json::json!({ "url": url }).to_string()),
    );
    assert_eq!(status, 200, "Navigate 应 200: {body}");

    // 3. Get Title
    let (status, body) = http_request(port, "GET", &format!("/session/{session_id}/title"), None);
    assert_eq!(status, 200, "Get Title 应 200: {body}");
    let v: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(v["value"], "WebDriver Test", "标题应来自页面: {body}");

    // 4. Delete Session
    let (status, body) = http_request(port, "DELETE", &format!("/session/{session_id}"), None);
    assert_eq!(status, 200, "Delete Session 应 200: {body}");

    // 5. 删除后访问应 no such session
    let (status, _) = http_request(port, "GET", &format!("/session/{session_id}/title"), None);
    assert_eq!(status, 404, "删除后应 404");

    // 6. 未知命令
    let (status, _) = http_request(port, "GET", "/bogus", None);
    assert_eq!(status, 404, "未知命令应 404");

    // DriverProcess Drop 自动 kill + wait
}

#[test]
fn webdriver_navigation_family_url_back_forward_refresh() {
    let (_driver, port) = spawn_driver();
    let (_page_server, page_port) = spawn_multi_page_server();
    let (status, body) = http_request(port, "POST", "/session", Some(r#"{"capabilities":{}}"#));
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let session = format!("/session/{}", value["value"]["sessionId"].as_str().expect("id"));

    // 初始 URL 是 about:blank。
    let (status, body) = http_request(port, "GET", &format!("{session}/url"), None);
    assert_eq!(status, 200, "Get Current URL 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"], "about:blank", "初始 URL: {body}");

    // 导航到第一页。
    let first = format!("http://127.0.0.1:{page_port}/first");
    let (status, body) = http_request(
        port,
        "POST",
        &format!("{session}/url"),
        Some(&serde_json::json!({ "url": first }).to_string()),
    );
    assert_eq!(status, 200, "Navigate first 应 200: {body}");

    // 导航到第二页（history: first → second）。
    let second = format!("http://127.0.0.1:{page_port}/second");
    let (status, body) = http_request(
        port,
        "POST",
        &format!("{session}/url"),
        Some(&serde_json::json!({ "url": second }).to_string()),
    );
    assert_eq!(status, 200, "Navigate second 应 200: {body}");

    // GET /url 跟随导航真值。
    let (status, body) = http_request(port, "GET", &format!("{session}/url"), None);
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"], second, "URL 应为第二页: {body}");

    // Back → 标题回到 First Page（真实历史重载）。
    let (status, body) = http_request(port, "POST", &format!("{session}/back"), None);
    assert_eq!(status, 200, "Back 应 200: {body}");
    let (status, body) = http_request(port, "GET", &format!("{session}/title"), None);
    assert_eq!(value["value"], second); // URL 态在 back 前读的仍是 second
    assert_eq!(status, 200, "Get Title after back 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"], "First Page", "back 后标题应为第一页: {body}");

    // Forward → 标题回到 Second Page。
    let (status, body) = http_request(port, "POST", &format!("{session}/forward"), None);
    assert_eq!(status, 200, "Forward 应 200: {body}");
    let (status, body) = http_request(port, "GET", &format!("{session}/title"), None);
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"], "Second Page", "forward 后标题应为第二页: {body}");

    // Refresh → 同页重载，标题不变。
    let (status, body) = http_request(port, "POST", &format!("{session}/refresh"), None);
    assert_eq!(status, 200, "Refresh 应 200: {body}");
    let (status, body) = http_request(port, "GET", &format!("{session}/title"), None);
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"], "Second Page", "refresh 后标题不变: {body}");

    // Refresh 后旧文档元素引用判 stale（跨历史条目守卫）。
    let (status, body) = http_request(
        port,
        "POST",
        &format!("{session}/element"),
        Some(&serde_json::json!({ "using": "css selector", "value": "body" }).to_string()),
    );
    assert_eq!(status, 200, "Find Element 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let reference = value["value"]["element-6066-11e4-a52e-4f735466cecf"]
        .as_str()
        .expect("reference")
        .to_string();
    let (status, _) = http_request(port, "POST", &format!("{session}/refresh"), None);
    assert_eq!(status, 200);
    let (status, body) = http_request(port, "POST", &format!("{session}/element/{reference}/click"), None);
    assert_eq!(status, 404, "refresh 后旧引用应 404: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"]["error"], "stale element reference");
}

#[test]
fn webdriver_timeouts_roundtrip_and_validation() {
    let (_driver, port) = spawn_driver();
    let (status, body) = http_request(port, "POST", "/session", Some(r#"{"capabilities":{}}"#));
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let session = format!("/session/{}", value["value"]["sessionId"].as_str().expect("id"));

    // 默认值（fail-fast 偏离，见 endpoint-matrix 注记）。
    let (status, body) = http_request(port, "GET", &format!("{session}/timeouts"), None);
    assert_eq!(status, 200, "Get Timeouts 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"]["script"], 10_000);
    assert_eq!(value["value"]["pageLoad"], 15_000);
    assert_eq!(value["value"]["implicit"], 0);

    // 设置三个字段。
    let (status, body) = http_request(
        port,
        "POST",
        &format!("{session}/timeouts"),
        Some(&serde_json::json!({ "script": 5000, "pageLoad": 30000, "implicit": 100 }).to_string()),
    );
    assert_eq!(status, 200, "Set Timeouts 应 200: {body}");
    let (status, body) = http_request(port, "GET", &format!("{session}/timeouts"), None);
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"]["script"], 5_000);
    assert_eq!(value["value"]["pageLoad"], 30_000);
    assert_eq!(value["value"]["implicit"], 100);

    // 部分更新：只动 script。
    let (status, _) = http_request(
        port,
        "POST",
        &format!("{session}/timeouts"),
        Some(&serde_json::json!({ "script": 1234 }).to_string()),
    );
    assert_eq!(status, 200);
    let (status, body) = http_request(port, "GET", &format!("{session}/timeouts"), None);
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"]["script"], 1_234, "只应更新 script: {body}");
    assert_eq!(value["value"]["pageLoad"], 30_000, "pageLoad 应保持");
    assert_eq!(value["value"]["implicit"], 100, "implicit 应保持");

    // 非数值 → invalid argument 400。
    let (status, body) = http_request(
        port,
        "POST",
        &format!("{session}/timeouts"),
        Some(&serde_json::json!({ "script": "soon" }).to_string()),
    );
    assert_eq!(status, 400, "非法超时应 400: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"]["error"], "invalid argument");

    // 不存在的 session → 404。
    let (status, _) = http_request(port, "GET", "/session/deadbeef/timeouts", None);
    assert_eq!(status, 404);
}

/// Screenshot 目标页：纯色块填充 + 带尺寸文本，断言光栅化非空白。
fn spawn_screenshot_page_server() -> (std::thread::JoinHandle<()>, u16) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let handle = std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            // 800×600 视口内 400×300 纯蓝块（screenshot 光栅化断言的确定性像素源）。
            let body = "<html><head><title>Screenshot Page</title></head><body>\
                        <div style=\"width:400px;height:300px;background:#0000ff\"></div>\
                        </body></html>";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });
    (handle, port)
}

/// PNG 解码（测试内联实现：无 png dev-dependency，png crate 主依赖未暴露 dev API）。
fn decode_png_dimensions(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().ok()?;
    let width = reader.info().width;
    let height = reader.info().height;
    let mut out = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut out).ok()?;
    out.truncate(info.buffer_size());
    Some((width, height, out))
}

#[test]
fn webdriver_screenshot_error_and_success_paths() {
    let (_driver, port) = spawn_driver();
    let (_page_server, page_port) = spawn_screenshot_page_server();
    let (status, body) = http_request(port, "POST", "/session", Some(r#"{"capabilities":{}}"#));
    assert_eq!(status, 200);
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let session = format!("/session/{}", value["value"]["sessionId"].as_str().expect("id"));

    // 错误路径：about:blank 无已绘制帧 → unable to capture screen（W3C 语义等价）。
    let (status, body) = http_request(port, "GET", &format!("{session}/screenshot"), None);
    assert_eq!(status, 500, "no-frame screenshot 应 500: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["value"]["error"], "unable to capture screen");

    // 成功路径：导航产生 ViewPainted 帧后截图。
    let url = format!("http://127.0.0.1:{page_port}/");
    let (status, body) = http_request(
        port,
        "POST",
        &format!("{session}/url"),
        Some(&serde_json::json!({ "url": url }).to_string()),
    );
    assert_eq!(status, 200, "Navigate 应 200: {body}");

    let (status, body) = http_request(port, "GET", &format!("{session}/screenshot"), None);
    assert_eq!(status, 200, "screenshot 应 200: {body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    let encoded = value["value"].as_str().expect("base64 png string");
    assert!(!encoded.is_empty(), "base64 payload 非空");

    use base64::Engine;
    let png_bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .expect("valid base64");
    // PNG 魔数（W3C：响应必为 image/png）。
    assert_eq!(&png_bytes[..8], b"\x89PNG\r\n\x1a\n", "payload must be PNG");

    // 会话视口 800×600（DSF 1.0）——解码尺寸必须匹配。
    let (width, height, rgba) = decode_png_dimensions(&png_bytes).expect("PNG decodable");
    assert_eq!((width, height), (800, 600), "viewport-sized screenshot");

    // 光栅化正确性：400×300 蓝块应存在于首屏（采样块中心非白）。
    let px = |x: u32, y: u32| -> [u8; 4] {
        let off = ((y * width + x) * 4) as usize;
        [rgba[off], rgba[off + 1], rgba[off + 2], rgba[off + 3]]
    };
    let center = px(200, 150);
    assert!(
        center[2] > 200 && center[0] < 60 && center[1] < 60,
        "blue block center should be blue, got {center:?}"
    );

    // 不存在的 session → 404。
    let (status, _) = http_request(port, "GET", "/session/deadbeef/screenshot", None);
    assert_eq!(status, 404);
}
