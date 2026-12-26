//! 渲染图元 — 填充矩形、圆角矩形、路径填充、路径描边、裁剪区域、渐变、阴影、图片、Glyph 图元等

mod ops;

use crate::color::Color;
use crate::geometry::Rect;
use crate::image_cache::ImageKey;
use std::sync::Arc;

/// 填充图元 — 纯色矩形
#[derive(Debug, Clone)]
pub struct FillPrimitive {
    /// 矩形区域
    pub rect: Rect,
    /// 填充颜色
    pub color: Color,
}

/// 圆角矩形图元 — 支持 border-radius 的填充矩形
#[derive(Debug, Clone)]
pub struct RoundedRectPrimitive {
    /// 矩形区域
    pub rect: Rect,
    /// 填充颜色
    pub color: Color,
    /// 左上角圆角半径
    pub top_left_radius: f32,
    /// 右上角圆角半径
    pub top_right_radius: f32,
    /// 右下角圆角半径
    pub bottom_right_radius: f32,
    /// 左下角圆角半径
    pub bottom_left_radius: f32,
}

impl RoundedRectPrimitive {
    /// 创建四个圆角相同的圆角矩形
    pub fn uniform(rect: Rect, color: Color, radius: f32) -> Self {
        Self {
            rect,
            color,
            top_left_radius: radius,
            top_right_radius: radius,
            bottom_right_radius: radius,
            bottom_left_radius: radius,
        }
    }
}

/// 路径填充图元 — 使用路径命令填充任意形状。
#[derive(Debug, Clone)]
pub struct PathFillPrimitive {
    /// 路径命令列表（扁平化的线段序列）。
    /// 每对 f32 表示一个顶点 (x, y)，构成闭合多边形。
    pub vertices: Vec<f32>,
    /// 填充颜色。
    pub color: Color,
}

/// 线段端点样式
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LineCap {
    /// 平头
    Butt,
    /// 圆头
    Round,
    /// 方头
    Square,
}

/// 描边线型
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LineStyle {
    /// 实线
    Solid,
    /// 虚线（线段和间隔交替）
    Dashed,
    /// 点线
    Dotted,
}

/// 路径描边图元 — 使用路径命令描边任意形状。
#[derive(Debug, Clone)]
pub struct PathStrokePrimitive {
    /// 路径顶点列表
    pub vertices: Vec<f32>,
    /// 描边颜色
    pub color: Color,
    /// 线宽
    pub line_width: f32,
    /// 是否闭合路径
    pub closed: bool,
}

/// 描边图元 — 两点之间的线段
#[derive(Debug, Clone)]
pub struct StrokePrimitive {
    /// 起点 x
    pub x1: f32,
    /// 起点 y
    pub y1: f32,
    /// 终点 x
    pub x2: f32,
    /// 终点 y
    pub y2: f32,
    /// 线宽
    pub width: f32,
    /// 颜色
    pub color: Color,
    /// 线型
    pub style: LineStyle,
    /// 端点样式
    pub cap: LineCap,
}

/// 裁剪区域图元
#[derive(Debug, Clone)]
pub struct ClipPrimitive {
    /// 裁剪矩形
    pub rect: Rect,
}

/// 渐变色标
#[derive(Debug, Clone)]
pub struct GradientStop {
    /// 偏移量 [0, 1]
    pub offset: f32,
    /// 颜色
    pub color: Color,
}

/// 渐变类型
#[derive(Debug, Clone)]
pub enum GradientKind {
    /// 线性渐变
    Linear {
        /// 起点 x
        x0: f32,
        /// 起点 y
        y0: f32,
        /// 终点 x
        x1: f32,
        /// 终点 y
        y1: f32,
    },
    /// 径向渐变
    Radial {
        /// 圆心 x
        cx: f32,
        /// 圆心 y
        cy: f32,
        /// 内圆半径
        inner_radius: f32,
        /// 外圆半径
        outer_radius: f32,
    },
    /// 锥形渐变
    Conic {
        /// 圆心 x
        cx: f32,
        /// 圆心 y
        cy: f32,
        /// 起始角度（弧度）
        start_angle: f32,
    },
}

