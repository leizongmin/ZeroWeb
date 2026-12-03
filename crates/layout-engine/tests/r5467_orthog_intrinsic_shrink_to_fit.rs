//! R5467 缺陷 2′ 钉：反向正交域竖排块盒的 intrinsic 物理宽 = 块轴 extent（列数 ×
//! 行高 + frame）——inline-block shrink-to-fit 容器不再被水平文本 advance 和虚撑。
//!
//! 病理（chrome headless oracle 取证 2026-12-04）：`<div style=inline-block><p
//! style=writing-mode:vertical-rl>` 单行文本，chrome 容器 w=20（单列行高 16×1.25，
//! p 左右 margin 0）；ZW 旧路径 box_content_max_width 按水平文本测
//! "Sentence before." → 137.6（单测 estimate 域逐字和），inline-block shrink-to-fit
//! 虚撑到 137.6。表列 auto 宽（22 = p 20 + td padding 2）与 float shrink-to-fit
//! （laid-out 口径）此前已对，唯 inline-block 域走 intrinsic 测量路径实锤。
//!
//! 修复臂：`vertical_block_extent_intrinsic_width`（intrinsic_sizing.rs，接线于
//! `box_content_max_width` / `box_content_max_width_content_only` /
//! `block_intrinsic_width_ex` 三入口），列模型 max-content 列数 = 1 + `<br>` 强制
//! 断行（R1747 分段域的竖排镜像：水平取最宽段、竖排列沿块轴堆叠取和）；min-content
//! 块轴同值（css-sizing-3 §5.1）。kill-switch `ZW_ORTHO_INTRINSIC_VERTICAL=0`
//!（病理域锚定见 r5467_orthog_intrinsic_shrink_to_fit_kill_switch.rs）。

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
fn inline_block_shrink_to_fit_width_is_single_column_line_height() {
    // chrome oracle 同构：单行竖排 p（无左右 margin）→ 容器 max-content 20，
    // shrink-to-fit = min(max(min-content, available), max-content) = 20。旧版本失败
    // 证据：intrinsic 按水平文本 advance 测 137.6 → 容器 137.6。
    let r = compute(
        r#"<html><body style="font-size:16px;line-height:1.25;margin:0"><div id="ib" style="display:inline-block"><p id="p1" style="writing-mode:vertical-rl;margin:1em 0">Sentence&nbsp;before.</p></div></body></html>"#,
    );
    let doc =
        zero_dom::parse_html(r#"<html><body><div id="ib"><p id="p1">Sentence&nbsp;before.</p></div></body></html>"#);
    let ib = find_by_id(&r.root, "ib", &doc).expect("inline-block 容器在树");
    assert!(
        (ib.width - 20.0).abs() < 0.5,
        "inline-block shrink-to-fit 应为单列行高 20（chrome oracle 同值），实得 {}",
        ib.width
    );
    let p = find_by_id(&r.root, "p1", &doc).expect("竖排 p 在树");
    assert!(
        (p.width - 20.0).abs() < 0.5,
        "竖排 p 物理宽应为行高 20（步 12.0 补宽臂同域恒等），实得 {}",
        p.width
    );
}

#[test]
fn inline_block_with_forced_breaks_width_is_column_sum() {
    // 两枚 <br> → 3 列，max-content 宽 = 3 × 行高 = 60（chrome oracle 三行竖排
    // w=60 同值；R1747 分段域竖排镜像——列沿块轴堆叠取和）。
    let r = compute(
        r#"<html><body style="font-size:16px;line-height:1.25;margin:0"><div id="ib3" style="display:inline-block"><p id="p3" style="writing-mode:vertical-rl;margin:1em 0">a<br>b<br>c</p></div></body></html>"#,
    );
    let doc = zero_dom::parse_html(r#"<html><body><div id="ib3"><p id="p3">a<br>b<br>c</p></div></body></html>"#);
    let ib = find_by_id(&r.root, "ib3", &doc).expect("inline-block 容器在树");
    assert!(
        (ib.width - 60.0).abs() < 0.5,
        "两 <br> 竖排 p 容器应为 3 列行高和 60（chrome oracle 同值），实得 {}",
        ib.width
    );
    let p = find_by_id(&r.root, "p3", &doc).expect("竖排 p 在树");
    assert!(
        (p.width - 60.0).abs() < 0.5,
        "竖排 p（3 列）物理宽应为 60，实得 {}",
        p.width
    );
}

#[test]
fn float_shrink_to_fit_width_stays_line_height() {
    // 回归守卫：float 域走 laid-out 收缩口径（此前已对，chrome oracle 20）——
    // intrinsic 臂接线后恒等不外溢。
    let r = compute(
        r#"<html><body style="font-size:16px;line-height:1.25;margin:0"><div id="fl" style="float:left"><p id="p2" style="writing-mode:vertical-rl;margin:0">Hello.</p></div></body></html>"#,
    );
    let doc = zero_dom::parse_html(r#"<html><body><div id="fl"><p id="p2">Hello.</p></div></body></html>"#);
    let fl = find_by_id(&r.root, "fl", &doc).expect("float 容器在树");
    assert!(
        (fl.width - 20.0).abs() < 0.5,
        "float shrink-to-fit 应保持行高 20（chrome oracle 同值），实得 {}",
        fl.width
    );
}
