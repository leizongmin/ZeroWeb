//! 动态插入的 iframe 在结构重建后仍须能按 handle 改高度。
//!
//! Disqus 先 `createElement('iframe')` 再在后续回调里 `style.setProperty('height', …)`。
//! 结构批会 `render_html` 换代并清空 handle 表；若重锚丢掉新建 iframe 的 handle，
//! 后续高度写入被跳过，评论盒保持 `height: 0`。
//!
//! https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
//! https://drafts.csswg.org/cssom-1/#dom-cssstyledeclaration-setproperty

use crate::js_dom_bridge::DomMutation;
use crate::pipeline::RenderPipeline;
use zero_layout_engine::types::LayoutBox;

fn iframe_box_height(pipeline: &RenderPipeline, id: &str) -> f32 {
    let doc = pipeline.cached_doc_shared().expect("cached document");
    let doc = doc.borrow();
    let node = doc
        .query_selector(doc.root(), &format!("#{id}"))
        .unwrap_or_else(|| panic!("iframe #{id} missing"));
    let layout = pipeline.layout().expect("layout");
    fn walk(layout: &LayoutBox, node: zero_dom::NodeId) -> Option<f32> {
        if layout.node_id == Some(node) {
            return Some(layout.height);
        }
        layout.children.iter().find_map(|child| walk(child, node))
    }
    walk(&layout.root, node).unwrap_or_else(|| panic!("iframe #{id} has no layout box"))
}

fn insert_iframe_mutations() -> Vec<DomMutation> {
    vec![
        DomMutation::CreateElement {
            handle: "__n1".into(),
            tag: "iframe".into(),
        },
        DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "id".into(),
            value: "probe".into(),
        },
        DomMutation::SetAttrOnHandle {
            handle: "__n1".into(),
            name: "style".into(),
            value: "height: 0px; width: 100%; border: 0; display: block".into(),
        },
        DomMutation::AppendChild {
            parent_selector: "#host".into(),
            child_handle: "__n1".into(),
        },
    ]
}

#[test]
fn dynamic_iframe_keeps_handle_after_structural_rebuild() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    pipeline.render_html(
        "<html><body><div id=\"host\"></div></body></html>",
        "iframe{display:block;width:100%;border:0}",
    );

    let (_, snapshot, handles) = pipeline
        .render_with_dom_mutations(&insert_iframe_mutations(), "iframe{display:block;width:100%;border:0}")
        .expect("insert iframe");
    let snapshot = snapshot.expect("structural insert snapshots html");
    assert!(
        snapshot.contains("id=\"probe\"") || snapshot.contains("id=probe"),
        "inserted iframe must survive HTML snapshot: {snapshot}"
    );
    assert_eq!(
        handles.get("__n1").map(String::as_str),
        Some("#probe"),
        "inserted iframe handle must publish #probe, got {handles:?}"
    );
    assert!(
        iframe_box_height(&pipeline, "probe") < 1.0,
        "initial height 0 must apply, got {}",
        iframe_box_height(&pipeline, "probe")
    );

    pipeline
        .render_with_dom_mutations(
            &[DomMutation::SetStyleOnHandle {
                handle: "__n1".into(),
                property: "height".into(),
                value: "180px".into(),
            }],
            "iframe{display:block;width:100%;border:0}",
        )
        .expect("later height update");
    let height = iframe_box_height(&pipeline, "probe");
    assert!(
        (height - 180.0).abs() < 1.0,
        "later handle style write must resize dynamic iframe, got {height}"
    );
}

