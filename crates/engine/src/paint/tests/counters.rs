//! CSS 计数器渲染和 TransformPrimitive 单元测试。

use zero_css_parser::values::{CounterActionValue, LengthValue, TransformFunction, TransformValue};
use zero_render_foundation::geometry::Rect;
use zero_style_system::ComputedStyle;

use super::super::helpers::compute_transform_matrix;
use super::super::painter::Painter;

// ── update_counters 测试 ────────────────────────────────────────────

#[test]
fn test_counter_reset_sets_value() {
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.counter_reset = vec![CounterActionValue {
        name: "section".to_string(),
        value: Some(0),
        reversed: false,
    }];
    painter.update_counters(&style);
    assert_eq!(painter.get_counter("section"), Some(0));
}

#[test]
fn test_counter_reset_default_is_zero() {
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.counter_reset = vec![CounterActionValue {
        name: "item".to_string(),
        value: None, // 默认 0
        reversed: false,
    }];
    painter.update_counters(&style);
    assert_eq!(painter.get_counter("item"), Some(0));
}

#[test]
fn test_counter_reset_to_custom_value() {
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.counter_reset = vec![CounterActionValue {
        name: "chapter".to_string(),
        value: Some(5),
        reversed: false,
    }];
    painter.update_counters(&style);
    assert_eq!(painter.get_counter("chapter"), Some(5));
}

#[test]
fn test_counter_increment_adds_one() {
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.counter_increment = vec![CounterActionValue {
        name: "item".to_string(),
        value: None, // 默认 +1
        reversed: false,
    }];
    painter.update_counters(&style);
    assert_eq!(painter.get_counter("item"), Some(1));
}

#[test]
fn test_counter_increment_custom_value() {
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.counter_increment = vec![CounterActionValue {
        name: "step".to_string(),
        value: Some(5),
        reversed: false,
    }];
    painter.update_counters(&style);
    assert_eq!(painter.get_counter("step"), Some(5));
}

#[test]
fn test_counter_increment_accumulates() {
    let mut painter = Painter::new();

    for _ in 0..3 {
        let mut style = ComputedStyle::default();
        style.counter_increment = vec![CounterActionValue {
            name: "item".to_string(),
            value: None,
            reversed: false,
        }];
        painter.update_counters(&style);
    }
    assert_eq!(painter.get_counter("item"), Some(3));
}

#[test]
fn test_counter_set_overwrites() {
    let mut painter = Painter::new();

    // 先递增到 3
    let mut style = ComputedStyle::default();
    style.counter_increment = vec![CounterActionValue {
        name: "item".to_string(),
        value: Some(3),
        reversed: false,
    }];
    painter.update_counters(&style);
    assert_eq!(painter.get_counter("item"), Some(3));

    // counter-set 覆盖为 10
    let mut style2 = ComputedStyle::default();
    style2.counter_set = vec![CounterActionValue {
        name: "item".to_string(),
        value: Some(10),
        reversed: false,
    }];
    painter.update_counters(&style2);
    assert_eq!(painter.get_counter("item"), Some(10));
}

#[test]
fn test_counter_reset_then_increment() {
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.counter_reset = vec![CounterActionValue {
        name: "item".to_string(),
        value: Some(0),
        reversed: false,
    }];
    style.counter_increment = vec![CounterActionValue {
        name: "item".to_string(),
        value: None,
        reversed: false,
    }];
    painter.update_counters(&style);
    assert_eq!(painter.get_counter("item"), Some(1));
}

#[test]
fn test_counter_reset_clears_previous() {
    let mut painter = Painter::new();

    let mut style = ComputedStyle::default();
    style.counter_increment = vec![CounterActionValue {
        name: "section".to_string(),
        value: Some(5),
        reversed: false,
    }];
    painter.update_counters(&style);
    assert_eq!(painter.get_counter("section"), Some(5));

    let mut style2 = ComputedStyle::default();
    style2.counter_reset = vec![CounterActionValue {
        name: "section".to_string(),
        value: Some(0),
        reversed: false,
    }];
    painter.update_counters(&style2);
    assert_eq!(painter.get_counter("section"), Some(0));
}

