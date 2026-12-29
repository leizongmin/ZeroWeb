//! CSS 属性继承和初始值应用。

use super::parse::{fold_legacy_text_wrap_image, fold_legacy_white_space_image};
use super::types::*;

/// 刀 k38371：white-space 填充保 mode 部分拷（css-text-4 §white-space-property
/// §text-wrap-property mode 共享槽归属）。本元素 text-wrap 简写声明在级联表
/// 时（简写名 verbatim 入表、无 cascade 展开面），mode 分量由该声明拥有：
/// collapse 仍按继承拷父，mode/style 槽保本元素声明值，双 legacy 像重派生。
/// 整槽拷贝会把父 mode 回填覆盖简写 reset/声明分量（inheritance.html
/// 「Property text-wrap inherits」P2F 实证）。
/// https://drafts.csswg.org/css-text-4/#white-space-property
pub fn inherit_white_space_keep_mode(parent: &ComputedStyle, child: &mut ComputedStyle) {
    child.white_space_collapse = parent.white_space_collapse.clone();
    child.white_space = fold_legacy_white_space_image(&child.white_space_collapse, &child.text_wrap_mode);
    child.text_wrap = fold_legacy_text_wrap_image(&child.text_wrap_mode, &child.text_wrap_style);
}

/// 刀 k38371：text-wrap 填充保 mode 部分拷（上者的对称侧）。本元素
/// white-space 声明 verbatim 入级联表（face 展开不可达路径）时 mode 分量由
/// 该声明拥有：style 仍按继承拷父，mode 槽保本元素声明值，legacy 像重派生。
/// https://drafts.csswg.org/css-text-4/#text-wrap-property
pub fn inherit_text_wrap_keep_mode(parent: &ComputedStyle, child: &mut ComputedStyle) {
    child.text_wrap_style = parent.text_wrap_style;
    child.text_wrap = fold_legacy_text_wrap_image(&child.text_wrap_mode, &child.text_wrap_style);
}

