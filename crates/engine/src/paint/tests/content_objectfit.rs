//! CSS `content` 属性渲染和 `object-fit` 渲染单元测试。

use zero_css_parser::values::{ColorValue, CounterActionValue, LengthValue};
use zero_dom::Document;
use zero_layout_engine::LayoutBox;
use zero_layout_engine::types::OverflowClip;
use zero_render_foundation::geometry::Rect;
use zero_style_system::{
    ComputedStyle, ContentComputedValue, DirectionValue, ObjectFitComputedValue, WritingModeValue,
};

use super::super::painter::Painter;
use crate::paint::image_resource_key;

/// 辅助函数：创建简单 LayoutBox。
fn make_box(width: f32, height: f32) -> LayoutBox {
    LayoutBox {
        node_id: None,
        x: 0.0,
        y: 0.0,
        width,
        height,
        content_x: 0.0,
        content_y: 0.0,
        content_width: width,
        content_height: height,
        border_top: 0.0,
        border_right: 0.0,
        border_bottom: 0.0,
        border_left: 0.0,
        padding_top: 0.0,
        padding_right: 0.0,
        padding_bottom: 0.0,
        padding_left: 0.0,
        margin_top: 0.0,
        margin_right: 0.0,
        margin_bottom: 0.0,
        margin_left: 0.0,
        children: vec![],
        is_absolute: false,
        is_fixed: false,
        is_sticky: false,
        clear: zero_layout_engine::ClearValue::None,
        z_index: 0,
        float: zero_css_parser::values::FloatValue::None,
        overflow_x: OverflowClip::Visible,
        overflow_y: OverflowClip::Visible,
        ..Default::default()
    }
}

// ── CSS content 属性渲染测试 ──────────────────────────────────────────

#[test]
fn test_paint_content_string_generates_glyphs() {
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.content = ContentComputedValue::String("Hello".to_string());
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);

    let box_node = make_box(200.0, 20.0);
    let glyphs_before = painter.primitives().glyphs.len();
    painter.paint_content(&box_node, 0.0, 0.0, &style);

    // 应该生成 5 个 glyph（"Hello"）
    assert_eq!(painter.primitives().glyphs.len(), glyphs_before + 5);
}

#[test]
fn test_paint_content_normal_generates_nothing() {
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.content = ContentComputedValue::Normal;

    let box_node = make_box(200.0, 20.0);
    let glyphs_before = painter.primitives().glyphs.len();
    painter.paint_content(&box_node, 0.0, 0.0, &style);

    assert_eq!(painter.primitives().glyphs.len(), glyphs_before);
}

#[test]
fn test_paint_content_none_generates_nothing() {
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.content = ContentComputedValue::None;

    let box_node = make_box(200.0, 20.0);
    let glyphs_before = painter.primitives().glyphs.len();
    painter.paint_content(&box_node, 0.0, 0.0, &style);

    assert_eq!(painter.primitives().glyphs.len(), glyphs_before);
}

#[test]
fn test_paint_content_counter_decimal() {
    let mut painter = Painter::new();
    painter.counters.insert("section".to_string(), vec![42]);

    let mut style = ComputedStyle::default();
    style.content = ContentComputedValue::Counter {
        name: "section".to_string(),
        style: None,
    };
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);

    let box_node = make_box(200.0, 20.0);
    let glyphs_before = painter.primitives().glyphs.len();
    painter.paint_content(&box_node, 0.0, 0.0, &style);

    // "42" = 2 个 glyph
    assert_eq!(painter.primitives().glyphs.len(), glyphs_before + 2);
}

#[test]
fn test_paint_content_counter_missing_uses_zero() {
    let mut painter = Painter::new();

    let mut style = ComputedStyle::default();
    style.content = ContentComputedValue::Counter {
        name: "nonexistent".to_string(),
        style: None,
    };
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);

    let box_node = make_box(200.0, 20.0);
    let glyphs_before = painter.primitives().glyphs.len();
    painter.paint_content(&box_node, 0.0, 0.0, &style);

    // "0" = 1 个 glyph
    assert_eq!(painter.primitives().glyphs.len(), glyphs_before + 1);
}

#[test]
fn test_paint_content_counter_lower_alpha() {
    let mut painter = Painter::new();
    painter.counters.insert("item".to_string(), vec![3]);

    let mut style = ComputedStyle::default();
    style.content = ContentComputedValue::Counter {
        name: "item".to_string(),
        style: Some("lower-alpha".to_string()),
    };
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);

    let box_node = make_box(200.0, 20.0);
    let glyphs_before = painter.primitives().glyphs.len();
    painter.paint_content(&box_node, 0.0, 0.0, &style);

    // "c" (3rd letter) = 1 个 glyph
    assert_eq!(painter.primitives().glyphs.len(), glyphs_before + 1);
    assert_eq!(painter.primitives().glyphs[glyphs_before].glyph_id, 'c' as u32);
}

#[test]
fn test_paint_content_counter_upper_roman() {
    let mut painter = Painter::new();
    painter.counters.insert("chapter".to_string(), vec![4]);

    let mut style = ComputedStyle::default();
    style.content = ContentComputedValue::Counter {
        name: "chapter".to_string(),
        style: Some("upper-roman".to_string()),
    };
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);

    let box_node = make_box(200.0, 20.0);
    let glyphs_before = painter.primitives().glyphs.len();
    painter.paint_content(&box_node, 0.0, 0.0, &style);

    // "IV" = 2 个 glyph
    assert_eq!(painter.primitives().glyphs.len(), glyphs_before + 2);
    assert_eq!(painter.primitives().glyphs[glyphs_before].glyph_id, 'I' as u32);
    assert_eq!(painter.primitives().glyphs[glyphs_before + 1].glyph_id, 'V' as u32);
}

