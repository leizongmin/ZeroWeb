//! 计算样式结构体定义。
//!
//! `ComputedStyle` 包含所有 Tier 1 CSS 属性的 typed 字段。

use super::types::*;
use std::hash::Hash;

/// 计算样式结构体，包含所有 Tier 1 CSS 属性。
///
/// `PartialEq` 是增量对照（incremental-rendering-oracle）的输出契约：全部字段
/// 均为可观察 CSS 值，结构相等即双路径（全量/增量）可观察样式一致；
/// `CustomProperties` 为 `Arc<HashMap>`，相等比较按内容、与插入顺序无关。
#[derive(Debug, Clone, PartialEq)]
pub struct ComputedStyle {
    // ── 盒模型 ──
    /// display 属性。
    pub display: DisplayValue,
    /// display 的 grid-lanes 域 canonical 串（k383⑭，css-grid-3 §grid-lanes-
    /// containers）：仅值形 `grid-lanes`/`inline-grid-lanes`/`inline grid-lanes`
    /// 时为 Some（apply.rs display 臂写入）——display 枚举层 grid-lanes 以 Grid
    /// 近似（k379 布局分派直配全链不动），串保真由本字段承载，gCS display 串化
    /// 消费回读原词。非继承属性，随 display 同生同改；cascade 期块化（lib.rs §9.7
    /// 臂）同步块化为 `grid-lanes`。
    pub display_lanes_canonical: Option<Box<str>>,
    /// s426：`display` 在 cascade §9.7 臂（lib.rs float≠none 或 position absolute/fixed
    /// 块化）**之前**是否为 inline-level（Inline/InlineBlock）——块化后本标记保留原
    /// inline 性。消费面＝行内流 OOF 静态位锚发射门（css-position-3 §4.1.1 × CSS2
    /// §10.3.7「假想 position:static」语义：display:inline 声明的 abspos 静态位 =
    /// 行内光标点而非块流位——position:static 时 display 不块化，假想盒仍在行内流；
    /// chromium positioned-grid-descendants 族 expected offsetX/offsetY 实证），
    /// collect_items OOF 臂按 computed display（已块化为 Block）判定会漏发。
    pub display_blockified_from_inline_level: bool,
    /// position 属性。
    pub position: PositionValue,
    /// float 属性。
    pub float: zero_css_parser::values::FloatValue,
    /// clear 属性。
    pub clear: zero_css_parser::values::ClearValue,
    /// list-style-type 属性。
    pub list_style_type: zero_css_parser::values::ListStyleTypeValue,
    /// list-style-position 属性。
    pub list_style_position: zero_css_parser::values::ListStylePositionValue,
    /// list-style-image 属性。
    pub list_style_image: ListStyleImageComputedValue,
    /// writing-mode 属性。
    pub writing_mode: WritingModeValue,
    /// R4443：声明值为 `sideways-lr` 的旁路标记（R1785 将其规范化为 VerticalLr——块流
    /// 方向等价；本标记保留字形取向/行内方向的区分，供 paint 旋转 −90° CCW + 列内
    /// 自下而上推进消费）。随 writing-mode 继承。
    pub writing_mode_sideways_lr: bool,
    /// 声明值为 `sideways-rl` 的旁路标记（规范化为 VerticalRl，保留字母基线 vs 居中基线区分）。
    /// 随 writing-mode 继承。
    pub writing_mode_sideways_rl: bool,
    /// width 属性。
    pub width: LengthValue,
    /// height 属性。
    pub height: LengthValue,
    /// min-width 属性。
    pub min_width: LengthValue,
    /// min-height 属性。
    pub min_height: LengthValue,
    /// max-width 属性。
    pub max_width: LengthValue,
    /// max-height 属性。
    pub max_height: LengthValue,
    /// margin-top 属性。
    pub margin_top: LengthValue,
    /// margin-right 属性。
    pub margin_right: LengthValue,
    /// margin-bottom 属性。
    pub margin_bottom: LengthValue,
    /// margin-left 属性。
    pub margin_left: LengthValue,
    /// padding-top 属性。
    pub padding_top: LengthValue,
    /// padding-right 属性。
    pub padding_right: LengthValue,
    /// padding-bottom 属性。
    pub padding_bottom: LengthValue,
    /// padding-left 属性。
    pub padding_left: LengthValue,
    /// box-sizing 属性。
    pub box_sizing: BoxSizingValue,

    // ── 边框 ──
    /// border-top-width 属性。
    pub border_top_width: LengthValue,
    /// border-right-width 属性。
    pub border_right_width: LengthValue,
    /// border-bottom-width 属性。
    pub border_bottom_width: LengthValue,
    /// border-left-width 属性。
    pub border_left_width: LengthValue,
    /// border-top-color 属性。
    pub border_top_color: ColorValue,
    /// border-right-color 属性。
    pub border_right_color: ColorValue,
    /// border-bottom-color 属性。
    pub border_bottom_color: ColorValue,
    /// border-left-color 属性。
    pub border_left_color: ColorValue,
    /// border-top-style 属性。
    pub border_top_style: BorderStyleValue,
    /// border-right-style 属性。
    pub border_right_style: BorderStyleValue,
    /// border-bottom-style 属性。
    pub border_bottom_style: BorderStyleValue,
    /// border-left-style 属性。
    pub border_left_style: BorderStyleValue,
    /// border-top-left-radius 属性。
    pub border_top_left_radius: LengthValue,
    /// border-top-right-radius 属性。
    pub border_top_right_radius: LengthValue,
    /// border-bottom-right-radius 属性。
    pub border_bottom_right_radius: LengthValue,
    /// border-bottom-left-radius 属性。
    pub border_bottom_left_radius: LengthValue,
    // R4574：椭圆双轴垂直半径（CSS Backgrounds §5.5 长hand `<h> <v>` 双值 / 简写 `h / v`
    // 斜杠形式）。角序 [tl, tr, br, bl]；`None`（缺省）= 全部随同角 rx（单值声明两轴
    // 同值）。Box 堆装——ComputedStyle 为每节点一份（R3867 帧体量纪律），四字段直排
    // +64B 曾致深嵌套页测试栈溢出（test_pipeline_deeply_nested_html）。
    /// 四角垂直半径（border-radius 斜杠/双值声明）。
    pub border_radius_y: Option<Box<[LengthValue; 4]>>,

    // ── Outline ──
    /// outline-width 属性。
    pub outline_width: LengthValue,
    /// outline-style 属性。
    pub outline_style: OutlineStyleValue,
    /// outline-style 作者声明标记（R5383）——本元素级联胜出的声明含 outline-style
    ///（longhand 或 outline 简写）时为真。UA 焦点环（:focus-visible auto 环）与作者
    /// outline 的级联关系模型：作者声明（含显式 `none`）即压制 UA 环（css-ui-4 §6.1
    /// 级联序——UA 规则败于作者规则）。computed outline-style 初值仍为 none
    ///（「未声明」与「显式 none」在属性值层不可分，故以旗标承载）。
    pub outline_style_declared: bool,
    /// outline-color 属性。
    pub outline_color: ColorValue,
    /// outline-offset 属性。
    pub outline_offset: LengthValue,
    /// outline-offset: inset（CSS-UI-4 §4.4）关键字标记——为真时 outline 绘制在
    /// border-box 内侧，等价于负 outline-width 的偏移（painter 计算 offset=-outline_width）。
    pub outline_offset_inset: bool,

    // ── 颜色和背景 ──
    /// color 属性（前景色）。
    pub color: ColorValue,
    /// background-color 属性。
    pub background_color: ColorValue,
    /// color-scheme 属性的暗 scheme 标志（`color-scheme: dark` → true）。
    /// 影响 `light-dark(L, D)` 解析：dark 取第二参。继承属性。
    pub color_scheme_dark: bool,
    /// color-scheme 显式声明的计算值串（None = 未声明/normal——gCS 序列化为
    /// 'normal'；根元素 meta color-scheme 不入此字段，仅入 used-scheme fallback）。
    pub color_scheme_decl: Option<String>,
    /// opacity 属性。
    pub opacity: f64,
    /// visibility 属性。
    pub visibility: VisibilityValue,
    /// content-visibility 属性（CSS Containment 2）。非继承。
    pub content_visibility: ContentVisibilityValue,

    // ── 字体 ──
    /// font-family 属性。
    pub font_family: Vec<String>,
    /// font-size 属性。
    pub font_size: LengthValue,
    /// font-* 槽数学形 eval 的 font 相对单位基准（父级 computed font-size
    /// px；css-properties-values-api #dependency-cycles-via-relative-units
    /// tentative 口径——font 属性的 font 相对单位按父级字体解析，与
    /// font-size 属性同基准防循环；font-property-unit-cycles 期望 parent
    /// em 30 与自身 font-size 10 分离驱动）。inheritance 预应用段注入；
    /// 独立 apply 调用（CSSOM 写面/CSS.supports 哨兵）无父上下文为 None
    /// → eval 回落 [`Self::font_size`]。
    pub parent_font_size: Option<f32>,
    /// rem 求值环境位（根元素最终 font-size px——css-values-4 §rem：根元素
    /// font-size computed value）。根元素写自身最终 Px（font-size 预应用
    /// 归一化后取；非 Px 形如字体 metrics 单位不写 = None 回落 16px 约定），
    /// 子孙继承父链位（字号 Px 化后复制即终值）。k252 typed_arithmetic
    /// `calc(10em / 1rem)` z-index 族驱动；独立 apply/探测面 None 同
    /// [`Self::parent_font_size`] 口径。非可观察 CSS 值。
    pub root_font_size: Option<f32>,
    /// rlh 求值环境位（根元素 used line-height px——css-values-4
    /// #font-relative-lengths：rlh = 根元素 used line-height）。根元素按
    /// cascaded line-height 胜者落位（Px 直存、Number = fs×n、Normal =
    /// floor(fs×1.164) 与 layout `ZW_INT_FONT_METRICS` 默认开同式、lh/rlh
    /// 形 = initial 度量例外基乘倍数）；非 Px 可解析形不写 = None 回落
    /// 18px 约定（computed::INITIAL_ROOT_LINE_HEIGHT_PX 同源）。
    /// 子孙继承父链位。k257 lh-rlh-on-root-001 / rlh-on-root-lengths 驱动；
    /// 非 Px 形（Rem/Vw 字号或 Rem 行高）暂不写回落常数，FIXME 记档。
    /// 非可观察 CSS 值。
    pub root_line_height: Option<f32>,
    /// 容器基环境位（最近查询容器 content-box inline size px——css-contain-3
    /// §container-lengths：cq 单位按最近 container-type ≠ normal 祖先的
    /// content 尺寸求值）。查询容器写自身 content inline size（cascaded
    /// width 按 box-sizing 差减 padding/border 后取；任一槽非 Px 形不写 =
    /// None，cq 叶维持 fail-closed 拒式）；子孙继承父链位（最近容器沿祖先
    /// 链不变，复制即终值）。k253 typed_arithmetic `calc(20cqw / 1rem)`
    /// z-index 族驱动；独立 apply/探测面 None 同 [`Self::root_font_size`]
    /// 口径。非可观察 CSS 值。
    pub container_inline_size: Option<f32>,
    /// font-weight 属性。
    pub font_weight: FontWeightValue,
    /// font-style 属性。
    pub font_style: FontStyleValue,
    /// line-height 属性。
    pub line_height: LineHeightValue,
    /// font-size-adjust 属性（Slice 1 R1191：parse+store+inherit dormant，未 apply）。
    pub font_size_adjust: FontSizeAdjustValue,
    /// font-feature-settings 属性。
    pub font_feature_settings: FontFeatureSettingsValue,
    /// font-variation-settings 属性。
    pub font_variation_settings: FontVariationSettingsValue,
    /// font-variant-ligatures 属性。
    pub font_variant_ligatures: FontVariantLigaturesValue,
    /// font-kerning 属性。
    pub font_kerning: FontKerningValue,
    /// font-optical-sizing 属性（css-fonts-4 §font-optical-sizing-prop）。
    pub font_optical_sizing: FontOpticalSizingValue,
    /// font-synthesis 属性（CSS Fonts 4 §6.7）。
    pub font_synthesis: FontSynthesisValue,