/// 从父元素样式继承指定属性到子元素样式。
///
/// 返回 true 表示成功继承。
pub fn inherit_property(parent: &ComputedStyle, child: &mut ComputedStyle, property: &str) -> bool {
    match property {
        "color" => {
            child.color = parent.color.clone();
            true
        }
        "color-scheme" => {
            child.color_scheme_dark = parent.color_scheme_dark;
            true
        }
        // css-math-3 §math-depth Inherited: yes（wptfyi-css kc5r92 刀）。
        // <https://drafts.csswg.org/css-math-3/#propdef-math-depth>
        "math-depth" => {
            child.math_depth = parent.math_depth;
            true
        }
        "math-style" => {
            child.math_style = parent.math_style;
            true
        }
        // css-fonts-4 §font-palette-prop Inherited: yes（wptfyi-css kc5r94 刀）。
        // <https://drafts.csswg.org/css-fonts-4/#font-palette-prop>
        "font-palette" => {
            child.font_palette = parent.font_palette.clone();
            true
        }
        // CSSOM View §scroll-behavior：非继承属性；显式 inherit/unset 按父计算值拷贝。
        "scroll-behavior" => {
            child.scroll_behavior = parent.scroll_behavior;
            true
        }
        // css-scroll-animations-1：显式 `inherit` 关键字通道（这些属性本身
        // 不隐式继承；inherit/unset 级联关键字按父计算值拷贝）。
        // <https://drafts.csswg.org/css-scroll-animations-1/#animation-timeline>
        "animation-timeline" => {
            child.animation_timeline = parent.animation_timeline.clone();
            true
        }
        "scroll-timeline-name" => {
            child.scroll_timeline_name = parent.scroll_timeline_name.clone();
            true
        }
        "scroll-timeline-axis" => {
            child.scroll_timeline_axis = parent.scroll_timeline_axis.clone();
            true
        }
        "view-timeline-name" => {
            child.view_timeline_name = parent.view_timeline_name.clone();
            true
        }
        "view-timeline-axis" => {
            child.view_timeline_axis = parent.view_timeline_axis.clone();
            true
        }
        "view-timeline-inset" => {
            child.view_timeline_inset = parent.view_timeline_inset.clone();
            true
        }
        "timeline-scope" => {
            child.timeline_scope = parent.timeline_scope.clone();
            true
        }
        // css-values-5 §interpolate-size Inherited: yes（wptfyi-css k182 刀）。
        // 隐式继承（无级联值拷父链）在 inheritance.rs 补臂——本属性不在
        // known_properties 白名单，上方填充循环不可达；本臂服务显式
        // `inherit`/`unset` 关键字声明。
        // <https://drafts.csswg.org/css-values-5/#interpolate-size>
        "interpolate-size" => {
            child.interpolate_size = parent.interpolate_size;
            true
        }
        "fill" | "stroke" => {
            // SVG2 presentation 属性（R4280/R5187 存储）：fill/stroke 均为继承属性
            //（SVG2 §fill-stroke Inherited: yes；apply.rs 注的「继承由后续切片补」
            // 在此落地——driving: system-color-compute fill/stroke inherit child
            // 差分断言）。
            if property == "fill" {
                child.fill = parent.fill.clone();
            } else {
                child.stroke = parent.stroke.clone();
            }
            true
        }
        "font-family" => {
            child.font_family = parent.font_family.clone();
            true
        }
        "font-size" => {
            child.font_size = parent.font_size.clone();
            true
        }
        "font-weight" => {
            child.font_weight = parent.font_weight.clone();
            true
        }
        "font-style" => {
            child.font_style = parent.font_style.clone();
            true
        }
        "line-height" => {
            child.line_height = parent.line_height.clone();
            true
        }
        "font-size-adjust" => {
            child.font_size_adjust = parent.font_size_adjust.clone();
            true
        }
        "font-feature-settings" => {
            child.font_feature_settings = parent.font_feature_settings.clone();
            true
        }
        "font-variation-settings" => {
            child.font_variation_settings = parent.font_variation_settings.clone();
            true
        }
        "font-variant-ligatures" => {
            child.font_variant_ligatures = parent.font_variant_ligatures;
            true
        }
        "font-kerning" => {
            child.font_kerning = parent.font_kerning;
            true
        }
        "font-optical-sizing" => {
            child.font_optical_sizing = parent.font_optical_sizing;
            true
        }
        // 刀 O（css-fonts-4 §font-prop）：`font` 简写关键字通道（`font: inherit`/
        // `all: inherit` 级联）——按 expand_font 展开清单拷父 13 长手槽位（style/
        // weight/size/line-height/family/variant 五面/stretch/kerning），委托各
        // longhand 臂保单源。`font` 本身非继承属性（is_inherited 不含），本臂仅
        // 显式关键字声明可达。
        // <https://drafts.csswg.org/css-fonts-4/#font-prop>
        "font" => {
            for p in [
                "font-style",
                "font-weight",
                "font-size",
                "line-height",
                "font-family",
                "font-variant-ligatures",
                "font-variant-caps",
                "font-variant-numeric",
                "font-variant-east-asian",
                "font-variant-position",
                "font-variant-alternates",
                "font-stretch",
                "font-kerning",
                // css-fonts-4 §font-prop：简写关键字通道同复位 font-optical-sizing。
                "font-optical-sizing",
            ] {
                inherit_property(parent, child, p);
            }
            true
        }
        "font-synthesis" => {
            child.font_synthesis = parent.font_synthesis;
            true
        }
        "font-synthesis-weight" | "font-synthesis-style" | "font-synthesis-small-caps" | "font-synthesis-position" => {
            child.font_synthesis = parent.font_synthesis;
            true
        }
        "text-align" => {
            child.text_align = parent.text_align.clone();
            true
        }
        "text-transform" => {
            child.text_transform = parent.text_transform;
            true
        }
        "letter-spacing" => {
            child.letter_spacing = parent.letter_spacing.clone();
            child.letter_spacing_normal = parent.letter_spacing_normal;
            true
        }
        "text-emphasis-style" => {
            child.text_emphasis_style = parent.text_emphasis_style.clone();
            true
        }
        "text-emphasis-position" => {
            child.text_emphasis_position = parent.text_emphasis_position;
            true
        }
        "ruby-position" => {
            child.ruby_position = parent.ruby_position;
            true
        }
        "text-emphasis-color" => {
            child.text_emphasis_color = parent.text_emphasis_color.clone();
            true
        }
        "text-underline-offset" => {
            child.text_underline_offset = parent.text_underline_offset.clone();
            true
        }
        "word-spacing" => {
            child.word_spacing = parent.word_spacing.clone();
            true
        }
        // 刀 k38365：white-space 继承拷臂带组件槽（css-text-4 §white-space-
        // collapse/§text-wrap-mode Inherited: yes——collapse/wrap 拷贝后重派生
        // legacy 枚举像；white-space-trim Inherited: no 不拷，child 保自身值）。
        // https://drafts.csswg.org/css-text-4/#white-space-collapse
        "white-space" => {
            child.white_space_collapse = parent.white_space_collapse.clone();
            child.text_wrap_mode = parent.text_wrap_mode;
            child.white_space = fold_legacy_white_space_image(&parent.white_space_collapse, &parent.text_wrap_mode);
            // 刀 k38371：mode 共享槽拷贝后重派生 text-wrap legacy 枚举像（style
            // 分量不受 white-space 简写控制，保持 child 原值）。
            child.text_wrap = fold_legacy_text_wrap_image(&child.text_wrap_mode, &child.text_wrap_style);
            true
        }
        // 刀 k38365：white-space 长手继承臂（css-text-4 §white-space-collapse/
        // §text-wrap-mode Inherited: yes——填充循环逐长手拷父后重派生 legacy
        // 枚举像，槽位不变量 white_space ≡ fold(collapse, wrap) 在继承通道
        // 维持；与 white-space 拷臂同值幂等、注册序无关）。
        // https://drafts.csswg.org/css-text-4/#white-space-collapse
        "white-space-collapse" => {
            child.white_space_collapse = parent.white_space_collapse.clone();
            child.white_space = fold_legacy_white_space_image(&child.white_space_collapse, &child.text_wrap_mode);
            true
        }
        "text-wrap-mode" => {
            child.text_wrap_mode = parent.text_wrap_mode;
            child.white_space = fold_legacy_white_space_image(&child.white_space_collapse, &child.text_wrap_mode);
            // 刀 k38371：mode 共享槽拷贝后重派生 text-wrap legacy 枚举像（槽位
            // 不变量 text_wrap ≡ fold(mode, style) 在继承通道维持）。
            child.text_wrap = fold_legacy_text_wrap_image(&child.text_wrap_mode, &child.text_wrap_style);
            true
        }
        // 刀 k38371：text-wrap-style 继承臂（css-text-4 §text-wrap-style
        // Inherited: yes——填充循环拷父后重派生 legacy 枚举像；与 text-wrap
        // 拷臂同值幂等、注册序无关）。
        // https://drafts.csswg.org/css-text-4/#text-wrap-style
        "text-wrap-style" => {
            child.text_wrap_style = parent.text_wrap_style;
            child.text_wrap = fold_legacy_text_wrap_image(&child.text_wrap_mode, &child.text_wrap_style);
            true
        }
        // white-space-trim 非继承（css-text-4 §white-space-trim Inherited: no）
        // ——填充循环不可达；本臂仅服务显式 `inherit` 关键字通道（copy 父值）。
        "white-space-trim" => {
            child.white_space_trim = parent.white_space_trim.clone();
            true
        }
        "word-break" => {
            child.word_break = parent.word_break.clone();
            true
        }
        // CSS Text 断字族继承臂（css-text-3 §5.3 / css-text-4 §5.4/§5.5/§6，
        // wptfyi-css 刀 TEXT-INTERP 注册面）。
        "text-justify" => {
            child.text_justify = parent.text_justify;
            true
        }
        "hyphenate-limit-chars" => {
            child.hyphenate_limit_chars = parent.hyphenate_limit_chars.clone();
            true
        }
        "hyphenate-character" => {
            child.hyphenate_character = parent.hyphenate_character.clone();
            true
        }
        "text-autospace" => {
            // text-autospace 是继承属性（CSS Text 4 §8）。
            child.text_autospace = parent.text_autospace;
            true
        }
        "text-autospace-size" => {
            // text-autospace-size 是继承属性（CSS Text 4 §8，k38368）。
            child.text_autospace_size = parent.text_autospace_size;
            true
        }
        "text-spacing-trim" => {
            // text-spacing-trim 是继承属性（css-text-4 §9.3，k38370）。
            child.text_spacing_trim = parent.text_spacing_trim;
            true
        }
        // 刀 k38373：D2 继承族拷臂。wrap-inside 非继承（css-text-4 ED
        // Inherited: no），但其算属性名走 CSS `inherit` 关键字显式继承
        // 语义——显式 inherit 强制拷父值（不在此臂则回落通用 fallback
        // 丢值），本臂服务该面；初值/常规解析照 non-inherited 语义。
        "wrap-inside" => {
            child.wrap_inside = parent.wrap_inside;
            true
        }
        "hanging-punctuation" => {
            // hanging-punctuation 是继承属性（css-text-3 §5）。
            child.hanging_punctuation = parent.hanging_punctuation.clone();
            true
        }
        "text-fit" => {
            // text-fit 是继承属性（css-text-5 ED）。
            child.text_fit = parent.text_fit;
            true
        }
        "line-break" => {
            // line-break 是继承属性（CSS Text 3 §5.3）。
            child.line_break = parent.line_break.clone();
            true
        }
        "visibility" => {
            child.visibility = parent.visibility.clone();
            true
        }
        "cursor" => {
            child.cursor = parent.cursor.clone();
            true
        }
        "text-indent" => {
            child.text_indent = parent.text_indent.clone();
            true
        }
        "caption-side" => {
            child.caption_side = parent.caption_side.clone();
            true
        }
        "border-collapse" => {
            child.border_collapse = parent.border_collapse.clone();
            true
        }
        "quotes" => {
            child.quotes = parent.quotes.clone();
            true
        }
        "pointer-events" => {
            child.pointer_events = parent.pointer_events.clone();
            true
        }
        "overflow-wrap" => {
            child.overflow_wrap = parent.overflow_wrap.clone();
            true
        }
        "text-align-last" => {
            child.text_align_last = parent.text_align_last.clone();
            true
        }
        // 刀 k38373：text-align-all 继承臂（css-text-4 Inherited: yes）。
        "text-align-all" => {
            child.text_align_all = parent.text_align_all.clone();
            true
        }
        "text-group-align" => {
            child.text_group_align = parent.text_group_align.clone();
            true
        }
        "font-variant-numeric" => {
            child.font_variant_numeric = parent.font_variant_numeric.clone();
            true
        }
        "font-variant-caps" => {
            child.font_variant_caps = parent.font_variant_caps;
            true
        }
        "font-variant-east-asian" => {
            child.font_variant_east_asian = parent.font_variant_east_asian;
            true
        }
        "font-variant-position" => {
            child.font_variant_position = parent.font_variant_position;
            true
        }
        "font-variant-alternates" => {
            child.font_variant_alternates = parent.font_variant_alternates.clone();
            child.font_variant_alternates_features = parent.font_variant_alternates_features.clone();
            true
        }
        "font-stretch" => {
            child.font_stretch = parent.font_stretch;
            true
        }
        // css-fonts-4 §font-width-prop：font-width 为 font-stretch legacy alias，
        // 同字段同继承语义（级联槽位经 canonical_property_name 并入 font-stretch，
        // 本臂仅承接显式 inherit 关键字直应用面）。
        "font-width" => {
            child.font_stretch = parent.font_stretch;
            true
        }
        "direction" => {
            child.direction = parent.direction.clone();
            true
        }
        "tab-size" => {
            child.tab_size = parent.tab_size.clone();
            true
        }
        "accent-color" => {
            child.accent_color = parent.accent_color.clone();
            true
        }
        "caret-color" => {
            child.caret_color = parent.caret_color.clone();
            true
        }
        "caret-shape" => {
            child.caret_shape = parent.caret_shape.clone();
            true
        }
        // 刀 k38371：text-wrap 简写继承臂展开到 mode/style 双长手槽（css-text-4
        // §text-wrap-property，均 Inherited: yes）＋派生 legacy 枚举像——父槽为
        // 单源，child.text_wrap 直拷废弃（填充循环无哨路径的简写继承通道）。
        // https://drafts.csswg.org/css-text-4/#text-wrap-property
        "text-wrap" => {
            child.text_wrap_mode = parent.text_wrap_mode;
            child.text_wrap_style = parent.text_wrap_style;
            child.text_wrap = fold_legacy_text_wrap_image(&child.text_wrap_mode, &child.text_wrap_style);
            true
        }
        "hyphens" => {
            child.hyphens = parent.hyphens.clone();
            true
        }
        "text-box-trim" => {
            child.text_box_trim = parent.text_box_trim;
            true
        }
        "text-box-edge" => {
            child.text_box_edge = parent.text_box_edge;
            true
        }
        "text-shadow" => {
            child.text_shadow = parent.text_shadow.clone();
            true
        }
        "list-style-image" => {
            child.list_style_image = parent.list_style_image.clone();
            true
        }
        "list-style-type" => {
            child.list_style_type = parent.list_style_type.clone();
            true
        }
        "list-style-position" => {
            child.list_style_position = parent.list_style_position.clone();
            true
        }
        "empty-cells" => {
            child.empty_cells = parent.empty_cells.clone();
            true
        }
        "border-spacing" => {
            child.border_spacing = parent.border_spacing.clone();
            true
        }
        // ── 非继承属性（CSS `inherit` 关键字显式要求从父元素复制） ──
        "background-color" => {
            child.background_color = parent.background_color.clone();
            true
        }
        // box-shadow 非默认继承，但显式 `inherit` 关键字须生效（inheritance.rs Inherit arm
        // 对所有属性调用本函数）。driving: css-backgrounds box-shadow-currentcolor.html
        // `box-shadow: inherit`（A/B：R2462 修复前 13.79% FAIL → 修复后 0.00% PASS）。
        "box-shadow" => {
            child.box_shadow = parent.box_shadow.clone();
            true
        }
        // contain-intrinsic-size（R2462 系统审计：非继承属性缺 inherit case，
        // 显式 `inherit` 关键字须生效，同 box-shadow gap class）。
        "contain-intrinsic-size" => {
            child.contain_intrinsic_width = parent.contain_intrinsic_width.clone();
            child.contain_intrinsic_width_auto = parent.contain_intrinsic_width_auto;
            child.contain_intrinsic_height = parent.contain_intrinsic_height.clone();
            child.contain_intrinsic_height_auto = parent.contain_intrinsic_height_auto;
            true
        }
        // 长手同 gap class；KC-4：auto 旗标随继承同步（computed 值含 auto 关键字，
        // css-sizing-4 §8 继承按 computed 值进行）。
        "contain-intrinsic-width" => {
            child.contain_intrinsic_width = parent.contain_intrinsic_width.clone();
            child.contain_intrinsic_width_auto = parent.contain_intrinsic_width_auto;
            true
        }
        "contain-intrinsic-height" => {
            child.contain_intrinsic_height = parent.contain_intrinsic_height.clone();
            child.contain_intrinsic_height_auto = parent.contain_intrinsic_height_auto;
            true
        }
        // R2468：logical longhands 显式 inherit——inline→width、block→height
        //（水平书写模式等价；垂直模式轴交换由 converter 负责）。
        "contain-intrinsic-inline-size" => {
            child.contain_intrinsic_width = parent.contain_intrinsic_width.clone();
            child.contain_intrinsic_width_auto = parent.contain_intrinsic_width_auto;
            true
        }
        "contain-intrinsic-block-size" => {
            child.contain_intrinsic_height = parent.contain_intrinsic_height.clone();
            child.contain_intrinsic_height_auto = parent.contain_intrinsic_height_auto;
            true
        }
        "background-image" => {
            child.background_image = parent.background_image.clone();
            true
        }
        "background-position" => {
            child.background_position = parent.background_position.clone();
            true
        }
        // wptfyi-css 刀 A1d（css-backgrounds-4 §2.4）：单轴 longhand 独立继承——
        // 只补丁目标轴（child 另一轴保己值），父轴列表循环取模（层重复语义
        // css-backgrounds-3 §3，与 apply_advanced x/y 列表臂同模型）。
        "background-position-x" | "background-position-y" => {
            use BackgroundPositionComputedValue as Bpc;
            let horizontal = property == "background-position-x";
            if parent.background_position.is_empty() {
                return false;
            }
            let old = std::mem::take(&mut child.background_position);
            let child_base = if old.is_empty() {
                vec![Bpc::TwoValue(Box::new(Bpc::Percent(0.0)), Box::new(Bpc::Percent(0.0)))]
            } else {
                old
            };
            let other_axis = |layer: &Bpc| -> (Bpc, Bpc) {
                match layer {
                    Bpc::TwoValue(x, y) => ((**x).clone(), (**y).clone()),
                    Bpc::Top | Bpc::Bottom => (Bpc::Center, layer.clone()),
                    single => (single.clone(), Bpc::Center),
                }
            };
            let count = child_base.len().max(parent.background_position.len());
            child.background_position = (0..count)
                .map(|i| {
                    let (x, y) = other_axis(&child_base[i % child_base.len()]);
                    let (px, py) = other_axis(&parent.background_position[i % parent.background_position.len()]);
                    if horizontal {
                        Bpc::TwoValue(Box::new(px), Box::new(y))
                    } else {
                        Bpc::TwoValue(Box::new(x), Box::new(py))
                    }
                })
                .collect();
            true
        }
        "background-repeat" => {
            child.background_repeat = parent.background_repeat.clone();
            true
        }
        "background-size" => {
            child.background_size = parent.background_size.clone();
            true
        }
        "background-attachment" => {
            child.background_attachment = parent.background_attachment.clone();
            true
        }
        "background-clip" => {
            child.background_clip = parent.background_clip.clone();
            true
        }
        "background-blend-mode" => {
            child.background_blend_mode = parent.background_blend_mode.clone();
            true
        }
        "background-origin" => {
            child.background_origin = parent.background_origin.clone();
            true
        }
        "border-top-width" => {
            child.border_top_width = parent.border_top_width.clone();
            true
        }
        "border-right-width" => {
            child.border_right_width = parent.border_right_width.clone();
            true
        }
        "border-bottom-width" => {
            child.border_bottom_width = parent.border_bottom_width.clone();
            true
        }
        "border-left-width" => {
            child.border_left_width = parent.border_left_width.clone();
            true
        }
        "border-top-style" => {
            child.border_top_style = parent.border_top_style.clone();
            true
        }
        "border-right-style" => {
            child.border_right_style = parent.border_right_style.clone();
            true
        }
        "border-bottom-style" => {
            child.border_bottom_style = parent.border_bottom_style.clone();
            true
        }
        "border-left-style" => {
            child.border_left_style = parent.border_left_style.clone();
            true
        }
        "border-top-color" => {
            child.border_top_color = parent.border_top_color.clone();
            true
        }
        "border-right-color" => {
            child.border_right_color = parent.border_right_color.clone();
            true
        }
        "border-bottom-color" => {
            child.border_bottom_color = parent.border_bottom_color.clone();
            true
        }
        "border-left-color" => {
            child.border_left_color = parent.border_left_color.clone();
            true
        }
        "margin-top" => {
            child.margin_top = parent.margin_top.clone();
            true
        }
        "margin-right" => {
            child.margin_right = parent.margin_right.clone();
            true
        }
        "margin-bottom" => {
            child.margin_bottom = parent.margin_bottom.clone();
            true
        }
        "margin-left" => {
            child.margin_left = parent.margin_left.clone();
            true
        }
        "padding-top" => {
            child.padding_top = parent.padding_top.clone();
            true
        }
        "padding-right" => {
            child.padding_right = parent.padding_right.clone();
            true
        }
        "padding-bottom" => {
            child.padding_bottom = parent.padding_bottom.clone();
            true
        }
        "padding-left" => {
            child.padding_left = parent.padding_left.clone();
            true
        }
        "writing-mode" => {
            child.writing_mode = parent.writing_mode.clone();
            // R4443：sideways-lr/sideways-rl 旁路标记随 writing-mode 继承。
            child.writing_mode_sideways_lr = parent.writing_mode_sideways_lr;
            child.writing_mode_sideways_rl = parent.writing_mode_sideways_rl;
            true
        }
        // 盒模型尺寸（非继承属性，但 `inherit` 关键字显式要求从父元素复制计算值）。
        // 此前遗漏致 `max-width:inherit` 等静默失败（CSS2 max-width-104/max-height-104/
        // height-inherit-001 等 FAIL）。margin/padding 已在上文，补齐尺寸六属性。
        "width" => {
            child.width = parent.width.clone();
            true
        }
        "height" => {
            child.height = parent.height.clone();
            true
        }
        "min-width" => {
            child.min_width = parent.min_width.clone();
            true
        }
        "min-height" => {
            child.min_height = parent.min_height.clone();
            true
        }
        "max-width" => {
            child.max_width = parent.max_width.clone();
            true
        }
        "max-height" => {
            child.max_height = parent.max_height.clone();
            true
        }
        // R5128：logical sizing 族 `inherit` 关键字——按子元素 writing-mode 映射物理槽位
        // 后委托物理臂。主循环期 writing-mode 未定态时回落 horizontal-tb（与旧 canonical
        // 化等价；Concrete 值走 R4448 延迟臂才是定态映射）。
        "inline-size" | "block-size" | "min-inline-size" | "min-block-size" | "max-inline-size" | "max-block-size"
            if crate::cascade::logical_size_deferred_enabled() =>
        {
            match crate::property::apply_advanced::logical_alias_physical_slot(property, child, false) {
                Some(physical) => inherit_property(parent, child, &physical),
                None => false,
            }
        }
        // 定位 inset（非继承属性，但 `inherit` 关键字显式要求从父元素复制计算值）。
        // 此前遗漏致 `left:inherit` 等静默失败（CSS2 inherit-static-offset-001/002/003：
        // static 父 left:50px + relative 子 left:inherit 应继承 50px 偏移，却得 auto）。
        // CSS 2.1：left/top/right/bottom 的 computed value 是 specified value（即使
        // position:static 不应用，值仍保留供 inherit 取用）。
        "left" => {
            child.left = parent.left.clone();
            true
        }
        "right" => {
            child.right = parent.right.clone();
            true
        }
        "top" => {
            child.top = parent.top.clone();
            true
        }
        "bottom" => {
            child.bottom = parent.bottom.clone();
            true
        }
        // 定位/布局（display/float/position/clear 高频用于 `inherit`，display 36 案）。
        "display" => {
            child.display = parent.display.clone();
            true
        }
        "position" => {
            child.position = parent.position.clone();
            true
        }
        "float" => {
            child.float = parent.float.clone();
            true
        }
        "clear" => {
            child.clear = parent.clear.clone();
            true
        }
        "vertical-align" => {
            child.vertical_align = parent.vertical_align.clone();
            true
        }
        "z-index" => {
            child.z_index = parent.z_index.clone();
            true
        }
        "unicode-bidi" => {
            child.unicode_bidi = parent.unicode_bidi.clone();
            true
        }
        "clip" => {
            child.clip = parent.clip.clone();
            true
        }
        "table-layout" => {
            child.table_layout = parent.table_layout.clone();
            true
        }
        // box-sizing / overflow（`inherit` 显式要求时复制）
        "box-sizing" => {
            child.box_sizing = parent.box_sizing.clone();
            true
        }
        "overflow-x" => {
            child.overflow_x = parent.overflow_x.clone();
            true
        }
        "overflow-y" => {
            child.overflow_y = parent.overflow_y.clone();
            true
        }
        "overflow-clip-margin" => {
            child.overflow_clip_margin = parent.overflow_clip_margin.clone();
            true
        }
        // outline（visual-only，低风险）
        "outline-width" => {
            child.outline_width = parent.outline_width.clone();
            true
        }
        "outline-color" => {
            child.outline_color = parent.outline_color.clone();
            true
        }
        "outline-style" => {
            child.outline_style = parent.outline_style.clone();
            // R5383：声明标记随 outline_style 同步（ZW outline-style 继承口径一致——
            // 值来自作者链则 UA 环压制同链传递）。
            child.outline_style_declared = parent.outline_style_declared;
            true
        }
        "outline-offset" => {
            child.outline_offset = parent.outline_offset.clone();
            child.outline_offset_inset = parent.outline_offset_inset;
            true
        }
        // columns
        // R5133：column-count/column-width inherit 臂落地（R750 缓办解除）——前置的
        // 嵌套 multicol 列分布机制已落（R5132：平衡高重测/先推后放/列顶 margin 截断/
        // 宽度约束扣 margin）。R5129 复测时启用臂「可达且语义生效但渲染逐像素不变、
        // 002 同形微涨」的约束面已被机制修复移除。
        // https://www.w3.org/TR/css3-multicol/#cc
        "column-count" => {
            child.column_count = parent.column_count.clone();
            true
        }
        "column-width" => {
            child.column_width = parent.column_width.clone();
            true
        }
        // column-height：非继承属性（css-multicol-2 #ch），但 CSS-wide 关键字不受
        // 长手继承性限制（css-cascade inherit 语义作用于简写展开的每个长手）：
        // `columns: inherit` 经 expand_columns 落 column-height: inherit，本臂缺席
        // 时 column-height 落 initial(auto)→computed 序列化丢 height 段。参考引擎
        // columns:inherit 计算值含 height（columns-interpolation.html at(0)
        // 硬编码 `50px / 100px`）。
        // https://drafts.csswg.org/css-multicol-2/#ch
        "column-height" => {
            child.column_height = parent.column_height.clone();
            true
        }
        "column-rule-width" => {
            child.column_rule_width = parent.column_rule_width.clone();
            true
        }
        "column-rule-color" => {
            child.column_rule_color = parent.column_rule_color.clone();
            true
        }
        "row-rule-color" => {
            child.row_rule_color = parent.row_rule_color.clone();
            true
        }
        "row-rule-width" => {
            child.row_rule_width = parent.row_rule_width.clone();
            true
        }
        "row-rule-style" => {
            child.row_rule_style = parent.row_rule_style.clone();
            true
        }
        "column-rule-style" => {
            child.column_rule_style = parent.column_rule_style.clone();
            true
        }
        // rule-inset 8 longhand `inherit` 关键字臂（css-gaps-1 §inset）：非继承属性
        // 的显式 `inherit` = 复制父 computed 槽值（css-cascade-4 §7.3 关键字解析
        // 与 inherited-ness 无关——语料 interpolation 页 trans inherit→10px
        // from=20px 期望 px lerp 实证）。
        // https://drafts.csswg.org/css-cascade-4/#defaulting-keywords
        "column-rule-inset-cap-start" => {
            child.column_rule_inset_cap_start = parent.column_rule_inset_cap_start.clone();
            true
        }
        "column-rule-inset-cap-end" => {
            child.column_rule_inset_cap_end = parent.column_rule_inset_cap_end.clone();
            true
        }
        "column-rule-inset-junction-start" => {
            child.column_rule_inset_junction_start = parent.column_rule_inset_junction_start.clone();
            true
        }
        "column-rule-inset-junction-end" => {
            child.column_rule_inset_junction_end = parent.column_rule_inset_junction_end.clone();
            true
        }
        "row-rule-inset-cap-start" => {
            child.row_rule_inset_cap_start = parent.row_rule_inset_cap_start.clone();
            true
        }
        "row-rule-inset-cap-end" => {
            child.row_rule_inset_cap_end = parent.row_rule_inset_cap_end.clone();
            true
        }
        "row-rule-inset-junction-start" => {
            child.row_rule_inset_junction_start = parent.row_rule_inset_junction_start.clone();
            true
        }
        "row-rule-inset-junction-end" => {
            child.row_rule_inset_junction_end = parent.row_rule_inset_junction_end.clone();
            true
        }
        // rule behavior 关键字 longhand `inherit` 关键字臂（css-gaps-1，非继承
        // 属性显式 inherit 同 css-cascade-4 §7.3）。
        "column-rule-break" => {
            child.column_rule_break = parent.column_rule_break;
            true
        }
        "row-rule-break" => {
            child.row_rule_break = parent.row_rule_break;
            true
        }
        "column-rule-visibility-items" => {
            child.column_rule_visibility_items = parent.column_rule_visibility_items;
            true
        }
        "row-rule-visibility-items" => {
            child.row_rule_visibility_items = parent.row_rule_visibility_items;
            true
        }
        "rule-overlap" => {
            child.rule_overlap = parent.rule_overlap;
            true
        }
        "column-fill" => {
            child.column_fill = parent.column_fill.clone();
            true
        }
        "column-span" => {
            child.column_span = parent.column_span.clone();
            true
        }
        // counters
        "counter-reset" => {
            child.counter_reset = parent.counter_reset.clone();
            true
        }
        "counter-increment" => {
            child.counter_increment = parent.counter_increment.clone();
            true
        }
        "counter-set" => {
            child.counter_set = parent.counter_set.clone();
            true
        }
        // page-break
        "page-break-before" => {
            child.page_break_before = parent.page_break_before.clone();
            true
        }
        "page-break-after" => {
            child.page_break_after = parent.page_break_after.clone();
            true
        }
        "page-break-inside" => {
            child.page_break_inside = parent.page_break_inside.clone();
            true
        }
        // R5193（css-transforms-1 #transform-property / #transform-origin-property
        // computed value）：transform 系非继承属性遇显式 `inherit` 关键字复制父元素
        // **计算值**。计算值已由级联应用点绝对化（em → px，apply_advanced 同轮），
        // 直接复制不随子元素字号二次缩放（transform-inherit-001/
        // transform-inherit-origin-001：父字号下解析的 1em，子继承后仍是该绝对值，
        // 而非按子字号重解析声明值）。
        "transform" => {
            child.transform = parent.transform.clone();
            true
        }
        // mask-border-* 五长手（css-masking-1 §3.4–3.9，Inherited: no）遇显式
        // `inherit` 关键字复制父元素计算值（css-cascade-4 §inherit：inherit 对任何
        // 属性强制继承；transform 臂同口径先例）。此前无臂 → fallback false（无
        // 操作）→ 子保持旧值，inheritance.sub 页 does-not-inherit 的 target
        // inherit 步读回旧值即 Fail。
        // https://drafts.fxtf.org/css-masking/#the-mask-border
        "mask-border-source" => {
            child.mask_border_source = parent.mask_border_source.clone();
            true
        }
        "mask-border-slice" => {
            child.mask_border_slice = parent.mask_border_slice.clone();
            true
        }
        "mask-border-width" => {
            child.mask_border_width = parent.mask_border_width.clone();
            true
        }
        "mask-border-repeat" => {
            child.mask_border_repeat = parent.mask_border_repeat.clone();
            true
        }
        "mask-border-outset" => {
            child.mask_border_outset = parent.mask_border_outset.clone();
            true
        }
        // css-masking-1 §5.3–5.6 六长手全部非继承（Inherited: no），显式
        // `inherit` 关键字仍强制拷父计算值（css-cascade-4 §inherit；
        // mask-border-* 五长手臂同口径先例）。
        "mask-position" => {
            child.mask_position = parent.mask_position.clone();
            true
        }
        "mask-size" => {
            child.mask_size = parent.mask_size.clone();
            true
        }
        "mask-repeat" => {
            child.mask_repeat = parent.mask_repeat.clone();
            true
        }
        "mask-clip" => {
            child.mask_clip = parent.mask_clip.clone();
            true
        }
        "mask-origin" => {
            child.mask_origin = parent.mask_origin.clone();
            true
        }
        "mask-composite" => {
            child.mask_composite = parent.mask_composite.clone();
            true
        }
        "transform-origin" => {
            child.transform_origin_x = parent.transform_origin_x.clone();
            child.transform_origin_y = parent.transform_origin_y.clone();
            child.transform_origin_z = parent.transform_origin_z.clone();
            child.transform_origin_declared = parent.transform_origin_declared;
            true
        }
        // 刀 k177（wptfyi-css，2026-11-30）：flexbox 数值族显式 `inherit` 折叠——
        // css-flexbox-1 §flex-grow/§flex-shrink/§order/§flex-basis + css-sizing-4
        // §aspect-ratio（均 Inherited: no——本臂只服务显式 `inherit` 关键字声明，
        // css-cascade-4 §default-keywords inherit = 父 computed value，与继承性质
        // 无关）。此前缺席＝inherit_property no-op（_ => false）→ 子槽保持
        // ComputedStyle::default() 初值（flex-grow-interpolation `inherit→2` 全
        // 通道 got 插值自 0 实证；探针 r5518 双属性定谳）。
        "flex-grow" => {
            child.flex_grow = parent.flex_grow;
            true
        }
        "flex-shrink" => {
            child.flex_shrink = parent.flex_shrink;
            true
        }
        "flex-basis" => {
            child.flex_basis = parent.flex_basis.clone();
            true
        }
        "order" => {
            child.order = parent.order;
            true
        }
        "aspect-ratio" => {
            child.aspect_ratio = parent.aspect_ratio;
            child.aspect_ratio_wh = parent.aspect_ratio_wh;
            child.aspect_ratio_auto = parent.aspect_ratio_auto;
            true
        }
        // CSS Motion Path offset 簇（css-motion-1，均非继承属性）——显式
        // `inherit`/`unset`-继承语义关键字声明服务臂（k182 interpolate-size
        // 同形：不在继承填充白名单，隐式循环不可达；本臂只服务显式
        // CSS-wide 关键字解析，css-cascade-4 §7.1 inherit＝父计算值
        // 与属性是否继承无关）。wptfyi-css face2e：transition 通道
        // before-change 端点 `offset-distance: inherit` 无臂塌 0px，
        // from 端点 lerp(0px,20px,t) 全挂实证后补簇。
        // https://drafts.fxtf.org/css-motion-1/#offset-distance-property
        "offset-path" => {
            child.offset_path = parent.offset_path.clone();
            true
        }
        "offset-distance" => {
            child.offset_distance = parent.offset_distance.clone();
            true
        }
        "offset-rotate" => {
            child.offset_rotate = parent.offset_rotate.clone();
            true
        }
        "offset-anchor" => {
            child.offset_anchor = parent.offset_anchor.clone();
            true
        }
        "offset-position" => {
            child.offset_position = parent.offset_position.clone();
            true
        }
        // 刀 k38351（wptfyi-css，2026-12-20）：keyword_extras 继承族拷臂——
        // forced-color-adjust/color-interpolation-filters/text-underline-position
        // （is_inherited 注册配套，隐式继承循环与显式 inherit/unset 双通道）。
        // 刀 k38353（wptfyi-css，2026-12-20）：数值族六属性补臂——k38352 面
        // registry/继承表 +6 但本臂未同步，默认继承填充循环与显式关键字双通道
        // 落 `_ => false` no-op（orphans: inherit 回初值 2、zoom: inherit 回 1，
        // 探针 zz-k53-probe 定谳）。
        // 父无槽位则子保持缺席态＝initial（keyword_extras::keyword_extra_initial）。
        "forced-color-adjust"
        | "color-interpolation-filters"
        | "text-underline-position"
        | "orphans"
        | "widows"
        | "hyphenate-limit-lines"
        | "zoom"
        | "text-size-adjust"
        | "stroke-color" => {
            super::keyword_extras::inherit_into(parent, &mut child.keyword_extras, property);
            true
        }
        // 刀 k38379（wptfyi-css，2026-12-22）：非继承属性显式 `inherit` 关键字拷臂
        // 补全——css-cascade-4 §7.1：`inherit` ＝「父计算值」，与属性是否继承无关。
        // 此前 24 属性缺臂落 `_ => false` no-op（槽保初值）：interpolation-testcommon
        // `from: 'inherit'` transitions 通道（setup 写内联 from 值→computed 采样）
        // 端点塌初值，from 0px→20px 形 lerp 全挂（探针 zw-probe-inherit79{,b,c,d}
        // 定谳；k38353 数值族同谱系）。全部非继承属性 → 隐式继承填充循环（只走
        // is_inherited 白名单）不可达，本臂只服务显式关键字声明，零隐式漂移。
        // <https://drafts.csswg.org/css-cascade-4/#default>
        "backdrop-filter" => {
            child.backdrop_filter = parent.backdrop_filter.clone();
            true
        }
        "border-image-outset" => {
            child.border_image_outset = parent.border_image_outset.clone();
            true
        }
        "border-image-slice" => {
            child.border_image_slice = parent.border_image_slice.clone();
            true
        }
        "border-image-width" => {
            child.border_image_width = parent.border_image_width.clone();
            true
        }
        // 刀 k38384（wptfyi-css，2026-12-22）：border-image-source/repeat 显式
        // inherit 拷臂——k38380 批落了 outset/slice/width 三槽，source/repeat
        // 两槽漏缺（探针 84：child[inherit] 恒 "none"＝拷臂缺席实证；
        // css-backgrounds-3 §border-image-source Inherited: no，显式关键字仍
        // 无条件拷贝，同批口径）。<https://drafts.csswg.org/css-backgrounds-3/#border-image-source>
        "border-image-source" => {
            child.border_image_source = parent.border_image_source.clone();
            true
        }
        "border-image-repeat" => {
            child.border_image_repeat = parent.border_image_repeat.clone();
            true
        }
        // border-radius 简写 css-wide 声明经 expand_shorthands 展开到四角长手
        // （探针 79d：border-radius: inherit 全角塌 0px＝展开已达、长手缺臂实证）。
        "border-top-left-radius" => {
            child.border_top_left_radius = parent.border_top_left_radius.clone();
            true
        }
        "border-top-right-radius" => {
            child.border_top_right_radius = parent.border_top_right_radius.clone();
            true
        }
        "border-bottom-right-radius" => {
            child.border_bottom_right_radius = parent.border_bottom_right_radius.clone();
            true
        }
        "border-bottom-left-radius" => {
            child.border_bottom_left_radius = parent.border_bottom_left_radius.clone();
            true
        }
        "clip-path" => {
            child.clip_path = parent.clip_path.clone();
            true
        }
        "column-gap" => {
            child.column_gap = parent.column_gap.clone();
            true
        }
        // corner shape 8 长手单角拷（物理 TL/TR/BR/BL ＋ 逻辑别名同 apply_advanced
        // CS-1 分组映射；`with_corner` 升 PerCorner、仅取父同角，子其余角声明不动）。
        "corner-top-left-shape" | "corner-start-start-shape" => {
            child.corner_shape = child.corner_shape.with_corner(0, parent.corner_shape.corner(0));
            true
        }
        "corner-top-right-shape" | "corner-start-end-shape" => {
            child.corner_shape = child.corner_shape.with_corner(1, parent.corner_shape.corner(1));
            true
        }
        "corner-bottom-right-shape" | "corner-end-end-shape" => {
            child.corner_shape = child.corner_shape.with_corner(2, parent.corner_shape.corner(2));
            true
        }
        "corner-bottom-left-shape" | "corner-end-start-shape" => {
            child.corner_shape = child.corner_shape.with_corner(3, parent.corner_shape.corner(3));
            true
        }
        "filter" => {
            child.filter = parent.filter.clone();
            true
        }
        "grid-template-columns" => {
            child.grid_template_columns = parent.grid_template_columns.clone();
            true
        }
        "grid-template-rows" => {
            child.grid_template_rows = parent.grid_template_rows.clone();
            true
        }
        "opacity" => {
            child.opacity = parent.opacity;
            true
        }
        "perspective" => {
            child.perspective = parent.perspective.clone();
            true
        }
        "perspective-origin" => {
            child.perspective_origin_x = parent.perspective_origin_x.clone();
            child.perspective_origin_y = parent.perspective_origin_y.clone();
            true
        }
        "rotate" => {
            child.individual_rotate = parent.individual_rotate.clone();
            true
        }
        "row-gap" => {
            child.row_gap = parent.row_gap.clone();
            true
        }
        "scale" => {
            child.individual_scale = parent.individual_scale.clone();
            true
        }
        "shape-image-threshold" => {
            child.shape_image_threshold = parent.shape_image_threshold;
            true
        }
        "shape-margin" => {
            child.shape_margin = parent.shape_margin.clone();
            true
        }
        "shape-outside" => {
            child.shape_outside = parent.shape_outside.clone();
            true
        }
        "translate" => {
            child.individual_translate = parent.individual_translate.clone();
            true
        }
        _ => false,
    }
}

