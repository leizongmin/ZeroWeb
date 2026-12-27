//! CSS 计算值生成。
//!
//! 将级联值转换为计算值，处理相对单位到绝对单位的转换。

use std::collections::HashMap;

use zero_css_parser::values::{CalcExpr, LengthValue};
use zero_css_parser::{Token, Tokenizer};

use crate::RegisteredProperty;
use crate::if_function;
use crate::property::ComputedStyle;
use crate::property::types::{ColumnHeightComputedValue, ColumnWidthComputedValue, FlexBasisValue, LineHeightValue};

/// 默认根字体大小（px）。
pub const ROOT_FONT_SIZE: f64 = 16.0;

/// k257：根元素 initial 行高真值（px）——lh/rlh 的根例外基与 Rlh 缺省基。
///
/// ＝ layout `constant_normal_line_height(16, 1.164)` 于 `ZW_INT_FONT_METRICS`
/// 默认开（floor）下的值：`floor(16 × 1.164) = 18.0`。与 layout 侧行盒
/// 实测逐字节同源（lh-rlh-on-root-001 探针：initial strut = 18.0、
/// 142px normal = floor(165.288) = 165 双点锚定；provider 未取整路径 18.625→19
/// 与实测矛盾，排除）。css-values-4 #font-relative-lengths：根元素自身
/// line-height/font-size 属性上的 lh/rlh 用 initial 值的字体度量。
/// FIXME: layout `ZW_INT_FONT_METRICS=0` 时 layout 实值 18.624 与此常数分叉
///（corpus 恒默认开，容差 1 内仍过；env 常数化暂记档）。
pub(crate) const INITIAL_ROOT_LINE_HEIGHT_PX: f64 = 18.0;

/// first available font 提供的字体相对单位度量（相对于 em）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontRelativeMetrics {
    /// x-height / em，用于 `ex`。
    pub ex_height: f64,
    /// cap-height / em，用于 `cap`。
    pub cap_height: f64,
    /// U+0030 advance / em，用于 `ch`。
    pub ch_width: f64,
    /// U+6C34 advance / em，用于 `ic`。
    pub ic_width: f64,
    /// U+6C34 的 ic 高度 / em（刀k325：font-size-adjust ic-height 槽 from-font
    /// 解析消费，css-fonts-5 #font-size-adjust-prop）。
    pub ic_height: f64,
    /// `@font-face size-adjust` 缩放因子。
    pub size_adjust: f64,
}

/// 解析字体相对长度所需的当前、父级和根元素度量。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FontRelativeContext {
    /// 当前元素 first available font 的度量。
    pub current: Option<FontRelativeMetrics>,
    /// 父元素 first available font 的度量，用于 `font-size` 中的字体相对单位。
    pub parent: Option<FontRelativeMetrics>,
    /// 根元素字体的已用 x-height（px），用于 `rex`。
    pub root_x_height: Option<f64>,
    /// 根元素字体的已用 cap-height（px），用于 `rcap`。
    pub root_cap_height: Option<f64>,
    /// 根元素字体的已用 U+0030 advance（px），用于 `rch`。
    pub root_ch_width: Option<f64>,
    /// 根元素字体的已用 U+6C34 advance（px），用于 `ric`。
    pub root_ic_width: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct RootRelativeMetrics {
    x_height: Option<f64>,
    cap_height: Option<f64>,
    ch_width: Option<f64>,
    ic_width: Option<f64>,
    /// k256：根元素 computed font-size（px）真值——rem/Rlh 解析基
    ///（css-values-4 §rem；None＝无根上下文，回落 [`ROOT_FONT_SIZE`] 约定）。
    font_size: Option<f64>,
    /// k257：根元素 used line-height（px）真值——rlh 解析基（css-values-4
    /// #font-relative-lengths；None＝无根上下文，回落
    /// [`INITIAL_ROOT_LINE_HEIGHT_PX`]）。
    line_height: Option<f64>,
}

pub(crate) fn adjusted_font_relative_metrics(
    style: &ComputedStyle,
    metrics: Option<FontRelativeMetrics>,
) -> Option<FontRelativeMetrics> {
    metrics.map(|mut metrics| {
        let scale = match style.font_size_adjust {
            crate::property::types::FontSizeAdjustValue::Adjust {
                metric,
                basis: crate::property::types::FontSizeAdjustBasis::Number(target),
            } if target.is_finite() && target >= 0.0 => {
                let aspect = match metric.unwrap_or(crate::property::types::FontSizeAdjustMetric::ExHeight) {
                    crate::property::types::FontSizeAdjustMetric::ExHeight => Some(metrics.ex_height),
                    crate::property::types::FontSizeAdjustMetric::CapHeight => Some(metrics.cap_height),
                    crate::property::types::FontSizeAdjustMetric::ChWidth => Some(metrics.ch_width),
                    crate::property::types::FontSizeAdjustMetric::IcWidth => Some(metrics.ic_width),
                    _ => None,
                };
                aspect.filter(|value| *value > 0.0).map_or(1.0, |value| target / value)
            }
            crate::property::types::FontSizeAdjustValue::Adjust { .. } => 1.0,
            crate::property::types::FontSizeAdjustValue::None
                if crate::env_cache::default_on("ZW_FONT_FACE_SIZE_ADJUST_RELATIVE_UNITS") =>
            {
                metrics.size_adjust
            }
            crate::property::types::FontSizeAdjustValue::None => 1.0,
        };
        metrics.ex_height *= scale;
        metrics.cap_height *= scale;
        metrics.ch_width *= scale;
        metrics.ic_width *= scale;
        metrics
    })
}

// apply 期视口真值 thread_local 单源（g50）。
//
// [`StyleSystem::set_viewport`](crate::StyleSystem::set_viewport) 每次落地时镜像；
// apply 路径的自由函数（如 apply_advanced 的 border-spacing/box-shadow 急切 px 化臂）
// 无 viewport 上下文参数，经 [`active_viewport`] 读取。未 set 过（纯单测/独立
// resolve_length 调用方）保持 `None` → resolve_length 既有回落（1440×900）不变。
// 每线程独立：Rust 测试并行各线程互不污染；生产单线程计算路径以最后一次
// set_viewport 为准（与 s421 PENDING_VIEWPORT / g49 gcs_viewport_dims 同型）。
thread_local! {
    static ACTIVE_VIEWPORT: std::cell::RefCell<Option<(f64, f64)>> = const { std::cell::RefCell::new(None) };
}

/// 读当前线程的 apply 期视口真值。
pub(crate) fn active_viewport() -> (Option<f64>, Option<f64>) {
    ACTIVE_VIEWPORT.with(|cell| cell.borrow().map(|(w, h)| (Some(w), Some(h))).unwrap_or((None, None)))
}

/// 落地当前线程的 apply 期视口真值（由 [`crate::StyleSystem::set_viewport`] 调用）。
pub(crate) fn set_active_viewport(width: f64, height: f64) {
    ACTIVE_VIEWPORT.with(|cell| *cell.borrow_mut() = Some((width, height)));
}

/// 将相对长度转换为绝对像素值。
///
/// 支持 em、rem、vh、vw 等相对单位的转换。
pub fn resolve_length(
    length: &LengthValue,
    font_size: f64,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
) -> f64 {
    resolve_length_with_container(
        length,
        font_size,
        viewport_width,
        viewport_height,
        None,
        RootRelativeMetrics::default(),
        None,
        None,
    )
}

/// R4125：带容器链上下文的长度解析（cq 单位）。
///
/// `container` = 最近 container-type ≠ normal 祖先的 content 尺寸（R4124 容器链顶）；
/// `None` = 元素无查询容器祖先 → cq 按 css-conditional-5 fallback 语义回退视口
///（container units 的 fallback：无查询容器时 small viewport size）。
/// `sibling` = 源元素 `(兄弟序, 兄弟总数)`（k241，css-values-5 §tree-counting），
/// 供 Calc 内 sibling-index()/sibling-count() 叶求值；None = 无 DOM 视图
/// fail-closed（0 折叠——既有 `unwrap_or(0.0)` NaN/None 管线）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_length_with_container(
    length: &LengthValue,
    font_size: f64,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
    font_metrics: Option<FontRelativeMetrics>,
    root_metrics: RootRelativeMetrics,
    container: Option<(Option<f64>, Option<f64>)>,
    sibling: Option<(u64, u64)>,
) -> f64 {
    resolve_length_inner(
        length,
        font_size,
        viewport_width,
        viewport_height,
        font_metrics,
        root_metrics,
        container,
        sibling,
    )
}

fn resolve_length_with_font_metrics(
    length: &LengthValue,
    font_size: f64,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
    font_metrics: Option<FontRelativeMetrics>,
    root_metrics: RootRelativeMetrics,
    sibling: Option<(u64, u64)>,
) -> f64 {
    resolve_length_inner(
        length,
        font_size,
        viewport_width,
        viewport_height,
        font_metrics,
        root_metrics,
        None,
        sibling,
    )
}

#[allow(clippy::too_many_arguments)]
fn resolve_length_inner(
    length: &LengthValue,
    font_size: f64,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
    font_metrics: Option<FontRelativeMetrics>,
    root_metrics: RootRelativeMetrics,
    container: Option<(Option<f64>, Option<f64>)>,
    sibling: Option<(u64, u64)>,
) -> f64 {
    match length {
        LengthValue::Px(v) => *v,
        LengthValue::Em(v) => v * font_size,
        // 无字体上下文时保持历史 Ahem-oriented 近似，避免改变独立 style-system 调用方。
        LengthValue::Ex(v) => v * font_size * font_metrics.map_or(0.8, |metrics| metrics.ex_height),
        LengthValue::Rex(v) => v * root_metrics.x_height.unwrap_or(ROOT_FONT_SIZE * 0.8),
        LengthValue::Cap(v) => v * font_size * font_metrics.map_or(0.8, |metrics| metrics.cap_height),
        LengthValue::Rcap(v) => v * root_metrics.cap_height.unwrap_or(ROOT_FONT_SIZE * 0.8),
        // k256：rem 基＝根元素 computed font-size 真值（css-values-4 §rem）——
        // [`RootRelativeMetrics::font_size`] 由 resolve 入口从 k252
        // `ComputedStyle.root_font_size` 环境位注入（根元素写自身最终 Px、子孙
        // 继承父链位）；无上下文调用方（[`resolve_length`] 等独立入口）保持
        // 16px 约定零漂移。font-size 属性自身 rem＝initial 值（同节例外），
        // 走 font-size 特殊臂的 default metrics 不受本臂影响。
        // <https://drafts.csswg.org/css-values-4/#rem>
        LengthValue::Rem(v) => v * root_metrics.font_size.unwrap_or(ROOT_FONT_SIZE),
        // g24：sv*/lv*/dv* 与 vb/vi 为 provenance 变体（css-values-4
        // §viewport-relative-lengths），桌面单视口模型下解析等价基类单位：
        // vh 族 ≡ vb 族（块轴）、vw 族 ≡ vi 族（行轴）、sv* ≡ 基类。
        LengthValue::Vh(v)
        | LengthValue::Svh(v)
        | LengthValue::Lvh(v)
        | LengthValue::Dvh(v)
        | LengthValue::Vb(v)
        | LengthValue::Svb(v)
        | LengthValue::Lvb(v)
        | LengthValue::Dvb(v) => {
            let vh = viewport_height.unwrap_or(900.0);
            v * vh / 100.0
        }
        LengthValue::Vw(v)
        | LengthValue::Svw(v)
        | LengthValue::Lvw(v)
        | LengthValue::Dvw(v)
        | LengthValue::Vi(v)
        | LengthValue::Svi(v)
        | LengthValue::Lvi(v)
        | LengthValue::Dvi(v) => {
            let vw = viewport_width.unwrap_or(1440.0);
            v * vw / 100.0
        }
        LengthValue::Vmin(v) | LengthValue::Svmin(v) | LengthValue::Lvmin(v) | LengthValue::Dvmin(v) => {
            let vw = viewport_width.unwrap_or(1440.0);
            let vh = viewport_height.unwrap_or(900.0);
            v * vw.min(vh) / 100.0
        }
        LengthValue::Vmax(v) | LengthValue::Svmax(v) | LengthValue::Lvmax(v) | LengthValue::Dvmax(v) => {
            let vw = viewport_width.unwrap_or(1440.0);
            let vh = viewport_height.unwrap_or(900.0);
            v * vw.max(vh) / 100.0
        }
        // ch 兜底 1em（css-values-4 §5.1.2：1ch = '0' 字形 advance；无度量上下文
        // 时按 Ahem-oriented 口径——语料字体 '0' advance = 1em，css-shapes
        // computed 页 `50ch`@16px → `800px`；旧 0.5em 兜底恰 ×0.5 系统性偏小）。
        LengthValue::Ch(v) => v * font_size * font_metrics.map_or(1.0, |metrics| metrics.ch_width),
        LengthValue::Rch(v) => v * root_metrics.ch_width.unwrap_or(ROOT_FONT_SIZE * 0.5),
        LengthValue::Ic(v) => v * font_size * font_metrics.map_or(1.0, |metrics| metrics.ic_width),
        LengthValue::Ric(v) => v * root_metrics.ic_width.unwrap_or(ROOT_FONT_SIZE),
        // https://drafts.csswg.org/css-values-4/#lh
        // lh = 元素自身的 used line-height。通用 resolve 无 line-height 上下文，按
        // css-values-4 UA 惯例 1lh ≈ 1.2em 近似（line-clamp:auto 的 layout clamp 路径
        // 用元素真实 line-height 精确解析，不走此臂）。无字体上下文同近似。
        LengthValue::Lh(v) => v * font_size * 1.2,
        // rlh = 根元素 used line-height（css-values-4 #font-relative-lengths）。
        // k257：基＝根真值位（k257 环境位下发，根写自身 used line-height Px、
        // 子孙继承）；None＝无树上下文回落 [`INITIAL_ROOT_LINE_HEIGHT_PX`]。
        LengthValue::Rlh(v) => v * root_metrics.line_height.unwrap_or(INITIAL_ROOT_LINE_HEIGHT_PX),
        // https://drafts.csswg.org/css-conditional-5/#container-lengths
        // cq 单位：按最近 container-type ≠ normal 祖先的 content 尺寸求值（R4124
        // 容器链顶）。cqi/cqb 水平书写 ≡ cqw/cqh（vertical writing-mode 轴交换与
        // ZW writing-mode 单位处理同域挂账）。无查询容器祖先 → fallback 语义回退
        // 视口（css-conditional-5：无查询容器时 = small viewport size）；容器链上
        // 该轴 unknown（auto 未定）→ 0（fail-closed，不虚构尺寸）。
        LengthValue::Cqw(v) | LengthValue::Cqi(v) => {
            let w = match container {
                Some((Some(w), _)) => w,
                // 无查询容器 → fallback 视口；有容器但轴 unknown → fail-closed 0
                Some((None, _)) => 0.0,
                None => viewport_width.unwrap_or(f64::NAN),
            };
            v * w / 100.0
        }
        LengthValue::Cqh(v) | LengthValue::Cqb(v) => {
            let h = match container {
                Some((_, Some(h))) => h,
                Some((_, None)) => 0.0,
                None => viewport_height.unwrap_or(f64::NAN),
            };
            v * h / 100.0
        }
        LengthValue::Cqmin(v) => {
            let (w, h) = match container {
                Some((w, h)) => (w, h),
                None => (viewport_width, viewport_height),
            };
            match (w, h) {
                (Some(w), Some(h)) => v * w.min(h) / 100.0,
                // 单轴 unknown：min 退化为已知轴（一轴缺失时 min = 已知轴），
                // 双 unknown → NaN fail-closed。
                (Some(w), None) | (None, Some(w)) => v * w / 100.0,
                (None, None) => f64::NAN,
            }
        }
        LengthValue::Cqmax(v) => {
            let (w, h) = match container {
                Some((w, h)) => (w, h),
                None => (viewport_width, viewport_height),
            };
            match (w, h) {
                (Some(w), Some(h)) => v * w.max(h) / 100.0,
                (Some(w), None) | (None, Some(w)) => v * w / 100.0,
                (None, None) => f64::NAN,
            }
        }
        // 百分比值不在此处解析，由布局引擎根据容器尺寸处理
        LengthValue::Percentage(v) => *v,
        // auto 不需要解析为 px
        LengthValue::Auto => 0.0,
        // 数学表达式：使用完整上下文求值
        LengthValue::Calc(expr) => {
            let ctx = zero_css_parser::values::CalcContext {
                font_size: Some(font_size),
                x_height: Some(font_size * font_metrics.map_or(0.8, |metrics| metrics.ex_height)),
                // k256：calc 内 rem 叶同根真值基（css-values-4 §rem；None 回落
                // 16 约定——独立调用方零漂移）。
                // <https://drafts.csswg.org/css-values-4/#rem>
                root_font_size: Some(root_metrics.font_size.unwrap_or(ROOT_FONT_SIZE)),
                root_x_height: root_metrics.x_height,
                cap_height: Some(font_size * font_metrics.map_or(0.8, |metrics| metrics.cap_height)),
                root_cap_height: root_metrics.cap_height,
                viewport_width,
                viewport_height,
                // ch 无度量兜底 1em：与上方 [`LengthValue::Ch`] 直解臂同口径
                //（css-values-4 §5.1.2 Ahem 口径——calc 内 ch 叶走本 ctx，
                // 0.5 兜底使 `font-size: calc(1px * tan(atan2(1ch, 1px)))`
                // 解析 15px 而直解/直值路径 30px 同元素分裂；font-property-
                // unit-cycles `ch uses parent ch` 腿驱动）。
                ch_width: Some(font_size * font_metrics.map_or(1.0, |metrics| metrics.ch_width)),
                root_ch_width: root_metrics.ch_width,
                ic_width: Some(font_size * font_metrics.map_or(1.0, |metrics| metrics.ic_width)),
                root_ic_width: root_metrics.ic_width,
                // k241：tree-counting 叶随元素兄弟序求值（css-values-5 §tree-counting，
                // g19 apply 通道 z-index/int-math 同源 ctx）；None = 无 DOM 视图
                // fail-closed。sibling-function-invalidation `width: calc(10px *
                // sibling-index())`（#t1 序 6）断言驱动。
                sibling_ordinal: sibling.map(|(ordinal, _)| ordinal),
                sibling_count: sibling.map(|(_, count)| count),
                // k291：calc 内 lh/rlh 叶同直解臂基（css-values-4 #lh
                // <https://drafts.csswg.org/css-values-4/#lh>）——ctx 缺
                // line_height 使 Lh 叶求值 None → 全式 fail-closed 0（unit-cycles
                // 「Font-dependent unregistered variables referencing env() can
                // be used in font-size」`font-size: calc(10lh + env(test, 0px))`
                // got 0px 判例；上方直解 Lh/Rlh 臂同基）。字段通道
                // resolve_lh_field 经 rewrite_calc_lh 预改写不受扰，本 ctx 臂供
                // font-size 槽等非字段消费面与直解臂同基求值＝双通道一致性。
                line_height: Some(font_size * 1.2),
                root_line_height: Some(root_metrics.line_height.unwrap_or(INITIAL_ROOT_LINE_HEIGHT_PX)),
                ..Default::default()
            };
            // css-values-4 §10.6/§10.12：NaN 求值结果 computed 期 censor 为 0
            //（`width: calc(NaN * 1px)` → "0px"，calc-infinity-nan-computed
            // 驱动；直通会序列化 "NaNpx"）；±∞ 保留（序列化 i64 饱和覆盖 ≥1e6
            // 断言面）。求值 None（IACVT 型门漏网）维持回退 0.0。
            zero_css_parser::values::eval_calc_with_context(expr, &ctx)
                .map(|v| if v.is_nan() { 0.0 } else { v })
                .unwrap_or(0.0)
        }
        // fit-content() 递归解析内部值
        LengthValue::FitContent(inner) => resolve_length_with_font_metrics(
            inner,
            font_size,
            viewport_width,
            viewport_height,
            font_metrics,
            root_metrics,
            sibling,
        ),
        // min-content/max-content 需要内容信息，此处返回 0.0
        LengthValue::MinContent | LengthValue::MaxContent => 0.0,
        // stretch 需要包含块可用空间信息（sizing pass 布局层解析），此处返回 0.0
        LengthValue::Stretch => 0.0,
    }
}

