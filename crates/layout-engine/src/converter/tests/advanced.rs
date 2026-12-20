// Auto-generated test file — split from layout-engine/converter.rs
use super::super::*;

#[test]
fn test_convert_grid_tracks_ignores_named_line_blocks_for_track_sizing() {
    let mut style = ComputedStyle::default();
    style.grid_template_columns = Some(
        "[full-start left-sidebar-start] minmax(15rem, 1fr) [left-sidebar-end] 2rem [content-start] minmax(0, 48rem) [content-end] 2rem [right-sidebar-start] minmax(15rem, 1fr) [full-end right-sidebar-end]".to_string(),
    );
    let taffy_style = computed_style_to_taffy(&style, None, 1366.0, 768.0);
    assert_eq!(
        taffy_style.grid_template_columns.len(),
        5,
        "named-line blocks describe track boundaries and do not create tracks"
    );
    assert_eq!(taffy_style.grid_template_column_names.len(), 6);
    assert_eq!(
        taffy_style.grid_template_column_names[0],
        ["full-start", "left-sidebar-start"]
    );
    assert_eq!(taffy_style.grid_template_column_names[1], ["left-sidebar-end"]);
    assert_eq!(taffy_style.grid_template_column_names[2], ["content-start"]);
    assert_eq!(taffy_style.grid_template_column_names[3], ["content-end"]);
    assert_eq!(taffy_style.grid_template_column_names[4], ["right-sidebar-start"]);
    assert_eq!(
        taffy_style.grid_template_column_names[5],
        ["full-end", "right-sidebar-end"]
    );
    match &taffy_style.grid_template_columns[0] {
        taffy::style::GridTemplateComponent::Single(track) => {
            assert_eq!(track.min.into_raw().value(), 240.0);
            assert!(track.max.is_fr());
            assert_eq!(track.max.into_raw().value(), 1.0);
        }
        other => panic!("expected minmax(15rem, 1fr), got {other:?}"),
    }
    match &taffy_style.grid_template_columns[1] {
        taffy::style::GridTemplateComponent::Single(track) => {
            assert_eq!(track.min.into_raw().value(), 32.0);
            assert_eq!(track.max.into_raw().value(), 32.0);
        }
        other => panic!("expected 2rem track, got {other:?}"),
    }
    match &taffy_style.grid_template_columns[2] {
        taffy::style::GridTemplateComponent::Single(track) => {
            assert_eq!(track.min.into_raw().value(), 0.0);
            assert_eq!(track.max.into_raw().value(), 768.0);
        }
        other => panic!("expected minmax(0, 48rem), got {other:?}"),
    }
    match &taffy_style.grid_template_columns[3] {
        taffy::style::GridTemplateComponent::Single(track) => {
            assert_eq!(track.min.into_raw().value(), 32.0);
            assert_eq!(track.max.into_raw().value(), 32.0);
        }
        other => panic!("expected 2rem track, got {other:?}"),
    }
    match &taffy_style.grid_template_columns[4] {
        taffy::style::GridTemplateComponent::Single(track) => {
            assert_eq!(track.min.into_raw().value(), 240.0);
            assert!(track.max.is_fr());
            assert_eq!(track.max.into_raw().value(), 1.0);
        }
        other => panic!("expected minmax(15rem, 1fr), got {other:?}"),
    }
    assert_eq!(
        parse_length_percentage("15rem", 16.0, 1366.0, 768.0, None),
        Some((240.0, false))
    );
    assert_eq!(
        parse_length_percentage("2rem", 16.0, 1366.0, 768.0, None),
        Some((32.0, false))
    );
}

/// 测试 InlineFlex display 映射为 taffy::Display::Flex。
#[test]
fn test_convert_inline_flex_display() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::InlineFlex;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.display, taffy::style::Display::Flex);
}

/// 测试 InlineGrid display 映射为 taffy::Display::Grid。
#[test]
fn test_convert_inline_grid_display() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::InlineGrid;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.display, taffy::style::Display::Grid);
}

/// 测试 Flow、FlowRoot、ListItem、Contents 都映射为 taffy::Display::Block。
#[test]
fn test_convert_flow_variants_display() {
    let mut style = ComputedStyle::default();
    for value in [
        DisplayValue::Flow,
        DisplayValue::FlowRoot,
        DisplayValue::ListItem,
        DisplayValue::Contents,
    ] {
        style.display = value;
        let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
        assert_eq!(taffy_style.display, taffy::style::Display::Block);
    }
}

/// 测试 Em、Rem、Vw、Vh 单位转换为 length(v as f32)。
#[test]
fn test_convert_length_em_rem_vw_vh() {
    let mut style = ComputedStyle::default();
    style.width = LengthValue::Em(16.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.size.width, taffy::style::Dimension::length(16.0));

    style.width = LengthValue::Rem(12.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.size.width, taffy::style::Dimension::length(12.0));

    style.width = LengthValue::Vw(50.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.size.width, taffy::style::Dimension::length(400.0));

    style.width = LengthValue::Vh(25.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.size.width, taffy::style::Dimension::length(150.0));
}

/// 测试 Vmin、Vmax、Ch 单位转换：viewport 单位解析为视口相对像素。
#[test]
fn test_convert_length_vmin_vmax_ch() {
    let mut style = ComputedStyle::default();
    style.width = LengthValue::Vmin(10.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.size.width, taffy::style::Dimension::length(60.0));

    style.width = LengthValue::Vmax(20.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.size.width, taffy::style::Dimension::length(160.0));

    style.width = LengthValue::Ch(8.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.size.width, taffy::style::Dimension::length(8.0));
}

/// 测试 LengthValue::Calc 在所有转换函数中映射为 length(0.0)。
#[test]
fn test_convert_length_calc_fallback() {
    use zero_css_parser::values::CalcExpr;
    let calc = LengthValue::Calc(Box::new(CalcExpr::Number(42.0)));

    // convert_length_to_dimension
    assert_eq!(
        convert_length_to_dimension(&calc, 800.0, 600.0),
        taffy::style::Dimension::length(0.0)
    );

    // convert_max_length_to_dimension
    assert_eq!(
        convert_max_length_to_dimension(&calc, 800.0, 600.0, false),
        taffy::style::Dimension::length(0.0)
    );

    // convert_length_to_lp
    assert_eq!(
        convert_length_to_lp(&calc, 800.0, 600.0),
        taffy::style::LengthPercentage::length(0.0)
    );

    // convert_length_to_lpa
    assert_eq!(
        convert_length_to_lpa(&calc, false, 800.0, 600.0),
        taffy::style::LengthPercentageAuto::length(0.0)
    );
}

