//! 行内布局核心数据类型（2000 行规则 + Phase A IFC 统一 Phase 5 准备）。
//!
//! R830 从 `inline/mod.rs` 抽出：TextAlign / TextRun(+impl) / InlineBlockBox /
//! InlineItem / LineBox / TextFragment / collapse_whitespace / WordBreakMode /
//! FloatExclusion。与 `text_metrics.rs`、`inline_finalization.rs` 同属 inline
//! 子模块拆分。通过 `mod.rs` 的 `pub use inline_types::*` 再导出，保持
//! `crate::inline::TextRun` 等 API 路径不变（纯移动，零行为变化）。

use std::ops::Range;
use std::sync::Arc;

use zero_css_parser::values::VerticalAlignValue;
use zero_dom::NodeId;

/// 文本对齐方式 — 控制行内内容在行盒中的水平排列。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    /// 左对齐（LTR 下的默认值）。
    #[default]
    Left,
    /// 右对齐。
    Right,
    /// 居中对齐。
    Center,
    /// 两端对齐 — 非最后一行时在单词间均匀分配剩余空间。
    Justify,
}

/// R4213（CSS Text 4 #text-group-align-property）：行组对齐 — 将块内行盒整体
/// （组宽 = 最宽行 ≈ 行组 min-content 宽）作为一个单元在容器行内轴上对齐。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextGroupAlign {
    /// none（默认——不应用组对齐）。
    #[default]
    None,
    /// 行内起始边（direction 感知）。
    Start,
    /// 行内结束边。
    End,
    /// 左。
    Left,
    /// 右。
    Right,
    /// 居中。
    Center,
}

/// 文本 run 的逐行垂直度量重算上下文（layout 趟产出，paint Path B 不提供）。
///
/// 行盒高度按**该行实际字形**的回退字体度量取 max（CSS2 §10.8.1 / Chromium
/// 行为）：同一 run 跨行时，CJK 行 Latin 行混合的行高不同（标题第二行仅
/// Latin 时不继承整段 CJK 行高）。拆行片段携带本上下文，按片段文本重算。
#[derive(Debug)]
pub(crate) struct GlyphMetricCtx {
    /// 该 run 的有序度量字体列表（与 collect 期 run 级计算同源）。
    pub(crate) font_ids: Vec<u32>,
    /// line-height 是否为 `normal`（显式行高时只影响基线，不影响行高）。
    pub(crate) line_height_is_normal: bool,
}

/// 文本运行 — 一段连续的、具有相同样式的文本。
#[derive(Debug, Clone)]
pub struct TextRun {
    /// 文本内容。
    pub text: String,
    /// 对应的 DOM 节点（文本节点或 inline 元素）。
    pub node_id: NodeId,
    /// 字体大小（px）。
    pub font_size: f32,
    /// 行高（px）。
    pub line_height: f32,
    /// vertical-align 值。
    pub vertical_align: VerticalAlignValue,
    /// letter-spacing（px），每个字符后追加的额外间距。
    #[doc(hidden)]
    pub letter_spacing: f32,
    /// word-spacing（px），空格字符后追加的额外间距。
    #[doc(hidden)]
    pub word_spacing: f32,
    /// inline 元素的水平 margin（px）。文本节点为 0。
    pub margin_left: f32,
    /// inline 元素的水平 margin（px）。文本节点为 0。
    pub margin_right: f32,
    /// inline 元素的左内边距（px）。文本节点为 0。R3837：参与 inline 轴推进
    ///（CSS2.1 §8.4：inline 水平 padding 计入行内布局宽度）。
    pub padding_left: f32,
    /// inline 元素的右内边距（px）。文本节点为 0。
    pub padding_right: f32,
    /// inline 元素的上内边距（px）。文本节点为 0。
    /// CSS 2.1 规范要求 inline 元素的 padding 参与行盒高度计算。
    pub padding_top: f32,
    /// inline 元素的下内边距（px）。文本节点为 0。
    pub padding_bottom: f32,
    /// inline 元素的上边框宽度（px）。文本节点为 0。
    /// CSS 2.1 规范要求 inline 元素的 border 参与行盒高度计算。
    pub border_top: f32,
    /// inline 元素的下边框宽度（px）。文本节点为 0。
    pub border_bottom: f32,
    /// 是否使用 Ahem 字体（所有字符宽度等于 font_size）。
    pub is_ahem_font: bool,
    /// 解析后的字体 id（CSS font-family → FontLoader id）。
    ///
    /// **C3 advance plumbing（R2 dormant）**：供 `AdvanceSource::measure` 查询真实
    /// 字符 advance（替 `estimate_char_width` 启发式）。`None` = 未知（构造处尚未接线），
    /// `EstimateAdvance` 忽略本字段回退启发式 = 零回归；`FontLoader`-backed 实现启用后
    /// 按本字段查 hmtx 真实 advance。见 `advance-width-plumbing-design.md` R2-R3。
    pub font_id: Option<u32>,
    /// CSS `direction` 属性：true = rtl, false = ltr（默认）。
    /// 用于 BiDi 段落基方向（UBA paragraph level）。
    pub is_rtl: bool,
    /// R3840：该 run 所属 inline 元素自身的 `unicode-bidi: bidi-override`。
    ///
    /// `Some(is_rtl)` = 元素级 override（其文本按 UAX #9 X2/X3 强制方向逐字符反转，
    /// 与容器级 `bidi_override_direction` 独立）；`None` = 无元素级 override（沿用
    /// 容器级/逻辑路径）。R3319 只实现了容器级；inline span 自身的 bidi-override
    /// 静默丢失（bidi-box-model-019/028 族 test div 的 span.rtol）。
    pub bidi_override: Option<bool>,
    /// CSS `unicode-bidi: plaintext` — 强制 BiDi 段落方向从文本内容自动检测，
    /// 忽略 CSS `direction`（UAX #9 HL4 / CSS Writing Modes §2.2）。
    pub is_plaintext_bidi: bool,
    /// R5337：该 run 所属元素为 `unicode-bidi: isolate/isolate-override`（含 `<bdi>`
    /// UA 规则）——隔离边界，段落级 UBA 路径（`ZW_PARA_BIDI`）对该 IFC 整体回退
    /// per-run 校准路径（isolate 未映射为显式 level 前的保守近似；chromium 探针
    /// 实证透明拼接把 `<bdi>١٠. </bdi>١٠` 的标记与内容跨边界重排，css3-counter-styles-102
    /// 回归）。
    pub is_isolated_bidi: bool,
    /// R3778：该文本 run 的**有效 white-space**（文本节点最近祖先的声明，white-space
    /// 是继承属性按元素生效）。`None` = 沿用 IFC 容器级标志（旧行为，测试/直文本容器
    /// 等价）。生产路径（collect_items）恒 Some——修复「white-space 声明在 inline 包裹层
    /// 被忽略」（014 类：span 上的 pre 丢失，5 行折叠 1 行，根因 = IFC 容器级标志近似）。
    pub ws_override: Option<RunWhiteSpace>,
    /// R4357/R4359（css-ruby-1）：ruby 注音行高额外上升量（0.5em 注音行盒高）——
    /// 参与行盒 ascent/height（chromium 行距 35 = base 23.3 + rt 11.7 实证）。
    /// 非 ruby run 恒 0。
    pub ruby_rt_ascent: f32,
    /// R4374：该 run 文本回退链**实际使用字体**的行度量幅长（px，均 ≥ 0）——
    /// `glyph_ascent` = 基线到行盒顶最大距离、`glyph_descent` = 基线到行盒底最大
    /// 距离（字体 descent 负值取绝对值）。collect 期经全局回调
    /// `fallback_line_metrics_for_layout` 按 (font_id, text, size) 计算（跨
    /// layout/replay 趟幂等，与 ruby_rt_ascent 同款不需 override 存储），
    /// 参与行盒 ascent/descent/height（CSS2 §10.8.1）。`ZW_FALLBACK_LINE_METRICS`
    /// 门禁关闭或宿主未注册回调时恒 0。
    pub glyph_ascent: f32,
    /// 见 [`TextRun::glyph_ascent`]。
    pub glyph_descent: f32,
    /// 逐行垂直度量重算上下文；`None` = 沿用 run 级 [`Self::glyph_ascent`] /
    /// [`Self::glyph_descent`]（空 run、Ahem、Painted Path B 的 override 回放）。
    #[doc(hidden)]
    pub(crate) glyph_metric_ctx: Option<Arc<GlyphMetricCtx>>,
}

