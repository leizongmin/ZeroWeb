//! 效果绘制 — box-shadow、背景图片、CSS filter、mix-blend-mode、resize 手柄。
//!
//! 包含 paint_box_shadow、paint_background_image、apply_filter、apply_blend_mode、
//! paint_resize_handle、paint_text_decoration，
//! 以及 background-position/size 辅助函数。
//! 还包含 CSS 交互/提示属性指示器：cursor、image-rendering、isolation、
//! will-change、pointer-events、user-select、overscroll-behavior、touch-action。

use std::collections::HashMap;
use zero_css_parser::values::{ColorValue, LengthValue};
use zero_dom::{Document, NodeKind};
use zero_layout_engine::LayoutBox;
use zero_render_foundation::color::Color;
use zero_render_foundation::geometry::Rect;
use zero_render_foundation::primitive::{
    BlendMode, BlendModePrimitive, FilterKind, FilterPrimitive, GradientPrimitive, LineCap, LineStyle, ShadowPrimitive,
    StrokePrimitive,
};
use zero_style_system::{
    AccentColorComputedValue, AppearanceComputedValue, BackgroundAttachmentComputedValue, BackgroundClipComputedValue,
    BackgroundImageComputedValue, BackgroundOriginComputedValue, BackgroundPositionComputedValue,
    BackgroundRepeatComputedValue, BackgroundSizeComputedValue, BgSizeComponentComputed, BorderStyleValue,
    CaretColorComputedValue, ComputedStyle, FilterComputedValue, HyphensComputedValue, LineClampComputedValue,
    MixBlendModeComputedValue, ResizeValue, ScrollbarGutterComputedValue, ScrollbarWidthComputedValue,
    TextDecorationStyleValue, TextWrapComputedValue,
};

use super::super::color::color_value_to_render;
use super::super::helpers::{PrimitiveCounts, gradient_to_primitive_with_font_size, image_resource_key};
use super::effects_indicators::clip_tile_to_origin;

/// box-shadow 绘制相位（R4137，CSS Backgrounds 附录 E）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ShadowPhase {
    /// outset 阴影：背景之下（原有位置）。
    BeforeBackground,
    /// inset 阴影：背景之上、内容之下。
    AfterBackground,
}

/// R4529（slice-2，css-backgrounds-3 §3.7）：逐层 painting area + border-area 环带——
/// caller（paint_background_image，持元素盒几何）按图层预计算后传入
/// paint_bg_image_in_origin（该函数签名无元素盒几何，无法自算 padding/content 盒）。
/// 单值 clip 页：clips[i] 全同 + rings 全 None = 旧行为。
pub(crate) struct LayerPaintAreas {
    /// 第 i 层 painting area（background-clip 盒绝对坐标）。
    pub clips: Vec<(f32, f32, f32, f32)>,
    /// 第 i 层 border-area 环带条带（非 border-area 层 = None；border-area 无边框 = Some(空)）。
    pub rings: Vec<Option<Vec<Rect>>>,
}

/// R4529：第 `layer` 层的 painting area（background-clip 盒，css-backgrounds-3 §3.7；
/// R2312/R3908 单层语义的逐层化——text 变体按既有简化当 content-box）。
pub(crate) fn clip_rect_for_layer(
    style: &ComputedStyle,
    box_node: &LayoutBox,
    abs_x: f32,
    abs_y: f32,
    layer: usize,
) -> (f32, f32, f32, f32) {
    match style.background_clip_for_layer(layer) {
        BackgroundClipComputedValue::BorderBox | BackgroundClipComputedValue::BorderArea => {
            (abs_x, abs_y, box_node.width, box_node.height)
        }
        BackgroundClipComputedValue::PaddingBox => (
            abs_x + box_node.border_left,
            abs_y + box_node.border_top,
            box_node.width - box_node.border_left - box_node.border_right,
            box_node.height - box_node.border_top - box_node.border_bottom,
        ),
        BackgroundClipComputedValue::ContentBox | BackgroundClipComputedValue::Text => (
            abs_x + box_node.border_left + box_node.padding_left,
            abs_y + box_node.border_top + box_node.padding_top,
            box_node.content_width,
            box_node.content_height,
        ),
    }
}

/// R4529：border-area 环带条带（css-backgrounds-4 §2.1，R3908 4 条带的 border-style
/// 感知化）——环带 = 边框**墨迹**区域：solid/groove/ridge/inset/outset 铺满整带；
/// double 按绘制几何拆双带（外带 + 内带，镜像 paint_border_edge 的 gap/line_w 口径，
/// clip-border-area-double：ref 双带间白隙 = 墨迹外区域，背景图像须同白）；
/// R4530：dotted/dashed 墨迹 pattern 化——逐 dash 沿边区间 / 逐 dot 逐行圆盘弦段
/// （镜像 cpu/stroke.rs 的 dash=2t/gap=t、dot 圆心距 2t、圆盘 r=t/2 像素判定），
/// 背景图像逐像素复制边框墨迹（clip-border-area-multiple-backgrounds / -complex：
/// ref 蓝点阵 = border-area 图像的可见形状）。
/// 条带互不重叠：上下条带走全宽（含角区），左右条带走 padding 盒竖向区间——与
/// paint_borders 的边框绘制几何一致。kill-switch `ZW_BORDER_AREA_INK=0`（回退全带环）。
pub(crate) fn border_area_ring_strips(
    style: &ComputedStyle,
    box_node: &LayoutBox,
    bx: f32,
    by: f32,
    bw: f32,
    bh: f32,
) -> Option<Vec<Rect>> {
    let px = bx + box_node.border_left;
    let py = by + box_node.border_top;
    let pw = bw - box_node.border_left - box_node.border_right;
    let ph = bh - box_node.border_top - box_node.border_bottom;
    if !(pw > 0.0 && ph > 0.0 && (px > bx || py > by)) {
        // 无边框 → 环带为空（空条带集 = 所有 tile 不绘；与 None=非 border-area
        // 正常路径区分）。
        return Some(Vec::new());
    }
    // R5180：uniform round 弧带 → 逐行 sliver 环——与 paint_borders 弧带同顶点、同
    // even-odd 扫描线判定（render_path_fill 语义），bg-clip:border-area 的图像裁剪
    // 与边框环带逐像素同形（square 条带 vs 弧带曾在 corner-shape 套件互斥翻红）。
    if let Some(b) = crate::paint::helpers::round_band_uniform_border(style, box_node) {
        let spec = crate::paint::helpers::BorderRadiusSpec::from_style_with_box(style, bw, bh);
        if !spec.is_zero() && bw - 2.0 * b > 0.0 && bh - 2.0 * b > 0.0 {
            return Some(round_band_row_strips(bx, by, bw, bh, b, spec));
        }
    }
    let ink_aware = std::env::var("ZW_BORDER_AREA_INK").as_deref() != Ok("0");
    let (bt, br_, bb, bl) = (
        box_node.border_top,
        box_node.border_right,
        box_node.border_bottom,
        box_node.border_left,
    );
    let inner_h = bh - bt - bb;
    let mut strips = Vec::new();
    // 沿边起点/长度与 paint_borders 的 BorderEdgeSpec 一致（上下走全宽、左右走 padding
    // 盒竖向区间；pattern 相位锚定线起点 proj=0，与 stroke 图元坐标同源）。
    push_side_ink_strips(
        &mut strips,
        true,
        false,
        by,
        by + bt,
        bx,
        bw,
        bt,
        &style.border_top_style,
        ink_aware,
    );
    push_side_ink_strips(
        &mut strips,
        true,
        true,
        by + bh - bb,
        by + bh,
        bx,
        bw,
        bb,
        &style.border_bottom_style,
        ink_aware,
    );
    if inner_h > 0.0 {
        let iy = by + bt;
        push_side_ink_strips(
            &mut strips,
            false,
            false,
            bx,
            bx + bl,
            iy,
            inner_h,
            bl,
            &style.border_left_style,
            ink_aware,
        );
        push_side_ink_strips(
            &mut strips,
            false,
            true,
            bx + bw - br_,
            bx + bw,
            iy,
            inner_h,
            br_,
            &style.border_right_style,
            ink_aware,
        );
    }
    Some(strips)
}