    // ── 文本 ──
    /// text-align 属性。
    pub text_align: TextAlignValue,
    /// text-align-all 属性（刀 k38373，css-text-4；复用 TextAlignValue 存形
    /// ——spec 值域无 justify-all，validate overaccept FIXME 挂账）。
    pub text_align_all: TextAlignValue,
    /// text-decoration 属性。
    pub text_decoration: TextDecorationValue,
    /// text-decoration-line 属性。
    pub text_decoration_line: TextDecorationLineValue,
    /// text-decoration-color 属性（不继承）。
    pub text_decoration_color: ColorValue,
    /// text-decoration-style 属性（不继承）。
    pub text_decoration_style: TextDecorationStyleValue,
    /// text-decoration-thickness 属性（CSS Text Decoration 4 §2.3，不继承）。R1402。
    pub text_decoration_thickness: TextDecorationThicknessValue,
    /// text-decoration-inset 属性（CSS Text Decoration 4 §2.4，不继承）。R1607。
    /// 装饰线 inline 轴内缩（负值=延伸）；em 在 paint 期按 font_size 解析。
    pub text_decoration_inset: zero_css_parser::values::TextDecorationInsetValue,
    /// text-underline-offset 属性（CSS Text Decoration 4 §2.5，**继承**）。
    /// 下划线相对默认位置的额外下沉（正值=下沉，负值=上抬）；仅影响 underline。
    pub text_underline_offset: zero_css_parser::values::TextUnderlineOffsetValue,
    /// text-decoration-skip-spaces 属性（CSS Text Decoration 4
    /// #text-decoration-skip-spaces-property，不继承）。R5204。
    /// 装饰线两端空白/字距裁剪，paint 期换算两端 inset。
    pub text_decoration_skip_spaces: zero_css_parser::values::TextDecorationSkipSpacesValue,
    /// text-emphasis-style 属性（CSS Text Decoration 3 §3.1，继承）。
    pub text_emphasis_style: TextEmphasisStyleValue,
    /// text-emphasis-position 属性（§3.2，继承）。默认 OverRight。
    pub text_emphasis_position: TextEmphasisPositionValue,
    /// ruby-position 属性（CSS Ruby 1 §ruby-position）。
    pub ruby_position: RubyPositionValue,
    /// text-emphasis-color 属性（CSS Text Decoration 3 §3.3，继承）。R2523。
    /// 默认 CurrentColor（标记随文字色）。
    pub text_emphasis_color: ColorValue,
    /// text-transform 属性。
    pub text_transform: TextTransformValue,
    /// letter-spacing 属性。
    pub letter_spacing: LengthValue,
    /// letter-spacing 的计算值是否为 `normal`（区别于显式零长度）。
    pub letter_spacing_normal: bool,
    /// word-spacing 属性。
    pub word_spacing: LengthValue,
    /// white-space 属性。
    pub white_space: WhiteSpaceValue,
    /// white-space-collapse 长手（css-text-4 §white-space-collapse；继承）。
    /// 刀 k38365：white-space 简写 canonical 序列化单源三长手槽之一——
    /// white_space 枚举由本槽与 text_wrap_mode 派生（fold legacy 像）。
    pub white_space_collapse: WhiteSpaceCollapseValue,
    /// text-wrap-mode 长手（css-text-4 §text-wrap-mode；继承）。
    pub text_wrap_mode: TextWrapModeValue,
    /// text-wrap-style 长手（css-text-4 §text-wrap-style；继承，初值 auto）。
    /// 刀 k38371：text-wrap 简写 canonical 序列化槽位之一——text_wrap 枚举由
    /// 本槽与 text_wrap_mode 派生（fold legacy 像，布局消费面不变）。
    pub text_wrap_style: TextWrapStyleValue,
    /// white-space-trim 长手（css-text-4 §white-space-trim；不继承）。
    pub white_space_trim: WhiteSpaceTrimValue,
    /// text-overflow 属性。
    pub text_overflow: TextOverflowValue,
    /// vertical-align 属性。
    pub vertical_align: VerticalAlignValue,
    /// word-break 属性。
    pub word_break: WordBreakValue,
    /// text-justify 属性（CSS Text 4 §6）。
    pub text_justify: TextJustifyValue,
    /// hyphenate-limit-chars 属性（CSS Text 4 §5.4）。
    pub hyphenate_limit_chars: HyphenateLimitCharsValue,
    /// hyphenate-character 属性（CSS Text 4 §5.5）。
    pub hyphenate_character: HyphenateCharacterValue,
    /// text-autospace 属性（CSS Text 4 §8，表意文字与字母/数字间 0.125em 间距）。
    pub text_autospace: TextAutospaceValue,
    /// text-autospace-size 属性（CSS Text 4 §8 `<number>`，k38368；初值 0.125）。
    pub text_autospace_size: TextAutospaceSizeValue,
    /// text-spacing-trim 属性（css-text-4 §9.3 单关键字，k38370；初值 normal。
    /// text-spacing 简写无独立槽——gCS 由本槽＋text_autospace 派生 fold）。
    pub text_spacing_trim: TextSpacingTrimValue,
    /// line-break 属性（CSS Text 3 §5.3，CJK 换行严格度）。
    pub line_break: LineBreakValue,
    /// wrap-inside 属性（css-text-4 ED 行内逐行断开控制；不继承，刀 k38373）。
    pub wrap_inside: WrapInsideValue,
    /// hanging-punctuation 属性（CSS Text 3 §5 悬挂标点，声明 token 序；继承，
    /// 刀 k38373）。
    pub hanging_punctuation: HangingPunctuationValue,
    /// text-fit 属性（css-text-5 ED 序贯文法；继承，刀 k38373）。
    pub text_fit: TextFitValue,
    /// text-indent 属性。
    pub text_indent: TextIndentValue,
    /// resize 属性。
    pub resize: ResizeValue,
    /// margin-trim 属性（css-box-4 §margin-trim）。
    pub margin_trim: MarginTrimValue,

    // ── 表格 ──
    /// table-layout 属性。
    pub table_layout: TableLayoutValue,
    /// caption-side 属性。
    pub caption_side: CaptionSideValue,
    /// border-collapse 属性。
    pub border_collapse: BorderCollapseValue,
    /// empty-cells 属性。
    pub empty_cells: EmptyCellsComputedValue,
    /// border-spacing 属性。
    pub border_spacing: BorderSpacingComputedValue,

    // ── Flexbox ──
    /// flex-direction 属性。
    pub flex_direction: FlexDirectionValue,
    /// flex-wrap 属性。
    pub flex_wrap: FlexWrapValue,
    /// justify-content 属性。
    pub justify_content: AlignmentValue,
    /// align-items 属性。
    pub align_items: AlignmentValue,
    /// 是否由样式显式声明了 `align-items: stretch`（区分 CSS 初始值 `normal` 与显式 `stretch`，
    /// 供替换元素 Grid item 拉伸判定使用：CSS Box Alignment 3 §6.1）。
    pub align_items_explicit_stretch: bool,
    /// align-self 属性。
    pub align_self: AlignmentValue,
    /// justify-items 属性。
    pub justify_items: JustifyItemsValue,
    /// justify-self 属性。
    pub justify_self: JustifySelfValue,
    /// align-content 属性。
    pub align_content: AlignContentValue,
    /// flex-grow 属性。
    pub flex_grow: f64,
    /// flex-shrink 属性。
    pub flex_shrink: f64,
    /// flex-basis 属性。
    pub flex_basis: FlexBasisValue,
    /// gap 属性。
    pub gap: LengthValue,
    /// row-gap 属性。
    pub row_gap: LengthValue,
    /// column-gap 属性。
    pub column_gap: LengthValue,
    /// order 属性。
    pub order: i32,
    /// math-depth 属性（css-math-3 §math-depth：`auto-add | add( <integer> ) |
    /// <integer>`，Inherited: yes，Initial: auto-add）。computed 存父链解析后的
    /// <integer>（auto-add 求值为 0＝父链基；random() 替换产物 `add(N)` 剥壳后
    /// 同槽）。
    /// <https://drafts.csswg.org/css-math-3/#propdef-math-depth>
    pub math_depth: i32,
    /// math-style 属性（CSS Math 4：normal | compact，Inherited: yes）。
    pub math_style: MathStyleValue,
    /// view-transition-name 属性（css-view-transitions-1 §view-transition-name-prop：
    /// `none | <custom-ident>`，Inherited: no，Initial: none）。computed 存求值
    /// 后的 ident 串（ident() 拼接产物，数字开头按 CSSOM 序列化转义；IACVT 时
    /// 属性不落值保持 'none'）。
    /// <https://drafts.csswg.org/css-view-transitions/#view-transition-name-prop>
    pub view_transition_name: String,
    /// font-palette 属性（css-fonts-4 §font-palette-prop：`normal | light |
    /// dark | <dashed-ident> | palette-mix(...)`，Inherited: yes，Initial:
    /// normal）。computed 存 keyword、--dashed-ident 或 palette-mix 原文
    /// （单层 `calc(<percentage> * <number>)` 折叠后）。
    /// <https://drafts.csswg.org/css-fonts-4/#font-palette-prop>
    pub font_palette: String,
    /// animation-timeline 属性（css-scroll-animations-1 §animation-timeline：
    /// `auto | none | <dashed-ident> | scroll(...) | view(...)`，Inherited:
    /// no，Initial: auto）。computed 存 keyword、--dashed-ident 或
    /// scroll()/view() 原文（长度叶直接求值后）。
    /// <https://drafts.csswg.org/css-scroll-animations-1/#animation-timeline>
    pub animation_timeline: String,
    /// scroll-timeline-name 属性（css-scroll-animations-1 §scroll-timeline-name：
    /// `none | <dashed-ident>#`，Inherited: no，Initial: none）。
    pub scroll_timeline_name: Vec<String>,
    /// scroll-timeline-axis 属性（`<axis>#`，Initial: block）。
    pub scroll_timeline_axis: Vec<String>,
    /// view-timeline-name 属性（Initial: none）。
    pub view_timeline_name: Vec<String>,
    /// view-timeline-axis 属性（Initial: block）。
    pub view_timeline_axis: Vec<String>,
    /// view-timeline-inset 属性（`[auto | <length-percentage>]{1,2}#`，
    /// Initial: auto；逐段 canonical 指定文本）。
    pub view_timeline_inset: Vec<String>,
    /// timeline-scope 属性（`none | all | <dashed-ident>#`，Initial: none）。
    pub timeline_scope: Vec<String>,

    // ── Grid ──
    /// grid-template-columns 属性。
    /// 存储 CSS 原始值字符串，在布局转换时解析。
    pub grid_template_columns: Option<String>,
    /// grid-template-columns 的 `subgrid` 文法 raw-only 侧槽（刀 k380，
    /// css-grid-2 §subgrids——k376 StretchSizeSlots 同型：subgrid 声明值只落
    /// 本槽，typed 槽保持声明缺席态＝级联回落与布局世界同 k380 前逐字节恒等；
    /// gCS resolved 通道消费本槽。与 typed 槽 last-wins 互斥翻转，写入点唯一
    /// （apply.rs routing）。
    /// <https://drafts.csswg.org/css-grid-2/#subgrids>
    pub grid_template_columns_subgrid: Option<String>,
    /// grid-template-rows 属性。
    pub grid_template_rows: Option<String>,
    /// grid-template-rows 的 `subgrid` 文法 raw-only 侧槽（同
    /// [`ComputedStyle::grid_template_columns_subgrid`]）。
    pub grid_template_rows_subgrid: Option<String>,
    /// grid-auto-flow 属性。
    pub grid_auto_flow: GridAutoFlowValue,
    /// grid-column-start 属性。
    pub grid_column_start: GridLineValue,
    /// grid-column-end 属性。
    pub grid_column_end: GridLineValue,
    /// grid-row-start 属性。
    pub grid_row_start: GridLineValue,
    /// grid-row-end 属性。
    pub grid_row_end: GridLineValue,
    /// grid-auto-rows 属性。
    /// 存储 CSS 原始值字符串，在布局转换时解析。
    pub grid_auto_rows: Option<String>,
    /// grid-auto-columns 属性。
    /// 存储 CSS 原始值字符串，在布局转换时解析。
    pub grid_auto_columns: Option<String>,
    /// grid-template-areas 属性。
    /// 存储 CSS 原始值字符串（如 '"header header" "sidebar main"'），
    /// 在布局转换时解析为区域映射。
    pub grid_template_areas: Option<String>,
    /// grid-lanes-direction 属性（CSS Grid Lanes tentative）。
    /// 存储 specified 保序串（'row track-reverse fill-reverse' 原样），
    /// None = 初始 column；computed 串化 canonical 化由 engine 序列化臂做。
    pub grid_lanes_direction: Option<String>,
    /// grid-lanes-pack 属性（CSS Grid Lanes tentative），None = 初始 normal。
    pub grid_lanes_pack: Option<String>,
    /// fit-tolerance 属性（CSS Grid Lanes tentative），规范化串（'0'→'0px'），
    /// None = 初始 normal。
    pub fit_tolerance: Option<String>,
    /// flow-tolerance 属性（CSS Grid Lanes tentative），None = 初始 normal。
    pub flow_tolerance: Option<String>,

    // ── 定位 ──
    /// top 属性。
    pub top: LengthValue,
    /// right 属性。
    pub right: LengthValue,
    /// bottom 属性。
    pub bottom: LengthValue,
    /// left 属性。
    pub left: LengthValue,
    /// z-index 属性。
    pub z_index: ZIndexValue,

    // ── CSS Anchor Positioning（css-anchor-position-1）──
    /// `anchor-name` 属性（锚声明列表，小写原文存储——解析/校验/布局期区域计算
    /// 单点在 engine `dom_bindings::anchor_props`/`position_area`，样式承载只存
    /// 原文；None = 未声明）。非继承。
    pub anchor_name: Option<Box<str>>,
    /// `position-anchor` 属性（默认锚名，小写原文；None = auto/未声明）。
    pub position_anchor: Option<Box<str>>,
    /// `position-area` 属性（canonical 串原文；None = none/未声明）。
    pub position_area: Option<Box<str>>,
    /// `position-try-fallbacks` 属性原文（css-anchor-position-1
    /// §position-try-fallbacks；none/空 → None）。布局期 fallback 机制未建模
    ///（anchor_pos pass 对非 None 声明不介入——内置 flip 需区域溢出检查 +
    /// last-successful 状态机，custom `--pt` 需 shim 期 fallback 应用引擎），
    /// 声明承载供门控与后续 fallback 引擎消费。非继承。
    pub position_try_fallbacks: Option<Box<str>>,
    /// `position-try-order` 属性原文（css-anchor-position-1 §position-try-order；
    /// normal/空 → None 语义同未声明；五关键字文法校验单点在 engine
    /// dom_bindings::anchor_props）。非继承。
    pub position_try_order: Option<Box<str>>,
    /// `top: anchor(...)` 声明原文（css-anchor-position-1 §anchor；仅含
    /// `anchor(` 函数形的声明承载——布局期 anchor_pos pass 求值后回填 inset，
    /// 本字段置位时对应 inset 槽存 Auto。None = 非 anchor() 声明/未声明）。
    /// 非继承。
    pub anchor_inset_top: Option<Box<str>>,
    /// `right: anchor(...)` 声明原文（同 [`ComputedStyle::anchor_inset_top`]）。
    /// 非继承。
    pub anchor_inset_right: Option<Box<str>>,
    /// `bottom: anchor(...)` 声明原文（同 [`ComputedStyle::anchor_inset_top`]）。
    /// 非继承。
    pub anchor_inset_bottom: Option<Box<str>>,
    /// `left: anchor(...)` 声明原文（同 [`ComputedStyle::anchor_inset_top`]）。
    /// 非继承。
    pub anchor_inset_left: Option<Box<str>>,
    /// `anchor-size()` 尺寸槽声明原文按槽承载（css-anchor-position-1 §4；仅含
    /// `anchor-size(` 平衡函数形的声明——布局期 anchor_pos pass 求值 used 值回填
    /// 宽高，本槽置位时对应尺寸槽存初始 Auto。None = 页面无任何 anchor-size
    /// 尺寸声明零成本）。margin 槽承载挂账（FIXME: gCS 读出静态路径
    /// GENERATION_CACHE 级联无布局几何，used margin 回写需跨通道布线——
    /// anchor-size-001 margin 段语料待专刀）。非继承。
    pub anchor_size_slots: Option<Box<AnchorSizeSlots>>,