#[test]
fn test_paint_content_counter_disclosure_closed_tracks_direction_and_writing_mode() {
    let cases = [
        (WritingModeValue::HorizontalTb, DirectionValue::Ltr, '▸'),
        (WritingModeValue::HorizontalTb, DirectionValue::Rtl, '◂'),
        (WritingModeValue::VerticalLr, DirectionValue::Ltr, '▾'),
        (WritingModeValue::VerticalLr, DirectionValue::Rtl, '▴'),
        (WritingModeValue::VerticalRl, DirectionValue::Ltr, '▾'),
        (WritingModeValue::VerticalRl, DirectionValue::Rtl, '▴'),
    ];

    for (writing_mode, direction, expected) in cases {
        let mut painter = Painter::new();
        painter.counters.insert("item".to_string(), vec![1]);

        let mut style = ComputedStyle::default();
        style.content = ContentComputedValue::Counter {
            name: "item".to_string(),
            style: Some("disclosure-closed".to_string()),
        };
        style.font_size = LengthValue::Px(16.0);
        style.color = ColorValue::Rgba(0, 0, 0, 255);
        style.writing_mode = writing_mode;
        style.direction = direction;

        let box_node = make_box(200.0, 20.0);
        painter.paint_content(&box_node, 0.0, 0.0, &style);

        assert_eq!(painter.primitives().glyphs.len(), 1);
        assert_eq!(painter.primitives().glyphs[0].glyph_id, expected as u32);
    }
}

#[test]
fn test_paint_content_counter_disclosure_open_tracks_writing_mode() {
    let cases = [
        (WritingModeValue::HorizontalTb, '▾'),
        (WritingModeValue::VerticalLr, '▸'),
        (WritingModeValue::VerticalRl, '◂'),
    ];

    for (writing_mode, expected) in cases {
        let mut painter = Painter::new();
        painter.counters.insert("item".to_string(), vec![1]);

        let mut style = ComputedStyle::default();
        style.content = ContentComputedValue::Counter {
            name: "item".to_string(),
            style: Some("disclosure-open".to_string()),
        };
        style.font_size = LengthValue::Px(16.0);
        style.color = ColorValue::Rgba(0, 0, 0, 255);
        style.writing_mode = writing_mode;

        let box_node = make_box(200.0, 20.0);
        painter.paint_content(&box_node, 0.0, 0.0, &style);

        assert_eq!(painter.primitives().glyphs.len(), 1);
        assert_eq!(painter.primitives().glyphs[0].glyph_id, expected as u32);
    }
}

#[test]
fn test_paint_content_counter_custom_extends_disclosure_uses_registry() {
    let mut painter = Painter::new();
    painter.counters.insert("item".to_string(), vec![1]);
    painter.counter_styles.insert(
        "closed-ext".to_string(),
        zero_css_parser::ast::CounterStyleRule {
            name: "closed-ext".to_string(),
            system: zero_css_parser::ast::CounterSystem::Extends("disclosure-closed".to_string()),
            symbols: Vec::new(),
            additive_symbols: Vec::new(),
            prefix: String::new(),
            suffix: ". ".to_string(),
            fallback: "decimal".to_string(),
            range: None,
            negative: ("-".to_string(), String::new()),
            pad: None,
        },
    );

    let mut style = ComputedStyle::default();
    style.content = ContentComputedValue::Counter {
        name: "item".to_string(),
        style: Some("closed-ext".to_string()),
    };
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);
    style.writing_mode = WritingModeValue::HorizontalTb;
    style.direction = DirectionValue::Rtl;

    let box_node = make_box(200.0, 20.0);
    painter.paint_content(&box_node, 0.0, 0.0, &style);

    assert_eq!(painter.primitives().glyphs.len(), 1);
    assert_eq!(painter.primitives().glyphs[0].glyph_id, '◂' as u32);
}

#[test]
fn test_paint_content_empty_string_generates_nothing() {
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.content = ContentComputedValue::String(String::new());
    style.font_size = LengthValue::Px(16.0);

    let box_node = make_box(200.0, 20.0);
    let glyphs_before = painter.primitives().glyphs.len();
    painter.paint_content(&box_node, 0.0, 0.0, &style);

    assert_eq!(painter.primitives().glyphs.len(), glyphs_before);
}

#[test]
fn test_paint_content_current_color_generates_glyphs() {
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.content = ContentComputedValue::String("Test".to_string());
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::CurrentColor;

    let box_node = make_box(200.0, 20.0);
    let glyphs_before = painter.primitives().glyphs.len();
    painter.paint_content(&box_node, 0.0, 0.0, &style);

    // paint_content 使用 color_value_to_render 处理 CurrentColor（回退为黑色）
    // "Test" = 4 个 glyph
    assert_eq!(painter.primitives().glyphs.len(), glyphs_before + 4);
}

#[test]
fn test_paint_content_counter_lower_roman() {
    let mut painter = Painter::new();
    painter.counters.insert("appendix".to_string(), vec![9]);

    let mut style = ComputedStyle::default();
    style.content = ContentComputedValue::Counter {
        name: "appendix".to_string(),
        style: Some("lower-roman".to_string()),
    };
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);

    let box_node = make_box(200.0, 20.0);
    let glyphs_before = painter.primitives().glyphs.len();
    painter.paint_content(&box_node, 0.0, 0.0, &style);

    // "ix" (lower-roman for 9) = 2 个 glyph
    assert_eq!(painter.primitives().glyphs.len(), glyphs_before + 2);
    assert_eq!(painter.primitives().glyphs[glyphs_before].glyph_id, 'i' as u32);
    assert_eq!(painter.primitives().glyphs[glyphs_before + 1].glyph_id, 'x' as u32);
}

#[test]
fn test_paint_content_attr_generates_nothing() {
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.content = ContentComputedValue::Attr("title".to_string());
    style.font_size = LengthValue::Px(16.0);

    let box_node = make_box(200.0, 20.0);
    let glyphs_before = painter.primitives().glyphs.len();
    painter.paint_content(&box_node, 0.0, 0.0, &style);

    assert_eq!(painter.primitives().glyphs.len(), glyphs_before);
}

