// Auto-generated test file — split from layout-engine/converter.rs
use super::super::*;

/// 测试 Block display 转换。
#[test]
fn test_convert_block_display() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Block;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.display, taffy::style::Display::Block);
}

/// 测试 Flex display 转换。
#[test]
fn test_convert_flex_display() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Flex;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.display, taffy::style::Display::Flex);
}

/// 测试 Grid display 转换。
#[test]
fn test_convert_grid_display() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Grid;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.display, taffy::style::Display::Grid);
}

/// 测试 None display 转换。
#[test]
fn test_convert_none_display() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::None;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.display, taffy::style::Display::None);
}

/// 测试 Inline display 映射为 Block。
#[test]
fn test_convert_inline_display() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Inline;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.display, taffy::style::Display::Block);

    style.display = DisplayValue::InlineBlock;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.display, taffy::style::Display::Block);
}

/// 测试 position: absolute 转换。
#[test]
fn test_convert_position_absolute() {
    let mut style = ComputedStyle::default();
    style.position = PositionValue::Absolute;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.position, taffy::style::Position::Absolute);
}

/// 测试 position: relative 转换。
#[test]
fn test_convert_position_relative() {
    let mut style = ComputedStyle::default();
    style.position = PositionValue::Relative;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.position, taffy::style::Position::Relative);

    style.position = PositionValue::Static;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.position, taffy::style::Position::Relative);
}

/// 测试 position: fixed 映射为 taffy Absolute（脱离正常流）。
#[test]
fn test_convert_position_fixed() {
    let mut style = ComputedStyle::default();
    style.position = PositionValue::Fixed;
    style.top = LengthValue::Px(10.0);
    style.left = LengthValue::Px(20.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(
        taffy_style.position,
        taffy::style::Position::Absolute,
        "position:fixed should map to taffy Absolute"
    );
    // inset 应正确传递
    assert_eq!(taffy_style.inset.top, taffy::style::LengthPercentageAuto::length(10.0));
    assert_eq!(taffy_style.inset.left, taffy::style::LengthPercentageAuto::length(20.0));
}

/// 测试 position: sticky 映射为 taffy Relative（保持正常流）。
#[test]
fn test_convert_position_sticky() {
    let mut style = ComputedStyle::default();
    style.position = PositionValue::Sticky;
    style.top = LengthValue::Px(5.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(
        taffy_style.position,
        taffy::style::Position::Relative,
        "position:sticky should map to taffy Relative"
    );
}

/// 测试 size px 转换。
#[test]
fn test_convert_size_px() {
    let mut style = ComputedStyle::default();
    style.width = LengthValue::Px(200.0);
    style.height = LengthValue::Px(100.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.size.width, taffy::style::Dimension::length(200.0));
    assert_eq!(taffy_style.size.height, taffy::style::Dimension::length(100.0));
}

/// 测试 size auto 转换（Px(0.0) 表示 auto）。
#[test]
fn test_convert_size_auto() {
    let style = ComputedStyle::default();
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.size.width, taffy::style::Dimension::auto());
    assert_eq!(taffy_style.size.height, taffy::style::Dimension::auto());
}

/// 测试 margin/padding/border 转换。
#[test]
fn test_convert_margin_padding_border() {
    let mut style = ComputedStyle::default();
    // R1058：测垂直 margin 机制须用 block 上下文（display 默认 Inline，§8.3 垂直 margin 归零）。
    style.display = DisplayValue::Block;
    style.margin_top = LengthValue::Px(10.0);
    style.margin_right = LengthValue::Px(20.0);
    style.margin_bottom = LengthValue::Px(10.0);
    style.margin_left = LengthValue::Px(20.0);
    style.padding_top = LengthValue::Px(5.0);
    style.padding_right = LengthValue::Px(10.0);
    style.padding_bottom = LengthValue::Px(5.0);
    style.padding_left = LengthValue::Px(10.0);
    style.border_top_width = LengthValue::Px(1.0);
    style.border_right_width = LengthValue::Px(2.0);
    style.border_bottom_width = LengthValue::Px(1.0);
    style.border_left_width = LengthValue::Px(2.0);
    // border-style=Solid 方能使 border-width 进入布局盒（CSS §8.5.3：style=none→width=0）
    style.border_top_style = zero_style_system::BorderStyleValue::Solid;
    style.border_right_style = zero_style_system::BorderStyleValue::Solid;
    style.border_bottom_style = zero_style_system::BorderStyleValue::Solid;
    style.border_left_style = zero_style_system::BorderStyleValue::Solid;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.margin.top, taffy::style::LengthPercentageAuto::length(10.0));
    assert_eq!(
        taffy_style.margin.left,
        taffy::style::LengthPercentageAuto::length(20.0)
    );
    assert_eq!(taffy_style.padding.top, taffy::style::LengthPercentage::length(5.0));
    assert_eq!(taffy_style.border.top, taffy::style::LengthPercentage::length(1.0));
}

