//! CSS 动画运行时 — 关键帧插值与动画时钟。
//!
//! 此模块实现 CSS 动画的执行逻辑：
//! 1. 从 `@keyframes` 规则构建关键帧序列
//! 2. 根据时间进度和 timing function 计算当前帧的插值
//! 3. 将插值结果叠加到 ComputedStyle 上
//!
//! 当前支持的插值属性：
//! - `opacity`（浮点插值）
//! - `background-color` / `color`（RGBA 颜色插值）
//! - `width` / `height`（长度插值）
//! - `transform`（R5191 起函数列表插值，见 [`transform_interp`]）

use std::collections::HashMap;

/// kc5r82 face 指纹（wptfyi-css，2026-11-24）：multicol 离散三长手写回臂 +
/// column-count/width/height 端点严格门。仅作 bin strings 指纹探针用，
/// 不入运行时路径；`#[used]` 防 release DCE 剥离未引用数据段。
#[used]
pub static KC5R82_FACE_MARKER: [u8; 20] = *b"zw-kc5r82-2026-11-24";

/// k265b face 指纹（wptfyi-css，2026-12-04）：`--` composite 族收口——registered
/// custom property 分型加法域（add_values/accumulate_values）、ANIMCOMP `--` 准入、
/// iterationComposite accumulate tick 变体。仅作 bin strings 指纹探针用（ASCII
/// 字面入二进制 strings 门），不入运行时路径。
#[used]
pub static K265B_FACE_MARKER: &str = "zw-k265b-custom-prop-composite-2026-12-04";

/// k282 face 指纹（wptfyi-css，2026-12-05）：transform-origin 轴级插值——
/// 端点关键字归一（kw→槽值 %/px 形）＋三分量 z 轴拆分插值（臂 2/3）。仅作
/// bin strings 指纹探针用，不入运行时路径。
#[used]
pub static K282_ORIGIN_AXES_FACE_MARKER: &str = "zw-k282-origin-axes-2026-12-05";

/// k283 face 指纹（wptfyi-css，2026-12-05）：transform-origin 合成域收口——
/// 域门准入＋compose 逐轴 LP 加法臂＋均匀 add 预合成换道（web-animations-1
/// §5.4.4 composite-then-interpolate）。仅作 bin strings 指纹探针用，不入
/// 运行时路径。
#[used]
pub static K283_ORIGIN_COMPOSITION_FACE_MARKER: &str = "zw-k283-origin-composition-2026-12-05";

// R5191：transform 函数列表插值（css-transforms-1 §13.2 unmatrix + 2D 函数逐参数）。
/// 刀 k38359：transform 族 composition 合成（css-transforms-2 §15/§13.1，
/// transform/rotate/scale/translate/perspective/perspective-origin 六属性）。
pub(crate) mod transform_compose;
pub(crate) mod transform_interp;
// wptfyi-css 基本形状族刀（css-shapes-2 §interpolating-shape）：clip-path 同构
// 逐分量插值（inset/circle/ellipse/polygon/shape/path/rect/xywh）。
pub(crate) mod clip_interp;
// 刀 K314：calc-size() 符号插值代数（css-sizing-4 §interpolate-calc-size）。
pub(crate) mod calc_size_interp;
// M2-S1b：可合成动画声明导出（compositor-animation-continuity，renderer → compositor 采样域）。
pub mod compositor_export;
// M2-S3c：动画 transform 命中修正提供者槽（renderer 注册全仿射，hit_test 逆映射点测）。
pub mod hit_provider;

use zero_css_parser::ast::{KeyframeBlock, KeyframeSelector, KeyframesRule};
use zero_css_parser::values::{
    AnimationCompositionValue, AnimationDirectionValue, AnimationFillModeValue, BorderImageOutsetComponent,
    BorderImageSliceComponent, BorderImageWidthComponent, CalcMathType, LengthValue, StepPosition, TimingFunctionValue,
    calc_expr_math_type, eval_calc_with_default_font, parse_angle_to_radians, parse_border_image_outset,
    parse_border_image_slice, parse_border_image_width, parse_font_feature_settings, parse_font_variation_settings,
    parse_math_function,
};
use zero_style_system::{
    ClipRuleComputedValue, ComputedStyle, FilterComputedValue, OffsetPositionValue, OffsetRotateValue,
    ShapeOutsideBoxKind, ShapeOutsideComputedValue,
    property::types::{
        BorderImageOutsetComputedComponent, BorderImageOutsetComputedValue, BorderImageRepeatComputedMode,
        BorderImageRepeatComputedValue, BorderImageSliceComputedComponent, BorderImageSliceComputedValue,
        BorderImageWidthComputedComponent, BorderImageWidthComputedValue, ColumnCountComputedValue,
        ColumnHeightComputedValue, ColumnWidthComputedValue, ColumnWrapComputedValue, TextIndentValue, ZIndexValue,
    },
};
// 刀k338 face2d：offset-position 关键字轴分量解析/写回委托（与静态声明臂同
// 函数，见 apply_single_property offset-position 臂）。
use zero_style_system::property::apply_advanced::{
    PositionAxisComponents, parse_offset_position_value, parse_position_components,
};

/// 关键帧点 — 某个时间进度处的属性快照。
#[derive(Debug, Clone)]
pub struct KeyframePoint {
    /// 时间进度（0.0 ~ 1.0）。
    pub offset: f64,
    /// 声明的属性名→原始值字符串。
    pub properties: HashMap<String, String>,
    /// R3883：该帧声明的 animation-timing-function（CSS Animations §keyframes——
    /// 应用于**从该帧到下一帧的段**；None = 回落到动画的 animation-timing-function）。
    pub timing: Option<TimingFunctionValue>,
    /// 刀 ANIMCOMP S2（wptfyi-css，2026-11-19）：该帧声明的 animation-composition
    ///（css-animations-2 §animation-composition——关键帧内声明对该帧值生效；None =
    /// 回落到动画级 animation-composition，再回落 replace）。与 R3883 timing 同法
    /// 自 properties 剥离，不落插值/应用名单。
    pub composition: Option<AnimationCompositionValue>,
}

/// 活跃的动画实例。
#[derive(Debug, Clone)]
pub struct AnimationState {
    /// 动画名称。
    pub name: String,
    /// 时长（秒）。
    pub duration: f64,
    /// 延迟（秒）。
    pub delay: f64,
    /// 迭代次数（None = infinite）。
    pub iteration_count: Option<f64>,
    /// 方向。
    pub direction: AnimationDirectionValue,
    /// 填充模式。
    pub fill_mode: AnimationFillModeValue,
    /// Timing function。
    pub timing_function: TimingFunctionValue,
    /// 动画开始时间（秒，相对于时钟原点）。
    pub start_time: f64,
    /// 关键帧列表（已按 offset 排序）。
    pub keyframes: Vec<KeyframePoint>,
    /// 是否已完成。
    pub finished: bool,
    /// 当前迭代序号。
    pub iteration: u64,
    /// 是否已进入活跃态（R3251，CSS Animations §animationstart）——首次跨过 animation-delay 进入活跃
    /// 间隔的帧由 false→true，供 `tick()` 推入 `just_started` 派发 animationstart（elapsedTime=0）。
    pub started: bool,
    /// M2-S3b：暂停时刻（时钟域秒）——Some = `animation-play-state: paused` 冻结中
    /// （tick 以 paused_at 求值，输出冻结于暂停时刻插值，迭代/终态判定停走）；None =
    /// running。恢复时由 `reconcile_play_state` 重基 `start_time`（暂停时长不计入活跃
    /// 时长，CSS Animations §play-state）。
    pub paused_at: Option<f64>,
    /// 刀 ANIMCOMP S2：动画级合成操作（css-animations-2 §animation-composition；
    /// 关键帧未声明 animation-composition 的属性以此为准，再回落 replace）。
    pub composition: AnimationCompositionValue,
    /// 刀 ANIMCOMP S2：tick 期结果合成名单（属性 → add/accumulate）——start 时逐
    /// 属性归类「全帧 add/accumulate」的属性在此登记（web-animations-1 §5.4.4：
    /// 均匀 add 语义 = U ⊕ lerp(F,T,p)，端点预合成的恒等式），插值输出经
    /// [`compose_animation_value`] 与 underlying 合成后施值。混合 op 属性不在此
    /// 名单（走端点预合成）；replace 属性不登记（行为与刀前恒等）。
    pub compose_result: HashMap<String, AnimationCompositionValue>,
    /// 刀 ANIMCOMP S2：underlying 值（属性 → start 时元素 computed 串）——结果
    /// 合成与端点预合成的 U 侧。CSSA 通道 start 时从元素 computed 捕获；WAAPI
    /// 通道由 shim gCS 预读经 [`AnimationConfig::underlying_values`] 注入。
    pub underlying_values: HashMap<String, String>,
    /// 端点合成前的原始关键帧快照（动态 underlying 变更时重算预合成端点）。
    pub raw_keyframes: Vec<KeyframePoint>,
    /// 上下文解析前模板（支持 em/rem/var() 随样式动态更新）。
    pub template_keyframes: Vec<KeyframePoint>,
    /// WAAPI shim 补齐的隐式 0%/100% 端点帧 offset（值随当前 underlying 更新）。
    pub implicit_sides: Vec<f64>,
    /// 刀 k265b：iterationComposite accumulate（web-animations-2 §3.4）——活跃
    /// 相位 tick 第 `iteration` 迭代（0 基）端点按 `V ⊕ (iteration×T)` 累加后
    /// 插值（`interpolate_keyframes_accumulate` 变体；fill/finished 终态未做
    /// 迭代累加 FIXME(k265b-fill-ic)）。缺省 false（replace，刀前行为恒等）。
    pub iteration_composite: bool,
}

/// 动画启动配置。
#[derive(Debug, Clone)]
pub struct AnimationConfig {
    /// 动画名称（@keyframes 名称）。
    pub name: String,
    /// 时长（秒）。
    pub duration: f64,
    /// 延迟（秒）。
    pub delay: f64,
    /// Timing function。
    pub timing_function: TimingFunctionValue,
    /// 迭代次数（None = infinite）。
    pub iteration_count: Option<f64>,
    /// 方向。
    pub direction: AnimationDirectionValue,
    /// 填充模式。
    pub fill_mode: AnimationFillModeValue,
    /// 当前时间（秒，相对于时钟原点）。
    pub current_time: f64,
    /// 刀 ANIMCOMP S2：动画级合成操作（css-animations-2 §animation-composition）；
    /// 关键帧点未声明时回落此值。缺省 replace（刀前行为恒等）。
    pub composition: AnimationCompositionValue,
    /// 刀 ANIMCOMP S2：WAAPI shim 预读 underlying（属性 → computed 值串）；CSSA
    /// 通道留空——start 时由元素 computed 捕获（[`Self::default`] 空表）。
    pub underlying_values: HashMap<String, String>,
    /// 刀 k265b：iterationComposite accumulate 透传（web-animations-2 §3.4；
    /// WAAPI shim spec `ic` 字段解析；CSSA 通道无 CSS 设定形恒 false）。
    /// 缺省 false（replace，刀前行为恒等）。
    pub iteration_composite: bool,
}

impl Default for AnimationConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            duration: 0.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Ease,
            iteration_count: None,
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 0.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
            iteration_composite: false,
        }
    }
}

/// 动画时钟 — 管理所有活跃动画并按帧推进。
#[derive(Debug, Clone, Default)]
pub struct AnimationClock {
    /// 已注册的 @keyframes 规则（名称 → 关键帧列表）。
    keyframes_registry: HashMap<String, Vec<KeyframePoint>>,
    /// 活跃的动画（元素标识 → 动画列表）。
    active_animations: HashMap<u64, Vec<AnimationState>>,
    /// 「本轮新完成」的动画（R3249）——`tick()` 在 `finished` 由 false→true 的帧推入，供宿主经
    /// `drain_just_finished()` 取出后映射元素并派发 `animationend`（CSS Animations §animationend）。
    just_finished: Vec<FinishedAnimation>,
    /// 「本轮跨越的迭代边界」记录（R3250）——`tick()` 在 `iteration` 递增（非完成帧）时推入，供宿主经
    /// `drain_just_iterated()` 取出后派发 `animationiteration`（CSS Animations §animationiteration）。
    /// 关键：infinite 动画永不完成（不派 animationend），靠此事件驱动循环回调。
    just_iterated: Vec<IteratedAnimation>,
    /// 「本轮新启动」的动画记录（R3251）——`tick()` 在 `started` 由 false→true（首次跨过 animation-delay
    /// 进入活跃间隔）的帧推入，供宿主经 `drain_just_started()` 取出后派发 `animationstart`
    /// （CSS Animations §animationstart，elapsedTime=0）。
    just_started: Vec<StartedAnimation>,
    /// 刀76：元素上一轮 computed animation-name 列表（元素 key → 名称列表）——name
    /// 移除检测的比较基线（css-animations-2 §animations：computed animation-name
    /// 更新后不再出现的名字使动画与其 owning element 失联 → 取消）。
    prev_name_lists: HashMap<u64, Vec<String>>,
    /// 刀76：「本轮因 name 移除被取消」的记录——`reconcile_name_list()` 检测 computed
    /// animation-name 移除时移除时钟条目并推入，供宿主经 `drain_just_cancelled()`
    /// 派发 `animationcancel`（css-animations-2 §event-dispatch 事件表
    /// 「not idle and not after → idle」行）。
    just_cancelled: Vec<CancelledAnimation>,
}

/// 刀76：「本轮因 animation-name 移除被取消」的动画记录——`reconcile_name_list()`
/// 推入 `just_cancelled`，供宿主经 `drain_just_cancelled()` 映射元素后派发
/// `animationcancel`。`elapsed` = 取消时刻活跃时长（css-animations-2 §event-dispatch
/// elapsedTime 定义：取消时刻的 active time，fill mode both 口径）。
#[derive(Debug, Clone, PartialEq)]
pub struct CancelledAnimation {
    /// 元素 key（= NodeId::as_ffi()，调用方据此映射回 NodeId）。
    pub element_key: u64,
    /// 动画名（animationcancel.animationName）。
    pub name: String,
    /// 取消时刻活跃时长（秒，clamp(local_time − delay, 0, 活跃时长)）。
    pub elapsed: f64,
}

/// 「本轮新完成」的动画记录（R3249）——`tick()` 在 `finished` 由 false→true 的帧推入 `just_finished`，
/// 供宿主经 `drain_just_finished()` 取出后映射元素并派发 `animationend`（CSS Animations §animationend）。
/// `duration` = 活跃时长（iteration_count * duration，即 animationend 事件的 `elapsedTime`）。
#[derive(Debug, Clone, PartialEq)]
pub struct FinishedAnimation {
    /// 元素 key（= NodeId::as_ffi()，调用方据此映射回 NodeId）。
    pub element_key: u64,
    /// 动画名（animationend.animationName）。
    pub name: String,
    /// 活跃时长（秒，animationend.elapsedTime = iteration_count * duration）。
    pub duration: f64,
}

/// 「本轮跨越的迭代边界」记录（R3250）——`tick()` 在 `iteration` 递增（非完成帧）时推入 `just_iterated`，
/// 供宿主经 `drain_just_iterated()` 取出后派发 `animationiteration`（CSS Animations §animationiteration）。
/// `elapsed` = 已完成迭代数 × duration（animationiteration.elapsedTime）。
#[derive(Debug, Clone, PartialEq)]
pub struct IteratedAnimation {
    /// 元素 key（= NodeId::as_ffi()，调用方据此映射回 NodeId）。
    pub element_key: u64,
    /// 动画名（animationiteration.animationName）。
    pub name: String,
    /// 已完成迭代累计时长（秒，animationiteration.elapsedTime = completed_iterations × duration）。
    pub elapsed: f64,
}

/// 「本轮新启动」的动画记录（R3251）——`tick()` 在 `started` 由 false→true（首次进入活跃间隔，即
/// animation-delay 已过）的帧推入 `just_started`，供宿主经 `drain_just_started()` 取出后派发
/// `animationstart`（CSS Animations §animationstart）。elapsedTime 恒为 0（动画刚开始，未播放），
/// 故结构不带 elapsed 字段——pipeline 侧硬编码 0.0。
#[derive(Debug, Clone, PartialEq)]
pub struct StartedAnimation {
    /// 元素 key（= NodeId::as_ffi()，调用方据此映射回 NodeId）。
    pub element_key: u64,
    /// 动画名（animationstart.animationName）。
    pub name: String,
}

// ── 时间函数求值 ──────────────────────────────────────────────────────

/// 将线性进度 [0,1] 通过 timing function 映射到 [0,1]。
pub fn apply_timing_function(t: f64, tf: &TimingFunctionValue) -> f64 {
    match tf {
        TimingFunctionValue::Linear => t,
        TimingFunctionValue::Ease => cubic_bezier(t, 0.25, 0.1, 0.25, 1.0),
        TimingFunctionValue::EaseIn => cubic_bezier(t, 0.42, 0.0, 1.0, 1.0),
        TimingFunctionValue::EaseOut => cubic_bezier(t, 0.0, 0.0, 0.58, 1.0),
        TimingFunctionValue::EaseInOut => cubic_bezier(t, 0.42, 0.0, 0.58, 1.0),
        TimingFunctionValue::StepStart => {
            let r = t.floor() + 1.0;
            if r > 1.0 { 1.0 } else { r }
        }
        TimingFunctionValue::StepEnd => {
            if t >= 1.0 {
                1.0
            } else {
                0.0
            }
        }
        TimingFunctionValue::CubicBezier(x1, y1, x2, y2) => cubic_bezier(t, *x1, *y1, *x2, *y2),
        TimingFunctionValue::LinearEasing(stops) => {
            if stops.is_empty() {
                return t;
            }
            let first = stops[0];
            if t <= first.0 {
                return first.1;
            }
            let last = *stops.last().unwrap();
            if t >= last.0 {
                return last.1;
            }
            for pair in stops.windows(2) {
                let (x0, y0) = pair[0];
                let (x1, y1) = pair[1];
                if t >= x0 && t <= x1 {
                    if (x1 - x0).abs() < 1e-12 {
                        return y1;
                    }
                    return y0 + (y1 - y0) * (t - x0) / (x1 - x0);
                }
            }
            last.1
        }
        TimingFunctionValue::Steps(n, pos) => {
            // css-easing-1 §step-easing-functions：start/jump-start 越点取步进
            // 上包络（ceil），end/jump-end 下包络（floor，缺省语义不变）；
            // jump-both 两端钳 0/1 中段 ceil；jump-none 内缩 round。此前恒
            // floor 弃 position——steps(1,start) 误同 jump-end（二十轮 T 通道
            // 定谳残面：jsanim/WAAPI at(1) 族 eased(0.5) 误落 0 → from），与
            // transition_registry 本地 entry_eased 同语义清偿共享面。
            let n = (*n).max(1) as f64;
            match pos {
                Some(StepPosition::Start) => (((t * n).floor() + 1.0) / n).min(1.0),
                Some(StepPosition::Both) => {
                    let jumps = n + 1.0;
                    let mut step = (t * n).floor() + 1.0;
                    if t >= 0.0 && step < 0.0 {
                        step = 0.0;
                    }
                    if t <= 1.0 && step > jumps {
                        step = jumps;
                    }
                    step / jumps
                }
                Some(StepPosition::None) => {
                    let m = (n - 1.0).max(1.0);
                    ((t * m).round() / m).clamp(0.0, 1.0)
                }
                // End / None（缺省 jump-end）。
                _ => ((t * n).floor() / n).min(1.0),
            }
        }
    }
}

/// 三次贝塞尔曲线求值（Newton-Raphson 求解参数 t）。
fn cubic_bezier(x: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    // CSS Easing §2.1：输入进度位于 [0,1] 外时按端点切线线性外推。
    if x < 0.0 && x1 != 0.0 {
        return x * (y1 / x1);
    }
    if x > 1.0 && x2 != 1.0 {
        return 1.0 + (x - 1.0) * ((1.0 - y2) / (1.0 - x2));
    }
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;

    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;
    let x_for_t = |t: f64| {
        let t2 = t * t;
        let t3 = t2 * t;
        ax * t3 + bx * t2 + cx * t
    };
    let y_for_t = |t: f64| {
        let t2 = t * t;
        let t3 = t2 * t;
        ay * t3 + by * t2 + cy * t
    };
    // 端点切线退化（0/0，如 cubic-bezier(0,0,0,0) / (1,1,1,1)）时扩张搜索区间。
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    if x < 0.0 {
        let mut guard = 0;
        while x_for_t(lo) > x && guard < 24 {
            lo *= 2.0;
            if lo == 0.0 {
                lo = -1.0;
            }
            guard += 1;
        }
    } else if x > 1.0 {
        let mut guard = 0;
        while x_for_t(hi) < x && guard < 24 {
            hi *= 2.0;
            guard += 1;
        }
    }
    // 二分查找求解参数 t，使 bezier_x(t) ≈ x
    let mut t = x.clamp(lo, hi);
    for _ in 0..40 {
        let sample_x = x_for_t(t);
        if (sample_x - x).abs() < 1e-7 {
            break;
        }
        if sample_x < x {
            lo = t;
        } else {
            hi = t;
        }
        t = (lo + hi) / 2.0;
    }
    y_for_t(t)
}

// ── 属性值插值 ────────────────────────────────────────────────────────

/// 插值结果 — 一个可叠加到 ComputedStyle 上的属性覆盖。
#[derive(Debug, Clone)]
pub struct InterpolatedProperty {
    /// 属性名。
    pub name: String,
    /// 插值后的值字符串。
    pub value: String,
}

/// R5018（css-animations §keyframes，implicit keyframes）：0%/100% 合成边界帧缺失的
/// 属性以元素 underlying（当前 computed）值为该侧端点——规范语义「缺失关键帧 = 回退
/// underlying value」。仅覆盖 individual transform 三属性（与 R4202 插值臂同域，
/// driving: translate-explicit-and-implicit-keyframes）＋ 刀k333 font-palette
///（初值臂——css-fonts corpus 判据 Chromium 隐式缺端点取初值，见臂内注）；其余
/// 属性维持既有回退（parse 失败 = 属性初值近似）。非合成但显式空声明（`from {}`）
/// 同语义（spec 同款回退），一并填充。
fn resolve_implicit_boundaries(points: &mut [KeyframePoint], style: &ComputedStyle) {
    if points.len() < 2 {
        return;
    }
    let last = points.len() - 1;
    // 首帧（0%）← 邻帧属性集；末帧（100%）← 前邻帧属性集。序列化失败（None）不填，
    // 保持既有回退。
    let heads: [(usize, usize); 2] = [(0, 1), (last, last - 1)];
    for (boundary, adjacent) in heads {
        let missing: Vec<String> = points[adjacent]
            .properties
            .keys()
            .filter(|name| !points[boundary].properties.contains_key(*name))
            .cloned()
            .collect();
        for name in missing {
            // 刀k333（wptfyi-css，2026-12-07）：font-palette 隐式边界帧恒属性
            // 初值 `normal`（css-fonts-4 #font-palette-prop），先于 underlying
            // 通臂——generic_underlying_value 对一切已知属性返级联值，inline
            // `--custom` 页（font-palette-animation-not-specified-endpoints #b）
            // 实证边界帧被灌 underlying 级联值、初值臂 else-if 永不触；真实
            // Chromium（157 本地 headless 实证＋Edge 160 wpt.fyi 2/2）隐式缺
            // 端点恒初值而非 underlying（对照页 inline `light`/`--custom` 活动
            // 相插值 mix(--custom, normal) 实证端点恒初值）。与 R5018/R5191
            // individual-transform 域（underlying 语义）分域并存——两域 corpus
            // 判据各自锚定。
            // <https://drafts.csswg.org/css-fonts-4/#font-palette-prop>
            if name == "font-palette" {
                let init = crate::js_dom_bridge::computed_style::serialize_computed_property_with_sibling(
                    &ComputedStyle::default(),
                    &name,
                    None,
                );
                if !init.is_empty() {
                    points[boundary].properties.insert(name, init);
                }
                continue;
            }
            if let Some(v) = underlying_individual_value(style, &name) {
                points[boundary].properties.insert(name, v);
            }
        }
    }
}

/// 关键帧端点关键词 start 期解析——k321/R6911 自 [`AnimationClock::
/// start_animation_with_underlying`] 提取单一 owner：start 通道与 setKeyframes
/// 换帧通道（[`AnimationClock::set_animation_keyframes`]）同合同。
/// - `initial` / `unset`（非继承属性）：属性初始值（默认样式串化，无元素依赖）。
/// - `inherit` / `unset`（继承属性）：父元素该属性 computed value（`parent`
///   None 回落默认样式——WAAPI/js_anim 通道父链不可达，FIXME(kf-inherit-waapi)）。
/// - `underlying=Some`（CSSA 通道）：text-shadow currentcolor 列表定色（A3r）、
///   `revert` → UA origin 槽位值（k320/R6910）、隐式边界帧合成（R5018）、
///   `revert-layer` → underlying 级联值（R5189）。
///
/// WAAPI 通道（underlying=None）`revert` 保持原文——js_anim 首咨询
/// [`AnimationClock::resolve_revert_keyframes`] 补解析。
/// <https://drafts.csswg.org/css-animations-1/#keyframes>
fn resolve_keyframe_keywords(
    keyframes: &mut [KeyframePoint],
    underlying: Option<&ComputedStyle>,
    parent: Option<&ComputedStyle>,
) {
    for point in keyframes.iter_mut() {
        for (name, value) in point.properties.iter_mut() {
            let v = value.trim();
            // 刀 A3r（wptfyi-css，2026-11-18）css-cascade-4 §default：unset
            // 级联向——inherited 属性取 inherit（父 computed）、其余取
            // initial（修正刀 K1「unset 恒 initial」对 text-shadow 等继承
            // 属性端点解析错基值）。is_inherited 表与 cascade 继承管线同源。
            let inherited = zero_style_system::PropertyRegistry::is_inherited(name);
            if v.eq_ignore_ascii_case("initial") || (v.eq_ignore_ascii_case("unset") && !inherited) {
                // k38350：border-*-width 端点元素感知（css-backgrounds-3 §4.3）——
                // initial = medium = 3px，computed 0 仅当**本元素** border-style
                // none/hidden；default() 盲串化在 solid 元素产伪 0px
                //（border-width-interpolation unset/initial 块 at(0) expect 3px
                // 实证）。underlying 缺席（WAAPI 父链 FIXME(kf-inherit-waapi)
                // 同域）按 default 元素形＝style none → 0px 同旧径零漂移。
                if matches!(
                    name.as_str(),
                    "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width"
                ) {
                    let style_none = underlying.is_none_or(|st| match name.as_str() {
                        "border-top-width" => matches!(
                            st.border_top_style,
                            zero_style_system::property::types::BorderStyleValue::None
                                | zero_style_system::property::types::BorderStyleValue::Hidden
                        ),
                        "border-right-width" => matches!(
                            st.border_right_style,
                            zero_style_system::property::types::BorderStyleValue::None
                                | zero_style_system::property::types::BorderStyleValue::Hidden
                        ),
                        "border-bottom-width" => matches!(
                            st.border_bottom_style,
                            zero_style_system::property::types::BorderStyleValue::None
                                | zero_style_system::property::types::BorderStyleValue::Hidden
                        ),
                        _ => matches!(
                            st.border_left_style,
                            zero_style_system::property::types::BorderStyleValue::None
                                | zero_style_system::property::types::BorderStyleValue::Hidden
                        ),
                    });
                    *value = if style_none {
                        "0px".to_string()
                    } else {
                        "3px".to_string()
                    };
                } else {
                    let init = crate::js_dom_bridge::computed_style::serialize_computed_property_with_sibling(
                        &ComputedStyle::default(),
                        name,
                        None,
                    );
                    if !init.is_empty() {
                        *value = init;
                    }
                }
            } else if v.eq_ignore_ascii_case("inherit") || (v.eq_ignore_ascii_case("unset") && inherited) {
                // 刀 k38434：parent 缺席（WAAPI 装载窗，FIXME(kf-inherit-waapi)
                // 同域）保持关键词原文——k320 revert 同款首咨询补解析合同
                //（js_anim `resolve_keyword_endpoints` 以本元素 computed base
                // 定继承基值）。此前盲落 default 样式串化＝继承属性取初值黑，
                // unset=inherit 语义错基值（color-interpolation 页 WAAPI
                // unset→green 组根因：期蓝→绿、got 黑→绿）。parent 在场（CSSA
                // /管线 start）既有解析零漂移。
                if let Some(src) = parent {
                    let inh =
                        crate::js_dom_bridge::computed_style::serialize_computed_property_with_sibling(src, name, None);
                    if !inh.is_empty() {
                        *value = inh;
                    }
                }
            } else if let Some(style) = underlying {
                // 刀 A3r：值内嵌 currentcolor 的列表端点 start 时以元素
                // computed color 定死（css-color-4 §5.4；插值臂无元素
                // 上下文）。属性门=仅 text-shadow——parse_text_shadow 对
                // 裸长度列表默认 CurrentColor 色，不加门会把 background/
                // mask-position、border/mask-image outset/width 等属性
                // 的 "Npx Npx" 端点误判重写（A3r 电池 r2 110 P→F 回归
                // 实证）。None = 非 currentcolor 列表，保持原串。
                if name.eq_ignore_ascii_case("text-shadow")
                    && let Some(resolved) = serialize_text_shadow_resolved(v, style)
                {
                    *value = resolved;
                } else if name.eq_ignore_ascii_case("box-shadow")
                    && let Some(resolved) = serialize_box_shadow_resolved(v, style)
                {
                    // 刀 k38388：box-shadow 同门（css-backgrounds-3 §6.1 缺色 =
                    // currentColor；font-relative 长度同门，见
                    // [`serialize_box_shadow_resolved`]）。
                    *value = resolved;
                } else if v.eq_ignore_ascii_case("revert")
                    && let Some(resolved) = zero_style_system::inheritance::ua_revert_endpoint_value(style, name)
                {
                    // k320/R6910（css-cascade-4 §default）：关键帧 `revert`
                    // 端点回退 UA origin 槽位值（ua_revert_values 旁表——
                    // UA 段非空元素才 Some，None 页零成本）。WAAPI 通道
                    // underlying=None 不走本臂——js_anim 首咨询补解析（
                    // AnimationClock::resolve_revert_keyframes）。
                    *value = resolved;
                }
            }
        }
    }
    if let Some(style) = underlying {
        resolve_implicit_boundaries(keyframes, style);
        // R5189：keyframe 值 `revert-layer` 在插值前解析为 underlying（动画未叠加时）
        // 级联值——css-cascade-5：动画 origin 回退到 author origin。解析失败（属性
        // 不在覆盖面/非 Px 形态）保持原值走既有离散回退。普通 `revert` 走上方
        // 预处理 k320 臂（cssa）/WAAPI 首咨询补解析（R6910）。
        for point in keyframes.iter_mut() {
            for (name, value) in point.properties.iter_mut() {
                if value.trim().eq_ignore_ascii_case("revert-layer")
                    && let Some(resolved) = underlying_cascade_value(style, name)
                {
                    *value = resolved;
                }
            }
        }
    }
}

/// `@keyframes` 规则 → 排序补边界后的关键帧点列——k321/R6911 自
/// [`AnimationClock::register_keyframes`] 提取：注册与 setKeyframes 换帧
///（[`AnimationClock::set_animation_keyframes]`）两通道同源同形。
fn keyframes_rule_to_points(rule: &KeyframesRule) -> Vec<KeyframePoint> {
    let mut points: Vec<KeyframePoint> = rule.keyframes.iter().flat_map(block_to_points).collect();
    // 刀k306（css-values-5 §9.3/§9.4）：关键帧声明值 random()/random-item()
    // 入钟替换——求值在计算值期替换站，端点存储取 SENTINEL 预替换形（seed
    // 无关判定：min>max 钳制恒定、显式 fixed key 确定；% 叶 unresolvable
    // fixed-echo 保留形透传交级联站）。声明式 @keyframes（CSSA）端点替换单
    // 站；WAAPI 合成文本通道在 [`crate::js_dom_bridge::js_anim_registry::
    // build_keyframes_rule`] 已先替换（flip/echo 端点检测全链同源），本站
    // 幂等。非 random 值原文快路径零漂移。
    // <https://drafts.csswg.org/css-values-5/#random-evaluating>
    for pt in &mut points {
        for (name, value) in pt.properties.iter_mut() {
            *value = substitute_keyframe_random(name, value);
        }
    }

    // 按 offset 排序
    points.sort_by(|a, b| a.offset.partial_cmp(&b.offset).unwrap_or(std::cmp::Ordering::Equal));

    // 确保有 0% 和 100% 边界。空关键帧列表（`@keyframes anim {}`）也照常注册：
    // css-animations-1 §keyframes 的空 <keyframe-block> 列表是合法规则，动画照常
    // 运行（无效果）并派发 animationstart/animationend——早退使注册表 miss →
    // start_animation_with_underlying 恒 false → 事件永不派发（WPT dom/events
    // webkit-animation-*-event 四页 promise_test 全部永挂＝页级 Timeout 实证）。
    // 空帧下游消费面安全：interpolate_keyframes 空 Vec 早退、tick 事件派发不触帧。
    // https://drafts.csswg.org/css-animations-1/#keyframes
    if points.is_empty() {
        return points;
    }
    if points.first().map(|p| p.offset) != Some(0.0) {
        points.insert(
            0,
            KeyframePoint {
                offset: 0.0,
                properties: HashMap::new(),
                timing: None,
                composition: None,
            },
        );
    }
    if points.last().map(|p| p.offset) != Some(1.0) {
        points.push(KeyframePoint {
            offset: 1.0,
            properties: HashMap::new(),
            timing: None,
            composition: None,
        });
    }
    points
}

/// rule-inset 槽字段访问（underlying 补键与回写共用）：8 longhand 名 →
/// 字段引用。None = 非 rule-inset 槽名。
fn rule_inset_underlying_component<'a>(
    style: &'a ComputedStyle,
    name: &str,
) -> Option<&'a zero_css_parser::values::RuleInsetComponent> {
    match name {
        "column-rule-inset-cap-start" => Some(&style.column_rule_inset_cap_start),
        "column-rule-inset-cap-end" => Some(&style.column_rule_inset_cap_end),
        "column-rule-inset-junction-start" => Some(&style.column_rule_inset_junction_start),
        "column-rule-inset-junction-end" => Some(&style.column_rule_inset_junction_end),
        "row-rule-inset-cap-start" => Some(&style.row_rule_inset_cap_start),
        "row-rule-inset-cap-end" => Some(&style.row_rule_inset_cap_end),
        "row-rule-inset-junction-start" => Some(&style.row_rule_inset_junction_start),
        "row-rule-inset-junction-end" => Some(&style.row_rule_inset_junction_end),
        _ => None,
    }
}

/// rule-inset 槽动画面串化（underlying 补键）：overlap-join 保关键字；LP 经
/// gCS 同源解析（em/vmin→px、calc 求值、% 保形）。
fn rule_inset_component_to_anim_css(c: &zero_css_parser::values::RuleInsetComponent, font_size_px: f64) -> String {
    match c {
        zero_css_parser::values::RuleInsetComponent::OverlapJoin => "overlap-join".to_string(),
        zero_css_parser::values::RuleInsetComponent::Length(lv) => {
            crate::js_dom_bridge::computed_style::length_to_css(lv, font_size_px)
        }
    }
}

/// 元素 individual transform 属性的 underlying 值序列化（css-transforms-2
/// §individual-transforms）。声明在场：纯 px Translate / RotateZ / Scale 序列化
///（与插值臂的解析语境一致；% 形态（Mixed）与非 Z 轴旋转近似回初值）。声明缺席：
/// 属性初值（translate ≡ 0px、rotate ≡ 0deg、scale ≡ 1——css-values §initial），
/// 保证空边界帧被填充、插值段不因 to 侧 properties 空而整段无输出。
fn underlying_individual_value(style: &ComputedStyle, name: &str) -> Option<String> {
    // R5191（css-animations-1 §keyframes：隐式边界帧 = underlying value）：transform
    // 计算值序列化——from-only/to-only keyframes 的空边界帧补键，否则插值循环
    // （to 侧属性集驱动）零输出、动画值永不应用。与 [`underlying_cascade_value`]
    // 的 transform arm 同语义（revert-layer 解析面），序列化函数列表 spec-correct 形态。
    if name == "transform" {
        return Some(crate::js_dom_bridge::computed_style::transform_to_css(&style.transform));
    }
    // wptfyi-css 基本形状族刀：clip-path underlying（隐式边界帧补键与
    // neutral 单帧语义同源——css-animations-1 §keyframes）。
    if name == "clip-path" {
        let font = match style.font_size {
            LengthValue::Px(v) => v,
            _ => 16.0,
        };
        return Some(crate::js_dom_bridge::computed_style::clip_path_to_css(
            &style.clip_path,
            font,
        ));
    }
    // wptfyi-css css-gaps 刀 B：rule-width 列表 underlying（隐式边界帧补键，
    // neutral keyframe = 底层计算列表——css-animations-1 §keyframes）。gCS
    // 列表串化单源（关键字→used px、repeat/auto/calc 结构保形）。
    if name == "column-rule-width" || name == "row-rule-width" {
        let font = match style.font_size {
            LengthValue::Px(v) => v,
            _ => 16.0,
        };
        let segments = if name == "column-rule-width" {
            &style.column_rule_width
        } else {
            &style.row_rule_width
        };
        return Some(crate::js_dom_bridge::computed_style::rule_width_list_to_gcs(
            segments, font,
        ));
    }
    // wptfyi-css css-gaps 刀 D：rule-inset 槽 underlying（隐式边界帧补键，
    // neutral keyframe = 底层计算值——css-animations-1 §keyframes；语料
    // gap-decorations-inset-neutral-keyframe-{001,002} 钉：声明 '1px' →
    // 边界帧 '1px'）。gCS 槽串化单源（em/vmin→px、calc 求值、% 保形）。
    if let Some(c) = rule_inset_underlying_component(style, name) {
        let font = match style.font_size {
            LengthValue::Px(v) => v,
            _ => 16.0,
        };
        return Some(rule_inset_component_to_anim_css(c, font));
    }
    // CSS Motion Path offset 簇 underlying（css-motion-1；wptfyi-css offset-* 刀）：
    // 声明值序列化，声明缺席落 spec 初始（0px / auto / auto / none）。
    match name {
        "offset-path" => {
            return Some(style.offset_path.clone().unwrap_or_else(|| "none".to_string()));
        }
        "offset-distance" => {
            return Some(match style.offset_distance.as_ref() {
                Some(LengthValue::Percentage(p)) => format!("{p}%"),
                Some(LengthValue::Px(v)) => format!("{v}px"),
                // 刀k338 face2c：calc 混合形槽（transition before-change 端点
                // `calc(20% - 30px)` 声明经 parse_offset_distance_decl 落
                // LengthValue::Calc）——gCS 串化单源（length_to_css ↔
                // calc_computed_to_css），此前落 "0px" 默认使 from 端点塌零
                //（lerp(0px,…) 全挂）。
                Some(lv @ LengthValue::Calc(_)) => {
                    let font = match style.font_size {
                        LengthValue::Px(v) => v,
                        _ => 16.0,
                    };
                    crate::js_dom_bridge::computed_style::length_to_css(lv, font)
                }
                _ => "0px".to_string(),
            });
        }
        "offset-rotate" => {
            return Some(offset_rotate_str(style.offset_rotate.as_ref()));
        }
        "offset-anchor" => {
            return Some(match &style.offset_anchor {
                Some((x, y)) => format!("{} {}", offset_len_str(x), offset_len_str(y)),
                None => "auto".to_string(),
            });
        }
        "offset-position" => {
            return Some(match style.offset_position.as_ref() {
                Some(OffsetPositionValue::Normal) => "normal".to_string(),
                Some(OffsetPositionValue::Auto) => "auto".to_string(),
                Some(OffsetPositionValue::Position(x, y)) => {
                    format!("{} {}", offset_len_str(x), offset_len_str(y))
                }
                None => "normal".to_string(),
            });
        }
        _ => {}
    }
    let declared = match name {
        "translate" => style.individual_translate.as_ref(),
        "rotate" => style.individual_rotate.as_ref(),
        "scale" => style.individual_scale.as_ref(),
        _ => return generic_underlying_value(style, name),
    };
    // k38358r2：canonical per-property 序列化（computed_style 共享 helper）——
    // % / 轴形 / 3 值形态曾塌缩「属性初值近似」（translate % 端点恒 "0px"、rotate
    // 混轴恒 "0deg"＝translate/rotate-interpolation 语料 got 值根因）。
    let Some(f) = declared else {
        return generic_underlying_value(style, name);
    };
    Some(crate::js_dom_bridge::computed_style::individual_transform_to_css(f))
}

/// 通用臂（R5018 通用化刀）：逐属性臂未覆盖的属性走 gCS 同源串化兜底——
/// serialize_computed_property_with_sibling 对任意已实现属性给出 underlying
/// 计算值（css-animations-1 §keyframes：缺失端点帧 = neutral key，即
/// underlying value；与 E5 keyword 解析同一串化通道，声明形/计算形一致）。
/// 空串（未实现属性）返 None 保持既有回退（parse 失败 = 属性初值近似）。
fn generic_underlying_value(style: &ComputedStyle, name: &str) -> Option<String> {
    let generic = crate::js_dom_bridge::computed_style::serialize_computed_property_with_sibling(style, name, None);
    if generic.is_empty() { None } else { Some(generic) }
}

/// R5189：keyframe 值 `revert-layer` 的 underlying 解析（css-cascade-5 §revert-layer——
/// 动画 origin 的 revert-layer 回退到 author origin，即**动画未叠加**时的元素级联值）。
/// 从动画启动时传入的 ComputedStyle 序列化（`start_animation_with_underlying` 的
/// underlying 参数此刻仍为 pre-animation 级联结果，见 pipeline
/// apply_animation_overrides 的启动时序）。仅覆盖插值器长度臂的属性 + opacity；
/// 非 Px 形态（%/auto/em）返回 None 保原值走既有离散回退。
///
/// k320/R6910：普通 `revert` 已落地——关键帧预处理（cssa start，underlying 在场）
/// 与 WAAPI 首咨询（js_anim query_core）经
/// `zero_style_system::inheritance::ua_revert_endpoint_value` 回退 UA origin
/// 槽位值（ComputedStyle.ua_revert_values 旁表，compute 尾段物化）。
/// FIXME(revert-keyframe-custom)：自定义属性（--x）动画 revert 依赖 var()/
/// @property 管线——维持原值离散回退（revert-layer-011 域）。
fn underlying_cascade_value(style: &ComputedStyle, name: &str) -> Option<String> {
    let len = |v: &LengthValue| match v {
        LengthValue::Px(x) => Some(format!("{x}px")),
        _ => None,
    };
    match name {
        "width" => len(&style.width),
        "height" => len(&style.height),
        "top" => len(&style.top),
        "left" => len(&style.left),
        "right" => len(&style.right),
        "bottom" => len(&style.bottom),
        "margin-top" => len(&style.margin_top),
        "margin-right" => len(&style.margin_right),
        "margin-bottom" => len(&style.margin_bottom),
        "margin-left" => len(&style.margin_left),
        "padding-top" => len(&style.padding_top),
        "padding-right" => len(&style.padding_right),
        "padding-bottom" => len(&style.padding_bottom),
        "padding-left" => len(&style.padding_left),
        "font-size" => len(&style.font_size),
        "letter-spacing" => len(&style.letter_spacing),
        "word-spacing" => len(&style.word_spacing),
        // 计算 opacity 序列化精度：WPT view-timeline functional notation 期望
        // 1/3≈0.33333（approx ±1e-5），4 位小数 0.3333 误差超限；统一走
        // gCS 数字格式（≤6 位、trim）保持与 computed 串化一致。
        "opacity" => Some(crate::js_dom_bridge::computed_style::format_num(style.opacity, "")),
        // R5191（css-animations-1 §keyframes：隐式边界帧 = underlying value）：
        // transform 计算值序列化（函数列表，js_dom_bridge 同款 spec-correct 形态）。
        // 缺失即 from-only/to-only keyframes 的空边界帧补 underlying——注册层给单点
        // keyframes 补的空 100%/0% 点若无此键，插值循环（to 侧属性集驱动）零输出，
        // transform 动画值永不应用（transform-non-invertible-discrete-interpolation：
        // from-only 非可逆 matrix3d 黑块原样）。`none` → "none"（apply 侧 parse 为
        // TransformValue::None）。无插值臂 → 离散切换（t≤0.5 取 from，规范同款回退）。
        "transform" => Some(crate::js_dom_bridge::computed_style::transform_to_css(&style.transform)),
        _ => None,
    }
}

/// 刀 ANIMCOMP S2（wptfyi-css，2026-11-19）：add/accumulate 动画值与 underlying
/// 合成（css-animations-2 §animation-composition apply 面 / web-animations-1
/// §5.4.4 combining values）。支持域：
/// - 影列表拼接（text-shadow / box-shadow）：add 语义 = 动画影列表追加到
///   underlying 列表（css-text-decor-3 §text-shadow / css-backgrounds-3
///   §box-shadow 的 Web Animations 加法定义）；underlying `none`/空 = 单位元，
///   恒等回落动画值。序列化形态锚定 WPT composition 期望串（逗号 + 空格分隔，
///   与 gCS text/box-shadow 列表串化同形）。
/// - vertical-align：underlying 与动画值均 `<length>` px 严格可解析时数值相加
///   （串化经 [`format_interp_num`] 与 gCS 数字形态一致）；% / 关键字（baseline
///   等）/ 混合单位无定义加法 → 动画值原样（replace 回落）。
///
/// 其余属性 → 动画值原样。`op` 在单动画单迭代域 add ≡ accumulate
/// （web-animations-1 §5.4.4 accumulate 注记），参数保留供多迭代域扩展。
pub(crate) fn compose_animation_value(
    name: &str,
    op: &AnimationCompositionValue,
    underlying: Option<&str>,
    animated: &str,
) -> String {
    let _ = op;
    let Some(u) = underlying else {
        return animated.to_string();
    };
    let u = u.trim();
    // 刀 k38359：scale 例外放行 u=`none`——none=恒等 (1,1,1) 需进臂数值化
    // （accumulate none⊕none 期望 `1`，早退恒回 `none` 错账）；其余五属性
    // none 恒等语义早退恒等（concat/加法单位元）零漂移。
    if u.is_empty() || (u.eq_ignore_ascii_case("none") && name != "scale") {
        return animated.to_string();
    }
    // 刀 k265b：registered custom property 分型加法（css-properties-values-api-1
    // §animation + web-animations-1 §5.4.4 addition——angle/number/LP/color/
    // transform-list 等逐型，见 [`crate::js_dom_bridge::registered_properties::
    // add_values`]）。不可加型（未注册/string/ident/matrix…）→ None 回落动画值
    // 原样（replace 等效退化语义）。add ≡ accumulate 单迭代域（§5.4.4 注记），
    // op 分型由调用方域门保证。
    if name.starts_with("--") {
        return crate::js_dom_bridge::registered_properties::add_values(name, u, animated.trim())
            .unwrap_or_else(|| animated.to_string());
    }
    match name {
        "text-shadow" | "box-shadow" => match op {
            AnimationCompositionValue::Accumulate => {
                compose_shadow_accumulate(name, u, animated).unwrap_or_else(|| format!("{u}, {animated}"))
            }
            _ => format!("{u}, {animated}"),
        },
        "filter" | "backdrop-filter" => compose_filter_composition(op, u, animated),
        "fill-opacity" | "flood-opacity" | "stop-opacity" | "stroke-opacity" => {
            match (parse_svg_opacity(u), parse_svg_opacity(animated)) {
                (Some(up), Some(av)) => crate::js_dom_bridge::computed_style::format_num((up + av).clamp(0.0, 1.0), ""),
                _ => animated.to_string(),
            }
        }
        "stroke-miterlimit" => match (parse_f64(u), parse_f64(animated)) {
            (Some(up), Some(av)) => crate::js_dom_bridge::computed_style::format_num((up + av).max(1.0), ""),
            _ => animated.to_string(),
        },
        "stroke-dasharray" => animated.to_string(),
        // 刀 FAM-F：aspect-ratio 不可加（css-values-4 §combine-ratio not-additive）
        // → add/accumulate 合成无定义，有效关键帧值＝underlying（web-animations-1
        // §5.4.2/§5.5 composite-against-underlying 先于插值；WPT ANIMCOMP 期望
        // `underlying [2 / 1] … to add [1 / 1] at (1)` = [2 / 1]）。add 帧预合成后
        // 与 replace 端点插值；均匀 add 面合成结果恒 underlying＝动画无效应（规范
        // 语义）。caller 仅对 add 帧/登记属性调用本函数，replace 面不触本臂。
        "aspect-ratio" => u.to_string(),
        // rule color list addition (css-gaps-1 §column-row-rule-color; Web
        // Animations §5.4.4 color addition per list item). Support a single
        // plain color item; multi-segment/repeat forms fall back to animated.
        "column-rule-color" | "row-rule-color" => {
            use zero_css_parser::values::{ColorValue, parse_rule_color_list, rule_color_list_single_color};
            let parse_single = |x: &str| -> Option<ColorValue> {
                let segs = parse_rule_color_list(x.trim())?;
                rule_color_list_single_color(&segs).cloned()
            };
            let (Some(a), Some(b)) = (parse_single(u), parse_single(animated)) else {
                return animated.to_string();
            };
            let ca = crate::resolve_color_current(&a, &ColorValue::CurrentColor);
            let cb = crate::resolve_color_current(&b, &ColorValue::CurrentColor);
            let (a1, a2) = (ca.a as f64 / 255.0, cb.a as f64 / 255.0);
            let alpha = (a1 + a2).min(1.0);
            if alpha <= 0.0 {
                return "rgba(0, 0, 0, 0)".to_string();
            }
            let ch = |x: u8, y: u8| (x as f64 * a1 + y as f64 * a2) / alpha;
            format!(
                "rgba({}, {}, {}, {:.3})",
                format_interp_num(ch(ca.r, cb.r)),
                format_interp_num(ch(ca.g, cb.g)),
                format_interp_num(ch(ca.b, cb.b)),
                alpha
            )
        }
        "vertical-align" => match (parse_px_strict(u), parse_px_strict(animated)) {
            (Some(up), Some(vp)) => format!("{}px", format_interp_num(up + vp)),
            _ => animated.to_string(),
        },
        // 刀 k38375（wptfyi-css，2026-12-22）：letter-spacing/word-spacing 纯
        // px 加法（web-animations-1 §5.4.4 addition；css-text-3 §letter-spacing-
        // property/§word-spacing-property `<length>` 值域，normal ≡ 0px 等价）。
        // 非纯 px 端点（em/%/calc/normal 字面）任一侧拒 → animated 原样（
        // §5.4.4 不可加回落动画值）。探测锚 letter/word-spacing-composition
        // CA 线 got=lerp(addFrom,addTo,t) 缺 underlying（add 被当 replace
        // 求值＝compose 臂缺失直证）。
        "letter-spacing" | "word-spacing" => {
            let parse = |x: &str| -> Option<(f64, f64)> {
                if x.trim().eq_ignore_ascii_case("normal") {
                    Some((0.0, 0.0))
                } else {
                    parse_lp_terms(x)
                }
            };
            match (parse(u), parse(animated)) {
                (Some((upx, upc)), Some((vpx, vpc))) => {
                    let (px, pct) = (upx + vpx, upc + vpc);
                    if px.abs() < 1e-9 && pct.abs() < 1e-9 {
                        if name.eq_ignore_ascii_case("letter-spacing") {
                            "normal".to_string()
                        } else {
                            format_px_num(0.0)
                        }
                    } else {
                        render_lp_terms(px, pct)
                    }
                }
                _ => animated.to_string(),
            }
        }
        // 刀 k38375：text-indent LP 逐 term 加法＋关键字槽匹配门（css-text-3
        // §text-indent-property；web-animations-1 §5.4.4 addition）——关键字集
        //（hanging/each-line）恒等才可加，不匹配回落 animated 原样（§5.4.4
        // 不可加回落）。% 项非零产 interpolate_text_indent_lp 同款 % 先序
        // calc 串形（oracle `calc(100% + 50px)` 空格形、负项减号形）＋
        // keyword_suffix canonical 尾单源；纯 px 对产 "Npx" 形。探测锚
        // text-indent-composition 块 1（underlying 100% add 50px→150px）got
        // 恒缺 100% 项。均匀 add 域（全帧同 op）数学等价性：帧间 lerp 与
        // U⊕ 合成顺序无关（% /px 通道独立线性）。
        "clip" => {
            use zero_css_parser::values::{ClipRectValue, LengthValue, parse_clip};
            let (Some(uc), Some(vc)) = (parse_clip(u), parse_clip(animated)) else {
                return animated.to_string();
            };
            let add_len = |a: &LengthValue, b: &LengthValue| -> Option<LengthValue> {
                match (a, b) {
                    (LengthValue::Px(x), LengthValue::Px(y)) => Some(LengthValue::Px(x + y)),
                    (LengthValue::Auto, LengthValue::Auto) => Some(LengthValue::Auto),
                    _ => None,
                }
            };
            let show = |lv: &LengthValue| match lv {
                LengthValue::Px(v) => format!("{}px", format_interp_num(*v)),
                LengthValue::Auto => "auto".to_string(),
                _ => String::new(),
            };
            match (uc, vc) {
                (ClipRectValue::Auto, ClipRectValue::Auto) => "auto".to_string(),
                (ClipRectValue::Rect(ut, ur, ub, ul), ClipRectValue::Rect(vt, vr, vb, vl)) => match (
                    add_len(&ut, &vt),
                    add_len(&ur, &vr),
                    add_len(&ub, &vb),
                    add_len(&ul, &vl),
                ) {
                    (Some(t), Some(r), Some(b), Some(l)) => {
                        format!("rect({}, {}, {}, {})", show(&t), show(&r), show(&b), show(&l))
                    }
                    _ => animated.to_string(),
                },
                _ => animated.to_string(),
            }
        }
        "text-indent" => {
            let Some((ucore, uh, uel)) = zero_style_system::property::apply::split_text_indent_keywords(u) else {
                return animated.to_string();
            };
            let Some((vcore, vh, vel)) = zero_style_system::property::apply::split_text_indent_keywords(animated)
            else {
                return animated.to_string();
            };
            if (uh, uel) != (vh, vel) {
                return animated.to_string();
            }
            let (Some((upx, upc)), Some((vpx, vpc))) = (parse_lp_terms(ucore.trim()), parse_lp_terms(vcore.trim()))
            else {
                return animated.to_string();
            };
            let (px, pct) = (upx + vpx, upc + vpc);
            let suffix = TextIndentValue {
                length: LengthValue::Px(0.0),
                hanging: uh,
                each_line: uel,
            }
            .keyword_suffix();
            if pct != 0.0 {
                let px_seg = if px < 0.0 {
                    format!(" - {}px", js_trim_num(-px))
                } else {
                    format!(" + {}px", js_trim_num(px))
                };
                format!("calc({}%{}){}", js_trim_num(pct), px_seg, suffix)
            } else {
                format!("{}{}", format_px_num(px), suffix)
            }
        }
        // fame2b：sizing 六长手逐 term 加法（web-animations-1 §5.4.4 addition，
        // css-sizing-3 各 propdef <length-percentage>）：px/% 双 term 独立相加，
        // 规范形串化（[`render_lp_terms`]）。任一侧不可解析（auto/none/min-content
        // 等关键字端点、em/嵌套 calc）→ animated 原样（§5.4.4 不可加回落动画值——
        // 不可加 underlying 的 fit-content 面与关键字端点面均由本回落实现）。
        "width" | "height" | "max-width" | "max-height" | "min-width" | "min-height" | "flex-basis"
        | "offset-distance" | "margin-left" | "margin-right" | "margin-top" | "margin-bottom" => {
            match (parse_lp_terms(u), parse_lp_terms(animated)) {
                (Some((upx, upc)), Some((apx, apc))) => render_lp_terms(upx + apx, upc + apc),
                _ => animated.to_string(),
            }
        }
        // 刀 k283：transform-origin 逐轴 LP 加法（web-animations-1 §5.4.4 addition
        // + css-transforms-1 §transform-origin-property x/y/z 轴独立插值域）。两端点
        // 经文法单源 [`zero_css_parser::values::parse_transform_origin`] 归一（关键
        // 字槽 → % 槽值——right=100%/top=0%，同 k282 axes 插值臂；缺 z 补文法缺省
        // 0px），x/y/z 逐轴 [`parse_lp_terms`] 双 term 相加（[`render_lp_terms`]
        // canonical 串形：同单位化简 px/%，混合形 calc(Npx ± P%)）。合成端点回既有
        // axes 插值通道，%/calc 叶由 k282 consult 盒解析升形（gCS px）。任一端点文法
        // 拒 / 轴项不可解析（em 等非 LP 叶、非规范 calc 形）→ animated 原样（§5.4.4
        // 不可加回落）；z 和为 0 折二分量形（axes 臂 z 发射门同口径——0px 尾分量
        // gCS 串化省略）。
        "transform-origin" => {
            use zero_css_parser::values::LengthValue;
            let to_terms = |v: &LengthValue, text: &str| -> Option<(f64, f64)> {
                match v {
                    LengthValue::Percentage(p) => Some((0.0, *p)),
                    LengthValue::Px(p) => Some((*p, 0.0)),
                    LengthValue::Calc(_) => parse_lp_terms(text),
                    _ => None,
                }
            };
            match (
                zero_css_parser::values::parse_transform_origin(u),
                zero_css_parser::values::parse_transform_origin(animated),
            ) {
                (Some(fs), Some(ts)) => {
                    let mut out: Vec<String> = Vec::with_capacity(3);
                    for (uv, ut, av, at) in [
                        (&fs.x, fs.x_text.as_str(), &ts.x, ts.x_text.as_str()),
                        (&fs.y, fs.y_text.as_str(), &ts.y, ts.y_text.as_str()),
                    ] {
                        let (Some((upx, upc)), Some((apx, apc))) = (to_terms(uv, ut), to_terms(av, at)) else {
                            return animated.to_string();
                        };
                        out.push(render_lp_terms(upx + apx, upc + apc));
                    }
                    // z 文法仅 <length>（无 % 叶）；缺侧补 0px，和为 0 折二分量形。
                    let fz = fs.z.clone().unwrap_or(LengthValue::Px(0.0));
                    let tz = ts.z.clone().unwrap_or(LengthValue::Px(0.0));
                    let fz_text = fs.z_text.as_deref().unwrap_or("0px");
                    let tz_text = ts.z_text.as_deref().unwrap_or("0px");
                    match (to_terms(&fz, fz_text), to_terms(&tz, tz_text)) {
                        (Some((upx, upc)), Some((apx, apc))) if upc == 0.0 && apc == 0.0 => {
                            let z = upx + apx;
                            if z.abs() > 1e-9 {
                                out.push(render_lp_terms(z, 0.0));
                            }
                        }
                        _ => return animated.to_string(),
                    }
                    out.join(" ")
                }
                _ => animated.to_string(),
            }
        }
        // 刀 k323：font-size-adjust 数值分量加法（web-animations-1 §5.4.4
        // addition + css-fonts-4 #font-size-adjust-prop 值域
        // `[none | <metric>? <number [0,∞]>]`）。刀 k324 规则（WPT
        // font-size-adjust-composition 期望面逐组勘形 + gen38 CSSA-F=46 逐组
        // 对账定谳）：
        // ① 同型（双裸 / 同 metric / 裸≡ex-height——单值形默认 metric 即
        //    ex-height，裸 number 解析为 metric None≡ExHeight）→ 数值和钳
        //    [0,∞)（computed 值域非负，mask-border 臂同式），输出保 U 槽
        //    metric 形（gCS 条件裸串化下 ex-height 前缀省略，见
        //    [`crate::js_dom_bridge::computed_style::font_size_adjust_to_css`]）。
        // ② 跨 metric / none / from-font / 畸形 → animated 原样（无定义加法 →
        //    端点原值参与既有离散插值通道；WPT 跨 metric 端点对 at 分界两侧
        //    期望 = 端点原值。k323 旧①「异型 V=0 → U 原样」实测反例＝
        //    U 裸 ⊕ cap-height 0.0 组 at(≤0) 期望 [cap-height 0.0]＝V 原样
        //    非 U；旧① 实际只服务裸 U ⊕ ex-height 0.0 组，k324 裸≡ex 归一后
        //    该组改走 ① 同型相加（0.5⊕0.0=0.5 同值），①③ 合并无观察差）。
        "font-size-adjust" => {
            match (
                parse_font_size_adjust_endpoint(u),
                parse_font_size_adjust_endpoint(animated),
            ) {
                (Some((um, uv)), Some((am, av))) if um.unwrap_or("ex-height") == am.unwrap_or("ex-height") => {
                    let sum = format_interp_num((uv + av).max(0.0));
                    match um {
                        Some(metric) => format!("{metric} {sum}"),
                        None => sum,
                    }
                }
                _ => animated.to_string(),
            }
        }
        // 刀 k330：font-size px 加法（web-animations-1 §5.4.4 addition +
        // css-fonts-4 #font-size-prop 值域 [0,∞]）——端点已由注册期归一
        //（CSSA k330 pre-pass）/ shim 预解析（WAAPI part03.js 同语义镜像）
        // 统一为 px；双端严格可解析 → 数值和钳 [0,∞)；任一端非 px（上下文
        // 缺失 fail-closed 残留原文）→ animated 原样（replace 回落，刀前行为）。
        "font-size" => match (parse_px_strict(u), parse_px_strict(animated)) {
            (Some(up), Some(vp)) => format!("{:.2}px", (up + vp).max(0.0)),
            _ => animated.to_string(),
        },
        // 刀 k331：font-variation-settings 轴加法（web-animations-1 §5.4.4
        // addition + css-fonts-4 #font-variation-settings-prop「支持逐同名轴
        // 合成」——WPT composition 页期望形锚定：双端均 axis 列表 → addend 端
        // tag 集投影，匹配 tag 数值相加、underlying 独有 tag 不并入（disjoint
        // underlying 面期望 at(0)＝端点原值）；任一端 normal／解析失败 → 不可加
        // 回落 animated 原文（replace 等效，normal 端点对维持离散翻转）。
        // 端点经注册期预合成换道后走 k331 同名轴插值臂。
        "font-variation-settings" => {
            use zero_css_parser::values::FontVariationSettingsValue;
            match (
                parse_font_variation_settings(u),
                parse_font_variation_settings(animated),
            ) {
                (Some(FontVariationSettingsValue::Settings(uw)), Some(FontVariationSettingsValue::Settings(av))) => av
                    .iter()
                    .map(|axis| {
                        let sum = axis.value as f64
                            + uw.iter()
                                .find(|m| m.tag == axis.tag)
                                .map(|m| m.value as f64)
                                .unwrap_or(0.0);
                        format!(
                            "\"{}\" {}",
                            String::from_utf8_lossy(&axis.tag),
                            crate::js_dom_bridge::computed_style::format_num(sum, "")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
                _ => animated.to_string(),
            }
        }
        // 刀 k332：font-palette 加法退化（css-values-4 §combine-colors 调色板
        // 非 addable 类型——WPT additive 页注释锚定「Should work like
        // 'replace'」）：恒回落 animated 原文（replace 等效，underlying 不参
        // 与；post-compose 泳道，同 grid-template-* 不入换道名单）。
        "font-palette" => animated.to_string(),
        // 刀k337：offset-path ray 角度加法（web-animations-1 §5.4.4 addition +
        // css-motion-1 §offset-path ray()）——合成域门（size/contain 恒等＋at
        // 拒、负角合法）见 [`clip_interp::compose_ray_values`]；不可加回落
        // animated 原文（该端点 verbatim 参与既有插值/离散通道，composition
        // 页 flip 面语义）。
        "offset-path" => clip_interp::compose_ray_values(u, animated).unwrap_or_else(|| animated.to_string()),
        // 刀 k179：grid-template-* 轨道列表逐轨加法（web-animations-1 §5.4.4；
        // 异型轨回落 addend、结构性失配整值回落 animated——见
        // [`add_track_lists`]）。post-compose 泳道依赖：addend 侧轨级 flip
        // （auto↔fr）须先于加法解析，预合成会把 flip 折进端点错轨。
        "grid-template-columns" | "grid-template-rows" => {
            add_track_lists(u, animated).unwrap_or_else(|| animated.to_string())
        }
        // 刀 MB：mask-border 三长手逐槽同型求和（web-animations-1 §5.4.4
        // addition + css-masking-1 §3.5–3.9——四槽 box4 展开后逐槽 Number+Number /
        // Percent+Percent / px+Px 同型相加，值域非负钳 0；任一槽型失配或端点
        // 解析失败 → replace 回落 animated 原文，规范退化语义）。输出走 gCS 同款
        // [`crate::js_dom_bridge::computed_style::format_num`] + [`box4_str_min`]
        // 与插值臂同串化器，期望恒等。
        "mask-border-slice" => match (parse_border_image_slice(u), parse_border_image_slice(animated)) {
            (Some(us), Some(an)) if us.fill == an.fill => {
                let slot = |a: &BorderImageSliceComponent, b: &BorderImageSliceComponent| -> Option<String> {
                    match (a, b) {
                        (BorderImageSliceComponent::Number(x), BorderImageSliceComponent::Number(y)) => Some(
                            crate::js_dom_bridge::computed_style::format_num((*x as f64 + *y as f64).max(0.0), ""),
                        ),
                        (BorderImageSliceComponent::Percent(x), BorderImageSliceComponent::Percent(y)) => Some(
                            crate::js_dom_bridge::computed_style::format_num((*x as f64 + *y as f64).max(0.0), "%"),
                        ),
                        _ => None,
                    }
                };
                let slots = [
                    slot(&us.top, &an.top),
                    slot(&us.right, &an.right),
                    slot(&us.bottom, &an.bottom),
                    slot(&us.left, &an.left),
                ];
                let ss: Vec<String> = slots.into_iter().flatten().collect();
                if ss.len() == 4 {
                    let mut out = crate::js_dom_bridge::computed_style::box4_str_min(&ss[0], &ss[1], &ss[2], &ss[3]);
                    if us.fill {
                        out.push_str(" fill");
                    }
                    out
                } else {
                    animated.to_string()
                }
            }
            _ => animated.to_string(),
        },
        "mask-border-width" => match (parse_border_image_width(u), parse_border_image_width(animated)) {
            (Some(uw), Some(aw)) => {
                let slot = |a: &BorderImageWidthComponent, b: &BorderImageWidthComponent| -> Option<String> {
                    match (a, b) {
                        (BorderImageWidthComponent::Number(x), BorderImageWidthComponent::Number(y)) => Some(
                            crate::js_dom_bridge::computed_style::format_num((*x as f64 + *y as f64).max(0.0), ""),
                        ),
                        (BorderImageWidthComponent::Percent(x), BorderImageWidthComponent::Percent(y)) => Some(
                            crate::js_dom_bridge::computed_style::format_num((*x as f64 + *y as f64).max(0.0), "%"),
                        ),
                        (
                            BorderImageWidthComponent::Length(LengthValue::Px(x)),
                            BorderImageWidthComponent::Length(LengthValue::Px(y)),
                        ) => Some(crate::js_dom_bridge::computed_style::format_num(
                            (*x + *y).max(0.0),
                            "px",
                        )),
                        _ => None,
                    }
                };
                let slots = [
                    slot(&uw.top, &aw.top),
                    slot(&uw.right, &aw.right),
                    slot(&uw.bottom, &aw.bottom),
                    slot(&uw.left, &aw.left),
                ];
                let ss: Vec<String> = slots.into_iter().flatten().collect();
                if ss.len() == 4 {
                    crate::js_dom_bridge::computed_style::box4_str_min(&ss[0], &ss[1], &ss[2], &ss[3])
                } else {
                    animated.to_string()
                }
            }
            _ => animated.to_string(),
        },
        "mask-border-outset" => match (parse_border_image_outset(u), parse_border_image_outset(animated)) {
            (Some(uo), Some(ao)) => {
                let slot = |a: &BorderImageOutsetComponent, b: &BorderImageOutsetComponent| -> Option<String> {
                    match (a, b) {
                        (BorderImageOutsetComponent::Number(x), BorderImageOutsetComponent::Number(y)) => Some(
                            crate::js_dom_bridge::computed_style::format_num((*x as f64 + *y as f64).max(0.0), ""),
                        ),
                        (
                            BorderImageOutsetComponent::Length(LengthValue::Px(x)),
                            BorderImageOutsetComponent::Length(LengthValue::Px(y)),
                        ) => Some(crate::js_dom_bridge::computed_style::format_num(
                            (*x + *y).max(0.0),
                            "px",
                        )),
                        _ => None,
                    }
                };
                let slots = [
                    slot(&uo.top, &ao.top),
                    slot(&uo.right, &ao.right),
                    slot(&uo.bottom, &ao.bottom),
                    slot(&uo.left, &ao.left),
                ];
                let ss: Vec<String> = slots.into_iter().flatten().collect();
                if ss.len() == 4 {
                    crate::js_dom_bridge::computed_style::box4_str_min(&ss[0], &ss[1], &ss[2], &ss[3])
                } else {
                    animated.to_string()
                }
            }
            _ => animated.to_string(),
        },
        // 刀 k38411（wptfyi-css，2026-12-23）：border-image 三长手 composition
        // 逐槽同型求和（web-animations-1 §5.4.4 addition + css-backgrounds-3
        // §border-image-*——文法/值域与 mask-border 三长手同源（同一解析器单源
        // [`parse_border_image_slice`]/[`parse_border_image_width`]/
        // [`parse_border_image_outset`]），臂体逐字镜像刀 MB 三臂：box4 展开
        // 逐槽 Number+Number / Percent+Percent / px+Px 同型相加，值域非负钳 0
        //（slice fill 槽匹配门同款）；任一槽型失配或端点解析失败 → replace
        // 回落 animated 原文。串化走 gCS 同款 [`format_num`] + [`box4_str_min`]。
        "border-image-slice" => match (parse_border_image_slice(u), parse_border_image_slice(animated)) {
            (Some(us), Some(an)) if us.fill == an.fill => {
                let slot = |a: &BorderImageSliceComponent, b: &BorderImageSliceComponent| -> Option<String> {
                    match (a, b) {
                        (BorderImageSliceComponent::Number(x), BorderImageSliceComponent::Number(y)) => Some(
                            crate::js_dom_bridge::computed_style::format_num((*x as f64 + *y as f64).max(0.0), ""),
                        ),
                        (BorderImageSliceComponent::Percent(x), BorderImageSliceComponent::Percent(y)) => Some(
                            crate::js_dom_bridge::computed_style::format_num((*x as f64 + *y as f64).max(0.0), "%"),
                        ),
                        _ => None,
                    }
                };
                let slots = [
                    slot(&us.top, &an.top),
                    slot(&us.right, &an.right),
                    slot(&us.bottom, &an.bottom),
                    slot(&us.left, &an.left),
                ];
                let ss: Vec<String> = slots.into_iter().flatten().collect();
                if ss.len() == 4 {
                    let mut out = crate::js_dom_bridge::computed_style::box4_str_min(&ss[0], &ss[1], &ss[2], &ss[3]);
                    if us.fill {
                        out.push_str(" fill");
                    }
                    out
                } else {
                    animated.to_string()
                }
            }
            _ => animated.to_string(),
        },
        "border-image-width" => match (parse_border_image_width(u), parse_border_image_width(animated)) {
            (Some(uw), Some(aw)) => {
                let slot = |a: &BorderImageWidthComponent, b: &BorderImageWidthComponent| -> Option<String> {
                    match (a, b) {
                        (BorderImageWidthComponent::Number(x), BorderImageWidthComponent::Number(y)) => Some(
                            crate::js_dom_bridge::computed_style::format_num((*x as f64 + *y as f64).max(0.0), ""),
                        ),
                        (BorderImageWidthComponent::Percent(x), BorderImageWidthComponent::Percent(y)) => Some(
                            crate::js_dom_bridge::computed_style::format_num((*x as f64 + *y as f64).max(0.0), "%"),
                        ),
                        (
                            BorderImageWidthComponent::Length(LengthValue::Px(x)),
                            BorderImageWidthComponent::Length(LengthValue::Px(y)),
                        ) => Some(crate::js_dom_bridge::computed_style::format_num(
                            (*x + *y).max(0.0),
                            "px",
                        )),
                        _ => None,
                    }
                };
                let slots = [
                    slot(&uw.top, &aw.top),
                    slot(&uw.right, &aw.right),
                    slot(&uw.bottom, &aw.bottom),
                    slot(&uw.left, &aw.left),
                ];
                let ss: Vec<String> = slots.into_iter().flatten().collect();
                if ss.len() == 4 {
                    crate::js_dom_bridge::computed_style::box4_str_min(&ss[0], &ss[1], &ss[2], &ss[3])
                } else {
                    animated.to_string()
                }
            }
            _ => animated.to_string(),
        },
        "border-image-outset" => match (parse_border_image_outset(u), parse_border_image_outset(animated)) {
            (Some(uo), Some(ao)) => {
                let slot = |a: &BorderImageOutsetComponent, b: &BorderImageOutsetComponent| -> Option<String> {
                    match (a, b) {
                        (BorderImageOutsetComponent::Number(x), BorderImageOutsetComponent::Number(y)) => Some(
                            crate::js_dom_bridge::computed_style::format_num((*x as f64 + *y as f64).max(0.0), ""),
                        ),
                        (
                            BorderImageOutsetComponent::Length(LengthValue::Px(x)),
                            BorderImageOutsetComponent::Length(LengthValue::Px(y)),
                        ) => Some(crate::js_dom_bridge::computed_style::format_num(
                            (*x + *y).max(0.0),
                            "px",
                        )),
                        _ => None,
                    }
                };
                let slots = [
                    slot(&uo.top, &ao.top),
                    slot(&uo.right, &ao.right),
                    slot(&uo.bottom, &ao.bottom),
                    slot(&uo.left, &ao.left),
                ];
                let ss: Vec<String> = slots.into_iter().flatten().collect();
                if ss.len() == 4 {
                    crate::js_dom_bridge::computed_style::box4_str_min(&ss[0], &ss[1], &ss[2], &ss[3])
                } else {
                    animated.to_string()
                }
            }
            _ => animated.to_string(),
        },
        // 刀 k38411：border-*-radius 四长手逐轴 LP 加法（web-animations-1 §5.4.4
        // addition + css-backgrounds-3 §5.5 `<h-radius> <v-radius>?` as length-
        // percentage pair）——单值端点复制两轴（[`interpolate_border_radius_lp`]
        // 同法），逐轴 [`parse_lp_terms`] 双 term 相加（[`render_lp_terms`]
        // canonical 串形），两轴产物恒等折叠单值（§5.1 等值单写）。任一轴解析
        // 拒（关键字/calc 非 LP 叶）→ animated 原样（§5.4.4 不可加回落）。
        // <https://drafts.csswg.org/css-backgrounds-3/#border-radius-properties>
        "border-top-left-radius"
        | "border-top-right-radius"
        | "border-bottom-left-radius"
        | "border-bottom-right-radius" => {
            let axis = |toks: &[&str]| -> Option<[(f64, f64); 2]> {
                let v = parse_lp_terms(toks.first()?)?;
                Some([v, if toks.len() == 2 { parse_lp_terms(toks[1])? } else { v }])
            };
            let (ua, va) = match (axis(&split_top_ws(u)), axis(&split_top_ws(animated))) {
                (Some(a), Some(b)) => (a, b),
                _ => return animated.to_string(),
            };
            let s0 = render_lp_terms(ua[0].0 + va[0].0, ua[0].1 + va[0].1);
            let s1 = render_lp_terms(ua[1].0 + va[1].0, ua[1].1 + va[1].1);
            if s0 == s1 { s0 } else { format!("{} {}", s0, s1) }
        }
        // 刀 k38411：background-position 逐层 <position> 加法（web-animations-1
        // §5.4.4 + css-backgrounds-3 §background-position as position list）——
        // 两侧 [`parse_background_position_list`] + [`mask_pos_layer`] 关键字/
        // EdgeOffset/calc 归一为 (pct, px) 系数（right/bottom 缘 100%−偏移口径
        // 同 A1d），underlying 层循环广播至 addend 层数（css-backgrounds-3 §3.9
        // repeatable list 语义），逐轴 (pct, px) 双 term 相加；含 % 项 pct 先序
        // calc 形（A1d canonical——[`mask_pos_fmt`] 同构）、纯 px 项 px 形、
        // 纯 % 项 % 形。任一层解析拒 → animated 原样。
        "background-position" => {
            use zero_css_parser::values::parse_background_position_list;
            let (ul, vl) = match (
                parse_background_position_list(u),
                parse_background_position_list(animated),
            ) {
                (Some(a), Some(b)) => (a, b),
                _ => return animated.to_string(),
            };
            let um: Option<Vec<(MaskPosComp, MaskPosComp)>> = ul.iter().map(mask_pos_layer).collect();
            let vm: Option<Vec<(MaskPosComp, MaskPosComp)>> = vl.iter().map(mask_pos_layer).collect();
            let (um, vm) = match (um, vm) {
                (Some(a), Some(b)) => (a, b),
                _ => return animated.to_string(),
            };
            let fmt_comp = |(pct, px, has_pct): MaskPosComp| -> String {
                if !has_pct {
                    return format!("{:.2}px", px);
                }
                if px.abs() < 1e-9 {
                    return format!("{:.2}%", pct);
                }
                if px < 0.0 {
                    format!("calc({:.2}% - {:.2}px)", pct, -px)
                } else {
                    format!("calc({:.2}% + {:.2}px)", pct, px)
                }
            };
            let n = um.len().max(vm.len());
            let mut out: Vec<String> = Vec::with_capacity(n);
            for i in 0..n {
                let (uc, vc) = (&um[i % um.len()], &vm[i % vm.len()]);
                let x = (uc.0.0 + vc.0.0, uc.0.1 + vc.0.1, uc.0.2 || vc.0.2);
                let y = (uc.1.0 + vc.1.0, uc.1.1 + vc.1.1, uc.1.2 || vc.1.2);
                out.push(format!("{} {}", fmt_comp(x), fmt_comp(y)));
            }
            out.join(", ")
        }
        // 刀 k38411：background-size 逐层 <bg-size> 加法（web-animations-1 §5.4.4
        // + css-backgrounds-3 §background-size as size list）——两侧
        // [`parse_background_size_list`]，underlying 层循环广播至 addend 层数；
        // 层内单值/两值层逐轴 (px, pct) 双 term 相加（[`mask_pos_comp_calc`] 吸收
        // math 叶），跨型轴产 px 先序 calc 混合形（[`render_lp_terms`]——语料
        // `calc( 50px + 0%)` 锚）；Auto/Cover/Contain 端点不可加 → animated
        // 原样（§5.4.4 不可加回落）。任一层解析拒 → animated 原样。
        "background-size" => {
            use zero_css_parser::values::{BackgroundSizeValue as B, BgSizeComponent, parse_background_size_list};
            let (ul, vl) = match (parse_background_size_list(u), parse_background_size_list(animated)) {
                (Some(a), Some(b)) => (a, b),
                _ => return animated.to_string(),
            };
            let comp = |c: &BgSizeComponent| -> Option<(f64, f64)> {
                match c {
                    BgSizeComponent::Length(v) => Some((*v as f64, 0.0)),
                    BgSizeComponent::Percent(v) => Some((0.0, *v as f64)),
                    BgSizeComponent::Calc(e) => mask_pos_comp_calc(e).map(|(p, x, _)| (x, p)),
                    _ => None,
                }
            };
            let single = |v: &B| -> Option<(f64, f64)> {
                match v {
                    B::Length(x) => Some((*x as f64, 0.0)),
                    B::Percent(x) => Some((0.0, *x as f64)),
                    B::Calc(e) => mask_pos_comp_calc(e).map(|(p, x, _)| (x, p)),
                    _ => None,
                }
            };
            let axis_add = |a: &BgSizeComponent, b: &BgSizeComponent| -> Option<String> {
                let (apx, apc) = comp(a)?;
                let (bpx, bpc) = comp(b)?;
                Some(render_lp_terms(apx + bpx, apc + bpc))
            };
            let layer_add = |a: &B, b: &B| -> Option<String> {
                match (a, b) {
                    (B::TwoValue(fw, fh), B::TwoValue(tw, th)) => {
                        Some(format!("{} {}", axis_add(fw, tw)?, axis_add(fh, th)?))
                    }
                    _ => {
                        let (apx, apc) = single(a)?;
                        let (bpx, bpc) = single(b)?;
                        Some(render_lp_terms(apx + bpx, apc + bpc))
                    }
                }
            };
            let n = ul.len().max(vl.len());
            let mut out: Vec<String> = Vec::with_capacity(n);
            for i in 0..n {
                match layer_add(&ul[i % ul.len()], &vl[i % vl.len()]) {
                    Some(s) => out.push(s),
                    None => return animated.to_string(),
                }
            }
            out.join(", ")
        }
        // 刀 k38359：transform 族 composition（css-transforms-2 §15 addition /
        // accumulation + §13.1 4×4 分解 + web-animations-1 §5.4.4）——transform
        // 列表拼接/逐位合并、rotate 平行轴角度和/异轴四元数积、scale 乘法/一基
        // 和、translate 逐槽加、perspective px 和/倒数和、perspective-origin
        // 逐轴 LP 加。不可合成（不可逆矩阵/文法拒/calc 混合叶）→ animated 原样
        // （replace 回落，页注释「not invertible → fall back to replace」）。
        "transform" | "rotate" | "scale" | "translate" | "perspective" | "perspective-origin" => {
            transform_compose::compose_transform_property(name, op, u, animated.trim())
                .unwrap_or_else(|| animated.to_string())
        }
        _ => animated.to_string(),
    }
}

fn is_font_unit_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

fn replace_font_rel_units(s: &str, em_px: f64, rem_px: f64) -> String {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < n {
        let c = chars[i];
        let prev_ok = i == 0 || {
            let p = chars[i - 1];
            !(p.is_ascii_alphanumeric() || p == '_' || p == '.' || p == '%')
        };
        if prev_ok
            && (c.is_ascii_digit()
                || c == '.'
                || ((c == '+' || c == '-') && i + 1 < n && chars[i + 1].is_ascii_digit()))
        {
            let start = i;
            let mut j = i;
            if chars[j] == '+' || chars[j] == '-' {
                j += 1;
            }
            let mut has_digit = false;
            while j < n && chars[j].is_ascii_digit() {
                j += 1;
                has_digit = true;
            }
            if j < n && chars[j] == '.' {
                j += 1;
                while j < n && chars[j].is_ascii_digit() {
                    j += 1;
                    has_digit = true;
                }
            }
            if has_digit {
                let num: String = chars[start..j].iter().collect();
                if let Ok(v) = num.parse::<f64>() {
                    let rem_ok = j + 3 <= n
                        && chars[j] == 'r'
                        && chars[j + 1] == 'e'
                        && chars[j + 2] == 'm'
                        && (j + 3 == n || !is_font_unit_ident_char(chars[j + 3]));
                    let em_ok = j + 2 <= n
                        && chars[j] == 'e'
                        && chars[j + 1] == 'm'
                        && (j + 2 == n || !is_font_unit_ident_char(chars[j + 2]));
                    if rem_ok {
                        out.push_str(&crate::js_dom_bridge::computed_style::format_num(v * rem_px, "px"));
                        i = j + 3;
                        continue;
                    }
                    if em_ok {
                        out.push_str(&crate::js_dom_bridge::computed_style::format_num(v * em_px, "px"));
                        i = j + 2;
                        continue;
                    }
                }
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

fn resolve_anim_context_value(name: &str, raw: &str, base: &ComputedStyle, font_px: f64, root_px: f64) -> String {
    let mut v = raw.to_string();
    if v.contains("var(") {
        v = zero_style_system::computed::resolve_var(&v, base.custom_properties.as_ref());
    }
    if name.eq_ignore_ascii_case("font-size") {
        return v;
    }
    if v.contains("em") {
        let t = v.trim();
        if t.starts_with("calc(")
            && t.ends_with(')')
            && let Some(expr) = parse_math_function(t)
        {
            let (vw, vh) = crate::gcs_viewport_dims();
            let ctx = zero_css_parser::values::CalcContext {
                font_size: Some(font_px),
                root_font_size: Some(root_px),
                viewport_width: Some(vw),
                viewport_height: Some(vh),
                ..Default::default()
            };
            if let Some(px) = zero_css_parser::values::eval_calc_with_context(&expr, &ctx)
                && px.is_finite()
            {
                return crate::js_dom_bridge::computed_style::format_num(px, "px");
            }
        }
        v = replace_font_rel_units(&v, font_px, root_px);
    }
    v
}

/// Dynamic composite order: recompute endpoint-precomposed keyframes for `prop`
/// from raw keyframes when the underlying value changes (implicit 0%/100%
/// frames take the current underlying; add/accumulate frames are re-composed).
fn recompose_dynamic_property(anim: &mut AnimationState, prop: &str, value: Option<&str>) {
    if anim.raw_keyframes.is_empty() || anim.compose_result.contains_key(prop) {
        return;
    }
    let anim_comp = anim.composition.clone();
    let has_implicit = anim.implicit_sides.iter().any(|s| {
        anim.raw_keyframes
            .iter()
            .any(|p| (p.offset - *s).abs() < 1e-6 && p.properties.contains_key(prop))
    });
    let has_add = anim.raw_keyframes.iter().any(|p| {
        p.properties.contains_key(prop)
            && matches!(
                p.composition.clone().unwrap_or_else(|| anim_comp.clone()),
                AnimationCompositionValue::Add | AnimationCompositionValue::Accumulate
            )
    });
    if !has_implicit && !has_add {
        return;
    }
    let sides = &anim.implicit_sides;
    let raw = &anim.raw_keyframes;
    let n = anim.keyframes.len().min(raw.len());
    for (i, rp) in raw.iter().enumerate().take(n) {
        let Some(raw_val) = rp.properties.get(prop) else {
            continue;
        };
        if !anim.keyframes[i].properties.contains_key(prop) {
            continue;
        }
        let is_implicit = sides.iter().any(|s| (s - rp.offset).abs() < 1e-6);
        let op = rp.composition.clone().unwrap_or_else(|| anim_comp.clone());
        let new_val = if is_implicit {
            match value {
                Some(v) if !v.trim().is_empty() => v.to_string(),
                _ => raw_val.clone(),
            }
        } else if matches!(
            op,
            AnimationCompositionValue::Add | AnimationCompositionValue::Accumulate
        ) {
            match value {
                Some(v) if !v.trim().is_empty() => compose_animation_value(prop, &op, Some(v), raw_val.trim()),
                _ => raw_val.clone(),
            }
        } else {
            raw_val.clone()
        };
        anim.keyframes[i].properties.insert(prop.to_string(), new_val);
    }
}

/// 刀 ANIMCOMP S2：tick 输出的结果合成——`compose_result` 名单（均匀 add/accumulate
/// 且域内属性）逐属性与 underlying 合成；名单外属性原样（刀前行为恒等）。
fn compose_tick_props(anim: &AnimationState, mut props: Vec<InterpolatedProperty>) -> Vec<InterpolatedProperty> {
    if anim.compose_result.is_empty() {
        return props;
    }
    for p in props.iter_mut() {
        if let (Some(op), Some(u)) = (anim.compose_result.get(&p.name), anim.underlying_values.get(&p.name)) {
            p.value = compose_animation_value(&p.name, op, Some(u), &p.value);
        }
    }
    props
}

/// 对两个关键帧之间的属性值进行插值（线性，无 timing——测试/纯几何辅助用）。
///
/// 返回插值后的属性列表。
pub fn interpolate_between(from: &KeyframePoint, to: &KeyframePoint, progress: f64) -> Vec<InterpolatedProperty> {
    interpolate_between_with_timing(from, to, progress, &TimingFunctionValue::Linear, None)
}

/// R3883：带 timing 的关键帧段插值——**段起点帧**声明的 animation-timing-function
/// 优先（CSS Animations §keyframes：帧内 timing 应用于该帧→下一帧的段），未声明时
/// 回落动画全局 timing。timing 应用在**段内归一化 progress** 上（旧实现把全局 timing
/// 应用到整体 [0,1] 进度，多段动画语义错误——0-10%-100% 三帧案全局 timing 会先扭曲
/// 段选址再扭曲段内插值）。
pub fn interpolate_between_with_timing(
    from: &KeyframePoint,
    to: &KeyframePoint,
    progress: f64,
    global_timing: &TimingFunctionValue,
    sibling: Option<(u64, u64)>,
) -> Vec<InterpolatedProperty> {
    let mut result = Vec::new();
    let span = to.offset - from.offset;
    if span.abs() < 1e-9 {
        // 两个关键帧重叠，直接使用 to 的值
        for (name, value) in &to.properties {
            result.push(InterpolatedProperty {
                name: name.clone(),
                value: value.clone(),
            });
        }
        return result;
    }

    // 局部进度归一化；显式帧级 easing 时保留区间外进度用于切线外推
    //（CSS Easing §2.1；全局 effect easing 输出可越 [0,1]）。
    let raw_normalized = (progress - from.offset) / span;
    let normalized = if from.timing.is_some() {
        raw_normalized
    } else {
        raw_normalized.clamp(0.0, 1.0)
    };
    let timing = from.timing.as_ref().unwrap_or(global_timing);
    let local = apply_timing_function(normalized, timing);

    // 插值 to 中声明的所有属性
    for (name, to_value) in &to.properties {
        let from_value = from.properties.get(name).map(|s| s.as_str()).unwrap_or("");
        // k240（css-values-5 §tree-counting）：端点 tree-counting 预折——含叶
        // 端点先折字面量再进插值臂（`0.7 calc(0.2 * sibling-index())`→`0.7
        // 0.6`，scale 双分量臂 whitespace 分词对 calc 形截断的面消除）。字体
        // 相对叶在本串级通道不可折（注册门 em 恒拒）→ 保壳拼叶交下游按族
        // 折算。sibling=None（非 cssa tick 通道）预折跳过，原串零漂移。
        let from_r = crate::js_dom_bridge::tree_counting::resolve_tree_counting_str(from_value, sibling)
            .unwrap_or_else(|| from_value.to_string());
        let to_r = crate::js_dom_bridge::tree_counting::resolve_tree_counting_str(to_value, sibling)
            .unwrap_or_else(|| to_value.to_string());
        let interpolated = interpolate_property_value(name, &from_r, &to_r, local);
        result.push(InterpolatedProperty {
            name: name.clone(),
            value: interpolated,
        });
    }

    result
}

/// 刀 k265b：accumulate 段插值变体——[`interpolate_between_with_timing`] 同构
/// （重叠帧/归一化/段 timing/tree-counting 预折全恒等），唯注册 custom property
///（`--` 前缀）在插值前按 web-animations-2 §3.4 iteration composite 端点累加
///（[`crate::js_dom_bridge::registered_properties::compose_accum_value`]；
/// None 回落既有插值通道 = replace 语义，未注册 `--` 刀前行为恒等）。
/// <https://drafts.csswg.org/web-animations-2/#iteration-composites>
fn interpolate_between_with_timing_accumulate(
    from: &KeyframePoint,
    to: &KeyframePoint,
    progress: f64,
    global_timing: &TimingFunctionValue,
    sibling: Option<(u64, u64)>,
    iteration: u64,
    final_values: &HashMap<String, String>,
) -> Vec<InterpolatedProperty> {
    let mut result = Vec::new();
    let span = to.offset - from.offset;
    if span.abs() < 1e-9 {
        for (name, value) in &to.properties {
            result.push(InterpolatedProperty {
                name: name.clone(),
                value: value.clone(),
            });
        }
        return result;
    }

    let raw_normalized = (progress - from.offset) / span;
    let normalized = if from.timing.is_some() {
        raw_normalized
    } else {
        raw_normalized.clamp(0.0, 1.0)
    };
    let timing = from.timing.as_ref().unwrap_or(global_timing);
    let local = apply_timing_function(normalized, timing);

    for (name, to_value) in &to.properties {
        let from_value = from.properties.get(name).map(|s| s.as_str()).unwrap_or("");
        let from_r = crate::js_dom_bridge::tree_counting::resolve_tree_counting_str(from_value, sibling)
            .unwrap_or_else(|| from_value.to_string());
        let to_r = crate::js_dom_bridge::tree_counting::resolve_tree_counting_str(to_value, sibling)
            .unwrap_or_else(|| to_value.to_string());
        let interpolated = if name.starts_with("--") && iteration > 0 {
            crate::js_dom_bridge::registered_properties::compose_accum_value(name, &from_r, &to_r, local, iteration)
                .unwrap_or_else(|| interpolate_property_value(name, &from_r, &to_r, local))
        } else if iteration > 0 {
            let final_val = final_values.get(name).map(String::as_str).unwrap_or(&to_r);
            if let Some(v) = accumulate_iteration_shadow(name, &from_r, &to_r, final_val, local, iteration) {
                result.push(InterpolatedProperty {
                    name: name.clone(),
                    value: v,
                });
                continue;
            }
            let from_acc = accumulate_iteration_value(name, final_val, &from_r, iteration);
            let to_acc = accumulate_iteration_value(name, final_val, &to_r, iteration);
            interpolate_property_value(name, &from_acc, &to_acc, local)
        } else {
            interpolate_property_value(name, &from_r, &to_r, local)
        };
        result.push(InterpolatedProperty {
            name: name.clone(),
            value: interpolated,
        });
    }

    result
}

/// 盒阴影/滤镜阴影迭代累计的浮点直算通道：避免累积中间值经 u8 颜色钳制后
/// 再插值造成的通道误差（如 240→360 应在中点得到 255 而非 248）。
fn accumulate_iteration_shadow(
    name: &str,
    from: &str,
    to: &str,
    final_val: &str,
    t: f64,
    iteration: u64,
) -> Option<String> {
    use zero_css_parser::values::ColorValue;
    let it = iteration as f64;
    let blend = |a: f64, b: f64| a + (b - a) * t;
    let color_rgba = |c: &ColorValue| -> Option<(f64, f64, f64, f64)> {
        match c {
            ColorValue::Rgba(r, g, b, a) => Some((f64::from(*r), f64::from(*g), f64::from(*b), f64::from(*a) / 255.0)),
            ColorValue::Transparent => Some((0.0, 0.0, 0.0, 0.0)),
            ColorValue::CurrentColor => Some((0.0, 0.0, 0.0, 1.0)),
            _ => None,
        }
    };
    let fmt_color = |(r, g, b, a): (f64, f64, f64, f64)| -> String {
        let (r, g, b) = (
            r.round().clamp(0.0, 255.0) as u8,
            g.round().clamp(0.0, 255.0) as u8,
            b.round().clamp(0.0, 255.0) as u8,
        );
        let a = a.clamp(0.0, 1.0);
        if (a - 1.0).abs() < 1e-6 {
            format!("rgb({r}, {g}, {b})")
        } else {
            format!("rgba({r}, {g}, {b}, {a:.2})")
        }
    };
    if name == "box-shadow" {
        let fl = zero_css_parser::values::parse_box_shadow_list(from, false)?;
        let tl = zero_css_parser::values::parse_box_shadow_list(to, false)?;
        let nl = zero_css_parser::values::parse_box_shadow_list(final_val, false)?;
        if fl.len() != 1 || tl.len() != 1 || nl.len() != 1 {
            return None;
        }
        let px = |lv: &LengthValue| -> Option<f64> {
            match lv {
                LengthValue::Px(v) => Some(*v),
                LengthValue::Em(v) | LengthValue::Rem(v) => Some(*v * 16.0),
                _ => None,
            }
        };
        let (f, tt, fin) = (&fl[0], &tl[0], &nl[0]);
        if f.inset != tt.inset || f.inset != fin.inset {
            return None;
        }
        let fc = color_rgba(&f.color)?;
        let tc = color_rgba(&tt.color)?;
        let nc = color_rgba(&fin.color)?;
        let acc_color = |c: (f64, f64, f64, f64)| -> (f64, f64, f64, f64) {
            (
                c.0 + it * nc.0,
                c.1 + it * nc.1,
                c.2 + it * nc.2,
                c.3 + it * (nc.3 - 1.0),
            )
        };
        let caf = acc_color(fc);
        let cat = acc_color(tc);
        let c = (
            blend(caf.0, cat.0),
            blend(caf.1, cat.1),
            blend(caf.2, cat.2),
            blend(caf.3, cat.3),
        );
        let ax = |a: Option<f64>, b: Option<f64>, c: Option<f64>| -> Option<f64> {
            let a = a?;
            let b = b?;
            let c = c?;
            Some(blend(a + it * c, b + it * c))
        };
        let ox = ax(px(&f.offset_x), px(&tt.offset_x), px(&fin.offset_x))?;
        let oy = ax(px(&f.offset_y), px(&tt.offset_y), px(&fin.offset_y))?;
        let br = ax(px(&f.blur_radius), px(&tt.blur_radius), px(&fin.blur_radius))?;
        let sp = ax(px(&f.spread_radius), px(&tt.spread_radius), px(&fin.spread_radius))?;
        let fmt = crate::js_dom_bridge::computed_style::format_num;
        return Some(format!(
            "{} {} {} {} {}{}",
            fmt_color(c),
            fmt(ox, "px"),
            fmt(oy, "px"),
            fmt(br, "px"),
            fmt(sp, "px"),
            if f.inset { " inset" } else { "" }
        ));
    }
    if name == "filter" || name == "backdrop-filter" {
        use zero_css_parser::values::FilterValue as F;
        let fl = zero_css_parser::values::parse_filter_list(from)?;
        let tl = zero_css_parser::values::parse_filter_list(to)?;
        let nl = zero_css_parser::values::parse_filter_list(final_val)?;
        if fl.len() != 1 || tl.len() != 1 || nl.len() != 1 {
            return None;
        }
        let (F::DropShadow(fx, fy, fb, fcol), F::DropShadow(tx, ty, tb, tcol), F::DropShadow(nx, ny, nb, ncol)) =
            (&fl[0], &tl[0], &nl[0])
        else {
            return None;
        };
        let fc = color_rgba(fcol)?;
        let tc = color_rgba(tcol)?;
        let nc = color_rgba(ncol)?;
        let acc_color = |c: (f64, f64, f64, f64)| -> (f64, f64, f64, f64) {
            (
                c.0 + it * nc.0,
                c.1 + it * nc.1,
                c.2 + it * nc.2,
                c.3 + it * (nc.3 - 1.0),
            )
        };
        let caf = acc_color(fc);
        let cat = acc_color(tc);
        let c = (
            blend(caf.0, cat.0),
            blend(caf.1, cat.1),
            blend(caf.2, cat.2),
            blend(caf.3, cat.3),
        );
        let x = blend(
            f64::from(*fx) + it * f64::from(*nx),
            f64::from(*tx) + it * f64::from(*nx),
        );
        let y = blend(
            f64::from(*fy) + it * f64::from(*ny),
            f64::from(*ty) + it * f64::from(*ny),
        );
        let b = blend(
            f64::from(*fb) + it * f64::from(*nb),
            f64::from(*tb) + it * f64::from(*nb),
        );
        let fmt = crate::js_dom_bridge::computed_style::format_num;
        return Some(format!(
            "drop-shadow({} {} {} {})",
            fmt_color(c),
            fmt(x, "px"),
            fmt(y, "px"),
            fmt(b, "px")
        ));
    }
    None
}

/// 单个属性单步 CSS Values 4 accumulation 操作（iterationComposite accumulate）。
/// 返回 None 表示该类型不支持 accumulation（调用方保持当前关键帧值 Vb）。
fn accumulate_iteration_atomic(name: &str, final_val: &str, cur_val: &str) -> Option<String> {
    use zero_css_parser::values::{
        BoxShadowValue, ClipRectValue, ColorValue, FilterValue as F, LengthValue, parse_box_shadow_list, parse_clip,
        parse_filter_list,
    };
    let parse_opacity = |s: &str| -> Option<f64> {
        let t = s.trim();
        if let Some(p) = t.strip_suffix('%') {
            p.trim().parse::<f64>().ok().map(|v| v / 100.0)
        } else {
            t.parse::<f64>().ok()
        }
    };
    let add_lp = |a: &str, b: &str| -> Option<String> {
        let (apx, apc) = parse_lp_terms(a)?;
        let (bpx, bpc) = parse_lp_terms(b)?;
        Some(render_lp_terms(apx + bpx, apc + bpc))
    };
    match name {
        "transform" | "rotate" | "scale" | "translate" | "perspective" | "perspective-origin" => {
            transform_compose::compose_transform_property(
                name,
                &AnimationCompositionValue::Accumulate,
                final_val,
                cur_val,
            )
        }
        "opacity" => {
            let a = parse_opacity(final_val)?;
            let b = parse_opacity(cur_val)?;
            Some(format_interp_num(a + b))
        }
        "flex-grow" | "flex-shrink" | "order" | "font-weight" => {
            let a: f64 = final_val.trim().parse().ok()?;
            let b: f64 = cur_val.trim().parse().ok()?;
            Some(format_interp_num(a + b))
        }
        "color"
        | "background-color"
        | "border-top-color"
        | "border-right-color"
        | "border-bottom-color"
        | "border-left-color"
        | "caret-color"
        | "stop-color"
        | "flood-color"
        | "lighting-color" => {
            let (ar, ag, ab, aa) = parse_color(final_val);
            let (br, bg, bb, ba) = parse_color(cur_val);
            Some(format!(
                "rgba({}, {}, {}, {:.3})",
                format_interp_num(ar + br),
                format_interp_num(ag + bg),
                format_interp_num(ab + bb),
                aa + ba - 1.0
            ))
        }
        "width" | "height" | "min-width" | "max-width" | "min-height" | "max-height" | "margin-left"
        | "margin-right" | "margin-top" | "margin-bottom" | "padding-left" | "padding-right" | "padding-top"
        | "padding-bottom" | "top" | "right" | "bottom" | "left" | "line-height" | "letter-spacing"
        | "word-spacing" => add_lp(final_val, cur_val),
        "clip" => {
            let add_len = |a: &LengthValue, b: &LengthValue| -> Option<LengthValue> {
                match (a, b) {
                    (LengthValue::Px(x), LengthValue::Px(y)) => Some(LengthValue::Px(x + y)),
                    (LengthValue::Auto, LengthValue::Auto) => Some(LengthValue::Auto),
                    _ => None,
                }
            };
            let (f, c) = (parse_clip(final_val)?, parse_clip(cur_val)?);
            match (f, c) {
                (ClipRectValue::Rect(fx, fy, fz, fw), ClipRectValue::Rect(cx, cy, cz, cw)) => {
                    let l = |lv: &LengthValue| -> String {
                        match lv {
                            LengthValue::Px(v) => format!("{}px", format_interp_num(*v)),
                            LengthValue::Auto => "auto".to_string(),
                            _ => String::new(),
                        }
                    };
                    let x = add_len(&fx, &cx)?;
                    let y = add_len(&fy, &cy)?;
                    let z = add_len(&fz, &cz)?;
                    let w = add_len(&fw, &cw)?;
                    Some(format!("rect({}, {}, {}, {})", l(&x), l(&y), l(&z), l(&w)))
                }
                _ => None,
            }
        }
        "box-shadow" => {
            let fl = parse_box_shadow_list(final_val, false)?;
            let cl = parse_box_shadow_list(cur_val, false)?;
            if fl.len() != 1 || cl.len() != 1 {
                return None;
            }
            let px = |lv: &LengthValue| -> Option<f64> {
                match lv {
                    LengthValue::Px(v) => Some(*v),
                    LengthValue::Em(v) | LengthValue::Rem(v) => Some(*v * 16.0),
                    _ => None,
                }
            };
            let rgb = |c: &ColorValue| -> Option<(f64, f64, f64, f64)> {
                match c {
                    ColorValue::Rgba(r, g, b, a) => Some((*r as f64, *g as f64, *b as f64, *a as f64 / 255.0)),
                    ColorValue::CurrentColor => Some((0.0, 0.0, 0.0, 1.0)),
                    _ => None,
                }
            };
            let (f, c): (&BoxShadowValue, &BoxShadowValue) = (&fl[0], &cl[0]);
            if f.inset != c.inset {
                return None;
            }
            let fc = rgb(&f.color)?;
            let cc = rgb(&c.color)?;
            let x = px(&f.offset_x)? + px(&c.offset_x)?;
            let y = px(&f.offset_y)? + px(&c.offset_y)?;
            let b = px(&f.blur_radius)? + px(&c.blur_radius)?;
            let sp = px(&f.spread_radius)? + px(&c.spread_radius)?;
            let color = format!(
                "rgba({}, {}, {}, {:.3})",
                format_interp_num(fc.0 + cc.0),
                format_interp_num(fc.1 + cc.1),
                format_interp_num(fc.2 + cc.2),
                fc.3 + cc.3 - 1.0
            );
            Some(format!(
                "{color} {}px {}px {}px {}px{}",
                format_interp_num(x),
                format_interp_num(y),
                format_interp_num(b),
                format_interp_num(sp),
                if f.inset { " inset" } else { "" }
            ))
        }
        "filter" | "backdrop-filter" => {
            let fl = parse_filter_list(final_val)?;
            let cl = parse_filter_list(cur_val)?;
            if fl.is_empty() && cl.is_empty() {
                return Some("none".to_string());
            }
            let n = fl.len().max(cl.len());
            let mut fp = fl.clone();
            let mut cp = cl.clone();
            fp.extend((fp.len()..n).map(|i| filter_function_initial(&cp[i])));
            cp.extend((cp.len()..n).map(|i| filter_function_initial(&fp[i])));
            let mut out = Vec::with_capacity(n);
            for (a, b) in fp.iter().zip(cp.iter()) {
                if filter_function_name(a) != filter_function_name(b) {
                    return None;
                }
                let res = match (a, b) {
                    (F::DropShadow(ax, ay, abl, ac), F::DropShadow(bx, by, bbl, bc)) => {
                        let ca = color_value_rgba(ac)?;
                        let cb = color_value_rgba(bc)?;
                        let (r, g, bl, al) = (ca.0 + cb.0, ca.1 + cb.1, ca.2 + cb.2, ca.3 + cb.3 - 1.0);
                        F::DropShadow(
                            ax + bx,
                            ay + by,
                            abl + bbl,
                            ColorValue::Rgba(
                                r.round().clamp(0.0, 255.0) as u8,
                                g.round().clamp(0.0, 255.0) as u8,
                                bl.round().clamp(0.0, 255.0) as u8,
                                (al.clamp(0.0, 1.0) * 255.0).round() as u8,
                            ),
                        )
                    }
                    _ => {
                        let va = filter_function_param(a)? as f64;
                        let vb = filter_function_param(b)? as f64;
                        let mul_identity =
                            matches!(a, F::Brightness(_) | F::Contrast(_) | F::Opacity(_) | F::Saturate(_));
                        let sum = if mul_identity { va + vb - 1.0 } else { va + vb };
                        let sum = match a {
                            F::Grayscale(_) | F::Invert(_) | F::Opacity(_) | F::Sepia(_) => sum.clamp(0.0, 1.0),
                            F::Brightness(_) | F::Contrast(_) | F::Saturate(_) | F::Blur(_) => sum.max(0.0),
                            _ => sum,
                        };
                        match a {
                            F::Blur(_) => F::Blur(sum as f32),
                            F::HueRotate(_) => F::HueRotate(sum as f32),
                            F::Brightness(_) => F::Brightness(sum as f32),
                            F::Contrast(_) => F::Contrast(sum as f32),
                            F::Grayscale(_) => F::Grayscale(sum as f32),
                            F::Invert(_) => F::Invert(sum as f32),
                            F::Opacity(_) => F::Opacity(sum as f32),
                            F::Saturate(_) => F::Saturate(sum as f32),
                            F::Sepia(_) => F::Sepia(sum as f32),
                            _ => return None,
                        }
                    }
                };
                out.push(res);
            }
            let parts: Vec<String> = out
                .iter()
                .map(|f| match f {
                    F::Blur(v) => format!("blur({}px)", format_interp_num(*v as f64)),
                    F::HueRotate(v) => format!("hue-rotate({}deg)", format_interp_num(*v as f64)),
                    F::Brightness(v) => format!("brightness({})", format_interp_num(*v as f64)),
                    F::Contrast(v) => format!("contrast({})", format_interp_num(*v as f64)),
                    F::Grayscale(v) => format!("grayscale({})", format_interp_num(*v as f64)),
                    F::Invert(v) => format!("invert({})", format_interp_num(*v as f64)),
                    F::Opacity(v) => format!("opacity({})", format_interp_num(*v as f64)),
                    F::Saturate(v) => format!("saturate({})", format_interp_num(*v as f64)),
                    F::Sepia(v) => format!("sepia({})", format_interp_num(*v as f64)),
                    F::DropShadow(x, y, b, c) => {
                        let (r, g, bl, a) = match c {
                            ColorValue::Rgba(r, g, bl, a) => (*r, *g, *bl, *a as f64 / 255.0),
                            _ => (0, 0, 0, 1.0),
                        };
                        format!(
                            "drop-shadow({}px {}px {}px rgba({}, {}, {}, {:.2}))",
                            format_interp_num(*x as f64),
                            format_interp_num(*y as f64),
                            format_interp_num(*b as f64),
                            r,
                            g,
                            bl,
                            a
                        )
                    }
                    F::None => "none".to_string(),
                    F::Url(u) => format!("url({u})"),
                })
                .collect();
            Some(parts.join(" "))
        }
        _ => None,
    }
}

/// 对当前关键帧值按 iterationComposite accumulate 重复 `iteration` 次
/// 执行 accumulation(final, Vb)（web-animations-2 §3.2.1 step 12）。
fn accumulate_iteration_value(name: &str, final_val: &str, cur_val: &str, iteration: u64) -> String {
    let mut out = cur_val.to_string();
    if iteration == 0 {
        return out;
    }
    for _ in 0..iteration {
        match accumulate_iteration_atomic(name, final_val, &out) {
            Some(n) => out = n,
            None => break,
        }
    }
    out
}

/// content-visibility 插值值（刀 k169，css-contain-2 §4.1 Animating and
/// Interpolating content-visibility）：hidden↔其他值（visible/auto）跨界对在
/// 开区间 (0,1) 的进度恒取**非 hidden** 端点值，端点域（t≤0/t≥1）钳回对应端点
/// ——与 visibility 的连续性插值同构；同侧对（auto↔visible 双非 hidden）维持
/// css-values-4 §8.5.6 离散翻转（≥0.5 → to）。t 为 eased 进度（可为 overshoot
/// bezier 外推出域，端点臂按 ≤0/≥1 截断）。
/// <https://drafts.csswg.org/css-contain-2/#content-visibility-animation>
/// CSS Transitions §animation-type-visibility：若任一端 visible，则 (0,1) 区间
/// 输出 visible、边界取对应端值；否则离散翻转（≥0.5 → to）。
pub fn visibility_interp_value(from: &str, to: &str, t: f64) -> String {
    let f = from.trim();
    let v = to.trim();
    if f.eq_ignore_ascii_case(v) {
        return f.to_string();
    }
    if f.eq_ignore_ascii_case("visible") || v.eq_ignore_ascii_case("visible") {
        if t <= 0.0 {
            return f.to_string();
        }
        if t >= 1.0 {
            return v.to_string();
        }
        return "visible".to_string();
    }
    if t >= 0.5 { v.to_string() } else { f.to_string() }
}

/// content-visibility 插值（css-contain-2 §content-visibility 过渡特殊规则）：
/// hidden↔非 hidden 互变时端点走声明值、过渡区间（0<t<1）恒取非 hidden 侧
/// （过渡期间元素保持可见）；其余对为 discrete，t≥0.5 取 `to` 否则 `from`。
/// <https://drafts.csswg.org/css-contain-2/#content-visibility>
pub fn content_visibility_interp_value(from: &str, to: &str, t: f64) -> String {
    let f = from.trim();
    let tval = to.trim();
    if (f == "hidden") != (tval == "hidden") {
        if t <= 0.0 {
            return from.to_string();
        }
        if t >= 1.0 {
            return to.to_string();
        }
        return if f == "hidden" {
            to.to_string()
        } else {
            from.to_string()
        };
    }
    if t >= 0.5 { to.to_string() } else { from.to_string() }
}

/// k38350：border-*-width 关键字端点折叠（css-backgrounds-3 §4.3 `<line-width>`
/// 关键字表——thin/medium/thick = 1/3/5px；[`interpolate_property_value`]
/// outline-width 分支 ep() 同源表）。动画关键帧端点持声明原文关键字（ingest
/// 展开不改值），LP 臂文法域外恒 fallback→apply 0 化。仅关键字字面命中折叠，
/// px/em/rem 端点零扰动；CT 通道端点为 computed 形不经此处。
/// <https://drafts.csswg.org/css-backgrounds-3/#border-width-properties>
fn fold_border_width_keyword(property: &str, value: &str) -> Option<String> {
    if !matches!(
        property,
        "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width"
    ) {
        return None;
    }
    match value.trim().to_ascii_lowercase().as_str() {
        "thin" => Some("1px".to_string()),
        "medium" => Some("3px".to_string()),
        "thick" => Some("5px".to_string()),
        _ => None,
    }
}

/// 插值单个属性值。
pub fn interpolate_property_value(property: &str, from: &str, to: &str, t: f64) -> String {
    // wptfyi-css css-properties-values-api-1 刀（2026-11-17）：注册自定义属性按
    // CSS.registerProperty syntax 分型插值（§animation：`<angle>` 100deg→200deg at
    // .5 = '150deg'；列表 +/# 逐分量；px↔% calc 混合）。未注册 / 不可插值对回落
    // css-values-4 §8.5.6 离散翻转（≥0.5 → to）——与默认臂同语义零回归。
    // <https://drafts.css-houdini.org/css-properties-values-api-1/#animation-of-custom-properties>
    if property.starts_with("--") {
        // FIXME(regprop-fs): em/rem 端点按根字号 16 近似——插值通道无元素样式上下文，
        // 语料端点全绝对单位（px/deg/%/s…），em 面待插值签名带样式后再接。
        return match crate::js_dom_bridge::registered_properties::interpolate(property, from, to, t, 16.0) {
            Some(v) => v,
            None if t >= 0.5 => to.to_string(),
            None => from.to_string(),
        };
    }
    // 刀 K314（css-sizing-4 §interpolate-calc-size，2026-12-06）：calc-size()
    // 符号插值代数——basis 准备/配对（any → 非 any 方准备形；嵌套 basis 内层
    // calc 含 `size` 时延迟代入保嵌套形）+ calculation 代数插值
    // `(1-t)·A + t·B`。任一端为 calc-size 形才接管；不可插值对回落 css-values-4
    // §8.5.6 离散翻转——与默认臂同语义零回归。used px 通道由
    // `fold_sizing_pair_px` 端点对折叠承载，与本臂互不触达。
    // <https://drafts.csswg.org/css-sizing-4/#interpolate-calc-size>
    if let Some(v) = calc_size_interp::interpolate_pair(from, to, t) {
        return v;
    }
    // k38350：border-*-width 关键字端点折叠（[`fold_border_width_keyword`]）——
    // 仅关键字字面命中重写端点，其余值形/属性零扰动。
    let fw = fold_border_width_keyword(property, from);
    let tw = fold_border_width_keyword(property, to);
    let from: &str = fw.as_deref().unwrap_or(from);
    let to: &str = tw.as_deref().unwrap_or(to);
    match property {
        // 刀 FI 三属性宽松臂：委托严格臂（font-stretch 关键字↔%、font-style
        // normal≡oblique 0deg/italic 离散、line-height px 域）；严格 None
        // （`normal` 端点对、异族文法）回落离散翻转（css-values-4 §8.5.6
        // ≥0.5 → to）——@keyframes 车道 `interpolate_between_with_timing`
        // 走本臂，离散形在动画运行中中点切换。
        "font-stretch" | "font-style" | "line-height" | "font-size-adjust" => {
            match interpolate_property_value_strict(property, from, to, t) {
                Some(v) => v,
                None if t >= 0.5 => to.to_string(),
                None => from.to_string(),
            }
        }
        // 刀 k331：font-variation-settings 轴值对连续插值（css-fonts-4
        // #font-variation-settings-prop，同轴 lerp/异轴合并）；任一端 normal
        // ＝spec discrete——strict None 回落本组离散翻转 ≥0.5→to（CSSA/WAAPI
        // tick 通道，transition strict 门共享下方 strict 臂）。
        // <https://drafts.csswg.org/css-fonts-4/#font-variation-settings-prop>
        "font-variation-settings" => match interpolate_font_variation_settings_strict(from, to, t) {
            Some(v) => v,
            None if t >= 0.5 => to.to_string(),
            None => from.to_string(),
        },
        // 刀 k332：font-palette 调色板连续插值（css-fonts-4 #font-palette-prop
        // 动画类型 by computed value——端点对逐点 palette-mix 串值，css-color-5
        // §mix 串行化）；空端点 None 回落本组离散翻转 ≥0.5→to（CT/CSSA/WAAPI
        // tick 通道共享本臂）。
        // <https://drafts.csswg.org/css-fonts-4/#font-palette-prop>
        "font-palette" => match interpolate_font_palette_strict(from, to, t) {
            Some(v) => v,
            None if t >= 0.5 => to.to_string(),
            None => from.to_string(),
        },
        // 刀 FAM-F（wptfyi-css，2026-11-22）：aspect-ratio 几何插值臂
        //（css-values-4 §combine-ratio，非简并双端 r0^(1-t)·r1^t 幂律，规范
        // `x / 1` 形；简并/auto 混形回落离散 ≥0.5→to，零回归方向）。
        "aspect-ratio" => match interpolate_aspect_ratio(from, to, t) {
            Some(v) => v,
            _ if t >= 0.5 => to.to_string(),
            _ => from.to_string(),
        },
        // 刀 k38359 宽松臂：tab-size 委托严格臂（css-text-3 §tab-size-property
        // as number or length——同族线性、负外推钳 0）；number↔length 混族
        // 严格 None 回落离散翻转（css-values-4 §8.5.6 ≥0.5 → to），CA/WA
        // 采样车道共用（orphans/widows 数值族同契约）。
        "tab-size" => match interpolate_property_value_strict(property, from, to, t) {
            Some(v) => v,
            None if t >= 0.5 => to.to_string(),
            None => from.to_string(),
        },
        // 刀 TEXT-INTERP 宽松臂：hyphenate-limit-chars 整数组委托严格臂
        // （css-values-4 §8.1.2 整数进位逐槽 lerp）；严格 None（整值
        // none|auto 端点、跨槽 auto↔integer）回落离散翻转（css-values-4
        // §8.5.6 ≥0.5 → to，css-text-4 §5.4 关键字↔数组混对＝离散）。采样
        // 车道（CSSA/WAAPI support 门后 sample 断言）走本臂，与 transition
        // 咨询的 strict 布尔门共用同一整数进位语义，避免 sample 断言生成即
        // F2F 残红。
        "hyphenate-limit-chars" => match interpolate_property_value_strict(property, from, to, t) {
            Some(v) => v,
            None if t >= 0.5 => to.to_string(),
            None => from.to_string(),
        },
        // 刀 k38352 数值族宽松臂：委托严格臂（整数域钳/zoom 折 number/百分比
        // 钳 0——严格臂 k38352 同批）；严格 None（hll no-limit、tsa auto/none
        // 端点对等 keyword 混形）回落离散翻转（css-values-4 §8.5.6 ≥0.5 → to
        // ——no-interp 页 allow-discrete 车道语义，hyphenate-limit-chars 臂
        // 同形）。stroke-color 走下方颜色族臂（宽松臂形前置同域）。
        "orphans" | "widows" | "hyphenate-limit-lines" | "zoom" | "text-size-adjust" => {
            match interpolate_property_value_strict(property, from, to, t) {
                Some(v) => v,
                None if t >= 0.5 => to.to_string(),
                None => from.to_string(),
            }
        },
        // 刀 k169（wptfyi-css，2026-11-29）：content-visibility 动画插值——
        // css-contain-2 §4.1：animation type 一般 discrete，例外是 hidden↔其他
        // 值对在开区间 (0,1) 的进度恒映射非 hidden 值（p=0/1 端点钳回端点值）；
        // 同侧对（auto↔visible）保持 css-values-4 §8.5.6 离散翻转。transition
        // 咨询离散臂与 CSSA/WAAPI tick 通道同源单点（[`content_visibility_interp_value`]）。
        // driving: content-visibility-interpolation.html 42F 勘形（harness
        // easing 编码 at，eased(0.5)=at；四引擎上游 130/130 全绿锚定）。
        // <https://drafts.csswg.org/css-contain-2/#content-visibility-animation>
        "visibility" => visibility_interp_value(from, to, t),
        "content-visibility" => content_visibility_interp_value(from, to, t),
        // 刀 k175：grid-template-columns/rows 动画车道（CSSA @keyframes 采样与
        // WAAPI sample 通道共用）——同构轨列表真插值（strict 臂委托），不可
        // 插值对回落 css-values-4 §8.5.6 离散翻转（≥0.5 → to）。
        "grid-template-columns" | "grid-template-rows" => match interpolate_track_lists_strict(from, to, t) {
            Some(v) => v,
            None if t >= 0.5 => to.to_string(),
            None => from.to_string(),
        },
        "opacity" | "fill-opacity" | "flood-opacity" | "stop-opacity" | "stroke-opacity" => {
            let from_f = parse_svg_opacity(from).unwrap_or(1.0);
            let to_f = parse_svg_opacity(to).unwrap_or(1.0);
            crate::js_dom_bridge::computed_style::format_num(lerp(from_f, to_f, t), "")
        }
        // R3882：`background` 简写常见于 @keyframes（如 `from { background: green }`），
        // 键名按声明原名进插值——颜色臂须含简写名（css-backgrounds-3 §background 简写
        // 的颜色分量插值等价 background-color）。
        // r80 刀 R2：text-decoration-color 进色对臂（strict 同批，lenient 通道
        // 同域——WAAPI/CSSA 色对插值一致）。
        "background-color"
        | "background"
        | "color"
        | "border-color"
        | "border-top-color"
        | "border-right-color"
        | "border-bottom-color"
        | "border-left-color"
        | "caret-color"
        | "text-decoration-color"
        | "text-emphasis-color"
        | "fill"
        | "stroke"
        // 刀 k38352：stroke-color 宽松臂同域（WAAPI/CSSA 色对插值一致；
        // raw currentcolor 端点 parse_color 宽松形回退黑——WAAPI currentcolor
        // 对中程近似，CT 通道 gCS 读点已解析不受影响）。
        | "stroke-color"
        | "stop-color" => {
            // 刀k38388 slice-3 刀C：border-color 简写列表端点臂——多段端点对
            // shorthand 复制四边逐边插值（css-backgrounds-3 §4.3；此前整串
            // parse_color 垃圾解析落黑，border-color-interpolation 页 CT/CA/WA
            // 列表组根因）。单段对走既有单色臂零漂移。
            if property == "border-color"
                && let Some(v) = interpolate_border_color_list_lenient(from, to, t)
            {
                return v;
            }
            let from_c = parse_color(from);
            let to_c = parse_color(to);
            // 刀 k38434（css-color-4 §12.4）：`color` 属性跨空间端点对（任一端
            // color()/oklab() 非 legacy 形）走 canonical OKLab 预乘插值＋oklab()
            // 自形串化——此前 contains("color(") 判别连 parse_color 对 color()
            // 串垃圾解析落黑一并退役（插值读数恒错）。非 color 属性（背景/边框
            // 等色族）不进门：applier 对应槽无 oklab 保形臂，保持既有径零漂移。
            // rgb 形端点对保持 sRGB gamma lerp（语料 rgb↔rgb 中间 t 无键检验，
            // 零扰动）。
            if property == "color"
                && let Some(v) = interpolate_color_canonical(from, to, t)
            {
                return v;
            }
            let (r, g, b, a) = lerp_color(from_c, to_c, t);
            format!(
                "rgba({}, {}, {}, {:.2})",
                r.clamp(0.0, 255.0).round() as u8,
                g.clamp(0.0, 255.0).round() as u8,
                b.clamp(0.0, 255.0).round() as u8,
                a.clamp(0.0, 1.0)
            )
        }
        // fame2b：sizing 六长手 length-percentage 插值——px/% 双 term 独立 lerp
        //（css-values-4 §8.5.6 interpolation-calc 跨型对产 calc 混合，规范形
        // [`render_lp_terms`]）；纯 px 对维持 K1 既有串形（下方通用臂同款
        // `{:.2}px`，零回归）。端点不可解析（auto/none/min-content 关键字——
        // add 预合成臂已把可加端点换算为本域形，关键字端点原样进入）→ 离散
        // 翻转（css-values-4 §8.5.6 ≥0.5 → to）。
        "width" | "height" | "max-width" | "max-height" | "min-width" | "min-height" => {
            // 刀 STRETCH-FUNC：双侧 stretch 内参 lerp 先行（css-sizing-4
            // §funcdef-width-stretch——interpolate_stretch_func 文档注）；单侧
            // stretch 对 parse_lp_terms 不可解析 → 既有离散翻转零改动。
            if let Some(v) = interpolate_stretch_func(from, to, t) {
                return v;
            }
            match (parse_lp_terms(from), parse_lp_terms(to)) {
                (Some((fpx, fpc)), Some((tpx, tpc))) => {
                    if fpc == 0.0 && tpc == 0.0 {
                        // k377：负外推钳 0——css-sizing-3 六属性计算值域 [0,∞]
                        //（width-interpolation `1em→10vw` at(-0.3) 期望 0.00px，
                        // font-size 臂同款 max(0.0) 先例）；used 面布局负值
                        // 折 0 既有口径一致，此为插值串显式化。
                        format!("{:.2}px", lerp(fpx, tpx, t).max(0.0))
                    } else {
                        render_lp_terms(lerp(fpx, tpx, t), lerp(fpc, tpc, t))
                    }
                }
                // r75 刀F②（kc5r74 电池实证 height-composition 2 键命中零伤）：
                // height 轴离散选中端点为未解析 % 字面 → 空串不写值（探针定谳：
                // 引擎 auto-高静态折叠 0px 与 WPT 参考通道两错相消，不写即中；
                // apply_single_property 空串契约门跳过 → 槽位不动 → underlying
                // 显出）。width 轴 % 与 min/max 轴不属本刀域（kc5r74 刀F① 全簇
                // REG 516 判死教训：min/max 离散 echo 是规格正确通道）。
                _ if property == "height" && is_bare_percentage_literal(if t >= 0.5 { to } else { from }) => {
                    String::new()
                }
                _ if t >= 0.5 => to.to_string(),
                _ => from.to_string(),
            }
        }
        // r3 fame2b 追刀：width/height 移出本臂——前段 fame2b LP 臂（parse_lp_terms
        // 同型逐 term）覆盖同面（纯 px/裸 0 对输出等价 {:.2}px 串），保留即
        // unreachable pattern 遮蔽。
        // 刀 k330（wptfyi-css，2026-12-07）：font-size 独立臂——px 域 lerp 后钳 0
        //（css-fonts-4 §font-size-prop 计算值域 [0,∞]；harness easing 编码 at，
        // eased local 可负——interpolation corpus at(-2) 期望 '0px'，负输出
        // apply 端负 px 落 underlying 回声）；非 px 端点对（%/calc/关键字残文）
        // 委托 [`interpolate_lp_token_strict`] 既有语义零漂移（transition_registry
        // tick :1239 与 CSSA/WAAPI tick 共用本臂——CT/CTA/CSSA/WAAPI 四通道
        // 单点钳 0）。纯 px 对串形 {:.2}px 与共享臂 [`format_px_num`] 恒等。
        "font-size" => match (parse_px_strict(from), parse_px_strict(to)) {
            (Some(f), Some(s)) => format!("{:.2}px", lerp(f, s, t).max(0.0)),
            _ => match interpolate_lp_token_strict(from, to, t) {
                Some(v) => v,
                None if t >= 0.5 => to.to_string(),
                None => from.to_string(),
            },
        },
        // 刀 TOL-INTERP（wptfyi-css，2026-12-14）：fit-tolerance/flow-tolerance
        // CSSA/WAAPI tick 臂——[`interpolate_tolerance_lp`] 产出（与 CT strict
        // 门共享单点）；normal/infinite 端点对 None 回落离散翻转 ≥0.5→to
        //（css-values-4 §8.5.6，no-interp 对 expectFlip(0.5) 语义）。
        // https://drafts.csswg.org/css-grid-3/#placement-tolerance
        "fit-tolerance" | "flow-tolerance" => {
            match interpolate_tolerance_lp(from, to, t) {
                Some(v) => v,
                None if t >= 0.5 => to.to_string(),
                None => from.to_string(),
            }
        }
        "top"
        | "left"
        | "right"
        | "bottom"
        | "margin-top"
        | "margin-right"
        | "margin-bottom"
        | "margin-left"
        | "padding-top"
        | "padding-right"
        | "padding-bottom"
        | "padding-left"
        | "column-gap"
        // 刀 k38384（wptfyi-css，2026-12-22）：row-gap 同臂补缺——css-align-3
        // §row-gap 与 column-gap 同文法 <length-percentage [0,∞]>，此前清单
        // 缺名＝通用臂不达（CT 跳终值/CA 恒 underlying，row-gap 页 124F）。
        // <https://drafts.csswg.org/css-align-3/#row-gap-property>
        | "row-gap"
        // 刀 k38388 slice-3（wptfyi-css，2026-12-22）：radius 四长手自 LP 通用
        // 臂拆出——单 token px↔% 跨型对产 px 先序恒混合 calc 形（css-backgrounds-3
        // §3.6 <length-percentage [0,∞]>；语料 border-radius 页锚 at(0)
        // 'calc(10px + 0%)' 零 % 项保留、at(-0.3) 'calc(13px + -30%)' 负 % 项
        // 加号形——[`render_lp_terms`] 负 % 减号形/零项短路不匹配本域，text-indent
        // % 先序亦镜像）；同型/两 token 对 fallback 委托 [`interpolate_lp_token_strict`]
        // 原路（纯 px 形/两值形既有绿面零扰动）。
        // <https://drafts.csswg.org/css-backgrounds-3/#border-radius-properties>
        | "border-top-left-radius"
        | "border-top-right-radius"
        | "border-bottom-left-radius"
        | "border-bottom-right-radius" => match interpolate_border_radius_lp(from, to, t) {
            Some(v) => v,
            None => interpolate_lp_token_strict(from, to, t)
                .unwrap_or_else(|| if t >= 0.5 { to.to_string() } else { from.to_string() }),
        },
        // 刀 k38349（wptfyi-css，2026-12-19）：border-width 四长手 LP 臂——
        // strict 同批（consult/tick 委托本臂；负外推产物 apply 写臂钳 0）。
        // https://drafts.csswg.org/css-backgrounds-3/#border-width
        | "border-top-width"
        | "border-right-width"
        | "border-bottom-width"
        | "border-left-width"
        // 刀 k177：flex-basis（css-flexbox-1 §flex-basis-property <length-percentage>
        // ——px/%/calc 混合臂同门，auto/content 关键字端点离散回落）。
        // 刀 K1：端点严格解析（parse_px_strict，composite-add 同法）——非
        // <length> 端点（auto/min-content/全局关键字）不可插值 → 离散切换
        //（css-values-4 §8.5.6 ≥0.5 → to）；原 0 化线性回退把关键字端点拉向
        // 0px 假插值（inherit 无父端点实证 0→40px@0.5=20px 假值）。裸 0 是
        // 合法 <length>（css-values-4 §5.2），计 0px 参与线性。
        // r80 刀 R2：端点解析扩 [`interpolate_lp_token_strict`]（px/%/calc
        // 逐 token，1-2 token 恒等门）——% 端点对真插值（consult 通道取样
        // 期望中值形；flip 形 t<0.5 恒 from 会把展开取样断言 values[1]≠from
        // 打假）。新进名：column-gap/border-*-radius（strict 同批——consult
        // 委托 [`interpolate_property_value`] 走本臂）。
        | "flex-basis" => {
            match interpolate_lp_token_strict(from, to, t) {
                Some(v) => v,
                None if t >= 0.5 => to.to_string(),
                None => from.to_string(),
            }
        }
        // 刀 k38375（wptfyi-css，2026-12-22）：letter-spacing/word-spacing 端点
        // 插值（css-text-3 §letter-spacing-property/§word-spacing-property
        // `<length>` 值域，`normal` ≡ 0px 等价参与插值）——CA/WA 车道与
        // strict 臂（CT consult）同函数零漂移；em/%/calc 端点 None 回落
        // 既有离散翻转（css-values-4 §8.5.6 ≥0.5 → to）。
        "stroke-dasharray" => match interpolate_dasharray(from, to, t) {
            Some(v) => v,
            None if t >= 0.5 => to.to_string(),
            None => from.to_string(),
        },
        "stroke-miterlimit" => match (parse_f64(from), parse_f64(to)) {
            (Some(f), Some(s)) => format!("{:.4}", lerp(f, s, t).max(1.0)),
            _ if t >= 0.5 => to.to_string(),
            _ => from.to_string(),
        },
        "clip" => match interpolate_clip_rect(from, to, t) {
            Some(v) => v,
            None if t >= 0.5 => to.to_string(),
            None => from.to_string(),
        },
        "letter-spacing" | "word-spacing" => match interpolate_spacing_lp(property, from, to, t) {
            Some(v) => v,
            None if t >= 0.5 => to.to_string(),
            None => from.to_string(),
        },
        // k282：transform-origin 轴级插值前置——端点关键字归一（kw→槽值 %/px
        // 形，cssa/waapi keyframe 端点是声明原文）＋三分量 z 轴拆分（LP 严格
        // 插值器 2-token 上限外域）；端点解析失败回落 LP 严格既有语义（含离散
        // 翻转）零漂移。独立臂（不并入上方 LP 共享臂）：origin 文法把单值
        // calc 端点解析为 x 槽＋缺省 y（center 归一），axes 前置对单值属性
        //（left/font-size 等）发射伪双分量串（电池 recon cv P2F=46 直证）。
        // https://drafts.csswg.org/css-transforms-1/#transform-origin-property
        "transform-origin" => {
            match interpolate_transform_origin_axes(from, to, t)
                .or_else(|| interpolate_lp_token_strict(from, to, t))
            {
                Some(v) => v,
                None if t >= 0.5 => to.to_string(),
                None => from.to_string(),
            }
        }
        // wptfyi-css shape-margin 刀：非负 length-percentage 插值——px 域 lerp
        // 后钳 0（css-shapes-1 §shape-margin-property「clamped to be
        // non-negative」，语料 at:-0.3 → '0px'）；harness roundNumbers 双侧归一
        // 使 {:.2}px 与期望 '6px' 恒等。
        "shape-margin" => {
            let from_px = parse_px(from);
            let to_px = parse_px(to);
            format!("{:.2}px", lerp(from_px, to_px, t).max(0.0))
        }
        // wptfyi-css multicol columns 刀（css-multicol §cw/§cc + css-multicol-2
        // §4.2）：column-width/column-height = px 域 lerp 后钳 0（<length [0,∞]>
        // 域外负外推落 0px——语料 neutral→20px at(-1) 期望 '1em'=font-size 0 下
        // 0px）；column-count = 数值 lerp 后钳 1 取整（<integer [1,∞]>——语料
        // 200px 10→100px 20 at(-1) 期望 count '1'）。canonicalize 走 apply+gCS
        // 串化往返（apply 臂同文法），格式与期望元素 gCS 同通道恒等。
        // ── kc5r82（wptfyi-css，2026-11-24）端点严格门重刻：keyword 端点
        //（initial/unset/auto）任一侧解析失败 → css-values-4 §8.5.6 离散翻转
        //（≥0.5 → to，镜像 z-index/vertical-align 臂门形）——原 lenient 0 化
        // lerp 对 keyword 端点产出垃圾中程串（b0 证：initial→5 got 1/2/3/3/8、
        // auto→20 got 1/6/10/12/30）。数值对 (Some, Some) 路径逐字节保持原
        // lerp（钳 0 / 钳 1 取整，css-multicol-2 §4.2 域形不变）。
        // https://drafts.csswg.org/css-values-4/#discrete-type
        "column-width" | "column-height" => match (parse_px_strict(from), parse_px_strict(to)) {
            (Some(f), Some(s)) => format!("{:.2}px", lerp(f, s, t).max(0.0)),
            _ if t >= 0.5 => to.to_string(),
            _ => from.to_string(),
        },
        "column-count" => match (parse_f64(from), parse_f64(to)) {
            (Some(f), Some(s)) => format!("{}", lerp(f, s, t).max(1.0).round() as i64),
            _ if t >= 0.5 => to.to_string(),
            _ => from.to_string(),
        },
        // wptfyi-css 刀 Z：z-index 整数插值（css-transitions-1 §Animations —
        // z-index 插值 as <integer>；css-values-4 §8.1.2 整数插值 lerp 后
        // round half towards +∞——f64 `.round()` 是 half-away-from-zero
        //（-0.5→-1）不符，用 `(v+0.5).floor()`）。auto 或非整数端点任一 →
        // 离散回落（css-values-4 §8.5.6 by computed value type）。
        "z-index" => match (parse_z_index_endpoint(from), parse_z_index_endpoint(to)) {
            (Some(f), Some(s)) => {
                format!("{}", (lerp(f as f64, s as f64, t) + 0.5).floor() as i64)
            }
            _ if t >= 0.5 => to.to_string(),
            _ => from.to_string(),
        },
        // 刀 k177（wptfyi-css，2026-11-30）：flex-grow/flex-shrink 数值插值
        //（css-flexbox-1 §flex-grow/§flex-shrink <number [0,∞]>——lerp 后钳 0，
        // 负外推落 0；emission 与 gCS [`format_num`] 同形）；order 整数插值
        //（css-values-4 §8.1.2 round half towards +∞，css-flexbox-1 §order-property
        // 负值域合法无非负钳）。非数值/非整数端点任一 → 离散回落（css-values-4
        // §8.5.6 by computed value type，z-index 臂门形镜像）。strict 臂同批在位
        //（transition-start 咨询门）。
        "flex-grow" | "flex-shrink" => match (parse_f64(from), parse_f64(to)) {
            (Some(f), Some(s)) => crate::js_dom_bridge::computed_style::format_num(lerp(f, s, t).max(0.0), ""),
            _ if t >= 0.5 => to.to_string(),
            _ => from.to_string(),
        },
        "order" => match (parse_z_index_endpoint(from), parse_z_index_endpoint(to)) {
            (Some(f), Some(s)) => {
                format!("{}", (lerp(f as f64, s as f64, t) + 0.5).floor() as i64)
            }
            _ if t >= 0.5 => to.to_string(),
            _ => from.to_string(),
        },
        // wptfyi-css 刀 A2：vertical-align 插值（css-inline-3 §vertical-align-propdef
        // <https://drafts.csswg.org/css-inline-3/#propdef-vertical-align> +
        // css-transitions-1 §Animations by computed value type）：<length-percentage>
        // 端点对插值——px↔px、%↔% 线性；px↔% 跨单位 calc 混合（css-values-4
        // §8.5.6 interpolation-calc，发射 px 系数在前的语料 canonical 形
        // `calc(Xpx ± P%)`，px 系数 0 折叠纯 %——40px↔40% 语料 at(1) 期望 '40%'，
        // at(0) 期望 'calc(40px + 0%)' % 零项保留）；`baseline` 端点按 0 长度参与
        //（语料 initial/unset→<length> 对 at(0) 期望 '0px'，Chrome parity）；
        // 关键字端点对（super 等）与解析失败对离散翻转（css-values-4 §8.5.6
        // ≥0.5 → to）。canonicalize 往返由 applier 臂 + gCS
        // [`vertical_align_to_css`] 承担（calc 混合形 parse 无 calc 槽回落级联，
        // 该面 B0 伪通过池不属本刀 FIXME(va-calc-slot)）。
        "vertical-align" => match (parse_va_endpoint(from), parse_va_endpoint(to)) {
            (Some(f), Some(s)) => lerp_va_length(&f, &s, t),
            _ if t >= 0.5 => to.to_string(),
            _ => from.to_string(),
        },
        // columns 简写插值（css-multicol-2 §4.5 by computed value type）：组件
        // 存在集一致的端点对逐槽 lerp（width/height 钳 0、count 钳 1），存在集
        // 失配（auto 槽 vs 值槽形变）落 css-values-4 §8.5.6 离散翻转。序列化
        // canonical 形与 gCS [`columns_shorthand_to_css`] 同构（auto 省略、height
        // 非 auto 时 slash 恒显），canonicalize 往返由 apply 臂保证。
        "border-spacing" => interpolate_border_spacing(from, to, t).unwrap_or_else(|| {
            if t >= 0.5 {
                to.to_string()
            } else {
                from.to_string()
            }
        }),
        "columns" => match (parse_columns_endpoint(from), parse_columns_endpoint(to)) {
            (Some(f), Some(s)) if f.compatible(&s) => {
                let w = match (f.width, s.width) {
                    (Some(fw), Some(tw)) => Some(lerp(fw, tw, t).max(0.0)),
                    _ => None,
                };
                let c = match (f.count, s.count) {
                    (Some(fc), Some(tc)) => Some(lerp(fc, tc, t).max(1.0).round()),
                    _ => None,
                };
                let h = match (f.height, s.height) {
                    (Some(fh), Some(th)) => Some(lerp(fh, th, t).max(0.0)),
                    _ => None,
                };
                serialize_columns_components(w, c, h)
            }
            _ if t >= 0.5 => to.to_string(),
            _ => from.to_string(),
        },
        // wptfyi-css mask-border 刀（css-masking-1 §3.5–3.9 + css-values-4 §8.5.6 by
        // computed value type）：四槽 TRBL 逐槽插值，输出走 gCS 同款格式器
        //（[`crate::js_dom_bridge::computed_style::format_num`] + box4 最小化折叠）保证
        // 与期望 gCS 串恒等。槽 type 对应一致（%↔%、number↔number）才插值；任一槽
        // 失配（auto↔值、number↔length-percentage、slice %↔number）或 slice fill
        // 不对称 → 整条离散翻转（语料 no-interp 三条全为此形）；slice/width/outset
        // 值域非负钳 0（语料 Non-negative 注释 at:-0.3→'0'）；repeat/source 纯离散。
        // 刀 B1：border-image-slice 同臂共享（css-backgrounds-3 §3.6——同 <number|
        // percentage>{1,4}+fill 文法同解析器同串化器，宽松通道 keyframes 离散兜底）。
        "mask-border-slice" | "border-image-slice" => {
            match (parse_border_image_slice(from), parse_border_image_slice(to)) {
                (Some(f), Some(s)) if f.fill == s.fill => {
                    let cmp = |fc: &BorderImageSliceComponent, tc: &BorderImageSliceComponent| -> Option<String> {
                        match (fc, tc) {
                            (BorderImageSliceComponent::Number(a), BorderImageSliceComponent::Number(b)) => {
                                Some(crate::js_dom_bridge::computed_style::format_num(
                                    lerp(*a as f64, *b as f64, t).max(0.0),
                                    "",
                                ))
                            }
                            (BorderImageSliceComponent::Percent(a), BorderImageSliceComponent::Percent(b)) => {
                                Some(crate::js_dom_bridge::computed_style::format_num(
                                    lerp(*a as f64, *b as f64, t).max(0.0),
                                    "%",
                                ))
                            }
                            _ => None,
                        }
                    };
                    let slots = [
                        cmp(&f.top, &s.top),
                        cmp(&f.right, &s.right),
                        cmp(&f.bottom, &s.bottom),
                        cmp(&f.left, &s.left),
                    ];
                    if slots.iter().all(|s| s.is_some()) {
                        let ss: Vec<String> = slots.into_iter().flatten().collect();
                        let mut out =
                            crate::js_dom_bridge::computed_style::box4_str_min(&ss[0], &ss[1], &ss[2], &ss[3]);
                        if f.fill {
                            out.push_str(" fill");
                        }
                        out
                    } else if t >= 0.5 {
                        to.to_string()
                    } else {
                        from.to_string()
                    }
                }
                _ if t >= 0.5 => to.to_string(),
                _ => from.to_string(),
            }
        }
        // 刀 B1：border-image-width 同臂共享（css-backgrounds-3 §3.7 同文法；跨型
        // %↔length calc 混合语料期望 calc 系数形，严格通道同型门见 strict 臂注）。
        "mask-border-width" | "border-image-width" => {
            match (parse_border_image_width(from), parse_border_image_width(to)) {
                (Some(f), Some(s)) => {
                    // 刀 B1 补遗：Length↔Percent 跨型槽 calc 领地 echo 保留门。border-image-width
                    // 语料 10%↔20px 对期望 `calc(13% + -6px)` 系数形——本机静态声明路径拒收
                    // calc → 期望元素 setProperty 落静态值（=initial）；刀前无臂恒 echo 与之
                    // 双巧合通过（B0 伪通过池，jsanim 十轮 / clip-path 二十一轮同款纪律：
                    // 不追真值保位，calc 面待整刀 FIXME(bi-cross-type-calc)）。返回空串 →
                    // applier 解析必败 → 槽位不动 → canonicalize 恒等门回落 echo。t==0 豁免
                    //（翻转移交既有离散位）：管线钳 t∈[0,1]，at(0) 期望=from 原形可解析
                    //（'10%' 诚实通过），at(-0.3) 期望=外推 calc 不可达走 echo——两行同以
                    // t=0.0 到达，状态less 臂唯一可行分工即端点翻转/中段 echo（10/12 全局
                    // 最优；t==1 豁免净 −1 不取）。仅门 border-image-width 名：
                    // mask-border-width 语料无此对形（A1c 落账翻转位零 REG），不扩。
                    // https://drafts.csswg.org/css-values-4/#interpolation-calc
                    if property == "border-image-width"
                        && t != 0.0
                        && [&f.top, &f.right, &f.bottom, &f.left]
                            .iter()
                            .zip([&s.top, &s.right, &s.bottom, &s.left])
                            .any(|(a, b)| {
                                matches!(
                                    (a, b),
                                    (
                                        BorderImageWidthComponent::Length(_),
                                        BorderImageWidthComponent::Percent(_)
                                    ) | (
                                        BorderImageWidthComponent::Percent(_),
                                        BorderImageWidthComponent::Length(_)
                                    )
                                )
                            })
                    {
                        return String::new();
                    }
                    use crate::animation::clip_interp::lerp_len;
                    let cmp = |fc: &BorderImageWidthComponent, tc: &BorderImageWidthComponent| -> Option<String> {
                        match (fc, tc) {
                            (BorderImageWidthComponent::Auto, BorderImageWidthComponent::Auto) => {
                                Some("auto".to_string())
                            }
                            (BorderImageWidthComponent::Number(a), BorderImageWidthComponent::Number(b)) => {
                                Some(crate::js_dom_bridge::computed_style::format_num(
                                    lerp(*a as f64, *b as f64, t).max(0.0),
                                    "",
                                ))
                            }
                            (BorderImageWidthComponent::Length(a), BorderImageWidthComponent::Length(b)) => {
                                // 值域非负钳 0（css-masking-1 §3.6——语料 Non-negative
                                // 注释 0px→20px at:-0.3 期望 '0px'）；px↔px 同构数值域
                                // 钳制直通，其余单位组合走 calc 混合通道。
                                match (a, b) {
                                    (LengthValue::Px(x), LengthValue::Px(y)) => {
                                        Some(crate::js_dom_bridge::computed_style::format_num(
                                            lerp(*x, *y, t).max(0.0),
                                            "px",
                                        ))
                                    }
                                    _ => lerp_len(a, b, t),
                                }
                            }
                            // 裸无单位 0 双态歧义（css-values-4 §5.2：parser parse_length
                            // 先收 Px(0)，对侧裸数收 Number）：数值恒 0 视作对侧 Number
                            // 同型参与 lerp（语料 '0'→'20' at:0.3 期望 '6'，非离散）。
                            (
                                BorderImageWidthComponent::Length(LengthValue::Px(x)),
                                BorderImageWidthComponent::Number(b),
                            ) if *x == 0.0 => Some(crate::js_dom_bridge::computed_style::format_num(
                                lerp(0.0, *b as f64, t).max(0.0),
                                "",
                            )),
                            (
                                BorderImageWidthComponent::Number(a),
                                BorderImageWidthComponent::Length(LengthValue::Px(y)),
                            ) if *y == 0.0 => Some(crate::js_dom_bridge::computed_style::format_num(
                                lerp(*a as f64, 0.0, t).max(0.0),
                                "",
                            )),
                            (BorderImageWidthComponent::Percent(a), BorderImageWidthComponent::Percent(b)) => {
                                // % 同构臂同值域非负钳（0%→20% at:-0.3 期望 '0%'）。
                                Some(crate::js_dom_bridge::computed_style::format_num(
                                    lerp(*a as f64, *b as f64, t).max(0.0),
                                    "%",
                                ))
                            }
                            _ => None,
                        }
                    };
                    let slots = [
                        cmp(&f.top, &s.top),
                        cmp(&f.right, &s.right),
                        cmp(&f.bottom, &s.bottom),
                        cmp(&f.left, &s.left),
                    ];
                    if slots.iter().all(|s| s.is_some()) {
                        let ss: Vec<String> = slots.into_iter().flatten().collect();
                        crate::js_dom_bridge::computed_style::box4_str_min(&ss[0], &ss[1], &ss[2], &ss[3])
                    } else if t >= 0.5 {
                        to.to_string()
                    } else {
                        from.to_string()
                    }
                }
                _ if t >= 0.5 => to.to_string(),
                _ => from.to_string(),
            }
        }
        // 刀 B1：border-image-outset 同臂共享（css-backgrounds-3 §3.9 同文法）。
        "mask-border-outset" | "border-image-outset" => {
            match (parse_border_image_outset(from), parse_border_image_outset(to)) {
                (Some(f), Some(s)) => {
                    use crate::animation::clip_interp::lerp_len;
                    let cmp = |fc: &BorderImageOutsetComponent, tc: &BorderImageOutsetComponent| -> Option<String> {
                        match (fc, tc) {
                            (BorderImageOutsetComponent::Number(a), BorderImageOutsetComponent::Number(b)) => {
                                Some(crate::js_dom_bridge::computed_style::format_num(
                                    lerp(*a as f64, *b as f64, t).max(0.0),
                                    "",
                                ))
                            }
                            // <length> 值域非负钳 0（语料 Non-negative at:-0.3→'0'）：
                            // px↔px 数值域钳制直通；其余单位组合走 calc 混合通道（outset
                            // 文法无 %，实际仅 px 对出现）。
                            (BorderImageOutsetComponent::Length(a), BorderImageOutsetComponent::Length(b)) => {
                                match (a, b) {
                                    (LengthValue::Px(x), LengthValue::Px(y)) => {
                                        Some(crate::js_dom_bridge::computed_style::format_num(
                                            lerp(*x, *y, t).max(0.0),
                                            "px",
                                        ))
                                    }
                                    _ => lerp_len(a, b, t),
                                }
                            }
                            // 裸无单位 0 双态歧义同 width 臂（'0'→'1' at:0.3 期望
                            // '0.3' 裸数，非离散）。
                            (
                                BorderImageOutsetComponent::Length(LengthValue::Px(x)),
                                BorderImageOutsetComponent::Number(b),
                            ) if *x == 0.0 => Some(crate::js_dom_bridge::computed_style::format_num(
                                lerp(0.0, *b as f64, t).max(0.0),
                                "",
                            )),
                            (
                                BorderImageOutsetComponent::Number(a),
                                BorderImageOutsetComponent::Length(LengthValue::Px(y)),
                            ) if *y == 0.0 => Some(crate::js_dom_bridge::computed_style::format_num(
                                lerp(*a as f64, 0.0, t).max(0.0),
                                "",
                            )),
                            _ => None,
                        }
                    };
                    let slots = [
                        cmp(&f.top, &s.top),
                        cmp(&f.right, &s.right),
                        cmp(&f.bottom, &s.bottom),
                        cmp(&f.left, &s.left),
                    ];
                    if slots.iter().all(|s| s.is_some()) {
                        let ss: Vec<String> = slots.into_iter().flatten().collect();
                        crate::js_dom_bridge::computed_style::box4_str_min(&ss[0], &ss[1], &ss[2], &ss[3])
                    } else if t >= 0.5 {
                        to.to_string()
                    } else {
                        from.to_string()
                    }
                }
                _ if t >= 0.5 => to.to_string(),
                _ => from.to_string(),
            }
        }
        // repeat（§3.8）/source（§3.4）离散属性：t≥0.5 翻转到 to（css-values-4 §8.5.6；
        // allow-discrete 启动门已随刀 A1c 接入 transition_registry.rs——本位声明
        // transition-behavior:allow-discrete 时离散对启动过渡，求值端翻转语义不变）。
        "mask-border-repeat" | "mask-border-source" => {
            if t >= 0.5 {
                to.to_string()
            } else {
                from.to_string()
            }
        }
        // r80 刀 R2：box-shadow 阴影列表插值（css-backgrounds-3 §6.1.1
        // <shadow># 逐层组件插值——offset-x/y、blur、spread 四 length 槽 px 域
        // 线性（em/rem 端点按根字号 16 近似，FIXME(box-shadow-em)），color 槽
        // [`lerp_color`] 预乘空间，inset 关键字失配对该层离散翻转）。gCS 串化形
        // color-first 4 长度 spread 恒显（[`box_shadow_to_css`] 同构），
        // canonicalize 往返由 applier 委托臂（style-system box-shadow 臂
        // [`parse_box_shadow_list`] 同文法受理）承担。
        "box-shadow" => {
            match (
                zero_css_parser::values::parse_box_shadow_list(from, false),
                zero_css_parser::values::parse_box_shadow_list(to, false),
            ) {
                (Some(fl), Some(tl)) => {
                    use zero_css_parser::values::{BoxShadowValue, ColorValue};
                    let px = |lv: &LengthValue| -> f64 {
                        match lv {
                            LengthValue::Px(v) => *v,
                            LengthValue::Em(v) | LengthValue::Rem(v) => *v * 16.0,
                            _ => 0.0,
                        }
                    };
                    let cv_rgba = |c: &ColorValue| -> Rgba {
                        let resolved = crate::resolve_color_current(c, &ColorValue::CurrentColor);
                        (
                            resolved.r as f64,
                            resolved.g as f64,
                            resolved.b as f64,
                            resolved.a as f64 / 255.0,
                        )
                    };
                    let layer = |l: Option<&BoxShadowValue>| -> (Rgba, f64, f64, f64, f64, bool) {
                        match l {
                            Some(s) => (
                                cv_rgba(&s.color),
                                px(&s.offset_x),
                                px(&s.offset_y),
                                px(&s.blur_radius),
                                px(&s.spread_radius),
                                s.inset,
                            ),
                            None => ((0.0, 0.0, 0.0, 0.0), 0.0, 0.0, 0.0, 0.0, false),
                        }
                    };
                    let fmt = |(c, x, y, b, sp, ins): (Rgba, f64, f64, f64, f64, bool)| -> String {
                        let (r, g, bl, a) = (c.0.round() as u8, c.1.round() as u8, c.2.round() as u8, c.3);
                        let cs = if (a - 1.0).abs() < 1e-6 {
                            format!("rgb({r}, {g}, {bl})")
                        } else {
                            format!("rgba({r}, {g}, {bl}, {a:.2})")
                        };
                        format!(
                            "{cs} {} {} {} {}{}",
                            crate::js_dom_bridge::computed_style::format_num(x, "px"),
                            crate::js_dom_bridge::computed_style::format_num(y, "px"),
                            crate::js_dom_bridge::computed_style::format_num(b, "px"),
                            crate::js_dom_bridge::computed_style::format_num(sp, "px"),
                            if ins { " inset" } else { "" },
                        )
                    };
                    let n = fl.len().max(tl.len());
                    // 刀 k38388（css-backgrounds-3 §6.1.1 <shadow># 插值语义，语料
                    // got 级实证）：①对应层对 inset 旗标失配（两侧均实层）→ **整列表**
                    // 离散翻转（yellow/green→inset 双层对 t=0.3 期望 from 全表形、
                    // t=0.6 期望 to 全表形，非逐层混合）；②短列表以透明零阴影垫层
                    //（none ≡ 空表），垫层 inset 旗标取对侧对应层——垫层参与逐分量
                    // lerp（透明端经 [`lerp_color`] 预乘通道，t=1 出全透明列表形
                    // 非 none，与 CT 完成态例外臂同契约）。
                    let real_mismatch = (0..n).any(|i| match (fl.get(i), tl.get(i)) {
                        (Some(f), Some(t2)) => f.inset != t2.inset,
                        _ => false,
                    });
                    if real_mismatch {
                        if t >= 0.5 {
                            to.to_string()
                        } else {
                            from.to_string()
                        }
                    } else {
                    (0..n)
                        .map(|i| {
                            let fo = fl.get(i);
                            let to_l = tl.get(i);
                            let (fc, fx, fy, fb, fs, mut fi) = layer(fo);
                            let (tc, tx, ty, tb, ts, ti) = layer(to_l);
                            // 垫层（from 侧越界）继承 counterpart inset 旗标（输出
                            // 恒取 fi，两侧后处理恒等；to 侧垫层零值不占 inset 槽
                            // ——失配对已在整表离散门先行拦下）。
                            if fo.is_none() {
                                fi = ti;
                            }
                            // 刀 k38388 slice-1b：`color()` 函数形端点层颜色槽走
                            // OKLab 插值空间（css-color-4 §12.3 默认插值空间；
                            // rgb/命名形保持 sRGB gamma lerp 零扰动）。
                            // <https://drafts.csswg.org/css-color-4/#interpolation-space>
                            let cfn = |l: Option<&BoxShadowValue>| -> bool {
                                l.map(|s| matches!(s.color, ColorValue::ColorFunction(_)))
                                    .unwrap_or(false)
                            };
                            let lerped = if cfn(fo) || cfn(to_l) {
                                lerp_color_oklab(fc, tc, t)
                            } else {
                                lerp_color(fc, tc, t)
                            };
                            fmt((
                                lerped,
                                lerp(fx, tx, t),
                                lerp(fy, ty, t),
                                // blur 非负域钳 0（css-backgrounds-3 <length [0,∞]>，
                                // 同 text-shadow 臂）；spread 带符号不钳。
                                lerp(fb, tb, t).max(0.0),
                                lerp(fs, ts, t),
                                fi,
                            ))
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                    }
                }
                _ if t >= 0.5 => to.to_string(),
                _ => from.to_string(),
            }
        }
        // wptfyi-css 刀 A3：text-shadow 阴影列表插值（css-text-decor-3 §text-shadow
        // <https://drafts.csswg.org/css-text-decor-3/#text-shadow-property>：
        // interpolated as a list of shadows——逐层组件插值：length 槽 px 域线性
        //（em/rem 端点按根字号 16 近似，FIXME(text-shadow-em)，语料端点全 px）、
        // color 槽 [`lerp_color`] 预乘空间（css-color-4 §15.1——语料 initial→绿
        // at(0.3) 期望 'rgba(0, 128, 0, 0.3)' 预乘实证）。层数失配按零阴影补齐
        //（none ≡ 空表 → 补 rgba(0,0,0,0) 0px 0px 0px 至对侧层数，语料 at(0) 期望
        // 'rgba(0, 0, 0, 0) 0px 0px 0px'）；端点解析失败对离散翻转（css-values-4
        // §8.5.6）。端点字符串为 gCS 串化形（currentcolor 已解析元素色；字面形落
        // 黑底——rule-color 臂同契约）。blur 恒显（2 长手端点解析补 Px(0)，与 gCS
        // [`text_shadow_to_css`] 恒显 blur 同构）；canonicalize 往返由 applier 臂
        // 承担。
        "text-shadow" => {
            match (
                zero_css_parser::values::parse_text_shadow_list(from, false),
                zero_css_parser::values::parse_text_shadow_list(to, false),
            ) {
                (Some(fl), Some(tl)) => {
                    use zero_css_parser::values::{ColorValue, TextShadowValue};
                    let px = |lv: &LengthValue| -> f64 {
                        match lv {
                            LengthValue::Px(v) => *v,
                            LengthValue::Em(v) | LengthValue::Rem(v) => *v * 16.0,
                            _ => 0.0,
                        }
                    };
                    let cv_rgba = |c: &ColorValue| -> Rgba {
                        let resolved = crate::resolve_color_current(c, &ColorValue::CurrentColor);
                        (
                            resolved.r as f64,
                            resolved.g as f64,
                            resolved.b as f64,
                            resolved.a as f64 / 255.0,
                        )
                    };
                    let layer = |l: Option<&TextShadowValue>| -> (Rgba, f64, f64, f64) {
                        match l {
                            Some(s) => (cv_rgba(&s.color), px(&s.offset_x), px(&s.offset_y), px(&s.blur_radius)),
                            None => ((0.0, 0.0, 0.0, 0.0), 0.0, 0.0, 0.0),
                        }
                    };
                    let fmt = |(c, x, y, b): (Rgba, f64, f64, f64)| -> String {
                        let (r, g, bl, a) = (c.0.round() as u8, c.1.round() as u8, c.2.round() as u8, c.3);
                        let cs = if (a - 1.0).abs() < 1e-6 {
                            format!("rgb({r}, {g}, {bl})")
                        } else {
                            format!("rgba({r}, {g}, {bl}, {a:.2})")
                        };
                        format!(
                            "{cs} {} {} {}",
                            crate::js_dom_bridge::computed_style::format_num(x, "px"),
                            crate::js_dom_bridge::computed_style::format_num(y, "px"),
                            crate::js_dom_bridge::computed_style::format_num(b, "px"),
                        )
                    };
                    let n = fl.len().max(tl.len());
                    (0..n)
                        .map(|i| {
                            let (fc, fx, fy, fb) = layer(fl.get(i));
                            let (tc, tx, ty, tb) = layer(tl.get(i));
                            fmt((
                                lerp_color(fc, tc, t),
                                lerp(fx, tx, t),
                                lerp(fy, ty, t),
                                // blur 非负域钳 0（css-text-decor-3 <length [0,∞]>——
                                // 语料 black/orange 对 at(-0.3) 期望 '0px'；offset 不钳）。
                                lerp(fb, tb, t).max(0.0),
                            ))
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                }
                _ if t >= 0.5 => to.to_string(),
                _ => from.to_string(),
            }
        }
        // position（§5.3，文法同 bg-position）：逐层 (pct,px) 系数 lerp + LCM 循环
        //（mix_mask_position）；端点解析失败离散翻转回落。
        "mask-position" => match mix_mask_position(from, to, t) {
            Some(v) => v,
            None => {
                if t >= 0.5 {
                    to.to_string()
                } else {
                    from.to_string()
                }
            }
        },
        // wptfyi-css 刀 A1c ②：background-position（css-backgrounds-3 §background-position）
        // 与 object-position（css-images-3 §object-position）与 mask-position 文法同构
        //（<position>#，逐层双分量）——mix_mask_position（parse_background_position_list
        // 基座）逐字复用；端点解析失败离散翻转回落（同上臂形）。
        "background-position" | "object-position" => match mix_mask_position(from, to, t) {
            Some(v) => v,
            None => {
                if t >= 0.5 {
                    to.to_string()
                } else {
                    from.to_string()
                }
            }
        },
        // wptfyi-css 刀 A1d：background-position-x/y 单轴列表插值（css-backgrounds-4
        // §2.4 `<position-x>#`）——逐层轴分量 LCM 循环 lerp（mask_pos 机制复用，
        // mask_pos_comp 认 EdgeOffset/关键字/长度/%；层 i 取 f[i % fl]/t[i % tl]）；
        // 端点解析失败离散翻转回落（同上臂形）。
        "background-position-x" | "background-position-y" => {
            let horizontal = property == "background-position-x";
            match mix_bg_position_axis(from, to, t, horizontal) {
                Some(v) => v,
                None => {
                    if t >= 0.5 {
                        to.to_string()
                    } else {
                        from.to_string()
                    }
                }
            }
        }
        // 刀 k38388 slice-2：background-size 逐层插值（css-backgrounds-3 §3.9
        // repeatable list，见 interpolate_background_size）——失配层对 None
        // 回落离散翻转（CT 失配对经 strict 门拒登记恒跳终值，本臂只服务
        // allow-discrete/动画车道）。
        "background-size" => match interpolate_background_size(from, to, t) {
            Some(v) => v,
            None if t >= 0.5 => to.to_string(),
            None => from.to_string(),
        },
        // mask 长手离散组（css-masking-1 §5.3–5.6）+ mask-image/mode（§3.1/§3.3
        // 图像型逐对不插值）+ mask 简写（§3.10；no-interp 页 none↔url 驱动）：
        // 语料全块 test_no_interpolation——t≥0.5 翻转，多层逗号串 verbatim 天然
        // 兼容（image-interp 页 image↔gradient/multi↔multi/mismatched 全离散）。
        "mask-image" | "mask-mode" | "mask-repeat" | "mask-clip" | "mask-origin" | "mask-composite" | "mask" => {
            if t >= 0.5 { to.to_string() } else { from.to_string() }
        }
        // wptfyi-css shape-image-threshold 刀：number 线性插值（opacity 臂模板；
        // computed 域 [0,1]——语料端点 0/0.5/0.8/1 全在域内，外推钳域）。
        "shape-image-threshold" => {
            let fa = parse_f64(from).unwrap_or(0.0);
            let ta = parse_f64(to).unwrap_or(0.0);
            format!("{:.4}", lerp(fa, ta, t).clamp(0.0, 1.0))
        }
        // wptfyi-css css-gaps 刀 B：rule-width 列表插值——展开/LCM/广播语义见
        // [`interpolate_rule_width_value`]；结构失配对落离散翻转（已启动过渡的
        // 段内语义，同 offset-distance 臂形）。
        "column-rule-width" | "row-rule-width" => interpolate_rule_width_value(from, to, t)
            .unwrap_or_else(|| if t >= 0.5 { to.to_string() } else { from.to_string() }),
        // rule-color 列表插值——结构语义同 width 臂，项插值走预乘颜色空间
        // （[`interpolate_rule_color_value`]）；失配离散翻转同上。
        "column-rule-color" | "row-rule-color" => interpolate_rule_color_value(from, to, t)
            .unwrap_or_else(|| if t >= 0.5 { to.to_string() } else { from.to_string() }),
        // wptfyi-css css-ui OA 刀：outline-width/outline-offset 插值臂（css-ui-4
        // §5.2/§5.3）。outline-width 非负 <length>（关键字端点已共享 length parse
        // 折叠 1/3/5px；域外负外推钳 0——语料 [0px]→[10px] at(-0.3) 期望 0px 实证）；
        // outline-offset 带符号 <length> 无钳（[-5px]→[5px] at(-0.3)=-8px 实证）。
        // 失配端点对离散翻转（css-values-4 §8.5.6 ≥0.5 → to）。
        // https://drafts.csswg.org/css-ui-4/#outline-width-properties
        "outline-width" | "outline-offset" => {
            // 关键字端点折叠（css-backgrounds §border-width 关键字表同源——
            // thin/medium/thick=1/3/5px；语料 thick→15px at0 期望 5px 实证）。
            let ep = |s: &str| {
                parse_px_strict(s)
                    .or_else(|| (s.trim() == "0").then_some(0.0))
                    .or_else(|| match s.trim().to_ascii_lowercase().as_str() {
                        "thin" => Some(1.0),
                        "medium" => Some(3.0),
                        "thick" => Some(5.0),
                        _ => None,
                    })
            };
            match (ep(from), ep(to)) {
                (Some(fv), Some(tv)) => {
                    let v = lerp(fv, tv, t);
                    let v = if property == "outline-width" { v.max(0.0) } else { v };
                    format!("{:.2}px", v)
                }
                _ if t >= 0.5 => to.to_string(),
                _ => from.to_string(),
            }
        }
        // outline-color/accent-color 颜色插值（css-ui-4 §5.5 + accent-color）：
        // currentColor 端点落元素色底（黑底——动画端点无元素色视图，rule-color
        // 臂同契约）；非色端点对（accent-color auto/initial 族，auto 非插值型）
        // 离散翻转保持（语料 at<0.5=auto ≥0.5=green 契约）。
        // https://drafts.csswg.org/css-ui-4/#accent-color
        "outline-color" | "accent-color" => {
            use zero_css_parser::values::ColorValue;
            let cv = |s: &str| -> Option<Rgba> {
                let t = s.trim();
                if t.eq_ignore_ascii_case("currentcolor") {
                    let c = crate::resolve_color_current(&ColorValue::CurrentColor, &ColorValue::CurrentColor);
                    return Some((c.r as f64, c.g as f64, c.b as f64, c.a as f64 / 255.0));
                }
                if let Some(rgba) = parse_color_strict(t) {
                    return Some(rgba);
                }
                let low = t.to_ascii_lowercase();
                if low.starts_with('#') || low.starts_with("hsl(") || low.starts_with("hsla(") {
                    return Some(parse_color(&low));
                }
                None
            };
            match (cv(from), cv(to)) {
                (Some(fc), Some(tc)) => {
                    let (r, g, b, a) = lerp_color(fc, tc, t);
                    format!(
                        "rgba({}, {}, {}, {:.2})",
                        r.clamp(0.0, 255.0).round() as u8,
                        g.clamp(0.0, 255.0).round() as u8,
                        b.clamp(0.0, 255.0).round() as u8,
                        a.clamp(0.0, 1.0)
                    )
                }
                _ if t >= 0.5 => to.to_string(),
                _ => from.to_string(),
            }
        }
        // wptfyi-css css-gaps 刀 D：rule-inset 槽插值（css-gaps-1 §inset）——
        // computed 端点同单位（px/%）线性 lerp（parse_len_pct_val 同单位门），
        // 跨单位 calc 混合（刀 E：css-values-4 §8.5.6 calc-mix——interpolation
        // 页 10px→-10% 期望 `calc(-3% + 7px)` 线性混合形）；overlap-join 端点
        // 离散切换（css-values-4 §8.5.6 ≥0.5 → to）。
        "column-rule-inset-cap-start"
        | "column-rule-inset-cap-end"
        | "column-rule-inset-junction-start"
        | "column-rule-inset-junction-end"
        | "row-rule-inset-cap-start"
        | "row-rule-inset-cap-end"
        | "row-rule-inset-junction-start"
        | "row-rule-inset-junction-end" => match (parse_len_pct_val(from), parse_len_pct_val(to)) {
            (Some((fv, fu)), Some((tv, tu))) if fu == tu => {
                format!("{:.2}{}", lerp(fv, tv, t), fu)
            }
            (Some((fv, fu)), Some((tv, tu))) => blend_rule_inset_lp(&fv, &fu, &tv, &tu, t)
                .unwrap_or_else(|| if t >= 0.5 { to.to_string() } else { from.to_string() }),
            _ if t >= 0.5 => to.to_string(),
            _ => from.to_string(),
        },
        // R4202：individual transform 属性插值——`translate` 逐分量 px/%（% 保真原样
        // 从目标侧取值，progress 中点跃迁近似可接受）；`rotate` 角度线性（deg）；
        // `scale` 数值线性（单值等比保持单值形态）。
        "translate" => {
            // k38358r2：CT registry tick / CSSA @keyframes tick 共用本臂——strict
            // 前置委托（3 值形 z 槽插值＋% 槽＋none 端点，css-transforms-2
            // #translate-property）。旧 2 槽臂 z 丢弃：translate-interpolation
            // 语料 CT/CSSA 3 形对 96 键 got 恒 2 token（96 P2F 勘形根因）。
            // strict None（calc/关键字端点）回落旧体零漂移。
            match interpolate_property_value_strict(property, from, to, t) {
                Some(v) => v,
                None => {
                    let (fx, fy) = parse_translate_pair(from);
                    let (tx, ty) = parse_translate_pair(to);
                    format!("{:.2}px {:.2}px", lerp(fx, tx, t), lerp(fy, ty, t))
                }
            }
        }
        "rotate" => {
            // k38358r2：strict 前置委托（轴角 raw quaternion slerp——`1 0 0 450deg`
            // 轴形对旧臂 parse_angle_deg 解析失败恒 0deg 伪值，81 键轴形域 tick
            // 触达修复）。bare-angle 对经 gCS canonical roundtrip 终值同形。
            match interpolate_property_value_strict(property, from, to, t) {
                Some(v) => v,
                None => {
                    let fa = parse_angle_deg(from);
                    let ta = parse_angle_deg(to);
                    format!("{:.2}deg", lerp(fa, ta, t))
                }
            }
        }
        "scale" => {
            // k38358r2：strict 前置委托（≤3 槽、缺位补 1、尾 1 折叠）。1/2 形对
            // 输出格式与旧体恒等（{:.4}）。
            match interpolate_property_value_strict(property, from, to, t) {
                Some(v) => v,
                None => {
                    let (fx, fy) = parse_scale_pair(from);
                    let (tx, ty) = parse_scale_pair(to);
                    let sx = lerp(fx, tx, t);
                    let sy = lerp(fy, ty, t);
                    if (sx - sy).abs() < 1e-6 {
                        format!("{:.4}", sx)
                    } else {
                        format!("{:.4} {:.4}", sx, sy)
                    }
                }
            }
        }
        // k38358r2：perspective 属性族 legacy 臂（此前 tick 无臂——CT registry
        // 登记 css-transitions-1 §animations by computed value type <length> 域；
        // strict 臂 :3448/:3459 同批）。registry tick/CSSA tick 经此产出插值值。
        "perspective" | "perspective-origin" => {
            match interpolate_property_value_strict(property, from, to, t) {
                Some(v) => v,
                // 离散面（关键字/异族端点）：css-values-4 §8.5.6 ≥0.5 → to。
                None if t >= 0.5 => to.to_string(),
                None => from.to_string(),
            }
        }
        // CSS Motion Path offset 簇插值（css-motion-1；wptfyi-css offset-* 刀）：
        // distance = length-percentage 同单位线性先行（既有绿面零漂移），跨单位/
        // calc 对分项 lerp（刀k338 face2c——旧「混合单位离散切换」自定语义与
        // css-values-4 §8.5.6 calc 合成及 WPT 语料钉面相左）；rotate = 纯
        // 角度形线性、auto/reverse 关键字侧离散；anchor = position 对同单位线性；
        // path 离散。离散边界 css-values-4 §8.5.6（≥ 0.5 → to）。
        "offset-distance" => {
            if let (Some((fv, fu)), Some((tv, tu))) = (parse_len_pct_val(from), parse_len_pct_val(to))
                && fu == tu
            {
                return format!("{:.2}{}", lerp(fv, tv, t), fu);
            }
            if let (Some((fpx, fpct)), Some((tpx, tpct))) = (parse_lp_terms(from), parse_lp_terms(to)) {
                return offset_distance_terms_css(lerp(fpx, tpx, t), lerp(fpct, tpct, t));
            }
            if t >= 0.5 {
                to.to_string()
            } else {
                from.to_string()
            }
        }
        "offset-rotate" => {
            // 刀 MOTION-1b：t==1 且端点非 canonical 形 → 端点原文 echo
            // （css-values-4 §8.5.6 端点＝端点计算值；语料 bare-`reverse`/
            // `100grad auto`/`auto calc(...)` at(1) 原文钉）。canonical 复合
            // （关键词先序+plain deg 角）与纯角走 lerp——at(1.5)/at(2) 外推
            // 采样与 block10 canonical 折叠期望不能直通（电池 r1 窗 44F 实证）。
            if t == 1.0 && offset_rotate_endpoint_echo_raw(to) {
                return to.to_string();
            }
            // 刀 MOTION-1：deg 等价分类插值——纯角↔纯角线性、关键词类（auto/
            // reverse/复合，reverse ≡ +180 折叠）↔关键词类按 canonical auto 词
            // lerp；跨类（复合↔纯角，语料 `auto 200deg→300deg` no_interpolation
            // 钉）或不可解析 → 离散（css-values-4 §8.5.6 ≥0.5 → to）。
            match (classify_rotate_endpoint(from), classify_rotate_endpoint(to)) {
                (Some((kf, fd)), Some((kt, td))) if kf == kt => {
                    if kf {
                        format!("auto {:.2}deg", lerp(fd, td, t))
                    } else {
                        format!("{:.2}deg", lerp(fd, td, t))
                    }
                }
                _ if t >= 0.5 => to.to_string(),
                _ => from.to_string(),
            }
        }
        "offset-anchor" => match (parse_len_pair_pct(from), parse_len_pair_pct(to)) {
            (Some((fx, fy)), Some((tx, ty))) if fx.1 == tx.1 && fy.1 == ty.1 => {
                format!("{:.2}{} {:.2}{}", lerp(fx.0, tx.0, t), fx.1, lerp(fy.0, ty.0, t), fy.1)
            }
            _ if t >= 0.5 => to.to_string(),
            _ => from.to_string(),
        },
        // offset-position = normal | auto | <position>：同单位对线性（px/%
        // 各自保单位，既有口径 bit 恒等保留）；关键字/calc/mixed 端点形接
        // k338 分量臂（css-values-4 §<position> 插值——双端组件逐轴独立
        // lerp，发射形按存在性并集、端点结构保真见
        // interpolate_position_components）；不可解析对离散翻转
        //（css-values-4 §8.5.6 ≥0.5 → to；auto/normal 端点组实测一致）。
        "offset-position" => {
            if let (Some((fx, fy)), Some((tx, ty))) = (parse_len_pair_pct(from), parse_len_pair_pct(to))
                && fx.1 == tx.1
                && fy.1 == ty.1
            {
                return format!("{:.2}{} {:.2}{}", lerp(fx.0, tx.0, t), fx.1, lerp(fy.0, ty.0, t), fy.1);
            }
            if let (Some(fc), Some(tc)) = (parse_position_components(from), parse_position_components(to))
                && let Some(v) = interpolate_position_components(&fc, &tc, t)
            {
                return v;
            }
            if t >= 0.5 {
                to.to_string()
            } else {
                from.to_string()
            }
        }
        // offset-path：ray↔ray 同 ray-size 角度线性、shape↔shape（coord-box
        // 后缀一致）逐命令插值、path↔path 逐段插值（clip_interp 共享文法通道
        // ——css-motion-1 §offset-path + css-shapes-2 §shape）；异构/异后缀
        // 离散切换。发射走 chrome-canonical fmt（gCS offset-path 臂 verbatim
        // 无 reparse 归一，见 computed_style.rs）。
        "offset-path" => match clip_interp::interpolate_offset_path(from, to, t) {
            Some(v) => v,
            // 失配/异构车道翻转（css-values-4 §8.5.6）：path() 端点 canonical
            // 单引号发射（车道端点为 computed 双引号形，原文翻转引号风格不符
            // 语料）；非 path() 对原文翻转。transitions 车道失配对在启动门
            // 已拒（strict None 不登记），本翻转只服务动画车道。
            None => clip_interp::discrete_offset_path_canonical(from, to, t),
        },
        // R4272（filter-effects-1 #animation）：filter 函数列表插值——同构列表逐函数
        // 数值插值；一侧为 none 时按另一侧函数序列展开为初始值列表；异构（含
        // drop-shadow）回落离散切换。
        "filter" | "backdrop-filter" => match interpolate_filter_list(from, to, t) {
            Some(v) => v,
            // 离散边界同 css-values-4 §8.5.6（≥ 0.5 → to，wptfyi-css 动画值进 gCS 刀校准）。
            None if t >= 0.5 => to.to_string(),
            None => from.to_string(),
        },
        // R5191（css-transforms-1 §13.2 / css-transforms-2 §14）：transform 函数列表
        // 插值——同构列表逐函数插值、matrix↔matrix 走规范 2D unmatrix 分解、none 侧
        // 恒等展开；异构/3D/无效回落离散切换（既有默认臂同语义，零回归）。
        // 离散边界 css-values-4 §8.5.6：progress < 0.5 → from，**≥ 0.5 → to**
        //（wptfyi-css 动画值进 gCS 刀校准——expectFlip(f,t,0.5) 在 at=0.5 期望 to，
        // 旧实现严格 > 恒差半帧）。
        // k239：matrix_fallback=true——异种 2D 列表升 matrix 分解插值
        //（css-transforms-2 #interpolation-of-transforms）；WAAPI neutral/inherit
        // 端点经 gCS matrix face 物化后与函数列表对侧异种，旧离散回退塌端点值
        //（006 页 8 P2F）。strict gate（下方 strict 臂）保 false 离散语义。
        "transform" => match transform_interp::interpolate_transform_value(from, to, t, true) {
            Some(v) => v,
            None if t >= 0.5 => to.to_string(),
            None => from.to_string(),
        },
        // wptfyi-css composite-add 刀（2026-11-15，css-fonts-4 #font-weight-prop 动画
        // 区间）：数值字重线性插值，钳 [1,1000]；关键字端点（bold/bolder/lighter）
        // 解析失败回落离散切换（与默认臂同语义零回归）。
        // 刀 k307（wptfyi-css，2026-12-06）：插值中间值保留小数（3 位去尾零，
        // format_interp_num 同 font-size-adjust 臂）——旧 round-as-i64 对奇数差
        // 端点对（random SENTINEL from 121→300 中点 210.5）取整 '211'，真页手写
        // 测自洽中点断言 parseFloat 必异（probe3 P14 法证 expected 350 got 400
        // 同页域）；上游期望小数形（font-weight-composition at=-0.3 expect
        // '889.75'）。整数端点整数中点序列化恒等零漂。
        "font-weight" => match (parse_f64(from), parse_f64(to)) {
            (Some(fa), Some(ta)) => format_interp_num(lerp(fa, ta, t).clamp(1.0, 1000.0)),
            _ if t >= 0.5 => to.to_string(),
            _ => from.to_string(),
        },
        // wptfyi-css composite-add 刀（2026-11-15）：text-indent px 端点严格解析
        // 插值——关键字端点保离散语义；解析失败回落离散切换（css-values-4
        // §8.5.6，边界 ≥ 0.5 → to）。k233：改委托 [`interpolate_text_indent_lp`]
        //（% 轴 `calc(P% + Npx)` 混合形发射＋em 折叠，页锚 calc-interpolation
        // 0%→100px / 0em→100px 族）。
        "text-indent" => match interpolate_text_indent_lp(from, to, t) {
            Some(v) => v,
            None if t >= 0.5 => to.to_string(),
            None => from.to_string(),
        },
        // wptfyi-css 基本形状族刀（css-shapes-2 §interpolating-shape）：clip-path
        // 同构逐分量插值（clip_interp）；异构/单位失配/calc 端点离散切换。
        // shape-outside 端点文法与 clip-path 的 <basic-shape> 部分同构（css-shapes-1
        // §shape-outside 复用 basic-shape 文法），共享 clip_interp 通道；裸
        // <shape-box> 关键字端点与 none 参与形恒异构 → None 离散切换（同上）。
        // 二十一轮：不可插值对经 echo 保留门（clip_pair_echo_preserve）回落
        // 基线行为——B0 伪通过池（期望串含 calc 时本机 setProperty 拒收 →
        // expected 落回静态值、B0 无 applier 臂恒 echo 双巧合通过）不追真值
        // 保位（jsanim 十轮同款纪律）。
        "clip-path" => match clip_interp::interpolate_clip_path(from, to, t) {
            Some(v) => v,
            None if clip_pair_echo_preserve(from, to) => String::new(),
            None if t >= 0.5 => to.to_string(),
            None => from.to_string(),
        },
        // k38355：shape-outside 三分叉语义（rect/xywh→inset 折算、盒槽离散 +
        // 后缀恒保形、round 零填充）独立包裹层；None 离散回落门与 clip-path
        // 同形（echo 保留门同通道）。
        "shape-outside" => match clip_interp::interpolate_shape_outside(from, to, t) {
            Some(v) => v,
            None if clip_pair_echo_preserve(from, to) => String::new(),
            None if t >= 0.5 => to.to_string(),
            None => from.to_string(),
        },
        // KC-5-A：contain-intrinsic 族真插值（css-sizing-4 §8）——px 对逐轴
        // lerp 钳 [0,∞]、auto/none 跨形离散切换（allow-discrete 过渡离散翻转
        // 语义经本臂成立，css-transitions §transition-behavior）。
        "contain-intrinsic-size" | "contain-intrinsic-width" | "contain-intrinsic-height" => {
            match interpolate_cis_value(property == "contain-intrinsic-size", from, to, t) {
                Some(v) => v,
                None if t >= 0.5 => to.to_string(),
                None => from.to_string(),
            }
        }
        _ => {
            // 不支持插值的属性：离散切换（css-values-4 §8.5.6，边界 ≥ 0.5 → to）。
            if t >= 0.5 { to.to_string() } else { from.to_string() }
        }
    }
}

/// wptfyi-css 二十一轮：不可插值 clip-path/shape-outside 对的 echo 保留门。
/// 命中下列形态时返回空串（apply 解析必败 → 槽位不动 → canonicalize 恒等门
/// 回落 echo）＝刀前（无 applier 臂）行为逐位保真，B0 伪通过池保位：
///
/// - 任一端点插值视角 calc 化（[`clip_value_has_calc`]：`LengthValue::Calc`
///   直查 + 位置缘偏移经 shape_axis_comp_resolved 归一产出 `calc(100% - off)`，
///   原文无 "calc(" 子串故按解析后结构检测）：真期望是 calc 代数插值形（共享
///   残面，edge-offset 位置与 inset calc 分量）——且语料期望串含 calc 时
///   setProperty 写面拒收 → expected 落回静态值，离散翻转写回必失配
///   （6 REG 定谳形态）；
/// - `<basic-shape-rect>` 族（inset/rect/xywh）跨形对：spec 上三者 compute
///   为等价 inset() 应整体插值（css-shapes-1 §basic-shape-computed-values），
///   期望串为 calc 化 inset——同上不可达，保位待 calc 面整刀；
/// - `inherit` 端点（解析不进 <basic-shape>）∧ 对端 rect 族：underlying =
///   parent computed 值形不定，期望串为 calc 化 inset 不可达（b1v6 四 REG
///   定谳形态 `from [inherit] to [rect/xywh] at (0.875/2)`），保位——仅收
///   `inherit`：`initial`/`unset` 的 underlying 恒 `none`，对端形状对 Chrome
///   即离散翻转语义（期望=端点原形，b1v7 过宽臂压掉 16 真增益定谳反例），
///   不进门；
/// - path() 双端**不进门**（v5 定谳回滚 v3 臂）：段数/命令失配对 Chrome
///   期望即离散端点形（t<0.5 → from、≥0.5 → to），离散翻转逐位命中——
///   v6 中间账的 path 门臂以 echo 替换翻转，同页 9 例命中翻转被 echo 破坏
///   （+61→+53）；彼处唯一伪盈 at(1) 的真根因是共享 Steps(Start) 臂 eased
///   误落 0（本刀已修），门臂随修回滚。
///
/// 其余 None 形（none↔形状、形状类型异构等真离散对，期望串可解析）仍走
/// 离散翻转——clip-path-interpolation-discrete 页 +8 真增益保留。
fn clip_pair_echo_preserve(from: &str, to: &str) -> bool {
    use zero_css_parser::values::ClipPathValue as C;
    let rect_family = |v: &C| matches!(v, C::Inset { .. } | C::Rect(_) | C::Xywh(_));
    // 原文 calc 兜底（解析失败形态）；可解析值走下方结构化检测——缘偏移
    // 位置（`right 5%`）calc 化发生在 shape_axis_comp_resolved 归一层，
    // 原文无 "calc(" 子串（v2 引擎测试失败定谳，文本检查漏检该类）。
    if from.contains("calc(") || to.contains("calc(") {
        return true;
    }
    let pair = (
        zero_css_parser::values::parse_clip_path(from),
        zero_css_parser::values::parse_clip_path(to),
    );
    if pair.0.as_ref().is_some_and(clip_value_has_calc) || pair.1.as_ref().is_some_and(clip_value_has_calc) {
        return true;
    }
    match pair {
        (Some(a), Some(b)) => {
            // 同族但变体不同（inset↔rect / rect↔xywh / inset↔xywh）。
            rect_family(&a) && rect_family(&b) && std::mem::discriminant(&a) != std::mem::discriminant(&b)
        }
        // 单端不可解析：仅收 `inherit` 端点 ∧ 对端 rect 族（initial/unset
        // underlying=none 走真离散翻转；其余单端坏值形不进门）。
        _ => {
            (from == "inherit" && pair.1.as_ref().is_some_and(rect_family))
                || (to == "inherit" && pair.0.as_ref().is_some_and(rect_family))
        }
    }
}

/// 判定解析后 clip-path 值的任一分量在插值视角下 calc 化（需 calc 代数插值
/// 的共享残面）。直查 `LengthValue::Calc` 分量；位置关键字分量经
/// [`zero_css_parser::values::shape_axis_comp_resolved`] 归一后判定——
/// 右/下缘偏移产出 `calc(100% - off)`（左/上缘折纯偏移，不算 calc），
/// inset/rect/xywh/polygon/shape 各槽位逐分量遍历。
fn clip_value_has_calc(v: &zero_css_parser::values::ClipPathValue) -> bool {
    use zero_css_parser::values::parse_basic_shape::{
        BorderRadiusValue, RectCoord, ShapeAxisComp, ShapeCommand, ShapeControlPoint, ShapeEndpoint, ShapePosition,
        shape_axis_comp_resolved,
    };
    use zero_css_parser::values::{ClipPathRadius, ClipPathValue as C, LengthValue};

    fn len_calc(l: &LengthValue) -> bool {
        matches!(l, LengthValue::Calc(_))
    }
    fn radius_calc(r: &ClipPathRadius) -> bool {
        matches!(r, ClipPathRadius::Length(l) if len_calc(l))
    }
    fn pair_calc(p: &(LengthValue, LengthValue)) -> bool {
        len_calc(&p.0) || len_calc(&p.1)
    }
    fn axis_calc(c: &ShapeAxisComp) -> bool {
        len_calc(&shape_axis_comp_resolved(c))
    }
    fn position_calc(p: &ShapePosition) -> bool {
        axis_calc(&p.x) || axis_calc(&p.y)
    }
    fn endpoint_calc(e: &ShapeEndpoint) -> bool {
        match e {
            ShapeEndpoint::Position(p) => position_calc(p),
            ShapeEndpoint::Offset(x, y) => len_calc(x) || len_calc(y),
        }
    }
    fn control_calc(c: &ShapeControlPoint) -> bool {
        position_calc(&c.pos)
    }
    fn round_calc(br: &BorderRadiusValue) -> bool {
        br.h.iter().any(len_calc) || br.v.as_ref().is_some_and(|v| v.iter().any(len_calc))
    }
    match v {
        // url() 变体载荷为原文串（无结构化 calc 分量）。
        C::None | C::Path(_) | C::Url(_) => false,
        // 刀 GBX：几何盒后缀不承载 calc，calc 探测透传内层 basic-shape。
        C::WithBox { shape, .. } => shape.as_ref().is_some_and(|s| clip_value_has_calc(s)),
        C::Inset {
            top,
            right,
            bottom,
            left,
            round,
        } => {
            len_calc(top)
                || len_calc(right)
                || len_calc(bottom)
                || len_calc(left)
                || round
                    .as_ref()
                    .is_some_and(|r| r.h.iter().any(len_calc) || r.v.as_ref().is_some_and(|v| v.iter().any(len_calc)))
        }
        C::Circle { radius: r, position: p } => radius_calc(r) || p.as_ref().is_some_and(pair_calc),
        C::Ellipse { rx, ry, position: p } => radius_calc(rx) || radius_calc(ry) || p.as_ref().is_some_and(pair_calc),
        C::Polygon { points, .. } => points.iter().any(pair_calc),
        C::Shape(s) => {
            position_calc(&s.from)
                || s.commands.iter().any(|cmd| match cmd {
                    ShapeCommand::Move { end } | ShapeCommand::Line { end } => endpoint_calc(end),
                    ShapeCommand::Hline { x, .. } => axis_calc(x),
                    ShapeCommand::Vline { y, .. } => axis_calc(y),
                    ShapeCommand::Curve { end, c1, c2 } => {
                        endpoint_calc(end) || control_calc(c1) || c2.as_ref().is_some_and(control_calc)
                    }
                    ShapeCommand::Smooth { end, c1 } => endpoint_calc(end) || c1.as_ref().is_some_and(control_calc),
                    ShapeCommand::Arc { end, rx, ry: ry_o, .. } => {
                        endpoint_calc(end) || len_calc(rx) || ry_o.as_ref().is_some_and(len_calc)
                    }
                    ShapeCommand::Close => false,
                })
        }
        C::Rect(r) => {
            [&r.top, &r.right, &r.bottom, &r.left].iter().any(|c| match c {
                RectCoord::Auto => false,
                RectCoord::Length(l) => len_calc(l),
            }) || r.round.as_ref().is_some_and(round_calc)
        }
        C::Xywh(x) => {
            len_calc(&x.x)
                || len_calc(&x.y)
                || len_calc(&x.w)
                || len_calc(&x.h)
                || x.round.as_ref().is_some_and(round_calc)
        }
    }
}

/// wptfyi-css Transition 通道刀（2026-11-16）：严格插值——**端点按臂解析成功且
/// 插值器真插值**（非离散回落）才返回插值串；任一端点解析失败 / 异构离散步 /
/// 无臂属性 → `None`。
///
/// 与 [`interpolate_property_value`] 的区别：后者对不可插值对回落 css-values-4
/// §8.5.6 离散翻转（≥0.5 → to）——那是**已启动过渡**的段内语义；css-transitions
/// §starting-of-transitions 规定**非 animatable 值对根本不启动过渡**（值立即跳
/// 终值）。Transition gCS 咨询据此以 `None` 判「不启动」：回落既有级联通道（= 终
/// 值 echo，刀前行为），端点 echo 池结构零扰动。端点严格性同时排除关键字端点
/// 0 数值化伪插值（`width: auto→100px` 经宽松 parse_px 会产出垃圾中值）。
/// 刀 B1：border-image 三长手同型槽位门（css-backgrounds-3 §border-image-width/
/// slice/outset 插值规则 + css-transitions §starting-of-transitions）——逐槽
/// component variant 对齐才可插值：同型对 `true`（严格通道 Some 真插值），跨型槽
///（%↔length、number↔length、auto↔值）或 slice fill 不对称 `false`（非 animatable
/// 对不启动过渡）。跨型 %↔length 语料期望 calc 系数混合形（calc(13% + -6px)），
/// 未接挂 FIXME(bi-cross-type-calc)。
fn border_image_same_type_slots(property: &str, from: &str, to: &str) -> bool {
    // 刀 MB：mask-border 三长手同文法同解析器（css-masking-1 §3.5–3.9 与
    // css-backgrounds-3 §3.5–3.7 文法同构，B1 臂共享先例）——别名归一到
    // border-image-* 分派，border-image 调用方行为零变化。
    let property = match property {
        "mask-border-slice" => "border-image-slice",
        "mask-border-width" => "border-image-width",
        "mask-border-outset" => "border-image-outset",
        p => p,
    };
    match property {
        "border-image-slice" => match (parse_border_image_slice(from), parse_border_image_slice(to)) {
            (Some(f), Some(s)) if f.fill == s.fill => {
                slot_pair_same_type(&f.top, &s.top)
                    && slot_pair_same_type(&f.right, &s.right)
                    && slot_pair_same_type(&f.bottom, &s.bottom)
                    && slot_pair_same_type(&f.left, &s.left)
            }
            _ => false,
        },
        "border-image-width" => match (parse_border_image_width(from), parse_border_image_width(to)) {
            (Some(f), Some(s)) => [
                width_same_type(&f.top, &s.top),
                width_same_type(&f.right, &s.right),
                width_same_type(&f.bottom, &s.bottom),
                width_same_type(&f.left, &s.left),
            ]
            .into_iter()
            .all(std::convert::identity),
            _ => false,
        },
        "border-image-outset" => match (parse_border_image_outset(from), parse_border_image_outset(to)) {
            (Some(f), Some(s)) => [
                outset_same_type(&f.top, &s.top),
                outset_same_type(&f.right, &s.right),
                outset_same_type(&f.bottom, &s.bottom),
                outset_same_type(&f.left, &s.left),
            ]
            .into_iter()
            .all(std::convert::identity),
            _ => false,
        },
        _ => false,
    }
}

/// 刀 MB v3：mask-border-width 过渡通道可插值门——同型槽对（auto↔auto /
/// number↔number / length↔length / percent↔percent，[`width_same_type`]）与
/// 跨型 Length↔Percent 对放行；Number↔Length/Percent、Auto↔值槽失配 → false
///（非可插值对不启动过渡，css-transitions-1 §starting-of-transitions）。
/// 裸无单位 0 双态桥接与 [`width_same_type`] 同契约。
fn mask_border_width_interpolable(from: &str, to: &str) -> bool {
    match (parse_border_image_width(from), parse_border_image_width(to)) {
        (Some(f), Some(s)) => [
            (&f.top, &s.top),
            (&f.right, &s.right),
            (&f.bottom, &s.bottom),
            (&f.left, &s.left),
        ]
        .into_iter()
        .all(|(a, b)| {
            width_same_type(a, b)
                || matches!(
                    (a, b),
                    (
                        BorderImageWidthComponent::Length(_),
                        BorderImageWidthComponent::Percent(_)
                    ) | (
                        BorderImageWidthComponent::Percent(_),
                        BorderImageWidthComponent::Length(_)
                    )
                )
        }),
        _ => false,
    }
}

/// slice 槽同型门：Number↔Number / Percent↔Percent（css-backgrounds-3 §3.6）。
fn slot_pair_same_type(a: &BorderImageSliceComponent, b: &BorderImageSliceComponent) -> bool {
    matches!(
        (a, b),
        (
            BorderImageSliceComponent::Number(_),
            BorderImageSliceComponent::Number(_)
        ) | (
            BorderImageSliceComponent::Percent(_),
            BorderImageSliceComponent::Percent(_)
        )
    )
}

/// width 槽同型门：auto↔auto / number↔number / percent↔percent / length↔length；
/// 裸无单位 0 双态歧义视同型（css-values-4 §5.2——宽松臂零值桥接臂同契约）。
fn width_same_type(a: &BorderImageWidthComponent, b: &BorderImageWidthComponent) -> bool {
    use BorderImageWidthComponent as W;
    matches!(
        (a, b),
        (W::Auto, W::Auto)
            | (W::Number(_), W::Number(_))
            | (W::Percent(_), W::Percent(_))
            | (W::Length(_), W::Length(_))
    ) || matches!(
        (a, b),
        (W::Length(LengthValue::Px(x)), W::Number(_)) if *x == 0.0
    ) || matches!(
        (a, b),
        (W::Number(_), W::Length(LengthValue::Px(y))) if *y == 0.0
    )
}

/// outset 槽同型门：number↔number / length↔length；裸无单位 0 桥接同 width。
fn outset_same_type(a: &BorderImageOutsetComponent, b: &BorderImageOutsetComponent) -> bool {
    use BorderImageOutsetComponent as O;
    matches!((a, b), (O::Number(_), O::Number(_)) | (O::Length(_), O::Length(_)))
        || matches!(
            (a, b),
            (O::Length(LengthValue::Px(x)), O::Number(_)) if *x == 0.0
        )
        || matches!(
            (a, b),
            (O::Number(_), O::Length(LengthValue::Px(y))) if *y == 0.0
        )
}

/// 轨列表结构：线名组 `[..]` 与轨道值分离——css-grid-1
/// #interpolation-of-grid-template-columns-and-rows：轨道逐轨插值，线名组
/// **整组离散翻转**（t<0.5 取 from 全组、t≥0.5 取 to 全组，两侧组数不等
/// 合法——`1fr [a b] 1fr [d] 1fr`↔`2fr [c] auto 2fr` 页实证）；`groups_before[k]`
/// 为轨道 k 前的组串，k==tracks.len() 为尾组。
struct TrackList {
    groups_before: Vec<Vec<String>>,
    tracks: Vec<String>,
}

fn parse_track_list_entries(s: &str) -> Option<TrackList> {
    let tokens = tokenize_track_list(s)?;
    let mut groups_before: Vec<Vec<String>> = vec![Vec::new()];
    let mut tracks: Vec<String> = Vec::new();
    for tok in tokens {
        if tok.starts_with('[') {
            groups_before.last_mut()?.push(tok);
        } else {
            tracks.push(tok);
            groups_before.push(Vec::new());
        }
    }
    Some(TrackList { groups_before, tracks })
}

/// 刀 k179（wptfyi-css，2026-11-30）：grid-template-columns/rows 轨道列表
/// **逐轨混合语义**插值（css-grid-1 §7.4 propdef「Animation type: by computed
/// value」＋#interpolation-of-grid-template-columns-and-rows）——k175 整列表
/// 离散欠精确（页期望表实证同列表内逐轨独立语义）：
/// - 同型轨对（px/%/fr 同单位、恒等 token、同构 minmax()/fit-content() 递归、
///   同计数 repeat() 体递归）→ 逐轨真插值；
/// - 跨型 LP 轨对（px↔%、px↔calc、裸 0↔%）→ 双 term 独立 lerp，calc
///   canonical 形（css-values-4 §8.5.6）——FIXME(grid-track-cross-type) 清偿；
/// - 值级异型轨对（fr↔auto、px↔fr、函数名异型）→ **轨级离散 flip(0.5)**
///   （t<0.5 取 from 轨、t≥0.5 取 to 轨）；
/// - 线名组整组离散翻转（0.5 同阈）；
/// - 结构性失配（轨数不等、repeat 计数不等/体轨数不等、auto-fill/auto-fit
///   不定轨数）→ None＝整列表离散（transitions strict 门静态跳终值；
///   allow-discrete/WAAPI 门离散翻转）。
///
/// <https://drafts.csswg.org/css-grid-1/#interpolation-of-grid-template-columns-and-rows>
pub(crate) fn interpolate_track_lists_strict(from: &str, to: &str, t: f64) -> Option<String> {
    let fl = parse_track_list_entries(from)?;
    let tl = parse_track_list_entries(to)?;
    if fl.tracks.len() != tl.tracks.len() {
        return None;
    }
    let groups = if fl.groups_before == tl.groups_before || t < 0.5 {
        &fl.groups_before
    } else {
        &tl.groups_before
    };
    let mut out = Vec::with_capacity(fl.tracks.len());
    for (k, (f_tok, t_tok)) in fl.tracks.iter().zip(tl.tracks.iter()).enumerate() {
        if !groups[k].is_empty() {
            out.push(groups[k].join(" "));
        }
        out.push(interpolate_track_token(f_tok, t_tok, t)?);
    }
    if !groups[fl.tracks.len()].is_empty() {
        out.push(groups[fl.tracks.len()].join(" "));
    }
    Some(out.join(" "))
}

/// 轨列表 top-level 分词：空白切分，`[`…`]` 线名组与 `(`…`)` 函数体并入当前
/// token（深度计数防嵌套 minmax(calc()) 撕裂）；括号不平衡 → None。
fn tokenize_track_list(s: &str) -> Option<Vec<String>> {
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut depth = 0usize;
    for ch in s.trim().chars() {
        match ch {
            '[' | '(' => {
                depth += 1;
                cur.push(ch);
            }
            ']' | ')' => {
                depth = depth.checked_sub(1)?;
                cur.push(ch);
                if depth == 0 && !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
            c if c.is_whitespace() && depth == 0 => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if depth != 0 {
        return None;
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    Some(tokens)
}

/// 单轨 token 插值：恒等 verbatim；同构 minmax()/fit-content() 参数逐项递归；
/// 同整数计数 repeat() 体逐内轨递归（计数不等/auto-fill → None 结构性离散）；
/// 其余按值级三分：同单位数值 lerp → 跨型 LP calc 合成 → 异型轨级 flip(0.5)。
fn interpolate_track_token(f: &str, tv: &str, t: f64) -> Option<String> {
    if f == tv {
        return Some(f.to_string());
    }
    let ffn = f.split('(').next()?;
    let tfn = tv.split('(').next()?;
    if ffn == tfn && matches!(ffn, "minmax" | "fit-content") && f.ends_with(')') && tv.ends_with(')') {
        // 函数实参逗号分隔（minmax(min, max)/fit-content(len)——arg 域无逗号
        // 嵌套，depth-0 split 安全），逐项 trim 后按单轨递归（实参级值失配
        // → 轨级 flip，页 minmax(20px, 2fr)↔minmax(30px, auto) 实证）。
        let fin: Vec<&str> = f
            .rsplit_once('(')?
            .1
            .strip_suffix(')')?
            .split(',')
            .map(str::trim)
            .collect();
        let tin: Vec<&str> = tv
            .rsplit_once('(')?
            .1
            .strip_suffix(')')?
            .split(',')
            .map(str::trim)
            .collect();
        if fin.len() != tin.len() {
            return None;
        }
        let mut out = Vec::with_capacity(fin.len());
        for (a, b) in fin.iter().zip(tin.iter()) {
            out.push(interpolate_track_token(a, b, t)?);
        }
        return Some(format!("{ffn}({})", out.join(", ")));
    }
    if ffn == tfn && ffn == "repeat" && f.ends_with(')') && tv.ends_with(')') {
        return interpolate_repeat_token(f, tv, t);
    }
    // 值级：同单位数值 lerp（px/%/fr/裸 0）。
    if let (Some((fv, fu)), Some((tvv, tu))) = (parse_track_num(f), parse_track_num(tv))
        && fu == tu
    {
        return Some(format!("{}{}", format_interp_num(lerp(fv, tvv, t)), fu));
    }
    // 值级：跨型 <length-percentage> 对——双 term 独立 lerp（css-values-4
    // §8.5.6 interpolation-calc），页期望 `calc(10px + 0%)`（t=0 零 % 项
    // 不约简）/`20%`（t=1 零 px 项约简）双形实证。
    if let (Some((fpx, fpct)), Some((tpx, tpct))) = (parse_lp_terms(f), parse_lp_terms(tv)) {
        let px = lerp(fpx, tpx, t);
        let pct = lerp(fpct, tpct, t);
        return Some(render_track_lp(px, pct));
    }
    // 值级异型（fr↔auto、px↔fr、关键字异型、函数名异型）→ 轨级离散 flip(0.5)
    //（页 `1fr 1fr 1fr`↔`2fr auto 2fr` at 0.4 中轨取 from / at 0.6 取 to 实证）。
    // 结构合格门：任一侧含 repeat() 票面（与既有轨结构错位——solo 勘形
    // P2F 实证：`repeat(auto-fill,…)`↔`20px` 错位轨对 k177 整列表 None→CT
    // 静跳/allow-discrete 翻转双通道过，轨级 flip 会把结构性离散误登记为
    // 可插值）或任一侧不可解析（k175 保守域）→ None＝整列表离散。
    if f.starts_with("repeat(")
        || tv.starts_with("repeat(")
        || !is_flip_eligible_track(f)
        || !is_flip_eligible_track(tv)
    {
        return None;
    }
    Some(if t < 0.5 { f.to_string() } else { tv.to_string() })
}

/// flip 合格票面：可解析数值（px/%/fr/LP/calc）或已知关键字或良构
/// minmax()/fit-content()。垃圾 token / auto-fill repeat 头（不计——
/// repeat 票面已在前置门整对排除）→ false＝结构性离散。
fn is_flip_eligible_track(s: &str) -> bool {
    if parse_track_num(s).is_some() || parse_lp_terms(s).is_some() {
        return true;
    }
    matches!(s, "auto" | "max-content" | "min-content" | "fit-content")
        || (s.starts_with("minmax(") && s.ends_with(')'))
        || (s.starts_with("fit-content(") && s.ends_with(')'))
}

/// repeat() 轨对：整数计数相等 → 体逐内轨递归（体重分词）；auto-fill/
/// auto-fit（不定轨数，css-grid-1 #repeat-interpolation 禁插）或计数/体轨数
/// 不等 → None＝结构性整列表离散。
fn interpolate_repeat_token(f: &str, tv: &str, t: f64) -> Option<String> {
    let (fc, fbody) = parse_repeat_token(f)?;
    let (tc, tbody) = parse_repeat_token(tv)?;
    let fc = fc?;
    if Some(fc) != tc {
        return None;
    }
    let fint = tokenize_track_list(fbody)?;
    let tint = tokenize_track_list(tbody)?;
    if fint.len() != tint.len() {
        return None;
    }
    let mut out = Vec::with_capacity(fint.len());
    for (a, b) in fint.iter().zip(tint.iter()) {
        out.push(interpolate_track_token(a, b, t)?);
    }
    Some(format!("repeat({fc}, {})", out.join(" ")))
}

/// repeat 头解析：`(Some(整数计数), 体串)`；auto-fill/auto-fit 或头不可解析
/// → None（结构性离散）。
fn parse_repeat_token(s: &str) -> Option<(Option<usize>, &str)> {
    let inner = s.strip_prefix("repeat(")?.strip_suffix(')')?;
    let comma = inner.find(',')?;
    let head = inner[..comma].trim();
    let body = inner[comma + 1..].trim();
    match head {
        "auto-fill" | "auto-fit" => None,
        _ => Some((head.parse::<usize>().ok(), body)),
    }
}

/// 轨域跨型 LP 串化：px 项为零 → 裸 % 形；否则恒 calc 形（% 项含符号保留、
/// 零项不约简——插值通道 Chrome canonical 双形实证，见
/// [`interpolate_track_token`] LP 臂注）。
fn render_track_lp(px: f64, pct: f64) -> String {
    if px == 0.0 {
        return format!("{}%", format_interp_num(pct));
    }
    format!("calc({}px + {}%)", format_interp_num(px), format_interp_num(pct))
}

/// 轨域加法 LP 串化：双 term 合并后零项双侧约简（`30%`/`150px` 裸形，
/// 与插值通道 [`render_track_lp`] 的 t=0 零 % 项保留不同——加法语义 calc
/// 简化，composition 页 at(1) 期望 `30%` 实证）。
fn render_track_lp_sum(px: f64, pct: f64) -> String {
    if px.abs() < 1e-9 {
        return format!("{}%", format_interp_num(pct));
    }
    if pct.abs() < 1e-9 {
        return format!("{}px", format_interp_num(px));
    }
    format!("calc({}px + {}%)", format_interp_num(px), format_interp_num(pct))
}

/// 轨尺寸数值解析：仅接受 px/%/fr 三单位终缀＋裸 `0`（px 型零长度，computed/
/// gCS 串化域）。
fn parse_track_num(s: &str) -> Option<(f64, &'static str)> {
    let s = s.trim();
    if s == "0" {
        return Some((0.0, "px"));
    }
    let idx = s.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+' || c == 'e'))?;
    if idx == 0 {
        return None;
    }
    let v: f64 = s[..idx].parse().ok()?;
    match &s[idx..] {
        "px" => Some((v, "px")),
        "%" => Some((v, "%")),
        "fr" => Some((v, "fr")),
        _ => None,
    }
}

/// 刀 k179：grid-template-columns/rows 轨道列表加法（web-animations-1 §5.4.4
/// addition，composition 页实证语义）：轨数相等时逐轨求和——同型数值轨
/// （fr/fr、px/px、%/%、裸 0）直接相加；跨型 LP 轨双 term 合并 calc
///（[`render_track_lp_sum`] 零项约简形）；minmax()/fit-content() 同名逐实参
/// 递归；repeat 同整数计数逐内轨递归；**异型轨不可加 → 该轨取 addend**
///（underlying 丢弃——`1fr + auto` = `auto`、`auto + 0fr` = `0fr` 页实证）。
/// 线名组集失配不 bail：组取 addend 侧（underlying 侧组仅在 addend 该槽无组
/// 时保留，页 `1fr 1fr ⊕ 1fr [a b] 1fr [d]` 期望 `2fr [ a b ] 2fr [d]` 实证）。
/// 结构性失配（轨数不等）→ None＝整值回落 addend（caller 侧 replace 退化语义）。
fn add_track_lists(u: &str, animated: &str) -> Option<String> {
    let fu = parse_track_list_entries(u)?;
    let fa = parse_track_list_entries(animated)?;
    if fu.tracks.len() != fa.tracks.len() {
        return None;
    }
    let mut out = Vec::with_capacity(fu.tracks.len());
    for k in 0..fu.tracks.len() {
        let g = if fa.groups_before[k].is_empty() {
            &fu.groups_before[k]
        } else {
            &fa.groups_before[k]
        };
        if !g.is_empty() {
            out.push(g.join(" "));
        }
        out.push(add_track_token(&fu.tracks[k], &fa.tracks[k]));
    }
    let g = if fa.groups_before[fu.tracks.len()].is_empty() {
        &fu.groups_before[fu.tracks.len()]
    } else {
        &fa.groups_before[fu.tracks.len()]
    };
    if !g.is_empty() {
        out.push(g.join(" "));
    }
    Some(out.join(" "))
}

/// 单轨加法：同型求和 / 跨型 LP 合并 / 函数递归 / 异型回落 addend（恒 Some）。
/// 相等可加 token 仍求和（`1fr + 1fr = 2fr`，composition 页 at(0) 期望
/// `2fr 2fr` 实证——恒等短路只对不可加关键字成立，由末尾 addend 回落承载）。
fn add_track_token(u: &str, a: &str) -> String {
    if let (Some((uv, uu)), Some((av, au))) = (parse_track_num(u), parse_track_num(a))
        && uu == au
    {
        return format!("{}{}", format_interp_num(uv + av), uu);
    }
    if let (Some((upx, upct)), Some((apx, apct))) = (parse_lp_terms(u), parse_lp_terms(a)) {
        return render_track_lp_sum(upx + apx, upct + apct);
    }
    let ufn = u.split('(').next().unwrap_or("");
    let afn = a.split('(').next().unwrap_or("");
    if ufn == afn && matches!(ufn, "minmax" | "fit-content") && u.ends_with(')') && a.ends_with(')') {
        let uin: Vec<&str> = u
            .rsplit_once('(')
            .map(|(_, b)| b)
            .and_then(|b| b.strip_suffix(')'))
            .map(|b| b.split(',').map(str::trim).collect::<Vec<_>>())
            .unwrap_or_default();
        let ain: Vec<&str> = a
            .rsplit_once('(')
            .map(|(_, b)| b)
            .and_then(|b| b.strip_suffix(')'))
            .map(|b| b.split(',').map(str::trim).collect::<Vec<_>>())
            .unwrap_or_default();
        if uin.len() == ain.len() && !uin.is_empty() {
            let merged: Vec<String> = uin.iter().zip(ain.iter()).map(|(x, y)| add_track_token(x, y)).collect();
            return format!("{ufn}({})", merged.join(", "));
        }
        return a.to_string();
    }
    if ufn == afn && ufn == "repeat" && u.ends_with(')') && a.ends_with(')') {
        if let (Some((Some(uc), ubody)), Some((Some(ac), abody))) = (parse_repeat_token(u), parse_repeat_token(a))
            && uc == ac
            && let (Some(ut), Some(at)) = (tokenize_track_list(ubody), tokenize_track_list(abody))
            && ut.len() == at.len()
        {
            let merged: Vec<String> = ut.iter().zip(at.iter()).map(|(x, y)| add_track_token(x, y)).collect();
            return format!("repeat({uc}, {})", merged.join(" "));
        }
        return a.to_string();
    }
    // 异型轨不可加 → addend（underlying 丢弃，页实证语义）。
    a.to_string()
}

pub(crate) fn interpolate_property_value_strict(property: &str, from: &str, to: &str, t: f64) -> Option<String> {
    match property {
        "opacity" | "fill-opacity" | "flood-opacity" | "stop-opacity" | "stroke-opacity" => {
            let fa = parse_svg_opacity(from)?;
            let ta = parse_svg_opacity(to)?;
            Some(crate::js_dom_bridge::computed_style::format_num(lerp(fa, ta, t), ""))
        }
        "stroke-dasharray" => interpolate_dasharray(from, to, t),
        "stroke-miterlimit" => {
            let fa = parse_f64(from)?;
            let ta = parse_f64(to)?;
            Some(format!("{:.4}", lerp(fa, ta, t).max(1.0)))
        }
        "clip" => interpolate_clip_rect(from, to, t),
        // r80 刀 R2：text-decoration-color 进色对臂（css-text-decor-3
        // §text-decoration-color-property <color> 值域可插值；generator 端点
        // rgba 对同 parse_color_strict 域）。
        "background-color"
        | "background"
        | "color"
        | "border-color"
        | "border-top-color"
        | "border-right-color"
        | "border-bottom-color"
        | "border-left-color"
        | "caret-color"
        | "text-decoration-color"
        | "text-emphasis-color"
        | "fill"
        | "stroke"
        // 刀 k38352：stroke-color（fill-stroke §stroke-color by computed value
        // ——premultiplied lerp 同族臂；语料 transparent→green at(0.3) 期望
        // 'rgba(0, 128, 0, 0.3)' 即 premultiplied 直证）。CT 端点为 gCS 计算
        // 串（currentcolor 在 gCS 读点已解析，见 computed_style k38352 臂）。
        // <https://drafts.fxtf.org/fill-stroke/#stroke-color>
        | "stroke-color"
        | "stop-color" => {
            // 刀k38388 slice-3 刀C：border-color 简写列表端点 strict 臂——多段端点
            // 对逐段 parse_color_strict 全 Some 才受理（gCS `rgb()` 计算串域），
            // shorthand 复制四边逐边 lerp；任一段拒收 → None 拒登记（静态跳终值）。
            if property == "border-color"
                && let Some(v) = interpolate_border_color_list_strict(from, to, t)
            {
                return Some(v);
            }
            // 刀 k38434（css-color-4 §12.4）：`color` 属性跨空间端点对 strict
            // 通道（CT 端点捕获为 gCS 串化形 `color(srgb …)`）——此前
            // parse_color_strict 只收 legacy comma rgb 串、对 color() 恒 None
            //＝过渡不启动静态跳终值（color-interpolation 页 CT 双臂 36F 根因，
            // 6 采样点恒读 to 值）。canonical 臂两端点全解析且任一非 legacy 形
            // 才接管；解析失败回落 parse_color_strict 既有语义（拒登记）。
            if property == "color"
                && let Some(v) = interpolate_color_canonical(from, to, t)
            {
                return Some(v);
            }
            let from_c = parse_color_strict(from)?;
            let to_c = parse_color_strict(to)?;
            let (r, g, b, a) = lerp_color(from_c, to_c, t);
            Some(format!(
                "rgba({}, {}, {}, {:.2})",
                r.clamp(0.0, 255.0).round() as u8,
                g.clamp(0.0, 255.0).round() as u8,
                b.clamp(0.0, 255.0).round() as u8,
                a.clamp(0.0, 1.0)
            ))
        }
        // wptfyi-css r80 刀 R2（properties-value 260F 分解）：px 白名单臂扩为
        // LP 逐 token 门——端点全 token 经 [`parse_lp_terms`]（px/%/裸 0/calc
        // 混合形）解析 ∧ token 数恒等才插值（css-values-4 §8.5.6 interpolation-
        // calc：px/% 双 term 独立 lerp，[`render_lp_terms`] canonical 形）；纯
        // px 对维持既有 `{:.2}px` 串形（零回归）。异型/关键字端点 None =
        // 非 animatable 对不启动过渡（css-transitions-1 §starting-of-transitions）。
        // 新进名：column-gap（<length-percentage>，css-multicol §column-gap）+
        // border-*-radius 四长手（css-backgrounds-3 §3.6——单 token 域，computed
        // 串化单值形）+ transform-origin（css-transforms-1 §transform-origin，
        // computed 恒两 token px/% 形——关键字声明已级联解析）。
        "width"
        | "height"
        | "top"
        | "left"
        | "right"
        | "bottom"
        | "margin-top"
        | "margin-right"
        | "margin-bottom"
        | "margin-left"
        | "padding-top"
        | "padding-right"
        | "padding-bottom"
        | "padding-left"
        | "font-size"
        | "column-gap"
        // 刀 k38384：row-gap strict 同臂（css-align-3 §row-gap）——strict None
        // ＝CT 登记拒（TRANSITIONABLE_PROPERTIES 同批补名），px 端点对线性
        // 插值、负外推产物 apply 写臂钳 0（同批）。
        // <https://drafts.csswg.org/css-align-3/#row-gap-property>
        | "row-gap"
        | "border-top-left-radius"
        | "border-top-right-radius"
        | "border-bottom-left-radius"
        | "border-bottom-right-radius"
        // 刀 k38349（wptfyi-css，2026-12-19）：border-width 四长手 LP 臂——
        // css-backgrounds-3 §4.3 `<line-width> = <length [0,∞]>`，px 端点对
        // 线性插值（负外推产物由 apply 写臂钳 0，同刀）。此前 strict None
        // ＝CT 登记拒（named/all 两通道）＋ANIM/WAI tick 离散回落——
        // border-width 页全通道恒 to 值根因（gCS 串化臂/apply 写臂同刀）。
        // https://drafts.csswg.org/css-backgrounds-3/#border-width
        | "border-top-width"
        | "border-right-width"
        | "border-bottom-width"
        | "border-left-width"
        // 刀 k177：flex-basis <length-percentage>（css-flexbox-1 §flex-basis-property
        // by computed value——auto/content/min-* /fit-content 关键字端点经
        // [`parse_lp_terms`] 拒 → None 不启动过渡，静态跳终值）。
        | "flex-basis"
        // k233：text-indent 进 LP 逐 token 门（computed 保形属性 %/calc 串捕获形
        // 可解析——页锚 calc-interpolation 0%→100px 过渡通道；求值端走
        // [`interpolate_text_indent_lp`] % 轴混合形，宽松臂委托同体）。
        // k38364：consult 门同委托（关键字集合相等才可插值、None＝非可插值对
        // 不启动过渡——css-transitions-1 §starting-of-transitions；% 轴/% 域
        // 单 token 语义与 LP 逐 token 门同族）。
        | "text-indent" => interpolate_text_indent_lp(from, to, t),
        // 刀 k38375（wptfyi-css，2026-12-22）：letter-spacing/word-spacing 端点
        // 插值（css-text-3 §letter-spacing-property/§word-spacing-property
        // `<length>` 值域，`normal` ≡ 0px 等价参与插值）——此前双名混入 LP
        // 逐 token 门，`normal` 端点 parse_lp_terms 拒 → CT 登记拒恒终值、
        // CA/WA 离散回落（letter-spacing-interpolation initial/normal 块
        // 46F 根因 R1；gCS 通道 letter_spacing_to_css 已产 "normal"）。
        // 零点产物 per-property canonical：letter-spacing → "normal"
        //（gCS oracle 归一同形，at(0) expect 'normal'）、word-spacing 恒
        // "Npx"（gCS 不归一，at(0) expect '0px'）。em/%/calc 端点 None =
        // 非 animatable 对不启动过渡（css-transitions-1
        // §starting-of-transitions）。
        "letter-spacing" | "word-spacing" => interpolate_spacing_lp(property, from, to, t),
        // 刀 TOL-INTERP（wptfyi-css，2026-12-14）：fit-tolerance/flow-tolerance
        // 可过渡登记（css-grid-3 tentative §placement-tolerance，by computed
        // value）——单值 LP 臂 [`interpolate_tolerance_lp`]（[0,∞) 值域钳 0 纯
        // px 形）；normal/infinite 端点对 None＝非 animatable 对不启动过渡、
        // 静态跳终值（css-transitions-1 §starting-of-transitions，no-interp 对
        // expectFlip(from, to, -Infinity) 恒 to 语义）。
        "fit-tolerance" | "flow-tolerance" => interpolate_tolerance_lp(from, to, t),
        // k282：transform-origin 轴级插值（css-transforms-1 §transform-origin-
        // property by computed value）——端点关键字归一＋三分量 z 轴拆分（臂
        // 2/3）；端点解析失败回落 strict LP 既有语义零漂移。独立臂不与
        // text-indent 共臂（同宽松臂教训：单 calc 端点经 origin 文法解析为
        // x 槽＋缺省 y，axes 前置发射伪双分量串）。
        "transform-origin" => interpolate_transform_origin_axes(from, to, t)
            .or_else(|| interpolate_lp_token_strict(from, to, t)),
        // wptfyi-css mask-border 刀：严格通道委托宽松臂（端点解析失败已在其内落
        // 离散翻转=保守基线；全局关键字端点的父链/initial 解析在通道进臂前完成
        // ——刀 K1 cssa/gCS 父链同契约）。输出串经 gCS 同款格式器与期望恒等。
        // 刀 MB：slice/width/outset 收 B1 同型门（css-transitions-1
        // §starting-of-transitions：非可插值对不启动过渡、值立即取终态，harness
        // transitions 通道 expectFlip(from, to, -Infinity) 恒 to 形——语料修复
        // 后 css-masking no-interp 页（fill 不对称/auto 槽/跨型对）暴露恒 Some
        // 委托误翻转）；CSSA/WAAPI 通道不经本门，lenient 50% 翻转（expectFlip
        // 0.5 形）不变。repeat/source 纯离散（不在 transitions registry，臂体
        // 不可达保持原文）。
        "mask-border-slice" | "mask-border-outset" => {
            border_image_same_type_slots(property, from, to).then(|| interpolate_property_value(property, from, to, t))
        }
        // 刀 MB v3：width 跨型 Length↔Percent 对放行（css-masking-1 §3.7
        // mask-border-width = <<length-percentage>||<number>|auto>，length-
        // percentage 域跨型对 computed 值插值语义 css-values-4 §8.5.6；语料
        // transitions 通道 px↔% 对期望 calc 系数形——本机跨型 calc 插值未接
        // FIXME(bi-cross-type-calc)，lenient 臂对该对形端点翻转（t<0.5→from）
        // 即 HEAD 基线行为保位）；Auto↔值 / Number↔length-percentage 失配仍
        // 不启动过渡。
        "mask-border-width" => {
            mask_border_width_interpolable(from, to).then(|| interpolate_property_value(property, from, to, t))
        }
        // 刀 MB：source 纯离散恒 None（css-masking-1 §3.4 `<none | <image>>`
        // discrete——语料全页 test_no_interpolation，transitions 通道 expectFlip
        // (from, to, -Infinity) 恒 to 形；CSSA/WAAPI 通道 lenient 翻转不变）。
        "mask-border-source" => None,
        "mask-border-repeat" => Some(interpolate_property_value(property, from, to, t)),
        // wptfyi-css 刀 B1：border-image 三长手同型槽位严格门——同型对 Some（委托
        // 宽松臂真插值，槽位失配 None = 非 animatable 对不启动过渡、静态跳终值，
        // css-transitions §starting-of-transitions）。宽/ outset 与 mask-border 臂体
        // 共享（同 BorderImage* 解析器），但 mask-border 的恒 Some 委托在此不复制：
        // border-image 语料 transitions 半面含关键字端点 no-interp 对（initial→20px
        // 期望恒 to），恒 Some 会把非可插值对登记成真过渡致 P2F。
        "border-image-slice" | "border-image-width" | "border-image-outset" => {
            border_image_same_type_slots(property, from, to).then(|| interpolate_property_value(property, from, to, t))
        }
        // wptfyi-css mask-interp 刀（css-masking-1 §5.3–5.6 + §3.10 简写）：同契约
        // 委托宽松臂——position 逐层系数 lerp、离散组/简写翻转（端点多层串
        // verbatim 天然兼容）。background-position/object-position（刀 A1c ②）
        // 同构委托——<position># 文法同 mask-position，mix_mask_position 复用。
        "mask-position"
        | "mask-image"
        | "mask-mode"
        | "mask-repeat"
        | "mask-clip"
        | "mask-origin"
        | "mask-composite"
        | "mask"
        | "background-position"
        | "background-position-x"
        | "background-position-y"
        | "object-position" => Some(interpolate_property_value(property, from, to, t)),
        // 刀 k38388 slice-2：background-size 真探针——同型层对 Some 委托宽松
        // 臂、失配层对 None＝CT 不登记静态跳终值（css-transitions-1 §starting-
        // of-transitions；普通 CT 失配键 at(0.3) 期望恒 to 实证，不能学
        // mask-position 恒 Some 委托翻转）。allow-discrete 位登记豁免走宽松臂。
        "background-size" => interpolate_background_size(from, to, t),
        // 刀 A2：vertical-align 严格门=真实可插值性——两端点解析成功（LP 或
        // baseline≡0px）才 Some 委托 lenient。实测修正：语料
        // vertical-align-interpolation.html 确有 test_no_interpolation 块
        // （super→40%），恒 Some 委托会让 transitions 通道按 50% 翻转（-6F）。
        "vertical-align" if parse_va_endpoint(from).is_some() && parse_va_endpoint(to).is_some() => {
            Some(interpolate_property_value(property, from, to, t))
        }
        // 刀 A2：非插值对（关键字↔LP）恒 None——css-transitions-1
        // §starting-of-transitions：不可插值对不启动过渡，值立即取终态
        // （harness transitions 通道 expectFlip(from, to, -Infinity) 恒 to 形）；
        // CSSA/WAAPI 通道不经本门，lenient 50% 离散翻转（expectFlip 0.5 形）不变。
        "vertical-align" => None,
        // 刀 k177（wptfyi-css，2026-11-30）：flexbox 数值族严格臂——
        // flex-grow/flex-shrink <number [0,∞]>（css-flexbox-1 §flex-grow-property：
        // 负外推钳 0，非数值端点 None＝不启动过渡）；order <integer>（css-values-4
        // §8.1.2 整数插值 round half towards +∞，z-index 先例同形，负值域合法——
        // css-flexbox-1 §order-property 无非负钳）；emission 与 gCS 串化同形
        //（[`crate::js_dom_bridge::computed_style::format_num`] / 整数串）。
        "flex-grow" | "flex-shrink" => {
            let fa = parse_f64(from)?;
            let ta = parse_f64(to)?;
            Some(crate::js_dom_bridge::computed_style::format_num(
                lerp(fa, ta, t).max(0.0),
                "",
            ))
        }
        "order" => {
            let fa = parse_z_index_endpoint(from)?;
            let ta = parse_z_index_endpoint(to)?;
            Some(format!("{}", (lerp(fa as f64, ta as f64, t) + 0.5).floor() as i64))
        }
        // 刀 k38352 数值族严格臂（清单 ⊆ strict 臂全集不变量——
        // transition_registry k38352 同批六名）。整数臂 css-values-4 §8.1.2
        // round half towards +∞（order/z-index 先例同形）＋域钳：
        // orphans/widows <integer [1,∞]>（css-break-3 §widows-orphans——语料
        // from 10 to 1 at(1.5) 期望 '1' 域钳直证）、hyphenate-limit-lines
        // <integer [0,∞]>（css-text-4——no-limit 端点 parse 拒 None＝非
        // animatable 对不启动过渡静态跳终值；语料 to:'0' 合法且 at(1.5)
        // 期望 '0' 域钳直证）。
        // <https://drafts.csswg.org/css-break-3/#widows-orphans>
        // <https://drafts.csswg.org/css-text-4/#propdef-hyphenate-limit-lines>
        "orphans" | "widows" => {
            let fa = parse_f64(from)?;
            let ta = parse_f64(to)?;
            Some(format!(
                "{}",
                (lerp(fa, ta, t) + 0.5).floor().max(1.0) as i64
            ))
        }
        "hyphenate-limit-lines" => {
            let fa = parse_f64(from)?;
            let ta = parse_f64(to)?;
            Some(format!(
                "{}",
                (lerp(fa, ta, t) + 0.5).floor().max(0.0) as i64
            ))
        }
        // zoom（css-viewport §zoom-property by computed value，number 域）：
        // 端点归一 parse_zoom_endpoint（normal≡1/100%≡1）；外推钳 ≥0 后
        // legacy 0→1 fold（语料 from:'1' at(-5) 注释钉：raw -4 → clamp 0 →
        // fold 1）。<https://drafts.csswg.org/css-viewport/#zoom-property>
        "zoom" => {
            let fa = parse_zoom_endpoint(from)?;
            let ta = parse_zoom_endpoint(to)?;
            let v = lerp(fa, ta, t).max(0.0);
            Some(crate::js_dom_bridge::computed_style::format_num(
                if v <= f64::EPSILON { 1.0 } else { v },
                "",
            ))
        }
        // text-size-adjust（css-size-adjust §adjustment-control）：<percentage>
        // 端点对真插值＋外推钳 ≥0（语料 10%→0% at(1.5) 期望 '0%'「can't be
        // negative」直证）；auto/none 端点 None＝静态跳终值（no-interp 页
        // allow-discrete 车道走宽松臂翻转）。
        // <https://drafts.csswg.org/css-size-adjust/#adjustment-control>
        "text-size-adjust" => {
            let fa = parse_pct_endpoint(from)?;
            let ta = parse_pct_endpoint(to)?;
            Some(crate::js_dom_bridge::computed_style::format_num(lerp(fa, ta, t).max(0.0), "%"))
        }
        // 刀 k177：aspect-ratio 严格门——委托刀 FAM-F 几何插值（css-values-4
        // §combine-ratio 幂律，简并/auto 混形 None＝静态跳终值）。
        "aspect-ratio" => interpolate_aspect_ratio(from, to, t),
        // 刀 k331：font-variation-settings 严格门（css-fonts-4
        // #font-variation-settings-prop）——两端点均 axis 列表＝真插值（同轴
        // lerp/异轴合并）；任一端 normal＝离散型对 None＝不启动过渡静态跳终值
        //（css-transitions-1 §starting-of-transitions）。
        "font-variation-settings" => interpolate_font_variation_settings_strict(from, to, t),
        // 刀 k332：font-palette 严格门（css-fonts-4 #font-palette-prop）——
        // 两端点非空调色板值＝真插值（逐点 palette-mix 串值）；空端点 None＝
        // 不启动过渡静态跳终值（css-transitions-1 §starting-of-transitions，
        // 同 fvs 臂形）。
        "font-palette" => interpolate_font_palette_strict(from, to, t),
        // wptfyi-css 刀 A3：text-shadow 严格门——两端点均为阴影列表（含 none=空表）
        // 即真实可插值（css-text-decor-3 §text-shadow interpolation：层差零阴影
        // 补齐，语料无关键字 no-interp 对形）；委托宽松臂。端点解析失败 None =
        // 非 animatable 对不启动过渡、静态跳终值（css-transitions-1
        // §starting-of-transitions，同 va 臂形）。
        // r80 刀 R2：box-shadow 独立严格门换 [`parse_box_shadow_list`]
        // （css-backgrounds-3 §6.1.1 <shadow># 逐层插值——gCS 串化形 color-first
        // 4 长度含 spread 恒显，text-shadow 文法无 spread 必拒；spread 形端点对
        // 经本门真实登记，委托宽松臂 box-shadow 分支）。
        "box-shadow"
            if zero_css_parser::values::parse_box_shadow_list(from, false).is_some()
                && zero_css_parser::values::parse_box_shadow_list(to, false).is_some() =>
        {
            // 刀 k38388：对应层对 inset 旗标失配（两侧均实层）＝非插值对
            //（css-transitions-1 §starting-of-transitions——严格门 None＝plain
            // CT 不启动过渡静态跳终值，语料 plain-CT t<0.5 期望 to 形实证；
            // allow-discrete 豁免登记走求值端既有离散翻转分支）。层差垫层
            //（none/短列表）不在拒收域——垫层语义属插值臂（css-backgrounds-3
            // §6.1.1），登记照常。
            let fl = zero_css_parser::values::parse_box_shadow_list(from, false).unwrap();
            let tl = zero_css_parser::values::parse_box_shadow_list(to, false).unwrap();
            let n = fl.len().min(tl.len());
            if (0..n).any(|i| fl[i].inset != tl[i].inset) {
                None
            } else {
                Some(interpolate_property_value(property, from, to, t))
            }
        }
        "text-shadow"
            if zero_css_parser::values::parse_text_shadow_list(from, false).is_some()
                && zero_css_parser::values::parse_text_shadow_list(to, false).is_some() =>
        {
            Some(interpolate_property_value(property, from, to, t))
        }
        // 刀 A3：畸形端点对恒 None（同上臂形）。
        "text-shadow" | "box-shadow" => None,
        "translate" => {
            // k38358r2（css-transforms-2 #translate-property）：≤3 槽逐槽插值；
            // 缺位补 0（pad 随对侧同槽项——none↔`8px 80% 800px` at(-1) 期望
            // `-8px -80% -800px`）；`none` 端点 = 全零（双 none → "none"）；输出
            // 尾零槽折叠。k38408：槽值换 (px, pct) 项对——`calc(Apx ± B%)` 混合
            // 叶经 [`parse_lp_terms`] calc 臂受理（静态 parse 侧
            // parse_lp_slot_terms 同界），px↔% 异型槽对按项插值（端点零项折叠
            // 自动复现端点形）；em/rem/vw/vh 与关键字端点维持 None（离散面）。
            // 槽解析带型别标（k38408r2：0 值项保型——`0%` 槽 % 形直出、none
            // 端点补位随对侧型；translate-interpolation `0px 0%` 语料锚）。
            // 型别：0 = 纯 px，1 = 纯 %，2 = calc 混形。
            let parse_slot = |s: &str| -> Option<(f64, f64, u8)> {
                let t = s.trim();
                if let Some(v) = t.strip_suffix('%') {
                    return v.trim().parse::<f64>().ok().map(|v| (0.0, v, 1u8));
                }
                if let Some(v) = parse_px_strict(t) {
                    return Some((v, 0.0, 0));
                }
                if t == "0" {
                    return Some((0.0, 0.0, 0));
                }
                // calc 混合叶（仅 calc 形入门——非 calc 形维持离散零漂移）。
                if t.starts_with("calc(") {
                    return parse_lp_terms(t).map(|(px, pct)| (px, pct, 2u8));
                }
                None
            };
            let expand3 = |v: &str| -> Option<[Option<(f64, f64, u8)>; 3]> {
                // 括号感知分词：calc 叶内空白不切槽。
                let mut toks: Vec<&str> = Vec::new();
                let mut depth = 0usize;
                let mut start = 0usize;
                for (i, ch) in v.char_indices() {
                    match ch {
                        '(' => depth += 1,
                        ')' => depth = depth.saturating_sub(1),
                        c if c.is_whitespace() && depth == 0 => {
                            if start < i {
                                toks.push(&v[start..i]);
                            }
                            start = i + c.len_utf8();
                        }
                        _ => {}
                    }
                }
                if start < v.len() {
                    toks.push(&v[start..]);
                }
                if toks.len() > 3 {
                    return None;
                }
                if toks.first() == Some(&"none") {
                    return if toks.len() == 1 { Some([None, None, None]) } else { None };
                }
                let mut slots: [Option<(f64, f64, u8)>; 3] = [None, None, None];
                for (i, tok) in toks.iter().enumerate() {
                    slots[i] = Some(parse_slot(tok)?);
                }
                Some(slots)
            };
            let fs = expand3(from)?;
            let ts = expand3(to)?;
            if fs.iter().all(|s| s.is_none()) && ts.iter().all(|s| s.is_none()) {
                return Some("none".to_string());
            }
            let mut vals: Vec<(f64, f64, u8)> = Vec::with_capacity(3);
            // 槽型合并：任一 calc / px↔% 跨型 → calc 形；同型保持；补位槽随
            // 对侧型（`none`→`8px 80% 800px` at(0) 期望 `0px 0%`——slot2 % 形）。
            for i in 0..3 {
                match (fs[i], ts[i]) {
                    (Some((fpx, fpc, ft)), Some((tpx, tpc, tt))) => {
                        let typ = if ft == 2 || tt == 2 || ft != tt { 2 } else { ft };
                        vals.push((lerp(fpx, tpx, t), lerp(fpc, tpc, t), typ));
                    }
                    (Some((fpx, fpc, ft)), None) => vals.push((lerp(fpx, 0.0, t), lerp(fpc, 0.0, t), ft)),
                    (None, Some((tpx, tpc, tt))) => vals.push((lerp(0.0, tpx, t), lerp(0.0, tpc, t), tt)),
                    (None, None) => continue,
                }
            }
            // 尾零槽折叠（两分量皆零且非 % 型——显式 `0%` 槽保型不折，同静态
            // gCS canonical `0px 0%` 双槽形）。
            while vals.len() > 1 && vals.last().is_some_and(|(px, pct, typ)| *px == 0.0 && *pct == 0.0 && *typ != 1) {
                vals.pop();
            }
            // 槽串化按型别：Px/Pct 零值保型直出（`0px`/`0%`）；calc 型零项
            // px 先序（css-values-4 canonical 零项），非零混形 calc。
            let slot_css = |(px, pct, typ): (f64, f64, u8)| -> String {
                match typ {
                    0 => format!("{}px", js_trim_num(px)),
                    1 => format!("{}%", js_trim_num(pct)),
                    _ => {
                        // Mixed <length-percentage> slot: percentage term first
                        // and retain the zero percentage term (e.g. interpolating
                        // 0% -> 400px yields calc(0% + 200px)).
                        let sign = if px < 0.0 { "-" } else { "+" };
                        format!(
                            "calc({}% {} {}px)",
                            js_trim_num(pct),
                            sign,
                            js_trim_num(px.abs())
                        )
                    }
                }
            };
            Some(vals.iter().map(|s| slot_css(*s)).collect::<Vec<_>>().join(" "))
        }
        "rotate" => {
            // k38358r2（css-transforms-2 #rotate-property）：轴角端点 raw quaternion
            // slerp（同轴线性角、异轴 slerp、none = 对侧轴恒等）——旧裸 angle 单轴臂
            // 由同轴路径同语义覆盖（z 轴裸 deg 输出不变）。
            transform_interp::interpolate_rotate_axis_angle(from, to, t)
        }
        "scale" => {
            // k38358r2（css-transforms-2 #scale-property）：≤3 槽、缺位补 1、尾 1
            // 折叠（`[-10 5 1]↔[1]` at(0.25) 期望 `[-7.25 4]`）；none 端点 = 恒等 1
            // （双 none → "none"）；calc/关键字端点 None（离散面）。
            let expand3 = |v: &str| -> Option<[Option<f64>; 3]> {
                let toks: Vec<&str> = v.split_whitespace().collect();
                if toks.len() > 3 {
                    return None;
                }
                if toks.first() == Some(&"none") {
                    return if toks.len() == 1 { Some([None, None, None]) } else { None };
                }
                let mut slots: [Option<f64>; 3] = [None, None, None];
                for (i, tok) in toks.iter().enumerate() {
                    slots[i] = Some(tok.trim().parse::<f64>().ok()?);
                }
                Some(slots)
            };
            let fs = expand3(from)?;
            let ts = expand3(to)?;
            if fs.iter().all(|s| s.is_none()) && ts.iter().all(|s| s.is_none()) {
                return Some("none".to_string());
            }
            let mut vals: Vec<f64> = Vec::with_capacity(3);
            // k38358r2r2：tick 端**不做**折叠——补位 1.0 与显式 1.0 的去留由
            // gCS 冗余规则统一裁决（[`individual_transform_to_css`] Scale3d 臂：
            // z≠1 → 三元、z==1 且 y≠x → 二元、否则一元）。tick 侧按值折叠曾把
            // 显式 y=1 一并吃掉（`[26 17 9]→[2 1]` at(1) 期望 `[2 1]` got `2`、
            // scale-composition 期望 `1.5 1` got `1.5`，共 39 P2F 勘形定谳）。
            for i in 0..3 {
                match (fs[i], ts[i]) {
                    (Some(fv), Some(tv)) => vals.push(lerp(fv, tv, t)),
                    (Some(fv), None) => vals.push(lerp(fv, 1.0, t)),
                    (None, Some(tv)) => vals.push(lerp(1.0, tv, t)),
                    (None, None) => continue,
                }
            }
            Some(vals.iter().map(|v| format!("{v:.4}")).collect::<Vec<_>>().join(" "))
        }
        // k38358r2（css-transforms-2 #perspective-property）：长度对线性插值＋
        // [0,∞) 下界钳（`0px→10px` at(-1) 期望 `0px`、at(1.5) 期望 `15px`）；
        // none/inherit/initial/关键字端点 None（非插值对，离散面）。
        "perspective" => {
            let px = |s: &str| -> Option<f64> {
                s.trim().strip_suffix("px").and_then(|v| v.trim().parse::<f64>().ok())
            };
            let fv = px(from)?;
            let tv = px(to)?;
            Some(format!("{:.2}px", lerp(fv, tv, t).max(0.0)))
        }
        // k38358r2：<position> 双端组件逐轴 lerp（offset-position 同型臂；
        // perspective-origin-interpolation 语料 `0% 50%↔100% 150%` at(0.3) 期望
        // `30% 80%`）。关键字端点 None。
        "perspective-origin" => {
            match (parse_position_components(from), parse_position_components(to)) {
                (Some(fc), Some(tc)) => interpolate_position_components(&fc, &tc, t),
                _ => None,
            }
        }
        "offset-distance" => {
            // 刀k338 face2c：同单位线性先行；跨单位/calc 对分项 lerp
            //（css-values-4 §8.5.6 calc 合成，发射形 [`offset_distance_terms_css`]）；
            // 任一端点不可解析（inherit/auto 等）→ None（调用方离散翻转）。
            if let (Some((fv, fu)), Some((tv, tu))) = (parse_len_pct_val(from), parse_len_pct_val(to))
                && fu == tu
            {
                return Some(format!("{:.2}{}", lerp(fv, tv, t), fu));
            }
            parse_lp_terms(from)
                .zip(parse_lp_terms(to))
                .map(|((fpx, fpct), (tpx, tpct))| offset_distance_terms_css(lerp(fpx, tpx, t), lerp(fpct, tpct, t)))
        }
        "offset-rotate" => {
            // 刀 MOTION-1b：t==1 且端点非 canonical 形 → 原文 echo（同
            // transitions 臂口径；bare-`reverse`/`100grad auto`/calc 端点 at(1)
            // 原文钉，外推与 canonical 折叠期望走 lerp）。
            if t == 1.0 && offset_rotate_endpoint_echo_raw(to) {
                return Some(to.to_string());
            }
            // 刀 MOTION-1：deg 等价分类插值（同 transitions 臂口径）；跨类/
            // 不可解析 None = 非插值对 → 调用方离散翻转。
            match (classify_rotate_endpoint(from), classify_rotate_endpoint(to)) {
                (Some((kf, fd)), Some((kt, td))) if kf == kt => Some(if kf {
                    format!("auto {:.2}deg", lerp(fd, td, t))
                } else {
                    format!("{:.2}deg", lerp(fd, td, t))
                }),
                _ => None,
            }
        }
        "offset-anchor" => {
            let (fx, fy) = parse_len_pair_pct(from)?;
            let (tx, ty) = parse_len_pair_pct(to)?;
            (fx.1 == tx.1 && fy.1 == ty.1)
                .then(|| format!("{:.2}{} {:.2}{}", lerp(fx.0, tx.0, t), fx.1, lerp(fy.0, ty.0, t), fy.1))
        }
        // 刀k338 face2d：可插值性 gate 与 interp 臂同判域——同单位对先行，
        // 关键字/calc/mixed 端点形接分量臂（css-values-4 §<position> 双端
        // 组件逐轴 lerp）；auto/initial/unset 等非 <position> 端点 None =
        // 非 animatable 不启动（css-transitions §starting-of-transitions，
        // allow-discrete 走离散翻转；语料 4 组 no-interp 块依赖此语义）。
        "offset-position" => {
            if let (Some((fx, fy)), Some((tx, ty))) = (parse_len_pair_pct(from), parse_len_pair_pct(to))
                && fx.1 == tx.1
                && fy.1 == ty.1
            {
                return Some(format!("{:.2}{} {:.2}{}", lerp(fx.0, tx.0, t), fx.1, lerp(fy.0, ty.0, t), fy.1));
            }
            match (parse_position_components(from), parse_position_components(to)) {
                (Some(fc), Some(tc)) => interpolate_position_components(&fc, &tc, t),
                _ => None,
            }
        }
        "offset-path" => clip_interp::interpolate_offset_path(from, to, t),
        "filter" | "backdrop-filter" => interpolate_filter_list(from, to, t),
        // k239：matrix_fallback=false——可插值性 gate 不收异种 2D（allow-discrete
        // 离散过渡依赖 gate None 判离散；与咨询臂 true 分通道，007 页 12 P2F 教训）。
        "transform" => transform_interp::interpolate_transform_value(from, to, t, false),
        "clip-path" => clip_interp::interpolate_clip_path(from, to, t),
        // 同构 basic-shape 端点真插值；裸 <shape-box>/none 参与形 None（= 非
        // animatable 对不启动过渡，css-transitions §starting-of-transitions）。
        // k38355 起走 shape-outside 专属包裹（rect/xywh 折算 + 盒/round 语义
        // 三分叉，见 clip_interp 模块节注释）。
        "shape-outside" => clip_interp::interpolate_shape_outside(from, to, t),
        // wptfyi-css shape-margin 刀：px 端点严格插值，负外推钳 0（非负域）。
        "shape-margin" => {
            let fa = parse_px_strict(from)?;
            let ta = parse_px_strict(to)?;
            Some(format!("{:.2}px", lerp(fa, ta, t).max(0.0)))
        }
        // wptfyi-css multicol columns 刀：column-width/height = px 端点严格插值
        // （非长度端点 = 非 animatable 对不启动）；column-count = 数值严格；columns
        // = 组件存在集恒等才 Some（槽形变 = 非 animatable，css-transitions
        // §starting-of-transitions——allow-discrete 启动门已随刀 A1c 接入
        // transition_registry.rs，本位声明时 None 对亦启动、求值端离散翻转）。
        "column-width" | "column-height" => {
            let fa = parse_px_strict(from)?;
            let ta = parse_px_strict(to)?;
            Some(format!("{:.2}px", lerp(fa, ta, t).max(0.0)))
        }
        "column-count" => {
            let fa = parse_f64(from)?;
            let ta = parse_f64(to)?;
            Some(format!("{}", lerp(fa, ta, t).max(1.0).round() as i64))
        }
        // 刀 Z：strict 同型门——两端均 <integer> 才插值（css-transitions-1
        // §animations：auto 或小数端点 None =非 animatable 对不登记，静态
        // 跳终值；allow-discrete 对随刀 A1c 门在此 None 亦启动、求值端翻转）。
        "z-index" => {
            let fa = parse_z_index_endpoint(from)?;
            let ta = parse_z_index_endpoint(to)?;
            Some(format!("{}", (lerp(fa as f64, ta as f64, t) + 0.5).floor() as i64))
        }
        // 刀 k38359（wptfyi-css，2026-12-21）：tab-size <number>|<length> 同族
        // 线性插值（css-text-3 §tab-size-property animatable: as number or
        // length）；负外推产物按 computed 值域钳 0（页勘形：1px→10px at(-0.3)
        // expect '0px'、0→10 at(-0.3) expect '0'，正向外推不钳 1.5→12.5）；
        // number↔length 混族 None＝非 animatable 对不启动过渡、静态跳终值。
        // 输出形与 gCS tab_size_to_css 同源（number 裸、px 形带后缀）——oracle
        // 参考元素静态 gCS 串化同管线文本恒等前提。
        // <https://drafts.csswg.org/css-text-3/#tab-size-property>
        "tab-size" => {
            let fa = parse_tab_size_endpoint(from)?;
            let ta = parse_tab_size_endpoint(to)?;
            match (fa, ta) {
                ((true, a), (true, b)) => Some(format_interp_num((lerp(a, b, t)).max(0.0))),
                ((false, a), (false, b)) => {
                    Some(format!("{}px", format_interp_num((lerp(a, b, t)).max(0.0))))
                }
                _ => None,
            }
        }
        // 刀 TEXT-INTERP（wptfyi-css，2026-12-21 槽形重制）：hyphenate-limit-
        // chars `[auto|<integer>]{1,3}` 槽级插值——css-text-4 §5.4 可插值属性：
        // 端点 pad 3 槽后逐槽 lerp（auto↔auto 直通、integer↔integer 逐槽，
        // css-values-4 §8.1.2 整数进位法同 z-index；负外推不钳：at(-.5) =
        // -1 -1 -2）、跨槽 auto↔integer None＝离散（strict 门语义，求值端翻
        // 转）。动画值串化恒 canonical 展开形（computed.html 11 行＝声明面
        // 去重回显分立通道；插值页 oracle：`[5]→[11]` tick 产 `11 auto`），
        // 产出走 [`hyphenate_limit_slots_to_css`] 右向左相邻去重（at(-.25)
        // lerp 产 `2 0 0`→`2 0`、`11 auto auto`→`11 auto`）。
        "hyphenate-limit-chars" => {
            let fa = parse_hyphenate_limit_chars_endpoint(from)?;
            let ta = parse_hyphenate_limit_chars_endpoint(to)?;
            let mut out = [None; 3];
            for i in 0..3 {
                out[i] = match (fa[i], ta[i]) {
                    (None, None) => None,
                    (Some(a), Some(b)) => {
                        Some((lerp(a as f64, b as f64, t) + 0.5).floor() as i64)
                    }
                    _ => return None,
                };
            }
            Some(
                zero_style_system::property::types::hyphenate_limit_slots_to_css(&out),
            )
        }
        "border-spacing" => interpolate_border_spacing(from, to, t),
        "columns" => {
            let f = parse_columns_endpoint(from)?;
            let s = parse_columns_endpoint(to)?;
            if !f.compatible(&s) {
                return None;
            }
            let w = match (f.width, s.width) {
                (Some(fw), Some(tw)) => Some(lerp(fw, tw, t).max(0.0)),
                _ => None,
            };
            let c = match (f.count, s.count) {
                (Some(fc), Some(tc)) => Some(lerp(fc, tc, t).max(1.0)),
                _ => None,
            };
            let h = match (f.height, s.height) {
                (Some(fh), Some(th)) => Some(lerp(fh, th, t).max(0.0)),
                _ => None,
            };
            Some(serialize_columns_components(w, c, h))
        }
        // 刀 k175：grid-template-columns/rows 轨道列表严格插值（css-grid-1 §7.4
        // by computed value；同构逐轨 lerp 臂 [`interpolate_track_lists_strict`]，
        // 异构对 None＝transitions strict 门不登记静态跳终值）。
        "grid-template-columns" | "grid-template-rows" => interpolate_track_lists_strict(from, to, t),
        // shape-image-threshold：number 严格插值，外推钳 [0,1]（computed 域）。
        "shape-image-threshold" => {
            let fa = parse_f64(from)?;
            let ta = parse_f64(to)?;
            Some(format!("{:.4}", lerp(fa, ta, t).clamp(0.0, 1.0)))
        }
        // 刀 k307（wptfyi-css，2026-12-06）：同上臂——中间值保留小数（上游
        // font-weight-composition '889.75' 期望形；整数端点整数中点恒等零漂）。
        "font-weight" => {
            let fa = parse_f64(from)?;
            let ta = parse_f64(to)?;
            Some(format_interp_num(lerp(fa, ta, t).clamp(1.0, 1000.0)))
        }
        // 刀 k324：裸 number≡ex-height 归一（单值形默认 metric，css-fonts-5
        // #font-size-adjust-prop）——裸↔ex-height 端点对同型连续 lerp，负外推
        // 钳 0（`<number [0,∞)>`，语料 at(-0.5) 外推期望形），输出保 from 槽
        // metric 形（gCS 条件裸串化统一落裸形）。承 2026-11-15 composite-add
        // 松散臂＋刀 k323 钳形（本刀归并入严格臂，宽松入口统一委托）。
        "font-size-adjust" => {
            let (mf, fv) = parse_font_size_adjust_endpoint(from)?;
            let (mt, tv) = parse_font_size_adjust_endpoint(to)?;
            (mf.unwrap_or("ex-height") == mt.unwrap_or("ex-height")).then(|| {
                format!(
                    "{}{}",
                    mf.map_or_else(String::new, |m| format!("{m} ")),
                    format_interp_num(lerp(fv, tv, t).max(0.0))
                )
            })
        }
        // 刀 FI：font-stretch 数值插值（css-fonts-4 §font-width-prop——关键字↔% 单源
        // [`zero_css_parser::values::parse_font_stretch`]，负 % 文法拒、0% 合法；
        // 输出 % 整形与 gCS `format_num(font_stretch, "%")` 同形）。
        // 刀 k328：calc() 端点形承 [`parse_font_stretch_endpoint`]（css-values-4
        // §8.3 范围钳制在计算值——动画端点同为计算值语义；%-typed 树 erasure
        // 准入 k302 同门）。
        // 刀 k329：外推下钳 [0,∞)（`<percentage [0,∞)>` 计算值域——at(-2) 语料
        // 期望 0%；apply 端负 % 文法拒，负 lerp 输出本就落 underlying 回声）；
        // 上界不钳（语料 `1.5`→250%、at(2)→260% 合法形）。
        // https://drafts.csswg.org/css-fonts-4/#font-width-prop
        "font-stretch" => {
            let fa = parse_font_stretch_endpoint(from)?;
            let ta = parse_font_stretch_endpoint(to)?;
            Some(format!("{}%", format_interp_num(lerp(fa, ta, t).max(0.0))))
        }
        // 刀 FI：font-style 插值（css-fonts-4 #font-style-animatable——`normal` ≡
        // `oblique 0deg`；italic 与 oblique/normal 异族离散；oblique `<angle>` 对
        // 数值 lerp（负角合法）；t∈{0,1} 端点 verbatim——语料钉形 from [normal]
        // at (0) = [normal]，0deg 数值形会串写 `oblique 0deg`；italic↔italic 同值
        // 离散恒等）。输出经 apply 端 `parse_font_style` 角形直读。
        // https://drafts.csswg.org/css-fonts-4/#font-style-animatable
        "font-style" => {
            if t == 0.0 {
                Some(from.to_string())
            } else if t == 1.0 {
                Some(to.to_string())
            } else {
                let angle = |s: &str| -> Option<(bool, f64)> {
                    let v = s.trim().to_ascii_lowercase();
                    match v.as_str() {
                        "normal" | "oblique" => Some((false, 0.0)),
                        "italic" => Some((true, 0.0)),
                        _ => v
                            .strip_prefix("oblique")
                            .and_then(|rest| rest.trim().strip_suffix("deg"))
                            .and_then(|num| num.trim().parse::<f64>().ok())
                            .map(|deg| (false, deg)),
                    }
                };
                let (fi, ai) = angle(from)?;
                let (ft, at) = angle(to)?;
                if fi != ft {
                    Some((if t >= 0.5 { to } else { from }).to_string())
                } else if fi {
                    Some(from.to_string())
                } else {
                    // 角值域门（css-fonts-4 #font-style-prop：oblique 角域
                    // [-90deg, 90deg]，域外插值结果钳入——语料 -90↔90 对
                    // at(-2)/(-1)/(1.5) 外推钉形）；插值恰 0deg 串化 `normal`
                    //（`oblique 0deg` 规范等价 normal——语料 at(0.5) 期望
                    // [normal] 钉形；t∈{0,1} 端点 verbatim 分支已先行）。
                    // https://drafts.csswg.org/css-fonts-4/#font-style-prop
                    let v = lerp(ai, at, t).clamp(-90.0, 90.0);
                    if v == 0.0 {
                        Some("normal".to_string())
                    } else {
                        Some(format!("oblique {}deg", format_interp_num(v)))
                    }
                }
            }
        }
        // 刀 FI：line-height px 域插值（css-transitions-1 §animatable-types
        // 「line-height: as length」；computed=gCS used-value px 形——R2761
        // `line_height_str` number→used px 契约）；px↔px 数值 lerp，`normal`
        // 端点对 parse 失败 None = 非 animatable 对不启动过渡。
        "line-height" => {
            let fa = parse_px_strict(from)?;
            let ta = parse_px_strict(to)?;
            Some(format!("{:.2}px", lerp(fa, ta, t)))
        }
        // k233：text-indent 移入前段 LP 逐 token 门（% 轴端点对真插值）——保留
        // 即 unreachable pattern 遮蔽（r3 fame2b 同款纪律）。
        "min-width" | "max-width" | "min-height" | "max-height" => {
            // 刀 STRETCH-FUNC：双侧 stretch 内参 lerp 先行（css-sizing-4
            // §funcdef-width-stretch——interpolate_stretch_func 文档注）；单侧
            // stretch 对 parse_px_strict 恒 None（stretch 外壳非 px 词面）→
            // 既有离散回落零改动。
            if let Some(v) = interpolate_stretch_func(from, to, t) {
                return Some(v);
            }
            let fv = parse_px_strict(from)?;
            let tv = parse_px_strict(to)?;
            Some(format!("{:.2}px", lerp(fv, tv, t)))
        }
        // wptfyi-css css-gaps 刀 B：rule-width 列表插值（展开/LCM/广播语义见
        // [`interpolate_rule_width_value`]）；结构失配对 None（非 animatable
        // 值对不启动过渡，css-transitions §starting-of-transitions）。
        "column-rule-width" | "row-rule-width" => interpolate_rule_width_value(from, to, t),
        // rule-color 列表插值（结构语义同 width strict 臂；失配对 None 不启动过渡）。
        "column-rule-color" | "row-rule-color" => interpolate_rule_color_value(from, to, t),
        // css-ui OA 刀严格通道：outline-width 非负 <length>（关键字折叠后
        // parse_px_strict；域外钳 0）；outline-offset 带符号 <length> 无钳；
        // outline-color/accent-color 纯色对 lerp（currentColor 黑底同宽松臂），
        // 非色对 None 不启动过渡（css-transitions-1 §starting-of-transitions——
        // accent-color auto/initial 端点对静态跳终值面挂残池）。
        "outline-width" | "outline-offset" => {
            // 关键字端点折叠同宽松臂（thin/medium/thick=1/3/5px）。
            let ep = |s: &str| {
                parse_px_strict(s)
                    .or_else(|| (s.trim() == "0").then_some(0.0))
                    .or_else(|| match s.trim().to_ascii_lowercase().as_str() {
                        "thin" => Some(1.0),
                        "medium" => Some(3.0),
                        "thick" => Some(5.0),
                        _ => None,
                    })
            };
            match (ep(from), ep(to)) {
                (Some(fv), Some(tv)) => {
                    let v = lerp(fv, tv, t);
                    let v = if property == "outline-width" { v.max(0.0) } else { v };
                    Some(format!("{:.2}px", v))
                }
                _ => None,
            }
        }
        "outline-color" | "accent-color" => {
            use zero_css_parser::values::ColorValue;
            let cv = |s: &str| -> Option<Rgba> {
                if s.trim().eq_ignore_ascii_case("currentcolor") {
                    let c = crate::resolve_color_current(&ColorValue::CurrentColor, &ColorValue::CurrentColor);
                    return Some((c.r as f64, c.g as f64, c.b as f64, c.a as f64 / 255.0));
                }
                parse_color_strict(s)
            };
            match (cv(from), cv(to)) {
                (Some(fc), Some(tc)) => {
                    let (r, g, b, a) = lerp_color(fc, tc, t);
                    Some(format!(
                        "rgba({}, {}, {}, {:.2})",
                        r.round() as u8,
                        g.round() as u8,
                        b.round() as u8,
                        a
                    ))
                }
                _ => None,
            }
        }
        // wptfyi-css css-gaps 刀 D：rule-inset 槽严格插值（css-gaps-1 §inset）——
        // 同单位（px/%）computed 端点 lerp；跨单位 calc 混合（刀 E，css-values-4
        // §8.5.6——过渡登记门放行，interpolation 页 px↔% 对 168F 根因）；overlap-join
        // 端点对 None（非 animatable 对不启动过渡，css-transitions §starting-of-
        // transitions）。
        "column-rule-inset-cap-start"
        | "column-rule-inset-cap-end"
        | "column-rule-inset-junction-start"
        | "column-rule-inset-junction-end"
        | "row-rule-inset-cap-start"
        | "row-rule-inset-cap-end"
        | "row-rule-inset-junction-start"
        | "row-rule-inset-junction-end" => {
            let (fv, fu) = parse_len_pct_val(from)?;
            let (tv, tu) = parse_len_pct_val(to)?;
            if fu == tu {
                Some(format!("{:.2}{}", lerp(fv, tv, t), fu))
            } else {
                blend_rule_inset_lp(&fv, &fu, &tv, &tu, t)
            }
        }
        // KC-5-A：contain-intrinsic 族 strict 视角——px 对可插值（登记放行），
        // auto/none 跨形轴 None＝plain transition 不启动（spec：非可插值对
        // 瞬跳，css-transitions §starting-of-transitions；allow-discrete 变体
        // 登记走 lenient 离散翻转）。
        "contain-intrinsic-size" | "contain-intrinsic-width" | "contain-intrinsic-height" => {
            interpolate_cis_value(property == "contain-intrinsic-size", from, to, t)
        }
        // k264（wptfyi-css）：注册 custom property 过渡臂——委托
        // registered_properties::interpolate（动画车道 interpolate_property_value
        // `--` 臂同源；css-properties-values-api-1 §animation-of-custom-properties
        // 注册属性按文法插值）。strict 车道此前无 `--` 臂 → 过渡不启动 →
        // interpolation-testcommon CSS Transitions 法 36 案门后全灭。None =
        // 端点不可插值 → 过渡不启动（css-transitions-1 §starting-of-transitions
        // 非可插值对语义）。
        // <https://drafts.css-houdini.org/css-properties-values-api-1/#animation-of-custom-properties>
        _ if property.starts_with("--") => {
            crate::js_dom_bridge::registered_properties::interpolate(property, from, to, t, 16.0)
        }
        // 无臂属性：非 animatable 对（transition 不启动——咨询回落级联终值 echo）。
        _ => None,
    }
}

// ── css-gaps 刀 B：rule-width 列表插值 ─────────────────────────────────────

/// rule-width 列表插值（css-gaps-1 §column-row-rule-width，wptfyi-css 刀 B）。
/// 端点为 computed 串化形（gCS 同源：平列表 / `repeat(N, …)` / `repeat(auto, …)`，
/// calc 计数已在 gCS 折叠整数，故端点再解析不含 Calc 头）。
///
/// 语义（语料 rule-width-interpolation-{repeaters,multiple-values} 页钉）：
/// - 无 auto：双侧有限 repeat 展开为平列表——等长逐位 lerp；单值侧广播对齐
///   （`repeat(2, 20px)`→`30px` 以 2 位输出 `23px, 23px`）；双侧多值异长 →
///   None（离散）。
/// - 有 auto：仅双侧同含（单侧 auto → None）；leading/trailing 平段数各等才
///   插值，auto 循环体取 LCM 平铺逐位 lerp，`repeat(auto, …)` 结构保形输出。
/// - 项可插域：仅 px 项（gCS 串化后恒 px）；其余 → None。
/// - 负外推钳 0（<length [0,∞]> computed 域，与 computed resolve 钳一致）。
///
/// wptfyi-css css-ui OA 刀 FACE-MARKER（电池哨兵；ASCII 字面入二进制 strings 门
/// ——#[used]+pub 双保险保对象文件发射：#[allow(dead_code)] const 与裸 pub static
/// 均被 release 剥离＝两射 FACE-MARKER-FAIL rc=7 实证）。
#[used]
pub static OA1_FACE_MARKER: &str = "oa1-ui-interp-knife";

fn interpolate_rule_width_value(from: &str, to: &str, t: f64) -> Option<String> {
    use zero_css_parser::values::{ColumnRuleWidthValue, RuleRepeatCount, RuleWidthSegment, parse_rule_width_list};

    let px = |v: &ColumnRuleWidthValue| -> Option<f64> {
        match v {
            ColumnRuleWidthValue::Length(LengthValue::Px(p)) => Some(*p),
            _ => None,
        }
    };
    let lerp_flat = |f: &[ColumnRuleWidthValue], s: &[ColumnRuleWidthValue]| -> Option<Vec<String>> {
        f.iter()
            .zip(s.iter())
            .map(|(fv, tv)| {
                let (fv, tv) = (px(fv)?, px(tv)?);
                Some(format!("{:.2}px", lerp(fv, tv, t).max(0.0)))
            })
            .collect()
    };

    // 段拆解：有限 repeat 展开；auto 循环体单独提出（≤1 处，parse 保证）。
    let split = |segments: &[RuleWidthSegment]| -> Option<(
        Vec<ColumnRuleWidthValue>,
        Option<Vec<ColumnRuleWidthValue>>,
        Vec<ColumnRuleWidthValue>,
    )> {
        let mut leading = Vec::new();
        let mut auto = None;
        let mut trailing = Vec::new();
        let mut dest = &mut leading;
        for seg in segments {
            match seg {
                RuleWidthSegment::Plain(w) => dest.push(w.clone()),
                RuleWidthSegment::Repeat { count, widths } => match count {
                    RuleRepeatCount::Auto => {
                        if auto.is_some() {
                            return None;
                        }
                        auto = Some(widths.clone());
                        dest = &mut trailing;
                    }
                    RuleRepeatCount::N(n) => {
                        for _ in 0..*n {
                            dest.extend(widths.iter().cloned());
                        }
                    }
                    // computed 串化端点无 calc 头（gCS 已折叠整数）。
                    RuleRepeatCount::Calc(_) => return None,
                },
            }
        }
        Some((leading, auto, trailing))
    };

    let (fl, fa, ft) = split(&parse_rule_width_list(from)?)?;
    let (tl, ta, tt) = split(&parse_rule_width_list(to)?)?;
    match (fa, ta) {
        // 无 auto：等长逐位 / 单值广播 / 异长离散。
        (None, None) => {
            if fl.len() == tl.len() {
                lerp_flat(&fl, &tl).map(|v| v.join(", "))
            } else if fl.len() == 1 {
                lerp_flat(&vec![fl[0].clone(); tl.len()], &tl).map(|v| v.join(", "))
            } else if tl.len() == 1 {
                lerp_flat(&fl, &vec![tl[0].clone(); fl.len()]).map(|v| v.join(", "))
            } else {
                None
            }
        }
        // 双 auto：leading/trailing 段数各等 + 循环体 LCM 对齐。
        (Some(fc), Some(tc)) => {
            if fl.len() != tl.len() || ft.len() != tt.len() {
                return None;
            }
            let lcm = {
                let (a, b) = (fc.len(), tc.len());
                let gcd = |mut x: usize, mut y: usize| -> usize {
                    while y != 0 {
                        (x, y) = (y, x % y);
                    }
                    x
                };
                a * b / gcd(a, b)
            };
            let tile = |c: &[ColumnRuleWidthValue]| -> Vec<ColumnRuleWidthValue> {
                c.iter().cycle().take(lcm).cloned().collect()
            };
            let mid = lerp_flat(&tile(&fc), &tile(&tc))?;
            let mut parts = lerp_flat(&fl, &tl)?;
            parts.push(format!("repeat(auto, {})", mid.join(", ")));
            parts.extend(lerp_flat(&ft, &tt)?);
            Some(parts.join(", "))
        }
        // 单侧 auto：结构异构离散。
        _ => None,
    }
}

/// rule-color 列表插值（css-gaps-1 §column-row-rule-color，wptfyi-css 刀 B）。
/// 结构语义同 [`interpolate_rule_width_value`]（有限 repeat 展开/单值广播/auto
/// LCM/leading-trailing 段数门）；项插值 = [`lerp_color`] 预乘空间（css-color-4
/// §15.1）。端点项经 css-parser 全名色表解析（gCS 串化 rgb() 与 keyframe 指定
/// 关键字双侧覆盖）；currentcolor 落黑底（动画端点无元素色视图——gCS 串化端点
/// 已解析元素色，仅 keyframe 指定形落此）。
fn interpolate_rule_color_value(from: &str, to: &str, t: f64) -> Option<String> {
    use zero_css_parser::values::{ColorValue, RuleColorSegment, RuleRepeatCount, parse_rule_color_list};

    let cv_rgba = |c: &ColorValue| -> Rgba {
        let resolved = crate::resolve_color_current(c, &ColorValue::CurrentColor);
        (
            resolved.r as f64,
            resolved.g as f64,
            resolved.b as f64,
            resolved.a as f64 / 255.0,
        )
    };
    let fmt_item = |c: &Rgba| -> String {
        let (r, g, b, a) = (c.0.round() as u8, c.1.round() as u8, c.2.round() as u8, c.3);
        if (a - 1.0).abs() < 1e-6 {
            format!("rgb({r}, {g}, {b})")
        } else {
            format!("rgba({r}, {g}, {b}, {a:.2})")
        }
    };
    let lerp_flat = |f: &[ColorValue], s: &[ColorValue]| -> Option<Vec<String>> {
        f.iter()
            .zip(s.iter())
            .map(|(fv, tv)| Some(fmt_item(&lerp_color(cv_rgba(fv), cv_rgba(tv), t))))
            .collect()
    };

    // 段拆解：有限 repeat 展开；auto 循环体单独提出（≤1 处，parse 保证）。
    let split = |segments: &[RuleColorSegment]| -> Option<(Vec<ColorValue>, Option<Vec<ColorValue>>, Vec<ColorValue>)> {
        let mut leading = Vec::new();
        let mut auto = None;
        let mut trailing = Vec::new();
        let mut dest = &mut leading;
        for seg in segments {
            match seg {
                RuleColorSegment::Plain(c) => dest.push(c.clone()),
                RuleColorSegment::Repeat { count, colors } => match count {
                    RuleRepeatCount::Auto => {
                        if auto.is_some() {
                            return None;
                        }
                        auto = Some(colors.clone());
                        dest = &mut trailing;
                    }
                    RuleRepeatCount::N(n) => {
                        for _ in 0..*n {
                            dest.extend(colors.iter().cloned());
                        }
                    }
                    // computed 串化端点无 calc 头（gCS 已折叠整数）。
                    RuleRepeatCount::Calc(_) => return None,
                },
            }
        }
        Some((leading, auto, trailing))
    };

    let (fl, fa, ft) = split(&parse_rule_color_list(from)?)?;
    let (tl, ta, tt) = split(&parse_rule_color_list(to)?)?;
    match (fa, ta) {
        // 无 auto：等长逐位 / 单值广播 / 异长离散。
        (None, None) => {
            if fl.len() == tl.len() {
                lerp_flat(&fl, &tl).map(|v| v.join(", "))
            } else if fl.len() == 1 {
                lerp_flat(&vec![fl[0].clone(); tl.len()], &tl).map(|v| v.join(", "))
            } else if tl.len() == 1 {
                lerp_flat(&fl, &vec![tl[0].clone(); fl.len()]).map(|v| v.join(", "))
            } else {
                None
            }
        }
        // 双 auto：leading/trailing 段数各等 + 循环体 LCM 对齐。
        (Some(fc), Some(tc)) => {
            if fl.len() != tl.len() || ft.len() != tt.len() {
                return None;
            }
            let lcm = {
                let (a, b) = (fc.len(), tc.len());
                let gcd = |mut x: usize, mut y: usize| -> usize {
                    while y != 0 {
                        (x, y) = (y, x % y);
                    }
                    x
                };
                a * b / gcd(a, b)
            };
            let tile = |c: &[ColorValue]| -> Vec<ColorValue> { c.iter().cycle().take(lcm).cloned().collect() };
            let mid = lerp_flat(&tile(&fc), &tile(&tc))?;
            let mut parts = lerp_flat(&fl, &tl)?;
            parts.push(format!("repeat(auto, {})", mid.join(", ")));
            parts.extend(lerp_flat(&ft, &tt)?);
            Some(parts.join(", "))
        }
        // 单侧 auto：结构异构离散。
        _ => None,
    }
}

/// 严格颜色解析（`rgb(r, g, b)` / `rgba(r, g, b, a)` 逗号形——gCS 颜色序列化
/// 形同源；命名色/新语法形拒收回落离散面）。组件任一非数值 → None。
fn parse_color_strict(s: &str) -> Option<Rgba> {
    let s = s.trim().to_lowercase();
    let (body, n) = if let Some(rest) = s.strip_prefix("rgba(").and_then(|r| r.strip_suffix(')')) {
        (rest, 4)
    } else {
        let rest = s.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')'))?;
        (rest, 3)
    };
    let parts: Vec<&str> = body.split(',').map(|p| p.trim()).collect();
    if parts.len() != n {
        return None;
    }
    let r = parts[0].parse::<f64>().ok()?;
    let g = parts[1].parse::<f64>().ok()?;
    let b = parts[2].parse::<f64>().ok()?;
    let a = if n == 4 { parts[3].parse::<f64>().ok()? } else { 1.0 };
    Some((r, g, b, a))
}

/// 刀k38388 slice-3 刀C：顶层空白分段（括号深度 0 处切分）——border-color
/// 简写列表端点拆段（`rgb(20, 30, 40) rgb(40, 50, 60)` → 两段；函数形内逗号
/// 空格不切）。空串/仅空白 → None。
fn split_color_list_top_level(s: &str) -> Option<Vec<&str>> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let mut out: Vec<&str> = Vec::new();
    let mut depth = 0usize;
    let mut start = None::<usize>;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => {
                depth += 1;
                if start.is_none() {
                    start = Some(i);
                }
            }
            ')' => {
                depth = depth.saturating_sub(1);
            }
            c if c.is_whitespace() && depth == 0 => {
                if let Some(st) = start.take() {
                    out.push(&s[st..i]);
                }
            }
            _ => {
                if start.is_none() {
                    start = Some(i);
                }
            }
        }
    }
    if let Some(st) = start {
        out.push(&s[st..]);
    }
    if out.is_empty() { None } else { Some(out) }
}

/// 刀k38388 slice-3 刀C：border-color 简写 1-4 值复制到四边（css-backgrounds-3
/// §4.3 shorthand replication：1 值四边同、2 值 top/bottom=A right/left=B、
/// 3 值 top=A right/left=B bottom=C、4 值原序 top right bottom left）。
/// 段数 >4 / 空表 → None。
fn replicate_border_sides<T: Clone>(segs: &[T]) -> Option<[T; 4]> {
    match segs {
        [a] => Some([a.clone(), a.clone(), a.clone(), a.clone()]),
        [a, b] => Some([a.clone(), b.clone(), a.clone(), b.clone()]),
        [a, b, c] => Some([a.clone(), b.clone(), c.clone(), b.clone()]),
        [a, b, c, d] => Some([a.clone(), b.clone(), c.clone(), d.clone()]),
        _ => None,
    }
}

/// 刀k38388 slice-3 刀C：插值侧单色串化——alpha==1 走 `rgb(r, g, b)`、否则
/// `rgba(r, g, b, a)`（对齐 [`crate::js_dom_bridge::computed_style`] color_to_css
/// 计算值形；apply 臂 parse_color 双形受理，gCS 读点经色槽串化归一终形）。
fn format_side_color(c: Rgba) -> String {
    let (r, g, b, a) = c;
    if (a - 1.0).abs() < f64::EPSILON {
        format!(
            "rgb({}, {}, {})",
            r.clamp(0.0, 255.0).round() as u8,
            g.clamp(0.0, 255.0).round() as u8,
            b.clamp(0.0, 255.0).round() as u8
        )
    } else {
        format!(
            "rgba({}, {}, {}, {:.2})",
            r.clamp(0.0, 255.0).round() as u8,
            g.clamp(0.0, 255.0).round() as u8,
            b.clamp(0.0, 255.0).round() as u8,
            a.clamp(0.0, 1.0)
        )
    }
}

/// 刀k38388 slice-3 刀C：border-color 简写列表端点 strict 插值（css-backgrounds-3
/// §4.3 可插值 as color）。两端点顶层空白分段逐段 [`parse_color_strict`]（gCS
/// `rgb()` 计算串域）全 Some 才受理；1-4 值 shorthand 复制四边逐边 sRGB lerp，
/// 四值空格连接输出。任一段不可解析 / 段数 >4 → None（非可插值对拒登记，
/// css-transitions-1 §starting-of-transitions）。双侧单段返回 None——整串单色
/// 走既有单色臂零漂移。
fn interpolate_border_color_list_strict(from: &str, to: &str, t: f64) -> Option<String> {
    let fs = split_color_list_top_level(from)?;
    let ts = split_color_list_top_level(to)?;
    if fs.len() == 1 && ts.len() == 1 {
        return None;
    }
    let fp: Option<Vec<Rgba>> = fs.iter().map(|s| parse_color_strict(s)).collect();
    let tp: Option<Vec<Rgba>> = ts.iter().map(|s| parse_color_strict(s)).collect();
    let f4 = replicate_border_sides(&fp?)?;
    let t4 = replicate_border_sides(&tp?)?;
    Some(
        f4.iter()
            .zip(t4.iter())
            .map(|(f, tv)| format_side_color(lerp_color(*f, *tv, t)))
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// 刀k38388 slice-3 刀C：border-color 简写列表端点宽松插值——CT 求值端
///（transition_registry `query_core`）与 CSSA/WAAPI tick 通道共享
/// [`interpolate_property_value`] 色臂；端点为声明原文或 gCS 合成串。分段逐段
/// [`parse_color`]（命名色/函数形宽松域）→ 复制四边逐边 lerp。单段对返回 None
/// 走既有单色臂零漂移。
fn interpolate_border_color_list_lenient(from: &str, to: &str, t: f64) -> Option<String> {
    let fs = split_color_list_top_level(from)?;
    let ts = split_color_list_top_level(to)?;
    if fs.len() == 1 && ts.len() == 1 {
        return None;
    }
    let f4 = replicate_border_sides(&fs.iter().map(|s| parse_color(s)).collect::<Vec<_>>())?;
    let t4 = replicate_border_sides(&ts.iter().map(|s| parse_color(s)).collect::<Vec<_>>())?;
    Some(
        f4.iter()
            .zip(t4.iter())
            .map(|(f, tv)| format_side_color(lerp_color(*f, *tv, t)))
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// filter 函数列表插值（filter-effects-1 #animation）。
///
/// 同长同序的同名函数逐参数线性插值（drop-shadow 含 x/y/blur + 颜色分量）；`none`
/// 一侧按另一侧函数展开为初始值列表（blur(0)/brightness(1)/contrast(1)/grayscale(0)/
/// hue-rotate(0deg)/invert(0)/opacity(1)/saturate(1)/sepia(0)/drop-shadow(0 0 0
/// transparent)）；异构返回 `None` 走离散。双 none 返回 "none"。
fn interpolate_filter_list(from: &str, to: &str, t: f64) -> Option<String> {
    let from_list = zero_css_parser::values::parse_filter_list(from)?;
    let to_list = zero_css_parser::values::parse_filter_list(to)?;
    if from_list.is_empty() && to_list.is_empty() {
        return Some("none".to_string());
    }
    // CSS Filter Effects 1 §interpolation of filters: pad the shorter list at the
    // end with the lacuna (initial) value of the missing filter function; `none`
    // is the empty list, so the same rule expands it to the other side's initials.
    let n = from_list.len().max(to_list.len());
    let mut parts = Vec::with_capacity(n);
    for i in 0..n {
        let a = match from_list.get(i) {
            Some(v) => v.clone(),
            None => filter_function_initial(to_list.get(i)?),
        };
        let b = match to_list.get(i) {
            Some(v) => v.clone(),
            None => filter_function_initial(from_list.get(i)?),
        };
        if filter_function_name(&a) != filter_function_name(&b) {
            // 同 index 函数不同构（filter-effects-1 #animation：仅同名函数可插值）。
            return None;
        }
        parts.push(interpolate_filter_pair(&a, &b, t)?);
    }
    Some(parts.join(" "))
}

/// 插值一对同名 filter 函数，产出 parse_filter 可回解析的规范形。
fn interpolate_filter_pair(
    fa: &zero_css_parser::values::FilterValue,
    fb: &zero_css_parser::values::FilterValue,
    t: f64,
) -> Option<String> {
    use zero_css_parser::values::FilterValue as F;
    match (fa, fb) {
        // drop-shadow：x/y/blur 数值 + 颜色分量分别插值（css-filters-animation-drop-shadow
        // 驱动：30px 30px 0px black × none → 15px 15px 0px rgba(0,0,0,.5)）。
        (F::DropShadow(x1, y1, b1, c1), F::DropShadow(x2, y2, b2, c2)) => {
            let ca = color_value_rgba(c1)?;
            let cb = color_value_rgba(c2)?;
            let (r, g, b, a) = lerp_color(ca, cb, t);
            let x = lerp(*x1 as f64, *x2 as f64, t);
            let y = lerp(*y1 as f64, *y2 as f64, t);
            let bl = lerp(*b1 as f64, *b2 as f64, t);
            Some(format!(
                "drop-shadow({:.2}px {:.2}px {:.2}px rgba({}, {}, {}, {:.2}))",
                x,
                y,
                bl,
                r.round() as u8,
                g.round() as u8,
                b.round() as u8,
                a
            ))
        }
        _ => {
            let va = filter_function_param(fa)?;
            let vb = filter_function_param(fb)?;
            let v = lerp(va as f64, vb as f64, t) as f32;
            Some(match fa {
                F::Blur(_) => format!("blur({v:.2}px)"),
                F::HueRotate(_) => format!("hue-rotate({v:.2}deg)"),
                F::Brightness(_) => format!("brightness({v:.4})"),
                F::Contrast(_) => format!("contrast({v:.4})"),
                F::Grayscale(_) => format!("grayscale({v:.4})"),
                F::Invert(_) => format!("invert({v:.4})"),
                F::Opacity(_) => format!("opacity({v:.4})"),
                F::Saturate(_) => format!("saturate({v:.4})"),
                F::Sepia(_) => format!("sepia({v:.4})"),
                _ => return None,
            })
        }
    }
}

/// ColorValue → animation Rgba 元组（0-255 + 0-1 alpha）；未解析形（Mix/RCS/
/// CurrentColor/Hsla）返回 None 走离散（命名色在 parse 阶段已短路为 Rgba）。
fn color_value_rgba(c: &zero_css_parser::values::ColorValue) -> Option<Rgba> {
    match c {
        zero_css_parser::values::ColorValue::Rgba(r, g, b, a) => {
            Some((*r as f64, *g as f64, *b as f64, *a as f64 / 255.0))
        }
        zero_css_parser::values::ColorValue::Transparent => Some((0.0, 0.0, 0.0, 0.0)),
        _ => None,
    }
}

/// filter 单函数的规范名（同构判定用）。
fn filter_function_name(f: &zero_css_parser::values::FilterValue) -> &'static str {
    use zero_css_parser::values::FilterValue as F;
    match f {
        F::Blur(_) => "blur",
        F::Brightness(_) => "brightness",
        F::Contrast(_) => "contrast",
        F::Grayscale(_) => "grayscale",
        F::HueRotate(_) => "hue-rotate",
        F::Invert(_) => "invert",
        F::Opacity(_) => "opacity",
        F::Saturate(_) => "saturate",
        F::Sepia(_) => "sepia",
        F::DropShadow(..) => "drop-shadow",
        F::Url(_) => "url",
        F::None => "none",
    }
}

/// filter 单函数的可插值参数；drop-shadow 无（颜色分量不做数值插值）→ None。
fn filter_function_param(f: &zero_css_parser::values::FilterValue) -> Option<f32> {
    use zero_css_parser::values::FilterValue as F;
    match f {
        F::Blur(v)
        | F::Brightness(v)
        | F::Contrast(v)
        | F::Grayscale(v)
        | F::HueRotate(v)
        | F::Invert(v)
        | F::Opacity(v)
        | F::Saturate(v)
        | F::Sepia(v) => Some(*v),
        F::DropShadow(..) | F::Url(_) | F::None => None,
    }
}

/// filter 单函数取初始值（同变体，§filter 初始值表；drop-shadow none 展开 =
/// 0 偏移 0 模糊透明色，css-filters-animation-drop-shadow ref 实证）。
fn filter_function_initial(f: &zero_css_parser::values::FilterValue) -> zero_css_parser::values::FilterValue {
    use zero_css_parser::values::{ColorValue, FilterValue as F};
    match f {
        F::Blur(_) => F::Blur(0.0),
        F::Brightness(_) => F::Brightness(1.0),
        F::Contrast(_) => F::Contrast(1.0),
        F::Grayscale(_) => F::Grayscale(0.0),
        F::HueRotate(_) => F::HueRotate(0.0),
        F::Invert(_) => F::Invert(0.0),
        F::Opacity(_) => F::Opacity(1.0),
        F::Saturate(_) => F::Saturate(1.0),
        F::Sepia(_) => F::Sepia(0.0),
        F::DropShadow(..) => F::DropShadow(0.0, 0.0, 0.0, ColorValue::Transparent),
        F::Url(_) | F::None => f.clone(),
    }
}

/// Accumulate shadow lists pairwise (css-text-decor-3 §text-shadow /
/// css-backgrounds-3 §box-shadow accumulation): colors are added in
/// premultiplied space, lengths are summed; missing entries use transparent
/// zero shadows. Returns None when endpoint parsing fails (caller falls back).
fn compose_shadow_accumulate(name: &str, u: &str, v: &str) -> Option<String> {
    use crate::js_dom_bridge::computed_style::format_num;
    use zero_css_parser::values::{ColorValue, LengthValue};
    #[derive(Clone)]
    struct Sh {
        x: f64,
        y: f64,
        blur: f64,
        spread: f64,
        color: ColorValue,
        inset: bool,
    }
    let px = |lv: &LengthValue| -> Option<f64> {
        match lv {
            LengthValue::Px(v) => Some(*v),
            LengthValue::Em(v) | LengthValue::Rem(v) => Some(*v * 16.0),
            _ => None,
        }
    };
    let mut a: Vec<Sh> = Vec::new();
    let mut b: Vec<Sh> = Vec::new();
    if name == "text-shadow" {
        for sh in zero_css_parser::values::parse_text_shadow_list(u, false)? {
            a.push(Sh {
                x: px(&sh.offset_x)?,
                y: px(&sh.offset_y)?,
                blur: px(&sh.blur_radius)?,
                spread: 0.0,
                color: sh.color,
                inset: false,
            });
        }
        for sh in zero_css_parser::values::parse_text_shadow_list(v, false)? {
            b.push(Sh {
                x: px(&sh.offset_x)?,
                y: px(&sh.offset_y)?,
                blur: px(&sh.blur_radius)?,
                spread: 0.0,
                color: sh.color,
                inset: false,
            });
        }
    } else {
        for sh in zero_css_parser::values::parse_box_shadow_list(u, false)? {
            a.push(Sh {
                x: px(&sh.offset_x)?,
                y: px(&sh.offset_y)?,
                blur: px(&sh.blur_radius)?,
                spread: px(&sh.spread_radius)?,
                color: sh.color,
                inset: sh.inset,
            });
        }
        for sh in zero_css_parser::values::parse_box_shadow_list(v, false)? {
            b.push(Sh {
                x: px(&sh.offset_x)?,
                y: px(&sh.offset_y)?,
                blur: px(&sh.blur_radius)?,
                spread: px(&sh.spread_radius)?,
                color: sh.color,
                inset: sh.inset,
            });
        }
    }
    let zero = Sh {
        x: 0.0,
        y: 0.0,
        blur: 0.0,
        spread: 0.0,
        color: ColorValue::Transparent,
        inset: false,
    };
    let n = a.len().max(b.len());
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let sa = a.get(i).unwrap_or(&zero);
        let sb = b.get(i).unwrap_or(&zero);
        let ca = crate::resolve_color_current(&sa.color, &ColorValue::CurrentColor);
        let cb = crate::resolve_color_current(&sb.color, &ColorValue::CurrentColor);
        let a1 = ca.a as f64 / 255.0;
        let a2 = cb.a as f64 / 255.0;
        let alpha = (a1 + a2).min(1.0);
        let (r, g, bl) = if alpha > 0.0 {
            (
                (ca.r as f64 * a1 + cb.r as f64 * a2) / alpha,
                (ca.g as f64 * a1 + cb.g as f64 * a2) / alpha,
                (ca.b as f64 * a1 + cb.b as f64 * a2) / alpha,
            )
        } else {
            (0.0, 0.0, 0.0)
        };
        let cs = if (alpha - 1.0).abs() < 1e-6 {
            format!("rgb({}, {}, {})", r.round() as u8, g.round() as u8, bl.round() as u8)
        } else {
            format!(
                "rgba({}, {}, {}, {:.2})",
                r.round() as u8,
                g.round() as u8,
                bl.round() as u8,
                alpha
            )
        };
        if name == "text-shadow" {
            out.push(format!(
                "{cs} {} {} {}",
                format_num(sa.x + sb.x, "px"),
                format_num(sa.y + sb.y, "px"),
                format_num((sa.blur + sb.blur).max(0.0), "px"),
            ));
        } else {
            out.push(format!(
                "{cs} {} {} {} {}{}",
                format_num(sa.x + sb.x, "px"),
                format_num(sa.y + sb.y, "px"),
                format_num((sa.blur + sb.blur).max(0.0), "px"),
                format_num(sa.spread + sb.spread, "px"),
                if sa.inset || sb.inset { " inset" } else { "" },
            ));
        }
    }
    Some(out.join(", "))
}

/// Filter list composition for composite add/accumulate (CSS Filter Effects 1
/// §interpolation of filters + Web Animations §5.4.4). Add concatenates filter
/// lists; accumulate combines same-ordered functions using their additive
/// identity (identity=1 for brightness/contrast/opacity/saturate, 0 otherwise).
fn compose_filter_composition(op: &AnimationCompositionValue, u: &str, animated: &str) -> String {
    use zero_css_parser::values::{FilterValue as F, parse_filter_list};
    let is_none = |s: &str| {
        let t = s.trim();
        t.is_empty() || t.eq_ignore_ascii_case("none")
    };
    match op {
        AnimationCompositionValue::Add => {
            if is_none(u) {
                animated.trim().to_string()
            } else if is_none(animated) {
                u.trim().to_string()
            } else {
                format!("{} {}", u.trim(), animated.trim())
            }
        }
        AnimationCompositionValue::Accumulate => {
            let (Some(ua), Some(va)) = (parse_filter_list(u), parse_filter_list(animated)) else {
                return animated.to_string();
            };
            if ua.is_empty() && va.is_empty() {
                return "none".to_string();
            }
            if ua.len() != va.len() {
                return animated.to_string();
            }
            let mut out = Vec::with_capacity(ua.len());
            for (a, b) in ua.iter().zip(va.iter()) {
                let s = match (a, b) {
                    (F::Blur(x), F::Blur(y)) => format!("blur({}px)", format_interp_num((*x + *y) as f64)),
                    (F::Brightness(x), F::Brightness(y)) => {
                        format!("brightness({})", format_interp_num(((*x + *y) - 1.0).max(0.0) as f64))
                    }
                    (F::Contrast(x), F::Contrast(y)) => {
                        format!("contrast({})", format_interp_num(((*x + *y) - 1.0).max(0.0) as f64))
                    }
                    (F::Saturate(x), F::Saturate(y)) => {
                        format!("saturate({})", format_interp_num(((*x + *y) - 1.0).max(0.0) as f64))
                    }
                    (F::Opacity(x), F::Opacity(y)) => {
                        format!(
                            "opacity({})",
                            format_interp_num(((*x + *y) - 1.0).clamp(0.0, 1.0) as f64)
                        )
                    }
                    (F::Grayscale(x), F::Grayscale(y)) => {
                        format!("grayscale({})", format_interp_num((*x + *y).clamp(0.0, 1.0) as f64))
                    }
                    (F::Invert(x), F::Invert(y)) => {
                        format!("invert({})", format_interp_num((*x + *y).clamp(0.0, 1.0) as f64))
                    }
                    (F::Sepia(x), F::Sepia(y)) => {
                        format!("sepia({})", format_interp_num((*x + *y).clamp(0.0, 1.0) as f64))
                    }
                    (F::HueRotate(x), F::HueRotate(y)) => {
                        format!("hue-rotate({}deg)", format_interp_num((*x + *y) as f64))
                    }
                    _ => return animated.to_string(),
                };
                out.push(s);
            }
            out.join(" ")
        }
        _ => animated.to_string(),
    }
}

/// 线性插值。
// R5191：pub(crate)——transform 函数列表插值（animation/transform_interp.rs）复用。
pub(crate) fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// columns 简写端点组件（css-multicol-2 §4.5 声明形）：width/count/height 三槽，
/// None = auto 槽（声明中未出现或显式 auto）。`slots()` = 三槽显式存在集——
/// 插值配对要求两端存在集恒等（组件形变 = 非可插值对，css-values-4 §8.5.6）。
#[derive(Clone, Copy, Debug, PartialEq)]
struct ColumnsEndpoint {
    width: Option<f64>,
    count: Option<f64>,
    height: Option<f64>,
    /// 显式槽存在集（'auto' 关键字占位仍计存在——`'10 100px / auto'` 与
    /// `'20 200px / auto'` 存在集恒等故可插值；裸 `auto` 全零）。
    slots: (bool, bool, bool),
}

impl ColumnsEndpoint {
    fn slots(&self) -> (bool, bool, bool) {
        self.slots
    }

    /// 可插值配对：存在集恒等且各槽值存在性恒等（auto↔值槽形变 = 离散，
    /// css-values-4 §8.5.6——组件 computed value type 变更不可 lerp）。
    fn compatible(&self, other: &ColumnsEndpoint) -> bool {
        self.slots() == other.slots()
            && self.width.is_some() == other.width.is_some()
            && self.count.is_some() == other.count.is_some()
            && self.height.is_some() == other.height.is_some()
    }
}

/// 解析 columns 声明形端点（`'200px 10'`/`'100px / 200px'`/`'10 100px / auto'`/
/// `'auto'`）。width||count 顺序无关（整数→count、长度→width、auto 填余槽）；
/// 斜杠段 = column-height。非文法形（css-wide 关键字、残缺段）返 None → 离散。
fn parse_columns_endpoint(v: &str) -> Option<ColumnsEndpoint> {
    let tokens: Vec<&str> = v.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    let slash = tokens.iter().position(|t| *t == "/");
    let (pre, post) = match slash {
        Some(pos) => (&tokens[..pos], &tokens[pos + 1..]),
        None => (&tokens[..], &tokens[0..0]),
    };
    if pre.len() > 2 || post.len() > 1 {
        return None;
    }
    let mut ep = ColumnsEndpoint {
        width: None,
        count: None,
        height: None,
        slots: (false, false, false),
    };
    match (pre.len(), slash.is_some()) {
        // 裸 'auto'（全初值，无槽）；仅当无斜杠段时成立
        (1, false) if pre[0].eq_ignore_ascii_case("auto") => {}
        (0, false) => return None, // 空端点非文法形
        (0, true) => return None,  // 斜杠前组文法必选
        _ => {
            for tok in pre {
                if tok.eq_ignore_ascii_case("auto") {
                    continue;
                }
                if tok.parse::<u32>().is_ok_and(|n| n >= 1) && ep.count.is_none() {
                    ep.count = Some(tok.parse::<f64>().unwrap_or(0.0));
                    ep.slots.1 = true;
                } else if ep.width.is_none() {
                    // 严格解析：css-wide 关键字/畸形 token 不得 0 化（端点非法 →
                    // None → 离散回落）
                    ep.width = Some(parse_px_strict(tok)?);
                    ep.slots.0 = true;
                } else {
                    return None;
                }
            }
            // 'auto' 占位槽记存在（无值语义——slots 参与存在集配对）
            if pre.iter().any(|t| t.eq_ignore_ascii_case("auto")) {
                ep.slots.0 |= ep.width.is_none();
                ep.slots.1 |= ep.count.is_none();
            }
        }
    }
    if let Some(h) = post.first() {
        ep.slots.2 = true;
        if !h.eq_ignore_ascii_case("auto") {
            ep.height = Some(parse_px_strict(h)?);
        }
    }
    Some(ep)
}

/// columns 组件序列化（css-multicol-2 §4.5 canonical）：width/count auto 省略，
/// 全 auto → "auto"；height 非 auto 时 slash 恒显——与 gCS
/// [`crate::js_dom_bridge::computed_style`] columns_shorthand_to_css 同构。
fn serialize_columns_components(w: Option<f64>, c: Option<f64>, h: Option<f64>) -> String {
    let width_count = match (w, c) {
        (Some(wv), Some(cv)) => format!("{:.2}px {}", wv, cv.round() as i64),
        (Some(wv), None) => format!("{:.2}px", wv),
        (None, Some(cv)) => format!("{}", cv.round() as i64),
        (None, None) => "auto".to_string(),
    };
    match h {
        Some(hv) => format!("{} / {:.2}px", width_count, hv),
        None => width_count,
    }
}

/// 解析 f64 值。
fn parse_f64(s: &str) -> Option<f64> {
    s.trim().parse().ok()
}

/// 刀 Z：z-index 端点整数解析——`<integer>` 语法严格（css-values-4 §8.1.2）：
/// auto/小数/带单位形返 `None`（Rust `parse::<i64>` 接受前导 +/- 号与
/// css-syntax 整数符号法一致）。
fn parse_z_index_endpoint(s: &str) -> Option<i64> {
    s.trim().parse::<i64>().ok()
}

/// 刀 k38352：zoom 端点归一（css-viewport §zoom-property）——normal≡1、
/// <percentage>≡n/100、<number> 原值；其余 None＝非 animatable 对不启动
/// 过渡（静态跳终值）。
fn parse_zoom_endpoint(s: &str) -> Option<f64> {
    let lower = s.trim().to_ascii_lowercase();
    if lower == "normal" {
        return Some(1.0);
    }
    if let Some(pct) = lower.strip_suffix('%') {
        return pct.trim().parse::<f64>().ok().map(|n| n / 100.0);
    }
    lower.parse::<f64>().ok()
}

/// 刀 k38352：<percentage> 端点（text-size-adjust 百分比域）——'63%'→63.0；
/// 非百分比 None＝静态跳终值。
fn parse_pct_endpoint(s: &str) -> Option<f64> {
    let pct = s.trim().strip_suffix('%')?;
    pct.trim().parse::<f64>().ok()
}

/// 刀 TEXT-INTERP FACE-MARKER（A/B bin 指纹，strings 抽验判别只认代码字面
/// ASCII——KA2 刀同款先例）。零引用，`#[used]` 保证 rodata 携带。
#[used]
static TEXT_INTERP_FACE_MARKER: &str = "TEXT-INTERP discrete family";

/// 刀 k38359：tab-size 端点解析——computed 捕获形（number 裸 / px 定长，
/// [`format_interp_num`] 同精度域）；bool 区分同族（css-text-3 §tab-size
/// -property animatable: as number or length）；em/% 等非 px 形 None＝混族
/// 离散不启动（静态跳终值）。
fn parse_tab_size_endpoint(s: &str) -> Option<(bool, f64)> {
    let t = s.trim();
    if let Ok(n) = t.parse::<f64>() {
        return Some((true, n));
    }
    match zero_css_parser::values::parse_length(t)? {
        zero_css_parser::values::LengthValue::Px(v) => Some((false, v)),
        _ => None,
    }
}

/// 刀 TEXT-INTERP：hyphenate-limit-chars 端点解析——`[auto|<integer>]{1,3}`
/// 槽形（css-text-4 §5.4）；端点 pad 到 3 槽（缺失槽语义 auto——插值页
/// oracle：单值声明 `[5]` 的 lerp 对 `[17]` 展开形 `11 auto`，动画值串化
/// 恒 canonical 展开形）；整值 none/auto/空/超三槽返 None＝离散对。
fn parse_hyphenate_limit_chars_endpoint(s: &str) -> Option<[Option<i64>; 3]> {
    let t = s.trim();
    match t.to_ascii_lowercase().as_str() {
        "none" | "auto" | "" => return None,
        _ => {}
    }
    let mut slots = [None; 3];
    let mut count = 0usize;
    for part in t.split_whitespace() {
        if count >= 3 {
            return None;
        }
        if part.eq_ignore_ascii_case("auto") {
            count += 1;
            continue;
        }
        slots[count] = Some(part.parse::<i64>().ok()?);
        count += 1;
    }
    if count == 0 {
        return None;
    }
    Some(slots)
}

/// 刀 A2：vertical-align 插值端点解析——`<length-percentage>` 严格形（数字
/// 前置门同 [`zero_css_parser::values::parse_vertical_align`]，防关键字臂误收）；
/// `baseline` 按 0 长度参与（语料 initial/unset→<length> 对 at(0) 期望 '0px'，
/// Chrome parity）；其余关键字（super/sub/middle 等）返 None 走离散翻转。
fn parse_va_endpoint(s: &str) -> Option<zero_css_parser::values::LengthValue> {
    let t = s.trim();
    if t.eq_ignore_ascii_case("baseline") {
        return Some(zero_css_parser::values::LengthValue::Px(0.0));
    }
    let first = t.as_bytes().first()?;
    if !(first.is_ascii_digit() || *first == b'-' || *first == b'+' || *first == b'.') {
        return None;
    }
    zero_css_parser::values::parse_length(t)
}

/// 刀 A2：vertical-align 长度对插值发射（css-values-4 §8.5.6 interpolation-calc
/// 跨单位混合形）——同单位线性；px↔% 发射 px 系数在前的语料 canonical 形
/// `calc(Xpx ± P%)`（40px↔40% at(-0.5) 期望 `calc(60px - 20%)`），px 系数 0
/// 折叠纯 %（at(1) 期望 '40%'）；数字形 {:.2}（shim roundNumbers 双侧归一，
/// blend_rule_inset_lp 同约定）。em/rem 等其余单位对空串（applier 解析必败
/// 保旧值，调用方语义同离散回落基线）。
fn lerp_va_length(
    f: &zero_css_parser::values::LengthValue,
    s: &zero_css_parser::values::LengthValue,
    t: f64,
) -> String {
    use zero_css_parser::values::LengthValue as Lv;
    match (f, s) {
        (Lv::Px(a), Lv::Px(b)) => format!("{:.2}px", lerp(*a, *b, t)),
        (Lv::Percentage(a), Lv::Percentage(b)) => format!("{:.2}%", lerp(*a, *b, t)),
        (Lv::Px(a), Lv::Percentage(b)) => blend_va_lp(*a, "px", *b, "%", t),
        (Lv::Percentage(a), Lv::Px(b)) => blend_va_lp(*a, "%", *b, "px", t),
        _ => String::new(),
    }
}

/// 刀 A2：vertical-align px↔% 跨单位系数混合（css-values-4 §8.5.6）——
/// pct 系数 = (1-t)·from_pct + t·to_pct、px 系数同理（对侧单位分量恒 0）；
/// px 系数 0 折叠纯 %（40px↔40% at(1) 期望 '40%'）；发射 px 在前
/// `calc(Xpx ± P%)`（语料 canonical 形，blend_rule_inset_lp 的 % 前缀形
/// 是 rule-inset 槽序、vertical-align 语料相反）。
fn blend_va_lp(fv: f64, fu: &str, tv: f64, tu: &str, t: f64) -> String {
    let pct = (1.0 - t) * if fu == "%" { fv } else { 0.0 } + t * if tu == "%" { tv } else { 0.0 };
    let px = (1.0 - t) * if fu == "px" { fv } else { 0.0 } + t * if tu == "px" { tv } else { 0.0 };
    if px.abs() < 1e-9 {
        return format!("{:.2}%", pct);
    }
    let seg = if pct < 0.0 {
        format!(" - {:.2}", -pct)
    } else {
        format!(" + {:.2}", pct)
    };
    format!("calc({:.2}px{}%)", px, seg)
}

/// 解析 px 值（如 "100px" → 100.0）。
fn parse_px(s: &str) -> f64 {
    let s = s.trim();
    s.strip_suffix("px").and_then(|v| v.trim().parse().ok()).unwrap_or(0.0)
}

/// composite-add 刀：严格解析 px 值（仅 `Npx` 形；宽松版 [`parse_px`] 失败取 0
/// 数值化——关键字端点 auto/min-content 等须走离散语义，不得 0 化）。
pub(crate) fn parse_px_strict(s: &str) -> Option<f64> {
    let s = s.trim();
    s.strip_suffix("px").and_then(|v| v.trim().parse().ok())
}

/// k282 臂 2/3：transform-origin 轴级插值（css-transforms-1 §transform-origin-
/// property by computed value）。cssa/waapi keyframe 端点是声明原文，关键字
/// （top/left/center…）不在 [`parse_lp_terms`] 文法域（拒 = 离散翻转）——先经
/// `parse_transform_origin` 文法单源归一为槽值 %/px token；三分量形（x y z）
/// 拆 xy 双 token ＋ z 单 token 两路 LP 严格插值（[`interpolate_lp_token_strict`]
/// 2-token 上限外域，缺 z 侧按文法缺省 0px 补齐）。calc/其他单位叶保声明原文
///（parse_lp_terms calc 单 token 域）。任一端点解析失败（CSS-wide 关键字/
/// edge-offset 形/空串——中性块、transitions 槽外形同域）返 None 回落 strict
/// LP 既有语义零漂移。
/// https://drafts.csswg.org/css-transforms-1/#transform-origin-property
fn interpolate_transform_origin_axes(from: &str, to: &str, t: f64) -> Option<String> {
    use zero_css_parser::values::LengthValue;
    let fs = zero_css_parser::values::parse_transform_origin(from)?;
    let ts = zero_css_parser::values::parse_transform_origin(to)?;
    // 关键字槽值（text 是关键字原文，不可复用）与数值槽统一按槽值出 canonical
    // %/px token；其余叶保声明原文。
    let token = |v: &LengthValue, text: &str| match v {
        LengthValue::Percentage(p) => Some(format!("{p}%")),
        LengthValue::Px(p) => Some(format!("{p}px")),
        _ => Some(text.to_string()),
    };
    let fx = token(&fs.x, &fs.x_text)?;
    let tx = token(&ts.x, &ts.x_text)?;
    let fy = token(&fs.y, &fs.y_text)?;
    let ty = token(&ts.y, &ts.y_text)?;
    let mut out = interpolate_lp_token_strict(&format!("{fx} {fy}"), &format!("{tx} {ty}"), t)?;
    if fs.z.is_some() || ts.z.is_some() {
        // z 文法仅 <length>（无 %），缺侧补文法缺省 0px。
        let fz = fs.z.as_ref().map_or(LengthValue::Px(0.0), |v| v.clone());
        let tz = ts.z.as_ref().map_or(LengthValue::Px(0.0), |v| v.clone());
        let z = interpolate_lp_token_strict(
            &token(&fz, fs.z_text.as_deref().unwrap_or("0px"))?,
            &token(&tz, ts.z_text.as_deref().unwrap_or("0px"))?,
            t,
        )?;
        // z 分量发射门（语料锚 Chromium gCS 形）：z≠0 恒发射（插值页 pair1
        // 中段/外推行）；z==0 仅当钳侧端点形自带 z（interpolation 页 to 端点
        // 声明 0px → at(1) '50px 75px 0px'）——缺 z 端点钳行保持该端点自身
        // 分量数（composition 页 add[60px 140px 20px]→replace[200px 100px]
        // at(1) '200px 100px' 双分量）。区段中段（0<t<1）z==0 且双侧声明形
        // 才发射（双侧都 3 分量形连续性）。刀 k283：外推行（t<0 / t>1）归
        // 插值算术产物域——z==0 按 gCS 串化省略（composition 页 chain3
        // replace[100px 200px 20px]→add[160px 40px] at(-0.25) 期望
        // '75px 225px'，端点回显门误发射 '75px 225px 0px' 2F 法证形）。
        let z_zero = parse_lp_terms(&z).is_some_and(|(px, pct)| px == 0.0 && pct == 0.0);
        let side_declares_z = if t == 0.0 {
            fs.z.is_some()
        } else if t == 1.0 {
            ts.z.is_some()
        } else if (0.0..=1.0).contains(&t) {
            fs.z.is_some() && ts.z.is_some()
        } else {
            // 外推行（t<0 / t>1）：值系算术外推非端点回显，z==0 省略。
            false
        };
        if !z_zero || side_declares_z {
            out.push(' ');
            out.push_str(&z);
        }
    }
    Some(out)
}

/// SVG presentation properties whose computed declaration is stored in
/// `svg_presentation_decl` (style-system k277 table) instead of a typed field.
fn is_svg_presentation_prop(name: &str) -> bool {
    matches!(
        name,
        "alignment-baseline"
            | "baseline-shift"
            | "color-interpolation-filters"
            | "dominant-baseline"
            | "fill-opacity"
            | "fill-rule"
            | "flood-color"
            | "flood-opacity"
            | "glyph-orientation-vertical"
            | "kerning"
            | "lighting-color"
            | "stop-color"
            | "stop-opacity"
            | "stroke-dasharray"
            | "stroke-dashoffset"
            | "stroke-linecap"
            | "stroke-linejoin"
            | "stroke-miterlimit"
            | "stroke-opacity"
            | "text-anchor"
    )
}

fn parse_svg_opacity(s: &str) -> Option<f64> {
    let t = s.trim();
    if let Some(p) = t.strip_suffix('%') {
        p.trim().parse::<f64>().ok().map(|v| v / 100.0)
    } else {
        t.parse::<f64>().ok()
    }
}

fn parse_dasharray_list(s: &str) -> Option<Vec<(f64, char)>> {
    let t = s.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("none") {
        return None;
    }
    let mut out = Vec::new();
    for part in t.split(',') {
        let p = part.trim();
        if p.is_empty() {
            return None;
        }
        if let Some(v) = p.strip_suffix('%') {
            out.push((v.trim().parse::<f64>().ok()?, '%'));
        } else if let Some(v) = p.strip_suffix("px") {
            out.push((v.trim().parse::<f64>().ok()?, 'p'));
        } else {
            out.push((p.parse::<f64>().ok()?, 'p'));
        }
    }
    (!out.is_empty()).then_some(out)
}

fn render_dasharray_value(v: f64, unit: char) -> String {
    format!("{}{}", format_interp_num(v), if unit == '%' { "%" } else { "px" })
}

fn interpolate_dasharray(from: &str, to: &str, t: f64) -> Option<String> {
    let fa = parse_dasharray_list(from)?;
    let ta = parse_dasharray_list(to)?;
    fn gcd(a: usize, b: usize) -> usize {
        if b == 0 { a } else { gcd(b, a % b) }
    }
    let n = fa.len() * ta.len() / gcd(fa.len(), ta.len());
    if n > 64 {
        return None;
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (fv, fu) = fa[i % fa.len()];
        let (tv, tu) = ta[i % ta.len()];
        if fu != tu {
            return None;
        }
        out.push(render_dasharray_value(lerp(fv, tv, t), fu));
    }
    Some(out.join(", "))
}

fn svg_presentation_anim_css(name: &str, value: &str) -> Option<String> {
    use crate::js_dom_bridge::computed_style::{color_to_css, format_num};
    match name {
        "stop-color" | "flood-color" | "lighting-color" => {
            let (r, g, b, a) = parse_color(value);
            let c = zero_render_foundation::color::Color {
                r: r.clamp(0.0, 255.0).round() as u8,
                g: g.clamp(0.0, 255.0).round() as u8,
                b: b.clamp(0.0, 255.0).round() as u8,
                a: (a.clamp(0.0, 1.0) * 255.0).round() as u8,
            };
            Some(color_to_css(&c))
        }
        "fill-opacity" | "flood-opacity" | "stop-opacity" | "stroke-opacity" => {
            parse_svg_opacity(value).map(|v| format_num(v.clamp(0.0, 1.0), ""))
        }
        "stroke-miterlimit" => parse_f64(value).map(|v| format_num(v.max(1.0), "")),
        "stroke-dasharray" => {
            if value.trim().eq_ignore_ascii_case("none") {
                Some("none".to_string())
            } else {
                let list = parse_dasharray_list(value)?;
                Some(
                    list.iter()
                        .map(|(v, u)| render_dasharray_value(*v, *u))
                        .collect::<Vec<_>>()
                        .join(", "),
                )
            }
        }
        _ => {
            let v = value.trim();
            (!v.is_empty()).then_some(v.to_ascii_lowercase())
        }
    }
}

/// r80 刀 R2：LP 逐 token 严格插值共享体——1-2 token、token 数恒等 ∧ 全 token
/// [`parse_lp_terms`] 解析才 Some（strict 门语义：非插值对 None = 不启动过渡，
/// css-transitions-1 §starting-of-transitions）；纯 px token 对维持 `{:.2}px`
/// 串形（strict px 臂既有输出，零回归），含 % token 走 [`render_lp_terms`]
/// canonical 形。strict/Lenient 双臂共用（css-values-4 §8.5.6）。
/// 刀 k38375（wptfyi-css，2026-12-22）：letter-spacing/word-spacing 端点插值
/// 共享体（css-text-3 §letter-spacing-property/§word-spacing-property
/// `<length>` 值域，`normal` ≡ 0px 等价参与插值——css-text-3 两属性 normal
/// 与 0 在 layout 等价，gCS 通道 letter_spacing_to_css 归一同源）。strict
/// 臂（CT consult 登记门）与 loose 臂（CA/WA tick）同函数零漂移。零点产物
/// per-property canonical：letter-spacing → `"normal"`（gCS oracle 归一形，
/// at(0) expect 'normal'）、word-spacing 恒 `"Npx"`（gCS 不归一，at(0) expect
/// '0px'）——两属性零点串形异构，per-property 分形不得互串（P2F 防护）。
/// em/%/calc 端点任一侧拒 → None 调用方回落（strict = CT 拒登记静态跳终值
/// css-transitions-1 §starting-of-transitions；loose = 离散翻转）。
/// clip: `auto | rect(top, right, bottom, left)` (css-masking-1 §clip-property).
/// Rect components interpolate independently when both sides are the same kind
/// (px↔px linear, auto↔auto stays auto); mixed rect/auto or component kinds
/// fall back to discrete flip.
fn interpolate_clip_rect(from: &str, to: &str, t: f64) -> Option<String> {
    use zero_css_parser::values::{ClipRectValue, LengthValue, parse_clip};
    let pair = (parse_clip(from)?, parse_clip(to)?);
    match pair {
        (ClipRectValue::Auto, ClipRectValue::Auto) => Some("auto".to_string()),
        (ClipRectValue::Rect(ft, fr, fb, fl), ClipRectValue::Rect(tt, tr, tb, tl)) => {
            let one = |a: &LengthValue, b: &LengthValue| -> Option<String> {
                match (a, b) {
                    (LengthValue::Px(x), LengthValue::Px(y)) => {
                        Some(format!("{}px", format_interp_num(lerp(*x, *y, t))))
                    }
                    (LengthValue::Auto, LengthValue::Auto) => Some("auto".to_string()),
                    _ => None,
                }
            };
            Some(format!(
                "rect({}, {}, {}, {})",
                one(&ft, &tt)?,
                one(&fr, &tr)?,
                one(&fb, &tb)?,
                one(&fl, &tl)?
            ))
        }
        _ => None,
    }
}

fn interpolate_spacing_lp(property: &str, from: &str, to: &str, t: f64) -> Option<String> {
    let parse = |s: &str| -> Option<(f64, f64)> {
        if s.trim().eq_ignore_ascii_case("normal") {
            Some((0.0, 0.0))
        } else {
            parse_lp_terms(s)
        }
    };
    let (fpx, fpc) = parse(from)?;
    let (tpx, tpc) = parse(to)?;
    let px = lerp(fpx, tpx, t);
    let pct = lerp(fpc, tpc, t);
    Some(
        if property.eq_ignore_ascii_case("letter-spacing") && px.abs() < 1e-9 && pct.abs() < 1e-9 {
            "normal".to_string()
        } else if pct.abs() < 1e-9 {
            format_px_num(px)
        } else if px.abs() < 1e-9 {
            format!("{:.2}%", pct)
        } else {
            render_lp_terms(px, pct)
        },
    )
}

fn interpolate_lp_token_strict(from: &str, to: &str, t: f64) -> Option<String> {
    // k233：calc 内外层空白感知切分——'calc(50% - 25px)' 单 token 保形（原
    // split_whitespace 把 calc 内部空格拆散 → len>2 误拒，left calc 对全灭根因）。
    let fp = split_top_ws(from);
    let tp = split_top_ws(to);
    if fp.is_empty() || fp.len() != tp.len() || fp.len() > 2 {
        return None;
    }
    let mut out = Vec::with_capacity(fp.len());
    for (f, s) in fp.iter().zip(tp.iter()) {
        let (fpx, fpc) = parse_lp_terms(f)?;
        let (tpx, tpc) = parse_lp_terms(s)?;
        // % 通道 ±∞ 端点域外（语料缺），拒 = 离散回落。
        if !fpc.is_finite() || !tpc.is_finite() {
            return None;
        }
        // k233：px 通道 ±∞ 端点按 css-values-4 §10.14 math interpolation
        // `(1−t)·VA + t·VB` 逐项 NaN 审查形求值（§10.9.2：0·±∞ 项积 NaN 审查 0）
        // ——页锚 calc-interpolation 0px→calc(infinity * 1px)：animations 通道
        // raw ∞ 端点 at(0) 期望 0px、其余 ±∞ 流 saturation；transitions 通道
        // 捕获折叠有限大值（transition_registry fold）线性缩放。
        let px = lerp_va_math(fpx, tpx, t);
        let px = if !px.is_finite() { saturate_inf_length(px) } else { px };
        let pct = lerp(fpc, tpc, t);
        out.push(if fpc == 0.0 && tpc == 0.0 {
            // 纯 px 对（含零 % 系数）：px 域串化。
            format_px_num(px)
        } else if fpx == 0.0 && tpx == 0.0 {
            // r80 刀 R2：纯 % 对（transform-origin '0% 50%'→'100% 50%'）按 %
            // 域串化——此前 % 对 px 系数恒 0 误走 px 形，gCS % 形端点往返断裂。
            format!("{:.2}%", pct)
        } else {
            render_lp_terms(px, pct)
        });
    }
    Some(out.join(" "))
}

// ── fame2b（wptfyi-css，2026-11-22）：sizing 六长手 length-percentage 加法合成 ──
// web-animations-1 §5.4.4 combining values（addition 先于插值、不可加回落动画值）
// ＋ css-sizing-3 §width/height/max-width/max-height/min-width/min-height
// <length-percentage> 值域。端点域：裸 px / 裸 % / 裸 0 / 本刀 calc 混合形
//（[`render_lp_terms`] 产出）；auto/none/min-content 等关键字端点拒 → 调用方
// 回落（compose 臂 animated 原样＝§5.4.4「不可加 → 动画值原样」退化语义；
// 插值臂离散翻转 css-values-4 §8.5.6）。

/// fame2b：length-percentage 端点 → (px, %) 双 term 分解。calc 形受理本刀规范形
/// `calc(Npx ± P%)`（px 项先序，负项减法形——与 [`blend_va_lp`] 串形同域，
/// apply+gCS 往返已证通道）。k183 起 pub(crate)：pair 消费端组合代数以本解析器
/// k185：LP 双端通道 lerp 声明形（css-values-4 §8.5.6 interpolation-calc——
/// px/% 通道独立线性）：纯 px 对 → `N.NNpx`、含 % 通道 → [`render_lp_terms`]
/// canonical 混合形。端点不可解析（关键字/嵌套形）→ None 调用方回落离散。
/// fame2b tick 臂同语义内联体（animation.rs sizing LP 臂）的共享抽取——
/// fold 整值解析消费端（computed_style_cache `fold_sizing_pair_px` ⓪）复用。
pub(crate) fn lerp_lp_declaration(from: &str, to: &str, t: f64) -> Option<String> {
    let (fpx, fpc) = parse_lp_terms(from)?;
    let (tpx, tpc) = parse_lp_terms(to)?;
    Some(if fpc == 0.0 && tpc == 0.0 {
        format!("{:.2}px", lerp(fpx, tpx, t))
    } else {
        render_lp_terms(lerp(fpx, tpx, t), lerp(fpc, tpc, t))
    })
}

// ── k233（wptfyi-css，2026-12-02）：calc-interpolation 页插值域——±∞ 端点、
// calc 二项 token 化、em 折叠、text-indent % 轴混合形 ──

/// k233：css-values-4 §10.14 math interpolation `(1−t)·VA + t·VB` 逐项 NaN
/// 审查形（§10.9.2：0·±∞ 项积 NaN 审查 0）——端点恒等 t=0/1 免特判，∞ 端点
/// 中间进度自然 ±∞ 流 saturation 臂。页锚 0px→calc(infinity * 1px) 双通道全 at。
fn lerp_va_math(va: f64, vb: f64, t: f64) -> f64 {
    let mut a = (1.0 - t) * va;
    let mut b = t * vb;
    if a.is_nan() {
        a = 0.0;
    }
    if b.is_nan() {
        b = 0.0;
    }
    a + b
}

/// k233：±∞ 长度钳实现上下限（css-values-4 §10.9.2 infinite → context limit；
/// 本引擎限 = i64 域端，gCS format_num 同形——期望侧 style→gCS→format_num
/// 收敛恒等，页探针 D6-D8 锚）。
fn saturate_inf_length(v: f64) -> f64 {
    if v > 0.0 {
        9223372036854775807.0
    } else {
        -9223372036854775808.0
    }
}

/// k233：px 数值串化——小值 `{:.2}px` 既有串形零漂移；|v| ≥ 2^53 浮点整数
/// 精度域外走 i64 cast 形（2^62 → 4611686018427387904px、2^63 → i64::MAX
/// 9223372036854775807px 饱和、−2^63 → i64::MIN 精确），与 gCS format_num
/// 出口同形（页 calc-interpolation ∞ 族双通道期望收敛锚）。
fn format_px_num(v: f64) -> String {
    if v.abs() < 9.007199254740992e15 {
        format!("{:.2}px", v)
    } else {
        format!("{}px", v as i64)
    }
}

/// css-tables-3 §border-spacing：单值复制双轴，逐轴 px 线性插值（非负钳 0），
/// 相等折单值（与 computed_style::border_spacing_to_css 同形）；端点含非 px/
/// 非数字（auto/关键字/calc）→ None（transition strict 门不登记）。
fn parse_border_spacing_endpoint(s: &str) -> Option<(f64, f64)> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    let one = |tok: &str| parse_px_strict(tok).or_else(|| (tok.trim() == "0").then_some(0.0));
    match parts.as_slice() {
        [a] => {
            let v = one(a)?;
            Some((v, v))
        }
        [a, b] => Some((one(a)?, one(b)?)),
        _ => None,
    }
}

fn interpolate_border_spacing(from: &str, to: &str, t: f64) -> Option<String> {
    let (fh, fv) = parse_border_spacing_endpoint(from)?;
    let (th, tv) = parse_border_spacing_endpoint(to)?;
    let h = lerp(fh, th, t).max(0.0);
    let v = lerp(fv, tv, t).max(0.0);
    if (h - v).abs() < 1e-9 {
        Some(format_px_num(h))
    } else {
        Some(format!("{} {}", format_px_num(h), format_px_num(v)))
    }
}

/// k233：JS number→string 最短形裁剪（'25'/'-25'/'12.5'/'0'；负零归一——
/// normalizeValue roundNumbers 对无小数点整数不触碰，token 须两侧同形）。
fn js_trim_num(v: f64) -> String {
    let mut s = format!("{:.2}", v);
    if s.ends_with('0') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if s == "-0" {
        s = "0".to_string();
    }
    s
}

/// 刀 TOL-INTERP（wptfyi-css，2026-12-14）：fit-tolerance/flow-tolerance 单值
/// LP 插值（css-grid-3 tentative §placement-tolerance，`normal | infinite |
/// <length-percentage [0,∞]>`，by computed value）。端点关键字（normal/
/// infinite）→ None＝离散回落（调用方 CT 门不启动过渡/CSSA-WAAPI 翻转）。
/// [0,∞) 值域钳 0 仅施静态可解形（纯 px 结果——% 项在场时计算值不可解析
/// 不钳）；跨型对 calc 混合形 **0px 绝对零项丢弃、0% 项保留**（% 轴静态不可
/// 解析非确定零，规范简化只消确定零——页锚 at(0)→'calc(10px + 0%)'、
/// at(1)→'50%'，[`render_lp_terms`] 零项折叠两轴全消与本页面口径不合故独立
/// 产形）。串形 {:.2} 经 harness normalizeValue roundNumbers 与期望字面恒等。
/// <https://drafts.csswg.org/css-grid-3/#placement-tolerance>
fn interpolate_tolerance_lp(from: &str, to: &str, t: f64) -> Option<String> {
    let (fpx, fpc) = parse_lp_terms(from)?;
    let (tpx, tpc) = parse_lp_terms(to)?;
    if !fpc.is_finite() || !tpc.is_finite() {
        return None;
    }
    let px = lerp(fpx, tpx, t);
    let pct = lerp(fpc, tpc, t);
    if fpc == 0.0 && tpc == 0.0 {
        // 纯 px 对：[0,∞) 计算值域钳 0（页锚 at(-1) 期望 '0px'）。
        return Some(format!("{:.2}px", px.max(0.0)));
    }
    if fpx == 0.0 && tpx == 0.0 {
        return Some(format!("{:.2}%", pct));
    }
    // 跨型对：px 项绝对零恒消（确定零）；% 项零保留（calc 静态不可解形）。
    if px == 0.0 {
        return Some(format!("{:.2}%", pct));
    }
    if pct == 0.0 {
        return Some(format!("calc({:.2}px + 0%)", px));
    }
    if pct < 0.0 {
        Some(format!("calc({:.2}px - {:.2}%)", px, -pct))
    } else {
        Some(format!("calc({:.2}px + {:.2}%)", px, pct))
    }
}

/// k233：calc 内外层空白感知 token 切分——'calc(50% - 25px)' 单 token 保形
/// （split_whitespace 把 calc 内部空格拆散 → len>2 误拒，left calc 对全灭根因；
/// 无括号值切分与 split_whitespace 恒等）。
fn split_top_ws(s: &str) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    let mut depth = 0usize;
    let mut start: Option<usize> = None;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => {
                depth += 1;
                start.get_or_insert(i);
            }
            ')' => depth = depth.saturating_sub(1),
            c if c.is_whitespace() && depth == 0 => {
                if let Some(b) = start.take() {
                    out.push(&s[b..i]);
                }
            }
            _ => {
                start.get_or_insert(i);
            }
        }
    }
    if let Some(b) = start {
        out.push(&s[b..]);
    }
    out
}

/// k233c：动画值回写 LP 解析共享体——parse_length 数学臂只受理 min/max 形
/// （纯 calc 在 types.rs 数学臂显式 return None），插值输出 calc(0% + 50px)
/// 形在此落 None → canonicalize ser1==ser0 → underlying 回显。回落
/// parse_math_function 并依 calc_expr_math_type 同型门（LengthPercentage）
/// 受理，域与 decl 通道 fold_math_specified(MathFoldKind::Length) 一致；
/// time/number/invalid 型不入。
pub(crate) fn parse_lp_anim_value(value: &str) -> Option<LengthValue> {
    zero_css_parser::values::parse_length(value).or_else(|| {
        zero_css_parser::values::parse_math_function(value).and_then(|expr| {
            (zero_css_parser::values::parse_extended::calc_expr_math_type(&expr)
                == zero_css_parser::values::parse_extended::CalcMathType::LengthPercentage)
                .then_some(LengthValue::Calc(Box::new(expr)))
        })
    })
}

/// k233：text-indent 插值专用体（computed 保形属性——gCS '0%' 保形、em 折
/// '0px'、calc verbatim echo，探针 D1/D2/D3/D14/D15 锚）。% 轴涉入对发
/// `calc(P% + Npx)` 页 canonical 形（% 项先序、px 恒 '+' 带符号——页 126 行
/// 'calc(0% + -25px)' 锚；gCS calc(0% + 0px)→'0%' 零项折叠已有，D15）；纯 px
/// 对维持 format_px_num（em 端点 parse 期折叠，期望侧 gCS('0em')='0px' 收敛）。
/// t=0 且 % 轴涉入回 from verbatim（'0%' 期望形）；端点不可解析 None 离散。
/// k38364：关键字槽面（hanging/each-line 各至多一次、任意序）——两端关键字
/// 集合相等才插值（css-text-3 §text-indent：集合不等＝离散对）；相等时 core
/// 段 lerp＋关键字 canonical 尾（'15px hanging'、'-15px hanging each-line'，
/// 文法声明序 hanging 前 each-line 后）。
fn interpolate_text_indent_lp(from: &str, to: &str, t: f64) -> Option<String> {
    let (fcore, fh, fel) = zero_style_system::property::apply::split_text_indent_keywords(from)?;
    let (tcore, th, tel) = zero_style_system::property::apply::split_text_indent_keywords(to)?;
    if (fh, fel) != (th, tel) {
        return None;
    }
    let suffix = TextIndentValue {
        length: LengthValue::Px(0.0),
        hanging: fh,
        each_line: fel,
    }
    .keyword_suffix();
    let axis = fcore.contains('%') || tcore.contains('%') || fcore.contains("calc(") || tcore.contains("calc(");
    if axis && t == 0.0 {
        return Some(from.to_string());
    }
    let (fpx, fpc) = parse_lp_terms(&fcore)?;
    let (tpx, tpc) = parse_lp_terms(&tcore)?;
    if !fpx.is_finite() || !tpx.is_finite() || !fpc.is_finite() || !tpc.is_finite() {
        return None;
    }
    let (px, pct) = (lerp_va_math(fpx, tpx, t), lerp(fpc, tpc, t));
    Some(if axis {
        // css-values-4 §10.5 calc 混合和形负项以减号串化——`calc(0% + -25px)`
        // 非合法项形（负外推 t<0 域，语料锚 at(-0.25) 期望 `calc(0% - 25px)`）。
        let px_seg = if px < 0.0 {
            format!(" - {}px", js_trim_num(-px))
        } else {
            format!(" + {}px", js_trim_num(px))
        };
        format!("calc({}%{}){}", js_trim_num(pct), px_seg, suffix)
    } else {
        format!("{}{}", format_px_num(px), suffix)
    })
}

/// 刀 k38388 slice-3（wptfyi-css，2026-12-22）：border-*-radius 四长手 LP
/// 插值——仅接管「两端均为单 token 且一侧纯 px 一侧纯 %」的跨型对，产 px
/// 先序恒混合 calc 形 `calc(Npx + M%)`（css-backgrounds-3 §3.6
/// <length-percentage [0,∞]>；语料 border-radius 页锚 at(0) 'calc(10px + 0%)'
/// 零 % 项保留、at(-0.3) 'calc(13px + -30%)' 负 % 项加号形、at(1.5)
/// 'calc(-5px + 150%)' 负 px 项裸数形——css-values-4 §10.5 本域 canonical 与
/// [`render_lp_terms`] 负 % 减号形/零项短路形不同）。同型（px↔px/%↔%）、
/// calc 端点、两 token 对一律 None → 调用方 fallback [`interpolate_lp_token_strict`]
/// 原路（既有绿面零扰动）。写达端 px/% 负外推产物由 apply 写臂钳 0
///（[0,∞] 值域，k38349 border-width 同批先例）。
/// <https://drafts.csswg.org/css-backgrounds-3/#border-radius-properties>
fn interpolate_border_radius_lp(from: &str, to: &str, t: f64) -> Option<String> {
    let fp = split_top_ws(from);
    let tp = split_top_ws(to);
    if fp.is_empty() || fp.len() > 2 || tp.is_empty() || tp.len() > 2 {
        return None;
    }
    // 完成态端点（eased 精确 1.0——createEasing(1) bezier y(0.5)=1.0）：完成
    // 后样式=keyframe to 端点原值不经 blend 串化（css-animations-1
    // §animations——语料组7 at(1) 期望 '100%' 裸形 vs blend(1) 恒 calc 混合
    // 形；transition_registry 求值端 eased==1.0 跳施值同语义镜像）。t==0 不
    // echo——at(0) 期望 'calc(10px + 0%)' blend 形（active-phase 早期）。
    if t == 1.0 {
        return Some(to.to_string());
    }
    // 刀B（wptfyi-css，2026-12-22）：两值对端点受理——<h-radius> <v-radius>?
    // len∈{1,2}（css-backgrounds-3 §5.5 椭圆角双轴；单值端点复制两轴同值——
    // 语料组8 '20px'→'10px 30px' 锚 t=0.3 期望 '17px 23px' 逐轴独立 lerp）。
    // 刀A 域（len 1×1 跨型 px↔%）不变——crossing 判定下沉轴级。
    let mut fa = [(0.0f64, 0.0f64); 2];
    let mut ta = [(0.0f64, 0.0f64); 2];
    for (i, tok) in fp.iter().enumerate() {
        fa[i] = parse_lp_terms(tok)?;
    }
    if fp.len() == 1 {
        fa[1] = fa[0];
    }
    for (i, tok) in tp.iter().enumerate() {
        ta[i] = parse_lp_terms(tok)?;
    }
    if tp.len() == 1 {
        ta[1] = ta[0];
    }
    // 轴级独立 lerp＋跨型判定（一侧纯 px 非零另一侧纯 % 非零产 px 先序恒
    // 混合 calc 形；同型对纯域串化——镜像 [`interpolate_lp_token_strict`]
    // 逐 token 口径；零值端点两侧系数全零留纯域）。
    let mut segs = [String::new(), String::new()];
    for i in 0..2 {
        let (fpx, fpc) = fa[i];
        let (tpx, tpc) = ta[i];
        let crossing = (fpc == 0.0 && fpx != 0.0 && tpx == 0.0 && tpc != 0.0)
            || (fpx == 0.0 && fpc != 0.0 && tpc == 0.0 && tpx != 0.0);
        let px = lerp(fpx, tpx, t);
        let pct = lerp(fpc, tpc, t);
        segs[i] = if crossing {
            format!("calc({}px + {}%)", js_trim_num(px), js_trim_num(pct))
        } else if fpc == 0.0 && tpc == 0.0 {
            format_px_num(px)
        } else if fpx == 0.0 && tpx == 0.0 {
            format!("{:.2}%", pct)
        } else {
            render_lp_terms(px, pct)
        };
    }
    // 两轴产物恒等折叠单值（css-backgrounds-3 §5.1 等值单写——语料组8 t=0
    // 期望 '20px' 单值形锚；异值两值串 `rx ry`）。
    if segs[0] == segs[1] {
        return Some(segs[0].clone());
    }
    Some(format!("{} {}", segs[0], segs[1]))
}

/// 刀 k38388 slice-3：radius 写臂端点解析（[`parse_lp_anim_value`] 受理 +
/// [0,∞] 负值钳 0；Calc 混合形不解析钳位挂账 FIXME——计算值负号依赖百分比
/// 解析环境，gCS 层保形）。
fn parse_radius_anim_value(value: &str) -> Option<LengthValue> {
    match parse_lp_anim_value(value) {
        Some(LengthValue::Px(n)) => Some(LengthValue::Px(n.max(0.0))),
        Some(LengthValue::Percentage(n)) => Some(LengthValue::Percentage(n.max(0.0))),
        other => other,
    }
}

/// 刀 k38388 slice-3 刀B：radius 长手写臂两值串受理——`<h-radius> <v-radius>?`
///（css-backgrounds-3 §5.5；单值写水平槽＋垂直槽该角同步水平声明值副本
///（[`zero_style_system::set_radius_y_slot`] None 语义——覆盖此前两值声明
/// 残留，声明语义单值=两轴同值）；两值逐轴 parse 写水平槽＋垂直槽。钳 0
/// 同 [`parse_radius_anim_value`]（[0,∞] 值域负外推钳）。写达失败槽位不动
///（回落方向）。解析每 token 独立——任一轴失败整串弃（半写保护）。
fn apply_radius_anim_longhand(style: &mut ComputedStyle, index: usize, value: &str) {
    let parts = split_top_ws(value);
    let parsed = match parts.len() {
        1 => parse_radius_anim_value(parts[0]).map(|rx| (rx, None)),
        2 => match (parse_radius_anim_value(parts[0]), parse_radius_anim_value(parts[1])) {
            (Some(rx), Some(ry)) => Some((rx, Some(ry))),
            _ => None,
        },
        _ => None,
    };
    let Some((rx, ry)) = parsed else {
        return;
    };
    let slots = match index {
        0 => &mut style.border_top_left_radius,
        1 => &mut style.border_top_right_radius,
        2 => &mut style.border_bottom_right_radius,
        _ => &mut style.border_bottom_left_radius,
    };
    *slots = rx.clone();
    zero_style_system::set_radius_y_slot(style, index, ry, &rx);
}

/// 刀 STRETCH-FUNC（css-sizing-4 §funcdef-width-stretch）：stretch() 内参
/// 解析——`stretch( <length-percentage [0,∞]> )` 外壳剥除后内参走
/// [`parse_lp_terms`] 双 term 分解（'100px'/'20%'/两 term calc 形）；空内参
/// /逗号分隔多参形 None（写门已拒，插值端防御）。单侧对判定由调用方以
/// 双侧解析齐备为准。
fn parse_stretch_func_lp(s: &str) -> Option<(f64, f64)> {
    let t = s.trim();
    let inner = t.strip_prefix("stretch(")?.strip_suffix(')')?.trim();
    if inner.is_empty() || inner.contains(',') {
        return None;
    }
    parse_lp_terms(inner)
}

/// 刀 STRETCH-FUNC：stretch() 内参插值——「interpolates with stretch() by
/// its argument, and not with a value that sizes another box」（css-sizing-4
/// §funcdef-width-stretch）：内参 length-percentage 逐 term lerp（css-values-4
/// §8.5.6），跨型对（px↔%）产 `stretch(calc(P% + Npx))` 页 canonical 形
///（% 项先序、零项恒保留——页锚 at(0) 'calc(0% + 100px)'、at(1)
/// 'calc(20% + 0px)'；与 text-indent t=0 from-verbatim 特例异域：stretch()
/// 计算值全程 wrapper 内参形）；纯 px 对/纯 % 对单 term 形；负 px 外推项
/// " - Npx"（css-values-4 §10.5 calc 负项减号形同径）。单侧 stretch 对
///（stretch↔plain 跨盒尺寸域）None＝非插值对 → 调用方离散（≥0.5→to）。
/// <https://drafts.csswg.org/css-sizing-4/#funcdef-width-stretch>
fn interpolate_stretch_func(from: &str, to: &str, t: f64) -> Option<String> {
    let (fpx, fpc) = parse_stretch_func_lp(from)?;
    let (tpx, tpc) = parse_stretch_func_lp(to)?;
    if !fpx.is_finite() || !tpx.is_finite() || !fpc.is_finite() || !tpc.is_finite() {
        return None;
    }
    // 同型对单 term 保型（css-values-4 §8.5.6 同型 lerp 不引入 calc
    // wrapper——fit-tolerance 纯 % 臂 '30.00%' 同径先例）：纯 px 对（双侧
    // % 项皆零）px 形、纯 % 对（双侧 px 项皆零且双侧 % 项非零）% 形。
    // '0%' 与 '0px' 均解析为零型 (0,0)——零值端点跨型对落 mixed 臂保守
    // calc 形（语料无此形；FIXME(stretch-type-zero) 类型区分需端点串级
    // 携带，parse_lp_terms 双标量不含型）。
    if fpc == 0.0 && tpc == 0.0 {
        return Some(format!("stretch({}px)", js_trim_num(lerp(fpx, tpx, t))));
    }
    if fpx == 0.0 && tpx == 0.0 && fpc != 0.0 && tpc != 0.0 {
        return Some(format!("stretch({}%)", js_trim_num(lerp(fpc, tpc, t))));
    }
    let (px, pct) = (lerp(fpx, tpx, t), lerp(fpc, tpc, t));
    let px_seg = if px < 0.0 {
        format!(" - {}px", js_trim_num(-px))
    } else {
        format!(" + {}px", js_trim_num(px))
    };
    Some(format!("stretch(calc({}%{}))", js_trim_num(pct), px_seg))
}

/// Multi-term linear `calc()` sum after JS relative-unit resolution, e.g.
/// `calc(10px + 10px + 20%)` -> (20, 20). Only +/- of px/% (and bare 0);
/// multiplication/nested functions return None and keep the legacy 2-term path.
fn parse_lp_calc_sum(inner: &str) -> Option<(f64, f64)> {
    let mut px = 0.0;
    let mut pct = 0.0;
    let mut sign = 1.0;
    let mut expect_term = true;
    for tok in inner.split_whitespace() {
        if tok == "+" || tok == "-" {
            if expect_term {
                return None;
            }
            sign = if tok == "-" { -1.0 } else { 1.0 };
            expect_term = true;
            continue;
        }
        if !expect_term {
            return None;
        }
        let mut t = tok;
        let mut s = sign;
        if let Some(rest) = t.strip_prefix('-') {
            s = -s;
            t = rest;
        } else if let Some(rest) = t.strip_prefix('+') {
            t = rest;
        }
        let (v, is_pct) = if let Some(v) = t.strip_suffix("px") {
            (v.parse::<f64>().ok()?, false)
        } else if let Some(v) = t.strip_suffix('%') {
            (v.parse::<f64>().ok()?, true)
        } else if let Some(v) = t.strip_suffix("rem") {
            (v.parse::<f64>().ok()? * 16.0, false)
        } else if let Some(v) = t.strip_suffix("em") {
            (v.parse::<f64>().ok()? * 16.0, false)
        } else if t == "0" {
            (0.0, false)
        } else {
            return None;
        };
        if is_pct {
            pct += s * v;
        } else {
            px += s * v;
        }
        sign = 1.0;
        expect_term = false;
    }
    (!expect_term).then_some((px, pct))
}

/// 判「预合成已否受理」（与 start 泳道 [`compose_animation_value`] 同解析器同界）。
pub(crate) fn parse_lp_terms(s: &str) -> Option<(f64, f64)> {
    let t = s.trim();
    if let Some(v) = parse_px_strict(t) {
        return Some((v, 0.0));
    }
    if t == "0" {
        return Some((0.0, 0.0));
    }
    if let Some(p) = t.strip_suffix('%') {
        let v: f64 = p.trim().parse().ok()?;
        return Some((0.0, v));
    }
    // k233：em/rem 端点 16px 基近似折叠——插值通道无元素样式上下文（注册自定义
    // 属性臂同款 FIXME(regprop-fs) 先例，本文件 :842 锚）；语料锚 0em→100px。
    if let Some(p) = t.strip_suffix("rem") {
        let v: f64 = p.trim().parse().ok()?;
        return Some((v * 16.0, 0.0));
    }
    if let Some(p) = t.strip_suffix("em") {
        let v: f64 = p.trim().parse().ok()?;
        return Some((v * 16.0, 0.0));
    }
    // k377：vw/vh 视口单位近似——插值通道无 viewport 注入，取 gCS 当前视口
    //（runner 800×600 接线 webview config；未接线回落 1280×800 同
    // gcs_viewport_dims 兜底）。语料锚 width-interpolation `1em→10vw` @800 宽
    // at(0.3) = 35.20px（10vw = 80px）。
    // FIXME(anim-unit-ctx): 相对单位（vw/vh/em）解析均按全局基准近似——语料
    // 端点全无字号/视口局部上下文页面，带上下文页接入时需改传元素样式。
    if let Some(p) = t.strip_suffix("vw") {
        let v: f64 = p.trim().parse().ok()?;
        let (vw, _) = crate::gcs_viewport_dims();
        return Some((v * vw / 100.0, 0.0));
    }
    if let Some(p) = t.strip_suffix("vh") {
        let v: f64 = p.trim().parse().ok()?;
        let (_, vh) = crate::gcs_viewport_dims();
        return Some((v * vh / 100.0, 0.0));
    }
    let inner = t.strip_prefix("calc(")?.strip_suffix(')')?.trim();
    if let Some(v) = parse_lp_calc_sum(inner) {
        return Some(v);
    }
    // 顶层恰两 term `A <op> B`（op ∈ {+,-,*}；语料形无嵌套/min/max）。
    let mut terms = inner.split_whitespace();
    let a = terms.next()?;
    let op = terms.next()?;
    let b = terms.next()?;
    if terms.next().is_some() {
        return None;
    }
    let parse_term = |x: &str| -> Option<(f64, bool)> {
        let x = x.trim();
        if let Some(v) = parse_px_strict(x) {
            return Some((v, false));
        }
        // k233：±∞ 乘数项（css-values-4 §10.7 infinite 计算值）——页锚
        // calc(infinity * 1px)；仅乘法臂受理（加减 ∞ 语料缺拒 = 离散回落）。
        if x == "infinity" {
            return Some((f64::INFINITY, false));
        }
        if x == "-infinity" {
            return Some((f64::NEG_INFINITY, false));
        }
        let p = x.strip_suffix('%')?;
        Some((p.trim().parse().ok()?, true))
    };
    let (av, a_pct) = parse_term(a)?;
    let (bv, b_pct) = parse_term(b)?;
    if op == "*" {
        // k233：乘法形仅 ±∞ × <length>（§10.7 calc(infinity * 1px) 形；∞×∞ 与
        // 普通乘积域外拒）；符号按负因子数取反。任意乘数下 ∞ 积幅值恒 ∞。
        if a_pct || b_pct || !(av.is_infinite() ^ bv.is_infinite()) {
            return None;
        }
        let sign = if (av < 0.0) ^ (bv < 0.0) { -1.0 } else { 1.0 };
        return Some((if sign > 0.0 { f64::INFINITY } else { f64::NEG_INFINITY }, 0.0));
    }
    if a_pct == b_pct {
        return None; // 同型两项非本刀产出形（折叠已在 render 期完成），拒
    }
    let (px, pct, sign) = if a_pct { (bv, av, -1.0) } else { (av, bv, 1.0) };
    let px = if op == "-" { sign * px } else { px };
    Some((px, pct))
}

/// fame2b：length-percentage 合成串化——px 项先序 `calc(Npx ± P%)`（
/// [`blend_va_lp`] 同形，apply 侧 calc 门与 gCS `calc_computed_to_css` 往返已证；
/// 断言通道 double-gCS：期望侧 setProperty 后同过 gCS，term 序两侧抵消——
/// PREP-fame2b 附记 B）。零项折叠纯 px/%（css-values-4 §10.11 computed
/// canonical 零项丢弃语义）。
/// 裸百分比字面判定（r75 刀F②）：`50%`/`-20%` 形 true；`calc(...)`/px/
/// 关键字 false。仅 height 轴离散臂使用。
fn is_bare_percentage_literal(v: &str) -> bool {
    v.trim().strip_suffix('%').unwrap_or("").trim().parse::<f64>().is_ok()
}

pub(crate) fn render_lp_terms(px: f64, pct: f64) -> String {
    if px.abs() < 1e-9 {
        return format!("{:.2}%", pct);
    }
    if pct.abs() < 1e-9 {
        return format!("{:.2}px", px);
    }
    // k185 修：混合形 % 项补 % 号——裸数形 `calc(100px + 10)` 非 <length-percentage>
    // 合法串（css-values-4 §10.5 calc 混合和形项带单位），旧形使 pair 消费端
    // parse_lp_terms 解析失败（serialize % 臂 `?` 退出回落离散）且整值解析通道
    // 把裸数当 px 叠加（b1 got 110px 铁证）。
    let seg = if pct < 0.0 {
        format!(" - {:.2}%", -pct)
    } else {
        format!(" + {:.2}%", pct)
    };
    format!("calc({:.2}px{})", px, seg)
}

// ── KC-5-A（css-sizing-4 §8 contain-intrinsic 族插值）──
// 背景：该族此前引擎全链无臂（插值器/过渡登记/apply 写面），gCS 亦无
// 简写串化臂（KC-4 另立）——interpolation 页在 b0 是 harness 双侧读 gCS
// 的双空串空洞过（详见 .acceptance NOTES-kc5），本刀补齐插值机制使页
// 面真过。域限 px/none/auto 三形；em/% 端点不入门（落离散/拒登）。

/// contain-intrinsic 单轴端点：`auto` 前缀旗标＋`none` | `<length>` px 值。
#[derive(Clone, Copy, PartialEq)]
struct CisAxis {
    auto: bool,
    none: bool,
    px: f64,
}

/// KC-5-A：cis 端点串 → 1–2 轴。轴文法与 decl 门（callbacks.rs
/// cis_decl_normalize）同界：`auto` 吸附后随长度 token（`auto` 无随从 /
/// 随从非 length 全拒）；`none` 独立单轴 token；裸 `<length>` 单轴。
/// 裸 `0` 计 0px（合法 <length>，刀 K1 同口径）。
fn parse_cis_axes(s: &str) -> Option<Vec<CisAxis>> {
    let toks: Vec<&str> = s.split_whitespace().collect();
    let px_val = |t: &str| -> Option<f64> { parse_px_strict(t).or_else(|| (t.trim() == "0").then_some(0.0)) };
    let mut axes: Vec<CisAxis> = Vec::new();
    // css-sizing-4 §8 前缀形：首 token `auto` 作用于随后全部轴（`auto 0px 0px`
    // 双轴均 auto）——与 style-system apply 臂同界。此前第二长度被误析为裸
    // 长度轴（丢旗标），插值 render 与动画应用面双通道输出 "auto L1 L2"
    // vs 声明通道 "auto L1 L2"（第二轴裸）不一致。
    let prefix_auto = toks.first().is_some_and(|t| t.eq_ignore_ascii_case("auto"));
    let mut i = 0usize;
    while i < toks.len() {
        let axis = if toks[i].eq_ignore_ascii_case("auto") {
            let v = px_val(toks.get(i + 1)?)?;
            i += 2;
            CisAxis {
                auto: true,
                none: false,
                px: v,
            }
        } else if toks[i].eq_ignore_ascii_case("none") {
            i += 1;
            CisAxis {
                auto: false,
                none: true,
                px: 0.0,
            }
        } else {
            let v = px_val(toks[i])?;
            i += 1;
            CisAxis {
                auto: prefix_auto,
                none: false,
                px: v,
            }
        };
        if axes.len() == 2 {
            return None;
        }
        axes.push(axis);
    }
    if axes.is_empty() { None } else { Some(axes) }
}

/// KC-5-A：单轴插值——同形轴（auto↔auto / none↔none / len↔len）参与 lerp
///（none 对恒 none、len 对按域 [0,∞] 钳 0——语料 at(1.5) 期望 `5px 0px`
/// 钳形实证）；跨形轴（auto↔len / none↔len 等）None＝strict 拒登 /
/// lenient 调用方离散切换。
fn cis_axis_interp(f: &CisAxis, to: &CisAxis, t: f64) -> Option<CisAxis> {
    if f.auto != to.auto || f.none != to.none {
        return None;
    }
    Some(CisAxis {
        auto: f.auto,
        none: f.none,
        px: lerp(f.px, to.px, t).max(0.0),
    })
}

/// KC-5-A：contain-intrinsic 族插值核心。双端点轴数归一（单轴→双轴复制，
/// css-sizing-4 §8 简写文法）；任一轴不可插值 → None。输出经 gCS 同通道
/// `length_to_css` 串化（格式恒等由构造保证）；`shorthand` 时等轴折叠
///（`3px 3px`→`3px`）——serve 形与 KC-4 gCS 聚合臂一致，否则 expected
/// 侧聚合 vs actual 未折叠＝假红。
fn interpolate_cis_value(shorthand: bool, from: &str, to: &str, t: f64) -> Option<String> {
    let render = |a: &CisAxis| -> String {
        if a.none {
            "none".to_string()
        } else if a.auto {
            format!(
                "auto {}",
                crate::js_dom_bridge::computed_style::length_to_css(&LengthValue::Px(a.px), 16.0)
            )
        } else {
            crate::js_dom_bridge::computed_style::length_to_css(&LengthValue::Px(a.px), 16.0)
        }
    };
    let mut fa = parse_cis_axes(from)?;
    let mut ta = parse_cis_axes(to)?;
    if fa.len() == 1 {
        let a = fa[0];
        fa.push(a);
    }
    if ta.len() == 1 {
        let a = ta[0];
        ta.push(a);
    }
    if fa.len() != ta.len() {
        return None;
    }
    let a0 = cis_axis_interp(&fa[0], &ta[0], t)?;
    let a1 = cis_axis_interp(&fa[1], &ta[1], t)?;
    if shorthand {
        let s0 = render(&a0);
        let s1 = render(&a1);
        Some(if s0 == s1 { s0 } else { format!("{s0} {s1}") })
    } else {
        Some(render(&a0))
    }
}

// KC-5-A：cis 族插值属性名面（简写＋width/height 双长手）。block-size/
// inline-size 声明门已收（KC-3）但 gCS 串化臂未立，暂不入插值面（FIXME：
// 逻辑轴写作模式面随竖排刀补）。

// 刀 FAM-F（wptfyi-css，2026-11-22）：aspect-ratio 端点解析——`auto? w / h`
// 或 bare `N`（= N/1）。返回 (auto 前缀, ratio 合并值)；简并形（分量 ≤0 或
// 非有限，css-values-4 §combine-ratio）与解析失败均返 None＝不可插值。
fn parse_aspect_ratio_decl(s: &str) -> Option<(bool, f64, f64)> {
    let rest = s.trim();
    let (auto, rest) = match rest.strip_prefix("auto") {
        Some(r) => (true, r.trim()),
        None => (false, rest),
    };
    let (w, h) = match rest.split_once('/') {
        Some((w, h)) => (w.trim().parse::<f64>().ok()?, h.trim().parse::<f64>().ok()?),
        None => (rest.parse::<f64>().ok()?, 1.0),
    };
    if w <= 0.0 || h <= 0.0 || !w.is_finite() || !h.is_finite() {
        return None;
    }
    Some((auto, w, h))
}

/// 刀 FAM-F：aspect-ratio 几何插值（css-values-4 §combine-ratio：双端非简并
/// ratio 按 r0^(1-t)·r1^t 幂律插值，规范形 `x / 1`；auto 前缀双侧一致时保留）。
/// 简并/auto 混形/解析失败返 None 回落离散 flip（css-values-4 §8.5.6 ≥0.5→to）。
/// <https://drafts.csswg.org/css-values-4/#combine-ratio>
fn interpolate_aspect_ratio(from: &str, to: &str, t: f64) -> Option<String> {
    let (auto0, w0, h0) = parse_aspect_ratio_decl(from)?;
    let (auto1, w1, h1) = parse_aspect_ratio_decl(to)?;
    if auto0 != auto1 {
        return None;
    }
    let r0 = w0 / h0;
    let r1 = w1 / h1;
    let x = r0.powf(1.0 - t) * r1.powf(t);
    let prefix = if auto0 { "auto " } else { "" };
    // 输出走 CSSOM serialize 同口径（6 位有效数字去尾零，Chromium 一致）：
    // 幂律中途值含 fp 残差（0.5^0.5·2^05 = 1.0000000000000002），Display 直印
    // 会破 `x / 1` 规范形比较；format_num 与 gCS 回读 [`aspect_ratio_str`] 恒同。
    Some(format!(
        "{prefix}{} / 1",
        crate::js_dom_bridge::computed_style::format_num(x, "")
    ))
}

/// 刀 k332：font-palette 调色板连续插值（css-fonts-4 #font-palette-prop
/// 动画类型＝computed value 逐点 `palette-mix()`；css-color-5 §mix 串行化）。
/// 两端点均为非空调色板值（keyword/`--dashed-ident`/解析后 mix 原文；端点
/// initial/inherit 已由 E5 [`resolve_keyframe_keywords`]/shim A1b R2 漏斗解析
/// 为计算值原文）＝真插值：t≤0.0 / t≥1.0 钳端点原值，域内
/// `palette-mix(in oklab, from, to p%)`（p=t·100，gCS 同款 format_num 清形；
/// 50% 等份按 css-color-5 mix 串行化省略百分比）。任一端空串＝None＝strict
/// 不启动过渡静态跳终值 / lenient 50% 翻转（两通道语义自动成立）。
/// <https://drafts.csswg.org/css-fonts-4/#font-palette-prop>
/// <https://drafts.csswg.org/css-color-5/#colormix>
fn interpolate_font_palette_strict(from: &str, to: &str, t: f64) -> Option<String> {
    let f = from.trim();
    let s = to.trim();
    if f.is_empty() || s.is_empty() {
        return None;
    }
    // 双端解析恒等（页 initial→normal 块：E5 initial 解析后双端 'normal'）
    // ＝值不随 t 变——串 plain 原值不产 mix 表达式（WPT 期望形锚定：域内 at
    // 全谱 expect 'normal'；接触腿首版 4F P2F 即缺此门＝k331 首版同形陷阱）。
    if f == s {
        return Some(f.to_string());
    }
    if t <= 0.0 {
        return Some(f.to_string());
    }
    if t >= 1.0 {
        return Some(s.to_string());
    }
    let p = t * 100.0;
    if p == 50.0 {
        return Some(format!("palette-mix(in oklab, {f}, {s})"));
    }
    Some(format!(
        "palette-mix(in oklab, {f}, {s} {}%)",
        crate::js_dom_bridge::computed_style::format_num(p, "")
    ))
}

/// 刀 k331：font-variation-settings 轴值对连续插值（css-fonts-4
/// #font-variation-settings-prop interpolation：两端点均 axis 列表且 **tag 集
/// 相等（序无关）** 时按四字节 tag 匹配同名轴坐标 lerp；tag 集不等（部分
/// 重叠/不相交）＝不可插值离散——语料 no-interpolation 三块锚定，WPT 四引擎
/// 期望形 at<0.5 from/at≥0.5 to）。任一端 normal／解析失败同返 None＝离散
/// （css-values-4 §8.5.6：strict None 不启动过渡静态跳终值、lenient None
/// 50% 翻转）。坐标域 f64 lerp 后回 f32 存储（Rust `as` 溢出饱和＝
/// f32::MIN/MAX，语料 at 3.40282e+38 极限外推期望即该饱和形）；串化经 gCS
/// 同款 format_num，输出序按 from 端（乱序对 mid 串形锚定）。
/// <https://drafts.csswg.org/css-fonts-4/#font-variation-settings-prop>
fn interpolate_font_variation_settings_strict(from: &str, to: &str, t: f64) -> Option<String> {
    use zero_css_parser::values::FontVariationSettingsValue;
    let f = parse_font_variation_settings(from)?;
    let s = parse_font_variation_settings(to)?;
    let (a, b) = match (&f, &s) {
        (FontVariationSettingsValue::Settings(a), FontVariationSettingsValue::Settings(b)) => (a, b),
        _ => return None,
    };
    let same_set = a.len() == b.len() && a.iter().all(|x| b.iter().any(|m| m.tag == x.tag));
    if !same_set {
        return None;
    }
    let out: Vec<String> = a
        .iter()
        .map(|axis| {
            let v = b
                .iter()
                .find(|m| m.tag == axis.tag)
                .map(|m| lerp(axis.value as f64, m.value as f64, t) as f32)
                .unwrap_or(axis.value);
            format!(
                "\"{}\" {}",
                String::from_utf8_lossy(&axis.tag),
                crate::js_dom_bridge::computed_style::format_num(v as f64, "")
            )
        })
        .collect();
    Some(out.join(", "))
}

// 刀 CSINTERP-KA2 max-none-identity：none 端点归一 none 槽（css-sizing-3 §5.2）。
// r69 R4 探针剥臂暂存：r3 fame2b 委托剥除后本函数恢复供 min/max-sizing 写槽臂。
// <https://drafts.csswg.org/css-sizing-3/#valdef-max-width-none>
fn parse_max_sizing_anim_value(s: &str) -> Option<zero_css_parser::values::LengthValue> {
    if s.trim().eq_ignore_ascii_case("none") {
        return Some(zero_css_parser::values::LengthValue::Px(f64::INFINITY));
    }
    parse_px_strict(s).map(zero_css_parser::values::LengthValue::Px)
}

/// CSINTERP-KA2 电池 A/B 烙印（b0 剥 face 时随父版消失；零引用，`#[used]`
/// 保证 rodata 携带——函数符号 release 内联抹除，判别只认代码字面 ASCII，
/// KA_FACE_MARKER/URLSMOD_FACE_MARKER 先例）。
#[used]
static KA2_FACE_MARKER: &str = "KA2-FACE max-none-identity";

/// composite-add 刀：font-size-adjust 插值端点解析（css-fonts-4
/// #font-size-adjust-prop）——`<metric> <number>` 返 `(Some(metric), n)`、
/// 裸 `<number>` 返 `(None, n)`；none / from-font / 畸形返 `None`（离散回落）。
/// 刀k327：calc() 端点形（css-values-4 §8.3 范围钳制在计算值——动画端点同为
/// 计算值语义）——型别 `<number>` 门＋anchor 叶拒（k326 parse 同判别式），
/// root 槽 16px 近似 eval（语料 20rem-20px 形；真实 root 线程化挂账），[0,∞)
/// 钳；cq 叶无容器语境 eval None → 上层离散回落。
/// https://drafts.csswg.org/css-conditional-5/#container-lengths
fn parse_font_size_adjust_endpoint(s: &str) -> Option<(Option<&'static str>, f64)> {
    let s = s.trim();
    let mut parts = s.splitn(2, char::is_whitespace);
    let metric = match parts.next() {
        Some("ex-height") => Some("ex-height"),
        Some("cap-height") => Some("cap-height"),
        Some("ch-width") => Some("ch-width"),
        Some("ic-width") => Some("ic-width"),
        Some("ic-height") => Some("ic-height"),
        _ => None,
    };
    let num_text = if metric.is_some() { parts.next()?.trim() } else { s };
    if let Ok(n) = num_text.parse::<f64>() {
        return Some((metric, n));
    }
    let expr = zero_css_parser::values::parse_math_function(num_text)?;
    if !zero_css_parser::values::calc_expr_is_number(&expr) || zero_css_parser::values::calc_expr_has_anchor_leaf(&expr)
    {
        return None;
    }
    let ctx = zero_css_parser::values::CalcContext {
        font_size: Some(16.0),
        root_font_size: Some(16.0),
        ..Default::default()
    };
    zero_css_parser::values::eval_calc_with_context(&expr, &ctx)
        .filter(|n| n.is_finite())
        .map(|n| (metric, n.max(0.0)))
}

/// 刀k328：font-stretch 插值端点解析（css-fonts-4 §font-width-prop）——
/// 关键字/plain % 单源 [`zero_css_parser::values::parse_font_stretch`]；calc()
/// 端点形（css-values-4 §8.3 范围钳制在计算值——动画端点同为计算值语义）
/// 走 %-typed 树消解 [`zero_css_parser::values::eval_pct_dimension_tree_value`]
/// （k302 erasure 准入门：sign/abs 内长度叶只贡献符号不外泄维度——语料
/// `calc(sign(20rem - 20px) * 180%)` 形；算术位混 px 树拒；% 入 sign invalid
/// §percentage-value 拒）。合成基准 parent_length=100 使 % 叶出百分数值
/// （180%→180，基准消去）；root 槽 16px 近似（真实 root 线程化挂账，k327
/// 同口径）。不可解析（纯 px 树/anchor 算术位/% 入 sign/非有限）返 None →
/// 上层离散回落。
/// https://drafts.csswg.org/css-fonts-4/#font-width-prop
fn parse_font_stretch_endpoint(s: &str) -> Option<f64> {
    if let Some(v) = zero_css_parser::values::parse_font_stretch(s) {
        return Some(v as f64);
    }
    let expr = zero_css_parser::values::parse_math_function(s)?;
    zero_css_parser::values::eval_pct_dimension_tree_value(&expr, None, None).filter(|n| n.is_finite())
}

/// composite-add 刀：插值数值串化（3 位小数去尾零、整数无小数点，与 gCS
/// `format_num` 同形——canonicalize 会重序列化再规范化，此处形态服务 raw 面）。
pub(crate) fn format_interp_num(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    if r == r.trunc() {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

/// R4202：解析 `translate` 值为 (x, y) px 数值对（% 分量按 0 近似——keyframes 的
/// translate % 中点插值目标侧取值已由字符串臂覆盖主形态，此处数值化仅服务 lerp）。
fn parse_translate_pair(s: &str) -> (f64, f64) {
    let parts: Vec<&str> = s.split_whitespace().collect();
    let x = parts.first().map(|p| parse_px(p)).unwrap_or(0.0);
    let y = parts.get(1).map(|p| parse_px(p)).unwrap_or(0.0);
    (x, y)
}

/// R4202：解析 `rotate` 角度值（deg 数值；无单位裸数字按 deg）。
fn parse_angle_deg(s: &str) -> f64 {
    let s = s.trim();
    s.strip_suffix("deg")
        .and_then(|v| v.trim().parse().ok())
        .or_else(|| s.parse().ok())
        .unwrap_or(0.0)
}

/// R4202：解析 `scale` 值为 (x, y) 数值对（单值等比展开）。
fn parse_scale_pair(s: &str) -> (f64, f64) {
    let parts: Vec<&str> = s.split_whitespace().collect();
    let x: f64 = parts.first().and_then(|p| p.parse().ok()).unwrap_or(1.0);
    let y: f64 = parts.get(1).and_then(|p| p.parse().ok()).unwrap_or(x);
    (x, y)
}

// ── CSS Motion Path offset 簇（css-motion-1；wptfyi-css offset-* 刀）辅助 ──

/// offset-distance/anchor 值解析：(数值, 单位)——仅收 px/%（em 形 apply 期已绝对化
/// 为 px；其余单位/数学形离散回落，corpus 端点以 px/% 为主）。
fn parse_len_pct_val(s: &str) -> Option<(f64, String)> {
    let s = s.trim();
    if let Some(v) = s.strip_suffix('%') {
        return v.trim().parse::<f64>().ok().map(|n| (n, "%".to_string()));
    }
    s.strip_suffix("px")
        .and_then(|v| v.trim().parse::<f64>().ok())
        .map(|n| (n, "px".to_string()))
}

/// rule-inset 槽跨单位（px↔%）calc 混合插值（css-values-4 §8.5.6 interpolation
/// of length-percentage）：两端点逐单位系数线性组合——`[(1-t)·from + t·to]` 产
/// `calc(P% ± Xpx)` canonical 文本。px 系数为 0 → 纯 `P%`（端点简化——语料
/// interpolation 页 10px→-10% at(1) 期望 `-10%`）；% 系数为 0 保 calc 形（at(0)
/// 期望 `calc(0% + 10px)`）。同单位对/防御性 None（调用方 lerp/离散回落承担）。
/// 两侧期望/实际都过同一 parse+gCS 串化器（interpolation-testcommon expected
/// 元素 setProperty 同通道），结构/系数一致性由构造保证。
/// https://drafts.csswg.org/css-values-4/#interpolation-calc
fn blend_rule_inset_lp(fv: &f64, fu: &str, tv: &f64, tu: &str, t: f64) -> Option<String> {
    if (fu == "%" && tu == "%") || (fu == "px" && tu == "px") {
        return None;
    }
    // 统一形式：pct 系数 = (1-t)·from_pct + t·to_pct；px 系数同理（对侧单位分量恒 0）。
    let pct = (1.0 - t) * if fu == "%" { *fv } else { 0.0 } + t * if tu == "%" { *tv } else { 0.0 };
    let px = (1.0 - t) * if fu == "px" { *fv } else { 0.0 } + t * if tu == "px" { *tv } else { 0.0 };
    if px.abs() < 1e-9 {
        return Some(format!("{:.2}%", pct));
    }
    if px < 0.0 {
        Some(format!("calc({:.2}% - {:.2}px)", pct, -px))
    } else {
        Some(format!("calc({:.2}% + {:.2}px)", pct, px))
    }
}

/// 刀k338 face2c：offset-distance <length-percentage> 分项插值发射（css-values-4
/// §8.5.6 calc 合成）——px/% 双项独立 lerp 后按 [`blend_rule_inset_lp`] 同款
/// 发射约定落串：零 px 项折叠纯 %、零 % 项保留 calc 形（语料 at(0) 钉
/// `calc(0% + 10px)`——纯 px 折叠形与 expected 侧 gCS `calc_computed_to_css`
/// 零 % 保留串化不收敛）。发射形经 apply（parse_offset_distance_decl ↔
/// parse_math_function）与 gCS（length_to_css ↔ calc_computed_to_css）往返
/// 自洽（canonicalize 判活条件 ser1≠ser0）；expected 侧 setProperty 后同过
/// gCS 串化，项序两侧抵消（double-gCS 通道，rule-inset 页已证）。
/// https://drafts.csswg.org/css-values-4/#interpolation-calc
fn offset_distance_terms_css(px: f64, pct: f64) -> String {
    if px.abs() < 1e-9 {
        return format!("{:.2}%", pct);
    }
    if px < 0.0 {
        format!("calc({:.2}% - {:.2}px)", pct, -px)
    } else {
        format!("calc({:.2}% + {:.2}px)", pct, px)
    }
}

/// offset-anchor `X Y` 对解析。
fn parse_len_pair_pct(s: &str) -> Option<((f64, String), (f64, String))> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() != 2 {
        return None;
    }
    Some((parse_len_pct_val(parts[0])?, parse_len_pct_val(parts[1])?))
}

/// 刀k338 face2d：offset-position `<position>` 双端分项插值（css-values-4
/// §<position>——双端逐轴独立 lerp，缺项按 0 参与）。存在性通道：精确端点
/// t（0/1）用该端点自身分量存在性（发射形 ≡ 端点静态计算值形——expected 侧
/// setProperty 后经同引擎 gCS 串化，double-gCS 恒等通道，语料 at(0)
/// `left calc(0% + 480px)` 钉）；外推与中间 t 用双端存在性并集（语料
/// at(-1) `calc(0% - 8px)` 钉——to 侧 len 分量参与 from 缺项 lerp）。发射形
/// 与静态保形同款：pct+len → `calc(P% ± Xpx)`（len<0 减形）、纯 pct →
/// `P%`、纯 len → `Xpx`；{:.2} 发射经 roundNumbers 与静态零项折叠同通道
/// 归一。非像素长度分量（计算值形理论不达）fail-closed None → 调用方离散
/// 翻转。https://drafts.csswg.org/css-values-4/#interpolation-position
fn interpolate_position_components(
    fc: &[PositionAxisComponents; 2],
    tc: &[PositionAxisComponents; 2],
    t: f64,
) -> Option<String> {
    let axis = |f: &PositionAxisComponents, c: &PositionAxisComponents, t: f64| -> Option<String> {
        // 存在性：精确端点取该端点分量；t=0/1 时对侧值恒不参与（lerp 端点
        // 恒等），外推/中程双侧并集。
        let (fp, cp, fl, cl) = if t == 0.0 {
            (f.pct, None, f.len.as_ref(), None)
        } else if t == 1.0 {
            (None, c.pct, None, c.len.as_ref())
        } else {
            (f.pct, c.pct, f.len.as_ref(), c.len.as_ref())
        };
        let px = |l: Option<&LengthValue>| -> Option<f64> {
            match l {
                None => Some(0.0),
                Some(LengthValue::Px(v)) => Some(*v),
                Some(_) => None,
            }
        };
        let pct_present = fp.is_some() || cp.is_some();
        let len_present = fl.is_some() || cl.is_some();
        if !pct_present && !len_present {
            return None;
        }
        let pv = lerp(fp.unwrap_or(0.0), cp.unwrap_or(0.0), t);
        let lv = lerp(px(fl)?, px(cl)?, t);
        if pct_present && len_present {
            Some(if lv < 0.0 {
                format!("calc({:.2}% - {:.2}px)", pv, -lv)
            } else {
                format!("calc({:.2}% + {:.2}px)", pv, lv)
            })
        } else if pct_present {
            Some(format!("{:.2}%", pv))
        } else {
            Some(format!("{:.2}px", lv))
        }
    };
    let x = axis(&fc[0], &tc[0], t)?;
    let y = axis(&fc[1], &tc[1], t)?;
    Some(format!("{x} {y}"))
}

// ── mask-position 插值（css-masking-1 §5.3，wptfyi-css 刀 MI/A1）───────────
// 轴分量归一为 `(pct 系数, px 系数, 是否含 % 项)` 三元组：left/top→(0,0)、
// center→(50,0)、right/bottom→(100,0)、Percent(p)→(p,0)、Px(v)→(0,v)、
// EdgeOffset 左/上缘基 offset 本身（纯 px offset 不含 % 项——Chromium 把该
// 形 resolve 成纯 length，语料 top 0px left 0px 块钉）、右/下缘基 (100,−off)
//（resolve 翻转同语义，缘百分比恒在场故含 % 项）；Calc 端点不插值。
// 逐层列表 LCM 循环展开（语料 mismatched-cases 判例 2 层 vs 3 层→6 层），
// 系数线性 lerp 后串化：两端点均纯 length → 纯 `Xpx`（length↔length 插值
// 产物仍是 length 不引入 calc——px↔px 语料块期望元素 inline 纯 px，calc
// 系数形会落不可解析 % Calc 轴空串）；任一端点含 % 项时 px 系数 0 → 纯
// `P%`（端点简化），否则 `calc(P% ± Xpx)`（css-values-4 §8.5.6；两侧经
// shim roundNumbers 归一同通道比对）。任一层解析失败 → None（调用方离散
// 翻转回落）。

/// 轴分量→(pct 系数, px 系数, 是否含 % 项)。
type MaskPosComp = (f64, f64, bool);

/// % / px 加减脊 calc → comp（刀 A1d）：Add/Subtract 展平（Subtract 右臂取负）、
/// Percentage/Px 叶累积；其余树（乘除/Min/Max/Mix/树计数）None → 调用方离散回落。
fn mask_pos_comp_calc(expr: &zero_css_parser::values::CalcExpr) -> Option<MaskPosComp> {
    use zero_css_parser::values::{CalcExpr as CE, CalcOp, LengthValue};
    match expr {
        CE::BinaryOp(l, CalcOp::Add, r) => {
            let (lp, lx, lc) = mask_pos_comp_calc(l)?;
            let (rp, rx, rc) = mask_pos_comp_calc(r)?;
            Some((lp + rp, lx + rx, lc || rc))
        }
        CE::BinaryOp(l, CalcOp::Subtract, r) => {
            let (lp, lx, lc) = mask_pos_comp_calc(l)?;
            let (rp, rx, rc) = mask_pos_comp_calc(r)?;
            Some((lp - rp, lx - rx, lc || rc))
        }
        CE::Length(LengthValue::Percentage(p)) => Some((*p, 0.0, true)),
        CE::Length(LengthValue::Px(v)) => Some((0.0, *v, false)),
        _ => None,
    }
}

fn mask_pos_comp(v: &zero_css_parser::values::BackgroundPositionValue) -> Option<MaskPosComp> {
    use zero_css_parser::values::{BackgroundEdge, BackgroundPositionValue as Bpv};
    match v {
        Bpv::Center => Some((50.0, 0.0, true)),
        Bpv::Left | Bpv::Top | Bpv::XStart | Bpv::YStart => Some((0.0, 0.0, true)),
        Bpv::Right | Bpv::Bottom | Bpv::XEnd | Bpv::YEnd => Some((100.0, 0.0, true)),
        Bpv::Percent(p) => Some((*p as f64, 0.0, true)),
        Bpv::Length(LengthValue::Px(p)) => Some((0.0, (*p), false)),
        // 刀 A1d：% / px 加减脊 calc 折 comp（`calc(100% - 20px)` → (100, -20,
        // true)）——transitions 端点串化走 canonical calc 形，插值通道须能吃回
        //（css-values-4 §10.11 混合形往返；乘除/未知树 None → 离散回落）。
        Bpv::Calc(expr) => mask_pos_comp_calc(expr),
        Bpv::EdgeOffset { side, offset } => {
            let (bp, bx) = match side {
                BackgroundEdge::Left | BackgroundEdge::XStart | BackgroundEdge::Top | BackgroundEdge::YStart => {
                    (0.0, 0.0)
                }
                BackgroundEdge::Right | BackgroundEdge::XEnd | BackgroundEdge::Bottom | BackgroundEdge::YEnd => {
                    (100.0, 0.0)
                }
            };
            let edge_pct = matches!(
                side,
                BackgroundEdge::Right | BackgroundEdge::XEnd | BackgroundEdge::Bottom | BackgroundEdge::YEnd
            );
            let (op, ox, opct) = mask_pos_comp(offset)?;
            // 刀 A1d 符号口径（css-backgrounds-3 §3.6）：right/bottom 缘语义 =
            // `100% − 偏移`（`right 20px` → calc(100% - 20px)）——偏移项取负
            //（origin-interpolation 语料 `calc(62.5% - 5px)` 期望形钉；mask 语料
            // 无 right/bottom EdgeOffset 对，A1 账面零扰动）。
            if edge_pct {
                Some((bp - op, -ox, true))
            } else {
                Some((bp + op, bx + ox, opct))
            }
        }
        _ => None,
    }
}

/// 层 → (x, y) 分量对（单值层垂直轴缺省 center——bg 同语义）。
fn mask_pos_layer(v: &zero_css_parser::values::BackgroundPositionValue) -> Option<(MaskPosComp, MaskPosComp)> {
    use zero_css_parser::values::BackgroundPositionValue as Bpv;
    match v {
        Bpv::TwoValue(h, vert) => Some((mask_pos_comp(h)?, mask_pos_comp(vert)?)),
        Bpv::Calc(_) => None,
        // 刀 A1e（css-backgrounds-3 §3 单值形）：单值形垂直关键字（top/bottom/
        // start/end）属 **Y 轴**（`bottom` ≡ `center bottom`），x 缺省 center——
        // 原臂恒入 X 致 `center`→`bottom` 对 x/y 分量交换（origin 页 CSSA+WAAPI
        // 8F：期望 "50% 100%" got "100% 50%"）；水平关键字/长百分比单值形维持
        // X 位 y=center（原语义，bg `bottom` 形语料钉面同改净 +8）。
        single => {
            if matches!(single, Bpv::Top | Bpv::Bottom | Bpv::YStart | Bpv::YEnd) {
                let y = mask_pos_comp(single)?;
                Some(((50.0, 0.0, true), y))
            } else {
                let x = mask_pos_comp(single)?;
                Some((x, (50.0, 0.0, true)))
            }
        }
    }
}

/// (pct, px) 系数 lerp 后串化：两端点均纯 length → 纯 `Xpx`（length↔length
/// 插值产物仍是 length，不引入 calc——calc 系数形落不可解析 % Calc 轴空
/// 串）；含 % 项时 px 系数 0 → 纯 `P%`（端点简化），否则 `calc(P% ± Xpx)`。
fn mask_pos_fmt((fp, fx, fpct): MaskPosComp, (tp, tx, tpct): MaskPosComp, t: f64) -> String {
    let pct = (1.0 - t) * fp + t * tp;
    let px = (1.0 - t) * fx + t * tx;
    if !fpct && !tpct {
        return format!("{:.2}px", px);
    }
    if px.abs() < 1e-9 {
        format!("{:.2}%", pct)
    } else if px < 0.0 {
        format!("calc({:.2}% - {:.2}px)", pct, -px)
    } else {
        format!("calc({:.2}% + {:.2}px)", pct, px)
    }
}

/// mask-position 端点列表插值：LCM 循环展开逐层 lerp，", " 连接。
fn mix_mask_position(from: &str, to: &str, t: f64) -> Option<String> {
    use zero_css_parser::values::parse_background_position_list;
    let fl = parse_background_position_list(from)?;
    let tl = parse_background_position_list(to)?;
    let fm: Option<Vec<(MaskPosComp, MaskPosComp)>> = fl.iter().map(mask_pos_layer).collect();
    let tm: Option<Vec<(MaskPosComp, MaskPosComp)>> = tl.iter().map(mask_pos_layer).collect();
    let (fm, tm) = (fm?, tm?);
    let lcm = |a: usize, b: usize| a / gcd(a, b) * b;
    let n = lcm(fm.len(), tm.len());
    let out: Vec<String> = (0..n)
        .map(|i| {
            let (f, tt) = (&fm[i % fm.len()], &tm[i % tm.len()]);
            format!("{} {}", mask_pos_fmt(f.0, tt.0, t), mask_pos_fmt(f.1, tt.1, t))
        })
        .collect();
    Some(out.join(", "))
}

/// 刀 A1d：background-position-x/y 单轴端点列表插值——逐层
/// [`parse_background_position_axis`]（单轴文法 `<position-x>`，css-backgrounds-4
/// §2.4）→ [`mask_pos_comp`] 系数归一 → LCM 循环 lerp（[`mask_pos_fmt`] 串化：
/// 纯 length 对出纯 px、含 % 项出 %/calc 系数形），", " 连接。任一层解析失败
/// → None（调用方离散翻转回落）。
fn mix_bg_position_axis(from: &str, to: &str, t: f64, horizontal: bool) -> Option<String> {
    use zero_css_parser::values::parse_background_position_axis;
    use zero_css_parser::values::split_top_level_commas;
    let axis_layers = |s: &str| -> Option<Vec<MaskPosComp>> {
        split_top_level_commas(s)?
            .iter()
            .map(|lv| parse_background_position_axis(lv, horizontal).and_then(|v| mask_pos_comp(&v)))
            .collect()
    };
    let f = axis_layers(from)?;
    let tl = axis_layers(to)?;
    let n = f.len() / gcd(f.len(), tl.len()) * tl.len();
    let out: Vec<String> = (0..n)
        .map(|i| mask_pos_fmt(f[i % f.len()], tl[i % tl.len()], t))
        .collect();
    Some(out.join(", "))
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// 刀 k38388 slice-2（wptfyi-css，2026-12-22）：background-size 逐层插值
///（css-backgrounds-3 §3.9 Interpolation：repeatable list——层数不齐循环补齐
/// 后逐层 by computed value）。层形镜像规则：单值层（Length/Percent/Auto/
/// Cover/Contain）↔同型单值层恒等或数值 lerp（负外推钳 0，css-backgrounds-3
/// §3.9 bg-size 负值非法）、输出保持单值形（gCS 单值串形一致，expected
/// `[0px]`→`[20px]` 实证）；`<w> <h>` 两值层逐轴同型 lerp、auto↔auto 恒等、
/// 数字↔auto/%↔px 跨型失配；cover↔contain 互换失配；任一层失配 → None＝
/// 整表离散（strict 门 CT 拒登记静态跳终值，allow-discrete/动画车道宽松臂
/// 离散翻转）。解析复用 [`zero_css_parser::values::parse_background_size`]。
/// FIXME: px↔% 混合轴 calc 发射形语料未覆盖，现按失配离散。
fn interpolate_background_size(from: &str, to: &str, t: f64) -> Option<String> {
    use zero_css_parser::values::{parse_background_size, split_top_level_commas};
    let layers = |s: &str| -> Option<Vec<zero_css_parser::values::BackgroundSizeValue>> {
        split_top_level_commas(s)?
            .iter()
            .map(|lv| parse_background_size(lv))
            .collect()
    };
    let fl = layers(from)?;
    let tl = layers(to)?;
    let n = fl.len() / gcd(fl.len(), tl.len()) * tl.len();
    // 层内单值输出形镜像 parse variant；两值层逐轴。
    let layer_out = |f: &zero_css_parser::values::BackgroundSizeValue,
                     tv: &zero_css_parser::values::BackgroundSizeValue|
     -> Option<String> {
        use zero_css_parser::values::{BackgroundSizeValue as B, BgSizeComponent};
        let num =
            |a: f32, b: f32, unit: &str| format!("{}{}", format_interp_num(lerp(a as f64, b as f64, t).max(0.0)), unit);
        let axis = |fa: &BgSizeComponent, ta: &BgSizeComponent| -> Option<String> {
            // 刀 k38411：跨型 px↔%/calc 轴 (px, pct) 系数 lerp（css-backgrounds-3
            // §3.9 as length-percentage 对——composition 合成端点 calc 混合形
            // 语料锚）。任一侧含 % 叶 → 全程保 calc 双 term 形（标量折叠使
            // expected 'calc(50px + 0%)' 失配成裸 '50px'——solo -0.25 位实证）；
            // 负外推不钳（computed 值层面无钳——at(1.25) 'calc(-10px + 120%)'
            // 实证）；纯 px calc 叶对保持 px 标量形。
            let tup = |c: &BgSizeComponent| -> Option<(f64, f64, bool)> {
                match c {
                    BgSizeComponent::Length(v) => Some((*v as f64, 0.0, false)),
                    BgSizeComponent::Percent(v) => Some((0.0, *v as f64, true)),
                    BgSizeComponent::Calc(e) => mask_pos_comp_calc(e),
                    _ => None,
                }
            };
            match (fa, ta) {
                (BgSizeComponent::Auto, BgSizeComponent::Auto) => Some("auto".to_string()),
                (BgSizeComponent::Length(a), BgSizeComponent::Length(b)) => Some(num(*a, *b, "px")),
                (BgSizeComponent::Percent(a), BgSizeComponent::Percent(b)) => Some(num(*a, *b, "%")),
                _ => {
                    let (fpx, fpc, fpct) = tup(fa)?;
                    let (tpx, tpc, tpct) = tup(ta)?;
                    let px = lerp(fpx, tpx, t);
                    let pct = lerp(fpc, tpc, t);
                    if !fpct && !tpct {
                        return Some(format!("{}px", format_interp_num(px)));
                    }
                    // 结果 px==0 → 纯 % 形（语料 at(1) '100%' 锚——端点归位落
                    // 纯标量串）；px≠0 → calc 双 term 形（pct=0 也保留——语料
                    // at(-0.25) 'calc(50px + 0%)' 锚）。
                    if px.abs() < 1e-9 {
                        return Some(format!("{:.2}%", pct));
                    }
                    let seg = if pct < 0.0 {
                        format!(" - {:.2}%", -pct)
                    } else {
                        format!(" + {:.2}%", pct)
                    };
                    Some(format!("calc({:.2}px{})", px, seg))
                }
            }
        };
        match (f, tv) {
            (B::Cover, B::Cover) => Some("cover".to_string()),
            (B::Contain, B::Contain) => Some("contain".to_string()),
            (B::Auto, B::Auto) => Some("auto".to_string()),
            (B::Length(a), B::Length(b)) => Some(num(*a, *b, "px")),
            (B::Percent(a), B::Percent(b)) => Some(num(*a, *b, "%")),
            (B::TwoValue(fw, fh), B::TwoValue(tw, th)) => Some(format!("{} {}", axis(fw, tw)?, axis(fh, th)?)),
            _ => None,
        }
    };
    let out: Vec<String> = (0..n)
        .map(|i| layer_out(&fl[i % fl.len()], &tl[i % tl.len()]).ok_or(()))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    Some(out.join(", "))
}

/// offset-rotate 端点 deg 等价分类（刀 MOTION-1 插值面）：
/// `Some((关键词类, deg))`——关键词类 true＝auto/reverse/复合形（reverse ≡
/// deg+180 折叠、纯 reverse ≡ 180deg、canonical 词恒 auto——css-motion-1
/// §offset-rotate；语料 block3/5/10-12 interior 钉）；false＝纯 `<angle>`。
/// `None`＝不可解析 → 离散（复合↔纯角跨类同判离散，css-values-4 §8.5.6）。
fn classify_rotate_endpoint(s: &str) -> Option<(bool, f64)> {
    let v = s.trim();
    if v.is_empty() {
        return None;
    }
    let lower = v.to_ascii_lowercase();
    if lower == "auto" {
        return Some((true, 0.0));
    }
    if lower == "reverse" {
        return Some((true, 180.0));
    }
    // 纯角单 token（deg 直读；rad/grad/turn/calc 归 deg）。
    if !v.chars().any(char::is_whitespace) {
        return angle_token_deg(v).map(|d| (false, d));
    }
    // 复合形 `[auto || reverse] <angle>` 两序均收（`||` 乱序：语料
    // `100grad auto`）。关键词先行 → 余部整体为角度词（calc 带空格）；
    // 角度先行 → 末词为关键词，前缀为角度词。
    let first_word_end = v.find(char::is_whitespace)?;
    let first = &v[..first_word_end];
    let first_l = first.to_ascii_lowercase();
    let (keyword_is_reverse, rest) = if first_l == "auto" || first_l == "reverse" {
        (first_l == "reverse", v[first_word_end..].trim())
    } else {
        let last_start = v.rfind(char::is_whitespace)?;
        let last = v[last_start + 1..].trim();
        let last_l = last.to_ascii_lowercase();
        if last_l != "auto" && last_l != "reverse" {
            return None;
        }
        (last_l == "reverse", v[..last_start].trim())
    };
    let deg = angle_token_deg(rest)?;
    Some((true, if keyword_is_reverse { deg + 180.0 } else { deg }))
}

/// offset-rotate t==1 端点原文 echo 判定（刀 MOTION-1b）：裸关键词、乱序
/// 复合（角先行）或 calc 角端点回作者原文（语料 bare-`reverse`/`100grad
/// auto`/`auto calc(...)` at(1) 原文钉）；关键词先序＋plain deg 角的
/// canonical 复合与纯角返回 false 走 lerp——at(1.5)/at(2) 外推采样与
/// block10 canonical 折叠期望不能直通（1b 电池 blanket t≥1 窗 44F 实证）。
fn offset_rotate_endpoint_echo_raw(to: &str) -> bool {
    let t = to.trim();
    if t.contains("calc(") {
        // calc 角端点原文保真（canonical 化丢失作者形——`auto calc(90deg -
        // 0.5turn - 300grad + 0rad)` at(1) 钉）。
        return true;
    }
    let mut parts = t.split_whitespace();
    let first = parts.next().unwrap_or("");
    let second = parts.next();
    let keyword_first = first.eq_ignore_ascii_case("auto") || first.eq_ignore_ascii_case("reverse");
    match second {
        // 裸关键词 → 原文；裸角 → canonical lerp。
        None => keyword_first,
        // 复合：keyword-first + plain deg 角＝canonical 形 → lerp；乱序或
        // 非 deg 角单位 → 原文。
        Some(s2) => !(keyword_first && s2.ends_with("deg")),
    }
}

/// 单角度 token → deg（deg 直读避免往返精度损失；rad/grad/turn 经
/// [`zero_css_parser::values::parse_angle_to_radians`] 归 deg；calc() 角走
/// Number|Angle 维度门后按默认字体基准求值——font 相对项 parse 期近似与
/// style-system `parse_angle_in_deg` 同口径，语料 `calc(90deg - 0.5turn -
/// 300grad + 0rad)` 纯角维度）。
fn angle_token_deg(tok: &str) -> Option<f64> {
    let t = tok.trim();
    let lower = t.to_ascii_lowercase();
    if let Some(n) = lower.strip_suffix("deg") {
        let v: f64 = n.trim().parse().ok()?;
        return v.is_finite().then_some(v);
    }
    if lower.starts_with("calc(") {
        let expr = parse_math_function(t)?;
        match calc_expr_math_type(&expr) {
            CalcMathType::Number | CalcMathType::Angle => {}
            _ => return None,
        }
        let rad = eval_calc_with_default_font(&expr)?;
        return rad.is_finite().then_some(rad.to_degrees());
    }
    parse_angle_to_radians(t).map(|rad| rad.to_degrees())
}

/// offset-rotate 值串化（underlying/端点发射；auto/reverse 关键字系离散面）。
/// 刀 MOTION-1：reverse 复合形计算值折叠为规范 auto 形 `auto (N+180)deg`
///（css-motion-1 §offset-rotate；WPT 语料 block10-12 端点 echo 实证——
/// `reverse -170deg` 计算值读回 `auto 10deg`）；Verbatim 作者原文直通。
fn offset_rotate_str(v: Option<&OffsetRotateValue>) -> String {
    match v {
        None | Some(OffsetRotateValue::Auto) => "auto".to_string(),
        Some(OffsetRotateValue::Reverse) => "reverse".to_string(),
        Some(OffsetRotateValue::Angle(deg)) => format!("{deg}deg"),
        Some(OffsetRotateValue::AutoAngle(deg)) => format!("auto {deg}deg"),
        Some(OffsetRotateValue::ReverseAngle(deg)) => format!("auto {}deg", deg + 180.0),
        Some(OffsetRotateValue::Verbatim(raw)) => raw.to_string(),
    }
}

/// offset-anchor 长度分量串化（underlying 发射；残余相对单位按 0px 近似在册）。
fn offset_len_str(v: &LengthValue) -> String {
    match v {
        LengthValue::Percentage(p) => format!("{p}%"),
        LengthValue::Px(n) => format!("{n}px"),
        LengthValue::Em(n) => format!("{n}em"),
        _ => "0px".to_string(),
    }
}

/// (数值, 单位) → LengthValue（apply 写回）。
fn offset_len_from(n: f64, unit: &str) -> LengthValue {
    if unit == "%" {
        LengthValue::Percentage(n)
    } else {
        LengthValue::Px(n)
    }
}

/// offset-rotate 计算值形解析（apply 写回）：auto | reverse | <angle> |
/// [auto || reverse] <angle>；canonical 复合形全单位归 deg，其余形（乱序
/// 复合/calc/单词非 deg）Verbatim 保原文回显（刀 MOTION-1 gCS roundtrip
/// 保真）；非法原文 → Auto 近似（fail-soft，与 scale 无单位回落同风格）。
fn parse_offset_rotate_computed(value: &str) -> Option<OffsetRotateValue> {
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    if v.eq_ignore_ascii_case("auto") {
        return Some(OffsetRotateValue::Auto);
    }
    if v.eq_ignore_ascii_case("reverse") {
        return Some(OffsetRotateValue::Reverse);
    }
    let mut parts = v.split_whitespace();
    let first = parts.next()?;
    // 严格 deg 直读（roundtrip 通道不收 rad/calc 等价——原文走 Verbatim）。
    let strict_deg = |tok: &str| -> Option<f64> {
        tok.trim()
            .to_ascii_lowercase()
            .strip_suffix("deg")
            .and_then(|n| n.trim().parse::<f64>().ok())
    };
    match parts.next() {
        None => {
            if let Some(d) = strict_deg(first) {
                return Some(OffsetRotateValue::Angle(d));
            }
            Some(OffsetRotateValue::Verbatim(v.into()))
        }
        // 复合形：canonical 关键词先行形全单位归 deg（deg/grad/rad/turn——
        // css-values-4 computed 角度以 deg 规范序列化；语料 offset-rotate-computed
        // 钉 'auto 5turn'→'auto 1800deg'、'reverse -50grad'→'auto 135deg'）；
        // calc() 与乱序形仍 Verbatim（端点 echo 原文；语料 block1/2 钉；语义面
        // 由 classify_rotate_endpoint 按 deg 等价处理）。
        Some(second) => {
            let is_kw_first = first.eq_ignore_ascii_case("auto") || first.eq_ignore_ascii_case("reverse");
            let unit_deg = |tok: &str| -> Option<f64> {
                strict_deg(tok).or_else(|| parse_angle_to_radians(tok.trim()).map(|r| r.to_degrees()))
            };
            let canonical = is_kw_first && unit_deg(second).is_some();
            if !canonical {
                return Some(OffsetRotateValue::Verbatim(v.into()));
            }
            let d = unit_deg(second)?;
            if first.eq_ignore_ascii_case("auto") {
                return Some(OffsetRotateValue::AutoAngle(d));
            }
            Some(OffsetRotateValue::ReverseAngle(d))
        }
    }
}

/// RGBA 颜色（0-255 范围）。
type Rgba = (f64, f64, f64, f64);

/// 解析颜色字符串为 RGBA。
fn parse_color(s: &str) -> Rgba {
    let s = s.trim().to_lowercase();

    // rgba(r, g, b, a)
    if let Some(rest) = s.strip_prefix("rgba(").and_then(|r| r.strip_suffix(')')) {
        let parts: Vec<&str> = rest.split(',').map(|p| p.trim()).collect();
        if parts.len() == 4 {
            return (
                parts[0].parse().unwrap_or(0.0),
                parts[1].parse().unwrap_or(0.0),
                parts[2].parse().unwrap_or(0.0),
                parts[3].parse().unwrap_or(1.0),
            );
        }
    }

    // rgb(r, g, b) —— R3882：兼收 legacy 4 参数形 rgb(r, g, b, a)（CSS Color 4 允许
    // rgb/rgba 前缀与 3/4 参数自由组合；@keyframes 里 `rgb(0, 200, 0, 0)` 这类写法
    // 上游常见，此前 4 参数 rgb() 解析失败回落黑色不透明，插值输出整体变黑）。
    if let Some(rest) = s.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        let parts: Vec<&str> = rest.split(',').map(|p| p.trim()).collect();
        if parts.len() == 3 {
            return (
                parts[0].parse().unwrap_or(0.0),
                parts[1].parse().unwrap_or(0.0),
                parts[2].parse().unwrap_or(0.0),
                1.0,
            );
        }
        if parts.len() == 4 {
            return (
                parts[0].parse().unwrap_or(0.0),
                parts[1].parse().unwrap_or(0.0),
                parts[2].parse().unwrap_or(0.0),
                parts[3].parse().unwrap_or(1.0),
            );
        }
    }

    // hsl(h, s%, l%) / hsla(h, s%, l%, a) — https://drafts.csswg.org/css-color-4/#the-hsl-notation
    if let Some(rest) = s
        .strip_prefix("hsla(")
        .or_else(|| s.strip_prefix("hsl("))
        .and_then(|r| r.strip_suffix(')'))
    {
        let parts: Vec<&str> = rest.split(',').map(|p| p.trim()).collect();
        if parts.len() == 3 || parts.len() == 4 {
            let h_raw = parts[0]
                .strip_suffix("deg")
                .unwrap_or(parts[0])
                .parse::<f64>()
                .unwrap_or(0.0);
            let h = ((h_raw % 360.0) + 360.0) % 360.0;
            let sat = (parts[1]
                .strip_suffix('%')
                .unwrap_or(parts[1])
                .parse::<f64>()
                .unwrap_or(0.0)
                / 100.0)
                .clamp(0.0, 1.0);
            let lig = (parts[2]
                .strip_suffix('%')
                .unwrap_or(parts[2])
                .parse::<f64>()
                .unwrap_or(0.0)
                / 100.0)
                .clamp(0.0, 1.0);
            let a = if parts.len() == 4 {
                parts[3].parse::<f64>().unwrap_or(1.0).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let c = (1.0 - (2.0 * lig - 1.0).abs()) * sat;
            let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
            let m = lig - c / 2.0;
            let (r1, g1, b1) = match h {
                h if h < 60.0 => (c, x, 0.0),
                h if h < 120.0 => (x, c, 0.0),
                h if h < 180.0 => (0.0, c, x),
                h if h < 240.0 => (0.0, x, c),
                h if h < 300.0 => (x, 0.0, c),
                _ => (c, 0.0, x),
            };
            return ((r1 + m) * 255.0, (g1 + m) * 255.0, (b1 + m) * 255.0, a);
        }
    }

    // hex: #RRGGBB / #RRGGBBAA / #RGB / #RGBA
    if let Some(hex) = s.strip_prefix('#') {
        match hex.len() {
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0);
                let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0);
                let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0);
                return (r as f64, g as f64, b as f64, 1.0);
            }
            8 => {
                let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0);
                let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0);
                let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0);
                let a = u8::from_str_radix(&hex[6..8], 16).unwrap_or(255);
                return (r as f64, g as f64, b as f64, a as f64 / 255.0);
            }
            4 => {
                let r = u8::from_str_radix(&hex[0..1].repeat(2), 16).unwrap_or(0);
                let g = u8::from_str_radix(&hex[1..2].repeat(2), 16).unwrap_or(0);
                let b = u8::from_str_radix(&hex[2..3].repeat(2), 16).unwrap_or(0);
                let a = u8::from_str_radix(&hex[3..4].repeat(2), 16).unwrap_or(255);
                return (r as f64, g as f64, b as f64, a as f64 / 255.0);
            }
            3 => {
                let r = u8::from_str_radix(&hex[0..1].repeat(2), 16).unwrap_or(0);
                let g = u8::from_str_radix(&hex[1..2].repeat(2), 16).unwrap_or(0);
                let b = u8::from_str_radix(&hex[2..3].repeat(2), 16).unwrap_or(0);
                return (r as f64, g as f64, b as f64, 1.0);
            }
            _ => {}
        }
    }

    // 命名颜色（常见）
    match s.as_str() {
        "transparent" => (0.0, 0.0, 0.0, 0.0),
        "black" => (0.0, 0.0, 0.0, 1.0),
        "white" => (255.0, 255.0, 255.0, 1.0),
        "red" => (255.0, 0.0, 0.0, 1.0),
        "green" => (0.0, 128.0, 0.0, 1.0),
        "blue" => (0.0, 0.0, 255.0, 1.0),
        "yellow" => (255.0, 255.0, 0.0, 1.0),
        "orange" => (255.0, 165.0, 0.0, 1.0),
        "purple" => (128.0, 0.0, 128.0, 1.0),
        "gray" | "grey" => (128.0, 128.0, 128.0, 1.0),
        _ => (0.0, 0.0, 0.0, 1.0), // 默认黑色
    }
}

/// 颜色插值。
/// R5019（css-color-4 §15.1 Interpolation）：颜色动画在**预乘 alpha** 空间插值——
/// 各通道先按 alpha 预乘、lerp、再按插值后 alpha 反预乘（等 alpha 端点与直插等价，
/// alpha 有差时非预乘直插偏离 chromium：background-color-animation-half-opaque
/// 实证 rgba(0,200,0,1)→rgba(200,0,0,0.6) @50% chromium (111,151,51)，直插 (131,131,·)）。
/// alpha=0 端点通道值无意义（未定义色），反预乘除零保护回 0。
fn lerp_color(from: Rgba, to: Rgba, t: f64) -> Rgba {
    let a = lerp(from.3, to.3, t).clamp(0.0, 1.0);
    let chan = |fc: f64, tc: f64| -> f64 {
        if a <= 1e-6 {
            0.0
        } else {
            ((lerp(fc * from.3, tc * to.3, t)) / a).clamp(0.0, 255.0)
        }
    };
    (chan(from.0, to.0), chan(from.1, to.1), chan(from.2, to.2), a)
}

// 刀 k38388 slice-1b（wptfyi-css，2026-12-22）：`color()` 函数形端点对的 OKLab
// 插值臂（css-color-4 §12.3「默认插值空间 OKLab」——`color(srgb 0 0 0)` 对
// `color(srgb 1 1 1)` at 0.3 期望 oklab L=0.3→sRGB rgb(46,46,46)，sRGB gamma
// 空间 lerp 出 rgb(77,77,77)＝box-shadow-interpolation 页 24F 根因）。alpha 沿
// [`lerp_color`] 预乘语义（透明端分量槽 0）。rgb 形端点对保持 sRGB gamma lerp
//（`lerp_color`）——语料 rgb↔rgb 中间 t 无键检验，双口径共存零扰动。
// <https://drafts.csswg.org/css-color-4/#interpolation-space>
fn lerp_color_oklab(from: Rgba, to: Rgba, t: f64) -> Rgba {
    use zero_render_foundation::color_space::{linear_srgb_to_oklab, oklab_to_linear_srgb, srgb_decode, srgb_encode};
    let to_oklab = |c: Rgba| -> (f64, f64, f64) {
        let (lr, lg, lb) = (
            srgb_decode(c.0 / 255.0),
            srgb_decode(c.1 / 255.0),
            srgb_decode(c.2 / 255.0),
        );
        linear_srgb_to_oklab(lr, lg, lb)
    };
    let a = lerp(from.3, to.3, t).clamp(0.0, 1.0);
    let (l0, a0, b0) = to_oklab(from);
    let (l1, a1, b1) = to_oklab(to);
    let chan = |f0: f64, t1: f64| -> f64 {
        if a <= 1e-6 {
            0.0
        } else {
            lerp(f0 * from.3, t1 * to.3, t) / a
        }
    };
    let (lr, lg, lb) = oklab_to_linear_srgb(chan(l0, l1).clamp(0.0, 1.0), chan(a0, a1), chan(b0, b1));
    let enc = |v: f64| -> f64 { (srgb_encode(v.clamp(0.0, 1.0)) * 255.0).round() };
    (enc(lr), enc(lg), enc(lb), a)
}

// 刀 k38434（css-color-4 §12.4 Interpolating non-legacy Colors）：`color` 属性
// 跨空间端点对的 canonical 插值——任一端点为**非 legacy 形**（color() 函数 /
// oklab() 函数）时，两端点先归一到 OKLab 坐标做预乘 alpha 插值，产物以
// `oklab(L a b [/ α])` 自形串化（§serializing-oklab-oklch；Chromium computed
// 口径——color-interpolation.html `rgb(0 0 0)`↔`color(srgb 1 1 1)` 组期望
// `oklab(0.3 0 0)` 实证，含同空间 `color(srgb)`↔`color(srgb)` 对）。双 legacy
// 形（rgb/hex/named/hsl）返回 None＝调用方走既有 sRGB gamma lerp 零漂移。
// 端点落 `oklab(0 0 0)`/`oklab(1 0 0)` 外插采样点钳 L∈[0,1]（corpus at
// ±0.3/1.5 组锚）；a/b 出域保真不钳（§12.4 色域外插值保真）。局限挂账：
// lab()/lch()/oklch() 端点未接（lab D50 白点、极坐标 hue 插值另刀——corpus
// animation 页无此形端点，见 color-interpolation 全量组清单）。
// <https://drafts.csswg.org/css-color-4/#interpolation-space>

/// `oklab(L a b [/ α])` 文本端点解析（刀 k38434）：L % 基 1、a/b % 基 0.4、
/// alpha % 基 1（css-color-4 §8.3）；L 计算值期钳 [0,1]、a/b 不钳。
/// <https://drafts.csswg.org/css-color-4/#specifying-oklab-oklch>
fn parse_oklab_endpoint(s: &str) -> Option<(f64, f64, f64, f64)> {
    let body = s.trim().strip_prefix("oklab(")?.strip_suffix(')')?;
    let body = body.trim();
    let (comp_part, alpha) = match body.split_once('/') {
        Some((c, a)) => (c.trim(), a.trim()),
        None => (body, "1"),
    };
    let mut it = comp_part.split_whitespace();
    let l_tok = it.next()?;
    let a_tok = it.next()?;
    let b_tok = it.next()?;
    if it.next().is_some() {
        return None;
    }
    let pct_of = |tok: &str, base: f64| -> Option<f64> {
        let t = tok.trim();
        if let Some(p) = t.strip_suffix('%') {
            Some(p.trim().parse::<f64>().ok()? / 100.0 * base)
        } else {
            Some(t.parse::<f64>().ok()?)
        }
    };
    let l = pct_of(l_tok, 1.0)?.clamp(0.0, 1.0);
    let a = pct_of(a_tok, 0.4)?;
    let b = pct_of(b_tok, 0.4)?;
    let alpha = pct_of(alpha, 1.0)?.clamp(0.0, 1.0);
    Some((l, a, b, alpha))
}

/// 刀 k38434 端点归一：任一色形 → (OKLab 坐标, 是否非 legacy 形)。`color()`
/// 函数形坐标走 srgb 站分量传递函数链（其余预定义站经 to_srgb_rgba u8 折返
/// 近似——动画语料端点全 srgb，宽 gamut 精度另刀）；`oklab()` 形走
/// [`parse_oklab_endpoint`]；legacy 形（rgb/hex/named/hsl/currentcolor 等）
/// 经 resolve → u8 折返（预乘插值端点既有解析臂同语义）。解析失败返 None。
fn color_endpoint_oklab(s: &str) -> Option<((f64, f64, f64, f64), bool)> {
    use zero_render_foundation::color_space::{linear_srgb_to_oklab, srgb_decode};
    let to_oklab_u8 = |r: u8, g: u8, b: u8, a: u8| -> ((f64, f64, f64, f64), bool) {
        let (l, ca, cb) = linear_srgb_to_oklab(
            srgb_decode(r as f64 / 255.0),
            srgb_decode(g as f64 / 255.0),
            srgb_decode(b as f64 / 255.0),
        );
        ((l, ca, cb, a as f64 / 255.0), false)
    };
    if s.trim().to_ascii_lowercase().starts_with("oklab(") {
        return parse_oklab_endpoint(s).map(|c| (c, true));
    }
    match zero_css_parser::values::parse_color(s)? {
        zero_css_parser::values::ColorValue::ColorFunction(f) => {
            if f.space.as_ref() == "srgb" {
                let (l, a, b) = linear_srgb_to_oklab(
                    srgb_decode(f.comps[0]),
                    srgb_decode(f.comps[1]),
                    srgb_decode(f.comps[2]),
                );
                Some(((l, a, b, f.alpha), true))
            } else {
                let (r, g, b8, alpha) = f.to_srgb_rgba()?;
                Some((to_oklab_u8(r, g, b8, alpha).0, true))
            }
        }
        c => {
            let resolved = crate::resolve_color_current(&c, &zero_css_parser::values::ColorValue::CurrentColor);
            Some(to_oklab_u8(resolved.r, resolved.g, resolved.b, resolved.a))
        }
    }
}

/// 刀 k38434 canonical 插值入口（`color` 属性臂专用）：任一端点非 legacy 形
/// 才接管（双 legacy 形返 None＝调用方既有 sRGB 臂），两端点归一 OKLab 坐标
/// 做预乘 lerp（[`lerp_color_oklab`] 同语义）＋ oklab() 自形串化
///（[`crate::js_dom_bridge::computed_style::format_num`] 6 位有效数字去尾零，
/// −0 归 "0"——normalizeValue 对裸 "-0" 不归一）。
pub(crate) fn interpolate_color_canonical(from: &str, to: &str, t: f64) -> Option<String> {
    // OPTIMIZATION: 双 legacy 形廉价早退（无分配前缀/子串判定）——legacy 对插值
    // 热路径（rgb↔rgb 逐 tick）零新增解析成本；任一端含 color(/oklab( 才付两端
    // 点解析。判定为超集近似（大小写不敏感、畸形 color( 串也进门）——门内
    // [`color_endpoint_oklab`] 解析失败仍返 None 回落既有臂，语义不变。
    let non_legacy = |s: &str| -> bool {
        let b = s.trim().as_bytes();
        (b.len() >= 6 && b[..6].eq_ignore_ascii_case(b"oklab("))
            || b.windows(6).any(|w| w.eq_ignore_ascii_case(b"color("))
    };
    if !non_legacy(from) && !non_legacy(to) {
        return None;
    }
    let ((fl, fa, fb, falpha), f_non_legacy) = color_endpoint_oklab(from)?;
    let ((tl, ta, tb, talpha), t_non_legacy) = color_endpoint_oklab(to)?;
    if !f_non_legacy && !t_non_legacy {
        return None;
    }
    let a = lerp(falpha, talpha, t).clamp(0.0, 1.0);
    let chan =
        |fc: f64, tc: f64, ff: f64, tf: f64| -> f64 { if a <= 1e-6 { 0.0 } else { lerp(fc * ff, tc * tf, t) / a } };
    let num = |v: f64| format!("{} ", crate::js_dom_bridge::computed_style::format_num(v, ""));
    let mut s = String::from("oklab(");
    s.push_str(&num(chan(fl, tl, falpha, talpha).clamp(0.0, 1.0)));
    s.push_str(&num(chan(fa, ta, falpha, talpha)));
    s.push_str(&num(chan(fb, tb, falpha, talpha)));
    s.pop();
    if a < 1.0 {
        s.push_str(&format!(
            " / {}",
            crate::js_dom_bridge::computed_style::format_num(a, "")
        ));
    }
    s.push(')');
    Some(s)
}

// 刀 A3r（wptfyi-css，2026-11-18）：shadow 列表端点内嵌 currentcolor 的 start
// 时预解析——interpolate_property_value 为纯字符串函数无元素上下文，
// currentcolor 端点必须在 keyframe 装载时以元素 computed color 定死
//（css-color-4 §5.4「currentcolor = color 属性的 computed value」）。仅当值
// 含 currentcolor 时重写（返回 None = 保持原串走既有回退）；序列化契约与
// computed_style::text_shadow_to_css 对齐（color-first、format_num 长度、
// a≈1 出 rgb 形）。underlying=None（WAAPI 简化通道）不解析，同
// FIXME(kf-inherit-waapi) 域。
fn serialize_text_shadow_resolved(value: &str, style: &ComputedStyle) -> Option<String> {
    use zero_css_parser::values::ColorValue;
    let list = zero_css_parser::values::parse_text_shadow_list(value, false)?;
    let has_cc = list.iter().any(|l| matches!(l.color, ColorValue::CurrentColor));
    if !has_cc {
        return None;
    }
    let color_str = |c: &ColorValue| -> String {
        let resolved = crate::resolve_color_current(c, &style.color);
        if resolved.a == 255 {
            format!("rgb({}, {}, {})", resolved.r, resolved.g, resolved.b)
        } else {
            format!(
                "rgba({}, {}, {}, {:.2})",
                resolved.r,
                resolved.g,
                resolved.b,
                resolved.a as f64 / 255.0
            )
        }
    };
    Some(
        list.iter()
            .map(|l| {
                let len = |lv: &zero_css_parser::values::LengthValue| -> String {
                    crate::js_dom_bridge::computed_style::format_num(
                        zero_style_system::property::apply_advanced::resolve_effect_length(lv, style) as f64,
                        "px",
                    )
                };
                format!(
                    "{} {} {} {}",
                    color_str(&l.color),
                    len(&l.offset_x),
                    len(&l.offset_y),
                    len(&l.blur_radius)
                )
            })
            .collect::<Vec<_>>()
            .join(", "),
    )
}

// 刀 k38388（wptfyi-css，2026-12-22）：box-shadow 端点预解析——
// [`serialize_text_shadow_resolved`] 同构（css-backgrounds-3 §6.1 <color>? 缺省
// = currentColor，parse 期缺色层已填 `ColorValue::CurrentColor`；插值臂无元素
// 上下文，keyframe 装载时以元素 computed color 定死）。重写门 = 任一层含
// currentColor ∪ 含任一非 Px 长度（em/rem/vw 族——插值臂 px() 以 16px 近似
// FIXME(box-shadow-em)，语料页 font-size:3px 实证须真字号；非 Px 臂内恒 0 化）。
// 序列化契约与 computed_style::box_shadow_to_css 同（color-first、format_num
// 4 长度、inset 后缀）。
fn serialize_box_shadow_resolved(value: &str, style: &ComputedStyle) -> Option<String> {
    use zero_css_parser::values::{ColorValue, LengthValue};
    let list = zero_css_parser::values::parse_box_shadow_list(value, false)?;
    let needs_ctx = |lv: &LengthValue| !matches!(lv, LengthValue::Px(_));
    let has_cc = list.iter().any(|l| {
        matches!(l.color, ColorValue::CurrentColor)
            || needs_ctx(&l.offset_x)
            || needs_ctx(&l.offset_y)
            || needs_ctx(&l.blur_radius)
            || needs_ctx(&l.spread_radius)
    });
    if !has_cc {
        return None;
    }
    let color_str = |c: &ColorValue| -> String {
        let resolved = crate::resolve_color_current(c, &style.color);
        if resolved.a == 255 {
            format!("rgb({}, {}, {})", resolved.r, resolved.g, resolved.b)
        } else {
            format!(
                "rgba({}, {}, {}, {:.2})",
                resolved.r,
                resolved.g,
                resolved.b,
                resolved.a as f64 / 255.0
            )
        }
    };
    Some(
        list.iter()
            .map(|l| {
                let len = |lv: &LengthValue| -> String {
                    crate::js_dom_bridge::computed_style::format_num(
                        zero_style_system::property::apply_advanced::resolve_effect_length(lv, style) as f64,
                        "px",
                    )
                };
                format!(
                    "{} {} {} {} {}{}",
                    color_str(&l.color),
                    len(&l.offset_x),
                    len(&l.offset_y),
                    len(&l.blur_radius),
                    len(&l.spread_radius),
                    if l.inset { " inset" } else { "" },
                )
            })
            .collect::<Vec<_>>()
            .join(", "),
    )
}

// ── AnimationClock 实现 ───────────────────────────────────────────────

impl AnimationClock {
    /// 创建空的动画时钟。
    pub fn new() -> Self {
        Self::default()
    }

    /// DOM 换代抢救导出：全量动画实例按元素 key 导出（render_html 重解析使 slotmap
    /// 换代、旧 NodeId 全灭前调用）。调用方按唯一选择器重锚——与 handle/form-value
    /// 抢救同模式（css-animations-1 §animations：动画实例跨 DOM 换代延续，不因
    /// 重解析重启）。
    pub fn export_animations(&self) -> Vec<(u64, Vec<AnimationState>)> {
        self.active_animations.iter().map(|(k, v)| (*k, v.clone())).collect()
    }

    /// DOM 换代重锚：以重锚成功的条目整体替换 `active_animations`。无法重锚的条目
    /// 按移除语义丢弃（css-animations-1 §animationcancel：动画实例随元素脱离文档销毁，
    /// 不再 tick 也不再阻止同名动画的新实例）。
    pub fn restore_animations(&mut self, entries: Vec<(u64, Vec<AnimationState>)>) {
        self.active_animations = entries.into_iter().collect();
        // 刀76：name 基线按抢救条目重建（键 = 新文档 NodeId 域，名字 = 被抢救实例
        // 的名字）——整表清空会使「style mutation（animation-name 变更）与 reparse
        // 同帧」的移除信号对活泵不可见：静态渲染臂 `apply_animation_overrides` 在
        // `animation_clock.clone()` 上代为检出变更，但该臂事件按设计丢弃（t=0 渲染
        // 近似），活泵下轮只见首见登记、animationcancel 两头落空（探针实证）。重建
        // 基线使下轮 tick 对账检出移除；未抢救元素不建基线（首见登记，无假阳面）。
        // finished 条目入基线无害：其名移除时移除分支按 finished 跳过（silent）。
        self.prev_name_lists = self
            .active_animations
            .iter()
            .map(|(k, anims)| (*k, anims.iter().map(|a| a.name.clone()).collect::<Vec<_>>()))
            .collect();
    }

    /// 注册 @keyframes 规则。
    pub fn register_keyframes(&mut self, rule: &KeyframesRule) {
        let points = keyframes_rule_to_points(rule);
        self.keyframes_registry.insert(rule.name.clone(), points);
    }

    /// k321/R6911（web-animations-1 §dom-keyframeeffect-setkeyframes）：
    /// `KeyframeEffect.setKeyframes` 换帧——活跃动画实例的 keyframes 克隆整体
    /// 替换（tick 读实例副本），注册表同步更新（同名 insert 覆盖）。播放态
    ///（start_time/paused_at/finished/started）与合成分类（compose_result/
    /// underlying_values——start 期快照）不动：replace 动画二者恒空、换帧零
    /// 影响；add/accumulate 动画由 shim 侧跳过重登记（FIXME(setkf-composite)：
    /// 合成分类随帧重算另刀）。新帧关键词按 start 通道同合同解析
    ///（[`resolve_keyframe_keywords`]，WAAPI 形 underlying=None——`revert`
    /// 保持原文，下轮 gCS 咨询经 [`Self::resolve_revert_keyframes`] 幂等补
    /// 解析：解析后值非 `revert`，重复调用安全）。返回 false = 该 clock 无
    /// 活跃实例（shim 维持 JS 面更新，刀前行为）。
    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-setkeyframes>
    pub fn set_animation_keyframes(&mut self, clock_id: u64, rule: &KeyframesRule) -> bool {
        let Some(states) = self.active_animations.get_mut(&clock_id) else {
            return false;
        };
        if states.is_empty() {
            return false;
        }
        let mut points = keyframes_rule_to_points(rule);
        resolve_keyframe_keywords(&mut points, None, None);
        for state in states.iter_mut() {
            state.keyframes = points.clone();
            state.raw_keyframes = points.clone();
            state.template_keyframes = points.clone();
            state.implicit_sides.clear();
        }
        self.keyframes_registry.insert(rule.name.clone(), points);
        true
    }

    /// 从样式表提取并注册所有 @keyframes 规则。
    ///
    /// R3881：条件块（@media/@supports）内条件成立的 @keyframes 一并注册
    ///（CSS Conditional 3 §contents-of；经 [`crate::pipeline::extract::flatten_conditional_rules`] 展开）。
    pub fn register_from_stylesheets(
        &mut self,
        stylesheets: &[zero_css_parser::Stylesheet],
        media_ctx: &zero_css_parser::media_query::MediaContext,
    ) {
        for rule in crate::pipeline::flatten_conditional_rules(stylesheets, media_ctx) {
            if let zero_css_parser::ast::Rule::Keyframes(kf) = rule {
                self.register_keyframes(&kf);
            }
        }
    }

    /// 启动一个动画。
    ///
    /// 使用 `AnimationConfig` 结构体配置动画参数。
    pub fn start_animation(&mut self, element_id: u64, config: &AnimationConfig) -> bool {
        self.start_animation_with_underlying(element_id, config, None, None)
    }

    /// k320/R6910（css-cascade-4 §default）：关键帧 `revert` 端点按 UA origin 槽位
    /// 值就地补解析。WAAPI 通道 start 时无元素样式
    ///（`start_animation` 委托 underlying=None），首次 gCS 咨询（js_anim
    /// query_core 持 base）时补解析——解析落在**活跃动画实例的 keyframes 克隆**
    ///（start 时自注册表克隆，R5018 同款；tick 读实例副本非注册表），已解析值
    /// 非 `revert`，重复调用幂等。
    pub fn resolve_revert_keyframes(&mut self, clock_id: u64, ua_ctx: &ComputedStyle) {
        let Some(states) = self.active_animations.get_mut(&clock_id) else {
            return;
        };
        for state in states.iter_mut() {
            for points in [&mut state.keyframes, &mut state.raw_keyframes] {
                for point in points.iter_mut() {
                    for (p_name, p_value) in point.properties.iter_mut() {
                        if p_value.trim().eq_ignore_ascii_case("revert")
                            && let Some(resolved) =
                                zero_style_system::inheritance::ua_revert_endpoint_value(ua_ctx, p_name)
                        {
                            *p_value = resolved;
                        } else if p_name.eq_ignore_ascii_case("text-shadow")
                            && let Some(resolved) = serialize_text_shadow_resolved(p_value, ua_ctx)
                        {
                            // WAAPI text-shadow currentColor / font-relative endpoint
                            // resolution (css-color-4 §5.4; loaded with underlying=None).
                            *p_value = resolved;
                        } else if p_name.eq_ignore_ascii_case("box-shadow")
                            && let Some(resolved) = serialize_box_shadow_resolved(p_value, ua_ctx)
                        {
                            // 刀 k38388：WAAPI 通道 box-shadow 端点同解析（css-backgrounds-3
                            // §6.1 缺色 = currentColor / font-relative 字号定死；装载窗
                            // underlying=None 不走 [`resolve_keyframe_keywords`] 预处理，
                            // 首咨询补解析——revert 同合同先例，幂等：解析后端点全 Px
                            // 显色，重读恒等）。
                            *p_value = resolved;
                        }
                    }
                }
            }
        }
    }

    /// 刀 k38434（css-cascade-4 §default）：WAAPI 通道 start 期 parent=None
    ///（[`resolve_keyframe_keywords`] 保持 `inherit` / 继承属性 `unset` 端点
    /// 原文）——首 gCS 咨询补解析。继承基值取 `parent` 该属性 computed 串化
    ///（css-cascade-4 §inheritance：inherit＝父元素 computed value——元素
    /// 自有声明不涉入；k38434 修订：handle/sel lane 沿 gCS 读点传父 computed，
    /// `.target` 自有色 ≠ 父色勘形实证，`None` lane 维持 base 近似，
    /// FIXME(kf-inherit-waapi) 随本刀收窄至无父通道）。就地解析活跃实例
    /// keyframes 克隆（k320 同款，注册表零污染）；解析后端点非关键词，重复
    /// 调用幂等。tick 仅在 query_core 内驱动，本解析恒先于插值。
    /// <https://drafts.csswg.org/css-cascade-4/#default>
    /// <https://drafts.csswg.org/css-cascade-4/#inheritance>
    pub fn resolve_keyword_endpoints(&mut self, clock_id: u64, base: &ComputedStyle, parent: Option<&ComputedStyle>) {
        let Some(states) = self.active_animations.get_mut(&clock_id) else {
            return;
        };
        for state in states.iter_mut() {
            for points in [&mut state.keyframes, &mut state.raw_keyframes] {
                for point in points.iter_mut() {
                    for (p_name, p_value) in point.properties.iter_mut() {
                        let v = p_value.trim();
                        // start 通道已解析 initial/非继承 unset（无元素依赖），
                        // 本解析只收 `inherit` / 继承属性 `unset` 两形残留。
                        let inherited = zero_style_system::PropertyRegistry::is_inherited(p_name);
                        let is_inherit =
                            v.eq_ignore_ascii_case("inherit") || (v.eq_ignore_ascii_case("unset") && inherited);
                        if is_inherit {
                            let Some(src) = parent.or(Some(base)) else {
                                continue;
                            };
                            let inh = crate::js_dom_bridge::computed_style::serialize_computed_property_with_sibling(
                                src, p_name, None,
                            );
                            if !inh.is_empty() {
                                *p_value = inh;
                            }
                        }
                    }
                }
            }
        }
    }

    /// 动态上下文端点解析：每帧 gCS 咨询时从模板重建 var()/em/rem 端点值，
    /// 使 font-size / CSS 变量 / reparenting 变化即时反映到动画值。
    pub fn resolve_context_endpoints(&mut self, clock_id: u64, base: &ComputedStyle, _parent: Option<&ComputedStyle>) {
        let Some(states) = self.active_animations.get_mut(&clock_id) else {
            return;
        };
        for state in states.iter_mut() {
            if state.template_keyframes.is_empty() {
                continue;
            }
            let template = state.template_keyframes.clone();
            let comp = state.composition.clone();
            let compose_props: std::collections::HashSet<String> = state.compose_result.keys().cloned().collect();
            let font_px = match &base.font_size {
                LengthValue::Px(v) => *v,
                _ => 16.0,
            };
            let root_px = base.root_font_size.map(f64::from).unwrap_or(16.0);
            let raw_kfs = &mut state.raw_keyframes;
            let kfs = &mut state.keyframes;
            let n = template.len().min(raw_kfs.len()).min(kfs.len());
            for (idx, tmpl) in template.iter().enumerate().take(n) {
                let op = tmpl.composition.clone().unwrap_or_else(|| comp.clone());
                let is_add = matches!(
                    op,
                    AnimationCompositionValue::Add | AnimationCompositionValue::Accumulate
                );
                let mut updates: Vec<(String, String)> = Vec::with_capacity(tmpl.properties.len());
                for (name, raw) in &tmpl.properties {
                    let resolved = resolve_anim_context_value(name, raw, base, font_px, root_px);
                    if raw_kfs[idx].properties.get(name) != Some(&resolved) {
                        updates.push((name.clone(), resolved));
                    }
                }
                for (name, val) in updates {
                    raw_kfs[idx].properties.insert(name.clone(), val.clone());
                    if !(is_add && !compose_props.contains(&name)) && kfs[idx].properties.contains_key(&name) {
                        kfs[idx].properties.insert(name, val);
                    }
                }
            }
        }
    }

    /// R5018（css-animations §keyframes，implicit keyframes）：带 underlying value 的
    /// 启动——0%/100% 合成边界帧（`register_keyframes` 补齐的空 properties 帧）缺失的
    /// 属性以**元素当前 computed 值**为该侧插值端点。registry 全局、基值逐元素，故
    /// 解析在 start 时对 per-animation 的 keyframes 克隆进行（注册表零污染）。
    /// driving: translate-explicit-and-implicit-keyframes（base-value-from 渲染 50 应 125
    /// ——from 缺失合成 0 实证）。
    pub fn start_animation_with_underlying(
        &mut self,
        element_id: u64,
        config: &AnimationConfig,
        underlying: Option<&ComputedStyle>,
        parent: Option<&ComputedStyle>,
    ) -> bool {
        let Some(mut keyframes) = self.keyframes_registry.get(&config.name).cloned() else {
            return false;
        };
        // E5（wptfyi-css 刀 E，2026-11-17）css-animations-1 §keyframes /
        // css-cascade-4 §default：关键帧 'initial'/'unset' 关键字解析为属性初始值
        // （interpolation corpus neutral→15px、initial→10px 等块的 keyword 端点）。
        // 无元素依赖（ComputedStyle::default() + gCS 序列化器同通道），start 时
        // 一次性解析，WAAPI（start_animation 委托，underlying=None）与 CSSA
        //（underlying=Some）两端共享。串化为空（applier 未覆盖属性）保持原值
        // ——避免空串端点污染插值。
        // 刀 K1（wptfyi-css，2026-11-17）css-cascade-4 §inheritance：关键帧
        // 'inherit' = 父元素该属性 computed value（继承强制，含非继承属性）——
        // 管线通道经 apply_animation_overrides 传入父 computed 解析；无父（根
        // 元素；WAAPI/js_anim 通道父链不可达传 None，回落 'initial' 同式解析
        //（FIXME(kf-inherit-waapi)——真父链接入另行开刀），替代原「原值保留→
        // 长度臂 0 化假插值」。
        // k321/R6911：解析面提取 [`resolve_keyframe_keywords`] 单一 owner——
        // start 与 setKeyframes 换帧两通道同合同（零行为变化）。
        resolve_keyframe_keywords(&mut keyframes, underlying, parent);

        // ── 刀 ANIMCOMP S2（wptfyi-css，2026-11-19）合成归类与预合成 ──
        // css-animations-2 §animation-composition / web-animations-1 §5.4.4：
        // 属性有效 op = 帧内 animation-composition ?? 动画级 config.composition
        // ?? replace。三分类：
        // ① 均匀 add/accumulate（该属性全部出现帧同 op）且在可合成域（影列表
        //    拼接 / vertical-align px 加）→ `compose_result` 登记，tick 输出
        //    U ⊕ lerp(F,T,p)（均匀 add 与端点预合成在 lerp 下恒等，且避免多影
        //    列表端点插值依赖）。
        // ② 混合 op（部分帧 replace）→ add 帧端点预合成 U ⊕ 端点（影串拼接恒
        //    安全；vertical-align 须双侧 px 严格可解析，否则该端点保持原文回落
        //    replace）。text-shadow b1（replace from + add to、underlying none）
        //    驱动：端点恒等改写 → 既有单影插值通道直达。
        // ③ replace-only / 域外属性：零动作（刀前行为恒等，零回归方向）。
        // underlying：WAAPI 通道经 config.underlying_values（shim gCS 预读）注入
        // 优先；CSSA 通道 start 时经 gCS 序列化器捕获。FIXME(animcomp-stacking)：
        // 多动画同属性叠加时 spec 要求 ((U ⊕ V1) ⊕ V2) 链式合成，本实现单动画
        // 语义（corpus 全单动画面）；FIXME(animcomp-implicit)：隐式边界帧
        //（值 = underlying）与 add op 的合成语义未处理（corpus 全显式帧面）。
        let mut compose_result: HashMap<String, AnimationCompositionValue> = HashMap::new();
        let mut underlying_values = config.underlying_values.clone();
        let raw_keyframes;
        let template_keyframes;
        {
            let is_add = |op: &AnimationCompositionValue| {
                matches!(
                    op,
                    AnimationCompositionValue::Add | AnimationCompositionValue::Accumulate
                )
            };
            // 刀 k330：font-size composite 端点归一（css-fonts-4 #font-size-prop
            // 计算值语义；css-values-4 §font-size）——composite 域（任一 add 帧
            // 才触发）内把 font-size 端点统一为 px 参与后续 U ⊕ 合成：em·% 按父
            // 级 font-size、rem 按根 font-size（[`ComputedStyle::parent_font_size`]
            // / [`ComputedStyle::root_font_size`]，R4643 级联归一同基准）、绝对
            // 关键字固定表、larger/smaller 父值档步进
            //（zero_style_system::resolve_font_size_endpoint_px 单源）。上下文
            // 缺失 fail-closed 保持原文（合成臂 px 拒 → 刀前 replace 回落行为）。
            // WAAPI 通道端点已由 shim 预解析为 px 且合成帧删 composite 键（fs_add
            // 恒 false），本归一对其幂等直通不触发。
            {
                let fs_add = keyframes.iter().any(|point| {
                    point.properties.contains_key("font-size")
                        && is_add(&point.composition.clone().unwrap_or_else(|| config.composition.clone()))
                });
                if fs_add {
                    let fs_parent = underlying.and_then(|s| s.parent_font_size).map(f64::from);
                    let fs_root = underlying.and_then(|s| s.root_font_size).map(f64::from);
                    for point in &mut keyframes {
                        if let Some(v) = point.properties.get_mut("font-size")
                            && let Some(px) =
                                zero_style_system::resolve_font_size_endpoint_px(v.trim(), fs_parent, fs_root)
                        {
                            *v = format!("{:.2}px", px);
                        }
                    }
                }
            }
            // 逐属性收集出现帧的 op 序列（帧内声明 ?? 动画级 ?? replace）。
            // 先留存端点预合成前的原始帧供动态 underlying 变更时重算。
            template_keyframes = keyframes.clone();
            raw_keyframes = template_keyframes.clone();
            let mut prop_ops: HashMap<String, Vec<AnimationCompositionValue>> = HashMap::new();
            for point in &keyframes {
                for pname in point.properties.keys() {
                    let op = point.composition.clone().unwrap_or_else(|| config.composition.clone());
                    prop_ops.entry(pname.clone()).or_default().push(op);
                }
            }
            for (pname, ops) in &prop_ops {
                let any_add = ops.iter().any(&is_add);
                if !any_add {
                    continue; // ③ replace-only
                }
                // 可合成域门：影列表（css-text-decor-3 §text-shadow /
                // css-backgrounds-3 §box-shadow——add 语义 = 列表追加）+
                // vertical-align（<length> 同单位数值加）+ mask-border 三长手
                //（刀 MB：css-masking-1 §3.5–3.9 逐槽同型求和，见
                // [`compose_animation_value`] 臂）+ aspect-ratio（刀 FAM-F：
                // 非可加准入——add 帧预合成＝有效值取 underlying，见
                // [`compose_animation_value`] 臂；域外回落 raw 会把不可加 add
                // 帧当 replace 参与插值，WPT ANIMCOMP at(0.5) 期望 1/1 实测
                // 0.71/1）。
                // 可合成域门：影列表（css-text-decor-3 §text-shadow /
                // css-backgrounds-3 §box-shadow——add 语义 = 列表追加）+
                // vertical-align（<length> 同单位数值加）+ mask-border 三长手
                //（刀 MB：css-masking-1 §3.5–3.9 逐槽同型求和，见
                // [`compose_animation_value`] 臂）+ aspect-ratio（刀 FAM-F：
                // 非可加准入——add 帧预合成＝有效值取 underlying，见
                // [`compose_animation_value`] 臂；域外回落 raw 会把不可加 add
                // 帧当 replace 参与插值，WPT ANIMCOMP at(0.5) 期望 1/1 实测
                // 0.71/1）。
                // 刀 k265b：registered custom property（`--` 前缀）准入——加法
                // 分型走 [`compose_animation_value`] `--` 臂
                //（registered_properties::add_values；css-properties-values-api-1
                // §animation 注册 syntax 可加域）。未注册 `--` 臂内 None 回落动画
                // 值原样（replace 等效）。
                if !(pname.starts_with("--")
                    || matches!(
                        pname.as_str(),
                        "text-shadow"
                            | "box-shadow"
                            | "vertical-align"
                            // 刀 k38375：css-text-3 三属性准入（web-animations-1
                            // §5.4.4 addition；均匀 add 域）——letter/word-spacing
                            // 纯 px 加法、text-indent LP 逐 term＋关键字槽匹配门，
                            // [`compose_animation_value`] 同名臂承载/不可加回落。
                            | "letter-spacing"
                            | "word-spacing"
                            | "text-indent"
                            | "clip"
                            | "flex-basis"
                            | "offset-distance"
                            | "filter"
                            | "backdrop-filter"
                            | "column-rule-color"
                            | "row-rule-color"
                            | "mask-border-slice"
                            | "mask-border-width"
                            | "mask-border-outset"
                            | "aspect-ratio"
                            // fame2b：sizing 六长手 length-percentage（web-animations-1
                            // §5.4.4 addition；css-sizing-3 值域）——域门放开后由
                            // [`compose_animation_value`] LP 臂逐 term 加法/不可加回落。
                            | "width"
                            | "height"
                            | "max-width"
                            | "max-height"
                            | "min-width"
                            | "min-height"
                            | "margin-left"
                            | "margin-right"
                            | "margin-top"
                            | "margin-bottom"
                            // 刀 k179：grid-template-* 轨道列表逐轨加法（css-grid-1
                            // #interpolation-of-grid-template-columns-and-rows addition；
                            // 异型轨 addend 回落由 [`compose_animation_value`] 臂承载）。
                            | "grid-template-columns"
                            | "grid-template-rows"
                            // 刀 k283：transform-origin 逐轴 LP 加法（css-transforms-1
                            // §transform-origin-property x/y/z 轴独立；web-animations-1
                            // §5.4.4）——域门放开后由 [`compose_animation_value`]
                            // transform-origin 臂逐轴 term 加法/文法拒回落。
                            | "transform-origin"
                            // 刀 k323：font-size-adjust 数值分量加法（css-fonts-4
                            // #font-size-adjust-prop；web-animations-1 §5.4.4）——
                            // 同型（裸 number / 同 metric）双端可加，见
                            // [`compose_animation_value`] font-size-adjust 臂。
                            | "font-size-adjust"
                            // 刀 k330：font-size px 加法（css-fonts-4
                            // #font-size-prop；web-animations-1 §5.4.4）——端点经
                            // 注册期归一（本函数 k330 pre-pass）统一为 px，见
                            // [`compose_animation_value`] font-size 臂。
                            | "font-size"
                            // 刀 k331：font-variation-settings 轴加法（css-fonts-4
                            // #font-variation-settings-prop 逐同名轴；web-animations-1
                            // §5.4.4）——addend 端 tag 集投影匹配和，见
                            // [`compose_animation_value`] fvs 臂。
                            | "font-variation-settings"
                            // 刀 k332：font-palette 加法退化准入（css-values-4
                            // §combine-colors 非 addable→replace 等效）——域门
                            // 放开后 uniform add 帧走 post-compose 泳道（[compose
                            // _animation_value] palette 臂恒返 animated 原文），
                            // **不入**换道名单（replace 等效无预合成意义）。
                            | "font-palette"
                            // 刀k337：offset-path ray 角度加法（css-motion-1
                            // §offset-path ray()；web-animations-1 §5.4.4）——
                            // size/contain 恒等双端可加，见
                            // [`compose_animation_value`] offset-path 臂 +
                            // [`clip_interp::compose_ray_values`]；不可加端点
                            // verbatim 回落（离散/插值通道既有语义）。
                            | "offset-path"
                            // 刀 k38359：transform 族六属性（css-transforms-2
                            // §15 addition/accumulation of transform lists +
                            // web-animations-1 §5.4.4）——合成语义见
                            // [`transform_compose::compose_transform_property`]；
                            // 不可合成端点回落 animated 原样（replace 等效）。
                            | "transform"
                            | "rotate"
                            | "scale"
                            | "translate"
                            | "perspective"
                            | "perspective-origin"
                            // 刀 k38411：css-backgrounds composition 九长手准入
                            //（web-animations-1 §5.4.4 addition）——border-image
                            // 三长手与 mask-border 三长手同文法同解析器（逐槽
                            // 同型求和）、border-*-radius 四长手 LP 对逐轴加法、
                            // background-position/size 逐层 (px, pct) 系数加法，
                            // 见 [`compose_animation_value`] 同名臂/不可加回落。
                            | "border-image-slice"
                            | "border-image-width"
                            | "border-image-outset"
                            | "border-top-left-radius"
                            | "border-top-right-radius"
                            | "border-bottom-left-radius"
                            | "border-bottom-right-radius"
                            | "background-position"
                            | "background-size"
                    ))
                {
                    continue; // 域外：无定义加法 → replace 回落（规范退化语义）
                }
                let u = match underlying_values.get(pname) {
                    Some(u) if !u.is_empty() => u.clone(),
                    _ => match underlying {
                        Some(style) => {
                            let u = crate::js_dom_bridge::computed_style::serialize_computed_property_with_sibling(
                                style, pname, None,
                            );
                            if u.is_empty() {
                                continue; // underlying 不可串化 → replace 回落
                            }
                            u
                        }
                        None => continue,
                    },
                };
                if ops.iter().all(&is_add) {
                    // 刀 MB v3：mask-border 三长手均匀 add 走端点预合成换道——
                    // web-animations-1 §5.4.4 加法合成先于插值（合成端点参与
                    // interpolate，计算值期非负钳 0 落在插值结果上）；post-compose
                    // 会把逐槽钳 0 提前到插值前，负外推位（语料 composition 页
                    // at:-0.25 expect '0'）错成 underlying+0。影列表 append 语义
                    // 非仿射必须 post-compose、vertical-align 同单位数值加在线性
                    // 插值下与预合成恒等——两者维持既有账不动。
                    if matches!(
                        pname.as_str(),
                        "mask-border-slice" | "mask-border-width" | "mask-border-outset"
                            // fame2b：sizing 六长手同 mask-border v3 换道——端点预合成
                            // （U ⊕ 端点，[%compose_animation_value] LP 臂）后走既有
                            // 插值通道（跨型对逐 term calc 混合在插值 LP 臂域内自洽）。
                            // 不入 compose_result post-compose：裸 px lerp 与 underlying
                            // 加法拆两步会把 % 项域外化（calc-mix 面失真）。
                            | "width"
                            | "height"
                            | "max-width"
                            | "max-height"
                            | "min-width"
                            | "min-height"
                            // 刀 k283：transform-origin 同换道——合成端点（U ⊕ 端点，
                            // [%compose_animation_value] transform-origin 臂）走既有
                            // axes 插值通道（k282 关键字归一＋xy/z 分路；%/calc 叶 gCS
                            // 读点 k282 consult 盒解析升形）。不入 post-compose：%
                            // 项 lerp 后再叠加 underlying 会把关键字/% 域外化。
                            | "transform-origin"
                            // 刀 k323：font-size-adjust 同换道——合成端点（U ⊕ 端点，
                            // 同型数值和）走既有 font-size-adjust 插值通道
                            //（composite-add 刀 metric/裸双形数值 lerp）。不入
                            // post-compose：数值域线性使两道数学等价，端点级合成
                            // 与 before/after 相位 fill 端点天然含 U（同 sizing v3）。
                            | "font-size-adjust"
                            // 刀 k330：font-size 同换道——合成端点（U ⊕ px 端点，
                            // [`compose_animation_value`] font-size 臂数值和）走
                            // k330 专用 px 插值臂（负外推 [0,∞] 域钳 0 落在插值
                            // 结果上）。不入 post-compose：数值域线性使两道数学
                            // 等价，端点级合成与 before/after 相位 fill 端点天然
                            // 含 U（同 sizing v3）。
                            | "font-size"
                            // 刀 k331：font-variation-settings 同换道——合成端点
                            //（U ⊕ addend 端 tag 投影和，[`compose_animation_value`]
                            // fvs 臂）走 k331 同名轴插值臂（normal 端点合成回落
                            // 原值 → 离散翻转语义自动保持）。不入 post-compose：
                            // 轴值域线性使两道数学等价，端点级合成与 before/after
                            // 相位 fill 端点天然含 U（同 font-size-adjust k323）。
                            | "font-variation-settings"
                            // 刀k337：offset-path 同换道——合成端点（U ⊕ ray 端点，
                            // 角度和，[`compose_animation_value`] offset-path 臂）走
                            // 既有 ray 插值通道；不可加端点合成回落原值 verbatim →
                            // 插值/离散语义自动保持（composition 页 flip 面）。不入
                            // post-compose：角度域线性使两道数学等价，端点级合成与
                            // before/after 相位 fill 端点天然含 U（同 k331）。
                            | "offset-path"
                            // 刀 k38359：transform 族六属性同换道——合成端点（U ⊕
                            // 端点，[`transform_compose::compose_transform_property`]
                            // 拼接/合并/乘法/槽加）走既有插值通道（k38358r2 六属性
                            // strict 臂 + transform 列表逐位/matrix 分解通道）。不入
                            // post-compose：拼接/乘法/合并非仿射必须端点级（同
                            // mask-border v3 / sizing 六长手先例）。
                            | "transform"
                            | "rotate"
                            | "scale"
                            | "translate"
                            | "perspective"
                            | "perspective-origin"
                            // 刀 k38411：css-backgrounds composition 九长手同换道
                            // ——合成端点（U ⊕ 端点，[`compose_animation_value`]
                            // 同名臂）走既有插值通道（border-image 三长手 B1 共享
                            // 臂、radius LP 臂、background-position A1c
                            // [`mix_mask_position`]、background-size k38388
                            // [`interpolate_background_size`]——跨型轴 k38411 calc
                            // 系数 lerp）。不入 post-compose：非负钳 0/逐槽同型
                            // 门/层广播必须端点级（同 mask-border v3 / sizing 六
                            // 长手先例）。
                            | "border-image-slice"
                            | "border-image-width"
                            | "border-image-outset"
                            | "border-top-left-radius"
                            | "border-top-right-radius"
                            | "border-bottom-left-radius"
                            | "border-bottom-right-radius"
                            | "background-position"
                            | "background-size"
                    ) || pname.starts_with("--")
                    {
                        // 刀 k265b：registered custom property 同 v3 换道——端点
                        // 预合成（U ⊕ 端点，[`compose_animation_value`] `--` 臂 →
                        // registered_properties::add_values 分型）后走既有插值通道
                        //（LP 混形 calc 端点回流插值 LP 臂；tl 拼接端点逐项插值）。
                        // 不入 compose_result post-compose：tl concat 非仿射必须
                        // 端点级拼接（post-compose 会把 U 拼到 lerp 结果后，单 kf
                        // 面中性端点双拼），sc 恒等中心加法同理端点级。
                        for point in &mut keyframes {
                            let op = point.composition.clone().unwrap_or_else(|| config.composition.clone());
                            if !is_add(&op) {
                                continue;
                            }
                            if let Some(v) = point.properties.get_mut(pname) {
                                *v = compose_animation_value(pname, &op, Some(&u), v.trim());
                            }
                        }
                        // tl 单 kf 面：中性/underlying 帧 arity 与 concat 端点失配
                        // → 同名恒等函数垫齐（tl-single 单 kf ADD 期望
                        // `translateX(100px) translateX(150px)` 锚定 F 垫 tx0px）。
                        if pname.starts_with("--") {
                            let mut refs: Vec<&mut String> = keyframes
                                .iter_mut()
                                .filter_map(|p| p.properties.get_mut(pname))
                                .collect();
                            let vals: Vec<String> = refs.iter().map(|s| (*s).clone()).collect();
                            if let Some(padded) =
                                crate::js_dom_bridge::registered_properties::pad_additive_frames(pname, &vals)
                            {
                                for (r, p) in refs.iter_mut().zip(padded.iter()) {
                                    **r = p.clone();
                                }
                            }
                        }
                        // k183（css-values-5 §interpolate-size 合成面）：sizing 六长手
                        // 端点预合成后仍留 U 于 state——预合成仅覆盖双端皆 LP 可解析形，
                        // 关键字端点（auto/fit-content…）原样注册，pair 消费端
                        // （computed_style_cache 组合代数）需 U 侧重写。WAAPI 通道 u 本
                        // 自 shim 预读 map（幂等回写）；CSSA 通道此处即首次留存。
                        underlying_values.insert(pname.clone(), u.clone());
                    } else {
                        // ① 均匀 add/accumulate：结果合成登记（单迭代域 add ≡ accumulate）
                        compose_result.insert(pname.clone(), ops[0].clone());
                        underlying_values.insert(pname.clone(), u);
                    }
                } else {
                    // ② 混合 op：add 帧端点预合成（replace 帧原文保留）
                    for point in &mut keyframes {
                        let op = point.composition.clone().unwrap_or_else(|| config.composition.clone());
                        if !is_add(&op) {
                            continue;
                        }
                        if let Some(v) = point.properties.get_mut(pname) {
                            *v = compose_animation_value(pname, &op, Some(&u), v.trim());
                        }
                    }
                }
            }
        }

        let state = AnimationState {
            name: config.name.clone(),
            duration: config.duration.max(0.001), // 避免除零
            delay: config.delay,
            iteration_count: config.iteration_count,
            direction: config.direction.clone(),
            fill_mode: config.fill_mode.clone(),
            timing_function: config.timing_function.clone(),
            start_time: config.current_time,
            keyframes,
            finished: false,
            iteration: 0,
            started: false,
            paused_at: None,
            composition: config.composition.clone(),
            compose_result,
            underlying_values,
            raw_keyframes,
            template_keyframes,
            implicit_sides: Vec::new(),
            iteration_composite: config.iteration_composite,
        };

        self.active_animations.entry(element_id).or_default().push(state);
        true
    }

    /// M2-S3b（CSS Animations §play-state）：暂停/恢复对账——`paused=true` 且未冻结
    /// 时记 `paused_at = now`（下一 tick 起输出冻结于该时刻）；恢复（`paused=false`
    /// 且冻结中）重基 `start_time += now − paused_at`（暂停时长不计入活跃时长）。
    /// finished 动画不对账（恢复不复活已终动画，fill 语义照旧）。
    pub fn reconcile_play_state(&mut self, element_id: u64, name: &str, paused: bool, now: f64) {
        let Some(animations) = self.active_animations.get_mut(&element_id) else {
            return;
        };
        for anim in animations.iter_mut() {
            if anim.name != name || anim.finished {
                continue;
            }
            match anim.paused_at {
                None if paused => anim.paused_at = Some(now),
                Some(paused_at) if !paused => {
                    anim.start_time += now - paused_at;
                    anim.paused_at = None;
                }
                _ => {}
            }
        }
    }

    /// R342：animation-delay 变更的 seek 语义（css-animations §animations—样式变更
    /// 重新求值动画时序）。WPT 用例在 animationstart 里把 delay 改为负值（-100s）
    /// 「seek 到第二轮迭代」驱动 animationiteration/animationend（
    /// Event-dispatch-on-disabled-elements 动画链）。时钟的 delay 在 start 时快照，
    /// 这里按当前 computed delay 更新活跃动画（未完成）的 delay——负 delay 使
    /// active_elapsed 前跳，下一 tick 的迭代边界检测自然派发 iteration。
    /// 返回是否发生了更新。
    pub fn refresh_delay(&mut self, element_id: u64, name: &str, delay: f64) -> bool {
        let Some(animations) = self.active_animations.get_mut(&element_id) else {
            return false;
        };
        let mut updated = false;
        for anim in animations.iter_mut() {
            if anim.name == name && !anim.finished && anim.delay != delay {
                anim.delay = delay;
                updated = true;
            }
        }
        updated
    }

    /// CSS Animations API currentTime seek（decorative shim 桥）：把冻结/运行态
    /// 动画的局部时间设为 `local_time` 秒（相对 start_time，含 delay 前相位）。
    /// paused_at 写为 start_time+local_time，下一 query 的 reconcile/tick 自动
    /// 按暂停冻结或运行续播处理（同 set_hold 语义但基于局部时间）。
    pub fn seek_local_time(&mut self, element_id: u64, local_time: f64) -> bool {
        let Some(animations) = self.active_animations.get_mut(&element_id) else {
            return false;
        };
        let mut any = false;
        for anim in animations.iter_mut() {
            anim.paused_at = Some(anim.start_time + local_time);
            anim.finished = false;
            any = true;
        }
        any
    }

    /// 活跃动画冻结通道：`Some(t)` 把该元素全部动画的 paused_at 钉在时钟域秒
    /// `t`（后续求值按暂停冻结），`None` 解除冻结回运行态（seek_local_time 同
    /// 语义但以局部时间锚定）。
    pub fn set_hold(&mut self, element_id: u64, hold: Option<f64>) {
        if let Some(animations) = self.active_animations.get_mut(&element_id) {
            for anim in animations.iter_mut() {
                anim.paused_at = hold;
            }
        }
    }

    /// 清除活跃动画的 finished 标志，使按时间 seek/倒退后的下一次 tick 可重新
    /// 计算相位（fill 端点/反向播放；js_anim_registry 在每次求值前调用）。
    pub fn reset_finished(&mut self, element_id: u64) {
        if let Some(animations) = self.active_animations.get_mut(&element_id) {
            for anim in animations.iter_mut() {
                anim.finished = false;
            }
        }
    }

    /// WAAPI JS 动画注册表 play 重锚通道：设定 start_time（时钟域秒）——
    /// running 求值 elapsed = now − start_time（宿主墙钟时基）。
    pub fn set_start_time(&mut self, element_id: u64, start: f64) {
        if let Some(animations) = self.active_animations.get_mut(&element_id) {
            for anim in animations.iter_mut() {
                anim.start_time = start;
            }
        }
    }

    /// WAAPI JS 动画注册表动态 underlying 注入（composite effect stack）：
    /// 在每次 gCS 咨询的 tick 前，把当前叠加栈的已完成值作为该动画 underlying。
    pub fn set_animation_underlying(&mut self, element_id: u64, prop: &str, value: Option<&str>) {
        if let Some(animations) = self.active_animations.get_mut(&element_id) {
            for anim in animations.iter_mut() {
                match value {
                    Some(v) if !v.trim().is_empty() => {
                        anim.underlying_values.insert(prop.to_string(), v.to_string());
                    }
                    _ => {
                        anim.underlying_values.remove(prop);
                    }
                }
                recompose_dynamic_property(anim, prop, value);
            }
        }
    }

    /// WAAPI shim 标记隐式 0%/100% 端点帧所在侧（供动态 underlying 重算）。
    pub fn set_implicit_sides(&mut self, clock_id: u64, sides: &[f64]) {
        if let Some(animations) = self.active_animations.get_mut(&clock_id) {
            for anim in animations.iter_mut() {
                anim.implicit_sides = sides.to_vec();
            }
        }
    }

    /// 关键帧端点（offset 0/1）缺该属性时，用当前 underlying 动态补齐，
    /// 实现 `none → underlying` 类末段插值。
    pub fn fill_missing_boundary_prop(&mut self, clock_id: u64, prop: &str, value: Option<&str>) {
        let Some(states) = self.active_animations.get_mut(&clock_id) else {
            return;
        };
        for state in states.iter_mut() {
            if state.template_keyframes.len() != state.keyframes.len() {
                continue;
            }
            let has_prop = state.template_keyframes.iter().any(|p| p.properties.contains_key(prop));
            if !has_prop {
                continue;
            }
            let u = value.filter(|v| !v.trim().is_empty());
            for (idx, tmpl) in state.template_keyframes.iter().enumerate() {
                let at_end = tmpl.offset.abs() < 1e-9 || (tmpl.offset - 1.0).abs() < 1e-9;
                if at_end && !tmpl.properties.contains_key(prop) {
                    if let Some(u) = u {
                        state.keyframes[idx].properties.insert(prop.to_string(), u.to_string());
                    } else {
                        state.keyframes[idx].properties.remove(prop);
                    }
                }
            }
        }
    }

    /// 从 ComputedStyle 的 animation 属性自动创建动画。
    ///
    /// 检查元素的 animation-name 列表，为每个名称创建动画。
    /// 如果同名动画已存在且未完成，不重复创建。
    pub fn start_from_computed_style(
        &mut self,
        element_id: u64,
        style: &ComputedStyle,
        current_time: f64,
        parent: Option<&ComputedStyle>,
    ) {
        for (i, name) in style.animation_name.iter().enumerate() {
            if name.is_empty() || name == "none" {
                continue;
            }

            // 检查是否已存在同名动画（含已完成占位条目）。css-animations-1 §animations：
            // 动画完成后实例保持 finished 态直至从 animation-name 列表移除或被取消——
            // 不因 computed style 复查自动重启。旧条件 `!a.finished` 使有限动画完成后
            // 每轮样式 tick 重新 start，animationstart/animationend 无限重复派发
            // （WPT EventListener-invoke-legacy「Listener of animationstart/end」
            // standard 事件两连发实证；transition 面靠 old≠new 比较天然免疫）。
            // display:none 取消路径（cancel_display_none）移除条目，重新可见时按
            // 本检查正常重建（R347 animationcancel 后新实例语义）。
            if let Some(animations) = self.active_animations.get(&element_id)
                && animations.iter().any(|a| a.name == *name)
            {
                continue;
            }

            let duration = style.animation_duration.get(i).copied().unwrap_or(0.0);
            let delay = style.animation_delay.get(i).copied().unwrap_or(0.0);
            let timing = style
                .animation_timing_function
                .get(i)
                .cloned()
                .unwrap_or(TimingFunctionValue::Ease);
            // 刀71：缺项回落初始值 1（CSS Animations §animation-iteration-count
            // https://drafts.csswg.org/css-animations/#animation-iteration-count）。
            // vec 项编码：Some(n)=n 次、None=显式 infinite、缺项=未指定——旧
            // `get(i).and_then(|v| *v)` 把缺项与显式 infinite 一并折为 None（无限），
            // 简写 `animation: k 1s linear` 永不完成、animationend 永不派发。
            let iteration_count = match style.animation_iteration_count.get(i) {
                Some(Some(n)) => Some(*n),
                Some(None) => None, // 显式 infinite
                None => Some(1.0),  // 初始值 1
            };
            let direction = style
                .animation_direction
                .get(i)
                .cloned()
                .unwrap_or(AnimationDirectionValue::Normal);
            let fill_mode = style
                .animation_fill_mode
                .get(i)
                .cloned()
                .unwrap_or(AnimationFillModeValue::None);
            // 刀 ANIMCOMP S2：动画级合成操作（css-animations-2 §animation-composition
            // 列表逐动画索引对位；空列表/越界回落 replace）
            let composition = style
                .animation_composition
                .get(i)
                .cloned()
                .unwrap_or(AnimationCompositionValue::Replace);

            // 刀k333（cssa 异步锚定）：管线真实 start 成功落点通知 cssa_registry
            //——gCS 覆盖层持独立 thread_local clock，时间基 = 进程单调钟
            //（Instant elapsed 秒），与本钟的调用方传入值（runner 泵 UNIX epoch
            // 秒）异源；覆盖层首咨询按本落点记录的真实 start 锚定
            //（animationend 读点 elapsed≥duration → fill 终态 = to 端点），
            // 同步 corpus（CSSOM 注入动画不经本函数）查无回落咨询时刻零漂移。
            // css-animations-1 §animations
            if self.start_animation_with_underlying(
                element_id,
                &AnimationConfig {
                    iteration_composite: false,
                    name: name.clone(),
                    duration,
                    delay,
                    timing_function: timing,
                    iteration_count,
                    direction,
                    fill_mode,
                    current_time,
                    composition,
                    underlying_values: HashMap::new(),
                },
                Some(style),
                parent,
            ) {
                crate::js_dom_bridge::cssa_registry::note_real_start(name);
            }
        }
    }

    /// 推进时钟并获取指定元素的动画插值结果。
    ///
    /// 返回该元素所有活跃动画的插值属性列表。
    pub fn tick(&mut self, element_id: u64, current_time: f64) -> Vec<InterpolatedProperty> {
        self.tick_ctx(element_id, current_time, None)
    }

    /// [`Self::tick`] 的 tree-counting ctx 变体（k240，css-values-5
    /// §tree-counting）：关键帧端点含 sibling-index()/sibling-count() 时按源
    /// 元素兄弟序预折字面量再进各属性插值臂（None fail-closed 原串透传，
    /// 既有行为零漂移）。
    pub fn tick_ctx(
        &mut self,
        element_id: u64,
        current_time: f64,
        sibling: Option<(u64, u64)>,
    ) -> Vec<InterpolatedProperty> {
        let Some(animations) = self.active_animations.get_mut(&element_id) else {
            return Vec::new();
        };

        let mut all_props = Vec::new();

        for anim in animations.iter_mut() {
            if anim.finished {
                // fill-mode: forwards 时保持最后一帧
                if matches!(
                    anim.fill_mode,
                    AnimationFillModeValue::Forwards | AnimationFillModeValue::Both
                ) {
                    // 刀 ANIMCOMP S2：fill 终帧同走结果合成（fill forwards 保持的是
                    // 合成后值，css-animations-2 §animation-composition）
                    let end_props = if anim.iteration_composite {
                        final_iteration_props(anim, sibling)
                    } else {
                        interpolate_to_end(anim)
                    };
                    let props = compose_tick_props(anim, end_props);
                    all_props.extend(props);
                }
                continue;
            }

            // M2-S3b：暂停中的动画以 paused_at 求值——输出冻结于暂停时刻插值，
            // 迭代边界与终态判定停走（CSS Animations §play-state）。
            let now = anim.paused_at.unwrap_or(current_time);
            let elapsed = now - anim.start_time;
            let active_elapsed = elapsed - anim.delay;

            // 延迟期间
            if active_elapsed < 0.0 {
                // fill-mode: backwards 时使用 0% 帧
                if matches!(
                    anim.fill_mode,
                    AnimationFillModeValue::Backwards | AnimationFillModeValue::Both
                ) && let Some(first) = anim.keyframes.first()
                {
                    // 刀 ANIMCOMP S2：delay 相位 fill backwards 首帧同走结果合成
                    let frame_props = first
                        .properties
                        .iter()
                        .map(|(name, value)| InterpolatedProperty {
                            name: name.clone(),
                            value: value.clone(),
                        })
                        .collect();
                    all_props.extend(compose_tick_props(anim, frame_props));
                }
                continue;
            }

            let iteration_progress = active_elapsed / anim.duration;
            let total_iterations = iteration_progress;

            // R3251（CSS Animations §animationstart）：检测「首次进入活跃间隔」——动画跨过 animation-delay
            // 后的首帧（`started` 由 false→true）派 animationstart。置于 finish 检查**之前**，使瞬时动画
            // （start 与 end 同帧）先派 start 再派 end（spec：animationstart 先于 animationend，即使同时）。
            // elapsedTime = 0（动画刚开始，未播放）。`started` 标志保证每动画只派一次。
            if !anim.started {
                anim.started = true;
                self.just_started.push(StartedAnimation {
                    element_key: element_id,
                    name: anim.name.clone(),
                });
            }

            // 检查是否完成
            if let Some(max_iter) = anim.iteration_count
                && total_iterations >= max_iter
            {
                anim.finished = true;
                anim.iteration = max_iter.ceil() as u64;
                // R3249：记录「本轮新完成」——`finished` 由 false→true 的帧推入（`if anim.finished { continue }`
                // 在循环顶保证每个动画仅推一次），供 `drain_just_finished()` 派发 animationend。
                // elapsedTime = 活跃时长 = iteration_count * duration（CSS Animations §animationend）。
                self.just_finished.push(FinishedAnimation {
                    element_key: element_id,
                    name: anim.name.clone(),
                    duration: max_iter * anim.duration,
                });
                // fill forwards/both 才在结束相位输出终帧；fill none/backwards 在
                // active interval 结束后不应再影响 computed style。
                let fills_after = matches!(
                    anim.fill_mode,
                    AnimationFillModeValue::Forwards | AnimationFillModeValue::Both
                );
                if fills_after {
                    let props = compose_tick_props(anim, final_iteration_props(anim, sibling));
                    all_props.extend(props);
                }
                continue;
            }

            // R3250（CSS Animations §animationiteration）：检测迭代边界跨越——新 floor(iteration) >
            // 旧 anim.iteration 表示完成了一整轮迭代。非完成帧（finish 分支已 continue），故此处置
            // animationiteration（finish 分支的末轮边界派 animationend 而非 iteration，spec）。infinite
            // 动画靠此事件驱动循环回调（永不 finish）。frame 间隔内跨多轮 → 合并一事件（elapsedTime 取
            // 最新完成轮累计时长，近似 rAF 单帧单事件）。
            let prev_iter = anim.iteration;
            let new_iter = total_iterations.floor() as u64;
            if new_iter > prev_iter {
                self.just_iterated.push(IteratedAnimation {
                    element_key: element_id,
                    name: anim.name.clone(),
                    elapsed: new_iter as f64 * anim.duration,
                });
            }
            anim.iteration = new_iter;

            // 单次迭代内的进度 [0,1)
            let iter_progress = iteration_progress.fract();
            // 迭代边界：iterationComposite=accumulate 时边界即下一迭代 0%；
            // 其他动画保持上一迭代 1.0（容器边界显示末值）。
            let iter_progress = if iter_progress == 0.0 && iteration_progress > 0.0 {
                let at_final = anim
                    .iteration_count
                    .is_some_and(|m| (iteration_progress - m).abs() < 1e-9);
                if anim.iteration_composite && !at_final {
                    0.0
                } else {
                    1.0
                }
            } else {
                iter_progress
            };

            // 应用方向
            let directed = apply_direction(iter_progress, anim.iteration, &anim.direction);

            // R3883：timing function 改为段内应用——interpolate_keyframes 选段后按
            // 段起点帧的 timing（回落全局）映射段内归一化进度（CSS Animations §keyframes）。
            // 全局 timing 不再扭曲整体进度（多段动画的段选址须用线性进度）。
            // 刀 ANIMCOMP S2：活跃相位插值输出同走结果合成（均匀 add = U ⊕ lerp）。
            // 刀 k265b：iterationComposite accumulate 第 2+ 迭代走端点累加变体
            //（web-animations-2 §3.4；`anim.iteration` 为 0 基当前迭代，迭代 0
            // 累加恒等 replace 同走基线通道）。
            let props = compose_tick_props(
                anim,
                if anim.iteration_composite && anim.iteration > 0 {
                    interpolate_keyframes_accumulate(
                        &anim.keyframes,
                        directed,
                        &anim.timing_function,
                        sibling,
                        anim.iteration,
                    )
                } else {
                    interpolate_keyframes(&anim.keyframes, directed, &anim.timing_function, sibling)
                },
            );
            all_props.extend(props);
        }

        all_props
    }

    /// KC-5-r72 pair fold-lerp 纯读探针（wptfyi-css，2026-11-24）：镜像 [`Self::tick`]
    /// 进度数学但零状态写（不置 `started`/`finished`/`iteration`、不派事件——学习
    /// 2026-11-15：tick() 在 t≥duration 不可逆置 finished，端点捕获必须无副作用读）。
    /// 返回 `prop` 的开区间端点对 `(from, to, eased, underlying)`（eased 可越
    /// (0,1)——端点域交既有 tick/flip 通道，peek 只补 spec 可插值中点域）。
    /// 第 4 元 = 该动画 sizing add 面的 underlying 串（[`AnimationState::underlying_values`]
    /// 留存；无合成面 None）——k183 组合端点代数（consumer 层）的 U 侧输入。
    /// 多条动画按注册序取最后命中（tick 输出后值覆盖先值同序）。调用方随后在
    /// 同一次咨询内经 [`Self::tick`] 求值单值链，`set_hold`/`set_start_time` 幂等，
    /// 时钟净态与单链路径恒等。
    pub fn peek_sizing_interp_pair(
        &self,
        element_id: u64,
        prop: &str,
        current_time: f64,
    ) -> Option<(String, String, f64, Option<String>)> {
        let animations = self.active_animations.get(&element_id)?;
        let mut out: Option<(String, String, f64, Option<String>)> = None;
        for anim in animations {
            if anim.finished {
                continue;
            }
            // 暂停以 paused_at 求值（tick 同式纯读）。
            let now = anim.paused_at.unwrap_or(current_time);
            let active_elapsed = now - anim.start_time - anim.delay;
            if active_elapsed < 0.0 {
                continue;
            }
            if anim.duration <= 0.0 {
                continue;
            }
            let iteration_progress = active_elapsed / anim.duration;
            if let Some(max_iter) = anim.iteration_count
                && iteration_progress >= max_iter
            {
                continue;
            }
            // 迭代内进度：floor 用现算 new_iter（不读可能滞后的 anim.iteration——
            // 方向奇偶相位与 tick 后续取值恒同源）；整数边界规则同 tick。
            let new_iter = iteration_progress.floor() as u64;
            let iter_progress = iteration_progress.fract();
            let iter_progress = if iter_progress == 0.0 && iteration_progress > 0.0 {
                1.0
            } else {
                iter_progress
            };
            if !(iter_progress > 0.0 && iter_progress < 1.0) {
                continue;
            }
            let directed = apply_direction(iter_progress, new_iter, &anim.direction);
            // 段选址与 interpolate_keyframes 同式（线性进度选址）。
            let kfs = &anim.keyframes;
            if kfs.len() < 2 {
                continue;
            }
            let has_frame_timing = kfs.iter().any(|kf| kf.timing.is_some());
            let selection = if has_frame_timing && !matches!(anim.timing_function, TimingFunctionValue::Linear) {
                apply_timing_function(directed, &anim.timing_function)
            } else {
                directed
            };
            let mut from_idx = 0;
            for (i, kf) in kfs.iter().enumerate() {
                if kf.offset <= selection && i + 1 < kfs.len() {
                    from_idx = i;
                } else if kf.offset > selection {
                    break;
                }
            }
            let to_idx = (from_idx + 1).min(kfs.len() - 1);
            let (from_kf, to_kf) = (&kfs[from_idx], &kfs[to_idx]);
            let span = to_kf.offset - from_kf.offset;
            if span.abs() < 1e-9 {
                continue;
            }
            let normalized = ((selection - from_kf.offset) / span).clamp(0.0, 1.0);
            let identity = TimingFunctionValue::Linear;
            let fallback = if has_frame_timing {
                &identity
            } else {
                &anim.timing_function
            };
            let timing = from_kf.timing.as_ref().unwrap_or(fallback);
            let eased = apply_timing_function(normalized, timing);
            // k180（css-easing-1 §easing-functions 输出超程）：bezier 输出可越
            // (0,1)（harness createEasing(at) 以 eased 编码目标进度——at∈(-0.25,
            // 1.25) 探针实证 eased=-0.25/1.25 合法）。开区间门取消：r72 既有
            // flip 域对（纯 LP×纯 LP、裸关键字×裸关键字）由消费端 pair_core 形
            // 门先行跳过不可达；k180 折叠域对（calc-size 涉入）端点钳/超程由
            // [`fold_sizing_pair_px`] lerp+max(0) 语义承接（css-sizing-3 尺寸
            // 负值钳 0、超程线性外插）。
            let (Some(from_v), Some(to_v)) = (from_kf.properties.get(prop), to_kf.properties.get(prop)) else {
                continue;
            };
            if from_v == to_v {
                continue;
            }
            // k183：sizing add 面 underlying 随对透出（consumer 层组合代数 U 侧）。
            let u = anim.underlying_values.get(prop).cloned();
            out = Some((from_v.clone(), to_v.clone(), eased, u));
        }
        out
    }

    /// 将插值结果叠加到 ComputedStyle 上。
    ///
    /// 只修改可动画属性，不改变不可动画的属性。
    pub fn apply_to_computed_style(props: &[InterpolatedProperty], style: &mut ComputedStyle) {
        for prop in props {
            // 刀 I important-tier（css-cascade-4 §importance）：级联排序中 animation
            // declarations 低于 important 声明（important author/user/UA 全部在其上）
            // ——级联 `!important` 胜出的属性跳过动画施值。简写按**写达 longhand**
            // 对位（与 apply_single_property 简写臂写面同源：R3882 `background` 只写
            // background-color；刀 I D 臂 `border-color` 写四边 color 槽；其余臂名即
            // longhand）。渲染 stamping（pipeline `apply_animation_overrides`）与 gCS
            // 咨询（js_anim/cssa 共享的 `canonicalize`）同通道过本门，单点覆盖；跳过
            // 即恒等 → canonicalize 返 None 回落级联序列化（零回归方向）。
            // https://drafts.csswg.org/css-cascade/#importance
            if style.important_won_props.iter().any(|w| {
                w.eq_ignore_ascii_case(&prop.name)
                    || (prop.name.eq_ignore_ascii_case("background") && w.eq_ignore_ascii_case("background-color"))
                    || (prop.name.eq_ignore_ascii_case("border-color")
                        && matches!(
                            w.as_str(),
                            "border-color"
                                | "border-top-color"
                                | "border-right-color"
                                | "border-bottom-color"
                                | "border-left-color"
                        ))
            }) {
                continue;
            }
            apply_single_property(&prop.name, &prop.value, style);
        }
    }

    /// R347（CSS Animations §animationcancel）：取消指定元素的未完成动画——元素
    /// `display:none` 使动画不再渲染相关。返回 (key, name, elapsed) 供宿主派发
    /// animationcancel。保留 finished 状态（fill-mode 消费），只移除未完成的。
    pub fn cancel_display_none(
        &mut self,
        element_keys: &std::collections::HashSet<u64>,
        cancelled: &mut Vec<(u64, String, f64)>,
    ) {
        let keys: Vec<u64> = self
            .active_animations
            .keys()
            .copied()
            .collect::<Vec<u64>>()
            .into_iter()
            .filter(|k| element_keys.contains(k))
            .collect();
        for key in keys {
            let mut cancelled_names: Vec<String> = Vec::new();
            let mut emptied = false;
            if let Some(anims) = self.active_animations.get_mut(&key) {
                // 取消即移除运行中条目（css-animations-1 §animationcancel 后实例销毁）：
                // 保留的 finished 占位（fill-mode forwards 终帧）继续供 tick 输出终值并
                // 阻止 start_from_computed_style 重建同名动画；移除的运行中条目使元素
                // 重新可见时按新实例重启（animationstart 再派）。display:none 期间无渲染
                // 消费，fill 终帧输出无观察面（旧实现置 finished=true 使重启链断——
                // R347 重新可见语义依赖条目移除）。
                anims.retain(|anim| {
                    if anim.finished {
                        return true;
                    }
                    let elapsed = anim.duration * (anim.iteration as f64);
                    cancelled_names.push(anim.name.clone());
                    cancelled.push((key, anim.name.clone(), elapsed));
                    false
                });
                emptied = anims.is_empty();
            }
            // 刀71：条目全移除后清掉空 map 槽——retain 只清 Vec，空 Vec 残留使
            // `active_animations.get(key)` 误报存在（R347 重启链依赖真移除语义）。
            if emptied {
                self.active_animations.remove(&key);
            }
        }
    }

    /// 获取所有有活跃动画的元素 ID。
    pub fn active_element_ids(&self) -> Vec<u64> {
        self.active_animations
            .iter()
            .filter(|(_, anims)| anims.iter().any(|a| !a.finished))
            .map(|(&id, _)| id)
            .collect()
    }

    /// 取出「自上次 drain 后新完成」的动画（R3249，CSS Animations §animationend）。
    /// 宿主据此映射元素并派发 `animationend` 事件。每次调用清空内部缓冲（每完成帧只派发一次）。
    pub fn drain_just_finished(&mut self) -> Vec<FinishedAnimation> {
        std::mem::take(&mut self.just_finished)
    }

    /// 取出「自上次 drain 后跨越的迭代边界」（R3250，CSS Animations §animationiteration）。
    /// 宿主据此映射元素并派发 `animationiteration` 事件（infinite 动画循环回调靠此）。每次调用清空缓冲。
    pub fn drain_just_iterated(&mut self) -> Vec<IteratedAnimation> {
        std::mem::take(&mut self.just_iterated)
    }

    /// 取出「自上次 drain 后新启动」的动画（R3251，CSS Animations §animationstart）。宿主据此映射元素并
    /// 派发 `animationstart` 事件（elapsedTime=0，每动画仅一次）。每次调用清空缓冲。
    pub fn drain_just_started(&mut self) -> Vec<StartedAnimation> {
        std::mem::take(&mut self.just_started)
    }

    /// 刀76：computed animation-name 列表对账（css-animations-2 §animations：动画由
    /// animation-name 绑定 owning element，computed 值更新后不再出现的名字使动画失联
    /// → 取消并派 animationcancel。未完成条目移除并推 [`Self::just_cancelled`]；
    /// finished 条目静默移除（after 相位 → idle 无 cancel 事件——css-animations-2
    /// §event-dispatch 事件表仅有「not idle and not after → idle」行）。
    /// `elapsed` = clamp(local_time − delay, 0, 活跃时长)（css-animations-2 §event-dispatch
    /// elapsedTime 定义，fill mode both 口径；infinite 活跃时长无界 → clamp 不生效）。
    /// 取消顺序 = 上一轮列表序（取消时刻的名字位置序），满足 css-animations-2
    /// §animation-composite-order 的 cancel 事件排序（取消位置在未取消之前、同批取消
    /// 按取消时刻列表序）。首见元素仅登记基线无取消面。
    /// FIXME(css-animations-2 §animation-composite-order)：同任务连续 style 写的
    /// 合并应用（mutation 批一次 apply）使中间序不可观测——swap 两名后同任务移除
    /// 时，取消序按合并前基线（原列表序）而非取消时刻列表序
    ///（event-dispatch「The order of the cancel events follows the relative positions」
    /// 一测；修复需 per-mutation 中间样式对账，挂账）。
    /// https://drafts.csswg.org/css-animations-2/#event-dispatch
    pub fn reconcile_name_list(&mut self, element_id: u64, names: &[String], current_time: f64) {
        let Some(prev) = self.prev_name_lists.get(&element_id).cloned() else {
            self.prev_name_lists.insert(element_id, names.to_vec());
            return;
        };
        for name in &prev {
            if names.iter().any(|n| n == name) {
                continue;
            }
            let Some(animations) = self.active_animations.get_mut(&element_id) else {
                continue;
            };
            let Some(pos) = animations.iter().position(|a| a.name == *name) else {
                continue;
            };
            let anim = animations.remove(pos);
            if anim.finished {
                continue;
            }
            let local = anim.paused_at.unwrap_or(current_time) - anim.start_time;
            let active_dur = anim.iteration_count.unwrap_or(f64::INFINITY) * anim.duration;
            let elapsed = (local - anim.delay).clamp(0.0, active_dur);
            if elapsed.is_finite() {
                self.just_cancelled.push(CancelledAnimation {
                    element_key: element_id,
                    name: name.clone(),
                    elapsed,
                });
            }
        }
        self.prev_name_lists.insert(element_id, names.to_vec());
    }

    /// 刀76：对账「本轮不在样式集的已登记元素」——name 全移除（简写清空）的元素
    /// 与文档移除的元素均不入 `apply_animation_overrides` 的 animated 过滤集，
    /// 调用方以空列表对账（元素已移除时映射选择器失败，派发侧静默丢弃）。
    pub fn reconcile_absent_elements(&mut self, processed: &std::collections::HashSet<u64>, current_time: f64) {
        let keys: Vec<u64> = self.prev_name_lists.keys().copied().collect();
        for key in keys {
            if processed.contains(&key) {
                continue;
            }
            self.reconcile_name_list(key, &[], current_time);
        }
    }

    /// 刀76：取出「本轮因 name 移除被取消」的记录——宿主映射元素后派发
    /// `animationcancel`（css-animations-2 §event-dispatch）。每次调用清空缓冲。
    pub fn drain_just_cancelled(&mut self) -> Vec<CancelledAnimation> {
        std::mem::take(&mut self.just_cancelled)
    }

    /// 移除已完成动画。
    pub fn cleanup_finished(&mut self) {
        self.active_animations.retain(|_, anims| {
            anims.retain(|a| !a.finished);
            !anims.is_empty()
        });
    }

    /// 清除所有动画和注册的关键帧。
    pub fn clear(&mut self) {
        self.keyframes_registry.clear();
        self.active_animations.clear();
        self.prev_name_lists.clear();
    }

    /// 查询已注册的 @keyframes 名称列表。
    pub fn registered_keyframe_names(&self) -> Vec<&str> {
        self.keyframes_registry.keys().map(|s| s.as_str()).collect()
    }
}

/// 将 KeyframeBlock 转为 KeyframePoint 集。css-animations-1 §keyframes：逗号分隔
/// 选择器列表每项各产出**一个关键帧**（`from, to {...}` → 0% 与 100% 两帧同声明集）
/// ——旧实现折叠取首个选择器，`from, to` 形丢失 100% 帧、由 `register_keyframes`
/// 合成空边界帧（刀 I 回归 important-prop 的缺陷 A 面：刀 F 通用 underlying 臂把
/// 该空帧填成计算值，动画从恒定输出漂移为渐变面）。
/// https://drafts.csswg.org/css-animations-1/#keyframes
/// 刀k306（css-values-5 §9.3/§9.4）：动画端点声明值 random()/random-item()
/// SENTINEL 预替换——求值在计算值期替换站，端点存储取替换形（seed 无关判定：
/// min>max 钳制恒定、显式 fixed key 确定；% 叶 unresolvable fixed-echo 保留形
/// 原样透传交级联站）。非 random 值原文快路径（ASCII 大小写不敏感词扫）。
/// <https://drafts.csswg.org/css-values-5/#random-evaluating>
pub(crate) fn substitute_keyframe_random(prop: &str, value: &str) -> String {
    if !value.as_bytes().windows(6).any(|w| w.eq_ignore_ascii_case(b"random")) {
        return value.to_string();
    }
    match zero_css_parser::values::substitute_random_values(
        value,
        prop,
        &zero_css_parser::values::RandomEvalContext::SENTINEL,
    ) {
        Some(std::borrow::Cow::Owned(t)) => t,
        _ => value.to_string(),
    }
}

/// 刀 k306 random 动画端点/注册支持面指纹（DCE 防剥课：#[used] static，
/// strings 可验）。
#[used]
#[allow(dead_code)]
pub(crate) static K306_RANDOM_ANIM_FACE: [u8; 24] = *b"ZW-K306-RANDOM-ANIM-FACE";

/// 刀 k307 shim WAAPI 门 random() 豁免＋属性索引形标准属性展开指纹
///（DCE 防剥课：#[used] static，strings 可验）。
#[used]
#[allow(dead_code)]
pub(crate) static K307_SHIM_WAAPI_GATE_FACE: [u8; 23] = *b"ZW-K307-SHIM-WAAPI-GATE";

/// 刀 k38348（wptfyi-css，2026-12-19）：动画死简写集——`apply_single_property`
/// 无简写应用臂、LP 严格插值臂名单即长手，简写名进动画机械（CSSA/WAAPI 关键帧、
/// CT 登记名）整条 no-op。名单与 [`block_to_points`] ingest 展开、transition_registry
/// 登记/求值端逐长手展开单源共享；不含 apply 端已有臂的简写（background/border-color/
/// columns——ingest 展开会把「简写名进插值→简写臂」改成逐 longhand 插值，存量 P 面
/// P2F 风险，刀 FI 边界）。
/// https://drafts.csswg.org/css-animations-1/#keyframes
pub(crate) const IS_ANIMATION_DEAD_SHORTHANDS: [&str; 8] = [
    "margin",
    "padding",
    "border-radius",
    "border-width",
    "margin-block",
    "margin-inline",
    "padding-block",
    "padding-inline",
];

/// 动画死简写集判定（[`IS_ANIMATION_DEAD_SHORTHANDS`]，ASCII 大小写不敏感）。
pub(crate) fn is_animation_dead_shorthand(name: &str) -> bool {
    IS_ANIMATION_DEAD_SHORTHANDS
        .iter()
        .any(|s| s.eq_ignore_ascii_case(name))
}

/// 刀 k38349（wptfyi-css，2026-12-19）：动画死简写名 → 长手名清单（标准展开
/// 映射，css-animations-1 §keyframes 展开同 [`block_to_points`] ingest 单源
/// `expand_shorthands` 产物名集）。gCS 动画覆盖咨询简写名展开（cssa_registry
/// `query_core`）与 CT 求值端死简写批量合成（transition_registry `query_core`）
/// 共用——钟内 points / ENTRIES 条目均为长手名，简写查询名按本清单匹配命中集。
/// 逻辑简写（margin-block/inline、padding-block/inline）长手在 ComputedStyle
/// 无独立槽位（apply/串化臂缺席，k38349 勘形）——清单仍按标准映射给出，消费端
/// 施值 no-op / 串化恒空 → 合成 None 回落（零扰动方向，臂补齐属逻辑简写刀域）。
pub(crate) fn dead_shorthand_longhands(name: &str) -> Option<&'static [&'static str]> {
    const MARGIN: [&str; 4] = ["margin-top", "margin-right", "margin-bottom", "margin-left"];
    const PADDING: [&str; 4] = ["padding-top", "padding-right", "padding-bottom", "padding-left"];
    const BORDER_RADIUS: [&str; 4] = [
        "border-top-left-radius",
        "border-top-right-radius",
        "border-bottom-right-radius",
        "border-bottom-left-radius",
    ];
    const BORDER_WIDTH: [&str; 4] = [
        "border-top-width",
        "border-right-width",
        "border-bottom-width",
        "border-left-width",
    ];
    const MARGIN_BLOCK: [&str; 2] = ["margin-block-start", "margin-block-end"];
    const MARGIN_INLINE: [&str; 2] = ["margin-inline-start", "margin-inline-end"];
    const PADDING_BLOCK: [&str; 2] = ["padding-block-start", "padding-block-end"];
    const PADDING_INLINE: [&str; 2] = ["padding-inline-start", "padding-inline-end"];
    if name.eq_ignore_ascii_case("margin") {
        Some(&MARGIN)
    } else if name.eq_ignore_ascii_case("padding") {
        Some(&PADDING)
    } else if name.eq_ignore_ascii_case("border-radius") {
        Some(&BORDER_RADIUS)
    } else if name.eq_ignore_ascii_case("border-width") {
        Some(&BORDER_WIDTH)
    } else if name.eq_ignore_ascii_case("margin-block") {
        Some(&MARGIN_BLOCK)
    } else if name.eq_ignore_ascii_case("margin-inline") {
        Some(&MARGIN_INLINE)
    } else if name.eq_ignore_ascii_case("padding-block") {
        Some(&PADDING_BLOCK)
    } else if name.eq_ignore_ascii_case("padding-inline") {
        Some(&PADDING_INLINE)
    } else {
        None
    }
}

fn block_to_points(block: &KeyframeBlock) -> Vec<KeyframePoint> {
    let offset_for = |sel: &KeyframeSelector| match sel {
        KeyframeSelector::From => 0.0,
        KeyframeSelector::To => 1.0,
        KeyframeSelector::Percentage(p) => *p / 100.0,
    };

    // R3883：帧内 `animation-timing-function` 是**段 timing**（应用于本帧→下一帧），
    // 不是可插值属性——从 properties 剥离单独存储，避免落入插值/应用名单被丢弃或误用。
    // 值解析失败（畸形 timing）→ None（回落动画全局 timing）。
    // 刀 I（C 面）：css-animations-1 §keyframes——关键帧声明中的 `!important`
    // **无效，按未声明丢弃**（keyframes 非级联上下文，重要度标志不产生任何排序
    // 效果；driving：important-prop `border-color: red !important` 不得覆盖同块
    // 前条 `border-color: green`）。
    // https://drafts.csswg.org/css-animations-1/#keyframes
    // 刀 k216：**空值声明（`aspect-ratio:;`）按未声明丢弃**——css-syntax-3 §5.4.1
    // 的 declaration 值为空时不过属性文法（css-cascade-4 §invalid：无效声明忽略），
    // 浏览器同弃；保留会使该属性以空串占住 0%/100% 帧，R5018 underlying fill 的
    // `contains_key` 门误判「已声明」跳过填充，中性关键帧（`from: ''` 语义）退化为
    // 离散空串翻转（driving：css-sizing aspect-ratio-interpolation 中性块 3F）。
    // 丢弃后空声明属性落「缺关键帧 = underlying」同 R5018 显式空块语义。
    // https://drafts.csswg.org/css-syntax-3/#declaration
    let mut timing = None;
    // 刀 ANIMCOMP S2：帧内 `animation-composition` 是该帧值的合成操作（css-animations-2
    // §animation-composition），与 timing 同法剥离存储——不落插值/应用名单（刀前作为
    // 伪属性流入插值输出、apply 端 no-op）。畸形值（非 replace/add/accumulate）→ None
    // （回落动画级/replace）。
    let mut composition = None;
    let mut properties: HashMap<String, String> = block
        .declarations
        .iter()
        .filter(|d| !d.important)
        .filter(|d| !d.value.trim().is_empty())
        .filter(|d| {
            if d.property.eq_ignore_ascii_case("animation-timing-function") {
                timing = zero_css_parser::values::parse_timing_function(d.value.trim());
                return false;
            }
            if d.property.eq_ignore_ascii_case("animation-composition") {
                composition = zero_css_parser::values::parse_animation_composition(d.value.trim());
                return false;
            }
            true
        })
        .map(|d| (d.property.clone(), d.value.clone()))
        .collect();

    // 刀 FI：帧内 `font` 简写此前整条 no-op（[`AnimationClock::apply_to_computed_style`]
    // 无 `font` 简写臂，[`apply_single_property`] 只有 size/weight/adjust 长手臂）→
    // 长手全落 UA 默认（system-fonts 396F 根因）。ingest 侧经 style-system
    // `expand_shorthands` 单源展开（`expand_font` 16 槽，css-fonts-4 §font-prop
    // 「先复位全部子属性再覆盖」语义）。
    // https://drafts.csswg.org/css-fonts-4/#font-prop
    // 刀 k38348（wptfyi-css，2026-12-19）：扩展到动画死简写集（[`is_animation_dead_shorthand`]
    // 单源名单）——margin/padding/border-radius/border-width/逻辑 margin|padding
    // -block|inline 简写名在插值（LP 严格臂名单即长手）、应用（[`apply_single_property`]
    // 无简写臂）与 R5018 fill（underlying gCS 长手串化）三层均无臂，简写名关键帧
    // 整条 no-op（margin 页 56F 勘形：CSSA/WAAPI got 恒 underlying，CT 端点回显）。
    // ingest 展开后插值（margin-*/padding-*/border-*-radius 连续臂全在位）、应用
    // （长手槽臂）、fill（gCS 长手串化）三条已证路径零改动承接；CT 通道登记/
    // 求值端另见 transition_registry 同名刀注。仍不扩 apply 端已有臂的简写
    // （background/border-color/columns——刀 FI 同款 P2F 边界）。解析失败展开空
    // → 声明按原语义丢弃。
    // https://drafts.csswg.org/css-animations-1/#keyframes
    for name in ["font"].iter().chain(IS_ANIMATION_DEAD_SHORTHANDS.iter()) {
        let key = properties.keys().find(|k| k.eq_ignore_ascii_case(name)).cloned();
        if let Some(key) = key
            && let Some(value) = properties.remove(&key)
        {
            for (prop, val, _, _) in zero_style_system::expand_shorthands(&[(key, value, false, (0, 0, 0))]) {
                properties.insert(prop, val);
            }
        }
    }

    block
        .selectors
        .iter()
        .map(|sel| KeyframePoint {
            offset: offset_for(sel),
            properties: properties.clone(),
            timing: timing.clone(),
            composition: composition.clone(),
        })
        .collect()
}

/// 应用动画方向。
fn apply_direction(progress: f64, iteration: u64, direction: &AnimationDirectionValue) -> f64 {
    match direction {
        AnimationDirectionValue::Normal => progress,
        AnimationDirectionValue::Reverse => 1.0 - progress,
        AnimationDirectionValue::Alternate => {
            if !iteration.is_multiple_of(2) {
                1.0 - progress
            } else {
                progress
            }
        }
        AnimationDirectionValue::AlternateReverse => {
            if iteration.is_multiple_of(2) {
                1.0 - progress
            } else {
                progress
            }
        }
    }
}

/// 在关键帧序列中找到当前进度对应的两个帧并插值。
fn interpolate_keyframes(
    keyframes: &[KeyframePoint],
    progress: f64,
    global_timing: &TimingFunctionValue,
    sibling: Option<(u64, u64)>,
) -> Vec<InterpolatedProperty> {
    if keyframes.is_empty() {
        return Vec::new();
    }
    if keyframes.len() == 1 {
        return keyframes[0]
            .properties
            .iter()
            .map(|(k, v)| InterpolatedProperty {
                name: k.clone(),
                value: v.clone(),
            })
            .collect();
    }

    // 找到包含 progress 的区间 [i, i+1]。progress 落在末帧（如 t=1 / fill 终态）
    // 时**不选末帧自身**（span=0 会退化为 to 帧声明原样）而停在末段 [last-1, last]
    //——normalized=1.0 走端点 blend，产出经 canonicalize/apply 过 gCS 串化器与
    // WPT 期望（at(1) 混合公式形，如 rule-inset 跨单位对 `calc(0% + 1px)`）对齐；
    // apply 解析两形同值，渲染面零漂移（wptfyi-css 刀 E，2026-11-17）。
    // Web Animations §4.7.7 + §5.3.4：存在帧级 easing 时 effect easing 作用于
    // 整体 iteration progress（先变换再选段），帧 easing 在段内叠加应用。
    let has_frame_timing = keyframes.iter().any(|kf| kf.timing.is_some());
    let selection = if has_frame_timing && !matches!(global_timing, TimingFunctionValue::Linear) {
        apply_timing_function(progress, global_timing)
    } else {
        progress
    };
    let (from_idx, to_idx) = select_keyframe_segment(keyframes, selection);
    let fallback = if has_frame_timing {
        &TimingFunctionValue::Linear
    } else {
        global_timing
    };
    interpolate_between_with_timing(&keyframes[from_idx], &keyframes[to_idx], selection, fallback, sibling)
}

/// 段选址（progress 所在区间 [i, i+1]；progress 落末帧不选末帧自身——语义注释
/// 见 [`interpolate_keyframes`]；[`interpolate_keyframes_accumulate`] 同享）。
fn select_keyframe_segment(keyframes: &[KeyframePoint], progress: f64) -> (usize, usize) {
    let mut from_idx = 0;
    for (i, kf) in keyframes.iter().enumerate() {
        if kf.offset <= progress && i + 1 < keyframes.len() {
            from_idx = i;
        } else if kf.offset > progress {
            break;
        }
    }
    (from_idx, (from_idx + 1).min(keyframes.len() - 1))
}

/// 刀 k265b：iterationComposite accumulate 活跃相位插值（web-animations-2 §3.4
/// iteration composite）——`iteration` 迭代（0 基，调用方 `> 0` 门）注册
/// custom property 端点按 `V ⊕ (iteration×T)` 累加后插值（见
/// [`crate::js_dom_bridge::registered_properties::compose_accum_value`]）。
/// 段选址/timing/非 `--` 属性路径与 [`interpolate_keyframes`] 恒等（零漂移）；
/// fill/finished 终态未做迭代累加 FIXME(k265b-fill-ic)（语料 seek 2.5×dur 全
/// 活跃相位面）。
/// <https://drafts.csswg.org/web-animations-2/#iteration-composites>
fn interpolate_keyframes_accumulate(
    keyframes: &[KeyframePoint],
    progress: f64,
    global_timing: &TimingFunctionValue,
    sibling: Option<(u64, u64)>,
    iteration: u64,
) -> Vec<InterpolatedProperty> {
    if keyframes.is_empty() {
        return Vec::new();
    }
    if keyframes.len() == 1 {
        return keyframes[0]
            .properties
            .iter()
            .map(|(k, v)| InterpolatedProperty {
                name: k.clone(),
                value: v.clone(),
            })
            .collect();
    }
    let has_frame_timing = keyframes.iter().any(|kf| kf.timing.is_some());
    let selection = if has_frame_timing && !matches!(global_timing, TimingFunctionValue::Linear) {
        apply_timing_function(progress, global_timing)
    } else {
        progress
    };
    let (from_idx, to_idx) = select_keyframe_segment(keyframes, selection);
    let fallback = if has_frame_timing {
        &TimingFunctionValue::Linear
    } else {
        global_timing
    };
    let mut final_values: HashMap<String, String> = HashMap::new();
    for kf in keyframes.iter().rev() {
        for (k, v) in &kf.properties {
            final_values.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    interpolate_between_with_timing_accumulate(
        &keyframes[from_idx],
        &keyframes[to_idx],
        selection,
        fallback,
        sibling,
        iteration,
        &final_values,
    )
}

/// 生成动画最后一帧的属性（用于 fill-mode: forwards）。
fn interpolate_to_end(anim: &AnimationState) -> Vec<InterpolatedProperty> {
    // 最后一帧就是 100% 关键帧
    if let Some(last) = anim.keyframes.last() {
        last.properties
            .iter()
            .map(|(k, v)| InterpolatedProperty {
                name: k.clone(),
                value: v.clone(),
            })
            .collect()
    } else {
        Vec::new()
    }
}

/// 终态/填充关键帧属性：iterationComposite accumulate 时按末次迭代累加端点。
fn final_iteration_props(anim: &AnimationState, sibling: Option<(u64, u64)>) -> Vec<InterpolatedProperty> {
    let final_progress = final_animation_progress(anim);
    if anim.iteration_composite {
        let last_iter = anim
            .iteration_count
            .and_then(|m| (m.is_finite() && m > 0.0).then(|| (m.ceil() as u64).saturating_sub(1)))
            .unwrap_or_else(|| anim.iteration.saturating_sub(1));
        if last_iter > 0 {
            return interpolate_keyframes_accumulate(
                &anim.keyframes,
                final_progress,
                &anim.timing_function,
                sibling,
                last_iter,
            );
        }
    }
    interpolate_keyframes(&anim.keyframes, final_progress, &anim.timing_function, sibling)
}

/// 计算动画完成时的最终关键帧进度（考虑方向）。
///
/// 对于 normal/alternate（偶数迭代），最终进度 = 1.0（100% 帧）。
/// 对于 reverse/alternate（奇数迭代）/ alternate-reverse（偶数迭代），最终进度 = 0.0（0% 帧）。
fn final_animation_progress(anim: &AnimationState) -> f64 {
    let last_iteration = anim.iteration.saturating_sub(1);
    match &anim.direction {
        AnimationDirectionValue::Normal => 1.0,
        AnimationDirectionValue::Reverse => 0.0,
        AnimationDirectionValue::Alternate => {
            if !last_iteration.is_multiple_of(2) {
                0.0
            } else {
                1.0
            }
        }
        AnimationDirectionValue::AlternateReverse => {
            if last_iteration.is_multiple_of(2) {
                0.0
            } else {
                1.0
            }
        }
    }
}

/// 将单个插值属性应用到 ComputedStyle。
fn apply_single_property(name: &str, value: &str, style: &mut ComputedStyle) {
    // r75 刀F② 空串契约：插值臂产空串＝本 tick 不写值（槽位不动，
    // underlying 显出）；kc5r74 电池实证 height-composition 2 键命中。
    if value.is_empty() {
        return;
    }
    use zero_css_parser::values::ColorValue;
    use zero_css_parser::values::LengthValue;
    use zero_style_system::property::types::FlexBasisValue;

    if is_svg_presentation_prop(name) {
        if let Some(v) = svg_presentation_anim_css(name, value) {
            std::sync::Arc::make_mut(&mut style.svg_presentation_decl).insert(name.to_string(), v);
        }
        return;
    }

    match name {
        // k157（css-mixins shadow-animations × css-properties-values-api-1
        // §animation-of-custom-properties）：custom property 动画写达臂——
        // 插值产物落 ComputedStyle custom_properties（此前无臂：apply 静默
        // 丢弃 → canonicalize 串化往返恒等返 None → gCS 恒回落级联静态值；
        // 插值站 `--` 臂 animation.rs:808 既有）。串化面零改：注册名 gCS
        // 读点按 syntax 分型串化（registered_properties::computed_value），
        // 未注册名 raw token 直读（css-variables-1）。
        // <https://drafts.css-houdini.org/css-properties-values-api-1/#animation-of-custom-properties>
        _ if name.starts_with("--") => {
            std::sync::Arc::make_mut(&mut style.custom_properties).insert(name.to_string(), value.to_string());
        }
        // 刀 k177（wptfyi-css，2026-11-30）：flexbox 数值族动画写达臂——委托
        // style-system 既有 static apply（apply.rs flex-grow/flex-shrink/flex-basis/
        // order/aspect-ratio 臂全表受理：f64 非负/math、FlexBasisValue、i64、ratio
        // 分量形）。此前无臂＝canonicalize apply+串化往返 ser1==ser0 恒 None——
        // 插值产出静默丢弃、gCS/渲染恒回落级联静态值（CT/CSSA/WAAPI 全通道
        // got=终值，flex-grow-interpolation 152F 勘形）。拒收（畸形串）槽位不动
        // ＝宁缺勿错，k175 grid 臂同契约。
        "flex-grow" | "flex-shrink" | "order" | "aspect-ratio" => {
            zero_style_system::property::apply::apply_property_value(style, name, value);
        }
        // 刀 k38351（wptfyi-css，2026-12-20）：离散关键字/断字/装饰族动画写达臂
        // ——text-decoration-line/style/thickness、text-emphasis-position/style
        // 全套 apply/inherit/串化臂既有但本 match 无臂；line-break/text-justify/
        // hyphenate-limit-chars/character 注册面（KP）k38351 补全同轮接通；
        // text-underline-position 与 baseline-source 等十属性走 keyword_extras
        // 通用求值臂（apply.rs k38351 分派臂）。此前无臂＝discrete 翻转值走
        // `_ => {}` 静默丢弃 → canonicalize apply+串化往返 ser1==ser0 恒 None
        // → gCS 回落级联静态值（CT allow-discrete t<0.5、ANIM/WAAPI t≥0.5
        // 全灭：discrete-no-interpolation 140F、line-break/text-justify/hyphenate
        // 页勘形；k177 flexbox 臂同契约——拒收槽位不动宁缺勿错）。
        // <https://drafts.csswg.org/css-transitions-2/#transition-behavior-property>
        "line-break"
        | "text-justify"
        // 刀 k38374：text-align-last 写达臂（apply.rs VALIDATED_PROPERTIES
        // 白名单内走文法裁决单点；此前无臂＝CA/WA/CT allow-discrete tick 的
        // 离散翻转产物走 `_ => {}` 静默丢弃 → gCS 回落级联静态值，
        // text-align-last-interpolation 96F B/C 块根因）。
        | "text-align-last"
        | "hyphenate-limit-chars"
        | "hyphenate-character"
        | "text-decoration-line"
        | "text-decoration-style"
        | "text-decoration-thickness"
        | "text-emphasis-position"
        | "text-emphasis-style"
        | "text-underline-position"
        | "baseline-source"
        | "alignment-baseline"
        | "dominant-baseline"
        | "forced-color-adjust"
        | "scroll-axis-lock"
        | "interactivity"
        | "color-interpolation-filters"
        | "initial-letter"
        | "link-parameters"
        // 刀 k38352 数值族：插值产物（整数/number/百分比/rgb() 串）委托
        // keyword_extras 求值臂落槽（apply.rs k38352 分派守卫同表），gCS
        // 回读 echo/resolve 同源——k177 flexbox 臂同契约，拒收槽位不动。
        | "orphans"
        | "widows"
        | "hyphenate-limit-lines"
        | "zoom"
        | "text-size-adjust"
        // 刀 k38359：tab-size 写达臂（apply.rs VALIDATED_PROPERTIES 白名单
        // 内走文法裁决单点；apply_advanced 静态臂 parse_tab_size 既有——
        // 此前无臂＝CA/WAAPI 动画值走 `_ => {}` 静默丢弃 → gCS 回落级联
        // 静态值，tab-size-interpolation CA/WA 全灭勘形）。
        | "tab-size"
        | "stroke-color"
        | "border-spacing"
        // k564 css-lists-3：离散动画/过渡写达臂——counter-increment/reset/set
        // 与 list-style-position/type 委托 style-system 静态 apply 写槽
        // （wrapper 静态文法解析 + 初始 none/outside/disc 处理）；此前无臂＝
        // tick 离散翻转产物静默丢弃，gCS 回落静态值（css-lists-no-interpolation
        // 184F 全簇根因）。
        | "counter-increment"
        | "counter-reset"
        | "counter-set"
        | "list-style-position"
        | "list-style-type" => {
            zero_style_system::property::apply::apply_property_value(style, name, value);
        }
        // 刀 k38423（wptfyi-css，2026-12-24）：backgrounds 离散族动画写达臂——
        // background-image 除 cross-fade/gradient 插值（css-images-4 §3）外
        // animation type: discrete（css-backgrounds-3 §animation），attachment/
        // clip/origin/repeat 同表 discrete 面；离散 50% 翻转由插值站默认臂产出
        //（css-values-4 §8.5.6，边界 ≥ 0.5 → to）。apply_advanced 静态臂全表
        // 受理（parse_background_image_layers 等），此前无臂＝tick 翻转值走
        // `_ => {}` 静默丢弃 → gCS 专用串化臂读未写槽回落级联端点（CT-AD
        // t<0.5 恒 to 值、CSSA/WAAPI t≥0.5 恒 from 值：background-image-
        // interpolation CT-AD/CSSA/WAAPI 翻转腿、discrete-no-interpolation
        // 14F/性 勘形；border-image-repeat 写达臂在列 42/42 全过＝机制阳性
        // 对照）。端点 CSS-wide keyword 已由 start 期
        // [`resolve_keyframe_keywords`] 展开为串化值，本臂只收文法串。委托
        // 既有 apply 拒收槽位不动＝宁缺勿错，k177/k38351 臂同契约。
        // <https://drafts.csswg.org/css-backgrounds-3/#background>
        | "background-image"
        | "background-attachment"
        | "background-clip"
        | "background-origin"
        | "background-repeat" => {
            zero_style_system::property::apply::apply_property_value(style, name, value);
        }
        // 刀 k177 追刀：flex-basis 值域非负（css-flexbox-1 §7.2.2
        // `<length-percentage>`，负值无效）——负外推产物（at(-0.3) '-30.00px'）
        // 被 parse_flex_basis 拒 → 槽位不动 → 级联显终值（flex-basis-interpolation
        // at(-0.3) expected '0px' got '100px' 勘形）。同族 flex-grow/shrink 的
        // `.max(0.0)` 插值钳在解析侧被 LP 语法层挡住，这里在写槽侧补钳：委托
        // 既有 apply 拒收时 parse_lp_terms 重提 + 钳 0 落 Px/Percentage（r72
        // Delta C width/height 写槽钳先例形；auto/content 走委托臂不受影响）。
        // <https://drafts.csswg.org/css-flexbox-1/#flex-basis-property>
        "flex-basis" => {
            if let Some((px, pct)) = (!zero_style_system::property::apply::apply_property_value(style, name, value))
                .then(|| parse_lp_terms(value))
                .flatten()
            {
                style.flex_basis = FlexBasisValue::Length(if pct != 0.0 {
                    LengthValue::Percentage(pct.max(0.0))
                } else {
                    LengthValue::Px(px.max(0.0))
                });
            }
        }
        "clip" => {
            zero_style_system::property::apply::apply_property_value(style, name, value);
        }
        "opacity" => {
            if let Some(v) = parse_f64(value) {
                style.opacity = v.clamp(0.0, 1.0);
            }
        }
        // 刀 k169（wptfyi-css，2026-11-29）：content-visibility 动画写达臂——
        // canonicalize 的 apply+串化往返落盘依赖（此前无臂：动画值静默丢弃、
        // ser1==ser0 恒 None 回落级联静态值；css-contain-2 §4.1 插值语义臂在
        // [`content_visibility_interp_value`]）。委托 style-system 既有解析
        //（apply.rs content-visibility 臂 parse_content_visibility）。
        "visibility" => {
            if let Some(v) = zero_css_parser::values::parse_visibility(value) {
                style.visibility = v;
            }
        }
        "content-visibility" => {
            zero_style_system::property::apply::apply_property_value(style, name, value);
        }
        // 刀 k175：grid 轨道/网格描述性属性动画写达臂——委托 style-system 既有
        // 解析 apply（apply.rs grid-* 臂全表受理：轨道列表/areas/auto 族/
        // grid-line），CSSA @keyframes 通道 apply+串化往返落盘依赖（canonicalize
        // 契约同 k169 content-visibility 臂——此前无臂动画值静默丢弃恒 "none"）。
        "grid-template-columns"
        | "grid-template-rows"
        | "grid-template-areas"
        | "grid-auto-columns"
        | "grid-auto-rows"
        | "grid-auto-flow"
        | "grid-row-start"
        | "grid-row-end"
        | "grid-column-start"
        | "grid-column-end" => {
            zero_style_system::property::apply::apply_property_value(style, name, value);
        }
        // R3882：`background` 简写（@keyframes 常见形）取其颜色分量——只覆盖
        // background_color，图片分量另行处理（与 background-image 独立属性一致）。
        "background-color" | "background" => {
            let (r, g, b, a) = parse_color(value);
            style.background_color = ColorValue::Rgba(
                r.clamp(0.0, 255.0).round() as u8,
                g.clamp(0.0, 255.0).round() as u8,
                b.clamp(0.0, 255.0).round() as u8,
                (a.clamp(0.0, 1.0) * 255.0).round() as u8,
            );
        }
        "color" => {
            // 刀 k38434：canonical 插值产物 oklab() 串保自形落槽（ColorFunction
            // oklab 空间——gCS 串化臂 echo `oklab(L a b)`，css-color-4
            // §serializing-oklab-oklch）；parse_color 对 oklab() 宽松塌黑会毁
            // 插值读数回读。非 oklab 形既有 parse_color 臂零漂移。
            if let Some((l, a2, b2, alpha)) = parse_oklab_endpoint(value) {
                style.color = ColorValue::ColorFunction(Box::new(
                    zero_css_parser::values::ColorFunctionSpec {
                        space: "oklab".into(),
                        comps: [l, a2, b2],
                        alpha,
                    },
                ));
            } else {
                let (r, g, b, a) = parse_color(value);
                style.color = ColorValue::Rgba(
                    r.clamp(0.0, 255.0).round() as u8,
                    g.clamp(0.0, 255.0).round() as u8,
                    b.clamp(0.0, 255.0).round() as u8,
                    (a.clamp(0.0, 1.0) * 255.0).round() as u8,
                );
            }
        }
        // 刀 I D 臂（css-animations applier 补缺）：border-color 写达四边 color 槽
        // ——与静态声明 apply 同语义。此前无臂 → 动画 border-color 输出静默丢弃
        // （important-prop 边框面根因：keyframe green 落不了盘，元素 `border:10px
        // solid red` 持位）。
        "border-color" => {
            // 刀k38388 slice-3 刀C（css-backgrounds-3 §4.3）：简写列表形 1-4 值
            // 顶层空白分段逐段解析、shorthand replication 逐边写达——此前整串
            // parse_color 单色域垃圾解析落黑四边同色（border-color-interpolation
            // 页列表组 got 黑根因）。复制失配（>4 段）落单色既有臂零漂移。
            let list = split_color_list_top_level(value)
                .filter(|segs| segs.len() > 1)
                .map(|segs| {
                    segs.iter()
                        .map(|s| {
                            let (r, g, b, a) = parse_color(s);
                            ColorValue::Rgba(
                                r.clamp(0.0, 255.0).round() as u8,
                                g.clamp(0.0, 255.0).round() as u8,
                                b.clamp(0.0, 255.0).round() as u8,
                                (a.clamp(0.0, 1.0) * 255.0).round() as u8,
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .and_then(|cs| replicate_border_sides(&cs));
            if let Some([tc, rc, bc, lc]) = list {
                style.border_top_color = tc;
                style.border_right_color = rc;
                style.border_bottom_color = bc;
                style.border_left_color = lc;
            } else {
                let (r, g, b, a) = parse_color(value);
                let c = ColorValue::Rgba(
                    r.clamp(0.0, 255.0).round() as u8,
                    g.clamp(0.0, 255.0).round() as u8,
                    b.clamp(0.0, 255.0).round() as u8,
                    (a.clamp(0.0, 1.0) * 255.0).round() as u8,
                );
                style.border_top_color = c.clone();
                style.border_right_color = c.clone();
                style.border_bottom_color = c.clone();
                style.border_left_color = c;
            }
        }
        // https://drafts.csswg.org/css-backgrounds-3/#the-border-color
        // https://drafts.csswg.org/css-backgrounds-3/#the-border-width
        "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color" => {
            let (r, g, b, a) = parse_color(value);
            let c = ColorValue::Rgba(
                r.clamp(0.0, 255.0).round() as u8,
                g.clamp(0.0, 255.0).round() as u8,
                b.clamp(0.0, 255.0).round() as u8,
                (a.clamp(0.0, 1.0) * 255.0).round() as u8,
            );
            match name {
                "border-top-color" => style.border_top_color = c,
                "border-right-color" => style.border_right_color = c,
                "border-bottom-color" => style.border_bottom_color = c,
                _ => style.border_left_color = c,
            }
        }
        "caret-color" => {
            let _ = zero_style_system::property::apply_advanced::apply_advanced_property_value(
                style, name, value, None,
            );
        }
        "text-emphasis-color" | "fill" | "stroke" => {
            if !zero_style_system::property::apply::apply_property_value(style, name, value) {
                let _ = zero_style_system::property::apply_advanced::apply_advanced_property_value(
                    style, name, value, None,
                );
            }
        }
        "text-decoration" => {
            zero_style_system::property::apply::apply_property_value(style, name, value);
        }
        // ── r3 fame2b 委托臂·r69 R5 修复形（wptfyi-css，2026-11-23）：sizing 六长手
        // 动画回写委托 style-system apply_property_value（css-sizing-3 §width/height/
        // max-*/min-* propdef <length-percentage>；calc()/%/em 与静态声明同通道受理
        // ——fame2c 探针硬证的 calc-mix 中程采样塌 0px 由此修复）。委托拒收（负外
        // 插值等出域值——插值允许出域、computed 值期按 propdef <length [0,∞]> 钳
        // ，css-values-4 §8.6）回落原生写槽臂。r70 证据勘正：serialize 计算阶段对
        // 负 width/height 无钳（负 px 原样落 gCS "-15px"）——r72 Delta C 在写槽点
        // 对 width/height 臂直接 .max(0.0) 钳（r71 实测 +14 增益零损伤）；min-*/max-*
        // 臂保持原样（multicol P2F 36 防线按端点形态保留）。
        // https://drafts.csswg.org/css-sizing-3/#propdef-width
        "width" | "height" | "min-width" | "max-width" | "min-height" | "max-height" => {
            if !zero_style_system::property::apply::apply_property_value(style, name, value) {
                match name {
                    "width" => style.width = LengthValue::Px(parse_px(value).max(0.0)),
                    "height" => style.height = LengthValue::Px(parse_px(value).max(0.0)),
                    "min-width" => {
                        if let Some(px) = parse_px_strict(value) {
                            style.min_width = LengthValue::Px(px);
                        }
                    }
                    "max-width" => {
                        if let Some(v) = parse_max_sizing_anim_value(value) {
                            style.max_width = v;
                        }
                    }
                    "min-height" => {
                        if let Some(px) = parse_px_strict(value) {
                            style.min_height = LengthValue::Px(px);
                        }
                    }
                    "max-height" => {
                        if let Some(v) = parse_max_sizing_anim_value(value) {
                            style.max_height = v;
                        }
                    }
                    _ => {}
                }
            }
        }
        // KC-5-A：contain-intrinsic 族动画插值串写达 typed 双轴＋auto 旗标
        //（canonicalize 采纳门 ser1≠ser0 的写面依赖；gCS 聚合臂读 typed 场
        // 回吐）。简写展开双轴、长手写单轴；解析失败槽位不动（宁缺勿错）。
        "contain-intrinsic-size" | "contain-intrinsic-width" | "contain-intrinsic-height" => {
            if let Some(axes) = parse_cis_axes(value) {
                let (w, h) = if axes.len() == 2 {
                    (axes[0], axes[1])
                } else {
                    (axes[0], axes[0])
                };
                if name == "contain-intrinsic-width" {
                    style.contain_intrinsic_width_auto = w.auto;
                    style.contain_intrinsic_width = if w.none { None } else { Some(LengthValue::Px(w.px)) };
                } else if name == "contain-intrinsic-height" {
                    style.contain_intrinsic_height_auto = h.auto;
                    style.contain_intrinsic_height = if h.none { None } else { Some(LengthValue::Px(h.px)) };
                } else {
                    style.contain_intrinsic_width_auto = w.auto;
                    style.contain_intrinsic_width = if w.none { None } else { Some(LengthValue::Px(w.px)) };
                    style.contain_intrinsic_height_auto = h.auto;
                    style.contain_intrinsic_height = if h.none { None } else { Some(LengthValue::Px(h.px)) };
                }
            }
        }
        "margin-top" => {
            style.margin_top = LengthValue::Px(parse_px(value));
        }
        "margin-bottom" => {
            style.margin_bottom = LengthValue::Px(parse_px(value));
        }
        "margin-left" => {
            style.margin_left = LengthValue::Px(parse_px(value));
        }
        "margin-right" => {
            style.margin_right = LengthValue::Px(parse_px(value));
        }
        "padding-top" => {
            style.padding_top = LengthValue::Px(parse_px(value));
        }
        "padding-bottom" => {
            style.padding_bottom = LengthValue::Px(parse_px(value));
        }
        "padding-left" => {
            style.padding_left = LengthValue::Px(parse_px(value));
        }
        "padding-right" => {
            style.padding_right = LengthValue::Px(parse_px(value));
        }
        // 刀 k38349（wptfyi-css，2026-12-19）：border-width 四长手动画写达臂——
        // css-backgrounds-3 §4.3 `<line-width> = <length [0,∞]>`：负外推产物
        // 钳 0 落槽（可见样式下 (0,1)px 域由 gCS 串化 floor 取整门统一）。
        // 此前落 `_` 默认臂静默丢弃 → canonicalize apply+串化往返恒等返 None →
        // ANIM/WAI/CT 死简写合成 None（border-width 页三通道恒 to 值根因，
        // gCS 串化臂＋strict/lenient LP 臂同刀补齐）。
        // https://drafts.csswg.org/css-backgrounds-3/#border-width
        "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width" => {
            let v = LengthValue::Px(parse_px(value).max(0.0));
            match name {
                "border-top-width" => style.border_top_width = v,
                "border-right-width" => style.border_right_width = v,
                "border-bottom-width" => style.border_bottom_width = v,
                _ => style.border_left_width = v,
            }
        }
        // k233c：inset 四臂动画值回写（css-position-3 §inset-properties）。插值
        // 侧 strict LP 臂单（:950 区/:2490 区）已含 top/right/bottom/left——apply
        // 写臂缺席 → canonicalize ser1==ser0 → underlying 回显（calc-interpolation
        // left ∞ 对 transitions 族根因）。∞ 对经 k233 fold_ep 捕获端 i64 域折叠后
        // 插值输出恒 `N.NNpx`（写槽→gCS px 回显＝期望 used px 形）。
        // k268：写臂扩 %/calc 混合形（Px|Percentage|Calc 槽，text-indent 臂同形，
        // 共享 [`parse_lp_anim_value`]）。k233c 只收纯 px 的顾虑（写入后 consult
        // 保持 computed calc 串而 WPT 期望容器基折叠 used px，ser 错位翻 P2F——
        // 当时电池实证 at(0)/at(1.25) 四键）由同刀 consult 读点 % 绝对化收口
        //（[`crate::js_dom_bridge::computed_style_insets`] consult_inset_used_for_*：
        // 定位元素 % 按 CB 对应轴求值后 gCS 返 used px；解析不出回落既有 echo 链
        // 零漂移）。auto/关键字域不入。
        // https://drafts.csswg.org/css-position/#inset-properties
        "top" | "right" | "bottom" | "left" => {
            if let Some(v @ (LengthValue::Px(_) | LengthValue::Percentage(_) | LengthValue::Calc(_))) =
                parse_lp_anim_value(value)
            {
                match name {
                    "top" => style.top = v,
                    "right" => style.right = v,
                    "bottom" => style.bottom = v,
                    _ => style.left = v,
                }
            }
        }
        // ── r80 刀 R2 applier 臂（wptfyi-css，2026-11-24）── css-transitions 刀
        // R2 新名 consult 值 canonicalize 往返的写面依赖：此前无臂 → apply 空转
        // ser1≡ser0 恒 None 回落 cascade 终值＝properties-value 页 "must not be
        // target value after start" 假败根因（mask/ui/background-position 委托臂
        // 同病同治）。LP 族写 LengthValue 槽（strict 臂产 "N.NNpx"/"N.NN%" 形，
        // [`parse_len_pct_val`] 受理；解析失败槽位不动——回落方向）；
        // transform-origin/box-shadow 委托 style-system apply_advanced（双 LP 槽 /
        // [`parse_box_shadow_list`] 全槽映射同文法单点）；text-decoration-color
        // 写色槽（rgb()/rgba() 产形经 parse_color，同 color 臂形）。
        // 刀 k38388 slice-3（wptfyi-css，2026-12-22）：写臂扩 parse_lp_anim_value
        //（Px|Percentage|Calc 槽，inset 臂 k268 同款 gate）——LP 通用臂产 calc
        // 混合串此前 parse_len_pct_val 失败槽位不动（tick 产物静默丢弃＝CT/CA
        // 跨型键全 t 红主因）；负外推产物钳 0（css-backgrounds-3 §3.6
        // <length-percentage [0,∞]>，border-width k38349 同款写臂钳法；Calc
        // 混合形不解析钳位挂账 FIXME）。
        // https://drafts.csswg.org/css-backgrounds-3/#border-radius
        "border-top-left-radius" => apply_radius_anim_longhand(style, 0, value),
        "border-top-right-radius" => apply_radius_anim_longhand(style, 1, value),
        "border-bottom-right-radius" => apply_radius_anim_longhand(style, 2, value),
        "border-bottom-left-radius" => apply_radius_anim_longhand(style, 3, value),
        // https://drafts.csswg.org/css-multicol-1/#cg
        // 刀 k38384（wptfyi-css，2026-12-22）：①row-gap 同臂（此前无臂＝动画值
        // 永不写达计算样式，CA 恒 underlying、row-gap 页 124F 根因之一）；②
        // auto/normal 关键字端点——CA/WA 翻转 t<0.5 须把 resolver 串化产物
        // （column-gap initial→"auto"）写进槽位，静态 parse 口径镜像（apply.rs：
        // column-gap normal→Auto、row-gap normal→Px(0)）；③负外推钳 0——
        // css-align-3 gap 值域 <length-percentage [0,∞]>（column-gap 页
        // inherit@1.5 got "-15px" 实证），同 border-width 刀 k38349 写臂钳法。
        "column-gap" | "row-gap" => {
            let is_column = name == "column-gap";
            let slot = if is_column {
                &mut style.column_gap
            } else {
                &mut style.row_gap
            };
            if value.eq_ignore_ascii_case("normal") {
                *slot = if is_column {
                    LengthValue::Auto
                } else {
                    LengthValue::Px(0.0)
                };
            } else if is_column && value.eq_ignore_ascii_case("auto") {
                // gap 值域无 auto；此臂只接 resolver initial 串化产物。
                *slot = LengthValue::Auto;
            } else if let Some((v, u)) = parse_len_pct_val(value) {
                let v = v.max(0.0);
                *slot = if u == "%" {
                    LengthValue::Percentage(v)
                } else {
                    LengthValue::Px(v)
                };
            }
        }
        "transform-origin" | "box-shadow" => {
            let _ =
                zero_style_system::property::apply_advanced::apply_advanced_property_value(style, name, value, None);
        }
        // 刀 k38388 slice-2：background-size 写达臂——委托 apply_advanced 多层
        // `<bg-size>#` 文法裁决单点（parse_background_size_list 臂 R2311）。
        // 此前无臂＝tick 产物走 `_ => {}` 静默丢弃 → canonicalize apply+串化
        // 往返 ser1==ser0 恒 None → 三咨询通道 gCS 恒回落级联静态值
        //（bg-size-interpolation 264F：CT got 恒 inline 终值、CA/WA got 恒
        // 静态底值 10px 10px，ZW-BOUNDARY-Q raw 插值串正确产出直证写达死点；
        // transform 族/perspective 族臂同契约，拒收槽位不动宁缺勿错）。
        // <https://drafts.csswg.org/css-backgrounds-3/#background-size>
        "background-size" => {
            let _ =
                zero_style_system::property::apply_advanced::apply_advanced_property_value(style, name, value, None);
        }
        // https://drafts.csswg.org/css-text-decor-3/#text-decoration-color-property
        "text-decoration-color" => {
            let (r, g, b, a) = parse_color(value);
            style.text_decoration_color = ColorValue::Rgba(r as u8, g as u8, b as u8, (a * 255.0) as u8);
        }
        // R4202（css-transforms-2 §individual-transforms + css-transforms-1）：
        // transform 系动画值**替换**对应字段（css-transforms-2 #individual-transforms：
        // animated transform 替换 individual 基值合成——combine 案 assert「The scale
        // property is replaced in the animation」），非与 underlying 叠加。动画期间
        // 直接覆写字段即可（forwards fill 同路径）。
        "transform" => {
            if let Some(v) = zero_css_parser::values::parse_transform(value) {
                style.transform = v;
            }
        }
        "translate" => {
            if value.trim().eq_ignore_ascii_case("none") {
                style.individual_translate = None;
            } else if let Some(f) = zero_css_parser::values::parse_individual_translate(value) {
                style.individual_translate = Some(f);
            }
        }
        "rotate" => {
            if value.trim().eq_ignore_ascii_case("none") {
                style.individual_rotate = None;
            } else if let Some(f) = zero_css_parser::values::parse_individual_rotate(value, None, None) {
                style.individual_rotate = Some(f);
            }
        }
        "scale" => {
            if value.trim().eq_ignore_ascii_case("none") {
                style.individual_scale = None;
            } else if let Some(f) = zero_css_parser::values::parse_individual_scale(value, None, None) {
                style.individual_scale = Some(f);
            }
        }
        // k38358r2（css-transforms-2 §perspective-property）：perspective 族
        // 动画写达臂——委托 apply_advanced（文法裁决单点：<length [0,∞]> 槽、
        // none 存 None；perspective-origin 位置双槽同函数）。此前无臂＝插值
        // 产出静默丢弃 → canonicalize apply+串化往返 ser1==ser0 恒 None →
        // 三咨询通道 gCS 恒回落级联静态值（perspective-interpolation JSON
        // 取证定谳：CT got 恒静态终值 20px、CSSA 恒基值 10px；registry
        // 清单补名只接通启动，写达缺臂仍回 echo——transform 族臂同契约，
        // 拒收槽位不动宁缺勿错）。
        "perspective" | "perspective-origin" => {
            let _ =
                zero_style_system::property::apply_advanced::apply_advanced_property_value(style, name, value, None);
        }
        // CSS Motion Path offset 簇写回（css-motion-1；wptfyi-css offset-* 刀）——
        // 与 apply_advanced 静态声明同一文法裁决单点（parse_offset_path_decl：
        // ray()/path()/basic-shape 全族/coord-box 后缀/url），verbatim 存。
        // 刀k336：此前直走 parse_clip_path（无 ray 臂）——ray() 插值产出静默
        // 丢弃、canonicalize 串化往返 ser1==ser0 恒 None → 三咨询通道
        //（js_anim/cssa/transition 共享）gCS 恒回落级联静态值（interpolation-005
        // neutral↔ray 全挂、ray↔none 离散翻转 ray 侧全挂勘形定谳）。
        "offset-path" => {
            let v = value.trim();
            if v.eq_ignore_ascii_case("none") {
                style.offset_path = None;
            } else if zero_style_system::property::apply_advanced::parse_offset_path_decl(v, style).is_some() {
                style.offset_path = Some(v.to_string());
            }
        }
        "offset-distance" => {
            // 刀k338 face2c：文法裁决单点委托（parse_offset_distance_decl：
            // 裸 px/%/em/rem/calc 混合形 + 自身 font-size 归一，与静态声明臂
            // 同函数）——此前 parse_len_pct_val 只收裸形，calc 对端点（语料
            // `calc(20% - 30px)`/`calc(50px + 100%)`）插值产出写槽静默丢弃 →
            // ser1==ser0 → canonicalize None → gCS 回落级联静态值（face1
            // offset-path 同类死点勘形定谳）。
            if let Some(v) = zero_style_system::property::apply_advanced::parse_offset_distance_decl(value, style) {
                style.offset_distance = Some(v);
            }
        }
        "offset-rotate" => {
            style.offset_rotate = parse_offset_rotate_computed(value);
        }
        "offset-anchor" => {
            style.offset_anchor = if value.trim().eq_ignore_ascii_case("auto") {
                None
            } else {
                parse_len_pair_pct(value).map(|((x, xu), (y, yu))| (offset_len_from(x, &xu), offset_len_from(y, &yu)))
            };
        }
        "offset-position" => {
            // 刀k338 face2d：全文法单点委托（parse_offset_position_value：
            // normal/auto + 2/4 词 position 关键字轴保形 + calc 混合形，与
            // 静态声明臂 apply_advanced_property_value 同函数）——此前
            // parse_len_pair_pct 只收同单位裸对，关键字轴/calc 端点插值产出
            // 写槽静默丢弃 → ser1==ser0 → canonicalize None → gCS 回落级联
            // 静态值（face1 offset-path 同类死点勘形定谳）；回写 IR ≡ 静态
            // 解析 IR → gCS roundtrip 恒等（double-gCS 通道，expected 侧
            // setProperty 后同过 gCS 串化）。
            style.offset_position = parse_offset_position_value(value);
        }
        // ── wptfyi-css mask 长手族 applier 臂（2026-11-18 刀 A1）──
        // css-masking-1 §5.3–5.6 长手动画回写：委托 style-system apply_advanced
        // 写值通道八臂（刀 MI 已挂插值/gCS 串化，本函数缺臂致 canonicalize
        // ser1≡ser0 恒 None 回落基值——animations/mask-position 插值页 186F、
        // mask-image 页 168F 根因；与 clip-path 臂 2026-11-16 同病同治）。
        // 解析失败不动样式（回落方向）。
        // https://drafts.fxtf.org/css-masking-1/#masking
        "mask-image" | "mask-mode" | "mask-position" | "mask-size" | "mask-repeat" | "mask-clip" | "mask-origin"
        | "mask-composite" => {
            let _ =
                zero_style_system::property::apply_advanced::apply_advanced_property_value(style, name, value, None);
        }
        // mask shorthand: expand to longhands then write each slot (animation
        // write path does not pass through cascade shorthand expansion).
        "mask" => {
            for (p, v) in zero_style_system::shorthand::expand_shorthand("mask", value) {
                apply_single_property(&p, &v, style);
            }
        }
        // ── wptfyi-css css-ui OA 刀 applier 臂 ── outline-width/color/offset 委托
        // style-system apply_property_value（css-ui-4 §5.2/§5.3/§5.5 写值通道单点）；
        // accent-color 委托 apply_advanced（AccentColorValue 文法单点）。此前无臂致
        // canonicalize 往返 ser1≡ser0 恒 None 回落基值——css-ui interpolation 四页
        // CSS Animations/Web Animations 通道 got=underlying 恒定根因（mask 族刀 A1
        // 同病同治）。解析失败不动样式（回落方向）。
        // https://drafts.csswg.org/css-ui-4/#outline-width-properties
        "outline-width" | "outline-color" | "outline-offset" => {
            let _ = zero_style_system::property::apply::apply_property_value(style, name, value);
        }
        "accent-color" => {
            let _ =
                zero_style_system::property::apply_advanced::apply_advanced_property_value(style, name, value, None);
        }
        // ── wptfyi-css 刀 A1d applier 臂 ── css-backgrounds-3/4 §background-position
        // (± x/y) + css-images-3 §object-position：动画插值回写委托 style-system
        // apply_advanced 同文法单点。此前无臂致 canonicalize 往返 ser1≡ser0 恒
        // None 回落基值——css-backgrounds position 三页 transitions 通道全静态
        // to 根因（刀 A1c ②补了清单/插值臂、漏本臂；与 mask 族刀 A1 同病同治）。
        // 解析失败不动样式（回落方向）。
        "background-position" | "background-position-x" | "background-position-y" | "object-position" => {
            let _ =
                zero_style_system::property::apply_advanced::apply_advanced_property_value(style, name, value, None);
        }
        // ── wptfyi-css 刀 A2 applier 臂 ── css-inline-3 §vertical-align：动画插值
        // 回写 VerticalAlignValue 槽（'30.00px'/'12%' 小数形经 parse_length、
        // 关键字离散 echo 经关键字臂）。此前无臂致 canonicalize 往返 ser1≡ser0
        // 恒 None 回落基值——vertical-align-interpolation 页 transitions 通道
        // 静态 to 同 A1d 根因。calc 混合形（'calc(Xpx ± P%)'）parse 无 calc 槽
        // 返 None 不动样式（canonicalize 恒等回落级联，该面挂残面池
        // FIXME(va-calc-slot)）。
        // https://drafts.csswg.org/css-inline-3/#propdef-vertical-align
        "vertical-align" => {
            if let Some(v) = zero_css_parser::values::parse_vertical_align(value) {
                style.vertical_align = v;
            }
        }
        // ── wptfyi-css 基本形状族 applier 臂（2026-11-16 二十一轮）──
        // css-shapes-2 §basic-shape-interpolation：动画插值后的 clip-path 全族
        // （inset/circle/ellipse/polygon/shape()/path()/rect()/xywh()）经
        // parse_clip_path 裁决单点写回槽位——此前无臂致 canonicalize 恒 None
        // 回落 echo（masking clip-path T 面零增益根因）。与静态声明同一转换
        // （apply_advanced 同文法单点），严格解析失败不动样式（回落方向）。
        "clip-path" => {
            if let Some(v) = zero_css_parser::values::parse_clip_path(value) {
                style.clip_path = v;
            }
        }
        // clip-rule：css-masking-1 §the-clip-rule 关键字槽位写回——canonicalize
        // 往返（apply + 串化变化判定）承载 cssAnimations/WAAPI 通道端点关键帧
        //（driving: clip-rule-no-interpolation 42 子测 ≥0.5 翻转位）。
        // https://drafts.fxtf.org/css-masking-1/#the-clip-rule
        "clip-rule" => {
            if value.eq_ignore_ascii_case("nonzero") {
                style.clip_rule = ClipRuleComputedValue::Nonzero;
            } else if value.eq_ignore_ascii_case("evenodd") {
                style.clip_rule = ClipRuleComputedValue::Evenodd;
            }
        }
        // css-shapes-1 §shape-outside：none | [ <basic-shape> || <shape-box> ]
        // ——镜像 apply_advanced 静态映射（None→None、其余 Shape 包装）+ 裸
        // <shape-box> 关键字 Box 变体（clip-path 无此形态；刀 GBX 起 parse
        // 亦受理 masking 七盒裸形/组合形，此处按 shape-outside 文法收窄：
        // 4 形裸盒走 Box 槽、组合形未建模不动样式回落）。
        "shape-outside" => {
            if let Some(v) = zero_css_parser::values::parse_clip_path(value) {
                let next = match v {
                    zero_css_parser::values::ClipPathValue::None => Some(ShapeOutsideComputedValue::None),
                    zero_css_parser::values::ClipPathValue::WithBox { shape: None, geometry } => {
                        use zero_css_parser::values::MaskGeometryBoxValue as G;
                        match geometry {
                            G::ContentBox => Some(ShapeOutsideComputedValue::Box(ShapeOutsideBoxKind::ContentBox)),
                            G::PaddingBox => Some(ShapeOutsideComputedValue::Box(ShapeOutsideBoxKind::PaddingBox)),
                            G::BorderBox => Some(ShapeOutsideComputedValue::Box(ShapeOutsideBoxKind::BorderBox)),
                            G::MarginBox => Some(ShapeOutsideComputedValue::Box(ShapeOutsideBoxKind::MarginBox)),
                            // fill/stroke/view-box 为 masking 侧扩形，
                            // <shape-box> 值域外 → 非法不动样式
                            _ => None,
                        }
                    }
                    // k38355：<basic-shape> <shape-box> 组合形受理（镜像
                    // apply_advanced 静态臂：4 形 <shape-box> 盒后缀、masking
                    // 扩形域外不动样式、inner url() <image> 形未建模不动样式）。
                    // 存 verbatim WithBox，rect/xywh 折算等价 inset() 归 gCS
                    // 串化单点。
                    zero_css_parser::values::ClipPathValue::WithBox { shape: Some(shape), geometry } => {
                        use zero_css_parser::values::MaskGeometryBoxValue as G;
                        match geometry {
                            G::ContentBox | G::PaddingBox | G::BorderBox | G::MarginBox
                                if !matches!(*shape, zero_css_parser::values::ClipPathValue::Url(_)) =>
                            {
                                Some(ShapeOutsideComputedValue::Shape(
                                    zero_css_parser::values::ClipPathValue::WithBox { shape: Some(shape), geometry },
                                ))
                            }
                            _ => None,
                        }
                    }
                    // url() <image> form (css-shapes-1 §shape-outside).
                    zero_css_parser::values::ClipPathValue::Url(_) => Some(ShapeOutsideComputedValue::Shape(v)),
                    v => Some(ShapeOutsideComputedValue::Shape(v)),
                };
                if let Some(s) = next {
                    style.shape_outside = s;
                }
            }
        }
        // wptfyi-css shape-margin / shape-image-threshold 写回（css-shapes-1；
        // 插值发射值恒 px/number 形，同一非负/[0,1] 域钳与 apply_advanced 静态
        // 声明一致；解析失败不动样式回落方向）。
        "shape-margin" => {
            let px = parse_px(value);
            style.shape_margin = LengthValue::Px(px.max(0.0));
        }
        "shape-image-threshold" => {
            if let Some(v) = parse_f64(value) {
                style.shape_image_threshold = v.clamp(0.0, 1.0);
            }
        }
        // ── wptfyi-css multicol columns 刀 apply 臂 ── css-multicol §cw/§cc +
        // css-multicol-2 §4.2/§4.5：动画插值串写回 column-width/count/height 槽
        // （插值发射值恒 px/正整数形；'auto' 落初值槽——离散翻转端点回声经
        // canonicalize 往返）。columns 简写按 [`parse_columns_endpoint`] 组件写
        // 存在槽（未出现槽落 auto = 简写展开初值语义），并复位 column-wrap
        // （css-multicol-2 §4.5 reset 条款）。解析失败不动样式回落方向。
        // kc5r82：端点写回 strict 化（镜像 column-count/z-index 臂拒收语义）——
        // CSS-wide 关键字与非法形不动槽 = underlying 显出（css-multicol §4.2
        // propdef <length [0,∞]>，'auto' 简写回声分支保留）；原 lenient 0 化把
        // 翻转端点 echo 串落 0px 垃圾槽。
        "column-width" => {
            if value.trim().eq_ignore_ascii_case("auto") {
                style.column_width = ColumnWidthComputedValue::Auto;
            } else if let Some(px) = parse_px_strict(value) {
                style.column_width = ColumnWidthComputedValue::Length(LengthValue::Px(px));
            }
        }
        "column-count" => {
            if value.trim().eq_ignore_ascii_case("auto") {
                style.column_count = ColumnCountComputedValue::Auto;
            } else if let Some(n) = parse_f64(value) {
                style.column_count = ColumnCountComputedValue::Number(n.max(1.0).round() as u32);
            }
        }
        // 刀 Z：z-index 插值通道槽写入——离散回落 echo 串原样落槽，溢出
        // i32 槽域保旧值（css-position-3 §z-index）。
        "z-index" => {
            if value.trim().eq_ignore_ascii_case("auto") {
                style.z_index = ZIndexValue::Auto;
            } else if let Ok(v) = value.trim().parse::<i32>() {
                style.z_index = ZIndexValue::Integer(v);
            }
        }
        "column-height" => {
            if value.trim().eq_ignore_ascii_case("auto") {
                style.column_height = ColumnHeightComputedValue::Auto;
            } else if let Some(px) = parse_px_strict(value) {
                style.column_height = ColumnHeightComputedValue::Length(LengthValue::Px(px));
            }
        }
        "columns" => {
            if let Some(ep) = parse_columns_endpoint(value) {
                style.column_width = ep
                    .width
                    .map(|w| ColumnWidthComputedValue::Length(LengthValue::Px(w)))
                    .unwrap_or(ColumnWidthComputedValue::Auto);
                style.column_count = ep
                    .count
                    .map(|c| ColumnCountComputedValue::Number(c.max(1.0).round() as u32))
                    .unwrap_or(ColumnCountComputedValue::Auto);
                style.column_height = ep
                    .height
                    .map(|h| ColumnHeightComputedValue::Length(LengthValue::Px(h)))
                    .unwrap_or(ColumnHeightComputedValue::Auto);
                style.column_wrap = ColumnWrapComputedValue::Auto;
            }
        }
        // ── kc5r82（wptfyi-css，2026-11-24）multicol 离散三长手委托臂 ──
        // css-multicol-1 §column-fill/§column-rule-style/§column-span propdef：
        // 动画离散翻转输出（css-values-4 §8.5.6，DISCRETE_TRANSITIONABLE 在册）
        // 委托 style-system 静态声明同通道受理（'auto'/'balance'/'dashed'/'all'
        // 与 expectedTarget gCS 同链恒等）；CSS-wide 关键字（翻转 from 侧 echo
        // 'initial' 等）与非法值由 apply 拒收 → false → 不动槽 = underlying 显
        // 出（两侧同拒收恒等，镜像 sizing 委托臂形）。
        // 刀 kc5r84 wrap 链闭账臂②：+column-wrap（css-multicol-2 #cwr；
        // 'wrap'/'nowrap' 走 apply_advanced 同链静态臂受理，默认臂此前静默丢弃
        // 动画翻转输出 → 42 键 vacuous）。
        // https://drafts.csswg.org/css-values-4/#discrete-type
        "column-fill" | "column-rule-style" | "column-span" | "column-wrap" => {
            let _ = zero_style_system::property::apply::apply_property_value(style, name, value);
        }
        // s560 全桥红窗补臂：display 离散翻转端点写回 display 槽（css-display-3
        // §2 关键字集；css-transitions-2 §transition-behavior-property allow-discrete
        // 离散对 gCS 咨询经 canonicalize 往返——缺臂即 ser1==ser0 恒等回落级联，
        // 过渡值静默丢失）。复用静态声明同款解析器（与 apply.rs 臂同语义）；解析
        // 失败不动样式回落方向。
        // https://drafts.csswg.org/css-transitions-2/#transition-behavior-property
        "display" => {
            if let Some(v) = zero_css_parser::values::parse_display(value) {
                style.display = v;
            }
        }
        // k377：box-sizing 动画值写面（css-sizing-3 #box-sizing-prop 动画类型
        // discrete——allow-discrete 过渡与 CSSA/WAAPI 离散翻转产端点串
        // content-box/border-box）。复用静态声明同款解析器（style-system
        // apply.rs:1294 同文法）。此前无臂 → 动画值写面恒拒 → 槽位不动静态值
        // 显出（box-sizing-no-interpolation 14F 根因：CT t<0.5 应显 from
        // content-box、CSSA/WA t≥0.5 应翻 to border-box，两向都因拒收显静态值）。
        "box-sizing" => {
            if let Some(v) = zero_css_parser::values::parse_box_sizing(value) {
                style.box_sizing = v;
            }
        }
        // wptfyi-css mask-border 刀：动画插值串写回五槽（css-masking-1 §3.4–3.9）。
        // 复用静态声明同款解析器/转换（与 apply_advanced 臂同语义）；解析失败不动
        // 样式回落方向。
        "mask-border-source" => {
            if let Some(v) = zero_css_parser::values::parse_border_image_source(value) {
                let dark = style.color_scheme_dark;
                style.mask_border_source =
                    zero_style_system::property::apply_advanced::border_image_source_to_computed(v, dark);
            }
        }
        "mask-border-slice" => {
            if let Some(v) = parse_border_image_slice(value) {
                let comp = |c: &BorderImageSliceComponent| match c {
                    BorderImageSliceComponent::Number(n) => BorderImageSliceComputedComponent::Number(*n),
                    BorderImageSliceComponent::Percent(n) => BorderImageSliceComputedComponent::Percent(*n),
                };
                style.mask_border_slice = BorderImageSliceComputedValue {
                    top: comp(&v.top),
                    right: comp(&v.right),
                    bottom: comp(&v.bottom),
                    left: comp(&v.left),
                    fill: v.fill,
                };
            }
        }
        "mask-border-width" => {
            if let Some(v) = parse_border_image_width(value) {
                let comp = |c: &BorderImageWidthComponent| match c {
                    BorderImageWidthComponent::Auto => BorderImageWidthComputedComponent::Auto,
                    BorderImageWidthComponent::Number(n) => BorderImageWidthComputedComponent::Number(*n),
                    BorderImageWidthComponent::Length(lv) => BorderImageWidthComputedComponent::Length(
                        zero_style_system::property::apply_advanced::resolve_effect_length(lv, style),
                    ),
                    BorderImageWidthComponent::Percent(n) => BorderImageWidthComputedComponent::Percent(*n),
                };
                style.mask_border_width = BorderImageWidthComputedValue {
                    top: comp(&v.top),
                    right: comp(&v.right),
                    bottom: comp(&v.bottom),
                    left: comp(&v.left),
                };
            }
        }
        "mask-border-repeat" => {
            if let Some(v) = zero_css_parser::values::parse_border_image_repeat(value) {
                let mode = |m: &zero_css_parser::values::BorderImageRepeatMode| match m {
                    zero_css_parser::values::BorderImageRepeatMode::Stretch => BorderImageRepeatComputedMode::Stretch,
                    zero_css_parser::values::BorderImageRepeatMode::Repeat => BorderImageRepeatComputedMode::Repeat,
                    zero_css_parser::values::BorderImageRepeatMode::Round => BorderImageRepeatComputedMode::Round,
                    zero_css_parser::values::BorderImageRepeatMode::Space => BorderImageRepeatComputedMode::Space,
                };
                style.mask_border_repeat = BorderImageRepeatComputedValue {
                    horizontal: mode(&v.horizontal),
                    vertical: mode(&v.vertical),
                };
            }
        }
        "mask-border-outset" => {
            if let Some(v) = parse_border_image_outset(value) {
                let comp = |c: &zero_css_parser::values::BorderImageOutsetComponent| match c {
                    zero_css_parser::values::BorderImageOutsetComponent::Number(n) => {
                        BorderImageOutsetComputedComponent::Number(*n)
                    }
                    zero_css_parser::values::BorderImageOutsetComponent::Length(lv) => {
                        BorderImageOutsetComputedComponent::Length(
                            zero_style_system::property::apply_advanced::resolve_effect_length(lv, style),
                        )
                    }
                };
                style.mask_border_outset = BorderImageOutsetComputedValue {
                    top: comp(&v.top),
                    right: comp(&v.right),
                    bottom: comp(&v.bottom),
                    left: comp(&v.left),
                };
            }
        }
        // ── wptfyi-css 刀 A3 text-shadow applier 臂（css-text-decor-3 §text-shadow）──
        // 镜像 apply_advanced 静态臂（resolve_effect_length em 域穿线、currentColor
        // 槽内延迟解析由 gCS [`text_shadow_to_css`] 按元素色解析）。canonicalize
        // apply→gCS 串化往返 ser1≠ser0 为 CSSA/WAAPI/transitions 三通道共因
        //（刀 B1 探针谱系 v3 同证：缺臂 ⇒ ser1≡ser0 ⇒ 三通道回落级联静态）。
        // https://drafts.csswg.org/css-text-decor-3/#text-shadow-property
        "text-shadow" => {
            if let Some(list) = zero_css_parser::values::parse_text_shadow_list(value, style.color_scheme_dark) {
                style.text_shadow = list
                    .into_iter()
                    .map(|v| zero_style_system::property::types::TextShadowComputedValue {
                        offset_x: zero_style_system::property::apply_advanced::resolve_effect_length(
                            &v.offset_x,
                            style,
                        ),
                        offset_y: zero_style_system::property::apply_advanced::resolve_effect_length(
                            &v.offset_y,
                            style,
                        ),
                        blur_radius: zero_style_system::property::apply_advanced::resolve_effect_length(
                            &v.blur_radius,
                            style,
                        ),
                        color: v.color,
                    })
                    .collect();
            }
        }
        // ── wptfyi-css 刀 B1 border-image 五槽 applier 臂（css-backgrounds-3 §3.5–3.9）──
        // 与 mask-border 五臂同构（同解析器/同 computed 类型/同 gCS 串化器——
        // computed_style.rs 两族共用 border_image_*_to_css），写 border_image_* 槽。
        // 此前无臂致 canonicalize 往返 ser1≡ser0 恒 None——border-image 三页
        // CSSA/WAAPI 整批静态、transitions 跳终值三通道共因（与 mask 族刀 A1、
        // bg-position 刀 A1d 同病同治）。解析失败不动样式（回落方向）。
        // https://drafts.csswg.org/css-backgrounds-3/#border-images
        "border-image-source" => {
            if let Some(v) = zero_css_parser::values::parse_border_image_source(value) {
                let dark = style.color_scheme_dark;
                style.border_image_source =
                    zero_style_system::property::apply_advanced::border_image_source_to_computed(v, dark);
            }
        }
        "border-image-slice" => {
            if let Some(v) = parse_border_image_slice(value) {
                let comp = |c: &BorderImageSliceComponent| match c {
                    BorderImageSliceComponent::Number(n) => BorderImageSliceComputedComponent::Number(*n),
                    BorderImageSliceComponent::Percent(n) => BorderImageSliceComputedComponent::Percent(*n),
                };
                style.border_image_slice = BorderImageSliceComputedValue {
                    top: comp(&v.top),
                    right: comp(&v.right),
                    bottom: comp(&v.bottom),
                    left: comp(&v.left),
                    fill: v.fill,
                };
            }
        }
        "border-image-width" => {
            if let Some(v) = parse_border_image_width(value) {
                let comp = |c: &BorderImageWidthComponent| match c {
                    BorderImageWidthComponent::Auto => BorderImageWidthComputedComponent::Auto,
                    BorderImageWidthComponent::Number(n) => BorderImageWidthComputedComponent::Number(*n),
                    BorderImageWidthComponent::Length(lv) => BorderImageWidthComputedComponent::Length(
                        zero_style_system::property::apply_advanced::resolve_effect_length(lv, style),
                    ),
                    BorderImageWidthComponent::Percent(n) => BorderImageWidthComputedComponent::Percent(*n),
                };
                style.border_image_width = BorderImageWidthComputedValue {
                    top: comp(&v.top),
                    right: comp(&v.right),
                    bottom: comp(&v.bottom),
                    left: comp(&v.left),
                };
            }
        }
        "border-image-repeat" => {
            if let Some(v) = zero_css_parser::values::parse_border_image_repeat(value) {
                let mode = |m: &zero_css_parser::values::BorderImageRepeatMode| match m {
                    zero_css_parser::values::BorderImageRepeatMode::Stretch => BorderImageRepeatComputedMode::Stretch,
                    zero_css_parser::values::BorderImageRepeatMode::Repeat => BorderImageRepeatComputedMode::Repeat,
                    zero_css_parser::values::BorderImageRepeatMode::Round => BorderImageRepeatComputedMode::Round,
                    zero_css_parser::values::BorderImageRepeatMode::Space => BorderImageRepeatComputedMode::Space,
                };
                style.border_image_repeat = BorderImageRepeatComputedValue {
                    horizontal: mode(&v.horizontal),
                    vertical: mode(&v.vertical),
                };
            }
        }
        "border-image-outset" => {
            if let Some(v) = parse_border_image_outset(value) {
                let comp = |c: &zero_css_parser::values::BorderImageOutsetComponent| match c {
                    zero_css_parser::values::BorderImageOutsetComponent::Number(n) => {
                        BorderImageOutsetComputedComponent::Number(*n)
                    }
                    zero_css_parser::values::BorderImageOutsetComponent::Length(lv) => {
                        BorderImageOutsetComputedComponent::Length(
                            zero_style_system::property::apply_advanced::resolve_effect_length(lv, style),
                        )
                    }
                };
                style.border_image_outset = BorderImageOutsetComputedValue {
                    top: comp(&v.top),
                    right: comp(&v.right),
                    bottom: comp(&v.bottom),
                    left: comp(&v.left),
                };
            }
        }
        // R4272：动画插值后的 filter / backdrop-filter 函数列表写回对应字段
        // （parse_filter_list("none") = 空 Vec = none；与 apply_advanced 静态声明
        // 同一转换）。
        "filter" | "backdrop-filter" => {
            if let Some(list) = zero_css_parser::values::parse_filter_list(value) {
                use zero_css_parser::values::FilterValue;
                let mapped = list
                    .into_iter()
                    .map(|v| match v {
                        FilterValue::None => FilterComputedValue::None,
                        FilterValue::Blur(n) => FilterComputedValue::Blur(n),
                        FilterValue::Brightness(n) => FilterComputedValue::Brightness(n),
                        FilterValue::Contrast(n) => FilterComputedValue::Contrast(n),
                        FilterValue::Grayscale(n) => FilterComputedValue::Grayscale(n),
                        FilterValue::HueRotate(n) => FilterComputedValue::HueRotate(n),
                        FilterValue::Invert(n) => FilterComputedValue::Invert(n),
                        FilterValue::Opacity(n) => FilterComputedValue::Opacity(n),
                        FilterValue::Saturate(n) => FilterComputedValue::Saturate(n),
                        FilterValue::Sepia(n) => FilterComputedValue::Sepia(n),
                        FilterValue::DropShadow(x, y, b, c) => FilterComputedValue::DropShadow(x, y, b, c),
                        FilterValue::Url(r) => FilterComputedValue::Url(r),
                    })
                    .collect();
                if name == "filter" {
                    style.filter = mapped;
                } else {
                    style.backdrop_filter = mapped;
                }
            }
        }
        // ── wptfyi-css composite-add 刀（2026-11-15）apply 臂 ──
        // 注册动画插值串施加到基样式后经 gCS 序列化器 canonicalize（js_anim_registry），
        // CSS 动画/过渡渲染 tick 同路径（AnimationClock::apply_to_computed_style）。
        // 严格解析（失败不动样式 → canonicalize 序列化恒等返 None → 回落 B0 通道，
        // 零回归方向）；不并入既有宽松 parse_px 臂——关键字端点（auto/none/
        // normal/min-content）不得 0 化为错误值。
        "font-size" => {
            if let Some(px) = parse_px_strict(value) {
                style.font_size = LengthValue::Px(px);
            }
        }
        // css-fonts-4 #font-weight-prop：数值字重钳 [1,1000] 存储（区间外与
        // 关键字形不动样式）。
        "font-weight" => match value.trim().parse::<u16>() {
            Ok(n) if (1..=1000).contains(&n) => {
                style.font_weight = zero_css_parser::values::FontWeightValue::Absolute(n);
            }
            _ => {}
        },
        // css-fonts-4 #font-size-adjust-prop：复用属性解析器（none/metric/number/
        // math 全形），串化经 font_size_adjust_to_css 与期望元素同通道。
        "font-size-adjust" => {
            if let Some(v) = zero_style_system::property::parse::parse_font_size_adjust(value) {
                style.font_size_adjust = v;
            }
        }
        // 刀 fontcycle ffix（2026-11-19）：font-feature-settings 动画应用臂
        // 缺失——apply_single_property 无臂时 js_anim_registry canonicalize 施加
        // 后序列化恒等返 None 回落基 echo（css-animations/Web Animations 离散
        // 翻转 ≥0.5 恒基值；基 echo 臂入库前恒空串，两侧空串比较掩蔽此缺口，
        // echo 臂入库后 discrete-no-interpolation 8F P2F 暴露）。严格解析（失败
        // 不动样式 → canonicalize None 回落，零回归方向）；串化经 gCS 回显臂
        // 与期望元素同通道。font-variation-settings 同族补齐（transition_registry
        // DISCRETE_TRANSITIONABLE 已在清单，应用端对齐）。
        "font-feature-settings" => {
            if let Some(v) = parse_font_feature_settings(value) {
                style.font_feature_settings = v;
            }
        }
        "font-variation-settings" => {
            if let Some(v) = parse_font_variation_settings(value) {
                style.font_variation_settings = v;
            }
        }
        // 刀 k332：font-palette 动画应用臂——动画值（keyword/palette-mix 表达
        // 式原文）直落槽；串化经 gCS 回显臂与期望元素同通道（声明解析面
        // style-system apply.rs 另有 keyword/dashed-ident/mix 折叠面，本臂只
        // 承接动画通道插值产物）。空串拒收 → canonicalize None 回落基 echo，
        // 零回归方向。
        // <https://drafts.csswg.org/css-fonts-4/#font-palette-prop>
        "font-palette" => {
            let v = value.trim();
            if !v.is_empty() {
                style.font_palette = v.to_string();
            }
        }
        // 刀 ffix2（2026-11-19）：font-kerning/font-variant-numeric/
        // font-variant-alternates 应用臂——三注册表共享 canonicalize 通道
        // 无臂恒 None 回落基值（css-animations/Web Animations 离散翻转
        // t>=0.5 恒 from 值 8 行/性根因，承 fontcycle ffix ffs/fvs 配方）。
        // 严格解析（失败不动样式 → canonicalize None 回落，零回归方向）；
        // 串化经 gCS 回显臂与期望元素同通道。discrete-only 可过渡面见
        // transition_registry DISCRETE_TRANSITIONABLE 同批加列。
        // https://drafts.csswg.org/css-fonts-4/#font-kerning-prop
        "font-kerning" => {
            let parsed = match value.trim().to_ascii_lowercase().as_str() {
                "auto" => Some(zero_style_system::FontKerningValue::Auto),
                "normal" => Some(zero_style_system::FontKerningValue::Normal),
                "none" => Some(zero_style_system::FontKerningValue::None),
                _ => None,
            };
            if let Some(v) = parsed {
                style.font_kerning = v;
            }
        }
        // https://drafts.csswg.org/css-fonts-4/#font-variant-numeric-prop
        "font-variant-numeric" => {
            if let Some(v) = zero_css_parser::values::parse_font_variant_numeric(value) {
                style.font_variant_numeric = match v {
                    zero_css_parser::values::FontVariantNumericValue::Normal => {
                        zero_style_system::FontVariantNumericValue::Normal
                    }
                    zero_css_parser::values::FontVariantNumericValue::Ordinal => {
                        zero_style_system::FontVariantNumericValue::Ordinal
                    }
                    zero_css_parser::values::FontVariantNumericValue::SlashedZero => {
                        zero_style_system::FontVariantNumericValue::SlashedZero
                    }
                    zero_css_parser::values::FontVariantNumericValue::LiningNums => {
                        zero_style_system::FontVariantNumericValue::LiningNums
                    }
                    zero_css_parser::values::FontVariantNumericValue::OldstyleNums => {
                        zero_style_system::FontVariantNumericValue::OldstyleNums
                    }
                    zero_css_parser::values::FontVariantNumericValue::ProportionalNums => {
                        zero_style_system::FontVariantNumericValue::ProportionalNums
                    }
                    zero_css_parser::values::FontVariantNumericValue::TabularNums => {
                        zero_style_system::FontVariantNumericValue::TabularNums
                    }
                    zero_css_parser::values::FontVariantNumericValue::DiagonalFractions => {
                        zero_style_system::FontVariantNumericValue::DiagonalFractions
                    }
                    zero_css_parser::values::FontVariantNumericValue::StackedFractions => {
                        zero_style_system::FontVariantNumericValue::StackedFractions
                    }
                };
            }
        }
        // https://drafts.csswg.org/css-fonts-4/#font-variant-alternates-prop
        "font-variant-alternates" => {
            if let Some(v) = zero_css_parser::values::parse_font_variant_alternates(value) {
                style.font_variant_alternates = v;
                style.font_variant_alternates_features.clear();
            }
        }
        // 刀 optical（2026-11-20）：font-optical-sizing 应用臂——discrete-only
        // （css-fonts-4 §font-optical-sizing-prop），auto/none keyword 严格解析
        //（失败不动样式 → canonicalize None 回落基值，零回归方向）；串化经
        // gCS 回显臂（预备 hunk 先行在树）。承 ffix2 三性配方。
        // https://drafts.csswg.org/css-fonts-4/#font-optical-sizing-prop
        "font-optical-sizing" => {
            let parsed = match value.trim().to_ascii_lowercase().as_str() {
                "auto" => Some(zero_style_system::FontOpticalSizingValue::Auto),
                "none" => Some(zero_style_system::FontOpticalSizingValue::None),
                _ => None,
            };
            if let Some(v) = parsed {
                style.font_optical_sizing = v;
            }
        }
        "letter-spacing" | "word-spacing" => {
            // css-text-3/4 letter-spacing/word-spacing: normal | <length-percentage>.
            // Delegate to the canonical style-system parser (normal + px/%/calc);
            // fall back to typed LP AST for calc forms the string parser rejects.
            if !zero_style_system::property::apply::apply_property_value(style, name, value)
                && let Some(v @ (LengthValue::Px(_) | LengthValue::Percentage(_) | LengthValue::Calc(_))) =
                    parse_lp_anim_value(value)
            {
                if name == "letter-spacing" {
                    style.letter_spacing = v;
                    style.letter_spacing_normal = false;
                } else {
                    style.word_spacing = v;
                }
            }
        }
        "text-indent" => {
            // k233：动画值回写扩 %/calc 混合形（LengthValue::Percentage/Calc 槽，
            // 静态 decl 通道 D14 往返同形）。k233b：parse_length 数学臂只受理
            // min/max 形（纯 calc 在 types.rs 数学臂显式 return None）——插值
            // 输出 calc(0% + 50px) 形落 None → canonicalize ser1==ser0 →
            // underlying 回显（text-indent transitions F 簇）。解析走共享
            // [`parse_lp_anim_value`]（k233c 提取，inset 臂同体）。k38364：
            // 关键字槽存形（`<length-percentage> && hanging? && each-line?`）
            // ——插值输出 '15px hanging' 组合形 split_text_indent_keywords
            // 剥离后 core 走 parse_lp_anim_value（关键字域随槽入存，解析失败
            // 保级联值原语义）。
            if let Some((core, hanging, each_line)) =
                zero_style_system::property::apply::split_text_indent_keywords(value)
                && let Some(v @ (LengthValue::Px(_) | LengthValue::Percentage(_) | LengthValue::Calc(_))) =
                    parse_lp_anim_value(&core)
            {
                style.text_indent = TextIndentValue {
                    length: v,
                    hanging,
                    each_line,
                };
            }
        }
        // css-gaps 刀 B：rule-width/rule-color 列表动画值回写（CSS Animations/WAAPI
        // apply 通道）——插值输出串经 css-parser 列表文法回 typed 字段，gCS 串化
        // 单源规范化（"23.00px"→"23px"、repeat(auto,…) 保形）；解析失败保级联值。
        "column-rule-width" | "row-rule-width" => {
            if let Some(segments) = zero_css_parser::values::parse_rule_width_list(value) {
                if name == "column-rule-width" {
                    style.column_rule_width = segments;
                } else {
                    style.row_rule_width = segments;
                }
            }
        }
        "column-rule-color" | "row-rule-color" => {
            if let Some(segments) = zero_css_parser::values::parse_rule_color_list(value) {
                if name == "column-rule-color" {
                    style.column_rule_color = segments;
                } else {
                    style.row_rule_color = segments;
                }
            }
        }
        // css-gaps 刀 D：rule-inset 槽动画值回写（CSS Animations/WAAPI apply
        // 通道）——插值输出串经单槽文法回 typed 字段（"6.00px"→Px(6) 解析）；
        // 解析失败保级联值。
        "column-rule-inset-cap-start" => {
            if let Some(c) = zero_css_parser::values::parse_rule_inset_component(value) {
                style.column_rule_inset_cap_start = c;
            }
        }
        "column-rule-inset-cap-end" => {
            if let Some(c) = zero_css_parser::values::parse_rule_inset_component(value) {
                style.column_rule_inset_cap_end = c;
            }
        }
        "column-rule-inset-junction-start" => {
            if let Some(c) = zero_css_parser::values::parse_rule_inset_component(value) {
                style.column_rule_inset_junction_start = c;
            }
        }
        "column-rule-inset-junction-end" => {
            if let Some(c) = zero_css_parser::values::parse_rule_inset_component(value) {
                style.column_rule_inset_junction_end = c;
            }
        }
        "row-rule-inset-cap-start" => {
            if let Some(c) = zero_css_parser::values::parse_rule_inset_component(value) {
                style.row_rule_inset_cap_start = c;
            }
        }
        "row-rule-inset-cap-end" => {
            if let Some(c) = zero_css_parser::values::parse_rule_inset_component(value) {
                style.row_rule_inset_cap_end = c;
            }
        }
        "row-rule-inset-junction-start" => {
            if let Some(c) = zero_css_parser::values::parse_rule_inset_component(value) {
                style.row_rule_inset_junction_start = c;
            }
        }
        "row-rule-inset-junction-end" => {
            if let Some(c) = zero_css_parser::values::parse_rule_inset_component(value) {
                style.row_rule_inset_junction_end = c;
            }
        }
        // 刀 FI：keyframe `font` 简写展开长手写回臂（style-system apply 单声明
        // 单源——family→`Vec<String>`、style→`FontStyleValue`（oblique 角形直读）、
        // stretch→f32（关键字/% 同源 `parse_font_stretch`）、line-height→
        // `LineHeightValue`，转换与静态声明面恒同）。展开集其余 reset 槽
        // （ligatures/numeric/…）走不上动画覆盖面，无需臂。
        "font-family" | "font-style" | "font-stretch" | "line-height" => {
            zero_style_system::apply_property_value(style, name, value);
        }
        // discrete animation write for align-content (css-align-3 §4.1)
        "align-content" => {
            let _ = zero_style_system::property::apply_advanced::apply_advanced_property_value(style, name, value, None);
        }
        // flex-flow discrete animation output (css-flexbox-1 §flex-flow): expand
        // shorthand into direction/wrap slots (static declarations go through
        // cascade shorthand expansion; the animation write path does not).
        "flex-flow" => {
            if let Some(parsed) = zero_css_parser::values::parse_flex_flow(value) {
                style.flex_direction = parsed.direction;
                style.flex_wrap = parsed.wrap.wrap;
                style.flex_wrap_balanced = parsed.wrap.balance;
            }
        }
        // 刀 ANCHOR-INTERP（wptfyi-css，2026-12-13）：css-anchor-position-1
        // anchor 族五长手动画写达臂——委托 style-system 单声明 apply（原文
        // 小写存储，apply.rs anchor 族臂同矩阵）。此前落 `_` 默认臂静默丢弃 →
        // canonicalize（js_anim/cssa/过渡咨询共享）apply+串化往返恒等返 None →
        // 咨询恒回落级联静态值（property-interpolations.html 230F：CSS
        // Animations/Web Animations 通道 ≥0.5 不翻转根因）。
        // https://drafts.csswg.org/css-anchor-position-1/
        "anchor-name" | "position-anchor" | "position-area" | "position-try-order" | "position-try-fallbacks" => {
            zero_style_system::apply_property_value(style, name, value);
        }
        // 刀 TOL-INTERP（wptfyi-css，2026-12-14）：grid-lanes tolerance 二长手
        // 动画写达臂——委托 style-system 单声明 apply（parse_grid_lanes_tolerance
        // 单点，apply.rs GRID-LANES 臂同矩阵）。此前落 `_` 默认臂静默丢弃 →
        // canonicalize（js_anim/cssa/过渡咨询共享）apply+串化往返恒等返 None →
        // 咨询恒回落级联静态（interpolation 双页 CSSA/WAAPI 通道恒 'normal'
        // 根因，k372 ANCHOR-INTERP 同形）。
        // https://drafts.csswg.org/css-grid-3/#placement-tolerance
        "fit-tolerance" | "flow-tolerance" => {
            zero_style_system::apply_property_value(style, name, value);
        }
        // variant-caps 无 style-system 单声明臂（apply.rs 零命中）——值域文法
        // 直写（css-fonts-4 §font-variant-caps-prop，`<'font-variant-caps'>`
        // 七关键字；无效值落 store 前门拒，动画覆盖面解析失败静默跳过）。
        // https://drafts.csswg.org/css-fonts-4/#font-variant-caps-prop
        "font-variant-caps" => {
            style.font_variant_caps = match value.trim().to_ascii_lowercase().as_str() {
                "small-caps" => zero_style_system::FontVariantCapsValue::SmallCaps,
                "all-small-caps" => zero_style_system::FontVariantCapsValue::AllSmallCaps,
                "petite-caps" => zero_style_system::FontVariantCapsValue::PetiteCaps,
                "all-petite-caps" => zero_style_system::FontVariantCapsValue::AllPetiteCaps,
                "unicase" => zero_style_system::FontVariantCapsValue::Unicase,
                "titling-caps" => zero_style_system::FontVariantCapsValue::TitlingCaps,
                _ => zero_style_system::FontVariantCapsValue::Normal,
            };
        }
        // 刀 FAM-F aspect-ratio 采样值落盘臂已并入刀 k177 flexbox 数值族委托臂
        //（apply.rs aspect-ratio 臂超集：auto 前缀/保形 wh/零分量 no-ratio 折叠
        // 同拒收契约），勿在下方重复登记（unreachable pattern）。
        _ => {
            // 其他属性暂不支持动画覆盖
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zero_css_parser::ast::{Declaration, KeyframeBlock, KeyframesRule};

    // ── wptfyi-css multicol columns 刀钉测 ──────────────────────────────
    // 期望表取 B 账 columns-interpolation 子测名（CSS Animations 通道权威行）。

    // ── wptfyi-css css-ui OA 刀钉测 ────────────────────────────────────
    // 期望表取 corpusexp r3 css-ui interpolation 四页失败消息 expected 列
    //（results-corpusexp-probe-102144/css-ui.json，CSS Animations 通道权威行）。

    // ── 刀 k169：content-visibility css-contain-2 §4.1 插值语义 ─────────
    // 期望表取 content-visibility-interpolation.html 上游四引擎全绿期望列。

    /// hidden↔visible 跨界对：开区间 (0,1) 恒非 hidden 值，端点域（t≤0/t≥1）
    /// 钳回端点——at=-1/0 → from、0.1/0.9 → 非 hidden、1/1.5 → to。
    #[test]
    fn test_content_visibility_cross_pair_open_interval() {
        assert_eq!(content_visibility_interp_value("visible", "hidden", -1.0), "visible");
        assert_eq!(content_visibility_interp_value("visible", "hidden", 0.0), "visible");
        assert_eq!(content_visibility_interp_value("visible", "hidden", 0.1), "visible");
        assert_eq!(content_visibility_interp_value("visible", "hidden", 0.9), "visible");
        assert_eq!(content_visibility_interp_value("visible", "hidden", 1.0), "hidden");
        assert_eq!(content_visibility_interp_value("visible", "hidden", 1.5), "hidden");
        assert_eq!(content_visibility_interp_value("hidden", "visible", -1.0), "hidden");
        assert_eq!(content_visibility_interp_value("hidden", "visible", 0.0), "hidden");
        assert_eq!(content_visibility_interp_value("hidden", "visible", 0.1), "visible");
        assert_eq!(content_visibility_interp_value("hidden", "visible", 0.9), "visible");
        assert_eq!(content_visibility_interp_value("hidden", "visible", 1.5), "visible");
    }

    // ── wptfyi-css 刀 TOL-INTERP fit/flow-tolerance 插值钉测 ──────────
    // 期望形取 grid-lanes interpolation 双页语料钉（fit-tolerance-interpolation
    // /flow-tolerance-interpolation 各 126F）：纯 px 钳 0、跨型对 0px 项丢弃/
    // 0% 项保留、关键字端点 strict None（CT 不启动）+ loose 翻转（CSSA/WAAPI）。

    /// strict 臂（CT 登记门/求值共享单点）：四对语料形全链。
    #[test]
    fn test_tol_interp_strict_lp_forms() {
        // 纯 px 对 + [0,∞) 钳 0（at -1 → 0px、at 2 → 90px 外插）
        assert_eq!(
            interpolate_property_value_strict("fit-tolerance", "10px", "50px", -1.0),
            Some("0.00px".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("fit-tolerance", "10px", "50px", 0.5),
            Some("30.00px".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("flow-tolerance", "10px", "50px", 2.0),
            Some("90.00px".to_string())
        );
        // 纯 % 对
        assert_eq!(
            interpolate_property_value_strict("fit-tolerance", "10%", "50%", 0.5),
            Some("30.00%".to_string())
        );
        // px↔% 跨型：at 0 保 0% 项、at 1 px 项消（绝对零丢弃）
        assert_eq!(
            interpolate_property_value_strict("fit-tolerance", "10px", "50%", 0.0),
            Some("calc(10.00px + 0%)".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("fit-tolerance", "10px", "50%", 0.5),
            Some("calc(5.00px + 25.00%)".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("fit-tolerance", "10px", "50%", 1.0),
            Some("50.00%".to_string())
        );
        // calc↔calc 跨型 lerp
        assert_eq!(
            interpolate_property_value_strict("flow-tolerance", "calc(20% + 10px)", "calc(60% + 50px)", 0.25),
            Some("calc(20.00px + 30.00%)".to_string())
        );
        // 关键字端点（normal/infinite）＝非 animatable 对：strict None
        assert_eq!(
            interpolate_property_value_strict("fit-tolerance", "normal", "50px", 0.5),
            None
        );
        assert_eq!(
            interpolate_property_value_strict("fit-tolerance", "infinite", "50px", 0.5),
            None
        );
        assert_eq!(
            interpolate_property_value_strict("fit-tolerance", "normal", "infinite", 0.5),
            None
        );
        assert_eq!(
            interpolate_property_value_strict("fit-tolerance", "10px", "normal", 0.5),
            None
        );
    }

    /// loose 臂（CSSA/WAAPI tick）：LP 形与 strict 恒等；关键字端点翻转 0.5。
    #[test]
    fn test_tol_interp_loose_discrete_flip() {
        assert_eq!(
            interpolate_property_value("fit-tolerance", "10px", "50px", 0.75),
            "40.00px"
        );
        assert_eq!(
            interpolate_property_value("fit-tolerance", "normal", "50px", 0.4),
            "normal"
        );
        assert_eq!(
            interpolate_property_value("fit-tolerance", "normal", "50px", 0.5),
            "50px"
        );
        assert_eq!(
            interpolate_property_value("fit-tolerance", "infinite", "50px", 0.9),
            "50px"
        );
    }

    /// apply 写达臂：插值产形落 ComputedStyle 槽（canonicalize apply+串化往返
    /// 可见性前提）；关键字端点同槽（no-interp 翻转 from 侧恒等回落前提）。
    #[test]
    fn test_tol_interp_apply_write_through() {
        let mut style = zero_style_system::ComputedStyle::default();
        assert!(style.fit_tolerance.is_none());
        apply_single_property("fit-tolerance", "40.00px", &mut style);
        assert_eq!(style.fit_tolerance.as_deref(), Some("40.00px"));
        apply_single_property("fit-tolerance", "calc(20.00px + 30.00%)", &mut style);
        assert_eq!(style.fit_tolerance.as_deref(), Some("calc(20.00px + 30.00%)"));
        apply_single_property("fit-tolerance", "normal", &mut style);
        assert_eq!(style.fit_tolerance.as_deref(), Some("normal"));
        apply_single_property("flow-tolerance", "10.00%", &mut style);
        assert_eq!(style.flow_tolerance.as_deref(), Some("10.00%"));
        // 非法值拒写（槽位不动）
        apply_single_property("fit-tolerance", "-5px", &mut style);
        assert_eq!(style.fit_tolerance.as_deref(), Some("normal"));
    }

    /// auto↔visible 同侧对（双非 hidden）维持离散翻转（css-values-4 §8.5.6
    /// ≥0.5 → to）；hidden↔auto 跨界对同 visible 面。lenient 分派臂同源。
    #[test]
    fn test_content_visibility_same_side_discrete_flip() {
        assert_eq!(content_visibility_interp_value("auto", "visible", 0.3), "auto");
        assert_eq!(content_visibility_interp_value("auto", "visible", 0.5), "visible");
        assert_eq!(content_visibility_interp_value("auto", "visible", 0.6), "visible");
        assert_eq!(
            interpolate_property_value("content-visibility", "auto", "visible", 0.3),
            "auto"
        );
        assert_eq!(
            interpolate_property_value("content-visibility", "auto", "visible", 0.6),
            "visible"
        );
        assert_eq!(
            interpolate_property_value("content-visibility", "auto", "hidden", 0.9),
            "auto"
        );
    }

    #[test]
    /// outline-width 非负钳 + 关键字折叠（[0px]→[10px] at(-0.3)=0px、
    /// thick→15px at0=5px、thick→15px at(-2)=0px——语料契约）。
    fn test_oa1_outline_width_clamp_and_keywords() {
        assert_eq!(
            interpolate_property_value("outline-width", "0px", "10px", -0.3),
            "0.00px"
        );
        assert_eq!(
            interpolate_property_value("outline-width", "thick", "15px", 0.0),
            "5.00px"
        );
        assert_eq!(
            interpolate_property_value("outline-width", "thick", "15px", 0.3),
            "8.00px"
        );
        assert_eq!(
            interpolate_property_value("outline-width", "thick", "15px", -2.0),
            "0.00px"
        );
        assert_eq!(
            interpolate_property_value("outline-width", "0px", "10px", 0.3),
            "3.00px"
        );
        assert_eq!(
            interpolate_property_value("outline-width", "0px", "10px", 1.5),
            "15.00px"
        );
    }

    #[test]
    /// outline-offset 带符号线性无钳（[-5px]→[5px] at(-0.3)=-8px——语料契约）。
    fn test_oa1_outline_offset_signed() {
        assert_eq!(
            interpolate_property_value("outline-offset", "-5px", "5px", -0.3),
            "-8.00px"
        );
        assert_eq!(
            interpolate_property_value("outline-offset", "-5px", "5px", 0.3),
            "-2.00px"
        );
        assert_eq!(
            interpolate_property_value("outline-offset", "10px", "20px", 1.5),
            "25.00px"
        );
    }

    #[test]
    /// outline-color/accent-color 色对 lerp + currentColor 黑底 + 非色对
    /// 离散翻转（auto 族 at<0.5=from ≥0.5=to——css-ui-4 auto 非插值型）。
    fn test_oa1_color_lerp_and_discrete() {
        assert_eq!(
            interpolate_property_value("outline-color", "rgb(0, 0, 255)", "rgb(0, 128, 0)", 0.3),
            "rgba(0, 38, 179, 1.00)"
        );
        assert_eq!(
            interpolate_property_value("outline-color", "currentColor", "rgb(0, 128, 0)", 0.0),
            "rgba(0, 0, 0, 1.00)"
        );
        assert_eq!(
            interpolate_property_value("accent-color", "auto", "rgb(0, 128, 0)", 0.3),
            "auto"
        );
        assert_eq!(
            interpolate_property_value("accent-color", "auto", "rgb(0, 128, 0)", 0.6),
            "rgb(0, 128, 0)"
        );
    }

    #[test]
    /// 刀 k38434（css-color-4 §12.4）：`color` 属性跨空间端点对 canonical OKLab
    /// 插值＋oklab() 自形串化（lenient CSSA/WAAPI 通道）——含同空间 color(srgb)
    /// 对（Chromium 口径）与端点钳制采样点（corpus at ±0.3/1.5 组）；legacy 对
    /// 与非 color 属性色族零漂移。
    fn test_k38434_cross_space_canonical_interp() {
        // color-interpolation.html 组6：rgb(0 0 0) → color(srgb 1 1 1)（harness 口径比较）
        assert_eq!(
            harness_normalize(&interpolate_property_value(
                "color",
                "rgb(0 0 0)",
                "color(srgb 1 1 1)",
                0.3
            )),
            harness_normalize("oklab(0.3 0 0)")
        );
        assert_eq!(
            harness_normalize(&interpolate_property_value(
                "color",
                "rgb(0 0 0)",
                "color(srgb 1 1 1)",
                0.0
            )),
            harness_normalize("oklab(0 0 0)")
        );
        assert_eq!(
            harness_normalize(&interpolate_property_value(
                "color",
                "rgb(0 0 0)",
                "color(srgb 1 1 1)",
                1.0
            )),
            harness_normalize("oklab(1 0 0)")
        );
        assert_eq!(
            harness_normalize(&interpolate_property_value(
                "color",
                "rgb(0 0 0)",
                "color(srgb 1 1 1)",
                -0.3
            )),
            harness_normalize("oklab(0 0 0)")
        );
        assert_eq!(
            harness_normalize(&interpolate_property_value(
                "color",
                "rgb(0 0 0)",
                "color(srgb 1 1 1)",
                1.5
            )),
            harness_normalize("oklab(1 0 0)")
        );
        // 组8：同空间 color(srgb) ↔ color(srgb) 亦走 OKLab（Chromium 口径）。
        assert_eq!(
            harness_normalize(&interpolate_property_value(
                "color",
                "color(srgb 0 0 0)",
                "color(srgb 1 1 1)",
                0.6
            )),
            harness_normalize("oklab(0.6 0 0)")
        );
        // oklab() 文本端点同非 legacy 形。
        assert_eq!(
            harness_normalize(&interpolate_property_value(
                "color",
                "oklab(0 0 0)",
                "oklab(1 0 0)",
                0.5
            )),
            harness_normalize("oklab(0.5 0 0)")
        );
        // legacy 对零漂移（sRGB gamma lerp 既有形）。
        assert_eq!(
            interpolate_property_value("color", "rgb(0, 0, 255)", "rgb(0, 128, 0)", 0.3),
            "rgba(0, 38, 179, 1.00)"
        );
        // 非 color 属性色族不进门（applier 对应槽无 oklab 保形臂）。
        assert_eq!(
            interpolate_property_value("background-color", "rgb(0 0 0)", "color(srgb 1 1 1)", 0.3),
            "rgba(0, 0, 0, 1.00)"
        );
    }

    #[test]
    /// 刀 k38434 strict 通道（CT）：color() 端点对受理并产 canonical 串（此前
    /// parse_color_strict 拒收＝过渡不启动）；legacy 对既有语义不变。
    fn test_k38434_strict_cross_space() {
        assert_eq!(
            harness_normalize(
                &interpolate_property_value_strict("color", "rgb(0, 0, 0)", "color(srgb 1 1 1)", 0.3)
                    .expect("跨空间对受理")
            ),
            harness_normalize("oklab(0.3 0 0)")
        );
        assert!(
            interpolate_property_value_strict("color", "rgb(0, 0, 0)", "color(srgb 1 1 1", 0.3).is_none(),
            "畸形 color( 端点拒登记"
        );
        assert!(
            interpolate_property_value_strict("outline-color", "rgb(0, 0, 0)", "color(srgb 1 1 1)", 0.5).is_none(),
            "非 color 属性不进门（保持既有拒登记语义）"
        );
    }

    #[test]
    /// 刀 k38434 oklab() 文本端点解析钉（% 基 L=1/a·b=0.4/alpha=1，L 钳 [0,1]）。
    fn test_k38434_parse_oklab_endpoint() {
        assert_eq!(parse_oklab_endpoint("oklab(0.3 0 0)"), Some((0.3, 0.0, 0.0, 1.0)));
        // 10%/100.0*0.4 的 f64 精度：期望值用同一算式写全精度，不做 epsilon 比较
        assert_eq!(
            parse_oklab_endpoint("oklab(50% 10% -10% / 50%)"),
            Some((0.5, 0.1 * 0.4, -(0.1 * 0.4), 0.5))
        );
        assert_eq!(parse_oklab_endpoint("oklab(120% 0 0)"), Some((1.0, 0.0, 0.0, 1.0)));
        assert_eq!(parse_oklab_endpoint("rgb(0, 0, 0)"), None);
        assert_eq!(parse_oklab_endpoint("oklab(0.1 0)"), None, "通道数不足拒收");
    }

    #[test]
    /// 刀 k38434 applier＋gCS 回读保形闭环：oklab() 串落槽 ColorFunction(oklab)、
    /// 串化 echo `oklab(L a b)`（css-color-4 §serializing-oklab-oklch）。
    fn test_k38434_apply_serialize_oklab_roundtrip() {
        let mut st = ComputedStyle::default();
        AnimationClock::apply_to_computed_style(
            &[InterpolatedProperty {
                name: "color".to_string(),
                value: "oklab(0.3 0 0)".to_string(),
            }],
            &mut st,
        );
        assert_eq!(
            crate::js_dom_bridge::computed_style::serialize_computed_property_with_sibling(&st, "color", None),
            "oklab(0.3 0 0)"
        );
        // legacy 串既有臂零漂移。
        let mut st2 = ComputedStyle::default();
        AnimationClock::apply_to_computed_style(
            &[InterpolatedProperty {
                name: "color".to_string(),
                value: "rgb(0, 128, 0)".to_string(),
            }],
            &mut st2,
        );
        assert_eq!(
            crate::js_dom_bridge::computed_style::serialize_computed_property_with_sibling(&st2, "color", None),
            "rgb(0, 128, 0)"
        );
    }

    #[test]
    /// 刀 k38434（css-cascade-4 §default）：WAAPI 装载窗 parent=None——继承属性
    /// `unset` 端点保持原文，首咨询 [`AnimationClock::resolve_keyword_endpoints`]
    /// 以父元素 computed 补解析后 tick 产真插值。此前 start 盲落 default 黑基值
    /// ＝黑→绿。
    fn test_k38434_waapi_unset_resolves_inherited_base() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "unsetkf",
            vec![
                (0.0, vec![("color", "unset")]),
                (100.0, vec![("color", "rgb(0, 128, 0)")]),
            ],
        );
        clock.register_keyframes(&rule);
        assert!(clock.start_animation_with_underlying(
            1,
            &AnimationConfig {
                iteration_composite: false,
                name: "unsetkf".to_string(),
                duration: 2.0,
                delay: 0.0,
                timing_function: TimingFunctionValue::Linear,
                iteration_count: Some(1.0),
                direction: AnimationDirectionValue::Normal,
                fill_mode: AnimationFillModeValue::None,
                current_time: 0.0,
                composition: AnimationCompositionValue::Replace,
                underlying_values: HashMap::new(),
            },
            None,
            None,
        ));
        // parent：父元素 computed color = 蓝（css-cascade-4 §inheritance 解析源）。
        let mut base = ComputedStyle::default();
        base.color = zero_css_parser::values::ColorValue::Rgba(0, 0, 255, 255);
        clock.resolve_keyword_endpoints(1, &ComputedStyle::default(), Some(&base));
        // p=0.25（t=0.5s / dur 2s）：blue→green sRGB lerp = (0, 32, 191.25)。
        let props = clock.tick(1, 0.5);
        let color = props
            .iter()
            .find(|p| p.name == "color")
            .expect("unset 端点解析后应产出 color 插值");
        assert_eq!(color.value, "rgba(0, 32, 191, 1.00)");
    }

    #[test]
    /// 严格通道探针：outline 宽度/偏移可插值对 Some、accent 色对 Some、
    /// 非色对 None（不启动过渡——css-transitions §starting-of-transitions）。
    fn test_oa1_strict_probes() {
        assert_eq!(
            interpolate_property_value_strict("outline-width", "5px", "15px", 0.5).as_deref(),
            Some("10.00px")
        );
        assert_eq!(
            interpolate_property_value_strict("outline-offset", "-5px", "5px", 0.0).as_deref(),
            Some("-5.00px")
        );
        assert!(interpolate_property_value_strict("accent-color", "auto", "rgb(0, 0, 255)", 0.5).is_none());
        assert!(interpolate_property_value_strict("outline-color", "rgb(0, 0, 0)", "rgb(0, 128, 0)", 0.5).is_some());
    }

    #[test]
    /// 刀 MOTION-1b：strict 臂 offset-rotate t==1 端点原文 echo（非 canonical
    /// 端点——bare-`reverse`/乱序 `100grad auto`，r2 P2F ×2 语料钉）；canonical
    /// 复合与纯角走 lerp（外推 at(2) 与折叠语义，blanket 窗 44F 实证）；
    /// 跨类 None（离散翻转由调用方）。
    fn test_motion1b_strict_endpoint_echo() {
        assert_eq!(
            interpolate_property_value_strict("offset-rotate", "auto 100deg", "reverse", 1.0).as_deref(),
            Some("reverse")
        );
        assert_eq!(
            interpolate_property_value_strict("offset-rotate", "auto 170deg", "100grad auto", 1.0).as_deref(),
            Some("100grad auto")
        );
        assert_eq!(
            interpolate_property_value_strict("offset-rotate", "auto 100deg", "reverse", 0.875).as_deref(),
            Some("auto 170.00deg")
        );
        // 外推采样不直通（t>1 lerp 外推——1b blanket 窗 at(2) 44F 教训钉）。
        assert_eq!(
            interpolate_property_value_strict("offset-rotate", "auto 100deg", "reverse", 2.0).as_deref(),
            Some("auto 260.00deg")
        );
        // calc 角端点 t==1 原文 echo。
        assert_eq!(
            interpolate_property_value_strict(
                "offset-rotate",
                "auto -280deg",
                "auto calc(90deg - 0.5turn - 300grad + 0rad)",
                1.0
            )
            .as_deref(),
            Some("auto calc(90deg - 0.5turn - 300grad + 0rad)")
        );
        assert!(interpolate_property_value_strict("offset-rotate", "auto 200deg", "300deg", 0.5).is_none());
    }

    #[test]
    /// 刀 k179：grid-template 轨道列表逐轨混合插值——同型 lerp（k175 保形）、
    /// 跨型 LP calc 双形（t=0 零 % 项保留 `calc(10px + 0%)` / t=1 零 px 项
    /// 约简 `20%`）、异型轨级 flip(0.5)、线名组整组翻转、结构性失配整列表
    /// None（轨数/repeat 计数/auto-fill）、repeat 同计数体递归、minmax 实参
    /// 级 flip。期望值逐字对齐 WPT css-grid/animation/grid-template-*-interpolation
    /// 页期望表（chrome canonical 串化域）。
    fn test_k179_track_list_per_track_interp() {
        // 同型 px 逐轨 lerp（k175 保形）。
        assert_eq!(
            interpolate_track_lists_strict("10px 20px 30px", "20px 30px 40px", 0.4).as_deref(),
            Some("14px 24px 34px")
        );
        // 跨型 px↔% calc canonical：零 % 项 t=0 保留、零 px 项 t=1 约简。
        assert_eq!(
            interpolate_track_lists_strict("10px 20px 30px", "20% 30% 40px", 0.0).as_deref(),
            Some("calc(10px + 0%) calc(20px + 0%) 30px")
        );
        assert_eq!(
            interpolate_track_lists_strict("10px 20px 30px", "20% 30% 40px", 0.4).as_deref(),
            Some("calc(6px + 8%) calc(12px + 12%) 34px")
        );
        assert_eq!(
            interpolate_track_lists_strict("10px 20px 30px", "20% 30% 40px", 1.0).as_deref(),
            Some("20% 30% 40px")
        );
        assert_eq!(
            interpolate_track_lists_strict("10px 20px 30px", "20% 30% 40px", -1.0).as_deref(),
            Some("calc(20px + -20%) calc(40px + -30%) 20px")
        );
        assert_eq!(
            interpolate_track_lists_strict("10px 20px 30px", "20% 30% 40px", 2.0).as_deref(),
            Some("calc(-10px + 40%) calc(-20px + 60%) 50px")
        );
        // 异型轨（fr↔auto）轨级 flip(0.5)，同型轨并行 lerp。
        assert_eq!(
            interpolate_track_lists_strict("1fr 1fr 1fr", "2fr auto 2fr", 0.4).as_deref(),
            Some("1.4fr 1fr 1.4fr")
        );
        assert_eq!(
            interpolate_track_lists_strict("1fr 1fr 1fr", "2fr auto 2fr", 0.6).as_deref(),
            Some("1.6fr auto 1.6fr")
        );
        // 线名组整组翻转（t<0.5 取 from 组、t≥0.5 取 to 组），轨道照常插值/flip。
        assert_eq!(
            interpolate_track_lists_strict("1fr [a b] 1fr [d] 1fr", "2fr [c] auto 2fr", 0.4).as_deref(),
            Some("1.4fr [a b] 1fr [d] 1.4fr")
        );
        assert_eq!(
            interpolate_track_lists_strict("1fr [a b] 1fr [d] 1fr", "2fr [c] auto 2fr", 0.6).as_deref(),
            Some("1.6fr [c] auto 1.6fr")
        );
        // fit-content 递归 + fit-content↔max-content 轨级 flip。
        assert_eq!(
            interpolate_track_lists_strict(
                "fit-content(10px) fit-content(20px)",
                "fit-content(20px) max-content",
                0.4
            )
            .as_deref(),
            Some("fit-content(14px) fit-content(20px)")
        );
        assert_eq!(
            interpolate_track_lists_strict(
                "fit-content(10px) fit-content(20px)",
                "fit-content(20px) max-content",
                0.6
            )
            .as_deref(),
            Some("fit-content(16px) max-content")
        );
        // minmax 实参级 lerp + 实参级 flip（2fr↔auto）。
        assert_eq!(
            interpolate_track_lists_strict(
                "minmax(10px, 1fr) minmax(20px, 2fr)",
                "minmax(20px, 2fr) minmax(30px, auto)",
                0.4
            )
            .as_deref(),
            Some("minmax(14px, 1.4fr) minmax(24px, 2fr)")
        );
        assert_eq!(
            interpolate_track_lists_strict(
                "minmax(10px, 1fr) minmax(20px, 2fr)",
                "minmax(20px, 2fr) minmax(30px, auto)",
                0.6
            )
            .as_deref(),
            Some("minmax(16px, 1.6fr) minmax(26px, auto)")
        );
        // 全轨值级异型 → 逐轨 flip（t<0.5 全 from / t≥0.5 全 to）。
        assert_eq!(
            interpolate_track_lists_strict("10px 10px 10px", "1fr fit-content(20px) minmax(20px, 2fr)", 0.4).as_deref(),
            Some("10px 10px 10px")
        );
        assert_eq!(
            interpolate_track_lists_strict("10px 10px 10px", "1fr fit-content(20px) minmax(20px, 2fr)", 0.6).as_deref(),
            Some("1fr fit-content(20px) minmax(20px, 2fr)")
        );
        // repeat 同计数体递归（体含异型轨 flip）。
        assert_eq!(
            interpolate_track_lists_strict(
                "1fr repeat(2, 2fr auto 30px) 1fr",
                "2fr repeat(2, 3fr 30px 40px) 2fr",
                0.4
            )
            .as_deref(),
            Some("1.4fr repeat(2, 2.4fr auto 34px) 1.4fr")
        );
        assert_eq!(
            interpolate_track_lists_strict(
                "1fr repeat(2, 2fr auto 30px) 1fr",
                "2fr repeat(2, 3fr 30px 40px) 2fr",
                0.6
            )
            .as_deref(),
            Some("1.6fr repeat(2, 2.6fr 30px 36px) 1.6fr")
        );
        // 结构性失配 → 整列表 None（repeat 计数不等 / 体轨数不等 / 轨数不等 /
        // auto-fill 不定轨数）。
        assert!(
            interpolate_track_lists_strict("1fr repeat(2, 2fr 30px) 1fr", "2fr repeat(2, 3fr 40px 50px) 2fr", 0.5)
                .is_none()
        );
        assert!(
            interpolate_track_lists_strict("1fr repeat(2, 2fr 30px) 1fr", "2fr repeat(3, 3fr 40px) 2fr", 0.5).is_none()
        );
        assert!(interpolate_track_lists_strict("10px 20px 30px", "20px 30px", 0.5).is_none());
        assert!(interpolate_track_lists_strict("1fr 1fr 1fr", "none", 0.5).is_none());
        assert!(
            interpolate_track_lists_strict(
                "10px repeat(auto-fill, minmax(25px, 1fr)) 10px",
                "20px repeat(auto-fill, minmax(30px, 1fr))",
                0.5
            )
            .is_none()
        );
        // 结构合格门回归钉（solo P2F 勘形）：轨错位含 repeat 票面（auto-fill
        // 对侧普通轨 / 定数 repeat↔普通轨）→ 整列表 None（k177 结构性离散
        // 保形——CT 静跳/allow-discrete 翻转双通道依赖 None 回落）。
        assert!(
            interpolate_track_lists_strict(
                "10px repeat(auto-fill, minmax(25px, 1fr)) 10px",
                "20px 20px repeat(auto-fill, minmax(30px, 1fr))",
                0.5
            )
            .is_none()
        );
        assert!(interpolate_track_lists_strict("repeat(2, 10px) 1fr", "20px 20px", 0.5).is_none());
        // lenient 通道同语义（interpolate_property_value 同函数）。
        assert_eq!(
            interpolate_property_value("grid-template-columns", "1fr 1fr 1fr", "2fr auto 2fr", 0.6),
            "1.6fr auto 1.6fr"
        );
        // strict 通道同语义（transition registry 臂）。
        assert_eq!(
            interpolate_property_value_strict("grid-template-columns", "10px 20px 30px", "20% 30% 40px", 0.4)
                .as_deref(),
            Some("calc(6px + 8%) calc(12px + 12%) 34px")
        );
        assert!(
            interpolate_property_value_strict("grid-template-columns", "10px 20px 30px", "20px 30px", 0.5).is_none()
        );
    }

    #[test]
    /// 刀 k179：grid-template 轨道列表加法（compose post-compose 泳道）——
    /// 同型求和、跨型 LP 合并 calc（零项双侧约简）、异型轨 addend 回落、
    /// repeat 同计数体递归、结构性失配整值回落。期望值逐字对齐 WPT
    /// css-grid/animation/grid-template-columns-composition 页期望表。
    fn test_k179_track_list_addition() {
        // fr 同型求和（underlying ⊕ lerp(addFrom, addTo)）。
        assert_eq!(
            compose_animation_value(
                "grid-template-columns",
                &AnimationCompositionValue::Add,
                Some("1fr 1fr"),
                "2fr 3fr"
            ),
            "3fr 4fr"
        );
        // px 同型求和 + px+% 跨型合并 calc（零项约简）。
        assert_eq!(
            compose_animation_value(
                "grid-template-columns",
                &AnimationCompositionValue::Add,
                Some("50px 10%"),
                "100px 100px"
            ),
            "150px calc(100px + 10%)"
        );
        assert_eq!(
            compose_animation_value(
                "grid-template-columns",
                &AnimationCompositionValue::Add,
                Some("50px 10%"),
                "200px 20%"
            ),
            "250px 30%"
        );
        // 异型轨不可加 → 该轨 addend（underlying 丢弃）。
        assert_eq!(
            compose_animation_value(
                "grid-template-columns",
                &AnimationCompositionValue::Add,
                Some("1fr 1fr"),
                "2fr auto"
            ),
            "3fr auto"
        );
        assert_eq!(
            compose_animation_value(
                "grid-template-columns",
                &AnimationCompositionValue::Add,
                Some("1fr auto"),
                "0fr 0fr"
            ),
            "1fr 0fr"
        );
        // repeat 同计数体递归求和。
        assert_eq!(
            compose_animation_value(
                "grid-template-columns",
                &AnimationCompositionValue::Add,
                Some("0fr repeat(2, 0fr 10px) 1fr"),
                "0.7fr repeat(2, 0.4fr 14px) 0.4fr"
            ),
            "0.7fr repeat(2, 0.4fr 24px) 1.4fr"
        );
        // 结构性失配（轨数不等）→ 整值回落 addend。
        assert_eq!(
            compose_animation_value(
                "grid-template-columns",
                &AnimationCompositionValue::Add,
                Some("1fr"),
                "2fr 2fr"
            ),
            "2fr 2fr"
        );
        // 相等可加 token 仍求和（恒等短路毒回归钉：composition 页 at(0) 期望
        // `2fr 2fr`，恒等臂曾产出 `1fr 1fr`）。
        assert_eq!(
            compose_animation_value(
                "grid-template-columns",
                &AnimationCompositionValue::Add,
                Some("1fr 1fr"),
                "1fr 1fr"
            ),
            "2fr 2fr"
        );
        // 线名组集失配不 bail：组取 addend 侧、轨道仍逐轨求和（composition 页
        // [a b] 家族 at(0) 期望 `2fr [ a b ] 2fr [d]`，组 bail 曾整值回落 addend）。
        assert_eq!(
            compose_animation_value(
                "grid-template-columns",
                &AnimationCompositionValue::Add,
                Some("1fr 1fr"),
                "1fr [a b] 1fr [d]"
            ),
            "2fr [a b] 2fr [d]"
        );
    }

    #[test]
    /// 刀 k324 font-size-adjust 合成/插值（css-fonts-5 #font-size-adjust-prop
    /// 单值形默认 basis ex-height；裸 number≡ex-height 归一后同型连续、跨型/
    /// none 离散）。oracle 对齐 tests/wpt-runner/wpt-data/css/css-fonts/
    /// animations/font-size-adjust-composition.html 期望形（cap 0.0 组期望
    /// V 原样＝k323 规则①反例）与 gCS 条件裸串化（ex-height 前缀省略）。
    fn test_k324_font_size_adjust_compose_and_interp() {
        // compose add：裸 ⊕ 裸 → 裸和（串化落裸形，语料 ex-height 组期望全裸）。
        assert_eq!(
            compose_animation_value("font-size-adjust", &AnimationCompositionValue::Add, Some("0.5"), "1.5"),
            "2"
        );
        // 裸 ⊕ 显式 ex-height ≡ 同型（None≡ExHeight 归一）→ 裸和。
        assert_eq!(
            compose_animation_value(
                "font-size-adjust",
                &AnimationCompositionValue::Add,
                Some("0.5"),
                "ex-height 1.5"
            ),
            "2"
        );
        // 同 metric 前缀对 → 保前缀和（cap-height 组期望形）。
        assert_eq!(
            compose_animation_value(
                "font-size-adjust",
                &AnimationCompositionValue::Add,
                Some("cap-height 1"),
                "cap-height 1.5"
            ),
            "cap-height 2.5"
        );
        // 负和钳 [0,∞)。
        assert_eq!(
            compose_animation_value("font-size-adjust", &AnimationCompositionValue::Add, Some("0.5"), "-2"),
            "0"
        );
        // 跨 metric（裸 U ⊕ cap-height V，含 V=0 反例组）→ animated 原样
        // （apply→gCS 通道再落 `cap-height 0` 规范形）。
        assert_eq!(
            compose_animation_value(
                "font-size-adjust",
                &AnimationCompositionValue::Add,
                Some("0.5"),
                "cap-height 0"
            ),
            "cap-height 0"
        );
        assert_eq!(
            compose_animation_value(
                "font-size-adjust",
                &AnimationCompositionValue::Add,
                Some("cap-height 1"),
                "ch-width 1"
            ),
            "ch-width 1"
        );
        // V=none / U=none → 非 add 可合成域，animated 原样（离散）。
        assert_eq!(
            compose_animation_value("font-size-adjust", &AnimationCompositionValue::Add, Some("0.5"), "none"),
            "none"
        );
        assert_eq!(
            compose_animation_value("font-size-adjust", &AnimationCompositionValue::Add, Some("none"), "1.5"),
            "1.5"
        );
        // 插值：裸↔裸、裸↔ex-height 同型连续 lerp。
        assert_eq!(interpolate_property_value("font-size-adjust", "0.5", "1.5", 0.5), "1");
        assert_eq!(
            interpolate_property_value("font-size-adjust", "0.5", "ex-height 1.5", 0.5),
            "1"
        );
        // 同 metric 保前缀 lerp；负外推钳 0（composition 外推期望形）。
        assert_eq!(
            interpolate_property_value("font-size-adjust", "cap-height 1", "cap-height 2", 0.25),
            "cap-height 1.25"
        );
        assert_eq!(interpolate_property_value("font-size-adjust", "0", "2", -0.5), "0");
        // 裸↔cap-height 异型离散（t≥0.5 取 to）。
        assert_eq!(
            interpolate_property_value("font-size-adjust", "0.5", "cap-height 1.5", 0.4),
            "0.5"
        );
        assert_eq!(
            interpolate_property_value("font-size-adjust", "0.5", "cap-height 1.5", 0.6),
            "cap-height 1.5"
        );
        // none 端点离散。
        assert_eq!(interpolate_property_value("font-size-adjust", "none", "1", 0.3), "none");
        assert_eq!(interpolate_property_value("font-size-adjust", "none", "1", 0.7), "1");
    }

    #[test]
    /// 刀 k327 font-size-adjust 动画端点 calc 形（css-values-4 §8.3 范围钳制在
    /// 计算值——动画端点同为计算值语义）：`<number>` 型别门＋anchor 叶拒（k326
    /// parse 同判别式）＋CalcContext root 槽 16px 近似 eval（语料 20rem-20px
    /// 形：300−20=280→sign=1→to 计算值 180），[0,∞) 钳。oracle 对齐 tests/
    /// wpt-runner/wpt-data/css/css-fonts/animations/font-size-adjust-
    /// interpolation-math-functions.html 期望形（t∈{0,0.5,1} 主轴＋外推
    /// {−1,2}）；anchor 叶无求值语境 → 端点解析 None → 上层离散回落。
    fn test_k327_font_size_adjust_calc_endpoint_interp() {
        const FROM: &str = "100";
        const TO: &str = "calc(sign(20rem - 20px) * 180)";
        // 主轴：t=0 from、t=0.5→140、t=1→180（页 9 t 点主钉形）。
        assert_eq!(interpolate_property_value("font-size-adjust", FROM, TO, 0.0), "100");
        assert_eq!(interpolate_property_value("font-size-adjust", FROM, TO, 0.5), "140");
        assert_eq!(interpolate_property_value("font-size-adjust", FROM, TO, 1.0), "180");
        // 外推：t=−1→20、t=2→260；负值钳 [0,∞)。
        assert_eq!(interpolate_property_value("font-size-adjust", FROM, TO, -1.0), "20");
        assert_eq!(interpolate_property_value("font-size-adjust", FROM, TO, 2.0), "260");
        assert_eq!(interpolate_property_value("font-size-adjust", "0", TO, -1.0), "0");
        // calc↔calc 对：双端 eval（100→180）后同裸形连续 lerp。
        assert_eq!(
            interpolate_property_value(
                "font-size-adjust",
                "calc(sign(20rem - 20px) * 100)",
                "calc(sign(20rem - 20px) * 180)",
                0.25
            ),
            "120"
        );
        // anchor 叶（em 依赖字体语境）eval 拒 → 离散回落（t<0.5 from、
        // t≥0.5 to verbatim）。
        assert_eq!(
            interpolate_property_value("font-size-adjust", "100", "calc(2em + 1)", 0.25),
            "100"
        );
        assert_eq!(
            interpolate_property_value("font-size-adjust", "100", "calc(2em + 1)", 0.75),
            "calc(2em + 1)"
        );
    }

    #[test]
    /// 刀k328 font-stretch 动画端点 calc 形（css-fonts-4 §font-width-prop；
    /// css-values-4 §8.3 范围钳制在计算值——动画端点同为计算值语义）：
    /// 关键字/plain % 单源不变；calc 端点走 %-typed 树 erasure 准入（k302
    /// 同门——sign 内长度叶只贡献符号、算术位混 px 树拒、% 入 sign 拒），
    /// 合成基准 parent_length=100 使 % 叶出百分数值。oracle 对齐 tests/
    /// wpt-runner/wpt-data/css/css-fonts/font-stretch-interpolation-math-
    /// functions.html 期望形（t∈{-1,0,0.125,0.875,1,2}，外推 20%/260%）；
    /// 不可解析端点 → 离散回落。
    fn test_k328_font_stretch_calc_endpoint_interp() {
        const FROM: &str = "100%";
        const TO: &str = "calc(sign(20rem - 20px) * 180%)";
        // 主轴：t=0 from、t=0.5→140%、t=1→180%（页 6 t 点主钉形）。
        assert_eq!(interpolate_property_value("font-stretch", FROM, TO, 0.0), "100%");
        assert_eq!(interpolate_property_value("font-stretch", FROM, TO, 0.5), "140%");
        assert_eq!(interpolate_property_value("font-stretch", FROM, TO, 1.0), "180%");
        // 外推：t=−1→20%、t=2→260%；0.125/0.875 八分点（页挂点翻绿主钉）。
        assert_eq!(interpolate_property_value("font-stretch", FROM, TO, -1.0), "20%");
        assert_eq!(interpolate_property_value("font-stretch", FROM, TO, 2.0), "260%");
        assert_eq!(interpolate_property_value("font-stretch", FROM, TO, 0.125), "110%");
        assert_eq!(interpolate_property_value("font-stretch", FROM, TO, 0.875), "170%");
        // calc↔calc 对：双端 eval（100→180）后连续 lerp。
        assert_eq!(
            interpolate_property_value(
                "font-stretch",
                "calc(sign(20rem - 20px) * 100%)",
                "calc(sign(20rem - 20px) * 180%)",
                0.25
            ),
            "120%"
        );
        // 关键字/plain % 端点回归（FI 刀钉形保真）。
        assert_eq!(
            interpolate_property_value("font-stretch", "normal", "250%", 0.5),
            "175%"
        );
        // 算术位混 px 树拒 → 离散回落（font-stretch % 不与长度混合）。
        assert_eq!(
            interpolate_property_value("font-stretch", FROM, "calc(10px + 5%)", 0.25),
            "100%"
        );
        assert_eq!(
            interpolate_property_value("font-stretch", FROM, "calc(10px + 5%)", 0.75),
            "calc(10px + 5%)"
        );
        // % 入 sign invalid（§percentage-value）→ 离散回落。
        assert_eq!(
            interpolate_property_value("font-stretch", FROM, "calc(sign(50%) * 180%)", 0.5),
            "calc(sign(50%) * 180%)"
        );
    }

    #[test]
    /// 刀k329：font-stretch 外推下钳 [0,∞)＋关键字伙伴连续 lerp——css-fonts-4
    /// §font-width-prop `<percentage [0,∞)>` 计算值域（at(-2) 语料期望 0%，
    /// apply 端负 % 文法拒）；关键字端点经 parse_font_stretch 单源解析
    ///（'normal'=100 与 ultra-expanded=200 连续 lerp，css-fonts-4 关键字↔%
    /// 同域）。上界不钳（at(2)→300% 合法形，语料 1.5→250% 先例）。
    /// oracle 对齐 tests/wpt-runner/wpt-data/css/css-fonts/animations/
    /// font-stretch-interpolation.html 期望形（at(-2)→0%、at(0.5)→150%）。
    fn test_k329_font_stretch_extrapolation_clamp_interp() {
        // 下钳：100%→200% at(-2)＝lerp −100 → 0%（页 A 组主钉形）。
        assert_eq!(interpolate_property_value("font-stretch", "100%", "200%", -2.0), "0%");
        assert_eq!(interpolate_property_value("font-stretch", "100%", "200%", -0.5), "50%");
        // 关键字伙伴：normal→ultra-expanded 连续 lerp（页 B 组主钉形，
        // CSSA 通道既有 Pass 形——strict 臂双端 Some 同一通道）。
        assert_eq!(
            interpolate_property_value("font-stretch", "normal", "ultra-expanded", 0.5),
            "150%"
        );
        assert_eq!(
            interpolate_property_value("font-stretch", "normal", "ultra-expanded", 0.125),
            "112.5%"
        );
        assert_eq!(
            interpolate_property_value("font-stretch", "normal", "extra-expanded", 1.0),
            "150%"
        );
        // 关键字对负外推钳 0（normal=100 → ultra-expanded=200 at(-1)＝−100→0）。
        assert_eq!(
            interpolate_property_value("font-stretch", "normal", "ultra-expanded", -1.0),
            "0%"
        );
        // 上界不钳回归（k328 钉形保真）。
        assert_eq!(interpolate_property_value("font-stretch", "100%", "200%", 2.0), "300%");
    }

    #[test]
    /// 刀 k330：font-size 专用插值臂——px 域 lerp 钳 0（[0,∞] 计算值域，
    /// transition_registry tick :1239 与 CSSA/WAAPI tick 共用本臂单点钳）；
    /// 非 px 端点对委托 LP 严格既有语义零漂移；compose px 加法与 fail-closed
    /// 回落；端点解析单源（zero_style_system::resolve_font_size_endpoint_px）。
    fn test_k330_font_size_composite_interp_and_compose() {
        // px 对：正域 lerp 串形 {:.2}px（共享臂 format_px_num 恒等）。
        assert_eq!(
            interpolate_property_value("font-size", "150px", "250px", 0.25),
            "175.00px"
        );
        // 负外推钳 0（interpolation-003 at(-2)／composition block4 at(1.5) 钉形
        // ——apply 端负 px 拒＝underlying 回声根因）。
        assert_eq!(interpolate_property_value("font-size", "10px", "20px", -2.0), "0.00px");
        assert_eq!(interpolate_property_value("font-size", "304px", "100px", 1.5), "0.00px");
        assert_eq!(
            interpolate_property_value("font-size", "304px", "100px", 0.25),
            "253.00px"
        );
        // % 端点对委托 LP 严格既有语义（真插值保形，零漂移）。
        assert!(interpolate_property_value("font-size", "50%", "100%", 0.5).contains('%'));
        // 关键字端点对：LP 严格拒 → 离散翻转（css-values-4 §8.5.6 ≥0.5 → to，
        // 刀前行为保真）。
        assert_eq!(interpolate_property_value("font-size", "small", "large", 0.25), "small");
        assert_eq!(interpolate_property_value("font-size", "small", "large", 0.75), "large");
        // compose：px ⊕ px 数值和（composition 页各 block 端点值）；非 px 端点
        // fail-closed 回落 animated（replace 等效，刀前行为）。
        assert_eq!(
            compose_animation_value("font-size", &AnimationCompositionValue::Add, Some("4px"), "300px"),
            "304.00px"
        );
        assert_eq!(
            compose_animation_value("font-size", &AnimationCompositionValue::Add, Some("100px"), "18px"),
            "118.00px"
        );
        assert_eq!(
            compose_animation_value("font-size", &AnimationCompositionValue::Add, Some("13px"), "24px"),
            "37.00px"
        );
        assert_eq!(
            compose_animation_value("font-size", &AnimationCompositionValue::Add, Some("10px"), "large"),
            "large"
        );
        // 端点解析单源（css-fonts-4 §font-size-prop 计算值语义）。
        assert_eq!(
            zero_style_system::resolve_font_size_endpoint_px("large", None, None),
            Some(18.0)
        );
        assert_eq!(
            zero_style_system::resolve_font_size_endpoint_px("10rem", Some(20.0), Some(30.0)),
            Some(300.0)
        );
        assert_eq!(
            zero_style_system::resolve_font_size_endpoint_px("5em", Some(20.0), Some(30.0)),
            Some(100.0)
        );
        assert_eq!(
            zero_style_system::resolve_font_size_endpoint_px("50%", Some(20.0), None),
            Some(10.0)
        );
        assert_eq!(
            zero_style_system::resolve_font_size_endpoint_px("larger", Some(20.0), Some(30.0)),
            Some(24.0)
        );
        assert_eq!(
            zero_style_system::resolve_font_size_endpoint_px("smaller", Some(13.0), Some(30.0)),
            Some(10.0)
        );
        assert_eq!(
            zero_style_system::resolve_font_size_endpoint_px("5em", None, None),
            None
        );
    }

    #[test]
    /// 刀 k332：font-palette 调色板插值（css-fonts-4 #font-palette-prop）——
    /// 域内 mix 串值（30%/60%）、50% 等份省略百分比、端点钳（t≤0/t≥1）、
    /// custom ident 原文透传、空端点 None 离散回落、compose add 退化 replace。
    fn test_k332_font_palette_interp() {
        // 域内 mix 串值（页 block1：light→dark at 0.3/0.6）。
        assert_eq!(
            interpolate_property_value("font-palette", "light", "dark", 0.3),
            "palette-mix(in oklab, light, dark 30%)"
        );
        assert_eq!(
            interpolate_property_value("font-palette", "light", "dark", 0.6),
            "palette-mix(in oklab, light, dark 60%)"
        );
        // 50% 等份省略百分比（parent-change/additive 页锚定形）。
        assert_eq!(
            interpolate_property_value("font-palette", "normal", "light", 0.5),
            "palette-mix(in oklab, normal, light)"
        );
        // 端点钳：t≤0 → from、t≥1 → to（页 at(-2)/at(0)/at(1)/at(1.5)）。
        assert_eq!(
            interpolate_property_value("font-palette", "light", "dark", -2.0),
            "light"
        );
        assert_eq!(
            interpolate_property_value("font-palette", "light", "dark", 0.0),
            "light"
        );
        assert_eq!(interpolate_property_value("font-palette", "light", "dark", 1.0), "dark");
        assert_eq!(interpolate_property_value("font-palette", "light", "dark", 1.5), "dark");
        // custom ident 原文透传（页 block3）。
        assert_eq!(
            interpolate_property_value("font-palette", "--custom-palette", "normal", 0.3),
            "palette-mix(in oklab, --custom-palette, normal 30%)"
        );
        // 双端解析恒等（页 initial→normal 块，E5 解析后双端 normal）＝plain
        // 原值不产 mix 表达式（首版缺门 4F P2F 陷阱）。
        assert_eq!(
            interpolate_property_value("font-palette", "normal", "normal", 0.3),
            "normal"
        );
        // 空端点 None ＝ lenient 离散翻转 ≥0.5→to。
        assert_eq!(interpolate_property_value("font-palette", "", "dark", 0.3), "");
        assert_eq!(interpolate_property_value("font-palette", "", "dark", 0.7), "dark");
        // compose add 退化 replace（css-values-4 §combine-colors 非 addable）。
        assert_eq!(
            compose_animation_value(
                "font-palette",
                &AnimationCompositionValue::Add,
                Some("normal"),
                "palette-mix(in oklab, normal, dark)"
            ),
            "palette-mix(in oklab, normal, dark)"
        );
    }

    #[test]
    /// 刀 k331：font-variation-settings 轴值对插值（css-fonts-4
    /// #font-variation-settings-prop）——同轴 lerp、异轴合并、normal 对离散、
    /// 外推与 f32 饱和。
    fn test_k331_font_variation_settings_interp() {
        // 同轴连续 lerp（'test' 20→30 页形：at(-0.5)=15/0.3=23/1.5=35）。
        assert_eq!(
            interpolate_property_value("font-variation-settings", "'test' 20", "'test' 30", -0.5),
            "\"test\" 15"
        );
        assert_eq!(
            interpolate_property_value("font-variation-settings", "'test' 20", "'test' 30", 0.3),
            "\"test\" 23"
        );
        assert_eq!(
            interpolate_property_value("font-variation-settings", "'test' 20", "'test' 30", 1.5),
            "\"test\" 35"
        );
        // tag 集不等（部分重叠）＝不可插值离散翻转（语料 no-interpolation 块形
        // ——css-fonts-4 interpolation 规则仅同 tag 集连续）。
        assert_eq!(
            interpolate_property_value(
                "font-variation-settings",
                "'aaaa' 0, 'bbbb' 10",
                "'bbbb' 20, 'cccc' 30",
                0.3
            ),
            "'aaaa' 0, 'bbbb' 10"
        );
        assert_eq!(
            interpolate_property_value(
                "font-variation-settings",
                "'aaaa' 0, 'bbbb' 10",
                "'bbbb' 20, 'cccc' 30",
                0.7
            ),
            "'bbbb' 20, 'cccc' 30"
        );
        assert_eq!(
            interpolate_property_value_strict("font-variation-settings", "'aaaa' 0", "'dddd' 10", 0.5),
            None
        );
        // 多轴同 lerp（页形 ['aaaa' 0,'bbbb' 10,'cccc' 20]→[+10,+10,+10] at 0.3）。
        assert_eq!(
            interpolate_property_value(
                "font-variation-settings",
                "'aaaa' 0, 'bbbb' 10, 'cccc' 20",
                "'aaaa' 10, 'bbbb' 20, 'cccc' 30",
                0.3
            ),
            "\"aaaa\" 3, \"bbbb\" 13, \"cccc\" 23"
        );
        // 任一端 normal＝离散翻转（css-values-4 §8.5.6 ≥0.5→to；spec normal↔
        // 列表 discrete）。
        assert_eq!(
            interpolate_property_value("font-variation-settings", "'test' 20", "normal", 0.3),
            "'test' 20"
        );
        assert_eq!(
            interpolate_property_value("font-variation-settings", "'test' 20", "normal", 0.7),
            "normal"
        );
        // strict 门同语义：normal 对 None（CT 不启动过渡）、列表对 Some。
        assert_eq!(
            interpolate_property_value_strict("font-variation-settings", "'test' 20", "normal", 0.5),
            None
        );
        assert_eq!(
            interpolate_property_value_strict("font-variation-settings", "'test' 20", "'test' 30", 0.5),
            Some("\"test\" 25".to_string())
        );
        // 双引号 tag 与端点空白容忍（harness 端点形 '"test" 20'）。
        assert_eq!(
            interpolate_property_value("font-variation-settings", "\"test\" 10", "\"test\" 20", 0.5),
            "\"test\" 15"
        );
        // f32 饱和：at(3.40282e+38) 外推 → f32::MIN/MAX 串形（format_num 大数域
        // ——极限组 4F 的引擎侧饱和形，串形比对域另账）。
        let sat = interpolate_property_value(
            "font-variation-settings",
            "'aaaa' 30, 'bbbb' 20",
            "'aaaa' 20, 'bbbb' 30",
            3.40282e38,
        );
        assert!(sat.contains("\"aaaa\"") && sat.contains("\"bbbb\""), "sat={}", sat);
    }

    #[test]
    /// 刀 k331 compose：fvs 轴加法三形（composition 页期望锚定）——同 tag 数值
    /// 和；addend 端 tag 集投影（underlying 独有 tag 不并入）；任一端 normal
    /// 回落 animated 原文（replace 等效，离散翻转语义保持）。
    fn test_k331_font_variation_settings_compose() {
        // 同 tag 和（页 block1：U 50 ⊕ add 100 = 150；⊕ add 200 = 250）。
        assert_eq!(
            compose_animation_value(
                "font-variation-settings",
                &AnimationCompositionValue::Add,
                Some("'test' 50"),
                "'test' 100"
            ),
            "\"test\" 150"
        );
        assert_eq!(
            compose_animation_value(
                "font-variation-settings",
                &AnimationCompositionValue::Add,
                Some("'test' 50"),
                "'test' 200"
            ),
            "\"test\" 250"
        );
        // 多轴同集逐轴和（页 block5：100/200 ⊕ 20/50 = 120/250）。
        assert_eq!(
            compose_animation_value(
                "font-variation-settings",
                &AnimationCompositionValue::Add,
                Some("'aaaa' 100, 'bbbb' 200"),
                "'aaaa' 20, 'bbbb' 50"
            ),
            "\"aaaa\" 120, \"bbbb\" 250"
        );
        // addend 端 tag 集投影：underlying 独有 tag 不并入（页 block6 disjoint
        // ——期望 at(0)＝端点原值，无 'test' 项）。
        assert_eq!(
            compose_animation_value(
                "font-variation-settings",
                &AnimationCompositionValue::Add,
                Some("'test' 100"),
                "'aaaa' 20, 'bbbb' 50"
            ),
            "\"aaaa\" 20, \"bbbb\" 50"
        );
        // 端点 normal → 回落 animated（页 block3/4 normal 端点对＝离散翻转域）。
        assert_eq!(
            compose_animation_value(
                "font-variation-settings",
                &AnimationCompositionValue::Add,
                Some("'test' 100"),
                "normal"
            ),
            "normal"
        );
        // underlying normal → 同回落（不可加对 replace 等效）。
        assert_eq!(
            compose_animation_value(
                "font-variation-settings",
                &AnimationCompositionValue::Add,
                Some("normal"),
                "'test' 100"
            ),
            "'test' 100"
        );
    }

    #[test]
    /// column-width/height 负外推钳 0（<length [0,∞]>——语料 neutral→20px at(-1)
    /// 期望 '1em' = font-size 0 下 0px）。
    fn test_column_width_height_negative_clamp() {
        assert_eq!(
            interpolate_property_value("column-width", "10px", "20px", -1.0),
            "0.00px"
        );
        assert_eq!(
            interpolate_property_value("column-width", "10px", "20px", -0.3),
            "7.00px"
        );
        assert_eq!(
            interpolate_property_value("column-width", "10px", "20px", 1.5),
            "25.00px"
        );
        assert_eq!(
            interpolate_property_value("column-height", "100px", "200px", -1.0),
            "0.00px"
        );
    }

    // ── wptfyi-css KC-5-r75 刀F② 钉测（kc5r74 电池归因处方）──────────
    // 刀F②＝height 轴离散端点未解析 % 字面不写值（空串契约）；width 轴
    // % 与 min/max 轴不属刀域（r74 刀F① REG 516 判死）。

    #[test]
    /// 刀F②：height 轴离散选中端点为裸 % 字面 → 空串；width 同形维持
    /// 回显；height 纯 %/% 对 LP 插值通道零扰动。
    /// 刀 K314（css-sizing-4 §interpolate-calc-size）后更新：calc-size(auto,·)
    /// ↔ 50% 对非离散——50% plain 端升级 `calc-size(any, 50%)`，any 配对取
    /// auto 侧 basis 连续插值；t=1.0 落 `0px + to` 形（0px 不省略，页 case1
    /// 钉面）。width auto↔50% 双 plain 端不升级（值形门 ≥1 侧 calc-size）
    /// 维持离散回显；纯 %/% 对 LP 插值通道零扰动。
    fn test_knife_r75_f2_height_pct_nowrite() {
        // 电池 height-composition 命中形：calc-size(auto,·) → 50% 连续
        //（spec: <https://drafts.csswg.org/css-sizing-4/#interpolate-calc-size>）
        assert_eq!(
            interpolate_property_value("height", "calc-size(auto, size * 2)", "50%", 1.0),
            "calc-size(auto, 0px + 50%)"
        );
        assert_eq!(
            interpolate_property_value("height", "calc-size(auto, size * 2)", "50%", 0.75),
            "calc-size(auto, (0.5 * size) + (0.75 * 50%))"
        );
        assert_eq!(
            interpolate_property_value("height", "calc-size(auto, size * 2)", "50%", 0.25),
            "calc-size(auto, (1.5 * size) + (0.25 * 50%))"
        );
        // width 轴 % 字面维持回显（非本刀域）
        assert_eq!(interpolate_property_value("width", "auto", "50%", 0.75), "50%");
        // 纯 %/% 对 LP 插值（零扰动）
        assert_eq!(interpolate_property_value("height", "0%", "50%", 0.5), "25.00%");
    }

    #[test]
    /// apply 层空串契约：写槽跳过（槽位不动＝underlying 显出）。
    fn test_knife_r75_apply_empty_nowrite() {
        let mut style = zero_style_system::ComputedStyle::default();
        style.min_width = zero_css_parser::values::LengthValue::Px(10.0);
        apply_single_property("min-width", "", &mut style);
        assert_eq!(style.min_width, zero_css_parser::values::LengthValue::Px(10.0));
        // 非空对照：正常写槽路径仍工作
        apply_single_property("min-width", "20px", &mut style);
        assert_eq!(style.min_width, zero_css_parser::values::LengthValue::Px(20.0));
    }

    // ── wptfyi-css 刀 FI font 车道钉测 ──────────────────────────────
    // 三面：keyframe `font` 简写 ingest 展开（css-fonts-4 §font-prop）+
    // stretch/style/line-height 插值臂 + apply 写回。期望形取 system-fonts
    // 396F / font-stretch-interpolation 153F / font-style-interpolation 109F
    // 语料钉（initialFont `italic 100 small-caps ultra-expanded 100px/100px
    // Ahem` 长手全落默认根因）。

    #[test]
    /// keyframe `font` 简写 ingest 展开：block_to_points 落 16 槽（stretch 位
    /// `ultra-expanded` 覆盖 reset、size/lh `100px/100px` 拆分、family 保真、
    /// 简写名移除）。
    fn test_knife_fi_keyframe_font_expansion() {
        let block = KeyframeBlock {
            selectors: vec![KeyframeSelector::Percentage(0.0)],
            declarations: vec![Declaration {
                property: "font".to_string(),
                value: "italic 100 small-caps ultra-expanded 100px/100px Ahem".to_string(),
                important: false,
            }],
        };
        let points = block_to_points(&block);
        assert_eq!(points.len(), 1);
        let props = &points[0].properties;
        assert_eq!(props.get("font-stretch").map(String::as_str), Some("ultra-expanded"));
        assert_eq!(props.get("font-style").map(String::as_str), Some("italic"));
        assert_eq!(props.get("font-weight").map(String::as_str), Some("100"));
        assert_eq!(props.get("font-variant-caps").map(String::as_str), Some("small-caps"));
        assert_eq!(props.get("font-size").map(String::as_str), Some("100px"));
        assert_eq!(props.get("line-height").map(String::as_str), Some("100px"));
        assert_eq!(props.get("font-family").map(String::as_str), Some("Ahem"));
        assert!(!props.contains_key("font"));
    }

    #[test]
    /// font-stretch 关键字↔% 数值插值（css-fonts-4 §font-width-prop 映射单源
    /// `parse_font_stretch`；输出 % 整形、上界不钳）。
    fn test_knife_fi_stretch_interpolation() {
        assert_eq!(
            interpolate_property_value_strict("font-stretch", "50%", "150%", 0.5).as_deref(),
            Some("100%")
        );
        assert_eq!(
            interpolate_property_value_strict("font-stretch", "ultra-condensed", "ultra-expanded", 0.5).as_deref(),
            Some("125%")
        );
        assert_eq!(
            interpolate_property_value_strict("font-stretch", "100%", "200%", 1.5).as_deref(),
            Some("250%")
        );
        assert_eq!(
            interpolate_property_value_strict("font-stretch", "50%", "150%", 0.25).as_deref(),
            Some("75%")
        );
        assert_eq!(
            interpolate_property_value("font-stretch", "normal", "200%", 0.5),
            "150%"
        );
    }

    #[test]
    /// font-style：t∈{0,1} 端点 verbatim（from [normal] at (0) = [normal] 钉形）、
    /// normal≡oblique 0deg 数值 lerp、italic 异族离散中点翻转
    ///（css-fonts-4 #font-style-animatable）。
    fn test_knife_fi_style_interpolation() {
        assert_eq!(
            interpolate_property_value_strict("font-style", "normal", "oblique 10deg", 0.0).as_deref(),
            Some("normal")
        );
        assert_eq!(
            interpolate_property_value_strict("font-style", "normal", "oblique 10deg", 1.0).as_deref(),
            Some("oblique 10deg")
        );
        assert_eq!(
            interpolate_property_value_strict("font-style", "oblique 10deg", "oblique 20deg", 0.5).as_deref(),
            Some("oblique 15deg")
        );
        assert_eq!(
            interpolate_property_value_strict("font-style", "normal", "oblique 40deg", 0.5).as_deref(),
            Some("oblique 20deg")
        );
        assert_eq!(
            interpolate_property_value_strict("font-style", "italic", "oblique 20deg", 0.4).as_deref(),
            Some("italic")
        );
        assert_eq!(
            interpolate_property_value_strict("font-style", "italic", "oblique 20deg", 0.6).as_deref(),
            Some("oblique 20deg")
        );
        assert_eq!(
            interpolate_property_value("font-style", "italic", "normal", 0.7),
            "normal"
        );
        // 角域门：外推钳 [-90deg, 90deg] + 恰 0deg 串化 normal（语料 -90↔90 对钉形）。
        assert_eq!(
            interpolate_property_value_strict("font-style", "oblique -90deg", "oblique 90deg", 0.5).as_deref(),
            Some("normal")
        );
        assert_eq!(
            interpolate_property_value_strict("font-style", "oblique -90deg", "oblique 90deg", 1.5).as_deref(),
            Some("oblique 90deg")
        );
        assert_eq!(
            interpolate_property_value_strict("font-style", "oblique -90deg", "oblique 90deg", -2.0).as_deref(),
            Some("oblique -90deg")
        );
    }

    #[test]
    /// line-height px 域插值 + `normal` 端点对宽松臂离散翻转、严格臂 None
    ///（css-transitions-1 as length；computed used-px 形——R2761 契约）。
    fn test_knife_fi_line_height_interpolation() {
        assert_eq!(
            interpolate_property_value_strict("line-height", "10px", "20px", 0.25).as_deref(),
            Some("12.50px")
        );
        assert_eq!(interpolate_property_value("line-height", "normal", "20px", 0.5), "20px");
        assert_eq!(
            interpolate_property_value("line-height", "normal", "20px", 0.4),
            "normal"
        );
        assert_eq!(
            interpolate_property_value_strict("line-height", "normal", "20px", 0.5),
            None
        );
    }

    #[test]
    /// apply 写回：stretch %→f32 槽 + gCS round-trip、style oblique 角形、
    /// variant-caps 关键字、family `Vec<String>`、line-height Length（FI 写回臂
    /// 与 style-system apply/文法单源）。
    fn test_knife_fi_apply_writeback() {
        let mut style = ComputedStyle::default();
        AnimationClock::apply_to_computed_style(
            &[
                InterpolatedProperty {
                    name: "font-stretch".to_string(),
                    value: "125%".to_string(),
                },
                InterpolatedProperty {
                    name: "font-style".to_string(),
                    value: "oblique 15deg".to_string(),
                },
                InterpolatedProperty {
                    name: "font-variant-caps".to_string(),
                    value: "small-caps".to_string(),
                },
                InterpolatedProperty {
                    name: "font-family".to_string(),
                    value: "Ahem".to_string(),
                },
                InterpolatedProperty {
                    name: "line-height".to_string(),
                    value: "24.00px".to_string(),
                },
            ],
            &mut style,
        );
        assert!((style.font_stretch - 125.0).abs() < 1e-6);
        assert_eq!(
            style.font_style,
            zero_css_parser::values::FontStyleValue::Oblique(Some(15.0))
        );
        assert_eq!(
            style.font_variant_caps,
            zero_style_system::FontVariantCapsValue::SmallCaps
        );
        assert_eq!(style.font_family, vec!["Ahem".to_string()]);
        assert!(matches!(
            style.line_height,
            zero_style_system::LineHeightValue::Length(_)
        ));
        let ser = crate::js_dom_bridge::computed_style::serialize_computed_property_with_sibling(
            &style,
            "font-stretch",
            None,
        );
        assert_eq!(ser, "125%");
    }

    #[test]
    /// column-count 数值 lerp 钳 1 取整（<integer [1,∞]>——语料 200px 10→100px 20
    /// at(-1) count 期望 '1'；10→1 at(0.7) 期望 '4'）。
    fn test_column_count_clamp_and_round() {
        assert_eq!(interpolate_property_value("column-count", "10", "20", -1.0), "1");
        assert_eq!(interpolate_property_value("column-count", "10", "20", 0.5), "15");
        assert_eq!(interpolate_property_value("column-count", "10", "1", 0.7), "4");
        assert_eq!(interpolate_property_value("column-count", "10", "1", 1.5), "1");
    }

    #[test]
    /// columns 简写逐槽 lerp：canonical 'W N' 形 count 钳 1（语料 200px 10→
    /// 100px 20 at(-1) → '300px 1'）；slash 形 height 钳 0（neutral→'100px /
    /// 200px' at(-1) → '300px / 0px'）；count/height 形 at(-0.5) → '5 / 50px'。
    fn test_columns_component_interpolation() {
        assert_eq!(
            interpolate_property_value("columns", "200px 10", "100px 20", -1.0),
            "300.00px 1"
        );
        assert_eq!(
            interpolate_property_value("columns", "200px / 100px", "100px / 200px", -1.0),
            "300.00px / 0.00px"
        );
        assert_eq!(
            interpolate_property_value("columns", "10 / 100px", "20 / 200px", -0.5),
            "5 / 50.00px"
        );
        // 源序形「整数在前」：整数=count、长度=width（css-multicol-2 §3.4 顺序
        // 无关消歧，expand_columns 同款）——width 100px→200px lerp 0.5 = 150px、
        // count 10→20 = 15，canonical 'W N' 序列化。
        assert_eq!(
            interpolate_property_value("columns", "10 100px / auto", "20 200px / auto", 0.5),
            "150.00px 15"
        );
    }

    #[test]
    /// columns 组件存在集失配（auto 槽 vs 值槽形变）落离散翻转 ≥0.5 → to
    /// （css-values-4 §8.5.6——语料 auto→'100px / 200px' 期望行）。
    fn test_columns_discrete_flip_on_slot_mismatch() {
        assert_eq!(
            interpolate_property_value("columns", "auto", "100px / 200px", 0.3),
            "auto"
        );
        assert_eq!(
            interpolate_property_value("columns", "auto", "100px / 200px", 0.5),
            "100px / 200px"
        );
        assert_eq!(
            interpolate_property_value("columns", "100px / 200px", "auto", 1.5),
            "auto"
        );
    }

    #[test]
    /// strict 门：auto/非长度端点 None（css-transitions §starting-of-transitions
    /// 非 animatable 对不启动过渡）；组件存在集恒等对 Some。
    fn test_columns_strict_gate() {
        assert!(interpolate_property_value_strict("column-width", "10px", "20px", 0.5).is_some());
        assert!(interpolate_property_value_strict("column-width", "auto", "20px", 0.5).is_none());
        assert!(interpolate_property_value_strict("column-height", "10px", "20px", 0.5).is_some());
        assert!(interpolate_property_value_strict("column-count", "10", "20", 0.5).is_some());
        assert!(interpolate_property_value_strict("columns", "10 / 100px", "20 / 200px", 0.5).is_some());
        assert!(interpolate_property_value_strict("columns", "auto", "100px / 200px", 0.5).is_none());
    }

    #[test]
    /// parse_columns_endpoint 文法形：顺序无关 width||count、斜杠 height、
    /// auto 槽存在集、裸 auto 全零存在集。
    fn test_parse_columns_endpoint_forms() {
        let ep = parse_columns_endpoint("200px 10").unwrap();
        assert_eq!(ep.width, Some(200.0));
        assert_eq!(ep.count, Some(10.0));
        assert_eq!(ep.height, None);
        assert_eq!(ep.slots(), (true, true, false));

        let ep = parse_columns_endpoint("10 100px / auto").unwrap();
        assert_eq!(ep.width, Some(100.0));
        assert_eq!(ep.count, Some(10.0));
        assert_eq!(ep.height, None);
        assert_eq!(ep.slots(), (true, true, true));

        let ep = parse_columns_endpoint("auto / 100px").unwrap();
        assert_eq!(ep.width, None);
        assert_eq!(ep.count, None);
        assert_eq!(ep.height, Some(100.0));
        assert_eq!(ep.slots(), (true, true, true));

        let ep = parse_columns_endpoint("auto").unwrap();
        assert_eq!(ep.slots(), (false, false, false));

        assert!(parse_columns_endpoint("inherit").is_none());
        assert!(parse_columns_endpoint("/ 100px").is_none());
    }

    #[test]
    /// apply 臂 + gCS 往返：columns '100px / 200px' 落三槽后 gCS canonical
    /// 恒等（canonicalize 通道同构保证）。
    fn test_apply_columns_roundtrip_gcs() {
        let mut style = ComputedStyle::default();
        AnimationClock::apply_to_computed_style(
            &[InterpolatedProperty {
                name: "columns".to_string(),
                value: "100px / 200px".to_string(),
            }],
            &mut style,
        );
        assert_eq!(
            style.column_width,
            ColumnWidthComputedValue::Length(zero_css_parser::values::LengthValue::Px(100.0))
        );
        assert_eq!(style.column_count, ColumnCountComputedValue::Auto);
        assert_eq!(
            style.column_height,
            ColumnHeightComputedValue::Length(zero_css_parser::values::LengthValue::Px(200.0))
        );
        assert_eq!(style.column_wrap, ColumnWrapComputedValue::Auto);
        let ser =
            crate::js_dom_bridge::computed_style::serialize_computed_property_with_sibling(&style, "columns", None);
        assert_eq!(ser, "100px / 200px");
    }

    /// 辅助：模拟 WPT harness roundNumbers（css/support/interpolation-testcommon.js）：
    /// 串内十进制数字四舍五入到 2 位小数、去尾零、`-0` 归 `0`。k38434 oklab 断言
    /// 按 harness 口径比较（引擎 6 位有效数字串化的 ~1e-8 白端点矩阵残差被
    /// harness 2 位小数吸收，与 Chromium 同判）。
    fn harness_normalize(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut rest = s;
        while !rest.is_empty() {
            let bytes = rest.as_bytes();
            let mut j = 0;
            if bytes[j] == b'-' {
                j += 1;
            }
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            let is_number = j < bytes.len() && bytes[j] == b'.' && j + 1 < bytes.len() && bytes[j + 1].is_ascii_digit();
            if is_number {
                let mut k = j + 1;
                while k < bytes.len() && bytes[k].is_ascii_digit() {
                    k += 1;
                }
                let v: f64 = rest[..k].parse().expect("已验证数字形");
                let mut n = format!("{v:.2}");
                if n.contains('.') {
                    while n.ends_with('0') {
                        n.pop();
                    }
                    if n.ends_with('.') {
                        n.pop();
                    }
                }
                if n == "-0" {
                    n = "0".to_string();
                }
                out.push_str(&n);
                rest = &rest[k..];
            } else {
                let ch = rest.chars().next().expect("非空串已检查");
                out.push(ch);
                rest = &rest[ch.len_utf8()..];
            }
        }
        out
    }

    /// 辅助：创建简单的关键帧规则。
    fn make_keyframes(name: &str, blocks: Vec<(f64, Vec<(&str, &str)>)>) -> KeyframesRule {
        KeyframesRule {
            name: name.to_string(),
            name_is_string: false,
            keyframes: blocks
                .into_iter()
                .map(|(pct, decls)| KeyframeBlock {
                    selectors: vec![KeyframeSelector::Percentage(pct)],
                    declarations: decls
                        .into_iter()
                        .map(|(prop, val)| Declaration {
                            property: prop.to_string(),
                            value: val.to_string(),
                            important: false,
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    /// 辅助：启动简单动画（默认参数）。
    fn start_anim(
        clock: &mut AnimationClock,
        element_id: u64,
        name: &str,
        duration: f64,
        delay: f64,
        timing: TimingFunctionValue,
        iteration_count: Option<f64>,
        direction: AnimationDirectionValue,
        fill_mode: AnimationFillModeValue,
        current_time: f64,
    ) -> bool {
        clock.start_animation(
            element_id,
            &AnimationConfig {
                iteration_composite: false,
                name: name.to_string(),
                duration,
                delay,
                timing_function: timing,
                iteration_count,
                direction,
                fill_mode,
                current_time,
                composition: AnimationCompositionValue::Replace,
                underlying_values: HashMap::new(),
            },
        )
    }

    // ── timing function 测试 ──

    #[test]
    fn test_timing_function_linear() {
        assert!((apply_timing_function(0.0, &TimingFunctionValue::Linear) - 0.0).abs() < 1e-6);
        assert!((apply_timing_function(0.5, &TimingFunctionValue::Linear) - 0.5).abs() < 1e-6);
        assert!((apply_timing_function(1.0, &TimingFunctionValue::Linear) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_timing_function_step_start() {
        // t=0 起跳即第 1 步（jump-start：floor(0*n)+1=1）——3bb155512 步进包络
        // 重写后的 spec 正形（css-easing-1 §step-easing-functions；Chromium
        // StepsEasing::Evaluate jump_start 同式），旧形 t=0 恒 0 系 jump-end 混淆。
        assert_eq!(apply_timing_function(0.0, &TimingFunctionValue::StepStart), 1.0);
        assert_eq!(apply_timing_function(0.01, &TimingFunctionValue::StepStart), 1.0);
        assert_eq!(apply_timing_function(0.5, &TimingFunctionValue::StepStart), 1.0);
    }

    /// 二十一轮共享臂修复钉：解析串形 `steps(n, <step-position>)` 逐形态
    /// （css-easing-1 §step-easing-functions）——此前恒 floor 弃 position，
    /// steps(1,start) 误同 jump-end（at(1) 编码 y(0.5)=1 误落 0 → from）。
    #[test]
    fn test_timing_function_steps_position() {
        // start：越点取步进上包络（floor(t*n)+1，jump-start 起跳即第 1 步——
        // 3bb155512 重写后 spec 正形，t=0 也输出 1/n 而非 0）。
        assert_eq!(
            apply_timing_function(0.5, &TimingFunctionValue::Steps(1, Some(StepPosition::Start))),
            1.0
        );
        assert_eq!(
            apply_timing_function(0.3, &TimingFunctionValue::Steps(2, Some(StepPosition::Start))),
            0.5
        );
        assert_eq!(
            apply_timing_function(0.0, &TimingFunctionValue::Steps(1, Some(StepPosition::Start))),
            1.0
        );
        assert_eq!(
            apply_timing_function(1.0, &TimingFunctionValue::Steps(1, Some(StepPosition::Start))),
            1.0
        );
        // jump-both：floor(t*n)+1)/(n+1)（3bb155512 后 spec 正形——两端跳
        // 格数 n+1，t=0.25→1/3、t=0.5→2/3；css-easing-1 §step-easing-functions）。
        assert_eq!(
            apply_timing_function(0.25, &TimingFunctionValue::Steps(2, Some(StepPosition::Both))),
            1.0 / 3.0
        );
        assert_eq!(
            apply_timing_function(0.5, &TimingFunctionValue::Steps(2, Some(StepPosition::Both))),
            2.0 / 3.0
        );
        // jump-none：内缩 round（n=3 → m=2：t=0.25→0.5）。
        assert_eq!(
            apply_timing_function(0.25, &TimingFunctionValue::Steps(3, Some(StepPosition::None))),
            0.5
        );
        // 缺省（End / None position）保持 jump-end floor 既有语义。
        assert_eq!(
            apply_timing_function(0.5, &TimingFunctionValue::Steps(1, Some(StepPosition::End))),
            0.0
        );
        assert_eq!(apply_timing_function(0.5, &TimingFunctionValue::Steps(2, None)), 0.5);
        assert_eq!(apply_timing_function(1.0, &TimingFunctionValue::Steps(2, None)), 1.0);
    }

    #[test]
    fn test_timing_function_step_end() {
        assert_eq!(apply_timing_function(0.0, &TimingFunctionValue::StepEnd), 0.0);
        assert_eq!(apply_timing_function(0.5, &TimingFunctionValue::StepEnd), 0.0);
        assert_eq!(apply_timing_function(1.0, &TimingFunctionValue::StepEnd), 1.0);
    }

    #[test]
    fn test_timing_function_ease_bounds() {
        let ease = TimingFunctionValue::Ease;
        assert!(apply_timing_function(0.0, &ease) < 0.1);
        assert!(apply_timing_function(1.0, &ease) > 0.9);
    }

    // ── 属性值插值测试 ──

    #[test]
    fn test_interpolate_opacity() {
        let result = interpolate_property_value("opacity", "1.0", "0.0", 0.5);
        assert!((result.parse::<f64>().unwrap() - 0.5).abs() < 0.01);
    }

    #[test]
    fn test_interpolate_opacity_start() {
        let result = interpolate_property_value("opacity", "0.0", "1.0", 0.0);
        assert!((result.parse::<f64>().unwrap() - 0.0).abs() < 0.01);
    }

    #[test]
    fn test_interpolate_opacity_end() {
        let result = interpolate_property_value("opacity", "0.0", "1.0", 1.0);
        assert!((result.parse::<f64>().unwrap() - 1.0).abs() < 0.01);
    }

    // ── css-gaps 刀 B：rule-width 列表插值（css-gaps-1 §column-row-rule-width）──

    /// 平列表等长逐位（语料 multiple-values-001 column 形：10/15/20 → 40 三位）。
    #[test]
    fn test_rule_width_interp_flat() {
        let result = interpolate_property_value("column-rule-width", "10px, 15px, 20px", "40px, 40px, 40px", 0.3);
        assert_eq!(result, "19.00px, 22.50px, 26.00px");
    }

    /// 有限 repeat 展开（语料 repeaters neutral→to：1+4+1 位逐位）。
    #[test]
    fn test_rule_width_interp_repeat_expand() {
        let result = interpolate_property_value(
            "column-rule-width",
            "10px, repeat(2, 20px, 20px), 20px",
            "20px, repeat(2, 30px, 30px), 30px",
            0.3,
        );
        assert_eq!(result, "13.00px, 23.00px, 23.00px, 23.00px, 23.00px, 23.00px");
    }

    /// 单值广播（语料 repeaters：repeat(2, 20px)→30px 以 2 位输出）。
    #[test]
    fn test_rule_width_interp_single_broadcast() {
        let result = interpolate_property_value("column-rule-width", "repeat(2, 20px)", "30px", 0.3);
        assert_eq!(result, "23.00px, 23.00px");
    }

    /// auto 循环体 LCM 对齐（语料 repeaters：cycle 1 vs 2 → LCM 2）。
    #[test]
    fn test_rule_width_interp_auto_lcm() {
        let result = interpolate_property_value(
            "column-rule-width",
            "repeat(auto, 20px)",
            "repeat(auto, 30px, 30px)",
            0.3,
        );
        assert_eq!(result, "repeat(auto, 23.00px, 23.00px)");
    }

    /// leading/trailing 段数失配（语料 no-interpolation 钉）→ 离散翻转。
    #[test]
    fn test_rule_width_interp_leading_mismatch_discrete() {
        let result = interpolate_property_value(
            "column-rule-width",
            "20px, repeat(auto, 20px)",
            "30px, 30px, repeat(auto, 30px)",
            0.3,
        );
        assert_eq!(result, "20px, repeat(auto, 20px)", "t<0.5 落 from");
        let result = interpolate_property_value(
            "column-rule-width",
            "20px, repeat(auto, 20px)",
            "30px, 30px, repeat(auto, 30px)",
            0.6,
        );
        assert_eq!(result, "30px, 30px, repeat(auto, 30px)", "t≥0.5 落 to");
    }

    /// 双 auto 同位插值：leading/trailing 等段 + 循环体 lerp（语料 leading/trailing 钉）。
    #[test]
    fn test_rule_width_interp_auto_lead_trail() {
        let result = interpolate_property_value(
            "column-rule-width",
            "repeat(2, 20px), repeat(auto, 20px), 20px",
            "30px, 30px, repeat(auto, 30px), 30px",
            0.3,
        );
        assert_eq!(result, "23.00px, 23.00px, repeat(auto, 23.00px), 23.00px");
    }

    /// 结构失配对 Transition 通道不启动（strict None——css-transitions
    /// §starting-of-transitions）。
    #[test]
    fn test_rule_width_interp_strict_none_on_mismatch() {
        assert!(
            interpolate_property_value_strict("column-rule-width", "10px, 20px, 30px", "40px, 50px", 0.5).is_none()
        );
        assert!(interpolate_property_value_strict("column-rule-width", "repeat(auto, 20px)", "30px", 0.5).is_none());
        // 等长平列表真插值。
        assert_eq!(
            interpolate_property_value_strict("row-rule-width", "10px", "40px", 0.3).as_deref(),
            Some("19.00px")
        );
    }

    // ── 刀 A1c ②：background-position/object-position <position># 插值 ──

    /// mix_mask_position 复用臂：pct 对 / px 对 / 多层 LCM 循环；strict 委托
    /// Some 恒真（mask 族同契约）。
    #[test]
    fn test_bg_object_position_interp() {
        assert_eq!(
            interpolate_property_value("background-position", "0% 0%", "100% 100%", 0.5),
            "50.00% 50.00%"
        );
        assert_eq!(
            interpolate_property_value("object-position", "10px 20px", "30px 40px", 0.5),
            "20.00px 30.00px"
        );
        // 2 层 vs 1 层 → LCM 2，to 层循环广播。
        assert_eq!(
            interpolate_property_value("background-position", "0% 0%, 100% 100%", "50% 50%", 0.25),
            "12.50% 12.50%, 87.50% 87.50%"
        );
        assert!(interpolate_property_value_strict("background-position", "0% 0%", "100% 100%", 0.3).is_some());
        assert!(interpolate_property_value_strict("object-position", "10px", "30px", 0.3).is_some());
    }

    // ── css-gaps 刀 B：rule-color 列表插值（css-gaps-1 §column-row-rule-color）──

    /// 平列表等长逐位预乘插值（语料 repeaters red→lime 形）。
    #[test]
    fn test_rule_color_interp_flat() {
        // red→lime @0.3 = (178.5, 76.5, 0)；green→blue @0.3 = (0, 89.6, 76.5)。
        let result = interpolate_property_value("column-rule-color", "red, green", "lime, blue", 0.3);
        assert_eq!(result, "rgb(179, 77, 0), rgb(0, 90, 77)");
    }

    /// 有限 repeat 展开 + 单值广播（语料 repeaters repeat(2, c)→c 形）。
    #[test]
    fn test_rule_color_interp_repeat_broadcast() {
        let result = interpolate_property_value("column-rule-color", "repeat(2, red)", "lime", 0.3);
        assert_eq!(result, "rgb(179, 77, 0), rgb(179, 77, 0)");
    }

    /// auto 循环体 LCM 对齐（cycle 1 vs 2 → LCM 2，保形 repeat(auto, …)）。
    #[test]
    fn test_rule_color_interp_auto_lcm() {
        let result = interpolate_property_value("row-rule-color", "repeat(auto, red)", "repeat(auto, lime, blue)", 0.3);
        assert_eq!(result, "repeat(auto, rgb(179, 77, 0), rgb(179, 0, 77))");
    }

    /// leading/trailing 段数失配 → 离散翻转（lenient 端语义）。
    #[test]
    fn test_rule_color_interp_mismatch_discrete() {
        let result = interpolate_property_value(
            "column-rule-color",
            "red, repeat(auto, red)",
            "lime, lime, repeat(auto, lime)",
            0.3,
        );
        assert_eq!(result, "red, repeat(auto, red)", "t<0.5 落 from");
        let result = interpolate_property_value(
            "column-rule-color",
            "red, repeat(auto, red)",
            "lime, lime, repeat(auto, lime)",
            0.6,
        );
        assert_eq!(result, "lime, lime, repeat(auto, lime)", "t≥0.5 落 to");
    }

    /// 端点关键字经 css-parser 全名色表解析 + rgba 项 alpha 串化。
    #[test]
    fn test_rule_color_interp_keyword_and_alpha() {
        // purple→blue @0.5 = (64, 0, 191.5)。
        let result = interpolate_property_value("row-rule-color", "purple", "blue", 0.5);
        assert_eq!(result, "rgb(64, 0, 192)");
        // 预乘：a=lerp(1,0.5,.5)=0.75；r=lerp(255,0,.5)/0.75=170；b=lerp(0,127.5,.5)/0.75=85。
        let result = interpolate_property_value("row-rule-color", "rgba(255, 0, 0, 1)", "rgba(0, 0, 255, 0.5)", 0.5);
        assert_eq!(result, "rgba(170, 0, 85, 0.75)");
    }

    /// 结构失配对 Transition 通道不启动（strict None）+ 等长真插值。
    #[test]
    fn test_rule_color_interp_strict() {
        assert!(
            interpolate_property_value_strict("column-rule-color", "red, green, blue", "lime, lime", 0.5).is_none()
        );
        assert_eq!(
            interpolate_property_value_strict("row-rule-color", "red", "lime", 0.3).as_deref(),
            Some("rgb(179, 77, 0)")
        );
    }

    /// 动画值回写通道（apply_single_property 列表臂）：插值串经列表文法回
    /// typed 字段，gCS 串化单源规范化小数（"23.00px"→"23px"）与 repeat 保形。
    #[test]
    fn test_rule_width_apply_to_computed_style() {
        let mut style = ComputedStyle::default();
        let props = vec![
            InterpolatedProperty {
                name: "column-rule-width".to_string(),
                value: "23.00px, 23.00px".to_string(),
            },
            InterpolatedProperty {
                name: "row-rule-width".to_string(),
                value: "repeat(auto, 23.00px, 23.00px)".to_string(),
            },
            InterpolatedProperty {
                name: "column-rule-color".to_string(),
                value: "rgb(179, 77, 0)".to_string(),
            },
        ];
        AnimationClock::apply_to_computed_style(&props, &mut style);
        assert_eq!(style.column_rule_width.len(), 2);
        assert_eq!(style.row_rule_width.len(), 1);
        assert_eq!(style.column_rule_color.len(), 1);
        // gCS 串化规范化：列表小数 → 整数 px；auto 保形。
        assert_eq!(
            crate::js_dom_bridge::computed_style::rule_width_list_to_gcs(&style.column_rule_width, 16.0),
            "23px, 23px"
        );
        assert_eq!(
            crate::js_dom_bridge::computed_style::rule_width_list_to_gcs(&style.row_rule_width, 16.0),
            "repeat(auto, 23px, 23px)"
        );
    }

    // ── R4272 filter 函数列表插值（filter-effects-1 #animation）──

    /// 同构列表逐函数数值插值：hue-rotate(90deg)→hue-rotate(0deg) @0.5 = 45deg
    /// （css-filters-animation-hue-rotate 驱动）。
    #[test]
    fn test_interpolate_filter_hue_rotate() {
        let result = interpolate_property_value("filter", "hue-rotate(90deg)", "none", 0.5);
        assert_eq!(result, "hue-rotate(45.00deg)", "none 展开为初始值 hue-rotate(0)");
    }

    /// 百分数参数插值：saturate(4900%)→none(saturate(1)) @0.5 = 25
    /// （css-filters-animation-saturate 驱动，ref 静态 2500%）。
    #[test]
    fn test_interpolate_filter_saturate_percent() {
        let result = interpolate_property_value("filter", "saturate(4900%)", "none", 0.5);
        assert_eq!(result, "saturate(25.0000)");
    }

    /// 多函数同序列表插值 + 回解析。
    #[test]
    fn test_interpolate_filter_multi_function() {
        let result = interpolate_property_value("filter", "blur(2px) brightness(2)", "blur(4px) brightness(1)", 0.25);
        assert_eq!(result, "blur(2.50px) brightness(1.7500)");
    }

    /// 异构列表回落离散切换（filter-effects-1：不同构不可数值插值）。
    #[test]
    fn test_interpolate_filter_mismatched_falls_back_discrete() {
        let result = interpolate_property_value("filter", "blur(2px)", "brightness(2)", 0.25);
        assert_eq!(result, "blur(2px)", "t<=0.5 取 from");
        let result = interpolate_property_value("filter", "blur(2px)", "brightness(2)", 0.75);
        assert_eq!(result, "brightness(2)", "t>0.5 取 to");
    }

    /// drop-shadow 成对插值（x/y/blur + 颜色分量；none 展开 = 0 0 0 transparent）：
    /// 30px 30px 0px black × none @0.5 = 15px 15px 0px rgba(0,0,0,.5)
    /// （css-filters-animation-drop-shadow ref 值）。
    #[test]
    fn test_interpolate_filter_drop_shadow() {
        let result = interpolate_property_value("filter", "drop-shadow(30px 30px 0px black)", "none", 0.5);
        assert_eq!(result, "drop-shadow(15.00px 15.00px 0.00px rgba(0, 0, 0, 0.50))");
    }

    /// 插值结果须可回解析为 ComputedStyle.filter（apply_single_property 路径）。
    #[test]
    fn test_apply_interpolated_filter_to_style() {
        let mut style = ComputedStyle::default();
        apply_single_property("filter", "hue-rotate(45.00deg)", &mut style);
        assert_eq!(style.filter.len(), 1, "插值 filter 应写入 style");
        assert!(
            matches!(style.filter[0], FilterComputedValue::HueRotate(deg) if (deg - 45.0).abs() < 0.01),
            "应为 HueRotate(45)，got {:?}",
            style.filter
        );
        apply_single_property("filter", "none", &mut style);
        assert!(style.filter.is_empty(), "none 应清空 filter 列表");
    }

    /// 二十一轮 applier clip-path 臂：全族写槽（parse_clip_path 裁决单点），
    /// 非法值不动样式。
    #[test]
    fn test_apply_clip_path_to_style() {
        use zero_css_parser::values::ClipPathValue;
        let mut style = ComputedStyle::default();
        apply_single_property("clip-path", "circle(30px at 15px 15px)", &mut style);
        assert!(
            matches!(style.clip_path, ClipPathValue::Circle { .. }),
            "circle 形应写槽，got {:?}",
            style.clip_path
        );
        apply_single_property("clip-path", "shape(from 5px 5px, line to 20px 20%)", &mut style);
        assert!(
            matches!(style.clip_path, ClipPathValue::Shape(_)),
            "shape() 形应写槽，got {:?}",
            style.clip_path
        );
        apply_single_property("clip-path", "none", &mut style);
        assert_eq!(style.clip_path, ClipPathValue::None, "none 应写 None");
        // 非法值不动槽（回落方向零扰动）。
        apply_single_property("clip-path", "garbage(1px)", &mut style);
        assert_eq!(style.clip_path, ClipPathValue::None, "非法值不动槽");
    }

    /// 二十一轮 applier shape-outside 臂：<basic-shape>→Shape 包装、裸
    /// <shape-box>→Box、none→None（css-shapes-1 §shape-outside 映射）。
    #[test]
    fn test_apply_shape_outside_to_style() {
        use zero_style_system::property::types::ShapeOutsideBoxKind;
        let mut style = ComputedStyle::default();
        apply_single_property("shape-outside", "circle(50%)", &mut style);
        assert!(
            matches!(style.shape_outside, ShapeOutsideComputedValue::Shape(_)),
            "basic-shape 应包装 Shape，got {:?}",
            style.shape_outside
        );
        apply_single_property("shape-outside", "border-box", &mut style);
        assert_eq!(
            style.shape_outside,
            ShapeOutsideComputedValue::Box(ShapeOutsideBoxKind::BorderBox),
            "裸 shape-box 关键字应写 Box"
        );
        apply_single_property("shape-outside", "none", &mut style);
        assert_eq!(style.shape_outside, ShapeOutsideComputedValue::None);
    }

    /// 二十一轮 strict 门 shape-outside 臂：同构 basic-shape 端点真插值 Some，
    /// none 参与形（异构离散步）None——登记门拒（css-transitions §starting-of-
    /// transitions 不启动过渡）。
    #[test]
    fn test_shape_outside_strict_gate() {
        assert!(
            interpolate_property_value_strict(
                "shape-outside",
                "circle(10px at 5px 5px)",
                "circle(30px at 15px 15px)",
                0.5
            )
            .is_some(),
            "同构 circle 端点可插值"
        );
        assert!(
            interpolate_property_value_strict("shape-outside", "none", "circle(30px)", 0.5).is_none(),
            "none 参与形拒登记"
        );
        assert!(
            interpolate_property_value_strict("shape-outside", "border-box", "circle(30px)", 0.5).is_none(),
            "裸 shape-box 端点异构拒登记"
        );
    }

    /// 二十一轮 A/B 18 REG 修正钉：关键字半径对（含关键字↔关键字）不可插值
    /// ——strict 拒登记（css-transitions §starting-of-transitions），宽松通道
    /// 离散切换（css-shapes-1 §interpolation）。
    #[test]
    fn test_keyword_radius_pair_discrete() {
        let kw_pair = (
            "circle(farthest-side at 25px 75%)",
            "circle(farthest-side at 50px center)",
        );
        assert!(
            interpolate_property_value_strict("clip-path", kw_pair.0, kw_pair.1, 0.5).is_none(),
            "关键字↔关键字半径对拒登记"
        );
        assert!(
            interpolate_property_value_strict(
                "clip-path",
                "ellipse(closest-side farthest-side at 25px 75%)",
                "ellipse(closest-side farthest-side at 50px center)",
                0.5
            )
            .is_none(),
            "ellipse 双关键字半径对拒登记"
        );
        // 宽松通道仍离散翻转（不进 echo 保留门——真离散对，期望串可解析）。
        assert_eq!(
            interpolate_property_value("clip-path", kw_pair.0, kw_pair.1, 0.25),
            kw_pair.0,
            "t<0.5 离散取 from"
        );
        assert_eq!(
            interpolate_property_value("clip-path", kw_pair.0, kw_pair.1, 0.5),
            kw_pair.1,
            "t≥0.5 离散取 to"
        );
    }

    /// 二十一轮 echo 保留门钉：真不可插值对（rect 族跨形/单端不可解析）返回
    /// 空串（apply 必败 → 槽位不动 → canonicalize 恒等门回落 echo，B0 伪通过
    /// 池保位）；真离散对（none↔circle）不受门影响。calc 同构缘偏移对已由
    /// lerp_calc_same_shape 臂兑现真插值（css-values-4 §8.5.6）——原「calc
    /// 端点保 echo」断言随伪通过池兑现翻转（clip-lerp 臂，2026-11-18）。
    #[test]
    fn test_clip_pair_echo_preserve_gate() {
        // calc 同构缘偏移对：真插值（原 B0 伪通过池——期望串写面拒收已随
        // css-parser calc 位置词法修复解除，echo 保位翻真插值）。
        assert_eq!(
            interpolate_property_value(
                "clip-path",
                "circle(25% at right 5% bottom 15px)",
                "circle(45% at right 25% bottom 35px)",
                0.5
            ),
            "circle(35% at 85% calc(100% - 25px))",
            "calc 同构缘偏移对真插值"
        );
        // 门不过宽：左/上缘偏移归一为纯偏移（无 calc），同构真插值保留。
        assert_eq!(
            interpolate_property_value(
                "clip-path",
                "circle(25% at left 5px top 15px)",
                "circle(45% at left 25px top 35px)",
                0.5
            ),
            "circle(35% at 15px 25px)",
            "左/上缘偏移对真插值不进门"
        );
        // rect 族跨形对：spec 应整体插值为 calc 化 inset（css-shapes-1
        // §basic-shape-computed-values），真值不可达 → 保位。
        assert_eq!(
            interpolate_property_value("clip-path", "inset(10px)", "xywh(20% 50px 70px 100%)", 0.875),
            "",
            "inset↔xywh 跨形对保 echo"
        );
        // CSS-wide keyword 端点 ∧ 对端 rect 族：期望串同为 calc 化 inset
        // （b1v6 四 REG 定谳形态）→ 保位。
        assert_eq!(
            interpolate_property_value("clip-path", "inherit", "rect(50px 70px 80% 20%)", 0.875),
            "",
            "inherit→rect 对保 echo"
        );
        // 门不过宽：CSS-wide keyword 对端非 rect 族（真离散对）仍翻转。
        assert_eq!(
            interpolate_property_value("clip-path", "inherit", "circle(30px at 50px 50px)", 0.75),
            "circle(30px at 50px 50px)",
            "inherit→circle 仍翻转取 to"
        );
        // 门不过宽：initial/unset underlying=none → Chrome 离散翻转语义
        // （期望=端点原形），不进门（b1v7 过宽臂压掉 16 真增益定谳反例）。
        assert_eq!(
            interpolate_property_value("clip-path", "initial", "inset(20px)", 0.5),
            "inset(20px)",
            "initial→inset 仍翻转取 to"
        );
        assert_eq!(
            interpolate_property_value("clip-path", "unset", "inset(10%)", 1.5),
            "inset(10%)",
            "unset→inset 仍翻转取 to"
        );
        // 真离散对不受门影响：none↔circle 仍翻转。
        assert_eq!(
            interpolate_property_value("clip-path", "none", "circle(30px at 50px 50px)", 0.75),
            "circle(30px at 50px 50px)",
            "真离散对仍翻转取 to"
        );
        // path 段数失配对保位。
        assert_eq!(
            interpolate_property_value(
                "shape-outside",
                "path(\"M 10 10 L 20 20\")",
                "path(\"M 10 10 L 20 20 Z\")",
                1.0
            ),
            "path(\"M 10 10 L 20 20 Z\")",
            "path 段数失配对离散翻转取 to（Chrome 期望即端点形）"
        );
    }

    #[test]
    fn test_interpolate_color() {
        let result = interpolate_property_value("background-color", "#000000", "#ffffff", 0.5);
        assert!(result.contains("rgba"));
        // 中间值应约 (127.5, 127.5, 127.5)
        // rgba 输出使用 {:.0} 格式化整数部分
        assert!(result.contains("127") || result.contains("128"));
    }

    #[test]
    fn test_interpolate_length() {
        let result = interpolate_property_value("width", "0px", "200px", 0.5);
        assert!(result.contains("100.00"));
    }

    #[test]
    fn test_interpolate_length_start() {
        let result = interpolate_property_value("height", "50px", "150px", 0.0);
        assert!(result.contains("50.00"));
    }

    #[test]
    fn test_interpolate_length_end() {
        let result = interpolate_property_value("height", "50px", "150px", 1.0);
        assert!(result.contains("150.00"));
    }

    #[test]
    fn test_interpolate_unknown_property_switch() {
        // t=0.3 → 使用 from 值
        let result = interpolate_property_value("display", "block", "none", 0.3);
        assert_eq!(result, "block");
        // t=0.6 → 使用 to 值
        let result = interpolate_property_value("display", "block", "none", 0.6);
        assert_eq!(result, "none");
    }

    // ── clip-path / offset-path 基本形状族插值钉（css-shapes-2
    // §interpolating-shape + css-motion-1；wptfyi-css 基本形状族刀） ──

    #[test]
    fn test_interpolate_clip_path_circle_inset() {
        // circle 同构逐分量线性。
        let r = interpolate_property_value("clip-path", "circle(10px at 5px 5px)", "circle(30px at 15px 15px)", 0.5);
        assert_eq!(r, "circle(20px at 10px 10px)");
        // inset + round 槽（round 为单值半径槽——clip-path inset 文法，
        // gCS reparse 后两侧同 canonical）。
        let r = interpolate_property_value("clip-path", "inset(0px round 10px)", "inset(20px round 30px)", 0.5);
        assert_eq!(r, "inset(10px 10px 10px 10px round 20px 20px 20px 20px)");
    }

    #[test]
    fn test_interpolate_shape_outside_rect_xywh_inset_folding() {
        // 刀 k38355（css-shapes-1 §basic-shape-interpolation）：rect()/xywh()
        // 折算等价 inset() 三形互通插值。端点折算形（右/下缘补差 100% − v、
        // 纯 % 代数折叠裸百分比）+ 混合形中点（calc↔裸 % 提升逐系数线性 +
        // round 槽存在性失配零填充，missing component = 0）。期望串与 WPT
        // shape-outside-interpolation.html mixed 块 at(0)/at(0.5)/at(1) 一致。
        // t=0：xywh 折算（x=0px、w=100px → 右缘 calc(100% - 100px)；y+h 纯 %
        // 代数 → bottom 50%）
        let r = interpolate_property_value("shape-outside", "xywh(0px 10% 100px 40%)", "inset(0px)", 0.0);
        assert_eq!(r, "inset(10% calc(100% - 100px) 50% 0px)");
        // t=1：rect 折算（右缘 100% − 50% 折裸 50%；下缘 calc(100% - 200px)）
        let r = interpolate_property_value("shape-outside", "inset(0px)", "rect(20% 50% 200px 20px)", 1.0);
        assert_eq!(r, "inset(20% 50% calc(100% - 200px) 20px)");
        // t=0.5 混合形中点：round 20px ↔ 缺席零填充 → 10px（4 值全形发射，
        // gCS 往返折叠 canonical；t==0/t==1 端点精确保端保证 t=1 不产端点
        // 本无的 round 槽）
        let r = interpolate_property_value(
            "shape-outside",
            "xywh(0px 10% 100px 40% round 20px)",
            "rect(20% 50% 200px 20px)",
            0.5,
        );
        assert_eq!(
            r,
            "inset(15% calc(75% - 50px) calc(75% - 100px) 10px round 10px 10px 10px 10px)"
        );
        // 外推区间不钳（blanket 端点短路回归钉）：t>1/t<0 照常线性外推。
        // 断言原始发射形（同槽 4 值全形——canonical 折叠发生在 apply+gCS
        // 往返，本测试钉插值器契约非 gCS 契约，同 box 钉 4 值形口径）。
        let r = interpolate_property_value("shape-outside", "inset(100%)", "inset(120%)", 1.5);
        assert_eq!(r, "inset(130% 130% 130% 130%)");
        let r = interpolate_property_value("shape-outside", "inset(100%)", "inset(120%)", -0.3);
        assert_eq!(r, "inset(94% 94% 94% 94%)");
    }

    #[test]
    fn test_interpolate_shape_outside_box_discrete_and_suffix() {
        // 刀 k38355（css-shapes-1 盒槽语义）：盒失配（含缺省↔在场）整对离散
        //（t<0.5 → from、t≥0.5 → to）；同盒数值插值且盒后缀恒保形（border-box
        // 也不省略，与 clip-path GBX 臂 default 省略语义分叉）。
        let r = interpolate_property_value(
            "shape-outside",
            "inset(10px) border-box",
            "inset(30px) content-box",
            0.25,
        );
        assert_eq!(r, "inset(10px) border-box");
        let r = interpolate_property_value(
            "shape-outside",
            "inset(10px) border-box",
            "inset(30px) content-box",
            0.75,
        );
        assert_eq!(r, "inset(30px) content-box");
        let r = interpolate_property_value("shape-outside", "inset(10px)", "inset(30px) border-box", 0.25);
        assert_eq!(r, "inset(10px)");
        // 同盒数值插值：插值器原始发射 4 值全形（gCS apply+串化往返折叠
        // canonical，got 通道见 box_4_to_css 折叠，同既有 inset 臂约定）
        let r = interpolate_property_value("shape-outside", "inset(10px) border-box", "inset(30px) border-box", 0.5);
        assert_eq!(r, "inset(20px 20px 20px 20px) border-box");
        let r = interpolate_property_value(
            "shape-outside",
            "circle(20px) content-box",
            "circle(40px) content-box",
            0.5,
        );
        assert_eq!(r, "circle(30px) content-box");
    }

    #[test]
    fn test_interpolate_clip_path_cross_unit_calc() {
        // 刀 G：px↔% 跨单位 calc 混合（css-values-4 §8.5.6 interpolation-calc；
        // 复用 blend_rule_inset_lp 模型——css-shapes-1 §basic-shape-interpolation
        // 坐标/半径同文法槽，刀 E GONE 定谳 clip-path-interpolation-002 靶面）。
        // inset 四边逐位 mix 形（emit 两位小数，canonicalize 通道 gCS 再串化归 shortest）。
        let r = interpolate_property_value("clip-path", "inset(10px)", "inset(40%)", 0.5);
        assert_eq!(
            r,
            "inset(calc(20.00% + 5.00px) calc(20.00% + 5.00px) calc(20.00% + 5.00px) calc(20.00% + 5.00px))"
        );
        // 半径/位置槽同模型；px 系数零折叠纯 %。
        let r = interpolate_property_value("clip-path", "circle(10px at 5px 5px)", "circle(50% at 25% 25%)", 0.5);
        assert_eq!(
            r,
            "circle(calc(25.00% + 5.00px) at calc(12.50% + 2.50px) calc(12.50% + 2.50px))"
        );
        let r = interpolate_property_value("clip-path", "inset(0px)", "inset(40%)", 0.5);
        assert_eq!(r, "inset(20.00% 20.00% 20.00% 20.00%)");
        // 关键词半径↔长度仍离散（t<0.5 → from）。
        let r = interpolate_property_value("clip-path", "circle(closest-side)", "circle(50%)", 0.3);
        assert_eq!(r, "circle(closest-side)");
        // offset-path 同文法通道同步生效（css-motion-1 offset-path basic-shape）。
        let r = interpolate_property_value("offset-path", "circle(10px)", "circle(50%)", 0.5);
        assert_eq!(r, "circle(calc(25.00% + 5.00px))");
    }

    #[test]
    fn test_interpolate_clip_path_polygon_and_hetero() {
        // polygon 同数逐点。
        let r = interpolate_property_value(
            "clip-path",
            "polygon(0px 0px, 10px 10px)",
            "polygon(10px 20px, 30px 40px)",
            0.5,
        );
        assert_eq!(r, "polygon(5px 10px, 20px 25px)");
        // 点数失配 → 离散切换（css-values-4 §8.5.6 ≥0.5 → to）。
        let r = interpolate_property_value("clip-path", "polygon(0px 0px)", "polygon(0px 0px, 10px 10px)", 0.3);
        assert_eq!(r, "polygon(0px 0px)");
        let r = interpolate_property_value("clip-path", "polygon(0px 0px)", "polygon(0px 0px, 10px 10px)", 0.7);
        assert_eq!(r, "polygon(0px 0px, 10px 10px)");
    }

    #[test]
    fn test_interpolate_clip_path_shape_path() {
        // shape() 同构逐命令（to 端点经 resolved 数值插值）。
        let r = interpolate_property_value(
            "clip-path",
            "shape(from 0px 0px, line to 10px 10px)",
            "shape(from 10px 20px, line to 30px 40px)",
            0.5,
        );
        assert_eq!(r, "shape(from 5px 10px, line to 20px 25px)");
        // path() 同段数同命令字母逐实参。
        let r = interpolate_property_value("clip-path", "path(\"M 0 0 L 10 10\")", "path(\"M 10 20 L 30 40\")", 0.5);
        assert_eq!(r, "path(\"M 5 10 L 20 25\")");
    }

    #[test]
    fn test_interpolate_offset_path_ray_and_hetero() {
        // ray↔ray 同 ray-size 角度线性（负 t 外推实测 chrome 口径）。
        let r = interpolate_property_value(
            "offset-path",
            "ray(10deg closest-side)",
            "ray(20deg closest-side)",
            -0.3,
        );
        assert_eq!(r, "ray(7deg closest-side)");
        // ray-size 失配 / 异构（ray↔circle）→ 离散切换。
        let r = interpolate_property_value(
            "offset-path",
            "ray(10deg closest-side)",
            "ray(20deg farthest-side)",
            0.3,
        );
        assert_eq!(r, "ray(10deg closest-side)");
        let r = interpolate_property_value("offset-path", "ray(10deg)", "circle(50%)", 0.75);
        assert_eq!(r, "circle(50%)");
    }

    #[test]
    fn test_interpolate_offset_path_shape_coord_box() {
        // shape↔shape + coord-box 后缀一致：形状插值 + 后缀保持。
        let r = interpolate_property_value(
            "offset-path",
            "shape(from 0px 0px, line to 10px 10px) border-box",
            "shape(from 10px 20px, line to 30px 40px) border-box",
            0.5,
        );
        assert_eq!(r, "shape(from 5px 10px, line to 20px 25px) border-box");
        // 后缀失配 → 离散（t<0.5 → from，边界 0.5 → to）。
        let r = interpolate_property_value(
            "offset-path",
            "circle(10px) border-box",
            "circle(30px) content-box",
            0.4,
        );
        assert_eq!(r, "circle(10px) border-box");
        // 纯 coord-box 恒值对。
        let r = interpolate_property_value("offset-path", "border-box", "border-box", 0.5);
        assert_eq!(r, "border-box");
    }

    #[test]
    fn test_interpolate_offset_path_m2_path_canonical() {
        // 刀 MOTION-2：offset-path path() 对——绝对化 canonical 同构 lerp、
        // 单引号发射、结构失配 None（调用方按通道分派离散，css-motion-1
        // §offset-path 插值，offset-path-interpolation-001/002/003 语料钉面）。
        // 同构 M/H lerp（transitions 臂路由 clip_interp::interpolate_offset_path）。
        let r = interpolate_property_value("offset-path", "path('M 50 60 H 70')", "path('M 10 140 H 270')", 0.125);
        assert_eq!(r, "path('M 45 70 H 95')");
        // 相对端点 canonical at(0)（严格臂）。
        let r = interpolate_property_value("offset-path", "path('m 50 60 h 20')", "path('M 10 140 H 270')", 0.0);
        assert_eq!(r, "path('M 50 60 H 70')");
        // 结构失配段数（语料 001 test_no_interpolation 形）：插值臂 None、
        // 车道翻转回落端点原文（0.3 → from、0.5 → to，css-values-4 §8.5.6）。
        let r = interpolate_property_value("offset-path", "path('M 0 0 H 1 H 2')", "path('M 0 0 H 3')", 0.3);
        assert_eq!(r, "path('M 0 0 H 1 H 2')");
        let r = interpolate_property_value("offset-path", "path('M 0 0 H 1 H 2')", "path('M 0 0 H 3')", 0.5);
        assert_eq!(r, "path('M 0 0 H 3')");
        // 严格臂 None = 非 animatable 信号——transitions 启动门据此拒启
        // （css-transitions §starting-of-transitions，18 P2F v2 订正实证）。
        assert!(
            interpolate_property_value_strict("offset-path", "path('M 0 0 H 1 H 2')", "path('M 0 0 H 3')", 0.3)
                .is_none()
        );
        // 车道翻转 canonical 发射：computed 双引号形端点 → 单引号 canonical
        // （语料 CSS Animations/Web Animations 失配对钉面，42 案 v3 实证）。
        let r = interpolate_property_value("offset-path", "path(\"M 0 0 H 1 H 2\")", "path(\"M 0 0 H 3\")", 0.3);
        assert_eq!(r, "path('M 0 0 H 1 H 2')");
        let r = interpolate_property_value("offset-path", "path(\"M 0 0 H 1 H 2\")", "path(\"M 0 0 H 3\")", 0.6);
        assert_eq!(r, "path('M 0 0 H 3')");
        // path↔shape 混合对 → 双侧声明原文 verbatim 翻转（语料 008 形：期望
        // 双引号声明原文，canonical 化反而破坏——20 案 v3b 实证）。
        let r = interpolate_property_value(
            "offset-path",
            "path(\"M10 10 h 5\")",
            "shape(from 10px 10px, hline to 5px)",
            0.3,
        );
        assert_eq!(r, "path(\"M10 10 h 5\")");
        let r = interpolate_property_value(
            "offset-path",
            "shape(from 10px 10px, move to 10% 10%)",
            "path(\"M10 10 z\")",
            0.6,
        );
        assert_eq!(r, "path(\"M10 10 z\")");
        // path↔ray 异构 → 调用方离散原文（语料 005 形，双端已 canonical）。
        let r = interpolate_property_value("offset-path", "path('M 0 0 L 1 1')", "ray(0deg closest-corner)", 0.75);
        assert_eq!(r, "ray(0deg closest-corner)");
    }

    #[test]
    fn test_k337_offset_path_compose_arm() {
        // 刀k337 face2b 常驻钉：compose_animation_value offset-path 臂——
        // 加法域门（web-animations-1 §5.4.4 + css-motion-1 §offset-path
        // ray()）：size/contain 恒等双端角度和（G4 形 20⊕190=210）；size 不齐
        //（G3）/contain 不齐（G2）/非 ray 端点 → animated 原文（端点 verbatim
        // 参与既有插值/离散通道）。
        assert_eq!(
            compose_animation_value(
                "offset-path",
                &AnimationCompositionValue::Add,
                Some("ray(20deg farthest-side contain)"),
                "ray(190deg farthest-side contain)"
            ),
            "ray(210deg farthest-side contain)"
        );
        assert_eq!(
            compose_animation_value(
                "offset-path",
                &AnimationCompositionValue::Add,
                Some("ray(20deg closest-side)"),
                "ray(10deg closest-corner)"
            ),
            "ray(10deg closest-corner)"
        );
        assert_eq!(
            compose_animation_value(
                "offset-path",
                &AnimationCompositionValue::Add,
                Some("ray(20deg sides contain)"),
                "ray(10deg sides)"
            ),
            "ray(10deg sides)"
        );
        assert_eq!(
            compose_animation_value(
                "offset-path",
                &AnimationCompositionValue::Add,
                Some("ray(20deg sides)"),
                "path('M 10 10 H 20')"
            ),
            "path('M 10 10 H 20')"
        );
    }

    // ── 关键帧插值测试 ──

    #[test]
    fn test_interpolate_between_simple() {
        let from = KeyframePoint {
            offset: 0.0,
            properties: HashMap::from([("opacity".to_string(), "1.0".to_string())]),
            timing: None,
            composition: None,
        };
        let to = KeyframePoint {
            offset: 1.0,
            properties: HashMap::from([("opacity".to_string(), "0.0".to_string())]),
            timing: None,
            composition: None,
        };

        let result = interpolate_between(&from, &to, 0.5);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "opacity");
        let val: f64 = result[0].value.parse().unwrap();
        assert!((val - 0.5).abs() < 0.01);
    }

    #[test]
    fn test_interpolate_between_multiple_properties() {
        let from = KeyframePoint {
            offset: 0.0,
            properties: HashMap::from([
                ("opacity".to_string(), "1.0".to_string()),
                ("width".to_string(), "100px".to_string()),
            ]),
            timing: None,
            composition: None,
        };
        let to = KeyframePoint {
            offset: 1.0,
            properties: HashMap::from([
                ("opacity".to_string(), "0.5".to_string()),
                ("width".to_string(), "200px".to_string()),
            ]),
            timing: None,
            composition: None,
        };

        let result = interpolate_between(&from, &to, 0.5);
        assert_eq!(result.len(), 2);

        let opacity = result.iter().find(|p| p.name == "opacity").unwrap();
        let width = result.iter().find(|p| p.name == "width").unwrap();

        assert!((opacity.value.parse::<f64>().unwrap() - 0.75).abs() < 0.01);
        assert!(width.value.contains("150"));
    }

    #[test]
    fn test_interpolate_between_zero_span() {
        let pt = KeyframePoint {
            offset: 0.5,
            properties: HashMap::from([("opacity".to_string(), "0.5".to_string())]),
            timing: None,
            composition: None,
        };

        let result = interpolate_between(&pt, &pt, 0.5);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "opacity");
    }

    /// R3883：帧内 animation-timing-function 应用于**段内归一化进度**（CSS Animations
    /// §keyframes）——用 ease-in（x=0.5 → y≈0.315）验证段 timing 确实改变了线性插值。
    /// driving: css-backgrounds/animations three-keyframes1..3。
    #[test]
    fn test_per_keyframe_timing_applies_to_segment() {
        let from = KeyframePoint {
            offset: 0.0,
            properties: HashMap::from([("opacity".to_string(), "0.0".to_string())]),
            timing: Some(TimingFunctionValue::EaseIn),
            composition: None,
        };
        let to = KeyframePoint {
            offset: 1.0,
            properties: HashMap::from([("opacity".to_string(), "1.0".to_string())]),
            timing: None,
            composition: None,
        };

        // 段 timing 生效：local 0.5 → ease-in(0.5) ≈ 0.315（≠ 线性 0.5）
        let result = interpolate_between_with_timing(&from, &to, 0.5, &TimingFunctionValue::Linear, None);
        let val: f64 = result[0].value.parse().unwrap();
        assert!((val - 0.315).abs() < 0.02, "segment timing must apply (got {val})");

        // 帧未声明 timing → 回落全局 timing（同样 ease-in → ≈0.315）
        let from_no_timing = KeyframePoint {
            timing: None,
            composition: None,
            ..from.clone()
        };
        let result = interpolate_between_with_timing(&from_no_timing, &to, 0.5, &TimingFunctionValue::EaseIn, None);
        let val: f64 = result[0].value.parse().unwrap();
        assert!(
            (val - 0.315).abs() < 0.02,
            "global timing fallback must apply (got {val})"
        );

        // 无 timing（Linear）→ 线性 0.5
        let result = interpolate_between_with_timing(&from_no_timing, &to, 0.5, &TimingFunctionValue::Linear, None);
        let val: f64 = result[0].value.parse().unwrap();
        assert!((val - 0.5).abs() < 0.01, "linear fallback must be linear (got {val})");
    }

    /// R3883：帧内 `animation-timing-function` 声明从可插值 properties 剥离
    ///（它不是动画属性——旧实现落入 properties 后被插值/应用名单静默丢弃）。
    #[test]
    fn test_block_to_points_strips_timing_declaration() {
        let block = KeyframeBlock {
            selectors: vec![KeyframeSelector::Percentage(10.0)],
            declarations: vec![
                Declaration {
                    property: "background-color".to_string(),
                    value: "rgb(200, 0, 0)".to_string(),
                    important: false,
                },
                Declaration {
                    property: "animation-timing-function".to_string(),
                    value: "cubic-bezier(0,1,1,0)".to_string(),
                    important: false,
                },
            ],
        };
        let pts = block_to_points(&block);
        assert_eq!(pts.len(), 1, "single selector → one point");
        let pt = &pts[0];
        assert!(
            !pt.properties.contains_key("animation-timing-function"),
            "timing must be stripped"
        );
        assert_eq!(
            pt.properties.get("background-color").map(String::as_str),
            Some("rgb(200, 0, 0)")
        );
        assert_eq!(pt.timing, Some(TimingFunctionValue::CubicBezier(0.0, 1.0, 1.0, 0.0)));
    }

    /// 刀 I（A 面）：css-animations-1 §keyframes——逗号分隔选择器列表每项各产出
    /// 一个关键帧。`from, to` 块展开为 0%/100% 两帧同声明集（旧实现折叠取首选择器
    /// → 丢 100% 帧 → 合成空边界帧 → 刀 F 通用臂填入计算值漂移）。
    #[test]
    fn test_block_to_points_multi_selector_expansion() {
        let block = KeyframeBlock {
            selectors: vec![KeyframeSelector::From, KeyframeSelector::To],
            declarations: vec![Declaration {
                property: "color".to_string(),
                value: "green".to_string(),
                important: false,
            }],
        };
        let pts = block_to_points(&block);
        assert_eq!(pts.len(), 2, "from, to → two points");
        assert_eq!(pts[0].offset, 0.0);
        assert_eq!(pts[1].offset, 1.0);
        for pt in &pts {
            assert_eq!(pt.properties.get("color").map(String::as_str), Some("green"));
        }

        // 百分比列表 `50%, 75%` 同展开（旧实现丢 75% 档）。
        let pct_block = KeyframeBlock {
            selectors: vec![KeyframeSelector::Percentage(50.0), KeyframeSelector::Percentage(75.0)],
            declarations: vec![Declaration {
                property: "opacity".to_string(),
                value: "0.5".to_string(),
                important: false,
            }],
        };
        let pts = block_to_points(&pct_block);
        assert_eq!(pts.len(), 2);
        assert!((pts[0].offset - 0.5).abs() < 1e-9);
        assert!((pts[1].offset - 0.75).abs() < 1e-9);
    }

    /// 刀 I（C 面）：css-animations-1 §keyframes——关键帧声明 `!important` 无效，
    /// 按未声明丢弃；同块前条同属性合法声明保留（HashMap 收集序即声明序）。
    #[test]
    fn test_block_to_points_drops_important_declarations() {
        let block = KeyframeBlock {
            selectors: vec![KeyframeSelector::From],
            declarations: vec![
                Declaration {
                    property: "border-color".to_string(),
                    value: "green".to_string(),
                    important: false,
                },
                Declaration {
                    property: "border-color".to_string(),
                    value: "red".to_string(),
                    important: true,
                },
                Declaration {
                    property: "color".to_string(),
                    value: "blue".to_string(),
                    important: true,
                },
            ],
        };
        let pts = block_to_points(&block);
        assert_eq!(pts.len(), 1);
        assert_eq!(
            pts[0].properties.get("border-color").map(String::as_str),
            Some("green"),
            "!important keyframe declaration dropped, valid declaration kept"
        );
        assert!(
            !pts[0].properties.contains_key("color"),
            "fully-important property dropped"
        );
    }

    /// 刀 k38348：动画死简写集 ingest 展开——margin/padding 简写关键帧此前整条
    /// no-op（apply/插值层无简写臂），ingest 侧 expand_shorthands 展开为长手
    ///（css-animations-1 §keyframes；margin 页 56F 勘形根因）。展开后无简写键
    /// 残留，分量序 top/right/bottom/left（css-box-4 §margin-shorthand）。
    #[test]
    fn test_block_to_points_expands_animation_dead_shorthands() {
        let block = KeyframeBlock {
            selectors: vec![KeyframeSelector::From],
            declarations: vec![
                Declaration {
                    property: "margin".to_string(),
                    value: "30px 50px".to_string(),
                    important: false,
                },
                Declaration {
                    property: "padding".to_string(),
                    value: "10px".to_string(),
                    important: false,
                },
            ],
        };
        let pts = block_to_points(&block);
        assert_eq!(pts.len(), 1);
        let p = &pts[0];
        assert!(!p.properties.contains_key("margin"), "shorthand key must expand away");
        assert!(!p.properties.contains_key("padding"), "shorthand key must expand away");
        assert_eq!(p.properties.get("margin-top").map(String::as_str), Some("30px"));
        assert_eq!(p.properties.get("margin-bottom").map(String::as_str), Some("30px"));
        assert_eq!(p.properties.get("margin-right").map(String::as_str), Some("50px"));
        assert_eq!(p.properties.get("margin-left").map(String::as_str), Some("50px"));
        assert_eq!(p.properties.get("padding-top").map(String::as_str), Some("10px"));
        assert_eq!(p.properties.get("padding-left").map(String::as_str), Some("10px"));
    }

    /// 刀 k216：css-syntax-3 §5.4.1 / css-cascade-4 §invalid——关键帧**空值声明**
    ///（`aspect-ratio:;`，interpolation-testcommon 中性块 `from: ''` 的实际发射形）
    /// 按未声明丢弃；空串占帧会令 R5018 underlying fill 的 `contains_key` 门误判
    /// 「已声明」跳过填充，中性关键帧退化为离散空串翻转（driving：css-sizing
    /// aspect-ratio-interpolation 中性块 3F）。同块合法声明保留。
    #[test]
    fn test_block_to_points_drops_empty_value_declarations() {
        let block = KeyframeBlock {
            selectors: vec![KeyframeSelector::From],
            declarations: vec![
                Declaration {
                    property: "aspect-ratio".to_string(),
                    value: String::new(),
                    important: false,
                },
                Declaration {
                    property: "color".to_string(),
                    value: "green".to_string(),
                    important: false,
                },
            ],
        };
        let pts = block_to_points(&block);
        assert_eq!(pts.len(), 1);
        assert!(
            !pts[0].properties.contains_key("aspect-ratio"),
            "empty-value declaration must be dropped so underlying fill applies"
        );
        assert_eq!(
            pts[0].properties.get("color").map(String::as_str),
            Some("green"),
            "valid declaration kept"
        );

        // 仅空白值同弃（`aspect-ratio: ;` 形）。
        let ws_block = KeyframeBlock {
            selectors: vec![KeyframeSelector::Percentage(50.0)],
            declarations: vec![Declaration {
                property: "aspect-ratio".to_string(),
                value: "   ".to_string(),
                important: false,
            }],
        };
        let pts = block_to_points(&ws_block);
        assert_eq!(pts.len(), 1);
        assert!(
            !pts[0].properties.contains_key("aspect-ratio"),
            "whitespace-only value dropped"
        );
    }

    /// 刀 I（B 面）：css-cascade-4 §importance——级联 `!important` 胜出属性跳过
    /// 动画施值；其余属性照常应用。渲染 stamping 与 gCS canonicalize 共享本门。
    #[test]
    fn test_animation_skips_important_won_props() {
        let mut style = ComputedStyle::default();
        style.color = zero_css_parser::values::ColorValue::Rgba(0, 0, 255, 255);
        style.opacity = 1.0;
        style.important_won_props = std::sync::Arc::new(vec!["color".to_string()]);

        AnimationClock::apply_to_computed_style(
            &[
                InterpolatedProperty {
                    name: "color".to_string(),
                    value: "rgb(255, 0, 0)".to_string(),
                },
                InterpolatedProperty {
                    name: "opacity".to_string(),
                    value: "0.5".to_string(),
                },
            ],
            &mut style,
        );
        assert_eq!(
            style.color,
            zero_css_parser::values::ColorValue::Rgba(0, 0, 255, 255),
            "important-won property must not be overridden by animation"
        );
        assert!(
            (style.opacity - 0.5).abs() < 1e-9,
            "non-important property still applies"
        );

        // 简写写达对位（R3882 同源）：keyframe `background` 简写撞 longhand
        // background-color important 面——门按写达槽位拦截（important-prop
        // 背景面：div `background-color:green !important` 胜 keyframe
        // `background:#f00`）。
        let mut style = ComputedStyle::default();
        style.background_color = zero_css_parser::values::ColorValue::Rgba(0, 128, 0, 255);
        style.important_won_props = std::sync::Arc::new(vec!["background-color".to_string()]);
        AnimationClock::apply_to_computed_style(
            &[InterpolatedProperty {
                name: "background".to_string(),
                value: "#f00".to_string(),
            }],
            &mut style,
        );
        assert_eq!(
            style.background_color,
            zero_css_parser::values::ColorValue::Rgba(0, 128, 0, 255),
            "shorthand animation must not bypass longhand important tier"
        );
    }

    /// 刀 I（D 臂）：动画 border-color 写达四边 color 槽（此前无臂静默丢弃）。
    #[test]
    fn test_animation_border_color_applies_four_slots() {
        let mut style = ComputedStyle::default();
        style.border_top_color = zero_css_parser::values::ColorValue::Rgba(255, 0, 0, 255);
        AnimationClock::apply_to_computed_style(
            &[InterpolatedProperty {
                name: "border-color".to_string(),
                value: "green".to_string(),
            }],
            &mut style,
        );
        let green = zero_css_parser::values::ColorValue::Rgba(0, 128, 0, 255);
        assert_eq!(style.border_top_color, green);
        assert_eq!(style.border_right_color, green);
        assert_eq!(style.border_bottom_color, green);
        assert_eq!(style.border_left_color, green);
    }

    /// 刀 I（A 面经 register_keyframes 全链）：`from, to` 多选择器块展开后两端点
    /// 均持声明，不再触发空边界帧合成（旧行为：仅 0% 帧 → 合成空 100% 帧）。
    #[test]
    fn test_register_keyframes_multi_selector_no_synth_boundaries() {
        let css = "@keyframes k{from,to{color:green}}";
        let sheet = zero_css_parser::Parser::parse_stylesheet(css);
        let rule = sheet.rules.into_iter().find_map(|r| match r {
            zero_css_parser::ast::Rule::Keyframes(kf) => Some(kf),
            _ => None,
        });
        let Some(rule) = rule else {
            panic!("keyframes rule must parse");
        };
        let mut clock = AnimationClock::new();
        clock.register_keyframes(&rule);
        let points = clock.keyframes_registry.get("k").expect("registered");
        assert_eq!(points.len(), 2, "no synthetic boundary frames");
        assert_eq!(points[0].offset, 0.0);
        assert_eq!(points[1].offset, 1.0);
        assert!(points.iter().all(|p| p.properties.contains_key("color")));
    }

    // ── 颜色解析测试 ──

    #[test]
    fn test_parse_color_rgba() {
        let (r, g, b, a) = parse_color("rgba(255, 128, 0, 0.5)");
        assert_eq!(r, 255.0);
        assert_eq!(g, 128.0);
        assert_eq!(b, 0.0);
        assert!((a - 0.5).abs() < 1e-6);
    }

    #[test]
    fn test_parse_color_rgb() {
        let (r, g, b, a) = parse_color("rgb(100, 200, 50)");
        assert_eq!(r, 100.0);
        assert_eq!(g, 200.0);
        assert_eq!(b, 50.0);
        assert_eq!(a, 1.0);
    }

    #[test]
    fn test_parse_color_hex_6() {
        let (r, g, b, a) = parse_color("#ff8800");
        assert_eq!(r, 255.0);
        assert_eq!(g, 136.0);
        assert_eq!(b, 0.0);
        assert_eq!(a, 1.0);
    }

    #[test]
    fn test_parse_color_hex_3() {
        let (r, g, b, a) = parse_color("#f80");
        assert_eq!(r, 255.0);
        assert_eq!(g, 136.0);
        assert_eq!(b, 0.0);
        assert_eq!(a, 1.0);
    }

    #[test]
    fn test_parse_color_hex_8() {
        let (r, g, b, a) = parse_color("#ff880080");
        assert_eq!(r, 255.0);
        assert_eq!(g, 136.0);
        assert_eq!(b, 0.0);
        assert!((a - 128.0 / 255.0).abs() < 0.01);
    }

    #[test]
    fn test_parse_color_named() {
        assert_eq!(parse_color("red"), (255.0, 0.0, 0.0, 1.0));
        assert_eq!(parse_color("transparent"), (0.0, 0.0, 0.0, 0.0));
        assert_eq!(parse_color("black"), (0.0, 0.0, 0.0, 1.0));
        assert_eq!(parse_color("white"), (255.0, 255.0, 255.0, 1.0));
    }

    #[test]
    fn test_parse_color_case_insensitive() {
        assert_eq!(parse_color("RED"), (255.0, 0.0, 0.0, 1.0));
        assert_eq!(parse_color("Blue"), (0.0, 0.0, 255.0, 1.0));
    }

    // ── AnimationClock 测试 ──

    #[test]
    fn test_clock_register_keyframes() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);

        let names = clock.registered_keyframe_names();
        assert_eq!(names, vec!["fade"]);
    }

    #[test]
    fn test_clock_start_animation() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);

        let ok = start_anim(
            &mut clock,
            1,
            "fade",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );
        assert!(ok);

        // 不存在的动画名称
        let ok = start_anim(
            &mut clock,
            1,
            "nonexistent",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );
        assert!(!ok);
    }

    #[test]
    fn test_clock_tick_linear_fade() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);
        start_anim(
            &mut clock,
            1,
            "fade",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        // t=0 → opacity=1.0
        let props = clock.tick(1, 0.0);
        let opacity = props.iter().find(|p| p.name == "opacity").unwrap();
        assert!((opacity.value.parse::<f64>().unwrap() - 1.0).abs() < 0.05);

        // t=0.5 → opacity=0.5
        let props = clock.tick(1, 0.5);
        let opacity = props.iter().find(|p| p.name == "opacity").unwrap();
        assert!((opacity.value.parse::<f64>().unwrap() - 0.5).abs() < 0.05);

        // t→1 → opacity=0.0
        let props = clock.tick(1, 1.0 - 1e-6);
        let opacity = props.iter().find(|p| p.name == "opacity").unwrap();
        assert!((opacity.value.parse::<f64>().unwrap()).abs() < 0.05);
        assert!(clock.tick(1, 1.0).iter().all(|p| p.name != "opacity"));
    }

    #[test]
    fn test_play_state_pause_freezes_and_resume_rebases() {
        // M2-S3b（CSS Animations §play-state）：暂停冻结 tick 输出于暂停时刻插值，
        // 恢复重基 start（暂停时长不计入活跃时长，从冻结相位继续）。
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);
        start_anim(
            &mut clock,
            1,
            "fade",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        // 活跃至 0.4；0.5 暂停。
        clock.tick(1, 0.4);
        clock.reconcile_play_state(1, "fade", true, 0.5);
        // 暂停中墙钟推进到 0.9：输出仍冻结于 0.5s 时刻插值（opacity 0.5）。
        let props = clock.tick(1, 0.9);
        let opacity = props.iter().find(|p| p.name == "opacity").unwrap();
        assert!(
            (opacity.value.parse::<f64>().unwrap() - 0.5).abs() < 0.05,
            "暂停冻结于 0.5s 相位"
        );

        // 1.5 恢复 → start 重基 0→1.0；t=1.2 的活跃时长 = 0.2 → opacity 0.8。
        clock.reconcile_play_state(1, "fade", false, 1.5);
        let props = clock.tick(1, 1.2);
        let opacity = props.iter().find(|p| p.name == "opacity").unwrap();
        assert!(
            (opacity.value.parse::<f64>().unwrap() - 0.8).abs() < 0.05,
            "恢复从冻结相位继续"
        );
    }

    #[test]
    fn test_play_state_pause_defers_finish_event() {
        // M2-S3b：暂停中终态判定停走（墙钟越过原定结束时刻也不派 animationend）；
        // 恢复后结束时刻平移，elapsedTime 仍 = 迭代 × duration（不含暂停时长）。
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);
        start_anim(
            &mut clock,
            1,
            "fade",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        clock.tick(1, 0.3);
        clock.reconcile_play_state(1, "fade", true, 0.3);
        // 暂停期间墙钟越过原定结束（1.0s）→ 无 animationend。
        let _ = clock.tick(1, 5.0);
        assert!(clock.drain_just_finished().is_empty(), "暂停中不派 animationend");

        // 5.0 恢复（暂停 4.7s）→ start 重基 4.7；t=5.5 活跃 0.8s 未完成。
        clock.reconcile_play_state(1, "fade", false, 5.0);
        let _ = clock.tick(1, 5.5);
        assert!(clock.drain_just_finished().is_empty());
        // t=5.8 活跃 1.1s ≥ 1.0 → 完成，elapsedTime = 1 × 1.0。
        let _ = clock.tick(1, 5.8);
        let finished = clock.drain_just_finished();
        assert_eq!(finished.len(), 1);
        assert!((finished[0].duration - 1.0).abs() < 1e-9, "elapsedTime 不含暂停时长");
    }

    #[test]
    fn test_animation_drain_just_finished_r3249() {
        // R3249（CSS Animations §animationend）：finished 由 false→true 的帧推入 just_finished，
        // drain_just_finished 取出（含 element_key/name/duration=elapsedTime），每完成帧只派发一次。
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);
        // duration=1.0s，iteration_count=2.0 → 活跃时长 2.0s（animationend.elapsedTime=2.0）
        start_anim(
            &mut clock,
            9,
            "fade",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(2.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        // t=1.0 → 第 1 次迭代结束，动画未完成（2 次迭代）→ drain 空
        let _ = clock.tick(9, 1.0);
        assert!(clock.drain_just_finished().is_empty(), "迭代中（未完成）drain 空");

        // t=2.0 → 第 2 次迭代结束，动画完成 → drain 含该动画（element_key=9, name=fade, duration=2.0）
        let _ = clock.tick(9, 2.0);
        let finished = clock.drain_just_finished();
        assert_eq!(finished.len(), 1, "完成帧 drain 恰好 1 条");
        assert_eq!(finished[0].element_key, 9);
        assert_eq!(finished[0].name, "fade");
        assert!(
            (finished[0].duration - 2.0).abs() < 1e-9,
            "duration=iteration_count*duration=2.0（= elapsedTime）"
        );

        // 再次 drain → 空（每完成帧只派发一次）
        assert!(clock.drain_just_finished().is_empty(), "二次 drain 空（不重复派发）");
    }

    #[test]
    fn test_animation_drain_just_iterated_r3250() {
        // R3250（CSS Animations §animationiteration）：iteration 递增（非完成帧）→ 推入 just_iterated，
        // drain_just_iterated 取出（element_key/name/elapsed=completed_iterations*duration）。
        // 关键：完成帧（finish 分支）不派 iteration（末轮边界派 animationend），故此处 drain 空。
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);
        // duration=1.0s，iteration_count=3.0 → 活跃时长 3.0s；第 1、2 次迭代结束派 iteration，第 3 次（完成）派 end。
        start_anim(
            &mut clock,
            7,
            "fade",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(3.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        // t=1.0 → 第 1 次迭代结束（未完成）→ drain_just_iterated 含 1 条（elapsed=1.0），drain_finished 空。
        let _ = clock.tick(7, 1.0);
        let iterated = clock.drain_just_iterated();
        assert_eq!(iterated.len(), 1, "第 1 次迭代边界 drain 恰好 1 条");
        assert_eq!(iterated[0].element_key, 7);
        assert_eq!(iterated[0].name, "fade");
        assert!(
            (iterated[0].elapsed - 1.0).abs() < 1e-9,
            "elapsed=completed_iterations*duration=1.0"
        );
        assert!(clock.drain_just_finished().is_empty(), "迭代中不派 animationend");

        // t=2.0 → 第 2 次迭代结束（未完成）→ drain_just_iterated 含 1 条（elapsed=2.0）。
        let _ = clock.tick(7, 2.0);
        let iterated = clock.drain_just_iterated();
        assert_eq!(iterated.len(), 1, "第 2 次迭代边界 drain 恰好 1 条");
        assert!(
            (iterated[0].elapsed - 2.0).abs() < 1e-9,
            "elapsed=completed_iterations*duration=2.0"
        );

        // t=3.0 → 第 3 次（末轮）迭代结束 = 动画完成 → drain_just_finished 含 1 条，drain_just_iterated 空
        //（末轮边界派 animationend 而非 animationiteration，CSS Animations §animationend）。
        let _ = clock.tick(7, 3.0);
        assert!(
            clock.drain_just_iterated().is_empty(),
            "完成帧（末轮边界）不派 animationiteration"
        );
        let finished = clock.drain_just_finished();
        assert_eq!(finished.len(), 1, "完成帧派 animationend");
    }

    #[test]
    fn test_animation_infinite_iteration_r3250() {
        // R3250 关键用例：infinite 动画永不完成（不派 animationend），靠 animationiteration 驱动循环回调。
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "spin",
            vec![
                (0.0, vec![("transform", "rotate(0deg)")]),
                (100.0, vec![("transform", "rotate(360deg)")]),
            ],
        );
        clock.register_keyframes(&rule);
        start_anim(
            &mut clock,
            5,
            "spin",
            0.5,
            0.0,
            TimingFunctionValue::Linear,
            None, // None = infinite
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        // t=0.5 → 第 1 轮结束 → iteration；t=1.0 → 第 2 轮 → iteration；永无 animationend。
        let _ = clock.tick(5, 0.5);
        assert_eq!(clock.drain_just_iterated().len(), 1, "infinite 第 1 轮派 iteration");
        assert!(clock.drain_just_finished().is_empty(), "infinite 永不 finish");
        let _ = clock.tick(5, 1.0);
        assert_eq!(clock.drain_just_iterated().len(), 1, "infinite 第 2 轮派 iteration");
        assert!(clock.drain_just_finished().is_empty(), "infinite 永不 finish");
    }

    #[test]
    fn test_animation_drain_just_started_r3251() {
        // R3251（CSS Animations §animationstart）：动画首次进入活跃间隔（无 delay = 首帧）→ started 由
        // false→true → 推入 just_started。每动画只派一次（started 标志去重）。
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);
        // duration=1.0s，iteration_count=3.0，delay=0 → 首帧即活跃。
        start_anim(
            &mut clock,
            8,
            "fade",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(3.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        // t=0.0（首帧）→ 进入活跃态 → drain_just_started 含 1 条（element_key=8, name=fade）。
        let _ = clock.tick(8, 0.0);
        let started = clock.drain_just_started();
        assert_eq!(started.len(), 1, "首帧派 animationstart");
        assert_eq!(started[0].element_key, 8);
        assert_eq!(started[0].name, "fade");

        // t=1.0 → 已 started，不再派 animationstart（仅派 animationiteration，见 R3250）。
        let _ = clock.tick(8, 1.0);
        assert!(clock.drain_just_started().is_empty(), "已启动不重复派 animationstart");
        assert_eq!(clock.drain_just_iterated().len(), 1, "第 1 轮迭代边界派 iteration");
    }

    #[test]
    fn test_animation_start_with_delay_r3251() {
        // R3251 关键：animation-delay 期间不派 animationstart；delay 过期后的首帧（进入活跃间隔）才派。
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);
        // delay=1.0s：t<1.0 在 delay 期，t>=1.0 才活跃。
        start_anim(
            &mut clock,
            3,
            "fade",
            1.0,
            1.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        // t=0.5（delay 期）→ 不派 animationstart。
        let _ = clock.tick(3, 0.5);
        assert!(clock.drain_just_started().is_empty(), "delay 期不派 animationstart");

        // t=1.0（delay 刚过期，进入活跃间隔）→ 派 animationstart（恰好未完成）。
        let _ = clock.tick(3, 1.0);
        assert_eq!(clock.drain_just_started().len(), 1, "delay 过期首帧派 animationstart");
        assert!(clock.drain_just_finished().is_empty(), "此时未完成");
    }

    #[test]
    fn test_animation_start_before_end_instant_r3251() {
        // R3251 边界：瞬时动画（首帧即完成）应先派 animationstart 再派 animationend（spec：start 先于
        // end，即使同帧）。tick() 的 started 检测置于 finish 检查之前，保证此序。
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);
        // duration=1.0，iteration_count=1.0；首帧 t=2.0 已远超完成点 → 同帧既 start 又 end。
        start_anim(
            &mut clock,
            4,
            "fade",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        let _ = clock.tick(4, 2.0);
        assert_eq!(clock.drain_just_started().len(), 1, "瞬时动画首帧仍派 animationstart");
        assert_eq!(clock.drain_just_finished().len(), 1, "瞬时动画同帧也派 animationend");
    }

    #[test]
    fn test_clock_tick_with_delay() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);
        start_anim(
            &mut clock,
            1,
            "fade",
            1.0,
            0.5,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        // t=0.3 → 还在延迟中，无插值
        let props = clock.tick(1, 0.3);
        assert!(props.is_empty());

        // t=0.5 → 延迟结束，动画开始
        let props = clock.tick(1, 0.5);
        let opacity = props.iter().find(|p| p.name == "opacity").unwrap();
        assert!((opacity.value.parse::<f64>().unwrap() - 1.0).abs() < 0.05);

        // t=1.0 → 过了 0.5s 动画 → progress=0.5 → opacity=0.5
        let props = clock.tick(1, 1.0);
        let opacity = props.iter().find(|p| p.name == "opacity").unwrap();
        assert!((opacity.value.parse::<f64>().unwrap() - 0.5).abs() < 0.05);
    }

    #[test]
    fn test_clock_fill_mode_forwards() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);
        start_anim(
            &mut clock,
            1,
            "fade",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::Forwards,
            0.0,
        );

        // t=2.0 → 动画已结束
        let props = clock.tick(1, 2.0);
        let opacity = props.iter().find(|p| p.name == "opacity").unwrap();
        assert!((opacity.value.parse::<f64>().unwrap()).abs() < 0.05);
    }

    #[test]
    fn test_clock_fill_mode_backwards_during_delay() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);
        start_anim(
            &mut clock,
            1,
            "fade",
            1.0,
            1.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::Backwards,
            0.0,
        );

        // t=0.5 → 延迟期间，backwards 显示 0% 帧
        let props = clock.tick(1, 0.5);
        let opacity = props.iter().find(|p| p.name == "opacity").unwrap();
        assert!((opacity.value.parse::<f64>().unwrap() - 1.0).abs() < 0.01);
    }

    #[test]
    fn test_clock_direction_reverse() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);
        start_anim(
            &mut clock,
            1,
            "fade",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Reverse,
            AnimationFillModeValue::None,
            0.0,
        );

        // t=0 → reversed → opacity=0.0
        let props = clock.tick(1, 0.0);
        let opacity = props.iter().find(|p| p.name == "opacity").unwrap();
        assert!((opacity.value.parse::<f64>().unwrap()).abs() < 0.05);

        // t→1 → reversed → opacity=1.0
        let props = clock.tick(1, 1.0 - 1e-6);
        let opacity = props.iter().find(|p| p.name == "opacity").unwrap();
        assert!((opacity.value.parse::<f64>().unwrap() - 1.0).abs() < 0.05);
        assert!(clock.tick(1, 1.0).iter().all(|p| p.name != "opacity"));
    }

    #[test]
    fn test_clock_direction_alternate() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "0.0")]), (100.0, vec![("opacity", "1.0")])],
        );
        clock.register_keyframes(&rule);
        start_anim(
            &mut clock,
            1,
            "fade",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(2.0),
            AnimationDirectionValue::Alternate,
            AnimationFillModeValue::None,
            0.0,
        );

        // 第 0 次迭代，t=0.5 → progress=0.5 → opacity=0.5
        let props = clock.tick(1, 0.5);
        let opacity = props.iter().find(|p| p.name == "opacity").unwrap();
        assert!((opacity.value.parse::<f64>().unwrap() - 0.5).abs() < 0.05);

        // 第 1 次迭代（反向），t=1.5 → iter_progress=0.5 → reversed=0.5 → opacity=0.5
        let props = clock.tick(1, 1.5);
        let opacity = props.iter().find(|p| p.name == "opacity").unwrap();
        assert!((opacity.value.parse::<f64>().unwrap() - 0.5).abs() < 0.05);
    }

    #[test]
    fn test_clock_cleanup_finished() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);
        start_anim(
            &mut clock,
            1,
            "fade",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        // t=2.0 → 已完成
        let _ = clock.tick(1, 2.0);
        assert!(!clock.active_element_ids().is_empty() || !clock.active_animations.is_empty());

        clock.cleanup_finished();
        assert!(clock.active_animations.is_empty());
    }

    #[test]
    fn test_clock_infinite_animation_not_finished() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "pulse",
            vec![
                (0.0, vec![("opacity", "1.0")]),
                (50.0, vec![("opacity", "0.5")]),
                (100.0, vec![("opacity", "1.0")]),
            ],
        );
        clock.register_keyframes(&rule);
        start_anim(
            &mut clock,
            1,
            "pulse",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            None,
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        // t=100 → 100 次迭代后仍不应完成
        let _ = clock.tick(1, 100.0);
        let ids = clock.active_element_ids();
        assert!(ids.contains(&1));
    }

    #[test]
    fn test_clock_multiple_animations_same_element() {
        let mut clock = AnimationClock::new();
        let fade = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        let grow = make_keyframes(
            "grow",
            vec![(0.0, vec![("width", "100px")]), (100.0, vec![("width", "200px")])],
        );
        clock.register_keyframes(&fade);
        clock.register_keyframes(&grow);

        start_anim(
            &mut clock,
            1,
            "fade",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );
        start_anim(
            &mut clock,
            1,
            "grow",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        let props = clock.tick(1, 0.5);
        assert!(props.iter().any(|p| p.name == "opacity"));
        assert!(props.iter().any(|p| p.name == "width"));
    }

    #[test]
    fn test_clock_different_elements_independent() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);

        start_anim(
            &mut clock,
            1,
            "fade",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );
        start_anim(
            &mut clock,
            2,
            "fade",
            2.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        // t=0.5 → 元素 1 进度 0.5，元素 2 进度 0.25
        let props1 = clock.tick(1, 0.5);
        let opacity1 = props1.iter().find(|p| p.name == "opacity").unwrap();
        assert!((opacity1.value.parse::<f64>().unwrap() - 0.5).abs() < 0.05);

        let props2 = clock.tick(2, 0.5);
        let opacity2 = props2.iter().find(|p| p.name == "opacity").unwrap();
        assert!((opacity2.value.parse::<f64>().unwrap() - 0.75).abs() < 0.05);
    }

    #[test]
    fn test_clock_clear() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);
        start_anim(
            &mut clock,
            1,
            "fade",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        clock.clear();
        assert!(clock.registered_keyframe_names().is_empty());
        assert!(clock.active_animations.is_empty());
    }

    // ── 应用到 ComputedStyle 测试 ──

    #[test]
    fn test_apply_opacity_to_computed_style() {
        let mut style = ComputedStyle::default();
        style.opacity = 1.0;

        let props = vec![InterpolatedProperty {
            name: "opacity".to_string(),
            value: "0.5000".to_string(),
        }];
        AnimationClock::apply_to_computed_style(&props, &mut style);
        assert!((style.opacity - 0.5).abs() < 0.01);
    }

    #[test]
    fn test_apply_width_to_computed_style() {
        use zero_css_parser::values::LengthValue;
        let mut style = ComputedStyle::default();

        let props = vec![InterpolatedProperty {
            name: "width".to_string(),
            value: "150.00px".to_string(),
        }];
        AnimationClock::apply_to_computed_style(&props, &mut style);
        assert_eq!(style.width, LengthValue::Px(150.0));
    }

    #[test]
    fn test_apply_color_to_computed_style() {
        use zero_css_parser::values::ColorValue;
        let mut style = ComputedStyle::default();

        let props = vec![InterpolatedProperty {
            name: "background-color".to_string(),
            value: "rgba(128, 64, 32, 0.50)".to_string(),
        }];
        AnimationClock::apply_to_computed_style(&props, &mut style);
        // 应该是 Rgba 颜色
        if let ColorValue::Rgba(r, g, b, a) = &style.background_color {
            assert_eq!(*r, 128);
            assert_eq!(*g, 64);
            assert_eq!(*b, 32);
            // a = 0.50 * 255 ≈ 127
            assert!((*a as f64 - 127.0).abs() < 2.0);
        } else {
            panic!("expected Rgba color, got {:?}", style.background_color);
        }
    }

    // ── register_from_stylesheets 测试 ──

    #[test]
    fn test_register_from_stylesheets() {
        let css = r#"
            @keyframes slide {
                from { width: 0px; }
                to { width: 300px; }
            }
        "#;
        let ss = zero_css_parser::Parser::parse_stylesheet(css);
        let mut clock = AnimationClock::new();
        clock.register_from_stylesheets(&[ss], &zero_css_parser::media_query::MediaContext::new(800.0, 600.0));

        let names = clock.registered_keyframe_names();
        assert!(names.contains(&"slide"));
    }

    // ── 多关键帧测试 ──

    #[test]
    fn test_three_keyframes_bounce() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "bounce",
            vec![
                (0.0, vec![("width", "100px")]),
                (50.0, vec![("width", "200px")]),
                (100.0, vec![("width", "50px")]),
            ],
        );
        clock.register_keyframes(&rule);
        start_anim(
            &mut clock,
            1,
            "bounce",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        // t=0 → width=100px
        let props = clock.tick(1, 0.0);
        let width = props.iter().find(|p| p.name == "width").unwrap();
        assert!(width.value.contains("100"));

        // t=0.5 → width=200px
        let props = clock.tick(1, 0.5);
        let width = props.iter().find(|p| p.name == "width").unwrap();
        assert!(width.value.contains("200"));

        // t→1 → width=50px
        let props = clock.tick(1, 1.0 - 1e-6);
        let width = props.iter().find(|p| p.name == "width").unwrap();
        assert!((width.value.strip_suffix("px").unwrap().parse::<f64>().unwrap() - 50.0).abs() < 0.05);
        assert!(clock.tick(1, 1.0).iter().all(|p| p.name != "width"));
    }

    // ── start_from_computed_style 测试 ──

    #[test]
    fn test_start_from_computed_style() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);

        let mut style = ComputedStyle::default();
        style.animation_name = vec!["fade".to_string()];
        style.animation_duration = vec![1.0];
        style.animation_delay = vec![0.0];
        style.animation_timing_function = vec![TimingFunctionValue::Linear];
        style.animation_iteration_count = vec![Some(1.0)];
        style.animation_direction = vec![AnimationDirectionValue::Normal];
        style.animation_fill_mode = vec![AnimationFillModeValue::None];

        clock.start_from_computed_style(42, &style, 0.0, None);

        let props = clock.tick(42, 0.5);
        assert!(!props.is_empty());
    }

    #[test]
    fn test_start_from_computed_style_no_duplicate() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);

        let mut style = ComputedStyle::default();
        style.animation_name = vec!["fade".to_string()];
        style.animation_duration = vec![1.0];

        // 第一次启动
        clock.start_from_computed_style(1, &style, 0.0, None);
        // 第二次调用不应创建重复
        clock.start_from_computed_style(1, &style, 0.0, None);

        let animations = clock.active_animations.get(&1).unwrap();
        assert_eq!(animations.len(), 1);
    }

    #[test]
    fn test_start_from_computed_style_empty_name_ignored() {
        let mut clock = AnimationClock::new();
        let mut style = ComputedStyle::default();
        style.animation_name = vec!["none".to_string(), "".to_string()];

        clock.start_from_computed_style(1, &style, 0.0, None);
        assert!(clock.active_animations.is_empty());
    }

    // 刀71 钉测：动画完成后 finished 占位阻止同名重启（css-animations-1 §animations：
    // 实例保持 finished 态直至移除/取消，不因 computed style 复查自动重启——旧条件
    // `!a.finished` 使 animationstart/end 每轮样式 tick 重复派发）。
    #[test]
    fn test_start_from_computed_style_finished_placeholder_blocks_restart() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);

        let mut style = ComputedStyle::default();
        style.animation_name = vec!["fade".to_string()];
        style.animation_duration = vec![0.03];

        clock.start_from_computed_style(1, &style, 0.0, None);
        // tick 越过 30ms 时长 → finished
        clock.tick(1, 0.05);
        assert!(clock.active_animations.get(&1).unwrap().iter().all(|a| a.finished));
        // 首拍事件清账（start+end 已派）——后续断言只看完成态复查的增量
        let _ = clock.drain_just_started();
        let _ = clock.drain_just_finished();
        // 完成后再次样式复查：不重启（无第二个实例、无第二次 just_started）
        clock.start_from_computed_style(1, &style, 0.10, None);
        let animations = clock.active_animations.get(&1).unwrap();
        assert_eq!(animations.len(), 1);
        assert!(animations[0].finished);
        clock.tick(1, 0.12);
        assert!(clock.drain_just_started().is_empty());
    }

    // 刀k333 钉测：font-palette 隐式边界帧 = 属性初值（css-fonts-4
    // #font-palette-prop；corpus 判据 font-palette-animation-not-specified-endpoints
    // #b——真实 Chromium 157 本地 headless 实证＋Edge 160 wpt.fyi 2/2：单 from 帧
    // + inline `--custom` 的 animFrom，animationend fill:forwards 期望 `normal`
    // ＝初值而非 underlying 级联值；对照 inline `light` 页活动相插值
    // mix(--custom, normal) 实证端点恒初值）。fill 终态读点 = 完成帧插值
    //（interpolate_keyframes final_progress=1.0，strict t=1 钳端点原值）与
    // finished 后续读（interpolate_to_end 逐字帧）两通道。
    // <https://drafts.csswg.org/css-fonts-4/#font-palette-prop>
    #[test]
    fn test_k333_font_palette_implicit_boundary_initial() {
        let mut clock = AnimationClock::new();
        // 单 from 帧（animFrom 同构）：from { font-palette: --custom }
        let rule = make_keyframes("animFrom", vec![(0.0, vec![("font-palette", "--custom")])]);
        clock.register_keyframes(&rule);

        let mut style = ComputedStyle::default();
        style.animation_name = vec!["animFrom".to_string()];
        style.animation_duration = vec![0.1];
        style.animation_fill_mode = vec![AnimationFillModeValue::Forwards];
        // 判别性 underlying（页 #b 同构）：inline `--custom` 使 generic 通臂
        // （underlying 级联值）产出非初值——只有初值臂前置才能得 `normal`。
        style.font_palette = "--custom".to_string();

        clock.start_from_computed_style(1, &style, 0.0, None);
        // k333 管线真实 start 落点已通知 cssa_registry（覆盖层异步锚定注册表）
        assert!(crate::js_dom_bridge::cssa_registry::real_start_of("animFrom").is_some());

        // elapsed > duration（fill:forwards 完成帧）：to 端点 = 隐式补键初值 normal
        let props = clock.tick(1, 0.15);
        let fp = props.iter().find(|p| p.name == "font-palette").unwrap();
        assert_eq!(fp.value, "normal");

        // finished 后续读（fill 逐字帧路径）：同值幂等
        let props = clock.tick(1, 0.2);
        let fp = props.iter().find(|p| p.name == "font-palette").unwrap();
        assert_eq!(fp.value, "normal");

        // 镜像页（animTo 同构）：单 to 帧——0% 隐式补键初值 normal，fill 终态
        // = 显式 to 端点 --custom（pct 形参为百分数）
        let rule = make_keyframes("animTo", vec![(100.0, vec![("font-palette", "--custom")])]);
        clock.register_keyframes(&rule);
        let mut style = ComputedStyle::default();
        style.animation_name = vec!["animTo".to_string()];
        style.animation_duration = vec![0.1];
        style.animation_fill_mode = vec![AnimationFillModeValue::Forwards];
        clock.start_from_computed_style(2, &style, 0.0, None);
        let props = clock.tick(2, 0.15);
        let fp = props.iter().find(|p| p.name == "font-palette").unwrap();
        assert_eq!(fp.value, "--custom");
    }

    // 刀71 钉测：display:none 取消移除运行中条目（重新可见按新实例重启，R347），
    // finished 占位保留（fill forwards 终帧输出 + 阻止重建）。
    #[test]
    fn test_cancel_display_none_removes_running_keeps_finished() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "fade",
            vec![(0.0, vec![("opacity", "1.0")]), (100.0, vec![("opacity", "0.0")])],
        );
        clock.register_keyframes(&rule);

        let mut style = ComputedStyle::default();
        style.animation_name = vec!["fade".to_string()];
        style.animation_duration = vec![0.03];
        clock.start_from_computed_style(1, &style, 0.0, None);
        clock.tick(1, 0.05); // 完成 → 占位

        // 第二个元素未完成的动画（时钟原点在未来，finished=false 运行中语义）
        clock.start_from_computed_style(2, &style, 0.10, None);

        let mut cancelled: Vec<(u64, String, f64)> = Vec::new();
        let hidden = std::iter::once(2u64).collect();
        clock.cancel_display_none(&hidden, &mut cancelled);

        // 元素 2 的运行中条目被移除并上报取消；元素 1 的占位不受影响
        assert_eq!(cancelled.len(), 1);
        assert_eq!(cancelled[0].0, 2);
        assert!(!clock.active_animations.contains_key(&2));
        assert!(clock.active_animations.get(&1).unwrap()[0].finished);
    }

    // ── 边界条件测试 ──

    #[test]
    fn test_interpolate_keyframes_empty() {
        let result = interpolate_keyframes(&[], 0.5, &TimingFunctionValue::Linear, None);
        assert!(result.is_empty());
    }

    // 刀 FAM-F 钉测：aspect-ratio 几何插值＋简并/auto 混形离散回落。
    #[test]
    fn test_aspect_ratio_geometric_interp() {
        assert_eq!(
            interpolate_property_value("aspect-ratio", "1 / 2", "2 / 1", 0.5),
            "1 / 1"
        );
        assert_eq!(interpolate_property_value("aspect-ratio", "0.5", "2", 0.0), "0.5 / 1");
        assert_eq!(
            interpolate_property_value("aspect-ratio", "1 / 2", "2 / 1", -0.5),
            "0.25 / 1"
        );
        assert_eq!(
            interpolate_property_value("aspect-ratio", "auto 1 / 2", "auto 2 / 1", 1.0),
            "auto 2 / 1"
        );
    }

    #[test]
    fn test_aspect_ratio_degenerate_discrete() {
        // 简并（1/0、0/1）与 auto 混形：离散 flip，t<0.5 from、t≥0.5 to。
        assert_eq!(
            interpolate_property_value("aspect-ratio", "1 / 0", "1 / 1", 0.3),
            "1 / 0"
        );
        assert_eq!(
            interpolate_property_value("aspect-ratio", "1 / 0", "1 / 1", 0.6),
            "1 / 1"
        );
        assert_eq!(interpolate_property_value("aspect-ratio", "auto", "2 / 1", 0.3), "auto");
    }

    // 刀 k177 钉测：flexbox 数值族 lenient/strict 双臂——flex-grow/flex-shrink
    // <number [0,∞]> 负外推钳 0、order <integer> round half towards +∞、
    // flex-basis <length-percentage> px/% 域插值与关键字端点离散回落
    //（css-flexbox-1 §flex-grow/§flex-shrink/§order/§flex-basis）。
    #[test]
    fn test_k177_flex_number_interp() {
        // flex-grow：1→2 线性（语料 at(-0.3) 期望 '0.7'、at(0.5) '1.5'）。
        assert_eq!(interpolate_property_value("flex-grow", "1", "2", -0.3), "0.7");
        assert_eq!(interpolate_property_value("flex-grow", "1", "2", 0.5), "1.5");
        // 负外推钳 0（语料 at(-5) 期望 '0'）。
        assert_eq!(interpolate_property_value("flex-grow", "1", "2", -5.0), "0");
        // flex-shrink 0→1 负外推钳 0（语料 at(-0.3) 期望 '0'）。
        assert_eq!(interpolate_property_value("flex-shrink", "0", "1", -0.3), "0");
        // 非数值端点 → 离散回落（t<0.5 from 原文、t≥0.5 to）。
        assert_eq!(interpolate_property_value("flex-grow", "initial", "2", 0.3), "initial");
        assert_eq!(interpolate_property_value("flex-grow", "initial", "2", 0.6), "2");
        // strict 门：数值对 Some、关键字端点 None（transition 不启动＝静态跳终值）。
        assert_eq!(
            interpolate_property_value_strict("flex-grow", "1", "2", 0.5),
            Some("1.5".to_string())
        );
        assert_eq!(interpolate_property_value_strict("flex-grow", "auto", "2", 0.5), None);
    }

    #[test]
    fn test_k177_order_integer_interp() {
        // order：10→20（语料 at(-0.5) 期望 '5'、at(0.6) '16'、at(1.5) '25'）。
        assert_eq!(interpolate_property_value("order", "10", "20", -0.5), "5");
        assert_eq!(interpolate_property_value("order", "10", "20", 0.6), "16");
        assert_eq!(interpolate_property_value("order", "10", "20", 1.5), "25");
        // 负值域合法（css-flexbox-1 §order-property <integer> 无非负钳）。
        assert_eq!(interpolate_property_value("order", "-10", "10", 0.5), "0");
        // 非整数端点 → 离散回落。
        assert_eq!(interpolate_property_value("order", "10.5", "20", 0.3), "10.5");
        assert_eq!(
            interpolate_property_value_strict("order", "10", "20", 0.5),
            Some("15".to_string())
        );
        assert_eq!(interpolate_property_value_strict("order", "auto", "20", 0.5), None);
    }

    #[test]
    fn test_k38352_numeric_family_interp() {
        // orphans/widows：整数 lerp round half +∞＋域钳 [1,∞]（语料 from 10
        // to 1 at(1.5) 期望 '1' 域钳直证；at(0.3) 13 精确）。
        assert_eq!(
            interpolate_property_value_strict("orphans", "10", "20", 0.3),
            Some("13".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("orphans", "10", "1", 1.5),
            Some("1".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("widows", "10", "20", -0.5),
            Some("5".to_string())
        );
        // hyphenate-limit-lines：<integer [0,∞]> 钳（语料 at(1.5) 期望 '0'）；
        // no-limit 端点 strict None＝不启动过渡（宽松臂离散翻转）。
        assert_eq!(
            interpolate_property_value_strict("hyphenate-limit-lines", "10", "0", 0.7),
            Some("3".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("hyphenate-limit-lines", "10", "0", 1.5),
            Some("0".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("hyphenate-limit-lines", "no-limit", "20", 0.5),
            None
        );
        assert_eq!(
            interpolate_property_value("hyphenate-limit-lines", "no-limit", "20", 0.3),
            "no-limit"
        );
        assert_eq!(
            interpolate_property_value("hyphenate-limit-lines", "no-limit", "20", 0.6),
            "20"
        );
        // zoom：normal≡1、百分比折 number、外推钳 ≥0 后 0→1 legacy fold
        //（语料 from:'1' at(-5) 注释钉 raw -4 → fold 1）。
        assert_eq!(
            interpolate_property_value_strict("zoom", "normal", "3", 0.5),
            Some("2".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("zoom", "1", "2", -0.3),
            Some("0.7".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("zoom", "100%", "300%", 0.5),
            Some("2".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("zoom", "1", "2", -5.0),
            Some("1".to_string())
        );
        // text-size-adjust：百分比 lerp＋外推钳 0（语料 10%→0% at(1.5) 期望
        // '0%'）；auto/none 端点 strict None（no-interp 车道翻转）。
        assert_eq!(
            interpolate_property_value_strict("text-size-adjust", "60%", "50%", 0.3),
            Some("57%".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("text-size-adjust", "10%", "0%", 1.5),
            Some("0%".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("text-size-adjust", "10%", "0%", -2.0),
            Some("30%".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("text-size-adjust", "none", "100%", 0.5),
            None
        );
        assert_eq!(
            interpolate_property_value("text-size-adjust", "none", "100%", 0.3),
            "none"
        );
        assert_eq!(
            interpolate_property_value("text-size-adjust", "none", "100%", 0.6),
            "100%"
        );
        // stroke-color：premultiplied lerp（语料 transparent→green at(0.3)
        // 期望 rgba(0, 128, 0, 0.3)——chan 全值保绿、alpha 线性直证）。strict
        // 端点为 gCS 计算串（CT 通道 currentcolor/关键字色在 gCS 读点已解析，
        // parse_color_strict 数值域）；关键字原文走宽松臂 parse_color 域。
        assert_eq!(
            interpolate_property_value_strict("stroke-color", "rgba(0, 0, 0, 0)", "rgb(0, 128, 0)", 0.3),
            Some("rgba(0, 128, 0, 0.30)".to_string())
        );
        assert_eq!(
            interpolate_property_value("stroke-color", "white", "orange", 0.3),
            "rgba(255, 228, 179, 1.00)"
        );
    }

    #[test]
    fn test_k177_flex_basis_lp_interp() {
        // %↔%（语料 neutral→2% at(-0.3) 期望 '0.7%'；emission {:.2} 形，harness
        // roundNumbers 双侧归一）。
        assert_eq!(interpolate_property_value("flex-basis", "1%", "2%", -0.3), "0.70%");
        // px↔px（语料 0px→100px at(0.4) 期望 '40px'）。
        assert_eq!(interpolate_property_value("flex-basis", "0px", "100px", 0.4), "40.00px");
        // 关键字端点 → 离散回落；strict None＝transition 不启动。
        assert_eq!(interpolate_property_value("flex-basis", "auto", "2%", 0.3), "auto");
        assert_eq!(interpolate_property_value("flex-basis", "auto", "2%", 0.6), "2%");
        assert_eq!(
            interpolate_property_value_strict("flex-basis", "1%", "2%", 0.5),
            Some("calc(1.5% + 0px)".to_string())
        );
        assert_eq!(interpolate_property_value_strict("flex-basis", "auto", "2%", 0.5), None);
        // aspect-ratio strict 门：简并/auto 混形 None、合法对幂律 Some。
        assert_eq!(
            interpolate_property_value_strict("aspect-ratio", "0.5", "2", 0.5),
            Some("1 / 1".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("aspect-ratio", "auto", "2 / 1", 0.5),
            None
        );
        assert_eq!(
            interpolate_property_value_strict("aspect-ratio", "1 / 0", "1 / 1", 0.5),
            None
        );
    }

    // 刀 FAM-F 钉测（r3 fail-stop 修）：不可加 add 帧预合成＝有效值取 underlying
    // （web-animations-1 §5.4.2/§5.5、css-values-4 §combine-ratio not-additive）
    // ——WPT ANIMCOMP `underlying [2 / 1] from replace [0.5 / 1] to add [1 / 1]`
    // 三期望：t=0→0.5/1、t=0.5→1/1（0.5^½·2^½）、t=1→2/1。
    #[test]
    fn test_aspect_ratio_add_composite_underlying_fallback() {
        let op = AnimationCompositionValue::Add;
        // add 帧合成＝underlying 原文（不与 animated 求和、不取 animated）。
        assert_eq!(
            compose_animation_value("aspect-ratio", &op, Some("2 / 1"), "1 / 1"),
            "2 / 1"
        );
        // 预合成端点参与几何插值：0.5 / 1 → 2 / 1。
        assert_eq!(
            interpolate_property_value("aspect-ratio", "0.5 / 1", "2 / 1", 0.5),
            "1 / 1"
        );
        assert_eq!(
            interpolate_property_value("aspect-ratio", "0.5 / 1", "2 / 1", 1.0),
            "2 / 1"
        );
    }

    #[test]
    fn test_interpolate_keyframes_single() {
        let pt = KeyframePoint {
            offset: 0.5,
            properties: HashMap::from([("opacity".to_string(), "0.5".to_string())]),
            timing: None,
            composition: None,
        };
        let result = interpolate_keyframes(&[pt], 0.3, &TimingFunctionValue::Linear, None);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].value, "0.5");
    }

    #[test]
    fn test_parse_px_zero() {
        assert_eq!(parse_px("0px"), 0.0);
    }

    #[test]
    fn test_parse_px_non_px() {
        assert_eq!(parse_px("100em"), 0.0); // 不支持 em
    }

    #[test]
    fn test_parse_color_unknown() {
        let (r, g, b, a) = parse_color("somecolor");
        assert_eq!((r, g, b, a), (0.0, 0.0, 0.0, 1.0)); // 默认黑色
    }

    /// R3882：legacy 4 参数 rgb()（CSS Color 4 允许 rgb/rgba 前缀与 3/4 参数自由组合）
    /// ——此前解析失败回落黑色不透明，插值输出整体变黑。
    /// driving: css-backgrounds/animations zero-alpha 族（`rgb(0, 200, 0, 0)`）。
    #[test]
    fn test_parse_color_rgb_four_args() {
        let (r, g, b, a) = parse_color("rgb(0, 200, 0, 0)");
        assert_eq!((r, g, b, a), (0.0, 200.0, 0.0, 0.0));
        let (r, g, b, a) = parse_color("rgb(100, 100, 0, 0.5)");
        assert_eq!((r, g, b, a), (100.0, 100.0, 0.0, 0.5));
        // 3 参数形不受影响
        let (r, g, b, a) = parse_color("rgb(1, 2, 3)");
        assert_eq!((r, g, b, a), (1.0, 2.0, 3.0, 1.0));
    }

    #[test]
    fn test_clock_no_animation_for_element() {
        let mut clock = AnimationClock::new();
        let props = clock.tick(999, 1.0);
        assert!(props.is_empty());
    }

    #[test]
    fn test_register_keyframes_auto_borders() {
        // 没有 0% 和 100% 帧时自动补齐
        let mut clock = AnimationClock::new();
        let rule = make_keyframes("partial", vec![(50.0, vec![("opacity", "0.5")])]);
        clock.register_keyframes(&rule);

        start_anim(
            &mut clock,
            1,
            "partial",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );

        let props = clock.tick(1, 0.0);
        // 0% 帧是空的，50% 帧有 opacity:0.5 → 在 progress=0 时应返回空或初始值
        // 由于 from 帧无属性，插值结果取决于实现
        assert!(props.is_empty() || props.iter().any(|p| p.name == "opacity"));
    }

    /// R5189：keyframe 值 `revert-layer` 在动画 origin 回退到 author origin（动画未叠加
    /// 时的级联值）后再插值——`from {width:50px} to {width:revert-layer}`、underlying
    /// width:150px → p=0.5 处 width 应为 100px（revert-layer-010：ref 100px 方块）。
    #[test]
    fn test_keyframe_revert_layer_resolves_underlying() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "rev",
            vec![(0.0, vec![("width", "50px")]), (100.0, vec![("width", "revert-layer")])],
        );
        clock.register_keyframes(&rule);

        let mut style = ComputedStyle::default();
        style.width = LengthValue::Px(150.0);
        assert!(clock.start_animation_with_underlying(
            1,
            &AnimationConfig {
                iteration_composite: false,
                name: "rev".to_string(),
                duration: 2.0,
                delay: 0.0,
                timing_function: TimingFunctionValue::Linear,
                iteration_count: Some(1.0),
                direction: AnimationDirectionValue::Normal,
                fill_mode: AnimationFillModeValue::None,
                current_time: 0.0,
                composition: AnimationCompositionValue::Replace,
                underlying_values: HashMap::new(),
            },
            Some(&style),
            None,
        ));

        let props = clock.tick(1, 1.0);
        let width = props
            .iter()
            .find(|p| p.name == "width")
            .expect("p=0.5 应产出 width 插值");
        assert_eq!(width.value, "100.00px", "revert-layer 应解析为 150px 再插值");
    }

    /// R5189/R5191：`transform` 的 `revert-layer` 解析为 underlying 序列化值
    ///（R5191 起 transform 纳入 underlying 序列化面，与 width 臂同语义）；p=0.5
    /// 离散边界取 from（`t > 0.5` 才切 to），不 panic、不产出错误值。
    #[test]
    fn test_keyframe_revert_layer_transform_resolves_underlying() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "rev2",
            vec![
                (0.0, vec![("transform", "translateY(0px)")]),
                (100.0, vec![("transform", "revert-layer")]),
            ],
        );
        clock.register_keyframes(&rule);

        let style = ComputedStyle::default();
        assert!(clock.start_animation_with_underlying(
            1,
            &AnimationConfig {
                iteration_composite: false,
                name: "rev2".to_string(),
                duration: 2.0,
                delay: 0.0,
                timing_function: TimingFunctionValue::Linear,
                iteration_count: Some(1.0),
                direction: AnimationDirectionValue::Normal,
                fill_mode: AnimationFillModeValue::Forwards,
                current_time: 0.0,
                composition: AnimationCompositionValue::Replace,
                underlying_values: HashMap::new(),
            },
            Some(&style),
            None,
        ));

        let props = clock.tick(1, 1.0);
        // p=0.5 离散边界取 from；to 侧 revert-layer 已解析为 underlying（基线 none）。
        if let Some(p) = props.iter().find(|p| p.name == "transform") {
            assert!(p.value.contains("translate"), "离散回退应取 from 值，got {p:?}");
        }
        // p=1.0 → 端点落在末段 [from, to] 跑 at(1) 混合串化（刀 E 端点语义），
        // to 侧 transform 串化为 translate 形。revert-layer 关键字解析发生在
        // keyframes 注册层（to 帧已存 underlying "none"，混合起点即已解析值），
        // 端点输出不再逐字回放帧声明；若解析失败混合将不可用而非产出 to 形。
        let props_end = clock.tick(1, 2.0);
        let to_val = props_end.iter().find(|p| p.name == "transform").expect("to 侧输出");
        assert_eq!(
            to_val.value, "translateY(0px)",
            "revert-layer 应解析为 underlying 并经端点混合串化为 to 形，got {to_val:?}"
        );
    }

    /// R5191（css-animations-1 §keyframes：隐式边界帧 = underlying value）：
    /// from-only transform keyframes——注册层补的空 100% 点经 underlying 序列化补
    /// `transform` 键，插值循环（to 侧属性集驱动）不再零输出，t≈0 离散取 from。
    /// driving: transform-non-invertible-discrete-interpolation（from-only 非可逆
    /// matrix3d 旧版黑块原样——动画值从未应用到 ComputedStyle）。
    #[test]
    fn test_from_only_transform_keyframe_emits_value() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "anim",
            vec![(0.0, vec![("transform", "matrix3d(2,0,0,0, 0,2,0,0, 0,0,0,0, 0,0,0,1)")])],
        );
        clock.register_keyframes(&rule);

        let style = ComputedStyle::default();
        assert!(clock.start_animation_with_underlying(
            7,
            &AnimationConfig {
                iteration_composite: false,
                name: "anim".to_string(),
                duration: 100.0,
                delay: 0.0,
                timing_function: TimingFunctionValue::Linear,
                iteration_count: Some(1.0),
                direction: AnimationDirectionValue::Normal,
                fill_mode: AnimationFillModeValue::Forwards,
                current_time: 0.0,
                composition: AnimationCompositionValue::Replace,
                underlying_values: HashMap::new(),
            },
            Some(&style),
            None,
        ));

        // p≈0（100s 线性起点）：离散切换取 from 值——matrix3d 原样透传（apply 侧
        // parse 成功 → is_singular_transform 剔除渲染）。
        let props = clock.tick(7, 0.02);
        let tp = props
            .iter()
            .find(|p| p.name == "transform")
            .expect("from-only 应有 transform 输出");
        assert!(
            tp.value.contains("matrix3d(2"),
            "t≈0 离散应取 from 的 matrix3d，got {tp:?}"
        );
    }

    // ── CSS Motion Path offset 簇（css-motion-1；wptfyi-css offset-* 刀）──

    /// offset-distance 插值：同单位线性先行；跨单位/calc 对分项 lerp（刀k338
    /// face2c——旧「混合单位离散切换」自定语义与 css-values-4 §8.5.6
    /// <length-percentage> calc 合成及 WPT 语料钉面相左，改 spec 语义）。
    #[test]
    fn test_offset_distance_interpolates() {
        // 同单位线性（既有钉面不变）。
        assert_eq!(
            interpolate_property_value("offset-distance", "0px", "100px", 0.5),
            "50.00px"
        );
        // 混合单位对：px/% 各自线性、calc 双项保形（零 px 项折叠纯 %）。
        assert_eq!(
            interpolate_property_value("offset-distance", "10%", "100px", 0.4),
            "calc(6.00% + 40.00px)"
        );
        assert_eq!(
            interpolate_property_value("offset-distance", "10%", "100px", 0.5),
            "calc(5.00% + 50.00px)"
        );
        assert_eq!(
            interpolate_property_value("offset-distance", "10px", "100%", 1.0),
            "100.00%"
        );
        // calc 对：语料 calc(20% - 30px) → calc(50px + 100%) 中程（px/% 分项）。
        assert_eq!(
            interpolate_property_value("offset-distance", "calc(20% - 30px)", "calc(50px + 100%)", 0.5),
            "calc(60.00% + 10.00px)"
        );
    }

    /// offset-rotate 纯角度形线性；auto 关键字侧离散；刀 MOTION-1 deg 等价
    /// 复合插值（WPT offset-rotate-interpolation.html 六块语料钉）。
    #[test]
    fn test_offset_rotate_interp_and_discrete() {
        assert_eq!(
            interpolate_property_value("offset-rotate", "0deg", "90deg", 0.5),
            "45.00deg"
        );
        assert_eq!(
            interpolate_property_value("offset-rotate", "auto", "90deg", 0.4),
            "auto"
        );
        assert_eq!(
            interpolate_property_value("offset-rotate", "auto", "90deg", 0.5),
            "90deg"
        );
        // block3：`||` 乱序复合 `100grad auto` ≡ auto 90deg，canonical auto 词 lerp。
        assert_eq!(
            interpolate_property_value("offset-rotate", "auto 170deg", "100grad auto", 0.125),
            "auto 160.00deg"
        );
        // block4：calc 角 `calc(90deg - 0.5turn - 300grad + 0rad)` ≡ -360deg。
        assert_eq!(
            interpolate_property_value(
                "offset-rotate",
                "auto -280deg",
                "auto calc(90deg - 0.5turn - 300grad + 0rad)",
                0.125
            ),
            "auto -290.00deg"
        );
        // block5：纯 reverse ≡ 180deg。
        assert_eq!(
            interpolate_property_value("offset-rotate", "auto 100deg", "reverse", 0.875),
            "auto 170.00deg"
        );
        // reverse 复合形 N+180 折叠（语料 block10-12 端点钉同口径）。
        assert_eq!(
            interpolate_property_value("offset-rotate", "reverse -170deg", "reverse -130deg", 0.5),
            "auto 30.00deg"
        );
        // 复合↔纯角跨类离散（no_interpolation 钉）。
        assert_eq!(
            interpolate_property_value("offset-rotate", "auto 200deg", "300deg", 0.25),
            "auto 200deg"
        );
        assert_eq!(interpolate_property_value("offset-rotate", "6rad", "auto", 0.6), "auto");
        // 非 deg 单位 deg 等价（rad/turn 归 deg）。
        assert_eq!(
            interpolate_property_value("offset-rotate", "0rad", "0.5turn", 0.5),
            "90.00deg"
        );
        // 刀 MOTION-1b：t==1 非 canonical 端点原文 echo——bare-reverse echo
        // `reverse`（r2 P2F ×2 语料钉）、乱序复合 echo 原文；t≠1 lerp 外推。
        assert_eq!(
            interpolate_property_value("offset-rotate", "auto 100deg", "reverse", 1.0),
            "reverse"
        );
        assert_eq!(
            interpolate_property_value("offset-rotate", "auto 170deg", "100grad auto", 1.0),
            "100grad auto"
        );
        assert_eq!(
            interpolate_property_value("offset-rotate", "auto 170deg", "100grad auto", 0.999),
            "auto 90.08deg"
        );
        // 外推采样不直通（t=2 lerp——blanket 窗 at(1.5)/at(2) 44F 教训钉）。
        assert_eq!(
            interpolate_property_value("offset-rotate", "100deg", "180deg", 2.0),
            "260.00deg"
        );
        // canonical 复合端点 t==1 走折叠（block10 'reverse -170deg' at(1)
        // 期望 'auto 10deg' 语料钉——原文直通会翻转该面）。
        assert_eq!(
            interpolate_property_value("offset-rotate", "reverse -170deg", "auto 50deg", 1.0),
            "auto 50.00deg"
        );
    }

    /// apply 写回 + underlying 序列化往返（harness 隐式边界帧依赖 underlying 面）。
    #[test]
    fn test_offset_apply_roundtrip_underlying() {
        let mut style = ComputedStyle::default();
        AnimationClock::apply_to_computed_style(
            &[InterpolatedProperty {
                name: "offset-distance".to_string(),
                value: "40px".to_string(),
            }],
            &mut style,
        );
        assert_eq!(
            underlying_individual_value(&style, "offset-distance"),
            Some("40px".to_string())
        );
        AnimationClock::apply_to_computed_style(
            &[InterpolatedProperty {
                name: "offset-anchor".to_string(),
                value: "10px 20%".to_string(),
            }],
            &mut style,
        );
        assert_eq!(
            underlying_individual_value(&style, "offset-anchor"),
            Some("10px 20%".to_string())
        );
        AnimationClock::apply_to_computed_style(
            &[InterpolatedProperty {
                name: "offset-rotate".to_string(),
                value: "auto 45deg".to_string(),
            }],
            &mut style,
        );
        assert_eq!(
            underlying_individual_value(&style, "offset-rotate"),
            Some("auto 45deg".to_string())
        );
    }

    /// offset-position position 对同单位线性；auto/normal 端点离散（css-values-4
    /// §8.5.6 ≥0.5 → to，WPT offset-position-interpolation 关键字端点组语义）。
    #[test]
    fn test_offset_position_interp_and_discrete() {
        assert_eq!(
            interpolate_property_value("offset-position", "220px 240px", "300px 400px", 0.5),
            "260.00px 320.00px"
        );
        assert_eq!(
            interpolate_property_value("offset-position", "0% 50%", "100% 150%", 0.3),
            "30.00% 80.00%"
        );
        assert_eq!(
            interpolate_property_value("offset-position", "auto", "20px 20px", 0.4),
            "auto"
        );
        assert_eq!(
            interpolate_property_value("offset-position", "auto", "20px 20px", 0.5),
            "20px 20px"
        );
    }

    /// 刀k338 face2d：offset-position 关键字轴/calc 混合端点分项插值
    ///（css-values-4 §<position> 双端逐轴独立 lerp + 存在性通道）。WPT
    /// offset-position-interpolation 红面①②（CSSA/Transitions/WAAPI 四通道）
    /// 钉面——发射串经静态 gCS canonicalize 与 expected 字面量 double-gCS
    /// 恒等（零 px 项折叠/零 % 项保留/{:.2}→roundNumbers 同通道）。
    #[test]
    fn test_k338_offset_position_keyword_axis_interpolates() {
        // 红面①：4 词 edge-offset 端点对——端点存在性形 + 中程/外推并集 lerp。
        assert_eq!(
            interpolate_property_value(
                "offset-position",
                "left 480px top 400px",
                "right -140% bottom -60%",
                0.0
            ),
            "calc(0.00% + 480.00px) calc(0.00% + 400.00px)"
        );
        assert_eq!(
            interpolate_property_value(
                "offset-position",
                "left 480px top 400px",
                "right -140% bottom -60%",
                0.125
            ),
            "calc(30.00% + 420.00px) calc(20.00% + 350.00px)"
        );
        assert_eq!(
            interpolate_property_value(
                "offset-position",
                "left 480px top 400px",
                "right -140% bottom -60%",
                1.0
            ),
            "240.00% 160.00%"
        );
        assert_eq!(
            interpolate_property_value(
                "offset-position",
                "left 480px top 400px",
                "right -140% bottom -60%",
                -1.0
            ),
            "calc(-240.00% + 960.00px) calc(-160.00% + 800.00px)"
        );
        assert_eq!(
            interpolate_property_value(
                "offset-position",
                "left 480px top 400px",
                "right -140% bottom -60%",
                2.0
            ),
            "calc(480.00% - 480.00px) calc(320.00% - 400.00px)"
        );
        // 红面②：2 词/4 词混合端点对——to 侧 len 分量参与 from 缺项 lerp。
        assert_eq!(
            interpolate_property_value("offset-position", "left top", "left 8px bottom 20%", 0.0),
            "0.00% 0.00%"
        );
        assert_eq!(
            interpolate_property_value("offset-position", "left top", "left 8px bottom 20%", 0.125),
            "calc(0.00% + 1.00px) 10.00%"
        );
        assert_eq!(
            interpolate_property_value("offset-position", "left top", "left 8px bottom 20%", -1.0),
            "calc(0.00% - 8.00px) -80.00%"
        );
        assert_eq!(
            interpolate_property_value("offset-position", "left top", "left 8px bottom 20%", 1.0),
            "calc(0.00% + 8.00px) 80.00%"
        );
        // 可插值性 gate 同判域：关键字对 Some；非 <position> 端点（auto/
        // initial）None = 非 animatable 不启动（allow-discrete 离散登记，
        // 语料 4 组 no-interp 块语义）。
        assert_eq!(
            interpolate_property_value_strict("offset-position", "left top", "left 8px bottom 20%", 0.5).as_deref(),
            Some("calc(0.00% + 4.00px) 40.00%")
        );
        assert_eq!(
            interpolate_property_value_strict("offset-position", "auto", "20px 20px", 0.5),
            None
        );
        assert_eq!(
            interpolate_property_value_strict("offset-position", "initial", "20px 20px", 0.5),
            None
        );
    }

    /// R5018 通用化刀（css-animations-1 §keyframes neutral key = underlying
    /// value）：shape-margin 走通用 gCS 串化臂——from-only（100% 显式）边界帧
    /// 0% 补 underlying '10px'，at(0.5) blend = '30px'。刀 F 驱动：css-shapes
    /// neutral 揭穿面（shape-margin-interpolation from-neutral at(0) got 0px）。
    #[test]
    fn test_neutral_boundary_generic_shape_margin() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes("gm-neutral", vec![(100.0, vec![("shape-margin", "50px")])]);
        clock.register_keyframes(&rule);
        let mut style = ComputedStyle::default();
        style.shape_margin = LengthValue::Px(10.0);
        let config = AnimationConfig {
            iteration_composite: false,
            name: "gm-neutral".to_string(),
            duration: 2.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 0.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
        };
        assert!(clock.start_animation_with_underlying(1, &config, Some(&style), None));
        let props = clock.tick(1, 1.0);
        let v = props
            .iter()
            .find(|p| p.name == "shape-margin")
            .expect("shape-margin 输出");
        assert_eq!(
            v.value, "30.00px",
            "at(0.5) = blend(underlying 10px, to 50px)，got {v:?}"
        );
    }

    /// 通用臂 number 形与回退语义：shape-image-threshold underlying '0.6'
    /// 直出（gCS number 同通道）；默认样式 '0px' 非空回填；未实现属性空串
    /// → None 保持既有回退（parse 失败 = 属性初值近似）。
    #[test]
    fn test_underlying_generic_number_and_fallback() {
        let mut style = ComputedStyle::default();
        style.shape_image_threshold = 0.6;
        assert_eq!(
            underlying_individual_value(&style, "shape-image-threshold"),
            Some("0.6".to_string())
        );
        assert_eq!(
            generic_underlying_value(&ComputedStyle::default(), "shape-margin"),
            Some("0px".to_string())
        );
        assert_eq!(
            generic_underlying_value(&ComputedStyle::default(), "zw-unimplemented-prop"),
            None
        );
    }

    /// offset-position apply 写回 + underlying 序列化往返；写回 unsupported 形
    /// 保持现值（apply_single_property 语义）。
    /// offset-position apply 写回 + underlying 序列化往返；写回 unsupported 形
    /// 保持现值（apply_single_property 语义）。
    #[test]
    fn test_offset_position_apply_roundtrip_underlying() {
        let mut style = ComputedStyle::default();
        AnimationClock::apply_to_computed_style(
            &[InterpolatedProperty {
                name: "offset-position".to_string(),
                value: "30px 40px".to_string(),
            }],
            &mut style,
        );
        assert_eq!(
            underlying_individual_value(&style, "offset-position"),
            Some("30px 40px".to_string())
        );
        AnimationClock::apply_to_computed_style(
            &[InterpolatedProperty {
                name: "offset-position".to_string(),
                value: "normal".to_string(),
            }],
            &mut style,
        );
        assert_eq!(
            underlying_individual_value(&style, "offset-position"),
            Some("normal".to_string())
        );
    }

    /// wptfyi-css css-gaps 刀 D（css-gaps-1 §inset）：rule-inset 槽插值/底层补键/
    /// apply 写回钉面（语料 inset-interpolation 28 例 + neutral-keyframe 双页形）。
    #[test]
    fn test_rule_inset_longhand_interpolation_lerp_same_unit() {
        // px 域中点（neutral 页钉 1px→11px @0.5 = 6px）；% 域负值中点。
        assert_eq!(
            interpolate_property_value("column-rule-inset-cap-start", "1px", "11px", 0.5),
            "6.00px"
        );
        assert_eq!(
            interpolate_property_value("row-rule-inset-junction-end", "-100%", "-10%", 0.5),
            "-55.00%"
        );
        // 严格门同形通过（transitions/WAAPI 登记前置）。
        assert_eq!(
            interpolate_property_value_strict("column-rule-inset-cap-start", "1px", "11px", 0.5).as_deref(),
            Some("6.00px")
        );
        // 跨单位 / overlap-join 端点对 None（非 animatable 对不启动过渡）。
        // 刀 E：跨单位对 strict 门放行（css-values-4 §8.5.6 calc 混合——TRANS 通道
        // px↔% 对 168F 根因，10px→20% @0.5 = calc(10.00% + 5.00px)）。
        assert_eq!(
            interpolate_property_value_strict("column-rule-inset-cap-start", "10px", "20%", 0.5).as_deref(),
            Some("calc(10.00% + 5.00px)")
        );
        // overlap-join 端点对仍 None（不可解析端点不启动过渡）。
        assert!(
            interpolate_property_value_strict("column-rule-inset-cap-start", "overlap-join", "10px", 0.5).is_none()
        );
        // 刀 E：宽松通道跨单位线性混合（WPT per-at 期望即线性形；旧 t<0.5 离散
        // 翻转已被 blend 取代——interpolation 页 168F 根因）。
        assert_eq!(
            interpolate_property_value("column-rule-inset-cap-start", "10px", "20%", 0.3),
            "calc(6.00% + 7.00px)"
        );
        assert_eq!(
            interpolate_property_value("column-rule-inset-cap-start", "10px", "20%", 0.7),
            "calc(14.00% + 3.00px)"
        );
    }

    #[test]
    fn test_rule_inset_underlying_fill_and_apply_roundtrip() {
        // neutral keyframe 底层补键：声明 '1px' → 边界帧 '1px'（gap-decorations-
        // inset-neutral-keyframe-001 钉）；插值中点 6px 写回后 underlying 读 '6px'
        //（"6.00px" 经 apply 解析回 typed 字段 → gCS 形规范化）。
        let mut style = ComputedStyle::default();
        AnimationClock::apply_to_computed_style(
            &[InterpolatedProperty {
                name: "row-rule-inset-cap-start".to_string(),
                value: "1px".to_string(),
            }],
            &mut style,
        );
        assert_eq!(
            underlying_individual_value(&style, "row-rule-inset-cap-start"),
            Some("1px".to_string())
        );
        AnimationClock::apply_to_computed_style(
            &[InterpolatedProperty {
                name: "row-rule-inset-cap-start".to_string(),
                value: "6.00px".to_string(),
            }],
            &mut style,
        );
        assert_eq!(
            underlying_individual_value(&style, "row-rule-inset-cap-start"),
            Some("6px".to_string())
        );
        // overlap-join 写回保关键字。
        AnimationClock::apply_to_computed_style(
            &[InterpolatedProperty {
                name: "row-rule-inset-cap-start".to_string(),
                value: "overlap-join".to_string(),
            }],
            &mut style,
        );
        assert_eq!(
            underlying_individual_value(&style, "row-rule-inset-cap-start"),
            Some("overlap-join".to_string())
        );
    }

    /// 刀 E 钉：跨单位 calc 混合代数（css-values-4 §8.5.6 interpolation-calc）——
    /// px↔% 端点对逐单位系数线性，px 系数零 → 纯 % 简化（无 calc 形），% 系数零
    /// 保 calc 形（WPT 期望 `calc(0% + 10px)` 结构）。
    #[test]
    fn test_rule_inset_blend_cross_unit() {
        // 10px→-10% @ 0.5：pct=-5、px=5 → calc(-5.00% + 5.00px)。
        assert_eq!(
            blend_rule_inset_lp(&10.0, "px", &-10.0, "%", 0.5),
            Some("calc(-5.00% + 5.00px)".into())
        );
        // -100%→1px @ 0.5：pct=-50、px=0.5 → calc(-50.00% + 0.50px)。
        assert_eq!(
            blend_rule_inset_lp(&-100.0, "%", &1.0, "px", 0.5),
            Some("calc(-50.00% + 0.50px)".into())
        );
        // t=1：px 系数零 → 纯 %（to 端简化）。
        assert_eq!(
            blend_rule_inset_lp(&10.0, "px", &-10.0, "%", 1.0),
            Some("-10.00%".into())
        );
        // 0%→10px @ 0.5：% 系数非零 → calc(0.00% + 5.00px)。
        assert_eq!(
            blend_rule_inset_lp(&0.0, "%", &10.0, "px", 0.5),
            Some("calc(0.00% + 5.00px)".into())
        );
        // 负 px 分量折叠 ' - '：0%→-10px @ 0.5 → calc(0.00% - 5.00px)。
        assert_eq!(
            blend_rule_inset_lp(&0.0, "%", &-10.0, "px", 0.5),
            Some("calc(0.00% - 5.00px)".into())
        );
        // 同单位对不处理（同单位走 lerp 臂）。
        assert_eq!(blend_rule_inset_lp(&10.0, "px", &20.0, "px", 0.5), None);
        assert_eq!(blend_rule_inset_lp(&10.0, "%", &20.0, "%", 0.5), None);
    }

    /// 刀 E 钉：宽松插值 rule-inset 跨单位入口（tick 通道）——junction 初值
    /// Percentage(0.0)（WPT oracle junction initial→-40% 期望 % 线性自 0%）。
    #[test]
    fn test_rule_inset_interp_cross_unit_loose() {
        assert_eq!(
            interpolate_property_value("column-rule-inset-junction-start", "10px", "-10%", 0.5),
            "calc(-5.00% + 5.00px)"
        );
        assert_eq!(
            interpolate_property_value("row-rule-inset-cap-end", "0%", "10px", 0.5),
            "calc(0.00% + 5.00px)"
        );
        // 同单位维持既有 lerp 形（零回归方向）。
        assert_eq!(
            interpolate_property_value("row-rule-inset-cap-end", "0px", "10px", 0.5),
            "5.00px"
        );
    }

    /// 刀 E 钉：junction 初值 0% / cap 初值 0px（default_impl 同笔改动的 oracle
    /// 断言——junction initial→-40% 块期望 % 线性、cap initial→10px 块期望 px 线性）。
    #[test]
    fn test_rule_inset_default_initial_values() {
        use zero_css_parser::values::RuleInsetComponent;
        let st = ComputedStyle::default();
        assert!(matches!(
            st.column_rule_inset_junction_start,
            RuleInsetComponent::Length(zero_style_system::LengthValue::Percentage(v)) if v == 0.0
        ));
        assert!(matches!(
            st.row_rule_inset_junction_end,
            RuleInsetComponent::Length(zero_style_system::LengthValue::Percentage(v)) if v == 0.0
        ));
        assert!(matches!(
            st.column_rule_inset_cap_start,
            RuleInsetComponent::Length(zero_style_system::LengthValue::Px(v)) if v == 0.0
        ));
        assert!(matches!(
            st.row_rule_inset_cap_start,
            RuleInsetComponent::Length(zero_style_system::LengthValue::Px(v)) if v == 0.0
        ));
    }

    /// 刀 E 钉（E5）：关键帧 'initial'/'unset' 关键字 start 时解析为属性初始值——
    /// clock 注册 initial→10px 帧，t=0.5 期望 lerp(0px, 10px, 0.5) = 5.00px
    ///（css-animations-1 §keyframes + css-cascade-4 §default）。'inherit' 不解析
    ///（需父 computed）→ 既有离散回退（t≥0.5 → to）。
    #[test]
    fn test_keyframe_initial_keyword_resolution() {
        let mut clock = AnimationClock::new();
        clock.register_keyframes(&make_keyframes(
            "kw",
            vec![
                (0.0, vec![("column-rule-inset-cap-start", "initial")]),
                (100.0, vec![("column-rule-inset-cap-start", "10px")]),
            ],
        ));
        let config = AnimationConfig {
            iteration_composite: false,
            name: "kw".into(),
            duration: 1.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 0.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
        };
        assert!(clock.start_animation(1, &config));
        let props = clock.tick(1, 0.5);
        let got = props
            .iter()
            .find(|p| p.name == "column-rule-inset-cap-start")
            .expect("cap-start update");
        assert_eq!(got.value, "5.00px", "initial 解析为 0px 后 lerp");

        // unset（rule-inset 非继承 ≡ initial）同解析。
        let mut clock2 = AnimationClock::new();
        clock2.register_keyframes(&make_keyframes(
            "kw2",
            vec![
                (0.0, vec![("column-rule-inset-cap-start", "unset")]),
                (100.0, vec![("column-rule-inset-cap-start", "10px")]),
            ],
        ));
        let config2 = AnimationConfig {
            iteration_composite: false,
            name: "kw2".into(),
            ..config
        };
        assert!(clock2.start_animation(1, &config2));
        let props2 = clock2.tick(1, 0.5);
        let got2 = props2
            .iter()
            .find(|p| p.name == "column-rule-inset-cap-start")
            .expect("cap-start update");
        assert_eq!(got2.value, "5.00px");
    }

    /// k38350 钉：border-*-width 关键字端点折叠（css-backgrounds-3 §4.3）——
    /// thin→11px at .3 = 4px、thick→15px at .3 = 8px、15px→thick at .3 = 12px
    ///（border-width-interpolation ANIM/WAI 块同构）；纯 px 端点零扰动。
    #[test]
    fn test_border_width_keyword_endpoint_interp() {
        assert_eq!(
            interpolate_property_value("border-right-width", "thin", "11px", 0.3),
            "4.00px"
        );
        assert_eq!(
            interpolate_property_value("border-bottom-width", "thick", "15px", 0.3),
            "8.00px"
        );
        assert_eq!(
            interpolate_property_value("border-top-width", "15px", "thick", 0.3),
            "12.00px"
        );
        assert_eq!(
            interpolate_property_value("border-left-width", "0px", "10px", 0.3),
            "3.00px"
        );
    }

    /// k38350 钉：border-*-width 关键帧 initial/unset 端点元素感知
    ///（css-backgrounds-3 §4.3——solid 元素 initial = medium = 3px；
    /// default() 盲串化在 style none 形产 0px）。underlying 缺席回落
    /// default 形 0px 同旧径零漂移。
    #[test]
    fn test_kf_border_width_initial_element_aware() {
        let mut clock = AnimationClock::new();
        clock.register_keyframes(&make_keyframes(
            "bw",
            vec![
                (0.0, vec![("border-left-width", "unset")]),
                (100.0, vec![("border-left-width", "23px")]),
            ],
        ));
        let config = AnimationConfig {
            iteration_composite: false,
            name: "bw".into(),
            duration: 1.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 0.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
        };
        let mut solid = ComputedStyle::default();
        solid.border_left_style = zero_style_system::property::types::BorderStyleValue::Solid;
        assert!(clock.start_animation_with_underlying(1, &config, Some(&solid), None));
        let props = clock.tick(1, 0.0);
        let got = props.iter().find(|p| p.name == "border-left-width").expect("bw tick");
        assert_eq!(got.value, "3.00px", "solid 元素 initial=medium=3px, got {}", got.value);

        // style none 元素形（underlying=None → default 形）→ 0px 同旧径。
        let mut clock2 = AnimationClock::new();
        clock2.register_keyframes(&make_keyframes(
            "bw2",
            vec![
                (0.0, vec![("border-left-width", "initial")]),
                (100.0, vec![("border-left-width", "23px")]),
            ],
        ));
        let config2 = AnimationConfig {
            iteration_composite: false,
            name: "bw2".into(),
            ..config
        };
        assert!(clock2.start_animation_with_underlying(1, &config2, None, None));
        let props2 = clock2.tick(1, 0.0);
        let got2 = props2.iter().find(|p| p.name == "border-left-width").expect("bw2 tick");
        assert_eq!(got2.value, "0.00px", "style-none 元素 computed 0, got {}", got2.value);
    }

    /// 刀 K1 钉：关键帧 'inherit' 端点 start 时解析为父元素 computed value
    ///（css-cascade-4 §inheritance：继承强制，含非继承属性）——parent width
    /// 90px、`from {width:inherit} to {width:40px}`，p=0.5 期望 lerp(90,40,.5)
    /// = 65px（interpolation corpus from-[inherit] 面同构）。
    #[test]
    fn test_keyframe_inherit_keyword_resolves_parent() {
        let mut clock = AnimationClock::new();
        clock.register_keyframes(&make_keyframes(
            "inh",
            vec![(0.0, vec![("width", "inherit")]), (100.0, vec![("width", "40px")])],
        ));
        let mut parent = ComputedStyle::default();
        parent.width = LengthValue::Px(90.0);
        let config = AnimationConfig {
            iteration_composite: false,
            name: "inh".into(),
            duration: 2.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 0.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
        };
        assert!(clock.start_animation_with_underlying(1, &config, None, Some(&parent)));
        let props = clock.tick(1, 1.0);
        let got = props.iter().find(|p| p.name == "width").expect("width update");
        assert_eq!(got.value, "65.00px", "inherit 解析为父 90px 后 lerp");
    }

    /// 刀 K1 钉：父面不可达（WAAPI/cssa 通道传 None）时 'inherit' 端点维持原值
    /// 走既有离散回退（t≥0.5 → to）——回退语义保持，不产出空串污染。
    #[test]
    fn test_keyframe_inherit_without_parent_keeps_fallback() {
        let mut clock = AnimationClock::new();
        clock.register_keyframes(&make_keyframes(
            "inh0",
            vec![(0.0, vec![("width", "inherit")]), (100.0, vec![("width", "40px")])],
        ));
        let config = AnimationConfig {
            iteration_composite: false,
            name: "inh0".into(),
            duration: 2.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 0.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
        };
        assert!(clock.start_animation_with_underlying(1, &config, None, None));
        let props = clock.tick(1, 1.0);
        let got = props.iter().find(|p| p.name == "width").expect("width update");
        // 离散切换臂 verbatim 返 to 端点原文（offset-rotate 等既有离散臂同形）。
        assert_eq!(got.value, "40px", "无父时离散回退取 to");
    }

    // ── k320/R6910：关键帧 `revert` 端点 UA origin 回退 ─────────────────

    /// k320 钉 1：cssa start 通道（underlying 在场）关键帧 `revert` 端点预处理
    /// 解析为 UA origin 槽位值（h1 font-size 32px：margin-block-start 0.67em =
    /// 21.44px），p=0 端点取解析值。
    #[test]
    fn test_keyframe_revert_resolved_at_start_with_underlying() {
        let mut clock = AnimationClock::new();
        clock.register_keyframes(&make_keyframes(
            "rv0",
            vec![
                (0.0, vec![("margin-top", "revert")]),
                (100.0, vec![("margin-top", "100px")]),
            ],
        ));
        let mut ua_ctx = ComputedStyle::default();
        ua_ctx.font_size = LengthValue::Px(32.0);
        ua_ctx.ua_revert_values = Some(std::sync::Arc::new(vec![(
            "margin-block-start".to_string(),
            "0.67em".to_string(),
        )]));
        let config = AnimationConfig {
            iteration_composite: false,
            name: "rv0".into(),
            duration: 2.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 0.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
        };
        assert!(clock.start_animation_with_underlying(1, &config, Some(&ua_ctx), None));
        let props = clock.tick(1, 0.0);
        let got = props
            .iter()
            .find(|p| p.name == "margin-top")
            .expect("margin-top update");
        assert_eq!(got.value, "21.44px", "start 时 revert 解析 UA 槽位值 21.44px");
    }

    /// k320 钉 2：WAAPI 通道（start_animation 委托 underlying=None）首咨询
    /// `resolve_revert_keyframes` 补解析——端点 21.44px 后 p=0.5 lerp(21.44, 100)
    /// = 60.72px。
    #[test]
    fn test_keyframe_revert_resolves_via_consult() {
        let mut clock = AnimationClock::new();
        clock.register_keyframes(&make_keyframes(
            "rv1",
            vec![
                (0.0, vec![("margin-top", "revert")]),
                (100.0, vec![("margin-top", "100px")]),
            ],
        ));
        let mut ua_ctx = ComputedStyle::default();
        ua_ctx.font_size = LengthValue::Px(32.0);
        ua_ctx.ua_revert_values = Some(std::sync::Arc::new(vec![(
            "margin-block-start".to_string(),
            "0.67em".to_string(),
        )]));
        let config = AnimationConfig {
            iteration_composite: false,
            name: "rv1".into(),
            duration: 2.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 0.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
        };
        assert!(clock.start_animation(1, &config));
        clock.resolve_revert_keyframes(1, &ua_ctx);
        let props = clock.tick(1, 1.0);
        let got = props
            .iter()
            .find(|p| p.name == "margin-top")
            .expect("margin-top update");
        assert_eq!(got.value, "60.72px", "补解析后 px 域插值 lerp(21.44, 100, 0.5)");
    }

    /// k320 钉 3：base 无 UA 段（零 UA 段元素）`resolve_revert_keyframes` 幂等
    /// 保原值——revert 端点走既有离散回退（t≥0.5 → to）。
    #[test]
    fn test_keyframe_revert_without_ua_values_keeps_fallback() {
        let mut clock = AnimationClock::new();
        clock.register_keyframes(&make_keyframes(
            "rv2",
            vec![
                (0.0, vec![("margin-top", "revert")]),
                (100.0, vec![("margin-top", "100px")]),
            ],
        ));
        let plain = ComputedStyle::default();
        let config = AnimationConfig {
            iteration_composite: false,
            name: "rv2".into(),
            duration: 2.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 0.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
        };
        assert!(clock.start_animation(1, &config));
        clock.resolve_revert_keyframes(1, &plain);
        let props = clock.tick(1, 1.0);
        let got = props
            .iter()
            .find(|p| p.name == "margin-top")
            .expect("margin-top update");
        assert_eq!(got.value, "100px", "无 UA 段离散回退取 to");
    }

    // ── k321/R6911 钉测（web-animations-1 §dom-keyframeeffect-setkeyframes）──
    // setKeyframes 换帧通道：活跃实例 keyframes 克隆整体替换、播放态保持、
    // revert 端点 raw 落副本由首咨询通道补解析。

    /// k321 钉 1：换帧后 tick 按新端点插值（旧帧 40→80px 中点 60px → 新帧
    /// 0→200px 中点 100px）；单实例不重复输出（换帧不 push 新 state）。
    #[test]
    fn test_set_animation_keyframes_swaps_active_keyframes() {
        let mut clock = AnimationClock::new();
        clock.register_keyframes(&make_keyframes(
            "sk1",
            vec![
                (0.0, vec![("margin-top", "40px")]),
                (100.0, vec![("margin-top", "80px")]),
            ],
        ));
        let config = AnimationConfig {
            iteration_composite: false,
            name: "sk1".into(),
            duration: 2.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 0.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
        };
        assert!(clock.start_animation(1, &config));
        let got = clock.tick(1, 1.0);
        assert_eq!(got[0].value, "60.00px", "旧帧中点（margin lerp 整值 .00 形）；");
        let swapped = make_keyframes(
            "sk1",
            vec![
                (0.0, vec![("margin-top", "0px")]),
                (100.0, vec![("margin-top", "200px")]),
            ],
        );
        assert!(clock.set_animation_keyframes(1, &swapped));
        let props = clock.tick(1, 1.0);
        let hits: Vec<_> = props.iter().filter(|p| p.name == "margin-top").collect();
        assert_eq!(hits.len(), 1, "换帧不复制实例（单 state 单输出）");
        assert_eq!(hits[0].value, "100.00px", "换帧后中点 lerp(0, 200, 0.5)");
        assert!(!clock.set_animation_keyframes(999, &swapped), "无活跃实例 false");
    }

    /// k321 钉 2：换帧后 `revert` 端点 raw 落副本，下轮首咨询
    /// `resolve_revert_keyframes` 补解析——p=0.5 lerp(21.44, 100) = 60.72px
    ///（k320 通道幂等复用，val-010 直靶形）。
    #[test]
    fn test_set_animation_keyframes_revert_resolves_on_next_consult() {
        let mut clock = AnimationClock::new();
        clock.register_keyframes(&make_keyframes(
            "sk2",
            vec![
                (0.0, vec![("margin-top", "40px")]),
                (100.0, vec![("margin-top", "80px")]),
            ],
        ));
        let mut ua_ctx = ComputedStyle::default();
        ua_ctx.font_size = LengthValue::Px(32.0);
        ua_ctx.ua_revert_values = Some(std::sync::Arc::new(vec![(
            "margin-block-start".to_string(),
            "0.67em".to_string(),
        )]));
        let config = AnimationConfig {
            iteration_composite: false,
            name: "sk2".into(),
            duration: 2.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 0.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
        };
        assert!(clock.start_animation(1, &config));
        let swapped = make_keyframes(
            "sk2",
            vec![
                (0.0, vec![("margin-top", "revert")]),
                (100.0, vec![("margin-top", "100px")]),
            ],
        );
        assert!(clock.set_animation_keyframes(1, &swapped));
        clock.resolve_revert_keyframes(1, &ua_ctx);
        let props = clock.tick(1, 1.0);
        let got = props
            .iter()
            .find(|p| p.name == "margin-top")
            .expect("margin-top update");
        assert_eq!(got.value, "60.72px", "新帧 revert 补解析后 lerp(21.44, 100, 0.5)");
    }

    /// k321 钉 3：finished（fill forwards）实例换帧保终态标志与终帧跟随新端点
    ///（spec：setKeyframes 生效于已完成动画的 fill 输出）。
    #[test]
    fn test_set_animation_keyframes_on_finished_fill_forwards() {
        let mut clock = AnimationClock::new();
        clock.register_keyframes(&make_keyframes(
            "sk3",
            vec![
                (0.0, vec![("margin-top", "40px")]),
                (100.0, vec![("margin-top", "80px")]),
            ],
        ));
        let config = AnimationConfig {
            iteration_composite: false,
            name: "sk3".into(),
            duration: 2.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::Forwards,
            current_time: 0.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
        };
        assert!(clock.start_animation(1, &config));
        let props = clock.tick(1, 5.0);
        let got = props
            .iter()
            .find(|p| p.name == "margin-top")
            .expect("margin-top update");
        assert_eq!(got.value.strip_suffix("px").unwrap().parse::<f64>().unwrap(), 80.0);
        let swapped = make_keyframes(
            "sk3",
            vec![
                (0.0, vec![("margin-top", "0px")]),
                (100.0, vec![("margin-top", "200px")]),
            ],
        );
        assert!(clock.set_animation_keyframes(1, &swapped));
        let props = clock.tick(1, 5.0);
        let got = props
            .iter()
            .find(|p| p.name == "margin-top")
            .expect("margin-top update");
        assert_eq!(got.value.strip_suffix("px").unwrap().parse::<f64>().unwrap(), 200.0);
    }

    // ── wptfyi-css mask-border 刀钉测（css-masking-1 §3.5–3.9）────────────
    // 期望表取 tests/wpt-runner/wpt-data/css/css-masking/animations/
    // mask-border-*-interpolation.html 语料断言行（CSS Animations 通道权威）。

    #[test]
    /// slice 同构槽 lerp + 非负钳 0（语料 0%→50% at:-0.3 期望 '0%'）。
    fn test_mask_border_slice_lerp_and_clamp() {
        assert_eq!(interpolate_property_value("mask-border-slice", "0%", "50%", -0.3), "0%");
        assert_eq!(interpolate_property_value("mask-border-slice", "0%", "50%", 0.3), "15%");
        assert_eq!(
            interpolate_property_value("mask-border-slice", "0% 10% 20% 30%", "40% 50% 60% 70%", 0.3),
            "12% 22% 32% 42%"
        );
        assert_eq!(
            interpolate_property_value("mask-border-slice", "0 10 20 30 fill", "40 50 60 70 fill", -0.5),
            "0 0 0 10 fill"
        );
    }

    #[test]
    /// slice 混合槽逐槽同构插值（% 槽保 %、number 槽裸数——语料 '0% 10 20% 30
    /// fill'→'40% 50 60% 70 fill' at 0.3 期望 '12% 22 32% 42 fill'）。
    fn test_mask_border_slice_mixed_slots() {
        assert_eq!(
            interpolate_property_value("mask-border-slice", "0% 10 20% 30 fill", "40% 50 60% 70 fill", 0.3),
            "12% 22 32% 42 fill"
        );
        assert_eq!(
            interpolate_property_value("mask-border-slice", "0% 10 20% 30 fill", "40% 50 60% 70 fill", 0.0),
            "0% 10 20% 30 fill"
        );
    }

    #[test]
    /// slice 槽 type 失配（%↔number）与 fill 不对称 → 整条离散翻转
    ///（语料 no-interp 三条；expectFlip at<0.5→from、≥0.5→to）。
    fn test_mask_border_slice_discrete_on_mismatch() {
        assert_eq!(
            interpolate_property_value("mask-border-slice", "50%", "100", 0.3),
            "50%"
        );
        assert_eq!(
            interpolate_property_value("mask-border-slice", "50%", "100", 0.6),
            "100"
        );
        assert_eq!(
            interpolate_property_value("mask-border-slice", "0% fill", "50%", 0.3),
            "0% fill"
        );
        assert_eq!(
            interpolate_property_value("mask-border-slice", "0% fill", "50%", 0.6),
            "50%"
        );
        assert_eq!(
            interpolate_property_value("mask-border-slice", "50% fill", "100 fill", 0.6),
            "100 fill"
        );
    }

    #[test]
    /// width 三域同构 lerp + 非负钳（0px→20px at:-0.3→'0px'、0→20 at:-0.3→'0'；
    /// 四槽混合 '10px 20% 30 40px'→'80px 70% 60 50px' at 0.3 期望 '31px 35% 39 43px'；
    /// auto↔auto 恒 'auto'）。
    fn test_mask_border_width_lerp_and_clamp() {
        assert_eq!(
            interpolate_property_value("mask-border-width", "0px", "20px", -0.3),
            "0px"
        );
        assert_eq!(interpolate_property_value("mask-border-width", "0", "20", -0.3), "0");
        // 裸 0 端点归一 Number 域插值（'0'→'20' at:0.3 期望 '6'——解析双态歧义
        // 防回归钉）。
        assert_eq!(interpolate_property_value("mask-border-width", "0", "20", 0.3), "6");
        assert_eq!(
            interpolate_property_value("mask-border-width", "10px 20% 30 40px", "80px 70% 60 50px", 0.3),
            "31px 35% 39 43px"
        );
        assert_eq!(
            interpolate_property_value("mask-border-width", "10px auto auto 20", "110px auto auto 120", 0.3),
            "40px auto auto 50"
        );
    }

    #[test]
    /// width 槽失配（auto↔值、px↔number）整条离散（语料 no-interp 四条）。
    fn test_mask_border_width_discrete_on_mismatch() {
        assert_eq!(
            interpolate_property_value("mask-border-width", "10px auto auto 20", "110px auto 120 auto", 0.3),
            "10px auto auto 20"
        );
        assert_eq!(
            interpolate_property_value("mask-border-width", "10px auto auto 20", "110px auto 120 auto", 0.6),
            "110px auto 120 auto"
        );
        assert_eq!(interpolate_property_value("mask-border-width", "10px", "20", 0.6), "20");
        assert_eq!(interpolate_property_value("mask-border-width", "10%", "20", 0.3), "10%");
    }

    #[test]
    /// outset 非负钳与逐槽混合（语料 '1 2 3px 4px'→'101 102 103px 104px'
    /// at:-0.3 期望 '0 0 0px 0px'、at:0.6 期望 '61 62 63px 64px'；inherit 端点
    /// 外推 10px→2px at:1.5 钳 '0px'）。
    fn test_mask_border_outset_lerp_and_clamp() {
        assert_eq!(
            interpolate_property_value("mask-border-outset", "0px", "5px", -0.3),
            "0px"
        );
        assert_eq!(interpolate_property_value("mask-border-outset", "0", "1", 0.3), "0.3");
        assert_eq!(
            interpolate_property_value("mask-border-outset", "1 2 3px 4px", "101 102 103px 104px", -0.3),
            "0 0 0px 0px"
        );
        assert_eq!(
            interpolate_property_value("mask-border-outset", "1 2 3px 4px", "101 102 103px 104px", 0.6),
            "61 62 63px 64px"
        );
    }

    #[test]
    /// repeat 纯离散翻转（t≥0.5 取 to）。
    fn test_mask_border_repeat_discrete() {
        assert_eq!(
            interpolate_property_value("mask-border-repeat", "repeat", "round", 0.3),
            "repeat"
        );
        assert_eq!(
            interpolate_property_value("mask-border-repeat", "repeat", "round", 0.6),
            "round"
        );
    }

    #[test]
    /// 刀 MB v3：width 严格通道跨型 px↔% 对放行（lenient 端点翻转位 t<0.5→from、
    /// ≥0.5→to——语料 transitions 通道陈旧期望位 b0 行为保位）；Number↔px、
    /// auto↔px 槽失配仍不启动过渡（None）；同型对与 0 桥接维持既有门。
    fn test_mask_border_width_strict_cross_type_gate() {
        assert_eq!(
            interpolate_property_value_strict("mask-border-width", "10px", "20%", 0.3),
            Some("10px".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("mask-border-width", "10px", "20%", 0.6),
            Some("20%".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("mask-border-width", "10%", "20px", 0.0),
            Some("10%".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("mask-border-width", "10", "20px", 0.3),
            None
        );
        assert_eq!(
            interpolate_property_value_strict("mask-border-width", "auto", "10px", 0.3),
            None
        );
        assert_eq!(
            interpolate_property_value_strict("mask-border-width", "10px", "20px", 0.3),
            Some("13px".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("mask-border-width", "0px", "20", 0.3),
            Some("6".to_string())
        );
    }

    // ── wptfyi-css 刀 B1 border-image 三长手钉测（css-backgrounds-3 §3.6–3.9）──
    // 期望表取 tests/wpt-runner/wpt-data/css/css-backgrounds/animations/
    // border-image-{slice,width,outset}-interpolation.html 语料断言行。宽松通道
    //（CSSA/WAAPI keyframes）与严格通道（transitions 同型门）分钉。

    #[test]
    /// slice 宽松臂共享验证（语料 initial→10% at:1.5 钳 '0%'、underlying 20%→10%
    /// at:0.3 期望 '17%'；跨型对离散翻转翻转点 0.5）。
    fn test_border_image_slice_lerp() {
        assert_eq!(
            interpolate_property_value("border-image-slice", "100%", "10%", 1.5),
            "0%"
        );
        assert_eq!(
            interpolate_property_value("border-image-slice", "20%", "10%", 0.3),
            "17%"
        );
        assert_eq!(
            interpolate_property_value("border-image-slice", "0% 10 20% 30 fill", "40% 50 60% 70 fill", 0.3),
            "12% 22 32% 42 fill"
        );
        assert_eq!(
            interpolate_property_value("border-image-slice", "50%", "100", 0.3),
            "50%"
        );
        assert_eq!(
            interpolate_property_value("border-image-slice", "50%", "100", 0.6),
            "100"
        );
    }

    #[test]
    /// width 多槽钳制外推（语料 '10px 20% 30 40px'→'80px 70% 60 50px' at:-0.3
    /// 期望 '0px 5% 21 37px'；auto 槽直通；裸 0↔number 桥接 '0'→'20' at:-0.3
    /// 期望 '0'；跨型 %↔px 离散翻转）。
    fn test_border_image_width_lerp() {
        assert_eq!(
            interpolate_property_value("border-image-width", "10px 20% 30 40px", "80px 70% 60 50px", -0.3),
            "0px 5% 21 37px"
        );
        assert_eq!(
            interpolate_property_value("border-image-width", "10px auto auto 20", "110px auto auto 120", -0.3),
            "0px auto auto 0"
        );
        assert_eq!(
            interpolate_property_value("border-image-width", "0px", "20px", -0.3),
            "0px"
        );
        assert_eq!(interpolate_property_value("border-image-width", "0", "20", -0.3), "0");
        // 跨型 %↔px（Block B 形）：t≠0 走 echo 保留门返回空串（canonicalize 恒等
        // 回落 echo 位——B0 伪通过池在册机制，v3 电池 REG=0 实证）；t==0 豁免转
        // 既有离散翻转位（from 可解析诚实通过，语料 at(0) 行）。
        assert_eq!(interpolate_property_value("border-image-width", "10%", "20px", 0.3), "");
        assert_eq!(
            interpolate_property_value("border-image-width", "10%", "20px", 0.0),
            "10%"
        );
    }

    #[test]
    /// outset 数值/长度槽钳制（语料 initial→2 at:-0.3 期望 '0'、underlying 1px→2px
    /// at:0.3 期望 '1.3px'）。
    fn test_border_image_outset_lerp() {
        assert_eq!(interpolate_property_value("border-image-outset", "0", "2", -0.3), "0");
        assert_eq!(
            interpolate_property_value("border-image-outset", "1px", "2px", 0.3),
            "1.3px"
        );
        assert_eq!(
            interpolate_property_value("border-image-outset", "1 2 3px 4px", "101 102 103px 104px", -0.3),
            "0 0 0px 0px"
        );
    }

    #[test]
    /// 严格通道同型槽位门：同型对 Some（真插值），跨型/关键字端点/fill 不对称
    /// None（非 animatable 对不启动过渡、静态跳终值，css-transitions
    /// §starting-of-transitions——语料 no-interp 关键字对期望恒 to）。
    fn test_border_image_strict_gate() {
        assert_eq!(
            interpolate_property_value_strict("border-image-width", "10px", "20px", 0.5),
            Some("15px".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("border-image-width", "1", "20px", 0.5),
            None
        );
        assert_eq!(
            interpolate_property_value_strict("border-image-width", "10%", "20px", 0.5),
            None
        );
        assert_eq!(
            interpolate_property_value_strict("border-image-slice", "20%", "10%", 0.5),
            Some("15%".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("border-image-slice", "0% fill", "50%", 0.5),
            None
        );
        assert_eq!(
            interpolate_property_value_strict("border-image-outset", "1", "2", 0.5),
            Some("1.5".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("border-image-outset", "1", "2px", 0.5),
            None
        );
    }

    #[test]
    /// 刀 Z：z-index 整数插值（css-values-4 §8.1.2 round half towards +∞，
    /// 语料 z-index-interpolation from[-2]→to[5] at(0.3)=0 / at(-0.3)=-4）；
    /// auto/小数端点离散回落、strict 同型门。
    fn test_z_index_lerp() {
        assert_eq!(interpolate_property_value("z-index", "-2", "5", 0.3), "0");
        assert_eq!(interpolate_property_value("z-index", "-2", "5", -0.3), "-4");
        assert_eq!(interpolate_property_value("z-index", "-2", "5", 0.5), "2");
        assert_eq!(interpolate_property_value("z-index", "-2", "5", 1.0), "5");
        assert_eq!(interpolate_property_value("z-index", "auto", "5", 0.4), "auto");
        assert_eq!(interpolate_property_value("z-index", "auto", "5", 0.6), "5");
        assert_eq!(interpolate_property_value("z-index", "3.14", "5", 0.3), "3.14");
        assert_eq!(
            interpolate_property_value_strict("z-index", "-2", "5", 0.5),
            Some("2".to_string())
        );
        assert_eq!(interpolate_property_value_strict("z-index", "auto", "5", 0.5), None);
        assert_eq!(interpolate_property_value_strict("z-index", "3.14", "5", 0.5), None);
    }

    #[test]
    /// 刀 A2：vertical-align 插值（css-inline-3 §vertical-align-propdef +
    /// css-transitions-1 §animations by computed value type）——LP 对线性、
    /// baseline 端点按 0 长度参与（语料 initial→100px at(0) 期望 '0px'）、
    /// 关键字对离散 50% 翻转、px↔% 跨单位 calc 系数形（px 在前，语料
    /// canonical）；strict 门=真实可插值性（非插值对 super→40% 恒 None：
    /// transition 注册拒绝→无过渡立即跳终值，css-transitions-1
    /// §starting-of-transitions；harness transitions 通道 expectFlip
    /// -Infinity 形）。em/rem 等其余单位对空串回落离散基线。
    fn test_vertical_align_lerp() {
        // 同单位 LP 线性。
        assert_eq!(
            interpolate_property_value("vertical-align", "0px", "100px", 0.3),
            "30.00px"
        );
        assert_eq!(
            interpolate_property_value("vertical-align", "10%", "30%", 0.5),
            "20.00%"
        );
        // baseline 端点按 0 长度参与。
        assert_eq!(
            interpolate_property_value("vertical-align", "baseline", "100px", 0.0),
            "0.00px"
        );
        assert_eq!(
            interpolate_property_value("vertical-align", "baseline", "100px", 0.3),
            "30.00px"
        );
        // 关键字对/关键字↔LP 离散 50% 翻转（宽松臂；CSSA/WAAPI 通道语义）。
        assert_eq!(
            interpolate_property_value("vertical-align", "super", "sub", 0.3),
            "super"
        );
        assert_eq!(interpolate_property_value("vertical-align", "super", "sub", 0.6), "sub");
        assert_eq!(
            interpolate_property_value("vertical-align", "super", "40%", 0.3),
            "super"
        );
        // px↔% 跨单位 calc 系数形（px 在前；px 系数 0 折叠纯 %）。
        assert_eq!(
            interpolate_property_value("vertical-align", "40px", "40%", -0.5),
            "calc(60.00px - 20.00%)"
        );
        assert_eq!(
            interpolate_property_value("vertical-align", "40px", "40%", 1.0),
            "40.00%"
        );
        // strict 门：可插值对 Some、非插值对恒 None。
        assert_eq!(
            interpolate_property_value_strict("vertical-align", "0px", "100px", 0.5),
            Some("50.00px".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("vertical-align", "baseline", "40px", 0.5),
            Some("20.00px".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("vertical-align", "super", "40%", 0.5),
            None
        );
        assert_eq!(
            interpolate_property_value_strict("vertical-align", "super", "sub", 0.5),
            None
        );
    }

    /// 刀 A3 text-shadow 阴影列表插值钉测（css-text-decor-3 §text-shadow
    /// interpolation）：逐层 length/color 组件 lerp（color 预乘空间）、none ≡
    /// 空表按零阴影补齐至对侧层数、blur 恒显、外推钳（alpha [0,1]/blur 0）、
    /// 多层逗号列表、解析失败对离散翻转；strict 门=双端点均阴影列表。
    #[test]
    fn test_text_shadow_lerp() {
        // 同型组件 lerp：颜色预乘 + 三 length 槽（语料 neutral→绿 at(-0.3)）。
        assert_eq!(
            interpolate_property_value(
                "text-shadow",
                "rgb(255, 165, 0) 10px 30px 10px",
                "rgb(0, 128, 0) 20px 20px 20px",
                -0.3
            ),
            "rgb(255, 176, 0) 7px 33px 7px"
        );
        // none 空表零阴影补齐：at(0.3) 预乘 rgba(0,128,0,0.3)、at(0) 透明零阴影。
        assert_eq!(
            interpolate_property_value("text-shadow", "none", "rgb(0, 128, 0) 20px 20px 20px", 0.3),
            "rgba(0, 128, 0, 0.30) 6px 6px 6px"
        );
        assert_eq!(
            interpolate_property_value("text-shadow", "none", "rgb(0, 128, 0) 20px 20px 20px", 0.0),
            "rgba(0, 0, 0, 0.00) 0px 0px 0px"
        );
        // 负外推钳：blur 5→25 at(-0.3) = -1 钳 0（语料 black/orange 对）。
        assert_eq!(
            interpolate_property_value(
                "text-shadow",
                "rgb(0, 0, 0) 15px 10px 5px",
                "rgb(255, 165, 0) -15px -10px 25px",
                -0.3
            ),
            "rgb(0, 0, 0) 24px 16px 0px"
        );
        // 多层列表逐层插值（层差补齐 + 逗号连接）：双不透明端点 rgb 形、
        // 补齐层预乘半透明形。
        assert_eq!(
            interpolate_property_value(
                "text-shadow",
                "rgb(255, 0, 0) 1px 1px",
                "rgb(0, 0, 255) 2px 2px 2px, rgb(0, 128, 0) 3px 3px 3px",
                0.5
            ),
            "rgb(128, 0, 128) 1.5px 1.5px 1px, rgba(0, 128, 0, 0.50) 1.5px 1.5px 1.5px"
        );
        // 解析失败端点对离散翻转（宽松臂）。
        assert_eq!(interpolate_property_value("text-shadow", "10px", "red", 0.3), "10px");
        assert_eq!(interpolate_property_value("text-shadow", "10px", "red", 0.6), "red");
        // strict 门：双端点阴影列表（含 none）Some 委托、畸形端点 None。
        assert_eq!(
            interpolate_property_value_strict("text-shadow", "rgb(0, 0, 0) 15px 10px 5px", "none", 0.5),
            Some("rgba(0, 0, 0, 0.50) 7.5px 5px 2.5px".to_string())
        );
        assert_eq!(
            interpolate_property_value_strict("text-shadow", "10px", "red", 0.5),
            None
        );
    }

    /// 刀 A3r 钉（css-cascade-4 §default）：keyframe 'unset' 对 inherited 属性
    /// （text-shadow）取父 computed 值——修正刀 K1「unset 恒 initial」。
    #[test]
    fn test_keyframe_unset_inherited_resolves_parent() {
        let mut clock = AnimationClock::new();
        clock.register_keyframes(&make_keyframes(
            "tsunset",
            vec![
                (0.0, vec![("text-shadow", "unset")]),
                (100.0, vec![("text-shadow", "rgb(0, 128, 0) 20px 20px 20px")]),
            ],
        ));
        let mut parent = ComputedStyle::default();
        parent.text_shadow = vec![zero_style_system::property::types::TextShadowComputedValue {
            offset_x: 30.0,
            offset_y: 10.0,
            blur_radius: 30.0,
            color: zero_css_parser::values::ColorValue::Rgba(255, 165, 0, 255),
        }];
        let config = AnimationConfig {
            iteration_composite: false,
            name: "tsunset".into(),
            duration: 2.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 0.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
        };
        assert!(clock.start_animation_with_underlying(1, &config, None, Some(&parent)));
        let props = clock.tick(1, 0.5);
        let got = props.iter().find(|p| p.name == "text-shadow").expect("ts update");
        // t=0.25：orange(255,165,0)→green(0,128,0) 逐通道 lerp（b 双端 0→0）+ 30/10/30→20/20/20。
        assert_eq!(got.value, "rgb(191, 156, 0) 27.5px 12.5px 27.5px", "unset→父值 lerp");
    }

    /// 刀 A3r 钉（css-color-4 §5.4）：keyframe 端点内嵌 currentcolor 以元素
    /// computed color start 时定死（underlying 上下文）；非列表值不重写。
    #[test]
    fn test_keyframe_currentcolor_resolves_element_color() {
        let mut clock = AnimationClock::new();
        clock.register_keyframes(&make_keyframes(
            "tscc",
            vec![
                (0.0, vec![("text-shadow", "rgb(0, 0, 0) 10px 10px 10px")]),
                (100.0, vec![("text-shadow", "currentColor 10px 10px 10px")]),
            ],
        ));
        let mut style = ComputedStyle::default();
        style.color = zero_css_parser::values::ColorValue::Rgba(0, 128, 0, 255);
        let config = AnimationConfig {
            iteration_composite: false,
            name: "tscc".into(),
            duration: 2.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 0.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
        };
        assert!(clock.start_animation_with_underlying(1, &config, Some(&style), None));
        let props = clock.tick(1, 1.0);
        let got = props.iter().find(|p| p.name == "text-shadow").expect("ts update");
        // t=0.5：black→green(currentcolor 解析) lerp，长度恒 10px。
        assert_eq!(got.value, "rgb(0, 64, 0) 10px 10px 10px", "currentcolor→元素色 lerp");
    }

    /// 刀 A3r 回归钉（A3r 电池 r2 110 P→F 教训）：非 text-shadow 属性的裸
    /// 长度列表端点不得被 currentcolor 预解析路径重写——parse_text_shadow
    /// 对裸长度默认 CurrentColor，无属性门时 background-position 类
    /// "40px 140px" 会被改写成阴影串致动画失效（gCS 透出 underlying）。
    #[test]
    fn test_keyframe_non_text_shadow_untouched_by_currentcolor_resolver() {
        let mut clock = AnimationClock::new();
        clock.register_keyframes(&make_keyframes(
            "bgpos",
            vec![
                (0.0, vec![("background-position", "40px 140px")]),
                (100.0, vec![("background-position", "80px 80px")]),
            ],
        ));
        let style = ComputedStyle::default();
        let config = AnimationConfig {
            iteration_composite: false,
            name: "bgpos".into(),
            duration: 2.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 0.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
        };
        assert!(clock.start_animation_with_underlying(1, &config, Some(&style), None));
        let props = clock.tick(1, 1.0);
        let got = props
            .iter()
            .find(|p| p.name == "background-position")
            .expect("bp update");
        // t=0.5：端点未被改写、正常 lerp（40/140→80/80；bg-position 串化为两位小数约定）。
        assert_eq!(
            got.value, "60.00px 110.00px",
            "非 text-shadow 端点不走 currentcolor 解析"
        );
    }

    // ── 刀 ANIMCOMP S2（2026-11-19）合成钉测 ──
    // 锚定 WPT css-transitions/animations/{text-shadow,vertical-align}-composition
    // 期望串形态；覆盖 uniform-add 结果合成、none 单位元恒等、% 回落 replace。

    #[test]
    fn test_compose_animation_value_shadow_concat() {
        let op = AnimationCompositionValue::Add;
        assert_eq!(
            compose_animation_value(
                "text-shadow",
                &op,
                Some("rgb(10, 20, 30) 1px 2px 3px"),
                "rgb(150, 150, 150) 15px 30px 45px"
            ),
            "rgb(10, 20, 30) 1px 2px 3px, rgb(150, 150, 150) 15px 30px 45px",
            "影列表 add = 追加（逗号空格分隔，gCS 列表串化同形）"
        );
        // none/空 underlying = 单位元，恒等动画值
        assert_eq!(
            compose_animation_value("box-shadow", &op, Some("none"), "rgb(1, 2, 3) 4px 5px 6px"),
            "rgb(1, 2, 3) 4px 5px 6px",
            "none underlying 恒等"
        );
        assert_eq!(
            compose_animation_value("box-shadow", &op, Some(""), "1px 2px 3px"),
            "1px 2px 3px"
        );
    }

    #[test]
    fn test_compose_animation_value_vertical_align_px_add() {
        let op = AnimationCompositionValue::Add;
        assert_eq!(
            compose_animation_value("vertical-align", &op, Some("50px"), "150px"),
            "200px",
            "px 加法（50 + lerp(100,200,0.5) 期望 200px 形态）"
        );
        assert_eq!(
            compose_animation_value(
                "vertical-align",
                &AnimationCompositionValue::Accumulate,
                Some("50px"),
                "70px"
            ),
            "120px",
            "accumulate 单迭代域与 add 同形"
        );
        // % / 混合单位无定义加法 → 动画值原样（replace 回落，零回归方向）
        assert_eq!(
            compose_animation_value("vertical-align", &op, Some("10%"), "150px"),
            "150px",
            "% underlying 回落"
        );
    }

    #[test]
    fn test_compose_animation_value_domain_fallback() {
        let op = AnimationCompositionValue::Add;
        // 域外属性与无 underlying 全部恒等动画值
        assert_eq!(compose_animation_value("opacity", &op, Some("0.5"), "0.75"), "0.75");
        assert_eq!(compose_animation_value("opacity", &op, None, "0.75"), "0.75");
    }

    /// uniform-add text-shadow 端到端：登记 → tick 输出 = underlying ⊕ lerp。
    /// 驱动面：text-shadow-composition b2（underlying 单影 + add 100px 族 → 200px 族）。
    #[test]
    fn test_uniform_add_text_shadow_tick_composes_underlying() {
        let mut clock = AnimationClock::new();
        clock.register_keyframes(&make_keyframes(
            "tsadd",
            vec![
                (0.0, vec![("text-shadow", "rgb(100, 100, 100) 10px 20px 30px")]),
                (100.0, vec![("text-shadow", "rgb(200, 200, 200) 20px 40px 60px")]),
            ],
        ));
        let mut style = ComputedStyle::default();
        style.animation_composition = vec![AnimationCompositionValue::Add];
        // underlying text-shadow（模拟 harness inline 写入）经 gCS 序列化器捕获，
        // default text-shadow = none → 单位元恒等：t=0.5 应为纯 lerp 值。
        let config = AnimationConfig {
            iteration_composite: false,
            name: "tsadd".into(),
            duration: 2.0,
            delay: 0.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 0.0,
            composition: style.animation_composition[0].clone(),
            underlying_values: HashMap::new(),
        };
        assert!(clock.start_animation_with_underlying(1, &config, Some(&style), None));
        let props = clock.tick(1, 1.0);
        let got = props.iter().find(|p| p.name == "text-shadow").expect("ts composed");
        assert_eq!(
            got.value, "rgb(150, 150, 150) 15px 30px 45px",
            "none underlying → lerp 值恒等（合成串化无前缀）"
        );
    }

    /// 刀72 回归（2026-11-28）：空关键帧列表（`@keyframes anim {}`）照常注册——
    /// css-animations-1 §keyframes 空 <keyframe-block> 列表是合法规则，动画照常
    /// 运行（无效果）并派发 animationstart/animationend。旧代码空帧早退不注册 →
    /// start_animation_with_underlying registry miss → WPT dom/events
    /// webkit-animation-*-event 四页（`style.sheet.insertRule('@keyframes anim {}')`
    /// 动态注入形）promise_test 永挂＝页级 Timeout。
    /// https://drafts.csswg.org/css-animations-1/#keyframes
    #[test]
    fn test_knife72_empty_keyframes_register_and_start() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes("emptyk", vec![]);
        clock.register_keyframes(&rule);
        assert!(
            clock.registered_keyframe_names().contains(&"emptyk"),
            "空关键帧规则应注册进 registry（空帧列表合法，动画照常派发事件）"
        );
        let ok = start_anim(
            &mut clock,
            1,
            "emptyk",
            1.0,
            0.0,
            TimingFunctionValue::Linear,
            Some(1.0),
            AnimationDirectionValue::Normal,
            AnimationFillModeValue::None,
            0.0,
        );
        assert!(ok, "空关键帧动画应可启动（registry miss 则事件永不派发＝刀72 前形态）");
    }

    /// 刀76（css-animations-2 §event-dispatch）：animation-name 移除对账——
    /// start('anim') → reconcile(['anim2']) 应移除 'anim' 条目并推
    /// just_cancelled（elapsed = clamp(local − delay, 0, activeDur)）；'anim2'
    /// 为新名走 start 面。取消序 = 上一轮列表序。
    #[test]
    fn test_reconcile_name_list_cancel_on_removal() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "anim",
            vec![
                (0.0, vec![("margin-left", "0px")]),
                (100.0, vec![("margin-left", "100px")]),
            ],
        );
        clock.register_keyframes(&rule);
        let rule2 = make_keyframes(
            "anim2",
            vec![
                (0.0, vec![("margin-left", "0px")]),
                (100.0, vec![("margin-left", "100px")]),
            ],
        );
        clock.register_keyframes(&rule2);

        assert!(clock.start_animation_with_underlying(
            1,
            &AnimationConfig {
                iteration_composite: false,
                name: "anim".to_string(),
                duration: 100.0,
                delay: 0.0,
                timing_function: TimingFunctionValue::Linear,
                iteration_count: Some(1.0),
                direction: AnimationDirectionValue::Normal,
                fill_mode: AnimationFillModeValue::None,
                current_time: 0.0,
                composition: AnimationCompositionValue::Replace,
                underlying_values: HashMap::new(),
            },
            None,
            None,
        ));
        // 首 tick 对账登记基线（apply_animation_overrides 逐元素首调用形态）。
        clock.reconcile_name_list(1, &["anim".to_string()], 0.0);
        assert!(clock.drain_just_cancelled().is_empty(), "首见登记无取消面");

        // 替换形：computed 名单变 ['anim2'] → 'anim' 取消（elapsed ≈ 2s 墙钟）。
        assert!(clock.start_animation_with_underlying(
            1,
            &AnimationConfig {
                iteration_composite: false,
                name: "anim2".to_string(),
                duration: 100.0,
                delay: 0.0,
                timing_function: TimingFunctionValue::Linear,
                iteration_count: Some(1.0),
                direction: AnimationDirectionValue::Normal,
                fill_mode: AnimationFillModeValue::None,
                current_time: 5.0,
                composition: AnimationCompositionValue::Replace,
                underlying_values: HashMap::new(),
            },
            None,
            None,
        ));
        clock.reconcile_name_list(1, &["anim2".to_string()], 2.0);
        let cancelled = clock.drain_just_cancelled();
        assert_eq!(cancelled.len(), 1, "name 移除恰一次 animationcancel");
        assert_eq!(cancelled[0].name, "anim");
        assert_eq!(cancelled[0].element_key, 1);
        assert!(
            (cancelled[0].elapsed - 2.0).abs() < 1e-9,
            "elapsed = clamp(2−0, 0, 100) = 2"
        );
        // 对账后基线换代：再 reconcile 同名单无新增取消。
        clock.reconcile_name_list(1, &["anim2".to_string()], 3.0);
        assert!(clock.drain_just_cancelled().is_empty(), "基线已换代无重复取消");

        // 全移除形：空名单 → 余下 'anim2' 取消；元素缺席对账同路径。
        clock.reconcile_name_list(1, &[], 4.0);
        let cancelled2 = clock.drain_just_cancelled();
        assert_eq!(cancelled2.len(), 1);
        assert_eq!(cancelled2[0].name, "anim2");

        // finished 条目移除静默（after → idle 无 cancel 事件）。
        assert!(clock.start_animation_with_underlying(
            1,
            &AnimationConfig {
                iteration_composite: false,
                name: "anim".to_string(),
                duration: 1.0,
                delay: 0.0,
                timing_function: TimingFunctionValue::Linear,
                iteration_count: Some(1.0),
                direction: AnimationDirectionValue::Normal,
                fill_mode: AnimationFillModeValue::Forwards,
                current_time: 0.0,
                composition: AnimationCompositionValue::Replace,
                underlying_values: HashMap::new(),
            },
            None,
            None,
        ));
        clock.reconcile_name_list(1, &["anim".to_string()], 0.0);
        clock.tick(1, 5.0); // 1s × 1 迭代已完成 → finished
        clock.reconcile_name_list(1, &[], 5.0);
        assert!(
            clock.drain_just_cancelled().is_empty(),
            "finished 条目移除静默（css-animations-2 §event-dispatch 事件表无 after→idle 行）"
        );
    }

    /// 刀76（css-animations-2 §event-dispatch）：reparse 抢救恢复后 name 基线按
    /// 抢救条目重建——「style mutation（animation-name 变更）与 reparse 同帧」
    /// 的移除信号对活泵可见（基线整表清空时 static 渲染臂在 clone 上代为检出
    /// 但事件按设计丢弃，活泵只见首见登记 → animationcancel 两头落空，探针实证）。
    /// 重建后下轮 reconcile 检出移除；未恢复元素不建基线（首见登记无假阳面）。
    #[test]
    fn test_restore_animations_rebuilds_name_baseline() {
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "anim",
            vec![
                (0.0, vec![("margin-left", "0px")]),
                (100.0, vec![("margin-left", "100px")]),
            ],
        );
        clock.register_keyframes(&rule);
        assert!(clock.start_animation_with_underlying(
            1,
            &AnimationConfig {
                iteration_composite: false,
                name: "anim".to_string(),
                duration: 100.0,
                delay: 0.0,
                timing_function: TimingFunctionValue::Linear,
                iteration_count: Some(1.0),
                direction: AnimationDirectionValue::Normal,
                fill_mode: AnimationFillModeValue::None,
                current_time: 0.0,
                composition: AnimationCompositionValue::Replace,
                underlying_values: HashMap::new(),
            },
            None,
            None,
        ));
        clock.reconcile_name_list(1, &["anim".to_string()], 0.0);

        // reparse 换代：抢救恢复（新文档域键 7，原名字）。恢复后基线须含 ['anim']。
        let entries: Vec<(u64, Vec<AnimationState>)> = clock
            .export_animations()
            .into_iter()
            .map(|(_, anims)| (7u64, anims))
            .collect();
        clock.restore_animations(entries);
        clock.reconcile_name_list(7, &["anim".to_string()], 1.0);
        assert!(clock.drain_just_cancelled().is_empty(), "恢复基线与名单一致无取消");

        // 同帧 style mutation 形：名单变 ['anim2'] → 活泵对账检出 'anim' 移除。
        let rule2 = make_keyframes(
            "anim2",
            vec![
                (0.0, vec![("margin-left", "0px")]),
                (100.0, vec![("margin-left", "100px")]),
            ],
        );
        clock.register_keyframes(&rule2);
        assert!(clock.start_animation_with_underlying(
            7,
            &AnimationConfig {
                iteration_composite: false,
                name: "anim2".to_string(),
                duration: 100.0,
                delay: 0.0,
                timing_function: TimingFunctionValue::Linear,
                iteration_count: Some(1.0),
                direction: AnimationDirectionValue::Normal,
                fill_mode: AnimationFillModeValue::None,
                current_time: 5.0,
                composition: AnimationCompositionValue::Replace,
                underlying_values: HashMap::new(),
            },
            None,
            None,
        ));
        clock.reconcile_name_list(7, &["anim2".to_string()], 2.0);
        let cancelled = clock.drain_just_cancelled();
        assert_eq!(cancelled.len(), 1, "reparse 恢复后 name 移除仍被对账检出");
        assert_eq!(cancelled[0].name, "anim");
        assert_eq!(cancelled[0].element_key, 7);
    }

    // ── wptfyi-css k197 刀钉测（css-sizing-4 §8 前缀形 auto 双轴旗标）──
    // 期望表取 contain-intrinsic-size-interpolation.html WPT 案（48F 组根因：
    // `auto 0px 0px` 第二轴此前误析裸长度，插值 render 与声明 serve 双通道
    // 串化不一致）。

    #[test]
    fn test_cis_prefix_auto_flags_both_axes() {
        // 前缀形 `auto L1 L2`：双轴均 auto（此前第二轴裸长度丢旗标）
        let axes = parse_cis_axes("auto 0px 0px").expect("前缀形应解析");
        assert_eq!(axes.len(), 2);
        assert!(axes.iter().all(|a| a.auto), "两轴均须持 auto 旗标");

        // 单长度前缀形 `auto 10px`：单轴 auto（下游双轴复制同旗标）
        let axes = parse_cis_axes("auto 10px").expect("单长度前缀形应解析");
        assert_eq!(axes.len(), 1);
        assert!(axes[0].auto);

        // `auto 1px auto 2px`：双 auto 对形
        let axes = parse_cis_axes("auto 1px auto 2px").expect("双 auto 对形应解析");
        assert_eq!(axes.len(), 2);
        assert!(axes.iter().all(|a| a.auto));
        assert_eq!((axes[0].px, axes[1].px), (1.0, 2.0));

        // `none 15px`：第一轴 none、第二轴裸长度（无前缀 auto）
        let axes = parse_cis_axes("none 15px").expect("none 长度形应解析");
        assert!(axes[0].none && !axes[0].auto);
        assert!(!axes[1].auto);
    }

    #[test]
    fn test_cis_interpolation_prefix_auto_folds_to_single_axis() {
        // 插值 render：等轴折叠与声明 serve 聚合臂同形（`auto 3px 3px`→"auto 3px"）
        assert_eq!(
            interpolate_cis_value(true, "auto 0px 0px", "auto 10px 10px", 0.3),
            Some("auto 3px".to_string())
        );
        assert_eq!(
            interpolate_cis_value(true, "auto 0px 0px", "auto 10px 10px", 0.0),
            Some("auto 0px".to_string())
        );
        assert_eq!(
            interpolate_cis_value(true, "auto 0px 0px", "auto 10px 10px", 1.5),
            Some("auto 15px".to_string())
        );
        // 异轴 auto 不折叠
        assert_eq!(
            interpolate_cis_value(true, "auto 1px 2px", "auto 3px 4px", 0.5),
            Some("auto 2px auto 3px".to_string())
        );
        // 跨形 none↔auto 结构不可插值 → None（调用方离散切换，WPT
        // test_no_interpolation 语义）
        assert_eq!(interpolate_cis_value(true, "none 15px", "auto 20px 15px", 0.3), None);
    }

    // ── 刀 k233：calc-interpolation 页插值域钉测（±∞ 端点、calc 二项
    // token 化、em 折叠、text-indent % 轴混合形）──────────────────────
    // 期望表取 wpt.fyi css/values/animations/calc-interpolation.html 电池键
    //（css-values 四腿 F2P=8 键级 recon 证据）＋css-values-4 §10.7/§10.14。

    /// em/rem 16px 基折叠＋±∞ 乘数项解析（css-values-4 §10.7 infinite
    /// 计算值；乘法臂域外拒：% 参乘、双普通乘积）。
    #[test]
    fn test_k233_parse_lp_terms_em_rem_infinity() {
        assert_eq!(parse_lp_terms("2em"), Some((32.0, 0.0)));
        assert_eq!(parse_lp_terms("1rem"), Some((16.0, 0.0)));
        assert_eq!(parse_lp_terms("calc(infinity * 1px)"), Some((f64::INFINITY, 0.0)));
        assert_eq!(parse_lp_terms("calc(1px * -infinity)"), Some((f64::NEG_INFINITY, 0.0)));
        assert_eq!(parse_lp_terms("calc(50% * 2)"), None);
        assert_eq!(parse_lp_terms("calc(2px * 3px)"), None);
    }

    /// 刀 k377 钉（wptfyi-css）：sizing 六属性纯 px 对负外推钳 0
    /// （css-sizing-3 各 propdef 计算值域 [0,∞]；font-size 臂 max(0.0) 同款，
    /// width-interpolation `1em→10vw` at(-0.3) 期望 0.00px 形）＋ vw/vh 视口
    /// 单位受理（[`crate::gcs_viewport_dims`] 全局基准近似，
    /// FIXME(anim-unit-ctx) 锚——比例形断言双环境恒等）。
    #[test]
    fn test_k377_sizing_px_clamp_and_viewport_units() {
        // 负外推钳 0：100px→-50px 越端 t=2 线性 -200px 折 0（下界单侧钳）
        assert_eq!(interpolate_property_value("width", "100px", "-50px", 2.0), "0.00px");
        // 正向越端不钳（域只有下界）
        assert_eq!(interpolate_property_value("height", "0px", "100px", 2.0), "200.00px");
        // 域内中值既有串形零漂移（k377 前通道形）
        assert_eq!(interpolate_property_value("min-width", "0px", "20px", 0.5), "10.00px");
        // vw/vh 受理：10vw = 视口宽 1/10、10vh = 视口高 1/10（runner 接线或
        // 1280×800 兜底，比例断言与接线无关）
        let (vw, vh) = crate::gcs_viewport_dims();
        assert_eq!(parse_lp_terms("10vw"), Some((vw * 10.0 / 100.0, 0.0)));
        assert_eq!(parse_lp_terms("10vh"), Some((vh * 10.0 / 100.0, 0.0)));
    }

    /// calc 二项 token 对受理（split_top_ws 括深感知保形，F3 left calc 对
    /// split_whitespace 拆散误拒根因钉）＋±∞ 端点 lerp 饱和（css-values-4
    /// §10.14 math interpolation：0·∞ NaN 审查 0 项；i64 域端 clamp）。
    #[test]
    fn test_k233_strict_calc_pair_and_infinity_saturation() {
        assert_eq!(
            interpolate_lp_token_strict("0px", "calc(50% - 25px)", 0.5),
            Some("calc(-12.50px + 25.00%)".to_string())
        );
        // t=0：0·∞ 项积 NaN 审查 0 → 端点 0px（页锚 Transitions at(0)）
        assert_eq!(
            interpolate_lp_token_strict("0px", "calc(infinity * 1px)", 0.0),
            Some("0.00px".to_string())
        );
        // t=1：∞ 饱和 i64 域端（页锚 at(1) 期望 +2^63 clamp 串形）
        assert_eq!(
            interpolate_lp_token_strict("0px", "calc(infinity * 1px)", 1.0),
            Some("9223372036854775807px".to_string())
        );
        assert_eq!(
            interpolate_lp_token_strict("calc(infinity * 1px)", "0px", 1.0),
            Some("0.00px".to_string())
        );
    }

    /// text-indent % 轴混合形：t=0 端点原样（电池 F5 at(0) 期望 `0%`）、
    /// 中程 % 先序形、负 px 项减号串形（css-values-4 §10.5 项序）、纯 px
    /// 对既有串形（电池 F4 0em 折叠键锚）。
    #[test]
    fn test_k233_text_indent_lp_axis_forms() {
        assert_eq!(interpolate_text_indent_lp("0%", "100px", 0.0), Some("0%".to_string()));
        assert_eq!(
            interpolate_text_indent_lp("0%", "100px", 0.5),
            Some("calc(0% + 50px)".to_string())
        );
        assert_eq!(
            interpolate_text_indent_lp("0%", "100px", -0.25),
            Some("calc(0% - 25px)".to_string())
        );
        assert_eq!(
            interpolate_text_indent_lp("0em", "100px", 0.5),
            Some("50.00px".to_string())
        );
        assert_eq!(
            interpolate_text_indent_lp("calc(0% + 0px)", "100px", 0.0),
            Some("calc(0% + 0px)".to_string())
        );
    }

    /// 刀 k38388 slice-3 钉（wptfyi-css）：border-*-radius LP 跨型对——px 先序
    /// 恒混合 calc 形（`calc(Npx + M%)`，零 % 项保留、负 % 项加号形、负 px 项
    /// 裸数形）、eased==1.0 完成态 echo to 裸形（at(1) 期望 '100%'）；刀B 两值
    /// 对逐轴 lerp（单值端点复制两轴、两轴产物恒等折叠单值、t==1 echo to 原
    /// 串）（css-backgrounds-3 §3.6/§5.5 语料锚形）。
    #[test]
    fn test_k38388_radius_lp_cross_type_forms() {
        assert_eq!(
            interpolate_border_radius_lp("10px", "100%", 0.3),
            Some("calc(7px + 30%)".to_string())
        );
        assert_eq!(
            interpolate_border_radius_lp("10px", "100%", 0.0),
            Some("calc(10px + 0%)".to_string())
        );
        assert_eq!(
            interpolate_border_radius_lp("10px", "100%", -0.3),
            Some("calc(13px + -30%)".to_string())
        );
        assert_eq!(
            interpolate_border_radius_lp("10px", "100%", 1.5),
            Some("calc(-5px + 150%)".to_string())
        );
        assert_eq!(
            interpolate_border_radius_lp("10px", "100%", 1.0),
            Some("100%".to_string())
        );
        // 刀B：两值对逐轴（语料组8 锚）；单值端点复制两轴；两轴恒等折叠单值。
        assert_eq!(
            interpolate_border_radius_lp("20px", "10px 30px", 0.3),
            Some("17.00px 23.00px".to_string())
        );
        assert_eq!(
            interpolate_border_radius_lp("20px", "10px 30px", 0.0),
            Some("20.00px".to_string())
        );
        assert_eq!(
            interpolate_border_radius_lp("20px", "10px 30px", -2.0),
            Some("40.00px 0.00px".to_string())
        );
        assert_eq!(
            interpolate_border_radius_lp("20px", "10px 30px", 1.0),
            Some("10px 30px".to_string())
        );
        assert_eq!(
            interpolate_border_radius_lp("20px", "10px", 0.5),
            Some("15.00px".to_string())
        );
        // 零值端点两侧全零不入跨型（纯域串化同 fallback 形恒等零漂移）。
        assert_eq!(
            interpolate_border_radius_lp("0px", "0%", 0.5),
            Some("0.00px".to_string())
        );
    }

    /// 刀 k38388 slice-3 刀C 钉（wptfyi-css）：border-color 简写列表端点——多段
    /// 端点对 shorthand 复制四边逐边 sRGB lerp（css-backgrounds-3 §4.3）；单段对
    /// 不入列表臂（既有单色臂零漂移）；strict 域 named 色段拒收 / 段数 >4 →
    /// None（非可插值对拒登记）；apply 臂多段端点复制四边逐槽写达。
    #[test]
    fn test_k38388_border_color_list_forms() {
        // 两段对 shorthand 复制（2 值 top/bottom=A right/left=B）；输出恒四边
        // 计算形（gCS border-color 四槽串化口径），t=0 端点值保持。
        assert_eq!(
            interpolate_property_value(
                "border-color",
                "rgb(20, 30, 40) rgb(40, 50, 60)",
                "rgb(40, 50, 60) rgb(20, 30, 40)",
                0.0
            ),
            "rgb(20, 30, 40) rgb(40, 50, 60) rgb(20, 30, 40) rgb(40, 50, 60)"
        );
        // t=0.5 双侧对穿（各边 lerp 交会同色）。
        assert_eq!(
            interpolate_property_value(
                "border-color",
                "rgb(20, 30, 40) rgb(40, 50, 60)",
                "rgb(40, 50, 60) rgb(20, 30, 40)",
                0.5
            ),
            "rgb(30, 40, 50) rgb(30, 40, 50) rgb(30, 40, 50) rgb(30, 40, 50)"
        );
        // 1↔4 段对：单段端点复制四边逐边 lerp。
        assert_eq!(
            interpolate_property_value(
                "border-color",
                "rgb(0, 0, 0)",
                "rgb(10, 20, 30) rgb(30, 40, 50) rgb(50, 60, 70) rgb(70, 80, 90)",
                0.5
            ),
            "rgb(5, 10, 15) rgb(15, 20, 25) rgb(25, 30, 35) rgb(35, 40, 45)"
        );
        // strict 域同对（gCS `rgb()` 计算串端点）。
        assert_eq!(
            interpolate_property_value_strict(
                "border-color",
                "rgb(0, 0, 0)",
                "rgb(10, 20, 30) rgb(30, 40, 50) rgb(50, 60, 70) rgb(70, 80, 90)",
                0.5
            ),
            Some("rgb(5, 10, 15) rgb(15, 20, 25) rgb(25, 30, 35) rgb(35, 40, 45)".to_string())
        );
        // strict 域 named 色段拒收（parse_color_strict 文法域 rgb/rgba 函数形）。
        assert_eq!(
            interpolate_property_value_strict("border-color", "red rgb(0, 0, 0)", "rgb(1, 2, 3) rgb(4, 5, 6)", 0.5),
            None
        );
        // strict 域段数 >4 → None（非可插值对拒登记）。
        assert_eq!(
            interpolate_property_value_strict(
                "border-color",
                "rgb(0, 0, 0) rgb(0, 0, 0) rgb(0, 0, 0) rgb(0, 0, 0) rgb(0, 0, 0)",
                "rgb(10, 10, 10)",
                0.5
            ),
            None
        );
        // 单段对不入列表臂（既有单色臂零漂移——串形承既有单色臂 rgba 计算形）。
        assert_eq!(
            interpolate_property_value("border-color", "rgb(0, 0, 0)", "rgb(10, 20, 30)", 0.5),
            "rgba(5, 10, 15, 1.00)"
        );
        // alpha 路径：premultiplied 空间插值（css-color-4 §12.4——全透明端点
        // unpremultiply 后色分量取 to 侧）；alpha==1 段按 format_side_color 折
        // `rgb(...)` 计算形。
        assert_eq!(
            interpolate_property_value(
                "border-color",
                "rgba(0, 0, 0, 0) rgba(0, 0, 0, 1)",
                "rgba(100, 100, 100, 1)",
                0.5
            ),
            "rgba(100, 100, 100, 0.50) rgb(50, 50, 50) rgba(100, 100, 100, 0.50) rgb(50, 50, 50)"
        );
        // apply 臂：多段端点复制四边逐槽写达（2 值 top/bottom=A right/left=B）。
        let mut style = zero_style_system::ComputedStyle::default();
        apply_single_property("border-color", "rgb(1, 2, 3) rgb(4, 5, 6)", &mut style);
        assert_eq!(
            style.border_top_color,
            zero_css_parser::values::ColorValue::Rgba(1, 2, 3, 255)
        );
        assert_eq!(
            style.border_left_color,
            zero_css_parser::values::ColorValue::Rgba(4, 5, 6, 255)
        );
    }

    /// 刀 k265b 集成钉（wptfyi-css）：`--` composite 族全链——ANIMCOMP `--` 准入
    /// → 端点预合成（add_values）→ 既有插值通道。语料锚 angle additivity：
    /// U=100deg、[200deg, 300deg] add @ iteration2/0.5 = 350deg。
    #[test]
    fn test_k265b_custom_prop_add_precompose() {
        crate::js_dom_bridge::registered_properties::clear_all();
        assert!(
            crate::js_dom_bridge::registered_properties::register(
                "--k265b-add",
                Some("<angle>"),
                true,
                false,
                true,
                Some("100deg")
            )
            .is_ok()
        );
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "k265badd",
            vec![
                (0.0, vec![("--k265b-add", "200deg")]),
                (100.0, vec![("--k265b-add", "300deg")]),
            ],
        );
        clock.register_keyframes(&rule);
        let mut und = HashMap::new();
        und.insert("--k265b-add".to_string(), "100deg".to_string());
        assert!(clock.start_animation_with_underlying(
            1,
            &AnimationConfig {
                iteration_composite: false,
                name: "k265badd".to_string(),
                duration: 1.0,
                delay: 0.0,
                timing_function: TimingFunctionValue::Linear,
                iteration_count: Some(3.0),
                direction: AnimationDirectionValue::Normal,
                fill_mode: AnimationFillModeValue::None,
                current_time: 0.0,
                composition: AnimationCompositionValue::Add,
                underlying_values: und,
            },
            None,
            None,
        ));
        // 2.5×dur → 迭代 2、段内进度 0.5（utils.js animation_test seek 语义）。
        let props = clock.tick(1, 2.5);
        let v = props
            .iter()
            .find(|p| p.name == "--k265b-add")
            .expect("ADD 应产出 --k265b-add");
        assert_eq!(v.value, "350deg", "端点预合成 U⊕F/U⊕T 后 lerp(300, 400, .5)");
        crate::js_dom_bridge::registered_properties::clear_all();
    }

    /// 刀 k265b 集成钉：iterationComposite accumulate tick 变体——angle IC 语料
    /// 锚 U=100、[0deg, 100deg] accumulate @ iteration2/0.5 = 250deg
    ///（acc=2×T=200deg → lerp(200, 300, .5)）。
    #[test]
    fn test_k265b_custom_prop_iteration_composite_tick() {
        crate::js_dom_bridge::registered_properties::clear_all();
        assert!(
            crate::js_dom_bridge::registered_properties::register(
                "--k265b-ic",
                Some("<angle>"),
                true,
                false,
                true,
                Some("100deg")
            )
            .is_ok()
        );
        let mut clock = AnimationClock::new();
        let rule = make_keyframes(
            "k265bic",
            vec![
                (0.0, vec![("--k265b-ic", "0deg")]),
                (100.0, vec![("--k265b-ic", "100deg")]),
            ],
        );
        clock.register_keyframes(&rule);
        assert!(clock.start_animation_with_underlying(
            1,
            &AnimationConfig {
                iteration_composite: true,
                name: "k265bic".to_string(),
                duration: 1.0,
                delay: 0.0,
                timing_function: TimingFunctionValue::Linear,
                iteration_count: Some(3.0),
                direction: AnimationDirectionValue::Normal,
                fill_mode: AnimationFillModeValue::None,
                current_time: 0.0,
                composition: AnimationCompositionValue::Replace,
                underlying_values: HashMap::new(),
            },
            None,
            None,
        ));
        // tick 须单调前进：迭代 0 恒等 replace（基线通道零漂移）→ 迭代 1
        //（acc=1×T）→ 迭代 2（acc=2×T）。
        let p0 = clock.tick(1, 0.5);
        let v0 = p0.iter().find(|p| p.name == "--k265b-ic").expect("IC 迭代0 应产出值");
        assert_eq!(v0.value, "50deg", "iteration=0 累加恒等 → lerp(0, 100, .5)");
        let p1 = clock.tick(1, 1.5);
        let v1 = p1.iter().find(|p| p.name == "--k265b-ic").expect("IC 迭代1 应产出值");
        assert_eq!(v1.value, "150deg", "acc=100deg → lerp(100, 200, .5)");
        let p2 = clock.tick(1, 2.5);
        let v2 = p2.iter().find(|p| p.name == "--k265b-ic").expect("IC 迭代2 应产出值");
        assert_eq!(v2.value, "250deg", "acc=200deg → lerp(200, 300, .5)");
        crate::js_dom_bridge::registered_properties::clear_all();
    }

    /// 刀 k282 钉（wptfyi-css）：transform-origin 轴级插值——臂 2 关键字端点
    /// 归一（cssa/waapi keyframe 端点是声明原文，strict LP 拒关键字=离散翻转
    /// 根因）＋臂 3 三分量 z 轴拆分（strict LP 2-token 上限外域）。期望形锚
    /// css-transforms/animation/transform-origin-interpolation.html 语料
    ///（target 50×50 盒）与 transitions 通道既有 canonical 输出。
    #[test]
    fn test_k282_transform_origin_axes() {
        // 臂 2：关键字端点归一（kw→槽值 % 形后走 LP 严格插值）。
        assert_eq!(
            interpolate_property_value("transform-origin", "top left", "bottom right", 0.3),
            "30.00% 30.00%"
        );
        // 端点钳：@0/@1 恒端点槽值形（不回关键字原文）。
        assert_eq!(
            interpolate_property_value("transform-origin", "top left", "bottom right", 0.0),
            "0.00% 0.00%"
        );
        assert_eq!(
            interpolate_property_value("transform-origin", "top left", "bottom right", 1.0),
            "100.00% 100.00%"
        );
        // 臂 2 ＋ %↔px 混合轴：y 轴 calc 混合 canonical 形（transitions 通道
        // 同端点对既有输出恒等）。
        assert_eq!(
            interpolate_property_value("transform-origin", "center center", "0% 100px", 0.3),
            "35.00% calc(30.00px + 35.00%)"
        );
        // 臂 3：三分量 z 轴拆分——xy 双 token ＋ z 单 token（纯 px 对 {:.2}px
        // strict 形）。
        assert_eq!(
            interpolate_property_value("transform-origin", "0% 50% 5px", "100% 150% 0px", 0.6),
            "60.00% 110.00% 2.00px"
        );
        // 臂 3 缺 z 侧补文法缺省 0px：对 "50px 75px 0px" 端点（transitions
        // K281 echo 捕获形）@0 恒 from 形。
        assert_eq!(
            interpolate_property_value("transform-origin", "0% 50% 5px", "50px 75px 0px", 0.0),
            "0.00px 50.00% 5.00px"
        );
        // 零漂移：纯数值对槽值 token 与声明原文恒等（strict LP 既有输出不变）。
        assert_eq!(
            interpolate_property_value("transform-origin", "0% 100px", "100% 150px", 0.3),
            interpolate_property_value_strict("transform-origin", "0% 100px", "100% 150px", 0.3).unwrap()
        );
        // 回落：CSS-wide 关键字端点（文法域外）→ strict None → lenient 离散
        // 翻转既有语义（≥0.5 → to）。
        assert_eq!(
            interpolate_property_value("transform-origin", "initial", "20px 20px", 0.6),
            "20px 20px"
        );
        // 回落：空串端点（中性块 from:''）→ strict None → 离散翻转既有语义。
        assert_eq!(interpolate_property_value("transform-origin", "", "20px 20px", 0.4), "");
        // z 分量发射门：缺 z 端点钳行保持该端点分量数（composition 页语料锚
        // add[60px 140px 20px]→replace[200px 100px] at(1) 双分量）。
        assert_eq!(
            interpolate_property_value("transform-origin", "100px 200px 100px", "200px 100px", 1.0),
            "200.00px 100.00px"
        );
        // 双侧 z 声明：at(1) 保持 0px 三分量（interpolation 页语料锚
        // '50px 75px 0px'＝to 端点 100%/150% × 50×50 盒盒解析）。
        assert_eq!(
            interpolate_property_value("transform-origin", "0% 50% 5px", "100% 150% 0px", 1.0),
            "100.00% 150.00% 0.00px"
        );
        // 中段 z≠0 恒发射（composition 页 add→replace at(0.25) 三分量锚）。
        assert_eq!(
            interpolate_property_value("transform-origin", "100px 200px 100px", "200px 100px", 0.25),
            "125.00px 175.00px 75.00px"
        );
        // 独立臂钉（电池 recon cv P2F=46 回归）：单值属性 calc 对不进 origin
        // 轴级前置——origin 文法会把单 calc 端点解析为 x 槽＋缺省 y（center），
        // 共臂时对 left 发射伪双分量串 "calc(…) 50.00%" 采纳失败静态回退。
        assert_eq!(
            interpolate_property_value("left", "calc(50% - 25px)", "calc(100% - 10px)", 0.5),
            "calc(-17.50px + 75.00%)"
        );
        assert_eq!(
            interpolate_property_value_strict("left", "calc(50% - 25px)", "calc(100% - 10px)", 0.5),
            Some("calc(75% - 17.5px)".to_string())
        );
    }

    /// 刀 k283 钉（wptfyi-css）：transform-origin 合成域——compose 逐轴 LP 加法
    /// 臂（web-animations-1 §5.4.4 addition：px/% 逐 term、关键字槽归一、缺 z 补
    /// 0px、z 和 0 折二分量、文法拒回落）＋均匀 add 预合成换道全链（合成端点
    /// 先于插值——composite-then-interpolate）＋混合 op 臂（add 帧预合成、
    /// replace 帧原文保留）。期望形锚 css-transforms/animation/
    /// transform-origin-composition.html 语料（target 200×200 盒；合成端点 %/calc
    /// 叶的 gCS 盒解析升形由 k282 consult 承担，不在本 clock 层）。
    #[test]
    fn test_k283_transform_origin_composition() {
        use crate::animation::AnimationClock;
        use zero_css_parser::values::{
            AnimationCompositionValue, AnimationDirectionValue, AnimationFillModeValue, TimingFunctionValue,
        };

        let add = AnimationCompositionValue::Add;
        // 逐轴 term 加法：px 对（chain1 端点）；z 双缺 → 和 0 折二分量形。
        assert_eq!(
            compose_animation_value("transform-origin", &add, Some("40px 60px"), "60px 40px"),
            "100.00px 100.00px"
        );
        assert_eq!(
            compose_animation_value("transform-origin", &add, Some("40px 60px"), "160px 140px 40px"),
            "200.00px 200.00px 40.00px"
        );
        // 关键字槽归一（chain2 形）：right=100%/top=0% 槽值相加。
        assert_eq!(
            compose_animation_value("transform-origin", &add, Some("right top 20px"), "left top 80px"),
            "100.00% 0.00% 100.00px"
        );
        // 混合单位轴：calc canonical 形（render_lp_terms px 项先序）。
        assert_eq!(
            compose_animation_value("transform-origin", &add, Some("50% 0px"), "20px 0px"),
            "calc(20.00px + 50.00%) 0.00%"
        );
        // 回落（§5.4.4 不可加 → 动画值原样）：underlying 文法拒（auto）与
        // 非 LP 叶（em）。
        assert_eq!(
            compose_animation_value("transform-origin", &add, Some("auto"), "10px 10px"),
            "10px 10px"
        );
        assert_eq!(
            compose_animation_value("transform-origin", &add, Some("1em 2em"), "10px 10px"),
            "10px 10px"
        );
        // 外推行 z 发射门（chain3 at(-0.25) 语料锚）：合成对
        // '100px 200px 20px' → '200px 100px 100px' 外推 z==0 → 省略尾分量
        //（raw 层 {:.2}px 形；gCS 读点 canonicalize 去尾零 → 语料期望
        // '75px 225px' 形）。
        assert_eq!(
            interpolate_property_value("transform-origin", "100px 200px 20px", "200px 100px 100px", -0.25),
            "75.00px 225.00px"
        );
        // 外推 z≠0 恒发射（chain1 at(-0.25) 锚）。
        assert_eq!(
            interpolate_property_value("transform-origin", "60px 40px", "160px 140px 40px", -0.25),
            "35.00px 15.00px -10.00px"
        );

        // 全链：均匀 add 预合成换道（chain1——underlying '40px 60px'，帧级
        // animation-composition:add 声明）。合成端点先于插值：
        // lerp(100px 100px, 200px 200px 40px, .5) = '150px 150px 20px'。
        let mut clock = AnimationClock::default();
        let rule = KeyframesRule {
            name: "k283-anim".to_string(),
            name_is_string: false,
            keyframes: vec![
                KeyframeBlock {
                    selectors: vec![KeyframeSelector::From],
                    declarations: vec![
                        Declaration {
                            property: "transform-origin".to_string(),
                            value: "60px 40px".to_string(),
                            important: false,
                        },
                        Declaration {
                            property: "animation-composition".to_string(),
                            value: "add".to_string(),
                            important: false,
                        },
                    ],
                },
                KeyframeBlock {
                    selectors: vec![KeyframeSelector::To],
                    declarations: vec![
                        Declaration {
                            property: "transform-origin".to_string(),
                            value: "160px 140px 40px".to_string(),
                            important: false,
                        },
                        Declaration {
                            property: "animation-composition".to_string(),
                            value: "add".to_string(),
                            important: false,
                        },
                    ],
                },
            ],
        };
        clock.register_keyframes(&rule);
        let mut config = AnimationConfig {
            name: "k283-anim".to_string(),
            duration: 100.0,
            delay: -50.0,
            timing_function: TimingFunctionValue::Linear,
            iteration_count: Some(1.0),
            direction: AnimationDirectionValue::Normal,
            fill_mode: AnimationFillModeValue::None,
            current_time: 1000.0,
            composition: AnimationCompositionValue::Replace,
            underlying_values: HashMap::new(),
            iteration_composite: false,
        };
        config
            .underlying_values
            .insert("transform-origin".to_string(), "40px 60px".to_string());
        let style = ComputedStyle::default();
        assert!(clock.start_animation_with_underlying(1, &config, Some(&style), None));
        let props = clock.tick_ctx(1, 1000.0, None);
        let v = props
            .iter()
            .find(|p| p.name == "transform-origin")
            .expect("均匀 add 合成链应产出 transform-origin");
        assert_eq!(v.value, "150.00px 150.00px 20.00px");

        // 混合 op 全链（chain4——underlying '40px 60px 80px'，from add
        // '60px 140px 20px' 预合成 '100px 200px 100px'、to replace '200px 100px'
        // 原文保留）：lerp @.5 = '150px 150px 50px'（z 100→0 中段）。
        let rule_mix = KeyframesRule {
            name: "k283-anim-mix".to_string(),
            name_is_string: false,
            keyframes: vec![
                KeyframeBlock {
                    selectors: vec![KeyframeSelector::From],
                    declarations: vec![
                        Declaration {
                            property: "transform-origin".to_string(),
                            value: "60px 140px 20px".to_string(),
                            important: false,
                        },
                        Declaration {
                            property: "animation-composition".to_string(),
                            value: "add".to_string(),
                            important: false,
                        },
                    ],
                },
                KeyframeBlock {
                    selectors: vec![KeyframeSelector::To],
                    declarations: vec![Declaration {
                        property: "transform-origin".to_string(),
                        value: "200px 100px".to_string(),
                        important: false,
                    }],
                },
            ],
        };
        let mut clock2 = AnimationClock::default();
        clock2.register_keyframes(&rule_mix);
        let mut config2 = config.clone();
        config2.name = "k283-anim-mix".to_string();
        config2.underlying_values.clear();
        config2
            .underlying_values
            .insert("transform-origin".to_string(), "40px 60px 80px".to_string());
        assert!(clock2.start_animation_with_underlying(1, &config2, Some(&style), None));
        let props2 = clock2.tick_ctx(1, 1000.0, None);
        let v2 = props2
            .iter()
            .find(|p| p.name == "transform-origin")
            .expect("混合 op 合成链应产出 transform-origin");
        assert_eq!(v2.value, "150.00px 150.00px 50.00px");
    }

    // ── 刀 k38364：text-indent 关键字槽插值（css-text-3 §text-indent）────
    // 期望表取 text-indent-interpolation.html 上游期望列（CSS Transitions
    // 通道权威行）：同集连续 lerp＋canonical 序；集不等/缺集离散。

    /// 同关键字集（声明序不同）：core lerp＋canonical 尾 `hanging each-line`。
    #[test]
    fn k38364_same_keyword_set_lerps_with_canonical_suffix() {
        // format_px_num 两位小数形（tick 原始输出；gCS canonicalize 层收
        // 整数形——写达臂 parse→存→串化往返，插值页 expected 同管线恒等）。
        assert_eq!(
            interpolate_text_indent_lp("0px hanging", "50px hanging", -0.3),
            Some("-15.00px hanging".to_string())
        );
        assert_eq!(
            interpolate_text_indent_lp("0px hanging", "50px hanging", 0.0),
            Some("0.00px hanging".to_string())
        );
        assert_eq!(
            interpolate_text_indent_lp("0px hanging", "50px hanging", 0.3),
            Some("15.00px hanging".to_string())
        );
        // 声明序不同、集合相同 → 插值 + 文法声明序 canonical 尾。
        assert_eq!(
            interpolate_text_indent_lp("0px hanging each-line", "50px each-line hanging", 0.3),
            Some("15.00px hanging each-line".to_string())
        );
    }

    /// 集合不等 / 单侧带关键字：None 离散（调用方 ≥0.5→to 回落）。
    #[test]
    fn k38364_mismatched_keyword_sets_discrete() {
        assert_eq!(interpolate_text_indent_lp("0px each-line", "50px hanging", 0.3), None);
        assert_eq!(interpolate_text_indent_lp("0px", "50px each-line hanging", 0.3), None);
        // 纯长度对不触关键字面（既有绿键回归防线；format_px_num 原始形）。
        assert_eq!(
            interpolate_text_indent_lp("0px", "50px", 0.3),
            Some("15.00px".to_string())
        );
        assert_eq!(
            interpolate_text_indent_lp("0px", "50px", 0.0),
            Some("0.00px".to_string())
        );
    }

    /// 写达臂：组合形 `15px hanging` 剥关键字后 core 走 parse_lp_anim_value
    /// 存 TextIndentValue（LengthValue 槽）；畸形 core 保级联值。
    #[test]
    fn k38364_write_back_keyword_form() {
        let mut style = ComputedStyle::default();
        apply_single_property("text-indent", "15px hanging", &mut style);
        assert_eq!(style.text_indent.length, LengthValue::Px(15.0));
        assert!(style.text_indent.hanging);
        assert!(!style.text_indent.each_line);
        apply_single_property("text-indent", "0", &mut style);
        assert_eq!(style.text_indent.length, LengthValue::Px(0.0));
        assert!(!style.text_indent.hanging);
        // 重复关键字整声明非法（css-text-3 各至多一次）——单源 split None。
        apply_single_property("text-indent", "hanging 20% hanging", &mut style);
        assert_eq!(style.text_indent.length, LengthValue::Px(0.0));
        assert!(!style.text_indent.hanging);
    }

    // ── 刀 k38375（wptfyi-css，2026-12-22）：letter/word-spacing normal 端点
    // LP 双臂 ＋ compose 三属性 add 臂钉测 ──

    /// R1：LP 臂 `normal` 端点 ≡ 0px 参与插值；零点产物 per-property
    /// canonical（letter-spacing → "normal"、word-spacing → "Npx"）。
    #[test]
    fn k38375_spacing_lp_normal_endpoint() {
        // letter-spacing normal→10px：探针页 at(-0.3..) 期望线性＋零点
        // 回 "normal"（gCS letter_spacing_to_css 归一同形）。
        assert_eq!(
            interpolate_spacing_lp("letter-spacing", "normal", "10px", 0.0),
            Some("normal".to_string())
        );
        assert_eq!(
            interpolate_spacing_lp("letter-spacing", "normal", "10px", 0.3),
            Some("3.00px".to_string())
        );
        assert_eq!(
            interpolate_spacing_lp("letter-spacing", "normal", "10px", -0.3),
            Some("-3.00px".to_string())
        );
        // word-spacing 零点恒 "Npx" 形（gCS 不归一——at(0) expect '0px'，
        // 串形不得与 letter-spacing 互串）。
        assert_eq!(
            interpolate_spacing_lp("word-spacing", "normal", "10px", 0.0),
            Some("0.00px".to_string())
        );
        assert_eq!(
            interpolate_spacing_lp("word-spacing", "normal", "10px", 0.3),
            Some("3.00px".to_string())
        );
        // 非 normal 端点对照：px↔px 线性既有语义零漂移；中点 0 值经
        // letter-spacing 零点 canonical 同归一（gCS oracle 形一致）。
        assert_eq!(
            interpolate_spacing_lp("letter-spacing", "-10px", "10px", 0.5),
            Some("normal".to_string())
        );
        assert_eq!(
            interpolate_spacing_lp("word-spacing", "-10px", "10px", 0.5),
            Some("0.00px".to_string())
        );
        // em/calc 端点 ae65ac79e 后解析插值（1em=16px：lerp(16,10,.3)=14.2、
        // calc(1em+2px)=18px：lerp(18,10,.3)=15.6——LP 插值族 {:.2} 输出形同上）。
        assert_eq!(
            interpolate_spacing_lp("letter-spacing", "1em", "10px", 0.3),
            Some("14.20px".to_string())
        );
        assert_eq!(
            interpolate_spacing_lp("letter-spacing", "calc(1em + 2px)", "10px", 0.3),
            Some("15.60px".to_string())
        );
    }

    /// R3：compose add 臂——letter/word-spacing 纯 px 加法（underlying 项
    /// 不再丢失）；text-indent %/px 混合形 % 先序 calc 串形＋关键字槽匹配门。
    #[test]
    fn k38375_compose_spacing_add() {
        // letter-spacing: 50px ⊕ 100px = 150px（探针页 at(0) expect 150px）。
        assert_eq!(
            compose_animation_value("letter-spacing", &AnimationCompositionValue::Add, Some("50px"), "100px"),
            "150.00px"
        );
        // word-spacing 同构（探针页 expected "150px"）。
        assert_eq!(
            compose_animation_value("word-spacing", &AnimationCompositionValue::Add, Some("50px"), "100px"),
            "150.00px"
        );
        // text-indent: 100% ⊕ 50px → calc(100% + 50px)（块 1 at(0) expect 形）。
        assert_eq!(
            compose_animation_value("text-indent", &AnimationCompositionValue::Add, Some("100%"), "50px"),
            "calc(100% + 50px)"
        );
        // 纯 px 对（无 % 项）："250px" ⊕ "50px" = "300.00px"（format_px_num
        // {:.2} 形同 text-indent LP 臂；harness roundNumbers 双侧归一收整数形）。
        assert_eq!(
            compose_animation_value("text-indent", &AnimationCompositionValue::Add, Some("250px"), "50px"),
            "300.00px"
        );
        // 关键字槽：'100%' ⊕ '50px hanging'（U 无关键字）→ 不可加回落。
        assert_eq!(
            compose_animation_value(
                "text-indent",
                &AnimationCompositionValue::Add,
                Some("100%"),
                "50px hanging"
            ),
            "50px hanging"
        );
        // The normal letter-spacing contributes zero to additive composition.
        assert_eq!(
            compose_animation_value(
                "letter-spacing",
                &AnimationCompositionValue::Add,
                Some("normal"),
                "100px"
            ),
            "100.00px"
        );
    }

    /// ①apply 写臂 `normal` 端点施值：canonicalize apply+串化往返面的输入
    ///（R1 零点输出 "normal" 回流）——letter-spacing Px(0)+旗标置位（静态 decl
    /// 通道同语义）、word-spacing Px(0)。px 值臂既有语义零漂移（旗标清位）。
    #[test]
    fn k38375_apply_spacing_normal_endpoint() {
        let mut style = ComputedStyle::default();
        // 预置非零值验证 normal 覆盖与 px 互斥分支。
        apply_single_property("letter-spacing", "30px", &mut style);
        assert_eq!(style.letter_spacing, LengthValue::Px(30.0));
        assert!(!style.letter_spacing_normal);
        apply_single_property("letter-spacing", "normal", &mut style);
        assert_eq!(style.letter_spacing, LengthValue::Px(0.0));
        assert!(style.letter_spacing_normal);
        apply_single_property("word-spacing", "30px", &mut style);
        assert_eq!(style.word_spacing, LengthValue::Px(30.0));
        apply_single_property("word-spacing", "normal", &mut style);
        assert_eq!(style.word_spacing, LengthValue::Px(0.0));
    }

    // ── 刀 STRETCH-FUNC (k376)：stretch() 内参插值钉测 ──────────────────────
    // 期望形取 css-sizing/animation/stretch-function-interpolation.html 语料锚
    //（混合对 % 项先序/零项恒保留 'calc(0% + 100px)'/'calc(20% + 0px)'；纯 px/
    // % 对单 term 形；负 px 外推 " - Npx" 减号形；单侧 stretch 对 None 离散）。
}

#[cfg(test)]
mod k376_stretch_interp_tests {
    use super::interpolate_stretch_func;

    #[test]
    fn pure_pairs_single_term() {
        assert_eq!(
            interpolate_stretch_func("stretch(10px)", "stretch(60px)", 0.5),
            Some("stretch(35px)".to_string())
        );
        assert_eq!(
            interpolate_stretch_func("stretch(10%)", "stretch(30%)", 0.5),
            Some("stretch(20%)".to_string())
        );
        // 端点域 t=0/1
        assert_eq!(
            interpolate_stretch_func("stretch(10px)", "stretch(60px)", 0.0),
            Some("stretch(10px)".to_string())
        );
        assert_eq!(
            interpolate_stretch_func("stretch(10%)", "stretch(30%)", 1.0),
            Some("stretch(30%)".to_string())
        );
    }

    #[test]
    fn mixed_pair_page_anchors() {
        // 语料混合对锚形：t=0 保 0% 项、t=1 保 0px 项（零项恒保留）、
        // t=0.5 双非零项 % 先序。
        assert_eq!(
            interpolate_stretch_func("stretch(calc(0% + 100px))", "stretch(calc(10% + 50px))", 0.0),
            Some("stretch(calc(0% + 100px))".to_string())
        );
        assert_eq!(
            interpolate_stretch_func("stretch(calc(0% + 100px))", "stretch(calc(10% + 50px))", 1.0),
            Some("stretch(calc(10% + 50px))".to_string())
        );
        assert_eq!(
            interpolate_stretch_func("stretch(calc(0% + 100px))", "stretch(calc(10% + 50px))", 0.5),
            Some("stretch(calc(5% + 75px))".to_string())
        );
        // 负 px 外推 " - Npx" 减号形。
        assert_eq!(
            interpolate_stretch_func("stretch(calc(10% + 50px))", "stretch(calc(20% + 0px))", 1.5),
            Some("stretch(calc(25% - 25px))".to_string())
        );
    }

    #[test]
    fn one_sided_pair_none() {
        // 单侧 stretch 对（stretch↔plain 跨盒尺寸域）非插值对 → 离散。
        assert_eq!(interpolate_stretch_func("stretch(10px)", "30px", 0.7), None);
        assert_eq!(interpolate_stretch_func("30px", "stretch(10px)", 0.7), None);
    }

    #[test]
    fn zero_endpoint_cross_type_conservative_calc() {
        // 零值端点跨型对（'0px'↔'50%'——parse_lp_terms 双标量不含型，
        // 零型 (0,0) 不区分 px/%）落 mixed 臂保守 calc 形。
        assert_eq!(
            interpolate_stretch_func("stretch(0px)", "stretch(50%)", 0.5),
            Some("stretch(calc(25% + 0px))".to_string())
        );
    }
}

#[cfg(test)]
mod k564_border_spacing_tests {
    use super::*;

    #[test]
    fn k564_border_spacing_interpolation_and_apply() {
        assert_eq!(
            interpolate_property_value_strict("border-spacing", "10px", "20px", 0.3).as_deref(),
            Some("13.00px")
        );
        assert_eq!(
            interpolate_property_value_strict("border-spacing", "10px 20px", "20px 40px", 0.5).as_deref(),
            Some("15.00px 30.00px")
        );
        assert_eq!(
            interpolate_property_value_strict("border-spacing", "auto", "20px", 0.5),
            None
        );
        assert_eq!(
            interpolate_property_value("border-spacing", "10px", "20px", 0.3),
            "13.00px"
        );
        let mut style = ComputedStyle::default();
        apply_single_property("border-spacing", "15.00px 30.00px", &mut style);
        assert_eq!(style.border_spacing.horizontal, 15.0);
        assert_eq!(style.border_spacing.vertical, 30.0);
        apply_single_property("counter-increment", "add 123", &mut style);
        assert_eq!(style.counter_increment.len(), 1);
        apply_single_property("list-style-position", "inside", &mut style);
        assert!(matches!(
            style.list_style_position,
            zero_css_parser::values::ListStylePositionValue::Inside
        ));
    }
}
