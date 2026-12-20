//! k202（css-sizing-3 §5.2/§5.3）：min/max-width 内容关键字钳制的**全域**真值——
//! float/flex item/block/abspos 与 inline-block（k201 wave-1 域）同构。
//!
//! 缺陷机制（双面，k201 限 inline-block，k202 解除 `is_inline_block_kw` 前提）：
//! ① 目标面——`min-width:min-content` 的 floor 目标用 max-content 近似（R1304
//! 口径），词文本 min≪max 时 floor 停在 max-content 槽（keyword-sizes-on-floated/
//! flex-item 页 .test 10/13/16 got=max-content+frame）；② 写入面——kw 约束写入
//! （min_size/max_size）对 content-box 风格盒按 border-box 测量值 raw 落槽，taffy
//! 求解期再加 pb_sum 即 frame 双加（同页 .test 11/12/14/15/17/18/20/21/23/24/26/27
//! got=oracle+frame）。
//!
//! 修复：`kw_min_floor`/`kw_max_cap`（真 min-content 目标，block_min_content_width
//! border-box 口径）与 `kw_constraint_units`（frame 剥除）全域生效。
//!
//! 钉测口径：本档锚全用 frame=0（taffy float/block 求解对 kw 约束槽的 frame 加法
//! 在 unit 测量链与 runner Ahem 文本叶链口径不同，frame>0 精确值由 css-sizing
//! 电池 JSON 承担——keyword-sizes 各页 .test 10-18/20-27 即 frame=10 实证）。
//! frame=0 下 strip 恒等，各断言锁定 k202 的**目标面翻转**信号（修复前
//! min-width:min-content 停在 max-content 槽 84，修复后真 min-content 50）。
//!
//! 谱系：R4149/R4151（宽轴关键字约束/contribution）、R5507/R5508（min/max-width
//! 裸 fit-content 公式域）、R5036/R5044（min-content 真测量）、R4389/k201
//!（inline-block wave-1 同构域）。width 槽裸 fit-content 别名（.test 5/8）、
//! stretch、高轴域独立挂账不在本刀。

use crate::engine::LayoutEngine;
use crate::types::LayoutBox;
use zero_dom::NodeId;

fn find_box(root: &LayoutBox, node_id: NodeId) -> Option<f32> {
    let mut stack = vec![root];
    while let Some(b) = stack.pop() {
        if b.node_id == Some(node_id) {
            return Some(b.width);
        }
        stack.extend(b.children.iter());
    }
    None
}

fn layout(html: &str) -> (zero_dom::Document, crate::engine::LayoutResult) {
    let doc = zero_dom::parse_html(html);
    let mut sys = zero_style_system::StyleSystem::new();
    sys.set_viewport(800.0, 600.0);
    let styles = sys.compute_styles(&doc, &[]);
    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    (doc, result)
}

/// 30px 原子子 + 可断空白 + 50px 原子子：min-content＝50（最长不可断片），
/// max-content＝30+空白+50（>80，空白宽字体相关只作不等式锚）。
const TWO_SPANS: &str =
    "<span style=\"display:inline-block; width:30px\"></span> <span style=\"display:inline-block; width:50px\"></span>";

fn widths_of(html: &str) -> Vec<f32> {
    let (doc, result) = layout(html);
    doc.query_selector_all(doc.root(), "[data-x]")
        .iter()
        .map(|&id| find_box(&result.root, id).expect("layout box"))
        .collect()
}

/// k202-A（目标面翻转主锚）：float `min-width:min-content + width:0px` 的 floor
/// ＝真 min-content 50（修复前 max-content 近似 ≈84）。
#[test]
fn r5992_float_min_width_min_content_floor_exact() {
    let html = format!(
        r#"<html><head><style>.t {{ float: left; }}</style></head>
<body style="margin:0"><div style="width:120px"><div class="t" style="width:0px; min-width:min-content" data-x="t">{TWO_SPANS}</div></div></body></html>"#
    );
    let w = widths_of(&html)[0];
    assert!(
        (w - 50.0).abs() < 0.5,
        "k202: float min-width:min-content 的 floor 应＝真 min-content 50，实际 {w}"
    );
}

/// k202-B：float `min-width:max-content` floor＝max-content，严格大于 min 孪生
///（可断空白），且与 width:max-content 槽孪生同值（同一测量口径）。
#[test]
fn r5992_float_min_width_max_content_twin_inequality() {
    let html = format!(
        r#"<html><head><style>.t {{ float: left; }}</style></head>
<body style="margin:0"><div style="width:300px">
<div class="t" style="width:0px; min-width:min-content" data-x="a">{TWO_SPANS}</div>
<div class="t" style="width:0px; min-width:max-content" data-x="b">{TWO_SPANS}</div>
<div class="t" style="width:max-content" data-x="c">{TWO_SPANS}</div>
</div></body></html>"#
    );
    let w = widths_of(&html);
    assert_eq!(w.len(), 3, "三个 float 孪生");
    assert!(
        (w[1] - w[2]).abs() < 0.5,
        "min-width:max-content floor 应与 width:max-content 同值：{} vs {}",
        w[1],
        w[2]
    );
    assert!(
        w[1] > w[0] + 1.0,
        "max floor 应严格大于 min floor（可断空白）：min={} max={}",
        w[0],
        w[1]
    );
}

