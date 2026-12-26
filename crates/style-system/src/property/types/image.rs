//! 背景与边框图像相关 CSS 计算值类型。
//!
//! 涵盖 `background-image`/`-position`/`-repeat`/`-size`/`-attachment`/`-clip`/`-origin`、
//! `mask-mode`、`border-image-*` 与 `list-style-image` 的计算值定义。R2534 从
//! `property/types.rs` 抽出为子模块，以满足单文件 ≤2000 行约束（CLAUDE.md §5 / rally
//! run-rules）；均为纯数据类型（`#[derive]`，机械迁移，原
//! `property::types::*` 公共路径与 types.rs 内部引用通过 `types.rs` 的 `pub use image::*`
//! 保持不变；例外：`BackgroundImageComputedValue::inner` 单一辅助方法，服务
//! filter() 图像函数的内层递归消费）。

/// CSS background-image 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum BackgroundImageComputedValue {
    /// none（默认值）— 无背景图片。
    None,
    /// url(<string>) — 指定背景图片 URL。
    Url(String),
    /// url() 带请求修饰符（css-values-5 §request-url-modifiers）——绘制取
    /// 内层 url 与 [`BackgroundImageComputedValue::Url`] 同径；计算值文本走
    /// 已知修饰符字母序 canonical（未知丢弃）。
    UrlWithModifiers(String, Vec<zero_css_parser::UrlRequestModifier>),
    /// 渐变函数 — linear-gradient / radial-gradient / conic-gradient。
    Gradient(zero_css_parser::values::GradientValue),
    /// filter(<image>, <filter-value-list>?) — filter-effects-1 #FilterCSSImageValue。
    /// 滤镜经图像函数施加于内层图像（非元素 filter 属性，不含文本/边框）。
    Filtered {
        /// 被滤镜的内层图像（url / gradient / 嵌套 filter）。
        image: Box<BackgroundImageComputedValue>,
        /// 滤镜函数计算值列表（可为空 = 无滤镜）。
        filters: Vec<super::FilterComputedValue>,
    },
    /// image(rgba(0, 0, 0, 0)) — light-dark() 支内 none 的 computed 展开（css-color-5
    /// #valdef-light-dark-none：light-dark() 图像上下文内的 none 计算为透明图像，
    /// 序列化 `image(rgba(0, 0, 0, 0))`；与顶层 none（序列化 `none`）分野）。
    /// 选支展开在 cascade 期完成，故本变体只由 light-dark 支内语义产生。
    TransparentImage,
    /// image-set() — CSS Images 4 图像集（https://drafts.csswg.org/css-images-4/#image-set-nota）。
    /// g45：声明期暂存 options AST（url/渐变/分辨率/type()），computed 串化期
    /// 分辨率归一 dppx（x/dppx 恒等、dpi ÷96、dpcm ×2.54/96——css-values-4
    /// §6.4 仓库既定约定）、url 引号化、type() 重引号置后；`-webkit-` 别名
    /// parse 期已剥除。
    ImageSet(zero_css_parser::values::ImageSetValue),
    /// cross-fade(A, B, P) — CSS Images 4 图像混合函数
    ///（https://drafts.csswg.org/css-images-4/#cross-fade-function）。双实参
    /// computed 展开（实参内 light-dark 已按 used scheme 选支），百分比原文保形
    ///（无像素混合计算面——`-webkit-` 别名 parse 期已剥除）。
    CrossFade {
        /// 第一图像（computed 域）。
        first: Box<BackgroundImageComputedValue>,
        /// 第二图像（computed 域）。
        second: Box<BackgroundImageComputedValue>,
        /// 混合百分比字面（含 '%'，原文保形）。
        pct: String,
    },
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for BackgroundImageComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

impl BackgroundImageComputedValue {
    /// filter() 包裹时返回内层图像，否则返回自身。
    pub fn inner(&self) -> &BackgroundImageComputedValue {
        match self {
            BackgroundImageComputedValue::Filtered { image, .. } => image,
            other => other,
        }
    }
}

/// CSS mask-mode 计算值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum MaskModeComputedValue {
    /// alpha — 使用 mask 图像的 alpha 通道。
    Alpha,
    /// luminance — 使用 mask 图像的亮度值。
    Luminance,
    /// match-source — 默认值。
    MatchSource,
}

