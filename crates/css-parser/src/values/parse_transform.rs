//! CSS Transition、Animation、Transform、Gradient 解析。

use super::transform_helpers::{parse_finite_number_math, split_top_level_comma_args, split_transform_args};
use super::*;

// ── CSS Transition 值类型 ──────────────────────────────────────────────

/// CSS transition-timing-function / animation-timing-function 值。
#[derive(Debug, Clone, PartialEq)]
pub enum TimingFunctionValue {
    /// ease。
    Ease,
    /// linear。
    Linear,
    /// ease-in。
    EaseIn,
    /// ease-out。
    EaseOut,
    /// ease-in-out。
    EaseInOut,
    /// cubic-bezier(x1, y1, x2, y2)。
    CubicBezier(f64, f64, f64, f64),
    /// step-start。
    StepStart,
    /// step-end。
    StepEnd,
    /// steps(n, position)。
    Steps(i32, Option<StepPosition>),
    /// linear() easing function stops as normalized (input, output) pairs.
    LinearEasing(Vec<(f64, f64)>),
}

/// steps() 的位置参数。
#[derive(Debug, Clone, PartialEq)]
pub enum StepPosition {
    /// jump-start / start。
    Start,
    /// jump-end / end（默认）。
    End,
    /// jump-both。
    Both,
    /// jump-none。
    None,
}

/// CSS animation-direction 值。
#[derive(Debug, Clone, PartialEq)]
pub enum AnimationDirectionValue {
    /// normal。
    Normal,
    /// reverse。
    Reverse,
    /// alternate。
    Alternate,
    /// alternate-reverse。
    AlternateReverse,
}

/// CSS animation-fill-mode 值。
#[derive(Debug, Clone, PartialEq)]
pub enum AnimationFillModeValue {
    /// none。
    None,
    /// forwards。
    Forwards,
    /// backwards。
    Backwards,
    /// both。
    Both,
}

/// CSS animation-play-state 值。
#[derive(Debug, Clone, PartialEq)]
pub enum AnimationPlayStateValue {
    /// running。
    Running,
    /// paused。
    Paused,
}

/// 解析 CSS animation-direction 值。
pub fn parse_animation_direction(value: &str) -> Option<AnimationDirectionValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(AnimationDirectionValue::Normal),
        "reverse" => Some(AnimationDirectionValue::Reverse),
        "alternate" => Some(AnimationDirectionValue::Alternate),
        "alternate-reverse" => Some(AnimationDirectionValue::AlternateReverse),
        _ => None,
    }
}

/// 解析 CSS animation-fill-mode 值。
pub fn parse_animation_fill_mode(value: &str) -> Option<AnimationFillModeValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" => Some(AnimationFillModeValue::None),
        "forwards" => Some(AnimationFillModeValue::Forwards),
        "backwards" => Some(AnimationFillModeValue::Backwards),
        "both" => Some(AnimationFillModeValue::Both),
        _ => None,
    }
}

/// CSS animation-composition 值（css-animations-2 §animation-composition）。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum AnimationCompositionValue {
    /// replace。
    Replace,
    /// add。
    Add,
    /// accumulate。
    Accumulate,
}

/// 解析 CSS animation-composition 值（css-animations-2 §animation-composition：
/// `<single-animation-composition>` = replace | add | accumulate）。
// https://drafts.csswg.org/css-animations-2/#animation-composition
pub fn parse_animation_composition(value: &str) -> Option<AnimationCompositionValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "replace" => Some(AnimationCompositionValue::Replace),
        "add" => Some(AnimationCompositionValue::Add),
        "accumulate" => Some(AnimationCompositionValue::Accumulate),
        _ => None,
    }
}

/// 解析 CSS animation-play-state 值。
pub fn parse_animation_play_state(value: &str) -> Option<AnimationPlayStateValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "running" => Some(AnimationPlayStateValue::Running),
        "paused" => Some(AnimationPlayStateValue::Paused),
        _ => None,
    }
}

// ── CSS Animation Name 值类型 ─────────────────────────────────────

/// CSS animation-name 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum AnimationNameValue {
    /// none — 无动画。
    None,
    /// 自定义动画名称。
    Custom(String),
}

/// 解析 CSS animation-name 属性值。
///
/// https://drafts.csswg.org/css-animations-1/#animation-name
/// 支持格式如 `"none"`、`"fadeIn"`、`"slide-in"`。
pub fn parse_animation_name(value: &str) -> Option<AnimationNameValue> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("none") {
        return Some(AnimationNameValue::None);
    }
    if is_quoted_string(v) || is_css_ident(v) {
        return Some(AnimationNameValue::Custom(v.to_string()));
    }
    None
}

fn is_quoted_string(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= 2
        && ((bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\''))
}

fn is_css_ident(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if first == '-' {
        let Some(second) = chars.next() else {
            return false;
        };
        if second != '-' && !is_css_name_start(second) {
            return false;
        }
    } else if !is_css_name_start(first) {
        return false;
    }
    chars.all(is_css_name_char)
}

fn is_css_name_start(c: char) -> bool {
    c == '_' || c.is_ascii_alphabetic() || !c.is_ascii()
}

fn is_css_name_char(c: char) -> bool {
    is_css_name_start(c) || c.is_ascii_digit() || c == '-'
}

// ── CSS Animation Duration 值类型 ──────────────────────────────────

/// CSS animation-duration 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum AnimationDurationValue {
    /// 时间值（秒或毫秒）。
    Time(f64, TimeUnit),
}

/// 时间单位。
#[derive(Debug, Clone, PartialEq)]
pub enum TimeUnit {
    /// 秒。
    S,
    /// 毫秒。
    Ms,
}

/// 解析 CSS animation-duration 属性值。
///
/// 支持格式如 `"1s"`、`"500ms"`、`"0.5s"`，及 `<time>` 槽数学形
///（css-animations-1 §propdef-animation-duration `<time [0s,∞]># | auto#`，
/// CSS Values 4 §10.5 数学函数可作任意槽位）。
pub fn parse_animation_duration(value: &str) -> Option<AnimationDurationValue> {
    let v = value.trim().to_ascii_lowercase();
    if v.ends_with("ms") {
        let n: f64 = v.trim_end_matches("ms").trim().parse().ok()?;
        if n.is_finite() && n >= 0.0 {
            return Some(AnimationDurationValue::Time(n, TimeUnit::Ms));
        }
    } else if v.ends_with('s') {
        let n: f64 = v.trim_end_matches('s').trim().parse().ok()?;
        if n.is_finite() && n >= 0.0 {
            return Some(AnimationDurationValue::Time(n, TimeUnit::S));
        }
    }
    // 数学形（g11 批挂账兑现：`animation-duration: calc(1s / 3)` 等）——纯
    // Time 叶门同 [`parse_time`] 数学形（裸 Number/Length 混型叶拒）。NaN/±∞
    // 求值结果合法非 invalid（css-values-4 §10.10/§10.6，computed 期 censor
    // 由消费面承担——calc-infinity-nan-computed `animation-duration:
    // calc(NaN * 1s)` / `calc(infinity * 1s)` "is a supported value" 驱动；
    // calc-infinity-nan-serialize-time `calc(1s * -infinity)` 应受理并序列化
    // `calc(-infinity * 1s)`——负值不在 parse 期拒：propdef `<time [0s,∞]>`
    // 范围锁按 §10.12 在 computed 期 clamp（MATHFN 刀电池 b1 实证 parse 期
    // filter −2 纯亏、animations 语料零收益）。裸 `infinite` 关键字仍拒
    //（animation-duration-invalid 语料钉）。math-function 识别门：裸字面
    //（`-1s` 负字面超 propdef 文法界，裸臂 n>=0 门拒）不得借 math 臂
    // time_calc 路径复活（fork Time-parse 负号重写使 `-1s` 可解析——
    // test_parse_animation_duration_math_forms 钉面）；math 形负值照 §10.12
    // parse 期放行。
    if !super::types::is_math_function_value(value.trim()) {
        return None;
    }
    let expr = parse_time_calc(value.trim())?;
    if !calc_expr_is_pure_time(&expr) {
        return None;
    }
    super::types::eval_calc_with_default_font(&expr).map(|secs| AnimationDurationValue::Time(secs, TimeUnit::S))
}

// ── CSS Animation Iteration Count 值类型 ────────────────────────────

/// CSS animation-iteration-count 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum AnimationIterationCountValue {
    /// infinite — 无限循环。
    Infinite,
    /// 有限次数。
    Number(f64),
}

/// 解析 CSS animation-iteration-count 属性值。
///
/// https://drafts.csswg.org/css-animations-1/#animation-iteration-count
/// 支持格式如 `"infinite"`、`"3"`、`"2.5"`。
pub fn parse_animation_iteration_count(value: &str) -> Option<AnimationIterationCountValue> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("infinite") {
        return Some(AnimationIterationCountValue::Infinite);
    }
    let n = parse_finite_number_math(v, None, None)?;
    if n.is_finite() && n >= 0.0 {
        Some(AnimationIterationCountValue::Number(n))
    } else {
        None
    }
}

/// 解析 CSS transition-timing-function 值。
pub fn parse_timing_function(value: &str) -> Option<TimingFunctionValue> {
    // CSS 关键字与函数名大小写不敏感（CSS Syntax §）。整体小写——数值/逗号/括号不受影响，
    // cubic-bezier()/steps() 的数字参数解析保持精确。
    let value = value.trim().to_ascii_lowercase();

    match value.as_str() {
        "ease" => Some(TimingFunctionValue::Ease),
        "linear" => Some(TimingFunctionValue::Linear),
        "ease-in" => Some(TimingFunctionValue::EaseIn),
        "ease-out" => Some(TimingFunctionValue::EaseOut),
        "ease-in-out" => Some(TimingFunctionValue::EaseInOut),
        "step-start" => Some(TimingFunctionValue::StepStart),
        "step-end" => Some(TimingFunctionValue::StepEnd),
        _ if value.starts_with("cubic-bezier(") => {
            // https://drafts.csswg.org/css-easing-1/#cubic-bezier-easing-functions
            let inner = extract_parens_content(&value, "cubic-bezier")?;
            let parts = split_top_level_comma_args(inner)?;
            if parts.len() != 4 {
                return None;
            }
            let x1 = parse_finite_number_math(parts[0], None, None)?;
            let y1 = parse_finite_number_math(parts[1], None, None)?;
            let x2 = parse_finite_number_math(parts[2], None, None)?;
            let y2 = parse_finite_number_math(parts[3], None, None)?;
            if !x1.is_finite()
                || !y1.is_finite()
                || !x2.is_finite()
                || !y2.is_finite()
                || !(0.0..=1.0).contains(&x1)
                || !(0.0..=1.0).contains(&x2)
            {
                return None;
            }
            Some(TimingFunctionValue::CubicBezier(x1, y1, x2, y2))
        }
        _ if value.starts_with("steps(") => {
            let inner = extract_parens_content(&value, "steps")?;
            let parts: Vec<&str> = split_top_level_comma_args(inner)?;
            if parts.len() > 2 {
                return None;
            }
            // steps(<integer>)：calc() 数形受理（css-values-4 §step-easing；
            // calc-rounds-to-integer `steps(calc(10.1))` 语料驱动）——
            // <integer> 计算值按最近整数取整（半值向上）；NaN/±∞/非正拒
            //（<integer> 越界 invalid）。裸 token 不走数学受理（文法位是
            // <integer>：`steps(10.1)`/`steps(1e1)` should-not-accept
            // 语料钉面，分数/科学计数照旧语法拒收）。
            // https://drafts.csswg.org/css-values-4/#step-easing
            let first = parts.first()?;
            let rounded: f64 = if super::types::is_math_function_value(first) {
                let v = parse_finite_number_math(first, None, None)?;
                if !v.is_finite() {
                    return None;
                }
                v.round()
            } else {
                let n: i32 = first.parse().ok()?;
                n as f64
            };
            if !(1.0..=i32::MAX as f64).contains(&rounded) {
                return None;
            }
            let n: i32 = rounded as i32;
            let position = if parts.len() > 1 {
                Some(parse_step_position(parts[1])?)
            } else {
                None
            };
            if matches!(position, Some(StepPosition::None)) && n < 2 {
                return None;
            }
            Some(TimingFunctionValue::Steps(n, position))
        }
        _ => None,
    }
}

/// Parse a CSS Easing 2 `linear(...)` timing function. Stops are output
/// numbers with an optional input percentage; missing inputs are distributed
/// evenly between surrounding explicit positions (defaults 0% and 100%).
pub fn parse_linear_timing_function(value: &str) -> Option<TimingFunctionValue> {
    let lower = value.trim().to_ascii_lowercase();
    let inner = extract_parens_content(&lower, "linear")?;
    let parts = split_top_level_comma_args(inner)?;
    if parts.len() < 2 {
        return None;
    }
    let mut raw: Vec<(f64, Option<f64>)> = Vec::with_capacity(parts.len());
    for part in parts {
        let toks: Vec<&str> = part.split_whitespace().collect();
        if toks.is_empty() || toks.len() > 2 {
            return None;
        }
        let out = parse_finite_number_math(toks[0], None, None)?;
        if !out.is_finite() {
            return None;
        }
        let mut inp: Option<f64> = None;
        if toks.len() == 2 {
            let pct = toks[1].strip_suffix('%')?;
            let pv = parse_finite_number_math(pct, None, None)?;
            if !pv.is_finite() || !(0.0..=100.0).contains(&pv) {
                return None;
            }
            inp = Some(pv / 100.0);
        }
        raw.push((out, inp));
    }
    let n = raw.len();
    let mut stops: Vec<(f64, f64)> = raw.iter().map(|(o, p)| (*o, p.unwrap_or(f64::NAN))).collect();
    if stops[0].1.is_nan() {
        stops[0].1 = 0.0;
    }
    if stops[n - 1].1.is_nan() {
        stops[n - 1].1 = 1.0;
    }
    let mut i = 1;
    while i < n - 1 {
        if !stops[i].1.is_nan() {
            i += 1;
            continue;
        }
        let start_i = i - 1;
        let mut j = i;
        while j < n && stops[j].1.is_nan() {
            j += 1;
        }
        let p0 = stops[start_i].1;
        let p1 = stops[j].1;
        if p1 + 1e-12 < p0 {
            return None;
        }
        let count = (j - start_i) as f64;
        for (k, stop) in stops.iter_mut().enumerate().take(j).skip(i) {
            stop.1 = p0 + (p1 - p0) * ((k - start_i) as f64) / count;
        }
        i = j;
    }
    for (idx, (out, inp)) in stops.iter().enumerate() {
        if !out.is_finite() || !inp.is_finite() {
            return None;
        }
        if idx > 0 && stops[idx].1 + 1e-12 < stops[idx - 1].1 {
            return None;
        }
    }
    let stops: Vec<(f64, f64)> = stops.into_iter().map(|(out, inp)| (inp, out)).collect();
    Some(TimingFunctionValue::LinearEasing(stops))
}

/// 解析 steps() 位置参数。
fn parse_step_position(s: &str) -> Option<StepPosition> {
    match s.trim().to_ascii_lowercase().as_str() {
        "jump-start" | "start" => Some(StepPosition::Start),
        "jump-end" | "end" => Some(StepPosition::End),
        "jump-both" | "both" => Some(StepPosition::Both),
        "jump-none" | "none" => Some(StepPosition::None),
        _ => None,
    }
}

/// 提取函数括号内的内容。
fn extract_parens_content<'a>(value: &'a str, func_name: &str) -> Option<&'a str> {
    let prefix = format!("{}(", func_name);
    if !value.starts_with(&prefix) || !value.ends_with(')') {
        return None;
    }
    Some(&value[func_name.len() + 1..value.len() - 1])
}

/// 解析 CSS 时间值（如 `"0.3s"`、`"200ms"`）。
///
/// 返回秒为单位的 f64 值。单位大小写不敏感（CSS Values §：500MS ≡ 500ms）。
pub fn parse_time(value: &str) -> Option<f64> {
    parse_time_with_font(value, None)
}

/// [`parse_time`] 元素字号基准变体：真实 apply 面传所属元素 px（None = parse
/// 期 16px 默认口径）——`calc(5s + 15s * sign(40px - 2em))` 型槽位求值依元素
/// 字号（signs-abs-computed transition-delay 语料驱动）。
pub fn parse_time_with_font(value: &str, font_size_px: Option<f64>) -> Option<f64> {
    let lower = value.trim().to_ascii_lowercase();
    // 裸数字形（`0.3s`/`200ms`）直读秒；残尾非数字（`abs(-1s)` 数学函数形
    // 以 's'/'ms' 结尾——strip_suffix 陷阱）不在此拒绝，落下方 math 臂
    //（signs-abs-computed `transition-delay: abs(-1s)` 语料驱动）。
    if let Some(n) = lower.strip_suffix("ms") {
        if let Some(ms) = n.trim().parse::<f64>().ok().filter(|v| v.is_finite()) {
            return Some(ms / 1000.0);
        }
    } else if let Some(n) = lower.strip_suffix('s') {
        if let Some(seconds) = n.trim().parse::<f64>().ok().filter(|v| v.is_finite()) {
            return Some(seconds);
        }
    }
    // css-values-4 §10.5/§11 数学形 over <time>（round(10s,6s)=12s、
    // mod/rem/min/max/clamp 等；driving: round-mod-rem-computed
    // transition-delay used-value 等价类）——allow_time 解析 + 纯 Time
    // 叶门 + 数值求值（秒）。裸 Number/Length 混型叶拒（spec invalid）。
    // NaN/±∞ 求值结果合法非 invalid（§10.10/§10.6，computed 期 censor 由
    // 消费面承担；calc-infinity-nan-computed `transition-delay:
    // calc(1s / sign(1em - 16px))`=±∞ / `calc(NaN * 1s)` 驱动——拒收会令
    // T54 写面误弃合法声明）。None（log(-1) 等 IACVT）仍拒。
    // FIXME(types.rs:1420 同族)：step ±∞ 边界形 NaN 化不命中，∞ 槽位
    // 管线在册桶另刀。
    let expr = parse_time_calc(value)?;
    if !calc_expr_is_pure_time(&expr) {
        return None;
    }
    // <time> 槽不 admit <percentage>（css-values-4 §percentage-value）——
    // sign/abs 擦除实参内 % 叶使 pure_time 型别门失明，percentage-without-
    // context `animation-duration: calc(sign(50%) * 1s)` should-not-set
    // 语料钉面。
    if super::types::calc_expr_has_percentage_leaf(&expr) {
        return None;
    }
    super::types::eval_calc_with_font(&expr, font_size_px, None)
}