/// R2319：CSS Backgrounds §3——非零 border-width 至少 1 设备像素（亚像素 0<v<1 → 1px 可见）。
/// `border: 0.1px solid` 此前转 0.1px 光栅化不可见；现归一到 1px。
#[test]
fn test_r2319_border_width_subpixel_minimum_1px() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Block;
    // 亚像素（0.1/0.5/0.9）→ 1px
    style.border_top_width = LengthValue::Px(0.1);
    style.border_right_width = LengthValue::Px(0.5);
    style.border_bottom_width = LengthValue::Px(0.9);
    style.border_left_width = LengthValue::Px(0.0);
    style.border_top_style = zero_style_system::BorderStyleValue::Solid;
    style.border_right_style = zero_style_system::BorderStyleValue::Solid;
    style.border_bottom_style = zero_style_system::BorderStyleValue::Solid;
    style.border_left_style = zero_style_system::BorderStyleValue::Solid;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(
        taffy_style.border.top,
        taffy::style::LengthPercentage::length(1.0),
        "0.1px -> 1px"
    );
    assert_eq!(
        taffy_style.border.right,
        taffy::style::LengthPercentage::length(1.0),
        "0.5px -> 1px"
    );
    assert_eq!(
        taffy_style.border.bottom,
        taffy::style::LengthPercentage::length(1.0),
        "0.9px -> 1px"
    );
    // 0px 保持 0（不强制为 1）
    assert_eq!(
        taffy_style.border.left,
        taffy::style::LengthPercentage::length(0.0),
        "0px stays 0"
    );

    // 回归：≥1px 整数边框不变
    let mut s2 = ComputedStyle::default();
    s2.display = DisplayValue::Block;
    s2.border_top_width = LengthValue::Px(2.0);
    s2.border_top_style = zero_style_system::BorderStyleValue::Solid;
    let t2 = computed_style_to_taffy(&s2, None, 800.0, 600.0);
    assert_eq!(
        t2.border.top,
        taffy::style::LengthPercentage::length(2.0),
        "2px unchanged"
    );

    // 回归：border-style:none 时 width=0（亚像素也不强制）
    let mut s3 = ComputedStyle::default();
    s3.display = DisplayValue::Block;
    s3.border_top_width = LengthValue::Px(0.5);
    s3.border_top_style = zero_style_system::BorderStyleValue::None;
    let t3 = computed_style_to_taffy(&s3, None, 800.0, 600.0);
    assert_eq!(
        t3.border.top,
        taffy::style::LengthPercentage::length(0.0),
        "none style -> 0"
    );
}

/// 测试 flex 相关属性转换。
#[test]
fn test_convert_flex_properties() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Flex;
    style.flex_direction = FlexDirectionValue::Column;
    style.flex_wrap = FlexWrapValue::Wrap;
    style.flex_grow = 2.0;
    style.flex_shrink = 0.5;
    style.flex_basis = FlexBasisValue::Length(LengthValue::Px(100.0));
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.flex_direction, taffy::style::FlexDirection::Column);
    assert_eq!(taffy_style.flex_wrap, taffy::style::FlexWrap::Wrap);
    assert!((taffy_style.flex_grow - 2.0).abs() < 0.001);
    assert!((taffy_style.flex_shrink - 0.5).abs() < 0.001);
    assert_eq!(taffy_style.flex_basis, taffy::style::Dimension::length(100.0));
}

/// 测试对齐属性转换。
#[test]
fn test_convert_alignment() {
    let mut style = ComputedStyle::default();
    style.justify_content = AlignmentValue::Center;
    style.align_items = AlignmentValue::FlexEnd;
    style.align_self = AlignmentValue::Baseline;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.justify_content, Some(taffy::style::JustifyContent::CENTER));
    assert_eq!(taffy_style.align_items, Some(taffy::style::AlignItems::FLEX_END));
    assert_eq!(taffy_style.align_self, Some(taffy::style::AlignSelf::BASELINE));
}

/// 测试 gap 转换（column-gap 和 row-gap 独立）。
#[test]
fn test_convert_gap() {
    let mut style = ComputedStyle::default();
    style.gap = LengthValue::Px(10.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.gap.width, taffy::style::LengthPercentage::length(10.0));
    // row_gap 未设置时回退到 gap 简写（CSS 规范：gap: 10px 等价于 row-gap: 10px column-gap: 10px）
    assert_eq!(taffy_style.gap.height, taffy::style::LengthPercentage::length(10.0));

    // 设置不同的 row-gap 时，使用显式值而非 gap 回退
    style.row_gap = LengthValue::Px(20.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.gap.width, taffy::style::LengthPercentage::length(10.0));
    assert_eq!(taffy_style.gap.height, taffy::style::LengthPercentage::length(20.0));
}

/// 测试 overflow 转换。
#[test]
fn test_convert_overflow() {
    let mut style = ComputedStyle::default();
    style.overflow_x = OverflowValue::Hidden;
    style.overflow_y = OverflowValue::Scroll;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.overflow.x, taffy::style::Overflow::Hidden);
    assert_eq!(taffy_style.overflow.y, taffy::style::Overflow::Scroll);
}