/// CSS Color 4 渐变颜色插值色彩空间（`gradient in <colorspace>`）。
///
/// driving: R2289 gradient colorspace render-math。Srgb 为默认，保留既有 gamma 编码
/// 逐通道插值（零回归）。wide-gamut（display-p3/xyz/rec2020/...）无色彩管理管线，
/// 由 parser 端归一为 Srgb 优雅回退。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GradientColorSpace {
    /// gamma 编码 sRGB（CSS 默认 `in srgb`）。
    #[default]
    Srgb,
    /// 线性光 sRGB（`in srgb-linear`）。
    SrgbLinear,
    /// CIE Lab（`in lab`）。
    Lab,
    /// OKLab（`in oklab`）。
    Oklab,
    /// CIE LCH（`in lch`，极坐标，需色相插值法）。
    Lch,
    /// OKLCH（`in oklch`，极坐标，需色相插值法）。
    Oklch,
    /// HSL（`in hsl`，极坐标，需色相插值法）。
    Hsl,
    /// HWB（`in hwb`，极坐标，需色相插值法）。
    Hwb,
    /// XYZ（D65，`in xyz`——CSS 默认 xyz-d65）。
    Xyz,
    /// XYZ-D50（`in xyz-d50`，Bradford 适应自 D65）。
    XyzD50,
    /// ProPhoto RGB（D50，`in prophoto-rgb`）。
    ProphotoRgb,
    /// Display-P3（`in display-p3`，gamma 编码，EOTF 同 sRGB）。
    DisplayP3,
    /// Display-P3 线性光（`in display-p3-linear`）。
    DisplayP3Linear,
    /// Adobe RGB (1998)（`in a98-rgb`，gamma 563/256）。
    A98Rgb,
    /// Rec.2020（`in rec2020`，BT.2020 EOTF）。
    Rec2020,
}

/// 极坐标色彩空间（LCH/OKLCH）的色相插值法（CSS Color 4 §13.5）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HueMethod {
    /// `shorter hue`（默认，短弧）。
    #[default]
    Shorter,
    /// `longer hue`（长弧）。
    Longer,
    /// `increasing hue`（恒增）。
    Increasing,
    /// `decreasing hue`（恒减）。
    Decreasing,
}

/// CSS Color 4 渐变颜色插值配置：色彩空间 + （极坐标时）色相插值法。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GradientInterpolation {
    /// 插值色彩空间。
    pub space: GradientColorSpace,
    /// 色相插值法（仅 Lch/Oklch 有意义；其余忽略）。
    pub hue: HueMethod,
}

/// 渐变图元
#[derive(Debug, Clone)]
pub struct GradientPrimitive {
    /// 渐变区域
    pub rect: Rect,
    /// 渐变类型
    pub kind: GradientKind,
    /// 色标列表
    pub stops: Vec<GradientStop>,
    /// 是否为重复渐变（repeating-*-gradient）
    pub repeating: bool,
    /// 颜色插值配置（CSS Color 4 `in <colorspace>`）。默认 Srgb = 既有行为。
    pub interpolation: GradientInterpolation,
    /// 可选裁剪窗口（R3909 border-image 渐变源 9-slice 切片）。
    ///
    /// 语义与 [`ImagePrimitive::clip`] 一致 = **裁剪（crop）非重缩放**：仅绘制 rect
    /// 与此窗口的交集，但渐变参数（kind 坐标、色标 t 值）仍按完整 rect 定义——
    /// 渐变无固有尺寸，切片窗口不改变渐变的绝对坐标定义。None = 无裁剪，
    /// 绘制整个 rect（既有构造点零变更）。
    pub clip: Option<Rect>,
}

/// 阴影图元
#[derive(Debug, Clone)]
pub struct ShadowPrimitive {
    /// 阴影参考矩形
    pub rect: Rect,
    /// 阴影颜色
    pub color: Color,
    /// 水平偏移
    pub offset_x: f32,
    /// 垂直偏移
    pub offset_y: f32,
    /// 模糊半径
    pub blur_radius: f32,
    /// 扩展半径
    pub spread_radius: f32,
    /// R2476：是否内阴影（inset）。outset（false）= 阴影在盒外向外模糊；inset（true）=
    /// 阴影在盒内（box 减 offset+spread 收缩的洞），向内模糊，裁切到盒。
    pub inset: bool,
    /// R4059：裁剪窗口（device 坐标，`None` = 不裁剪）。模糊（blur_extent = 3σ 外扩）
    /// 会越过 `rect` 渲染，仅靠 rect ∩ clip 的矩形收缩挡不住 blur 溢出——溢出部分的
    /// 可见区域须由 renderer 按本窗口硬裁（cpu 逐像素掩蔽 / gpu scissor 收窄）。
    /// paint 侧 overflow / contain:paint 裁剪（clip_all_primitives_to_rect）写入，
    /// 语义同 `ImagePrimitive.clip`（R294 crop 先例）。
    pub clip: Option<Rect>,
    /// R4139（CSS Backgrounds §7.1）：**punch-out 区域**（元素 border-box，device 坐标）。
    /// outer shadow「is drawn outside the border edge only: it is clipped inside the
    /// border-box of the element」——renderer 模糊后把本区域 alpha 清零。paint 侧
    /// box-shadow 写入元素盒；图元级直接消费方（parity 测试等）保持 None = 不裁。
    pub clip_out: Option<Rect>,
}