/// CSS background-position 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum BackgroundPositionComputedValue {
    /// center。
    Center,
    /// left。
    Left,
    /// right。
    Right,
    /// top。
    Top,
    /// bottom。
    Bottom,
    /// 长度值（如 10px）。
    Length(f32),
    /// 百分比值（如 50%）。
    Percent(f32),
    /// calc()/min()/max()/clamp() 数学函数（延迟到 paint 期解析，% 相对 (container-image)）。
    /// R2313。
    Calc(zero_css_parser::values::CalcExpr),
    /// 两个值组合（水平 垂直）。
    TwoValue(
        Box<BackgroundPositionComputedValue>,
        Box<BackgroundPositionComputedValue>,
    ),
    /// R2478：3/4 值语法「边缘+偏移」对（CSS Backgrounds §3.6）。偏移从命名边度量，
    /// resolve 期 right/bottom 翻转（位置 = (container-image) - offset）。side 复用
    /// css-parser BackgroundEdge（left/right=水平，top/bottom=垂直）。
    EdgeOffset(
        zero_css_parser::values::BackgroundEdge,
        Box<BackgroundPositionComputedValue>,
    ),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for BackgroundPositionComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS background-repeat 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum BackgroundRepeatComputedValue {
    /// repeat — 水平和垂直方向都重复。
    Repeat,
    /// repeat-x — 仅水平方向重复。
    RepeatX,
    /// repeat-y — 仅垂直方向重复。
    RepeatY,
    /// no-repeat — 不重复。
    NoRepeat,
    /// space — 均匀分布。
    Space,
    /// round — 缩放后重复。
    Round,
    /// R3926（CSS Backgrounds §3.4 two-keyword）：第一关键字 x 轴、第二关键字 y 轴。
    TwoValue(Box<BackgroundRepeatComputedValue>, Box<BackgroundRepeatComputedValue>),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for BackgroundRepeatComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS background-size 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum BackgroundSizeComputedValue {
    /// auto（默认值）— 背景图片保持原始尺寸。
    Auto,
    /// cover — 缩放图片以完全覆盖容器。
    Cover,
    /// contain — 缩放图片以完整显示在容器内。
    Contain,
    /// 长度值（px）。
    Length(f32),
    /// 百分比值（0-100）。
    Percent(f32),
    /// R3753：math 单值（如 `min(50%, 25%)`），% 相对定位区该维，paint 期解析。
    Calc(zero_css_parser::values::CalcExpr),
    /// 两值语法 `<w> <h>`（CSS Backgrounds §3.9），每维 auto/length/percent/math。
    /// driving：css-backgrounds background-size-013/025/041 等（`auto 100px`/`200px auto`）。
    TwoValue(BgSizeComponentComputed, BgSizeComponentComputed),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for BackgroundSizeComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// background-size 两值语法的单维分量（计算值）。
#[derive(Debug, Clone, PartialEq)]
pub enum BgSizeComponentComputed {
    /// auto。
    Auto,
    /// 长度（px）。
    Length(f32),
    /// 百分比（相对定位区该维）。
    Percent(f32),
    /// R3753：math 分量，% 相对定位区该维，paint 期解析。
    Calc(zero_css_parser::values::CalcExpr),
}

/// CSS background-attachment 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum BackgroundAttachmentComputedValue {
    /// scroll（默认值）— 背景随元素内容滚动。
    Scroll,
    /// fixed — 背景相对于视口固定。
    Fixed,
    /// local — 背景随元素本地内容滚动。
    Local,
}

/// CSS background-clip 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum BackgroundClipComputedValue {
    /// border-box（默认值）— 背景绘制到边框区域外边界。
    BorderBox,
    /// padding-box — 背景绘制到内边距区域外边界。
    PaddingBox,
    /// content-box — 背景绘制到内容区域外边界。
    ContentBox,
    /// text — 背景绘制到文本区域内。
    Text,
    /// border-area（css-backgrounds-4 §2.1）— 背景仅绘制在边框环带内，border 绘制其上。
    /// R3908。
    BorderArea,
}

/// CSS background-origin 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum BackgroundOriginComputedValue {
    /// padding-box（默认值）— 背景定位从内边距区域开始。
    PaddingBox,
    /// border-box — 背景定位从边框区域开始。
    BorderBox,
    /// content-box — 背景定位从内容区域开始。
    ContentBox,
}

// ── CSS Border Image 计算值类型 ──────────────────────────────────────────

