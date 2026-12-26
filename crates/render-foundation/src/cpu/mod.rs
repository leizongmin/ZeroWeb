//! CPU 软件渲染 — 将所有图元类型光栅化到 RGBA 帧缓冲。
//!
//! 支持的图元类型（13 种）：
//! - FillPrimitive — 纯色矩形填充
//! - RoundedRectPrimitive — 圆角矩形填充
//! - GradientPrimitive — 线性/径向/锥形渐变
//! - ShadowPrimitive — 高斯模糊阴影
//! - ImagePrimitive — 图片渲染
//! - StrokePrimitive — 线段渲染（实线/虚线/点线）
//! - PathFillPrimitive — 多边形填充
//! - PathStrokePrimitive — 多边形描边
//! - TransformPrimitive — 2D 仿射变换
//! - ClipPrimitive — 矩形裁剪
//! - FilterPrimitive — CSS 滤镜（blur/opacity 等）
//! - BlendModePrimitive — 混合模式合成
//! - GlyphPrimitive / GlyphDraw — 文字渲染

mod effects;
mod gradient;
mod shadow;

pub use effects::apply_filter_straight_alpha;
/// R5267：单像素 CSS 混合（background-blend-mode 恒色层间合成复用 mix-blend-mode 公式）。
pub use effects::blend_rgba;

use crate::geometry::Rect;
mod stroke;

use crate::color::Color;
use crate::font::cache::{GlyphCache, GlyphKey};
use crate::font::loader::FontLoader;
use crate::gpu::renderer::GlyphDraw;
use crate::image_cache::ImageCache;
use crate::primitive::{
    ClipPrimitive, DrawOp, FillPrimitive, ImagePrimitive, RenderPrimitives, RoundedRectPrimitive, TransformPrimitive,
};
use crate::surface::FrameBuffer;

pub(crate) fn glyph_top_left(x: f32, baseline_y: f32, x_offset: i16, y_offset: i16, height: u16) -> (f32, f32) {
    (x + x_offset as f32, baseline_y - y_offset as f32 - height as f32)
}

fn normalize_scale_factor(scale_factor: f32) -> f32 {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    }
}

fn scale_dimension(value: u32, scale: f32) -> u32 {
    ((value as f32 * scale).round() as u32).max(1)
}

/// 按 [`render_threading_enabled`] 选择直连或 scope 线程光栅化（Browser UI 合成路径）。
#[allow(clippy::too_many_arguments)]
pub fn rasterize_full_scene(
    width: u32,
    height: u32,
    scale_factor: f32,
    primitives: &RenderPrimitives,
    font_loader: &FontLoader,
    glyph_cache: &mut GlyphCache,
    image_cache: Option<&mut ImageCache>,
    ui_glyphs: &[GlyphDraw],
    overlay_fills: &[FillPrimitive],
    overlay_glyphs: &[GlyphDraw],
    overlay_rounded_rects: &[RoundedRectPrimitive],
) -> FrameBuffer {
    if crate::rendering_thread::render_threading_enabled() {
        render_full_scene_threaded(
            width,
            height,
            scale_factor,
            primitives,
            font_loader,
            glyph_cache,
            image_cache,
            ui_glyphs,
            overlay_fills,
            overlay_glyphs,
            overlay_rounded_rects,
        )
    } else {
        render_full_scene(
            width,
            height,
            scale_factor,
            primitives,
            font_loader,
            glyph_cache,
            image_cache,
            ui_glyphs,
            overlay_fills,
            overlay_glyphs,
            overlay_rounded_rects,
        )
    }
}

/// 在独立工作线程中执行 `render_full_scene`（#3 渲染线程化 RFC S2 基础设施）。
///
/// 使用 `std::thread::scope` 安全借用 `&mut` 状态（scope 保证线程在借用
/// 结束前 join）；调用方同步等待结果。当前为「线程内光栅化 + 同步等待」
///（正确性/架构准备，无并行收益）——异步化（发起后不阻塞）为后续切片。
#[allow(clippy::too_many_arguments)] // 光栅化全参数（本文件多处同款）
pub fn render_full_scene_threaded(
    width: u32,
    height: u32,
    scale_factor: f32,
    primitives: &RenderPrimitives,
    font_loader: &FontLoader,
    glyph_cache: &mut GlyphCache,
    image_cache: Option<&mut ImageCache>,
    ui_glyphs: &[GlyphDraw],
    overlay_fills: &[FillPrimitive],
    overlay_glyphs: &[GlyphDraw],
    overlay_rounded_rects: &[RoundedRectPrimitive],
) -> FrameBuffer {
    std::thread::scope(|s| {
        s.spawn(|| {
            render_full_scene(
                width,
                height,
                scale_factor,
                primitives,
                font_loader,
                glyph_cache,
                image_cache,
                ui_glyphs,
                overlay_fills,
                overlay_glyphs,
                overlay_rounded_rects,
            )
        })
        .join()
        .expect("渲染线程 panic")
    })
}

/// 将所有 RenderPrimitives 图元渲染到 CPU 帧缓冲。
///
/// 这是 M7 新增的完整渲染入口，接受 `RenderPrimitives` 并渲染所有 13 种图元类型。
#[allow(clippy::too_many_arguments)] // 光栅化全参数（文件内多处同款）
pub fn render_full_scene(
    width: u32,
    height: u32,
    scale_factor: f32,
    primitives: &RenderPrimitives,
    font_loader: &FontLoader,
    glyph_cache: &mut GlyphCache,
    mut image_cache: Option<&mut ImageCache>,
    ui_glyphs: &[GlyphDraw],
    overlay_fills: &[FillPrimitive],
    overlay_glyphs: &[GlyphDraw],
    overlay_rounded_rects: &[RoundedRectPrimitive],
) -> FrameBuffer {
    let fb = render_full_scene_region(
        width,
        height,
        scale_factor,
        primitives,
        font_loader,
        glyph_cache,
        image_cache.as_deref_mut(),
        ui_glyphs,
        overlay_fills,
        overlay_glyphs,
        overlay_rounded_rects,
        None,
    );
    // 每帧回收零引用图像（滚动离开视口/页面切换后释放解码位图；LRU 超限淘汰
    // 也只在此触发——此前 gc 无生产调用方，图片页内存只增不减直到导航 clear）。
    // ref_count 语义：渲染用 get 递增、render_image 后 release（见 cpu/mod.rs 各
    // 调用点），当前帧在用的条目 ref>0 保留，下帧重绘同图 get 命中不重解码。
    if let Some(cache) = image_cache {
        cache.gc();
    }
    fb
}

/// 区域光栅化（S3 增量重绘）——只绘制与 `region`（**物理像素**，device pixel）
/// 相交的图元。
///
/// `region=None` 时与 `render_full_scene` 完全一致（全量）。增量消费方
///（RFC S3）把 dirty_rects 经 scale 换算为物理矩形传入，跳过区域外图元的光栅化。
#[allow(clippy::too_many_arguments)] // 光栅化全参数（文件内多处同款）
pub fn render_full_scene_region(
    width: u32,
    height: u32,
    scale_factor: f32,
    primitives: &RenderPrimitives,
    font_loader: &FontLoader,
    glyph_cache: &mut GlyphCache,
    image_cache: Option<&mut ImageCache>,
    ui_glyphs: &[GlyphDraw],
    overlay_fills: &[FillPrimitive],
    overlay_glyphs: &[GlyphDraw],
    overlay_rounded_rects: &[RoundedRectPrimitive],
    region: Option<Rect>,
) -> FrameBuffer {
    render_full_scene_region_on_background(
        [255, 255, 255],
        width,
        height,
        scale_factor,
        primitives,
        font_loader,
        glyph_cache,
        image_cache,
        ui_glyphs,
        overlay_fills,
        overlay_glyphs,
        overlay_rounded_rects,
        region,
    )
}

/// 同 [`render_full_scene_region`]，以指定纯色背景打底（R4283 dual-matte 直 alpha
/// 提取的黑底通道用；常规渲染统一白底）。
#[allow(clippy::too_many_arguments)] // 光栅化全参数（同上）
fn render_full_scene_region_on_background(
    bg: [u8; 3],
    width: u32,
    height: u32,
    scale_factor: f32,
    primitives: &RenderPrimitives,
    font_loader: &FontLoader,
    glyph_cache: &mut GlyphCache,
    image_cache: Option<&mut ImageCache>,
    ui_glyphs: &[GlyphDraw],
    overlay_fills: &[FillPrimitive],
    overlay_glyphs: &[GlyphDraw],
    overlay_rounded_rects: &[RoundedRectPrimitive],
    region: Option<Rect>,
) -> FrameBuffer {
    let scale = normalize_scale_factor(scale_factor);
    let physical_width = scale_dimension(width, scale);
    let physical_height = scale_dimension(height, scale);
    // new_filled：一次 memset 构造纯色底（免 new + clear 两遍全缓冲写，1080p 省 ~4.6MB 写）
    let mut fb = FrameBuffer::new_filled(physical_width, physical_height, bg[0], bg[1], bg[2], 255);
    render_full_scene_region_into(
        &mut fb,
        primitives,
        font_loader,
        glyph_cache,
        image_cache,
        ui_glyphs,
        overlay_fills,
        overlay_glyphs,
        overlay_rounded_rects,
        region,
        scale,
    );
    fb
}