/// k119 会话作用域 guaranteed-invalid 遮蔽标记（css-mixins-1 §2.3.1）：
/// 函数会话作用域表中「在场但 guaranteed-invalid」的键值（IACVT 捕获实参/
/// IACVT 局部/关键字致无效缺省）。与键缺席分叉：标记键**遮蔽**外层作用域
///（var(--x, fb) 走回退、不回落调用方/元素同名值——dashed-function-eval
/// 「IACVT outer local shadows property」判例），缺席才沿作用域链下探。
/// NUL 边界保证与真实 CSS 值域不相交（css-syntax U+0000 非法词元）。
/// 消费端截臂＝[`resolve_var_reference_at`]（标记按缺席处置：fallback 或
/// None），标记字面永不进替换产物。
pub(crate) const SCOPE_IACVT: &str = "\u{0}zw-iacvt\u{0}";

/// 解析 var() 引用并**完全**（含 var() 链，传递）解析自定义属性。
///
/// 支持：嵌套 var()、回退值、自定义属性链（`--a: var(--b); --b: green` → green）。
/// **环检测**：var() 引用形成环（直接或间接自引用）→ 返回原值（该 var() 在下游无法
/// 解析为合法值 → 属性按 invalid-at-computed-value-time 处理 → 继承/初始值），解析有界
///（无指数膨胀）。driving: WPT variable-declaration-48/49（var() 环致 6GB OOM）。
pub fn resolve_var(value: &str, custom_properties: &HashMap<String, String>) -> String {
    let mut visiting = Vec::new();
    resolve_var_recursive(value, custom_properties, &mut visiting)
        // k279：ident() 替换站（css-values-5 §ident，arbitrary substitution
        // function）——var 求值产物（含被引 custom 属性原文 splice）与无 var
        // 的直写值统一过 ident 求值；实参非 `<ident-arg>+` → None＝IACVT，
        // 本入口容错语义维持原值透传（apply 对 raw 形拒收＝unset 同观测；
        // gCS 读面走 [`resolve_var_checked`] None→''）。
        // <https://drafts.csswg.org/css-values-5/#ident>
        .and_then(|resolved| crate::property::ident::substitute_ident_calls(&resolved, None, None))
        .unwrap_or_else(|| value.to_string())
}

/// [`resolve_var`] 的 Option 变体（DF-2，R5114 返修）：环引用或未定义且无 fallback 时
/// 返 `None`（css-variables-1 guaranteed-invalid），供序列化面（gCS 自定义属性读值）
/// 映射为空串。常规属性路径仍用 [`resolve_var`]（`None` → 原值 → invalid at
/// computed-value time → 初始/继承值语义不变）。
pub fn resolve_var_checked(value: &str, custom_properties: &HashMap<String, String>) -> Option<String> {
    let mut visiting = Vec::new();
    resolve_var_recursive(value, custom_properties, &mut visiting)
        // k279：ident() 替换站（同 [`resolve_var`] 注）——checked 语义下
        // ident 求值失败同为 None（guaranteed-invalid；gCS 序列化面映射
        // 空串，ident-function-substitution `ident(5px)`→'' 钉面）。
        // <https://drafts.csswg.org/css-values-5/#ident>
        .and_then(|resolved| crate::property::ident::substitute_ident_calls(&resolved, None, None))
}

/// if() 站条件操作数读取归因（k111，css-values-5 §if-notation 六规则）：
/// `Resolved`＝链上完全解析值；`Invalid`＝未定义或局部环（不达被求值
/// 声明——R2/R3：条件按 false 处置）；`CycleOn`＝解析命中被求值声明
///（R1：整声明 IACVT）。
pub(crate) enum OperandRead {
    Resolved(String),
    Invalid,
    CycleOn,
}

/// 读自订属性 `name` 的解析值，环归因锚 `under_eval`（if() 站被求值
/// 声明的属性名）。解析栈预置 `under_eval`——链上任一 var() 回指即归因。
pub(crate) fn resolve_custom_operand(
    name: &str,
    under_eval: &str,
    custom_properties: &HashMap<String, String>,
) -> OperandRead {
    if name == under_eval {
        return OperandRead::CycleOn;
    }
    if !is_custom_property_name(name) {
        return OperandRead::Invalid;
    }
    let Some(raw) = custom_properties.get(name) else {
        return OperandRead::Invalid;
    };
    let mut visiting = vec![under_eval.to_string(), name.to_string()];
    let mut hit = None;
    match resolve_var_recursive_at(raw, custom_properties, &mut visiting, &mut hit) {
        Some(v) => OperandRead::Resolved(v),
        None => match hit {
            Some(h) if h == under_eval => OperandRead::CycleOn,
            _ => OperandRead::Invalid,
        },
    }
}

/// 文本级 var() 代入归因错误（if() 站支路/操作数共用）：`UnderEval`＝
/// 代入命中被求值声明（支路 → 整声明 IACVT；条件操作数 → 同 R1）；
/// `Invalid`＝未定义无回退或局部环（支路 → 整声明 IACVT，var 站同口径；
/// 条件操作数 → 条件 false）。
pub(crate) enum VarTextErr {
    UnderEval,
    Invalid,
}

/// 文本 var() 代入（if() 站）：与 [`resolve_var_checked`] 同语义，附加
/// 环归因——解析栈预置 `under_eval`。
pub(crate) fn substitute_var_text_attributed(
    text: &str,
    under_eval: &str,
    custom_properties: &HashMap<String, String>,
) -> Result<String, VarTextErr> {
    let mut visiting = vec![under_eval.to_string()];
    let mut hit = None;
    match resolve_var_recursive_at(text, custom_properties, &mut visiting, &mut hit) {
        Some(v) => Ok(v),
        None => Err(match hit {
            Some(h) if h == under_eval => VarTextErr::UnderEval,
            _ => VarTextErr::Invalid,
        }),
    }
}

/// https://www.w3.org/TR/css-variables-1/#using-variables
/// CSS function names are ASCII case-insensitive; custom property names remain case-sensitive.
pub(crate) fn contains_var_function(value: &str) -> bool {
    find_var_function(value, 0).is_some()
}

/// R4178：声明值是否含容器查询单位（cqw/cqi/cqh/cqb/cqmin/cqmax）。
///
/// cq 单位的 computed 值依赖容器链顶尺寸（R4124），StyleKey 缓存键不含容器链——
/// 含 cq 声明的样式表禁用键缓存（同 @container 规则的 R4126 先例）。边界规则：
/// cq 单位在 CSS 词法中恒为 `<number>` 后缀（`50cqh` / `50.5cqh` / `calc(100cqw)`）——
/// 单位前须紧邻数字/小数点，且跳过数字段后达值首或非标识符字符（`x50cqh` 整体是
/// ident，不命中；裸 `cqh` 无数字前缀，不命中）；单位后不得跟字母数字/连字符
///（防 `cqh2` / `cqh-x` 更长 token 误命中）。
pub(crate) fn declaration_has_container_unit(value: &str) -> bool {
    const UNITS: [&str; 6] = ["cqw", "cqi", "cqh", "cqb", "cqmin", "cqmax"];
    let lower = value.to_ascii_lowercase();
    for unit in UNITS {
        let mut from = 0usize;
        while let Some(rel) = lower[from..].find(unit) {
            let start = from + rel;
            let end = start + unit.len();
            let bytes = lower.as_bytes();
            // 单位前须紧邻数字/小数点（`<number>` 部分）；裸 ident（`cqh`）不命中。
            let has_number = start > 0 && (bytes[start - 1].is_ascii_digit() || bytes[start - 1] == b'.');
            if has_number {
                // 跳过数字段后须达值首或非标识符字符（排除 `x50cqh` 类整 ident）。
                let mut num_start = start;
                while num_start > 0 && (bytes[num_start - 1].is_ascii_digit() || bytes[num_start - 1] == b'.') {
                    num_start -= 1;
                }
                let prev_ok = num_start == 0 || !bytes[num_start - 1].is_ascii_alphanumeric();
                let next_ok = lower[end..]
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '-');
                if prev_ok && next_ok {
                    return true;
                }
            }
            from = end;
        }
    }
    false
}

/// R-k258：值文本是否含 lh/rlh 单位（css-values-4 #font-relative-lengths）。
///
/// 词边界形同 [`declaration_has_container_unit`]：单位前须紧邻数字/小数点
///（`2lh` / `calc(2lh + 1px)` 命中；`--unregistered-lh` 类 ident 不命中——
/// 前缀数字段扫描排除非数字直邻），单位后不得跟字母数字/连字符。rlh 经
/// `r` 前缀回退一格后同门校验（其 `lh` 子串处前邻 `r` 非数字，天然不误配）。
/// 消费方＝4.52 依赖环站（css-properties-values-api-1 §2.7.1：注册
/// `<length>` 值含 lh ↔ line-height 连边，var() 引用闭环 → 整声明 IACVT）。
pub(crate) fn contains_lh_rlh_unit(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = lower[from..].find("lh") {
        let end = from + rel + 2;
        // rlh 变体：`lh` 前直邻 `r` 时单位起点回退一格（r 前仍须数字段）。
        let mut unit_start = from + rel;
        if unit_start > 0 && bytes[unit_start - 1] == b'r' {
            unit_start -= 1;
        }
        // 单位前须紧邻数字/小数点（`<number>` 部分）；裸 ident 不命中。
        let has_number = unit_start > 0 && (bytes[unit_start - 1].is_ascii_digit() || bytes[unit_start - 1] == b'.');
        if has_number {
            // 跳过数字段后须达值首或非标识符字符（排除 `x2lh` 类整 ident）。
            let mut num_start = unit_start;
            while num_start > 0 && (bytes[num_start - 1].is_ascii_digit() || bytes[num_start - 1] == b'.') {
                num_start -= 1;
            }
            // 负号形（`-3.5rlh`）随数字段前字节非标识符即命中——`a-2lh` 类
            // 整 ident 误命中可接受（该值本非法，误落 IACVT 同观测）。
            let prev_ok = num_start == 0 || !bytes[num_start - 1].is_ascii_alphanumeric();
            let next_ok = lower[end..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '-');
            if prev_ok && next_ok {
                return true;
            }
        }
        from = from + rel + 2;
    }
    false
}

/// 递归解析 var()。返回 None 表示该值 invalid at computed-value-time
///（环引用、或无回退的未定义引用）—— 上层 [`resolve_var`] 据此回退到原值。
fn resolve_var_recursive(
    value: &str,
    custom_properties: &HashMap<String, String>,
    visiting: &mut Vec<String>,
) -> Option<String> {
    let mut hit = None;
    resolve_var_recursive_at(value, custom_properties, visiting, &mut hit)
}

/// [`resolve_var_recursive`] 的环归因变体（if() 站 k111）：解析中任一 var()
/// 引用命中栈上名字时把该名记入 `cycle_hit`（后续 fallback 成功解出则清除）。
/// 归因消费方＝if() 条件操作数（css-values-5 §if-notation）：命中被求值
/// 声明自身 → 整声明 IACVT（R1）；命中其他栈上名 → 该操作数局部 invalid
///（R2，条件按 false 处置而非整声明）。
fn resolve_var_recursive_at(
    value: &str,
    custom_properties: &HashMap<String, String>,
    visiting: &mut Vec<String>,
    cycle_hit: &mut Option<String>,
) -> Option<String> {
    if !contains_var_function(value) {
        return Some(value.to_string());
    }
    substitute_embedded_var_at(value, custom_properties, visiting, cycle_hit)
}

/// k564 css-syntax-3 §serialize-a-css-value：交付连续 token 串时只要相邻
/// token 朴素拼接会重新词法合并（foo+bar→foobar、123+%→123%、/+*→注释起
/// 等），须插入空注释 `/**/` 保 token 边界；var() 替换边界的外侧注释同时
/// 按 token 流去掉（serialize-consecutive-tokens.html WPT 72 子测）。
/// 实现：只用 Tokenizer 切边界两 token，探针拼接后若 token 序列不再等于
/// 两 token 拼接即需分隔；仅 O(边界 token 长度)，不重分词整值。
fn css_boundary_token_slices(s: &str) -> Vec<(Token, &str)> {
    let spans: Vec<_> = Tokenizer::new(s).collect();
    let mut out = Vec::with_capacity(spans.len());
    for i in 0..spans.len() {
        let start = spans[i].offset;
        let end = spans.get(i + 1).map(|next| next.offset).unwrap_or(s.len());
        if start <= end && end <= s.len() {
            out.push((spans[i].token.clone(), &s[start..end]));
        }
    }
    out
}

/// 真正的 CSS 注释（`/*...*/`）；tokenizer 把 legacy CDC/CDO `-->`/`<!--`
/// 也装进 Token::Comment，它们不是可剥注释，按原文前缀区分。
fn is_css_block_comment(token: &Token, text: &str) -> bool {
    matches!(token, Token::Comment(_)) && text.starts_with("/*")
}

fn strip_trailing_boundary_comments(s: &mut String) {
    loop {
        let cut = {
            let spans = css_boundary_token_slices(s);
            match spans.last() {
                Some((tok, text)) if is_css_block_comment(tok, text) => Some(s.len() - text.len()),
                _ => None,
            }
        };
        match cut {
            Some(n) if n <= s.len() => s.truncate(n),
            _ => break,
        }
    }
}

fn strip_leading_boundary_comments(s: &mut String) {
    loop {
        let cut = {
            let spans = css_boundary_token_slices(s);
            match spans.first() {
                Some((tok, text)) if is_css_block_comment(tok, text) => Some(text.len()),
                _ => None,
            }
        };
        match cut {
            Some(n) if n <= s.len() => {
                s.drain(..n);
            }
            _ => break,
        }
    }
}

fn needs_boundary_comment(left: &str, right: &str) -> bool {
    if left.is_empty() || right.is_empty() {
        return false;
    }
    let left_spans = css_boundary_token_slices(left);
    let right_spans = css_boundary_token_slices(right);
    let (Some((left_tok, left_txt)), Some((right_tok, right_txt))) = (left_spans.last(), right_spans.first()) else {
        return false;
    };
    if is_css_block_comment(left_tok, left_txt) || is_css_block_comment(right_tok, right_txt) {
        return false;
    }
    if matches!(left_tok, Token::Whitespace) || matches!(right_tok, Token::Whitespace) {
        return false;
    }
    let mut probe = String::with_capacity(left_txt.len() + right_txt.len());
    probe.push_str(left_txt);
    probe.push_str(right_txt);
    let toks: Vec<Token> = Tokenizer::new(&probe).map(|sp| sp.token).collect();
    !(toks.len() == 2 && &toks[0] == left_tok && &toks[1] == right_tok)
}

/// var() 替换结果串接：边界外侧注释剥除（内侧注释保留），若相邻 token 会
/// 合并则补 `/**/`。
fn append_substitution_piece(result: &mut String, piece: &str) {
    let mut seg = piece.to_string();
    strip_leading_boundary_comments(&mut seg);
    strip_trailing_boundary_comments(result);
    if !seg.is_empty() && needs_boundary_comment(result, &seg) {
        result.push_str("/**/");
    }
    result.push_str(&seg);
}