    /// `calc-size()` 非 definite 值声明原文按槽承载（css-values-5 §8 `calc-size()`；
    /// 仅 basis 非 definite px 的 `size` 词元形——intrinsic 关键词/`%`/嵌套
    /// indefinite，used-value 期依布局语境求值。definite sum 与 definite px
    /// basis 代换形在写面直接落 Calc 槽不经此承载）。布局期 calc_size pass
    /// 解析 basis→px 后写 taffy 尺寸；本槽置位不改变尺寸槽声明值（保持级联
    /// 原样，与 anchor_size_slots 同口径）。None = 页面无该形声明零成本。非继承。
    pub calc_size_slots: Option<Box<CalcSizeSlots>>,

    /// `stretch()` 尺寸槽声明内参原文按槽承载（css-sizing-4
    /// §funcdef-width-stretch `stretch( <length-percentage [0,∞]> )`——六尺寸
    /// 属性计算值保留 `stretch(内参)` 声明形（cssom-1 非 resolved value 特例
    /// 集，gCS 计算值 = 内参 font-relative 解析后 wrapper 回显）。
    /// typed 尺寸槽不落内参近似值（布局保持既有缺省路径零漂移），仅声明
    /// 存活承载（anchor_size_slots 同构）。None = 页面无该形声明零成本。
    /// 非继承。
    pub stretch_size_slots: Option<Box<StretchSizeSlots>>,

    /// interpolate-size 计算值（css-values-5 §interpolate-size：
    /// `numeric-only | allow-keywords`，初始 numeric-only）——G1a 刀存储站，
    /// gCS `interpolate-size` 回读消费（interpolate-size-computed 语料）。
    /// 非继承。
    pub interpolate_size: InterpolateSize,

    // ── Overflow ──
    /// overflow-x 属性。
    pub overflow_x: OverflowValue,
    /// overflow-y 属性。
    pub overflow_y: OverflowValue,
    /// overflow-clip-margin 属性（CSS Overflow 3 §3）。仅对 `overflow:clip` 生效：
    /// 决定裁剪边基准盒（content/padding/border）+ 向外扩展长度。初值 = padding-box / 0
    ///（与既有 overflow 裁剪到 padding-box 一致，零行为变更）。
    pub overflow_clip_margin: OverflowClipMarginValue,

    // ── Aspect Ratio ──
    /// aspect-ratio 属性（width / height 比值），None 表示未声明显式 ratio。
    pub aspect_ratio: Option<f32>,
    /// R2440：aspect-ratio 是否含 `auto` 关键字（`auto` / `auto <ratio>`）。
    /// CSS Sizing 4：`auto` 优先用 replaced 元素固有比，`<ratio>` 仅在 auto 无固有比时 fallback。
    /// apply_replaced_element_sizing 据 auto + img_intrinsic_sizes 覆盖 taffy aspect_ratio 为固有比。
    pub aspect_ratio_auto: bool,
    /// aspect-ratio 解析声明分量原形 (w, h)——串化保形（`3 / 9` 不折算
    /// `0.3333 / 1`；kc5r100 刀 β P06 random-computed 钉面，css-sizing-4
    /// §serialize-a-ratio Chrome 返原形）。仅解析写入；动画插值写合并值时
    /// 清空（串化回落 `r / 1` 规范形，刀 FAM-F 形不变）。
    pub aspect_ratio_wh: Option<(f32, f32)>,

    // ── Cursor ──
    /// cursor 属性。
    pub cursor: CursorValue,

    // ── Transforms ──
    /// transform 属性。
    pub transform: zero_css_parser::values::TransformValue,
    /// transform-origin X 分量。
    pub transform_origin_x: LengthValue,
    /// transform-origin Y 分量。
    pub transform_origin_y: LengthValue,
    /// transform-origin Z 分量（css-transforms-1 §transform-origin-property 三值形
    /// `<length>` 位——k281 文法单源 [`values::parse_transform_origin`]；无声明
    /// None，串化/几何消费省略 z。仅长度位，文法无百分比）。
    pub transform_origin_z: Option<LengthValue>,
    /// R4109：author 是否声明过 transform-origin——CSS Transforms 1 §transform-origin：
    /// SVG 元素（无关联 CSS 布局盒）的 transform-origin **初始 used value = 0 0**（非
    /// 50% 50%）。声明显式值（含 50% 50%）照常按参考框解析；未声明时 svg 侧消费方
    /// （collect_css_transforms）用 0 0。html 侧消费方（compute_transform_matrix）不受影响
    ///（html 元素有布局盒，初始 50% 50% 语义正确）。
    pub transform_origin_declared: bool,
    // ── R4201（css-transforms-2 §individual-transforms）：独立变换属性 ──
    /// `translate` 属性（`none | <length-percentage> [<length-percentage> <length>?]`）。
    /// None = 未声明/none。合成顺序见 compute_transform_matrix_with_ref_box。
    pub individual_translate: Option<zero_css_parser::values::TransformFunction>,
    /// `rotate` 属性（`none | <angle> | [x|y|z|<number>{3}] && <angle>`）。
    pub individual_rotate: Option<zero_css_parser::values::TransformFunction>,
    /// `scale` 属性（`none | <number> [<number> <number>?]?`）。
    pub individual_scale: Option<zero_css_parser::values::TransformFunction>,
    // ── CSS Motion Path（css-motion-1 offset 簇，非继承；wptfyi-css offset-* 刀）──
    /// `offset-path` 属性（`none | <offset-path-value>`；首片 none|path()，path 原文
    /// 存储——ray()/基本形状文法 bail 解析失败回落 supports 假，后置刀）。
    /// None = 未声明/none。
    pub offset_path: Option<String>,
    /// `offset-distance` 属性（`<length-percentage>`；计算值期 font 相对长度绝对化、
    /// % 保留到渲染期）。None = 未声明（初始 0px）。
    pub offset_distance: Option<LengthValue>,
    /// `offset-rotate` 属性（`auto | reverse | <angle> | auto <angle>`）。None =
    /// 未声明（初始 auto）。
    pub offset_rotate: Option<OffsetRotateValue>,
    /// `offset-anchor` 属性（`auto | <position>`；<position> 文法与 transform-origin
    /// 同构，(x, y) 各一 LengthValue，% 保留）。None = 未声明/auto。
    pub offset_anchor: Option<(LengthValue, LengthValue)>,
    /// `offset-position` 属性（`normal | auto | <position>`，css-motion-1；初始
    /// normal）。None = 未声明（初始 normal）。
    pub offset_position: Option<OffsetPositionValue>,
    /// transform-box 值（CSS Transforms 1，非继承；默认 view-box）。
    pub transform_box: TransformBoxValue,
    /// stroke-width 值（SVG2 presentation，非继承；LengthValue，百分比/number 由消费侧按
    /// viewport 对角线/用户单位解析）。
    pub stroke_width: LengthValue,
    /// R4280：`fill` 值（SVG2 presentation paint，V1 色值子集——ColorValue；None =
    /// 未声明（authored attr / resvg 缺省 black 生效）。继承语义 V1 不做，见 apply arm 注。
    pub fill: Option<zero_css_parser::values::ColorValue>,
    /// R5187：`stroke` 值（SVG2 presentation paint，V1 色值子集，与 fill 同型；None =
    /// 未声明（authored attr / SVG 缺省 none 生效）。继承语义 V1 不做，同 fill）。
    pub stroke: Option<zero_css_parser::values::ColorValue>,
    /// perspective 属性。
    pub perspective: LengthValue,
    /// perspective-origin X 分量。
    pub perspective_origin_x: LengthValue,
    /// perspective-origin Y 分量。
    pub perspective_origin_y: LengthValue,
    /// transform-style 属性。
    pub transform_style: TransformStyleValue,
    /// backface-visibility 属性。
    pub backface_visibility: BackfaceVisibilityValue,

    // ── Transitions ──
    /// transition-property 属性（逗号分隔的属性名列表）。
    pub transition_property: Vec<String>,
    /// transition-duration 属性（逗号分隔的秒数列表）。
    pub transition_duration: Vec<f64>,
    /// transition-timing-function 属性（逗号分隔的时间函数列表）。
    pub transition_timing_function: Vec<zero_css_parser::values::TimingFunctionValue>,
    /// transition-delay 属性（逗号分隔的秒数列表）。
    pub transition_delay: Vec<f64>,
    /// transition-behavior 属性（与 transition-property 逐位对齐的关键字列表）。
    /// https://drafts.csswg.org/css-transitions-2/#transition-behavior-property
    pub transition_behavior: Vec<String>,

    // ── Animations ──
    /// animation-name 属性（逗号分隔的动画名列表）。
    pub animation_name: Vec<String>,
    /// animation-duration 属性（逗号分隔的秒数列表）。
    pub animation_duration: Vec<f64>,
    /// animation-timing-function 属性（逗号分隔的时间函数列表）。
    pub animation_timing_function: Vec<zero_css_parser::values::TimingFunctionValue>,
    /// animation-delay 属性（逗号分隔的秒数列表）。
    pub animation_delay: Vec<f64>,
    /// animation-iteration-count 属性（逗号分隔的迭代次数列表）。
    /// None 表示 infinite。
    pub animation_iteration_count: Vec<Option<f64>>,
    /// animation-direction 属性（逗号分隔的方向列表）。
    pub animation_direction: Vec<zero_css_parser::values::AnimationDirectionValue>,
    /// animation-fill-mode 属性（逗号分隔的填充模式列表）。
    pub animation_fill_mode: Vec<zero_css_parser::values::AnimationFillModeValue>,
    /// animation-play-state 属性（逗号分隔的播放状态列表）。
    pub animation_play_state: Vec<zero_css_parser::values::AnimationPlayStateValue>,
    /// animation-composition 属性（逗号分隔的合成操作列表，css-animations-2）。
    pub animation_composition: Vec<zero_css_parser::values::AnimationCompositionValue>,
    /// animation-range-start 槽（css-scroll-animations-1
    /// §view-timelines-ranges）：逐段 canonical 指定文本（逗号已剥离；
    /// gCS computed 通道逐段变换 em→px/calc 折叠后重判侧别省略）。
    pub animation_range_start: Vec<String>,
    /// animation-range-end 槽（存储与 computed 变换同 [`Self::animation_range_start`]，
    /// 省略阈值为 100%）。
    pub animation_range_end: Vec<String>,
    /// timeline-trigger-active-range-start 槽（css-animations-2 §timeline-trigger）。
    pub timeline_trigger_active_range_start: Vec<String>,
    /// timeline-trigger-active-range-end 槽。
    pub timeline_trigger_active_range_end: Vec<String>,
    /// timeline-trigger-activation-range-start 槽。
    pub timeline_trigger_activation_range_start: Vec<String>,
    /// timeline-trigger-activation-range-end 槽。
    pub timeline_trigger_activation_range_end: Vec<String>,
    /// timeline-trigger-name 属性（css-animations-2 §animation-trigger）。
    pub timeline_trigger_name: Vec<String>,
    /// timeline-trigger-source 属性。
    pub timeline_trigger_source: Vec<String>,
    /// trigger-scope 属性。
    pub trigger_scope: Vec<String>,
    /// animation-trigger 属性。
    pub animation_trigger: Vec<String>,

    // ── Scroll Snap ──
    /// scroll-snap-type 属性。
    pub scroll_snap_type: ScrollSnapType,
    /// scroll-snap-align 属性。
    pub scroll_snap_align: ScrollSnapAlign,
    /// scroll-snap-stop 属性。
    pub scroll_snap_stop: ScrollSnapStop,
    /// scroll-margin-top 属性（px）。
    pub scroll_margin_top: f32,
    /// scroll-margin-right 属性（px）。
    pub scroll_margin_right: f32,
    /// scroll-margin-bottom 属性（px）。
    pub scroll_margin_bottom: f32,
    /// scroll-margin-left 属性（px）。
    pub scroll_margin_left: f32,
    /// scroll-padding-top 属性。
    pub scroll_padding_top: ScrollPadding,
    /// scroll-padding-right 属性。
    pub scroll_padding_right: ScrollPadding,
    /// scroll-padding-bottom 属性。
    pub scroll_padding_bottom: ScrollPadding,
    /// scroll-padding-left 属性。
    pub scroll_padding_left: ScrollPadding,

    // ── Container Query ──
    /// container-type 属性。
    pub container_type: ContainerType,
    /// container-name 属性。
    pub container_name: Option<String>,

