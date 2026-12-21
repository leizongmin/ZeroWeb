//! CSS 布局辅助：BFC 检测 + 外边距折叠工具。
//!
//! ## 外边距折叠
//!
//! Taffy 0.7 已内置 CSS 块级外边距折叠（`CollapsibleMarginSet`），
//! 不需要额外的后处理步骤。此模块提供折叠计算工具函数供测试使用。
//!
//! ## BFC（Block Formatting Context）
//!
//! 根据 CSS 2.1 §9.4.1，以下条件建立新的 BFC：
//! - `overflow` 不为 `visible`
//! - `display: flow-root`
//! - `float` 不为 `none`
//! - `position: absolute` 或 `fixed`
//! - `display: inline-block`
//!
//! BFC 影响：
//! - 包含浮动元素（float containment）
//! - 阻止外边距折叠（margin collapse isolation）
//! - 隔离布局上下文

use crate::types::{LayoutBox, OverflowClip};
use zero_css_parser::values::FloatValue;

/// 判断一个 LayoutBox 是否建立了新的 BFC（Block Formatting Context）。
///
/// 根据 CSS 2.1 §9.4.1，以下条件建立 BFC：
/// - `overflow` 不为 `visible`
/// - `float` 不为 `none`
/// - `position: absolute` 或 `fixed`
/// - `display: flow-root` / `inline-block`（需要 computed style，暂不支持）
/// - 根元素
pub fn establishes_bfc(box_node: &LayoutBox) -> bool {
    // overflow != visible → BFC
    if box_node.overflow_x != OverflowClip::Visible || box_node.overflow_y != OverflowClip::Visible {
        return true;
    }

    // float != none → BFC
    if !matches!(box_node.float, FloatValue::None) {
        return true;
    }

    // position: absolute/fixed → BFC
    if box_node.is_absolute || box_node.is_fixed {
        return true;
    }

    // display: flow-root → BFC
    if box_node.is_flow_root {
        return true;
    }

    // display: flex/inline-flex/grid/inline-grid/table/inline-table → BFC
    // CSS：这些容器建立独立格式化上下文（隔离 margin 折叠 + 包含浮动）。
    // taffy 内部已按此布局，但 adjust_float_positions 后处理（float exclusion /
    // margin 折叠）需据此识别它们为 BFC。
    if box_node.is_layout_container {
        return true;
    }

    // R-k520：flex item / grid item 建立独立格式化上下文（css-flexbox-1 §4、
    // css-grid-1 §6）——item 内浮动与外层隔离、margin 折叠不穿透 item 边界。
    // flex-container-min-content-001：body grid 的 0×0 item 内 float 泄漏共享
    // 上下文触发回避级联（同上下文前序 float 带透传），chromium 逐 item 独立。
    if box_node.is_flex_grid_item {
        return true;
    }

    // 孤立 table-internal 元素（无 table 父级）→ CSS Tables §2.4 应生成匿名 table
    // 包装盒，该匿名 table 建立 BFC。此处近似：标记为 is_anon_table_root 的元素
    // 视为匿名 table，建立 BFC（隔离 margin 折叠 + 包含浮动）。
    if box_node.is_anon_table_root {
        return true;
    }

    // 多列容器建立 BFC（CSS Multi-column §2）
    // 阻止子元素 margin 与容器 margin 折叠
    if box_node.is_multicol {
        return true;
    }

    // R3814：table-caption 建立独立格式化上下文（CSS2 §17.4.1——caption 的子元素
    // margin 不与 caption 自身 margin 折叠，内部 margin 链 contained；
    // margin-collapsing-in-table-caption-002：caption 内 div mt 100 应 contained
    // 为 caption 内部空间，chromium caption 100×100；ZW 旧坍穿致 caption 高 0）。
    if box_node.is_table_caption {
        return true;
    }

    false
}

/// 折叠两个 margin 值（CSS 2.1 §8.3.1 折叠规则）。
///
/// - 两个正 margin → 取较大值
/// - 两个负 margin → 取更负的值
/// - 一正一负 → 相加
pub fn collapse_two_margins(m1: f32, m2: f32) -> f32 {
    if m1 >= 0.0 && m2 >= 0.0 {
        m1.max(m2)
    } else if m1 < 0.0 && m2 < 0.0 {
        // 取更负的值
        if m1 < m2 { m1 } else { m2 }
    } else {
        // 一正一负：相加
        m1 + m2
    }
}

