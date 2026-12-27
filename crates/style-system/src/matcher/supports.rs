//! `@supports` declaration-condition property checks.

use zero_css_parser::values::{self, PageBreakValue};

/// Checks extended visual/layout declarations that already have direct apply parsers.
///
/// https://www.w3.org/TR/css-conditional-3/#at-supports
pub(super) fn extended_visual_or_layout_property_supported(property: &str, value: &str) -> Option<bool> {
    Some(match property {
        // https://drafts.csswg.org/css-ui-4/#appearance-switching
        "appearance" => values::parse_appearance(value).is_some(),
        "accent-color" => values::parse_accent_color(value).is_some(),
        "caret-color" => values::parse_caret_color(value, false).is_some(),
        // https://drafts.csswg.org/compositing-1/#mix-blend-mode
        "mix-blend-mode" => values::parse_mix_blend_mode(value).is_some(),
        "isolation" => values::parse_isolation(value).is_some(),
        // https://drafts.csswg.org/css-overflow-4/
        "scrollbar-width" => values::parse_scrollbar_width(value).is_some(),
        "scrollbar-gutter" => values::parse_scrollbar_gutter(value).is_some(),
        // https://drafts.csswg.org/css-overflow-3/#overflow-clip-margin
        "overflow-clip-margin" => values::parse_overflow_clip_margin(value).is_some(),
        // https://drafts.csswg.org/css-text-4/
        // 刀 k38371：text-wrap 简写族 supports 门（css-text-4 §text-wrap-property/
        // §text-wrap-style——与写面 validate/apply 臂同一解析单点；legacy 单关键
        // 字 parse 恒等覆盖，`auto` 别名与组合形自此受理＝computed 页前置门开闸）。
        "text-wrap" => crate::property::parse_text_wrap_shorthand(value).is_some(),
        "text-wrap-style" => crate::property::parse_text_wrap_style(value).is_some(),
        // https://drafts.csswg.org/css-inline-3/#text-box-trim
        "text-box-trim" => crate::property::TextBoxTrimValue::parse(value).is_some(),
        "text-box-edge" => crate::property::TextBoxEdgeValue::parse(value).is_some(),
        "text-box" => crate::property::parse_text_box_shorthand(value).is_some(),
        "hyphens" => values::parse_hyphens(value).is_some(),
        "overflow-wrap" => values::parse_overflow_wrap(value).is_some(),
        "tab-size" => values::parse_tab_size(value).is_some(),
        // https://drafts.csswg.org/css-overflow-4/#line-clamp
        "line-clamp" | "-webkit-line-clamp" => values::parse_line_clamp(value).is_some(),
        // https://drafts.csswg.org/css-images-4/#the-object-fit
        "object-fit" => values::parse_object_fit(value).is_some(),
        // g47：object-position = 严格 <position>（css-values-5 §4.2），与 apply
        // 同文法（3 值形禁、缘偏移对全有全无、逻辑关键字）
        "object-position" => values::parse_position_strict(value).is_some(),
        // https://drafts.fxtf.org/css-masking-1/#the-mask-image
        "mask-image" => values::parse_mask_image_layers(value).is_some(),
        "mask-mode" => values::parse_mask_mode(value).is_some(),
        // css-masking-1 §5.3–5.6 六长手：position/size/repeat 文法同 background
        // 同构属性（复用其 list parser）；clip/origin/composite 为 masking 侧
        // 枚举（fill/stroke/view-box/no-clip/compositing-operator）。
        // https://drafts.fxtf.org/css-masking-1/#masking
        "mask-position" => values::parse_background_position_list(value).is_some(),
        "mask-size" => values::parse_background_size_list(value).is_some(),
        "mask-repeat" => values::parse_background_repeat_list(value).is_some(),
        "mask-clip" => values::parse_mask_clip_layers(value).is_some(),
        "mask-origin" => values::parse_mask_origin_layers(value).is_some(),
        "mask-composite" => values::parse_mask_composite_layers(value).is_some(),
        // https://drafts.fxtf.org/filter-effects-1/
        "filter" | "backdrop-filter" => values::parse_filter_list(value).is_some(),
        // https://drafts.csswg.org/css-backgrounds-3/#shadow-layers
        "text-shadow" => values::parse_text_shadow_list(value, false).is_some(),
        "box-shadow" => values::parse_box_shadow_list(value, false).is_some(),
        // https://drafts.csswg.org/css-text-decor-3/#text-emphasis-property
        "text-emphasis" => shorthand_supported(property, value),
        // https://www.w3.org/TR/css-flexbox-1/#flex-property
        "flex" => flex_shorthand_supported(value),
        "flex-flow" => shorthand_supported(property, value),
        // https://drafts.csswg.org/css-color-adjust-1/#color-scheme-prop
        "color-scheme" => color_scheme_supported(value),
        // https://drafts.csswg.org/css-transitions-1/
        "transition-property" => transition_property_list_supported(value),
        "transition-duration" => non_negative_time_list_supported(value),
        "transition-timing-function" => timing_function_list_supported(value),
        "transition-delay" => time_list_supported(value),
        "transition" => shorthand_supported(property, value),
        // https://drafts.csswg.org/css-animations-1/
        "animation-name" => animation_name_list_supported(value),
        "animation-duration" => non_negative_time_list_supported(value),
        "animation-timing-function" => timing_function_list_supported(value),
        "animation-delay" => time_list_supported(value),
        "animation-iteration-count" => animation_iteration_count_list_supported(value),
        "animation-direction" => animation_direction_list_supported(value),
        "animation-fill-mode" => animation_fill_mode_list_supported(value),
        "animation-play-state" => animation_play_state_list_supported(value),
        // https://drafts.csswg.org/css-animations-2/#animation-composition
        "animation-composition" => animation_composition_list_supported(value),
        "animation" => shorthand_supported(property, value),
        // https://drafts.csswg.org/css-contain-2/#contain-property
        "contain" => values::parse_contain(value).is_some(),
        // https://drafts.csswg.org/css-sizing-4/#intrinsic-size-override
        "contain-intrinsic-size" => contain_intrinsic_size_supported(value),
        "contain-intrinsic-width"
        | "contain-intrinsic-height"
        | "contain-intrinsic-inline-size"
        | "contain-intrinsic-block-size" => contain_intrinsic_longhand_supported(value),
        // https://drafts.csswg.org/css-grid-2/#track-sizing
        "grid-template-columns" | "grid-template-rows" => {
            crate::property::parse_grid_template_track_list(value).is_some()
        }
        "grid-auto-rows" | "grid-auto-columns" => crate::property::parse_grid_auto_track_list(value).is_some(),
        "grid-template-areas" => crate::property::parse_grid_template_areas_value(value).is_some(),
        "grid-template" => shorthand_supported(property, value),
        // https://drafts.csswg.org/css-align-3/#justify-items-property
        // https://drafts.csswg.org/css-align-3/#justify-self-property
        "justify-items" | "justify-self" => justify_items_supported(value),
        // k365：place-* 简写 supports 严格文法（css-align-3 §place-shorthand 单源
        // place_shorthand_parse——宽松 expand_shorthands 集不认 legacy 对/
        // 'first baseline right legacy' 等组合形，parsing/place-*-shorthand.html
        // CSS.supports 断言面）。css-wide keyword 上下文无关恒真（Cascading 4
        // §7.3，宽松臂既有口径零漂移）。
        "place-items" | "place-content" | "place-self" => {
            if matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "inherit" | "initial" | "unset" | "revert" | "revert-layer"
            ) {
                true
            } else {
                crate::shorthand::place::place_shorthand_parse(property, value).is_some()
            }
        }
        // https://www.w3.org/TR/css-position-3/#propdef-z-index
        // sibling 哨兵 (1,1)：支持性判定与兄弟序无关（CSS Values 5 §tree-counting）。
        "z-index" => {
            // k252 探针面 rem 基 16px 约定；k253 探针面容器基 None = cq 叶
            // fail-closed 拒式零漂移。
            crate::property::parse_z_index_with_sibling(value, Some((1, 1)), None, None, None).is_some()
        }
        // https://drafts.csswg.org/css-sizing-4/#aspect-ratio
        "aspect-ratio" => aspect_ratio_supported(value),
        // https://drafts.csswg.org/css2/#page-break-props
        "page-break-before" | "page-break-after" => values::parse_page_break(value).is_some(),
        "page-break-inside" => matches!(
            values::parse_page_break(value),
            Some(PageBreakValue::Auto | PageBreakValue::Avoid)
        ),
        // https://drafts.csswg.org/css-break-4/
        "box-decoration-break" => values::parse_box_decoration_break(value).is_some(),
        "break-inside" => values::parse_break_inside(value).is_some(),
        "break-before" => values::parse_break_before(value).is_some(),
        "break-after" => values::parse_break_after(value).is_some(),
        // https://drafts.csswg.org/css-images-3/#the-image-rendering
        "image-rendering" => values::parse_image_rendering(value).is_some(),
        // https://drafts.csswg.org/css-multicol-1/
        "columns" => columns_supported(value),
        "column-count" => values::parse_column_count(value).is_some(),
        "column-width" => values::parse_column_width(value).is_some(),
        "column-fill" => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "balance" | "balance-all" | "auto"
        ),
        "column-span" => matches!(value.trim().to_ascii_lowercase().as_str(), "none" | "all"),
        // https://drafts.csswg.org/css-multicol-2/#ch
        "column-height" => {
            matches!(value.trim().to_ascii_lowercase().as_str(), "auto") || values::parse_length(value).is_some()
        }
        // https://drafts.csswg.org/css-multicol-2/#cwr
        "column-wrap" => matches!(value.trim().to_ascii_lowercase().as_str(), "auto" | "wrap" | "nowrap"),
        "column-rule-width" => values::parse_column_rule_width(value).is_some(),
        "column-rule-style" => values::parse_column_rule_style(value).is_some(),
        "column-rule-color" => values::parse_color(value).is_some(),
        "column-rule" => shorthand_supported(property, value),
        // https://drafts.csswg.org/css-box-4/#margin-trim
        "margin-trim" => values::parse_margin_trim(value).is_some(),
        // https://drafts.csswg.org/css-backgrounds-3/#border-style
        "border-top-style" | "border-right-style" | "border-bottom-style" | "border-left-style" => {
            crate::property::parse_border_style(value).is_some()
        }
        // https://drafts.csswg.org/css-logical-1/#border-shorthands
        "border-inline-style" | "border-block-style" => border_axis_style_supported(value),
        "border-inline-start-style"
        | "border-inline-end-style"
        | "border-block-start-style"
        | "border-block-end-style" => crate::property::parse_border_style(value).is_some(),
        "border-inline-color" | "border-block-color" => border_axis_color_supported(value),
        "border-inline-start-color"
        | "border-inline-end-color"
        | "border-block-start-color"
        | "border-block-end-color" => values::parse_color(value).is_some(),
        "border-inline"
        | "border-block"
        | "border-inline-start"
        | "border-inline-end"
        | "border-block-start"
        | "border-block-end" => shorthand_supported(property, value),
        // https://drafts.csswg.org/css-backgrounds-3/#border-images
        "border-image" => crate::shorthand::border_image_shorthand_supported(value),
        "border-image-source" => values::parse_border_image_source(value).is_some(),
        "border-image-slice" => values::parse_border_image_slice(value).is_some(),
        "border-image-width" => values::parse_border_image_width(value).is_some(),
        "border-image-repeat" => values::parse_border_image_repeat(value).is_some(),
        "border-image-outset" => values::parse_border_image_outset(value).is_some(),
        // https://drafts.fxtf.org/css-masking-1/#masking-with-border-image （css-masking-1
        // §3.4–3.9：文法与 border-image 同构，复用解析器；简写走共享内核 supported）
        "mask-border" => crate::shorthand::mask_border_shorthand_supported(value),
        "mask-border-source" => values::parse_border_image_source(value).is_some(),
        "mask-border-slice" => values::parse_border_image_slice(value).is_some(),
        "mask-border-width" => values::parse_border_image_width(value).is_some(),
        "mask-border-repeat" => values::parse_border_image_repeat(value).is_some(),
        "mask-border-outset" => values::parse_border_image_outset(value).is_some(),
        // https://drafts.csswg.org/css-transforms-1/#transform-origin-property
        "transform-origin" | "perspective-origin" => origin_pair_supported(value),
        "perspective" => perspective_supported(value),
        "transform-style" => matches!(value.trim().to_ascii_lowercase().as_str(), "flat" | "preserve-3d"),
        "backface-visibility" => matches!(value.trim().to_ascii_lowercase().as_str(), "visible" | "hidden"),
        // https://drafts.csswg.org/css-math-4/#math-style
        "math-style" => matches!(value.trim().to_ascii_lowercase().as_str(), "normal" | "compact"),
        // https://drafts.csswg.org/cssom-view/#scroll-behavior
        "scroll-behavior" => matches!(value.trim().to_ascii_lowercase().as_str(), "auto" | "smooth"),
        // https://drafts.csswg.org/css-overscroll-1/#overscroll-behavior-properties
        "overscroll-behavior" => shorthand_supported(property, value),
        "overscroll-behavior-x" | "overscroll-behavior-y" => values::parse_overscroll_behavior(value).is_some(),
        // https://w3c.github.io/pointerevents/#the-touch-action-css-property
        "touch-action" => values::parse_touch_action(value).is_some(),
        "pointer-events" => values::parse_pointer_events(value).is_some(),
        "user-select" => values::parse_user_select(value).is_some(),
        // https://drafts.csswg.org/css-will-change-1/#will-change
        "will-change" => values::parse_will_change_list(value).is_some(),
        // https://drafts.fxtf.org/css-masking-1/#the-clip-path
        "clip-path" => values::parse_clip_path(value).is_some(),
        // https://drafts.csswg.org/css-borders-4/#border-shape
        "border-shape" => values::parse_border_shape(value).is_some(),
        // https://www.w3.org/TR/CSS22/visufx.html#clipping
        "clip" => values::parse_clip(value).is_some(),
        // https://drafts.csswg.org/css-ui-4/#outline-props
        "outline" => shorthand_supported(property, value),
        _ => return None,
    })
}