/// CSS border-image-source 计算值。
#[derive(Debug, Clone, PartialEq)]
pub enum BorderImageSourceComputedValue {
    /// none（默认值）。
    None,
    /// url(<string>)。
    Url(String),
    /// 渐变函数（linear/radial/conic-gradient，同 BackgroundImageComputedValue）。
    Gradient(zero_css_parser::values::GradientValue),
    /// filter(<image>, <filter-value-list>?) 图像函数（filter-effects-1
    /// #FilterCSSImageValue，R5024）。滤镜列表空 = 无滤镜等价内层图像。
    Filtered {
        /// 被滤镜的内层图像（url / gradient / 嵌套 filter）。
        image: Box<BorderImageSourceComputedValue>,
        /// 滤镜函数列表（filter 属性同一语义）。
        filters: Vec<super::FilterComputedValue>,
    },
    /// image(rgba(0, 0, 0, 0)) — light-dark() 支内 none 的 computed 展开
    ///（css-color-5 #valdef-light-dark-none，同 BackgroundImageComputedValue::TransparentImage）。
    TransparentImage,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for BorderImageSourceComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

impl BorderImageSourceComputedValue {
    /// filter() 包裹时返回内层图像引用，否则返回自身（paint 侧递归剥壳用）。
    pub fn inner(&self) -> &BorderImageSourceComputedValue {
        match self {
            BorderImageSourceComputedValue::Filtered { image, .. } => image,
            other => other,
        }
    }
}

/// CSS border-image-slice 单个分量的计算值。
#[derive(Debug, Clone, PartialEq)]
pub enum BorderImageSliceComputedComponent {
    /// 数字值。
    Number(f32),
    /// 百分比值。
    Percent(f32),
}

/// CSS border-image-slice 计算值。
#[derive(Debug, Clone, PartialEq)]
pub struct BorderImageSliceComputedValue {
    /// 顶部。
    pub top: BorderImageSliceComputedComponent,
    /// 右侧。
    pub right: BorderImageSliceComputedComponent,
    /// 底部。
    pub bottom: BorderImageSliceComputedComponent,
    /// 左侧。
    pub left: BorderImageSliceComputedComponent,
    /// 是否填充。
    pub fill: bool,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for BorderImageSliceComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS border-image-width 单个分量的计算值。
#[derive(Debug, Clone, PartialEq)]
pub enum BorderImageWidthComputedComponent {
    /// auto。
    Auto,
    /// 数字（倍数）。
    Number(f32),
    /// 长度值。
    Length(f32),
    /// 百分比值。
    Percent(f32),
}

/// CSS border-image-width 计算值。
#[derive(Debug, Clone, PartialEq)]
pub struct BorderImageWidthComputedValue {
    /// 顶部。
    pub top: BorderImageWidthComputedComponent,
    /// 右侧。
    pub right: BorderImageWidthComputedComponent,
    /// 底部。
    pub bottom: BorderImageWidthComputedComponent,
    /// 左侧。
    pub left: BorderImageWidthComputedComponent,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for BorderImageWidthComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS border-image-repeat 模式的计算值。
#[derive(Debug, Clone, PartialEq)]
pub enum BorderImageRepeatComputedMode {
    /// stretch（默认）。
    Stretch,
    /// repeat。
    Repeat,
    /// round。
    Round,
    /// space。
    Space,
}

/// CSS border-image-repeat 计算值。
#[derive(Debug, Clone, PartialEq)]
pub struct BorderImageRepeatComputedValue {
    /// 水平方向。
    pub horizontal: BorderImageRepeatComputedMode,
    /// 垂直方向。
    pub vertical: BorderImageRepeatComputedMode,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for BorderImageRepeatComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS border-image-outset 单个分量的计算值。
#[derive(Debug, Clone, PartialEq)]
pub enum BorderImageOutsetComputedComponent {
    /// 数字（倍数）。
    Number(f32),
    /// 长度值。
    Length(f32),
}

/// CSS border-image-outset 计算值。
#[derive(Debug, Clone, PartialEq)]
pub struct BorderImageOutsetComputedValue {
    /// 顶部。
    pub top: BorderImageOutsetComputedComponent,
    /// 右侧。
    pub right: BorderImageOutsetComputedComponent,
    /// 底部。
    pub bottom: BorderImageOutsetComputedComponent,
    /// 左侧。
    pub left: BorderImageOutsetComputedComponent,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for BorderImageOutsetComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS list-style-image 计算值。
#[derive(Debug, Clone, PartialEq)]
pub enum ListStyleImageComputedValue {
    /// none（默认值）。
    None,
    /// url(<string>)。
    Url(String),
    /// image-set(…) 选中源展开前的 AST 暂存（css-images-4 #image-set-notation，
    /// https://drafts.csswg.org/css-images-4/#image-set-notation）——绘制/串化期按
    /// 选中 url 消费（同 BackgroundImageComputedValue::ImageSet 面）。
    ImageSet(zero_css_parser::values::ImageSetValue),
    /// image(rgba(0, 0, 0, 0)) — light-dark() 支内 none 的 computed 展开
    ///（css-color-5 #valdef-light-dark-none，同 BackgroundImageComputedValue::TransparentImage）。
    TransparentImage,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for ListStyleImageComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS mask-clip / mask-origin 的 `<geometry-box>` 计算值（css-masking-1 §5.4/§5.5；
/// mask-clip 额外收 `no-clip`）。与 background-clip/origin 的 box 枚举独立——
/// masking 侧含 SVG 几何盒（fill/stroke/view-box）且 no-clip 仅 mask-clip 有。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum MaskGeometryBoxComputedValue {
    /// border-box（默认）。
    BorderBox,
    /// padding-box。
    PaddingBox,
    /// content-box。
    ContentBox,
    /// margin-box。
    MarginBox,
    /// fill-box。
    FillBox,
    /// stroke-box。
    StrokeBox,
    /// view-box。
    ViewBox,
}

/// CSS mask-clip 计算值（css-masking-1 §5.4）。
#[derive(Debug, Clone, PartialEq)]
pub enum MaskClipComputedValue {
    /// `<geometry-box>`。
    Box(MaskGeometryBoxComputedValue),
    /// no-clip——不裁剪（无对应背景值）。
    NoClip,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for MaskClipComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS mask-composite 计算值（css-masking-1 §5.6 合成算子）。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum MaskCompositeComputedValue {
    /// add（默认）——源上层。
    Add,
    /// subtract——源减去下层。
    Subtract,
    /// intersect——交集。
    Intersect,
    /// exclude——非重叠部分。
    Exclude,
}
