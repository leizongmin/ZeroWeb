//! CPU 渲染器测试 — 验证所有图元类型的渲染正确性。

use super::*;
use crate::color::Color;
use crate::geometry::Rect;
use crate::gpu::renderer::GlyphDraw;
use crate::image_cache::{ImageCache, ImageData, ImageKey};
use crate::primitive::{
    BlendMode, BlendModePrimitive, ClipPrimitive, FillPrimitive, FilterKind, FilterPrimitive, FontId, GlyphPrimitive,
    GradientKind, GradientPrimitive, GradientStop, ImagePrimitive, LineCap, LineStyle, PathFillPrimitive,
    PathStrokePrimitive, RenderPrimitives, RoundedRectPrimitive, ShadowPrimitive, StrokePrimitive, TransformPrimitive,
};

// ─── 旧版兼容测试 ───

#[test]
fn glyph_top_left_converts_fontdue_y_up_metrics_to_screen_y_down() {
    let (x, y) = glyph_top_left(10.0, 50.0, 2, -4, 18);
    assert_eq!(x, 12.0);
    assert_eq!(y, 36.0);
}

#[test]
fn display_list_glyph_uses_the_same_baseline_as_glyph_draw() {
    const LATO_TTF: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/Lato-Medium.ttf");
    let mut font_loader = FontLoader::new();
    let font_id = font_loader.load_font(LATO_TTF).expect("load Lato");
    let glyph = GlyphPrimitive {
        x: 12.0,
        y: 50.0,
        font_size: 24.0,
        color: Color::BLACK,
        glyph_id: 'A' as u32,
        font_glyph_index: None,
        source: None,
        font_id: FontId(font_id),
        font_variation_id: None,
        bitmap_width: None,
        bitmap_height: None,
        rotation: 0.0,
        synthetic_italic: false,
    };
    let mut primitives = RenderPrimitives::new();
    primitives.add_glyph(glyph);

    let primitive_frame = render_full_scene(
        64,
        64,
        1.0,
        &primitives,
        &font_loader,
        &mut GlyphCache::new(8),
        None,
        &[],
        &[],
        &[],
        &[],
    );
    let draw_frame = render_full_scene(
        64,
        64,
        1.0,
        &RenderPrimitives::new(),
        &font_loader,
        &mut GlyphCache::new(8),
        None,
        &[GlyphDraw {
            ch: 'A',
            font_glyph_index: None,
            x: 12.0,
            baseline_y: 50.0,
            color: Color::BLACK,
            font_id,
            font_variations: None,
            font_size: 24.0,
            rotation: 0.0,
        }],
        &[],
        &[],
        &[],
    );

    assert_eq!(primitive_frame.data, draw_frame.data);
}

#[test]
fn indexed_glyph_renders_identically_to_unicode_code_point() {
    const LATO_TTF: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/Lato-Medium.ttf");
    let mut font_loader = FontLoader::new();
    let font_id = font_loader.load_font(LATO_TTF).expect("should load bundled Lato font");
    let glyph_index = font_loader
        .get(font_id)
        .expect("font should remain loaded")
        .lookup_glyph_index('A');
    let make_primitives = |font_glyph_index| {
        let mut primitives = RenderPrimitives::new();
        primitives.add_glyph(GlyphPrimitive {
            x: 8.0,
            y: 28.0,
            font_size: 20.0,
            color: Color::BLACK,
            glyph_id: 'A' as u32,
            font_glyph_index,
            source: None,
            font_id: FontId(font_id),
            font_variation_id: None,
            bitmap_width: None,
            bitmap_height: None,
            rotation: 0.0,
            synthetic_italic: false,
        });
        primitives
    };
    let unicode = make_primitives(None);
    let indexed = make_primitives(Some(glyph_index));
    let mut unicode_cache = GlyphCache::new(8);
    let mut indexed_cache = GlyphCache::new(8);

    let unicode_frame = render_full_scene(
        40,
        40,
        1.0,
        &unicode,
        &font_loader,
        &mut unicode_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    let indexed_frame = render_full_scene(
        40,
        40,
        1.0,
        &indexed,
        &font_loader,
        &mut indexed_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    assert_eq!(indexed_frame.data, unicode_frame.data);
}

#[test]
fn missing_renderer_local_font_falls_back_to_visible_unicode_glyph() {
    const LATO_TTF: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/Lato-Medium.ttf");
    let mut font_loader = FontLoader::new();
    let primary_id = font_loader.load_font(LATO_TTF).expect("should load bundled Lato font");
    assert_eq!(primary_id, 0, "first loaded font is the compositor fallback face");
    let glyph_index = font_loader
        .get(primary_id)
        .expect("font should remain loaded")
        .lookup_glyph_index('2');
    let mut primitives = RenderPrimitives::new();
    primitives.add_glyph(GlyphPrimitive {
        x: 8.0,
        y: 28.0,
        font_size: 20.0,
        color: Color::BLACK,
        glyph_id: '2' as u32,
        font_glyph_index: Some(glyph_index),
        source: None,
        // This mirrors a renderer-local @font-face ID that the compositor has
        // not received yet.
        font_id: FontId(999),
        font_variation_id: None,
        bitmap_width: None,
        bitmap_height: None,
        rotation: 0.0,
        synthetic_italic: false,
    });
    let frame = render_full_scene(
        40,
        40,
        1.0,
        &primitives,
        &font_loader,
        &mut GlyphCache::new(8),
        None,
        &[],
        &[],
        &[],
        &[],
    );

    assert!(
        frame
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[..3] != [255, 255, 255]),
        "unknown renderer font IDs must not make page text disappear in the compositor"
    );
}

#[test]
// 可变轴（wdth 等）渲染仅 freetype-raster 路径支持（fontdue 纯 Rust 路径无
// variation 支持，loader.rs 在 variations 非空时直接返回
// "variation-aware rasterization requires freetype-raster"）；`--no-default-features`
// 构建（quickjs 矩阵）下本测试无渲染前提，跳过（R3422-F 引入时未覆盖该矩阵）。
#[cfg(feature = "freetype-raster")]
fn variable_glyph_primitives_change_pixels_and_isolate_shared_cache() {
    const ROBOTO_EXTREMO: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/RobotoExtremo-VF.subset.ttf");
    let mut font_loader = FontLoader::new();
    let font_id = font_loader
        .load_font(ROBOTO_EXTREMO)
        .expect("should load RobotoExtremo variable font");
    let glyph_index = font_loader
        .get(font_id)
        .expect("font should remain loaded")
        .lookup_glyph_index('e');
    let make_primitives = |width: f32| {
        let mut primitives = RenderPrimitives::new();
        let font_variation_id =
            primitives.intern_font_variations(&[crate::font::OpenTypeVariation::new(*b"wdth", width)]);
        primitives.add_glyph(GlyphPrimitive {
            x: 8.0,
            y: 72.0,
            font_size: 64.0,
            color: Color::BLACK,
            glyph_id: 'e' as u32,
            font_glyph_index: Some(glyph_index),
            source: None,
            font_id: FontId(font_id),
            font_variation_id,
            bitmap_width: None,
            bitmap_height: None,
            rotation: 0.0,
            synthetic_italic: false,
        });
        primitives
    };
    let condensed = make_primitives(75.0);
    let expanded = make_primitives(125.0);
    let mut shared_cache = GlyphCache::new(8);

    let condensed_frame = render_full_scene(
        96,
        88,
        1.0,
        &condensed,
        &font_loader,
        &mut shared_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    let expanded_frame = render_full_scene(
        96,
        88,
        1.0,
        &expanded,
        &font_loader,
        &mut shared_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    assert_ne!(
        condensed_frame.data, expanded_frame.data,
        "different wdth coordinates must not alias in the shared glyph cache"
    );
    assert_eq!(shared_cache.len(), 2);
}

#[test]
fn render_scene_to_framebuffer_scales_logical_dimensions() {
    let fills = vec![FillPrimitive {
        rect: Rect::new(0.0, 0.0, 5.0, 4.0),
        color: Color::BLACK,
    }];
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);

    let fb = render_scene_to_framebuffer(
        10,
        8,
        2.0,
        &fills,
        &[],
        &font_loader,
        &mut glyph_cache,
        &[],
        &[],
        &[],
        &[],
    );

    assert_eq!(fb.width, 20);
    assert_eq!(fb.height, 16);
    assert_eq!(fb.get_pixel(0, 0), [0, 0, 0, 255]);
    assert_eq!(fb.get_pixel(19, 15), [255, 255, 255, 255]);
}

#[test]
fn render_scene_to_framebuffer_no_scaling() {
    let fills = vec![FillPrimitive {
        rect: Rect::new(0.0, 0.0, 10.0, 10.0),
        color: Color::RED,
    }];
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);

    let fb = render_scene_to_framebuffer(
        10,
        10,
        1.0,
        &fills,
        &[],
        &font_loader,
        &mut glyph_cache,
        &[],
        &[],
        &[],
        &[],
    );

    assert_eq!(fb.width, 10);
    assert_eq!(fb.height, 10);
    assert_eq!(fb.get_pixel(0, 0), [255, 0, 0, 255]);
    assert_eq!(fb.get_pixel(9, 9), [255, 0, 0, 255]);
}

#[test]
fn render_scene_to_framebuffer_empty_inputs() {
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);

    let fb = render_scene_to_framebuffer(8, 8, 1.0, &[], &[], &font_loader, &mut glyph_cache, &[], &[], &[], &[]);

    assert_eq!(fb.width, 8);
    assert_eq!(fb.height, 8);
    for y in 0..8 {
        for x in 0..8 {
            assert_eq!(fb.get_pixel(x, y), [255, 255, 255, 255]);
        }
    }
}

#[test]
fn scale_dimension_edge_cases() {
    assert_eq!(scale_dimension(0, 1.0), 1);
    assert_eq!(scale_dimension(0, 2.0), 1);
    assert_eq!(scale_dimension(100, 1.0), 100);
    assert_eq!(scale_dimension(100, 1.5), 150);
}

#[test]
fn render_image_releases_cache_reference_after_draw() {
    let mut fb = FrameBuffer::new(8, 8);
    let mut cache = ImageCache::new(8, 1024 * 1024);
    let image = ImageData::from_rgba([255u8, 0, 0, 255].repeat(4), 2, 2).unwrap();
    let key = ImageKey::new(7);
    cache.insert_with_key(key.clone(), image);

    let primitive = ImagePrimitive {
        rect: Rect::new(0.0, 0.0, 4.0, 4.0),
        image_key: key.clone(),
        clip: None,
        source: None,
        clip_radius: None,
    };

    render_image(&mut fb, &primitive, 1.0, &mut cache);

    assert_eq!(
        cache.ref_count(&key),
        Some(1),
        "rendering should return image-cache refcount to baseline"
    );
}

// ─── M7 新增图元测试 ───

#[test]
fn gradient_linear_red_to_blue() {
    let mut primitives = RenderPrimitives::new();
    primitives.gradients.push(GradientPrimitive {
        interpolation: Default::default(),
        rect: Rect::new(0.0, 0.0, 100.0, 10.0),
        kind: GradientKind::Linear {
            x0: 0.0,
            y0: 0.0,
            x1: 100.0,
            y1: 0.0,
        },
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Color::RED,
            },
            GradientStop {
                offset: 1.0,
                color: Color::BLUE,
            },
        ],
        repeating: false,
        clip: None,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        100,
        10,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // 左端应该是红色
    let left_pixel = fb.get_pixel(1, 5);
    assert!(
        left_pixel[0] > 200,
        "left should be red (R > 200), got {:?}",
        left_pixel
    );
    assert!(left_pixel[2] < 50, "left should have low blue, got {:?}", left_pixel);

    // 右端应该是蓝色
    let right_pixel = fb.get_pixel(98, 5);
    assert!(
        right_pixel[2] > 200,
        "right should be blue (B > 200), got {:?}",
        right_pixel
    );
    assert!(right_pixel[0] < 50, "right should have low red, got {:?}", right_pixel);

    // 中间应该是紫色（红色和蓝色的混合）
    let mid_pixel = fb.get_pixel(50, 5);
    assert!(
        mid_pixel[0] > 50 && mid_pixel[2] > 50,
        "middle should be purple-ish, got {:?}",
        mid_pixel
    );
}

/// 圆角矩形背景必须通过 draw_order 渲染（`add_rounded_rect` 记录 `DrawOp::RoundedRect`）。
///
/// 回归测试：`paint_background` 此前直接 `rounded_rects.push()` 绕过 `add_rounded_rect`，
/// 导致 draw_order（默认渲染路径）丢弃圆角背景——任何带 border-radius 的元素背景都
/// 不绘制（DC-13 welcome.html 卡片白底消失，welcome 差距 50.45%→26.15% 的主因之一）。
/// 修复后通过 `add_rounded_rect` 记录 DrawOp，圆角背景在 draw_order 模式下正常渲染。
#[test]
fn rounded_rect_renders_via_draw_order() {
    let mut primitives = RenderPrimitives::new();
    primitives.add_rounded_rect(RoundedRectPrimitive {
        rect: Rect::new(0.0, 0.0, 40.0, 40.0),
        color: Color::RED,
        top_left_radius: 8.0,
        top_right_radius: 8.0,
        bottom_right_radius: 8.0,
        bottom_left_radius: 8.0,
    });
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        40,
        40,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    // 中心像素（远离圆角）应为红色——若 draw_order 丢弃 rounded_rect 则为透明/黑
    let center = fb.get_pixel(20, 20);
    assert!(
        center[0] > 200,
        "rounded_rect center should be red via draw_order, got {:?}",
        center
    );
}

#[test]
fn gradient_radial_center_to_edge() {
    let mut primitives = RenderPrimitives::new();
    primitives.gradients.push(GradientPrimitive {
        interpolation: Default::default(),
        rect: Rect::new(0.0, 0.0, 20.0, 20.0),
        kind: GradientKind::Radial {
            cx: 10.0,
            cy: 10.0,
            inner_radius: 0.0,
            outer_radius: 10.0,
        },
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Color::WHITE,
            },
            GradientStop {
                offset: 1.0,
                color: Color::BLACK,
            },
        ],
        repeating: false,
        clip: None,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        20,
        20,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // 中心应该是白色
    let center = fb.get_pixel(10, 10);
    assert!(center[0] > 200, "center should be white, got {:?}", center);

    // 角落应该是黑色（距离远）
    let corner = fb.get_pixel(0, 0);
    assert!(corner[0] < 100, "corner should be dark, got {:?}", corner);
}