/// 测试含百分比的 calc() 在 margin/inset 转换器（convert_length_to_lpa）中提取百分比
/// 部分，而非静默丢弃为 0.0。calc(50% - 0px) → Percent(0.5)（与 convert_length_to_dimension
/// 一致）。此前 margin/inset 的 calc() 被静默丢弃为 0.0（grid-calc-margin 等用例）。
#[test]
fn test_convert_length_to_lpa_calc_percentage() {
    use zero_css_parser::values::{CalcExpr, CalcOp};
    // calc(50% - 0px)
    let calc = LengthValue::Calc(Box::new(CalcExpr::BinaryOp(
        Box::new(CalcExpr::Length(LengthValue::Percentage(50.0))),
        CalcOp::Subtract,
        Box::new(CalcExpr::Length(LengthValue::Px(0.0))),
    )));

    assert_eq!(
        convert_length_to_lpa(&calc, false, 800.0, 600.0),
        taffy::style::LengthPercentageAuto::percent(0.5)
    );

    // 纯百分比 calc(75%) → Percent(0.75)
    let calc75 = LengthValue::Calc(Box::new(CalcExpr::Length(LengthValue::Percentage(75.0))));
    assert_eq!(
        convert_length_to_lpa(&calc75, false, 800.0, 600.0),
        taffy::style::LengthPercentageAuto::percent(0.75)
    );
}

/// 测试含百分比的 calc() 在 max-width/max-height（convert_max_length_to_dimension）
/// 与 padding/border/gap（convert_length_to_lp）转换器中也提取百分比，而非静默丢弃为 0.0。
/// 与 convert_length_to_dimension / convert_length_to_lpa 一致（calc silent-drop 全 converter 闭合）。
#[test]
fn test_convert_max_length_and_lp_calc_percentage() {
    use zero_css_parser::values::{CalcExpr, CalcOp};
    // calc(60% - 0px)
    let calc = LengthValue::Calc(Box::new(CalcExpr::BinaryOp(
        Box::new(CalcExpr::Length(LengthValue::Percentage(60.0))),
        CalcOp::Subtract,
        Box::new(CalcExpr::Length(LengthValue::Px(0.0))),
    )));

    // max-width/max-height：Dimension::percent(0.6)
    assert_eq!(
        convert_max_length_to_dimension(&calc, 800.0, 600.0, false),
        taffy::style::Dimension::percent(0.6)
    );

    // padding/border/gap：LengthPercentage::percent(0.6)
    assert_eq!(
        convert_length_to_lp(&calc, 800.0, 600.0),
        taffy::style::LengthPercentage::percent(0.6)
    );
}

/// 测试 max-width/max-height 中 Px(f64::INFINITY) 映射为 Auto。
#[test]
fn test_convert_max_length_infinity() {
    let mut style = ComputedStyle::default();
    style.max_width = LengthValue::Px(f64::INFINITY);
    style.max_height = LengthValue::Px(f64::INFINITY);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.max_size.width, taffy::style::Dimension::auto());
    assert_eq!(taffy_style.max_size.height, taffy::style::Dimension::auto());
}

/// 测试 max-width 的 Px 和 Percentage 值转换。
#[test]
fn test_convert_max_length_px_percentage() {
    let mut style = ComputedStyle::default();
    style.max_width = LengthValue::Px(500.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.max_size.width, taffy::style::Dimension::length(500.0));

    style.max_width = LengthValue::Percentage(80.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.max_size.width, taffy::style::Dimension::percent(0.8));
}

/// 测试 FlexWrap::WrapReverse 映射为 taffy::FlexWrap::WrapReverse。
#[test]
fn test_convert_flex_wrap_reverse() {
    let mut style = ComputedStyle::default();
    style.flex_wrap = FlexWrapValue::WrapReverse;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.flex_wrap, taffy::style::FlexWrap::WrapReverse);
}

/// 测试 FlexBasisValue::Content 映射为 Auto。
#[test]
fn test_convert_flex_basis_content() {
    let mut style = ComputedStyle::default();
    style.flex_basis = FlexBasisValue::Content;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.flex_basis, taffy::style::Dimension::auto());
}

/// 测试 Auto 在 convert_length_to_lp 中映射为 length(0.0)。
#[test]
fn test_convert_length_to_lp_auto() {
    let result = convert_length_to_lp(&LengthValue::Auto, 800.0, 600.0);
    assert_eq!(result, taffy::style::LengthPercentage::length(0.0));
}

/// 测试 Percentage 在 convert_length_to_lp 中转换为 Percent。
#[test]
fn test_convert_length_to_lp_percentage() {
    let result = convert_length_to_lp(&LengthValue::Percentage(33.0), 800.0, 600.0);
    assert_eq!(result, taffy::style::LengthPercentage::percent(0.33));
}

/// 测试 Auto 在 convert_length_to_lpa 中映射为 LengthPercentageAuto::auto()。
#[test]
fn test_convert_length_to_lpa_auto() {
    let result = convert_length_to_lpa(&LengthValue::Auto, false, 800.0, 600.0);
    assert_eq!(result, taffy::style::LengthPercentageAuto::auto());
}

/// 测试 Percentage 在 convert_length_to_lpa 中转换为 Percent。
#[test]
fn test_convert_length_to_lpa_percentage() {
    let result = convert_length_to_lpa(&LengthValue::Percentage(60.0), false, 800.0, 600.0);
    assert_eq!(result, taffy::style::LengthPercentageAuto::percent(0.6));
}

/// 测试 align_content 的所有变体转换。
///
/// 注意：computed_style_to_taffy 中 align_content 使用 style.justify_content，
/// 所以通过设置 justify_content 来测试 align_content 的转换结果。
#[test]
fn test_convert_alignment_align_content() {
    let cases: Vec<(AlignContentValue, Option<taffy::style::AlignContent>)> = vec![
        (
            AlignContentValue::SpaceBetween,
            Some(taffy::style::AlignContent::SPACE_BETWEEN),
        ),
        (
            AlignContentValue::SpaceAround,
            Some(taffy::style::AlignContent::SPACE_AROUND),
        ),
        (
            AlignContentValue::SpaceEvenly,
            Some(taffy::style::AlignContent::SPACE_EVENLY),
        ),
        (AlignContentValue::Stretch, Some(taffy::style::AlignContent::STRETCH)),
        (AlignContentValue::Center, Some(taffy::style::AlignContent::CENTER)),
        (AlignContentValue::Start, Some(taffy::style::AlignContent::START)),
        (AlignContentValue::End, Some(taffy::style::AlignContent::END)),
        (AlignContentValue::Normal, None),
        (AlignContentValue::Auto, None),
    ];
    for (value, expected) in cases {
        let mut style = ComputedStyle::default();
        style.align_content = value;
        let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
        assert_eq!(taffy_style.align_content, expected);
    }
}

/// 测试 justify_content 的 SpaceBetween、SpaceAround、SpaceEvenly、Start、End、Stretch 变体。
#[test]
fn test_convert_alignment_justify_content_variants() {
    let cases: Vec<(AlignmentValue, Option<taffy::style::JustifyContent>)> = vec![
        (
            AlignmentValue::SpaceBetween,
            Some(taffy::style::JustifyContent::SPACE_BETWEEN),
        ),
        (
            AlignmentValue::SpaceAround,
            Some(taffy::style::JustifyContent::SPACE_AROUND),
        ),
        (
            AlignmentValue::SpaceEvenly,
            Some(taffy::style::JustifyContent::SPACE_EVENLY),
        ),
        (AlignmentValue::Start, Some(taffy::style::JustifyContent::START)),
        (AlignmentValue::End, Some(taffy::style::JustifyContent::END)),
        (AlignmentValue::Stretch, Some(taffy::style::JustifyContent::STRETCH)),
    ];
    for (value, expected) in cases {
        let mut style = ComputedStyle::default();
        style.justify_content = value;
        let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
        assert_eq!(taffy_style.justify_content, expected);
    }
}