// ── CSS Transform 值类型 ──────────────────────────────────────────────

/// CSS transform 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum TransformValue {
    /// none。
    None,
    /// 变换函数列表。
    List(Vec<TransformFunction>),
}

/// CSS 单个变换函数。
#[derive(Debug, Clone, PartialEq)]
pub enum TransformFunction {
    /// translate(tx, ty)。
    Translate(f64, f64),
    /// translate(tx, ty) 至少一个分量为百分比（CSS Transforms L1：`%` 相对元素 border-box）。
    /// `(tx, tx_is_pct, ty, ty_is_pct)`。仅当任一分量为 `%` 时使用（纯 px 仍走 [`Translate`](TransformFunction::Translate)，
    /// 零回归）。R2294：修复 `translate(50%)` 旧解析 `%` 失败→整 transform 丢弃。
    TranslateMixed(f64, bool, f64, bool),
    /// translate 属性 3 值形（css-transforms-2 #translate-property：`<length-percentage>{1,2}
    /// <length>?`——z 槽仅 <length>）。`(tx, tx_is_pct, ty, ty_is_pct, tz)`；仅在
    /// xy 含 `%` 且声明含第三值时使用（纯 px 3 值走 [`Translate3d`](TransformFunction::Translate3d)）。
    /// 仅 individual `translate` 属性承载；transform 函数列表不产此变体。
    Translate3dMixed(f64, bool, f64, bool, f64),
    /// translate 属性 calc 混合槽形（k38408，css-values-4 §10.5 calc 混和形）：
    /// xy 槽任一为有限混 px+% 双项叶（`calc(Apx ± B%)`）时整值承载。
    /// `(tx_px, tx_pct, ty_px, ty_pct, tz_px)`——% 项 parse 期无 reference box
    /// 不可绝对化，双项载体保真（paint 期按 border-box 求值）；z 槽仍纯
    /// <length>。仅 individual `translate` 属性承载（同
    /// [`TransformFunction::Translate3dMixed`] 约定）；transform 函数列表不产
    /// 此变体。
    TranslateCalc(f64, f64, f64, f64, f64),
    /// translateX(tx) tx 为百分比。
    TranslateXMixed(f64, bool),
    /// translateY(ty) ty 为百分比。
    TranslateYMixed(f64, bool),
    /// translateX(tx)。
    TranslateX(f64),
    /// translateY(ty)。
    TranslateY(f64),
    /// rotate(angle) — 角度（度数）。
    Rotate(f64),
    /// scale(sx, sy)。
    Scale(f64, Option<f64>),
    /// scaleX(sx)。
    ScaleX(f64),
    /// scaleY(sy)。
    ScaleY(f64),
    /// scaleZ(sz) — 三维 z 缩放（2D 投影恒等，但参与奇异判定，R3832）。
    ScaleZ(f64),
    /// skew(ax, ay) — 角度（度数）。
    Skew(f64, Option<f64>),
    /// rotateX(angle) — 绕 X 轴旋转（度数）。
    RotateX(f64),
    /// rotateY(angle) — 绕 Y 轴旋转（度数）。
    RotateY(f64),
    /// rotateZ(angle) — 绕 Z 轴旋转（度数）。
    RotateZ(f64),
    /// translate3d(tx, ty, tz) — 三维平移。
    Translate3d(f64, f64, f64),
    /// scale3d(sx, sy, sz) — 三维缩放。
    Scale3d(f64, f64, f64),
    /// rotate3d(x, y, z, angle) — 绕任意轴旋转。
    Rotate3d(f64, f64, f64, f64),
    /// perspective(length) — 透视距离。
    Perspective(f64),
    /// matrix(a, b, c, d, e, f) — 二维矩阵变换。
    Matrix(f64, f64, f64, f64, f64, f64),
    /// R5191（css-transforms-2 §funcdef-matrix3d）：matrix3d(a1..a16) — 列主序
    /// 4×4 矩阵。`Box` 保枚举尺寸（16×f64 直接内联会撑大所有变体）。渲染消费面
    /// 见 engine `paint/transform.rs`：det3D 奇异剔除 + 2D 投影形合成；真 3D 形
    /// 整体无效（ZW 无 3D 管线，与旧版解析失败丢弃同语义）。
    Matrix3d(Box<[f64; 16]>),
}

// rustc 1.99 移除 `impl Hash for f32/f64`（NaN ≠ NaN / -0.0 == 0.0 违反 Hash
// 契约）。本枚举 24 变体全 f64 载荷，逐变体 bits 哈希维护成本高——指纹用途
// 下 Debug 串哈希：确定性（shortest-roundtrip 跨运行稳定）且含变体名与载荷
// 文本（-0.0 与 0.0 可区分）；全 NaN 形并桶仅影响 memo 命中率（NaN 变换非法
// CSS，不产正确性问题）。仅 transform 节点付 ~µs 级哈希成本。
impl std::hash::Hash for TransformFunction {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        format!("{self:?}").hash(state);
    }
}

/// 解析 CSS transform 属性值。
///
/// 支持格式如 `"translate(10px, 20px) rotate(45deg) scale(2)"`。
///
/// 无字号上下文路径（动画插值/有效性校验/individual 属性）：translate 系
/// `<length>` 的 font 相对单位维持数值直通（既有行为）。
pub fn parse_transform(value: &str) -> Option<TransformValue> {
    parse_transform_inner(value, None)
}

/// R5193：级联应用点入口——计算值期 font 相对长度归一（css-transforms-1
/// #transform-property computed value：相对长度按**所属元素** font-size 转绝对，
/// `inherit` 复制与动画取值不随消费元素字号二次缩放，transform-inherit-001）。
/// 归一范围限 translate 系 `<length>` 的 `em`；rem 依赖根字号、ex/cap 系依赖
/// 字体 metrics，维持数值直通（与 R4643 font-size 归一化范围口径一致）。
// FIXME: rem 根依赖面（跨 crate 需根字号上下文，与 R4643 记档候选同立项）。
pub fn parse_transform_computed(value: &str, font_size_px: f64) -> Option<TransformValue> {
    parse_transform_inner(value, Some(font_size_px))
}

fn parse_transform_inner(value: &str, font_size_px: Option<f64>) -> Option<TransformValue> {
    let value = value.trim();

    if value.eq_ignore_ascii_case("none") {
        return Some(TransformValue::None);
    }

    let mut functions = Vec::new();
    // R5174：列表是否含 translateZ（归一为 Translate3d 后与 translate3d 不可区分，
    // 须在 token 层记录出处——混合列表有效性判据只针对 translateZ 出处，见循环后）。
    let mut translatez_seen = false;
    let mut pos = 0;
    let bytes = value.as_bytes();

    while pos < bytes.len() {
        // 跳过空白
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }

        // 读取函数名（允许字母和数字，如 translate3d、scale3d、rotate3d）
        let name_start = pos;
        while pos < bytes.len() && (bytes[pos].is_ascii_alphabetic() || bytes[pos].is_ascii_digit()) {
            pos += 1;
        }
        let name = &value[name_start..pos];

        // 跳过空白和 '('
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() || bytes[pos] != b'(' {
            return None;
        }
        pos += 1; // skip '('

        // 找到匹配的 ')'
        let args_start = pos;
        let mut depth = 1;
        while pos < bytes.len() && depth > 0 {
            if bytes[pos] == b'(' {
                depth += 1;
            } else if bytes[pos] == b')' {
                depth -= 1;
            }
            pos += 1;
        }
        // https://drafts.csswg.org/css-transforms-1/#typedef-transform-list
        // https://www.w3.org/TR/css-syntax-3/#consume-function
        // EOF 截断函数块按 CSS Syntax §5.3.9 consume-function 容错文法隐式
        // 闭合（parse error 但块消费）——args 取余串至文档尾继续函数解析
        //（k302：`rotate(calc(1deg / sign(1em - 16px))` 外层缺一右括号形，
        // 内层 calc 平衡完整，parse_angle_or_math 求值与纯 ∞ 形同通道；
        // calc-infinity-nan-computed rotate 语料两判例驱动，Blink 同容错）。
        // 旧判「complete function token 否则整拒」翻案：仅未闭合尾函数收
        // 余串，函数名后的文法校验（实参型别/配额）不放宽。
        let args_str = if depth != 0 {
            value[args_start..].trim()
        } else {
            value[args_start..pos - 1].trim()
        };

        // 解析函数
        let func = parse_transform_function(name, args_str, font_size_px)?;
        if name.eq_ignore_ascii_case("translatez") {
            translatez_seen = true;
        }
        functions.push(func);
    }

    // R5174：translateZ 与逐点 z 变函数（rotateX/Y、非 z 轴 rotate3d、scale3d/scaleZ
    // 等）混用的列表整表按语法失效——基线（translateZ 无解析臂）本就整表不可解析；
    // 若放行到 2D 仿射管线的逐函数近似，代数等价的不同表述会投影出不同结果
    //（perspective-transforms-equivalence：rotateY(90)+tZ(250) 与
    // rotateZ(90)+rotateX(90)+tZ(250) 的 R3833 退化兜底对 rotY 归零、rotZ 幸存 →
    // 同页拆对）。恒定 z 平面列表（含 translateZ，父 perspective 折叠承接）与不含
    // translateZ 的列表（translate3d 混合等，基线本就可解析且双侧近似同相）不受影响。
    // R5175 豁免 perspective()：perspective(d) + 恒定 z 平面后缀恰为折叠形
    //（engine compute_transform_matrix_with_ref_box：s = d/(d−τ) 绕 transform-origin
    // 等比缩放，transform3d-perspective-006），等价表述投影一致；equivalence 拆对案形
    // 是 rotateX/Y 组合（无 perspective），不受豁免影响——perspective+rotateX+tZ
    //（preserve3d-and-flattening-001-ref）仍失效。
    if translatez_seen
        && functions
            .iter()
            .any(|f| !is_flat_plane_function(f) && !matches!(f, TransformFunction::Perspective(_)))
    {
        return None;
    }

    if functions.is_empty() {
        None
    } else {
        Some(TransformValue::List(functions))
    }
}

/// R5174：恒定 z 平面函数判定——父 perspective 折叠（engine paint/transform.rs
/// flat_plane_list_translate_z）与解析层 translateZ 混合列表有效性共用本判据：
/// 2D 仿射函数 + translate/translate3d（z 分量仅平移，平面恒定）可入；rotateX/
/// rotateY/rotate3d/perspective()/scale3d/scaleZ 等逐点 z 变函数不入（精确投影须
/// 真 3D 管线）。R5191：matrix3d 同样不入——其 z 面（a3/a7/a9/a10/a11/a12/a15）
/// 是否恒定须看参数值，保守按逐点 z 变处理（与 translateZ 混用整表失效 = 旧版
/// matrix3d 解析失败的现状语义，零回归）。
pub fn is_flat_plane_function(f: &TransformFunction) -> bool {
    matches!(
        f,
        TransformFunction::Translate(_, _)
            | TransformFunction::TranslateX(_)
            | TransformFunction::TranslateY(_)
            | TransformFunction::TranslateMixed(_, _, _, _)
            | TransformFunction::TranslateXMixed(_, _)
            | TransformFunction::TranslateYMixed(_, _)
            | TransformFunction::Translate3d(_, _, _)
            | TransformFunction::TranslateCalc(_, _, _, _, _)
            | TransformFunction::Rotate(_)
            | TransformFunction::RotateZ(_)
            | TransformFunction::Scale(_, _)
            | TransformFunction::ScaleX(_)
            | TransformFunction::ScaleY(_)
            | TransformFunction::Skew(_, _)
            | TransformFunction::Matrix(_, _, _, _, _, _)
    )
}

/// translate 属性槽 length-percentage 项（k38408）：纯 px/%（[`parse_len_or_pct`]
/// 原臂，`0%` 等 % 型字面保真——translate-parsing-computed `100px 0%` 语料）
/// 或有限混 px+% calc 二项叶——`calc(A ± B)` 顶层恰两异型 term（px/% 各
/// 一），op ∈ {+,-}；乘法/同型/嵌套函数不入门 fail-closed（css-values-4 §10.5
/// calc 混和形计算语法；与 engine 插值臂 animation::parse_lp_terms calc 分支
/// 同界）。calc 叶零项折叠为 Pure canonical（`calc(50px + 0%)` ≡ `50px`）。
/// https://drafts.csswg.org/css-values-4/#calc-notation
enum LpSlot {
    /// 纯型单值：(数值, 是否 %)。
    Pure(f64, bool),
    /// calc 混合双项：(px, %)，两项均非零。
    CalcMixed(f64, f64),
}

fn parse_lp_slot_terms(s: &str) -> Option<LpSlot> {
    if let Some((v, pct)) = parse_len_or_pct(s, None) {
        return Some(LpSlot::Pure(v, pct));
    }
    let t = s.trim();
    let inner = t.strip_prefix("calc(")?.strip_suffix(')')?.trim();
    // 叶内无嵌套括号（嵌套数学函数/嵌套 calc 不入门）。
    if inner.contains('(') || inner.contains(')') {
        return None;
    }
    let mut terms = inner.split_whitespace();
    let a = terms.next()?;
    let op = terms.next()?;
    let b = terms.next()?;
    if terms.next().is_some() {
        return None;
    }
    let term = |x: &str| -> Option<(f64, bool)> {
        if let Some(num) = x.strip_suffix('%') {
            let v: f64 = num.trim().parse().ok()?;
            return v.is_finite().then_some((v, true));
        }
        let v = parse_translate_length_number(x, None)?;
        v.is_finite().then_some((v, false))
    };
    let (av, ap) = term(a)?;
    let (bv, bp) = term(b)?;
    if ap == bp || !matches!(op, "+" | "-") {
        return None;
    }
    let (px, pct) = if ap { (bv, av) } else { (av, bv) };
    let px = if op == "-" { -px } else { px };
    if !px.is_finite() || !pct.is_finite() {
        return None;
    }
    // 零项折叠归 Pure canonical（同项丢弃语义，双零 calc 落 Simple(0,false)）。
    Some(if pct == 0.0 {
        LpSlot::Pure(px, false)
    } else if px == 0.0 {
        LpSlot::Pure(pct, true)
    } else {
        LpSlot::CalcMixed(px, pct)
    })
}

/// R4201（css-transforms-2 §individual-transforms）：`translate` 属性值解析——
/// `none | <length-percentage> [<length-percentage> <length>?]`。单值 = X（Y=0）；
/// Z 分量接受但 2D 投影忽略（同 translate3d 降级）。返回 Translate(tx, ty)（%
/// 分量经 Mixed 变体不可表达双轴混合 → 统一用 Translate 承载 px 数值，百分比
/// 分量按 0 处理由调用方…此处直接解出 px/百分比数值，混合 % 由
/// `TranslateMixed` 承载——individual 的 % 相对元素 border-box，消费方（matrix
/// 合成）已有 rect 上下文，故 % 值须保真 → 用 TranslateMixed/TranslateXMixed。
pub fn parse_individual_translate(value: &str) -> Option<TransformFunction> {
    let parts = split_transform_value_args(value.trim())?;
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    // R5193 字号归一仅限 transform 属性级联应用点；individual 属性维持数值直通（无驱动案）。
    let tx = parse_lp_slot_terms(parts.first()?)?;
    let ty = match parts.get(1) {
        Some(s) => parse_lp_slot_terms(s)?,
        None => LpSlot::Pure(0.0, false),
    };
    // 第三值 = Z（css-transforms-2 #translate-property：z 槽仅 <length>，% 非法）。
    // k38358r2：z 分量不再丢弃——纯 px 三值承载 Translate3d；xy 含 % 三值承载
    // Translate3dMixed（插值/gCS canonical 面，k38358 translate-interpolation 语料驱动）；
    // xy 任一 calc 混合叶承载 TranslateCalc（k38408，translate-composition 语料驱动）。
    let z = match parts.get(2) {
        Some(s) => {
            let (zv, zp) = parse_len_or_pct(s, None)?;
            if zp {
                return None;
            }
            Some(zv)
        }
        None => None,
    };
    // 槽形态：Simple 纯型单值（% 型字面保真）/ Mixed 混 px+% 双项。xy 任一
    // Mixed → 整值 TranslateCalc（Simple 槽按 flag 展开 (v,0)/(0,v)）；
    // 单值 calc 叶零项折叠后走原变体映射（`calc(50px + 0%)` ≡ `50px`）。
    enum Slot {
        Simple(f64, bool),
        Mixed(f64, f64),
    }
    let slot = |t: LpSlot| -> Slot {
        match t {
            LpSlot::Pure(v, pct) => Slot::Simple(v, pct),
            LpSlot::CalcMixed(px, pct) => Slot::Mixed(px, pct),
        }
    };
    match (slot(tx), slot(ty), z) {
        (Slot::Simple(tx, txp), Slot::Simple(ty, typ), z) => match (txp, typ, z) {
            (false, false, None) => Some(TransformFunction::Translate(tx, ty)),
            (false, false, Some(tz)) => Some(TransformFunction::Translate3d(tx, ty, tz)),
            (txp, typ, None) => Some(TransformFunction::TranslateMixed(tx, txp, ty, typ)),
            (txp, typ, Some(tz)) => Some(TransformFunction::Translate3dMixed(tx, txp, ty, typ, tz)),
        },
        (tx, ty, z) => {
            let ext = |s: Slot| -> (f64, f64) {
                match s {
                    Slot::Simple(v, pct) => {
                        if pct {
                            (0.0, v)
                        } else {
                            (v, 0.0)
                        }
                    }
                    Slot::Mixed(px, pct) => (px, pct),
                }
            };
            let (tx_px, tx_pct) = ext(tx);
            let (ty_px, ty_pct) = ext(ty);
            Some(TransformFunction::TranslateCalc(
                tx_px,
                tx_pct,
                ty_px,
                ty_pct,
                z.unwrap_or(0.0),
            ))
        }
    }
}