#[test]
fn test_paint_content_counter_after_update() {
    let mut painter = Painter::new();

    // 先通过 update_counters 设置计数器
    let mut style_reset = ComputedStyle::default();
    style_reset.counter_reset = vec![CounterActionValue {
        name: "step".to_string(),
        value: Some(5),
        reversed: false,
    }];
    painter.update_counters(&style_reset);

    let mut style_increment = ComputedStyle::default();
    style_increment.counter_increment = vec![CounterActionValue {
        name: "step".to_string(),
        value: Some(3),
        reversed: false,
    }];
    painter.update_counters(&style_increment);

    // 现在计数器值应为 5 + 3 = 8
    let mut style = ComputedStyle::default();
    style.content = ContentComputedValue::Counter {
        name: "step".to_string(),
        style: None,
    };
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);

    let box_node = make_box(200.0, 20.0);
    let glyphs_before = painter.primitives().glyphs.len();
    painter.paint_content(&box_node, 0.0, 0.0, &style);

    // "8" = 1 个 glyph
    assert_eq!(painter.primitives().glyphs.len(), glyphs_before + 1);
    assert_eq!(painter.primitives().glyphs[glyphs_before].glyph_id, '8' as u32);
}

// ── object-fit 集成测试（通过 paint pipeline）────────────────────────

#[test]
fn test_paint_img_object_fit_fill_pipeline() {
    let mut doc = Document::new();
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.object_fit = ObjectFitComputedValue::Fill;

    // 创建 img 布局盒
    let img_elem = doc.create_element("img");
    let mut box_node = make_box(200.0, 100.0);
    box_node.node_id = Some(img_elem);

    // paint_img_element 要求 img 有 src 属性
    // 但由于 Document::create_element 创建的是空元素，
    // 没有 src 时应不生成图片
    let images_before = painter.primitives().images.len();
    painter.paint_img_element(&box_node, 0.0, 0.0, &style, &doc);

    // 没有 src → 不生成图片
    assert_eq!(painter.primitives().images.len(), images_before);
}

#[test]
fn test_paint_img_non_img_element_skipped() {
    let mut doc = Document::new();
    let mut painter = Painter::new();
    let style = ComputedStyle::default();

    let div = doc.create_element("div");
    let mut box_node = make_box(200.0, 100.0);
    box_node.node_id = Some(div);

    let images_before = painter.primitives().images.len();
    painter.paint_img_element(&box_node, 0.0, 0.0, &style, &doc);

    assert_eq!(painter.primitives().images.len(), images_before);
}

#[test]
fn test_paint_img_no_node_id_skipped() {
    let mut doc = Document::new();
    let mut painter = Painter::new();
    let style = ComputedStyle::default();

    let box_node = make_box(200.0, 100.0); // node_id = None
    painter.paint_img_element(&box_node, 0.0, 0.0, &style, &doc);

    assert!(painter.primitives().images.is_empty());
}

#[test]
fn test_paint_img_zero_size_skipped() {
    let mut doc = Document::new();
    let mut painter = Painter::new();
    let style = ComputedStyle::default();

    let img_elem = doc.create_element("img");
    let mut box_node = make_box(0.0, 0.0);
    box_node.node_id = Some(img_elem);

    painter.paint_img_element(&box_node, 0.0, 0.0, &style, &doc);
    assert!(painter.primitives().images.is_empty());
}

#[test]
fn test_paint_img_uses_decoded_intrinsic_size_when_available() {
    let mut doc = Document::new();
    let mut painter = Painter::new();
    painter.set_document_url(Some("https://example.com/page.html"));

    let mut style = ComputedStyle::default();
    style.object_fit = ObjectFitComputedValue::None;

    let img_elem = doc.create_element("img");
    doc.set_attribute(img_elem, "src", "/logo.png");

    let mut box_node = make_box(200.0, 100.0);
    box_node.node_id = Some(img_elem);

    painter.image_sizes.insert(
        image_resource_key("/logo.png", Some("https://example.com/page.html")),
        (50.0, 25.0),
    );

    painter.paint_img_element(&box_node, 0.0, 0.0, &style, &doc);

    assert_eq!(painter.primitives().images.len(), 1, "应生成一个图片图元");
    let image = &painter.primitives().images[0];
    assert!((image.rect.origin.x - 75.0).abs() < 0.1, "图片应在容器内水平居中");
    assert!((image.rect.origin.y - 37.5).abs() < 0.1, "图片应在容器内垂直居中");
    assert!((image.rect.size.width - 50.0).abs() < 0.1, "应使用解码后的真实宽度");
    assert!((image.rect.size.height - 25.0).abs() < 0.1, "应使用解码后的真实高度");
}

#[test]
fn test_paint_img_is_clipped_to_content_box() {
    let mut doc = Document::new();
    let mut painter = Painter::new();
    painter.set_document_url(Some("https://example.com/page.html"));

    let mut style = ComputedStyle::default();
    style.object_fit = ObjectFitComputedValue::None;

    let img_elem = doc.create_element("img");
    doc.set_attribute(img_elem, "src", "/wide.png");

    let mut box_node = make_box(200.0, 100.0);
    box_node.node_id = Some(img_elem);

    painter.image_sizes.insert(
        image_resource_key("/wide.png", Some("https://example.com/page.html")),
        (400.0, 50.0),
    );

    painter.paint_img_element(&box_node, 0.0, 0.0, &style, &doc);

    assert_eq!(painter.primitives().images.len(), 1, "应生成一个图片图元");
    let image = &painter.primitives().images[0];
    assert_eq!(
        image.clip,
        Some(Rect::new(0.0, 0.0, 200.0, 100.0)),
        "图片应裁剪到内容盒范围内"
    );
}

// ── R1660 <input> value 文本渲染（form-control slice-2）──────────────────

/// 辅助：parse HTML 取首个 `<input>` 的 NodeId。
fn first_input(html: &str) -> (zero_dom::Document, zero_dom::NodeId) {
    let doc = zero_dom::parse_html(html);
    let id = doc.get_elements_by_tag_name("input")[0];
    (doc, id)
}

#[test]
fn paint_input_value_submit_renders_value_label() {
    let (doc, submit) = first_input(r#"<body><input type="submit" value="Send"></body>"#);
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);

    let mut box_node = make_box(80.0, 22.0);
    box_node.node_id = Some(submit);
    let before = painter.primitives().glyphs.len();
    painter.paint_input_value(&box_node, 0.0, 0.0, &style, &doc);
    // value="Send" → 4 glyphs.
    assert_eq!(painter.primitives().glyphs.len(), before + 4);
}