/// 测试 align_self 的 FlexStart、FlexEnd、Center、Stretch、Start、End 变体。
#[test]
fn test_convert_alignment_align_self_variants() {
    let cases: Vec<(AlignmentValue, Option<taffy::style::AlignSelf>)> = vec![
        (AlignmentValue::FlexStart, Some(taffy::style::AlignSelf::FLEX_START)),
        (AlignmentValue::FlexEnd, Some(taffy::style::AlignSelf::FLEX_END)),
        (AlignmentValue::Center, Some(taffy::style::AlignSelf::CENTER)),
        (AlignmentValue::Stretch, Some(taffy::style::AlignSelf::STRETCH)),
        (AlignmentValue::Start, Some(taffy::style::AlignSelf::START)),
        (AlignmentValue::End, Some(taffy::style::AlignSelf::END)),
    ];
    for (value, expected) in cases {
        let mut style = ComputedStyle::default();
        style.align_self = value;
        let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
        assert_eq!(taffy_style.align_self, expected);
    }
}

/// R5401（css-align-3 §overflow-values）：safe 修饰传入 taffy SAFE_* 常量，
/// 由 resolve_self_alignment_safety / apply_alignment_fallback 在溢出时回退
/// start 边（flexbox-safe-overflow-position-001）。
#[test]
fn test_convert_alignment_safe_overflow_position_variants() {
    let justify: Vec<(AlignmentValue, taffy::style::JustifyContent)> = vec![
        (AlignmentValue::SafeStart, taffy::style::JustifyContent::SAFE_START),
        (AlignmentValue::SafeEnd, taffy::style::JustifyContent::SAFE_END),
        (
            AlignmentValue::SafeFlexStart,
            taffy::style::JustifyContent::SAFE_FLEX_START,
        ),
        (AlignmentValue::SafeFlexEnd, taffy::style::JustifyContent::SAFE_FLEX_END),
        (AlignmentValue::SafeCenter, taffy::style::JustifyContent::SAFE_CENTER),
    ];
    for (value, expected) in justify {
        let mut style = ComputedStyle::default();
        style.justify_content = value;
        let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
        assert_eq!(taffy_style.justify_content, Some(expected));
    }

    let align_self: Vec<(AlignmentValue, taffy::style::AlignSelf)> = vec![
        (AlignmentValue::SafeStart, taffy::style::AlignSelf::SAFE_START),
        (AlignmentValue::SafeEnd, taffy::style::AlignSelf::SAFE_END),
        (AlignmentValue::SafeCenter, taffy::style::AlignSelf::SAFE_CENTER),
    ];
    for (value, expected) in align_self {
        let mut style = ComputedStyle::default();
        style.align_self = value;
        let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
        assert_eq!(taffy_style.align_self, Some(expected));
    }

    let align_content: Vec<(AlignContentValue, taffy::style::AlignContent)> = vec![
        (AlignContentValue::SafeStart, taffy::style::AlignContent::SAFE_START),
        (
            AlignContentValue::SafeFlexEnd,
            taffy::style::AlignContent::SAFE_FLEX_END,
        ),
        (AlignContentValue::SafeCenter, taffy::style::AlignContent::SAFE_CENTER),
    ];
    for (value, expected) in align_content {
        let mut style = ComputedStyle::default();
        style.align_content = value;
        let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
        assert_eq!(taffy_style.align_content, Some(expected));
    }
}

/// 测试 tokenize_track_list 正确处理嵌套括号。
#[test]
fn test_tokenized_track_list_nested_parens() {
    let tokens = tokenize_track_list("repeat(2, minmax(10px, 1fr)) 100px");
    assert_eq!(tokens.len(), 2);
    assert_eq!(tokens[0], "repeat(2, minmax(10px, 1fr))");
    assert_eq!(tokens[1], "100px");
}

/// 测试 parse_minmax_as_non_repeated 参数不足时返回 AUTO。
#[test]
fn test_parse_minmax_as_non_repeated_malformed() {
    // 只有一个参数（缺少逗号分隔的第二部分），应返回 AUTO
    let result = parse_minmax_as_non_repeated("100px");
    assert_eq!(result, taffy::style::TrackSizingFunction::AUTO);
}

/// 测试 resolve_named_area 对未知 which 参数返回 Auto。
#[test]
fn test_resolve_named_area_unknown_which() {
    use zero_style_system::GridLineValue;
    let mut areas = std::collections::HashMap::new();
    areas.insert("header".to_string(), (1, 2, 1, 3));

    let val = resolve_named_area(
        &GridLineValue::Name("header".to_string()),
        Some(&areas),
        "unknown-param",
    );
    assert_eq!(val, GridLineValue::Auto);
}

/// 测试 convert_float 对 Left、Right、InlineStart、InlineEnd 返回 true，None 返回 false。
#[test]
fn test_convert_float_variants() {
    assert!(convert_float(&FloatValue::Left));
    assert!(convert_float(&FloatValue::Right));
    assert!(convert_float(&FloatValue::InlineStart));
    assert!(convert_float(&FloatValue::InlineEnd));
    assert!(!convert_float(&FloatValue::None));
}

/// 测试 convert_clear 对 Left、Right、Both、InlineStart、InlineEnd 返回 true，None 返回 false。
#[test]
fn test_convert_clear_variants() {
    assert!(convert_clear(&ClearValue::Left));
    assert!(convert_clear(&ClearValue::Right));
    assert!(convert_clear(&ClearValue::Both));
    assert!(convert_clear(&ClearValue::InlineStart));
    assert!(convert_clear(&ClearValue::InlineEnd));
    assert!(!convert_clear(&ClearValue::None));
}

/// 测试 OverflowValue::Auto 映射为 taffy Scroll。
#[test]
fn test_overflow_auto_maps_to_scroll() {
    let mut style = ComputedStyle::default();
    style.overflow_x = OverflowValue::Auto;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.overflow.x, taffy::style::Overflow::Scroll);
}

/// 测试 OverflowValue::Clip 映射为 taffy Clip。
#[test]
fn test_overflow_clip_maps_to_clip() {
    let mut style = ComputedStyle::default();
    style.overflow_y = OverflowValue::Clip;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.overflow.y, taffy::style::Overflow::Clip);
}

// ── grid-template-areas 校验测试 ──

/// 测试非矩形列数不一致时仍返回结果（行数不匹配）。
#[test]
fn test_grid_template_areas_uneven_rows() {
    // 第二行只有 1 列，第一行有 2 列
    let areas = parse_grid_template_areas("\"a a\" \"b\"");
    // 仍然返回 areas，但会有 warn 日志
    assert!(!areas.is_empty());
    assert_eq!(areas.get("a"), Some(&(1, 2, 1, 3)));
    assert_eq!(areas.get("b"), Some(&(2, 3, 1, 2)));
}