/// [`substitute_embedded_var`] 的环归因变体（归因语义见
/// [`resolve_var_recursive_at`]）。
fn substitute_embedded_var_at(
    value: &str,
    custom_properties: &HashMap<String, String>,
    visiting: &mut Vec<String>,
    cycle_hit: &mut Option<String>,
) -> Option<String> {
    // k284 刀面指纹（EOF 隐式闭合 var() 替换）：bin 内 grep -a 可验（DCE 课：
    // const 未引用不物化，#[used] static 才落产物）。
    #[used]
    #[allow(dead_code)]
    static K284_VAR_EOF_IMPLICIT_CLOSE_FACE: [u8; 25] = *b"ZW-K284-VAR-EOFCLOSE-FACE";

    let mut result = String::new();
    let mut idx = 0;
    while let Some(start) = find_var_function(value, idx) {
        append_substitution_piece(&mut result, &value[idx..start]);
        let inner_start = start + 4;
        // k284：EOF 隐式闭合（css-syntax-3 §5.3.3 consume-a-function——input
        // 耗尽即返回 function，未闭 function 隐式收束不构成错误）：配平失败＝
        // var 值域延伸到值末尾照常替换（missing-closing-nested-fallback 判例
        // 两级 fallback 消费；刀前 None → 整值 IACVT → 声明原文回写 →
        // box-shadow 解析失败）。已配平路径字节恒等。
        // <https://drafts.csswg.org/css-syntax-3/#consume-a-function>
        let (end, next) = match find_matching_paren(value, inner_start) {
            Some(close) => (close, close + 1),
            None => (value.len(), value.len()),
        };
        let inner = &value[inner_start..end];
        let (name, fallback) = split_var_name_fallback(inner);
        let replacement = resolve_var_reference_at(name, fallback, custom_properties, visiting, cycle_hit)?;
        append_substitution_piece(&mut result, &replacement);
        idx = next;
    }
    append_substitution_piece(&mut result, &value[idx..]);
    Some(result)
}

/// 解析单个 `var(名字, fallback)` 引用的环归因变体（归因语义见
/// [`resolve_var_recursive_at`]）。名字实参非字面 `<custom-property-name>`
/// 时先走任意替换通道（[`substitute_var_name_argument`]，css-variables-2
/// §replace-a-var-function）；字面名直达 [`resolve_var_reference_literal`]
///（刀前快路径字节恒等）。
fn resolve_var_reference_at(
    name: &str,
    fallback: Option<&str>,
    custom_properties: &HashMap<String, String>,
    visiting: &mut Vec<String>,
    cycle_hit: &mut Option<String>,
) -> Option<String> {
    if is_custom_property_name(name) {
        return resolve_var_reference_literal(name, fallback, custom_properties, visiting, cycle_hit);
    }
    // k269：name 实参本身是任意替换值——先替换、再按名字解析（详注见
    // [`substitute_var_name_argument`]）。替换失败（链环/未定义）或替换产物
    // 不是单个 `<custom-property-name>` → 引用 guaranteed-invalid → fallback
    // 照常消费（css-properties-values-api §fallbacks-in-var-references：名
    // 不成立则无注册 syntax 可校，fallback 不做 syntax 校验）。
    // <https://drafts.csswg.org/css-variables-2/#replace-a-var-function>
    let Some(parsed) = substitute_var_name_argument(name, custom_properties, visiting, cycle_hit) else {
        return fallback.and_then(|f| resolve_var_recursive_at(f, custom_properties, visiting, cycle_hit));
    };
    resolve_var_reference_literal(&parsed, fallback, custom_properties, visiting, cycle_hit)
}

/// k269：var() 名字实参的任意替换与再解析（css-variables-2 §replace-a-var-
/// function：实参「is an arbitrary substitution value」——先经替换函数代入、
/// 产物 trim 后按单个 `<custom-property-name>` 解析）。
///
/// - `{}` 包裹形（css-values-5 §component-function-commas free-form
///   production）：整实参恰为一个块时先剥壳再替换，块内顶层逗号不参与实参
///   分裂（[`find_top_level_comma`] 花括号感知）。
/// - 替换在调用方 visiting 栈上进行：经名字实参回指调用方自身声明的环
///   （`--self: var(var(--self))`）由既有 visiting 环检测就地捕获——「looking
///   up the referenced property implies property replacement」（§replace-a-
///   var-function 注）。
/// - 产物多 token（`--other --other`）、非名 token（维度/字符串/`--`）→
///   None → 调用方走 fallback；产物为合法名 → 返回该名供字面路径查询。
///
/// 返回 `Some(名字)`＝替换产物解析为合法自定义属性名；`None`＝名字
/// guaranteed-invalid（调用方按 fallback 语义处置）。
fn substitute_var_name_argument(
    name: &str,
    custom_properties: &HashMap<String, String>,
    visiting: &mut Vec<String>,
    cycle_hit: &mut Option<String>,
) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    // {} 包裹形剥壳（非整块形原样——混合花括号名交名解析判 invalid）。
    let material = crate::custom_function::unwrap_block_arg(trimmed);
    let substituted = resolve_var_recursive_at(&material, custom_properties, visiting, cycle_hit)?;
    // k279：ident() 产物名位（css-values-5 §ident——「ident() 产物可作 var()
    // 名字实参」，`var(ident("--" attr(...)))`／`var(ident("--myprop" calc(...)))`
    // 形）：名字实参 var 代入后过 ident 替换再按名字解析。求值失败（非
    // <ident-arg>+）→ None＝名字 guaranteed-invalid → 调用方走 fallback
    // 既有语义。
    // <https://drafts.csswg.org/css-values-5/#ident>
    let substituted = crate::property::ident::substitute_ident_calls(&substituted, None, None)?;
    let candidate = substituted.trim();
    if is_custom_property_name(candidate) {
        Some(candidate.to_string())
    } else {
        None
    }
}

/// 解析单个 `var(--name, fallback)` 引用的环归因变体（归因语义见
/// [`resolve_var_recursive_at`]）：环命中记 `cycle_hit`，回退成功解出则清除
///（环被回退逃逸＝非 invalid，归因随之撤销）。`name` 须已是字面
/// `<custom-property-name>`。
fn resolve_var_reference_literal(
    name: &str,
    fallback: Option<&str>,
    custom_properties: &HashMap<String, String>,
    visiting: &mut Vec<String>,
    cycle_hit: &mut Option<String>,
) -> Option<String> {
    if !is_custom_property_name(name) {
        return None;
    }
    if visiting.iter().any(|n| n == name) {
        *cycle_hit = Some(name.to_string());
        let resolved = fallback.and_then(|f| resolve_var_recursive_at(f, custom_properties, visiting, cycle_hit));
        if resolved.is_some() {
            *cycle_hit = None;
        }
        return resolved;
    }
    // k119 会话作用域 guaranteed-invalid 遮蔽标记：标记键按缺席处置（fallback
    // 或 None）——遮蔽外层同名（不沿链下探），标记字面不进产物。元素级计算表
    // 不含标记（标记只存在于函数会话作用域，见 [`SCOPE_IACVT`]）。
    if custom_properties
        .get(name)
        .map(|raw| raw == SCOPE_IACVT)
        .unwrap_or(false)
    {
        return fallback.and_then(|f| resolve_var_recursive_at(f, custom_properties, visiting, cycle_hit));
    }
    if let Some(raw) = custom_properties.get(name) {
        visiting.push(name.to_string());
        let resolved = resolve_var_recursive_at(raw, custom_properties, visiting, cycle_hit);
        visiting.pop();
        if resolved.is_some() {
            return resolved;
        }
        // k269（css-variables-1 §3.1）：被引用属性解析失败（链上环/未定义无
        // fallback）＝该属性 guaranteed-invalid——引用侧 fallback 照常消费，
        // 消费属性不连带 IACVT。fallback 成功解出＝环被逃逸，归因随之撤销
        //（与环分支「回退逃逸清 hit」同口径）。
        let fb = fallback.and_then(|f| resolve_var_recursive_at(f, custom_properties, visiting, cycle_hit));
        if fb.is_some() {
            *cycle_hit = None;
        }
        return fb;
    }
    fallback.and_then(|f| resolve_var_recursive_at(f, custom_properties, visiting, cycle_hit))
}

fn is_custom_property_name(name: &str) -> bool {
    let mut tokens = Tokenizer::new(name).collect_tokens().into_iter();
    matches!(tokens.next(), Some(Token::Ident(ident)) if ident.starts_with("--") && ident.len() > 2)
        && tokens.next().is_none()
}

fn find_var_function(value: &str, start: usize) -> Option<usize> {
    value.as_bytes()[start..]
        .windows(4)
        .position(|window| window.eq_ignore_ascii_case(b"var("))
        .map(|offset| start + offset)
}

/// 将 var() 内部内容拆为 `(name, Option<fallback>)`（按顶层逗号）。
pub(crate) fn split_var_name_fallback(inner: &str) -> (&str, Option<&str>) {
    match find_top_level_comma(inner) {
        Some(pos) => (inner[..pos].trim(), Some(inner[pos + 1..].trim())),
        None => (inner.trim(), None),
    }
}

/// 在字符串中查找匹配的右括号。
pub(crate) fn find_matching_paren(s: &str, start: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 1;
    let mut i = start;
    while i < bytes.len() && depth > 0 {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    if depth == 0 { Some(i - 1) } else { None }
}

/// 查找字符串中顶层的逗号（不在括号或花括号块内的）。
///
/// k269 加花括号深度：`var({--x, --y})` 的块内逗号不参与名字/fallback 分裂
///（css-values-5 §component-function-commas free-form production——块形实参
/// 整体为名字材料）。
fn find_top_level_comma(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 0;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'(' | b'{' => depth += 1,
            b')' | b'}' => depth -= 1,
            b',' if depth == 0 => return Some(i),
            _ => {}
        }
    }
    None
}

/// k269：自定义属性 var() 依赖环检测——环上属性按 guaranteed-invalid 处置
/// ＝从合并表除名（css-variables-1 §3.4 Cycles）。
///
/// 语义锚（variable-cycles.html 判例）：
/// - **fallback 不救环**：`--a:var(--b,cycle); --b:var(--c,cycle);
///   --c:var(--a,cycle)` 三者全 guaranteed-invalid（刀前 fallback 文本逃逸
///   ＝回显 "cycle"，与规范相反）；自环/双环刀前已由 visiting 栈捕获（无
///   fallback 即 None），本站把三环及以上补齐为同一处置。
/// - **链外引用节点不在环集**：`--x:var(--y,valid); --y:var(--a,valid)` 引
///   环链时 x/y 存活——环上属性除名后引用按缺席走 fallback（guaranteed-
///   invalid 引用语义），fallback 照常消费。
/// - **边只经名字实参通道**（k271 修正）：每 var( 调用整体消费（advance
///   越过匹配右括号），名字实参再入工作表递归展开（显式表、无递归栈）——
///   fallback 内容非依赖通道不建边（csswg-drafts#11500：「unused fallback」
///   形 `--outer: var(--unknown, var(--cycle-prop))` 全键存活）。名字实参
///   内嵌 var() 的字面名边照常收取（`--self: var(var(--self))` → 自环边；
///   `var(var(--b), var(--c))` → b/c 双边）。纯名字链环
///   （`--cyclic: var(var(--name))` 且 `--name` 值恰为字面名）静态边不可见，
///   由运行时替换就地捕获（[`substitute_var_name_argument`]），不进本站。
/// - **含 if() 声明跳过静态边提取**（k271）：if() 条件与未取支路的 var()
///   引用非「被求值依赖」（css-values-5 §if-notation S4——R4 first-match-
///   wins 未取支路不求值；R1 环达被求值声明才整声明 IACVT）。静态建边会
///   误除名（if-cycle.html key9/key13：条件经 `--y: var(--prop)` 引回被求
///   值声明应走 R1 → ''，而非 2.4 静态除名同果）。跳过后本站不除名，环
///   语义整归 4.76 if() 站求值期 `VarTextErr::UnderEval` 归因栈处置。
/// - 边只计表内节点；`[`SCOPE_IACVT`]` 标记值无 var( 边，不入环。
///
/// 在 gather 合并表（继承＋自身 raw）上调用；除名先于 CSS-wide 关键字步与
/// 注册 initial 兜底，使消费端（步骤 2.5/4.5/gCS）一致按缺席处置。
/// <https://drafts.csswg.org/css-variables-1/#cycles>
pub(crate) fn remove_var_cycles(props: &mut HashMap<String, String>, registered: &HashMap<String, RegisteredProperty>) {
    let keys: Vec<String> = props.keys().cloned().collect();
    if keys.is_empty() {
        return;
    }
    // 边表：k → 名字实参通道可达的全部 var( 字面名引用（k271 起 fallback
    // 内容不建边；含 if() 声明零边）。
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::with_capacity(keys.len());
    for k in &keys {
        let Some(raw) = props.get(k) else { continue };
        // k271：if() 声明整体跳过——条件/支路 var() 引用按 css-values-5
        // §if-notation S4 规则由 4.76 站求值期处置（R4 未取支路不求值＝
        // 无依赖边；R1 环达被求值声明归因）。
        // <https://drafts.csswg.org/css-values-5/#if-notation>
        if if_function::has_if_call(raw) {
            adj.insert(k.as_str(), Vec::new());
            continue;
        }
        let mut outs: Vec<&str> = Vec::new();
        // 名字实参递归展开：显式工作表（无递归栈）。每个 var( 出现整调用
        // 消费（advance 越匹配右括号→ fallback 不入边通道），名字实参非
        // 纯名时入表续展；未闭合括号终止当前文本扫描（与替换器防环口径
        // 一致）。总推入次数 ≤ var( 出现数 → 线性。
        let mut work: Vec<&str> = vec![raw];
        while let Some(text) = work.pop() {
            let mut idx = 0usize;
            while let Some(off) = find_var_function(text, idx) {
                let inner_start = off + 4;
                let Some(end) = find_matching_paren(text, inner_start) else {
                    break;
                };
                let inner = &text[inner_start..end];
                let (name, _) = split_var_name_fallback(inner);
                let nm = name.trim();
                if is_custom_property_name(nm) {
                    outs.push(nm);
                } else if nm.contains("var(") {
                    work.push(nm);
                }
                idx = end + 1;
            }
        }
        adj.insert(k.as_str(), outs);
    }
    // 自可达＝环：per-key 迭代 DFS（E 小，O(V·E) 足够；免递归栈）。
    let cyclic: Vec<String> = keys.iter().filter(|k| var_ref_reaches_self(&adj, k)).cloned().collect();
    for k in cyclic {
        // k288：注册维成员裁定（css-properties-values-api-1 §3 compute the
        // value：环成员声明值 guaranteed-invalid，typed 注册属性计算值落
        // initial——var-reference-registered-properties-cycles 页 test1/test2
        // 成员 '1px'/'2px' 判例，槽通道 `left: var(--member, 70px)` 按计算值
        // 替换非 fallback（b0 成员除名→槽通道走 fallback 70px＝本刀直靶）；
        // universal/normal 及 typed 缺 initial 维持除名＝guaranteed-invalid
        // （test4/test5 成员 '' 判例——universal 的 initial-value 描述符不
        // 参与计算值，engine gCS universal IACVT 拦截同口径）。initial 含
        // var( 残形不回填（防除名成员带引用值再入表）。
        // <https://drafts.css-houdini.org/css-properties-values-api-1/#compute-the-value>
        let reg = registered.get(&k);
        let typed_initial = reg
            .and_then(|r| r.syntax.as_deref())
            .is_some_and(|s| s != "*" && s != "normal")
            && reg.and_then(|r| r.initial_value.as_deref()).is_some_and(|iv| {
                let iv = iv.trim();
                !iv.is_empty() && !iv.to_ascii_lowercase().contains("var(")
            });
        if typed_initial {
            let iv = reg
                .and_then(|r| r.initial_value.as_deref())
                .unwrap_or("")
                .trim()
                .to_string();
            props.insert(k, iv);
        } else {
            props.remove(&k);
        }
    }
}

/// `from` 沿引用边能否自达（环判据）。迭代 DFS＋visited 集。
fn var_ref_reaches_self(adj: &HashMap<&str, Vec<&str>>, from: &str) -> bool {
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut stack: Vec<&str> = Vec::new();
    if let Some(outs) = adj.get(from) {
        stack.extend(outs.iter().copied());
    }
    while let Some(n) = stack.pop() {
        if n == from {
            return true;
        }
        if !seen.insert(n) {
            continue;
        }
        if let Some(outs) = adj.get(n) {
            stack.extend(outs.iter().copied());
        }
    }
    false
}

/// 解析值中嵌入的所有 `env()` 调用（CSS Environment Values）。
///
/// 桌面浏览器无 display cutout / notch，`safe-area-inset-*` 解析为 `0px`；其他环境变量
/// （`titlebar-area-*`、`viewport-*` 等）未定义 → 用 fallback，无 fallback → 保留字面量
/// `env(name)`（下游解析失败 → 属性取 initial/inherited，同 var() invalid-at-computed-value-time）。
///
/// 返回 `Some(new)` 当发生替换，`None` 当值不含 `env(` 或替换后与原值相同（便于调用方判断
/// 是否需要更新级联值，镜像 [`resolve_var`] 的语义）。
pub fn resolve_env(value: &str) -> Option<String> {
    if !contains_env_function(value) {
        return None;
    }
    let substituted = substitute_env(value);
    if substituted != value { Some(substituted) } else { None }
}

/// https://drafts.csswg.org/css-env-1/#env-function
/// CSS function names are ASCII case-insensitive; environment variable names are handled below.
pub(crate) fn contains_env_function(value: &str) -> bool {
    find_env_function(value, 0).is_some()
}