/// R3778：单个文本 run 的有效 white-space 三标志（CSS Text 3 §4.1 白空格处理维度的
/// 最小集；`white-space: normal` = (false, false, false)、`pre` = (true, _, true no-wrap)，
/// 由 collect_items 从 ComputedStyle.white_space 映射）。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RunWhiteSpace {
    /// preserve：空白序列不折叠（pre/pre-wrap）。
    pub preserve: bool,
    /// break_at_newline：`\n` 强制断行（pre/pre-line/pre-wrap）。
    pub break_at_newline: bool,
    /// no_wrap：禁止软换行（pre/nowrap）。
    pub no_wrap: bool,
    /// R4370（css-text-3 §5 phase-2）：pre-wrap 行尾保留空格 **hang**——空格词触线时
    /// 不换行、原位放置（advance 越出行盒）。仅 PreWrap（break-spaces 的空格为真实
    /// advance 逐格换行；pre 为 no_wrap 不可达；normal 不 preserve）。
    pub hang_trailing: bool,
}

impl TextRun {
    /// 创建简单的 TextRun（letter_spacing=0, word_spacing=0）。
    ///
    /// 用于测试和不需要间距的场景。
    pub fn simple(
        text: String,
        node_id: NodeId,
        font_size: f32,
        line_height: f32,
        vertical_align: VerticalAlignValue,
    ) -> Self {
        Self {
            text,
            node_id,
            font_size,
            line_height,
            vertical_align,
            letter_spacing: 0.0,
            word_spacing: 0.0,
            margin_left: 0.0,
            margin_right: 0.0,
            padding_left: 0.0,
            padding_right: 0.0,
            padding_top: 0.0,
            padding_bottom: 0.0,
            border_top: 0.0,
            border_bottom: 0.0,
            is_ahem_font: false,
            font_id: None,
            is_rtl: false,
            bidi_override: None,
            is_plaintext_bidi: false,
            is_isolated_bidi: false,
            ws_override: None,
            ruby_rt_ascent: 0.0,
            glyph_ascent: 0.0,
            glyph_descent: 0.0,
            glyph_metric_ctx: None,
        }
    }

    /// 按片段（行）文本重算回退字体垂直度量贡献 `(ascent, descent)`：
    /// 仅重算实际出现在该片段中的字符所用字体（CSS2 §10.8.1 行盒取行内实际
    /// 字体度量 max）。无上下文（paint Path B / Ahem / 空 run）沿用 run 级值。
    pub(crate) fn fragment_glyph_verticals(&self, text: &str) -> (f32, f32) {
        let Some(ctx) = self.glyph_metric_ctx.as_deref() else {
            return (self.glyph_ascent, self.glyph_descent);
        };
        if text.is_empty() {
            return (0.0, 0.0);
        }
        match super::font_metrics::fallback_line_metrics_for_layout(&ctx.font_ids, text, self.font_size) {
            Some((ga, gd)) => {
                super::font_metrics::glyph_verticals_contribution(ga, gd, self.line_height, ctx.line_height_is_normal)
            }
            None => (self.glyph_ascent, self.glyph_descent),
        }
    }

    /// inline 非替换元素对 line box 高度的贡献 = line-height。
    ///
    /// CSS 2.1 §10.8.1 + §8.4：inline 非替换元素的垂直 padding/border 只绘制
    /// （向 line box 上下方延伸），**不影响 line box 高度**。WPT blocks-019 明确
    /// "Top padding on inline elements has no effect on layout"，chromium 同此。
    /// 旧实现把 padding/border 加进 box_height 致 inline padding-top/border
    /// 错误撑高 line box（minimal 复现：`<span padding-top:100px>` 让 div 120px 而非 20px）。
    pub fn box_height(&self) -> f32 {
        self.line_height
    }
}

/// 行内块盒 — inline-block / inline-flex / inline-grid / inline-table 元素的原子级行内盒。
///
/// 这些元素参与行内格式化上下文，但自身作为一个不可分割的整体
/// （不能跨行拆分），宽度/高度由其自身的块级布局计算得出。
#[derive(Debug, Clone)]
pub struct InlineBlockBox {
    /// 盒的宽度（px），由自身块级布局计算。
    pub width: f32,
    /// 盒的高度（px），由自身块级布局计算。
    pub height: f32,
    /// 对应的 DOM 节点。
    pub node_id: NodeId,
    /// vertical-align 值。
    pub vertical_align: VerticalAlignValue,
    /// 基线高度（px）— 从盒顶部到基线的距离。
    ///
    /// - inline-block：基线在底部边缘，`baseline = height`
    /// - inline-flex/inline-grid：基线从第一个 flex/grid item 合成
    ///   （简化为 `height / 2` 作为回退，理想情况应从 taffy first_baselines 提取）
    /// - inline-table：基线为第一行单元格的基线
    pub baseline: f32,
    /// 外边距上侧（px）。inline-block margin box 参与行内格式化：margin_top 把盒
    /// 内容下移（apply_vertical_alignment 据此偏移盒 Y）；此前完全忽略致 margin 失效
    /// （flexbox_flex REF 的 span margin:1em 不偏移 → 与 flex test 不一致）。
    pub margin_top: f32,
    /// 外边距右侧（px）——推进水平位置。
    pub margin_right: f32,
    /// 外边距下侧（px）——计入行盒高度。
    pub margin_bottom: f32,
    /// 外边距左侧（px）——推进水平位置。
    pub margin_left: f32,
    /// R5165（css-text-3 §5.5 line-break-details + UAX #14）：原子盒**前邻**原始文本
    /// 贴端字符属 GL/WJ/ZWJ 禁断类（U+00A0 例外不计）。§3 折叠把 U+202F/U+2007 吸收为
    /// 空格后断行层身份消失，collect 期在原始 DOM 文本上判定旁带于此；断行层据此
    /// 抑制本盒的 fit 折行（随前词横向溢出，chromium 同——line-breaking-atomic-003/018）。
    pub prev_char_gl: bool,
    /// R5165：原子盒**后邻**原始文本贴端字符属禁断类——其后首词不因 fit 门折入
    /// 新行（原子与 GL 字符间无断行机会，spec 语义为横向溢出：
    /// line-breaking-atomic-004/019）。
    pub next_char_gl: bool,
}

/// 行内级条目 — 行内格式化上下文中的原子单位。
///
/// 区分文本运行、inline-block 盒和强制换行：
/// - `Text` — 可按单词拆分的文本运行
/// - `InlineBlock` — 不可拆分的原子行内级盒
/// - `Br` — 强制换行（`<br>` 元素）
#[derive(Debug, Clone)]
pub enum InlineItem {
    /// 可按单词拆分的文本运行。
    Text(TextRun),
    /// 不可拆分的 inline-block 盒（原子行内级盒）。
    InlineBlock(InlineBlockBox),
    /// 强制换行 — 由 `<br>` 元素产生。
    Br,
    /// R57（M3）：block-level 子元素的代理断行（inline 元素含 block 子 → R109 拆分）——
    /// 与真 `<br>` 的区别：**不触发** R1286 空行 strut 高度（block 前被折叠的空白行
    /// 不应获得 line-height——canvas-grid reftest 的 span>div+canvas 中 div 前的空白
    /// 曾撑出 20px 行，canvas 被推到第 2 行，oracle A/B 22px 偏移根因）。
    BlockBreak,
    /// R3784：float 子的锚点标记——语义同 BlockBreak（断行、无 strut、行首空行跳过），
    /// 额外在断行处记录 float 的锚 y（= 此前行盒累计高度，CSS §9.5.1 float outer top
    /// 不得高于源序前文生成的行盒/块顶）。remeasure 用它把 float 子从 taffy 的
    /// block 堆叠位（y=0）搬到行内流锚位（如 [L1-L4][float] 的 y=128）。
    FloatAnchor(zero_dom::NodeId),
    /// R5166（css-position-3 §static-position + css-text-3 line-breaking-019）：行内流中
    /// out-of-flow（absolute/fixed）元素的锚点标记——零宽、**不断行**、不触空白折叠状态
    ///（OOF 脱离常规流不产生行盒，css-position-3 §4.1；对照 FloatAnchor 的断行语义）。
    /// 断行层据此记录该元素的**行内流静态位**（消费点行内光标 x + 当前行盒顶 y，
    /// css-text-3 #line-break-details「OOF 锚不跨软换行迁移」的 ref 形态 = 行内消费点），
    /// abspos 后处理（`fix_abspos_inline_static_position`）据此覆盖 taffy 的
    /// block-flow cursor 静态位（block.rs 只给块级光标，行内语境锚在错误行/行首）。
    /// kill-switch `ZW_OOF_INLINE_ANCHOR=0` 回退 collect 期静默跳过。
    OofAnchor(zero_dom::NodeId),
}

/// 行盒 — 一行中的所有行内内容。
#[derive(Debug, Clone)]
pub struct LineBox {
    /// 行盒的 y 坐标（相对于包含块的内容区域）。
    pub y: f32,
    /// 行盒的高度。
    pub height: f32,
    /// 行盒中的文本片段列表。
    pub runs: Vec<TextFragment>,
    /// 行盒基线相对行顶的 y（= max_ascent，CSS §10.8.1）。R816 linebox 度量统一 Phase 1：
    /// 由 `apply_vertical_alignment` 算出并存储，供后续 Phase 由 paint 复用（取代 is_ahem?0:font_size
    /// 启发式）。Phase 1 仅存储，paint 尚未读取（行为不变）。
    pub baseline_y: f32,
    /// 行盒 ascent（baseline 到行顶，含 half-leading 上半）。Phase 1 存储。
    pub ascent: f32,
    /// 行盒 descent（baseline 到行底，含 half-leading 下半 = height - ascent）。Phase 1 存储。
    pub descent: f32,
}

