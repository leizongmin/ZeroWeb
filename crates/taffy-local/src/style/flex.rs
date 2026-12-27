//! Style types for Flexbox layout
use super::{AlignContent, AlignItems, AlignSelf, CoreStyle, Dimension, JustifyContent, LengthPercentage, Style};
use crate::geometry::Size;

/// The set of styles required for a Flexbox container
pub trait FlexboxContainerStyle: CoreStyle {
    /// Which direction does the main axis flow in?
    #[inline(always)]
    fn flex_direction(&self) -> FlexDirection {
        Style::<Self::CustomIdent>::DEFAULT.flex_direction
    }
    /// Should elements wrap, or stay in a single line?
    #[inline(always)]
    fn flex_wrap(&self) -> FlexWrap {
        Style::<Self::CustomIdent>::DEFAULT.flex_wrap
    }

    /// 刀 k38414（css-flexbox-2 §5.2）：`flex-wrap` 值含 `balance` 修饰——多行容器
    /// 线长均衡（§9.3 balancing line count + §9.7 SSE 最小划分）。仅 `flex_wrap`
    /// 为 Wrap/WrapReverse 的容器消费；并行旗不占 FlexWrap 变体位。
    #[inline(always)]
    fn flex_wrap_balance(&self) -> bool {
        Style::<Self::CustomIdent>::DEFAULT.flex_wrap_balance
    }

    /// 刀 k38414（css-flexbox-2 §6.1）：flex-line-count 行数下限（initial 1）。
    /// balance 容器：平衡线数 = max(贪心行数, 本值)（项数从上钳制）；非 balance
    /// multi-line 容器：仅参与交叉轴可用空间调整。
    #[inline(always)]
    fn flex_line_count(&self) -> u32 {
        Style::<Self::CustomIdent>::DEFAULT.flex_line_count
    }

    /// How large should the gaps between items in a grid or flex container be?
    #[inline(always)]
    fn gap(&self) -> Size<LengthPercentage> {
        Style::<Self::CustomIdent>::DEFAULT.gap
    }

    /// k341（css-writing-modes-3）：容器是否处于垂直书写模式
    /// （taffy 无 writing_mode 槽位，块方向未编码）
    #[inline(always)]
    fn vertical_writing_mode(&self) -> bool {
        Style::<Self::CustomIdent>::DEFAULT.vertical_writing_mode
    }
    /// 刀 k38455（css-writing-modes-3 §2）：垂直模式块方向位——v-rl 块流右→
    /// 左（true）、v-lr 左→右（false）；htb 无意义（false）。合成基线组锚的
    /// 逻辑 cross start 物理侧折算消费（见 compute/flexbox.rs align 臂）。
    #[inline(always)]
    fn vertical_writing_mode_rl(&self) -> bool {
        Style::<Self::CustomIdent>::DEFAULT.vertical_writing_mode_rl
    }
    /// 刀 k38456（css-writing-modes-3 §2）：行内基向自底向上位——direction:
    /// rtl ⊕ sideways-lr（converter 谓词直置；横排 rtl 亦真但无消费面）。
    /// taffy Row 帧（CSS column 竖排正交根）基线组锚贴缘选择翻转消费。
    #[inline(always)]
    fn vertical_inline_up(&self) -> bool {
        Style::<Self::CustomIdent>::DEFAULT.vertical_inline_up
    }
    /// 刀 k38456：正交 flex 根标记透传（tree.rs R6922 物理帧翻译臂置位）——
    /// 行内基向组锚翻转仅与 engine.rs k38446 输出侧行内轴镜像同域配对生效
    ///（非正交根竖排容器无镜像配对，不翻转）。
    #[inline(always)]
    fn orthogonal_flex_root(&self) -> bool {
        Style::<Self::CustomIdent>::DEFAULT.orthogonal_flex_root
    }
    /// 刀 k383㉗（css-align-3 §4.2 baseline-position flavor）：R6922 zone 根容器
    /// 级 `last baseline` flavor（关键字已被 tree.rs GEN5 归一映射 BASELINE，
    /// 本旗保真）；仅 zone 根置位，默认 false。
    #[inline(always)]
    fn zone_align_baseline_last(&self) -> bool {
        Style::<Self::CustomIdent>::DEFAULT.zone_align_baseline_last
    }

    // Alignment properties

    /// How should content contained within this item be aligned in the cross/block axis
    #[inline(always)]
    fn align_content(&self) -> Option<AlignContent> {
        Style::<Self::CustomIdent>::DEFAULT.align_content
    }
    /// How this node's children aligned in the cross/block axis?
    #[inline(always)]
    fn align_items(&self) -> Option<AlignItems> {
        Style::<Self::CustomIdent>::DEFAULT.align_items
    }
    /// How this node's children should be aligned in the inline axis
    #[inline(always)]
    fn justify_content(&self) -> Option<JustifyContent> {
        Style::<Self::CustomIdent>::DEFAULT.justify_content
    }
}