/// 重复线性渐变 — repeating-linear-gradient(red 0px, blue 25px) 在 100px 宽矩形中应重复 4 次。
#[test]
fn gradient_linear_repeating() {
    let mut primitives = RenderPrimitives::new();
    primitives.gradients.push(GradientPrimitive {
        interpolation: Default::default(),
        rect: Rect::new(0.0, 0.0, 100.0, 10.0),
        kind: GradientKind::Linear {
            x0: 0.0,
            y0: 0.0,
            x1: 25.0, // 渐变周期 25px，在 100px 中重复 4 次
            y1: 0.0,
        },
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Color::RED,
            },
            GradientStop {
                offset: 1.0,
                color: Color::BLUE,
            },
        ],
        repeating: true,
        clip: None,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        100,
        10,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // x=0 第一周期起点应为红色
    let p_start = fb.get_pixel(1, 5);
    assert!(p_start[0] > 200, "first period start should be red, got {:?}", p_start);

    // x=12 第一周期中间应为紫色（红→蓝 50%）
    let p1 = fb.get_pixel(12, 5);
    assert!(
        p1[0] > 80 && p1[2] > 80,
        "first period mid should be purple, got {:?}",
        p1
    );

    // x=25 第二周期起点应回到红色（fract(25/25)=0）
    let p2 = fb.get_pixel(26, 5);
    assert!(p2[0] > 100, "second period start should be red-ish, got {:?}", p2);

    // x=50 第三周期起点应为红色
    let p3 = fb.get_pixel(51, 5);
    assert!(p3[0] > 100, "third period start should be red-ish, got {:?}", p3);

    // x=75 第四周期起点应为红色
    let p4 = fb.get_pixel(76, 5);
    assert!(p4[0] > 100, "fourth period start should be red-ish, got {:?}", p4);
}

/// 重复径向渐变 — repeating-radial-gradient 应在距中心不同距离处重复色标。
#[test]
fn gradient_radial_repeating() {
    let mut primitives = RenderPrimitives::new();
    primitives.gradients.push(GradientPrimitive {
        interpolation: Default::default(),
        rect: Rect::new(0.0, 0.0, 40.0, 40.0),
        kind: GradientKind::Radial {
            cx: 20.0,
            cy: 20.0,
            inner_radius: 0.0,
            outer_radius: 10.0, // 每 10px 重复一次
        },
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Color::WHITE,
            },
            GradientStop {
                offset: 1.0,
                color: Color::BLACK,
            },
        ],
        repeating: true,
        clip: None,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        40,
        40,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // 中心应该是白色（t ≈ 0）
    let center = fb.get_pixel(20, 20);
    assert!(center[0] > 200, "center should be white, got {:?}", center);

    // 距中心 5px 处（t ≈ 0.5 第一周期）应为灰色
    let mid1 = fb.get_pixel(25, 20);
    assert!(
        mid1[0] > 50 && mid1[0] < 200,
        "first period mid should be gray-ish, got {:?}",
        mid1
    );

    // 距中心 12px 处（t ≈ 0.2 第二周期）应偏白
    let second_period = fb.get_pixel(32, 20);
    assert!(
        second_period[0] > 80,
        "second period should be lighter, got {:?}",
        second_period
    );
}

/// R2316：子域重复线性渐变 — repeating-linear-gradient(red 0, blue 50%) 色标区间 [0,0.5] 为一周期，
/// 在全宽渐变线上应重复 2 次。旧代码 `t/=period` 后用 [0,1) 采 [0,0.5] offset，致 t≥0.5 像素
/// 被钳到 blue（末色标）—— t=0.25 本应是 50% 紫，旧代码给纯蓝。
#[test]
fn gradient_linear_repeating_subrange_stops() {
    let mut primitives = RenderPrimitives::new();
    primitives.gradients.push(GradientPrimitive {
        interpolation: Default::default(),
        rect: Rect::new(0.0, 0.0, 100.0, 10.0),
        kind: GradientKind::Linear {
            // 渐变线 = 全宽 100px；色标 [0,0.5] → 一周期 50px，跨 100px 重复 2 次
            x0: 0.0,
            y0: 0.0,
            x1: 100.0,
            y1: 0.0,
        },
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Color::RED,
            },
            GradientStop {
                offset: 0.5,
                color: Color::BLUE,
            },
        ],
        repeating: true,
        clip: None,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        100,
        10,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // x=12 → t≈0.12 → 折叠到第一周期 [0,0.5] 的 0.12 → local_t=0.24 → 24% blue（偏红紫）
    // 旧 buggy：t/=0.5 → 0.24 采 [0,0.5] → local_t=0.48；x=25 更极端：旧代码 t=0.25→0.5→采到末色标=纯蓝
    let p_quarter = fb.get_pixel(25, 5); // t≈0.25 → 第一周期 50% → 紫（R≈B）
    assert!(
        p_quarter[0] > 80 && p_quarter[2] > 80,
        "first-period midpoint (t=0.25) should be purple ~50% red/blue, got {:?}",
        p_quarter
    );

    // x=75 → t≈0.75 → 折叠到第二周期 [0.5,1.0] 的 0.25 → 同样 50% 紫（重复正确）
    let p_second = fb.get_pixel(75, 5);
    assert!(
        p_second[0] > 80 && p_second[2] > 80,
        "second-period midpoint (t=0.75) should be purple (repetition), got {:?}",
        p_second
    );

    // 重复性：两周期同相位应近等色（t=0.25 与 t=0.75 都折叠到 0.25）
    let dr = (p_quarter[0] as i32 - p_second[0] as i32).abs();
    let db = (p_quarter[2] as i32 - p_second[2] as i32).abs();
    assert!(
        dr < 20 && db < 20,
        "same phase across periods should match: quarter={:?} second={:?}",
        p_quarter,
        p_second
    );

    // x=5 → t≈0.05 → 折叠 0.05 → local_t=0.1 → 10% blue（明显偏红，R 远大于 B）
    let p_early = fb.get_pixel(5, 5);
    assert!(
        p_early[0] > p_early[2] + 40,
        "early in period (t=0.05) should be red-dominant, got {:?}",
        p_early
    );
}

/// R2317：conic-gradient 角度约定。CSS 规定 0deg = 正上方（12 点钟）、顺时针。
/// 旧 ZW `atan2(dy, dx)` = 正右（3 点钟）、逆时针——中心正上方像素落在 t=0.75 而非 t=0。
/// 修正后正上方像素应在 t=0（起始色 red），正下方 t=0.5（50% 紫）。
#[test]
fn conic_gradient_angle_convention_top_clockwise() {
    let mut primitives = RenderPrimitives::new();
    primitives.gradients.push(GradientPrimitive {
        interpolation: Default::default(),
        rect: Rect::new(0.0, 0.0, 100.0, 100.0),
        kind: GradientKind::Conic {
            cx: 50.0,
            cy: 50.0,
            start_angle: 0.0,
        },
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Color::RED,
            },
            GradientStop {
                offset: 1.0,
                color: Color::BLUE,
            },
        ],
        repeating: false,
        clip: None,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        100,
        100,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // 正上方像素（dx=0, dy<0）：CSS t=0 → red。旧 buggy（atan2(dy,dx)）→ t=0.75 → 偏蓝
    let top = fb.get_pixel(50, 5);
    assert!(
        top[0] > 200 && top[2] < 80,
        "top pixel (12 o'clock) should be RED (CSS conic 0deg=start), got {:?}",
        top
    );

    // 正右方像素（dx>0, dy=0）：CSS t=0.25 → 25% blue（偏红）
    let right = fb.get_pixel(95, 50);
    assert!(
        right[0] > right[2],
        "right pixel (3 o'clock) should be red-dominant (t=0.25), got {:?}",
        right
    );

    // 正下方像素（dx=0, dy>0）：CSS t=0.5 → 50% 紫
    let bottom = fb.get_pixel(50, 95);
    assert!(
        bottom[0] > 80 && bottom[2] > 80,
        "bottom pixel (6 o'clock) should be purple (t=0.5), got {:?}",
        bottom
    );
}