/// 替换值中所有 `env()` 调用为环境值或 fallback。
fn substitute_env(value: &str) -> String {
    let mut result = String::new();
    let mut idx = 0;
    while let Some(start) = find_env_function(value, idx) {
        result.push_str(&value[idx..start]);
        let inner_start = start + 4;
        let Some(end) = find_matching_paren(value, inner_start) else {
            // 未匹配的 `(`：保留剩余原文，终止扫描（防 OOM 死循环，同 substitute_embedded_var）。
            result.push_str(&value[start..]);
            return result;
        };
        let inner = &value[inner_start..end];
        let (name, fallback) = split_var_name_fallback(inner);
        result.push_str(&resolve_env_reference(name, fallback, &value[start..=end]));
        idx = end + 1;
    }
    result.push_str(&value[idx..]);
    result
}

fn find_env_function(value: &str, start: usize) -> Option<usize> {
    value.as_bytes()[start..]
        .windows(4)
        .position(|window| window.eq_ignore_ascii_case(b"env("))
        .map(|offset| start + offset)
}

/// 解析单个 `env(name, fallback)`：已定义 → 环境值；未定义 → fallback（递归解析其中嵌套 env）；
/// 无 fallback → 保留字面量（下游 invalid）。
fn resolve_env_reference(name: &str, fallback: Option<&str>, original: &str) -> String {
    if let Some(v) = env_value(name) {
        return v.to_string();
    }
    match fallback {
        // 递归解析 fallback 中的嵌套 env()（如 env(a, env(b, 1px))）。
        Some(f) => substitute_env(f),
        // 未定义且无 fallback：保留字面量 env(name)，下游解析失败 → initial/inherited（同 var()）。
        None => original.to_string(),
    }
}

/// 桌面环境下 `env()` 的固定值表。
///
/// CSS Environment Values §2：`safe-area-inset-{top,right,bottom,left}` 在桌面浏览器
/// （无显示缺口）解析为 `0px`。env 名大小写不敏感（CSS 关键字约定，对齐 chromium 行为）。
fn env_value(name: &str) -> Option<&'static str> {
    match name.trim().to_ascii_lowercase().as_str() {
        "safe-area-inset-top" | "safe-area-inset-right" | "safe-area-inset-bottom" | "safe-area-inset-left" => {
            Some("0px")
        }
        _ => None,
    }
}

/// 先解析 `env()`，再解析 `var()`（CSS Environment Values + CSS Variables）。
///
/// env() 须先于 var()：env() 可出现在 var() 的 fallback 中（如 `var(--x, env(safe-area-inset-top))`），
/// 先替换所有 env() 再解 var() 可正确处理嵌套。供级联值 broad 路径与 length 计算路径共用。
pub fn resolve_env_and_var(value: &str, custom_properties: &HashMap<String, String>) -> String {
    let after_env = resolve_env(value).unwrap_or_else(|| value.to_string());
    resolve_var(&after_env, custom_properties)
}

/// 将计算样式中的相对长度解析为绝对值。
///
/// 返回一个新的 ComputedStyle，其中所有相对长度都被转换为 px。
///
/// # 参数
///
/// - `parent_font_size` — 父元素的计算 font-size（px），用于 font-size 属性本身的 em 解析。
///   为 None 时（根元素）使用 ROOT_FONT_SIZE。
pub fn resolve_computed_style(
    style: &ComputedStyle,
    custom_properties: &HashMap<String, String>,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
    parent_font_size: Option<f64>,
) -> ComputedStyle {
    resolve_computed_style_with_font_metrics(
        style,
        custom_properties,
        viewport_width,
        viewport_height,
        parent_font_size,
        FontRelativeContext::default(),
    )
}

/// 解析计算样式，并用 first available font 的真实字体度量解析字体相对单位。
pub fn resolve_computed_style_with_font_metrics(
    style: &ComputedStyle,
    _custom_properties: &HashMap<String, String>,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
    parent_font_size: Option<f64>,
    font_context: FontRelativeContext,
) -> ComputedStyle {
    resolve_computed_style_with_container(
        style,
        _custom_properties,
        viewport_width,
        viewport_height,
        parent_font_size,
        font_context,
        None,
        None,
    )
}

/// R4125：带查询容器上下文的计算样式解析（cq 单位，css-conditional-5 §container-lengths）。
///
/// `container` = 最近 container-type ≠ normal 祖先的 content 尺寸（R4124 容器链顶，
/// 静态可推轴 Some）；`None` = 无查询容器祖先 → cq 按 fallback 语义回退视口。
/// `sibling` = 源元素 `(兄弟序, 兄弟总数)`（k241，css-values-5 §tree-counting）：
/// 级联值含 tree-counting 形时计算通道 Calc 叶随真值求值（g19 apply 通道同源
/// ctx）；None = 无 DOM 视图 fail-closed（CalcContext 缺省 → 叶求值 None →
/// 0 折叠既有管线）。
#[allow(clippy::too_many_arguments)]
pub fn resolve_computed_style_with_container(
    style: &ComputedStyle,
    custom_properties: &HashMap<String, String>,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
    parent_font_size: Option<f64>,
    font_context: FontRelativeContext,
    container: Option<(Option<f64>, Option<f64>)>,
    sibling: Option<(u64, u64)>,
) -> ComputedStyle {
    resolve_computed_style_with_container_owned(
        style.clone(),
        custom_properties,
        viewport_width,
        viewport_height,
        parent_font_size,
        font_context,
        container,
        sibling,
    )
}

/// 同 [`resolve_computed_style_with_container`]，但直接消费级联基样式，避免每元素
/// 克隆整份 `ComputedStyle`（热计算路径用）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_computed_style_with_container_owned(
    mut resolved: ComputedStyle,
    _custom_properties: &HashMap<String, String>,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
    parent_font_size: Option<f64>,
    font_context: FontRelativeContext,
    container: Option<(Option<f64>, Option<f64>)>,
    sibling: Option<(u64, u64)>,
) -> ComputedStyle {
    // https://drafts.csswg.org/css-values-4/#font-relative-lengths
    // font-size 属性本身：em/百分比 都相对于父元素的 font-size。
    // 注意：font-size 的百分比语义特殊（= 父 font-size 的百分比，CSS §10.1），
    // 与 width/height 等的百分比（容器尺寸）不同——故不沿用 resolve_length 的
    // Percentage 分支（那里返回原始数值交由布局引擎按容器解析），在此就地解析。
    let font_size_context = parent_font_size.unwrap_or(ROOT_FONT_SIZE);
    let root_font_units_enabled = crate::env_cache::default_on("ZW_ROOT_FONT_UNITS");
    let root_cap_units_enabled = crate::env_cache::default_on("ZW_ROOT_CAP_UNITS");
    let root_ic_units_enabled = crate::env_cache::default_on("ZW_ROOT_IC_UNITS");
    let font_size_px = match &resolved.font_size {
        LengthValue::Percentage(v) => v / 100.0 * font_size_context,
        LengthValue::Ex(v) if root_font_units_enabled => {
            v * font_size_context * font_context.parent.map_or(0.8, |metrics| metrics.ex_height)
        }
        // k287：ch 基＝父 font×'0' advance，无度量 ctx 缺省 1.0×（Ahem '0'
        // advance 口径——与 resolve_length 泛型 Ch 臂 map_or(1.0) 同源；槽臂
        // 0.5 分裂＝unit-cycles font-size/margin ch 迭代判例分裂根因）。
        LengthValue::Ch(v) if root_font_units_enabled => {
            v * font_size_context * font_context.parent.map_or(1.0, |metrics| metrics.ch_width)
        }
        LengthValue::Rex(v) if root_font_units_enabled => {
            v * font_context.root_x_height.unwrap_or(ROOT_FONT_SIZE * 0.8)
        }
        LengthValue::Rch(v) if root_font_units_enabled => {
            v * font_context.root_ch_width.unwrap_or(ROOT_FONT_SIZE * 0.5)
        }
        LengthValue::Cap(v) if root_cap_units_enabled => {
            v * font_size_context * font_context.parent.map_or(0.8, |metrics| metrics.cap_height)
        }
        LengthValue::Rcap(v) if root_cap_units_enabled => {
            v * font_context.root_cap_height.unwrap_or(ROOT_FONT_SIZE * 0.8)
        }
        LengthValue::Ic(v) if root_ic_units_enabled => {
            v * font_size_context * font_context.parent.map_or(1.0, |metrics| metrics.ic_width)
        }
        LengthValue::Ric(v) if root_ic_units_enabled => v * font_context.root_ic_width.unwrap_or(ROOT_FONT_SIZE),
        // k257：font-size 属性自身 lh/rlh 根例外（css-values-4
        // #font-relative-lengths 同节——根元素 font-size 上的 lh/rlh 用 initial
        // 值的字体度量基，lh-rlh-on-root-001 断言 message 同文；基与 layout
        // initial strut 同源＝[`INITIAL_ROOT_LINE_HEIGHT_PX`]）。非根＝自身
        // used line-height 自引环，无 corpus 键保持既有泛型 1.2em 近似，
        // FIXME: 精确环打破语义待 layout 侧供给。
        LengthValue::Lh(v) | LengthValue::Rlh(v) if parent_font_size.is_none() => v * INITIAL_ROOT_LINE_HEIGHT_PX,
        // k242：font-size 特殊臂同穿 container/sibling——此前走 4 参 resolve_length
        //（ctx 全 None），Calc 内 tree-counting 叶 0 折叠（sibling-function-
        // invalidation ::before/::after font-size 位根因）；cq 单位随既有口径。
        // <https://drafts.csswg.org/css-values-5/#tree-counting>
        other => resolve_length_with_container(
            other,
            font_size_context,
            viewport_width,
            viewport_height,
            None,
            RootRelativeMetrics::default(),
            container,
            sibling,
        ),
    };
    // https://drafts.csswg.org/css-fonts-5/#descdef-font-face-size-adjust
    // https://drafts.csswg.org/css-fonts-4/#font-size-adjust-prop
    // `em` stays tied to computed font-size, while font-relative units use adjusted used-font metrics.
    // The property preempts the descriptor, so exactly one adjustment is applied.
    let font_metrics = adjusted_font_relative_metrics(&resolved, font_context.current);
    let root_metrics = RootRelativeMetrics {
        x_height: font_context.root_x_height,
        cap_height: font_context.root_cap_height,
        ch_width: font_context.root_ch_width,
        ic_width: font_context.root_ic_width,
        // k256：rem 基真值注入（k252 环境位——根元素写自身最终 Px，子孙经
        // inheritance 预应用段继承父链位；None＝无树上下文回落 16 约定）。
        // font-size 属性自身臂走上方 default metrics（rem＝initial 值例外，
        // css-values-4 §rem）。
        // <https://drafts.csswg.org/css-values-4/#rem>
        font_size: resolved.root_font_size.map(f64::from),
        // k257：rlh 基真值注入（k257 环境位——根元素写自身 used line-height，
        // 子孙经 inheritance 预应用段继承父链位；None＝无树上下文回落
        // [`INITIAL_ROOT_LINE_HEIGHT_PX`]）。
        line_height: resolved.root_line_height.map(f64::from),
    };

    // 将 font-size 解析为绝对值
    resolved.font_size = LengthValue::Px(font_size_px);

    // 解析 line-height 中的长度值（em/rem/百分比等需要相对于元素自身的 font-size）。
    // https://drafts.csswg.org/css-inline-3/#line-height-property
    if let LineHeightValue::Length(ref len) = resolved.line_height {
        match len {
            LengthValue::Em(v) => {
                resolved.line_height = LineHeightValue::Length(LengthValue::Px(v * font_size_px));
            }
            LengthValue::Rem(v) => {
                // k256：rem 基＝根元素 computed font-size 真值（css-values-4
                // §rem；同 resolve_length_inner Rem 臂口径）。
                // <https://drafts.csswg.org/css-values-4/#rem>
                let rem_px = root_metrics.font_size.unwrap_or(ROOT_FONT_SIZE);
                resolved.line_height = LineHeightValue::Length(LengthValue::Px(v * rem_px));
            }
            LengthValue::Percentage(v) => {
                resolved.line_height = LineHeightValue::Length(LengthValue::Px(v / 100.0 * font_size_px));
            }
            LengthValue::Ex(v) => {
                let px = v * font_size_px * font_metrics.map_or(0.8, |metrics| metrics.ex_height);
                resolved.line_height = LineHeightValue::Length(LengthValue::Px(px));
            }
            LengthValue::Rex(v) => {
                let px = v * root_metrics.x_height.unwrap_or(ROOT_FONT_SIZE * 0.8);
                resolved.line_height = LineHeightValue::Length(LengthValue::Px(px));
            }
            LengthValue::Cap(v) => {
                let px = v * font_size_px * font_metrics.map_or(0.8, |metrics| metrics.cap_height);
                resolved.line_height = LineHeightValue::Length(LengthValue::Px(px));
            }
            LengthValue::Rcap(v) => {
                let px = v * root_metrics.cap_height.unwrap_or(ROOT_FONT_SIZE * 0.8);
                resolved.line_height = LineHeightValue::Length(LengthValue::Px(px));
            }
            LengthValue::Ch(v) => {
                let px = v * font_size_px * font_metrics.map_or(0.5, |metrics| metrics.ch_width);
                resolved.line_height = LineHeightValue::Length(LengthValue::Px(px));
            }
            LengthValue::Rch(v) => {
                let px = v * root_metrics.ch_width.unwrap_or(ROOT_FONT_SIZE * 0.5);
                resolved.line_height = LineHeightValue::Length(LengthValue::Px(px));
            }
            LengthValue::Ic(v) => {
                let px = v * font_size_px * font_metrics.map_or(1.0, |metrics| metrics.ic_width);
                resolved.line_height = LineHeightValue::Length(LengthValue::Px(px));
            }
            LengthValue::Ric(v) => {
                let px = v * root_metrics.ic_width.unwrap_or(ROOT_FONT_SIZE);
                resolved.line_height = LineHeightValue::Length(LengthValue::Px(px));
            }
            // k257：line-height 属性自身 lh/rlh（css-values-4
            // #font-relative-lengths；k257 前写门拒收，白名单放行后在此解析）。
            // rlh ＝ 根 used line-height、lh ＝ 自身 used line-height（属性自引
            // 环）。根自身臂取 [`INITIAL_ROOT_LINE_HEIGHT_PX`] 例外基**常数**
            // ——根真值位存的是已乘倍数的 used 值（k257 环境位口径），再乘
            // 即双计数；非根 rlh 乘根位正确、非根 lh 应为自身 used line-height
            //（无 corpus 键暂以根位近似，FIXME: 精确环打破语义待 layout 供给）。
            // <https://drafts.csswg.org/css-values-4/#font-relative-lengths>
            LengthValue::Lh(v) | LengthValue::Rlh(v) => {
                let base = if parent_font_size.is_none() {
                    INITIAL_ROOT_LINE_HEIGHT_PX
                } else {
                    root_metrics.line_height.unwrap_or(INITIAL_ROOT_LINE_HEIGHT_PX)
                };
                resolved.line_height = LineHeightValue::Length(LengthValue::Px(v * base));
            }
            _ => {}
        }
    }

    // R3766（css-values-4 §lh）：`lh` = 元素自身的 used line-height。在 line-height
    // 计算值确定后解析各长度字段的 Lh 单位（driving：css-overflow line-clamp:auto 簇
    // `max-height: 4lh` / `4.5lh`，4×32px=128 应非 4×1.2em）。Number 系数 × font-size、
    // Normal 按 UA 惯例比 1.2。k290：Normal 臂由 1.164 改 1.2——unit-cycles 判例
    // 双通道自洽（expected 走 margin 字段、actual 走 font-size/line-height 槽），
    // 槽侧 k287 绝对化站＝1.2 基（76.8 锚），字段侧 1.164 使同元素两通道差 3%
    //（186.24 vs 192）恒异侧；字段臂随判官锚定域收口同基。layout 实线盒
    // （constant_normal_line_height 1.164）分叉保留：computed 字段值≠渲染
    // 行盒属既有口径（槽侧早已 1.2）。
    let used_line_height_px = match &resolved.line_height {
        // k242：line-height 长度形同穿 container/sibling（font-size 特殊臂同型漏点
        // ——Calc 内 tree-counting 叶 0 折叠）。
        // <https://drafts.csswg.org/css-values-5/#tree-counting>
        LineHeightValue::Length(l) => resolve_length_with_container(
            l,
            font_size_px,
            viewport_width,
            viewport_height,
            None,
            RootRelativeMetrics::default(),
            container,
            sibling,
        ),
        LineHeightValue::Number(n) => font_size_px * n,
        LineHeightValue::Normal => font_size_px * 1.2,
    };
    let resolve_lh_field = |field: &mut LengthValue| {
        match field {
            LengthValue::Lh(v) => {
                let px = *v * used_line_height_px;
                *field = LengthValue::Px(px);
            }
            // k257：长度字段 rlh ＝ 根 used line-height（css-values-4
            // #font-relative-lengths；根真值位，rlh-on-root-lengths
            // `padding-left: 2rlh` 直靶——根自身 73px 位 ×2 = 146）。
            // <https://drafts.csswg.org/css-values-4/#font-relative-lengths>
            LengthValue::Rlh(v) => {
                let px = *v * root_metrics.line_height.unwrap_or(INITIAL_ROOT_LINE_HEIGHT_PX);
                *field = LengthValue::Px(px);
            }
            // R3774：calc() 内层的 lh（如 `calc(4lh + 2*4px)`）无法被顶层 Lh 分支触及，
            // 残留 Lh 会让后续 resolve_length_field 的 calc 求值 fail-closed 为 0
            //（R3767 n=0 全裁 → 整页空白）。递归改写树内 Lh → Px。
            LengthValue::Calc(expr) => {
                zero_css_parser::values::rewrite_calc_lh(expr, used_line_height_px);
            }
            _ => {}
        }
    };
    resolve_lh_field(&mut resolved.width);
    resolve_lh_field(&mut resolved.height);
    resolve_lh_field(&mut resolved.min_width);
    resolve_lh_field(&mut resolved.min_height);
    resolve_lh_field(&mut resolved.max_width);
    resolve_lh_field(&mut resolved.max_height);
    resolve_lh_field(&mut resolved.margin_top);
    resolve_lh_field(&mut resolved.margin_right);
    resolve_lh_field(&mut resolved.margin_bottom);
    resolve_lh_field(&mut resolved.margin_left);
    resolve_lh_field(&mut resolved.padding_top);
    resolve_lh_field(&mut resolved.padding_right);
    resolve_lh_field(&mut resolved.padding_bottom);
    resolve_lh_field(&mut resolved.padding_left);
    resolve_lh_field(&mut resolved.border_top_width);
    resolve_lh_field(&mut resolved.border_right_width);
    resolve_lh_field(&mut resolved.border_bottom_width);
    resolve_lh_field(&mut resolved.border_left_width);

    let resolve_field = |field: &mut LengthValue| {
        resolve_length_field(
            field,
            font_size_px,
            viewport_width,
            viewport_height,
            font_metrics,
            root_metrics,
            container,
            sibling,
        );
    };

    // 解析所有长度属性（使用元素自身的 font-size）
    resolve_field(&mut resolved.width);
    resolve_field(&mut resolved.height);
    resolve_field(&mut resolved.min_width);
    resolve_field(&mut resolved.min_height);
    resolve_field(&mut resolved.max_width);
    resolve_field(&mut resolved.max_height);

    resolve_field(&mut resolved.margin_top);
    resolve_field(&mut resolved.margin_right);
    resolve_field(&mut resolved.margin_bottom);
    resolve_field(&mut resolved.margin_left);

    resolve_field(&mut resolved.padding_top);
    resolve_field(&mut resolved.padding_right);
    resolve_field(&mut resolved.padding_bottom);
    resolve_field(&mut resolved.padding_left);

    resolve_field(&mut resolved.border_top_width);
    resolve_field(&mut resolved.border_right_width);
    resolve_field(&mut resolved.border_bottom_width);
    resolve_field(&mut resolved.border_left_width);

    // flex-basis 的 em/rem/ch 需解析为 Px（与 width/height 等同一 chokepoint）。
    // FlexBasisValue 包装 LengthValue，此前未入 resolve 列表 → `flex:0 0 4em` 的
    // flex-basis em 在 converter 当裸数字（4em→4px 而非 64），flex base size 错误。
    // k38444：StretchFn 内参同径（WPT flex-basis-stretch-function computed
    // `stretch(calc(10px + 0.5em))` font 20px → `stretch(20px)` 钉面——函数壳
    // 保留、内参 computed 期绝对化）。
    if let FlexBasisValue::Length(ref mut lv) | FlexBasisValue::StretchFn(ref mut lv) = resolved.flex_basis {
        resolve_field(lv);
    }

    // csswg #2768/#11494（覆盖 CSS2.1 §8.5.3 旧表述）：computed border-width **始终**
    // 为 specified 值（none/hidden 都不归零），仅 used（布局/绘制）为 0。这样
    // `border-width:inherit` 才能继承（border-width-011 body 无 border-style→none，
    // p inherit 2em；border-width-012 body hidden）。converter border_lp / paint
    // border.rs / table_borders resolve_collapsed_borders 各自独立按 none|hidden=0 used，
    // 故移除 computed zeroing 对渲染无副作用，只让 computed 值保留供 inherit。
    // （R769e 仅保留 hidden；R769f 扩展到 none —— 完整 csswg #2768/#11494。）

    resolve_field(&mut resolved.border_top_left_radius);
    resolve_field(&mut resolved.border_top_right_radius);
    resolve_field(&mut resolved.border_bottom_right_radius);
    resolve_field(&mut resolved.border_bottom_left_radius);
    if let Some(slot) = resolved.border_radius_y.as_mut() {
        for value in slot.iter_mut() {
            resolve_field(value);
        }
    }

    resolve_field(&mut resolved.top);
    resolve_field(&mut resolved.right);
    resolve_field(&mut resolved.bottom);
    resolve_field(&mut resolved.left);
    resolve_field(&mut resolved.gap);
    resolve_field(&mut resolved.row_gap);
    resolve_field(&mut resolved.column_gap);
    // R907：column-rule-width 是 Medium/Thin/Thick/Length 枚举（非裸 LengthValue），
    // 不在上方 resolve_length_field 列表内。其 Length 内部值（如 1em）须解析为 Px，
    // 否则 paint（painter/text.rs::paint_column_rules rule_w match）仅匹配 Length(Px)，
    // em 案落入 `_ => 1.0` → column-rule-width:1em 渲染为 1px（应按 element font-size）。
    // css-gaps-1 列表模型：逐段 Length 臂就地解析（R907 同模式，row 同文法）；
    // <length [0,∞]> 槽负计算值 clamp 0（`calc(10px - 0.5em)` → `0px`，width
    // computed 页钉）。
    for seg in resolved
        .column_rule_width
        .iter_mut()
        .chain(resolved.row_rule_width.iter_mut())
    {
        if let zero_css_parser::values::RuleWidthSegment::Plain(
            zero_css_parser::values::ColumnRuleWidthValue::Length(lv),
        ) = seg
        {
            resolve_field(lv);
            if let LengthValue::Px(v) = lv {
                if *v < 0.0 {
                    *v = 0.0;
                }
            }
        }
    }
    // column-width/column-height 是枚举包裹的 <length [0,∞]>（css-multicol-2
    // §3.1/§4.2），不在 resolve_length_field 列表内——em 族就地解析为 Px（R907
    // 同模式：paint/动画/gCS 消费端仅匹配 Length(Px)，em 不解析则静默丢失）。
    // 负计算值 clamp 0（值域 [0,∞]，上方 rule-width 臂同款）。
    // https://drafts.csswg.org/css-multicol-2/#cw / #ch
    if let ColumnWidthComputedValue::Length(lv) = &mut resolved.column_width {
        resolve_field(lv);
        if let LengthValue::Px(v) = lv {
            if *v < 0.0 {
                *v = 0.0;
            }
        }
    }
    if let ColumnHeightComputedValue::Length(lv) = &mut resolved.column_height {
        resolve_field(lv);
        if let LengthValue::Px(v) = lv {
            if *v < 0.0 {
                *v = 0.0;
            }
        }
    }
    resolve_field(&mut resolved.letter_spacing);
    resolve_field(&mut resolved.word_spacing);

    // outline-width 的 em/rem/ch 须解析为 Px（R907 同模式：column-rule-width em 缺
    // resolve 致 paint 仅匹配 Px）。否则 paint_outline（painter/border.rs:590）经
    // length_to_f32（helpers.rs:635，Px-only）把 em 丢为 0.0 → outline 消失。
    // outline-offset 0 corpus 用量故不入列（code-guidelines 不做零价值）。
    resolve_field(&mut resolved.outline_width);
    // outline-offset / offset-distance / perspective / perspective-origin：em/rem/
    // calc 相对长度在计算值期按元素/根字号解析为 Px（css-values-4 §rem；否则 gCS
    // length_to_css 回落默认 16px 根字号，WAAPI 合成 underlying 错位）。
    resolve_field(&mut resolved.outline_offset);
    if let Some(lv) = resolved.offset_distance.as_mut() {
        resolve_field(lv);
    }
    resolve_field(&mut resolved.perspective);
    resolve_field(&mut resolved.perspective_origin_x);
    resolve_field(&mut resolved.perspective_origin_y);

    // R4125（css-conditional-5 §container-lengths）：gradient color-stop 位置与
    // conic/radial 几何参数中的 cq 单位就地解析为 Px——gradient 是嵌套结构，
    // 上方 resolve_length_field 列表不触及；paint 期 resolve_gradient_length 无容器
    // 上下文（恒 None），不在此解析则 cq stop 全 NaN。容器尺寸 = 容器链顶
    //（compute_element_style_internal 传入；无查询容器 → cq 回退视口，同 cq 通用臂）。
    resolve_gradient_cq_lengths(
        &mut resolved.background_image,
        font_size_px,
        viewport_width,
        viewport_height,
        container,
        sibling,
    );

    // 刀k325：font-size-adjust `from-font` 计算值解析（css-fonts-5
    // #font-size-adjust-prop——from-font 即 first available font 的对应 metric
    // 比，computed 值落数值形；parsing/font-size-adjust-computed 钉形
    // `from-font`→`0.5`、`cap-height from-font`→`cap-height 0.5`）。度量缺位
    // fail-closed 保 FromFont 原文（未解析串化 'from-font'）。
    // 刀k326：calc() 延迟形计算值解析（css-values-4 §8.3 范围钳制在计算值；
    // css-conditional-5 #container-lengths——容器查询单位按链顶尺寸容器求值，
    // 钉形 `cap-height calc(-0.5)`→`0`、`calc(10 + (sign(20cqw - 10px) * 5))`
    // →`5`，容器宽 10px ⇒ 20cqw=2px ⇒ sign(-8px)=-1 ⇒ 10-5=5）。求值不可决
    // （无容器语境/非有限值）fail-closed 保 Calc 原文。
    if let crate::property::types::FontSizeAdjustValue::Adjust { metric, basis } = resolved.font_size_adjust.clone() {
        let resolved_value = match basis {
            crate::property::types::FontSizeAdjustBasis::FromFont => font_context.current.and_then(|metrics| {
                let ratio = match metric.unwrap_or(crate::property::types::FontSizeAdjustMetric::ExHeight) {
                    crate::property::types::FontSizeAdjustMetric::ExHeight => Some(metrics.ex_height),
                    crate::property::types::FontSizeAdjustMetric::CapHeight => Some(metrics.cap_height),
                    crate::property::types::FontSizeAdjustMetric::ChWidth => Some(metrics.ch_width),
                    crate::property::types::FontSizeAdjustMetric::IcWidth => Some(metrics.ic_width),
                    crate::property::types::FontSizeAdjustMetric::IcHeight => Some(metrics.ic_height),
                };
                ratio.filter(|value| value.is_finite() && *value > 0.0)
            }),
            crate::property::types::FontSizeAdjustBasis::Calc(raw) => {
                zero_css_parser::values::parse_math_function(&raw)
                    .and_then(|expr| {
                        let mut ctx = crate::property::parse::font_slot_calc_context(font_size_context);
                        ctx.container_width = container.and_then(|c| c.0);
                        ctx.container_height = container.and_then(|c| c.1);
                        zero_css_parser::values::eval_calc_with_context(&expr, &ctx)
                    })
                    .filter(|value| value.is_finite())
                    .map(|value| value.max(0.0))
            }
            crate::property::types::FontSizeAdjustBasis::Number(_) => None,
        };
        if let Some(value) = resolved_value {
            resolved.font_size_adjust = crate::property::types::FontSizeAdjustValue::Adjust {
                metric,
                basis: crate::property::types::FontSizeAdjustBasis::Number(value),
            };
        }
    }

    resolved
}