#[test]
fn paint_input_value_default_submit_uses_submit_label() {
    let (doc, submit) = first_input(r#"<body><input type="submit"></body>"#);
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);

    let mut box_node = make_box(80.0, 22.0);
    box_node.node_id = Some(submit);
    let before = painter.primitives().glyphs.len();
    painter.paint_input_value(&box_node, 0.0, 0.0, &style, &doc);
    // 默认标签 "Submit" → 6 glyphs.
    assert_eq!(painter.primitives().glyphs.len(), before + 6);
}

#[test]
fn paint_input_value_password_renders_bullets() {
    let (doc, pw) = first_input(r#"<body><input type="password" value="ab"></body>"#);
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);

    let mut box_node = make_box(148.0, 21.0);
    box_node.node_id = Some(pw);
    let before = painter.primitives().glyphs.len();
    painter.paint_input_value(&box_node, 0.0, 0.0, &style, &doc);
    // value="ab" → 2 个 •（U+2022）遮罩字符。
    assert_eq!(painter.primitives().glyphs.len(), before + 2);
    assert_eq!(painter.primitives().glyphs[before].glyph_id, '\u{2022}' as u32);
}

#[test]
fn paint_input_value_text_renders_value_and_skips_non_text_types() {
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);

    // text value="Alice" → 5 glyphs（左对齐）。
    let (doc_text, text_input) = first_input(r#"<body><input type="text" value="Alice"></body>"#);
    let mut box_text = make_box(148.0, 21.0);
    box_text.node_id = Some(text_input);
    let before = painter.primitives().glyphs.len();
    painter.paint_input_value(&box_text, 0.0, 0.0, &style, &doc_text);
    assert_eq!(painter.primitives().glyphs.len(), before + 5);

    // checkbox / radio / hidden / range → 不渲染 value 文本。
    for html in [
        r#"<body><input type="checkbox" value="x"></body>"#,
        r#"<body><input type="radio" value="x"></body>"#,
        r#"<body><input type="hidden" value="x"></body>"#,
        r#"<body><input type="range" value="x"></body>"#,
    ] {
        let (doc, nid) = first_input(html);
        let mut box_node = make_box(13.0, 13.0);
        box_node.node_id = Some(nid);
        let before = painter.primitives().glyphs.len();
        painter.paint_input_value(&box_node, 0.0, 0.0, &style, &doc);
        assert_eq!(
            painter.primitives().glyphs.len(),
            before,
            "non-text input type should render no value glyphs: {html}"
        );
    }
}

