/// iframe / detached 文档的 tag 查询：零命中必须直接返回空集，head 节点也要按文档序命中。
/// 旧路径在零命中时序列化整页再交给 host 重解析。窗体 named property 未命中会反复
/// `getElementsByTagName('EMBED'|'FORM'|'IMG'|'OBJECT'|'iframe')`，评论脚本因此赶不上默认超时。
/// https://dom.spec.whatwg.org/#dom-document-getelementsbytagname
/// https://dom.spec.whatwg.org/#dom-nonelementparentnode-getelementbyid
#[test]
fn iframe_detached_tag_query_miss_and_head_order() {
    let frame = "<!DOCTYPE html><html><head><script id=\"hs\">window.__head=1;</script></head>\
<body><script id=\"bs\">window.__body=1;</script><div id=\"box\"></div>\
<script>\
try {\
  var forms = document.getElementsByTagName('form');\
  var missing = document.querySelector('form');\
  var scripts = document.getElementsByTagName('script');\
  var head = document.getElementById('hs');\
  var ids = [];\
  for (var i = 0; i < scripts.length; i++) ids.push(scripts[i].id || '');\
  var form = document.createElement('form');\
  form.id = 'added';\
  document.body.appendChild(form);\
  var after = document.getElementsByTagName('form');\
  var ok = forms.length === 0 && missing === null\
    && head && head.id === 'hs' && ids[0] === 'hs' && ids.indexOf('bs') > 0\
    && after.length === 1 && after[0].id === 'added';
  parent.postMessage(ok ? 'query-ok' : ('query-bad:' + forms.length + ':' + ids.join(',') + ':' + after.length), '*');\
} catch (e) { parent.postMessage('query-throw:' + e, '*'); }\
</script></body></html>";
    let port = spawn_path_server(vec![("/frame.html", "text/html", frame.to_string())]);
    let html = format!(
        r#"<!DOCTYPE html><html><body style="margin:0">
<div id="out">pending</div>
<script>
  window.addEventListener('message', function (e) {{
    if (String(e.data) !== 'query-ok') return;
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
    let injected = doc.get_element_by_id("injected").expect(
        "iframe tag query should miss empty collections, see head scripts, and find a form appended later",
    );
    fn find_height_query(b: &zero_layout_engine::types::LayoutBox, id: zero_dom::NodeId) -> Option<f32> {
        if b.node_id == Some(id) {
            return Some(b.height);
        }
        b.children.iter().find_map(|child| find_height_query(child, id))
    }
    let height = find_height_query(&root, injected).expect("injected layout box");
    assert!(
        (height - 200.0).abs() < 0.5,
        "injected box height should be 200, got {height}"
    );
}
