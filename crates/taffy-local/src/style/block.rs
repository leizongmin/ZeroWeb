//! Style types for Block layout
use crate::style::AlignContent;
use crate::{CoreStyle, Style};

/// The set of styles required for a Block layout container
pub trait BlockContainerStyle: CoreStyle {
    /// Defines which row in the grid the item should start and end at
    #[inline(always)]
    fn text_align(&self) -> TextAlign {
        Style::<Self::CustomIdent>::DEFAULT.text_align
    }

    /// How children of this block container are aligned in the block (cross) axis
    #[inline(always)]
    fn align_content(&self) -> Option<AlignContent> {
        Style::<Self::CustomIdent>::DEFAULT.align_content
    }

    /// ZW R4465：本节点的包含块为竖排书写模式（inline 轴＝物理高）——block
    /// compute 的 margin/padding 百分比解析基换成物理高（§7.2）。默认 false
    ///（htb：CSS2 §10.3.3 全侧按宽）。engine converter 按父 writing-mode 置位。
    #[inline(always)]
    fn pct_base_inline_is_height(&self) -> bool {
        false
    }

    /// ZW R5468：本容器为竖排书写模式交换帧——块轴 margin 不与子代折叠
    ///（首子 start-margin 与末子 end-margin 留容器 extent 内、容器输出 margin
    /// 集仅含自身值；chrome vrl 块流模型）。默认 false（htb 照常 CSS2 §8.3.1
    /// 父子塌穿）。engine converter 按自身 writing-mode 置位。
    #[inline(always)]
    fn block_margins_stay_inside(&self) -> bool {
        false
    }

    /// 刀 k383㉕ R6925：本容器为竖排书写模式交换帧（taffy 帧 y = 物理 x）——
    /// 基线链落位换算取子的帧 x（= 物理 y）。默认 false（htb 直取帧 y）。
    /// engine converter 按自身 writing-mode 置位（同 [`Style::vertical_writing_mode`]
    /// 槽位，经本 trait 暴露给 block compute）。
    #[inline(always)]
    fn container_vertical_writing_mode(&self) -> bool {
        false
    }

    /// 刀 k383㉘ R6928（css-overflow-4 §line-clamp × css-align-3 §4.2 last
    /// baseline）：line-clamp Count(n) 容器的行预算——块基线链的 last 流内
    /// 记账只取预算内子。默认 None（无钳制，链全量记账）。engine converter
    /// 从 computed.line_clamp 置位。
    #[inline(always)]
    fn line_clamp_max_lines(&self) -> Option<u32> {
        None
    }

    /// 刀 k383㉛ R6931（css-overflow-4 §line-clamp × css-writing-modes-3 §2）：
    /// 本容器为竖排 vertical-rl 交换帧——clamp 切片链对转置帧放行的方向门
    /// （v-rl 行柱自帧 y 起点向帧 y 正向推进＝物理右→左，与 htb 块流同向同
    /// 序；v-lr 行柱镜像，行主锚/驻留边界公式不通用，本刀不接）。默认 false。
    /// engine converter 按自身 writing-mode 置位（同 [`Style::vertical_writing_mode_rl`]
    /// 字段，经本 trait 暴露给 block compute）。
    #[inline(always)]
    fn vertical_writing_mode_rl(&self) -> bool {
        false
    }
}

/// The set of styles required for a Block layout item (child of a Block container)
pub trait BlockItemStyle: CoreStyle {
    /// Whether the item is a table. Table children are handled specially in block layout.
    #[inline(always)]
    fn is_table(&self) -> bool {
        false
    }

    /// ZW R5281：该盒立独立格式化上下文，子代 margin 不与自身折叠（CSS2 §8.3.1；
    /// table-cell §17.5.1）。默认不隔离。
    #[inline(always)]
    fn margins_isolated(&self) -> bool {
        false
    }

    /// ZW R5293：仅 bottom 侧 margin 隔离（table box）——末子 margin 留盒内，
    /// 首 margin 照常塌出顶（CSS2 §8.3.1 × §17.5.1）。默认不隔离。
    #[inline(always)]
    fn margins_end_isolated(&self) -> bool {
        false
    }

    /// ZW R5416：该 item 自身为行内级原子（inline-block 族，taffy 侧已块化
    /// Block）——其垂直 margin 不并入父容器塌穿集（CSS2 §8.3.1）。默认非行内级。
    #[inline(always)]
    fn item_is_inline_level(&self) -> bool {
        false
    }

    /// ZW k38407（CSS2 §10.3.2）：该 item 为替换元素（img/iframe/canvas/video/
    /// embed/object/applet/audio）——width:auto 走固有尺寸链，行内级叶盒
    /// shrink-to-fit 豁免（k38407）须排除（§10.3.9 限 non-replaced）。默认非替换。
    #[inline(always)]
    fn item_is_replaced(&self) -> bool {
        false
    }

    /// ZW R6921：该 item 为行内级 flex/grid 容器（inline-flex/inline-grid 块化前
    /// 原始 display）——块布局不把父 stretch 宽当 known 传下（CSS2 §10.3.5
    /// fit-content），防 flex/grid 对齐 free_space 基与 fit-content 缩盒脱钩。
    /// 默认非行内级容器。
    #[inline(always)]
    fn item_is_inline_flex_grid(&self) -> bool {
        false
    }

    /// ZW R6922（css-writing-modes-3 §5.2 + §7.1）：该 item 为正交 flex/grid 根
    /// （htb 父块 + vertical 写向 flex 容器，taffy 物理帧翻译臂）——正交子盒块轴
    /// extent 按 fit-content（shrink-to-fit），块布局不把父 stretch 宽当 known 传下。
    /// 否则 column 族翻译后主轴（物理横）definite → percent flex-basis 解析成
    /// 0%（flex-one-sets-flex-basis-to-zero-px 实证 want 14 got 0；Chrome 语义：
    /// 主尺寸 indefinite → basis content，容器 fit-content 与 item 主尺寸同步内收）。
    /// 默认非正交根。
    #[inline(always)]
    fn item_is_orthogonal_flex_grid(&self) -> bool {
        false
    }

    /// ZW R4465：vm 包含块百分比基标记（同 BlockContainerStyle 同名方法）。
    #[inline(always)]
    fn pct_base_inline_is_height(&self) -> bool {
        false
    }

    /// Whether the item is a floated
    #[cfg(feature = "float_layout")]
    #[inline(always)]
    fn float(&self) -> super::Float {
        super::Float::None
    }

    /// Whether the item is a floated
    #[cfg(feature = "float_layout")]
    #[inline(always)]
    fn clear(&self) -> super::Clear {
        super::Clear::None
    }
}

/// Used by block layout to implement the legacy behaviour of `<center>` and `<div align="left | right | center">`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum TextAlign {
    /// No special legacy text align behaviour.
    #[default]
    Auto,
    /// Corresponds to `-webkit-left` or `-moz-left` in browsers
    LegacyLeft,
    /// Corresponds to `-webkit-right` or `-moz-right` in browsers
    LegacyRight,
    /// Corresponds to `-webkit-center` or `-moz-center` in browsers
    LegacyCenter,
}

#[cfg(feature = "parse")]
crate::util::parse::impl_parse_for_keyword_enum!(TextAlign,
    "auto" => Auto,
    "-webkit-left" => LegacyLeft,
    "-webkit-right" => LegacyRight,
    "-webkit-center" => LegacyCenter,
);