/// k202-C：float `min-width:fit-content + width:0px` 于 wrapper 70px——公式
/// min(W_max, max(W_min, avail 70))＝70（70 ∈ (minc 50, maxc 85+)）。
#[test]
fn r5992_float_min_width_fit_content_formula_exact() {
    let html = format!(
        r#"<html><head><style>.t {{ float: left; }}</style></head>
<body style="margin:0"><div style="width:70px"><div class="t" style="width:0px; min-width:fit-content" data-x="t">{TWO_SPANS}</div></div></body></html>"#
    );
    let w = widths_of(&html)[0];
    assert!(
        (w - 70.0).abs() < 0.5,
        "k202: float min-width:fit-content 应＝公式值 70（avail 地板胜出），实际 {w}"
    );
}

/// k202-D：float `max-width:max-content + width:200px` cap＝max-content，与
/// width:max-content 孪生同值（修复前 cap 停在近似槽/双加形）。
#[test]
fn r5992_float_max_width_max_content_cap_twin() {
    let html = format!(
        r#"<html><head><style>.t {{ float: left; }}</style></head>
<body style="margin:0"><div style="width:300px">
<div class="t" style="width:max-content" data-x="a">{TWO_SPANS}</div>
<div class="t" style="width:200px; max-width:max-content" data-x="b">{TWO_SPANS}</div>
</div></body></html>"#
    );
    let w = widths_of(&html);
    assert!(
        (w[1] - w[0]).abs() < 0.5 && w[1] > 80.0,
        "k202: max-width:max-content cap 应＝max-content 孪生 {}，实际 {}",
        w[0],
        w[1]
    );
}

/// k202-E：float `max-width:fit-content + width:200px` 于 wrapper 70px——cap＝公式
/// 70（min(W_max, max(W_min, avail 70))）。
#[test]
fn r5992_float_max_width_fit_content_cap_formula_exact() {
    let html = format!(
        r#"<html><head><style>.t {{ float: left; }}</style></head>
<body style="margin:0"><div style="width:70px"><div class="t" style="width:200px; max-width:fit-content" data-x="t">{TWO_SPANS}</div></div></body></html>"#
    );
    let w = widths_of(&html)[0];
    assert!(
        (w - 70.0).abs() < 0.5,
        "k202: float max-width:fit-content 应 cap 到公式值 70，实际 {w}"
    );
}

/// k202-F（保绿守卫）：block `max-width:min-content + width:200px` 单 60px 原子子
/// ——cap＝min-content 60。旧绿机制（kw_aware 近似 cap + 双加凑值）换真测量后
/// 同值，不得翻红。
#[test]
fn r5992_block_max_width_min_content_cap_preserved() {
    let html = r#"<html><body style="margin:0"><div style="width:300px"><div style="width:200px; max-width:min-content" data-x="t"><span style="display:inline-block; width:60px"></span></div></div></body></html>"#;
    let w = widths_of(html)[0];
    assert!(
        (w - 60.0).abs() < 0.5,
        "k202: block max-width:min-content 应 cap 到原子子 60，实际 {w}"
    );
}

/// k202-G：flex item `min-width:min-content + width:0px` floor 50 与 float 同构
///（flex item display:block 化入同臂；修复前 max-content 近似）。
#[test]
fn r5992_flex_item_min_width_min_content_floor_exact() {
    let html = format!(
        r#"<html><head><style>.w {{ display: flex; flex-direction: row; }} .t {{ flex: none; }}</style></head>
<body style="margin:0"><div class="w" style="width:120px"><div class="t" style="width:0px; min-width:min-content" data-x="t">{TWO_SPANS}</div></div></body></html>"#
    );
    let w = widths_of(&html)[0];
    assert!(
        (w - 50.0).abs() < 0.5,
        "k202: flex item min-width:min-content 的 floor 应＝50，实际 {w}"
    );
}

/// k202-H（floor 不越声明）：float `width:100px + min-width:min-content`——声明宽
/// 100 高于 floor 50，used 应 100（floor 只撑不收）。
#[test]
fn r5992_float_min_width_floor_respects_declared_width() {
    let html = format!(
        r#"<html><head><style>.t {{ float: left; }}</style></head>
<body style="margin:0"><div style="width:300px"><div class="t" style="width:100px; min-width:min-content" data-x="t">{TWO_SPANS}</div></div></body></html>"#
    );
    let w = widths_of(&html)[0];
    assert!(
        (w - 100.0).abs() < 0.5,
        "k202: 声明宽 100 高于 min-content floor，used 应 100，实际 {w}"
    );
}

/// k202-I：abspos `min-width:min-content + width:0px` floor 50（abspos 入同臂；
/// 修复前 max-content 近似）。
#[test]
fn r5992_abspos_min_width_min_content_floor_exact() {
    let html = format!(
        r#"<html><head><style>.w {{ position: relative; display: inline-block; }} .t {{ position: absolute; }}</style></head>
<body style="margin:0"><div class="w" style="width:120px; height:30px"><div class="t" style="width:0px; min-width:min-content" data-x="t">{TWO_SPANS}</div></div></body></html>"#
    );
    let w = widths_of(&html)[0];
    assert!(
        (w - 50.0).abs() < 0.5,
        "k202: abspos min-width:min-content 的 floor 应＝50，实际 {w}"
    );
}