/// R5328（CSS Overflow 3 §3.1 computed value 传播）：overflow 两轴之一为非
/// visible/clip 时另一轴 visible→auto、clip→hidden；taffy 侧传播产生的 auto 并入
/// Hidden（automatic min size 禁用同语义，scrollbar 槽位不预留）。raw 声明值路径
/// （含 raw auto→Scroll）维持 R4265 口径。driving: flexbox-min-width-auto-004
/// （min-width:auto × overflow 联动）、scrollbar-empty-001（传播 auto 不长高）。
/// https://www.w3.org/TR/css-overflow-3/#overflow-properties
#[test]
fn r5328_overflow_computed_propagation() {
    let mut style = ComputedStyle::default();

    // visible × hidden → x 传播 auto→Hidden（min-size 禁用、槽位不预留）。
    style.overflow_x = OverflowValue::Visible;
    style.overflow_y = OverflowValue::Hidden;
    let t = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(t.overflow.x, taffy::style::Overflow::Hidden);
    assert_eq!(t.overflow.y, taffy::style::Overflow::Hidden);

    // visible × scroll → x 同上；y raw scroll 保留 Scroll。
    style.overflow_y = OverflowValue::Scroll;
    let t = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(t.overflow.x, taffy::style::Overflow::Hidden);
    assert_eq!(t.overflow.y, taffy::style::Overflow::Scroll);

    // clip × hidden → x clip 传播为 hidden。
    style.overflow_x = OverflowValue::Clip;
    style.overflow_y = OverflowValue::Hidden;
    let t = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(t.overflow.x, taffy::style::Overflow::Hidden);
    assert_eq!(t.overflow.y, taffy::style::Overflow::Hidden);

    // 同族不传播：visible × clip 双侧原值保留。
    style.overflow_x = OverflowValue::Visible;
    style.overflow_y = OverflowValue::Clip;
    let t = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(t.overflow.x, taffy::style::Overflow::Visible);
    assert_eq!(t.overflow.y, taffy::style::Overflow::Clip);

    // 双 visible 不传播。
    style.overflow_y = OverflowValue::Visible;
    let t = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(t.overflow.x, taffy::style::Overflow::Visible);
    assert_eq!(t.overflow.y, taffy::style::Overflow::Visible);

    // raw auto 不回退（R4265）：auto × visible → x 仍 Scroll；y visible 与非
    // visible/clip 的 auto 配对同样传播（§3.1 对 auto 一致）→ Hidden。
    style.overflow_x = OverflowValue::Auto;
    let t = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(t.overflow.x, taffy::style::Overflow::Scroll);
    assert_eq!(t.overflow.y, taffy::style::Overflow::Hidden);
}

/// 测试绝对定位的 inset 转换。
#[test]
fn test_convert_absolute_position_inset() {
    let mut style = ComputedStyle::default();
    style.position = PositionValue::Absolute;
    style.top = LengthValue::Px(10.0);
    style.right = LengthValue::Px(20.0);
    style.bottom = LengthValue::Px(30.0);
    style.left = LengthValue::Px(40.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.inset.top, taffy::style::LengthPercentageAuto::length(10.0));
    assert_eq!(
        taffy_style.inset.right,
        taffy::style::LengthPercentageAuto::length(20.0)
    );
    assert_eq!(
        taffy_style.inset.bottom,
        taffy::style::LengthPercentageAuto::length(30.0)
    );
    assert_eq!(taffy_style.inset.left, taffy::style::LengthPercentageAuto::length(40.0));
}

/// 测试 box-sizing 转换。
#[test]
fn test_convert_box_sizing() {
    let mut style = ComputedStyle::default();
    style.box_sizing = BoxSizingValue::BorderBox;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.box_sizing, taffy::style::BoxSizing::BorderBox);

    style.box_sizing = BoxSizingValue::ContentBox;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.box_sizing, taffy::style::BoxSizing::ContentBox);
}

/// 测试 grid-template-columns/rows 转换。
#[test]
fn test_convert_grid_template() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Grid;
    style.grid_template_columns = Some("100px 200px 1fr".to_string());
    style.grid_template_rows = Some("auto 50px".to_string());
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.display, taffy::style::Display::Grid);
    assert_eq!(taffy_style.grid_template_columns.len(), 3);
    assert_eq!(taffy_style.grid_template_rows.len(), 2);
}

/// 测试 grid-auto-flow 转换。
#[test]
fn test_convert_grid_auto_flow() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Grid;
    style.grid_auto_flow = GridAutoFlowValue::Column;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.grid_auto_flow, taffy::style::GridAutoFlow::Column);

    style.grid_auto_flow = GridAutoFlowValue::RowDense;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.grid_auto_flow, taffy::style::GridAutoFlow::RowDense);
}

/// 测试 row-gap 转换。
#[test]
fn test_convert_row_gap() {
    let mut style = ComputedStyle::default();
    style.gap = LengthValue::Px(10.0);
    style.row_gap = LengthValue::Px(20.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.gap.width, taffy::style::LengthPercentage::length(10.0));
    assert_eq!(taffy_style.gap.height, taffy::style::LengthPercentage::length(20.0));
}

/// 测试 grid-column/row 转换。
#[test]
fn test_convert_grid_placement() {
    use zero_style_system::GridLineValue;
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Grid;
    style.grid_column_start = GridLineValue::Line { line: 1, name: None };
    style.grid_column_end = GridLineValue::Line { line: 3, name: None };
    style.grid_row_start = GridLineValue::Line { line: 2, name: None };
    style.grid_row_end = GridLineValue::Auto;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(
        taffy_style.grid_column.start,
        taffy::style::GridPlacement::from_line_index(1)
    );
    assert_eq!(
        taffy_style.grid_column.end,
        taffy::style::GridPlacement::from_line_index(3)
    );
    assert_eq!(
        taffy_style.grid_row.start,
        taffy::style::GridPlacement::from_line_index(2)
    );
    assert_eq!(taffy_style.grid_row.end, taffy::style::GridPlacement::Auto);
}

