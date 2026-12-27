//! 行内格式化（IFC）终化逻辑。
//!
//! 从 `engine.rs` 抽出（R342，2000 行规则 + Phase A IFC 统一 Phase 5 准备）。
//! 包含：compute_final_inline_layouts（存储权威行盒）、font-size/ascent 度量存储、
//! 文本测量（measure_text_content）、float 排斥下的重新测量。Phase A 的目标代码集中于此模块。

use std::collections::HashMap;
use taffy::geometry::Point;
use taffy::prelude::*;
use zero_css_parser::values::{ClearValue, DisplayValue, FloatValue, LengthValue, PositionValue, VerticalAlignValue};
use zero_dom::{Document, NodeId, NodeKind};
use zero_style_system::ComputedStyle;

use crate::inline::nested_float::{
    apply_nested_float_writeback, collect_nested_float_exclusions, collect_nested_inline_floats,
    has_nested_inline_float, nested_float_cascade_enabled, nested_float_wrapper_descendable,
    nested_inline_float_enabled,
};
use crate::inline::{FloatExclusion, InlineFormattingContext, TextAlign, TextGroupAlign, WordBreakMode};
pub(crate) use crate::inline_content::{has_direct_text, has_inline_content};
pub(crate) use crate::inline_metric_storage::store_font_sizes_from_ifc;
use crate::types::{LayoutBox, OverflowClip};
use crate::{NodeIdMap, NodeIdSet};
use zero_style_system::WritingModeValue;
use zero_style_system::property::types::ColumnSpanComputedValue;

/// k299 face 指纹（bin 字节锚——`#[used]` 防 release DCE；电池链 gen 门 grep 消费）。
/// css-values-5 §8 calc-size() 四修：①auto/intrinsic basis 口径跟 box-sizing；
/// ②声明宽恢复臂（sync_inline_block_positions_from_ifc unconstrained 门补
/// calc-size 槽判据）；③容器收缩贡献臂按槽形分信（intrinsic_sizing）；
/// ④min-content 块级子递归恒计自身定尺宽。
#[used]
#[allow(dead_code)]
static K299_CALCSIZE_WBS_FACE: [u8; 26] = *b"ZW-K299-CALCSIZE-WBS-FACE0";

/// slice13：inline 盒 content area **dormant 常数上报臂**开关（默认开，"0" 关断）。
/// 门控范围（slice13 返修起）：仅 dormant 常数臂（`inline_reported_rect` 记录 +
/// 锚定值只记录不上树）；R4383 provider 臂（count==1 锚定入树）是既有行为，
/// **不受本开关门控**——关断即两臂均逐字节旧行为。
/// CSS2 §10.6.2：inline 非替换盒 content area = 主字体 ascent+descent，与 line-height 无关。
/// https://www.w3.org/TR/CSS22/visudet.html#inline-non-replaced
static CONTENT_AREA_DORMANT_ON: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_INLINE_CONTENT_AREA").as_deref() != Ok("0"));

/// R5250（CSS2 §9.3.2 relative positioning）：纯 inline 非替换盒无 taffy 节点，其行内流
/// 中 relative inline 子的 inset 无人施加（R5225 判例「display:inline 非替换盒 inset 由
/// taffy 单次施加」对纯 inline 不成立，inline_finalization 收窄门 ③「相对 inset 已烘焙
/// 进盒位」假设失效）——compute_final 以真实 styles 构建 per-node 视觉位移映射
/// （`inline_relpos_shifts`），stored IFC 映射与 paint Path B（空 styles 重跑，无 styles
/// 可判）据表平移 fragment。`ZW_RELPOS_INLINE_SHIFT=0` 回退静态位行为。
static RELPOS_INLINE_SHIFT_ON: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_RELPOS_INLINE_SHIFT").as_deref() != Ok("0"));

/// R5419（CSS2 §10.8.1/§10.6.2 空 inline content area）：空 inline（零宽 TextRun）
/// 单 fragment 的盒 y 锚 = 自身基线 − 字体 ascent（chromium 空 span gBCR 顶 =
/// baseline−A 实证；Ahem 1em 形态差 = descent 20px，empty-inline-002 驱动案）。
/// va=baseline 时片段顶相对 content 顶差 first_frag_h − A，空 inline 臂局部合成
/// 上移；va 定位面不动——R4383 own_baseline 判例校准面依赖「片段底 = 行基线」
/// 不变式。ascent 常数与 strut 同源（R990）。
/// `ZW_EMPTY_INLINE_BASELINE_ANCHOR=0` 回退片段顶锚（旧行为）。
static EMPTY_INLINE_BASELINE_ANCHOR_ON: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_EMPTY_INLINE_BASELINE_ANCHOR").as_deref() != Ok("0"));

/// R5369（CSS §9.4.3 / CSS2 §9.5）：R4222 相对 inset 回加范围扩到「float 祖先容器内的
/// clear 子」开关（`ZW_R4222_FLOAT_ANCESTOR_SCOPE=0` 回退旧「直接子含 float」范围，
/// default-on）。OPTIMIZATION：进程级单读（R5108 教训：热路径逐节点 env::var 有可测开销）。
static R4222_FLOAT_ANCESTOR_SCOPE: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_R4222_FLOAT_ANCESTOR_SCOPE").as_deref() != Ok("0"));

/// R5442（CSS2 §9.5.1 规则 6）：float 锚位推压 no-preceding-content 前置门——锚位 0 =
/// IFC 起点（float 行首且容器无前文内容行）时规则 6 无更早行盒可约束，静态位
///（adjust_float_positions band+mt）已合规；旧无条件推压 `anchor > child.y` 把负 mt
/// float 从静态位抬回容器顶（c5525-fltmrgn test4：img mt −30 静态位 = chrome 位，推后
/// 高 30px）。仅前文有完整内容行（行槽顶锚 > 0，auto-015 形 L1-L4 后 128）推压。
/// OPTIMIZATION：进程级单读（R5108 教训：热路径逐节点 env::var 有可测开销）。
/// `ZW_FLOAT_ANCHOR_PRE_GATE=0` 回退无条件推压（旧行为）。
static FLOAT_ANCHOR_PRE_GATE: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_FLOAT_ANCHOR_PRE_GATE").as_deref() != Ok("0"));

/// R5470（CSS2 §8.3.1 × §10.6.3）：float 排除感知 IFC 重测的高度增量传播——步 5
/// float walk 以 taffy float-unaware 文本帧定位兄弟，步 6 排除感知重测改变含 float
/// 块高度后，同容器后续流内兄弟仍停驻旧帧位，差值即「含 float 前驱之后兄弟间距
/// 塌陷」签名（c5525-fltmrgn-000：p3-p6 累计上移 15/60/75/90px；最小页 min-f：
/// 前驱块高 30→45 后 p3 不随动）。本臂把子树根高度增量（δ = 子树 height 差，含
/// 本子自身重测写入与孙层吸收量）平移给同容器后续流内兄弟并吸收进本层高，逐级
/// 上浮。float 兄弟（脱流）仅在生长块旧底边之下随动——并置于旧底之上的 float
/// 锚定更早流位，平移会双计；abs/fixed 锚定不随动。纵排块轴为 x，不处理
///（FIXME: vertical 域待探）。OPTIMIZATION：进程级单读（R5108 教训：热路径逐节点
/// env::var 有可测开销）。`ZW_FLOAT_REMEASURE_SIB_SHIFT=0` 回退不传播（旧行为，
/// 高度吸收一并回退）。
static FLOAT_REMEASURE_SIB_SHIFT: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_FLOAT_REMEASURE_SIB_SHIFT").as_deref() != Ok("0"));

/// own_floats 排除带判弃/裁顶口径门（R5471，CSS2 §9.5 float margin box）。
/// 开（默认）：判弃按 margin-box 带底（整带在容器顶上方才丢），跨顶带裁顶保留
/// 可见段——对齐步 6 remeasure R5442 同构臂，stored IFC 与重测口径一致（c5525
/// test4 负 mt float 形态）。关：旧口径按 border 顶 rel_y < 0 整带丢弃、通过带
/// 不裁顶（y 可为负）。OPTIMIZATION：进程级单读（R5108 同上）。
static FLOAT_BAND_MARGINBOX_CLIP: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_FLOAT_BAND_MARGINBOX").as_deref() != Ok("0"));

/// 行内布局使用的字体相关依赖。
#[derive(Clone, Copy, Default)]
pub(crate) struct InlineFontContext<'a> {
    /// 可选行度量提供者。
    pub metric_provider: Option<&'a crate::inline::FontMetricProviderHandle>,
    /// 可选文本 advance 提供者。
    pub advance_source: Option<&'a crate::inline::AdvanceSourceHandle>,
    /// 可选 CSS family 到字体 ID 的解析表。
    pub resolver: Option<&'a std::rc::Rc<HashMap<String, u32>>>,
    /// pass 级一次收集的 font overrides（`collect_font_overrides` 全文档结果，
    /// 由 LayoutEngine 持有 Rc，此处借用）。
    ///
    /// OPTIMIZATION: R3424-F 默认开启 advance source 后，`configure_inline_fonts`
    /// 每 IFC 构造都全子树 collect overrides——morning fixture（446 个 IFC）实测
    /// layout_ms 10x 回归（6.8→72ms，collect 占 ~44ms）。提升为 pass 级一次收集，
    /// 所有 IFC 共享同一份 map（按 node_id 查询，多余 key 无副作用）。
    pub font_overrides: Option<&'a std::rc::Rc<crate::font_resolution::FontOverrides>>,
}

pub(crate) struct FinalInlineContext<'a> {
    paint_skip: &'a mut std::collections::HashSet<NodeId>,
    inline_fonts: InlineFontContext<'a>,
    finalized_inline_blocks: &'a NodeIdSet,
    /// R5166：行内流 OOF 静态位汇聚（css-position-3 §static-position）——各容器的
    /// stored IFC 跑完后把 `InlineFormattingContext::oof_static_positions` 并入此表，
    /// engine 据此跑 `fix_abspos_inline_static_position`。
    pub(crate) oof_static_positions: NodeIdMap<(NodeId, f32, f32)>,
    /// 当前页面是否存在任意非 `none` 的 `text-box-trim` 声明（驱动非 Ahem 盒落盘 stored IFC）。
    page_has_text_box_trim: bool,
}

impl<'a> FinalInlineContext<'a> {
    pub(crate) fn new(
        paint_skip: &'a mut std::collections::HashSet<NodeId>,
        inline_fonts: InlineFontContext<'a>,
        finalized_inline_blocks: &'a NodeIdSet,
    ) -> Self {
        Self {
            paint_skip,
            inline_fonts,
            finalized_inline_blocks,
            oof_static_positions: NodeIdMap::default(),
            page_has_text_box_trim: false,
        }
    }

    /// 启用 `text-box-trim` 页面级 stored IFC 存储开关。
    pub(crate) fn with_text_box_trim(mut self, enabled: bool) -> Self {
        self.page_has_text_box_trim = enabled;
        self
    }
}

pub(crate) fn configure_inline_fonts(
    mut context: InlineFormattingContext,
    inline_fonts: InlineFontContext<'_>,
    allow_vertical_advance: bool,
) -> InlineFormattingContext {
    if let Some(provider) = inline_fonts.metric_provider {
        context = context.with_font_metric_provider(provider.0.clone());
    }
    let use_advance = allow_vertical_advance || !context.vertical;
    if use_advance && let Some(source) = inline_fonts.advance_source {
        context = context.with_advance_source(source.0.clone());
    }
    if let Some(resolver) = inline_fonts.resolver {
        context = context.with_font_resolver(resolver.clone());
        if use_advance
            && inline_fonts.advance_source.is_some()
            && !crate::inline::shaped_fallback_enabled()
            && let Some(overrides) = inline_fonts.font_overrides
        {
            // OPTIMIZATION: overrides 由 LayoutEngine pass 级一次收集（全文档），
            // 不再每 IFC 全子树 collect（R3424-F 默认开启后 446 IFC × 全文档遍历
            // 致 layout_ms 10x 回归，见 InlineFontContext::font_overrides 注释）。
            context = context
                .with_font_ids_overrides(std::rc::Rc::clone(&overrides.ids))
                .with_font_size_adjust_overrides(std::rc::Rc::clone(&overrides.size_adjust))
                .with_font_variation_overrides(std::rc::Rc::clone(&overrides.variations));
        }
    }
    context
}

/// R5467 缺陷 2⁸ kill-switch（默认开）：`ZW_VIV_INLINE_LEAF_EXTENT=0` 回退 strut 现状。
pub(crate) fn viv_inline_leaf_extent_enabled() -> bool {
    static ENABLED: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_VIV_INLINE_LEAF_EXTENT").as_deref() != Ok("0"));
    *ENABLED
}

/// R5467 缺陷 2⁸（css-writing-modes-4 §7.1 交换帧）：viv inline 叶（竖排容器内 wm
/// 继承的 display:Inline 叶盒）内容同源重测——单列 max-content 口径（列断深度 =
/// known height / CSS Px / INFINITY），返回 (行内 extent, 块轴 Σ列宽)。
///
/// 两处消费共用（口径恒等）：①`measure_text_content_with_baseline_inner` 测量臂
///（taffy 交换帧 logical 口径：width=行内 extent→物理高槽、height=Σ列宽→物理宽槽）；
/// ②5.4b strut 清臂（`float_positioning::walk_stretched_inline_extents`，物理高槽
/// 修复，`max(strut, extent)` 单调收缩）。gate：display:Inline ＋ 非替换元素；
/// run-in 前缀仅测量臂侧可得（5.4b 侧传 None，回退 strut 不放大）。
pub(crate) fn viv_inline_leaf_extent(
    dom_id: NodeId,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: InlineFontContext<'_>,
    known_height: Option<f32>,
    run_in_prepended: Option<NodeId>,
) -> Option<(f32, f32)> {
    let style = styles.get(&dom_id)?;
    if !matches!(style.display, DisplayValue::Inline) || crate::inline_block_split::is_replaced_element(&dom_id, doc) {
        return None;
    }
    let css_height = match &style.height {
        zero_css_parser::values::LengthValue::Px(v) if v.is_finite() && *v > 0.0 => Some(*v as f32),
        _ => None,
    };
    let depth = known_height.or(css_height).unwrap_or(f32::INFINITY);
    let mut leaf_ctx = crate::inline::InlineFormattingContext::new(depth)
        .with_vertical(true)
        .with_vertical_rtl(matches!(style.writing_mode, WritingModeValue::VerticalRl))
        // R4398 竖排镜像：容器 white-space 旗标传播（R4437 臂同口径）。
        .with_preserve_whitespace(resolve_preserve_for_ifc_measure(Some(style)))
        .with_break_at_newline(resolve_break_at_newline_for_ifc_measure(Some(style)));
    leaf_ctx = configure_inline_fonts(leaf_ctx, inline_fonts, false);
    // R4332：run-in 前缀与主路径同源（行形状一致）。
    if let Some(run_in_id) = run_in_prepended {
        leaf_ctx.set_run_in_prepended(run_in_id);
    }
    leaf_ctx.layout(doc, dom_id, styles);
    let inline_extent = leaf_ctx
        .all_fragments()
        .iter()
        .map(|f| f.y + f.height)
        .fold(0.0_f32, f32::max);
    let block_extent = if leaf_ctx.lines.is_empty() {
        let (fs, lh) = crate::inline::resolve_font_metrics(Some(style));
        lh.max(fs)
    } else {
        leaf_ctx.total_height()
    };
    Some((inline_extent, block_extent))
}

/// R1099 Slice α-1 decoration-gate：vertical 容器子树是否含 text-decoration 或
/// text-emphasis（非 None）。
///
/// 用于 `container_width` WM-aware fix 的 gate——回避 Layer 4 装饰坐标耦合：
/// α-3（vertical 装饰坐标 re-enable）未实施前，vertical 装饰仍按水平绘制，
/// 若此时 container_width fix 让 vertical 文本列化（chars 同 x 列、y 递增），
/// 装饰仍水平绘制 → mismatch，css-text-decor -22 回归（R1099 A/B 实测）。
/// 有装饰的 vertical 容器保持 `content_width`（旧行为），等 α-3 后解除 gate。
///
/// 递归扫描 `root_id` 子树所有元素的 `text_decoration_line` / `text_emphasis_style`。
pub fn subtree_has_text_decoration(doc: &Document, styles: &HashMap<NodeId, ComputedStyle>, root_id: NodeId) -> bool {
    use zero_style_system::property::types::TextEmphasisStyleValue;
    fn scan(doc: &Document, styles: &HashMap<NodeId, ComputedStyle>, id: NodeId) -> bool {
        if let Some(s) = styles.get(&id)
            && (s.text_decoration_line.has_any() || !matches!(s.text_emphasis_style, TextEmphasisStyleValue::None))
        {
            return true;
        }
        for child_id in doc.child_nodes(id) {
            if scan(doc, styles, child_id) {
                return true;
            }
        }
        false
    }
    scan(doc, styles, root_id)
}

fn vertical_decoration_free(is_vertical_wm: bool, scan: impl FnOnce() -> bool) -> bool {
    static VERTICAL_ONLY: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_DECORATION_SCAN_VERTICAL_ONLY").as_deref() != Ok("0"));
    vertical_decoration_free_with_mode(*VERTICAL_ONLY, is_vertical_wm, scan)
}

fn vertical_decoration_free_with_mode(vertical_only: bool, vertical: bool, scan: impl FnOnce() -> bool) -> bool {
    if vertical_only && !vertical { true } else { !scan() }
}

/// 解析 `text-indent` 为像素值（CSS §10.3.1）。
///
/// 支持 `<length-percentage>`；百分比相对 containing block 宽度，真实长度按当前 used font-size 解析。
/// 与 paint 路径（`painter/text.rs`）的 text_indent 解析保持一致（IFC 双路径同源）。
pub fn resolve_text_indent(text_indent: &LengthValue, font_size: &LengthValue, container_width: f32) -> f32 {
    match text_indent {
        LengthValue::Percentage(v) => *v as f32 / 100.0 * container_width,
        LengthValue::Auto | LengthValue::MinContent | LengthValue::MaxContent | LengthValue::FitContent(_) => 0.0,
        other => {
            let font_size_px = zero_style_system::computed::resolve_length(font_size, 16.0, None, None);
            zero_style_system::computed::resolve_length(other, font_size_px, None, None) as f32
        }
    }
}

/// Resolve a CSS `tab-size:<length>` value to a finite pixel tab stop width.
pub fn resolve_tab_size_length_px(value: &LengthValue, font_size: &LengthValue) -> Option<f32> {
    let font_size_px = zero_style_system::computed::resolve_length(font_size, 16.0, None, None);
    let px = zero_style_system::computed::resolve_length(value, font_size_px, None, None);
    px.is_finite().then_some(px.max(0.0) as f32)
}

pub(crate) fn resolve_definite_real_length(value: &LengthValue, style: &ComputedStyle) -> Option<f32> {
    match value {
        LengthValue::Auto
        | LengthValue::Percentage(_)
        | LengthValue::MinContent
        | LengthValue::MaxContent
        | LengthValue::FitContent(_) => None,
        LengthValue::Px(v) if *v == f64::INFINITY => None,
        other => {
            let font_size_px = zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None);
            let px = zero_style_system::computed::resolve_length(other, font_size_px, None, None);
            px.is_finite().then_some(px.max(0.0) as f32)
        }
    }
}

/// 从 ComputedStyle 读取 text-align 并转换为 IFC 的 TextAlign 枚举。
///
/// `start`/`end` 是**方向感知**值（CSS Text 3 §6.1）：`start` = inline-start 边
/// （LTR→left, RTL→right），`end` 反之。旧实现无条件 start→left/end→right，
/// 致 `direction:rtl` + `text-align:start` 错误左对齐（应右对齐）。
pub fn resolve_text_align(style: Option<&ComputedStyle>) -> TextAlign {
    use zero_style_system::property::{DirectionValue, TextAlignValue};
    let s = match style {
        Some(s) => s,
        None => return TextAlign::Left, // 默认 Start 在 LTR 下 = Left
    };
    let is_rtl = matches!(s.direction, DirectionValue::Rtl);
    match s.text_align {
        TextAlignValue::Left => TextAlign::Left,
        TextAlignValue::Right => TextAlign::Right,
        TextAlignValue::Center | TextAlignValue::WebkitCenter => TextAlign::Center,
        TextAlignValue::Justify => TextAlign::Justify,
        // justify-all 末行语义经 text_align_last 通道承载（IFC TextAlign 无
        // justify-all 形）——行内对齐同 justify。FIXME: 末行独立 justify。
        TextAlignValue::JustifyAll => TextAlign::Justify,
        TextAlignValue::Start => {
            if is_rtl {
                TextAlign::Right
            } else {
                TextAlign::Left
            }
        }
        TextAlignValue::End => {
            if is_rtl {
                TextAlign::Left
            } else {
                TextAlign::Right
            }
        }
        // match-parent 正常在 compute 阶段已解析为具体值；若意外到达 layout（如绕过
        // compute 的直构 style），按 Start 语义（is_rtl ? Right : Left）兜底。
        TextAlignValue::MatchParent => {
            if is_rtl {
                TextAlign::Right
            } else {
                TextAlign::Left
            }
        }
    }
}

/// 从 ComputedStyle 读取 text-align-last 并转换为 IFC 的 `Option<TextAlign>`。
/// `Auto` → `None`（末行跟随 text-align，如 justify 末行回退 Left）；其余映射同 resolve_text_align。
///
/// **修复**：`compute_final_inline_layouts` 构建 stored IFC 此前只传 `text_align` 漏传
/// `text_align_last`，致**存储路径**（pure-Ahem 容器，如 justifyall 簇）末行 text-align-last
/// 不应用——末行恒按 text-align 默认处理。paint 非存储路径已传（text.rs:581），此处补齐使
/// layout/paint 双路径一致。
pub fn resolve_text_align_last(style: Option<&ComputedStyle>) -> Option<TextAlign> {
    use zero_style_system::property::{DirectionValue, TextAlignLastValue};
    let s = style?;
    let is_rtl = matches!(s.direction, DirectionValue::Rtl);
    match s.text_align_last {
        TextAlignLastValue::Auto => None,
        TextAlignLastValue::Left => Some(TextAlign::Left),
        TextAlignLastValue::Right => Some(TextAlign::Right),
        TextAlignLastValue::Center => Some(TextAlign::Center),
        TextAlignLastValue::Justify => Some(TextAlign::Justify),
        // start/end 方向感知，与 resolve_text_align 一致（CSS Text 3 §6.2）。
        TextAlignLastValue::Start => Some(if is_rtl { TextAlign::Right } else { TextAlign::Left }),
        TextAlignLastValue::End => Some(if is_rtl { TextAlign::Left } else { TextAlign::Right }),
        // 刀 k38374：match-parent 布局面同 Auto 回落（跟随 text-align 末行行为）
        // ——语料零 layout 断言（插值/computed 页仅 gCS echo 面）；父级联取值
        // 语义需父 style 链，gCS/echo 面保枚举串即可。
        // FIXME: css-text-3 §6.2 match-parent 父 text-align 解析未实现。
        TextAlignLastValue::MatchParent => None,
    }
}

/// R4213（CSS Text 4）：解析 text-group-align → IFC 组对齐枚举。
/// `start`/`end` 方向感知（同 resolve_text_align 的映射——LTR: start=Left/end=Right，
/// RTL 反之）。
pub fn resolve_text_group_align(style: Option<&ComputedStyle>) -> TextGroupAlign {
    use zero_style_system::property::{DirectionValue, TextGroupAlignValue};
    let Some(s) = style else {
        return TextGroupAlign::None;
    };
    let is_rtl = matches!(s.direction, DirectionValue::Rtl);
    match s.text_group_align {
        TextGroupAlignValue::None => TextGroupAlign::None,
        TextGroupAlignValue::Left => TextGroupAlign::Left,
        TextGroupAlignValue::Right => TextGroupAlign::Right,
        TextGroupAlignValue::Center => TextGroupAlign::Center,
        TextGroupAlignValue::Start => {
            if is_rtl {
                TextGroupAlign::Right
            } else {
                TextGroupAlign::Left
            }
        }
        TextGroupAlignValue::End => {
            if is_rtl {
                TextGroupAlign::Left
            } else {
                TextGroupAlign::Right
            }
        }
    }
}

/// 从 ComputedStyle 读取 word-break + line-break 并转换为 IFC 的 `WordBreakMode`。
///
/// `word-break: break-all/keep-all` 直接映射；`line-break: anywhere` 覆盖为 BreakAll 近似
///（CSS Text 3 §5.3：anywhere 在每个排版字符处创建换行机会，覆盖禁则；ZW 复用 BreakAll 逐字符
/// 断行近似，对 width:1ch/窄容器产出与 anywhere 一致逐字换行）。strict/loose/normal/auto 涉及
/// CJK 标点禁则，当前不实现（按 normal 默认行为）。
///
/// Path A（`compute_final_inline_layouts`）与 Path B（paint）此逻辑字节一致，提取为共享 resolver
/// 消除两份内联重复 match（R2191，同 R2187/R2188 DRY 谱系）。
pub fn resolve_word_break_mode(style: &ComputedStyle) -> WordBreakMode {
    use zero_style_system::property::types::{LineBreakValue, WordBreakValue};
    let mode = match &style.word_break {
        WordBreakValue::BreakAll => WordBreakMode::BreakAll,
        WordBreakValue::KeepAll => WordBreakMode::KeepAll,
        _ => WordBreakMode::Normal,
    };
    if matches!(style.line_break, LineBreakValue::Anywhere) {
        WordBreakMode::BreakAll
    } else {
        mode
    }
}

/// 构建「文本节点 → 父元素」override map（IFC Path A/B 共享，R2189）。
///
/// 把 `LayoutBox.text_node_*` HashMap（键 = 文本节点 NodeId）重映射为「父元素 NodeId → 值」，
/// 仅保留文本节点片段——`text_node_*` 混入了内联元素片段（如 `<img>`，font_size=0、height=96），
/// 它们与文本片段共享同一父元素，直接 collect 时 last-write-wins，结果随 HashMap 迭代顺序
///（每进程随机）变化 → 渲染非确定性；过滤为纯文本节点后结果确定。
///
/// Path A（`compute_final_inline_layouts` stored IFC）与 Path B（paint 重跑 IFC）此逻辑字节一致，
/// 提取为共享 helper 消除 7 处重复（同 R2187/R2188 text-align / text-indent DRY 谱系）。
/// 注：Path B 的 `is_ahem`（multicol flatten 元素自键 else 分支）与 `text_transforms`（None 过滤）
/// 逻辑不同，未走此 helper，仍各自内联。
pub fn build_text_parent_override_map<T: Copy>(doc: &Document, source: &NodeIdMap<T>) -> NodeIdMap<T> {
    source
        .iter()
        .filter_map(|(&tn, &v)| {
            if !matches!(doc.get(tn).map(|n| &n.kind), Some(NodeKind::Text(_))) {
                return None;
            }
            doc.parent_node(tn).map(|pid| (pid, v))
        })
        .collect()
}

/// R645：从 ComputedStyle 读取 white-space，返回 IFC 测量所需的 `no_wrap`。
///
/// `measure_text_content` / `remeasure_*` 测量函数此前构造 IFC 时未传 white-space（no_wrap 恒
/// false），致 pre/nowrap 容器在**测量高度**时被错误换行（box content_height 偏大）。该 bug
/// 长期被「单 token 无法换行」掩盖；R645 SEA 词典分词文字的 per-char fallback breaking 使每个
/// 字符成为独立断行点，暴露了 pre 容器被测成多行（line-breaking-024/026/027 mismatch test/ref
/// 同错→0.00%）。
///
/// **仅传 `no_wrap`，不传 `preserve_whitespace`**：preserve 会改变 pre-wrap 空白折叠行为，实测致
/// letter-spacing-201（pre-wrap + 多空格）测量行断变化而回归。no_wrap 是修 pre/nowrap 容器「测量
/// 时不换行」的最小充分条件；preserve 仅影响空白折叠，对 box 高度测量非必要，故测量路径保持
/// preserve=false（与历史行为一致），空白保真由 paint 路径（text.rs:737）负责。
pub(crate) fn resolve_no_wrap_for_ifc_measure(style: Option<&ComputedStyle>) -> bool {
    use zero_style_system::property::types::{TextWrapComputedValue, WhiteSpaceValue};
    // R5308：CSS Text 4 text-wrap: nowrap 与 white-space:nowrap 同效禁止行内换行
    //（镜像 compute_final_inline_layouts 主配置与 paint Path B 的 Nowrap 覆盖）——
    // 测量期不 suppress 时盒高按换行形计算，text-wrap-nowrap-001 渲染与 mis-ref
    // 同形。仅单向加严（见主配置处注释）。
    // https://drafts.csswg.org/css-text-4/#text-wrap
    style.is_some_and(|s| {
        matches!(s.text_wrap, TextWrapComputedValue::Nowrap)
            || matches!(s.white_space, WhiteSpaceValue::Pre | WhiteSpaceValue::Nowrap)
    })
}

/// R5325（css-text-4 §text-wrap-balance）：remeasure 路径的 balance 注入口——镜像
/// compute_final_inline_layouts 主配置。remeasure 重建 IFC 的行形状是 paint 消费的
/// 最终几何，不注入时 balance 段在 remeasure 期回退贪心、覆盖主路径断点。
pub(crate) fn resolve_balance_for_ifc(style: Option<&ComputedStyle>) -> bool {
    style.is_some_and(|s| {
        matches!(
            s.text_wrap,
            zero_style_system::property::types::TextWrapComputedValue::Balance
        )
    })
}

/// R1935：measure 期是否保留空白序列（pre/pre-wrap）。镜像 `resolve_no_wrap_for_ifc_measure`。
///
/// R645 仅传 no_wrap 不传 preserve（letter-spacing-201 pre-wrap 多空格回归），但 binary-search
///（R1935）实证 `<pre>` 容器（white-space-pre-001）因 measure 不传 preserve 被测成 1 行
///（content \n 被折叠，应 5 行）→ box 高度错。本函数让 measure 期也保留 pre/pre-wrap 空白，
/// 修 `<pre>`/pre-wrap 容器测量行数。kill-switch `ZW_MEASURE_PRESERVE=0` 关闭（恢复 R645 行为）。
pub(crate) fn resolve_preserve_for_ifc_measure(style: Option<&ComputedStyle>) -> bool {
    use zero_style_system::property::types::WhiteSpaceValue;
    // k38413：break-spaces 同 preserve 族（空白占宽非折叠，css-text-4 §white-space）
    // ——测量 IFC 不传 preserve 时纯空白 break-spaces 叶 collect 折叠丢宽（ws021
    // narrow/wide 纯空白案 got 0 应 10/20）。kill-switch
    // `ZW_WS_BREAKSPACES_MEASURE_PRESERVE=0`（default-on）回退（与
    // has_preserved_ws_text 同名开关双门同关）。
    static BREAKSPACES_MEASURE: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_WS_BREAKSPACES_MEASURE_PRESERVE").as_deref() != Ok("0"));
    let ws = style.map(|s| &s.white_space).unwrap_or(&WhiteSpaceValue::Normal);
    matches!(ws, WhiteSpaceValue::Pre | WhiteSpaceValue::PreWrap)
        || (*BREAKSPACES_MEASURE && matches!(ws, WhiteSpaceValue::BreakSpaces))
}

/// R1935：measure 期是否在 `\n` 处强制断行（pre-line，与 layout 派生一致）。
pub(crate) fn resolve_break_at_newline_for_ifc_measure(style: Option<&ComputedStyle>) -> bool {
    use zero_style_system::property::types::WhiteSpaceValue;
    matches!(
        style.map(|s| &s.white_space).unwrap_or(&WhiteSpaceValue::Normal),
        WhiteSpaceValue::PreLine
    )
}

/// 将 IFC 片段结果存储到 LayoutBox.inline_layout，供 paint 系统复用。
///
/// ⚠️ **死代码，保持不启用（R1526 调研定论）**：
/// - 存储职责已由 `compute_final_inline_layouts`（本文件 line 521）inline 实现
///   （line 933 `root.inline_layout = Some(lines)` + line 872 `store_font_sizes_from_ifc`），
///   wiring 本函数要么 redundant（存储已发生），要么无对应调用场景。
/// - broad-authoritative-storage 机制（paint 经 `use_stored` 复用 layout 行盒、不再重跑 IFC）
///   经 R1487 env-gate A/B 决定性证伪（normal-flow NET -7 revert）：layout 行断用
///   `estimate_char_width` 与 chromium 分歧**大于** paint Path B 的 fontdue 重跑，故强制
///   paint 复用 layout 结果**更差**而非更好。narrow ascent/baseline override 变体亦
///   net-negative（R1194 / R1206 NET -22 / R1208）。
///
/// 旧 TODO「基线计算修复后启用」hereby 作废——勿再以 wiring 本函数为 Phase A lever。
#[allow(dead_code)]
pub(crate) fn store_inline_layout_results(
    inline_ctx: &crate::inline::InlineFormattingContext,
    box_node: &mut LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    if !inline_ctx.lines.is_empty() {
        let container_width = box_node.content_width;
        let stored: Vec<crate::types::InlineLayoutLine> = inline_ctx
            .lines
            .iter()
            .map(|line| crate::types::InlineLayoutLine {
                y: line.y,
                height: line.height,
                baseline_y: line.baseline_y,
                ascent: line.ascent,
                descent: line.descent,
                fragments: line
                    .runs
                    .iter()
                    .map(|frag| {
                        let is_ahem = box_node.node_id.is_some_and(|id| {
                            styles
                                .get(&id)
                                .is_some_and(|s| s.font_family.iter().any(|family| family == "Ahem"))
                        });
                        crate::types::InlineLayoutFragment {
                            x: frag.x,
                            y: frag.y,
                            width: frag.width,
                            height: frag.height,
                            font_size: frag.font_size,
                            is_ahem,
                            is_ahem_font: frag.is_ahem,
                            text: frag.text.clone(),
                            source: frag.source.clone(),
                            letter_spacing: frag.letter_spacing,
                            node_id: Some(frag.node_id),
                            // R816 Phase 1：片段基线 = 行基线（baseline 对齐片段）。
                            baseline_y: line.baseline_y,
                        }
                    })
                    .collect(),
            })
            .collect();
        box_node.inline_layout = Some(stored);
        box_node.inline_layout_width = container_width;
    }
}

/// R900：env `MULTICOL_COLUMN_FRAG` 门控——为 inline-only `column-fill:auto` + 明确高度
/// multicol 容器按列宽重排 IFC、`fragment_lines_into_columns_overflow` 分布行盒到列（溢出时
/// 创建溢出列，R1429）、重定位后存入 `inline_layout`，使 paint `use_stored` 按列渲染。
///
/// 返回 `true` 表示已存储列分布行盒（调用方早返回）；`false` 表示非目标结构（调用方走默认路径）。
///
/// 目标结构（R897/R900 实证真缺口）：单层 multicol + `column-fill:auto` + 明确高度 + 无 block 子
/// （直接 inline 文本）。当前 ZW 把此类容器渲染为**单个全宽列**（multicol.rs 仅处理 block 子，
/// inline 内容从不分布到列）——`multicol-fill-auto-001` self-source 9.41% 真失败。
fn store_inline_multicol_columns(
    root: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: InlineFontContext<'_>,
) -> bool {
    use crate::inline::{
        ColumnFillMode, ColumnFragmentationContext, InlineFormattingContext, fragment_lines_into_columns_overflow,
    };

    let node_id = match root.node_id {
        Some(id) => id,
        None => return false,
    };
    let style = match styles.get(&node_id) {
        Some(s) => s,
        None => return false,
    };
    // column-fill:auto 或 balance + 列数≥2。
    // R1423：balance 也进入本函数以填充 text_node_is_ahem 等（paint 侧重跑 IFC 需要），
    // 但不为 balance 存列分布——paint 对 balance 用自己的 multicol_info 重跑（use_stored=false），
    // 存了也被忽略，且 R902/R1422 证 balance 存列布局 net-negative。仅 auto 存列分布。
    let info = match crate::multicol::compute_column_info(style, root.content_width) {
        Some(i) if i.count >= 2 => i,
        _ => return false,
    };
    // inline-only：无 in-flow block-level 子（block 子走 multicol.rs assign_children 路径）
    let has_block_child = root
        .children
        .iter()
        .any(|c| c.is_block_level && !c.is_absolute && !c.is_fixed);
    if has_block_child {
        return false;
    }
    // 列宽重排 IFC（目标案为简单文本；复杂 override 留后续扩展）
    let mut col_ctx = configure_inline_fonts(InlineFormattingContext::new(info.column_width), inline_fonts, false);
    col_ctx.layout(doc, node_id, styles);
    if col_ctx.lines.is_empty() {
        return false;
    }
    // R1423：填充 text_node_is_ahem / font_sizes / letter_spacing / line_heights 等度量，
    // 供 paint 侧重跑 IFC（balance 模式 multicol_info 路径，use_stored=false）获得正确字体
    // 度量。此前 multicol 早返回跳过 store_font_sizes_from_ifc → text_node_is_ahem 空 →
    // paint IFC is_ahem=false（Ahem 'x' 估 11px 应 20px）→ 列宽下少换行 → 列欠填
    // （multicol-columns-001 仅渲染 42% 文本，22 行应 44）。auto 模式 use_stored=true
    // 走存布局路径，本填充对其无影响（无消耗）。
    store_font_sizes_from_ifc(&col_ctx, root, doc, styles);
    // 列高预算：明确 height 优先，否则 max-height（嵌套分支与 auto 分支共用；R905）。
    let height_budget = resolve_definite_real_length(&style.height, style);
    let max_height_budget = resolve_definite_real_length(&style.max_height, style);
    // R5572：嵌套 multicol 子被外层**多片段切片**（column_span_offsets.len() > 1＝外层
    // assign_children_to_columns_with_breaking 已按 fragmentainer 高把本盒拆片）——行填充
    // 分布：以首个 cso 片段的 col_h（外层 fragmentainer 高）为每列预算，顺序填 info.count
    // 列，整行填满后换行（y 累进 row×frag_h、列回 0）。paint 消费端 shift+clip 循环
    //（painter/mod.rs cso 循环）天然把子盒局部窗 [k×frag_h,(k+1)×frag_h) 映射到第 k 片，
    // 行累积 y 即被逐片取窗（css-multicol-1 nested fragmentation，multicol-breaking-001
    // ref 形：外列高 100＝内层行高，子列 86+16+86 填 188 列宽）。单片段整放（len==1）
    // 不入此臂（nested-005/011 等已校准形态维持既有行为）。fill 模式在碎片化语境下
    // 语义合并（fixed 高 fragmentainer 内 balance 内层同样行填——001/003 ref 像素恒等）。
    // definite 高度容器 content_height 不改（外层切片与背景依赖样式值），内容范围存
    // extent hints 供 paint 钳 column-rule 与判空片段；auto 高容器按
    // R905 口径以范围修正 content_height（006：row0 100＋row1 80＝180）。kill-switch
    // `ZW_NESTED_MC_ROWFILL=0`。
    let nested_frag_h = if crate::env_cache::default_on("ZW_NESTED_MC_ROWFILL") {
        (root.column_span_offsets.len() > 1)
            .then(|| root.column_span_offsets[0].5)
            .filter(|h| *h > 0.5)
    } else {
        None
    };
    if let Some(frag_h) = nested_frag_h {
        let line_heights: Vec<f32> = col_ctx.lines.iter().map(|l| l.height).collect();
        // R5573：box-decoration-break:clone 在每个片段重复盒装饰（css-break-3 §4.1
        // break-decoration）——行内容预算 = 片段高 − 克隆的垂直 border（004 形：外列
        // 高 125、border-bottom 25 → 预算 100）；行推进仍按片段高（行 y=k×slice），
        // 克隆 border 带落每行底部。非 clone 恒等（budget=slice）。
        let (clone_border_top, clone_border_bottom) =
            if style.box_decoration_break == zero_style_system::BoxDecorationBreakValue::Clone {
                let bw = |w: &LengthValue, s: &zero_style_system::property::types::BorderStyleValue| -> f32 {
                    match s {
                        zero_style_system::property::types::BorderStyleValue::None
                        | zero_style_system::property::types::BorderStyleValue::Hidden => 0.0,
                        _ => resolve_definite_real_length(w, style).unwrap_or(0.0),
                    }
                };
                (
                    bw(&style.border_top_width, &style.border_top_style),
                    bw(&style.border_bottom_width, &style.border_bottom_style),
                )
            } else {
                (0.0, 0.0)
            };
        let row_budget = (frag_h - clone_border_top - clone_border_bottom).max(0.0);
        // (line_idx, col_in_row)。pass1 顺序填列：当前列余量不足整行推进（整行不裁断，
        // 列高 respected——同 auto 路径口径），行满换行。
        struct Place {
            row: usize,
            col: usize,
        }
        let mut places: Vec<Place> = Vec::with_capacity(line_heights.len());
        let mut col_fill = vec![0.0f32; info.count];
        let (mut row, mut col) = (0usize, 0usize);
        for lh in &line_heights {
            if col_fill[col] + lh > row_budget + 0.5 && col_fill[col] > 0.0 {
                col += 1;
                if col >= info.count {
                    col = 0;
                    row += 1;
                    col_fill.iter_mut().for_each(|v| *v = 0.0);
                }
            }
            places.push(Place { row, col });
            col_fill[col] += lh;
        }
        // pass2 残行均衡（css-multicol §3.3 column 均衡语义在碎片化残行的延续）：
        // 顺序填列把残行挤满首选列（001/006 残行 7 行 → 5+2），chromium ref 为跨列
        // 均衡 4+3（per=ceil(L/count)）。仅多行形态的末行重分布（单行容器不入，
        // 保守口径），非末行已满恒等。
        let last_row = places.last().map(|p| p.row).unwrap_or(0);
        let last_start = places.iter().position(|p| p.row == last_row).unwrap_or(places.len());
        let last_count = places.len() - last_start;
        if last_start > 0 && last_count > 0 {
            let per = last_count.div_ceil(info.count);
            for (k, place) in places[last_start..].iter_mut().enumerate() {
                place.col = k / per;
            }
        }
        // pass3 y 定位：按 (row,col) 累计填充高（行界重置 col_fill——行间互不累计）。
        let mut stored: Vec<crate::types::InlineLayoutLine> = Vec::new();
        let mut extent = 0.0f32;
        let mut current_row = usize::MAX;
        let is_ahem_container = style
            .font_family
            .iter()
            .any(|f| f.trim_matches('"').eq_ignore_ascii_case("Ahem"));
        for (li, place) in places.iter().enumerate() {
            if place.row != current_row {
                current_row = place.row;
                col_fill.iter_mut().for_each(|v| *v = 0.0);
            }
            let y_in_col = col_fill[place.col];
            let y = place.row as f32 * frag_h + clone_border_top + y_in_col;
            let line = &col_ctx.lines[li];
            let col_x_offset = place.col as f32 * (info.column_width + info.gap);
            stored.push(crate::types::InlineLayoutLine {
                y,
                height: line.height,
                baseline_y: line.baseline_y,
                ascent: line.ascent,
                descent: line.descent,
                fragments: line
                    .runs
                    .iter()
                    .map(|frag| crate::types::InlineLayoutFragment {
                        x: frag.x + col_x_offset,
                        y: frag.y,
                        width: frag.width,
                        height: frag.height,
                        font_size: frag.font_size,
                        is_ahem: is_ahem_container,
                        is_ahem_font: frag.is_ahem,
                        text: frag.text.clone(),
                        source: frag.source.clone(),
                        letter_spacing: frag.letter_spacing,
                        node_id: Some(frag.node_id),
                        baseline_y: line.baseline_y,
                    })
                    .collect(),
            });
            col_fill[place.col] += line_heights[li];
            extent = extent.max(y + line_heights[li]);
        }
        if stored.is_empty() {
            return false;
        }
        let hints = root.multicol_extent_hints.get_or_insert_with(Box::default);
        hints.inline_rule_extent = Some(extent);
        hints.fragment_slice = frag_h;
        hints.row_budget = row_budget;
        // auto 高容器（height/max-height 均无指定）：content_height 来自全宽 IFC（单列
        // 堆叠，偏大），以行填充分布范围修正——外层已按陈旧值切片，多切的片段窗口越出
        // 内容/盒范围自然空白（无害），修正值供外层 rule 判空片段与容器高度链路。
        if height_budget.is_none() && max_height_budget.is_none() && (extent - root.content_height).abs() > 0.5 {
            let delta = extent - root.content_height;
            root.content_height = extent;
            root.height += delta;
        }
        root.inline_layout = Some(stored);
        root.inline_layout_width = root.content_width;
        return true;
    }
    // balance 模式：度量已填，不存列分布，让 paint 用正确度量重跑（avoid R902/R1422 回归）。
    if !info.sequential_fill {
        return false;
    }
    // auto 模式：列高预算 + 顺序填列 + 存列分布。
    // 列高预算：明确 height 优先，否则 max-height，最后回退 content_height。
    // R905：max-height 容器（height:auto）的 content_height 来自全宽 IFC（偏小，列更窄→更多行），
    // 须用 max-height 作 budget；分布后再修正容器高度。columnfill-auto-max-height-001：
    // max-height:100px 但 content_height=50（全宽 2 行），列宽（100px）下应为 4 行=100px。
    let (available_height, from_max_height) = match (height_budget, max_height_budget) {
        (Some(h), _) => (h, false),
        (None, Some(m)) => (m, true),
        (None, None) => (root.content_height, false),
    };
    if available_height <= 0.0 {
        return false;
    }
    // 分布行盒到列（整行不裁断，列高 respected）。R1429：用 overflow 变体——内容溢出
    // column-count 时创建溢出列（CSS Multicol §8.2：column-fill:auto + 定高 + 溢出 →
    // 溢出列在容器内容边外水平延伸，column-rule 在每个间隙绘制）。
    let ctx = ColumnFragmentationContext {
        col_count: info.count,
        col_width: info.column_width,
        col_gap: info.gap,
        available_height: Some(available_height),
        col_filled_heights: vec![0.0; info.count],
        fill_mode: ColumnFillMode::Auto,
    };
    let (assignments, total_col_count) = fragment_lines_into_columns_overflow(&col_ctx.lines, &ctx);
    if assignments.is_empty() {
        return false;
    }
    // 重定位存储：line.y = y_in_column（各列均从容器内容顶 0 起）；
    // 每个 fragment.x += col_idx × (col_width + gap)（横向偏移到对应列）。
    let is_ahem_container = style
        .font_family
        .iter()
        .any(|f| f.trim_matches('"').eq_ignore_ascii_case("Ahem"));
    let stored: Vec<crate::types::InlineLayoutLine> = assignments
        .iter()
        .map(|a| {
            let line = &col_ctx.lines[a.line_idx];
            let col_x_offset = a.column as f32 * (info.column_width + info.gap);
            crate::types::InlineLayoutLine {
                y: a.y_in_column,
                height: line.height,
                baseline_y: line.baseline_y,
                ascent: line.ascent,
                descent: line.descent,
                fragments: line
                    .runs
                    .iter()
                    .map(|frag| crate::types::InlineLayoutFragment {
                        x: frag.x + col_x_offset,
                        y: frag.y,
                        width: frag.width,
                        height: frag.height,
                        font_size: frag.font_size,
                        is_ahem: is_ahem_container,
                        is_ahem_font: frag.is_ahem,
                        text: frag.text.clone(),
                        source: frag.source.clone(),
                        letter_spacing: frag.letter_spacing,
                        node_id: Some(frag.node_id),
                        baseline_y: line.baseline_y,
                    })
                    .collect(),
            }
        })
        .collect();
    if stored.is_empty() {
        return false;
    }
    // R905：max-height 容器（height:auto）的 content_height 来自全宽 IFC（偏小），分布后须用
    // 最高列累计高度修正容器高度（否则下方行盒被容器高度裁剪不可见）。
    // R1429：col_heights 须按 total_col_count（含溢出列）开长，否则 a.column ≥ info.count 越界。
    if from_max_height {
        let mut col_heights = vec![0.0f32; total_col_count];
        for a in &assignments {
            let line_h = col_ctx.lines[a.line_idx].height;
            col_heights[a.column] = col_heights[a.column].max(a.y_in_column + line_h);
        }
        let tallest = col_heights.into_iter().fold(0.0f32, f32::max);
        if tallest > root.content_height {
            let delta = tallest - root.content_height;
            root.content_height = tallest;
            root.height += delta;
        }
    }
    // R1429：内容溢出 column-count → 存实际列数（含溢出列），供 paint_column_rules 在每个
    // 间隙（含溢出间隙）绘制 column-rule。仅溢出时置值（无溢出 None → paint 用 style count，零回归）。
    if total_col_count > info.count {
        root.multicol_extent_hints
            .get_or_insert_with(Box::default)
            .overflow_column_count = Some(total_col_count as u32);
    }
    root.inline_layout = Some(stored);
    // inline_layout_width = 容器内容宽（使 paint width_matches → use_stored=true，按列渲染）
    root.inline_layout_width = root.content_width;
    true
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct InlineVisualMetrics {
    padding_top: f32,
    padding_right: f32,
    padding_bottom: f32,
    padding_left: f32,
    border_top: f32,
    border_right: f32,
    border_bottom: f32,
    border_left: f32,
}

pub(crate) fn resolve_inline_visual_length(value: &LengthValue, font_size_px: f64) -> f32 {
    match value {
        LengthValue::Auto
        | LengthValue::Percentage(_)
        | LengthValue::MinContent
        | LengthValue::MaxContent
        | LengthValue::FitContent(_) => 0.0,
        other => zero_style_system::computed::resolve_length(other, font_size_px, None, None) as f32,
    }
}

pub(crate) fn extract_inline_visual_metrics(style: &ComputedStyle) -> InlineVisualMetrics {
    let font_size_px = zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None);
    // CSS §8.5.3：border-style 为 none/hidden 时该边 border-width 计算为 0
    //（与 converter border_lp 同一抑制语义）。computed border-width 初始 = medium(3px)，
    // 不抑制则 inline 子盒被写入幻影 3px 边框（R4007：ratio-only svg 盒 784×392 膨成
    // 790×398 @ y=-3，007-ref 双页错位 1.48%）。
    let border_w = |w: &LengthValue, s: &zero_style_system::property::types::BorderStyleValue| -> f32 {
        match s {
            zero_style_system::property::types::BorderStyleValue::None
            | zero_style_system::property::types::BorderStyleValue::Hidden => 0.0,
            _ => resolve_inline_visual_length(w, font_size_px),
        }
    };
    InlineVisualMetrics {
        padding_top: resolve_inline_visual_length(&style.padding_top, font_size_px),
        padding_right: resolve_inline_visual_length(&style.padding_right, font_size_px),
        padding_bottom: resolve_inline_visual_length(&style.padding_bottom, font_size_px),
        padding_left: resolve_inline_visual_length(&style.padding_left, font_size_px),
        border_top: border_w(&style.border_top_width, &style.border_top_style),
        border_right: border_w(&style.border_right_width, &style.border_right_style),
        border_bottom: border_w(&style.border_bottom_width, &style.border_bottom_style),
        border_left: border_w(&style.border_left_width, &style.border_left_style),
    }
}

/// 将 IFC 计算出的直接 inline 子元素几何写回 LayoutBox。
///
/// 两档：
/// - **空 inline 元素**（零宽 TextRun，单 fragment）：全几何重写（既有路径）——
///   paint 阶段使用更接近真实 inline box 的几何去绘制背景/边框，避免 taffy 将
///   inline 元素当作 block 后得到的零尺寸或错误尺寸。
/// - **含文本 inline 元素**（R4297）：行位重写为 CSS inline border-box 语义。
///   taffy 把 display:inline 子当 block 堆叠，LayoutBox 锚定容器流位（x=行首、
///   y=容器顶），真实行位仅在 IFC fragment 数据中——前驱 inline 兄弟
///   （`<i>AB</i><span>` 的 span x=行首覆盖「AB」）或折行到后继行（span y=容器顶）
///   时盒位系统性错误，背景 / backdrop-filter 区域（R4296 `ZW_INLINE_BLEED` 前提）、
///   R1442/R639 per-fragment 门控（inline_heights）、hit-test 随错。
///
/// R4297 文本路径重写口径（x/y/高 + 垂直盒字段；**宽只外扩不收缩**）：
/// - **y** = 首个匹配 fragment 所在行盒顶（line.y）− padding_top − border_top。
///   fragment y 是 baseline 对齐位（`run.y = baseline_y − run.height`，inline/mod.rs
///   valign pass）非行盒顶。
/// - **x** = fragment 并集最左 − margin/padding/border-left。首词 run.x 已含 IFC 前驱
///   推进与自身 margin/padding-left 前进（break_lines 先推进后落词）；IFC 水平推进不含
///   border-left（TextRun 无此字段），由 metrics 补。
/// - **高** = fragment 并集 + 垂直 padding/border（CSS border-box；并集跨行自然 >
///   1.5×fs → 与 R639/R1442 per-fragment 门控（同读 inline_heights，同轮改存 content
///   域）一致联动，padded/multi-line span 由 fragment 路径按行绘）。
/// - **宽** = max(并集宽, taffy 宽)。IFC 对空 inline 元素的推进不完整（r4134：
///   `A <span pad-left:64></span>B` 的 spacer 64px 未入 run 推进，并集 21.6 < taffy 64；
///   taffy/intrinsic 宽经 R4134 frame 贡献更接近真值）；外扩场景（bidi 折行 /
///   white-space / target-text 族）并集 ≥ taffy 才生效。
///
/// 收窄门（仅文本路径）：①水平书写模式（垂直模式 `line.y` 是列 x，轴语义不同，
/// R1456）；②容器无块级 in-flow 子——混排容器 IFC 只测 inline 序列，fragment y
/// 不含块级子占据的流高，写回会上移（R4108 view-box 同域教训）；③非 relative 子
/// （相对 inset 已烘焙进盒位，覆写会丢弃）；④非替换元素——其 fragment 可能是 collect
/// 扁平化的**子树文本**（如 `<svg><style>` 的 CSS 源码文本，css-e-notation 实证），
/// 几何归 R4149-R4151/R4288-R4290 replaced 域；空文本原子 fragment 仍走既有全几何
/// R4469：vertical 容器原子 inline-level 子的 central baseline 偏移表（注入
/// `with_vertical_central_baselines`，语义见 IFC 字段文档）。
///
/// 偏移 = 自子盒 **block-start border 边**沿块轴到其中央基线：
/// - inline-table：block-start frame + 首个块轴堆叠子的块轴 extent/2（CSS2 §17.5.2.2
///   表基线 = 首行基线；vertical-rl 首行贴右缘，偏移自然落在右起）；
/// - inline-block：块轴 extent − block-end frame − 末个块轴堆叠子 extent/2（CSS2
///   §10.8.1 基线 = 末行盒基线）；
/// - 其余（replaced/inline-flex/inline-grid）：extent/2（盒中心）。
///
/// 「块轴堆叠子」= 流内非 inline 级子（block 级 + table-internal；row 在 extract 的
/// is_block_level 名单外，按 display 判）。无此类子（纯 inline 内容）回退盒中心。
pub(crate) fn collect_vertical_central_baselines(
    box_node: &LayoutBox,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> HashMap<NodeId, f32> {
    use zero_css_parser::values::DisplayValue;
    let mut map: HashMap<NodeId, f32> = HashMap::new();
    let vertical_rtl = matches!(box_node.writing_mode, WritingModeValue::VerticalRl);
    for c in &box_node.children {
        let Some(id) = c.node_id else { continue };
        let Some(style) = styles.get(&id) else { continue };
        if !matches!(
            style.display,
            DisplayValue::InlineBlock | DisplayValue::InlineTable | DisplayValue::InlineFlex | DisplayValue::InlineGrid
        ) {
            continue;
        }
        let (bs_frame, be_frame) = if vertical_rtl {
            (c.border_right + c.padding_right, c.border_left + c.padding_left)
        } else {
            (c.border_left + c.padding_left, c.border_right + c.padding_right)
        };
        // 块轴堆叠子（流内非 inline 级），按 DOM 序——vrl 下首子贴 block-start。
        let stacked: Vec<f32> = c
            .children
            .iter()
            .filter(|g| {
                if g.is_absolute || g.is_fixed || !matches!(g.float, FloatValue::None) {
                    return false;
                }
                g.node_id
                    .and_then(|gid| styles.get(&gid))
                    .map(|s| {
                        !matches!(
                            s.display,
                            DisplayValue::Inline
                                | DisplayValue::InlineBlock
                                | DisplayValue::InlineFlex
                                | DisplayValue::InlineGrid
                                | DisplayValue::InlineTable
                        )
                    })
                    .unwrap_or(g.is_block_level)
            })
            .map(|g| g.width.max(0.0))
            .collect();
        let b = match style.display {
            DisplayValue::InlineTable => bs_frame + stacked.first().copied().unwrap_or(c.width) / 2.0,
            DisplayValue::InlineBlock => c.width - be_frame - stacked.last().copied().unwrap_or(c.width) / 2.0,
            _ => c.width / 2.0,
        };
        map.insert(id, b.max(0.0).min(c.width.max(0.0)));
    }
    map
}

/// R5232：行内归因节点 → 其 IFC 内 inline 祖先链（自内向外，截至容器直接子 inline）。
///
/// collect 面的祖先吸收（R4300c 纯文本壳折回归因外层）与 R5177 color 分歧独立归因
/// 组合下，文本 fragment 的归因节点 ≠ 其全部布局 inline 祖先——外层 inline 盒自身
/// 名下 fragments 可能不含子孙内容首缘（position-relative-033-ref 实证）。仅遍历
/// 本 IFC 行内流（inline 元素与文本节点；原子/块级子树属其他 IFC，不入链）。
/// 供 [`sync_inline_child_boxes_from_ifc_with_ancestors`] 把盒 x 收紧到子孙首缘。
pub(crate) fn build_inline_owner_ancestor_map(
    doc: &Document,
    container_id: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> HashMap<NodeId, Vec<NodeId>> {
    fn walk(
        doc: &Document,
        id: NodeId,
        chain: &mut Vec<NodeId>,
        styles: &HashMap<NodeId, ComputedStyle>,
        map: &mut HashMap<NodeId, Vec<NodeId>>,
    ) {
        let Some(node) = doc.get(id) else { return };
        match &node.kind {
            zero_dom::NodeKind::Text(_) => {
                // walk 的 chain 是 push 序（外→内）；消费端按「自内向外」逐段扣减——
                // 此处反转。
                if !chain.is_empty() {
                    map.insert(id, chain.iter().rev().copied().collect());
                }
            }
            zero_dom::NodeKind::Element(_) => {
                let is_inline = styles
                    .get(&id)
                    .is_some_and(|s| matches!(s.display, DisplayValue::Inline));
                if is_inline {
                    chain.push(id);
                    // R5177 color 分歧独立归因的元素自身也是 owner（fragment 归因
                    // 元素 id）——其祖先链 = 已 push 链去掉自身后反转（自内向外）。
                    map.insert(id, chain[..chain.len() - 1].iter().rev().copied().collect());
                }
                for child in doc.child_nodes(id) {
                    walk(doc, child, chain, styles, map);
                }
                if is_inline {
                    chain.pop();
                }
            }
            _ => {}
        }
    }
    let mut map: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
    let mut chain = Vec::new();
    for child in doc.child_nodes(container_id) {
        walk(doc, child, &mut chain, styles, &mut map);
    }
    map
}

/// R5250：relative inset 水平/垂直分量 px 解析。over-constrained 时 left 胜 right、
/// top 胜 bottom（R716 惯例，rtl 镜像未实现 FIXME）；Px 直取，Percent 水平对包含块
/// content 宽解析（`cb_width` None 时 0），Em/Rem 等其余走 `resolve_length`（元素自身
/// font_size 上下文，033 的 -6em@20px = -120px）。Auto 与垂直百分比 → 0
///（FIXME：top/bottom 百分比按包含块高度解析，高度未传入）。
fn inline_relative_inset_px(style: &ComputedStyle, cb_width: Option<f32>) -> (f32, f32) {
    let resolve = |v: &LengthValue, negate: bool, horizontal: bool| -> f32 {
        let m = match v {
            LengthValue::Px(p) => *p as f32,
            LengthValue::Percentage(p) if horizontal => ((*p / 100.0) * f64::from(cb_width.unwrap_or(0.0))) as f32,
            LengthValue::Percentage(_) | LengthValue::Auto => 0.0,
            other => {
                let fs = zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None);
                zero_style_system::computed::resolve_length(other, fs, None, None) as f32
            }
        };
        if negate { -m } else { m }
    };
    let dx = match &style.left {
        LengthValue::Auto => match &style.right {
            LengthValue::Auto => 0.0,
            v => resolve(v, true, true),
        },
        v => resolve(v, false, true),
    };
    let dy = match &style.top {
        LengthValue::Auto => match &style.bottom {
            LengthValue::Auto => 0.0,
            v => resolve(v, true, false),
        },
        v => resolve(v, false, false),
    };
    (dx, dy)
}

/// R5250（CSS2 §9.3.2）：本容器 IFC 内各归因节点的 relative inset 视觉位移
/// `(dx, dy)` 映射。纯 inline 非替换盒无 taffy 节点，其行内流中 relative inline 子的
/// inset 无人施加（见 [`RELPOS_INLINE_SHIFT_ON`]）——compute_final 以真实 styles 构建
/// 本表存盒（`inline_relpos_shifts`），stored IFC 映射与 paint Path B（空 styles 重跑，
/// 无 styles 可判）据表平移 fragment。**容器自身不入表**（其 inset 随盒由
/// taffy/apply_relative_offsets 施加，入表即双计）；S = 节点与容器之间严格祖先的
/// relative inset 累计，`map[e] = S + inset(e)`——文本 run 归因元素自身（collect_items
/// R4382 契约），共享元素键。仅递归 display:inline 流内非替换子——block/atomic/
/// replaced/float/OOF 子树属其他 IFC 或 taffy 面，位移各由既有路径施加。水平 only
///（竖排块轴流行进语义不同，暂不启用）。
pub(crate) fn build_inline_relpos_shift_map(
    doc: &Document,
    container_id: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
    cb_width: f32,
) -> NodeIdMap<(f32, f32)> {
    fn walk(
        doc: &Document,
        id: NodeId,
        shift: (f32, f32),
        styles: &HashMap<NodeId, ComputedStyle>,
        cb_width: f32,
        map: &mut NodeIdMap<(f32, f32)>,
    ) {
        let Some(style) = styles.get(&id) else { return };
        if !matches!(style.display, DisplayValue::Inline)
            || !matches!(style.float, FloatValue::None)
            || matches!(style.position, PositionValue::Absolute | PositionValue::Fixed)
            || crate::inline_block_split::is_replaced_element(&id, doc)
        {
            return;
        }
        let own = inline_relative_inset_px(style, Some(cb_width));
        let total = (shift.0 + own.0, shift.1 + own.1);
        // 零位移不记，消费端免查（Ahem 外层无 inset 的 032/033 形态 map 仅含真位移节点）。
        if total.0 != 0.0 || total.1 != 0.0 {
            map.insert(id, total);
        }
        for child in doc.child_nodes(id) {
            walk(doc, child, total, styles, cb_width, map);
        }
    }
    let mut map = NodeIdMap::default();
    for child in doc.child_nodes(container_id) {
        walk(doc, child, (0.0, 0.0), styles, cb_width, &mut map);
    }
    map
}

/// 重写路径（行为不变）。kill-switch `ZW_INLINE_FRAG_POS=0`（LazyLock 构造期单读，
/// R3858 热路径零 env 查询教训）。
///
/// 实现（R4297 性能重构）：对 IFC 行盒做**单遍聚合**（node_id → 首 fragment + 并集
/// bbox + 计数），文本路径与既有空 inline 路径共用。旧实现经
/// `all_fragments_with_line_y()` 全量 clone fragment 文本串（逐容器热路径分配，
/// bench first_paint +35% 实证后重构）——直接遍历 `lines`/`runs` 零 clone；y 合成与
/// 该函数同口径（水平 run.y + line.y；垂直仅 run.y，R1456）。
///
/// R5232：盒 x 由「自身名下 fragments min_x 推导」收紧为 min(自身推导, 子孙内容
/// 首缘推导)——`owner_ancestors` = [`build_inline_owner_ancestor_map`] 产物；传空
/// 映射 = 维持自身推导（R5232 前行为，供单测/诊断）。
/// 刀k529 slice2（CSS2 §9.2.2 atomic inline-level）：盒树构造把 InlineFlex/
/// InlineGrid/InlineTable 一并标 `is_block_level`（engine.rs 布局容器路由需要），
/// 但未浮动时它们是行内流参与者（atomic inline-level，与 inline-block 同域）。
/// R5215 混排门/纯 inline 容器判定的「阻断子」判据须按样式 display 修正，否则含
/// inline-grid/flex/table 直接子的容器被误判混排而跳过全部行位同步
///（baseline-alignment-and-overflow ref cell 实证：fake-input-text 滞留 taffy
/// 块堆叠位，span 独占 strut 行 offsetTop 0）。浮动子不在此列——块化语义
///（CSS2 §9.5 float blockification）由各调用点的 float 臂自管。
fn nonfloated_atomic_inline_child(c: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    matches!(c.float, FloatValue::None)
        && c.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
            matches!(
                s.display,
                DisplayValue::InlineFlex | DisplayValue::InlineGrid | DisplayValue::InlineTable
            )
        })
}

/// R5215 门/纯 inline 容器判定的混排阻断判据：块级流内子（浮动子按 CSS2 §9.5
/// 块化语义计阻断；未浮动的 atomic inline-level 子按上函数豁免）。
fn mixing_block_child(c: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    c.is_block_level && !c.is_absolute && !c.is_fixed && !nonfloated_atomic_inline_child(c, styles)
}

pub(crate) fn sync_inline_child_boxes_from_ifc_with_ancestors(
    box_node: &mut LayoutBox,
    inline_ctx: &InlineFormattingContext,
    styles: &HashMap<NodeId, ComputedStyle>,
    owner_ancestors: &HashMap<NodeId, Vec<NodeId>>,
    doc: &Document,
) {
    static FRAG_POS_ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_INLINE_FRAG_POS").as_deref() != Ok("0"));
    let frag_pos_on = *FRAG_POS_ON;
    let content_area_dormant_on = *CONTENT_AREA_DORMANT_ON;
    let pure_inline_container = !box_node.children.iter().any(|c| mixing_block_child(c, styles));

    struct FragAgg {
        line_y: f32,
        line_baseline_y: f32,
        first_x: f32,
        first_y: f32,
        /// slice16：首片段高（= run 行盒高）。元素自身基线（CSS2 §10.8.1 va 对齐后）
        /// = first_y + first_frag_h——va=baseline 时片段底被 `apply_vertical_alignment`
        /// 对齐行主基线，本式与 line_y + line_baseline_y 逐字节同值。
        first_frag_h: f32,
        first_w: f32,
        first_pl: f32,
        /// R5248：首 run 记账 margin（R4332 折入含 border advance）——x 式只扣**流内
        /// 实际落账**的 frame，折入落流与否 = `first_ml − raw_ml > 0` 检测。
        first_ml: f32,
        /// R5249：任一 fragment 非空（门信号）——element-first spacer（空文本首
        /// run）落槽后首 run 记账属 spacer，门不得按首 run 空文本误判整盒无内容。
        any_text: bool,
        count: u32,
        /// slice13：全部 fragment 是否同在一行（CJK 逐字分词/拉丁多词会把单行元素
        /// 拆成多 run——同线多 run 的 content area 并集仍等于单一 content area，
        /// Chrome 语义可锚；跨行才退 union 旧行为）。
        first_line_idx: usize,
        single_line: bool,
        min_x: f32,
        /// R5295：border-box 左缘口径 min_x（仅 x 写回消费）。首片段 x 记内容区
        /// 起点（pl 推进已落账），盒缘 = 非空首片段 x − 自身 pl；续行片段 pl 不再
        /// 落账（x 即盒缘）、空片段 x 本记盒缘（R5249），照原值收敛。宽度 union
        /// 与 R5232 祖先链消费下方内容缘 min_x，不消费本字段。
        min_box_x: f32,
        max_x: f32,
        min_y: f32,
        max_y: f32,
    }
    let mut aggs: HashMap<NodeId, FragAgg> = HashMap::new();
    let vertical = inline_ctx.vertical;
    for (line_idx, line) in inline_ctx.lines.iter().enumerate() {
        for run in &line.runs {
            let y = if vertical { run.y } else { run.y + line.y };
            // R-s1027a：R2156 虚拟包装自身文本 fragment bbox 记账（容器坐标，盒缘
            // 口径同 R5295 = x − 自身 pl；fragment 带参与终末合成回填的包装并集）。
            // run 归因两形：元素扁平 run 归元素 id（collect_flat_inline_children），
            // 容器直接文本子 run 归**文本节点 id**（NodeKind::Text 臂）——归一键 =
            // 元素 run 自身、文本 run 取父（最近 inline 元素，即归账目标）。vertical
            // 域不记（合成回填仅水平域，记账口径轴语义不同）；空白 run 不记（无
            // 几何贡献）。is_r2156_virtual_inline 含 BFS 下探——非 inline display
            // 先廉价预筛挡掉绝大多数 run。
            // OPTIMIZATION: skip 形态稀少，预筛后 BFS 只落在真实候选上。
            let frag_owner = match doc.get(run.node_id) {
                Some(n) if matches!(n.kind, NodeKind::Element(_)) => Some(run.node_id),
                _ => doc.parent_node(run.node_id),
            };
            if !vertical
                && !run.text.is_empty()
                && frag_owner
                    .and_then(|oid| styles.get(&oid))
                    .is_some_and(|s| matches!(s.display, DisplayValue::Inline))
                && frag_owner
                    .is_some_and(|oid| crate::engine::inline_wrapper_box::is_r2156_virtual_inline(oid, doc, styles))
                && let Some(oid) = frag_owner
            {
                let bx = run.x - run.padding_left;
                let entry = box_node
                    .virtual_wrapper_frag_bboxes
                    .get_or_insert_with(Default::default)
                    .entry(oid)
                    .or_insert((bx, y, bx + run.width, y + run.height));
                entry.0 = entry.0.min(bx);
                entry.1 = entry.1.min(y);
                entry.2 = entry.2.max(bx + run.width);
                entry.3 = entry.3.max(y + run.height);
            }
            // R5295：盒缘口径首建换算——非空首片段 x − 自身 pl，空片段 x 即盒缘。
            let first_box_x = if run.text.is_empty() {
                run.x
            } else {
                run.x - run.padding_left
            };
            let a = aggs.entry(run.node_id).or_insert(FragAgg {
                line_y: line.y,
                line_baseline_y: line.baseline_y,
                first_x: run.x,
                first_y: y,
                first_frag_h: run.height,
                first_w: run.width,
                first_pl: run.padding_left,
                first_ml: run.margin_left,
                any_text: !run.text.is_empty(),
                count: 0,
                first_line_idx: line_idx,
                single_line: true,
                min_x: run.x,
                min_box_x: first_box_x,
                max_x: run.x + run.width,
                min_y: y,
                max_y: y + run.height,
            });
            a.count += 1;
            if !run.text.is_empty() {
                a.any_text = true;
            }
            if a.first_line_idx != line_idx {
                a.single_line = false;
            }
            // R5295（CSS2 §8.4 inline box model）：更新行两个口径都用片段原值 x——
            // 盒缘换算（非空扣自身 padding_left）只发生在 min_box_x 首建处（walk 序
            // 首见 = run 首片段）；续行片段 x 不含 pl 推进（padding 只在 run 首缘落账
            // 一次）、空片段 x 本就记盒缘（R5249 口径），照原值收敛；内容缘 min_x
            // 语义不变（宽度 union 与祖先链消费方依赖）。
            a.min_x = a.min_x.min(run.x);
            a.min_box_x = a.min_box_x.min(run.x);
            a.max_x = a.max_x.max(run.x + run.width);
            a.min_y = a.min_y.min(y);
            a.max_y = a.max_y.max(y + run.height);
        }
    }

    // R5232：子孙内容首缘收紧表。CSS2 §9.2.1：inline 盒的内容含其全部子孙 inline 盒
    // 的 border 盒——盒 x 应 = 全部生成内容首缘 − 自身 (ml+pl+bl)。collect 面的祖先
    // 吸收（R4300c 纯文本壳折回归因外层）与 R5177 color 分歧独立归因组合下，文本
    // fragment 的归因节点 ≠ 全部布局 inline 祖先：外层盒名下 fragments 可能不含
    // 子孙首缘（position-relative-033-ref：外 span 名下仅 nbsp 段 x=128，推导盒
    // x=126，应 6 = 子孙 yellow-stripe 首缘 8 − 自身 bl 2）。此处按映射对每个祖先
    // 聚「以它为 inline 祖先」的 owner min_x 推导候选 x，主臂取 min 收紧（只收紧
    // 不放松；映射为空或 `ZW_INLINE_BOX_X_ANCESTORS=0` 时逐字节旧行为）。
    static X_ANCESTORS_ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_INLINE_BOX_X_ANCESTORS").as_deref() != Ok("0"));
    let mut min_inherited_x: HashMap<NodeId, f32> = HashMap::new();
    if frag_pos_on && *X_ANCESTORS_ON {
        for (owner, chain) in owner_ancestors {
            let Some(owner_agg) = aggs.get(owner) else {
                continue;
            };
            // 链自内向外（[最近 inline 祖先, …, 容器直接子]）。deducted = 已过的
            // 中间段 (ml+pl+bl) 累计：owner fragment x 是 owner 内容区起点（其自身
            // ml/pl/bl 已在行内推进时扣除），祖先盒起点 = 沿链逐段再扣该段 frame。
            let mut deducted = 0.0_f32;
            for anc in chain {
                // R5248：只扣**流内实际落账**的 frame——折入落流与否 = 自名首 run
                // ml − raw ml > 0（text-first 落流；R4332 bidi 控制符臂清零与
                // element-first 首槽被元素 run 消耗两态不落流，bidi-011 /
                // position-relative-033-ref 实证）。无自名 fragment 的段 fold 本无
                // 落点，pl 同理取首 fragment 记账（R5232 判例）。
                let anc_agg = aggs.get(anc);
                let anc_pl = anc_agg.map(|a| a.first_pl).unwrap_or(0.0);
                let anc_fold = anc_agg
                    .map(|a| {
                        let raw = styles
                            .get(anc)
                            .map(|s| InlineFormattingContext::resolve_inline_margin(&s.margin_left, s))
                            .unwrap_or(0.0);
                        (a.first_ml - raw).max(0.0)
                    })
                    .unwrap_or(0.0);
                let cand = owner_agg.min_x - deducted - anc_pl - anc_fold;
                let entry = min_inherited_x.entry(*anc).or_insert(f32::INFINITY);
                *entry = entry.min(cand);
                deducted += anc_pl + anc_fold;
            }
        }
    }

    for child in &mut box_node.children {
        if child.is_block_level || child.is_absolute || child.is_fixed {
            continue;
        }

        let Some(child_id) = child.node_id else {
            continue;
        };
        let Some(style) = styles.get(&child_id) else {
            continue;
        };
        if !matches!(style.display, DisplayValue::Inline) {
            continue;
        }
        // 纯块载体 split inline（`<a><img display:block></a>` 等只含块级子、
        // 无 inline 片段 / 文本的空 inline）由 R109 拆分产生的块级子布局驱动，
        // 不生成空行盒几何——空 TextRun 的 line-height 不得覆盖其块流外壳盒。
        // <https://www.w3.org/TR/CSS21/visuren.html#anonymous-block-level>
        if child.is_r109_split
            && child.fragment_node_ids.is_none()
            && !child.children.is_empty()
            && child
                .children
                .iter()
                .all(|c| c.is_block_level && !c.is_absolute && !c.is_fixed && c.fragment_node_ids.is_none())
        {
            continue;
        }
        let Some(agg) = aggs.get(&child_id) else {
            continue;
        };

        if agg.any_text {
            // slice13 挂账（信息级 i4）：排除面——vertical writing / 相对定位 / 含块级子
            // 容器（pure_inline_container=false）中的 inline 不进本分支，上报缺席
            //（gBCR 仍报行盒几何）。同类语义面未修未挂账，备查（R4384 轴邻接项）。
            if !child.is_replaced && frag_pos_on && pure_inline_container && !vertical && !child.is_relative {
                let metrics = extract_inline_visual_metrics(style);
                // R5248：盒 x = margin 盒 + raw ml = 流内内容首缘 − 流内落账 frame。
                // run.x 含流内推进（raw ml、pl、落流的折入 border advance——bidi-011
                // probe：ml 32/pl 32 → x = cursor+64 实证），旧式再减全量 ml 系对已在
                // 流内的 ml/折入双扣（multicol-rule-dashed-000 span border-left 段
                // 198 vs 208 实证）。折入落流与否 = `first_ml − raw ml`（text-first
                // 落流；R4332 bidi 控制符臂清零——bidi-011 test div 实证——与
                // element-first 首槽被元素 run 消耗——position-relative-033-ref 实证
                // ——两态不落流，此时 bl 悬在流外不扣）。宽度式（first_w + frame）
                // 本就无 ml，右缘随之对齐。
                let raw_ml = InlineFormattingContext::resolve_inline_margin(&style.margin_left, style);
                let fold_landed = (agg.first_ml - raw_ml).max(0.0);
                // R5249：首 run 为空文本（element-first spacer）时 fragment x 记
                // 推进前 border-box 缘（break_lines 空 inline 分支口径，不含 pl）。
                // R5295：min_box_x 已在聚合处逐片段换算盒缘（首片段扣、续行/空片段
                // 不扣），写回不再统一扣 first_pl——旧式对「跨行 padded 行内盒」把
                // 续行缘误扣首行 pl 得负偏 x。宽度 union 仍消费内容缘 min_x。
                child.x = agg.min_box_x - fold_landed;
                // R5232：子孙首缘候选更小（首内容属子孙）时收紧——只收紧不放松。
                if let Some(cand) = min_inherited_x.get(&child_id) {
                    child.x = child.x.min(*cand);
                }
                // R4379/R4383：inline 的盒垂直锚 = **primary 字体 content area 锚行基线**
                // （CSS2 §10.6.2：inline 非替换盒的 content area = 元素自身字体的
                // A+D——**与 line-height 无关**，半 leading 属行盒不属 inline 盒）。
                // R4379 版多加了 hl = (L−(A_p+D_p))/2 半 leading 项——在 004（normal
                // line-height = 字体自身 A+D，hl=0）上与 chromium probe 不可区分，
                // 但 content-height-001（line-height 200/30/normal 三行同 span）上
                // 盒随 L 膨胀/收缩成多边形（chromium 三 span 统一 [B−A_p, B+D_p]）。
                // R4383 去掉 hl：盒 = [baseline−A_p, baseline+D_p]。旧 `y = line.y`
                //（行盒顶）在行盒被回退度量撑开（R4374）后随 max-ascent 漂移、各
                // span 错位成多边形。跨行多片段仍走 union + R639/R4332
                // per-fragment 行盒顶锚路径（chromium slice 语义，slice13 挂账）。
                //
                // slice13 返修：入树锚定面（本 provider 臂）gate 恢复 count==1
                //（R4383 既有行为不动）——single_line 扩臂曾同样作用于本臂，使 dormant
                // webfont/enabled 的**单行多 run** inline 由 union 变锚定入树（r3773 型
                // 流记账风险面扩大）。扩臂仅作用于下方 dormant 常数臂（上报值不入树，
                // 无流记账风险）。本臂不受 ZW_INLINE_CONTENT_AREA 门控：kill-switch
                // 关断 = 两臂均逐字节旧行为（含本臂 count==1 锚定，minor-2 回退口径）。
                let provider_anchored = (agg.count == 1)
                    .then(|| {
                        let handle = inline_ctx.font_metric_provider.as_ref()?;
                        let (font_size, _) = crate::inline::resolve_font_metrics_with_provider(
                            Some(style),
                            inline_ctx.font_metric_provider.as_ref(),
                        );
                        // R4383：provider 真实行度量（enabled 路径 / webfont）锚定值
                        // **入布局树**（R4383 判例：enabled 模式布局/绘制已按 content
                        // area 校准，行为不变）。
                        let m = handle.line_metrics(&style.font_family, font_size)?;
                        let a = m.ascent;
                        let d = -m.descent;
                        // slice16：锚 y 与 dormant 常数臂同式取**元素自身基线**
                        //（CSS2 §10.8.1，见下臂注释）——va=baseline 时
                        // `apply_vertical_alignment` 把片段底对齐行主基线
                        //（run.y = baseline_y − run.height），own_baseline ≡ 行主基线，
                        // 本臂 R4383 判例行为逐字节不变；va≠baseline 时补上布局已施加
                        // 的位移（slice13 i1/slice15 va-middle ~7px 挂账在活体
                        // provider 臂复现，本行即活体修复面）。count==1 gate 不变。
                        // slice16 va 项同受 ZW_INLINE_CONTENT_AREA 门控：关断 = 本臂
                        // 逐字节回退 slice13 口径（行主基线锚），维持 minor-2 回退承诺。
                        let anchor_y = if content_area_dormant_on {
                            agg.first_y + agg.first_frag_h
                        } else {
                            agg.line_y + agg.line_baseline_y
                        };
                        Some((anchor_y - a, a + d, true))
                    })
                    .flatten();
                // slice13 dormant 常数臂（锚定值**只记录不上树**）：生产
                //（ZW_PERFONT_LINEHEIGHT 未激活）下 `FontMetricMap::line_metrics` 对
                // 系统字体返 None（dormant 只供 webfont，R4383 A/B 判例），旧代码直接
                // 回落行盒几何（y=行盒顶、h=行高并集）——Chrome 语义是 content area
                //（CSS2 §10.6.2：inline 非替换盒 content area = 元素主字体 A+D，与
                // line-height 无关；css-inline/CSS2 §10.8 line height calculations）。
                // 此处用引擎 dormant 自身常数合成 content area（与行盒 strut 同源：
                // ascent ratio 0.928/0.8（R990）+ descent = NORMAL/AHEM_LINE_HEIGHT_RATIO
                // − ascent（1.164−0.928=0.236 / 1.0−0.8=0.2）；line-height:normal
                // 时 content 高 = fs×1.164 = 旧行盒并集高，仅 y 由行盒顶收敛到基线锚
                //（半 leading≈0.082fs 内）。
                // 锚定用**元素自身基线**（CSS2 §10.8.1 vertical-align：元素基线按 va
                // 与行对齐后，content box = 自身基线 − ascent）。slice16 前=行主基线
                // `agg.line_baseline_y`，未计元素自身 va 偏移（slice13 信息级 i1/
                // slice15 va-middle 差 ~7px 挂账）。自身基线 = first_y + first_frag_h：
                // `apply_vertical_alignment` 把 va=baseline 的片段底对齐行主基线
                //（run.y = baseline_y − run.height），本式与旧行主基线锚**逐字节同值**；
                // va≠baseline 时恰好补上布局已施加的位移（sub/super ±0.3em、middle
                // 行盒居中、top/bottom 贴行盒缘）。va 放置公式本身的 Chrome 残差
                //（top/bottom 行盒缘语义、middle 父 x-height 语义）属 va 放置轴，
                // 随 reported 面同源镜像、不在本切片展开。
                // 常数对非 DejaVu 字体失真方向（信息级 i2，挂账 R4384：DejaVu 精确；
                // Liberation/Arial hhea A+D≈1.117em 高估 ~0.6px@13px；CJK 回落
                // NotoSansCJK normal 比 1.450 低估 ~4px@13px 级）。
                // false = 锚定值**只记录不上树**（inline_reported_rect，仅 rect 桥
                // gBCR 面消费；命中面 slice15 起同源消费本记录）——布局树保持行盒
                // 几何，流 bookkeeping（R4500 收缩回收/兄弟位移/绘制）不串位（r3773
                // 实证：锚定 y 入树会把行盒顶消费成流顶，clamp 容器 128→136）。
                // 行盒/绘制面差异挂账（R4384「默认字体锚定轴 = normal 行高真实化」）。
                // https://www.w3.org/TR/CSS22/visudet.html#inline-non-replaced
                // https://www.w3.org/TR/CSS22/visudet.html#propdef-vertical-align
                let content_anchored = provider_anchored.or_else(|| {
                    (agg.single_line && content_area_dormant_on).then(|| {
                        let (font_size, _) = crate::inline::resolve_font_metrics_with_provider(
                            Some(style),
                            inline_ctx.font_metric_provider.as_ref(),
                        );
                        let is_ahem = style
                            .font_family
                            .iter()
                            .any(|family| family.trim_matches('"').eq_ignore_ascii_case("Ahem"));
                        let (ascent_ratio, descent_ratio) = if is_ahem { (0.8, 0.2) } else { (0.928, 0.236) };
                        let a = font_size * ascent_ratio;
                        let d = font_size * descent_ratio;
                        let own_baseline = agg.first_y + agg.first_frag_h;
                        (own_baseline - a, a + d, false)
                    })
                });
                // 上报矩形（含 padding/border 的 border-box）：入树臂与记录臂同值。
                // 仅 slice13 语义受 kill-switch 门控——关断时不记录（旧行为无此字段；
                // provider 臂树值本就是 content area，gBCR 读树几何语义不变）。
                child.inline_reported_rect = if content_area_dormant_on {
                    content_anchored.map(|(top, content, _)| {
                        (
                            top - metrics.padding_top - metrics.border_top,
                            content
                                + metrics.padding_top
                                + metrics.padding_bottom
                                + metrics.border_top
                                + metrics.border_bottom,
                        )
                    })
                } else {
                    None
                };
                child.y = match content_anchored {
                    Some((top, _, true)) => top - metrics.padding_top - metrics.border_top,
                    _ => agg.line_y - metrics.padding_top - metrics.border_top,
                };
                child.height = match content_anchored {
                    // R4383：provider 臂 content area = 字体 A+D（与 line-height 无关，同上）。
                    Some((_, content, true)) => {
                        content
                            + metrics.padding_top
                            + metrics.padding_bottom
                            + metrics.border_top
                            + metrics.border_bottom
                    }
                    _ => {
                        (agg.max_y - agg.min_y).max(0.0)
                            + metrics.padding_top
                            + metrics.padding_bottom
                            + metrics.border_top
                            + metrics.border_bottom
                    }
                };
                child.content_y = metrics.border_top + metrics.padding_top;
                child.content_height = match content_anchored {
                    Some((_, content, true)) => content,
                    _ => (agg.max_y - agg.min_y).max(0.0),
                };
                let union_width = (agg.max_x - agg.min_x).max(0.0)
                    + metrics.padding_left
                    + metrics.padding_right
                    + metrics.border_left
                    + metrics.border_right;
                child.width = union_width.max(child.width);
                child.content_width = (child.width
                    - metrics.padding_left
                    - metrics.padding_right
                    - metrics.border_left
                    - metrics.border_right)
                    .max(0.0);
                child.padding_top = metrics.padding_top;
                child.padding_bottom = metrics.padding_bottom;
                child.border_top = metrics.border_top;
                child.border_bottom = metrics.border_bottom;
            }
            continue;
        }
        if agg.count != 1 {
            // 空 inline 但多 fragment（跨行）——既有行为不动（无可信单几何）。
            continue;
        }
        // 空 inline（零宽 TextRun）单 fragment：既有全几何重写路径。文本 fragment 的
        // 位置来自 layout IFC（使用真实样式），而 paint 阶段运行独立的 paint IFC（使用
        // 空样式），两者行断行为不同；空零宽 run 不参与行断，几何可直接采信。
        let metrics = extract_inline_visual_metrics(style);
        // R5353：R5335 片段链宿主（后代含匿名块片段盒）跳过 y 重写与竖框恢复——
        // R5352 竖框清零后宿主 taffy 位即流位（块流首 = 容器 content 顶），run.y 锚
        //（空 paint IFC 行盒顶，first_y = baseline − line_h）会把宿主整体提到行顶
        // 上方（insert-010 host abs 2.8 vs chromium/壳带锚 5——壳带收敛后带位差
        // 3px 全带域错位）；竖框恢复同步跳过（box fields 留 taffy 回写值 0，宿主
        // 带厚/头部偏移由 paint 侧 `inline_box_vertical_bleed` 缺口口径补齐，见
        // border.rs）。x/宽高/水平框恢复保留——R5335 slice 区间与左竖带（R5248
        // advance 落账）依赖。片段盒可能嵌在中间壳层之下（本 pass 直接子尚未携带
        // fragment_node_ids，insert-010 host 实测 nfrag=0/nchild=1 而片段在孙层），
        // 故用后代扫描。注意 split 壳（any-text 臂）竖框恢复**保留**——壳 bt field
        // 承担内容链 child_off +bt 语义（清零则文本整体 −3px 进带区，chromium 文本
        // content_top = 带外侧 +bt 实证）。
        let is_slice_host = has_fragment_descendant(child);
        // R5335：first_x 含首片段流内折入推进（border advance 落账，R5248 口径同
        // min_box_x）——空 inline 盒 x 语义 = border-box 缘，扣折入落账（与上方
        // any_text 臂 fold_landed 同式），否则 border-left 被双计（盒整体右偏）。
        let raw_ml = InlineFormattingContext::resolve_inline_margin(&style.margin_left, style);
        let fold_landed = (agg.first_ml - raw_ml).max(0.0);
        child.x = agg.first_x - fold_landed;
        if !is_slice_host {
            // R5419（CSS2 §10.8.1/§10.6.2）：**零宽空 inline**（空 span 产零宽 TextRun，
            // first_w=0）content area 顶 = 自身基线 − 字体 ascent（与 line-height 无关；
            // chromium 空 span gBCR 顶 = baseline−A 实证）。va=baseline 时片段顶 =
            // 行主基线 − line_height（break_lines 空 inline 臂 height=line_height 口径），
            // 相对 content 顶差 first_frag_h − A，局部合成上移；va 定位面不动——
            // R4383 own_baseline（first_y + first_frag_h ≡ 行主基线）判例校准面依赖
            // 「片段底 = 行基线」不变式。ascent 常数与 strut 同源（R990）。
            // first_w==0 门排除原子行内级盒（canvas/img 等 replaced inline 的 fragment
            // 非零宽，first_frag_h = 盒高非 line_height——background-color-animation-
            // fallback-replace ref 页 canvas 误下移 85px 实证）。
            // https://www.w3.org/TR/CSS22/visudet.html#inline-non-replaced
            let baseline_anchored = *EMPTY_INLINE_BASELINE_ANCHOR_ON
                && agg.first_w == 0.0
                && matches!(style.vertical_align, VerticalAlignValue::Baseline);
            child.y = if baseline_anchored {
                let (font_size, _) = crate::inline::resolve_font_metrics_with_provider(
                    Some(style),
                    inline_ctx.font_metric_provider.as_ref(),
                );
                let is_ahem = style
                    .font_family
                    .iter()
                    .any(|f| f.trim_matches('"').eq_ignore_ascii_case("Ahem"));
                let ascent_ratio = if is_ahem { 0.8 } else { 0.928 };
                agg.first_y + agg.first_frag_h - font_size * ascent_ratio - metrics.padding_top - metrics.border_top
            } else {
                agg.first_y - metrics.padding_top - metrics.border_top
            };
        }
        child.width = if child.is_replaced {
            // k218（CSS2 §10.3.2/§10.3.8 replaced sizing）：replaced 原子的 fragment
            // run width/height = used border-box（collect_items 原子臂喂 ib_sizes
            // stored_inline_size——R-s24 canvas 注释自证），本全几何重写不得再叠
            // frame（双计：css-sizing keyword-sizes-on-replaced 页 canvas
            // 110→120 / 10→20 全数 +frame 实证）；content 剥 frame。
            // https://www.w3.org/TR/CSS22/visudet.html#inline-replaced-width
            agg.first_w.max(0.0)
        } else {
            agg.first_w + metrics.padding_left + metrics.padding_right + metrics.border_left + metrics.border_right
        };
        child.height = if child.is_replaced {
            (agg.max_y - agg.min_y).max(0.0)
        } else {
            agg.max_y - agg.min_y
                + metrics.padding_top
                + metrics.padding_bottom
                + metrics.border_top
                + metrics.border_bottom
        };
        child.content_x = metrics.border_left + metrics.padding_left;
        child.content_y = metrics.border_top + metrics.padding_top;
        child.content_width = if child.is_replaced {
            (child.width - metrics.padding_left - metrics.padding_right - metrics.border_left - metrics.border_right)
                .max(0.0)
        } else {
            agg.first_w
        };
        child.content_height = if child.is_replaced {
            (child.height - metrics.padding_top - metrics.padding_bottom - metrics.border_top - metrics.border_bottom)
                .max(0.0)
        } else {
            agg.max_y - agg.min_y
        };
        child.padding_right = metrics.padding_right;
        child.padding_left = metrics.padding_left;
        child.border_right = metrics.border_right;
        child.border_left = metrics.border_left;
        if !is_slice_host {
            // 竖框恢复跳过（R5353）：box fields 保持 taffy 回写值 0，与清零后的子项
            // walk origin 一致；slice 带绘制经 `inline_box_vertical_bleed` 缺口口径
            // 按 ComputedStyle 补齐（R4297 同源，见 border.rs）。
            child.padding_top = metrics.padding_top;
            child.padding_bottom = metrics.padding_bottom;
            child.border_top = metrics.border_top;
            child.border_bottom = metrics.border_bottom;
        }
    }
}

/// R5353：子树是否含 R109 匿名块片段盒（R5335 片段链宿主判据，后代扫描）。
fn has_fragment_descendant(box_node: &LayoutBox) -> bool {
    box_node
        .children
        .iter()
        .any(|c| c.fragment_node_ids.is_some() || has_fragment_descendant(c))
}

/// t-fup-s24-flip-red：display:inline 的 canvas——s24 翻转后 UA 默认走 taffy 盒路径
///（tree.rs phasea/all_inline 双门放行，R57 attr 回退与 R5178 min/max-width transferred
/// 臂在 taffy min_size 承接），其 used border-box 须同 inline-block 家族一样喂
/// ib_sizes，IFC collect（collect_items 原子臂 R3987）经 stored_inline_size 取用；
/// 缺表则 IFC 以声明宽重建原子项，覆写 taffy 已解宽（r5178 canvas min-width:min-content
/// 收 10 应 100 实证）。仅 canvas：svg 及其余 replaced 类维持既有 IFC 路径，不改行为。
/// https://www.w3.org/TR/CSS22/visuren.html#inline-boxes
fn is_inline_canvas(doc: &Document, id: NodeId, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    styles
        .get(&id)
        .is_some_and(|s| matches!(s.display, DisplayValue::Inline))
        && doc
            .get(id)
            .is_some_and(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("canvas")))
}

/// R4941：child 是否为 R2156 skip 提升的**原子行内级盒**（DOM 父 ≠ 本容器——由被跳过
/// 的 inline 子树提升而来）。收集判据与 tree.rs `collect_atomic_inline_descendants`
/// 同源：inline-block 家族，或 display:inline 的 replaced 元素（R4489 八类）。
/// 匿名文本/虚拟盒（styles 缺失）不算。
pub(crate) fn is_hoisted_atomic_child(
    doc: &Document,
    container_dom: Option<NodeId>,
    child_id: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> bool {
    let Some(container_dom) = container_dom else {
        return false;
    };
    if doc.parent_node(child_id) == Some(container_dom) {
        return false;
    }
    atomic_inline_child_style(doc, child_id, styles)
}

/// 子元素是否 atomic inline 行内级盒（inline-block 家族，或 display:inline 的 replaced
/// 元素）——不依赖容器上下文的样式判据（t-p114 sizing pass 复用同源判据）。
pub(crate) fn atomic_inline_child_style(
    doc: &Document,
    child_id: NodeId,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> bool {
    let Some(s) = styles.get(&child_id) else {
        return false;
    };
    let is_replaced_inline =
        matches!(s.display, DisplayValue::Inline) && crate::inline_block_split::is_replaced_element(&child_id, doc);
    matches!(
        s.display,
        DisplayValue::InlineBlock | DisplayValue::InlineFlex | DisplayValue::InlineGrid | DisplayValue::InlineTable
    ) || is_replaced_inline
}

fn sync_inline_block_positions_from_ifc(
    box_node: &mut LayoutBox,
    inline_ctx: &InlineFormattingContext,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) -> bool {
    let fragments = inline_ctx.all_fragments_with_line_y();
    let mut matched_any = false;

    for child in &mut box_node.children {
        if child.is_absolute || child.is_fixed {
            continue;
        }
        let Some(child_id) = child.node_id else {
            continue;
        };
        // R4941：提升原子行内级盒交由 sync_hoisted_atomic_positions_from_ifc 专管。
        // 此处若混入非 inline-block display 的提升盒（img/replaced-inline）会触发
        // 下方 all-or-nothing bail（R4234 语义），殃及同容器直接 inline-block 的行位对齐。
        if is_hoisted_atomic_child(doc, box_node.node_id, child_id, styles) {
            continue;
        }
        let is_image = doc
            .get(child_id)
            .is_some_and(|node| matches!(&node.kind, NodeKind::Element(element) if element.local_name() == "img"));
        let display = styles.get(&child_id).map(|style| &style.display);
        let is_atomic = is_image
            || display.is_some_and(|display| {
                matches!(
                    display,
                    DisplayValue::InlineBlock
                        | DisplayValue::InlineFlex
                        | DisplayValue::InlineGrid
                        | DisplayValue::InlineTable
                )
            });
        if !is_atomic {
            continue;
        }
        // 刀k529（CSS2 §9.2.2 atomic inline-level；whatwg/html#5065 判例面）：
        // inline-flex/grid/table 直子与 inline-block 同为原子行内级盒，行位同源
        // IFC 行盒——不再整函数 bail。bail 保留给缺原子片段（下方 find）与
        // replaced-inline display:inline 退化臂。
        if !matches!(
            display,
            Some(
                DisplayValue::InlineBlock
                    | DisplayValue::InlineFlex
                    | DisplayValue::InlineGrid
                    | DisplayValue::InlineTable
            )
        ) {
            return false;
        }
        let Some(fragment) = fragments
            .iter()
            .find(|fragment| fragment.node_id == child_id && fragment.font_size == 0.0 && fragment.width > 0.0)
        else {
            return false;
        };
        child.x = fragment.x;
        child.y = fragment.y;
        // R4234：IFC 预定位接管 R1733 终末 pass 的输入态时，声明宽 used-value 恢复
        //（R3612）随之前移——非 replaced 的 inline-block taffy raw `Em(N)` 按外层
        // font-size 误析的 raw 宽不得留到最终布局（镜像 float_positioning 终末分支）。
        // **两类除外**：①replaced（img 等）——taffy 尺寸链已含 min/max 钳制与固有比
        // 传递（R4149-R4151 域）；②带 min/max-width 约束的元素——恢复声明宽会打掉钳制
        //（inline-replaced-height-010/011、max/min-width-applies-to-012 实证回归）。
        let unconstrained = styles.get(&child_id).is_some_and(|s| {
            matches!(s.min_width, LengthValue::Auto)
                && matches!(s.max_width, LengthValue::Px(v) if v.is_infinite())
                // k299（css-values-5 §8 calc-size）：min/max-width 槽承载 calc-size 时
                // 约束由布局期槽解析落账（used 值已含钳制），而 `style.min/max_width`
                // 保持计算初值（Auto / Px(INFINITY)）——上方两判据看不见该约束，放行
                // 声明宽恢复会打掉钳制（calc-size-width-box-sizing case12：
                // width:200px + max-width 槽 taffy 已钳 26 被恢复成 212 实证）。
                && !s.calc_size_slots.as_ref().is_some_and(|sl| {
                    sl.min_width.is_some() || sl.max_width.is_some()
                })
        });
        if !child.is_replaced
            && unconstrained
            && let Some(w) = child.declared_width_px
        {
            child.width = w;
            let frame = child.border_left + child.border_right + child.padding_left + child.padding_right;
            child.content_width = (child.width - frame).max(0.0);
        }
        matched_any = true;
    }

    matched_any
}

/// R4941/R-s1027a：提升原子行内级盒（R2156 skip 提升为容器 taffy Absolute 直子，
/// DOM 父 ≠ 本容器）的 IFC 行位同步——tree.rs 提升点注释承诺的
/// `sync_hoisted_atomic_positions_from_ifc` 补实现。IFC 对包装内原子与容器直子
/// 同构发原子 run（font_size=0 标记），片段即行位真值源；缺省 taffy static 位是
/// 块堆叠形（label 内 checkbox 探针停在 (4,42) 第二行行首实证），包装文本在首行
/// 时包装合成并集被假原子位拉出跨行大盒（gBCR 154x58 应 50x23）。
/// 逐盒独立匹配（缺片段不动该盒），不并入直子 R4234 all-or-nothing——提升盒缺
/// 片段不得殃及同容器直子行位（直子 bail 语义原样保留）。仅水平域（R2156 skip
/// 同域；vertical 的 run.x 是列坐标，轴语义不同不消费）。
fn sync_hoisted_atomic_positions_from_ifc(
    box_node: &mut LayoutBox,
    inline_ctx: &InlineFormattingContext,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    if inline_ctx.vertical {
        return;
    }
    let fragments = inline_ctx.all_fragments_with_line_y();
    for child in &mut box_node.children {
        if child.is_absolute || child.is_fixed {
            continue;
        }
        let Some(child_id) = child.node_id else {
            continue;
        };
        if !is_hoisted_atomic_child(doc, box_node.node_id, child_id, styles) {
            continue;
        }
        let Some(fragment) = fragments
            .iter()
            .find(|fragment| fragment.node_id == child_id && fragment.font_size == 0.0 && fragment.width > 0.0)
        else {
            continue;
        };
        child.x = fragment.x;
        child.y = fragment.y;
    }
}

/// R4043：节点（不含自身）的后代树中是否存在**块级元素**（display 非 inline 家族）。
/// 用于 PHASEA_STORE_EXT 守卫收窄——仅 inline 子树含块级后代（R109 block-in-inline
/// 碎片化域）时排除 stored IFC；纯 inline 嵌套树照常存储。
/// styles 缺失的元素按块级对待（保守排除，避免未计算样式的元素误入存储路径）。
/// pub 导出：paint 侧 `has_direct_paintable_text` 须用同一谓词保持两端一致。
pub fn subtree_has_block_elem(doc: &Document, styles: &HashMap<NodeId, ComputedStyle>, node: NodeId) -> bool {
    for child_id in doc.child_nodes(node) {
        let Some(n) = doc.get(child_id) else {
            continue;
        };
        if matches!(&n.kind, NodeKind::Element(_)) {
            let is_inline = styles.get(&child_id).is_some_and(|s| {
                matches!(
                    s.display,
                    DisplayValue::Inline
                        | DisplayValue::InlineBlock
                        | DisplayValue::InlineFlex
                        | DisplayValue::InlineGrid
                        | DisplayValue::InlineTable
                )
            });
            if !is_inline {
                return true;
            }
            if subtree_has_block_elem(doc, styles, child_id) {
                return true;
            }
        }
    }
    false
}

/// R4043：inline 子树内是否存在与基准元素（inline 子自身）**字体度量不同**的后代元素。
///
/// stored IFC 的嵌套 inline 扁平化把子树全部文本归到 inline 子自身的 TextRun（用其字体度量）；
/// 后代若声明了不同 font-size / font-family / font-weight / font-style（如 outline-022 的
/// `#target { font-size: 80px; font-family: Ahem }`），旧 per-box paint 路径按各盒自身样式渲染
/// 正确，stored 路径则会用外层 inline 子的字体渲染整段文本 → 字形尺寸/字体错误。
/// 此类子树维持旧排除（不收窄）。styles 缺失的后代按「不同」对待（保守排除）。
/// pub 导出：paint 侧 `has_direct_paintable_text` 须用同一谓词保持两端一致。
pub fn subtree_font_differs_from(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    node: NodeId,
    base: &ComputedStyle,
) -> bool {
    for child_id in doc.child_nodes(node) {
        let Some(n) = doc.get(child_id) else {
            continue;
        };
        let NodeKind::Element(_) = &n.kind else {
            continue;
        };
        let Some(s) = styles.get(&child_id) else {
            return true;
        };
        if s.font_size != base.font_size
            || s.font_family != base.font_family
            || s.font_weight != base.font_weight
            || s.font_style != base.font_style
        {
            return true;
        }
        if subtree_font_differs_from(doc, styles, child_id, base) {
            return true;
        }
    }
    false
}

/// 为含有直接文本子节点的容器计算最终行内布局并存储 IFC 片段结果。
/// paint 系统消费这些结果渲染文字，不再重跑 IFC。
///
/// 使用与 paint-IFC 相同的空样式 + override maps 上下文，
/// 确保存储结果与 paint 路径完全一致，零回归。
pub(crate) fn compute_final_inline_layouts(
    root: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    ancestor_floats: &[crate::inline::FloatExclusion],
    img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
    context: &mut FinalInlineContext<'_>,
) {
    // R362：先收集本容器直接 float 子（既用于自身 IFC 排除，也向后代传播）。
    // 坐标系：c.y 是 float 子相对 root box 顶部的位置，与 IFC 行 y（0=root box 顶）一致。
    // 携带 node_id 以便递归时排除子节点自身（float 不应在自身 IFC 中排除自己）。
    let own_floats: Vec<(zero_dom::NodeId, crate::inline::FloatExclusion)> = root
        .children
        .iter()
        .filter(|c| !matches!(c.float, zero_css_parser::values::FloatValue::None))
        .filter_map(|c| {
            let rel_y = c.y;
            if c.width <= 0.0 || c.height <= 0.0 {
                return None;
            }
            let id = c.node_id?;
            let band_top = rel_y - c.margin_top;
            let band_height = c.margin_top + c.height + c.margin_bottom;
            // R5471（CSS2 §9.5）：带判弃/裁顶按 **margin-box** 口径（对齐步 6 remeasure
            // R5442 同构臂）——旧 border 顶 rel_y<0 整带丢弃：负 mt float（c5525 test4
            // img mt−30，border 顶 p-rel −30、margin-box 带 [0,15]）带被丢 → stored IFC
            // float-unaware（首行 x=0 应 15）→ paint use_stored 重放错位墨，img 右侧
            // 45×15 红标记露出（c5525 ✓0.28% 残余主体）。带底 ≤ 0（整带在容器顶上方）
            // 不约束任何行 → 丢弃；跨顶带裁顶保留可见段——IFC 行盒 y ≥ 0，裁顶对既有
            // rel_y ≥ 0 带的行排不可见。kill-switch 退旧口径（判弃 border 顶、不裁顶）。
            let (band_y, band_h) = if *FLOAT_BAND_MARGINBOX_CLIP {
                let band_bottom = band_top + band_height;
                if band_bottom <= 0.0 {
                    return None;
                }
                let clipped_top = band_top.max(0.0);
                (clipped_top, band_bottom - clipped_top)
            } else {
                if rel_y < 0.0 {
                    return None;
                }
                (band_top, band_height)
            };
            Some((
                id,
                crate::inline::FloatExclusion {
                    // R5312（CSS 2.1 §9.5 float margin box）：排除带 = float 的 margin box。
                    // taffy native float 下 c.x/c.y 已是 border-box 位（margin 含在坐标内），
                    // 旧式 `+margin` 再加一次 = 双计（outline-028 ml:5 案：带 [10,25] 应
                    // [0,15]，span 被挤到行 2 + 右移 10px）。左/上缘回退 margin 得 margin-box
                    // 原点；margin 字段被后继 pass 清零时 c.x−0 = 原值，两约定同成立。
                    y: band_y,
                    height: band_h,
                    width: c.width + c.margin_left + c.margin_right,
                    x: c.x - c.margin_left,
                    is_left: matches!(c.float, zero_css_parser::values::FloatValue::Left),
                },
            ))
        })
        .collect();
    // R5446（CSS2 §9.5.1）：wrapper 子树内嵌套 float 的排除带——旧只认直接 float 子，
    // 嵌套 float 缺带 → IFC 行不缩窄，且 float-aware fail-closed 门（`can_skip_final_ifc`
    // 第三参 / R1280 has_float_exclusions）得 false → 容器早退不落存储路径 → paint
    // Path B 无锚重跑（001b "tty" 残段根因）。此刻嵌套 float 盒已被步 6 remeasure
    // 写回终位，构造公式与直接臂同（见 [`collect_nested_float_exclusions`]）。
    // 带只入本容器 IFC 与 fail-closed 门，不向子容器传播（嵌套 float 的跨块入侵属
    // block-in-inline 拆分域，FIXME 另案）；wrapper 自身 IFC 的自带（float 在其子树内）
    // 经本收集自然覆盖。kill-switch `ZW_NESTED_INLINE_FLOAT=0`（与 remeasure/collect
    // 侧同一开关）。
    let nested_float_bands: Vec<crate::inline::FloatExclusion> =
        if nested_inline_float_enabled() && !root.writing_mode.is_vertical_block_flow() {
            collect_nested_float_exclusions(root, styles)
        } else {
            Vec::new()
        };

    // 递归子节点。CSS float 侵入：祖先 BFC 内的 float 会侵入未建 BFC 的后代 block 的 line box，
    // 故把（祖先 float + 本容器直接 float）换算到每个子节点**内容盒**坐标系后向其传播。
    // **排除子节点自身**：float 不应在自身 IFC 中排除自己（float-005 回归实证）。
    // R5028：x 同步平移到子内容盒坐标系（float band 模型按 min-right/max-left 消费 x）。
    // 注意：own_floats 以 root border-box 为原点，ancestor_floats 已以 root content-box 为原点；
    // 子节点 IFC 的 line.y / x 以 child content-box 为原点，故须同时扣除 child 的 border+padding。
    let root_content_dx = root.border_left + root.padding_left;
    let root_content_dy = root.border_top + root.padding_top;
    let transform_own = |f: &crate::inline::FloatExclusion, child: &LayoutBox| crate::inline::FloatExclusion {
        y: f.y - (child.y + child.border_top + child.padding_top),
        height: f.height,
        width: f.width,
        x: f.x - (child.x + child.border_left + child.padding_left),
        is_left: f.is_left,
    };
    let transform_ancestor = |f: &crate::inline::FloatExclusion, child: &LayoutBox| crate::inline::FloatExclusion {
        y: f.y - (child.y + child.border_top + child.padding_top - root_content_dy),
        height: f.height,
        width: f.width,
        x: f.x - (child.x + child.border_left + child.padding_left - root_content_dx),
        is_left: f.is_left,
    };
    for child in &mut root.children {
        // R5421（CSS 2.2 §9.4.1/§9.5）：float 排除带只在**同一 BFC** 内生效——子盒自身
        // 建立 BFC（float/overflow≠visible/abs|fixed/flow-root/flex 等）时，祖先 float
        // 不侵入其后代 line box，祖先排除带整体清零；子树内自身 float 子由该层递归
        // 重新收集。旧实现无界传播：body 级 float 兄弟经排除带侵入 float/overflow
        // 兄弟（均建 BFC）的内部文本，行位被推到自身 overflow clip 之下 → 文本整缺
        //（border-radius-clip-001 #txt 案形）。
        let child_ancestor: Vec<crate::inline::FloatExclusion> = if crate::margin_collapse::establishes_bfc(child) {
            Vec::new()
        } else {
            own_floats
                .iter()
                .filter(|(id, _)| Some(*id) != child.node_id) // 排除子节点自身
                .map(|(_, f)| transform_own(f, child))
                .chain(ancestor_floats.iter().map(|f| transform_ancestor(f, child)))
                .filter(|f| f.y + f.height > 0.0) // 裁掉完全在子节点上方的 float
                .collect()
        };
        compute_final_inline_layouts(child, doc, styles, &child_ancestor, img_intrinsic_sizes, context);
    }

    // 仅处理有 node_id 且含有直接文本子节点的容器
    let Some(node_id) = root.node_id else { return };
    let Some(_) = doc.get(node_id) else { return };

    // 跳过 flex/grid/table 容器（它们不需要独立的 inline layout）
    let Some(style) = styles.get(&node_id) else { return };
    use zero_css_parser::values::DisplayValue;
    if matches!(
        style.display,
        DisplayValue::Flex
            | DisplayValue::InlineFlex
            | DisplayValue::Grid
            | DisplayValue::InlineGrid
            | DisplayValue::Table
            | DisplayValue::InlineTable
    ) {
        return;
    }

    // 跳过多列容器（多列在 paint 阶段按列分配 IFC 内容，不适合预存储）
    // R900：inline-only column-fill:auto + 明确高度 multicol 容器列分布存储（命中则 paint
    // use_stored 按列渲染，无 paint 改动）。**默认开启**（实测 css-multicol oracle +1 零回归，
    // multicol-fill-auto-001 8.56%→0.00%；触发条件极窄：inline-only + auto + 明确高度 + 无 block
    // 子，welcome/legacy 不命中）。env `MULTICOL_COLUMN_FRAG=0` 可关闭作回退开关。
    if root.is_multicol {
        let enabled = crate::env_cache::default_on("MULTICOL_COLUMN_FRAG");
        if enabled && store_inline_multicol_columns(root, doc, styles, context.inline_fonts) {
            return;
        }
        // R6942（css-position-3 §static-position）：multicol 宿主的 R109 匿名片段盒
        // 豁免本早退——片段盒借宿主 node_id（is_multicol 随宿主判同一并落旗），其
        // 行内 IFC 此前只在 measure/paint 通道运行，oof_static_positions 锚位从未
        // 并入 final context，region 内容嵌套块级化 OOF（⑭ 后 span>img abs/fixed）
        // 的行内静态位全域留白
        //（css-multicol abspos-in-inline-containing-block-after-spanner 勘形）。
        // 本 IFC 仅为锚采集：merge 在下方 store-gate return 之前（R5166 同款时序）；
        // 存储面由 store-gate 追加压制（fragment-in-multicol 不落 inline_layout），
        // paint use_stored 面零变化。
        if root.fragment_node_ids.is_none() {
            return;
        }
    }

    // CSS Flexbox §4 / Grid §4：flex/grid 容器的 in-flow 子元素会 blockify 为
    // flex/grid item。即使 computed display 仍是 inline，作为独立 item 的叶文本容器
    // 也需要存储 IFC 度量，供 paint Path B 恢复 generated-content 文本字号。
    let is_flex_grid_item = doc
        .parent_node(node_id)
        .and_then(|pid| styles.get(&pid))
        .is_some_and(|parent| {
            matches!(
                parent.display,
                DisplayValue::Flex | DisplayValue::InlineFlex | DisplayValue::Grid | DisplayValue::InlineGrid
            )
        });

    // 跳过非块级元素（display: inline）：
    // 这些元素的文本内容已经参与父级 IFC 排列，不需要单独存储。
    // 如果为它们也存储 inline_layout，paint 系统会双重渲染文本——
    // 一次从父级 IFC（含 float exclusion），一次从自身 IFC（无 float exclusion），
    // 导致文本与 float 重叠。
    // inline-block/inline-flex/inline-grid 虽然也是 inline-level，
    // 但它们有独立的布局上下文，is_block_level 不会是 false。
    //
    // R978 例外：table-internal 行/行组容器（TableRowGroup/HeaderGroup/FooterGroup/Row）
    // 若含**直接文本子节点**（裸文本，无 row/cell 包裹），CSS Tables §3.1 要求生成匿名 row+cell。
    // ZW 未实现匿名 cell 生成（text node 非 LayoutBox child），裸文本会完全 orphan
    // （table_grid 跳过 text node + 此处 is_block_level=false 跳过 IFC）→ 渲染为 16px 默认。
    // 让此类容器跑 IFC，使裸文本至少按容器 font/size 渲染（table-row-group-color-inheritance-001：
    // 200px green Ahem X）。仅「直接 text child」触发，正常 table（rows/cells 子元素）不受影响。
    let is_table_internal_with_text = matches!(
        style.display,
        DisplayValue::TableRowGroup
            | DisplayValue::TableHeaderGroup
            | DisplayValue::TableFooterGroup
            | DisplayValue::TableRow
    ) && doc
        .child_nodes(node_id)
        .iter()
        .any(|c| doc.get(*c).is_some_and(|n| matches!(n.kind, NodeKind::Text(_))));
    // R4480：vertical table-cell 例外——cell 不在 is_block_level 集内（engine 盒构建期
    // 列表无 TableCell，且彼时 WM 传播未达 cell），本早退跳过 cell 内容 IFC → 无 stored
    // 行盒 → paint Path B（空 styles 重跑）的 vertical wrap 分裂与 layout IFC 不一致
    //（row-progression 全族 4.3-5.0% 残差、vrl-006 5.02% 超阈实证；stored 后 9 案 0.00%）。
    // R5167：horizontal cell 存储臂（R4481 ungated 实验 4 增益/9 翻红后回退，本轮带
    // 匿名表 cell 宽度对齐再开）——horizontal cell 同样无 stored 度量，paint Path B 直系
    // 文本落 16px 默认（table-anonymous-objects-062 td 16px 字形 vs span cell 32px 实证）。
    // kill-switch `ZW_CELL_IFC_STORE=0` 回退 vertical-only。
    // R5169：合成匿名 cell（node_id 借宿主行）同属 cell 存储域——借来的行样式查
    // TableCell 不中，须按 is_anon_table_cell 旗标归类，否则走 Path B（见下方
    // allow_non_ahem_store 处的度量分歧实证）。
    let is_table_cell = matches!(style.display, DisplayValue::TableCell) || root.is_anon_table_cell;
    let is_vertical_table_cell = is_table_cell && root.writing_mode.is_vertical_block_flow();
    let cell_ifc_store_enabled =
        is_vertical_table_cell || (is_table_cell && crate::env_cache::default_on("ZW_CELL_IFC_STORE"));
    // R5168（CSS2 §17.2.1 匿名 cell 合成）：合成 cell（node_id 借宿主行）的行内内容
    // 已被吞并，行盒自身的 is_table_internal_with_text（DOM 直系文本判据，DOM 未变）
    // 仍为 true——若放行会以整行 DOM 跑 IFC（含真实 cell 文本，Path B 双绘）。
    // 行子含合成 cell ⇒ 行的 inline 内容已全部迁入 cell，行级 IFC 跳过。
    let is_table_internal_with_text =
        is_table_internal_with_text && !root.children.iter().any(|c| c.is_anon_table_cell);
    if !root.is_block_level && !is_table_internal_with_text && !is_flex_grid_item && !cell_ifc_store_enabled {
        return;
    }

    // 检查是否有直接文本子节点
    let mut has_text_children = root.children.iter().any(|c| c.is_anonymous_text_item)
        || doc
            .child_nodes(node_id)
            .iter()
            .any(|child_id| doc.get(*child_id).is_some_and(|n| matches!(&n.kind, NodeKind::Text(_))));
    // R3992：并入本容器首行的 run-in（run_in_prepended 已注册）须跑 IFC——即便容器自身
    // 无文本/inline 子（run-in-block-between-001：run-in 并入**空块**，无此放行则 IFC 不跑，
    // run-in 前置内容无几何且空块高度保持 0，后继行上移重叠）。
    has_text_children |= root.run_in_prepended.is_some();
    // R5168：合成匿名 cell 的内容是被吞并的 inline 元素/文本项盒（box children），
    // DOM 直系文本判据（node_id=宿主行，行直系全是元素）测不到——按盒子非 OOF 放行。
    has_text_children |= root.is_anon_table_cell && root.children.iter().any(|c| !c.is_absolute && !c.is_fixed);
    // PHASEA stored-line-boxes 路径（默认启用；env PHASEA_STORE_EXT=0 关闭）：也覆盖含 **inline-level** 元素子节点且**无 block-level
    // 元素子节点**的容器（纯 inline 内容，如 div>span 间接文本）。compute_final 传真实 styles 给
    // IFC（line 1851），存储行盒度量正确，paint use_stored 渲染解 Phase A font_size（font-051 实证）。
    // **排除混合 inline+block 内容**（如 block-in-inline R109 inline-box-001、span+h4 multicol-
    // block-no-clip-001）：此类容器的存储路径与现 paint 重跑在匿名块/碎片化上分歧致回归。
    if !has_text_children && crate::env_cache::default_on("PHASEA_STORE_EXT") {
        use zero_css_parser::values::DisplayValue;
        let is_inline_display = |d: &DisplayValue| {
            matches!(
                d,
                DisplayValue::Inline
                    | DisplayValue::InlineBlock
                    | DisplayValue::InlineFlex
                    | DisplayValue::InlineGrid
                    | DisplayValue::InlineTable
            )
        };
        let child_ids: Vec<NodeId> = doc.child_nodes(node_id);
        let child_displays: Vec<Option<&DisplayValue>> =
            child_ids.iter().map(|c| styles.get(c).map(|s| &s.display)).collect();
        let has_inline_elem = child_displays.iter().any(|d| d.is_some_and(is_inline_display));
        let has_block_elem = child_displays
            .iter()
            .any(|d| d.is_some_and(|dd| !is_inline_display(dd)));
        // R207 曾要求 inline-level 子元素为**叶文本容器**（无元素子节点）——该过宽守卫把
        // 「inline 子含纯 inline 后代」（<p><q>a <q>b</q> c</q></p>、<div><span>a <span>b</span>
        // c</span></div> 等）也排除在 stored IFC 之外：容器无直接文本 → 不存储 → paint 逐盒
        // 渲染 taffy 堆叠盒 → 文本三行堆叠（quotes-005/013/015/019 嵌套 <q> 独子族根因）。
        // R4043 收窄为只排除真正的深路径域：①inline 子的**后代树中存在块级元素**
        //（R109 block-in-inline 碎片化，如 inline-box-002 的 div2>div3）；②inline 子树含
        // `<br>`——扁平化收集会吞掉嵌套 `<br>`（强制换行丢失，line-break-* control 段 +
        // outline-004 载体），此类子树维持旧排除走旧 paint 路径（其自身 IFC 正确处理 br）。
        // 纯 inline 嵌套文本树（collect_inline_items 已支持任意深度扁平化，R3895 包装链
        // painted 补标配套）照常存储。③inline 子树含与子自身**字体度量不同**的后代
        //（outline-022 `#target{font-size:80px}` 实证——扁平化用外层 inline 子字体渲染整段
        // 文本，字形尺寸错误），维持旧排除。须与 paint 侧 has_direct_paintable_text（text.rs
        // 同名守卫）同步收窄，两端一致才走 use_stored。
        let inline_child_has_deep_path = child_ids.iter().any(|c| {
            styles.get(c).is_some_and(|s| {
                is_inline_display(&s.display)
                    && (subtree_has_block_elem(doc, styles, *c)
                        || InlineFormattingContext::inline_elem_has_nested_br(doc, *c)
                        || InlineFormattingContext::subtree_has_ruby_elements(doc, *c)
                        || subtree_font_differs_from(doc, styles, *c, s))
            })
        });
        has_text_children = has_inline_elem && !has_block_elem && !inline_child_has_deep_path;
    }
    // R5351（CSS2 §9.2.1.1 ② anonymous block boxes）：R109 匿名块片段盒的 IFC 收集被
    // fragment_node_ids 圈定（下方 set_fragment_node_ids → collect_inline_items 只收
    // 片段成员，不吸收块子树），上方混合排除（!has_block_elem，按容器**全部 DOM 子**
    // 判定）对片段盒过宽：orphan inline 元素成员（无 LayoutBox，前置块级兄弟触发形）
    // 所在片段的 DOM 容器仍含 block 子 → 片段 IFC 不跑不存 → paint Path B 重建时
    // inline_element_metrics 全空，flatten run 回落 16px 默认字体（orphan inline div
    // 40px 字形 16px 实证，颜色伪样式不受影响——字形颜色走 paint 期真 styles）。
    // 片段成员含文本节点或 inline 元素即放行。kill-switch `ZW_ORPHAN_FRAG_IFC=0`。
    if !has_text_children
        && crate::env_cache::default_on("ZW_ORPHAN_FRAG_IFC")
        && root.fragment_node_ids.as_ref().is_some_and(|ids| {
            ids.iter().any(|&id| {
                doc.get(id).is_some_and(|n| {
                    matches!(&n.kind, NodeKind::Text(_))
                        || styles
                            .get(&id)
                            .is_some_and(|s| matches!(s.display, DisplayValue::Inline))
                })
            })
        })
    {
        has_text_children = true;
    }
    if !has_text_children {
        return;
    }
    if crate::final_ifc_reuse::can_skip_final_ifc(
        root,
        node_id,
        style,
        doc,
        styles,
        context.finalized_inline_blocks,
        // R5446：wrapper 子树嵌套 float 同款 fail-closed——有带必走 re-break 存储路径。
        !own_floats.is_empty() || !nested_float_bands.is_empty() || !ancestor_floats.is_empty(),
    ) {
        return;
    }

    // 创建 IFC 并使用与 paint_text 相同的 CSS 属性配置
    use crate::inline::InlineFormattingContext;
    use crate::types::InlineLayoutFragment;
    use crate::types::InlineLayoutLine;
    use zero_style_system::property::types::{OverflowWrapValue, WhiteSpaceValue};

    // R1099 Slice α-1（vertical-mode IFC 四层协调）：container_width WM-aware。
    // vertical-rl/lr 下 IFC 的 `max_depth = self.container_width`（break_items_into_columns）
    // 表示字符向下推进的可用深度，须取竖直 inline 尺寸（content_height），非水平 block 尺寸
    //（content_width，vertical auto 容器常为 0 → max_depth=0 → 每字符一列横向排列，R1052 根因）。
    // horizontal-tb 取 content_width，字节一致零回归（WM gate 隔离）。
    let is_vertical_wm = matches!(
        root.writing_mode,
        zero_style_system::WritingModeValue::VerticalRl | zero_style_system::WritingModeValue::VerticalLr
    );
    // decoration-gate（TBD-2）：vertical 容器子树有 text-decoration/emphasis 时
    // 保持 content_width（旧行为），回避 Layer 4 装饰坐标耦合（α-3 未实施）。
    let vertical_decoration_free = vertical_decoration_free(is_vertical_wm, || {
        root.node_id
            .is_some_and(|id| subtree_has_text_decoration(doc, styles, id))
    });
    let container_width = if is_vertical_wm && vertical_decoration_free {
        root.content_height
    } else {
        root.content_width
    };

    // 解析 CSS 属性（与 paint_text 相同的配置）
    // R2577：word-break: break-word（CSS Text 3 legacy）≡ overflow-wrap: break-word（opportunistic 断词防溢出）。
    let break_word = matches!(
        style.overflow_wrap,
        OverflowWrapValue::BreakWord | OverflowWrapValue::Anywhere
    ) || matches!(style.word_break, zero_style_system::WordBreakValue::BreakWord);
    let (mut no_wrap, preserve_whitespace, break_at_newline) = match &style.white_space {
        WhiteSpaceValue::Pre => (true, true, false),
        WhiteSpaceValue::PreWrap => (false, true, false),
        // pre-line：空白序列折叠（preserve_whitespace=false）但 `\n` 强制断行
        //（break_at_newline=true，CSS Text 3 §4.2）。kill-switch ZW_PRELINE_NEWLINE_BREAK=0 恢复旧行为。
        WhiteSpaceValue::PreLine => (false, false, crate::env_cache::default_on("ZW_PRELINE_NEWLINE_BREAK")),
        WhiteSpaceValue::Nowrap => (true, false, false),
        _ => (false, false, false),
    };
    // CSS Text 4 §text-wrap: nowrap 禁止行内换行（与 paint Path B text.rs resolve_text_wrap
    // 同源消费——此前 layout 仍按容器宽换行，text-wrap-nowrap-001：test 与 mis-ref（无
    // nowrap 同宽换行形）渲染同形 0/480000px → mismatch-ref 命中误判红）。仅单向加严：
    // white-space 无软换行机会时（pre 族）text-wrap 不新造换行点；Balance/Pretty/Stable
    // 行分配算法未实现维持 Wrap 语义（tree.rs container_has_balancing_text_wrap 同口径）。
    // https://drafts.csswg.org/css-text-4/#text-wrap
    if matches!(
        style.text_wrap,
        zero_style_system::property::types::TextWrapComputedValue::Nowrap
    ) {
        no_wrap = true;
    }
    let break_word = break_word
        || !no_wrap
            && matches!(
                style.overflow_wrap,
                OverflowWrapValue::BreakWord | OverflowWrapValue::Anywhere
            );
    // R2191：word-break + line-break:anywhere 经共享 resolver 解析（与 paint Path B 同源，
    // 消除两份内联重复 match）。详见 inline_finalization::resolve_word_break_mode。
    let word_break_mode = resolve_word_break_mode(style);
    // 复用 resolve_text_align：start/end 方向感知（RTL→反向），避免此处独立 match 与
    // resolve_text_align / paint 路径三处分叉（R958 统一）。
    let text_align = resolve_text_align(Some(style));
    let text_align_last = resolve_text_align_last(Some(style));
    let text_indent_px = resolve_text_indent(&style.text_indent.length, &style.font_size, container_width);
    let tab_size = match &style.tab_size {
        zero_style_system::TabSizeValue::Number(n) => (*n as f32, false),
        zero_style_system::TabSizeValue::Length(length) => (
            resolve_tab_size_length_px(length, &style.font_size).unwrap_or(8.0),
            true,
        ),
    };
    let is_vertical = matches!(
        root.writing_mode,
        zero_style_system::WritingModeValue::VerticalRl | zero_style_system::WritingModeValue::VerticalLr
    );
    let is_vertical_rtl = matches!(root.writing_mode, zero_style_system::WritingModeValue::VerticalRl);

    // 构造 override maps（文本节点 → 父元素重键，过滤混入的内联元素片段防 last-write-wins
    // 非确定性）。R2189：此 4 map 与 paint Path B 三 map 逻辑字节一致，走共享 helper
    // build_text_parent_override_map（详见该 fn 文档）。
    let parent_font_sizes: NodeIdMap<f32> = build_text_parent_override_map(doc, &root.text_node_font_sizes);
    let parent_is_ahem: NodeIdMap<bool> = build_text_parent_override_map(doc, &root.text_node_is_ahem);
    let parent_letter_spacing: NodeIdMap<f32> = build_text_parent_override_map(doc, &root.text_node_letter_spacing);
    let parent_word_spacing: NodeIdMap<f32> = build_text_parent_override_map(doc, &root.text_node_word_spacing);
    let parent_line_heights: NodeIdMap<f32> = build_text_parent_override_map(doc, &root.text_node_line_heights);

    // 收集浮动排除区域 = 本容器直接 float 子 + wrapper 子树嵌套 float（R5446，均已在
    // root box 坐标系）+ 祖先传播下来的 float
    let exclusions: Vec<crate::inline::FloatExclusion> = own_floats
        .iter()
        .map(|(_, f)| f.clone())
        .chain(nested_float_bands.iter().cloned())
        .chain(ancestor_floats.iter().cloned())
        .collect();

    let mut inline_ctx = InlineFormattingContext::new(container_width)
        // R5250：relative inset 位移表（§9.3.2，纯 inline 非替换盒无 taffy 节点无人
        // 施加）——collect 折回门分裂信号 + fragment 平移消费表，须在 layout 前
        // 注入（collect 期消费）。竖排块轴不启用（水平 only，见 builder 文档）。
        .with_relpos_shifts(
            if *RELPOS_INLINE_SHIFT_ON && !root.writing_mode.is_vertical_block_flow() {
                build_inline_relpos_shift_map(doc, node_id, styles, container_width)
            } else {
                NodeIdMap::default()
            },
        )
        .with_text_align(text_align)
        .with_text_group_align(resolve_text_group_align(Some(style)))
        .with_text_align_last(text_align_last)
        .with_break_word(break_word)
        .with_no_wrap(no_wrap)
        .with_preserve_whitespace(preserve_whitespace)
        .with_break_at_newline(break_at_newline)
        // R5325（css-text-4 §text-wrap-balance）：balance 折入断行层——布局主路径
        // IFC 携带 balance 旗标，break_items_into_lines 入口做词界重排规划。度量
        // 路径不注入（balance 不影响 min/max-content，css-text-4 §text-wrap 注记）。
        .with_balance(matches!(
            style.text_wrap,
            zero_style_system::property::types::TextWrapComputedValue::Balance
        ))
        .with_word_break(word_break_mode)
        .with_text_autospace(style.text_autospace)
        .with_text_indent(text_indent_px)
        .with_tab_size(tab_size.0)
        .with_tab_size_is_length(tab_size.1)
        .with_vertical(is_vertical)
        .with_vertical_rtl(is_vertical_rtl)
        // R4434：vertical 的 block_extent 恒取 content_width（物理块轴跨度，R1122
        // 语义）——旧非 caption 分支传 container_width（= content_height，行内深度），
        // RTL 列自 x=行内深度向左堆叠、越界列负 x 裁剪（vrl-015 cell 25 列仅 ~7 列
        // 可见，字形饿死左带实证）。caption 臂语义并入恒等分支。
        .with_block_extent(if is_vertical {
            root.content_width
        } else {
            container_width
        })
        .with_font_size_overrides(parent_font_sizes)
        .with_is_ahem_overrides(parent_is_ahem)
        .with_letter_spacing_overrides(parent_letter_spacing)
        .with_word_spacing_overrides(parent_word_spacing)
        .with_line_height_overrides(parent_line_heights)
        .with_inline_element_metrics(root.inline_element_metrics.clone())
        .with_margin_overrides(root.inline_element_margins.clone())
        // R4468：vertical 容器注入原子 inline-level 子的 LayoutBox 尺寸——无此注入时
        // CSS auto 尺寸原子子（inline-table/inline-block）在 collect_items 落 0×0 降级
        // 为扁平文本 run（行内内容被吞进容器 IFC：尾随空白推进虚增、行内 extent 失真、
        // 列断错位，inline-table-alignment-002 "F "/"L " h=240 + O 挤次列实证）。水平
        // 域不注入（保持既有行为零回归；原子子尺寸注入的水平域语义由 5.6/6.x/6.5 各
        // pass 分管）。尺寸已由 5.4b 拉伸清除臂落定为内容 extent。
        .with_inline_block_sizes(if is_vertical {
            root.children
                .iter()
                .filter(|c| !c.is_absolute && !c.is_fixed)
                .filter_map(|c| {
                    let node_id = c.node_id?;
                    let is_atomic = styles.get(&node_id).is_some_and(|s| {
                        matches!(
                            s.display,
                            DisplayValue::InlineBlock
                                | DisplayValue::InlineTable
                                | DisplayValue::InlineFlex
                                | DisplayValue::InlineGrid
                        )
                    });
                    is_atomic.then_some((node_id, (c.width, c.height)))
                })
                .collect()
        } else {
            HashMap::new()
        })
        // R4469：块轴 central baseline 偏移表（行盒基线装配，见 collect_ 文档）。
        .with_vertical_central_baselines(if is_vertical {
            collect_vertical_central_baselines(root, styles)
        } else {
            HashMap::new()
        })
        .with_img_intrinsic_sizes(img_intrinsic_sizes.clone());

    // U1b-wiring 切片 A（dormant）：注入 font-metric provider 使 line-height:normal 走
    // per-font 真实度量（`resolve_font_metrics_with_provider` 消费者已在 inline/mod.rs
    // :749/:1087 存在，读 IFC.font_metric_provider 字段）。默认 `None`（生产未注入）→
    // 消费者回退常数 1.164/Ahem 1.0 = 逐字节等价旧路径（零回归）。`Some` 时经既有
    // override-map 链路（frag.height → store_font_sizes → text_node_line_heights → paint）
    // 触达 paint，绕 R890 空 styles 阻塞。Handle 内部 `Rc` clone 廉价共享。
    inline_ctx = configure_inline_fonts(inline_ctx, context.inline_fonts, false);

    if !exclusions.is_empty() {
        inline_ctx = inline_ctx.with_float_exclusions(exclusions);
    }

    // R109 §9.2.1.1：匿名块片段只收集其片段的 inline 内容（fragment_node_ids），
    // 而非 inline 元素的全部 DOM 子节点。
    if let Some(frag) = root.fragment_node_ids.clone() {
        inline_ctx.set_fragment_node_ids(frag);
    }

    // R3991（CSS Display 3 §2.3）：并入本容器首行的 run-in 元素——前置收集其 inline
    // 内容（行盒首行开头按 run-in 样式渲染）。
    if let Some(run_in_id) = root.run_in_prepended {
        inline_ctx.set_run_in_prepended(run_in_id);
    }

    // R84/R355：用真实样式跑 IFC 并存储行盒。仅当容器为**纯 Ahem 字体**时存储：
    // - 纯 Ahem（font-family 恰好为 ["Ahem"]）：避免多字体列表（如 "Courier New, Ahem"）
    //   在真实样式下的 font 解析/fallback 差异导致回归。
    // R355 放宽 R84 的「单行」限制为「多行」：解 large-font 簇（inline-formatting-context-008/009
    // 的 100px 文本 paint 阶段被 16px 默认值覆盖）。多行存储经 chromium-Oracle 实测确证 net-positive
    // （ifc-008 -4.01% / ifc-009 -1.95% Z_vs_chromium，见 evidence/r355-multiline-oracle-*.txt）。
    // **例外**：浮动容器多行拒存（R355）已由 R5483 放行臂翻转（`ZW_FLOAT_MULTILINE_STORE`
    // 关闭态回退本例外）——R355 当年以 multicol-fill-auto-001 的 ref float div 模拟列
    // test/ref 对称维护为由拒存（chromium-Oracle 9.15% 不变 = 非真回归），R5483 探针
    // 定谳 chromium float 行盒归属自身 IFC 不分行数，corpus 全窗 A/B 定谳见 R5483 轮。
    inline_ctx.layout(doc, node_id, styles);
    // R5166：汇聚本容器 IFC 记录的行内流 OOF 静态位（css-position-3 §static-position）。
    // 须在 store-gate return 之前——非 stored 容器（非 pure-Ahem 等）的锚位同样有效。
    if !inline_ctx.oof_static_positions.is_empty() {
        context
            .oof_static_positions
            .extend(inline_ctx.oof_static_positions.iter().map(|(k, v)| (*k, *v)));
    }
    // R5227（CSS2 §10.3.7 × §9.2.1.1）：宿 block-level absolute 子（top/bottom 全 auto
    // 静态位域）的水平流文本容器记录 IFC 末行底，供 abspos.rs
    // fix_abspos_static_after_inline_content 行底静态位锚消费。**只存标量、不落
    // inline_layout**——那会翻转 paint use_stored 路径（line-breaking-018/019
    // stored/Path B glyph 分歧实证）。须在 store-gate return 之前（非 stored 容器
    // 同样有效）；竖排流行进轴为水平，行底语义不适用不入。kill-switch 随
    // ZW_R109_ABSPOS_BLOCK 总闸（OnceLock 缓存，热路径不耐受 env 线性扫描——R5152）。
    if crate::inline_block_split::r5227_abspos_block_enabled()
        && !root.writing_mode.is_vertical_block_flow()
        && root
            .children
            .iter()
            .any(|c| (c.is_absolute || c.is_fixed) && c.is_block_level && !c.oof_static_mapped)
    {
        root.oof_static_line_bottom = inline_ctx
            .lines
            .iter()
            .map(|l| l.y + l.height)
            .fold(None::<f32>, |acc, v| Some(acc.map_or(v, |a| a.max(v))));
    }
    // R2467 line-clamp slice 2：镜像 IFC `clamped` 到 LayoutBox，让 paint stored 路径
    //（pure-Ahem，inline_layout 已被 cap 到 n 行）能据此补 ellipsis——stored 路径下
    // paint 看到的行数 ≤ n，旧 `line_ys.len() > max` 判定无法独立触发 ellipsis。
    // 须在 store-gate return 之前设（非 stored 容器也走此，non-stored paint 路径冗余读之）。
    root.line_clamp_clamped = inline_ctx.clamped;
    // R5452（css-overflow-4 §line-clamp）：cap 后保留行底镜像（容器内容坐标）。
    // own-IFC-capped 且未落 inline_layout 的容器（非 pure-Ahem），cross-block walk
    // 尾部按子盒底边重算高度时会缩穿保留行底（inline 子盒底边 = strut 常数盒，
    // block-ellipsis-032：24 → 19.624 实证）；该场点容器高度 = clamp 边界 =
    // 保留行底，postprocess 据此作 extent 下限。标量、store-gate return 之前
    //（同上 non-stored 也走此），paint 零扰动。
    if inline_ctx.clamped {
        root.clamp_kept_line_bottom = inline_ctx
            .lines
            .iter()
            .map(|l| l.y + l.height)
            .fold(None::<f32>, |acc, v| Some(acc.map_or(v, |a| a.max(v))));
    }
    // R5432：整行置换旗标同站点镜像——paint stored 路径清零被置换 glyph + ellipsis
    // 落行首（block-ellipsis-018）。须在 store-gate return 之前（同 2083 注释）。
    root.line_clamp_strut_displaced = inline_ctx.clamp_strut_applied;
    // R5454：justify ellipsis 线尾旗标同站点镜像——realign 把 ellipsis 计入 justify
    // 分配项（gap_count = kept_count，末 gap 落 ellipsis 槽位前），paint 定位须落
    // 线尾 [line_limit − ell, line_limit) 而非紧贴末 glyph（032 box3：ref
    // text-align-last:justify '…' 为独立分配项，紧贴落位差 1 个 gap ≈ 10px）。
    // stored 路径行快照（inline_layout）无 IFC 字段，盒旗标为 stored/Path B 共用
    // 信号；须在 store-gate return 之前（同 2083 注释）。
    root.line_clamp_ellipsis_justify_flush = inline_ctx.clamp_ellipsis_justify_flush;
    // R4417：cap 值存盒——paint Path B（空 styles 重跑 IFC，ruby 页等非 stored 容器）
    // 无行数语义（resolve_line_clamp 对 Auto 恒 None，paint 自身 style 亦不可用），
    // exceeded 截断与省略号须从盒读 cap（auto-with-ruby-005：Path B 6 行全绘、
    // Line 6 未钳制渲染于盒下方）。仅真截断时存，cross-block（postprocess R3768）
    // 语义不受扰（彼处后写为权威）。
    if inline_ctx.clamped
        && let Some(cap) = inline_ctx.line_clamp
    {
        root.line_clamp_cap = Some(cap);
    }
    // R632：存 font_size/line_height/is_ahem/letter_spacing overrides 供 paint Path B 重跑 IFC 用。
    // compute_final 此前不存（仅 remeasure 路径 line 801/935 存），致走 Path B 的容器（非 pure-Ahem，
    // 含 wrap/auto-wrap 多行块）paint IFC override 全空 → line_height fallback 19.2 (16×1.2) 而非
    // CSS line-height，行间距度量错误（R630 修了多行 y 分行，本修复补 line_height 度量）。
    // line_height 不影响行断（mod.rs 注释），但 font_size override 命中会影响 paint IFC
    // char-width 行断——R627 曾 net -15（pre-wrap），R630 后重试（with_line_y 可能吸收）。
    store_font_sizes_from_ifc(&inline_ctx, root, doc, styles);
    // R2197 Phase A slice 3：orphan inline 元素 LayoutBox 回填（gated default-off）。
    // 见 backfill_phasea_orphan_boxes 文档。须在 store-gate return 之前跑（对所有文本容器，
    // 非 stored-path 独占）——IFC 已在 line 916 跑完，inline_ctx.lines 普遍可用。
    backfill_phasea_orphan_boxes(root, doc, styles, node_id, &inline_ctx, context.paint_skip);
    // R3991：并入 run-in 的 LayoutBox 回填 + paint_skip 登记——run-in 元素自身无 taffy 盒
    //（build_subtree 跳过子树收集），其文本由本容器 IFC 片段绘制（node_id = run-in 元素
    // 自身，扁平化收集路径），回填 hit-test/struct-check 可见的代理盒并注册 paint_skip
    // 防双绘（同 orphan 先例）。须在 store-gate return 之前跑。
    backfill_run_in_boxes(root, doc, styles, &inline_ctx, context.paint_skip);
    // R5250：位移表存盒（构建在上方 builder 链处）——非 stored 容器（033-test serif
    // 等）paint 走 Path B（空 styles 重跑），从盒读表注入重跑 IFC 并平移 fragment。
    // 须在 store-gate return 之前。空表不存（Path B 注入空表 = 无分裂无平移，两臂一致）。
    if !inline_ctx.relpos_shifts.is_empty() {
        root.inline_relpos_shifts = Some(Box::new(inline_ctx.relpos_shifts.clone()));
    }
    // R5427：本盒直系行内内容的溢出 span（content-box 系 (max_right, max_bottom)）存盒。
    // **所有**文本容器都写（store-gate return 之前，R5166/R5227 先例区）：非 pure-Ahem
    // 容器不存 inline_layout（非 Ahem 字体度量失真域），paint scrollable_overflow_extent
    // 的行内臂在 stored 行缺席时回退消费此标量（background-attachment-350：默认字体
    // nbsp 长行 200×200 溢出 100×100 盒，local 定位区须见纵向溢出）。只存标量、不落
    // inline_layout——那会翻转 paint use_stored 路径（R5227 同款理由）。行 y/height 纵向、
    // run x+relpos 横向（位移烘焙与 stored 面 line 2186 同口径）；竖排流行进轴为水平、
    // 行盒坐标已重映射，语义不适用不入（R5227 同门）；空行集不存。存面恒写（成本
    // O(行×run) 常数小），消费端受 ZW_INLINE_OVERFLOW_EXTENT 总门。
    // FIXME: direction:rtl / 竖排的负向 span 未建模（无驱动案）。
    if !root.writing_mode.is_vertical_block_flow() && !inline_ctx.lines.is_empty() {
        let max_bottom = inline_ctx.lines.iter().map(|l| l.y + l.height).fold(0.0f32, f32::max);
        let max_right = inline_ctx
            .lines
            .iter()
            .flat_map(|l| l.runs.iter())
            .map(|r| {
                let shift = root
                    .inline_relpos_shifts
                    .as_deref()
                    .and_then(|m| m.get(&r.node_id))
                    .copied()
                    .unwrap_or((0.0, 0.0));
                r.x + shift.0 + r.width
            })
            .fold(0.0f32, f32::max);
        root.inline_overflow_extent = Some((max_right, max_bottom));
    }
    // R5435 slice 2（CSS2 §17.5.3 valign 可用空间＝行高 − 文本块高）：R1717 臂以
    // `height - row_extra` 推导文本块高——auto 高表 row_extra=0 且 cell height 已被
    // position_cells 均衡化为行高，推导恒 avail=0，text-only cell 的 middle/bottom
    // 沉底失效（vertical-align-baseline-003 ref 侧：箭头 cell 停顶部行，slice 1 行高
    // 随动后残差 0.24%）。此处取本容器 IFC（本 pass 已跑，行 y 纵向 content 顶起）
    // 直系行内内容真底，按**均衡化后** content_height 重算 avail 并覆写 valign_offset：
    // 行内最高 cell 与 R1717 值（=row_extra）数值相同，矮 cell 按规范下沉/居中。
    // 须在 store-gate return 之前（非 stored cell 同样生效，R5166 先例区）；仅水平
    // 书写模式（行 y 纵向语义，R5427/R5227 同门）；空行集不入。合成匿名 cell 借宿主
    // 行 node_id，行样式 vertical-align 非 middle/bottom 自然不入臂（其内容为子盒域）。
    // kill-switch `ZW_CELL_VALIGN_IFC_TRUTH=0` 回退 R1717 推导（slice 1 提交态）。
    // LazyLock 快照：per-container 热路径不耐受 env 线性扫描（R5152/R5166 先例）。
    static CELL_VALIGN_IFC_TRUTH: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_CELL_VALIGN_IFC_TRUTH").as_deref() != Ok("0"));
    if is_table_cell
        && !is_vertical_table_cell
        && root.children.is_empty()
        && !inline_ctx.lines.is_empty()
        && matches!(
            style.vertical_align,
            zero_css_parser::values::VerticalAlignValue::Middle
                | zero_css_parser::values::VerticalAlignValue::Bottom
                | zero_css_parser::values::VerticalAlignValue::TextBottom
        )
        && *CELL_VALIGN_IFC_TRUTH
    {
        let text_bottom = inline_ctx.lines.iter().map(|l| l.y + l.height).fold(0.0f32, f32::max);
        let avail = (root.content_height - text_bottom).max(0.0);
        root.valign_offset = match style.vertical_align {
            zero_css_parser::values::VerticalAlignValue::Middle => avail / 2.0,
            _ => avail,
        };
    }
    let is_pure_ahem =
        style.font_family.len() == 1 && style.font_family[0].trim_matches('"').eq_ignore_ascii_case("Ahem");
    let is_floated = !matches!(style.float, FloatValue::None);
    // R1280：含 float 子的容器（[inline 内容 + float] 模式，如 floats-006 的 div1）须存 IFC，
    // 让 paint 走 Path A（真实 styles → 折叠 inline 子用其真实字体度量 + is_ahem_font=true →
    // render v_offset is_ahem 分支正确）。Path B（override maps）对折叠 inline 元素的 is_ahem
    // 不传播 + baseline_offset 非 is_ahem-aware，致混合字体（default 容器 + Ahem span）glyph
    // 位错（floats-006 残余 4.04%）。kill-switch `ZW_FLOAT_INLINE_PAINT=0` 关闭（default-on）。
    let has_float_exclusions = !own_floats.is_empty() || !nested_float_bands.is_empty();
    // R5169：合成匿名 cell 放行 non-Ahem 存储——cell 借宿主行 node_id，行样式（如
    // infer-cells 系列 body monospace）非 pure-Ahem 会拒存 → paint Path B（空 styles
    // 重跑）的字体/推进解析与同页真实 cell 的 stored 度量分歧（090/091 绿层推进
    // 16.9px vs 红层 16.0px，红绿叠层错排）。存 IFC 即冻结 layout 度量（R5167 cell
    // 存储臂同款），paint use_stored 重放，两层逐像素对齐。
    let allow_non_ahem_store = (has_float_exclusions && crate::env_cache::default_on("ZW_FLOAT_INLINE_PAINT"))
        || (root.is_anon_table_cell && crate::table_anon_cell::anon_cell_wrap_enabled())
        // R5475（CSS2 §9.7 float 块化 = BFC 根）：单行 float 容器自身行盒落盘——
        // floats-149 形归因：display:inline 中间层物化 + 子 span 块化 float 后，文本行
        // 真 owner = float span 自身（其 IFC 已产 1 行），旧门「非 pure-Ahem 且无排除带」
        // 拒存 → 全树零行盒，paint Path B 兜视觉但行盒消费面失据（R5470 回退臂挂账主案）。
        // 多行 float 归 R5483 臂放行（下行；关闭态 R355 拒存臂维持）。
        || (is_floated
            && inline_ctx.lines.len() == 1
            && crate::inline::float_own_line_store_enabled())
        // R5483（行盒归属主案多行 float 切片）：多行 float 放行（R5475 行数推广；
        // chromium oracle 单/多行同模型——float 行盒归属自身 IFC 不分行数）。
        || (is_floated
            && inline_ctx.lines.len() > 1
            && crate::inline::float_multiline_store_enabled())
        // CSS Inline Layout 3 §4.1：页面存在 text-box-trim 时允许非 Ahem 水平普通容器落盘
        // stored IFC，供 text_box_trim pass 裁剪并由 paint 复用裁剪后的基线与行高。
        || (context.page_has_text_box_trim && !root.is_multicol && !root.writing_mode.is_vertical_block_flow());
    if (!is_pure_ahem && !allow_non_ahem_store)
        || (is_floated && inline_ctx.lines.len() > 1 && !crate::inline::float_multiline_store_enabled())
        // R6942：multicol 宿主片段盒的 IFC 仅为锚采集（见上方 multicol 早退豁免）——
        // 存储会翻转 region 内容的 paint use_stored 面（列分配与存储行盒冲突域），
        // 一律不落。
        || (root.is_multicol && root.fragment_node_ids.is_some())
    {
        return;
    }

    // 转换 IFC 结果为 InlineLayoutLine/InlineLayoutFragment
    let lines: Vec<InlineLayoutLine> = inline_ctx
        .lines
        .iter()
        .map(|line| InlineLayoutLine {
            y: line.y,
            height: line.height,
            baseline_y: line.baseline_y,
            ascent: line.ascent,
            descent: line.descent,
            fragments: line
                .runs
                .iter()
                .map(|frag| {
                    // R822 Phase 3：per-fragment valign-aware glyph 基线。paint Path A is_ahem
                    // glyph 位图顶 = baseline_y_abs - font_size，故 baseline_y 决定字形基线。
                    // text-bottom ↑ half_leading（对齐父 content-area 底，glyph 上移到 strut 之上）
                    // / text-top ↓ half_leading / sub ↓0.3·fs / super ↑0.3·fs；
                    // baseline/top/bottom/middle = line.baseline_y。配合 R822 line-box 扩展
                    // （apply_vertical_alignment 已把 line-box 撑高、strut 下移）使 div 高度正确。
                    let strut_fs = ((line.ascent - line.height / 2.0) / 0.3).max(0.0);
                    let half_leading = (line.ascent - 0.8 * strut_fs).max(0.0);
                    // R5316：IFC 侧已按父 content area 精确锚定 text-top/text-bottom
                    //（mod.rs R822 Phase 3 写 run.anchored_baseline_y，恒 0 = 未设哨兵
                    // → 旧重建式）。重建式由**扩展后**行度量反推 half_leading，负 leading
                    // 域被钳零失真，仅作未锚定 run（sub/super/baseline 及旗标关臂）的回退。
                    let frag_baseline_y = if frag.anchored_baseline_y != 0.0 {
                        frag.anchored_baseline_y
                    } else {
                        match frag.vertical_align {
                            VerticalAlignValue::TextBottom => line.baseline_y - half_leading,
                            VerticalAlignValue::TextTop => line.baseline_y + half_leading,
                            VerticalAlignValue::Sub => line.baseline_y + 0.3 * frag.font_size,
                            VerticalAlignValue::Super => line.baseline_y - 0.3 * frag.font_size,
                            _ => line.baseline_y,
                        }
                    };
                    // R5250：本 fragment 归因节点的 relative inset 视觉位移（无表/未
                    // 入表 = 零位移）。
                    let shift = root
                        .inline_relpos_shifts
                        .as_deref()
                        .and_then(|m| m.get(&frag.node_id))
                        .copied()
                        .unwrap_or((0.0, 0.0));
                    InlineLayoutFragment {
                        // R5250：relative inset 视觉位移（§9.3.2，纯 inline 非替换盒无
                        // taffy 节点无人施加）——stored fragment 烘焙进存面，paint 端
                        // baseline_y_abs = line_y + f.baseline_y 随之移动。行盒 y 不动
                        //（同线多 span 各自 inset 不同，行级位移无定义）。
                        x: frag.x + shift.0,
                        y: frag.y + shift.1,
                        width: frag.width,
                        height: frag.height,
                        font_size: frag.font_size,
                        is_ahem: frag.is_ahem,
                        is_ahem_font: frag.is_ahem,
                        text: frag.text.clone(),
                        source: frag.source.clone(),
                        letter_spacing: frag.letter_spacing,
                        node_id: Some(frag.node_id),
                        baseline_y: frag_baseline_y + shift.1,
                    }
                })
                .collect(),
        })
        .collect();

    if !lines.is_empty() {
        root.inline_layout = Some(lines);
        root.inline_layout_width = container_width;
    }
}

/// R2197 Phase A slice 3：为 `ZW_PHASEA_MULTI_INLINE` gate 跳过 taffy 节点的 orphan inline
/// 子（childless `<a>`/`<span>`/`<i>`/`<b>` 等）回填 LayoutBox，并登记到 `paint_skip` 集。
///
/// **背景**：tree.rs `build_subtree` 对 multi-inline block 容器的 eligible childless inline
/// 子跳过 taffy 节点（`multi_inline_block_skip`），消除块级栈列（slice 2 修复 19-testpage 等）。
/// 但跳过后这些元素**无 LayoutBox** → `collect_hit_test_nodes` / struct-check（遍历 LayoutBox
/// 树）漏见 orphan `<a>` / `<span>` → 链接 hit-test 失效 + struct 计数错（R2163 回归根因）。
///
/// **本函数**：复用 `compute_final` 已跑的 IFC（`inline_ctx.lines`，line 916）行盒片段几何，
/// 为每个 orphan 元素取其文本后代片段的 bbox 并集，建 LayoutBox 加入 `root.children`，使
/// hit-test / struct-check 经 LayoutBox 树遍历自然见之（修复 R2163）。paint 期其文本/背景已
/// 由父 IFC 片段绘制（R639 part2），故须 `paint_skip` 登记 → Painter 递归跳过，避免双绘。
///
/// **几何精度**：layout 期 IFC 几何对 hit-test bbox **近似充分**（R2165 实证：paint Path B
/// 分歧只影响绘制，不挡 hit-test 近似）。坐标系与 float 子 `c.y` 同帧（注释 line 608：c.y 与
/// IFC 行 y 均相对 root box 顶部一致），故 `line.y + frag.y` 直接作 LayoutBox.y。
///
/// **gate**：与 tree.rs `multi_inline_block_skip` 完全同条件复算（env + HorizontalTb +
/// 非 multicol 上下文 + 非 balancing text-wrap + ≥2 eligible 子），保证只对真实 orphan
/// 容器回填。default-on（R2198；`ZW_PHASEA_MULTI_INLINE=0` kill-switch 回退）。
fn backfill_phasea_orphan_boxes(
    root: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    container_id: NodeId,
    inline_ctx: &crate::inline::InlineFormattingContext,
    paint_skip: &mut std::collections::HashSet<NodeId>,
) {
    // 与 tree.rs `phasea_multi_inline_on` 同条件复算（保证只对真实触发 multi_inline_block_skip
    // 的容器回填，避免对未跳过 taffy 的容器误加孤儿盒）。
    let gate_on = crate::env_cache::default_on("ZW_PHASEA_MULTI_INLINE")
        && matches!(root.writing_mode, zero_style_system::WritingModeValue::HorizontalTb)
        && !crate::tree::container_in_multicol_context(doc, styles, container_id)
        && !crate::tree::container_has_balancing_text_wrap(styles, container_id);
    if !gate_on {
        return;
    }
    // k520（CSS2 §9.2.1.1 匿名块盒）：R109 block-mixed **匿名块片段盒**自身（借宿主
    // 容器 node_id，fragment_node_ids = 本段 inline 项）——其片段项**无 taffy 节点**
    //（tree.rs segments 消费按段建匿名叶，项只入 fragment_registry），且片段盒自身
    // 管线无人建项盒：compute_final scoped IFC 只走存储门（非 pure-Ahem 直接
    // store-gate return）、R3770/R4499 的 6.5 片段臂只增高度、paint Path B 只画行。
    // ⇒ eligible inline 项（span/a/i 等纯文本包裹层）既无 LayoutBox 也无 rect 快照
    // 条目 → gBCR 0×0、hit-test/elementFromPoint/caret 全链不可见（probe6 P1 实证：
    // `<div>​<span>abcd</span><div></div>efg</div>` 的 span 0×0、点选穿到容器）。
    // 与上方 R4490 宿主跳过互补：宿主（fragment_node_ids=None）的 eligible 子由**本
    // 片段盒臂**承接，宿主自身不建（旧宿主 IFC bbox 是 stale 几何）。此处复用本盒
    // 已跑的 fragment-scoped IFC——片段项为 childless inline 时 collect_inline_items
    // 扁平化 TextRun.node_id = **项元素自身**（collect_items 扁平路径），取其片段
    // bbox 并集建 proxy 子盒 + paint_skip 登记（R2197 orphan 同款：文本/背景已由
    // 片段 IFC 绘制，跳过防双绘；hit-test/rect 快照经盒树遍历自然见之）。
    if root.is_r109_block_mixed && root.fragment_node_ids.is_some() {
        let frag_ids = root.fragment_node_ids.clone().unwrap_or_default();
        // 片段项无 per-item taffy（与宿主 ≥2 门语义不同源），单个 eligible 项同样回填。
        for orphan_id in frag_ids
            .into_iter()
            .filter(|&c| crate::tree::phasea_multi_inline_eligible(doc, styles, c))
        {
            let mut min_x = f32::MAX;
            let mut min_y = f32::MAX;
            let mut max_x = f32::MIN;
            let mut max_y = f32::MIN;
            let mut found = false;
            for line in &inline_ctx.lines {
                for frag in &line.runs {
                    if frag.node_id == orphan_id {
                        found = true;
                        let fx = frag.x;
                        let fy = line.y + frag.y;
                        min_x = min_x.min(fx);
                        min_y = min_y.min(fy);
                        max_x = max_x.max(fx + frag.width);
                        max_y = max_y.max(fy + frag.height);
                    }
                }
            }
            if !found {
                // 无文本片段（空元素/atomic 归 R2156 提升臂）：无几何可回填，跳过。
                continue;
            }
            root.children.push(LayoutBox {
                node_id: Some(orphan_id),
                x: min_x,
                y: min_y,
                width: (max_x - min_x).max(0.0),
                height: (max_y - min_y).max(0.0),
                // proxy 盒只服务 hit-test/rect 快照/struct-check，paint 经 paint_skip 跳过。
                ..Default::default()
            });
            paint_skip.insert(orphan_id);
        }
        return;
    }
    // R4490：R109 拆分/块混排宿主跳过——其 eligible inline 子是 **R109 片段项**（由匿名
    // 块片段盒的片段 IFC 渲染 + sync_inline_child_boxes_from_ifc 在片段盒内建正确行位
    // 盒），不是 Phase A 跳 taffy 的 orphan。旧路径仍按宿主 IFC 扫描——该 IFC 把全部
    // inline 行吸收在容器顶（忽略 block 子中断），扫出的 bbox 是 stale 几何（R4489
    // layout dump 实证：容器级代理盒 y 50.6..110.6 与片段盒内正确行盒并存重复）。
    // 跳过后 hit-test/struct 走片段盒内的正确盒，不再有错置几何副本。
    if root.is_r109_split || root.is_r109_block_mixed {
        return;
    }
    // orphan 候选 = 容器的 eligible childless inline 子（与 tree.rs skip 集合一致）。
    let orphan_ids: Vec<NodeId> = doc
        .child_nodes(container_id)
        .into_iter()
        .filter(|&c| crate::tree::phasea_multi_inline_eligible(doc, styles, c))
        .collect();
    // 容器须 ≥2 eligible 子才触发 multi_inline_block_skip（tree.rs:1571）；否则无 orphan。
    if orphan_ids.len() < 2 {
        return;
    }
    // R2197 atomicity 镜像 tree.rs：若容器含非 eligible 的 inline Element 子（如含嵌套元素
    // 子节点的 inline），tree.rs 整容器不 orphan（eligible 子仍保留 taffy LayoutBox）。此处须
    // 同判——否则会对未 orphan 的 eligible 子重复加 LayoutBox（与 taffy 盒重复）。
    let has_non_eligible_inline = doc.child_nodes(container_id).into_iter().any(|c| {
        let Some(node) = doc.get(c) else {
            return false;
        };
        let elem = match &node.kind {
            NodeKind::Element(e) => e,
            _ => return false,
        };
        if elem.local_name().eq_ignore_ascii_case("br") || elem.local_name().eq_ignore_ascii_case("wbr") {
            return false;
        }
        styles.get(&c).is_some_and(|s| {
            matches!(s.display, zero_css_parser::values::DisplayValue::Inline)
                && !crate::tree::phasea_multi_inline_eligible(doc, styles, c)
        })
    });
    if has_non_eligible_inline {
        return;
    }
    for orphan_id in orphan_ids {
        // collect_inline_items 把 childless inline 元素的扁平文本 (`doc.text_content`) 收为
        // TextRun 时，node_id 记为**该元素自身**（collect_items.rs:439 `node_id: child_id`），
        // 非 DOM 文本子节点 id。故按 orphan 元素 id 直接匹配其片段。
        // 扫描 IFC 行盒片段，取 node_id == orphan_id 的片段 bbox 并集（跨行换行时多片段）。
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        let mut found = false;
        for line in &inline_ctx.lines {
            for frag in &line.runs {
                if frag.node_id == orphan_id {
                    found = true;
                    let fx = frag.x;
                    let fy = line.y + frag.y;
                    min_x = min_x.min(fx);
                    min_y = min_y.min(fy);
                    max_x = max_x.max(fx + frag.width);
                    max_y = max_y.max(fy + frag.height);
                }
            }
        }
        if !found {
            // 无文本片段（空 orphan，如 `<span></span>`）：无几何可回填，跳过（struct 计数
            // 对空元素本就无意义；morning-work item-tag 均有文本）。
            continue;
        }
        root.children.push(LayoutBox {
            node_id: Some(orphan_id),
            x: min_x,
            y: min_y,
            width: (max_x - min_x).max(0.0),
            height: (max_y - min_y).max(0.0),
            // orphan 经 paint_skip 跳过绘制，其余字段（border/margin/children 等）默认即可——
            // paint 不读，hit-test/struct-check 只需 node_id + 几何。
            ..Default::default()
        });
        paint_skip.insert(orphan_id);
    }
}

/// R3991（CSS Display 3 §2.3）：并入 run-in 元素的 LayoutBox 回填 + paint_skip 登记。
///
/// build_subtree 对并入态 run-in 跳过 taffy 子树收集（自身无 LayoutBox）→ hit-test /
/// struct-check 漏见。本函数复用本容器已跑的 IFC（run-in 的 inline 内容已被前置收集，
/// TextRun.node_id = run-in 元素自身——collect_items 扁平化路径按元素 id 记），取其片段
/// bbox 并集建代理盒加入 `root.children`，并注册 `paint_skip`（其文本/bg 已由本容器 IFC
/// 片段绘制，跳过避免双绘；同 R2197 orphan 先例）。gate = `root.run_in_prepended.is_some()`
///（与 tree.rs 注册同源）。
fn backfill_run_in_boxes(
    root: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_ctx: &crate::inline::InlineFormattingContext,
    paint_skip: &mut std::collections::HashSet<NodeId>,
) {
    let Some(run_in_id) = root.run_in_prepended else {
        return;
    };
    let _ = styles;
    // 扫描 IFC 行盒片段，取 node_id == run_in_id 的片段 bbox 并集（run-in 内容换行时多片段）。
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    // R4339：含 run-in 片段的行盒底（行级 y+height，非字形 bbox——字形高 < 行高）。
    let mut max_line_bottom = f32::MIN;
    let mut found = false;
    for line in &inline_ctx.lines {
        let mut line_has_run_in = false;
        for frag in &line.runs {
            // 片段 node_id = run-in 元素自身（扁平收集）或其文本子/inline 后代——
            // 两者都在 run-in 子树内（is_descendant），均计入 bbox。
            let in_run_in = frag.node_id == run_in_id
                || doc.parent_node(frag.node_id).is_some_and(|mut p| {
                    loop {
                        if p == run_in_id {
                            return true;
                        }
                        match doc.parent_node(p) {
                            Some(next) => p = next,
                            None => return false,
                        }
                    }
                });
            if in_run_in {
                found = true;
                line_has_run_in = true;
                let fx = frag.x;
                let fy = line.y + frag.y;
                min_x = min_x.min(fx);
                min_y = min_y.min(fy);
                max_x = max_x.max(fx + frag.width);
                max_y = max_y.max(fy + frag.height);
            }
            if line_has_run_in {
                max_line_bottom = max_line_bottom.max(line.y + line.height);
            }
        }
    }
    if !found {
        return;
    }
    // R3992：并入目标是空块（无文本/inline 子）时，taffy 测得容器高 0——run-in 内容
    // 成为该块首行后块高须包含行盒（CSS2.1 §9.2.4），否则后继块上移与 run-in 行重叠
    //（run-in-block-between-001）。仅增高不缩减（taffy 对非空容器的高度已含行盒）。
    // R4333：**仅空容器**（taffy 高 ≈0）回写——非空容器的 taffy 高度已按绝对边
    // 取整含行盒（R4332 起 measure IFC 亦含前缀行），按未取整 ifc_bottom 回写会把
    // 小数高度重新引入流内（run-in-clear-001：合并块 27+18.624 = 45.62 → 无 AA
    // 边框画 3 行 vs ref 2 行 → 1.08% 恒等族根因）。空容器回写维持原值（未取整，
    // run-in-block-between-001 的基线自洽形态——A/B 实证取整反致 1.08→1.73%）。
    let ifc_bottom = inline_ctx.lines.last().map(|l| l.y + l.height).unwrap_or(0.0);
    if root.height <= 0.5 && ifc_bottom > root.height {
        root.content_height = ifc_bottom;
        root.height = ifc_bottom;
    } else if root.height > 0.5
        && max_line_bottom > 0.5
        && !root.children.is_empty()
        && root.node_id.is_some_and(|id| !crate::inline_content::has_inline_content(doc, styles, id))
        // 幂等守卫：补偿后块子 y ≥ 前缀行底，二次进入不再叠加（cached remeasure
        // 路径可能对同一 LayoutBox 树重入 compute_final）。
        && root.children.iter().filter(|c| !c.is_absolute && !c.is_fixed).any(|c| c.y < max_line_bottom)
    {
        // R4339：有块级子的合并目标——taffy 对容器直属文本结构性盲区（容器挂 taffy
        // 子时 measure 永不触发，R4336 同律第三形态），run-in 前缀行未参与 taffy
        // 堆叠 → 目标盒少一行、块子与 run-in 行重叠（run-in-basic-005：target h=41
        // 只含块子 37+边框 4，代理行叠在 y=10 与块子同位；ref = [run-in 行][块子] 两段
        // 堆叠）。补偿 = 增高一行 + in-flow 子整体下移前缀行高（run-in 行占首行）。
        // 行高取 run-in 片段 bbox 底 max_y 而非 ifc_bottom——后者含块子边界产生的
        // 空行伪影（basic-005 实测 ifc_bottom=37.2=2 行，真前缀行仅 18.624）。
        // 仅限无自身 inline 内容的目标（has_inline_content=false）——目标自带 inline
        // 内容时 IFC 含非前缀行，bbox 底非纯前缀行高，不适用。
        root.content_height += max_line_bottom;
        root.height += max_line_bottom;
        for child in &mut root.children {
            if !child.is_absolute && !child.is_fixed {
                child.y += max_line_bottom;
            }
        }
    }
    root.children.push(LayoutBox {
        node_id: Some(run_in_id),
        x: min_x,
        y: min_y,
        width: (max_x - min_x).max(0.0),
        height: (max_y - min_y).max(0.0),
        // run-in 经 paint_skip 跳过自身绘制（文本由本容器 IFC 绘制），hit-test/struct-check
        // 只需 node_id + 几何（同 orphan 代理盒）。
        ..Default::default()
    });
    paint_skip.insert(run_in_id);
}

/// R4489：R109 匿名块片段叶的**片段级 IFC 测量**（taffy measure 闭包臂）。
///
/// 匿名块片段叶（`fragment_registry[taffy_node]` = 片段 DOM 节点集）此前按 ctx_node
/// （片段首个文本节点）走 [`measure_text_content`] 的 Text-arm 快捷路径——单行高取
/// `line_height` 常数比，与真实行盒（IFC 排版结果，paint/compute_final 重测消费的
/// 同一语义）亚像素分歧（Times 16px：18.6 vs 18.0）。test 页 anon 片段 + ref 页普通
/// 文本块的不对称页面上，0.6px/行错相位把后继块整体推移（run-in-*-between-003 族
/// 1.01% 阈界破口；insert-block-n-inlines 族的 element-only 片段曾按宿主全文本测成
/// 双行高，同域）。
///
/// 本函数按**片段 IFC**测量（与 compute_final R3770 重测同源）：Definite 宽返回
/// `Some(行盒总高)`；intrinsic 查询（Min/MaxContent）返回 `None`（调用方走旧 Text-arm
/// 快捷路径，intrinsic 面行为不变）。`host_id` = 片段宿主（R109 拆分/块混排容器，
/// 调用方经 `split_parents ∪ block_mixed_parents` 解析），作片段 IFC 的样式继承
/// 上下文（与 R3770 重测的 dom_id 同语义）。kill-switch `ZW_FRAGMENT_MEASURE=0`。
pub(crate) fn try_measure_fragment_segment(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    host_id: NodeId,
    item_node_ids: &[NodeId],
    known_dimensions: Size<Option<f32>>,
    available_space: Size<AvailableSpace>,
    inline_fonts: InlineFontContext<'_>,
) -> Option<(Size<f32>, Option<f32>)> {
    if !crate::env_cache::default_on("ZW_FRAGMENT_MEASURE") {
        return None;
    }
    // R5245：intrinsic 查询也按片段 IFC 测量（旧仅 Definite 宽参与，intrinsic 落回
    // measure_text_content 文本节点臂——其整串 shaped 测量对混排文本系统性偏窄
    //（bidi-breaking-001 set 4「א + - × ÷」59.4 应 ~107）且多节点片段只测首个文本子，
    // float 宿主 shrink-to-fit 据此收缩过窄、片段多折行）。查询宽度映射同
    // measure_text_content R428 惯例：MaxContent = INFINITY（最宽行）、MinContent = 0
    //（最宽不可拆单元独占一行）。
    let is_intrinsic_query = matches!(
        available_space.width,
        AvailableSpace::MaxContent | AvailableSpace::MinContent
    );
    let width = known_dimensions.width.or(match available_space.width {
        AvailableSpace::Definite(w) => Some(w),
        AvailableSpace::MaxContent => Some(f32::INFINITY),
        AvailableSpace::MinContent => Some(0.0),
    })?;
    if item_node_ids.is_empty() {
        return None;
    }
    let mut inline_ctx = InlineFormattingContext::new(width)
        .with_no_wrap(resolve_no_wrap_for_ifc_measure(styles.get(&host_id)))
        .with_preserve_whitespace(resolve_preserve_for_ifc_measure(styles.get(&host_id)))
        .with_break_at_newline(resolve_break_at_newline_for_ifc_measure(styles.get(&host_id)));
    inline_ctx.set_fragment_node_ids(item_node_ids.to_vec());
    inline_ctx = configure_inline_fonts(inline_ctx, inline_fonts, false);
    inline_ctx.layout(doc, host_id, styles);
    // intrinsic 查询回报内容固有宽（片段最右缘，同 measure_text_content 的
    // measured_width 口径）；Definite 维持透传（taffy 以已知宽消费）。
    let out_width = if is_intrinsic_query {
        inline_ctx
            .all_fragments()
            .iter()
            .map(|fragment| fragment.x + fragment.width)
            .fold(0.0_f32, f32::max)
    } else {
        width
    };
    // R6922G10c（css-flexbox-1 §8.3 + CSS2 §10.8.1）：段首行基线随段测量产出，
    // 与主路径 measure_text_content_with_baseline 同口径（IFC 首行 line.y +
    // baseline_y，内容系；段叶盒 = 宿主内容盒内的行段盒，无自身 padding/border，
    // taffy 子基线 border-box 相对约定下原值即 border 系）。过滤器语义同主路径
    // R6922G10：原子盒 run（text 空、font_size 0、有尺寸）计入——原子盒段（空
    // inline-block 行）基线 = 行 max 原子盒底缘语义位，容器 flex item 经
    // block.rs 首流内子链传导（flex-align-baseline-overflow-001 div 链基线 =
    // 首 span 底缘 20）；无字形段（br 段）维持 None 合成基线（ZW 空行盒度量
    // 未按基线语义校准，主路径同约定）。竖排宿主段不导出 y 基线（段 IFC 恒
    // 横排，行坐标物理语义错位，维持合成）。
    let host_vertical = styles
        .get(&host_id)
        .is_some_and(|s| s.writing_mode.is_vertical_block_flow());
    let first_baseline = if host_vertical {
        None
    } else {
        inline_ctx
            .lines
            .first()
            .filter(|line| {
                line.runs.iter().any(|f| {
                    f.text.chars().any(|c| !c.is_whitespace())
                        || (f.font_size == 0.0 && (f.width > 0.0 || f.height > 0.0))
                })
            })
            .map(|line| line.y + line.baseline_y)
    };
    Some((
        Size {
            width: out_width,
            height: inline_ctx.total_height(),
        },
        first_baseline,
    ))
}

/// T112 layout 探针：measure 调用归桶薄包装（计数 + 墙钟）。探针禁用时
/// `stage_start` 返回 `None`，一次布尔判零零开销；分桶由 thread_local pass
/// 标记决定（taffy 三趟 compute 前由 engine 置位，pass 外调用落
/// `measure_other`——sizing pass 借用测量等带内其他测量面），语义见
/// `crate::layout_probe` 模块文档。
/// measure 文本测量结果代际备忘：同一次 `compute_with_img_intrinsic` 内，同一
/// 文本节点/约束/字体上下文（按入参指针与约束编码）重复测量直接复用结果。
/// `engine::compute_with_img_intrinsic` 入口清空，保证跨 compute 无 stale。
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct MeasureMemoKey {
    doc: usize,
    styles: usize,
    img: usize,
    dom_id: NodeId,
    known_w: Option<u32>,
    known_h: Option<u32>,
    avail_w: (u8, u32),
    avail_h: (u8, u32),
    run_in: Option<NodeId>,
    taffy_ar: Option<u32>,
    metric_provider: usize,
    advance_source: usize,
    resolver: usize,
    font_overrides: usize,
}

fn measure_avail_key(v: AvailableSpace) -> (u8, u32) {
    match v {
        AvailableSpace::Definite(f) => (0, f.to_bits()),
        AvailableSpace::MinContent => (1, 0),
        AvailableSpace::MaxContent => (2, 0),
    }
}

thread_local! {
    static MEASURE_MEMO: std::cell::RefCell<HashMap<MeasureMemoKey, (Size<f32>, MeasureBaselines)>> =
        std::cell::RefCell::new(HashMap::new());
    static MEASURE_MEMO_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// 进入单次 `compute_with_img_intrinsic` 的 measure 备忘作用域（RAII 退出清零）。
pub(crate) struct MeasureMemoGuard;

pub(crate) fn measure_memo_guard() -> MeasureMemoGuard {
    MEASURE_MEMO_DEPTH.with(|depth| {
        let next = depth.get().saturating_add(1);
        depth.set(next);
        if next == 1 {
            MEASURE_MEMO.with(|slot| slot.borrow_mut().clear());
        }
    });
    MeasureMemoGuard
}

impl Drop for MeasureMemoGuard {
    fn drop(&mut self) {
        MEASURE_MEMO_DEPTH.with(|depth| {
            let next = depth.get().saturating_sub(1);
            depth.set(next);
            if next == 0 {
                MEASURE_MEMO.with(|slot| slot.borrow_mut().clear());
            }
        });
    }
}

#[inline]
fn measure_memo_active() -> bool {
    MEASURE_MEMO_DEPTH.with(|depth| depth.get() > 0)
}

/// 刀 L1b 诊断：measure memo 命中/未命中计数（env 组合窗读数定位 measure 段余
/// 量——miss 占比高 = 每代 DOM 变异致键变化（真测量），无廉价余量；miss 低 =
/// memo 门未覆盖（可扩容收割））。进程级累积，env 组合窗起点读差值。
pub(crate) static MEASURE_MEMO_HITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static MEASURE_MEMO_MISSES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[allow(clippy::too_many_arguments)] // 与被包装函数同参
pub(crate) fn measure_text_content_with_baseline(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    dom_id: NodeId,
    known_dimensions: Size<Option<f32>>,
    available_space: Size<AvailableSpace>,
    img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
    inline_fonts: InlineFontContext<'_>,
    // R4332：本容器首行并入的 run-in 元素（r109.run_in_prepended 注册表查询结果）——
    // 测量 IFC 须前置收集其 inline 内容（否则后继块少算一行，见 IFC 构造处注释）。
    run_in_prepended: Option<NodeId>,
    // 刀k531（css-sizing-4 §5.2）：taffy 侧生效固有比（树构建 R2172/发布 ratios
    // 注入或 CSS aspect-ratio）——img 叶 content 高测量传送高所需（见 inner 臂）。
    taffy_ar: Option<f32>,
) -> (Size<f32>, MeasureBaselines) {
    let __probe_t = crate::layout_probe::stage_start();
    let memo_active = measure_memo_active();
    let key = MeasureMemoKey {
        doc: doc as *const Document as usize,
        styles: styles as *const HashMap<NodeId, ComputedStyle> as usize,
        img: img_intrinsic_sizes as *const HashMap<NodeId, (f32, f32)> as usize,
        dom_id,
        known_w: known_dimensions.width.map(f32::to_bits),
        known_h: known_dimensions.height.map(f32::to_bits),
        avail_w: measure_avail_key(available_space.width),
        avail_h: measure_avail_key(available_space.height),
        run_in: run_in_prepended,
        taffy_ar: taffy_ar.map(f32::to_bits),
        metric_provider: inline_fonts
            .metric_provider
            .map(|p| p as *const _ as usize)
            .unwrap_or(0),
        advance_source: inline_fonts.advance_source.map(|p| p as *const _ as usize).unwrap_or(0),
        resolver: inline_fonts.resolver.map(|p| p as *const _ as usize).unwrap_or(0),
        font_overrides: inline_fonts.font_overrides.map(|p| p as *const _ as usize).unwrap_or(0),
    };
    if memo_active && let Some(hit) = MEASURE_MEMO.with(|slot| slot.borrow().get(&key).copied()) {
        crate::layout_probe::note_measure(__probe_t);
        MEASURE_MEMO_HITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        return hit;
    }
    if memo_active {
        MEASURE_MEMO_MISSES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    let __probe_r = measure_text_content_with_baseline_inner(
        doc,
        styles,
        dom_id,
        known_dimensions,
        available_space,
        img_intrinsic_sizes,
        inline_fonts,
        run_in_prepended,
        taffy_ar,
    );
    if memo_active {
        MEASURE_MEMO.with(|slot| {
            slot.borrow_mut().insert(key, __probe_r);
        });
    }
    crate::layout_probe::note_measure(__probe_t);
    __probe_r
}

/// 原实现（T112 探针包装器引入时整体改名搬运，函数体零改动）。
#[allow(clippy::too_many_arguments)] // R4332：run_in_prepended 为可选语义注入，不宜并包
fn measure_text_content_with_baseline_inner(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    dom_id: NodeId,
    known_dimensions: Size<Option<f32>>,
    available_space: Size<AvailableSpace>,
    img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
    inline_fonts: InlineFontContext<'_>,
    // R4332：本容器首行并入的 run-in 元素（r109.run_in_prepended 注册表查询结果）——
    // 测量 IFC 须前置收集其 inline 内容（否则后继块少算一行，见 IFC 构造处注释）。
    run_in_prepended: Option<NodeId>,
    // 刀k531：taffy 侧生效固有比（同 pub fn 注）。
    taffy_ar: Option<f32>,
) -> (Size<f32>, MeasureBaselines) {
    let font_metric_provider = inline_fonts.metric_provider;
    let advance_source = inline_fonts.advance_source;
    let font_resolver = inline_fonts.resolver;
    // R2251 content-visibility:hidden → size containment：元素内容（直属文本）不贡献
    // 尺寸，测量返回 0。（子元素已在 build_subtree 跳过，不入 taffy 树，故不经此回调。）
    // 文本节点（匿名 flex/grid item）的 dom_id 在 styles 中无条目 → 不受影响。
    // kill-switch `ZW_CONTENT_VISIBILITY`，default-on。
    if crate::inline::content_visibility_enabled()
        && styles
            .get(&dom_id)
            .is_some_and(|s| s.content_visibility_hidden_effective())
    {
        return (Size::ZERO, MeasureBaselines::NONE);
    }

    // R3992（CSS Display 3 §2.3）：并入态 run-in 的 leaf 盒内容为 0——其 inline 内容已
    // 被后继块的 IFC 前置收集渲染，自身 box 若按 DOM 文本子测量出高度，会在 taffy 流中
    // 占一行把后继块推下（run-in-basic-001：target 整体下移 19px，ref 无此盒）。判定与
    // build_subtree 分派同源（同 gate 同谓词，双路径一致）。
    if crate::env_cache::default_on("ZW_RUN_IN")
        && styles
            .get(&dom_id)
            .is_some_and(|s| matches!(s.display, zero_css_parser::values::DisplayValue::RunIn))
        && crate::tree::run_in_following_block_sibling(doc, styles, dom_id).is_some()
    {
        return (Size::ZERO, MeasureBaselines::NONE);
    }

    // R4034b（CSS Containment 1 §3）：contain:size → 元素按「无内容」sized——本回调是
    // 内容测量，containment 下内容（含 R4034 后被正确识别的 nbsp 文本）不贡献尺寸，
    // 返回 CIS 替代值（无 CIS = 0）。此前 nbsp 被 trim() 误判无内容而「巧合正确」
    //（contain-animation-001：contain:strict abspos div 测出 nbsp 行高 116 → 216 高
    // 红底露出）。CIS 替代与 R4008 converter/测量面同语义（css-sizing-4
    // §intrinsic-size-override）。
    // 豁免表单控件（input/select/textarea）——其尺寸是 UA widget chrome + 既有
    // 内容回退行为，containment 语义由 widget 自身处理（contain-size-select-elem-002/004：
    // contained select 塌 0 vs 空 select 默认高，双页失配实证）。
    // R4060：**button 不豁免**——chromium 对 contained button 按规范折叠内容
    //（contain-size-button-002：contained button 应 border-only 34 高，旧实现 117 =
    // 内容 100 泄漏；button 的 UA 样式无 min-height 强制，containment 折叠其内容后
    // 自然余 chrome padding/border，与 select 的「控件默认高」语义不同）。
    if let Some(s) = styles.get(&dom_id)
        && s.contain.has_size()
        && !doc.get(dom_id).is_some_and(|n| match &n.kind {
            NodeKind::Element(e) => matches!(e.local_name(), "input" | "select" | "textarea"),
            _ => false,
        })
    {
        let cis = |v: &Option<zero_css_parser::values::LengthValue>| -> f32 {
            v.as_ref()
                .and_then(|l| crate::intrinsic_sizing::resolve_intrinsic_real_length(l, s))
                .unwrap_or(0.0)
        };
        return (
            Size {
                width: cis(&s.contain_intrinsic_width),
                height: cis(&s.contain_intrinsic_height),
            },
            MeasureBaselines::NONE,
        );
    }

    // 刀k38452（css-sizing-3 #intrinsic-sizes）：input button/submit/reset 的固有内容
    // = value 标签文本（appearance:none 后控件内容即标签）——flex/grid §4.5 automatic
    // minimum 的 content size suggestion 源头（flex-item-compressible：
    // value="XXXXXXX" 地板 140）。text/range 等其余控件与空值控件维持回 0；submit/reset
    // 无 value 时的 UA 默认标签（"Submit"等）未模拟，暂回 0（FIXME: UA 默认标签面）。
    let form_label_text: Option<String> = doc.get(dom_id).and_then(|node| match &node.kind {
        NodeKind::Element(e) if e.local_name() == "input" => {
            let typ = e.get_attribute("type").map(|t| t.to_ascii_lowercase());
            if matches!(typ.as_deref(), Some("button" | "submit" | "reset")) {
                let v = e.get_attribute("value").unwrap_or_default().trim().to_string();
                (!v.is_empty()).then_some(v)
            } else {
                None
            }
        }
        _ => None,
    });

    // 检查是否为文本节点（匿名 flex/grid item）
    // 在 flex/grid 容器中，文本节点被包装为匿名 taffy 节点参与布局。
    // k38452：表单控件标签文本并入同臂——字体/测量机器与文本节点同语义
    //（控件自身 computed style 供字号/字体，styles.get(dom_id) 命中自身）。
    // 竖排控件（writing-mode vertical-lr/rL 的 button/submit/reset）标签物理口径
    // 须转置——水平 IFC 测量（行内 extent=宽、行高=高）与竖排物理轴互换。
    let form_label_vertical = form_label_text.is_some()
        && styles
            .get(&dom_id)
            .is_some_and(|s| s.writing_mode.is_vertical_block_flow());
    let arm_text: Option<String> = form_label_text.or_else(|| {
        doc.get(dom_id).and_then(|node| match &node.kind {
            NodeKind::Text(text_data) => Some(text_data.content.trim().to_string()),
            _ => None,
        })
    });
    if let Some(text) = arm_text {
        if text.is_empty() {
            return (Size::ZERO, MeasureBaselines::NONE);
        }
        // CSS Pseudo 4: generated-content text uses the computed style of its
        // pseudo element. Normal DOM text nodes still inherit from their parent.
        let parent_style = styles
            .get(&dom_id)
            .or_else(|| doc.parent_node(dom_id).and_then(|pid| styles.get(&pid)));
        let (font_size, line_height) =
            crate::inline::resolve_font_metrics_with_provider(parent_style, font_metric_provider);
        let is_ahem = parent_style
            .map(|s| {
                s.font_family
                    .iter()
                    .any(|f| f.trim_matches('"').eq_ignore_ascii_case("Ahem"))
            })
            .unwrap_or(false);
        let fallback_font_ids;
        let ordered_font_ids: &[u32] = if crate::inline::shaped_fallback_enabled() {
            &[]
        } else if let Some(ids) = inline_fonts
            .font_overrides
            .and_then(|overrides| overrides.ids.get(&dom_id))
        {
            ids
        } else {
            fallback_font_ids = parent_style
                .zip(font_resolver)
                .map(|(style, resolver)| {
                    crate::font_resolution::resolve_font_ids_for_style(
                        resolver,
                        &style.font_family,
                        &style.font_weight,
                        &style.font_style,
                        style.font_stretch,
                    )
                })
                .unwrap_or_default();
            &fallback_font_ids
        };
        let font_id = ordered_font_ids.first().copied().or_else(|| {
            parent_style.and_then(|style| {
                style
                    .font_family
                    .iter()
                    .find_map(|family| {
                        let bare = family.trim_matches('"').trim_matches('\'');
                        font_resolver.and_then(|resolver| {
                            resolver.get(bare).copied().or_else(|| {
                                resolver
                                    .iter()
                                    .find(|(name, _)| name.eq_ignore_ascii_case(bare))
                                    .map(|(_, id)| *id)
                            })
                        })
                    })
                    .or_else(|| font_metric_provider.and_then(|provider| provider.font_id_of(&style.font_family)))
            })
        });
        // ZRG-2026-08-15 修复 A：generic run 也走真实测量（hmtx，经 advance
        // source 的 generic 分支）——intrinsic sizing 与绘制宽度一致；author
        // run 维持 shaped 语义不变。
        let shaped_measure_eligible = !is_ahem
            && parent_style.is_none_or(|style| {
                matches!(style.direction, zero_style_system::DirectionValue::Ltr)
                    && matches!(style.writing_mode, WritingModeValue::HorizontalTb)
            });

        // 包含 letter-spacing：CSS 规范中 letter-spacing 适用于每个字符
        let letter_spacing: f32 = parent_style
            .map(|s| match &s.letter_spacing {
                zero_style_system::property::types::LengthValue::Px(v) => *v as f32,
                other => zero_style_system::computed::resolve_length(other, font_size as f64, None, None) as f32,
            })
            .unwrap_or(0.0);
        let measure_shaped = |value: &str| {
            let source = advance_source.expect("shaped measurement requires an advance source");
            if ordered_font_ids.is_empty() {
                source.measure_text(value, font_id, font_size, is_ahem)
            } else {
                source.measure_text_with_font_context(
                    value,
                    ordered_font_ids,
                    font_size,
                    is_ahem,
                    parent_style
                        .map(|style| &style.font_size_adjust)
                        .unwrap_or(&zero_style_system::FontSizeAdjustValue::None),
                    parent_style
                        .map(|style| &style.font_variation_settings)
                        .unwrap_or(&zero_style_system::FontVariationSettingsValue::Normal),
                )
            }
        };
        // R1750：respect available_space MinContent —— bare-text 匿名 flex/grid item 的
        // min-width:auto（CSS Flexbox §4.5）须取 min-content（最宽不可拆词）非 max-content
        //（全文本累加）。旧实现恒返全文本宽 → taffy 把 min-size:auto 算成 max-content → flex
        // item 无法收缩到最宽词以下（flex-minimum-width-flex-items 谱系 + grid item min-size）。
        // MaxContent/Definite 行为不变（单行全文本累加）。
        let measured_width: f32 = if matches!(available_space.width, AvailableSpace::MinContent) {
            text.split(char::is_whitespace)
                .filter(|word| !word.is_empty())
                .map(|word| {
                    if shaped_measure_eligible && letter_spacing == 0.0 && advance_source.is_some() {
                        measure_shaped(word)
                    } else {
                        word.chars()
                            .map(|ch| crate::inline::estimate_char_width(ch, font_size, is_ahem) + letter_spacing)
                            .sum::<f32>()
                    }
                })
                .fold(0.0f32, f32::max)
        } else if shaped_measure_eligible && letter_spacing == 0.0 && advance_source.is_some() {
            measure_shaped(&text)
        } else {
            text.chars()
                .map(|ch| crate::inline::estimate_char_width(ch, font_size, is_ahem) + letter_spacing)
                .sum()
        };

        // 刀k38452：竖排控件标签物理转置——裸文本快路测的是行内 extent（宽）与
        // 行高（高），vertical 写向控件的物理真值互换（物理高=行内 extent、物理宽=
        // 行柱宽=行高）。仅表单标签臂门控；匿名文本节点竖排面行为不变。
        let (label_width, label_height) = if form_label_vertical {
            (line_height, measured_width)
        } else {
            (measured_width, line_height)
        };
        return (
            Size {
                width: known_dimensions.width.unwrap_or(label_width),
                height: known_dimensions.height.unwrap_or(label_height),
            },
            MeasureBaselines::NONE,
        );
    }

    // R4333：并入 run-in 前缀的容器**视作有 inline 内容**——空块合并目标（run-in-block-between-001）
    // 此前在此早退，R4332 的前缀注入（下方 set_run_in_prepended）永不执行 → taffy 测高 0，
    // 只能靠 backfill_run_in_boxes 事后回写未取整行高；而後继块的 taffy 高度已按「前块高 0」
    // 的错误相位网格取整，回写把亚像素错相位固化进流内（ref 页普通块 19/18 vs test 18.6/19 的
    // 1.08% 恒等族签名）。放行后测量 IFC 含前缀行，taffy 对整页一次性取整，相位一致。
    // R5275（css-text-3 §3 + css-sizing-3 §10.3.5）：preserve 容器的纯空白文本是保留
    // 内容——has_direct_text 的 is_collapsible_ws 判空不看 white-space 上下文，纯 tab/
    // 空格 div 被误判无 inline 内容 → 本空叶分支回报 0 宽 → taffy 给 float/intrinsic
    // 尺寸 0，shrink_pure_text_floats 只缩不扩（扩臂要求非文本 Σ>0）宽停 0（active-
    // selection-063 float 盒整缺实证；混合文本正常 = 下游 measure 链路无缺）。放行走
    // IFC 测量：下方 measure_preserve 链路按保留空白计宽计高（R1935/R4416 同源，tab
    // 片段 width=tab_advance 参与 extent）。ZW_MEASURE_PRESERVE=0 时同关（回退旧口径）。
    let preserve_ws_text = crate::env_cache::default_on("ZW_MEASURE_PRESERVE")
        && crate::inline_content::has_preserved_ws_text(doc, styles, dom_id);
    // R6922（css-writing-modes-3 §7.1 + css-flexbox-1 §5.1）：正交 flex 根物理帧域
    // 判定——任一祖先为正交 flex 根（自身 vertical 写向 flex 容器且父 htb，与
    // tree.rs is_r6922_flex_root 同谓词；tree.rs 域旗随 build 递归传播，整棵 item
    // 子树保持物理帧、域内嵌套竖排块不再交换，故测量侧上行到根而非止于首个竖排
    // 祖先）。域内叶 IFC 按**自身取向**排版（htb 叶横排 / 竖排叶竖排）并返回
    // honest 物理口径（无交换转置）——旧路径按父取向跑 IFC 且 viv 交换帧消费，
    // 域内两者皆错层：vertical IFC 在 INFINITY 约束下列 x 右缘锚定 →
    // measured_width = INFINITY → flex inf−inf = NaN / fit-content 钳定值塌 0
    //（align-items-baseline-vert-rl-column-horz-items offsetTop NaN、
    // flex-one-sets-flex-basis-to-zero-px want 14 got 0 实证；R5456 仅治 float/abs
    // 收缩叶，块级 flex item 为本刀驱动案）。contents 包装等 build 父≠DOM 父边界
    // FIXME（与 parent_writing_mode 口径同源，罕见）。空叶 baseline 合成消费见
    // 下方早返臂。
    let in_r6922_zone = {
        let mut zone = false;
        let mut cursor = doc.parent_node(dom_id);
        while let Some(ancestor) = cursor {
            if let Some(s) = styles.get(&ancestor)
                && s.writing_mode.is_vertical_block_flow()
                && matches!(s.display, DisplayValue::Flex | DisplayValue::InlineFlex)
                && doc
                    .parent_node(ancestor)
                    .and_then(|pid| styles.get(&pid))
                    .is_some_and(|ps| matches!(ps.writing_mode, WritingModeValue::HorizontalTb))
            {
                zone = true;
                break;
            }
            cursor = doc.parent_node(ancestor);
        }
        zone
    };
    if !has_inline_content(doc, styles, dom_id) && !preserve_ws_text && run_in_prepended.is_none() {
        // 无行内内容的叶节点（如空的 flex/grid 子元素）：
        // 尺寸来自 known_dimensions（taffy 已知的尺寸），
        // 回退到 CSS computed style 的显式 width/height。
        // 注意：taffy flexbox 在 measure callback 中会将主轴 known_dimensions 设为 None
        // （因为主轴尺寸由 flex 布局控制），所以需要从 computed style 获取。
        // 但当 available_space 指示「内容测量」（MinContent/MaxContent，用于 CSS Flexbox
        // §4.5 min-size:auto 的 content size suggestion，或 grid 轨道 intrinsic sizing）时，
        // taffy 传 None 主轴是为了测量「忽略显式尺寸的纯内容尺寸」——空叶节点的内容为 0。
        // 此处不能再回退到显式 width/height（否则空 flex item 的 min-size:auto = 显式宽，
        // flex-shrink 永不收缩，flex-shrink-001/002/003/006/007/008 FAIL）。显式尺寸已由
        // converter 写入 taffy style.size，由 taffy 自行应用，measure 仅汇报内容。
        let style = styles.get(&dom_id);
        let measuring_content_w = matches!(available_space.width, AvailableSpace::MinContent)
            || matches!(available_space.width, AvailableSpace::MaxContent);
        let measuring_content_h = matches!(available_space.height, AvailableSpace::MinContent)
            || matches!(available_space.height, AvailableSpace::MaxContent);
        // R4008（css-sizing-4 §intrinsic-size-override）：contain:size 叶在 intrinsic
        // 测量（max-content/min-content）下内容为 0，但 contain-intrinsic-size 是固有
        // 尺寸的**替代值**——intrinsic 测量须回报 CIS（002：max-content 父含 CIS 111 宽子
        // → 父 113 应 4；019 fit-content；024 grid max-content）。显式 width/height 已由
        // converter 处理（used-size 面），此处补 intrinsic 测量面。CIS 缺失/非 definite
        // → None → 旧行为 0（零回归）。
        let cis_intrinsic = |cis: Option<&LengthValue>| -> Option<f32> {
            let s = style?;
            if !s.contain.has_size() {
                return None;
            }
            cis.and_then(|v| resolve_definite_real_length(v, s))
        };
        let cis_w = style.and_then(|s| s.contain_intrinsic_width.as_ref());
        let cis_h = style.and_then(|s| s.contain_intrinsic_height.as_ref());
        // R5329（css-sizing-3 / css-flexbox-1 §4.5）：替换内容叶（img）的固有尺寸——
        // min-content/max-content 测量下替换元素的内容**不是 0**而是固有尺寸
        //（css-sizing-3：replaced element 的 min-content/max-content = intrinsic
        // size），空叶分支「无内容回 0」不适用于替换内容。taffy flexbox 的 automatic
        // minimum size fallback（§4.5）用该测量 maybe_min(显式 main size) 实现
        // specified/content size suggestion 取小：回 0 → min-size:auto 塌 0，item
        // 缩进容器（flex-minimum-width-flex-items-005/006：img width:100px 在 10px
        // 容器缩到 ~10px 实证）。taffy compute/leaf.rs 自加 padding/border，此处报
        // content-box 固有值；Definite 测量面维持显式 width/height 回退不变。仅 img
        // 登记表（svg 的 ratio-only/no-ratio 信号走 converter aspect_ratio/默认对象
        // 尺寸面，不经此表）。
        let replaced_leaf_intrinsic = if matches!(
            doc.get(dom_id).map(|node| &node.kind),
            Some(NodeKind::Element(e)) if e.local_name() == "img"
        ) {
            img_intrinsic_sizes.get(&dom_id).copied()
        } else {
            None
        };
        let explicit_w = known_dimensions.width.or_else(|| {
            if measuring_content_w {
                // 百分比 max-width 在不定宽 min-content 下循环：width:auto 的替换叶
                // 贡献 0，flex 才能按 flex 比例收缩，而不是被固有宽撑住。
                // MaxContent 仍回固有宽。显式 width 不走此臂（R5329 specified suggestion）。
                // https://drafts.csswg.org/css-sizing-3/#percentage-sizing
                if matches!(available_space.width, AvailableSpace::MinContent)
                    && crate::replaced_pct_max::replaced_pct_max_width_enabled()
                    && style.is_some_and(crate::replaced_pct_max::cyclic_percent_max_width)
                {
                    return Some(0.0);
                }
                // R4008：仅 contain:size（CIS 替代固有尺寸）参与 content 测量；
                // 无 containment 时显式 width 不回填（min-size:auto 的 content
                // suggestion 须为纯内容宽——flex-shrink-001 族回归守卫）。
                // R5329：替换内容叶回固有尺寸——固有尺寸即替换元素的「纯内容宽」，
                // 与显式 size 的取小钳由 taffy 侧 §4.5 完成。
                return cis_intrinsic(cis_w).or(replaced_leaf_intrinsic.map(|(w, _)| w));
            }
            style.and_then(|s| resolve_definite_real_length(&s.width, s))
        });
        let explicit_h = known_dimensions.height.or_else(|| {
            if measuring_content_h {
                // 刀k531（css-sizing-3 §intrinsic-sizes / css-sizing-4 §5.2）：img 叶
                // content 高测量在已知定宽＋生效固有比下先报**传送高**（transferred
                // size = width/ratio）——块容器 auto 高链经 MaxContent 测子叶，R5329
                // 的 pixmap 高回退（usvg 伪固有）把 viewBox-only/ComputedIntrinsic
                // 形的传送高塌成 0 或 100（svg-in-img-percentage face ③）。CIS
                // （contain:size 替代固有尺寸）仍最优先（R4008 语义不变）。
                if let (Some(w), Some(r)) = (known_dimensions.width, taffy_ar)
                    && r.is_finite()
                    && r > 0.0
                    && matches!(
                        doc.get(dom_id).map(|node| &node.kind),
                        Some(NodeKind::Element(e)) if e.local_name() == "img"
                    )
                {
                    if let Some(cis) = cis_intrinsic(cis_h) {
                        return Some(cis);
                    }
                    return Some(w / r);
                }
                // R5329：对称 width——column flex/grid 的 min-content 高测量取固有高。
                return cis_intrinsic(cis_h).or(replaced_leaf_intrinsic.map(|(_, h)| h));
            }
            style.and_then(|s| resolve_definite_real_length(&s.height, s))
        });
        // R6922（css-align-3 §baseline-export / §9.5）：域内竖排空叶无基线时按
        // border box 中央合成——chrome 实证：align-items-baseline-column-vert div3
        //（空 40×40 继承 vertical-rl）want offset-y 20，基线方程 y+m+b 三项恒等
        //（16+5+24 = 24+5+16 = 20+5+20 = 45）→ 合成基线 = h/2。taffy 对 None 合成
        // height+margin.top（flexbox.rs），空盒底边毒化组锚（div1 want 16 got 29
        // 同源）。仅 zone 竖排叶门控——域外空叶合成语义无 corpus 驱动不动。
        // 刀 k383㉕ R6925：htb flex 祖先域（strut 面，005 同族）竖排空叶同按底缘
        // 合成（下方 arm），域判定谓词与 in_r6922_zone 同构（is_r6922_flex_root
        // tree.rs 同源 walk）。
        let in_htb_flex_subtree = {
            let mut hit = false;
            let mut cursor = doc.parent_node(dom_id);
            while let Some(ancestor) = cursor {
                if let Some(s) = styles.get(&ancestor)
                    && !s.writing_mode.is_vertical_block_flow()
                    && matches!(s.display, DisplayValue::Flex | DisplayValue::InlineFlex)
                {
                    hit = true;
                    break;
                }
                cursor = doc.parent_node(ancestor);
            }
            hit
        };
        let baseline = if in_r6922_zone
            && style.is_some_and(|s| s.writing_mode.is_vertical_block_flow())
            && explicit_h.is_some_and(|h| h.is_finite() && h > 0.0)
        {
            Some(explicit_h.unwrap() / 2.0)
        } else if explicit_h.is_some_and(|h| h.is_finite() && h > 0.0)
            && (!style.is_some_and(|s| s.writing_mode.is_vertical_block_flow())
                // 刀 k383㉕ R6925（css-align-3 §8.5/§9.5 空原子盒基线合成）：htb
                // flex 域内竖排空叶基线同 = 内容底缘——chrome flex-align-baseline-
                // 005 div3 判例（10×10 竖排空 span 组 want offset-y 50 ⇒ 末行基线
                // 10 = 底缘，与 htb 空叶同式；此前竖排域外叶不导出 → 块容器链断 →
                // flex 层以预演高 20 合成，item3 y=40 want 50）。竖排 flex 容器域
                //（zone 臂 h/2 中央）与竖排块流页（无 flex 祖先）语义不同不动；
                // 列域 x 通道见 ⑰ 切片另勘。
                || (in_htb_flex_subtree && !in_r6922_zone))
        {
            // R6923（css-align-3 §8.5 基线合成 + CSS2 §10.8.1）：htb 空叶（无行盒
            // inline-block 族，显式高 > 0）基线 = 内容底缘——调用方叠加 pt+bt 后为
            // 底 border-box 缘 ≡「无行盒原子基线 = 底 margin 缘」减 margin（flex 层
            // margin 独立参与）。激活 block 链 first_inflow 基线传播（此前恒 None
            // 链断：flex-align-baseline-overflow-001/grid-001/table-001 族空 span
            // 叶实证——链断 → 容器与全组基线皆 None → 整组跌 cross-start，各项
            // 「过」均为 start+margin 巧合）。竖排域外叶不导出（竖排基线轴为横向，
            // y 基线语义不同，⑰ strut/列域面另刀）；auto 高空叶维持 None（h>0 门
            // 控，0 高盒底缘=顶缘的 Some(0) 激活面无 corpus 驱动不扩）。
            Some(explicit_h.unwrap())
        } else {
            None
        };
        // 刀k38452（css-sizing-3 #min-content-zero / #min-percentage-contribution）：
        // 定值 specified 尺寸含 calc(P%±Npx) 的叶，min-content 测量按百分比=0 代入，
        // 绝对分量 N 参与 min-content 地板（converter 向 taffy 只传 Percent 分量，
        // px 分量主轴 restamp 由 R5117 postprocess 兜底；此处补 intrinsic 测量面——
        // flex §4.5 content size suggestion / grid 轨道 sizing 共用本通道）。
        // 仅 MinContent 轴面（MaxContent 的 %-按零语义无 corpus 驱动不动）。
        // kill-switch `ZW_INTRINSIC_PCT_ZERO`，default-on。
        let min_content_measure_w = matches!(available_space.width, AvailableSpace::MinContent);
        let min_content_measure_h = matches!(available_space.height, AvailableSpace::MinContent);
        let pct_zero_on = crate::env_cache::default_on("ZW_INTRINSIC_PCT_ZERO");
        let pct_zero_floor_w = if min_content_measure_w && pct_zero_on {
            style
                .and_then(|s| match &s.width {
                    LengthValue::Calc(expr) => {
                        crate::engine::postprocess::extract_calc_percentage_and_offset(expr).map(|(_, px)| px as f32)
                    }
                    _ => None,
                })
                .unwrap_or(0.0)
                .max(0.0)
        } else {
            0.0
        };
        let pct_zero_floor_h = if min_content_measure_h && pct_zero_on {
            style
                .and_then(|s| match &s.height {
                    LengthValue::Calc(expr) => {
                        crate::engine::postprocess::extract_calc_percentage_and_offset(expr).map(|(_, px)| px as f32)
                    }
                    _ => None,
                })
                .unwrap_or(0.0)
                .max(0.0)
        } else {
            0.0
        };
        return (
            Size {
                width: explicit_w.unwrap_or(0.0).max(pct_zero_floor_w),
                height: explicit_h.unwrap_or(0.0).max(pct_zero_floor_h),
            },
            MeasureBaselines {
                first: Point { x: None, y: baseline },
                last: Point::NONE,
                column_cross_size: None,
            },
        );
    }

    let width = if matches!(available_space.width, AvailableSpace::MinContent) {
        // MinContent 测量：用 0 宽强制每个不可拆单元（单词/原子行内盒）独占一行，
        // 则最宽行 = 最宽不可拆单元 = min-content 宽度。
        // 旧实现 MinContent 也落入 INFINITY → 全部单词一行 → measured_width = max-content
        // （错误偏大）。R428 min-size:auto 默认后，grid/flex item 的 min-width 被这个偏大值
        // floor → 卡片过宽（welcome.html +7.65pp 回归，R541 实证 min-width:0 可恢复）。
        0.0
    } else {
        known_dimensions
            .width
            .or(available_space.width.into_option())
            .unwrap_or(f32::INFINITY)
            .max(0.0)
    };
    let is_vertical = doc
        .parent_node(dom_id)
        .and_then(|pid| styles.get(&pid))
        .is_some_and(|s| {
            matches!(
                s.writing_mode,
                WritingModeValue::VerticalRl | WritingModeValue::VerticalLr
            )
        });
    let is_vertical_rtl = doc
        .parent_node(dom_id)
        .and_then(|pid| styles.get(&pid))
        .is_some_and(|s| matches!(s.writing_mode, WritingModeValue::VerticalRl));
    // 收集 inline-block 子元素的尺寸，供 IFC 正确计算行盒和换行。
    // resolve_inline_block_dimension 对 Percentage 值返回 0，
    // 需要用容器宽度解析百分比后提供给 IFC。
    let ib_sizes: HashMap<NodeId, (f32, f32)> = doc
        .child_nodes(dom_id)
        .iter()
        .filter_map(|&child_id| {
            let child_node = doc.get(child_id)?;
            if !matches!(&child_node.kind, NodeKind::Element(_)) {
                return None;
            }
            let style = styles.get(&child_id)?;
            if !matches!(style.display, DisplayValue::InlineBlock) {
                return None;
            }
            let w = crate::inline::resolve_inline_block_dimension(&style.width, style, true);
            let h = crate::inline::resolve_inline_block_dimension(&style.height, style, false);
            // R5317（CSS2 §10.3.2）＋R5467 缺陷 2¹³（CSS2 §10.8.1）：本表语义 = 原子
            // used border-box（consumer stored_inline_size 整体覆盖 w/h）。此处解析出
            // 的是 content 尺寸，补 padding+border 对齐 taffy 盒口径（豁免/kill-switch
            // 见 img_atom_border_box_extra；collect 臂对无表 build 的同口径补齐见
            // collect_items 原子分支）。2¹³：extra 从 img 扩至全 inline-block 条目
            //（非 img 的 content/border 口径分裂挂账销案——input 60×24 裸 CSS 入表
            // vs taffy 终盒 68×32，竖排列 extent 读 24 与绘制盒分裂实证）。
            let (atom_bw, atom_bh) = crate::inline::img_atom_border_box_extra(style);
            // Percentage 宽度用 container_width 解析
            let resolved_w = if w > 0.0 {
                w
            } else if let LengthValue::Percentage(pct) = &style.width {
                (*pct as f32 / 100.0) * width
            } else {
                0.0
            };
            let resolved_h = if h > 0.0 {
                h
            } else if let LengthValue::Percentage(pct) = &style.height {
                (*pct as f32 / 100.0) * width
            } else {
                0.0
            };
            if resolved_w > 0.0 || resolved_h > 0.0 {
                // R5317：补齐仅在有 CSS 尺寸侧有意义——auto 侧（attr/固有尺寸域）
                // 加 extra 会以「纯 padding+border」伪尺寸入表，consumer stored_inline_size
                // 整体覆盖语义会吞掉 attr/固有 content。任一侧 auto → 整条不入表
                //（consumer 走 attr/固有回退 + collect 臂 img_atom_border_box_extra 补齐）。
                if atom_bw > 0.0 || atom_bh > 0.0 {
                    if resolved_w <= 0.0 || resolved_h <= 0.0 {
                        return None;
                    }
                }
                Some((child_id, (resolved_w + atom_bw, resolved_h + atom_bh)))
            } else {
                None
            }
        })
        .collect();
    // R645：white-space 影响 taffy 测量的内容高度——pre/nowrap 容器不应在测量时换行
    //（否则 box content_height 偏大，暴露于 SEA 词典分词文字 per-char fallback breaking）。
    // R1855：overflow-wrap:break-word/anywhere 须在测量期也 char-break——否则 break-word 容器被
    // 测成 1 行（box 高度偏小），与 paint/stored IFC（char-break 多行）不一致，致 #ref 该断词
    // 多行却只占 1 行高度（word-wrap-002/overflow-wrap-002 等）。no_wrap=true 时 char-break 已被
    // break_lines.rs 的 `!self.no_wrap` gate 关闭，故此处 break_word 仅对非 nowrap 容器生效（spec 正确）。
    let measure_style = styles.get(&dom_id);
    let no_wrap = resolve_no_wrap_for_ifc_measure(measure_style);
    // R1935：measure 期也传 preserve/break_at_newline（pre/pre-wrap/pre-line 容器），kill-switch 可关。
    let measure_preserve_on = crate::env_cache::default_on("ZW_MEASURE_PRESERVE");
    let preserve = measure_preserve_on && resolve_preserve_for_ifc_measure(measure_style);
    let break_at_newline = measure_preserve_on && resolve_break_at_newline_for_ifc_measure(measure_style);
    let break_word = measure_style.is_some_and(|s| {
        use zero_style_system::property::types::OverflowWrapValue;
        // R2577：word-break: break-word ≡ overflow-wrap: break-word。
        matches!(
            s.overflow_wrap,
            OverflowWrapValue::BreakWord | OverflowWrapValue::Anywhere
        ) || matches!(s.word_break, zero_style_system::WordBreakValue::BreakWord)
    });
    let ifc_vertical = if in_r6922_zone {
        // 域内按自身取向：htb 叶横排（物理 w = 行内 extent、h = Σ 行高，经主路径
        // 返回天然 honest）；竖排叶物理口径见下方 R6922 臂。
        measure_style.is_some_and(|s| s.writing_mode.is_vertical_block_flow())
    } else {
        is_vertical
    };
    let mut inline_ctx = InlineFormattingContext::new(width)
        .with_vertical(ifc_vertical)
        .with_vertical_rtl(ifc_vertical && is_vertical_rtl)
        .with_no_wrap(no_wrap)
        .with_preserve_whitespace(preserve)
        .with_break_at_newline(break_at_newline)
        .with_break_word(break_word)
        .with_inline_block_sizes(ib_sizes)
        .with_img_intrinsic_sizes(img_intrinsic_sizes.clone());
    // R5311（CSS2 §10.3.1）：测量 IFC 与布局/paint IFC 同源 text-indent——此前漏设，
    // taffy 内容高按「无首行缩进」的行数计（c547-indent-001：196px 容器 + 50% 缩进，
    // 测量 3 行 54 高，布局带缩进 4 行，末行溢出盒外 = reftest 丢词）。百分比缩进以
    // 本测量宽为基准；intrinsic 测量（Min/MaxContent）width 无穷时百分比无 containing
    // block 基准，按循环百分比=0 惯例取 0（真实长度缩进照用）。
    if let Some(s) = measure_style {
        let indent = resolve_text_indent(
            &s.text_indent.length,
            &s.font_size,
            if width.is_finite() { width } else { 0.0 },
        );
        if indent != 0.0 {
            inline_ctx = inline_ctx.with_text_indent(indent);
        }
    }
    // R4332：并入 run-in 前缀参与测量——taffy 测量 IFC 此前不含 run-in 前缀内容，
    // 后继块内容高少算一行（run-in-breaking-001：5 行文本测成 4 行 ch=74，ref 93.1，
    // 底边框切进末行文字）。与 inline_finalization 主路径（1286）同源注入。
    if let Some(run_in_id) = run_in_prepended {
        inline_ctx.set_run_in_prepended(run_in_id);
    }
    inline_ctx = configure_inline_fonts(inline_ctx, inline_fonts, false);
    inline_ctx.layout(doc, dom_id, styles);

    // k38413（css-text-3 §5 phase-2 hang × css-sizing-3 §5.2 shrink-to-fit）：
    // 剔除「悬挂越界」空白片段的右缘贡献——pre-wrap 空格词经 R4370 hang 臂原位
    // 放置，右缘越出行宽约束（x+width > 约束+ε）且 run 本可软换行（非 no_wrap）：
    // 该空格不计入 IFC 测量宽（css-text-3 §7.1 行尾空白悬挂不影响行盒宽；shrink-
    // to-fit 的 min-content 腿因此不含悬挂空格，ws021 narrow preserve wrap 系
    // '␣'/'␣␣' got 10/20 应 0、'X␣␣É' got 30 应 10）。nowrap（no_wrap=true）无软
    // 换行机会，越界空格是内容真实 advance（preserve nowrap 系空格计宽 PASS 依赖），
    // 不剔；MaxContent/宽约束下空格不越界照常计入（max-content 空格计宽、wide
    // preserve wrap 系 PASS 依赖）。判据统一为**右缘越界**（x+width > 约束+ε）：
    // ① hang_trailing run 的全空白词（贴前单元成词的 "X␣" 非全空白不剔；break-spaces
    // 无 hang 旗标不剔，空格真实占宽逐格换行）；② 越界的零宽书签片段（x-br flatten
    // run \n 消费后的空串词——div83 形态：hang 空格推进 current_x 后的书签位把右缘
    // 毒化到空格后。div179 wide 形态书签 x=20 不越界，且它是 "X␣" 行右缘的**唯一
    // 记录**（空格词经 flatten 吞并为书签位），必须保留 → 判据只能收窄到越界）。
    // k38407 叶型原子盒 s2f 探针喂 Definite(stretch)（0 容器即 Definite(0)），本剔除
    // 使其回落 W_min。
    // kill-switch `ZW_WS_HANG_EXTENT_EXCLUDE=0`（default-on）回退。
    static HANG_EXTENT_EXCLUDE: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_WS_HANG_EXTENT_EXCLUDE").as_deref() != Ok("0"));
    let measured_width = if *HANG_EXTENT_EXCLUDE {
        inline_ctx
            .all_fragments()
            .iter()
            .map(|fragment| {
                let overflows = fragment.x + fragment.width > width + 0.5;
                let hanging_ws = overflows
                    && fragment.ws_override.is_some_and(|ws| ws.hang_trailing && !ws.no_wrap)
                    && fragment.text.chars().all(char::is_whitespace);
                if (fragment.width <= 0.0 && overflows) || hanging_ws {
                    0.0
                } else {
                    fragment.x + fragment.width
                }
            })
            .fold(0.0_f32, f32::max)
    } else {
        inline_ctx
            .all_fragments()
            .iter()
            .map(|fragment| fragment.x + fragment.width)
            .fold(0.0_f32, f32::max)
    };

    let full_total = inline_ctx.total_height();
    // R1433：layout-time balance 高度——balance multicol 容器在 taffy 测量期就返回均衡列高
    //（ceil(L/N)×行高），而非全宽 IFC 全高。避 R1432/R1432b post-remeasure sibling-shift 级联
    //（layout-time taffy 从源头定高，无 post-hoc 修正）。严格 gate：① balance（balance_column_geometry）；
    // ② text-only（DOM 无元素子）；③ deterministic（列宽 IFC 行数 ≥ 全宽行数——换行单调；
    // R5587 前要求相等，把列宽下重新换行的容器拒回全宽自然高，multicol-width-001 实证）；
    // ④ overflow:visible（clip 容器平衡语义不同，R1432b clip-001 pass→fail 实证）。
    let balanced_height = {
        let style = styles.get(&dom_id);
        let mut h = full_total;
        if let Some(s) = style
            && let Some((cw, cols)) = crate::multicol::balance_column_geometry(s, width)
            && cw > 0.0
            && cols >= 2
            && matches!(s.overflow_y, zero_style_system::property::types::OverflowValue::Visible)
        {
            let text_only = doc.child_nodes(dom_id).iter().all(|c| {
                // 允许文本节点 + 行内元素（br=行内换行、span 等=文本流一部分）；
                // 排除 block-level 元素子（独立列项，balance 行公式不适用）。
                if let Some(node) = doc.get(*c)
                    && let NodeKind::Element(e) = &node.kind
                {
                    if e.local_name().eq_ignore_ascii_case("br") {
                        return true;
                    }
                    let cs = styles.get(c);
                    return cs.is_some_and(|s| {
                        matches!(
                            s.display,
                            zero_style_system::property::types::DisplayValue::Inline
                                | zero_style_system::property::types::DisplayValue::InlineBlock
                        )
                    });
                }
                true
            });
            if text_only {
                let mut col_ctx = InlineFormattingContext::new(cw)
                    .with_no_wrap(no_wrap)
                    .with_preserve_whitespace(preserve)
                    .with_break_at_newline(break_at_newline);
                col_ctx = configure_inline_fonts(col_ctx, inline_fonts, true);
                col_ctx.layout(doc, dom_id, styles);
                let cn = col_ctx.lines.len();
                let ct = col_ctx.total_height();
                // deterministic（R5587 放宽为换行单调）：列宽 IFC 行数 ≥ 全宽行数即采均衡
                // 高——列宽只会更窄，换行单调不减，cn ≥ 全宽行数恒成立。旧等号闸把列宽下
                // 重新换行的容器（multicol-width-001：列宽 36 行 vs 全宽 6 行）误拒回全宽
                // 自然高，容器短一截（120px vs chromium/ref 平衡高 160px）。paint 侧对同
                // 类容器走同构列宽 IFC 重跑（R1423 use_stored=false），行数与此一致，
                // 平衡高与绘制行分布同源（ceil(cn/cols) 行/列）。
                if cn > 0 && cn >= inline_ctx.lines.len() {
                    h = cn.div_ceil(cols) as f32 * (ct / cn as f32);
                }
            }
        }
        h
    };

    // R4431：viv（vertical 父 + 自身 vertical → taffy 交换帧）测量转置。交换帧下
    // logical w ↔ 物理 h（行内轴）、logical h ↔ 物理 w（块轴）：
    //   - logical width  = 行内 extent = **最深列深**（max run.y+run.height；旧给块轴
    //     extent=measured_width，table-cell 内容贡献转置 → 塌 0/窄列）；
    //   - logical height = 块轴 extent = Σ 列宽（= total_height()，vertical 下
    //     line.height 即列宽）。
    // 仅 viv（自身亦 vertical）放开；orthogonal（htb 子于 vrl 父）IFC 帧语义未接，
    // 维持现状。**default-off**（ZW_VIV_MEASURE=1 开）：A/B 净 0（vlr-010 绿 ↔
    // overflow-auto-scrollbar-gutter-intrinsic-003 红）——转置是交换帧正确语义，
    // 但 vertical-table-text slice 未完（cell 固有宽链仍水平模型），作为 slice
    // 基础设施门控待该 slice 收口时 flip。
    let own_vertical = styles
        .get(&dom_id)
        .is_some_and(|s| s.writing_mode.is_vertical_block_flow());
    // R6922 域内竖排叶 honest 物理口径：taffy 帧无交换（tree.rs 域内免交换臂），
    // 消费 w = 物理宽 / h = 物理高——主路径 vertical IFC 的 measured_width 是
    // INFINITY 右缘锚定伪值，且 R4431/R5467 交换帧转置口径（w=最深列深 /
    // h=Σ列宽）对 honest 帧错层。列流 IFC（R4437 同形）按自身取向重排：深度 =
    // definite 行内尺寸（known height / CSS height Px），无则 INFINITY 单列
    // max-content；返回物理宽 = Σ 列宽（total_height，vertical 下 line.height 即
    // 列宽）、物理高 = 最深列深；基线 None（竖排 central 域挂账，R5338 同口径）。
    // MinContent 测量不进门：主路径 MinContent 约束 = 0 深度 → 逐词断列 → Σ 列宽
    // 反超 max-content（min>max 倒挂），维持既有路径现状（R4437 FIXME 同族）。
    // FIXME: 域内竖排叶 final Definite 测量的深度取自主尺寸槽（应交叉轴）——
    // base-size/intrinsic 测量（MaxContent → INFINITY 单列）语义正确，flex 基
    // 尺寸即本刀驱动案，definite 高 + 长文本多列块轴 extent 有驱动案再接。
    if in_r6922_zone && own_vertical && !matches!(available_space.width, AvailableSpace::MinContent) {
        let css_height = styles.get(&dom_id).and_then(|s| match &s.height {
            zero_css_parser::values::LengthValue::Px(v) if v.is_finite() && *v > 0.0 => Some(*v as f32),
            _ => None,
        });
        let depth = known_dimensions.height.or(css_height).unwrap_or(f32::INFINITY);
        let mut col_ctx = InlineFormattingContext::new(depth)
            .with_vertical(true)
            .with_vertical_rtl(
                styles
                    .get(&dom_id)
                    .is_some_and(|s| matches!(s.writing_mode, WritingModeValue::VerticalRl)),
            )
            .with_no_wrap(no_wrap)
            .with_preserve_whitespace(preserve)
            .with_break_at_newline(break_at_newline)
            .with_break_word(break_word);
        // FIXME: 域内竖排叶含 inline-block 子（img/span 盒）时列断深度语义未接
        // ib_sizes/img_intrinsic_sizes（R4437/R5467 竖排叶臂同缺），有驱动案再接。
        // R5311 同源 text-indent（列深基准；INFINITY 深度下百分比缩进按循环
        // 百分比 = 0 惯例取 0，与主路径 3385 形一致）。
        if let Some(s) = measure_style {
            let indent = resolve_text_indent(
                &s.text_indent.length,
                &s.font_size,
                if depth.is_finite() { depth } else { 0.0 },
            );
            if indent != 0.0 {
                col_ctx = col_ctx.with_text_indent(indent);
            }
        }
        col_ctx = configure_inline_fonts(col_ctx, inline_fonts, false);
        col_ctx.layout(doc, dom_id, styles);
        let block_extent = if col_ctx.lines.is_empty() {
            let (fs, lh) = crate::inline::resolve_font_metrics(styles.get(&dom_id));
            lh.max(fs)
        } else {
            col_ctx.total_height()
        };
        let inline_extent = col_ctx
            .all_fragments()
            .iter()
            .map(|f| f.y + f.height)
            .fold(0.0_f32, f32::max);
        return (
            Size {
                width: known_dimensions.width.unwrap_or(block_extent),
                height: known_dimensions.height.unwrap_or(if inline_extent > 0.0 {
                    inline_extent
                } else {
                    balanced_height
                }),
            },
            MeasureBaselines::NONE,
        );
    }
    if crate::env_cache::is_one("ZW_VIV_MEASURE") && is_vertical && own_vertical {
        let inline_extent = inline_ctx
            .all_fragments()
            .iter()
            .map(|f| f.y + f.height)
            .fold(0.0_f32, f32::max);
        return (
            Size {
                width: known_dimensions.width.unwrap_or(inline_extent),
                height: known_dimensions.height.unwrap_or_else(|| inline_ctx.total_height()),
            },
            MeasureBaselines::NONE,
        );
    }
    // R5467 缺陷 2⁸（css-writing-modes-4 §7.1 交换帧，2026-12-05 探针定谳，run.md
    // 2026-12-04T17:43 取证段）：viv（自身 vertical ＋ 父 vertical——竖排容器内 wm
    // 继承的 inline 叶盒，display:Inline）的内容测量——主路径水平模型把 strut
    // line-height 写进物理高槽、行内 extent（最深列深）不写盒：span 盒 20×20
    //（物理宽 20=Σ列宽 ✓，物理高 20=strut ✗ 应 157.6=span 自身 IFC max_ext），且
    // strut 高向下毒化父容器 IFC 列断深度（depth=20 每词断列，p 60×20 vs chrome
    // oracle 20×140；直排对照 depth=inf 单列 158 健康）。修 = viv inline 叶
    // col_ctx 同源重测（R4437 正交臂式：深度 = known/CSS Px/INFINITY 单列
    // max-content），返回交换帧 logical 口径（width=行内 extent→物理高槽、
    // height=Σ列宽→物理宽槽，R4431 同形）。替换元素不触（无文本行盒）；definite
    // height 不触（known 优先，窄门）。2⁷ 域 span>img 的 span 盒同族 strut 伪影
    //（50×20）经本臂同愈（p 层本有 2⁶ 子树探针高写兜底，盒级愈后双保险一致）。
    // kill-switch `ZW_VIV_INLINE_LEAF_EXTENT=0` 回退 strut 现状。
    if viv_inline_leaf_extent_enabled()
        && own_vertical
        && is_vertical
        && known_dimensions.height.is_none()
        && let Some((inline_extent, block_extent)) = viv_inline_leaf_extent(
            dom_id,
            doc,
            styles,
            inline_fonts,
            known_dimensions.height,
            run_in_prepended,
        )
    {
        return (
            Size {
                width: inline_extent,
                height: block_extent,
            },
            MeasureBaselines::NONE,
        );
    }
    // R4437：orthogonal 自身竖排固有块轴臂——自身 vertical 而父 horizontal（正交；
    // viv 已由上方臂处理）时，测量走水平 advance 模型（measured_width = 全文本单行
    // advance），父流消费的物理宽（块轴 extent）即错：竖排 inline-block shrink-to-fit
    // 被 clamp 到可用宽（text-overflow-scroll-vertical-rl-001 div 784 fill vs chromium
    // 200 实证）。语义（CSS Writing Modes §7.1 交换帧）：列断由**definite 行内尺寸**
    //（known height / CSS height Px）驱动，块轴 extent = 列流 IFC Σ 列宽；行内
    // extent（物理高，auto 时）= 最深列深（单列 = 全文本 inline 长度）。auto 高走
    // INFINITY 深度（单列，max-content 语义）。**InlineBlock 收窄**（块级正交子宽度
    // = fill 语义不变；float 正交域后续轮 A/B）；ZW_ORTHO_MEASURE=0 kill-switch。
    // k172（css-writing-modes-4 §7.1 交换帧 + css-grid-1 §6.6 轨道固有贡献）：块级
    // 正交 grid/flex item 的**轨道固有测量**（available_space.height = Min/MaxContent）
    // 同门放开——旧路径横排 IFC 返回物理高 = 行数×行高，竖排 extent 不进轨道基：
    // auto 轨道基 = line-height 10 被 definite 容器 align-content stretch 拉伸
    //（grid-minimum-size-grid-items-025 g1 expected 100 got 50 实证）；minmax(auto,0px)
    // 轨道 min 贡献塌 line-height → definite-height item 的 §6.5 min(specified, content)
    // 钳错收 sibling span-2 拉伸 0（同页 g6 expected 10 got 0 实证）。仅 intrinsic 测量
    // 进门；final Definite 测量维持旧路径（块级 fill 语义零回归）。
    // FIXME: MinContent 高目前同走 INFINITY 深度（max-content 口径），竖排 min-content
    //（最长不可拆单元列断）未接——多词文本 minmax(auto) 轨道基偏大，有驱动案再切。
    let ortho_intrinsic_track_measure = matches!(
        available_space.height,
        AvailableSpace::MinContent | AvailableSpace::MaxContent
    );
    let own_display_block_level = styles.get(&dom_id).is_some_and(|s| {
        !matches!(
            s.display,
            DisplayValue::Inline | DisplayValue::None | DisplayValue::InlineBlock
        )
    });
    // R-k503（css-writing-modes-3 §7.1 orthogonal flows × css-grid-1 §6.6 grid item
    // sizing）：htb grid 容器内**常规 in-flow 块级竖排 item** 的 Definite 终局测量
    //（place-items 非拉伸、grid area 双 definite）——k172 只接轨道固有测量
    //（available height Min/MaxContent），definite 轨道 grid 不产该测量，主路径
    // 水平模型把行内 advance 写物理宽槽、strut 行高写物理高槽（orthogonal-
    // positioned-grid-items 族 ref 侧 36×18，应 18×83：Chromium oracle 双页探测
    // R-k503 定谳，abspos 臂 R5994 同形已证正确）。本域与 R5994 同形走列流 IFC
    // honest 物理口径。域门四处收窄：available 双 Definite（轨道 Min/MaxContent
    // 测量维持 k172 旧域，免 min>max 倒挂 R6922 FIXME 同形）；仅 in-flow（abs/
    // fixed 归 R5994 域，深度源不同不得先触）；父 display grid 限定（flex/block
    // 流域不触）；direction rtl 豁免（R5503 竖排 rtl 镜像 × 约束深度 inf 片段同
    // 源，FIXME 挂账）。kill-switch `ZW_ORTHO_GRID_ITEM_MEASURE=0`。
    let ortho_grid_item_definite_measure = matches!(available_space.height, AvailableSpace::Definite(_))
        && matches!(available_space.width, AvailableSpace::Definite(_))
        && doc
            .parent_node(dom_id)
            .and_then(|pid| styles.get(&pid))
            .is_some_and(|s| matches!(s.display, DisplayValue::Grid | DisplayValue::InlineGrid))
        && styles.get(&dom_id).is_some_and(|s| {
            !matches!(
                s.position,
                zero_css_parser::values::PositionValue::Absolute | zero_css_parser::values::PositionValue::Fixed
            ) && matches!(s.direction, zero_style_system::DirectionValue::Ltr)
        });
    if own_vertical
        && !is_vertical
        && crate::env_cache::default_on("ZW_ORTHO_MEASURE")
        && (styles
            .get(&dom_id)
            .is_some_and(|s| matches!(s.display, DisplayValue::InlineBlock))
            || (ortho_intrinsic_track_measure && own_display_block_level)
            || (ortho_grid_item_definite_measure
                && own_display_block_level
                && crate::env_cache::default_on("ZW_ORTHO_GRID_ITEM_MEASURE")))
    {
        let css_height = styles.get(&dom_id).and_then(|s| match &s.height {
            zero_css_parser::values::LengthValue::Px(v) if v.is_finite() && *v > 0.0 => Some(*v as f32),
            _ => None,
        });
        // R-k503 新域列断深度：grid area Definite 高入链（css-writing-modes-3 §7.1
        // 正交可用行内空间 = CB 沿自身行内轴 extent，grid item 的 CB = grid area）；
        // k172 旧域维持 known/CSS/INFINITY 口径不变。
        let depth = known_dimensions
            .height
            .or(if ortho_grid_item_definite_measure {
                match available_space.height {
                    AvailableSpace::Definite(v) => Some(v),
                    _ => None,
                }
            } else {
                None
            })
            .or(css_height)
            .unwrap_or(f32::INFINITY);
        let mut col_ctx = crate::inline::InlineFormattingContext::new(depth)
            .with_vertical(true)
            .with_vertical_rtl(
                styles
                    .get(&dom_id)
                    .is_some_and(|s| matches!(s.writing_mode, WritingModeValue::VerticalRl)),
            )
            // R4398 竖排镜像：容器 white-space 旗标传播（pre/pre-line `\n` 强制断列
            // 标记按此门产出）——measure 趟缺旗标时多行 pre 单列延伸，auto 高
            //（inline extent = 最长列深）与块轴 extent 双双虚高（P5 探针 138 vs
            // chrome 32 实证）。
            .with_preserve_whitespace(resolve_preserve_for_ifc_measure(styles.get(&dom_id)))
            .with_break_at_newline(resolve_break_at_newline_for_ifc_measure(styles.get(&dom_id)));
        col_ctx = configure_inline_fonts(col_ctx, inline_fonts, false);
        col_ctx.layout(doc, dom_id, styles);
        let block_extent = if col_ctx.lines.is_empty() {
            let (fs, lh) = crate::inline::resolve_font_metrics(styles.get(&dom_id));
            lh.max(fs)
        } else {
            col_ctx.total_height()
        };
        let inline_extent = col_ctx
            .all_fragments()
            .iter()
            .map(|f| f.y + f.height)
            .fold(0.0_f32, f32::max);
        // 刀 k383㏍（css-align-3 §9.1 列平行 justify 基线共享组 × css-writing-modes-3
        // §2 sideways 列基线）：正交竖排叶列流 IFC 导出 x 基线——border 系（自物理
        // 左缘，k383㏍ flex 通道同约定，taffy 消费方加 margin.left 得 margin 系）。
        // 列位按前缀和重建而非 col.y：测量臂 block_extent = depth（k172 内在测量
        // INFINITY / R-k503 grid area 高），v-rl 列 x 自 block_extent 递减（R1122），
        // col.y 含污染锚；前缀和相对内容左缘 = v-lr col.y 恒等、v-rl 平移
        // (total − block_extent)。列内基线距柱左 = half-leading + descent（CW 旋转
        // 列柱自左 [half-leading|descent|baseline|ascent|half-leading]，CSS §10.8.1
        // strut 基线的镜像；R4469 col.ascent 是 run 盒 central 记账，
        // run.x 装配中相消，非 css-align 基线，不可复用）。flex 列域通道（k383㉔
        // R6924 尾段）用 central 列中心式且其页群以此通过——本臂 descent 式系 grid
        // 消费路径四网格插桩拟合值，FIXME: 两式按 css-writing-modes-3 §2.2 central
        // 主基线归一，待 001 页群页级解锁（js_dom_shim id 突变病①）后勘定。
        // FIXME: 混合字号列的列内基线 = max(run 盒左偏 + descent) 未建模，按项级
        // strut 单式；per-font override map 未接（R990 同源）。
        let vertical_x_baselines = (|| {
            let s = styles.get(&dom_id)?;
            let n = col_ctx.lines.len();
            if n == 0 {
                return None;
            }
            use zero_css_parser::values::LengthValue;
            let px = |v: &LengthValue| match v {
                LengthValue::Px(p) if p.is_finite() => *p as f32,
                _ => 0.0,
            };
            use zero_style_system::property::types::BorderStyleValue;
            let bl = if matches!(s.border_left_style, BorderStyleValue::None | BorderStyleValue::Hidden) {
                0.0
            } else {
                px(&s.border_left_width)
            };
            let start_inset = bl + px(&s.padding_left);
            let (em, lh) = crate::inline::resolve_font_metrics(Some(s));
            let is_ahem = s
                .font_family
                .iter()
                .any(|f| f.trim_matches('"').eq_ignore_ascii_case("Ahem"));
            let ascent_ratio = if is_ahem { 0.8 } else { 0.928 };
            let baseline_from_col_start = (lh - em) / 2.0 + (1.0 - ascent_ratio) * em;
            let is_rl = matches!(s.writing_mode, WritingModeValue::VerticalRl);
            let total: f32 = col_ctx.lines.iter().map(|l| l.height).sum();
            // first/last = 逻辑首/末列位（css-align-3 §4.2；列宽 = LineBox.height，
            // R4469 装配同源）：v-lr 列 0 贴左（位 0）、末列位 total − 末列宽；
            // v-rl 镜像（首列贴右位 total − 首列宽、末列位 0）。
            let first_pos = if is_rl { total - col_ctx.lines[0].height } else { 0.0 };
            let last_pos = if n > 1 {
                if is_rl {
                    0.0
                } else {
                    total - col_ctx.lines[n - 1].height
                }
            } else {
                first_pos
            };
            Some((
                start_inset + first_pos + baseline_from_col_start,
                start_inset + last_pos + baseline_from_col_start,
            ))
        })();
        return (
            Size {
                width: known_dimensions.width.unwrap_or(block_extent),
                height: known_dimensions.height.unwrap_or(if inline_extent > 0.0 {
                    inline_extent
                } else {
                    balanced_height
                }),
            },
            MeasureBaselines {
                first: Point {
                    x: vertical_x_baselines.map(|(f, _)| f),
                    y: None,
                },
                last: Point {
                    x: vertical_x_baselines.map(|(_, l)| l),
                    y: None,
                },
                column_cross_size: None,
            },
        );
    }
    // 刀 k38410（css-writing-modes-3 §7.1 + css-align-3 §9.5 baseline-export）：
    // 正交 htb grid item 叶——父竖排 grid 容器内自身 htb 的 in-flow 块级叶。
    // R4431 挂账「orthogonal（htb 子于 vrl 父）IFC 帧语义未接」的 grid item 面：
    // 主路径按父取向跑竖排 IFC，横排内容的行盒基线失配（first_baseline 恒
    // Some(0) 形），item 叶 first_baselines 导出只剩 inset 档，transposed grid
    // 的 justify-baseline 换轴臂（k38410）深度退化 margin no-op（baseline-
    // alignment-affects-intrinsic-size-005 族 offsets 恒 10 实证）。修 = R5456
    // 同形：按自身取向横排 IFC 重排，返回交换帧转置口径（taffy w = 物理 Y
    // extent / taffy h = 物理 X extent，与 item 叶既有转置帧约定一致），基线
    // 走交换帧 x 通道（taffy x = 物理纵向）＝ border-top + padding-top + 首行
    // 基线（内容系）——k383㉔ x 通道「导出侧已 border 系」同约定，R5338
    // wrapper 对 x 透传不叠加。单字形内容与旧路径逐位同值（1em 方形
    // advance = 行高）；多字形内容由父写向伪口径转正为自身取向真实行分布。
    // 仅 intrinsic/baseline 测量进门（Min/MaxContent；基线测量与轨道固有供血
    // 均此域，Definite 终局测量维持旧链不触，免多行换行宽轴错配扩散）。
    // 域门收窄：父 display Grid/InlineGrid 且写向竖排、自身 htb 块级 in-flow
    //（flex 正交域归 R6922 zone 机制，float/abs 归 R5456/R5994 臂，direction
    // rtl 豁免同 R-k503 FIXME 挂账）。FIXME: bare-text 匿名项在 NodeKind::Text
    // 早退臂（MeasureBaselines::NONE）不进门；含 inline-block 子叶的原子行基线
    // 参与同 R5456 缺口。kill-switch `ZW_ORTHO_HTB_GRID_ITEM_MEASURE=0`。
    let ortho_htb_grid_item_measure = !own_vertical
        && is_vertical
        && !in_r6922_zone
        && matches!(
            available_space.width,
            AvailableSpace::MinContent | AvailableSpace::MaxContent
        )
        && doc
            .parent_node(dom_id)
            .and_then(|pid| styles.get(&pid))
            .is_some_and(|s| {
                matches!(
                    s.writing_mode,
                    WritingModeValue::VerticalRl | WritingModeValue::VerticalLr
                ) && matches!(s.display, DisplayValue::Grid | DisplayValue::InlineGrid)
            })
        && styles.get(&dom_id).is_some_and(|s| {
            !matches!(
                s.display,
                DisplayValue::Inline | DisplayValue::None | DisplayValue::InlineBlock
            ) && matches!(s.float, zero_css_parser::values::FloatValue::None)
                && !matches!(
                    s.position,
                    zero_css_parser::values::PositionValue::Absolute | zero_css_parser::values::PositionValue::Fixed
                )
                && matches!(s.direction, zero_style_system::DirectionValue::Ltr)
        })
        && crate::env_cache::default_on("ZW_ORTHO_HTB_GRID_ITEM_MEASURE");
    if ortho_htb_grid_item_measure {
        let mut ortho_ctx = InlineFormattingContext::new(width).with_vertical(false);
        ortho_ctx = configure_inline_fonts(ortho_ctx, inline_fonts, false);
        ortho_ctx.layout(doc, dom_id, styles);
        let phys_y_extent = if ortho_ctx.lines.is_empty() {
            let (fs, lh) = crate::inline::resolve_font_metrics(styles.get(&dom_id));
            lh.max(fs)
        } else {
            ortho_ctx.total_height()
        };
        let phys_x_extent = ortho_ctx
            .all_fragments()
            .iter()
            .map(|f| f.x + f.width)
            .fold(0.0_f32, f32::max);
        // 首行基线（内容系）叠加 border-top + padding-top 成 border 系，导出交换
        // 帧 x 通道（R6923 border-style 闸与 R5338 y 通道同源；k383㉔ x 通道
        // 「导出侧已 border 系」同约定，wrapper 透传）。无字形首行不导出，维持
        // taffy 合成基线（R5338 主路径同门）。
        let ortho_first_baseline = ortho_ctx.lines.first().filter(|line| {
            line.runs.iter().any(|f| {
                f.text.chars().any(|c| !c.is_whitespace()) || (f.font_size == 0.0 && (f.width > 0.0 || f.height > 0.0))
            })
        });
        let ortho_first_baseline = ortho_first_baseline.map(|line| {
            use zero_css_parser::values::LengthValue;
            use zero_style_system::property::types::BorderStyleValue;
            let px = |v: &LengthValue| match v {
                LengthValue::Px(p) if p.is_finite() => *p as f32,
                _ => 0.0,
            };
            let s = styles.get(&dom_id);
            let bt = s
                .map(|s| {
                    if matches!(s.border_top_style, BorderStyleValue::None | BorderStyleValue::Hidden) {
                        0.0
                    } else {
                        px(&s.border_top_width)
                    }
                })
                .unwrap_or(0.0);
            let pt = s.map(|s| px(&s.padding_top)).unwrap_or(0.0);
            bt + pt + line.y + line.baseline_y
        });
        return (
            Size {
                width: known_dimensions.width.unwrap_or(phys_y_extent),
                height: known_dimensions.height.unwrap_or(phys_x_extent),
            },
            MeasureBaselines {
                first: Point {
                    x: ortho_first_baseline,
                    y: None,
                },
                last: Point::NONE,
                column_cross_size: None,
            },
        );
    }
    // R5456（CSS Writing Modes §7.1 交换帧；#33 orthogonal float h=NaN 根因）：
    // 父 vertical（is_vertical）而自身 horizontal-tb 的正交收缩叶（float / abs
    // 收窄——块级正交子 fill 语义不变，FIXME 有驱动案再扩 inline-block/块级）。
    // 旧路径 IFC 按父 vertical 模式测量：taffy float 臂以 MaxContent 测
    //（taffy-local block.rs Size::MAX_CONTENT）→ 约束 INFINITY → vertical-rl 列
    // x = 约束右缘锚定 → measured_width = INFINITY → 返回物理高 inf → 后处理
    // inf−inf = NaN（float-lft-orthog-htb-in-vrl-002/003 ✗6.91% 驱动案）。正交盒
    // 以**自身取向**排版：IFC 横排（with_vertical(false)），行内约束 = width 槽位
    //（taffy float/abs 臂实测该槽承载物理水平量：float MaxContent→INFINITY 单行
    // max-content；abs Definite(CB 宽) 单行 advance，R5104 同约定）；返回按交换帧
    // 转置（taffy w = 物理 Y extent = 自身块轴高，taffy h = 物理 X extent = 自身
    // 行内宽），extract_layout 反交换复原物理几何。ZW_ORTHO_HTB_MEASURE=0
    // kill-switch。
    if !own_vertical
        && is_vertical
        // R6922 域内 float/abs 叶维持 honest 物理口径：主路径已按自身取向横排，
        // 域内免交换臂（extract_layout R6922）按物理值消费 w/h——交换帧转置返回
        // 错层。R5456 实证页（float-lft-orthog-htb-in-vrl-002/003）父为竖排块
        // 容器非 flex，域判定 false 不受扰。
        && !in_r6922_zone
        && styles.get(&dom_id).is_some_and(|s| {
            !matches!(s.float, zero_css_parser::values::FloatValue::None)
                || matches!(
                    s.position,
                    zero_css_parser::values::PositionValue::Absolute | zero_css_parser::values::PositionValue::Fixed
                )
        })
        && crate::env_cache::default_on("ZW_ORTHO_HTB_MEASURE")
    {
        let mut ortho_ctx = crate::inline::InlineFormattingContext::new(width).with_vertical(false);
        ortho_ctx = configure_inline_fonts(ortho_ctx, inline_fonts, false);
        ortho_ctx.layout(doc, dom_id, styles);
        let ortho_inline = ortho_ctx
            .all_fragments()
            .iter()
            .map(|f| f.x + f.width)
            .fold(0.0_f32, f32::max);
        let ortho_block = if ortho_ctx.lines.is_empty() {
            let (fs, lh) = crate::inline::resolve_font_metrics(styles.get(&dom_id));
            lh.max(fs)
        } else {
            ortho_ctx.total_height()
        };
        return (
            Size {
                width: known_dimensions.width.unwrap_or(ortho_block),
                height: known_dimensions.height.unwrap_or(ortho_inline),
            },
            MeasureBaselines::NONE,
        );
    }
    // R5994（CSS Writing Modes §7.1 orthogonal flows 反向域）：**自身竖排** abs 叶
    //（父 htb）honest 物理口径测量。R5456 治 htb-in-vertical 方向（taffy 帧经
    // tree.rs/extract 两侧交换，转置返回复原）；本臂治反向（vertical-in-htb）：
    // taffy 帧即物理帧（build/extract 均无交换），主路径水平模型 IFC 把行内
    // advance 写物理宽槽、strut 行高写物理高槽（orthogonal-positioned-grid-
    // descendants 族 50×25，应 25×50：物理宽 = 块轴 Σ 列宽、物理高 = 行内最深
    // 列深）。列流 IFC（R6922 臂同形）按自身取向重排：深度 = known height /
    // CSS height Px，无则 INFINITY 单列 max-content；返回物理宽 = Σ 列宽
    //（total_height，vertical 下 line.height 即列宽）、物理高 = 最深列深。
    // 域门镜像 R5456 收窄：仅 absolute（float 域 R4459/R5467 remeasure 链既有
    // 语义不触，FIXME 挂账）；R6922 zone 域豁免（zone 臂 honest 口径已有）；
    // viv（父亦竖排）不触（交换帧域 ZW_VIV_* 臂管辖）；direction rtl 豁免
    //（R5503 竖排 rtl 镜像 `y' = c − y − h` 的 c 含 container_width，INFINITY
    // 约束深度下产出 inf 片段 y → taffy 盒高 inf → 下游 NaN，vrl/vlr rtl 18 案
    // 回归；rtl 域维持主路径旧链，FIXME 挂账）。
    // FIXME: 约束 CB（definite 高 < 列深）多列断列语义未接（INFINITY 单列
    // max-content），有驱动案再接；含 inline-block 子的列断深度 ib_sizes 同缺
    //（R6922 臂 FIXME 同族）。
    // kill-switch `ZW_ORTHO_VERT_MEASURE=0`。
    if own_vertical
        && !is_vertical
        && !in_r6922_zone
        && !matches!(available_space.width, AvailableSpace::MinContent)
        && styles
            .get(&dom_id)
            .is_some_and(|s| matches!(s.position, zero_css_parser::values::PositionValue::Absolute))
        // direction rtl 豁免（上文 FIXME）：R5503 镜像 × INFINITY 深度产 inf。
        && styles
            .get(&dom_id)
            .is_some_and(|s| matches!(s.direction, zero_style_system::DirectionValue::Ltr))
        && crate::env_cache::default_on("ZW_ORTHO_VERT_MEASURE")
    {
        let css_height = styles.get(&dom_id).and_then(|s| match &s.height {
            zero_css_parser::values::LengthValue::Px(v) if v.is_finite() && *v > 0.0 => Some(*v as f32),
            _ => None,
        });
        let depth = known_dimensions.height.or(css_height).unwrap_or(f32::INFINITY);
        let mut col_ctx = InlineFormattingContext::new(depth)
            .with_vertical(true)
            .with_vertical_rtl(
                styles
                    .get(&dom_id)
                    .is_some_and(|s| matches!(s.writing_mode, WritingModeValue::VerticalRl)),
            )
            .with_no_wrap(no_wrap)
            .with_preserve_whitespace(preserve)
            .with_break_at_newline(break_at_newline)
            .with_break_word(break_word);
        // R5311 同源 text-indent（列深基准；INFINITY 深度下百分比缩进按循环
        // 百分比 = 0 惯例取 0，与主路径 3605 形一致）。
        if let Some(s) = measure_style {
            let indent = resolve_text_indent(
                &s.text_indent.length,
                &s.font_size,
                if depth.is_finite() { depth } else { 0.0 },
            );
            if indent != 0.0 {
                col_ctx = col_ctx.with_text_indent(indent);
            }
        }
        col_ctx = configure_inline_fonts(col_ctx, inline_fonts, false);
        col_ctx.layout(doc, dom_id, styles);
        let vert_block_extent = if col_ctx.lines.is_empty() {
            let (fs, lh) = crate::inline::resolve_font_metrics(styles.get(&dom_id));
            lh.max(fs)
        } else {
            col_ctx.total_height()
        };
        let vert_inline_extent = col_ctx
            .all_fragments()
            .iter()
            .map(|f| f.y + f.height)
            .fold(0.0_f32, f32::max);
        return (
            Size {
                width: known_dimensions.width.unwrap_or(vert_block_extent),
                height: known_dimensions.height.unwrap_or(if vert_inline_extent > 0.0 {
                    vert_inline_extent
                } else {
                    balanced_height
                }),
            },
            MeasureBaselines::NONE,
        );
    }
    // R5104（CSS2 §10.3.7 shrink-to-fit）：auto 宽 abspos/fixed 叶的 taffy absolute
    // 测量臂以 Definite(CB 宽) 约束跑 ContentSize（max-content）测量——IFC 以该宽排出
    // 单行，measured_width = 文本真实 advance（如 247.4）；taffy 盒宽经 round_layout
    // 取整（247）后 paint Path B 以盒宽复排，247.4 > 247 折行 → layout 单行（h=18）
    // vs paint 两行（abspos-block-level-001 1.20% 恒红签名）。修 = 单行且未溢出时宽度
    // 上取整：盒宽 ≥ 文本 advance，paint 复排恰好容纳。abspos 自定尺寸盒不进流内相位
    // 网格（R4333 网格不变量只约束 in-flow），ceil 不破整页相位；溢出行
    //（measured_width > IFC 宽）与多行臂不动——盒宽 = avail 与 paint 复排一致
    //（chromium 窄 CB 语义同）。kill-switch `ZW_ABSPOS_SHRINK_TO_FIT=0`。
    let width_out = known_dimensions.width.unwrap_or(measured_width);
    let height_out = known_dimensions.height.unwrap_or(balanced_height);
    if known_dimensions.width.is_none()
        && !is_vertical
        && inline_ctx.lines.len() == 1
        && measured_width <= width
        && styles.get(&dom_id).is_some_and(|s| {
            matches!(
                s.position,
                zero_css_parser::values::PositionValue::Absolute | zero_css_parser::values::PositionValue::Fixed
            )
        })
        && crate::env_cache::default_on("ZW_ABSPOS_SHRINK_TO_FIT")
    {
        return (
            Size {
                width: measured_width.ceil(),
                height: height_out,
            },
            MeasureBaselines::NONE,
        );
    }
    // R5338（css-flexbox-1 §8.5/§4.2 first baseline）：首行基线随测量一并产出，
    // 供 flex 叶经 taffy first_baselines 参与基线对齐（此前恒 None → taffy 以
    // border-box 底边合成基线，align-items: baseline 退化为底对齐阶梯错位，
    // flexbox_align-items-baseline 实证）。基线坐标 = 行顶 y + 行内基线偏移
    //（内容系；调用方叠加 border/padding 顶距换算 border 系）。行级垂直域
    //（vertical writing-mode 臂）早退返回 None，维持合成基线，central 域挂账。
    // R6922G10（css-flexbox-1 §8.3 + CSS2 §10.8.1）：纯原子行内盒首行同样导出——
    // 空 inline-block 基线 = 自身底 margin 边缘（无行盒时），apply_vertical_alignment
    // 行 ascent 已按原子盒 baseline 取 max，line.baseline_y 即该语义位（chrome
    // flex-align-baseline-overflow-001 判例：div 首行 = 20px span 底缘 20，合成
    // 底边 40 使组基线落第二行、同线项错推 +80）。原子盒在 IFC 行内为
    // text 空且 font_size 0 的 run（IFC InlineItem::InlineBlock 臂约定）。
    // 无字形首行（仅 `<br>`、零内容 run）仍不导出：ZW 空行盒度量未按基线语义
    // 校准（chromium 取 br 行基线，ZW br 行高/基线近似值有偏），保守回退合成
    // 基线。FIXME: 行度量校准后放开（css-multicol/baseline-001 族依赖此项：
    // multicol 列感知基线未实现，双重合成 coincidence 绿，真实基线导出反而
    // 暴露缺口）。
    let first_baseline = inline_ctx
        .lines
        .first()
        .filter(|line| {
            line.runs.iter().any(|f| {
                f.text.chars().any(|c| !c.is_whitespace()) || (f.font_size == 0.0 && (f.width > 0.0 || f.height > 0.0))
            })
        })
        .map(|line| line.y + line.baseline_y)
        // R6922G10b（CSS2 §10.8.1）：无行盒叶基线合成 = 内容盒底缘（content
        // height；调用方叠加 border/padding 顶距 → border-box 底，同
        // unwrap_or(height) 合成形）。与 flex 层 unwrap_or(height) 恒等，故 flex
        // 直子行为不变；变化仅经 block.rs first_inflow_baseline 链传导——容器
        // flex item 首子为空原子盒/空块叶时取其底缘为真实链基线（overflow-001
        // div = 首 span 底缘 20，合成底边 40 使组基线落第二行错推 +80）。
        // 可折叠纯空白行同此臂（chrome 折叠后无行盒 → 底 margin 边缘）。竖排
        // 叶基线轴为横向，合成不走此处（早退臂维持 None）。
        .or_else(|| (!ifc_vertical).then_some(height_out));
    // 刀 k383㉕ R6925（css-align-3 §4.2 last baseline × CSS2 §10.8.1 行盒序）：
    // 叶 last 基线 = 末个含内容行盒的行顶 + 行内基线偏移——单行叶 first≡last
    //（末行即首行）；多行 strut（空 span+`<br>` 族）取末行，chrome 判例
    // flex-align-baseline-005 item1 want offset-y 20 ⇔ 末行基线 40（此前恒
    // None → flex 层 last.or(first) 跌回首行 20，组锚 −20 整组错抬）。行过滤
    // 谓词与 first 同源（原子盒 run 约定同 R6922G10 注）。
    // 自身竖排叶（R6924 x 基线同域 own_vertical && !ifc_vertical：IFC 为水平
    // 帧柱堆叠形态，行 y 是帧内堆叠残值）——竖排行内轴起点各柱共享（v-lr/v-rl
    // 每柱内容同贴 inline-start），物理 last 基线 = 末柱行内基线偏移＋首柱行顶
    //（不含帧堆叠 y；005 div3 判例 10，帧堆叠形 20 错值）。转置宿主域
    //（ifc_vertical）坐标轴随宿主交换，last 通道未接维持 None（FIXME ⑰ 列域
    // 切片另勘）。
    // 刀 k383㉘ R6928（css-overflow-4 §line-clamp × css-align-3 §4.2 last
    // baseline）：line-clamp Count(n) 盒的「last baseline」取预算内末个可见
    // 行盒——可见集 = 前 min(n, 行数) 行（与 R2431 `apply_line_clamp_cap` 截
    // 断语义同源）。预算外行在 postprocess 期收缩隐藏（R2467 `apply_cross_
    // block_line_clamp`），基线组若消费未裁末行会按不可见内容深锚错推同组项
    //（line-clamp-001 判例：5 行内容 cap 3，末可见行基线 120 vs 未裁 200 →
    // div got 190 want 110）。first 基线恒在预算内不动；Auto 钳制由块尺寸约
    // 束驱动（布局期才可知），此处不预演。竖排叶早退臂维持 None（FIXME ⑰
    // 列域切片）。FIXME: 嵌套块内容的逐行预算切片（line-clamp-001 item
    // 15/19/23/25 形，行预算需经块链下传到子叶测量）未接。
    let clamp_visible_budget = measure_style.and_then(|s| match s.line_clamp {
        zero_style_system::property::types::LineClampComputedValue::Count(n) => Some(n as usize),
        _ => None,
    });
    let last_baseline = if ifc_vertical {
        None
    } else {
        let has_content = |line: &crate::inline::LineBox| {
            line.runs.iter().any(|f| {
                f.text.chars().any(|c| !c.is_whitespace()) || (f.font_size == 0.0 && (f.width > 0.0 || f.height > 0.0))
            })
        };
        let visible_lines = match clamp_visible_budget {
            Some(n) => &inline_ctx.lines[..n.min(inline_ctx.lines.len())],
            None => &inline_ctx.lines[..],
        };
        visible_lines
            .iter()
            .rev()
            .find(|line| has_content(line))
            .map(|last_line| {
                if own_vertical && !ifc_vertical {
                    let first_y = inline_ctx.lines.first().map(|l| l.y).unwrap_or(0.0);
                    first_y + last_line.baseline_y
                } else {
                    last_line.y + last_line.baseline_y
                }
            })
    };
    // 刀 k383㉔ R6924（css-align-3 §9.2 列域交叉轴基线 × css-writing-modes-3 §2
    // 行柱几何）：未交换 htb 帧中的自身竖排叶（父非竖排 → ifc_vertical=false；
    // R6922 正交域竖排叶走上方列流臂早退不达此处）导出 x 基线。行柱宽 =
    // line-height，文本按 <br>/列断分 n 柱（本臂 IFC 为水平帧，行数 = 列数）：
    // v-rl 列自右向左流——first 列贴右（x = bl+pl+content_w−lh/2）、last 列贴
    // 左（bl+pl+lh/2）；v-lr 镜像；单列叶 first≡last（同柱，§9.2 facing 判据
    // 对称成立）。border 系（自物理左缘）；content_w 取 content-box Definite
    // 可用宽（taffy leaf 层已按 known−inset 换算；intrinsic 通道走 R4437 臂
    // 早退不达此处）。kill-switch 同 R5338 链（ZW_FLEX_LEAF_BASELINE=0 全通
    // 道旁路）。FIXME: 列域垂直 writing-mode 容器（转置帧）x 基线通道未接。
    let vertical_x_baselines = if own_vertical && !ifc_vertical && crate::env_cache::default_on("ZW_FLEX_LEAF_BASELINE")
    {
        let n = inline_ctx.lines.len();
        if n > 0
            && let Some(s) = measure_style
        {
            use zero_css_parser::values::LengthValue;
            let px = |v: &LengthValue| match v {
                LengthValue::Px(p) if p.is_finite() => *p as f32,
                _ => 0.0,
            };
            use zero_style_system::property::types::BorderStyleValue;
            let bl = if matches!(s.border_left_style, BorderStyleValue::None | BorderStyleValue::Hidden) {
                0.0
            } else {
                px(&s.border_left_width)
            };
            let start_inset = bl + px(&s.padding_left);
            let br = if matches!(s.border_right_style, BorderStyleValue::None | BorderStyleValue::Hidden) {
                0.0
            } else {
                px(&s.border_right_width)
            };
            let lh = crate::inline::resolve_font_metrics(Some(s)).1;
            // OPTIMIZATION(k383㉔)：行柱宽度 = 行高（css-writing-modes-3 §2 行柱几何
            // 结构真值，n 柱宽 = n×lh），不取 available_space.width——flex 收集期
            // 预演 known 携带主轴残值口径，按 taffy border-box 约定回退 inset 后
            // 污染行柱宽（flex-align-baseline-001 div1 54 应 40 实证）。
            // FIXME(k383㉔)：行内轴含 inline-block 子块且超行高时柱宽 > lh，此处
            // 低估；出现失败页再挂子块 extent 通道。
            let content_w = n as f32 * lh;
            let half = lh / 2.0;
            let is_rl = matches!(s.writing_mode, WritingModeValue::VerticalRl);
            let first = start_inset + if is_rl { content_w - half } else { half };
            let last = if n > 1 {
                start_inset + if is_rl { half } else { content_w - half }
            } else {
                first
            };
            // 刀 k383㉔：物理交叉宽（border-box）随基线对同通道导出——列域锚
            // outer 需结构真值（转置帧 size 槽是行进残值口径，不可用）。
            let column_cross = Some(content_w + start_inset + px(&s.padding_right) + br);
            Some((first, last, column_cross))
        } else {
            None
        }
    } else {
        None
    };
    (
        Size {
            width: width_out,
            height: height_out,
        },
        MeasureBaselines {
            first: Point {
                x: vertical_x_baselines.map(|(first, _, _)| first),
                y: first_baseline,
            },
            last: Point {
                x: vertical_x_baselines.map(|(_, last, _)| last),
                y: last_baseline,
            },
            column_cross_size: vertical_x_baselines.and_then(|(_, _, cross)| cross),
        },
    )
}

/// 兼容包装：多数调用方只消费尺寸（原 `measure_text_content` 语义不变）。
/// 基线仅 flex 基线对齐链消费（engine measure 闭包走 [`measure_text_content_with_baseline`]）。
#[allow(clippy::too_many_arguments)] // 与被包装函数同参（R4332 run_in_prepended 同源）
pub(crate) fn measure_text_content(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    dom_id: NodeId,
    known_dimensions: Size<Option<f32>>,
    available_space: Size<AvailableSpace>,
    img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
    inline_fonts: InlineFontContext<'_>,
    run_in_prepended: Option<NodeId>,
) -> Size<f32> {
    // 刀k531：无 taffy style 语境（intrinsic 宽测量面）→ ar=None，传送臂不触发。
    measure_text_content_with_baseline(
        doc,
        styles,
        dom_id,
        known_dimensions,
        available_space,
        img_intrinsic_sizes,
        inline_fonts,
        run_in_prepended,
        None,
    )
    .0
}

/// 为包含 float 元素的容器重新测量行内文本，使文本环绕 float 排列。
///
/// 工作原理：
/// 1. 遍历 LayoutBox 树，找到同时包含 float 子元素和直接文本内容的容器
/// 2. 收集容器内的 float 元素的几何信息，构建 FloatExclusion 列表
/// 3. 使用 float exclusions 重新运行 InlineFormattingContext 排列文本
/// 4. 用重新排列后的行盒更新容器的内部布局信息
pub(crate) fn remeasure_text_with_float_exclusions(
    box_node: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
    inline_fonts: InlineFontContext<'_>,
) {
    remeasure_text_with_float_exclusions_inner(box_node, doc, styles, img_intrinsic_sizes, inline_fonts, false, false);
}

fn remeasure_text_with_float_exclusions_inner(
    box_node: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
    inline_fonts: InlineFontContext<'_>,
    claimed_nested_floats: bool,
    in_multicol: bool,
) {
    // R5446：嵌套 float 收集（认领子树跳过——float 已由祖先容器处理）。
    let (mut nested, nested_claimed) =
        if nested_inline_float_enabled() && !claimed_nested_floats && !box_node.writing_mode.is_vertical_block_flow() {
            collect_nested_inline_floats(box_node, styles)
        } else {
            (Vec::new(), std::collections::HashSet::new())
        };
    // 收集此容器的 float 排除区域
    let has_floats = box_node.children.iter().any(|c| !matches!(c.float, FloatValue::None)) || !nested.is_empty();

    if has_floats {
        // R3784：float 行内流锚 y 两遍测量第一遍——无 exclusion IFC 跑到每个 float 子的
        // FloatAnchor 条目，取得该 float 在源序中的行盒累计 y（CSS §9.5.1：float outer
        // top 不得高于源序前文的行盒顶）。taffy 把 float 当 block 堆叠 → [文本 + float +
        // 文本] 的 float 落 y=0（应 = 前置文本行高，如 auto-015 的 L1-L4 后 = 128）。
        // 用锚 y 下推 float 子 → exclusions 用正确 y 构建 → 第二遍 exclusion-aware IFC。
        // kill-switch `ZW_FLOAT_ANCHOR_Y=0` 回退。
        let mut anchor_ctx: Option<InlineFormattingContext> = None;
        if crate::env_cache::default_on("ZW_FLOAT_ANCHOR_Y")
            && let Some(dom_id) = box_node.node_id
            && has_inline_content(doc, styles, dom_id)
        {
            let container_width = box_node.content_width;
            let no_wrap = resolve_no_wrap_for_ifc_measure(styles.get(&dom_id));
            let mut ctx = InlineFormattingContext::new(container_width)
                .with_no_wrap(no_wrap)
                .with_preserve_whitespace(resolve_preserve_for_ifc_measure(styles.get(&dom_id)))
                .with_break_at_newline(resolve_break_at_newline_for_ifc_measure(styles.get(&dom_id)));
            ctx = configure_inline_fonts(ctx, inline_fonts, false);
            // R4332：并入 run-in 前缀参与重测（与 measure 路径同源，行形状一致）。
            if let Some(run_in_id) = box_node.run_in_prepended {
                ctx.set_run_in_prepended(run_in_id);
            }
            ctx.layout(doc, dom_id, styles);
            let anchor_y_map = ctx.float_anchor_ys.clone();
            anchor_ctx = Some(ctx);
            for child in box_node.children.iter_mut() {
                if matches!(child.float, FloatValue::None) {
                    continue;
                }
                if let Some(fid) = child.node_id
                    && let Some(anchor_y) = anchor_y_map.get(&fid)
                {
                    // float 不高于锚位（前文行盒顶）；已更低（clear/前 float 堆叠）则保留。
                    // R5442：锚位 0（IFC 起点，无前文内容行）不推——规则 6 无更早行盒，
                    // 静态位已合规（见 FLOAT_ANCHOR_PRE_GATE 文档）。
                    if (!*FLOAT_ANCHOR_PRE_GATE || *anchor_y > 0.0) && *anchor_y > child.y {
                        child.y = *anchor_y;
                    }
                }
            }
            // R5446：嵌套 float 高补测——collector 在步 6 入口取样 `child.height`，
            // 此刻 taffy 对 float 叶子的内容高欠计恒 0（R3787 直接臂同问题，彼处由
            // float_h_backfill 按其 DOM 子树补测）；0 高致排除带被 w/h 过滤丢弃 +
            // float_bottom 恒 0 → 容器高度塌 0（floats-149 div.block 绿条消失实证）。
            // 补测值只进 `nf.height`（exclusion/float_bottom 消费），不写 LayoutBox
            // ——后继 pass 与 paint 路径各有自己的回填语义。kill-switch 同直接臂
            // `ZW_FLOAT_H_BACKFILL=0`。R5487：补测前移至目标计算前——级联降带 y
            // 取 prev.y+prev.h 需真高（0 高会使堆叠塌回同带）。
            if !nested.is_empty() && crate::env_cache::default_on("ZW_FLOAT_H_BACKFILL") {
                for nf in &mut nested {
                    if nf.height > 0.0 {
                        continue;
                    }
                    let fid = nf.fid;
                    let width = nf.width;
                    let m = measure_text_content(
                        doc,
                        styles,
                        fid,
                        Size {
                            width: Some(width),
                            height: None,
                        },
                        Size {
                            width: AvailableSpace::Definite(width),
                            height: AvailableSpace::Definite(f32::INFINITY),
                        },
                        img_intrinsic_sizes,
                        inline_fonts,
                        // R4332：float 非 run-in 后继块，无前缀可并入。
                        None,
                    );
                    if m.height > nf.height {
                        nf.height = m.height;
                    }
                }
            }
            // R5446：嵌套 float 目标——y=锚行顶（无条件；见 NestedInlineFloatInfo.target
            // 注），x=§9.5.1 rule 6 方向极值缘。盒写入延后到 sync 后（`target` 先供
            // exclusion/containment 使用，写入需 sync 后的父链偏移）。
            // R5487（CSS2 §9.5.1 float 横向排布）：左 float 序列级联——chromium 定谳
            //（google-chrome headless 四形 oracle，R5486 归因轮）：fit 判定用 inline
            // 光标位 = 前 float 右缘 + wrapper 链偏移（ml=40 层两 50% float：cursor=
            // 240，可用 160<200 → 降带 (0, prev_bottom)；ml=0 并排放带右缘）；fit 时
            // y 取 max(锚, 前 float 顶)（§9.5.1 rule 2 顶不低于前 float），x=带右缘
            // （前 float 右缘）；不 fit 时 y=max(锚, 前 float 底)、x=带左缘（own ml）。
            // 旧径（逐 float 独立目标）同层 float 全钉带原点重叠。右 float 维持
            // 极值缘臂（镜像域另案观察）。kill-switch `ZW_NESTED_FLOAT_CASCADE=0`。
            // R5489（CSS2 §9.5.1 镜像域，chromium 五形 oracle R5488 定谳）：右 float
            // 镜像序列级联——fit 判定可用＝前右 float 左缘−wrapper 链偏移（r_a：240−40
            // =200≥160 fit；r_orig：200−40=160<200 降带）；fit→y=max(锚,前顶)、x=前
            // 左缘−w（r_a (80,0)＝放前左缘非光标位）；不 fit→y=max(锚,前底)、x=极值缘
            //（r_orig (200,18)）。左右各自独立序列（混合交互 rule 4 外缘约束另案）。
            if !nested.is_empty() {
                let cw = box_node.content_width;
                let cascade = nested_float_cascade_enabled();
                // R5487/R5489：已落位左/右 float 序列（目标空间，容器 content-box
                // 相对）——左 float 入 placed、右 float 入 placed_r，各自序列内避让。
                let mut placed: Vec<(f32, f32, f32, f32)> = Vec::new();
                let mut placed_r: Vec<(f32, f32, f32, f32)> = Vec::new();
                for nf in &mut nested {
                    let Some(anchor_y) = anchor_y_map.get(&nf.fid) else {
                        continue;
                    };
                    let prev = if !cascade {
                        None
                    } else if nf.is_left {
                        placed.last().copied()
                    } else {
                        placed_r.last().copied()
                    };
                    // R5493（CSS2 §9.5.1 × inline box 侧 margin 首 fragment 语义，
                    // chromium oracle p14/p20b/p22/h 形定谳）：候选目标带 band =
                    // max(锚行, prev 顶)（rule 2 顶不低于前 float）。链偏移只在目标带
                    // ＝本 wrapper 首行（anchor_y）时计入——inline 侧 margin 随盒首
                    // fragment 生效，float 降带后同 wrapper 的后继 float 落在续行
                    // fragment，不再带链偏移（ml40 形 f2 cursor 440 降带 (0,18)、f3
                    // band2 cursor 400 边界 fit 并排 (400,18)；右 float 镜像 f3 (0,18)；
                    // wrap ml100 链形 f3 (350,18) 同；p20b band0 第三 float 仍含链偏移
                    // cursor 680 → 130px 降带，ml 只豁免降带后的续行）。fit 判定带占用
                    // ＝已落位序列中 y==band 的最右者（源序单调、同带不重叠），跨带
                    // prev（R5487④ 双层形 float2：band 18 无同带占用）不参与 cursor
                    //——空带 fit 放带缘（own ml / 极值缘），chromium ④ (0,18) 维持。
                    let (ty, tx) = if let Some((py, _, _, ph)) = prev {
                        let band = (*anchor_y).max(py);
                        let chain_offset = if band == *anchor_y { nf.chain_offset } else { 0.0 };
                        if nf.is_left {
                            let band_occ = placed.iter().rev().find(|p| p.0 == band).copied();
                            if let Some((oy, ox, ow, oh)) = band_occ {
                                let cursor = ox + ow + chain_offset;
                                if nf.width <= (cw - cursor) {
                                    (band, ox + ow)
                                } else {
                                    (oy + oh, nf.margin_left)
                                }
                            } else if nf.width <= (cw - chain_offset) {
                                (band, nf.margin_left)
                            } else {
                                (band.max(py + ph), nf.margin_left)
                            }
                        } else {
                            let band_occ = placed_r.iter().rev().find(|p| p.0 == band).copied();
                            let extreme = (cw - nf.width - nf.margin_right).max(0.0);
                            if let Some((oy, ox, _, oh)) = band_occ {
                                let avail = ox - chain_offset;
                                if nf.width <= avail {
                                    (band, ox - nf.width)
                                } else {
                                    (oy + oh, extreme)
                                }
                            } else if nf.width <= (cw - chain_offset) {
                                (band, extreme)
                            } else {
                                (band.max(py + ph), extreme)
                            }
                        }
                    } else {
                        let tx = if nf.is_left {
                            nf.margin_left
                        } else {
                            (cw - nf.width - nf.margin_right).max(0.0)
                        };
                        (*anchor_y, tx)
                    };
                    nf.target = Some((ty, tx));
                    if nf.is_left {
                        placed.push((ty, tx, nf.width, nf.height));
                    } else {
                        placed_r.push((ty, tx, nf.width, nf.height));
                    }
                }
            }
        }

        // 构建 float 排除区域列表
        // R3787：float 子此刻 h=0（taffy 对 float 叶子的内容高欠计，其 LayoutBox 子树
        // 尚未终化）时按其 DOM 子树跑 IFC 补测内容高（CSS §9.5.1：float 的排除带高度 =
        // 其 margin box；auto-015 的 300px float 占满 200px 容器，排除带决定后续行是否
        // 被推过 clamp 边界）。补测值只进 exclusion（不覆盖 LayoutBox.height——后继
        // pass 与 paint 路径各有自己的回填语义），排除带据此正确参与推压判据。
        // 已有高度的 float（h>0，如 007 的 80px）不重复测量（零开销）。
        // kill-switch `ZW_FLOAT_H_BACKFILL=0` 回退（default-on）。
        let float_h_backfill = crate::env_cache::default_on("ZW_FLOAT_H_BACKFILL");
        let mut exclusions: Vec<FloatExclusion> = box_node
            .children
            .iter()
            .filter(|c| !matches!(c.float, FloatValue::None))
            .filter_map(|c| {
                // c.y 现在是相对于父级内容区域的坐标（与 taffy 一致）
                let rel_y = c.y;
                if c.width <= 0.0 {
                    return None;
                }
                // R3787：h<=0 的 float 按其 DOM 子树补测内容高（宽用自身 width；容器宽
                // 未知时按 0 = 最长不可拆单元行，仅影响 exclusion 高度精度）。
                let mut height = c.height;
                if float_h_backfill
                    && height <= 0.0
                    && let Some(fid) = c.node_id
                {
                    let m = measure_text_content(
                        doc,
                        styles,
                        fid,
                        Size {
                            width: Some(c.width),
                            height: None,
                        },
                        Size {
                            width: AvailableSpace::Definite(c.width),
                            height: AvailableSpace::Definite(f32::INFINITY),
                        },
                        img_intrinsic_sizes,
                        inline_fonts,
                        // R4332：float 子非 run-in 后继块，无前缀可并入。
                        None,
                    );
                    if m.height > height {
                        height = m.height;
                    }
                }
                if height <= 0.0 {
                    return None;
                }
                // R5442：按 margin-box 带判弃/裁顶（旧 border 顶 rel_y<0 整带丢弃）。
                // 带顶 = border 顶 − mt（R5312 margin-box 口径）；带底 ≤ 0（整带在容器
                // 顶上方）不约束任何行 → 丢弃；跨顶带裁顶保留可见段——锚位门放开负 mt
                // float 后 test4 形（img mt −30 静态位 −30）带恰为 [0,15]，文本按规范绕
                // 可见段排（R5439 oracle：spec 文本带 rel 15）。IFC 行盒 y ≥ 0，裁顶对
                // 既有 rel_y ≥ 0 带的行排不可见。
                let band_top = rel_y - c.margin_top;
                let band_bottom = band_top + (c.margin_top + height + c.margin_bottom);
                if band_bottom <= 0.0 {
                    return None;
                }
                let clipped_top = band_top.max(0.0);
                Some(FloatExclusion {
                    // R5312：margin-box 口径（同 compute_final own_floats——taffy native
                    // float 下 c.x/c.y 为 border-box 位，`+margin` 双计致 span 挤行/右移）。
                    y: clipped_top,
                    height: band_bottom - clipped_top,
                    width: c.width + c.margin_left + c.margin_right,
                    x: c.x - c.margin_left,
                    is_left: matches!(c.float, FloatValue::Left),
                })
            })
            .collect();
        // R5446：嵌套 float 排除带——margin-box 口径同上，y 用锚目标（此刻盒 y 仍是
        // wrapper 帧堆叠位，sync 后才回写目标位）。
        for nf in &nested {
            let Some((ty, tx)) = nf.target else {
                continue;
            };
            if nf.width <= 0.0 || nf.height <= 0.0 {
                continue;
            }
            let band_top = ty - nf.margin_top;
            let band_bottom = band_top + (nf.margin_top + nf.height + nf.margin_bottom);
            if band_bottom <= 0.0 {
                continue;
            }
            let clipped_top = band_top.max(0.0);
            exclusions.push(FloatExclusion {
                y: clipped_top,
                height: band_bottom - clipped_top,
                width: nf.width + nf.margin_left + nf.margin_right,
                x: tx - nf.margin_left,
                is_left: nf.is_left,
            });
        }

        // 如果有排除区域且容器有行内级内容
        // R3783：旧 gate `!exclusions.is_empty()`——float 子此刻 h=0（未测量）时 exclusion
        // 被 h<=0 过滤 → exclusions 空 → 整个 IFC 重测 + 底边扩展被跳过 → [文本 + float +
        // 文本] 容器高度塌 0（float 在本 pass 之后才获得自身高度，容器永不补扩；
        // line-clamp-auto-015 整页塌 0 = 20.94%）。现改为只要容器有 float 子 + 行内内容
        // 就跑（exclusions 空时 IFC 照常重测，text_height 正确）。
        if let Some(dom_id) = box_node.node_id
            && has_inline_content(doc, styles, dom_id)
        {
            // 收集 inline-block 子元素的 LayoutBox 尺寸
            let ib_sizes: HashMap<NodeId, (f32, f32)> = box_node
                .children
                .iter()
                .filter(|c| {
                    c.node_id.is_some_and(|id| {
                        styles
                            .get(&id)
                            .is_some_and(|s| matches!(s.display, DisplayValue::InlineBlock))
                            || is_inline_canvas(doc, id, styles)
                    })
                })
                .filter_map(|c| {
                    let node_id = c.node_id?;
                    Some((node_id, (c.width, c.height)))
                })
                .collect();

            // 重新运行 inline layout with float exclusions
            let container_width = box_node.content_width;
            let is_vertical = matches!(
                box_node.writing_mode,
                WritingModeValue::VerticalRl | WritingModeValue::VerticalLr
            );
            let is_vertical_rtl = matches!(box_node.writing_mode, WritingModeValue::VerticalRl);
            let text_align = resolve_text_align(styles.get(&dom_id));
            let text_align_last = resolve_text_align_last(styles.get(&dom_id));
            let no_wrap = resolve_no_wrap_for_ifc_measure(styles.get(&dom_id));
            let mut inline_ctx = InlineFormattingContext::new(container_width)
                .with_float_exclusions(exclusions)
                .with_vertical(is_vertical)
                .with_vertical_rtl(is_vertical_rtl)
                .with_text_align(text_align)
                .with_text_group_align(resolve_text_group_align(styles.get(&dom_id)))
                .with_text_align_last(text_align_last)
                .with_no_wrap(no_wrap)
                .with_inline_block_sizes(ib_sizes)
                // R4469：块轴 central baseline 偏移表（与 compute_final 存储路径同源）。
                .with_vertical_central_baselines(if is_vertical {
                    collect_vertical_central_baselines(box_node, styles)
                } else {
                    HashMap::new()
                })
                .with_img_intrinsic_sizes(img_intrinsic_sizes.clone());
            inline_ctx = configure_inline_fonts(inline_ctx, inline_fonts, false);
            // R4332：并入 run-in 前缀参与重测（与 measure 路径同源，行形状一致）。
            if let Some(run_in_id) = box_node.run_in_prepended {
                inline_ctx.set_run_in_prepended(run_in_id);
            }
            inline_ctx.layout(doc, dom_id, styles);

            // R5215（CSS2 §9.2.1.1）：混排容器（float 子 + 流内 block-level 子 + inline
            // 内容并存）不入 IFC 消费面——本 IFC 行模型把全部 inline run 当**单一连续
            // 行流**排布，无视中间的 block 兄弟（floats-wrap-top-below-002l-ref：body
            // [float + inline-block span + block div + inline-block span] 的 span2 行叠在
            // span1 之下 y=50，div 被无视；body 高被双向收敛到 span 行和 106，应 206）。
            // 混排时原子子盒几何交由 taffy 基线 + R5215 流参与者重定位 + 终末
            // apply_inline_block_float_avoidance 承担，行盒高/盒同步双双跳过。
            // kill-switch 同 `ZW_R5215_ATOMIC_FLOW=0`。
            let r5215_mixed_container = crate::env_cache::default_on("ZW_R5215_ATOMIC_FLOW")
                && box_node.children.iter().any(|c| {
                    c.is_block_level
                            && !c.is_absolute
                            && !c.is_fixed
                            && matches!(c.float, FloatValue::None)
                            // 刀k529 slice2：未浮动 atomic inline-level 子是行内参与者，
                            // 不构成混排阻断（见 nonfloated_atomic_inline_child 文档）。
                            && !nonfloated_atomic_inline_child(c, styles)
                });

            // 存储 IFC 片段中各文本节点的 font_size，供 paint 系统计算基线偏移
            store_font_sizes_from_ifc(&inline_ctx, box_node, doc, styles);
            if !r5215_mixed_container {
                // R5232：归因节点祖先链映射供盒 x 收紧到子孙内容首缘。
                let owner_ancestors = build_inline_owner_ancestor_map(doc, box_node.node_id.unwrap_or(dom_id), styles);
                sync_inline_child_boxes_from_ifc_with_ancestors(box_node, &inline_ctx, styles, &owner_ancestors, doc);
                // R4234：atomic inline（img / inline-block）子盒位置同步——排除感知 IFC 把
                // 行首原子盒下推/缩排后，其 LayoutBox 若停在 taffy 块堆叠位（float-unaware）
                // 会与 float 重叠（c414-flt-fit-001 的 br img 落在首行起点）。all-or-nothing
                // 语义（任一 atomic 子缺 fragment 即整体不动）防半同步撕裂。
                sync_inline_block_positions_from_ifc(box_node, &inline_ctx, doc, styles);
                // R4941：提升原子行内级盒行位同步（承诺函数补实现，见 fn 文档）。
                sync_hoisted_atomic_positions_from_ifc(box_node, &inline_ctx, doc, styles);
                // R5446：嵌套 float 目标位回写（sync 已定 wrapper 盒几何，父链偏移取现值）。
                if !nested.is_empty() {
                    let targets: Vec<(NodeId, f32, f32)> = nested
                        .iter()
                        .filter_map(|nf| nf.target.map(|(ty, tx)| (nf.fid, tx, ty)))
                        .collect();
                    if !targets.is_empty() {
                        apply_nested_float_writeback(box_node, &targets, 0.0, 0.0);
                    }
                }
            }

            // R3784：clamp 点后的 float 子隐藏（css-overflow-4 with-floats-003：「floats
            // after the clamp point are always hidden」）。锚行号 ≥ clamp cap = float 在
            // 源序中落入 clamp 点后的行 → 整体隐藏（paint 跳过 + 不计 float_bottom）。
            // R3785：第二判据——float 自身占位推压了行（auto-015 assert「the float and
            // the line will both be hidden」）：float 顶 ≥ clamp 边界 − 一行高（float 占
            // 据了最后一个保留行之后的槽，其后行全被推过边界）。两判据任一命中即隐藏。
            if inline_ctx.clamped
                && let Some(cap) = inline_ctx.line_clamp
            {
                let lh = inline_ctx.lines.first().map(|l| l.height).unwrap_or(0.0);
                let boundary = cap as f32 * lh;
                for child in box_node.children.iter_mut() {
                    if matches!(child.float, FloatValue::None) {
                        continue;
                    }
                    let after_clamp_point = child.node_id.is_some_and(|fid| {
                        anchor_ctx
                            .as_ref()
                            .and_then(|ctx| ctx.float_anchor_line_idxs.get(&fid))
                            .is_some_and(|idx| *idx >= cap)
                    });
                    let occupies_hidden_slot = child.y >= boundary - lh - 0.5;
                    if after_clamp_point || occupies_hidden_slot {
                        child.line_clamp_hidden = true;
                    }
                }
            }

            // 容器高度需要包含 float 元素占用的空间
            // R3785：text extent 用**末保留行的真实底**（含 float 推压空隙的行位）——
            // total_height() 顺序累计高度和，px-cap 后（末行 y=128 3 行）extent=128 而
            // 和=96；且 compute_final 的 float-unaware IFC 先行 cap（无 exclusion 平坦行
            // → 5 行 160），remeasure 的 px-cap extent（128）更小——auto 高 float 容器
            // 须**双向**收敛到 exclusion-aware 值（既扩也缩）。
            let text_height = inline_ctx
                .lines
                .last()
                .map(|l| l.y + l.height)
                .unwrap_or_else(|| inline_ctx.total_height());
            let float_bottom = box_node
                .children
                .iter()
                .filter(|c| !matches!(c.float, FloatValue::None) && !c.line_clamp_hidden)
                .map(|c| c.y + c.height + c.margin_bottom)
                .chain(
                    // R5446：嵌套 float 底计入（锚目标 + margin-box 底；盒 y 此刻仍是
                    // wrapper 帧位不可用）。
                    nested
                        .iter()
                        .filter_map(|nf| nf.target.map(|(ty, _)| ty + nf.height + nf.margin_bottom)),
                )
                .fold(0.0_f32, f32::max);

            // 使用文本和 float 中较大的高度
            // R5026（CSS 2.1 §10.6.3 vs §10.6.7）：float 底**仅 BFC 根**计入 auto 高——
            // plain block（IFC 容器，overflow:visible 非 BFC）的 auto 高 = 行盒底，float
            // 子溢出容器不撑高（chromium：floats-wrap-top-below-inline-001l body{border}
            // 高 105 不含 150 float，ZW 旧无条件 max(float_bottom) 致 border 底下探 50px）。
            // BFC 触发集（§9.4.1）：is_flow_root（flow-root/inline-block/contain:layout|
            // paint）+ float/abspos/fixed 自身 + multicol + 布局容器（flex/grid/table 系，
            // 高度路径不同但保守并入）+ table-caption + overflow 非 visible。
            // env ZW_IFC_AUTOHEIGHT_BFC=0 回退（R5470 翻默认 **default-on**——机制按
            // §10.6.3/§10.6.7 正确且 chromium oracle 探针吻合；c5525-fltmrgn 最小页
            // min-a 实证 float extent 计入普通块高使前驱后兄弟位 +15px 偏低，与
            // R5470 兄弟传播臂配套）。R5026 时代 default-off 记录的两处暴露
            //（floats-no-content-beside-001 / floats-clear-multicol-001 的 cleared-br
            // 行位/多列内部既存偏差）随传播臂 A/B 复核，见 docs/goal/rendering-compat。
            let establishes_bfc = box_node.is_flow_root
                || !matches!(box_node.float, FloatValue::None)
                || box_node.is_absolute
                || box_node.is_fixed
                || box_node.is_multicol
                || box_node.is_layout_container
                || box_node.is_table_caption
                || !matches!(box_node.overflow_x, OverflowClip::Visible)
                || !matches!(box_node.overflow_y, OverflowClip::Visible);
            let bfc_gate = crate::env_cache::default_on("ZW_IFC_AUTOHEIGHT_BFC");
            // R5470：行盒证据门——text_height=0（IFC 零行盒）时行盒底不可信，不得据以
            // 收窄：floats-149 的 .block 流内内容经 display:inline div 中间层物化后子
            // span 块化 float（§9.7 块化＝BFC 根），文本行合法归属 float 自身 IFC
            //（R5475 已落盘单行 float 自持行盒），本容器 IFC 收集 0 文本行＝spec 正确
            //（收集器视块级 span 发 FloatAnchor 不下探，chromium 同构）而非行盒归属
            // 缺陷——零行盒普通块高度真值来自 float extent（§10.6.7 域），塌缩到
            // text_height=0 即绿条消失（floats-149 形）。（R5492 勘误：该结论只对
            // float 自持行盒形成立，chromium oracle p1-p5 定谳行盒存在性二分——
            // float_bottom 是 strut 缺失的近似而非 §10.6.7 域真值，R5476「恒久保留」
            // 立场随之作废，零行盒臂改 strut/0 二分，见下。）multicol 子树同退旧口径
            //（floats-clear-multicol-001：列断流里 float 参与列内布局并撑列，§10.6.3
            // 单列收窄把 .container 250→20 致 br clear 的 clearance/列位判定链断，
            // clear 从第三列 float 尾错回第一列）。
            // R5492（CSS2 §9.4.2 × §10.6.3）：零行盒普通块 strut/0 二分——text_height
            // =0 时行盒存在性由行内流内容定：含非零水平 mpb 行内部分（collect 期
            // `has_nonzero_mpb_inline_part` 置位，§9.4.2）→ 容器 strut 计入（§10.8.1，
            // R5298 捕获值；line-height:0 容器解析 0 同 chromium）；全零 mpb 且无文本
            // ＝零高行盒 → 块高 0。两臂 float 均不计入（§10.6.3 普通块 auto 高＝行盒
            // 底）。竖排域排除——行盒语义沿块轴转置（lines 坐标系竖排下非 y 轴），
            // §9.4.2 二分是水平书写域结论，R1043 结构缺口域维持旧口径（r5459 viv
            // kill-switch 形 vertical-rl + h-tb float 实证：误触发把塌陷态 ch 40→0）。
            // chromium oracle 定谳：floats-149 形 ml40 → blk=18（strut）、同构
            // 无 ml → blk=0（零高行盒），float extent（36）均不计；旧 float_bottom
            // 近似仅 strut 值碰巧等值时绿（p1）。kill-switch
            // `ZW_INLINE_ZEROBOX_STRUT=0` 回退 float_bottom 近似（R5470 旧径）。
            let content_height = if bfc_gate && !establishes_bfc && text_height > 0.0 && !in_multicol {
                text_height
            } else if bfc_gate
                && !establishes_bfc
                && !in_multicol
                && !inline_ctx.vertical
                && text_height <= 0.0
                && crate::inline::inline_zerobox_strut_enabled()
            {
                if inline_ctx.has_nonzero_mpb_inline_part.get() {
                    inline_ctx.container_strut_line_height
                } else {
                    0.0
                }
            } else {
                // R5493（CSS2 §10.6.7 × §9.4.2，chromium p23 oracle）：BFC 根高同样
                // 计零高行盒 strut——行盒存在（非零 mpb 信号）且 text_height=0 时
                // max(strut, float_bottom)（p23：flow-root + inline ml40 + 单 10px
                // float，带底 10 < strut 18 → 容器 18；p6/p7/p19 带底 > strut 时
                // float 带底胜出）。竖排/multicol 排除口径同 R5492 臂；kill-switch
                // 同 `ZW_INLINE_ZEROBOX_STRUT`（0 → 纯 float_bottom 旧径）。
                let strut_floor = if bfc_gate
                    && establishes_bfc
                    && !in_multicol
                    && !inline_ctx.vertical
                    && text_height <= 0.0
                    && crate::inline::inline_zerobox_strut_enabled()
                    && inline_ctx.has_nonzero_mpb_inline_part.get()
                {
                    inline_ctx.container_strut_line_height
                } else {
                    0.0
                };
                text_height.max(float_bottom).max(strut_floor)
            };
            // 更新容器的内容高度：文本环绕 float 后可能需要更大的高度。
            // ★ R1616：仅 height:auto 容器才按 float/文本底扩展——definite height
            //（如 height:100px）容器 float 应溢出而非撑高（CSS §10.5/§10.6：显式高度
            // 不被 float 子覆盖）。floats-placement-006：container height:100 +
            // float-left clear:both @y=100 被错误扩到 150（float_bottom=150）。
            // env ZW_REMEASURE_FLOAT_DEFHEIGHT=0 关闭（kill-switch，default-on）：
            // 关闭时退回旧行为（无视 is_auto_height，一律扩展）。
            let fix_active = crate::env_cache::default_on("ZW_REMEASURE_FLOAT_DEFHEIGHT");
            let is_auto_height = box_node
                .node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| matches!(s.height, LengthValue::Auto));
            // R4074（css-sizing-4 §4.2 transferred size）：aspect-ratio 双 auto 的 plain
            // block 高度由 transfer pass（width/ratio 与内容取大 + min/max 钳制）决定，
            // IFC 行盒高（内容仅一行 10px 时远小于传递值）不得覆盖——双向收敛会把
            // block-aspect-ratio-026 的 100×100 收缩回内容高 30（+padding）。
            let has_ar_transfer = box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                s.aspect_ratio.is_some_and(|r| r > 0.0)
                    && matches!(s.width, LengthValue::Auto)
                    && matches!(s.height, LengthValue::Auto)
            });
            // 刀⑫（css-sizing-4 §funcdef-width-stretch）：stretch 高族槽已由布局期
            // 槽解析 pass 写定 used 高（taffy definite；级联 typed 高保持 Auto）——
            // 内容回填把 stretch(50px)+mb50+border100 的地板值 100 覆写成内容高
            // 118（rk520h 钉测实证）。同 R1616 definite 高不被 float 子覆盖口径＋
            // k299 calc-size 槽门先例（宽臂同形）：高族槽承载盒不按 auto 内容高扩。
            let has_stretch_height_slot = box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                s.stretch_size_slots
                    .as_ref()
                    .is_some_and(|sl| sl.height.is_some() || sl.min_height.is_some() || sl.max_height.is_some())
            });
            let should_expand = if fix_active {
                is_auto_height && !has_ar_transfer && !has_stretch_height_slot
            } else {
                true
            };
            // R3785：双向收敛——compute_final 的 float-unaware IFC 先行设高（无 exclusion
            // 平坦行位），exclusion-aware px-cap extent 可大于**或小于**它（auto-015：
            // unaware 5 行 160 vs aware 4 行 128）；auto 高 float 容器直接置值。
            // R5215：混排容器跳过——text_height 只含 inline 行流（block 子不计），
            // 双向收敛会把容器压到 inline 部分（002l-ref 206→106）。
            if !r5215_mixed_container && should_expand && (content_height - box_node.content_height).abs() > 0.5 {
                box_node.height += content_height - box_node.content_height;
                box_node.content_height = content_height;
            }
        }
    }

    // R4222（CSS §9.4.3）：float 排斥重排（本 pass + float walk）把子盒位置从静态
    // 流位重算，子盒 y 中此前烘焙的 position:relative inset
    //（apply_block_relative_percent_insets 在 float walk 之前应用）被丢弃——
    // min-height-106：body 后继 relative 块（top:-200px）推压后未回加 inset，
    // 视觉上不再覆盖前置 float。此处对含 float 容器的直接子盒**回加** Px 相对
    // inset（镜像 apply_block_relative_percent_insets 的 Px 语义；Em/% 域仍归该
    // pass 谱系）。仅相对盒回加一次，非相对盒零变化。
    //
    // R5369：回加范围从「直接子含 float」扩到「float 祖先容器内的 **clear** 子」——
    // float walk 对 clear 子的四个臂**无条件重写** child.y（烘焙 inset 必丢），但旧范围
    // 只认直接 float 子，深层 float 的祖先容器（zero-width-floats：body→container→float，
    // body 后继 relative 块 g2 clear:both top:-100px）不回加 → g2 停在 clearance 静态位
    //（painted 250 应 150）。非 clear 子是否被 walk 重写随臂而异（首版扩围回归案
    // clear-on-parent-with-margins-no-clearance：外层 relative 块 y 未被重写、taffy inset
    // 仍在，回加 = 双计 top:-51px → 绿块虚高 51px），故维持旧路径不扩。容器门用子树含
    // float（与 walk 的 active context 同口径；无 float 容器不进 walk、inset 保持烘焙）。
    // kill-switch `ZW_R4222_FLOAT_ANCESTOR_SCOPE=0` 回退旧范围（default-on）。
    let ancestor_of_float = *R4222_FLOAT_ANCESTOR_SCOPE && subtree_has_float(box_node);
    if has_floats || ancestor_of_float {
        for child in box_node.children.iter_mut() {
            let clear_child = !matches!(
                child.clear,
                ClearValue::None | ClearValue::InlineStart | ClearValue::InlineEnd
            );
            if (has_floats || (ancestor_of_float && clear_child))
                && child.is_relative
                && !child.is_absolute
                && !child.is_fixed
            {
                let (dx, dy) = resolve_relative_px_inset(child, styles);
                if dx != 0.0 || dy != 0.0 {
                    child.x += dx;
                    child.y += dy;
                }
            }
        }
    }

    // 递归处理子容器
    // R5446：认领传递——本容器已认领的顶层子（嵌套 float 归容器机制）与继承认领子树
    // 中的 inline wrapper 跳过 float 体；块级/原子/BFC 子不受继承认领影响（其子树
    // float 归自身容器）。
    // R5470：float 子树重测后的兄弟重锚——含 float+inline 内容的块在 taffy 层是
    // collapse-through（行内内容对 taffy 块堆叠不可见，taffy-raw 实证 h=0 且折链吃掉
    // 兄弟 margin），真实高度步 6 才物化；重测后首个后继流内兄弟须落到生长块
    // margin-box 堆叠位 = child.y + child.height + collapse(child.mb, sib.mt)，其后
    // 兄弟随正差整体平移（保留 taffy 兄弟间距与 clearance/BFC 避让的合法超额——
    // 只正差下推，不回拉）。float 子自身脱流不重锚（流兄弟不避它定位）；abs/fixed
    // 不动；float 兄弟仅在生长块旧底边之下随动。容器高按尾流内兄弟 margin-box
    // 堆叠底重算（只升不降）。纵排块轴为 x，不处理（FIXME: vertical 域待探）；
    // multicol 子树不处理（floats-clear-multicol-001：列断流内兄弟沿列断切分，
    // 单列堆叠假设把 br clear 后的 .clear 推出列到 303/第一列，multicol 亦被撑高）。
    // kill-switch `ZW_FLOAT_REMEASURE_SIB_SHIFT=0` 回退。
    let mut stacking_push: f32 = 0.0;
    let subtree_in_multicol = in_multicol || box_node.is_multicol;
    for idx in 0..box_node.children.len() {
        let child_claimed = nested_claimed.contains(&idx)
            || (claimed_nested_floats && nested_float_wrapper_descendable(&box_node.children[idx], styles));
        let child_height_before = box_node.children[idx].height;
        remeasure_text_with_float_exclusions_inner(
            &mut box_node.children[idx],
            doc,
            styles,
            img_intrinsic_sizes,
            inline_fonts,
            child_claimed,
            subtree_in_multicol,
        );
        if !*FLOAT_REMEASURE_SIB_SHIFT || subtree_in_multicol || box_node.writing_mode.is_vertical_block_flow() {
            continue;
        }
        let child = &box_node.children[idx];
        // 仅流内块级且本步高度物化（|Δh| > 0.5）的块参与重锚——高度未变时 taffy
        // 折叠（float-only 容器 §8.3.1 塌穿）本就合规；高度物化 = 真实行内容落位，
        // taffy 折链基失效。无 float 块高度不变，天然不触发。
        if !matches!(child.float, FloatValue::None)
            || child.is_absolute
            || child.is_fixed
            || !child.is_block_level
            || (child.height - child_height_before).abs() <= 0.5
        {
            continue;
        }
        let Some(first_sib) = box_node.children[idx + 1..]
            .iter()
            .position(|s| !s.is_absolute && !s.is_fixed && matches!(s.float, FloatValue::None))
        else {
            continue;
        };
        let sib_idx = idx + 1 + first_sib;
        let gap = crate::margin_collapse::collapse_two_margins(
            box_node.children[idx].margin_bottom,
            box_node.children[sib_idx].margin_top,
        );
        let target_y = box_node.children[idx].y + box_node.children[idx].height + gap;
        let push = target_y - box_node.children[sib_idx].y;
        if push <= 0.5 {
            continue;
        }
        let grown_floor = box_node.children[idx].y + child_height_before;
        for sib in box_node.children[idx + 1..].iter_mut() {
            if sib.is_absolute || sib.is_fixed {
                continue;
            }
            if !matches!(sib.float, FloatValue::None) {
                if sib.y >= grown_floor - 0.5 {
                    sib.y += push;
                }
                continue;
            }
            sib.y += push;
        }
        stacking_push += push;
    }
    if stacking_push > 0.5 && *FLOAT_REMEASURE_SIB_SHIFT {
        // 尾流内兄弟 margin-box 堆叠底重算容器高（taffy 折链基不再可信，只升不降）
        if let Some(last) = box_node
            .children
            .iter()
            .rev()
            .find(|s| !s.is_absolute && !s.is_fixed && matches!(s.float, FloatValue::None))
        {
            let stacked_bottom = last.y + last.height + last.margin_bottom;
            if stacked_bottom > box_node.content_height + 0.5 {
                box_node.height += stacked_bottom - box_node.content_height;
                box_node.content_height = stacked_bottom;
            }
        }
    }
}

/// R4222：解析 position:relative 的 Px 相对 inset（镜像 engine/postprocess
/// `resolve_relative_inset`：水平取 left、无 left 取 right（负值），垂直取 top、
/// 无 top 取 bottom（负值）；Em/Rem/Percent 归 percent-insets pass 谱系）。
fn resolve_relative_px_inset(box_node: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> (f32, f32) {
    use zero_css_parser::values::LengthValue;
    let Some(node_id) = box_node.node_id else {
        return (0.0, 0.0);
    };
    let Some(style) = styles.get(&node_id) else {
        return (0.0, 0.0);
    };
    let dx = match &style.left {
        LengthValue::Px(v) => *v as f32,
        _ => match &style.right {
            LengthValue::Px(v) => -(*v as f32),
            _ => 0.0,
        },
    };
    let dy = match &style.top {
        LengthValue::Px(v) => *v as f32,
        _ => match &style.bottom {
            LengthValue::Px(v) => -(*v as f32),
            _ => 0.0,
        },
    };
    (dx, dy)
}

/// 为包含行内级子元素但无 float 的容器重新测量内容高度。
///
/// 当一个 block 容器只包含 inline 或 inline-block 子元素时（无文本节点），
/// taffy 将这些元素当作 block 排列，无法正确计算行盒高度。
/// 此函数检测这类容器，运行 IFC 获取正确的内容高度。
///
/// 典型场景：`<div><span style="line-height:5"></span></div>`
/// 空 span 的 line-height 应贡献到行盒高度，但 taffy 无法处理此情况。
/// R4380（CSS2 §10.8.1 inline-block 基线）：对本容器的 inline-block 子逐盒探针
/// 「最后行盒基线」（相对其 border-box 顶），写入子盒 `inline_block_baseline`
/// 供父 IFC `baseline_overrides` 与 `adjust_inline_block_positions` 定位 IFC 消费。
///
/// collect 期 inline-block 的 `InlineBlockBox.baseline` 旧回退 = 盒高（底边）——本 pass
/// 递归到子盒**晚于**父 IFC 收集，子盒自身行盒基线不可达（adjust_inline_block_positions
/// 同款时序缺口，flex/grid 已有 taffy_baseline 通道、inline-block 无）。探针按子盒自身
/// 内容宽跑一次 measure IFC（与 6.5 自身 pass 同配置），取最后行 `y + baseline_y`
/// 加 border/padding 顶偏移。spec 口径：
/// - 有 in-flow 行盒 → 基线 = 最后行盒基线（本探针）；
/// - overflow 非 visible / 无行盒 → 基线 = 底 margin edge（字段保持 None，走 collect
///   既有 fallback，语义不变）。
///
/// 垂直书写模式跳过（行盒 y 是列轴坐标，基线语义不同，同 R4379 守卫）。
fn probe_inline_block_baselines(
    box_node: &mut LayoutBox,
    ib_sizes: &HashMap<NodeId, (f32, f32)>,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
    inline_fonts: InlineFontContext<'_>,
) -> HashMap<NodeId, f32> {
    let mut overrides: HashMap<NodeId, f32> = HashMap::new();
    if ib_sizes.is_empty() || !matches!(box_node.writing_mode, WritingModeValue::HorizontalTb) {
        return overrides;
    }
    // R5292 kill-switch：inline-table 基线探针（CSS2 §17.5.1 表基线 = 第一行基线）。
    static INLINE_TABLE_BASELINE: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_INLINE_TABLE_BASELINE").as_deref() != Ok("0"));
    for child in box_node.children.iter_mut() {
        let Some(child_id) = child.node_id else {
            continue;
        };
        let Some(style) = styles.get(&child_id) else {
            continue;
        };
        if !matches!(style.display, DisplayValue::InlineBlock | DisplayValue::InlineTable) {
            continue;
        }
        // CSS Containment 1 §3：layout/paint containment 元素**无基线**——
        // vertical-align 语境按底 margin edge 对齐（contain-layout-baseline-001）。
        if style.contain.has_layout() || style.contain.has_paint() {
            continue;
        }
        if matches!(style.display, DisplayValue::InlineTable) {
            if !*INLINE_TABLE_BASELINE {
                continue;
            }
            // R5292（CSS2 §17.5.1 表基线）：inline-table 基线 = 第一行的基线。collect_items
            // 旧回退 = 底边（`_ => h`）——table-vertical-align-baseline-009：两行 X 的
            // inline-table 基线取底边 100（应 40 = 首行 cell 基线），行盒 150 应 100，
            // absolute bottom:0 锚随父高偏 50px。探针 = 首行内容 IFC **第一行**基线加
            // frame 顶偏移。首行无 row / 无行盒 → 不探针，维持底边回退。
            // FIXME: css-tables-3「表无首行时基线 = 盒顶」未建模（底边回退偏大），案驱动另切片。
            let Some(row) = find_first_table_row(child, styles) else {
                continue;
            };
            // 探针盒：首行内第一个 cell 盒优先（合成 cell 借宿主行 node_id 形态）；
            // 真表管线 cell 不盒化（row 盒直接子为文本盒）时以 row 盒自身探针——其
            // inline 后代 = 行内容，单 cell 行与首 cell 基线等价；多 cell 行取行 IFC
            // 首行基线近似行基线 max 语义。
            let probe_box = find_first_table_cell(row, styles).unwrap_or(row);
            if let Some(baseline) =
                probe_atomic_box_baseline(probe_box, doc, styles, img_intrinsic_sizes, inline_fonts, true)
                && baseline.is_finite()
                && baseline > 0.0
            {
                child.inline_block_baseline = Some(baseline);
                // override 键 = collect 期查表键（inline-table **DOM 元素 id**）。LayoutBox
                // 子盒的 node_id 可能是表管线匿名包装盒（R5168 anontbl 借/新建 id，实证
                // 21v1 DOM vs 24v1 包装），错键则 override 永久 miss。
                if let Some(dom_key) = box_node.node_id.and_then(|pid| {
                    doc.child_nodes(pid).into_iter().find(|&c| {
                        styles
                            .get(&c)
                            .is_some_and(|s| matches!(s.display, DisplayValue::InlineTable))
                    })
                }) {
                    overrides.insert(dom_key, baseline);
                }
            }
            continue;
        }
        // overflow 裁剪盒基线 = 底 margin edge（collect fallback 同语义），不探针。
        if !matches!(
            style.overflow_x,
            zero_style_system::property::types::OverflowValue::Visible
        ) || !matches!(
            style.overflow_y,
            zero_style_system::property::types::OverflowValue::Visible
        ) {
            continue;
        }
        // 无行内内容的 inline-block 无行盒 → 底边基线（None = 旧行为）。
        if !has_inline_content(doc, styles, child_id) {
            continue;
        }
        // 探针 IFC：与子盒自身 6.5 pass 同配置（内容宽 / white-space / 字体上下文），
        // 行断与行盒几何一致，基线方可互换。
        if let Some(baseline) = probe_atomic_box_baseline(child, doc, styles, img_intrinsic_sizes, inline_fonts, false)
            && baseline.is_finite()
            && baseline > 0.0
        {
            child.inline_block_baseline = Some(baseline);
            overrides.insert(child_id, baseline);
        }
    }
    overrides
}

/// R5292：原子级子盒内容 IFC 基线探针（R4380 inline-block 探针的盒参数化抽取）。
/// 与探针盒自身 6.5 pass 同配置（内容宽 / white-space / 字体上下文），行断与行盒
/// 几何一致，基线方可互换。`first_line` 选择行盒：inline-block 取**最后**行盒基线
/// （CSS2 §10.8.1）；inline-table 取**第一**行盒基线（CSS2 §17.5.1 表基线 =
/// 第一行基线）。返回值相对探针盒 border-box 顶。
fn probe_atomic_box_baseline(
    box_node: &LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
    inline_fonts: InlineFontContext<'_>,
    first_line: bool,
) -> Option<f32> {
    let box_id = box_node.node_id?;
    let style = styles.get(&box_id);
    let nested_ib_sizes: HashMap<NodeId, (f32, f32)> = box_node
        .children
        .iter()
        .filter(|c| {
            c.node_id.is_some_and(|id| {
                styles
                    .get(&id)
                    .is_some_and(|s| matches!(s.display, DisplayValue::InlineBlock))
            })
        })
        .filter_map(|c| {
            let node_id = c.node_id?;
            Some((node_id, (c.width, c.height)))
        })
        .collect();
    let content_width = box_node.content_width;
    let pad_border_top = box_node.padding_top + box_node.border_top;
    let run_in_prepended = box_node.run_in_prepended;
    let mut ctx = InlineFormattingContext::new(content_width)
        .with_no_wrap(resolve_no_wrap_for_ifc_measure(style))
        .with_preserve_whitespace(resolve_preserve_for_ifc_measure(style))
        .with_break_at_newline(resolve_break_at_newline_for_ifc_measure(style))
        .with_break_word(
            matches!(
                style.map(|s| &s.overflow_wrap),
                Some(
                    zero_style_system::property::types::OverflowWrapValue::BreakWord
                        | zero_style_system::property::types::OverflowWrapValue::Anywhere
                )
            ) || matches!(
                style.map(|s| &s.word_break),
                Some(zero_style_system::WordBreakValue::BreakWord)
            ),
        )
        .with_inline_block_sizes(nested_ib_sizes)
        .with_img_intrinsic_sizes(img_intrinsic_sizes.clone());
    ctx = configure_inline_fonts(ctx, inline_fonts, false);
    if let Some(run_in_id) = run_in_prepended {
        ctx.set_run_in_prepended(run_in_id);
    }
    ctx.layout(doc, box_id, styles);
    let line = if first_line {
        ctx.lines.first()
    } else {
        ctx.lines.last()
    }?;
    Some(pad_border_top + line.y + line.baseline_y)
}

/// R5292：inline-table 盒内首行查找（CSS2 §17.5.1 表基线 = 第一行基线）。
/// DFS 跳过 col/colgroup（非盒级），命中第一个 table-row 即返回；行组递归下钻。
fn find_first_table_row<'a>(table: &'a LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> Option<&'a LayoutBox> {
    for sub in &table.children {
        let display = sub.node_id.and_then(|id| styles.get(&id)).map(|s| &s.display);
        if matches!(
            display,
            Some(DisplayValue::TableColumn) | Some(DisplayValue::TableColumnGroup)
        ) {
            continue;
        }
        if matches!(display, Some(DisplayValue::TableRow)) {
            return Some(sub);
        }
        if let Some(row) = find_first_table_row(sub, styles) {
            return Some(row);
        }
    }
    None
}

/// R5292：行内首 cell 查找（探针盒优先级：cell 盒 > row 盒自身）。
/// 命中第一个 table-cell 或合成 cell（`is_anon_table_cell`，R5168 借宿主行
/// node_id）即返回；行组/行递归下钻。
fn find_first_table_cell<'a>(table: &'a LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> Option<&'a LayoutBox> {
    for sub in &table.children {
        let display = sub.node_id.and_then(|id| styles.get(&id)).map(|s| &s.display);
        if matches!(
            display,
            Some(DisplayValue::TableColumn) | Some(DisplayValue::TableColumnGroup)
        ) {
            continue;
        }
        if matches!(display, Some(DisplayValue::TableCell)) || sub.is_anon_table_cell {
            return Some(sub);
        }
        if let Some(cell) = find_first_table_cell(sub, styles) {
            return Some(cell);
        }
    }
    None
}

/// R5215：子树是否含非空白直接/后代文本（R5011 直接文本口径的子树版，trim 非空）。
fn r5215_atomic_subtree_has_text(doc: &Document, root: NodeId) -> bool {
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        for child in doc.child_nodes(id) {
            match doc.get(child).map(|n| &n.kind) {
                Some(NodeKind::Text(t)) if !t.content.trim().is_empty() => return true,
                Some(NodeKind::Element(_)) => stack.push(child),
                _ => {}
            }
        }
    }
    false
}

/// R5218（CSS2 §9.2.1 行内级原子盒）：child 盒是否为 inline-flex/inline-grid 直判。
/// engine.rs 的 `LayoutBox.is_block_level` 把 InlineFlex/InlineGrid 列为块级（taffy
/// Flex/Grid 映射视角），但行内落排与容器高度合成语义上它们与 inline-block 同族
///（行内级原子盒）——remeasure 的 inline-only 门须按本判定豁免，否则含这些子的块
/// 容器不进 IFC 重测/高度收缩，高度保留 taffy 块堆叠累加值（with-margin 族 ref 页
/// group 296px = 7×42 逐盒累加根因）。判据与 postprocess
/// `adjust_inline_block_positions` 的 ib_indices 收集同源。
/// 收窄不含 InlineTable：inline-table 有表格管线专道（`is_table_without_internals`
/// 及 table sizing pass），并入 IFC 收缩与表格 sizing 打架（margin-applies-to-014
/// 1.54% 回归实证），维持现状。
fn is_atomic_inline_family_box(c: &LayoutBox, styles: &HashMap<NodeId, ComputedStyle>) -> bool {
    c.node_id.is_some_and(|id| {
        styles
            .get(&id)
            .is_some_and(|s| matches!(s.display, DisplayValue::InlineFlex | DisplayValue::InlineGrid))
    })
}

/// R5292：deep-path 域行内子盒自绘度量镜像。容器的 IFC run 度量只存宿主盒
///（store_font_sizes_from_ifc 写 box_node.text_node_*），而
/// has_direct_paintable_text=false 域（R4043 三类深路径：inline 子树含块级后代/
/// 嵌 br/异字体后代）容器 paint_text 整跳，文本由各行内子盒 Path B 自绘——
/// 子盒 store 为空 → 字号落 16px 默认（table-vertical-align-baseline-009：
/// X span font:50px 绘成 16px 兜底字形实证）。本镜像把该子盒 owner 名下的
/// run 度量（字号/Ahem/字距/ws/垂直度量/家族）写进子盒同款 maps（双键同
/// store 惯例：文本节点 id + owner 元素 id），子盒 Path B 即有真实度量。
/// 非 deep-path 域子盒被 painted_inline_nodes 去重抑制，镜像无消费方，
/// 纯冗余存储零行为面。kill-switch `ZW_MIRROR_RUN_FONTS=0`。
/// FIXME: 仅镜像直接子盒；更深 inline 后代（span>span 自绘域）未覆盖。
fn mirror_run_fonts_to_inline_child_boxes(
    inline_ctx: &InlineFormattingContext,
    box_node: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    static MIRROR: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_MIRROR_RUN_FONTS").as_deref() != Ok("0"));
    if !*MIRROR {
        return;
    }
    for child in box_node.children.iter_mut() {
        let Some(owner) = child.node_id else { continue };
        // owner 名下文本节点集：元素归因 run（node_id=元素）需补文本节点键
        //（build_text_parent_override_map 只收文本节点键，纯元素键会被过滤）。
        let text_children: Vec<NodeId> = doc
            .child_nodes(owner)
            .iter()
            .copied()
            .filter(|&c| matches!(doc.get(c).map(|n| &n.kind), Some(zero_dom::NodeKind::Text(_))))
            .collect();
        for frag in inline_ctx.all_fragments() {
            let owned = frag.node_id == owner || doc.parent_node(frag.node_id) == Some(owner);
            if !owned {
                continue;
            }
            // 仅纯 inline 文本 run：原子盒（inline-block/table 等）与块级子在父 IFC 中
            // 同样以元素归因 run 出现，其 font_size 是盒级量而非文本字号——写进该盒
            // text store 会毒化其自身 Path B 字体解析（vars-font-shorthand-001 的
            // 150px Ahem X 整体消失实证）。文本节点键与 display:inline 载体放行。
            let is_text_run = matches!(
                doc.get(frag.node_id).map(|n| &n.kind),
                Some(zero_dom::NodeKind::Text(_))
            ) || styles
                .get(&frag.node_id)
                .is_some_and(|s| matches!(s.display, DisplayValue::Inline));
            if !is_text_run {
                continue;
            }
            let family = styles.get(&owner).map(|s| s.font_family.clone()).unwrap_or_default();
            let mut keys = vec![frag.node_id, owner];
            keys.extend_from_slice(&text_children);
            for key in keys {
                child.text_node_font_sizes.insert(key, frag.font_size);
                child.text_node_is_ahem.insert(key, frag.is_ahem);
                child.text_node_font_families.insert(key, family.clone());
                child.text_node_letter_spacing.insert(key, frag.letter_spacing);
                if frag.glyph_ascent != 0.0 || frag.glyph_descent != 0.0 {
                    child
                        .text_node_glyph_verticals
                        .insert(key, (frag.glyph_ascent, frag.glyph_descent));
                }
                if let Some(ws) = frag.ws_override {
                    child.text_node_ws_overrides.insert(key, ws);
                }
            }
        }
    }
}

/// R5292（CSS2 §10.3.8/§10.6.4）：容器高在 remeasure 回写后，absolute 直接子跟随
/// CB 高变化。taffy 首趟按旧高解析 abs 盒位（table-vertical-align-baseline-009：
/// div 150→100 后 abs span 仍按 150 解 y=108，应 58），本 pass 修正高后无第二趟
/// taffy；11.7a walk 又显式跳过「本盒即 CB 的直接子」域（abspos.rs R4408 注——
/// 首轮无差别重解析 −20 回归），此处只做**增量跟随**：锚缘（CB 底缘）位移恰
/// = Δheight，长度 bottom 平移 Δ、% bottom 随基缩放，不重算 CB 基（规避 origin
/// 重合回归面）。top+bottom 双 definite + auto 高 = §10.6.4 stretch 臂：高随 CB
/// 高伸缩、y 锚 top 不动。kill-switch `ZW_REMEASURE_ABS_FOLLOW=0`。
/// FIXME: 经 static 中间层的更深 abs 后代（11.7a cb 传递域）未跟随。
fn shift_abs_children_on_cb_height_change(
    box_node: &mut LayoutBox,
    height_diff: f32,
    styles: &HashMap<NodeId, ComputedStyle>,
) {
    static ABS_FOLLOW: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_REMEASURE_ABS_FOLLOW").as_deref() != Ok("0"));
    if height_diff.abs() < 0.01 || !*ABS_FOLLOW || !box_node.is_abspos_cb {
        return;
    }
    // 锚定 inset = definite 长度/calc/%（Auto/关键字 inset 不锚定，同 §10.3.8 auto 臂）。
    let inset_definite = |v: &LengthValue| {
        !matches!(
            v,
            LengthValue::Auto
                | LengthValue::MinContent
                | LengthValue::MaxContent
                | LengthValue::Stretch
                | LengthValue::FitContent(_)
        )
    };
    for child in box_node.children.iter_mut().filter(|c| c.is_absolute) {
        let Some(style) = child.node_id.and_then(|nid| styles.get(&nid)) else {
            continue;
        };
        if matches!(style.height, LengthValue::Auto) && inset_definite(&style.top) && inset_definite(&style.bottom) {
            child.height = (child.height + height_diff).max(0.0);
            child.content_height =
                (child.height - child.border_top - child.border_bottom - child.padding_top - child.padding_bottom)
                    .max(0.0);
            continue;
        }
        if !inset_definite(&style.top) && inset_definite(&style.bottom) {
            match &style.bottom {
                LengthValue::Percentage(p) => child.y += (1.0 - *p as f32 / 100.0) * height_diff,
                _ => child.y += height_diff,
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn remeasure_inline_only_containers(
    box_node: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
    positioned_inline_blocks: &mut NodeIdSet,
    inline_fonts: InlineFontContext<'_>,
    parent_wm: &WritingModeValue,
    inside_float_subtree: bool,
) {
    // R4428 flip：default-on（A/B 净 +5 零新翻红）；`=0` kill-switch 回退。
    let viv_remeasure = crate::env_cache::default_on("ZW_VIV_SIZING");
    let own_wm = box_node.writing_mode.clone();
    let mut position_reuse: Option<(NodeId, InlineFormattingContext)> = None;
    // flex/grid 容器不走 IFC 重算——它们的子元素是 flex/grid item，
    // 尺寸由 taffy 决定，不应被 IFC 片段覆盖。
    // table 容器仅在有 table-internal 子元素时跳过（如 tbody/tr/td）；
    // 无 table-internal 子元素的 table 容器行为等价于 block，需要 IFC 重算。
    if box_node.is_layout_container {
        let is_table_without_internals = box_node.node_id.is_some_and(|id| {
            styles
                .get(&id)
                .is_some_and(|s| matches!(s.display, DisplayValue::Table | DisplayValue::InlineTable))
        }) && !box_node.children.iter().any(|c| {
            c.node_id.is_some_and(|cid| {
                styles.get(&cid).is_some_and(|s| {
                    matches!(
                        s.display,
                        DisplayValue::TableRowGroup
                            | DisplayValue::TableHeaderGroup
                            | DisplayValue::TableFooterGroup
                            | DisplayValue::TableRow
                            | DisplayValue::TableCell
                            | DisplayValue::TableColumn
                            | DisplayValue::TableColumnGroup
                            | DisplayValue::TableCaption
                    )
                })
            })
        });
        if !is_table_without_internals {
            // 仍然递归处理子容器
            for child in &mut box_node.children {
                let child_in_float = inside_float_subtree || !matches!(child.float, FloatValue::None);
                remeasure_inline_only_containers(
                    child,
                    doc,
                    styles,
                    img_intrinsic_sizes,
                    positioned_inline_blocks,
                    inline_fonts,
                    &own_wm,
                    child_in_float,
                );
            }
            return;
        }
    }

    // R-k208（csswg #11006，css-sizing-4 §7 stretch-fit sizing）：flex/grid item 的
    // min-height:stretch 在主轴 indefinite 形解析 0 且不触发 automatic minimum sizing
    // ——preferred 主尺寸零形（声明 height 0，或 height auto＋声明 basis 0）的 used
    // 主轴尺寸归 **flex 算法**（css-flexbox-1 §9），§10.6.3 型 IFC 内容重测不得覆写。
    // 实证：walker R-k208 钳 item 至 6/0 后，本 pass 的 inline-only 重测把 content_height
    // 写回行盒高（indefinite-4 6/0→24/18 复原）。其余 flex item 形（row 交叉轴 IFC
    // 欠计修复域）不入此门、照旧重测；definite CB 域归 converter R4237 percent 地板
    //（walker 门 cb_height.is_none() 同域）。
    if box_node.is_flex_grid_item
        && box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
            matches!(s.min_height, zero_css_parser::values::LengthValue::Stretch)
                && (matches!(s.height, zero_css_parser::values::LengthValue::Px(v) if v == 0.0)
                    || (matches!(s.height, zero_css_parser::values::LengthValue::Auto)
                        && matches!(
                            &s.flex_basis,
                            zero_style_system::property::types::FlexBasisValue::Length(
                                zero_css_parser::values::LengthValue::Px(v)
                            ) if *v == 0.0
                        )))
        })
    {
        // 跳过本盒 IFC 重测，仍递归子容器（本形 item 无元素子，防御性保持遍历完备）。
        for child in &mut box_node.children {
            let child_in_float = inside_float_subtree || !matches!(child.float, FloatValue::None);
            remeasure_inline_only_containers(
                child,
                doc,
                styles,
                img_intrinsic_sizes,
                positioned_inline_blocks,
                inline_fonts,
                &own_wm,
                child_in_float,
            );
        }
        return;
    }

    // 检查此容器是否有 inline-level 子元素（is_block_level == false）
    // 且不包含 float 子元素（float 容器由 remeasure_text_with_float_exclusions 处理）
    // R5446：嵌套 float（inline wrapper 子树）同域并入——否则本重测按纯 inline 容器
    // 覆写容器级刚写入的 float 高/绕排几何（与直接 float 容器同一豁免语义；vertical
    // 容器不入，与步 6 收集门同口径）。
    let has_floats = box_node.children.iter().any(|c| !matches!(c.float, FloatValue::None))
        || (nested_inline_float_enabled()
            && !box_node.writing_mode.is_vertical_block_flow()
            && has_nested_inline_float(box_node, styles));
    // R5218：inline-flex/inline-grid 子（is_block_level=true）计入 inline 级——纯原子
    // 族行容器也须进 IFC 重测合成行盒高。
    // R5395：inline-table 子同域计入（CSS2 §9.2.2/§9.7 行内级，R5096 判例同源；
    // engine.rs 构盒表使其 is_block_level=true）。此前纯 inline-table 行容器
    //（margin-collapse-134 ref：div > inline-table×2）不入本重测，容器保持 taffy
    // 块堆叠高（70→124 = 多计一个盒高的块流槽），后继 table 整体下坠一行。与
    // R5242 ib_sizes 臂同开关：`ZW_INLINE_TABLE_IB_SIZING=0` 回退整链（入口不进、
    // IFC 不收表尺寸、收缩臂豁免同撤，逐字节旧行为）。
    static R5395_INLINE_TABLE_ENTRY: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_INLINE_TABLE_IB_SIZING").as_deref() != Ok("0"));
    // R105：仅含直接 DOM 文本（无 inline 元素子，文本不生成独立 LayoutBox 子）且 taffy 未测量
    //（content_height≈0）的块也需要 remeasure——否则其 font_size 不会被 store_font_sizes_from_ifc
    // 存储，paint IFC 默认 16，导致大字号（100px）reftest（如 inline-formatting-context-008）渲染成 16px。
    // content_height≈0 守卫避免覆盖 taffy 已正确测量的块（font-feature/multicol-fill-auto/abspos 回归源）。
    // （R4 前移至此：shadow 匿名叶 gate 的 has_inline_children 兜底臂同源消费，见下。）
    let has_dom_text = box_node.node_id.is_some_and(|id| {
        doc.child_nodes(id)
            .iter()
            .any(|c| doc.get(*c).is_some_and(|n| matches!(n.kind, NodeKind::Text(_))))
    });
    // R4 兜底臂（上方 has_inline_children 第二析取支）用**非空白** DOM 文本口径——
    // shadow host 元素子移入 shadow 树后残留的标签间空白文本节点（004 host1:
    // slot1 移走 + A.remove 后仅余 "\n  "）不算可测内容：IFC 对纯空白测得 total 0，
    // 兜底照旧放行重测 → 收缩臂照旧清 0。contents 文本提升（R3848）页面为实文本，
    // 非空白口径足以保住其重测（display-contents-text-inherit 等字节不变）。
    let has_dom_non_ws_text = box_node.node_id.is_some_and(|id| {
        doc.child_nodes(id).iter().any(|c| {
            doc.get(*c).is_some_and(|n| match &n.kind {
                NodeKind::Text(t) => !t.content.trim().is_empty(),
                _ => false,
            })
        })
    });
    // R4（45 号 M3 第二臂）：shadow host 盒内 inline 级「子」仅为 R4 匿名文本叶
    //（Display::Block，is_block_level 旗标沿 flex/grid 匿名项约定为 false）时，本 IFC
    // 重测不得介入——容器几何已由 taffy 按匿名叶块流正确解出（M3 R4 taffy 树层已验证），
    // 而 collect_inline_items 按容器 **DOM 子**收集（flat tree 之外无内容：slot 回退
    // 文本在 shadow 树内），测得 total 0 → 「允许减小高度」臂把 host 高清 0、后继兄弟
    // 整体上移一行（slot-fallback-content-004 基线：host h 18→0，p2 行带 89→71）。
    // flex/grid 匿名项同旗标不入此域（容器 is_layout_container 入口早退）；contents 文本
    // 提升（R3848）与混排 shadow host 页面容器有 DOM 直挂文本 → has_dom_text 兜底臂
    // 照旧重测（display-contents-text-inherit 两行文本等字节不变）。
    let has_dom_anon_text_leaves = box_node
        .children
        .iter()
        .any(|c| c.is_anonymous_text_item && !c.is_absolute && !c.is_fixed);
    let has_inline_children = box_node.children.iter().any(|c| {
        (!c.is_anonymous_text_item
            && (!c.is_block_level
                || is_atomic_inline_family_box(c, styles)
                || (*R5395_INLINE_TABLE_ENTRY
                    && c.node_id.is_some_and(|id| {
                        styles
                            .get(&id)
                            .is_some_and(|s| matches!(s.display, DisplayValue::InlineTable))
                    }))))
            && !c.is_absolute
            && !c.is_fixed
    }) || (has_dom_anon_text_leaves && has_dom_non_ws_text);
    // R4108（CSS2 §9.2.1.1 块容器的匿名块序列 + §10.3.2 replaced inline）：容器**同时**有
    // 块级 in-flow 子与 inline 级子、且其 inline 级子**全部为 replaced 类标签**（svg/canvas/
    // img 等——converter 映射 taffy Block 按匿名块序列堆叠，几何已正确）时跳过本 remeasure：
    // IFC 重测以容器内容原点为行盒起点（无视块级子已占据的流高度），重跑后
    // sync_inline_child_boxes_from_ifc 把 inline 子 y 从 taffy 正确堆叠位（body>p+svg 的
    // y=35）覆写回 0 → inline svg 与块级 p 重叠（view-box 五案 2.92% 像素 y 偏 36px 根因）。
    // **限 replaced 类**：含非 replaced inline 子（span 等 R109 split-inline 域）的混排
    // 容器照常 remeasure——首版无此限定时 block-in-inline-insert 九案 diff 翻倍回归
    //（其 inline 子几何依赖 IFC 同步）。
    // R5011：replaced 类判定从八类**标签**（is_replaced_element_tag）扩为 R4489 口径
    //（is_replaced_element，含 input/select/textarea/button 原子表单控件）——body>p+input
    // 形态的原子 inline-block 与 svg 同属「converter 映射 taffy Block 堆叠、几何已正确」，
    // IFC 原点偏置同步同样有害（transform-input-001 带 17 案：input 栈被定到容器原点
    // +margin，较流位整体上移 25px）。span 等非 replaced 仍走 IFC 同步（限定不变）。
    let in_flow_children: Vec<&LayoutBox> = box_node
        .children
        .iter()
        .filter(|c| !c.is_absolute && !c.is_fixed)
        .collect();
    let has_block_level_child = in_flow_children.iter().any(|c| c.is_block_level);
    // R4108 收窄②：inline replaced 子须为**末个 in-flow 子**——尾随块级子的混排容器
    //（content-visibility-025：div+svg+div）的 svg 几何依赖旧 IFC 同步，保持原路径。
    // R4109：末位判定同样只看**有元素 node_id** 的子——尾随匿名文本盒（trailing whitespace
    // 的 (anon) h=0，node_id=None）不作末位（content-visibility-025 的 div+svg+div 页面里
    // 末 div 直排文本被 IFC 吸为匿名项 → LayoutBox 末位是 svg 之后的 anon，误判 gate 触发）。
    let last_in_flow_is_inline_replaced = in_flow_children
        .iter()
        .rev()
        .find(|c| {
            c.node_id
                .is_some_and(|id| doc.get(id).is_some_and(|n| matches!(n.kind, NodeKind::Element(_))))
        })
        .map(|c| !c.is_block_level)
        .unwrap_or(false);
    // R5215（CSS2 §9.2.1.1）：原子 inline-level 子（inline-block 族）与 replaced 同属
    // 「converter/taffy 按匿名块序列堆叠、几何已正确」——块级子 + 原子 inline 子交替、
    // 无文本的混排容器，本 IFC 的单一连续行流是伪行（floats-wrap-top-below-002l-ref
    // 最小形 [inline-block, div, inline-block]：尾 span 被同步到伪行 y=50，taffy 流位
    // 150；随后 shift_siblings 重叠模型回推 + 父高 +100 → 容器 300）。inline-block 族
    // 并入「全部原子」判定，整跳本 remeasure。收窄：原子子子树含**非空白文本**时保留
    // 旧路径（content-height-002/003：body[p + 3 个含文本 inline-block div] 整跳后原子
    // 盒失 IFC 行装配，蓝矩形断列）——行盒基线来自真实行内容，IFC 装配仍权威。
    // kill-switch 同 `ZW_R5215_ATOMIC_FLOW=0`。
    let r5215_atomic_flow = crate::env_cache::default_on("ZW_R5215_ATOMIC_FLOW");
    let mixed_all_replaced_inline = has_block_level_child
        && last_in_flow_is_inline_replaced
        && in_flow_children.iter().any(|c| !c.is_block_level)
        && in_flow_children
            .iter()
            .filter(|c| !c.is_block_level)
            // 仅约束**有元素 node_id** 的 inline 子——匿名/文本盒（trailing whitespace/script
            // 的 (anon) h=0）不参与「全部 replaced」判定（R4109 探针：body>p+svg+ws-anon 时
            // anon 无元素 id → all() 恒 false → gate 永不触发）。
            .filter(|c| {
                c.node_id
                    .is_some_and(|id| doc.get(id).is_some_and(|n| matches!(n.kind, NodeKind::Element(_))))
            })
            .all(|c| {
                c.node_id.is_some_and(|id| {
                    crate::inline_block_split::is_replaced_element(&id, doc)
                        || (r5215_atomic_flow
                            && styles.get(&id).is_some_and(|s| {
                                matches!(
                                    s.display,
                                    DisplayValue::InlineBlock
                                        | DisplayValue::InlineFlex
                                        | DisplayValue::InlineGrid
                                        | DisplayValue::InlineTable
                                )
                            }))
                })
            })
        && !(r5215_atomic_flow
            && in_flow_children.iter().filter(|c| !c.is_block_level).any(|c| {
                c.node_id.is_some_and(|id| {
                    // 仅**非 replaced** 原子子（inline-block 族）的子树文本计入——replaced
                    // 元素（svg/canvas/img）自绘内容，其子树文本（svg-feimage-004：defs 内
                    // tspan「FAIL」）不参与行装配，计入会把 R4108 应整跳的 body>p+svg 形态
                    // 重新拖回 IFC 同步（svg 被伪行覆写回容器原点，与 p 重叠 0→20314）。
                    !crate::inline_block_split::is_replaced_element(&id, doc)
                        && r5215_atomic_subtree_has_text(doc, id)
                })
            }))
        // R5011 收窄：容器有**非空白直接文本**时保留 IFC 重测——真实行盒存在，原子
        // inline 的 baseline 对齐依赖 IFC 同步（inline-block-alignment/inline-table-
        // alignment 族回退实证）；纯「块级子 + 原子控件交替、无文本」的容器才整跳
        //（此时 IFC 原点偏置行盒是伪行，仅有害）。
        && !box_node.node_id.is_some_and(|id| {
            doc.child_nodes(id).iter().any(|c| {
                doc.get(*c).is_some_and(|n| match &n.kind {
                    NodeKind::Text(t) => !t.content.trim().is_empty(),
                    _ => false,
                })
            })
        })
        // R4108 收窄：inline replaced 子声明百分比尺寸（如 height="100%"）时块化堆叠会把
        // % 高相对块级 CB 解析（replaced-element-008：svg height=100% + aspect-ratio 从
        // 100×100 爆成 782×548），与 atomic inline 的行盒内解析分叉——此类保留旧 IFC 路径。
        && !in_flow_children
            .iter()
            .filter(|c| !c.is_block_level)
            .any(|c| {
                c.node_id
                    .and_then(|id| doc.get(id))
                    .map(|n| match &n.kind {
                        NodeKind::Element(e) => e
                            .get_attribute("width")
                            .map(|v| v.trim().ends_with('%'))
                            .or(Some(false))
                            .unwrap_or(false)
                            || e
                                .get_attribute("height")
                                .map(|v| v.trim().ends_with('%'))
                                .or(Some(false))
                                .unwrap_or(false),
                        _ => false,
                    })
                    .unwrap_or(false)
            });
    // R105 的 has_dom_text 计算已前移至 has_inline_children 处（R4 shadow 匿名叶 gate
    // 兜底臂同源消费），语义不变，此处不再重复绑定。
    // R3992：并入态 run-in 跳过 DOM 文本 remeasure——其内容已由后继块 IFC 渲染，
    // 此处按 DOM 子重测会把单行高回填进 0 高 leaf（run-in-basic-001 target 下移 19px）。
    // 判定与 measure gate / build_subtree 分派同源。
    let is_merged_run_in = crate::env_cache::default_on("ZW_RUN_IN")
        && box_node
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.display, DisplayValue::RunIn))
        && box_node
            .node_id
            .is_some_and(|id| crate::tree::run_in_following_block_sibling(doc, styles, id).is_some());
    // R4034b：size containment（strict/content-visibility:hidden 同语义面）——内容不参与 sizing。
    // 表单控件豁免（同 measure gate：UA widget chrome 尺寸不受 containment 抑制）。
    // R4060：button 不豁免（同 measure gate 修，contain-size-button-002）。
    let style_has_size_containment = box_node
        .node_id
        .and_then(|id| {
            styles.get(&id).map(|s| {
                // R5153：container-type 蕴含 size containment（css-contain-5 §3.1）——
                // 同门豁免 DOM 文本重测（重测按内容长高，contained 容器 definite 高胜）。
                // kill-switch 同源 `ZW_CONTAINER_TYPE_CONTAIN=0`。
                crate::converter::ct_size_containment(s)
                    && !doc.get(id).is_some_and(|n| match &n.kind {
                        NodeKind::Element(e) => {
                            matches!(e.local_name(), "input" | "select" | "textarea")
                        }
                        _ => false,
                    })
            })
        })
        .unwrap_or(false);
    let needs_dom_text_remeasure = !is_merged_run_in
        && has_dom_text
        && box_node.content_height < 1.0
        && box_node.children.iter().all(|c| c.is_absolute || c.is_fixed);

    // R57（M3）：R109 匿名块片段（node_id = split inline，内容由 fragment_registry
    // 决定）不参与本 remeasure——按 span 全量 DOM 内容（div + canvas + 空白）测量
    // 会把纯空白/原子片段高度膨胀（ws 片段 0→721px、canvas 片段 50→442px，
    // canvas-grid reftest 的 2d.gradient.colorInterpolationMethod）。其高度由
    // R109_BACKFILL 专项处理。
    //
    // R3770：**纯文本/inline 叶片段**豁免上述排除——taffy 经 ctx_node（片段首个文本
    // 节点）测匿名块盒高 = 单行 line_height，多行片段内容欠计（R109_BACKFILL ① 只对
    // stored（pure-Ahem）inline_layout 回填；非 Ahem 片段不存储 → 永远单行高，
    // line-clamp-with-abspos-011/013：容器 4 行 128px 的匿名片段被测成 32px）。
    // 按片段 node_ids 跑 fragment-scoped IFC 精确测高（仅增大）。原子 inline 子
    //（img/canvas/inline-block）片段仍排除（无 ib_sizes 会误测）。
    if box_node.fragment_node_ids.is_some()
        && !has_floats
        && !(box_node.is_replaced && (box_node.is_absolute || box_node.is_fixed))
        && box_node.inline_layout.is_none()
        // R4499：spanner 区域平衡片段的高是「平衡列高」，非单列 IFC 堆叠高——
        // 本重测（仅增大）会把平衡高重新撑回单列高（span-all-001 区域 40→160），
        // 交 balance_multicol_spanner_regions 重写，此处跳过。
        && !box_node.is_multicol_region_fragment
        && let Some(dom_id) = box_node.node_id
        && let Some(style) = styles.get(&dom_id)
        && matches!(style.height, LengthValue::Auto)
        // R4562/R4563（css-writing-modes）：垂直盒跳过本重测——IFC 以 content_width
        // 为换行宽的水平构造（无 with_vertical），对垂直盒（换行深度 = content_height
        // 内联轴、块轴 extent = Σ 列宽）是跨域误测：vert-1 too-small.min-width 盒
        // fill 120 被水平 45px 包裹高 130 覆写（134/130 残差实证）。垂直盒物理高 =
        // 内联 extent（fill/包含块语义），taffy 已解，不适用本水平重测。
        && !style.writing_mode.is_vertical_block_flow()
        && box_node.fragment_node_ids.as_ref().is_some_and(|ids| {
            ids.iter().all(|&id| match doc.get(id).map(|n| &n.kind) {
                Some(NodeKind::Text(_)) => true,
                Some(NodeKind::Element(_)) => styles.get(&id).is_some_and(|s| {
                    matches!(s.display, DisplayValue::Inline)
                        && !doc
                            .child_nodes(id)
                            .iter()
                            .any(|&gc| doc.get(gc).is_some_and(|g| matches!(g.kind, NodeKind::Element(_))))
                }),
                _ => false,
            })
        })
    {
        let frag_ids = box_node.fragment_node_ids.clone().unwrap_or_default();
        let mut inline_ctx = InlineFormattingContext::new(box_node.content_width)
            .with_no_wrap(resolve_no_wrap_for_ifc_measure(styles.get(&dom_id)))
            .with_preserve_whitespace(resolve_preserve_for_ifc_measure(styles.get(&dom_id)))
            .with_break_at_newline(resolve_break_at_newline_for_ifc_measure(styles.get(&dom_id)))
            .with_balance(resolve_balance_for_ifc(styles.get(&dom_id)));
        inline_ctx.set_fragment_node_ids(frag_ids);
        inline_ctx = configure_inline_fonts(inline_ctx, inline_fonts, false);
        // R4332：并入 run-in 前缀参与重测（与 measure 路径同源，行形状一致）。
        if let Some(run_in_id) = box_node.run_in_prepended {
            inline_ctx.set_run_in_prepended(run_in_id);
        }
        inline_ctx.layout(doc, dom_id, styles);
        let frag_h = inline_ctx.total_height();
        // R4335：欠计门 +0.5 → +1.0——taffy round_layout 对盒边网格取整后本盒高为整数
        //（text-between-001 匿名片段 taffy final h=18 @流顶 26.624），fragment-scoped IFC
        // 未取整 total（18.624）与整数高的差恒 <1px（纯取整噪声，非 R3770 真欠计——真欠计
        // = 整行盒丢失 ≥1 行）。旧 +0.5 门放进噪声 → 盒高 18.624 覆盖 18，后继块整体
        // +0.624 亚像素错相位（1.08% 恒等族签名，与 backfill_r109_anon_block_heights 同族）。
        if frag_h > box_node.content_height + 1.0 {
            let delta = frag_h - box_node.content_height;
            box_node.content_height = frag_h;
            box_node.height += delta;
        }
    } else if !has_floats
        && !mixed_all_replaced_inline
        && !box_node.is_r109_split
        // R4016（CSS2 §10.3.8 + css-sizing-3 default object size）：**替换元素**
        // 容器不走 inline-only remeasure——其尺寸由固有/attr/CSS/abspos sizing 决定
        //（taffy/R4000 default object size），SVG 子元素（rect/path/use 等）不产行盒
        // 几何 → IFC total_height=0 的「允许减小高度」分支把盒清回 0。R4016 首版 gate
        // 限定 abspos+replaced（absolute-replaced-width/height 簇）；R4054 扩到全部
        // replaced（含 in-flow）：attr 定尺寸的 in-flow svg（width/height 属性、CSS
        // auto）同样被清 0（contain-size-replaced-002 `<svg width=100>` 全空白；
        // svgbox-fill-box/sharing-in-svg 此前「翻红」实为 R4054 presentational hint
        // 揭示真几何后的 transform-box 真缺陷域（R3800 归档），非 remeasure 依赖——
        // hint 落地后基线「通过」本身即双页同塌 0 的假绿）。img/canvas/video 等
        // 无子盒替换元素本就无 inline 子/无 DOM 文本，remeasure 对其 no-op，不受影响。
        && !box_node.is_replaced
        // R3992：并入态 run-in 不走 inline-only remeasure（内容归后继块 IFC，0 高 leaf）。
        && !is_merged_run_in
        // R4034b（CSS Containment 1 §3）：contain:size → 高度按「无内容」sized
        //（converter 已写 CIS-or-0）——本 IFC 重测不得把内容行高回填
        //（contain-animation-001：taffy 0 高触发 needs_dom_text_remeasure → nbsp
        // 行高 116 回填 → 216 高红底露出）。
        && !style_has_size_containment
        && (has_inline_children
            || needs_dom_text_remeasure
            // R4459：float 子树内的 vertical 纯文本盒——taffy 交换帧对 auto 行内尺寸
            //（物理高）只给单行行高（slr-047/vlr-007 float 的文本子 h=20，应 = 最深
            // 列深 140），无 inline LayoutBox 子时旧 gate 不触及。
            || (inside_float_subtree
                && has_dom_text
                && box_node.writing_mode.is_vertical_block_flow()))
        // R4562/R4563：非 float 垂直盒（VerticalRl/Lr——本分支 is_vertical 判定同源）
        // 跳过本重测——本分支 IFC 以 content_width（块轴跨度）为换行深度且把
        // total_height（Σ 列宽 = 块轴 extent）写回 content_height（内联轴），对垂直盒
        // 是双轴跨域误测：vert-1 trio 盒 fill 120 被深度 45 的 9 列包裹高 130 覆写
        // （134/130 残差实证）。垂直盒 inline extent = fill/包含块语义 taffy 已解
        // （R4562 垂直臂），仅 R4459 float 臂（shrink-wrap 语境）保留。
        // R4454b：slr 标记盒（writing_mode_sideways_lr，wm==VerticalLr）同权纳入排除
        // ——本分支对 slr 盒 viv 置真（父 vertical 链）后以行内可用深度换行、Σ 列宽
        // 写回 content_height，同为双轴跨域误测（slr-066 形 p fill 584 被砍 36）。
        // 「slr-009 维持」旧理由系 R4562 时代状态——R4453 extent walk 收敛后 slr 盒
        // extent 回 taffy/vertical_block_flow 链（ICB 链叶 fill）。
        && !(matches!(
            box_node.writing_mode,
            WritingModeValue::VerticalRl | WritingModeValue::VerticalLr
        ) && !inside_float_subtree)
        && let Some(dom_id) = box_node.node_id
        && let Some(style) = styles.get(&dom_id)
        // R4920b（CSS2 §9.4.1/§9.5：float 建立 IFC，inline-level 子按行内流排布）：
        // definite height 的 **float 自身**也须重测——其 inline-level 子（atomic icon +
        // inline span）旧被 Auto gate 排除在本重测外，保持 taffy 块堆叠两行（baidu
        // 「换一换」float height:16px 实证：icon 第 1 行、span y=16 第 2 行，Chrome 单行）。
        // float 内容行内流与容器显式高正交：下方高度回写以 height_auto 钳制，
        // 显式高度不被内容行数覆写（§10.5）。kill-switch `ZW_FLOAT_DEFINITE_H_REMEASURE=0`。
        && (matches!(style.height, LengthValue::Auto)
            || (!matches!(box_node.float, FloatValue::None)
                && crate::env_cache::default_on("ZW_FLOAT_DEFINITE_H_REMEASURE")))
    {
        let container_width = box_node.content_width;
        let is_vertical = matches!(
            box_node.writing_mode,
            WritingModeValue::VerticalRl | WritingModeValue::VerticalLr
        );
        let is_vertical_rtl = matches!(box_node.writing_mode, WritingModeValue::VerticalRl);
        // R4428 viv 臂：vertical-in-vertical 容器的 IFC max_depth = **行内可用深度**
        //（= content_height；R1099 store 路径同语义），旧恒取 content_width（块轴跨度）
        // 致多列误包裹/塌缩。仅 viv（vertical 父）放开——horizontal 父 vertical 容器
        // 维持旧值（corpus 现状通过，A/B 隔离回归面）。float 子树排除（§9.5 float 流
        // 依赖 taffy 原始几何；ortho-floats/clearance 翻红实证）。
        // R5467 缺陷 2″（css-writing-modes-4 §7.1）：float 子树内的**正交**竖排文本盒
        //（父 float 是 htb）同属 shrink-wrap 语境——旧门 viv 要求 vertical 父，本臂落到
        // 约束测深 = content_width（单列行高 20）→ full_height = Σ 列宽写回
        // content_height（双轴跨域误测），步 6.5 收缩臂把 taffy 已正确解的行内 extent
        //（物理高 50.4）砍到 20（R5467 探针管线快照 6.5 前后实证）。该域无约束测深
        // 语义与下方 inside_float_subtree 分支（1e6）自述一致，并入 viv 放行门；
        // 子树含 float 的排除照旧（ortho-floats/clearance 回归面）。
        fn remeasure_subtree_has_float(b: &LayoutBox) -> bool {
            if b.float != FloatValue::None {
                return true;
            }
            b.children.iter().any(remeasure_subtree_has_float)
        }
        let viv = viv_remeasure
            && is_vertical
            && (parent_wm.is_vertical_block_flow() || inside_float_subtree)
            && !remeasure_subtree_has_float(box_node);
        let container_width = if viv {
            // R4459：float 子树 = shrink-wrap 语境（OOF 盒不被父行内尺寸 stretch 填充，
            // content_height 是 taffy 单行行高垃圾）——无约束测深：物理高 = 最深列深，
            // 物理宽由下方 R4428 Σ 列宽臂落定（slr-047/vlr-007：子 20→140 / 宽 60→20）。
            if inside_float_subtree {
                1.0e6
            } else {
                box_node.content_height
            }
        } else {
            container_width
        };
        let text_align = resolve_text_align(styles.get(&dom_id));
        let text_align_last = resolve_text_align_last(styles.get(&dom_id));
        let no_wrap = resolve_no_wrap_for_ifc_measure(styles.get(&dom_id));
        // R3770：remeasure 期同样传 preserve/break_at_newline（镜像 R1935 measure 路径）。
        // 旧实现漏传 → white-space:pre 容器的 `\n` 在此 IFC 被折叠成空格，多行文本被测成
        // 1 行，容器高度塌缩（line-clamp-with-abspos-002 族：[abspos 子 + pre 直接文本]
        // 容器 4 行 128px 被测成 32px）。复用 measure 路径既有 kill-switch
        // `ZW_MEASURE_PRESERVE=0`（R1935 约定）。
        let measure_preserve_on = crate::env_cache::default_on("ZW_MEASURE_PRESERVE");
        let preserve = measure_preserve_on && resolve_preserve_for_ifc_measure(styles.get(&dom_id));
        let break_at_newline = measure_preserve_on && resolve_break_at_newline_for_ifc_measure(styles.get(&dom_id));
        // 收集 inline-block 子元素的 LayoutBox 尺寸，供 IFC 解析百分比宽度。
        // R5242：InlineTable 并入——行内级原子（CSS2 §9.2.2）的行盒贡献与 inline-block
        // 同语义；缺席时主 IFC 对表原子降级零宽 run（collect_items w>0&&h>0 门），行高
        // 不含表高（008：wrapper 收缩臂 IFC 行高 100 恰含 100 表/200 块叠差 100 实证，
        // 表更高形态会过缩）。与 step 10 adjust_inline_block_positions 的 ib_indices
        // 口径（含 InlineTable）对齐。kill-switch `ZW_INLINE_TABLE_IB_SIZING=0`（与下方
        // has_block_children 豁免同开关，OFF 合 ZW_FLOAT_INLINE_SUM=0 = R5242 逐字节回退）。
        static INLINE_TABLE_IB_SIZING: std::sync::LazyLock<bool> =
            std::sync::LazyLock::new(|| std::env::var("ZW_INLINE_TABLE_IB_SIZING").as_deref() != Ok("0"));
        // t-fup-trending-filter-flex：frame-only 塌陷原子的**子臂预愈**（pre-heal）。
        //
        // 病灶链（探针定谳，fixture div>span + live trending details>summary 双面复现）：
        // ① `adjust_no_float_page`/`recompute_bfc_auto_height`（float_positioning.rs）对 auto 高
        //    flow-root 容器按「in-flow LayoutBox 子 max bottom」重算高——is_flow_root 含
        //    InlineBlock（CSS 2.1 §9.4.1 inline-block 建 BFC），纯 inline 内容不产生 LayoutBox
        //    子（文本经 IFC 绘制）→ 盒被压成 padding+border 高（探针 A：span 22→6，ch=0）。
        // ② 本函数对 plain-block 容器**自先递归后**（子递归在函数尾部），父臂 `ib_sizes` 读到
        //    的子盒高仍是塌陷值 → 容器 IFC 行盒高按塌陷原子解。
        // ③ 收缩臂（下方「允许减小高度」，CSS2 §10.6.3 纯 inline 容器高 = 行盒高）把容器从
        //    taffy 正确值砍到塌陷行高（fixture div 22→6；live 过滤条 details→8 可见错位）。
        //    子盒随后经 needs_dom_text_remeasure GROW 愈到真高，但父不再回访。
        //
        // 修复 = 纯原子行流容器（DOM 直接子无非空白文本）在构建 `ib_sizes` 前对塌陷原子子
        // 预跑既有子臂 remeasure。规范语义：CSS2 §10.6.7（inline-block auto 高 = 内容行盒高，
        // 非「无盒子=0」）+ §10.8（原子 inline 进线盒）。含文本容器**不进**本臂——R5164
        // 降级口径的守护域（原子盒「真实化」后 break_lines 的原子断行门替换文本路径的
        // 字符级禁断，css-text-3 §line-break-details）不扩面；纯原子行流无可替换的字符级
        // 断行语义，且行形由原子宽决定（高度不参与断行），预愈只修行盒高。
        // 预跑复用子臂既有 gate（containment/replaced/run-in/float 语境）与测量口径
        //（content_width 同源），子臂第二次到访时 GROW/SHRINK 等值 no-op（幂等），
        // 尾部子循环 sibling-shift 记账 delta=0 不扰动。
        // kill-switch `ZW_IB_CRUSH_PREHEAL=0` 回退。
        static CRUSH_PREHEAL: std::sync::LazyLock<bool> =
            std::sync::LazyLock::new(|| std::env::var("ZW_IB_CRUSH_PREHEAL").as_deref() != Ok("0"));
        // r2：部分塌陷形（② 见下）独立回退——`=0` 只关扩展臂，保留 r1 纯文本臂。
        static CRUSH_PREHEAL_PARTIAL: std::sync::LazyLock<bool> =
            std::sync::LazyLock::new(|| std::env::var("ZW_IB_CRUSH_PREHEAL_PARTIAL").as_deref() != Ok("0"));
        if *CRUSH_PREHEAL {
            let container_has_text = doc.child_nodes(dom_id).into_iter().any(|c| {
                doc.get(c)
                    .is_some_and(|n| matches!(&n.kind, NodeKind::Text(t) if !t.content.trim().is_empty()))
            });
            if !container_has_text {
                for child in box_node.children.iter_mut() {
                    let Some(child_id) = child.node_id else {
                        continue;
                    };
                    let atomic_family = styles.get(&child_id).is_some_and(|s| {
                        matches!(
                            s.display,
                            DisplayValue::InlineBlock
                                | DisplayValue::InlineFlex
                                | DisplayValue::InlineGrid
                                | DisplayValue::InlineTable
                        )
                    });
                    // 塌陷伪影 = 子盒高未由自身文本行产生（CSS2 §10.8 行盒至少含自身
                    // strut；§10.6.7 inline-block auto 高 = 内容行盒高）。两形：
                    // ① 纯文本形压成 frame（ch≈0；r1 臂）；
                    // ② r2 部分塌陷形：子树含原子装饰子（如 width:0/height:0 + 边框的
                    //    inline-block 装饰）时，① 源头的「in-flow LayoutBox 子 max bottom」
                    //    重算把 ch 锚在原子子底（实测 ≥1）——r1 的 ch<1.0 门漏，父臂
                    //    ib_sizes 读塌值。判定扩为 ch < 自身行高 strut 且子树有文本
                    //   （R5215 同源口径）——「缺自身文本行」签名；健康单行盒 ch =
                    //    line-height = strut 不触发，多行/更大字体行 ch > strut 不触发，
                    //    纯图标/真空盒不动。kill-switch `ZW_IB_CRUSH_PREHEAL_PARTIAL=0`。
                    let crushed_frame = child.content_height < 1.0;
                    let crushed_partial = !crushed_frame
                        && *CRUSH_PREHEAL_PARTIAL
                        && child.content_height
                            < styles
                                .get(&child_id)
                                .map(|s| {
                                    let (_, lh) = crate::inline::resolve_font_metrics_with_provider(
                                        Some(s),
                                        inline_fonts.metric_provider,
                                    );
                                    lh.max(0.5)
                                })
                                .unwrap_or(0.0)
                        && r5215_atomic_subtree_has_text(doc, child_id);
                    if !atomic_family
                        || !(crushed_frame || crushed_partial)
                        // 声明 height:auto 才是重算受害者（definite 高盒不动，§10.5）。
                        || !styles.get(&child_id).is_some_and(|s| matches!(s.height, LengthValue::Auto))
                        // 真空盒 frame-only 是正确值（无 inline 内容可测）。
                        || !crate::inline_content::has_inline_content(doc, styles, child_id)
                    {
                        continue;
                    }
                    let child_in_float = inside_float_subtree || !matches!(child.float, FloatValue::None);
                    remeasure_inline_only_containers(
                        child,
                        doc,
                        styles,
                        img_intrinsic_sizes,
                        positioned_inline_blocks,
                        inline_fonts,
                        &own_wm,
                        child_in_float,
                    );
                }
            }
        }
        let ib_sizes: HashMap<NodeId, (f32, f32)> = box_node
            .children
            .iter()
            .filter(|c| {
                c.node_id.is_some_and(|id| {
                    styles.get(&id).is_some_and(|s| {
                        matches!(s.display, DisplayValue::InlineBlock)
                            || (*INLINE_TABLE_IB_SIZING && matches!(s.display, DisplayValue::InlineTable))
                    }) || is_inline_canvas(doc, id, styles)
                })
            })
            .filter_map(|c| {
                let node_id = c.node_id?;
                // R5292：auto 宽 inline-table 的盒宽在 remeasure 时点是 taffy 拉伸伪影
                //（converter Block 映射被容器 stretch 到全宽，R4032/R5243 同源实证——
                // 784 全宽喂原子盒宽必触发 break_lines fit 断行：table-vertical-align-
                // baseline-009 的 X+inline-table 被断成两行 150 应单行 100）。同 R5243
                // float Σ 臂解法：auto 宽按 `inline_table_auto_max_content` 独立测量补源
                //（shrink-to-fit 上限 cap 容器宽）；definite 宽盒值可信，原样。
                // R5395：cell 臂开启——空 cell 定宽表纯文本 walk 测 0，旧回退 `c.width`
                // = taffy 拉伸伪影全宽（R4032）喂原子宽必断行（margin-collapse-134
                // ref 768→两行实证）。
                let w = if styles.get(&node_id).is_some_and(|s| {
                    matches!(s.display, DisplayValue::InlineTable) && matches!(s.width, LengthValue::Auto)
                }) {
                    let mc = crate::intrinsic_sizing::inline_table_auto_max_content(node_id, doc, styles, true);
                    if mc > 0.0 && container_width > 0.0 {
                        mc.min(container_width)
                    } else if mc > 0.0 {
                        mc
                    } else {
                        c.width
                    }
                } else {
                    c.width
                };
                Some((node_id, (w, c.height)))
            })
            .collect();
        // R5164：高度旁路尺寸表。auto 高 inline-block 子在父 remeasure 时点 LayoutBox
        // 高未落（0）→ 主 IFC（上方，降级口径）对「无有效尺寸」原子盒降级为零宽
        // TextRun（collect_items `w>0 && h>0` 门）→ 换行机会丢失（`A空格B` 两个 50%
        // inline-block 被收成单行）→ shrink 臂把已正确的父高砍掉真实第二行
        //（css-tables/whitespace-001 ref 侧 38→20；最小形 151w 双 100px span 36→18）。
        // 修复采用**双 IFC**：主 IFC 保持降级口径（行形状/片段/字符级断行语义与 HEAD
        // 逐字节同源），strut 估计只喂一个同配置旁路 IFC 取 total_height() 作容器高。
        // strut 不得喂主 IFC：原子盒「真实化」后 break_lines 的原子前无条件断行会替换
        // 文本路径的字符级禁断（css-text-3 §line-break-details；line-breaking-atomic
        // 族 MVS+原子无断点 22 案 0.0000→2.0833% 实证回归）。旁路条目再收紧到
        // **前邻可折叠空白或容器首个 inline 内容**（跳过注释回溯兄弟；行首无先行
        // run 的原子永不吃原子断行门）——真实断行机会在先时旁路换行才与主路径语义
        // 一致；无空白的纯溢出域（MVS/wbr/ZWSP 邻接）维持降级。
        // 再加容器级门：兄弟间**存在**可折叠空白文本节点才启用旁路——首子资格域中
        // 「相邻原子 + 后随无断点文本」形（flexbox-items-as-stacking-contexts-002
        // ref 侧 `><div` 相邻、line-breaking-atomic-005/010/012/015/027）会在原子
        // 真实化后把后随文本挤到 ZW 无断点词换行第二行（spec 应溢出不换行），旁路
        // 高度翻倍 0.025→2.70% 实证；有空白域不受此形影响。
        // 空 spacer（无 inline 内容）与 contain:size（内容高 0 是语义）不旁路。
        // kill-switch `ZW_IB_AUTO_H_ATOMIC=0`。
        static AUTO_H_ATOMIC: std::sync::LazyLock<bool> =
            std::sync::LazyLock::new(|| std::env::var("ZW_IB_AUTO_H_ATOMIC").as_deref() != Ok("0"));
        let strut_ib_sizes: HashMap<NodeId, (f32, f32)> = if !*AUTO_H_ATOMIC || ib_sizes.is_empty() {
            HashMap::new()
        } else {
            let siblings: Vec<NodeId> = box_node
                .node_id
                .map(|pid| doc.child_nodes(pid).into_iter().collect())
                .unwrap_or_default();
            let has_ws_text = siblings.iter().any(|&s| {
                matches!(
                    doc.get(s).map(|n| &n.kind),
                    Some(zero_dom::NodeKind::Text(text)) if text.content.chars().any(char::is_whitespace)
                )
            });
            if !has_ws_text {
                HashMap::new()
            } else {
                ib_sizes
                    .iter()
                    .filter_map(|(&id, &(w, h))| {
                        if h > 0.0 || w <= 0.0 {
                            return None;
                        }
                        if !crate::inline_content::has_inline_content(doc, styles, id) {
                            return None;
                        }
                        if styles.get(&id).is_some_and(|s| s.contain.has_size()) {
                            return None;
                        }
                        // 资格 = 前邻可折叠空白 **或容器首个 inline 内容**：前者旁路换行
                        // 落在真实断行机会上；后者行首无先行 run，break_lines 的原子断行门
                        //（行非空才断）对其永不触发——两域旁路换行才与主路径语义一致。
                        // 向前回溯兄弟跳过注释；命中非空白文本/元素即否决。
                        let idx = siblings.iter().position(|&s| s == id)?;
                        let ws_before = siblings[..idx]
                            .iter()
                            .rev()
                            .find_map(|&s| match doc.get(s).map(|n| &n.kind) {
                                Some(zero_dom::NodeKind::Text(text)) => {
                                    Some(text.content.chars().any(char::is_whitespace))
                                }
                                Some(zero_dom::NodeKind::Comment(_)) => None,
                                _ => Some(false),
                            });
                        if !ws_before.unwrap_or(true) {
                            return None;
                        }
                        let (_, strut) = crate::inline::resolve_font_metrics_with_provider(
                            styles.get(&id),
                            inline_fonts.metric_provider,
                        );
                        Some((id, (w, strut.max(0.5))))
                    })
                    .collect()
            }
        };
        let has_inline_blocks = !ib_sizes.is_empty();
        let ib_sizes_for_mc = ib_sizes.clone();
        let mut inline_ctx = InlineFormattingContext::new(container_width)
            .with_vertical(is_vertical)
            .with_vertical_rtl(is_vertical_rtl)
            .with_text_align(text_align)
            .with_text_group_align(resolve_text_group_align(styles.get(&dom_id)))
            .with_text_align_last(text_align_last)
            .with_no_wrap(no_wrap)
            .with_preserve_whitespace(preserve)
            .with_break_at_newline(break_at_newline)
            .with_balance(resolve_balance_for_ifc(styles.get(&dom_id)))
            .with_inline_block_sizes(ib_sizes.clone())
            .with_baseline_overrides(probe_inline_block_baselines(
                box_node,
                &ib_sizes,
                doc,
                styles,
                img_intrinsic_sizes,
                inline_fonts,
            ))
            .with_img_intrinsic_sizes(img_intrinsic_sizes.clone());
        inline_ctx = configure_inline_fonts(inline_ctx, inline_fonts, false);
        // R4332：并入 run-in 前缀参与重测（与 measure 路径同源，行形状一致）。
        if let Some(run_in_id) = box_node.run_in_prepended {
            inline_ctx.set_run_in_prepended(run_in_id);
        }
        inline_ctx.layout(doc, dom_id, styles);

        // 存储 IFC 片段中各文本节点的 font_size，供 paint 系统计算基线偏移
        store_font_sizes_from_ifc(&inline_ctx, box_node, doc, styles);
        // R5292：deep-path 域（容器 paint_text 整跳）行内子盒自绘度量镜像。
        mirror_run_fonts_to_inline_child_boxes(&inline_ctx, box_node, doc, styles);
        // R5232：归因节点祖先链映射供盒 x 收紧到子孙内容首缘。
        let owner_ancestors = build_inline_owner_ancestor_map(doc, box_node.node_id.unwrap_or(dom_id), styles);
        sync_inline_child_boxes_from_ifc_with_ancestors(box_node, &inline_ctx, styles, &owner_ancestors, doc);

        // R4428 viv 臂扩面（rk503c6 刀⑥，css-writing-modes-3 §7.1 交换帧）：vertical
        // 容器物理高 = 行内轴 extent = **最深列深**（max frag y+h）；total_height()
        //（Σ line.height = Σ 列宽）是**块轴**跨度＝物理宽槽，非 viv 域写入 height 槽
        // 即轴错置（竖排正交纯文本 float 30→10 实证：recompute_bfc_auto_height 无
        // 元素子 fold 塌 0 后本臂按错轴值回填）。viv 域公式不变（R4428 原式）；扩面
        // 仅覆盖 htb 父正交域——12.0a2 extent 修正刀的 reverse fold 不达 float 域
        //（P5 相位探针实证 10 存活），float 子树深度门（5909）不受本臂影响。
        let full_height = if is_vertical {
            inline_ctx
                .all_fragments()
                .iter()
                .map(|f| f.y + f.height)
                .fold(0.0_f32, f32::max)
        } else if !strut_ib_sizes.is_empty() {
            // R5164 高度旁路 IFC：同配置 + strut 尺寸表，仅取总高（见上方双 IFC 注释）。
            // 主 IFC 的行形状/片段/定位（sync/store_font_sizes/claim 链）不受影响。
            let mut h_ctx = InlineFormattingContext::new(container_width)
                .with_vertical(is_vertical)
                .with_vertical_rtl(is_vertical_rtl)
                .with_text_align(text_align)
                .with_text_group_align(resolve_text_group_align(styles.get(&dom_id)))
                .with_text_align_last(text_align_last)
                .with_no_wrap(no_wrap)
                .with_preserve_whitespace(preserve)
                .with_break_at_newline(break_at_newline)
                .with_balance(resolve_balance_for_ifc(styles.get(&dom_id)))
                .with_inline_block_sizes(strut_ib_sizes)
                .with_img_intrinsic_sizes(img_intrinsic_sizes.clone());
            h_ctx = configure_inline_fonts(h_ctx, inline_fonts, false);
            if let Some(run_in_id) = box_node.run_in_prepended {
                h_ctx.set_run_in_prepended(run_in_id);
            }
            h_ctx.layout(doc, dom_id, styles);
            h_ctx.total_height()
        } else {
            inline_ctx.total_height()
        };
        let balance_geometry = crate::multicol::balance_column_geometry(style, container_width);
        // OPTIMIZATION: retain this IFC until child sizes finalize, then reuse it for positions.
        static REUSE_INLINE_BLOCK_POSITIONS: std::sync::LazyLock<bool> =
            std::sync::LazyLock::new(|| std::env::var("ZW_IFC_REUSE_INLINE_BLOCK_POSITIONS").as_deref() != Ok("0"));
        // balance 模式多列容器：按列宽单独测量，计算均衡分布后的高度
        // （tallest column = ceil(num_lines / col_count) 行），使容器高度匹配
        // 分配后的列内容，而非全宽 IFC 的较短高度。
        let content_height = if let Some((cw, cols)) = balance_geometry {
            let mut col_ctx = InlineFormattingContext::new(cw)
                .with_vertical(is_vertical)
                .with_vertical_rtl(is_vertical_rtl)
                .with_text_align(text_align)
                .with_text_group_align(resolve_text_group_align(styles.get(&dom_id)))
                .with_text_align_last(text_align_last)
                .with_no_wrap(no_wrap)
                .with_balance(resolve_balance_for_ifc(styles.get(&dom_id)))
                .with_inline_block_sizes(ib_sizes_for_mc)
                .with_img_intrinsic_sizes(img_intrinsic_sizes.clone());
            col_ctx = configure_inline_fonts(col_ctx, inline_fonts, false);
            col_ctx.layout(doc, dom_id, styles);
            let total = col_ctx.total_height();
            let n = col_ctx.lines.len();
            if n > 0 && cols > 0 {
                n.div_ceil(cols) as f32 * (total / n as f32)
            } else {
                total
            }
        } else {
            full_height
        };
        // R4920b：definite height float（新增放行臂）内容行数不得覆写显式高度（CSS2 §10.5）
        //——仅 height:auto 容器双向回写；definite height 只做上方子盒行位同步。
        // 刀⑫（css-sizing-4 §funcdef-width-stretch）：stretch 高族槽同域——槽解析 pass
        // 已写 taffy definite used 高（级联 typed 高保持 Auto），行盒内容高不得覆写
        //（rk520h 地板钉测 100→118 实证；needs_dom_text_remeasure 臂同此门）。
        let height_auto = matches!(style.height, LengthValue::Auto)
            && !style
                .stretch_size_slots
                .as_ref()
                .is_some_and(|sl| sl.height.is_some() || sl.min_height.is_some() || sl.max_height.is_some());
        if height_auto && content_height > box_node.content_height {
            // 如果 IFC 计算的高度大于 taffy 的高度，更新容器高度
            let diff = content_height - box_node.content_height;
            box_node.content_height = content_height;
            box_node.height += diff;
            shift_abs_children_on_cb_height_change(box_node, diff, styles);
        } else if height_auto && content_height < box_node.content_height {
            // 纯 inline-level 容器且非特殊布局容器：允许减小高度。
            // taffy 将 inline 元素映射为 Block，会错误地包含 inline 元素的垂直 margin，
            // 而 CSS 2.1 规定 inline 元素的 margin-top/margin-bottom 不影响行盒高度。
            // R5218：inline-block 家族子（is_block_level=true 的 InlineFlex 族）不计入
            // block_children——混合原子族行的容器高度同样收缩到 IFC 行盒高。
            let has_block_children = box_node.children.iter().any(|c| {
                c.is_block_level
                        && !is_atomic_inline_family_box(c, styles)
                        // R5242/R5243：inline-table 子是行内级原子（豁免口径见
                        // float_inline_table_exempt——R5242 definite + R5243 auto）——高度
                        // 已并入本 IFC 行盒（ib_sizes R5242 扩展），不构成「块级子」阻止
                        // 容器高收缩到行盒高（008：wrapper 200 应 100；009 auto 表同域）。
                        // kill-switch：R5242 部分 `ZW_INLINE_TABLE_IB_SIZING=0`；R5243
                        // auto 部分 `ZW_FLOAT_INLINE_TABLE_MEASURE=0`。
                        && !(*INLINE_TABLE_IB_SIZING
                            && c.node_id
                                .and_then(|id| styles.get(&id))
                                .is_some_and(crate::intrinsic_sizing::float_inline_table_exempt))
                        && !c.is_absolute
                        && !c.is_fixed
            });
            let is_layout_container = matches!(
                style.display,
                DisplayValue::Flex
                    | DisplayValue::InlineFlex
                    | DisplayValue::Grid
                    | DisplayValue::InlineGrid
                    | DisplayValue::Table
                    | DisplayValue::InlineTable
            );
            if !has_block_children && !is_layout_container {
                // R4074（css-sizing-4 §4.2）：aspect-ratio 双 auto 的 plain block 高度
                // 已由 transfer pass（width/ratio 传递 + min/max 钳制）决定，纯 inline
                // 容器的收缩臂不得覆盖（block-aspect-ratio-026：100×120 被收到 30）。
                let has_ar_transfer = box_node.node_id.and_then(|id| styles.get(&id)).is_some_and(|s| {
                    s.aspect_ratio.is_some_and(|r| r > 0.0)
                        && matches!(s.width, LengthValue::Auto)
                        && matches!(s.height, LengthValue::Auto)
                });
                if !has_ar_transfer {
                    let diff = content_height - box_node.content_height;
                    box_node.content_height = content_height;
                    box_node.height += diff;
                    shift_abs_children_on_cb_height_change(box_node, diff, styles);
                }
            }
        }
        // R4428 viv：物理宽（块轴 extent）= Σ 列宽（vertical 下 total_height() = Σ line.height）。
        // CSS width auto 时随行内 extent 一并落定（旧值 = taffy 交换帧逻辑高 = Σ 子高，转置）。
        if viv && matches!(style.width, LengthValue::Auto) {
            let block_extent = inline_ctx.total_height();
            let frame_w = box_node.border_left + box_node.border_right + box_node.padding_left + box_node.padding_right;
            let new_width = (block_extent + frame_w).max(0.0);
            if (new_width - box_node.width).abs() > 0.5 {
                box_node.width = new_width;
                box_node.content_width = block_extent.max(0.0);
            }
        }
        // R5164：Table/InlineTable 容器**不得**在此 claim inline-block 定位——step 8
        // `adjust_table_layout_with_fonts` 在本 pass 之后会重排表内子盒（cell 内容/
        // valign），把本处 sync 写入的行位打回 taffy 位；而 step 10
        // `adjust_inline_block_positions` 消费 claim 集**跳过**已 claim 容器（且其
        // 跳过名单只含 Flex/Grid/TableCell、不含 Table），无第二道纠正 → 子盒永久
        // 滞留 step 8 打回位（显式高 inline-block 子的 table 容器：预存于 HEAD，
        // 单测 test_table_explicit_height_inline_blocks_survive_table_pass 复现）。
        // table 的 inline-block 行位交回 step 10 既有路径（ib_sizes 取自子盒
        // remeasure 后真实高）。注：auto 高（strut 旁路）容器的主 IFC 为降级口径，
        // refresh 宽校验天然 bail、本就不 claim——本门只须覆盖显式高域。
        // kill-switch `ZW_TABLE_POS_CLAIM=0` 回退（default-on）。
        static TABLE_POS_CLAIM: std::sync::LazyLock<bool> =
            std::sync::LazyLock::new(|| std::env::var("ZW_TABLE_POS_CLAIM").as_deref() != Ok("0"));
        if *REUSE_INLINE_BLOCK_POSITIONS
            && has_inline_blocks
            && balance_geometry.is_none()
            && (!*TABLE_POS_CLAIM || !matches!(style.display, DisplayValue::Table | DisplayValue::InlineTable))
        {
            position_reuse = Some((dom_id, inline_ctx));
        }
    }

    // 递归处理子容器，并在 inline-only 容器收缩后把后续普通流兄弟一并上移。
    let mut idx = 0usize;
    // R4500：本趟子盒最大收缩量（<0 表示有子盒被 remeasure 收缩）。
    let mut max_child_shrink = 0.0f32;
    while idx < box_node.children.len() {
        let old_height = box_node.children[idx].height;
        let old_content_height = box_node.children[idx].content_height;
        // R4459：float 子（及其子树）进入 shrink-wrap 语境——其盒不被父行内尺寸 stretch 填充。
        let child_in_float = inside_float_subtree || !matches!(box_node.children[idx].float, FloatValue::None);
        remeasure_inline_only_containers(
            &mut box_node.children[idx],
            doc,
            styles,
            img_intrinsic_sizes,
            positioned_inline_blocks,
            inline_fonts,
            &own_wm,
            child_in_float,
        );
        let height_delta = box_node.children[idx].height - old_height;
        let content_height_delta = box_node.children[idx].content_height - old_content_height;
        let shrink_delta = height_delta.min(content_height_delta);
        max_child_shrink = max_child_shrink.min(shrink_delta);
        if shrink_delta < -0.01
            && matches!(box_node.children[idx].float, FloatValue::None)
            && !box_node.children[idx].is_absolute
            && !box_node.children[idx].is_fixed
            // 垂直书写模式下块流方向为水平（x 轴），「高度」是 inline 轴跨度。
            // inline 轴收缩不会在块轴留下空隙，故不应移动后续块兄弟（它们按 x 排列）。
            // 旧代码无条件 `sibling.y += shrink_delta` 会把垂直模式的兄弟推到负 y（屏幕外），
            // 例如 writing-mode:vertical-rl 根页面整页渲染为空白（box-offsets-rel-pos-vrl-004）。
            && matches!(box_node.writing_mode, WritingModeValue::HorizontalTb)
        {
            let child = &box_node.children[idx];
            let next_in_flow = box_node.children.iter().enumerate().skip(idx + 1).find(|(_, sibling)| {
                !sibling.is_absolute && !sibling.is_fixed && matches!(sibling.float, FloatValue::None)
            });
            let shift = next_in_flow
                .map(|(_, sibling)| {
                    let collapsed_margin = child.margin_bottom.max(sibling.margin_top).max(0.0);
                    (child.y + child.height + collapsed_margin - sibling.y).min(0.0)
                })
                .unwrap_or(0.0);
            for sibling in box_node.children.iter_mut().skip(idx + 1) {
                if sibling.is_absolute || sibling.is_fixed || !matches!(sibling.float, FloatValue::None) {
                    continue;
                }
                // R4220：position:relative 兄弟的 y 已含相对 inset（§9.4.3 视觉偏移烘焙进
                // LayoutBox.y）——gap-close 位移公式（child_bottom − sibling.y）会把偏移量当
                // 「可闭合间隙」整体清掉（margin-006-ref：table top:96px 被前行 0.4px 收缩
                // 位移整体上移 96px，相对偏移丢失）。相对兄弟改用**纯流位 delta**（本 pass
                // 引起的子盒高度变化量）位移——静态位随流走、偏移量保留。
                if sibling.is_relative {
                    sibling.y += shrink_delta;
                } else {
                    sibling.y += shift;
                }
            }
        }
        // R3770c：对称的增长位移。本 remeasure 使某 in-flow 子盒**增高**（如
        // needs_dom_text_remeasure 把 [OOF/inline 子 + pre 文本] 的 relative 容器从
        // taffy 欠计高长到真实多行高）时，其后续 in-flow 兄弟仍停在旧 taffy 位 →
        // 与增高后的子盒重叠（line-clamp-with-abspos-010 的 ref 页：.rel 增高 0→64，
        // 其后的匿名块 'Line 4…' 停在 y=32 与 .rel 内容叠绘）。与上方收缩位移同一
        // 守卫（in-flow 非 float 非 OOF + horizontal-tb），位移量 = 增高后的
        // `child.y + height + collapsed_margin - sibling.y`（正值下移，仅移后续兄弟
        // 本身——relative 子的 flow 位不动，符合 R1492「偏移保留」原则）。
        else if shrink_delta > 0.01
            // 仅 block-level 子：inline-level 子（ruby/span 等）虽被 taffy 竖排，
            // 语义仍在同一行流（line-clamp-026 实测：ruby remeasure 0→32 增长会
            // 把同行后续 ruby 误推到下一行）。
            && box_node.children[idx].is_block_level
            && matches!(box_node.children[idx].float, FloatValue::None)
            && !box_node.children[idx].is_absolute
            && !box_node.children[idx].is_fixed
            && matches!(box_node.writing_mode, WritingModeValue::HorizontalTb)
        {
            let child = &box_node.children[idx];
            let next_in_flow = box_node.children.iter().enumerate().skip(idx + 1).find(|(_, sibling)| {
                !sibling.is_absolute && !sibling.is_fixed && matches!(sibling.float, FloatValue::None)
            });
            let shift = next_in_flow
                .map(|(_, sibling)| {
                    let collapsed_margin = child.margin_bottom.max(sibling.margin_top).max(0.0);
                    (child.y + child.height + collapsed_margin - sibling.y).max(0.0)
                })
                .unwrap_or(0.0);
            if shift > 0.01 {
                for sibling in box_node.children.iter_mut().skip(idx + 1) {
                    if sibling.is_absolute || sibling.is_fixed || !matches!(sibling.float, FloatValue::None) {
                        continue;
                    }
                    // R4220：同收缩臂——相对兄弟用纯流位 delta（height_delta）。
                    if sibling.is_relative {
                        sibling.y += height_delta;
                    } else {
                        sibling.y += shift;
                    }
                }
            }
        }
        idx += 1;
    }
    // R4500（CSS2 §10.6.3）：子盒收缩回收。inline-only remeasure 已把收缩子盒的后续
    // 兄弟上移（上方位移臂），但**本盒自身**的 content_height 仍是 taffy 堆叠残值
    //（子盒收缩前流高之和）——taffy 把 inline 级子映射为 Block 纵叠测高，行盒几何
    // 由本 remeasure 修正后，无人回收父容器高。按 max in-flow 子底收缩回收
    //（仅收缩，增长面归 backfill ② grow 臂）。
    // 实证：multicol-span-all-001-ref 的 inline-block 容器 content 340 vs 行真和
    // 100（下方 240px 幻影带，span-all 族 ref 侧共同残差）。
    // gate：①本趟确有子盒收缩；②**显著收缩**——回收目标比现高小 ≥10%（阈值挡小型
    // 行度量级收缩：counter-styles 族 li 行高微缩后父容器本就该保持 taffy 值，全量
    // 回收实测 −22 回归；幻影形态是整行堆叠级膨胀，远超该阈值）；③horizontal-tb；
    // ④容器 height:auto；⑤无 float 子（float 高度语义归 R699 领域）。
    // kill-switch `ZW_IFC_SHRINK_RECOVER=0` 回退（default-on）。
    if crate::env_cache::default_on("ZW_IFC_SHRINK_RECOVER")
        && max_child_shrink < -0.01
        && matches!(box_node.writing_mode, WritingModeValue::HorizontalTb)
        && box_node
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.height, LengthValue::Auto))
        && box_node
            .children
            .iter()
            .all(|c| c.is_absolute || c.is_fixed || matches!(c.float, FloatValue::None))
    {
        let mut max_bottom: Option<f32> = None;
        for child in &box_node.children {
            if child.is_absolute || child.is_fixed || !matches!(child.float, FloatValue::None) {
                continue;
            }
            let bottom = child.y + child.height;
            max_bottom = Some(match max_bottom {
                Some(b) if b >= bottom => b,
                _ => bottom,
            });
        }
        if let Some(bottom) = max_bottom
            && bottom < box_node.content_height * 0.9
        {
            let delta = box_node.content_height - bottom;
            box_node.content_height = bottom;
            box_node.height -= delta;
        }
    }
    if let Some((dom_id, mut inline_ctx)) = position_reuse {
        let final_sizes: HashMap<NodeId, (f32, f32)> = box_node
            .children
            .iter()
            .filter(|child| !child.is_absolute && !child.is_fixed)
            .filter_map(|child| {
                let node_id = child.node_id?;
                styles
                    .get(&node_id)
                    .is_some_and(|style| matches!(style.display, DisplayValue::InlineBlock))
                    .then_some((node_id, (child.width, child.height)))
            })
            .collect();
        // R5261（CSS2 §9.4.2/#inline-formatting：inline 级盒按行内流排布，va 仅在
        // 行盒内偏移）：刷新臂的全 baseline 门对 va≠baseline 原子 run（img-swatch
        // 条带表 `img{vertical-align:bottom}`）恒 bail，行位同步缺席 → 原子子盒滞留
        // taffy 块堆叠位。宽高一致时 IFC 存储位形即终态（va 偏移布局期已施加），
        // 免刷新校验通过即直接消费。**限纯 inline 容器**（谓词与
        // `sync_inline_child_boxes_from_ifc_with_ancestors` 同源）：混排容器（原子子 +
        // 流内块级兄弟）的单一连续行流是伪行（R5215 语义），css-sizing
        // replaced-element-010（img va:top + 块 div）/ contain-intrinsic-size-logical-001
        // （inline-block va:bottom + 块 div）假回归实证——此类保持旧臂（无同步，taffy
        // 堆叠位正确）。fallback 臂**不进 claim 集**——claim 使 step 10 跳过该容器，
        // 而 step 10 以终局容器宽重跑 IFC 定位（6.5 时点容器宽未终定），非 table
        // 容器须维持该纠正；TableCell 由 step 8 定格、step 10 本就跳过，6.5 行位即终态。
        let pure_inline_container = !box_node.children.iter().any(|c| mixing_block_child(c, styles));
        // r5053：刷新臂同样**限纯 inline 容器**——混排容器的存储 IFC 单一连续行流是
        // 伪行（R5215 语义，与上方注释同域），refresh 自 line_y=0 重排会丢失段前
        // 块级子占据的高度（body>p+inline-block div 实证 div y 34→0），sync 覆写 +
        // claim 跳过 step10 后 step11 相对定位在伪原点上偏移。混排容器保持旧臂：
        // 预愈后的几何交 step10 以终局容器宽重定位。
        let via_refresh =
            pure_inline_container && inline_ctx.refresh_reused_inline_block_metrics(doc, styles, &final_sizes);
        let via_fallback =
            !via_refresh && pure_inline_container && inline_ctx.reuse_positions_valid_without_refresh(&final_sizes);
        if (via_refresh || via_fallback) && sync_inline_block_positions_from_ifc(box_node, &inline_ctx, doc, styles) {
            // R4941：提升原子行内级盒行位同步（同主路径，见 fn 文档）。
            sync_hoisted_atomic_positions_from_ifc(box_node, &inline_ctx, doc, styles);
            store_font_sizes_from_ifc(&inline_ctx, box_node, doc, styles);
            if via_refresh {
                positioned_inline_blocks.insert(dom_id);
            }
        }
    }
}

/// 多列后处理收窄 block 子元素后，重新测量其直接文本高度。
///
/// Taffy 在多列后处理之前按容器全宽测量段落；`multicol::layout_multicol`
/// 随后将段落约束到单列宽度。若不在该宽度重新测量，最终 IFC 会正确换行，
/// 但列分配仍使用旧的矮盒高度，造成相邻段落的文字重叠。
///
/// https://drafts.csswg.org/css-multicol/#column-box
pub(crate) fn remeasure_multicol_text_blocks(
    box_node: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
    inline_fonts: InlineFontContext<'_>,
) -> bool {
    fn remeasure_inner(
        box_node: &mut LayoutBox,
        doc: &Document,
        styles: &HashMap<NodeId, ComputedStyle>,
        img_intrinsic_sizes: &HashMap<NodeId, (f32, f32)>,
        inline_fonts: InlineFontContext<'_>,
        inside_multicol: bool,
    ) -> bool {
        let nested_in_multicol = inside_multicol;
        let self_col_info = box_node
            .node_id
            .and_then(|id| styles.get(&id))
            .and_then(|style| crate::multicol::compute_column_info(style, box_node.content_width))
            .filter(|info| info.count >= 2);
        let is_multicol = self_col_info.is_some();
        let inside_multicol = nested_in_multicol || is_multicol;
        let mut changed = false;

        for child in &mut box_node.children {
            changed |= remeasure_inner(child, doc, styles, img_intrinsic_sizes, inline_fonts, inside_multicol);
        }

        let Some(node_id) = box_node.node_id else {
            return changed;
        };
        let Some(style) = styles.get(&node_id) else {
            return changed;
        };
        if !inside_multicol || !has_direct_text(doc, node_id) || !matches!(style.height, LengthValue::Auto) {
            return changed;
        }
        // R4499：spanner 区域平衡片段不走本重测——本函数按宿主 DOM 全量 IFC 测
        // （非 fragment-scoped），对区域片段测出跨区域混串高（span-all-001：区域 1
        // 片段被测成全 16 词 320px），且其高语义是「平衡列高」非「单列堆叠高」，
        // 由 balance_multicol_spanner_regions 重写，此处不得再动。
        if box_node.is_multicol_region_fragment {
            return changed;
        }

        // R5132：嵌套 multicol（祖先亦 multicol、自身亦 multicol）的直排 inline 内容块，
        // 盒高 = **内层列宽下的平衡列高**。multicol 块的内容按内列宽折行并平衡到 N 列，
        // 按盒宽测单列高得到的是「全部内容纵向堆叠」高（nested-005：220px 盒宽测 2 行
        // 40px，内列宽 60px 下 8 行平衡 3/3/2 列应为 60px）；外层列分配（child_info）与
        // paint 侧列分布（R1423 region）都消费该盒高，须按平衡语义重写。IFC 构造与
        // R4510 multicol_inline_flow_balanced_height 同式。顶层 inline multicol 不入本臂
        // （嵌套 gate），维持既有高度链（R88 写回 / 旧重测）。
        // Gate：水平书写模式（vertical IFC 帧语义未接，同 R4437 域）；仅长高不收缩。
        // https://drafts.csswg.org/css-multicol/#column-height
        if nested_in_multicol && is_multicol && matches!(style.writing_mode, WritingModeValue::HorizontalTb) {
            if let Some(info) = self_col_info.filter(|i| i.column_width > 0.0) {
                let mut inline_ctx = InlineFormattingContext::new(info.column_width)
                    .with_no_wrap(resolve_no_wrap_for_ifc_measure(Some(style)))
                    .with_preserve_whitespace(resolve_preserve_for_ifc_measure(Some(style)))
                    .with_break_at_newline(resolve_break_at_newline_for_ifc_measure(Some(style)))
                    .with_balance(resolve_balance_for_ifc(Some(style)));
                inline_ctx = configure_inline_fonts(inline_ctx, inline_fonts, false);
                inline_ctx.layout(doc, node_id, styles);
                let num_lines = inline_ctx.lines.len();
                if num_lines > 0 {
                    let total = inline_ctx.total_height();
                    let balanced = (num_lines.div_ceil(info.count) as f32) * (total / num_lines as f32);
                    if balanced > box_node.content_height + 0.5 {
                        let delta = balanced - box_node.content_height;
                        box_node.content_height = balanced;
                        box_node.height += delta;
                        changed = true;
                    }
                    return changed;
                }
            }
        }

        let measured = measure_text_content(
            doc,
            styles,
            node_id,
            Size {
                width: Some(box_node.content_width),
                height: None,
            },
            Size {
                width: AvailableSpace::Definite(box_node.content_width),
                height: AvailableSpace::MaxContent,
            },
            img_intrinsic_sizes,
            inline_fonts,
            // R4332：multicol 内直排文本非 run-in 后继块，无前缀可并入。
            None,
        );
        if measured.height > box_node.content_height + 0.5 {
            let delta = measured.height - box_node.content_height;
            box_node.content_height = measured.height;
            box_node.height += delta;
            changed = true;
        }
        changed
    }

    remeasure_inner(box_node, doc, styles, img_intrinsic_sizes, inline_fonts, false)
}

/// R4510：multicol 容器宿有 inline 流（非块级 in-flow 子）时的 **inline 平衡行分布高**。
///
/// CSS Multicol §3.3：容器高 = 平衡列高。宿有 inline 流的容器（匿名文本 + inline 子
/// 如 span），`layout_multicol` 的 region 只覆盖块级子的列几何；匿名文本的平衡行分布
/// 归 paint 侧 IFC 重跑（R1423 use_stored=false），其高度贡献 region 欠计——对称写回
/// （R4508）据此收缩会把行盒挤出容器（gap-large-002：taffy 80 收缩到块级 region 40）。
///
/// 本 helper 以**列宽**跑容器 IFC（R1433 col_ctx / R4499 区域平衡同式构造），返回
/// ceil(行数/列数) × 平均行高，供对称写回取 `effective_region = max(region, 本值)`：
/// inline 贡献参与高度合成，块级 region 的合法收缩（gap-002：taffy 60 → region 40）
/// 不受抑制。
///
/// Gate：水平书写模式（vertical IFC 帧语义未接，同 R4437 域）；存在非块级 in-flow 子；
/// 列宽 IFC 产出行。
pub(crate) fn multicol_inline_flow_balanced_height(
    container: &LayoutBox,
    info: &crate::multicol::ColumnInfo,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: InlineFontContext<'_>,
) -> Option<f32> {
    let dom_id = container.node_id?;
    let style = styles.get(&dom_id)?;
    if !matches!(style.writing_mode, WritingModeValue::HorizontalTb) {
        return None;
    }
    let has_inline_child = container
        .children
        .iter()
        .any(|c| !c.is_absolute && !c.is_fixed && !c.is_block_level);
    if !has_inline_child || info.column_width <= 0.0 {
        return None;
    }
    let mut inline_ctx = InlineFormattingContext::new(info.column_width)
        .with_no_wrap(resolve_no_wrap_for_ifc_measure(Some(style)))
        .with_preserve_whitespace(resolve_preserve_for_ifc_measure(Some(style)))
        .with_break_at_newline(resolve_break_at_newline_for_ifc_measure(Some(style)))
        .with_balance(resolve_balance_for_ifc(Some(style)));
    inline_ctx = configure_inline_fonts(inline_ctx, inline_fonts, false);
    inline_ctx.layout(doc, dom_id, styles);
    let num_lines = inline_ctx.lines.len();
    if num_lines == 0 {
        return None;
    }
    let total = inline_ctx.total_height();
    Some((num_lines.div_ceil(info.count) as f32) * (total / num_lines as f32))
}

/// R4499：multicol spanner 区域 inline 片段的**列平衡高度重写**。
///
/// CSS Multicol §6.1：spanner 把 multicol 内容分成多个独立平衡的列区域。区域的纯
/// inline 内容（匿名块片段盒）须按容器列数平衡——行数 N 在列宽下折行后按
/// ceil(N/列数) 行/列分摊，区域高 = ceil(N/C) × 平均行高（与 paint 侧
/// `multicol_balance_target_height` 同式）。当前引擎把区域 inline 内容整体堆在
/// 单个列宽片段里（单列纵向生长），容器高膨胀（span-all-001：区域 320 vs 应 40）。
///
/// 本 pass 对每个 spanner 容器的非 spanner in-flow 子中满足 gate 的匿名块片段，
/// 以**列宽**跑 fragment-scoped IFC（与 taffy 侧 try_measure_fragment_segment /
/// compute_final R3770 重测 / paint Path B 同源），平衡高重写片段高（可增可缩），
/// 并置 `is_multicol_region_fragment` 旗标供 paint 消费。
///
/// Gate（紧，blast radius 限 span-all inline 区域簇）：
/// - 容器为 balance 模式（!sequential_fill）且列数 ≥ 2；
/// - 子盒为 fragment_node_ids 匿名块片段（纯 inline 内容），无 R109 split 包装；
/// - 子树无 float（float 环绕改变折行，平衡行数失真，同 R3770 豁免）；
/// - 水平书写模式（vertical 区域列模型未接）。
///
/// 返回是否有任何重写发生（engine 据此决定是否重跑 multicol 定位）。
pub(crate) fn balance_multicol_spanner_regions(
    box_node: &mut LayoutBox,
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    inline_fonts: InlineFontContext<'_>,
) -> bool {
    // 先递归子树（嵌套 multicol / 深层容器同规则）。
    let mut changed = false;
    for child in &mut box_node.children {
        changed |= balance_multicol_spanner_regions(child, doc, styles, inline_fonts);
    }

    let Some(container_id) = box_node.node_id else {
        return changed;
    };
    let Some(container_style) = styles.get(&container_id) else {
        return changed;
    };
    let Some(info) = crate::multicol::compute_column_info(container_style, box_node.content_width) else {
        return changed;
    };
    if info.count < 2 || info.sequential_fill {
        return changed;
    }
    // 直接子含 spanner 才是 spanner 分段容器（否则走常规列分配路径，不归本 pass）。
    let has_spanner_child = box_node.children.iter().any(|c| {
        !c.is_absolute
            && !c.is_fixed
            && c.node_id
                .and_then(|id| styles.get(&id))
                .is_some_and(|s| matches!(s.column_span, ColumnSpanComputedValue::All))
    });
    if !has_spanner_child {
        return changed;
    }

    for child in &mut box_node.children {
        if child.is_absolute || child.is_fixed {
            continue;
        }
        let is_spanner = child
            .node_id
            .and_then(|id| styles.get(&id))
            .is_some_and(|s| matches!(s.column_span, ColumnSpanComputedValue::All));
        if is_spanner {
            continue;
        }
        // gate：纯 inline 匿名块片段 + 无 R109 split 包装 + 水平书写。
        if child.fragment_node_ids.is_none() || child.is_r109_split {
            continue;
        }
        if child
            .children
            .iter()
            .any(|c| !c.is_absolute && !c.is_fixed && c.is_block_level)
        {
            continue;
        }
        if child.writing_mode.is_vertical_block_flow() {
            continue;
        }
        if subtree_has_float(child) {
            continue;
        }
        let Some(dom_id) = child.node_id else {
            continue;
        };
        let Some(style) = styles.get(&dom_id) else {
            continue;
        };
        if !matches!(style.height, LengthValue::Auto) {
            continue;
        }

        // fragment-scoped IFC @ 列宽 → 行数 N + 总高（R3770 同款构造）。
        let frag_ids = child.fragment_node_ids.clone().unwrap_or_default();
        if frag_ids.is_empty() {
            continue;
        }
        let mut inline_ctx = InlineFormattingContext::new(info.column_width)
            .with_no_wrap(resolve_no_wrap_for_ifc_measure(styles.get(&dom_id)))
            .with_preserve_whitespace(resolve_preserve_for_ifc_measure(styles.get(&dom_id)))
            .with_break_at_newline(resolve_break_at_newline_for_ifc_measure(styles.get(&dom_id)))
            .with_balance(resolve_balance_for_ifc(styles.get(&dom_id)));
        inline_ctx.set_fragment_node_ids(frag_ids);
        inline_ctx = configure_inline_fonts(inline_ctx, inline_fonts, false);
        inline_ctx.layout(doc, dom_id, styles);
        let num_lines = inline_ctx.lines.len();
        if num_lines == 0 || info.column_width <= 0.0 {
            continue;
        }
        let total = inline_ctx.total_height();
        // 平衡高 = ceil(N/C) × 平均行高（paint multicol_balance_target_height 同式，
        // front-loaded 匹配 chromium LayoutNG balancing）。
        let balanced = (num_lines.div_ceil(info.count) as f32) * (total / num_lines as f32);
        if (balanced - child.content_height).abs() <= 0.5 {
            // 高度已一致（幂等重入）；仍置旗标（paint 需要它）。
            child.is_multicol_region_fragment = true;
            continue;
        }
        child.content_height = balanced;
        child.height = balanced;
        child.is_multicol_region_fragment = true;
        changed = true;
    }
    changed
}

/// 子树是否含 float（平衡 gate 用，同 remeasure 的 float 豁免语义）。
fn subtree_has_float(box_node: &LayoutBox) -> bool {
    box_node.float != FloatValue::None || box_node.children.iter().any(subtree_has_float)
}

#[cfg(test)]
mod tests;