/// R4201：`rotate` 属性值解析——`none | <angle> | [x|y|z|<number>{3}] && <angle>`。
/// 裸 angle = RotateZ；`x <angle>` = RotateX；`y <angle>` = RotateY；
/// `<number>{3} <angle>` = Rotate3d。轴 + 角度以空白分隔（轴形式时 angle 必须存在）。
/// `sibling`：源元素 `(兄弟序, 兄弟总数)`（css-values-5 §tree-counting）——
/// 角度槽 tree-counting 叶（`calc(atan2(1, sibling-index()))` 型）随元素真值求值
///（k245 语料驱动）；None = 无 DOM 视图维持 fail-closed。
pub fn parse_individual_rotate(
    value: &str,
    font_size_px: Option<f64>,
    sibling: Option<(u64, u64)>,
) -> Option<TransformFunction> {
    let value = value.trim();
    // 裸数学函数整体为单个角度文法位（`rotate: atan2(0, 0)` 等多参形）——
    // 先于空白/逗号分词尝试：split_transform_value_args 会拆开函数实参表
    // （`atan2(0, 0)` 被误拆两段，落不进任何文法分支）。轴形式（`x acos(1)`）
    // 与四元组非数学函数，不进此快路径。
    // font_size_px：所属元素字号（真实 apply 面传 own_font_size_px，None =
    // parse 期 16px 默认口径）——`calc(90deg + 30deg * sign(40px - 2em))` 型
    // 槽位求值依元素字号（signs-abs-computed rotate 语料驱动）。
    if parse_math_function(value).is_some() {
        let angle = parse_angle_or_math(value, font_size_px, sibling)?;
        return Some(TransformFunction::RotateZ(angle));
    }
    let parts = split_transform_value_args(value)?;
    match parts.len() {
        1 => {
            // 裸 <angle>（parse_angle 接受纯数字 = deg 数值）或单轴关键字（非法）。
            let angle = parse_angle_or_math(parts[0], font_size_px, sibling)?;
            Some(TransformFunction::RotateZ(angle))
        }
        2 => {
            let axis = parts[0].trim().to_ascii_lowercase();
            let angle = parse_angle_or_math(parts[1], font_size_px, sibling)?;
            match axis.as_str() {
                "x" => Some(TransformFunction::RotateX(angle)),
                "y" => Some(TransformFunction::RotateY(angle)),
                "z" => Some(TransformFunction::RotateZ(angle)),
                _ => {
                    let n: f64 = parts[0].parse().ok()?;
                    Some(TransformFunction::Rotate3d(n, 0.0, 0.0, angle))
                }
            }
        }
        4 => {
            // R5192 口径对齐：分量文法位是纯 <number>，数学函数经
            // [`parse_transform_number`]（= [`parse_finite_number_math`]）——
            // 裸 `f64::parse` 使 `rotate3d(progress(21em, 1rem, 11em), …)`
            // 整体无效（progress-computed 钉面；css-values-5 §progress
            // progress() 恒产出 <number>，<number> 文法位合法）。
            let x = parse_transform_number(parts[0], font_size_px)?;
            let y = parse_transform_number(parts[1], font_size_px)?;
            let z = parse_transform_number(parts[2], font_size_px)?;
            let angle = parse_angle_or_math(parts[3], font_size_px, sibling)?;
            Some(TransformFunction::Rotate3d(x, y, z, angle))
        }
        _ => None,
    }
}

/// R4201：`scale` 属性值解析——`none | <number> [<number> <number>?]?`。
/// 单值 = 等比（sx=sy）；双值 = X Y；三值 Z 分量不改 2D 投影（同 scale3d 降级）。
/// `sibling`：源元素 `(兄弟序, 兄弟总数)`（css-values-5 §tree-counting）——
/// 数学函数形 tree-counting 叶（`calc(sin(pi * sibling-index()))` 型）随元素
/// 真值求值（k245 语料驱动）；None = 无 DOM 视图维持 fail-closed。
pub fn parse_individual_scale(
    value: &str,
    font_size_px: Option<f64>,
    sibling: Option<(u64, u64)>,
) -> Option<TransformFunction> {
    parse_individual_scale_with_metrics(value, font_size_px, None, None, sibling)
}

/// [`parse_individual_scale`] 的元素真值形（k312）：number 型 math 树求值随
/// root/lh 基准（progress-computed scale 链 lh/rex/rem 判例）。None = 无元素
/// 视图维持 16px 约定口径（rotate/transform 既有通道不穿线，挂账）。
pub fn parse_individual_scale_with_metrics(
    value: &str,
    font_size_px: Option<f64>,
    root_font_size_px: Option<f64>,
    line_height_px: Option<f64>,
    sibling: Option<(u64, u64)>,
) -> Option<TransformFunction> {
    let value = value.trim();
    // 裸数学函数整体为单个 <number> 文法位（`scale: round(1.4, 1)` 等多参形）——
    // 先于空白/逗号分词尝试（同 rotate 批注：分词会拆开函数实参表）。%-typed
    // math 树走 k302 % ≡ number÷100 通道（[`eval_pct_dimension_tree_value`]
    // 基准消解后 /100 归一；sign 内 % 否决面保持——None 回落 number 通道再拒）；
    // number 型树回落 k312 富基准求值（em/rem/lh/rex 叶随元素真值；六链判例），
    // 仍不可解再落 [`parse_finite_number_math`] 既有通道（sibling/
    // tree-counting 上下文零漂移，k301 槽位门）。
    // https://drafts.csswg.org/css-transforms-2/#individual-transforms
    if let Some(expr) = parse_math_function(value) {
        let n = super::types::eval_pct_dimension_tree_value(&expr, font_size_px, sibling)
            .map(|v| v / 100.0)
            .or_else(|| {
                // k312：number 型树富基准求值（文法门集在
                // parse_finite_number_math_with_metrics 内与旧径 byte 同形）。
                super::transform_helpers::parse_finite_number_math_with_metrics(
                    value,
                    font_size_px,
                    root_font_size_px,
                    line_height_px,
                    sibling,
                )
            })
            .or_else(|| parse_finite_number_math(value, font_size_px, sibling))?;
        return Some(TransformFunction::Scale(n, Some(n)));
    }
    let parts = split_transform_value_args(value)?;
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let sx = parse_scale_number_arg(parts.first()?, font_size_px)?;
    let sy = match parts.get(1) {
        Some(s) => parse_scale_number_arg(s, font_size_px)?,
        None => sx,
    };
    // k38358r2：3 值形存 Scale3d（此前 z 校验后丢弃——静态 gCS 斩 z 使
    // scale-interpolation inherit 对参考元素期望串失真、tick 中值尾 1 折叠
    // 过度收敛 54 P2F）。缺位补齐语义不变（y 缺 = x、z 缺不存 = 尾 1 折叠）。
    if let Some(z) = parts.get(2) {
        let sz = parse_scale_number_arg(z, font_size_px)?;
        return Some(TransformFunction::Scale3d(sx, sy, sz));
    }
    Some(TransformFunction::Scale(sx, Some(sy)))
}

/// 解析单个变换函数。
fn parse_transform_function(name: &str, args: &str, font_size_px: Option<f64>) -> Option<TransformFunction> {
    // CSS 关键字大小写不敏感（CSS Syntax §3.1）：`translatex`/`Translate`/`MATRIX` 等同 canonical-case。
    // R2295：修复 parse_transform 不 lowercase name → 非 canonical-case 函数名被丢（WPT transform 测试常用小写）。
    let name = name.to_ascii_lowercase();
    match name.as_str() {
        "translate" => {
            let parts = split_transform_value_args(args)?;
            if parts.len() > 2 {
                return None;
            }
            let (tx, txp) = parse_len_or_pct(parts.first()?, font_size_px)?;
            let (ty, typ) = match parts.get(1) {
                Some(p) => parse_len_or_pct(p, font_size_px)?,
                None => (0.0, false),
            };
            // 任一分量为 % → Mixed 变体（paint 期对 border-box 求值）；纯 px 走既有 Translate（零回归）。
            Some(if txp || typ {
                TransformFunction::TranslateMixed(tx, txp, ty, typ)
            } else {
                TransformFunction::Translate(tx, ty)
            })
        }
        "translatex" => {
            let parts = split_transform_value_args(args)?;
            if parts.len() != 1 {
                return None;
            }
            let (tx, txp) = parse_len_or_pct(parts.first()?, font_size_px)?;
            Some(if txp {
                TransformFunction::TranslateXMixed(tx, true)
            } else {
                TransformFunction::TranslateX(tx)
            })
        }
        "translatey" => {
            let parts = split_transform_value_args(args)?;
            if parts.len() != 1 {
                return None;
            }
            let (ty, typ) = parse_len_or_pct(parts.first()?, font_size_px)?;
            Some(if typ {
                TransformFunction::TranslateYMixed(ty, true)
            } else {
                TransformFunction::TranslateY(ty)
            })
        }
        "rotate" => {
            // CSS Values 4 §10.5：<angle> 文法位接受数学函数（`transform:
            // rotate(acos(1))`，wptfyi-css DC-2 values serialize 桶主驱动）——
            // 与 individual rotate 属性同走 parse_angle_or_math 求值口径。
            let angle = parse_angle_or_math(args, font_size_px, None)?;
            Some(TransformFunction::Rotate(angle))
        }
        "scale" => {
            let vals = parse_transform_scale_args(args, font_size_px)?;
            if vals.len() > 2 {
                return None;
            }
            let sx = vals.first().copied()?;
            let sy = vals.get(1).copied();
            Some(TransformFunction::Scale(sx, sy))
        }
        "scalex" => {
            let vals = parse_transform_scale_args(args, font_size_px)?;
            if vals.len() != 1 {
                return None;
            }
            let sx = vals.first().copied()?;
            Some(TransformFunction::ScaleX(sx))
        }
        "scaley" => {
            let vals = parse_transform_scale_args(args, font_size_px)?;
            if vals.len() != 1 {
                return None;
            }
            let sy = vals.first().copied()?;
            Some(TransformFunction::ScaleY(sy))
        }
        "skew" => {
            let vals = parse_transform_args(args)?;
            if vals.len() > 2 {
                return None;
            }
            let ax = vals.first().copied()?;
            let ay = vals.get(1).copied();
            Some(TransformFunction::Skew(ax, ay))
        }
        // R5008（css-transforms-1 §funcdef-skew-x / §funcdef-skew-y）：单轴 skew 函数。
        // 缺臂 → 未知函数使整个 transform list 按语法失效被丢弃（transform-percent-001
        // ~008 全列含 skewx(10deg) → 整体 no-op，mismatch notref 恒等判红）。矩阵面：
        // skewX(ax) = matrix(1, 0, tan(ax), 1, 0, 0) → Skew(ax, None)（helpers 层
        // b=tan(ay)=0, c=tan(ax)）；skewY(ay) = matrix(1, tan(ay), 0, 1, 0, 0) →
        // Skew(0, Some(ay))。角度语法与 rotate 系同源（parse_angle，unitless 0 合法）。
        "skewx" => {
            let ax = parse_angle(args)?;
            Some(TransformFunction::Skew(ax, None))
        }
        "skewy" => {
            let ay = parse_angle(args)?;
            Some(TransformFunction::Skew(0.0, Some(ay)))
        }
        "rotatex" => {
            let angle = parse_angle(args)?;
            Some(TransformFunction::RotateX(angle))
        }
        "rotatey" => {
            let angle = parse_angle(args)?;
            Some(TransformFunction::RotateY(angle))
        }
        "rotatez" => {
            let angle = parse_angle(args)?;
            Some(TransformFunction::RotateZ(angle))
        }
        "translate3d" => {
            let parts = split_top_level_comma_args(args)?;
            if parts.len() != 3 {
                return None;
            }
            let tx = parse_translate_length_number(parts[0], font_size_px)?;
            let ty = parse_translate_length_number(parts[1], font_size_px)?;
            let tz = parse_translate_length_number(parts[2], font_size_px)?;
            Some(TransformFunction::Translate3d(tx, ty, tz))
        }
        // R5174：translateZ(t) ≡ translate3d(0, 0, t)（css-transforms-1 §16）——解析层
        // 归一到 Translate3d 承载（此前无解析臂，整个 transform list 按语法失效被丢弃，
        // perspective-origin 族：子元素 translateZ 的透视缩放从未生效）。z 消费在
        // 父 perspective 投影（paint/transform.rs flat_plane_translate_z）。
        "translatez" => {
            let tz = parse_translate_length_number(args, font_size_px)?;
            Some(TransformFunction::Translate3d(0.0, 0.0, tz))
        }
        // R3832：scaleZ(sz) — 2D 投影恒等，但函数必须可解析（否则整个 transform list
        // 按语法失效被丢弃 → scaleX(2) scaleY(2) scaleZ(2) 整体不应用，transform3d-
        // scale-003 谱系）。
        "scalez" => {
            let parts = split_top_level_comma_args(args)?;
            if parts.len() != 1 {
                return None;
            }
            let sz = parse_scale_number_arg(parts[0], font_size_px)?;
            Some(TransformFunction::ScaleZ(sz))
        }
        "scale3d" => {
            let parts = split_top_level_comma_args(args)?;
            if parts.len() != 3 {
                return None;
            }
            let sx = parse_scale_number_arg(parts[0], font_size_px)?;
            let sy = parse_scale_number_arg(parts[1], font_size_px)?;
            let sz = parse_scale_number_arg(parts[2], font_size_px)?;
            Some(TransformFunction::Scale3d(sx, sy, sz))
        }
        "rotate3d" => {
            let parts = split_top_level_comma_args(args)?;
            if parts.len() != 4 {
                return None;
            }
            let x = parse_transform_number(parts[0], font_size_px)?;
            let y = parse_transform_number(parts[1], font_size_px)?;
            let z = parse_transform_number(parts[2], font_size_px)?;
            // CSS Values 4 §10.5：<angle> 文法位接受数学函数（与单参 rotate 臂同走
            // [`parse_angle_or_math`] 求值口径）——`rotate3d(progress(…), …,
            // calc(progress(…) * 2deg))` 第四参 calc 包裹 progress 被纯 parse_angle
            // 拒收，整个 transform 按语法失效丢弃（progress-computed rotate3d 案）。
            let angle = parse_angle_or_math(parts[3], font_size_px, None)?;
            Some(TransformFunction::Rotate3d(x, y, z, angle))
        }
        "perspective" => {
            // R5175：0 合法（csswg-drafts#6320 used value clamp 在绘制侧 d.max(1.0)）。
            // k38358r2：perspective(none) 合法（css-transforms-1 #funcdef-perspective）——
            // 承载 f64::INFINITY（倒数插值 1/d=0 恒等；串化见 computed_style guard）。
            if args.trim() == "none" {
                return Some(TransformFunction::Perspective(f64::INFINITY));
            }
            let val = parse_perspective_length_number(args)?;
            Some(TransformFunction::Perspective(val))
        }
        "matrix" => {
            let vals = parse_transform_number_args(args, font_size_px)?;
            if vals.len() != 6 {
                return None;
            }
            Some(TransformFunction::Matrix(
                vals[0], vals[1], vals[2], vals[3], vals[4], vals[5],
            ))
        }
        // R5191（css-transforms-2 §funcdef-matrix3d）：16 个纯 <number>（同 matrix，
        // 经 parse_transform_number；math 函数面跟随）。列主序 a1..a16 原样承载，
        // 语义解释（奇异/2D 投影/真 3D）在消费方 engine paint/transform.rs。
        "matrix3d" => {
            let vals = parse_transform_number_args(args, font_size_px)?;
            if vals.len() != 16 {
                return None;
            }
            let mut m = Box::new([0.0_f64; 16]);
            m.copy_from_slice(&vals);
            Some(TransformFunction::Matrix3d(m))
        }
        _ => None,
    }
}

/// 解析变换参数列表（逗号或空格分隔的数值）。
fn parse_transform_args(args: &str) -> Option<Vec<f64>> {
    let mut result = Vec::new();
    for part in split_transform_args(args)? {
        result.push(parse_css_number(part)?);
    }
    if result.is_empty() { None } else { Some(result) }
}

fn parse_transform_number_args(args: &str, font_size_px: Option<f64>) -> Option<Vec<f64>> {
    let mut result = Vec::new();
    for part in split_transform_args(args)? {
        result.push(parse_transform_number(part, font_size_px)?);
    }
    if result.is_empty() { None } else { Some(result) }
}

/// R5076：scale 族参数序列（逗号/空白分隔，各元为 `<number> | <percentage>`）。
fn parse_transform_scale_args(args: &str, font_size_px: Option<f64>) -> Option<Vec<f64>> {
    let mut result = Vec::new();
    for part in split_transform_args(args)? {
        result.push(parse_scale_number_arg(part, font_size_px)?);
    }
    if result.is_empty() { None } else { Some(result) }
}

fn parse_transform_number(value: &str, font_size_px: Option<f64>) -> Option<f64> {
    // https://drafts.csswg.org/css-transforms-1/#transform-functions
    // R5192：纯 <number> 面（matrix/matrix3d/rotate3d 分量/scale 回落）——带单位
    // token 拒绝（transform-matrix-008：matrix() 参数 <length>/<percentage> 为
    // 语法错误，整 transform 无效；旧 parse_css_number 先行臂剥 px/em/rem 返回
    // 原数使 matrix(…,50px,…) 被接受并平移）。length/angle 面各有专用解析器
    //（parse_translate_length_number/parse_angle），不经此处。
    parse_finite_number_math(value, font_size_px, None)
}