/// 双色底 matte 直 alpha 光栅化（R4283，alpha 保真通道 slice 2）——子树对白底与
/// 黑底各渲染一次，逐像素解出**直 alpha** RGBA。
///
/// filter isolate 的 SourceGraphic 需要真实透明语义（filter-effects-1 §8.3）：
/// 区域余量应为透明而非白底——白底输出经 ImagePrimitive 回贴会把 filter region
/// 余量不透明涂白（彩色页面背景漏白盒）；且 resvg 链的 SourceAlpha 在白底下恒
/// 255，blur/位移类链的 alpha 语义失真。
///
/// 数学（src-over 凸组合）：`Cw = C·α + 255·(1−α)`、`Cb = C·α` ⇒
/// `α = 1 − (Cw − Cb)/255`、`C = Cb/α`。零侵入既有光栅栈——blend_pixel 等写入方
/// 按不透明底语义硬编码 A=255（P2-7 blend_src 现状），直渲染透明底会产暗边假
/// alpha，双色底 matte 绕开该约束。
///
// OPTIMIZATION: 单遍 alpha 保真 sink（全部图元写入方直 alpha 化）可省一次渲染；
// isolate 仅对 filter 元素触发且 region 尺寸，当前 2× 成本可接受。
#[allow(clippy::too_many_arguments)] // 光栅化全参数（本文件多处同款）
pub fn render_full_scene_straight_alpha(
    width: u32,
    height: u32,
    scale_factor: f32,
    primitives: &RenderPrimitives,
    font_loader: &FontLoader,
    glyph_cache: &mut GlyphCache,
    mut image_cache: Option<&mut ImageCache>,
    ui_glyphs: &[GlyphDraw],
    overlay_fills: &[FillPrimitive],
    overlay_glyphs: &[GlyphDraw],
    overlay_rounded_rects: &[RoundedRectPrimitive],
) -> FrameBuffer {
    let white = render_full_scene_region_on_background(
        [255, 255, 255],
        width,
        height,
        scale_factor,
        primitives,
        font_loader,
        glyph_cache,
        image_cache.as_deref_mut(),
        ui_glyphs,
        overlay_fills,
        overlay_glyphs,
        overlay_rounded_rects,
        None,
    );
    let black = render_full_scene_region_on_background(
        [0, 0, 0],
        width,
        height,
        scale_factor,
        primitives,
        font_loader,
        glyph_cache,
        image_cache.as_deref_mut(),
        ui_glyphs,
        overlay_fills,
        overlay_glyphs,
        overlay_rounded_rects,
        None,
    );
    // ref_count 语义同 render_full_scene：渲染 get 递增 / render_image release，
    // 两遍渲染各自配平，gc 一次即可（见 render_full_scene 注释）。
    if let Some(cache) = image_cache {
        cache.gc();
    }
    matte_to_straight_alpha(&white, &black)
}

