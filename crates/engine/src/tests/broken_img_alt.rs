//! 失败 `<img alt>` 绘制裂图图标和 alt 文本。

use std::collections::HashSet;
use std::sync::Arc;

use crate::pipeline::RenderPipeline;

fn find_img_box(root: &zero_layout_engine::LayoutBox, img_id: zero_dom::NodeId) -> Option<(f32, f32)> {
    let mut stack = vec![root];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(img_id) {
            return Some((b.content_width, b.content_height));
        }
        stack.extend(b.children.iter());
    }
    None
}

/// 定谳失败且带 alt 时，布局盒非零，绘制 alt 字形。
/// https://html.spec.whatwg.org/multipage/rendering.html#images-3
#[test]
fn broken_img_alt_paints_fallback_text() {
    let src = "images/cc_unavailable.png";
    zero_layout_engine::image_state::set_broken_image_src_hashes(Arc::new(HashSet::from([
        zero_layout_engine::image_state::image_src_hash_key(src),
    ])));
    let html = r#"<html><body style="margin:0;font-size:14px;line-height:23.8px">
<img src="images/cc_unavailable.png" alt="知识共享许可协议">
</body></html>"#;
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let result = pipeline.render_html(html, "");
    let doc = pipeline.cached_doc.as_ref().expect("doc").borrow();
    let img_id = doc.get_elements_by_tag_name("img").into_iter().next().expect("img");
    let (w, h) = find_img_box(&result.layout.root, img_id).expect("img box");
    assert!(w > 16.0, "broken alt img should be wider than the icon, got {w}");
    assert!(h > 16.0, "broken alt img should be at least the icon tall, got {h}");
    let glyphs: String = result
        .display_list
        .primitives
        .glyphs
        .iter()
        .filter_map(|g| char::from_u32(g.glyph_id))
        .collect();
    assert!(
        glyphs.contains("知识共享许可协议"),
        "paint should emit alt glyphs, got {glyphs:?}"
    );
    zero_layout_engine::image_state::set_broken_image_src_hashes(Arc::new(HashSet::new()));
}

/// 未发布失败集时，缺图保持 0 尺寸，不把 pending 画成 alt。
#[test]
fn pending_img_does_not_paint_alt() {
    zero_layout_engine::image_state::set_broken_image_src_hashes(Arc::new(HashSet::new()));
    let html = r#"<html><body style="margin:0">
<img src="images/cc_unavailable.png" alt="知识共享许可协议">
</body></html>"#;
    let mut pipeline = RenderPipeline::new(800.0, 600.0);
    let result = pipeline.render_html(html, "");
    let glyphs: String = result
        .display_list
        .primitives
        .glyphs
        .iter()
        .filter_map(|g| char::from_u32(g.glyph_id))
        .collect();
    assert!(
        !glyphs.contains("知识共享许可协议"),
        "pending img must not paint alt text, got {glyphs:?}"
    );
}