    // ── Counters / Content / Quotes ──
    /// counter-reset 属性。
    pub counter_reset: Vec<CounterActionValue>,
    /// counter-increment 属性。
    pub counter_increment: Vec<CounterActionValue>,
    /// counter-set 属性。
    pub counter_set: Vec<CounterActionValue>,
    /// content 属性。
    pub content: ContentComputedValue,
    /// quotes 属性。
    pub quotes: QuotesComputedValue,

    // ── Page Break ──
    /// page-break-before 属性。
    pub page_break_before: PageBreakValue,
    /// page-break-after 属性。
    pub page_break_after: PageBreakValue,
    /// page-break-inside 属性。
    pub page_break_inside: PageBreakValue,

    // ── 其他 ──
    /// box-decoration-break 属性。
    pub box_decoration_break: BoxDecorationBreakValue,
    /// image-rendering 属性。
    pub image_rendering: ImageRenderingValue,
    /// scroll-behavior 属性（CSSOM View §scroll-behavior）。
    pub scroll_behavior: ScrollBehaviorValue,
    /// isolation 属性。
    pub isolation: IsolationValue,
    /// overlay 属性（CSS Position 4，top layer 成员标记）。
    pub overlay: OverlayValue,

    // ── Break ──
    /// break-inside 属性。
    pub break_inside: BreakInsideValue,
    /// break-before 属性。
    pub break_before: BreakValue,
    /// break-after 属性。
    pub break_after: BreakValue,

    // ── Column Rule ──
    /// column-rule-width 属性（css-gaps-1 重定义为 `<line-width-list>`；纯值 =
    /// 单段列表，multicol 串化/paint 取单段平宽保形）。
    pub column_rule_width: Vec<zero_css_parser::values::RuleWidthSegment>,
    /// row-rule-width 属性（css-gaps-1 §column-row-rule-width，与 column 同文法）。
    pub row_rule_width: Vec<zero_css_parser::values::RuleWidthSegment>,
    /// column-rule-style 属性（css-gaps-1 重定义为 `<line-style-list>`；纯关键字 =
    /// 单段列表，multicol 串化/paint 取单段平样式保形）。
    pub column_rule_style: Vec<zero_css_parser::values::RuleStyleSegment>,
    /// row-rule-style 属性（css-gaps-1 §column-row-rule-style，与 column 同文法）。
    pub row_rule_style: Vec<zero_css_parser::values::RuleStyleSegment>,
    /// column-rule-color 属性（css-gaps-1 重定义为 `<line-color-list>`；纯色 =
    /// 单段列表，multicol 串化/paint 取单段平色保形）。
    pub column_rule_color: Vec<zero_css_parser::values::RuleColorSegment>,
    /// row-rule-color 属性（css-gaps-1 §column-row-rule-color，与 column 同文法）。
    pub row_rule_color: Vec<zero_css_parser::values::RuleColorSegment>,

    // ── Rule Inset（css-gaps-1 §inset）── 8 longhand 槽（初值 0px 非继承），
    // 槽值 `overlap-join | <length-percentage>`（单位保形指定值，computed 期
    // engine gCS 串化解析 px）。
    /// column-rule-inset-cap-start 属性。
    pub column_rule_inset_cap_start: zero_css_parser::values::RuleInsetComponent,
    /// column-rule-inset-cap-end 属性。
    pub column_rule_inset_cap_end: zero_css_parser::values::RuleInsetComponent,
    /// column-rule-inset-junction-start 属性。
    pub column_rule_inset_junction_start: zero_css_parser::values::RuleInsetComponent,
    /// column-rule-inset-junction-end 属性。
    pub column_rule_inset_junction_end: zero_css_parser::values::RuleInsetComponent,
    /// row-rule-inset-cap-start 属性。
    pub row_rule_inset_cap_start: zero_css_parser::values::RuleInsetComponent,
    /// row-rule-inset-cap-end 属性。
    pub row_rule_inset_cap_end: zero_css_parser::values::RuleInsetComponent,
    /// row-rule-inset-junction-start 属性。
    pub row_rule_inset_junction_start: zero_css_parser::values::RuleInsetComponent,
    /// row-rule-inset-junction-end 属性。
    pub row_rule_inset_junction_end: zero_css_parser::values::RuleInsetComponent,

    // ── Rule Behavior（css-gaps-1 §break/§visibility-items/§overlap）── 非继承
    // discrete 关键字族（初值 normal/normal/row-over-column，消费侧按容器类型
    // 特化 Normal 语义）。
    /// column-rule-break 属性。
    pub column_rule_break: zero_css_parser::values::RuleBreakValue,
    /// row-rule-break 属性。
    pub row_rule_break: zero_css_parser::values::RuleBreakValue,
    /// column-rule-visibility-items 属性。
    pub column_rule_visibility_items: zero_css_parser::values::RuleVisibilityItemsValue,
    /// row-rule-visibility-items 属性。
    pub row_rule_visibility_items: zero_css_parser::values::RuleVisibilityItemsValue,
    /// rule-overlap 属性。
    pub rule_overlap: zero_css_parser::values::RuleOverlapValue,

    // ── Contain ──
    /// contain 属性。
    pub contain: ContainComputedValue,
    /// contain-intrinsic-size 宽度分量（CSS Sizing 4）。仅对 size-containment 元素生效
    ///（contain:size / content-visibility:hidden）。None = 不覆盖（取 size containment 的 0）。
    pub contain_intrinsic_width: Option<LengthValue>,
    /// contain-intrinsic-size 高度分量。语义同 contain_intrinsic_width。
    pub contain_intrinsic_height: Option<LengthValue>,
    /// contain-intrinsic-width 的 `auto` 前缀旗标（css-sizing-4 §8）：computed 值
    /// 保留 `auto <length>` 形（gCS 回显 `auto` 前缀），非继承语义随轴重置/继承。
    pub contain_intrinsic_width_auto: bool,
    /// contain-intrinsic-height 的 `auto` 前缀旗标。语义同 contain_intrinsic_width_auto。
    pub contain_intrinsic_height_auto: bool,

    // ── Interaction / Performance Hint ──
    /// overscroll-behavior-x 属性。
    pub overscroll_behavior_x: OverscrollBehaviorValue,
    /// overscroll-behavior-y 属性。
    pub overscroll_behavior_y: OverscrollBehaviorValue,
    /// touch-action 属性。
    pub touch_action: TouchActionValue,
    /// user-select 属性。
    pub user_select: UserSelectValue,
    /// will-change 属性。
    pub will_change: Vec<WillChangeValue>,
    /// pointer-events 属性。
    pub pointer_events: PointerEventsValue,

    // ── Text (新属性) ──
    /// overflow-wrap 属性。
    pub overflow_wrap: OverflowWrapValue,
    /// text-align-last 属性。
    pub text_align_last: TextAlignLastValue,
    /// text-group-align 属性（CSS Text 4）。
    pub text_group_align: TextGroupAlignValue,
    /// font-variant-numeric 属性。
    pub font_variant_numeric: FontVariantNumericValue,
    /// font-variant-caps 属性。
    pub font_variant_caps: FontVariantCapsValue,
    /// font-variant-east-asian 属性。
    pub font_variant_east_asian: FontVariantEastAsianValue,
    /// font-variant-position 属性。
    pub font_variant_position: FontVariantPositionValue,
    /// font-variant-alternates 属性。
    pub font_variant_alternates: FontVariantAlternatesValue,
    /// `@font-feature-values` 解析后的 OpenType feature；由 StyleSystem 按实际 family 填充。
    pub font_variant_alternates_features: Vec<FontFeatureSetting>,
    /// font-stretch 属性（百分比，normal = 100.0）。
    pub font_stretch: f32,

    // ── Writing Direction / Tab ──
    /// direction 属性。
    pub direction: DirectionValue,
    /// unicode-bidi 属性。
    pub unicode_bidi: UnicodeBidiValue,
    /// tab-size 属性。
    pub tab_size: TabSizeValue,

    // ── Columns ──
    /// column-count 属性。
    pub column_count: ColumnCountComputedValue,
    /// column-width 属性。
    pub column_width: ColumnWidthComputedValue,
    /// column-fill 属性（balance 或 auto）。
    pub column_fill: ColumnFillComputedValue,
    /// column-height 属性（css-multicol-2，固定每列块向高度；Auto = 不固定）。
    pub column_height: ColumnHeightComputedValue,
    /// column-wrap 属性（css-multicol-2，列溢出是否换行到下方列行）。
    pub column_wrap: ColumnWrapComputedValue,
    /// column-span 属性（none 或 all）。`all` 使元素成为 spanner 跨越全宽。
    pub column_span: ColumnSpanComputedValue,

    // ── Object Fit / Filter ──
    /// object-fit 属性。
    pub object_fit: ObjectFitComputedValue,
    /// object-position 属性（CSS Images §3）：替换元素内容在盒内的对齐位置（默认 Center=50% 50%）。
    pub object_position: BackgroundPositionComputedValue,
    /// filter 属性（CSS Filter Effects：`none | <filter-function>+`，多函数列表；空 Vec = none）。
    pub filter: Vec<FilterComputedValue>,
    /// backdrop-filter 属性（对元素背后内容应用滤镜；多函数列表；空 Vec = none）。
    pub backdrop_filter: Vec<FilterComputedValue>,

    // ── UI Appearance ──
    /// appearance 属性。
    pub appearance: AppearanceComputedValue,
    /// accent-color 属性。
    pub accent_color: AccentColorComputedValue,
    /// caret-color 属性。
    pub caret_color: CaretColorComputedValue,
    /// caret-shape 属性（css-ui-4 §5.2.3，继承）。
    pub caret_shape: CaretShapeComputedValue,
    /// mix-blend-mode 属性。
    pub mix_blend_mode: MixBlendModeComputedValue,
    /// scrollbar-width 属性。
    pub scrollbar_width: ScrollbarWidthComputedValue,
    /// scrollbar-gutter 属性。
    pub scrollbar_gutter: ScrollbarGutterComputedValue,

    // ── Text Wrap / Hyphens / Line Clamp ──
    /// text-wrap 属性。
    pub text_wrap: TextWrapComputedValue,
    /// hyphens 属性。
    pub hyphens: HyphensComputedValue,
    /// line-clamp 属性。
    pub line_clamp: LineClampComputedValue,
    /// `text-box-trim` 属性（CSS Inline Layout 3 §4.2，非继承）。
    pub text_box_trim: super::TextBoxTrimValue,
    /// `text-box-edge` 属性（CSS Inline Layout 3 §4.2，继承）。
    pub text_box_edge: super::TextBoxEdgeValue,

    /// R3768：line-clamp 值是否来自 legacy `-webkit-line-clamp` 别名。legacy -webkit-box
    /// 语义（逐 flex item clamp，与本仓跨块累计 clamp 不同）下跨块 pass 跳过，避免
    /// webkit-line-clamp-008/009 类用例被误 clamp（其 ref 为不 clamp 全内容）。
    pub line_clamp_legacy_webkit: bool,

    /// R5401：元素是否为 legacy `-webkit-box` 水平语义映射出的 flex 容器（R3798
    /// `-webkit-box`→flex 且胜者即映射值，cascade 置合成键 `-webkit-box-flex-origin`
    /// → inheritance 据此置位）。legacy box 的 item 对齐只由 `-webkit-box-align`
    /// 控制，现代 `align-self` 不适用——layout 侧抑制子项 align_self
    /// （flexbox-safe-overflow-position-006：「align-self:safe has no effect on -webkit-box」）。
    pub legacy_webkit_box_flex: bool,

    /// css-flexbox-2 §5.2：flex-wrap 胜出值含 `balance` 修饰（刀 k38414）。wrap 分量存
    /// `flex_wrap`（balance 单独出现时为 Wrap）；legacy `-webkit-box` 容器不消费
    ///（webkit-box-no-balance：flex-wrap 不适用 legacy box）。
    pub flex_wrap_balanced: bool,
    /// css-flexbox-2 §6.1 flex-line-count：balance 行数下限（刀 k38414）。仅 multi-line
    /// flex 容器生效；initial 1。
    pub flex_line_count: u32,