/// 逐像素解 dual-matte 直 alpha（公式见 [`render_full_scene_straight_alpha`]）。
fn matte_to_straight_alpha(white: &FrameBuffer, black: &FrameBuffer) -> FrameBuffer {
    debug_assert_eq!((white.width, white.height), (black.width, black.height));
    let mut out = FrameBuffer::new(white.width, white.height);
    for idx in (0..white.data.len()).step_by(4) {
        // α = 1 − (Cw − Cb)/255；三通道均值降噪（彩色像素逐通道残差数值抖动）。
        // 钳位防混合模式等非凸写入学（Cw < Cb 局部违凸）下溢。
        let drift: i32 = (0..3)
            .map(|c| white.data[idx + c] as i32 - black.data[idx + c] as i32)
            .sum::<i32>()
            .clamp(0, 765);
        let alpha = 255.0 - drift as f32 / 3.0;
        if alpha <= 0.5 {
            continue; // 全透明（FrameBuffer::new 初始 0,0,0,0）
        }
        let a = alpha / 255.0;
        out.data[idx + 3] = alpha.round().clamp(0.0, 255.0) as u8;
        for c in 0..3 {
            // C = Cb/α（直 alpha 色还原），饱和截断。
            let color = black.data[idx + c] as f32 / a;
            out.data[idx + c] = color.round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// 渲染到既有帧缓冲（**不清全帧**）——滚动 translate-blit 只重绘新露出的条带
/// （性能门禁优化 S1，2026-08-08；见 docs/specs/performance-and-resource-budget.md）。
///
/// 与 [`render_full_scene_region`] 的差异：① 不清全帧（保留已平移的内容像素）；
/// ② `ui_glyphs` 按 region 过滤——条带渲染只重画条带内的文字，其余保持平移结果；
/// ③ overlay 层**不**过滤（滚动条/查找栏为每帧重画正确位置的 chrome 静态层，
/// 覆盖在已平移内容上即正确）。`scale` 为已归一化的物理缩放；`region` 契约为
/// **物理像素**——图元 CSS 矩形经 `scale` 换算后参与门控/裁剪（此前 fill 裁剪
/// 按逻辑像素直接与 region 求交，scale≠1 时错位，2026-10-23 契约统一）。
#[allow(clippy::too_many_arguments)] // 光栅化全参数（文件内多处同款）
pub fn render_full_scene_region_into(
    fb: &mut FrameBuffer,
    primitives: &RenderPrimitives,
    font_loader: &FontLoader,
    glyph_cache: &mut GlyphCache,
    image_cache: Option<&mut ImageCache>,
    ui_glyphs: &[GlyphDraw],
    overlay_fills: &[FillPrimitive],
    overlay_glyphs: &[GlyphDraw],
    overlay_rounded_rects: &[RoundedRectPrimitive],
    region: Option<Rect>,
    scale: f32,
) {
    // DC-10 CSS painting order：默认按图元真实插入顺序（draw_order）渲染，
    // 修复「父背景图画在子内容之上」的类型分桶缺陷（render_typed_buckets 把所有
    // images 画在所有 fills 之后，违反 CSS painting order）。
    // draw_order 由 cull_invisible 重建保留（见 ops.rs），生产路径可用。
    // 逃生舱：`ZERO_DRAW_ORDER=0` 回退到类型分桶（旧行为，用于诊断/回归对比）。
    // draw_order 为空时（旧代码路径未填充）自动回退到类型分桶。
    let use_draw_order = std::env::var("ZERO_DRAW_ORDER").as_deref() != Ok("0") && !primitives.draw_order.is_empty();

    if use_draw_order {
        render_draw_order(fb, primitives, scale, font_loader, glyph_cache, image_cache, region);
    } else {
        render_typed_buckets(fb, primitives, scale, font_loader, glyph_cache, image_cache, region);
    }

    // Chrome / WebView 文字（GlyphDraw，在 overlay 之前）。
    // S1：region 过滤——条带渲染只重画与条带相交的文字（近似矩形测试，宁多勿少）
    for glyph in ui_glyphs {
        if let Some(r) = region {
            let gx = glyph.x * scale;
            let gy = (glyph.baseline_y - glyph.font_size) * scale;
            let gw = glyph.font_size * scale * 0.6;
            let gh = glyph.font_size * scale * 1.25;
            if !r.intersects(&Rect::new(gx, gy, gw, gh)) {
                continue;
            }
        }
        draw_glyph(fb, glyph, scale, font_loader, glyph_cache);
    }

    // Overlay 层（始终在最后，独立于主体绘制顺序）。region 重放（条带 / 菜单
    // 包围盒 scratch）只画与 region 相交的 overlay 图元：拷回范围外的墨迹本就
    // 被丢弃，全幅重放是纯废功（实测 1024×768 软光栅下 ~1400 个 overlay fills
    // 令条带重放 ~146ms/帧，渐入期 16ms Poll 心跳被渲染阻塞饿死，菜单渐入
    // 只出 2 帧）。fills 走 `fill_rect_for_region` 精确裁剪（逐像素，拷回范围
    // 内逐位一致）；rounded_rects 相交者整笔重画（墨迹不越自身矩形）；glyphs
    // 用外扩 1em 的估算盒（全角字形 advance 可达 1em，紧估会跨缘整笔漏画；
    // 外扩只多画不错画，拷回范围外由拷回丢弃——D2 返修）。region=None（全量）
    // 不过滤，blit 平移后 overlay 修正语义不变（相交者照画）。
    for fill in overlay_fills {
        fill_rect_for_region(fb, fill, scale, region);
    }

    for rr in overlay_rounded_rects {
        if let Some(r) = region {
            let rect = Rect::new(
                rr.rect.origin.x * scale,
                rr.rect.origin.y * scale,
                rr.rect.size.width * scale,
                rr.rect.size.height * scale,
            );
            if !r.intersects(&rect) {
                continue;
            }
        }
        fill_rounded_rect(fb, rr, scale);
    }

    for glyph in overlay_glyphs {
        if let Some(r) = region {
            let em = glyph.font_size * scale;
            let gx = glyph.x * scale - em;
            let gy = (glyph.baseline_y - glyph.font_size) * scale - em;
            let gw = glyph.font_size * scale * 0.6 + em * 2.0;
            let gh = glyph.font_size * scale * 1.25 + em * 2.0;
            if !r.intersects(&Rect::new(gx, gy, gw, gh)) {
                continue;
            }
        }
        draw_glyph(fb, glyph, scale, font_loader, glyph_cache);
    }
}

/// 按类型分桶渲染（旧行为，`ZERO_DRAW_ORDER=0` 时回退）。
///
/// 所有同类型图元连续渲染：fills → rounded_rects → gradients → images →
/// strokes → ... → glyphs。违反 CSS painting order（父背景图覆盖子内容），
/// 保留作为逃生舱用于诊断/回归对比。
#[allow(clippy::too_many_arguments)]
fn render_typed_buckets(
    fb: &mut FrameBuffer,
    primitives: &RenderPrimitives,
    scale: f32,
    font_loader: &FontLoader,
    glyph_cache: &mut GlyphCache,
    mut image_cache: Option<&mut ImageCache>,
    region: Option<Rect>,
) {
    // 渲染顺序遵循 CSS painting order:
    // shadows → backgrounds (fills/rounded_rects/gradients) → images →
    // borders (strokes/path_fills/path_strokes) → content (glyphs) →
    // overlay → filters → blend_modes

    // S3 区域裁剪：图元矩形与 region 不相交则跳过（region=None 全量）。
    // region 契约为物理像素；图元 rect 为 CSS 逻辑——闭包内统一 ×scale 换算
    // （乘法逐位精确；此前 rect 直接与 region 求交，scale≠1 时单位错配，
    // scale<1 时会漏画区域内图元）。
    let in_region = |rect: Rect| {
        region.is_none_or(|r| {
            r.intersects(&Rect::new(
                rect.origin.x * scale,
                rect.origin.y * scale,
                rect.size.width * scale,
                rect.size.height * scale,
            ))
        })
    };

    // 1. 阴影（绘制在最底层）
    for shadow in &primitives.shadows {
        if !in_region(shadow.rect) {
            continue;
        }
        shadow::render_shadow_for_region(fb, shadow, scale, region);
    }

    // 2. 填充矩形（背景色）
    for fill in &primitives.fills {
        if !in_region(fill.rect) {
            continue;
        }
        fill_rect_for_region(fb, fill, scale, region);
    }

    // 3. 圆角矩形
    for rr in &primitives.rounded_rects {
        if !in_region(rr.rect) {
            continue;
        }
        fill_rounded_rect(fb, rr, scale);
    }

    // 4. 渐变
    for gradient in &primitives.gradients {
        if !in_region(gradient.rect) {
            continue;
        }
        gradient::render_gradient(fb, gradient, scale);
    }

    // 5. 图片
    if let Some(ref mut cache) = image_cache {
        for image in &primitives.images {
            if !in_region(image.rect) {
                continue;
            }
            render_image(fb, image, scale, cache);
        }
    }

    // 6. 线段（边框等）
    for stroke in &primitives.strokes {
        if !in_region(Rect::new(
            stroke.x1.min(stroke.x2),
            stroke.y1.min(stroke.y2),
            (stroke.x1 - stroke.x2).abs(),
            (stroke.y1 - stroke.y2).abs(),
        )) {
            continue;
        }
        stroke::render_stroke(fb, stroke, scale);
    }

    // 7. 路径填充
    for path_fill in &primitives.path_fills {
        if !in_region(path_vertices_rect(&path_fill.vertices)) {
            continue;
        }
        stroke::render_path_fill(fb, path_fill, scale);
    }

    // 8. 路径描边
    for path_stroke in &primitives.path_strokes {
        if !in_region(path_vertices_rect(&path_stroke.vertices)) {
            continue;
        }
        stroke::render_path_stroke(fb, path_stroke, scale);
    }

    // 9. 文字
    for glyph in &primitives.glyphs {
        draw_glyph_primitive(
            fb,
            glyph,
            primitives.glyph_font_variations(glyph),
            scale,
            font_loader,
            glyph_cache,
        );
    }

    // 10. 裁剪 — 后处理像素级裁剪
    for clip in &primitives.clips {
        apply_clip(fb, clip, scale);
    }

    // 11. 变换 — 后处理像素级变换
    for transform in &primitives.transforms {
        apply_transform_post(fb, transform, scale);
    }

    // 12. 滤镜 — 后处理效果（image_cache 供图像函数 filter() DropShadow 形状采样）
    for filter in &primitives.filters {
        effects::apply_filter(fb, filter, scale, image_cache.as_deref_mut());
    }

    // 13. 混合模式 — 后处理合成
    for blend in &primitives.blend_modes {
        effects::apply_blend_mode(fb, blend, scale);
    }
}

/// 路径图元包围盒（区域裁剪辅助；vertices 为扁平 (x, y) 序列）。
fn path_vertices_rect(vertices: &[f32]) -> Rect {
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for pair in vertices.as_chunks::<2>().0 {
        min_x = min_x.min(pair[0]);
        min_y = min_y.min(pair[1]);
        max_x = max_x.max(pair[0]);
        max_y = max_y.max(pair[1]);
    }
    if min_x > max_x {
        return Rect::ZERO;
    }
    Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)
}

/// GlyphPrimitive 相交测试的保守包围盒（宁多勿少，与 ui_glyphs 条带过滤同精神）。
///
/// 只用于 region 模式的跳过判定，不做逐像素裁剪：与 region 相交的字形保持完整
/// 绘制（条带边界不切字）；包围盒宽松覆盖 ascent/descent、位图宽、旋转与合成
/// 斜体的墨迹外溢，漏判方向安全。
fn glyph_primitive_bounds(g: &crate::primitive::GlyphPrimitive) -> Rect {
    let w = g
        .bitmap_width
        .map(|w| w as f32)
        .unwrap_or(g.font_size * 0.8)
        .max(g.font_size * 0.3);
    let pad = g.font_size * 0.5;
    Rect::new(g.x - pad, g.y - g.font_size * 1.5, w + pad * 2.0, g.font_size * 3.0)
}

/// 按插入顺序渲染（DC-10 默认路径，满足 CSS painting order）。
///
/// 按 `draw_order` 记录的真实插入顺序逐个渲染图元。背景、边框、子内容、
/// 文字按 paint_node 的深度优先序列交错，父背景图正确画在子内容之下。
#[allow(clippy::too_many_arguments)]
fn render_draw_order(
    fb: &mut FrameBuffer,
    primitives: &RenderPrimitives,
    scale: f32,
    font_loader: &FontLoader,
    glyph_cache: &mut GlyphCache,
    mut image_cache: Option<&mut ImageCache>,
    region: Option<Rect>,
) {
    // S3 区域裁剪：图元矩形与 region 不相交则跳过（region=None 全量）。
    // region 契约为物理像素；图元 rect 为 CSS 逻辑——闭包内统一 ×scale 换算
    // （同 render_typed_buckets，scale≠1 时单位错配修复）。
    let in_region = |rect: Rect| {
        region.is_none_or(|r| {
            r.intersects(&Rect::new(
                rect.origin.x * scale,
                rect.origin.y * scale,
                rect.size.width * scale,
                rect.size.height * scale,
            ))
        })
    };

    // CSS Compositing-1 §3.1 / P2-7 mix-blend-mode：
    // - 作用域模式（draw_order 含 DrawOp::BlendModeEnd）：用 blend_stack 为每个混合/隔离
    //   图层分配透明离屏缓冲，遇到 BlendModeEnd 时弹出并通过 composite_blend_layer 合成回
    //   父层（支持嵌套混合、溢出子元素、半透明源及隔离堆叠上下文）。
    // - 兼容旧路径（无 BlendModeEnd，如历史单测直接手写 DrawOp::BlendMode）：保持既有
    //   单源缓冲 + R5266 兄弟回贴语义。
    let has_scoped_blend = primitives
        .draw_order
        .iter()
        .any(|op| matches!(op, DrawOp::BlendModeEnd));
    let mut blend_stack: Vec<(crate::primitive::BlendMode, FrameBuffer)> = Vec::new();
    let mut blend_src: Option<FrameBuffer> = None;
    let mut blend_list: Vec<crate::primitive::BlendModePrimitive> = Vec::new();

    for op in &primitives.draw_order {
        if let DrawOp::BlendMode(i) = op {
            if let Some(p) = primitives.blend_modes.get(*i) {
                if has_scoped_blend {
                    blend_stack.push((p.mode, FrameBuffer::new(fb.width, fb.height)));
                } else {
                    if blend_src.is_none() {
                        blend_src = Some(FrameBuffer::new(fb.width, fb.height));
                    }
                    blend_list.push(p.clone());
                }
            }
            continue;
        }
        if matches!(op, DrawOp::BlendModeEnd) {
            if let Some((mode, src)) = blend_stack.pop() {
                let dst: &mut FrameBuffer = match blend_stack.last_mut() {
                    Some((_, parent_buf)) => parent_buf,
                    None => fb,
                };
                effects::composite_blend_layer(dst, &src, mode);
            }
            continue;
        }
        let target: &mut FrameBuffer = if has_scoped_blend {
            match blend_stack.last_mut() {
                Some((_, src)) => src,
                None => fb,
            }
        } else {
            match blend_src.as_mut() {
                Some(src) => src,
                None => fb,
            }
        };
        match op {
            DrawOp::Shadow(i) => {
                if let Some(p) = primitives.shadows.get(*i)
                    && in_region(p.rect)
                {
                    shadow::render_shadow_for_region(target, p, scale, region);
                }
            }
            DrawOp::Fill(i) => {
                if let Some(p) = primitives.fills.get(*i)
                    && in_region(p.rect)
                {
                    fill_rect_for_region(target, p, scale, region);
                }
            }
            DrawOp::RoundedRect(i) => {
                if let Some(p) = primitives.rounded_rects.get(*i)
                    && in_region(p.rect)
                {
                    fill_rounded_rect(target, p, scale);
                }
            }
            DrawOp::Gradient(i) => {
                if let Some(p) = primitives.gradients.get(*i)
                    && in_region(p.rect)
                {
                    gradient::render_gradient(target, p, scale);
                }
            }
            DrawOp::Image(i) => {
                if let Some(p) = primitives.images.get(*i)
                    && let Some(ref mut cache) = image_cache
                    && in_region(p.rect)
                {
                    render_image(target, p, scale, cache);
                }
            }
            DrawOp::Stroke(i) => {
                if let Some(p) = primitives.strokes.get(*i)
                    && in_region(Rect::new(
                        p.x1.min(p.x2),
                        p.y1.min(p.y2),
                        (p.x1 - p.x2).abs(),
                        (p.y1 - p.y2).abs(),
                    ))
                {
                    stroke::render_stroke(target, p, scale);
                }
            }
            DrawOp::PathFill(i) => {
                if let Some(p) = primitives.path_fills.get(*i)
                    && in_region(path_vertices_rect(&p.vertices))
                {
                    stroke::render_path_fill(target, p, scale);
                }
            }
            DrawOp::PathStroke(i) => {
                if let Some(p) = primitives.path_strokes.get(*i)
                    // 描边墨迹外扩线宽（端帽/斜接），按外扩包围盒做 region 跳过——
                    // 此前无门控，region 渲染会重画全文档路径描边（区外旧帧上二次叠加）。
                    // is_none 短路在前：全量路径（region=None）不做包围盒计算；
                    // in_region 内统一做 CSS→物理换算。
                    && (region.is_none()
                        || {
                            let hull = path_vertices_rect(&p.vertices);
                            let lw = p.line_width.max(1.0);
                            in_region(Rect::new(
                                hull.origin.x - lw,
                                hull.origin.y - lw,
                                hull.size.width + lw * 2.0,
                                hull.size.height + lw * 2.0,
                            ))
                        })
                {
                    stroke::render_path_stroke(target, p, scale);
                }
            }
            DrawOp::Glyph(i) => {
                if let Some(p) = primitives.glyphs.get(*i)
                    // region 门控（宁多勿少）：此前无门控，region 渲染每帧重画全部
                    // 字形——区外 AA 边在旧帧上逐帧二次叠加变深。跨界字形不裁剪。
                    // is_none 短路在前：全量路径（region=None）不做包围盒计算；
                    // in_region 内统一做 CSS→物理换算。
                    && (region.is_none() || in_region(glyph_primitive_bounds(p)))
                {
                    draw_glyph_primitive(
                        target,
                        p,
                        primitives.glyph_font_variations(p),
                        scale,
                        font_loader,
                        glyph_cache,
                    );
                }
            }
            DrawOp::Filter(i) => {
                if let Some(p) = primitives.filters.get(*i) {
                    effects::apply_filter(target, p, scale, image_cache.as_deref_mut());
                }
            }
            DrawOp::BlendMode(_) | DrawOp::BlendModeEnd => unreachable!("BlendMode 已在循环头处理"),
            DrawOp::Transform(i) => {
                if let Some(p) = primitives.transforms.get(*i) {
                    apply_transform_post(target, p, scale);
                }
            }
            DrawOp::Clip(i) => {
                if let Some(p) = primitives.clips.get(*i) {
                    apply_clip(target, p, scale);
                }
            }
        }
    }

    // 兜底：若作用域栈有未闭合层，按栈序合成回主帧
    while let Some((mode, src)) = blend_stack.pop() {
        let dst: &mut FrameBuffer = match blend_stack.last_mut() {
            Some((_, parent_buf)) => parent_buf,
            None => fb,
        };
        effects::composite_blend_layer(dst, &src, mode);
    }

    // 源层与背景层合成（P2-7 兼容旧路径）
    if let Some(src) = blend_src {
        // R5266：blend 标记之后、全部 blend rect 之外的图元（后续兄弟内容）按
        // src-over 回贴主帧（css-compositing-2：混合只作用于元素自身子树组）。
        // kill-switch `ZW_BLEND_SIBLING_RECOVER=0` 回退旧行为（rect 外滞留源缓冲）。
        if std::env::var("ZW_BLEND_SIBLING_RECOVER").as_deref() != Ok("0") {
            let rects: Vec<crate::geometry::Rect> = blend_list.iter().map(|b| b.rect).collect();
            effects::composite_outside_blend_rects(fb, &src, &rects, scale);
        }
        for blend in blend_list {
            effects::composite_blend(fb, &src, &blend, scale);
        }
    }
}

/// 旧版兼容入口 — 仅渲染 fills + rounded_rects + glyphs。
///
/// 保留此函数是为了向后兼容。新代码应使用 `render_full_scene()`。
#[allow(clippy::too_many_arguments)]
pub fn render_scene_to_framebuffer(
    width: u32,
    height: u32,
    scale_factor: f32,
    fills: &[FillPrimitive],
    rounded_rects: &[RoundedRectPrimitive],
    font_loader: &FontLoader,
    glyph_cache: &mut GlyphCache,
    glyphs: &[GlyphDraw],
    overlay_fills: &[FillPrimitive],
    overlay_glyphs: &[GlyphDraw],
    overlay_rounded_rects: &[RoundedRectPrimitive],
) -> FrameBuffer {
    let scale = normalize_scale_factor(scale_factor);
    let physical_width = scale_dimension(width, scale);
    let physical_height = scale_dimension(height, scale);
    // new_filled：一次 memset 构造白底（免 new + clear 两遍全缓冲写，1080p 省 ~4.6MB 写）
    let mut fb = FrameBuffer::new_filled(physical_width, physical_height, 255, 255, 255, 255);

    for fill in fills {
        fill_rect(&mut fb, fill, scale);
    }

    for rr in rounded_rects {
        fill_rounded_rect(&mut fb, rr, scale);
    }

    for glyph in glyphs {
        draw_glyph(&mut fb, glyph, scale, font_loader, glyph_cache);
    }

    for fill in overlay_fills {
        fill_rect(&mut fb, fill, scale);
    }

    for rr in overlay_rounded_rects {
        fill_rounded_rect(&mut fb, rr, scale);
    }

    for glyph in overlay_glyphs {
        draw_glyph(&mut fb, glyph, scale, font_loader, glyph_cache);
    }

    fb
}

// ─── 基础图元渲染 ───

/// S3：有 `region` 时将 fill 裁剪到脏区再绘制，避免全视口背景污染区外像素。
///
/// region 契约为物理像素，fill.rect 为 CSS 逻辑：region ÷scale 换算回 CSS 后求交，
/// 交给 [`fill_rect`] 统一缩放。scale=1 与 2 的幂逐位精确；非 2 的幂 scale 除法
/// 有亚像素舍入，仅影响裁剪边界像素归属（floor/ceil 外扩语义不丢区内内容）。
fn fill_rect_for_region(fb: &mut FrameBuffer, fill: &FillPrimitive, scale: f32, region: Option<Rect>) {
    let rect = match region {
        Some(r) => {
            let r_css = Rect::new(
                r.origin.x / scale,
                r.origin.y / scale,
                r.size.width / scale,
                r.size.height / scale,
            );
            match fill.rect.intersection(&r_css) {
                Some(inter) => inter,
                None => return,
            }
        }
        None => fill.rect,
    };
    fill_rect(
        fb,
        &FillPrimitive {
            rect,
            color: fill.color,
        },
        scale,
    );
}

fn fill_rect(fb: &mut FrameBuffer, fill: &FillPrimitive, scale: f32) {
    let left = (fill.rect.left() * scale).floor().max(0.0) as u32;
    let top = (fill.rect.top() * scale).floor().max(0.0) as u32;
    let right = (fill.rect.right() * scale).ceil().max(0.0).min(fb.width as f32) as u32;
    let bottom = (fill.rect.bottom() * scale).ceil().max(0.0).min(fb.height as f32) as u32;

    if left >= right || top >= bottom {
        return;
    }

    // 性能门禁优化 S4（2026-08-08）：alpha 计算提出内层循环；
    // 不透明填充行切片直写（免 set_pixel 调用 + 免逐像素 alpha 分支）。
    let src_a = fill.color.a as f32 / 255.0;
    if src_a >= 1.0 {
        let row_stride = fb.width as usize * 4;
        let start = left as usize * 4;
        let end = right as usize * 4;
        let (r, g, b) = (fill.color.r, fill.color.g, fill.color.b);
        for y in top..bottom {
            let row = y as usize * row_stride;
            let mut i = row + start;
            while i < row + end {
                fb.data[i] = r;
                fb.data[i + 1] = g;
                fb.data[i + 2] = b;
                fb.data[i + 3] = 255;
                i += 4;
            }
        }
    } else if src_a > 0.0 {
        for y in top..bottom {
            for x in left..right {
                blend_pixel(fb, x, y, fill.color, 255);
            }
        }
    }
}

/// 光栅化圆角矩形 — 对每个像素判断是否在圆角矩形内。
fn fill_rounded_rect(fb: &mut FrameBuffer, rr: &RoundedRectPrimitive, scale: f32) {
    // 外扩 1px：分数边和圆角过渡带落在 floor/ceil 盒之外时仍要写入 coverage。
    let left = ((rr.rect.left() * scale) - 1.0).floor().max(0.0) as u32;
    let top = ((rr.rect.top() * scale) - 1.0).floor().max(0.0) as u32;
    let right = ((rr.rect.right() * scale) + 1.0).ceil().min(fb.width as f32) as u32;
    let bottom = ((rr.rect.bottom() * scale) + 1.0).ceil().min(fb.height as f32) as u32;

    if left >= right || top >= bottom {
        return;
    }

    let tl_r = rr.top_left_radius * scale;
    let tr_r = rr.top_right_radius * scale;
    let br_r = rr.bottom_right_radius * scale;
    let bl_r = rr.bottom_left_radius * scale;

    let x0 = rr.rect.left() * scale;
    let y0 = rr.rect.top() * scale;
    let x1 = rr.rect.right() * scale;
    let y1 = rr.rect.bottom() * scale;

    // 与 fill_rect 一致的 alpha 处理：不透明直接 set_pixel，半透明 blend_pixel
    // 与背景合成。旧实现硬编码 alpha=255 + set_pixel，致 rgba() 半透明圆角背景
    //（如 morning.work .item-tag 的 var(--color-primary-alpha-05)）被渲染为实色。
    // 圆角与分数边按 1px 线性 coverage 混合，避免 morning.work 行内 `code` 芯片
    // 的 4px 角被硬切成阶梯，看起来比方框更方。
    for y in top..bottom {
        let fy = y as f32 + 0.5;
        for x in left..right {
            let fx = x as f32 + 0.5;
            let coverage = rounded_rect_coverage(fx, fy, x0, y0, x1, y1, tl_r, tr_r, br_r, bl_r);
            if coverage <= 0.0 {
                continue;
            }
            let alpha = (coverage * 255.0).round() as u8;
            if alpha == 0 {
                continue;
            }
            if alpha == 255 && rr.color.a == 255 {
                fb.set_pixel(x, y, [rr.color.r, rr.color.g, rr.color.b, 255]);
            } else if rr.color.a > 0 {
                blend_pixel(fb, x, y, rr.color, alpha);
            }
        }
    }
}

/// 圆角矩形有符号距离：负值在盒内。四角半径可不同，按象限取对应半径。
#[allow(clippy::too_many_arguments)]
fn rounded_rect_signed_distance(
    fx: f32,
    fy: f32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    tl_r: f32,
    tr_r: f32,
    br_r: f32,
    bl_r: f32,
) -> f32 {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let radius = if fx < cx {
        if fy < cy { tl_r } else { bl_r }
    } else if fy < cy {
        tr_r
    } else {
        br_r
    }
    .max(0.0);
    let half_w = ((x1 - x0) * 0.5).max(0.0);
    let half_h = ((y1 - y0) * 0.5).max(0.0);
    let radius = radius.min(half_w).min(half_h);
    let qx = (fx - cx).abs() - (half_w - radius);
    let qy = (fy - cy).abs() - (half_h - radius);
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    let inside = qx.max(qy).min(0.0);
    outside + inside - radius
}

/// 像素中心到圆角矩形的 1px 线性 coverage。整数对齐的直边保持 0/1。
#[allow(clippy::too_many_arguments)]
fn rounded_rect_coverage(
    fx: f32,
    fy: f32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    tl_r: f32,
    tr_r: f32,
    br_r: f32,
    bl_r: f32,
) -> f32 {
    (0.5 - rounded_rect_signed_distance(fx, fy, x0, y0, x1, y1, tl_r, tr_r, br_r, bl_r)).clamp(0.0, 1.0)
}

/// 判断像素 (fx, fy) 是否在圆角矩形内。
#[allow(clippy::too_many_arguments)]
fn is_inside_rounded_rect(
    fx: f32,
    fy: f32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    tl_r: f32,
    tr_r: f32,
    br_r: f32,
    bl_r: f32,
) -> bool {
    if fx < x0 + tl_r && fy < y0 + tl_r {
        let dx = fx - (x0 + tl_r);
        let dy = fy - (y0 + tl_r);
        return dx * dx + dy * dy <= tl_r * tl_r;
    }
    if fx > x1 - tr_r && fy < y0 + tr_r {
        let dx = fx - (x1 - tr_r);
        let dy = fy - (y0 + tr_r);
        return dx * dx + dy * dy <= tr_r * tr_r;
    }
    if fx > x1 - br_r && fy > y1 - br_r {
        let dx = fx - (x1 - br_r);
        let dy = fy - (y1 - br_r);
        return dx * dx + dy * dy <= br_r * br_r;
    }
    if fx < x0 + bl_r && fy > y1 - bl_r {
        let dx = fx - (x0 + bl_r);
        let dy = fy - (y1 - bl_r);
        return dx * dx + dy * dy <= bl_r * bl_r;
    }
    true
}

fn draw_glyph(
    fb: &mut FrameBuffer,
    glyph: &GlyphDraw,
    scale: f32,
    font_loader: &FontLoader,
    glyph_cache: &mut GlyphCache,
) {
    let Some(bitmap) = resolve_glyph_bitmap(glyph, scale, font_loader, glyph_cache) else {
        return;
    };

    if bitmap.width == 0 || bitmap.height == 0 {
        return;
    }

    let (gx, gy) = glyph_top_left(
        glyph.x * scale,
        glyph.baseline_y * scale,
        bitmap.x_offset,
        bitmap.y_offset,
        bitmap.height,
    );
    let start_x = gx.round() as i32;
    let start_y = gy.round() as i32;

    for row in 0..bitmap.height {
        for col in 0..bitmap.width {
            let px = start_x + col as i32;
            let py = start_y + row as i32;
            if px < 0 || py < 0 || px >= fb.width as i32 || py >= fb.height as i32 {
                continue;
            }

            let alpha = bitmap.data[row as usize * bitmap.width as usize + col as usize];
            if alpha == 0 {
                continue;
            }
            blend_pixel(fb, px as u32, py as u32, glyph.color, alpha);
        }
    }
}

/// 从 GlyphPrimitive 渲染文字（使用 font_id + glyph_id 而非 char）。
fn draw_glyph_primitive(
    fb: &mut FrameBuffer,
    glyph: &crate::primitive::GlyphPrimitive,
    variations: &[crate::font::OpenTypeVariation],
    scale: f32,
    font_loader: &FontLoader,
    glyph_cache: &mut GlyphCache,
) {
    let physical_font_size = glyph.font_size * scale;
    let raw_font_id = glyph.font_id.0;
    let raw_variations = font_loader.resolved_font_variations(raw_font_id, variations);
    let key = match glyph.font_glyph_index() {
        Some(glyph_index) => {
            GlyphKey::new_indexed_with_variations(raw_font_id, glyph_index, physical_font_size, &raw_variations)
        }
        None => GlyphKey::new_with_variations(raw_font_id, glyph.glyph_id, physical_font_size, &raw_variations),
    };

    // 尝试从缓存获取（raw 键直查）
    if let Some(cached) = glyph_cache.get(&key) {
        if cached.width > 0 && cached.height > 0 {
            blit_glyph_primitive(fb, glyph, cached, scale);
        }
        return;
    }

    // 整形后的 glyph index 只在指定字体 face 内有效。若 compositor 没有该 renderer-local
    // face（例如尚未传递的网页字体），改按 Unicode code point 回退，避免静默丢字。
    if let Some(glyph_index) = glyph.font_glyph_index()
        && let Ok(bitmap) = font_loader.rasterize_glyph_index_with_variations(
            raw_font_id,
            glyph_index,
            physical_font_size,
            &raw_variations,
        )
        && bitmap.width > 0
        && bitmap.height > 0
    {
        let _ = glyph_cache.get_or_insert_with(key, || Ok(bitmap.clone()));
        blit_glyph_primitive(fb, glyph, &bitmap, scale);
        return;
    }

    // fallback 已解析映射 → resolved 键命中（避免每帧重光栅化：raw 键与插入键
    // 不一致会永久 miss，见 GlyphCache::resolved 注释）
    if let Some(resolved_id) = glyph_cache.resolved_font_id(&key) {
        let resolved_variations = font_loader.resolved_font_variations(resolved_id, variations);
        let rkey = GlyphKey::new_with_variations(resolved_id, glyph.glyph_id, physical_font_size, &resolved_variations);
        if let Some(cached) = glyph_cache.get(&rkey) {
            if cached.width > 0 && cached.height > 0 {
                blit_glyph_primitive(fb, glyph, cached, scale);
            }
            return;
        }
    }

    // 通过 font_loader 渲染 glyph
    let Some(ch) = glyph.code_point() else {
        return;
    };

    if let Ok((resolved_id, bitmap)) =
        font_loader.rasterize_glyph_with_fallback_and_variations(raw_font_id, ch, physical_font_size, variations)
        && bitmap.width > 0
        && bitmap.height > 0
    {
        glyph_cache.record_resolution(&key, resolved_id);
        let resolved_variations = font_loader.resolved_font_variations(resolved_id, variations);
        let cache_key =
            GlyphKey::new_with_variations(resolved_id, glyph.glyph_id, physical_font_size, &resolved_variations);
        let _ = glyph_cache.get_or_insert_with(cache_key, || Ok(bitmap.clone()));
        blit_glyph_primitive(fb, glyph, &bitmap, scale);
    }
}

/// 将 display-list 字形从基线坐标转换为位图左上角后再绘制。
fn blit_glyph_primitive(
    fb: &mut FrameBuffer,
    glyph: &crate::primitive::GlyphPrimitive,
    bitmap: &crate::font::GlyphBitmap,
    scale: f32,
) {
    let (x, y) = glyph_top_left(
        glyph.x * scale,
        glyph.y * scale,
        bitmap.x_offset,
        bitmap.y_offset,
        bitmap.height,
    );
    blit_glyph_bitmap(fb, bitmap, x, y, glyph.color, glyph.rotation, glyph.synthetic_italic);
}

/// 将字形位图合成到帧缓冲。
///
/// `rotation` 为弧度，0.0 表示不旋转，FRAC_PI_2 表示顺时针 90°。
/// 对于垂直书写模式，字形需要旋转 90° 使文字从上到下排列。
/// `synthetic_italic`（R2497）：true 时对非旋转字形应用 ~14° 水平 shear
/// （系统字体无 italic face 时的合成斜体，对齐 chromium）。
///
/// kill-switch：env `ZW_SYNTHETIC_ITALIC=0` 关闭（强制不 shear，回退现状 upright）。
fn blit_glyph_bitmap(
    fb: &mut FrameBuffer,
    bitmap: &crate::font::GlyphBitmap,
    x: f32,
    y: f32,
    color: Color,
    rotation: f32,
    synthetic_italic: bool,
) {
    // R2497 kill-switch：env 关闭时强制 synthetic_italic=false（不 shear）。
    let synthetic_italic = synthetic_italic && !matches!(std::env::var("ZW_SYNTHETIC_ITALIC"), Ok(v) if v == "0");
    let start_x = x.round() as i32;
    let start_y = y.round() as i32;

    // 判断是否为 ~90° 旋转（容差 ±0.1 弧度）
    let is_rotated_90 = (rotation - std::f32::consts::FRAC_PI_2).abs() < 0.1;
    // R4443：−90°（逆时针，sideways-lr 字形取向）。
    let is_rotated_90_ccw = (rotation + std::f32::consts::FRAC_PI_2).abs() < 0.1;

    if is_rotated_90 {
        // 顺时针旋转 90°：原始 (col, row) → 旋转后 (row, width - 1 - col)
        // 旋转后位图尺寸：width × height → height × width
        let bmp_w = bitmap.width as i32;
        let bmp_h = bitmap.height as i32;
        for row in 0..bmp_h {
            for col in 0..bmp_w {
                // 顺时针 90° 旋转后的坐标
                let rotated_col = row;
                let rotated_row = bmp_w - 1 - col;

                let px = start_x + rotated_col;
                let py = start_y + rotated_row;
                if px < 0 || py < 0 || px >= fb.width as i32 || py >= fb.height as i32 {
                    continue;
                }

                let alpha = bitmap.data[row as usize * bitmap.width as usize + col as usize];
                if alpha == 0 {
                    continue;
                }
                blend_pixel(fb, px as u32, py as u32, color, alpha);
            }
        }
    } else if is_rotated_90_ccw {
        // R4443：逆时针旋转 90°（sideways-lr 字形取向）：原始 (col, row) → (h-1-row, col)
        // 旋转后位图尺寸：width × height → height × width（脚印与 CW 相同，朝向镜像）。
        let bmp_w = bitmap.width as i32;
        let bmp_h = bitmap.height as i32;
        for row in 0..bmp_h {
            for col in 0..bmp_w {
                let rotated_col = bmp_h - 1 - row;
                let rotated_row = col;

                let px = start_x + rotated_col;
                let py = start_y + rotated_row;
                if px < 0 || py < 0 || px >= fb.width as i32 || py >= fb.height as i32 {
                    continue;
                }

                let alpha = bitmap.data[row as usize * bitmap.width as usize + col as usize];
                if alpha == 0 {
                    continue;
                }
                blend_pixel(fb, px as u32, py as u32, color, alpha);
            }
        }
    } else {
        // R2497 synthetic italic：每行水平偏移 shear_dx = (row - height/2) * ITALIC_SKEW。
        // 锚 height/2 使 shear 上下对称（近似 chromium 基线锚；A/B 后可调）。
        // ITALIC_SKEW = tan(14°) ≈ 0.249。
        const ITALIC_SKEW: f32 = 0.249;
        let anchor = bitmap.height as f32 / 2.0;
        for row in 0..bitmap.height {
            let shear_dx = if synthetic_italic {
                ((row as f32 - anchor) * ITALIC_SKEW).round() as i32
            } else {
                0
            };
            for col in 0..bitmap.width {
                let px = start_x + col as i32 + shear_dx;
                let py = start_y + row as i32;
                if px < 0 || py < 0 || px >= fb.width as i32 || py >= fb.height as i32 {
                    continue;
                }

                let alpha = bitmap.data[row as usize * bitmap.width as usize + col as usize];
                if alpha == 0 {
                    continue;
                }
                blend_pixel(fb, px as u32, py as u32, color, alpha);
            }
        }
    }
}

fn resolve_glyph_bitmap(
    glyph: &GlyphDraw,
    scale: f32,
    font_loader: &FontLoader,
    glyph_cache: &mut GlyphCache,
) -> Option<std::sync::Arc<crate::font::GlyphBitmap>> {
    let physical_font_size = glyph.font_size * scale;
    let primary_variations = font_loader.resolved_font_variations(glyph.font_id, glyph.variations());
    let primary_key = match glyph.font_glyph_index {
        Some(glyph_index) => {
            GlyphKey::new_indexed_with_variations(glyph.font_id, glyph_index, physical_font_size, &primary_variations)
        }
        None => GlyphKey::new_with_variations(glyph.font_id, glyph.ch as u32, physical_font_size, &primary_variations),
    };
    if let Some(cached) = glyph_cache.get_shared(&primary_key) {
        return Some(cached);
    }
    if let Some(glyph_index) = glyph.font_glyph_index {
        let bitmap = font_loader
            .rasterize_glyph_index_with_variations(glyph.font_id, glyph_index, physical_font_size, &primary_variations)
            .ok()?;
        glyph_cache
            .get_or_insert_with(primary_key.clone(), || Ok(bitmap))
            .ok()?;
        return glyph_cache.get_shared(&primary_key);
    }
    // fallback 已解析映射 → resolved 键命中（同 draw_glyph_primitive）
    if let Some(resolved_id) = glyph_cache.resolved_font_id(&primary_key) {
        let resolved_variations = font_loader.resolved_font_variations(resolved_id, glyph.variations());
        let rkey =
            GlyphKey::new_with_variations(resolved_id, glyph.ch as u32, physical_font_size, &resolved_variations);
        if let Some(cached) = glyph_cache.get_shared(&rkey) {
            return Some(cached);
        }
    }

    let (resolved_id, bitmap) = font_loader
        .rasterize_glyph_with_fallback_and_variations(glyph.font_id, glyph.ch, physical_font_size, glyph.variations())
        .ok()?;
    glyph_cache.record_resolution(&primary_key, resolved_id);
    let resolved_variations = font_loader.resolved_font_variations(resolved_id, glyph.variations());
    let key = GlyphKey::new_with_variations(resolved_id, glyph.ch as u32, physical_font_size, &resolved_variations);
    // S4：命中路径免位图拷贝（Arc 共享）；miss 插入后经 get_shared 取共享句柄
    glyph_cache.get_or_insert_with(key.clone(), || Ok(bitmap)).ok()?;
    glyph_cache.get_shared(&key)
}

fn blend_pixel(fb: &mut FrameBuffer, x: u32, y: u32, color: Color, alpha: u8) {
    // S4：直接读写 data 切片（免 get_pixel/set_pixel 调用与重复索引计算）
    let idx = ((y * fb.width + x) * 4) as usize;
    let src_a = alpha as f32 / 255.0 * (color.a as f32 / 255.0);
    if src_a <= 0.0 {
        return;
    }
    let inv_a = 1.0 - src_a;
    let d = &mut fb.data[idx..idx + 4];
    if d[3] == 255 {
        // 不透明主帧快路径
        let r = color.r as f32 * src_a + d[0] as f32 * inv_a;
        let g = color.g as f32 * src_a + d[1] as f32 * inv_a;
        let b = color.b as f32 * src_a + d[2] as f32 * inv_a;
        d[0] = r.round() as u8;
        d[1] = g.round() as u8;
        d[2] = b.round() as u8;
        d[3] = 255;
    } else if d[3] == 0 {
        // 透明离屏层：保留直通 alpha，避免 opacity 源与黑底预乘失真
        d[0] = color.r;
        d[1] = color.g;
        d[2] = color.b;
        d[3] = (src_a * 255.0).round().clamp(0.0, 255.0) as u8;
    } else {
        let dst_a = d[3] as f32 / 255.0;
        let out_a = src_a + dst_a * inv_a;
        if out_a > 0.0 {
            let da_inv = dst_a * inv_a;
            d[0] = ((color.r as f32 * src_a + d[0] as f32 * da_inv) / out_a)
                .round()
                .clamp(0.0, 255.0) as u8;
            d[1] = ((color.g as f32 * src_a + d[1] as f32 * da_inv) / out_a)
                .round()
                .clamp(0.0, 255.0) as u8;
            d[2] = ((color.b as f32 * src_a + d[2] as f32 * da_inv) / out_a)
                .round()
                .clamp(0.0, 255.0) as u8;
            d[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// 渲染图片图元 — 将 RGBA 像素数据合成到帧缓冲。
fn render_image(fb: &mut FrameBuffer, image: &ImagePrimitive, scale: f32, image_cache: &mut ImageCache) {
    // source 映射基 = **完整 image.rect**（保持原始分辨率，不因裁剪缩放）。
    // crop 语义（R294）：clip 窗口只收窄绘制区域，source 仍按完整 rect 映射。
    let rect_left = image.rect.left() * scale;
    let rect_top = image.rect.top() * scale;
    let rect_w = (image.rect.right() - image.rect.left()) * scale;
    let rect_h = (image.rect.bottom() - image.rect.top()) * scale;

    // R3761：SVG 放大绘制（rect 高分尺寸 > 固有位图）→ 按目标尺寸矢量重栅格化，
    // 消除位图插值的宽渐变带（chromium 同为矢量栅格化语义）。取不到（非 SVG /
    // 缩小 / 超预算/条目不存在）回退固有位图 get（None → 缓存未命中，跳过绘制）。
    let data = match image_cache.get_rasterized(
        &image.image_key,
        rect_w.ceil().max(1.0) as u32,
        rect_h.ceil().max(1.0) as u32,
    ) {
        Some(hi) => Some(hi),
        None => image_cache.get(&image.image_key),
    };
    let Some(data) = data else {
        return;
    };
    if rect_w <= 0.0 || rect_h <= 0.0 {
        image_cache.release(&image.image_key);
        return;
    }

    // 实际绘制区域 = rect ∩ clip（None 时 = rect），再裁到 framebuffer 边界
    let mut draw_left = rect_left;
    let mut draw_top = rect_top;
    let mut draw_right = rect_left + rect_w;
    let mut draw_bottom = rect_top + rect_h;
    if let Some(clip) = &image.clip {
        draw_left = draw_left.max(clip.left() * scale);
        draw_top = draw_top.max(clip.top() * scale);
        draw_right = draw_right.min(clip.right() * scale);
        draw_bottom = draw_bottom.min(clip.bottom() * scale);
    }
    let left = draw_left.floor().max(0.0) as u32;
    let top = draw_top.floor().max(0.0) as u32;
    let right = draw_right.ceil().min(fb.width as f32) as u32;
    let bottom = draw_bottom.ceil().min(fb.height as f32) as u32;

    if left >= right || top >= bottom {
        image_cache.release(&image.image_key);
        return;
    }

    // R5155（css-contain-1 §3.1 paint containment 圆角裁剪）：clip 窗口四角圆角
    // 测试参数（None = 矩形窗口，零额外开销）。窗口坐标 = clip 窗口物理 px（非
    // framebuffer 交集后），与 helpers 裁剪端语义一致。
    let rounding = image.clip_radius.as_ref().and_then(|radii| {
        let Some(clip) = &image.clip else { return None };
        let (tl, tr, br, bl) = (radii[0] * scale, radii[1] * scale, radii[2] * scale, radii[3] * scale);
        (tl > 0.0 || tr > 0.0 || br > 0.0 || bl > 0.0).then(|| {
            (
                clip.left() * scale,
                clip.top() * scale,
                clip.right() * scale,
                clip.bottom() * scale,
                (tl, tr, br, bl),
            )
        })
    });

    // 纯色图片优化：跳过双线性插值，直接填充目标矩形
    // 消除小尺寸 swatch 图片（如 1x1-green.png）缩放到大尺寸时的边缘伪影
    if let Some(color) = data.solid_color() {
        let [sr, sg, sb, sa] = color;
        if sa == 0 {
            image_cache.release(&image.image_key);
            return; // 全透明，跳过
        }
        for y in top..bottom {
            for x in left..right {
                if x >= fb.width || y >= fb.height {
                    continue;
                }
                if let Some((x0, y0, x1, y1, (tl, tr, br, bl))) = rounding
                    && !is_inside_rounded_rect(x as f32 + 0.5, y as f32 + 0.5, x0, y0, x1, y1, tl, tr, br, bl)
                {
                    continue;
                }
                if sa == 255 {
                    fb.set_pixel(x, y, [sr, sg, sb, 255]);
                } else {
                    let c = Color::rgba(sr, sg, sb, sa);
                    blend_pixel(fb, x, y, c, 255);
                }
            }
        }
        image_cache.release(&image.image_key);
        return;
    }

    // 双线性插值缩放采样：source 映射到完整 rect，仅绘制 [left,right)×[top,bottom)。
    // R3906：image.source = Some(归一化子矩形) 时只采样源的该区域（border-image 9-slice——
    // 每片把 slice 切出的源区域拉伸到对应目标片；归一化坐标对位图与 SVG 重栅格化两类源
    // 一致——SVG 位图是按目标尺寸重渲染的整图，子区随位图等比缩放）；None 保持整图映射。
    let (src_base_x, src_base_y, src_w_f, src_h_f) = match image.source {
        Some(s) if s.size.width > 0.0 && s.size.height > 0.0 => (
            s.origin.x * data.width as f32,
            s.origin.y * data.height as f32,
            s.size.width * data.width as f32,
            s.size.height * data.height as f32,
        ),
        _ => (0.0, 0.0, data.width as f32, data.height as f32),
    };
    for py in top..bottom {
        // 映射到源图像坐标（中心对齐，相对完整 rect；source 子矩形时基点平移到子区原点）
        let src_y = ((py as f32 + 0.5 - rect_top) / rect_h) * src_h_f - 0.5 + src_base_y;
        let src_y0 = (src_y.floor().max(0.0) as u32).min(data.height.saturating_sub(1));
        let src_y1 = (src_y0 + 1).min(data.height.saturating_sub(1));
        let fy = src_y - src_y0 as f32;

        for px in left..right {
            let src_x = ((px as f32 + 0.5 - rect_left) / rect_w) * src_w_f - 0.5 + src_base_x;
            let src_x0 = (src_x.floor().max(0.0) as u32).min(data.width.saturating_sub(1));
            let src_x1 = (src_x0 + 1).min(data.width.saturating_sub(1));
            let fx = src_x - src_x0 as f32;

            // 双线性插值：4 个邻近像素加权平均
            let [r00, g00, b00, a00] = data.get_pixel(src_x0, src_y0);
            let [r10, g10, b10, a10] = data.get_pixel(src_x1, src_y0);
            let [r01, g01, b01, a01] = data.get_pixel(src_x0, src_y1);
            let [r11, g11, b11, a11] = data.get_pixel(src_x1, src_y1);

            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;

            let src_r = (r00 as f32 * w00 + r10 as f32 * w10 + r01 as f32 * w01 + r11 as f32 * w11 + 0.5) as u8;
            let src_g = (g00 as f32 * w00 + g10 as f32 * w10 + g01 as f32 * w01 + g11 as f32 * w11 + 0.5) as u8;
            let src_b = (b00 as f32 * w00 + b10 as f32 * w10 + b01 as f32 * w01 + b11 as f32 * w11 + 0.5) as u8;
            let src_a = (a00 as f32 * w00 + a10 as f32 * w10 + a01 as f32 * w01 + a11 as f32 * w11 + 0.5) as u8;

            if px >= fb.width || py >= fb.height {
                continue;
            }

            if let Some((x0, y0, x1, y1, (tl, tr, br, bl))) = rounding
                && !is_inside_rounded_rect(px as f32 + 0.5, py as f32 + 0.5, x0, y0, x1, y1, tl, tr, br, bl)
            {
                continue;
            }

            if src_a == 255 {
                fb.set_pixel(px, py, [src_r, src_g, src_b, 255]);
            } else if src_a > 0 {
                let color = Color::rgba(src_r, src_g, src_b, src_a);
                blend_pixel(fb, px, py, color, 255);
            }
        }
    }
    image_cache.release(&image.image_key);
}

/// 应用矩形裁剪 — 将裁剪区域外的像素清除为透明。
fn apply_clip(fb: &mut FrameBuffer, clip: &ClipPrimitive, scale: f32) {
    let clip_left = (clip.rect.left() * scale).floor().max(0.0) as u32;
    let clip_top = (clip.rect.top() * scale).floor().max(0.0) as u32;
    let clip_right = (clip.rect.right() * scale).ceil().min(fb.width as f32) as u32;
    let clip_bottom = (clip.rect.bottom() * scale).ceil().min(fb.height as f32) as u32;

    // S4：行切片整体填充（清除色为全 255 白，fill(255) 即正确；免逐像素 set_pixel）
    let row_stride = fb.width as usize * 4;
    // 清除裁剪区域上方的像素
    for y in 0..clip_top.min(fb.height) {
        fb.data[y as usize * row_stride..(y as usize + 1) * row_stride].fill(255);
    }

    // 清除裁剪区域下方的像素
    for y in clip_bottom..fb.height {
        fb.data[y as usize * row_stride..(y as usize + 1) * row_stride].fill(255);
    }

    // 清除裁剪区域左右两侧的像素
    for y in clip_top..clip_bottom {
        let row = y as usize * row_stride;
        fb.data[row..row + clip_left as usize * 4].fill(255);
        fb.data[row + clip_right as usize * 4..row + row_stride].fill(255);
    }
}

/// 应用变换后处理 — 对 TransformPrimitive 区域内的像素执行仿射变换。
///
/// 在 CPU 渲染器中，变换通过「反向采样」实现：
/// 对输出区域中的每个像素，通过逆变换映射到源像素位置，然后复制颜色。
fn apply_transform_post(fb: &mut FrameBuffer, transform: &TransformPrimitive, scale: f32) {
    let rect = transform.rect;
    let left = (rect.left() * scale).floor().max(0.0) as u32;
    let top = (rect.top() * scale).floor().max(0.0) as u32;
    let right = (rect.right() * scale).ceil().min(fb.width as f32) as u32;
    let bottom = (rect.bottom() * scale).ceil().min(fb.height as f32) as u32;

    if left >= right || top >= bottom {
        return;
    }

    // 仿射矩阵: | a  c  tx |   逆矩阵: 1/det * | d  -c  (c*ty - d*tx) |
    //            | b  d  ty |                     | -b  a  (b*tx - a*ty) |
    //            | 0  0   1 |                     |  0  0       det       |
    let det = transform.a * transform.d - transform.b * transform.c;
    if det.abs() < 1e-10 {
        return; // 奇异矩阵，跳过
    }

    let inv_det = 1.0 / det;
    let inv_a = transform.d * inv_det;
    let inv_c = -transform.c * inv_det;
    let inv_tx = (transform.c * transform.ty - transform.d * transform.tx) * inv_det;
    let inv_b = -transform.b * inv_det;
    let inv_d = transform.a * inv_det;
    let inv_ty = (transform.b * transform.tx - transform.a * transform.ty) * inv_det;

    // 保存原始像素
    let w = (right - left) as usize;
    let h = (bottom - top) as usize;
    let mut src_pixels = vec![[255u8; 4]; w * h];
    for y in 0..h {
        for x in 0..w {
            src_pixels[y * w + x] = fb.get_pixel(left + x as u32, top + y as u32);
        }
    }

    // 清除区域为白色
    for y in top..bottom {
        for x in left..right {
            fb.set_pixel(x, y, [255, 255, 255, 255]);
        }
    }

    // 反向采样（R5007：像素中心 + 双线性插值，对齐 chromium/Skia 变换栅格化约定）
    // R3833：inv_tx/inv_ty 已是「含 origin 的全矩阵」的逆平移分量（由 tx/ty 推得，
    // tx/ty 在 helpers 层已并入 origin 项），故源采样 = inv*p + inv_t——旧实现再做
    // 一次 (p - o) + o 的 origin 补偿 = 双重补偿，origin ≠ (0,0) 且矩阵含 d<0 /
    // 镜像等时源点采样越界 → 内容丢失（scaleY(-1) 镜像渲染全白，
    // transform3d-scale-007 ref 页；chromium 镜像就位）。
    //
    // R5007（css-transforms-1 §transform-rendering 渲染精度对齐）：旧实现以像素
    // **角点** (x, y) 为采样坐标 + round 最近邻——变换后边缘相位偏移 1px 且 AA 渐变
    // 被二值化（transform-background-001：fringe 值 (191,191,207) 与 ref 逐字节相同
    // 但位置 +1px，788px 超差）。chromium/Skia 以像素**中心** (x+0.5, y+0.5) 反向
    // 映射 + 双线性重采样（旋转/缩放层的标准栅格化路径）。整型对齐映射（90°/180°
    // 整数 origin）下双线性退化为精确 texel 拷贝（fx=fy=0），内部实心区不受影响，
    // 仅 AA fringe 亚像素相位得到插值。采样点落在保存区域外 → 保持清白（区域闭合
    // 语义不变）；区域内边界 texel 索引 clamp（边缘扩展，仅影响区域内 1px 带）。
    for y in top..bottom {
        for x in left..right {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;

            // 应用逆变换
            let src_x = inv_a * px + inv_c * py + inv_tx;
            let src_y = inv_b * px + inv_d * py + inv_ty;

            if src_x < left as f32 || src_x >= right as f32 || src_y < top as f32 || src_y >= bottom as f32 {
                continue; // 采样点在区域外 → 保持清白
            }

            // texel 中心约定：texel i 的中心在 i+0.5；u = s − 0.5 ∈ [i, i+1) → i0 = ⌊u⌋
            let u = src_x - 0.5;
            let v = src_y - 0.5;
            let x0 = u.floor() as i32;
            let y0 = v.floor() as i32;
            let fx = u - x0 as f32;
            let fy = v - y0 as f32;
            // 区域内 clamp（边缘扩展；仅采样点贴近区域边界 1px 时生效）
            let x0c = x0.clamp(left as i32, right as i32 - 1);
            let y0c = y0.clamp(top as i32, bottom as i32 - 1);
            let x1c = (x0 + 1).clamp(left as i32, right as i32 - 1);
            let y1c = (y0 + 1).clamp(top as i32, bottom as i32 - 1);

            let base = |cx: i32, cy: i32| -> usize { (cy as usize - top as usize) * w + (cx as usize - left as usize) };
            let p00 = &src_pixels[base(x0c, y0c)];
            let p10 = &src_pixels[base(x1c, y0c)];
            let p01 = &src_pixels[base(x0c, y1c)];
            let p11 = &src_pixels[base(x1c, y1c)];
            let mut out = [0u8; 4];
            for ch in 0..4 {
                let topv = p00[ch] as f32 + (p10[ch] as f32 - p00[ch] as f32) * fx;
                let botv = p01[ch] as f32 + (p11[ch] as f32 - p01[ch] as f32) * fx;
                out[ch] = (topv + (botv - topv) * fy).round().clamp(0.0, 255.0) as u8;
            }
            fb.set_pixel(x, y, out);
        }
    }
}

#[cfg(test)]
mod tests;
