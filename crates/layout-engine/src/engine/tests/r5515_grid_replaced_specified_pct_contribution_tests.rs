//! R5515（css-sizing-3 §5.2 replaced intrinsic sizes + css-grid-1 §12.4 auto 轨道
//! growth limit）：grid item replaced 元素的指定百分比尺寸解析——
//! `width:100% img`（解码固有 500×500，无 attr，同
//! grid-minimum-size-grid-items-021 驱动形）在 200px auto 轨道贡献
//! min(200, 500) = 200。
//!
//! 缺陷机制（两臂互为承重）：apply 层 item_is_replaced 从未置位 → taffy grid
//! 的 compressible-replaced 通道（automatic minimum 的 size suggestion 钳）与
//! replaced 指定 % 贡献钳（track_sizing clamp_replaced_specified_percentage，
//! min/max content contribution = min(resolved %, intrinsic)）对 img 均不生效
//! → % 视为 indefinite → 固有 500 赢（wpt.fyi 021 页 36 键 got 500px）。
//! 修复：tree.rs apply_replaced_element_sizing 置 item_is_replaced（img）＋
//! track_sizing.rs clamp_replaced_specified_percentage。
//!
//! 钉测经 `compute_with_img_sizes` 注入解码固有表复现真实管线驱动形
//!（页 img 无 width/height attr，固有尺寸来自解码 pixmap）；attr 双值形态
//! 走 attr 直写臂，不进本缺陷域。
//!
//! 对照臂：50×50 + width:100% → min(200, 50) = 50（intrinsic 赢，grid-5 原先
//! passing 形）；definite 指定尺寸（width:200px）→ 200×200（grid-13 原先
//! passing 形）。修复均不得翻转。
//! https://drafts.csswg.org/css-grid-1/#min-size-auto

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use std::collections::HashMap;
use std::sync::Arc;
use zero_dom::{NodeId, NodeKind};
use zero_style_system::StyleSystem;

/// 在布局树中找指定 tag 的第一个 LayoutBox，返回其 (height, width)。
fn find_first(doc: &zero_dom::Document, root: &LayoutBox, tag: &str) -> Option<(f32, f32)> {
    let mut stack: Vec<&LayoutBox> = vec![root];
    while let Some(b) = stack.pop() {
        let is_target = b
            .node_id
            .and_then(|id| doc.get(id))
            .map(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name() == tag))
            .unwrap_or(false);
        if is_target {
            return Some((b.height, b.width));
        }
        stack.extend(&b.children);
    }
    None
}

/// 在 DOM 树中找指定 tag 的第一个元素 NodeId（first_child/next_sibling 遍历）。
fn find_node_id(doc: &zero_dom::Document, tag: &str) -> Option<NodeId> {
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        if matches!(doc.get(id).map(|n| &n.kind), Some(NodeKind::Element(e)) if e.local_name() == tag) {
            return Some(id);
        }
        let mut child = doc.first_child(id);
        while let Some(c) = child {
            stack.push(c);
            child = doc.next_sibling(c);
        }
    }
    None
}

/// 布局并注入 img 解码固有尺寸表（无 attr 替换元素的真实管线驱动形）。
fn layout(html: &str, img_intrinsic: (f32, f32)) -> (zero_dom::Document, LayoutBox) {
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let mut img_sizes = HashMap::new();
    if let Some(id) = find_node_id(&doc, "img") {
        img_sizes.insert(id, img_intrinsic);
    }
    let result = engine.compute_with_img_sizes(&doc, &styles, img_sizes, HashMap::new());
    (doc, Arc::try_unwrap(result.root).unwrap_or_else(|arc| (*arc).clone()))
}

/// R5515 主驱：img（grid item，解码固有 500×500，CSS width:100%）在 200px auto
/// 轨道 → 应 min(200, 500) = 200（css-sizing-3 §5.2：replaced box min/max-content
/// size = min(specified, intrinsic)，% 对 definite 容器内宽解析；intrinsic 不 max 钳）。
#[test]
fn r5515_grid_replaced_pct_width_contribution_clamped() {
    let html = r#"<div style="display: inline-grid; grid-template-columns: auto; grid-template-rows: auto; width: 200px;">
    <img style="width: 100%">
  </div>
</div>"#;
    let (doc, root) = layout(html, (500.0, 500.0));
    let (h, w) = find_first(&doc, &root, "img").expect("img not found");
    // 修复前：h=500 w=500（% indefinite → intrinsic aspect transfer）。
    assert_eq!(
        (h, w),
        (200.0, 200.0),
        "width:100% 500x500 img in 200px auto track should be min(200,500)=200; got h={h} w={w}"
    );
}

/// R5515 对照臂：50×50 img + width:100% → min(200, 50) = 50（intrinsic 赢），
/// 修复不得翻转（grid-5 原先 passing 形；justify-content:start 防 auto 轨
/// stretch 到容器 200——页 grid-5 同款 class）。
#[test]
fn r5515_small_intrinsic_replaced_wins_over_specified_pct() {
    let html = r#"<div style="display: inline-grid; grid-template-columns: auto; grid-template-rows: auto; width: 200px; justify-content: start;">
    <img style="width: 100%">
  </div>
</div>"#;
    let (doc, root) = layout(html, (50.0, 50.0));
    let (h, w) = find_first(&doc, &root, "img").expect("img not found");
    // 修复前后均应 50px（intrinsic 50 wins over resolved 200）。
    assert_eq!(
        (h, w),
        (50.0, 50.0),
        "50x50 img + width:100% should stay min(200,50)=50; got h={h} w={w}"
    );
}

/// R5515 对照臂 2：definite specified size（width:200px + 固有 500×500，容器不定宽
/// 同页 grid-13 无 width class）路径已正确——修复不得翻转。
#[test]
fn r5515_definite_specified_size_unchanged() {
    let html = r#"<div style="display: inline-grid; grid-template-columns: auto; grid-template-rows: auto;">
    <img style="width: 200px">
  </div>
</div>"#;
    let (doc, root) = layout(html, (500.0, 500.0));
    let (h, w) = find_first(&doc, &root, "img").expect("img not found");
    // 修复前后均应 200px（definite width path already correct）。
    assert_eq!(
        (h, w),
        (200.0, 200.0),
        "width:200px 500x500 img should stay 200x200 (definite path); got h={h} w={w}"
    );
}
