//! ComputedStyle 的 Default 实现。

use super::computed_style::{ComputedStyle, InterpolateSize, SvgGeometryComputed};
use super::types::*;

impl Default for ComputedStyle {
    fn default() -> Self {
        let auto_length = LengthValue::Auto;
        let initial_color = ColorValue::Rgba(0, 0, 0, 255); // black
        let transparent = ColorValue::Transparent;

        Self {
            // R5114：自定义属性共享表（css-variables-1；缺省空静态实例）。
            custom_properties: ComputedStyle::empty_custom_properties(),
            // k286：typed 分型失败注册属性旁表（IACVT 标记；缺省空——
            // compute 期 typed 站 drop 时注入）。
            typed_invalid_custom_props: Vec::new(),
            // k277：SVG presentation 指定值承载表（缺省空——共享零分配）。
            svg_presentation_decl: ComputedStyle::empty_custom_properties(),
            // 刀 k38351：离散关键字属性通用槽位（keyword_extras 文法表族；缺省
            // 空——共享零分配，缺席态＝未声明，串化臂回 initial 关键字）。
            keyword_extras: ComputedStyle::empty_keyword_extras(),
            // CSS Values 5 §9.3 random % 叶保留形（计算值表；缺省空）。
            random_computed: std::collections::HashMap::new(),
            // 刀 I important-tier：级联 !important 胜出属性集（缺省空集；compute
            // 期自 CascadeOutcome 派生注入）。
            important_won_props: Default::default(),
            // k320/R6910：UA 段声明原文对（缺省 None——compute 尾段 UA 段非空才
            // 物化，关键帧 revert 端点回退数据源）。
            ua_revert_values: Default::default(),
            // CSS Viewport 1 §4.2：有效缩放因子（缺省 1.0，布局/绘制前按需缩放）。
            effective_zoom: 1.0,
            zoom_applied: false,
            // 盒模型
            display: DisplayValue::Inline,
            // k383⑭：display 的 grid-lanes 域 canonical 串（display 缺省 Inline，
            // 非 lanes 域恒 None）。
            display_lanes_canonical: None,
            // s426：缺省 display 未块化（无 float/abspos 触发），标记恒 false。
            display_blockified_from_inline_level: false,
            position: PositionValue::Static,
            float: zero_css_parser::values::FloatValue::None,
            clear: zero_css_parser::values::ClearValue::None,
            list_style_type: zero_css_parser::values::ListStyleTypeValue::Disc,
            list_style_position: zero_css_parser::values::ListStylePositionValue::Outside,
            list_style_image: ListStyleImageComputedValue::None,
            writing_mode: WritingModeValue::HorizontalTb,
            writing_mode_sideways_lr: false,
            writing_mode_sideways_rl: false,
            width: auto_length.clone(),
            height: auto_length.clone(),
            // CSS 规范：min-width/min-height 的 initial value 是 `auto`（非 0）。
            // 对 flex/grid item，`auto` 表示「基于内容的自动最小尺寸」(§4.5/§6.6)，
            // 经 converter→Dimension::Auto 让 taffy 计算 min-content floor。
            // 旧默认 `Px(0.0)`→`Some(0.0)` 会短路 taffy 的内容下限，使 flex item 可缩至 0
            // (R428-R437 验证：css-flexbox +14/496、css-grid +1/48、css-multicol 不变、0 净回归)。
            // 对 block 元素，taffy 把 min-size:Auto 视作 0，行为不变。
            min_width: LengthValue::Auto,
            min_height: LengthValue::Auto,
            max_width: LengthValue::Px(f64::INFINITY),
            max_height: LengthValue::Px(f64::INFINITY),
            margin_top: LengthValue::Px(0.0),
            margin_right: LengthValue::Px(0.0),
            margin_bottom: LengthValue::Px(0.0),
            margin_left: LengthValue::Px(0.0),
            padding_top: LengthValue::Px(0.0),
            padding_right: LengthValue::Px(0.0),
            padding_bottom: LengthValue::Px(0.0),
            padding_left: LengthValue::Px(0.0),
            box_sizing: BoxSizingValue::ContentBox,

            // 边框 — border-width 初始值 = medium（CSS §8.5.1），ZeroWeb 取 3px。
            // 默认无边框：border-style 初始 = none，converter 在 style=none/hidden 时
            // 把 border-width 抑制为 0（不进布局盒），故默认元素无布局边框。
            border_top_width: LengthValue::Px(3.0),
            border_right_width: LengthValue::Px(3.0),
            border_bottom_width: LengthValue::Px(3.0),
            border_left_width: LengthValue::Px(3.0),
            // border-color 初始值 = currentColor（CSS §8.5.1）。currentColor 作为关键字
            // 经层叠/继承保留（CSS-Color §resolving），paint 时解析为元素自身计算 `color`。
            // 默认元素无边框（border-style=none），故不影响默认渲染。
            border_top_color: ColorValue::CurrentColor,
            border_right_color: ColorValue::CurrentColor,
            border_bottom_color: ColorValue::CurrentColor,
            border_left_color: ColorValue::CurrentColor,
            border_top_style: BorderStyleValue::None,
            border_right_style: BorderStyleValue::None,
            border_bottom_style: BorderStyleValue::None,
            border_left_style: BorderStyleValue::None,
            border_top_left_radius: LengthValue::Px(0.0),
            border_top_right_radius: LengthValue::Px(0.0),
            border_bottom_right_radius: LengthValue::Px(0.0),
            border_bottom_left_radius: LengthValue::Px(0.0),
            border_radius_y: None,

            // Outline — outline-width 初始值 = medium（CSS UI §outline-width），ZeroWeb 取 3px
            //（与 border-width 初始 medium=3px 一致）。默认无 outline：outline-style 初始 = none，
            // painter 在 style=none 时不绘制 outline（test_paint_outline_style_none_no_fill），
            // 故默认元素无可见 outline。
            outline_width: LengthValue::Px(3.0),
            outline_style: OutlineStyleValue::None,
            // R5383：无作者声明 → UA 焦点环适用（见 computed_style 字段注）。
            outline_style_declared: false,
            // outline-color 初始 = currentColor（CSS UI：invert 无浏览器支持，回落 currentColor；
            // CSSWG #9199 正式化为 currentColor，与 Chromium 一致）。paint 经 resolve_color_current
            // 解析为元素自身 color；默认元素 color=black → currentColor 仍黑，零默认渲染变化。
            outline_color: ColorValue::CurrentColor,
            outline_offset: LengthValue::Px(0.0),
            outline_offset_inset: false,

            // 颜色和背景
            color: initial_color.clone(),
            background_color: transparent,
            color_scheme_dark: false,
            color_scheme_decl: None,
            opacity: 1.0,
            visibility: VisibilityValue::Visible,
            content_visibility: ContentVisibilityValue::Visible,

            // 字体
            font_family: vec![],
            font_size: LengthValue::Px(16.0),
            parent_font_size: None,
            root_font_size: None,
            root_line_height: None,
            container_inline_size: None,
            font_weight: FontWeightValue::Normal,
            font_style: FontStyleValue::Normal,
            line_height: LineHeightValue::Normal,
            font_size_adjust: FontSizeAdjustValue::None,
            font_feature_settings: FontFeatureSettingsValue::Normal,
            font_variation_settings: FontVariationSettingsValue::Normal,
            font_variant_ligatures: FontVariantLigaturesValue::default(),
            font_kerning: FontKerningValue::Auto,
            font_optical_sizing: FontOpticalSizingValue::Auto,
            font_synthesis: FontSynthesisValue::default(),

            // 文本
            text_align: TextAlignValue::Start,
            // 刀 k38373：text-align-all 初值 start（css-text-4 §text-align-all）。
            text_align_all: TextAlignValue::Start,
            text_decoration: TextDecorationValue::None,
            text_decoration_line: TextDecorationLineValue::NONE,
            text_decoration_color: ColorValue::CurrentColor,
            text_decoration_style: TextDecorationStyleValue::Solid,
            text_decoration_thickness: TextDecorationThicknessValue::Auto,
            text_decoration_inset: zero_css_parser::values::TextDecorationInsetValue {
                start: LengthValue::Px(0.0),
                end: LengthValue::Px(0.0),
            },
            text_underline_offset: zero_css_parser::values::TextUnderlineOffsetValue::Auto,
            text_decoration_skip_spaces: zero_css_parser::values::TextDecorationSkipSpacesValue::None,
            text_emphasis_style: TextEmphasisStyleValue::None,
            text_emphasis_position: TextEmphasisPositionValue::OverRight,
            ruby_position: RubyPositionValue::Over,
            text_emphasis_color: ColorValue::CurrentColor,
            text_transform: TextTransformValue::None,
            letter_spacing: LengthValue::Px(0.0),
            letter_spacing_normal: true,
            word_spacing: LengthValue::Px(0.0),
            white_space: WhiteSpaceValue::Normal,
            white_space_collapse: WhiteSpaceCollapseValue::Collapse,
            text_wrap_mode: TextWrapModeValue::Wrap,
            // 刀 k38371：text-wrap-style 长手初值 auto（css-text-4 §text-wrap-style
            // Initial: auto）——生产重置走 apply_initial_value 复位臂。
            text_wrap_style: TextWrapStyleValue::Auto,
            white_space_trim: WhiteSpaceTrimValue::default(),
            text_overflow: TextOverflowValue::Clip,
            vertical_align: VerticalAlignValue::Baseline,
            word_break: WordBreakValue::Normal,
            text_justify: TextJustifyValue::Auto,
            hyphenate_limit_chars: HyphenateLimitCharsValue::Auto,
            hyphenate_character: HyphenateCharacterValue::Auto,
            // k38368 定谳翻转：css-text-4 §8 Initial: normal（此前 NoAutospace
            // 保守形；页 oracle `initial`→`"normal"`）。布局消费面
            // autospace_gap_for 随关键字 Normal 生效——0.125em CJK↔拉丁边界
            // 间距与 Chrome 对齐（product-smoke/reftest 随刀复测）。
            text_autospace: TextAutospaceValue::normal(),
            // css-text-4 §8 text-autospace-size 初值 0.125（页 oracle）。
            text_autospace_size: TextAutospaceSizeValue::default(),
            // css-text-4 §9.3 text-spacing-trim 初值 normal（k38370 页 oracle）。
            text_spacing_trim: TextSpacingTrimValue::Normal,
            line_break: LineBreakValue::Auto,
            // 刀 k38373：D2 三新属性初值（页 oracle initial 断言）。
            wrap_inside: WrapInsideValue::Auto,
            hanging_punctuation: HangingPunctuationValue::None,
            text_fit: TextFitValue::NONE,
            text_indent: TextIndentValue::default(),
            resize: ResizeValue::None,
            margin_trim: MarginTrimValue::NONE,

            // 表格
            table_layout: TableLayoutValue::Auto,
            caption_side: CaptionSideValue::Top,
            border_collapse: BorderCollapseValue::Separate,
            empty_cells: EmptyCellsComputedValue::Show,
            border_spacing: BorderSpacingComputedValue {
                horizontal: 0.0,
                vertical: 0.0,
            },

            // Flexbox
            flex_direction: FlexDirectionValue::Row,
            flex_wrap: FlexWrapValue::Nowrap,
            flex_wrap_balanced: false,
            flex_line_count: 1,
            justify_content: AlignmentValue::FlexStart,
            align_items: AlignmentValue::Stretch,
            align_items_explicit_stretch: false,
            align_self: AlignmentValue::Auto,
            justify_items: JustifyItemsValue::Normal,
            justify_self: JustifySelfValue::Auto,
            align_content: AlignContentValue::Normal,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: FlexBasisValue::Auto,
            gap: LengthValue::Px(0.0),
            row_gap: LengthValue::Px(0.0),
            column_gap: LengthValue::Auto, // R1040: column-gap 初始值 normal（multicol=1em, flex/grid=0）
            order: 0,
            // css-math-3 §math-depth：Initial auto-add（父链基 0 时求值等价 0）。
            // <https://drafts.csswg.org/css-math-3/#propdef-math-depth>
            math_depth: 0,
            math_style: MathStyleValue::Normal,
            // css-view-transitions-1 §view-transition-name-prop：Initial none。
            // <https://drafts.csswg.org/css-view-transitions/#view-transition-name-prop>
            view_transition_name: "none".to_string(),
            // css-fonts-4 §font-palette-prop：Initial normal。
            // <https://drafts.csswg.org/css-fonts-4/#font-palette-prop>
            font_palette: "normal".to_string(),
            animation_timeline: "auto".to_string(),
            scroll_timeline_name: vec![],
            scroll_timeline_axis: vec![],
            view_timeline_name: vec![],
            view_timeline_axis: vec![],
            view_timeline_inset: vec![],
            timeline_scope: vec![],

            // Grid
            grid_template_columns: None,
            grid_template_columns_subgrid: None,
            grid_template_rows: None,
            grid_template_rows_subgrid: None,
            grid_auto_flow: GridAutoFlowValue::Row,
            grid_column_start: GridLineValue::Auto,
            grid_column_end: GridLineValue::Auto,
            grid_row_start: GridLineValue::Auto,
            grid_row_end: GridLineValue::Auto,
            grid_auto_rows: None,
            grid_auto_columns: None,
            grid_template_areas: None,
            grid_lanes_direction: None,
            grid_lanes_pack: None,
            fit_tolerance: None,
            flow_tolerance: None,

            // 定位
            // CSS 2.1 §9.3.2: top/right/bottom/left 初始值为 auto
            top: auto_length.clone(),
            right: auto_length.clone(),
            bottom: auto_length.clone(),
            left: auto_length,
            z_index: ZIndexValue::Auto,
            // CSS Anchor Positioning 初值：三属性均未声明（css-anchor-position-1）。
            anchor_name: None,
            position_anchor: None,
            position_area: None,
            position_try_fallbacks: None,
            position_try_order: None,
            anchor_inset_top: None,
            anchor_inset_right: None,
            anchor_inset_bottom: None,
            anchor_inset_left: None,
            anchor_size_slots: None,
            calc_size_slots: None,
            stretch_size_slots: None,
            // css-values-5 §interpolate-size 初始值 numeric-only（G1a 刀）。
            interpolate_size: InterpolateSize::NumericOnly,

            // Overflow
            overflow_x: OverflowValue::Visible,
            overflow_y: OverflowValue::Visible,
            // CSS Overflow 3 §3 初值 = padding-box / 0（与既有 overflow 裁剪到 padding-box 一致）。
            overflow_clip_margin: OverflowClipMarginValue {
                box_kind: OverflowClipMarginBox::PaddingBox,
                length: LengthValue::Px(0.0),
            },

            // Aspect Ratio
            aspect_ratio: None,
            aspect_ratio_auto: false,
            aspect_ratio_wh: None,

            // Cursor
            cursor: CursorValue::Auto,

            // Transforms
            transform: zero_css_parser::values::TransformValue::None,
            transform_origin_x: LengthValue::Percentage(50.0),
            transform_origin_y: LengthValue::Percentage(50.0),
            transform_origin_z: None,
            transform_origin_declared: false,
            // R4201：独立变换属性初始 none（css-transforms-2 §individual-transforms）。
            individual_translate: None,
            individual_rotate: None,
            individual_scale: None,
            // CSS Motion Path §offset 簇初始值（css-motion-1，非继承）：path none、
            // distance 0、rotate auto、anchor auto、position normal——
            // apply_initial_value 落实际初始。
            offset_path: None,
            offset_distance: None,
            offset_rotate: None,
            offset_anchor: None,
            offset_position: None,
            // CSS Transforms 1 §transform-box：初始值 view-box（SVG 元素参考最近 viewport；
            // CSS 盒上 view-box 别名 border-box——由消费侧解释，存储保原值）。
            transform_box: TransformBoxValue::ViewBox,
            // SVG2 §11.4：stroke-width 初始值 1（用户单位）。
            stroke_width: LengthValue::Px(1.0),
            // R4280：fill 未声明 = None（authored attr / resvg 缺省 black 生效）。
            fill: None,
            // R5187：stroke 未声明 = None（authored attr / SVG 缺省 none 生效）。
            stroke: None,
            perspective: LengthValue::Px(0.0),
            perspective_origin_x: LengthValue::Percentage(50.0),
            perspective_origin_y: LengthValue::Percentage(50.0),
            transform_style: TransformStyleValue::Flat,
            backface_visibility: BackfaceVisibilityValue::Visible,

            // Transitions
            transition_property: vec![],
            transition_duration: vec![],
            transition_timing_function: vec![],
            transition_delay: vec![],
            transition_behavior: vec![],

            // Animations
            animation_name: vec![],
            animation_duration: vec![],
            animation_timing_function: vec![],
            animation_delay: vec![],
            animation_iteration_count: vec![],
            animation_direction: vec![],
            animation_fill_mode: vec![],
            animation_play_state: vec![],
            animation_composition: vec![],
            animation_range_start: vec![],
            animation_range_end: vec![],
            timeline_trigger_active_range_start: vec![],
            timeline_trigger_active_range_end: vec![],
            timeline_trigger_activation_range_start: vec![],
            timeline_trigger_activation_range_end: vec![],
            timeline_trigger_name: vec![],
            timeline_trigger_source: vec![],
            trigger_scope: vec![],
            animation_trigger: vec![],

            // Scroll Snap
            scroll_snap_type: ScrollSnapType {
                strictness: ScrollSnapStrictness::None,
                axis: ScrollSnapAxis::Both,
            },
            scroll_snap_align: ScrollSnapAlign::None,
            scroll_snap_stop: ScrollSnapStop::Normal,
            scroll_margin_top: 0.0,
            scroll_margin_right: 0.0,
            scroll_margin_bottom: 0.0,
            scroll_margin_left: 0.0,
            scroll_padding_top: ScrollPadding::Auto,
            scroll_padding_right: ScrollPadding::Auto,
            scroll_padding_bottom: ScrollPadding::Auto,
            scroll_padding_left: ScrollPadding::Auto,

            // Container Query
            container_type: ContainerType::Normal,
            container_name: None,

            // Counters / Content / Quotes
            counter_reset: vec![],
            counter_increment: vec![],
            counter_set: vec![],
            content: ContentComputedValue::Normal,
            quotes: QuotesComputedValue::Auto,

            // Page Break
            page_break_before: PageBreakValue::Auto,
            page_break_after: PageBreakValue::Auto,
            page_break_inside: PageBreakValue::Auto,

            // 其他
            box_decoration_break: BoxDecorationBreakValue::Slice,
            image_rendering: ImageRenderingValue::Auto,
            scroll_behavior: ScrollBehaviorValue::Auto,
            isolation: IsolationValue::Auto,
            overlay: OverlayValue::None,

            // Break
            break_inside: BreakInsideValue::Auto,
            break_before: BreakValue::Auto,
            break_after: BreakValue::Auto,

            // Column Rule
            // css-gaps-1 列表模型：纯值 = 单段列表（width 初值 medium、style none）。
            column_rule_width: vec![zero_css_parser::values::RuleWidthSegment::Plain(
                zero_css_parser::values::ColumnRuleWidthValue::Medium,
            )],
            // css-gaps-1 §column-row-rule-width：row-rule-width 初值 medium 同 column。
            row_rule_width: vec![zero_css_parser::values::RuleWidthSegment::Plain(
                zero_css_parser::values::ColumnRuleWidthValue::Medium,
            )],
            column_rule_style: vec![zero_css_parser::values::RuleStyleSegment::Plain(
                zero_css_parser::values::ColumnRuleStyleValue::None,
            )],
            // css-gaps-1 §column-row-rule-style：row-rule-style 初值 none 同 column。
            row_rule_style: vec![zero_css_parser::values::RuleStyleSegment::Plain(
                zero_css_parser::values::ColumnRuleStyleValue::None,
            )],
            // CSS Multi-column §4.3：column-rule-color 初始值 = currentColor（与 border-color 同）。
            // css-gaps-1 列表模型下纯色 = 单段列表。paint 层（text_multicol）经
            // resolve_color_current 解析为元素自身 color。
            column_rule_color: vec![zero_css_parser::values::RuleColorSegment::Plain(
                ColorValue::CurrentColor,
            )],
            // css-gaps-1 §column-row-rule-color：row-rule-color 初始值 = currentcolor 同 column。
            row_rule_color: vec![zero_css_parser::values::RuleColorSegment::Plain(
                ColorValue::CurrentColor,
            )],

            // Rule Inset（css-gaps-1 §inset）：8 longhand 槽初值非继承。cap 槽初值
            // 0px；junction 槽初值 0%（语料 interpolation 页 junction initial→-40%
            // 期望 % 线性 lerp 自 0%、cap initial→10px 期望 px 线性自 0px——
            // Chromium oracle，css-gaps-1 §inset initial 表以活体语料为准）。
            // https://drafts.csswg.org/css-gaps-1/#inset
            column_rule_inset_cap_start: zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Px(0.0)),
            column_rule_inset_cap_end: zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Px(0.0)),
            column_rule_inset_junction_start: zero_css_parser::values::RuleInsetComponent::Length(
                LengthValue::Percentage(0.0),
            ),
            column_rule_inset_junction_end: zero_css_parser::values::RuleInsetComponent::Length(
                LengthValue::Percentage(0.0),
            ),
            row_rule_inset_cap_start: zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Px(0.0)),
            row_rule_inset_cap_end: zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Px(0.0)),
            row_rule_inset_junction_start: zero_css_parser::values::RuleInsetComponent::Length(
                LengthValue::Percentage(0.0),
            ),
            row_rule_inset_junction_end: zero_css_parser::values::RuleInsetComponent::Length(LengthValue::Percentage(
                0.0,
            )),

            // Rule Behavior（css-gaps-1 §break/§visibility-items/§overlap）：初值
            // normal / normal / row-over-column，非继承。
            column_rule_break: zero_css_parser::values::RuleBreakValue::Normal,
            row_rule_break: zero_css_parser::values::RuleBreakValue::Normal,
            column_rule_visibility_items: zero_css_parser::values::RuleVisibilityItemsValue::Normal,
            row_rule_visibility_items: zero_css_parser::values::RuleVisibilityItemsValue::Normal,
            rule_overlap: zero_css_parser::values::RuleOverlapValue::RowOverColumn,

            // Contain
            contain: ContainComputedValue::None,
            contain_intrinsic_width: None,
            contain_intrinsic_height: None,
            contain_intrinsic_width_auto: false,
            contain_intrinsic_height_auto: false,

            // Interaction / Performance Hint
            overscroll_behavior_x: OverscrollBehaviorValue::Auto,
            overscroll_behavior_y: OverscrollBehaviorValue::Auto,
            touch_action: TouchActionValue::Auto,
            user_select: UserSelectValue::Auto,
            will_change: Vec::new(),
            pointer_events: PointerEventsValue::Auto,

            // Text (新属性)
            overflow_wrap: OverflowWrapValue::Normal,
            text_align_last: TextAlignLastValue::Auto,
            text_group_align: TextGroupAlignValue::None,
            font_variant_numeric: FontVariantNumericValue::Normal,
            font_variant_caps: FontVariantCapsValue::Normal,
            font_variant_east_asian: FontVariantEastAsianValue::Normal,
            font_variant_position: FontVariantPositionValue::Normal,
            font_variant_alternates: FontVariantAlternatesValue::Normal,
            font_variant_alternates_features: Vec::new(),
            font_stretch: 100.0,

            // Writing Direction / Tab
            direction: DirectionValue::Ltr,
            unicode_bidi: UnicodeBidiValue::Normal,
            tab_size: TabSizeValue::Number(8.0),

            // Columns
            column_count: ColumnCountComputedValue::Auto,
            column_width: ColumnWidthComputedValue::Auto,
            column_fill: ColumnFillComputedValue::Balance,
            column_height: ColumnHeightComputedValue::Auto,
            column_wrap: ColumnWrapComputedValue::Auto,
            column_span: ColumnSpanComputedValue::None,

            // Object Fit / Filter
            object_fit: ObjectFitComputedValue::Fill,
            object_position: BackgroundPositionComputedValue::Center,
            filter: Vec::new(),
            backdrop_filter: Vec::new(),

            // UI Appearance
            appearance: AppearanceComputedValue::Auto,
            accent_color: AccentColorComputedValue::Auto,
            caret_color: CaretColorComputedValue::Auto,
            caret_shape: CaretShapeComputedValue::Auto,

            // Compositing / Scrolling
            mix_blend_mode: MixBlendModeComputedValue::Normal,
            scrollbar_width: ScrollbarWidthComputedValue::Auto,
            scrollbar_gutter: ScrollbarGutterComputedValue::Auto,

            // Text Wrap / Hyphens / Line Clamp
            text_wrap: TextWrapComputedValue::Wrap,
            // 刀 M4-a：初始值 manual（css-text-4 §hyphens-property Initial: manual；
            // gCS 无声明读数回声源即此 Default——registry initial_value 臂同笔校正）。
            // <https://drafts.csswg.org/css-text-4/#hyphens-property>
            hyphens: HyphensComputedValue::Manual,
            line_clamp: LineClampComputedValue::None,
            text_box_trim: super::TextBoxTrimValue::None,
            text_box_edge: super::TextBoxEdgeValue::Auto,
            line_clamp_legacy_webkit: false,
            legacy_webkit_box_flex: false,
            scroll_marker_group: None,
            scroll_marker_pseudo: None,
            scroll_buttons: None,

            // Background Image / Position / Repeat / Size / Attachment / Clip / Origin
            background_image: vec![],
            background_position: vec![BackgroundPositionComputedValue::TwoValue(
                Box::new(BackgroundPositionComputedValue::Percent(0.0)),
                Box::new(BackgroundPositionComputedValue::Percent(0.0)),
            )],
            background_repeat: vec![BackgroundRepeatComputedValue::Repeat],
            corner_shape: zero_css_parser::values::CornerShapeValue::All(
                zero_css_parser::values::CornerShapeKind::Round,
            ),
            border_shape: zero_css_parser::values::BorderShapeValue::None,
            background_size: vec![BackgroundSizeComputedValue::Auto],
            background_attachment: vec![BackgroundAttachmentComputedValue::Scroll],
            background_clip: vec![BackgroundClipComputedValue::BorderBox],
            background_blend_mode: vec![MixBlendModeComputedValue::Normal],
            background_origin: BackgroundOriginComputedValue::PaddingBox,

            // Border Image (Source / Slice / Width / Repeat / Outset)
            border_image_source: BorderImageSourceComputedValue::None,
            border_image_slice: BorderImageSliceComputedValue {
                // R2764：CSS 初值 100%（Percent），paint 仅读 .fill（9-slice 采样未实现），
                // 故 Number→Percent 修正 paint-neutral，对齐 Chromium getComputedStyle "100%"。
                top: BorderImageSliceComputedComponent::Percent(100.0),
                right: BorderImageSliceComputedComponent::Percent(100.0),
                bottom: BorderImageSliceComputedComponent::Percent(100.0),
                left: BorderImageSliceComputedComponent::Percent(100.0),
                fill: false,
            },
            border_image_width: BorderImageWidthComputedValue {
                top: BorderImageWidthComputedComponent::Number(1.0),
                right: BorderImageWidthComputedComponent::Number(1.0),
                bottom: BorderImageWidthComputedComponent::Number(1.0),
                left: BorderImageWidthComputedComponent::Number(1.0),
            },
            border_image_repeat: BorderImageRepeatComputedValue {
                horizontal: BorderImageRepeatComputedMode::Stretch,
                vertical: BorderImageRepeatComputedMode::Stretch,
            },
            border_image_outset: BorderImageOutsetComputedValue {
                top: BorderImageOutsetComputedComponent::Number(0.0),
                right: BorderImageOutsetComputedComponent::Number(0.0),
                bottom: BorderImageOutsetComputedComponent::Number(0.0),
                left: BorderImageOutsetComputedComponent::Number(0.0),
            },

            // Mask Border（css-masking-1 §3.4–3.9 五长手；文法与 border-image 同构
            // 复用同一 computed 类型，初值差异：slice `0`（§3.5，border-image 为 100%）、
            // width `auto`（§3.6，border-image 为 1）。
            mask_border_source: BorderImageSourceComputedValue::None,
            mask_border_slice: BorderImageSliceComputedValue {
                top: BorderImageSliceComputedComponent::Number(0.0),
                right: BorderImageSliceComputedComponent::Number(0.0),
                bottom: BorderImageSliceComputedComponent::Number(0.0),
                left: BorderImageSliceComputedComponent::Number(0.0),
                fill: false,
            },
            mask_border_width: BorderImageWidthComputedValue {
                top: BorderImageWidthComputedComponent::Auto,
                right: BorderImageWidthComputedComponent::Auto,
                bottom: BorderImageWidthComputedComponent::Auto,
                left: BorderImageWidthComputedComponent::Auto,
            },
            mask_border_repeat: BorderImageRepeatComputedValue {
                horizontal: BorderImageRepeatComputedMode::Stretch,
                vertical: BorderImageRepeatComputedMode::Stretch,
            },
            mask_border_outset: BorderImageOutsetComputedValue {
                top: BorderImageOutsetComputedComponent::Number(0.0),
                right: BorderImageOutsetComputedComponent::Number(0.0),
                bottom: BorderImageOutsetComputedComponent::Number(0.0),
                left: BorderImageOutsetComputedComponent::Number(0.0),
            },

            text_shadow: Vec::new(),
            box_shadow: Vec::new(),
            clip_path: ClipPathComputedValue::None,
            clip_rule: ClipRuleComputedValue::Nonzero,
            svg_geometry: SvgGeometryComputed::default(),
            shape_outside: ShapeOutsideComputedValue::None,
            shape_margin: LengthValue::Px(0.0),
            shape_image_threshold: 0.0,
            clip: ClipRectComputedValue::Auto,
            mask_image: vec![],
            mask_mode: MaskModeComputedValue::MatchSource,
            // css-masking-1 §5.3–5.6：position 0% 0%、size auto、repeat repeat、
            // clip/origin border-box、composite add。
            mask_position: vec![BackgroundPositionComputedValue::TwoValue(
                Box::new(BackgroundPositionComputedValue::Percent(0.0)),
                Box::new(BackgroundPositionComputedValue::Percent(0.0)),
            )],
            mask_size: vec![BackgroundSizeComputedValue::Auto],
            mask_repeat: vec![BackgroundRepeatComputedValue::Repeat],
            mask_clip: vec![MaskClipComputedValue::Box(MaskGeometryBoxComputedValue::BorderBox)],
            mask_origin: vec![MaskGeometryBoxComputedValue::BorderBox],
            mask_composite: vec![MaskCompositeComputedValue::Add],
            before_pseudo: None,
            after_pseudo: None,
            marker_pseudo: None,
            placeholder_pseudo: None,
            placeholder_color_authored: false,
            selection_pseudo: None,
            first_letter_pseudo: None,
            initial_letter_synthesized: false,
            first_line_pseudo: None,
            // k136：异种伪元素槽（缺省空——存储门命中才建表，见字段注记）。
            other_pseudos: None,
        }
    }
}
