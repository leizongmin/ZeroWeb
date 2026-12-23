//! 失败 `<img alt>` 按图标 + alt 文本给固有尺寸（HTML 渲染 §images-3）。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::engine::LayoutEngine;
use crate::image_state::{image_src_hash_key, set_broken_image_src_hashes};
use crate::types::LayoutBox;
use zero_dom::NodeId;
use zero_style_system::StyleSystem;

fn find_box(root: &LayoutBox, node_id: NodeId) -> Option<(f32, f32)> {
    let mut stack = vec![root];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(node_id) {
            return Some((b.width, b.height));
        }
        stack.extend(b.children.iter());
    }
    None
}

fn layout_img(html: &str, decoded: Option<(f32, f32)>) -> (f32, f32) {
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let img_id = doc.get_elements_by_tag_name("img").into_iter().next().expect("img");
    let mut sizes = HashMap::new();
    if let Some(size) = decoded {
        sizes.insert(img_id, size);
    }
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute_with_img_sizes(&doc, &styles, sizes, HashMap::new());
    find_box(&result.root, img_id).expect("img box")
}

fn publish_broken(src: &str) {
    set_broken_image_src_hashes(Arc::new(HashSet::from([image_src_hash_key(src)])));
}

fn clear_broken() {
    set_broken_image_src_hashes(Arc::new(HashSet::new()));
}

/// 失败且带 alt 的 auto 尺寸 img：宽 = 16 + CJK 估计宽，高 = 行高。
/// https://html.spec.whatwg.org/multipage/rendering.html#images-3
#[test]
fn broken_img_with_alt_uses_icon_plus_alt_box() {
    publish_broken("images/cc_unavailable.png");
    let html = r#"<html><body style="margin:0">
<p style="font-size:14px;line-height:23.8px"><a href="license"><img src="images/cc_unavailable.png" alt="知识共享许可协议"></a></p>
</body></html>"#;
    let (w, h) = layout_img(html, None);
    clear_broken();
    // 无字体注入时 CJK 估计宽 = font-size，8 字 × 14 + 图标 16 = 128。
    assert!(
        (w - 128.0).abs() < 0.6,
        "broken alt box width should be icon+alt, got {w}"
    );
    assert!(
        (h - 23.8).abs() < 0.6,
        "broken alt box height should follow line-height, got {h}"
    );
}

/// 未入失败槽的 img 保持 pending/未知回退，不把缺尺寸当成裂图。
#[test]
fn pending_img_without_broken_slot_stays_collapsed() {
    clear_broken();
    // 页脚缺图在行内 `<a>` 里；直接放 body 时旧路径会把 auto 宽拉成包含块宽。
    let html = r#"<html><body style="margin:0">
<p><a href="license"><img src="images/cc_unavailable.png" alt="知识共享许可协议"></a></p>
</body></html>"#;
    let (w, h) = layout_img(html, None);
    assert!(w <= 0.5 && h <= 0.5, "pending img must stay 0-sized, got {w}x{h}");
}

/// 无 alt 的失败图表示空，不生成裂图盒。
#[test]
fn broken_img_without_alt_stays_collapsed() {
    publish_broken("missing.png");
    let html = r#"<html><body style="margin:0"><p><a href="license"><img src="missing.png"></a></p></body></html>"#;
    let (w, h) = layout_img(html, None);
    clear_broken();
    assert!(
        w <= 0.5 && h <= 0.5,
        "broken img without alt must stay 0-sized, got {w}x{h}"
    );
}

/// 作者指定宽高时仍走替换尺寸，不用 alt 盒覆盖。
#[test]
fn broken_img_with_explicit_size_keeps_replaced_box() {
    publish_broken("missing.png");
    let html = r#"<html><body style="margin:0">
<img src="missing.png" alt="x" width="40" height="20">
</body></html>"#;
    let (w, h) = layout_img(html, None);
    clear_broken();
    assert!((w - 40.0).abs() < 0.6, "explicit width must win, got {w}");
    assert!((h - 20.0).abs() < 0.6, "explicit height must win, got {h}");
}

/// 已解码固有尺寸优先于裂图 alt 盒。
#[test]
fn decoded_img_keeps_intrinsic_size_even_if_hash_published() {
    publish_broken("ok.png");
    let html = r#"<html><body style="margin:0"><img src="ok.png" alt="x"></body></html>"#;
    let (w, h) = layout_img(html, Some((50.0, 40.0)));
    clear_broken();
    assert!((w - 50.0).abs() < 0.6, "decoded width must win, got {w}");
    assert!((h - 40.0).abs() < 0.6, "decoded height must win, got {h}");
}