pub(super) fn shorthand_supported(property: &str, value: &str) -> bool {
    if value.trim().is_empty() {
        return false;
    }
    let decl = vec![(property.to_string(), value.to_string(), false, (0, 0, 0))];
    !crate::shorthand::expand_shorthands(&decl).is_empty()
}

pub(super) fn font_size_supported(value: &str) -> bool {
    let value = value.trim();
    // https://drafts.csswg.org/css-fonts-4/#font-size-prop
    if matches!(
        value.to_ascii_lowercase().as_str(),
        "xx-small"
            | "x-small"
            | "small"
            | "medium"
            | "large"
            | "x-large"
            | "xx-large"
            | "xxx-large"
            | "smaller"
            | "larger"
    ) {
        return true;
    }
    if matches!(
        value.to_ascii_lowercase().as_str(),
        "auto" | "thin" | "thick" | "min-content" | "max-content" | "fit-content"
    ) {
        return false;
    }
    values::parse_length(value)
        .or_else(|| {
            values::parse_math_function(value)
                .map(Box::new)
                .map(values::LengthValue::Calc)
        })
        .as_ref()
        .is_some_and(|length| crate::property::padding_length_is_valid(value, length))
}

fn flex_shorthand_supported(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() {
        return false;
    }
    if value.eq_ignore_ascii_case("none") || value.eq_ignore_ascii_case("auto") {
        return true;
    }

    // R3750：math 函数内部空白不是组件边界（`flex: 1 calc(100px + 2em)`）。
    let Some(parts) = crate::shorthand::split_top_level_whitespace(value) else {
        return false;
    };
    match parts.as_slice() {
        [single] => flex_number_supported(single) || crate::property::parse_flex_basis(single).is_some(),
        [grow, second] => {
            flex_number_supported(grow)
                && (flex_number_supported(second) || crate::property::parse_flex_basis(second).is_some())
        }
        [grow, shrink, basis] => {
            flex_number_supported(grow)
                && flex_number_supported(shrink)
                && crate::property::parse_flex_basis(basis).is_some()
        }
        _ => false,
    }
}