/// 将初始值设置到 ComputedStyle 的对应字段。
///
/// 返回 true 表示成功设置。
pub fn apply_initial_value(style: &mut ComputedStyle, property: &str) -> bool {
    let default_style = ComputedStyle::default();
    match property {
        // 盒模型
        "display" => {
            style.display = default_style.display;
            true
        }
        "position" => {
            style.position = default_style.position;
            true
        }
        "float" => {
            style.float = default_style.float;
            true
        }
        "clear" => {
            style.clear = default_style.clear;
            true
        }
        "list-style-type" => {
            style.list_style_type = default_style.list_style_type;
            true
        }
        "list-style-position" => {
            style.list_style_position = default_style.list_style_position;
            true
        }
        "list-style-image" => {
            style.list_style_image = default_style.list_style_image;
            true
        }
        "width" => {
            style.width = default_style.width;
            true
        }
        "height" => {
            style.height = default_style.height;
            true
        }
        "min-width" => {
            style.min_width = default_style.min_width;
            true
        }
        "min-height" => {
            style.min_height = default_style.min_height;
            true
        }
        "max-width" => {
            style.max_width = default_style.max_width;
            true
        }
        "max-height" => {
            style.max_height = default_style.max_height;
            true
        }
        // R5128：logical sizing 族 `initial`/`unset`——按元素 writing-mode 映射物理槽位
        // 后委托物理臂（主循环期未定态回落 horizontal-tb，同上 inherit 臂说明）。
        "inline-size" | "block-size" | "min-inline-size" | "min-block-size" | "max-inline-size" | "max-block-size"
            if crate::cascade::logical_size_deferred_enabled() =>
        {
            match crate::property::apply_advanced::logical_alias_physical_slot(property, style, false) {
                Some(physical) => apply_initial_value(style, &physical),
                None => false,
            }
        }
        // k188 支持性注册面（CSS.supports 前置门）与 R5128 实验域 gate 解耦：gate 关
        // （ZW_LOGICAL_SIZE 未设）时六逻辑 sizing 属性 initial 仍须有臂——apply 正常
        // 路径（apply_property_value）有对称非 gate 臂；未定态回落 horizontal-tb
        // 映射（同 R5128 未定态口径）。
        "inline-size" | "block-size" | "min-inline-size" | "min-block-size" | "max-inline-size" | "max-block-size" => {
            match crate::property::apply_advanced::logical_alias_physical_slot(property, style, false) {
                Some(physical) => apply_initial_value(style, &physical),
                None => false,
            }
        }
        "margin-top" => {
            style.margin_top = default_style.margin_top;
            true
        }
        "margin-right" => {
            style.margin_right = default_style.margin_right;
            true
        }
        "margin-bottom" => {
            style.margin_bottom = default_style.margin_bottom;
            true
        }
        "margin-left" => {
            style.margin_left = default_style.margin_left;
            true
        }
        "padding-top" => {
            style.padding_top = default_style.padding_top;
            true
        }
        "padding-right" => {
            style.padding_right = default_style.padding_right;
            true
        }
        "padding-bottom" => {
            style.padding_bottom = default_style.padding_bottom;
            true
        }
        "padding-left" => {
            style.padding_left = default_style.padding_left;
            true
        }
        "box-sizing" => {
            style.box_sizing = default_style.box_sizing;
            true
        }
        // 边框
        "border-top-width" => {
            style.border_top_width = default_style.border_top_width;
            true
        }
        "border-right-width" => {
            style.border_right_width = default_style.border_right_width;
            true
        }
        "border-bottom-width" => {
            style.border_bottom_width = default_style.border_bottom_width;
            true
        }
        "border-left-width" => {
            style.border_left_width = default_style.border_left_width;
            true
        }
        "border-top-color" => {
            style.border_top_color = default_style.border_top_color;
            true
        }
        "border-right-color" => {
            style.border_right_color = default_style.border_right_color;
            true
        }
        "border-bottom-color" => {
            style.border_bottom_color = default_style.border_bottom_color;
            true
        }
        "border-left-color" => {
            style.border_left_color = default_style.border_left_color;
            true
        }
        "border-top-style" => {
            style.border_top_style = default_style.border_top_style;
            true
        }
        "border-right-style" => {
            style.border_right_style = default_style.border_right_style;
            true
        }
        "border-bottom-style" => {
            style.border_bottom_style = default_style.border_bottom_style;
            true
        }
        "border-left-style" => {
            style.border_left_style = default_style.border_left_style;
            true
        }
        // R4574：四角 radius 声明同步其垂直轴槽位（border_radius_y 角序 [tl, tr, br, bl]）。
        "border-top-left-radius" => {
            style.border_top_left_radius = default_style.border_top_left_radius.clone();
            inherit_radius_y_slot(style, &default_style, 0);
            true
        }
        "border-top-right-radius" => {
            style.border_top_right_radius = default_style.border_top_right_radius.clone();
            inherit_radius_y_slot(style, &default_style, 1);
            true
        }
        "border-bottom-right-radius" => {
            style.border_bottom_right_radius = default_style.border_bottom_right_radius.clone();
            inherit_radius_y_slot(style, &default_style, 2);
            true
        }
        "border-bottom-left-radius" => {
            style.border_bottom_left_radius = default_style.border_bottom_left_radius.clone();
            inherit_radius_y_slot(style, &default_style, 3);
            true
        }
        // Outline
        "outline-width" => {
            style.outline_width = default_style.outline_width;
            true
        }
        "outline-style" => {
            style.outline_style = default_style.outline_style;
            style.outline_style_declared = false;
            true
        }
        "outline-color" => {
            style.outline_color = default_style.outline_color;
            true
        }
        "outline-offset" => {
            style.outline_offset = default_style.outline_offset;
            style.outline_offset_inset = default_style.outline_offset_inset;
            true
        }
        // 颜色和背景
        "fill" => {
            style.fill = default_style.fill;
            true
        }
        "color" => {
            style.color = default_style.color;
            true
        }
        "background-color" => {
            style.background_color = default_style.background_color;
            true
        }
        "opacity" => {
            style.opacity = default_style.opacity;
            true
        }
        "visibility" => {
            style.visibility = default_style.visibility;
            true
        }
        "content-visibility" => {
            style.content_visibility = default_style.content_visibility;
            true
        }
        // 字体
        "font-family" => {
            style.font_family = default_style.font_family;
            true
        }
        "font-size" => {
            style.font_size = default_style.font_size;
            true
        }
        "font-weight" => {
            style.font_weight = default_style.font_weight;
            true
        }
        "font-style" => {
            style.font_style = default_style.font_style;
            true
        }
        "line-height" => {
            style.line_height = default_style.line_height;
            true
        }
        "font-size-adjust" => {
            style.font_size_adjust = default_style.font_size_adjust.clone();
            true
        }
        "font-feature-settings" => {
            style.font_feature_settings = default_style.font_feature_settings;
            true
        }
        "font-variation-settings" => {
            style.font_variation_settings = default_style.font_variation_settings;
            true
        }
        "font-variant-ligatures" => {
            style.font_variant_ligatures = default_style.font_variant_ligatures;
            true
        }
        "font-kerning" => {
            style.font_kerning = default_style.font_kerning;
            true
        }
        "font-optical-sizing" => {
            style.font_optical_sizing = default_style.font_optical_sizing;
            true
        }
        // 刀 O（css-fonts-4 §font-prop）：`font` 简写关键字通道（`font: initial`/
        // `all: initial` 级联）——按 expand_font 展开清单重置 13 长手槽位（同
        // inherit 臂委托各 longhand 臂保单源）。
        // <https://drafts.csswg.org/css-fonts-4/#font-prop>
        "font" => {
            for p in [
                "font-style",
                "font-weight",
                "font-size",
                "line-height",
                "font-family",
                "font-variant-ligatures",
                "font-variant-caps",
                "font-variant-numeric",
                "font-variant-east-asian",
                "font-variant-position",
                "font-variant-alternates",
                "font-stretch",
                "font-kerning",
                // css-fonts-4 §font-prop：简写关键字通道同复位 font-optical-sizing。
                "font-optical-sizing",
            ] {
                apply_initial_value(style, p);
            }
            true
        }
        "font-synthesis" => {
            style.font_synthesis = default_style.font_synthesis;
            true
        }
        "font-synthesis-weight" => {
            style.font_synthesis.weight = true;
            true
        }
        "font-synthesis-style" => {
            style.font_synthesis.style = true;
            true
        }
        "font-synthesis-small-caps" => {
            style.font_synthesis.small_caps = true;
            true
        }
        "font-synthesis-position" => {
            style.font_synthesis.position = true;
            true
        }
        // 文本
        "text-align" => {
            style.text_align = default_style.text_align;
            true
        }
        "text-decoration" => {
            style.text_decoration = default_style.text_decoration;
            true
        }
        "text-decoration-line" => {
            style.text_decoration_line = default_style.text_decoration_line;
            true
        }
        "text-decoration-color" => {
            style.text_decoration_color = default_style.text_decoration_color;
            true
        }
        "text-decoration-style" => {
            style.text_decoration_style = default_style.text_decoration_style;
            true
        }
        "text-decoration-thickness" => {
            style.text_decoration_thickness = default_style.text_decoration_thickness.clone();
            true
        }
        "text-decoration-inset" => {
            style.text_decoration_inset = default_style.text_decoration_inset.clone();
            true
        }
        "text-underline-offset" => {
            style.text_underline_offset = default_style.text_underline_offset.clone();
            true
        }
        "text-decoration-skip-spaces" => {
            style.text_decoration_skip_spaces = default_style.text_decoration_skip_spaces;
            true
        }
        "text-emphasis-style" => {
            style.text_emphasis_style = default_style.text_emphasis_style.clone();
            true
        }
        "text-emphasis-position" => {
            style.text_emphasis_position = default_style.text_emphasis_position;
            true
        }
        "ruby-position" => {
            style.ruby_position = default_style.ruby_position;
            true
        }
        "text-emphasis-color" => {
            style.text_emphasis_color = default_style.text_emphasis_color;
            true
        }
        "text-transform" => {
            style.text_transform = default_style.text_transform;
            true
        }
        "letter-spacing" => {
            style.letter_spacing = default_style.letter_spacing;
            style.letter_spacing_normal = default_style.letter_spacing_normal;
            true
        }
        "word-spacing" => {
            style.word_spacing = default_style.word_spacing;
            true
        }
        // 刀 k38365：white-space 初始复位臂带组件槽（简写复位语义——三长手
        // 全复位 initial）。
        "white-space" => {
            style.white_space = default_style.white_space;
            style.white_space_collapse = default_style.white_space_collapse;
            style.text_wrap_mode = default_style.text_wrap_mode;
            style.white_space_trim = default_style.white_space_trim;
            // 刀 k38371：mode 共享槽复位后重派生 text-wrap legacy 枚举像。
            style.text_wrap = fold_legacy_text_wrap_image(&style.text_wrap_mode, &style.text_wrap_style);
            true
        }
        // 刀 k38365：white-space 长手初始复位臂（显式 initial/unset 关键字通道
        // ——collapse/wrap 复位后重派生 legacy 枚举像维持槽位不变量；trim 复位
        // none，枚举像不受 trim 影响）。
        // https://drafts.csswg.org/css-text-4/#white-space-collapse
        "white-space-collapse" => {
            style.white_space_collapse = default_style.white_space_collapse;
            style.white_space = fold_legacy_white_space_image(&style.white_space_collapse, &style.text_wrap_mode);
            true
        }
        "text-wrap-mode" => {
            style.text_wrap_mode = default_style.text_wrap_mode;
            style.white_space = fold_legacy_white_space_image(&style.white_space_collapse, &style.text_wrap_mode);
            // 刀 k38371：mode 复位后重派生 text-wrap legacy 枚举像。
            style.text_wrap = fold_legacy_text_wrap_image(&style.text_wrap_mode, &style.text_wrap_style);
            true
        }
        // 刀 k38371：text-wrap-style 初始复位臂（css-text-4 §text-wrap-style
        // Initial: auto——复位后重派生 legacy 枚举像）。
        // https://drafts.csswg.org/css-text-4/#text-wrap-style
        "text-wrap-style" => {
            style.text_wrap_style = default_style.text_wrap_style;
            style.text_wrap = fold_legacy_text_wrap_image(&style.text_wrap_mode, &style.text_wrap_style);
            true
        }
        // 刀 k38371：text-wrap 简写初始复位臂（简写复位语义——mode/style 双
        // 长手全复位 initial，legacy 枚举像随 fold 回 wrap）。
        // https://drafts.csswg.org/css-text-4/#text-wrap-property
        "text-wrap" => {
            style.text_wrap_mode = default_style.text_wrap_mode;
            style.text_wrap_style = default_style.text_wrap_style;
            style.text_wrap = default_style.text_wrap;
            true
        }
        "white-space-trim" => {
            style.white_space_trim = default_style.white_space_trim;
            true
        }
        "word-break" => {
            style.word_break = default_style.word_break;
            true
        }
        "text-autospace" => {
            style.text_autospace = default_style.text_autospace;
            true
        }
        "text-autospace-size" => {
            style.text_autospace_size = default_style.text_autospace_size;
            true
        }
        "text-spacing-trim" => {
            style.text_spacing_trim = default_style.text_spacing_trim;
            true
        }
        "text-spacing" => {
            // 简写无独立槽：initial 重置双长手槽（css-text-4 §9.4，k38370）。
            style.text_spacing_trim = default_style.text_spacing_trim;
            style.text_autospace = default_style.text_autospace;
            true
        }
        "line-break" => {
            style.line_break = default_style.line_break.clone();
            true
        }
        // 刀 k38373：D2 三新属性复位臂（initial/unset/revert 落初值面）。
        "wrap-inside" => {
            style.wrap_inside = default_style.wrap_inside;
            true
        }
        "hanging-punctuation" => {
            style.hanging_punctuation = default_style.hanging_punctuation.clone();
            true
        }
        "text-fit" => {
            style.text_fit = default_style.text_fit;
            true
        }
        "text-justify" => {
            style.text_justify = default_style.text_justify;
            true
        }
        "hyphenate-limit-chars" => {
            style.hyphenate_limit_chars = default_style.hyphenate_limit_chars.clone();
            true
        }
        "hyphenate-character" => {
            style.hyphenate_character = default_style.hyphenate_character.clone();
            true
        }
        "text-indent" => {
            style.text_indent = default_style.text_indent;
            true
        }
        "text-overflow" => {
            style.text_overflow = default_style.text_overflow;
            true
        }
        "transform-box" => {
            // transform-box 非继承（CSS Transforms 1）：inherit 关键字之外的通用重置面。
            style.transform_box = default_style.transform_box;
            true
        }
        "stroke-width" => {
            // stroke-width 非继承（SVG2 presentation）。
            style.stroke_width = default_style.stroke_width.clone();
            true
        }
        "table-layout" => {
            style.table_layout = default_style.table_layout;
            true
        }
        "caption-side" => {
            style.caption_side = default_style.caption_side;
            true
        }
        "border-collapse" => {
            style.border_collapse = default_style.border_collapse;
            true
        }
        "resize" => {
            style.resize = default_style.resize;
            true
        }
        "vertical-align" => {
            style.vertical_align = default_style.vertical_align;
            true
        }
        // Flexbox
        "flex-direction" => {
            style.flex_direction = default_style.flex_direction;
            true
        }
        "flex-wrap" => {
            style.flex_wrap = default_style.flex_wrap;
            style.flex_wrap_balanced = false;
            true
        }
        // k38414（css-flexbox-2 §6.1）：非继承属性 initial 重置
        "flex-line-count" => {
            style.flex_line_count = 1;
            true
        }
        "justify-content" => {
            style.justify_content = default_style.justify_content;
            true
        }
        "align-items" => {
            style.align_items = default_style.align_items;
            style.align_items_explicit_stretch = false;
            true
        }
        "align-self" => {
            style.align_self = default_style.align_self;
            true
        }
        "flex-grow" => {
            style.flex_grow = default_style.flex_grow;
            true
        }
        "flex-shrink" => {
            style.flex_shrink = default_style.flex_shrink;
            true
        }
        "flex-basis" => {
            style.flex_basis = default_style.flex_basis;
            true
        }
        "gap" => {
            style.gap = default_style.gap;
            true
        }
        "column-gap" => {
            style.column_gap = default_style.column_gap;
            true
        }
        "row-gap" => {
            style.row_gap = default_style.row_gap;
            true
        }
        "order" => {
            style.order = default_style.order;
            true
        }
        // css-math-3 §math-depth：initial/unset 复位＝Initial auto-add（父链基 0
        // 求值＝0）。<https://drafts.csswg.org/css-math-3/#propdef-math-depth>
        "math-depth" => {
            style.math_depth = default_style.math_depth;
            true
        }
        "math-style" => {
            style.math_style = default_style.math_style;
            true
        }
        // css-view-transitions-1 §view-transition-name-prop：initial/unset 复位
        //＝Initial none（Inherited: no——inherit_property 不拷父值）。
        // <https://drafts.csswg.org/css-view-transitions/#view-transition-name-prop>
        "view-transition-name" => {
            style.view_transition_name = default_style.view_transition_name.clone();
            true
        }
        // css-fonts-4 §font-palette-prop：initial/unset 复位＝Initial normal
        //（Inherited: yes——inherit_property 已加父→子拷贝臂）。
        // <https://drafts.csswg.org/css-fonts-4/#font-palette-prop>
        "font-palette" => {
            style.font_palette = default_style.font_palette.clone();
            true
        }
        // css-scroll-animations-1 §animation-timeline：initial/unset 复位＝
        // Initial auto（Inherited: no——inherit_property 不拷父值，与
        // view-transition-name 同向）。
        // <https://drafts.csswg.org/css-scroll-animations-1/#animation-timeline>
        "animation-timeline" => {
            style.animation_timeline = default_style.animation_timeline.clone();
            true
        }
        "scroll-timeline-name" => {
            style.scroll_timeline_name = default_style.scroll_timeline_name.clone();
            true
        }
        "scroll-timeline-axis" => {
            style.scroll_timeline_axis = default_style.scroll_timeline_axis.clone();
            true
        }
        "view-timeline-name" => {
            style.view_timeline_name = default_style.view_timeline_name.clone();
            true
        }
        "view-timeline-axis" => {
            style.view_timeline_axis = default_style.view_timeline_axis.clone();
            true
        }
        "view-timeline-inset" => {
            style.view_timeline_inset = default_style.view_timeline_inset.clone();
            true
        }
        "timeline-scope" => {
            style.timeline_scope = default_style.timeline_scope.clone();
            true
        }
        // Grid
        "grid-template-columns" => {
            style.grid_template_columns = default_style.grid_template_columns;
            // 刀 k380: subgrid 侧槽随 initial 复位（default 恒 None）。
            style.grid_template_columns_subgrid = default_style.grid_template_columns_subgrid;
            true
        }
        "grid-template-rows" => {
            style.grid_template_rows = default_style.grid_template_rows;
            style.grid_template_rows_subgrid = default_style.grid_template_rows_subgrid;
            true
        }
        "grid-auto-flow" => {
            style.grid_auto_flow = default_style.grid_auto_flow;
            true
        }
        "grid-column-start" => {
            style.grid_column_start = default_style.grid_column_start;
            true
        }
        "grid-column-end" => {
            style.grid_column_end = default_style.grid_column_end;
            true
        }
        "grid-row-start" => {
            style.grid_row_start = default_style.grid_row_start;
            true
        }
        "grid-row-end" => {
            style.grid_row_end = default_style.grid_row_end;
            true
        }
        "grid-auto-rows" => {
            style.grid_auto_rows = default_style.grid_auto_rows;
            true
        }
        "grid-auto-columns" => {
            style.grid_auto_columns = default_style.grid_auto_columns;
            true
        }
        "grid-template-areas" => {
            style.grid_template_areas = default_style.grid_template_areas;
            true
        }
        // CSS Grid Lanes 属性族（刀 GRID-LANES-REGISTER）。
        "grid-lanes-direction" => {
            style.grid_lanes_direction = default_style.grid_lanes_direction;
            true
        }
        "grid-lanes-pack" => {
            style.grid_lanes_pack = default_style.grid_lanes_pack;
            true
        }
        "fit-tolerance" => {
            style.fit_tolerance = default_style.fit_tolerance;
            true
        }
        "flow-tolerance" => {
            style.flow_tolerance = default_style.flow_tolerance;
            true
        }
        // 定位
        "top" => {
            style.top = default_style.top;
            true
        }
        "right" => {
            style.right = default_style.right;
            true
        }
        "bottom" => {
            style.bottom = default_style.bottom;
            true
        }
        "left" => {
            style.left = default_style.left;
            true
        }
        "z-index" => {
            style.z_index = default_style.z_index;
            true
        }
        // Overflow
        "overflow-x" => {
            style.overflow_x = default_style.overflow_x;
            true
        }
        "overflow-y" => {
            style.overflow_y = default_style.overflow_y;
            true
        }
        "overflow-clip-margin" => {
            style.overflow_clip_margin = default_style.overflow_clip_margin.clone();
            true
        }
        // Aspect Ratio
        "aspect-ratio" => {
            style.aspect_ratio = default_style.aspect_ratio;
            style.aspect_ratio_auto = default_style.aspect_ratio_auto;
            style.aspect_ratio_wh = default_style.aspect_ratio_wh;
            true
        }
        // Cursor
        "cursor" => {
            style.cursor = default_style.cursor;
            true
        }
        // Transform
        "transform" => {
            style.transform = default_style.transform;
            true
        }
        "transform-origin" => {
            style.transform_origin_x = default_style.transform_origin_x;
            style.transform_origin_y = default_style.transform_origin_y;
            style.transform_origin_z = default_style.transform_origin_z;
            style.transform_origin_declared = false;
            true
        }
        // 独立变换三属性（css-transforms-2 §individual-transforms）：初始 none——
        // individual_* 字段置 None（registry known_properties 白名单接入配套，
        // CSS.supports 门修复 g12 批）。
        "rotate" => {
            style.individual_rotate = None;
            true
        }
        "translate" => {
            style.individual_translate = None;
            true
        }
        "scale" => {
            style.individual_scale = None;
            true
        }
        // CSS Motion Path offset 簇（css-motion-1，非继承）spec 初始：
        // path none / distance 0 / rotate auto / anchor auto。
        "offset-path" => {
            style.offset_path = None;
            true
        }
        "offset-distance" => {
            style.offset_distance = Some(LengthValue::Px(0.0));
            true
        }
        "offset-rotate" => {
            style.offset_rotate = Some(OffsetRotateValue::Auto);
            true
        }
        "offset-anchor" => {
            style.offset_anchor = None;
            true
        }
        "offset-position" => {
            style.offset_position = Some(OffsetPositionValue::Normal);
            true
        }
        // offset 简写（刀 MOTION-1b 补：MOTION-1 known_properties 注册缺
        // apply_initial_value 臂）——整簇回初始（css-motion-1 §offset）。
        "offset" => {
            style.offset_path = None;
            style.offset_distance = Some(LengthValue::Px(0.0));
            style.offset_rotate = Some(OffsetRotateValue::Auto);
            style.offset_position = Some(OffsetPositionValue::Normal);
            true
        }
        "perspective" => {
            style.perspective = default_style.perspective;
            true
        }
        "perspective-origin" => {
            style.perspective_origin_x = default_style.perspective_origin_x;
            style.perspective_origin_y = default_style.perspective_origin_y;
            true
        }
        "transform-style" => {
            style.transform_style = default_style.transform_style;
            true
        }
        "backface-visibility" => {
            style.backface_visibility = default_style.backface_visibility;
            true
        }
        // Transitions
        "transition-property" => {
            style.transition_property = default_style.transition_property;
            true
        }
        "transition-duration" => {
            style.transition_duration = default_style.transition_duration;
            true
        }
        "transition-timing-function" => {
            style.transition_timing_function = default_style.transition_timing_function;
            true
        }
        "transition-delay" => {
            style.transition_delay = default_style.transition_delay;
            true
        }
        "transition-behavior" => {
            style.transition_behavior = default_style.transition_behavior;
            true
        }
        // Animations
        "animation-name" => {
            style.animation_name = default_style.animation_name;
            true
        }
        "animation-duration" => {
            style.animation_duration = default_style.animation_duration;
            true
        }
        "animation-timing-function" => {
            style.animation_timing_function = default_style.animation_timing_function;
            true
        }
        "animation-delay" => {
            style.animation_delay = default_style.animation_delay;
            true
        }
        "animation-iteration-count" => {
            style.animation_iteration_count = default_style.animation_iteration_count;
            true
        }
        "animation-direction" => {
            style.animation_direction = default_style.animation_direction;
            true
        }
        "animation-fill-mode" => {
            style.animation_fill_mode = default_style.animation_fill_mode;
            true
        }
        "animation-play-state" => {
            style.animation_play_state = default_style.animation_play_state;
            true
        }
        "animation-composition" => {
            style.animation_composition = default_style.animation_composition;
            true
        }
        // css-scroll-animations-1 §animation-range-start/end：初值 normal（空列表
        // ⇒ gCS 臂回落 "normal"）。
        "animation-range-start" => {
            style.animation_range_start = default_style.animation_range_start;
            true
        }
        "animation-range-end" => {
            style.animation_range_end = default_style.animation_range_end;
            true
        }
        "timeline-trigger-active-range-start" => {
            style.timeline_trigger_active_range_start = default_style.timeline_trigger_active_range_start.clone();
            true
        }
        "timeline-trigger-active-range-end" => {
            style.timeline_trigger_active_range_end = default_style.timeline_trigger_active_range_end.clone();
            true
        }
        "timeline-trigger-activation-range-start" => {
            style.timeline_trigger_activation_range_start =
                default_style.timeline_trigger_activation_range_start.clone();
            true
        }
        "timeline-trigger-activation-range-end" => {
            style.timeline_trigger_activation_range_end = default_style.timeline_trigger_activation_range_end.clone();
            true
        }
        "timeline-trigger-name" => {
            style.timeline_trigger_name = default_style.timeline_trigger_name.clone();
            true
        }
        "timeline-trigger-source" => {
            style.timeline_trigger_source = default_style.timeline_trigger_source.clone();
            true
        }
        "trigger-scope" => {
            style.trigger_scope = default_style.trigger_scope.clone();
            true
        }
        "animation-trigger" => {
            style.animation_trigger = default_style.animation_trigger.clone();
            true
        }
        // Scroll Snap
        "scroll-snap-type" => {
            style.scroll_snap_type = default_style.scroll_snap_type;
            true
        }
        "scroll-snap-align" => {
            style.scroll_snap_align = default_style.scroll_snap_align;
            true
        }
        "scroll-snap-stop" => {
            style.scroll_snap_stop = default_style.scroll_snap_stop;
            true
        }
        "scroll-margin-top" => {
            style.scroll_margin_top = default_style.scroll_margin_top;
            true
        }
        "scroll-margin-right" => {
            style.scroll_margin_right = default_style.scroll_margin_right;
            true
        }
        "scroll-margin-bottom" => {
            style.scroll_margin_bottom = default_style.scroll_margin_bottom;
            true
        }
        "scroll-margin-left" => {
            style.scroll_margin_left = default_style.scroll_margin_left;
            true
        }
        "scroll-padding-top" => {
            style.scroll_padding_top = default_style.scroll_padding_top;
            true
        }
        "scroll-padding-right" => {
            style.scroll_padding_right = default_style.scroll_padding_right;
            true
        }
        "scroll-padding-bottom" => {
            style.scroll_padding_bottom = default_style.scroll_padding_bottom;
            true
        }
        "scroll-padding-left" => {
            style.scroll_padding_left = default_style.scroll_padding_left;
            true
        }
        // Container Query
        "container-type" => {
            style.container_type = default_style.container_type;
            true
        }
        "container-name" => {
            style.container_name = default_style.container_name;
            true
        }
        // Writing Mode
        "writing-mode" => {
            style.writing_mode = default_style.writing_mode;
            // R4443：initial 复位同步旁路标记（default false）。
            style.writing_mode_sideways_lr = default_style.writing_mode_sideways_lr;
            style.writing_mode_sideways_rl = default_style.writing_mode_sideways_rl;
            true
        }
        // Counters / Content / Quotes
        "counter-reset" => {
            style.counter_reset = default_style.counter_reset;
            true
        }
        "counter-increment" => {
            style.counter_increment = default_style.counter_increment;
            true
        }
        "counter-set" => {
            style.counter_set = default_style.counter_set;
            true
        }
        "content" => {
            style.content = default_style.content;
            true
        }
        "quotes" => {
            style.quotes = default_style.quotes;
            true
        }
        // Page Break
        "page-break-before" => {
            style.page_break_before = default_style.page_break_before;
            true
        }
        "page-break-after" => {
            style.page_break_after = default_style.page_break_after;
            true
        }
        "page-break-inside" => {
            style.page_break_inside = default_style.page_break_inside;
            true
        }
        // 其他
        "box-decoration-break" => {
            style.box_decoration_break = default_style.box_decoration_break;
            true
        }
        "image-rendering" => {
            style.image_rendering = default_style.image_rendering;
            true
        }
        "isolation" => {
            style.isolation = default_style.isolation;
            true
        }
        "scroll-behavior" => {
            style.scroll_behavior = default_style.scroll_behavior;
            true
        }
        "overlay" => {
            style.overlay = default_style.overlay;
            true
        }
        // Break
        "break-inside" => {
            style.break_inside = default_style.break_inside;
            true
        }
        "break-before" => {
            style.break_before = default_style.break_before;
            true
        }
        "break-after" => {
            style.break_after = default_style.break_after;
            true
        }
        // Column Rule
        // 简写 `initial`/`unset`：三子属性槽一起回落（CSS Multicol §6.2）。
        "column-rule" => {
            style.column_rule_width = default_style.column_rule_width;
            style.column_rule_style = default_style.column_rule_style;
            style.column_rule_color = default_style.column_rule_color.clone();
            true
        }
        // rule-color 简写 `initial`/`unset`：row/column 双 rule-color 一起回落
        //（css-gaps-1 §rule-shorthand-properties，column-rule 臂同款）。
        "rule-color" => {
            style.row_rule_color = default_style.row_rule_color.clone();
            style.column_rule_color = default_style.column_rule_color.clone();
            true
        }
        // rule / row-rule 简写 `initial`/`unset`：全部子属性槽一起回落
        //（css-gaps-1 §rule-shorthand-properties，rule-color 臂同款）。
        "rule" => {
            style.column_rule_width = default_style.column_rule_width.clone();
            style.column_rule_style = default_style.column_rule_style.clone();
            style.column_rule_color = default_style.column_rule_color.clone();
            style.row_rule_width = default_style.row_rule_width.clone();
            style.row_rule_style = default_style.row_rule_style.clone();
            style.row_rule_color = default_style.row_rule_color.clone();
            true
        }
        "row-rule" => {
            style.row_rule_width = default_style.row_rule_width.clone();
            style.row_rule_style = default_style.row_rule_style.clone();
            style.row_rule_color = default_style.row_rule_color.clone();
            true
        }
        "rule-width" => {
            style.row_rule_width = default_style.row_rule_width.clone();
            style.column_rule_width = default_style.column_rule_width.clone();
            true
        }
        "rule-style" => {
            style.row_rule_style = default_style.row_rule_style.clone();
            style.column_rule_style = default_style.column_rule_style.clone();
            true
        }
        // rule-inset 简写族复位（css-gaps-1 §inset，15 简写）：目标槽按简写投影
        // 精准回落各槽初值（cap 0px / junction 0%——default_impl 口径；
        // rule-width/rule-style 臂同模板）。
        // https://drafts.csswg.org/css-gaps-1/#inset
        "rule-inset" => {
            style.column_rule_inset_cap_start = default_style.column_rule_inset_cap_start.clone();
            style.column_rule_inset_cap_end = default_style.column_rule_inset_cap_end.clone();
            style.column_rule_inset_junction_start = default_style.column_rule_inset_junction_start.clone();
            style.column_rule_inset_junction_end = default_style.column_rule_inset_junction_end.clone();
            style.row_rule_inset_cap_start = default_style.row_rule_inset_cap_start.clone();
            style.row_rule_inset_cap_end = default_style.row_rule_inset_cap_end.clone();
            style.row_rule_inset_junction_start = default_style.row_rule_inset_junction_start.clone();
            style.row_rule_inset_junction_end = default_style.row_rule_inset_junction_end.clone();
            true
        }
        "rule-inset-cap" => {
            style.column_rule_inset_cap_start = default_style.column_rule_inset_cap_start.clone();
            style.column_rule_inset_cap_end = default_style.column_rule_inset_cap_end.clone();
            style.row_rule_inset_cap_start = default_style.row_rule_inset_cap_start.clone();
            style.row_rule_inset_cap_end = default_style.row_rule_inset_cap_end.clone();
            true
        }
        "rule-inset-junction" => {
            style.column_rule_inset_junction_start = default_style.column_rule_inset_junction_start.clone();
            style.column_rule_inset_junction_end = default_style.column_rule_inset_junction_end.clone();
            style.row_rule_inset_junction_start = default_style.row_rule_inset_junction_start.clone();
            style.row_rule_inset_junction_end = default_style.row_rule_inset_junction_end.clone();
            true
        }
        "rule-inset-start" => {
            style.column_rule_inset_cap_start = default_style.column_rule_inset_cap_start.clone();
            style.column_rule_inset_junction_start = default_style.column_rule_inset_junction_start.clone();
            style.row_rule_inset_cap_start = default_style.row_rule_inset_cap_start.clone();
            style.row_rule_inset_junction_start = default_style.row_rule_inset_junction_start.clone();
            true
        }
        "rule-inset-end" => {
            style.column_rule_inset_cap_end = default_style.column_rule_inset_cap_end.clone();
            style.column_rule_inset_junction_end = default_style.column_rule_inset_junction_end.clone();
            style.row_rule_inset_cap_end = default_style.row_rule_inset_cap_end.clone();
            style.row_rule_inset_junction_end = default_style.row_rule_inset_junction_end.clone();
            true
        }
        "column-rule-inset" => {
            style.column_rule_inset_cap_start = default_style.column_rule_inset_cap_start.clone();
            style.column_rule_inset_cap_end = default_style.column_rule_inset_cap_end.clone();
            style.column_rule_inset_junction_start = default_style.column_rule_inset_junction_start.clone();
            style.column_rule_inset_junction_end = default_style.column_rule_inset_junction_end.clone();
            true
        }
        "column-rule-inset-cap" => {
            style.column_rule_inset_cap_start = default_style.column_rule_inset_cap_start.clone();
            style.column_rule_inset_cap_end = default_style.column_rule_inset_cap_end.clone();
            true
        }
        "column-rule-inset-junction" => {
            style.column_rule_inset_junction_start = default_style.column_rule_inset_junction_start.clone();
            style.column_rule_inset_junction_end = default_style.column_rule_inset_junction_end.clone();
            true
        }
        "column-rule-inset-start" => {
            style.column_rule_inset_cap_start = default_style.column_rule_inset_cap_start.clone();
            style.column_rule_inset_junction_start = default_style.column_rule_inset_junction_start.clone();
            true
        }
        "column-rule-inset-end" => {
            style.column_rule_inset_cap_end = default_style.column_rule_inset_cap_end.clone();
            style.column_rule_inset_junction_end = default_style.column_rule_inset_junction_end.clone();
            true
        }
        "row-rule-inset" => {
            style.row_rule_inset_cap_start = default_style.row_rule_inset_cap_start.clone();
            style.row_rule_inset_cap_end = default_style.row_rule_inset_cap_end.clone();
            style.row_rule_inset_junction_start = default_style.row_rule_inset_junction_start.clone();
            style.row_rule_inset_junction_end = default_style.row_rule_inset_junction_end.clone();
            true
        }
        "row-rule-inset-cap" => {
            style.row_rule_inset_cap_start = default_style.row_rule_inset_cap_start.clone();
            style.row_rule_inset_cap_end = default_style.row_rule_inset_cap_end.clone();
            true
        }
        "row-rule-inset-junction" => {
            style.row_rule_inset_junction_start = default_style.row_rule_inset_junction_start.clone();
            style.row_rule_inset_junction_end = default_style.row_rule_inset_junction_end.clone();
            true
        }
        "row-rule-inset-start" => {
            style.row_rule_inset_cap_start = default_style.row_rule_inset_cap_start.clone();
            style.row_rule_inset_junction_start = default_style.row_rule_inset_junction_start.clone();
            true
        }
        "row-rule-inset-end" => {
            style.row_rule_inset_cap_end = default_style.row_rule_inset_cap_end.clone();
            style.row_rule_inset_junction_end = default_style.row_rule_inset_junction_end.clone();
            true
        }
        // rule-inset 8 longhand 槽复位（初值 0px 非继承，逐名精准回落）。
        "column-rule-inset-cap-start" => {
            style.column_rule_inset_cap_start = default_style.column_rule_inset_cap_start.clone();
            true
        }
        "column-rule-inset-cap-end" => {
            style.column_rule_inset_cap_end = default_style.column_rule_inset_cap_end.clone();
            true
        }
        "column-rule-inset-junction-start" => {
            style.column_rule_inset_junction_start = default_style.column_rule_inset_junction_start.clone();
            true
        }
        "column-rule-inset-junction-end" => {
            style.column_rule_inset_junction_end = default_style.column_rule_inset_junction_end.clone();
            true
        }
        "row-rule-inset-cap-start" => {
            style.row_rule_inset_cap_start = default_style.row_rule_inset_cap_start.clone();
            true
        }
        "row-rule-inset-cap-end" => {
            style.row_rule_inset_cap_end = default_style.row_rule_inset_cap_end.clone();
            true
        }
        "row-rule-inset-junction-start" => {
            style.row_rule_inset_junction_start = default_style.row_rule_inset_junction_start.clone();
            true
        }
        "row-rule-inset-junction-end" => {
            style.row_rule_inset_junction_end = default_style.row_rule_inset_junction_end.clone();
            true
        }
        // rule behavior 关键字 longhand 复位（初值非继承，逐名精准回落）。
        "column-rule-break" => {
            style.column_rule_break = default_style.column_rule_break;
            true
        }
        "row-rule-break" => {
            style.row_rule_break = default_style.row_rule_break;
            true
        }
        "column-rule-visibility-items" => {
            style.column_rule_visibility_items = default_style.column_rule_visibility_items;
            true
        }
        "row-rule-visibility-items" => {
            style.row_rule_visibility_items = default_style.row_rule_visibility_items;
            true
        }
        "rule-overlap" => {
            style.rule_overlap = default_style.rule_overlap;
            true
        }
        // rule-break / rule-visibility-items 简写复位（css-gaps-1 §rule-
        // shorthand-properties）：column/row 双槽一起回落（rule-color 简写
        // 复位臂同款先例；R5600 入册时遗漏，initial_value 完整性测试钉面）。
        "rule-break" => {
            style.column_rule_break = default_style.column_rule_break;
            style.row_rule_break = default_style.row_rule_break;
            true
        }
        "rule-visibility-items" => {
            style.column_rule_visibility_items = default_style.column_rule_visibility_items;
            style.row_rule_visibility_items = default_style.row_rule_visibility_items;
            true
        }
        // shape-margin / shape-image-threshold（css-shapes-1）：白名单串复位
        // 臂补齐（二十三轮刀白名单接入时遗漏，initial_value 完整性测试钉面）。
        "shape-margin" => {
            style.shape_margin = default_style.shape_margin.clone();
            true
        }
        "shape-image-threshold" => {
            style.shape_image_threshold = default_style.shape_image_threshold;
            true
        }
        "column-rule-width" => {
            style.column_rule_width = default_style.column_rule_width;
            true
        }
        "column-rule-style" => {
            style.column_rule_style = default_style.column_rule_style;
            true
        }
        "row-rule-width" => {
            style.row_rule_width = default_style.row_rule_width;
            true
        }
        "row-rule-style" => {
            style.row_rule_style = default_style.row_rule_style;
            true
        }
        "overscroll-behavior-x" => {
            style.overscroll_behavior_x = default_style.overscroll_behavior_x;
            true
        }
        "overscroll-behavior-y" => {
            style.overscroll_behavior_y = default_style.overscroll_behavior_y;
            true
        }
        "touch-action" => {
            style.touch_action = default_style.touch_action;
            true
        }
        "pointer-events" => {
            style.pointer_events = default_style.pointer_events;
            true
        }
        "overflow-wrap" => {
            style.overflow_wrap = default_style.overflow_wrap;
            true
        }
        // 刀 k38373：word-wrap 别名复位走 overflow-wrap 同槽；text-align-all
        // 复位 initial start。
        "word-wrap" => {
            style.overflow_wrap = default_style.overflow_wrap;
            true
        }
        "text-align-all" => {
            style.text_align_all = default_style.text_align_all;
            true
        }
        "text-align-last" => {
            style.text_align_last = default_style.text_align_last;
            true
        }
        "text-group-align" => {
            style.text_group_align = default_style.text_group_align;
            true
        }
        "font-variant-numeric" => {
            style.font_variant_numeric = default_style.font_variant_numeric;
            true
        }
        "font-variant-caps" => {
            style.font_variant_caps = default_style.font_variant_caps;
            true
        }
        "font-variant-east-asian" => {
            style.font_variant_east_asian = default_style.font_variant_east_asian;
            true
        }
        "font-variant-position" => {
            style.font_variant_position = default_style.font_variant_position;
            true
        }
        "font-variant-alternates" => {
            style.font_variant_alternates = default_style.font_variant_alternates;
            style.font_variant_alternates_features.clear();
            true
        }
        "font-stretch" => {
            style.font_stretch = default_style.font_stretch;
            true
        }
        // css-fonts-4 §font-width-prop：font-width 为 font-stretch legacy alias，
        // 同字段同初始值。
        "font-width" => {
            style.font_stretch = default_style.font_stretch;
            true
        }
        "user-select" => {
            style.user_select = default_style.user_select;
            true
        }
        "will-change" => {
            style.will_change = default_style.will_change.clone();
            true
        }
        "direction" => {
            style.direction = default_style.direction;
            true
        }
        "color-scheme" => {
            style.color_scheme_dark = default_style.color_scheme_dark;
            true
        }
        "unicode-bidi" => {
            style.unicode_bidi = default_style.unicode_bidi;
            true
        }
        "tab-size" => {
            style.tab_size = default_style.tab_size;
            true
        }
        // Columns
        "columns" => {
            style.column_count = default_style.column_count;
            style.column_width = default_style.column_width;
            style.column_height = default_style.column_height;
            true
        }
        "column-count" => {
            style.column_count = default_style.column_count;
            true
        }
        "column-width" => {
            style.column_width = default_style.column_width;
            true
        }
        "column-fill" => {
            style.column_fill = default_style.column_fill;
            true
        }
        // column-height/column-wrap 均为非继承（css-multicol-2 #ch/#cwr），
        // initial/unset 时回 auto。
        "column-height" => {
            style.column_height = default_style.column_height;
            true
        }
        "column-wrap" => {
            style.column_wrap = default_style.column_wrap;
            true
        }
        "column-span" => {
            style.column_span = default_style.column_span;
            true
        }
        // Object Fit / Filter
        "object-fit" => {
            style.object_fit = default_style.object_fit;
            true
        }
        "object-position" => {
            style.object_position = default_style.object_position.clone();
            true
        }
        "filter" => {
            style.filter = default_style.filter.clone();
            true
        }
        "backdrop-filter" => {
            style.backdrop_filter = default_style.backdrop_filter.clone();
            true
        }
        // Column Rule Color
        "column-rule-color" => {
            style.column_rule_color = default_style.column_rule_color.clone();
            true
        }
        // Row Rule Color（css-gaps-1，与 column 同族非继承回落）
        "row-rule-color" => {
            style.row_rule_color = default_style.row_rule_color.clone();
            true
        }
        // Contain
        "contain" => {
            style.contain = default_style.contain;
            true
        }
        "contain-intrinsic-size"
        | "contain-intrinsic-width"
        | "contain-intrinsic-height"
        | "contain-intrinsic-inline-size"
        | "contain-intrinsic-block-size" => {
            // 重置两个分量到默认（None）；任一 longhand 重置都恢复该维为 None。
            // R2468：logical longhands 同（inline→width、block→height，重置语义一致）。
            // KC-4：auto 旗标随轴同步重置（初始值无 auto 前缀）。
            style.contain_intrinsic_width = default_style.contain_intrinsic_width;
            style.contain_intrinsic_width_auto = default_style.contain_intrinsic_width_auto;
            style.contain_intrinsic_height = default_style.contain_intrinsic_height;
            style.contain_intrinsic_height_auto = default_style.contain_intrinsic_height_auto;
            true
        }
        // UI Appearance
        "appearance" => {
            style.appearance = default_style.appearance;
            true
        }
        "accent-color" => {
            style.accent_color = default_style.accent_color;
            true
        }
        "caret-color" => {
            style.caret_color = default_style.caret_color;
            true
        }
        "caret-shape" => {
            style.caret_shape = default_style.caret_shape;
            true
        }
        // Compositing / Scrolling
        "mix-blend-mode" => {
            style.mix_blend_mode = default_style.mix_blend_mode;
            true
        }
        "scrollbar-width" => {
            style.scrollbar_width = default_style.scrollbar_width;
            true
        }
        "scrollbar-gutter" => {
            style.scrollbar_gutter = default_style.scrollbar_gutter;
            true
        }
        "hyphens" => {
            style.hyphens = default_style.hyphens;
            true
        }
        "line-clamp" => {
            style.line_clamp = default_style.line_clamp;
            // scroll-marker-group 非继承（CSS Overflow 5）；::scroll-marker-group 伪样式
            // 属元素级，同样随重置清空（R4257）。::scroll-marker per-item 伪样式同型（R4261）。
            // ::scroll-button per-direction 伪样式同型（R4262）。
            style.scroll_marker_group = default_style.scroll_marker_group;
            style.scroll_marker_pseudo = default_style.scroll_marker_pseudo;
            style.scroll_buttons = default_style.scroll_buttons;
            true
        }
        "text-box-trim" => {
            style.text_box_trim = default_style.text_box_trim;
            true
        }
        "text-box-edge" => {
            style.text_box_edge = default_style.text_box_edge;
            true
        }
        "background-image" => {
            style.background_image = default_style.background_image;
            true
        }
        "background-position" => {
            style.background_position = default_style.background_position.clone();
            true
        }
        // R5185：单轴 longhand（css-backgrounds-4 §2.4）——存储面为合并 position
        // 字段，initial 复位两轴（孤立复位连带另一轴，registry initial_value 同注）。
        "background-position-x" | "background-position-y" => {
            style.background_position = default_style.background_position.clone();
            true
        }
        "background-repeat" => {
            style.background_repeat = default_style.background_repeat.clone();
            true
        }
        "background-size" => {
            style.background_size = default_style.background_size.clone();
            true
        }
        "background-attachment" => {
            style.background_attachment = default_style.background_attachment;
            true
        }
        "background-clip" => {
            style.background_clip = default_style.background_clip;
            true
        }
        "background-blend-mode" => {
            style.background_blend_mode = default_style.background_blend_mode.clone();
            true
        }
        "background-origin" => {
            style.background_origin = default_style.background_origin;
            true
        }
        "border-image-source" => {
            style.border_image_source = default_style.border_image_source;
            true
        }
        "border-image-slice" => {
            style.border_image_slice = default_style.border_image_slice;
            true
        }
        "border-image-width" => {
            style.border_image_width = default_style.border_image_width;
            true
        }
        "border-image-repeat" => {
            style.border_image_repeat = default_style.border_image_repeat;
            true
        }
        "border-image-outset" => {
            style.border_image_outset = default_style.border_image_outset;
            true
        }
        // mask-border-* 五长手（css-masking-1 §3.4–3.9，Inherited: no）：初值臂
        // 同 border-image-* 口径（default_style 置初值——apply_initial_value 到达
        // 路径 = 未声明非继承填充 / initial / unset / revert 关键字，置初值正确）。
        "mask-border-source" => {
            style.mask_border_source = default_style.mask_border_source;
            true
        }
        "mask-border-slice" => {
            style.mask_border_slice = default_style.mask_border_slice;
            true
        }
        "mask-border-width" => {
            style.mask_border_width = default_style.mask_border_width;
            true
        }
        "mask-border-repeat" => {
            style.mask_border_repeat = default_style.mask_border_repeat;
            true
        }
        "mask-border-outset" => {
            style.mask_border_outset = default_style.mask_border_outset;
            true
        }
        "text-shadow" => {
            style.text_shadow = default_style.text_shadow.clone();
            true
        }
        "box-shadow" => {
            style.box_shadow = default_style.box_shadow.clone();
            true
        }
        "clip-path" => {
            style.clip_path = default_style.clip_path;
            true
        }
        "shape-outside" => {
            style.shape_outside = default_style.shape_outside.clone();
            true
        }
        "border-shape" => {
            style.border_shape = default_style.border_shape;
            true
        }
        "clip" => {
            style.clip = default_style.clip;
            true
        }
        "mask-image" => {
            style.mask_image = default_style.mask_image;
            true
        }
        "mask-mode" => {
            style.mask_mode = default_style.mask_mode;
            true
        }
        // css-masking-1 §5.3–5.6 六长手全部非继承，reset 初值。
        "mask-position" => {
            style.mask_position = default_style.mask_position;
            true
        }
        "mask-size" => {
            style.mask_size = default_style.mask_size;
            true
        }
        "mask-repeat" => {
            style.mask_repeat = default_style.mask_repeat;
            true
        }
        "mask-clip" => {
            style.mask_clip = default_style.mask_clip;
            true
        }
        "mask-origin" => {
            style.mask_origin = default_style.mask_origin;
            true
        }
        "mask-composite" => {
            style.mask_composite = default_style.mask_composite;
            true
        }
        "justify-items" => {
            style.justify_items = default_style.justify_items;
            true
        }
        "justify-self" => {
            style.justify_self = default_style.justify_self;
            true
        }
        "align-content" => {
            style.align_content = default_style.align_content;
            true
        }
        "empty-cells" => {
            style.empty_cells = default_style.empty_cells;
            true
        }
        // SVG 几何/描边族（css-svg-2 §geometry + fill-stroke——RANDOM3a 注册面
        // initial 合同；渲染联动未建模）。stroke-dasharray/dashoffset inherited、
        // 几何位非继承（继承接线随 apply 臂刀分批）。
        "cx" => {
            style.svg_geometry.cx = default_style.svg_geometry.cx;
            true
        }
        "cy" => {
            style.svg_geometry.cy = default_style.svg_geometry.cy;
            true
        }
        "r" => {
            style.svg_geometry.r = default_style.svg_geometry.r;
            true
        }
        "rx" => {
            style.svg_geometry.rx = default_style.svg_geometry.rx;
            true
        }
        "ry" => {
            style.svg_geometry.ry = default_style.svg_geometry.ry;
            true
        }
        "x" => {
            style.svg_geometry.x = default_style.svg_geometry.x;
            true
        }
        "y" => {
            style.svg_geometry.y = default_style.svg_geometry.y;
            true
        }
        "stroke-dasharray" => {
            style.svg_geometry.stroke_dasharray = default_style.svg_geometry.stroke_dasharray;
            true
        }
        "stroke-dashoffset" => {
            style.svg_geometry.stroke_dashoffset = default_style.svg_geometry.stroke_dashoffset;
            true
        }
        "clip-rule" => {
            style.clip_rule = default_style.clip_rule;
            true
        }
        "border-spacing" => {
            style.border_spacing = default_style.border_spacing;
            true
        }
        // 刀 k38351：keyword_extras 通用复位臂（显式 initial/unset 路径）——
        // 移除槽位即回 initial（串化臂缺省回 keyword_extra_initial 关键字；
        // link-parameters 无初值形落裸 ''）。`all` 简写展开经 cascade KP 循环
        // 同达本臂。
        // 刀 k38379：corner shape 单角长手复位（显式 initial/unset 路径）——
        // 四角矩阵该角回 Round（初值；≡superellipse(1)），其余三角声明不动；
        // 与 inherit 臂同分组映射。此前单角长手落 `_ => false` no-op。
        "corner-top-left-shape" | "corner-start-start-shape" => {
            style.corner_shape = style
                .corner_shape
                .with_corner(0, zero_css_parser::values::CornerShapeKind::Round);
            true
        }
        "corner-top-right-shape" | "corner-start-end-shape" => {
            style.corner_shape = style
                .corner_shape
                .with_corner(1, zero_css_parser::values::CornerShapeKind::Round);
            true
        }
        "corner-bottom-right-shape" | "corner-end-end-shape" => {
            style.corner_shape = style
                .corner_shape
                .with_corner(2, zero_css_parser::values::CornerShapeKind::Round);
            true
        }
        "corner-bottom-left-shape" | "corner-end-start-shape" => {
            style.corner_shape = style
                .corner_shape
                .with_corner(3, zero_css_parser::values::CornerShapeKind::Round);
            true
        }
        _ if super::keyword_extras::is_keyword_extra(property) => {
            super::keyword_extras::reset(style, property);
            true
        }
        _ => false,
    }
}