#[test]
fn paint_input_placeholder_does_not_create_editable_boundaries() {
    let (doc, input) = first_input(r#"<body><input type="text" placeholder="placeholder"></body>"#);
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Px(16.0);
    let mut box_node = make_box(148.0, 24.0);
    box_node.node_id = Some(input);

    painter.paint_input_value(&box_node, 0.0, 0.0, &style, &doc);

    assert_eq!(painter.primitives().glyphs.len(), "placeholder".len());
    assert_eq!(
        painter
            .primitives()
            .text_control_boundaries
            .iter()
            .map(|boundary| boundary.utf16_offset)
            .collect::<Vec<_>>(),
        [0],
        "placeholder must expose only the empty value's caret anchor"
    );
}

#[test]
fn paint_input_value_centers_text_in_content_box() {
    let (doc, input) = first_input(r#"<body><input type="text" value="A"></body>"#);
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Px(16.0);
    let mut box_node = make_box(148.0, 24.0);
    box_node.node_id = Some(input);
    box_node.border_top = 1.0;
    box_node.padding_top = 6.0;

    painter.paint_input_value(&box_node, 10.0, 20.0, &style, &doc);

    assert_eq!(painter.primitives().glyphs[0].x, 10.0);
    assert_eq!(painter.primitives().glyphs[0].y, 20.0 + 1.0 + 6.0 + 4.0 + 16.0);
}

#[test]
fn paint_input_value_non_input_element_skipped() {
    let doc = zero_dom::parse_html("<body><div type=\"submit\" value=\"Send\">x</div></body>");
    let div = doc.get_elements_by_tag_name("div")[0];
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Px(16.0);
    let mut box_node = make_box(80.0, 22.0);
    box_node.node_id = Some(div);
    let before = painter.primitives().glyphs.len();
    painter.paint_input_value(&box_node, 0.0, 0.0, &style, &doc);
    // 非 <input> 元素 → 不渲染。
    assert_eq!(painter.primitives().glyphs.len(), before);
}

// ── R1671：`<progress>`/`<meter>` value 填充条绘制（≡ R1660 paint_input_value 测试谱系）──

/// 辅助：取首个 progress/meter 元素 NodeId。
fn first_progress_meter(html: &str, tag: &str) -> (zero_dom::Document, zero_dom::NodeId) {
    let doc = zero_dom::parse_html(html);
    let id = doc.get_elements_by_tag_name(tag)[0];
    (doc, id)
}

#[test]
fn paint_progress_value_bar_proportion_and_color() {
    // value=60 max=100 → 60% 填充条，#0075FF（chrome-127 oracle 实测）。
    let (doc, prog) = first_progress_meter(r#"<body><progress value="60" max="100"></progress></body>"#, "progress");
    let mut painter = Painter::new();
    let style = ComputedStyle::default();
    // track content-box 160×16（R1670 固有尺寸，border/padding=0 简化）。
    let mut box_node = make_box(160.0, 16.0);
    box_node.node_id = Some(prog);
    let before = painter.primitives().fills.len();
    painter.paint_progress_meter_value(&box_node, 0.0, 0.0, &style, &doc);
    assert_eq!(
        painter.primitives().fills.len(),
        before + 1,
        "progress 应生成 1 个 value 填充条"
    );
    let fill = &painter.primitives().fills[before];
    // bar 宽 = 0.6 × 160 = 96px（≈ 容差 0.5px 取整）。
    assert!(
        (fill.rect.size.width - 96.0).abs() < 1.0,
        "progress bar 宽应 ≈ 96px（60% of 160），实际 {}",
        fill.rect.size.width
    );
    // 颜色 #0075FF = (0,117,255)。
    assert_eq!((fill.color.r, fill.color.g, fill.color.b), (0, 117, 255));
}

#[test]
fn paint_progress_indeterminate_no_value_no_bar() {
    // 无 value 属性 = indeterminate progress → 不绘条（超出本 slice scope）。
    let (doc, prog) = first_progress_meter("<body><progress max=\"100\"></progress></body>", "progress");
    let mut painter = Painter::new();
    let style = ComputedStyle::default();
    let mut box_node = make_box(160.0, 16.0);
    box_node.node_id = Some(prog);
    let before = painter.primitives().fills.len();
    painter.paint_progress_meter_value(&box_node, 0.0, 0.0, &style, &doc);
    assert_eq!(
        painter.primitives().fills.len(),
        before,
        "indeterminate progress 不应绘 value 条"
    );
}

#[test]
fn paint_meter_color_three_regions() {
    let style = ComputedStyle::default();
    // green：value 与 optimum 同在 mid 段（low≤v≤high，low≤opt≤high）。
    let (doc_green, m_green) = first_progress_meter(
        r#"<body><meter value="0.3" min="0" max="1" low="0.2" high="0.8" optimum="0.5"></meter></body>"#,
        "meter",
    );
    let mut painter = Painter::new();
    let mut b = make_box(80.0, 16.0);
    b.node_id = Some(m_green);
    let before = painter.primitives().fills.len();
    painter.paint_progress_meter_value(&b, 0.0, 0.0, &style, &doc_green);
    assert_eq!(painter.primitives().fills.len(), before + 1);
    assert_eq!(
        (
            painter.primitives().fills[before].color.r,
            painter.primitives().fills[before].color.g,
            painter.primitives().fills[before].color.b
        ),
        (16, 124, 16),
        "value 在 mid + optimum 在 mid → green (chrome-127 实测)"
    );

    // yellow：value 在 low 段（v<low），optimum 在 mid → 相邻段。
    let (doc_yellow, m_yellow) = first_progress_meter(
        r#"<body><meter value="0.1" min="0" max="1" low="0.2" high="0.8" optimum="0.5"></meter></body>"#,
        "meter",
    );
    let mut painter = Painter::new();
    let mut b = make_box(80.0, 16.0);
    b.node_id = Some(m_yellow);
    let before = painter.primitives().fills.len();
    painter.paint_progress_meter_value(&b, 0.0, 0.0, &style, &doc_yellow);
    assert_eq!(painter.primitives().fills.len(), before + 1);
    let yc = &painter.primitives().fills[before].color;
    assert!(
        yc.g > 100 && yc.r > yc.g,
        "value 在 low 段 + optimum 在 mid → yellow/amber（R>G>0，G 通道非零区别于 red），实际 {:?}",
        yc
    );

    // red：value 在 high 段（v>high），optimum 在 low 段（opt<low）→ 相隔一段。
    let (doc_red, m_red) = first_progress_meter(
        r#"<body><meter value="0.9" min="0" max="1" low="0.2" high="0.8" optimum="0.1"></meter></body>"#,
        "meter",
    );
    let mut painter = Painter::new();
    let mut b = make_box(80.0, 16.0);
    b.node_id = Some(m_red);
    let before = painter.primitives().fills.len();
    painter.paint_progress_meter_value(&b, 0.0, 0.0, &style, &doc_red);
    assert_eq!(painter.primitives().fills.len(), before + 1);
    let rc = &painter.primitives().fills[before].color;
    assert!(
        rc.r > 0 && rc.g == 0 && rc.b == 0,
        "value 在 high 段 + optimum 在 low 段 → red（纯 R，G/B=0），实际 {:?}",
        rc
    );
}

#[test]
fn paint_progress_meter_non_target_element_skipped() {
    // 非 progress/meter 元素 → 不绘条。
    let doc = zero_dom::parse_html("<body><div value=\"60\" max=\"100\">x</div></body>");
    let div = doc.get_elements_by_tag_name("div")[0];
    let mut painter = Painter::new();
    let style = ComputedStyle::default();
    let mut box_node = make_box(160.0, 16.0);
    box_node.node_id = Some(div);
    let before = painter.primitives().fills.len();
    painter.paint_progress_meter_value(&box_node, 0.0, 0.0, &style, &doc);
    assert_eq!(
        painter.primitives().fills.len(),
        before,
        "非 progress/meter 元素不应绘 value 条"
    );
}

#[test]
fn paint_meter_appearance_none_no_value_bar() {
    // css-ui-4 §appearance-switching：作者 `appearance: none` 关闭原生 widget——
    // value 填充条不绘（track chrome 抑制由 pipeline 级 s313 测试覆盖）。driving：R1670
    // meter-appearance-none-rendering 族 mismatch。
    let (doc, m) = first_progress_meter(r#"<body><meter value="0.5"></meter></body>"#, "meter");
    let mut painter = Painter::new();
    // bare `ComputedStyle::default()` appearance 初值即 Auto（UA 形基线）——作者关闭形
    // 须显式置 None（作者 `appearance: none` 覆盖后的 computed 形）。
    let mut style = ComputedStyle::default();
    style.appearance = zero_style_system::AppearanceComputedValue::None;
    let mut box_node = make_box(80.0, 16.0);
    box_node.node_id = Some(m);
    let before = painter.primitives().fills.len();
    painter.paint_progress_meter_value(&box_node, 0.0, 0.0, &style, &doc);
    assert_eq!(
        painter.primitives().fills.len(),
        before,
        "appearance:none meter 不应绘 value 条"
    );
}

// ── R1687：`<input type=range>` datalist tick 刻度（≡ R1671 progress/meter 测试谱系，
// 复用上方既有 first_input helper）──

#[test]
fn paint_range_ticks_step_aligned_only() {
    // HTML range state：仅 step 对齐 option 产生刻度（tick-05/repaint 族 driving：
    // step=3 min=-5，{-4,-2,0,2,4} 中仅 {-2,4} 对齐 → 2 枚，fraction 0.3/0.9）。
    let (doc, inp) = first_input(
        r#"<body><input type="range" min="-5" max="5" step="3" list="t"><datalist id="t"><option value="-4"><option value="-2"><option value="0"><option value="2"><option value="4"></datalist></body>"#,
    );
    let mut painter = Painter::new();
    let style = ComputedStyle::default();
    let mut box_node = make_box(80.0, 16.0);
    box_node.node_id = Some(inp);
    let before = painter.primitives().fills.len();
    painter.paint_range_ticks(&box_node, 0.0, 0.0, &style, &doc);
    let fills = &painter.primitives().fills[before..];
    assert_eq!(fills.len(), 2, "仅 step 对齐的 -2/4 产生刻度");
    // fraction 0.3/0.9 → x = 0.3×80-1 = 23 / 0.9×80-1 = 71；tick_y = 16-8 = 8。
    assert!(
        (fills[0].rect.origin.x - 23.0).abs() < 0.5 && (fills[1].rect.origin.x - 71.0).abs() < 0.5,
        "刻度 x 应为 23/71，实际 {} / {}",
        fills[0].rect.origin.x,
        fills[1].rect.origin.x
    );
    assert!((fills[0].rect.origin.y - 8.0).abs() < 0.5 && fills[0].rect.size.height == 8.0);
}

#[test]
fn paint_range_ticks_disabled_excluded_and_rtl_mirror() {
    // disabled option 不产生刻度（tick-04）；direction rtl 镜像 fraction（tick-02：
    // dir 属性经 presentational hint → direction，1-f）。
    let (doc, inp) = first_input(
        r#"<body><input type="range" min="0" max="100" dir="rtl" list="t"><datalist id="t"><option value="25" disabled><option value="10"></datalist></body>"#,
    );
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.direction = zero_style_system::DirectionValue::Rtl;
    let mut box_node = make_box(80.0, 16.0);
    box_node.node_id = Some(inp);
    let before = painter.primitives().fills.len();
    painter.paint_range_ticks(&box_node, 0.0, 0.0, &style, &doc);
    let fills = &painter.primitives().fills[before..];
    assert_eq!(fills.len(), 1, "disabled 25 排除，仅 10 产生刻度");
    // fraction 0.1 → rtl 镜像 0.9 → x = 0.9×80-1 = 71（未镜像应为 7）。
    assert!(
        (fills[0].rect.origin.x - 71.0).abs() < 0.5,
        "rtl 刻度应镜像至 x=71，实际 {}",
        fills[0].rect.origin.x
    );
}

#[test]
fn paint_range_ticks_no_list_or_datalist_no_ticks() {
    // 无 list 属性（tick-01 notref 侧）与 list 指向不存在 id（repaint 前态）均不绘。
    for html in [
        r#"<body><input type="range" min="0" max="100"></body>"#,
        r#"<body><input type="range" min="0" max="100" list="gone"></body>"#,
    ] {
        let (doc, inp) = first_input(html);
        let mut painter = Painter::new();
        let style = ComputedStyle::default();
        let mut box_node = make_box(80.0, 16.0);
        box_node.node_id = Some(inp);
        let before = painter.primitives().fills.len();
        painter.paint_range_ticks(&box_node, 0.0, 0.0, &style, &doc);
        assert_eq!(painter.primitives().fills.len(), before, "无 datalist 引用不应绘刻度");
    }
}

// ── R1679：`<select>` selected option 标签绘制（≡ R1660 paint_input_value 测试谱系）──

/// 辅助：取首个 select 元素 NodeId。
fn first_select(html: &str) -> (zero_dom::Document, zero_dom::NodeId) {
    let doc = zero_dom::parse_html(html);
    let id = doc.get_elements_by_tag_name("select")[0];
    (doc, id)
}

#[test]
fn paint_select_value_renders_selected_option_text() {
    // selected option = "Volvo"（带 selected 属性），应绘其 5 字符标签。
    let (doc, select) = first_select(
        "<body><select>\
         <option value=\"v\" selected>Volvo</option>\
         <option value=\"m\">Mercedes</option>\
         </select></body>",
    );
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);

    let mut box_node = make_box(80.0, 22.0);
    box_node.node_id = Some(select);
    let before = painter.primitives().glyphs.len();
    let fills_before = painter.primitives().path_fills.len();
    painter.paint_select_value(&box_node, 0.0, 0.0, &style, &doc);
    // "Volvo" → 5 glyphs（非 "Mercedes" 8）。
    assert_eq!(painter.primitives().glyphs.len(), before + 5);
    // 首字符 'V'。
    assert_eq!(painter.primitives().glyphs[before].glyph_id, 'V' as u32);
    // R1680：下拉箭头（1 个 path_fill 三角），位于右侧 chrome 区。
    assert_eq!(
        painter.primitives().path_fills.len(),
        fills_before + 1,
        "select 应绘 1 个下拉箭头三角"
    );
    let arrow = &painter.primitives().path_fills[fills_before];
    assert_eq!(arrow.vertices.len(), 6, "箭头 = 3 顶点（6 float）");
    // 三角中心 x ≈ content_x + cw - 10 = 0 + 80 - 10 = 70。
    let cx = (arrow.vertices[0] + arrow.vertices[2] + arrow.vertices[4]) / 3.0;
    assert!((cx - 70.0).abs() < 1.5, "箭头中心 x ≈ 70（右侧 chrome），got {cx}");
}

#[test]
fn paint_summary_marker_renders_disclosure_triangle() {
    // R1686：closed <details>（无 open）summary → ▶；open <details> summary → ▼。
    let doc = zero_dom::parse_html(
        "<body><details><summary>x</summary><p>hidden</p></details>\
         <details open><summary>y</summary><p>shown</p></details></body>",
    );
    let summaries = doc.get_elements_by_tag_name("summary");
    let details = doc.get_elements_by_tag_name("details");
    let closed_sum = summaries[0];
    let open_sum = summaries[1];
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);
    let mut box_node = make_box(200.0, 20.0);
    box_node.padding_left = 19.0; // UA 1.2em ≈ 19px（≥6 threshold）

    // closed summary → 1 path_fill（▶ 右指）。
    box_node.node_id = Some(closed_sum);
    let before = painter.primitives().path_fills.len();
    painter.paint_summary_marker(&box_node, 0.0, 0.0, &style, &doc);
    assert_eq!(
        painter.primitives().path_fills.len(),
        before + 1,
        "closed summary should render ▶ triangle"
    );
    assert_eq!(painter.primitives().path_fills[before].vertices.len(), 6);

    // open summary → 1 path_fill（▼ 下指）。
    box_node.node_id = Some(open_sum);
    let before2 = painter.primitives().path_fills.len();
    painter.paint_summary_marker(&box_node, 0.0, 0.0, &style, &doc);
    assert_eq!(
        painter.primitives().path_fills.len(),
        before2 + 1,
        "open summary should render ▼ triangle"
    );

    // 非 summary（details 本身）→ 无标记。
    box_node.node_id = Some(details[0]);
    let before3 = painter.primitives().path_fills.len();
    painter.paint_summary_marker(&box_node, 0.0, 0.0, &style, &doc);
    assert_eq!(
        painter.primitives().path_fills.len(),
        before3,
        "non-summary element should not render disclosure marker"
    );

    // padding_left < 6（作者覆盖为 0）→ 跳过避免压字。
    box_node.node_id = Some(closed_sum);
    box_node.padding_left = 0.0;
    let before4 = painter.primitives().path_fills.len();
    painter.paint_summary_marker(&box_node, 0.0, 0.0, &style, &doc);
    assert_eq!(
        painter.primitives().path_fills.len(),
        before4,
        "summary with padding-left:0 should skip marker (no room)"
    );
}

#[test]
fn paint_select_value_defaults_to_first_option() {
    // 无 selected 属性 → 默认选中首个 option "First"。
    let (doc, select) = first_select("<body><select><option>First</option><option>Second</option></select></body>");
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);

    let mut box_node = make_box(80.0, 22.0);
    box_node.node_id = Some(select);
    let before = painter.primitives().glyphs.len();
    painter.paint_select_value(&box_node, 0.0, 0.0, &style, &doc);
    // "First" → 5 glyphs（默认首项）。
    assert_eq!(painter.primitives().glyphs.len(), before + 5);
    assert_eq!(painter.primitives().glyphs[before].glyph_id, 'F' as u32);
}

#[test]
fn paint_select_value_uses_option_label_attribute() {
    // option label="AB" 优先于 text content "long ignored text"。
    let (doc, select) = first_select("<body><select><option label=\"AB\">long ignored text</option></select></body>");
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);

    let mut box_node = make_box(80.0, 22.0);
    box_node.node_id = Some(select);
    let before = painter.primitives().glyphs.len();
    painter.paint_select_value(&box_node, 0.0, 0.0, &style, &doc);
    // label "AB" → 2 glyphs（非 text content）。
    assert_eq!(painter.primitives().glyphs.len(), before + 2);
}