/// R5076（css-transforms-1 §funcdef-scale 系）：scale 族的参数语法为
/// `<number> | <percentage>`（% 同义 number/100）。仅 scale/scaleX/Y/Z/3d 与独立
/// `scale` 属性接受百分比；rotate3d 分量与 matrix 系仍纯 `<number>`
///（经 [`parse_transform_number`]）。`scale(50%, 75%)` 旧解析失败使整个 transform
/// 被丢弃（transform-scale-percent-001：应缩至 50×75 居中，旧渲原尺寸不缩放）。
/// 语法纯收紧：先前无效 → 现解析成功，`Scale(f64)` 语义面零新增变体。
fn parse_scale_number_arg(value: &str, font_size_px: Option<f64>) -> Option<f64> {
    if let Some(stripped) = value.trim().strip_suffix('%') {
        return parse_css_number(stripped).map(|n| n / 100.0);
    }
    // %-typed math 形（`calc(infinity * 100%)` 族）：scale 槽 % ≡ number÷100
    //（css-transforms-2 §5 scale 文法 `[<number>|<percentage>]{1,3}`＋「A
    // <percentage> is equivalent to a <number>」——百分数值合成基准消解后
    // /100 归一；±∞ 求值结果合法非 invalid（§10.10/§10.6，消费面 censor）。
    // calc-infinity-nan-computed scale 语料 5 形驱动（此前 eval 无基准
    // fail-closed 整值拒）。number 型 math 树仍走下方 number 通道不变。
    // https://drafts.csswg.org/css-transforms-2/#individual-transforms
    if let Some(expr) = parse_math_function(value) {
        if let Some(v) = super::types::eval_pct_dimension_tree_value(&expr, font_size_px, None) {
            return Some(v / 100.0);
        }
    }
    parse_transform_number(value, font_size_px)
}

/// `<angle>` 文法位接受顶层 L4 数学函数（CSS Values 4 §10.5：math function 可用于
/// 对应类型文法位）。[`parse_angle`] 快路径 + math 求值：含角度产出函数
///（asin/acos/atan/atan2，wptfyi-css DC-2 values trig 桶主驱动——WPT
/// acos-asin-atan-atan2-computed 以 `rotate: acos(1)` 形态驱动）的式子结果为
/// 弧度 → 度；纯 number 式按度直读（与 [`parse_css_number`] unitless 宽容口径
/// 一致）。角度单位算术（`calc(45deg + 1turn)`）CalcParser 尚不支持——FIXME 挂账。
/// `sibling`：源元素 `(兄弟序, 兄弟总数)`（css-values-5 §tree-counting）——
/// 角度槽 tree-counting 叶随元素真值求值（k245 individual rotate 语料驱动）；
/// None = 无 DOM 视图维持 fail-closed。
fn parse_angle_or_math(s: &str, font_size_px: Option<f64>, sibling: Option<(u64, u64)>) -> Option<f64> {
    if let Some(angle) = parse_angle(s) {
        return Some(angle);
    }
    // CSS Values 4 §10.5：asin/acos/atan 实参仅 <number>——角度叶在 CalcParser
    // parse 期已 Number 化，型别在字符串面拒绝（`atan(45deg)` invalid 面）。
    if inverse_trig_arg_has_angle_unit(s) {
        return None;
    }
    let expr = parse_math_function(s)?;
    // <angle> 文法位不容 <length> 混入：长度叶使 acos(1px)/atan2(0, 1px)/
    // calc(10px) 类式子整体无效（CSS Values 4 §10.5 型别一致；calcExpr 角度
    // parse 期 Number 化，Length 是唯一非法叶型）。
    if calc_expr_has_length(&expr) {
        return None;
    }
    // <angle> 槽亦不 admit <percentage>——sign/abs 擦除使上方 has_length 门
    // 对实参内 % 叶失明（§10.5），percentage-without-context
    // `rotate: calc(sign(50%) * 1deg)` should-not-set 语料钉面。
    // https://drafts.csswg.org/css-values-4/#percentage-value
    if super::types::calc_expr_has_percentage_leaf(&expr) {
        return None;
    }
    // <angle> 槽型别门（css-values-4 §8.1 型别检查 + §comp-func 聚合函数型别
    // 一致性）：角度叶在 CalcParser parse 期已 Number 化——聚合形
    //（min/max/clamp）树级全退化 Number，`min(0deg, 90deg)`（valid）与
    // `min(1deg, 0)`（invalid）树同构无法区分，须 raw 串级复裁
    //（[`angle_slot_aggregate_math_valid`]：实参词元一致性 + number-result
    // 包裹角度 provenance）。无聚合纯 number 式（`calc(45)`）维持文法位
    // unitless 宽容放行。minmax-angle-invalid 语料钉面
    //（`min(0)`/`min(1deg, 0)`/`max(0)`/`max(1deg, 0)`）。
    // https://drafts.csswg.org/css-values-4/#calc-type-checking
    match super::calc_expr_math_type(&expr) {
        CalcMathType::Angle => {}
        CalcMathType::Number
            if !super::types::calc_expr_has_aggregate_node(&expr) || angle_slot_aggregate_math_valid(s) => {}
        _ => return None,
    }
    // <angle> 槽型别门：sin/cos/tan 产出 <number>（§10.5）——式子含三角调用
    // 而无 <angle> 产出 provenance（反三角/atan2 或 trig 实参外角度叶）时，
    // 按度直读即违反槽型别：`rotate(tan(45deg ))` invalid 案驱动（WPT
    // sin-cos-tan-invalid；tan(45deg) 求值 0.999 无量纲，直读成 0.999deg）。
    // 纯 number 式（`calc(45)`）维持 unitless 宽容口径，不在此收紧。
    if span_has_number_result_trig(s) && !calc_expr_has_angle_result(&expr) && !span_has_top_level_angle_unit(s) {
        return None;
    }
    // 与 number 槽 [`parse_finite_number_math`] 同走 [`eval_calc_with_default_font`]
    // 求值口径——`eval_calc(&expr, None)` 无 em/rem 基准，angle 槽 `calc(progress(11em,
    // 1rem, 11em) * 2deg)` 型 length 叶求值 None → 整 transform 按语法失效丢弃
    //（progress-computed rotate3d 案 X 探针钉面；calc_expr_has_length 已放行
    // progress 节点，实参内 em 叶到 eval 才需要基准）。
    let value = super::types::eval_calc_with_font(&expr, font_size_px, sibling)?;
    // 弧度 → 度的双 provenance（与 [`fold_math_specified`] Angle 臂同形）：
    // ①角度产出函数；②trig 实参外角度单位叶（parse_atom 把 `180deg` 平叶
    // Number 化为弧度，`calc(180deg)` 缺 ② 会折成 3.14159deg）。
    let deg = if calc_expr_has_angle_result(&expr) || span_has_top_level_angle_unit(s) {
        value.to_degrees()
    } else {
        value
    };
    // CSS Values 4 §10.10：NaN 与 ±∞ 求值结果均合法非 invalid（serialize
    // `calc(NaN * 1deg)` / `calc(infinity * 1deg)` canonical；WPT
    // calc-infinity-nan-serialize-angle 页 8F 驱动）。used/computed 期 censor
    //（IACVT）由消费面（矩阵求值 NaN）承担，specified 级不再拒收。
    Some(deg)
}

// ── <angle> 槽聚合调用串级型别复裁 ──────────────────────────────────────

/// k301 bin 指纹（DCE 防剥课：#[used] static，strings 可验）——math 函数
/// 槽位 type 校验 face（聚合串级复裁 + validate 域门接口）。
#[used]
#[allow(dead_code)]
static K301_MATHSLOT_TYPE_FACE: [u8; 25] = *b"ZW-K301-MATHSLOT-TYPE-FA0";

/// k302 bin 指纹（同上 DCE 防剥课）——transform 槽 %-typed math face：
/// scale number 槽 %≡number/100（css-transforms-2 §5/§12.1）＋translate
/// <length-percentage> 有限 % 保形/±∞ 落 px ＋ EOF 截断隐式闭合
///（CSS Syntax §5.3.9）＋ eval_pct_dimension_tree_value 求值通道。
#[used]
#[allow(dead_code)]
static K302_PCT_MATH_SLOT_FACE: [u8; 25] = *b"ZW-K302-PCT-MATH-SLOT-FA0";

/// 聚合函数调用词元（名前非 ident 字符防 `xmin(` 误命中）。
const AGG_CALL_TOKENS: [&str; 3] = ["min(", "max(", "clamp("];

/// 聚合实参分类结果。
#[derive(Clone, Copy, PartialEq, Eq)]
enum AggArgKind {
    /// 实参带角度单位词元（或内嵌全角度聚合）。
    Angle,
    /// 实参为无单位数字式（或内嵌全 number 聚合）。
    Number,
}

/// t 整体恰为一个函数调用（trim 后 `name(args)` 括号平衡闭合至尾）时返回
/// (函数名, 实参串)；名须纯字母/连字符（`2 + min(...)` 非整体调用）。
fn whole_fn_call_span(t: &str) -> Option<(&str, &str)> {
    let open = t.find('(')?;
    let name = t[..open].trim();
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-') {
        return None;
    }
    let bytes = t.as_bytes();
    let mut depth = 0i32;
    for (i, &b) in bytes.iter().enumerate().skip(open) {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return if i == t.len() - 1 {
                        Some((name, &t[open + 1..i]))
                    } else {
                        None
                    };
                }
            }
            _ => {}
        }
    }
    None
}

/// lower 内聚合调用的全部跨度（含嵌套：父调用实参串内递归），元组
/// (调用跨度, 父实参串)。不平衡调用（上层 parse 已拒）跳过。
fn collect_agg_call_spans<'a>(lower: &'a str, parent: &'a str, out: &mut Vec<(&'a str, &'a str)>) {
    let bytes = lower.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let hit = AGG_CALL_TOKENS.iter().find(|tok| {
            lower[i..].starts_with(*tok)
                && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'-' || bytes[i - 1] == b'_'))
        });
        let Some(tok) = hit else {
            i += 1;
            continue;
        };
        // 平衡括号取调用跨度
        let open = i + tok.len() - 1;
        let mut depth = 1usize;
        let mut j = open + 1;
        while j < bytes.len() && depth > 0 {
            match bytes[j] {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            j += 1;
        }
        if depth != 0 {
            i += tok.len();
            continue;
        }
        let span = &lower[i..j];
        out.push((span, parent));
        // 嵌套递归：实参串为子代 parent
        let args = &lower[i + tok.len()..j - 1];
        if args.contains('(') {
            collect_agg_call_spans(args, args, out);
        }
        i = j;
    }
}

/// 聚合调用实参级一致性裁决（css-values-4 §comp-func 参数计算型别一致）：
/// 逐实参分类（[`classify_agg_arg`]），角度/number 混参 → None；全角度或全
/// number → 对应分类；空实参段 None。
fn aggregate_call_kind(span: &str) -> Option<AggArgKind> {
    let (_, args) = whole_fn_call_span(span)?;
    let parts = split_top_level_commas(args)?;
    let mut kind: Option<AggArgKind> = None;
    for p in &parts {
        let k = classify_agg_arg(p)?;
        match kind {
            None => kind = Some(k),
            Some(prev) if prev == k => {}
            Some(_) => return None,
        }
    }
    kind
}

/// 聚合实参分类：整体聚合调用递归裁决；内嵌聚合因子（calc 体
/// `min(1deg, 2deg) + 5deg`）先裁内层一致性、型别并入整体词元分类；毒叶
///（%）恒拒；其余按数字后缀单位词元分类（[`classify_number_unit_tokens`]）。
fn classify_agg_arg(arg: &str) -> Option<AggArgKind> {
    let t = arg.trim();
    if t.is_empty() {
        return None;
    }
    // 整体聚合调用（`min(1deg, 2deg)` 因子位）→ 聚合层递归裁决
    if let Some((name, _)) = whole_fn_call_span(t) {
        let nl = name.to_ascii_lowercase();
        if AGG_CALL_TOKENS.iter().any(|tok| tok.trim_end_matches('(') == nl) {
            return aggregate_call_kind(t);
        }
    }
    let lower = t.to_ascii_lowercase();
    // 内嵌聚合因子：先裁内层一致性，型别并入整体词元分类
    let mut nested = Vec::new();
    collect_agg_call_spans(&lower, &lower, &mut nested);
    for (span, _) in &nested {
        aggregate_call_kind(span)?;
    }
    // % 叶：angle 槽无解析语境（css-values-4 §percentage-value）
    if lower.contains('%') {
        return None;
    }
    classify_number_unit_tokens(&lower)
}

/// 数字后缀单位词元分类：角度单位 → Angle；其他单位叶（length/time/
/// resolution/flex 等）恒 invalid 拒；无单位数字不覆盖已有角度证据
///（实参内 `1deg + 0` 的字面 0 宽容方向；聚合实参间混型由上层并判）。
fn classify_number_unit_tokens(lower: &str) -> Option<AggArgKind> {
    const ANGLE_UNITS: [&str; 4] = ["deg", "grad", "rad", "turn"];
    let b = lower.as_bytes();
    let mut i = 0usize;
    let mut kind: Option<AggArgKind> = None;
    while i < b.len() {
        let num_start = b[i].is_ascii_digit()
            || (b[i] == b'.' && i + 1 < b.len() && b[i + 1].is_ascii_digit())
            || ((b[i] == b'+' || b[i] == b'-' || b[i] == b'.')
                && i + 1 < b.len()
                && (b[i + 1].is_ascii_digit() || b[i + 1] == b'.'));
        if !num_start {
            // ident 词元段：CSS number 关键词（infinity/-infinity/NaN，大小写
            // 任意）贡献 number 证据（css-values-4 §10.10 关键词型别）；
            // 其余 ident（函数名/关键字）忽略
            if b[i].is_ascii_alphabetic() || b[i] == b'-' {
                let start = i;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'-' || b[i] == b'_') {
                    i += 1;
                }
                let word = lower[start..i].trim_start_matches('-');
                if (word == "infinity" || word == "nan") && kind.is_none() {
                    kind = Some(AggArgKind::Number);
                }
            } else {
                i += 1;
            }
            continue;
        }
        // 数字段（小数）
        i += 1;
        while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
            i += 1;
        }
        // 指数段（1e3 / 1e-3）
        if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
            let mut k = i + 1;
            if k < b.len() && (b[k] == b'+' || b[k] == b'-') {
                k += 1;
            }
            if k < b.len() && b[k].is_ascii_digit() {
                i = k;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
            }
        }
        // 单位后缀 ident
        let suf_start = i;
        while i < b.len() && (b[i].is_ascii_alphabetic() || b[i] == b'-') {
            i += 1;
        }
        if i > suf_start {
            let suf = &lower[suf_start..i];
            if ANGLE_UNITS.contains(&suf) {
                kind = Some(AggArgKind::Angle);
            } else {
                return None;
            }
        } else if kind.is_none() {
            kind = Some(AggArgKind::Number);
        }
    }
    kind
}

/// <angle> 槽聚合调用串级复裁总入口：全部（含嵌套）聚合调用实参一致性
///（§comp-func）+ 全 number 聚合的包裹角度 provenance——聚合调用跨度剜除
/// 后的父实参串剩余须含角度词元：`calc(min(1) * 1deg)` 的 number·angle=
/// Angle 因子放行；`rotate(min(0))` 直居槽位与 `calc(min(1))` 无角度剩余的
/// number 结果不享受文法位 unitless 宽容（宽容是文法级规则只适用字面值，
/// §8.1 型别检查）拒。
/// https://drafts.csswg.org/css-values-4/#comp-func
fn angle_slot_aggregate_math_valid(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    let mut spans = Vec::new();
    collect_agg_call_spans(&lower, &lower, &mut spans);
    for (span, parent) in &spans {
        match aggregate_call_kind(span) {
            None => return false,
            Some(AggArgKind::Number) => {
                // 包裹角度 provenance 只裁顶层聚合（parent 即整式 lower）：
                // number 结果流入 angle 槽是否享受文法位宽容是 calc 表达式级
                // 问题；嵌套聚合（`max(NaN, min(0,10))` 内层 min）的结果被
                // 外层聚合消费，其本地父串（外层实参串）剜除后未必剩角度词
                // 元——`rotate(calc(1deg * max(NaN, min(0,10))))` 语料判例
                // 驱动（calc-infinity-nan-serialize-angle；外层 provenance
                // 由 `1deg *` 因子提供）。span/parent 同源 lower 子切片，
                // len 比对即顶层判据。
                if parent.len() != lower.len() {
                    continue;
                }
                // 父串剜除聚合跨度后的剩余含角度词元？（span/parent 同源
                // lower 子切片，指针差即字节偏移）
                let off = span.as_ptr() as usize - parent.as_ptr() as usize;
                let mut rest = String::with_capacity(parent.len() - span.len());
                rest.push_str(&parent[..off]);
                rest.push_str(&parent[off + span.len()..]);
                if !super::serialize_math::span_has_top_level_angle_unit(rest.trim()) {
                    return false;
                }
            }
            Some(AggArgKind::Angle) => {}
        }
    }
    true
}

/// <angle> 槽 math 值型别级判决（validate 写面域门跨 crate 接口）：字面角度
/// 恒真；math 形过 % 叶拒（css-values-4 §percentage-value）+ 型别门（Angle
/// 产出、无聚合 number 宽容、聚合串级复裁通过）。与 [`parse_angle_or_math`]
/// 的差异：不做 <length> 叶门与 trig number-result 门、不做数值 eval——
/// `oblique calc(sign(1rem - 1px) * 10deg)` 形实参内 length/sign 叶经
/// sign 擦除后由 computed 期 font ctx 求值（font-style-sign-function 语料
/// 钉面），validate 级无 font 基准，em/容器单位 math 形放行 store。
pub fn angle_slot_math_value_valid(s: &str) -> bool {
    if parse_angle(s).is_some() {
        return true;
    }
    let Some(expr) = parse_math_function(s) else {
        return false;
    };
    if super::types::calc_expr_has_percentage_leaf(&expr) {
        return false;
    }
    match super::calc_expr_math_type(&expr) {
        CalcMathType::Angle => true,
        CalcMathType::Number => {
            !super::types::calc_expr_has_aggregate_node(&expr) || angle_slot_aggregate_math_valid(s)
        }
        _ => false,
    }
}

