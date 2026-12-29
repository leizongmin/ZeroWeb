
/// 动态插入的 http classic script 必须执行，并把增高盒写进布局。
/// 旧 mutation 沙箱无 `__zw_fetch`，`fetch` 落 no-handler，宿主高度保持 0。
/// shim 把 `file:` 判为 network error，回归用本机 http 端点，不走 file 取回。
/// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
/// https://fetch.spec.whatwg.org/#scheme-fetch
#[test]
fn dynamic_http_script_inserts_and_grows_layout() {
    let js = "var host = document.getElementById('host');\
         var box = document.createElement('div');\
         box.id = 'injected';\
         box.style.height = '200px';\
         host.appendChild(box);";
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind local script server");
    let port = listener.local_addr().expect("local script server addr").port();
    let body = js.to_string();
    std::thread::spawn(move || {
        for incoming in listener.incoming() {
            let Ok(mut stream) = incoming else { continue };
            let mut buf = [0u8; 1024];
            let _ = std::io::Read::read(&mut stream, &mut buf);
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = std::io::Write::write_all(&mut stream, header.as_bytes());
            let _ = std::io::Write::write_all(&mut stream, body.as_bytes());
        }
    });
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="host"></div>
<script>
  var s = document.createElement('script');
  s.src = 'http://127.0.0.1:{port}/inject.js';
  document.head.appendChild(s);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    assert!(
        mutated.contains("injected"),
        "dynamic script should mutate host, got: {mutated}"
    );
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("injected element in mutated html");
    fn find_height(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height(child, id))
    }
    let height = find_height(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

fn spawn_path_server(routes: Vec<(&'static str, &'static str, String)>) -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind local server");
    let port = listener.local_addr().expect("local server addr").port();
    std::thread::spawn(move || {
        for incoming in listener.incoming() {
            let Ok(mut stream) = incoming else { continue };
            let mut buf = [0u8; 2048];
            let n = std::io::Read::read(&mut stream, &mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let path = req.split_whitespace().nth(1).unwrap_or("/");
            let (ctype, body) = routes
                .iter()
                .find(|(route, _, _)| path.starts_with(route))
                .map(|(_, ctype, body)| (*ctype, body.as_str()))
                .unwrap_or(("text/plain", "missing"));
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\n\r\n",
                body.len()
            );
            let _ = std::io::Write::write_all(&mut stream, header.as_bytes());
            let _ = std::io::Write::write_all(&mut stream, body.as_bytes());
        }
    });
    port
}

