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

#[test]
fn renderer_batch_path_keeps_created_iframe_handle_after_query_rebind() {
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

    // Disqus 评论树一次就能超过旧 ledger 512 上限。填节点后再查询同一 iframe，
    // 倒置表只留查询 handle，创建时的 `__n1` 必须仍能写高度。
    let mut fill = Vec::new();
    for i in 0..600 {
        let handle = format!("__fill{i}");
        fill.push(zero_engine::DomMutation::CreateElement {
            handle: handle.clone(),
            tag: "div".into(),
        });
        fill.push(zero_engine::DomMutation::SetAttrOnHandle {
            handle: handle.clone(),
            name: "id".into(),
            value: format!("zw-fill-{i}"),
        });
        fill.push(zero_engine::DomMutation::AppendChild {
            parent_selector: "body".into(),
            child_handle: handle,
        });
    }
    wv.begin_script_batch();
    wv.apply_dom_mutations_and_render(&fill)
        .expect("fill comment-tree sized handle set");
    wv.end_script_batch().expect("render fill nodes");

    let queried = wv
        .execute_script_with_dom("document.getElementById('probe') && document.getElementById('probe').id;")
        .expect("query iframe after fill");
    assert!(
        queried.contains("probe"),
        "query should still find the iframe, got {queried}"
    );
    assert!(
        wv.html_content().contains("zw-fill-599"),
        "fill nodes should land in host HTML, html={}",
        wv.html_content()
    );
    wv.rebind_selector_and_drop_ledger_for_test("#probe", "__nQuery", "__n1");

    wv.reparse_html_dropping_handles_for_test(css);

    wv.begin_script_batch();
    wv.apply_dom_mutations_and_render(&[zero_engine::DomMutation::SetStyleOnHandle {
        handle: "__n1".into(),
        property: "height".into(),
        value: "180px".into(),
    }])
    .expect("later height write on creating handle");
    wv.end_script_batch().expect("render resized iframe");

    let tag = iframe_style(wv.html_content());
    assert!(
        tag.contains("180"),
        "creating iframe handle must survive query rebind, ledger pressure, and reparse, iframe tag={tag}, html={}",
        wv.html_content()
    );
}

/// 后续无关结构批会再次全量换代。评论 iframe 的创建 handle 即使不在该批
/// 重锚表里，也必须还能写高度，否则评论盒停在 0。
/// https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
#[test]
fn renderer_batch_path_keeps_iframe_handle_across_later_unrelated_rebuild() {
    let mut wv = WebView::new(WebViewConfig {
        width: 800,
        height: 600,
        ..Default::default()
    });
    let css = "iframe{display:block;width:100%;border:0}";
    wv.load_html("<html><body><div id=\"host\"></div></body></html>", Some(css));

    wv.begin_script_batch();
    wv.apply_dom_mutations_and_render(&[
        zero_engine::DomMutation::CreateElement {
            handle: "__n1".into(),
            tag: "iframe".into(),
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
    ])
    .expect("insert iframe without id");
    wv.end_script_batch().expect("render inserted iframe");

    wv.begin_script_batch();
    wv.apply_dom_mutations_and_render(&[
        zero_engine::DomMutation::CreateElement {
            handle: "__n2".into(),
            tag: "div".into(),
        },
        zero_engine::DomMutation::SetAttrOnHandle {
            handle: "__n2".into(),
            name: "id".into(),
            value: "later".into(),
        },
        zero_engine::DomMutation::AppendChild {
            parent_selector: "body".into(),
            child_handle: "__n2".into(),
        },
    ])
    .expect("later unrelated insert");
    wv.end_script_batch().expect("render later insert");

    wv.begin_script_batch();
    wv.apply_dom_mutations_and_render(&[zero_engine::DomMutation::SetStyleOnHandle {
        handle: "__n1".into(),
        property: "height".into(),
        value: "180px".into(),
    }])
    .expect("later height write on creating handle");
    wv.end_script_batch().expect("render resized iframe");

    let html = wv.html_content();
    assert!(
        html.contains("180"),
        "later unrelated rebuild must keep creating iframe handle, html={html}"
    );
}

#[test]
fn disqus_style_set_property_height_reaches_host_html() {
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
  document.getElementById('host').insertBefore(frame, null);
  window.__probe = frame;
</script>
</body></html>"#,
        Some("iframe{display:block;width:100%;border:0}"),
    );
    wv.run_page_scripts().expect("page scripts");
    let height = wv
        .execute_script_with_dom(
            "window.__probe.style.setProperty('height', '461px', 'important'); window.__probe.style.height;",
        )
        .expect("important height write");
    assert!(
        height.contains("461"),
        "JS view should accept important height write, got {height}"
    );
    let tag = iframe_style(wv.html_content());
    assert!(
        tag.contains("461"),
        "host HTML must apply Disqus-style important height write, iframe tag={tag}, html={}",
        wv.html_content()
    );
}