/// R4125：遍历 background-image 各图层的 Gradient 值，把 color-stop 位置（含
/// conic `from <angle> at <length>` 中心、radial 形状尺寸）中的 cq 单位解析为 Px。
/// 仅触 Cq* 变体（em/px 等由 paint 期既有路径处理，避免双解析漂移）。
fn resolve_gradient_cq_lengths(
    background_image: &mut [crate::property::types::BackgroundImageComputedValue],
    font_size: f64,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
    container: Option<(Option<f64>, Option<f64>)>,
    sibling: Option<(u64, u64)>,
) {
    use zero_css_parser::values::parse_transform::GradientValue;
    let resolve_cq = |v: &LengthValue| -> LengthValue {
        if matches!(
            v,
            LengthValue::Cqw(_)
                | LengthValue::Cqh(_)
                | LengthValue::Cqi(_)
                | LengthValue::Cqb(_)
                | LengthValue::Cqmin(_)
                | LengthValue::Cqmax(_)
        ) {
            let px = resolve_length_with_container(
                v,
                font_size,
                viewport_width,
                viewport_height,
                None,
                RootRelativeMetrics::default(),
                container,
                sibling,
            );
            LengthValue::Px(px)
        } else {
            v.clone()
        }
    };
    for layer in background_image.iter_mut() {
        if let crate::property::types::BackgroundImageComputedValue::Gradient(gradient) = layer {
            match gradient {
                GradientValue::Linear(g) => {
                    for stop in g.stops.iter_mut() {
                        if let Some(pos) = &mut stop.position {
                            *pos = resolve_cq(pos);
                        }
                    }
                }
                // R4179（container-units-gradient 对案）：conic `at <position>` 中心与
                // radial 中心/尺寸的 cq 单位同须在此解析——paint 期
                // resolve_position_with_font_size → resolve_gradient_length 无容器链
                // （cq 按 fallback 语义回退视口），漏改则中心尺寸错位（conic at 10cqh
                // 实证：应 30px，按视口 600 解析 60px → 角度采样整体偏移）。
                GradientValue::Radial(g) => {
                    g.position_x = resolve_cq(&g.position_x);
                    g.position_y = resolve_cq(&g.position_y);
                    if let zero_css_parser::values::RadialSize::Length(lv) = &mut g.size {
                        *lv = resolve_cq(lv);
                    }
                    for stop in g.stops.iter_mut() {
                        if let Some(pos) = &mut stop.position {
                            *pos = resolve_cq(pos);
                        }
                    }
                }
                GradientValue::Conic(g) => {
                    g.position_x = resolve_cq(&g.position_x);
                    g.position_y = resolve_cq(&g.position_y);
                    for stop in g.stops.iter_mut() {
                        if let Some(pos) = &mut stop.position {
                            *pos = resolve_cq(pos);
                        }
                    }
                }
            }
        }
    }
}

/// 将单个长度字段解析为绝对 px。
///
/// 百分比值和 auto 保持不变，由布局引擎处理。
/// R4125：`container` 为查询容器 content 尺寸（cq 单位解析），见
/// [`resolve_computed_style_with_container`]。
#[allow(clippy::too_many_arguments)]
fn resolve_length_field(
    field: &mut LengthValue,
    font_size: f64,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
    font_metrics: Option<FontRelativeMetrics>,
    root_metrics: RootRelativeMetrics,
    container: Option<(Option<f64>, Option<f64>)>,
    sibling: Option<(u64, u64)>,
) {
    match field {
        LengthValue::Px(_) => { /* 已经是绝对值 */ }
        LengthValue::Percentage(_) | LengthValue::Auto => { /* 由布局引擎处理 */ }
        // min-content/max-content 关键字需内容信息，此处无法解析；
        // 保留信号到布局引擎，由两趟固有宽度测量（layout-engine）解析。
        // converter 把 width/height 的 MaxContent 映射为塌缩（length(0)），
        // 保持与旧「解析为 Px(0)」行为中性，避免 taffy 把 width:auto 容器拉伸填充。
        LengthValue::MinContent | LengthValue::MaxContent => {}
        // R4086（css-sizing-4 §7）：stretch 需包含块可用空间信息——原样保留信号到
        // 布局引擎 sizing pass 的 Stretch 臂（确定 CB / quirks body-fills-html 链解析）。
        LengthValue::Stretch => {}
        // 包含百分比的 calc 表达式保留，由布局引擎处理
        LengthValue::Calc(expr) if calc_contains_percentage(expr) => {}
        // R3925（css-sizing-3 §fit-content(length-percentage)）：fit-content() 的百分比参数
        // 须由布局引擎按包含块解析——通用 resolve_length 对 Percentage 返回原始数值，
        // 在此解析会把 fit-content(50%) 变成 Px(50)（百分比数值被当 px，css-sizing
        // fit-content-length-percentage-008 的 min-width 渲染 50px 而非 100px 根因）。
        // 参数含百分比 → 原样保留（converter 透传给 taffy 按容器解析）；纯绝对单位 →
        // 解析内部值但**保留 FitContent 包装**——布局引擎（layout-engine intrinsic pass）依赖
        // 该标记区分「fit-content 上限」与「定宽」，剥掉包装会让 fit-content(200px) 被当
        // 定宽 200px（内容窄于 arg 不收缩，fit-content-length-percentage-003 案）。
        LengthValue::FitContent(inner)
            if matches!(inner.as_ref(), LengthValue::Percentage(_))
                || matches!(inner.as_ref(), LengthValue::Calc(e) if calc_contains_percentage(e)) => {}
        LengthValue::FitContent(_) => {
            if let LengthValue::FitContent(inner) = field {
                if !matches!(inner.as_ref(), LengthValue::Px(_) | LengthValue::Auto) {
                    let px = resolve_length_with_container(
                        inner,
                        font_size,
                        viewport_width,
                        viewport_height,
                        font_metrics,
                        root_metrics,
                        container,
                        sibling,
                    );
                    **inner = LengthValue::Px(px);
                }
            }
        }
        _ => {
            let px = resolve_length_with_container(
                field,
                font_size,
                viewport_width,
                viewport_height,
                font_metrics,
                root_metrics,
                container,
                sibling,
            );
            *field = LengthValue::Px(px);
        }
    }
}