/// 测试 grid span 转换。
#[test]
fn test_convert_grid_span() {
    use zero_style_system::GridLineValue;
    let mut style = ComputedStyle::default();
    style.grid_column_start = GridLineValue::Span {
        count: Some(2),
        name: None,
    };
    style.grid_row_start = GridLineValue::Line { line: -1, name: None };
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.grid_column.start, taffy::style::GridPlacement::from_span(2));
    assert_eq!(
        taffy_style.grid_row.start,
        taffy::style::GridPlacement::from_line_index(-1)
    );
}

/// 测试 repeat() 固定次数展开。
#[test]
fn test_parse_grid_tracks_repeat_fixed() {
    let tracks = parse_grid_tracks(&Some("repeat(3, 100px)".to_string()));
    assert_eq!(tracks.len(), 3);

    let tracks = parse_grid_tracks(&Some("repeat(2, 1fr auto)".to_string()));
    assert_eq!(tracks.len(), 4);
}

/// 测试 repeat() auto-fill/auto-fit 生成 Repeat 变体（非展开）。
#[test]
fn test_parse_grid_tracks_repeat_auto_fill() {
    use taffy::style::RepetitionCount;

    let tracks = parse_grid_tracks(&Some("repeat(auto-fill, 200px)".to_string()));
    assert_eq!(tracks.len(), 1);
    assert!(
        matches!(
            &tracks[0],
            taffy::style::GridTemplateComponent::Repeat(rep) if rep.count == RepetitionCount::AutoFill
        ),
        "auto-fill 应生成 Repeat 变体"
    );

    let tracks = parse_grid_tracks(&Some("repeat(auto-fit, minmax(100px, 1fr))".to_string()));
    assert_eq!(tracks.len(), 1);
    assert!(
        matches!(
            &tracks[0],
            taffy::style::GridTemplateComponent::Repeat(rep) if rep.count == RepetitionCount::AutoFit
        ),
        "auto-fit 应生成 Repeat 变体"
    );
}

/// 测试 repeat() 与普通 track 值混用。
#[test]
fn test_parse_grid_tracks_repeat_mixed() {
    let tracks = parse_grid_tracks(&Some("50px repeat(2, 1fr) 100px".to_string()));
    assert_eq!(tracks.len(), 4); // 50px + 1fr + 1fr + 100px
}

/// 测试 grid-auto-rows 转换。
#[test]
fn test_convert_grid_auto_rows() {
    let mut style = ComputedStyle::default();
    style.grid_auto_rows = Some("100px 200px".to_string());
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.grid_auto_rows.len(), 2);
}

/// 测试 grid-auto-columns 转换。
#[test]
fn test_convert_grid_auto_columns() {
    let mut style = ComputedStyle::default();
    style.grid_auto_columns = Some("1fr auto".to_string());
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.grid_auto_columns.len(), 2);
}

/// 测试 grid-auto-rows/columns 默认值为空。
#[test]
fn test_convert_grid_auto_default() {
    let style = ComputedStyle::default();
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.grid_auto_rows.len(), 0);
    assert_eq!(taffy_style.grid_auto_columns.len(), 0);
}

/// 测试 parse_grid_template_areas 解析 2x2 区域。
#[test]
fn test_parse_grid_template_areas_2x2() {
    let areas = parse_grid_template_areas("\"header header\" \"sidebar main\"");
    assert_eq!(areas.len(), 3); // header, sidebar, main

    // header: row 1-2, col 1-3（跨两列）
    assert_eq!(areas.get("header"), Some(&(1, 2, 1, 3)));
    // sidebar: row 2-3, col 1-2
    assert_eq!(areas.get("sidebar"), Some(&(2, 3, 1, 2)));
    // main: row 2-3, col 2-3
    assert_eq!(areas.get("main"), Some(&(2, 3, 2, 3)));
}

/// 测试 parse_grid_template_areas 解析 3x3 区域。
#[test]
fn test_parse_grid_template_areas_3x3() {
    let areas = parse_grid_template_areas("\"header header header\" \"sidebar main main\" \"sidebar footer footer\"");
    assert_eq!(areas.len(), 4);

    // header: row 1-2, col 1-4（跨三列）
    assert_eq!(areas.get("header"), Some(&(1, 2, 1, 4)));
    // sidebar: row 2-4, col 1-2（跨两行）
    assert_eq!(areas.get("sidebar"), Some(&(2, 4, 1, 2)));
    // main: row 2-3, col 2-4（跨两列）
    assert_eq!(areas.get("main"), Some(&(2, 3, 2, 4)));
    // footer: row 3-4, col 2-4（跨两列）
    assert_eq!(areas.get("footer"), Some(&(3, 4, 2, 4)));
}

/// 测试 parse_grid_template_areas 空输入。
#[test]
fn test_parse_grid_template_areas_empty() {
    let areas = parse_grid_template_areas("");
    assert!(areas.is_empty());

    let areas = parse_grid_template_areas("none");
    assert!(areas.is_empty());
}