/// 加载完成后的同址预算重渲染会再次进入 `prepare_document_state`。
/// 这时清掉 live iframe 文档，下一帧就只剩空白评论盒。
/// https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
#[test]
fn same_url_prepare_keeps_iframe_paint_documents() {
    let mut wv = WebView::new(WebViewConfig {
        width: 800,
        height: 600,
        ..Default::default()
    });
    wv.load_html(
        "<html><body><iframe id=\"probe\" srcdoc=\"<p>kept</p>\"></iframe></body></html>",
        None,
    );
    wv.prepare_document_state("https://example.test/article");
    zero_engine::set_iframe_paint_documents_json(
        r#"[{"id":"probe","src":"","html":"<p>kept</p>","base":"","children":[]}]"#,
    );
    let before = zero_engine::iframe_paint_documents_fingerprint();
    wv.prepare_document_state("https://example.test/article");
    assert_eq!(
        zero_engine::iframe_paint_documents_fingerprint(),
        before,
        "same URL reentry must keep collected iframe documents"
    );
    wv.prepare_document_state("https://example.test/other");
    assert_ne!(
        zero_engine::iframe_paint_documents_fingerprint(),
        before,
        "cross-document navigation must drop the previous iframe documents"
    );
}

/// JS worker 忙时，绘制收集不能把主线程堵到通道超时。
/// 超时后保留上一轮已收集的子文档，下一拍再取回结果。
/// https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
#[test]
fn iframe_paint_collect_timeout_keeps_previous_documents() {
    let mut wv = WebView::new(WebViewConfig {
        width: 800,
        height: 600,
        ..Default::default()
    });
    wv.load_html(
        "<html><body><iframe id=\"probe\" srcdoc=\"<p>kept</p>\"></iframe></body></html>",
        None,
    );
    zero_engine::set_iframe_paint_documents_json(
        r#"[{"id":"probe","src":"","html":"<p>kept</p>","base":"","children":[]}]"#,
    );
    let before = zero_engine::iframe_paint_documents_fingerprint();
    wv.set_iframe_paint_collect(Some(std::sync::Arc::new(|_script: &str| {
        Err("iframe paint collect pending".to_string())
    })));
    let changed = wv.repaint_if_iframe_paint_documents_changed();
    assert!(!changed, "pending collect must not pretend documents changed");
    assert_eq!(
        zero_engine::iframe_paint_documents_fingerprint(),
        before,
        "pending collect must keep the previous iframe documents"
    );
}

/// 预算渲染步进不得同步收集 iframe。收集留给脚本 drain，避免加载会话被 JS worker 拖住。
/// https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
#[test]
fn budget_render_does_not_collect_iframe_documents() {
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let calls_for_collect = std::sync::Arc::clone(&calls);
    let mut wv = WebView::new(WebViewConfig {
        width: 800,
        height: 600,
        ..Default::default()
    });
    wv.set_iframe_paint_collect(Some(std::sync::Arc::new(move |_script: &str| {
        calls_for_collect.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok("[]".to_string())
    })));
    wv.load_html("<html><body><p>budget</p></body></html>", None);
    let calls_after_load = calls.load(std::sync::atomic::Ordering::SeqCst);
    let mut session = zero_engine::BudgetedRenderSession::new("<html><body><p>budget</p></body></html>", "");
    loop {
        match wv.advance_budget_session(&mut session, 10_000.0) {
            zero_engine::BudgetAdvance::Complete => break,
            zero_engine::BudgetAdvance::InProgress => continue,
        }
    }
    assert_eq!(
        calls.load(std::sync::atomic::Ordering::SeqCst),
        calls_after_load,
        "budget render must reuse collected iframe documents instead of entering JS"
    );
}
