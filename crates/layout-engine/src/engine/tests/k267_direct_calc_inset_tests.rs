//! k267 钉测：直挂 abspos（parent 即 CB）含 % calc inset 定位重解析
//! （`reposition_abspos_direct_cb_calc_insets` k267 臂）。
//!
//! converter LPA Calc 臂只保 % 项（taffy LengthPercentageAuto 无混合表示），直挂域
//! taffy 直解丢 px 偏移（`left: calc(50% - 25px)` 渲染为纯 50%）；本 pass 以 CB
//! padding-box 基全式求值补齐（R5465/R3858 谱系同款求值器，CSS2 §10.3.7/§10.6.4
//! 定位方程镜像 nested-CB pass 臂）。钉：① px±% 四形定位（50px CB 基）
//! ② CB padding 项扣减（child.x content 偏移系）③ 右/下缘锚（left/top auto）
//! ④ 域门零漂移（px/裸 % inset、非 absolute、static 中间层不触）。
//! <https://drafts.csswg.org/css-values-4/#calc-notation>

use std::collections::HashMap;

use zero_css_parser::values::{LengthValue, parse_calc};
use zero_dom::{Document, NodeId};
use zero_style_system::ComputedStyle;

use crate::engine::abspos::reposition_abspos_direct_cb_calc_insets;
use crate::types::LayoutBox;

/// calc() 字面 → LengthValue::Calc（钉测便捷包装；parse_calc 失败 panic 显式暴露）。
fn calc(expr: &str) -> LengthValue {
    LengthValue::Calc(Box::new(parse_calc(expr).expect("钉测 calc 字面须可解析")))
}

/// 直挂形态合成树：positioned 父（CB，content 50×50）+ absolute 子（10×10，
/// taffy 直解预置态由调用方定 child.x/y）。返回 (root_box, styles, child node id)。
fn direct_cb_tree(child_left: LengthValue, seeded_x: f32) -> (LayoutBox, HashMap<NodeId, ComputedStyle>) {
    let mut doc = Document::new();
    let root = doc.root();
    let parent = doc.create_element("div");
    let item = doc.create_element("div");
    let _ = doc.append_child(root, parent);
    let _ = doc.append_child(parent, item);
    let mut styles = HashMap::new();
    let mut sp = ComputedStyle::default();
    sp.position = zero_style_system::property::types::PositionValue::Relative;
    sp.font_size = LengthValue::Px(16.0);
    styles.insert(parent, sp);
    let mut si = ComputedStyle::default();
    si.position = zero_style_system::property::types::PositionValue::Absolute;
    si.left = child_left;
    si.top = LengthValue::Px(0.0);
    si.font_size = LengthValue::Px(16.0);
    styles.insert(item, si);
    let item_box = LayoutBox {
        node_id: Some(item),
        is_absolute: true,
        x: seeded_x,
        width: 10.0,
        height: 10.0,
        ..Default::default()
    };
    let parent_box = LayoutBox {
        node_id: Some(parent),
        is_abspos_cb: true,
        x: 100.0,
        y: 50.0,
        width: 50.0,
        height: 50.0,
        children: vec![item_box],
        ..Default::default()
    };
    (parent_box, styles)
}

#[test]
/// `left: calc(50% - 25px)`（50px CB 基）→ used 0px；taffy 直解纯 % 预置 25 被重写。
fn k267_pct_minus_px_left() {
    let (mut root, styles) = direct_cb_tree(calc("calc(50% - 25px)"), 25.0);
    reposition_abspos_direct_cb_calc_insets(&mut root, &styles, 800.0, 600.0);
    assert!((root.children[0].x - 0.0).abs() < 0.01, "got {}", root.children[0].x);
}

#[test]
/// `left: calc(100% - 10px)` → used 40px（corpus calc-interpolation 终点形）。
fn k267_pct_minus_px_left_endpoint() {
    let (mut root, styles) = direct_cb_tree(calc("calc(100% - 10px)"), 50.0);
    reposition_abspos_direct_cb_calc_insets(&mut root, &styles, 800.0, 600.0);
    assert!((root.children[0].x - 40.0).abs() < 0.01, "got {}", root.children[0].x);
}

#[test]
/// px 先序形 `calc(25px + 25%)` → 25 + 12.5 = 37.5（corpus 插值中点 px+% 双项形）。
fn k267_px_plus_pct_left() {
    let (mut root, styles) = direct_cb_tree(calc("calc(25px + 25%)"), 12.5);
    reposition_abspos_direct_cb_calc_insets(&mut root, &styles, 800.0, 600.0);
    assert!((root.children[0].x - 37.5).abs() < 0.01, "got {}", root.children[0].x);
}

#[test]
/// 负 used（corpus at(-0.25) 外插形）：`calc(37.5% - 28.75px)` → −10（left 允许负）。
fn k267_negative_used_left() {
    let (mut root, styles) = direct_cb_tree(calc("calc(37.5% - 28.75px)"), 18.75);
    reposition_abspos_direct_cb_calc_insets(&mut root, &styles, 800.0, 600.0);
    assert!(
        (root.children[0].x - (-10.0)).abs() < 0.01,
        "got {}",
        root.children[0].x
    );
}