/// BiDi 重排后的文本片段源码映射。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextFragmentSource {
    /// BiDi 重排前的完整逻辑文本运行。
    pub text: Arc<str>,
    /// 与片段视觉字符一一对应的逻辑 UTF-8 byte range。
    ///
    /// `None` 表示断词阶段合成、源码中没有直接对应字符的内容。
    pub visual_to_logical: Vec<Option<Range<usize>>>,
    /// 与视觉字符一一对应的 UBA resolved level 奇偶方向。
    pub visual_is_rtl: Vec<bool>,
    /// 与视觉字符一一对应的 UBA resolved level 值（段落级 UBA 路径携带，供行级
    /// 精确 L2 逐层反转消费——parity 布尔无法区分 ≥2 层嵌套；空 = 未携带，消费方
    /// 按 level 0（恒等）处理）。
    pub visual_levels: Vec<u8>,
}

impl TextFragmentSource {
    /// 返回片段全部视觉字符一致的 UBA resolved direction。
    pub fn uniform_resolved_rtl(&self) -> Option<bool> {
        if self.visual_is_rtl.len() != self.visual_to_logical.len() {
            return None;
        }
        let first = *self.visual_is_rtl.first()?;
        self.visual_is_rtl.iter().all(|rtl| *rtl == first).then_some(first)
    }

    /// 返回可由单个逻辑文本切片表示的源码范围。
    ///
    /// 仅接受全部 range 按视觉顺序严格相邻且方向一致的映射。混合 BiDi、
    /// 合成字符或非法 UTF-8 range 返回 `None`，避免交给单方向 shaping 路径。
    pub fn logical_range(&self) -> Option<Range<usize>> {
        let mut ranges = self.visual_to_logical.iter();
        let first = ranges.next()?.as_ref()?;
        if !valid_source_range(&self.text, first) {
            return None;
        }

        let mut start = first.start;
        let mut end = first.end;
        let mut previous = first;
        let mut ascending = None;
        for range in ranges {
            let range = range.as_ref()?;
            if !valid_source_range(&self.text, range) {
                return None;
            }
            let next_ascending = if previous.end == range.start {
                true
            } else if range.end == previous.start {
                false
            } else {
                return None;
            };
            if ascending.is_some_and(|direction| direction != next_ascending) {
                return None;
            }
            ascending = Some(next_ascending);
            start = start.min(range.start);
            end = end.max(range.end);
            previous = range;
        }
        Some(start..end)
    }

    /// 返回可由单个 shaping run 消费的逻辑文本切片。
    pub fn logical_slice(&self) -> Option<&str> {
        self.text.get(self.logical_range()?)
    }
}

fn valid_source_range(text: &str, range: &Range<usize>) -> bool {
    range.start < range.end
        && range.end <= text.len()
        && text.is_char_boundary(range.start)
        && text.is_char_boundary(range.end)
}

/// 文本片段 — 文本运行在行盒中的布局结果。
#[derive(Debug, Clone)]
pub struct TextFragment {
    /// R3778：该片段的有效 white-space（继承自文本节点祖先的声明）。paint Path B
    /// 重跑 IFC（空 styles）时经 `text_node_ws_overrides` 恢复，使行断与 layout 一致。
    /// `None` = 沿用容器级标志。
    pub ws_override: Option<RunWhiteSpace>,
    /// R4357/R4359（css-ruby-1）：ruby 注音行高额外上升量（0.5em 注音行盒高）——
    /// 参与行盒 ascent/height（chromium 行距 35 = base 23.3 + rt 11.7 实证）。
    /// 非 ruby run 恒 0。
    pub ruby_rt_ascent: f32,
    /// R4374：该片段文本回退链**实际使用字体**的行度量幅长（px，均 ≥ 0）。
    /// `glyph_ascent` = 基线到行盒顶最大距离；`glyph_descent` = 基线到行盒底最大
    /// 距离（字体 descent 负值取绝对值）。参与行盒 ascent/descent/height
    /// （CSS2 §10.8.1 各 inline box 按自身字体度量分布；`ZW_FALLBACK_LINE_METRICS`
    /// 门禁，关闭时恒 0）。与 [`TextRun::glyph_ascent`] 同源。
    pub glyph_ascent: f32,
    /// 见 [`TextFragment::glyph_ascent`]。
    pub glyph_descent: f32,
    /// 片段在行盒中的 x 坐标。
    pub x: f32,
    /// 片段在行盒中的 y 坐标（相对于行盒顶部）。
    pub y: f32,
    /// 片段的宽度。
    pub width: f32,
    /// 片段的高度。
    pub height: f32,
    /// 文本内容。
    pub text: String,
    /// BiDi 重排后的视觉字符到逻辑源码映射。
    ///
    /// 仅非 identity 映射携带该字段；当前绘制路径尚不消费它。
    pub source: Option<TextFragmentSource>,
    /// 对应的 DOM 节点。
    pub node_id: NodeId,
    /// 字体大小。
    pub font_size: f32,
    /// vertical-align 值。
    pub vertical_align: VerticalAlignValue,
    /// 是否使用 Ahem 字体（影响字形宽度：Ahem 为 1.0×font_size）。
    pub is_ahem: bool,
    /// letter-spacing（px），每个字符后追加的额外间距。
    pub letter_spacing: f32,
    /// inline 元素的水平 margin（px）。文本节点为 0。
    pub margin_left: f32,
    /// inline 元素的水平 margin（px）。文本节点为 0。
    pub margin_right: f32,
    /// R3837：inline 元素左内边距（px）。文本片段为 0；参与对齐宽度（CSS2.1 §8.4）。
    pub padding_left: f32,
    /// R3837：inline 元素右内边距（px）。文本片段为 0；参与对齐宽度（CSS2.1 §8.4）。
    pub padding_right: f32,
    /// inline-block 的上 margin（px）—— apply_vertical_alignment 据此偏移盒的 Y
    /// （CSS：inline-block margin box 参与行盒，margin_top 把盒内容下移）。
    /// 文本/inline 元素为 0。
    pub margin_top: f32,
    /// inline-block 的下 margin（px）—— R3809：top/bottom 对齐边是 margin box，
    /// bottom 对齐需扣除 margin_bottom。文本/inline 元素为 0。
    pub margin_bottom: f32,
    /// 基线高度（px）— 从片段顶部到基线的距离。
    ///
    /// - 文本运行：baseline = font_size（ascent 近似）
    /// - inline-block：baseline = height（基线在底部边缘）
    /// - inline-flex/inline-grid：baseline 从第一个 item 合成
    pub baseline: f32,
    /// R5316：va:text-* 文本 run 的**锚定字形基线**（行顶相对）——text-top/text-bottom
    /// 按父 content area（基线相对）精确锚定后的基线位。恒 `0.0` = 未设哨兵（其他
    /// vertical-align 值及旗标关臂），存储臂（inline_finalization）回退 R822 Phase 3
    /// 重建式。仅 layout 内部流转，不进 `all_fragments*` 公开面。
    pub anchored_baseline_y: f32,
}

/// CSS Text §4.1 白空格折叠：将连续空白字符折叠为单个空格。
///
/// 与 `trim()` 不同，此函数保留首尾的空格（作为单个空格）。
/// 仅含空白的输入返回单个空格（用于 inline-block 之间的间隔）。
/// 空输入返回空字符串。
///
/// 行首/行尾空格的剥离由 IFC 的 `break_items_into_lines` 在行级别处理。
pub(crate) fn collapse_whitespace(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut last_was_space = false;
    for ch in text.chars() {
        if is_collapsible_ws(ch) {
            if !last_was_space {
                result.push(' ');
                last_was_space = true;
            }
        } else {
            result.push(ch);
            last_was_space = false;
        }
    }
    result
}

/// R5114（css-text-3 §4.1.3）：段断行上下文 CJK 判定（chromium 口径）——假名
/// （平/片/半角片假名，含长音记号）、CJK 统一表意（含扩展 A/兼容）、迭字/圈号。
/// 两侧字符均命中 → 段断行整体移除（无空格亦无折行机会）。
pub(crate) fn is_cjk_for_segment_break(ch: char) -> bool {
    matches!(ch,
        '\u{3040}'..='\u{30FF}'   // 平假名 + 片假名（含长音记号 U+30FC）
        | '\u{31F0}'..='\u{31FF}' // 片假名音标扩展
        | '\u{3400}'..='\u{4DBF}' // CJK 扩展 A
        | '\u{4E00}'..='\u{9FFF}' // CJK 统一表意
        | '\u{F900}'..='\u{FAFF}' // CJK 兼容表意
        | '\u{FF66}'..='\u{FF9F}' // 半角片假名
        | '\u{3005}'..='\u{3007}' // 々〻〆〇
    )
}