/// 测试 resolve_named_area 将 Name 解析为 Line。
#[test]
fn test_resolve_named_area_with_map() {
    use zero_style_system::GridLineValue;

    let mut areas = std::collections::HashMap::new();
    areas.insert("header".to_string(), (1, 2, 1, 3));
    areas.insert("sidebar".to_string(), (2, 3, 1, 2));

    // Name 被解析
    let val = resolve_named_area(&GridLineValue::Name("header".to_string()), Some(&areas), "row-start");
    assert_eq!(val, GridLineValue::Line { line: 1, name: None });

    let val = resolve_named_area(&GridLineValue::Name("header".to_string()), Some(&areas), "col-end");
    assert_eq!(val, GridLineValue::Line { line: 3, name: None });

    // 未匹配的名称保留为显式 named line，由 Taffy 按 line-name 列表解析。
    let val = resolve_named_area(
        &GridLineValue::Name("nonexistent".to_string()),
        Some(&areas),
        "row-start",
    );
    assert_eq!(val, GridLineValue::Name("nonexistent".to_string()));

    // 没有 area map 时保留命名线，不能假设它是自动放置。
    let val = resolve_named_area(&GridLineValue::Name("header".to_string()), None, "row-start");
    assert_eq!(val, GridLineValue::Name("header".to_string()));

    // 非 Name 值不变
    let val = resolve_named_area(&GridLineValue::Line { line: 2, name: None }, Some(&areas), "row-start");
    assert_eq!(val, GridLineValue::Line { line: 2, name: None });
}

// ── float/clear 转换测试 ──

/// 测试 float: none 不触发浮动。
#[test]
fn test_convert_float_none() {
    assert!(!convert_float(&FloatValue::None));
}

/// 测试 float: left 触发浮动。
#[test]
fn test_convert_float_left() {
    assert!(convert_float(&FloatValue::Left));
}

/// 测试 float: right 触发浮动。
#[test]
fn test_convert_float_right() {
    assert!(convert_float(&FloatValue::Right));
}

/// 测试 float: inline-start 触发浮动。
#[test]
fn test_convert_float_inline_start() {
    assert!(convert_float(&FloatValue::InlineStart));
}

/// 测试 float: inline-end 触发浮动。
#[test]
fn test_convert_float_inline_end() {
    assert!(convert_float(&FloatValue::InlineEnd));
}

/// 测试 clear: none 不触发清除浮动。
#[test]
fn test_convert_clear_none() {
    assert!(!convert_clear(&ClearValue::None));
}

/// 测试 clear: left 触发清除浮动。
#[test]
fn test_convert_clear_left() {
    assert!(convert_clear(&ClearValue::Left));
}

/// 测试 clear: right 触发清除浮动。
#[test]
fn test_convert_clear_right() {
    assert!(convert_clear(&ClearValue::Right));
}

/// 测试 clear: both 触发清除浮动。
#[test]
fn test_convert_clear_both() {
    assert!(convert_clear(&ClearValue::Both));
}

/// 测试 clear: inline-start 触发清除浮动。
#[test]
fn test_convert_clear_inline_start() {
    assert!(convert_clear(&ClearValue::InlineStart));
}

/// 测试 clear: inline-end 触发清除浮动。
#[test]
fn test_convert_clear_inline_end() {
    assert!(convert_clear(&ClearValue::InlineEnd));
}

/// 测试 ComputedStyle 中 float/clear 默认值为 None。
#[test]
fn test_default_float_clear_in_computed_style() {
    let style = ComputedStyle::default();
    assert_eq!(style.float, FloatValue::None);
    assert_eq!(style.clear, ClearValue::None);
    assert!(!convert_float(&style.float));
    assert!(!convert_clear(&style.clear));
}

// ── 新增补充测试 ──

/// 测试 grid area name resolution — resolve_grid_placement 将 Name 解析为 Line。
///
/// 当 grid-template-areas 定义了 "nav" 区域时，
/// 子元素设置 grid-area: "nav" 应被解析为具体的行号和列号。
#[test]
fn test_grid_area_name_resolution() {
    use zero_style_system::GridLineValue;

    let areas = parse_grid_template_areas("\"header header\" \"nav main\" \"footer footer\"");

    // nav 区域应为 (2, 3, 1, 2) — row 2-3, col 1-2
    assert_eq!(areas.get("nav"), Some(&(2, 3, 1, 2)));

    // 创建一个 ComputedStyle 并验证 resolve_grid_placement
    let mut style = ComputedStyle::default();
    style.grid_row_start = GridLineValue::Name("nav".to_string());
    style.grid_row_end = GridLineValue::Name("nav".to_string());
    style.grid_column_start = GridLineValue::Name("nav".to_string());
    style.grid_column_end = GridLineValue::Name("nav".to_string());

    let (rs, re, cs, ce) = resolve_grid_placement(&style, Some(&areas));
    assert_eq!(rs, GridLineValue::Line { line: 2, name: None }, "row-start should be 2");
    assert_eq!(re, GridLineValue::Line { line: 3, name: None }, "row-end should be 3");
    assert_eq!(cs, GridLineValue::Line { line: 1, name: None }, "col-start should be 1");
    assert_eq!(ce, GridLineValue::Line { line: 2, name: None }, "col-end should be 2");
}

/// 测试 minmax() 中 auto 作为最小值和最大值。
#[test]
fn test_minmax_with_auto() {
    // minmax(auto, 1fr) — min=auto, max=1fr
    let tracks = parse_grid_tracks(&Some("minmax(auto, 1fr)".to_string()));
    assert_eq!(tracks.len(), 1, "应产生 1 个轨道");

    // minmax(50px, auto) — min=50px, max=auto
    let tracks = parse_grid_tracks(&Some("minmax(50px, auto)".to_string()));
    assert_eq!(tracks.len(), 1, "应产生 1 个轨道");

    // 混合使用：minmax(auto, 1fr) minmax(100px, auto)
    let tracks = parse_grid_tracks(&Some("minmax(auto, 1fr) minmax(100px, auto)".to_string()));
    assert_eq!(tracks.len(), 2, "应产生 2 个轨道");
}