fn flex_number_supported(value: &str) -> bool {
    value
        .parse::<f64>()
        .is_ok_and(|number| number.is_finite() && number >= 0.0)
}

fn color_scheme_supported(value: &str) -> bool {
    let parts: Vec<&str> = value.split_whitespace().collect();
    if parts.is_empty() {
        return false;
    }
    if parts.len() == 1 && parts[0].eq_ignore_ascii_case("normal") {
        return true;
    }

    let mut has_scheme = false;
    let mut has_only = false;
    for part in parts {
        let lower = part.to_ascii_lowercase();
        match lower.as_str() {
            "normal" => return false,
            "only" => {
                if has_only {
                    return false;
                }
                has_only = true;
            }
            "inherit" | "initial" | "unset" | "revert" | "revert-layer" => return false,
            "light" | "dark" => has_scheme = true,
            _ => {
                if !css_ident_supported(part) {
                    return false;
                }
                has_scheme = true;
            }
        }
    }
    has_scheme
}

fn columns_supported(value: &str) -> bool {
    // R3749：math 函数内部空白不是组件边界（`columns: 2 calc(6em + 5px)`）。
    let Some(parts) = crate::shorthand::split_top_level_whitespace(value) else {
        return false;
    };
    match parts.as_slice() {
        [single] => values::parse_column_count(single).is_some() || values::parse_column_width(single).is_some(),
        [first, second] => {
            (values::parse_column_count(first).is_some() && values::parse_column_width(second).is_some())
                || (values::parse_column_width(first).is_some() && values::parse_column_count(second).is_some())
        }
        _ => false,
    }
}