/// R4574：radius 垂直轴槽位同步（`apply_initial_value` 重置/初始语义，角序 [tl, tr, br, bl]）。
/// 槽位值语义为「该角垂直声明值」（R5341）：重置角随源槽位或初始 0；双侧皆 None 零分配。
fn inherit_radius_y_slot(style: &mut ComputedStyle, source: &ComputedStyle, index: usize) {
    let ry = source
        .border_radius_y
        .as_ref()
        .and_then(|slot| slot.get(index).cloned());
    match (ry, style.border_radius_y.as_mut()) {
        (None, None) => {}
        (ry, Some(slot)) => slot[index] = ry.unwrap_or(LengthValue::Px(0.0)),
        (Some(ry), None) => {
            // 建槽默认同 apply.rs：其余角存当前水平声明值副本，不因建槽丢垂直轴。
            let declared = [
                &style.border_top_left_radius,
                &style.border_top_right_radius,
                &style.border_bottom_right_radius,
                &style.border_bottom_left_radius,
            ];
            let slot = style.border_radius_y.get_or_insert_with(|| {
                Box::new([
                    declared[0].clone(),
                    declared[1].clone(),
                    declared[2].clone(),
                    declared[3].clone(),
                ])
            });
            slot[index] = ry;
        }
    }
}