/// 图片图元
#[derive(Debug, Clone)]
pub struct ImagePrimitive {
    /// 图片绘制区域（原始、未裁剪；source 始终映射到整个 rect，除非 `source` 指定源子矩形）
    pub rect: Rect,
    /// 图片缓存键
    pub image_key: ImageKey,
    /// 可选裁剪窗口（CSS clip:rect / overflow:hidden / clip-path inset）。
    ///
    /// 裁剪语义 = **裁剪（crop）非重缩放**：仅绘制 rect 与此窗口的交集区域，
    /// 但 source 仍按完整 rect 映射（保持原始分辨率，不因裁剪而缩放）。
    /// None = 无裁剪，绘制整个 rect。
    pub clip: Option<Rect>,
    /// R3906：可选源子矩形（源图像素坐标）。Some 时把源的该子区域映射到整个 rect
    ///（CSS border-image 9-slice：每片把 slice 切出的源区域拉伸到对应目标片）。
    /// None = 整张源映射到 rect（既有行为，全部既有构造点零变更）。
    pub source: Option<Rect>,
    /// R5155：`clip` 窗口的四角圆角半径 `[tl, tr, br, bl]`（物理 px，相对窗口）。
    /// css-contain-1 §3.1 paint containment 圆角裁剪（contain:paint 裁剪区域 =
    /// padding box 圆角形状）。None = 矩形窗口（既有行为，零开销）。
    /// FIXME: GPU 路径未消费（scissor 仅矩形）；FIXME: 椭圆双轴（border-radius
    /// 斜杠垂直半径）未消费，单 r 模型与绘制端 fill_rounded_rect 一致。
    pub clip_radius: Option<[f32; 4]>,
}

/// Glyph 对应的源文本 cluster。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlyphSource {
    /// glyph 所属文本 fragment 的完整源文本。
    pub text: Arc<str>,
    /// cluster 在 `text` 中的 UTF-8 起始字节偏移。
    pub start: u32,
    /// cluster 在 `text` 中的 UTF-8 结束字节偏移（exclusive）。
    pub end: u32,
}

impl GlyphSource {
    /// 构造经过 UTF-8 边界校验的 source range。
    pub fn new(text: Arc<str>, start: u32, end: u32) -> Option<Self> {
        text.get(start as usize..end as usize)?;
        Some(Self { text, start, end })
    }

    /// 判断两个 source 是否属于同一文本 run。
    pub fn same_text_run(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.text, &other.text)
    }

    /// 判断两个 glyph 是否指向同一文本 run 的同一 cluster。
    pub fn same_cluster(&self, other: &Self) -> bool {
        self.same_text_run(other) && self.start == other.start && self.end == other.end
    }

    /// 返回该 glyph 对应的源文本 cluster。
    pub fn as_str(&self) -> &str {
        self.text
            .get(self.start as usize..self.end as usize)
            .expect("GlyphSource constructor validates UTF-8 range")
    }
}

/// Glyph 图元 — 单个字符或整形后字形的渲染指令
#[derive(Debug, Clone)]
pub struct GlyphPrimitive {
    /// 绘制位置 x
    pub x: f32,
    /// 绘制位置 y
    pub y: f32,
    /// 字号
    pub font_size: f32,
    /// 颜色
    pub color: Color,
    /// 源 Unicode 码点；整形后仍保留，用于选择、命中测试与文本恢复。
    pub glyph_id: u32,
    /// 当前字体内部的 OpenType glyph index；`None` 表示按 `glyph_id` 查字符。
    pub font_glyph_index: Option<u16>,
    /// 可选源文本 cluster；复杂 shaping 时供 selection/hit-test 恢复源码。
    pub source: Option<GlyphSource>,
    /// 字体 ID
    pub font_id: FontId,
    /// 当前帧 [`RenderPrimitives::font_variations`] 中的 OpenType axis vector。
    pub font_variation_id: Option<FontVariationId>,
    /// 预缓存位图宽度（可选）
    pub bitmap_width: Option<u32>,
    /// 预缓存位图高度（可选）
    pub bitmap_height: Option<u32>,
    /// 旋转角度（弧度）— 用于 writing-mode: vertical-rl/vertical-lr 时旋转字符。
    /// 0.0 = 无旋转，std::f32::consts::FRAC_PI_2 = 顺时针 90°。
    pub rotation: f32,
    /// 合成斜体标记（R2497 synthetic italic）— true 时 CPU blit 对该 glyph 应用 ~14°
    /// 水平 shear（italic/oblique 在系统字体无 italic face 时的合成斜体，对齐 chromium）。
    /// 由 painter 据 `font_style:italic/oblique && resolved face 非 italic` 置位，
    /// 避免 double-shear（真 italic face 已斜，不再合成）。
    pub synthetic_italic: bool,
}