#[test]
fn paint_select_value_finds_selected_inside_optgroup() {
    // selected option 嵌套在 optgroup 内 → 仍应选中。
    let (doc, select) = first_select(
        "<body><select>\
         <optgroup label=\"G\"><option>A</option><option selected>B</option></optgroup>\
         </select></body>",
    );
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(0, 0, 0, 255);

    let mut box_node = make_box(80.0, 22.0);
    box_node.node_id = Some(select);
    let before = painter.primitives().glyphs.len();
    painter.paint_select_value(&box_node, 0.0, 0.0, &style, &doc);
    // "B" → 1 glyph（optgroup 内的 selected option）。
    assert_eq!(painter.primitives().glyphs.len(), before + 1);
    assert_eq!(painter.primitives().glyphs[before].glyph_id, 'B' as u32);
}

#[test]
fn paint_select_value_non_select_element_skipped() {
    let doc = zero_dom::parse_html("<body><div><option selected>x</option></div></body>");
    let div = doc.get_elements_by_tag_name("div")[0];
    let mut painter = Painter::new();
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Px(16.0);
    let mut box_node = make_box(80.0, 22.0);
    box_node.node_id = Some(div);
    let before = painter.primitives().glyphs.len();
    painter.paint_select_value(&box_node, 0.0, 0.0, &style, &doc);
    assert_eq!(
        painter.primitives().glyphs.len(),
        before,
        "非 select 元素不应绘 select value"
    );
}

