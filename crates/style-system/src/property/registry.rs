//! 属性注册表，提供初始值和继承性查询。

use super::types::*;

/// 属性注册表，提供初始值和继承性查询。
///
/// 使用 match 语句实现属性名到初始值和继承性的映射。
pub struct PropertyRegistry;

impl PropertyRegistry {
    /// 获取指定属性的初始值。
    ///
    /// 返回 `None` 表示未知属性。
    pub fn initial_value(property: &str) -> Option<PropertyValue> {
        use PropertyValue::*;
        match property {
            // 盒模型
            "display" => Some(Display(DisplayValue::Inline)),
            "position" => Some(Position(PositionValue::Static)),
            "float" => Some(Float(zero_css_parser::values::FloatValue::None)),
            "clear" => Some(Clear(zero_css_parser::values::ClearValue::None)),
            "list-style-type" => Some(ListStyleType(zero_css_parser::values::ListStyleTypeValue::Disc)),
            "list-style-position" => Some(ListStylePosition(
                zero_css_parser::values::ListStylePositionValue::Outside,
            )),
            "list-style-image" => Some(ListStyleImage(ListStyleImageComputedValue::None)),
            // CSS §10.2/§10.5：width/height 初始值 = auto（非 0）。须与 `ComputedStyle::default()`
            // 一致——生产路径 `apply_initial_value` 读 default（Auto），若本表返回 Px(0.0) 会与
            // default 漂移；width:initial / all:initial 若改走本表会得 0px 短路布局。R2637 纠偏。
            "width" | "height" => Some(Length(LengthValue::Auto)),
            // CSS Box / Flexbox §4.5/§6.6：min-width/min-height 初始值 = auto（flex/grid item
            // 表示「基于内容的自动最小尺寸」）。Px(0.0) 会短路 taffy 内容下限使 item 可缩至 0
            // （见 default_impl.rs R428-R437 注释）。须与 default 一致。R2637 纠偏。
            "min-width" | "min-height" => Some(Length(LengthValue::Auto)),
            "max-width" | "max-height" => Some(Length(LengthValue::Px(f64::INFINITY))),
            // css-logical-1 §4：逻辑 sizing 属性 initial 值随物理映射槽——inline-size→
            // width、block-size→height（auto）；min- 族 auto；max- 族 +inf。k188 支持
            // 性注册面（CSS.supports 前置门）与 initial 表解耦缺口勘形——known_properties
            // 完整性交叉验证（test_initial_value_completeness）要求注册面全覆盖。
            "inline-size" | "block-size" | "min-inline-size" | "min-block-size" => Some(Length(LengthValue::Auto)),
            "max-inline-size" | "max-block-size" => Some(Length(LengthValue::Px(f64::INFINITY))),
            "margin-top" | "margin-right" | "margin-bottom" | "margin-left" => Some(Length(LengthValue::Px(0.0))),
            "padding-top" | "padding-right" | "padding-bottom" | "padding-left" => Some(Length(LengthValue::Px(0.0))),
            "box-sizing" => Some(BoxSizing(BoxSizingValue::ContentBox)),

            // 边框 — border-width 初始值 = medium（CSS §8.5.1），ZeroWeb 取 3px。
            "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width" => {
                Some(Length(LengthValue::Px(3.0)))
            }
            // border-color 初始值 = currentColor（CSS §8.5.1），paint 时解析为元素计算 color。
            "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color" => {
                Some(Color(ColorValue::CurrentColor))
            }
            "border-top-style" | "border-right-style" | "border-bottom-style" | "border-left-style" => {
                Some(BorderStyle(BorderStyleValue::None))
            }
            "border-top-left-radius"
            | "border-top-right-radius"
            | "border-bottom-right-radius"
            | "border-bottom-left-radius" => Some(Length(LengthValue::Px(0.0))),

            // Outline — outline-width 初始 = medium(3px)（CSS UI，与 border-width 同）；
            // outline-offset 初始 = 0。outline-style 初始 none 抑制绘制。
            "outline-width" => Some(Length(LengthValue::Px(3.0))),
            "outline-offset" => Some(Length(LengthValue::Px(0.0))),
            "outline-style" => Some(OutlineStyle(OutlineStyleValue::None)),
            // outline-color 初始 = currentColor（invert 无浏览器支持回落 currentColor，CSSWG #9199）。
            "outline-color" => Some(Color(ColorValue::CurrentColor)),

            // 颜色和背景
            "color" | "fill" => Some(Color(ColorValue::Rgba(0, 0, 0, 255))),
            "stroke-color" => Some(Color(ColorValue::Transparent)),
            "background-color" => Some(Color(ColorValue::Transparent)),
            // color-scheme 初始 = normal → light（dark=false）。CSS Color Adjust。
            "color-scheme" => Some(ColorScheme(false)),
            "opacity" => Some(Number(1.0)),
            "visibility" => Some(Visibility(VisibilityValue::Visible)),
            "content-visibility" => Some(ContentVisibility(ContentVisibilityValue::Visible)),

            // 字体
            // 刀 O：`font` 简写注册对应项——初值无独立标量（值空间 = 长手组合，
            // 重置/拷贝语义在 apply_initial_value/inherit_property 的 `font` 委托
            // 臂，展开清单 13 槽），占位 OptionalString(None) 仅满足注册表完整性
            // 钉测（css-fonts-4 §font-prop）。
            "font" => Some(OptionalString(None)),
            "font-family" => Some(StringList(vec![])),
            "font-size" => Some(Length(LengthValue::Px(16.0))),
            "font-weight" => Some(FontWeight(FontWeightValue::Normal)),
            "font-style" => Some(FontStyle(FontStyleValue::Normal)),
            "line-height" => Some(LineHeight(LineHeightValue::Normal)),
            "font-size-adjust" => Some(FontSizeAdjust(FontSizeAdjustValue::None)),
            "font-feature-settings" => Some(FontFeatureSettings(FontFeatureSettingsValue::Normal)),
            "font-variation-settings" => Some(FontVariationSettings(FontVariationSettingsValue::Normal)),
            "font-variant-ligatures" => Some(FontVariantLigatures(FontVariantLigaturesValue::default())),
            "font-kerning" => Some(FontKerning(FontKerningValue::Auto)),
            // 刀 optical（css-fonts-4 §font-optical-sizing-prop）：initial = auto。
            "font-optical-sizing" => Some(FontOpticalSizing(FontOpticalSizingValue::Auto)),
            "font-synthesis"
            | "font-synthesis-weight"
            | "font-synthesis-style"
            | "font-synthesis-small-caps"
            | "font-synthesis-position" => Some(FontSynthesis(FontSynthesisValue::default())),

            // 文本
            "text-align" => Some(TextAlign(TextAlignValue::Start)),
            "text-decoration" => Some(TextDecoration(TextDecorationValue::None)),
            "text-decoration-line" => Some(TextDecorationLine(TextDecorationLineValue::NONE)),
            "text-decoration-color" => Some(TextDecorationColor(ColorValue::CurrentColor)),
            "text-decoration-style" => Some(TextDecorationStyle(TextDecorationStyleValue::Solid)),
            "text-decoration-thickness" => Some(TextDecorationThickness(TextDecorationThicknessValue::Auto)),
            "text-decoration-inset" => Some(TextDecorationInset(zero_css_parser::values::TextDecorationInsetValue {
                start: LengthValue::Px(0.0),
                end: LengthValue::Px(0.0),
            })),
            // CSS Text Decoration 4 §2.5：text-underline-offset 继承。
            "text-underline-offset" => Some(TextUnderlineOffset(
                zero_css_parser::values::TextUnderlineOffsetValue::Auto,
            )),
            // CSS Text Decoration 4 #text-decoration-skip-spaces-property：不继承。R5204。
            "text-decoration-skip-spaces" => Some(TextDecorationSkipSpaces(
                zero_css_parser::values::TextDecorationSkipSpacesValue::None,
            )),
            // CSS Text Decoration 3 §3.1/§3.2：emphasis-style 与 position 均继承。
            "text-emphasis-style" => Some(TextEmphasisStyle(TextEmphasisStyleValue::None)),
            "text-emphasis-position" => Some(TextEmphasisPosition(TextEmphasisPositionValue::OverRight)),
            // CSS Ruby 1 §ruby-position：继承，默认 over。
            "ruby-position" => Some(RubyPosition(RubyPositionValue::Over)),
            // CSS Text Decoration 3 §3.3：text-emphasis-color 继承，默认 currentColor。R2523。
            "text-emphasis-color" => Some(TextEmphasisColor(ColorValue::CurrentColor)),
            "text-transform" => Some(TextTransform(TextTransformValue::None)),
            "letter-spacing" | "word-spacing" => Some(Length(LengthValue::Px(0.0))),
            "white-space" => Some(WhiteSpace(WhiteSpaceValue::Normal)),
            // 刀 k38365：white-space 三长手初值（css-text-4 §white-space-collapse/
            // §text-wrap-mode/§white-space-trim——collapse/wrap 初值即默认分量
            // collapse/wrap，trim 初值 none）。
            // https://drafts.csswg.org/css-text-4/#white-space-collapse
            "white-space-collapse" => Some(WhiteSpaceCollapse(WhiteSpaceCollapseValue::Collapse)),
            "text-wrap-mode" => Some(TextWrapMode(TextWrapModeValue::Wrap)),
            // 刀 k38371：text-wrap-style 初值 auto（css-text-4 §text-wrap-style
            // Initial: auto——生产重置走 apply_initial_value 复位臂）。
            // https://drafts.csswg.org/css-text-4/#text-wrap-style
            "text-wrap-style" => Some(TextWrapStyle(TextWrapStyleValue::Auto)),
            "white-space-trim" => Some(WhiteSpaceTrim(WhiteSpaceTrimValue::default())),
            "text-overflow" => Some(TextOverflow(TextOverflowValue::Clip)),
            "transform-box" => Some(TransformBox(TransformBoxValue::ViewBox)),
            "stroke-width" => Some(StrokeWidth(LengthValue::Px(1.0))),
            // SVG 几何/描边族初始值（css-svg-2 §geometry：<length-percentage>
            // 位初始 0；fill-stroke stroke-dasharray 初始 none、stroke-dashoffset
            // 初始 0——RANDOM3a 刀注册面配对）。
            "cx" | "cy" | "r" | "rx" | "ry" | "x" | "y" | "stroke-dashoffset" => Some(Length(LengthValue::Px(0.0))),
            "stroke-dasharray" => Some(StrokeDashArray(StrokeDashArrayComputedValue::None)),
            // css-masking-1 §the-clip-rule：初值 nonzero、inherited（CLR 刀
            // f654c2673 注册面漏更 initial_value 映射——completeness 钉修复）。
            "clip-rule" => Some(ClipRule(ClipRuleComputedValue::Nonzero)),
            "vertical-align" => Some(VerticalAlign(VerticalAlignValue::Baseline)),
            "word-break" => Some(WordBreak(WordBreakValue::Normal)),
            // CSS Text 3/4 断字族（wptfyi-css 刀 TEXT-INTERP，2026-11-22）：
            // line-break 初值 auto（css-text-3 §5.3，注册面补全——field/
            // parse/gCS 串化站在库，唯注册两表缺，completeness 同 f654c2673
            // clip-rule 先例）；text-justify/hyphenate-limit-chars/
            // hyphenate-character 初值 auto（css-text-4 §6/§5.4/§5.5）。
            "line-break" => Some(LineBreak(LineBreakValue::Auto)),
            // 刀 k38373：D2 三新属性初值（页 oracle initial 断言——wrap-inside
            // auto 不继承、hanging-punctuation none 继承、text-fit none 继承）。
            "wrap-inside" => Some(WrapInside(WrapInsideValue::Auto)),
            "hanging-punctuation" => Some(HangingPunctuation(HangingPunctuationValue::None)),
            "text-fit" => Some(TextFit(TextFitValue::NONE)),
            "text-justify" => Some(TextJustify(TextJustifyValue::Auto)),
            "hyphenate-limit-chars" => Some(HyphenateLimitChars(HyphenateLimitCharsValue::Auto)),
            "hyphenate-character" => Some(HyphenateCharacter(HyphenateCharacterValue::Auto)),
            "text-autospace" => Some(TextAutospace(TextAutospaceValue::normal())),
            // css-text-4 §8 text-autospace-size 初值 0.125（k38368 页 oracle
            // `initial`→`"0.125"`；0.125em＝自动间距缺省步长）。
            "text-autospace-size" => Some(TextAutospaceSize(TextAutospaceSizeValue::default())),
            // css-text-4 §9.3/§9.4 text-spacing 族初值 normal（k38370 页 oracle
            // `initial`→`"normal"`；简写状态由双长手槽表达，本表 registry
            // completeness 面——生产重置走 apply_initial_value 双槽臂）。
            "text-spacing" => Some(TextSpacing(TextSpacingShorthandValue {
                trim: TextSpacingTrimValue::Normal,
                autospace: TextAutospaceValue::normal(),
            })),
            "text-spacing-trim" => Some(TextSpacingTrim(TextSpacingTrimValue::Normal)),
            "text-indent" => Some(TextIndent(TextIndentValue::default())),
            "table-layout" => Some(TableLayout(TableLayoutValue::Auto)),
            "caption-side" => Some(CaptionSide(CaptionSideValue::Top)),
            "border-collapse" => Some(BorderCollapse(BorderCollapseValue::Separate)),
            "empty-cells" => Some(EmptyCells(EmptyCellsComputedValue::Show)),
            "border-spacing" => Some(BorderSpacing(BorderSpacingComputedValue {
                horizontal: 0.0,
                vertical: 0.0,
            })),
            "resize" => Some(Resize(ResizeValue::None)),

            // Writing Mode
            "writing-mode" => Some(WritingMode(WritingModeValue::HorizontalTb)),

            // Flexbox
            "flex-direction" => Some(FlexDirection(FlexDirectionValue::Row)),
            "flex-wrap" => Some(FlexWrap(FlexWrapValue::Nowrap)),
            // k38414（css-flexbox-2 §6.1）：flex-line-count <integer [1,∞]>，initial 1
            "flex-line-count" => Some(Number(1.0)),
            "justify-content" => Some(Alignment(AlignmentValue::FlexStart)),
            "align-items" => Some(Alignment(AlignmentValue::Stretch)),
            "align-self" => Some(Alignment(AlignmentValue::Auto)),
            "justify-items" => Some(JustifyItems(JustifyItemsValue::Normal)),
            "justify-self" => Some(JustifySelf(JustifySelfValue::Auto)),
            "align-content" => Some(AlignContent(AlignContentValue::Normal)),
            "flex-grow" => Some(Number(0.0)),
            "flex-shrink" => Some(Number(1.0)),
            "flex-basis" => Some(FlexBasis(FlexBasisValue::Auto)),
            "gap" => Some(Length(LengthValue::Px(0.0))),
            // CSS Box Alignment：column-gap 初始值 = normal（非 0）。须与 ComputedStyle::default()
            // 一致（default R1040 用 Auto：multicol 解析 1em、flex/grid 解析 0）。Px(0.0) 会使
            // multicol 列间距错为 0。R2637 第 11 vein 全扫纠偏。
            "column-gap" => Some(Length(LengthValue::Auto)),
            "row-gap" => Some(Length(LengthValue::Px(0.0))),
            "order" => Some(Integer(0)),
            // css-math-3 §math-depth：Initial auto-add（父链基 0 求值＝0；计算值
            // 存 ComputedStyle::math_depth i32 槽，本表供 initial/unset 复位与
            // @property 兜底）。
            // <https://drafts.csswg.org/css-math-3/#propdef-math-depth>
            "math-depth" => Some(Integer(0)),
            // CSS Math 4 §math-style：initial normal（MathML UA 规则给 compact）。
            "math-style" => Some(OptionalString(Some("normal".to_string()))),

            // css-view-transitions-1 §view-transition-name-prop：Initial none
            //（Inherited: no——is_inherited 表不收录）。view_transition_name
            // String 槽存 'none' 字面态或求值后 ident 串，本表供 initial/unset
            // 复位与 @property 兜底。
            // <https://drafts.csswg.org/css-view-transitions/#view-transition-name-prop>
            "view-transition-name" => Some(OptionalString(Some("none".to_string()))),

            // css-fonts-4 §font-palette-prop：Initial normal（Inherited: yes——
            // is_inherited 表收录）。font_palette String 槽存 'normal' 字面态、
            // keyword、--dashed-ident 或 palette-mix 原文（calc 折叠后），本表
            // 供 initial/unset 复位与 @property 兜底。
            // <https://drafts.csswg.org/css-fonts-4/#font-palette-prop>
            "font-palette" => Some(OptionalString(Some("normal".to_string()))),

            // css-scroll-animations-1 §animation-timeline：Initial auto
            //（Inherited: no——is_inherited 表不收录，与 font-palette 反向、
            // 与 view-transition-name 同向）。animation_timeline String 槽存
            // 'auto' 字面态、keyword、--dashed-ident 或 scroll()/view()
            // 原文（长度叶直接求值后），本表供 initial/unset 复位与
            // @property 兜底。
            // <https://drafts.csswg.org/css-scroll-animations-1/#animation-timeline>
            "animation-timeline" => Some(OptionalString(Some("auto".to_string()))),
            // css-scroll-animations-1 滚动/视图时间线属性（scroll/view timeline）
            "scroll-timeline-name" | "view-timeline-name" => Some(OptionalString(Some("none".to_string()))),
            "scroll-timeline-axis" | "view-timeline-axis" => Some(OptionalString(Some("block".to_string()))),
            "view-timeline-inset" => Some(OptionalString(Some("auto".to_string()))),
            "timeline-scope" => Some(OptionalString(Some("none".to_string()))),

            // 定位
            // CSS 2.1 §9.3.2: top/right/bottom/left 的初始值为 auto，不是 0px
            "top" | "right" | "bottom" | "left" => Some(Length(LengthValue::Auto)),
            "z-index" => Some(ZIndex(ZIndexValue::Auto)),

            // Overflow
            "overflow-x" | "overflow-y" => Some(Overflow(OverflowValue::Visible)),
            // CSS Overflow 3 §3 初值 = padding-box / 0。
            "overflow-clip-margin" => Some(OverflowClipMargin(OverflowClipMarginValue {
                box_kind: OverflowClipMarginBox::PaddingBox,
                length: LengthValue::Px(0.0),
            })),

            // Aspect Ratio
            "aspect-ratio" => Some(Number(f64::NAN)), // NaN 表示 auto

            // Cursor
            "cursor" => Some(Cursor(CursorValue::Auto)),

            // Transitions
            "transition-property" => Some(StringList(vec![])),
            "transition-duration" | "transition-delay" => Some(Number(0.0)),
            "transition-timing-function" => Some(TimingFunctionList(vec![])),
            // https://drafts.csswg.org/css-transitions-2/#transition-behavior-property
            // 初始值 normal，列表与 transition-property 逐位对齐
            "transition-behavior" => Some(StringList(vec![])),

            // Animations
            "animation-name" => Some(StringList(vec![])),
            "animation-duration" | "animation-delay" => Some(Number(0.0)),
            "animation-timing-function" => Some(TimingFunctionList(vec![])),
            "animation-iteration-count" => Some(OptionalNumberList(vec![])),
            "animation-direction" => Some(AnimationDirectionList(vec![])),
            "animation-fill-mode" => Some(AnimationFillModeList(vec![])),
            "animation-play-state" => Some(AnimationPlayStateList(vec![])),
            // css-animations-2 §animation-composition：初始值 replace（列表
            // 空 ⇒ computed 臂回落 "replace" 缺省，与兄弟列表属性同约定）
            // https://drafts.csswg.org/css-animations-2/#animation-composition
            "animation-composition" => Some(AnimationCompositionList(vec![])),
            // css-scroll-animations-1 §animation-range-start/end：初始值
            // normal（列表空 ⇒ computed 臂回落 "normal"，同上约定）
            // https://drafts.csswg.org/css-scroll-animations-1/#view-timelines-ranges
            "animation-range-start" | "animation-range-end" => Some(StringList(vec![])),
            "timeline-trigger-active-range-start"
            | "timeline-trigger-active-range-end"
            | "timeline-trigger-activation-range-start"
            | "timeline-trigger-activation-range-end" => Some(StringList(vec![])),
            // css-animations-2 §animation-trigger/§timeline-trigger：列表初值
            // 依次 none/auto/none/none（列表空 ⇒ gCS 臂回落对应缺省）。
            "timeline-trigger-name" | "timeline-trigger-source" | "trigger-scope" | "animation-trigger" => {
                Some(StringList(vec![]))
            }

            // Grid
            "grid-template-columns" | "grid-template-rows" => Some(OptionalString(None)),
            "grid-auto-flow" => Some(GridAutoFlow(GridAutoFlowValue::Row)),
            "grid-column-start" | "grid-column-end" | "grid-row-start" | "grid-row-end" => {
                Some(GridLine(GridLineValue::Auto))
            }
            "grid-auto-rows" | "grid-auto-columns" => Some(OptionalString(None)),
            "grid-template-areas" => Some(OptionalString(None)),
            // CSS Grid Lanes 属性族（刀 GRID-LANES-REGISTER）：字符串域，
            // None 即初始（direction column / pack normal / tolerance normal）。
            "grid-lanes-direction" | "grid-lanes-pack" | "fit-tolerance" | "flow-tolerance" => {
                Some(OptionalString(None))
            }

            // Transform
            "transform" => Some(Transform(zero_css_parser::values::TransformValue::None)),
            // 独立变换三属性（css-transforms-2 §individual-transforms）：初始 none。
            // PropertyValue 无独立变体，借用 Transform(None) 表义（duration 族借
            // Number(0.0) 同型先例）；真实重置在 apply_initial_value
            //（individual_* 字段置 None）。known_properties 白名单接入随
            // CSS.supports 门修复（js_dom_bridge decl_supported 前置）。
            "rotate" | "translate" | "scale" => Some(Transform(zero_css_parser::values::TransformValue::None)),
            // CSS Motion Path offset 簇（css-motion-1，非继承；wptfyi-css offset-* 刀）：
            // 借 Transform(None) 表义同 individual 先例，真实重置在 apply_initial_value
            //（offset_path/distance/rotate/anchor/position 字段落 spec 初始
            // none/0/auto/auto/normal）。
            "offset-path" | "offset-distance" | "offset-rotate" | "offset-anchor" | "offset-position" => {
                Some(Transform(zero_css_parser::values::TransformValue::None))
            }
            // offset 简写（css-motion-1 §offset；刀 MOTION-1 supports 通道）——
            // 借形同簇，展开 apply 臂在 apply_advanced "offset"。
            "offset" => Some(Transform(zero_css_parser::values::TransformValue::None)),
            "transform-origin" => Some(Length(LengthValue::Percentage(50.0))),
            "perspective" => Some(Length(LengthValue::Px(0.0))),
            "perspective-origin" => Some(Length(LengthValue::Percentage(50.0))),
            "transform-style" => Some(TransformStyle(TransformStyleValue::Flat)),
            "backface-visibility" => Some(BackfaceVisibility(BackfaceVisibilityValue::Visible)),

            // Scroll Snap
            "scroll-snap-type" => {
                let default_sst = crate::property::ScrollSnapType {
                    strictness: crate::property::ScrollSnapStrictness::None,
                    axis: zero_css_parser::values::ScrollSnapAxis::Both,
                };
                Some(ScrollSnapType(default_sst))
            }
            "scroll-snap-align" => Some(ScrollSnapAlign(crate::property::ScrollSnapAlign::None)),
            "scroll-snap-stop" => Some(ScrollSnapStop(crate::property::ScrollSnapStop::Normal)),
            "scroll-margin-top" | "scroll-margin-right" | "scroll-margin-bottom" | "scroll-margin-left" => {
                Some(Number(0.0))
            }
            "scroll-padding-top" | "scroll-padding-right" | "scroll-padding-bottom" | "scroll-padding-left" => {
                Some(ScrollPadding(crate::property::ScrollPadding::Auto))
            }

            // Container Query
            "container-type" => Some(ContainerType(crate::property::ContainerType::Normal)),
            "container-name" => Some(ContainerName(None)),

            // Counters / Content / Quotes
            "counter-reset" => Some(CounterReset(vec![])),
            "counter-increment" => Some(CounterIncrement(vec![])),
            "counter-set" => Some(CounterSet(vec![])),
            "content" => Some(Content(ContentComputedValue::Normal)),
            "quotes" => Some(Quotes(QuotesComputedValue::Auto)),

            // Page Break
            "page-break-before" | "page-break-after" | "page-break-inside" => Some(PageBreak(PageBreakValue::Auto)),

            // 其他
            "box-decoration-break" => Some(BoxDecorationBreak(BoxDecorationBreakValue::Slice)),
            "image-rendering" => Some(ImageRendering(ImageRenderingValue::Auto)),
            "isolation" => Some(Isolation(IsolationValue::Auto)),
            "overlay" => Some(Overlay(OverlayValue::None)),

            // Break
            "break-inside" => Some(BreakInside(BreakInsideValue::Auto)),
            "break-before" => Some(BreakBefore(BreakValue::Auto)),
            "break-after" => Some(BreakAfter(BreakValue::Auto)),

            // Column Rule
            // 简写初始值 = medium none currentcolor（CSS Multicol §6.2）；无聚合
            // PropertyValue 变体，返回首子属性初始形（gap 简写臂同款先例）。
            // css-gaps-1 列表模型：纯值 = 单段列表（width `<line-width-list>`、
            // style `<line-style-list>`）。
            "column-rule" => Some(ColumnRuleWidth(vec![zero_css_parser::values::RuleWidthSegment::Plain(
                zero_css_parser::values::ColumnRuleWidthValue::Medium,
            )])),
            "column-rule-width" => Some(ColumnRuleWidth(vec![zero_css_parser::values::RuleWidthSegment::Plain(
                zero_css_parser::values::ColumnRuleWidthValue::Medium,
            )])),
            // css-gaps-1 §column-row-rule-width：row-rule-width 初值 medium 同 column。
            "row-rule-width" => Some(RowRuleWidth(vec![zero_css_parser::values::RuleWidthSegment::Plain(
                zero_css_parser::values::ColumnRuleWidthValue::Medium,
            )])),
            // css-gaps-1 简写族：rule-width 同值双写 row/column（展开臂同款先例）。
            "rule-width" => Some(RowRuleWidth(vec![zero_css_parser::values::RuleWidthSegment::Plain(
                zero_css_parser::values::ColumnRuleWidthValue::Medium,
            )])),
            "column-rule-style" => Some(ColumnRuleStyle(vec![zero_css_parser::values::RuleStyleSegment::Plain(
                zero_css_parser::values::ColumnRuleStyleValue::None,
            )])),
            // css-gaps-1 §column-row-rule-style：row-rule-style 初值 none 同 column。
            "row-rule-style" => Some(RowRuleStyle(vec![zero_css_parser::values::RuleStyleSegment::Plain(
                zero_css_parser::values::ColumnRuleStyleValue::None,
            )])),
            // css-gaps-1 简写族：rule-style 同值双写 row/column。
            "rule-style" => Some(RowRuleStyle(vec![zero_css_parser::values::RuleStyleSegment::Plain(
                zero_css_parser::values::ColumnRuleStyleValue::None,
            )])),
            // 简写 initial_value 臂：返回首子属性初始形（column-rule 臂同款先例）。
            "row-rule" => Some(RowRuleWidth(vec![zero_css_parser::values::RuleWidthSegment::Plain(
                zero_css_parser::values::ColumnRuleWidthValue::Medium,
            )])),
            "rule" => Some(ColumnRuleWidth(vec![zero_css_parser::values::RuleWidthSegment::Plain(
                zero_css_parser::values::ColumnRuleWidthValue::Medium,
            )])),

            // Interaction / Performance Hint
            "overscroll-behavior-x" | "overscroll-behavior-y" => {
                Some(OverscrollBehavior(OverscrollBehaviorValue::Auto))
            }
            // CSSOM View §scroll-behavior：initial auto（不是继承属性）。
            "scroll-behavior" => Some(OptionalString(Some("auto".to_string()))),
            "touch-action" => Some(TouchAction(TouchActionValue::Auto)),
            "user-select" => Some(UserSelect(UserSelectValue::Auto)),
            "will-change" => Some(WillChange(Vec::new())),
            "pointer-events" => Some(PointerEvents(PointerEventsValue::Auto)),

            // Text (新属性)
            "overflow-wrap" => Some(OverflowWrap(OverflowWrapValue::Normal)),
            // 刀 k38373：word-wrap＝overflow-wrap 别名（CSS Text 3 §6.2 legacy
            // name）——同槽 OverflowWrap 共享 initial/继承/gCS 通道零新槽。
            "word-wrap" => Some(OverflowWrap(OverflowWrapValue::Normal)),
            // 刀 k38373：text-align-all 初值 start（css-text-4 §text-align-all-
            // property Inherited: yes initial: start；复用 TextAlignValue 存形
            // ——值域 spec 差（无 justify-all）validate overaccept FIXME 挂账）。
            "text-align-all" => Some(TextAlignAll(TextAlignValue::Start)),
            "text-align-last" => Some(TextAlignLast(TextAlignLastValue::Auto)),
            "text-group-align" => Some(TextGroupAlign(TextGroupAlignValue::None)),
            "font-variant-numeric" => Some(FontVariantNumeric(FontVariantNumericValue::Normal)),
            "font-variant-caps" => Some(FontVariantCaps(FontVariantCapsValue::Normal)),
            "font-variant-east-asian" => Some(FontVariantEastAsian(FontVariantEastAsianValue::Normal)),
            "font-variant-position" => Some(FontVariantPosition(FontVariantPositionValue::Normal)),
            "font-variant-alternates" => Some(FontVariantAlternates(FontVariantAlternatesValue::Normal)),
            "font-stretch" => Some(Length(LengthValue::Percentage(100.0))),
            // css-fonts-4 §font-width-prop：font-width 为 font-stretch 的新名
            //（同一属性同 computed 值），font-stretch 为 legacy alias——注册保持
            // CSS.supports/decl_supported 通道可用；级联槽位经 canonical_property_name
            // 并入 font-stretch（别名不独立占槽，继承填充循环跳过别名）。
            "font-width" => Some(Length(LengthValue::Percentage(100.0))),

            // Writing Direction / Tab
            "direction" => Some(Direction(DirectionValue::Ltr)),
            "unicode-bidi" => Some(UnicodeBidi(UnicodeBidiValue::Normal)),
            "tab-size" => Some(TabSize(TabSizeValue::Number(8.0))),

            // Columns
            "columns" => Some(ColumnCount(ColumnCountComputedValue::Auto)),
            "column-count" => Some(ColumnCount(ColumnCountComputedValue::Auto)),
            "column-width" => Some(ColumnWidth(ColumnWidthComputedValue::Auto)),
            "column-fill" => Some(ColumnFill(ColumnFillComputedValue::Balance)),
            // column-height/column-wrap（css-multicol-2）初始均为 auto。
            "column-height" => Some(ColumnHeight(ColumnHeightComputedValue::Auto)),
            "column-wrap" => Some(ColumnWrap(ColumnWrapComputedValue::Auto)),
            "column-span" => Some(ColumnSpan(ColumnSpanComputedValue::None)),

            // Object Fit / Filter
            "object-fit" => Some(ObjectFit(ObjectFitComputedValue::Fill)),
            // object-position 默认 50% 50%（Center），CSS Images §3。
            "object-position" => Some(ObjectPosition(BackgroundPositionComputedValue::Center)),
            "filter" => Some(Filter(Vec::new())),
            // backdrop-filter 初始 = none（空表，Filter Effects-2）；与
            // ComputedStyle::default()（backdrop_filter = Vec::new()）一致。
            "backdrop-filter" => Some(Filter(Vec::new())),

            // Column Rule Color — CSS Multi-column §4.3：初始 = currentColor（与 border-color 同）。
            // css-gaps-1 列表模型：纯色 = 单段列表；row-rule-color 同族同初值。
            "column-rule-color" => Some(ColumnRuleColor(vec![zero_css_parser::values::RuleColorSegment::Plain(
                ColorValue::CurrentColor,
            )])),
            "row-rule-color" => Some(RowRuleColor(vec![zero_css_parser::values::RuleColorSegment::Plain(
                ColorValue::CurrentColor,
            )])),
            // 简写初始值 = 双子属性初值（无聚合变体，返回首子属性初始形，
            // column-rule 简写臂同款先例）。
            "rule-color" => Some(RowRuleColor(vec![zero_css_parser::values::RuleColorSegment::Plain(
                ColorValue::CurrentColor,
            )])),

            // Rule Inset（css-gaps-1 §inset）：8 longhand 槽初值 0px（非继承）。
            // https://drafts.csswg.org/css-gaps-1/#inset
            "column-rule-inset-cap-start" => Some(PropertyValue::ColumnRuleInsetCapStart(
                zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Px(0.0)),
            )),
            "column-rule-inset-cap-end" => Some(PropertyValue::ColumnRuleInsetCapEnd(
                zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Px(0.0)),
            )),
            "column-rule-inset-junction-start" => Some(PropertyValue::ColumnRuleInsetJunctionStart(
                zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Px(0.0)),
            )),
            "column-rule-inset-junction-end" => Some(PropertyValue::ColumnRuleInsetJunctionEnd(
                zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Px(0.0)),
            )),
            "row-rule-inset-cap-start" => Some(PropertyValue::RowRuleInsetCapStart(
                zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Px(0.0)),
            )),
            "row-rule-inset-cap-end" => Some(PropertyValue::RowRuleInsetCapEnd(
                zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Px(0.0)),
            )),
            "row-rule-inset-junction-start" => Some(PropertyValue::RowRuleInsetJunctionStart(
                zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Px(0.0)),
            )),
            "row-rule-inset-junction-end" => Some(PropertyValue::RowRuleInsetJunctionEnd(
                zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Px(0.0)),
            )),
            // Rule Behavior（css-gaps-1 §break/§visibility-items/§overlap）：
            // 非继承 discrete 关键字 longhand 初值。
            "column-rule-break" => Some(PropertyValue::ColumnRuleBreak(
                zero_css_parser::values::RuleBreakValue::Normal,
            )),
            "row-rule-break" => Some(PropertyValue::RowRuleBreak(
                zero_css_parser::values::RuleBreakValue::Normal,
            )),
            "column-rule-visibility-items" => Some(PropertyValue::ColumnRuleVisibilityItems(
                zero_css_parser::values::RuleVisibilityItemsValue::Normal,
            )),
            "row-rule-visibility-items" => Some(PropertyValue::RowRuleVisibilityItems(
                zero_css_parser::values::RuleVisibilityItemsValue::Normal,
            )),
            "rule-overlap" => Some(PropertyValue::RuleOverlap(
                zero_css_parser::values::RuleOverlapValue::RowOverColumn,
            )),
            // rule-break / rule-visibility-items 简写臂：返回首子属性初始形
            // （rule-inset 简写臂同款先例；R5600 入册时遗漏，initial_value
            // 完整性测试钉面）。
            "rule-break" => Some(PropertyValue::ColumnRuleBreak(
                zero_css_parser::values::RuleBreakValue::Normal,
            )),
            "rule-visibility-items" => Some(PropertyValue::ColumnRuleVisibilityItems(
                zero_css_parser::values::RuleVisibilityItemsValue::Normal,
            )),
            // 简写 initial_value 臂：返回首子属性初始形（rule-color 臂同款先例）。
            "rule-inset"
            | "column-rule-inset"
            | "row-rule-inset"
            | "rule-inset-cap"
            | "column-rule-inset-cap"
            | "row-rule-inset-cap"
            | "rule-inset-junction"
            | "column-rule-inset-junction"
            | "row-rule-inset-junction"
            | "rule-inset-start"
            | "column-rule-inset-start"
            | "row-rule-inset-start"
            | "rule-inset-end"
            | "column-rule-inset-end"
            | "row-rule-inset-end" => Some(PropertyValue::ColumnRuleInsetCapStart(
                zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Px(0.0)),
            )),

            // Contain
            "contain" => Some(Contain(ContainComputedValue::None)),
            "contain-intrinsic-size"
            | "contain-intrinsic-width"
            | "contain-intrinsic-height"
            | "contain-intrinsic-inline-size"
            | "contain-intrinsic-block-size" => Some(ContainIntrinsicSize(None, None)),

            // UI Appearance
            "appearance" => Some(Appearance(AppearanceComputedValue::Auto)),
            "accent-color" => Some(AccentColor(AccentColorComputedValue::Auto)),
            "caret-color" => Some(CaretColor(CaretColorComputedValue::Auto)),
            "caret-shape" => Some(CaretShape(CaretShapeComputedValue::Auto)),

            // Compositing / Scrolling
            "mix-blend-mode" => Some(MixBlendMode(MixBlendModeComputedValue::Normal)),
            "scrollbar-width" => Some(ScrollbarWidth(ScrollbarWidthComputedValue::Auto)),
            "scrollbar-gutter" => Some(ScrollbarGutter(ScrollbarGutterComputedValue::Auto)),

            // Text Wrap / Hyphens / Line Clamp
            "text-wrap" => Some(TextWrap(TextWrapComputedValue::Wrap)),
            // 刀 M4-a：初始值 manual（css-text-4 §hyphens-property Initial: manual；
            // 旧 None 错注册——hyphen-no-interpolation 页 transitions 车道 setup
            // gCS 读 expected "none " 回声即此错，M4 探针三头异常根因 a）。
            // <https://drafts.csswg.org/css-text-4/#hyphens-property>
            "hyphens" => Some(Hyphens(HyphensComputedValue::Manual)),
            "line-clamp" => Some(LineClamp(LineClampComputedValue::None)),
            "text-box-trim" => Some(TextBoxTrim(super::TextBoxTrimValue::None)),
            "text-box-edge" => Some(TextBoxEdge(super::TextBoxEdgeValue::Auto)),

            // Background Image / Position / Repeat / Size / Attachment / Clip / Origin
            "background-image" => Some(BackgroundImage(BackgroundImageComputedValue::None)),
            "background-position" => Some(BackgroundPosition(vec![BackgroundPositionComputedValue::TwoValue(
                Box::new(BackgroundPositionComputedValue::Percent(0.0)),
                Box::new(BackgroundPositionComputedValue::Percent(0.0)),
            )])),
            // R5185：单轴 longhand（css-backgrounds-4 §2.4 initial = 0%）——存储面为
            // 合并 position 字段，initial 复位两轴（孤立 `background-position-x: initial`
            // 连带复位 y 为简化语义；`all` 展开两 longhand 各自复位同值收敛一致）。
            "background-position-x" | "background-position-y" => {
                Some(BackgroundPosition(vec![BackgroundPositionComputedValue::TwoValue(
                    Box::new(BackgroundPositionComputedValue::Percent(0.0)),
                    Box::new(BackgroundPositionComputedValue::Percent(0.0)),
                )]))
            }
            "background-repeat" => Some(BackgroundRepeat(vec![BackgroundRepeatComputedValue::Repeat])),
            "background-size" => Some(BackgroundSize(vec![BackgroundSizeComputedValue::Auto])),
            "background-attachment" => Some(BackgroundAttachment(BackgroundAttachmentComputedValue::Scroll)),
            "background-clip" => Some(BackgroundClip(BackgroundClipComputedValue::BorderBox)),
            "background-blend-mode" => Some(BackgroundBlendMode(vec![MixBlendModeComputedValue::Normal])),
            "background-origin" => Some(BackgroundOrigin(BackgroundOriginComputedValue::PaddingBox)),

            // Border Image
            "border-image-source" => Some(BorderImageSource(BorderImageSourceComputedValue::None)),
            "border-image-slice" => Some(BorderImageSlice(BorderImageSliceComputedValue {
                top: BorderImageSliceComputedComponent::Number(100.0),
                right: BorderImageSliceComputedComponent::Number(100.0),
                bottom: BorderImageSliceComputedComponent::Number(100.0),
                left: BorderImageSliceComputedComponent::Number(100.0),
                fill: false,
            })),
            "border-image-width" => Some(BorderImageWidth(BorderImageWidthComputedValue {
                top: BorderImageWidthComputedComponent::Number(1.0),
                right: BorderImageWidthComputedComponent::Number(1.0),
                bottom: BorderImageWidthComputedComponent::Number(1.0),
                left: BorderImageWidthComputedComponent::Number(1.0),
            })),
            "border-image-repeat" => Some(BorderImageRepeat(BorderImageRepeatComputedValue {
                horizontal: BorderImageRepeatComputedMode::Stretch,
                vertical: BorderImageRepeatComputedMode::Stretch,
            })),
            "border-image-outset" => Some(BorderImageOutset(BorderImageOutsetComputedValue {
                top: BorderImageOutsetComputedComponent::Number(0.0),
                right: BorderImageOutsetComputedComponent::Number(0.0),
                bottom: BorderImageOutsetComputedComponent::Number(0.0),
                left: BorderImageOutsetComputedComponent::Number(0.0),
            })),

            // Mask Border（css-masking-1 §3.4–3.9；文法与 border-image 同构复用同一
            // PropertyValue 臂，初值差异 slice `0` §3.5 / width `auto` §3.6）
            "mask-border-source" => Some(BorderImageSource(BorderImageSourceComputedValue::None)),
            "mask-border-slice" => Some(BorderImageSlice(BorderImageSliceComputedValue {
                top: BorderImageSliceComputedComponent::Number(0.0),
                right: BorderImageSliceComputedComponent::Number(0.0),
                bottom: BorderImageSliceComputedComponent::Number(0.0),
                left: BorderImageSliceComputedComponent::Number(0.0),
                fill: false,
            })),
            "mask-border-width" => Some(BorderImageWidth(BorderImageWidthComputedValue {
                top: BorderImageWidthComputedComponent::Auto,
                right: BorderImageWidthComputedComponent::Auto,
                bottom: BorderImageWidthComputedComponent::Auto,
                left: BorderImageWidthComputedComponent::Auto,
            })),
            "mask-border-repeat" => Some(BorderImageRepeat(BorderImageRepeatComputedValue {
                horizontal: BorderImageRepeatComputedMode::Stretch,
                vertical: BorderImageRepeatComputedMode::Stretch,
            })),
            "mask-border-outset" => Some(BorderImageOutset(BorderImageOutsetComputedValue {
                top: BorderImageOutsetComputedComponent::Number(0.0),
                right: BorderImageOutsetComputedComponent::Number(0.0),
                bottom: BorderImageOutsetComputedComponent::Number(0.0),
                left: BorderImageOutsetComputedComponent::Number(0.0),
            })),
            // css-masking-1 §5.3–5.6 mask 长手族初值（复用 background 变体形）。
            "mask-image" => Some(MaskImage(Vec::new())),
            "mask-mode" => Some(MaskMode(MaskModeComputedValue::MatchSource)),
            "mask-position" => Some(MaskPosition(vec![BackgroundPositionComputedValue::TwoValue(
                Box::new(BackgroundPositionComputedValue::Percent(0.0)),
                Box::new(BackgroundPositionComputedValue::Percent(0.0)),
            )])),
            "mask-size" => Some(MaskSize(vec![BackgroundSizeComputedValue::Auto])),
            "mask-repeat" => Some(MaskRepeat(vec![BackgroundRepeatComputedValue::Repeat])),
            "mask-clip" => Some(MaskClip(vec![MaskClipComputedValue::Box(
                MaskGeometryBoxComputedValue::BorderBox,
            )])),
            "mask-origin" => Some(MaskOrigin(vec![MaskGeometryBoxComputedValue::BorderBox])),
            "mask-composite" => Some(MaskComposite(vec![MaskCompositeComputedValue::Add])),
            "text-shadow" => Some(TextShadow(Vec::new())),
            "box-shadow" => Some(BoxShadow(Vec::new())),

            // Clip Path
            "clip-path" => Some(ClipPath(ClipPathComputedValue::None)),

            // Shape Outside（css-shapes-1 §3，与 clip-path 同 basic-shape 族）
            "shape-outside" => Some(ShapeOutside(ShapeOutsideComputedValue::None)),

            // Shape Margin / Shape Image Threshold（css-shapes-1 §shape-margin-property
            // 初始 0px / §shape-image-threshold-property 初始 0，computed 钳 [0,1]）
            "shape-margin" => Some(ShapeMargin(LengthValue::Px(0.0))),
            "shape-image-threshold" => Some(Number(0.0)),

            // Border Shape（css-borders-4 §7，R4534）
            "border-shape" => Some(BorderShape(zero_css_parser::values::BorderShapeValue::None)),

            // Clip (deprecated CSS2)
            "clip" => Some(Clip(ClipRectComputedValue::Auto)),
            "link-parameters" => Some(CssText("")),
            _ => super::keyword_extras::keyword_extra_initial(property).map(CssText),
        }
    }

    /// 查询指定属性是否为继承属性。
    ///
    /// 继承属性在没有显式值时会从父元素继承。
    pub fn is_inherited(property: &str) -> bool {
        matches!(
            property,
            "color"
                | "font-family"
                | "font-size"
                | "font-weight"
                | "font-style"
                | "line-height"
                | "font-size-adjust"
                | "font-feature-settings"
                | "font-variation-settings"
                | "font-variant-ligatures"
                | "font-kerning"
                // 刀 optical：css-fonts-4 §font-optical-sizing-prop inherited: yes。
                | "font-optical-sizing"
                | "font-synthesis"
                | "font-synthesis-weight"
                | "font-synthesis-style"
                | "font-synthesis-small-caps"
                | "font-synthesis-position"
                | "text-align"
                | "text-transform"
                | "letter-spacing"
                | "word-spacing"
                | "white-space"
                // 刀 k38365：white-space 组件族继承位（css-text-4 §white-space-
                // collapse/§text-wrap-mode 均 Inherited: yes；white-space-trim
                // Inherited: no 不入本表）。
                // https://drafts.csswg.org/css-text-4/#white-space-collapse
                | "white-space-collapse"
                | "text-wrap-mode"
                // k38371：text-wrap-style（css-text-4 §text-wrap-style，
                // Inherited: yes——inherit.rs 拷/复位臂配套新增；text-wrap 简写
                // 经 mode/style 双长手槽达成，简写名继承位既有）。
                | "text-wrap-style"
                | "word-break"
                // CSS Text 断字族 Inherited: yes（css-text-3 §5.3 line-break、
                // css-text-4 §5.4/§5.5/§6——wptfyi-css 刀 TEXT-INTERP 注册面）。
                | "line-break"
                | "text-justify"
                | "hyphenate-limit-chars"
                | "hyphenate-character"
                | "text-autospace"
                // k38368：text-autospace-size（css-text-4 §8，Inherited: yes
                // 同族——inherit.rs 拷/复位臂配套新增）。
                | "text-autospace-size"
                // k38370：text-spacing-trim（css-text-4 §9.3，Inherited: yes
                // ——inherit.rs 拷/复位臂配套新增；text-spacing 简写无独立槽，
                // 继承经双长手槽达成不入本表）。
                | "text-spacing-trim"
                // 刀 k38373：D2 继承族（css-text-3 §5 hanging-punctuation
                // Inherited: yes、css-text-5 §text-fit-property Inherited: yes
                // ——inherit.rs 拷/复位臂配套新增；wrap-inside Inherited: no
                // 不入本表）。
                | "hanging-punctuation"
                | "text-fit"
                // 刀 k38351：fill（SVG2 presentation Inherited: yes——inherit.rs
                // fill|stroke 拷臂既有，本表补注册即隐式继承循环可达）＋
                // keyword_extras 继承族三属性（css-color-adjust-1 §forced-color-
                // adjust-prop、filter-effects-1 §ColorInterpolationFiltersProperty、
                // css-text-decor-3 §text-underline-position-prop 均 Inherited: yes
                // ——inherit.rs k38351 拷臂配套）。
                | "fill"
                | "forced-color-adjust"
                | "color-interpolation-filters"
                | "text-underline-position"
                // 刀 k38352：数值族六属性（css-break-3 §widows-orphans、css-text-4
                // §propdef-hyphenate-limit-lines、css-size-adjust §adjustment-control、
                // fill-stroke §stroke-color 均 Inherited: yes——keyword_extras k38352
                // 继承族臂配套）。刀 k38353 勘误：zoom 非继承（csswg-drafts#10872
                // 决议后 zoom 在包含块层应用、不参与继承——zoom-interpolation
                // from [unset] at(0) expect 初值 1 实证；显式 inherit 强制拷父
                // 走 keyword_extras 拷臂，与继承性质无关）。
                | "orphans"
                | "widows"
                | "hyphenate-limit-lines"
                | "text-size-adjust"
                | "stroke-color"
                // css-math-3 §math-depth Inherited: yes（wptfyi-css kc5r92 刀注册面）。
                | "math-depth"
                // CSS Math 4 §math-style Inherited: yes。
                | "math-style"
                // css-fonts-4 §font-palette-prop Inherited: yes（wptfyi-css
                // kc5r94 刀注册面）。
                | "font-palette"
                | "visibility"
                | "cursor"
                | "text-indent"
                | "caption-side"
                | "border-collapse"
                | "quotes"
                | "pointer-events"
                | "overflow-wrap"
                // 刀 k38373：word-wrap＝overflow-wrap 别名入继承表（同槽共享
                // 继承通道）；text-align-all Inherited: yes（css-text-4）。
                | "word-wrap"
                | "text-align-all"
                | "text-align-last"
                | "text-group-align"
                | "font-variant-numeric"
                | "font-variant-caps"
                | "font-variant-east-asian"
                | "font-variant-position"
                | "font-variant-alternates"
                | "font-stretch"
                | "font-width"
                | "direction"
                | "tab-size"
                | "text-underline-offset"
                | "text-decoration-skip-spaces"
                | "text-emphasis-color"
                | "text-emphasis-style"
                | "text-emphasis-position"
                | "ruby-position"
                | "accent-color"
                | "caret-color"
                | "text-wrap"
                | "text-box-edge"
                | "hyphens"
                | "text-shadow"
                | "list-style-image"
                | "list-style-type"
                | "list-style-position"
                | "empty-cells"
                | "border-spacing"
                | "writing-mode"
                | "color-scheme"
                // css-values-5 §interpolate-size Inherited: yes（wptfyi-css k182 刀）——
                // :root allow-keywords 祖先声明下传；unset/revert 关键字与关键帧
                // unset 解析同表（隐式继承拷父在 inheritance.rs 补臂，属性不在
                // known_properties 注册面）。
                // <https://drafts.csswg.org/css-values-5/#interpolate-size>
                | "interpolate-size"
        )
    }

    /// 获取所有已知属性名的列表。
    pub fn known_properties() -> &'static [&'static str] {
        &[
            "display",
            "position",
            "float",
            "clear",
            "list-style-type",
            "list-style-position",
            "list-style-image",
            "width",
            "height",
            "min-width",
            "min-height",
            "max-width",
            "max-height",
            // 逻辑尺寸属性（css-logical-1 §5 size props；写面 apply 臂
            // apply.rs R5128 writing-mode 定轴在先，本表只补支持性注册面——
            // decl_supported 尾门 `known_properties().contains` 此前对族恒
            // false，interpolation-testcommon 每 test 以
            // `CSS.supports(prop, from/to)` 前置门（interpolate-size-logical-
            // properties 页 144F 全灭于门）。文法面 intrinsic 关键字
            // （min/max-content/fit-content、calc-size()）由 apply 臂
            // parse_length_fn 承接。尺寸不继承（is_inherited 白名单表不含，
            // 语义正确）。
            // <https://drafts.csswg.org/css-logical-1/#dimension-properties>
            "block-size",
            "inline-size",
            "min-block-size",
            "min-inline-size",
            "max-block-size",
            "max-inline-size",
            "margin-top",
            "margin-right",
            "margin-bottom",
            "margin-left",
            "padding-top",
            "padding-right",
            "padding-bottom",
            "padding-left",
            "box-sizing",
            "border-top-width",
            "border-right-width",
            "border-bottom-width",
            "border-left-width",
            "border-top-color",
            "border-right-color",
            "border-bottom-color",
            "border-left-color",
            "border-top-style",
            "border-right-style",
            "border-bottom-style",
            "border-left-style",
            "border-top-left-radius",
            "border-top-right-radius",
            "border-bottom-right-radius",
            "border-bottom-left-radius",
            "color",
            "background-color",
            "color-scheme",
            "opacity",
            "visibility",
            "content-visibility",
            // 刀 O（css-fonts-4 §font-prop）：`font` 简写支持面注册——decl_supported
            // 尾门 `known_properties().contains(&prop) && apply_property_value_with_quirks`
            // 走 apply oracle `font` 臂（expand_font 严格校验单源，oracle 臂无 style
            // 副作用）。此前简写不在册 → `CSS.supports('font', …)` 恒 false，
            // oracle 臂被 contains 短路永不可达（system-fonts 588F from/to 门、
            // font-computed 309F 排列空间前置门驱动）。`all` 展开按本表逐属性
            // 级联：`font` 条目经 wide-keyword 前置臂展开/直返 true 无副作用，
            // 长手各自身在册语义不变。
            // <https://drafts.csswg.org/css-fonts-4/#font-prop>
            "font",
            "font-family",
            "font-size",
            "font-weight",
            "font-style",
            "line-height",
            "font-size-adjust",
            "font-feature-settings",
            "font-variation-settings",
            "font-variant-ligatures",
            "font-kerning",
            "font-optical-sizing",
            "font-synthesis",
            "font-synthesis-weight",
            "font-synthesis-style",
            "font-synthesis-small-caps",
            "font-synthesis-position",
            "text-align",
            "text-decoration",
            "text-decoration-line",
            "text-decoration-color",
            "text-decoration-style",
            "text-decoration-thickness",
            "text-decoration-inset",
            "text-underline-offset",
            "text-decoration-skip-spaces",
            "text-emphasis-style",
            "text-emphasis-position",
            "text-emphasis-color",
            "ruby-position",
            "transform-box",
            "stroke-width",
            // SVG 几何/描边族（css-svg-2 §geometry properties + fill-stroke 描边
            // 文法）：注册即 CSS.supports 门为真（写面求值臂在 apply 分批接线，
            // RANDOM3a 刀——random-computed `random(10%, 30%)` supports 前置门）。
            "cx",
            "cy",
            "r",
            "rx",
            "ry",
            "x",
            "y",
            "stroke-dasharray",
            "stroke-dashoffset",
            "text-transform",
            "letter-spacing",
            "word-spacing",
            "white-space",
            // 刀 k38365：white-space 组件族三长手注册面（CSS.supports 前置门
            // ——computed-testcommon `CSS.supports(prop, v)` 断言 + decl_supported
            // 尾门 known_properties contains；white-space-trim-invalid 页
            // `CSS.supports('white-space-trim', 'discard')` 恒假由 apply 臂文法
            // 拒）。
            // https://drafts.csswg.org/css-text-4/#white-space-collapse
            "white-space-collapse",
            "text-wrap-mode",
            "white-space-trim",
            // k38371：text-wrap 简写族注册面（CSS.supports 前置门＋decl_supported
            // 尾门；css-text-4 §text-wrap-property——简写 apply 臂展开落 mode/style
            // 双长手槽，本表补 text-wrap-style 长手支持性注册）。
            // https://drafts.csswg.org/css-text-4/#text-wrap-property
            "text-wrap-style",
            "text-overflow",
            "vertical-align",
            "word-break",
            "text-autospace",
            "text-autospace-size",
            // k38370：text-spacing 族注册面（CSS.supports 前置门＋decl_supported
            // 尾门；css-text-4 §9.3/§9.4）。
            "text-spacing",
            "text-spacing-trim",
            // 刀 k38373：D2 三新属性注册面（CSS.supports 前置门＋decl_supported
            // 尾门；text-group-align 不入——最小足迹仅 shim kd 门）。
            "wrap-inside",
            "hanging-punctuation",
            "text-fit",
            "flex-direction",
            "flex-wrap",
            // k38414（css-flexbox-2 §6.1）：flex-line-count 注册面（CSS.supports
            // 前置门＋decl_supported 尾门＋initial_value 完备性）
            "flex-line-count",
            "justify-content",
            "align-items",
            "align-self",
            "justify-items",
            "justify-self",
            "align-content",
            "flex-grow",
            "flex-shrink",
            "flex-basis",
            "gap",
            "column-gap",
            "order",
            // css-math-3 §math-depth（wptfyi-css kc5r92 刀）：注册即 CSS.supports
            // 门为真（写面求值臂在 apply.rs；random-computed wrapper 键前置门）。
            "math-depth",
            "math-style",
            // css-view-transitions-1 §view-transition-name-prop（wptfyi-css
            // kc5r93 刀）：注册即 CSS.supports 门为真＋`all` 简写展开清单 +1
            //（all-prop-revert-layer:360 裸 `--foo` 声明进入 all 覆盖面）。
            "view-transition-name",
            // css-fonts-4 §font-palette-prop（wptfyi-css kc5r94 刀）：注册即
            // CSS.supports 门为真＋`all` 简写展开清单 +1（cascade-precheck
            // watch 第 4 采样点）。
            "font-palette",
            // css-scroll-animations-1 §animation-timeline（wptfyi-css
            // kc5r95 刀）：注册即 CSS.supports 门为真＋`all` 简写展开清单
            // +1（cascade-precheck watch 第 5 采样点）。animation 简写
            // 静态展开清单（shorthand）不含本属性＝零扰动。
            "animation-timeline",
            "scroll-timeline-name",
            "scroll-timeline-axis",
            "view-timeline-name",
            "view-timeline-axis",
            "view-timeline-inset",
            "timeline-scope",
            "top",
            "right",
            "bottom",
            "left",
            "z-index",
            "overflow-x",
            "overflow-y",
            "overflow-clip-margin",
            "aspect-ratio",
            "cursor",
            "transition-property",
            "transition-duration",
            "transition-timing-function",
            "transition-delay",
            "transition-behavior",
            "animation-name",
            "animation-duration",
            "animation-timing-function",
            "animation-delay",
            "animation-iteration-count",
            "animation-direction",
            "animation-fill-mode",
            "animation-play-state",
            "animation-composition",
            "animation-range-start",
            "animation-range-end",
            "timeline-trigger-active-range-start",
            "timeline-trigger-active-range-end",
            "timeline-trigger-activation-range-start",
            "timeline-trigger-activation-range-end",
            "timeline-trigger-name",
            "timeline-trigger-source",
            "trigger-scope",
            "animation-trigger",
            "grid-column-start",
            "grid-column-end",
            "grid-row-start",
            "grid-row-end",
            "grid-template-columns",
            "grid-template-rows",
            "grid-template-areas",
            "grid-auto-flow",
            "row-gap",
            "grid-auto-rows",
            "grid-auto-columns",
            "grid-lanes-direction",
            "grid-lanes-pack",
            "fit-tolerance",
            "flow-tolerance",
            "outline-width",
            "outline-style",
            "outline-color",
            "outline-offset",
            "transform",
            "rotate",
            "translate",
            "scale",
            "offset-path",
            "offset-distance",
            "offset-rotate",
            "offset-anchor",
            "offset-position",
            "offset",
            "scroll-snap-type",
            "scroll-snap-align",
            "scroll-snap-stop",
            "scroll-margin-top",
            "scroll-margin-right",
            "scroll-margin-bottom",
            "scroll-margin-left",
            "scroll-padding-top",
            "scroll-padding-right",
            "scroll-padding-bottom",
            "scroll-padding-left",
            "container-type",
            "container-name",
            "writing-mode",
            "text-indent",
            "table-layout",
            "caption-side",
            "border-collapse",
            "empty-cells",
            "border-spacing",
            "resize",
            "transform-origin",
            "perspective",
            "perspective-origin",
            "transform-style",
            "backface-visibility",
            "counter-reset",
            "counter-increment",
            "counter-set",
            "content",
            "quotes",
            "page-break-before",
            "page-break-after",
            "page-break-inside",
            "box-decoration-break",
            "image-rendering",
            "isolation",
            "overlay",
            "break-inside",
            "break-before",
            "break-after",
            "column-rule-width",
            "column-rule-style",
            "column-rule",
            "overscroll-behavior-x",
            "overscroll-behavior-y",
            "scroll-behavior",
            "touch-action",
            "user-select",
            "will-change",
            "pointer-events",
            "overflow-wrap",
            // 刀 k38373：word-wrap 别名＋text-align-all（css-text-4）＋
            // text-group-align（css-text-4 #text-group-align-property）注册面
            // （CSS.supports 前置门＋decl_supported 尾门）。
            "word-wrap",
            "text-align-all",
            "text-group-align",
            "text-align-last",
            "font-variant-numeric",
            "font-variant-caps",
            "font-variant-east-asian",
            "font-variant-position",
            "font-variant-alternates",
            "font-stretch",
            "font-width",
            "direction",
            "unicode-bidi",
            "tab-size",
            "columns",
            "column-count",
            "column-width",
            "column-fill",
            "column-height",
            "column-wrap",
            "column-span",
            "object-fit",
            "object-position",
            "filter",
            "backdrop-filter",
            "column-rule-color",
            "row-rule-color",
            "rule-color",
            "column-rule-width",
            "row-rule-width",
            "rule-width",
            "column-rule-style",
            "row-rule-style",
            "rule-style",
            "row-rule",
            "rule",
            // Rule Inset 族（css-gaps-1 §inset）：8 longhand + 15 简写。
            "column-rule-inset-cap-start",
            "column-rule-inset-cap-end",
            "column-rule-inset-junction-start",
            "column-rule-inset-junction-end",
            "row-rule-inset-cap-start",
            "row-rule-inset-cap-end",
            "row-rule-inset-junction-start",
            "row-rule-inset-junction-end",
            // Rule Behavior 族（css-gaps-1 §break/§visibility-items/§overlap）：
            // 5 longhand + 2 简写。
            "column-rule-break",
            "row-rule-break",
            "rule-break",
            "column-rule-visibility-items",
            "row-rule-visibility-items",
            "rule-visibility-items",
            "rule-overlap",
            "rule-inset",
            "column-rule-inset",
            "row-rule-inset",
            "rule-inset-cap",
            "column-rule-inset-cap",
            "row-rule-inset-cap",
            "rule-inset-junction",
            "column-rule-inset-junction",
            "row-rule-inset-junction",
            "rule-inset-start",
            "column-rule-inset-start",
            "row-rule-inset-start",
            "rule-inset-end",
            "column-rule-inset-end",
            "row-rule-inset-end",
            "contain",
            "contain-intrinsic-size",
            "contain-intrinsic-width",
            "contain-intrinsic-height",
            "contain-intrinsic-inline-size",
            "contain-intrinsic-block-size",
            "appearance",
            "accent-color",
            "caret-color",
            "mix-blend-mode",
            "scrollbar-width",
            "scrollbar-gutter",
            "text-wrap",
            "hyphens",
            "line-clamp",
            "text-box-trim",
            "text-box-edge",
            "background-image",
            "background-position",
            "background-position-x",
            "background-position-y",
            "background-repeat",
            "background-size",
            "background-attachment",
            "background-clip",
            "background-blend-mode",
            "background-origin",
            "border-image-source",
            "border-image-slice",
            "border-image-width",
            "border-image-repeat",
            "border-image-outset",
            "mask-border-source",
            "mask-border-slice",
            "mask-border-width",
            "mask-border-repeat",
            "mask-border-outset",
            "mask-image",
            "mask-mode",
            "mask-position",
            "mask-size",
            "mask-repeat",
            "mask-clip",
            "mask-origin",
            "mask-composite",
            "text-shadow",
            "box-shadow",
            "clip-path",
            // css-masking-1 §the-clip-rule（`nonzero | evenodd`，初值 nonzero、
            // inherited、非动画）：注册 known-properties 门（probe 通道）——
            // 值文法门在 [`validate_decl_value`] clip-rule 臂（store 原文透传，
            // 计算值通道未建模，与 clip-path-url 残面同层）。driving:
            // css-masking/clip-rule/clip-rule-no-interpolation 42 子测全数在
            // `CSS.supports('clip-rule', 'initial')` 前置门（decl_supported
            // css-wide-keyword 臂查本清单）。
            // https://drafts.fxtf.org/css-masking-1/#the-clip-rule
            "clip-rule",
            "shape-outside",
            "shape-margin",
            "shape-image-threshold",
            "clip",
            "border-shape",
            // 刀 k38351（wptfyi-css，2026-12-20）：离散关键字/断字族注册面补全——
            // 求值臂（apply.rs parse_line_break/parse_text_justify/
            // parse_hyphenate_limit_chars/parse_hyphenate_character/fill 臂）、
            // 继承臂（inherit.rs line-break/text-justify/hyphenate-*/fill|stroke
            // 全通）、gCS 串化臂既有，仅本表缺名：decl_supported 尾门
            // `known_properties().contains` 恒 false，interpolation-testcommon
            // 每 test `CSS.supports(prop, from/to)` 前置门全灭（logical-1 尺寸
            // 族同形先例——line-break-no-interpolation 42F、text-justify-
            // interpolation 210F、hyphenate-limit-chars 96F、hyphen-no-
            // interpolation 前置门子集、fill-interpolation 192F 全灭于门）。
            // <https://drafts.csswg.org/css-text-3/#line-break-property>
            "line-break",
            "text-justify",
            "hyphenate-limit-chars",
            "hyphenate-character",
            "fill",
            // 刀 k38351（续）：keyword_extras 通用文法表族十属性全新注册
            //（property/keyword_extras.rs——求值/写面/继承复位/gCS 回读/
            // 动画写达五消费点分派）。
            "text-underline-position",
            "baseline-source",
            "alignment-baseline",
            "dominant-baseline",
            "forced-color-adjust",
            "scroll-axis-lock",
            "interactivity",
            "color-interpolation-filters",
            "initial-letter",
            "link-parameters",
            // 刀 k38352（续）：keyword_extras 数值族六属性全新注册（文法表
            // property/keyword_extras.rs k38352——整数域钳/zoom 折 number/
            // 百分比域/颜色受理；动画机械 engine animation.rs k38352 严格臂）。
            "orphans",
            "widows",
            "hyphenate-limit-lines",
            "zoom",
            "text-size-adjust",
            "stroke-color",
        ]
    }
}