/// 按逗号/空白拆分 translate 参数为原始 token（保留 `%` 后缀供 [`parse_len_or_pct`] 判定）。
/// 分隔符只认**括号外**的逗号/空白——函数实参表内的逗号/空白不参与分词：
/// `rotate: progress(21em, 1rem, 11em) …` 四元组数学分量位、`scale:
/// calc(min(1, 2))` 型实参依赖完整 token（depth-0 盲拆把实参表撕成垃圾
/// token，整体无效——individual rotate progress-computed 钉面）。
/// 逗号段语义与旧实现一致：顶层逗号分隔的段 trim 后判空，空段（`1,,2`
/// / `,1` / 尾逗号 / 纯空白段）拒收。
fn split_transform_value_args(args: &str) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start: Option<usize> = None;
    let mut piece_has_token = false;
    let mut saw_top_comma = false;
    for (i, ch) in args.char_indices() {
        match ch {
            '(' => {
                depth += 1;
                start.get_or_insert(i);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                start.get_or_insert(i);
            }
            c if c.is_whitespace() && depth == 0 => {
                if let Some(s) = start.take() {
                    parts.push(&args[s..i]);
                    piece_has_token = true;
                }
            }
            ',' if depth == 0 => {
                // 空段判据：既无已推 token 也无待推 token（`,1` / `1,,2`）。
                if start.is_none() && !piece_has_token {
                    return None;
                }
                if let Some(s) = start.take() {
                    parts.push(&args[s..i]);
                }
                piece_has_token = false;
                saw_top_comma = true;
            }
            _ => {
                start.get_or_insert(i);
            }
        }
    }
    if let Some(s) = start {
        parts.push(&args[s..]);
        piece_has_token = true;
    }
    // 尾逗号空段拒收（`1,2,` → 末段空）。
    if saw_top_comma && !piece_has_token {
        return None;
    }
    if parts.is_empty() { None } else { Some(parts) }
}

/// 解析 translate 分量：返回 `(数值, 是否百分比)`。`%` 保留原数（paint 期对 border-box 求值），
/// 其余长度走 translate 专用 length parser，避免污染 angle/scale/matrix grammar。
/// driving: R2294 transform `translate(%)`。
fn parse_len_or_pct(s: &str, font_size_px: Option<f64>) -> Option<(f64, bool)> {
    let s = s.trim();
    if let Some(num) = s.strip_suffix('%') {
        let value = num.trim().parse::<f64>().ok()?;
        value.is_finite().then_some((value, true))
    } else {
        // %-typed math 形（`calc(infinity * 100%)` 族）：translate 槽
        // <length-percentage>（css-transforms-2 §5）——有限百分数值保 %
        // 语义（resolved value 是 computed value，gcs 含 %——spec Note）；
        // ±∞ 落 px（∞%×任意有限 reference box ≡ ±∞px 数学恒真，无需盒
        // 真值；gcs format_num i64 饱和出有限读数）；NaN 拒（fail-closed，
        // 语料无 NaN translate 行）。混 px+% 有限形不入门（parse 期无
        // reference box 不可绝对化；individual translate 槽经
        // [`parse_lp_slot_terms`] calc 二项叶通道双项承载）。
        // https://drafts.csswg.org/css-transforms-2/#individual-transforms
        if let Some(expr) = parse_math_function(s) {
            if let Some(v) = super::types::eval_pct_dimension_tree_value(&expr, font_size_px, None) {
                if v.is_nan() {
                    return None;
                }
                return Some(if v.is_finite() { (v, true) } else { (v, false) });
            }
        }
        Some((parse_translate_length_number(s, font_size_px)?, false))
    }
}

fn parse_translate_length_number(s: &str, font_size_px: Option<f64>) -> Option<f64> {
    if matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return None;
    }
    if let Some(length) = parse_length(s) {
        let value = match length {
            // R5193：有字号上下文时 em 按所属元素字号绝对化（css-transforms-1
            // #transform-property computed value）；无上下文路径维持数值直通。
            LengthValue::Em(v) => match font_size_px {
                Some(font) => v * font,
                None => v,
            },
            LengthValue::Px(v)
            | LengthValue::Ex(v)
            | LengthValue::Rex(v)
            | LengthValue::Cap(v)
            | LengthValue::Rcap(v)
            | LengthValue::Rem(v)
            | LengthValue::Vh(v)
            | LengthValue::Vw(v)
            | LengthValue::Vmin(v)
            | LengthValue::Vmax(v)
            | LengthValue::Ch(v)
            | LengthValue::Rch(v)
            | LengthValue::Ic(v)
            | LengthValue::Ric(v) => v,
            _ => return None,
        };
        return value.is_finite().then_some(value);
    }
    parse_css_number(s)
}

fn parse_perspective_length_number(s: &str) -> Option<f64> {
    // perspective() 函数面维持数值直通（R5193 归一限 translate 系，无驱动案）。
    let value = parse_translate_length_number(s, None)?;
    // R5175（css-transforms-2 §funcdef-perspective + csswg-drafts#6320）：0 为合法声明
    //（<length [0,∞)>），used value clamp 到 1px 在绘制侧折叠层（d.max(1.0)）——CSSOM
    // 保真存储原值。负值语法无效维持拒绝。
    (value >= 0.0).then_some(value)
}

/// 解析 CSS 数值（可能带 px/deg/grad/rad/turn 等单位）。
///
/// 返回原始数值（px 直接返回数值，角度转为度数）。CSS 单位大小写不敏感（CSS Values §）。
/// 注意：grad 须在 rad 之前判定（"Xgrad" 后缀含 "rad"）。
fn parse_css_number(s: &str) -> Option<f64> {
    let lower = s.trim().to_ascii_lowercase();
    let value = if let Some(n) = lower.strip_suffix("deg") {
        n.trim().parse::<f64>().ok()
    } else if let Some(n) = lower.strip_suffix("grad") {
        // 400grad = 360deg → 1grad = 0.9deg
        n.trim().parse::<f64>().ok().map(|g| g * 0.9)
    } else if let Some(n) = lower.strip_suffix("turn") {
        n.trim().parse::<f64>().ok().map(|t| t * 360.0)
    } else if let Some(n) = lower.strip_suffix("rad") {
        n.trim().parse::<f64>().ok().map(|r| r.to_degrees())
    } else if let Some(n) = lower
        .strip_suffix("rem")
        .or_else(|| lower.strip_suffix("px"))
        .or_else(|| lower.strip_suffix("em"))
    {
        // https://drafts.csswg.org/css-values-4/#lengths
        n.trim().parse::<f64>().ok()
    } else {
        lower.parse::<f64>().ok()
    }?;
    value.is_finite().then_some(value)
}

/// 解析角度值（返回度数）。
fn parse_angle(s: &str) -> Option<f64> {
    parse_css_number(s)
}

// ── CSS Gradient 值类型 ──────────────────────────────────────────────

/// CSS 渐变方向。
#[derive(Debug, Clone, PartialEq)]
pub enum GradientDirection {
    /// 角度（度数）。
    Angle(f64),
    /// to top。
    ToTop,
    /// to bottom。
    ToBottom,
    /// to left。
    ToLeft,
    /// to right。
    ToRight,
    /// to top left / to left top。
    ToTopLeft,
    /// to top right / to right top。
    ToTopRight,
    /// to bottom left / to left bottom。
    ToBottomLeft,
    /// to bottom right / to right bottom。
    ToBottomRight,
}

/// CSS 渐变色标。
#[derive(Debug, Clone, PartialEq)]
pub struct GradientColorStop {
    /// 颜色值。
    pub color: ColorValue,
    /// 位置提示（百分比或长度），如 `50%`、`10px`。
    pub position: Option<LengthValue>,
}

/// CSS Color 4 渐变颜色插值色彩空间（`gradient in <colorspace>`，R2289）。
///
/// 与 `render-foundation::primitive::GradientColorSpace` 对应；engine 负责映射。
/// 渲染端 wide-gamut/hsl/hwb/xyz* 一律回退 Srgb（无色彩管理管线，R2288 口径不变）；
/// g42 起解析模型保留 hsl/hwb/xyz-d50/xyz-d65 身份供 computed 序列化保真
///（css-images gradient-interpolation-method-computed oracle），display-p3/a98-rgb/
/// rec2020/prophoto-rgb 与未知空间仍解析期归一 Srgb。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorInterpolationSpace {
    /// gamma 编码 sRGB（默认）。
    #[default]
    Srgb,
    /// 线性光 sRGB。
    SrgbLinear,
    /// CIE Lab。
    Lab,
    /// OKLab。
    Oklab,
    /// CIE LCH（极坐标）。
    Lch,
    /// OKLCH（极坐标）。
    Oklch,
    /// HSL（极坐标，css-color-4 §12.2 色相法合法）。渲染回退 Srgb（R2288）。
    Hsl,
    /// HWB（极坐标）。渲染回退 Srgb（R2288）。
    Hwb,
    /// XYZ D50（Bradford 适应）。渲染回退 Srgb（R2288）。
    XyzD50,
    /// XYZ D65（`in xyz`/`in xyz-d65`）。渲染回退 Srgb（R2288）。
    XyzD65,
}

/// 极坐标色彩空间（LCH/OKLCH）的色相插值法（CSS Color 4 §13.5）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorHueMethod {
    /// `shorter hue`（默认，短弧）。
    #[default]
    Shorter,
    /// `longer hue`。
    Longer,
    /// `increasing hue`。
    Increasing,
    /// `decreasing hue`。
    Decreasing,
}

/// CSS Color 4 渐变颜色插值配置：色彩空间 + （极坐标时）色相插值法。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ColorInterpolation {
    /// 插值色彩空间。
    pub space: ColorInterpolationSpace,
    /// 色相插值法（仅极坐标空间有意义）。
    pub hue: ColorHueMethod,
}

/// 渐变声明值串化原料（css-images-4
/// [§serializing-gradients](https://drafts.csswg.org/css-images-4/#serializing-gradients)
/// 的 as-written 片段）：解析期捕获原文，串化期按 canonical 序重排（配置前置、
/// `in <method>` 后置），色标段原样透传（FIXME: 色标级 canonical——颜色/位置
/// 逐 token 归一——归 computed 串化刀，本切片仅配置序 + 方法归一）。
#[derive(Debug, Clone, PartialEq)]
pub struct GradientSpecifiedParts {
    /// 方向/形状配置原文（`in` 子句剥离后；None = 首参为色标或无配置）。
    pub head: Option<Box<str>>,
    /// 色标段原文（含 interpolation hint 站，顶层逗号已归一 `, `、参数内空白归一）。
    pub body: Box<str>,
    /// 已识别 `in <method>` 的 canonical 文本（含 `in ` 前缀、shorter hue 缺省
    /// 省略、xyz→xyz-d65 别名展开）；None = 无 `in` 子句或空间未识别（未识别
    /// → 整值串化 passthrough，R2288 保渐变渲染语义不变）。
    pub method: Option<Box<str>>,
}

/// CSS linear-gradient() 值。
#[derive(Debug, Clone, PartialEq)]
pub struct LinearGradient {
    /// 渐变方向，默认为 to bottom。
    pub direction: GradientDirection,
    /// 色标列表。
    pub stops: Vec<GradientColorStop>,
    /// 是否为 repeating-linear-gradient。
    pub repeating: bool,
    /// 颜色插值配置（CSS Color 4 `in <colorspace>`）。默认 Srgb = 既有行为。
    pub interpolation: ColorInterpolation,
    /// 声明值串化原料（程序化构造为 None → 串化 passthrough）。
    pub specified: Option<GradientSpecifiedParts>,
}

/// CSS radial-gradient 形状。
#[derive(Debug, Clone, PartialEq)]
pub enum RadialShape {
    /// circle。
    Circle,
    /// ellipse。
    Ellipse,
}

/// CSS radial-gradient 尺寸。
#[derive(Debug, Clone, PartialEq)]
pub enum RadialSize {
    /// closest-side。
    ClosestSide,
    /// farthest-side。
    FarthestSide,
    /// closest-corner。
    ClosestCorner,
    /// farthest-corner（默认）。
    FarthestCorner,
    /// 明确的半径值。
    Length(LengthValue),
}

/// CSS radial-gradient() 值。
#[derive(Debug, Clone, PartialEq)]
pub struct RadialGradient {
    /// 形状，默认为 ellipse。
    pub shape: RadialShape,
    /// 尺寸，默认为 farthest-corner。
    pub size: RadialSize,
    /// 中心位置 X，默认为 center (50%)。
    pub position_x: LengthValue,
    /// 中心位置 Y，默认为 center (50%)。
    pub position_y: LengthValue,
    /// 色标列表。
    pub stops: Vec<GradientColorStop>,
    /// 是否为 repeating-radial-gradient。
    pub repeating: bool,
    /// 颜色插值配置（CSS Color 4 `in <colorspace>`）。
    pub interpolation: ColorInterpolation,
    /// 声明值串化原料（程序化构造为 None → 串化 passthrough）。
    pub specified: Option<GradientSpecifiedParts>,
}

/// CSS conic-gradient() 值。
#[derive(Debug, Clone, PartialEq)]
pub struct ConicGradient {
    /// 起始角度（度数），默认为 0。
    pub from_angle: f64,
    /// 中心位置 X，默认为 center (50%)。
    pub position_x: LengthValue,
    /// 中心位置 Y，默认为 center (50%)。
    pub position_y: LengthValue,
    /// 色标列表。
    pub stops: Vec<GradientColorStop>,
    /// 是否为 repeating-conic-gradient。
    pub repeating: bool,
    /// 颜色插值配置（CSS Color 4 `in <colorspace>`）。
    pub interpolation: ColorInterpolation,
    /// 声明值串化原料（程序化构造为 None → 串化 passthrough）。
    pub specified: Option<GradientSpecifiedParts>,
}

/// CSS 渐变值（所有渐变类型的统一表示）。
#[derive(Debug, Clone, PartialEq)]
pub enum GradientValue {
    /// linear-gradient() / repeating-linear-gradient()。
    Linear(LinearGradient),
    /// radial-gradient() / repeating-radial-gradient()。
    Radial(RadialGradient),
    /// conic-gradient() / repeating-conic-gradient()。
    Conic(ConicGradient),
}

/// 解析 CSS 渐变值。
///
/// 支持格式：
/// - `linear-gradient(direction, color-stop1, color-stop2, ...)`
/// - `radial-gradient(shape size at position, color-stop1, ...)`
/// - `conic-gradient(from angle at position, color-stop1, ...)`
/// - 以及对应的 repeating- 变体。
pub fn parse_gradient(value: &str) -> Option<GradientValue> {
    let value = value.trim();

    let (func_name, inner) = split_function_call(value)?;

    match func_name.to_ascii_lowercase().as_str() {
        "linear-gradient" => parse_linear_gradient_inner(inner, false),
        "repeating-linear-gradient" => parse_linear_gradient_inner(inner, true),
        "radial-gradient" => parse_radial_gradient_inner(inner, false),
        "repeating-radial-gradient" => parse_radial_gradient_inner(inner, true),
        "conic-gradient" => parse_conic_gradient_inner(inner, false),
        "repeating-conic-gradient" => parse_conic_gradient_inner(inner, true),
        _ => None,
    }
}

/// 将函数调用拆分为 (函数名, 括号内内容)。
fn split_function_call(value: &str) -> Option<(String, &str)> {
    let paren_pos = value.find('(')?;
    let name = &value[..paren_pos];
    if !value.ends_with(')') {
        return None;
    }
    let inner = &value[paren_pos + 1..value.len() - 1];
    Some((name.to_string(), inner))
}

/// 渐变首参 `in <method>` 剥离结果。
struct HintStrip {
    /// 剥离后的方向/形状配置原文（None = 纯 `in` 子句或未命中 `in`）。
    head: Option<Box<str>>,
    /// 插值空间（渲染语义；wide-gamut/未知空间回退 Srgb，既有 R2288 口径不变）。
    space: ColorInterpolationSpace,
    /// 色相插值法（仅极坐标空间有意义）。
    hue: ColorHueMethod,
    /// 已识别方法的 canonical 文本（含 `in ` 前缀、shorter hue 缺省省略、
    /// xyz→xyz-d65 别名展开）；None = 无 `in` 子句或空间/形态未识别
    ///（未识别 → 串化 passthrough，渲染回退语义不变）。
    method: Option<Box<str>>,
    /// 首参是否含 `in` 子句（含未识别空间——首参消费/stop_start 推进依据）。
    present: bool,
}

/// 从渐变首参中剥离并解析 CSS Color 4 `in <color-interpolation-method>` 提示。
///
/// 形态（css-images-4
/// [§color-interpolation-method](https://drafts.csswg.org/css-images-4/#grad-color-interpolation-method)）：
/// - `"in oklab"` / `"in lab 30deg"` / `"30deg in lab"`——前缀或中缀边界；
/// - `"in hsl decreasing hue from 30deg"`——方法贪心词法消费（空间 + 可选
///   `<hue-method> hue`，仅极坐标空间 hsl/hwb/lch/oklch），余下 `from 30deg`
///   回填配置原文；
/// - `"in xyz"` → canonical 文本 `in xyz-d65`（css-color-4 §9.1 xyz ≡ xyz-d65）；
/// - 未知空间/畸形 hue 形 → `method: None`（渲染回退 Srgb 保持 R2288 保渐变）。
fn strip_interpolation_hint(arg: &str) -> HintStrip {
    let arg = arg.trim();
    let lower = arg.to_ascii_lowercase();

    let (head, rest) = if lower.starts_with("in ") {
        // 前缀 "in "：整参以提示开头，配置部分在方法词之后（如 `from 30deg`）。
        (None, &arg[3..])
    } else if let Some(i) = lower.find(" in ") {
        // 中缀 " in "（空格 ASCII 单字节，切片边界安全）。
        let h = arg[..i].trim();
        (
            if h.is_empty() {
                None
            } else {
                Some(h.to_owned().into_boxed_str())
            },
            &arg[i + 4..],
        )
    } else {
        return HintStrip {
            head: Some(arg.to_owned().into_boxed_str()),
            space: ColorInterpolationSpace::Srgb,
            hue: ColorHueMethod::Shorter,
            method: None,
            present: false,
        };
    };

    let (space, hue, method, leftover) = parse_interpolation_method(rest);
    // 前缀形态（`in lab 30deg` / `in hsl decreasing hue from 30deg`）：方法词
    // 之后的余量为方向/形状配置原文。中缀形态余量忽略（双侧配置为非法形态）。
    let head = match head {
        Some(h) => Some(h),
        None => {
            let l = leftover.trim();
            if l.is_empty() {
                None
            } else {
                Some(l.to_owned().into_boxed_str())
            }
        }
    };
    HintStrip {
        head,
        space,
        hue,
        method,
        present: true,
    }
}

