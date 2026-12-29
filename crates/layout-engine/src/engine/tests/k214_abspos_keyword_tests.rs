//! k214 钉测：abspos 块轴 content 关键字文本权威臂（`fix_abspos_height_content_keyword`
//! k214 臂）。合成 measure 闭包（无字体基础设施依赖），逐钉验证：
//! ① height 关键字 = 测值权威覆写（R3910 垃圾自项 lift 形态修复）；
//! ② min_height 关键字 = max(preferred, 测值) floor（converter length(0) 失效修复）；
//! ③ max_height 关键字 = min(preferred, 测值) cap（R2057 垃圾帽损覆写修复）；
//! ④ 含 in-flow 子盒域门跳过（measure 闭包不得被调用，legacy subtree 臂语义保持）；
//! ⑤ measure 契约（known/available 宽槽 = definite content 宽，R4557 主臂同口径）。

use std::cell::Cell;
use std::collections::HashMap;

use zero_css_parser::values::LengthValue;
use zero_dom::{Document, NodeId};
use zero_style_system::ComputedStyle;

use crate::engine::abspos_sizing::fix_abspos_height_content_keyword;
use crate::types::LayoutBox;

/// 构造 abspos 盒（inset 形态：padding 2、border 3 → pb=10、content_top=5）+
/// positioned 父。box 预置 R2057/R3910 损伤后形态（height/content_height 由调用方定）。
fn make_abspos_kw_box(
    height: LengthValue,
    min_h: LengthValue,
    max_h: LengthValue,
    box_h: f32,
    box_content_h: f32,
) -> (LayoutBox, HashMap<NodeId, ComputedStyle>) {
    let mut doc = Document::new();
    let root = doc.root();
    let parent = doc.create_element("div");
    let item = doc.create_element("div");
    let _ = doc.append_child(root, parent);
    let _ = doc.append_child(parent, item);
    let mut styles = HashMap::new();
    styles.insert(parent, ComputedStyle::default());
    let mut si = ComputedStyle::default();
    si.height = height;
    si.min_height = min_h;
    si.max_height = max_h;
    styles.insert(item, si);
    let item_box = LayoutBox {
        node_id: Some(item),
        is_absolute: true,
        width: 90.0,
        content_width: 80.0,
        height: box_h,
        content_height: box_content_h,
        padding_top: 2.0,
        padding_bottom: 2.0,
        padding_left: 2.0,
        padding_right: 2.0,
        border_top: 3.0,
        border_bottom: 3.0,
        border_left: 3.0,
        border_right: 3.0,
        ..Default::default()
    };
    let parent_box = LayoutBox {
        node_id: Some(parent),
        height: 100.0,
        width: 100.0,
        children: vec![item_box],
        ..Default::default()
    };
    (parent_box, styles)
}

/// ① height:max-content text-only 盒：R3910 旧臂自项垃圾 lift 形态（h=20/content=10）
/// 被测值 40 权威覆写 → 50/40。
#[test]
fn k214_height_kw_text_authoritative_overwrites_garbage_lift() {
    let (mut parent, styles) = make_abspos_kw_box(
        LengthValue::MaxContent,
        LengthValue::Auto,
        LengthValue::Auto,
        20.0,
        10.0,
    );
    fix_abspos_height_content_keyword(
        &mut parent,
        &styles,
        &|_, _, _| taffy::geometry::Size {
            width: 0.0,
            height: 40.0,
        },
        (800.0, 600.0),
    );
    let item = &parent.children[0];
    assert_eq!(item.height, 50.0, "height = measured 40 + pb 10");
    assert_eq!(item.content_height, 40.0, "content_height = measured");
}

