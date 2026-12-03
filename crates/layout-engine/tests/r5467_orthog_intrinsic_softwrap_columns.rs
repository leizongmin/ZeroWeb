//! R5467 缺陷 2‴ 钉：定深（CSS height definite Px）竖排块盒的 intrinsic 物理宽列数
//! = 定深竖排 IFC 软换折列（词边界断行，`<br>` 硬断行自然并入）——inline-block
//! shrink-to-fit 容器跟随多列宽，不再塌单列行高致子终局溢出裁切。
//!
//! 病理（探针＋chrome headless oracle 2026-12-04）：`<div style=inline-block><p
//! style=writing-mode:vertical-rl;height:40px>` 长文本，chrome p/容器均 w=80
//!（4 列 × 行高 20）；ZW 旧 1+硬断行列模型容器 w=20，而子终局（步 12.0 同深度
//! IFC）已折 4 列 w=80 → 60px 溢出裁切。定深硬断行域（4×`<br>` height:40）旧模型
//! 已对（80）＝回归守卫；不定深（Auto）单列域由 2′ 钉覆盖（r5467_orthog_intrinsic_
//! shrink_to_fit.rs）。
//!
//! 修复臂：`vertical_block_extent_intrinsic_width`（intrinsic_sizing.rs）定深子域——
//! 列数 = `InlineFormattingContext::new(height).with_vertical(true)` 折列 lines.len()
//!（度量源 = intrinsic 子系统既有 estimate 兜底口径，与 R4437 真面域跨源列数差
//! 挂账）。kill-switch `ZW_ORTHO_INTRINSIC_VERTICAL=0`（2′ 同开关，病理域锚定见
//! r5467_orthog_intrinsic_softwrap_columns_kill_switch.rs）。

use zero_layout_engine::types::LayoutBox;
use zero_layout_engine::{LayoutEngine, LayoutResult};

fn compute(html: &str) -> LayoutResult {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    engine.compute(&doc, &styles)
}

/// 按 DOM id 找盒（深度优先）。
fn find_by_id<'a>(b: &'a LayoutBox, id: &str, doc: &zero_dom::Document) -> Option<&'a LayoutBox> {
    if b.node_id
        .is_some_and(|nid| doc.get_attribute(nid, "id").as_deref() == Some(id))
    {
        return Some(b);
    }
    for c in &b.children {
        if let Some(f) = find_by_id(c, id, doc) {
            return Some(f);
        }
    }
    None
}

#[test]
fn definite_depth_soft_wrap_columns_follow_final_layout() {
    // chrome oracle 同构同值：长文本（词长均超/近 40px 深度）折 4 列，容器跟随 80。
    // 修复前病理：容器 20（1+硬断行模型），子终局 80 → 60px 裁切。
    let r = compute(
        r#"<html><body style="margin:0"><div id="ib" style="display:inline-block"><p id="p" style="writing-mode:vertical-rl;height:40px;margin:0;font-size:16px;line-height:1.25">Hello World Example Text</p></div></body></html>"#,
    );
    let doc =
        zero_dom::parse_html(r#"<html><body><div id="ib"><p id="p">Hello World Example Text</p></div></body></html>"#);
    let ib = find_by_id(&r.root, "ib", &doc).expect("inline-block 容器在树");
    assert!(
        (ib.width - 80.0).abs() < 0.5,
        "定深软换容器 intrinsic 宽应跟随折列数（4 列 × 行高 20 = 80，chrome oracle 同值），实得 {}",
        ib.width
    );
    let p = find_by_id(&r.root, "p", &doc).expect("竖排 p 在树");
    assert!(
        (p.width - 80.0).abs() < 0.5,
        "竖排 p 终局物理宽应保持 4 列 80（步 12.0 同源），实得 {}",
        p.width
    );
}

#[test]
fn definite_depth_hard_breaks_stay_column_sum() {
    // 回归守卫：定深 + 硬断行域旧模型已对（chrome oracle 80）——定深 IFC 臂接线后
    // 硬断行列数不外溢（硬断行每断新列，深度不足不再软换）。
    let r = compute(
        r#"<html><body style="margin:0"><div id="ib2" style="display:inline-block"><p id="p2" style="writing-mode:vertical-rl;height:40px;margin:0;font-size:16px;line-height:1.25">a<br>b<br>c<br>d</p></div></body></html>"#,
    );
    let doc = zero_dom::parse_html(r#"<html><body><div id="ib2"><p id="p2">a<br>b<br>c<br>d</p></div></body></html>"#);
    let ib = find_by_id(&r.root, "ib2", &doc).expect("inline-block 容器在树");
    assert!(
        (ib.width - 80.0).abs() < 0.5,
        "定深硬断行容器宽应保持 4 列 80（chrome oracle 同值），实得 {}",
        ib.width
    );
}