#[test]
/// CB padding 项扣减：padding-left:20（cb=70 padding-box）→ child.x = 10 − 20 = −10
/// （content 偏移系；border-box 落 CB padding 缘 +10，gCS used echo 10px）。
fn k267_cb_padding_offset() {
    let (mut root, styles) = direct_cb_tree(calc("calc(50% - 25px)"), 35.0);
    root.padding_left = 20.0;
    root.width = 70.0;
    reposition_abspos_direct_cb_calc_insets(&mut root, &styles, 800.0, 600.0);
    assert!(
        (root.children[0].x - (-10.0)).abs() < 0.01,
        "got {}",
        root.children[0].x
    );
}

#[test]
/// 右缘锚：left auto + `right: calc(50% - 25px)`（50px CB、子宽 10）→ child.x = 40。
fn k267_right_anchor() {
    let (mut root, mut styles) = direct_cb_tree(LengthValue::Auto, 0.0);
    root.children[0].width = 10.0;
    if let Some(s) = styles.get_mut(&root.children[0].node_id.unwrap()) {
        s.right = calc("calc(50% - 25px)");
    }
    reposition_abspos_direct_cb_calc_insets(&mut root, &styles, 800.0, 600.0);
    assert!((root.children[0].x - 40.0).abs() < 0.01, "got {}", root.children[0].x);
}

#[test]
/// 下缘锚：top auto + `bottom: calc(50% - 25px)`（50px CB、子高 10）→ child.y = 40。
fn k267_bottom_anchor() {
    let (mut root, mut styles) = direct_cb_tree(LengthValue::Auto, 0.0);
    root.children[0].height = 10.0;
    if let Some(s) = styles.get_mut(&root.children[0].node_id.unwrap()) {
        s.top = LengthValue::Auto;
        s.bottom = calc("calc(50% - 25px)");
    }
    reposition_abspos_direct_cb_calc_insets(&mut root, &styles, 800.0, 600.0);
    assert!((root.children[0].y - 40.0).abs() < 0.01, "got {}", root.children[0].y);
}

#[test]
/// 域门零漂移：裸 % / px / auto inset taffy 直解已正确——预置 x 不动。
fn k267_gate_bare_pct_px_auto_untouched() {
    for (inset, seeded) in [(LengthValue::Percentage(50.0), 25.0), (LengthValue::Px(13.0), 13.0)] {
        let (mut root, styles) = direct_cb_tree(inset, seeded);
        reposition_abspos_direct_cb_calc_insets(&mut root, &styles, 800.0, 600.0);
        assert!(
            (root.children[0].x - seeded).abs() < 0.01,
            "inset {:?} must stay untouched, got {}",
            styles.get(&root.children[0].node_id.unwrap()).unwrap().left,
            root.children[0].x
        );
    }
}

#[test]
/// 域门：非 absolute 子（in-flow，即使持 calc-% inset）不触。
fn k267_gate_in_flow_child_untouched() {
    let (mut root, mut styles) = direct_cb_tree(calc("calc(50% - 25px)"), 25.0);
    if let Some(s) = styles.get_mut(&root.children[0].node_id.unwrap()) {
        s.position = zero_style_system::property::types::PositionValue::Static;
    }
    root.children[0].is_absolute = false;
    reposition_abspos_direct_cb_calc_insets(&mut root, &styles, 800.0, 600.0);
    assert!((root.children[0].x - 25.0).abs() < 0.01, "got {}", root.children[0].x);
}

#[test]
/// 域门：static 中间层隔断（positioned 祖先非直父）不触——R3858 nested-CB pass 域。
fn k267_gate_static_middle_layer_untouched() {
    let mut doc = Document::new();
    let root_node = doc.root();
    let cb = doc.create_element("div");
    let middle = doc.create_element("div");
    let item = doc.create_element("div");
    let _ = doc.append_child(root_node, cb);
    let _ = doc.append_child(cb, middle);
    let _ = doc.append_child(middle, item);
    let mut styles = HashMap::new();
    let mut sc = ComputedStyle::default();
    sc.position = zero_style_system::property::types::PositionValue::Relative;
    styles.insert(cb, sc);
    let mut si = ComputedStyle::default();
    si.position = zero_style_system::property::types::PositionValue::Absolute;
    si.left = calc("calc(50% - 25px)");
    styles.insert(item, si);
    let item_box = LayoutBox {
        node_id: Some(item),
        is_absolute: true,
        x: 25.0,
        width: 10.0,
        height: 10.0,
        ..Default::default()
    };
    let middle_box = LayoutBox {
        node_id: Some(middle),
        width: 50.0,
        height: 50.0,
        children: vec![item_box],
        ..Default::default()
    };
    let cb_box = LayoutBox {
        node_id: Some(cb),
        is_abspos_cb: true,
        width: 50.0,
        height: 50.0,
        children: vec![middle_box],
        ..Default::default()
    };
    let mut root_box = cb_box;
    reposition_abspos_direct_cb_calc_insets(&mut root_box, &styles, 800.0, 600.0);
    let mid = &root_box.children[0];
    assert!((mid.children[0].x - 25.0).abs() < 0.01, "got {}", mid.children[0].x);
}
