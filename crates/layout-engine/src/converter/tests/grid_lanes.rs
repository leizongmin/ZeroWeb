//! CSS Grid Lanes（css-grid-3）转换与布局回归测试。

use super::super::*;

fn lanes_container(columns: Option<&str>, rows: Option<&str>) -> ComputedStyle {
    let mut style = ComputedStyle::default();
    style.display = DisplayValue::Grid;
    style.display_lanes_canonical = Some("grid-lanes".into());
    style.grid_template_columns = columns.map(str::to_string);
    style.grid_template_rows = rows.map(str::to_string);
    style
}

fn sized_child(width: Option<f64>, height: Option<f64>) -> ComputedStyle {
    let mut style = ComputedStyle::default();
    style.width = width.map(LengthValue::Px).unwrap_or(LengthValue::Auto);
    style.height = height.map(LengthValue::Px).unwrap_or(LengthValue::Auto);
    style
}

fn layout_lanes(container: &ComputedStyle, children: &[ComputedStyle]) -> (taffy::TaffyTree<()>, Vec<taffy::NodeId>) {
    let width = match container.width {
        LengthValue::Px(v) => v as f32,
        _ => 1000.0,
    };
    let height = match container.height {
        LengthValue::Px(v) => v as f32,
        _ => 1000.0,
    };
    let mut taffy: taffy::TaffyTree<()> = taffy::TaffyTree::new();
    let child_ids: Vec<_> = children
        .iter()
        .map(|style| {
            taffy
                .new_leaf(computed_style_to_taffy(style, None, width, height))
                .unwrap()
        })
        .collect();
    let root = taffy
        .new_with_children(computed_style_to_taffy(container, None, width, height), &child_ids)
        .unwrap();
    taffy
        .compute_layout(
            root,
            taffy::geometry::Size {
                width: taffy::style::AvailableSpace::Definite(width),
                height: taffy::style::AvailableSpace::MaxContent,
            },
        )
        .unwrap();
    (taffy, child_ids)
}

fn child_rect(taffy: &taffy::TaffyTree<()>, child_ids: &[taffy::NodeId], index: usize) -> (f32, f32, f32, f32) {
    let layout = taffy.layout(child_ids[index]).unwrap();
    (
        layout.location.x,
        layout.location.y,
        layout.size.width,
        layout.size.height,
    )
}

#[test]
fn converter_maps_grid_lanes_direction_pack_and_tolerance() {
    let mut style = lanes_container(Some("100px 100px"), None);
    style.grid_lanes_direction = Some("row track-reverse fill-reverse".to_string());
    style.grid_lanes_pack = Some("dense".to_string());
    style.fit_tolerance = Some("4px".to_string());
    style.flow_tolerance = Some("10%".to_string());
    let converted = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert!(converted.grid_is_lanes);
    assert_eq!(converted.grid_lanes_axis, taffy::style::GridLanesAxis::Row);
    assert!(converted.grid_lanes_track_reverse);
    assert!(converted.grid_lanes_fill_reverse);
    assert!(converted.grid_lanes_dense);
    assert!(matches!(
        converted.grid_lanes_tolerance,
        taffy::style::GridLanesTolerance::Percent(p) if (p - 0.1).abs() < 1e-6
    ));

    style.flow_tolerance = None;
    style.fit_tolerance = Some("normal".to_string());
    style.font_size = LengthValue::Px(20.0);
    let converted = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(
        converted.grid_lanes_tolerance,
        taffy::style::GridLanesTolerance::Px(20.0)
    );

    style.fit_tolerance = Some("infinite".to_string());
    let converted = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(
        converted.grid_lanes_tolerance,
        taffy::style::GridLanesTolerance::Infinite
    );

    style.fit_tolerance = Some("2rem".to_string());
    let converted = computed_style_to_taffy(&style, None, 800.0, 600.0);
    assert_eq!(
        converted.grid_lanes_tolerance,
        taffy::style::GridLanesTolerance::Px(32.0)
    );
}

#[test]
fn column_lanes_place_items_in_shortest_lane() {
    let mut container = lanes_container(Some("100px 100px"), None);
    container.width = LengthValue::Px(200.0);
    let children = [
        sized_child(None, Some(50.0)),
        sized_child(None, Some(100.0)),
        sized_child(None, Some(30.0)),
        sized_child(None, Some(80.0)),
    ];
    let (taffy, child_ids) = layout_lanes(&container, &children);
    // 轨道 0 高 50+30+80=160，轨道 1 高 100；第 3 项回到较短轨道 0 的 y=50。
    assert_eq!(child_rect(&taffy, &child_ids, 0), (0.0, 0.0, 100.0, 50.0));
    assert_eq!(child_rect(&taffy, &child_ids, 1), (100.0, 0.0, 100.0, 100.0));
    assert_eq!(child_rect(&taffy, &child_ids, 2), (0.0, 50.0, 100.0, 30.0));
    assert_eq!(child_rect(&taffy, &child_ids, 3), (0.0, 80.0, 100.0, 80.0));
}