fn contain_intrinsic_size_supported(value: &str) -> bool {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return true;
    }
    // R3751：math 函数内部空白不是组件边界。
    let Some(tokens) = crate::shorthand::split_top_level_whitespace(value) else {
        return false;
    };
    let mut lengths = 0;
    for token in tokens {
        if token.eq_ignore_ascii_case("auto") {
            continue;
        }
        if !contain_intrinsic_length_supported(token) {
            return false;
        }
        lengths += 1;
    }
    matches!(lengths, 1 | 2)
}

fn contain_intrinsic_longhand_supported(value: &str) -> bool {
    let value = value.trim();
    let value = if value.len() >= 5
        && value.as_bytes()[..4].eq_ignore_ascii_case(b"auto")
        && value.as_bytes()[4].is_ascii_whitespace()
    {
        value[4..].trim()
    } else {
        value
    };
    value.eq_ignore_ascii_case("none") || contain_intrinsic_length_supported(value)
}

fn contain_intrinsic_length_supported(value: &str) -> bool {
    if matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return false;
    }
    matches!(
        values::parse_length(value),
        Some(values::LengthValue::Px(v))
            | Some(values::LengthValue::Em(v))
            | Some(values::LengthValue::Ex(v))
            | Some(values::LengthValue::Rex(v))
            | Some(values::LengthValue::Cap(v))
            | Some(values::LengthValue::Rcap(v))
            | Some(values::LengthValue::Rem(v))
            | Some(values::LengthValue::Vh(v))
            | Some(values::LengthValue::Vw(v))
            | Some(values::LengthValue::Vmin(v))
            | Some(values::LengthValue::Vmax(v))
            | Some(values::LengthValue::Ch(v))
            | Some(values::LengthValue::Rch(v))
            | Some(values::LengthValue::Ic(v))
            | Some(values::LengthValue::Ric(v))
            if v.is_finite() && v >= 0.0
    ) || values::parse_math_function(value).is_some_and(|calc| {
        // https://drafts.csswg.org/css-sizing-4/#intrinsic-size-override
        // R3751：<length> 的 <length-percentage> math 形式；类型一致性与
        // 非常量负分量拒绝与 direct apply 共用消费端语义。
        values::calc_expr_is_length_percentage(&calc)
            && values::eval_calc(&calc, None).is_none_or(|v| v.is_finite() && v >= 0.0)
    })
}