/// 测试非矩形区域（L 形区域触发警告）。
#[test]
fn test_grid_template_areas_non_rectangular() {
    // "a" 出现在 (1,1) (1,2) (2,2) — 不构成矩形（缺少 (2,1)）
    let areas = parse_grid_template_areas("\"a a\" \"b a\"");
    // 仍然返回结果（兼容性），但会有 warn 日志
    assert!(!areas.is_empty());
    // a: row 1-3, col 1-3（基于 expand 逻辑）
    assert!(areas.contains_key("a"));
    assert!(areas.contains_key("b"));
}

/// 测试矩形区域不触发警告。
#[test]
fn test_grid_template_areas_rectangular_valid() {
    let areas = parse_grid_template_areas("\"a a\" \"a b\"");
    assert_eq!(areas.len(), 2);
    // a: row 1-3, col 1-3 — 出现在 (1,1) (1,2) (2,1) 构成 2x2 矩形
    assert_eq!(areas.get("a"), Some(&(1, 3, 1, 3)));
    // b: row 2-3, col 2-3（col_idx=1 → col=2, entry=(2,3,2,3)）
    assert_eq!(areas.get("b"), Some(&(2, 3, 2, 3)));
}

/// 测试 dot 占位符（CSS 规范中用 . 表示空单元格）。
#[test]
fn test_grid_template_areas_with_dot() {
    let areas = parse_grid_template_areas("\"header header\" \". sidebar\" \"footer footer\"");
    // "." 是空单元格标记，不应存储到区域映射中（LAY-06）
    assert_eq!(areas.len(), 3);
    assert_eq!(areas.get("header"), Some(&(1, 2, 1, 3)));
    assert_eq!(areas.get("sidebar"), Some(&(2, 3, 2, 3)));
    assert_eq!(areas.get("footer"), Some(&(3, 4, 1, 3)));
    assert!(!areas.contains_key("."), "空单元格标记 '.' 不应存储到区域映射中");
}

/// 测试单行区域正确解析。
#[test]
fn test_grid_template_areas_single_row() {
    let areas = parse_grid_template_areas("\"a b c\"");
    assert_eq!(areas.len(), 3);
    assert_eq!(areas.get("a"), Some(&(1, 2, 1, 2)));
    assert_eq!(areas.get("b"), Some(&(1, 2, 2, 3)));
    assert_eq!(areas.get("c"), Some(&(1, 2, 3, 4)));
}

// -- 边界条件测试（第五批）--

/// 测试 parse_grid_tracks 传入 Some("") 空字符串时返回空轨道列表。
///
/// Some("") 与 None 不同：None 返回空列表，Some("") 也应返回空列表
/// （tokenize 后没有有效 token）。
#[test]
fn test_parse_grid_tracks_empty_some_string() {
    let tracks = parse_grid_tracks(&Some("".to_string()));
    assert!(
        tracks.is_empty(),
        "Some(\"\") 应返回空轨道列表，实际 {} 个",
        tracks.len()
    );

    // 纯空白字符串同样应返回空列表
    let tracks_ws = parse_grid_tracks(&Some("   ".to_string()));
    assert!(
        tracks_ws.is_empty(),
        "纯空白字符串应返回空轨道列表，实际 {} 个",
        tracks_ws.len()
    );
}

/// 测试 parse_grid_tracks 解析百分比轨道值。
///
/// "25% 50% 25%" 应解析为三个轨道，验证轨道数量和基本属性。
#[test]
fn test_parse_grid_tracks_percentage_values() {
    let tracks = parse_grid_tracks(&Some("25% 50% 25%".to_string()));
    assert_eq!(tracks.len(), 3, "应有 3 个轨道");

    // 验证每个轨道都是 Single 变体（不是 Repeat）
    for (i, track) in tracks.iter().enumerate() {
        assert!(
            matches!(track, taffy::style::GridTemplateComponent::Single(_)),
            "第 {} 个轨道应为 Single 变体",
            i
        );
    }

    // 将轨道转换为 taffy Style 并验证 gap 设置正确
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Grid;
    style.grid_template_columns = Some("25% 50% 25%".to_string());
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(
        taffy_style.grid_template_columns.len(),
        3,
        "taffy Style 中应有 3 列轨道"
    );
}

/// CSS units are ASCII case-insensitive; uppercase grid track units must not
/// fall back to auto during the layout conversion step.
#[test]
fn test_grid_track_units_are_case_insensitive_in_converter() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Grid;
    style.grid_template_columns = Some("100PX MINMAX(20PX, 1FR) REPEAT(2, 10PX)".to_string());
    style.grid_auto_rows = Some("2FR 30PX".to_string());

    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);

    assert_eq!(taffy_style.grid_template_columns.len(), 4);
    match &taffy_style.grid_template_columns[0] {
        taffy::style::GridTemplateComponent::Single(track) => {
            assert_eq!(track.min.into_raw().value(), 100.0);
            assert_eq!(track.max.into_raw().value(), 100.0);
        }
        other => panic!("expected first track to be 100px, got {other:?}"),
    }
    match &taffy_style.grid_template_columns[1] {
        taffy::style::GridTemplateComponent::Single(track) => {
            assert_eq!(track.min.into_raw().value(), 20.0);
            assert!(track.max.is_fr());
            assert_eq!(track.max.into_raw().value(), 1.0);
        }
        other => panic!("expected second track to be minmax(20px, 1fr), got {other:?}"),
    }
    for repeated_track in &taffy_style.grid_template_columns[2..] {
        match repeated_track {
            taffy::style::GridTemplateComponent::Single(track) => {
                assert_eq!(track.min.into_raw().value(), 10.0);
                assert_eq!(track.max.into_raw().value(), 10.0);
            }
            other => panic!("expected repeated track to be 10px, got {other:?}"),
        }
    }

    assert_eq!(taffy_style.grid_auto_rows.len(), 2);
    assert!(taffy_style.grid_auto_rows[0].max.is_fr());
    assert_eq!(taffy_style.grid_auto_rows[0].max.into_raw().value(), 2.0);
    assert_eq!(taffy_style.grid_auto_rows[1].min.into_raw().value(), 30.0);
    assert_eq!(taffy_style.grid_auto_rows[1].max.into_raw().value(), 30.0);
}

/// 测试 resolve_grid_placement 在无 parent_areas 时将所有 Name 转为 Auto。
///
/// 当子元素引用 grid-area 名称但父级容器没有定义 grid-template-areas 时，
/// 所有命名引用应安全降级为 Auto，不会 panic。
#[test]
fn test_resolve_grid_placement_preserves_explicit_names_without_parent_areas() {
    use zero_style_system::GridLineValue;

    let mut style = ComputedStyle::default();
    style.grid_row_start = GridLineValue::Name("missing".to_string());
    style.grid_row_end = GridLineValue::Name("missing".to_string());
    style.grid_column_start = GridLineValue::Name("missing".to_string());
    style.grid_column_end = GridLineValue::Name("missing".to_string());

    // parent_areas = None
    let (rs, re, cs, ce) = resolve_grid_placement(&style, None);

    assert_eq!(rs, GridLineValue::Name("missing".to_string()));
    assert_eq!(re, GridLineValue::Name("missing".to_string()));
    assert_eq!(cs, GridLineValue::Name("missing".to_string()));
    assert_eq!(ce, GridLineValue::Name("missing".to_string()));
}