    // ── Background Image / Position / Repeat / Size / Attachment ──
    /// background-image 属性（支持多图层，CSS 规范渲染顺序为逆序）。
    pub background_image: Vec<BackgroundImageComputedValue>,
    /// background-position 属性。
    pub background_position: Vec<BackgroundPositionComputedValue>,
    /// background-repeat 属性。
    pub background_repeat: Vec<BackgroundRepeatComputedValue>,
    /// background-size 属性。
    pub background_size: Vec<BackgroundSizeComputedValue>,
    /// background-attachment 属性（R4350：多图层逐层，CSS Backgrounds §3.1）。
    pub background_attachment: Vec<BackgroundAttachmentComputedValue>,
    /// background-clip 属性。
    /// R4528：逐层 background-clip（层数与 background_image 图层数按 `i % len` 对齐；
    /// background-color 取末层 clip 绘制）。
    pub background_clip: Vec<BackgroundClipComputedValue>,
    /// background-blend-mode 属性（R5267：逐层混合模式列表，css-compositing-1
    /// §background-blend-mode；列表 top-first 与 background_image 图层按 `i % len`
    /// 配对循环补齐，background-color 为最底层 backdrop）。
    pub background_blend_mode: Vec<MixBlendModeComputedValue>,
    /// background-origin 属性。
    pub background_origin: BackgroundOriginComputedValue,
    /// corner-shape 属性（CSS Borders 4 §corner-shaping，R4248）。
    pub corner_shape: CornerShapeComputedValue,
    /// border-shape 属性（CSS Borders 4 §7：`none | [ <basic-shape> <geometry-box>? ]{1,2}`，
    /// R4534 slice 1）。none = 常规边框；活跃时 border-radius 视为 0、常规 4 边绘制
    /// 抑制，边框改为形状描边（stroke mode）或内外形状间填充（fill mode）。
    pub border_shape: BorderShapeComputedValue,
    /// border-image-source 属性。
    pub border_image_source: BorderImageSourceComputedValue,
    /// border-image-slice 属性。
    pub border_image_slice: BorderImageSliceComputedValue,
    /// border-image-width 属性。
    pub border_image_width: BorderImageWidthComputedValue,
    /// border-image-repeat 属性。
    pub border_image_repeat: BorderImageRepeatComputedValue,
    /// border-image-outset 属性。
    pub border_image_outset: BorderImageOutsetComputedValue,
    /// mask-border-source 属性（css-masking-1 §3.4：`none | <image>`，非继承；
    /// 文法与 border-image-source 同构，复用同一 computed 类型）。
    pub mask_border_source: BorderImageSourceComputedValue,
    /// mask-border-slice 属性（css-masking-1 §3.5：`[<length-percentage>|<number>]{1,4} && fill?`，
    /// 非继承；初值 0，与 border-image-slice（100%）不同）。
    pub mask_border_slice: BorderImageSliceComputedValue,
    /// mask-border-width 属性（css-masking-1 §3.6：`[<length-percentage>|<number>|auto]{1,4}`，
    /// 非继承；初值 auto，与 border-image-width（1）不同）。
    pub mask_border_width: BorderImageWidthComputedValue,
    /// mask-border-repeat 属性（css-masking-1 §3.8：`[stretch|repeat|round|space]{1,2}`，非继承）。
    pub mask_border_repeat: BorderImageRepeatComputedValue,
    /// mask-border-outset 属性（css-masking-1 §3.7：`[<length>|<number>]{1,4}`，非继承）。
    pub mask_border_outset: BorderImageOutsetComputedValue,
    /// text-shadow 属性（CSS Text Decoration §3：`none | <shadow>#`，多阴影列表；空 Vec = none）。
    pub text_shadow: Vec<TextShadowComputedValue>,
    /// box-shadow 属性（CSS Backgrounds §7.2：<shadow>#，多阴影列表；空 Vec = none）。
    pub box_shadow: Vec<BoxShadowComputedValue>,
    /// clip-path 属性。
    pub clip_path: ClipPathComputedValue,
    /// clip-rule 属性（css-masking-1 §the-clip-rule：`nonzero | evenodd`，
    /// inherited；计算值枚举，渲染联动未建模）。
    pub clip_rule: ClipRuleComputedValue,
    /// SVG 几何/描边注册面存储（css-svg-2 §geometry cx/cy/r/rx/ry/x/y
    /// `<length-percentage>` 初始 0 + fill-stroke stroke-dasharray 初始 none /
    /// stroke-dashoffset 初始 0——RANDOM3a 刀 supports 注册面配套：initial/
    /// apply_initial 合同承载，渲染联动未建模——FIXME: SVG 几何渲染挂账）。
    pub svg_geometry: SvgGeometryComputed,
    /// shape-outside 属性（css-shapes-1 §3：浮动周边环绕形状）。
    pub shape_outside: ShapeOutsideComputedValue,
    /// shape-margin 属性（css-shapes-1 §shape-margin-property：浮动元素形状
    /// 外边距，非负 `<length-percentage>`，em 按字号绝对化、% 保留）。
    pub shape_margin: LengthValue,
    /// shape-image-threshold 属性（css-shapes-1 §shape-image-threshold-property：
    /// 形状图阈值，`<number> | <percentage>`，computed 钳 [0,1]、pct 折算 /100）。
    pub shape_image_threshold: f64,
    /// clip 属性（已弃用的 CSS2 裁剪属性，仅对绝对定位元素生效）。
    pub clip: ClipRectComputedValue,
    /// mask-image 属性（支持多图层，格式与 background-image 相同）。
    pub mask_image: Vec<BackgroundImageComputedValue>,
    /// mask-mode 属性（alpha/luminance/match-source）。
    pub mask_mode: MaskModeComputedValue,
    /// mask-position 属性（css-masking-1 §5.3——文法同 background-position，
    /// 复用其计算值类型与串化）。
    pub mask_position: Vec<BackgroundPositionComputedValue>,
    /// mask-size 属性（css-masking-1 §5.3——文法同 background-size）。
    pub mask_size: Vec<BackgroundSizeComputedValue>,
    /// mask-repeat 属性（css-masking-1 §5.3——文法同 background-repeat）。
    pub mask_repeat: Vec<BackgroundRepeatComputedValue>,
    /// mask-clip 属性（css-masking-1 §5.4——geometry-box | no-clip）。
    pub mask_clip: Vec<MaskClipComputedValue>,
    /// mask-origin 属性（css-masking-1 §5.5——geometry-box）。
    pub mask_origin: Vec<MaskGeometryBoxComputedValue>,
    /// mask-composite 属性（css-masking-1 §5.6 合成算子）。
    pub mask_composite: Vec<MaskCompositeComputedValue>,
    /// `::before` 伪元素的计算样式（无匹配规则时为 None；由 style-system 计算，
    /// layout 据此在元素内容前合成生成盒）。伪元素不参与继承传播（继承构造全新 default）。
    pub before_pseudo: Option<Box<ComputedStyle>>,
    /// `::after` 伪元素的计算样式（语义同 `before_pseudo`，合成在元素内容后）。
    pub after_pseudo: Option<Box<ComputedStyle>>,
    /// `::marker` 伪元素的计算样式（CSS Lists 3；仅 `<li>` 计算，继承自本元素 → 默认
    /// color 等同本元素，paint_list_marker 据此应用 `::marker { color/content }` 覆盖）。
    pub marker_pseudo: Option<Box<ComputedStyle>>,
    /// `::placeholder` 伪元素的计算样式（css-pseudo-4 §4；仅带非空 placeholder 属性的
    /// 文本类 input/textarea 计算，继承自本元素）。R5051 仅消费 color——作者 color
    /// 覆盖 engine 占位文本的 UA 灰兜底；仅 color 改变时存储（≡ R3867 ::marker 门，
    /// 避免每输入框一份样式快照）。
    pub placeholder_pseudo: Option<Box<ComputedStyle>>,
    /// k244：::placeholder 槽作者 color 显式性位——paint 消费门（engine 占位字形色）。
    /// 槽 font 位入门后 `placeholder_pseudo: Some` 不再蕴含作者 color（font-only/
    /// bg-only 页形槽携宿主继承色），占位文本 UA 灰兜底（chromium #757575 同值）按
    /// 本位回落：true＝作者 color 声明在场（值差或 collect 探针实证），paint 消费槽
    /// color；false＝UA 灰。非可观察 CSS 值（仅渲染消费门）。非继承；随槽存储门
    /// 同帧重算（attach_pseudo_elements 每元素重挂）。
    pub placeholder_color_authored: bool,
    /// `::selection` 伪元素的计算样式（css-pseudo-4 §highlight-selectors；仅文本类
    /// input/textarea 计算，继承自本元素）。R5052 仅消费 color + background-color——
    /// paint 侧脚本化选区（reftest harness 回流）按其绘制选中行高亮与字形色；仅二者
    /// 改变时存储（≡ R3867 ::marker 门）。UA 默认高亮色未实现：无作者规则不存储不绘制。
    pub selection_pseudo: Option<Box<ComputedStyle>>,
    /// R4257（CSS Overflow 5）：`scroll-marker-group` + `::scroll-marker-group` 伪样式
    /// 合一载荷（单指针，帧体量纪律）。None = 无组盒；Some = side（before/after）+ 伪
    /// 计算样式（layout 生成组盒 / paint 伪样式绘制）。
    pub scroll_marker_group: Option<Box<ScrollMarkerGroupPseudo>>,
    /// R4261（CSS Overflow 5 §scroll-marker）：`::scroll-marker` per-item 伪样式——
    /// 滚动容器**子元素** owner-存储（::marker 同型，仅 content 非 normal 时存储）。
    /// 布局侧据其合成组盒内 per-item 伪盒，paint 以伪样式绘制。
    pub scroll_marker_pseudo: Option<Box<ComputedStyle>>,
    /// R4262（CSS Overflow 5 §scroll-buttons）：`::scroll-button(<direction>)` per-direction
    /// 伪样式（单指针载荷，R3867 帧体量纪律）。None = 无按钮盒。
    pub scroll_buttons: Option<Box<ScrollButtonsPseudo>>,
    /// `::first-letter` 伪元素的计算样式（CSS2 §5.12.2）。仅当级联存在 `::first-letter`
    /// 声明且**样式可 paint 侧应用**（当前切片：color 与元素不同）时存储。
    /// paint 侧把块容器首个文本片段的首字符按本样式绘制（不改几何——font/metrics
    /// 类属性需 IFC 分词切片，FIXME 挂账）。伪元素不参与继承传播。
    pub first_letter_pseudo: Option<Box<ComputedStyle>>,
    /// 管线已为该块容器合成 `initial-letter` 浮动盒（首字母已从正文节点剥离）；
    /// paint 侧据此跳过常规 `::first-letter` 着色，避免误染剩余正文首字符，同时保留
    /// `first_letter_pseudo` 供 `getComputedStyle(el, "::first-letter")` 读取。
    pub initial_letter_synthesized: bool,
    /// R5258（CSS2 §5.12.1）：`::first-line` 伪元素的计算样式。仅当级联存在
    /// `::first-line` 声明且 color 与元素不同时存储（切片 1：color 面；bg/font
    /// 类属性 FIXME 挂账）。paint 侧把块容器首格式行（行组 line_top == 组内最小）
    /// 上 color 未显式覆盖（解析值 == 元素值 ≈ 继承）的 inline 后代字形按本样式
    /// 绘制。伪元素不参与继承传播。
    pub first_line_pseudo: Option<Box<ComputedStyle>>,
    /// k136（css-shadow-1 §5.4 缀后伪元素 × css-pseudo-4 异种伪元素）：低频伪元素
    /// 槽合一载荷（单指针，R3867 帧体量纪律——8 个独立 `Option<Box>` 字段会把
    /// ComputedStyle 撑大 64B/元素，Vec 仅在存储门命中时分配）。键 = 归一小写
    /// 伪元素名，函数形带实参（`highlight(name)`，与
    /// [`crate::matcher::selector_pseudo_element`] 产出同形）：`backdrop`/
    /// `details-content`/`file-selector-button`/`grammar-error`/`highlight(name)`/
    /// `search-text`/`spelling-error`/`target-text`。存储门 = 伪样式 color 与
    /// originating 元素相异或背景非透明（k135 三门同型——background 非 inherited
    /// 不可比 elem_style，R5052 陷阱同型）。消费面 = gCS 第二参投影读取
    /// （engine `serialize_pseudo_element_property` 按 exact-key 查表；实参不匹配
    /// ＝槽 miss 回落 originating 元素值）。无 paint/布局消费（伪盒未生成，
    /// ::part 伪元素盒布局域 FIXME(k136+) 挂账）。伪元素不参与继承传播。
    pub other_pseudos: Option<Box<Vec<(Box<str>, Box<ComputedStyle>)>>>,
    /// css-variables-1：本元素的自定义属性（`--name` → 级联胜者指定值，var() 未替换——
    /// 使用点经 [`resolve_var`](crate::resolve_var) 完整解析）。继承属性：子元素共享父链
    /// Arc（自身声明覆盖时才重建）。供 getComputedStyle `--` 查询暴露（R5114）。
    pub custom_properties: CustomProperties,
    /// k286（css-properties-values-api-1 invalid at computed-value time）：本元素
    /// typed 站分型失败的注册自定义属性名——表键已裁（k248 ④ drop）。engine gCS
    /// 读形消费两点：直读面落既有 computed_value「无声明值→initial」兜底
    /// （registered 属性自身计算值＝initial，registered-property-cssom 判例
    /// 「banana→0px」）、替换视图剔除该名（消费端 var() 替换失败 → IACVT 传播
    /// ——var-reference-registered-properties 判例「invalid 声明的 registered 属性
    /// 被未注册消费端引用得空串」）。继承侧不受扰：后代 gather initial 兜底＝
    /// registered-properties-inheritance 判例「显式继承 invalid 父得 initial」。
    /// 与表键缺席可区分（未声明/合法空值≠分型失败），故以旁表承载。非继承；
    /// 每元素重算。
    /// <https://drafts.css-houdini.org/css-properties-values-api-1/#registering-custom-properties>
    pub typed_invalid_custom_props: Vec<String>,
    /// 刀 k38351（wptfyi-css）：离散关键字属性通用槽位（keyword_extras 文法表族——
    /// text-underline-position、baseline-source、alignment-baseline、dominant-baseline、
    /// forced-color-adjust、scroll-axis-lock、interactivity、color-interpolation-filters、
    /// initial-letter、link-parameters）。键=属性名，值=canonical 串（echo 即串化）；
    /// 缺席=未声明（串化臂回各属性 initial 关键字）。继承族
    /// （forced-color-adjust/color-interpolation-filters/text-underline-position）
    /// 经 inherit.rs k38351 拷臂，其余每元素独立。起步零分配共享空表
    ///（custom_properties 同形）。文法与分派见 [`super::keyword_extras`]。
    pub keyword_extras: KeywordExtras,
    /// k277（SVG 2 Appendix M）：无 typed 槽的 SVG presentation 属性 → 级联胜者
    /// **指定值**承载表（var() 已替换——取 4.5 后 resolved_cascaded）。gCS 暴露
    /// face：表 miss 回属性初始值串（engine 侧初始值表）。非继承（FIXME(k277+):
    /// SVG-2 继承组（fill/stroke 族、text-anchor、writing-mode、cursor、
    /// pointer-events 等）子元素未声明应承接父值——语料无断言页，挂账）。空表
    /// 起步零分配（`empty_custom_properties` 共享）。
    /// <https://drafts.fxtf.org/svg2/attendee.html#presentation-attributes>
    pub svg_presentation_decl: CustomProperties,
    /// CSS Values 5 §9.3：random() % 叶不可解析（unresolvable percentage）的
    /// **计算值保留形**——属性 → `random(fixed <R>, ...)` 文本（key 换显式
    /// fixed）。全数值可解析的 random 调用在 compute 期原位替换进级联文本
    /// （typed 字段照常承载），仅本表承载 gCS 序列化直读面。非继承；
    /// 每元素重算（seed 含元素标识，跨元素不同——sharing §9.4 语义）。
    /// <https://drafts.csswg.org/css-values-5/#random-evaluating>
    pub random_computed: std::collections::HashMap<String, String>,
    /// 刀 I important-tier（css-cascade-4 §importance）：级联胜出声明带 `!important`
    /// 的属性名集（升序去重）。级联排序中 animation declarations 低于 important
    /// 声明——`AnimationClock::apply_to_computed_style` 施值时按此跳过（渲染
    /// stamping 与 gCS canonicalize 同通道共享该门）。Arc 共享自 `CascadeOutcome`
    /// 组合缓存派生（同声明输入逐元素同集）；空集为常态。非可观察 CSS 值：
    /// 双路径同走 `cascade_with_orders` 单点纯函数派生，结构相等契约不受影响。
    pub important_won_props: std::sync::Arc<Vec<String>>,
    /// k320/R6910（css-cascade-4 §default）：UA 段声明原文对（声明名 → 值原文，
    /// 注入序）——关键帧 `revert` 端点回退数据源（cssa start / WAAPI 首咨询消费，
    /// 槽位映射与 em→px 基准在消费点按元素终态 wm/font-size 就地解析，见
    /// [`crate::inheritance::ua_revert_endpoint_value`]）。compute 尾段 UA 段非空
    /// 才物化（body/h1-h6/p/td/svg 等 per-tag 注入元素才付费；div/span 等零 UA
    /// 段元素恒 `None`）。非可观察 CSS 值：UA 段 per-tag 确定注入，双路径同源。
    pub ua_revert_values: Option<std::sync::Arc<Vec<(String, String)>>>,
    /// CSS Viewport 1 §4.2（<https://drafts.csswg.org/css-viewport/#zoom-property>）：
    /// 沿祖先链累乘的有效缩放因子（`parent.effective_zoom * own_zoom`，默认 1.0）。
    /// 级联与继承期长度字段保持未缩放（供 `inherit` 与 `getComputedStyle()` 使用），
    /// 布局与绘制前经 [`crate::zoom`] 按本因子缩放物理长度。
    pub effective_zoom: f32,
    /// [`crate::zoom::apply_effective_zoom_to_style`] 幂等标记：`true` 表示本样式
    /// 物理长度已按 `effective_zoom` 缩放，防止布局与绘制重复缩放。
    pub zoom_applied: bool,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——ComputedStyle
// 含裸 f32/f64 字段（12 处），derive 不可行，手写全字段哈希：浮点槽 to_bits
//（NaN 并桶仅影响 memo 命中率，NaN 非 CSS 合法值，不产正确性问题），其余字段
// 逐槽 Hash（与 PartialEq 同形——结构相等 ⇒ 哈希一致，HashMap 顺序分量除外，
// 顺序差异仅致假 miss 不致假 hit）。新增字段须同步本 impl（漏项 = 该字段不参
// 与指纹，跨代样式变更可能漏检——L-c 逐位对账兜底前勿接 memo 化）。
impl std::hash::Hash for ComputedStyle {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.display.hash(state);
        self.display_lanes_canonical.hash(state);
        self.display_blockified_from_inline_level.hash(state);
        self.position.hash(state);
        self.float.hash(state);
        self.clear.hash(state);
        self.list_style_type.hash(state);
        self.list_style_position.hash(state);
        self.list_style_image.hash(state);
        self.writing_mode.hash(state);
        self.writing_mode_sideways_lr.hash(state);
        self.width.hash(state);
        self.height.hash(state);
        self.min_width.hash(state);
        self.min_height.hash(state);
        self.max_width.hash(state);
        self.max_height.hash(state);
        self.margin_top.hash(state);
        self.margin_right.hash(state);
        self.margin_bottom.hash(state);
        self.margin_left.hash(state);
        self.padding_top.hash(state);
        self.padding_right.hash(state);
        self.padding_bottom.hash(state);
        self.padding_left.hash(state);
        self.box_sizing.hash(state);
        self.border_top_width.hash(state);
        self.border_right_width.hash(state);
        self.border_bottom_width.hash(state);
        self.border_left_width.hash(state);
        self.border_top_color.hash(state);
        self.border_right_color.hash(state);
        self.border_bottom_color.hash(state);
        self.border_left_color.hash(state);
        self.border_top_style.hash(state);
        self.border_right_style.hash(state);
        self.border_bottom_style.hash(state);
        self.border_left_style.hash(state);
        self.border_top_left_radius.hash(state);
        self.border_top_right_radius.hash(state);
        self.border_bottom_right_radius.hash(state);
        self.border_bottom_left_radius.hash(state);
        self.border_radius_y.hash(state);
        self.outline_width.hash(state);
        self.outline_style.hash(state);
        self.outline_style_declared.hash(state);
        self.outline_color.hash(state);
        self.outline_offset.hash(state);
        self.outline_offset_inset.hash(state);
        self.color.hash(state);
        self.background_color.hash(state);
        self.color_scheme_dark.hash(state);
        self.color_scheme_decl.hash(state);
        state.write_u64(self.opacity.to_bits());
        self.visibility.hash(state);
        self.content_visibility.hash(state);
        self.font_family.hash(state);
        self.font_size.hash(state);
        self.parent_font_size.map(f32::to_bits).hash(state);
        self.root_font_size.map(f32::to_bits).hash(state);
        self.root_line_height.map(f32::to_bits).hash(state);
        self.container_inline_size.map(f32::to_bits).hash(state);
        self.font_weight.hash(state);
        self.font_style.hash(state);
        self.line_height.hash(state);
        self.font_size_adjust.hash(state);
        self.font_feature_settings.hash(state);
        self.font_variation_settings.hash(state);
        self.font_variant_ligatures.hash(state);
        self.font_kerning.hash(state);
        self.font_optical_sizing.hash(state);
        self.font_synthesis.hash(state);
        self.text_align.hash(state);
        self.text_align_all.hash(state);
        self.text_decoration.hash(state);
        self.text_decoration_line.hash(state);
        self.text_decoration_color.hash(state);
        self.text_decoration_style.hash(state);
        self.text_decoration_thickness.hash(state);
        self.text_decoration_inset.hash(state);
        self.text_underline_offset.hash(state);
        self.text_decoration_skip_spaces.hash(state);
        self.text_emphasis_style.hash(state);
        self.text_emphasis_position.hash(state);
        self.ruby_position.hash(state);
        self.text_emphasis_color.hash(state);
        self.text_transform.hash(state);
        self.letter_spacing.hash(state);
        self.letter_spacing_normal.hash(state);
        self.word_spacing.hash(state);
        self.white_space.hash(state);
        self.white_space_collapse.hash(state);
        self.text_wrap_mode.hash(state);
        self.text_wrap_style.hash(state);
        self.white_space_trim.hash(state);
        self.text_overflow.hash(state);
        // Debug 串哈希兜底（该类型 Hash impl 跨 crate 解析异常，fmt::Debug 全局实现无依赖）
        std::hash::Hash::hash(&format!("{:?}", self.vertical_align), state);
        self.word_break.hash(state);
        self.text_justify.hash(state);
        self.hyphenate_limit_chars.hash(state);
        self.hyphenate_character.hash(state);
        self.text_autospace.hash(state);
        self.text_autospace_size.hash(state);
        self.text_spacing_trim.hash(state);
        self.line_break.hash(state);
        self.wrap_inside.hash(state);
        self.hanging_punctuation.hash(state);
        self.text_fit.hash(state);
        self.text_indent.hash(state);
        self.resize.hash(state);
        self.margin_trim.hash(state);
        self.table_layout.hash(state);
        self.caption_side.hash(state);
        self.border_collapse.hash(state);
        self.empty_cells.hash(state);
        self.border_spacing.hash(state);
        self.flex_direction.hash(state);
        self.flex_wrap.hash(state);
        self.justify_content.hash(state);
        self.align_items.hash(state);
        self.align_items_explicit_stretch.hash(state);
        self.align_self.hash(state);
        self.justify_items.hash(state);
        self.justify_self.hash(state);
        self.align_content.hash(state);
        state.write_u64(self.flex_grow.to_bits());
        state.write_u64(self.flex_shrink.to_bits());
        self.flex_basis.hash(state);
        self.gap.hash(state);
        self.row_gap.hash(state);
        self.column_gap.hash(state);
        self.order.hash(state);
        self.math_depth.hash(state);
        self.math_style.hash(state);
        self.view_transition_name.hash(state);
        self.font_palette.hash(state);
        self.animation_timeline.hash(state);
        self.scroll_timeline_name.hash(state);
        self.scroll_timeline_axis.hash(state);
        self.view_timeline_name.hash(state);
        self.view_timeline_axis.hash(state);
        self.view_timeline_inset.hash(state);
        self.timeline_scope.hash(state);
        self.grid_template_columns.hash(state);
        self.grid_template_columns_subgrid.hash(state);
        self.grid_template_rows.hash(state);
        self.grid_template_rows_subgrid.hash(state);
        self.grid_auto_flow.hash(state);
        self.grid_column_start.hash(state);
        self.grid_column_end.hash(state);
        self.grid_row_start.hash(state);
        self.grid_row_end.hash(state);
        self.grid_auto_rows.hash(state);
        self.grid_auto_columns.hash(state);
        self.grid_template_areas.hash(state);
        self.grid_lanes_direction.hash(state);
        self.grid_lanes_pack.hash(state);
        self.fit_tolerance.hash(state);
        self.flow_tolerance.hash(state);
        self.top.hash(state);
        self.right.hash(state);
        self.bottom.hash(state);
        self.left.hash(state);
        self.z_index.hash(state);
        self.anchor_name.hash(state);
        self.position_anchor.hash(state);
        self.position_area.hash(state);
        self.position_try_fallbacks.hash(state);
        self.position_try_order.hash(state);
        self.anchor_inset_top.hash(state);
        self.anchor_inset_right.hash(state);
        self.anchor_inset_bottom.hash(state);
        self.anchor_inset_left.hash(state);
        self.anchor_size_slots.hash(state);
        self.calc_size_slots.hash(state);
        self.stretch_size_slots.hash(state);
        self.interpolate_size.hash(state);
        self.overflow_x.hash(state);
        self.overflow_y.hash(state);
        self.overflow_clip_margin.hash(state);
        self.aspect_ratio.map(f32::to_bits).hash(state);
        self.aspect_ratio_auto.hash(state);
        self.aspect_ratio_wh
            .map(|(a, b)| (a.to_bits(), b.to_bits()))
            .hash(state);
        self.cursor.hash(state);
        self.transform.hash(state);
        self.transform_origin_x.hash(state);
        self.transform_origin_y.hash(state);
        self.transform_origin_z.hash(state);
        self.transform_origin_declared.hash(state);
        self.individual_translate.hash(state);
        self.individual_rotate.hash(state);
        self.individual_scale.hash(state);
        self.offset_path.hash(state);
        self.offset_distance.hash(state);
        self.offset_rotate.hash(state);
        self.offset_anchor.hash(state);
        self.offset_position.hash(state);
        self.transform_box.hash(state);
        self.stroke_width.hash(state);
        self.fill.hash(state);
        self.stroke.hash(state);
        self.perspective.hash(state);
        self.perspective_origin_x.hash(state);
        self.perspective_origin_y.hash(state);
        self.transform_style.hash(state);
        self.backface_visibility.hash(state);
        self.transition_property.hash(state);
        self.transition_duration.len().hash(state);
        self.transition_duration
            .iter()
            .for_each(|v| state.write_u64(v.to_bits()));
        // Debug 串哈希兜底（Vec<T> 元素类型 Hash impl 跨 crate 解析异常）
        std::hash::Hash::hash(&format!("{:?}", self.transition_timing_function), state);
        self.transition_delay.len().hash(state);
        self.transition_delay.iter().for_each(|v| state.write_u64(v.to_bits()));
        self.transition_behavior.hash(state);
        self.animation_name.hash(state);
        self.animation_duration.len().hash(state);
        self.animation_duration
            .iter()
            .for_each(|v| state.write_u64(v.to_bits()));
        // Debug 串哈希兜底（同上）
        std::hash::Hash::hash(&format!("{:?}", self.animation_timing_function), state);
        self.animation_delay.len().hash(state);
        self.animation_delay.iter().for_each(|v| state.write_u64(v.to_bits()));
        self.animation_iteration_count.len().hash(state);
        self.animation_iteration_count
            .iter()
            .for_each(|v| v.map(f64::to_bits).hash(state));
        // Debug 串哈希兜底（Vec<T> 元素类型 Hash impl 跨 crate 解析异常）
        std::hash::Hash::hash(&format!("{:?}", self.animation_direction), state);
        // Debug 串哈希兜底（Vec<T> 元素类型 Hash impl 跨 crate 解析异常）
        std::hash::Hash::hash(&format!("{:?}", self.animation_fill_mode), state);
        // Debug 串哈希兜底（Vec<T> 元素类型 Hash impl 跨 crate 解析异常）
        std::hash::Hash::hash(&format!("{:?}", self.animation_play_state), state);
        self.animation_composition.hash(state);
        self.animation_range_start.hash(state);
        self.animation_range_end.hash(state);
        self.timeline_trigger_active_range_start.hash(state);
        self.timeline_trigger_active_range_end.hash(state);
        self.timeline_trigger_activation_range_start.hash(state);
        self.timeline_trigger_activation_range_end.hash(state);
        self.timeline_trigger_name.hash(state);
        self.timeline_trigger_source.hash(state);
        self.trigger_scope.hash(state);
        self.animation_trigger.hash(state);
        self.scroll_snap_type.hash(state);
        self.scroll_snap_align.hash(state);
        self.scroll_snap_stop.hash(state);
        state.write_u32(self.scroll_margin_top.to_bits());
        state.write_u32(self.scroll_margin_right.to_bits());
        state.write_u32(self.scroll_margin_bottom.to_bits());
        state.write_u32(self.scroll_margin_left.to_bits());
        self.scroll_padding_top.hash(state);
        self.scroll_padding_right.hash(state);
        self.scroll_padding_bottom.hash(state);
        self.scroll_padding_left.hash(state);
        self.container_type.hash(state);
        self.container_name.hash(state);
        self.counter_reset.hash(state);
        self.counter_increment.hash(state);
        self.counter_set.hash(state);
        self.content.hash(state);
        self.quotes.hash(state);
        self.page_break_before.hash(state);
        self.page_break_after.hash(state);
        self.page_break_inside.hash(state);
        self.box_decoration_break.hash(state);
        self.image_rendering.hash(state);
        self.scroll_behavior.hash(state);
        self.isolation.hash(state);
        self.overlay.hash(state);
        self.break_inside.hash(state);
        self.break_before.hash(state);
        self.break_after.hash(state);
        self.column_rule_width.hash(state);
        self.row_rule_width.hash(state);
        self.column_rule_style.hash(state);
        self.row_rule_style.hash(state);
        self.column_rule_color.hash(state);
        self.row_rule_color.hash(state);
        self.column_rule_inset_cap_start.hash(state);
        self.column_rule_inset_cap_end.hash(state);
        self.column_rule_inset_junction_start.hash(state);
        self.column_rule_inset_junction_end.hash(state);
        self.row_rule_inset_cap_start.hash(state);
        self.row_rule_inset_cap_end.hash(state);
        self.row_rule_inset_junction_start.hash(state);
        self.row_rule_inset_junction_end.hash(state);
        self.column_rule_break.hash(state);
        self.row_rule_break.hash(state);
        self.column_rule_visibility_items.hash(state);
        self.row_rule_visibility_items.hash(state);
        self.rule_overlap.hash(state);
        self.contain.hash(state);
        self.contain_intrinsic_width.hash(state);
        self.contain_intrinsic_height.hash(state);
        self.contain_intrinsic_width_auto.hash(state);
        self.contain_intrinsic_height_auto.hash(state);
        self.overscroll_behavior_x.hash(state);
        self.overscroll_behavior_y.hash(state);
        self.touch_action.hash(state);
        self.user_select.hash(state);
        self.will_change.hash(state);
        self.pointer_events.hash(state);
        self.overflow_wrap.hash(state);
        self.text_align_last.hash(state);
        self.text_group_align.hash(state);
        self.font_variant_numeric.hash(state);
        self.font_variant_caps.hash(state);
        self.font_variant_east_asian.hash(state);
        self.font_variant_position.hash(state);
        self.font_variant_alternates.hash(state);
        self.font_variant_alternates_features.hash(state);
        state.write_u32(self.font_stretch.to_bits());
        self.direction.hash(state);
        self.unicode_bidi.hash(state);
        self.tab_size.hash(state);
        self.column_count.hash(state);
        self.column_width.hash(state);
        self.column_fill.hash(state);
        self.column_height.hash(state);
        self.column_wrap.hash(state);
        self.column_span.hash(state);
        self.object_fit.hash(state);
        self.object_position.hash(state);
        self.filter.hash(state);
        self.backdrop_filter.hash(state);
        self.appearance.hash(state);
        self.accent_color.hash(state);
        self.caret_color.hash(state);
        self.caret_shape.hash(state);
        self.mix_blend_mode.hash(state);
        self.scrollbar_width.hash(state);
        self.scrollbar_gutter.hash(state);
        self.text_wrap.hash(state);
        self.hyphens.hash(state);
        self.line_clamp.hash(state);
        self.text_box_trim.hash(state);
        self.text_box_edge.hash(state);
        self.line_clamp_legacy_webkit.hash(state);
        self.legacy_webkit_box_flex.hash(state);
        self.flex_wrap_balanced.hash(state);
        self.flex_line_count.hash(state);
        self.background_image.hash(state);
        self.background_position.hash(state);
        self.background_repeat.hash(state);
        self.background_size.hash(state);
        self.background_attachment.hash(state);
        self.background_clip.hash(state);
        self.background_blend_mode.hash(state);
        self.background_origin.hash(state);
        self.corner_shape.hash(state);
        self.border_shape.hash(state);
        self.border_image_source.hash(state);
        self.border_image_slice.hash(state);
        self.border_image_width.hash(state);
        self.border_image_repeat.hash(state);
        self.border_image_outset.hash(state);
        self.mask_border_source.hash(state);
        self.mask_border_slice.hash(state);
        self.mask_border_width.hash(state);
        self.mask_border_repeat.hash(state);
        self.mask_border_outset.hash(state);
        self.text_shadow.hash(state);
        self.box_shadow.hash(state);
        self.clip_path.hash(state);
        self.clip_rule.hash(state);
        self.svg_geometry.hash(state);
        self.shape_outside.hash(state);
        self.shape_margin.hash(state);
        state.write_u64(self.shape_image_threshold.to_bits());
        self.clip.hash(state);
        self.mask_image.hash(state);
        self.mask_mode.hash(state);
        self.mask_position.hash(state);
        self.mask_size.hash(state);
        self.mask_repeat.hash(state);
        self.mask_clip.hash(state);
        self.mask_origin.hash(state);
        self.mask_composite.hash(state);
        self.before_pseudo.hash(state);
        self.after_pseudo.hash(state);
        self.marker_pseudo.hash(state);
        self.placeholder_pseudo.hash(state);
        self.placeholder_color_authored.hash(state);
        self.selection_pseudo.hash(state);
        self.scroll_marker_group.hash(state);
        self.scroll_marker_pseudo.hash(state);
        self.scroll_buttons.hash(state);
        self.first_letter_pseudo.hash(state);
        self.first_line_pseudo.hash(state);
        self.other_pseudos.hash(state);
        // HashMap 无 Hash（rustc 1.99 移除迭代序实现）——排序键内容哈希（与
        // PartialEq 内容相等语义一致，插入序无关）。
        let mut kv: Vec<(&str, &str)> = self
            .custom_properties
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        kv.sort_unstable();
        kv.len().hash(state);
        kv.iter().for_each(|(k, v)| {
            k.hash(state);
            v.hash(state);
        });
        self.typed_invalid_custom_props.hash(state);
        let mut kv2: Vec<(&str, &str)> = self
            .keyword_extras
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        kv2.sort_unstable();
        kv2.len().hash(state);
        kv2.iter().for_each(|(k, v)| {
            k.hash(state);
            v.hash(state);
        });
        // HashMap 无 Hash（rustc 1.99 移除）——排序键内容哈希（插入序无关）
        let mut kv4: Vec<(&str, &str)> = self
            .svg_presentation_decl
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        kv4.sort_unstable();
        kv4.len().hash(state);
        kv4.iter().for_each(|(k, v)| {
            k.hash(state);
            v.hash(state);
        });
        let mut kv3: Vec<(&str, &str)> = self
            .random_computed
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        kv3.sort_unstable();
        kv3.len().hash(state);
        kv3.iter().for_each(|(k, v)| {
            k.hash(state);
            v.hash(state);
        });
        self.important_won_props.hash(state);
        self.ua_revert_values.hash(state);
        state.write_u32(self.effective_zoom.to_bits());
        self.zoom_applied.hash(state);
    }
}