#[test]
fn test_multiple_counters_independent() {
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.counter_increment = vec![
        CounterActionValue {
            name: "section".to_string(),
            value: None,
            reversed: false,
        },
        CounterActionValue {
            name: "figure".to_string(),
            value: Some(2),
            reversed: false,
        },
    ];
    painter.update_counters(&style);
    assert_eq!(painter.get_counter("section"), Some(1));
    assert_eq!(painter.get_counter("figure"), Some(2));
}

#[test]
fn test_counter_nonexistent_returns_none() {
    let painter = Painter::new();
    assert_eq!(painter.get_counter("nonexistent"), None);
}

#[test]
fn test_counter_negative_increment() {
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.counter_reset = vec![CounterActionValue {
        name: "count".to_string(),
        value: Some(10),
        reversed: false,
    }];
    style.counter_increment = vec![CounterActionValue {
        name: "count".to_string(),
        value: Some(-3),
        reversed: false,
    }];
    painter.update_counters(&style);
    assert_eq!(painter.get_counter("count"), Some(7));
}

#[test]
fn test_counter_processing_order_reset_set_increment() {
    let mut painter = Painter::new();

    // 先 setup: counter = 5
    let mut style = ComputedStyle::default();
    style.counter_increment = vec![CounterActionValue {
        name: "x".to_string(),
        value: Some(5),
        reversed: false,
    }];
    painter.update_counters(&style);
    assert_eq!(painter.get_counter("x"), Some(5));

    // 同一节点 reset + set + increment
    let mut style2 = ComputedStyle::default();
    style2.counter_reset = vec![CounterActionValue {
        name: "x".to_string(),
        value: Some(0),
        reversed: false,
    }];
    style2.counter_set = vec![CounterActionValue {
        name: "x".to_string(),
        value: Some(100),
        reversed: false,
    }];
    style2.counter_increment = vec![CounterActionValue {
        name: "x".to_string(),
        value: Some(1),
        reversed: false,
    }];
    painter.update_counters(&style2);
    // reset → 0, set → 100, increment → 101
    assert_eq!(painter.get_counter("x"), Some(101));
}

// ── TransformPrimitive 与 transform-origin 测试 ────────────────────

#[test]
fn test_transform_with_custom_origin_px() {
    let mut style = ComputedStyle::default();
    style.transform = TransformValue::List(vec![TransformFunction::Scale(2.0, None)]);
    style.transform_origin_x = LengthValue::Px(0.0);
    style.transform_origin_y = LengthValue::Px(0.0);
    let rect = Rect::new(50.0, 50.0, 100.0, 100.0);

    let tp = compute_transform_matrix(&style, &rect).expect("should generate transform");
    assert!((tp.origin_x - 50.0).abs() < 0.1);
    assert!((tp.origin_y - 50.0).abs() < 0.1);
    assert!((tp.a - 2.0).abs() < 0.01);
    assert!((tp.d - 2.0).abs() < 0.01);
}

#[test]
fn test_transform_matrix_rotate_scale() {
    let mut style = ComputedStyle::default();
    style.transform = TransformValue::List(vec![
        TransformFunction::Scale(2.0, None),
        TransformFunction::Rotate(90.0),
    ]);
    let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
    let tp = compute_transform_matrix(&style, &rect).expect("should generate transform");

    // Scale(2,2) * Rotate(90°) = [[0, -2], [2, 0]]
    assert!(tp.a.abs() < 0.01, "a should be ~0, got {}", tp.a);
    assert!((tp.b - 2.0).abs() < 0.01, "b should be ~2, got {}", tp.b);
    assert!((tp.c + 2.0).abs() < 0.01, "c should be ~-2, got {}", tp.c);
    assert!(tp.d.abs() < 0.01, "d should be ~0, got {}", tp.d);
}