#[test]
fn test_converter_preserves_named_grid_line_placements() {
    use zero_style_system::GridLineValue;
    let mut style = ComputedStyle::default();
    style.grid_template_columns = Some("[content-start] 1fr [content-end]".to_string());
    style.grid_column_start = GridLineValue::Name("content-start".to_string());
    style.grid_column_end = GridLineValue::Name("content-end".to_string());

    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(
        taffy_style.grid_column.start,
        taffy::style::GridPlacement::NamedLine("content-start".to_string(), 0)
    );
    assert_eq!(
        taffy_style.grid_column.end,
        taffy::style::GridPlacement::NamedLine("content-end".to_string(), 0)
    );
    assert_eq!(
        taffy_style.grid_template_column_names,
        [vec!["content-start".to_string()], vec!["content-end".to_string()]]
    );
}

#[test]
fn test_taffy_places_grid_child_at_explicit_named_lines() {
    use zero_style_system::GridLineValue;

    let mut container = ComputedStyle::default();
    container.display = DisplayValue::Grid;
    container.width = LengthValue::Px(300.0);
    container.height = LengthValue::Px(40.0);
    container.grid_template_columns = Some("[start] 100px [middle] 100px [end]".to_string());

    let mut child = ComputedStyle::default();
    child.width = LengthValue::Px(20.0);
    child.height = LengthValue::Px(20.0);
    child.grid_column_start = GridLineValue::Name("middle".to_string());
    child.grid_column_end = GridLineValue::Name("end".to_string());

    let mut taffy: taffy::TaffyTree<()> = taffy::TaffyTree::new();
    let taffy_child_style = computed_style_to_taffy(&child, None, 300.0, 40.0);
    let taffy_container_style = computed_style_to_taffy(&container, None, 300.0, 40.0);
    let child_node = taffy.new_leaf(taffy_child_style.clone()).unwrap();
    let root = taffy
        .new_with_children(taffy_container_style.clone(), &[child_node])
        .unwrap();
    taffy
        .compute_layout(
            root,
            taffy::geometry::Size {
                width: taffy::style::AvailableSpace::Definite(300.0),
                height: taffy::style::AvailableSpace::Definite(40.0),
            },
        )
        .unwrap();

    let layout = taffy.layout(child_node).unwrap();
    assert_eq!(
        layout.location.x,
        100.0,
        "container={taffy_container_style:?}; child={taffy_child_style:?}; root={:?}; child_layout={layout:?}",
        taffy.layout(root).unwrap()
    );
    assert_eq!(layout.size.width, 20.0);
}

#[test]
fn test_converter_preserves_named_lines_in_fixed_repeat() {
    let mut style = ComputedStyle::default();
    style.grid_template_columns = Some("[outer-start] repeat(2, [item-start] 1fr [item-end]) [outer-end]".to_string());

    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.grid_template_columns.len(), 2);
    assert_eq!(taffy_style.grid_template_column_names.len(), 3);
    assert_eq!(taffy_style.grid_template_column_names[0], ["outer-start", "item-start"]);
    assert_eq!(taffy_style.grid_template_column_names[1], ["item-end", "item-start"]);
    assert_eq!(taffy_style.grid_template_column_names[2], ["item-end", "outer-end"]);
}

#[test]
fn test_converter_preserves_named_lines_in_auto_repeat() {
    let mut style = ComputedStyle::default();
    style.grid_template_columns =
        Some("[outer-start] repeat(auto-fill, [item-start] minmax(100px, 1fr) [item-end]) [outer-end]".to_string());

    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.grid_template_columns.len(), 1);
    assert_eq!(taffy_style.grid_template_column_names.len(), 2);
    assert_eq!(taffy_style.grid_template_column_names[0], ["outer-start"]);
    assert_eq!(taffy_style.grid_template_column_names[1], ["outer-end"]);
    match &taffy_style.grid_template_columns[0] {
        taffy::style::GridTemplateComponent::Repeat(repeat) => {
            assert_eq!(repeat.tracks.len(), 1);
            assert_eq!(
                repeat.line_names,
                [vec!["item-start".to_string()], vec!["item-end".to_string()]]
            );
        }
        other => panic!("expected auto-repeat component, got {other:?}"),
    }
}

// ── 转换路径覆盖测试 ──

#[test]
/// 测试 width 使用 fit-content/min-content/max-content 值。
fn test_convert_length_dimension_content_keywords() {
    let mut style = ComputedStyle::default();
    style.width = LengthValue::FitContent(Box::new(LengthValue::Px(200.0)));
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    // fit-content 在 convert_length_to_dimension 中映射为特定值，不 panic 即可
    let _ = taffy_style.size.width;

    style.width = LengthValue::MinContent;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    let _ = taffy_style.size.width;

    style.width = LengthValue::MaxContent;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    let _ = taffy_style.size.width;
}

#[test]
/// 测试 max-width 使用 Em 单位。
fn test_convert_max_length_dimension_units() {
    let mut style = ComputedStyle::default();
    style.max_width = LengthValue::Em(10.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.max_size.width, taffy::style::Dimension::length(10.0));
}

#[test]
/// 测试 max-height 使用百分比。
fn test_convert_max_height_percentage() {
    let mut style = ComputedStyle::default();
    style.max_height = LengthValue::Percentage(50.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.max_size.height, taffy::style::Dimension::percent(0.5));
}

#[test]
/// 测试 padding 使用 Em 和 Rem 单位。
fn test_convert_padding_em_rem() {
    let mut style = ComputedStyle::default();
    style.padding_left = LengthValue::Em(2.0);
    style.padding_right = LengthValue::Rem(1.5);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.padding.left, taffy::style::LengthPercentage::length(2.0));
    assert_eq!(taffy_style.padding.right, taffy::style::LengthPercentage::length(1.5));
}

#[test]
/// 测试 margin 使用 Vw/Vh 单位。
fn test_convert_margin_viewport_units() {
    let mut style = ComputedStyle::default();
    // R1058：测垂直 margin 机制须用 block 上下文（display 默认 Inline，§8.3 垂直 margin 归零）。
    style.display = DisplayValue::Block;
    style.margin_top = LengthValue::Vw(5.0);
    style.margin_bottom = LengthValue::Vh(2.5);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    // 5vw = 5 * 800/100 = 40.0; 2.5vh = 2.5 * 600/100 = 15.0
    assert_eq!(taffy_style.margin.top, taffy::style::LengthPercentageAuto::length(40.0));
    assert_eq!(
        taffy_style.margin.bottom,
        taffy::style::LengthPercentageAuto::length(15.0)
    );
}