/// `anchor-size()` 尺寸槽声明原文集（css-anchor-position-1 §4；见
/// [`ComputedStyle::anchor_size_slots`]）。槽位名 = 物理尺寸属性名。
#[derive(Debug, Clone, Default, PartialEq, Hash)]
pub struct AnchorSizeSlots {
    /// `width: anchor-size(...)` 声明原文（小写 trim）。
    pub width: Option<Box<str>>,
    /// `height: anchor-size(...)` 声明原文。
    pub height: Option<Box<str>>,
    /// `min-width: anchor-size(...)` 声明原文。
    pub min_width: Option<Box<str>>,
    /// `min-height: anchor-size(...)` 声明原文。
    pub min_height: Option<Box<str>>,
    /// `max-width: anchor-size(...)` 声明原文。
    pub max_width: Option<Box<str>>,
    /// `max-height: anchor-size(...)` 声明原文。
    pub max_height: Option<Box<str>>,
}

/// `calc-size()` 非 definite 值声明原文集（css-values-5 §8；见
/// [`ComputedStyle::calc_size_slots`]）。槽位名 = 物理尺寸属性名。
#[derive(Debug, Clone, Default, PartialEq, Hash)]
pub struct CalcSizeSlots {
    /// `width: calc-size(...)` 声明原文（小写 trim）。
    pub width: Option<Box<str>>,
    /// `height: calc-size(...)` 声明原文。
    pub height: Option<Box<str>>,
    /// `min-width: calc-size(...)` 声明原文。
    pub min_width: Option<Box<str>>,
    /// `min-height: calc-size(...)` 声明原文。
    pub min_height: Option<Box<str>>,
    /// `max-width: calc-size(...)` 声明原文。
    pub max_width: Option<Box<str>>,
    /// `max-height: calc-size(...)` 声明原文。
    pub max_height: Option<Box<str>>,
    /// `flex-basis: calc-size(...)` 声明原文。
    pub flex_basis: Option<Box<str>>,
}

