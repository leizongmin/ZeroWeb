//! clearfix：嵌套浮动之后的空 cleared 兄弟须把父级 auto 高度撑到浮动底边。
//!
//! Disqus lounge `.nav` 用 `::after { display:table; clear:both }` 包住
//! `float:left` / `float:right` 的 tab。浮动在非 BFC 的 `ul` 内，nav 没有直接
//! float 子。clearance 能把空 `::after` 放到浮动底，但父级 auto 高度仍停在
//! 清浮动前的 taffy 高度。
//!
//! CSS 2.1 §9.5.2 clearance、§10.6.3 auto 高度。
//! https://www.w3.org/TR/CSS22/visuren.html#flow-control
//! https://www.w3.org/TR/CSS22/visudet.html#normal-block

use super::*;
use zero_css_parser::values::{ClearValue, DisplayValue, FloatValue, LengthValue};
use zero_style_system::ComputedStyle;
use zero_style_system::property::types::BorderStyleValue;

fn block() -> ComputedStyle {
    let mut s = ComputedStyle::default();
    s.display = DisplayValue::Block;
    s
}

/// nav > [ul > [float 48, float 39], empty clear] + 2px 底边框。
/// 期望：clear 落在 48，nav border-box 高 50。
#[test]
fn clearfix_after_nested_floats_grows_parent_to_float_bottom() {
    let (mut doc, body) = make_doc_with_body();
    let nav = doc.create_element("nav");
    doc.append_child(body, nav).unwrap();
    let ul = doc.create_element("ul");
    doc.append_child(nav, ul).unwrap();
    let left = doc.create_element("li");
    doc.append_child(ul, left).unwrap();
    let right = doc.create_element("li");
    doc.append_child(ul, right).unwrap();
    let clear = doc.create_element("div");
    doc.append_child(nav, clear).unwrap();

    let mut styles = HashMap::new();

    let mut nav_style = block();
    nav_style.width = LengthValue::Px(752.0);
    nav_style.border_bottom_width = LengthValue::Px(2.0);
    nav_style.border_bottom_style = BorderStyleValue::Solid;
    styles.insert(nav, nav_style);

    let ul_style = block();
    styles.insert(ul, ul_style);

    let mut left_style = block();
    left_style.float = FloatValue::Left;
    left_style.width = LengthValue::Px(100.0);
    left_style.height = LengthValue::Px(48.0);
    styles.insert(left, left_style);

    let mut right_style = block();
    right_style.float = FloatValue::Right;
    right_style.width = LengthValue::Px(40.0);
    right_style.height = LengthValue::Px(39.0);
    styles.insert(right, right_style);

    let mut clear_style = block();
    clear_style.clear = ClearValue::Both;
    styles.insert(clear, clear_style);

    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);

    let nav_box = find_child_by_node_id(&result.root, nav).expect("nav");
    let clear_box = find_child_by_node_id(&result.root, clear).expect("clear");
    assert!(
        (clear_box.y - 48.0).abs() < 1.0,
        "empty clear 应落在较高浮动底边 48，实际 y={}",
        clear_box.y
    );
    assert!(
        (nav_box.height - 50.0).abs() < 1.0,
        "clearfix 父级应包含浮动底边和 2px 底边框，高应为 50，实际 {}",
        nav_box.height
    );
}