#[test]
fn paint_background_table_excludes_top_caption_row() {
    use std::collections::HashMap;
    use zero_style_system::property::types::{CaptionSideValue, DisplayValue};
    // caption 在 table box 外部，table bg 不应覆盖 caption 行。
    let doc = zero_dom::parse_html("<table><caption>C</caption><tbody><tr><td>x</td></tr></tbody></table>");
    let table_id = doc.get_elements_by_tag_name("table")[0];
    let caption_id = doc.get_elements_by_tag_name("caption")[0];

    let mut table_style = ComputedStyle::default();
    table_style.display = DisplayValue::Table;
    table_style.background_color = ColorValue::Rgba(128, 0, 128, 255);
    let mut caption_style = ComputedStyle::default();
    caption_style.display = DisplayValue::TableCaption;
    caption_style.caption_side = CaptionSideValue::Top;
    let mut styles = HashMap::new();
    styles.insert(table_id, table_style.clone());
    styles.insert(caption_id, caption_style);

    // table box h=60（caption 30 + body 30），caption 子盒 h=30。
    let mut caption_box = make_box(100.0, 30.0);
    caption_box.node_id = Some(caption_id);
    let mut table_box = make_box(100.0, 60.0);
    table_box.node_id = Some(table_id);
    table_box.children = vec![caption_box];

    let mut painter = Painter::new();
    let before = painter.primitives().fills.len();
    painter.paint_background(&table_box, 0.0, 0.0, &table_style, &styles);
    assert!(painter.primitives().fills.len() > before, "table bg 应生成 fill");
    let bg = &painter.primitives().fills[before];
    assert!(
        bg.rect.origin.y >= 30.0,
        "table bg 应排除 top caption 行（y >= 30），实际 y = {}",
        bg.rect.origin.y
    );
    assert!(
        (bg.rect.size.height - 30.0).abs() < 1.0,
        "table bg 高应 = body 30（h − caption），实际 {}",
        bg.rect.size.height
    );
}

