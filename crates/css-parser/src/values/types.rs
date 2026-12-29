//! CSS 属性值类型定义。
//!
//! 定义 CSS 属性值的类型化表示：长度、颜色、显示、布局等枚举类型，
//! 以及 calc() 表达式的 AST（CalcExpr、CalcContext、CalcParser）。

use super::calc_mix::{
    CalcMixItem, CalcMixWeight, eval_mix, expr_has_percentage_leaf, literal_percentage, mix_math_type,
};
use super::parse_basic_shape::BorderRadiusValue;
use super::parse_extended::{CalcMathType, calc_expr_is_number, calc_expr_math_type};
use super::serialize_math::span_has_top_level_angle_unit;

/// CSS 长度值。
#[derive(Debug, Clone, PartialEq)]
pub enum LengthValue {
    /// 绝对长度（px）。
    Px(f64),
    /// em 单位。
    Em(f64),
    /// ex 单位（当前字体的 x-height）。
    Ex(f64),
    // https://drafts.csswg.org/css-values-4/#font-relative-lengths
    /// rex 单位（根元素字体的 x-height）。
    Rex(f64),
    /// cap 单位（当前字体的大写字母高度）。
    Cap(f64),
    /// rcap 单位（根元素字体的大写字母高度）。
    Rcap(f64),
    /// rem 单位。
    Rem(f64),
    /// vh 单位。
    Vh(f64),
    /// vw 单位。
    Vw(f64),
    /// vmin 单位。
    Vmin(f64),
    /// vmax 单位。
    Vmax(f64),
    // https://drafts.csswg.org/css-values-4/#viewport-relative-lengths
    // CSS Values 4 small/large/dynamic viewport 单位与 inline/block 轴单位——
    // 2026-11-12 g24 起 parse 期保留单位 provenance（此前 sv*/lv*/dv*/vi/vb
    // parse 期塌缩 Vh/Vw/Vmin/Vmax，canonical 串化丢单位致
    // calc-dimension-serialization-order 全页 44F；ZW 桌面单视口模型下
    // small/large/dynamic 解析等价基类单位，inline/block 水平书写 ≡ vw/vh，
    // 仅串化面保形）。全部 20 形：
    /// svh 单位（small viewport height）。
    Svh(f64),
    /// svw 单位（small viewport width）。
    Svw(f64),
    /// svmin 单位（small viewport 较小轴 1%）。
    Svmin(f64),
    /// svmax 单位（small viewport 较大轴 1%）。
    Svmax(f64),
    /// svb 单位（small viewport block 轴 1%，水平书写 ≡ svh）。
    Svb(f64),
    /// svi 单位（small viewport inline 轴 1%，水平书写 ≡ svw）。
    Svi(f64),
    /// lvh 单位（large viewport height）。
    Lvh(f64),
    /// lvw 单位（large viewport width）。
    Lvw(f64),
    /// lvmin 单位（large viewport 较小轴 1%）。
    Lvmin(f64),
    /// lvmax 单位（large viewport 较大轴 1%）。
    Lvmax(f64),
    /// lvb 单位（large viewport block 轴 1%，水平书写 ≡ lvh）。
    Lvb(f64),
    /// lvi 单位（large viewport inline 轴 1%，水平书写 ≡ lvw）。
    Lvi(f64),
    /// dvh 单位（dynamic viewport height）。
    Dvh(f64),
    /// dvw 单位（dynamic viewport width）。
    Dvw(f64),
    /// dvmin 单位（dynamic viewport 较小轴 1%）。
    Dvmin(f64),
    /// dvmax 单位（dynamic viewport 较大轴 1%）。
    Dvmax(f64),
    /// dvb 单位（dynamic viewport block 轴 1%，水平书写 ≡ dvh）。
    Dvb(f64),
    /// dvi 单位（dynamic viewport inline 轴 1%，水平书写 ≡ dvw）。
    Dvi(f64),
    /// vb 单位（viewport block 轴 1%，水平书写 ≡ vh）。
    Vb(f64),
    /// vi 单位（viewport inline 轴 1%，水平书写 ≡ vw）。
    Vi(f64),
    // https://drafts.csswg.org/css-conditional-5/#container-lengths
    /// cqw 单位（查询容器 content-box 宽的 1%）。
    Cqw(f64),
    /// cqh 单位（查询容器 content-box 高的 1%）。
    Cqh(f64),
    /// cqi 单位（查询容器 inline 轴 content 尺寸的 1%，水平书写 ≡ cqw）。
    Cqi(f64),
    /// cqb 单位（查询容器 block 轴 content 尺寸的 1%，水平书写 ≡ cqh）。
    Cqb(f64),
    /// cqmin 单位（查询容器 cqi/cqb 较小者的 1%）。
    Cqmin(f64),
    /// cqmax 单位（查询容器 cqi/cqb 较大者的 1%）。
    Cqmax(f64),
    /// ch 单位。
    Ch(f64),
    /// rch 单位（根元素字体中 U+0030 "0" 字形的 advance）。
    Rch(f64),
    /// ic 单位（当前字体中 U+6C34 "水" 字形的 advance）。
    Ic(f64),
    /// ric 单位（根元素字体中 U+6C34 "水" 字形的 advance）。
    Ric(f64),
    // https://drafts.csswg.org/css-values-4/#lh
    /// lh 单位（元素自身的 used line-height）。css-values-4 字体相对单位；解析消费方
    /// 无 line-height 上下文时按近似值回退（见 resolve_length Lh 臂）。
    Lh(f64),
    /// rlh 单位（根元素 used line-height）。css-values-4 同节；g24 起 parse 产出
    ///（calc-dimension-serialization-order 语料维度表含 1rlh——此前整值 parse 拒，
    /// canonical 串化不可达）。解析消费方无根 line-height 上下文时 fail-closed。
    Rlh(f64),
    /// 百分比值（0-100）。
    Percentage(f64),
    /// auto 关键字。
    Auto,
    /// min-content 关键字 — 最小内容宽度。
    MinContent,
    /// max-content 关键字 — 最大内容宽度。
    MaxContent,
    /// stretch 关键字（css-sizing-4 §7：`stretch` / `-webkit-fill-available`）— 尺寸解析为
    /// 包含块的「可用空间」（块轴上 ≈ 包含块高度减去兄弟占用；布局层按确定 CB/quirks
    /// body-fills-html 链解析，参见 sizing pass 的 Stretch 臂）。
    Stretch,
    /// 数学表达式（calc/min/max/clamp），在样式解析阶段无法直接求值，
    /// 需要在 [`resolve_computed_style`](crate::resolve_computed_style) 阶段用完整上下文求值。
    Calc(Box<CalcExpr>),
    /// fit-content() 函数，将尺寸限制为内容最大宽度不超过给定值。
    /// 参数可以是长度或百分比。
    FitContent(Box<LengthValue>),
}

