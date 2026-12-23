//! morning.work 文章页脚：flex 3:1 下替换元素 `max-width:100%` 须缩进栏宽。
//!
//! 右栏二维码固有 258，`.qrcode { padding:5% }`，`#footer { display:flex }`，
//! `#footer-left { flex:3 }`，`#footer-right { flex:1 }`，容器宽 752。
//! Chrome 栏宽 564/188，图约 169。无 max-width 时右栏仍被图撑开。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use std::sync::Arc;
use zero_dom::NodeKind;
use zero_style_system::StyleSystem;

fn find_id<'a>(doc: &zero_dom::Document, root: &'a LayoutBox, id: &str) -> Option<&'a LayoutBox> {
    let mut stack: Vec<&LayoutBox> = vec![root];
    while let Some(b) = stack.pop() {
        let hit = b
            .node_id
            .and_then(|nid| doc.get(nid))
            .map(|n| {
                matches!(
                    &n.kind,
                    NodeKind::Element(e) if e.get_attribute("id").as_deref() == Some(id)
                )
            })
            .unwrap_or(false);
        if hit {
            return Some(b);
        }
        stack.extend(&b.children);
    }
    None
}

fn find_tag<'a>(doc: &zero_dom::Document, root: &'a LayoutBox, tag: &str) -> Option<&'a LayoutBox> {
    let mut stack: Vec<&LayoutBox> = vec![root];
    while let Some(b) = stack.pop() {
        let hit = b
            .node_id
            .and_then(|nid| doc.get(nid))
            .map(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name() == tag))
            .unwrap_or(false);
        if hit {
            return Some(b);
        }
        stack.extend(&b.children);
    }
    None
}

fn layout_html(html: &str) -> (zero_dom::Document, LayoutBox) {
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    (doc, Arc::try_unwrap(result.root).unwrap_or_else(|arc| (*arc).clone()))
}

fn layout_img(html: &str, size: (f32, f32)) -> (zero_dom::Document, LayoutBox) {
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut sizes = std::collections::HashMap::new();
    for img_id in doc.get_elements_by_tag_name("img") {
        sizes.insert(img_id, size);
    }
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute_with_img_sizes(&doc, &styles, sizes, std::collections::HashMap::new());
    (doc, Arc::try_unwrap(result.root).unwrap_or_else(|arc| (*arc).clone()))
}

const FOOTER_CANVAS: &str = r#"<!DOCTYPE html>
<html><body style="margin:0">
<div id="footer" style="display:flex;width:752px">
  <div id="left" style="flex:3">left column text</div>
  <div id="right" style="flex:1">
    <div id="qr" style="padding:5%">
      <canvas id="img" width="258" height="258" style="max-width:100%"></canvas>
    </div>
  </div>
</div>
</body></html>"#;

const FOOTER_IMG: &str = r#"<!DOCTYPE html>
<html><body style="margin:0">
<div id="footer" style="display:flex;width:752px">
  <div id="left" style="flex:3">left column text</div>
  <div id="right" style="flex:1">
    <div id="qr" style="padding:5%">
      <img id="img" src="qr.jpg" style="max-width:100%">
    </div>
  </div>
</div>
</body></html>"#;

const FOOTER_IMG_NO_MAX: &str = r#"<!DOCTYPE html>
<html><body style="margin:0">
<div id="footer" style="display:flex;width:752px">
  <div id="left" style="flex:3">left column text</div>
  <div id="right" style="flex:1">
    <div id="qr" style="padding:5%">
      <img id="img" src="qr.jpg">
    </div>
  </div>
</div>
</body></html>"#;

const BLOCK_MAX: &str = r#"<!DOCTYPE html>
<html><body style="margin:0">
<div id="right" style="width:188px">
  <div id="qr" style="padding:5%">
    <img id="img" src="qr.jpg" style="max-width:100%">
  </div>
</div>
</body></html>"#;

const BLOCK_NO_PAD: &str = r#"<!DOCTYPE html>
<html><body style="margin:0">
<div id="right" style="width:188px">
  <img id="img" src="qr.jpg" style="max-width:100%">
</div>
</body></html>"#;

const FLEX_IMG_ITEM: &str = r#"<!DOCTYPE html>
<html><body style="margin:0">
<div id="footer" style="display:flex;width:200px">
  <img id="img" src="qr.jpg" style="max-width:100%">
</div>
</body></html>"#;

const FOOTER_IMG_CAPTION: &str = r#"<!DOCTYPE html>
<html><body style="margin:0">
<div id="footer" style="display:flex;width:752px">
  <div id="left" style="flex:3;height:auto">
    <div id="about" style="height:80px">about</div>
  </div>
  <div id="right" style="flex:1">
    <div id="qr" style="padding:5%">
      <img id="img" src="qr.jpg" style="max-width:100%">
      <div id="cap" style="height:40px">caption</div>
    </div>
  </div>
</div>
</body></html>"#;