/// ② min-height:min-content + height:0px：floor = max(0, 40) = 40 → 50/40
///（converter length(0) 使 floor 恒 0 的失效形态修复）。
#[test]
fn k214_min_floor_reraises_from_zero_preferred() {
    let (mut parent, styles) = make_abspos_kw_box(
        LengthValue::Px(0.0),
        LengthValue::MinContent,
        LengthValue::Auto,
        10.0,
        0.0,
    );
    fix_abspos_height_content_keyword(
        &mut parent,
        &styles,
        &|_, _, _| taffy::geometry::Size {
            width: 0.0,
            height: 40.0,
        },
        (800.0, 600.0),
    );
    let item = &parent.children[0];
    assert_eq!(item.height, 50.0, "floor raised 0-preferred box to measured 40");
    assert_eq!(item.content_height, 40.0);
}

/// ③ max-height:min-content + height:500px：cap = min(500, 40) = 40 → 50/40
///（R2057 直子测量恒 0 错帽 510→10 的损伤形态，本臂权威覆写回 50）。
#[test]
fn k214_max_cap_repairs_r2057_garbage_damage() {
    let (mut parent, styles) = make_abspos_kw_box(
        LengthValue::Px(500.0),
        LengthValue::Auto,
        LengthValue::MinContent,
        10.0,
        0.0,
    );
    fix_abspos_height_content_keyword(
        &mut parent,
        &styles,
        &|_, _, _| taffy::geometry::Size {
            width: 0.0,
            height: 40.0,
        },
        (800.0, 600.0),
    );
    let item = &parent.children[0];
    assert_eq!(item.height, 50.0, "cap min(500, 40) = 40, damage overwritten");
    assert_eq!(item.content_height, 40.0);
}

/// ④ 含 in-flow 子盒：域门跳过（measure 闭包不得被调用——防 text-only 测值低估
/// 块级内容 P2F），legacy subtree 臂保持原语义（lift 到子底 + pb）。
#[test]
fn k214_block_children_use_content_origin() {
    let (mut parent, styles) = make_abspos_kw_box(
        LengthValue::MaxContent,
        LengthValue::Auto,
        LengthValue::Auto,
        20.0,
        10.0,
    );
    // in-flow 块级子（y=0，高 200）：domain guard 必须让 k214 臂让位。
    let inner = LayoutBox {
        y: 0.0,
        height: 200.0,
        ..Default::default()
    };
    parent.children[0].children = vec![inner];
    let closure_fired = Cell::new(false);
    fix_abspos_height_content_keyword(
        &mut parent,
        &styles,
        &|_, _, _| {
            closure_fired.set(true);
            taffy::geometry::Size {
                width: 0.0,
                height: 40.0,
            }
        },
        (800.0, 600.0),
    );
    assert!(
        !closure_fired.get(),
        "measure closure must not be consulted for boxes with in-flow children"
    );
    // The child's y is relative to the parent's content box. The measured
    // content is 200px, with the parent's 10px frame added once.
    assert_eq!(parent.children[0].content_height, 200.0);
    assert_eq!(parent.children[0].height, 210.0);
}

/// ⑤ measure 契约：known.width 与 available.width 槽 = definite content 宽（80），
/// height 槽 None / MaxContent（R4557 主臂同口径）。
#[test]
fn k214_measure_contract_definite_content_width() {
    let (mut parent, styles) = make_abspos_kw_box(
        LengthValue::MaxContent,
        LengthValue::Auto,
        LengthValue::Auto,
        20.0,
        10.0,
    );
    let seen_known_w = Cell::new(f32::NAN);
    let seen_avail_w = Cell::new(f32::NAN);
    fix_abspos_height_content_keyword(
        &mut parent,
        &styles,
        &|_: NodeId,
          known: taffy::geometry::Size<Option<f32>>,
          available: taffy::geometry::Size<taffy::style::AvailableSpace>| {
            seen_known_w.set(known.width.unwrap_or(f32::NAN));
            seen_avail_w.set(match available.width {
                taffy::style::AvailableSpace::Definite(w) => w,
                _ => f32::NAN,
            });
            taffy::geometry::Size {
                width: 0.0,
                height: 40.0,
            }
        },
        (800.0, 600.0),
    );
    assert_eq!(seen_known_w.get(), 80.0, "known.width = laid-out content width");
    assert_eq!(seen_avail_w.get(), 80.0, "available.width = Definite(content width)");
}