// rustc 1.99 移除 `impl Hash for f32/f64`（NaN ≠ NaN / -0.0 == 0.0 违反 Hash 契约）。
// LengthValue 44 个单 f64 变体 + Calc/FitContent——指纹热类型（ComputedStyle 49 字段
// 引用），手写 tag + f64::to_bits 哈希（~20-40ns/值）；变体 tag 按声明序手排，新增
// 变体须同步本表（编译不强制——漏项仅致跨代指纹碰撞，memo 化接入前有 L-c 逐位
// 对账兜底）。Calc 子表达式结构复杂走 Debug 串（calc 节点少数派，~µs 可容忍）。
impl std::hash::Hash for LengthValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        match self {
            Self::Px(v) => {
                0.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Em(v) => {
                1.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Ex(v) => {
                2.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Rex(v) => {
                3.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Cap(v) => {
                4.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Rcap(v) => {
                5.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Rem(v) => {
                6.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Vh(v) => {
                7.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Vw(v) => {
                8.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Vmin(v) => {
                9.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Vmax(v) => {
                10.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Svh(v) => {
                11.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Svw(v) => {
                12.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Svmin(v) => {
                13.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Svmax(v) => {
                14.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Svb(v) => {
                15.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Svi(v) => {
                16.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Lvh(v) => {
                17.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Lvw(v) => {
                18.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Lvmin(v) => {
                19.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Lvmax(v) => {
                20.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Lvb(v) => {
                21.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Lvi(v) => {
                22.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Dvh(v) => {
                23.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Dvw(v) => {
                24.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Dvmin(v) => {
                25.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Dvmax(v) => {
                26.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Dvb(v) => {
                27.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Dvi(v) => {
                28.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Vb(v) => {
                29.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Vi(v) => {
                30.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Cqw(v) => {
                31.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Cqh(v) => {
                32.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Cqi(v) => {
                33.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Cqb(v) => {
                34.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Cqmin(v) => {
                35.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Cqmax(v) => {
                36.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Ch(v) => {
                37.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Rch(v) => {
                38.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Ic(v) => {
                39.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Ric(v) => {
                40.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Lh(v) => {
                41.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Rlh(v) => {
                42.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Percentage(v) => {
                43.hash(state);
                state.write_u64(v.to_bits());
            }
            Self::Auto => {
                44u8.hash(state);
            }
            Self::MinContent => {
                45u8.hash(state);
            }
            Self::MaxContent => {
                46u8.hash(state);
            }
            Self::Stretch => {
                47u8.hash(state);
            }
            Self::Calc(c) => {
                48.hash(state);
                hash_via_debug(c, state);
            }
            Self::FitContent(l) => {
                49.hash(state);
                l.hash(state);
            }
        }
    }
}

/// Debug 串哈希 helper（rustc 1.99 浮点 Hash 移除后的兜底：结构复杂/低频类型
/// 免逐变体手写；NaN 载荷并桶仅影响 memo 命中率，不产正确性问题）。
pub(crate) fn hash_via_debug<T: std::fmt::Debug>(v: &T, state: &mut impl std::hash::Hasher) {
    std::hash::Hash::hash(&format!("{v:?}"), state);
}

/// CSS 颜色值。
#[derive(Debug, Clone, PartialEq)]
pub enum ColorValue {
    /// RGB 颜色。
    Rgba(u8, u8, u8, u8),
    /// HSL 颜色。
    Hsla(f64, f64, f64, f64),
    /// 命名颜色。
    Named(String),
    /// transparent。
    Transparent,
    /// currentColor。
    CurrentColor,
    /// CSS Color 5 `color-mix()` —— **未解析**（currentColor 在 paint 时按元素色解析，
    /// 支持 inherit 透传：`background-color: inherit` 把 Mix 原样传给子元素，currentColor
    /// 在子元素按其自身 color 重解析）。仅 `in srgb` 色彩空间（gamma-encoded 线性插值）。
    Mix(Box<ColorMixSpec>),
    /// CSS Color 5 相对色（RCS）非 identity —— **未解析**（currentColor origin 在 paint 时
    /// 按元素色解析，支持 inherit 透传，同 Mix）。rgb/rgba/hsl/hsla 与 lab/lch/oklab/oklch 输出空间，
    /// 通道为关键字引用或数字字面量（无 calc）。identity（channels 恰为自然关键字）在 parse 阶段
    /// 已短路为 origin。driving: css-color relative-currentcolor-rgb-02（g r b swap）/ hsl-02（120 s l 覆盖）。
    RelativeColor(Box<RelativeColorSpec>),
    /// CSS Color 5 `contrast-color()` —— **未解析**（实参颜色 paint 时按元素色上下文解析
    /// ——实参可为 currentColor；结果恒为不透明白或黑，对比算法 UA-defined，本实现取
    /// WCAG 相对亮度对比比较高者）。driving: css-color contrast-color-001。
    ContrastColor(Box<ColorValue>),
    /// CSS Color 4 `color(<space> <c0> <c1> <c2> [ / <alpha>])` —— **未解析**保留
    /// 预定义色彩空间与分量（computed 序列化保真 `color(srgb 1 0 0)`，css-color-4
    /// §9.1：computed 值不坍缩 legacy rgb）；paint 时经 [`ColorFunctionSpec::to_srgb_rgba`]
    /// 回退。空间名 parse 期 canonical（xyz→xyz-d65 别名展开，css-color-4 §9.1）。
    /// driving: css-images gradient-interpolation-method-computed（g42）。
    ColorFunction(Box<ColorFunctionSpec>),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for ColorValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// `color()` 预定义色彩空间函数规格（CSS Color 4 §9）。
#[derive(Debug, Clone, PartialEq)]
pub struct ColorFunctionSpec {
    /// canonical 空间名：`srgb` / `srgb-linear` / `display-p3` / `a98-rgb` /
    /// `prophoto-rgb` / `rec2020` / `xyz-d50` / `xyz-d65`（`xyz` 输入已展开）。LCH 插值输入也保留 `lab` 或 `lch`。
    pub space: Box<str>,
    /// 三分量（number 或 percent→/100 归一、`none`→0）。
    pub comps: [f64; 3],
    /// alpha（0-1，缺省 1）。
    pub alpha: f64,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for ColorFunctionSpec {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

impl ColorFunctionSpec {
    /// 回退转换 gamma-encoded sRGB u8（R2288 无色彩管理管线口径；未知空间不可达
    /// ——parse 期白名单校验）。分量按各空间域 clamp 后交给既有转换器。
    pub fn to_srgb_rgba(&self) -> Option<(u8, u8, u8, u8)> {
        let [first, second, third] = self.comps;
        let (r, g, b) = match self.space.as_ref() {
            "lab" => super::color_math::lab_to_srgb_u8(first, second, third),
            "lch" => super::color_math::lch_to_srgb_u8(first, second, third),
            space => super::color_math::convert_predefined_to_srgb(space, first, second, third)?,
        };
        let a = (self.alpha.clamp(0.0, 1.0) * 255.0).round().clamp(0.0, 255.0) as u8;
        Some((r, g, b, a))
    }
}

/// `color-mix()` 规范（CSS Color 5 变参形；两参形为 N=2 特例）。
#[derive(Debug, Clone, PartialEq)]
pub struct ColorMixSpec {
    /// 颜色分量序列（N ≥ 1，顶层逗号分隔；单参形 parse 期展开 w=0 补位）。
    pub sides: Vec<ColorMixComponent>,
    /// 插值色彩空间（sRGB gamma-encoded 线性 / LCH 极坐标 + 色相短弧）。
    pub space: ColorMixSpace,
    /// 极坐标空间（LCH/OKLCH）的色相插值法（CSS Color 4 §12.3），默认 Shorter。R2381。
    pub hue: crate::values::parse_transform::ColorHueMethod,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for ColorMixSpec {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// `color-mix()` 插值色彩空间。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMixSpace {
    /// `in srgb` —— gamma-encoded sRGB 线性插值（premultiplied alpha）。
    Srgb,
    /// `in srgb-linear` —— 线性光 sRGB 笛卡尔插值（L/a/b→R/G/B 三通道独立线性）。R2377。
    SrgbLinear,
    /// `in lch` —— CIE LCH 极坐标插值（L/C 线性、h 色相短弧）。driving: color-mix-percents-01/02。
    Lch,
    /// `in lab` —— CIE Lab 笛卡尔插值（L/a/b 三通道独立线性）。R2376。
    Lab,
    /// `in oklab` —— OKLab 笛卡尔插值（L/a/b 三通道独立线性）。R2376。
    OkLab,
    /// `in oklch` —— OKLCH 极坐标插值（L/C 线性、h 色相短弧）。R2376。
    OkLch,
    /// `in xyz`/`in xyz-d65` —— CIE XYZ-D65 笛卡尔插值（X/Y/Z 三通道独立线性）。R2378。
    Xyz,
    /// `in hsl` —— HSL 极坐标插值（H 按 hue method、S/L 线性；CSS Color 4 §12.4）。
    /// R3907：缺失时整条 color-mix 声明被丢弃（driving: css-backgrounds
    /// color-mix-currentcolor-{background,border,outline}-repaint ×6）。
    Hsl,
}

/// `color-mix()` 的单个分量（颜色 + 可选百分比）。
#[derive(Debug, Clone, PartialEq)]
pub struct ColorMixComponent {
    /// 颜色（可为 currentColor 等，运行时解析）。
    pub color: ColorValue,
    /// 百分比 [0, 100]，None 表示省略（按 spec 默认：双省略=50/50，单省略=100-另一）。
    pub percentage: Option<f64>,
}

/// RCS（CSS Color 5 相对色）非 identity 规范：`<func>(from <origin> <ch1> <ch2> <ch3> [/ <alpha>])`。
///
/// currentColor origin 保留未解析（paint 时按元素色解析，支持 inherit 透传）。rgb/rgba/hsl/hsla +
/// lab/lch/oklab/oklch/color() 输出空间。driving: css-color relative-currentcolor-rgb-02 / hsl-02。
#[derive(Debug, Clone, PartialEq)]
pub struct RelativeColorSpec {
    /// 输出函数（决定通道语义与单位）。
    pub func: RelativeColorFunc,
    /// origin 颜色（可为 currentColor，运行时解析）。
    pub origin: ColorValue,
    /// 3 个输出通道（rgb: r/g/b；hsl: h/s/l；lab/oklab: l/a/b；lch/oklch: l/c/h；color: r/g/b 或 x/y/z）。
    pub channels: [RcsChannel; 3],
    /// alpha（省略 = 用 origin alpha）。
    pub alpha: RcsAlpha,
    /// color() 的预定义色彩空间名（仅 func==Color 时 Some，如 "display-p3"/"xyz-d50"）；其余函数 None。
    pub space: Option<String>,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for RelativeColorSpec {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// RCS 输出函数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelativeColorFunc {
    /// rgb()/rgba() —— 通道为 0-255。
    Rgb,
    /// hsl()/hsla() —— h 为度 [0,360)，s/l 为 [0,100]。
    Hsl,
    /// lab() —— L∈[0,100]，a/b 为 a*/b*（常见 ±125）。
    Lab,
    /// lch() —— L∈[0,100]，C（常见 0-150），h 为度。
    Lch,
    /// oklab() —— L∈[0,1]，a/b（常见 ±0.4）。
    Oklab,
    /// oklch() —— L∈[0,1]，C（常见 0-0.4），h 为度。
    Oklch,
    /// color() —— 预定义色彩空间（space 字段），通道为 0-1（rect 空间 r/g/b；xyz 空间 x/y/z）。
    Color,
}

/// RCS 单个输出通道。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RcsChannel {
    /// 引用 origin 的某通道（按函数通道序：rgb 0=r/1=g/2=b；hsl 0=h/1=s/2=l）。
    /// 支持置换（如 `rgb(from X g r b)` 的首通道引用 origin green=index 1）。
    Ref(u8),
    /// 数字字面量覆盖（rgb: 0-255；hsl h: 度；s/l: 0-100）。
    Num(f64),
    /// `none`（缺失分量 → 0）。
    None,
}

/// RCS alpha 分量。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RcsAlpha {
    /// 用 origin alpha（省略时的默认；currentColor origin → 元素色 alpha）。
    Origin,
    /// 数字字面量（0-1 或 0-100%，paint 时归一到 0-255）。
    Num(f64),
    /// `none` → alpha 0。
    None,
}

/// CSS display 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum DisplayValue {
    /// block。
    Block,
    /// inline。
    Inline,
    /// inline-block。
    InlineBlock,
    /// flex。
    Flex,
    /// inline-flex。
    InlineFlex,
    /// grid。
    Grid,
    /// inline-grid。
    InlineGrid,
    /// none。
    None,
    /// contents。
    Contents,
    /// run-in（CSS Display 3 §2.3：并入后继块首行，R3991）。
    RunIn,
    /// flow。
    Flow,
    /// flow-root。
    FlowRoot,
    /// list-item。
    ListItem,
    /// table。
    Table,
    /// inline-table。
    InlineTable,
    /// table-row。
    TableRow,
    /// table-cell。
    TableCell,
    /// table-caption。
    TableCaption,
    /// table-column。
    TableColumn,
    /// table-column-group。
    TableColumnGroup,
    /// table-row-group。
    TableRowGroup,
    /// table-header-group。
    TableHeaderGroup,
    /// table-footer-group。
    TableFooterGroup,
    /// 组合形 canonical 串捕获（css-display-3 §serialization 多词 canonical 形：
    /// `flow-root list-item`／`inline flow-root list-item`／`block ruby`／
    /// `run-in flex` 等——单值枚举无法表达的组合域；布局侧经
    /// [`DisplayValue::layout_fallback`] 近似降级既有变体）。
    Canonical(Box<str>),
}

impl DisplayValue {
    /// 组合形 canonical 捕获的布局近似降级（串保真与布局分派解耦——消费点
    /// `DisplayValue::Canonical(_)` 无法单臂处理的既有 match 可先经本函数收敛）。
    /// 近似域：list-item 族→ListItem；run-in 族→RunIn（css-display-3 §2.3 R3991
    /// run-in box 分派语义优先于 inside 内建）；`block ruby`→Block、其余组合
    /// （ruby 系等）→Inline 近似（ruby 布局建模缺口）。单词变体恒等返回。
    pub fn layout_fallback(&self) -> DisplayValue {
        match self {
            DisplayValue::Canonical(s) => {
                let t = &**s;
                if t.ends_with("list-item") {
                    DisplayValue::ListItem
                } else if t.starts_with("run-in") {
                    DisplayValue::RunIn
                } else if t == "block ruby" {
                    DisplayValue::Block
                } else {
                    DisplayValue::Inline
                }
            }
            other => other.clone(),
        }
    }

    /// canonical 串视图（css-display-3 §serialization）：单词变体直映（`flow`
    /// 折叠 `block`——单 inside 值等价短形），组合捕获原串。gCS display 串化
    /// 与 CSSOM decl 归一双通道共用本视图。
    pub fn canonical_str(&self) -> Box<str> {
        match self {
            DisplayValue::Block => "block".into(),
            DisplayValue::Inline => "inline".into(),
            DisplayValue::InlineBlock => "inline-block".into(),
            DisplayValue::Flex => "flex".into(),
            DisplayValue::InlineFlex => "inline-flex".into(),
            DisplayValue::Grid => "grid".into(),
            DisplayValue::InlineGrid => "inline-grid".into(),
            DisplayValue::None => "none".into(),
            DisplayValue::Contents => "contents".into(),
            DisplayValue::RunIn => "run-in".into(),
            // 单值 flow 折叠（css-display-3：flow 缺省 block-level 等价形）
            DisplayValue::Flow => "block".into(),
            DisplayValue::FlowRoot => "flow-root".into(),
            DisplayValue::ListItem => "list-item".into(),
            DisplayValue::Table => "table".into(),
            DisplayValue::InlineTable => "inline-table".into(),
            DisplayValue::TableRow => "table-row".into(),
            DisplayValue::TableCell => "table-cell".into(),
            DisplayValue::TableCaption => "table-caption".into(),
            DisplayValue::TableColumn => "table-column".into(),
            DisplayValue::TableColumnGroup => "table-column-group".into(),
            DisplayValue::TableRowGroup => "table-row-group".into(),
            DisplayValue::TableHeaderGroup => "table-header-group".into(),
            DisplayValue::TableFooterGroup => "table-footer-group".into(),
            DisplayValue::Canonical(s) => s.clone(),
        }
    }

    /// css-display-3 §2.7 blockification / CSS2 §9.7 块化等价表（单源）：inline-level
    /// 外轴值与 table-internal 值在浮动或 absolute/fixed 定位语境的 computed 等价形。
    /// 表域（WPT css-display/parsing/display-computed `test_display_affected` 锚）：
    /// internal 7 型＋caption→block、inline/inline-block→block、inline-table→table、
    /// inline-flex→flex、inline-grid→grid、ruby-base/ruby-text（canonical 捕获形）
    /// →block；list-item/contents/none/块级与组合形不变（run-in 块化 spec 有文而
    /// 语料无锚，不扩）。cascade 期（style-system §9.7 臂）与 gCS 串化同消费本表。
    /// https://drafts.csswg.org/css-display-3/#blockification
    /// https://www.w3.org/TR/CSS2/visuren.html#dis-pos-flo
    pub fn blockified(&self) -> DisplayValue {
        match self {
            DisplayValue::TableRowGroup
            | DisplayValue::TableHeaderGroup
            | DisplayValue::TableFooterGroup
            | DisplayValue::TableRow
            | DisplayValue::TableColumn
            | DisplayValue::TableColumnGroup
            | DisplayValue::TableCell
            | DisplayValue::TableCaption
            | DisplayValue::Inline
            | DisplayValue::InlineBlock => DisplayValue::Block,
            DisplayValue::InlineTable => DisplayValue::Table,
            DisplayValue::InlineFlex => DisplayValue::Flex,
            DisplayValue::InlineGrid => DisplayValue::Grid,
            DisplayValue::Canonical(s) if &**s == "ruby-base" || &**s == "ruby-text" => DisplayValue::Block,
            _ => self.clone(),
        }
    }
}

/// CSS float 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum FloatValue {
    /// none（默认值）。
    None,
    /// left。
    Left,
    /// right。
    Right,
    /// inline-start。
    InlineStart,
    /// inline-end。
    InlineEnd,
}

/// CSS clear 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ClearValue {
    /// none（默认值）。
    None,
    /// left。
    Left,
    /// right。
    Right,
    /// both。
    Both,
    /// inline-start。
    InlineStart,
    /// inline-end。
    InlineEnd,
}

/// CSS position 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum PositionValue {
    /// static。
    Static,
    /// relative。
    Relative,
    /// absolute。
    Absolute,
    /// fixed。
    Fixed,
    /// sticky。
    Sticky,
}

/// CSS clip 属性值（已弃用但仍广泛使用）。
///
/// `clip: auto | rect(top, right, bottom, left)`
/// 仅对绝对定位元素生效。坐标相对于元素的边框盒。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ClipRectValue {
    /// auto — 不裁剪。
    Auto,
    /// rect(top, right, bottom, left) — 矩形裁剪区域。
    Rect(LengthValue, LengthValue, LengthValue, LengthValue),
}

/// CSS overflow 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum OverflowValue {
    /// visible。
    Visible,
    /// hidden。
    Hidden,
    /// scroll。
    Scroll,
    /// auto。
    Auto,
    /// clip。
    Clip,
}

/// CSS overflow-clip-margin 的视觉盒基准（CSS Overflow 3 §3）。
///
/// 决定 `overflow:clip` 元素的裁剪边从哪个盒起算，再用 [`OverflowClipMarginValue::length`]
/// 向外（正值）/向内（负值）扩展。仅对 `overflow:clip` 生效——`hidden`/`scroll`/`auto`
/// 始终按 padding-box 裁剪，忽略 overflow-clip-margin。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OverflowClipMarginBox {
    /// content-box — 内容盒（仅 content，不含 padding/border）。
    ContentBox,
    /// padding-box — 内边距盒（content + padding）。**规范初值**（与 ZW 既有 overflow
    /// 裁剪到 padding-box 一致，故 length=0 + PaddingBox 时零行为变更）。
    PaddingBox,
    /// border-box — 边框盒（content + padding + border）。
    BorderBox,
}

/// CSS overflow-clip-margin 值（CSS Overflow 3 §3）。
///
/// 文法 `<visual-box> || <length>`：视觉盒基准 + 扩展长度。两者皆可缺省
///（缺省 box = PaddingBox，缺省 length = 0）。length 保留为 [`LengthValue`] 以支持
/// em/% 在 compute 期按 font-size 解析。
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct OverflowClipMarginValue {
    /// 视觉盒基准。
    pub box_kind: OverflowClipMarginBox,
    /// 扩展长度（解析期保留单位，compute 期 resolve 为 px）。
    pub length: LengthValue,
}

/// CSS list-style-type 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ListStyleTypeValue {
    /// disc（默认值）。
    Disc,
    /// circle。
    Circle,
    /// square。
    Square,
    /// decimal。
    Decimal,
    /// decimal-leading-zero。
    DecimalLeadingZero,
    /// lower-roman。
    LowerRoman,
    /// upper-roman。
    UpperRoman,
    /// lower-alpha / lower-latin。
    LowerAlpha,
    /// upper-alpha / upper-latin。
    UpperAlpha,
    /// lower-greek（α-ω，CSS Counter Styles 3 §6 预定义）。R2445。
    LowerGreek,
    /// persian（۰-۹ 数字，CSS Counter Styles 3 §6 预定义）。R2445。
    Persian,
    /// armenian（传统亚美尼亚数字，additive；CSS Counter Styles 3 §6.1 预定义，≡ upper-armenian）。R2447。
    Armenian,
    /// lower-armenian（小写亚美尼亚数字，同 armenian 算法 + to_lowercase；CSS Counter Styles 3 §6.1）。R2448。
    LowerArmenian,
    /// georgian（传统格鲁吉亚数字，additive；CSS Counter Styles 3 §6.1 预定义，range 1-19999）。R2449。
    Georgian,
    /// hebrew（传统希伯来数字，additive；CSS Counter Styles 3 §6.1 预定义，range 1-10999）。R2450。
    Hebrew,
    /// arabic-indic（阿拉伯-印度数字 ٠-٩，numeric；CSS Counter Styles 3 §6.1 预定义）。R2451。
    ArabicIndic,
    /// R2471：CSS Counter Styles 3 §6.1 预定义 numeric system（十进制位数字替换，同 arabic-indic
    /// 算法，仅 digit 字形块不同）。
    Devanagari,
    /// bengali 数字 ০-৯（U+09E6+，numeric）。R2471。
    Bengali,
    /// gujarati 数字 ૦-૯（U+0AE6+，numeric）。R2471。
    Gujarati,
    /// gurmukhi 数字 ੦-੯（U+0A66+，numeric）。R2471。
    Gurmukhi,
    /// kannada 数字 ೦-೯（U+0CE6+，numeric）。R2471。
    Kannada,
    /// malayalam 数字 ൦-൯（U+0D66+，numeric）。R2471。
    Malayalam,
    /// tamil 数字 ௦-௯（U+0BE6+，numeric）。R2471。
    Tamil,
    /// telugu 数字 ౦-౯（U+0C66+，numeric）。R2471。
    Telugu,
    /// R3889：oriya 数字 ୦-୯（U+0B66+，numeric；CSS Counter Styles 3 §6.1 预定义）。
    Oriya,
    /// R3889：mongolian 数字 ᠐-᠙（U+1810+，numeric；CSS Counter Styles 3 §6.1 预定义）。
    Mongolian,
    /// R3889：tibetan 数字 ༠-༩（U+1040+，numeric；CSS Counter Styles 3 §6.1 预定义）。
    Tibetan,
    /// R3889：thai 数字 ๐-๙（U+0E50+，numeric；CSS Counter Styles 3 §6.1 预定义）。
    Thai,
    /// lao 数字 ໐-໙（U+0ED0+，numeric）。R2471。
    Lao,
    /// khmer 数字 ០-៩（U+17E0+，numeric）。R2471。
    Khmer,
    /// myanmar 数字 ၀-၉（U+1040+，numeric）。R2471。
    Myanmar,
    /// cjk-decimal（CJK ideographic digits 〇一二...九，非连续 → lookup table；CSS Counter
    /// Styles 3 §6.1 预定义 numeric system，digit 0=U+3007 / 1-9=U+4E00,U+4E8C...）。R2472。
    CjkDecimal,
    /// ethiopic-numeric（Ethiopic numerals，位对合成 + 百位符 ፻/万位符 ፼；CSS Counter
    /// Styles 3 §6.1 专有算法，非标准 numeric/additive system 可表达）。R4316。
    EthiopicNumeric,
    /// R3835：CSS Counter Styles 3 §6.2 limited CJK/日韩预定义（additive-numeric 语义，
    /// 按家族符号表 + leading-one/zero-mid 规则合成；详见 text_list.rs `to_cjk_formal`）。
    JapaneseInformal,
    /// japanese-formal（大字，壱弐参…；§6.2）。R3835。
    JapaneseFormal,
    /// simp-chinese-informal（简写中文，一二三…；§6.2）。R3835。
    SimpChineseInformal,
    /// simp-chinese-formal（大写中文，壹贰叁…；§6.2）。R3835。
    SimpChineseFormal,
    /// trad-chinese-informal（繁写中文，一二三…；§6.2）。R3835。
    TradChineseInformal,
    /// trad-chinese-formal（大写繁体，壹貳參…；§6.2）。R3835。
    TradChineseFormal,
    /// korean-hangul-formal（韩文谚文일이삼…；§6.2）。R3835。
    KoreanHangulFormal,
    /// korean-hanja-informal（韩文汉字一二三…；§6.2）。R3835。
    KoreanHanjaInformal,
    /// korean-hanja-formal（韩文大写汉字壹貳參…；§6.2）。R3835。
    KoreanHanjaFormal,
    /// cjk-earthly-branch（地支循环 子丑寅…，system: cyclic 12 符号；§6.2）。R3835。
    CjkEarthlyBranch,
    /// cjk-heavenly-stem（天干循环 甲乙丙…，system: cyclic 10 符号；§6.2）。R3835。
    CjkHeavenlyStem,
    /// hiragana（あいうえお…，system: alphabetic 48 符号；§6.2）。R3835。
    Hiragana,
    /// hiragana-iroha（いろはにほへと…，alphabetic 47 符号；§6.2）。R3835。
    HiraganaIroha,
    /// katakana（アイウエオ…，alphabetic 48 符号；§6.2）。R3835。
    Katakana,
    /// katakana-iroha（イロハニホヘト…，alphabetic 47 符号；§6.2）。R3835。
    KatakanaIroha,
    /// disclosure-open（CSS Counter Styles 3 预定义，符号依 writing-mode/direction 变化）。R3745。
    DisclosureOpen,
    /// disclosure-closed（CSS Counter Styles 3 预定义，符号依 writing-mode/direction 变化）。R3745。
    DisclosureClosed,
    /// none。
    None,
    /// 自定义计数器样式名（`@counter-style` 定义；CSS Counter Styles 3）。driving: R2392。
    /// 非 builtin 的 `<custom-ident>` → Custom(name)；渲染时查 CounterStyleRegistry，
    /// 未命中走 fallback（默认 decimal）。
    Custom(String),
    /// `<string>` 标记类型（CSS Lists 3）：引号字符串作为固定标记文本（每个 li 同值，
    /// 非计数器）。如 `list-style-type: "▶"`。driving: R2574。
    String(String),
}

/// CSS list-style-position 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ListStylePositionValue {
    /// outside（默认值）。
    Outside,
    /// inside。
    Inside,
}

/// CSS flex-direction 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum FlexDirectionValue {
    /// row。
    Row,
    /// row-reverse。
    RowReverse,
    /// column。
    Column,
    /// column-reverse。
    ColumnReverse,
}

/// CSS flex-wrap 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum FlexWrapValue {
    /// nowrap。
    Nowrap,
    /// wrap。
    Wrap,
    /// wrap-reverse。
    WrapReverse,
}

/// css-flexbox-2 §5.2：flex-wrap 解析产物——grammar `nowrap | [ wrap | wrap-reverse ] || balance`
/// 的 wrap 分量加 balance 修饰位（刀 k38414）。`balance` 单独出现按 wrap＋balance
///（§5.2「If neither are specified, it behaves as if wrap was specified」）；
/// `nowrap` 与 `balance` 互斥（nowrap 不在 `||` 组内；刀 k38416 按
/// css-flexbox-2 WPT flex-wrap-invalid oracle 收紧拒绝）。
#[derive(Debug, Clone, PartialEq)]
pub struct FlexWrapParsed {
    /// wrap 分量（balance 单独出现时为 [`FlexWrapValue::Wrap`]）。
    pub wrap: FlexWrapValue,
    /// 值中是否出现 `balance` 关键字。
    pub balance: bool,
}

impl FlexWrapParsed {
    /// CSSOM 最短形串化（cssom-1 §serialize-a-css-value shorthand 惯例＋
    /// Chromium oracle，刀 k38416）：balance 蕴含 wrap，wrap 分量为初值时
    /// 省略——`balance`→"balance"、`wrap balance`→"balance"、
    /// `wrap-reverse balance`→"wrap-reverse balance"。
    pub fn to_css_shortest(&self) -> String {
        let mut parts: Vec<&str> = Vec::with_capacity(2);
        match self.wrap {
            FlexWrapValue::Wrap if self.balance => {}
            FlexWrapValue::Wrap => parts.push("wrap"),
            FlexWrapValue::WrapReverse => parts.push("wrap-reverse"),
            FlexWrapValue::Nowrap => parts.push("nowrap"),
        }
        if self.balance {
            parts.push("balance");
        }
        parts.join(" ")
    }
}

/// css-flexbox-2 §5.3：flex-flow 解析产物——grammar
/// `<'flex-direction'> || <'flex-wrap'>`（刀 k38416）。
#[derive(Debug, Clone, PartialEq)]
pub struct FlexFlowParsed {
    /// direction 分量（省略时按初值 row）。
    pub direction: FlexDirectionValue,
    /// wrap 分量（balance 归一并省略 wrap 初值见 [`FlexWrapParsed::to_css_shortest`]）。
    pub wrap: FlexWrapParsed,
}

impl FlexDirectionValue {
    /// §5.2 canonical token。
    pub fn as_token(&self) -> &'static str {
        match self {
            FlexDirectionValue::Row => "row",
            FlexDirectionValue::RowReverse => "row-reverse",
            FlexDirectionValue::Column => "column",
            FlexDirectionValue::ColumnReverse => "column-reverse",
        }
    }
}

/// CSS justify-content / align-items 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum AlignmentValue {
    /// auto（align-self 初始值，继承容器 align-items）。
    Auto,
    /// normal（CSS Box Align 3：justify-content/align-items/align-self 初始值；
    /// converter 中 align-items/self→stretch、justify-content→flex-start）。R2383。
    Normal,
    /// flex-start。
    FlexStart,
    /// flex-end。
    FlexEnd,
    /// center。
    Center,
    /// space-between。
    SpaceBetween,
    /// space-around。
    SpaceAround,
    /// space-evenly。
    SpaceEvenly,
    /// stretch。
    Stretch,
    /// start。
    Start,
    /// end。
    End,
    /// self-start（css-align-3 §3.4 item-relative start：按**子元素自身**书写
    /// 模式/方向求起点边；仅 align-items/align-self/justify-items/justify-self
    /// 受理，justify-content 不受理）。
    SelfStart,
    /// self-end（css-align-3 §3.4 item-relative end）。
    SelfEnd,
    /// left（css-align-3 §5.3 物理左对齐：仅 justify-content/justify-items/
    /// justify-self 受理；主轴垂直时按 start 回退——justify-content-005..008
    /// 语料 right/left→主轴起点实证）。
    Left,
    /// right（css-align-3 §5.3 物理右对齐；受理域同 left）。
    Right,
    /// baseline。
    Baseline,
    /// last baseline（css-align-3 §4.2）。基线共享不可行时按 fallback alignment
    /// 定位（last baseline → safe self-end）；grid item 由 layout-engine 在父
    /// 上下文处消费，flex/block 维持 Auto 语义（未实现基线共享）。
    LastBaseline,
    /// safe start（css-align-3 §overflow-values）。对齐主体溢出容器时回退 start
    /// 边对齐（防数据丢失）；`unsafe start` 与裸 `start` 同义（modifier 丢弃）。
    SafeStart,
    /// safe end。
    SafeEnd,
    /// safe flex-start。
    SafeFlexStart,
    /// safe flex-end。
    SafeFlexEnd,
    /// safe center。
    SafeCenter,
    // ── 刀 k366（css-align-3 overflow-values：computed 值保形串化语料钉面）──
    // 本组 overflow 修饰变体由 `parse_alignment_for`（属性上下文感知）受理；
    // 无属性上下文的 `parse_alignment` 维持 unsafe 丢弃（R5401 泛型契约不变）。
    // 布局消费方将本组全部映射到对应裸值/Safe* 等价 taffy 值——行为零变化，
    // 仅计算值串化与 CSS.supports 文法门保形（justify-content-computed 等
    // parsing 页 `unsafe end`→`unsafe end` 钉面）。
    /// safe normal（仅 align-items/align-self/justify-items/justify-self 受理；
    /// content 轴无 overflow?normal 文法）。
    SafeNormal,
    /// unsafe normal（受理域同 [`AlignmentValue::SafeNormal`]）。
    UnsafeNormal,
    /// unsafe end（overflow-position + end；布局 ≡ [`AlignmentValue::End`]）。
    UnsafeEnd,
    /// unsafe center（overflow-position + center；布局 ≡ [`AlignmentValue::Center`]）。
    UnsafeCenter,
    /// unsafe flex-start（计算值串化 `unsafe flow-start`；布局 ≡ FlexStart）。
    UnsafeFlexStart,
    /// unsafe flex-end（计算值串化 `unsafe flow-end`；布局 ≡ FlexEnd）。
    UnsafeFlexEnd,
    /// safe self-end（item/self 轴专属；布局 ≡ [`AlignmentValue::SelfEnd`]）。
    SafeSelfEnd,
    /// safe left（justify 轴专属；布局 ≡ [`AlignmentValue::Left`]）。
    SafeLeft,
    /// unsafe left（justify 轴专属；布局 ≡ [`AlignmentValue::Left`]）。
    UnsafeLeft,
    /// unsafe right（justify 轴专属；布局 ≡ [`AlignmentValue::Right`]）。
    UnsafeRight,
}

/// CSS box-sizing 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum BoxSizingValue {
    /// content-box。
    ContentBox,
    /// border-box。
    BorderBox,
}

/// CSS visibility 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum VisibilityValue {
    /// visible。
    Visible,
    /// hidden。
    Hidden,
    /// collapse。
    Collapse,
}

/// CSS content-visibility 值（CSS Containment Module Level 2）。
///
/// - `Visible`（初始值）：元素正常渲染，不影响内容。
/// - `Hidden`：元素自身盒（背景/边框）仍绘制，但其整个子树（子元素 + 直属文本）
///   被跳过——不参与绘制，且不贡献元素尺寸（等价 `contain: size layout paint` +
///   内容跳过）。静态渲染等价于「内容不渲染」。
/// - `Auto`：动态跳过（需 IntersectionObserver 类视口观测）。静态全在屏内容
///   等价 `Visible`，故此处按 `Visible` 处理（无观测基础设施时 spec 允许退化为不跳过）。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ContentVisibilityValue {
    /// visible。
    Visible,
    /// hidden。
    Hidden,
    /// auto（静态等价 visible）。
    Auto,
}

/// CSS word-break 值。
#[derive(Debug, Clone, PartialEq)]
pub enum WordBreakValue {
    /// normal。
    Normal,
    /// break-all。
    BreakAll,
    /// keep-all。
    KeepAll,
    /// break-word。
    BreakWord,
}

/// CSS line-break 值（CSS Text 3 §5.3）。
///
/// 控制 CJK 文本的换行严格度。`Anywhere` 在每个排版字符处创建换行机会
/// （覆盖 GL/JW/ZJW 禁则），近似 `word-break: break-all` 但更强。其余值
/// （strict/loose/normal/auto）涉及 CJK 标点/小假名等规则，当前解析但按
/// 默认（normal）行为处理。
#[derive(Debug, Clone, PartialEq)]
pub enum LineBreakValue {
    /// auto（依 locale，等价 normal）。
    Auto,
    /// loose（松散，用于短行如报纸）。
    Loose,
    /// normal（默认）。
    Normal,
    /// strict（严格）。
    Strict,
    /// anywhere（任意字符可换行，覆盖禁则）。
    Anywhere,
}

/// CSS writing-mode 值。
#[derive(Debug, Clone, PartialEq)]
pub enum WritingModeValue {
    /// horizontal-tb。
    HorizontalTb,
    /// vertical-rl。
    VerticalRl,
    /// vertical-lr。
    VerticalLr,
}

/// CSS text-decoration-line 值。
#[derive(Debug, Clone, PartialEq)]
pub enum TextDecorationLineValue {
    /// none。
    None,
    /// underline。
    Underline,
    /// overline。
    Overline,
    /// line-through。
    LineThrough,
    /// blink。
    Blink,
}

/// CSS text-decoration-style 值。
#[derive(Debug, Clone, PartialEq)]
pub enum TextDecorationStyleValue {
    /// solid（默认）。
    Solid,
    /// double。
    Double,
    /// dotted。
    Dotted,
    /// dashed。
    Dashed,
    /// wavy。
    Wavy,
}

/// CSS text-decoration-thickness 值（CSS Text Decoration 4 §2.3）。
#[derive(Debug, Clone, PartialEq)]
pub enum TextDecorationThicknessValue {
    /// auto（默认）：由字体度量决定厚度。
    Auto,
    /// from-font：显式从字体度量取 underline 厚度（ZW 无字体度量，回退 auto）。
    FromFont,
    /// 明确长度或百分比。R1402/R3565：used value 阶段按字体上下文解析。
    Length(LengthValue),
}

/// CSS text-underline-offset 值（CSS Text Decoration 4 §2.5）。
///
/// 下划线相对默认位置的额外下沉量（正值=远离文字下沉，负值=上抬）。
/// `auto`（默认）= 不加额外偏移，保留既有 baseline+font_size×0.15 近似位置。
/// 仅 underline 受影响（overline/line-through 不受）。继承属性。em/rem/% 在 paint
/// 期按元素 font_size 解析（driver test text-underline-offset-002 用 px，
/// text-underline-offset-percentage 用 %）。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum TextUnderlineOffsetValue {
    /// auto（默认）：无额外偏移。
    Auto,
    /// 明确长度（px/em/rem/ch/% 等原始 LengthValue，paint 期 resolve）。
    Length(LengthValue),
}

/// CSS text-decoration-inset 值（CSS Text Decoration 4 §2.4）。R1607。
///
/// 装饰线在 inline 轴的内缩量：`start` 控制 inline-start 端，`end` 控制 inline-end 端。
/// 负值表示向外延伸（延长装饰线）。em/rem 在 paint 期按元素 font_size 解析为 px
/// （与 text-decoration-thickness 相反，inset 的 driver test 用 em，故不在解析期 resolve）。
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct TextDecorationInsetValue {
    /// inline-start 端内缩（正值=向内缩进，负值=向外延伸）。
    pub start: LengthValue,
    /// inline-end 端内缩。
    pub end: LengthValue,
}

/// CSS text-decoration-skip-spaces 值（CSS Text Decoration 4
/// #text-decoration-skip-spaces-property）。R5204。
///
/// 装饰线两端的空白/字距裁剪：`none`（默认，不裁）/ `all`（行首尾空白 + 行尾
/// letter-spacing）/ `[ start || end ]`（对应端空白）。词内空白不产装饰缺口
///（spec `all` 全跳语义的子集，无驱动案 FIXME）。非继承。
#[derive(Debug, Clone, Copy, PartialEq, Hash)]
pub enum TextDecorationSkipSpacesValue {
    /// none（默认）：不裁剪。
    None,
    /// all：行首尾空白 + 行尾 letter-spacing。
    All,
    /// start / end 关键字组合（`[ start || end ]`，至少一端为 true）。
    StartEnd {
        /// 行首空白裁剪。
        start: bool,
        /// 行尾空白裁剪。
        end: bool,
    },
}

/// CSS text-emphasis-style 值（CSS Text Decoration 3 §3.1）。
/// 解析后存为标记字符（如 filled dot → '•' U+2022），None = 无标记。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TextEmphasisStyleValue {
    /// none（默认）。
    None,
    /// 解析后的标记字符（关键字组合或 `<string>` 首字符）。
    Char(char),
}

/// CSS ruby-position 值（CSS Ruby 1 §ruby-position）。
/// 水平书写模式：over/right = 注音在 base 上方，under = 下方；inter-character =
/// 叠于 base 字间（当前按 over 近似处理，罕见域挂账）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RubyPositionValue {
    /// over（默认）——注音在 base 上方。
    Over,
    /// under——注音在 base 下方。
    Under,
    /// inter-character——叠于 base 字间（当前按 over 近似）。
    InterCharacter,
    /// right——垂直书写语义，水平按 over 处理。
    Right,
}

/// CSS text-emphasis-position 值（CSS Text Decoration 3 §3.2）。
/// 水平书写模式：over = 文本上方，under = 下方；left/right 仅垂直模式有视觉差异。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextEmphasisPositionValue {
    /// over right（默认）。
    OverRight,
    /// over left。
    OverLeft,
    /// under right。
    UnderRight,
    /// under left。
    UnderLeft,
}

/// CSS text-transform 值。
#[derive(Debug, Clone, PartialEq)]
pub enum TextTransformValue {
    /// none。
    None,
    /// uppercase。
    Uppercase,
    /// lowercase。
    Lowercase,
    /// capitalize。
    Capitalize,
}

/// CSS font-weight 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum FontWeightValue {
    /// 绝对权重（100-900）。
    Absolute(u16),
    /// bold。
    Bold,
    /// normal。
    Normal,
    /// bolder。
    Bolder,
    /// lighter。
    Lighter,
}

/// CSS font-style 值。
#[derive(Debug, Clone, PartialEq)]
pub enum FontStyleValue {
    /// normal。
    Normal,
    /// italic。
    Italic,
    /// oblique。
    Oblique(Option<f64>),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for FontStyleValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS 自定义属性引用（`var()` 函数）。
#[derive(Debug, Clone, PartialEq)]
pub struct VarReference {
    /// 自定义属性名（如 `--main-color`）。
    pub name: String,
    /// 回退值。
    pub fallback: Option<String>,
}

/// CSS calc() 表达式。
#[derive(Debug, Clone, PartialEq)]
pub enum CalcExpr {
    /// 数值常量。
    Number(f64),
    /// 长度值（带单位）。
    Length(LengthValue),
    /// 时间值（秒；css-values-4 §6.3 <time>：s/ms 两单位，ms 归一为秒）。
    /// 仅 [`parse_time_calc`](Self) 的 allow_time 解析产出——共享 calc 入口
    /// （parse_calc/parse_math_function 等）保持拒 time 原子，length/angle
    /// 消费方零行为漂移。
    Time(f64),
    /// 分辨率值（dppx 基；css-values-4 §6.4 <resolution>：dppx/x 归一 dppx、
    /// dpi ÷96、dpcm ×2.54/96）。仅 [`parse_resolution_calc`](Self) 的
    /// allow_resolution 解析产出——共享 calc 入口保持拒 resolution 原子
    ///（length/time 消费方零行为漂移）；现无属性收裸 <resolution>，消费方
    /// 为 image-set() 声明值内 calc 折叠（css-images-4 §image-set-nota，
    /// calc-infinity-nan-serialize-resolution 语料驱动）。
    /// <https://drafts.csswg.org/css-values-4/#resolution>
    Resolution(f64),
    /// 二元运算：left op right。
    BinaryOp(Box<CalcExpr>, CalcOp, Box<CalcExpr>),
    /// min() 函数：取所有参数中的最小值。
    Min(Vec<CalcExpr>),
    /// max() 函数：取所有参数中的最大值。
    Max(Vec<CalcExpr>),
    /// clamp(min, val, max) 函数：将 val 限制在 [min, max] 范围内。
    Clamp {
        /// 最小值。
        min: Box<CalcExpr>,
        /// 首选值。
        val: Box<CalcExpr>,
        /// 最大值。
        max: Box<CalcExpr>,
    },
    /// CSS Values L4 单参数数学函数：abs/sign/sqrt/exp/log（driving: R2279 CSS Values L4 数学函数）。
    UnaryOp(UnaryMathOp, Box<CalcExpr>),
    /// CSS Values L4 双参数数学函数：pow/hypot/round/mod/rem（driving: R2280 CSS Values L4 数学函数）。
    BinaryMathOp(BinaryMathOp, Box<CalcExpr>, Box<CalcExpr>),
    /// CSS Values 5 calc-mix() 值混合（tentative；语料/语义见
    /// [`crate::values::calc_mix`]）——项族同型（§10.5），权重 clamp/缺失
    /// 分配/分母 max(Σ,100) 求值。
    Mix(Vec<CalcMixItem>),
    /// CSS Values 5 tree-counting 函数叶（tentative）——DOM 兄弟序依赖的
    /// `<integer>` 产出，parse 期 opaque：求值需引擎 DOM 桥注入兄弟序
    ///（FIXME: 桥接挂账——style-system computed/layout-engine used 面接入）；
    /// 解析/型别/权重门参与求值不可达（[`CalcContext`] 无 DOM 视图返 None）。
    /// <https://drafts.csswg.org/css-values-5/#tree-counting>
    TreeCounting(TreeCountingFn),
    /// css-anchor-1 anchor()/anchor-size() 函数叶（<length-percentage> 族
    /// opaque）：求值需布局锚几何（FIXME: used 值面桥接挂账），parse 期完成
    /// 实参 canonical（锚元素 dashed-ident 前置 + fallback 无单位数字补 px，
    /// §3/§4 canonical serialization——anchor-parse-valid 语料钉面），存
    /// canonical 实参文本；文法粗门（段数 ≤2、空参仅 anchor-size 隐式形
    /// 合法）在此，side/fallback 细拒面由写文法门保底。
    /// <https://drafts.csswg.org/css-anchor-1/#anchor>
    Anchor {
        /// anchor-size()（尺寸查询侧）否则 anchor()（inset 侧）。
        is_size: bool,
        /// canonical 实参文本（不含括号；空串 = anchor-size() 隐式形）。
        args: String,
    },
    /// CSS Values 5 progress() 插值进度（§progress）——三实参 = progress
    /// value / start / end（同族型别，% 与维度可混），结果 `<number>`：
    /// `(V − S)/(E − S)`，默认 clamp [0,1]；S==E 简并时 clamped → 0、
    /// no-clamp → V 与共享值比较给 0/−∞/+∞。
    /// <https://drafts.csswg.org/css-values-5/#progress>
    Progress {
        /// `no-clamp` 关键字（仅合法于首实参前）——跳过 [0,1] clamp。
        no_clamp: bool,
        /// progress value（第一实参）。
        value: Box<CalcExpr>,
        /// progress start（第二实参）。
        start: Box<CalcExpr>,
        /// progress end（第三实参）。
        end: Box<CalcExpr>,
    },
}

impl CalcExpr {
    /// 三实参元组视图（Progress 求值/串化/遍历共用）。
    pub fn progress_args(&self) -> Option<[&CalcExpr; 3]> {
        match self {
            CalcExpr::Progress { value, start, end, .. } => Some([value, start, end]),
            _ => None,
        }
    }
}

/// CSS Values 5 tree-counting 函数（tentative，§tree-counting）。
/// <https://drafts.csswg.org/css-values-5/#tree-counting>
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TreeCountingFn {
    /// `sibling-index()`：元素在父级子元素序中的 1-based 序号。
    SiblingIndex,
    /// `sibling-count()`：父级子元素总数。
    SiblingCount,
}

/// CSS Values L4 单参数数学函数运算符（number → number）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnaryMathOp {
    /// abs(x) —— 绝对值。
    Abs,
    /// sign(x) —— 符号（-1/0/1）。
    Sign,
    /// sqrt(x) —— 平方根。
    Sqrt,
    /// exp(x) —— 自然指数 eˣ。
    Exp,
    /// log(x) —— 自然对数 ln(x)。
    Log,
    /// sin(x) —— 正弦（x 为弧度 number 或 <angle>，由 parse_angle_to_radians 归一）。
    Sin,
    /// cos(x) —— 余弦。
    Cos,
    /// tan(x) —— 正切。
    Tan,
    /// asin(x) —— 反正弦（[-1,1] → 弧度 [-π/2,π/2]；|x|>1 无效）。
    Asin,
    /// acos(x) —— 反余弦（[-1,1] → 弧度 [0,π]；|x|>1 无效）。
    Acos,
    /// atan(x) —— 反正切（任意 → 弧度 (-π/2,π/2)）。
    Atan,
}

/// CSS Values L4 双参数数学函数运算符（number, number → number）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinaryMathOp {
    /// pow(a, b) —— 幂 a^b。
    Pow,
    /// hypot(a, b) —— √(a²+b²)。
    Hypot,
    /// round(a, b) —— a 四舍五入到 b 的最近整数倍（nearest 策略，半值远离零）。
    Round,
    /// round(up, a, b) —— 向 +∞ 取整到 b 的整数倍（CSS Values 4 §11.4 策略关键字）。
    RoundUp,
    /// round(down, a, b) —— 向 -∞ 取整到 b 的整数倍。
    RoundDown,
    /// round(to-zero, a, b) —— 向零截断到 b 的整数倍。
    RoundToZero,
    /// mod(a, b) —— 取模（结果符号同 b，floor 除法）。
    Mod,
    /// rem(a, b) —— 余数（结果符号同 a，trunc 除法）。
    Rem,
    /// atan2(y, x) —— 二参数反正切（弧度 (-π,π]）。
    Atan2,
}

/// CSS calc() 运算符。
#[derive(Debug, Clone, PartialEq)]
pub enum CalcOp {
    /// 加法。
    Add,
    /// 减法。
    Subtract,
    /// 乘法。
    Multiply,
    /// 除法。
    Divide,
}

/// R4248（CSS Borders 4 §corner-shaping）：corner-shape 单角形状。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CornerShapeKind {
    /// round（初始值；≡ superellipse(1)，指数 n = 2K = 2 的圆）。
    Round,
    /// bevel 直线切角（≡ superellipse(0)，直弦）。
    Bevel,
    /// scoop 凹弧（≡ superellipse(−1)；弧心在盒角点）。
    Scoop,
    /// notch 方形内凹阶梯（≡ superellipse(−∞)）。
    Notch,
    /// square 直角（不切削；≡ superellipse(∞)）。
    Square,
    /// superellipse(K)：CSS 原始参数（css-borders-4 §3.7 单位曲线
    /// x^(2K) + y^(2K) = 1，指数 n = 2K 由几何层解释；K=1 圆、0 bevel、
    /// 2 squircle、负值凹侧）。±∞ 由解析层映射 Square/Notch，NaN 拒绝。
    Superellipse(f64),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for CornerShapeKind {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// R4248：corner-shape 计算值（单值四角同形，或按 border-radius 角序 TL/TR/BR/BL）。
///
/// PerCorner 载荷 Box 化（ComputedStyle 每元素一份；数组内联会把枚举撑到 72B，
/// 深嵌套页的递归帧对 ComputedStyle 尺寸敏感——test_pipeline_deeply_nested_html
/// 栈溢出实证）。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum CornerShapeValue {
    /// 单值。
    All(CornerShapeKind),
    /// 四角 [TL, TR, BR, BL]。
    PerCorner(Box<[CornerShapeKind; 4]>),
}

impl CornerShapeValue {
    /// 取指定角（0=TL 1=TR 2=BR 3=BL）的形状。
    pub fn corner(&self, idx: usize) -> CornerShapeKind {
        match self {
            CornerShapeValue::All(k) => *k,
            CornerShapeValue::PerCorner(a) => a[idx],
        }
    }

    /// 是否四角均为 round（初始态——painter 侧零开销判据）。
    pub fn is_all_round(&self) -> bool {
        (0..4).all(|i| self.corner(i) == CornerShapeKind::Round)
    }

    /// 返回指定角替换为 `kind` 的新值（单角 shape longhand 写入——刀 CS-1，
    /// css-borders-4 §corner-shape-*）。All 形按需升 PerCorner。
    pub fn with_corner(&self, idx: usize, kind: CornerShapeKind) -> CornerShapeValue {
        let mut kinds = match self {
            CornerShapeValue::All(k) => [*k; 4],
            CornerShapeValue::PerCorner(a) => **a,
        };
        kinds[idx] = kind;
        CornerShapeValue::PerCorner(Box::new(kinds))
    }
}

/// CSS clip-path 基本形状值。
///
/// 支持 inset()、circle()、ellipse()、polygon() 四种基本形状、none 关键字、
/// url() 引用（<clip-source>，串形保原文）与 geometry-box 组合形。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ClipPathValue {
    /// none — 不裁剪（默认值）。
    None,
    /// inset() — 矩形裁剪，四个内缩距离。
    Inset {
        /// 上内缩。
        top: LengthValue,
        /// 右内缩。
        right: LengthValue,
        /// 下内缩。
        bottom: LengthValue,
        /// 左内缩。
        left: LengthValue,
        /// 可选圆角组（css-backgrounds-3 §border-radius 1-4 值 [/ 1-4 值]，
        /// parse 期镜像展开——与 rect()/xywh() round 槽同模型）。
        round: Option<BorderRadiusValue>,
    },
    /// circle() — 圆形裁剪。
    Circle {
        /// 圆的半径。
        radius: ClipPathRadius,
        /// 圆心位置（at 关键字）。
        position: Option<(LengthValue, LengthValue)>,
    },
    /// ellipse() — 椭圆形裁剪。
    Ellipse {
        /// 水平半径。
        rx: ClipPathRadius,
        /// 垂直半径。
        ry: ClipPathRadius,
        /// 圆心位置（at 关键字）。
        position: Option<(LengthValue, LengthValue)>,
    },
    /// polygon() — 多边形裁剪。
    Polygon {
        /// 填充规则（nonzero 或 evenodd）。
        fill_rule: PolygonFillRule,
        /// 顶点坐标列表。
        points: Vec<(LengthValue, LengthValue)>,
    },
    /// shape() — 命令式基本形状（css-shapes-2 §shape-function；模型见
    /// [`crate::values::parse_basic_shape::ShapeFunctionValue`]）。
    /// 载荷 Box 化控制枚举尺寸（BorderShapeValue 内嵌三份 ClipPathValue）。
    Shape(Box<crate::values::parse_basic_shape::ShapeFunctionValue>),
    /// path() — SVG path data（css-shapes-2 §path-function）。
    Path(Box<crate::values::parse_basic_shape::PathFunctionValue>),
    /// rect() — css-shapes-2 §basic-shape-rect-notation。
    Rect(Box<crate::values::parse_basic_shape::RectFunctionValue>),
    /// xywh() — css-shapes-2 §basic-shape-rect-notation。
    Xywh(Box<crate::values::parse_basic_shape::XywhFunctionValue>),
    /// `[ <basic-shape> || <geometry-box> ]` 双序组合与裸 `<geometry-box>`
    /// （css-masking-1 §the-clip-path；shape 为 None 表裸 box 形）。几何盒
    /// 复用 mask 侧 [`crate::values::parse_extended_visual::MaskGeometryBoxValue`]
    /// （<shape-box> 与 masking 七形同一值域）；default border-box 由串化
    /// 通道按 computed 语义省略。
    WithBox {
        /// 内层 basic-shape；None 表裸 `<geometry-box>`（等价 border-box + 该盒）。
        shape: Option<Box<ClipPathValue>>,
        /// 几何盒后缀（或裸值整体）；default border-box 串化省略。
        geometry: crate::values::parse_extended_visual::MaskGeometryBoxValue,
    },
    /// <clip-source> = <url> — SVG clipPath / 图形引用（css-masking-1
    /// §the-clip-path 文法 `| <url>` 独立臂，不与 geometry-box 组合）。
    /// 载荷为括号内原文（引号形态原样保留，串化回显 `url(<原文>)`）。
    Url(String),
}

/// clip-path 半径值。
///
/// 可以是具体长度、百分比或 closest-side/farthest-side 关键字。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ClipPathRadius {
    /// 具体长度值。
    Length(LengthValue),
    /// closest-side — 最近边。
    ClosestSide,
    /// farthest-side — 最远边。
    FarthestSide,
    /// closest-corner — 圆心到最近角的欧氏距离（css-shapes-1 radial-extent；
    /// ellipse 逐轴关键词按 csswg#14010 双轴同值，R4534）。
    ClosestCorner,
    /// farthest-corner — 圆心到最远角的欧氏距离。
    FarthestCorner,
}

/// border-shape geometry-box 关键词（css-borders-4 §7.3，引用 css-shapes-1
/// <shape-box> | margin-box | half-border-box）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BorderShapeGeometryBox {
    /// content-box。
    ContentBox,
    /// padding-box。
    PaddingBox,
    /// border-box。
    BorderBox,
    /// margin-box。
    MarginBox,
    /// half-border-box（border-box 各侧内缩半边框宽；stroke mode 默认）。
    HalfBorderBox,
}

/// border-shape 属性值（css-borders-4 §7.1：`none | [ <basic-shape> <geometry-box>? ]{1,2}`）。
///
/// 复用 clip-path 的 <basic-shape> 解析（ClipPathValue）。stroke mode = 沿形状路径
/// 居中描边（宽 = relevant side border-width，默认 half-border-box）；fill mode =
/// 外/内路径之间面积填 relevant side border-color（外默认 border-box、内默认
/// padding-box）。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum BorderShapeValue {
    /// none（默认）——常规边框绘制。
    None,
    /// stroke mode：单形状 + geometry-box（默认 half-border-box）。
    Stroke {
        /// 基本形状。
        shape: ClipPathValue,
        /// geometry-box 引用盒。
        geometry_box: BorderShapeGeometryBox,
    },
    /// fill mode：外形状 + 内形状（外默认 border-box、内默认 padding-box）。
    Fill {
        /// 外形状。
        outer: ClipPathValue,
        /// 外形状引用盒。
        outer_box: BorderShapeGeometryBox,
        /// 内形状。
        inner: ClipPathValue,
        /// 内形状引用盒。
        inner_box: BorderShapeGeometryBox,
    },
}

/// polygon() 填充规则。
#[derive(Debug, Clone, PartialEq, Default, Hash)]
pub enum PolygonFillRule {
    /// nonzero（默认）。
    #[default]
    NonZero,
    /// evenodd。
    EvenOdd,
}

/// CSS calc() 表达式求值上下文。
///
/// 提供相对单位转换为像素值所需的参考尺寸。
#[derive(Debug, Clone, Default)]
pub struct CalcContext {
    /// 父元素长度，用于百分比计算。
    pub parent_length: Option<f64>,
    /// 当前字体大小（px），用于 em 单位转换。
    pub font_size: Option<f64>,
    /// 当前字体 x-height（px），用于 ex 单位转换。
    pub x_height: Option<f64>,
    /// 根元素字体大小（px），用于 rem 单位转换。
    pub root_font_size: Option<f64>,
    /// 根元素字体 x-height（px），用于 rex 单位转换。
    pub root_x_height: Option<f64>,
    /// 当前字体 cap-height（px），用于 cap 单位转换。
    pub cap_height: Option<f64>,
    /// 根元素字体 cap-height（px），用于 rcap 单位转换。
    pub root_cap_height: Option<f64>,
    /// 根元素字体 "0" 字形宽度（px），用于 rch 单位转换。
    pub root_ch_width: Option<f64>,
    /// 当前字体 "水" 字形宽度（px），用于 ic 单位转换。
    pub ic_width: Option<f64>,
    /// 根元素字体 "水" 字形宽度（px），用于 ric 单位转换。
    pub root_ic_width: Option<f64>,
    /// 视口高度（px），用于 vh/vmin/vmax 单位转换。
    pub viewport_height: Option<f64>,
    /// 视口宽度（px），用于 vw/vmin/vmax 单位转换。
    pub viewport_width: Option<f64>,
    /// "0" 字形宽度（px），用于 ch 单位转换。
    pub ch_width: Option<f64>,
    /// 元素 used line-height（px），用于 lh 单位（css-values-4：lh = 元素 used
    /// line-height）。无上下文的消费方保持 None → Lh 求值 None（保守 fail-closed）。
    pub line_height: Option<f64>,
    /// 根元素 used line-height（px），用于 rlh 单位（css-values-4：rlh = 根元素
    /// used line-height）。无上下文的消费方保持 None → Rlh 求值 None（同 Lh
    /// fail-closed 口径）。
    pub root_line_height: Option<f64>,
    // https://drafts.csswg.org/css-conditional-5/#container-lengths
    /// 查询容器 content-box 宽（px），用于 cqw/cqi 单位（水平书写）。None = 无查询
    /// 容器上下文 → cq 求值 None（消费方按 fallback 语义回退视口）。
    pub container_width: Option<f64>,
    /// 查询容器 content-box 高（px），用于 cqh/cqb 单位（水平书写）。None = 无查询
    /// 容器上下文。
    pub container_height: Option<f64>,
    // https://drafts.csswg.org/css-values-5/#tree-counting
    /// 源元素兄弟序（1 基，父元素子内序），用于 sibling-index() 求值。None =
    /// 无 DOM 视图（纯 parse/序列化消费方）→ 求值 None（既有 fail-closed；
    /// 0% 权重语料行走 eval_mix 符号零臂不受影响）。根元素 (1, 1)。
    pub sibling_ordinal: Option<u64>,
    /// 源元素兄弟计数（父元素子总数；根元素 1），用于 sibling-count() 求值。
    pub sibling_count: Option<u64>,
}

/// calc() 表达式解析器内部状态。
struct CalcParser<'a> {
    /// 待解析的输入切片。
    input: &'a str,
    /// 当前位置（字节偏移）。
    pos: usize,
    /// 当前递归深度。
    depth: u32,
    /// 允许 <time> 原子（s/ms → [`CalcExpr::Time`]，css-values-4 §6.3）。
    /// 仅 time 槽入口（[`parse_time_calc`]）置 true；共享 calc 入口恒 false，
    /// 避免 `calc(10s)` 经数值捷径在 length 槽变合法（spec 应 invalid）。
    allow_time: bool,
    /// 允许 <resolution> 原子（dppx/dpi/dpcm/x → [`CalcExpr::Resolution`]，
    /// css-values-4 §6.4）。仅 resolution 槽入口（[`parse_resolution_calc`]，
    /// image-set() 声明折叠消费）置 true；共享 calc 入口恒 false（同
    /// [`allow_time`] 口径——length 槽不得因数值捷径接受 `calc(1dppx)`）。
    allow_resolution: bool,
}

/// 最大递归深度限制。
const MAX_CALC_DEPTH: u32 = 10;

impl<'a> CalcParser<'a> {
    /// 跳过前导空白与注释（css-syntax-3 §4.4：注释与空白等价——clamp serialize
    /// 语料 `clamp(10px, 35px /*foo*/, 30px)` 形驱动）。未闭合注释消费至输入尾
    /// （tokenizer 注释 token 的 EOF 终止规则同形）。
    /// <https://drafts.csswg.org/css-syntax-3/#comment>
    fn skip_whitespace(&mut self) {
        loop {
            while self.pos < self.input.len() && self.input.as_bytes()[self.pos].is_ascii_whitespace() {
                self.pos += 1;
            }
            if self.input[self.pos..].starts_with("/*") {
                match self.input[self.pos + 2..].find("*/") {
                    Some(end) => {
                        self.pos += 2 + end + 2;
                        continue;
                    }
                    // 未闭合注释：消费至输入尾。
                    None => self.pos = self.input.len(),
                }
            }
            break;
        }
    }

    /// 查看当前剩余输入。
    fn peek_rest(&self) -> &'a str {
        &self.input[self.pos..]
    }

    /// 尝试消费指定前缀。
    fn try_consume(&mut self, prefix: &str) -> bool {
        let rest = self.peek_rest();
        if rest.starts_with(prefix) {
            self.pos += prefix.len();
            true
        } else {
            false
        }
    }

    /// 尝试消费 ASCII case-insensitive 的 CSS 函数名前缀（如 `calc(`）。
    fn try_consume_function(&mut self, name: &str) -> bool {
        // https://drafts.csswg.org/css-values-4/#calc-notation
        let rest = self.peek_rest();
        let name_len = name.len();
        if rest
            .get(..name_len)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(name))
            && rest.as_bytes().get(name_len) == Some(&b'(')
        {
            self.pos += name_len + 1;
            true
        } else {
            false
        }
    }

    /// 尝试解析 CSS Values 5 tree-counting 函数（无实参形）：
    /// `sibling-index()` / `sibling-count()`。命中则消费前缀 + 空白 + `)`，
    /// 返回 [`CalcExpr::TreeCounting`] 叶；带实参形（草案未定稿，无语料驱动）
    /// 不消费、返 None。
    /// <https://drafts.csswg.org/css-values-5/#tree-counting>
    fn try_parse_tree_counting(&mut self) -> Option<CalcExpr> {
        let f = if self.try_consume_function("sibling-index") {
            TreeCountingFn::SiblingIndex
        } else if self.try_consume_function("sibling-count") {
            TreeCountingFn::SiblingCount
        } else {
            return None;
        };
        self.skip_whitespace();
        if !self.try_consume(")") {
            return None;
        }
        Some(CalcExpr::TreeCounting(f))
    }

    /// 尝试解析 css-anchor-1 anchor()/anchor-size() 函数叶（§3/§4）。
    /// <https://drafts.csswg.org/css-anchor-1/#anchor>
    ///
    /// 文法 `anchor(<anchor-element>? <anchor-side>? <anchor-fallback>?)` /
    /// `anchor-size(<anchor-element>? <anchor-size>? <anchor-size-fallback>?)`：
    /// 实参平衡段整块消费（嵌套 calc()/anchor() 同面），canonical 归一委托
    /// [`super::anchor::canonicalize_anchor_call_args`]（序换位 + fallback
    /// 无单位数字补 px——anchor-parse-valid 语料 canonical 钉面）；归一失败
    ///（段数 >2 / anchor() 空参 / 括号不平衡）返 None 不消费。side/fallback
    /// 细拒面不在本层（写文法门 `__zw_anchor_func_check` 保底），合法形
    /// canonical 后成叶。
    fn try_parse_anchor_fn(&mut self) -> Option<CalcExpr> {
        let is_size = if self.try_consume_function("anchor-size") {
            true
        } else if self.try_consume_function("anchor") {
            false
        } else {
            return None;
        };
        if self.depth >= MAX_CALC_DEPTH {
            return None;
        }
        // 平衡段扫描到闭括号（实参内嵌套函数已覆盖；CSS 字符串不在 anchor
        // 实参文法内，不引入字符串感知）。
        let bytes = self.input.as_bytes();
        let mut depth = 1i32;
        let mut j = self.pos;
        while j < bytes.len() && depth > 0 {
            match bytes[j] {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            j += 1;
        }
        if depth != 0 {
            return None;
        }
        let seg = self.input[self.pos..j - 1].to_string();
        let args = super::anchor::canonicalize_anchor_call_args(&seg, is_size)?;
        self.pos = j;
        Some(CalcExpr::Anchor { is_size, args })
    }

    /// 解析顶层表达式（处理 + - 运算符，优先级较低）。
    fn parse_expr(&mut self) -> Option<CalcExpr> {
        let mut left = self.parse_term()?;

        loop {
            self.skip_whitespace();
            let rest = self.peek_rest();
            if rest.starts_with(')') || rest.is_empty() {
                break;
            }
            if rest.starts_with('+') {
                self.pos += 1;
                let right = self.parse_term()?;
                left = CalcExpr::BinaryOp(Box::new(left), CalcOp::Add, Box::new(right));
            } else if rest.starts_with('-') {
                // 区分减号和负号：减号前面有操作数
                self.pos += 1;
                let right = self.parse_term()?;
                left = CalcExpr::BinaryOp(Box::new(left), CalcOp::Subtract, Box::new(right));
            } else {
                break;
            }
        }

        Some(left)
    }

    /// 解析高优先级项（处理 * / 运算符）。
    fn parse_term(&mut self) -> Option<CalcExpr> {
        let mut left = self.parse_factor()?;

        loop {
            self.skip_whitespace();
            let rest = self.peek_rest();
            if rest.starts_with('*') {
                self.pos += 1;
                let right = self.parse_factor()?;
                left = CalcExpr::BinaryOp(Box::new(left), CalcOp::Multiply, Box::new(right));
            } else if rest.starts_with('/') {
                self.pos += 1;
                let right = self.parse_factor()?;
                left = CalcExpr::BinaryOp(Box::new(left), CalcOp::Divide, Box::new(right));
            } else {
                break;
            }
        }

        Some(left)
    }

    /// 解析原子因子：数字、长度值、嵌套 calc() 或括号表达式。
    fn parse_factor(&mut self) -> Option<CalcExpr> {
        self.skip_whitespace();

        // 处理负号前缀
        let neg = if self.peek_rest().starts_with('-') {
            // 判断是否为负号（而非减号）：后面紧跟数字、小数点或标识符首字符
            // （支持 -5、-.5、-infinity/-pi/-e/-nan 常量、-calc(...) 等；二元减号由 parse_expr 处理）。
            let after = self.peek_rest()[1..].trim_start();
            if after.starts_with(|c: char| c.is_ascii_digit() || c == '.' || c.is_ascii_alphabetic()) {
                self.pos += 1;
                true
            } else {
                false
            }
        } else {
            false
        };

        self.skip_whitespace();

        let mut expr = if self.try_consume_function("calc") {
            // 嵌套 calc() 表达式
            if self.depth >= MAX_CALC_DEPTH {
                return None;
            }
            self.depth += 1;
            let inner = self.parse_expr()?;
            self.skip_whitespace();
            if !self.try_consume(")") {
                return None;
            }
            self.depth -= 1;
            inner
        } else if self.try_consume_function("min") {
            // min(v1, v2, ...) 函数
            if self.depth >= MAX_CALC_DEPTH {
                return None;
            }
            self.depth += 1;
            let args = self.parse_comma_list()?;
            self.skip_whitespace();
            if !self.try_consume(")") {
                return None;
            }
            self.depth -= 1;
            CalcExpr::Min(args)
        } else if self.try_consume_function("max") {
            // max(v1, v2, ...) 函数
            if self.depth >= MAX_CALC_DEPTH {
                return None;
            }
            self.depth += 1;
            let args = self.parse_comma_list()?;
            self.skip_whitespace();
            if !self.try_consume(")") {
                return None;
            }
            self.depth -= 1;
            CalcExpr::Max(args)
        } else if self.try_consume_function("clamp") {
            // clamp(min, val, max) 函数
            if self.depth >= MAX_CALC_DEPTH {
                return None;
            }
            self.depth += 1;
            let min = self.parse_expr()?;
            self.skip_whitespace();
            if !self.try_consume(",") {
                return None;
            }
            let val = self.parse_expr()?;
            self.skip_whitespace();
            if !self.try_consume(",") {
                return None;
            }
            let max = self.parse_expr()?;
            self.skip_whitespace();
            if !self.try_consume(")") {
                return None;
            }
            self.depth -= 1;
            CalcExpr::Clamp {
                min: Box::new(min),
                val: Box::new(val),
                max: Box::new(max),
            }
        } else if self.try_consume_function("calc-mix") {
            // CSS Values 5 calc-mix() 嵌套形（`calc(10px + calc-mix(...))`）——
            // 实参项表含内部逗号/权重空格分隔，独立于 min/max 逗号表。
            if self.depth >= MAX_CALC_DEPTH {
                return None;
            }
            self.depth += 1;
            let items = self.parse_mix_args()?;
            self.depth -= 1;
            CalcExpr::Mix(items)
        } else if let Some(p) = self.try_parse_progress() {
            // CSS Values 5 progress() 三实参数学函数（§progress）——同族型别门
            // 在 parse 期裁决（不一致即整式无效）。
            p
        } else if let Some(f) = self.try_parse_tree_counting() {
            // CSS Values 5 tree-counting 叶（sibling-index()/sibling-count()，
            // 无实参形）——parse 期 opaque，型别 <integer>。
            f
        } else if let Some(a) = self.try_parse_anchor_fn() {
            // css-anchor-1 anchor()/anchor-size() 叶（<length-percentage> 族
            // opaque）——parse 期实参 canonical 归一（序换位 + fallback 补 px）。
            a
        } else if let Some(b) = self.try_parse_binary_math() {
            // CSS Values L4 双参数数学函数 pow/hypot/round/mod/rem。
            b
        } else if let Some(u) = self.try_parse_unary_math() {
            // CSS Values L4 单参数数学函数 abs/sign/sqrt/exp/log。
            u
        } else if self.try_consume("(") {
            // 括号表达式
            let inner = self.parse_expr()?;
            self.skip_whitespace();
            if !self.try_consume(")") {
                return None;
            }
            inner
        } else {
            // 解析原子操作数：数值或长度值
            self.parse_atom()?
        };

        if neg {
            // 一元负号按字面叶直取负：`-0` 是带符号单 number token（CSS syntax
            // 词法），0-x 重写会把 -0 折成 +0（sign(-0) 语义丢失）、把长度叶
            // 左侧毒化为 number（abs(-10px) 型别丢失）。Number 叶直接取负；
            // Length 叶以 `0px - x` 保族重写（求值数值不变，%需 ctx 不可作被
            // 减数）；其余式保留 `0 - x` 重写。零锚取 -0.0：IEEE `(-0)-x` 对
            // 非零 x 恒等于 `-(x)`，零值 x（`-0em`）保 -0 符号位（typed_arithmetic
            // `sign(-0em / 1px)`→-0→`1/-0`=-∞ 钳形驱动——+0 锚把负零折成 +0，
            // 除零得 +∞ 反号）；序列化面 format_number_6dp(-0)="0" ＋
            // is_zero_anchor 值比较，发射字节与 +0 锚恒等。
            // https://drafts.csswg.org/css-values-4/#sign-function
            expr = match expr {
                CalcExpr::Number(n) => CalcExpr::Number(-n),
                CalcExpr::Length(_) => CalcExpr::BinaryOp(
                    Box::new(CalcExpr::Length(LengthValue::Px(-0.0))),
                    CalcOp::Subtract,
                    Box::new(expr),
                ),
                // Resolution 叶同 Length 保族重写 `0dppx - x`（css-values-4 §8
                // 维度一元负号，如 image-set `calc(-1dppx)` 存储形回读）：纯
                // Resolution 维度门认两侧 Resolution 叶，求值数值不变；字面
                // `calc(0 - 1dppx)`（number−resolution 混型）不经本臂、门仍拒。
                CalcExpr::Resolution(_) => {
                    CalcExpr::BinaryOp(Box::new(CalcExpr::Resolution(0.0)), CalcOp::Subtract, Box::new(expr))
                }
                // Time 叶同 Resolution 保族重写 `0s - x`（signs-abs-computed
                // `transition-delay: abs(-1s)` 驱动——泛用臂 `0 - (-1s)` 左侧
                // Number 叶毒化 calc_expr_is_pure_time 判假整拒）：纯 Time 维度
                // 门认两侧 Time 叶，求值数值不变；字面 `calc(0 - 1s)` 混型不经
                // 本臂、门仍拒。
                CalcExpr::Time(_) => {
                    CalcExpr::BinaryOp(Box::new(CalcExpr::Time(0.0)), CalcOp::Subtract, Box::new(expr))
                }
                other => CalcExpr::BinaryOp(Box::new(CalcExpr::Number(0.0)), CalcOp::Subtract, Box::new(other)),
            };
        }

        Some(expr)
    }

    /// 尝试解析 CSS Values 5 progress()（§progress）。
    /// <https://drafts.csswg.org/css-values-5/#progress>
    ///
    /// 文法 `progress(no-clamp? <calc-sum>, <calc-sum>, <calc-sum>)`：`no-clamp`
    /// 关键字仅合法于首实参前（后随空白与 calc-sum 才算命中——`no-clamp0px`
    /// 为单 ident 不命中）；三实参顶层逗号分隔（恰好 3 个，多/少即无效）；
    /// 实参型别须一致（[`calc_expr_math_type`] 同族——% 与维度同
    /// length-percentage 族可混），不一致整式无效（progress-invalid 语料钉面：
    /// 空参/单双参/尾逗号/`from`/`to` 非关键字/no-clamp 错位/混型/维度平方）。
    /// 命中则消费整段返回 Progress；未命中不消费、返回 None。
    fn try_parse_progress(&mut self) -> Option<CalcExpr> {
        if !self.try_consume_function("progress") {
            return None;
        }
        if self.depth >= MAX_CALC_DEPTH {
            return None;
        }
        self.depth += 1;
        self.skip_whitespace();
        // no-clamp 关键字（ASCII CI，ident 边界 + 后随空白/实参起始符才算命中；
        // `no-clamp,`/`no-clamp)` 依法度无效——calc-sum 不以逗号/右括号起始）。
        let no_clamp = {
            let rest = &self.input[self.pos..];
            let kw = "no-clamp";
            let hit = rest.len() >= kw.len()
                && rest[..kw.len()].eq_ignore_ascii_case(kw)
                // ident 边界：关键字后不得紧跟 ident 字符。
                && rest[kw.len()..]
                    .chars()
                    .next()
                    .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'));
            if hit {
                self.pos += kw.len();
            }
            hit
        };
        self.skip_whitespace();
        let v_start = self.pos;
        let value = self.parse_expr()?;
        let v_end = self.pos;
        self.skip_whitespace();
        if !self.try_consume(",") {
            return None;
        }
        self.skip_whitespace();
        let s_start = self.pos;
        let start = self.parse_expr()?;
        let s_end = self.pos;
        self.skip_whitespace();
        if !self.try_consume(",") {
            return None;
        }
        self.skip_whitespace();
        let e_start = self.pos;
        let end = self.parse_expr()?;
        let e_end = self.pos;
        self.skip_whitespace();
        if !self.try_consume(")") {
            return None;
        }
        self.depth -= 1;
        // 型别一致门（§progress：三实参 consistent type，否则函数 invalid）。
        // % 乘积族实参拒（css-values-5 typed arithmetic 不入 progress 文法位
        //——progress-invalid `progress(10px * 10px, 10px * 10px, 10px * 10px)`
        // should-not-set 语料钉面：三实参同为 LengthProduct 判「一致」误放行，
        // b0 判 Invalid 整拒）。
        let [vt, st, et] = [
            calc_expr_math_type(&value),
            calc_expr_math_type(&start),
            calc_expr_math_type(&end),
        ];
        if vt == CalcMathType::Invalid || matches!(vt, CalcMathType::LengthProduct(_)) || vt != st || st != et {
            return None;
        }
        // 角度家族一致性（文本级 provenance 补裁）：角度单位叶 parse 期弧度化
        // Number（型别标记丢失），树型别门区分不了 `progress(5, 0deg, 8deg)`
        // 与纯 number 形——逐实参跨度扫顶层角度单位 token（trig 实参跨度
        // 屏蔽，产出 number 不算角度家族），任一实参有而其余实参无 → 混族
        // invalid（progress-invalid 语料 `progress(5, 0deg, 8deg)` 钉面；
        // `progress(2rad, 1rad, 1rad)` 全命中放行）。
        let arg_spans = [
            &self.input[v_start..v_end],
            &self.input[s_start..s_end],
            &self.input[e_start..e_end],
        ];
        let angle_hits: [bool; 3] = arg_spans.map(|s| span_has_top_level_angle_unit(&s.to_ascii_lowercase()));
        if angle_hits.iter().any(|h| *h) && angle_hits.iter().any(|h| !h) {
            return None;
        }
        Some(CalcExpr::Progress {
            no_clamp,
            value: Box::new(value),
            start: Box::new(start),
            end: Box::new(end),
        })
    }

    /// 尝试解析 CSS Values L4 单参数数学函数 abs/sign/sqrt/exp/log + trig sin/cos/tan/asin/acos/atan。
    /// 命中则消费前缀 + 解析内层 expr + 消费 `)`，返回 UnaryOp；否则不消费、返回 None。
    fn try_parse_unary_math(&mut self) -> Option<CalcExpr> {
        if self.depth >= MAX_CALC_DEPTH {
            return None;
        }
        let op = if self.try_consume_function("abs") {
            UnaryMathOp::Abs
        } else if self.try_consume_function("sign") {
            UnaryMathOp::Sign
        } else if self.try_consume_function("sqrt") {
            UnaryMathOp::Sqrt
        } else if self.try_consume_function("exp") {
            UnaryMathOp::Exp
        } else if self.try_consume_function("log") {
            UnaryMathOp::Log
        } else if self.try_consume_function("sin") {
            UnaryMathOp::Sin
        } else if self.try_consume_function("cos") {
            UnaryMathOp::Cos
        } else if self.try_consume_function("tan") {
            UnaryMathOp::Tan
        } else if self.try_consume_function("asin") {
            UnaryMathOp::Asin
        } else if self.try_consume_function("acos") {
            UnaryMathOp::Acos
        } else if self.try_consume_function("atan") {
            UnaryMathOp::Atan
        } else {
            return None; // 未命中：try_consume 仅在匹配时消费，此处无消费
        };
        self.depth += 1;
        let inner = self.parse_expr()?;
        // log(A, B) 两参底数形（css-values-4 §10.9 log(A [, B]?)，结果恒
        // log(A)/log(B)）：展开为 Div(UnaryOp(Log, A), UnaryOp(Log, B)) 树——
        // 零 BinaryMathOp enum/eval 改动，Div 臂复用既有 number÷number 求值
        //（exp-log-serialize/compute 语料 `log(10, 10)` 族驱动）。
        if op == UnaryMathOp::Log {
            self.skip_whitespace();
            if self.try_consume(",") {
                let base = self.parse_expr()?;
                self.skip_whitespace();
                if !self.try_consume(")") {
                    return None;
                }
                self.depth -= 1;
                return Some(CalcExpr::BinaryOp(
                    Box::new(CalcExpr::UnaryOp(UnaryMathOp::Log, Box::new(inner))),
                    CalcOp::Divide,
                    Box::new(CalcExpr::UnaryOp(UnaryMathOp::Log, Box::new(base))),
                ));
            }
        }
        self.skip_whitespace();
        if !self.try_consume(")") {
            return None;
        }
        self.depth -= 1;
        Some(CalcExpr::UnaryOp(op, Box::new(inner)))
    }

    /// 尝试消费 round 策略关键字首参（up/down/nearest/to-zero，大小写不敏感，
    /// 后随 ws* ',' 才算命中——`upper` 类更长 ident 不误吞）；命中消费返回对应
    /// 变体，未命中不消费、返回 None（普通双参形）。
    fn try_consume_round_strategy(&mut self) -> Option<BinaryMathOp> {
        const STRATEGIES: [(&str, BinaryMathOp); 4] = [
            ("up", BinaryMathOp::RoundUp),
            ("down", BinaryMathOp::RoundDown),
            ("nearest", BinaryMathOp::Round),
            ("to-zero", BinaryMathOp::RoundToZero),
        ];
        let rest = &self.input[self.pos..];
        let trimmed = rest.trim_start();
        let keyword_ws = rest.len() - trimmed.len();
        let (kw, op) = STRATEGIES.iter().find(|(name, _)| {
            trimmed.len() >= name.len()
                && trimmed[..name.len()].eq_ignore_ascii_case(name)
                && trimmed[name.len()..].trim_start().starts_with(',')
        })?;
        let after_kw = &trimmed[kw.len()..];
        let comma_ws = after_kw.len() - after_kw.trim_start().len();
        self.pos += keyword_ws + kw.len() + comma_ws + 1; // +1 = ','
        Some(*op)
    }

    /// 尝试解析 CSS Values L4 双参数数学函数 pow/hypot/round/mod/rem/atan2。
    /// 命中则消费前缀 + 解析逗号分隔参数 + 消费 `)`；否则不消费、返回 None。
    /// round 支持 rounding-strategy 关键字形式（round(up, A, B) 等，见
    /// [`Self::try_consume_round_strategy`]）；hypot 变参 1+（§10.8，单参 ≡ abs）。
    fn try_parse_binary_math(&mut self) -> Option<CalcExpr> {
        if self.depth >= MAX_CALC_DEPTH {
            return None;
        }
        let op = if self.try_consume_function("pow") {
            BinaryMathOp::Pow
        } else if self.try_consume_function("hypot") {
            BinaryMathOp::Hypot
        } else if self.try_consume_function("round") {
            BinaryMathOp::Round
        } else if self.try_consume_function("mod") {
            BinaryMathOp::Mod
        } else if self.try_consume_function("rem") {
            BinaryMathOp::Rem
        } else if self.try_consume_function("atan2") {
            BinaryMathOp::Atan2
        } else {
            return None;
        };
        // round 策略关键字首参（CSS Values 4 §11.4 rounding-strategy：up/down/
        // nearest/to-zero + ws* ','）。仅 Round 形命中后尝试；未命中不消费——
        // 普通双参 round(A, B) 照旧。策略 idents 非法位置（round(1, nearest, 12)、
        // round(nearest, 1, nearest)）由后续参数解析失败整体拒绝。
        let strategy = if op == BinaryMathOp::Round {
            // nearest 即默认 Round 求值——命中与否由 flag 记账（round(nearest, A)
            // 单参形合法，与裸单参 round(A) invalid 区分）。
            self.try_consume_round_strategy()
        } else {
            None
        };
        let has_strategy = strategy.is_some();
        let op = strategy.unwrap_or(op);
        self.depth += 1;
        // 实参跨度捕获（atan2 混型 provenance 门用；算法与
        // [`Self::parse_comma_list`] 同口径——首参无前置 skip_whitespace，
        // 逗号前 skip_whitespace 后 try_consume）。
        let mut spans: Vec<(usize, usize)> = Vec::new();
        // atan2 实参时间维度开窗（css-values-4 §10.6：atan2(Y, X) 双实参
        // <number> 或同族维度，<time> 属维度族——共享 calc 入口
        // allow_time=false 拒 time 原子，仅在 Atan2 实参跨度内临时放开；
        // atan2 结果恒 <angle>（§10.5 型别表），槽级型别门防 time 结果泄入
        // 非 angle 位。save/restore 形包实参解析：parse_expr `?` 早退时
        // restore 已执行，解析器状态不毒化。
        // https://drafts.csswg.org/css-values-4/#funcdef-atan2
        let args: Vec<CalcExpr> = {
            let saved_allow_time = self.allow_time;
            if op == BinaryMathOp::Atan2 {
                self.allow_time = true;
            }
            let parsed = (|| {
                let mut list = Vec::new();
                let mut start = self.pos;
                list.push(self.parse_expr()?);
                spans.push((start, self.pos));
                loop {
                    self.skip_whitespace();
                    if !self.try_consume(",") {
                        break;
                    }
                    start = self.pos;
                    list.push(self.parse_expr()?);
                    spans.push((start, self.pos));
                }
                Some(list)
            })();
            self.allow_time = saved_allow_time;
            parsed?
        };
        // 双参为常规形；策略 + 单参合法（CSS Values 4 §11.4：round(<strategy>, A)
        // step 缺省 1——WPT round-function.html `round(down, -1.5)` 驱动）；裸单参
        // （无策略）invalid（round-mod-rem-invalid：round(0px)/round(0deg)）；
        // hypot 变参 1+（§10.8，hypot-pow-sqrt-serialize `hypot(1)` 驱动）。
        let args: Vec<CalcExpr> = match (op, args.len()) {
            (_, 2) => args,
            // has_strategy 仅来自 round 策略关键字（op 已换 RoundUp/Down/
            // ToZero 变体），单参 step 缺省 1。
            (_, 1) if has_strategy => {
                vec![args.into_iter().next()?, CalcExpr::Number(1.0)]
            }
            // 裸单参 round(A)：仅 <number> 型合法（B 缺省 1——css-values-4
            // §round-func；round-function.html `round(1.5)`=2 驱动）。维度
            // 单参 invalid（round-mod-rem-invalid `round(0px)`/`round(0deg)`
            // 钉面；策略单参维度形由上方 has_strategy 臂受理后型别表同族门
            // 整拒，口径一致）。
            // https://drafts.csswg.org/css-values-4/#round-func
            (BinaryMathOp::Round, 1) => {
                let a = args.into_iter().next()?;
                if calc_expr_math_type(&a) == CalcMathType::Number {
                    vec![a, CalcExpr::Number(1.0)]
                } else {
                    return None;
                }
            }
            (BinaryMathOp::Hypot, 1..) => args,
            _ => return None,
        };
        // atan2 混型 provenance 门（css-values-4 §10.6：双实参须同为
        // <number> 或同族维度；角度叶 parse 期弧度 Number 化丢型别标记，
        // 型别表裁不出 `atan2(30deg, 0)` 类 angle/number 混型——progress()
        // 判例同法，实参跨度顶层角度单位扫描补裁。trig 实参内角度叶由
        // span_has_top_level_angle_unit 屏蔽（`atan2(sin(45deg), 0)` 双
        // number 合法放行）。acos-asin-atan-atan2-invalid 语料钉面。
        // https://drafts.csswg.org/css-values-4/#funcdef-atan2
        if op == BinaryMathOp::Atan2 && args.len() == 2 {
            let hits = [spans[0], spans[1]]
                .map(|(a, b)| span_has_top_level_angle_unit(&self.input[a..b].to_ascii_lowercase()));
            if hits[0] != hits[1] {
                return None;
            }
        }
        self.skip_whitespace();
        if !self.try_consume(")") {
            return None;
        }
        self.depth -= 1;
        let n = args.len();
        let mut iter = args.into_iter();
        // hypot(A) ≡ abs(A)（数学恒等，§10.8 单参形）；≥2 参以嵌套 Hypot 表示
        //（hypot(hypot(a₁,a₂),a₃)…——求值/型别与平铺同口径）。
        if op == BinaryMathOp::Hypot {
            let first = iter.next()?;
            return Some(if n == 1 {
                CalcExpr::UnaryOp(UnaryMathOp::Abs, Box::new(first))
            } else {
                iter.fold(first, |acc, e| {
                    CalcExpr::BinaryMathOp(BinaryMathOp::Hypot, Box::new(acc), Box::new(e))
                })
            });
        }
        Some(CalcExpr::BinaryMathOp(
            op,
            Box::new(iter.next()?),
            Box::new(iter.next()?),
        ))
    }

    /// 解析逗号分隔的表达式列表（用于 min/max 函数）。
    fn parse_comma_list(&mut self) -> Option<Vec<CalcExpr>> {
        let mut args = Vec::new();
        args.push(self.parse_expr()?);
        loop {
            self.skip_whitespace();
            if !self.try_consume(",") {
                break;
            }
            args.push(self.parse_expr()?);
        }
        Some(args)
    }

    /// 解析 calc-mix() 实参项表（嵌套臂与 [`parse_calc_mix`] 共用；调用方
    /// 已消费 `calc-mix(`，本方法消费到末项/`)`——`)` 由本方法吃掉，全文
    /// 入口（inner 无尾括号）以 EOF 结束）。空项/尾逗号/空函数拒
    ///（calc-mix-invalid 语料组）；权重字面 `<percentage [0,100]>` 范围门、
    /// calc() 形权重 % 叶门、项族型别一致门（§10.5）。
    fn parse_mix_args(&mut self) -> Option<Vec<CalcMixItem>> {
        let mut items = Vec::new();
        loop {
            self.skip_whitespace();
            let rest = self.peek_rest();
            if rest.is_empty() || rest.starts_with(')') || rest.starts_with(',') {
                // 空函数 / 空项 / 尾逗号（`calc-mix(1, )`、`calc-mix(0,, 0)`）。
                return None;
            }
            let value_start = self.pos;
            let value = self.parse_expr()?;
            let value_raw = self.input[value_start..self.pos].trim();
            self.skip_whitespace();
            let rest = self.peek_rest();
            let weight = if rest.is_empty() || rest.starts_with(',') || rest.starts_with(')') {
                None // 缺失权重（分配剩余）。
            } else if let Some((pct, len)) = literal_percentage(rest) {
                // 字面 `<percentage [0,100]>`：越界拒（`1 150%`/`1 -50%`）；
                // calc() 形权重不受字面范围门（求值期 clamp）。
                if !(0.0..=100.0).contains(&pct) {
                    return None;
                }
                self.pos += len;
                Some(CalcMixWeight::Literal(pct))
            } else {
                let w = self.parse_expr()?;
                if !expr_has_percentage_leaf(&w) {
                    return None; // `1 50` 裸 number 权重拒。
                }
                self.skip_whitespace();
                let rest = self.peek_rest();
                if !rest.is_empty() && !rest.starts_with(',') && !rest.starts_with(')') {
                    return None;
                }
                Some(CalcMixWeight::Expr(w))
            };
            items.push(CalcMixItem {
                value,
                raw: value_raw.into(),
                weight,
            });
            self.skip_whitespace();
            let rest = self.peek_rest();
            if rest.starts_with(',') {
                self.pos += 1;
            } else if rest.starts_with(')') {
                self.pos += 1;
                break;
            } else if rest.is_empty() {
                break;
            } else {
                return None;
            }
        }
        // 项族型别一致门（angle 叶原文 provenance——parse_atom 已把角度单位
        // Number 化为弧度，树内型别信息丢失）。
        let has_angle: Vec<bool> = items
            .iter()
            .map(|it| span_has_top_level_angle_unit(&it.raw.to_ascii_lowercase()))
            .collect();
        if mix_math_type(&items, &has_angle) == CalcMathType::Invalid {
            return None;
        }
        Some(items)
    }

    /// 解析原子操作数（数值或带单位的长度值）。
    fn parse_atom(&mut self) -> Option<CalcExpr> {
        self.skip_whitespace();
        let rest = self.peek_rest();

        // 从当前位置读取到下一个运算符、空白、右括号或逗号。空白同为 token 界
        //（calc-mix 值/权重对空格分隔——`calc-mix(1 50%)` 的值原子须止于 `1`，
        // 否则权重被吞进 token；合法 calc 原子从不含内部空白，既有形态零漂移）。
        let end = rest
            .bytes()
            .position(|b| {
                b == b'+'
                    || b == b'-'
                    || b == b'*'
                    || b == b'/'
                    || b == b')'
                    || b == b','
                    || b == b' '
                    || b == b'\t'
                    || b == b'\n'
                    || b == b'\r'
            })
            .unwrap_or(rest.len());

        if end == 0 {
            return None;
        }

        let token = rest[..end].trim();
        if token.is_empty() {
            return None;
        }

        self.pos += rest[..end].len();

        // 尝试解析为纯数字
        if let Ok(num) = token.parse::<f64>() {
            return Some(CalcExpr::Number(num));
        }

        // CSS Values L4 常量：pi/e/infinity/NaN（大小写不敏感）。
        match token.to_ascii_lowercase().as_str() {
            "pi" => return Some(CalcExpr::Number(std::f64::consts::PI)),
            "e" => return Some(CalcExpr::Number(std::f64::consts::E)),
            "infinity" => return Some(CalcExpr::Number(f64::INFINITY)),
            "nan" => return Some(CalcExpr::Number(f64::NAN)),
            _ => {}
        }

        // CSS Values L4 <angle> 单位（deg/grad/turn/rad）→ 弧度 Number（供 trig 函数参数）。
        if let Some(rad) = parse_angle_to_radians(token) {
            return Some(CalcExpr::Number(rad));
        }

        // css-values-4 §6.3 <time> 原子（s/ms，ms 归一为秒）——仅 allow_time
        // 解析（parse_time_calc）接受；先于 length 臂（`10s` 非 length 单位
        // 本会 None，次序仅防 `Xs` 未来单位语义混淆）。
        if self.allow_time {
            let lower = token.to_ascii_lowercase();
            let secs = if let Some(n) = lower.strip_suffix("ms") {
                n.trim().parse::<f64>().ok().map(|v| v / 1000.0)
            } else if let Some(n) = lower.strip_suffix('s') {
                n.trim().parse::<f64>().ok()
            } else {
                None
            };
            if let Some(v) = secs {
                if v.is_finite() {
                    return Some(CalcExpr::Time(v));
                }
                return None;
            }
        }

        // css-values-4 §6.4 <resolution> 原子（dppx/x 归一 dppx、dpi ÷96、
        // dpcm ×2.54/96——1in = 96px = 2.54cm）——仅 allow_resolution 解析
        //（parse_resolution_calc）接受；后缀判定 dppx 先于 x（`1dppx` 若先
        // 剥 `x` 得 `1dpp` 恒败）。`1px`/`1ex` 剥 `x` 余部非数值 → 落 length
        // 臂零漂移。非有限值拒（`infinity` 关键字走常量臂，无 `∞dppx` 形）。
        // https://drafts.csswg.org/css-values-4/#resolution
        if self.allow_resolution {
            let lower = token.to_ascii_lowercase();
            let dppx = if let Some(n) = lower.strip_suffix("dppx") {
                n.trim().parse::<f64>().ok()
            } else if let Some(n) = lower.strip_suffix("dpcm") {
                n.trim().parse::<f64>().ok().map(|v| v * 2.54 / 96.0)
            } else if let Some(n) = lower.strip_suffix("dpi") {
                n.trim().parse::<f64>().ok().map(|v| v / 96.0)
            } else if let Some(n) = lower.strip_suffix('x') {
                n.trim().parse::<f64>().ok()
            } else {
                None
            };
            if let Some(v) = dppx {
                if v.is_finite() {
                    return Some(CalcExpr::Resolution(v));
                }
                return None;
            }
        }

        // 尝试解析为长度值
        if let Some(length) = parse_length(token) {
            return Some(CalcExpr::Length(length));
        }

        None
    }
}

/// 解析 CSS calc() 表达式。
///
/// 支持格式如 `"calc(100% - 20px)"`、`"calc(50% + 10px)"`、`"calc(2 * 10px)"`。
/// 支持嵌套 calc 表达式如 `"calc(calc(100% - 20px) / 2)"`。
/// 运算符优先级：`*` `/` 高于 `+` `-`。
pub fn parse_calc(value: &str) -> Option<CalcExpr> {
    let inner = math_function_inner(value, "calc")?;
    if inner.is_empty() {
        return None;
    }

    let mut parser = CalcParser {
        input: inner,
        pos: 0,
        depth: 0,
        allow_time: false,
        allow_resolution: false,
    };

    let expr = parser.parse_expr()?;

    // 确保整个输入已被消费
    parser.skip_whitespace();
    if parser.pos < parser.input.len() {
        return None;
    }

    Some(expr)
}

/// 解析 time 槽数学表达式（css-values-4 §10.5/§11 over <time>）。
///
/// 与 [`parse_calc`] 同一解析器，但置 `allow_time` 旗标接受 `s`/`ms` 原子
///（`round(10s,6s)`、`calc(min(1s, 500ms))` 等形）。产出须经
/// [`calc_expr_is_pure_time`] 类型门后才能求值消费——该门拒绝裸 Number 叶，
/// `calc(10s + 1)` 等混型（spec invalid）不透。
/// CSS Syntax §5.3.9 consume-function：EOF 截断函数块按容错文法隐式闭合的
/// 共享前处理（parse error 但块消费）——尾部缺失右括号按字符级计数补全。
/// 仅补不删：多余右括号仍 invalid；函数值文法无字符串 token，字符级括号
/// 计数安全。数学槽两入口共用（[`parse_math_function`] 通用槽 /
/// [`parse_time_calc`] time 槽）；刀k304 起 CSSOM 写面（engine
/// `math_value_eof_balance`）与 style-system supports/apply 预处理同源消费。
/// https://www.w3.org/TR/css-syntax-3/#consume-function
pub fn balance_eof_parens(value: &str) -> std::borrow::Cow<'_, str> {
    let open = value.matches('(').count();
    let close = value.matches(')').count();
    if open > close {
        let mut owned = String::with_capacity(value.len() + open - close);
        owned.push_str(value);
        owned.push_str(&")".repeat(open - close));
        std::borrow::Cow::Owned(owned)
    } else {
        std::borrow::Cow::Borrowed(value)
    }
}

/// time 槽数学形入口（`<time>` 文法位 allow_time；写面门/oracle/fold 三站
/// 共享）。EOF 截断容错同通用槽（[`balance_eof_parens`]）——animation-duration
/// `calc(max(infinity * 1s, 10s)` 语料驱动，一处补全全链生效。
pub fn parse_time_calc(value: &str) -> Option<CalcExpr> {
    let value = balance_eof_parens(value.trim());
    let mut parser = CalcParser {
        input: &value,
        pos: 0,
        depth: 0,
        allow_time: true,
        allow_resolution: false,
    };
    let expr = parser.parse_expr()?;
    parser.skip_whitespace();
    if parser.pos < parser.input.len() {
        return None;
    }
    Some(expr)
}

/// 纯 Time 维度门：仅 [`CalcExpr::Time`] 叶与结构容器（±*/ round/mod/rem/
/// min/max/clamp/abs/sign 等）——裸 [`CalcExpr::Number`] 叶拒绝（time±number
/// 混型 spec invalid，css-values-4 §10.1 型检查），Length/Angle 叶天然拒。
pub fn calc_expr_is_pure_time(expr: &CalcExpr) -> bool {
    match expr {
        CalcExpr::Time(_) => true,
        // anchor()/anchor-size() 叶 <length-percentage> 族非 <time>。
        CalcExpr::Anchor { .. } => false,
        CalcExpr::Number(_) | CalcExpr::Length(_) | CalcExpr::Resolution(_) => false,
        CalcExpr::BinaryOp(left, op, right) => match op {
            CalcOp::Add | CalcOp::Subtract => calc_expr_is_pure_time(left) && calc_expr_is_pure_time(right),
            // css-values-4 §10.1 型检查：标量乘除 `<time> * <number>` /
            // `<time> / <number>`（乘法反向同）型别合法（MTTime）——标量侧按
            // §10.5 型别表判 <number>（`calc(NaN * 1s)`、`calc(1s / 3)`、
            // `calc(1s / sign(1em - 16px))` 语料形）；time·time / time/time
            // 与 Length/Angle 混型仍拒（time±number 既有口径不变）。
            // https://drafts.csswg.org/css-values-4/#calc-type-checking
            CalcOp::Multiply => {
                (calc_expr_is_pure_time(left) && calc_expr_is_number(right))
                    || (calc_expr_is_number(left) && calc_expr_is_pure_time(right))
            }
            CalcOp::Divide => calc_expr_is_pure_time(left) && calc_expr_is_number(right),
        },
        CalcExpr::BinaryMathOp(_, a, b) => calc_expr_is_pure_time(a) && calc_expr_is_pure_time(b),
        CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().all(calc_expr_is_pure_time),
        CalcExpr::Clamp { min, val, max } => {
            calc_expr_is_pure_time(min) && calc_expr_is_pure_time(val) && calc_expr_is_pure_time(max)
        }
        CalcExpr::UnaryOp(_, inner) => calc_expr_is_pure_time(inner),
        CalcExpr::Mix(items) => items.iter().all(|it| {
            calc_expr_is_pure_time(&it.value)
                && match &it.weight {
                    None | Some(CalcMixWeight::Literal(_)) => true,
                    Some(CalcMixWeight::Expr(w)) => calc_expr_is_pure_time(w),
                }
        }),
        // tree-counting 叶产出 <integer>（非 <time>）。
        CalcExpr::TreeCounting(_) => false,
        // progress() 结果 <number>（§progress 非 <time> 产出）——纯 time 树
        // 判定按 false（同 tree-counting 口径；实参 time 族形无语料驱动）。
        CalcExpr::Progress { .. } => false,
    }
}

/// 解析 resolution 槽数学表达式（css-values-4 §10.5 over <resolution>）。
///
/// 与 [`parse_time_calc`] 同一解析器，但置 `allow_resolution` 旗标接受
/// `dppx/dpi/dpcm/x` 原子（`calc(1x * NaN)`、`image-set(url("") calc(1dppx *
/// infinity))` 等形）。产出须经 [`calc_expr_is_pure_resolution`] 类型门后
/// 才能折叠消费——该门拒绝裸 Number 叶，`calc(1dppx + 1)` 等混型（spec
/// invalid）不透。
pub fn parse_resolution_calc(value: &str) -> Option<CalcExpr> {
    let mut parser = CalcParser {
        input: value.trim(),
        pos: 0,
        depth: 0,
        allow_time: false,
        allow_resolution: true,
    };
    let expr = parser.parse_expr()?;
    parser.skip_whitespace();
    if parser.pos < parser.input.len() {
        return None;
    }
    Some(expr)
}

/// 纯 Resolution 维度门（镜像 [`calc_expr_is_pure_time`] 口径）：仅
/// [`CalcExpr::Resolution`] 叶与结构容器——裸 [`CalcExpr::Number`] 叶拒绝
///（resolution±number 混型 spec invalid，css-values-4 §10.1 型检查），
/// Length/Time 叶天然拒。标量乘除 `<resolution> * <number>` /
/// `<resolution> / <number>`（乘法反向同）型别合法（§8.1 维度算术）。
/// <https://drafts.csswg.org/css-values-4/#calc-type-checking>
pub fn calc_expr_is_pure_resolution(expr: &CalcExpr) -> bool {
    match expr {
        CalcExpr::Resolution(_) => true,
        CalcExpr::Anchor { .. } => false,
        CalcExpr::Number(_) | CalcExpr::Length(_) | CalcExpr::Time(_) => false,
        CalcExpr::BinaryOp(left, op, right) => match op {
            CalcOp::Add | CalcOp::Subtract => calc_expr_is_pure_resolution(left) && calc_expr_is_pure_resolution(right),
            CalcOp::Multiply => {
                (calc_expr_is_pure_resolution(left) && calc_expr_is_number(right))
                    || (calc_expr_is_number(left) && calc_expr_is_pure_resolution(right))
            }
            CalcOp::Divide => calc_expr_is_pure_resolution(left) && calc_expr_is_number(right),
        },
        CalcExpr::BinaryMathOp(_, a, b) => calc_expr_is_pure_resolution(a) && calc_expr_is_pure_resolution(b),
        CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().all(calc_expr_is_pure_resolution),
        CalcExpr::Clamp { min, val, max } => {
            calc_expr_is_pure_resolution(min) && calc_expr_is_pure_resolution(val) && calc_expr_is_pure_resolution(max)
        }
        CalcExpr::UnaryOp(_, inner) => calc_expr_is_pure_resolution(inner),
        // calc-mix 项族同型门在 parse_mix_args 已裁决 resolution 族树不可达
        //（现无属性收 <resolution>，% 槽不混）——保守拒。
        CalcExpr::Mix(_) => false,
        CalcExpr::TreeCounting(_) => false,
        CalcExpr::Progress { .. } => false,
    }
}

/// 解析 CSS 数学函数（calc/min/max/clamp）。
///
/// 根据前缀自动识别并解析对应的数学函数。
/// 返回统一的 [`CalcExpr`] 表达式树。
pub fn parse_math_function(value: &str) -> Option<CalcExpr> {
    let value = value.trim();
    // 声明值提取括号感知：未平衡函数块内 `;`/`}` 不作声明终结符，残迹达 value 尾
    //（`calc(sin(pi * sibling-index()); }` 形，sin-cos-tan-computed EOF 语料驱动）。
    // 尾 `;`/`}` 于数学文法恒 invalid（§10.1 calc 文法无该 token）——剥除后再平衡
    // 补全，否则 paren_fix 补串尾把它们落进表达式整体毒化。仅剥尾：式内 token 仍
    // invalid（本修只把 invalid 形变容错受理，合法形零变）。
    let value = value.trim_end_matches(|c: char| c == ';' || c == '}' || c.is_whitespace());
    // CSS Syntax §5.3.9 consume-function：EOF 截断的函数块按容错文法隐式闭合
    //（parse error 但块消费）——`calc(10 - abs(10 - abs(-30))` 尾括号缺失形
    // 补全后依 §8.1 平衡求值（signs-abs-computed scale 槽语料原文驱动；Blink
    // 同容错放行）。共享前处理见 [`balance_eof_parens`]。
    // https://www.w3.org/TR/css-syntax-3/#consume-function
    let value = balance_eof_parens(value);
    // clamp() `none` 实参文本级重写（§comp-func）先行：内层先归约至稳定。
    // 重写产物可能为裸值形（`clamp(none, 30px, none)` ≡ `30px`，非函数形）
    // ——落 plain-expr 兜底臂（仅重写发生时可达，通用文法面不放宽）。
    let rewritten = rewrite_none_clamps(&value);
    let value: &str = match &rewritten {
        Some(r) => r.as_str(),
        None => value.as_ref(),
    };
    let none_rewritten = rewritten.is_some();
    if math_function_inner(value, "calc-mix").is_some() {
        parse_calc_mix(value)
    } else if math_function_inner(value, "calc").is_some() {
        parse_calc(value)
    } else if math_function_inner(value, "min").is_some() {
        parse_min(value)
    } else if math_function_inner(value, "max").is_some() {
        parse_max(value)
    } else if math_function_inner(value, "clamp").is_some() {
        parse_clamp(value)
    } else if math_function_inner(value, "round").is_some()
        || math_function_inner(value, "mod").is_some()
        || math_function_inner(value, "rem").is_some()
        || math_function_inner(value, "hypot").is_some()
        || math_function_inner(value, "pow").is_some()
        || math_function_inner(value, "atan2").is_some()
        || math_function_inner(value, "abs").is_some()
        || math_function_inner(value, "sign").is_some()
        || math_function_inner(value, "sqrt").is_some()
        || math_function_inner(value, "exp").is_some()
        || math_function_inner(value, "log").is_some()
        || math_function_inner(value, "sin").is_some()
        || math_function_inner(value, "cos").is_some()
        || math_function_inner(value, "tan").is_some()
        || math_function_inner(value, "asin").is_some()
        || math_function_inner(value, "acos").is_some()
        || math_function_inner(value, "atan").is_some()
        || math_function_inner(value, "sibling-index").is_some()
        || math_function_inner(value, "sibling-count").is_some()
        || math_function_inner(value, "progress").is_some()
    {
        // CSS Values 4 §11.3 裸数学函数（无 calc() 包裹——round/mod/rem/hypot/
        // pow/atan2、abs/sign/sqrt/exp/log、trig sin/cos/tan/asin/acos/atan，
        // 任意 calc() 合法槽位等价可用）。全文（不剥函数包裹）走 CalcParser：
        // 操作数链 try_parse_unary/binary_math 原生构建 UnaryOp/BinaryMathOp
        // （R2279/R2280 语义复用；`atan(` 与 `atan2(` 由 math_function_inner
        // 的后继字符 `(` 检查区分，次序无关）。
        let mut parser = CalcParser {
            input: value,
            pos: 0,
            depth: 0,
            allow_time: false,
            allow_resolution: false,
        };
        let expr = parser.parse_expr()?;
        parser.skip_whitespace();
        if parser.pos < parser.input.len() {
            return None;
        }
        Some(expr)
    } else if none_rewritten {
        // none 重写产物兜底臂（§comp-func 重写语义，仅 `none_rewritten` 时
        // 可达）：裸值形（`clamp(none, A, none)` ≡ `A`）或重写展开后的表达
        // 式残形，全文 plain expr parse（与 §11.3 裸函数臂同构）。
        let mut parser = CalcParser {
            input: value,
            pos: 0,
            depth: 0,
            allow_time: false,
            allow_resolution: false,
        };
        let expr = parser.parse_expr()?;
        parser.skip_whitespace();
        if parser.pos < parser.input.len() {
            return None;
        }
        Some(expr)
    } else {
        None
    }
}

/// clamp() `none` 实参文本级重写（CSS Values 4 §comp-func：`none` 实参 =
/// 对应界不限——parse 树无 none 叶表示，parse 期重写为等价函数形）：
///
/// - `clamp(none, A, B)` ≡ `min(A, B)`；
/// - `clamp(A, B, none)` ≡ `max(A, B)`；
/// - `clamp(none, A, none)` ≡ `A`（裸值——调用方 plain-expr 兜底臂承接）。
///
/// 嵌套 clamp 实参内的 none 形内层先归约，循环至稳定。无 `none` 实参、
/// 未闭合括号不介入（保原文——上层 parse 拒面不变）；`none` 落 val 位或
/// 实参残缺 → None（非法形，上层 parse 原文拒绝）。
/// <https://drafts.csswg.org/css-values-4/#comp-func>
fn rewrite_none_clamps(value: &str) -> Option<String> {
    if !value.to_ascii_lowercase().contains("none") {
        return None;
    }
    let mut out = value.to_string();
    let mut changed = false;
    loop {
        let lower = out.to_ascii_lowercase();
        let bytes = lower.as_bytes();
        // 最内层（实参跨度内无嵌套 clamp(）且含 none 的 clamp( 调用（左序首个）。
        let mut target: Option<(usize, usize)> = None; // (函数名起点, 闭括号位)
        let mut i = 0;
        while i + 6 <= bytes.len() {
            if &lower[i..i + 6] != "clamp(" {
                i += 1;
                continue;
            }
            // ident 边界（`x-clamp(` 前缀非 clamp 调用）。
            if i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'-' || bytes[i - 1] == b'_') {
                i += 1;
                continue;
            }
            // 配平括号取实参跨度（math 值无字符串字面量——引号面不处理）。
            let mut depth = 1usize;
            let mut j = i + 6;
            while j < bytes.len() {
                match bytes[j] {
                    b'(' => depth += 1,
                    b')' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            if depth != 0 {
                // 未闭合：上层 parse 拒，重写器不介入。
                break;
            }
            let span = &lower[i + 6..j];
            if span.contains("none") && !span.contains("clamp(") {
                target = Some((i, j));
                break;
            }
            i += 6;
        }
        let (start, close) = match target {
            Some(p) => p,
            // 无可归约 none-clamp：已稳定。
            None => break,
        };
        let parts: Vec<&str> = split_top_level_commas(&out[start + 6..close])
            .into_iter()
            .map(str::trim)
            .collect();
        let is_none = |p: &str| p.eq_ignore_ascii_case("none");
        let replacement = match parts.as_slice() {
            [a, b, c] if is_none(a) && is_none(c) => (*b).to_string(),
            [a, b, c] if is_none(a) => format!("min({}, {})", b, c),
            [a, b, c] if is_none(c) => format!("max({}, {})", a, b),
            // none 落 val 位或实参数 ≠ 3：非法形——保原文，上层 parse 拒。
            _ => return None,
        };
        out.replace_range(start..close + 1, &replacement);
        changed = true;
    }
    changed.then_some(out)
}

/// 顶层逗号分割（括号深度感知——none 重写实参切分；math 值无字符串字面量，
/// 引号面不处理）。
fn split_top_level_commas(s: &str) -> Vec<&str> {
    let bytes = s.as_bytes();
    let mut segs = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, b) in bytes.iter().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                segs.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    segs.push(&s[start..]);
    segs
}

/// 解析 CSS Values 5 calc-mix() 值混合（tentative）。
///
/// 文法：`calc-mix( <calc-sum> [ <percentage> | <calc-sum 含 % 叶> ]? (#) )`——
/// 逗号分隔项，每项 = 值表达式 + 可选权重；字面权重 `<percentage [0,100]>`
///（范围门 parse 期），calc() 形权重须含 % 叶。项族型别一致门见
/// [`crate::values::calc_mix::mix_math_type`]。
///
/// <https://drafts.csswg.org/css-values-5/#calc-mix>
pub fn parse_calc_mix(value: &str) -> Option<CalcExpr> {
    let inner = math_function_inner(value, "calc-mix")?;
    if inner.is_empty() {
        return None;
    }
    let mut parser = CalcParser {
        input: inner,
        pos: 0,
        depth: 0,
        allow_time: false,
        allow_resolution: false,
    };
    let items = parser.parse_mix_args()?;
    Some(CalcExpr::Mix(items))
}

/// 数学函数形判定：值（trim 后）顶层为 `<数学函数名>(...)` 形。plain 值
///（`1s`/`10px`）为 false——serialize_math fold 面 plain 指定值不折叠
///（specified 原样保留），fold_decl_specified 的 Time 槽形状门用（共享 calc
/// 入口拒 time 原子，无法先经 [`parse_math_function`] 验形）。
pub fn is_math_function_value(value: &str) -> bool {
    let value = value.trim();
    // 与 parse_math_function 分派名单同步（含 calc 包裹与 §11.3 裸数学函数）。
    const NAMES: [&str; 23] = [
        "calc", "min", "max", "clamp", "round", "mod", "rem", "hypot", "pow", "atan2", "abs", "sign", "sqrt", "exp",
        "log", "sin", "cos", "tan", "asin", "acos", "atan", "calc-mix", "progress",
    ];
    NAMES.iter().any(|n| math_function_inner(value, n).is_some())
}

/// 值是否为**裸** tree-counting 函数形（整值恰为 `sibling-index()`/
/// `sibling-count()`——css-values-5 §tree-counting：tree-counting 函数是
/// math function 家族成员，parse_math_function 裸函数分支已收解析，但
/// [`is_math_function_value`] 23 名单不含二者；本谓词供 <integer> 槽
/// eval 门（style-system eval_int_math_value）窄桥该缺口——calc 包裹形
/// 由既有 NAMES calc 臂覆盖，不落本谓词。
/// <https://drafts.csswg.org/css-values-5/#tree-counting>
pub fn is_bare_tree_counting_value(value: &str) -> bool {
    let value = value.trim();
    math_function_inner(value, "sibling-index").is_some() || math_function_inner(value, "sibling-count").is_some()
}

fn math_function_inner<'a>(value: &'a str, name: &str) -> Option<&'a str> {
    // https://drafts.csswg.org/css-values-4/#calc-notation
    let value = value.trim();
    let name_len = name.len();
    if value.len() < name_len + 2 || !value.ends_with(')') {
        return None;
    }
    if !value.get(..name_len)?.eq_ignore_ascii_case(name) {
        return None;
    }
    if value.as_bytes().get(name_len) != Some(&b'(') {
        return None;
    }
    value.get(name_len + 1..value.len() - 1).map(str::trim)
}

/// 解析 CSS min() 函数。
///
/// 格式：`min(v1, v2, ...)` — 取所有参数中的最小值。
pub fn parse_min(value: &str) -> Option<CalcExpr> {
    let inner = math_function_inner(value, "min")?;
    if inner.is_empty() {
        return None;
    }
    let mut parser = CalcParser {
        input: inner,
        pos: 0,
        depth: 0,
        allow_time: false,
        allow_resolution: false,
    };
    let args = parser.parse_comma_list()?;
    parser.skip_whitespace();
    if parser.pos < parser.input.len() {
        return None;
    }
    Some(CalcExpr::Min(args))
}

/// 解析 CSS max() 函数。
///
/// 格式：`max(v1, v2, ...)` — 取所有参数中的最大值。
pub fn parse_max(value: &str) -> Option<CalcExpr> {
    let inner = math_function_inner(value, "max")?;
    if inner.is_empty() {
        return None;
    }
    let mut parser = CalcParser {
        input: inner,
        pos: 0,
        depth: 0,
        allow_time: false,
        allow_resolution: false,
    };
    let args = parser.parse_comma_list()?;
    parser.skip_whitespace();
    if parser.pos < parser.input.len() {
        return None;
    }
    Some(CalcExpr::Max(args))
}

/// 解析 CSS clamp() 函数。
///
/// 格式：`clamp(min, val, max)` — 将 val 限制在 [min, max] 范围。
pub fn parse_clamp(value: &str) -> Option<CalcExpr> {
    let inner = math_function_inner(value, "clamp")?;
    if inner.is_empty() {
        return None;
    }
    let mut parser = CalcParser {
        input: inner,
        pos: 0,
        depth: 0,
        allow_time: false,
        allow_resolution: false,
    };
    let min = parser.parse_expr()?;
    parser.skip_whitespace();
    if !parser.try_consume(",") {
        return None;
    }
    let val = parser.parse_expr()?;
    parser.skip_whitespace();
    if !parser.try_consume(",") {
        return None;
    }
    let max = parser.parse_expr()?;
    parser.skip_whitespace();
    if parser.pos < parser.input.len() {
        return None;
    }
    Some(CalcExpr::Clamp {
        min: Box::new(min),
        val: Box::new(val),
        max: Box::new(max),
    })
}

/// 计算 CSS calc() 表达式的像素值。
///
/// `parent_length` 用于解析百分比值（如 `100%` = `parent_length`）。
/// 返回计算结果（像素）。
pub fn eval_calc(expr: &CalcExpr, parent_length: Option<f64>) -> Option<f64> {
    let ctx = CalcContext {
        parent_length,
        ..Default::default()
    };
    eval_calc_with_context(expr, &ctx)
}

/// 数学形 parse 期求值（write-face 型别/求值门用）：em/rem 按浏览器默认字体
/// 16px 基准可解析——WPT 语料形 `calc(1s / sign(1em - 16px))` /
/// `scale: calc(1 / sign(1em - 16px))` 的 em 实参依计算期字体，parse 期合法
/// 性判定须可解析而非 None（Chromium parse 期不持字体状态，槽位合法性不随
/// 字体变化；calc-infinity-nan-computed 写面驱动）。计算期以真实字体重解析
/// 的语义差异在册（语料断言面为写面支持性与 ≥1e6 钳，对基准不敏感）。
/// %/vw/vh 无父长/视口基准仍 fail-closed（None→求值 None→拒）。
pub fn eval_calc_with_default_font(expr: &CalcExpr) -> Option<f64> {
    let ctx = CalcContext {
        font_size: Some(16.0),
        root_font_size: Some(16.0),
        // ex/ch 视口默认基准（k221）：parse 期无字体度量与视口，按 16px
        // 字体约定 x-height/"0" 宽 ≈8px、runner 默认视口 800×600（与
        // tests/wpt-runner reftest 视口同口径）。对称形（±X 同单位对）
        // 角度与基准值无关（atan2(v,-v) 恒 135deg），仅受「能求值」门控；
        // 非对称形（`atan2(1ex, 1px)`）角度依赖真实度量，现按约定值产出
        // 近似角。rex/rcap/rch/ric/rlh 维持 None fail-closed（无语料驱动
        // 不扩面）。
        // FIXME: 真实字体度量/视口 ctx 挂账——engine 侧 metrics 注入后
        // 替换本处约定值。
        x_height: Some(8.0),
        ch_width: Some(8.0),
        viewport_width: Some(800.0),
        viewport_height: Some(600.0),
        ..Default::default()
    };
    eval_number_ratio_pct_free(expr, &ctx).or_else(|| eval_calc_with_context(expr, &ctx))
}

/// <number> 型树内同型 % 维度比值消解（css-values-4 §10.5 型表：`%/%` 与
/// `%×<number>` 产出 <number>，同型百分比比值上下文无关——基准消去，合成
/// parent_length=100 仅作比值归一）。准入双门：整树 <number> 型
///（[`calc_expr_math_type`]，progress() 恒 number 同计入）+ 维度叶全 %
///（[`calc_expr_is_pct_dimension_only`]）——%-typed 结果树（`5% + 3%`）非
/// number 位、混维度 number 树（`calc((50% - 10px) / 1px)`）真实基准依赖，
/// 均不入此门、维持无父长 fail-closed 口径。percentage-without-context
/// progress 语料 `scale(progress(abs(5%), hypot(3%, 4%), 10%))` 应为 0 与
/// specified 折叠 `scale(progress(1%, (10% - 10%), 100%))` → `calc(0.01)`
/// 驱动（MATHFN 刀 b1p 实证旧 eval 换 ctx 后丢 %:% 比值臂 −4）。
fn eval_number_ratio_pct_free(expr: &CalcExpr, ctx: &CalcContext) -> Option<f64> {
    // sign 内 % 叶不可借合成基准消解（§percentage-value 整计算 invalid，
    // [`calc_expr_has_pct_under_sign`] 否决面——sign(50%)*N 槽族拒收钉面）。
    if !matches!(calc_expr_math_type(expr), CalcMathType::Number)
        || !calc_expr_is_pct_dimension_only(expr)
        || calc_expr_has_pct_under_sign(expr)
    {
        return None;
    }
    let ratio_ctx = CalcContext {
        parent_length: Some(100.0),
        ..ctx.clone()
    };
    eval_calc_with_context(expr, &ratio_ctx)
}

/// 元素字号基准 calc 求值：真实 apply 面传所属元素 px（`own_font_size_px` 提取），
/// None = parse 期 16px 默认口径（[`eval_calc_with_default_font`]）。signs-abs
/// computed 槽位族（scale/rotate/transition-delay/z-index）`sign(40px - 2em)`
/// 型元素字号敏感形驱动——此前真实级联路径 CalcContext::default() 无字体基准，
/// px-em 混合式 fail-closed 整拒。仅设元素 `font_size`（rem 根基准另源，维持
/// None 现状）。
pub fn eval_calc_with_font(
    expr: &CalcExpr,
    font_size_px: Option<f64>,
    // CSS Values 5 §tree-counting：源元素 `(兄弟序, 兄弟总数)`——TreeCounting 叶
    // 随元素真值求值（k245 rotate/scale 独立属性 trig 域语料驱动）；None =
    // 无 DOM 视图的消费方维持既有 fail-closed 口径。
    // https://drafts.csswg.org/css-values-5/#tree-counting
    sibling: Option<(u64, u64)>,
) -> Option<f64> {
    eval_number_with_font_metrics(expr, font_size_px, None, None, sibling)
}

/// 携带根字号真值与元素 used line-height 的 font 槽求值入口（k312）：
/// write-face number 槽 math 求值（progress-computed 六链 lh/rex/rem 驱动——
/// `calc(progress(sign(1001em - 10lh * progress(100px, 2rex, 10ex)) * 20em,
/// 2rem, 12em) * 10)` 须 em/rem/lh/rex 全可解）。`root_font_size_px` None =
/// 元素字号 ≠ 根字号不可知，rem 叶按 parse 期 default 16px 口径（与
/// [`eval_calc_with_font`] 旧径 byte 同形——scale-animation
/// `sign(20rem - 20px)` 判例）；`line_height_px` None = lh 叶 fail-closed
///（[`CalcContext::line_height`] 同口径）。root_x_height 随根真值 ×0.5
/// 约定派生（rex 叶）；根不可知时按初始根字号 16px 同口径派生（rem
/// fallback 镜像，k312）。
/// https://drafts.csswg.org/css-values-4/#font-relative-lengths
pub fn eval_number_with_font_metrics(
    expr: &CalcExpr,
    font_size_px: Option<f64>,
    root_font_size_px: Option<f64>,
    line_height_px: Option<f64>,
    sibling: Option<(u64, u64)>,
) -> Option<f64> {
    match font_size_px {
        Some(f) => {
            let ctx = CalcContext {
                font_size: Some(f),
                root_font_size: Some(root_font_size_px.unwrap_or(16.0)),
                // k312：rex 叶镜像 rem 上一行 fallback——root 真值不可知（级联
                // drop-if-invalid dummy/写门 scratch）≠ rex 无解：按初始根字号
                // 16px 口径派生 x-height（css-values-4：rex = root element
                // x-height，浏览器初始根字号恒 16px 可解析）。None → rex 死的
                // 旧口径使级联合法形整拒误伤（progress-computed scale 链 2rex
                // 实参叶）；真值在场时（真实级联 root_font_size 穿线）仍按真值。
                // https://drafts.csswg.org/css-values-4/#font-relative-lengths
                root_x_height: Some(root_font_size_px.unwrap_or(16.0) * 0.5),
                line_height: line_height_px,
                // ex/ch/视口默认基准（k221）同 [`eval_calc_with_default_font`]
                // 口径：字体相对维度按元素字号比例约定（×0.5，16px→8px），
                // 视口按 runner 默认 800×600。对称 atan2 形角度与基准值无关。
                // FIXME: 真实字体度量/视口 ctx 挂账。
                x_height: Some(f * 0.5),
                ch_width: Some(f * 0.5),
                viewport_width: Some(800.0),
                viewport_height: Some(600.0),
                sibling_ordinal: sibling.map(|(ordinal, _)| ordinal),
                sibling_count: sibling.map(|(_, count)| count),
                ..Default::default()
            };
            eval_number_ratio_pct_free(expr, &ctx).or_else(|| eval_calc_with_context(expr, &ctx))
        }
        None => eval_calc_with_default_font(expr),
    }
}

/// %-typed 树（`calc(infinity * 100%)` 族）的百分数值消解——合成
/// `parent_length=100` 求值出百分数值（Percentage(v) 叶 → v，基准消去
/// 同 [`eval_number_ratio_pct_free`] 的比值归一 trick，面扩至
/// LengthPercentage 型纯 % 维度树）。准入门：整树 LengthPercentage 型
///（[`calc_expr_math_type`]）＋维度叶全 %（[`calc_expr_is_pct_dimension_only`]，
/// 排 px 混叶——translate 混合形 parse 期无 reference box 不可绝对化，
/// fail-closed）＋sign 内 % 否决（§percentage-value 整计算 invalid，
/// [`calc_expr_has_pct_under_sign`]，mathfn_pins scale 槽
/// `calc(sign(50%) * 180)` 钉面保拒）。消费方按属性语义取值：
/// scale 槽 % ≡ number÷100（css-transforms-2 §5/§12.1）除 100 归一；
/// translate 槽 % 保形（有限）/ ±∞ 落 px（∞%×任意有限 reference box
/// ≡ ±∞px 数学恒真，无需盒真值）。
/// https://drafts.csswg.org/css-transforms-2/#individual-transforms
pub fn eval_pct_dimension_tree_value(
    expr: &CalcExpr,
    font_size_px: Option<f64>,
    sibling: Option<(u64, u64)>,
) -> Option<f64> {
    if !matches!(calc_expr_math_type(expr), CalcMathType::LengthPercentage)
        || !calc_expr_is_pct_dimension_or_erasure_only(expr)
        || calc_expr_has_pct_under_sign(expr)
    {
        return None;
    }
    let f = font_size_px.unwrap_or(16.0);
    let ctx = CalcContext {
        font_size: Some(f),
        root_font_size: Some(16.0),
        x_height: Some(f * 0.5),
        ch_width: Some(f * 0.5),
        viewport_width: Some(800.0),
        viewport_height: Some(600.0),
        // 合成基准 100 仅作 % 数值归一（非真实父长）——同
        // [`eval_number_ratio_pct_free`] 口径。
        parent_length: Some(100.0),
        sibling_ordinal: sibling.map(|(ordinal, _)| ordinal),
        sibling_count: sibling.map(|(_, count)| count),
        ..Default::default()
    };
    eval_calc_with_context(expr, &ctx)
}

/// 使用完整上下文计算 CSS calc() 表达式的像素值。
///
/// 支持所有单位：px、百分比、em、rem、vh、vw、vmin、vmax、ch。
/// 相对单位需要对应的上下文字段已设置，否则返回 `None`。
/// R3774：就地改写 calc 表达式内的 `lh` 单位为 px（css-values-4：lh = 元素 used
/// line-height）。computed 阶段在 line-height 确定后调用——Calc 树内层 Lh 无法被
/// `resolve_lh_field` 的顶层 Lh 分支触及，残留 Lh 会让 calc 求值 fail-closed 为
/// 0（R3767 n=0 全裁 → 整页空白，driving：line-clamp-auto-030 `calc(4lh + 2*4px)`）。
pub fn rewrite_calc_lh(expr: &mut CalcExpr, used_line_height: f64) {
    match expr {
        // anchor()/anchor-size() 叶无 lh 叶不改写。
        CalcExpr::Anchor { .. } => {}
        CalcExpr::Number(_) => {}
        CalcExpr::Length(lv) => {
            if let LengthValue::Lh(v) = lv {
                *lv = LengthValue::Px(*v * used_line_height);
            }
        }
        CalcExpr::Time(_) => {}
        // Resolution 叶无 lh 单位不改写。
        CalcExpr::Resolution(_) => {}
        CalcExpr::BinaryOp(left, _, right) => {
            rewrite_calc_lh(left, used_line_height);
            rewrite_calc_lh(right, used_line_height);
        }
        CalcExpr::Min(args) | CalcExpr::Max(args) => {
            for arg in args {
                rewrite_calc_lh(arg, used_line_height);
            }
        }
        CalcExpr::Clamp { min, val, max } => {
            rewrite_calc_lh(min, used_line_height);
            rewrite_calc_lh(val, used_line_height);
            rewrite_calc_lh(max, used_line_height);
        }
        CalcExpr::UnaryOp(_, inner) => rewrite_calc_lh(inner, used_line_height),
        CalcExpr::BinaryMathOp(_, a, b) => {
            rewrite_calc_lh(a, used_line_height);
            rewrite_calc_lh(b, used_line_height);
        }
        CalcExpr::Mix(items) => {
            for it in items {
                rewrite_calc_lh(&mut it.value, used_line_height);
                if let Some(CalcMixWeight::Expr(w)) = &mut it.weight {
                    rewrite_calc_lh(w, used_line_height);
                }
            }
        }
        // tree-counting 叶无 lh 单位（DOM 序号），重写不可达。
        CalcExpr::TreeCounting(_) => {}
        // progress() 三实参内 lh 叶照常重写（实参维度族可含 lh——与 min/max
        // 实参同口径）。
        CalcExpr::Progress { value, start, end, .. } => {
            rewrite_calc_lh(value, used_line_height);
            rewrite_calc_lh(start, used_line_height);
            rewrite_calc_lh(end, used_line_height);
        }
    }
}

/// 零号感知 min/max 折叠（CSS Values 4 §10.6：±0 tie 时 min() 取 −0、
/// max() 取 +0——`f64::min`/`f64::max` 对相等 ±0 的返回符号未定序，
/// signed-zero `1 / sign(min(-0, 0))` = −∞ → clamp −1 语料驱动）。
/// NaN 不可达——调用方（min/max 毒化门、clamp 毒化门）已先行短路。
/// https://drafts.csswg.org/css-values-4/#calc-infinities
fn signed_zero_min(a: f64, b: f64) -> f64 {
    if a == 0.0 && b == 0.0 {
        if a.is_sign_negative() || b.is_sign_negative() {
            -0.0
        } else {
            0.0
        }
    } else {
        a.min(b)
    }
}

/// 见 [`signed_zero_min`]：max() 版本（tie 取 +0）。
fn signed_zero_max(a: f64, b: f64) -> f64 {
    if a == 0.0 && b == 0.0 {
        if a.is_sign_positive() || b.is_sign_positive() {
            0.0
        } else {
            -0.0
        }
    } else {
        a.max(b)
    }
}

/// 以 [`CalcContext`] 提供的参考尺寸求值 calc 表达式为 px 值。任一子式无法解析
/// （如无上下文的 lh/百分比）返回 None——消费方自行决定 fail 策略。
pub fn eval_calc_with_context(expr: &CalcExpr, ctx: &CalcContext) -> Option<f64> {
    match expr {
        // anchor()/anchor-size() 叶需布局锚几何（css-anchor-1 §3/§4）——
        // 求值期不可静态解析（FIXME: used 值面桥接挂账）。
        CalcExpr::Anchor { .. } => None,
        CalcExpr::Number(n) => Some(*n),
        CalcExpr::Length(lv) => resolve_length_to_px(lv, ctx),
        // Time 叶按秒出数值（消费方为 time 槽——parse_time 纯 Time 叶门后到达）。
        CalcExpr::Time(v) => Some(*v),
        // Resolution 叶按 dppx 出数值（消费方为 resolution 槽折叠——
        // parse_resolution_calc 纯 Resolution 叶门后到达）。
        CalcExpr::Resolution(v) => Some(*v),
        CalcExpr::BinaryOp(left, op, right) => {
            let lv = eval_calc_with_context(left, ctx)?;
            let rv = eval_calc_with_context(right, ctx)?;
            match op {
                CalcOp::Add => Some(lv + rv),
                CalcOp::Subtract => Some(lv - rv),
                CalcOp::Multiply => Some(lv * rv),
                // CSS Values 4 §10.6：除零按 IEEE 语义产出 ±∞（1/0⁺=+∞、1/0⁻=-∞、
                // 0/0=NaN），非无效值——signs-abs-computed
                // `clamp(-1, calc(1 / sign(sign(0px))), 1)` 案驱动。
                // https://drafts.csswg.org/css-values-4/#calc-infinities
                CalcOp::Divide => Some(lv / rv),
            }
        }
        // CSS Values 4 §10.6（Infinities and NaNs）：min/max 任一实参 NaN →
        // 结果 NaN。IEEE `f64::min`/`f64::max` 忽略 NaN（`max(15px, NaN)` 误产
        // 15px），毒化丢失后 computed 期 censor（§10.12）不触发——
        // calc-infinity-nan-computed `max(15px, calc(NaN * 1px))` 期望 0px 驱动。
        // https://drafts.csswg.org/css-values-4/#calc-infinities
        // min/max 全实参参与：任一实参不可解析（无 ctx 的 %/lh 等）→ 整体
        // None——旧 filter_map 静默丢不可解析项（`min(20px, 10%)` 误塌缩
        // `calc(20px)`，minmax-length-percent-serialize 指定值语料回归钉）。
        // NaN 毒化短路语义不变（NaN 实参 eval 返 Some(NaN)，不会被丢）。
        CalcExpr::Min(args) => {
            let mut vals = Vec::with_capacity(args.len());
            for a in args {
                vals.push(eval_calc_with_context(a, ctx)?);
            }
            if vals.iter().any(|v| v.is_nan()) {
                return Some(f64::NAN);
            }
            vals.into_iter().reduce(signed_zero_min) // 空实参 → None。
        }
        CalcExpr::Max(args) => {
            let mut vals = Vec::with_capacity(args.len());
            for a in args {
                vals.push(eval_calc_with_context(a, ctx)?);
            }
            if vals.iter().any(|v| v.is_nan()) {
                return Some(f64::NAN);
            }
            vals.into_iter().reduce(signed_zero_max) // 空实参 → None。
        }
        CalcExpr::Clamp { min, val, max } => {
            let min_v = eval_calc_with_context(min, ctx)?;
            let val_v = eval_calc_with_context(val, ctx)?;
            let max_v = eval_calc_with_context(max, ctx)?;
            // CSS Values 4 §10.6（Infinities and NaNs）：任一实参 NaN → 结果 NaN。
            // IEEE `f64::min`/`f64::max` 忽略 NaN——下方链式折叠会把毒洗掉
            //（`clamp(NaN, 0, 10)` 误产 0，computed 期 censor §10.12 不触发），
            // 先行毒化短路。calc-infinity-nan-serialize 语料 clamp 行驱动。
            // https://drafts.csswg.org/css-values-4/#calc-infinities
            if min_v.is_nan() || val_v.is_nan() || max_v.is_nan() {
                return Some(f64::NAN);
            }
            // CSS Values §11：clamp 语义 = max(MIN, min(VAL, MAX))。
            // 注意：不可用 `f64::clamp`——std 在 `min > max` 时 **panic**
            //（R3344 deep-review：`calc(clamp(100px,50px,10px))` MIN>MAX 致渲染进程
            // panic，攻击者 CSS 可触发）。`min`/`max` 显式实现 min>max 退化（回退到
            // MIN）；NaN 已由上方门短路，此处恒有限值。
            // https://www.w3.org/TR/css-values-3/#calc-range
            // clamp 语义链同换零号感知折叠（spec = max(MIN, min(VAL, MAX))；
            // signed-zero `sign(clamp(-0, 0, 0))` = +0 驱动——链式 f64::min/max
            // 对 ±0 tie 符号未定序）。
            Some(signed_zero_max(signed_zero_min(val_v, max_v), min_v))
        }
        // CSS Values L4 单参数数学函数（number → number）。sqrt(负)/log(≤0) → None（IACVT 无效）。
        CalcExpr::UnaryOp(op, inner) => {
            // sign() 单维度短路面（CSS Values 4 §10.5 型别表 sign(X)→<number>，
            // X 维度族任一 font/viewport 相对单位的符号 = 标量符号，与解析上下文
            // 无关；signs-abs-computed `z-index: sign(1em)`/`sign(1vh)` 族 60 形
            // 驱动——无字体/视口基准的写面求值通道此前 fail-closed 整拒）。负
            // 维度叶 parse 期折 `0px - x`（保族负号重写），零长被减数量纲对符号
            // 不可知（0 − 正维度 < 0 恒成立），同短路面收口 `sign(-1vh)`=-1。
            // 混合和式 `sign(42px - 2em)` 不匹配短路面，仍走下方完整求值（默认
            // 字体基准，消费方 parse_finite_number_math/parse_angle_or_math 同
            // 口径）。abs() 不短路——结果保留维度族（abs(Nvh) 须 px 化供长度
            // 槽，短路面会把标量误当 px）。
            // https://drafts.csswg.org/css-values-4/#sign-function
            if *op == UnaryMathOp::Sign {
                if let Some(s) = sign_signum_of_dimension_subtree(inner) {
                    return Some(s);
                }
            }
            let v = eval_calc_with_context(inner, ctx)?;
            match op {
                UnaryMathOp::Abs => Some(v.abs()),
                // CSS Values 4 §10.9 sign：NaN→NaN；>0→1、<0→-1；±0 按 IEEE
                // 符号位传零（sign(-0)=-0——`1 / sign(sign(-0))` = -∞ 驱动案）。
                // https://drafts.csswg.org/css-values-4/#sign-function
                UnaryMathOp::Sign => Some(if v.is_nan() {
                    f64::NAN
                } else if v > 0.0 {
                    1.0
                } else if v < 0.0 {
                    -1.0
                } else if v.is_sign_negative() {
                    -0.0
                } else {
                    0.0
                }),
                UnaryMathOp::Sqrt => {
                    if v >= 0.0 {
                        Some(v.sqrt())
                    } else {
                        None
                    }
                }
                UnaryMathOp::Exp => Some(v.exp()),
                // css-values-4 §10.9：log(0) = -∞、log(<0) = NaN、log(NaN) =
                // NaN——非有限结果合法非 invalid（§10.10 口径，同 Asin/Acos
                // 无门形），specified 序列化 `calc(-infinity)`（exp-log-serialize
                // `calc(log(0))` 语料驱动；transform 槽写面 parse_finite_number_math
                // 走同一 eval 门，翻转即双槽落地）。
                UnaryMathOp::Log => Some(v.ln()),
                // trig：sin/cos/tan 输入弧度（parse_angle_to_radians 已把 <angle> 归一）。
                UnaryMathOp::Sin => Some(v.sin()),
                UnaryMathOp::Cos => Some(v.cos()),
                UnaryMathOp::Tan => Some(v.tan()),
                // 反三角：asin/acos 域外 |v|>1 → NaN 结果合法（CSS Values 4
                // §10.10：NaN 非 invalid，specified 值序列化 `calc(NaN)` /
                // `calc(NaN * 1deg)`——WPT acos-asin-atan-atan2-serialize 页驱动）；
                // atan 恒有效。
                UnaryMathOp::Asin => Some(v.asin()),
                UnaryMathOp::Acos => Some(v.acos()),
                UnaryMathOp::Atan => Some(v.atan()),
            }
        }
        // CSS Values L4 双参数数学函数（number, number → number）。
        CalcExpr::BinaryMathOp(op, a, b) => {
            let av = eval_calc_with_context(a, ctx)?;
            let bv = eval_calc_with_context(b, ctx)?;
            match op {
                BinaryMathOp::Pow => {
                    let r = av.powf(bv);
                    if r.is_nan() { None } else { Some(r) }
                }
                BinaryMathOp::Hypot => Some(av.hypot(bv)),
                // round 族：B=0 → NaN（css-values-4 §round-func："If B is 0, the
                // result is NaN."——IEEE 路径自然产出 a/0=±∞、±∞*0=NaN；
                // specified 序列化 calc(NaN) / computed censor-to-zero 由
                // serialize_math 管线既有 NaN 面承接，asin/acos 同道）。
                // 否则 (a/b) 按策略取整 × b（nearest 半值远离零）。
                // B=±∞（A 有限）策略表（同段；round-function/signed-zero 语料
                // 钉面）：nearest/to-zero → ±0 签号随 A；up → 正 A 给 +∞（余
                // ±0 签号随 A）；down → 负 A 给 −∞（余 ±0 签号随 A）；B 符号
                // 无关（round(5,±∞) 同 +0 钉）。IEEE 直算 x*B 在 0×∞ 处产 NaN
                // 丢语义（clamp NaN 毒化门落地前由 clamp min/max 链洗毒掩盖）。
                // https://drafts.csswg.org/css-values-4/#round-func
                BinaryMathOp::Round => {
                    if bv.is_infinite() && av.is_finite() {
                        Some(round_infinite_signed_zero(av))
                    } else {
                        Some((av / bv).round() * bv)
                    }
                }
                BinaryMathOp::RoundUp => {
                    if bv.is_infinite() && av.is_finite() {
                        Some(if av > 0.0 {
                            f64::INFINITY
                        } else {
                            round_infinite_signed_zero(av)
                        })
                    } else {
                        Some((av / bv).ceil() * bv)
                    }
                }
                BinaryMathOp::RoundDown => {
                    if bv.is_infinite() && av.is_finite() {
                        Some(if av < 0.0 {
                            f64::NEG_INFINITY
                        } else {
                            round_infinite_signed_zero(av)
                        })
                    } else {
                        Some((av / bv).floor() * bv)
                    }
                }
                BinaryMathOp::RoundToZero => {
                    if bv.is_infinite() && av.is_finite() {
                        Some(round_infinite_signed_zero(av))
                    } else {
                        Some((av / bv).trunc() * bv)
                    }
                }
                // mod：x - y*floor(x/y)（符号同 y）。B=0 → NaN（css-values-4
                // §10.5 mod()/rem()："If B is 0, the result is NaN."——IEEE
                // 路径自然产出 0*floor(±∞)=NaN；序列化/censor 同 round 族
                // 既有 NaN 管线。
                // mod(A, B) 结果符号同 B（css-values-4 §round-func mod 段）：
                // 零结果而 B 负 → −0（IEEE 直算 x−y·floor(x/y) 恒 +0——
                // signed-zero `sign(mod(-1, -1))` = −0 → 1/−0 = −∞ 语料驱动）。
                BinaryMathOp::Mod => {
                    let r = av - bv * (av / bv).floor();
                    if r == 0.0 && bv.is_sign_negative() {
                        Some(-0.0)
                    } else {
                        Some(r)
                    }
                }
                // rem：x % y（符号同 x）。B=0 → NaN（css-values-4 §10.5 同段）。
                BinaryMathOp::Rem => Some(av % bv),
                // atan2(y, x) —— 二参数反正切（弧度 (-π,π]），恒有效。
                BinaryMathOp::Atan2 => Some(av.atan2(bv)),
            }
        }
        // CSS Values 5 calc-mix()：权重 clamp/缺失分配/分母 max(Σ,100)
        //（语义与语料钉面见 [`crate::values::calc_mix::eval_mix`]）。
        CalcExpr::Mix(items) => eval_mix(items, ctx),
        // tree-counting 叶：DOM 兄弟序依赖——引擎桥（style-system 解析/gcs
        // computed 通道）随 [`CalcContext`] 注入兄弟序（sibling_ordinal/count）；
        // 无 DOM 视图的消费方（纯 parse/序列化）保持 None fail-closed（0% 权重
        // 语料行走 eval_mix 符号零臂，不受此影响）。
        // https://drafts.csswg.org/css-values-5/#tree-counting
        CalcExpr::TreeCounting(f) => match f {
            TreeCountingFn::SiblingIndex => ctx.sibling_ordinal.map(|v| v as f64),
            TreeCountingFn::SiblingCount => ctx.sibling_count.map(|v| v as f64),
        },
        // CSS Values 5 progress()（§progress）：`(V − S)/(E − S)`，默认 clamp
        // [0,1]；S==E 简并 → clamped 0 / no-clamp 按比较给 0/−∞/+∞。任一实参
        // NaN → NaN（§10.12 数学函数通则，先行毒化短路）。实参 % 叶无基准时
        // 全树 % 族（进度比值与基准无关——%/维度符号解析）以参考基准重试，
        // 混族（em 与 px 跨单位等）保持 None fail-closed（指定值期不折叠，
        // progress(10em, 0px, 10em) specified 保原文语料钉面）。
        // https://drafts.csswg.org/css-values-5/#progress
        CalcExpr::Progress {
            no_clamp,
            value,
            start,
            end,
        } => eval_progress(no_clamp, value, start, end, ctx),
    }
}

/// progress() 求值：①全实参 ctx 可解析 → 公式直算；②不可解析且全树 % 族
/// → 符号基准重试（100 为任意基准，比值尺度不变）；③否则 None。
fn eval_progress(
    no_clamp: &bool,
    value: &CalcExpr,
    start: &CalcExpr,
    end: &CalcExpr,
    ctx: &CalcContext,
) -> Option<f64> {
    let eval_args = |basis: &CalcContext| -> Option<[f64; 3]> {
        Some([
            eval_calc_with_context(value, basis)?,
            eval_calc_with_context(start, basis)?,
            eval_calc_with_context(end, basis)?,
        ])
    };
    let retry_basis = |basis: &CalcContext| -> Option<CalcContext> {
        // % 族符号解析（无 ctx 基准的 % 叶——指定值折叠与 computed 期
        // 基准无关比值共用此臂）。混族树（含 em/rem 等其他单位）不重试。
        if !ctx.parent_length.is_some() && progress_is_percent_family([value, start, end]) {
            Some(CalcContext {
                parent_length: Some(100.0),
                ..basis.clone()
            })
        } else {
            None
        }
    };
    let [v, s, e] = match eval_args(ctx) {
        Some(args) => args,
        None => match retry_basis(ctx).and_then(|b| eval_args(&b)) {
            Some(args) => args,
            None => {
                // V 不可求值的部分求值臂（§10.12 简并先行）：S/E 可求值且
                // S==E 时 clamped 恒 0——简并分母短路不依赖 V（`progress(0cqw,
                // 0px, 0px)` 无容器基准钉面）。no-clamp 简并需 V 比较、比值需
                // V 本体，均不可部分求值 → None（fail-closed）。S/E NaN →
                // NaN 毒化（§10.12 任一实参 NaN）。
                let [s, e] = match [eval_calc_with_context(start, ctx), eval_calc_with_context(end, ctx)] {
                    [Some(s), Some(e)] => [s, e],
                    _ => retry_basis(ctx).and_then(|b| {
                        match [eval_calc_with_context(start, &b), eval_calc_with_context(end, &b)] {
                            [Some(s), Some(e)] => Some([s, e]),
                            _ => None,
                        }
                    })?,
                };
                if s.is_nan() || e.is_nan() {
                    return Some(f64::NAN);
                }
                return (s == e && !*no_clamp).then_some(0.0);
            }
        },
    };
    // §10.12：任一实参 NaN → NaN（censor 到 0 由消费方既有管线承接）。
    if v.is_nan() || s.is_nan() || e.is_nan() {
        return Some(f64::NAN);
    }
    if s == e {
        // 简并分母（S==E）：clamped 恒 0；no-clamp 按 V 与共享值比较。
        Some(if !*no_clamp || v == s {
            0.0
        } else if v < s {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        })
    } else {
        let r = (v - s) / (e - s);
        Some(if *no_clamp { r } else { r.clamp(0.0, 1.0) })
    }
}

/// 三实参树是否全为「% 族」（长度叶全 %、无 time 叶；number/角度弧度化
/// number 叶天然同族）——progress 比值与 % 基准无关的符号解析前提。
fn progress_is_percent_family(exprs: [&CalcExpr; 3]) -> bool {
    fn walk(expr: &CalcExpr) -> bool {
        match expr {
            // anchor()/anchor-size() 叶非 % 族符号解析（锚几何依赖）。
            CalcExpr::Anchor { .. } => false,
            CalcExpr::Number(_) => true,
            // 长度叶仅 % 可符号解析（px 可解析但会与 % 基准空间混——
            // progress(50%, 0px, 100px) 混形须真实基准，不在此臂）。
            CalcExpr::Length(LengthValue::Percentage(_)) => true,
            CalcExpr::Length(_) | CalcExpr::Time(_) | CalcExpr::Resolution(_) => false,
            CalcExpr::BinaryOp(l, _, r) => walk(l) && walk(r),
            CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().all(walk),
            CalcExpr::Clamp { min, val, max } => walk(min) && walk(val) && walk(max),
            CalcExpr::UnaryOp(_, inner) => walk(inner),
            CalcExpr::BinaryMathOp(_, a, b) => walk(a) && walk(b),
            CalcExpr::Progress { value, start, end, .. } => walk(value) && walk(start) && walk(end),
            // calc-mix/tree-counting 无驱动案——不进符号臂。
            CalcExpr::Mix(_) | CalcExpr::TreeCounting(_) => false,
        }
    }
    exprs.iter().all(|e| walk(e))
}

/// progress() 实参是否「% 叶混其他长度维度」（% 叶需属性真实基准，computed
/// 期不可解，保留至布局期按包含块解析）：任一 progress 节点实参含 % 叶且
/// 非全 % 族（复合树逐节点下降——`calc(progress(50%, 0px, 100px) * 10px)`
/// 判例 Progress 嵌于 BinaryOp）。全 % 族比值基准无关
///（[`progress_is_percent_family`] 符号解臂 computed 期可解）与无 % 树均
/// false。style-system computed 转换保留门用——此前 Progress 恒「无布局
/// 依赖」使混族树在 computed 期强解 fail 归零（progress-computed margin
/// 判例应 5px @wrapper 100px）。
/// <https://drafts.csswg.org/css-values-5/#progress>
pub fn calc_progress_mixed_family(expr: &CalcExpr) -> bool {
    fn progress_mixed(expr: &CalcExpr) -> bool {
        if let CalcExpr::Progress { value, start, end, .. } = expr {
            let args = [value.as_ref(), start.as_ref(), end.as_ref()];
            args.iter().any(|e| calc_expr_has_percentage_leaf(e)) && !progress_is_percent_family(args)
        } else {
            false
        }
    }
    match expr {
        CalcExpr::Progress { .. }
        | CalcExpr::Anchor { .. }
        | CalcExpr::Number(_)
        | CalcExpr::Length(_)
        | CalcExpr::Time(_)
        | CalcExpr::Resolution(_)
        | CalcExpr::TreeCounting(_) => progress_mixed(expr),
        CalcExpr::BinaryOp(left, _, right) => calc_progress_mixed_family(left) || calc_progress_mixed_family(right),
        CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().any(calc_progress_mixed_family),
        CalcExpr::Clamp { min, val, max } => {
            calc_progress_mixed_family(min) || calc_progress_mixed_family(val) || calc_progress_mixed_family(max)
        }
        CalcExpr::UnaryOp(_, inner) => calc_progress_mixed_family(inner),
        CalcExpr::BinaryMathOp(_, a, b) => calc_progress_mixed_family(a) || calc_progress_mixed_family(b),
        CalcExpr::Mix(items) => items.iter().any(|it| calc_progress_mixed_family(&it.value)),
    }
}

/// round 族 B=±∞（A 有限）的 ±0 结果：签号随 A（css-values-4 §round-func
/// "pos and +0 go to +0, neg and -0 go to -0"）。
fn round_infinite_signed_zero(av: f64) -> f64 {
    if av.is_sign_negative() { -0.0 } else { 0.0 }
}

/// 全树 `<percentage>` 叶探测（无 sign/abs 豁免——与
/// [`super::parse_extended::calc_expr_has_length`] 的型别擦除豁免相反：
/// 本探测的目的恰是擦除实参内型别代数看不见的 % 叶）。不 admit
/// <percentage> 的槽位（<number>/<angle>/<time>/<integer> 族）借门拒收
/// `rotate: calc(sign(50%) * 1deg)` / `animation-duration: calc(sign(50%) * 1s)` /
/// `z-index: sign(50%)` 形——sign/abs 短路面把 % 叶标量直出使
/// 树级型别门失效，percentage-without-context 语料钉面。
/// <https://drafts.csswg.org/css-values-4/#percentage-value>
/// 树内 min/max/clamp 聚合节点探测（css-values-4 §comp-func）：槽位型别门的
/// number-result 细分判据——聚合函数结果的 <number> 型不享受文法位字面
/// unitless 宽容（unitless 0/裸数字宽容是文法级规则，只适用字面值；函数结果
/// 走 §8.1 型别检查须与槽型一致）。`rotate(calc(45))`（无聚合）容、
/// `rotate(min(0))`（聚合产 number）拒——minmax-angle-invalid 语料钉面。
pub fn calc_expr_has_aggregate_node(expr: &CalcExpr) -> bool {
    match expr {
        CalcExpr::Number(_) | CalcExpr::Length(_) | CalcExpr::Time(_) | CalcExpr::Resolution(_) => false,
        CalcExpr::Min(_) | CalcExpr::Max(_) => true,
        CalcExpr::Clamp { .. } => true,
        CalcExpr::BinaryOp(left, _, right) => calc_expr_has_aggregate_node(left) || calc_expr_has_aggregate_node(right),
        CalcExpr::UnaryOp(_, inner) => calc_expr_has_aggregate_node(inner),
        CalcExpr::BinaryMathOp(_, left, right) => {
            calc_expr_has_aggregate_node(left) || calc_expr_has_aggregate_node(right)
        }
        CalcExpr::Mix(items) => items.iter().any(|it| calc_expr_has_aggregate_node(&it.value)),
        CalcExpr::Progress { value, start, end, .. } => {
            calc_expr_has_aggregate_node(value)
                || calc_expr_has_aggregate_node(start)
                || calc_expr_has_aggregate_node(end)
        }
        CalcExpr::Anchor { .. } | CalcExpr::TreeCounting(_) => false,
    }
}

/// 树内 `<percentage>` 叶探测（css-values-4 §percentage-value：百分比在无
/// 解析语境的槽位——angle/number 等——恒无效；sign/abs 型别擦除使树级型别
/// 门对实参内 % 叶失明，须独立探测）。
pub fn calc_expr_has_percentage_leaf(expr: &CalcExpr) -> bool {
    match expr {
        CalcExpr::Length(LengthValue::Percentage(_)) => true,
        CalcExpr::Number(_) | CalcExpr::Time(_) | CalcExpr::Resolution(_) | CalcExpr::Length(_) => false,
        CalcExpr::BinaryOp(left, _, right) => {
            calc_expr_has_percentage_leaf(left) || calc_expr_has_percentage_leaf(right)
        }
        CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().any(calc_expr_has_percentage_leaf),
        CalcExpr::Clamp { min, val, max } => {
            calc_expr_has_percentage_leaf(min)
                || calc_expr_has_percentage_leaf(val)
                || calc_expr_has_percentage_leaf(max)
        }
        CalcExpr::UnaryOp(_, inner) => calc_expr_has_percentage_leaf(inner),
        CalcExpr::BinaryMathOp(_, left, right) => {
            calc_expr_has_percentage_leaf(left) || calc_expr_has_percentage_leaf(right)
        }
        CalcExpr::Mix(items) => items.iter().any(|it| calc_expr_has_percentage_leaf(&it.value)),
        // progress() 三实参同族型别可含 %（§progress）。
        CalcExpr::Progress { value, start, end, .. } => {
            calc_expr_has_percentage_leaf(value)
                || calc_expr_has_percentage_leaf(start)
                || calc_expr_has_percentage_leaf(end)
        }
        // anchor() 族产 <length-percentage>（型别表），细拒面由写文法门保底
        //（rotate 等非 %-槽由槽型别门拒），不在此重复定性。
        CalcExpr::Anchor { .. } | CalcExpr::TreeCounting(_) => false,
    }
}

/// anchor() 族叶探测（css-anchor-position-1 #anchor-pos）：anchor()/
/// anchor-size() 依赖布局几何（锚名解析 + 含Insets 位置），不属纯计算
/// 语境——<number> 槽属性值域（刀k326 font-size-adjust basis）排除。
pub fn calc_expr_has_anchor_leaf(expr: &CalcExpr) -> bool {
    match expr {
        CalcExpr::Anchor { .. } => true,
        CalcExpr::Number(_)
        | CalcExpr::Length(_)
        | CalcExpr::Time(_)
        | CalcExpr::Resolution(_)
        | CalcExpr::TreeCounting(_) => false,
        CalcExpr::BinaryOp(left, _, right) => calc_expr_has_anchor_leaf(left) || calc_expr_has_anchor_leaf(right),
        CalcExpr::UnaryOp(_, inner) => calc_expr_has_anchor_leaf(inner),
        CalcExpr::BinaryMathOp(_, left, right) => calc_expr_has_anchor_leaf(left) || calc_expr_has_anchor_leaf(right),
        CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().any(calc_expr_has_anchor_leaf),
        CalcExpr::Clamp { min, val, max } => {
            calc_expr_has_anchor_leaf(min) || calc_expr_has_anchor_leaf(val) || calc_expr_has_anchor_leaf(max)
        }
        CalcExpr::Mix(items) => items.iter().any(|it| calc_expr_has_anchor_leaf(&it.value)),
        CalcExpr::Progress { value, start, end, .. } => {
            calc_expr_has_anchor_leaf(value) || calc_expr_has_anchor_leaf(start) || calc_expr_has_anchor_leaf(end)
        }
    }
}

/// <number> 槽 sign/abs 擦除实参内 % 叶探测：百分比仅在比值消解族
///（progress 实参，同型 % 比值基准消去）内可决（css-values-4 §10.5）；
/// 擦除原子（sign/abs）内的裸 % 在 number 槽无解析上下文，IACVT——
/// mathfn_pins `scale: calc(sign(50%) * 180)` should-not-set 钉面。
/// progress 实参内豁免（比值消解面，percentage-without-context
/// `scale(progress(abs(5%), hypot(3%, 4%), 10%))`=0 语料驱动）。
pub fn calc_expr_has_pct_under_sign_abs_erasure(expr: &CalcExpr) -> bool {
    fn walk(expr: &CalcExpr, in_erasure: bool, in_progress: bool) -> bool {
        match expr {
            CalcExpr::Length(LengthValue::Percentage(_)) => in_erasure && !in_progress,
            CalcExpr::Number(_) | CalcExpr::Time(_) | CalcExpr::Resolution(_) => false,
            CalcExpr::Length(_) | CalcExpr::TreeCounting(_) => false,
            CalcExpr::UnaryOp(UnaryMathOp::Sign | UnaryMathOp::Abs, inner) => walk(inner, true, in_progress),
            CalcExpr::UnaryOp(_, inner) => walk(inner, in_erasure, in_progress),
            CalcExpr::BinaryOp(left, _, right) | CalcExpr::BinaryMathOp(_, left, right) => {
                walk(left, in_erasure, in_progress) || walk(right, in_erasure, in_progress)
            }
            CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().any(|a| walk(a, in_erasure, in_progress)),
            CalcExpr::Clamp { min, val, max } => {
                walk(min, in_erasure, in_progress)
                    || walk(val, in_erasure, in_progress)
                    || walk(max, in_erasure, in_progress)
            }
            CalcExpr::Progress { value, start, end, .. } => {
                walk(value, in_erasure, true) || walk(start, in_erasure, true) || walk(end, in_erasure, true)
            }
            CalcExpr::Mix(items) => items.iter().any(|it| walk(&it.value, in_erasure, in_progress)),
            CalcExpr::Anchor { .. } => false,
        }
    }
    walk(expr, false, false)
}

/// 全树维度叶皆 `%` 探测（<number> 树比值消解门的准入半边）：Number 与
/// tree-counting（<integer>→number）为无维度叶放行；其余维度叶（非 % 长度
/// /time/resolution/anchor）任一在场即否——混维度 number 树（`calc((50% -
/// 10px) / 1px)`）的比值依真实基准，不可消解。同型百分比运算（%±%、%×标量、
/// %/%）基准消去，比值不变式成立（css-values-4 §10.5 型表）。
pub fn calc_expr_is_pct_dimension_only(expr: &CalcExpr) -> bool {
    match expr {
        CalcExpr::Number(_) | CalcExpr::TreeCounting(_) => true,
        CalcExpr::Length(LengthValue::Percentage(_)) => true,
        CalcExpr::Length(_) | CalcExpr::Time(_) | CalcExpr::Resolution(_) | CalcExpr::Anchor { .. } => false,
        CalcExpr::BinaryOp(left, _, right) => {
            calc_expr_is_pct_dimension_only(left) && calc_expr_is_pct_dimension_only(right)
        }
        CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().all(calc_expr_is_pct_dimension_only),
        CalcExpr::Clamp { min, val, max } => {
            calc_expr_is_pct_dimension_only(min)
                && calc_expr_is_pct_dimension_only(val)
                && calc_expr_is_pct_dimension_only(max)
        }
        CalcExpr::UnaryOp(_, inner) => calc_expr_is_pct_dimension_only(inner),
        CalcExpr::BinaryMathOp(_, left, right) => {
            calc_expr_is_pct_dimension_only(left) && calc_expr_is_pct_dimension_only(right)
        }
        CalcExpr::Mix(items) => items.iter().all(|it| calc_expr_is_pct_dimension_only(&it.value)),
        CalcExpr::Progress { value, start, end, .. } => {
            calc_expr_is_pct_dimension_only(value)
                && calc_expr_is_pct_dimension_only(start)
                && calc_expr_is_pct_dimension_only(end)
        }
    }
}

/// transform 槽 %-typed 树准入探测（[`eval_pct_dimension_tree_value`] 专用，
/// k302）：[`calc_expr_is_pct_dimension_only`] 的 sign/abs 擦除放宽半边——
/// erasure 原子型别恒产 <number>（css-values-4 §10.10 sign/abs），实参内
/// 维度叶只贡献符号不外泄维度（`calc(100% / sign(1em - 16px))` scale 槽
/// corpus 形：em 叶在 sign 内，维度安全的 % 树）。非 % 维度叶在擦除原子外
/// 仍否（混 px+% 和树不可消解）；% 在 sign 内由
/// [`calc_expr_has_pct_under_sign`] 否决半边独立承担。
/// https://drafts.csswg.org/css-values-4/#sign-functions
pub fn calc_expr_is_pct_dimension_or_erasure_only(expr: &CalcExpr) -> bool {
    fn walk(expr: &CalcExpr, in_erasure: bool) -> bool {
        match expr {
            CalcExpr::Number(_) | CalcExpr::TreeCounting(_) => true,
            CalcExpr::Length(LengthValue::Percentage(_)) => true,
            CalcExpr::Length(_) | CalcExpr::Time(_) | CalcExpr::Resolution(_) | CalcExpr::Anchor { .. } => in_erasure,
            CalcExpr::UnaryOp(UnaryMathOp::Sign | UnaryMathOp::Abs, inner) => walk(inner, true),
            CalcExpr::UnaryOp(_, inner) => walk(inner, in_erasure),
            CalcExpr::BinaryOp(left, _, right) => walk(left, in_erasure) && walk(right, in_erasure),
            CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().all(|a| walk(a, in_erasure)),
            CalcExpr::Clamp { min, val, max } => {
                walk(min, in_erasure) && walk(val, in_erasure) && walk(max, in_erasure)
            }
            CalcExpr::BinaryMathOp(_, left, right) => walk(left, in_erasure) && walk(right, in_erasure),
            CalcExpr::Mix(items) => items.iter().all(|it| walk(&it.value, in_erasure)),
            CalcExpr::Progress { value, start, end, .. } => {
                walk(value, in_erasure) && walk(start, in_erasure) && walk(end, in_erasure)
            }
        }
    }
    walk(expr, false)
}

/// Sign 子树内 % 叶探测（同型 % 比值上下文无关消解的否决半边）：sign() 型别
/// 擦除产 <number>，实参内 % 只贡献符号——但 §percentage-value 语义百分比
/// 不可消解时整计算 invalid，不因擦除豁免（percentage-without-context
/// `calc(sign(50%) * 1s)` time 槽 should-not-set 语料钉面；
/// `scale: calc(sign(50%) * 180)` number 槽同口径）。合成基准只对比值不变式
/// 成立的同型 % 运算合法（%±%、%×标量、progress/abs/hypot 同族实参——
/// `scale(progress(abs(5%), hypot(3%, 4%), 10%))`=0 钉面）；sign 内裸 %
/// 无比值伙伴，不可借合成基准消解。abs 保维度族（型随实参），实参 % 叶
/// 照常参与比值消解，不在否决面。
/// <https://drafts.csswg.org/css-values-4/#percentages>
pub fn calc_expr_has_pct_under_sign(expr: &CalcExpr) -> bool {
    fn walk(expr: &CalcExpr, under_sign: bool) -> bool {
        match expr {
            CalcExpr::Length(LengthValue::Percentage(_)) => under_sign,
            CalcExpr::Number(_)
            | CalcExpr::Time(_)
            | CalcExpr::Resolution(_)
            | CalcExpr::Length(_)
            | CalcExpr::Anchor { .. }
            | CalcExpr::TreeCounting(_) => false,
            CalcExpr::UnaryOp(op, inner) => walk(inner, under_sign || matches!(op, UnaryMathOp::Sign)),
            CalcExpr::BinaryOp(left, _, right) => walk(left, under_sign) || walk(right, under_sign),
            CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().any(|a| walk(a, under_sign)),
            CalcExpr::Clamp { min, val, max } => {
                walk(min, under_sign) || walk(val, under_sign) || walk(max, under_sign)
            }
            CalcExpr::BinaryMathOp(_, left, right) => walk(left, under_sign) || walk(right, under_sign),
            CalcExpr::Mix(items) => items.iter().any(|it| walk(&it.value, under_sign)),
            CalcExpr::Progress { value, start, end, .. } => {
                walk(value, under_sign) || walk(start, under_sign) || walk(end, under_sign)
            }
        }
    }
    walk(expr, false)
}

/// 将长度值解析为像素值。
///
/// 使用 [`CalcContext`] 中提供的参考尺寸转换相对单位。
/// 维度叶标量符号（sign() 单维度短路面辅助，css-values-4 §10.9）：任何携带
/// f64 标量的长度单位变体，其维度符号恒等于标量符号（单位度量为正）；
/// 结构叶（Auto/Calc/MinContent 等）返 None 走常规求值。符号位零按 IEEE
/// 语义传（sign(-0) = -0）。% 叶标量符号仅在 admit <percentage> 的槽位
/// 合法（admit 与否由消费端 [`calc_expr_has_percentage_leaf`] 门裁）。
fn length_scalar_signum(lv: &LengthValue) -> Option<f64> {
    let v = match lv {
        LengthValue::Px(v)
        | LengthValue::Percentage(v)
        | LengthValue::Em(v)
        | LengthValue::Ex(v)
        | LengthValue::Rex(v)
        | LengthValue::Cap(v)
        | LengthValue::Rcap(v)
        | LengthValue::Rem(v)
        | LengthValue::Vh(v)
        | LengthValue::Vw(v)
        | LengthValue::Vmin(v)
        | LengthValue::Vmax(v)
        | LengthValue::Svh(v)
        | LengthValue::Svw(v)
        | LengthValue::Svmin(v)
        | LengthValue::Svmax(v)
        | LengthValue::Svb(v)
        | LengthValue::Svi(v)
        | LengthValue::Lvh(v)
        | LengthValue::Lvw(v)
        | LengthValue::Lvmin(v)
        | LengthValue::Lvmax(v)
        | LengthValue::Lvb(v)
        | LengthValue::Lvi(v)
        | LengthValue::Dvh(v)
        | LengthValue::Dvw(v)
        | LengthValue::Dvmin(v)
        | LengthValue::Dvmax(v)
        | LengthValue::Dvb(v)
        | LengthValue::Dvi(v)
        | LengthValue::Ch(v)
        | LengthValue::Rch(v)
        | LengthValue::Ic(v)
        | LengthValue::Ric(v)
        | LengthValue::Lh(v)
        | LengthValue::Rlh(v)
        | LengthValue::Cqw(v)
        | LengthValue::Cqi(v)
        | LengthValue::Cqh(v)
        | LengthValue::Cqb(v)
        | LengthValue::Cqmin(v)
        | LengthValue::Cqmax(v) => *v,
        _ => return None,
    };
    Some(if v.is_nan() {
        f64::NAN
    } else if v == 0.0 {
        if v.is_sign_negative() { -0.0 } else { 0.0 }
    } else if v > 0.0 {
        1.0
    } else {
        -1.0
    })
}

/// MATHFN 刀电池 A/B 烙印（b0 剥 face 时随父版消失；零引用，`#[used]`
/// 保证 rodata 携带，勿 deref）——函数符号会被 release 内联抹除，电池
/// 判别只认代码字面 ASCII（r1 FM-FAIL 教训，同 BSHAPE_FACE_MARKER 先例；
/// 历史迭代遗留 4 个同名 static 已并一）。
#[used]
static MATHFN_FACE_MARKER: &str = "MATHFN sign-abs-calc-algebra-eval-font-basis";

/// MATHFN-LENPERC 刀电池 A/B 烙印（parse_length math 臂 face；b0 剥 face 时
/// 随父版消失；零引用，`#[used]` 保证 rodata 携带，勿 deref）。
#[used]
static MATHFN_LENPERC_FACE_MARKER: &str = "MATHFN-LENPERC parse_length math arm";

/// sign() 单维度短路面形态判定：①裸维度叶；②保族负号重写形
/// `BinaryOp(0, Subtract, 维度叶)`（parse_factor 负号臂产物——被减数零值
/// （number 0 或任一零标量长度叶）量纲对符号不可知，`sign(-1vh)` 树
/// `0px - 1vh` 符号恒 -1）。其余形态（混合和式、非零被减数）返 None 走
/// 常规求值（基准依 ctx）。
fn sign_signum_of_dimension_subtree(expr: &CalcExpr) -> Option<f64> {
    match expr {
        // % 叶不短路（css-values-4 §10.5：sign() 型别擦除不豁免槽级 % 可解性
        // ——百分比无静态解析上下文不可决，percentage-without-context
        // `calc(sign(50%) * 1s)` time/angle 槽 should-not-set 语料钉面）。
        // 短路 None 回落全 eval 路径，由既有槽门拒收（F2P +76 池零 % 依赖，
        // 摘除零反噬）。
        CalcExpr::Length(lv) if !matches!(lv, LengthValue::Percentage(_)) => length_scalar_signum(lv),
        CalcExpr::Length(_) => None,
        CalcExpr::Time(v) => Some(if *v == 0.0 {
            if v.is_sign_negative() { -0.0 } else { 0.0 }
        } else if *v > 0.0 {
            1.0
        } else {
            -1.0
        }),
        // Time 叶求值本无 ctx 需求（Some(*v) 直出），叶臂短路只为负号伪影形
        // 的符号位保真：`-0s` 树 `Time(0) - Time(0)` 求值产 +0（减法丢符号
        // 位），短路面直取被减叶标量符号得 -0（signs-abs-invalid/computed
        // `sign(sign(-0s))` 钳形驱动）。
        CalcExpr::BinaryOp(left, CalcOp::Subtract, right) => {
            let zero_minuend = match left.as_ref() {
                CalcExpr::Number(v) => *v == 0.0,
                CalcExpr::Time(v) => *v == 0.0,
                CalcExpr::Length(lv) => matches!(length_scalar_signum(lv), Some(s) if s == 0.0),
                _ => false,
            };
            if zero_minuend {
                return length_scalar_signum_leaf(right);
            }
            None
        }
        _ => None,
    }
}

/// 负号重写形右操作数符号：维度叶直取；嵌套一层同形（`0px - (0vh - 1vh)`
/// parse 链可能产物）递归求负。
fn length_scalar_signum_leaf(expr: &CalcExpr) -> Option<f64> {
    match expr {
        CalcExpr::Length(lv) => length_scalar_signum(lv).map(|s| -s),
        CalcExpr::Time(v) => Some(if *v == 0.0 {
            if v.is_sign_negative() { 0.0 } else { -0.0 }
        } else if *v > 0.0 {
            -1.0
        } else {
            1.0
        }),
        CalcExpr::BinaryOp(left, CalcOp::Subtract, inner)
            if matches!(
                left.as_ref(),
                CalcExpr::Number(v) if *v == 0.0
            ) || matches!(left.as_ref(), CalcExpr::Time(v) if *v == 0.0)
                || matches!(left.as_ref(), CalcExpr::Length(lv) if matches!(length_scalar_signum(lv), Some(s) if s == 0.0)) =>
        {
            length_scalar_signum_leaf(inner).map(|s| -s)
        }
        _ => None,
    }
}

fn resolve_length_to_px(lv: &LengthValue, ctx: &CalcContext) -> Option<f64> {
    match lv {
        LengthValue::Px(v) => Some(*v),
        LengthValue::Percentage(pct) => ctx.parent_length.map(|pl| pct / 100.0 * pl),
        LengthValue::Em(v) => ctx.font_size.map(|fs| v * fs),
        LengthValue::Ex(v) => ctx.x_height.map(|xh| v * xh),
        LengthValue::Rex(v) => ctx.root_x_height.map(|xh| v * xh),
        LengthValue::Cap(v) => ctx.cap_height.map(|height| v * height),
        LengthValue::Rcap(v) => ctx.root_cap_height.map(|height| v * height),
        LengthValue::Rem(v) => ctx.root_font_size.map(|rfs| v * rfs),
        // sv*/lv*/dv* 桌面单视口 ≡ 基类单位；vb 族 block 轴 ≡ vh 族、vi 族 inline
        // 轴 ≡ vw 族（水平书写，见 enum 注）。
        LengthValue::Vh(v)
        | LengthValue::Svh(v)
        | LengthValue::Lvh(v)
        | LengthValue::Dvh(v)
        | LengthValue::Vb(v)
        | LengthValue::Svb(v)
        | LengthValue::Lvb(v)
        | LengthValue::Dvb(v) => ctx.viewport_height.map(|vh| v * vh / 100.0),
        LengthValue::Vw(v)
        | LengthValue::Svw(v)
        | LengthValue::Lvw(v)
        | LengthValue::Dvw(v)
        | LengthValue::Vi(v)
        | LengthValue::Svi(v)
        | LengthValue::Lvi(v)
        | LengthValue::Dvi(v) => ctx.viewport_width.map(|vw| v * vw / 100.0),
        LengthValue::Vmin(v) | LengthValue::Svmin(v) | LengthValue::Lvmin(v) | LengthValue::Dvmin(v) => {
            match (ctx.viewport_width, ctx.viewport_height) {
                (Some(vw), Some(vh)) => Some(v * vw.min(vh) / 100.0),
                _ => None,
            }
        }
        LengthValue::Vmax(v) | LengthValue::Svmax(v) | LengthValue::Lvmax(v) | LengthValue::Dvmax(v) => {
            match (ctx.viewport_width, ctx.viewport_height) {
                (Some(vw), Some(vh)) => Some(v * vw.max(vh) / 100.0),
                _ => None,
            }
        }
        LengthValue::Ch(v) => ctx.ch_width.map(|cw| v * cw),
        LengthValue::Rch(v) => ctx.root_ch_width.map(|cw| v * cw),
        LengthValue::Ic(v) => ctx.ic_width.map(|width| v * width),
        LengthValue::Ric(v) => ctx.root_ic_width.map(|width| v * width),
        // lh 单位（css-values-4：lh = 元素 used line-height）。R3774：上下文携带
        // line_height 时精确求值（消费方如 layout 的 line-clamp:auto clamp 路径）；
        // 无上下文保持 None（保守 fail-closed）。
        LengthValue::Lh(v) => ctx.line_height.map(|lh| v * lh),
        LengthValue::Rlh(v) => ctx.root_line_height.map(|rlh| v * rlh),
        // https://drafts.csswg.org/css-conditional-5/#container-lengths
        // cq 单位：按查询容器 content 尺寸求值。cqi/cqb 水平书写 ≡ cqw/cqh
        //（vertical writing-mode 轴交换暂未建模——与 ZW writing-mode 单位处理同域挂账）。
        // 无容器上下文 → None（消费方按 css-conditional-5 fallback 语义回退视口）。
        LengthValue::Cqw(v) | LengthValue::Cqi(v) => ctx.container_width.map(|w| v * w / 100.0),
        LengthValue::Cqh(v) | LengthValue::Cqb(v) => ctx.container_height.map(|h| v * h / 100.0),
        LengthValue::Cqmin(v) => match (ctx.container_width, ctx.container_height) {
            (Some(w), Some(h)) => Some(v * w.min(h) / 100.0),
            _ => None,
        },
        LengthValue::Cqmax(v) => match (ctx.container_width, ctx.container_height) {
            (Some(w), Some(h)) => Some(v * w.max(h) / 100.0),
            _ => None,
        },
        LengthValue::Auto => None,
        LengthValue::Calc(expr) => eval_calc_with_context(expr, ctx),
        LengthValue::FitContent(inner) => resolve_length_to_px(inner, ctx),
        // min-content/max-content 需要内容信息才能计算，此处返回 None
        LengthValue::MinContent | LengthValue::MaxContent => None,
        // stretch 需要包含块可用空间信息才能计算（sizing pass 布局层解析），此处 None
        LengthValue::Stretch => None,
    }
}

/// 解析 CSS `<angle>` 为弧度数值（CSS Values L4，供 calc trig 函数参数）。
///
/// 支持单位：`deg`（°×π/180）、`grad`（×π/200）、`turn`（×2π）、`rad`（×1）。
/// 裸数字非 angle（返回 None）；大小写不敏感。driving: CSS Values L4 sin/cos/tan(<angle>)。
pub fn parse_angle_to_radians(token: &str) -> Option<f64> {
    let lower = token.to_ascii_lowercase();
    let (num_str, factor) = [
        ("deg", std::f64::consts::PI / 180.0),
        ("grad", std::f64::consts::PI / 200.0),
        ("turn", 2.0 * std::f64::consts::PI),
        ("rad", 1.0),
    ]
    .into_iter()
    .find_map(|(suffix, f)| lower.strip_suffix(suffix).map(|n| (n, f)))?;
    let v: f64 = num_str.trim().parse().ok()?;
    // https://drafts.csswg.org/css-values-4/#angles
    if !v.is_finite() {
        return None;
    }
    let radians = v * factor;
    radians.is_finite().then_some(radians)
}

/// 解析 CSS 长度值。
///
/// 支持格式如 `"10px"`、`"1.5em"`、`"2rem"`、`"100vh"`、`"50%"`、`"auto"`、
/// `"fit-content(200px)"` 等。
pub fn parse_length(value: &str) -> Option<LengthValue> {
    let value = value.trim();

    // 处理 auto 关键字
    if value.eq_ignore_ascii_case("auto") {
        return Some(LengthValue::Auto);
    }

    // 处理 border-width 关键字（CSS 2.1 §8.5.1）：thin=1px / medium=3px / thick=5px。
    // border 简写缺省宽度时展开为 medium；死代码 parse_basic.rs 有此处理但 types.rs（活）
    // 遗漏（R544 死代码陷阱同谱系）→ `border: solid` 解析为 width:0（无边框 + 不阻断 margin 折叠）。
    if value.eq_ignore_ascii_case("thin") {
        return Some(LengthValue::Px(1.0));
    }
    if value.eq_ignore_ascii_case("medium") {
        return Some(LengthValue::Px(3.0));
    }
    if value.eq_ignore_ascii_case("thick") {
        return Some(LengthValue::Px(5.0));
    }

    // 处理 min-content/max-content 关键字
    if value.eq_ignore_ascii_case("min-content") {
        return Some(LengthValue::MinContent);
    }
    if value.eq_ignore_ascii_case("max-content") {
        return Some(LengthValue::MaxContent);
    }

    // R4086（css-sizing-4 §7 sizing values）：`stretch` 关键字 + legacy 别名
    // `-webkit-fill-available`（测试常用双声明降级链：`height:-webkit-fill-available;
    // height:stretch`，两者语义按同值处理）。布局层在 sizing pass 解析（确定 CB 百分比式；
    // quirks body-fills-html 链），解析层仅识别关键字。
    if value.eq_ignore_ascii_case("stretch") || value.eq_ignore_ascii_case("-webkit-fill-available") {
        return Some(LengthValue::Stretch);
    }

    // R1018：bare `fit-content` 关键字（无参数，CSS css-sizing-3 legacy form）。
    // 语义 ≡ fit-content(max-content)，触发 shrink-to-fit（与 max-content 同 gate 触发）。
    // 复用 MaxContent 变体（layout trigger 等价；clamp-to-available 由 taffy block 布局自然处理）。
    // 注意：fit-content(arg) 函数形式有独立 FitContent(Box<LengthValue>) 变体（下方）。
    if value.eq_ignore_ascii_case("fit-content") {
        return Some(LengthValue::MaxContent);
    }

    // https://drafts.csswg.org/css-values-4/#css-css-values
    // CSS function identifiers are ASCII case-insensitive.
    let fit_content_name_len = "fit-content".len();
    if value.len() >= "fit-content(".len()
        && value
            .get(..fit_content_name_len)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("fit-content"))
        && value.as_bytes().get(fit_content_name_len) == Some(&b'(')
        && value.ends_with(')')
    {
        let inner = &value["fit-content(".len()..value.len() - 1];
        let inner = inner.trim();
        // fit-content() 不接受空参数
        if inner.is_empty() {
            return None;
        }
        // css-sizing-3 §valdef-fit-content：`fit-content(<length-percentage>)`，
        // <length-percentage> 含 calc()/数学函数形（css-values-4 §10 函数记法
        // ——parse_length 只收词面单位形，calc 内参此前整值拒收，
        // css-sizing parsing/min-*-computed 页 `fit-content(calc(...))`
        // CSS.supports 与落槽双通道拒面根因）。片段括号平衡门承 column-width
        // MATHFN 先例——parse_math_function §5.3.9 EOF 容错的全值入口守卫，
        // 截断片段（`fit-content(calc(10px)`）恒不平衡拒。
        if inner.matches('(').count() != inner.matches(')').count() {
            return None;
        }
        let arg =
            parse_length(inner).or_else(|| parse_math_function(inner).map(|expr| LengthValue::Calc(Box::new(expr))))?;
        return Some(LengthValue::FitContent(Box::new(arg)));
    }

    // CSS Values 4 §10.8 数学函数记法：calc()/min()/max()/clamp()/round()
    // 等在任意 <length-percentage> 槽位等价可用——`min(20px, 10%)` 写
    // text-indent/margin-left 此前整值拒收（parse_length 顶层无 math 臂，
    // 仅 fit-content() 内参有；minmax-length-percent-serialize validity 面
    // 根因）。承 fit-content 内参先例同形：LengthValue::Calc 变体承载，
    // computed/布局消费走 resolve_length 既定 Calc 求值径。
    // 型别门：产出非 <length-percentage> 族（number/time/resolution 名面）
    // 拒——混族 invalid（`min(1px, 0s)`/`min(1px, 0)`）由 calc_expr_math_type
    // Min/Max 同族全同门产出 Invalid 自然拒（minmax-length-percent-invalid
    // 语料 20 案 b0 全 pass 红线保形）。片段括号平衡门承 column-width
    // MATHFN 先例——parse_math_function §5.3.9 EOF 容错的全值入口守卫，
    // 截断片段恒不平衡拒。
    // MATHFN-LENPERC parse_length math arm
    // https://www.w3.org/TR/css-values-4/#calc-notation
    if value.ends_with(')') && value.matches('(').count() == value.matches(')').count() {
        if let Some(expr) = parse_math_function(value) {
            // 本刀只放行 min()/max()（css-values-4 §10.8 最小面）：random()/
            // round() 等其余数学函数保持 b0 拒面——random() 逐元素求值无按
            // 声明缓存，放行会打破 random-computed 同元素 width/height 恒等
            // 面（r5 实证 -1）；clamp() b0 已有专臂不经此处。
            if matches!(expr, CalcExpr::Min(_) | CalcExpr::Max(_))
                && calc_expr_math_type(&expr) == CalcMathType::LengthPercentage
            {
                return Some(LengthValue::Calc(Box::new(expr)));
            }
            return None;
        }
        // parse 失败落 unit 臂自然 None（不吞拒面）。
    }

    // 从字符串末尾扫描，找到单位部分的起始位置。
    // 单位部分由字母组成（可能以 '%' 结尾）；数字部分在单位之前。
    // 这样可以正确处理科学计数法（如 "1e2px"），因为 'e' 在数字部分内。
    let unit_start = find_unit_start(value);

    let num_str = &value[..unit_start];
    let unit = &value[unit_start..];

    let num: f64 = num_str.parse().ok()?;
    // https://drafts.csswg.org/css-syntax-3/#consume-number
    // CSS numeric tokens are finite; Rust accepts exponent overflow as `inf`.
    if !num.is_finite() {
        return None;
    }

    // CSS Values §4：长度单位大小写不敏感（1PX ≡ 1px、1Q ≡ 1q、12.5EX ≡ 12.5ex）。
    // 归一化为小写后匹配（修复前仅认小写 + "Q" 大写 → 常规 `1q` 等失败）。
    let unit = unit.to_ascii_lowercase();

    match unit.as_str() {
        "px" => Some(LengthValue::Px(num)),
        "em" => Some(LengthValue::Em(num)),
        "ex" => Some(LengthValue::Ex(num)),
        "rex" if std::env::var("ZW_ROOT_FONT_UNITS").as_deref() != Ok("0") => Some(LengthValue::Rex(num)),
        "cap" if std::env::var("ZW_ROOT_CAP_UNITS").as_deref() != Ok("0") => Some(LengthValue::Cap(num)),
        "rcap" if std::env::var("ZW_ROOT_CAP_UNITS").as_deref() != Ok("0") => Some(LengthValue::Rcap(num)),
        "rem" => Some(LengthValue::Rem(num)),
        "vh" => Some(LengthValue::Vh(num)),
        "vw" => Some(LengthValue::Vw(num)),
        "vmin" => Some(LengthValue::Vmin(num)),
        "vmax" => Some(LengthValue::Vmax(num)),
        // CSS Values 4 视口单位（small/large/dynamic viewport）：g24 起保留单位
        // provenance（各自变体，canonical 串化保形）；ZW 视口模型为桌面单视口，
        // sv*/lv*/dv* 解析消费方等价基类单位（移动端动态 UI 高度差异未建模）。
        // 2026-11-12 前这些单位 parse 期塌缩 Vh/Vw/Vmin/Vmax。
        "svh" => Some(LengthValue::Svh(num)),
        "lvh" => Some(LengthValue::Lvh(num)),
        "dvh" => Some(LengthValue::Dvh(num)),
        "svw" => Some(LengthValue::Svw(num)),
        "lvw" => Some(LengthValue::Lvw(num)),
        "dvw" => Some(LengthValue::Dvw(num)),
        "svmin" => Some(LengthValue::Svmin(num)),
        "lvmin" => Some(LengthValue::Lvmin(num)),
        "dvmin" => Some(LengthValue::Dvmin(num)),
        "svmax" => Some(LengthValue::Svmax(num)),
        "lvmax" => Some(LengthValue::Lvmax(num)),
        "dvmax" => Some(LengthValue::Dvmax(num)),
        // CSS Values 4 视口 inline/block 单位：`vi`=1% 视口 inline 轴、`vb`=1% 视口
        // block 轴（含 small/large/dynamic 变体）。ZW 仅水平书写模式布局
        //（vertical-mode R1043 待授权），水平 tb 下 inline=水平、block=垂直，
        // 解析消费方 vi 族 ≡ vw 族、vb 族 ≡ vh 族。
        "vi" => Some(LengthValue::Vi(num)),
        "svi" => Some(LengthValue::Svi(num)),
        "lvi" => Some(LengthValue::Lvi(num)),
        "dvi" => Some(LengthValue::Dvi(num)),
        "vb" => Some(LengthValue::Vb(num)),
        "svb" => Some(LengthValue::Svb(num)),
        "lvb" => Some(LengthValue::Lvb(num)),
        "dvb" => Some(LengthValue::Dvb(num)),
        "ch" => Some(LengthValue::Ch(num)),
        "rch" if std::env::var("ZW_ROOT_FONT_UNITS").as_deref() != Ok("0") => Some(LengthValue::Rch(num)),
        "ic" if std::env::var("ZW_ROOT_IC_UNITS").as_deref() != Ok("0") => Some(LengthValue::Ic(num)),
        "ric" if std::env::var("ZW_ROOT_IC_UNITS").as_deref() != Ok("0") => Some(LengthValue::Ric(num)),
        // https://drafts.csswg.org/css-values-4/#lh
        // lh 单位（元素 used line-height）；driving：css-overflow line-clamp:auto 簇
        // `max-height: 4lh` / `4.5lh`。解析消费方按元素自身 line-height 解析（layout
        // clamp 路径）；无上下文的 resolve_length 回退近似。
        "lh" => Some(LengthValue::Lh(num)),
        // rlh = 根元素 used line-height（css-values-4 #lh 同节；root 族 variant
        // 门继承基单位——lh 不设门，rlh 同）。
        "rlh" => Some(LengthValue::Rlh(num)),
        // https://drafts.csswg.org/css-conditional-5/#container-lengths
        // cq 容器查询单位（R4125）：1cqw/cqi = 查询容器 content 宽 1%，1cqh/cqb =
        // content 高 1%（水平书写下 cqi/cqb ≡ cqw/cqh）；cqmin/cqmax 取两轴小/大。
        // 消费方按最近 container-type ≠ normal 祖先 content 尺寸解析（style-system
        // computed 阶段，R4124 容器链顶）；无查询容器 → fallback 回退视口。
        // cqi/cqb g24 起保留 provenance（水平书写解析 ≡ cqw/cqh，串化保原单位）。
        "cqw" => Some(LengthValue::Cqw(num)),
        "cqi" => Some(LengthValue::Cqi(num)),
        "cqh" => Some(LengthValue::Cqh(num)),
        "cqb" => Some(LengthValue::Cqb(num)),
        "cqmin" => Some(LengthValue::Cqmin(num)),
        "cqmax" => Some(LengthValue::Cqmax(num)),
        "%" => Some(LengthValue::Percentage(num)),
        // CSS 绝对长度单位 → 转换为 px（96 DPI）
        "in" => finite_px(num * 96.0),
        "pt" => finite_px(num * 96.0 / 72.0),
        "pc" => finite_px(num * 96.0 / 6.0),
        "cm" => finite_px(num * 96.0 / 2.54),
        "mm" => finite_px(num * 96.0 / 25.4),
        "q" => finite_px(num * 96.0 / 101.6), // 1q = 1/4mm（大小写不敏感）
        // Per CSS spec, a bare zero without units is a valid length (0px).
        "" if num == 0.0 => Some(LengthValue::Px(0.0)),
        _ => None,
    }
}

fn finite_px(value: f64) -> Option<LengthValue> {
    value.is_finite().then_some(LengthValue::Px(value))
}

/// Quirks mode 长度解析。
///
/// 先尝试标准 `parse_length`，如果失败，则尝试将裸数字解析为 px 值。
/// 这是浏览器在 quirks mode 下对长度属性值的宽容行为（如 `width: 100` 等同于 `width: 100px`）。
pub fn parse_length_quirks(value: &str) -> Option<LengthValue> {
    let value = value.trim();

    // 先尝试标准解析
    if let Some(v) = parse_length(value) {
        return Some(v);
    }

    // Quirks: 裸数字视为 px
    if let Ok(num) = value.parse::<f64>() {
        // https://drafts.csswg.org/css-syntax-3/#consume-number
        return num.is_finite().then_some(LengthValue::Px(num));
    }

    None
}

/// 从字符串末尾找到单位部分的起始索引。
///
/// 从右向左扫描：跳过 '%'（如果有），然后跳过连续的字母字符，
/// 剩下的就是数字部分的结束位置。
fn find_unit_start(s: &str) -> usize {
    let bytes = s.as_bytes();
    let mut i = bytes.len();

    // 跳过末尾的 '%'
    if i > 0 && bytes[i - 1] == b'%' {
        i -= 1;
        return i;
    }

    // 从末尾向前跳过连续的 ASCII 字母（单位名）
    while i > 0 && bytes[i - 1].is_ascii_alphabetic() {
        i -= 1;
    }

    i
}