const PARA_INLINE: &str = r#"<!DOCTYPE html>
<html><body style="margin:0">
<p id="p" style="width:220px;font-size:16px;line-height:24px;margin:0">
这是一段会折成多行的正文，里面有<strong id="s">加粗</strong>，高度必须按行盒而不是按 strong 盒来算。再补一些字确保超过两行。
</p>
</body></html>"#;

fn assert_footer_columns(left: f32, right: f32, img_w: f32, img_h: f32) {
    assert!((left - 564.0).abs() < 2.0, "left={left}");
    assert!((right - 188.0).abs() < 2.0, "right={right}");
    // 188 宽栏、padding 5% → 内容宽约 169.2。
    assert!((img_w - 169.2).abs() < 3.0, "img_w={img_w}");
    assert!((img_h - img_w).abs() < 2.0, "img {img_w}x{img_h}");
}

#[test]
fn footer_flex_canvas_max_width_shrinks_into_column() {
    let (doc, root) = layout_html(FOOTER_CANVAS);
    let left = find_id(&doc, &root, "left").unwrap();
    let right = find_id(&doc, &root, "right").unwrap();
    let img = find_id(&doc, &root, "img").unwrap();
    assert_footer_columns(left.width, right.width, img.width, img.height);
}

#[test]
fn footer_flex_img_max_width_shrinks_into_column() {
    let (doc, root) = layout_img(FOOTER_IMG, (258.0, 258.0));
    let left = find_id(&doc, &root, "left").unwrap();
    let right = find_id(&doc, &root, "right").unwrap();
    let img = find_tag(&doc, &root, "img").unwrap();
    assert_footer_columns(left.width, right.width, img.width, img.height);
}

#[test]
fn footer_flex_img_without_max_width_keeps_intrinsic() {
    let (doc, root) = layout_img(FOOTER_IMG_NO_MAX, (258.0, 258.0));
    let left = find_id(&doc, &root, "left").unwrap();
    let right = find_id(&doc, &root, "right").unwrap();
    let img = find_tag(&doc, &root, "img").unwrap();
    assert!((img.width - 258.0).abs() < 1.0, "img_w={}", img.width);
    assert!((img.height - 258.0).abs() < 1.0, "img_h={}", img.height);
    assert!(right.width > 250.0, "right={}", right.width);
    assert!(
        left.width + right.width - 752.0 < 2.0,
        "left={} right={}",
        left.width,
        right.width
    );
}

#[test]
fn definite_block_img_max_width_transfers_height() {
    let (doc, root) = layout_img(BLOCK_MAX, (258.0, 258.0));
    let img = find_tag(&doc, &root, "img").unwrap();
    assert!((img.width - 169.2).abs() < 3.0, "img_w={}", img.width);
    assert!((img.height - img.width).abs() < 2.0, "img {}x{}", img.width, img.height);
}

#[test]
fn definite_block_img_max_width_no_pad_transfers_height() {
    let (doc, root) = layout_img(BLOCK_NO_PAD, (258.0, 258.0));
    let img = find_tag(&doc, &root, "img").unwrap();
    assert!((img.width - 188.0).abs() < 2.0, "img_w={}", img.width);
    assert!((img.height - 188.0).abs() < 2.0, "img_h={}", img.height);
}

#[test]
fn flex_item_img_max_width_shrinks_to_container() {
    let (doc, root) = layout_img(FLEX_IMG_ITEM, (258.0, 258.0));
    let img = find_tag(&doc, &root, "img").unwrap();
    assert!((img.width - 200.0).abs() < 2.0, "img_w={}", img.width);
    assert!((img.height - 200.0).abs() < 2.0, "img_h={}", img.height);
}

#[test]
fn footer_flex_caption_follows_clamped_image() {
    let (doc, root) = layout_img(FOOTER_IMG_CAPTION, (258.0, 258.0));
    let img = find_id(&doc, &root, "img").unwrap();
    let cap = find_id(&doc, &root, "cap").unwrap();
    let qr = find_id(&doc, &root, "qr").unwrap();
    let footer = find_id(&doc, &root, "footer").unwrap();
    assert!((img.width - 169.2).abs() < 3.0, "img_w={}", img.width);
    assert!((img.height - img.width).abs() < 2.0, "img {}x{}", img.width, img.height);
    // 说明文字紧贴钳后图底，不能停在固有高 258 之后。
    let gap = cap.y - (img.y + img.height);
    assert!(
        gap.abs() < 2.0,
        "caption gap={gap} cap.y={} img_bottom={}",
        cap.y,
        img.y + img.height
    );
    assert!(qr.height < 250.0, "qrcode still tall: {}", qr.height);
    // 左栏 80，右栏钳后约 9+169+40+9≈227，页脚取右栏。
    assert!(footer.height < 250.0, "footer h={}", footer.height);
    assert!(footer.height > 200.0, "footer h={}", footer.height);
}

#[test]
fn paragraph_with_inline_strong_keeps_line_height() {
    let (doc, root) = layout_html(PARA_INLINE);
    let p = find_id(&doc, &root, "p").unwrap();
    assert!(p.height > 40.0, "paragraph collapsed to {}", p.height);
}