fn justify_items_supported(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "auto" | "normal" | "start" | "end" | "center" | "stretch" | "baseline" | "left" | "right"
    )
}

fn border_axis_style_supported(value: &str) -> bool {
    axis_pair_supported(value, crate::property::parse_border_style)
}

fn border_axis_color_supported(value: &str) -> bool {
    axis_pair_supported(value, values::parse_color)
}

fn axis_pair_supported<T>(value: &str, parse_component: fn(&str) -> Option<T>) -> bool {
    let mut count = 0;
    for part in value.split_whitespace() {
        count += 1;
        if count > 2 || parse_component(part).is_none() {
            return false;
        }
    }
    count > 0
}

fn split_top_level_whitespace(value: &str) -> Option<Vec<&str>> {
    let mut items = Vec::new();
    let mut start = None;
    let mut depth = 0i32;
    let mut quote = None;
    let mut escaped = false;
    for (index, ch) in value.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if quote.is_some() => escaped = true,
            '\'' | '"' if quote == Some(ch) => quote = None,
            '\'' | '"' if quote.is_none() => {
                quote = Some(ch);
                start.get_or_insert(index);
            }
            '(' if quote.is_none() => {
                depth += 1;
                start.get_or_insert(index);
            }
            ')' if quote.is_none() => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
            }
            c if c.is_whitespace() && quote.is_none() && depth == 0 => {
                if let Some(part_start) = start.take() {
                    let item = value[part_start..index].trim();
                    if !item.is_empty() {
                        items.push(item);
                    }
                }
            }
            _ => {
                start.get_or_insert(index);
            }
        }
    }
    if quote.is_some() || depth != 0 {
        return None;
    }
    if let Some(part_start) = start {
        let item = value[part_start..].trim();
        if !item.is_empty() {
            items.push(item);
        }
    }
    Some(items)
}

