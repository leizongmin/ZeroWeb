//! k299（css-values-5 §calc-size × css-sizing-3 §5.3）：width 轴 calc-size()
//! intrinsic basis 槽布局期解析钉——box-sizing 页 9F 勘形链（capture→pass
//! 双臂分叉实证）。height 轴同构页 15P/0F 全绿为对照锚。

use super::super::*;

#[test]
fn k299_width_intrinsic_slot_capture() {
    // width 槽 intrinsic basis＋size*2 sum（box-sizing 页 case 5 形）——
    // S2b 承载槽捕获＋声明受理（style.width 保持 Auto 等布局期解析）。
    let mut style = ComputedStyle::default();
    assert!(
        crate::property::apply::apply_property_value(&mut style, "width", "calc-size(auto, size * 2)"),
        "width calc-size(auto, size * 2) 应捕获受理"
    );
    assert_eq!(
        style.calc_size_slots.as_ref().and_then(|s| s.width.as_deref()),
        Some("calc-size(auto, size * 2)"),
        "slots.width 应承载声明原文"
    );
    assert_eq!(
        style.width,
        zero_css_parser::values::LengthValue::Auto,
        "capture 臂不落 style.width（保持 Auto 等布局期）"
    );
}

#[test]
fn k299_minmax_intrinsic_slot_capture() {
    // min-width/max-width 槽 intrinsic basis＋size*2（box-sizing 页 min/max
    // 案形；max-* basis 非 auto 不触自引成环拒）。
    let mut style = ComputedStyle::default();
    assert!(
        crate::property::apply::apply_property_value(&mut style, "min-width", "calc-size(min-content, size * 2)"),
        "min-width calc-size(min-content, size * 2) 应捕获受理"
    );
    assert_eq!(
        style.calc_size_slots.as_ref().and_then(|s| s.min_width.as_deref()),
        Some("calc-size(min-content, size * 2)"),
    );
    assert!(
        crate::property::apply::apply_property_value(&mut style, "max-width", "calc-size(max-content, size * 2)"),
        "max-width calc-size(max-content, size * 2) 应捕获受理"
    );
    assert_eq!(
        style.calc_size_slots.as_ref().and_then(|s| s.max_width.as_deref()),
        Some("calc-size(max-content, size * 2)"),
    );
}
