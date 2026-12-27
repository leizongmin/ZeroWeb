//! `text-align: -webkit-center` 的块级后代水平居中后处理。
//!
//! Blink/WebKit 除行内内容对齐外，`-webkit-center`（`<center>` 的 UA 值）还会把
//! 块级 in-flow 后代的 margin box 在包含块内容盒中水平居中；普通 `text-align: center`
//! 不产生该效果。flex/grid 项、表格内部结构盒、浮动与绝对定位盒不参与。
//!
//! <https://html.spec.whatwg.org/multipage/rendering.html#the-center-element>
//! <https://drafts.csswg.org/css-text-3/#text-align-property>

use std::collections::HashMap;

use zero_css_parser::values::{DisplayValue, FloatValue};
use zero_dom::NodeId;
use zero_style_system::ComputedStyle;
use zero_style_system::WritingModeValue;
use zero_style_system::property::types::TextAlignValue;

use crate::types::LayoutBox;

/// 对容器内由 `text-align: -webkit-center` 指定的块级 in-flow 子盒按 margin box
/// 居中；普通 `text-align: center` 与其他对齐值不受影响。
pub(crate) fn apply_webkit_center_block_alignment(root_box: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    apply_recursive(root_box, styles);
}

fn apply_recursive(box_node: &mut LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) {
    let centers_block_children = box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|style| {
        matches!(style.text_align, TextAlignValue::WebkitCenter)
            && matches!(
                style.display.layout_fallback(),
                DisplayValue::Block
                    | DisplayValue::Flow
                    | DisplayValue::FlowRoot
                    | DisplayValue::ListItem
                    | DisplayValue::InlineBlock
                    | DisplayValue::TableCell
                    | DisplayValue::TableCaption
                    | DisplayValue::RunIn
            )
            && matches!(box_node.writing_mode, WritingModeValue::HorizontalTb)
            // FIXME: 竖排书写模式（行内轴为纵轴）与多列容器内的块级居中尚未实现。
            && !box_node.is_multicol
    });
    if centers_block_children {
        let parent_content_width = box_node.content_width;
        for child in &mut box_node.children {
            if !child.is_block_level
                || child.is_absolute
                || child.is_fixed
                || child.is_run_in_merged
                // 匿名块片段（R109 混合内容拆分）的行内内容已由行盒 text-align 居中，
                // 再居中盒本身会双计偏移。
                || child.fragment_node_ids.is_some()
                || !matches!(child.float, FloatValue::None)
            {
                continue;
            }
            // 块级水平方程已解析 auto margin（含解析值）——margin box 居中后 margin_left
            // 保留原值；剩余空间为负（超宽）时保持起始边（Chrome safe 居中语义）。
            let margin_box_width = child.margin_left + child.width + child.margin_right;
            let free_space = parent_content_width - margin_box_width;
            if free_space > 0.0 {
                child.x += free_space / 2.0;
            }
        }
    }
    for child in &mut box_node.children {
        apply_recursive(child, styles);
    }
}