impl GlyphPrimitive {
    /// 返回字体内部 glyph index；普通 Unicode 图元返回 `None`。
    pub const fn font_glyph_index(&self) -> Option<u16> {
        self.font_glyph_index
    }

    /// 返回源 Unicode 码点；不可见标记返回 `None`。
    pub fn code_point(&self) -> Option<char> {
        char::from_u32(self.glyph_id).filter(|ch| *ch != '\0')
    }
}

/// 文本控件的可点击 caret 边界；由实际 paint advance 生成，不参与光栅化。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextControlBoundary {
    /// 对应 DOM 节点的稳定句柄。
    pub node_handle: u64,
    /// DOM selection 使用的 UTF-16 code unit offset。
    pub utf16_offset: u32,
    /// 文档坐标下的 caret x。
    pub x: f32,
    /// 文档坐标下的行顶。
    pub y: f32,
    /// caret/IME 候选窗使用的行高。
    pub height: f32,
}

/// CSS filter 函数类型。
#[derive(Debug, Clone, PartialEq)]
pub enum FilterKind {
    /// blur(px) — 高斯模糊。
    Blur(f32),
    /// brightness(number) — 亮度调节。
    Brightness(f32),
    /// contrast(number) — 对比度调节。
    Contrast(f32),
    /// grayscale(number) — 灰度。
    Grayscale(f32),
    /// hue-rotate(deg) — 色相旋转。
    HueRotate(f32),
    /// invert(number) — 反色。
    Invert(f32),
    /// opacity(number) — 透明度。
    Opacity(f32),
    /// saturate(number) — 饱和度调节。
    Saturate(f32),
    /// sepia(number) — 棕褐色调。
    Sepia(f32),
    /// drop-shadow(x, y, blur, color) — 投影阴影。
    DropShadow(f32, f32, f32, Color),
}

/// CSS filter 图元 — 对指定区域内的所有图元应用滤镜效果。
#[derive(Debug, Clone)]
pub struct FilterPrimitive {
    /// 滤镜应用区域（元素的内容+padding 盒）
    pub rect: Rect,
    /// 滤镜函数列表（按顺序依次应用）
    pub filters: Vec<FilterKind>,
    /// R5023：DropShadow 的 CPU raster alpha 形状来源。**图像函数 filter()** 图元
    /// （filter-effects-1 #FilterCSSImageValue）= `Some((图像 key, 绘制 rect, 源子矩形))`
    /// ——阴影形状取该图像解码数据的 alpha 形状（主帧缓冲 A 恒 255，无法从帧缓冲读
    /// 形状）。源子矩形为**归一化 [0,1]** 坐标（与 ImagePrimitive.source 同口径）：
    /// 整图发射传 [0,1]²，R5024 border-image 9-slice 片发射传该片源子矩形。None =
    /// 纯 rect 形状（渐变等不透明源，rect 即形状）。元素级 `filter` 属性图元恒
    /// None——其阴影已由 painter ShadowPrimitive 轮廓近似随子树发射，CPU 面再实现
    /// 会双绘（既有防护）。
    pub raster_drop_shadow_source: Option<(ImageKey, Rect, Rect)>,
    /// R5183：滤镜区形状裁剪（css-filters-2 #BackdropFilter——滤镜区按 border box
    /// 形状裁剪，corner-shape 时为形角轮廓，含 % 半径规范解析）。绝对逻辑坐标多边形
    /// 顶点（隐式尾→首闭合，与 PathFill.vertices 同口径）；None = 矩形滤区（既有
    /// 行为）。GPU 后处理路径暂不消费（FIXME(gpu-shaped-backdrop-clip)）。
    pub clip_polygon: Option<Vec<(f32, f32)>>,
}

/// CSS transform 图元 — 对指定区域内的所有图元应用 2D 仿射变换。
///
/// 变换以 3x3 仿射矩阵表示（最后一行 [0, 0, 1] 省略）：
/// ```text
/// | a  c  tx |
/// | b  d  ty |
/// | 0  0   1 |
/// ```
#[derive(Debug, Clone)]
pub struct TransformPrimitive {
    /// 变换应用区域（元素的盒模型区域）
    pub rect: Rect,
    /// 变换原点（相对于视口的绝对坐标）
    pub origin_x: f32,
    /// 变换原点 Y
    pub origin_y: f32,
    /// 仿射矩阵 a 分量（水平缩放/旋转）
    pub a: f32,
    /// 仿射矩阵 b 分量（垂直旋转/倾斜）
    pub b: f32,
    /// 仿射矩阵 c 分量（水平倾斜/旋转）
    pub c: f32,
    /// 仿射矩阵 d 分量（垂直缩放/旋转）
    pub d: f32,
    /// 仿射矩阵 tx 分量（水平平移）
    pub tx: f32,
    /// 仿射矩阵 ty 分量（垂直平移）
    pub ty: f32,
}