fn origin_pair_supported(value: &str) -> bool {
    let Some(parts) = split_top_level_whitespace(value) else {
        return false;
    };
    match parts.as_slice() {
        [single] => origin_component_kind(single).is_some(),
        [first, second] => {
            let first = origin_component_kind(first);
            let second = origin_component_kind(second);
            matches!(
                (first, second),
                (
                    Some(OriginComponentKind::Horizontal),
                    Some(OriginComponentKind::Vertical)
                ) | (
                    Some(OriginComponentKind::Horizontal),
                    Some(OriginComponentKind::LengthPercentage)
                ) | (
                    Some(OriginComponentKind::LengthPercentage),
                    Some(OriginComponentKind::Vertical)
                ) | (
                    Some(OriginComponentKind::Vertical),
                    Some(OriginComponentKind::Horizontal)
                ) | (
                    Some(OriginComponentKind::Vertical),
                    Some(OriginComponentKind::LengthPercentage)
                ) | (Some(OriginComponentKind::Horizontal), Some(OriginComponentKind::Center))
                    | (Some(OriginComponentKind::Center), Some(OriginComponentKind::Vertical))
                    | (Some(OriginComponentKind::Center), Some(OriginComponentKind::Horizontal))
                    | (Some(OriginComponentKind::Vertical), Some(OriginComponentKind::Center))
                    | (
                        Some(OriginComponentKind::LengthPercentage),
                        Some(OriginComponentKind::LengthPercentage)
                    )
                    | (
                        Some(OriginComponentKind::LengthPercentage),
                        Some(OriginComponentKind::Center)
                    )
                    | (
                        Some(OriginComponentKind::Center),
                        Some(OriginComponentKind::LengthPercentage)
                    )
                    | (Some(OriginComponentKind::Center), Some(OriginComponentKind::Center))
            )
        }
        _ => false,
    }
}

