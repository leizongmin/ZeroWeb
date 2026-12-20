//! k275（css-values-5 §4.2 `<position>` flow-relative 逻辑缘关键字）：
//! object-position 逻辑缘 x-start/x-end/y-start/y-end 按 writing-mode/direction
//! 物理映射钉。
//!
//! 语料锚：position-computed.tentative.html test_writing_modes 8 组真值表——
//! 刀前恒 htb/ltr 映射（FIXME(write-modes)），rtl/vertical 组 18 子测方向反。
//! x 轴：htb 按 direction、vertical 按块流（rl→right / lr→left）；y 轴：
//! htb 恒 top/bottom、vertical-rl 系按 direction（rtl→bottom）、vertical-lr
//! 原生同 v-rl、sideways-lr 按 direction 反转。
//! <https://drafts.csswg.org/css-values-5/#position>

use super::super::*;
use crate::BackgroundPositionComputedValue as Pos;
use zero_css_parser::Parser as CssParser;

/// 单元素 object-position computed 视图。
fn objpos_with_sheet(sheet: &str) -> BackgroundPositionComputedValue {
    let html = r#"<html><head></head><body><div id="t"></div></body></html>"#;
    let doc = zero_dom::parse_html(html);
    let mut sys = StyleSystem::new();
    let styles = sys.compute_styles(&doc, &[CssParser::parse_stylesheet(sheet)]);
    let el = doc.query_selector(doc.root(), "#t").expect("#t");
    styles.get(&el).expect("#t style").object_position.clone()
}

/// 逻辑值在指定写向下的物化（writing-mode/direction 经宿主样式注入；
/// sideways 经 writing-mode:sideways-lr parse 期规范化 R1785）。
fn logical_in_mode(value: &str, wm: &str, dir: &str, _sideways: bool) -> BackgroundPositionComputedValue {
    objpos_with_sheet(&format!(
        "#t {{ writing-mode:{wm}; direction:{dir}; object-position:{value}; }}"
    ))
}

/// k275 8 组真值表 × 4 逻辑缘（x 轴 htb 按 dir / vertical 按块流；y 轴真值表）。
#[test]
fn k275_logical_edges_follow_writing_mode_direction_matrix() {
    // (wm, dir, sideways, x-start, y-start) —— 页 8 组真值表。
    let cases: &[(&str, &str, bool, Pos, Pos)] = &[
        ("horizontal-tb", "ltr", false, Pos::Left, Pos::Top),
        ("horizontal-tb", "rtl", false, Pos::Right, Pos::Top),
        ("vertical-rl", "rtl", false, Pos::Right, Pos::Bottom),
        ("vertical-rl", "ltr", false, Pos::Right, Pos::Top),
        ("vertical-lr", "rtl", false, Pos::Left, Pos::Bottom),
        ("vertical-lr", "ltr", false, Pos::Left, Pos::Top),
        ("sideways-lr", "ltr", true, Pos::Left, Pos::Bottom),
        ("sideways-lr", "rtl", true, Pos::Left, Pos::Top),
    ];
    for (wm, dir, sideways, x_start, y_start) in cases {
        let x = logical_in_mode("x-start", wm, dir, *sideways);
        assert_eq!(&x, x_start, "x-start @ {wm}/{dir} sideways={sideways}");
        let y = logical_in_mode("y-start", wm, dir, *sideways);
        assert_eq!(&y, y_start, "y-start @ {wm}/{dir} sideways={sideways}");
        // end 缘恒与 start 缘同轴反转。
        let x_end = logical_in_mode("x-end", wm, dir, *sideways);
        let x_end_expect = if *x_start == Pos::Left { Pos::Right } else { Pos::Left };
        assert_eq!(x_end, x_end_expect, "x-end @ {wm}/{dir}");
        let y_end = logical_in_mode("y-end", wm, dir, *sideways);
        let y_end_expect = if *y_start == Pos::Top { Pos::Bottom } else { Pos::Top };
        assert_eq!(y_end, y_end_expect, "y-end @ {wm}/{dir}");
    }
}

/// sideways-rl parse 期规范化 vertical-rl（R1785）：x/y 映射与 vertical-rl 全一致。
#[test]
fn k275_sideways_rl_normalized_matches_vertical_rl() {
    for dir in ["ltr", "rtl"] {
        let v = logical_in_mode("x-start", "sideways-rl", dir, false);
        assert_eq!(
            v,
            logical_in_mode("x-start", "vertical-rl", dir, false),
            "sideways-rl ≡ vertical-rl x-start @ {dir}"
        );
        let y = logical_in_mode("y-start", "sideways-rl", dir, false);
        assert_eq!(
            y,
            logical_in_mode("y-start", "vertical-rl", dir, false),
            "sideways-rl ≡ vertical-rl y-start @ {dir}"
        );
    }
}

/// htb/ltr 默认零漂移：逻辑缘物化与刀前恒定映射一致（背景/掩码面 bg 文法
/// 拒逻辑词不受扰；object-position 既有绿组保持）。
#[test]
fn k275_htb_ltr_zero_drift_matches_legacy_fixed_mapping() {
    assert_eq!(logical_in_mode("x-start", "horizontal-tb", "ltr", false), Pos::Left);
    assert_eq!(logical_in_mode("x-end", "horizontal-tb", "ltr", false), Pos::Right);
    assert_eq!(logical_in_mode("y-start", "horizontal-tb", "ltr", false), Pos::Top);
    assert_eq!(logical_in_mode("y-end", "horizontal-tb", "ltr", false), Pos::Bottom);
}

/// 两值形：`x-start 10px`（水平缘＋垂直偏移）rtl 下水平分量物化为 Right
/// （页锚 expected "100% 10px" 形）；htb/ltr 下保持 Left 零漂移（页 37 行
/// "0% 10px"）。
#[test]
fn k275_edge_offset_logical_side_follows_direction() {
    let rtl = logical_in_mode("x-start 10px", "horizontal-tb", "rtl", false);
    match rtl {
        Pos::TwoValue(h, off) => {
            assert_eq!(*h, Pos::Right, "rtl 下 x-start 两值形水平分量落 Right");
            assert_eq!(*off, Pos::Length(10.0), "偏移 10px 原样保持");
        }
        other => panic!("期望 TwoValue 形，got {other:?}"),
    }
    let ltr = logical_in_mode("x-start 10px", "horizontal-tb", "ltr", false);
    match ltr {
        Pos::TwoValue(h, _) => {
            assert_eq!(*h, Pos::Left, "ltr 零漂移 Left");
        }
        other => panic!("期望 TwoValue 形，got {other:?}"),
    }
    // 真缘偏移对形：`x-start 10% y-end 20px`（双缘对全有全无；strict 面 3 值禁）。
    let pair = logical_in_mode("x-start 10% y-end 20px", "horizontal-tb", "rtl", false);
    let Pos::TwoValue(h, v) = pair else {
        panic!("期望 TwoValue 形，got {pair:?}")
    };
    let (Pos::EdgeOffset(side_h, _), Pos::EdgeOffset(side_v, _)) = (&*h, &*v) else {
        panic!("期望双 EdgeOffset 形，got {h:?} / {v:?}")
    };
    assert_eq!(*side_h, zero_css_parser::values::BackgroundEdge::Right);
    assert_eq!(*side_v, zero_css_parser::values::BackgroundEdge::Bottom);
}