/// The set of styles required for a Flexbox item (child of a Flexbox container)
pub trait FlexboxItemStyle: CoreStyle {
    /// 刀 k383㉔（css-writing-modes-3 基线轴随书写模式）：项自身是否竖排——
    /// 列域交叉轴（x）基线共享适用域判据之一；横排项基线在 y 轴不适用（默认
    /// false = 旧 ⑱ 代理语义域）。
    #[inline(always)]
    fn vertical_writing_mode(&self) -> bool {
        false
    }
    /// 刀 k383㉔（css-writing-modes-3 §2）：垂直写向细分（true = vertical-rl，
    /// 块流右→左）。仅 [`FlexboxItemStyle::vertical_writing_mode`] 为真时有意义。
    #[inline(always)]
    fn vertical_writing_mode_rl(&self) -> bool {
        false
    }
    /// Sets the initial main axis size of the item
    #[inline(always)]
    fn flex_basis(&self) -> Dimension {
        Style::<Self::CustomIdent>::DEFAULT.flex_basis
    }
    /// The relative rate at which this item grows when it is expanding to fill space
    #[inline(always)]
    fn flex_grow(&self) -> f32 {
        Style::<Self::CustomIdent>::DEFAULT.flex_grow
    }
    /// The relative rate at which this item shrinks when it is contracting to fit into space
    #[inline(always)]
    fn flex_shrink(&self) -> f32 {
        Style::<Self::CustomIdent>::DEFAULT.flex_shrink
    }

    /// How this node should be aligned in the cross/block axis
    /// Falls back to the parents [`AlignItems`] if not set
    #[inline(always)]
    fn align_self(&self) -> Option<AlignSelf> {
        Style::<Self::CustomIdent>::DEFAULT.align_self
    }
}

use crate::geometry::AbsoluteAxis;

/// Controls whether flex items are forced onto one line or can wrap onto multiple lines.
///
/// Defaults to [`FlexWrap::NoWrap`]
///
/// [Specification](https://www.w3.org/TR/css-flexbox-1/#flex-wrap-property)
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum FlexWrap {
    /// Items will not wrap and stay on a single line
    #[default]
    NoWrap,
    /// Items will wrap according to this item's [`FlexDirection`]
    Wrap,
    /// Items will wrap in the opposite direction to this item's [`FlexDirection`]
    WrapReverse,
}

#[cfg(feature = "parse")]
crate::util::parse::impl_parse_for_keyword_enum!(FlexWrap,
    "nowrap" => NoWrap,
    "wrap" => Wrap,
    "wrap-reverse" => WrapReverse,
);

/// The direction of the flexbox layout main axis.
///
/// There are always two perpendicular layout axes: main (or primary) and cross (or secondary).
/// Adding items will cause them to be positioned adjacent to each other along the main axis.
/// By varying this value throughout your tree, you can create complex axis-aligned layouts.
///
/// Items are always aligned relative to the cross axis, and justified relative to the main axis.
///
/// The default behavior is [`FlexDirection::Row`].
///
/// [Specification](https://www.w3.org/TR/css-flexbox-1/#flex-direction-property)
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum FlexDirection {
    /// Defines +x as the main axis
    ///
    /// Items will be added from left to right in a row.
    #[default]
    Row,
    /// Defines +y as the main axis
    ///
    /// Items will be added from top to bottom in a column.
    Column,
    /// Defines -x as the main axis
    ///
    /// Items will be added from right to left in a row.
    RowReverse,
    /// Defines -y as the main axis
    ///
    /// Items will be added from bottom to top in a column.
    ColumnReverse,
}

#[cfg(feature = "parse")]
crate::util::parse::impl_parse_for_keyword_enum!(FlexDirection,
    "row" => Row,
    "column" => Column,
    "row-reverse" => RowReverse,
    "column-reverse" => ColumnReverse,
);

impl FlexDirection {
    #[inline]
    /// Is the direction [`FlexDirection::Row`] or [`FlexDirection::RowReverse`]?
    pub(crate) const fn is_row(self) -> bool {
        matches!(self, Self::Row | Self::RowReverse)
    }

    #[inline]
    /// Is the direction [`FlexDirection::Column`] or [`FlexDirection::ColumnReverse`]?
    pub(crate) const fn is_column(self) -> bool {
        matches!(self, Self::Column | Self::ColumnReverse)
    }

    #[inline]
    /// Is the direction [`FlexDirection::RowReverse`] or [`FlexDirection::ColumnReverse`]?
    pub(crate) const fn is_reverse(self) -> bool {
        matches!(self, Self::RowReverse | Self::ColumnReverse)
    }

    #[inline]
    /// The `AbsoluteAxis` that corresponds to the main axis
    pub(crate) const fn main_axis(self) -> AbsoluteAxis {
        match self {
            Self::Row | Self::RowReverse => AbsoluteAxis::Horizontal,
            Self::Column | Self::ColumnReverse => AbsoluteAxis::Vertical,
        }
    }

    #[inline]
    /// The `AbsoluteAxis` that corresponds to the cross axis
    pub(crate) const fn cross_axis(self) -> AbsoluteAxis {
        match self {
            Self::Row | Self::RowReverse => AbsoluteAxis::Vertical,
            Self::Column | Self::ColumnReverse => AbsoluteAxis::Horizontal,
        }
    }
}

#[cfg(test)]
mod tests {
    mod test_flex_direction {
        use crate::style::*;

        #[test]
        fn flex_direction_is_row() {
            assert!(FlexDirection::Row.is_row());
            assert!(FlexDirection::RowReverse.is_row());
            assert!(!FlexDirection::Column.is_row());
            assert!(!FlexDirection::ColumnReverse.is_row());
        }

        #[test]
        fn flex_direction_is_column() {
            assert!(!FlexDirection::Row.is_column());
            assert!(!FlexDirection::RowReverse.is_column());
            assert!(FlexDirection::Column.is_column());
            assert!(FlexDirection::ColumnReverse.is_column());
        }

        #[test]
        fn flex_direction_is_reverse() {
            assert!(!FlexDirection::Row.is_reverse());
            assert!(FlexDirection::RowReverse.is_reverse());
            assert!(!FlexDirection::Column.is_reverse());
            assert!(FlexDirection::ColumnReverse.is_reverse());
        }
    }
}
