//! rk503c5 钉测：竖排 rtl 文本测量 NaN 收口（css-writing-modes-3 §7.1 + R5503
//! 镜像 INFINITY 域）。修复前：float 块 vertical-lr + direction:rtl + 任意非空
//! 文本高 NaN（无约束测量 pass container_width=INFINITY，镜像 y'=c−y−h 产 inf
//! 片段 → 盒高 inf−inf=NaN，root 高 inf）——grid item 双臂 1000000（NaN→钳制）
//! 同源。修复＝镜像源钳 c=depth_end（非有限容器深度，纯列内反转 extent 保真）。
//! 残余高度错读（10 应 30）为 ltr/rtl 共享独立子缺陷，Chromium 发散 reftest
//! 中性，此处仅守有限性与 ltr 臂同形。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;

fn find(root: &LayoutBox, id: zero_dom::NodeId) -> Option<LayoutBox> {
    let mut stack = vec![root.clone()];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(id) {
            return Some(b);
        }
        stack.extend(b.children.iter().cloned());
    }
    None
}

fn float_box(wm_dir: &str, text: &str) -> (f32, f32, f32, f32) {
    let html = format!(
        r#"<html><body style="margin:0"><div id="f" style="font: 10px/1 Ahem; float: left; {wm_dir}">{text}</div></body></html>"#
    );
    let doc = zero_dom::parse_html(&html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let f = doc
        .get_element_by_id("f")
        .and_then(|id| find(&result.root, id))
        .expect("float 盒应存在");
    (result.root.height, f.x, f.width, f.height)
}

/// 修复前本测失败：float 高 NaN、root 高 inf（非有限）。
#[test]
fn rk503c5_vlr_rtl_text_finite_height() {
    let (root_h, _x, w, h) = float_box("writing-mode: vertical-lr; direction: rtl;", "XXX");
    assert!(
        w.is_finite() && h.is_finite() && root_h.is_finite(),
        "竖排 rtl 文本 float 盒与 root 高应有限，实测 root={root_h} box={w}×{h}（修复前 NaN/inf 形）"
    );
    // 与 ltr 臂同形（共享约定）：同文本同列数，宽 10（单列 line-height）。
    let (_lh, _lx, lw, lh) = float_box("writing-mode: vertical-lr;", "XXX");
    assert!(
        (w - lw).abs() < 0.5 && (h - lh).abs() < 0.5,
        "竖排 rtl 应与 ltr 臂同形（镜像 extent 保真）：rtl {w}×{h} vs ltr {lw}×{lh}"
    );
}

/// 长文本（多词）同守：修复前 vlr+rtl 高 NaN。
#[test]
fn rk503c5_vlr_rtl_long_text_finite_height() {
    let (root_h, _x, w, h) = float_box("writing-mode: vertical-lr; direction: rtl;", "XXX XX X XX XXX");
    assert!(
        w.is_finite() && h.is_finite() && root_h.is_finite(),
        "竖排 rtl 长文本 float 盒与 root 高应有限，实测 root={root_h} box={w}×{h}"
    );
}