/// CSS mix-blend-mode 混合模式枚举。
/// 定义元素与下层内容混合的方式。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BlendMode {
    /// normal — 默认值，不混合
    Normal,
    /// multiply — 正片叠底
    Multiply,
    /// screen — 滤色
    Screen,
    /// overlay — 叠加
    Overlay,
    /// darken — 变暗
    Darken,
    /// lighten — 变亮
    Lighten,
    /// color-dodge — 颜色减淡
    ColorDodge,
    /// color-burn — 颜色加深
    ColorBurn,
    /// hard-light — 强光
    HardLight,
    /// soft-light — 柔光
    SoftLight,
    /// difference — 差值
    Difference,
    /// exclusion — 排除
    Exclusion,
    /// hue — 色相
    Hue,
    /// saturation — 饱和度
    Saturation,
    /// color — 颜色
    Color,
    /// luminosity — 亮度
    Luminosity,
}

/// 混合模式图元 — 标记区域内图元需要与下层内容混合。
#[derive(Debug, Clone)]
pub struct BlendModePrimitive {
    /// 混合模式应用区域（元素盒模型区域）
    pub rect: Rect,
    /// 混合模式类型
    pub mode: BlendMode,
}

/// 字体 ID 标识符
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FontId(pub u32);

/// 当前帧内去重后的 OpenType variation axis vector ID。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FontVariationId(pub u32);

/// 渲染统计 — 追踪图元数量、估算 draw call 数量和批处理效率。
#[derive(Debug, Clone, Default)]
pub struct RenderStats {
    /// 填充矩形数量
    pub fill_count: usize,
    /// 圆角矩形数量
    pub rounded_rect_count: usize,
    /// 路径填充数量
    pub path_fill_count: usize,
    /// 路径描边数量
    pub path_stroke_count: usize,
    /// 描边线段数量
    pub stroke_count: usize,
    /// 渐变数量
    pub gradient_count: usize,
    /// 阴影数量
    pub shadow_count: usize,
    /// 图片数量
    pub image_count: usize,
    /// Glyph 数量
    pub glyph_count: usize,
    /// Filter 数量
    pub filter_count: usize,
    /// 裁剪区域数量
    pub clip_count: usize,
    /// 估算的 draw call 数量（基于颜色/材质去重）
    pub estimated_draw_calls: usize,
    /// 被视口剔除的图元数量
    pub culled_count: usize,
    /// 本帧需要重绘的脏区域（S3 增量重绘契约：`(x, y, w, h)`，视口坐标）。
    /// 当前全量渲染 = 全视口脏；增量光栅化（RFC S3）消费本字段只重绘变化区域。
    pub dirty_rects: Vec<(f32, f32, f32, f32)>,
}

impl RenderStats {
    /// 图元总数
    pub fn total_primitives(&self) -> usize {
        self.fill_count
            + self.rounded_rect_count
            + self.path_fill_count
            + self.path_stroke_count
            + self.stroke_count
            + self.gradient_count
            + self.shadow_count
            + self.image_count
            + self.glyph_count
            + self.clip_count
    }
}

/// 渲染图元集合 — 包含一帧的所有渲染指令。
#[derive(Debug, Clone, Default)]
pub struct RenderPrimitives {
    /// 裁剪区域列表（绘制其他图元前应应用裁剪）
    pub clips: Vec<ClipPrimitive>,
    /// 填充矩形列表
    pub fills: Vec<FillPrimitive>,
    /// 圆角矩形列表
    pub rounded_rects: Vec<RoundedRectPrimitive>,
    /// 路径填充列表
    pub path_fills: Vec<PathFillPrimitive>,
    /// 路径描边列表
    pub path_strokes: Vec<PathStrokePrimitive>,
    /// 描边线段列表
    pub strokes: Vec<StrokePrimitive>,
    /// 渐变列表
    pub gradients: Vec<GradientPrimitive>,
    /// 阴影列表
    pub shadows: Vec<ShadowPrimitive>,
    /// 图片列表
    pub images: Vec<ImagePrimitive>,
    /// Glyph 列表
    pub glyphs: Vec<GlyphPrimitive>,
    /// 当前帧内去重后的 OpenType variation axis vectors。
    pub font_variations: Vec<Arc<[crate::font::OpenTypeVariation]>>,
    /// 文本控件 caret 边界缓存（非绘制元数据）。
    pub text_control_boundaries: Vec<TextControlBoundary>,
    /// Filter 列表
    pub filters: Vec<FilterPrimitive>,
    /// Blend mode 列表（混合模式应用区域）
    pub blend_modes: Vec<BlendModePrimitive>,
    /// Transform 列表（2D 仿射变换）
    pub transforms: Vec<TransformPrimitive>,
    /// 绘制顺序记录 — 按图元被 `add_*` 的真实插入顺序。
    ///
    /// 默认渲染（`render_full_scene`）按类型分桶渲染（所有 images 画在所有 fills
    /// 之后），违反 CSS painting order（父背景图应画在子内容**之下**）。
    /// 本字段记录插入顺序，供 env-gated `ZERO_DRAW_ORDER` 路径按真实 z 序渲染，
    /// 修复 DC-10 类型分桶绘制顺序缺陷。默认行为保持字节不变（零回归）。
    pub draw_order: Vec<DrawOp>,
}