/// 测试复杂的 grid-template-areas 模式。
///
/// 3x3 区域布局：
///   "header header header"
///   "nav    main   aside"
///   "footer footer footer"
/// 验证每个区域的坐标范围正确。
#[test]
fn test_complex_grid_template_areas_pattern() {
    let areas = parse_grid_template_areas("\"header header header\" \"nav main aside\" \"footer footer footer\"");

    assert_eq!(areas.len(), 5, "应有 5 个区域");

    // header: row 1-2, col 1-4（跨 3 列）
    assert_eq!(areas.get("header"), Some(&(1, 2, 1, 4)));

    // nav: row 2-3, col 1-2
    assert_eq!(areas.get("nav"), Some(&(2, 3, 1, 2)));

    // main: row 2-3, col 2-3
    assert_eq!(areas.get("main"), Some(&(2, 3, 2, 3)));

    // aside: row 2-3, col 3-4
    assert_eq!(areas.get("aside"), Some(&(2, 3, 3, 4)));

    // footer: row 3-4, col 1-4（跨 3 列）
    assert_eq!(areas.get("footer"), Some(&(3, 4, 1, 4)));
}

/// 测试 aspect-ratio 在 taffy Style 中的传递。
#[test]
fn test_aspect_ratio_in_taffy_style() {
    let mut style = ComputedStyle::default();
    style.width = LengthValue::Px(200.0);
    style.aspect_ratio = Some(1.5); // 宽/高比 = 1.5

    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.aspect_ratio, Some(1.5));
}

/// 测试 aspect-ratio 为 None 时 taffy Style 中也为 None。
#[test]
fn test_aspect_ratio_none_in_taffy_style() {
    let style = ComputedStyle::default();
    assert_eq!(style.aspect_ratio, None);

    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.aspect_ratio, None);
}

/// 测试 float 元素在 flex 容器中的转换 — float 在 flex 上下文中应仍返回 true。
#[test]
fn test_float_in_mixed_layout_context() {
    // float: left
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Flex;
    style.float = FloatValue::Left;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);

    // taffy 中 float 不影响 flex 容器本身
    assert_eq!(taffy_style.display, taffy::style::Display::Flex);

    // 但 convert_float 应返回 true
    assert!(convert_float(&FloatValue::Left));

    // clear: both 也应返回 true
    assert!(convert_clear(&ClearValue::Both));
}

/// 测试 repeat(auto-fill, minmax(auto, 1fr)) 解析。
///
/// min 侧为 auto，max 侧为 1fr，验证解析不 panic 且生成 Repeat 变体。
#[test]
fn test_parse_repeat_auto_fill_minmax_auto() {
    use taffy::style::RepetitionCount;

    let tracks = parse_grid_tracks(&Some("repeat(auto-fill, minmax(auto, 1fr))".to_string()));
    assert_eq!(tracks.len(), 1);
    assert!(
        matches!(
            &tracks[0],
            taffy::style::GridTemplateComponent::Repeat(rep) if rep.count == RepetitionCount::AutoFill
        ),
        "auto-fill + minmax(auto, 1fr) 应生成 Repeat 变体"
    );
}

/// 测试 grid-auto-rows 使用固定值和 fr 单位。
#[test]
fn test_grid_auto_rows_with_various_values() {
    let mut style = ComputedStyle::default();
    style.grid_auto_rows = Some("50px auto".to_string());
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.grid_auto_rows.len(), 2);

    // 单值
    style.grid_auto_rows = Some("100px".to_string());
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.grid_auto_rows.len(), 1);

    // fr 单位
    style.grid_auto_rows = Some("1fr".to_string());
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.grid_auto_rows.len(), 1);
}

// -- 边界条件测试 --

/// 测试 aspect-ratio auto 不设置值
#[test]
fn test_aspect_ratio_auto_conversion() {
    // aspect_ratio 为 None（Auto）时，taffy style 中应为 None
    let style = ComputedStyle::default();
    assert_eq!(style.aspect_ratio, None);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.aspect_ratio, None, "auto aspect-ratio 应转换为 None");
}

/// 测试 grid-auto-flow dense 转换
#[test]
fn test_grid_auto_flow_dense_conversion() {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Grid;

    // RowDense
    style.grid_auto_flow = GridAutoFlowValue::RowDense;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.grid_auto_flow, taffy::style::GridAutoFlow::RowDense);

    // ColumnDense
    style.grid_auto_flow = GridAutoFlowValue::ColumnDense;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.grid_auto_flow, taffy::style::GridAutoFlow::ColumnDense);
}

/// 测试多个 inset 同时设置
#[test]
fn test_all_four_inset_values() {
    // top/right/bottom/left 全部设置，验证全部转换
    let mut style = ComputedStyle::default();
    style.position = PositionValue::Absolute;
    style.top = LengthValue::Px(10.0);
    style.right = LengthValue::Px(20.0);
    style.bottom = LengthValue::Px(30.0);
    style.left = LengthValue::Px(40.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.inset.top, taffy::style::LengthPercentageAuto::length(10.0));
    assert_eq!(
        taffy_style.inset.right,
        taffy::style::LengthPercentageAuto::length(20.0)
    );
    assert_eq!(
        taffy_style.inset.bottom,
        taffy::style::LengthPercentageAuto::length(30.0)
    );
    assert_eq!(taffy_style.inset.left, taffy::style::LengthPercentageAuto::length(40.0));
}