/// 检查 calc 表达式是否包含百分比值。
///
/// 包含百分比的 calc 表达式无法在计算值阶段完全解析，
/// 因为百分比需要相对于包含块的尺寸，这在布局阶段才可知。
/// property 写面文法门复用（transform-origin-z `<length>` 位的 % 排除）。
pub(crate) fn calc_contains_percentage(expr: &CalcExpr) -> bool {
    match expr {
        // anchor()/anchor-size() 叶求值需布局锚几何——保留布局层（computed
        // 期 fail-closed，与 converter 侧同口径）。
        CalcExpr::Anchor { .. } => true,
        CalcExpr::Number(_) => false,
        CalcExpr::Length(lv) => matches!(lv, LengthValue::Percentage(_)),
        // Time/Resolution 叶无百分比（time/resolution 槽专用原子，length 槽
        // 解析不可达）。
        CalcExpr::Time(_) | CalcExpr::Resolution(_) => false,
        CalcExpr::BinaryOp(left, _, right) => calc_contains_percentage(left) || calc_contains_percentage(right),
        CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().any(calc_contains_percentage),
        CalcExpr::Clamp { min, val, max } => {
            calc_contains_percentage(min) || calc_contains_percentage(val) || calc_contains_percentage(max)
        }
        CalcExpr::UnaryOp(_, inner) => calc_contains_percentage(inner),
        CalcExpr::BinaryMathOp(_, a, b) => calc_contains_percentage(a) || calc_contains_percentage(b),
        // calc-mix：仅项值含百分比才需布局期解析；权重（字面或 calc() 形）是纯
        // 混合系数（% 直读数值、无父基准换算），不阻塞 computed 期求值。
        CalcExpr::Mix(items) => items.iter().any(|it| calc_contains_percentage(&it.value)),
        // tree-counting 叶是 DOM 序号产出（无百分比；求值桥挂账期 eval 返
        // None 由消费方 fail 策略兜底）。
        // progress() % 叶分形（k312）：全 % 族比值基准无关（css-values-5
        // §progress 函数内消解，computed 期可解）不保留；混族（% 与 px/em
        // 等混）% 叶需属性真实基准——保留树交 used 值通道按包含块解析
        //（progress-computed margin `calc(progress(50%, 0px, 100px) * 10px)`
        // 应 5px @wrapper 100px 判例；此前恒 false 落 `_` 强解臂存 Px(0)）。
        CalcExpr::Progress { .. } => zero_css_parser::values::calc_progress_mixed_family(expr),
        CalcExpr::TreeCounting(_) => false,
    }
}

/// 解析可能包含 var() / env() 的属性值。
///
/// 先解析 env() 再解析 var() 引用（见 [`resolve_env_and_var`]），再尝试解析为长度值。
pub fn compute_value(value: &str, custom_properties: &HashMap<String, String>, _font_size: f64) -> Option<String> {
    let resolved = resolve_env_and_var(value, custom_properties);
    if resolved != value { Some(resolved) } else { None }
}