/// 绘制顺序条目 — 指向某个 typed Vec 中的图元索引。
///
/// 与 `RenderPrimitives` 的 typed Vec 并存：clip/opacity 后处理仍读 typed Vec
/// （`PrimitiveCounts` 快照），`draw_order` 仅用于渲染时的顺序遍历。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawOp {
    /// `fills` 中的索引
    Fill(usize),
    /// `rounded_rects` 中的索引
    RoundedRect(usize),
    /// `path_fills` 中的索引
    PathFill(usize),
    /// `path_strokes` 中的索引
    PathStroke(usize),
    /// `strokes` 中的索引
    Stroke(usize),
    /// `gradients` 中的索引
    Gradient(usize),
    /// `shadows` 中的索引
    Shadow(usize),
    /// `images` 中的索引
    Image(usize),
    /// `glyphs` 中的索引
    Glyph(usize),
    /// `filters` 中的索引
    Filter(usize),
    /// `blend_modes` 中的索引（开启混合/隔离图层）
    BlendMode(usize),
    /// 结束最近开启的混合/隔离图层并合成回父图层
    BlendModeEnd,
    /// `transforms` 中的索引
    Transform(usize),
    /// `clips` 中的索引
    Clip(usize),
}

/// paint 动画作用域属性通道（M2-S1，goal：compositor-animation-continuity）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaintAnimationProperty {
    /// opacity：区间内图元颜色 alpha 按采样值缩放。
    Opacity,
    /// transform：`transform_index` 指向的矩阵按采样折叠仿射就地改写。
    Transform,
}

/// paint 动画作用域 —— 一段 `draw_order` 半开区间 + transform 槽位，把
/// 「动画元素的」图元与动画声明绑定（paint 图元无元素身份，作用域是 painter
/// 子树边界导出的唯一绑定通道；契约见 protocol `IpcAnimationScope`）。
///
/// 索引为 paint 期原值；`cull_invisible` 视口剔除重建 `draw_order`/`transforms`
/// 后由 `cull_invisible_with_scopes` 重映射（区间端点或 transform 槽被剔除的
/// 作用域整体丢弃——元素不可见即无采样面）。
#[derive(Debug, Clone, PartialEq)]
pub struct PaintAnimationScope {
    /// 绑定的动画声明 id（renderer 分配，随 `CompositorAnimationState` 发送）。
    pub animation_id: u64,
    /// 属性通道。
    pub property: PaintAnimationProperty,
    /// `draw_order` 半开区间起点（含）。
    pub draw_begin: u32,
    /// `draw_order` 半开区间终点（不含）。
    pub draw_end: u32,
    /// 作用域矩形（transform 通道 = 恒等仿射 TP 的作用区域；opacity 通道为元素 border box）。
    pub rect: Rect,
    /// transform 通道：`transforms` Vec 下标（恒等基线，compositor 就地改写）。
    pub transform_index: Option<u32>,
}

impl RenderPrimitives {
    /// 创建空的图元列表
    pub fn new() -> Self {
        Self::default()
    }

    /// 记录文本控件 caret 边界；不写入绘制顺序。
    pub fn add_text_control_boundary(&mut self, boundary: TextControlBoundary) {
        self.text_control_boundaries.push(boundary);
    }

    /// 添加一个填充矩形
    pub fn add_fill(&mut self, rect: Rect, color: Color) {
        let idx = self.fills.len();
        self.fills.push(FillPrimitive { rect, color });
        self.draw_order.push(DrawOp::Fill(idx));
    }

    /// 添加一个圆角矩形
    pub fn add_rounded_rect(&mut self, rounded: RoundedRectPrimitive) {
        let idx = self.rounded_rects.len();
        self.rounded_rects.push(rounded);
        self.draw_order.push(DrawOp::RoundedRect(idx));
    }

    /// 添加一个路径填充图元。
    pub fn add_path_fill(&mut self, vertices: Vec<f32>, color: Color) {
        let idx = self.path_fills.len();
        self.path_fills.push(PathFillPrimitive { vertices, color });
        self.draw_order.push(DrawOp::PathFill(idx));
    }