/// `stretch()` 尺寸槽声明原文集（css-sizing-4 §funcdef-width-stretch；见
/// [`ComputedStyle::stretch_size_slots`]）。槽位名 = 物理尺寸属性名。
#[derive(Debug, Clone, Default, PartialEq, Hash)]
pub struct StretchSizeSlots {
    /// `width: stretch(<lp>)` 声明内参原文。
    pub width: Option<Box<str>>,
    /// `height: stretch(<lp>)` 声明内参原文。
    pub height: Option<Box<str>>,
    /// `min-width: stretch(<lp>)` 声明内参原文。
    pub min_width: Option<Box<str>>,
    /// `min-height: stretch(<lp>)` 声明内参原文。
    pub min_height: Option<Box<str>>,
    /// `max-width: stretch(<lp>)` 声明内参原文。
    pub max_width: Option<Box<str>>,
    /// `max-height: stretch(<lp>)` 声明内参原文。
    pub max_height: Option<Box<str>>,
}

/// interpolate-size 属性计算值（css-values-5 §interpolate-size，G1a 刀；
/// 见 [`ComputedStyle::interpolate_size`]）。
// https://drafts.csswg.org/css-values-5/#interpolate-size
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum InterpolateSize {
    /// `numeric-only`（初始值）：尺寸插值仅数值长度，intrinsic 关键词端点
    /// 按离散处理。
    #[default]
    NumericOnly,
    /// `allow-keywords`：intrinsic 关键词端点允许连续插值（实验语义，
    /// 引擎插值消费面未接线——FIXME: 动画插值消费挂账随 S2-symbolic/K-B）。
    AllowKeywords,
}

impl InterpolateSize {
    /// canonical 小写串（css-values-5 §interpolate-size 计算值序列化形，
    /// gCS 回读消费）。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NumericOnly => "numeric-only",
            Self::AllowKeywords => "allow-keywords",
        }
    }
}