#[test]
fn test_transform_matrix_skew() {
    let mut style = ComputedStyle::default();
    style.transform = TransformValue::List(vec![TransformFunction::Skew(45.0, Some(30.0))]);
    let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
    let tp = compute_transform_matrix(&style, &rect).expect("should generate transform");

    let tan30 = 30.0_f64.to_radians().tan() as f32;
    assert!((tp.a - 1.0).abs() < 0.01);
    assert!((tp.b - tan30).abs() < 0.01, "b should be tan(30°), got {}", tp.b);
    assert!((tp.c - 1.0).abs() < 0.01, "c should be tan(45°)=1, got {}", tp.c);
    assert!((tp.d - 1.0).abs() < 0.01);
}

/// R2294：translate(%) 相对元素 border-box 求值（centering pattern translate(-50%,-50%)）。
#[test]
fn test_transform_matrix_translate_percent() {
    let mut style = ComputedStyle::default();
    style.transform = TransformValue::List(vec![TransformFunction::TranslateMixed(-50.0, true, -50.0, true)]);
    style.transform_origin_x = LengthValue::Px(0.0);
    style.transform_origin_y = LengthValue::Px(0.0);
    // 100×100 box：-50% 应解析为 -50px（width/height 的 50%）。
    let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
    let tp = compute_transform_matrix(&style, &rect).expect("percent translate should yield a transform");
    assert!((tp.a - 1.0).abs() < 0.01);
    assert!((tp.d - 1.0).abs() < 0.01);
    assert!(
        (tp.tx + 50.0).abs() < 0.01,
        "tx should be -50 (50% of 100), got {}",
        tp.tx
    );
    assert!(
        (tp.ty + 50.0).abs() < 0.01,
        "ty should be -50 (50% of 100), got {}",
        tp.ty
    );

    // 非 1:1 box：tx 按 width、ty 按 height 独立解析。
    let rect2 = Rect::new(0.0, 0.0, 200.0, 50.0);
    let tp2 = compute_transform_matrix(&style, &rect2).expect("should generate transform");
    assert!(
        (tp2.tx + 100.0).abs() < 0.01,
        "tx should be -100 (50% of 200), got {}",
        tp2.tx
    );
    assert!(
        (tp2.ty + 25.0).abs() < 0.01,
        "ty should be -25 (50% of 50), got {}",
        tp2.ty
    );
}

// ── R3911：::marker letter-spacing ──────────────────────────────────

/// ::marker 支持 letter-spacing（css-pseudo-4 #content-properties）：显式
/// `::marker { letter-spacing }` 或继承自 li 的间距须应用到 marker 字形推进。
/// driving: WPT marker-letter-spacing（显式+继承臂，25px Ahem 间隔）。
#[test]
fn r3911_marker_letter_spacing_applied_to_glyph_advance() {
    use zero_css_parser::values::ListStyleTypeValue;

    let mut doc = zero_dom::Document::new();
    let root = doc.root();
    let ol = doc.create_element("ol");
    let nid = doc.create_element("li");
    let _ = doc.append_child(root, ol);
    let _ = doc.append_child(ol, nid);
    let layout = super::visual::make_box(Some(nid), 0.0, 0.0, 100.0, 40.0);

    let mut style = ComputedStyle::default();
    style.list_style_type = ListStyleTypeValue::Decimal;
    style.font_size = LengthValue::Px(25.0);
    // ::marker 伪样式携带 25px letter-spacing（模拟 ::marker { letter-spacing: 25px }）。
    let mut marker = ComputedStyle::default();
    marker.font_size = LengthValue::Px(25.0);
    marker.letter_spacing = LengthValue::Px(25.0);
    style.marker_pseudo = Some(Box::new(marker));

    let mut styles = std::collections::HashMap::new();
    styles.insert(nid, style);
    let mut painter = Painter::new();
    painter.paint(&layout, &styles, Some(&doc));

    // "1." 两字形：x2 − x1 = 字宽 + 25px 间距。
    let mut glyph_xs: Vec<f32> = painter.primitives().glyphs.iter().map(|g| g.x).collect();
    glyph_xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert!(
        glyph_xs.len() >= 2,
        "decimal marker should emit ≥2 glyphs, got {glyph_xs:?}"
    );
    let advance = glyph_xs[1] - glyph_xs[0];
    assert!(
        advance > 30.0,
        "glyph advance must include the 25px letter-spacing (measure ~13-15px + 25 = ~40), got {advance}"
    );
}