    /// 添加一个路径描边图元。
    pub fn add_path_stroke(&mut self, vertices: Vec<f32>, color: Color, line_width: f32, closed: bool) {
        let idx = self.path_strokes.len();
        self.path_strokes.push(PathStrokePrimitive {
            vertices,
            color,
            line_width,
            closed,
        });
        self.draw_order.push(DrawOp::PathStroke(idx));
    }

    /// 添加一个描边线段
    pub fn add_stroke(&mut self, stroke: StrokePrimitive) {
        let idx = self.strokes.len();
        self.strokes.push(stroke);
        self.draw_order.push(DrawOp::Stroke(idx));
    }

    /// 添加一个裁剪区域
    pub fn add_clip(&mut self, rect: Rect) {
        let idx = self.clips.len();
        self.clips.push(ClipPrimitive { rect });
        self.draw_order.push(DrawOp::Clip(idx));
    }

    /// 添加一个渐变
    pub fn add_gradient(&mut self, gradient: GradientPrimitive) {
        let idx = self.gradients.len();
        self.gradients.push(gradient);
        self.draw_order.push(DrawOp::Gradient(idx));
    }

    /// 添加一个阴影
    pub fn add_shadow(&mut self, shadow: ShadowPrimitive) {
        let idx = self.shadows.len();
        self.shadows.push(shadow);
        self.draw_order.push(DrawOp::Shadow(idx));
    }

    /// 添加一个图片图元
    pub fn add_image(&mut self, image: ImagePrimitive) {
        let idx = self.images.len();
        self.images.push(image);
        self.draw_order.push(DrawOp::Image(idx));
    }

    /// 添加一个 Glyph
    pub fn add_glyph(&mut self, glyph: GlyphPrimitive) {
        let idx = self.glyphs.len();
        self.glyphs.push(glyph);
        self.draw_order.push(DrawOp::Glyph(idx));
    }

    /// 注册当前帧使用的 OpenType variation axis vector；空或非法 vector 返回 `None`。
    pub fn intern_font_variations(&mut self, variations: &[crate::font::OpenTypeVariation]) -> Option<FontVariationId> {
        if variations.is_empty()
            || variations.iter().any(|variation| {
                !variation.value.is_finite() || !variation.tag.iter().all(|byte| (0x20..=0x7e).contains(byte))
            })
        {
            return None;
        }
        if let Some(index) = self.font_variations.iter().position(|stored| {
            stored.len() == variations.len()
                && stored
                    .iter()
                    .zip(variations)
                    .all(|(left, right)| left.cache_key() == right.cache_key())
        }) {
            return u32::try_from(index).ok().map(FontVariationId);
        }
        let id = u32::try_from(self.font_variations.len()).ok().map(FontVariationId)?;
        self.font_variations.push(Arc::from(variations));
        Some(id)
    }

    /// 返回 frame-local variation ID 对应的 axis vector；非法 ID 按默认实例处理。
    pub fn font_variations(&self, id: Option<FontVariationId>) -> &[crate::font::OpenTypeVariation] {
        id.and_then(|id| usize::try_from(id.0).ok())
            .and_then(|index| self.font_variations.get(index))
            .map_or(&[], Arc::as_ref)
    }

    /// 返回 frame-local variation ID 对应的共享 axis vector。
    pub fn shared_font_variations(&self, id: Option<FontVariationId>) -> Option<Arc<[crate::font::OpenTypeVariation]>> {
        id.and_then(|id| usize::try_from(id.0).ok())
            .and_then(|index| self.font_variations.get(index))
            .cloned()
    }

    /// 返回 glyph 对应的 OpenType axis vector。
    pub fn glyph_font_variations(&self, glyph: &GlyphPrimitive) -> &[crate::font::OpenTypeVariation] {
        self.font_variations(glyph.font_variation_id)
    }

    /// 添加一个 Filter
    pub fn add_filter(&mut self, filter: FilterPrimitive) {
        let idx = self.filters.len();
        self.filters.push(filter);
        self.draw_order.push(DrawOp::Filter(idx));
    }

    /// 添加一个混合模式
    pub fn add_blend_mode(&mut self, blend: BlendModePrimitive) {
        let idx = self.blend_modes.len();
        self.blend_modes.push(blend);
        self.draw_order.push(DrawOp::BlendMode(idx));
    }

    /// 以作用域方式包裹 `[draw_before..]` 区间的混合/隔离图层（CSS Compositing-1 §3.1）：
    /// 在 `draw_before` 前插入 `DrawOp::BlendMode(idx)` 并在末尾追加 `DrawOp::BlendModeEnd`。
    pub fn wrap_blend_mode(&mut self, blend: BlendModePrimitive, draw_before: usize) {
        let idx = self.blend_modes.len();
        self.blend_modes.push(blend);
        let pos = draw_before.min(self.draw_order.len());
        self.draw_order.insert(pos, DrawOp::BlendMode(idx));
        self.draw_order.push(DrawOp::BlendModeEnd);
    }