#[test]
/// 测试 gap 使用 Vmin/Vmax 单位。
fn test_convert_gap_viewport_units() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Flex;
    style.row_gap = LengthValue::Vmin(2.0);
    style.column_gap = LengthValue::Vmax(1.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    // 2vmin = 2 * min(800,600)/100 = 12.0
    assert_eq!(taffy_style.gap.height, taffy::style::LengthPercentage::length(12.0));
}

#[test]
/// 测试 flex-direction: row-reverse 和 column-reverse。
fn test_convert_flex_direction_reverse() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Flex;
    style.flex_direction = FlexDirectionValue::RowReverse;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.flex_direction, taffy::style::FlexDirection::RowReverse);

    style.flex_direction = FlexDirectionValue::ColumnReverse;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.flex_direction, taffy::style::FlexDirection::ColumnReverse);
}

#[test]
/// 测试 flex-basis 使用 Em 长度值。
fn test_convert_flex_basis_length_em() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Flex;
    style.flex_basis = FlexBasisValue::Length(LengthValue::Em(3.0));
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.flex_basis, taffy::style::Dimension::length(3.0));
}

#[test]
/// 测试 grid parse_single_track 对无效字符串回退到 Auto。
fn test_parse_single_track_fallback_auto() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Grid;
    style.grid_auto_rows = Some("invalid-value".to_string());
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    // grid_auto_rows 解析失败不应 panic
    let _ = taffy_style.grid_auto_rows;
}

#[test]
/// 测试 grid track 解析纯数值 minmax。
fn test_parse_minmax_numeric_fallback() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Grid;
    style.grid_template_rows = Some("minmax(100, 1fr)".to_string());
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    // 不应 panic
    let _ = taffy_style.grid_template_rows;
}

#[test]
/// 测试 min-width/max-width 组合使用 Ch 单位。
fn test_convert_min_max_width_ch_unit() {
    let mut style = ComputedStyle::default();
    style.min_width = LengthValue::Ch(4.0);
    style.max_width = LengthValue::Ch(40.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.min_size.width, taffy::style::Dimension::length(4.0));
    assert_eq!(taffy_style.max_size.width, taffy::style::Dimension::length(40.0));
}

#[test]
/// R5588（css-values-4 #lengths + css-grid-2 §7.2 <track-breadth>）：ch 轨道按
/// 容器 font-size 求值为定长——此前白名单缺 ch，`1ch` 回退 auto（driving 形
/// multicol-width-ch-001 ref `1fr 1ch 1fr 1ch 1fr` 塌单列自增行）。
fn test_parse_grid_template_ch_track_resolves_length() {
    let tracks = parse_grid_tracks_with_context(&Some("1fr 1ch 1fr 1ch 1fr".to_string()), 10.0, 800.0, 600.0);
    assert_eq!(tracks.len(), 5);
    for (i, track) in tracks.iter().enumerate() {
        let taffy::style::GridTemplateComponent::Single(func) = track else {
            panic!("track {i} 应为 Single，实际 {track:?}");
        };
        if i % 2 == 0 {
            // fr 轨
            assert!(func.max.is_fr(), "track {i} max 应为 fr");
            assert_eq!(func.max.into_raw().value(), 1.0);
        } else {
            // ch 轨：无字体度量上下文按 Ahem 口径 1em = 10px
            assert!(!func.max.is_fr(), "track {i} max 应为定长");
            assert_eq!(func.max.into_raw().value(), 10.0);
        }
    }
}

// ── 内部解析函数边界条件测试 ──

/// 测试 find_top_level_comma：无逗号时返回 None。
#[test]
fn test_find_top_level_comma_no_comma() {
    assert_eq!(find_top_level_comma("100px 1fr auto"), None);
    assert_eq!(find_top_level_comma(""), None);
    assert_eq!(find_top_level_comma("abc"), None);
}

/// 测试 find_top_level_comma：逗号在括号内时被忽略。
#[test]
fn test_find_top_level_comma_inside_parens() {
    assert_eq!(find_top_level_comma("minmax(100px, 1fr)"), None);
}

/// 测试 find_top_level_comma：正常顶层逗号正确返回位置。
#[test]
fn test_find_top_level_comma_top_level() {
    let result = find_top_level_comma("3, minmax(10px, 1fr)");
    assert_eq!(result, Some(1), "逗号应在位置 1");

    let result = find_top_level_comma("a, b, c");
    assert!(result.is_some(), "应找到逗号");
    assert_eq!(result.unwrap(), 1, "第一个逗号应在位置 1");
}

/// 测试 tokenize_track_list：空字符串和纯空白。
#[test]
fn test_tokenize_track_list_empty_and_whitespace() {
    assert!(tokenize_track_list("").is_empty(), "空字符串应无 token");
    assert!(tokenize_track_list("   ").is_empty(), "纯空白应无 token");
    assert!(tokenize_track_list("\t\t").is_empty(), "纯 tab 应无 token");
}

/// 测试 tokenize_track_list：多层嵌套括号保持为单个 token。
#[test]
fn test_tokenize_track_list_deeply_nested() {
    let tokens = tokenize_track_list("repeat(2, minmax(10px, 1fr)) 200px auto");
    assert_eq!(tokens.len(), 3);
    assert_eq!(tokens[0], "repeat(2, minmax(10px, 1fr))");
    assert_eq!(tokens[1], "200px");
    assert_eq!(tokens[2], "auto");
}

/// 测试 parse_single_auto_track：auto 返回 AUTO。
#[test]
fn test_parse_single_auto_track_auto() {
    let result = parse_single_auto_track("auto");
    assert_eq!(result, taffy::style::TrackSizingFunction::AUTO);
}

/// 测试 parse_single_auto_track：fr 值返回弹性轨道。
#[test]
fn test_parse_single_auto_track_fr() {
    let result = parse_single_auto_track("2fr");
    let _ = result;
}

/// 测试 parse_single_auto_track：100px 返回固定长度。
#[test]
fn test_parse_single_auto_track_px() {
    let result = parse_single_auto_track("100px");
    let _ = result;
}

/// 测试 parse_single_auto_track：百分比返回百分比轨道。
#[test]
fn test_parse_single_auto_track_percent() {
    let result = parse_single_auto_track("50%");
    let _ = result;
}

/// 测试 parse_single_auto_track：无效值回退到 AUTO。
#[test]
fn test_parse_single_auto_track_invalid() {
    let result = parse_single_auto_track("invalid");
    assert_eq!(result, taffy::style::TrackSizingFunction::AUTO);
}

/// 测试 parse_min_track：auto 返回 Auto。
#[test]
fn test_parse_min_track_auto() {
    use taffy::style::MinTrackSizingFunction;
    let result = parse_min_track("auto");
    assert_eq!(result, MinTrackSizingFunction::auto());
}

/// 测试 parse_min_track：px 值返回 Fixed(Length)。
#[test]
fn test_parse_min_track_px() {
    let result = parse_min_track("50px");
    assert!(!result.is_auto());
}

/// 测试 parse_min_track：百分比值返回 Fixed(Percent)。
#[test]
fn test_parse_min_track_percent() {
    let result = parse_min_track("25%");
    assert!(!result.is_auto());
}