/// 解析 `in` 后的 `<color-interpolation-method>` 词序列（css-color-4
/// [§12.2](https://drafts.csswg.org/css-color-4/#interpolation-method)）：
/// 返回 `(渲染空间, 色相法, canonical 文本, 方法词后余量)`；文本 None = 未识别
///（余量仅在前缀形态、识别成功时有意义）。
///
/// 渲染空间对 wide-gamut（display-p3/a98-rgb/rec2020/prophoto-rgb/xyz*）与
/// hsl/hwb 保持既有 Srgb gamma 回退（无色彩管理管线，R2288 口径）；canonical
/// 文本按 spec 词形归一（xyz→xyz-d65）。
fn parse_interpolation_method(rest: &str) -> (ColorInterpolationSpace, ColorHueMethod, Option<Box<str>>, String) {
    let none = |space| (space, ColorHueMethod::Shorter, None, String::new());
    let all: Vec<&str> = rest.split_whitespace().collect();
    let Some(first_raw) = all.first() else {
        return none(ColorInterpolationSpace::Srgb);
    };
    let first = first_raw.to_ascii_lowercase();
    let space_text: &str = match first.as_str() {
        "srgb" => "srgb",
        "srgb-linear" => "srgb-linear",
        "lab" => "lab",
        "oklab" => "oklab",
        "lch" => "lch",
        "oklch" => "oklch",
        "hsl" => "hsl",
        "hwb" => "hwb",
        "display-p3" => "display-p3",
        "a98-rgb" => "a98-rgb",
        "rec2020" => "rec2020",
        "prophoto-rgb" => "prophoto-rgb",
        // css-color-4 §9.1：`xyz` 为 `xyz-d65` 的别名，canonical 序列化展开。
        "xyz" => "xyz-d65",
        "xyz-d50" => "xyz-d50",
        "xyz-d65" => "xyz-d65",
        // 未知空间：R2288 保渐变（渲染回退 Srgb），串化 passthrough。
        _ => return none(ColorInterpolationSpace::Srgb),
    };
    // 极坐标空间（色相法合法）：hsl/hwb/lch/oklch（css-color-4 §12.2）。
    let polar = matches!(space_text, "hsl" | "hwb" | "lch" | "oklch");
    let space = match space_text {
        "srgb" => ColorInterpolationSpace::Srgb,
        "srgb-linear" => ColorInterpolationSpace::SrgbLinear,
        "lab" => ColorInterpolationSpace::Lab,
        "oklab" => ColorInterpolationSpace::Oklab,
        "lch" => ColorInterpolationSpace::Lch,
        "oklch" => ColorInterpolationSpace::Oklch,
        // g42：hsl/hwb/xyz-d50/xyz-d65 模型身份保留（computed 序列化保真），
        // 渲染端仍回退 Srgb（R2288 无色彩管理口径不变）。
        "hsl" => ColorInterpolationSpace::Hsl,
        "hwb" => ColorInterpolationSpace::Hwb,
        "xyz-d50" => ColorInterpolationSpace::XyzD50,
        "xyz-d65" => ColorInterpolationSpace::XyzD65,
        // display-p3/a98-rgb/rec2020/prophoto-rgb 等余 wide-gamut：归一 Srgb
        //（既有口径；computed 语料未驱动，身份保留 defer）。
        _ => ColorInterpolationSpace::Srgb,
    };
    let mut hue = ColorHueMethod::Shorter;
    let mut hue_word: Option<String> = None;
    let mut consumed = 1usize;
    if polar {
        if all.len() >= 2 {
            let m0 = all[1].to_ascii_lowercase();
            let known = match m0.as_str() {
                "shorter" => Some(ColorHueMethod::Shorter),
                "longer" => Some(ColorHueMethod::Longer),
                "increasing" => Some(ColorHueMethod::Increasing),
                "decreasing" => Some(ColorHueMethod::Decreasing),
                _ => None,
            };
            match known {
                Some(h) if all.len() >= 3 && all[2].eq_ignore_ascii_case("hue") => {
                    hue = h;
                    if h != ColorHueMethod::Shorter {
                        hue_word = Some(m0.clone());
                    }
                    consumed = 3;
                }
                // 色相词缺 `hue`（`in lch longer`）→ 畸形，串化 passthrough。
                Some(_) => return none(space),
                // 非色相词（配置余量 `at ...`/角度等）→ 方法单空间词结束。
                None => {}
            }
        }
    } else if all[1..].iter().any(|w| {
        matches!(
            w.to_ascii_lowercase().as_str(),
            "shorter" | "longer" | "increasing" | "decreasing" | "hue"
        )
    }) {
        // 非极坐标空间不得带色相法词（css-color-4 §12.2 hue 只属极坐标）：
        // 残留即未识别形态 → 串化 passthrough。
        return none(space);
    }
    let leftover = all[consumed..].join(" ");
    let text = match hue_word {
        Some(h) => format!("in {} {} hue", space_text, h),
        None => format!("in {}", space_text),
    };
    (space, hue, Some(text.into_boxed_str()), leftover)
}

/// 解析 linear-gradient 内部参数。
fn parse_linear_gradient_inner(inner: &str, repeating: bool) -> Option<GradientValue> {
    let args = split_gradient_args(inner)?;
    if args.is_empty() {
        return None;
    }

    let mut direction = GradientDirection::ToBottom;
    let mut stop_start = 0;
    let mut head_raw: Option<Box<str>> = None;

    // 检查第一个参数是否为方向（可能附带 `in <colorspace>` 插值提示）
    let first = args[0].trim();
    let hs = strip_interpolation_hint(first);
    // css-images-4 文法：`in` 子句一旦出现必须携带合法
    // <color-interpolation-method>——未知空间/极坐标缺 `hue` 后缀/`in` 后倒置
    // 等畸形均为 invalid，整渐变拒收（g43 driving:
    // gradient-interpolation-method-invalid in-子句族；此前宽松降级为无方法
    // 渐变接受，写面回显原文伪装成功）。
    if hs.present && hs.method.is_none() {
        return None;
    }
    let interpolation = ColorInterpolation {
        space: hs.space,
        hue: hs.hue,
    };
    if hs.present {
        // 首参含 `in <colorspace>`：剥离后解析方向（无方向则用默认）
        if let Some(dp) = hs.head {
            if let Some(dir) = parse_linear_direction(&dp) {
                direction = dir;
            }
            head_raw = Some(normalize_decl_ws(&dp));
        }
        stop_start = 1;
    } else if let Some(dir) = parse_linear_direction(first) {
        direction = dir;
        stop_start = 1;
        head_raw = Some(normalize_decl_ws(first));
    }

    let stops = parse_color_stops(&args[stop_start..], false)?;
    if stops.is_empty() {
        return None;
    }

    Some(GradientValue::Linear(LinearGradient {
        direction,
        stops,
        repeating,
        interpolation,
        // `in` 子句存在但方法未识别（未知空间/畸形 hue）→ specified 置 None，
        // 串化 passthrough 保原文（R2288 渲染语义不受影响）。
        specified: (hs.method.is_some() || !hs.present).then(|| GradientSpecifiedParts {
            head: head_raw,
            body: normalize_stops_body(&args[stop_start..]),
            method: hs.method,
        }),
    }))
}

/// 解析 linear-gradient 方向参数。
fn parse_linear_direction(s: &str) -> Option<GradientDirection> {
    let s = s.trim();
    // 角度
    if let Some(angle) = parse_angle(s) {
        return Some(GradientDirection::Angle(angle));
    }
    // to 关键字方向
    match s.to_ascii_lowercase().as_str() {
        "to top" => Some(GradientDirection::ToTop),
        "to bottom" => Some(GradientDirection::ToBottom),
        "to left" => Some(GradientDirection::ToLeft),
        "to right" => Some(GradientDirection::ToRight),
        "to top left" | "to left top" => Some(GradientDirection::ToTopLeft),
        "to top right" | "to right top" => Some(GradientDirection::ToTopRight),
        "to bottom left" | "to left bottom" => Some(GradientDirection::ToBottomLeft),
        "to bottom right" | "to right bottom" => Some(GradientDirection::ToBottomRight),
        _ => None,
    }
}

/// 解析 radial-gradient 内部参数。
fn parse_radial_gradient_inner(inner: &str, repeating: bool) -> Option<GradientValue> {
    let args = split_gradient_args(inner)?;
    if args.is_empty() {
        return None;
    }

    let mut shape = RadialShape::Ellipse;
    let mut size = RadialSize::FarthestCorner;
    let mut pos_x = LengthValue::Percentage(50.0);
    let mut pos_y = LengthValue::Percentage(50.0);
    let mut stop_start = 0;
    let mut head_raw: Option<Box<str>> = None;

    // 第一个参数可能包含 shape/size/position（可能附带 `in <colorspace>` 插值提示）
    let first = args[0].trim();
    let hs = strip_interpolation_hint(first);
    // g43：`in` 子句畸形整渐变拒收（同 linear 分支注）。
    if hs.present && hs.method.is_none() {
        return None;
    }
    let interpolation = ColorInterpolation {
        space: hs.space,
        hue: hs.hue,
    };
    let shape_src = hs.head.as_deref().unwrap_or("");
    let shape_lower = shape_src.to_ascii_lowercase();

    // 首参为 shape/size/position 配置的派发：关键字形（circle/ellipse/size 词/
    // `at` 位）或纯长度尺寸形（css-images-4 `<length-percentage>{1,2}` size-only，
    // g42 driving: gradient-interpolation-method computed `radial-gradient(50px,…)`）。
    // 颜色名/函数永不命中 parse_length → 色标首参不误入。
    let first_tok_is_length = shape_src
        .split_whitespace()
        .next()
        .map(|t| parse_length(t).is_some())
        .unwrap_or(false);
    // g44：单 token 首参为纯百分比时不是合法 head 尺寸——circle 半径不接受 %、
    // ellipse 尺寸需双值（css-images-4 §radial-gradients `<length [0,∞]> | <percentage>{2}`）
    // ——落回色标段由 hint 位约束拒收。driving: color-stops-parsing
    // `radial-gradient(0%, black, white)` invalid 面。
    let single_pct_only = shape_src.split_whitespace().count() == 1
        && matches!(parse_length(shape_src.trim()), Some(LengthValue::Percentage(_)));
    if !shape_src.is_empty()
        && (shape_lower.starts_with("circle")
            || shape_lower.starts_with("ellipse")
            || shape_lower.starts_with("closest")
            || shape_lower.starts_with("farthest")
            || shape_lower.starts_with("at ")
            || shape_lower.contains(" at ")
            || (first_tok_is_length && !single_pct_only))
    {
        // 解析 shape + size + at position
        let (s, sz, px, py) = parse_radial_shape_and_position(shape_src)?;
        shape = s;
        size = sz;
        pos_x = px;
        pos_y = py;
        stop_start = 1;
        head_raw =
            Some(canonicalize_at_clause(&canonicalize_radial_head(normalize_decl_ws(shape_src))).into_boxed_str());
    } else if hs.present {
        // 首参仅为 `in <colorspace>` 提示（或纯长度尺寸形），跳过用默认 shape
        if let Some(h) = hs.head {
            head_raw = Some(canonicalize_radial_head(normalize_decl_ws(&h)));
        }
        stop_start = 1;
    }

    let stops = parse_color_stops(&args[stop_start..], false)?;
    if stops.is_empty() {
        return None;
    }

    Some(GradientValue::Radial(RadialGradient {
        shape,
        size,
        position_x: pos_x,
        position_y: pos_y,
        stops,
        repeating,
        interpolation,
        // `in` 子句存在但方法未识别（未知空间/畸形 hue）→ specified 置 None，
        // 串化 passthrough 保原文（R2288 渲染语义不受影响）。
        specified: (hs.method.is_some() || !hs.present).then(|| GradientSpecifiedParts {
            head: head_raw,
            body: normalize_stops_body(&args[stop_start..]),
            method: hs.method,
        }),
    }))
}

/// 解析 radial-gradient 的 shape、size 和 at position。
fn parse_radial_shape_and_position(s: &str) -> Option<(RadialShape, RadialSize, LengthValue, LengthValue)> {
    let mut shape = RadialShape::Ellipse;
    let mut size = RadialSize::FarthestCorner;
    let mut pos_x = LengthValue::Percentage(50.0);
    let mut pos_y = LengthValue::Percentage(50.0);

    let lower = s.to_ascii_lowercase();

    // 解析 "at x y" 位置：position-首位（`at x y`，无 shape 前缀）或 `shape/size at x y`。
    let at_pos = if lower.starts_with("at ") {
        Some(0usize)
    } else {
        lower.find(" at ").map(|p| p + 1)
    };
    if let Some(ap) = at_pos {
        // ap 指向 "at" 起始（首位=0；` at ` 命中时=find+1 指向其首空格后的 a）。
        let pos_str = &s[ap + 2..]; // 跳过 "at"
        let (px, py) = parse_position_pair(pos_str.trim_start())?;
        pos_x = px;
        pos_y = py;
        // 解析 at 之前的部分为 shape/size（首位时为空 → 默认 ellipse farthest-corner）
        let shape_str = s[..ap].trim();
        parse_radial_shape_size(shape_str, &mut shape, &mut size)?;
    } else {
        parse_radial_shape_size(s, &mut shape, &mut size)?;
    }

    Some((shape, size, pos_x, pos_y))
}

/// radial 配置原文 canonical：形状关键字由 size 隐含时省略（css-images-4
/// [§serializing-gradients](https://drafts.csswg.org/css-images-4/#serializing-gradients)
/// ）——`ellipse <length-percentage>{2}` 双长度形省略 `ellipse`（g42 driving:
/// gradient-interpolation-method-valid `ellipse 50% 40em` → `50% 40em`）；
/// `circle <length>` 单长度半径省略 `circle`（engine part04 computed oracle
/// `circle 50px` → `50px`）。余下 token（含 `at` 位）原样保留。
fn canonicalize_radial_head(head: Box<str>) -> Box<str> {
    let mut toks = head.split_whitespace();
    let first = match toks.next() {
        Some(f) => f,
        None => return head,
    };
    let rest: Vec<&str> = toks.collect();
    let implied = if first.eq_ignore_ascii_case("ellipse") {
        rest.len() >= 2 && parse_length(rest[0]).is_some() && parse_length(rest[1]).is_some()
    } else if first.eq_ignore_ascii_case("circle") {
        !rest.is_empty() && parse_length(rest[0]).is_some() && (rest.len() == 1 || rest[1].eq_ignore_ascii_case("at"))
    } else {
        false
    };
    if implied {
        return rest.join(" ").into_boxed_str();
    }
    head
}

/// 解析 radial shape 和 size 关键字。
fn parse_radial_shape_size(s: &str, shape: &mut RadialShape, size: &mut RadialSize) -> Option<()> {
    let lower = s.trim().to_ascii_lowercase();

    // 检查长度值（如 "50px 100px" 或 "circle 50px"）
    let parts: Vec<&str> = lower.split_whitespace().collect();
    for part in parts {
        match part {
            "circle" => *shape = RadialShape::Circle,
            "ellipse" => *shape = RadialShape::Ellipse,
            "closest-side" => *size = RadialSize::ClosestSide,
            "farthest-side" => *size = RadialSize::FarthestSide,
            "closest-corner" => *size = RadialSize::ClosestCorner,
            "farthest-corner" => *size = RadialSize::FarthestCorner,
            _ => {
                // 尝试解析为长度值
                let lv = parse_length(part)?;
                *size = RadialSize::Length(lv);
            }
        }
    }
    Some(())
}

/// 解析位置对（如 "center center"、"50% 50%"、"left top"、"right 30% top 60px"）。
///
/// 文法按 css-values-4
/// [§position](https://drafts.csswg.org/css-values-4/#typedef-position) 与
/// [csswg#2140](https://github.com/w3c/csswg-drafts/issues/2140) 后行为（WPT
/// gradient-position-invalid/valid/computed oracle 定谳）：
/// - 1 值：裸垂直关键字 → y=该值 x=center（`top` → `50% 0%`）；余 → x=该值
///   y=center（`10%` → `10% 50%`）
/// - 2 值：H 侧（left/right/center/`<lp>`）+ V 侧（top/bottom/center/`<lp>`）
///   原序（`right 40%` → `100% 40%`）；双裸关键字退化为 && 形任意序可换轴
///   重排（`top left` → `left top`、`center left` → `left center`）；V 缘关键字
///   + lp（`top 0px`，#2140 弃）与同轴双关键字（`left right`）拒收
/// - 3 值：全禁（#2140 弃的混搭形，gradient-position-invalid 8 案 oracle）
/// - 4 值：`[left|right] <lp> [top|bottom] <lp>` 双缘偏移对、序任意；right/
///   bottom 百分比偏移按 100−x 折算（`right 30%` → `70%`）；长度偏移保原值
///   FIXME: 缘锚定模型单 LengthValue 轴丢失（无缘相对偏移表达），渲染按
///   左/上缘偏移近似；指定值 canonical 由 [`canonicalize_at_clause`] 重排保真。
fn parse_position_pair(s: &str) -> Option<(LengthValue, LengthValue)> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    match parts.len() {
        1 => {
            let al = parts[0].to_ascii_lowercase();
            if matches!(al.as_str(), "top" | "bottom") {
                Some((LengthValue::Percentage(50.0), parse_position_keyword(&al)?))
            } else {
                Some((parse_position_keyword(parts[0])?, LengthValue::Percentage(50.0)))
            }
        }
        2 => parse_position_pair_two(parts[0], parts[1]),
        // csswg#2140：3 值混搭形全禁（gradient-position-invalid oracle）
        3 => None,
        4 => parse_position_pair_four(&parts),
        _ => None,
    }
}