/// 判断一个 LayoutBox 是否为空块（无内容、无 border/padding/height）。
///
/// 空块的 margin-top 和 margin-bottom 会自折叠（CSS 2.1 §8.3.1 第4条）。
pub fn is_empty_block(box_node: &LayoutBox) -> bool {
    box_node.height == 0.0
        && box_node.border_top == 0.0
        && box_node.border_bottom == 0.0
        && box_node.padding_top == 0.0
        && box_node.padding_bottom == 0.0
        && box_node.content_height == 0.0
}

/// CSS 2.1 §8.3.1 的 N 路 margin 链折叠（ adjoining margin 集合一次合并）。
///
/// 两两折叠（[`collapse_two_margins`]）顺序应用会丢信息——{5, −2, 8} 顺序折叠
/// 得 8（5−2=3 再与 8 折叠取 max），规范 N 路语义为 max 正 + min 负 = 6。混合
/// 符号链（塌穿资格子串 negatives 兄弟）必须整链一次合并。
pub fn collapse_margin_chain(values: &[f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let all_non_neg = values.iter().all(|&v| v >= 0.0);
    let all_non_pos = values.iter().all(|&v| v <= 0.0);
    if all_non_neg {
        values.iter().cloned().fold(0.0_f32, f32::max)
    } else if all_non_pos {
        values.iter().cloned().fold(0.0_f32, f32::min)
    } else {
        let max_pos = values.iter().fold(0.0_f32, |a, &v| a.max(v));
        let min_neg = values.iter().fold(0.0_f32, |a, &v| a.min(v));
        max_pos + min_neg
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_collapse_two_positive_margins() {
        assert_eq!(collapse_two_margins(20.0, 30.0), 30.0);
        assert_eq!(collapse_two_margins(10.0, 10.0), 10.0);
        assert_eq!(collapse_two_margins(0.0, 15.0), 15.0);
    }

    #[test]
    fn test_collapse_two_negative_margins() {
        assert_eq!(collapse_two_margins(-20.0, -30.0), -30.0);
        assert_eq!(collapse_two_margins(-10.0, -10.0), -10.0);
    }

    #[test]
    fn test_collapse_mixed_margins() {
        assert_eq!(collapse_two_margins(20.0, -10.0), 10.0);
        assert_eq!(collapse_two_margins(-20.0, 30.0), 10.0);
        assert_eq!(collapse_two_margins(10.0, -20.0), -10.0);
    }

    #[test]
    fn test_establishes_bfc_default() {
        let bx = LayoutBox::default();
        assert!(!establishes_bfc(&bx), "default LayoutBox should not establish BFC");
    }

    #[test]
    fn test_establishes_bfc_overflow_hidden() {
        let mut bx = LayoutBox::default();
        bx.overflow_x = OverflowClip::Hidden;
        assert!(establishes_bfc(&bx));
    }

    #[test]
    fn test_establishes_bfc_overflow_scroll() {
        let mut bx = LayoutBox::default();
        bx.overflow_y = OverflowClip::Scroll;
        assert!(establishes_bfc(&bx));
    }

    #[test]
    fn test_establishes_bfc_float() {
        let mut bx = LayoutBox::default();
        bx.float = FloatValue::Left;
        assert!(establishes_bfc(&bx));
        bx.float = FloatValue::Right;
        assert!(establishes_bfc(&bx));
    }

    #[test]
    fn test_establishes_bfc_absolute() {
        let mut bx = LayoutBox::default();
        bx.is_absolute = true;
        assert!(establishes_bfc(&bx));
    }

    #[test]
    fn test_establishes_bfc_fixed() {
        let mut bx = LayoutBox::default();
        bx.is_fixed = true;
        assert!(establishes_bfc(&bx));
    }

    #[test]
    fn test_is_empty_block_default() {
        let bx = LayoutBox::default();
        assert!(is_empty_block(&bx));
    }

    #[test]
    fn test_is_not_empty_with_height() {
        let mut bx = LayoutBox::default();
        bx.height = 10.0;
        assert!(!is_empty_block(&bx));
    }

    #[test]
    fn test_is_not_empty_with_border() {
        let mut bx = LayoutBox::default();
        bx.border_top = 1.0;
        assert!(!is_empty_block(&bx));
    }

    #[test]
    fn test_is_not_empty_with_padding() {
        let mut bx = LayoutBox::default();
        bx.padding_bottom = 5.0;
        assert!(!is_empty_block(&bx));
    }

    #[test]
    fn test_establishes_bfc_multicol() {
        let mut bx = LayoutBox::default();
        bx.is_multicol = true;
        assert!(establishes_bfc(&bx), "multicol container should establish BFC");
    }
}