#[test]
fn row_lanes_place_items_horizontally_within_shortest_row() {
    let mut container = lanes_container(None, Some("50px 50px"));
    container.grid_lanes_direction = Some("row".to_string());
    container.height = LengthValue::Px(100.0);
    let children = [
        sized_child(Some(60.0), None),
        sized_child(Some(100.0), None),
        sized_child(Some(30.0), None),
        sized_child(Some(80.0), None),
    ];
    let (taffy, child_ids) = layout_lanes(&container, &children);
    assert_eq!(child_rect(&taffy, &child_ids, 0), (0.0, 0.0, 60.0, 50.0));
    assert_eq!(child_rect(&taffy, &child_ids, 1), (0.0, 50.0, 100.0, 50.0));
    assert_eq!(child_rect(&taffy, &child_ids, 2), (60.0, 0.0, 30.0, 50.0));
    // 默认 flow-tolerance=1em 下，两行尾端 90/100 均在容差带内；游标顺序选行 1。
    assert_eq!(child_rect(&taffy, &child_ids, 3), (100.0, 50.0, 80.0, 50.0));
}

#[test]
fn column_track_reverse_reverses_visual_track_order_only() {
    let mut container = lanes_container(Some("50px 50px 50px"), None);
    container.grid_lanes_direction = Some("column track-reverse".to_string());
    container.fit_tolerance = Some("0px".to_string());
    let children = [
        sized_child(None, Some(40.0)),
        sized_child(None, Some(20.0)),
        sized_child(None, Some(30.0)),
        sized_child(None, Some(60.0)),
        sized_child(None, Some(30.0)),
    ];
    let (taffy, child_ids) = layout_lanes(&container, &children);
    assert_eq!(child_rect(&taffy, &child_ids, 0), (100.0, 0.0, 50.0, 40.0));
    assert_eq!(child_rect(&taffy, &child_ids, 1), (50.0, 0.0, 50.0, 20.0));
    assert_eq!(child_rect(&taffy, &child_ids, 2), (0.0, 0.0, 50.0, 30.0));
    assert_eq!(child_rect(&taffy, &child_ids, 3), (50.0, 20.0, 50.0, 60.0));
    assert_eq!(child_rect(&taffy, &child_ids, 4), (0.0, 30.0, 50.0, 30.0));
}

#[test]
fn row_fill_reverse_flips_items_along_stacking_axis() {
    let mut container = lanes_container(None, Some("50px 50px 50px"));
    container.grid_lanes_direction = Some("row fill-reverse".to_string());
    container.width = LengthValue::Px(80.0);
    container.fit_tolerance = Some("0px".to_string());
    let children = [
        sized_child(Some(40.0), None),
        sized_child(Some(20.0), None),
        sized_child(Some(30.0), None),
        sized_child(Some(60.0), None),
        sized_child(Some(30.0), None),
    ];
    let (taffy, child_ids) = layout_lanes(&container, &children);
    assert_eq!(child_rect(&taffy, &child_ids, 0), (40.0, 0.0, 40.0, 50.0));
    assert_eq!(child_rect(&taffy, &child_ids, 1), (60.0, 50.0, 20.0, 50.0));
    assert_eq!(child_rect(&taffy, &child_ids, 2), (50.0, 100.0, 30.0, 50.0));
    assert_eq!(child_rect(&taffy, &child_ids, 3), (0.0, 50.0, 60.0, 50.0));
    assert_eq!(child_rect(&taffy, &child_ids, 4), (20.0, 100.0, 30.0, 50.0));
}

#[test]
fn column_fill_reverse_places_items_from_stack_end() {
    let mut container = lanes_container(Some("50px 50px 50px"), None);
    container.grid_lanes_direction = Some("column fill-reverse".to_string());
    container.fit_tolerance = Some("0px".to_string());
    let children = [
        sized_child(None, Some(40.0)),
        sized_child(None, Some(20.0)),
        sized_child(None, Some(30.0)),
        sized_child(None, Some(60.0)),
        sized_child(None, Some(30.0)),
    ];
    let (taffy, child_ids) = layout_lanes(&container, &children);
    let rects: Vec<_> = (0..children.len()).map(|i| child_rect(&taffy, &child_ids, i)).collect();
    assert_eq!(
        rects,
        vec![
            (0.0, 40.0, 50.0, 40.0),
            (50.0, 60.0, 50.0, 20.0),
            (100.0, 50.0, 50.0, 30.0),
            (50.0, 0.0, 50.0, 60.0),
            (100.0, 20.0, 50.0, 30.0),
        ]
    );
}