/// 2 值位形：H 侧 + V 侧原序，或双裸关键字退化 && 形换轴重排。
fn parse_position_pair_two(a: &str, b: &str) -> Option<(LengthValue, LengthValue)> {
    let al = a.to_ascii_lowercase();
    let bl = b.to_ascii_lowercase();
    let a_vert = matches!(al.as_str(), "top" | "bottom");
    let b_horiz = matches!(bl.as_str(), "left" | "right");
    // && 形退化（双裸关键字任意序）：V 缘关键字前导（`top left`）或 center +
    // 缘关键字（`center left`）→ H V 重排；两臂均须裸关键字（lp 不可作缘偏移
    // ——`top 0px` 不落此臂，落下方形二 V 前导拒收臂）。
    if (al == "center" && b_horiz) || (a_vert && (b_horiz || bl == "center")) {
        return Some((parse_position_keyword_only(&bl)?, parse_position_keyword_only(&al)?));
    }
    // 形二（H 侧 t1 + V 侧 t2）：t1 不得 top/bottom、t2 不得 left/right
    //（`top 0px`、`left right` 拒）。
    if a_vert || b_horiz {
        return None;
    }
    Some((parse_position_keyword(a)?, parse_position_keyword(b)?))
}

/// 4 值位形：`[left|right] <lp> [top|bottom] <lp>` 双缘偏移对、序任意；偏移
/// 必带且须为 `<lp>`（关键字/center 不可作偏移）；right/bottom 百分比偏移
/// 按 100−x 折算，长度偏移保原值（FIXME 缘锚定模型丢失）。
fn parse_position_pair_four(parts: &[&str]) -> Option<(LengthValue, LengthValue)> {
    let mut x: Option<LengthValue> = None;
    let mut y: Option<LengthValue> = None;
    let mut i = 0usize;
    while i < parts.len() {
        let (slot, invert) = match parts[i].to_ascii_lowercase().as_str() {
            "left" => (&mut x, false),
            "right" => (&mut x, true),
            "top" => (&mut y, false),
            "bottom" => (&mut y, true),
            _ => return None,
        };
        if slot.is_some() {
            return None; // 同轴重复（`left 4px right 2px` 拒）
        }
        i += 1;
        let offset = parse_length(parts.get(i)?)?;
        let folded = match offset {
            LengthValue::Percentage(p) if invert => LengthValue::Percentage(100.0 - p),
            other => other,
        };
        *slot = Some(folded);
        i += 1;
    }
    Some((x?, y?))
}

/// 仅关键字（不带 `<lp>` 回落）的位置分量。
fn parse_position_keyword_only(s: &str) -> Option<LengthValue> {
    match s.to_ascii_lowercase().as_str() {
        "center" => Some(LengthValue::Percentage(50.0)),
        "left" => Some(LengthValue::Percentage(0.0)),
        "right" => Some(LengthValue::Percentage(100.0)),
        "top" => Some(LengthValue::Percentage(0.0)),
        "bottom" => Some(LengthValue::Percentage(100.0)),
        _ => None,
    }
}

/// at 位置子句 canonical（css-values-4
/// [§position](https://drafts.csswg.org/css-values-4/#typedef-position) + WPT
/// gradient-position-valid canonical/soundness 集）：
/// - 2 值双裸关键字 V/center 前导 → H V 重排（`bottom right` → `right bottom`、
///   `center left` → `left center`——as-written 形不在 soundness 集）
/// - 4 值双缘偏移对 V 对前导 → H 对前置（`bottom 10% right 20%` →
///   `right 20% bottom 10%`）
/// - 其余（1 值、标准序 2 值、H 对前导 4 值）as-written（css-images-4
///   serializing-gradients 保形 + soundness 集含原形；g42 4-token 透传口径）。
///
/// at 前缀段（shape/size 或 `from <angle>`）原样保留；含括号 token（calc 偏移）
/// 不重排，透传保真。
fn canonicalize_at_clause(head: &str) -> String {
    fn tok_class(tok: &str) -> u8 {
        // 位类：0=H 缘 / 1=V 缘 / 2=center / 3=`<lp>` / 4=其它（括号/未知）
        match tok.to_ascii_lowercase().as_str() {
            "left" | "right" => 0,
            "top" | "bottom" => 1,
            "center" => 2,
            _ => {
                if tok.contains('(') {
                    4
                } else {
                    parse_length(tok).map(|_| 3u8).unwrap_or(4)
                }
            }
        }
    }
    let lower = head.to_ascii_lowercase();
    let at_idx = if lower.starts_with("at ") {
        Some(0usize)
    } else {
        lower.find(" at ").map(|p| p + 1)
    };
    let Some(ai) = at_idx else {
        return head.to_string();
    };
    let prefix = &head[..ai];
    let at_text = head[ai + 2..].trim();
    let toks: Vec<&str> = at_text.split_whitespace().collect();
    let swapped = match toks.as_slice() {
        [a, b] => {
            let (ca, cb) = (tok_class(a), tok_class(b));
            (ca == 2 && cb == 0) || (ca == 1 && (cb == 0 || cb == 2))
        }
        [a, _, _, _] => tok_class(a) == 1 && toks.iter().all(|t| tok_class(t) != 4),
        _ => false,
    };
    if !swapped {
        return head.to_string();
    }
    let mut out = prefix.to_string();
    if !out.is_empty() {
        out.push(' ');
    }
    out.push_str("at ");
    match toks.as_slice() {
        [a, b] => {
            out.push_str(b);
            out.push(' ');
            out.push_str(a);
        }
        [v_e, v_o, h_e, h_o] => {
            // [V 对, H 对] → H 对前 V 对后
            out.push_str(h_e);
            out.push(' ');
            out.push_str(h_o);
            out.push(' ');
            out.push_str(v_e);
            out.push(' ');
            out.push_str(v_o);
        }
        _ => return head.to_string(),
    }
    out
}

/// 解析位置关键字为 LengthValue。
fn parse_position_keyword(s: &str) -> Option<LengthValue> {
    match s.to_ascii_lowercase().as_str() {
        "center" => Some(LengthValue::Percentage(50.0)),
        "left" => Some(LengthValue::Percentage(0.0)),
        "right" => Some(LengthValue::Percentage(100.0)),
        "top" => Some(LengthValue::Percentage(0.0)),
        "bottom" => Some(LengthValue::Percentage(100.0)),
        other => parse_length(other),
    }
}

/// 解析 conic-gradient 内部参数。
fn parse_conic_gradient_inner(inner: &str, repeating: bool) -> Option<GradientValue> {
    let args = split_gradient_args(inner)?;
    if args.is_empty() {
        return None;
    }

    let mut from_angle = 0.0;
    let mut pos_x = LengthValue::Percentage(50.0);
    let mut pos_y = LengthValue::Percentage(50.0);
    let mut stop_start = 0;
    let mut head_raw: Option<Box<str>> = None;

    let first = args[0].trim();
    let hs = strip_interpolation_hint(first);
    // g43：`in` 子句畸形整渐变拒收（同 linear 分支注，conic `in from 90deg` 形）。
    if hs.present && hs.method.is_none() {
        return None;
    }
    let interpolation = ColorInterpolation {
        space: hs.space,
        hue: hs.hue,
    };
    let config_src = hs.head.as_deref().unwrap_or("");
    let config_lower = config_src.to_ascii_lowercase();

    if !config_src.is_empty()
        && (config_lower.starts_with("from ") || config_lower.starts_with("at ") || config_lower.contains(" at "))
    {
        let (angle, px, py) = parse_conic_config(config_src)?;
        from_angle = angle;
        pos_x = px;
        pos_y = py;
        stop_start = 1;
        head_raw = Some(canonicalize_at_clause(&normalize_decl_ws(config_src)).into_boxed_str());
    } else if hs.present {
        // 首参仅为 `in <colorspace>` 提示（无 from/at），跳过用默认配置
        if let Some(h) = hs.head {
            head_raw = Some(normalize_decl_ws(&h));
        }
        stop_start = 1;
    }

    let stops = parse_color_stops(&args[stop_start..], true)?;
    if stops.is_empty() {
        return None;
    }

    Some(GradientValue::Conic(ConicGradient {
        from_angle,
        position_x: pos_x,
        position_y: pos_y,
        stops,
        repeating,
        interpolation,
        // `in` 子句存在但方法未识别（未知空间/畸形 hue）→ specified 置 None，
        // 串化 passthrough 保原文（R2288 渲染语义不受影响）。
        specified: (hs.method.is_some() || !hs.present).then(|| GradientSpecifiedParts {
            head: head_raw,
            body: normalize_stops_body(&args[stop_start..]),
            method: hs.method,
        }),
    }))
}

/// 解析 conic-gradient 的 from angle 和 at position 配置。
fn parse_conic_config(s: &str) -> Option<(f64, LengthValue, LengthValue)> {
    let mut angle = 0.0;
    let mut pos_x = LengthValue::Percentage(50.0);
    let mut pos_y = LengthValue::Percentage(50.0);

    let lower = s.to_ascii_lowercase();

    // 解析 "from <angle>"
    if let Some(from_pos) = lower.find("from ") {
        let after_from = &s[from_pos + 5..];
        // 找到 from 和 at 之间的部分作为角度
        let at_pos = after_from.to_ascii_lowercase().find(" at ").unwrap_or(after_from.len());
        let angle_str = after_from[..at_pos].trim();
        if angle_str.is_empty() {
            return None;
        }
        angle = parse_angle(angle_str)?;
    }

    // 解析 "at <position>"（支持 "from X at Y" 和直接 "at Y"）
    let at_keyword = if lower.starts_with("at ") {
        Some(0)
    } else {
        lower.find(" at ")
    };
    if let Some(at_pos) = at_keyword {
        let pos_str = &s[at_pos + 3..];
        // 在第一个逗号处截断，避免渐变色标干扰位置解析
        let pos_str = pos_str.split(',').next().unwrap_or(pos_str).trim();
        let (px, py) = parse_position_pair(pos_str)?;
        pos_x = px;
        pos_y = py;
    }

    Some((angle, pos_x, pos_y))
}

/// 声明值片段空白归一：连续空白折叠为单空格、去首尾（css-images-4 §serializing
/// 的 canonical 词间距）。
pub(crate) fn normalize_decl_ws(s: &str) -> Box<str> {
    let mut out = String::with_capacity(s.len());
    let mut pending_ws = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            pending_ws = !out.is_empty();
        } else {
            if pending_ws {
                out.push(' ');
                pending_ws = false;
            }
            out.push(ch);
        }
    }
    out.into_boxed_str()
}

/// 色标段原文归一：逐参空白归一后以 `, ` 顶层连接（canonical 逗号间距）。
pub(crate) fn normalize_stops_body(args: &[&str]) -> Box<str> {
    args.iter()
        // g47：色标内 calc canonical（顶层二元 + 百分比项在角度项前，
        // conic-gradient-calc-angle-percentage-valid 语料钉）。
        .map(|a| normalize_decl_ws(&super::calc_stop_gates::canonicalize_calc_stop_arg(a)))
        .collect::<Vec<_>>()
        .join(", ")
        .into_boxed_str()
}

/// 将渐变参数按顶层逗号分割（不分割括号内的逗号）。
fn split_gradient_args(inner: &str) -> Option<Vec<&str>> {
    let mut args = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    let bytes = inner.as_bytes();

    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            b',' if depth == 0 => {
                // https://drafts.csswg.org/css-images-4/#color-stop-syntax
                // Empty color stops make the comma-separated gradient stop list invalid.
                if inner[start..i].trim().is_empty() {
                    return None;
                }
                args.push(&inner[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }
    if inner[start..].trim().is_empty() {
        return None;
    }
    args.push(&inner[start..]);

    Some(args)
}

/// 解析色标列表。
fn parse_color_stops(args: &[&str], is_conic: bool) -> Option<Vec<GradientColorStop>> {
    let mut stops = Vec::new();
    // 上一段已消费 hint 且未被后续色标闭合（g44：hint 只允许夹在两色标之间）。
    let mut pending_hint = false;
    for arg in args {
        let arg = arg.trim();
        // 空段非法（css-images-4 §color-stop-syntax：<color-stop-list> 逗号分隔产生式
        // 无空项）——`black, , white`、悬挂逗号 `,black, white`、整空 `linear-gradient()`。
        // g44 前空段静默跳过 → 上述形伪接受（color-stops-parsing invalid 面）。
        if arg.is_empty() {
            return None;
        }
        // CSS Images 4 §4.3.8：色标间的裸 <length-percentage> 是 color interpolation hint
        //（插值提示），指定相邻两色标的中点位置，本身不是色标。修复前裸 %/长度落
        // parse_color 失败 → None 经 `?` 传播 → 整个渐变被拒（背景回退，无渐变渲染）。
        // 现正确识别并消费 hint（hint 必须有前导色标，首位裸长度/% 仍非法）。
        // 渲染侧暂用线性插值——hint 中点偏移为可选 follow-up（需 GradientColorStop 加
        // hint 字段 + 渲染器改动）；本切片仅 parse-compliance，与 R2204 CDO/CDC 同族。
        if is_color_interpolation_hint(arg, is_conic) {
            // g44 hint 文法位约束（css-images-4 §color-stop-syntax：hint 仅允许出现在
            // 两色标之间）——首位色标前（`0%, black, white`）、连续两 hint
            //（`black, 25%, 50%, white`）均拒收；尾悬挂由循环后 pending_hint 判。
            // driving: wpt css-images gradient/color-stops-parsing invalid 面。
            if stops.is_empty() || pending_hint {
                return None;
            }
            pending_hint = true;
            continue;
        }
        stops.extend(parse_color_stop(arg, is_conic)?);
        pending_hint = false;
    }
    // 尾 hint 悬挂（`black, white, 75%`）拒收；空色标表（`linear-gradient()`）拒收。
    // 单色标表（`linear-gradient(black)`）合法——页面 valid 面钉（css-images-4 已
    // 放宽单色标，非 css-images-3 `{2,}` 口径）。
    if pending_hint || stops.is_empty() {
        return None;
    }
    Some(stops)
}

/// 判断 arg 是否为 CSS Images 4 §4.3.8 color interpolation hint（色标间裸 <length-percentage>）：
/// 能解析为色标位置（长度/%/calc/min/max/clamp）但不能解析为颜色（裸值，无 color 前缀）。
/// g47：math 槽先过色标槽型别门（linear/radial 拒角度原子、conic 拒纯数字操作数），
/// 槽型违规形不作 hint（落 parse_color_stop 拒整值）。
/// driving: `linear-gradient(red, 30%, blue)` 中间的 `30%` / `20px` / `calc(25%)`。
fn is_color_interpolation_hint(arg: &str, is_conic: bool) -> bool {
    let t = arg.trim();
    if super::calc_stop_gates::is_math_span(t) {
        if !is_conic && span_has_top_level_angle_unit(&t.to_ascii_lowercase()) {
            return false;
        }
        if is_conic && super::calc_stop_gates::span_has_top_level_number_operand(t) {
            return false;
        }
    }
    parse_stop_position(t).is_some() && parse_color(t).is_none()
}

/// 解析单个色标（如 `red`、`red 50%`、`#00ff00 10px`、`red calc(1px / 0)`）。
///
/// 返回 1 个或 2 个色标：CSS Images 4 双位置（`red 0% 50%`）展开为两个同色色标
/// `red@0%` + `red@50%`（硬过渡）。多于 2 个位置非法 → None。
///
/// `is_conic` 为真时（conic-gradient），色标位置额外接受 `<angle>`（deg/grad/rad/turn）：
/// CSS Images 4 §4.3.3 规定 conic 色标位置为 `<angle-percentage>`，% 相对 360deg。
/// 角度归一为 Percentage(rad/2π×100)（180deg→50%、360deg→100%），与 conic 渲染的 t∈[0,1) 一致。
/// driving: R2318 css-images multiple-position-color-stop-conic（green 0% 180deg）。
fn parse_color_stop(s: &str, is_conic: bool) -> Option<Vec<GradientColorStop>> {
    let s = s.trim();

    // "color [position] [position]"：在括号深度 0 处切分 color 与位置部分
    //（位置可含空格如 `calc(1px / 0)`，故 split_color_stop_position 已 paren-aware）。
    if let Some((color_str, pos_str)) = split_color_stop_position(s)
        && let Some(color) = parse_color(color_str)
    {
        // 位置部分按顶层空白拆分为 1 或 2 个位置 token（双位置 `0% 50%`；calc 内空格保持一体）。
        let pos_tokens = super::parse_extended_visual::split_top_level_whitespace(pos_str);
        match pos_tokens.len() {
            1 => {
                let position = parse_stop_position_maybe_angle(&pos_tokens[0], is_conic)?;
                return Some(vec![GradientColorStop {
                    color,
                    position: Some(position),
                }]);
            }
            2 => {
                // CSS Images 4 双位置：同色两色标
                let p1 = parse_stop_position_maybe_angle(&pos_tokens[0], is_conic)?;
                let p2 = parse_stop_position_maybe_angle(&pos_tokens[1], is_conic)?;
                return Some(vec![
                    GradientColorStop {
                        color: color.clone(),
                        position: Some(p1),
                    },
                    GradientColorStop {
                        color,
                        position: Some(p2),
                    },
                ]);
            }
            // 0 个位置 token（pos_str 仅空白，不应发生，split_color_stop_position 已守）或 >2（非法）
            _ => return None,
        }
    }

    // 仅颜色
    let color = parse_color(s)?;
    Some(vec![GradientColorStop { color, position: None }])
}

/// 解析色标位置：先试长度/%/calc（[`parse_stop_position`]）；conic 额外接受裸 `<angle>`。
fn parse_stop_position_maybe_angle(s: &str, is_conic: bool) -> Option<LengthValue> {
    // g47（conic-gradient-calc-angle-percentage-invalid 语料钉，css-images-4
    // §color-stop 位置槽型别）：math 函数槽 parse 前按族拒——linear/radial 色标
    // <length-percentage> 不收角度原子（`calc(50% + 30deg)` 拒）；conic 色标
    // <angle-percentage> 不收纯数字操作数（`calc(50% + 0)` 拒）。角度叶
    // parse_atom 已 Number 化，CalcExpr 无法恢复型别，须按原文 provenance 判。
    let t = s.trim();
    if super::calc_stop_gates::is_math_span(t) {
        if !is_conic && span_has_top_level_angle_unit(&t.to_ascii_lowercase()) {
            return None;
        }
        if is_conic && super::calc_stop_gates::span_has_top_level_number_operand(t) {
            return None;
        }
    }
    if let Some(lv) = parse_stop_position(s) {
        return Some(lv);
    }
    if is_conic {
        if let Some(rad) = parse_angle_to_radians(s.trim()) {
            let pct = rad / (2.0 * std::f64::consts::PI) * 100.0;
            return Some(LengthValue::Percentage(pct));
        }
    }
    None
}

/// 在括号深度 0 处切分 `<color> <position-part>`，返回 `(color, position-part)`。
///
/// 切**首个**顶层空格：颜色部分是首个 token（可能含空格如 `rgb(0 0 0)`，
/// 其空格在 depth 1），位置部分为其后全部（单位置 `50%`、含空格的 `calc(1px / 0)`、
/// 或双位置 `0% 50%`，CSS Images 4）。切首个而非末个空格是双位置的前提
///（末个空格会把 `red 0% 50%` 切成 `("red 0%", "50%")` 致颜色解析失败）。
fn split_color_stop_position(s: &str) -> Option<(&str, &str)> {
    let mut depth = 0i32;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ' ' if depth == 0 => {
                let color = s[..i].trim();
                let pos = s[i..].trim();
                if color.is_empty() || pos.is_empty() {
                    return None;
                }
                return Some((color, pos));
            }
            _ => {}
        }
    }
    None
}

