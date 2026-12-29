//! R4443：quirks body-fills-html——quirks 模式 html/body auto 高 fills ICB。
//!
//! CSS2.1 附录 D（quirks 盒模型）与 WHATWG 渲染 §quirks：quirks 模式下 html、
//! body 的 `height: auto` used 值 fills ICB。chrome oracle（/tmp/zw-p4443/，
//! 2026-12-05，headless getBoundingClientRect）三案定谳：
//! - 裸 quirks 页（内容 40）：html/body h=482=ICB 高（fills）；
//! - 内容超高页（div 600）：html/body h=600＝max(内容高, ICB)——`min-height:100%`
//!   等价语义；
//! - standards 页（`<!DOCTYPE html>`）：html/body h=40=内容高——ZW standards 现状
//!   （taffy shrink）已对，不进本臂。
//!
//! 仅改 LayoutBox 终值（布局流不动：子 y 链不变，body 内容带顶对齐恒成立）；
//! `%` 高度解析域不受扰（探针实证 html/body `height:100%` 链已按 ICB 解析——
//! quirks 裸页 html 493/body 493/div 50%=247 逐位对）。vertical 域不进（R5498
//! 根帧转置 definite 已恒 ICB 高，三向探针 493 逐位对）。
//!
//! kill-switch：`ZW_QUIRKS_BODY_FILL`（default-on；`=0` 回退）。
//! <https://html.spec.whatwg.org/multipage/rendering.html#the-page>

use std::collections::HashMap;
use std::sync::OnceLock;

use zero_dom::{Document, NodeId, NodeKind, QuirksMode};
use zero_style_system::{ComputedStyle, WritingModeValue};

use crate::types::LayoutBox;

/// quirks 模式 html/body auto 高 fills ICB（max(内容高, ICB 高) 语义）。
pub fn apply_quirks_body_fill(
    root: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    icb_height: f32,
) {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    let enabled = *ENABLED.get_or_init(|| std::env::var("ZW_QUIRKS_BODY_FILL").as_deref() != Ok("0"));
    if !enabled || doc.quirks_mode() != QuirksMode::Quirks {
        return;
    }
    // 窄域：htb 根。vertical/sideways 根的 ICB 高对齐由 R5498 根帧转置 definite
    // available space 达成（探针 vlr/vrl/slr 根 h=493 三向逐位对），不动。
    if !matches!(root.writing_mode, WritingModeValue::HorizontalTb) {
        return;
    }
    // html auto 高才 fills（显式 height——含 100%——用户指定不干扰）。
    // `calc-size(...)` 声明槽（style.height 保持级联原样 Auto＋原文入
    // calc_size_slots，apply.rs 捕获口径）计算值是 calc-size 形非 auto
    //（css-values-5 §8 保形进 computed）——显式声明不 fill（WPT
    // calc-size-no-body-height-quirk-001：body `calc-size(auto, size)` 底边
    // 贴文本；R4444 勘形）。
    let html_auto = root
        .node_id
        .and_then(|id| styles.get(&id))
        .is_some_and(height_slot_is_auto);
    if !html_auto {
        return;
    }
    // The root margin box fills the viewport. The body's margin box then fills
    // the part of that viewport inside the root's border and padding.
    let root_height = (icb_height - root.margin_top - root.margin_bottom).max(0.0);
    fill_icb_height(root, root_height);
    let body_available_height =
        (root_height - root.border_top - root.border_bottom - root.padding_top - root.padding_bottom).max(0.0);
    for child in &mut root.children {
        let is_body = child
            .node_id
            .and_then(|id| doc.get(id))
            .is_some_and(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name() == "body"));
        if is_body
            && child
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(height_slot_is_auto)
        {
            fill_icb_height(
                child,
                (body_available_height - child.margin_top - child.margin_bottom).max(0.0),
            );
        }
    }
}

/// quirks fill 的「真 auto」判据：computed height 为 auto 且该槽未被
/// `calc-size(...)` 声明占据（槽捕获保持级联原样 Auto——原文槽是显式声明的
/// 保形物化，见模块文档）。R4444 修订（WPT calc-size-no-body-height-quirk-001
/// 实证 R4443 gate 缺口）。
fn height_slot_is_auto(s: &ComputedStyle) -> bool {
    matches!(s.height, zero_css_parser::values::LengthValue::Auto)
        && !s.calc_size_slots.as_ref().is_some_and(|sl| sl.height.is_some())
}

/// min-height 语义填充：内容超高（≥ICB）不动；否则 height→ICB（frame 保持——
/// content_height 同步差额，padding/border 不受扰，bfc_float_containment_late
/// grow-only 同式）。
fn fill_icb_height(b: &mut LayoutBox, icb_height: f32) {
    if b.height >= icb_height - 0.5 {
        return;
    }
    let delta = icb_height - b.height;
    b.height = icb_height;
    b.content_height += delta;
}

#[cfg(test)]
mod tests {
    #[test]
    fn quirks_root_and_body_fill_the_viewport_inside_margins() {
        let doc = zero_dom::parse_html(
            "<html style='margin:7px 0 11px; padding:2px 0 4px; border:5px solid'>\
             <body style='margin:20px 5px 30px; padding:12px; border:3px solid'>\
             <div style='height:40px'></div></body></html>",
        );
        let mut style_system = zero_style_system::StyleSystem::new();
        style_system.set_viewport(800.0, 600.0);
        let styles = style_system.compute_styles(&doc, &[]);
        let layout = crate::LayoutEngine::new(800.0, 600.0).compute(&doc, &styles);
        let body_id = doc.get_elements_by_tag_name("body")[0];
        let body = layout
            .root
            .children
            .iter()
            .find(|child| child.node_id == Some(body_id))
            .unwrap();

        assert_eq!(layout.root.height, 582.0);
        assert_eq!(body.height, 516.0);
    }
}