    /// 图元总数
    pub fn len(&self) -> usize {
        self.clips.len()
            + self.fills.len()
            + self.rounded_rects.len()
            + self.path_fills.len()
            + self.path_strokes.len()
            + self.strokes.len()
            + self.gradients.len()
            + self.shadows.len()
            + self.images.len()
            + self.glyphs.len()
            + self.filters.len()
            + self.blend_modes.len()
            + self.transforms.len()
    }

    /// 是否为空
    pub fn is_empty(&self) -> bool {
        self.clips.is_empty()
            && self.fills.is_empty()
            && self.rounded_rects.is_empty()
            && self.path_fills.is_empty()
            && self.path_strokes.is_empty()
            && self.strokes.is_empty()
            && self.gradients.is_empty()
            && self.shadows.is_empty()
            && self.images.is_empty()
            && self.glyphs.is_empty()
            && self.filters.is_empty()
            && self.blend_modes.is_empty()
            && self.transforms.is_empty()
    }

    /// 保留驻留字节估算（T78 域账面仪拍：env 门测量读数，非行为路径）。
    ///
    /// 口径：各 typed Vec 按 `capacity() × size_of::<T>()` 计容量持有面；堆内嵌
    /// payload 单独累加——path 顶点 `vertices` 容量、glyph `GlyphSource.text`
    /// 与 `font_variations` 的 `Arc` 堆面（按唯一指针去重，反映 fragment 文本
    /// 共享）。`ClipPrimitive` 等纯 Copy 集合无堆 payload。估算服务域级归因
    /// （MB 量级排序），非 allocator 级精确核算。
    pub fn estimated_resident_bytes(&self) -> u64 {
        fn vec_cap<T>(v: &Vec<T>) -> u64 {
            (std::mem::size_of::<T>().saturating_mul(v.capacity())) as u64
        }
        let mut total = 0u64;
        total += vec_cap(&self.clips);
        total += vec_cap(&self.fills);
        total += vec_cap(&self.rounded_rects);
        total += vec_cap(&self.path_fills);
        total += vec_cap(&self.path_strokes);
        total += vec_cap(&self.strokes);
        total += vec_cap(&self.gradients);
        total += vec_cap(&self.shadows);
        total += vec_cap(&self.images);
        total += vec_cap(&self.glyphs);
        total += vec_cap(&self.font_variations);
        total += vec_cap(&self.text_control_boundaries);
        total += vec_cap(&self.filters);
        total += vec_cap(&self.blend_modes);
        total += vec_cap(&self.transforms);
        total += vec_cap(&self.draw_order);
        // path 顶点堆 payload（f32 × 4 字节容量）
        for p in &self.path_fills {
            total += (p.vertices.capacity().saturating_mul(4)) as u64;
        }
        for p in &self.path_strokes {
            total += (p.vertices.capacity().saturating_mul(4)) as u64;
        }
        // gradient/filter 嵌套 Vec 堆 payload（stops/filters/clip_polygon 列表容量）
        for g in &self.gradients {
            total += vec_cap(&g.stops);
        }
        for f in &self.filters {
            total += vec_cap(&f.filters);
            if let Some(poly) = &f.clip_polygon {
                total += vec_cap(poly);
            }
        }
        // glyph 源文本 Arc 堆面（fragment 共享：唯一指针计一次）
        let mut seen_text: std::collections::HashSet<usize> = std::collections::HashSet::new();
        for g in &self.glyphs {
            if let Some(src) = &g.source {
                let key = std::sync::Arc::as_ptr(&src.text) as *const u8 as usize;
                if seen_text.insert(key) {
                    total += src.text.len() as u64;
                }
            }
        }
        // variation axis vector Arc 堆面（帧内去重表：唯一指针计一次）
        let mut seen_var: std::collections::HashSet<usize> = std::collections::HashSet::new();
        for v in &self.font_variations {
            let key = std::sync::Arc::as_ptr(v) as *const u8 as usize;
            if seen_var.insert(key) {
                total += (v
                    .len()
                    .saturating_mul(std::mem::size_of::<crate::font::OpenTypeVariation>()))
                    as u64;
            }
        }
        total
    }

    /// 添加变换图元。
    pub fn add_transform(&mut self, transform: TransformPrimitive) {
        let idx = self.transforms.len();
        self.transforms.push(transform);
        self.draw_order.push(DrawOp::Transform(idx));
    }
}

#[cfg(test)]
mod tests;