/// R5114：段断行标记折叠——`\n` 折叠为空格并在 `break_slots` 记录其位置
///（普通可折叠空白 → 空格）。**仅在 collector 内使用**：槽位由
/// `resolve_segment_breaks_in_node_text` 按 §4.1.3 上下文消解后 produce 最终
/// run 文本（标记不落 run——R5113 泄漏教训：run.text 消费面含 intrinsic/
/// measurement 等非断行器路径）。
///
/// R5119：弃用 U+000B 字符哨兵——与**真实** U+000B Cc 内容冲突（CSS
/// `content: "\000B"` / HTML `&#11;` 注入的 VT 经旧解析臂被当作段断行标记
/// 折叠成空格，R644 Cc 可见占位框永不触发，control-chars-00B mismatch 族
/// 全灭）。槽位以「折叠空格 + 位置旁路」表示，不占用任何字符值。
pub(crate) fn collapse_whitespace_mark_segment_breaks(text: &str) -> (String, Vec<usize>) {
    let mut result = String::with_capacity(text.len());
    let mut break_slots: Vec<usize> = Vec::new();
    let mut last_was_space = false;
    let mut char_idx = 0usize;
    for ch in text.chars() {
        if ch == '\n' {
            if !last_was_space {
                break_slots.push(char_idx);
                result.push(' ');
                char_idx += 1;
                last_was_space = true;
            }
        } else if is_collapsible_ws(ch) {
            if !last_was_space {
                result.push(' ');
                char_idx += 1;
                last_was_space = true;
            }
        } else {
            result.push(ch);
            char_idx += 1;
            last_was_space = false;
        }
    }
    (result, break_slots)
}

/// R5246：white-space 强制断行字符类——`\n` 之外补 U+2028 LINE SEPARATOR /
/// U+2029 PARAGRAPH SEPARATOR（css-writing-modes-3 §2.2 / css-text-3 §5.2：两类
/// 控制符在 pre/pre-line 下与 `\n` 同为强制断行点，本体不可见不渲染）。normal
/// 模式的 segment break transformation（U+2028 折叠等）不在此域。
pub(crate) fn is_forced_line_break(ch: char) -> bool {
    ch == '\n' || ch == '\u{2028}' || ch == '\u{2029}'
}

/// R4398（css-text-3 §4.1.2 + §white-space-phase-1）：pre-line 语境的**换行保留式**
/// 白空格折叠——连续可折叠空白折叠为单个空格，但 `\n` 原样保留（强制断行 identity，
/// 供 `split_into_words_with_ws` 的 break_at_newline 分支切段产出空词标记）。
/// `collapse_whitespace` 会把 `\n` 折叠为普通空格（有损）——pre-line run 的断行
/// 标记在 collect 即丢失（pre-line-with-space-and-newline：run `" \n"` 折成 `" "`，
/// marker 永不产出、两行并排一行实证）。段内折叠由 split 的 break_at_newline 分支
/// 按段完成（对已折叠文本幂等）。
pub(crate) fn collapse_whitespace_keep_newlines(text: &str) -> String {
    // R5246 kill-switch：`ZW_FORCED_BREAK_LS_PS=0` 回退——PS/LS 不进强制断行类，
    // 按既有行为走 is_collapsible_ws 折叠为空格（仅 `\n` 保留 identity）。
    let ls_ps_enabled = super::runtime_flags::forced_break_ls_ps_enabled();
    let mut result = String::with_capacity(text.len());
    let mut last_was_space = false;
    for ch in text.chars() {
        if is_forced_line_break(ch) && (ch == '\n' || ls_ps_enabled) {
            result.push(ch);
            last_was_space = false;
        } else if is_collapsible_ws(ch) {
            if !last_was_space {
                result.push(' ');
                last_was_space = true;
            }
        } else {
            result.push(ch);
            last_was_space = false;
        }
    }
    result
}

/// CSS Text: U+00A0 (NO-BREAK SPACE) 是 **preserved** 且 **non-breaking**——不可折叠、
/// 不可作断行点（名如其意「no-break」）。其他 Unicode White_Space（含 U+3000 IDEOGRAPHIC
/// SPACE 等）按既有行为折叠/断行（WPT 实证：5-char 窄集合回归 css-text break-spaces/control-chars/
/// shaping-arabic 等 7 案）。
///
/// 本函数 = Rust `is_whitespace` 排除 U+00A0，用于 collapse + 断行判定。
/// 旧实现 `is_whitespace()` / `split_whitespace()` 含 U+00A0 → `&nbsp;` 被折叠为普通空格再被
/// 行首尾 trim → 仅含 `&nbsp;` 的元素塌缩为 0 行盒（`line-height-applies-to` 簇 4.75%）。
/// 字符串是否含 white-space 处理后保留的内容（任一不可折叠字符——CSS Text §3
/// collapse 后仍存在的字符：非空白字符与 U+00A0/U+3000 等保留空白）。
///
/// R5055：paint 侧「直系文本可绘制」判定旧用 `str::trim().is_empty()`——Rust `trim`
/// 按 Unicode White_Space 剔除 U+00A0 → 仅含 `&nbsp;` 的文本子被误判为空 →
/// `has_direct_paintable_text` false → 元素零渲染（driving: selection-background-color-001
/// 的 `<div>&nbsp;</div>`）。IFC/断行侧 R4034 已按 `is_collapsible_ws` 修正，本函数把
/// 同一窄集合口径接到 paint 门上。
pub fn has_preserved_content(s: &str) -> bool {
    s.chars().any(|ch| !is_collapsible_ws(ch))
}

/// GLBREAK face 判别字面（电池 FM 门 rodata 探针，`#[used]` 防链接裁除——先例
/// CHMETRIC_FACE_MARKER / CALCSIZE_FACE_MARKER）。
#[used]
static GLBREAK_FACE_MARKER: &str = "GLBREAK collapsible-gl-exclusion";

pub(crate) fn is_collapsible_ws(ch: char) -> bool {
    // R3892：CSS Text 3 §3 white space processing——可折叠白空间仅限 document white
    // space 字符（SPACE/TAB/LF/CR，及折叠阶段视为空格的其他格式字符如 U+3000 等
    // White_Space 成员）。**Cc 控制字符（VT U+000B 等）不是可折叠白空间**：须保留
    // 原字符进入字形循环，由 R644 的 Cc 可见占位框渲染（WPT control-chars-00B/C/085
    // mismatch 族：旧实现把 VT 折叠成空格 → test 与空白 ref 恒等 → mismatch 恒 fail）。
    // U+00A0 保留既有 non-break 语义（R1985）。
    // R4372（css-text-3 §3 + R4347 park 复评落地）：U+3000（ideographic space）非
    // document white space——不可折叠（chromium 实证 normal 模式下保留 advance 并在
    // 行尾悬挂，trailing-ideographic-space-017..025 族；WPT 断言「preserved」）。
    // narrow 集合 = SPACE/TAB/LF/CR（R4347 当年 −7 墙经 ruby-overhang 模型 + 度量
    // 同源四幕后新鲜 A/B 复核，见 evidence/r4371-park-reeval）。
    // GLBREAK：U+2007（FIGURE SPACE）/U+202F（NARROW NO-BREAK SPACE）为 UAX#14 GL
    // 类（LB12/LB13 两侧禁断软换行），同 U+00A0 先例出表——此前 White_Space 广集
    // 把它们当可折叠空格：分词在 GL 处开断点＋折叠吸收致断行身份消失
    // （css3-text-line-break-baspglwj-121/124 族：50ch 盒内 39a+NNBSP+30b 在
    // normal/pre-line 臂被误折，盒宽真度量现形后 2/4）。GL∩White_Space 全集 =
    // {U+00A0, U+2007, U+202F}，至此三员齐出。
    // https://drafts.csswg.org/css-text-3/#white-space
    // https://www.unicode.org/reports/tr14/#GL
    if is_cc_control_visible(ch) {
        return false;
    }
    ch.is_whitespace() && ch != '\u{00A0}' && ch != '\u{3000}' && ch != '\u{2007}' && ch != '\u{202F}'
}

/// 须渲染为可见占位（不可折叠、不可丢弃）的 Cc 控制字符——与 R644 的
/// `is_cc_control_char` 同表（排除 TAB/LF/FF/CR 这些参与折叠的 document white space）。
fn is_cc_control_visible(ch: char) -> bool {
    let cp = ch as u32;
    // 仅 TAB/LF/CR 参与折叠（CSS Text §3.1 document white space；FF U+000C 不是
    // newline 也不可折叠——WPT control-chars-00C 期望其可见）。
    ((cp <= 0x1F) || (0x7F..=0x9F).contains(&cp)) && !matches!(cp, 0x09 | 0x0A | 0x0D)
}