/// ::marker 无 letter-spacing（默认 0）时 marker 字形推进不含额外间距（回归守卫）。
#[test]
fn r3911_marker_letter_spacing_zero_no_extra_advance() {
    use zero_css_parser::values::ListStyleTypeValue;

    let mut doc = zero_dom::Document::new();
    let root = doc.root();
    let ol = doc.create_element("ol");
    let nid = doc.create_element("li");
    let _ = doc.append_child(root, ol);
    let _ = doc.append_child(ol, nid);
    let layout = super::visual::make_box(Some(nid), 0.0, 0.0, 100.0, 40.0);

    let mut style = ComputedStyle::default();
    style.list_style_type = ListStyleTypeValue::Decimal;
    style.font_size = LengthValue::Px(25.0);
    let mut styles = std::collections::HashMap::new();
    styles.insert(nid, style);
    let mut painter = Painter::new();
    painter.paint(&layout, &styles, Some(&doc));

    let mut glyph_xs: Vec<f32> = painter.primitives().glyphs.iter().map(|g| g.x).collect();
    glyph_xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert!(glyph_xs.len() >= 2);
    let advance = glyph_xs[1] - glyph_xs[0];
    assert!(
        advance < 25.0,
        "no letter-spacing → advance = bare glyph width (~13-15px), got {advance}"
    );
}

// ── R5111：inside marker content-box 原点 ────────────────────────────

/// inside marker x 须起于 content-box 原点（border + padding 之后，CSS Lists 3
/// §list-style-position：marker 为首行第一个 inline）。旧实现缺 padding_left：
/// 带 padding-left 的 li marker 停在边框内缘（WPT list-style-position-023/024
/// 的 3em 缩进域）。
#[test]
fn r5111_inside_marker_x_starts_at_content_origin() {
    use zero_css_parser::values::{LengthValue, ListStylePositionValue, ListStyleTypeValue};

    let mut doc = zero_dom::Document::new();
    let root = doc.root();
    let ol = doc.create_element("ol");
    let nid = doc.create_element("li");
    let _ = doc.append_child(root, ol);
    let _ = doc.append_child(ol, nid);
    // li 位于 (0,0)，border 4px + padding-left 48px → content 原点 x=52。
    let mut layout = super::visual::make_box(Some(nid), 0.0, 0.0, 200.0, 40.0);
    layout.border_left = 4.0;
    layout.padding_left = 48.0;

    let mut style = ComputedStyle::default();
    style.list_style_type = ListStyleTypeValue::Decimal;
    style.list_style_position = ListStylePositionValue::Inside;
    style.font_size = LengthValue::Px(16.0);

    let mut styles = std::collections::HashMap::new();
    styles.insert(nid, style);
    let mut painter = Painter::new();
    painter.paint(&layout, &styles, Some(&doc));

    let mut glyph_xs: Vec<f32> = painter.primitives().glyphs.iter().map(|g| g.x).collect();
    glyph_xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert!(
        glyph_xs.len() >= 2,
        "decimal marker should emit ≥2 glyphs, got {glyph_xs:?}"
    );
    // marker 首字形 x = content 原点 52（含 padding），不得停在边框内缘 4。
    assert!(
        (glyph_xs[0] - 52.0).abs() < 1.0,
        "inside marker must start at content origin 52 (border 4 + padding 48), got {}",
        glyph_xs[0]
    );
}