#[test]
fn paint_background_table_excludes_bottom_caption_row() {
    use std::collections::HashMap;
    use zero_style_system::property::types::{CaptionSideValue, DisplayValue};
    let doc = zero_dom::parse_html("<table><caption>C</caption><tbody><tr><td>x</td></tr></tbody></table>");
    let table_id = doc.get_elements_by_tag_name("table")[0];
    let caption_id = doc.get_elements_by_tag_name("caption")[0];

    let mut table_style = ComputedStyle::default();
    table_style.display = DisplayValue::Table;
    table_style.background_color = ColorValue::Rgba(128, 0, 128, 255);
    let mut caption_style = ComputedStyle::default();
    caption_style.display = DisplayValue::TableCaption;
    caption_style.caption_side = CaptionSideValue::Bottom;
    let mut styles = HashMap::new();
    styles.insert(table_id, table_style.clone());
    styles.insert(caption_id, caption_style);

    // table box h=60，caption 子盒 h=30（caption-side:bottom 在底部）。
    let mut caption_box = make_box(100.0, 30.0);
    caption_box.node_id = Some(caption_id);
    let mut table_box = make_box(100.0, 60.0);
    table_box.node_id = Some(table_id);
    table_box.children = vec![caption_box];

    let mut painter = Painter::new();
    let before = painter.primitives().fills.len();
    painter.paint_background(&table_box, 0.0, 0.0, &table_style, &styles);
    let bg = &painter.primitives().fills[before];
    // bg 顶部不变（y=0），但高度应排除底部 caption（h = 60 − 30 = 30）。
    assert!(
        bg.rect.origin.y < 1.0,
        "caption-side:bottom 时 table bg 顶部不变（y≈0），实际 y = {}",
        bg.rect.origin.y
    );
    assert!(
        (bg.rect.size.height - 30.0).abs() < 1.0,
        "table bg 高应排除 bottom caption（h = 30），实际 {}",
        bg.rect.size.height
    );
}

#[test]
fn paint_background_table_without_caption_unaffected() {
    use std::collections::HashMap;
    use zero_style_system::property::types::DisplayValue;
    // 无 caption 的 table：bg rect 不变（cap_top=cap_bottom=0）。
    let mut table_style = ComputedStyle::default();
    table_style.display = DisplayValue::Table;
    table_style.background_color = ColorValue::Rgba(128, 0, 128, 255);
    let table_box = make_box(100.0, 60.0);
    let styles = HashMap::new();

    let mut painter = Painter::new();
    let before = painter.primitives().fills.len();
    painter.paint_background(&table_box, 0.0, 0.0, &table_style, &styles);
    let bg = &painter.primitives().fills[before];
    assert!(
        (bg.rect.origin.y - 0.0).abs() < 1.0 && (bg.rect.size.height - 60.0).abs() < 1.0,
        "无 caption 的 table bg 应覆盖全盒（0,0,100,60），实际 {:?}",
        bg.rect
    );
}

// ── R5052 ::selection 选中行高亮（css-pseudo-4 §highlight-selectors）──────────

/// 全选 + 作者 ::selection 规则 → padding box 高亮 fill + 全行字形用伪样式 color
///（驱动: selection-input-011——红底 input 全选后黄底绿字）。
#[test]
fn paint_input_value_selection_highlights_full_line() {
    let doc = zero_dom::parse_html(r#"<body><input type="text" value="abc"></body>"#);
    let input_id = doc.get_elements_by_tag_name("input")[0];
    let mut painter = Painter::new();
    painter.text_selections.insert(input_id, (0, 3));
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(255, 255, 0, 255);
    style.background_color = ColorValue::Rgba(255, 0, 0, 255);
    let mut pseudo = Box::new(ComputedStyle::default());
    pseudo.color = ColorValue::Rgba(0, 128, 0, 255);
    pseudo.background_color = ColorValue::Rgba(255, 255, 0, 255);
    style.selection_pseudo = Some(pseudo);

    let mut box_node = make_box(80.0, 22.0);
    box_node.node_id = Some(input_id);
    let fills_before = painter.primitives().fills.len();
    let glyphs_before = painter.primitives().glyphs.len();
    painter.paint_input_value(&box_node, 0.0, 0.0, &style, &doc);
    // 高亮 fill 恰一枚（padding box ≡ border box，无边框）。
    assert_eq!(
        painter.primitives().fills.len(),
        fills_before + 1,
        "全选应有 1 枚高亮 fill"
    );
    let hl = &painter.primitives().fills[fills_before];
    assert_eq!(hl.color, zero_render_foundation::color::Color::rgba(255, 255, 0, 255));
    assert_eq!(
        painter.primitives().glyphs.len(),
        glyphs_before + 3,
        "value='abc' → 3 字形"
    );
    // 全部字形绿色（::selection color 覆盖元素黄）。
    assert!(
        painter.primitives().glyphs[glyphs_before..]
            .iter()
            .all(|g| g.color == zero_render_foundation::color::Color::rgba(0, 128, 0, 255)),
        "选中行字形应用 ::selection color"
    );
}

/// 无选区 / 折叠选区 / 无 ::selection 规则 → 零高亮零着色（零新红面）。
#[test]
fn paint_input_value_selection_requires_selection_and_rules() {
    let doc = zero_dom::parse_html(r#"<body><input type="text" value="abc"></body>"#);
    let input_id = doc.get_elements_by_tag_name("input")[0];
    let mut style = ComputedStyle::default();
    style.font_size = LengthValue::Px(16.0);
    style.color = ColorValue::Rgba(255, 255, 0, 255);
    style.background_color = ColorValue::Rgba(255, 0, 0, 255);
    let mut pseudo = Box::new(ComputedStyle::default());
    pseudo.color = ColorValue::Rgba(0, 128, 0, 255);
    pseudo.background_color = ColorValue::Rgba(255, 255, 0, 255);
    style.selection_pseudo = Some(pseudo);

    // ① 无选区注入。
    let mut painter = Painter::new();
    let mut box_node = make_box(80.0, 22.0);
    box_node.node_id = Some(input_id);
    let fills_before = painter.primitives().fills.len();
    painter.paint_input_value(&box_node, 0.0, 0.0, &style, &doc);
    assert_eq!(painter.primitives().fills.len(), fills_before, "无选区 → 无高亮");
    assert!(
        painter
            .primitives()
            .glyphs
            .iter()
            .all(|g| g.color == zero_render_foundation::color::Color::rgba(255, 255, 0, 255)),
        "无选区 → 字形保持元素色"
    );

    // ② 折叠选区（caret）→ 无高亮。
    let mut painter2 = Painter::new();
    painter2.text_selections.insert(input_id, (1, 1));
    let fills_before2 = painter2.primitives().fills.len();
    painter2.paint_input_value(&box_node, 0.0, 0.0, &style, &doc);
    assert_eq!(painter2.primitives().fills.len(), fills_before2, "折叠选区 → 无高亮");
}