/// R5165（css-text-3 §5.5 line-break-details + UAX #14）：原子 inline 与相邻字符间
/// 禁断类的成员判定——「除 U+00A0 NO-BREAK SPACE 外，原子 inline 与相邻的 GL、WJ、
/// ZWJ 断行类字符之间不得有软换行机会」（U+00A0 为 web-compatibility 显式例外，
/// 其两侧断行机会保留：line-breaking-atomic-001/002 断行必须发生）。
///
/// 成员表取自 UCD `LineBreak.txt`（LineBreak-18.0.0）GL/WJ/ZWJ 三类全集：
/// GL = U+00A0（例外排除）、U+035C..0362、U+0F08、U+0F0C、U+0F12、U+0FD9..0FDA、
/// U+180E（MVS）、U+1AEB、U+1DCD、U+1DFC、U+2007、U+2011、U+202F、U+FE20、U+FE22、
/// U+FE24、U+FE26..FE27、U+FE29、U+FE2B、U+FE2D..FE2E、U+1107F、U+13430..13436、
/// U+13439..1343B、U+16FE4；WJ = U+2060、U+FEFF；ZWJ = U+200D。
/// 其中 Mn（组合标记）成员经 `estimate_char_width` 零宽路径，正常不独立贴邻原子；
/// 收全表以保 spec 完整性。U+202F/U+2007 已随 GLBREAK 出折叠集
/// （[`is_collapsible_ws`]），断行层身份全程存活——本谓词供 collect 期在
/// **原始**文本边界上调用（见
/// `InlineBlockBox::prev_char_gl`/`next_char_gl` 旁带）。
pub(crate) fn is_atomic_gl_suppressing(ch: char) -> bool {
    matches!(ch,
        '\u{035C}'..='\u{0362}'   // GL 组合双符类（Mn，零宽）
        | '\u{0F08}' | '\u{0F0C}' | '\u{0F12}' | '\u{0FD9}'..='\u{0FDA}' // 藏文 GL 标点
        | '\u{180E}'              // GL MONGOLIAN VOWEL SEPARATOR（line-breaking-atomic MVS 族）
        | '\u{1AEB}' | '\u{1DCD}' | '\u{1DFC}' // GL 组合标记
        | '\u{2007}'              // GL FIGURE SPACE（atomic-018/019）
        | '\u{2011}'              // GL NON-BREAKING HYPHEN
        | '\u{202F}'              // GL NARROW NO-BREAK SPACE（atomic-003/004）
        | '\u{200D}'              // ZWJ
        | '\u{2060}' | '\u{FEFF}' // WJ WORD JOINER / ZWNBSP（atomic-005 族）
        | '\u{FE20}' | '\u{FE22}' | '\u{FE24}' | '\u{FE26}'..='\u{FE27}' | '\u{FE29}'
        | '\u{FE2B}' | '\u{FE2D}'..='\u{FE2E}' // GL 组合半符
        | '\u{1107F}'             // GL BRAHMI NUMBER JOINER
        | '\u{13430}'..='\u{13436}' | '\u{13439}'..='\u{1343B}' // GL 圣书字连接符
        | '\u{16FE4}'             // GL 契丹小字填充符
    )
    // U+00A0 NO-BREAK SPACE 亦属 GL，但 css-text-3 §5.5 明文例外（web-compat：
    // 原子两侧断行机会保留），不在此表——误纳会把 001/002 的合法断行禁掉。
}

/// UAX14BA face 判别字面（电池 FM 门 rodata 探针，`#[used]` 防链接裁除——先例
/// GLBREAK_FACE_MARKER / CHMETRIC_FACE_MARKER）。
#[used]
static UAX14BA_FACE_MARKER: &str = "UAX14 BA break-after slice";

/// BASPGLWJ face 判别字面（电池 FM 门 rodata 探针，`#[used]` 防链接裁除——
/// 本刀扩展同表（BA 类空白分隔符系）＋collapse 臂 ZW 臂，与 slice1 判别串
/// 分立：串复用会使 b0 剥除臂 rodata 仍命中，FM 门恒真形失效）。
#[used]
static BASPGLWJ_FACE_MARKER: &str = "BASPGLWJ ba-space zw-collapse";

/// R646（css-text-3 §5.2 line-breaking + UAX #14 BA 类）：**后断类**字符之后存在
/// 软换行机会（UAX#14 LB31 默认 ÷ 在全部禁则过滤后落于 BA 之后的体现；BA 自身
/// 附着前文词尾，故断点在 BA 与后继词元之间——「断在其后」而非「断在其前」，
/// 词元以 BA 收尾即正确编码该方向）。
///
/// 成员表取自 UCD `LineBreak.txt` BA 类在本仓语料页
/// （css3-text-line-break-baspglwj-016..118 族，74 页 0/4）的覆盖全集：
/// 连字符/破折号系（U+058A ARMENIAN HYPHEN、U+2010 HYPHEN、U+2012 FIGURE DASH、
/// U+2013 EN DASH、U+2027 HYPHENATION POINT、U+2E17 OBLIQUE DOUBLE HYPHEN）、
/// danda/词分隔符系（U+0964/U+0965 DEVANAGARI DANDA、U+0F0B TIBETAN TSHEG、
/// U+1361 ETHIOPIC WORD SPACE、U+1735/1736 PHILIPPINE、U+A8CE/A8CF SAURASHTRA、
/// U+AA5D..AA5F CHAM、U+10A56/10A57 KHAROSHTHI、U+1039F UGARITIC、U+103D0
/// OLD PERSIAN、U+1091F PHOENICIAN、U+12470 CUNEIFORM、U+10100..10102 AEGEAN、
/// U+16EB..16ED RUNIC、U+2056..205E 补充标点系、U+2E19/2E2A..2E2D/2E30 补充
/// 标点系、U+0F85/0F34/0F7F/0FBE/0FBF/0FD2 TIBETAN、U+1804/1805 MONGOLIAN、
/// U+1C3B..1C3F LEPCHA、U+1C7E/1C7F OL CHIKI、U+2CFA..2CFC/2CFF COPTIC
/// OLD NUBIAN、U+A60D/A60F VAI、U+A92E/A92F KAYAH LI、U+10A50..10A55
/// KHAROSHTHI、U+007C VERTICAL LINE）。
///
/// FIXME(R646-slice2)：完整 UAX#14 pair table 集成（LB25 数值上下文 BA×NU
/// 禁断如 `2013–2014`、LB13 ×BA 前邻禁断、B2/WJ/SY 类页 016..118 之外域）
/// 另刀；本谓词只覆盖 BA 后断机会，不处理 BA 与 NU/PO 邻接的例外对。
/// baspglwj-002..015 池（BA 类空白分隔符系＋ZW）已落：空白分隔符系入本表、
/// U+200B 走 collapse 臂独立 ZW 臂（见下文成员表 BASPGLWJ 注记与
/// `collapse_split_words_with_mode`）。
/// 注意 U+2014 EM DASH 为 **B2 类**（前后机会对偶），不属本表；U+2011
/// NON-BREAKING HYPHEN 为 GL（见 [`is_atomic_gl_suppressing`]），亦不属本表。
/// https://drafts.csswg.org/css-text-3/#line-breaking
/// https://www.unicode.org/reports/tr14/#BA
pub(crate) fn is_uax14_break_after(ch: char) -> bool {
    matches!(ch,
        '\u{002D}'                          // HYPHEN-MINUS（UAX#14 HY，URL/路径按 '-' 折行）
        | '\u{058A}'                          // ARMENIAN HYPHEN
        | '\u{05BE}'                        // HEBREW PUNCTUATION MAQAF
        | '\u{007C}'                        // VERTICAL LINE
        | '\u{2010}' | '\u{2012}' | '\u{2013}' // HYPHEN / FIGURE DASH / EN DASH
        | '\u{2027}'                        // HYPHENATION POINT
        | '\u{2E17}'                        // OBLIQUE DOUBLE HYPHEN
        | '\u{0964}' | '\u{0965}'           // DEVANAGARI DANDA / DOUBLE DANDA
        | '\u{0F0B}'                        // TIBETAN MARK INTERSYLLABIC TSHEG
        | '\u{0F85}' | '\u{0F34}' | '\u{0F7F}' | '\u{0FBE}' | '\u{0FBF}' | '\u{0FD2}' // TIBETAN 标点系
        | '\u{1361}'                        // ETHIOPIC WORD SPACE
        | '\u{1735}' | '\u{1736}'           // PHILIPPINE SINGLE/DOUBLE PUNCTUATION
        | '\u{1804}' | '\u{1805}'           // MONGOLIAN COLON / FOUR DOTS
        | '\u{16EB}'..='\u{16ED}'           // RUNIC 单点/多点/十字标点
        | '\u{2056}' | '\u{2058}' | '\u{2059}' | '\u{205A}' | '\u{205B}' | '\u{205D}' | '\u{205E}' // 补充标点（三点/四点/竖四点…）
        | '\u{2E19}' | '\u{2E2A}'..='\u{2E2D}' | '\u{2E30}' // PALM BRANCH / 汉字补遗点系 / RING POINT
        | '\u{10100}'..='\u{10102}'         // AEGEAN 词分隔线/点/勾
        | '\u{1039F}' | '\u{103D0}' | '\u{1091F}' // UGARITIC / OLD PERSIAN / PHOENICIAN 词分隔
        | '\u{12470}'                       // CUNEIFORM OLD ASSYRIAN 词分隔
        | '\u{A8CE}' | '\u{A8CF}'           // SAURASHTRA DANDA / DOUBLE DANDA
        | '\u{AA5D}'..='\u{AA5F}'           // CHAM DANDA 系
        | '\u{10A50}'..='\u{10A57}'         // KHAROSHTHI 标点系（dot…double danda）
        | '\u{1C3B}'..='\u{1C3F}'           // LEPCHA 标点系
        | '\u{1C7E}' | '\u{1C7F}'           // OL CHIKI MUCAAD 系
        | '\u{2CFA}'..='\u{2CFC}' | '\u{2CFF}' // COPTIC OLD NUBIAN 问句/诗节/形态分隔
        | '\u{A60D}' | '\u{A60F}'           // VAI COMMA / QUESTION MARK
        | '\u{A92E}' | '\u{A92F}'           // KAYAH LI CWI / SHYA
        // BASPGLWJ-002-015：BA 类空白分隔符系（LineBreak.txt BA ∩ White_Space
        // 全集除 GL/ZW/ID 外）。preserved 臂（pre/pre-wrap/break-spaces）经 BA
        // 臂建立后断机会（advance 保留）；collapse 臂零扰——这些字符 step-1 即
        // 被 `split(is_collapsible_ws)` 切为词分隔符（normal/pre-line 词间机会
        // 既有）。U+2007 FIGURE SPACE 为 GL 不入（[`is_atomic_gl_suppressing`]/
        // [`is_collapsible_ws`] GLBREAK 域）；U+200B 为 ZW 不入（LB8 语义不同，
        // collapse 臂独立 ZW 臂，且 preserved 臂 BA 臂先于 R1449 弃字臂——入表
        // 会改写已通过的 002 preserved 双臂）；U+3000 为 ID 不入（R4372 保留
        // 语义）。baspglwj-003..012/014/015 共 12 页 pre-wrap/break-spaces 臂
        // 0/4→4/4。
        | '\u{1680}'                        // OGHAM SPACE MARK
        | '\u{2000}'..='\u{2006}'           // EN QUAD..SIX-PER-EM SPACE
        | '\u{2008}'..='\u{200A}'           // PUNCTUATION SPACE..HAIR SPACE
        | '\u{205F}'                        // MEDIUM MATHEMATICAL SPACE
    )
}