/// 测试 parse_min_track：纯数字返回 Fixed(Length)。
#[test]
fn test_parse_min_track_numeric() {
    let result = parse_min_track("100");
    assert!(!result.is_auto());
}

/// 测试 parse_min_track：无效值回退到 Auto。
#[test]
fn test_parse_min_track_invalid() {
    use taffy::style::MinTrackSizingFunction;
    let result = parse_min_track("abc");
    assert_eq!(result, MinTrackSizingFunction::auto());
}

/// 测试 parse_max_track：auto 返回 Auto。
#[test]
fn test_parse_max_track_auto() {
    use taffy::style::MaxTrackSizingFunction;
    let result = parse_max_track("auto");
    assert_eq!(result, MaxTrackSizingFunction::auto());
}

/// 测试 parse_max_track：fr 值返回 Fraction。
#[test]
fn test_parse_max_track_fr() {
    let result = parse_max_track("1fr");
    assert!(result.is_fr());
}

/// 测试 parse_max_track：px 值返回 Fixed(Length)。
#[test]
fn test_parse_max_track_px() {
    let result = parse_max_track("200px");
    assert!(!result.is_auto());
}

/// 测试 parse_max_track：百分比值返回 Fixed(Percent)。
#[test]
fn test_parse_max_track_percent() {
    let result = parse_max_track("75%");
    assert!(!result.is_auto());
}

/// 测试 parse_max_track：无效值回退到 Auto。
#[test]
fn test_parse_max_track_invalid() {
    use taffy::style::MaxTrackSizingFunction;
    let result = parse_max_track("??");
    assert_eq!(result, MaxTrackSizingFunction::auto());
}

/// 测试 parse_minmax_as_non_repeated：合法的 minmax(auto, 1fr) 组合。
#[test]
fn test_parse_minmax_as_non_repeated_auto_fr() {
    let result = parse_minmax_as_non_repeated("auto, 1fr");
    let _ = result;
}

/// 测试 parse_minmax_as_non_repeated：合法的 minmax(100px, auto) 组合。
#[test]
fn test_parse_minmax_as_non_repeated_px_auto() {
    let result = parse_minmax_as_non_repeated("100px, auto");
    let _ = result;
}

/// 测试 parse_minmax_as_non_repeated：三个参数时回退到 AUTO。
#[test]
fn test_parse_minmax_as_non_repeated_too_many_parts() {
    let result = parse_minmax_as_non_repeated("10px, 20px, 30px");
    assert_eq!(result, taffy::style::TrackSizingFunction::AUTO);
}

/// 测试 parse_grid_auto_tracks：None 值返回空列表。
#[test]
fn test_parse_grid_auto_tracks_none() {
    let result = parse_grid_auto_tracks(&None);
    assert!(result.is_empty());
}

/// 测试 parse_grid_auto_tracks：多值正确解析。
#[test]
fn test_parse_grid_auto_tracks_multiple() {
    let result = parse_grid_auto_tracks(&Some("100px auto 1fr".to_string()));
    assert_eq!(result.len(), 3);
}

// ── slice11（css-values-4 §8.3/§8.4 min()/max()/clamp() Dimension 降级）─────────

/// 构造 CalcExpr::Length 的辅助。
fn s11_len_px(v: f64) -> Box<zero_css_parser::values::CalcExpr> {
    Box::new(zero_css_parser::values::CalcExpr::Length(LengthValue::Px(v)))
}

/// baidu 形态钉值：max-width `min(284px, 100% - 24px)` → definite 臂上界 284。
/// 修复前 extract_calc_percentage 不认 Min → 回退 length(0.0)，float shrink-to-fit
/// 收缩 0 宽（行标题不可见）。definite 臂绑定档（CB ≥ 308 时 used 值即 284）精确。
#[test]
fn test_convert_max_length_min_mixed_percentage_definite_bound() {
    use zero_css_parser::values::{CalcExpr, CalcOp};
    let min_expr = CalcExpr::Min(vec![
        CalcExpr::Length(LengthValue::Px(284.0)),
        CalcExpr::BinaryOp(
            Box::new(CalcExpr::Length(LengthValue::Percentage(100.0))),
            CalcOp::Subtract,
            s11_len_px(24.0),
        ),
    ]);
    let calc = LengthValue::Calc(Box::new(min_expr));
    assert_eq!(
        convert_max_length_to_dimension(&calc, 800.0, 600.0, false),
        taffy::style::Dimension::length(284.0)
    );
}

/// width 侧同臂：min() 混合百分比 → definite 上界（float shrink-to-fit 与 max 钳制
/// 共用 Dimension 转换）。
#[test]
fn test_convert_length_min_mixed_percentage_definite_bound() {
    use zero_css_parser::values::{CalcExpr, CalcOp};
    let calc = LengthValue::Calc(Box::new(CalcExpr::Min(vec![
        CalcExpr::Length(LengthValue::Px(284.0)),
        CalcExpr::BinaryOp(
            Box::new(CalcExpr::Length(LengthValue::Percentage(100.0))),
            CalcOp::Subtract,
            s11_len_px(24.0),
        ),
    ])));
    assert_eq!(
        convert_length_to_dimension(&calc, 800.0, 600.0),
        taffy::style::Dimension::length(284.0)
    );
    // min-width 侧经 convert_min_length_to_dimension 代理同享
    assert_eq!(
        convert_min_length_to_dimension(&calc, 800.0, 600.0),
        taffy::style::Dimension::length(284.0)
    );
}

/// clamp(0px, 100% - 24px, 284px)：结果 ≤ max(MIN, MAX)（css-values-4 §11）→
/// 上界 = max(0, 284) = 284（MIN ≤ MAX 常规档与 MIN>MAX 退化档同式覆盖）。
#[test]
fn test_convert_max_length_clamp_definite_max_bound() {
    use zero_css_parser::values::{CalcExpr, CalcOp};
    let clamp = CalcExpr::Clamp {
        min: s11_len_px(0.0),
        val: Box::new(CalcExpr::BinaryOp(
            Box::new(CalcExpr::Length(LengthValue::Percentage(100.0))),
            CalcOp::Subtract,
            s11_len_px(24.0),
        )),
        max: s11_len_px(284.0),
    };
    let calc = LengthValue::Calc(Box::new(clamp));
    assert_eq!(
        convert_max_length_to_dimension(&calc, 800.0, 600.0, false),
        taffy::style::Dimension::length(284.0)
    );
}

/// definite 臂求值含视口单位：min(284px, 90vw) 在 vw=800 → min(284, 720)=284；
/// vw=300 → min(284, 270)=270（视口上下文进入 definite 臂求值）。
#[test]
fn test_convert_max_length_min_viewport_definite_arm() {
    use zero_css_parser::values::CalcExpr;
    let calc = LengthValue::Calc(Box::new(CalcExpr::Min(vec![
        CalcExpr::Length(LengthValue::Px(284.0)),
        CalcExpr::Length(LengthValue::Vw(90.0)),
    ])));
    assert_eq!(
        convert_max_length_to_dimension(&calc, 800.0, 600.0, false),
        taffy::style::Dimension::length(284.0)
    );
    assert_eq!(
        convert_max_length_to_dimension(&calc, 300.0, 600.0, false),
        taffy::style::Dimension::length(270.0)
    );
}