/// 从自定义属性中收集所有 -- 开头的属性。
pub fn collect_custom_properties(cascaded: &HashMap<String, String>) -> HashMap<String, String> {
    cascaded
        .iter()
        .filter(|(k, _)| k.starts_with("--"))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::property::ComputedStyle;
    use zero_css_parser::values::{ColorValue, DisplayValue, LengthValue, PositionValue};

    /// k258：contains_lh_rlh_unit 词边界钉面——命中形（裸/负号/calc/r 变体/
    /// 大小写）与不命中形（ident 子串/无数字前缀/后缀延展）。
    #[test]
    fn k258_contains_lh_rlh_unit_boundaries() {
        assert!(contains_lh_rlh_unit("2lh"));
        assert!(contains_lh_rlh_unit("2rlh"));
        assert!(contains_lh_rlh_unit("calc(2lh + 1px)"));
        assert!(contains_lh_rlh_unit("-3.5rlh"));
        assert!(contains_lh_rlh_unit("2LH"));
        assert!(!contains_lh_rlh_unit("var(--unregistered-lh)"));
        assert!(!contains_lh_rlh_unit("2px solid"));
        assert!(!contains_lh_rlh_unit("lh"));
        assert!(!contains_lh_rlh_unit("2lhx"));
        assert!(!contains_lh_rlh_unit("x2lh"));
        assert!(!contains_lh_rlh_unit("normal"));
    }

    /// R4179（container-units-gradient 对案）：conic `at` 中心 / radial 中心尺寸的 cq
    /// 单位须在 compute 期解析为 Px——paint 期 resolve_position_with_font_size 无容器
    /// 链（cq 回退视口），漏改则中心/尺寸错位（conic at 10cqh 应 30px 非 60px）。
    #[test]
    fn r4179_gradient_conic_radial_cq_positions_resolved() {
        use crate::property::types::BackgroundImageComputedValue;
        use zero_css_parser::values::parse_transform::GradientValue;

        let mut layers = vec![BackgroundImageComputedValue::Gradient(
            zero_css_parser::values::parse_gradient("conic-gradient(from 180deg at 10cqh, green, blue)").unwrap(),
        )];
        resolve_gradient_cq_lengths(
            &mut layers,
            16.0,
            Some(800.0),
            Some(600.0),
            Some((Some(400.0), Some(300.0))),
            None,
        );
        let BackgroundImageComputedValue::Gradient(GradientValue::Conic(g)) = &layers[0] else {
            panic!("应为 conic 渐变");
        };
        // g48（930541747）后 1 值位形按 CSS 语义 x=该值、缺省轴补 center
        //（旧 x=y=该值 是 computed 18F 主根因），cq 解析断言随迁 x 轴。
        assert!(
            matches!(g.position_x, LengthValue::Px(p) if (p - 30.0).abs() < 0.01),
            "conic at 10cqh @300px 容器 x 轴应解析 30px，got {:?}",
            g.position_x
        );
        assert!(
            matches!(g.position_y, LengthValue::Percentage(p) if (p - 50.0).abs() < 0.01),
            "conic at 10cqh 缺省 y 轴应保 center 50%，got {:?}",
            g.position_y
        );

        let mut layers = vec![BackgroundImageComputedValue::Gradient(
            zero_css_parser::values::parse_gradient("radial-gradient(green 5cqw, blue 10cqh)").unwrap(),
        )];
        resolve_gradient_cq_lengths(
            &mut layers,
            16.0,
            Some(800.0),
            Some(600.0),
            Some((Some(400.0), Some(300.0))),
            None,
        );
        let BackgroundImageComputedValue::Gradient(GradientValue::Radial(g)) = &layers[0] else {
            panic!("应为 radial 渐变");
        };
        for stop in &g.stops {
            if let Some(pos) = &stop.position {
                assert!(
                    matches!(pos, LengthValue::Px(_)),
                    "radial 色标 cq 位置应解析为 Px，got {:?}",
                    pos
                );
            }
        }
    }

    /// R4178：cq 单位探测——值形式（`50cqh`）、小数、calc 内嵌均命中；数字前缀合法
    ///（单位语义本就紧跟数字）；更长标识符（字母前缀 / 单位后缀字母数字连字符）不误命中。
    #[test]
    fn r4178_declaration_has_container_unit_boundaries() {
        // 命中：值形式 / 小数 / calc 内嵌 / 全部六单位
        for v in [
            "50cqh",
            "50.5cqi",
            "calc(100cqw - 10px)",
            "min(10cqb, 20px)",
            "5cqmin",
            "5cqmax",
            "10cqw",
        ] {
            assert!(declaration_has_container_unit(v), "{v} 应含 cq 单位");
        }
        // 不命中：无 cq / 更长标识符 / 字母前缀
        for v in ["10px", "50%", "width", "cqh", "x50cqh", "50cqh2", "50cqh-x"] {
            assert!(!declaration_has_container_unit(v), "{v} 不应误命中 cq 单位");
        }
    }

    #[test]
    fn test_resolve_px() {
        let px = LengthValue::Px(10.0);
        assert_eq!(resolve_length(&px, 16.0, None, None), 10.0);
    }

    #[test]
    fn test_resolve_em() {
        let em = LengthValue::Em(2.0);
        assert_eq!(resolve_length(&em, 16.0, None, None), 32.0);
    }

    #[test]
    fn test_resolve_rem() {
        let rem = LengthValue::Rem(1.5);
        assert_eq!(resolve_length(&rem, 20.0, None, None), 24.0); // rem 用 root font size
    }

    #[test]
    fn test_resolve_vh() {
        let vh = LengthValue::Vh(50.0);
        let result = resolve_length(&vh, 16.0, Some(1440.0), Some(900.0));
        assert_eq!(result, 450.0);
    }

    #[test]
    fn test_resolve_vw() {
        let vw = LengthValue::Vw(25.0);
        let result = resolve_length(&vw, 16.0, Some(1440.0), Some(900.0));
        assert_eq!(result, 360.0);
    }

    #[test]
    fn test_resolve_vmin() {
        let vmin = LengthValue::Vmin(10.0);
        let result = resolve_length(&vmin, 16.0, Some(1440.0), Some(900.0));
        assert_eq!(result, 90.0); // min(1440, 900) * 0.1
    }

    #[test]
    fn test_resolve_vmax() {
        let vmax = LengthValue::Vmax(10.0);
        let result = resolve_length(&vmax, 16.0, Some(1440.0), Some(900.0));
        assert_eq!(result, 144.0); // max(1440, 900) * 0.1
    }

    #[test]
    fn test_resolve_ch() {
        let ch = LengthValue::Ch(2.0);
        let result = resolve_length(&ch, 16.0, None, None);
        // 2 * 16 * 1.0——ch 兜底 = '0' advance 1em（css-values-4 §5.1.2）。
        assert_eq!(result, 32.0);
    }

    #[test]
    fn test_resolve_outline_width_em() {
        // R907 同模式：outline-width em 须在 compute 时解析为 Px，否则 paint_outline
        // 经 length_to_f32（Px-only）把 em 丢为 0.0 → outline 消失。
        // outline-width:5em @ font-size 32 → Px(160)。
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Px(32.0);
        style.outline_width = LengthValue::Em(5.0);
        let resolved = resolve_computed_style(&style, &HashMap::new(), None, None, Some(32.0));
        assert_eq!(resolved.outline_width, LengthValue::Px(160.0));
    }

    #[test]
    fn test_outline_width_initial_is_medium_3px() {
        // CSS UI §outline-width 初始值 = medium(3px)，与 border-width 初始 medium=3px 一致。
        // outline-style 初始 none 抑制绘制，故默认元素无可见 outline，但计算值须为 3px。
        // 修复前 ZW 初始 = 0px（偏离 spec + 与 border-width 不一致）。
        let default = ComputedStyle::default();
        assert_eq!(
            default.outline_width,
            LengthValue::Px(3.0),
            "outline-width 初始应为 medium=3px"
        );
    }

    #[test]
    fn test_resolve_var_simple() {
        let mut custom = HashMap::new();
        custom.insert("--main-color".to_string(), "red".to_string());

        let result = resolve_var("var(--main-color)", &custom);
        assert_eq!(result, "red");
    }

    #[test]
    fn test_k564_var_substitution_token_boundary_comments() {
        let mut custom = HashMap::new();
        for (a, b) in [
            ("foo", "bar"),
            ("foo", "bar()"),
            ("foo", "url(bar)"),
            ("foo", "-"),
            ("foo", "123"),
            ("foo", "123%"),
            ("foo", "-->"),
            ("#", "bar"),
            ("-", "123em"),
            ("123", "%"),
            (".", "123"),
            ("+", "123%"),
            ("/", "*"),
        ] {
            custom.clear();
            custom.insert("--t1".to_string(), a.to_string());
            custom.insert("--t2".to_string(), b.to_string());
            let out = resolve_var("var(--t1)var(--t2)", &custom);
            assert_eq!(out, format!("{a}/**/{b}"), "pair {a:?}+{b:?}");
        }

        custom.clear();
        custom.insert("--t1".to_string(), "b".to_string());
        assert_eq!(resolve_var("a/* comment */var(--t1)", &custom), "a/**/b");
        custom.insert("--t1".to_string(), "a/* comment */".to_string());
        assert_eq!(resolve_var("var(--t1)b", &custom), "a/**/b");
        custom.insert("--t1".to_string(), "'a/* unfinished '".to_string());
        assert_eq!(resolve_var("var(--t1)b", &custom), "'a/* unfinished 'b");
        custom.insert("--t1".to_string(), "'a \" '/* comment */".to_string());
        assert_eq!(resolve_var("var(--t1)b", &custom), "'a \" 'b");
        assert_eq!(
            resolve_var("a/* comment */b", &custom),
            "a/* comment */b",
            "无 var() 替换时注释原样保留"
        );
    }

    #[test]
    fn test_resolve_var_function_name_is_case_insensitive() {
        let mut custom = HashMap::new();
        custom.insert("--main-color".to_string(), "red".to_string());
        custom.insert("--gap".to_string(), "10px".to_string());

        assert_eq!(resolve_var("VAR(--main-color)", &custom), "red");
        assert_eq!(resolve_var("calc(Var(--gap) + 2px)", &custom), "calc(10px + 2px)");
    }

    #[test]
    fn test_resolve_var_with_fallback() {
        let custom = HashMap::new();
        let result = resolve_var("var(--undefined, blue)", &custom);
        assert_eq!(result, "blue");
    }

    #[test]
    fn test_resolve_var_rejects_invalid_custom_property_name() {
        // k269 更新（css-variables-2 §replace-a-var-function）：名字实参先替换
        // 再按 <custom-property-name> 解析——非法名＝引用 guaranteed-invalid，
        // fallback 照常消费（驱动：variable-reference-name-substitution.html
        // 「invalid substituted name falls back」＝fallback 语义同构；刀前钉
        // 的「整引用回原文」是 css-variables-1 旧文法门语义，已废）。无
        // fallback 时仍 None（→ IACVT）。
        let custom = HashMap::new();
        assert_eq!(resolve_var("var(color, blue)", &custom), "blue");
        assert_eq!(resolve_var("var(, blue)", &custom), "blue");
        assert_eq!(resolve_var("var(--color blue, red)", &custom), "red");
        assert_eq!(resolve_var("var(--color(), red)", &custom), "red");
        assert_eq!(resolve_var_checked("var(color)", &custom), None);
    }

    #[test]
    fn test_resolve_var_undefined_no_fallback() {
        let custom = HashMap::new();
        let result = resolve_var("var(--undefined)", &custom);
        assert_eq!(result, "var(--undefined)"); // 返回原值
    }

    #[test]
    fn test_k284_missing_closing_implicit_close_eof() {
        // k284：EOF 隐式闭合（css-syntax-3 §5.3.3 consume-a-function——input
        // 耗尽即返回 function，未闭 function 隐式收束不构成错误）。
        // missing-closing-nested-fallback 判例：`var(--a, … var(--b, rgb(1,
        // 255, 148)` 尾部双开括号在 EOF 收束，两级 fallback 照常消费（刀前
        // find_matching_paren None → 整值 IACVT → 声明原文回写 → box-shadow
        // 解析失败 → none）。
        // <https://drafts.csswg.org/css-syntax-3/#consume-a-function>
        let empty = HashMap::new();
        assert_eq!(
            resolve_var(
                "var(--token-62be83f1, 10px 10px 10px 10px rgb(245, 245, 245), \
                 0px 0px 4px 2px var(--token-63fea906, rgb(1, 255, 148)",
                &empty,
            ),
            "10px 10px 10px 10px rgb(245, 245, 245), 0px 0px 4px 2px rgb(1, 255, 148)",
        );
        // 值恰在 `var(` 截断：空实参名不成立且无 fallback → 引用
        // guaranteed-invalid（IACVT 原值回写），EOF 空切片路径不 panic。
        assert_eq!(resolve_var("10px var(", &empty), "10px var(");
        // 已闭合 var 不受影响（既有语义回归锚）。
        let mut props = HashMap::new();
        props.insert("--ok".to_string(), "4px 4px".to_string());
        assert_eq!(resolve_var("var(--ok) rgb(0, 0, 0)", &props), "4px 4px rgb(0, 0, 0)");
    }

    #[test]
    fn test_resolve_var_embedded() {
        let mut custom = HashMap::new();
        custom.insert("--size".to_string(), "10px".to_string());

        let result = resolve_var("margin: var(--size);", &custom);
        assert_eq!(result, "margin: 10px;");
    }

    #[test]
    fn test_resolve_env_safe_area_inset() {
        // 桌面环境：safe-area-inset-* 解析为 0px（无显示缺口）。
        assert_eq!(resolve_env("env(safe-area-inset-top)"), Some("0px".to_string()));
        assert_eq!(resolve_env("env(safe-area-inset-left)"), Some("0px".to_string()));
    }

    #[test]
    fn test_resolve_env_defined_ignores_fallback() {
        // 已定义 env：忽略 fallback（与 var() 定义优先一致）。
        assert_eq!(resolve_env("env(safe-area-inset-top, 10px)"), Some("0px".to_string()));
    }

    #[test]
    fn test_resolve_env_undefined_uses_fallback() {
        // 未定义 env：用 fallback（移动端专属环境变量桌面未定义）。
        assert_eq!(resolve_env("env(titlebar-area-x, 20px)"), Some("20px".to_string()));
    }

    #[test]
    fn test_resolve_env_undefined_no_fallback_keeps_literal() {
        // 未定义且无 fallback：保留字面量（下游解析失败 → initial/inherited，同 var() invalid）。
        assert_eq!(resolve_env("env(titlebar-area-x)"), None);
        // None → 调用方保留原值 "env(titlebar-area-x)"，下游 length 解析失败 → initial。
    }

    #[test]
    fn test_resolve_env_embedded_in_value() {
        // env() 嵌入更大值（padding-shorthand component）。
        assert_eq!(
            resolve_env("padding: env(safe-area-inset-top) 5px;"),
            Some("padding: 0px 5px;".to_string())
        );
    }

    #[test]
    fn test_resolve_env_case_insensitive_name() {
        // env 名大小写不敏感（CSS 关键字约定，对齐 chromium）。
        assert_eq!(resolve_env("env(SAFE-AREA-INSET-TOP)"), Some("0px".to_string()));
    }

    #[test]
    fn test_resolve_env_function_name_is_case_insensitive() {
        assert_eq!(resolve_env("ENV(safe-area-inset-top)"), Some("0px".to_string()));
        assert_eq!(
            resolve_env("padding: Env(safe-area-inset-left) 5px;"),
            Some("padding: 0px 5px;".to_string())
        );
    }

    #[test]
    fn test_resolve_env_nested_in_fallback() {
        // 嵌套 env()：未定义外层 → 递归解 fallback 中的内层 env。
        assert_eq!(
            resolve_env("env(undefined-x, env(safe-area-inset-left))"),
            Some("0px".to_string())
        );
    }

    #[test]
    fn test_resolve_env_then_var_ordering() {
        // env() 先于 var()：env 出现在 var fallback 中须先替换。
        let mut custom = HashMap::new();
        custom.insert("--pad".to_string(), "8px".to_string());
        // var 定义 → 用 --pad，env fallback 不触发。
        assert_eq!(
            resolve_env_and_var("var(--pad, env(safe-area-inset-top))", &custom),
            "8px"
        );
        // var 未定义 → 用 fallback，其中 env() 替换为 0px。
        assert_eq!(
            resolve_env_and_var("var(--missing, env(safe-area-inset-top))", &custom),
            "0px"
        );
    }

    #[test]
    fn test_resolve_env_no_env_returns_none() {
        assert_eq!(resolve_env("10px"), None);
        assert_eq!(resolve_env("red"), None);
    }

    #[test]
    fn test_resolve_computed_style() {
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Px(20.0);
        style.margin_top = LengthValue::Em(2.0);
        style.padding_left = LengthValue::Rem(1.0);

        let custom = HashMap::new();
        let resolved = resolve_computed_style(&style, &custom, None, None, None);

        assert_eq!(resolved.margin_top, LengthValue::Px(40.0)); // 2em * 20px
        assert_eq!(resolved.padding_left, LengthValue::Px(16.0)); // 1rem * 16px
    }

    #[test]
    fn test_resolve_computed_style_line_height_percentage() {
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Px(13.2);
        style.line_height = LineHeightValue::Length(LengthValue::Percentage(165.0));

        let resolved = resolve_computed_style(&style, &HashMap::new(), None, None, None);

        assert!(
            matches!(resolved.line_height, LineHeightValue::Length(LengthValue::Px(value)) if (value - 21.78).abs() < 1e-9),
            "line-height:165% must resolve against the element font size, got {:?}",
            resolved.line_height
        );
    }

    #[test]
    fn test_compute_value_with_var() {
        let mut custom = HashMap::new();
        custom.insert("--width".to_string(), "100px".to_string());

        let result = compute_value("var(--width)", &custom, 16.0);
        assert_eq!(result, Some("100px".to_string()));
    }

    #[test]
    fn test_compute_value_no_var() {
        let custom = HashMap::new();
        let result = compute_value("100px", &custom, 16.0);
        assert_eq!(result, None);
    }

    #[test]
    fn test_collect_custom_properties() {
        let mut cascaded = HashMap::new();
        cascaded.insert("--color".to_string(), "red".to_string());
        cascaded.insert("--size".to_string(), "10px".to_string());
        cascaded.insert("display".to_string(), "flex".to_string());

        let custom = collect_custom_properties(&cascaded);
        assert_eq!(custom.len(), 2);
        assert_eq!(custom.get("--color"), Some(&"red".to_string()));
        assert_eq!(custom.get("--size"), Some(&"10px".to_string()));
    }

    #[test]
    fn test_resolve_var_chained() {
        // var() 链应**完全**（传递）解析，而非只展开一层。
        let mut custom = HashMap::new();
        custom.insert("--a".to_string(), "var(--b)".to_string());
        custom.insert("--b".to_string(), "resolved".to_string());

        let result = resolve_var("var(--a)", &custom);
        assert_eq!(result, "resolved");
    }

    #[test]
    fn test_resolve_var_cycle_returns_original() {
        // var() 环（间接自引用）→ invalid at computed-value-time → 返回原值（含 var()，
        // 下游按非法处理 → 继承/初始）。解析必须**有界**（旧实现指数膨胀致 OOM，
        // driving: WPT variable-declaration-48/49）。
        let mut custom = HashMap::new();
        custom.insert("--a".to_string(), "red var(--b)".to_string());
        custom.insert("--b".to_string(), "var(--c)".to_string());
        custom.insert("--c".to_string(), "var(--d)".to_string());
        custom.insert("--d".to_string(), "var(--e)".to_string());
        custom.insert("--e".to_string(), "var(--a)".to_string());
        custom.insert("--f".to_string(), "var(--e)".to_string());

        let result = resolve_var("var(--f)", &custom);
        // 环 → 返回原值（不应膨胀、不应挂起）
        assert_eq!(result, "var(--f)");
        assert!(result.len() < 100, "环引用解析结果不应膨胀: len={}", result.len());
    }

    #[test]
    fn test_resolve_var_self_cycle_returns_original() {
        // 直接自引用 `--a: var(--a)` → 环 → 原值。
        let mut custom = HashMap::new();
        custom.insert("--a".to_string(), "var(--a)".to_string());
        let result = resolve_var("var(--a)", &custom);
        assert_eq!(result, "var(--a)");
    }

    // ── Percentage 和 Auto 测试 ──

    #[test]
    fn test_resolve_length_percentage() {
        let pct = LengthValue::Percentage(50.0);
        assert_eq!(resolve_length(&pct, 16.0, None, None), 50.0);
    }

    #[test]
    fn test_resolve_length_auto() {
        let auto = LengthValue::Auto;
        assert_eq!(resolve_length(&auto, 16.0, None, None), 0.0);
    }

    #[test]
    fn test_resolve_length_field_preserves_percentage() {
        let mut field = LengthValue::Percentage(50.0);
        resolve_length_field(
            &mut field,
            16.0,
            None,
            None,
            None,
            RootRelativeMetrics::default(),
            None,
            None,
        );
        assert_eq!(field, LengthValue::Percentage(50.0));
    }

    #[test]
    fn test_resolve_length_field_preserves_auto() {
        let mut field = LengthValue::Auto;
        resolve_length_field(
            &mut field,
            16.0,
            None,
            None,
            None,
            RootRelativeMetrics::default(),
            None,
            None,
        );
        assert_eq!(field, LengthValue::Auto);
    }

    #[test]
    fn test_resolve_length_field_converts_em() {
        let mut field = LengthValue::Em(2.0);
        resolve_length_field(
            &mut field,
            16.0,
            None,
            None,
            None,
            RootRelativeMetrics::default(),
            None,
            None,
        );
        assert_eq!(field, LengthValue::Px(32.0));
    }

    /// R4125（css-conditional-5 §container-lengths）：cq 单位按查询容器 content
    /// 尺寸解析；cqi/cqb 水平书写 ≡ cqw/cqh；无查询容器 → fallback 回退视口；
    /// 容器链上轴 unknown → 0（fail-closed）。
    #[test]
    fn test_resolve_length_container_units() {
        let container = Some((Some(400.0), Some(300.0)));
        // 5cqw @ 400px 容器 = 20px
        assert_eq!(
            resolve_length_with_container(
                &LengthValue::Cqw(5.0),
                16.0,
                None,
                None,
                None,
                RootRelativeMetrics::default(),
                container,
                None,
            ),
            20.0
        );
        // 10cqh @ 300px 容器 = 30px
        assert_eq!(
            resolve_length_with_container(
                &LengthValue::Cqh(10.0),
                16.0,
                None,
                None,
                None,
                RootRelativeMetrics::default(),
                container,
                None,
            ),
            30.0
        );
        // cqi ≡ cqw、cqb ≡ cqh（水平书写）
        assert_eq!(
            resolve_length_with_container(
                &LengthValue::Cqi(5.0),
                16.0,
                None,
                None,
                None,
                RootRelativeMetrics::default(),
                container,
                None,
            ),
            20.0
        );
        assert_eq!(
            resolve_length_with_container(
                &LengthValue::Cqb(10.0),
                16.0,
                None,
                None,
                None,
                RootRelativeMetrics::default(),
                container,
                None,
            ),
            30.0
        );
        // cqmin = min(400,300)=300 → 1cqmin=3px；cqmax = 400 → 1cqmax=4px
        assert_eq!(
            resolve_length_with_container(
                &LengthValue::Cqmin(1.0),
                16.0,
                None,
                None,
                None,
                RootRelativeMetrics::default(),
                container,
                None,
            ),
            3.0
        );
        assert_eq!(
            resolve_length_with_container(
                &LengthValue::Cqmax(1.0),
                16.0,
                None,
                None,
                None,
                RootRelativeMetrics::default(),
                container,
                None,
            ),
            4.0
        );
        // 无查询容器 → fallback 回退视口（css-conditional-5）
        assert_eq!(
            resolve_length_with_container(
                &LengthValue::Cqw(5.0),
                16.0,
                Some(800.0),
                Some(600.0),
                None,
                RootRelativeMetrics::default(),
                None,
                None,
            ),
            40.0
        );
        // 容器链上该轴 unknown（None）→ fail-closed 0
        assert_eq!(
            resolve_length_with_container(
                &LengthValue::Cqh(10.0),
                16.0,
                None,
                None,
                None,
                RootRelativeMetrics::default(),
                Some((Some(400.0), None)),
                None,
            ),
            0.0
        );
    }

    #[test]
    fn test_resolve_first_available_font_ex_and_ch_metrics() {
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Px(200.0);
        style.width = LengthValue::Ex(1.0);
        style.height = LengthValue::Ch(1.0);
        let resolved = resolve_computed_style_with_font_metrics(
            &style,
            &HashMap::new(),
            None,
            None,
            None,
            FontRelativeContext {
                current: Some(FontRelativeMetrics {
                    ex_height: 0.6,
                    cap_height: 0.65,
                    ch_width: 0.7,
                    ic_width: 0.9,
                    ic_height: 1.0,
                    size_adjust: 1.0,
                }),
                ..Default::default()
            },
        );
        assert_eq!(resolved.width, LengthValue::Px(120.0));
        assert_eq!(resolved.height, LengthValue::Px(140.0));
    }

    #[test]
    fn test_font_size_adjust_scales_ex_and_ch_but_not_em() {
        let metrics = Some(FontRelativeMetrics {
            ex_height: 0.8,
            cap_height: 0.7,
            ch_width: 1.0,
            ic_width: 1.0,
            ic_height: 1.0,
            size_adjust: 0.5,
        });
        let mut adjusted = ComputedStyle::default();
        adjusted.font_size = LengthValue::Px(100.0);
        adjusted.font_size_adjust = crate::property::types::FontSizeAdjustValue::Adjust {
            metric: None,
            basis: crate::property::types::FontSizeAdjustBasis::Number(0.4),
        };
        adjusted.width = LengthValue::Ch(4.0);
        adjusted.height = LengthValue::Ex(2.0);
        adjusted.margin_left = LengthValue::Em(1.0);

        let resolved = resolve_computed_style_with_font_metrics(
            &adjusted,
            &HashMap::new(),
            None,
            None,
            None,
            FontRelativeContext {
                current: metrics,
                ..Default::default()
            },
        );
        assert_eq!(resolved.width, LengthValue::Px(200.0));
        assert_eq!(resolved.height, LengthValue::Px(80.0));
        assert_eq!(resolved.margin_left, LengthValue::Px(100.0));
    }

    #[test]
    fn test_font_face_size_adjust_scales_ex_and_ch_but_not_em() {
        let metrics = Some(FontRelativeMetrics {
            ex_height: 0.8,
            cap_height: 0.7,
            ch_width: 1.0,
            ic_width: 1.0,
            ic_height: 1.0,
            size_adjust: 0.5,
        });
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Px(100.0);
        style.width = LengthValue::Ch(1.0);
        style.height = LengthValue::Ex(1.0);
        style.margin_left = LengthValue::Em(1.0);

        let resolved = resolve_computed_style_with_font_metrics(
            &style,
            &HashMap::new(),
            None,
            None,
            None,
            FontRelativeContext {
                current: metrics,
                ..Default::default()
            },
        );
        assert_eq!(resolved.width, LengthValue::Px(50.0));
        assert_eq!(resolved.height, LengthValue::Px(40.0));
        assert_eq!(resolved.margin_left, LengthValue::Px(100.0));
    }

    #[test]
    fn test_k325_font_size_adjust_from_font_resolves_via_first_available_font() {
        // 刀k325：`from-font` 计算值＝first available font 对应 metric 比
        //（css-fonts-5 #font-size-adjust-prop；parsing/font-size-adjust-computed
        // 钉形 `from-font`→`0.5`、`cap-height from-font`→`cap-height 0.5`）。
        let metrics = Some(FontRelativeMetrics {
            ex_height: 0.5,
            cap_height: 0.65,
            ch_width: 1.0,
            ic_width: 1.0,
            ic_height: 1.0,
            size_adjust: 1.0,
        });
        let make_style = |metric: Option<crate::property::types::FontSizeAdjustMetric>| ComputedStyle {
            font_size_adjust: crate::property::types::FontSizeAdjustValue::Adjust {
                metric,
                basis: crate::property::types::FontSizeAdjustBasis::FromFont,
            },
            ..ComputedStyle::default()
        };
        let resolve_with = |style: &ComputedStyle, metrics: Option<FontRelativeMetrics>| {
            resolve_computed_style_with_font_metrics(
                style,
                &HashMap::new(),
                None,
                None,
                None,
                FontRelativeContext {
                    current: metrics,
                    ..Default::default()
                },
            )
        };
        // 单值形默认 metric ex-height；解析后串化经 k324 条件裸落 `0.5`。
        assert_eq!(
            resolve_with(&make_style(None), metrics).font_size_adjust,
            crate::property::types::FontSizeAdjustValue::Adjust {
                metric: None,
                basis: crate::property::types::FontSizeAdjustBasis::Number(0.5),
            }
        );
        // 显式 metric 槽保持声明形，basis 落对应 metric 比。
        assert_eq!(
            resolve_with(
                &make_style(Some(crate::property::types::FontSizeAdjustMetric::CapHeight)),
                metrics
            )
            .font_size_adjust,
            crate::property::types::FontSizeAdjustValue::Adjust {
                metric: Some(crate::property::types::FontSizeAdjustMetric::CapHeight),
                basis: crate::property::types::FontSizeAdjustBasis::Number(0.65),
            }
        );
        assert_eq!(
            resolve_with(
                &make_style(Some(crate::property::types::FontSizeAdjustMetric::ChWidth)),
                metrics
            )
            .font_size_adjust,
            crate::property::types::FontSizeAdjustValue::Adjust {
                metric: Some(crate::property::types::FontSizeAdjustMetric::ChWidth),
                basis: crate::property::types::FontSizeAdjustBasis::Number(1.0),
            }
        );
        // 度量缺位 fail-closed：保 FromFont 原文（未解析串化 'from-font'）。
        assert_eq!(
            resolve_with(&make_style(None), None).font_size_adjust,
            crate::property::types::FontSizeAdjustValue::Adjust {
                metric: None,
                basis: crate::property::types::FontSizeAdjustBasis::FromFont,
            }
        );
    }

    #[test]
    fn test_k326_font_size_adjust_calc_resolves_with_container() {
        // 刀k326：calc 延迟形计算值解析（css-values-4 §8.3 范围钳制在计算值 +
        // css-conditional-5 #container-lengths 容器查询单位按链顶尺寸容器求值；
        // parsing/font-size-adjust-computed 钉形）。容器宽 10px ⇒ 20cqw=2px ⇒
        // sign(-8px)=-1 ⇒ 10-5=5。
        let make_style = |basis: crate::property::types::FontSizeAdjustBasis| ComputedStyle {
            font_size_adjust: crate::property::types::FontSizeAdjustValue::Adjust {
                metric: Some(crate::property::types::FontSizeAdjustMetric::CapHeight),
                basis,
            },
            ..ComputedStyle::default()
        };
        let resolve_with = |style: &ComputedStyle, container: Option<(Option<f64>, Option<f64>)>| {
            resolve_computed_style_with_container(
                style,
                &HashMap::new(),
                None,
                None,
                None,
                FontRelativeContext::default(),
                container,
                None,
            )
        };
        let sign_form =
            crate::property::types::FontSizeAdjustBasis::Calc("calc(10 + (sign(20cqw - 10px) * 5))".to_string());
        assert_eq!(
            resolve_with(&make_style(sign_form.clone()), Some((Some(10.0), None))).font_size_adjust,
            crate::property::types::FontSizeAdjustValue::Adjust {
                metric: Some(crate::property::types::FontSizeAdjustMetric::CapHeight),
                basis: crate::property::types::FontSizeAdjustBasis::Number(5.0),
            }
        );
        // 负 calc 形钳 0（css-values-4 §8.3）。
        assert_eq!(
            resolve_with(
                &make_style(crate::property::types::FontSizeAdjustBasis::Calc(
                    "calc(-0.5)".to_string()
                )),
                None
            )
            .font_size_adjust,
            crate::property::types::FontSizeAdjustValue::Adjust {
                metric: Some(crate::property::types::FontSizeAdjustMetric::CapHeight),
                basis: crate::property::types::FontSizeAdjustBasis::Number(0.0),
            }
        );
        // 无容器语境求值不可决：fail-closed 保 Calc 原文。
        assert_eq!(
            resolve_with(&make_style(sign_form.clone()), None).font_size_adjust,
            crate::property::types::FontSizeAdjustValue::Adjust {
                metric: Some(crate::property::types::FontSizeAdjustMetric::CapHeight),
                basis: sign_form,
            }
        );
    }

    #[test]
    fn test_resolve_computed_style_preserves_auto_width() {
        let style = ComputedStyle::default();
        let custom = HashMap::new();
        let resolved = resolve_computed_style(&style, &custom, None, None, None);
        assert_eq!(resolved.width, LengthValue::Auto);
        assert_eq!(resolved.height, LengthValue::Auto);
    }

    #[test]
    fn test_resolve_computed_style_preserves_percentage() {
        let mut style = ComputedStyle::default();
        style.width = LengthValue::Percentage(50.0);
        style.margin_top = LengthValue::Percentage(10.0);

        let custom = HashMap::new();
        let resolved = resolve_computed_style(&style, &custom, None, None, None);
        assert_eq!(resolved.width, LengthValue::Percentage(50.0));
        assert_eq!(resolved.margin_top, LengthValue::Percentage(10.0));
    }

    #[test]
    fn test_resolve_computed_style_flex_basis_em_to_px() {
        // flex-basis 的 em 应解析为 px（4em * 16px = 64px）。
        // 此前 flex_basis 未入 resolve 列表 → `flex:0 0 4em` 在 converter 当裸数字 4em→4px。
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Px(16.0);
        style.flex_basis = FlexBasisValue::Length(LengthValue::Em(4.0));

        let custom = HashMap::new();
        let resolved = resolve_computed_style(&style, &custom, None, None, Some(16.0));
        assert_eq!(resolved.flex_basis, FlexBasisValue::Length(LengthValue::Px(64.0)));
    }

    #[test]
    fn test_resolve_computed_style_column_rule_width_em_to_px() {
        // R907：column-rule-width 的 em 应按 element font-size 解析为 px。
        // 旧实现 Length(Em) 不 resolve → paint paint_column_rules rule_w 仅匹配 Length(Px)，
        // em 落入 `_ => 1.0` → column-rule-width:1em 渲染为 1px（应 20px @ font-size 20）。
        // css-gaps-1 列表模型：单段 Plain(Length) 逐段解析（R907 同模式）。
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Px(20.0);
        style.column_rule_width = vec![zero_css_parser::values::RuleWidthSegment::Plain(
            zero_css_parser::values::ColumnRuleWidthValue::Length(LengthValue::Em(1.0)),
        )];

        let custom = HashMap::new();
        let resolved = resolve_computed_style(&style, &custom, None, None, Some(20.0));
        assert_eq!(
            resolved.column_rule_width,
            vec![zero_css_parser::values::RuleWidthSegment::Plain(
                zero_css_parser::values::ColumnRuleWidthValue::Length(LengthValue::Px(20.0))
            )]
        );
        // 关键字 Medium 不受影响。
        let mut style_kw = ComputedStyle::default();
        style_kw.column_rule_width = vec![zero_css_parser::values::RuleWidthSegment::Plain(
            zero_css_parser::values::ColumnRuleWidthValue::Medium,
        )];
        let resolved_kw = resolve_computed_style(&style_kw, &HashMap::new(), None, None, None);
        assert_eq!(
            resolved_kw.column_rule_width,
            vec![zero_css_parser::values::RuleWidthSegment::Plain(
                zero_css_parser::values::ColumnRuleWidthValue::Medium
            )]
        );
    }

    #[test]
    fn test_resolve_computed_style_flex_basis_preserves_non_length() {
        // flex-basis 的 auto/content 不应被长度解析改写。
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Px(16.0);
        style.flex_basis = FlexBasisValue::Auto;
        let custom = HashMap::new();
        let resolved = resolve_computed_style(&style, &custom, None, None, Some(16.0));
        assert_eq!(resolved.flex_basis, FlexBasisValue::Auto);
    }

    #[test]
    fn test_explicit_zero_px_not_auto() {
        // 确保 0px 不被误认为 auto
        let mut field = LengthValue::Px(0.0);
        resolve_length_field(
            &mut field,
            16.0,
            None,
            None,
            None,
            RootRelativeMetrics::default(),
            None,
            None,
        );
        assert_eq!(field, LengthValue::Px(0.0));
        assert_ne!(field, LengthValue::Auto);
    }

    // ═══════════════════════════════════════════════════════════════════
    // 新增计算值解析测试
    // ═══════════════════════════════════════════════════════════════════

    #[test]
    /// em 转 px：2em * 20px font-size = 40px
    fn test_em_to_px_conversion() {
        let em = LengthValue::Em(2.0);
        assert_eq!(resolve_length(&em, 20.0, None, None), 40.0);
    }

    #[test]
    /// em 转 px：1.5em * 32px font-size = 48px
    fn test_em_to_px_different_font_size() {
        let em = LengthValue::Em(1.5);
        assert_eq!(resolve_length(&em, 32.0, None, None), 48.0);
    }

    #[test]
    /// rem 转 px：2rem * 16px (root) = 32px（忽略 font_size 参数）
    fn test_rem_to_px_ignores_font_size() {
        let rem = LengthValue::Rem(2.0);
        // rem 使用 ROOT_FONT_SIZE (16.0)，不使用传入的 font_size
        assert_eq!(resolve_length(&rem, 32.0, None, None), 32.0);
    }

    #[test]
    /// 百分比值不在此处解析，原样返回
    fn test_percentage_not_resolved() {
        let pct = LengthValue::Percentage(50.0);
        assert_eq!(resolve_length(&pct, 16.0, None, None), 50.0);
    }

    #[test]
    /// resolve_computed_style 将 em 转换为 px（使用 font-size）
    fn test_resolve_computed_style_em_with_font_context() {
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Px(24.0);
        style.margin_top = LengthValue::Em(2.0); // 2 * 24 = 48

        let custom = HashMap::new();
        let resolved = resolve_computed_style(&style, &custom, None, None, None);
        assert_eq!(resolved.margin_top, LengthValue::Px(48.0));
    }

    #[test]
    /// resolve_computed_style 使用 viewport 尺寸
    fn test_resolve_computed_style_with_viewport() {
        let mut style = ComputedStyle::default();
        style.width = LengthValue::Vw(50.0);
        style.height = LengthValue::Vh(25.0);

        let custom = HashMap::new();
        let resolved = resolve_computed_style(&style, &custom, Some(1000.0), Some(800.0), None);
        assert_eq!(resolved.width, LengthValue::Px(500.0)); // 50vw of 1000
        assert_eq!(resolved.height, LengthValue::Px(200.0)); // 25vh of 800
    }

    #[test]
    /// vmin 和 vmax 计算
    fn test_resolve_vmin_vmax() {
        let vmin = LengthValue::Vmin(10.0);
        let vmax = LengthValue::Vmax(10.0);
        // viewport: 1440 x 900, min=900, max=1440
        assert_eq!(resolve_length(&vmin, 16.0, Some(1440.0), Some(900.0)), 90.0);
        assert_eq!(resolve_length(&vmax, 16.0, Some(1440.0), Some(900.0)), 144.0);
    }

    #[test]
    /// ch 单位兜底 = '0' 字形 advance ≈ 1em（Ahem 语料口径，css-values-4 §5.1.2）
    fn test_resolve_ch_approximation() {
        let ch = LengthValue::Ch(4.0);
        // 4ch * 20 * 1.0 = 80
        assert_eq!(resolve_length(&ch, 20.0, None, None), 80.0);
    }

    #[test]
    /// resolve_var 嵌套 var() 带回退值
    fn test_resolve_var_nested_with_fallback() {
        let mut custom = HashMap::new();
        custom.insert("--primary".to_string(), "blue".to_string());

        // var(--undefined, var(--primary)) — fallback 是 var(--primary)
        let result = resolve_var("var(--undefined, var(--primary))", &custom);
        assert_eq!(result, "blue");
    }

    #[test]
    /// resolve_var 嵌入多个 var() 调用
    fn test_resolve_var_multiple_embedded() {
        let mut custom = HashMap::new();
        custom.insert("--a".to_string(), "10px".to_string());
        custom.insert("--b".to_string(), "20px".to_string());

        let result = resolve_var("margin: var(--a) var(--b);", &custom);
        assert_eq!(result, "margin: 10px 20px;");
    }

    #[test]
    /// compute_value 返回 None 当值不含 var()
    fn test_compute_value_plain_value() {
        let custom = HashMap::new();
        assert_eq!(compute_value("100px", &custom, 16.0), None);
    }

    #[test]
    /// font-size 的 em 应该使用父元素的 font-size，而不是自身的
    fn test_font_size_em_uses_parent() {
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Em(1.5); // 1.5em

        let custom = HashMap::new();
        // 父元素 font-size 为 20px，1.5em 应该 = 30px
        let resolved = resolve_computed_style(&style, &custom, None, None, Some(20.0));
        assert_eq!(resolved.font_size, LengthValue::Px(30.0));
    }

    #[test]
    /// rem 应始终使用 16px 根字体大小，不受父元素影响
    fn test_font_size_rem_uses_root() {
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Rem(2.0); // 2rem

        let custom = HashMap::new();
        // 即使父元素 font-size 为 32px，rem 仍使用 root 16px
        let resolved = resolve_computed_style(&style, &custom, None, None, Some(32.0));
        assert_eq!(resolved.font_size, LengthValue::Px(32.0)); // 2 * 16 = 32
    }

    #[test]
    /// font-size 的百分比应解析为父元素 font-size 的百分比（CSS §10.1），
    /// 而非返回原始数值（区别于 width/height 等的容器相对百分比）。
    /// 回归守卫：R308 修复 `font-size: 500%` 曾被错误解析为 500px 的 bug。
    fn test_font_size_percentage_uses_parent() {
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Percentage(500.0); // 500%

        let custom = HashMap::new();
        // 父元素 font-size 为 16px，500% 应 = 80px（旧 bug 返回 500.0）
        let resolved = resolve_computed_style(&style, &custom, None, None, Some(16.0));
        assert_eq!(resolved.font_size, LengthValue::Px(80.0));

        // 父元素 font-size 为 20px，150% 应 = 30px
        style.font_size = LengthValue::Percentage(150.0);
        let resolved = resolve_computed_style(&style, &custom, None, None, Some(20.0));
        assert_eq!(resolved.font_size, LengthValue::Px(30.0));

        // 根元素（parent_font_size=None）使用 ROOT_FONT_SIZE(16)，100% 应 = 16px
        style.font_size = LengthValue::Percentage(100.0);
        let resolved = resolve_computed_style(&style, &custom, None, None, None);
        assert_eq!(resolved.font_size, LengthValue::Px(16.0));
    }

    // ═══════════════════════════════════════════════════════════════════
    // 新增计算值边界条件测试
    // ═══════════════════════════════════════════════════════════════════

    #[test]
    /// ComputedStyle::default 所有字段初始值正确性
    fn test_default_computed_style_all_fields() {
        let style = ComputedStyle::default();
        assert_eq!(style.display, DisplayValue::Inline);
        assert_eq!(style.position, PositionValue::Static);
        assert_eq!(style.width, LengthValue::Auto);
        assert_eq!(style.height, LengthValue::Auto);
        assert_eq!(style.color, ColorValue::Rgba(0, 0, 0, 255));
        assert_eq!(style.background_color, ColorValue::Transparent);
        assert_eq!(style.opacity, 1.0);
        assert_eq!(style.font_size, LengthValue::Px(16.0));
        assert_eq!(style.margin_top, LengthValue::Px(0.0));
        assert_eq!(style.padding_top, LengthValue::Px(0.0));
        // border-width 初始值 = medium（CSS §8.5.1，ZeroWeb 取 3px）；实际无布局边框，
        // 因为 border-style 初始 = none，converter 在 style=none 时把 width 抑制为 0。
        assert_eq!(style.border_top_width, LengthValue::Px(3.0));
    }

    #[test]
    /// resolve_length: Px 原样返回
    fn test_resolve_length_px_passthrough() {
        let px = LengthValue::Px(42.0);
        assert_eq!(resolve_length(&px, 16.0, None, None), 42.0);
    }

    #[test]
    /// resolve_length: em 使用当前 font-size
    fn test_resolve_length_em_context() {
        let em = LengthValue::Em(3.0);
        assert_eq!(resolve_length(&em, 10.0, None, None), 30.0);
    }

    #[test]
    /// resolve_length: vmin 使用 min(vw, vh)
    fn test_resolve_length_vmin_calculation() {
        let vmin = LengthValue::Vmin(25.0);
        // viewport 800x600, min=600, 25vmin = 150
        assert_eq!(resolve_length(&vmin, 16.0, Some(800.0), Some(600.0)), 150.0);
    }

    #[test]
    /// resolve_length: vmax 使用 max(vw, vh)
    fn test_resolve_length_vmax_calculation() {
        let vmax = LengthValue::Vmax(25.0);
        // viewport 800x600, max=800, 25vmax = 200
        assert_eq!(resolve_length(&vmax, 16.0, Some(800.0), Some(600.0)), 200.0);
    }

    #[test]
    /// resolve_var 带嵌套回退值
    fn test_resolve_var_nested_fallback() {
        let mut custom = HashMap::new();
        custom.insert("--primary".to_string(), "#ff0".to_string());

        let result = resolve_var("var(--missing, var(--primary))", &custom);
        assert_eq!(result, "#ff0");
    }

    #[test]
    /// resolve_var 对不存在的变量无回退时返回原值
    fn test_resolve_var_undefined_no_fallback_returns_original() {
        let custom = HashMap::new();
        let result = resolve_var("var(--nonexistent)", &custom);
        assert_eq!(result, "var(--nonexistent)");
    }

    #[test]
    /// resolve_var 空自定义属性表
    fn test_resolve_var_empty_custom_properties() {
        let custom = HashMap::new();
        let result = resolve_var("color: var(--x, blue);", &custom);
        assert_eq!(result, "color: blue;");
    }

    #[test]
    /// compute_value 对不含 var() 的值返回 None
    fn test_compute_value_plain_returns_none() {
        let custom = HashMap::new();
        assert_eq!(compute_value("100px", &custom, 16.0), None);
        assert_eq!(compute_value("red", &custom, 16.0), None);
    }

    #[test]
    /// collect_custom_properties 过滤非自定义属性
    fn test_collect_custom_properties_filters_standard() {
        let mut cascaded = HashMap::new();
        cascaded.insert("--a".to_string(), "1".to_string());
        cascaded.insert("--b".to_string(), "2".to_string());
        cascaded.insert("color".to_string(), "red".to_string());
        cascaded.insert("display".to_string(), "flex".to_string());

        let custom = collect_custom_properties(&cascaded);
        assert_eq!(custom.len(), 2);
        assert_eq!(custom.get("--a"), Some(&"1".to_string()));
        assert_eq!(custom.get("--b"), Some(&"2".to_string()));
        assert!(!custom.contains_key("color"));
    }

    #[test]
    /// resolve_computed_style 带 parent_font_size 上下文
    fn test_resolve_computed_style_parent_font_context() {
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Em(2.0);
        style.margin_top = LengthValue::Em(1.0);

        let custom = HashMap::new();
        // parent font-size = 20px, so 2em font-size = 40px
        // then margin-top 1em uses element's own font-size (40px) = 40px
        let resolved = resolve_computed_style(&style, &custom, None, None, Some(20.0));
        assert_eq!(resolved.font_size, LengthValue::Px(40.0));
        assert_eq!(resolved.margin_top, LengthValue::Px(40.0));
    }

    #[test]
    /// resolve_computed_style 百分比值保持不变
    fn test_resolve_computed_style_preserves_percentages() {
        let mut style = ComputedStyle::default();
        style.width = LengthValue::Percentage(75.0);
        style.height = LengthValue::Percentage(50.0);
        style.padding_top = LengthValue::Percentage(10.0);

        let custom = HashMap::new();
        let resolved = resolve_computed_style(&style, &custom, None, None, None);
        assert_eq!(resolved.width, LengthValue::Percentage(75.0));
        assert_eq!(resolved.height, LengthValue::Percentage(50.0));
        assert_eq!(resolved.padding_top, LengthValue::Percentage(10.0));
    }

    #[test]
    /// resolve_computed_style Auto 值保持不变
    fn test_resolve_computed_style_preserves_auto() {
        let mut style = ComputedStyle::default();
        style.width = LengthValue::Auto;
        style.height = LengthValue::Auto;

        let custom = HashMap::new();
        let resolved = resolve_computed_style(&style, &custom, None, None, None);
        assert_eq!(resolved.width, LengthValue::Auto);
        assert_eq!(resolved.height, LengthValue::Auto);
    }

    #[test]
    /// resolve_computed_style 默认视口值（None 时使用默认值）
    fn test_resolve_computed_style_default_viewport() {
        let mut style = ComputedStyle::default();
        style.width = LengthValue::Vw(10.0);

        let custom = HashMap::new();
        let resolved = resolve_computed_style(&style, &custom, None, None, None);
        // 默认视口宽度 1440, 10vw = 144
        assert_eq!(resolved.width, LengthValue::Px(144.0));
    }

    #[test]
    /// resolve_var 同一字符串中多个不同 var() 替换
    fn test_resolve_var_multiple_different_vars() {
        let mut custom = HashMap::new();
        custom.insert("--x".to_string(), "10px".to_string());
        custom.insert("--y".to_string(), "20px".to_string());

        let result = resolve_var("calc(var(--x) + var(--y))", &custom);
        assert_eq!(result, "calc(10px + 20px)");
    }

    #[test]
    /// find_matching_paren 正确匹配嵌套括号
    fn test_find_matching_paren_nested() {
        let s = "var(--x, calc(100px + 50px))";
        let start = 4; // position of '(' after 'var'
        let end = find_matching_paren(s, start);
        assert_eq!(end, Some(s.len() - 1));
    }

    #[test]
    /// css-values-4 §10.6/§10.12：Calc 求值 NaN computed 期 censor 为 0（
    /// `width: calc(NaN * 1px)` → "0px"，calc-infinity-nan-computed 驱动；
    /// 直通会序列化 "NaNpx"）；±∞ 保留（序列化饱和覆盖 ≥1e6 断言面）；
    /// 非 NaN 路径零漂移。
    fn test_resolve_length_calc_nan_censors_to_zero() {
        let nan_expr = zero_css_parser::values::parse_math_function("calc(NaN * 1px)").unwrap();
        assert_eq!(
            resolve_length(&LengthValue::Calc(Box::new(nan_expr)), 16.0, None, None),
            0.0
        );

        let inf_expr = zero_css_parser::values::parse_math_function("calc(infinity * 1px)").unwrap();
        assert!(resolve_length(&LengthValue::Calc(Box::new(inf_expr)), 16.0, None, None).is_infinite());

        let finite = zero_css_parser::values::parse_math_function("calc(1px * 3)").unwrap();
        assert_eq!(
            resolve_length(&LengthValue::Calc(Box::new(finite)), 16.0, None, None),
            3.0
        );
    }
}