/// R646-slice1：UAX#14 LB13 禁则页驱动最小集——BA 后断机会的**后继为 EX 类
/// U+0021（!）**时禁断（UAX#14 LB13 `× EX`：EX 类之前即使 BA 后也无机会；
/// line-breaking-028 `X⟨BA⟩!` 1ch 盒断言不断行，r1 电池 BA flush 无禁则面
/// 致 U+1361 臂 P1→P0 揭显）。完整 LB13（CL/CP/EX/SY 全类＋可折叠空白路径
/// 断点过滤）FIXME(R646-slice2) 另刀。
/// https://www.unicode.org/reports/tr14/#LB13
pub(crate) fn is_uax14_lb13_ex(ch: char) -> bool {
    ch == '\u{0021}'
}

/// LBGRADE face 判别字面（电池 FM 门 rodata 探针，`#[used]` 防链接裁除——先例
/// UAX14BA_FACE_MARKER / BASPGLWJ_FACE_MARKER）。
#[used]
static LBGRADE_FACE_MARKER: &str = "LB grade start-forbid chars po cpm pr lang-gate";

/// k38363：line-break 档位**行首禁断**字符集——css-text-3 §5.3
/// [#line-break-property]：strict 档在 UAX14 默认禁则之上追加
/// 「conditional Japanese starters（小假名/促音/长音/半角小假名系）行首禁断」
/// 与「破折号类（WAVE DASH/片假名双连字符）行首禁断」，语言无关
///（i18ref strict 页 assert「the language being chinese makes no difference」）。
/// 成员表取自语料页 css-text-line-break-{ja,zh,de,cj}-cj-strict.html charlist
/// 全集（51）＋ hyphens-strict（2，经 [`is_lb_hyphens_char`] 单源）；loose/normal
/// 页（同字符集）期望可断＝本表仅在 strict 门生效。EAW A/F/W 门与完整 UAX14
/// pair table FIXME(k38363-B) 另刀；本谓词只做行首禁断粘合（断点机会过滤），
/// 不改 advance。
/// https://drafts.csswg.org/css-text-3/#line-break-property
pub(crate) fn is_lb_start_forbidden_strict(ch: char) -> bool {
    matches!(ch,
        // 平假名小书系＋促音っ＋拗音ゃゅょ＋小わ（UAX14 JL/J2 条件起始符）
        '\u{3041}' | '\u{3043}' | '\u{3045}' | '\u{3047}' | '\u{3049}'
        | '\u{3063}' | '\u{3083}' | '\u{3085}' | '\u{3087}' | '\u{308E}'
        | '\u{3095}' | '\u{3096}'
        // 片假名小书系＋小ヶ小ケ
        | '\u{30A1}' | '\u{30A3}' | '\u{30A5}' | '\u{30A7}' | '\u{30A9}'
        | '\u{30C3}' | '\u{30E3}' | '\u{30E5}' | '\u{30E7}' | '\u{30EE}'
        | '\u{30F5}' | '\u{30F6}'
        // 长音符号ー（strict 档行首禁）
        | '\u{30FC}'
        // KATAKANA PHONETIC EXTENSIONS 小书系（31F0..31FF 全段）
        | '\u{31F0}'..='\u{31FF}'
        // 半角片假名小书系＋半角长音
        | '\u{FF67}'..='\u{FF70}'
    ) || is_lb_hyphens_char(ch)
}

/// k38363-B：line-break 破折号类（WAVE DASH／片假名-平假名双连字符）行首禁断集
///——css-text-3 §5.3＋语料页 css-text-line-break-{ja,zh,de}-hyphens-*.html
/// charlist 全集（2）。门＝**strict 全语言**（hyphens-strict 页四语言全红）或
/// **非 CJ 任意档**（de/unknown hyphens-loose/normal 页红＝非 CJ loose/normal
/// 亦禁；ja/zh loose/normal 页绿＝CJ 放行）。
/// https://drafts.csswg.org/css-text-3/#line-break-property
pub(crate) fn is_lb_hyphens_char(ch: char) -> bool {
    matches!(ch, '\u{301C}' | '\u{30A0}')
}

/// k38363-B：line-break PO/CPM 行首禁断字符集——css-text-3 §5.3＋语料页
/// css-text-line-break-{ja,zh,de}-po-*.html / -cpm-*.html charlist 全集。
/// PO（后置标点，EAW A/F/W 子集，10）＝° ‰ ′ ″ ‵ ℃ ℉ ﹪ ％ ￠；
/// CPM（居中标点，10）＝・ ： ； ･ ‼ ⁇ ⁈ ⁉ ！ ？。
/// 禁断门＝**非 loose 或非 CJ**：ja/zh loose 放行（loose 页绿）、其余档全禁；
/// de/unknown（lang=""）任意档全禁（de-po-normal 断言「neither Japanese nor
/// Chinese」＋ unknown-po-loose 断言「language is unknown … line-break:loose
/// … NOT allow」）。
/// https://drafts.csswg.org/css-text-3/#line-break-property
pub(crate) fn is_lb_po_cpm_char(ch: char) -> bool {
    matches!(
        ch,
        // PO：DEGREE/PER MILLE/PRIME/DOUBLE PRIME/REVERSED PRIME/℃/℉/
        // SMALL PERCENT/FULLWIDTH PERCENT/FULLWIDTH CENT
        '\u{00B0}' | '\u{2030}' | '\u{2032}' | '\u{2033}' | '\u{2035}'
        | '\u{2103}' | '\u{2109}' | '\u{FE6A}' | '\u{FF05}' | '\u{FFE0}'
        // CPM：KATAKANA MIDDLE DOT/FULLWIDTH COLON/SEMICOLON/HALFWIDTH
        // MIDDLE DOT/DOUBLE EXCLAMATION/⁇/⁈/⁉/FULLWIDTH ！/？
        | '\u{30FB}' | '\u{FF1A}' | '\u{FF1B}' | '\u{FF65}' | '\u{203C}'
        | '\u{2047}' | '\u{2048}' | '\u{2049}' | '\u{FF01}' | '\u{FF1F}'
    )
}

