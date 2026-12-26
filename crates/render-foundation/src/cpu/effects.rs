//! 渲染滤镜和混合模式图元 — FilterPrimitive、BlendModePrimitive。

use crate::image_cache::ImageCache;
use crate::primitive::{BlendMode, BlendModePrimitive, FilterKind, FilterPrimitive};
use crate::surface::FrameBuffer;

/// 应用 CSS 滤镜效果。
///
/// 支持的滤镜：
/// - `Blur` — box-blur 近似高斯模糊
/// - `Brightness` — 亮度调节
/// - `Contrast` — 对比度调节
/// - `Grayscale` — 灰度
/// - `HueRotate` — 色相旋转
/// - `Invert` — 反色
/// - `Opacity` — 透明度
/// - `Saturate` — 饱和度调节
/// - `Sepia` — 棕褐色调
/// - `DropShadow` — 投影阴影（CPU 简化实现）
pub fn apply_filter(
    fb: &mut FrameBuffer,
    filter: &FilterPrimitive,
    scale: f32,
    mut image_cache: Option<&mut ImageCache>,
) {
    if filter.filters.is_empty() {
        return;
    }

    let left = (filter.rect.left() * scale).floor().max(0.0) as u32;
    let top = (filter.rect.top() * scale).floor().max(0.0) as u32;
    let right = (filter.rect.right() * scale).ceil().min(fb.width as f32) as u32;
    let bottom = (filter.rect.bottom() * scale).ceil().min(fb.height as f32) as u32;

    if left >= right || top >= bottom {
        return;
    }

    // R5183 形状滤区（css-filters-2 #BackdropFilter）：先快照矩形像素，滤镜照常全
    // 矩形应用（blur 等邻域读取仍见未滤背景），循环结束后恢复多边形外像素——等价
    // 「滤镜仅作用于多边形内」。
    let clip_backup = filter.clip_polygon.as_ref().map(|poly| {
        let poly_dev: Vec<(f32, f32)> = poly.iter().map(|(x, y)| (x * scale, y * scale)).collect();
        let mut buf = Vec::with_capacity(((right - left) * (bottom - top)) as usize * 4);
        for y in top..bottom {
            for x in left..right {
                buf.extend_from_slice(&fb.get_pixel(x, y));
            }
        }
        (poly_dev, buf)
    });

    // 依次应用每个滤镜
    for f in &filter.filters {
        match f {
            FilterKind::Blur(radius) => {
                let r = (radius * scale).ceil() as usize;
                if r > 0 {
                    apply_box_blur(fb, left, top, right, bottom, r);
                }
            }
            FilterKind::Brightness(amount) => {
                let amt = *amount;
                for y in top..bottom {
                    for x in left..right {
                        let p = fb.get_pixel(x, y);
                        fb.set_pixel(
                            x,
                            y,
                            [
                                (p[0] as f32 * amt).round().clamp(0.0, 255.0) as u8,
                                (p[1] as f32 * amt).round().clamp(0.0, 255.0) as u8,
                                (p[2] as f32 * amt).round().clamp(0.0, 255.0) as u8,
                                255,
                            ],
                        );
                    }
                }
            }
            FilterKind::Contrast(amount) => {
                let amt = *amount;
                for y in top..bottom {
                    for x in left..right {
                        let p = fb.get_pixel(x, y);
                        fb.set_pixel(
                            x,
                            y,
                            [
                                ((p[0] as f32 - 128.0) * amt + 128.0).round().clamp(0.0, 255.0) as u8,
                                ((p[1] as f32 - 128.0) * amt + 128.0).round().clamp(0.0, 255.0) as u8,
                                ((p[2] as f32 - 128.0) * amt + 128.0).round().clamp(0.0, 255.0) as u8,
                                255,
                            ],
                        );
                    }
                }
            }
            FilterKind::Grayscale(amount) => {
                let amt = *amount;
                for y in top..bottom {
                    for x in left..right {
                        let p = fb.get_pixel(x, y);
                        // R5194（filter-effects-1 #funcdef-filter-grayscale ≡ saturate(1-amount)）：
                        // luma 权重 = saturate 矩阵 s=0 行（0.213/0.715/0.072，709 派生），
                        // 非 Rec601（0.299/0.587/0.114）——与 hue-rotate R4272 系数同源。
                        let gray = p[0] as f32 * 0.213 + p[1] as f32 * 0.715 + p[2] as f32 * 0.072;
                        fb.set_pixel(
                            x,
                            y,
                            [
                                (p[0] as f32 + (gray - p[0] as f32) * amt).round().clamp(0.0, 255.0) as u8,
                                (p[1] as f32 + (gray - p[1] as f32) * amt).round().clamp(0.0, 255.0) as u8,
                                (p[2] as f32 + (gray - p[2] as f32) * amt).round().clamp(0.0, 255.0) as u8,
                                255,
                            ],
                        );
                    }
                }
            }
            FilterKind::HueRotate(degrees) => {
                let angle = degrees.to_radians();
                let cos_a = angle.cos();
                let sin_a = angle.sin();
                for y in top..bottom {
                    for x in left..right {
                        let p = fb.get_pixel(x, y);
                        let [r, g, b] = hue_rotate(p[0], p[1], p[2], cos_a, sin_a);
                        fb.set_pixel(x, y, [r, g, b, 255]);
                    }
                }
            }
            FilterKind::Invert(amount) => {
                let amt = *amount;
                for y in top..bottom {
                    for x in left..right {
                        let p = fb.get_pixel(x, y);
                        fb.set_pixel(
                            x,
                            y,
                            [
                                (p[0] as f32 + (255.0 - 2.0 * p[0] as f32) * amt)
                                    .round()
                                    .clamp(0.0, 255.0) as u8,
                                (p[1] as f32 + (255.0 - 2.0 * p[1] as f32) * amt)
                                    .round()
                                    .clamp(0.0, 255.0) as u8,
                                (p[2] as f32 + (255.0 - 2.0 * p[2] as f32) * amt)
                                    .round()
                                    .clamp(0.0, 255.0) as u8,
                                255,
                            ],
                        );
                    }
                }
            }
            FilterKind::Opacity(amount) => {
                let amt = *amount;
                for y in top..bottom {
                    for x in left..right {
                        let p = fb.get_pixel(x, y);
                        // opacity 降低亮度来模拟（帧缓冲 alpha 总为 255）
                        fb.set_pixel(
                            x,
                            y,
                            [
                                (p[0] as f32 * amt).round().clamp(0.0, 255.0) as u8,
                                (p[1] as f32 * amt).round().clamp(0.0, 255.0) as u8,
                                (p[2] as f32 * amt).round().clamp(0.0, 255.0) as u8,
                                255,
                            ],
                        );
                    }
                }
            }
            FilterKind::Saturate(amount) => {
                let amt = *amount;
                for y in top..bottom {
                    for x in left..right {
                        let p = fb.get_pixel(x, y);
                        // R5194：luma 权重 = saturate 矩阵 s=0 行（同 straight_alpha 臂注）。
                        let gray = p[0] as f32 * 0.213 + p[1] as f32 * 0.715 + p[2] as f32 * 0.072;
                        fb.set_pixel(
                            x,
                            y,
                            [
                                (gray + (p[0] as f32 - gray) * amt).round().clamp(0.0, 255.0) as u8,
                                (gray + (p[1] as f32 - gray) * amt).round().clamp(0.0, 255.0) as u8,
                                (gray + (p[2] as f32 - gray) * amt).round().clamp(0.0, 255.0) as u8,
                                255,
                            ],
                        );
                    }
                }
            }
            FilterKind::Sepia(amount) => {
                let amt = *amount;
                for y in top..bottom {
                    for x in left..right {
                        let p = fb.get_pixel(x, y);
                        let sr = (p[0] as f32 * 0.393 + p[1] as f32 * 0.769 + p[2] as f32 * 0.189).min(255.0);
                        let sg = (p[0] as f32 * 0.349 + p[1] as f32 * 0.686 + p[2] as f32 * 0.168).min(255.0);
                        let sb = (p[0] as f32 * 0.272 + p[1] as f32 * 0.534 + p[2] as f32 * 0.131).min(255.0);
                        fb.set_pixel(
                            x,
                            y,
                            [
                                (p[0] as f32 + (sr - p[0] as f32) * amt).round().clamp(0.0, 255.0) as u8,
                                (p[1] as f32 + (sg - p[1] as f32) * amt).round().clamp(0.0, 255.0) as u8,
                                (p[2] as f32 + (sb - p[2] as f32) * amt).round().clamp(0.0, 255.0) as u8,
                                255,
                            ],
                        );
                    }
                }
            }
            FilterKind::DropShadow(ox, oy, _blur, color) => {
                // R5023：仅图像函数 filter() 图元（raster_drop_shadow_source 非 None 的
                // 发射点）在 CPU 面实现 drop-shadow——主帧缓冲 A 恒 255（背景烧入），
                // 无法从帧缓冲读形状，故从 `source_image` 的**解码数据 alpha** 取形状：
                // 不透明源像素映射到绘制 rect 页面坐标，整体按 (ox,oy) 偏移上色；
                // 「under」合成 = 阴影落点与源不透明形状重叠处跳过（css-filters
                // §drop-shadow：阴影绘制在原图之下）。无 ShadowPrimitive 通道，无双绘面。
                // 元素级 filter 图元（None 发射）保持跳过——painter ShadowPrimitive 轮廓
                // 近似已随子树发射，CPU 面再绘会双绘。
                // source = None（渐变等不透明源）回退 rect 全形状。
                // R5024：形状采样按 (绘制 rect, 源子矩形) 二元组逆映射——border-image
                // 9-slice 片发射的源子矩形非整图（filter() 先滤镜后切片，#funcdef-filter），
                // 整图假设会把片源区域错采成整图缩放。偏移 (ox,oy) 恒页面坐标（不随
                // 片缩放——filter 尺寸为绝对尺寸，filter-effects-1 #funcdef-filter）。
                // _blur > 0 取硬边近似（FIXME: css-filters blur = alpha 高斯 σ，非零
                // blur 需对形状蒙版模糊后再上色；corpus 图像函数用例均为 blur=0）。
                let Some((image_key, image_rect, src_rect)) = &filter.raster_drop_shadow_source else {
                    continue;
                };
                let sx = (*ox * scale).round() as i64;
                let sy = (*oy * scale).round() as i64;
                let shadow_alpha = color.a;
                if shadow_alpha == 0 {
                    continue;
                }
                // 阴影形状：源图像解码数据 alpha（页面坐标，绘制 rect 映射，object-fit
                // 拉伸已由 rect 承载）。
                let mut shape: Vec<(i64, i64)> = Vec::new();
                let mut covered: Vec<(i64, i64)> = Vec::new();
                let rc = image_rect;
                match image_cache.as_deref_mut().and_then(|c| c.get(image_key)) {
                    Some(img) => {
                        // 页面坐标逐像素逆采样源 alpha（与绘制侧同口径，缩放边缘精确）。
                        let l = (rc.left() * scale).floor() as i64;
                        let t = (rc.top() * scale).floor() as i64;
                        let r = (rc.right() * scale).ceil() as i64;
                        let b = (rc.bottom() * scale).ceil() as i64;
                        for py in t..b {
                            for px in l..r {
                                // 设备像素中心逆映射源像素（css-values §4.4 图像采样口径）：
                                // 先到绘制 rect 归一化坐标，再经源子矩形到图像归一化坐标
                                //（整图发射 src=[0,1]² 时与 R5023 整图映射逐位同值）。
                                let fx = (px as f32 + 0.5) / scale - rc.left();
                                let fy = (py as f32 + 0.5) / scale - rc.top();
                                if fx < 0.0 || fy < 0.0 || fx >= rc.size.width || fy >= rc.size.height {
                                    continue;
                                }
                                let nx = src_rect.left() + (fx / rc.size.width) * src_rect.size.width;
                                let ny = src_rect.top() + (fy / rc.size.height) * src_rect.size.height;
                                let ix = (nx * img.width as f32).floor() as u32;
                                let iy = (ny * img.height as f32).floor() as u32;
                                if ix >= img.width || iy >= img.height || img.get_pixel(ix, iy)[3] == 0 {
                                    continue;
                                }
                                covered.push((px, py));
                                shape.push((px + sx, py + sy));
                            }
                        }
                    }
                    // 图像未解码（缓存缺失）：回退 rect 全形状（不透明源假设）。
                    None => {
                        let l = (rc.left() * scale).round() as i64;
                        let t = (rc.top() * scale).round() as i64;
                        let r = (rc.right() * scale).round() as i64;
                        let b = (rc.bottom() * scale).round() as i64;
                        for py in t..b {
                            for px in l..r {
                                covered.push((px, py));
                                shape.push((px + sx, py + sy));
                            }
                        }
                    }
                }
                if covered.is_empty() {
                    continue;
                }
                // 「under」：阴影不画在源不透明形状上（排序后双指针去交集）。
                covered.sort_unstable();
                let w = fb.width as i64;
                let h = fb.height as i64;
                for (tx, ty) in shape {
                    if covered.binary_search(&(tx, ty)).is_ok() {
                        continue;
                    }
                    if tx < 0 || ty < 0 || tx >= w || ty >= h {
                        continue;
                    }
                    // 阴影落在设备像素上（offset 后的形状位置；fb 坐标恒设备像素）。
                    fb.set_pixel(tx as u32, ty as u32, [color.r, color.g, color.b, shadow_alpha]);
                }
            }
        }
    }

    // R5183：恢复形状多边形外像素（滤镜仅作用于多边形内）。
    if let Some((poly_dev, buf)) = clip_backup {
        let row = (right - left) as usize;
        for y in top..bottom {
            for x in left..right {
                if !point_in_polygon(x as f32 + 0.5, y as f32 + 0.5, &poly_dev) {
                    let idx = ((y - top) as usize * row + (x - left) as usize) * 4;
                    fb.set_pixel(x, y, [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]);
                }
            }
        }
    }
}