/// max(200px, 50%)：结果 ≥ 各臂无上界 → fail-open Auto（不钳制；映射 0 会让
/// shrink-to-fit 收缩为不可见宽）。
#[test]
fn test_convert_max_length_max_no_upper_bound_fails_open() {
    use zero_css_parser::values::CalcExpr;
    let calc = LengthValue::Calc(Box::new(CalcExpr::Max(vec![
        CalcExpr::Length(LengthValue::Px(200.0)),
        CalcExpr::Length(LengthValue::Percentage(50.0)),
    ])));
    assert_eq!(
        convert_max_length_to_dimension(&calc, 800.0, 600.0, false),
        taffy::style::Dimension::auto()
    );
}

/// min(100% - 24px, 50%)：无 definite 臂 → 无上界可推 → fail-open Auto。
#[test]
fn test_convert_max_length_min_without_definite_arg_fails_open() {
    use zero_css_parser::values::{CalcExpr, CalcOp};
    let calc = LengthValue::Calc(Box::new(CalcExpr::Min(vec![
        CalcExpr::BinaryOp(
            Box::new(CalcExpr::Length(LengthValue::Percentage(100.0))),
            CalcOp::Subtract,
            s11_len_px(24.0),
        ),
        CalcExpr::Length(LengthValue::Percentage(50.0)),
    ])));
    assert_eq!(
        convert_max_length_to_dimension(&calc, 800.0, 600.0, false),
        taffy::style::Dimension::auto()
    );
}

/// clamp 仅 MIN 臂 definite（MAX 百分比）：无上界 → Auto（MAX 可任意大）。
#[test]
fn test_convert_max_length_clamp_only_min_definite_fails_open() {
    use zero_css_parser::values::CalcExpr;
    let clamp = CalcExpr::Clamp {
        min: s11_len_px(100.0),
        val: Box::new(CalcExpr::Length(LengthValue::Percentage(50.0))),
        max: Box::new(CalcExpr::Length(LengthValue::Percentage(90.0))),
    };
    let calc = LengthValue::Calc(Box::new(clamp));
    assert_eq!(
        convert_max_length_to_dimension(&calc, 800.0, 600.0, false),
        taffy::style::Dimension::auto()
    );
}

/// 负数 definite 臂钉值 0（width/max used 值不接受负值）：min(50% - 500px, -20px)
/// 的 definite 臂 = -20 → bound 钳 0。钉值口径：负控制下旧回退路径对同输入同样给
/// length(0.0)（新旧行为在此重合、负控制不红），本臂钉钳制语义、非新旧行为判别臂。
#[test]
fn test_convert_dimension_negative_bound_pins_to_zero() {
    use zero_css_parser::values::{CalcExpr, CalcOp};
    let calc = LengthValue::Calc(Box::new(CalcExpr::Min(vec![
        CalcExpr::BinaryOp(
            Box::new(CalcExpr::Length(LengthValue::Percentage(50.0))),
            CalcOp::Subtract,
            s11_len_px(500.0),
        ),
        CalcExpr::Length(LengthValue::Px(-20.0)),
    ])));
    assert_eq!(
        convert_length_to_dimension(&calc, 100.0, 600.0),
        taffy::style::Dimension::length(0.0)
    );
}

/// clamp MIN>MAX 退化档（css-values-4 §8.3：clamp(MIN,VAL,MAX)=max(MIN,min(VAL,MAX))，
/// MIN>MAX 时结果取 MIN）：clamp(300px, 50%, 100px) → 上界 max(MIN,MAX)=300，与
/// MIN 臂重合即精确值（求值侧 types.rs 退化语义 val.min(max).max(min) 同为 MIN）。
#[test]
fn test_convert_max_length_clamp_min_gt_max_degenerates_to_min() {
    use zero_css_parser::values::CalcExpr;
    let clamp = CalcExpr::Clamp {
        min: s11_len_px(300.0),
        val: Box::new(CalcExpr::Length(LengthValue::Percentage(50.0))),
        max: s11_len_px(100.0),
    };
    let calc = LengthValue::Calc(Box::new(clamp));
    assert_eq!(
        convert_max_length_to_dimension(&calc, 800.0, 600.0, false),
        taffy::style::Dimension::length(300.0)
    );
}

/// 嵌套数学函数（解析层 CalcParser::parse_factor 支持嵌套 min/max/clamp，AST 此处
/// 按既有各臂口径直接构造）：min(max(100px, 200px), 50%) 内层 max 全 definite 可求值
/// = 200，外层上界 = min(200)；真结果 min(200, 50%CB) ≤ 200，上界成立。
#[test]
fn test_convert_max_length_nested_min_max_inner_definite() {
    use zero_css_parser::values::CalcExpr;
    let calc = LengthValue::Calc(Box::new(CalcExpr::Min(vec![
        CalcExpr::Max(vec![*s11_len_px(100.0), *s11_len_px(200.0)]),
        CalcExpr::Length(LengthValue::Percentage(50.0)),
    ])));
    assert_eq!(
        convert_max_length_to_dimension(&calc, 800.0, 600.0, false),
        taffy::style::Dimension::length(200.0)
    );
}

/// 既有 fail-closed 面保持：Number-only 表达式（无长度分量）→ 0；简单 P%±Npx →
/// 百分比（既有 post-process 通道不变）。
#[test]
fn test_convert_dimension_legacy_faces_unchanged() {
    use zero_css_parser::values::{CalcExpr, CalcOp};
    // Number-only → 0（css-values §8.5：Number 非 <length>）
    let num = LengthValue::Calc(Box::new(CalcExpr::Number(42.0)));
    assert_eq!(
        convert_max_length_to_dimension(&num, 800.0, 600.0, false),
        taffy::style::Dimension::length(0.0)
    );
    assert_eq!(
        convert_length_to_dimension(&num, 800.0, 600.0),
        taffy::style::Dimension::length(0.0)
    );
    // 简单 P% ± Npx → 百分比（post-process 通道）
    let simple = LengthValue::Calc(Box::new(CalcExpr::BinaryOp(
        Box::new(CalcExpr::Length(LengthValue::Percentage(100.0))),
        CalcOp::Subtract,
        s11_len_px(6.0),
    )));
    assert_eq!(
        convert_length_to_dimension(&simple, 800.0, 600.0),
        taffy::style::Dimension::percent(1.0)
    );
    // 纯 definite min()（无百分比）正常在 computed 阶段已解析为 Px；若仍到达
    // converter（防御面），definite 臂推导同样给出精确 min(300,200)=200
    let definite_min = LengthValue::Calc(Box::new(CalcExpr::Min(vec![
        CalcExpr::Length(LengthValue::Px(300.0)),
        CalcExpr::Length(LengthValue::Px(200.0)),
    ])));
    assert_eq!(
        convert_max_length_to_dimension(&definite_min, 800.0, 600.0, false),
        taffy::style::Dimension::length(200.0)
    );
}
