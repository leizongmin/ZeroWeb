//! 滚动回退图元必须保留 CSS 绘制顺序（draw_order），与静态 compositor 快照一致。

use super::*;

/// `transform_webview_primitives` 重建 draw_order：裁剪丢弃的图元从顺序表移除，
/// 幸存图元索引按输出向量重映射，并保留 glyph 元数据（indexed glyph/source）。
#[test]
fn transform_webview_primitives_preserves_draw_order() {
    use app::{ViewportClip, transform_webview_primitives};
    use zero_render_foundation::primitive::{DrawOp, FontId, GlyphPrimitive};

    let mut p = RenderPrimitives::new();
    // 视口外 fill（source Fill(0)）应被裁剪并从 draw_order 移除
    p.add_fill(Rect::new(1000.0, 1000.0, 10.0, 10.0), Color::rgb(255, 0, 0));
    p.gradients.push(zero_render_foundation::primitive::GradientPrimitive {
        rect: Rect::new(0.0, 0.0, 40.0, 20.0),
        kind: zero_render_foundation::primitive::GradientKind::Linear {
            x0: 0.0,
            y0: 0.0,
            x1: 40.0,
            y1: 0.0,
        },
        stops: vec![],
        repeating: false,
        interpolation: Default::default(),
        clip: Some(Rect::new(2.0, 2.0, 20.0, 10.0)),
    });
    p.draw_order.push(DrawOp::Gradient(0));
    // 视口内 fill（source Fill(1) → 输出 Fill(0)）
    p.add_fill(Rect::new(10.0, 10.0, 20.0, 20.0), Color::rgb(0, 255, 0));
    p.add_glyph(GlyphPrimitive {
        x: 5.0,
        y: 15.0,
        font_size: 16.0,
        color: Color::BLACK,
        glyph_id: 'A' as u32,
        font_glyph_index: Some(7),
        source: None,
        font_id: FontId(0),
        font_variation_id: None,
        bitmap_width: None,
        bitmap_height: None,
        rotation: 0.0,
        synthetic_italic: false,
    });

    let clip = ViewportClip::new(0.0, 0.0, 200.0, 200.0);
    let out = transform_webview_primitives(&p, 10.0, 20.0, 2.0, Some(clip));

    assert_eq!(out.fills.len(), 1, "视口外 fill 应被裁剪");
    assert_eq!(out.glyphs.len(), 1);
    assert_eq!(out.glyphs[0].font_glyph_index(), Some(7), "glyph index 元数据不得丢失");
    let expected = vec![DrawOp::Gradient(0), DrawOp::Fill(0), DrawOp::Glyph(0)];
    assert_eq!(
        format!("{:?}", out.draw_order),
        format!("{:?}", expected),
        "draw_order 必须保留并重映射输出索引"
    );
    let clip_rect = out.gradients[0].clip.expect("gradient clip");
    assert_eq!(
        (
            clip_rect.origin.x,
            clip_rect.origin.y,
            clip_rect.size.width,
            clip_rect.size.height
        ),
        (14.0, 24.0, 40.0, 20.0),
        "gradient clip 必须随 scroll/scale 变换"
    );
}

/// 滚动未确认回退时，父级渐变上的子元素纯色填充必须仍盖住渐变（原 CSS 绘制顺序），
/// 不能退化为类型分桶（fills 先画、gradients 后画）而被渐变盖住。
#[test]
fn scroll_fallback_preserves_paint_order_pixels() {
    use crate::page_scroll::TabScrollState;
    use crate::tab_snapshot::PageRenderResult;
    use zero_render_foundation::primitive::{DrawOp, GradientKind, GradientPrimitive, GradientStop};

    let mut app = BrowserApp::new(RenderMode::Cpu);
    app.physical_size = (800, 600);
    app.scale_factor = 1.0;
    let tab_id = app.shell.active_tab_id().unwrap();
    let mut primitives = RenderPrimitives::new();
    primitives.gradients.push(GradientPrimitive {
        rect: Rect::new(0.0, 0.0, 800.0, 1000.0),
        kind: GradientKind::Linear {
            x0: 0.0,
            y0: 0.0,
            x1: 800.0,
            y1: 0.0,
        },
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Color::rgb(255, 0, 0),
            },
            GradientStop {
                offset: 1.0,
                color: Color::rgb(0, 0, 255),
            },
        ],
        repeating: false,
        interpolation: Default::default(),
        clip: None,
    });
    primitives.draw_order.push(DrawOp::Gradient(0));
    primitives.add_fill(Rect::new(0.0, 50.0, 100.0, 100.0), Color::rgb(0, 255, 0));
    app.inject_tab_render_for_test(
        tab_id,
        PageRenderResult {
            primitives,
            dirty_rects: Vec::new(),
        },
        1000.0,
    );
    app.set_tab_scroll_for_test(tab_id, TabScrollState { x: 0.0, y: 20.0 });

    let fb = app.render_full_scene_with_webview_for_test(800, 600);
    let (cx, cy, _, _) = app.page_content_rect();
    let px = fb.get_pixel(cx.round() as u32 + 50, cy.round() as u32 + 60);
    assert_eq!(
        &px[..3],
        &[0, 255, 0],
        "子元素绿色填充应保持在父级渐变之上，got {:?}",
        &px[..3]
    );
}