/// `display:table` 的空 clear 与 block 同属块级，父级高度同样要跟上。
#[test]
fn clearfix_table_after_nested_floats_grows_parent_to_float_bottom() {
    let (mut doc, body) = make_doc_with_body();
    let nav = doc.create_element("nav");
    doc.append_child(body, nav).unwrap();
    let ul = doc.create_element("ul");
    doc.append_child(nav, ul).unwrap();
    let left = doc.create_element("li");
    doc.append_child(ul, left).unwrap();
    let right = doc.create_element("li");
    doc.append_child(ul, right).unwrap();
    let clear = doc.create_element("div");
    doc.append_child(nav, clear).unwrap();

    let mut styles = HashMap::new();
    let mut nav_style = block();
    nav_style.width = LengthValue::Px(752.0);
    nav_style.border_bottom_width = LengthValue::Px(2.0);
    nav_style.border_bottom_style = BorderStyleValue::Solid;
    styles.insert(nav, nav_style);
    styles.insert(ul, block());

    let mut left_style = block();
    left_style.float = FloatValue::Left;
    left_style.width = LengthValue::Px(100.0);
    left_style.height = LengthValue::Px(48.0);
    styles.insert(left, left_style);

    let mut right_style = block();
    right_style.float = FloatValue::Right;
    right_style.width = LengthValue::Px(40.0);
    right_style.height = LengthValue::Px(39.0);
    styles.insert(right, right_style);

    let mut clear_style = block();
    clear_style.display = DisplayValue::Table;
    clear_style.clear = ClearValue::Both;
    styles.insert(clear, clear_style);

    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let nav_box = find_child_by_node_id(&result.root, nav).expect("nav");
    let clear_box = find_child_by_node_id(&result.root, clear).expect("clear");
    assert!(
        (clear_box.y - 48.0).abs() < 1.0,
        "display:table 空 clear 应落在浮动底边 48，实际 y={}",
        clear_box.y
    );
    assert!(
        (nav_box.height - 50.0).abs() < 1.0,
        "display:table clearfix 父级高应为 50，实际 {}",
        nav_box.height
    );
}

/// header 包住 clearfix nav，后面跟 section。
/// nav 长高后 header 和 section 都要跟上，否则表单仍停在旧 y。
#[test]
fn clearfix_growth_propagates_to_header_and_following_sibling() {
    let (mut doc, body) = make_doc_with_body();
    let header = doc.create_element("header");
    doc.append_child(body, header).unwrap();
    let nav = doc.create_element("nav");
    doc.append_child(header, nav).unwrap();
    let ul = doc.create_element("ul");
    doc.append_child(nav, ul).unwrap();
    let left = doc.create_element("li");
    doc.append_child(ul, left).unwrap();
    let right = doc.create_element("li");
    doc.append_child(ul, right).unwrap();
    let clear = doc.create_element("div");
    doc.append_child(nav, clear).unwrap();
    let section = doc.create_element("section");
    doc.append_child(body, section).unwrap();

    let mut styles = HashMap::new();
    styles.insert(header, block());
    let mut nav_style = block();
    nav_style.width = LengthValue::Px(752.0);
    nav_style.border_bottom_width = LengthValue::Px(2.0);
    nav_style.border_bottom_style = BorderStyleValue::Solid;
    nav_style.margin_bottom = LengthValue::Px(24.0);
    styles.insert(nav, nav_style);
    styles.insert(ul, block());

    let mut left_style = block();
    left_style.float = FloatValue::Left;
    left_style.width = LengthValue::Px(100.0);
    left_style.height = LengthValue::Px(48.0);
    styles.insert(left, left_style);

    let mut right_style = block();
    right_style.float = FloatValue::Right;
    right_style.width = LengthValue::Px(40.0);
    right_style.height = LengthValue::Px(39.0);
    styles.insert(right, right_style);

    let mut clear_style = block();
    clear_style.display = DisplayValue::Table;
    clear_style.clear = ClearValue::Both;
    styles.insert(clear, clear_style);

    let mut section_style = block();
    section_style.height = LengthValue::Px(20.0);
    styles.insert(section, section_style);

    let mut engine = LayoutEngine::new(800.0, 600.0);
    let result = engine.compute(&doc, &styles);
    let header_box = find_child_by_node_id(&result.root, header).expect("header");
    let nav_box = find_child_by_node_id(&result.root, nav).expect("nav");
    let section_box = find_child_by_node_id(&result.root, section).expect("section");
    assert!(
        (nav_box.height - 50.0).abs() < 1.0,
        "nav 高应为 50，实际 {}",
        nav_box.height
    );
    assert!(
        (header_box.height - 50.0).abs() < 1.0,
        "header 应跟着 nav 长到 50，实际 {}",
        header_box.height
    );
    assert!(
        (section_box.y - 74.0).abs() < 1.0,
        "section 应落在 nav 底 50 + margin 24，实际 y={}",
        section_box.y
    );
}