/// `insertBefore` 插入的 iframe 必须导航。Disqus 用这条路径挂评论框，
/// 旧出口只派 connectedCallback，子文档不取回，父页收不到 resize。
/// https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
#[test]
fn insert_before_iframe_navigates_and_resizes_parent() {
    let frame = "<!DOCTYPE html><script>parent.postMessage('zw-frame','*');</script>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="disqus_thread"></div>
<script>
  window.addEventListener('message', function (e) {{
    if (e.data !== 'zw-frame') return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.getElementById('disqus_thread').appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  var thread = document.getElementById('disqus_thread');
  thread.insertBefore(f, null);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("insertBefore iframe should navigate and resize parent");
    fn find_height(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height(child, id))
    }
    let height = find_height(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe contentWindow 必须暴露 atob 与 requestAnimationFrame。
/// Disqus 用隐藏 iframe 探测这两项，缺一则 unsupported，评论区进入 degraded 500px。
/// https://html.spec.whatwg.org/multipage/webappapis.html#windoworworkerglobalscope
/// https://html.spec.whatwg.org/multipage/imagebitmap-and-animations.html#dom-animationframeprovider-requestanimationframe
#[test]
fn iframe_content_window_exposes_atob_and_animation_frame() {
    let html = r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  var d = document.createElement('iframe');
  d.style.display = 'none';
  document.body.appendChild(d);
  var w = d.contentWindow;
  var ok = w && typeof w.atob === 'function' && typeof w.requestAnimationFrame === 'function'
    && w.atob('QQ==') === 'A';
  var box = document.createElement('div');
  box.id = ok ? 'supported' : 'unsupported';
  box.style.height = ok ? '200px' : '10px';
  document.body.appendChild(box);
  document.getElementById('out').textContent = ok ? 'supported' : 'unsupported';
</script>
</body></html>"#;
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let supported = doc
        .get_element_by_id("supported")
        .expect("iframe contentWindow should expose atob and requestAnimationFrame");
    fn find_height(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height(child, id))
    }
    let height = find_height(&root, supported).expect("supported layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "supported box height should be 200, got {height}"
    );
}

/// iframe 里的 `type=text/json` 是 data block，不能挡住后面的 classic script。
/// 旧路径把 JSON 并进合并 Function，SyntaxError 后评论 iframe 脚本整段不跑。
/// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
#[test]
fn iframe_json_data_block_does_not_block_following_script() {
    let frame = "<!DOCTYPE html><html><body>\
<script type=\"text/json\">{\"session\":{\"ok\":true}}</script>\
<script>parent.postMessage('zw-after-json','*');</script>\
</body></html>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (e.data !== 'zw-after-json') return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("classic script after iframe JSON data block should run");
    fn find_height(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height(child, id))
    }
    let height = find_height(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe 文档 `head.appendChild(script)` 必须取回并执行外链。
/// Disqus comments 把 lounge.load 插到 head；旧 head 视图不走 iframe 脚本载入桥。
/// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
#[test]
fn iframe_head_append_script_fetches_and_runs() {
    let script = "parent.postMessage('zw-head-script','*');";
    let frame = "<!DOCTYPE html><html><head></head><body><script>\
var s = document.createElement('script');\
s.src = 'head-script.js';\
document.head.appendChild(s);\
</script></body></html>";
    let port = spawn_path_server(vec![
        ("/head-script.js", "text/javascript", script.to_string()),
        ("/frame.html", "text/html", frame.to_string()),
    ]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (e.data !== 'zw-head-script') return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("iframe head script should execute");
    fn find_height(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height(child, id))
    }
    let height = find_height(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe 外链 classic script 的顶层 var/function 必须能被后续脚本读到。
/// 帧脚本读自己的 location.href 不能被跨源门拦住。
/// Disqus common.bundle 用 `var require` 暴露加载器；旧 Function 包装把它留在局部。
/// https://html.spec.whatwg.org/multipage/webappapis.html#run-a-classic-script
#[test]
fn iframe_fetched_script_exports_var_to_window() {
    // `void` 不能进导出名单；压缩脚本常见 `var x = (0, void 0)`。
    let export_js = "var zwVoidPad = (0, void 0); var zwExportProbe = 41; function zwExportFn(){ return 7; }";
    let read_js =
        "parent.postMessage('export:' + (window.zwExportProbe === zwExportProbe ? zwExportProbe : 'bad') + ':' + zwExportFn() + ':' + location.protocol, '*');";
    let frame = "<!DOCTYPE html><html><body><script>\
var first = document.createElement('script');\
first.src = 'export.js';\
first.onload = function(){\
  var second = document.createElement('script');\
  second.src = 'read.js';\
  document.body.appendChild(second);\
};\
document.body.appendChild(first);\
</script></body></html>";
    let port = spawn_path_server(vec![
        ("/export.js", "text/javascript", export_js.to_string()),
        ("/read.js", "text/javascript", read_js.to_string()),
        ("/frame.html", "text/html", frame.to_string()),
    ]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (String(e.data).indexOf('export:') !== 0) return;
    var box = document.createElement('div');
    box.id = e.data === 'export:41:7:http:' ? 'injected' : 'bad';
    box.style.height = e.data === 'export:41:7:http:' ? '200px' : '10px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("later iframe script should read exported var, function, and location");
    fn find_height(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height(child, id))
    }
    let height = find_height(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe 的 `documentElement.className` 必须反射 class，缺省为空串。
/// Modernizr 会对它调用 `.replace`；旧 html 视图没有这个 IDL，评论脚本在这里停住。
/// https://html.spec.whatwg.org/multipage/dom.html#dom-element-classname
#[test]
fn iframe_document_element_classname_reflects_class() {
    let frame = "<!DOCTYPE html><html class=\"no-js\"><body><script>\
var root = document.documentElement;\
var next = String(root.className).replace(/(^|\\s)no-js(\\s|$)/, '$1$2') + ' js';\
root.className = next;\
parent.postMessage('cn:' + root.className + ':' + root.getAttribute('class'), '*');\
</script></body></html>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (e.data !== 'cn: js: js') return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("iframe documentElement.className should support replace and assignment");
    fn find_height(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height(child, id))
    }
    let height = find_height(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe `setTimeout` 回调仍须按子文档读 `location`。
/// 脚本执行章在回调前复位后，跨源门会把读者当成宿主页。Disqus `common/main`
/// 经 RequireJS 定时器读 `window.location.search`，评论 iframe 因此起不来。
/// https://html.spec.whatwg.org/multipage/nav-history-apis.html#location
#[test]
fn iframe_timer_callback_reads_frame_location() {
    let frame = "<!DOCTYPE html><html><body><script>\
setTimeout(function () {\
  var search = '';\
  try { search = String(window.location.search || ''); }\
  catch (e) { search = 'throw'; }\
  parent.postMessage('loc:' + search, '*');\
}, 0);\
</script></body></html>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (e.data !== 'loc:?from=timer') return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html?from=timer';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("iframe timer callback should read the frame location search");
    fn find_height(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height(child, id))
    }
    let height = find_height(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe 里的 fetch/XHR 必须按子文档发 Origin 和 Referer。
/// 旧路径用顶层 `location`，跨源父页会把 Origin 写成父页；file 父页变成 `null`，
/// Disqus 这类按域名校验的 API 回 400，评论 iframe 停在高度 0。
/// https://fetch.spec.whatwg.org/#concept-request-origin
/// https://fetch.spec.whatwg.org/#append-a-request-origin-header
#[test]
fn iframe_fetch_uses_frame_document_origin() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind frame origin server");
    let port = listener.local_addr().expect("frame origin server addr").port();
    std::thread::spawn(move || {
        for incoming in listener.incoming() {
            let Ok(mut stream) = incoming else { continue };
            let mut buf = Vec::new();
            let mut tmp = [0u8; 1024];
            loop {
                let n = std::io::Read::read(&mut stream, &mut tmp).unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 8192 {
                    break;
                }
            }
            let req = String::from_utf8_lossy(&buf);
            let path = req.split_whitespace().nth(1).unwrap_or("/");
            let mut origin = String::new();
            let mut referer = String::new();
            for line in req.lines() {
                let lower = line.to_ascii_lowercase();
                if let Some(value) = lower.strip_prefix("origin:") {
                    origin = value.trim().to_string();
                } else if let Some(value) = lower.strip_prefix("referer:") {
                    referer = value.trim().to_string();
                }
            }
            let (ctype, body) = if path.starts_with("/frame.html") {
                (
                    "text/html",
                    "<!DOCTYPE html><script>\
fetch('/echo').then(function(r){return r.text();}).then(function(t){parent.postMessage('fetch:'+t,'*');}).catch(function(e){parent.postMessage('fetch-err:'+e,'*');});\
var x=new XMLHttpRequest();x.open('GET','/echo-xhr');x.onload=function(){parent.postMessage('xhr:'+x.responseText,'*');};x.onerror=function(){parent.postMessage('xhr-err','*');};x.send();\
</script>"
                        .to_string(),
                )
            } else if path.starts_with("/echo") {
                ("text/plain", format!("origin={origin};referer={referer}"))
            } else {
                ("text/plain", "missing".to_string())
            };
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = std::io::Write::write_all(&mut stream, header.as_bytes());
            let _ = std::io::Write::write_all(&mut stream, body.as_bytes());
        }
    });
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
    var seen = {{fetch:false, xhr:false}};
  window.addEventListener('message', function (e) {{
    var text = String(e.data);
    var frameOrigin = 'http://127.0.0.1:{port}';
    var ok = (text.indexOf('origin=;') >= 0 || text.indexOf('origin=' + frameOrigin) >= 0) &&
      text.indexOf('referer=' + frameOrigin) >= 0 &&
      text.indexOf('null') < 0;
    if (text.indexOf('fetch:') === 0) seen.fetch = ok;
    if (text.indexOf('xhr:') === 0) seen.xhr = ok;
    if (!seen.fetch || !seen.xhr) return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("iframe fetch and xhr should use the frame document origin");
    fn find_height(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height(child, id))
    }
    let height = find_height(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe 子文档的 DocumentFragment.textContent 必须可写。
/// 只有 getter 时 strict 赋值抛 TypeError。jQuery `buildFragment` 会清空
/// fragment，Disqus 评论 iframe 因此初始化失败。
/// https://dom.spec.whatwg.org/#dom-node-textcontent
#[test]
fn iframe_fragment_textcontent_setter_replaces_children() {
    let frame = "<!DOCTYPE html><html><body><script>\
'use strict';\
try {\
  var frag = document.createDocumentFragment();\
  var div = document.createElement('div');\
  div.textContent = 'old';\
  frag.appendChild(div);\
  frag.textContent = '';\
  if (frag.childNodes.length !== 0) { parent.postMessage('fail-clear', '*'); }\
  else {\
    frag.textContent = 'kept';\
    if (frag.childNodes.length === 1 && frag.firstChild && frag.firstChild.nodeType === 3 && frag.textContent === 'kept') {\
      parent.postMessage('frag-ok', '*');\
    } else { parent.postMessage('fail-set', '*'); }\
  }\
} catch (e) { parent.postMessage('fail-throw:' + e, '*'); }\
</script></body></html>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (e.data !== 'frag-ok') return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("iframe fragment textContent setter should replace children");
    fn find_height_frag(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height_frag(child, id))
    }
    let height = find_height_frag(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe `innerHTML` 解析出的元素必须能调用 `getElementsByTagName`。
/// 解析节点落到 `Element.prototype` 时品牌检查抛 Illegal invocation。
/// jQuery 用它扫描 fragment 里的 script，评论 iframe 因此起不来。
/// https://dom.spec.whatwg.org/#dom-element-getelementsbytagname
#[test]
fn iframe_innerhtml_child_get_elements_by_tag_name() {
    let frame = "<!DOCTYPE html><html><body><script>\
'use strict';\
try {\
  var host = document.createElement('div');\
  host.innerHTML = '<div id=\"box\"><span></span><span></span></div>';\
  var box = host.firstChild;\
  var spans = box.getElementsByTagName('span');\
  if (spans && spans.length === 2) parent.postMessage('gebtn-ok', '*');\
  else parent.postMessage('gebtn-fail', '*');\
} catch (e) { parent.postMessage('gebtn-throw:' + e, '*'); }\
</script></body></html>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (e.data !== 'gebtn-ok') return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("iframe innerHTML child should support getElementsByTagName");
    fn find_height(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height(child, id))
    }
    let height = find_height(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe 发给父页的 MessageEvent.origin 必须是子文档 origin。
/// 旧路径用顶层 location.origin；product-smoke 父页是 file 文档，origin 为
/// "null"。Disqus embed.js 要求 origin host 等于 iframe host，ready 被丢掉，
/// 评论框高度停在 0。
/// https://html.spec.whatwg.org/multipage/web-messaging.html#dom-messageevent-origin
#[test]
fn iframe_post_message_reports_frame_origin() {
    let frame = "<!DOCTYPE html><script>parent.postMessage('frame-ready','*');</script>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    var frameOrigin = 'http://127.0.0.1:{port}';
    if (e.data !== 'frame-ready' || e.origin !== frameOrigin) return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("iframe postMessage should report the frame document origin");
    fn find_height_origin(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height_origin(child, id))
    }
    let height = find_height_origin(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// 父页在 message listener 里回帖时，iframe 看到的 origin 必须是父页 origin。
/// iframe 投递若把子文档章带进父页 listener，回帖 origin 会变成 iframe 自己，
/// Disqus 的 init 就发不出去。
/// https://html.spec.whatwg.org/multipage/web-messaging.html#dom-messageevent-origin
#[test]
fn parent_reply_post_message_reports_parent_origin() {
    let frame = "<!DOCTYPE html><script>\
window.addEventListener('message',function(e){\
  parent.postMessage('reply-origin='+String(e.origin),'*');\
});\
parent.postMessage('need-reply','*');\
</script>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    var text = String(e.data);
    if (text === 'need-reply') {{
      var frame = document.querySelector('iframe');
      frame.contentWindow.postMessage('init', '*');
      return;
    }}
    var parentOrigin = String(location.origin);
    if (text !== 'reply-origin=' + parentOrigin) return;
    if (text.indexOf('127.0.0.1') >= 0) return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("parent reply should report the parent origin");
    fn find_height_reply(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height_reply(child, id))
    }
    let height = find_height_reply(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// 从 file 父页导航来的跨源 iframe，document.referrer 不能是 "null/"。
/// 非 HTTP(S) 源按 referrer policy 不外发 referrer。
/// https://w3c.github.io/webappsec-referrer-policy/#determine-requests-referrer
#[test]
fn iframe_referrer_from_file_parent_is_empty() {
    let frame = "<!DOCTYPE html><script>parent.postMessage('referrer='+String(document.referrer),'*');</script>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (String(e.data) !== 'referrer=') return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let base = std::env::current_dir().expect("cwd for file parent referrer");
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, Some(base.as_path()));
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("file parent iframe referrer should be empty");
    fn find_height_ref(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height_ref(child, id))
    }
    let height = find_height_ref(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe 的 body 和 documentElement 必须提供 getClientRects。
/// 旧 body 视图和 html 视图缺这个方法，jQuery 读可见性时抛 TypeError，
/// Disqus 评论 iframe 在 ready 前后停住。
/// https://drafts.csswg.org/cssom-view/#dom-element-getclientrects
#[test]
fn iframe_body_and_document_element_expose_get_client_rects() {
    let frame = "<!DOCTYPE html><html><body><script>\
try {\
  var bodyRects = document.body.getClientRects();\
  var htmlRects = document.documentElement.getClientRects();\
  var bodyBox = document.body.getBoundingClientRect();\
  if (bodyRects && typeof bodyRects.length === 'number' && htmlRects && typeof htmlRects.length === 'number' && bodyBox) parent.postMessage('gcr-ok', '*');\
  else parent.postMessage('gcr-bad', '*');\
} catch (e) { parent.postMessage('gcr-throw:' + e, '*'); }\
</script></body></html>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (e.data !== 'gcr-ok') return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("iframe body and documentElement should expose getClientRects");
    fn find_height_gcr(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height_gcr(child, id))
    }
    let height = find_height_gcr(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe 的 documentElement 必须给出布局高度和 client rect。
/// jQuery `$("html").height()` 在 rect 列表为空时把评论 iframe 高度写成 0。
/// https://drafts.csswg.org/cssom-view/#dom-element-scrollheight
#[test]
fn iframe_document_element_scroll_height_reflects_layout() {
    let frame = "<!DOCTYPE html><html><body style=\"margin:0\"><div style=\"height:80px\"></div><script>\
try {\
  var h = document.documentElement.scrollHeight;\
  var b = document.body.scrollHeight;\
  var oh = document.documentElement.offsetHeight;\
  var rects = document.documentElement.getClientRects();\
  if (h >= 79 && h < 120 && b >= 79 && oh >= 79 && rects && rects.length > 0) parent.postMessage('scroll-ok:' + h, '*');\
  else parent.postMessage('scroll-bad:' + h + ':' + b + ':' + oh + ':' + (rects && rects.length), '*');\
} catch (e) { parent.postMessage('scroll-throw:' + e, '*'); }\
</script></body></html>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (String(e.data).indexOf('scroll-ok:') !== 0) return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("iframe documentElement.scrollHeight should reflect laid-out content");
    fn find_height_scroll(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height_scroll(child, id))
    }
    let height = find_height_scroll(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe 里 `link.rel = "stylesheet"` 必须写回 rel 属性，外链 CSS 才能进入嵌套排版。
/// 旧帧工厂只反射 href，Disqus lounge 的样式表丢失，评论高度按无样式内容计算。
/// https://html.spec.whatwg.org/multipage/semantics.html#dom-link-rel
/// https://html.spec.whatwg.org/multipage/semantics.html#link-type-stylesheet
#[test]
fn iframe_link_rel_idl_loads_stylesheet_for_scroll_height() {
    let sheet = "#box { height: 80px; }";
    let frame = "<!DOCTYPE html><html><head></head><body style=\"margin:0\"><div id=\"box\"></div><script>\
try {\
  var link = document.createElement('link');\
  link.rel = 'stylesheet';\
  link.href = '/sheet.css';\
  document.head.appendChild(link);\
  var rel = link.getAttribute('rel');\
  var h = document.documentElement.scrollHeight;\
  if (rel === 'stylesheet' && h >= 79 && h < 140) parent.postMessage('sheet-ok:' + h, '*');\
  else parent.postMessage('sheet-bad:' + rel + ':' + h, '*');\
} catch (e) { parent.postMessage('sheet-throw:' + e, '*'); }\
</script></body></html>";
    let port = spawn_path_server(vec![
        ("/sheet.css", "text/css", sheet.to_string()),
        ("/frame.html", "text/html", frame.to_string()),
    ]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (String(e.data).indexOf('sheet-ok:') !== 0) return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("iframe link.rel should load stylesheet and reflect laid-out height");
    fn find_height_sheet(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height_sheet(child, id))
    }
    let height = find_height_sheet(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe 文档必须提供 `document.styleSheets`，且 `insertRule` 写回 `<style>` 文本。
/// Disqus lounge 插入带 id 的 style 后轮询 `ownerNode.id`；旧实现 getter 缺失，轮询耗尽 defer 预算。
/// https://drafts.csswg.org/cssom/#dom-document-stylesheets
/// https://drafts.csswg.org/cssom/#dom-cssstylesheet-insertrule
#[test]
fn iframe_document_stylesheets_finds_inserted_style_and_persists_insertrule() {
    let frame = "<!DOCTYPE html><html><head><style id=\"parsed\">#box{height:10px}</style></head><body style=\"margin:0\"><div id=\"box\"></div><script>\
try {\
  var sheets0 = document.styleSheets;\
  var parsedHit = false;\
  if (sheets0 && sheets0.length) {\
    for (var i = 0; i < sheets0.length; i++) {\
      var o0 = sheets0[i] && (sheets0[i].ownerNode || sheets0[i].owningElement);\
      if (o0 && o0.id === 'parsed') parsedHit = true;\
    }\
  }\
  var s = document.createElement('style');\
  s.id = 'css_probe';\
  document.head.appendChild(s);\
  s.appendChild(document.createTextNode(''));\
  var sheets = document.styleSheets;\
  var hit = null;\
  if (sheets && sheets.length) {\
    for (var j = 0; j < sheets.length; j++) {\
      var o = sheets[j] && (sheets[j].ownerNode || sheets[j].owningElement);\
      if (o && o.id === 'css_probe') hit = sheets[j];\
    }\
  }\
  if (!parsedHit || !hit) {\
    parent.postMessage('ss-miss:' + (sheets0 ? sheets0.length : -1) + ':' + parsedHit + ':' + (sheets ? sheets.length : -1), '*');\
  } else {\
    hit.insertRule('#box { height: 80px; }', hit.cssRules.length);\
    var text = String(s.textContent || '');\
    var h = document.documentElement.scrollHeight;\
    if (text.indexOf('height') >= 0 && h >= 79) parent.postMessage('ss-ok:' + h, '*');\
    else parent.postMessage('ss-bad:' + text + ':' + h, '*');\
  }\
} catch (e) { parent.postMessage('ss-throw:' + e, '*'); }\
</script></body></html>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (String(e.data).indexOf('ss-ok:') !== 0) return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("iframe document.styleSheets should expose inserted style and persist insertRule");
    fn find_height_ss(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height_ss(child, id))
    }
    let height = find_height_ss(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe `contentWindow` 必须是 Window，不能被当成普通对象。
/// 旧子窗原型 constructor 是 Object，`Object.prototype.toString` 落到
/// WindowProperties。Immer 会草稿这个 window，而 `window.self === window`，
/// finalize 沿 `Object.entries` 递归直到栈溢出，Disqus 编辑器挂不上。
/// https://webidl.spec.whatwg.org/#js-window
/// https://webidl.spec.whatwg.org/#es-toStringTag
#[test]
fn iframe_window_is_not_a_plain_object_for_immer_walk() {
    let frame = "<!DOCTYPE html><html><body><script>\
try {\
  var tag = Object.prototype.toString.call(window);\
  var proto = Object.getPrototypeOf(window);\
  var ctor = proto && proto.constructor;\
  var plain = ctor === Object;\
  var depth = 0;\
  var seen = [];\
  function walk(obj) {\
    depth++;\
    if (depth > 24) throw new Error('walk-depth');\
    if (seen.indexOf(obj) >= 0) return;\
    seen.push(obj);\
    if (!plain && obj && typeof obj === 'object') {\
      var entries = Object.entries(obj);\
      for (var i = 0; i < entries.length; i++) {\
        if (entries[i][1] === window) walk(entries[i][1]);\
      }\
    }\
  }\
  if (tag === '[object Window]' && !plain && window.self === window) {\
    walk(window);\
    parent.postMessage('win-ok:' + tag, '*');\
  } else {\
    parent.postMessage('win-bad:' + tag + ':' + (ctor && ctor.name) + ':' + plain, '*');\
  }\
} catch (e) { parent.postMessage('win-throw:' + e, '*'); }\
</script></body></html>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (String(e.data).indexOf('win-ok:') !== 0) return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("iframe window should stringify as Window and survive a cyclic self walk");
    fn find_height_win(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height_win(child, id))
    }
    let height = find_height_win(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe 工厂节点 `replaceChild(node, node)` 必须保持节点仍在父节点下。
/// 旧实现先 `removeChild` 再查找 oldChild，自身替换会把节点摘掉且不再插回。
/// Disqus 评论表单在 session `change:id` 后走 `parent.replaceChild(form, form)`，
/// 表单被摘空，评论 iframe 高度停在骨架高度。
/// https://dom.spec.whatwg.org/#dom-node-replacechild
#[test]
fn iframe_replace_child_with_itself_keeps_node_connected() {
    let frame = "<!DOCTYPE html><html><body style=\"margin:0\"><div id=\"form\"><form id=\"reply\"><textarea>keep</textarea></form></div><script>\
try {\
  var host = document.getElementById('form');\
  var reply = document.getElementById('reply');\
  var before = host.childNodes.length;\
  var returned = host.replaceChild(reply, reply);\
  var still = document.getElementById('reply');\
  var text = still && still.querySelector && still.querySelector('textarea') ? String(still.querySelector('textarea').textContent || '') : '';\
  if (returned === reply && still === reply && reply.parentNode === host && host.childNodes.length === before && text === 'keep') {\
    parent.postMessage('rc-ok:' + host.childNodes.length, '*');\
  } else {\
    parent.postMessage('rc-bad:' + before + ':' + host.childNodes.length + ':' + (reply.parentNode === host) + ':' + text, '*');\
  }\
} catch (e) { parent.postMessage('rc-throw:' + e, '*'); }\
</script></body></html>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (String(e.data).indexOf('rc-ok:') !== 0) return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("iframe replaceChild(node, node) should keep the node connected");
    fn find_height_rc(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height_rc(child, id))
    }
    let height = find_height_rc(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe 工厂元素 `style.display = "none"` 必须写回 style 属性。
/// 旧实现构造期把 undefined 元素传给 style 面板，写回被吞掉，序列化后隐藏节点仍参与排版。
/// Disqus 把 Load more comments 设成 display:none，评论 iframe 因此偏高。
/// https://drafts.csswg.org/cssom-1/#dom-cssstyledeclaration-cssstyledeclaration
/// https://drafts.csswg.org/cssom-1/#update-style-attribute
#[test]
fn iframe_created_element_style_display_none_serializes_for_layout() {
    let frame = "<!DOCTYPE html><html><body style=\"margin:0\"><script>\
try {\
  var box = document.createElement('div');\
  box.style.height = '200px';\
  box.style.display = 'none';\
  document.body.appendChild(box);\
  var attr = box.getAttribute('style') || '';\
  var h = document.documentElement.scrollHeight;\
  if (attr.indexOf('display') >= 0 && attr.indexOf('none') >= 0 && h < 40) parent.postMessage('hide-ok:' + h, '*');\
  else parent.postMessage('hide-bad:' + attr + ':' + h, '*');\
} catch (e) { parent.postMessage('hide-throw:' + e, '*'); }\
</script></body></html>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (String(e.data).indexOf('hide-ok:') !== 0) return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("iframe style.display=none should serialize and drop the hidden box from layout");
    fn find_height_hide(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height_hide(child, id))
    }
    let height = find_height_hide(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}

/// iframe `documentElement` 运行时加上的 class 必须进入嵌套排版序列化。
/// 旧实现只序列化解析期 html 属性，Disqus 后加的 embed-refresh 类匹配不到 lounge 规则。
/// https://html.spec.whatwg.org/multipage/dom.html#dom-element-classname
/// https://html.spec.whatwg.org/multipage/semantics.html#the-html-element
#[test]
fn iframe_document_element_class_serializes_for_layout() {
    let frame = "<!DOCTYPE html><html><head><style>html.zw-embed #box{height:200px}</style></head><body style=\"margin:0\"><div id=\"box\"></div><script>\
try {\
  document.documentElement.className = 'zw-embed';\
  var cls = document.documentElement.getAttribute('class') || '';\
  var h = document.documentElement.scrollHeight;\
  if (cls.indexOf('zw-embed') >= 0 && h >= 199) parent.postMessage('cls-ok:' + h, '*');\
  else parent.postMessage('cls-bad:' + cls + ':' + h, '*');\
} catch (e) { parent.postMessage('cls-throw:' + e, '*'); }\
</script></body></html>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (String(e.data).indexOf('cls-ok:') !== 0) return;
    var box = document.createElement('div');
    box.id = 'injected';
    box.style.height = '200px';
    document.body.appendChild(box);
  }});
  var f = document.createElement('iframe');
  f.src = 'http://127.0.0.1:{port}/frame.html';
  document.body.appendChild(f);
</script>
</body></html>"#
    );
    let config = ReftestConfig {
        viewport_width: 800,
        viewport_height: 600,
        ..Default::default()
    };
    let (_fb, root, mutated) = render_to_framebuffer_with_layout_with_base(&html, "", &config, None);
    let doc = zero_dom::parse_html(&mutated);
    let injected = doc
        .get_element_by_id("injected")
        .expect("iframe documentElement class should serialize and apply html.zw-embed rules");
    fn find_height_cls(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height_cls(child, id))
    }
    let height = find_height_cls(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}