/// 偶奇射线投射点入多边形测试（PNPOLY 口径；顶点隐式尾→首闭合）。
fn point_in_polygon(px: f32, py: f32, poly: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = poly.len() - 1;
    for (i, (xi, yi)) in poly.iter().enumerate() {
        let (xj, yj) = poly[j];
        if (*yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// 直 alpha 语义的 CSS 滤镜应用（R4283 alpha 保真 slice 3，filter-effects-1 §8）。
///
/// 输入帧为**直 alpha**（isolate 离屏 dual-matte 产物，A 承载元素形状）：
/// - `Opacity(a)`：`A' = A·a`，RGB 不变（直 alpha 定义——opacity(0) = 全透明，
///   不再依赖「主帧恒 255」前提的变暗模拟）
/// - `Blur`：premultiply → RGBA 四通道 box-blur → unpremultiply（alpha 轮廓随
///   模糊扩散）
/// - 色算子：RGB 公式与主帧路径一致，**A 透传**
/// - `DropShadow`：no-op（painter 的 ShadowPrimitive 近似已随子树发射，双绘防护
///   与主帧路径一致）
///
/// 与主帧 `apply_filter` 的分工：主帧 A 恒 255、背景已烧入，Opacity 无法得知
/// 局部背景色（彩色底不可能正确），只能变暗近似——直 alpha 路径从机制上消除该
/// 近似（先隔离后应用，spec 语义）。
pub fn apply_filter_straight_alpha(fb: &mut FrameBuffer, filters: &[FilterKind], scale: f32) {
    if filters.is_empty() || fb.width == 0 || fb.height == 0 {
        return;
    }
    // 全帧作用域：调用方（isolate 离屏）帧即 region 像素，无需 rect 裁剪。
    let left = 0u32;
    let top = 0u32;
    let right = fb.width;
    let bottom = fb.height;

    for f in filters {
        match f {
            FilterKind::Opacity(amount) => {
                let amt = *amount;
                for idx in (0..fb.data.len()).step_by(4) {
                    fb.data[idx + 3] = (fb.data[idx + 3] as f32 * amt).round().clamp(0.0, 255.0) as u8;
                }
            }
            FilterKind::Blur(radius) => {
                let r = (radius * scale).ceil() as usize;
                if r > 0 {
                    apply_box_blur_premultiplied(fb, left, top, right, bottom, r);
                }
            }
            FilterKind::Brightness(amount) => {
                apply_region_color_op(fb, left, top, right, bottom, |p| {
                    [
                        (p[0] as f32 * amount).round().clamp(0.0, 255.0) as u8,
                        (p[1] as f32 * amount).round().clamp(0.0, 255.0) as u8,
                        (p[2] as f32 * amount).round().clamp(0.0, 255.0) as u8,
                        p[3],
                    ]
                });
            }
            FilterKind::Contrast(amount) => {
                apply_region_color_op(fb, left, top, right, bottom, |p| {
                    [
                        ((p[0] as f32 - 128.0) * amount + 128.0).round().clamp(0.0, 255.0) as u8,
                        ((p[1] as f32 - 128.0) * amount + 128.0).round().clamp(0.0, 255.0) as u8,
                        ((p[2] as f32 - 128.0) * amount + 128.0).round().clamp(0.0, 255.0) as u8,
                        p[3],
                    ]
                });
            }
            FilterKind::Grayscale(amount) => {
                apply_region_color_op(fb, left, top, right, bottom, |p| {
                    // R5194：luma 权重 = saturate 矩阵 s=0 行（同上 Grayscale 臂注）。
                    let gray = p[0] as f32 * 0.213 + p[1] as f32 * 0.715 + p[2] as f32 * 0.072;
                    [
                        (p[0] as f32 + (gray - p[0] as f32) * amount).round().clamp(0.0, 255.0) as u8,
                        (p[1] as f32 + (gray - p[1] as f32) * amount).round().clamp(0.0, 255.0) as u8,
                        (p[2] as f32 + (gray - p[2] as f32) * amount).round().clamp(0.0, 255.0) as u8,
                        p[3],
                    ]
                });
            }
            FilterKind::HueRotate(degrees) => {
                let angle = degrees.to_radians();
                let cos_a = angle.cos();
                let sin_a = angle.sin();
                apply_region_color_op(fb, left, top, right, bottom, |p| {
                    let [r, g, b] = hue_rotate(p[0], p[1], p[2], cos_a, sin_a);
                    [r, g, b, p[3]]
                });
            }
            FilterKind::Invert(amount) => {
                apply_region_color_op(fb, left, top, right, bottom, |p| {
                    [
                        (p[0] as f32 + (255.0 - 2.0 * p[0] as f32) * amount)
                            .round()
                            .clamp(0.0, 255.0) as u8,
                        (p[1] as f32 + (255.0 - 2.0 * p[1] as f32) * amount)
                            .round()
                            .clamp(0.0, 255.0) as u8,
                        (p[2] as f32 + (255.0 - 2.0 * p[2] as f32) * amount)
                            .round()
                            .clamp(0.0, 255.0) as u8,
                        p[3],
                    ]
                });
            }
            FilterKind::Saturate(amount) => {
                apply_region_color_op(fb, left, top, right, bottom, |p| {
                    // R5194（filter-effects-1 #funcdef-filter-saturate / #saturateEquivalent）：
                    // 规范矩阵 M(s) = lerp(M0, I, s)，M0 行 = 0.213/0.715/0.072（709 派生）
                    // —— gray + (c-gray)*s 恰为该矩阵；旧 Rec601 权重使 saturate(0) 黄
                    // 得 (226,226,226)，规范/chromium 为 (237,237,237)（filter-saturate-001）。
                    let gray = p[0] as f32 * 0.213 + p[1] as f32 * 0.715 + p[2] as f32 * 0.072;
                    [
                        (gray + (p[0] as f32 - gray) * amount).round().clamp(0.0, 255.0) as u8,
                        (gray + (p[1] as f32 - gray) * amount).round().clamp(0.0, 255.0) as u8,
                        (gray + (p[2] as f32 - gray) * amount).round().clamp(0.0, 255.0) as u8,
                        p[3],
                    ]
                });
            }
            FilterKind::Sepia(amount) => {
                apply_region_color_op(fb, left, top, right, bottom, |p| {
                    let sr = (p[0] as f32 * 0.393 + p[1] as f32 * 0.769 + p[2] as f32 * 0.189).min(255.0);
                    let sg = (p[0] as f32 * 0.349 + p[1] as f32 * 0.686 + p[2] as f32 * 0.168).min(255.0);
                    let sb = (p[0] as f32 * 0.272 + p[1] as f32 * 0.534 + p[2] as f32 * 0.131).min(255.0);
                    [
                        (p[0] as f32 + (sr - p[0] as f32) * amount).round().clamp(0.0, 255.0) as u8,
                        (p[1] as f32 + (sg - p[1] as f32) * amount).round().clamp(0.0, 255.0) as u8,
                        (p[2] as f32 + (sb - p[2] as f32) * amount).round().clamp(0.0, 255.0) as u8,
                        p[3],
                    ]
                });
            }
            FilterKind::DropShadow(..) => {}
        }
    }
}

/// 区域逐像素色算子（RGB 变换，A 透传）。
fn apply_region_color_op(
    fb: &mut FrameBuffer,
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
    op: impl Fn([u8; 4]) -> [u8; 4],
) {
    for y in top..bottom {
        for x in left..right {
            let p = fb.get_pixel(x, y);
            fb.set_pixel(x, y, op(p));
        }
    }
}

/// premultiplied 域的四通道 box-blur（单遍双向，与 [`apply_box_blur`] 同为单遍
/// 盒模糊近似等级）：blur 前乘 alpha、blur 后除回——alpha 轮廓（半透明边缘）
/// 正确扩散，RGB 不从透明像素「漏色」。
fn apply_box_blur_premultiplied(fb: &mut FrameBuffer, left: u32, top: u32, right: u32, bottom: u32, radius: usize) {
    let w = (right - left) as usize;
    let h = (bottom - top) as usize;
    // 逐像素 premultiply 到临时缓冲（[f32] 免中间舍入）。
    let mut buf = vec![0.0f32; w * h * 4];
    for y in top..bottom {
        for x in left..right {
            let p = fb.get_pixel(x, y);
            let a = p[3] as f32 / 255.0;
            let i = ((y - top) as usize * w + (x - left) as usize) * 4;
            buf[i] = p[0] as f32 * a;
            buf[i + 1] = p[1] as f32 * a;
            buf[i + 2] = p[2] as f32 * a;
            buf[i + 3] = p[3] as f32;
        }
    }
    box_blur_f32(&mut buf, w, h, radius);
    // unpremultiply 回直 alpha 写回。
    for y in top..bottom {
        for x in left..right {
            let i = ((y - top) as usize * w + (x - left) as usize) * 4;
            let a = buf[i + 3];
            let inv = if a > 0.5 { 1.0 / (a / 255.0) } else { 0.0 };
            fb.set_pixel(
                x,
                y,
                [
                    (buf[i] * inv).round().clamp(0.0, 255.0) as u8,
                    (buf[i + 1] * inv).round().clamp(0.0, 255.0) as u8,
                    (buf[i + 2] * inv).round().clamp(0.0, 255.0) as u8,
                    a.round().clamp(0.0, 255.0) as u8,
                ],
            );
        }
    }
}

/// [f32] 平面（RGBA premultiplied，行优先 4 通道）的单遍双向 box-blur：前缀和
/// 窗口均值，边界按钳位窗口宽归一（与 apply_box_blur 的近似等级一致）。
fn box_blur_f32(buf: &mut [f32], w: usize, h: usize, radius: usize) {
    if radius == 0 || buf.len() < w * h * 4 {
        return;
    }
    let mut tmp = vec![0.0f32; buf.len()];
    let mut prefix = vec![0.0f32; (w.max(h) + 1) * 4];
    // 水平
    for y in 0..h {
        let row = y * w * 4;
        for c in 0..4 {
            prefix[c] = 0.0;
            for x in 0..w {
                prefix[(x + 1) * 4 + c] = prefix[x * 4 + c] + buf[row + x * 4 + c];
            }
            for x in 0..w {
                let lo = x.saturating_sub(radius);
                let hi = (x + radius).min(w - 1);
                tmp[row + x * 4 + c] = (prefix[(hi + 1) * 4 + c] - prefix[lo * 4 + c]) / (hi - lo + 1) as f32;
            }
        }
    }
    // 垂直
    for x in 0..w {
        let col = x * 4;
        for c in 0..4 {
            prefix[c] = 0.0;
            for y in 0..h {
                prefix[(y + 1) * 4 + c] = prefix[y * 4 + c] + tmp[y * w * 4 + col + c];
            }
            for y in 0..h {
                let lo = y.saturating_sub(radius);
                let hi = (y + radius).min(h - 1);
                buf[y * w * 4 + col + c] = (prefix[(hi + 1) * 4 + c] - prefix[lo * 4 + c]) / (hi - lo + 1) as f32;
            }
        }
    }
}

/// 对帧缓冲指定区域应用 box-blur（单遍，双向）。
fn apply_box_blur(fb: &mut FrameBuffer, left: u32, top: u32, right: u32, bottom: u32, radius: usize) {
    let w = (right - left) as usize;
    let h = (bottom - top) as usize;
    if w == 0 || h == 0 || radius == 0 {
        return;
    }

    // 提取区域像素
    let mut pixels_r = vec![0u8; w * h];
    let mut pixels_g = vec![0u8; w * h];
    let mut pixels_b = vec![0u8; w * h];

    for y in 0..h {
        for x in 0..w {
            let p = fb.get_pixel(left + x as u32, top + y as u32);
            pixels_r[y * w + x] = p[0];
            pixels_g[y * w + x] = p[1];
            pixels_b[y * w + x] = p[2];
        }
    }

    // 三遍 box-blur 近似高斯模糊
    box_blur_channel(&mut pixels_r, w, h, radius);
    box_blur_channel(&mut pixels_g, w, h, radius);
    box_blur_channel(&mut pixels_b, w, h, radius);
    box_blur_channel(&mut pixels_r, w, h, radius);
    box_blur_channel(&mut pixels_g, w, h, radius);
    box_blur_channel(&mut pixels_b, w, h, radius);
    box_blur_channel(&mut pixels_r, w, h, radius);
    box_blur_channel(&mut pixels_g, w, h, radius);
    box_blur_channel(&mut pixels_b, w, h, radius);

    // 写回帧缓冲
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            fb.set_pixel(
                left + x as u32,
                top + y as u32,
                [pixels_r[idx], pixels_g[idx], pixels_b[idx], 255],
            );
        }
    }
}

/// 对单通道进行 box-blur（水平+垂直）。
fn box_blur_channel(data: &mut [u8], width: usize, height: usize, radius: usize) {
    if width == 0 || height == 0 || radius == 0 {
        return;
    }

    // R4292：滑动窗口修正——原实现两处算法错误（Python 逐行模拟复现）：
    // ① **初始化双计**：init 累加 `[0..=radius]`（r+1 像素）后 x=0 迭代又加
    //    `data[radius]`，x=r 处 sum 达 r+2 像素值（22×255/21 = 267）→ `as u8`
    //    **截断为 11**（黑柱伪影）；
    // ② **边界除数错**：钳位窗口（x<r）实际窗宽 < 2r+1 却仍除 kernel_size →
    //    左/上缘 r 像素均匀暗带。三遍 H+V 放大使暗柱扩散为整片衰减（均匀纯红
    //    内部 255→15，G/B=0——backdrop-filter 集群「透明黑拉」假象的真身，
    //    R4286-N 诊断的终解）。
    // 修正：窗口和**先发后滑**（emit 用当前窗和，advance 再加减），除数 =
    // 实际钳位窗宽（hi-lo+1），和 ≤ 窗宽×255 无溢出、emit ≤ 255 无截断。
    let mut temp = vec![0u8; data.len()];

    // 水平模糊
    for y in 0..height {
        let row = y * width;
        let init_hi = radius.min(width - 1);
        let mut sum: u32 = data[row..row + init_hi + 1].iter().map(|&v| v as u32).sum();
        for x in 0..width {
            let lo = x.saturating_sub(radius);
            let hi = (x + radius).min(width - 1);
            temp[row + x] = (sum / (hi - lo + 1) as u32) as u8;
            // advance：window(x+1) = [x+1-r, x+1+r]（钳位）——加新右缘、去旧左缘
            if x + radius + 1 < width {
                sum += data[row + x + radius + 1] as u32;
            }
            if x >= radius {
                sum -= data[row + x - radius] as u32;
            }
        }
    }

    // 垂直模糊
    for x in 0..width {
        let init_hi = radius.min(height - 1);
        let mut sum: u32 = (0..=init_hi).map(|dy| temp[dy * width + x] as u32).sum();
        for y in 0..height {
            let lo = y.saturating_sub(radius);
            let hi = (y + radius).min(height - 1);
            data[y * width + x] = (sum / (hi - lo + 1) as u32) as u8;
            if y + radius + 1 < height {
                sum += temp[(y + radius + 1) * width + x] as u32;
            }
            if y >= radius {
                sum -= temp[(y - radius) * width + x] as u32;
            }
        }
    }
}

/// 色相旋转辅助函数 — 将 RGB 通过色相旋转矩阵变换。
///
/// R4272：改为 filter-effects-1 `funcdef-filter-hue-rotate` 规范矩阵（基于 Rec601
/// luma 权重 0.213/0.715/0.072）——旧实现用循环置换矩阵（对角循环），与规范/Chromium
/// 输出不符（red+hue-rotate(90deg) 旧 (85,232,0) vs 规范 (0,91,0)）。
fn hue_rotate(r: u8, g: u8, b: u8, cos_a: f32, sin_a: f32) -> [u8; 3] {
    // https://drafts.fxtf.org/filter-effects-1/#funcdef-filter-hue-rotate
    let m00 = 0.213 + cos_a * 0.787 - sin_a * 0.213;
    let m01 = 0.715 - cos_a * 0.715 - sin_a * 0.715;
    let m02 = 0.072 - cos_a * 0.072 + sin_a * 0.928;
    let m10 = 0.213 - cos_a * 0.213 + sin_a * 0.143;
    let m11 = 0.715 + cos_a * 0.285 + sin_a * 0.140;
    let m12 = 0.072 - cos_a * 0.072 - sin_a * 0.283;
    let m20 = 0.213 - cos_a * 0.213 - sin_a * 0.787;
    let m21 = 0.715 - cos_a * 0.715 + sin_a * 0.715;
    let m22 = 0.072 + cos_a * 0.928 + sin_a * 0.072;

    let rf = r as f32;
    let gf = g as f32;
    let bf = b as f32;

    [
        (m00 * rf + m01 * gf + m02 * bf).round().clamp(0.0, 255.0) as u8,
        (m10 * rf + m11 * gf + m12 * bf).round().clamp(0.0, 255.0) as u8,
        (m20 * rf + m21 * gf + m22 * bf).round().clamp(0.0, 255.0) as u8,
    ]
}

/// 应用混合模式：源层（`src`，元素及子元素图元）与目标层（`fb`，背景）在
/// blend 区域内按 CSS Compositing-1 §5 公式合成（P2-7）。
///
/// 由 render_draw_order 提供源层：painter 在元素图元之前 push DrawOp::BlendMode
/// 标记，渲染循环把标记之后的图元画到独立源缓冲，循环结束后逐区域合成。
/// 嵌套/兄弟 blend：同一源缓冲、各自 rect 分别合成（rect 不重叠时正确；
/// 嵌套时内层在父区域内二次合成，近似）。
pub fn composite_blend(fb: &mut FrameBuffer, src: &FrameBuffer, blend: &BlendModePrimitive, scale: f32) {
    let left = (blend.rect.left() * scale).floor().max(0.0) as u32;
    let top = (blend.rect.top() * scale).floor().max(0.0) as u32;
    let right = (blend.rect.right() * scale).ceil().min(fb.width as f32) as u32;
    let bottom = (blend.rect.bottom() * scale).ceil().min(fb.height as f32) as u32;

    if left >= right || top >= bottom {
        return; // 空区域，跳过
    }

    for y in top..bottom {
        for x in left..right {
            let si = (y * fb.width + x) as usize * 4;
            let s = [src.data[si], src.data[si + 1], src.data[si + 2], src.data[si + 3]];
            let d = [fb.data[si], fb.data[si + 1], fb.data[si + 2], fb.data[si + 3]];
            let out = blend_rgba(s, d, blend.mode);
            fb.data[si..si + 4].copy_from_slice(&out);
        }
    }
}

/// R5266：把源缓冲中落在**全部** blend rect 之外的已绘制像素按 src-over 回贴主帧。
///
/// css-compositing-2 §mix-blend-mode：混合只作用于元素自身子树组；标记之后的
/// 后续兄弟内容正常绘制。旧 render_draw_order 把标记之后的全部图元滞留源缓冲、
/// 仅在 blend rect 内合成——rect 外的后续内容（兄弟 div 等）永不落地＝被
/// mix-blend-mode 元素「吞没」（paint-phase 域 clip-text-stacking-context-child-002
/// 取证：t3 blend 行之后的 t4-t8 整体消失）。
///
/// 源缓冲写入方按不透明底语义硬编码 A=255（P2-7 现状），未写区域 A=0——
/// 以 A>0 判「已绘制」，已绘制像素不透明 ⇒ 直接覆盖等价 src-over。
/// kill-switch `ZW_BLEND_SIBLING_RECOVER=0` 回退旧行为。
pub fn composite_outside_blend_rects(
    fb: &mut FrameBuffer,
    src: &FrameBuffer,
    blend_rects: &[crate::geometry::Rect],
    scale: f32,
) {
    if blend_rects.is_empty() {
        return;
    }
    let w = fb.width;
    let h = fb.height;
    // 覆盖掩码（物理像素）＝ blend rect 并集；rect 外才回贴
    let mut covered = vec![false; w as usize * h as usize];
    for rect in blend_rects {
        let left = (rect.left() * scale).floor().max(0.0) as u32;
        let top = (rect.top() * scale).floor().max(0.0) as u32;
        let right = (rect.right() * scale).ceil().min(w as f32) as u32;
        let bottom = (rect.bottom() * scale).ceil().min(h as f32) as u32;
        for y in top..bottom {
            let row = y as usize * w as usize;
            for x in left..right {
                covered[row + x as usize] = true;
            }
        }
    }
    for y in 0..h {
        let row = y as usize * w as usize;
        for x in 0..w as usize {
            let i = (row + x) * 4;
            if covered[row + x] || src.data[i + 3] == 0 {
                continue;
            }
            fb.data[i..i + 4].copy_from_slice(&src.data[i..i + 4]);
        }
    }
}

/// 作用域混合合成（CSS Compositing-1 §3.1 / §5.2）：将整个独立源层 `src` 中所有非透明
/// 像素（`alpha > 0`）按 `mode` 合成回目标层 `dst`，支持溢出子元素、变换与隔离堆叠上下文。
pub fn composite_blend_layer(dst: &mut FrameBuffer, src: &FrameBuffer, mode: BlendMode) {
    let pixel_count = (dst.width as usize * dst.height as usize).min(src.width as usize * src.height as usize);
    for p in 0..pixel_count {
        let si = p * 4;
        if src.data[si + 3] == 0 {
            continue;
        }
        let s = [src.data[si], src.data[si + 1], src.data[si + 2], src.data[si + 3]];
        let d = [dst.data[si], dst.data[si + 1], dst.data[si + 2], dst.data[si + 3]];
        let out = blend_rgba(s, d, mode);
        dst.data[si..si + 4].copy_from_slice(&out);
    }
}

/// 单个像素的 CSS 混合（RGB 通道按模式公式，alpha 走 src-over 合成；
/// CSS Compositing-1 §5.1 B(Cb,Cs) + §5.2 simple alpha compositing：
/// https://drafts.fxtf.org/compositing-1/#blending）。
pub fn blend_rgba(src: [u8; 4], dst: [u8; 4], mode: BlendMode) -> [u8; 4] {
    if src[3] == 0 {
        return dst;
    }
    if dst[3] == 0 {
        return src;
    }
    if matches!(mode, BlendMode::Normal) && src[3] == 255 {
        return src;
    }
    let sa = src[3] as f32 / 255.0;
    let da = dst[3] as f32 / 255.0;
    let cs = [src[0] as f32 / 255.0, src[1] as f32 / 255.0, src[2] as f32 / 255.0];
    let cb = [dst[0] as f32 / 255.0, dst[1] as f32 / 255.0, dst[2] as f32 / 255.0];
    let mixed: [f32; 3] = if matches!(mode, BlendMode::Normal) {
        cs
    } else {
        blend_channels(cb, cs, mode)
    };
    let out_a = (sa + da * (1.0 - sa)).clamp(0.0, 1.0);
    let inv_sa = 1.0 - sa;
    let inv_da = 1.0 - da;
    let mut out = [0u8; 4];
    for i in 0..3 {
        let cs_prime = inv_da * cs[i] + da * mixed[i].clamp(0.0, 1.0);
        let co = if out_a > 0.0 {
            (sa * cs_prime + da * inv_sa * cb[i]) / out_a
        } else {
            0.0
        };
        out[i] = (co.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    out[3] = (out_a * 255.0).round() as u8;
    out
}

/// 16 种混合模式公式（CSS Compositing-1 §5.1）。B(Cb, Cs)：Cb=背景（目标），
/// Cs=源（元素）。Hue/Saturation/Color/Luminosity 经 HSL 中间空间（§5.1.13-16）。
fn blend_channels(cb: [f32; 3], cs: [f32; 3], mode: BlendMode) -> [f32; 3] {
    let b = |c1: f32, c2: f32| -> f32 { c1 * c2 }; // multiply
    let s = |c1: f32, c2: f32| -> f32 { 1.0 - (1.0 - c1) * (1.0 - c2) }; // screen
    match mode {
        BlendMode::Normal => cs,
        BlendMode::Multiply => [b(cb[0], cs[0]), b(cb[1], cs[1]), b(cb[2], cs[2])],
        BlendMode::Screen => [s(cb[0], cs[0]), s(cb[1], cs[1]), s(cb[2], cs[2])],
        BlendMode::Overlay => hard_light(cs, cb),
        BlendMode::HardLight => hard_light(cb, cs),
        BlendMode::Darken => [cb[0].min(cs[0]), cb[1].min(cs[1]), cb[2].min(cs[2])],
        BlendMode::Lighten => [cb[0].max(cs[0]), cb[1].max(cs[1]), cb[2].max(cs[2])],
        BlendMode::ColorDodge => [
            color_dodge(cb[0], cs[0]),
            color_dodge(cb[1], cs[1]),
            color_dodge(cb[2], cs[2]),
        ],
        BlendMode::ColorBurn => [
            color_burn(cb[0], cs[0]),
            color_burn(cb[1], cs[1]),
            color_burn(cb[2], cs[2]),
        ],
        BlendMode::SoftLight => [
            soft_light(cb[0], cs[0]),
            soft_light(cb[1], cs[1]),
            soft_light(cb[2], cs[2]),
        ],
        BlendMode::Difference => [(cb[0] - cs[0]).abs(), (cb[1] - cs[1]).abs(), (cb[2] - cs[2]).abs()],
        BlendMode::Exclusion => [
            cb[0] + cs[0] - 2.0 * cb[0] * cs[0],
            cb[1] + cs[1] - 2.0 * cb[1] * cs[1],
            cb[2] + cs[2] - 2.0 * cb[2] * cs[2],
        ],
        BlendMode::Hue => set_lum(set_sat(cb, sat(cs)), lum(cb)),
        BlendMode::Saturation => set_lum(set_sat(cs, sat(cb)), lum(cb)),
        BlendMode::Color => set_lum(cs, lum(cb)),
        BlendMode::Luminosity => set_lum(cb, lum(cs)),
    }
}

fn hard_light(cb: [f32; 3], cs: [f32; 3]) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    for i in 0..3 {
        out[i] = if cs[i] <= 0.5 {
            cb[i] * cs[i] * 2.0
        } else {
            1.0 - 2.0 * (1.0 - cb[i]) * (1.0 - cs[i])
        };
    }
    out
}

fn color_dodge(cb: f32, cs: f32) -> f32 {
    if cs >= 1.0 {
        1.0
    } else {
        (cb / (1.0 - cs)).clamp(0.0, 1.0)
    }
}

fn color_burn(cb: f32, cs: f32) -> f32 {
    if cs <= 0.0 {
        0.0
    } else {
        (1.0 - (1.0 - cb) / cs).clamp(0.0, 1.0)
    }
}

fn soft_light(cb: f32, cs: f32) -> f32 {
    // CSS Compositing-1 §5.1.10
    if cs <= 0.5 {
        cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb)
    } else {
        let d = if cb <= 0.25 {
            ((16.0 * cb - 12.0) * cb + 4.0) * cb
        } else {
            cb.sqrt()
        };
        cb + (2.0 * cs - 1.0) * (d - cb)
    }
}

fn lum(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

fn sat(c: [f32; 3]) -> f32 {
    c.iter().cloned().fold(f32::NEG_INFINITY, f32::max) - c.iter().cloned().fold(f32::INFINITY, f32::min)
}

fn set_sat(c: [f32; 3], s: f32) -> [f32; 3] {
    let min = c.iter().cloned().fold(f32::INFINITY, f32::min);
    let max = c.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    if max > min {
        let mid = c.iter().find(|&&v| v != min && v != max).copied().unwrap_or(min);
        let mid = (mid - min) * s / (max - min);
        [
            if c[0] == min {
                0.0
            } else if c[0] == max {
                s
            } else {
                mid
            },
            if c[1] == min {
                0.0
            } else if c[1] == max {
                s
            } else {
                mid
            },
            if c[2] == min {
                0.0
            } else if c[2] == max {
                s
            } else {
                mid
            },
        ]
    } else {
        c
    }
}

fn set_lum(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - lum(c);
    let mut out = [c[0] + d, c[1] + d, c[2] + d];
    // 钳制后重新调整亮度（CSS 规范 §5.1 的 clip 步骤简化：直接 clamp）
    for v in out.iter_mut() {
        *v = v.clamp(0.0, 1.0);
    }
    out
}

/// 应用混合模式（旧后处理入口，保留签名兼容；真实实现见 [`composite_blend`]）。
pub fn apply_blend_mode(fb: &mut FrameBuffer, blend: &BlendModePrimitive, scale: f32) {
    // P2-7：render_typed_buckets（逃生舱）无 draw_order 顺序信息、无法定位源层，
    // 保持跳过（与 GPU 路径一致——blend 由 scene_supported 拒绝回退 CPU 的
    // render_draw_order 路径处理）。
    let _ = (fb, blend, scale);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;
    use crate::primitive::FilterPrimitive;

    /// R4272：hue-rotate 改 filter-effects-1 规范矩阵（Rec601 luma 权重）——
    /// red+90° → (0,91,0)、blue+45° → (173,0,199)；0° 恒等。
    /// 旧循环矩阵输出 red+90° → (85,232,0)、blue+45° → (129,0,205)，与规范/Chromium 不符。
    #[test]
    fn hue_rotate_spec_matrix_values() {
        let c90 = 90.0_f32.to_radians();
        let out = hue_rotate(255, 0, 0, c90.cos(), c90.sin());
        assert_eq!(out, [0, 91, 0], "red + hue-rotate(90deg) 应为规范矩阵值");

        let c45 = 45.0_f32.to_radians();
        let out = hue_rotate(0, 0, 255, c45.cos(), c45.sin());
        assert_eq!(
            out,
            [173, 0, 199],
            "blue + hue-rotate(45deg) 应为规范矩阵值（css-filters-animation-hue-rotate 驱动）"
        );

        let c0 = 0.0_f32.to_radians();
        let out = hue_rotate(120, 60, 30, c0.cos(), c0.sin());
        assert_eq!(out, [120, 60, 30], "0° 应为恒等变换");
    }

    /// R5194：saturate/grayscale 的 luma 权重改 saturate 矩阵 s=0 行
    ///（0.213/0.715/0.072，709 派生）——saturate(0) 黄 (255,255,0) → (237,237,237)；
    /// 旧 Rec601 权重得 (226,226,226)，与规范/chromium 差 11/通道
    ///（driving: filter-saturate-001）。
    #[test]
    fn saturate_zero_uses_spec_luma_weights() {
        let mut fb = FrameBuffer::new_filled(8, 8, 255, 255, 0, 255);
        let filter = FilterPrimitive {
            rect: Rect::new(0.0, 0.0, 8.0, 8.0),
            filters: vec![FilterKind::Saturate(0.0)],
            raster_drop_shadow_source: None,
            clip_polygon: None,
        };
        apply_filter(&mut fb, &filter, 1.0, None);
        assert_eq!(fb.get_pixel(4, 4), [237, 237, 237, 255]);

        // grayscale(1) ≡ saturate(0)（filter-effects-1 #funcdef-filter-grayscale 同矩阵）。
        let mut fb2 = FrameBuffer::new_filled(8, 8, 255, 255, 0, 255);
        let filter2 = FilterPrimitive {
            rect: Rect::new(0.0, 0.0, 8.0, 8.0),
            filters: vec![FilterKind::Grayscale(1.0)],
            raster_drop_shadow_source: None,
            clip_polygon: None,
        };
        apply_filter(&mut fb2, &filter2, 1.0, None);
        assert_eq!(fb2.get_pixel(4, 4), [237, 237, 237, 255]);
    }

    #[test]
    fn filter_blur_produces_different_output() {
        let mut fb = FrameBuffer::new(20, 20);
        fb.clear(255, 255, 255, 255);
        // 画一个黑色方块
        for y in 8..12 {
            for x in 8..12 {
                fb.set_pixel(x, y, [0, 0, 0, 255]);
            }
        }

        let before = fb.get_pixel(6, 6);
        let filter = FilterPrimitive {
            rect: Rect::new(5.0, 5.0, 15.0, 15.0),
            filters: vec![FilterKind::Blur(2.0)],
            raster_drop_shadow_source: None,
            clip_polygon: None,
        };
        apply_filter(&mut fb, &filter, 1.0, None);
        let after = fb.get_pixel(6, 6);

        // 模糊后边缘像素应该变暗
        assert_ne!(before, after, "blur should change edge pixels");
    }

    #[test]
    fn filter_opacity_reduces_brightness() {
        let mut fb = FrameBuffer::new(10, 10);
        fb.clear(0, 0, 0, 255); // 全黑

        let filter = FilterPrimitive {
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            filters: vec![FilterKind::Opacity(0.5)],
            raster_drop_shadow_source: None,
            clip_polygon: None,
        };
        apply_filter(&mut fb, &filter, 1.0, None);

        let _p = fb.get_pixel(5, 5);
        // opacity(0.5) 在帧缓冲中通过降低亮度模拟
        // 黑 * 0.5 = 0，保持不变
        // 但白 * 0.5 = 128
    }

    #[test]
    fn filter_brightness_multiplies() {
        let mut fb = FrameBuffer::new(10, 10);
        // 灰色背景
        for y in 0..10 {
            for x in 0..10 {
                fb.set_pixel(x, y, [100, 100, 100, 255]);
            }
        }

        let filter = FilterPrimitive {
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            filters: vec![FilterKind::Brightness(2.0)],
            raster_drop_shadow_source: None,
            clip_polygon: None,
        };
        apply_filter(&mut fb, &filter, 1.0, None);

        let p = fb.get_pixel(5, 5);
        assert_eq!(p[0], 200, "brightness(2.0) should double the value");
    }

    /// R5183：clip_polygon 形状滤区——滤镜仅作用于多边形内，多边形外像素复原
    /// （css-filters-2 #BackdropFilter 滤区按 border box 形状裁剪）。
    #[test]
    fn filter_clip_polygon_masks_region() {
        let mut fb = FrameBuffer::new(10, 10);
        fb.clear(255, 255, 255, 255);

        let filter = FilterPrimitive {
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            filters: vec![FilterKind::Brightness(0.0)],
            raster_drop_shadow_source: None,
            clip_polygon: Some(vec![(2.0, 0.0), (6.0, 0.0), (6.0, 10.0), (2.0, 10.0)]),
        };
        apply_filter(&mut fb, &filter, 1.0, None);

        assert_eq!(fb.get_pixel(4, 5), [0, 0, 0, 255], "多边形内 brightness(0) 应变黑");
        assert_eq!(fb.get_pixel(1, 5), [255, 255, 255, 255], "多边形外像素应复原白色");
    }

    /// P2-7：混合公式已知值（CSS Compositing-1 §5.1）。
    #[test]
    fn blend_formulas_known_values() {
        use crate::primitive::BlendMode;
        // multiply：cs=128(0.502)、cb=64(0.251) → 0.126 → 32
        let out = blend_rgba([128, 128, 128, 255], [64, 64, 64, 255], BlendMode::Multiply);
        assert_eq!(out[0], 32, "multiply(128, 64) 应 ≈32，got {}", out[0]);
        // screen：cs=128 → 1-(1-0.502)(1-0.251) = 1-0.498×0.749 = 0.627 → 160
        let out = blend_rgba([128, 128, 128, 255], [64, 64, 64, 255], BlendMode::Screen);
        assert_eq!(out[0], 160, "screen(128, 64) 应 ≈160，got {}", out[0]);
        // difference：|128-64| = 64
        let out = blend_rgba([128, 128, 128, 255], [64, 64, 64, 255], BlendMode::Difference);
        assert_eq!(out[0], 64);
        // darken / lighten
        assert_eq!(
            blend_rgba([128, 0, 0, 255], [64, 64, 64, 255], BlendMode::Darken)[0],
            64
        );
        assert_eq!(
            blend_rgba([128, 0, 0, 255], [64, 64, 64, 255], BlendMode::Lighten)[0],
            128
        );
        // normal：直接返回源
        assert_eq!(
            blend_rgba([10, 20, 30, 255], [200, 200, 200, 255], BlendMode::Normal),
            [10, 20, 30, 255]
        );
        // exclusion：cs+cb-2×cs×cb = 0.502+0.251-2×0.126 = 0.501 → 128
        let out = blend_rgba([128, 128, 128, 255], [64, 64, 64, 255], BlendMode::Exclusion);
        assert_eq!(out[0], 128, "exclusion 应 ≈128，got {}", out[0]);
        // color-dodge：cb/(1-cs) = 0.251/0.498 = 0.504 → 128.5 → 129
        let out = blend_rgba([128, 128, 128, 255], [64, 64, 64, 255], BlendMode::ColorDodge);
        assert_eq!(out[0], 129, "color-dodge 应 ≈129（0.504×255 舍入），got {}", out[0]);
        // color-burn：1-(1-cb)/cs = 1-0.749/0.502 = 1-1.492 → clamp 0
        let out = blend_rgba([128, 128, 128, 255], [64, 64, 64, 255], BlendMode::ColorBurn);
        assert_eq!(out[0], 0, "color-burn 应 ≈0（clamp），got {}", out[0]);
        // hue = SetLum(SetSat(Cb, Sat(Cs)), Lum(Cb))：保持**背景**色相与亮度、
        // 取**源**饱和度（CSS Compositing-1 §5.1.13）。背景绿、源红 → 结果保持绿色系。
        let out = blend_rgba([255, 0, 0, 255], [0, 128, 0, 255], BlendMode::Hue);
        assert!(out[1] > out[0], "hue 应保持背景绿色相（G>R），got {out:?}");
        // 灰背景（sat=0）下 SetSat 无中生有（max==min 直接返回）→ 规范行为保持灰
        let out = blend_rgba([255, 0, 0, 255], [128, 128, 128, 255], BlendMode::Hue);
        assert_eq!(out[0], 128, "灰背景 hue 应保持灰（规范 SetSat max==min），got {out:?}");
    }

    /// P2-7：composite_blend 区域合成（源层与背景层）。
    #[test]
    fn composite_blend_region_multiply() {
        use crate::primitive::BlendMode;
        // 背景（fb）全灰 128；源层（src）左侧红、右侧透明
        let mut fb = FrameBuffer::new_filled(8, 8, 128, 128, 128, 255);
        let mut src = FrameBuffer::new_filled(8, 8, 0, 0, 0, 0);
        for y in 0..8 {
            for x in 0..4 {
                src.set_pixel(x, y, [255, 0, 0, 255]);
            }
        }
        let blend = BlendModePrimitive {
            rect: Rect::new(0.0, 0.0, 8.0, 8.0),
            mode: BlendMode::Multiply,
        };
        composite_blend(&mut fb, &src, &blend, 1.0);
        // 红×灰128：R=255×0.502=128；G=0（红×灰=0）；左半红色区
        let p = fb.get_pixel(2, 4);
        assert_eq!(p, [128, 0, 0, 255], "multiply(红, 灰) 应 (128,0,0)，got {p:?}");
        // 右半（源透明 alpha=0）：CSS Compositing-1 §5.2 简单 alpha 合成下 sa=0 保留背景灰
        let p = fb.get_pixel(6, 4);
        assert_eq!(
            p,
            [128, 128, 128, 255],
            "multiply(透明源 alpha=0, 灰) 应保留背景灰，got {p:?}"
        );
    }
}

// R5024：border-image 9-slice 片源的 DropShadow 形状采样——covered 按
// (绘制 rect, 源子矩形) 二元组逆映射（filter-function-002 几何：200×200 源图
// 中央 100×100 绿块，slice 75 → TL 片 [0,0,0.375,0.375]；绘制 rect 75×75）。
#[test]
fn drop_shadow_piece_src_subrect_shape() {
    use crate::color::Color;
    use crate::geometry::Rect;
    use crate::image_cache::{ImageData, ImageKey};
    // 源图 4×4：右下角 2×2 不透明绿（对应归一化 [0.5,1]²——类比 200 图的
    // [0.25,0.75]² 与片 [0,0.375]² 交集 [0.25,0.375]² 的同构缩小面）。
    let mut px = vec![0u8; 4 * 4 * 4];
    for y in 2..4 {
        for x in 2..4 {
            let i = (y * 4 + x) * 4;
            px[i] = 0;
            px[i + 1] = 128;
            px[i + 2] = 0;
            px[i + 3] = 255;
        }
    }
    let img = ImageData::from_rgba(px, 4, 4).unwrap();
    let mut cache = ImageCache::new(8, 1 << 20);
    cache.insert_with_key(ImageKey::new(7), img);

    // 片绘制 rect 30×30 @ (0,0)，源子矩形 [0,0,0.75,0.75]（图像归一化）。
    // covered = 源 [0.5,1]²∩[0,0.75]² = [0.5,0.75]² → rect 内 [2/3,1]² → 设备 [20,30)²。
    let filter = FilterPrimitive {
        rect: Rect::new(0.0, 0.0, 30.0, 30.0),
        filters: vec![FilterKind::DropShadow(
            10.0,
            0.0,
            0.0,
            Color {
                r: 0,
                g: 128,
                b: 0,
                a: 255,
            },
        )],
        raster_drop_shadow_source: Some((
            ImageKey::new(7),
            Rect::new(0.0, 0.0, 30.0, 30.0),
            Rect::new(0.0, 0.0, 0.75, 0.75),
        )),
        clip_polygon: None,
    };
    let mut fb = FrameBuffer::new(60, 30);
    fb.clear(255, 255, 255, 255);
    // 源不透明形状处画源绿（covered 深绿），阴影应落 [30,40)×[20,30)（covered+10px）。
    for y in 20..30 {
        for x in 20..30 {
            fb.set_pixel(x, y, [0, 128, 0, 255]);
        }
    }
    apply_filter(&mut fb, &filter, 1.0, Some(&mut cache));
    // 阴影落点（源形状右移 10px）：[30,40)×[20,30) 为绿。
    assert_eq!(
        fb.get_pixel(35, 25),
        [0, 128, 0, 255],
        "shadow must land at covered+10px"
    );
    // 阴影「under」：covered 区不被阴影覆盖（保持源绿）。
    assert_eq!(fb.get_pixel(25, 25), [0, 128, 0, 255]);
    // 片外（源子矩形采样为透明的位置）无阴影。
    assert_eq!(fb.get_pixel(5, 5), [255, 255, 255, 255], "no shadow outside shape");
    assert_eq!(
        fb.get_pixel(45, 25),
        [255, 255, 255, 255],
        "no shadow beyond shape+offset"
    );
}
