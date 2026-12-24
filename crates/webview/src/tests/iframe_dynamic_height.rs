//! 动态插入的 iframe 在后续回调里改高度，宿主布局必须跟上。
//!
//! 页面脚本持有 `createElement('iframe')` 返回的节点，稍后写 `style.height`。
//! 结构重建若丢掉该 handle，宿主会跳过写入，iframe 停在初始 0 高。
//!
//! https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
//! https://drafts.csswg.org/cssom-1/#dom-cssstyledeclaration-setproperty

use super::super::*;

fn iframe_style(html: &str) -> String {
    let Some(start) = html.find("<iframe") else {
        return String::new();
    };
    let rest = &html[start..];
    let end = rest.find('>').unwrap_or(rest.len());
    rest[..end].to_string()
}

#[test]
fn dynamic_iframe_later_style_write_updates_host_html() {
    let mut wv = WebView::new(WebViewConfig {
        width: 800,
        height: 600,
        ..Default::default()
    });
    wv.load_html(
        r#"<html><body>
<div id="host"></div>
<script>
  var frame = document.createElement('iframe');
  frame.id = 'probe';
  frame.style.height = '0px';
  frame.style.width = '100%';
  frame.style.border = '0';
  frame.style.display = 'block';
  document.getElementById('host').appendChild(frame);
  window.__probe = frame;
</script>
</body></html>"#,
        Some("iframe{display:block;width:100%;border:0}"),
    );
    wv.run_page_scripts().expect("page scripts");
    let inserted = iframe_style(wv.html_content());
    assert!(
        inserted.contains("probe"),
        "iframe should be inserted, html={}",
        wv.html_content()
    );

    let height = wv
        .execute_script_with_dom("window.__probe.style.height = '180px'; window.__probe.style.height;")
        .expect("later height write");
    assert!(
        height.contains("180"),
        "JS view should accept later height write, got {height}"
    );
    let tag = iframe_style(wv.html_content());
    assert!(
        tag.contains("180"),
        "host HTML must apply later iframe height write, iframe tag={tag}, html={}",
        wv.html_content()
    );
}

#[test]
fn renderer_batch_path_keeps_dynamic_iframe_handle_for_later_style() {
    let mut wv = WebView::new(WebViewConfig {
        width: 800,
        height: 600,
        ..Default::default()
    });
    wv.load_html(
        "<html><body><div id=\"host\"></div></body></html>",
        Some("iframe{display:block;width:100%;border:0}"),
    );

    let insert = [
        zero_engine::DomMutation::CreateElement {
            handle: "__n1".into(),
            tag: "iframe".into(),
        },
        zero_engine::DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "id".into(),
            value: "probe".into(),
        },
        zero_engine::DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "style".into(),
            value: "height: 0px; width: 100%; border: 0; display: block".into(),
        },
        zero_engine::DomMutation::AppendChild {
            parent_selector: "#host".into(),
            child_handle: "__n1".into(),
        },
    ];
    wv.begin_script_batch();
    wv.apply_dom_mutations_and_render(&insert)
        .expect("insert iframe through renderer batch path");
    wv.end_script_batch().expect("render inserted iframe");

    wv.begin_script_batch();
    wv.apply_dom_mutations_and_render(&[
        zero_engine::DomMutation::SetStyleOnHandle {
            handle: "__n1".into(),
            property: "height".into(),
            value: "180px".into(),
        },
        zero_engine::DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "style".into(),
            value: "height: 180px;".into(),
        },
    ])
    .expect("later iframe height write");
    wv.end_script_batch().expect("render resized iframe");

    let tag = iframe_style(wv.html_content());
    assert!(
        tag.contains("180"),
        "renderer batch path must keep dynamic iframe handle, iframe tag={tag}, html={}",
        wv.html_content()
    );
}

#[test]
fn renderer_batch_path_keeps_iframe_handle_after_style_only_rebuild() {
    let mut wv = WebView::new(WebViewConfig {
        width: 800,
        height: 600,
        ..Default::default()
    });
    wv.load_html(
        "<html><body><div id=\"host\"></div></body></html>",
        Some("iframe{display:block;width:100%;border:0}"),
    );

    let insert = [
        zero_engine::DomMutation::CreateElement {
            handle: "__n1".into(),
            tag: "iframe".into(),
        },
        zero_engine::DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "id".into(),
            value: "probe".into(),
        },
        zero_engine::DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "style".into(),
            value: "height: 0px; width: 100%; border: 0; display: block".into(),
        },
        zero_engine::DomMutation::AppendChild {
            parent_selector: "#host".into(),
            child_handle: "__n1".into(),
        },
    ];
    wv.begin_script_batch();
    wv.apply_dom_mutations_and_render(&insert)
        .expect("insert iframe through renderer batch path");
    wv.end_script_batch().expect("render inserted iframe");

    // Disqus 先把高度写成 0，这一批结束后会再全量重建文档。
    wv.begin_script_batch();
    wv.apply_dom_mutations_and_render(&[zero_engine::DomMutation::SetStyleOnHandle {
        handle: "__n1".into(),
        property: "height".into(),
        value: "0px".into(),
    }])
    .expect("initial zero height");
    wv.end_script_batch().expect("render zero height iframe");

    wv.begin_script_batch();
    wv.apply_dom_mutations_and_render(&[
        zero_engine::DomMutation::SetStyleOnHandle {
            handle: "__n1".into(),
            property: "height".into(),
            value: "180px".into(),
        },
        zero_engine::DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "style".into(),
            value: "height: 180px;".into(),
        },
    ])
    .expect("resized iframe height write");
    wv.end_script_batch().expect("render resized iframe");

    let tag = iframe_style(wv.html_content());
    assert!(
        tag.contains("180"),
        "style-only rebuild must keep iframe handle for later height writes, iframe tag={tag}, html={}",
        wv.html_content()
    );
}

#[test]
fn renderer_batch_path_applies_iframe_height_after_handle_reparse() {
    let mut wv = WebView::new(WebViewConfig {
        width: 800,
        height: 600,
        ..Default::default()
    });
    let css = "iframe{display:block;width:100%;border:0}";
    wv.load_html("<html><body><div id=\"host\"></div></body></html>", Some(css));

    let insert = [
        zero_engine::DomMutation::CreateElement {
            handle: "__n1".into(),
            tag: "iframe".into(),
        },
        zero_engine::DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "id".into(),
            value: "probe".into(),
        },
        zero_engine::DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "style".into(),
            value: "height: 0px; width: 100%; border: 0; display: block".into(),
        },
        zero_engine::DomMutation::AppendChild {
            parent_selector: "#host".into(),
            child_handle: "__n1".into(),
        },
    ];
    wv.begin_script_batch();
    wv.apply_dom_mutations_and_render(&insert)
        .expect("insert iframe through renderer batch path");
    wv.end_script_batch().expect("render inserted iframe");

    // 模拟生产换代：HTML 重解析清掉 NodeId handle，页面脚本仍持有旧 `__n1`。
    wv.reparse_html_dropping_handles_for_test(css);

    wv.begin_script_batch();
    wv.apply_dom_mutations_and_render(&[zero_engine::DomMutation::SetStyleOnHandle {
        handle: "__n1".into(),
        property: "height".into(),
        value: "180px".into(),
    }])
    .expect("height write after handle reparse");
    wv.end_script_batch().expect("render resized iframe");

    let tag = iframe_style(wv.html_content());
    assert!(
        tag.contains("180"),
        "renderer path must apply later iframe height via retained selector after handle reparse, iframe tag={tag}, html={}",
        wv.html_content()
    );
}