/// 解析渐变色标位置：长度或 calc/min/max/clamp 数学函数（→ `LengthValue::Calc` 延迟求值）。
/// driving: css-images gradient-infinity（`calc(1px / 0)` / `calc(Infinity * 1px)` 色标位置）。
fn parse_stop_position(s: &str) -> Option<LengthValue> {
    if let Some(lv) = parse_length(s) {
        return Some(lv);
    }
    let t = s.trim();
    let is_math = ["calc(", "min(", "max(", "clamp("].iter().any(|p| t.starts_with(p));
    if is_math {
        return parse_math_function(t).map(|e| LengthValue::Calc(Box::new(e)));
    }
    None
}

/// 解析 CSS grid-area 简写属性值。
///
/// 支持格式：
/// - 单值：`"header"` → 四个值均为 `"header"`
/// - `"auto"` → 四个值均为 `"auto"`
/// - 四值斜杠分隔：`"1 / 2 / 3 / 4"` → `("1", "2", "3", "4")`
/// - 两值斜杠分隔：`"1 / 3"` → `("1", "auto", "3", "auto")`
/// - 三值斜杠分隔：`"1 / 2 / 3"` → `("1", "2", "3", "auto")`
///
/// 返回 `(row_start, row_end, col_start, col_end)` 原始字符串元组，
/// 由 style-system 调用 `parse_grid_line` 转换为 `GridLineValue`。
pub fn parse_grid_area(input: &str) -> Option<(String, String, String, String)> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }

    // 包含斜杠 → 按斜杠分割
    if input.contains('/') {
        let parts: Vec<&str> = input.split('/').map(|s| s.trim()).collect();
        match parts.len() {
            1 => {
                // 单值（斜杠后为空，不合法）
                let v = parts[0].to_string();
                if v.is_empty() {
                    return None;
                }
                Some((v.clone(), v.clone(), v.clone(), v))
            }
            2 => {
                // row-start / col-start
                let rs = parts[0].to_string();
                let cs = parts[1].to_string();
                if rs.is_empty() || cs.is_empty() {
                    return None;
                }
                Some((rs, "auto".to_string(), cs, "auto".to_string()))
            }
            3 => {
                // row-start / row-end / col-start
                let rs = parts[0].to_string();
                let re = parts[1].to_string();
                let cs = parts[2].to_string();
                if rs.is_empty() || re.is_empty() || cs.is_empty() {
                    return None;
                }
                Some((rs, re, cs, "auto".to_string()))
            }
            4 => {
                // row-start / row-end / col-start / col-end
                let rs = parts[0].to_string();
                let re = parts[1].to_string();
                let cs = parts[2].to_string();
                let ce = parts[3].to_string();
                if rs.is_empty() || re.is_empty() || cs.is_empty() || ce.is_empty() {
                    return None;
                }
                Some((rs, re, cs, ce))
            }
            _ => None,
        }
    } else {
        // 单值，所有四个都设为同一值
        let v = input.to_string();
        Some((v.clone(), v.clone(), v.clone(), v))
    }
}

/// CSS text-shadow 值。
#[derive(Debug, Clone, PartialEq)]
pub struct TextShadowValue {
    /// 水平偏移量。
    pub offset_x: LengthValue,
    /// 垂直偏移量。
    pub offset_y: LengthValue,
    /// 模糊半径。
    pub blur_radius: LengthValue,
    /// 阴影颜色。
    pub color: ColorValue,
}

/// R4138：calc 表达式的 px 分量提取（P%±Npx 模式；`calc(2em + 11px)` 的 11.0）。
/// 非 P%/Npx 二元组合模式返回 None（保守接受）。
fn calc_shadow_px_part(expr: &crate::values::CalcExpr) -> Option<f64> {
    use crate::values::{CalcExpr, CalcOp, LengthValue};
    match expr {
        CalcExpr::BinaryOp(left, op, right) => {
            let left_px = match left.as_ref() {
                CalcExpr::Length(LengthValue::Px(v)) => Some(*v),
                _ => None,
            };
            let right_px = match right.as_ref() {
                CalcExpr::Length(LengthValue::Px(v)) => Some(*v),
                _ => None,
            };
            match (op, left_px, right_px) {
                (CalcOp::Add, _, Some(px)) | (CalcOp::Add, Some(px), _) => Some(px),
                (CalcOp::Subtract, _, Some(px)) => Some(-px),
                (CalcOp::Subtract, Some(px), _) => Some(px),
                _ => None,
            }
        }
        _ => None,
    }
}

/// R4138：阴影长度解析——parse_length + calc()/min()/max()/clamp() 数学函数回退
///（→ `LengthValue::Calc` 延迟求值，apply 期 resolve_effect_length 按字体解析）。
/// driving: WPT css-backgrounds box-shadow-calc（calc(1em + 10px) 偏移/模糊）。
fn parse_shadow_length(raw: &str) -> Option<LengthValue> {
    if let Some(lv) = parse_length(raw) {
        return Some(lv);
    }
    let t = raw.trim();
    let is_math = ["calc(", "min(", "max(", "clamp("].iter().any(|p| t.starts_with(p));
    if is_math {
        return parse_math_function(t).map(|e| LengthValue::Calc(Box::new(e)));
    }
    None
}

pub(crate) fn shadow_length_is_valid(raw: &str, value: &LengthValue, allow_negative: bool) -> bool {
    if matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return false;
    }
    let finite = match value {
        LengthValue::Px(v)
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
        | LengthValue::Ch(v)
        | LengthValue::Rch(v)
        | LengthValue::Ic(v)
        | LengthValue::Ric(v) => v.is_finite(),
        // R4138（CSS Backgrounds §7.1）：calc() 长度合法（<length> 语法产物）。
        // 拒绝条件镜像普通长度：blur/spread（allow_negative=false）的 calc px 分量
        // 为负时拒绝；偏移量允许负值。纯 % / 无法解析的复杂表达式保守接受
        //（求值阶段 resolve_effect_length 按字体/容器解析）。
        LengthValue::Calc(expr) => {
            if allow_negative {
                true
            } else {
                // blur/spread：P%±Npx 模式下 px 分量非负才合法（Npx 为负 → 整值可能为负）。
                match calc_shadow_px_part(expr) {
                    Some(px) => px >= 0.0,
                    None => true,
                }
            }
        }
        _ => false,
    };
    finite
        && (allow_negative
            || match value {
                LengthValue::Px(v)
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
                | LengthValue::Ch(v)
                | LengthValue::Rch(v)
                | LengthValue::Ic(v)
                | LengthValue::Ric(v) => *v >= 0.0,
                // R4138：calc 的非负约束与首个 gate 同语义——px 分量非负（或无法
                // 提取时保守接受）。
                LengthValue::Calc(expr) => match calc_shadow_px_part(expr) {
                    Some(px) => px >= 0.0,
                    None => true,
                },
                _ => false,
            })
}

/// 解析 CSS text-shadow 值。
///
/// 格式：`"none"` | `"<color>? && <offset-x> <offset-y> [<blur-radius>] && <color>?"`。
pub fn parse_text_shadow(value: &str, dark: bool) -> Option<TextShadowValue> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("none") {
        return Some(TextShadowValue {
            offset_x: LengthValue::Px(0.0),
            offset_y: LengthValue::Px(0.0),
            blur_radius: LengthValue::Px(0.0),
            color: ColorValue::Rgba(0, 0, 0, 255),
        });
    }
    // R2477：CSS Text Decoration §3 `<shadow> = <length>{2,3} && <color>?` —— `&&` 组合子
    // 表示长度与颜色可任意顺序（`red 2px 2px`、`2px red 2px`、`2px 2px red` 均合法）。
    // 旧实现按固定下标 parts[0..1]=长度、parts[2/3]=模糊/颜色，致颜色在前/中 → parse_length
    // 失败整条丢，或 `2px 2px red 4px` 中 red 占模糊槽（unwrap_or 0）、4px 被静默丢。
    // 现用括号感知拆 token，先抽首个可解析为颜色的 token 作 color，剩余必须全为长度并
    // 按序映射 ox/oy/blur（第二/第三个颜色会因 parse_length 失败被拒，符合 spec 至多一色）。
    // driving: css-pseudo/marker-text-shadow `#0f0 1px 2px 3px`、selectors/focus-within
    // `text-shadow: black 0px 0px 0px`（颜色在前）。与 R2476 inset-anywhere 同族。
    let owned = split_paren_aware_tokens(v);
    let mut color = ColorValue::CurrentColor;
    let mut color_found = false;
    let lengths: Vec<&str> = owned
        .iter()
        .filter_map(|s| {
            if !color_found && let Some(c) = parse_color_with_scheme(s, dark) {
                color = c;
                color_found = true;
                return None;
            }
            Some(s.as_str())
        })
        .collect();
    if !(2..=3).contains(&lengths.len()) {
        return None;
    }
    let ox = parse_shadow_length(lengths[0])?;
    if !shadow_length_is_valid(lengths[0], &ox, true) {
        return None;
    }
    let oy = parse_shadow_length(lengths[1])?;
    if !shadow_length_is_valid(lengths[1], &oy, true) {
        return None;
    }
    let blur = if lengths.len() == 3 {
        let blur = parse_shadow_length(lengths[2])?;
        if !shadow_length_is_valid(lengths[2], &blur, false) {
            return None;
        }
        blur
    } else {
        LengthValue::Px(0.0)
    };
    Some(TextShadowValue {
        offset_x: ox,
        offset_y: oy,
        blur_radius: blur,
        color,
    })
}

/// 解析 text-shadow 多阴影列表（CSS Text Decoration §3：`none | <shadow>#`）。
/// `none` → 空 Vec；否则顶层逗号分割（paren-aware，`rgb()`/`rgba()` 内部逗号保持一体）
/// 后逐个 parse_text_shadow，任一失败 → None。语义镜像 parse_box_shadow_list。
/// R4137：`none` 与列表混排同样整条非法（同 box-shadow，见彼处注释）。
pub fn parse_text_shadow_list(value: &str, dark: bool) -> Option<Vec<TextShadowValue>> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("none") {
        return Some(Vec::new());
    }
    let parts = split_top_level_commas(v)?;
    if parts.is_empty() {
        return None;
    }
    let mut shadows = Vec::with_capacity(parts.len());
    for p in &parts {
        if p.eq_ignore_ascii_case("none") {
            return None;
        }
        shadows.push(parse_text_shadow(p, dark)?);
    }
    Some(shadows)
}

/// CSS box-shadow 单个阴影。
#[derive(Debug, Clone, PartialEq)]
pub struct BoxShadowValue {
    /// 水平偏移量。
    pub offset_x: LengthValue,
    /// 垂直偏移量。
    pub offset_y: LengthValue,
    /// 模糊半径。
    pub blur_radius: LengthValue,
    /// 扩展半径。
    pub spread_radius: LengthValue,
    /// 阴影颜色。
    pub color: ColorValue,
    /// 是否为内阴影。
    pub inset: bool,
}

/// 按空白分割 CSS 值，但不在括号内分割——保留 `rgba(0, 0, 0, 0.08)`、
/// `hsla(...)`、`var(...)` 等含内部空白的函数为单个 token。
///
/// 通用工具：box-shadow / text-shadow（parse_transform.rs）与 border / outline /
/// column-rule 简写（style-system）共享。此前各处用 `split_whitespace()` 会把
/// `rgba(0, 0, 0, 0.08)` 拆成碎片，导致颜色解析失败并回退为默认实心黑（alpha=255），
/// 使 welcome.html 等用标准带空格 rgba 的页面渲染出大面积实心黑阴影/边框
/// （DC-13 welcome.html 51.59% 差距主因）。
pub fn split_paren_aware_tokens(s: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    for ch in s.chars() {
        match ch {
            '(' => {
                depth += 1;
                cur.push(ch);
            }
            ')' => {
                depth -= 1;
                cur.push(ch);
            }
            c if c.is_whitespace() => {
                if depth == 0 {
                    if !cur.is_empty() {
                        tokens.push(std::mem::take(&mut cur));
                    }
                } else {
                    cur.push(c);
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

/// 解析 CSS box-shadow 值。
///
/// 格式：`"none"` | `"[inset] <offset-x> <offset-y> [<blur>] [<spread>] [<color>]"`。
pub fn parse_box_shadow(value: &str, dark: bool) -> Option<BoxShadowValue> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("none") {
        return Some(BoxShadowValue {
            offset_x: LengthValue::Px(0.0),
            offset_y: LengthValue::Px(0.0),
            blur_radius: LengthValue::Px(0.0),
            spread_radius: LengthValue::Px(0.0),
            color: ColorValue::Rgba(0, 0, 0, 255),
            inset: false,
        });
    }
    // R2476：`inset` 关键字可在值任意位置（前/中/后），CSS Backgrounds §7.1。旧实现仅
    // starts_with("inset") 致 `black 10px 10px 0px 0px inset`（inset 在末尾）漏识别 →
    // inset=false 渲为 outset。扫全部 token 提取 inset 并从 parts 移除。
    // R2477：颜色同样可在任意位置（同 `<length>{2,4} && <color>?` 的 `&&`），如
    // `rgba(0,255,0,1) 10px 10px`（css-backgrounds/box-shadow-005）。旧 find_map 已能找
    // 任意位颜色，但颜色占 parts[0..1] 时 parse_length 失败整条丢、占 parts[2/3] 时被
    // 当 blur/spread（unwrap_or 0）致真实长度被静默丢。现先抽 inset + 首个颜色，剩余必须
    // 全为长度并按序映射 ox/oy/blur/spread（spec：至多一色一 inset）。
    let owned = split_paren_aware_tokens(v);
    let mut inset = false;
    let mut color = ColorValue::CurrentColor;
    let mut color_found = false;
    let mut lengths = Vec::new();
    for s in &owned {
        if s.eq_ignore_ascii_case("inset") {
            if inset {
                return None;
            }
            inset = true;
            continue;
        }
        if !color_found && let Some(c) = parse_color_with_scheme(s, dark) {
            color = c;
            color_found = true;
            continue;
        }
        lengths.push(s.as_str());
    }
    if !(2..=4).contains(&lengths.len()) {
        return None;
    }
    let ox = parse_shadow_length(lengths[0])?;
    if !shadow_length_is_valid(lengths[0], &ox, true) {
        return None;
    }
    let oy = parse_shadow_length(lengths[1])?;
    if !shadow_length_is_valid(lengths[1], &oy, true) {
        return None;
    }
    let blur = if lengths.len() >= 3 {
        let blur = parse_shadow_length(lengths[2])?;
        if !shadow_length_is_valid(lengths[2], &blur, false) {
            return None;
        }
        blur
    } else {
        LengthValue::Px(0.0)
    };
    let spread = if lengths.len() >= 4 {
        let spread = parse_shadow_length(lengths[3])?;
        if !shadow_length_is_valid(lengths[3], &spread, true) {
            return None;
        }
        spread
    } else {
        LengthValue::Px(0.0)
    };
    Some(BoxShadowValue {
        offset_x: ox,
        offset_y: oy,
        blur_radius: blur,
        spread_radius: spread,
        color,
        inset,
    })
}

/// 按顶层逗号分割（paren-aware：使 `rgb(0, 0, 0)` / `hsl(...)` 等含逗号函数保持一体）。
/// 用于 box-shadow / text-shadow 多值列表拆分；空段会使整条列表无效。
fn split_top_level_commas(s: &str) -> Option<Vec<String>> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut current = String::new();
    for ch in s.chars() {
        match ch {
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth -= 1;
                current.push(ch);
            }
            ',' if depth == 0 => {
                let t = current.trim();
                if t.is_empty() {
                    return None;
                }
                parts.push(t.to_string());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    let t = current.trim();
    if t.is_empty() {
        return None;
    }
    parts.push(t.to_string());
    Some(parts)
}

/// 解析 box-shadow 多阴影列表（CSS Backgrounds §7.2：<shadow>#）。
/// `none` → 空 Vec；否则顶层逗号分割后逐个 parse_box_shadow（任一失败 → None）。
/// R4137（CSS Backgrounds §7.1）：`none` 只能作为**完整值**出现，与 <shadow>#
/// 列表混排（`red 0 0, none, ...`）整条非法——旧实现把 none 当普通 shadow 段
/// 解析为零偏移阴影，非法列表被接受（box-shadow-invalid-001：前一条合法 inset
/// 阴影被非法列表覆盖 → 红方裸露）。
pub fn parse_box_shadow_list(value: &str, dark: bool) -> Option<Vec<BoxShadowValue>> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("none") {
        return Some(Vec::new());
    }
    let parts = split_top_level_commas(v)?;
    if parts.is_empty() {
        return None;
    }
    let mut shadows = Vec::with_capacity(parts.len());
    for p in &parts {
        if p.eq_ignore_ascii_case("none") {
            return None;
        }
        shadows.push(parse_box_shadow(p, dark)?);
    }
    Some(shadows)
}