fn perspective_supported(value: &str) -> bool {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return true;
    }
    let Some(length) = parse_length_or_math(value) else {
        return false;
    };
    match length {
        values::LengthValue::Px(v)
        | values::LengthValue::Em(v)
        | values::LengthValue::Ex(v)
        | values::LengthValue::Rex(v)
        | values::LengthValue::Cap(v)
        | values::LengthValue::Rcap(v)
        | values::LengthValue::Rem(v)
        | values::LengthValue::Vh(v)
        | values::LengthValue::Vw(v)
        | values::LengthValue::Vmin(v)
        | values::LengthValue::Vmax(v)
        | values::LengthValue::Ch(v)
        | values::LengthValue::Rch(v)
        | values::LengthValue::Ic(v)
        | values::LengthValue::Ric(v) => v.is_finite() && v >= 0.0,
        values::LengthValue::Calc(_) => true,
        _ => false,
    }
}

#[derive(Clone, Copy)]
enum OriginComponentKind {
    Horizontal,
    Vertical,
    Center,
    LengthPercentage,
}

fn origin_component_kind(value: &str) -> Option<OriginComponentKind> {
    match value.trim().to_ascii_lowercase().as_str() {
        "left" | "right" => Some(OriginComponentKind::Horizontal),
        "top" | "bottom" => Some(OriginComponentKind::Vertical),
        "center" => Some(OriginComponentKind::Center),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content" => None,
        _ => match parse_length_or_math(value)? {
            values::LengthValue::Px(v)
            | values::LengthValue::Em(v)
            | values::LengthValue::Ex(v)
            | values::LengthValue::Rex(v)
            | values::LengthValue::Cap(v)
            | values::LengthValue::Rcap(v)
            | values::LengthValue::Rem(v)
            | values::LengthValue::Vh(v)
            | values::LengthValue::Vw(v)
            | values::LengthValue::Vmin(v)
            | values::LengthValue::Vmax(v)
            | values::LengthValue::Ch(v)
            | values::LengthValue::Rch(v)
            | values::LengthValue::Ic(v)
            | values::LengthValue::Ric(v)
            | values::LengthValue::Percentage(v)
                if v.is_finite() =>
            {
                Some(OriginComponentKind::LengthPercentage)
            }
            values::LengthValue::Calc(_) => Some(OriginComponentKind::LengthPercentage),
            _ => None,
        },
    }
}

fn parse_length_or_math(value: &str) -> Option<values::LengthValue> {
    values::parse_length(value).or_else(|| {
        values::parse_math_function(value)
            .map(Box::new)
            .map(values::LengthValue::Calc)
    })
}

fn aspect_ratio_supported(value: &str) -> bool {
    let value = value.trim();
    if value.eq_ignore_ascii_case("auto") {
        return true;
    }
    let ratio = if value.len() >= 5
        && value.as_bytes()[..4].eq_ignore_ascii_case(b"auto")
        && value.as_bytes()[4].is_ascii_whitespace()
    {
        value[4..].trim()
    } else {
        value
    };
    parse_aspect_ratio_value(ratio).is_some()
}

fn parse_aspect_ratio_value(value: &str) -> Option<f32> {
    if let Some(slash_pos) = value.find('/') {
        let width: f32 = value[..slash_pos].trim().parse().ok()?;
        let height: f32 = value[slash_pos + 1..].trim().parse().ok()?;
        if !width.is_finite() || !height.is_finite() || width < 0.0 || height <= 0.0 {
            return None;
        }
        Some(width / height)
    } else {
        value.parse().ok()
    }
    .filter(|ratio: &f32| ratio.is_finite() && *ratio >= 0.0)
}

fn comma_list_supported(value: &str, mut is_valid: impl FnMut(&str) -> bool) -> bool {
    let Some(items) = split_top_level_commas(value) else {
        return false;
    };
    !items.is_empty() && items.into_iter().all(|item| is_valid(item.trim()))
}