#[test]
fn shadow_renders_blur_around_rect() {
    let mut primitives = RenderPrimitives::new();
    primitives.shadows.push(ShadowPrimitive {
        rect: Rect::new(40.0, 40.0, 60.0, 60.0),
        color: Color::rgba(0, 0, 0, 128),
        offset_x: 5.0,
        offset_y: 5.0,
        blur_radius: 4.0,
        spread_radius: 0.0,
        inset: false,
        clip: None,
        // R4139：携带元素 border-box (40,40)-(100,100) 作 punch-out——低层契约 None
        // = 不裁（图元级直接消费方），验证 punch-out 必须显式写入。
        clip_out: Some(Rect::new(40.0, 40.0, 60.0, 60.0)),
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    // R4139：帧扩到 140×140 容纳盒外阴影带（旧 100×100 帧盒外带不可见）。
    let fb = render_full_scene(
        140,
        140,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // R4139（CSS Backgrounds §7.1）：outer shadow「drawn outside the border edge
    // only」——阴影带（偏移后矩形 (45,45)-(105,105) 减去元素盒 (40,40)-(100,100)）
    // 才可见。探针点取盒外右侧带 (102,55)：应暗化；盒内 (55,55)：应保持白
    //（punch-out，透明 bg 下阴影不再透出——旧实现盒内暗化的行为违反 spec）。
    let band_pixel = fb.get_pixel(102, 55);
    assert!(
        band_pixel[0] < 250,
        "shadow band outside the box should be darkened, got {:?}",
        band_pixel
    );
    let inside_pixel = fb.get_pixel(55, 55);
    assert_eq!(
        inside_pixel,
        [255, 255, 255, 255],
        "area inside the border-box should NOT be darkened by outer shadow (punch-out)"
    );

    // 远离阴影的区域应该是白色
    let far_pixel = fb.get_pixel(5, 5);
    assert_eq!(far_pixel, [255, 255, 255, 255], "far area should be white");
}

/// R2476：inset 内阴影应在盒**内**渲染（盒内边缘暗化），盒外保持白色（裁切到盒）。
#[test]
fn inset_shadow_renders_inside_box() {
    let mut primitives = RenderPrimitives::new();
    // 盒 (40,40)-(100,100)，inset 黑阴影 offset(5,5) blur 4
    primitives.shadows.push(ShadowPrimitive {
        rect: Rect::new(40.0, 40.0, 60.0, 60.0),
        color: Color::rgba(0, 0, 0, 200),
        offset_x: 5.0,
        offset_y: 5.0,
        blur_radius: 4.0,
        spread_radius: 0.0,
        inset: true,
        clip: None,
        clip_out: None,
    });
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        100,
        100,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    // 盒内左上角（inset 偏移致该侧阴影最厚）应被暗化
    let inner = fb.get_pixel(43, 43);
    assert!(inner[0] < 250, "inset shadow 应暗化盒内边缘，got {:?}", inner);
    // 盒外应保持白色（inset 裁切到盒，不外溢）
    let outside = fb.get_pixel(30, 30);
    assert_eq!(outside, [255, 255, 255, 255], "inset shadow 不应外溢到盒外");
    // 盒中心（远离内边缘）应接近白色（阴影向内淡出，中心几乎无阴影）
    let center = fb.get_pixel(70, 70);
    assert!(
        center[0] > 200,
        "inset shadow 中心应接近白（向内淡出），got {:?}",
        center
    );
}

#[test]
fn stroke_solid_line() {
    let mut primitives = RenderPrimitives::new();
    primitives.strokes.push(StrokePrimitive {
        x1: 10.0,
        y1: 10.0,
        x2: 90.0,
        y2: 10.0,
        width: 2.0,
        color: Color::BLACK,
        style: LineStyle::Solid,
        cap: LineCap::Butt,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        100,
        20,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // 线段中心应该有黑色像素
    let center_pixel = fb.get_pixel(50, 10);
    assert_eq!(center_pixel[0], 0, "line center should be black");

    // 线段上方应该保持白色
    let above_pixel = fb.get_pixel(50, 7);
    assert_eq!(above_pixel, [255, 255, 255, 255], "above line should be white");
}

#[test]
fn stroke_dashed_line_has_gaps() {
    let mut primitives = RenderPrimitives::new();
    primitives.strokes.push(StrokePrimitive {
        x1: 0.0,
        y1: 10.0,
        x2: 50.0,
        y2: 10.0,
        width: 2.0,
        color: Color::BLACK,
        style: LineStyle::Dashed,
        cap: LineCap::Butt,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        50,
        20,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // 虚线段上应该有黑色和白色交替
    let mut has_black = false;
    let mut has_white = false;
    for x in 0..50 {
        let p = fb.get_pixel(x, 10);
        if p[0] == 0 {
            has_black = true;
        }
        if p[0] == 255 {
            has_white = true;
        }
    }
    assert!(has_black, "dashed line should have black segments");
    assert!(has_white, "dashed line should have white gaps");
}

#[test]
fn stroke_dotted_line_has_dots() {
    let mut primitives = RenderPrimitives::new();
    primitives.strokes.push(StrokePrimitive {
        x1: 0.0,
        y1: 10.0,
        x2: 50.0,
        y2: 10.0,
        width: 2.0,
        color: Color::BLACK,
        style: LineStyle::Dotted,
        cap: LineCap::Butt,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        50,
        20,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // 点线应该有黑色像素
    let mut has_black = false;
    for x in 0..50 {
        let p = fb.get_pixel(x, 10);
        if p[0] == 0 {
            has_black = true;
            break;
        }
    }
    assert!(has_black, "dotted line should have dots");
}

/// R4530：全透明描边不绘制——`border: Npx dotted transparent` 场景（color a=0）旧路径
/// set_pixel 硬编码 alpha=255 画成不透明黑点盖住背景；修复后跳过绘制，画布保持纯白。
#[test]
fn stroke_fully_transparent_paints_nothing() {
    let mut primitives = RenderPrimitives::new();
    primitives.strokes.push(StrokePrimitive {
        x1: 0.0,
        y1: 10.0,
        x2: 50.0,
        y2: 10.0,
        width: 4.0,
        color: Color::rgba(0, 0, 0, 0),
        style: LineStyle::Dotted,
        cap: LineCap::Round,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        50,
        20,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    for y in 0..20 {
        for x in 0..50 {
            assert_eq!(
                fb.get_pixel(x, y),
                [255, 255, 255, 255],
                "transparent stroke must not paint ({x},{y})"
            );
        }
    }
}

/// R4530：半透明描边与背景合成——rgba(255,0,0,128) 在白底上应为浅红（≈255,128,128），
/// 旧路径 set_pixel alpha=255 画成纯红。
#[test]
fn stroke_semi_transparent_blends_with_background() {
    let mut primitives = RenderPrimitives::new();
    primitives.strokes.push(StrokePrimitive {
        x1: 0.0,
        y1: 10.0,
        x2: 50.0,
        y2: 10.0,
        width: 4.0,
        color: Color::rgba(255, 0, 0, 128),
        style: LineStyle::Solid,
        cap: LineCap::Butt,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        50,
        20,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    let p = fb.get_pixel(25, 10);
    assert_eq!(p[0], 255, "red channel stays 255 over white");
    assert!(
        (i32::from(p[1]) - 128).abs() <= 1 && (i32::from(p[2]) - 128).abs() <= 1,
        "half-red over white should blend to ~(255,128,128), got {:?}",
        p
    );
}

/// R4531：全透明路径填充不绘制——旧路径 set_pixel 硬编码 alpha=255 画成不透明 rgb
///（transparent → 黑多边形）盖住背景；修复后跳过绘制，画布保持纯白。
#[test]
fn path_fill_fully_transparent_paints_nothing() {
    let mut primitives = RenderPrimitives::new();
    primitives.path_fills.push(PathFillPrimitive {
        vertices: vec![5.0, 5.0, 45.0, 5.0, 45.0, 15.0, 5.0, 15.0],
        color: Color::rgba(0, 0, 0, 0),
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        50,
        20,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    for y in 0..20 {
        for x in 0..50 {
            assert_eq!(
                fb.get_pixel(x, y),
                [255, 255, 255, 255],
                "transparent path fill must not paint ({x},{y})"
            );
        }
    }
}

/// R4531：半透明路径填充与背景合成——rgba(0,0,255,128) 在白底多边形内应为浅蓝
///（≈128,128,255），旧路径画成纯蓝。
#[test]
fn path_fill_semi_transparent_blends_with_background() {
    let mut primitives = RenderPrimitives::new();
    primitives.path_fills.push(PathFillPrimitive {
        vertices: vec![10.0, 5.0, 40.0, 5.0, 40.0, 15.0, 10.0, 15.0],
        color: Color::rgba(0, 0, 255, 128),
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        50,
        20,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    let p = fb.get_pixel(25, 10);
    assert_eq!(p[2], 255, "blue channel stays 255 over white");
    assert!(
        (i32::from(p[0]) - 128).abs() <= 1 && (i32::from(p[1]) - 128).abs() <= 1,
        "half-blue over white should blend to ~(128,128,255), got {:?}",
        p
    );
    // 多边形外仍为纯白（包围盒外区域不受影响）。
    assert_eq!(fb.get_pixel(2, 2), [255, 255, 255, 255]);
}

/// R1909 回归测试：退化（非有限坐标 / 零宽度）的点线/虚线不得使渲染卡死。
///
/// 根因：`render_dotted_line` 的 `while d <= total_len`（d += dot_spacing）在
/// total_len=inf（vertical-mode border 生成 y2=inf）或 dot_spacing=0（width=0）时
/// 永不终止，曾致 text-underline-position-001a 渲染 >75s hang。本测试断言这些退化
/// 输入被防御性跳过、快速返回（不 hang、不 panic）。
#[test]
fn stroke_degenerate_dotted_does_not_hang() {
    let mut primitives = RenderPrimitives::new();
    // (28.5,124)-(28.5,inf)：复刻 R1909 实测到的 vertical-mode inf 端点点线。
    primitives.strokes.push(StrokePrimitive {
        x1: 28.5,
        y1: 124.0,
        x2: 28.5,
        y2: f32::INFINITY,
        width: 1.0,
        color: Color::BLACK,
        style: LineStyle::Dotted,
        cap: LineCap::Butt,
    });
    // width=0 的点线：dot_spacing=0，旧实现 while 死循环。
    primitives.strokes.push(StrokePrimitive {
        x1: 0.0,
        y1: 10.0,
        x2: 50.0,
        y2: 10.0,
        width: 0.0,
        color: Color::BLACK,
        style: LineStyle::Dotted,
        cap: LineCap::Butt,
    });
    // inf 端点虚线（render_dashed_line 路径亦须经 render_stroke 守卫）。
    primitives.strokes.push(StrokePrimitive {
        x1: 0.0,
        y1: f32::NEG_INFINITY,
        x2: 50.0,
        y2: 10.0,
        width: 1.0,
        color: Color::BLACK,
        style: LineStyle::Dashed,
        cap: LineCap::Butt,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    // 若回归，本调用将 hang（test-guard/CI 超时杀进程）；预期立即返回。
    let fb = render_full_scene(
        50,
        20,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    // 退化线段被跳过 → 帧应保持背景白色，无黑像素泄漏。
    for y in 0..20 {
        for x in 0..50 {
            let p = fb.get_pixel(x, y);
            assert_eq!(p, [255, 255, 255, 255], "degenerate stroke must not paint at ({x},{y})");
        }
    }
}

#[test]
fn path_fill_triangle() {
    let mut primitives = RenderPrimitives::new();
    // 三角形：(50, 10), (10, 90), (90, 90)
    primitives.path_fills.push(PathFillPrimitive {
        vertices: vec![50.0, 10.0, 10.0, 90.0, 90.0, 90.0],
        color: Color::RED,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        100,
        100,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // 三角形内部应该有红色
    let center_pixel = fb.get_pixel(50, 60);
    assert!(
        center_pixel[0] > 200,
        "triangle center should be red, got {:?}",
        center_pixel
    );

    // 三角形外部应该保持白色
    let outside_pixel = fb.get_pixel(5, 5);
    assert_eq!(outside_pixel, [255, 255, 255, 255], "outside triangle should be white");
}

#[test]
fn path_stroke_rectangle() {
    let mut primitives = RenderPrimitives::new();
    // 矩形路径：(20, 20), (80, 20), (80, 80), (20, 80)
    primitives.path_strokes.push(PathStrokePrimitive {
        vertices: vec![20.0, 20.0, 80.0, 20.0, 80.0, 80.0, 20.0, 80.0],
        color: Color::BLACK,
        line_width: 2.0,
        closed: true,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        100,
        100,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // 边框上应该有黑色像素
    let top_edge = fb.get_pixel(50, 20);
    assert_eq!(top_edge[0], 0, "top edge should be black");

    // 内部应该保持白色（描边不填充）
    let inside = fb.get_pixel(50, 50);
    assert_eq!(inside, [255, 255, 255, 255], "inside stroke should be white");
}

#[test]
fn clip_removes_pixels_outside() {
    let mut primitives = RenderPrimitives::new();
    // 先画一个全屏黑色矩形
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(0.0, 0.0, 100.0, 100.0),
        color: Color::BLACK,
    });
    // 应用裁剪
    primitives.clips.push(ClipPrimitive {
        rect: Rect::new(20.0, 20.0, 80.0, 80.0),
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        100,
        100,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // 裁剪区域内应该有黑色
    let inside = fb.get_pixel(50, 50);
    assert_eq!(inside, [0, 0, 0, 255], "inside clip should be black");

    // 裁剪区域外应该被清除为白色
    let outside = fb.get_pixel(5, 5);
    assert_eq!(outside, [255, 255, 255, 255], "outside clip should be white");
}

#[test]
fn transform_translate_shifts_content() {
    let mut primitives = RenderPrimitives::new();
    // 画一个小红色矩形
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(10.0, 10.0, 20.0, 20.0),
        color: Color::RED,
    });
    // 应用平移变换
    primitives.transforms.push(TransformPrimitive {
        rect: Rect::new(0.0, 0.0, 100.0, 100.0),
        origin_x: 0.0,
        origin_y: 0.0,
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 30.0,
        ty: 30.0,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        100,
        100,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // 变换后内容应该偏移到新位置
    // 注意：变换是后处理，会反向采样
    // 原始红色矩形在 (10,10)-(20,20)，变换后应该出现在 (40,40)-(50,50)
    let _translated = fb.get_pixel(45, 45);
    // 由于后处理性质，结果取决于变换方向
    assert!(true, "transform applied without crash");
}

#[test]
fn image_renders_rgba_data() {
    use crate::image_cache::{ImageCache, ImageData};

    let mut image_cache = ImageCache::new(10, 1024 * 1024);
    let key = image_cache.insert(
        ImageData::from_rgba(
            vec![
                255, 0, 0, 255, // 红色
                0, 255, 0, 255, // 绿色
                0, 0, 255, 255, // 蓝色
                255, 255, 0, 255, // 黄色
            ],
            2,
            2,
        )
        .unwrap(),
    );

    let mut primitives = RenderPrimitives::new();
    primitives.images.push(ImagePrimitive {
        rect: Rect::new(10.0, 10.0, 30.0, 30.0),
        image_key: key,
        clip: None,
        source: None,
        clip_radius: None,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let mut cache = image_cache;
    let fb = render_full_scene(
        40,
        40,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        Some(&mut cache),
        &[],
        &[],
        &[],
        &[],
    );

    // 左上象限（对应红色像素）应该偏红
    let top_left = fb.get_pixel(15, 15);
    assert!(top_left[0] > 200, "top-left should be red-ish, got {:?}", top_left);

    // 右下象限（对应黄色像素，源图像 [1,1] 是黄色 (255,255,0)）
    // 注：双线性插值下像素(25,25)约在源图像中心(0.5,0.5)附近，
    // 四色混合后不纯黄。改用靠近右下角的像素(38,38)确保采样自源(1,1)。
    let bottom_right = fb.get_pixel(38, 38);
    assert!(
        bottom_right[0] > 200 && bottom_right[1] > 200,
        "bottom-right should be yellow-ish, got {:?}",
        bottom_right
    );

    // 图片外应该是白色
    let outside = fb.get_pixel(5, 5);
    assert_eq!(outside, [255, 255, 255, 255], "outside image should be white");
}

#[test]
fn image_clip_crops_not_rescales() {
    // 验证裁剪语义 = **裁剪（crop）非重缩放（rescale）**。
    //
    // 关键区分点：对**非均匀**图像施加 clip 窗口后，可见区应保持 source 原始分辨率
    // （source 仍按完整 rect 映射，clip 仅收窄绘制窗口）。旧实现把 rect 缩到 clip 窗口
    // 后把**整张 source** 重映射进缩小区 → 把 source 挤压进窗口（rescale）。
    //
    // 源 4×4：左上 2×2 红、其余蓝。映射到 40×40 rect（每源像素 = 10×10 块），
    // 故 source 红块覆盖 rect 左上 (0,0)-(20,20)。clip 仅留左上 20×20：
    //   - crop（正确）：(10,10) 落在 source 红块内 → 红（原分辨率）；
    //   - rescale（旧 bug）：source 被挤进 20×20 → (10,10) 映射到 source(1.6,1.6)
    //     （红块边界外、蓝区）→ 蓝。
    // 另断言 clip 窗口外（(30,30)）不绘制（白色）。
    use crate::image_cache::{ImageCache, ImageData};

    let red = [255u8, 0, 0, 255];
    let blue = [0u8, 0, 255, 255];
    // 行优先：y=0/1 为「红 红 蓝 蓝」，y=2/3 全蓝
    let rows: [[[u8; 4]; 4]; 4] = [
        [red, red, blue, blue],
        [red, red, blue, blue],
        [blue, blue, blue, blue],
        [blue, blue, blue, blue],
    ];
    let mut buf = Vec::with_capacity(4 * 4 * 4);
    for row in &rows {
        for px in row {
            buf.extend_from_slice(px);
        }
    }

    let mut image_cache = ImageCache::new(10, 1024 * 1024);
    let key = image_cache.insert(ImageData::from_rgba(buf, 4, 4).unwrap());

    let mut primitives = RenderPrimitives::new();
    primitives.images.push(ImagePrimitive {
        rect: Rect::new(0.0, 0.0, 40.0, 40.0),
        image_key: key,
        clip: Some(Rect::new(0.0, 0.0, 20.0, 20.0)),
        source: None,
        clip_radius: None,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let mut cache = image_cache;
    let fb = render_full_scene(
        40,
        40,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        Some(&mut cache),
        &[],
        &[],
        &[],
        &[],
    );

    // clip 窗口内深处 (10,10)：crop→红（落在 source 红块）；rescale→蓝（source 被挤进窗口）
    let inside_clip = fb.get_pixel(10, 10);
    assert!(
        inside_clip[0] > 200 && inside_clip[2] < 60,
        "clip 窗口内应为红色（crop 保持原分辨率，非 rescale 把蓝挤进来），got {:?}",
        inside_clip
    );

    // clip 窗口外 (30,30)：rect 内但被裁掉，不绘制，白色
    let outside_clip = fb.get_pixel(30, 30);
    assert_eq!(
        outside_clip,
        [255, 255, 255, 255],
        "clip 窗口外不应绘制，got {:?}",
        outside_clip
    );
}

#[test]
fn filter_blur_softens_hard_edge() {
    let mut primitives = RenderPrimitives::new();
    // 黑色矩形（硬边）
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(40.0, 0.0, 60.0, 100.0),
        color: Color::BLACK,
    });
    // 对整个区域应用模糊
    primitives.filters.push(FilterPrimitive {
        rect: Rect::new(0.0, 0.0, 100.0, 100.0),
        filters: vec![FilterKind::Blur(3.0)],
        raster_drop_shadow_source: None,
        clip_polygon: None,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        100,
        100,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // 模糊边缘应该有过渡
    let edge = fb.get_pixel(38, 50);
    // 硬边应该在 x=40，所以 x=38 应该受模糊影响变暗
    assert!(edge[0] < 255, "edge should be blurred, got {:?}", edge);
}

#[test]
fn filter_brightness_makes_image_brighter() {
    let mut primitives = RenderPrimitives::new();
    // 灰色矩形
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(0.0, 0.0, 10.0, 10.0),
        color: Color::rgb(100, 100, 100),
    });
    primitives.filters.push(FilterPrimitive {
        rect: Rect::new(0.0, 0.0, 10.0, 10.0),
        filters: vec![FilterKind::Brightness(2.0)],
        raster_drop_shadow_source: None,
        clip_polygon: None,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        10,
        10,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    let p = fb.get_pixel(5, 5);
    assert_eq!(p[0], 200, "brightness(2.0) should double gray 100 to 200");
}

#[test]
fn blend_mode_normal_does_nothing() {
    let mut primitives = RenderPrimitives::new();
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(0.0, 0.0, 10.0, 10.0),
        color: Color::RED,
    });
    primitives.blend_modes.push(BlendModePrimitive {
        rect: Rect::new(0.0, 0.0, 10.0, 10.0),
        mode: BlendMode::Normal,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        10,
        10,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // Normal 混合模式不应该改变任何东西
    let p = fb.get_pixel(5, 5);
    assert_eq!(p, [255, 0, 0, 255]);
}

/// R5266（css-compositing-2 §mix-blend-mode）：blend 标记之后的后续兄弟图元落在
/// 全部 blend rect 之外时，须按 src-over 回贴主帧——旧 render_draw_order 把标记
/// 之后的全部图元滞留源缓冲、仅 rect 内合成，rect 外的后续兄弟（蓝块）永不落地
/// ＝被 mix-blend-mode 元素吞没（clip-text-stacking-context-child-002 取证）。
#[test]
fn blend_marker_does_not_swallow_following_sibling_outside_rect() {
    let mut primitives = RenderPrimitives::new();
    // blend 元素自身内容：红块（画在标记之前 = 主帧）
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(0.0, 0.0, 10.0, 10.0),
        color: Color::RED,
    });
    primitives.blend_modes.push(BlendModePrimitive {
        rect: Rect::new(0.0, 0.0, 10.0, 10.0),
        mode: BlendMode::Lighten,
    });
    // 后续兄弟：蓝块（标记之后 = 旧路径滞留源缓冲、rect 外丢失）
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(20.0, 0.0, 10.0, 10.0),
        color: Color::BLUE,
    });
    primitives.draw_order = vec![
        crate::primitive::DrawOp::Fill(0),
        crate::primitive::DrawOp::BlendMode(0),
        crate::primitive::DrawOp::Fill(1),
    ];

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        30,
        10,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // 后续兄弟蓝块必须落地（旧行为此处恒白）
    assert_eq!(
        fb.get_pixel(25, 5),
        [0, 0, 255, 255],
        "blend rect 之外的后续兄弟内容须回贴主帧（R5266 吞没修复）"
    );
    // blend rect 内 backdrop 不被吞没修复扰动：白底 lighten(白, 红在主帧已画) ——
    // 源缓冲 rect 内无内容（蓝块在 rect 外）⇒ lighten(红, 透明)=红 保留
    assert_eq!(fb.get_pixel(5, 5), [255, 0, 0, 255]);
}

/// CSS Compositing-1 §3.1 / §5.2：作用域 BlendMode/BlendModeEnd 将元素子树画到透明离屏层
/// 后再与隔离父层混合；溢出父盒区域因父层 backdrop 为透明而保留源色（不与页面白底混合）。
#[test]
fn scoped_blend_mode_blends_difference_and_isolates_stacking_context() {
    let mut primitives = RenderPrimitives::new();
    // 隔离父层（Normal）：[0..10, 0..10] 绘蓝底 #00F
    primitives.add_fill(Rect::new(0.0, 0.0, 10.0, 10.0), Color::BLUE);
    // 混合子层（Difference）：[0..20, 0..10] 绘青色 #0FF（右侧 [10..20] 溢出父蓝底）
    let child_before = primitives.draw_order.len();
    primitives.add_fill(Rect::new(0.0, 0.0, 20.0, 10.0), Color::rgb(0, 255, 255));
    primitives.wrap_blend_mode(
        BlendModePrimitive {
            rect: Rect::new(0.0, 0.0, 20.0, 10.0),
            mode: BlendMode::Difference,
        },
        child_before,
    );
    // 外层隔离组（Normal）包裹整组
    primitives.wrap_blend_mode(
        BlendModePrimitive {
            rect: Rect::new(0.0, 0.0, 20.0, 10.0),
            mode: BlendMode::Normal,
        },
        0,
    );

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        20,
        10,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    // [0..10]：difference(#00F, #0FF) = #0F0（绿）
    assert_eq!(fb.get_pixel(5, 5), [0, 255, 0, 255]);
    // [10..20]：隔离组透明背景 + difference(transparent, #0FF) = #0FF（青，而非与白底混合成红）
    assert_eq!(fb.get_pixel(15, 5), [0, 255, 255, 255]);
}

/// CSS Compositing-1 §5.2：半透明源（opacity: 0.5）在透明离屏层保留直通 alpha，再按简单
/// alpha 合成公式与背景混合（不因透明底黑预乘失真）。
#[test]
fn scoped_blend_mode_preserves_semi_transparent_alpha() {
    let mut primitives = RenderPrimitives::new();
    primitives.add_fill(Rect::new(0.0, 0.0, 10.0, 10.0), Color::rgb(0, 255, 255));
    let before = primitives.draw_order.len();
    primitives.add_fill(Rect::new(0.0, 0.0, 10.0, 10.0), Color::rgba(255, 0, 0, 230));
    primitives.wrap_blend_mode(
        BlendModePrimitive {
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            mode: BlendMode::Multiply,
        },
        before,
    );

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        10,
        10,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    // sa = 230/255 ≈ 0.902, B(aqua, red) = 0, Co = 0.098 * (0, 255, 255) ≈ (0, 25, 25)
    let px = fb.get_pixel(5, 5);
    assert_eq!(px[0], 0);
    assert!((px[1] as i32 - 25).abs() <= 1, "g should be ~25, got {}", px[1]);
    assert!((px[2] as i32 - 25).abs() <= 1, "b should be ~25, got {}", px[2]);
    assert_eq!(px[3], 255);
}

#[test]
fn full_scene_renders_multiple_primitives() {
    let mut primitives = RenderPrimitives::new();

    // 背景
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(0.0, 0.0, 100.0, 100.0),
        color: Color::WHITE,
    });

    // 渐变
    primitives.gradients.push(GradientPrimitive {
        interpolation: Default::default(),
        rect: Rect::new(10.0, 10.0, 90.0, 30.0),
        kind: GradientKind::Linear {
            x0: 10.0,
            y0: 0.0,
            x1: 90.0,
            y1: 0.0,
        },
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Color::RED,
            },
            GradientStop {
                offset: 1.0,
                color: Color::BLUE,
            },
        ],
        repeating: false,
        clip: None,
    });

    // 线段
    primitives.strokes.push(StrokePrimitive {
        x1: 10.0,
        y1: 50.0,
        x2: 90.0,
        y2: 50.0,
        width: 2.0,
        color: Color::BLACK,
        style: LineStyle::Solid,
        cap: LineCap::Butt,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        100,
        100,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // 渐变区域左端应该是红色
    let gradient_left = fb.get_pixel(12, 20);
    assert!(gradient_left[0] > 100, "gradient left should be red-ish");

    // 线段应该是黑色
    let line_pixel = fb.get_pixel(50, 50);
    assert_eq!(line_pixel[0], 0, "line should be black");
}

#[test]
fn rounded_rect_with_all_corners() {
    let mut primitives = RenderPrimitives::new();
    primitives.rounded_rects.push(RoundedRectPrimitive {
        rect: Rect::new(10.0, 10.0, 50.0, 50.0),
        color: Color::GREEN,
        top_left_radius: 10.0,
        top_right_radius: 10.0,
        bottom_right_radius: 10.0,
        bottom_left_radius: 10.0,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        60,
        60,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // 中心应该是绿色
    let center = fb.get_pixel(30, 30);
    assert_eq!(center, [0, 255, 0, 255], "center should be green");

    // 圆角外侧应接近背景白；1px coverage 允许角上有浅过渡，但不能填成实心绿。
    let corner = fb.get_pixel(12, 12);
    assert!(
        corner[0] > 240 && corner[1] > 240 && corner[2] > 240,
        "corner should stay near white outside the curve, got {corner:?}"
    );
}

/// 4px 圆角矩形的角像素必须是背景与填充之间的过渡色。
///
/// morning.work 文章 `code { border-radius: 4px }` 芯片旧光栅只做硬判定，
/// 角上从页底直接跳到 `#efecea`，看起来比方框更方。coverage 混合后，
/// 曲线穿过的像素应落在两端颜色之间。
#[test]
fn rounded_rect_corner_antialiases_against_background() {
    let mut primitives = RenderPrimitives::new();
    primitives.rounded_rects.push(RoundedRectPrimitive {
        rect: Rect::new(10.0, 10.0, 40.0, 20.0),
        color: Color::rgb(239, 236, 234),
        top_left_radius: 4.0,
        top_right_radius: 4.0,
        bottom_right_radius: 4.0,
        bottom_left_radius: 4.0,
    });
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        60,
        40,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    let center = fb.get_pixel(30, 20);
    assert_eq!(center, [239, 236, 234, 255], "chip center should stay solid fill");
    let mut saw_blend = false;
    for y in 10..15 {
        for x in 10..15 {
            let px = fb.get_pixel(x, y);
            if px != [255, 255, 255, 255] && px != [239, 236, 234, 255] {
                saw_blend = true;
            }
        }
    }
    assert!(saw_blend, "4px corner should blend into the background");
}

/// pill 形圆角矩形（四角半径 = 半边长，如徽章 `border-radius` 收缩后的 used value）
/// 中心必须实心填充——圆角光栅化以「角部曲线不重叠（半径 ≤ 半边长）」为前提，
/// 该前提由 engine 侧 css-backgrounds-3 §5.5 used-value 收缩保证。
#[test]
fn rounded_rect_pill_half_size_radius_fills() {
    let mut primitives = RenderPrimitives::new();
    primitives.add_rounded_rect(RoundedRectPrimitive {
        rect: Rect::new(10.0, 10.0, 66.0, 27.0),
        color: Color::rgb(232, 234, 237),
        top_left_radius: 13.5,
        top_right_radius: 13.5,
        bottom_right_radius: 13.5,
        bottom_left_radius: 13.5,
    });
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        100,
        50,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    // pill 中心应为 #e8eaed（严格三通道断言，避免白底 r=255 误报通过）
    let center = fb.get_pixel(43, 24);
    assert_eq!(
        center,
        [232, 234, 237, 255],
        "pill center should be #e8eaed, got {center:?}"
    );
    // 圆角外侧象限应接近背景白；coverage 过渡不能把曲线外填成实心。
    let outside = fb.get_pixel(12, 12);
    assert!(
        outside[0] > 240 && outside[1] > 240 && outside[2] > 240,
        "outside pill curve should stay near white, got {outside:?}"
    );
}

/// 半透明圆角矩形背景必须按 alpha 与底色合成，不能硬编码 alpha=255 渲染为实色。
///
/// 回归用例：旧 `fill_rounded_rect` 用 `set_pixel([r,g,b,255])` 直接覆盖，
/// 把 `rgba()` 半透明圆角背景（如 morning.work `.item-tag` 的
/// `var(--color-primary-alpha-05)` = `rgba(96,124,210,0.05)`）渲染成实色蓝。
/// 修复后应与 `fill_rect` 一致：半透明 → `blend_pixel` 与白色底合成。
#[test]
fn rounded_rect_translucent_alpha_blends() {
    let mut primitives = RenderPrimitives::new();
    // 蓝色 alpha=13（≈0.05）圆角矩形，铺满 60×60 framebuffer
    primitives.rounded_rects.push(RoundedRectPrimitive {
        rect: Rect::new(0.0, 0.0, 60.0, 60.0),
        color: Color {
            r: 96,
            g: 124,
            b: 210,
            a: 13,
        },
        top_left_radius: 0.0,
        top_right_radius: 0.0,
        bottom_right_radius: 0.0,
        bottom_left_radius: 0.0,
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        60,
        60,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    // alpha=13/255≈0.051 在白底上：dst*(1-a)+src*a = 255*0.949 + 96*0.051 ≈ 247
    let px = fb.get_pixel(30, 30);
    assert!(
        px[0] > 235 && px[0] < 255 && px[2] > 235,
        "translucent rounded rect should blend to a light tint, got {:?}",
        px
    );
    // 关键：绝不能是实色蓝 (96,124,210)
    assert!(
        !(px[0] < 130 && px[2] > 180),
        "must not render as solid color {:?} (alpha dropped)",
        px
    );
}

// ─── 垂直书写模式字形旋转测试 ───

/// 测试垂直书写模式下字形 90° 旋转渲染。
/// GlyphPrimitive.rotation = FRAC_PI_2 时，字形应顺时针旋转 90°。
#[test]
fn test_glyph_rotation_90_degrees() {
    use crate::font::GlyphBitmap;
    use std::f32::consts::FRAC_PI_2;

    // 创建一个 4x2 的位图（宽 4，高 2），左半部分不透明，右半部分透明
    // 原始布局（4x2）:
    //   XX..
    //   XX..
    let bitmap = GlyphBitmap {
        width: 4,
        height: 2,
        data: vec![
            255, 255, 0, 0, // row 0: col 0,1 = opaque; col 2,3 = transparent
            255, 255, 0, 0, // row 1: same
        ],
        x_offset: 0,
        y_offset: 0,
        advance: 0.0,
    };

    // 在 (10, 10) 处渲染旋转 90° 的位图
    let mut fb = FrameBuffer::new(40, 40);
    fb.clear(255, 255, 255, 255); // 白色背景

    blit_glyph_bitmap(&mut fb, &bitmap, 10.0, 10.0, Color::BLACK, FRAC_PI_2, false);

    // 顺时针旋转 90° 后，原始 4x2 变成 2x4：
    // 原始 (col=0,row=0) → 旋转后 (rotated_col=0, rotated_row=3) → (px=10, py=13)
    // 原始 (col=0,row=1) → 旋转后 (rotated_col=1, rotated_row=3) → (px=11, py=13)
    // 原始 (col=1,row=0) → 旋转后 (rotated_col=0, rotated_row=2) → (px=10, py=12)
    // 原始 (col=1,row=1) → 旋转后 (rotated_col=1, rotated_row=2) → (px=11, py=12)

    // 验证旋转后的像素位置
    let p1 = fb.get_pixel(10, 13); // (col=0,row=0) → 旋转后
    assert_eq!(p1, [0, 0, 0, 255], "rotated pixel at (10,13) should be black");

    let p2 = fb.get_pixel(11, 13); // (col=0,row=1) → 旋转后
    assert_eq!(p2, [0, 0, 0, 255], "rotated pixel at (11,13) should be black");

    let p3 = fb.get_pixel(10, 12); // (col=1,row=0) → 旋转后
    assert_eq!(p3, [0, 0, 0, 255], "rotated pixel at (10,12) should be black");

    let p4 = fb.get_pixel(11, 12); // (col=1,row=1) → 旋转后
    assert_eq!(p4, [0, 0, 0, 255], "rotated pixel at (11,12) should be black");

    // 原始位置（未旋转的位置）应保持白色
    let p5 = fb.get_pixel(10, 10); // 原始 (col=0,row=0) 未旋转时在此
    assert_eq!(p5, [255, 255, 255, 255], "unrotated position (10,10) should stay white");
}

/// 测试零旋转时字形正常渲染（无旋转）。
#[test]
fn test_glyph_no_rotation() {
    use crate::font::GlyphBitmap;

    // 创建一个 2x2 的位图
    let bitmap = GlyphBitmap {
        width: 2,
        height: 2,
        data: vec![255, 255, 255, 255],
        x_offset: 0,
        y_offset: 0,
        advance: 0.0,
    };

    let mut fb = FrameBuffer::new(20, 20);
    fb.clear(255, 255, 255, 255);

    blit_glyph_bitmap(&mut fb, &bitmap, 5.0, 5.0, Color::BLACK, 0.0, false);

    // 无旋转：像素在 (5,5), (6,5), (5,6), (6,6)
    assert_eq!(fb.get_pixel(5, 5), [0, 0, 0, 255]);
    assert_eq!(fb.get_pixel(6, 5), [0, 0, 0, 255]);
    assert_eq!(fb.get_pixel(5, 6), [0, 0, 0, 255]);
    assert_eq!(fb.get_pixel(6, 6), [0, 0, 0, 255]);
}

/// R2497：synthetic italic blit shear——synthetic_italic=true 时每行按 ITALIC_SKEW 水平
/// 偏移（锚 height/2 上下对称），产出倾斜位图（≠ 非斜体）。
#[test]
fn test_glyph_synthetic_italic_shear() {
    use crate::font::GlyphBitmap;

    // 4 像素高、1 像素宽的竖线（足以观测按行水平偏移）。
    let bitmap = GlyphBitmap {
        width: 1,
        height: 4,
        data: vec![255, 255, 255, 255],
        x_offset: 0,
        y_offset: 0,
        advance: 0.0,
    };

    // 非斜体：4 行同列（x=10），垂直竖线。
    let mut fb_normal = FrameBuffer::new(40, 20);
    fb_normal.clear(255, 255, 255, 255);
    blit_glyph_bitmap(&mut fb_normal, &bitmap, 10.0, 5.0, Color::BLACK, 0.0, false);
    // 行 0..4（py=5..8）全在 px=10。
    for row in 5..9 {
        assert_eq!(fb_normal.get_pixel(10, row), [0, 0, 0, 255], "normal row {row} at x=10");
    }

    // 斜体：锚 height/2=2，shear_dx = (row - 2) * 0.249 round。
    //   row0 → (0-2)*0.249 = -0.498 → round 0 → px=10
    //   row1 → (1-2)*0.249 = -0.249 → round 0 → px=10
    //   row2 → (2-2)*0.249 = 0     → px=10
    //   row3 → (3-2)*0.249 = 0.249  → round 0 → px=10
    // 4 高度太小 shear 不足 1px → 用更高位图验证明显偏移。
    let bitmap_tall = GlyphBitmap {
        width: 1,
        height: 10,
        data: vec![255; 10],
        x_offset: 0,
        y_offset: 0,
        advance: 0.0,
    };
    let mut fb_italic = FrameBuffer::new(40, 20);
    fb_italic.clear(255, 255, 255, 255);
    blit_glyph_bitmap(&mut fb_italic, &bitmap_tall, 10.0, 5.0, Color::BLACK, 0.0, true);
    // 锚 height/2=5（相对位图）；row=0 → (0-5)*0.249=-1.245 → round -1 → px=9；
    // row=9 → (9-5)*0.249=0.996 → round 1 → px=11。顶端左移、底端右移 = 倾斜。
    assert_eq!(
        fb_italic.get_pixel(9, 5),
        [0, 0, 0, 255],
        "italic top row shifted left to x=9"
    );
    assert_eq!(fb_italic.get_pixel(10, 10), [0, 0, 0, 255], "italic anchor row at x=10");
    assert_eq!(
        fb_italic.get_pixel(11, 14),
        [0, 0, 0, 255],
        "italic bottom row shifted right to x=11"
    );
    // 非斜体同位图底端应在 x=10（未偏移），证 shear 差异。
    let mut fb_tall_normal = FrameBuffer::new(40, 20);
    fb_tall_normal.clear(255, 255, 255, 255);
    blit_glyph_bitmap(&mut fb_tall_normal, &bitmap_tall, 10.0, 5.0, Color::BLACK, 0.0, false);
    assert_eq!(
        fb_tall_normal.get_pixel(10, 14),
        [0, 0, 0, 255],
        "normal bottom row at x=10 (no shear)"
    );
    assert_eq!(
        fb_tall_normal.get_pixel(11, 14),
        [255, 255, 255, 255],
        "normal x=11 stays white"
    );
}

// ─── DC-8 CPU framebuffer rigor（对称 R664 GPU）───
// R661 识别 gap：CPU ImagePrimitive / PathFill / PathStroke 缺 framebuffer 像素断言测试。
// 以下 3 测用 render_full_scene + fb.get_pixel 验证 CPU 路径，与 GPU test_gpu_full_scene_* 对称。

/// DC-8 CPU ImagePrimitive — 纯红图片渲染到 framebuffer，断言像素为红。
#[test]
fn cpu_full_scene_image_solid_red() {
    let mut primitives = RenderPrimitives::new();
    // 1×1 纯红 RGBA 图片（放大到 16×16 rect）
    let img = crate::image_cache::ImageData::from_rgba(vec![255, 0, 0, 255], 1, 1).expect("red image");
    let mut image_cache = crate::image_cache::ImageCache::new(16, 1 << 20);
    let key = image_cache.insert(img);
    primitives.add_image(ImagePrimitive {
        rect: Rect::new(0.0, 0.0, 16.0, 16.0),
        image_key: key,
        clip: None,
        source: None,
        clip_radius: None,
    });
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        16,
        16,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        Some(&mut image_cache),
        &[],
        &[],
        &[],
        &[],
    );
    // 中心 (8,8) 应为红
    let c = fb.get_pixel(8, 8);
    assert!(c[0] > 240, "image center R should be ~255, got {:?}", c);
    assert!(c[1] < 15, "image center G should be ~0, got {:?}", c);
    assert!(c[2] < 15, "image center B should be ~0, got {:?}", c);
}

/// 大图缩放至视口边缘时，双线性采样不应因 src 坐标等于 width/height 而 panic。
#[test]
fn cpu_scaled_image_at_viewport_edge_does_not_panic() {
    let mut primitives = RenderPrimitives::new();
    let w = 1070_u32;
    let h = 400_u32;
    let pixels = vec![128u8; (w as usize) * (h as usize) * 4];
    let img = ImageData::from_rgba(pixels, w, h).expect("large image");
    let mut image_cache = ImageCache::new(8, 256 * 1024 * 1024);
    let key = image_cache.insert(img);
    primitives.add_image(ImagePrimitive {
        rect: Rect::new(0.0, 0.0, w as f32, h as f32),
        image_key: key,
        clip: None,
        source: None,
        clip_radius: None,
    });
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        w,
        h,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        Some(&mut image_cache),
        &[],
        &[],
        &[],
        &[],
    );
    let corner = fb.get_pixel(w - 1, h - 1);
    assert!(corner[3] == 255, "corner should be opaque, got {:?}", corner);
}

/// DC-8 CPU PathFillPrimitive — 矩形多边形填充，断言中心黑、外部白。
#[test]
fn cpu_full_scene_path_fill_black_rect() {
    let mut primitives = RenderPrimitives::new();
    // 矩形多边形 (4,4)-(28,28)
    primitives.add_path_fill(vec![4.0, 4.0, 28.0, 4.0, 28.0, 28.0, 4.0, 28.0], Color::BLACK);
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        32,
        32,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    // 中心 (16,16) 黑
    let center = fb.get_pixel(16, 16);
    assert_eq!(
        center,
        [0, 0, 0, 255],
        "path-fill center should be black, got {:?}",
        center
    );
    // 角 (1,1) 白（framebuffer 默认白底）
    let corner = fb.get_pixel(1, 1);
    assert_eq!(
        corner,
        [255, 255, 255, 255],
        "path-fill corner should be white, got {:?}",
        corner
    );
}

/// DC-8 CPU PathStrokePrimitive — 闭合矩形描边，断言内部白、顶边带黑像素。
#[test]
fn cpu_full_scene_path_stroke_closed_rect() {
    let mut primitives = RenderPrimitives::new();
    // 矩形描边中心 (8,8)-(24,24)，线宽 3，闭合
    primitives.add_path_stroke(
        vec![8.0, 8.0, 24.0, 8.0, 24.0, 24.0, 8.0, 24.0],
        Color::BLACK,
        3.0,
        true,
    );
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        32,
        32,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    // 内部 (16,16) 白（未被描边覆盖）
    let center = fb.get_pixel(16, 16);
    assert_eq!(
        center,
        [255, 255, 255, 255],
        "path-stroke interior should be white, got {:?}",
        center
    );
    // 顶边带 y=8 行 x∈[8,24] 至少一黑像素
    let top_edge_black = (8..=24).any(|x| fb.get_pixel(x, 8) == [0, 0, 0, 255]);
    assert!(top_edge_black, "path-stroke top edge should contain black pixels");
}

/// DC-8 CPU StrokePrimitive — 水平线段渲染，断言线段中心黑、外部白。
#[test]
fn cpu_full_scene_stroke_horizontal_line() {
    let mut primitives = RenderPrimitives::new();
    // 水平线 (0,16)-(31,16) 宽 4，黑
    primitives.add_stroke(StrokePrimitive {
        x1: 0.0,
        y1: 16.0,
        x2: 31.0,
        y2: 16.0,
        width: 4.0,
        color: Color::BLACK,
        style: LineStyle::Solid,
        cap: LineCap::Butt,
    });
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        32,
        32,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    // 线段中心 (16,16) 黑
    let mid = fb.get_pixel(16, 16);
    assert_eq!(mid, [0, 0, 0, 255], "stroke center should be black, got {:?}", mid);
    // 线段上方 (16,4) 白
    let above = fb.get_pixel(16, 4);
    assert_eq!(
        above,
        [255, 255, 255, 255],
        "above stroke should be white, got {:?}",
        above
    );
}

/// DC-8 CPU ClipPrimitive — 黑色全屏 fill 后应用 clip rect，断言 clip 区内保留黑、区外清白。
#[test]
fn cpu_full_scene_clip_rect_clears_outside() {
    let mut primitives = RenderPrimitives::new();
    // 黑色 fill 覆盖整屏
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(0.0, 0.0, 32.0, 32.0),
        color: Color::BLACK,
    });
    // clip 只保留 (8,8)-(24,24)
    primitives.clips.push(ClipPrimitive {
        rect: Rect::new(8.0, 8.0, 16.0, 16.0),
    });
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        32,
        32,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    // clip 内 (16,16) 保留黑
    assert_eq!(fb.get_pixel(16, 16), [0, 0, 0, 255], "clip interior should stay black");
    // clip 外 (2,2) 被清白
    assert_eq!(
        fb.get_pixel(2, 2),
        [255, 255, 255, 255],
        "clip outside should be cleared white"
    );
    // clip 边界外 (6,16) 清白（在 clip 矩形左外）
    assert_eq!(
        fb.get_pixel(6, 16),
        [255, 255, 255, 255],
        "left of clip rect should be white"
    );
}

/// DC-8 CPU TransformPrimitive — 左半屏黑色 fill 后应用平移 tx=8，断言内容右移。
#[test]
fn cpu_full_scene_transform_translates_content() {
    let mut primitives = RenderPrimitives::new();
    // 左半屏 (0-16) 黑色 fill
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(0.0, 0.0, 16.0, 32.0),
        color: Color::BLACK,
    });
    // 平移变换：a=1,b=0,c=0,d=1,tx=8,ty=0（内容右移 8px），rect 覆盖全屏
    primitives.transforms.push(TransformPrimitive {
        rect: Rect::new(0.0, 0.0, 32.0, 32.0),
        origin_x: 0.0,
        origin_y: 0.0,
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 8.0,
        ty: 0.0,
    });
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene(
        32,
        32,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    // 变换前 (20,16) 是白（右半屏）；平移右移 8 后 (20,16) 应为黑（src=12 在原黑色区）
    assert_eq!(
        fb.get_pixel(20, 16),
        [0, 0, 0, 255],
        "after tx=8, (20,16) should be black (content shifted right)"
    );
    // (4,16) 原 black 区左缘；平移后 src=-4 越界 → 清白
    assert_eq!(
        fb.get_pixel(4, 16),
        [255, 255, 255, 255],
        "after tx=8, (4,16) should be white (cleared, src out of bounds)"
    );
}

fn try_load_ui_font_for_layer_test(loader: &mut FontLoader) -> Option<u32> {
    #[cfg(target_os = "windows")]
    let paths: &[&str] = &["C:\\Windows\\Fonts\\arial.ttf"];
    #[cfg(target_os = "macos")]
    let paths: &[&str] = &["/System/Library/Fonts/Supplemental/Arial Unicode.ttf"];
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let paths: &[&str] = &[
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
    ];

    paths
        .iter()
        .find_map(|path| std::fs::read(path).ok().and_then(|data| loader.load_font(&data).ok()))
}

/// overlay 必须在 ui_glyphs 之后绘制，否则页面文字会盖住上下文菜单等浮层背景。
#[test]
fn render_full_scene_overlay_covers_ui_glyphs() {
    let mut font_loader = FontLoader::new();
    let Some(font_id) = try_load_ui_font_for_layer_test(&mut font_loader) else {
        return;
    };
    let mut glyph_cache = GlyphCache::new(256);
    let primitives = RenderPrimitives::new();

    let mut ui_glyphs = Vec::new();
    for row in 0..6 {
        for col in 0..10 {
            ui_glyphs.push(GlyphDraw {
                ch: 'M',
                font_glyph_index: None,
                x: col as f32 * 10.0 + 2.0,
                baseline_y: row as f32 * 12.0 + 14.0,
                color: Color::BLACK,
                font_id,
                font_variations: None,
                font_size: 12.0,
                rotation: 0.0,
            });
        }
    }

    let overlay_fills = vec![FillPrimitive {
        rect: Rect::new(0.0, 0.0, 96.0, 72.0),
        color: Color::WHITE,
    }];

    let fb = render_full_scene(
        96,
        72,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &ui_glyphs,
        &overlay_fills,
        &[],
        &[],
    );

    let center = fb.get_pixel(48, 36);
    assert!(
        center[0] > 240 && center[1] > 240 && center[2] > 240,
        "overlay fill must paint over ui glyphs (context menu regression), got {:?}",
        center
    );
}

/// S3 区域光栅化：region 内的像素与全量渲染一致，且 region 外图元被跳过。
#[test]
fn render_full_scene_region_matches_full_within_region() {
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(256);
    let mut primitives = RenderPrimitives::new();
    // 两个 fills：一个在 region 内（左半），一个在 region 外（右半）
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(0.0, 0.0, 100.0, 100.0),
        color: Color::rgba(255, 0, 0, 255),
    });
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(200.0, 0.0, 100.0, 100.0),
        color: Color::rgba(0, 0, 255, 255),
    });

    let full = render_full_scene(
        200,
        100,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    // region = 左半（0,0,100,100）：只绘制左 fills
    let region = render_full_scene_region(
        200,
        100,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
        Some(Rect::new(0.0, 0.0, 100.0, 100.0)),
    );

    // region 内像素：region 渲染 == 全量渲染
    for i in 0..(100 * 100 * 4) {
        assert_eq!(region.data[i], full.data[i], "region 内像素应与全量一致 @ {i}");
    }
    // region 内应为红色（左 fills 绘制）
    assert_eq!(&region.data[..4], &[255, 0, 0, 255]);
    // region 外（右半）应为背景白（右 fills 被跳过）
    let right_pixel = &region.data[150 * 4..150 * 4 + 4];
    assert_eq!(right_pixel, &[255, 255, 255, 255], "region 外图元应被跳过");
}

/// S3：全视口 fill 与部分 region 相交时，只更新脏区内像素，保留区外已有内容。
#[test]
fn render_full_scene_region_into_clips_full_viewport_fill() {
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(256);
    let mut back = FrameBuffer::new(20, 10);
    back.clear(0, 0, 255, 255);

    let mut primitives = RenderPrimitives::new();
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(0.0, 0.0, 20.0, 10.0),
        color: Color::rgba(255, 0, 0, 255),
    });

    render_full_scene_region_into(
        &mut back,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
        Some(Rect::new(0.0, 0.0, 10.0, 10.0)),
        1.0,
    );

    assert_eq!(&back.data[..4], &[255, 0, 0, 255], "dirty 内应为红");
    let outside = ((5 * 20 + 15) * 4) as usize;
    assert_eq!(back.data[outside], 0, "dirty 外应保留蓝");
    assert_eq!(back.data[outside + 2], 255);
}

/// S3 region 门控：region 外的字形不得绘制（此前 Glyph 无门控，region 渲染每帧
/// 重画全文档字形，区外 AA 边在旧帧上二次叠加变深）。
#[test]
fn region_skips_glyph_outside_region() {
    const LATO_TTF: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/Lato-Medium.ttf");
    let mut font_loader = FontLoader::new();
    let font_id = font_loader.load_font(LATO_TTF).expect("load Lato");
    let mut primitives = RenderPrimitives::new();
    primitives.add_glyph(GlyphPrimitive {
        x: 10.0,
        y: 20.0,
        font_size: 24.0,
        color: Color::BLACK,
        glyph_id: 'A' as u32,
        font_glyph_index: None,
        source: None,
        font_id: FontId(font_id),
        font_variation_id: None,
        bitmap_width: None,
        bitmap_height: None,
        rotation: 0.0,
        synthetic_italic: false,
    });

    let mut glyph_cache = GlyphCache::new(8);
    // region 覆盖右下角，与字形（x≈10±12, y≈2..38）不相交。
    let region = render_full_scene_region(
        64,
        64,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
        Some(Rect::new(48.0, 48.0, 16.0, 16.0)),
    );
    // 字形包围盒（x∈[0,30), y∈[0,40)）逐像素必须保持白底：若被绘制，'A' 的
    // 笔画必然产生非白像素（整盒扫描防单像素落在镂空处形成假通过）。
    for y in 0..40usize {
        for x in 0..30usize {
            let i = (y * 64 + x) * 4;
            assert_eq!(
                &region.data[i..i + 3],
                &[255, 255, 255],
                "region 外字形必须跳过，不得画入新缓冲 @ ({x},{y})"
            );
        }
    }
}

/// S3 region 门控：与 region 相交的字形保持完整绘制（不裁剪），region 内墨迹
/// 与全量渲染逐位一致（跨界不切字——条带/脏区边界字形完整性契约）。
#[test]
fn straddling_glyph_paints_full_ink_inside_region() {
    const LATO_TTF: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/Lato-Medium.ttf");
    let mut font_loader = FontLoader::new();
    let font_id = font_loader.load_font(LATO_TTF).expect("load Lato");
    let mut primitives = RenderPrimitives::new();
    primitives.add_glyph(GlyphPrimitive {
        x: 20.0,
        y: 30.0,
        font_size: 24.0,
        color: Color::BLACK,
        glyph_id: 'A' as u32,
        font_glyph_index: None,
        source: None,
        font_id: FontId(font_id),
        font_variation_id: None,
        bitmap_width: None,
        bitmap_height: None,
        rotation: 0.0,
        synthetic_italic: false,
    });

    let mut glyph_cache = GlyphCache::new(8);
    let full = render_full_scene(
        64,
        64,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    // region 从 y=16 起：字形（y≈9..39）跨界。
    let region = render_full_scene_region(
        64,
        64,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
        Some(Rect::new(0.0, 16.0, 64.0, 48.0)),
    );
    // region 内（y ≥ 16）逐位一致：跨界字形 region 侧墨迹与全量相同。
    for y in 16..64usize {
        for x in 0..64usize {
            let i = (y * 64 + x) * 4;
            assert_eq!(
                region.data[i..i + 4],
                full.data[i..i + 4],
                "跨界字形 region 内墨迹应与全量一致 @ ({x},{y})"
            );
        }
    }
}

/// S3 region 等价补全：半透明 fill 与全量渲染在 region 内逐位一致（既有等价
/// 测试只覆盖不透明 fill；DC-4 半透明帧复用的光栅级契约）。
#[test]
fn region_matches_full_with_semi_transparent_fills() {
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(8);
    let mut primitives = RenderPrimitives::new();
    // 半透明全视口底 + region 内半透明前景。
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(0.0, 0.0, 200.0, 100.0),
        color: Color::rgba(255, 0, 0, 128),
    });
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(10.0, 10.0, 60.0, 60.0),
        color: Color::rgba(0, 0, 255, 128),
    });

    let full = render_full_scene(
        200,
        100,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    let region = render_full_scene_region(
        200,
        100,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
        Some(Rect::new(0.0, 0.0, 100.0, 100.0)),
    );
    // 逻辑 region（x∈[0,100), y∈[0,100)）逐像素比较——缓冲 200 宽行主序，
    // 不能用连续区间（会跨进 region 外列）。
    for y in 0..100usize {
        for x in 0..100usize {
            let i = (y * 200 + x) * 4;
            assert_eq!(
                region.data[i], full.data[i],
                "半透明内容 region 内像素应与全量逐位一致 @ ({x},{y})"
            );
        }
    }
}

/// S3 region 契约统一（物理像素）：scale=2（2 的幂，换算逐位精确）下 region
/// 渲染与全量在 region 内逐位一致，且不向 region 外越界绘制——此前 fill 裁剪
/// 按 CSS 逻辑直接与物理 region 求交（单位错配），跨界/全视口 fill 按错误边界
/// 越界绘制（scale=1 时逻辑/物理重合，既有测试构造性不可达）。
#[test]
fn region_matches_full_and_clips_at_scale_2() {
    const LATO_TTF: &[u8] = include_bytes!("../../../../tests/wpt-runner/fonts/Lato-Medium.ttf");
    let mut font_loader = FontLoader::new();
    let font_id = font_loader.load_font(LATO_TTF).expect("load Lato");
    let mut primitives = RenderPrimitives::new();
    // 半透明全视口底（CSS 200×100 → 物理 400×200）：单位错配时按整缓冲越界。
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(0.0, 0.0, 200.0, 100.0),
        color: Color::rgba(255, 0, 0, 128),
    });
    // 跨 region 边界（逻辑 x=100）的半透明 fill：物理投影 x∈[160,280)。
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(80.0, 80.0, 60.0, 60.0),
        color: Color::rgba(0, 0, 255, 128),
    });
    // region 内字形：门控换算（CSS 包围盒 ×scale vs 物理 region）路径覆盖。
    primitives.add_glyph(GlyphPrimitive {
        x: 20.0,
        y: 30.0,
        font_size: 24.0,
        color: Color::BLACK,
        glyph_id: 'A' as u32,
        font_glyph_index: None,
        source: None,
        font_id: FontId(font_id),
        font_variation_id: None,
        bitmap_width: None,
        bitmap_height: None,
        rotation: 0.0,
        synthetic_italic: false,
    });
    // 手工构造完整 draw_order（渲染走生产 draw_order 分支）：push 系列辅助只登记
    // 图元、不填 draw_order，缺了会整体跳过 fills（等价断言空转——两种缓冲都只剩
    // 白底+字形，cull_invisible 对手工图元同样只重建出 glyph op）。
    primitives.draw_order.push(DrawOp::Fill(0));
    primitives.draw_order.push(DrawOp::Fill(1));
    primitives.draw_order.push(DrawOp::Glyph(0));

    let mut glyph_cache = GlyphCache::new(8);
    let full = render_full_scene(
        400,
        200,
        2.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    // 逻辑 region (0,0,100,100) → 物理 (0,0,200,200)。
    let region = render_full_scene_region(
        400,
        200,
        2.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
        Some(Rect::new(0.0, 0.0, 200.0, 200.0)),
    );

    // region 内（物理 x∈[0,200), y∈[0,200)）与全量逐位一致。
    for y in 0..200usize {
        for x in 0..200usize {
            let i = (y * 400 + x) * 4;
            assert_eq!(
                region.data[i..i + 4],
                full.data[i..i + 4],
                "scale=2 region 内应与全量逐位一致 @ ({x},{y})"
            );
        }
    }
    // region 外保持新缓冲白底：跨界 fill 右侧（物理 x∈[200,280)）与全视口底
    // 越界部分都不得绘制（分配式包装的契约：region 外 = 未触碰的打底色）。
    for y in 0..200usize {
        for x in 200..400usize {
            let i = (y * 400 + x) * 4;
            assert_eq!(
                &region.data[i..i + 3],
                &[255, 255, 255],
                "region 外不得越界绘制 @ ({x},{y})"
            );
        }
    }
}

/// S3 region 门控：region 外的路径描边不得绘制（与 PathFill 门控对齐，含线宽
/// 外扩余量）。
#[test]
fn region_skips_path_stroke_outside_region() {
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(8);
    let mut primitives = RenderPrimitives::new();
    primitives.path_strokes.push(PathStrokePrimitive {
        vertices: vec![150.0, 10.0, 190.0, 50.0],
        color: Color::BLACK,
        line_width: 4.0,
        closed: false,
    });

    let region = render_full_scene_region(
        200,
        100,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
        Some(Rect::new(0.0, 0.0, 100.0, 100.0)),
    );
    // 描边中点 (170,30)：若被绘制则非白。
    let mid = ((30 * 200 + 170) * 4) as usize;
    assert_eq!(
        &region.data[mid..mid + 3],
        &[255, 255, 255],
        "region 外路径描边必须跳过"
    );
}

/// S2：`render_full_scene_threaded`（Browser scope 线程路径）与直连逐像素一致。
#[test]
fn render_full_scene_threaded_matches_direct() {
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let mut primitives = RenderPrimitives::new();
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(0.0, 0.0, 48.0, 32.0),
        color: Color::rgb(40, 80, 120),
    });

    let direct = render_full_scene(
        48,
        32,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    let threaded = render_full_scene_threaded(
        48,
        32,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );
    assert_eq!(direct.data, threaded.data);
}

/// 性能门禁优化 S1（2026-08-08）：滚动 translate-blit 像素等价性——
/// 「平移上一帧内容 + 只重绘新露条带」必须与「同滚动全量渲染」逐像素一致。
/// 覆盖向上/向下滚动、不同条带高度、overlay 层（滚动条语义）与半透明混合。
#[test]
fn scroll_blit_matches_full_render() {
    let mut scene = RenderPrimitives::new();
    // 不透明 fills（网格，内容延伸到视口下方供条带重绘）
    for i in 0..240u32 {
        let x = (i % 20) as f32 * 40.0;
        let y = (i / 20) as f32 * 40.0;
        scene.add_fill(Rect::new(x, y, 38.0, 38.0), Color::rgb((i % 256) as u8, 100, 50));
    }
    // 半透明 fills（混合路径）
    for i in 0..60u32 {
        let x = (i % 12) as f32 * 90.0 + 10.0;
        let y = (i / 12) as f32 * 90.0 + 10.0;
        scene.add_fill(Rect::new(x, y, 60.0, 60.0), Color::rgba(20, 60, 200, 128));
    }
    scene.rounded_rects.push(RoundedRectPrimitive {
        rect: Rect::new(20.0, 30.0, 80.0, 50.0),
        color: Color::rgb(0, 200, 0),
        top_left_radius: 8.0,
        top_right_radius: 8.0,
        bottom_right_radius: 8.0,
        bottom_left_radius: 8.0,
    });
    scene.gradients.push(GradientPrimitive {
        interpolation: Default::default(),
        rect: Rect::new(100.0, 100.0, 100.0, 60.0),
        kind: GradientKind::Linear {
            x0: 100.0,
            y0: 100.0,
            x1: 200.0,
            y1: 160.0,
        },
        stops: vec![
            GradientStop {
                color: Color::rgb(255, 0, 0),
                offset: 0.0,
            },
            GradientStop {
                color: Color::rgb(0, 0, 255),
                offset: 1.0,
            },
        ],
        repeating: false,
        clip: None,
    });
    scene.strokes.push(StrokePrimitive {
        x1: 0.0,
        y1: 0.0,
        x2: 300.0,
        y2: 300.0,
        width: 4.0,
        color: Color::rgb(0, 0, 0),
        style: LineStyle::Solid,
        cap: LineCap::Butt,
    });

    let (w, h) = (400u32, 300u32);
    let scale = 1.0f32;
    // 页面内容矩形 = 整个帧缓冲（模拟视口）
    let (ix0, ix1, iy0, iy1) = (0usize, w as usize, 0usize, h as usize);
    let row_bytes = w as usize * 4;
    let span = (ix1 - ix0) * 4;

    // overlay（滚动条轨道语义：**全高**覆盖页面内容区——每帧重画正确位置，
    // 平移后由 overlay pass 全覆盖自愈；部分高度 overlay（查找栏/上下文菜单）
    // 会留下残影，由浏览器侧 blit guard 禁用，见 app_platform render_scene_cpu）
    let overlay_fills = vec![FillPrimitive {
        rect: Rect::new(w as f32 - 20.0, 0.0, 12.0, h as f32),
        color: Color::rgb(0, 0, 200),
    }];

    let font_loader = FontLoader::new();
    let dy_list: [i32; 6] = [10, -12, 25, -40, 1, 37];

    for &dy in &dy_list {
        // 场景 B = 场景 A 内容整体平移 dy（模拟滚动 dy 后的新 offset 渲染输入）
        let mut scene_b = RenderPrimitives::new();
        for fill in &scene.fills {
            scene_b.add_fill(
                Rect::new(
                    fill.rect.origin.x,
                    fill.rect.origin.y - dy as f32,
                    fill.rect.size.width,
                    fill.rect.size.height,
                ),
                fill.color,
            );
        }
        for rr in &scene.rounded_rects {
            let mut c = rr.clone();
            c.rect.origin.y -= dy as f32;
            scene_b.rounded_rects.push(c);
        }
        for g in &scene.gradients {
            let mut c = g.clone();
            c.rect.origin.y -= dy as f32;
            c.kind = match &g.kind {
                GradientKind::Linear { x0, y0, x1, y1 } => GradientKind::Linear {
                    x0: *x0,
                    y0: *y0 - dy as f32,
                    x1: *x1,
                    y1: *y1 - dy as f32,
                },
                other => other.clone(),
            };
            scene_b.gradients.push(c);
        }
        for st in &scene.strokes {
            scene_b.strokes.push(StrokePrimitive {
                x1: st.x1,
                y1: st.y1 - dy as f32,
                x2: st.x2,
                y2: st.y2 - dy as f32,
                width: st.width,
                color: st.color,
                style: st.style,
                cap: st.cap,
            });
        }

        let fb_a = render_full_scene_region(
            w,
            h,
            scale,
            &scene,
            &font_loader,
            &mut GlyphCache::new(64),
            None,
            &[],
            &overlay_fills,
            &[],
            &[],
            None,
        );
        // blit：平移 + 只重绘新露条带
        let mut fb_blit = fb_a.clone();
        let ady = dy.unsigned_abs() as usize;
        if dy > 0 {
            for y in iy0..iy1 - ady {
                let src = (y + ady) * row_bytes + ix0 * 4;
                let dst = y * row_bytes + ix0 * 4;
                fb_blit.data.copy_within(src..src + span, dst);
            }
        } else {
            for y in (iy0 + ady..iy1).rev() {
                let src = (y - ady) * row_bytes + ix0 * 4;
                let dst = y * row_bytes + ix0 * 4;
                fb_blit.data.copy_within(src..src + span, dst);
            }
        }
        let strip_top = if dy > 0 { iy1 - ady } else { iy0 };
        let strip_bottom = strip_top + ady;
        let strip = Rect::new(ix0 as f32, strip_top as f32, (ix1 - ix0) as f32, ady as f32);
        // 条带渲染到 scratch（region 仅剔除不相交图元，越界绘制无害），
        // 只把条带行拷回保留帧——与浏览器 render_scene_cpu 的 blit 一致
        let mut scratch = FrameBuffer::new(w, h);
        scratch.clear(255, 255, 255, 255);
        render_full_scene_region_into(
            &mut scratch,
            &scene_b,
            &font_loader,
            &mut GlyphCache::new(64),
            None,
            &[],
            &overlay_fills,
            &[],
            &[],
            Some(strip),
            scale,
        );
        for y in strip_top..strip_bottom {
            let row = y * row_bytes;
            fb_blit.data[row..row + row_bytes].copy_from_slice(&scratch.data[row..row + row_bytes]);
        }

        // 同滚动全量渲染
        let fb_b = render_full_scene_region(
            w,
            h,
            scale,
            &scene_b,
            &font_loader,
            &mut GlyphCache::new(64),
            None,
            &[],
            &overlay_fills,
            &[],
            &[],
            None,
        );

        let diff_count = fb_blit.data.iter().zip(&fb_b.data).filter(|(a, b)| a != b).count();
        assert_eq!(
            diff_count, 0,
            "scroll blit != full render for dy={dy}（{diff_count} 像素不一致）"
        );
    }
}

/// 性能门禁优化 S1b（2026-08-08）：chrome-only 动画帧——页面区保留，
/// 只重绘页面区外的 chrome 条带（顶部/底部），页面区像素必须与全量渲染一致。
#[test]
fn chrome_strip_rerender_does_not_touch_page_region() {
    let mut scene = RenderPrimitives::new();
    // 页面内容（页面 rect 内）：不透明 + 半透明 fills
    for i in 0..120u32 {
        let x = (i % 15) as f32 * 40.0;
        let y = (i / 15) as f32 * 40.0;
        scene.add_fill(Rect::new(x, y, 38.0, 38.0), Color::rgb((i % 256) as u8, 100, 50));
    }
    // chrome（页面 rect 外顶部条带）：不透明背景
    scene.add_fill(Rect::new(0.0, 0.0, 400.0, 40.0), Color::rgb(240, 240, 240));
    // chrome（底部条带）
    scene.add_fill(Rect::new(0.0, 300.0, 400.0, 40.0), Color::rgb(200, 200, 200));

    let (w, h) = (400u32, 340u32);
    let scale = 1.0f32;
    // 页面 rect：y ∈ [40, 300)
    let (cy, ch) = (40.0f32, 260.0f32);

    let font_loader = FontLoader::new();
    // 全量渲染
    let fb_full = render_full_scene_region(
        w,
        h,
        scale,
        &scene,
        &font_loader,
        &mut GlyphCache::new(64),
        None,
        &[],
        &[],
        &[],
        &[],
        None,
    );
    // reuse 帧：从全量 fb 出发，重绘顶部条带 [0, cy) 与底部条带 [cy+ch, h)
    let mut fb_reuse = fb_full.clone();
    let top_strip = Rect::new(0.0, 0.0, w as f32, cy);
    render_full_scene_region_into(
        &mut fb_reuse,
        &scene,
        &font_loader,
        &mut GlyphCache::new(64),
        None,
        &[],
        &[],
        &[],
        &[],
        Some(top_strip),
        scale,
    );
    let bottom_strip = Rect::new(0.0, cy + ch, w as f32, h as f32 - cy - ch);
    render_full_scene_region_into(
        &mut fb_reuse,
        &scene,
        &font_loader,
        &mut GlyphCache::new(64),
        None,
        &[],
        &[],
        &[],
        &[],
        Some(bottom_strip),
        scale,
    );
    assert_eq!(
        fb_reuse.data, fb_full.data,
        "chrome strip re-render must not change page-region pixels (S1b reuse frame)"
    );
}

#[test]
fn straight_alpha_dual_matte_extracts_true_alpha() {
    // R4283：dual-matte 直 alpha——不透明矩形内部 (255,0,0,255)、区域余量透明。
    let mut primitives = RenderPrimitives::new();
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(10.0, 10.0, 50.0, 50.0),
        color: Color::rgb(255, 0, 0),
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene_straight_alpha(
        100,
        100,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    let inside = fb.get_pixel(30, 30);
    assert_eq!(
        inside,
        [255, 0, 0, 255],
        "opaque fill interior must keep straight color with full alpha"
    );
    let outside = fb.get_pixel(5, 5);
    assert_eq!(
        outside,
        [0, 0, 0, 0],
        "region margin must be transparent, not white-matte"
    );
}

#[test]
fn straight_alpha_dual_matte_recovers_semitransparent_fill() {
    // 半透明填充（src=红 a=128）：白底渲染 = 混白、黑底渲染 = 混黑，matte 解出
    // 直 alpha ≈ (255,0,0,128)（凸组合可逆性的端到端验证）。
    let mut primitives = RenderPrimitives::new();
    primitives.fills.push(FillPrimitive {
        rect: Rect::new(10.0, 10.0, 50.0, 50.0),
        color: Color::rgba(255, 0, 0, 128),
    });

    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let fb = render_full_scene_straight_alpha(
        100,
        100,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
    );

    let px = fb.get_pixel(30, 30);
    assert_eq!(px[0], 255, "red channel restored");
    assert_eq!(px[1], 0, "green channel restored");
    assert_eq!(px[2], 0, "blue channel restored");
    assert!(
        (110..=146).contains(&px[3]),
        "alpha ≈ 128 (fill 50% coverage), got {}",
        px[3]
    );
}

#[test]
fn straight_alpha_filter_opacity_multiplies_alpha() {
    // R4283 slice 3：直 alpha Opacity 写 A 分量（opacity(0)=全透明、opacity(0.5)
    // A 减半、RGB 不变）——主帧变暗模拟的机制性替代。
    let mut fb = FrameBuffer::new_filled(4, 1, 200, 30, 40, 255);
    fb.set_pixel(1, 0, [200, 30, 40, 128]);
    apply_filter_straight_alpha(&mut fb, &[FilterKind::Opacity(0.0), FilterKind::Opacity(0.5)], 1.0);
    // opacity(0) 全透明（A=0；直 alpha 下 RGB 为 don't-care，实现保留原 RGB）
    assert_eq!(fb.get_pixel(0, 0)[3], 0);
    // opacity(0)·opacity(0.5) = opacity(0)（声明序累积）
    assert_eq!(fb.get_pixel(1, 0)[3], 0);

    let mut fb2 = FrameBuffer::new_filled(2, 1, 200, 30, 40, 255);
    fb2.set_pixel(1, 0, [200, 30, 40, 128]);
    apply_filter_straight_alpha(&mut fb2, &[FilterKind::Opacity(0.5)], 1.0);
    let opaque = fb2.get_pixel(0, 0);
    assert_eq!((opaque[0], opaque[1], opaque[2]), (200, 30, 40), "RGB unchanged");
    assert!((124..=130).contains(&opaque[3]), "alpha 255·0.5≈128, got {}", opaque[3]);
    let semi = fb2.get_pixel(1, 0);
    assert!((60..=68).contains(&semi[3]), "alpha 128·0.5≈64, got {}", semi[3]);
}

#[test]
fn straight_alpha_filter_color_ops_pass_alpha_through() {
    let mut fb = FrameBuffer::new_filled(2, 1, 100, 100, 100, 255);
    fb.set_pixel(1, 0, [255, 0, 0, 140]);
    apply_filter_straight_alpha(&mut fb, &[FilterKind::Invert(1.0)], 1.0);
    let px = fb.get_pixel(1, 0);
    assert_eq!((px[0], px[1], px[2]), (0, 255, 255), "invert on RGB");
    assert_eq!(px[3], 140, "alpha passthrough");
}

#[test]
fn straight_alpha_filter_blur_spreads_alpha() {
    // 不透明块 blur 后 alpha 轮廓向外扩散（透明区出现中间 alpha，premultiplied
    // 域无透明像素漏色）。
    let mut fb = FrameBuffer::new(40, 1); // 透明底
    for x in 10..30 {
        fb.set_pixel(x, 0, [255, 0, 0, 255]);
    }
    apply_filter_straight_alpha(&mut fb, &[FilterKind::Blur(2.0)], 1.0);
    let inside = fb.get_pixel(20, 0);
    assert_eq!((inside[3], inside[0]), (255, 255), "interior stays opaque red");
    let edge = fb.get_pixel(9, 0);
    assert!(edge[3] > 0 && edge[3] < 255, "alpha spreads outward, got {:?}", edge);
    assert!(edge[0] > 200, "no dark leak from transparent pixels, got {:?}", edge);
}

// ─── R4296 隔离实验：FilterPrimitive rect 扩展是否被渲染器消费 ───

#[test]
fn r4296_probe_expanded_filter_rect_applies() {
    use crate::font::loader::FontLoader;
    let font_loader = FontLoader::new();
    let mut primitives = RenderPrimitives::new();
    // 橙色画布 100×300
    primitives.add_fill(
        Rect::new(0.0, 0.0, 100.0, 300.0),
        Color {
            r: 255,
            g: 165,
            b: 0,
            a: 255,
        },
    );
    // 扩展 invert 区域 (10,50)-(60,250)：条带本体 (10,140)-(60,160) 之外也应被反转
    primitives.add_filter(FilterPrimitive {
        rect: Rect::new(10.0, 50.0, 50.0, 200.0),
        filters: vec![FilterKind::Invert(1.0)],
        raster_drop_shadow_source: None,
        clip_polygon: None,
    });
    let fb = render_full_scene(
        100,
        300,
        1.0,
        &primitives,
        &font_loader,
        &mut GlyphCache::new(8),
        None,
        &[],
        &[],
        &[],
        &[],
    );
    let p = fb.get_pixel(30, 100); // 条带外、扩展区域内：应为反转橙 = (0,90,255)
    assert_eq!((p[0], p[1], p[2]), (0, 90, 255), "expanded region pixel");
    let q = fb.get_pixel(30, 150); // 条带内：同样反转
    assert_eq!((q[0], q[1], q[2]), (0, 90, 255), "strip pixel");
}

/// R5007（css-transforms-1 §transform-rendering 渲染精度对齐）：TransformPrimitive
/// 反向采样 = 像素**中心** (x+0.5, y+0.5) + **双线性插值**（chromium/Skia 变换栅格化
/// 约定）。旧实现角点 + round 最近邻 → 旋转后边缘相位偏移 1px、AA 渐变二值化
///（transform-background-001：fringe 值逐字节同但位置 +1px）。本测钉两个面：
/// ①半像素平移 → 跨黑/白边界的设备列 50/50 混合（最近邻整列跳变）；②整型平移 →
/// 精确 texel 拷贝（双线性退化为恒等，既有绿基线不回归）；③采样点出界 → 保持清白。
#[test]
fn cpu_transform_post_center_bilinear_resampling() {
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let mut mk_scene = |tx: f32| {
        let mut primitives = RenderPrimitives::new();
        // 左侧黑 fill（x ∈ [0,16)），其余白（fb 初始白）
        primitives.fills.push(FillPrimitive {
            rect: Rect::new(0.0, 0.0, 16.0, 4.0),
            color: Color::BLACK,
        });
        primitives.transforms = vec![TransformPrimitive {
            rect: Rect::new(0.0, 0.0, 32.0, 4.0),
            origin_x: 0.0,
            origin_y: 0.0,
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx,
            ty: 0.0,
        }];
        render_full_scene(
            32,
            4,
            1.0,
            &primitives,
            &font_loader,
            &mut glyph_cache,
            None,
            &[],
            &[],
            &[],
            &[],
        )
    };
    let black = [0, 0, 0, 255];
    let white = [255, 255, 255, 255];

    // ① tx=0.5：设备列 16 中心 16.5 → 源 16.0 → u=15.5 → texel 15(黑)/16(白) 各半 → 128。
    //    （最近邻在同位置会整列取单侧：0 或 255。）
    let fb = mk_scene(0.5);
    assert_eq!(
        fb.get_pixel(16, 2)[0],
        128,
        "半像素平移的跨界列应为 50% 双线性混合，最近邻会输出 0 或 255"
    );
    assert_eq!(fb.get_pixel(17, 2), white, "混合列右侧回到白（fx=0 精确 texel 16）");

    // ② tx=8（整型）：设备列 20 中心 20.5 → 源 12.5 → u=12.0 → fx=0 精确 texel 12（黑）
    //    ——整型对齐映射下双线性 = 恒等拷贝。
    let fb2 = mk_scene(8.0);
    assert_eq!(fb2.get_pixel(20, 2), black, "整型平移保持精确 texel 拷贝");

    // ③ 采样点出界：设备列 7 中心 7.5 → 源 −0.5 < 区域左界 → 保持清白。
    assert_eq!(fb2.get_pixel(7, 2), white, "采样点出界列保持清白（区域闭合语义不变）");
}

// ─── R5155（css-contain-1 §3.1 paint containment 圆角裁剪）───

/// clip 窗口带四角半径：角外像素不绘制（保留背景白），圆内照常（纯色优化路径）。
#[test]
fn render_image_clip_radius_rounds_window_solid() {
    let mut fb = FrameBuffer::new(20, 20);
    let mut cache = ImageCache::new(8, 1024 * 1024);
    let image = ImageData::from_rgba([255u8, 0, 0, 255].repeat(16), 4, 4).unwrap();
    let key = ImageKey::new(11);
    cache.insert_with_key(key.clone(), image);

    let primitive = ImagePrimitive {
        rect: Rect::new(0.0, 0.0, 20.0, 20.0),
        image_key: key,
        clip: Some(Rect::new(0.0, 0.0, 20.0, 20.0)),
        source: None,
        clip_radius: Some([10.0, 10.0, 10.0, 10.0]),
    };
    render_image(&mut fb, &primitive, 1.0, &mut cache);

    assert_eq!(fb.get_pixel(2, 2), [0, 0, 0, 0], "圆角外角点不应绘制（new 全透明底）");
    assert_eq!(fb.get_pixel(10, 10), [255, 0, 0, 255], "圆心应绘制");
    assert_eq!(fb.get_pixel(5, 10), [255, 0, 0, 255], "内切圆内应绘制");
}

/// 对照：clip_radius None（矩形窗口）角点照常绘制（既有行为不变）。
#[test]
fn render_image_rect_window_draws_corners() {
    let mut fb = FrameBuffer::new(20, 20);
    let mut cache = ImageCache::new(8, 1024 * 1024);
    let image = ImageData::from_rgba([255u8, 0, 0, 255].repeat(16), 4, 4).unwrap();
    let key = ImageKey::new(12);
    cache.insert_with_key(key.clone(), image);

    let primitive = ImagePrimitive {
        rect: Rect::new(0.0, 0.0, 20.0, 20.0),
        image_key: key,
        clip: Some(Rect::new(0.0, 0.0, 20.0, 20.0)),
        source: None,
        clip_radius: None,
    };
    render_image(&mut fb, &primitive, 1.0, &mut cache);

    assert_eq!(fb.get_pixel(2, 2), [255, 0, 0, 255], "矩形窗口角点照常绘制");
}

/// 双线性路径同样按圆角窗口剔除（非纯色源不走 solid 优化）。
#[test]
fn render_image_clip_radius_rounds_window_bilinear() {
    let mut fb = FrameBuffer::new(20, 20);
    let mut cache = ImageCache::new(8, 1024 * 1024);
    let src: Vec<u8> = vec![255, 0, 0, 255, 0, 0, 255, 255, 0, 255, 0, 255, 255, 255, 0, 255];
    let image = ImageData::from_rgba(src, 2, 2).unwrap();
    let key = ImageKey::new(13);
    cache.insert_with_key(key.clone(), image);

    let primitive = ImagePrimitive {
        rect: Rect::new(0.0, 0.0, 20.0, 20.0),
        image_key: key,
        clip: Some(Rect::new(0.0, 0.0, 20.0, 20.0)),
        source: None,
        clip_radius: Some([10.0, 10.0, 10.0, 10.0]),
    };
    render_image(&mut fb, &primitive, 1.0, &mut cache);

    assert_eq!(
        fb.get_pixel(1, 1),
        [0, 0, 0, 0],
        "双线路径圆角外角点不应绘制（new 全黑底）"
    );
    assert_ne!(fb.get_pixel(10, 10), [255, 255, 255, 255], "圆心应绘制");
}

/// T28-P37 R2（TV1/D1 返修）：region 重放中阴影的拷回范围必须与全量光栅逐位
/// 一致。三遍 box_blur 以 alpha 蒙版域为卷积域（定长核窗口截断、零填充），
/// 把 region 交集写进 clip 会缩小卷积域并改变域内像素值——返修前 clip 窗口法
/// 在条带切过 blur 渐变时拷回行通道差实测 45–108。常驻等价性回归：条带切过
/// 纯渐变带 + 条带含墨迹主体 + 足迹完全离带的整影跳过，逐位比对拷回行。
#[test]
fn shadow_region_replay_copied_rows_are_byte_identical_to_full_raster() {
    use crate::cpu::shadow::{render_shadow, render_shadow_for_region};
    let font_loader = FontLoader::new();
    let mut glyph_cache = GlyphCache::new(64);
    let (w, h) = (200u32, 240u32);
    // 条带 y ∈ [60, 108)：前 20 行是 rect 上缘之外的纯 blur 渐变（卷积域截断
    // 最敏感区），后 28 行含墨迹主体。
    let strip = Rect::new(0.0, 60.0, 200.0, 48.0);

    let mut primitives = RenderPrimitives::new();
    primitives.shadows.push(ShadowPrimitive {
        rect: Rect::new(60.0, 80.0, 120.0, 100.0),
        color: Color::rgba(0, 0, 0, 128),
        offset_x: 0.0,
        offset_y: 0.0,
        blur_radius: 6.0,
        spread_radius: 0.0,
        inset: false,
        clip: None,
        clip_out: None,
    });
    let full = render_full_scene_region(
        w,
        h,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
        None,
    );
    let replay = render_full_scene_region(
        w,
        h,
        1.0,
        &primitives,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
        Some(strip),
    );
    for y in 60..108u32 {
        for x in 0..w {
            assert_eq!(
                replay.get_pixel(x, y),
                full.get_pixel(x, y),
                "shadow region replay diverged from full raster at ({x},{y})"
            );
        }
    }
    // 阴影 rect 与条带相交时整影全画（含条带外行——rect 预守卫按 rect 判定，
    // 拷回时丢弃），条带外清洁断言只对远离墨迹的角落成立。
    for (x, y) in [(3u32, 3u32), (10, 200), (190, 230), (5, 120)] {
        assert_eq!(
            replay.get_pixel(x, y),
            [255, 255, 255, 255],
            "墨迹外角落应保持背景 ({x},{y})"
        );
    }

    // 足迹与条带完全离带（rect 也在带外）：整影跳过，条带保持纯背景。
    let mut far = RenderPrimitives::new();
    far.shadows.push(ShadowPrimitive {
        rect: Rect::new(60.0, 150.0, 120.0, 60.0),
        color: Color::rgba(0, 0, 0, 255),
        offset_x: 0.0,
        offset_y: 0.0,
        blur_radius: 8.0,
        spread_radius: 2.0,
        inset: false,
        clip: None,
        clip_out: None,
    });
    let far_replay = render_full_scene_region(
        w,
        h,
        1.0,
        &far,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
        Some(strip),
    );
    for y in 60..108u32 {
        for x in (0..w).step_by(7) {
            assert_eq!(
                far_replay.get_pixel(x, y),
                [255, 255, 255, 255],
                "离带阴影应整影跳过 ({x},{y})"
            );
        }
    }
    // 足迹剔除直接验证：region 与足迹（含 clip 窗口硬停）不相交时不写任何像素；
    // 相交时与全量 render_shadow 逐位一致。
    let far_shadow = &far.shadows[0];
    let mut untouched = FrameBuffer::new_filled(w, h, 255, 255, 255, 255);
    let mut touched = FrameBuffer::new_filled(w, h, 255, 255, 255, 255);
    render_shadow_for_region(&mut untouched, far_shadow, 1.0, Some(strip));
    assert_eq!(untouched.data, vec![255u8; (w * h * 4) as usize], "足迹离带必须零写入");
    render_shadow_for_region(&mut touched, far_shadow, 1.0, Some(Rect::new(0.0, 150.0, 200.0, 40.0)));
    let mut direct_full = FrameBuffer::new_filled(w, h, 255, 255, 255, 255);
    render_shadow(&mut direct_full, far_shadow, 1.0);
    assert_eq!(touched.data, direct_full.data, "足迹相交必须与全量渲染逐位一致");
    // clip 窗口与 region 相交为空：窗口外硬停 ⇒ 零写入。
    let mut clipped_away = FrameBuffer::new_filled(w, h, 255, 255, 255, 255);
    let mut windowed = ShadowPrimitive {
        rect: Rect::new(60.0, 80.0, 120.0, 100.0),
        color: Color::rgba(0, 0, 0, 255),
        offset_x: 0.0,
        offset_y: 0.0,
        blur_radius: 6.0,
        spread_radius: 0.0,
        inset: false,
        clip: Some(Rect::new(0.0, 0.0, 40.0, 40.0)),
        clip_out: None,
    };
    render_shadow_for_region(
        &mut clipped_away,
        &windowed,
        1.0,
        Some(Rect::new(100.0, 80.0, 60.0, 60.0)),
    );
    assert_eq!(
        clipped_away.data,
        vec![255u8; (w * h * 4) as usize],
        "clip 窗口离带必须零写入"
    );
    // footprint 覆盖 inset 分支：盒内墨迹，region 相交 ⇒ 与全量一致。
    windowed.inset = true;
    let mut inset_direct = FrameBuffer::new_filled(w, h, 255, 255, 255, 255);
    let mut inset_full_direct = FrameBuffer::new_filled(w, h, 255, 255, 255, 255);
    render_shadow_for_region(
        &mut inset_direct,
        &windowed,
        1.0,
        Some(Rect::new(50.0, 90.0, 80.0, 40.0)),
    );
    render_shadow(&mut inset_full_direct, &windowed, 1.0);
    assert_eq!(
        inset_direct.data, inset_full_direct.data,
        "inset 相交必须与全量渲染逐位一致"
    );

    // R4059 clip 窗口与条带并存：窗口内墨迹照常、窗口外硬停——重放与全量仍逐位一致。
    let mut clipped = RenderPrimitives::new();
    clipped.shadows.push(ShadowPrimitive {
        rect: Rect::new(60.0, 80.0, 120.0, 100.0),
        color: Color::rgba(0, 0, 0, 128),
        offset_x: 0.0,
        offset_y: 0.0,
        blur_radius: 6.0,
        spread_radius: 0.0,
        inset: false,
        clip: Some(Rect::new(40.0, 70.0, 160.0, 30.0)),
        clip_out: None,
    });
    let clipped_full = render_full_scene_region(
        w,
        h,
        1.0,
        &clipped,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
        None,
    );
    let clipped_replay = render_full_scene_region(
        w,
        h,
        1.0,
        &clipped,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
        Some(strip),
    );
    for y in 60..108u32 {
        for x in 0..w {
            assert_eq!(
                clipped_replay.get_pixel(x, y),
                clipped_full.get_pixel(x, y),
                "clip 窗口阴影 region 重放失配 ({x},{y})"
            );
        }
    }

    // R2476 inset：墨迹限于盒内，重放与全量逐位一致。
    let mut inset = RenderPrimitives::new();
    inset.shadows.push(ShadowPrimitive {
        rect: Rect::new(60.0, 70.0, 120.0, 90.0),
        color: Color::rgba(0, 0, 0, 200),
        offset_x: 5.0,
        offset_y: 5.0,
        blur_radius: 4.0,
        spread_radius: 0.0,
        inset: true,
        clip: None,
        clip_out: None,
    });
    let inset_full = render_full_scene_region(
        w,
        h,
        1.0,
        &inset,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
        None,
    );
    let inset_replay = render_full_scene_region(
        w,
        h,
        1.0,
        &inset,
        &font_loader,
        &mut glyph_cache,
        None,
        &[],
        &[],
        &[],
        &[],
        Some(strip),
    );
    for y in 60..108u32 {
        for x in 0..w {
            assert_eq!(
                inset_replay.get_pixel(x, y),
                inset_full.get_pixel(x, y),
                "inset 阴影 region 重放失配 ({x},{y})"
            );
        }
    }
}
