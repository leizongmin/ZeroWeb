//! k203（css-sizing-3 §5.2）：width 槽裸 `fit-content` 的 fit-content 公式真值——
//! R5508（min/max-width 槽，k184）同构全域化到 width 主槽。
//!
//! 缺陷机制：共享 `parse_length` 把裸 fit-content 映射 MaxContent（R1018 别名），
//! apply 主 width 臂此前未走 map_bare_fit_content_avail——别名丢 fit 公式的
//! ① available-space cap（min(W_max, max(W_min, avail)) 的 avail 臂）与
//! ② W_min 地板。keyword-sizes 各页 width:fit-content 行 got=纯 max-content+frame
//! （floated/flex-item/inline-block .test 5/8 实证：max-content 140/220 溢出
//! wrapper，应 cap 80/地板 100）。
//!
//! 修复：① apply 主 width 臂映射 FitContent(100%)（vertical 书写下 width 是块轴
//! 别名保持不动）；② sizing walk fit_width_arg 100% 臂解除 inline-block 限定
//! ＋parent_stf gate（shrink-to-fit 父 avail 不定 → 退化 W_max，R5507 同源）。
//!
//! 钉测口径：frame=0 字体无关锚（定宽原子子＋可断空白），与 r5992 同款；
//! frame>0 精确值由 runner 域电池承担。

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

/// 30px 原子子 + 可断空白 + 50px 原子子：min-content＝50，max-content>80。
const TWO_SPANS: &str =
    "<span style=\"display:inline-block; width:30px\"></span> <span style=\"display:inline-block; width:50px\"></span>";

fn widths_of(html: &str) -> Vec<f32> {
    let (doc, result) = layout(html);
    doc.query_selector_all(doc.root(), "[data-x]")
        .iter()
        .map(|&id| find_box(&result.root, id).expect("layout box"))
        .collect()
}

/// k203-A（cap 主锚）：float `width:fit-content` 于 wrapper 70px——公式
/// min(W_max, max(W_min 50, avail 70))＝70（MaxContent 别名溢出到 >80）。
#[test]
fn r5993_float_width_fit_content_cap_exact() {
    let html = format!(
        r#"<html><head><style>.t {{ float: left; }}</style></head>
<body style="margin:0"><div style="width:70px"><div class="t" style="width:fit-content" data-x="t">{TWO_SPANS}</div></div></body></html>"#
    );
    let w = widths_of(&html)[0];
    assert!(
        (w - 70.0).abs() < 0.5,
        "k203: float width:fit-content 应 cap 到 avail 70，实际 {w}"
    );
}

/// k203-B（W_min 地板）：float `width:fit-content` 于 wrapper 40px＋单 60px 原子子
///（min＝max＝60）——公式 min(60, max(60, 40))＝60 溢出 wrapper（别名旧径同值 60，
/// 地板臂恒等守卫）。
#[test]
fn r5993_float_width_fit_content_min_floor_exact() {
    let html = r#"<html><head><style>.t { float: left; }</style></head>
<body style="margin:0"><div style="width:40px"><div class="t" style="width:fit-content" data-x="t"><span style="display:inline-block; width:60px"></span></div></div></body></html>"#;
    let w = widths_of(html)[0];
    assert!(
        (w - 60.0).abs() < 0.5,
        "k203: width:fit-content 应地板到 W_min 60（溢出 wrapper 40），实际 {w}"
    );
}

/// k203-C（同值域保绿守卫）：avail 充足（wrapper 300 > W_max）——fit＝W_max，
/// 与 width:max-content 孪生同值（别名时代语义，cap 不咬构造性恒等）。
#[test]
fn r5993_float_width_fit_content_same_value_when_avail_abundant() {
    let html = format!(
        r#"<html><head><style>.t {{ float: left; }}</style></head>
<body style="margin:0"><div style="width:300px">
<div class="t" style="width:fit-content" data-x="a">{TWO_SPANS}</div>
<div class="t" style="width:max-content" data-x="b">{TWO_SPANS}</div>
</div></body></html>"#
    );
    let w = widths_of(&html);
    assert_eq!(w.len(), 2, "两个 float 孪生");
    assert!(
        (w[0] - w[1]).abs() < 0.5,
        "avail 充足时 fit-content 应与 max-content 同值：{} vs {}",
        w[0],
        w[1]
    );
}

/// k203-D（stf 父 gate 保绿守卫）：auto float 父（shrink-to-fit＝content-based）下
/// 子 width:fit-content——avail 不定退化 W_max，与 max-content 孪生同值
///（R5507 chromium chained 定谳同源；不得取父首趟塌缩宽自引用）。
#[test]
fn r5993_float_width_fit_content_stf_parent_degenerates_max() {
    let html = format!(
        r#"<html><head><style>.w {{ float: left; }} .t {{ float: left; }}</style></head>
<body style="margin:0"><div class="w" data-x="w">
<div class="t" style="width:fit-content" data-x="a">{TWO_SPANS}</div>
<div class="t" style="width:max-content" data-x="b">{TWO_SPANS}</div>
</div></body></html>"#
    );
    let w = widths_of(&html);
    assert_eq!(w.len(), 3, "float 父＋两个子");
    assert!(
        (w[1] - w[2]).abs() < 0.5,
        "stf 父下 fit-content 应退化 W_max 与 max-content 同值：{} vs {}",
        w[1],
        w[2]
    );
    assert!(w[1] > 80.0, "退化值应＝W_max（>80），实际 {}", w[1]);
}

/// k203-E：inline-block `width:fit-content` 于 wrapper 70px——cap 70（IB 域
/// k201 时代即入公式臂（fit_width_arg 100% 旧限定域），恒等守卫）。
#[test]
fn r5993_ib_width_fit_content_cap_exact() {
    let html = format!(
        r#"<html><body style="margin:0"><div style="width:70px"><div style="display:inline-block; width:fit-content" data-x="t">{TWO_SPANS}</div></div></body></html>"#
    );
    let w = widths_of(&html)[0];
    assert!(
        (w - 70.0).abs() < 0.5,
        "k203: inline-block width:fit-content 应＝70，实际 {w}"
    );
}

/// k203-F：flex item `width:fit-content` 于 wrapper 70px——cap 70（flex item
/// display:block 化入同臂；别名旧径溢出 >80）。
#[test]
fn r5993_flex_item_width_fit_content_cap_exact() {
    let html = format!(
        r#"<html><head><style>.w {{ display: flex; flex-direction: row; }} .t {{ flex: none; }}</style></head>
<body style="margin:0"><div class="w" style="width:70px"><div class="t" style="width:fit-content" data-x="t">{TWO_SPANS}</div></div></body></html>"#
    );
    let w = widths_of(&html)[0];
    assert!(
        (w - 70.0).abs() < 0.5,
        "k203: flex item width:fit-content 应 cap 到 70，实际 {w}"
    );
}

/// k203-G：block 域 `width:fit-content` 于 wrapper 70px——cap 70（is_block 域
/// 同构；block 非 float 无 shrink-to-fit，别名旧径 converter 塌 0/walk 提升无 cap）。
#[test]
fn r5993_block_width_fit_content_cap_exact() {
    let html = format!(
        r#"<html><body style="margin:0"><div style="width:70px"><div style="width:fit-content" data-x="t">{TWO_SPANS}</div></div></body></html>"#
    );
    let w = widths_of(&html)[0];
    assert!(
        (w - 70.0).abs() < 0.5,
        "k203: block width:fit-content 应 cap 到 70，实际 {w}"
    );
}