/// SVG 几何/描边注册面计算值组（css-svg-2 §geometry + fill-stroke 描边——
/// RANDOM3a 刀 supports 注册面配套存储；初始值全部为 css-svg-2 初始形，
/// 渲染联动未建模——FIXME: SVG 几何渲染挂账）。
// https://drafts.csswg.org/css-svg-2/#geometry-properties
#[derive(Debug, Clone, PartialEq)]
pub struct SvgGeometryComputed {
    /// cx/cy/r/rx/ry/x/y `<length-percentage>`（初始 0）。
    pub cx: LengthValue,
    /// cy `<length-percentage>`（初始 0）。
    pub cy: LengthValue,
    /// r `<length-percentage>`（初始 0）。
    pub r: LengthValue,
    /// rx `<length-percentage>`（初始 0）。
    pub rx: LengthValue,
    /// ry `<length-percentage>`（初始 0）。
    pub ry: LengthValue,
    /// x `<length-percentage>`（初始 0）。
    pub x: LengthValue,
    /// y `<length-percentage>`（初始 0）。
    pub y: LengthValue,
    /// stroke-dasharray（初始 none）。
    pub stroke_dasharray: StrokeDashArrayComputedValue,
    /// stroke-dashoffset（初始 0；inherited）。
    pub stroke_dashoffset: LengthValue,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for SvgGeometryComputed {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

impl Default for SvgGeometryComputed {
    fn default() -> Self {
        Self {
            cx: LengthValue::Px(0.0),
            cy: LengthValue::Px(0.0),
            r: LengthValue::Px(0.0),
            rx: LengthValue::Px(0.0),
            ry: LengthValue::Px(0.0),
            x: LengthValue::Px(0.0),
            y: LengthValue::Px(0.0),
            stroke_dasharray: StrokeDashArrayComputedValue::None,
            stroke_dashoffset: LengthValue::Px(0.0),
        }
    }
}

/// 自定义属性共享表（不可变；父子链经 `Arc` 共享避免逐元素克隆）。
pub type CustomProperties = std::sync::Arc<std::collections::HashMap<String, String>>;

/// 刀 k38351：keyword_extras 共享表（不可变；继承链经 `Arc` 共享避免逐元素克隆）。
pub type KeywordExtras = std::sync::Arc<std::collections::HashMap<String, String>>;

impl ComputedStyle {
    /// 空自定义属性表（构造面缺省臂——LazyLock 静态零分配共享）。
    pub fn empty_custom_properties() -> CustomProperties {
        static EMPTY: std::sync::LazyLock<CustomProperties> =
            std::sync::LazyLock::new(|| std::sync::Arc::new(std::collections::HashMap::new()));
        std::sync::Arc::clone(&*EMPTY)
    }

    /// 刀 k38351：空 keyword_extras 表（构造面缺省臂——LazyLock 静态零分配共享）。
    pub fn empty_keyword_extras() -> KeywordExtras {
        static EMPTY: std::sync::LazyLock<KeywordExtras> =
            std::sync::LazyLock::new(|| std::sync::Arc::new(std::collections::HashMap::new()));
        std::sync::Arc::clone(&*EMPTY)
    }

    /// R4528：第 `layer` 层的 background-clip（列表短于层数时按 CSS 规则 `i % len` 循环）。
    pub fn background_clip_for_layer(&self, layer: usize) -> &BackgroundClipComputedValue {
        match self.background_clip.len() {
            0 => {
                static DEFAULT: BackgroundClipComputedValue = BackgroundClipComputedValue::BorderBox;
                &DEFAULT
            }
            n => &self.background_clip[layer % n],
        }
    }

    /// R4525：任一层 clip:text 且实底 bg + 无 image（彩字 v1 触发判定，单层典型）。
    pub fn bg_clip_text_solid(&self) -> bool {
        self.background_image.is_empty()
            && !matches!(self.background_color, ColorValue::Transparent)
            && self
                .background_clip
                .iter()
                .any(|c| matches!(c, BackgroundClipComputedValue::Text))
    }
    /// R2251：`content-visibility: hidden` 是否产生「跳过内容」视觉效果（CSS Containment 2）。
    ///
    /// `content-visibility: hidden` 通过隐式 `contain: size layout paint` 起效，而 size
    /// containment **不适用于**无主盒（`display: none` / `display: contents`）与非替换 inline
    /// 盒（"non-atomic inline"）。在这些情况下 `content-visibility: hidden` 无视觉效果——
    /// 内容正常渲染。WPT 量证：`content-visibility-on-display-contents`（display:contents +
    /// CV:hidden → 绿块可见）、`content-visibility-on-ruby`（`<ruby>` inline + CV:hidden →
    /// base/annotation 可见）、`content-visibility-073`（meta assert「no effect on non-atomic
    /// inlines」）。ZW 无 ruby display（`<ruby>` 作 inline 处理），内部 table 盒边角未在语料
    /// 触发，此处不排除。
    ///
    /// **kill-switch 由调用方检查**（env `ZW_CONTENT_VISIBILITY`，default-on）。
    pub fn content_visibility_hidden_effective(&self) -> bool {
        matches!(self.content_visibility, ContentVisibilityValue::Hidden)
            && !matches!(
                self.display,
                DisplayValue::None | DisplayValue::Contents | DisplayValue::Inline
            )
    }
}

/// T79 账外域仪拍：`ComputedStyle` 堆承载字节估算（env 门测量读数，非行为路径）。
impl ComputedStyle {
    /// 堆承载字节估算（单样式独立读数，共享表不去重——跨样式共享面用
    /// [`Self::estimated_heap_bytes_dedup`] 传入共享去重集）。
    ///
    /// 口径：各列表字段向量容量 + 串字段字节 + `custom_properties` 目标表
    /// （Arc 堆面）+ `random_computed` 表 + 伪元素递归（Box 目标 inline 面与
    /// 其堆面）。列表元素内嵌堆面（如 background url 串）与 `TimingFunction`
    /// 等内嵌串不计——槽位面近似，服务域级归因（MB 量级排序），非 allocator
    /// 级精确核算。
    pub fn estimated_heap_bytes(&self) -> u64 {
        let mut seen = std::collections::HashSet::new();
        self.estimated_heap_bytes_dedup(&mut seen)
    }

    /// 同 [`Self::estimated_heap_bytes`]，跨样式共享去重：`custom_properties`
    /// 继承链 `Arc` 按指针地址只计一次（styles map 逐条调用时共享同一集合）。
    pub fn estimated_heap_bytes_dedup(&self, seen_props: &mut std::collections::HashSet<usize>) -> u64 {
        fn vec_cap<T>(v: &Vec<T>) -> u64 {
            (std::mem::size_of::<T>().saturating_mul(v.capacity())) as u64
        }
        fn str_opt(s: &Option<String>) -> u64 {
            s.as_ref().map_or(0, |s| s.len() as u64)
        }
        fn str_box_opt(s: &Option<Box<str>>) -> u64 {
            s.as_ref().map_or(0, |s| s.len() as u64)
        }
        fn vec_strings(v: &Vec<String>) -> u64 {
            (std::mem::size_of::<String>().saturating_mul(v.capacity()) as u64)
                .saturating_add(v.iter().map(|s| s.len() as u64).sum::<u64>())
        }
        let mut total: u64 = 0;
        if self.border_radius_y.is_some() {
            total = total.saturating_add(std::mem::size_of::<[LengthValue; 4]>() as u64);
        }
        total = total.saturating_add(str_opt(&self.color_scheme_decl));
        total = total.saturating_add(vec_strings(&self.font_family));
        for s in [
            &self.grid_template_columns,
            &self.grid_template_rows,
            &self.grid_auto_rows,
            &self.grid_auto_columns,
            &self.grid_template_areas,
        ] {
            total = total.saturating_add(str_opt(s));
        }
        for s in [
            &self.anchor_name,
            &self.position_anchor,
            &self.position_area,
            &self.position_try_fallbacks,
            &self.position_try_order,
            &self.anchor_inset_top,
            &self.anchor_inset_right,
            &self.anchor_inset_bottom,
            &self.anchor_inset_left,
        ] {
            total = total.saturating_add(str_box_opt(s));
        }
        if let Some(slots) = &self.anchor_size_slots {
            total = total.saturating_add(std::mem::size_of::<AnchorSizeSlots>() as u64);
            for s in [
                &slots.width,
                &slots.height,
                &slots.min_width,
                &slots.min_height,
                &slots.max_width,
                &slots.max_height,
            ] {
                total = total.saturating_add(str_box_opt(s));
            }
        }
        total = total.saturating_add(str_opt(&self.offset_path));
        total = total.saturating_add(vec_strings(&self.transition_property));
        total = total
            .saturating_add(vec_cap(&self.transition_duration))
            .saturating_add(vec_cap(&self.transition_timing_function))
            .saturating_add(vec_cap(&self.transition_delay));
        total = total.saturating_add(vec_strings(&self.animation_name));
        total = total
            .saturating_add(vec_cap(&self.animation_duration))
            .saturating_add(vec_cap(&self.animation_timing_function))
            .saturating_add(vec_cap(&self.animation_delay))
            .saturating_add(vec_cap(&self.animation_iteration_count))
            .saturating_add(vec_cap(&self.animation_direction))
            .saturating_add(vec_cap(&self.animation_fill_mode))
            .saturating_add(vec_cap(&self.animation_play_state))
            .saturating_add(vec_cap(&self.animation_composition))
            .saturating_add(vec_strings(&self.animation_range_start))
            .saturating_add(vec_strings(&self.animation_range_end))
            .saturating_add(vec_strings(&self.timeline_trigger_active_range_start))
            .saturating_add(vec_strings(&self.timeline_trigger_active_range_end))
            .saturating_add(vec_strings(&self.timeline_trigger_activation_range_start))
            .saturating_add(vec_strings(&self.timeline_trigger_activation_range_end))
            .saturating_add(vec_strings(&self.timeline_trigger_name))
            .saturating_add(vec_strings(&self.timeline_trigger_source))
            .saturating_add(vec_strings(&self.trigger_scope))
            .saturating_add(vec_strings(&self.animation_trigger));
        total = total.saturating_add(str_opt(&self.container_name));
        total = total
            .saturating_add(vec_cap(&self.counter_reset))
            .saturating_add(vec_cap(&self.counter_increment))
            .saturating_add(vec_cap(&self.counter_set))
            .saturating_add(vec_cap(&self.column_rule_width))
            .saturating_add(vec_cap(&self.row_rule_width))
            .saturating_add(vec_cap(&self.column_rule_style))
            .saturating_add(vec_cap(&self.row_rule_style))
            .saturating_add(vec_cap(&self.column_rule_color))
            .saturating_add(vec_cap(&self.row_rule_color))
            .saturating_add(vec_cap(&self.will_change))
            .saturating_add(vec_cap(&self.font_variant_alternates_features))
            .saturating_add(vec_cap(&self.filter))
            .saturating_add(vec_cap(&self.backdrop_filter))
            .saturating_add(vec_cap(&self.background_image))
            .saturating_add(vec_cap(&self.background_position))
            .saturating_add(vec_cap(&self.background_repeat))
            .saturating_add(vec_cap(&self.background_size))
            .saturating_add(vec_cap(&self.background_attachment))
            .saturating_add(vec_cap(&self.background_clip))
            .saturating_add(vec_cap(&self.background_blend_mode))
            .saturating_add(vec_cap(&self.text_shadow))
            .saturating_add(vec_cap(&self.box_shadow))
            .saturating_add(vec_cap(&self.mask_image));
        // custom_properties 共享表：Arc 目标堆面按指针地址去重（继承链与伪元素
        // 共享同一表时只计一次）。
        let props_ptr = std::sync::Arc::as_ptr(&self.custom_properties) as usize;
        if seen_props.insert(props_ptr) {
            let props = &*self.custom_properties;
            total = total.saturating_add(
                (std::mem::size_of::<String>() * 2)
                    .saturating_mul(props.capacity())
                    .try_into()
                    .unwrap_or(u64::MAX),
            );
            for (k, v) in props.iter() {
                total = total.saturating_add(k.len() as u64).saturating_add(v.len() as u64);
            }
        }
        // k277 svg_presentation_decl 共享表：同 custom_properties 口径（Arc 去重）。
        let svg_props_ptr = std::sync::Arc::as_ptr(&self.svg_presentation_decl) as usize;
        if seen_props.insert(svg_props_ptr) {
            let svg_props = &*self.svg_presentation_decl;
            total = total.saturating_add(
                (std::mem::size_of::<String>() * 2)
                    .saturating_mul(svg_props.capacity())
                    .try_into()
                    .unwrap_or(u64::MAX),
            );
            for (k, v) in svg_props.iter() {
                total = total.saturating_add(k.len() as u64).saturating_add(v.len() as u64);
            }
        }
        total = total.saturating_add(
            (std::mem::size_of::<String>() * 2)
                .saturating_mul(self.random_computed.capacity())
                .try_into()
                .unwrap_or(u64::MAX),
        );
        for (k, v) in &self.random_computed {
            total = total.saturating_add(k.len() as u64).saturating_add(v.len() as u64);
        }
        // 伪元素递归：Box 目标的 inline 面与其堆承载面。
        for p in [
            self.before_pseudo.as_deref(),
            self.after_pseudo.as_deref(),
            self.marker_pseudo.as_deref(),
            self.placeholder_pseudo.as_deref(),
            self.selection_pseudo.as_deref(),
            self.first_line_pseudo.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            total = total
                .saturating_add(std::mem::size_of::<ComputedStyle>() as u64)
                .saturating_add(p.estimated_heap_bytes_dedup(seen_props));
        }
        // k136：异种伪元素槽递归（Vec 键面 + 各伪样式堆承载面）。
        if let Some(slots) = self.other_pseudos.as_deref() {
            total =
                total.saturating_add((slots.capacity() * std::mem::size_of::<(Box<str>, Box<ComputedStyle>)>()) as u64);
            for (_, p) in slots {
                total = total
                    .saturating_add(std::mem::size_of::<ComputedStyle>() as u64)
                    .saturating_add(p.estimated_heap_bytes_dedup(seen_props));
            }
        }
        total
    }
}

#[cfg(test)]
mod t79_heap_readings_tests {
    use super::*;
    use std::collections::HashMap as StdMap;
    use std::sync::Arc;

    /// dedup 语义：共享 custom_properties Arc 经共享去重集只计一次；独立集
    /// （estimated_heap_bytes）各自全计。
    #[test]
    fn custom_properties_dedup_counts_shared_arc_once() {
        let mut props: StdMap<String, String> = StdMap::new();
        props.insert("--x".to_string(), "10px".to_string());
        let shared: CustomProperties = Arc::new(props);
        let a = ComputedStyle {
            custom_properties: Arc::clone(&shared),
            ..ComputedStyle::default()
        };
        let b = ComputedStyle {
            custom_properties: Arc::clone(&shared),
            ..ComputedStyle::default()
        };
        let mut seen = std::collections::HashSet::new();
        let total = a
            .estimated_heap_bytes_dedup(&mut seen)
            .saturating_add(b.estimated_heap_bytes_dedup(&mut seen));
        // 共享表只计一次：一对 key/value 串 ≈ 8 字节 + 槽位，远小于两次全计。
        assert!(total < 4096, "shared Arc should count once, got {total}");
        let solo = a.estimated_heap_bytes();
        assert!(solo > 0, "heap bytes should include the props table");
    }
}