/// R5180：弧带逐行 sliver——对弧带环多边形（外圈全半径 + 内圈 r−bw 同心，顶点串联）
/// 做与 cpu/stroke.rs render_path_fill 相同的 even-odd 扫描线展开：fy = y+0.5 半开
/// 交叉（`y0 <= fy && y1 > fy`）、跨度 [floor, ceil)。顶点与判定同源 → 图像裁剪
/// 与 path_fill 边框环带逐像素同形。
fn round_band_row_strips(
    bx: f32,
    by: f32,
    bw: f32,
    bh: f32,
    b: f32,
    spec: crate::paint::helpers::BorderRadiusSpec,
) -> Vec<Rect> {
    let full_r = [spec.top_left, spec.top_right, spec.bottom_right, spec.bottom_left];
    // R5341：内圈垂直半径同式 max(0, ry − b)（等宽弧带，§5.5 内半径式）。
    let inner_r = full_r.map(|r| (r - b).max(0.0));
    let inner_ry = spec.ry.map(|r| (r - b).max(0.0));
    let ring = crate::paint::helpers::concat_ring_vertices(
        crate::paint::helpers::rounded_corner_polygon_in_box(bx, by, bw, bh, full_r, spec.ry),
        crate::paint::helpers::rounded_corner_polygon_in_box(
            bx + b,
            by + b,
            bw - 2.0 * b,
            bh - 2.0 * b,
            inner_r,
            inner_ry,
        ),
    );
    let n = ring.len();
    let (mut min_y, mut max_y) = (f32::MAX, f32::MIN);
    for &(_, y) in &ring {
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let top = min_y.floor().max(0.0) as u32;
    let bottom = max_y.ceil().max(0.0) as u32;
    let mut strips = Vec::new();
    for y in top..bottom {
        let fy = y as f32 + 0.5;
        let mut xs: Vec<f32> = Vec::new();
        for i in 0..n {
            let j = (i + 1) % n;
            let (x0, y0) = ring[i];
            let (x1, y1) = ring[j];
            if (y0 <= fy && y1 > fy) || (y1 <= fy && y0 > fy) {
                let t = (fy - y0) / (y1 - y0);
                xs.push(x0 + t * (x1 - x0));
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mut idx = 0;
        while idx + 1 < xs.len() {
            let left = xs[idx].floor();
            let right = xs[idx + 1].ceil();
            if right > left {
                strips.push(Rect::new(left, y as f32, right - left, 1.0));
            }
            idx += 2;
        }
    }
    strips
}

/// R4530：单侧墨迹条带发射。`horizontal` 侧 band 轴 = y（[band_lo, band_hi] 厚度带）、
/// along 轴 = x（自 edge_start 长 edge_len）；竖直侧互换。`anchor_hi` = 厚度区间自外缘
///（band_hi）起算的侧（bottom/right，side_ink_intervals 口径）。solid 族/double 走厚度
/// 区间（R4529 原几何，byte-identical）；dashed/dotted（ink_aware）走 along 轴 pattern
/// 区间，条带矩形按像素中心闭区间整数化——cpu render_image 的 floor/ceil clip 窗口
/// `[floor(x), ceil(x+w)−1)` 恰好重现 `[ceil(a−0.5), floor(b−0.5)]` 的像素集，
/// 逐像素复制 stroke 墨迹（self-source reftest 同渲染器比对）。
#[allow(clippy::too_many_arguments)]
fn push_side_ink_strips(
    strips: &mut Vec<Rect>,
    horizontal: bool,
    anchor_hi: bool,
    band_lo: f32,
    band_hi: f32,
    edge_start: f32,
    edge_len: f32,
    t: f32,
    border_style: &BorderStyleValue,
    ink_aware: bool,
) {
    let emit = |strips: &mut Vec<Rect>, band: (f32, f32), along: (f32, f32)| {
        let (x, y, w, h) = if horizontal {
            (along.0, band.0, along.1 - along.0, band.1 - band.0)
        } else {
            (band.0, along.0, band.1 - band.0, along.1 - along.0)
        };
        if w > 0.0 && h > 0.0 {
            strips.push(Rect::new(x, y, w, h));
        }
    };
    match border_style {
        BorderStyleValue::Dashed if ink_aware && t > 0.0 && edge_len > 0.0 => {
            // cpu/stroke.rs render_dashed_line：dash=2×t、gap=1×t，proj 自线起点起
            // `pos_in_pattern <= dash_len`；末 dash 截到线长（proj <= total_len）。
            let dash = 2.0 * t;
            let pattern = dash + t;
            let band = snap_px(band_lo, band_hi);
            let mut k = 0.0f32;
            while k * pattern <= edge_len {
                let a = (edge_start + k * pattern).max(edge_start);
                let b = (edge_start + k * pattern + dash).min(edge_start + edge_len);
                emit(strips, band, snap_px(a, b));
                k += 1.0;
            }
        }
        BorderStyleValue::Dotted if ink_aware && t > 0.0 && edge_len > 0.0 => {
            // cpu/stroke.rs render_dotted_line：圆心自线起点每 2×t 一个（d += spacing
            // 同累计口径），半径 t/2 圆盘逐行取弦段（dx²+dy² <= r² 像素中心判定）。
            let spacing = 2.0 * t;
            let r = t / 2.0;
            let center = (band_lo + band_hi) / 2.0;
            let mut d = 0.0f32;
            while d <= edge_len {
                let c = edge_start + d;
                let row_lo = (center - r).floor();
                let row_hi = (center + r).ceil();
                let mut row = row_lo;
                while row <= row_hi {
                    let dy = row + 0.5 - center;
                    let rem = r * r - dy * dy;
                    if rem >= 0.0 {
                        let s = rem.sqrt();
                        emit(strips, (row, row + 1.0), snap_px(c - s, c + s));
                    }
                    row += 1.0;
                }
                d += spacing;
            }
        }
        _ => {
            // 整带/双带（R4529 厚度区间路径——solid 族整带 + double 双带；
            // dotted/dashed 于 kill-switch 关闭时同此整带近似）。
            for (a, b) in side_ink_intervals(t, border_style, ink_aware) {
                let band = if anchor_hi {
                    (band_hi - b, band_hi - a)
                } else {
                    (band_lo + a, band_lo + b)
                };
                emit(strips, band, (edge_start, edge_start + edge_len));
            }
        }
    }
}

/// 像素中心闭区间 [a, b]（fx = x+0.5 ∈ [a,b] ⟺ x ∈ [ceil(a−0.5), floor(b−0.5)]）的
/// 整数化像素矩形 [lo, hi)，供 emit 生成与 cpu clip 窗口逐像素等价的条带。
fn snap_px(a: f32, b: f32) -> (f32, f32) {
    ((a - 0.5).ceil(), (b - 0.5).floor() + 1.0)
}

/// R4529：单侧边框墨迹沿厚度方向的区间集（外缘起算）。
fn side_ink_intervals(t: f32, border_style: &BorderStyleValue, ink_aware: bool) -> Vec<(f32, f32)> {
    if t <= 0.0 {
        return Vec::new();
    }
    match border_style {
        BorderStyleValue::Double if ink_aware => {
            // 镜像 paint_border_edge：gap = max(t/3, 1)、line_w = max((t−gap)/2, 1)，
            // 内带止于厚度内缘（2·line_w + gap = t，t<3 的钳位口径同样闭合）。
            let gap = (t / 3.0).max(1.0);
            let line_w = ((t - gap) / 2.0).max(1.0);
            let mut v = Vec::with_capacity(2);
            if line_w > 0.0 {
                v.push((0.0, line_w.min(t)));
            }
            let inner_start = line_w + gap;
            let inner_end = (inner_start + line_w).min(t);
            if inner_end > inner_start {
                v.push((inner_start, inner_end));
            }
            v
        }
        _ => vec![(0.0, t)],
    }
}

impl super::Painter {
    /// 绘制 box-shadow（盒阴影效果）。
    ///
    /// `phase` 选择阴影相位（R4137，CSS Backgrounds 附录 E 绘制顺序）：
    /// outset 阴影在背景**之下**，inset 阴影在背景**之上**（内容之下）。
    /// 旧实现全部阴影绘于背景前——不透明背景下 inset 阴影被背景覆盖不可见
    ///（box-shadow-invalid-001：green inset 100,100 应满铺绿被红背景盖死）。
    pub(super) fn paint_box_shadow(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
        phase: ShadowPhase,
    ) {
        // CSS Backgrounds §7.2：多阴影按列表顺序绘制（先列先绘=底层）。空 Vec = none。
        for shadow in &style.box_shadow {
            if shadow.offset_x == 0.0
                && shadow.offset_y == 0.0
                && shadow.blur_radius == 0.0
                && shadow.spread_radius == 0.0
            {
                continue;
            }
            // 相位过滤：outset → BeforeBackground；inset → AfterBackground。
            if shadow.inset != (phase == ShadowPhase::AfterBackground) {
                continue;
            }

            // R2476：inset 阴影 perimeter = padding box（border 内），outset = border box。
            //（CSS Backgrounds §7.1：inner shadow casts as if border-box exterior is opaque,
            //  perimeter = padding edge。）box_node.width 为 border-box 宽。
            let rect = if shadow.inset {
                Rect::new(
                    abs_x + box_node.border_left,
                    abs_y + box_node.border_top,
                    (box_node.width - box_node.border_left - box_node.border_right).max(0.0),
                    (box_node.height - box_node.border_top - box_node.border_bottom).max(0.0),
                )
            } else {
                Rect::new(abs_x, abs_y, box_node.width, box_node.height)
            };
            // box-shadow 颜色：`currentColor` 使用元素自身计算 `color`（CSS-Color §resolving）。
            // color_value_to_render 无元素上下文会把 CurrentColor 回落为黑色，致 `color:transparent`
            // 时阴影错误地实心可见。driving: WPT box-shadow-currentcolor（与 text-decoration /
            // border 同族 currentColor 解析）。style.color 自身若仍为 CurrentColor（未解析继承），
            // color_value_to_render 回落黑色 = 既有行为，零回归。
            let color = if matches!(shadow.color, ColorValue::CurrentColor) {
                color_value_to_render(&style.color)
            } else {
                color_value_to_render(&shadow.color)
            };

            // R5188（css-borders-4 §border-shape，判例 two-shapes-shadow）：形状活跃时
            // 零模糊阴影随形状成形——inset 环带随描边带内缘、outset 平移外扩 + punch-out
            // 随边框墨迹外缘（环带不可得：非凸/内缩退化 → 落回下方既有路径）。
            // 先于 R5180 border-radius 环带：形状是显式声明；等价域多边形与圆角栅格
            // 同构（R5184 判例）。
            if shadow.blur_radius == 0.0
                && let Some(ring) = crate::paint::border_shape::border_shape_shadow_ring(
                    style,
                    box_node,
                    abs_x,
                    abs_y,
                    shadow.inset,
                    shadow.offset_x,
                    shadow.offset_y,
                    shadow.spread_radius,
                )
            {
                let flat: Vec<f32> = ring.into_iter().flat_map(|(x, y)| [x, y]).collect();
                self.primitives.add_path_fill(flat, color);
                continue;
            }

            // R5180（css-backgrounds-3 #shadow-shape）：零模糊零偏移的 inset spread 环随
            // border-radius 成形——外圈 = padding box（R2476 perimeter）半径 max(0, r−bw)，
            // 内圈 = 再内缩 spread、半径 max(0, r−bw−spread)，与边框弧带同 keyhole
            // even-odd 串联（逐像素同形；chromium oracle box-shadow-radius-002 判例
            // y=60 外弧 = padding box r−bw）。blur/offset≠0、负 spread、零半径维持
            // ShadowPrimitive 方环（既有行为）。同 ZW_ROUND_BORDER_BAND 开关。
            if shadow.inset
                && shadow.blur_radius == 0.0
                && shadow.offset_x == 0.0
                && shadow.offset_y == 0.0
                && shadow.spread_radius > 0.0
                && std::env::var("ZW_ROUND_BORDER_BAND").as_deref() != Ok("0")
            {
                let spec = crate::paint::helpers::BorderRadiusSpec::from_style_with_box(
                    style,
                    box_node.width,
                    box_node.height,
                );
                let (bl, bt, br_, bb) = (
                    box_node.border_left,
                    box_node.border_top,
                    box_node.border_right,
                    box_node.border_bottom,
                );
                if !spec.is_zero() {
                    let r_pad = [
                        (spec.top_left - bl.max(bt)).max(0.0),
                        (spec.top_right - bt.max(br_)).max(0.0),
                        (spec.bottom_right - br_.max(bb)).max(0.0),
                        (spec.bottom_left - bb.max(bl)).max(0.0),
                    ];
                    // R5341：padding 边内半径垂直轴同式（相邻边宽取 max 与水平同对）。
                    let ry_pad = [
                        (spec.ry[0] - bl.max(bt)).max(0.0),
                        (spec.ry[1] - bt.max(br_)).max(0.0),
                        (spec.ry[2] - br_.max(bb)).max(0.0),
                        (spec.ry[3] - bb.max(bl)).max(0.0),
                    ];
                    let s = shadow.spread_radius;
                    let pw = (box_node.width - bl - br_).max(0.0);
                    let ph = (box_node.height - bt - bb).max(0.0);
                    if pw - 2.0 * s > 0.0 && ph - 2.0 * s > 0.0 {
                        let ring = crate::paint::helpers::concat_ring_vertices(
                            crate::paint::helpers::rounded_corner_polygon_in_box(
                                abs_x + bl,
                                abs_y + bt,
                                pw,
                                ph,
                                r_pad,
                                ry_pad,
                            ),
                            crate::paint::helpers::rounded_corner_polygon_in_box(
                                abs_x + bl + s,
                                abs_y + bt + s,
                                pw - 2.0 * s,
                                ph - 2.0 * s,
                                r_pad.map(|r| (r - s).max(0.0)),
                                ry_pad.map(|r| (r - s).max(0.0)),
                            ),
                        );
                        let flat: Vec<f32> = ring.into_iter().flat_map(|(x, y)| [x, y]).collect();
                        self.primitives.add_path_fill(flat, color);
                        continue;
                    }
                }
            }

            // R5188（css-backgrounds-3 §7.1 × border-radius，R5180 outset 对称臂；
            // chromium oracle box-shadow-radius-002 判例外阴影随圆角，判例
            // shadow-transparent / double-ellipse）：零模糊 outset 阴影环随
            // border-radius——阴影形状 = border-box 圆角矩形平移 (dx,dy) 后外扩
            // spread（平行曲线：半径 r+s，负 spread max(0,·)），punch-out =
            // border-box 圆角矩形自身（R2476 outset perimeter = border box）。
            // spread 外扩致尺寸非正 → 回退 ShadowPrimitive 方环。corner-shape 非初始
            //（bevel/scoop/... 声明）→ 随形角阴影域未实现（FIXME: corner-shape
            // shadow 平行曲线按 kind 出形）→ 回退方环既有行为（false-green 对维持）。
            if !shadow.inset
                && shadow.blur_radius == 0.0
                && style.corner_shape.is_all_round()
                && std::env::var("ZW_ROUND_BORDER_BAND").as_deref() != Ok("0")
            {
                let spec = crate::paint::helpers::BorderRadiusSpec::from_style_with_box(
                    style,
                    box_node.width,
                    box_node.height,
                );
                if !spec.is_zero() {
                    let s = shadow.spread_radius;
                    let (ew, eh) = (box_node.width + 2.0 * s, box_node.height + 2.0 * s);
                    if ew > 0.0 && eh > 0.0 {
                        let radii = [
                            (spec.top_left + s).max(0.0),
                            (spec.top_right + s).max(0.0),
                            (spec.bottom_right + s).max(0.0),
                            (spec.bottom_left + s).max(0.0),
                        ];
                        // R5341：spread 外扩平行曲线垂直轴同式（r+s，负 spread max(0,·)）。
                        let radii_ry = spec.ry.map(|r| (r + s).max(0.0));
                        let shadow_shape = crate::paint::helpers::rounded_corner_polygon_in_box(
                            abs_x - s + shadow.offset_x,
                            abs_y - s + shadow.offset_y,
                            ew,
                            eh,
                            radii,
                            radii_ry,
                        );
                        let punch = crate::paint::helpers::rounded_corner_polygon_in_box(
                            abs_x,
                            abs_y,
                            box_node.width,
                            box_node.height,
                            [spec.top_left, spec.top_right, spec.bottom_right, spec.bottom_left],
                            spec.ry,
                        );
                        let ring = crate::paint::helpers::concat_ring_vertices(shadow_shape, punch);
                        let flat: Vec<f32> = ring.into_iter().flat_map(|(x, y)| [x, y]).collect();
                        self.primitives.add_path_fill(flat, color);
                        continue;
                    }
                }
            }

            // R4139：outer shadow 携带元素 border-box 作 punch-out 区域——阴影「drawn
            // outside the border edge only」，盒内部分由 renderer 清零（透明 bg/border
            // 下不再透出）。inset 阴影自身裁切到盒，无需 punch-out。
            let clip_out = if shadow.inset { None } else { Some(rect) };
            self.primitives.add_shadow(ShadowPrimitive {
                rect,
                color,
                offset_x: shadow.offset_x,
                offset_y: shadow.offset_y,
                blur_radius: shadow.blur_radius,
                spread_radius: shadow.spread_radius,
                inset: shadow.inset,
                clip: None,
                clip_out,
            });
        }
    }

    /// 绘制背景图片 / 渐变（支持多图层）。
    ///
    /// CSS 规范要求多图层按逆序渲染（最后一层在最底部）。
    /// 支持 background-repeat 渲染：根据 repeat 模式生成平铺的 ImagePrimitive。
    pub(super) fn paint_background_image(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
    ) {
        if style.background_image.is_empty() {
            return;
        }
        // CSS §14.2：背景已传播到画布的元素（html/body）不在自身盒上绘制背景图像——
        // 画布已以视口 (0,0) 为 origin 平铺该图像；若此处再按元素 padding-box origin
        // 绘制，两者相位错位会产生可见的错位重影（R507）。
        if box_node
            .node_id
            .is_some_and(|id| self.canvas_propagated_node == Some(id))
        {
            return;
        }

        // 计算 background-origin 定位区域（positioning area）
        let (origin_x, origin_y, origin_w, origin_h) = match style.background_origin {
            BackgroundOriginComputedValue::BorderBox => (abs_x, abs_y, box_node.width, box_node.height),
            BackgroundOriginComputedValue::PaddingBox => {
                // R5286：winner-center collapse 表——周界格线以盒缘为中心（盒 =
                // 外延），表背景 positioning area = 外延 − 周界胜者半宽（chromium
                // bc-table-001 origin k=144 = 外延 − (3,2) 像素实证；按声明
                // border 全宽内缩多缩半格线 → 对角渐变平铺相位错 (3,2) 整块
                // 失配）。layout 端 apply_table_size_constraints 写入；字段 None
                //（非表/border-center/无周界格线）回声明 border 原语义。
                let (inset_l, inset_t, inset_r, inset_b) =
                    if let Some(outer_half) = &box_node.collapsed_border_outer_half {
                        (outer_half[3], outer_half[0], outer_half[1], outer_half[2])
                    } else {
                        (
                            box_node.border_left,
                            box_node.border_top,
                            box_node.border_right,
                            box_node.border_bottom,
                        )
                    };
                (
                    abs_x + inset_l,
                    abs_y + inset_t,
                    box_node.width - inset_l - inset_r,
                    box_node.height - inset_t - inset_b,
                )
            }
            BackgroundOriginComputedValue::ContentBox => (
                abs_x + box_node.border_left + box_node.padding_left,
                abs_y + box_node.border_top + box_node.padding_top,
                box_node.content_width,
                box_node.content_height,
            ),
        };

        // R2312：painting area（clip）= background-clip box（CSS Backgrounds §3.7）。
        // 旧 impl 误把 origin box 当 clip，致 background-position 负偏移露出 border/padding 区时
        // 被错误裁掉（origin-content-box_with_position 等），且 background-clip≠origin 时图像
        // 裁剪/平铺区域错误。text 变体按既有简化当 content-box（无 glyph-mask 能力）。
        // R3908：border-area（css-backgrounds-4 §2.1）——painting area = border-box；
        // 环带裁剪（border-box 减 padding-box）在 paint_bg_image_in_origin 的 tile 发射处
        // 按条带实施（rings = Some）。
        // R4529（slice-2）：逐层 painting area + 环带按图层预计算（css-backgrounds-3 §3.7
        // 多值 clip cyclic `i % len`；单值 clip 时 i%1=0 全层同值 = 旧行为 byte-identical）。
        // clip rect 仍以 layer 0 值作标量基线（R4354 local 扩展段的 caller 计算基准）。
        let (clip_x, clip_y, clip_w, clip_h) = clip_rect_for_layer(style, box_node, abs_x, abs_y, 0);
        // R5185（css-backgrounds-4 §2.1 × css-borders-4 §border-shape）：形状带环
        // 活跃时 border-area 层跳过矩形环带条带——带环（含 fill mode 环带/出盒描边
        // 带）不被 border-box 减 padding-box 矩形环包含，矩形条带会截掉内区段；
        // 全 rect tile 发射后由背景形状窗（border_shape_bg_image_clip_polygon 带
        // 环多边形）裁剪。等价域（border-radius 元素）仍走矩形/弧带既有路径。
        let shape_band_active = crate::paint::helpers::border_shape_round_inset_equivalent_radii(style, box_node)
            .is_none()
            && crate::paint::helpers::border_shape_border_area_band(style, box_node, abs_x, abs_y).is_some();
        let layer_areas = LayerPaintAreas {
            clips: (0..style.background_image.len())
                .map(|i| clip_rect_for_layer(style, box_node, abs_x, abs_y, i))
                .collect(),
            rings: (0..style.background_image.len())
                .map(|i| {
                    if matches!(
                        style.background_clip_for_layer(i),
                        BackgroundClipComputedValue::BorderArea
                    ) {
                        if shape_band_active {
                            None
                        } else {
                            let (bx, by, bw, bh) = clip_rect_for_layer(style, box_node, abs_x, abs_y, i);
                            border_area_ring_strips(style, box_node, bx, by, bw, bh)
                        }
                    } else {
                        None
                    }
                })
                .collect(),
        };

        // R4353：本元素脚本化滚动偏移 → local 层背景相位（R5365：归一含反向容器负值）。
        let layer_scroll = self.normalized_scroll_offset(box_node, style);
        // R4354：local 层 painting area = union(静态 clip, 扩展段) ∩ padding 盒窗口
        //（scrolled contents clip——image-1 oracle 虚线缝隙全白实证：border-box clip 亦被
        // 裁进 padding 盒；语义详见 paint_background 同注）。仅 local 层消费。
        let local_paint_area = self
            .local_scrolled_paint_extension(box_node, style, abs_x, abs_y, clip_x, clip_y, clip_w, clip_h)
            .map(|(lx, ly, lw, lh)| {
                let ux = clip_x.min(lx);
                let uy = clip_y.min(ly);
                let ur = (clip_x + clip_w).max(lx + lw);
                let ub = (clip_y + clip_h).max(ly + lh);
                let (px0, py0) = (abs_x + box_node.border_left, abs_y + box_node.border_top);
                let px1 = px0 + (box_node.width - box_node.border_left - box_node.border_right).max(0.0);
                let py1 = py0 + (box_node.height - box_node.border_top - box_node.border_bottom).max(0.0);
                let cx = ux.max(px0);
                let cy = uy.max(py0);
                (cx, cy, (ur.min(px1) - cx).max(0.0), (ub.min(py1) - cy).max(0.0))
            });
        // R5365：local 层定位区扩展（scrollable overflow 锚定流 origin——size/position
        // % 解析基准 + 随内容滚动；非溢出 None = 维持 origin 盒）。仅 local 层消费。
        let local_positioning_area = self.local_scrolled_positioning_area(box_node, style, abs_x, abs_y);
        self.paint_bg_image_in_origin(
            origin_x,
            origin_y,
            origin_w,
            origin_h,
            clip_x,
            clip_y,
            clip_w,
            clip_h,
            style,
            0.0,
            0.0,
            // R4529（slice-2）：环带已并入 layer_areas（逐层 + border-style 墨迹带）。
            None,
            false,
            // R4350：无 fixed 层时全层元素盒（含 Fixed 的批次由 fixed 入口处理）。
            None,
            layer_scroll,
            local_paint_area,
            local_positioning_area,
            Some(&layer_areas),
        );
    }

    /// R2063：background-attachment: fixed 的 bg-image 绘制入口。
    ///
    /// CSS §14.1：attachment:fixed 时 positioning area = 初始包含块（视口），painting area
    /// 仍为元素 background-origin 盒。即在元素盒上「开窗」显示锚定视口的平铺图像。driving
    /// test：background-attachment-applies-to-*（10 案，img attachment:fixed + repeat-x，元素
    /// 仅显示与视口锚定 tile 重叠的条带）。旧实现把 fixed 当 scroll（锚定元素盒）→ 整块图像
    /// 而非视口条带。kill-switch `ZW_BG_ATTACHMENT_FIXED=0`。
    pub(super) fn paint_background_image_fixed(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
    ) {
        if std::env::var("ZW_BG_ATTACHMENT_FIXED").as_deref() == Ok("0") {
            // 回退：fixed 当 scroll（旧行为）——origin=clip=元素盒。
            self.paint_background_image(box_node, abs_x, abs_y, style);
            return;
        }
        // R3834：CSS Transforms 1 §2 —— 受 transform 影响的元素（自身或任一祖先 transform
        // ≠ none）且背景未传播到画布时，`background-attachment: fixed` 按 `scroll` 对待
        //（transform 建立所有后代的包含块，fixed 的定位区被拉进变换坐标系）。driving:
        // background-attachment-fixed-inside-transform-1（R3833 rotate 投影后 fixed 与
        // scroll 分歧暴露本缺口）。
        if self.transform_depth > 0 {
            self.paint_background_image(box_node, abs_x, abs_y, style);
            return;
        }
        if style.background_image.is_empty() {
            return;
        }
        if box_node
            .node_id
            .is_some_and(|id| self.canvas_propagated_node == Some(id))
        {
            return;
        }
        // painting area（clip）= 元素 background-origin 盒（与 paint_background_image 同源）。
        let (clip_x, clip_y, clip_w, clip_h) = match style.background_origin {
            BackgroundOriginComputedValue::BorderBox => (abs_x, abs_y, box_node.width, box_node.height),
            BackgroundOriginComputedValue::PaddingBox => (
                abs_x + box_node.border_left,
                abs_y + box_node.border_top,
                box_node.width - box_node.border_left - box_node.border_right,
                box_node.height - box_node.border_top - box_node.border_bottom,
            ),
            BackgroundOriginComputedValue::ContentBox => (
                abs_x + box_node.border_left + box_node.padding_left,
                abs_y + box_node.border_top + box_node.padding_top,
                box_node.content_width,
                box_node.content_height,
            ),
        };
        // positioning area（origin）= 视口（初始包含块）——fixed 层；scroll/local 层
        // （R4350 逐层 attachment）= 元素 background-origin 盒（= clip 盒坐标）。
        // R4529：fixed 路径维持 R2063 painting area = 元素 origin 盒（全层同值，
        // layer_areas=None 走标量回退——逐层 clip 只在常规路径接线，避免动 10 案绿基线）。
        self.paint_bg_image_in_origin(
            0.0,
            0.0,
            self.viewport_w,
            self.viewport_h,
            clip_x,
            clip_y,
            clip_w,
            clip_h,
            style,
            0.0,
            0.0,
            None,
            false,
            Some((clip_x, clip_y, clip_w, clip_h)),
            None,
            None,
            None,
            None,
        );
    }

    /// R5365（cssom-view-1 §11.2 + css-backgrounds-3 §3.1）：本元素脚本化滚动偏移的
    /// 轴约定归一——正向容器钳 [0, range]（可滚溢出范围 = 传递性跨度 − client），
    /// 反向容器（reversed_scroll_axes）钳 [-range, 0]，0 = 流 origin 初始位。无记录
    /// 返回 None（调用方维持静态）。
    pub(crate) fn normalized_scroll_offset(&self, box_node: &LayoutBox, style: &ComputedStyle) -> Option<(f32, f32)> {
        let (sx, sy) = box_node.node_id.and_then(|id| self.scroll_offsets.get(&id)).copied()?;
        let (rev_x, rev_y) = super::reversed_scroll_axes(style);
        let client_w = (box_node.width - box_node.border_left - box_node.border_right).max(0.0);
        let client_h = (box_node.height - box_node.border_top - box_node.border_bottom).max(0.0);
        // R5365：范围量取传递性可滚溢出（table-cell-background-local 孙代 3000×3000）。
        // FIXME: 无 styles 上下文，contain:layout 边界在此路未生效（bg 相位消费面暂无案）。
        let (min_ox, min_oy, ex_w, ex_h) = super::scrollable_overflow_extent(box_node, None);
        let nx = if rev_x {
            let range = ((ex_w - min_ox) - client_w).max(0.0);
            sx.clamp(-range, 0.0)
        } else {
            let max_sx = (ex_w - client_w).max(0.0);
            sx.clamp(0.0, max_sx)
        };
        let ny = if rev_y {
            let range = ((ex_h - min_oy) - client_h).max(0.0);
            sy.clamp(-range, 0.0)
        } else {
            let max_sy = (ex_h - client_h).max(0.0);
            sy.clamp(0.0, max_sy)
        };
        Some((nx, ny))
    }

    /// R5365（css-backgrounds-3 §3.1 attachment:local）：local 层定位区扩展——chromium
    /// ref 像素实证（local-attachment-rtl-scroll 三窗蓝/半/黄边界定位）定位区 =
    /// scrollable overflow 矩形：background-size/position 的 % 对其解析、原点随内容
    /// 滚动。锚定 background-origin 盒左上角（随属性取 border/padding/content box），
    /// 子项坐标经传递性可滚溢出（content-box 系）换算到 origin 盒系后仅负向
    /// （反向烘排溢出侧）外扩原点，正向最大 extent 延伸进尺寸。非溢出返回 None =
    /// 维持 origin 盒默认。
    pub(crate) fn local_scrolled_positioning_area(
        &self,
        box_node: &LayoutBox,
        style: &ComputedStyle,
        abs_x: f32,
        abs_y: f32,
    ) -> Option<(f32, f32, f32, f32)> {
        // origin 盒相对 border-box 原点的偏移与盒尺寸。
        let (base_x, base_y, base_w, base_h) = match style.background_origin {
            BackgroundOriginComputedValue::BorderBox => (0.0, 0.0, box_node.width, box_node.height),
            BackgroundOriginComputedValue::PaddingBox => (
                box_node.border_left,
                box_node.border_top,
                box_node.width - box_node.border_left - box_node.border_right,
                box_node.height - box_node.border_top - box_node.border_bottom,
            ),
            BackgroundOriginComputedValue::ContentBox => (
                box_node.content_x,
                box_node.content_y,
                box_node.content_width,
                box_node.content_height,
            ),
        };
        // 子项 content-box 系 → origin 盒系：+ (content 偏移 − origin 盒偏移)。
        // 跨度取传递性可滚溢出（table-cell-background-local 孙代 3000×3000 实证）。
        // FIXME: 无 styles 上下文，contain:layout 边界在此路未生效。
        let shift_x = box_node.content_x - base_x;
        let shift_y = box_node.content_y - base_y;
        let (min_cx, min_cy, ex_w, ex_h) = super::scrollable_overflow_extent(box_node, None);
        // 负向延伸（反向流烘排侧；正向起点恒 origin 盒左上角）+ 正向 extent 进尺寸。
        let ext_x = (min_cx + shift_x).min(0.0);
        let ext_y = (min_cy + shift_y).min(0.0);
        let span_w = (ex_w + shift_x).max(base_w) - ext_x;
        let span_h = (ex_h + shift_y).max(base_h) - ext_y;
        if ext_x >= 0.0 && ext_y >= 0.0 && span_w <= base_w + 0.5 && span_h <= base_h + 0.5 {
            return None;
        }
        Some((abs_x + base_x + ext_x, abs_y + base_y + ext_y, span_w, span_h))
    }

    /// R4354（css-backgrounds-3 §3.1 attachment:local；chromium 自建 probe 像素实证）：
    /// local 层 painting area 扩展段——背景（color 与 image 同规）附着于内容随滚动移动，
    /// 滚动后内容外露区必须有背景覆盖。chromium 实测绘制区域 = union(静态 clip 盒,
    /// (clip 盒平移 −scroll 后向溢出方向延长至可滚动内容范围) ∩ padding 盒窗口)。
    /// 未滚动但有可滚动溢出时同样扩展（probe1 v2：offset 全 0 仍延长至窗口底）。
    /// 本函数返回「扩展段」（平移+延长后 ∩ padding 盒），调用方与静态 clip 取并集——
    /// clip=border-box 时并集恒为原盒（scroll 只改相位不改绘制区，image-4 形态）。
    /// 门：滚动容器（hidden/scroll，与子内容平移门同口径）+ 实际存在可滚动溢出。
    pub(crate) fn local_scrolled_paint_extension(
        &self,
        box_node: &LayoutBox,
        style: &ComputedStyle,
        abs_x: f32,
        abs_y: f32,
        clip_x: f32,
        clip_y: f32,
        clip_w: f32,
        clip_h: f32,
    ) -> Option<(f32, f32, f32, f32)> {
        if !(matches!(
            box_node.overflow_x,
            zero_layout_engine::OverflowClip::Hidden | zero_layout_engine::OverflowClip::Scroll
        ) || matches!(
            box_node.overflow_y,
            zero_layout_engine::OverflowClip::Hidden | zero_layout_engine::OverflowClip::Scroll
        )) {
            return None;
        }
        // 可滚动内容范围（content 相对口径，与子内容平移钳位同源的 extent）。
        // 门 = 滚动容器（contents clip 恒在，与是否实际溢出无关——local-hidden：空内容
        // overflow:hidden 盒的 local 背景同样被裁进 padding 盒，ref 页 lightblue 内缩
        // 10px 圆角 30 = outer 40 − border 10 即此规则）。
        let child_ex_w = box_node.children.iter().map(|c| c.x + c.width).fold(0.0f32, f32::max);
        let child_ex_h = box_node.children.iter().map(|c| c.y + c.height).fold(0.0f32, f32::max);
        let scroll_w = (child_ex_w - box_node.border_left - box_node.padding_left).max(box_node.content_width);
        let scroll_h = (child_ex_h - box_node.border_top - box_node.padding_top).max(box_node.content_height);
        // 脚本化滚动偏移（R5365：normalized_scroll_offset 归一——反向容器负值域与
        // 传递性范围钳位与 paint_node 子内容平移同源）。
        let client_w = (box_node.width - box_node.border_left - box_node.border_right).max(0.0);
        let client_h = (box_node.height - box_node.border_top - box_node.border_bottom).max(0.0);
        let (sx, sy) = self.normalized_scroll_offset(box_node, style).unwrap_or((0.0, 0.0));
        // padding 盒窗口（扩展段不得越出元素可视区；border 区由静态 clip 盒负责）。
        let win_x = abs_x + box_node.border_left;
        let win_y = abs_y + box_node.border_top;
        // clip 盒平移 −scroll 并沿滚动方向延长至滚动内容范围（延长量按 content 盒差）。
        let ext_x = clip_x - sx;
        let ext_y = clip_y - sy;
        let ext_w = clip_w + sx + (scroll_w - box_node.content_width).max(0.0);
        let ext_h = clip_h + sy + (scroll_h - box_node.content_height).max(0.0);
        let ix = ext_x.max(win_x);
        let iy = ext_y.max(win_y);
        let ir = (ext_x + ext_w).min(win_x + client_w);
        let ib = (ext_y + ext_h).min(win_y + client_h);
        if ir > ix && ib > iy {
            Some((ix, iy, ir - ix, ib - iy))
        } else {
            None
        }
    }

    /// 在指定矩形内绘制 background-image（含多图层逆序、size/position/repeat 解析、
    /// 平铺裁剪）。
    ///
    /// **positioning area**（`origin_*`）= background-size / background-position 的解析基准
    ///（CSS §14.1：attachment:fixed 时 = 初始包含块即视口，否则 = background-origin 盒）。
    /// **painting area**（`clip_*`）= 平铺范围与 tile 裁剪区域（元素的 background-origin 盒；
    /// 画布传播时 = 视口）。正常元素 `origin` ≡ `clip`；attachment:fixed 时 `origin`=视口、
    /// `clip`=元素盒，二者分离才能正确呈现「图像锚定视口、裁剪到元素」语义（R2063）。
    ///
    /// 元素背景由 `paint_background_image` 计算 origin/clip 后调用本函数；画布背景传播
    ///（CSS §14.2）直接以视口 (0,0,vw,vh) 同时作 origin+clip 调用本函数。
    ///
    /// R4529（slice-2）：`layer_areas` = caller 按图层预计算的逐层 painting area + 环带
    ///（css-backgrounds-3 §3.7 多值 clip cyclic）。None（画布传播/col/fixed 等无元素盒
    /// 几何路径）= 全层用标量 `clip_*` + `border_area_ring`（旧行为）。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_bg_image_in_origin(
        &mut self,
        origin_x: f32,
        origin_y: f32,
        origin_w: f32,
        origin_h: f32,
        clip_x: f32,
        clip_y: f32,
        clip_w: f32,
        clip_h: f32,
        style: &ComputedStyle,
        anchor_x: f32,
        anchor_y: f32,
        border_area_ring: Option<Vec<Rect>>,
        canvas_propagation: bool,
        // R4350：逐层 attachment——Some = 元素 origin 盒（scroll/local 层用）；
        // origin_* 参数此时 = fixed 层定位区（视口）。None = 全层用 origin_*（不分）。
        element_origin: Option<(f32, f32, f32, f32)>,
        // R4353：本元素脚本化滚动偏移（scrollTop/scrollLeft）——local 层背景随内容
        // 滚动：origin 平移 -offset（local = 附着于内容，滚动后相位上移）。
        layer_scroll: Option<(f32, f32)>,
        // R4354：local 层 painting area 扩展段（local_scrolled_paint_extension 产物）——
        // 仅 local 层消费（与静态 clip 并集）；scroll/fixed 层恒静态盒。
        local_paint_area: Option<(f32, f32, f32, f32)>,
        // R5365：local 层定位区扩展（local_scrolled_positioning_area 产物）——size/
        // position 解析基准随 scrollable overflow 扩展 + 原点随内容滚动；仅 local 层
        // 消费（非溢出 None = 维持 origin 盒）；scroll/fixed 层恒 origin 盒。
        local_positioning_area: Option<(f32, f32, f32, f32)>,
        // R4529：逐层 painting area + 环带（常规元素路径；标量 clip_* 作 local 层回退基线）。
        layer_areas: Option<&LayerPaintAreas>,
    ) {
        use zero_render_foundation::image_cache::ImageKey;
        use zero_render_foundation::primitive::ImagePrimitive;

        if style.background_image.is_empty() {
            return;
        }

        // 解析背景图像固有尺寸（从 image_sizes 缓存查找）。
        // background-size: auto 时使用图像的原始像素尺寸，而非容器尺寸。
        // R3759：no-ratio SVG（width/height 非双绝对且无 viewBox）的 pixmap 尺寸是
        // usvg 默认值而非真实固有尺寸——按 css-backgrounds-3 §3.9，此类图像 auto
        // （及退化的 contain/cover）的使用尺寸 = background positioning area；ratio-only
        // SVG（viewBox-only）的 auto 按固有宽高比 contain-fit。两类 key 由管线注入。
        // R3760：no-ratio 图像改带真实固有维 `(Option<w>, Option<h>)`——§3.9 逐维解析：
        // 有固有维的维度 auto 取固有维（如 `width="8px"` SVG auto = 8×定位区高），
        // 双缺失维才整体 = positioning area（R3759 行为）；单维混合型不再全图拉伸。
        // CSS 规范：多图层逆序渲染（最后一层在最底，第一层在最上）。
        // R2311：background-position/size/repeat 均为多层 `<...>#`，按图层 cyclic 取值
        //（`longhands[layer_idx % longhands.len()]`）。单值 longhand（len=1）→ 所有层取 [0]
        // = 旧「单值应用到所有层」行为，**byte-identical 零回归**；仅多层 longhand 改变输出。
        // enumerate().rev()：tuple 的 index 即原始图层下标（rev 仅反序，index 仍随元素）。
        // R5268（css-backgrounds-4 §background-clip:text 逐层 clip）：恒色提取激活时
        // Text 层矩形抑制（色由子树字形承载，paint_node bg_clip_text_color push）；
        // 非 Text 层照常铺盒——文字域 ⊆ 非 Text clip 域，其色同时作为字形混合的
        // backdrop 进入恒色合成（background-clip-text-and-blend-mode box2/3 判据）。
        // 整盒抑制回退（ZW_BG_CLIP_TEXT_PER_LAYER=0）由调用方门拦截全层，不入此路径。
        // 门序 = clip:text 快扫描 → env::var（R5267 口径：kill-switch 读在激活门后，
        // 非 clip:text 页零读取）→ 恒色提取（最重，尾部短路）。
        let bg_clip_text_layer_suppress = style
            .background_clip
            .iter()
            .any(|c| matches!(c, BackgroundClipComputedValue::Text))
            && std::env::var("ZW_BG_CLIP_TEXT").as_deref() != Ok("0")
            && std::env::var("ZW_BG_CLIP_TEXT_PER_LAYER").as_deref() != Ok("0")
            && super::text::bg_clip_text_solid_color(style, &self.image_solid_colors, self.document_url.as_deref())
                .is_some();
        for (layer_idx, layer) in style.background_image.iter().enumerate().rev() {
            if bg_clip_text_layer_suppress
                && matches!(
                    style.background_clip_for_layer(layer_idx),
                    BackgroundClipComputedValue::Text
                )
            {
                continue;
            }
            let size = &style.background_size[layer_idx % style.background_size.len()];
            let position = &style.background_position[layer_idx % style.background_position.len()];
            let repeat = &style.background_repeat[layer_idx % style.background_repeat.len()];
            // R4350：逐层 attachment（css-backgrounds-3 §3.1）——element_origin = Some 时
            // fixed 层用 origin_*（调用方传视口）、scroll/local 层用 eo（调用方传
            // 元素/根 padding 盒）；None = 全层 origin_*（不分层路径）。
            let is_local = matches!(
                style
                    .background_attachment
                    .get(layer_idx % style.background_attachment.len()),
                Some(BackgroundAttachmentComputedValue::Local)
            );
            let (origin_x, origin_y, origin_w, origin_h) = match element_origin {
                Some((eo_x, eo_y, eo_w, eo_h)) => {
                    if matches!(
                        style
                            .background_attachment
                            .get(layer_idx % style.background_attachment.len()),
                        Some(BackgroundAttachmentComputedValue::Fixed)
                    ) {
                        (origin_x, origin_y, origin_w, origin_h)
                    } else {
                        (eo_x, eo_y, eo_w, eo_h)
                    }
                }
                None => (origin_x, origin_y, origin_w, origin_h),
            };
            // R4353：local 层背景随内容滚动——定位区换 scrollable overflow 锚定流 origin
            //（R5365：size/position % 解析与负向延伸基准），再平移 -滚动偏移（归一后
            // 反向容器为负值 = origin 反向平移；scroll 层不动）。
            let (origin_x, origin_y, origin_w, origin_h) = if is_local {
                let (ox, oy, ow, oh) = local_positioning_area
                    .filter(|p| p.2 > 0.0 && p.3 > 0.0)
                    .unwrap_or((origin_x, origin_y, origin_w, origin_h));
                if let Some((sx, sy)) = layer_scroll {
                    (ox - sx, oy - sy, ow, oh)
                } else {
                    (ox, oy, ow, oh)
                }
            } else {
                (origin_x, origin_y, origin_w, origin_h)
            };
            // R4354：local 层 painting area（union(静态 clip, 扩展段) ∩ padding 盒，
            // chromium probe/oracle 实证语义见 paint_background 同注）；scroll/fixed 层
            // 维持静态 clip。R4529（slice-2）：非 local 层优先取 caller 预计算的逐层
            // painting area（css-backgrounds-3 §3.7 多值 clip cyclic）；无逐层载荷时
            // 用标量 clip_*（画布/col/fixed 路径，旧行为）。
            let (clip_x, clip_y, clip_w, clip_h) = if is_local {
                match local_paint_area {
                    Some(area) if area.2 > 0.0 && area.3 > 0.0 => area,
                    _ => (clip_x, clip_y, clip_w, clip_h),
                }
            } else {
                match layer_areas.and_then(|la| la.clips.get(layer_idx)) {
                    Some(&(cx, cy, cw, ch)) => (cx, cy, cw, ch),
                    None => (clip_x, clip_y, clip_w, clip_h),
                }
            };

            // R5021：filter(<image>, <filter-list>) 图像函数（filter-effects-1
            // #FilterCSSImageValue）——内层图像按同一图层语法绘制，滤镜以 FilterPrimitive
            // 紧随每个图像图元发射（draw_order 渲染按插入序应用 → 只滤镜已绘背景像素，
            // 不影响其后绘制的内容/文本，与 ref 页「背景子元素单独 filter」同像）。
            // Gradient 内层全支持；Url 内层暂不施加滤镜（FIXME: 图像解码面滤镜，
            // corpus 未涉及）。
            let layer_filters: Option<&Vec<FilterComputedValue>> = match layer {
                BackgroundImageComputedValue::Filtered { filters, .. } => Some(filters),
                _ => None,
            };
            let layer = layer.inner();

            // g46/R5596：image-set() 背景层选源（css-images-4 #image-set-notation）——
            // 选中选项 url 复用 Url 同径发射体；选源失败（无 url 形选项/type 非
            // image/*/calc 非法）= 层按 none。选源目标=设备 DPR 1.0（FIXME: DPR 布管
            // 后透传）；密度同时供固有维校正（÷dppx：0.5x 的 100×50 → 200×100 CSS-px）。
            let image_set_draw: Option<(String, f32)> = match layer {
                BackgroundImageComputedValue::ImageSet(is) => {
                    crate::paint::resolve_image_set_source(&is.options, 1.0).map(|(u, d)| (u, d as f32))
                }
                _ => None,
            };

            // R4351：固有维回退逐层解析——img_w/img_h 的 positioning-area 回退必须用
            // **本层** origin（fixed 层 = 视口、scroll/local 层 = 元素/根盒）。旧实现
            // 在函数顶一次性取 origin_*（canvas 调用 = 视口），逐层 origin 切换后渐变
            // 层 auto 尺寸错用视口维（background-margin-root 渐变 600 应 300）。
            // g46/R5596：固有维源 url 统一（url 层=本身、image-set=选中源；密度仅
            // image-set 非 1——url 层除法恒等）。选源失败 → None 走定位区回退（绘制
            // 臂同为 none，无观感）。
            let nat_url_density: Option<(&str, f32)> = match layer {
                // css-values-5 带修饰符 url：尺寸/比例取内层 url 同径。
                BackgroundImageComputedValue::Url(url) | BackgroundImageComputedValue::UrlWithModifiers(url, _) => {
                    Some((url.as_str(), 1.0))
                }
                BackgroundImageComputedValue::ImageSet(_) => image_set_draw.as_ref().map(|(u, d)| (u.as_str(), *d)),
                _ => None,
            };
            let (img_w, img_h, img_ratio, bg_no_ratio) = match nat_url_density {
                Some((url, density)) => {
                    let key = image_resource_key(url, self.document_url.as_deref());
                    let bg_no_ratio = self.image_no_ratio_keys.get(&key).copied();
                    let bg_ratio = self.image_ratio_keys.get(&key).copied();
                    if let Some((w_opt, h_opt)) = bg_no_ratio {
                        // §3.9：无固有尺寸无宽高比——缺失维取本层定位区维。
                        (w_opt.unwrap_or(origin_w), h_opt.unwrap_or(origin_h), None, bg_no_ratio)
                    } else if let Some(ratio) = bg_ratio {
                        // ratio-only：按定位区 contain-fit 的伪固有尺寸。
                        let w = origin_w.min(origin_h * ratio);
                        (w, w / ratio, Some(ratio), None)
                    } else {
                        // g46/R5596：image-set 密度校正（css-images-4 #image-set-notation）
                        // ——位图解码像素 ÷ 选中 dppx = CSS-px 固有维；ratio 两轴同除
                        // 不变式，除后仍等原比。
                        let (iw, ih) = self
                            .get_image_size(key)
                            .map(|(w, h)| (w / density, h / density))
                            .unwrap_or((origin_w, origin_h));
                        let ratio = if iw > 0.0 && ih > 0.0 { Some(iw / ih) } else { None };
                        (iw, ih, ratio, None)
                    }
                }
                // R5107：渐变/纯色层无固有维、无固有比例（css-images-3 §2：渐变无
                // 固有尺寸）——img = 本层 positioning area、ratio = None。§3.9：无
                // 固有比例且无固有维时，单值尺寸的 auto 维取定位区该维（`200px
                // auto` 在 400×400 定位区应 200×400）；旧伪比 Some(origin_w/origin_h)
                // 使 auto 维按定位区比例推导（041/042 渲 200×200）。
                None => (origin_w, origin_h, None, None),
            };

            // size/position 相对 positioning area（origin）解析（fixed 时 origin=视口）。
            // R3760：no-ratio 图像的 contain/cover 语义在 resolve_background_size 内处理
            //（img_ratio=None → positioning area），auto/两值用伪固有维逐维解析。
            // R3761：两值语法的 auto 维需该轴**真实固有维**（no-ratio 的伪维含定位区
            // 回退，无法区分「有固有维」与「回退」）——`auto 32px` 在 width-only SVG 上
            // 应解析 8×32（固有宽）而非 定位区宽×32。
            let (sized_w, sized_h) = resolve_background_size(
                size,
                origin_w,
                origin_h,
                img_w,
                img_h,
                img_ratio,
                bg_no_ratio.unwrap_or((None, None)),
            );
            let (offset_x, offset_y) = resolve_background_position(position, origin_w, origin_h, sized_w, sized_h);

            // positioned = 定位区域 origin + bg-position offset + anchor 偏移。
            // R1428：anchor 用于 canvas 传播（CSS §14.2.3 根背景传播到画布时，positioning area =
            // 根元素盒含 margin 偏移，painting area = 画布）；正常元素 anchor=0（positioned=origin+offset）。
            // R2063：attachment:fixed 时 origin=视口(0,0) → positioned=视口锚定（图像不随元素滚动）。
            let positioned_x = origin_x + offset_x + anchor_x;
            let positioned_y = origin_y + offset_y + anchor_y;

            // g46/R5596：绘制 key 统一——url 层=本身；image-set=选中源 url；选源失败/
            // 其他层 None（渐变等走专属臂）。url 仅用于派生 key，发射体全用 key——
            // image-set 与 Url 层共享 repeat/环带/滤镜同一发射体。
            let paint_key = match layer {
                // css-values-5 带修饰符 url：绘制取内层 url 与 Url 同径。
                BackgroundImageComputedValue::Url(url) | BackgroundImageComputedValue::UrlWithModifiers(url, _) => {
                    Some(image_resource_key(url, self.document_url.as_deref()))
                }
                BackgroundImageComputedValue::ImageSet(_) => image_set_draw
                    .as_ref()
                    .map(|(u, _)| image_resource_key(u, self.document_url.as_deref())),
                _ => None,
            };
            match (paint_key, layer) {
                (_, BackgroundImageComputedValue::None) => {}
                // light-dark() 支内 none 的透明图像展开——无背景绘制（同 none）。
                (_, BackgroundImageComputedValue::TransparentImage) => {}
                // g46/R5596：url 层与 image-set 选中源共用同一 Url 发射体
                //（css-images-4 #image-set-notation）；选源失败 paint_key=None，
                // 落尾部防御臂同 none（g45 旧 no-op 刀位）。
                (Some(key), _) => {
                    // R2312：repeat 平铺 painting area（clip）/ space·round 适配 positioning area（origin）。
                    // R3927：img_ratio 传入——round 缩放一轴后另一轴按比例重推导
                    //（§3.4 round：尺寸调整后 tile 须保持固有比，029 案 52→60 后高 52→60）。
                    let (repeat_x, repeat_y, tile_w, tile_h) = resolve_repeat_params(
                        repeat,
                        origin_x,
                        origin_y,
                        origin_w,
                        origin_h,
                        clip_x,
                        clip_y,
                        clip_w,
                        clip_h,
                        positioned_x,
                        positioned_y,
                        sized_w,
                        sized_h,
                        img_ratio,
                        size_axis_is_auto(size, true),
                        size_axis_is_auto(size, false),
                    );

                    // R3908：background-clip: border-area（css-backgrounds-4 §2.1）——背景
                    // 仅绘制在边框环带。R4529（slice-2）：环带优先取逐层载荷（含 border-style
                    // 墨迹带——double 双带），回退调用方单环带参数（4 条带互不重叠，tile 逐带
                    // 求交集发射无双绘）。
                    let ring_strips = match layer_areas.and_then(|la| la.rings.get(layer_idx)) {
                        Some(r) => r.as_deref(),
                        None => border_area_ring.as_deref(),
                    };

                    // R4247（CSS §3.4）：space 轴 tile 本体不缩放——resolve_repeat_params
                    // 返回的 tile_w/h 是含间隙步距（eff），绘制尺寸须用 sized。按轴判
                    //（TwoValue(Repeat, Space) 等混合形式旧整值用 eff 绘制 → 间隙被吞）。
                    let axis_draw = |r: &BackgroundRepeatComputedValue, step: f32, sized: f32| {
                        if matches!(r, BackgroundRepeatComputedValue::Space) {
                            sized
                        } else {
                            step
                        }
                    };
                    let (draw_w, draw_h) = match repeat {
                        BackgroundRepeatComputedValue::TwoValue(rx, ry) => {
                            (axis_draw(rx, tile_w, sized_w), axis_draw(ry, tile_h, sized_h))
                        }
                        BackgroundRepeatComputedValue::Space => (sized_w, sized_h),
                        _ => (tile_w, tile_h),
                    };

                    let mut y = repeat_y.0;
                    while y < repeat_y.1 {
                        let mut x = repeat_x.0;
                        while x < repeat_x.1 {
                            let clipped = clip_tile_to_origin(x, y, draw_w, draw_h, clip_x, clip_y, clip_w, clip_h);
                            if let Some((cx, cy, cw, ch)) = clipped {
                                // R3760：cover/contain（及任一维溢出 painting area 的 tile）
                                // 不得把裁剪后矩形当 rect——ImagePrimitive 语义是 source
                                // 映射到整个 rect，裁剪后 rect 会把溢出图重缩放成 fill
                                //（cover 的 lime/aqua 边界被拉进可视区）。改为 rect = 完整
                                // tile 尺寸、clip = 与 painting area 交集（crop 不重缩放，
                                // 与 render_image 的 clip 语义一致）。tile 完全在区域内时
                                // clip=None（零行为变化，避免给所有平铺图元加裁剪开销）。
                                let overflows = x < clip_x
                                    || y < clip_y
                                    || x + draw_w > clip_x + clip_w
                                    || y + draw_h > clip_y + clip_h;
                                let prim_rect = Rect::new(x, y, draw_w, draw_h);
                                if let Some(strips) = ring_strips {
                                    // border-area：tile 按环带条带分别发射（各带独立 clip，
                                    // 交集为空跳过；角部 tile 同时入 top/bottom 与 left/right
                                    // 带——条带互不重叠故无双绘）。
                                    for strip in strips {
                                        if let Some(rc) = strip.intersection(&prim_rect)
                                            && rc.size.width > 0.0
                                            && rc.size.height > 0.0
                                        {
                                            self.primitives.add_image(ImagePrimitive {
                                                rect: prim_rect,
                                                image_key: ImageKey::new(key),
                                                clip: Some(rc),
                                                source: None,
                                                clip_radius: None,
                                            });
                                            // R5022/R5023：filter() 图像函数 url 源——滤镜
                                            // 紧随图像图元（draw_order 插入序只作用于已绘
                                            // 背景），阴影形状按本 tile 解码 alpha。
                                            if let Some(filters) = layer_filters {
                                                self.emit_image_layer_filter_with_source(
                                                    prim_rect,
                                                    filters,
                                                    Some(ImageKey::new(key)),
                                                );
                                            }
                                        }
                                    }
                                } else {
                                    let clip_rect = overflows.then(|| Rect::new(cx, cy, cw, ch));
                                    self.primitives.add_image(ImagePrimitive {
                                        rect: prim_rect,
                                        image_key: ImageKey::new(key),
                                        clip: clip_rect,
                                        source: None,
                                        clip_radius: None,
                                    });
                                    // R5022/R5023：filter() 图像函数 url 源（同上）。
                                    if let Some(filters) = layer_filters {
                                        self.emit_image_layer_filter_with_source(
                                            prim_rect,
                                            filters,
                                            Some(ImageKey::new(key)),
                                        );
                                    }
                                }
                            }
                            x += tile_w;
                        }
                        y += tile_h;
                    }
                }
                (_, BackgroundImageComputedValue::Gradient(gradient)) => {
                    let rect = Rect::new(positioned_x, positioned_y, sized_w, sized_h);
                    let font_size = zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None);
                    // R4083：按 background-repeat 平铺渐变（CSS Backgrounds §3.4）——每 tile
                    // 独立构建 GradientPrimitive（kind 坐标按该 tile rect 定义），与 Url 分支
                    // tile 循环同构。canvas 传播（positioning area = 根 padding box，painting
                    // area = 画布）必须平铺（渐变 tile 铺满画布——chromium oracle 实测）。
                    // 例外：background-clip:text 的 ZW 实现为 content-box 单 prim 近似（无
                    // glyph-mask 能力），平铺会放大近似副作用（clip-text-background-table-cell
                    // 的 tr 行 painting area 为全宽 quirk）→ 非 canvas 时保持单 prim。
                    let text_clip = style
                        .background_clip
                        .iter()
                        .any(|c| matches!(c, BackgroundClipComputedValue::Text));
                    let single_prim = text_clip && !canvas_propagation;
                    if single_prim {
                        if let Some(prim) =
                            gradient_to_primitive_with_font_size(gradient, &rect, &style.color, font_size as f32)
                        {
                            self.primitives.add_gradient(prim);
                            if let Some(filters) = layer_filters {
                                self.emit_image_layer_filter(rect, filters);
                            }
                        }
                    } else {
                        let paint_area = Rect::new(clip_x, clip_y, clip_w, clip_h);
                        let tiles = resolve_repeat_params(
                            repeat,
                            origin_x,
                            origin_y,
                            origin_w,
                            origin_h,
                            clip_x,
                            clip_y,
                            clip_w,
                            clip_h,
                            positioned_x,
                            positioned_y,
                            sized_w,
                            sized_h,
                            img_ratio,
                            size_axis_is_auto(size, true),
                            size_axis_is_auto(size, false),
                        );
                        let ((x0, x1), (y0, y1), step_w, step_h) = tiles;
                        // space：步距含间隙（eff），tile 本身不缩放——绘制尺寸用 sized（CSS §3.4
                        // space 只调间距不拉伸 tile；round/repeat 的 step 即 tile 尺寸）。
                        // R4247（CSS §3.4）：space 轴 tile 本体不缩放——step 含间隙（eff），
                        // 绘制尺寸用 sized。TwoValue 混合形式按轴判（旧整值判断漏
                        // TwoValue(Repeat, Space) 的 y 轴 → tile 画成 eff 高，间隙被吞）。
                        let axis_draw = |r: &BackgroundRepeatComputedValue, step: f32, sized: f32| {
                            if matches!(r, BackgroundRepeatComputedValue::Space) {
                                sized
                            } else {
                                step
                            }
                        };
                        let (draw_w, draw_h) = match repeat {
                            BackgroundRepeatComputedValue::TwoValue(rx, ry) => {
                                (axis_draw(rx, step_w, sized_w), axis_draw(ry, step_h, sized_h))
                            }
                            BackgroundRepeatComputedValue::Space => (sized_w, sized_h),
                            _ => (step_w, step_h),
                        };
                        // positioned 处的主 tile 优先发射（保持「首个 prim = positioned 主 tile」
                        // 的既有不变式——R1428/R3818 校准面按 g[0] 断言主 tile 位置）。
                        if rect.origin.x >= x0
                            && rect.origin.x < x1
                            && rect.origin.y >= y0
                            && rect.origin.y < y1
                            && let Some(mut prim) =
                                gradient_to_primitive_with_font_size(gradient, &rect, &style.color, font_size as f32)
                        {
                            // R5365：主 tile 同样裁进 painting area——local 定位区扩展后
                            // % 定位 tile 可越出元素盒（rtl-scroll 三窗案实证）；完全内含
                            // 时保持 clip=None = 既有 prim 形态 byte-identical。
                            if let Some(main_rc) = rect.intersection(&paint_area)
                                && main_rc != rect
                            {
                                prim.clip = Some(main_rc);
                            }
                            self.primitives.add_gradient(prim);
                            if let Some(filters) = layer_filters {
                                self.emit_image_layer_filter(rect, filters);
                            }
                        }
                        let mut y = y0;
                        while y < y1 {
                            let mut x = x0;
                            while x < x1 {
                                let tile_rect = Rect::new(x, y, draw_w, draw_h);
                                let is_main = tile_rect == rect;
                                if !is_main {
                                    let clipped = tile_rect.intersection(&paint_area);
                                    if let Some(rc) = clipped
                                        && rc.size.width > 0.0
                                        && rc.size.height > 0.0
                                        && let Some(mut prim) = gradient_to_primitive_with_font_size(
                                            gradient,
                                            &tile_rect,
                                            &style.color,
                                            font_size as f32,
                                        )
                                    {
                                        if is_main {
                                            prim.clip = None;
                                        } else {
                                            prim.clip = Some(rc);
                                        }
                                        self.primitives.add_gradient(prim);
                                        if let Some(filters) = layer_filters {
                                            // 裁剪 tile 滤镜 rect 取交集（tile 原矩形越出
                                            // painting area 的部分没有本 tile 像素可滤镜）。
                                            let fr = if is_main { tile_rect } else { rc };
                                            self.emit_image_layer_filter(fr, filters);
                                        }
                                    }
                                }
                                x += step_w;
                            }
                            y += step_h;
                        }
                    }
                }
                // loop 顶 inner() 已剥 filter() 壳（Filtered 不可达）＋image-set 选源
                // 失败——同按 none（g46/R5596 穷尽防御臂）。
                (None, _) => {}
            }
        }
    }

    /// R5204（CSS Text Decoration 4 #text-decoration-skip-spaces-property）：装饰线
    /// 两端裁剪量——行首/行尾空白（start/end/all）与行尾 letter-spacing（仅 all，
    /// 行级 advance 已按 char_count 计入尾随 ls）。词内空白不产缺口（spec `all`
    /// 全跳语义的子集，无驱动案 FIXME）。默认 none → (0,0) 早退零开销。
    pub(crate) fn decoration_skip_trims(
        &self,
        style: &ComputedStyle,
        text: &str,
        font_id: u32,
        font_size: f32,
        is_ahem: bool,
        letter_spacing_px: f32,
    ) -> (f32, f32) {
        let (trim_start, trim_end, all) = match style.text_decoration_skip_spaces {
            zero_css_parser::values::TextDecorationSkipSpacesValue::None => return (0.0, 0.0),
            zero_css_parser::values::TextDecorationSkipSpacesValue::All => (true, true, true),
            zero_css_parser::values::TextDecorationSkipSpacesValue::StartEnd { start, end } => (start, end, false),
        };
        let mut skip_start = 0.0;
        if trim_start {
            for c in text.chars().take_while(|c| c.is_whitespace()) {
                skip_start += self.measure_char_cached(font_id, c, font_size, is_ahem);
            }
        }
        let mut skip_end = 0.0;
        if trim_end {
            for c in text.chars().rev().take_while(|c| c.is_whitespace()) {
                skip_end += self.measure_char_cached(font_id, c, font_size, is_ahem);
            }
        }
        if all {
            skip_end += letter_spacing_px;
        }
        (skip_start, skip_end)
    }

    /// 绘制文本装饰线（underline / overline / line-through）。
    ///
    /// 支持自定义装饰颜色（CSS `text-decoration-color`）和装饰样式
    /// （solid/dotted/dashed/wavy/double）。直接从 ComputedStyle 读取样式信息。
    /// `skip_start/skip_end` 为 R5204 skip-spaces 两端裁剪（调用点按片段文本预计算）。
    /// `font_id` 供 `auto` 下划线位置/厚度读字体 `post` 表度量（R5300）。
    pub(crate) fn paint_text_decoration_from_style(
        &mut self,
        base_x: f32,
        baseline_y: f32,
        font_id: u32,
        font_size: f32,
        total_width: f32,
        text_color: Color,
        style: &ComputedStyle,
        skip_start: f32,
        skip_end: f32,
    ) {
        if total_width <= 0.0 {
            return;
        }

        // 多值组合支持（CSS Text Decoration §3）：`underline overline line-through`
        // 可任意组合，每条启用的装饰线独立绘制。无任何装饰线（含 obsolete blink）早退。
        if !style.text_decoration_line.has_any() {
            return;
        }

        // 装饰颜色：CurrentColor 使用文本颜色
        let color = if matches!(style.text_decoration_color, ColorValue::CurrentColor) {
            text_color
        } else {
            color_value_to_render(&style.text_decoration_color)
        };

        // R5300（css-text-decor-3 #text-decoration-width/#text-underline-position）：
        // 下划线 `auto` 位置/厚度取字体 `post` 表度量（chromium 同源；Liberation Serif
        // 0.06em/0.049em vs 旧启发式 0.15em/0.06em）。旧行为把线画在 descent 底缘
        //（0.15em = 本引擎 descent 比例），overflow:hidden 的收缩包络祖先
        //（text-decoration-subelements-002 ref）恰好整条裁掉装饰。表缺失回退旧启发式。
        // overline/line-through 位置无字体度量对应，维持启发式（厚度随 underline）。
        let underline_metric = crate::text_metrics::underline_metrics_for_paint(font_id);

        // R1402/R3565：text-decoration-thickness 显式长度覆盖默认厚度。
        // 长度按 device px 向下取整（chromium 行为，text-decoration-thickness-length-rounding：
        // 2.3px→2px）。auto/from-font 保留字体度量近似（font_size×0.06，min 1px）。
        let line_width = match style.text_decoration_thickness {
            zero_style_system::TextDecorationThicknessValue::Length(ref lv) => {
                let px = zero_style_system::resolve_length(lv, font_size as f64, Some(1280.0), Some(800.0));
                (px as f32).floor().max(1.0)
            }
            zero_style_system::TextDecorationThicknessValue::Auto => match underline_metric {
                Some((_, thick_em)) => (thick_em * font_size).max(1.0),
                None => (font_size * 0.06).max(1.0),
            },
        };

        // R1607：text-decoration-inset 在 inline 轴内缩/延伸装饰线两端。
        // start 内缩 inline-start（正值=向内，负值=向外延伸），end 内缩 inline-end。
        // em/rem 按 font_size 解析（driver test text-decoration-inset-005 用 em）。
        let inset_to_px = |lv: &LengthValue| match lv {
            LengthValue::Px(n) => *n as f32,
            LengthValue::Em(n) => *n as f32 * font_size,
            // ch/rem 等罕见单位未解析 → 视作 0（不影响默认渲染）
            _ => 0.0,
        };
        let inset_start = inset_to_px(&style.text_decoration_inset.start);
        let inset_end = inset_to_px(&style.text_decoration_inset.end);
        // R5204：skip-spaces 裁剪与 inset 同轴叠加（inset 先、skip 后，同向内缩）。
        let line_x = base_x + inset_start + skip_start;
        let line_w = total_width - inset_start - inset_end - skip_start - skip_end;
        if line_w <= 0.0 {
            return;
        }

        // R2522：text-underline-offset 下划线额外下沉（CSS Text Decoration 4 §2.5）。
        // auto = 0（保留既有 baseline+font_size×0.15 位置，字节不变）；正值=下沉、负值=上抬。
        // 仅 underline 受影响（overline/line-through 不受）。em/rem/% 按 font_size resolve
        // （% 相对 1em = font_size；driver test 002 用 px、percentage 用 %）。
        let underline_offset_px = match &style.text_underline_offset {
            zero_css_parser::values::TextUnderlineOffsetValue::Auto => 0.0,
            zero_css_parser::values::TextUnderlineOffsetValue::Length(lv) => match lv {
                LengthValue::Px(n) => *n as f32,
                LengthValue::Em(n) | LengthValue::Rem(n) => *n as f32 * font_size,
                LengthValue::Percentage(n) => *n as f32 / 100.0 * font_size,
                // ch/v* 罕见且须 viewport/字宽上下文 → 视作 0（与 inset_to_px 一致）。
                _ => 0.0,
            },
        };

        // 每条启用的装饰线在其 y 偏移绘制（单值时仅一条，与历史行为字节一致；
        // 多值时各线共享 color/width/inset，仅 y 偏移不同）。underline 偏移取
        // post 表度量（R5300，见上），表缺失回退 0.15em 启发式。
        let decor_style = &style.text_decoration_style;
        if style.text_decoration_line.underline {
            let underline_gap = underline_metric.map_or(0.15, |(offset_em, _)| offset_em);
            self.paint_decoration_line(
                line_x,
                baseline_y + underline_gap * font_size + underline_offset_px,
                line_w,
                line_width,
                color,
                decor_style,
            );
        }
        if style.text_decoration_line.overline {
            self.paint_decoration_line(line_x, baseline_y - font_size, line_w, line_width, color, decor_style);
        }
        if style.text_decoration_line.line_through {
            self.paint_decoration_line(
                line_x,
                baseline_y - font_size * 0.35,
                line_w,
                line_width,
                color,
                decor_style,
            );
        }
    }

    /// R5389（css-pseudo-4 §highlight-painting）：选区段 decoration 重涂——
    /// 选中部分 originating decoration 以 ::selection color 重绘（assert 语义
    /// 「decorations only recolor to ::selection color in the selected part」），
    /// 段外维持 originating text-decoration-color（由整条臂先行绘制）。线位置/
    /// 厚度公式与 [`Self::paint_text_decoration_from_style`] 同源（underline
    /// post 表度量 + R2522 offset、line-through −0.35em、overline −1em）；
    /// x 域取字形渲染序实测区间（glyph char_pos 域 ≡ 整条线域基座，天然处于
    /// inset/skip 之后）。仅 Solid 语义明确（fill 可分段）；其余线型维持整条
    /// 原色 FIXME。
    /// https://drafts.csswg.org/css-pseudo-4/#highlight-painting
    pub(crate) fn paint_text_decoration_from_style_span(
        &mut self,
        baseline_y: f32,
        font_id: u32,
        font_size: f32,
        span_x: f32,
        span_w: f32,
        color_override: Color,
        style: &ComputedStyle,
    ) {
        if span_w <= 0.0 || !style.text_decoration_line.has_any() {
            return;
        }
        // 仅 Solid 段语义明确（x 域内平铺 fill）；其余线型（wavy/dotted/dashed
        // 波形与点划按整条域展开相位）分段重绘会相位错位（highlight-painting-004
        // wavy 段 0.24%→1.14% 实证），维持整条原色 FIXME。
        if !matches!(style.text_decoration_style, TextDecorationStyleValue::Solid) {
            return;
        }
        let underline_metric = crate::text_metrics::underline_metrics_for_paint(font_id);
        let line_width = match style.text_decoration_thickness {
            zero_style_system::TextDecorationThicknessValue::Length(ref lv) => {
                let px = zero_style_system::resolve_length(lv, font_size as f64, Some(1280.0), Some(800.0));
                (px as f32).floor().max(1.0)
            }
            zero_style_system::TextDecorationThicknessValue::Auto => match underline_metric {
                Some((_, thick_em)) => (thick_em * font_size).max(1.0),
                None => (font_size * 0.06).max(1.0),
            },
        };
        let underline_offset_px = match &style.text_underline_offset {
            zero_css_parser::values::TextUnderlineOffsetValue::Auto => 0.0,
            zero_css_parser::values::TextUnderlineOffsetValue::Length(lv) => match lv {
                LengthValue::Px(n) => *n as f32,
                LengthValue::Em(n) | LengthValue::Rem(n) => *n as f32 * font_size,
                LengthValue::Percentage(n) => *n as f32 / 100.0 * font_size,
                _ => 0.0,
            },
        };
        let decor_style = &style.text_decoration_style;
        if style.text_decoration_line.underline {
            let underline_gap = underline_metric.map_or(0.15, |(offset_em, _)| offset_em);
            self.paint_decoration_line(
                span_x,
                baseline_y + underline_gap * font_size + underline_offset_px,
                span_w,
                line_width,
                color_override,
                decor_style,
            );
        }
        if style.text_decoration_line.overline {
            self.paint_decoration_line(
                span_x,
                baseline_y - font_size,
                span_w,
                line_width,
                color_override,
                decor_style,
            );
        }
        if style.text_decoration_line.line_through {
            self.paint_decoration_line(
                span_x,
                baseline_y - font_size * 0.35,
                span_w,
                line_width,
                color_override,
                decor_style,
            );
        }
    }

    /// 绘制文本装饰线的底层实现。
    ///
    /// 参数已预计算以避免过多参数。
    fn paint_decoration_line(
        &mut self,
        base_x: f32,
        y: f32,
        total_width: f32,
        line_width: f32,
        color: Color,
        decoration_style: &TextDecorationStyleValue,
    ) {
        match decoration_style {
            TextDecorationStyleValue::Solid => {
                self.primitives
                    .add_fill(Rect::new(base_x, y, total_width, line_width), color);
            }
            TextDecorationStyleValue::Dotted => {
                self.primitives.add_stroke(StrokePrimitive {
                    x1: base_x,
                    y1: y + line_width / 2.0,
                    x2: base_x + total_width,
                    y2: y + line_width / 2.0,
                    width: line_width,
                    color,
                    style: LineStyle::Dotted,
                    cap: LineCap::Round,
                });
            }
            TextDecorationStyleValue::Dashed => {
                self.primitives.add_stroke(StrokePrimitive {
                    x1: base_x,
                    y1: y + line_width / 2.0,
                    x2: base_x + total_width,
                    y2: y + line_width / 2.0,
                    width: line_width,
                    color,
                    style: LineStyle::Dashed,
                    cap: LineCap::Square,
                });
            }
            TextDecorationStyleValue::Double => {
                let gap = line_width * 2.0;
                self.primitives
                    .add_fill(Rect::new(base_x, y, total_width, line_width), color);
                self.primitives
                    .add_fill(Rect::new(base_x, y + gap + line_width, total_width, line_width), color);
            }
            TextDecorationStyleValue::Wavy => {
                // 波浪线：用交替偏移的小填充矩形近似正弦波
                let wave_len = (total_width / 4.0).max(8.0).min(line_width * 25.0);
                let amplitude = line_width * 2.0;
                let steps = ((total_width / wave_len * 8.0).ceil() as usize).max(4);
                let step_w = total_width / steps as f32;
                for i in 0..steps {
                    let sx = base_x + i as f32 * step_w;
                    // sin 近似：交替上下偏移
                    let dy = if i % 2 == 0 { -amplitude } else { amplitude };
                    self.primitives
                        .add_fill(Rect::new(sx, y + dy, step_w, line_width), color);
                }
            }
        }
    }

    /// 应用 CSS filter。
    pub(super) fn apply_filter(&mut self, box_node: &LayoutBox, abs_x: f32, abs_y: f32, style: &ComputedStyle) {
        // R2306：filter 多函数列表（CSS Filter Effects：<filter-function>+）。空 Vec = none。
        // render 侧 FilterPrimitive.filters: Vec<FilterKind> 已支持多函数顺序应用。
        // R4273：url() 引用项由 apply_svg_reference_filter 处理，不进 FilterKind 列表。
        let filters: Vec<_> = style.filter.iter().filter_map(filter_computed_to_kind).collect();
        if filters.is_empty() {
            return;
        }

        // R4293：filter region 外扩（css-filters §6：blur 的输出溢出元素边界——
        // region 须容纳 blur 半径；drop-shadow 容纳偏移+模糊。chromium 同语义：
        // 外溢晕开可见）。CPU 后处理按此 rect 裁剪模糊作用域，不外扩则外溢被裁。
        // （backdrop-filter 不外扩——§BackdropFilterProperty 语义裁剪到元素盒。）
        // **自身带 transform 的元素不外扩**：主帧后处理无隔离语义，外扩 region 会
        // 把邻近兄弟内容卷进模糊采样（preserve3d-and-filter-with-perspective 回归
        // 实证：perspective+rotateX 场景下污染可见）——transformed 元素的 blur(1px)
        // 级外溢远小于污染风险，保持紧 region。
        let outset_allowed = matches!(style.transform, zero_css_parser::values::TransformValue::None);
        let mut outset_x = 0.0f32;
        let mut outset_y = 0.0f32;
        if outset_allowed {
            for f in &filters {
                match f {
                    FilterKind::Blur(r) => {
                        outset_x = outset_x.max(*r);
                        outset_y = outset_y.max(*r);
                    }
                    FilterKind::DropShadow(dx, dy, blur, _) => {
                        outset_x = outset_x.max(blur + dx.abs());
                        outset_y = outset_y.max(blur + dy.abs());
                    }
                    _ => {}
                }
            }
        }
        let rect = Rect::new(
            abs_x - outset_x,
            abs_y - outset_y,
            box_node.width + 2.0 * outset_x,
            box_node.height + 2.0 * outset_y,
        );
        // 元素级 filter：DropShadow 由 painter ShadowPrimitive 轮廓近似承担（双绘防护，
        // CPU raster 面保持 no-op）——raster_drop_shadow_source=None。
        self.primitives.add_filter(FilterPrimitive {
            rect,
            filters,
            raster_drop_shadow_source: None,
            clip_polygon: None,
        });
    }

    /// R5021：filter() 图像函数（filter-effects-1 #FilterCSSImageValue）——滤镜图元
    /// 紧随其图像图元发射（同 rect）。draw_order 渲染按插入序应用 → 仅作用于已绘
    /// 背景像素，不影响其后绘制的内容/文本（元素级 `filter` 属性的语义分界：后者
    /// 滤镜整个元素含内容）。
    fn emit_image_layer_filter(&mut self, rect: Rect, filters: &[FilterComputedValue]) {
        self.emit_image_layer_filter_with_source(rect, filters, None);
    }

    /// 同上，url 源携带 (图像 key, 绘制 rect) 供 DropShadow 按解码数据 alpha 取形状。
    /// clip 裁剪面未传入（阴影形状按整 tile 采样——corpus 图像函数用例无裁剪，边缘
    /// 有裁剪时阴影形状或越界，FIXME 按需细化）。
    fn emit_image_layer_filter_with_source(
        &mut self,
        rect: Rect,
        filters: &[FilterComputedValue],
        source: Option<zero_render_foundation::image_cache::ImageKey>,
    ) {
        let kinds: Vec<_> = filters.iter().filter_map(filter_computed_to_kind).collect();
        if !kinds.is_empty() {
            // 图像函数 filter()：DropShadow 无 ShadowPrimitive 通道，走 CPU raster
            // 形状偏移上色（R5023）。源子矩形 = 整图（背景 tile 不切片）。
            self.primitives.add_filter(FilterPrimitive {
                rect,
                filters: kinds,
                raster_drop_shadow_source: source.map(|k| (k, rect, Rect::new(0.0, 0.0, 1.0, 1.0))),
                clip_polygon: None,
            });
        }
    }

    /// R4273（filter-effects-1 #typedef-filter-url）：CSS `filter: url(#id)` 引用
    /// SVG `<filter>` 元素——本函数实现**常量输出链**：恰一个原语子元素且输出与
    /// SourceGraphic 无关（feFlood；feColorMatrix type=matrix 全零输入系数 = 常量色
    /// 矩阵）。输出以填充图元覆盖 filter region（#FilterEffectsRegion：filterUnits
    /// objectBoundingBox 默认 x/y=-10% w/h=120%；userSpaceOnUse 字面 px，坐标锚定
    /// 引用元素盒原点——empty-element-with-filter-002/003 的 0×0 盒 + region
    /// (0,0,100,100) 产出 body-margin 偏移的绿块与 ref 对齐即此语义）。
    ///
    /// 引用不可解析（#not-found）= 无 filter（filter-invalid「Invalid filter draws
    /// unfiltered frame」）；可解析但链非常量（feMerge/feComposite/多原语组合）暂不
    /// 处理（SourceGraphic 隔离深域，本函数 no-op）。region 外溢不裁剪——filter
    /// region 本就是链的输出边界。
    pub(super) fn apply_svg_reference_filter(
        &mut self,
        doc: &Document,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
        styles: &HashMap<zero_dom::NodeId, ComputedStyle>,
        source_counts: &PrimitiveCounts,
    ) {
        let mut source_removed = false;
        for value in &style.filter {
            let FilterComputedValue::Url(reference) = value else {
                continue;
            };
            let id = reference.trim().trim_start_matches('#');
            if id.is_empty() {
                continue;
            }
            let Some(filter_node_id) = doc.get_element_by_id(id) else {
                continue;
            };
            let Some(region) = svg_filter_region(doc, filter_node_id, box_node, abs_x, abs_y, styles) else {
                continue;
            };
            let Some(color) = constant_filter_chain_color(doc, filter_node_id) else {
                continue;
            };
            // R5199（filter-effects-1 §11.4）：filter 输出替换元素渲染——region 外
            // 不再自绘源。首条成功链发射前修剪本盒已发射图元（背景/边框/自身文本
            // 及 defer 的 abspos 子，自 counts_before 快照起；流内子此时尚未绘制，
            // 其抑制归 isolate 机制域）。此前驱动案皆 hidden/空盒自绘本就为零，
            // 缺口由 filter-region-calc-001（region 半宽，div 右半红残留 2.08%）
            // 暴露。isolate 路径（门禁③）对常量链不收集——本分支是常量链唯一
            // 消费点，抑制面不与 paint_skip 重叠。
            if !source_removed {
                let p = &mut self.primitives;
                p.fills.truncate(source_counts.fills);
                p.rounded_rects.truncate(source_counts.rounded_rects);
                p.gradients.truncate(source_counts.gradients);
                p.shadows.truncate(source_counts.shadows);
                p.images.truncate(source_counts.images);
                p.glyphs.truncate(source_counts.glyphs);
                p.strokes.truncate(source_counts.strokes);
                source_removed = true;
            }
            // R5200（filter-effects-1 §11.6）：原语子区域裁剪——feFlood 显式
            // x/y/width/height 时输出限于子区域（CSS 引用路径 % 基准 = 参考盒）；
            // 缺省 = 整个 region（既有行为）。attr 不可解析 → 链不可用，跳过。
            let Some(fill) = svg_primitive_subregion(doc, filter_node_id, region, box_node, styles) else {
                continue;
            };
            self.primitives.add_fill(fill, color);
        }
    }

    /// R3851：`filter: drop-shadow()` 投影发射（Filter Effects §5.3）。
    ///
    /// drop-shadow = 源 alpha 轮廓 offset 平移 + blur 模糊 + flood-color 着色，合成在源之下。
    /// CPU 侧在元素自身图元之前发射 ShadowPrimitive（轮廓近似 = border-box 矩形），复用
    /// box-shadow 的三遍 box-blur 渲染器（cpu/shadow.rs render_shadow）——阴影绘制在前、
    /// 元素背景绘制在后覆盖交叠区，正是「合成在源之下」。filter 列表中的 DropShadow 项在
    /// CPU apply_filter 为 no-op（注释保留），无二次绘制。currentColor 按元素 color 解析
    ///（≡ paint_box_shadow 的 R-series currentColor 处理）。
    pub(super) fn paint_drop_shadow(&mut self, box_node: &LayoutBox, abs_x: f32, abs_y: f32, style: &ComputedStyle) {
        for filter in &style.filter {
            let FilterComputedValue::DropShadow(dx, dy, blur, color) = filter else {
                continue;
            };
            let shadow_color = if matches!(color, ColorValue::CurrentColor) {
                color_value_to_render(&style.color)
            } else {
                color_value_to_render(color)
            };
            let rect = Rect::new(abs_x, abs_y, box_node.width, box_node.height);
            self.primitives.add_shadow(ShadowPrimitive {
                rect,
                color: shadow_color,
                offset_x: *dx,
                offset_y: *dy,
                blur_radius: *blur,
                spread_radius: 0.0,
                inset: false,
                clip: None,
                clip_out: None,
            });
        }
    }

    /// 应用 CSS backdrop-filter（对元素背后内容应用滤镜）。
    ///
    /// backdrop-filter 在元素自身内容绘制之前应用，影响该元素区域内的所有已绘制内容。
    pub(super) fn apply_backdrop_filter(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
    ) {
        // css-filters-2 #BackdropFilterProperty：filtered backdrop 与元素内容同入
        // 该元素的 group 渲染，元素 opacity 后乘——opacity:0 时输出全不可见。
        // FilterPrimitive 是区域级操作、无 alpha 权重通道，opacity 衰减链
        // （apply_opacity_to_new_primitives）不覆盖 filter 图元——先于发射跳过，
        // 否则 opacity:0 元素仍以全 alpha 渲染 invert 输出（backdrop-filter-
        // basic-opacity 案像素账：品红/黑 100×100 区域 2.08% 全页差实证）。
        // 0<op<1 的输出 alpha 加权须 FilterPrimitive 全语义扩展（输出乘 opacity），
        // FIXME 挂账；现状 (0,1) 维持全 alpha 不回退（backdrop-root-opacity 案
        // 主死因为 backdrop-root 隔离，非本通道）。
        if style.opacity <= 0.0 {
            return;
        }
        // R2306：backdrop-filter 多函数列表（同 filter）。空 Vec = none。
        let filters: Vec<_> = style
            .backdrop_filter
            .iter()
            .filter_map(filter_computed_to_kind)
            .collect();
        if filters.is_empty() {
            return;
        }

        // R4296：inline 非原子盒的垂直 padding/border 渲染于行盒之外（CSS2 §10.8.1
        // 布局不入行盒高，绘制须外延）——backdrop-filter 区域 = border-box。
        // R4297：外延量改缺失量口径（box 字段差值，防 taffy 已含 border 双计）。
        // default-off（见 inline_bleed_enabled 字段文档）。
        let (bleed_top, bleed_bottom) = if self.inline_bleed_enabled {
            super::super::helpers::inline_box_vertical_bleed(style, box_node)
        } else {
            (0.0, 0.0)
        };
        let rect = Rect::new(
            abs_x,
            abs_y - bleed_top,
            box_node.width,
            box_node.height + bleed_top + bleed_bottom,
        );
        // 元素级 filter：DropShadow 由 painter ShadowPrimitive 近似承担（同 apply_filter
        // 主路径，双绘防护）——raster_drop_shadow_source=None。
        // R5183/R5339：滤区跟随形角轮廓（css-filters-2 #BackdropFilter，滤镜区按
        // border box 形状裁剪）——shaped 形角优先，plain 圆角回退，无半径矩形
        //（`backdrop_filter_clip_polygon` 单语义源）。
        let clip_polygon =
            super::super::helpers::backdrop_filter_clip_polygon(style, abs_x, abs_y, box_node.width, box_node.height);
        self.primitives.add_filter(FilterPrimitive {
            rect,
            filters,
            raster_drop_shadow_source: None,
            clip_polygon,
        });
    }

    /// 应用 CSS mix-blend-mode（CSS Compositing-1 §3.1：作用域包裹 `[draw_before..]`，
    /// 使元素及其整个子树绘制到独立离屏层后再与背景混合）。
    pub(super) fn apply_blend_mode(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
        draw_before: usize,
    ) {
        let mode = match style.mix_blend_mode {
            MixBlendModeComputedValue::Normal => return,
            MixBlendModeComputedValue::Multiply => BlendMode::Multiply,
            MixBlendModeComputedValue::Screen => BlendMode::Screen,
            MixBlendModeComputedValue::Overlay => BlendMode::Overlay,
            MixBlendModeComputedValue::Darken => BlendMode::Darken,
            MixBlendModeComputedValue::Lighten => BlendMode::Lighten,
            MixBlendModeComputedValue::ColorDodge => BlendMode::ColorDodge,
            MixBlendModeComputedValue::ColorBurn => BlendMode::ColorBurn,
            MixBlendModeComputedValue::HardLight => BlendMode::HardLight,
            MixBlendModeComputedValue::SoftLight => BlendMode::SoftLight,
            MixBlendModeComputedValue::Difference => BlendMode::Difference,
            MixBlendModeComputedValue::Exclusion => BlendMode::Exclusion,
            MixBlendModeComputedValue::Hue => BlendMode::Hue,
            MixBlendModeComputedValue::Saturation => BlendMode::Saturation,
            MixBlendModeComputedValue::Color => BlendMode::Color,
            MixBlendModeComputedValue::Luminosity => BlendMode::Luminosity,
        };
        let rect = Rect::new(abs_x, abs_y, box_node.width, box_node.height);
        self.primitives
            .wrap_blend_mode(BlendModePrimitive { rect, mode }, draw_before);
        let pos = draw_before as u32;
        for scope in &mut self.animation_scopes {
            if scope.draw_begin >= pos {
                scope.draw_begin += 1;
                scope.draw_end += 1;
            }
        }
    }

    /// 绘制 resize 手柄指示器。
    pub(super) fn paint_resize_handle(&mut self, box_node: &LayoutBox, abs_x: f32, abs_y: f32, style: &ComputedStyle) {
        let handle_size = 8.0;
        let corner_x = abs_x + box_node.width - handle_size;
        let corner_y = abs_y + box_node.height - handle_size;

        let color = Color {
            r: 128,
            g: 128,
            b: 128,
            a: 180,
        };

        match style.resize {
            ResizeValue::None => {}
            ResizeValue::Both | ResizeValue::Block => {
                for i in 0..3 {
                    let offset = 2.0 + i as f32 * 2.5;
                    self.primitives.add_stroke(StrokePrimitive {
                        x1: corner_x + handle_size,
                        y1: corner_y + offset,
                        x2: corner_x + offset,
                        y2: corner_y + handle_size,
                        width: 1.0,
                        color,
                        style: LineStyle::Solid,
                        cap: LineCap::Butt,
                    });
                }
            }
            ResizeValue::Horizontal | ResizeValue::Inline => {
                for i in 0..2 {
                    let y = corner_y + 2.0 + i as f32 * 3.0;
                    self.primitives.add_stroke(StrokePrimitive {
                        x1: corner_x + 2.0,
                        y1: y,
                        x2: corner_x + handle_size,
                        y2: y,
                        width: 1.0,
                        color,
                        style: LineStyle::Solid,
                        cap: LineCap::Butt,
                    });
                }
            }
            ResizeValue::Vertical => {
                for i in 0..2 {
                    let x = corner_x + 2.0 + i as f32 * 3.0;
                    self.primitives.add_stroke(StrokePrimitive {
                        x1: x,
                        y1: corner_y + 2.0,
                        x2: x,
                        y2: corner_y + handle_size,
                        width: 1.0,
                        color,
                        style: LineStyle::Solid,
                        cap: LineCap::Butt,
                    });
                }
            }
        }
    }

    /// 绘制 CSS accent-color 指示器。
    ///
    /// accent-color 影响表单控件（checkbox/radio/range 等）的主题颜色。
    /// 渲染为元素右下角的 6×6 色块指示器，标识该元素的 accent-color 值。
    pub(super) fn paint_accent_color_indicator(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
    ) {
        let color = match &style.accent_color {
            AccentColorComputedValue::Auto => return,
            AccentColorComputedValue::Color(c) => color_value_to_render(c),
        };

        let indicator_size = 6.0;
        let ix = abs_x + box_node.width - indicator_size - 2.0;
        let iy = abs_y + 2.0;
        self.primitives
            .add_fill(Rect::new(ix, iy, indicator_size, indicator_size), color);
    }

    /// 绘制 CSS caret-color 指示器。
    ///
    /// caret-color 影响文本插入光标（caret）的颜色。
    /// 渲染为元素左侧边缘的竖线指示器，标识该元素的 caret-color 值。
    pub(super) fn paint_caret_color_indicator(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
    ) {
        let color = match &style.caret_color {
            CaretColorComputedValue::Auto => return,
            // 两值形式取第一值（caret 本体色，css-ui-4 §5.2.2）。
            CaretColorComputedValue::TwoValue(first, _) => match first.as_ref() {
                CaretColorComputedValue::Color(c) => color_value_to_render(c),
                CaretColorComputedValue::Auto | CaretColorComputedValue::TwoValue(..) => return,
            },
            CaretColorComputedValue::Color(c) => color_value_to_render(c),
        };

        let caret_height = (box_node.height * 0.6).clamp(8.0, 16.0);
        let caret_width = 2.0;
        let cx = abs_x + box_node.border_left + 2.0;
        let cy = abs_y + (box_node.height - caret_height) / 2.0;
        self.primitives
            .add_fill(Rect::new(cx, cy, caret_width, caret_height), color);
    }

    /// 绘制 CSS scrollbar-width 指示器。
    ///
    /// scrollbar-width 控制滚动条宽度（auto/thin/none）。
    /// 渲染为元素右侧边缘的竖条指示器。
    pub(super) fn paint_scrollbar_indicator(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
    ) {
        // 仅在有 overflow 时显示滚动条指示器
        if box_node.overflow_x == zero_layout_engine::OverflowClip::Visible
            && box_node.overflow_y == zero_layout_engine::OverflowClip::Visible
        {
            return;
        }

        let (bar_width, bar_alpha) = match style.scrollbar_width {
            ScrollbarWidthComputedValue::Auto => (10.0, 60u8),
            ScrollbarWidthComputedValue::Thin => (6.0, 50u8),
            ScrollbarWidthComputedValue::None => return,
        };

        let track_x = abs_x + box_node.width - bar_width;
        let track_y = abs_y;
        let track_h = box_node.height;

        // 滚动条轨道背景
        let track_color = Color {
            r: 240,
            g: 240,
            b: 240,
            a: bar_alpha,
        };
        self.primitives
            .add_fill(Rect::new(track_x, track_y, bar_width, track_h), track_color);

        // 滚动条拇指（固定比例，简化实现）
        let thumb_margin = 1.0;
        let thumb_h = (track_h * 0.3).max(20.0).min(track_h - 2.0);
        let thumb_color = Color {
            r: 180,
            g: 180,
            b: 180,
            a: (bar_alpha as f32 * 1.5).min(255.0) as u8,
        };
        self.primitives.add_fill(
            Rect::new(
                track_x + thumb_margin,
                track_y + thumb_margin,
                bar_width - 2.0 * thumb_margin,
                thumb_h,
            ),
            thumb_color,
        );
    }

    /// 绘制 CSS appearance 指示器。
    ///
    /// appearance 控制元素是否使用平台原生样式。
    /// 当 appearance 不是 none 时，在元素内绘制简化原生控件外观。
    pub(super) fn paint_appearance(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
        doc: Option<&Document>,
    ) {
        // R5304（CSS UI 4 §appearance-switching）：绘制侧先解析 used 值——auto 解析为
        // 元素原生 widget（appearance-auto-ref 类页面：作者 auto 覆盖 UA sheet 的
        // radio/checkbox/button 后仍原生绘制）；其余值原样。
        let appearance = super::effective_appearance(style, box_node, doc);
        match appearance {
            // R4249（CSS UI 4 §appearance-switching + chromium 兼容行为）：meter/
            // progress-bar/listbox/menulist 是兼容别名——对适配元素 = 原生外观（auto），
            // 对其他元素亦按原生处理（webkit-appearance-meter-001 断言与 auto ref 像素
            // 一致）。这些变体无独立绘制消费者，按 auto 早退。
            AppearanceComputedValue::None
            | AppearanceComputedValue::Auto
            | AppearanceComputedValue::Meter
            | AppearanceComputedValue::ProgressBar
            | AppearanceComputedValue::Listbox
            | AppearanceComputedValue::Menulist => return,
            _ => {}
        }

        // 使用 accent-color 或默认蓝色
        // Chrome 真值（2026-08-31 GUI Chrome 151 双探针 + generic-page parity 5 步）：焦点态
        // 不改变 checkbox/radio 的 accent 填充色（焦点指示是外圈 ring，非填色调暗）——
        // 旧实现按 ×18/25 调暗聚焦控件填充，与 Chrome 不一致（R3877）。
        let accent = match &style.accent_color {
            AccentColorComputedValue::Auto => Color {
                r: 0,
                g: 117,
                b: 255,
                a: 255,
            },
            AccentColorComputedValue::Color(c) => color_value_to_render(c),
        };

        let cx = abs_x + box_node.border_left;
        let cy = abs_y + box_node.border_top;
        let cw = box_node.content_width;
        let ch = box_node.content_height;

        match appearance {
            AppearanceComputedValue::Checkbox | AppearanceComputedValue::Radio => {
                let size = ch.min(cw).clamp(8.0, 16.0);
                let ox = cx + (cw - size) / 2.0;
                let oy = cy + (ch - size) / 2.0;
                let checked = box_node
                    .node_id
                    .is_some_and(|id| doc.is_some_and(|doc| doc.get_attribute(id, "checked").is_some()));
                let border_color = Color {
                    r: 118,
                    g: 118,
                    b: 118,
                    a: 255,
                };
                let is_radio = matches!(appearance, AppearanceComputedValue::Radio);
                let oy = if is_radio { oy } else { oy.floor() };
                if is_radio {
                    self.paint_native_radio(ox, oy, size, checked, accent, border_color);
                } else if checked {
                    self.primitives.add_fill(Rect::new(ox, oy, size, size), accent);
                    self.primitives
                        .add_fill(Rect::new(ox + 1.0, oy + 1.0, size - 2.0, size - 2.0), accent);
                } else {
                    self.primitives
                        .add_fill(Rect::new(ox + 2.0, oy, size - 4.0, 1.0), border_color);
                    self.primitives
                        .add_fill(Rect::new(ox + 1.0, oy + 1.0, size - 2.0, 1.0), border_color);
                    self.primitives
                        .add_fill(Rect::new(ox, oy + 2.0, size, size - 4.0), border_color);
                    self.primitives
                        .add_fill(Rect::new(ox + 1.0, oy + size - 2.0, size - 2.0, 1.0), border_color);
                    self.primitives
                        .add_fill(Rect::new(ox + 2.0, oy + size - 1.0, size - 4.0, 1.0), border_color);
                    self.primitives
                        .add_fill(Rect::new(ox + 2.0, oy + 1.0, size - 4.0, 1.0), Color::WHITE);
                    self.primitives
                        .add_fill(Rect::new(ox + 1.0, oy + 2.0, size - 2.0, size - 4.0), Color::WHITE);
                    self.primitives
                        .add_fill(Rect::new(ox + 2.0, oy + size - 2.0, size - 4.0, 1.0), Color::WHITE);
                    let corner = Color {
                        r: 179,
                        g: 179,
                        b: 179,
                        a: 255,
                    };
                    for (x, y) in [
                        (ox + 1.0, oy + 1.0),
                        (ox + size - 2.0, oy + 1.0),
                        (ox + 1.0, oy + size - 2.0),
                        (ox + size - 2.0, oy + size - 2.0),
                    ] {
                        self.primitives.add_fill(Rect::new(x, y, 1.0, 1.0), corner);
                    }
                }
                if checked && !is_radio {
                    self.primitives.add_stroke(StrokePrimitive {
                        x1: ox + size * 0.25,
                        y1: oy + size * 0.52,
                        x2: ox + size * 0.45,
                        y2: oy + size * 0.72,
                        width: 1.8,
                        color: Color::WHITE,
                        style: LineStyle::Solid,
                        cap: LineCap::Round,
                    });
                    self.primitives.add_stroke(StrokePrimitive {
                        x1: ox + size * 0.45,
                        y1: oy + size * 0.72,
                        x2: ox + size * 0.78,
                        y2: oy + size * 0.30,
                        width: 1.8,
                        color: Color::WHITE,
                        style: LineStyle::Solid,
                        cap: LineCap::Round,
                    });
                }
            }
            AppearanceComputedValue::Button
            | AppearanceComputedValue::PushButton
            | AppearanceComputedValue::SquareButton => {}
            // R5304：Textfield/Textarea/其余 legacy 值（Searchfield/SliderHorizontal/
            // MenulistButton 等）ZW 无独立 widget chrome——按普通盒渲染（css-ui-4 兼容
            // 别名：非适配元素 = 元素自身原生外观，ZW 原生外观即 UA 样式素盒）。原
            // Textfield/Textarea 臂的白底+#787878 边框覆盖 UA 样式成双边框、catchall 灰色
            // 指示器 rgba(230,230,230,200) 在裸 input（computed auto，R5304 起进入本函数）
            // 上成片扰动 corpus，均删。
            _ => {}
        }
    }

    /// 绘制 CSS scrollbar-gutter 指示器。
    ///
    /// scrollbar-gutter 控制是否为滚动条预留空间。
    /// - auto: 默认行为，不预留额外空间
    /// - stable: 始终预留滚动条空间（即使内容不溢出）
    /// - stable both-edges: 两侧都预留空间
    pub(super) fn paint_scrollbar_gutter(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
    ) {
        let gutter_width = match style.scrollbar_gutter {
            ScrollbarGutterComputedValue::Auto => return,
            ScrollbarGutterComputedValue::Stable | ScrollbarGutterComputedValue::StableBothEdges => {
                // 使用与 scrollbar-width auto 相同的宽度
                match style.scrollbar_width {
                    ScrollbarWidthComputedValue::None => return,
                    ScrollbarWidthComputedValue::Auto => 10.0,
                    ScrollbarWidthComputedValue::Thin => 6.0,
                }
            }
        };

        let gutter_color = Color {
            r: 245,
            g: 245,
            b: 245,
            a: 120,
        };

        // 右侧 gutter
        let gx = abs_x + box_node.width - gutter_width;
        self.primitives
            .add_fill(Rect::new(gx, abs_y, gutter_width, box_node.height), gutter_color);

        // both-edges: 左侧也预留
        if matches!(style.scrollbar_gutter, ScrollbarGutterComputedValue::StableBothEdges) {
            self.primitives
                .add_fill(Rect::new(abs_x, abs_y, gutter_width, box_node.height), gutter_color);
        }
    }

    /// 绘制 CSS background-attachment: fixed 指示器。
    ///
    /// background-attachment: fixed 时，背景不随内容滚动。
    /// 渲染为元素左上角的锁定图标指示器（小方块+角标）。
    pub(super) fn paint_background_attachment_indicator(
        &mut self,
        _box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
    ) {
        if !style
            .background_attachment
            .iter()
            .any(|a| matches!(a, BackgroundAttachmentComputedValue::Fixed))
        {
            return;
        }

        // 固定背景指示器：左上角 8×8 锁定图钉
        let pin_size = 3.0;
        let pin_color = Color {
            r: 100,
            g: 100,
            b: 200,
            a: 180,
        };
        // 图钉头部（圆）
        self.primitives
            .add_fill(Rect::new(abs_x + 2.0, abs_y + 2.0, pin_size, pin_size), pin_color);
        // 图钉针脚
        self.primitives
            .add_fill(Rect::new(abs_x + 2.0, abs_y + 2.0 + pin_size, 1.0, 3.0), pin_color);
    }

    /// 绘制 CSS hyphens 指示器。
    ///
    /// hyphens: auto 时，在文本换行处可能显示连字符。
    /// 渲染为元素底部的小横线指示器。
    pub(super) fn paint_hyphens_indicator(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
    ) {
        if !matches!(style.hyphens, HyphensComputedValue::Auto) {
            return;
        }

        // hyphens: auto 指示器 — 元素底部中央的短横线
        let line_width = 8.0;
        let line_x = abs_x + (box_node.width - line_width) / 2.0;
        let line_y = abs_y + box_node.height - 4.0;
        let hyphen_color = Color {
            r: 150,
            g: 150,
            b: 150,
            a: 160,
        };
        self.primitives
            .add_fill(Rect::new(line_x, line_y, line_width, 1.0), hyphen_color);
    }

    /// 应用 CSS text-wrap 到 InlineFormattingContext 配置。
    ///
    /// 返回 (no_wrap_override, description) — 如果 text-wrap 要求禁止换行，
    /// 返回 Some(true)；否则返回 None（不覆盖 white-space 的换行设置）。
    pub(crate) fn resolve_text_wrap(style: &ComputedStyle) -> Option<bool> {
        match style.text_wrap {
            TextWrapComputedValue::Wrap
            | TextWrapComputedValue::Balance
            | TextWrapComputedValue::Pretty
            | TextWrapComputedValue::Stable => None,
            TextWrapComputedValue::Nowrap => Some(true),
        }
    }

    /// 应用 CSS line-clamp：限制可见行数并在截断处添加省略号。
    ///
    /// 返回最大允许行数，None 表示不限制。
    pub(crate) fn resolve_line_clamp(style: &ComputedStyle) -> Option<u32> {
        match style.line_clamp {
            LineClampComputedValue::None => None,
            LineClampComputedValue::Count(n) => Some(n),
            // R3766：auto 的行数截断在 layout 期完成（块尺寸约束 → floor(约束/lh)），
            // paint 层无行数语义（省略号 block-ellipsis 留 slice 2）。
            LineClampComputedValue::Auto => None,
        }
    }

    /// 应用 CSS mask-image 蒙版效果。
    ///
    /// 对元素及其子元素产生的图元应用蒙版裁剪：
    /// - 渐变蒙版：裁剪到渐变区域，并应用渐变式 alpha 衰减
    /// - URL 蒙版：暂不支持（需要图像加载基础设施）
    pub(super) fn apply_mask_image(
        &mut self,
        box_node: &LayoutBox,
        abs_x: f32,
        abs_y: f32,
        style: &ComputedStyle,
        counts_before: &PrimitiveCounts,
    ) {
        let mask_rect = Rect::new(abs_x, abs_y, box_node.width, box_node.height);

        for layer in &style.mask_image {
            // R5021：mask-image 的 filter() 图像函数——mask 蒙版面暂按内层图像施加，
            // 滤镜不生效（FIXME: mask 像素面滤镜，corpus 未涉及；mask 渲染与背景
            // 不同面，蒙版 clip 生成时机不宜插 FilterPrimitive）。
            let layer = layer.inner();
            match layer {
                BackgroundImageComputedValue::Gradient(gradient) => {
                    let font_size = zero_style_system::computed::resolve_length(&style.font_size, 16.0, None, None);
                    if let Some(gradient_prim) = super::super::helpers::gradient_to_primitive_with_font_size(
                        gradient,
                        &mask_rect,
                        &style.color,
                        font_size as f32,
                    ) {
                        // 渐变蒙版：将元素裁剪到渐变边界矩形
                        super::super::helpers::clip_all_primitives_to_rect(
                            &mut self.primitives,
                            counts_before,
                            &gradient_prim.rect,
                        );

                        // 对蒙版区域内的图元应用渐变式 alpha 衰减
                        let alpha_factor = compute_gradient_mask_alpha(&gradient_prim);
                        if alpha_factor < 1.0 {
                            super::super::helpers::apply_opacity_to_new_primitives(
                                &mut self.primitives,
                                counts_before,
                                alpha_factor as f32,
                            );
                        }
                    }
                }
                BackgroundImageComputedValue::Url(_)
                // css-values-5 带修饰符 url：蒙版同 Url 未实现面。
                | BackgroundImageComputedValue::UrlWithModifiers(_, _) => {
                    // URL 蒙版需要图像加载基础设施，暂不实现
                }
                BackgroundImageComputedValue::None => {}
                // light-dark() 支内 none 的透明图像展开——无蒙版（同 none）。
                BackgroundImageComputedValue::TransparentImage => {}
                // g45：image-set() 蒙版未实现（FIXME: 选源蒙版刀）。
                BackgroundImageComputedValue::ImageSet(_) => {}
                // cross-fade() 蒙版未实现（css-images-4 §cross-fade-function 像素
                // 混合面——FIXME: 混合蒙版刀，语料未涉及）。
                BackgroundImageComputedValue::CrossFade { .. } => {}
                // loop 顶 inner() 已剥 filter() 壳——静态穷尽防御臂（运行时不可达）。
                BackgroundImageComputedValue::Filtered { .. } => {}
            }
        }
    }

    fn paint_native_radio(&mut self, x: f32, y: f32, size: f32, checked: bool, accent: Color, border: Color) {
        // https://html.spec.whatwg.org/multipage/rendering.html#widgets
        // Native radios are an antialiased ring plus a checked center dot. The CPU
        // rounded-rect primitive is binary, so rasterize coverage at device-pixel
        // granularity to preserve the native 13px control's edge shades.
        let pixels = size.round().max(1.0) as usize;
        if pixels == 13 {
            let samples = if checked {
                &NATIVE_RADIO_CHECKED
            } else {
                &NATIVE_RADIO_UNCHECKED
            };
            let denominator = if checked { 255.0 } else { 137.0 };
            let color = if checked { accent } else { border };
            for (index, sample) in samples.iter().enumerate() {
                let coverage = (255.0 - f32::from(*sample)) / denominator;
                if coverage <= 0.0 {
                    continue;
                }
                self.primitives.add_fill(
                    Rect::new(
                        x.ceil() + (index % 13) as f32,
                        y.floor() + (index / 13) as f32,
                        1.0,
                        1.0,
                    ),
                    Color {
                        a: (color.a as f32 * coverage.clamp(0.0, 1.0)).round() as u8,
                        ..color
                    },
                );
            }
            return;
        }

        let x = x.floor();
        let y = y.floor();
        let center = size / 2.0;
        let outer_radius = center - 0.25;
        let inner_radius = outer_radius - 0.70;
        let dot_radius = size * 0.30;
        let color = if checked { accent } else { border };

        for row in 0..pixels {
            for col in 0..pixels {
                let dx = col as f32 + 0.5 - center;
                let dy = row as f32 + 0.5 - center;
                let distance = dx.hypot(dy);
                let outer = (outer_radius + 0.5 - distance).clamp(0.0, 1.0);
                let inner = smooth_circle_coverage(inner_radius, distance);
                let ring = outer * (1.0 - inner);
                let dot = if checked {
                    smooth_circle_coverage(dot_radius, distance)
                } else {
                    0.0
                };
                let coverage = ring.max(dot);
                if coverage <= 0.0 {
                    continue;
                }
                self.primitives.add_fill(
                    Rect::new(x + col as f32, y + row as f32, 1.0, 1.0),
                    Color {
                        a: ((color.a as f32 * coverage).round() as u8),
                        ..color
                    },
                );
            }
        }
    }
}

#[rustfmt::skip]
const NATIVE_RADIO_CHECKED: [u8; 169] = [
    255,255,255,231,107, 48, 65, 48,110,233,255,255,255,
    255,255,175, 24,170,207,255,207,170, 22,179,255,255,
    255,175, 82,255,228,164,135,164,229,255, 80,178,255,
    231, 24,255,165,  9,  0,  0,  0, 10,168,255, 20,235,
    108,170,236, 13,  0,  0,  0,  0,  0, 21,242,167,112,
     48,207,191,  0,  0,  0,  0,  0,  0,  0,191,205, 50,
     65,255,151,  0,  0,  0,  0,  0,  0,  0,159,255, 65,
     48,207,191,  0,  0,  0,  0,  0,  0,  0,191,205, 50,
    111,170,236, 14,  0,  0,  0,  0,  0, 20,242,167,112,
    233, 22,255,164, 10,  0,  0,  0,  9,169,255, 18,237,
    255,179, 80,255,227,164,135,164,229,255, 79,182,255,
    255,255,178, 20,167,205,255,205,167, 18,182,255,255,
    255,255,255,235,112, 50, 65, 50,113,237,255,255,255,
];

#[rustfmt::skip]
const NATIVE_RADIO_UNCHECKED: [u8; 169] = [
    255,255,255,242,175,143,153,143,177,243,255,255,255,
    255,255,212,130,210,229,255,229,208,129,214,255,255,
    255,212,161,255,255,255,255,255,255,255,162,213,255,
    242,130,255,255,255,255,255,255,255,255,255,128,244,
    175,210,255,255,255,255,255,255,255,255,255,207,179,
    143,229,255,255,255,255,255,255,255,255,255,228,144,
    153,255,255,255,255,255,255,255,255,255,255,255,153,
    143,229,255,255,255,255,255,255,255,255,255,228,144,
    178,208,255,255,255,255,255,255,255,255,255,207,178,
    243,129,255,255,255,255,255,255,255,255,255,127,245,
    255,214,162,255,255,255,255,255,255,255,160,216,255,
    255,255,213,128,207,228,255,228,207,127,216,255,255,
    255,255,255,244,179,144,153,144,179,245,255,255,255,
];

fn smooth_circle_coverage(radius: f32, distance: f32) -> f32 {
    let coverage = (radius + 0.5 - distance).clamp(0.0, 1.0);
    coverage * coverage * (3.0 - 2.0 * coverage)
}

/// 将 ComputedStyle 中的 filter 值转换为渲染层 FilterKind。
pub(super) fn filter_computed_to_kind(value: &FilterComputedValue) -> Option<FilterKind> {
    match value {
        FilterComputedValue::None => Some(FilterKind::Blur(0.0)),
        FilterComputedValue::Blur(px) => Some(FilterKind::Blur(*px)),
        FilterComputedValue::Brightness(n) => Some(FilterKind::Brightness(*n)),
        FilterComputedValue::Contrast(n) => Some(FilterKind::Contrast(*n)),
        FilterComputedValue::Grayscale(n) => Some(FilterKind::Grayscale(*n)),
        FilterComputedValue::HueRotate(deg) => Some(FilterKind::HueRotate(*deg)),
        FilterComputedValue::Invert(n) => Some(FilterKind::Invert(*n)),
        FilterComputedValue::Opacity(n) => Some(FilterKind::Opacity(*n)),
        FilterComputedValue::Saturate(n) => Some(FilterKind::Saturate(*n)),
        FilterComputedValue::Sepia(n) => Some(FilterKind::Sepia(*n)),
        FilterComputedValue::DropShadow(x, y, blur, color) => Some(FilterKind::DropShadow(
            *x,
            *y,
            *blur,
            super::super::color::color_value_to_render(color),
        )),
        // R4273：url() 引用不走 FilterKind 后处理（需按引用解析 SVG <filter>），
        // 由 apply_svg_reference_filter 单独发射。
        FilterComputedValue::Url(_) => None,
    }
}

/// R4273：SVG `<filter>` 元素的 filter region（filter-effects-1 #FilterEffectsRegion）。
/// filterUnits 缺省 objectBoundingBox（SVG1.1 §15.3）；x/y 缺省 -10%、width/height
/// 缺省 120%（objectBoundingBox 分量比）。userSpaceOnUse 字面 px，锚定引用元素盒
/// 原点（HTML 引用者的 user space = 其自身盒坐标，见 apply_svg_reference_filter 注）。
/// 非法/缺失数值按缺省；region 宽高 ≤ 0 → None（空 region 无输出）。
pub(crate) fn svg_filter_region(
    doc: &Document,
    filter_node_id: zero_dom::NodeId,
    box_node: &LayoutBox,
    abs_x: f32,
    abs_y: f32,
    styles: &HashMap<zero_dom::NodeId, ComputedStyle>,
) -> Option<Rect> {
    let node = doc.get(filter_node_id)?;
    let NodeKind::Element(elem) = &node.kind else {
        return None;
    };
    if elem.local_name() != "filter" {
        return None;
    }
    // R5198（filter-effects-1 §11.3 <length-percentage> + SVG2 §7.10）：单位后缀
    // 解析——em/ex 相对 <filter> 元素自身计算 font-size（presentation attr
    // `font-size="10px"` 进级联；无计算值回落 CSS 初始 16px），px/pt/pc/in/cm/mm
    // 绝对换算；objectBoundingBox 分支下**用户单位数 = bbox 分量比**（filter-
    // region-units-001：width="1em" font-size=10px + 10px 宽盒 → 10×10 = 100，
    // 旧版仅认无单位数致 "1em" 解析失败 region None → 恒色填充静默跳过）。
    // rem/ex 的根字号/x-height 语境不在本路径消费面，维持不解析（None = 无
    // filter，同引用不可解析语义）。R5199：math 函数区域值（filter-region-
    // calc-001，CSS Values 4 §math-functions——<length-percentage> 处 calc()/
    // min()/max()/clamp() 均有效）经既有 parse_math_function + eval_calc_with_context
    // 求值；上下文 parent_length=1.0 使百分比项 = p/100 分量比，与两分支既有
    // 字面 % 口径一致（objectBoundingBox：用户单位数 = 分量比，px/em 项同为比；
    // userSpaceOnUse：% 项 = p/100 同字面 % 现状——视口相对 % 语义缺口两处
    // 同记 FIXME）；font_size 供 em 项；vh/vw 等语境不设 → None fail-closed，
    // 与普通路径单位表同能力面。
    let font_px = styles
        .get(&filter_node_id)
        .and_then(|s| match s.font_size {
            LengthValue::Px(v) if v.is_finite() && v > 0.0 => Some(v as f32),
            _ => None,
        })
        .unwrap_or(16.0);
    // <length-percentage>：百分比 → 分量比，否则字面 px（SVG 尺寸 attr 无单位 = 用户单位）。
    let parse_len = |v: &str| parse_len_pct(v, font_px);
    let units = elem.get_attribute("filterUnits").unwrap_or_default();
    let (x, y, w, h) = if units.eq_ignore_ascii_case("userSpaceOnUse") {
        let literal = |attr: &str, dflt: f32| -> Option<f32> {
            match elem.get_attribute(attr) {
                Some(v) => parse_len(&v).map(|(n, _)| n),
                None => Some(dflt),
            }
        };
        (
            literal("x", -0.1 * box_node.width)?,
            literal("y", -0.1 * box_node.height)?,
            literal("width", 1.2 * box_node.width)?,
            literal("height", 1.2 * box_node.height)?,
        )
    } else {
        // objectBoundingBox：**所有值（含无单位数）都是 bbox 分量比**——SVG1.1 §15.3
        // `x="0" width="1"` 即 0%..100%（首版把无单位当 px 致 1×1 region → 门禁⑦
        // 误拦 effect-reference-lighting-no-light / obb-dimensions 族）。
        let pct = |attr: &str, dflt: f32, base: f32| -> Option<f32> {
            match elem.get_attribute(attr) {
                Some(v) => parse_len(&v).map(|(n, _)| n * base),
                None => Some(dflt * base),
            }
        };
        (
            pct("x", -0.1, box_node.width)?,
            pct("y", -0.1, box_node.height)?,
            pct("width", 1.2, box_node.width)?,
            pct("height", 1.2, box_node.height)?,
        )
    };
    let (x, y) = (abs_x + x, abs_y + y);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    Some(Rect::new(x, y, w, h))
}

/// R5198/R5199 提取（region 与原语子区域两处共用）：`<length-percentage>` 解析
/// ——% → 分量比；math 函数（CSS Values 4 §math-functions）经 parse_math_function
/// 与 eval_calc_with_context 求值（parent_length = 1.0 使 % 项 = p/100 分量比，
/// font_size 供 em 项；vh/vw/rem 语境不设 → None fail-closed）；无单位 = 用户
/// 单位；px/pt/pc/in/cm/mm 绝对换算；em 相对 font_px。返回 (数值, 是否百分比)。
fn parse_len_pct(v: &str, font_px: f32) -> Option<(f32, bool)> {
    let v = v.trim();
    if let Some(p) = v.strip_suffix('%') {
        p.trim()
            .parse::<f32>()
            .ok()
            .filter(|n| n.is_finite())
            .map(|n| (n / 100.0, true))
    } else if let Some(expr) = zero_css_parser::values::parse_math_function(v) {
        let ctx = zero_css_parser::values::CalcContext {
            parent_length: Some(1.0),
            font_size: Some(f64::from(font_px)),
            ..Default::default()
        };
        let n = zero_css_parser::values::eval_calc_with_context(&expr, &ctx)?;
        Some((n as f32, false))
    } else {
        let num_end = v
            .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
            .unwrap_or(v.len());
        let (num_s, unit) = v.split_at(num_end);
        let n: f32 = num_s.parse().ok().filter(|n: &f32| n.is_finite())?;
        let scale = match unit {
            "" | "px" => 1.0,
            "em" => font_px,
            "pt" => 96.0 / 72.0,
            "pc" => 16.0,
            "in" => 96.0,
            "cm" => 96.0 / 2.54,
            "mm" => 96.0 / 25.4,
            _ => return None,
        };
        Some((n * scale, false))
    }
}

/// R5200（filter-effects-1 §11.6 Filter primitive subregion）：常量链发射原语
/// 的子区域矩形。任一 x/y/width/height attr 缺席走 §11.6 缺省（全缺 → 整个
/// filter region，R4273/R5199 既有案行为不变）；CSS filter 引用路径（HTML 盒，
/// 本函数唯一消费点——SVG 元素引用走 resvg 位图路径）的基准框 = **参考盒**
///（css-filters #reference-box，border box）：userSpaceOnUse 下 % 相对参考盒
///（svg-filter-primitive-units-user-space ③⑥ 实证：feFlood w/h=100% 绘
/// 100×100 参考盒而非 120×120 region，x/y 取 region 原点）；objectBoundingBox
/// 沿用 region 同款「用户单位数 = 分量比」。x/y 缺省 0 = region 原点偏移，
/// w/h 缺省 = 参考盒分量 1.0。attr 不可解析 → None（同 region 不可解析 =
/// 链不可用语义）。
fn svg_primitive_subregion(
    doc: &Document,
    filter_node_id: zero_dom::NodeId,
    region: Rect,
    box_node: &LayoutBox,
    styles: &HashMap<zero_dom::NodeId, ComputedStyle>,
) -> Option<Rect> {
    let node = doc.get(filter_node_id)?;
    let NodeKind::Element(filter_elem) = &node.kind else {
        return None;
    };
    let prim_id = constant_chain_primitive(doc, filter_node_id)?;
    let prim_node = doc.get(prim_id)?;
    let NodeKind::Element(prim_elem) = &prim_node.kind else {
        return None;
    };
    let has = |a: &str| prim_elem.get_attribute(a).is_some();
    if !has("x") && !has("y") && !has("width") && !has("height") {
        return Some(region);
    }
    // em 基准 = 发射原语自身计算 font-size（与 region 取 filter 元素字号平行）。
    let font_px = styles
        .get(&prim_id)
        .and_then(|s| match s.font_size {
            LengthValue::Px(v) if v.is_finite() && v > 0.0 => Some(v as f32),
            _ => None,
        })
        .unwrap_or(16.0);
    let usou = filter_elem
        .get_attribute("primitiveUnits")
        .is_some_and(|u| u.eq_ignore_ascii_case("userSpaceOnUse"));
    let resolve = |attr: &str, dflt: f32, base: f32| -> Option<f32> {
        match prim_elem.get_attribute(attr) {
            Some(v) => {
                let (n, is_pct) = parse_len_pct(&v, font_px)?;
                Some(if usou && !is_pct { n } else { n * base })
            }
            None => Some(dflt * base),
        }
    };
    let sx = resolve("x", 0.0, box_node.width)?;
    let sy = resolve("y", 0.0, box_node.height)?;
    let sw = resolve("width", 1.0, box_node.width)?;
    let sh = resolve("height", 1.0, box_node.height)?;
    Some(Rect::new(
        region.origin.x + sx,
        region.origin.y + sy,
        sw.max(0.0),
        sh.max(0.0),
    ))
}

/// R5200 提取：常量链 emitting 原语——`<filter>` 恰一个**元素**子（文本/注释
/// 忽略）。多元素子非常量链（feComposite/feMerge 等需 SourceGraphic 隔离）。
fn constant_chain_primitive(doc: &Document, filter_node_id: zero_dom::NodeId) -> Option<zero_dom::NodeId> {
    let element_children: Vec<zero_dom::NodeId> = doc
        .child_nodes(filter_node_id)
        .into_iter()
        .filter(|id| matches!(doc.get(*id).map(|n| &n.kind), Some(NodeKind::Element(_))))
        .collect();
    if element_children.len() != 1 {
        return None;
    }
    Some(element_children[0])
}

/// R4273：常量输出链判定——`<filter>` 恰一个**元素**子（文本/注释忽略），且为
/// feFlood 或常量 feColorMatrix；返回输出色。多原语组合（feComposite/feMerge 等
/// 需 SourceGraphic 隔离）→ None（调用方 no-op）。
pub(crate) fn constant_filter_chain_color(doc: &Document, filter_node_id: zero_dom::NodeId) -> Option<Color> {
    let node = doc.get(constant_chain_primitive(doc, filter_node_id)?)?;
    let NodeKind::Element(elem) = &node.kind else {
        return None;
    };
    match elem.local_name() {
        // feFlood：flood-color（缺省 black）× flood-opacity（缺省 1）。
        "feFlood" => {
            let color = match elem.get_attribute("flood-color") {
                Some(v) => zero_css_parser::values::parse_color(v.trim())?,
                None => ColorValue::Rgba(0, 0, 0, 255),
            };
            let ColorValue::Rgba(r, g, b, a) = color else {
                return None;
            };
            let opacity = elem
                .get_attribute("flood-opacity")
                .and_then(|v| v.trim().parse::<f32>().ok())
                .unwrap_or(1.0);
            Some(Color {
                r,
                g,
                b,
                a: ((a as f32 / 255.0) * opacity * 255.0).round().clamp(0.0, 255.0) as u8,
            })
        }
        // feColorMatrix type=matrix（缺省）：20 值按行主序 [R,G,B,A]×[c0..c3,offset]。
        // 四行输入系数全零 → 常量色（offset×255）。
        "feColorMatrix" => {
            if let Some(t) = elem.get_attribute("type")
                && !t.trim().eq_ignore_ascii_case("matrix")
            {
                return None;
            }
            let values = elem.get_attribute("values")?;
            let nums: Vec<f32> = values
                .split_whitespace()
                .map(|t| t.parse::<f32>())
                .collect::<Result<_, _>>()
                .ok()?;
            if nums.len() != 20 {
                return None;
            }
            let zero_input = |row: usize| nums[row * 5..row * 5 + 4].iter().all(|c| *c == 0.0);
            if !(0..4).all(zero_input) {
                return None;
            }
            let ch = |i: usize| (nums[i * 5 + 4] * 255.0).round().clamp(0.0, 255.0) as u8;
            Some(Color {
                r: ch(0),
                g: ch(1),
                b: ch(2),
                a: ch(3),
            })
        }
        _ => None,
    }
}

// ── background-position / background-size 辅助函数 ─────────────────────────

/// 计算 background-size 后的图片尺寸。
///
/// R3760：`no_ratio` 图像（无固有尺寸、无固有比例）的 contain/cover 无比例可缩放，
/// css-backgrounds-3 §3.9：使用尺寸 = positioning area；auto/两值 auto 维仍用伪固有维
///（`img_w/img_h` 已按逐维规则编码：真实固有维或定位区该维）。
/// R3761：`intrinsic_dims` = no-ratio 图像的原始固有维 `(Option<w>, Option<h>)`（非
/// no-ratio 图像传 `(None, None)`）——两值语法的单 auto 维按 §3.9 优先用该轴真实
/// 固有维（width-only SVG `auto 32px` → 8×32）。
fn resolve_background_size(
    size: &BackgroundSizeComputedValue,
    container_w: f32,
    container_h: f32,
    img_w: f32,
    img_h: f32,
    img_ratio: Option<f32>,
    intrinsic_dims: (Option<f32>, Option<f32>),
) -> (f32, f32) {
    // contain/cover 的有效固有尺寸：无比例图像用定位区（避免伪维触发缩放）。
    let (cc_w, cc_h) = if img_ratio.is_none() {
        (container_w, container_h)
    } else {
        (img_w, img_h)
    };
    let (intrinsic_w, intrinsic_h) = intrinsic_dims;
    match size {
        BackgroundSizeComputedValue::Auto => (img_w, img_h),
        BackgroundSizeComputedValue::Cover => {
            if cc_w <= 0.0 || cc_h <= 0.0 || container_w <= 0.0 || container_h <= 0.0 {
                return (container_w, container_h);
            }
            let scale = (container_w / cc_w).max(container_h / cc_h);
            (cc_w * scale, cc_h * scale)
        }
        BackgroundSizeComputedValue::Contain => {
            if cc_w <= 0.0 || cc_h <= 0.0 || container_w <= 0.0 || container_h <= 0.0 {
                return (container_w, container_h);
            }
            let scale = (container_w / cc_w).min(container_h / cc_h);
            (cc_w * scale, cc_h * scale)
        }
        BackgroundSizeComputedValue::Length(px) => {
            let w = *px;
            // R3760：等比维推导仅在图像确有固有比例时生效（img_ratio=None → 定位区高，
            // R5107 起含渐变层——css-backgrounds-3 §3.9 无固有比例无固有维臂）。
            let h = match img_ratio {
                Some(r) if r > 0.0 => w / r,
                _ => container_h,
            };
            (w, h)
        }
        BackgroundSizeComputedValue::Percent(pct) => {
            let w = container_w * pct / 100.0;
            let h = match img_ratio {
                Some(r) if r > 0.0 => w / r,
                _ => container_h,
            };
            (w, h)
        }
        // R3753：math 单值，% 相对定位区宽度（与 Percent 同语义；eval_calc 的 parent_length
        // 即 % 基准）。px/% 求值；em/vw 等需 font/viewport 上下文（此处无）→ 回退固有宽。
        BackgroundSizeComputedValue::Calc(expr) => {
            let w = zero_css_parser::values::eval_calc(expr, Some(container_w as f64)).unwrap_or(img_w as f64) as f32;
            let h = match img_ratio {
                Some(r) if r > 0.0 => w / r,
                _ => container_h,
            };
            (w, h)
        }
        // R2878：两值语法 `<w> <h>`（CSS Backgrounds §3.9）。每维独立解析；auto 维由另一维 +
        // 固有比推导，无固有比（渐变等）则取定位区该维尺寸；两维皆 auto 取固有尺寸。
        // R3760：比例判定改用 img_ratio 信号——no-ratio 图像的伪 pixmap 尺寸不再触发
        // 比例推导（`auto 32px` 在 width-only SVG 上正确得到 定位区宽×32 而非 96×32）。
        BackgroundSizeComputedValue::TwoValue(cw, ch) => {
            let w_fixed = match cw {
                BgSizeComponentComputed::Length(px) => Some(*px),
                BgSizeComponentComputed::Percent(p) => Some(container_w * p / 100.0),
                // R3753：math 分量，% 相对定位区该维。
                BgSizeComponentComputed::Calc(expr) => {
                    Some(zero_css_parser::values::eval_calc(expr, Some(container_w as f64)).unwrap_or(f64::NAN) as f32)
                }
                BgSizeComponentComputed::Auto => None,
            };
            let h_fixed = match ch {
                BgSizeComponentComputed::Length(px) => Some(*px),
                BgSizeComponentComputed::Percent(p) => Some(container_h * p / 100.0),
                BgSizeComponentComputed::Calc(expr) => {
                    Some(zero_css_parser::values::eval_calc(expr, Some(container_h as f64)).unwrap_or(f64::NAN) as f32)
                }
                BgSizeComponentComputed::Auto => None,
            };
            let w = match w_fixed {
                Some(w) => w,
                // 双 auto：同 `auto auto` 单值语义——用 img_w/img_h（R3760 no-ratio 图像
                // 的伪固有维已按逐维规则编码：真实固有维或定位区该维回退），不再经
                // img_ratio 推导（no-ratio 图像的 (None, None) 比例信号会把 auto/auto
                // 错误放大成全定位区）。
                // R3761：单 auto 维 §3.9 解析优先级——该轴真实固有维（no_ratio 原始维）
                // > ratio 推导 > 定位区该维。width-only SVG `auto 32px` → 8×32。
                None if h_fixed.is_none() => img_w,
                // R3926（§3.9 单 auto 维 + 固有比）：另一维已定时 auto 维 = 另一维 × 比例
                //（§3.9 第二段：ratio + 一侧 definite → 另一侧按比例），而非从固有维独立
                // 解析。`auto 61px` 在 100×100 图上应 61×61（round 后 70×70，
                // background-size-025），旧 `img_h * r` = 100 使 round 得 2 列 105px。
                // 仅当该轴无真实固有维（no_ratio 混合型）时才走固有维优先（R3761 域）。
                None => match (intrinsic_w, img_ratio) {
                    (Some(w), _) => w,
                    (None, Some(r)) if h_fixed.is_some_and(|h| h.is_finite() && h > 0.0) => {
                        h_fixed.map_or(container_w, |h| h * r)
                    }
                    (None, Some(r)) => img_h * r,
                    (None, None) => container_w,
                },
            };
            let h = match h_fixed {
                Some(h) => h,
                None if w_fixed.is_none() => img_h,
                // R3926：对称臂——w 已定时 auto 高 = w / 比例（如 `52px auto` → 52×52，
                // background-size-027），旧 `w / v` 的 w 是固有维相关值时同样错位。
                None => match (intrinsic_h, img_ratio) {
                    (Some(h), _) => h,
                    (None, Some(r)) if w.is_finite() && w > 0.0 => w / r,
                    (None, Some(r)) => img_w / r,
                    (None, None) => container_h,
                },
            };
            (w, h)
        }
    }
}

/// 将 background-position 单个分量解析为像素偏移。
fn resolve_position_component(pos: &BackgroundPositionComputedValue, container_size: f32, image_size: f32) -> f32 {
    match pos {
        BackgroundPositionComputedValue::Left | BackgroundPositionComputedValue::Top => 0.0,
        BackgroundPositionComputedValue::Center => (container_size - image_size) / 2.0,
        // R4118（css-backgrounds-3 §3.6）：right/bottom 关键字 ≡ 100% ——偏移 = (容器-图)
        // **可为负**（图大于容器时露出图右下部分），不得钳 0（table-backgrounds-bs-table-001
        // imagebr 表：图 340×272 > 定位区，bottom right 应露图右下相位，旧钳 0 锚左上）。
        BackgroundPositionComputedValue::Right | BackgroundPositionComputedValue::Bottom => container_size - image_size,
        BackgroundPositionComputedValue::Length(px) => *px,
        BackgroundPositionComputedValue::Percent(pct) => (container_size - image_size) * pct / 100.0,
        BackgroundPositionComputedValue::Calc(expr) => {
            // R2313：calc/min/max/clamp，% 相对 (container-image)（与 Percent 同语义，
            // eval_calc 的 parent_length 即 % 基准）。px/% 求值；em/vw 等需 font/viewport
            // 上下文（此处无）→ None → 回退 0.0（paint 期无 style 上下文，边界限制）。
            zero_css_parser::values::eval_calc(expr, Some((container_size - image_size) as f64)).unwrap_or(0.0) as f32
        }
        BackgroundPositionComputedValue::TwoValue(_, _) => 0.0,
        BackgroundPositionComputedValue::EdgeOffset(side, offset) => {
            // R2478：3/4 值「边缘+偏移」对（CSS Backgrounds §3.6）。offset 从命名边度量，
            // 递归用 resolve_position_component（offset 必为 length/percent/calc，故不产生
            // 关键字/TwoValue/EdgeOffset 再入）。left/top = offset 本身；right/bottom 翻转
            // （位置 = (container-image) - offset），与 bare right/bottom 关键字一致（right 0%≡right）。
            let off = resolve_position_component(offset, container_size, image_size);
            match side {
                zero_css_parser::values::BackgroundEdge::Left | zero_css_parser::values::BackgroundEdge::Top => off,
                zero_css_parser::values::BackgroundEdge::Right | zero_css_parser::values::BackgroundEdge::Bottom => {
                    (container_size - image_size) - off
                }
                // g47：逻辑缘（css-values-5 §4.2）防御臂——apply 期已按 htb/ltr
                // 物化（XStart→Left 等），正常不达；映射语义同物理侧。
                zero_css_parser::values::BackgroundEdge::XStart | zero_css_parser::values::BackgroundEdge::YStart => {
                    off
                }
                zero_css_parser::values::BackgroundEdge::XEnd | zero_css_parser::values::BackgroundEdge::YEnd => {
                    (container_size - image_size) - off
                }
            }
        }
    }
}

/// 计算 background-position 的 (x, y) 像素偏移。
///
/// CSS 规范：单关键字时，horizontal keyword（left/right）应用于 x 轴，y 默认 center；
/// vertical keyword（top/bottom）应用于 y 轴，x 默认 center。
pub(super) fn resolve_background_position(
    pos: &BackgroundPositionComputedValue,
    container_w: f32,
    container_h: f32,
    img_w: f32,
    img_h: f32,
) -> (f32, f32) {
    match pos {
        BackgroundPositionComputedValue::TwoValue(x_pos, y_pos) => (
            resolve_position_component(x_pos, container_w, img_w),
            resolve_position_component(y_pos, container_h, img_h),
        ),
        // 垂直关键字：应用于 y 轴，x 默认 center
        BackgroundPositionComputedValue::Top | BackgroundPositionComputedValue::Bottom => (
            resolve_position_component(&BackgroundPositionComputedValue::Center, container_w, img_w),
            resolve_position_component(pos, container_h, img_h),
        ),
        // 水平关键字或 center：应用于 x 轴，y 默认 center
        single => (
            resolve_position_component(single, container_w, img_w),
            resolve_position_component(&BackgroundPositionComputedValue::Center, container_h, img_h),
        ),
    }
}

/// R5253（css-backgrounds-3 §3.9 单值 = 两维 auto）：`auto` 单值（含默认值）等价
/// `auto auto`——round 第三步（§2.9：恰一维被 round 缩放且另一维 background-size
/// 为 auto 时按固有比恢复）依赖该信号；旧判定只认 TwoValue 形态，`round no-repeat`
/// + 默认尺寸的 no-repeat 维不跟随（round-2 tile 高 32 应 36）。
fn size_axis_is_auto(size: &BackgroundSizeComputedValue, first: bool) -> bool {
    match size {
        BackgroundSizeComputedValue::Auto => true,
        BackgroundSizeComputedValue::TwoValue(w, h) => {
            let dim = if first { w } else { h };
            matches!(*dim, BgSizeComponentComputed::Auto)
        }
        _ => false,
    }
}

/// 根据 background-repeat 模式计算平铺范围和 tile 尺寸。
#[allow(clippy::too_many_arguments)]
///
/// 返回 ((x_start, x_end), (y_start, y_end), tile_w, tile_h)。
fn resolve_repeat_params(
    repeat: &BackgroundRepeatComputedValue,
    origin_x: f32,
    origin_y: f32,
    origin_w: f32,
    origin_h: f32,
    clip_x: f32,
    clip_y: f32,
    clip_w: f32,
    clip_h: f32,
    positioned_x: f32,
    positioned_y: f32,
    sized_w: f32,
    sized_h: f32,
    img_ratio: Option<f32>,
    size_auto_w: bool,
    size_auto_h: bool,
) -> ((f32, f32), (f32, f32), f32, f32) {
    if sized_w <= 0.0 || sized_h <= 0.0 {
        return (
            (positioned_x, positioned_x + sized_w),
            (positioned_y, positioned_y + sized_h),
            sized_w,
            sized_h,
        );
    }

    // R2312：repeat/repeat-x/repeat-y 按 CSS §3.4 平铺覆盖 painting area（clip box）；
    // space/round 按 positioning area（origin box）适配（见下方 space/round 分支用 origin_*）。
    let x_range = |do_repeat: bool| {
        if do_repeat {
            // R3923：tile 网格相位锚定 background-position（CSS Backgrounds §3.4——首 tile
            // 左上角位于 positioned 点，向两侧平铺覆盖 painting area），非对齐 clip 边。
            // 旧式 `clip - |(clip - positioned) % sized|` 把网格对齐到 clip 边，positioned >
            // clip 时整网格相位偏移（chromium 实证：origin≠clip 时 tile 内容错位 16px）。
            // n = 覆盖 clip 左边所需的后退周期数（positioned ≤ clip 时 n=0，start=positioned，
            // 与旧行为 byte-identical）。
            let n = (((positioned_x - clip_x) / sized_w).ceil()).max(0.0);
            let start = positioned_x - n * sized_w;
            (start, clip_x + clip_w)
        } else {
            (positioned_x, positioned_x + sized_w)
        }
    };

    let y_range = |do_repeat: bool| {
        if do_repeat {
            let n = (((positioned_y - clip_y) / sized_h).ceil()).max(0.0);
            let start = positioned_y - n * sized_h;
            (start, clip_y + clip_h)
        } else {
            (positioned_y, positioned_y + sized_h)
        }
    };

    match repeat {
        BackgroundRepeatComputedValue::Repeat => (x_range(true), y_range(true), sized_w, sized_h),
        BackgroundRepeatComputedValue::RepeatX => (x_range(true), y_range(false), sized_w, sized_h),
        BackgroundRepeatComputedValue::RepeatY => (x_range(false), y_range(true), sized_w, sized_h),
        BackgroundRepeatComputedValue::NoRepeat => (x_range(false), y_range(false), sized_w, sized_h),
        BackgroundRepeatComputedValue::Space => {
            // R4083：space 均匀分布在 **painting area**（clip box，CSS §3.4——space 只影响
            // tile 间距、不缩放 tile；分布区域 = 背景绘制区）。旧实现用 origin box：border
            // 非零且 origin（padding-box）≠ clip（border-box）时 tile 数/间距按小盒计算，
            // 网格漏铺 border 区（gradient-repeat-spaced-with-borders）。
            let tiles_x = if clip_w >= sized_w && sized_w > 0.0 {
                (clip_w / sized_w).floor() as usize
            } else {
                1
            };
            let tiles_y = if clip_h >= sized_h && sized_h > 0.0 {
                (clip_h / sized_h).floor() as usize
            } else {
                1
            };

            if tiles_x <= 1 && tiles_y <= 1 {
                return (
                    (positioned_x, positioned_x + sized_w),
                    (positioned_y, positioned_y + sized_h),
                    sized_w,
                    sized_h,
                );
            }

            let space_x = if tiles_x > 1 {
                (clip_w - sized_w * tiles_x as f32) / (tiles_x - 1) as f32
            } else {
                0.0
            };
            let space_y = if tiles_y > 1 {
                (clip_h - sized_h * tiles_y as f32) / (tiles_y - 1) as f32
            } else {
                0.0
            };

            let eff_w = sized_w + space_x;
            let eff_h = sized_h + space_y;

            ((clip_x, clip_x + clip_w), (clip_y, clip_y + clip_h), eff_w, eff_h)
        }
        BackgroundRepeatComputedValue::Round => {
            // round 模式：缩放 tile 使整数个刚好覆盖容器
            let tile_w = if origin_w > 0.0 && sized_w > 0.0 {
                let n = (origin_w / sized_w).round().max(1.0);
                origin_w / n
            } else {
                sized_w
            };
            let tile_h = if origin_h > 0.0 && sized_h > 0.0 {
                let n = (origin_h / sized_h).round().max(1.0);
                origin_h / n
            } else {
                sized_h
            };
            // R3927（§3.4 round + 固有比）：恰一轴被 round 改变尺寸时，另一轴（auto
            // 跟随维）按比例重推导——029 案 `52px auto` x 轴 52→60 后高应 60（旧留 52）。
            // 两轴都被 round 改变（025 方图 `auto 61px` round round 双轴 61→70）则
            // 各自独立取整值（此时两轴 round 值天然同比，跟随会双重缩放）。
            let (tile_w, tile_h) = if let Some(r) = img_ratio.filter(|r| *r > 0.0) {
                let w_changed = (tile_w - sized_w).abs() > 0.5;
                let h_changed = (tile_h - sized_h).abs() > 0.5;
                // R3927：跟随者必须是 background-size 的 auto 维（auto 维按比例重推导）；
                // round 作用于 auto 维自身时取整值即终值（025 双 auto`auto 61px` 同理）。
                if w_changed && !h_changed && size_auto_h {
                    (tile_w, tile_w / r)
                } else if h_changed && !w_changed && size_auto_w {
                    (tile_h * r, tile_h)
                } else {
                    (tile_w, tile_h)
                }
            } else {
                (tile_w, tile_h)
            };
            // R4083：round 网格相位锚定 background-position（CSS §3.4——round 只调 tile 尺寸，
            // tile 网格仍按 background-position 定相位；旧实现锚定 origin，bg-position≠0 时
            // 相位偏移 position 值，round-4 5px 偏移致边缘色错位）。positioned 回退覆盖 origin
            // 的整数周期（repeat x_range 的 R3923 同式）。
            let round_x_range = {
                let n = (((positioned_x - origin_x) / tile_w).ceil()).max(0.0);
                let start = positioned_x - n * tile_w;
                (start, origin_x + origin_w)
            };
            let round_y_range = {
                let n = (((positioned_y - origin_y) / tile_h).ceil()).max(0.0);
                let start = positioned_y - n * tile_h;
                (start, origin_y + origin_h)
            };
            (round_x_range, round_y_range, tile_w, tile_h)
        }
        // R3926（CSS Backgrounds §3.4 two-keyword）：逐轴独立套用 repeat 语义——
        // x 轴按第一关键字、y 轴按第二关键字（round/space 适配用 origin 该维，
        // repeat 平铺覆盖 clip、no-repeat 单 tile）。单轴 tile 缩放仅影响该轴。
        BackgroundRepeatComputedValue::TwoValue(rx, ry) => {
            // x 轴
            let (tile_w, xr, _) = match &**rx {
                BackgroundRepeatComputedValue::Repeat => {
                    let (s, e) = x_range(true);
                    (sized_w, (s, e), sized_w)
                }
                BackgroundRepeatComputedValue::Space => {
                    let tiles = if sized_w > 0.0 {
                        (origin_w / sized_w).floor().max(1.0)
                    } else {
                        1.0
                    };
                    let space = if tiles > 1.0 {
                        (origin_w - sized_w * tiles) / (tiles - 1.0)
                    } else {
                        0.0
                    };
                    let eff = sized_w + space;
                    (eff, (origin_x, origin_x + origin_w), eff)
                }
                BackgroundRepeatComputedValue::Round => {
                    let tile = if origin_w > 0.0 && sized_w > 0.0 {
                        origin_w / (origin_w / sized_w).round().max(1.0)
                    } else {
                        sized_w
                    };
                    (tile, (origin_x, origin_x + origin_w), tile)
                }
                _ => (sized_w, x_range(false), sized_w),
            };
            // y 轴（origin/positioned/sized 换 y 维）
            let (tile_h, yr, _) = match &**ry {
                BackgroundRepeatComputedValue::Repeat => {
                    let (s, e) = y_range(true);
                    (sized_h, (s, e), sized_h)
                }
                BackgroundRepeatComputedValue::Space => {
                    let tiles = if sized_h > 0.0 {
                        (origin_h / sized_h).floor().max(1.0)
                    } else {
                        1.0
                    };
                    let space = if tiles > 1.0 {
                        (origin_h - sized_h * tiles) / (tiles - 1.0)
                    } else {
                        0.0
                    };
                    let eff = sized_h + space;
                    (eff, (origin_y, origin_y + origin_h), eff)
                }
                BackgroundRepeatComputedValue::Round => {
                    let tile = if origin_h > 0.0 && sized_h > 0.0 {
                        origin_h / (origin_h / sized_h).round().max(1.0)
                    } else {
                        sized_h
                    };
                    (tile, (origin_y, origin_y + origin_h), tile)
                }
                _ => (sized_h, y_range(false), sized_h),
            };
            // R3927：恰一轴 round 改变时另一轴按比例跟随（029：x round 52→60 → y 52→60）。
            // 跟随不覆盖 Space 的间隔语义（space 改变的是 effective stride，tile 本体不变）。
            let (tile_w, tile_h) = if let Some(r) = img_ratio.filter(|r| *r > 0.0) {
                let w_round_changed =
                    matches!(&**rx, BackgroundRepeatComputedValue::Round) && (tile_w - sized_w).abs() > 0.5;
                let h_round_changed =
                    matches!(&**ry, BackgroundRepeatComputedValue::Round) && (tile_h - sized_h).abs() > 0.5;
                // R3927：跟随者必须是 background-size 的 auto 维——029（w 定 52、h auto、
                // x round → 60）h 跟随到 60；027（w 定 52、h auto、y round）y 自身取整
                // 60，x 定宽保持 52 不跟随。
                if w_round_changed && !h_round_changed && size_auto_h {
                    (tile_w, tile_w / r)
                } else if h_round_changed && !w_round_changed && size_auto_w {
                    (tile_h * r, tile_h)
                } else {
                    (tile_w, tile_h)
                }
            } else {
                (tile_w, tile_h)
            };
            (xr, yr, tile_w, tile_h)
        }
    }
}

/// 计算渐变蒙版的平均 alpha 衰减因子。
///
/// 简化实现：取渐变 stops 的平均 alpha 值。
fn compute_gradient_mask_alpha(gradient: &GradientPrimitive) -> f64 {
    if gradient.stops.is_empty() {
        return 1.0;
    }
    let total_alpha: f64 = gradient.stops.iter().map(|s| s.color.a as f64 / 255.0).sum();
    total_alpha / gradient.stops.len() as f64
}

#[cfg(test)]
mod tests {

    /// R4273：filter url() 引用链解析——feFlood 常量输出 + userSpaceOnUse region
    /// 锚定引用元素盒原点；feColorMatrix 常量矩阵；不可解析引用 / 非常量链 no-op。
    #[test]
    fn r4273_svg_reference_filter_resolution() {
        use super::{constant_filter_chain_color, svg_filter_region};
        use zero_dom::{NodeId, parse_html};

        // empty-element-with-filter-002 形态：0×0 盒 + userSpaceOnUse (0,0,100,100)。
        let doc = parse_html(
            r#"<html><body><div></div><svg width="0" height="0"><defs>
                <filter id="f_flood" filterUnits="userSpaceOnUse" x="0" y="0" width="100" height="100">
                    <feFlood flood-color="green"/>
                </filter></defs></svg></body></html>"#,
        );
        let fid = doc.get_element_by_id("f_flood").expect("filter by id");
        let region = svg_filter_region(
            &doc,
            fid,
            &build_box(0.0, 0.0, 8.0, 8.0, 0.0, 0.0),
            8.0,
            8.0,
            &HashMap::new(),
        )
        .expect("userSpaceOnUse region");
        assert_eq!(
            (region.origin.x, region.origin.y, region.size.width, region.size.height),
            (8.0, 8.0, 100.0, 100.0)
        );
        let color = constant_filter_chain_color(&doc, fid).expect("feFlood constant chain");
        assert_eq!((color.r, color.g, color.b, color.a), (0, 128, 0, 255), "green flood");

        // effect-reference-on-transparent-element 形态：常量 feColorMatrix（全零输入系数）。
        let doc = parse_html(
            r#"<html><body><svg width="0" height="0"><defs>
                <filter id="flood_green" x="0%" y="0%" width="100%" height="100%">
                    <feColorMatrix type="matrix" values="0 0 0 0 0  0 0 0 0 1  0 0 0 0 0  0 0 0 0 1"/>
                </filter></defs></svg></body></html>"#,
        );
        let fid = doc.get_element_by_id("flood_green").expect("filter by id");
        let region = svg_filter_region(
            &doc,
            fid,
            &build_box(0.0, 0.0, 8.0, 8.0, 100.0, 100.0),
            8.0,
            8.0,
            &HashMap::new(),
        )
        .expect("objectBoundingBox region");
        assert_eq!(
            (region.origin.x, region.origin.y, region.size.width, region.size.height),
            (8.0, 8.0, 100.0, 100.0)
        );
        let color = constant_filter_chain_color(&doc, fid).expect("constant matrix chain");
        assert_eq!((color.r, color.g, color.b, color.a), (0, 255, 0, 255));

        // 非常量链（feMerge）→ None；filterUnits 缺省 = objectBoundingBox（-10%/120%）。
        let doc = parse_html(
            r#"<html><body><svg width="0" height="0"><defs>
                <filter id="f_merge"><feMerge><feMergeNode/></feMerge></filter>
            </defs></svg></body></html>"#,
        );
        let fid = doc.get_element_by_id("f_merge").expect("filter by id");
        assert!(constant_filter_chain_color(&doc, fid).is_none(), "feMerge 非常量链");
        let region = svg_filter_region(
            &doc,
            fid,
            &build_box(0.0, 0.0, 8.0, 8.0, 100.0, 100.0),
            8.0,
            8.0,
            &HashMap::new(),
        )
        .expect("default region");
        // 缺省 x/y=-10% w/h=120%：origin = 8-10 = -2（spec 缺省 region 外扩 10%）。
        let approx = |a: f32, b: f32| (a - b).abs() < 0.01;
        assert!(approx(region.origin.x, -2.0) && approx(region.origin.y, -2.0));
        assert!(approx(region.size.width, 120.0) && approx(region.size.height, 120.0));
    }

    /// R5198（filter-effects-1 §11.3 + SVG2 §7.10）：objectBoundingBox 单位下带
    /// 后缀长度先按 CSS 单位换算为用户单位、再作 bbox 分量比——filter-region-units-
    /// 001 形态：font-size="10px" 的 filter，width="1em" → 10 用户单位 × 10px 盒宽
    /// = 100；height="1" → 1 × 100px 盒高 = 100；px 后缀同用户单位语义。
    #[test]
    fn r5198_filter_region_em_unit_resolves_via_element_font_size() {
        use super::svg_filter_region;
        use zero_dom::parse_html;

        let doc = parse_html(
            r#"<html><body><svg width="0" height="0"><defs>
                <filter id="f" x="0" y="0" width="1em" height="1" font-size="10px">
                    <feFlood flood-color="green"/>
                </filter></defs></svg></body></html>"#,
        );
        let fid = doc.get_element_by_id("f").expect("filter by id");
        let mut styles = std::collections::HashMap::new();
        let mut cs = zero_style_system::ComputedStyle::default();
        cs.font_size = zero_css_parser::values::LengthValue::Px(10.0);
        styles.insert(fid, cs);
        let region = svg_filter_region(
            &doc,
            fid,
            &build_box(0.0, 0.0, 8.0, 8.0, 10.0, 100.0),
            8.0,
            8.0,
            &styles,
        )
        .expect("em-unit region");
        assert_eq!(
            (region.origin.x, region.origin.y, region.size.width, region.size.height),
            (8.0, 8.0, 100.0, 100.0),
            "1em（font-size 10px）= 10 用户单位 × 10px 盒宽 = 100"
        );

        // px 后缀（userSpaceOnUse）：字面用户单位；无计算 font-size 时 em 回落 CSS 初始 16px。
        let doc = parse_html(
            r#"<html><body><svg width="0" height="0"><defs>
                <filter id="g" filterUnits="userSpaceOnUse" x="0" y="0" width="12px" height="2em"/>
            </defs></svg></body></html>"#,
        );
        let gid = doc.get_element_by_id("g").expect("filter by id");
        let region = svg_filter_region(
            &doc,
            gid,
            &build_box(0.0, 0.0, 8.0, 8.0, 50.0, 50.0),
            8.0,
            8.0,
            &HashMap::new(),
        )
        .expect("px/em userSpaceOnUse region");
        assert_eq!(
            (region.size.width, region.size.height),
            (12.0, 32.0),
            "12px = 12 用户单位；2em 无计算字号回落 16px = 32"
        );
    }

    /// R5199（filter-region-calc-001）：区域值 math 函数——calc() 混合 % 与
    /// 绝对单位（objectBoundingBox：百分比项 p/100 + 用户单位项同为分量比，
    /// 结果 × bbox 分量）；min()/clamp() 同面；userSpaceOnUse 结果即用户单位。
    #[test]
    fn r5199_filter_region_math_function_values() {
        use zero_dom::parse_html;
        // corpus 案形态：div 200×100，width="calc(25% + 0.25px)" height="1"
        //（obb）→ w = (0.25 + 0.25)×200 = 100，h = 1×100 = 100。
        let doc = parse_html(
            r#"<html><body><svg width="0" height="0"><defs>
                <filter id="f" x="0" y="0" width="calc(25% + 0.25px)" height="1" font-size="10px">
                    <feFlood flood-color="green"/>
                </filter></defs></svg></body></html>"#,
        );
        let fid = doc.get_element_by_id("f").expect("filter by id");
        let region = svg_filter_region(
            &doc,
            fid,
            &build_box(0.0, 0.0, 8.0, 8.0, 200.0, 100.0),
            8.0,
            8.0,
            &HashMap::new(),
        )
        .expect("calc region");
        assert_eq!(
            (region.size.width, region.size.height),
            (100.0, 100.0),
            "calc(25% + 0.25px) = 0.5 分量比 × bbox 200 = 100（filter-region-calc-001）"
        );
        // em 项 + min()：min(1em, 30px)（computed font-size 10px）= min(10, 30) = 10 比 ×50 = 500。
        let doc = parse_html(
            r#"<html><body><svg width="0" height="0"><defs>
                <filter id="g" x="0" y="0" width="min(1em, 30px)" height="2" font-size="10px">
                    <feFlood flood-color="green"/>
                </filter></defs></svg></body></html>"#,
        );
        let gid = doc.get_element_by_id("g").expect("filter by id");
        let mut styles = HashMap::new();
        let mut cs = zero_style_system::ComputedStyle::default();
        cs.font_size = zero_css_parser::values::LengthValue::Px(10.0);
        styles.insert(gid, cs);
        let region = svg_filter_region(&doc, gid, &build_box(0.0, 0.0, 8.0, 8.0, 50.0, 50.0), 8.0, 8.0, &styles)
            .expect("min() region");
        assert_eq!(region.size.width, 500.0, "min(1em, 30px) = 10 比 × 50");
        // userSpaceOnUse：clamp(5px, 12px, 100px) = 12 用户单位（结果即 px）。
        let doc = parse_html(
            r#"<html><body><svg width="0" height="0"><defs>
                <filter id="u" filterUnits="userSpaceOnUse" x="0" y="0"
                        width="clamp(5px, 12px, 100px)" height="20px"/>
                </defs></svg></body></html>"#,
        );
        let uid = doc.get_element_by_id("u").expect("filter by id");
        let region = svg_filter_region(
            &doc,
            uid,
            &build_box(0.0, 0.0, 8.0, 8.0, 50.0, 50.0),
            8.0,
            8.0,
            &HashMap::new(),
        )
        .expect("clamp() userSpaceOnUse region");
        assert_eq!(region.size.width, 12.0, "clamp(5px, 12px, 100px) = 12");
        // 不可求值（rem 无根字号语境）→ None fail-closed，与普通路径单位表同面。
        let doc = parse_html(
            r#"<html><body><svg width="0" height="0"><defs>
                <filter id="r" x="0" y="0" width="calc(1rem + 2px)" height="1"/>
                </defs></svg></body></html>"#,
        );
        let rid = doc.get_element_by_id("r").expect("filter by id");
        assert!(
            svg_filter_region(
                &doc,
                rid,
                &build_box(0.0, 0.0, 8.0, 8.0, 50.0, 50.0),
                8.0,
                8.0,
                &HashMap::new()
            )
            .is_none(),
            "rem 无语境 fail-closed"
        );
    }

    /// R5200（filter-effects-1 §11.6）：原语子区域——CSS 引用路径 % 基准 =
    /// 参考盒（border box），x/y 缺省 = region 原点；全缺 attr = region 不变。
    #[test]
    fn r5200_primitive_subregion_reference_box_base() {
        use zero_dom::parse_html;
        // corpus 案形态（③⑥）：filter userSpaceOnUse + feFlood w/h=100% →
        // 子区域 = 参考盒 100×100 @ region 原点（非 region 120×120）。
        let doc = parse_html(
            r#"<html><body><svg width="0" height="0"><defs>
                <filter id="f1" primitiveUnits="userSpaceOnUse">
                    <feFlood flood-color="green" width="100%" height="100%"/>
                </filter></defs></svg></body></html>"#,
        );
        let fid = doc.get_element_by_id("f1").expect("filter by id");
        let region = Rect::new(0.0, 0.0, 120.0, 120.0);
        let box100 = build_box(0.0, 0.0, 8.0, 8.0, 100.0, 100.0);
        let sub = svg_primitive_subregion(&doc, fid, region, &box100, &HashMap::new()).expect("subregion");
        assert_eq!(
            (sub.origin.x, sub.origin.y, sub.size.width, sub.size.height),
            (0.0, 0.0, 100.0, 100.0),
            "w/h 100% = 参考盒（svg-filter-primitive-units-user-space ③⑥）"
        );
        // obb 缺省（primitiveUnits 未给）：width="50%" → 0.5 × 参考盒宽；height
        // 缺省 = 满分量 100。
        let doc = parse_html(
            r#"<html><body><svg width="0" height="0"><defs>
                <filter id="f2"><feFlood flood-color="green" width="50%"/></filter>
            </defs></svg></body></html>"#,
        );
        let fid = doc.get_element_by_id("f2").expect("filter by id");
        let sub = svg_primitive_subregion(&doc, fid, region, &box100, &HashMap::new()).expect("subregion obb");
        assert_eq!((sub.size.width, sub.size.height), (50.0, 100.0));
        // 无任一子区域 attr → 整个 region（R4273/R5199 既有案行为不变）。
        let doc = parse_html(
            r#"<html><body><svg width="0" height="0"><defs>
                <filter id="f3"><feFlood flood-color="green"/></filter>
            </defs></svg></body></html>"#,
        );
        let fid = doc.get_element_by_id("f3").expect("filter by id");
        let sub = svg_primitive_subregion(&doc, fid, region, &box100, &HashMap::new()).expect("subregion default");
        assert_eq!((sub.size.width, sub.size.height), (120.0, 120.0), "缺省 = region");
        // userSpaceOnUse 字面数 = 用户单位（非分量比）。
        let doc = parse_html(
            r#"<html><body><svg width="0" height="0"><defs>
                <filter id="f4" primitiveUnits="userSpaceOnUse">
                    <feFlood flood-color="green" width="80" height="60"/>
                </filter></defs></svg></body></html>"#,
        );
        let fid = doc.get_element_by_id("f4").expect("filter by id");
        let sub = svg_primitive_subregion(&doc, fid, region, &box100, &HashMap::new()).expect("subregion usou px");
        assert_eq!((sub.size.width, sub.size.height), (80.0, 60.0));
        // x/y 显式（userSpaceOnUse px）：相对 region 原点偏移。
        let doc = parse_html(
            r#"<html><body><svg width="0" height="0"><defs>
                <filter id="f5" primitiveUnits="userSpaceOnUse">
                    <feFlood flood-color="green" x="5" y="5" width="80" height="60"/>
                </filter></defs></svg></body></html>"#,
        );
        let fid = doc.get_element_by_id("f5").expect("filter by id");
        let sub = svg_primitive_subregion(&doc, fid, region, &box100, &HashMap::new()).expect("subregion xy");
        assert_eq!((sub.origin.x, sub.origin.y), (5.0, 5.0), "x/y = region 原点 + 偏移");
    }

    /// R4273 观测辅助：构造最小 LayoutBox（origin 用 x/y 字段）。
    fn build_box(_x: f32, _y: f32, abs_x: f32, abs_y: f32, w: f32, h: f32) -> zero_layout_engine::LayoutBox {
        zero_layout_engine::LayoutBox {
            x: abs_x,
            y: abs_y,
            width: w,
            height: h,
            ..Default::default()
        }
    }

    /// R4118（css-backgrounds-3 §3.6）：right/bottom 关键字 ≡ 100%——图大于容器时
    /// 偏移为**负**（露出图右下部分），不得钳 0（table-backgrounds-bs-table-001
    /// imagebr 表：340×272 图在 320×134 定位区，bottom right 应 (-20,-138)）。
    #[test]
    fn r4118_right_bottom_keywords_negative_offset() {
        use super::resolve_background_position;
        use zero_style_system::BackgroundPositionComputedValue as P;
        // 图 340×272 > 容器 320×134：right/bottom → (-20, -138)（负，不钳 0）
        let (x, y) = resolve_background_position(&P::Right, 320.0, 134.0, 340.0, 272.0);
        assert!((x + 20.0).abs() < 0.01, "right offset should be -20, got {x}");
        let (x, y) = resolve_background_position(&P::Bottom, 320.0, 134.0, 340.0, 272.0);
        assert!((y + 138.0).abs() < 0.01, "bottom offset should be -138, got {y}");
        // 图小于容器：offset 为正（右下对齐）
        let (x, y) = resolve_background_position(&P::Right, 320.0, 134.0, 100.0, 50.0);
        assert!((x - 220.0).abs() < 0.01, "right offset should be 220, got {x}");
        let (x, y) = resolve_background_position(&P::Bottom, 320.0, 134.0, 100.0, 50.0);
        assert!((y - 84.0).abs() < 0.01, "bottom offset should be 84, got {y}");
    }

    use super::*;
    use zero_render_foundation::color::Color;
    use zero_render_foundation::geometry::Rect;
    use zero_render_foundation::primitive::{GradientKind, GradientPrimitive, GradientStop};

    /// R3760：css-backgrounds-3 §3.9 逐维解析——no-ratio 图像（img_ratio=None）的
    /// 真实固有维只作用于 auto 维，缺失维取 positioning area 对应维。
    #[test]
    fn r3760_no_ratio_image_one_intrinsic_dim() {
        // width="8px" width-only SVG：伪固有 (8, 256=定位区高)、无比例。
        // auto → (8, 定位区高 256)，非全定位区 (768, 256)。
        let (w, h) = resolve_background_size(
            &BackgroundSizeComputedValue::Auto,
            768.0,
            256.0,
            8.0,
            256.0,
            None,
            (Some(8.0), None),
        );
        assert_eq!((w, h), (8.0, 256.0));
    }

    /// R3760：no-ratio 图像两值语法 `auto 32px`——32px 维不触发伪比例推导
    ///（R3759 曾把 auto 维解析为 32×768/256=96）。
    #[test]
    fn r3760_no_ratio_image_two_value_no_ratio_derivation() {
        let size =
            BackgroundSizeComputedValue::TwoValue(BgSizeComponentComputed::Auto, BgSizeComponentComputed::Length(32.0));
        let (w, h) = resolve_background_size(&size, 768.0, 256.0, 768.0, 256.0, None, (None, None));
        assert_eq!((w, h), (768.0, 32.0));
    }

    /// R3760：双绝对图像的 auto 32px 仍按真固有比推导（回归防护）。
    #[test]
    fn r3760_both_abs_image_two_value_keeps_ratio() {
        let size =
            BackgroundSizeComputedValue::TwoValue(BgSizeComponentComputed::Auto, BgSizeComponentComputed::Length(32.0));
        // 8×32 真固有 → ratio 0.25 → auto 宽 = 32×0.25 = 8。
        let (w, h) = resolve_background_size(&size, 768.0, 256.0, 8.0, 32.0, Some(0.25), (None, None));
        assert_eq!((w, h), (8.0, 32.0));
    }

    /// R3761：两值语法 `auto 32px` 在 width-only SVG（固有宽 8）上——auto 宽取该轴
    /// **真实固有维** 8（§3.9 单 auto 维优先级：固有维 > ratio > 定位区），非定位区宽。
    /// driving: WPT wide--auto-32px--nonpercent-width-omitted-height（ref 8×32）。
    #[test]
    fn r3761_no_ratio_image_two_value_uses_axis_intrinsic() {
        let size =
            BackgroundSizeComputedValue::TwoValue(BgSizeComponentComputed::Auto, BgSizeComponentComputed::Length(32.0));
        // 伪固有维 (8, 256=定位区高回退)、无 ratio、真实固有 (Some(8), None)。
        let (w, h) = resolve_background_size(&size, 768.0, 256.0, 8.0, 256.0, None, (Some(8.0), None));
        assert_eq!((w, h), (8.0, 32.0));
    }

    /// R3926（css-backgrounds §3.9 单 auto 维 + 固有比）：另一维已定时 auto 维 =
    /// 已定维 × 比例（非固有维独立解析）。`auto 61px` 在 100×100 图上应 61×61；
    /// 旧实现 `img_h * r` = 100 → round repeat 得 2 列 105px（background-size-025，
    /// spec 应 3 列 70px）。对称臂 `52px auto` → 52×52（background-size-027）。
    #[test]
    fn r3926_auto_dim_resolves_from_resolved_other_dim_with_ratio() {
        // 普通 PNG：img_w/img_h = 固有 (100,100)，ratio 1.0，intrinsic=(None,None)（调用方
        // 仅对 no_ratio 图像传真实固有维）。
        let size =
            BackgroundSizeComputedValue::TwoValue(BgSizeComponentComputed::Auto, BgSizeComponentComputed::Length(61.0));
        let (w, h) = resolve_background_size(&size, 210.0, 210.0, 100.0, 100.0, Some(1.0), (None, None));
        assert_eq!((w, h), (61.0, 61.0));
        let size2 =
            BackgroundSizeComputedValue::TwoValue(BgSizeComponentComputed::Length(52.0), BgSizeComponentComputed::Auto);
        let (w2, h2) = resolve_background_size(&size2, 210.0, 210.0, 100.0, 100.0, Some(1.0), (None, None));
        assert_eq!((w2, h2), (52.0, 52.0));
    }

    /// R3760：单值 12px 在 no-ratio 图像上高取定位区（非伪比推导）。
    #[test]
    fn r3760_no_ratio_image_single_length() {
        let (w, h) = resolve_background_size(
            &BackgroundSizeComputedValue::Length(12.0),
            768.0,
            256.0,
            768.0,
            256.0,
            None,
            (None, None),
        );
        assert_eq!((w, h), (12.0, 256.0));
    }

    /// 测试 compute_gradient_mask_alpha — 空 stops 返回 1.0。
    #[test]
    fn test_mask_alpha_empty_stops() {
        let gradient = GradientPrimitive {
            interpolation: Default::default(),
            kind: GradientKind::Linear {
                x0: 0.0,
                y0: 0.0,
                x1: 100.0,
                y1: 0.0,
            },
            rect: Rect::new(0.0, 0.0, 100.0, 100.0),
            stops: vec![],
            repeating: false,
            clip: None,
        };
        assert_eq!(compute_gradient_mask_alpha(&gradient), 1.0);
    }

    /// 测试 compute_gradient_mask_alpha — 全不透明 stops 返回 1.0。
    #[test]
    fn test_mask_alpha_fully_opaque() {
        let gradient = GradientPrimitive {
            interpolation: Default::default(),
            kind: GradientKind::Linear {
                x0: 0.0,
                y0: 0.0,
                x1: 100.0,
                y1: 0.0,
            },
            rect: Rect::new(0.0, 0.0, 100.0, 100.0),
            stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: Color::rgba(255, 0, 0, 255),
                },
                GradientStop {
                    offset: 1.0,
                    color: Color::rgba(0, 0, 255, 255),
                },
            ],
            repeating: false,
            clip: None,
        };
        assert!((compute_gradient_mask_alpha(&gradient) - 1.0).abs() < 0.001);
    }

    /// 测试 compute_gradient_mask_alpha — 半透明 stops 返回约 0.502。
    #[test]
    fn test_mask_alpha_half_transparent() {
        let gradient = GradientPrimitive {
            interpolation: Default::default(),
            kind: GradientKind::Linear {
                x0: 0.0,
                y0: 0.0,
                x1: 100.0,
                y1: 0.0,
            },
            rect: Rect::new(0.0, 0.0, 100.0, 100.0),
            stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: Color::rgba(0, 0, 0, 128),
                },
                GradientStop {
                    offset: 1.0,
                    color: Color::rgba(0, 0, 0, 128),
                },
            ],
            repeating: false,
            clip: None,
        };
        let expected = 128.0 / 255.0;
        assert!((compute_gradient_mask_alpha(&gradient) - expected).abs() < 0.01);
    }
}