/// k38363-B：line-break PR 行首禁断字符集——css-text-3 §5.3＋语料页
/// css-text-line-break-{ja,zh}-pr-*.html charlist 全集（8）＝± € № ﹩ ＄ ￡ ￥ ￦。
/// 禁断门＝**CJ 语言且非 loose**：ja/zh normal/strict 页红、loose 页绿；
/// de/unknown-pr 全档页绿＝非 CJ 放行（ref 放行形实证）。
/// https://drafts.csswg.org/css-text-3/#line-break-property
pub(crate) fn is_lb_pr_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{00B1}' | '\u{20AC}' | '\u{2116}' | '\u{FE69}' | '\u{FF04}' | '\u{FFE1}' | '\u{FFE5}' | '\u{FFE6}'
    )
}

/// k38363-B：内容语言 CJ 判定——HTML lang 属性主子标签（ja/zh，大小写不敏感；
/// 区域子标签 zh-Hans/ja-JP 同判）。lang 空（None 或空串）＝未知语言＝非 CJ
///（HTML spec：空 lang 显式声明「无语言」并终止继承；unknown-lang 语料页用
/// lang="" 表 unknown）。css-text-3 §5.3 语料矩阵 de 断言
///「neither Japanese nor Chinese」定界。
pub(crate) fn lang_is_cj(lang: Option<&str>) -> bool {
    lang.is_some_and(|l| {
        let primary = l.split(['-', '_']).next().unwrap_or(l);
        matches!(primary.to_ascii_lowercase().as_str(), "ja" | "zh")
    })
}

/// k38363：line-break **normal 档**行首禁断字符集（loose 放行）——
/// css-text-3 §5.3：normal 档禁断 IN（inseparable，两点/三点省略号系）与
/// iteration marks（叠字符号々〻ゝゞヽヾ）行首；loose 档放行（i18ref
/// in/iteration 族 loose 页全绿、normal/strict 页全红矩阵实证）。
/// https://drafts.csswg.org/css-text-3/#line-break-property
pub(crate) fn is_lb_start_forbidden_normal(ch: char) -> bool {
    matches!(
        ch,
        // IN 类：ONE DOT LEADER / TWO DOT LEADER / HORIZONTAL ELLIPSIS /
        // MIDLINE HORIZONTAL ELLIPSIS / PRESENTATION FORM FOR VERTICAL SIX DOT LEADER
        '\u{2024}' | '\u{2025}' | '\u{2026}' | '\u{22EF}' | '\u{FE19}'
        // iteration marks：々 〻 ゝ ゞ ヽ ヾ
        | '\u{3005}' | '\u{303B}' | '\u{309D}' | '\u{309E}' | '\u{30FD}' | '\u{30FE}'
    )
}

/// CSS word-break 行为 — 控制单词内的断行规则。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WordBreakMode {
    /// normal — 标准断行规则。
    #[default]
    Normal,
    /// break-all — 允许在任意两个字符间断行（包括非 CJK 文本）。
    BreakAll,
    /// keep-all — 禁止在 CJK 字符间断行（CJK 文本视为单词）。
    KeepAll,
}

/// 浮动排除区域 — 描述一个浮动元素占据的空间。
///
/// 浮动元素（float: left/right）会占据行内内容的一部分空间，
/// 导致文本在浮动元素周围环绕排列。
#[derive(Debug, Clone)]
pub struct FloatExclusion {
    /// 排除区域的起始 y 坐标（相对于容器内容区域顶部）。
    pub y: f32,
    /// 排除区域的高度。
    pub height: f32,
    /// 排除区域占据的宽度（px）。
    pub width: f32,
    /// R5028：排除区域左边缘 x（相对于容器内容区域左侧）。行盒 float band 模型
    ///（CSS 2.1 §9.5：行盒可用带 = 行盒 y 范围内重叠 float 的 min-right/max-left）
    /// 需要每 float 的横向位置区分「并排」与「clear 堆叠」——旧模型按方向累加宽度，
    /// clear 堆叠的右 float（50+100）被双计（floats-wrap-top-below-inline-001r
    /// line2 band 250 应 300）。
    pub x: f32,
    /// 浮动方向：true = 左浮动，false = 右浮动。
    pub is_left: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R1085：U+00A0 (NO-BREAK SPACE) 是 preserved + non-breaking，不可折叠。
    /// 旧实现 `char::is_whitespace()` 含 U+00A0 → 仅含 `&nbsp;` 的元素塌缩为 0 行盒
    ///（line-height-applies-to 簇）。本测试守此 CSS 语义。
    /// R3892：Cc 控制字符（VT/FF 等）不可折叠——CSS Text §3.1 须渲染为可见字形
    ///（WPT control-chars-00B/00C/085 mismatch 族）。
    #[test]
    fn nbsp_is_not_collapsible_ws() {
        assert!(!is_collapsible_ws('\u{00A0}'), "U+00A0 must not be collapsible");
        // 标准 CSS 白空格仍可折叠（TAB/LF/CR；FF U+000C 除外——见下）。
        for ch in [' ', '\t', '\n', '\r'] {
            assert!(is_collapsible_ws(ch), "{:?} should be collapsible", ch);
        }
        // Cc 控制字符不可折叠（须渲染为可见占位字形，R644 + control-chars mismatch 族）。
        for ch in ['\u{000B}', '\u{000C}', '\u{0085}', '\u{0001}'] {
            assert!(!is_collapsible_ws(ch), "{:?} must not be collapsible", ch);
        }
        // R4372：U+3000 不再可折叠（css-text-3：非 document white space；chromium
        // normal 模式保留 advance + 行尾悬挂实证）。
        assert!(!is_collapsible_ws('\u{3000}'), "U+3000 must not be collapsible (R4372)");
    }

    #[test]
    fn collapse_whitespace_preserves_nbsp() {
        // 单独 nbsp 不应折叠为普通空格再被行首尾 trim 掉。
        assert_eq!(collapse_whitespace("\u{00A0}"), "\u{00A0}");
        // nbsp 与普通空格混合：普通空格折叠，nbsp 保留。
        assert_eq!(collapse_whitespace("a  \u{00A0}  b"), "a \u{00A0} b");
        // 连续 nbsp 全保留（非折叠）。
        assert_eq!(collapse_whitespace("\u{00A0}\u{00A0}"), "\u{00A0}\u{00A0}");
    }

    #[test]
    fn collapse_whitespace_keep_newlines_preserves_break_identity() {
        // R4398：pre-line 的 `\n` 强制断行 identity 保留（collapse 有损版本把 `\n`
        // 折叠为普通空格，marker 永不产出）。
        assert_eq!(collapse_whitespace_keep_newlines(" \n"), " \n");
        assert_eq!(collapse_whitespace_keep_newlines("a\n\nb"), "a\n\nb");
        // 段内空白照常折叠（与 collapse_whitespace 语义一致）。
        assert_eq!(collapse_whitespace_keep_newlines("a  b"), "a b");
        assert_eq!(collapse_whitespace_keep_newlines("a \n\n  b"), "a \n\n b");
        // 交叉验证：无 `\n` 时与 collapse_whitespace 逐字节一致。
        for s in ["", " ", "a b  c", "\u{00A0}x"] {
            assert_eq!(collapse_whitespace_keep_newlines(s), collapse_whitespace(s));
        }
    }

    /// R5246：pre-line 语境 U+2028 LS / U+2029 PS 与 `\n` 同保强制断行 identity
    ///（修前走 is_collapsible_ws 被折叠为空格，断行 marker 在 collect 即丢失）。
    #[test]
    fn r5246_keep_newlines_preserves_ls_ps_identity() {
        assert_eq!(collapse_whitespace_keep_newlines("a\u{2028}b"), "a\u{2028}b");
        assert_eq!(collapse_whitespace_keep_newlines("a\u{2029}b"), "a\u{2029}b");
        assert_eq!(
            collapse_whitespace_keep_newlines(" \u{2029}\u{2028} "),
            " \u{2029}\u{2028} "
        );
        // LS/PS 邻接的可折叠空白照常折叠（强制断行类自身不折叠、不吞邻空格）。
        assert_eq!(collapse_whitespace_keep_newlines("a  \u{2028}  b"), "a \u{2028} b");
    }