/// 测试 flex-basis: 0 转换
#[test]
fn test_flex_basis_zero() {
    // flex-basis: 0px 应转换为 Length(0.0)
    let mut style = ComputedStyle::default();
    style.flex_basis = FlexBasisValue::Length(LengthValue::Px(0.0));
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.flex_basis, taffy::style::Dimension::length(0.0));
}

/// 测试 percentage 宽高转换
#[test]
fn test_percentage_size_conversion() {
    // width: 50% 应转换为 Percent(0.5)
    let mut style = ComputedStyle::default();
    style.width = LengthValue::Percentage(50.0);
    style.height = LengthValue::Percentage(75.0);
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.size.width, taffy::style::Dimension::percent(0.5));
    assert_eq!(taffy_style.size.height, taffy::style::Dimension::percent(0.75));
}

// ── 边界条件测试（第二批）──

/// R3931（CSS2 §10.3.7）：direction 接线——converter 须把 computed direction 喂给
/// taffy（此前恒默认 Ltr，taffy abspos 定位的 rtl 分支从未生效）。
#[test]
fn test_direction_rtl_wired_to_taffy() {
    let mut style = ComputedStyle::default();
    style.direction = zero_style_system::DirectionValue::Rtl;
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.direction, taffy::style::Direction::Rtl);
}

/// R3931 对照：默认 direction 保持 Ltr。
#[test]
fn test_direction_default_ltr() {
    let style = ComputedStyle::default();
    let taffy_style = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(taffy_style.direction, taffy::style::Direction::Ltr);
}

/// R5038（css-grid-2 §7.2.3）：min-content/max-content 内容关键字轨道——bare 关键字映射
/// taffy Content 尺寸（k383⑪ 勘正：`min-content` ≡ minmax(min-content,
/// min-content)、`max-content` ≡ minmax(max-content, max-content)），repeat() 内与
/// minmax() 两侧同。此前声明在 style-system 校验即被拒绝整体丢弃（grid-aspect-ratio
/// 005/006 塌单列实证）。
#[test]
fn test_parse_grid_tracks_content_keywords() {
    let tracks = parse_grid_tracks(&Some("min-content max-content".to_string()));
    assert_eq!(tracks.len(), 2);
    if let taffy::style::GridTemplateComponent::Single(f) = &tracks[0] {
        assert_eq!(
            f.min_sizing_function(),
            taffy::style::MinTrackSizingFunction::MIN_CONTENT
        );
        assert_eq!(
            f.max_sizing_function(),
            taffy::style::MaxTrackSizingFunction::MIN_CONTENT
        );
    } else {
        panic!("min-content 应展开为单条 MinMax 轨道");
    }
    if let taffy::style::GridTemplateComponent::Single(f) = &tracks[1] {
        assert_eq!(
            f.min_sizing_function(),
            taffy::style::MinTrackSizingFunction::MAX_CONTENT
        );
        assert_eq!(
            f.max_sizing_function(),
            taffy::style::MaxTrackSizingFunction::MAX_CONTENT
        );
    } else {
        panic!("max-content 应展开为单条 MinMax 轨道");
    }
    let tracks = parse_grid_tracks(&Some("repeat(2, min-content)".to_string()));
    assert_eq!(tracks.len(), 2);
    let tracks = parse_grid_tracks(&Some("minmax(min-content, auto)".to_string()));
    assert_eq!(tracks.len(), 1);
}

/// k383⑪（css-grid-1 §7.2.1/§11.2）：裸 `min-content` 的 max 侧轨道函数＝MIN_CONTENT
/// （≡ minmax(min-content, min-content)）。曾误配 MAX_CONTENT，使 growth_limit 抬到
/// max-content 贡献（named-grid-lines sizing 双页残 F 根因）。三入口同映射钉死：
/// grid-template-* 顶层（parse_single_track_with_context）、repeat() 项
/// （parse_single_track_as_non_repeated）、grid-auto-* 入口
/// （parse_single_auto_track_with_context，⑫ 刀补内容关键字臂）。
/// https://www.w3.org/TR/css-grid-1/#track-sizes
#[test]
fn test_parse_grid_tracks_min_content_max_side_is_min_content() {
    // grid-template-* 顶层入口
    let tracks = parse_grid_tracks(&Some("min-content".to_string()));
    if let taffy::style::GridTemplateComponent::Single(f) = &tracks[0] {
        assert_eq!(
            f.min_sizing_function(),
            taffy::style::MinTrackSizingFunction::MIN_CONTENT
        );
        assert_eq!(
            f.max_sizing_function(),
            taffy::style::MaxTrackSizingFunction::MIN_CONTENT
        );
    } else {
        panic!("min-content 应展开为单条 MinMax 轨道");
    }
    // repeat() 项走同一映射
    let tracks = parse_grid_tracks(&Some("repeat(2, min-content)".to_string()));
    assert_eq!(tracks.len(), 2);
    for t in &tracks {
        if let taffy::style::GridTemplateComponent::Single(f) = t {
            assert_eq!(
                f.max_sizing_function(),
                taffy::style::MaxTrackSizingFunction::MIN_CONTENT
            );
        } else {
            panic!("repeat(min-content) 每项应为单条 MinMax 轨道");
        }
    }
}

