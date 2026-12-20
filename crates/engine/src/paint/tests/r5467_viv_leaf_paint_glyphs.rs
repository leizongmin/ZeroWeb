//! R5467 缺陷 2¹⁹ paint 行为钉：viv 叶 paint IFC 断列深度不约束（单列纵溢）。
//!
//! 修复前探针签名（/tmp/zw-p219/probe-before.log，2026-12-05）：m7（definite
//! height 叶，stored 重放深度 20）与 m2（auto 叶塌 0 后深度 0 重跑）均逐字断列
//! 18 列横排——x 逐字形 -20 步进、y 恒 12.80；chrome oracle 单列纵溢（x 恒、
//! y 步进 16）。修复 = mixed walk 标记集（`viv_leaf_ifc_unconstrained_node_ids`）
//! → `paint_text` ifc_width 三门（is_vertical_wm ∧ decoration-free ∧ 命中集）
//! 切 INFINITY。本钉锁 paint 字形面：单列 + 纵向推进 + 溢出盒底；m8 单列保持、
//! m9 htb 叶 rot=0 不受扰。

use crate::pipeline::{RenderPipeline, RenderResult};

fn render_viv(inner: &str) -> RenderResult {
    let html = format!(
        r#"<html><body style="margin:0"><div id="p" style="writing-mode:vertical-rl;margin:0;font-size:16px;line-height:1.25">{inner}</div></body></html>"#
    );
    RenderPipeline::new(800.0, 600.0).render_html(&html, "")
}

fn glyphs_of(r: &RenderResult) -> &[zero_render_foundation::primitive::GlyphPrimitive] {
    &r.primitives().glyphs
}

/// 单列签名：全字形 x 恒（容差 0.5）、y 严格递增（纵排推进）。
fn assert_single_column(r: &RenderResult, label: &str) {
    let gs = glyphs_of(r);
    assert!(!gs.is_empty(), "{label} 应有字形");
    let x0 = gs[0].x;
    assert!(
        gs.iter().all(|g| (g.x - x0).abs() < 0.5),
        "{label} 应单列（x 恒 {}），实得 x 集：{:?}",
        x0,
        gs.iter().map(|g| g.x).collect::<Vec<_>>()
    );
    for w in gs.windows(2) {
        assert!(
            w[1].y > w[0].y,
            "{label} y 应严格递增（纵排推进），实得 {:.2}→{:.2}",
            w[0].y,
            w[1].y
        );
    }
}

#[test]
fn viv_leaf_definite_height_paints_single_overflow_column() {
    // m7（域 C）：盒面 20×20（2¹⁸ 域 C heal），字形单列纵溢盒底（chrome 恒等）。
    let r = render_viv(r#"<div id="d" style="height:20px;background:#eee">两行内容测试文本更长一些用于溢出观察</div>"#);
    assert_single_column(&r, "m7");
    let gs = glyphs_of(&r);
    assert_eq!(gs.len(), 18, "m7 应 18 字形全量绘制");
    // 溢出盒底：盒高 20，末字形 y 远超（单列内容深 ~285）。
    let y_max = gs.iter().map(|g| g.y).fold(f32::MIN, f32::max);
    assert!(y_max > 200.0, "m7 单列应纵溢盒底（末字形 y > 200），实得 {}", y_max);
    // 竖排旋转保持。
    assert!(gs.iter().all(|g| g.rotation != 0.0), "m7 字形应保持竖排旋转");
}

#[test]
fn viv_leaf_auto_collapse_paints_single_overflow_column() {
    // m2（域 A）：盒面塌 0（chrome quirk 同形），字形单列纵溢——修复前深度 0
    // 重跑逐字断列 18 列横排。
    let r = render_viv(r#"<div id="d" style="background:#eee">两行内容测试文本更长一些用于溢出观察</div>"#);
    assert_single_column(&r, "m2");
    let gs = glyphs_of(&r);
    assert_eq!(gs.len(), 18, "m2 应 18 字形全量绘制");
}

#[test]
fn viv_leaf_span_domain_single_column_preserved() {
    // m8（域 B）：修复前已单列（重跑臂内容深度恰合），标记后 INFINITY 恒等。
    let r = render_viv(r#"<div id="d" style="background:#eee"><span id="s">span包裹文本</span></div>"#);
    assert_single_column(&r, "m8");
    assert_eq!(glyphs_of(&r).len(), 8, "m8 应 8 字形");
}

#[test]
fn reverse_domain_htb_leaf_paint_untouched() {
    // m9（htb 自身 wm 叶）：不在标记集，横排 rot=0 行为不变。
    let r = render_viv(
        r#"<div id="d" style="writing-mode:horizontal-tb;background:#eee">两行内容测试文本更长一些用于溢出观察</div>"#,
    );
    let gs = glyphs_of(&r);
    assert!(!gs.is_empty(), "m9 应有字形");
    assert!(gs.iter().all(|g| g.rotation == 0.0), "m9 字形应横排 rot=0");
    // 横排推进：x 递增（非纵排 y 推进）。
    assert!(gs.windows(2).all(|w| w[1].x > w[0].x), "m9 横排 x 应递增");
}