    /// R5119：段断行标记 = 折叠空格 + 位置旁路（弃用 U+000B 字符哨兵）。
    /// 哨兵与真实 U+000B Cc 内容冲突：`content: "\000B"`（control-chars-00B）
    /// 被旧解析臂当段断行折叠成空格 → Cc 可见占位框永不触发。
    #[test]
    fn segment_break_marking_preserves_real_vt() {
        // 真实 VT 不是段断行：原样保留、零槽位（R644 Cc 占位框依赖原字符落 run）。
        assert_eq!(
            collapse_whitespace_mark_segment_breaks("\u{000B}"),
            ("\u{000B}".to_string(), vec![])
        );
        assert_eq!(
            collapse_whitespace_mark_segment_breaks("a\u{000B}b"),
            ("a\u{000B}b".to_string(), vec![])
        );
        // `\n` 折叠为空格 + 槽位记录（按输出串字符索引）。
        assert_eq!(
            collapse_whitespace_mark_segment_breaks("汉\n字"),
            ("汉 字".to_string(), vec![1])
        );
        // 连续 `\n` 折叠为一个槽位；`\n` 与空格序列合并。
        assert_eq!(
            collapse_whitespace_mark_segment_breaks("a\n\nb"),
            ("a b".to_string(), vec![1])
        );
        assert_eq!(
            collapse_whitespace_mark_segment_breaks("a\n b"),
            ("a b".to_string(), vec![1])
        );
        assert_eq!(
            collapse_whitespace_mark_segment_breaks("a \nb"),
            ("a b".to_string(), vec![])
        );
        // 多槽位索引不受合并空白影响（char_idx 只在推送字符时前进）。
        assert_eq!(
            collapse_whitespace_mark_segment_breaks("汉\n字\n汉"),
            ("汉 字 汉".to_string(), vec![1, 3])
        );
        // 槽位语义守恒：无槽位时输出与 collapse_whitespace 逐字节一致。
        for s in ["", " ", "a b  c", "\u{00A0}x", "a\nb"] {
            let (out, slots) = collapse_whitespace_mark_segment_breaks(s);
            if slots.is_empty() {
                assert_eq!(out, collapse_whitespace(s), "{s:?} 无槽位应等价 collapse");
            }
        }
    }

    #[test]
    fn fragment_source_recovers_ltr_logical_slice() {
        let source = TextFragmentSource {
            text: Arc::<str>::from("Aé"),
            visual_to_logical: vec![Some(0..1), Some(1..3)],
            visual_is_rtl: vec![false, false],
            visual_levels: Vec::new(),
        };
        assert_eq!(source.uniform_resolved_rtl(), Some(false));
        assert_eq!(source.logical_range(), Some(0..3));
        assert_eq!(source.logical_slice(), Some("Aé"));
    }

    #[test]
    fn fragment_source_recovers_rtl_logical_slice() {
        let source = TextFragmentSource {
            text: Arc::<str>::from("אבג"),
            visual_to_logical: vec![Some(4..6), Some(2..4), Some(0..2)],
            visual_is_rtl: vec![true, true, true],
            visual_levels: Vec::new(),
        };
        assert_eq!(source.uniform_resolved_rtl(), Some(true));
        assert_eq!(source.logical_range(), Some(0..6));
        assert_eq!(source.logical_slice(), Some("אבג"));
    }

    #[test]
    fn fragment_source_rejects_discontiguous_or_mixed_order() {
        let source = TextFragmentSource {
            text: Arc::<str>::from("abcd"),
            visual_to_logical: vec![Some(0..1), Some(3..4), Some(2..3)],
            visual_is_rtl: vec![false, true, true],
            visual_levels: Vec::new(),
        };
        assert_eq!(source.uniform_resolved_rtl(), None);
        assert_eq!(source.logical_slice(), None);
    }

    #[test]
    fn fragment_source_rejects_synthetic_or_invalid_ranges() {
        let synthetic = TextFragmentSource {
            text: Arc::<str>::from("abc"),
            visual_to_logical: vec![Some(0..1), None],
            visual_is_rtl: vec![false, false],
            visual_levels: Vec::new(),
        };
        assert_eq!(synthetic.logical_slice(), None);

        let mismatched_direction = TextFragmentSource {
            text: Arc::<str>::from("ab"),
            visual_to_logical: vec![Some(0..1), Some(1..2)],
            visual_is_rtl: vec![false],
            visual_levels: Vec::new(),
        };
        assert_eq!(mismatched_direction.uniform_resolved_rtl(), None);

        let invalid_utf8 = TextFragmentSource {
            text: Arc::<str>::from("אב"),
            visual_to_logical: vec![Some(1..2)],
            visual_is_rtl: vec![true],
            visual_levels: Vec::new(),
        };
        assert_eq!(invalid_utf8.logical_slice(), None);
    }

    /// GLBREAK：U+2007/U+202F（UAX#14 GL 类）出可折叠集——非 document white
    /// space，保留 advance 且不开断点（css3-text-line-break-baspglwj-121/124
    /// driving；U+00A0/U+3000 既有出表员回归护栏）。
    #[test]
    fn gl_class_chars_not_collapsible() {
        assert!(!is_collapsible_ws('\u{202F}')); // NARROW NO-BREAK SPACE（GL）
        assert!(!is_collapsible_ws('\u{2007}')); // FIGURE SPACE（GL）
        // 既有出表员不回归。
        assert!(!is_collapsible_ws('\u{00A0}')); // NBSP（R1985）
        assert!(!is_collapsible_ws('\u{3000}')); // ideographic space（R4372）
        // document white space 主员保持可折叠。
        assert!(is_collapsible_ws('\u{0020}'));
        assert!(is_collapsible_ws('\u{0009}'));
        assert!(is_collapsible_ws('\u{000A}'));
        assert!(is_collapsible_ws('\u{000D}'));
        // 非 GL 的普通可折叠 White_Space 成员维持原口径（本刀未动）。
        assert!(is_collapsible_ws('\u{2001}')); // EN QUAD
        assert!(is_collapsible_ws('\u{205F}')); // MEDIUM MATHEMATICAL SPACE
    }

    /// R646：UAX#14 BA 类（后断）成员判定——baspglwj 016..118 族 74 页 driving。
    /// BA 三系代表员真（连字符/danda/词分隔）；GL/WJ/B2 邻类假（不混表）；
    /// 字母数字假（无机会）。
    #[test]
    fn uax14_ba_chars_are_break_after() {
        // 连字符/破折号系。
        assert!(is_uax14_break_after('\u{058A}')); // ARMENIAN HYPHEN
        assert!(is_uax14_break_after('\u{2010}')); // HYPHEN
        assert!(is_uax14_break_after('\u{2013}')); // EN DASH
        assert!(is_uax14_break_after('\u{2027}')); // HYPHENATION POINT
        // danda / 词分隔系。
        assert!(is_uax14_break_after('\u{0964}')); // DEVANAGARI DANDA
        assert!(is_uax14_break_after('\u{1361}')); // ETHIOPIC WORD SPACE
        assert!(is_uax14_break_after('\u{10100}')); // AEGEAN WORD SEPARATOR LINE
        assert!(is_uax14_break_after('\u{007C}')); // VERTICAL LINE
        // 邻类不混表：GL（non-breaking hyphen）/ WJ / B2（em dash 前后对偶）。
        assert!(!is_uax14_break_after('\u{2011}')); // NON-BREAKING HYPHEN（GL）
        assert!(!is_uax14_break_after('\u{2060}')); // WORD JOINER（WJ）
        assert!(!is_uax14_break_after('\u{2014}')); // EM DASH（B2，FIXME slice2）
        // BASPGLWJ-002-015：BA 类空白分隔符系（preserved 臂后断机会）。
        assert!(is_uax14_break_after('\u{2002}')); // EN SPACE
        assert!(is_uax14_break_after('\u{2006}')); // SIX-PER-EM SPACE
        assert!(is_uax14_break_after('\u{200A}')); // HAIR SPACE
        assert!(is_uax14_break_after('\u{1680}')); // OGHAM SPACE MARK
        assert!(is_uax14_break_after('\u{205F}')); // MEDIUM MATHEMATICAL SPACE
        // 空白分隔符邻类不混表：GL（2007）/ ZW（200B，collapse 臂 LB8）/ ID
        //（3000，R4372）/ document white space（U+0020 SP 类，词分隔既有）。
        assert!(!is_uax14_break_after('\u{2007}')); // FIGURE SPACE（GL）
        assert!(!is_uax14_break_after('\u{200B}')); // ZERO WIDTH SPACE（ZW）
        assert!(!is_uax14_break_after('\u{3000}')); // IDEOGRAPHIC SPACE（ID）
        // 普通词字符无 BA 机会。
        assert!(!is_uax14_break_after('a'));
        assert!(!is_uax14_break_after('0'));
        assert!(!is_uax14_break_after(' '));
    }

    /// R646-slice1：UAX#14 LB13 禁则页驱动最小集——BA 后继为 EX 类 U+0021（!）
    /// 时 BA 后断机会禁断（line-breaking-028 `X⟨BA⟩!` 1ch 盒断言 `offsetHeight
    /// <= 35` 不断行；b0 电池 P1→P0 揭显，BA flush 无禁则面致 U+1361 臂翻面）。
    /// 完整 LB13（CL/CP/EX/SY 全类＋可折叠空白路径断点过滤）FIXME slice2 另刀。
    #[test]
    fn uax14_lb13_ex_forbidden_after_ba() {
        // EX 类主员真（BA flush 禁断判定的正员）。
        assert!(is_uax14_lb13_ex('!'));
        assert!(is_uax14_lb13_ex('\u{0021}'));
        // 非 EX 员假（74 页 `39a+BA+30b` 后继字母不受扰；BA 自身不互斥）。
        assert!(!is_uax14_lb13_ex('b'));
        assert!(!is_uax14_lb13_ex('\u{1361}'));
        assert!(!is_uax14_lb13_ex(' '));
    }
}