#[test]
fn dynamic_iframe_keeps_handle_after_deferred_batch_rebuild() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let css = "iframe{display:block;width:100%;border:0}";
    pipeline.render_html("<html><body><div id=\"host\"></div></body></html>", css);

    pipeline.set_defer_render(true);
    let (_, snapshot, handles) = pipeline
        .render_with_dom_mutations(&insert_iframe_mutations(), css)
        .expect("deferred insert");
    pipeline.set_defer_render(false);
    let snapshot = snapshot.expect("deferred insert snapshots html");
    let reanchor: Vec<(String, String)> = handles.iter().map(|(h, s)| (h.clone(), s.clone())).collect();
    pipeline.render_after_deferred_batch(&snapshot, css, &reanchor);

    pipeline
        .render_with_dom_mutations(
            &[DomMutation::SetAttrOnHandle {
                handle: "__n1".into(),
                name: "style".into(),
                value: "height: 180px; width: 100%; border: 0; display: block".into(),
            }],
            css,
        )
        .expect("later style attribute write");
    let height = iframe_box_height(&pipeline, "probe");
    assert!(
        (height - 180.0).abs() < 1.0,
        "deferred rebuild must keep iframe handle for later style writes, got {height}"
    );
}

/// 批量换代时重锚表可能不含评论 iframe 的创建 handle。
/// Disqus 仍用旧 `__n{n}` 写高度；只按本批 selector 重锚会丢掉该 handle，评论盒保持 0。
/// https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
#[test]
fn deferred_batch_rebuild_keeps_iframe_handle_without_reanchor_selector() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let css = "iframe{display:block;width:100%;border:0}";
    pipeline.render_html("<html><body><div id=\"host\"></div></body></html>", css);

    pipeline.set_defer_render(true);
    let (_, snapshot, _) = pipeline
        .render_with_dom_mutations(&insert_iframe_mutations(), css)
        .expect("deferred insert");
    pipeline.set_defer_render(false);
    let snapshot = snapshot.expect("deferred insert snapshots html");
    pipeline.render_after_deferred_batch(&snapshot, css, &[]);

    pipeline
        .render_with_dom_mutations(
            &[DomMutation::SetStyleOnHandle {
                handle: "__n1".into(),
                property: "height".into(),
                value: "180px".into(),
            }],
            css,
        )
        .expect("later height write without reanchor selector");
    let height = iframe_box_height(&pipeline, "probe");
    assert!(
        (height - 180.0).abs() < 1.0,
        "deferred rebuild must keep iframe handle even when the reanchor list omitted it, got {height}"
    );
}

/// 评论 iframe 在前一批已经重锚。后一批只插入无关节点时，重锚表不再带上
/// 创建 iframe 的 handle；换代仍须保住该 handle，否则后续高度写入被跳过。
/// https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
#[test]
fn later_deferred_batch_keeps_iframe_handle_omitted_from_reanchor() {
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let css = "iframe{display:block;width:100%;border:0}";
    pipeline.render_html("<html><body><div id=\"host\"></div></body></html>", css);

    pipeline.set_defer_render(true);
    let (_, snapshot, handles) = pipeline
        .render_with_dom_mutations(&insert_iframe_mutations(), css)
        .expect("deferred insert");
    pipeline.set_defer_render(false);
    let snapshot = snapshot.expect("deferred insert snapshots html");
    let reanchor: Vec<(String, String)> = handles.iter().map(|(h, s)| (h.clone(), s.clone())).collect();
    pipeline.render_after_deferred_batch(&snapshot, css, &reanchor);

    pipeline.set_defer_render(true);
    let (_, later_snapshot, _) = pipeline
        .render_with_dom_mutations(
            &[
                DomMutation::CreateElement {
                    handle: "__n2".into(),
                    tag: "div".into(),
                },
                DomMutation::AppendChild {
                    parent_selector: "body".into(),
                    child_handle: "__n2".into(),
                },
            ],
            css,
        )
        .expect("later unrelated insert");
    pipeline.set_defer_render(false);
    let later_snapshot = later_snapshot.expect("later insert snapshots html");
    pipeline.render_after_deferred_batch(&later_snapshot, css, &[]);

    pipeline
        .render_with_dom_mutations(
            &[DomMutation::SetStyleOnHandle {
                handle: "__n1".into(),
                property: "height".into(),
                value: "180px".into(),
            }],
            css,
        )
        .expect("height write after later rebuild");
    let height = iframe_box_height(&pipeline, "probe");
    assert!(
        (height - 180.0).abs() < 1.0,
        "later deferred rebuild must keep the earlier iframe handle, got {height}"
    );
}