fn split_top_level_commas(value: &str) -> Option<Vec<&str>> {
    // CSS comma-separated value lists split on top-level commas; quoted strings
    // and nested function arguments keep their internal commas.
    let mut start = 0;
    let mut depth = 0i32;
    let mut quote = None;
    let mut escaped = false;
    let mut items = Vec::new();
    for (index, ch) in value.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if quote.is_some() => escaped = true,
            '\'' | '"' if quote == Some(ch) => quote = None,
            '\'' | '"' if quote.is_none() => quote = Some(ch),
            '(' if quote.is_none() => depth += 1,
            ')' if quote.is_none() => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
            }
            ',' if quote.is_none() && depth == 0 => {
                let item = value[start..index].trim();
                if item.is_empty() {
                    return None;
                }
                items.push(item);
                start = index + ch.len_utf8();
            }
            _ => {}
        }
    }
    if quote.is_some() || depth != 0 {
        return None;
    }
    let item = value[start..].trim();
    if item.is_empty() {
        return None;
    }
    items.push(item);
    Some(items)
}

// 刀k304（css-syntax-3 §5.3.9 consume-function EOF 容错文法）：@supports 规则
// 通道与 CSS.supports 两参通道（apply_property_value_with_quirks，apply_advanced
// 同款预处理）契约同步——EOF 形预补全后进逗号切分与解析。未补全时
// comma_list_supported 末尾 depth!=0 守卫与 item 解析双站拒（b0 保护性现状，
// k303 撤收存证）。
// https://www.w3.org/TR/css-syntax-3/#consume-function
fn non_negative_time_list_supported(value: &str) -> bool {
    let value = values::balance_eof_parens(value);
    comma_list_supported(&value, |item| {
        values::parse_animation_duration(item)
            .is_some_and(|time| matches!(time, values::AnimationDurationValue::Time(_, _)))
    })
}

fn time_list_supported(value: &str) -> bool {
    let value = values::balance_eof_parens(value);
    comma_list_supported(&value, |item| values::parse_time(item).is_some())
}

fn timing_function_list_supported(value: &str) -> bool {
    comma_list_supported(value, |item| values::parse_timing_function(item).is_some())
}

fn animation_iteration_count_list_supported(value: &str) -> bool {
    comma_list_supported(value, |item| values::parse_animation_iteration_count(item).is_some())
}

fn animation_direction_list_supported(value: &str) -> bool {
    comma_list_supported(value, |item| values::parse_animation_direction(item).is_some())
}

fn animation_fill_mode_list_supported(value: &str) -> bool {
    comma_list_supported(value, |item| values::parse_animation_fill_mode(item).is_some())
}

fn animation_play_state_list_supported(value: &str) -> bool {
    comma_list_supported(value, |item| values::parse_animation_play_state(item).is_some())
}

fn animation_composition_list_supported(value: &str) -> bool {
    comma_list_supported(value, |item| values::parse_animation_composition(item).is_some())
}

fn animation_name_list_supported(value: &str) -> bool {
    comma_list_supported(value, |item| values::parse_animation_name(item).is_some())
}

fn transition_property_list_supported(value: &str) -> bool {
    let Some(items) = split_top_level_commas(value) else {
        return false;
    };
    if items.is_empty()
        || !items
            .iter()
            .all(|item| transition_property_ident_supported(item.trim()))
    {
        return false;
    }
    // https://drafts.csswg.org/css-transitions-1/#transition-property-property
    // Grammar is `none | <single-transition-property>#`; `none` is only valid alone.
    items.len() == 1 || !items.iter().any(|item| item.trim().eq_ignore_ascii_case("none"))
}

fn transition_property_ident_supported(value: &str) -> bool {
    let value = value.trim();
    value.eq_ignore_ascii_case("all") || value.eq_ignore_ascii_case("none") || css_ident_supported(value)
}

fn css_ident_supported(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if first == '-' {
        let Some(second) = chars.next() else {
            return false;
        };
        if second != '-' && !css_name_start_supported(second) {
            return false;
        }
    } else if !css_name_start_supported(first) {
        return false;
    }
    chars.all(css_name_char_supported)
}

fn css_name_start_supported(c: char) -> bool {
    c == '_' || c.is_ascii_alphabetic() || !c.is_ascii()
}

fn css_name_char_supported(c: char) -> bool {
    css_name_start_supported(c) || c.is_ascii_digit() || c == '-'
}