/// k383⑫（css-grid-1 §7.2.1/§11.2）：grid-auto-* 裸内容关键字臂——`min-content`
/// ≡ minmax(min-content, min-content)、`max-content` ≡ minmax(max-content,
/// max-content)，与 grid-template-* 通道同映射。曾无臂落 AUTO 回退，隐式轨按
/// §12.8 stretch 吸收剩余空间（implicit-grids resolution 双页隐式列 990px vs
/// 期望 120px）。
/// https://www.w3.org/TR/css-grid-1/#track-sizes
#[test]
fn test_parse_grid_auto_tracks_content_keywords() {
    let tracks = parse_grid_auto_tracks(&Some("min-content max-content".to_string()));
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0].min, taffy::style::MinTrackSizingFunction::MIN_CONTENT);
    assert_eq!(tracks[0].max, taffy::style::MaxTrackSizingFunction::MIN_CONTENT);
    assert_eq!(tracks[1].min, taffy::style::MinTrackSizingFunction::MAX_CONTENT);
    assert_eq!(tracks[1].max, taffy::style::MaxTrackSizingFunction::MAX_CONTENT);
    // 大小写不敏感与既有 auto/fr 臂同口径
    let tracks = parse_grid_auto_tracks(&Some("MIN-CONTENT".to_string()));
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].min, taffy::style::MinTrackSizingFunction::MIN_CONTENT);
    assert_eq!(tracks[0].max, taffy::style::MaxTrackSizingFunction::MIN_CONTENT);
}

/// k383⑬（css-grid-1 §7.2.1 track 列表切分）：grid-auto-* 通道换用
/// tokenize_track_list——`minmax(30%, 100px)` 函数括号内空格不再被
/// split_whitespace 劈成两个 token 双落 AUTO 回退（implicit-grids
/// resolution / auto-flow-resolution 双页 gridAutoMinMax 形 5F 症状）。
/// https://www.w3.org/TR/css-grid-1/#auto-tracks
#[test]
fn test_parse_grid_auto_tracks_minmax_with_inner_space() {
    use taffy::style::{MaxTrackSizingFunction, MinTrackSizingFunction};

    // 曾劈成 ["minmax(30%,", "100px)"] 两 token：min/max 两侧均 AUTO 回退
    let tracks = parse_grid_auto_tracks(&Some("minmax(30%, 100px)".to_string()));
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].min, MinTrackSizingFunction::percent(0.3));
    assert_eq!(tracks[0].max, MaxTrackSizingFunction::length(100.0));

    // minmax 与裸关键字共存（implicit-grids resolution 行形）
    let tracks = parse_grid_auto_tracks(&Some("minmax(10em, 15px) auto".to_string()));
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0].min, MinTrackSizingFunction::length(160.0));
    assert_eq!(tracks[0].max, MaxTrackSizingFunction::length(15.0));
    assert_eq!(tracks[1], taffy::style::TrackSizingFunction::AUTO);

    // 两个 minmax 连排（auto-flow-resolution 列形）
    let tracks = parse_grid_auto_tracks(&Some("minmax(30%, 100px) minmax(10em, 15px)".to_string()));
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0].min, MinTrackSizingFunction::percent(0.3));
    assert_eq!(tracks[1].max, MaxTrackSizingFunction::length(15.0));

    // 无函数括号的裸 token 不回退：既有 auto/length/fr/percent 臂原形解析
    let tracks = parse_grid_auto_tracks(&Some("auto 100px 1fr 50%".to_string()));
    assert_eq!(tracks.len(), 4);
    assert_eq!(tracks[0], taffy::style::TrackSizingFunction::AUTO);
    assert_eq!(tracks[1].min, MinTrackSizingFunction::length(100.0));
    assert_eq!(tracks[2].max, MaxTrackSizingFunction::fr(1.0));
    assert_eq!(tracks[3].min, MinTrackSizingFunction::percent(0.5));
}

/// border-width 关键字不是 <track-breadth>（css-grid-2 §7.2）：共享 parse_length 把
/// thin/medium/thick 映射为 Px(1/3/5)，converter 的 length-percentage 入口须按消费方
/// grammar 拒绝，非法值与其它非法轨道值一致回退 auto（不得静默变成 1/3/5px 长度轨道）；
/// 声明级整体拒绝由 style-system 校验层负责（style 内轨道字符串的唯一生产者）。
#[test]
fn test_parse_grid_tracks_rejects_border_width_keywords() {
    use taffy::style::MinTrackSizingFunction;

    // length-percentage 入口直接拒绝三个 border-width 关键字
    assert_eq!(parse_length_percentage("medium", 16.0, 0.0, 0.0, None), None);
    assert_eq!(parse_length_percentage("thin", 16.0, 0.0, 0.0, None), None);
    assert_eq!(parse_length_percentage("thick", 16.0, 0.0, 0.0, None), None);
    // 合法值不受影响
    assert_eq!(
        parse_length_percentage("10px", 16.0, 0.0, 0.0, None),
        Some((10.0, false))
    );

    // minmax(thick, 1fr)：min 侧回退 auto，而非 5px 长度
    let track = parse_minmax("thick, 1fr");
    assert_eq!(track.min, MinTrackSizingFunction::auto());

    // 轨道列表：medium 回退 auto 轨道，不产出 3px 长度轨道
    let tracks = parse_grid_tracks(&Some("medium 1fr".to_string()));
    assert_eq!(tracks.len(), 2);
    if let taffy::style::GridTemplateComponent::Single(f) = &tracks[0] {
        assert_eq!(f.min_sizing_function(), MinTrackSizingFunction::auto());
    } else {
        panic!("medium 应回退为单条 auto 轨道");
    }
}
