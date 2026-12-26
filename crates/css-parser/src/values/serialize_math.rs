//! 数学函数 specified 值常量折叠序列化（CSS Values 4 §10.11）。
//!
//! WPT css-values serialize 桶（sin-cos-tan-serialize / acos-asin-atan-atan2-serialize）
//! 断言 `el.style.transform = 'rotate(acos(1))'` 读回 `rotate(calc(0deg))`——
//! specified 值序列化须把全常量数学函数折叠为 `calc(<结果>)` 规范文本。
//! 折叠原语在此（css-parser 面）；调用方（inline style 读回/写面归一）按需接线。

use super::calc_mix::{CalcMixItem, CalcMixWeight};
use super::canonicalize_transform_origin_specified;
use super::parse_extended::{
    calc_expr_has_anchor, calc_expr_has_angle_result, calc_expr_has_length, calc_expr_has_tree_counting,
    calc_expr_is_number, parse_counter_list_grammar,
};
use super::types::{
    CalcExpr, CalcOp, LengthValue, TreeCountingFn, UnaryMathOp, calc_expr_is_pure_resolution, eval_calc,
    eval_calc_with_default_font, is_math_function_value, parse_math_function, parse_resolution_calc, parse_time_calc,
};

/// k296 face 指纹（bin 字节锚——`#[used]` 防 release DCE；电池链 gen 门
/// grep 消费）。
#[used]
#[allow(dead_code)]
static K296_BGPOS_CANON_FACE: [u8; 25] = *b"ZW-K296-BGPOS-CANON-FACE0";

/// 折叠结果的文法型别（决定 NaN/单位序列化形态）。
///
/// - [`MathFoldKind::Number`]：`<number>` 文法位（scale/z-index 等）——
///   NaN 序列化 `calc(NaN)`。
/// - [`MathFoldKind::Angle`]：`<angle>` 文法位（rotate 等）——结果弧度转度，
///   NaN 序列化 `calc(NaN * 1deg)`（Chrome/Blink 口径，WPT serialize 页期望）。
/// - [`MathFoldKind::Length`]：`<length>` 文法位（width 等尺寸槽）——物理
///   单位（in/cm/mm/q/pt/pc）parse 期已归一 px。
/// - [`MathFoldKind::Time`]：`<time>` 文法位（transition/animation duration/
///   delay 槽）——ms parse 期已归一 s。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathFoldKind {
    /// `<number>` 文法位。
    Number,
    /// `<angle>` 文法位。
    Angle,
    /// `<length>` 文法位。
    Length,
    /// `<time>` 文法位。
    Time,
}

/// CSS Values 4 §10.11：数学函数 specified 值常量折叠。
///
/// 输入值为纯数学函数（calc/min/max/clamp/裸 trig 等）时求值并产出规范文本；
/// 非数学函数、型别不符（`<number>`/`<angle>` 位含 <length> 叶、`<length>`/
/// `<time>` 位无本维度叶）——均返 `None`（调用方保留原文）。NaN/±∞ 结果合法
///（§10.10），canonical 发射（§10.6）。
///
/// <https://drafts.csswg.org/css-values-4/#calc-serialize>
pub fn fold_math_specified(value: &str, kind: MathFoldKind) -> Option<String> {
    // Time 槽须数学函数形（plain `1s` 原样保留）——共享 calc 入口拒 time 原子
    //（CalcExpr::Time 注），先验形再经 allow_time 入口重 parse。
    if matches!(kind, MathFoldKind::Time) && !is_math_function_value(value) {
        return None;
    }
    let expr = match kind {
        MathFoldKind::Time => parse_time_calc(value)?,
        _ => parse_math_function(value)?,
    };
    // <angle>/<number> 文法位不容 <length> 叶混入（§10.5 型别一致，与
    // parse_angle_or_math 同口径）。
    if calc_expr_has_length(&expr) && !matches!(kind, MathFoldKind::Length) {
        return None;
    }
    // tree-counting 叶（sibling-index()/sibling-count()）串化臂：opaque 函数形
    // canonical（CSS Values 5 §tree-counting；calc-sibling-function-parsing 语料
    // 钉面）——先于标量求值（求值无 DOM 视图恒 None）。
    if calc_expr_has_tree_counting(&expr) {
        return fold_tree_counting_calc(&expr, kind, value);
    }
    match kind {
        // <number> 位非 number 式拒（scale 槽 `calc(10px)` 等）。
        MathFoldKind::Number if !calc_expr_is_number(&expr) => return None,
        // <length> 位须含长度叶（纯 number 式属 number 位，尺寸槽不折叠——
        // `width: calc(5)` 的裁决留给写面文法门）；anchor()/anchor-size() 叶
        // <length-percentage> 族（css-anchor-1 §3/§4）放行——纯 anchor 树
        //（`calc((anchor(…) + anchor(…)) / 2)`）无静态维度叶，canonical 串化。
        MathFoldKind::Length if dimension_suffix(&expr).is_none() && !calc_expr_has_anchor(&expr) => {
            return None;
        }
        // <time> 位须含 time 叶（同上；`animation-duration: calc(3)` 不折叠）。
        MathFoldKind::Time if !expr_has_time_leaf(&expr) => return None,
        _ => {}
    }
    match kind {
        MathFoldKind::Angle => {
            // Angle 槽单位叶 provenance 用原文串（求值 f64 无单位信息，先行绑定）。
            let has_unit = span_has_top_level_angle_unit(&value.to_ascii_lowercase());
            let value = eval_calc(&expr, None)?;
            // 求值口径全弧度 → 度的两条 provenance：①角度产出函数
            //（asin/acos/atan/atan2）；②trig 实参外角度单位叶——CalcParser
            // parse 期把 `180deg` 类平角度叶 Number 化为弧度（型别标记丢失），
            // 缺 ② 时 `rotate(calc(180deg))` 往返恒等断言会把 180deg 折成
            // `calc(3.141593deg)`（WPT serialize 页双侧同形关键）；②须屏蔽
            // trig 实参——`tan(45deg)` 实参角度叶产出 <number>，按度直读会翻倍
            // 换算（§10.5）。平裸 number 式按度直读（与 parse_angle_or_math
            // 单位口径一致）。
            let deg = if calc_expr_has_angle_result(&expr) || has_unit {
                value.to_degrees()
            } else {
                value
            };
            Some(format!("calc({})", format_dimension_inner(deg, Some("deg"))))
        }
        // Number/Length/Time 标量折叠（% /字体维度两级求值见 scalar_value）。
        // Length 位标量塌缩失败（有限 %/布局依赖叶树——min/max/clamp
        // serialize 语料面）→ canonical 保持串化（§10.6 sort）。
        MathFoldKind::Length => fold_dimension_calc(&expr).or_else(|| canonical_math_specified(&expr)),
        _ => fold_dimension_calc(&expr),
    }
}

/// 含 tree-counting 叶的纯 calc 树 specified 串化（CSS Values 5 §tree-counting
/// 写面 canonical；calc-sibling-function-parsing 语料 20 形钉面）：
///
/// - 顶层乘法链拆因子：单 sibling 叶（opaque，函数名归一 `sibling-index( )` →
///   `sibling-index()`）殿后；静态因子单原子时保维度原子 canonical（Length 位
///   `1em`/`1%` 布局依赖不折叠——原文回显）；
/// - Angle/Time/Number 位静态积 opaque→1 掩码求值 + 规范单位（`2rad * pi` →
///   `360deg`、`100ms` → `0.1s`；角度 deg 换算 provenance 与 [`fold_math_specified`]
///   Angle 臂同口径）；
/// - 无静态因子 → calc 包裹解包（`calc(sibling-index())` → `sibling-index()`）；
/// - 加减/min/max/clamp/trig 包裹、多 opaque、除法链含 opaque → None 保留原文
///   （FIXME: 无语料钉面）。
fn fold_tree_counting_calc(expr: &CalcExpr, kind: MathFoldKind, src: &str) -> Option<String> {
    let factors = flatten_multiply_chain(expr)?;
    let mut opaque: Option<&'static str> = None;
    let mut statics: Vec<&CalcExpr> = Vec::new();
    for f in factors {
        match f {
            CalcExpr::TreeCounting(fn_) => {
                if opaque.is_some() {
                    return None;
                }
                opaque = Some(match fn_ {
                    TreeCountingFn::SiblingIndex => "sibling-index()",
                    TreeCountingFn::SiblingCount => "sibling-count()",
                });
            }
            other => statics.push(other),
        }
    }
    let opaque_str = opaque?;
    let static_str = match statics.as_slice() {
        // 单 opaque 叶：calc 包裹解包（z-index 语料 `calc(sibling-index())`
        // → `sibling-index()` 钉面）。
        [] => return Some(opaque_str.to_string()),
        // Length 位单静态原子保维度 canonical（`1em`/`1%` 原文回显；布局
        // 依赖值不折叠——求值无基准）。
        [CalcExpr::Length(lv)] if kind == MathFoldKind::Length => {
            format!("{}{}", format_number_6dp(length_atom_value(lv)?), length_suffix(lv)?)
        }
        _ => fold_static_masked(expr, kind, src)?,
    };
    Some(format!("calc({static_str} * {opaque_str})"))
}

/// 静态积串化：opaque 叶 → 1 掩码后整体求值（纯静态树，无 DOM 视图可达），
/// Angle/Time/Number 按槽位规范单位发射。
fn fold_static_masked(expr: &CalcExpr, kind: MathFoldKind, src: &str) -> Option<String> {
    let mut masked = expr.clone();
    mask_tree_counting(&mut masked, 1.0);
    let v = eval_calc(&masked, None)?;
    Some(match kind {
        // 角度 deg 换算 provenance（角度产出函数 / 原文单位叶）与
        // [`fold_math_specified`] Angle 臂同口径。
        MathFoldKind::Angle => {
            let deg = if calc_expr_has_angle_result(&masked) || span_has_top_level_angle_unit(&src.to_ascii_lowercase())
            {
                v.to_degrees()
            } else {
                v
            };
            format_dimension_inner(deg, Some("deg"))
        }
        MathFoldKind::Time => format_dimension_inner(v, Some("s")),
        _ => format_dimension_inner(v, None),
    })
}

/// 后序遍历：树内全部 tree-counting 叶替换为数值（掩码求值用）。
fn mask_tree_counting(expr: &mut CalcExpr, v: f64) {
    match expr {
        CalcExpr::TreeCounting(_) => *expr = CalcExpr::Number(v),
        // anchor()/anchor-size() 叶无静态值不可掩码替换——保留原叶（求值期
        // None 由调用方塌缩失败兜底）。
        CalcExpr::Anchor { .. } => {}
        CalcExpr::Number(_) | CalcExpr::Length(_) | CalcExpr::Time(_) | CalcExpr::Resolution(_) => {}
        CalcExpr::BinaryOp(l, _, r) => {
            mask_tree_counting(l, v);
            mask_tree_counting(r, v);
        }
        CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter_mut().for_each(|a| mask_tree_counting(a, v)),
        CalcExpr::Clamp { min, val, max } => {
            mask_tree_counting(min, v);
            mask_tree_counting(val, v);
            mask_tree_counting(max, v);
        }
        CalcExpr::UnaryOp(_, inner) => mask_tree_counting(inner, v),
        // calc-mix() 项/权重内 opaque：串化边界外（fold_mix_dimension 先路由）。
        CalcExpr::Mix(_) => {}
        CalcExpr::BinaryMathOp(_, l, r) => {
            mask_tree_counting(l, v);
            mask_tree_counting(r, v);
        }
        // progress() 实参内 sibling 叶递归掩码（`progress(sibling-index(), 1, 3)`
        // 掩码后静态可求值——与 calc_expr_has_tree_counting 递归口径对称）。
        CalcExpr::Progress { value, start, end, .. } => {
            mask_tree_counting(value, v);
            mask_tree_counting(start, v);
            mask_tree_counting(end, v);
        }
    }
}

/// 顶层乘法链因子展开（仅 [`CalcOp::Multiply`]；其他复合形态返 None）。
fn flatten_multiply_chain(expr: &CalcExpr) -> Option<Vec<&CalcExpr>> {
    match expr {
        CalcExpr::BinaryOp(l, CalcOp::Multiply, r) => {
            let mut out = flatten_multiply_chain(l)?;
            out.extend(flatten_multiply_chain(r)?);
            Some(out)
        }
        CalcExpr::TreeCounting(_) => Some(vec![expr]),
        // 加减/min/max/函数包裹等复合树含 opaque：串化边界外（FIXME 无钉面）。
        _ if calc_expr_has_tree_counting(expr) => None,
        leaf => Some(vec![leaf]),
    }
}

/// [`LengthValue`] calc 树可达维度原子的数值（关键字/嵌套式防御臂返 None）。
fn length_atom_value(lv: &LengthValue) -> Option<f64> {
    Some(match lv {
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
        // g24：viewport 单位族系数直读（provenance 变体全集）。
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
        | LengthValue::Vb(v)
        | LengthValue::Vi(v)
        | LengthValue::Cqw(v)
        | LengthValue::Cqh(v)
        | LengthValue::Cqi(v)
        | LengthValue::Cqb(v)
        | LengthValue::Cqmin(v)
        | LengthValue::Cqmax(v)
        | LengthValue::Ch(v)
        | LengthValue::Rch(v)
        | LengthValue::Ic(v)
        | LengthValue::Ric(v)
        | LengthValue::Lh(v)
        | LengthValue::Rlh(v)
        | LengthValue::Percentage(v) => *v,
        _ => return None,
    })
}

/// 裸 sibling 函数形识别（无 calc 包裹；容忍内部空白 `sibling-index( )`）——
/// z-index `<integer>` 槽语料形态。返回归一函数名。
fn sibling_bare_fn(v: &str) -> Option<&'static str> {
    let lower = v.trim().to_ascii_lowercase();
    for (name, canonical) in [
        ("sibling-index", "sibling-index()"),
        ("sibling-count", "sibling-count()"),
    ] {
        if let Some(rest) = lower.strip_prefix(name) {
            if rest.trim() == "()" {
                return Some(canonical);
            }
        }
    }
    None
}

/// 维度标量折叠入口：整体求值 NaN 且树内存在「任一实参 NaN 且实参 canonical
/// 单位分歧」clamp 节点时结构外提（§10.6——NaN × 任意数恒 NaN，外层标量上下文
/// 丢弃，clamp 实参单位维度信息保留到 used-value 期 censor；
/// `calc(1 * clamp(NaN * 2em, NaN * 4px, NaN * 8pt))` →
/// `clamp(NaN * 1em, NaN * 1px, NaN * 1px)`，calc-infinity-nan-serialize-length
/// 语料行驱动）；否则整体塌缩为 `calc(<n>)`/`calc(<n><unit>)`（min/max 含
/// NaN 亦塌缩——结果单位取树首维度叶，§10.6 毒化语义求值期已定）。
fn fold_dimension_calc(expr: &CalcExpr) -> Option<String> {
    if let CalcExpr::Mix(items) = expr {
        return fold_mix_dimension(items, expr);
    }
    if let Some(s) = fold_mix_nest_sum(expr) {
        return Some(s);
    }
    if scalar_value(expr).is_some_and(|v| v.is_nan()) {
        if let Some([min, val, max]) = find_divergent_nan_clamp(expr) {
            return Some(format!(
                "clamp({}, {}, {})",
                scalar_fold_inner(min)?,
                scalar_fold_inner(val)?,
                scalar_fold_inner(max)?
            ));
        }
    }
    // 有限百分比树不标量塌缩：eval 对 % 叶直读数值（无布局基准），min/max
    // 混 % 形会丢维度语义（`min(20px, 10%)` 误塌 `calc(20px)`——minmax-length-
    // percent-serialize 语料行）；`calc(100% + 50%)` 保留原文同口径（§10.6
    // 两级求值③）。非有限毒化形不拦——`calc(1% * NaN)` → `calc(NaN * 1%)`
    // canonical 依赖 % 叶单位 provenance（calc-infinity-nan-serialize-length
    // 语料桶）。progress 实参内 % 屏蔽（§progress 比值与基准无关——
    // `progress(1%, 0%, 100%)` → `calc(0.01)` 语料钉面，g33）。
    if super::calc_mix::expr_has_percentage_leaf_outside_progress(expr) {
        let v = scalar_value(expr)?;
        if !v.is_finite() {
            return Some(format!("calc({})", format_dimension_inner(v, dimension_suffix(expr))));
        }
        return None;
    }
    Some(format!("calc({})", scalar_fold_inner(expr)?))
}

/// calc-mix() 指定值折叠（CSS Values 5 tentative，serialize/computed 语料钉面）：
/// ① 任一 calc() 形权重 → 原样保留（None——serialize 页
/// `calc-mix(1 calc(150%), 3 100%)` 行，Chrome/Blink 口径：指定值期不折叠
/// calc 形权重）；② 全零塌缩（无缺失且全字面 0 → `calc(0<首项单位>)`，
/// % 项树标量求值 fail 的救面——`calc-mix(1% 0%, 3px 0%)` → `calc(0%)`）；
/// ③ 标量塌缩（全字面权重 + 值可解析 → `calc(<n>[unit])`）；
/// ④ 归一化串（布局依赖树——em 等项标量不可解析：缺失填充/Σ>100% 归一/
/// 零权重缺失项丢弃，值项复用原文保单位原貌）。
fn fold_mix_dimension(items: &[CalcMixItem], expr: &CalcExpr) -> Option<String> {
    if let Some((v, suffix)) = mix_leaf_term(items, expr) {
        return Some(format!("calc({})", format_dimension_inner(v, suffix)));
    }
    if items.iter().any(|it| matches!(it.weight, Some(CalcMixWeight::Expr(_)))) {
        return None;
    }
    fold_mix_normalized(items)
}

/// Mix 叶项化（嵌套和串收集面，[`fold_mix_dimension`] 前两臂共用）：Expr 形
/// 权重不可项化；全字面零权重塌缩 (0, 首项单位)；标量可解析塌缩 (值, 树首
/// 单位)。布局依赖树（em 等）返 None——顶层走归一化串臂、嵌套和串整体
/// 放弃项化。
fn mix_leaf_term(items: &[CalcMixItem], expr: &CalcExpr) -> Option<(f64, Option<&'static str>)> {
    if items.iter().any(|it| matches!(it.weight, Some(CalcMixWeight::Expr(_)))) {
        return None;
    }
    let all_zero = !items.is_empty()
        && items
            .iter()
            .all(|it| matches!(it.weight, Some(CalcMixWeight::Literal(p)) if p == 0.0));
    if all_zero {
        return Some((0.0, dimension_suffix(&items[0].value)));
    }
    // 纯 % 值项字面权重混合：加权和符号解析保 % 维度（% 叶 scalar_value
    // 无基准盲区补面——`calc(10px + calc-mix(10% 50%, 30% 50%))` →
    // `calc(20% + 10px)` 语料行；权重/填充/分母公式同 eval_mix，used 值
    // 期才需布局基准）。
    if let Some(ws) = filled_literal_weights(items) {
        if let Some(acc) = items.iter().zip(&ws).try_fold(0.0, |acc, (it, w)| match &it.value {
            CalcExpr::Length(LengthValue::Percentage(p)) => Some(acc + p * w),
            _ => None,
        }) {
            let denom = ws.iter().copied().sum::<f64>().max(100.0);
            return Some((acc / denom, dimension_suffix(expr)));
        }
    }
    scalar_value(expr).map(|v| (v, dimension_suffix(expr)))
}

/// 字面权重有效值表：clamp [0,100] + 缺失填充 `max(0,100-Σ)/n`；含 Expr 形
/// 权重 → None。归一化串臂与 % 值符号解析臂共用（公式同 eval_mix 求值期）。
fn filled_literal_weights(items: &[CalcMixItem]) -> Option<Vec<f64>> {
    if items.iter().any(|it| matches!(it.weight, Some(CalcMixWeight::Expr(_)))) {
        return None;
    }
    let n_missing = items.iter().filter(|it| it.weight.is_none()).count();
    let sum_explicit: f64 = items
        .iter()
        .filter_map(|it| match &it.weight {
            Some(CalcMixWeight::Literal(p)) => Some(p.clamp(0.0, 100.0)),
            _ => None,
        })
        .sum();
    let fill = if n_missing > 0 {
        (100.0 - sum_explicit).max(0.0) / n_missing as f64
    } else {
        0.0
    };
    Some(
        items
            .iter()
            .map(|it| match &it.weight {
                Some(CalcMixWeight::Literal(p)) => p.clamp(0.0, 100.0),
                _ => fill,
            })
            .collect(),
    )
}

/// calc-mix() 指定值归一化串：缺失权重填充 `max(0, 100-Σ)/n`、填充为零的
/// 缺失项丢弃、Σ>100% 全项除以 Σ（serialize 页「more than 100%」组
/// `calc-mix(10px 75%, 3em 75%, 5em, 7em)` → `calc-mix(10px 50%, 3em 50%)`）；
/// Σ<100% 且无缺失时保持原权重（同页 25% 组不归一）。可达性：仅布局依赖
/// 树（标量不可解析）——全字面权重 number 树标量恒可解析，本臂仅 Length
/// 槽可达。
fn fold_mix_normalized(items: &[CalcMixItem]) -> Option<String> {
    let ws = filled_literal_weights(items)?;
    let mut parts: Vec<(&str, f64)> = Vec::with_capacity(items.len());
    for (it, w) in items.iter().zip(&ws) {
        if it.weight.is_some() || *w > 0.0 {
            parts.push((&it.raw, *w));
        }
        // fill=0（Σ≥100%）→ 缺失项丢弃。
    }
    if parts.is_empty() {
        return None;
    }
    let total: f64 = parts.iter().map(|(_, w)| *w).sum();
    // 归一化除数按百分数口径：Σ>100% 时各项 w/(Σ/100)（75%/75% 组 → 50%），
    // Σ≤100% 保持原权重数字。
    let div = if total > 100.0 { total / 100.0 } else { 1.0 };
    let inner = parts
        .iter()
        .map(|(raw, w)| format!("{} {}%", raw, format_number_6dp(w / div)))
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!("calc-mix({})", inner))
}

/// 嵌套 calc-mix 树的指定值 canonical 和串（CSS Values 4 §10.9 指定值
/// canonical 化；calc-mix serialize 语料「外层 calc 嵌套」桶驱动）：顶层非
/// Mix 但加法树含 Mix 叶——各叶项化（标量叶直读、Mix 叶按 [`mix_leaf_term`]
/// 塌缩取维度），同单位常量合并、% 项前置其余保序、单项落既有塌缩串
///（`calc(10px + calc-mix(1% 0%, 3px 0%))` → `calc(0% + 10px)`）。
/// min/max/clamp/数学函数复合节点、布局依赖叶、number 位 Mix 叶不可项化
/// → None 保持原文（sibling-index() 形挂账同理）。
fn fold_mix_nest_sum(expr: &CalcExpr) -> Option<String> {
    if !super::calc_mix::expr_contains_mix(expr) {
        return None;
    }
    let mut terms = Vec::new();
    collect_sum_terms(expr, 1.0, &mut terms)?;
    let mut merged: Vec<(f64, Option<&'static str>)> = Vec::new();
    for (v, s) in terms {
        if let Some(m) = merged.iter_mut().find(|(_, ms)| *ms == s) {
            m.0 += v;
        } else {
            merged.push((v, s));
        }
    }
    // % 项前置（语料面 px+% 形 canonical 序）；FIXME(canonical): 完整单位序
    //（number < % < 各 canonical 单位序）待全值域钉面。
    merged.sort_by_key(|(_, s)| if *s == Some("%") { 0 } else { 1 });
    if let [(v, s)] = &merged[..] {
        return Some(format!("calc({})", format_dimension_inner(*v, *s)));
    }
    let inner = merged
        .iter()
        .map(|(v, s)| format_dimension_inner(*v, *s))
        .collect::<Vec<_>>()
        .join(" + ");
    Some(format!("calc({})", inner))
}

// === min/max/clamp canonical 保持串化（CSS Values 4 §10.6 sort / §10.9）===
//
// [`fold_dimension_calc`] 布局依赖树（有限 %、em/vh 等叶）不塌缩时的
// canonical 面——minmax/clamp serialize 语料钉面（margin-left/margin-top
// 槽）：`min(1% + 1px)` → `calc(1% + 1px)`、`min(20px, 10%)` 保序、
// `calc(min(10% + 1px) + max(1em + 10%) + min(10% + 20px))` →
// `calc(30% + 1em + 21px)`、`calc(0px - clamp(1px, 1em, 1vh))` verbatim。

/// [`LengthValue`] 维度原子系数直读（canonical 叶项化——布局依赖值不解析，
/// 与 [`length_suffix`] 变体名单同形；关键字/嵌套式防御臂返 None）。
fn length_leaf_value(lv: &LengthValue) -> Option<f64> {
    Some(match lv {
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
        // g24：viewport 单位族系数直读（provenance 变体全集）。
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
        | LengthValue::Vb(v)
        | LengthValue::Vi(v)
        | LengthValue::Cqw(v)
        | LengthValue::Cqh(v)
        | LengthValue::Cqi(v)
        | LengthValue::Cqb(v)
        | LengthValue::Cqmin(v)
        | LengthValue::Cqmax(v)
        | LengthValue::Ch(v)
        | LengthValue::Rch(v)
        | LengthValue::Ic(v)
        | LengthValue::Ric(v)
        | LengthValue::Lh(v)
        | LengthValue::Rlh(v)
        | LengthValue::Percentage(v) => *v,
        _ => return None,
    })
}

/// min/max/clamp 树 specified 值 canonical 保持串化（§10.6 sort / §10.9）：
///
/// - min/max 多实参**保序**（指定值语义序——`min(20px, 10%)` 不重排），逐
///   实参 canonical；单参 ≡ calc(实参) 解包（§10.5）；clamp 三实参保序；
/// - 和串叶项 canonical：同单位系数合并、`-0` 归一（`format_number_6dp`）、
///   排序 number → % → 维度（单位 ASCII CI 升序——`30% + 1em + 21px`）；
///   min/max/clamp 节点殿后保源序（`0px - clamp(1px, 1em, 1vh)`），可标量
///   折叠节点（全 px/s 树）塌缩为标量项；
/// - 乘积项 number 系数前置、sum 语境括号化（`1px + (0.4 * min(1em, 1px))`）；
/// - 无法确证形态（除法节点、多非标量因子、trig/abs 复合等）返 None——
///   调用方保留原文（零回归边界）。
pub(crate) fn canonical_math_specified(expr: &CalcExpr) -> Option<String> {
    match expr {
        CalcExpr::Min(_) | CalcExpr::Max(_) | CalcExpr::Clamp { .. } => {
            let args: Vec<&CalcExpr> = match expr {
                CalcExpr::Min(a) | CalcExpr::Max(a) => a.iter().collect(),
                CalcExpr::Clamp { min, val, max } => vec![min.as_ref(), val.as_ref(), max.as_ref()],
                _ => unreachable!(),
            };
            let name = match expr {
                CalcExpr::Min(_) => "min",
                CalcExpr::Max(_) => "max",
                _ => "clamp",
            };
            match args.as_slice() {
                // 单参 min/max ≡ calc(实参)（§10.5）；clamp 单参形非法，
                // parse 不可达——canonical 与 parse 文法一致按和串兜底。
                [only] if !matches!(expr, CalcExpr::Clamp { .. }) => {
                    Some(format!("calc({})", canonical_sum_terms(only)?))
                }
                _ => {
                    let parts = args.iter().map(|a| canonical_math_arg(a)).collect::<Option<Vec<_>>>()?;
                    Some(format!("{}({})", name, parts.join(", ")))
                }
            }
        }
        // progress() 保形发射（css-values-5 §progress——实参静态不可求值时
        // canonical 保持串化，progress-serialize 语料 `progress(10em, 0px,
        // 10em)` / no-clamp 保形钉面）：实参逐个 canonical，`no-clamp` 关键字
        // 前置保形。
        // https://drafts.csswg.org/css-values-5/#progress
        CalcExpr::Progress {
            no_clamp,
            value,
            start,
            end,
        } => {
            let parts = [value.as_ref(), start.as_ref(), end.as_ref()]
                .into_iter()
                .map(canonical_math_arg)
                .collect::<Option<Vec<_>>>()?;
            Some(format!(
                "progress({}{})",
                if *no_clamp { "no-clamp " } else { "" },
                parts.join(", ")
            ))
        }
        // anchor()/anchor-size() 顶层叶直发（<length-percentage> 函数值本身
        // 是合法声明值，无需 calc 壳——`calc(anchor(…))` 单参解包，anchor-parse-
        // valid 语料钉面）；叶文本 parse 期已 canonical。
        CalcExpr::Anchor { is_size, args } => {
            Some(format!("{}({})", if *is_size { "anchor-size" } else { "anchor" }, args))
        }
        _ => Some(format!("calc({})", canonical_sum_terms(expr)?)),
    }
}

/// min/max/clamp 单实参 canonical 串（实参序保留）：嵌套函数节点递归
/// [`canonical_math_specified`]，和差树/叶 → canonical 和串。
fn canonical_math_arg(expr: &CalcExpr) -> Option<String> {
    match expr {
        CalcExpr::Min(_) | CalcExpr::Max(_) | CalcExpr::Clamp { .. } => canonical_math_specified(expr),
        _ => canonical_sum_terms(expr),
    }
}

/// 剥一层配对的外括号（殿首唯一乘积项裸发射——`(0.5 * (A+B))` →
/// `0.5 * (A+B)`）；非括号包裹 / 首括号闭于串中（`(a) + (b)` 多段形）原样。
fn strip_outer_parens(node: &str) -> &str {
    let t = node.trim();
    if !(t.starts_with('(') && t.ends_with(')')) {
        return t;
    }
    let bytes = t.as_bytes();
    let mut depth = 0i32;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 && i != bytes.len() - 1 {
                    return t;
                }
            }
            _ => {}
        }
    }
    &t[1..bytes.len() - 1]
}

/// 和差树 canonical 和串：项收集（[`collect_canonical_terms`]）→ 同单位
/// 标量合并 → 排序（number/%/维度 ASCII CI）→ 节点殿后发射。
fn canonical_sum_terms(expr: &CalcExpr) -> Option<String> {
    let mut scalars: Vec<(f64, Option<&'static str>)> = Vec::new();
    let mut nodes: Vec<(bool, String)> = Vec::new();
    collect_canonical_terms(expr, 1.0, &mut scalars, &mut nodes)?;
    // 同单位标量合并（-0 归一由 format_number_6dp 发射面处理）。
    let mut merged: Vec<(f64, Option<&'static str>)> = Vec::new();
    for (v, u) in scalars {
        match merged.iter_mut().find(|(_, mu)| *mu == u) {
            Some(m) => m.0 += v,
            None => merged.push((v, u)),
        }
    }
    // 排序：number → % → 维度（单位 ASCII CI 升序；稳定序保同键源序）。
    merged.sort_by_key(|(_, u)| match u {
        None => (0u8, String::new()),
        Some("%") => (1u8, String::new()),
        Some(s) => (2u8, s.to_ascii_lowercase()),
    });
    let mut parts: Vec<String> = Vec::new();
    for (v, u) in &merged {
        if parts.is_empty() {
            parts.push(format_dimension_inner(*v, *u));
        } else if *v < 0.0 {
            parts.push(format!("- {}", format_dimension_inner(-*v, *u)));
        } else {
            parts.push(format!("+ {}", format_dimension_inner(*v, *u)));
        }
    }
    for (positive, node) in &nodes {
        if parts.is_empty() {
            // 殿首节点：负号节点未钉面 → None 保留原文。乘积形外括号冗余
            // 剥除（唯一项 `calc(0.5 * (A+B))` 裸发射——sum 语境括号化只在
            // 项间；anchor-parse-valid 语料钉面）。`(a) + (b)` 多段形不剥。
            if !*positive {
                return None;
            }
            parts.push(strip_outer_parens(node).to_string());
        } else {
            parts.push(format!("{} {}", if *positive { "+" } else { "-" }, node));
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join(" "))
}

/// 递归项收集（符号沿 Subtract 右臂传播）：标量项（叶系数直读、可折叠
/// min/max/clamp 节点、乘积链）与节点项（不可折叠 min/max/clamp）。
/// 除法节点、单参解包外的复合形态返 None（canonical bail——原文保留）。
fn collect_canonical_terms(
    expr: &CalcExpr,
    sign: f64,
    scalars: &mut Vec<(f64, Option<&'static str>)>,
    nodes: &mut Vec<(bool, String)>,
) -> Option<()> {
    match expr {
        CalcExpr::BinaryOp(l, op, r) => match op {
            CalcOp::Add => {
                collect_canonical_terms(l, sign, scalars, nodes)?;
                collect_canonical_terms(r, sign, scalars, nodes)
            }
            CalcOp::Subtract => {
                // parser 一元负号伪形零锚（parse_factor 负 Length 叶 `0px - x` /
                // 负式 `0 - x` 保族重写）：左臂零锚不落项，右臂直接反号——
                // `-5%` 类负叶 canonical 幂等（伪 0px 项入和会改写恒等形）。
                if is_zero_anchor(l) {
                    return collect_canonical_terms(r, -sign, scalars, nodes);
                }
                collect_canonical_terms(l, sign, scalars, nodes)?;
                collect_canonical_terms(r, -sign, scalars, nodes)
            }
            CalcOp::Multiply => canonical_product_term(expr, sign, scalars, nodes),
            CalcOp::Divide => {
                // §10.6 canonical 除法：number 除数 → 乘系数形（`X/2` ≡
                // `0.5 * X`——和差树因子保留括号、函数/anchor 节点因子乘积形、
                // 维度叶系数并入标量；anchor-parse-valid 语料
                // `calc((anchor(…) + anchor(…)) / 2)` 钉面）。零除/维度除数
                //（比例）无语料钉面——保留原文。
                if let CalcExpr::Number(n) = r.as_ref() {
                    if *n != 0.0 {
                        return product_term_from_factors(&[l.as_ref()], sign / *n, scalars, nodes);
                    }
                }
                None
            }
        },
        CalcExpr::Min(args) | CalcExpr::Max(args) => match args.as_slice() {
            // 单参 min/max ≡ calc(实参)（§10.5）——和内解包
            //（`calc(min(10% + 1px) + max(1em + 10%) + …)` 项合并语料钉面）。
            [only] => collect_canonical_terms(only, sign, scalars, nodes),
            _ => {
                if let Some(v) = scalar_value(expr) {
                    if !v.is_finite() {
                        return None;
                    }
                    let suffix = dimension_suffix(expr)?;
                    scalars.push((sign * v, Some(suffix)));
                    return Some(());
                }
                nodes.push((sign > 0.0, canonical_math_specified(expr)?));
                Some(())
            }
        },
        CalcExpr::Clamp { .. } => {
            if let Some(v) = scalar_value(expr) {
                if !v.is_finite() {
                    return None;
                }
                let suffix = dimension_suffix(expr)?;
                scalars.push((sign * v, Some(suffix)));
                return Some(());
            }
            nodes.push((sign > 0.0, canonical_math_specified(expr)?));
            Some(())
        }
        // anchor()/anchor-size() 函数叶 → 节点项（<length-percentage> 族
        // opaque 不可标量折叠；canonical 排序节点殿后——`calc(anchor(…) +
        // 10%)` → `calc(10% + anchor(…))`，anchor-parse-valid 语料钉面）。
        // 叶文本 parse 期已 canonical（[`super::anchor::canonicalize_anchor_call_args`]）。
        CalcExpr::Anchor { is_size, args } => {
            nodes.push((
                sign > 0.0,
                format!("{}({})", if *is_size { "anchor-size" } else { "anchor" }, args),
            ));
            Some(())
        }
        CalcExpr::Number(n) => {
            scalars.push((sign * *n, None));
            Some(())
        }
        CalcExpr::Time(v) => {
            scalars.push((sign * *v, Some("s")));
            Some(())
        }
        // 长度叶系数直读（不解析——em/vh/% 布局依赖值保留维度；物理单位
        // parse 期已归一 px，系数即 canonical）。
        CalcExpr::Length(lv) => {
            let suffix = length_suffix(lv)?;
            scalars.push((sign * length_leaf_value(lv)?, Some(suffix)));
            Some(())
        }
        // 其余复合形态（trig/abs 节点、calc-mix、tree-counting）无语料钉面
        // ——保留原文。
        _ => None,
    }
}

/// 乘积链 canonical 项（§10.6：number 因子合并、系数前置）：因子全数值 →
/// 标量；单一非数值因子 → 节点项（[`product_term_from_factors`] 分派）。
fn canonical_product_term(
    expr: &CalcExpr,
    sign: f64,
    scalars: &mut Vec<(f64, Option<&'static str>)>,
    nodes: &mut Vec<(bool, String)>,
) -> Option<()> {
    let factors = flatten_multiply_factors(expr)?;
    let mut coeff = sign;
    let mut non_number: Vec<&CalcExpr> = Vec::new();
    for f in factors {
        match f {
            CalcExpr::Number(n) => coeff *= *n,
            _ => non_number.push(f),
        }
    }
    product_term_from_factors(&non_number, coeff, scalars, nodes)
}

/// 非数值因子集 canonical 项（§10.6 number-first 乘积形，系数 `coeff` 已
/// 含全部 number 因子与符号）：单一和差树因子 `c * (…)`、函数/anchor 节点
/// 因子 `c * node`（sum 语境括号化由调用方包法承担——本函数产出含外括号）、
/// 单维度叶因子系数直读合并标量、纯数值因子集无量纲标量。多非数值因子返
/// None（除法转乘复用——除数 number 已入 coeff，因子集 = 被除式单因子）。
fn product_term_from_factors(
    non_number: &[&CalcExpr],
    coeff: f64,
    scalars: &mut Vec<(f64, Option<&'static str>)>,
    nodes: &mut Vec<(bool, String)>,
) -> Option<()> {
    match non_number {
        // 纯数值积 → 无量纲标量。
        [] => {
            scalars.push((coeff, None));
            Some(())
        }
        // 单一和差树因子：常数因子分配律优先（css-values-4 §10.5 简化——
        // calc-nesting-002 `calc(300px - 1 * (0% + 100px))` → `calc(0% +
        // 200px)`、`calc(0px - 1 * (min(20%, 20px) - 10px))` → `calc(10px -
        // min(20%, 20px))` 语料驱动）：trial 收集全展开入和项。trial 失败
        //（opaque 树不可项化）或 |coeff| ≠ 1（节点项无 ± 发射可承载系数——
        // `2 * min(…)` 保持乘积形）→ 回落 `c * (…)` number-first 乘积形
        //（anchor-parse-valid `calc((anchor(…) + anchor(…)) / 2)` →
        // `calc(0.5 * (…))` 钉面保持；±1 系数节点符号由和项 ± 发射承载）。
        [CalcExpr::BinaryOp(_, CalcOp::Add, _) | CalcExpr::BinaryOp(_, CalcOp::Subtract, _)] => {
            let mut trial_scalars = Vec::new();
            let mut trial_nodes = Vec::new();
            if collect_canonical_terms(non_number[0], coeff, &mut trial_scalars, &mut trial_nodes).is_some()
                && (trial_nodes.is_empty() || coeff == 1.0 || coeff == -1.0)
            {
                scalars.extend(trial_scalars);
                nodes.extend(trial_nodes);
                return Some(());
            }
            let inner = canonical_sum_terms(non_number[0])?;
            nodes.push((true, format!("({} * ({}))", format_number_6dp(coeff), inner)));
            Some(())
        }
        // 单一函数节点因子 → `(c * node)`。
        [CalcExpr::Min(_) | CalcExpr::Max(_) | CalcExpr::Clamp { .. } | CalcExpr::Anchor { .. }] => {
            let inner = canonical_math_specified(non_number[0])?;
            nodes.push((true, format!("({} * {})", format_number_6dp(coeff), inner)));
            Some(())
        }
        // 单一维度叶因子 → 系数并入标量项（`2 * 1em` ≡ `2em` 叶直读）。
        [CalcExpr::Length(lv)] => {
            let suffix = length_suffix(lv)?;
            scalars.push((coeff * length_leaf_value(lv)?, Some(suffix)));
            Some(())
        }
        _ => None,
    }
}

/// 顶层乘法链因子展开（仅 Multiply 递归；因子位非乘积复合原样保留——
/// 由调用方按单因子分派）。
fn flatten_multiply_factors(expr: &CalcExpr) -> Option<Vec<&CalcExpr>> {
    match expr {
        CalcExpr::BinaryOp(l, CalcOp::Multiply, r) => {
            let mut out = flatten_multiply_factors(l)?;
            out.extend(flatten_multiply_factors(r)?);
            Some(out)
        }
        leaf => Some(vec![leaf]),
    }
}

/// parser 一元负号伪形零锚判定（parse_factor 负号保族重写锚——Length 叶
/// `Px(0)`、其余式 `Number(0)`；数值恒 0.0）。
fn is_zero_anchor(expr: &CalcExpr) -> bool {
    matches!(expr, CalcExpr::Number(n) if *n == 0.0)
        || matches!(expr, CalcExpr::Length(LengthValue::Px(p)) if *p == 0.0)
}

/// 加法树叶收集（符号沿 Subtract 右臂传播）；非有限值毒化返 None（NaN
/// 塌缩臂接手）。乘除实参位、min/max/clamp/数学函数节点不展开——叶级
/// 常量项化仅覆盖纯和差树。
fn collect_sum_terms(expr: &CalcExpr, sign: f64, terms: &mut Vec<(f64, Option<&'static str>)>) -> Option<()> {
    match expr {
        CalcExpr::BinaryOp(l, op, r) => match op {
            CalcOp::Add => {
                collect_sum_terms(l, sign, terms)?;
                collect_sum_terms(r, sign, terms)
            }
            CalcOp::Subtract => {
                collect_sum_terms(l, sign, terms)?;
                collect_sum_terms(r, -sign, terms)
            }
            _ => None,
        },
        CalcExpr::Mix(items) => {
            let (v, suffix) = mix_leaf_term(items, expr)?;
            if !v.is_finite() {
                return None;
            }
            // number 位 Mix 叶在维度和串中不可项化（number+length 型别混入，
            // 语料无驱动形；None 落回既有标量塌缩臂零漂移）。
            suffix?;
            terms.push((sign * v, suffix));
            Some(())
        }
        // 裸 % 叶：无 ctx 不可标量求值（scalar_value 两级 fallback 均滤有限
        // 值）——系数直读，% 即 canonical 后缀（`calc(10% + 0%)` 合并面）。
        CalcExpr::Length(LengthValue::Percentage(p)) => {
            terms.push((sign * *p, Some("%")));
            Some(())
        }
        _ => {
            let v = scalar_value(expr)?;
            if !v.is_finite() {
                return None;
            }
            let suffix = dimension_suffix(expr)?;
            terms.push((sign * v, Some(suffix)));
            Some(())
        }
    }
}

/// 树内首个「任一实参 NaN 且实参 canonical 单位分歧」clamp 节点（左序深先）。
fn find_divergent_nan_clamp(expr: &CalcExpr) -> Option<[&CalcExpr; 3]> {
    match expr {
        // anchor()/anchor-size() 叶无子树不递归。
        CalcExpr::Anchor { .. } => None,
        CalcExpr::Clamp { min, val, max } => {
            let args = [min.as_ref(), val.as_ref(), max.as_ref()];
            let any_nan = args.iter().any(|a| scalar_value(a).is_some_and(|v| v.is_nan()));
            let suffixes = args.map(dimension_suffix);
            let divergent = suffixes[0] != suffixes[1] || suffixes[1] != suffixes[2];
            if any_nan && divergent {
                return Some(args);
            }
            args.into_iter().find_map(find_divergent_nan_clamp)
        }
        CalcExpr::Number(_) | CalcExpr::Length(_) | CalcExpr::Time(_) | CalcExpr::Resolution(_) => None,
        CalcExpr::BinaryOp(a, _, b) | CalcExpr::BinaryMathOp(_, a, b) => {
            find_divergent_nan_clamp(a).or_else(|| find_divergent_nan_clamp(b))
        }
        CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().find_map(find_divergent_nan_clamp),
        CalcExpr::UnaryOp(_, inner) => find_divergent_nan_clamp(inner),
        CalcExpr::Mix(items) => items
            .iter()
            .filter_map(|it| {
                find_divergent_nan_clamp(&it.value).or_else(|| match &it.weight {
                    Some(CalcMixWeight::Expr(w)) => find_divergent_nan_clamp(w),
                    _ => None,
                })
            })
            .next(),
        // tree-counting 叶非复合节点（无 clamp 实参位）。
        CalcExpr::TreeCounting(_) => None,
        // progress() 实参内嵌 clamp 递归搜索（左序深先，同 Min/Max 口径）。
        CalcExpr::Progress { value, start, end, .. } => [value.as_ref(), start.as_ref(), end.as_ref()]
            .into_iter()
            .find_map(find_divergent_nan_clamp),
    }
}

/// 非有限标量核证（§10.6 非有限值与参考维度无关；有限维度依赖值不折叠）：
/// ①无 ctx 求值（px/s/纯 number 树可达；progress % 相对消解等 basis 无关
/// 有限形必须先行——recon progress-serialize P2F 判例）；②失败→默认字体
/// 基准重试（em/rem 树，NaN/∞ 与字体无关；有限 em 值依赖实际字体，不折叠）；
/// ③仍失败→parent_length=100 参考核证（% 叶树：0 基准会把 `∞ * 1%` 0-乘成
/// NaN（0×∞），非有限型别失真，100% 参考保型别——WPT
/// calc-infinity-nan-serialize-length `calc(1% * ±infinity)` 语料驱动；
/// 非 % 树基准不参与求值恒等；有限 % 式布局依赖，滤除不折叠——
/// `calc(100% + 50%)` 保留原文口径不变）。
fn scalar_value(expr: &CalcExpr) -> Option<f64> {
    match eval_calc(expr, None) {
        Some(v) => Some(v),
        None => match eval_calc_with_default_font(expr) {
            Some(v) if !v.is_finite() => Some(v),
            None => eval_calc(expr, Some(100.0)).filter(|v| !v.is_finite()),
            _ => None,
        },
    }
}

/// 折叠内文（无 calc 包裹）：有限 → `<n>`/`<n><unit>`；NaN/±∞ →
/// `NaN|±infinity * 1<unit>`（§10.6 canonical，`calc(NaN * 1px)` 语料形态）；
/// 无维度叶裸形态（number 位 `calc(NaN)`）。
pub(crate) fn format_dimension_inner(value: f64, suffix: Option<&str>) -> String {
    match (value.is_finite(), suffix) {
        (true, Some(s)) => format!("{}{}", format_number_6dp(value), s),
        (true, None) | (false, None) => format_number_6dp(value),
        (false, Some(s)) => format!("{} * 1{}", format_number_6dp(value), s),
    }
}

/// \<resolution\> dppx canonical 串化（css-values-4 §6.4）：有限 → `<n>dppx`；
/// NaN/±∞ → `NaN|±infinity * 1dppx`（§10.6 canonical）。g45 image-set
/// computed 面消费（engine computed_style；跨 crate 薄包装单实现）。
pub fn format_resolution_dppx(value: f64) -> String {
    format_dimension_inner(value, Some("dppx"))
}

/// 标量折叠内文：求值（[`scalar_value`] 两级）+ 树首维度叶 canonical 单位。
fn scalar_fold_inner(expr: &CalcExpr) -> Option<String> {
    Some(format_dimension_inner(scalar_value(expr)?, dimension_suffix(expr)))
}

/// 树首维度叶 canonical 单位后缀（左序第一个 Length/Time 叶——min/max NaN
/// 塌缩与非有限发射的单位 provenance；物理单位 parse 期已归一 px、ms 归一 s，
/// 后缀即 canonical 形）。无维度叶 → None（number 位）。
fn dimension_suffix(expr: &CalcExpr) -> Option<&'static str> {
    match expr {
        // anchor()/anchor-size() 叶无静态维度 provenance（锚几何 px 求值期
        // 才可决）。
        CalcExpr::Anchor { .. } => None,
        CalcExpr::Number(_) => None,
        CalcExpr::Length(lv) => length_suffix(lv),
        CalcExpr::Time(_) => Some("s"),
        // Resolution 叶 canonical 后缀恒 dppx（css-values-4 §6.4：x/dpi/dpcm
        // parse 期已归一 dppx——`calc(NaN * 1dppx)` 语料形态）。
        CalcExpr::Resolution(_) => Some("dppx"),
        CalcExpr::BinaryOp(a, _, b) | CalcExpr::BinaryMathOp(_, a, b) => {
            dimension_suffix(a).or_else(|| dimension_suffix(b))
        }
        CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().find_map(dimension_suffix),
        CalcExpr::Clamp { min, val, max } => dimension_suffix(min)
            .or_else(|| dimension_suffix(val))
            .or_else(|| dimension_suffix(max)),
        // sign() 恒产出 <number>（实参维度函数内消解不外泄，css-values-4
        // §10.5 数学函数型表）——同 progress() 先例可折叠性否定，`sign(1px)`
        // 在 Number 位不得折出 `calc(1px)` 量纲泄漏。
        CalcExpr::UnaryOp(UnaryMathOp::Sign, _) => None,
        CalcExpr::UnaryOp(_, inner) => dimension_suffix(inner),
        // calc-mix()：树首维度叶 = 首项维度叶（全零塌缩与 NaN 塌缩的单位
        // provenance——`calc-mix(1% 0%, 3px 0%)` → `calc(0%)` 首项 % 语料钉面）。
        CalcExpr::Mix(items) => items.iter().find_map(|it| dimension_suffix(&it.value)),
        // tree-counting 叶无维度单位（DOM 序号 <integer>）——or_else/find_map
        // 链继续向其余叶溯源（`1% * sibling-index()` 单位取 % 叶）。
        CalcExpr::TreeCounting(_) => None,
        // progress() 恒产出 <number>（实参维度函数内消解不外泄）——单位
        // provenance 只看节点外叶子（`progress(…) * 1px` 取 1px 叶；纯
        // progress 树即 number 位，Length 位折叠门据此保原文）。
        CalcExpr::Progress { .. } => None,
    }
}

/// [`LengthValue`] 维度原子 → canonical 后缀（calc 树内仅维度原子可达；
/// 关键字/嵌套式防御臂返 None）。
fn length_suffix(lv: &LengthValue) -> Option<&'static str> {
    Some(match lv {
        LengthValue::Px(_) => "px",
        LengthValue::Em(_) => "em",
        LengthValue::Ex(_) => "ex",
        LengthValue::Rex(_) => "rex",
        LengthValue::Cap(_) => "cap",
        LengthValue::Rcap(_) => "rcap",
        LengthValue::Rem(_) => "rem",
        LengthValue::Vh(_) => "vh",
        LengthValue::Vw(_) => "vw",
        LengthValue::Vmin(_) => "vmin",
        LengthValue::Vmax(_) => "vmax",
        // g24：sv*/lv*/dv*/vb/vi 单位 provenance 串化（§viewport-relative-lengths）。
        LengthValue::Svh(_) => "svh",
        LengthValue::Svw(_) => "svw",
        LengthValue::Svmin(_) => "svmin",
        LengthValue::Svmax(_) => "svmax",
        LengthValue::Svb(_) => "svb",
        LengthValue::Svi(_) => "svi",
        LengthValue::Lvh(_) => "lvh",
        LengthValue::Lvw(_) => "lvw",
        LengthValue::Lvmin(_) => "lvmin",
        LengthValue::Lvmax(_) => "lvmax",
        LengthValue::Lvb(_) => "lvb",
        LengthValue::Lvi(_) => "lvi",
        LengthValue::Dvh(_) => "dvh",
        LengthValue::Dvw(_) => "dvw",
        LengthValue::Dvmin(_) => "dvmin",
        LengthValue::Dvmax(_) => "dvmax",
        LengthValue::Dvb(_) => "dvb",
        LengthValue::Dvi(_) => "dvi",
        LengthValue::Vb(_) => "vb",
        LengthValue::Vi(_) => "vi",
        LengthValue::Cqw(_) => "cqw",
        LengthValue::Cqh(_) => "cqh",
        LengthValue::Cqi(_) => "cqi",
        LengthValue::Cqb(_) => "cqb",
        LengthValue::Cqmin(_) => "cqmin",
        LengthValue::Cqmax(_) => "cqmax",
        LengthValue::Ch(_) => "ch",
        LengthValue::Rch(_) => "rch",
        LengthValue::Ic(_) => "ic",
        LengthValue::Ric(_) => "ric",
        LengthValue::Lh(_) => "lh",
        LengthValue::Rlh(_) => "rlh",
        LengthValue::Percentage(_) => "%",
        _ => return None,
    })
}

/// 树内是否含 [`CalcExpr::Time`] 叶（<time> 位折叠门）。
fn expr_has_time_leaf(expr: &CalcExpr) -> bool {
    match expr {
        CalcExpr::Time(_) => true,
        // anchor()/anchor-size() 叶非 <time>。
        CalcExpr::Anchor { .. } => false,
        CalcExpr::Number(_) | CalcExpr::Length(_) | CalcExpr::Resolution(_) => false,
        CalcExpr::BinaryOp(a, _, b) | CalcExpr::BinaryMathOp(_, a, b) => expr_has_time_leaf(a) || expr_has_time_leaf(b),
        CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().any(expr_has_time_leaf),
        CalcExpr::Clamp { min, val, max } => {
            expr_has_time_leaf(min) || expr_has_time_leaf(val) || expr_has_time_leaf(max)
        }
        CalcExpr::UnaryOp(_, inner) => expr_has_time_leaf(inner),
        CalcExpr::Mix(items) => items.iter().any(|it| {
            expr_has_time_leaf(&it.value) || matches!(&it.weight, Some(CalcMixWeight::Expr(w)) if expr_has_time_leaf(w))
        }),
        // tree-counting 叶产出 <integer>（非 <time>）。
        CalcExpr::TreeCounting(_) => false,
        // progress() 恒产出 <number>（实参 time 族形 parse 入口 time-closed
        // 不可达）——time 性只看节点外叶子（`progress(1, 0, 1) * 1s` 取 1s 叶）。
        CalcExpr::Progress { .. } => false,
    }
}

/// 声明值 specified 折叠入口（按属性分派；None = 保留原文）。
///
/// 消费方：inline style 写面（native CSD canonicalize 链）与读出视图
///（mutation log replay `style_from_mutations_lw`）。白名单仅本轮有 WPT
/// 驱动案的属性：transform（rotate/scale 族 wrapper 折叠）、rotate/scale/
/// opacity（裸数学函数）、width + transition/animation duration/delay
///（calc-infinity-nan-serialize-length/time 语料桶）。其余属性原样保留。
pub fn fold_decl_specified(prop: &str, value: &str) -> Option<String> {
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    // CSS Values 5 §9.4.1：random() key parse 期 canonical 化（auto/省略展开
    // + `ua-` ident 替换 + 序归一 + 实参节单位归一/lite 折叠）。置于属性分派
    // 之前——random-serialize 语料跨白名单槽（height/font-size）与白名单槽
    //（width/rotate/time 族）同刀；custom property 值 random 不识别（§9.4
    // substitution 语义）跳过。消费方（写面四站：native CSD 双臂 + mutation
    // replay 三站）共享本入口。
    // https://drafts.csswg.org/css-values-5/#random-key-simplification
    if !prop.starts_with("--") {
        if let Some(c) = super::random::canonicalize_random_keys(v, prop) {
            return Some(c);
        }
    }
    // 刀 URLS（css-values-5 §request-url-modifiers，
    // <https://drafts.csswg.org/css-values-5/#request-url-modifiers>）：带
    // 请求修饰符 url 值 canonical 串化（已知修饰符字母序、未知丢弃、url 串
    // 恒引号形）——词元形判定 prop 无关（background-image 主靶语料；
    // border-image/list-style-image 等 url 消费槽同受益）。无修饰符值 None
    // 走既有分派零漂移。
    if super::parse_extended_visual::value_has_url_request_modifiers(v) {
        return Some(super::parse_extended_visual::canonicalize_url_modifier_value(v));
    }
    match prop {
        "transform" => fold_transform_math_specified(v),
        "rotate" => fold_math_specified(v, MathFoldKind::Angle),
        "scale" | "opacity" => fold_math_specified(v, MathFoldKind::Number),
        // 尺寸/时长槽数学形 canonical 折叠（g12 刀2：CSD 层 camelCase→kebab
        // 归一后到达，白名单 kebab 形）。text-indent 为 <length-percentage> 槽
        //（calc-mix 语料 serialize 页驱动 + calc(20% + 10px) 接受面回归钉）；
        // margin-top/margin-left 为 g23 minmax/clamp serialize 语料 margin 槽
        // 驱动（canonical 保持串化，§10.6 sort）；height 为 g24
        // calc-dimension-serialization-order 语料 height 槽驱动（同面）；
        // text-size-adjust 为 <percentage> 槽（css-size-adjust-1
        // §text-size-adjust-valid `calc(10% + 5%)` → `calc(15%)` 钉；plain
        // `200%` parse 失败 None 保留原文零漂移，sibling 树形
        // fold_tree_counting_calc 恒等保留）。
        // 刀 CALCSIZE-CANON（css-values-5 §8 calc-size() 指定值 canonical
        // 串化）：十三尺寸槽（写面门 [`style-system calc_size_decl_gate`]
        // 同槽清单）——basis px 归一 + sum % 前置/积项规范形/和内积项括号；
        // 非 calc-size 形 None 回落原 math fold（width/height 既有 g12 刀2
        // 行为零漂移）。canonical 形回写经门重验通过（门以 parse_math_
        // function 代裁同文法）。
        // https://drafts.csswg.org/css-values-5/#calc-size
        "width" | "height" | "min-width" | "max-width" | "min-height" | "max-height" | "block-size" | "inline-size"
        | "min-block-size" | "min-inline-size" | "max-block-size" | "max-inline-size" | "flex-basis" => {
            super::serialize_calc_size::canonicalize_calc_size_specified(v)
                .or_else(|| fold_math_specified(v, MathFoldKind::Length))
        }
        // css-sizing-4 §aspect-ratio 指定值 canonical 串化（css-sizing/aspect-ratio
        // parsing valid+computed 语料钉面）：文法 `[ auto || <ratio> ]`（`||` 序自由）
        // ——canonical auto 位前置（"16 auto"→"auto 16 / 1"）、单数补 " / 1"
        //（"16"→"16 / 1"）、空白归一（"1/1"→"1 / 1"）；零分量退化比合法保分量形
        //（"0 / 9"、"16 / 0"、"0 / 0"——css-values-4 §combine-ratio note 仅禁插值
        // 不禁设置）。非文法形（负/inf/nan/双 auto/残缺 token）None 保留原文
        //（invalid 形由写面 validate oracle 拒收同面）。
        // https://drafts.csswg.org/css-sizing-4/#aspect-ratio
        "aspect-ratio" => canonicalize_aspect_ratio_specified(v),
        // 刀 K281（css-transforms-1 §transform-origin-property）：transform-origin
        // 指定值 canonical 串化——水平轴先行 + 缺省轴补 center + z 缺省省略 +
        // 关键字保形（`center left 6px` → `left center 6px`、`top` → `center
        // top`；valid 页 11 形 canonical 表驱动）。单源解析
        // [`parse_transform_origin`]（写面 validate / apply 槽位同点）；解析
        // 失败 / substitution 形 None 保留原文零漂移。
        // https://drafts.csswg.org/css-transforms-1/#transform-origin-property
        "transform-origin" => canonicalize_transform_origin_specified(v),
        "text-indent" | "margin-top" | "margin-left" | "text-size-adjust" => {
            fold_math_specified(v, MathFoldKind::Length)
        }
        // css-values-4 §10.5/§10.6：background-position 指定值 calc() 分量
        // canonical 串化（calc-background-position-003 语料六形驱动——同型
        // 合并 "calc(2px + 3px) calc(4px + 5px)" → "calc(5px) calc(9px)"、
        // % 先行 "calc(6px + 21%)" → "calc(21% + 6px)"、负项减号形
        // "calc(-8px + 23%)" → "calc(23% - 8px)"）。顶层 ≤2 分量逐个 math
        // 折叠（Length 槽）；关键字/纯百分数分量原文保留；无 math 分量或
        // ≥3 分量（<bg-position> 四值形）None 保留原文零漂移。
        // https://drafts.csswg.org/css-values-4/#calc-serialize
        "background-position" => canonicalize_background_position_specified(v),
        // top：css-anchor-1 anchor() 声明值 canonical 串化
        //（anchor-parse-valid 语料 top 槽 4F 钉面——`calc((anchor(…) +
        // anchor(…)) / 2)` → `calc(0.5 * (…))`、anchor 叶节点排序、fallback
        // 无单位数字补 px）。max-width 槽已上移上方 calc-size 尺寸槽臂
        //（anchor-size-parse-valid 2F 同经 `.or_else` 兜底，行为不变）。
        // right/bottom/left 无语料驱动不接入（left 既有 store 原文零漂移钉面）。
        // anchor() inset 声明布局期原文承载（apply 面 contains("anchor(") 臂）
        // 不受串形变化影响——calc 包裹形布局期一直 Auto 保底（anchor_pos 第一刀
        // bare 形）。非 math 函数值 parse 失败 None 保留原文零漂移。
        "top" => fold_math_specified(v, MathFoldKind::Length),
        // css-fonts-4 §font-weight-numeric / §font-width-prop：font-* 数值槽
        // math 形 canonical 折叠（font-weight-valid `calc(100 + 100)` →
        // `calc(200)`、font-width-valid `calc(100% + 100%)` → `calc(200%)`
        // 语料驱动；plain number/percentage/关键字形 parse 失败 None 保留
        // 原文零漂移）。font-width 为 font-stretch legacy alias（同槽同折）。
        "font-weight" => fold_math_specified(v, MathFoldKind::Number),
        "font-stretch" | "font-width" => fold_math_specified(v, MathFoldKind::Length),
        // css-fonts-5 §font-size-adjust-prop 指定值 canonical 串化：ex-height
        // 为初始 metric，串化剥离（`ex-height 0.5` → `0.5`/`ex-height
        // from-font` → `from-font`/`ex-height calc(0.5)` → `calc(0.5)`——
        // font-size-adjust-valid 语料钉面；裸 <number> 与 ex-height 前缀
        // 等价）；其余 metric 保持前缀 + basis math canonical 折叠
        //（`cap-height calc(0.5 + 1)` → `cap-height calc(1.5)`；sign 树形
        // 不折叠保留原文，乘法重排挂账）。metric 前缀空白剥除不进 calc
        // 内部切分；非 metric 两 token/单 token 形 None 保留原文零漂移。
        // https://drafts.csswg.org/css-fonts-5/#font-size-adjust-prop
        "font-size-adjust" => {
            let lv = v.to_ascii_lowercase();
            let (metric, rest) = lv.split_once(char::is_whitespace)?;
            if !matches!(
                metric,
                "ex-height" | "cap-height" | "ch-width" | "ic-width" | "ic-height"
            ) {
                return None;
            }
            let rest = rest.trim();
            let folded = if rest == "from-font" {
                rest.to_string()
            } else {
                fold_math_specified(rest, MathFoldKind::Number).unwrap_or_else(|| rest.to_string())
            };
            if metric == "ex-height" {
                Some(folded)
            } else {
                Some(format!("{metric} {folded}"))
            }
        }
        "transition-duration" | "transition-delay" | "animation-duration" | "animation-delay" => {
            fold_math_specified(v, MathFoldKind::Time)
        }
        // css-scroll-animations-1 §view-timelines-ranges：animation-range
        // start/end 侧指定值 canonical 串化（css-animations/parsing
        // animation-range-* 语料 valid 页驱动：`cover 0%` → `cover`
        // 侧别省略形、`0` → `0px` 裸数补全、calc percent-first
        // [`fold_math_specified`] 复用；`50% exit` 名后置文法形整拒在
        // [`crate::values::validate_decl_value` 写面门，fold 对非文法形
        // None 保留原文零漂移）。
        // https://drafts.csswg.org/scroll-animations-1/#view-timelines-ranges
        "animation-range-start" | "animation-range-end" => {
            let side = if prop == "animation-range-start" {
                super::parse_animation_range::AnimationRangeSide::Start
            } else {
                super::parse_animation_range::AnimationRangeSide::End
            };
            super::parse_animation_range::fold_animation_range_specified(v, side)
        }
        "timeline-trigger-active-range-start" => super::parse_animation_range::fold_trigger_range_specified(
            v,
            super::parse_animation_range::AnimationRangeSide::Start,
            true,
        ),
        "timeline-trigger-active-range-end" => super::parse_animation_range::fold_trigger_range_specified(
            v,
            super::parse_animation_range::AnimationRangeSide::End,
            true,
        ),
        "timeline-trigger-activation-range-start" => super::parse_animation_range::fold_trigger_range_specified(
            v,
            super::parse_animation_range::AnimationRangeSide::Start,
            false,
        ),
        "timeline-trigger-activation-range-end" => super::parse_animation_range::fold_trigger_range_specified(
            v,
            super::parse_animation_range::AnimationRangeSide::End,
            false,
        ),
        "timeline-trigger-name" => {
            super::parse_animation_trigger::parse_timeline_trigger_name_list(v).map(|items| items.join(", "))
        }
        "timeline-trigger-source" => {
            super::parse_animation_trigger::parse_timeline_trigger_source_list(v).map(|items| items.join(", "))
        }
        "trigger-scope" => super::parse_animation_trigger::parse_trigger_scope_list(v).map(|items| items.join(", ")),
        "animation-trigger" => {
            super::parse_animation_trigger::parse_animation_trigger_list(v).map(|items| items.join(", "))
        }
        "animation-timeline" => super::parse_scroll_timeline::fold_animation_timeline_specified(v),
        "scroll-timeline-name" | "view-timeline-name" => {
            super::parse_scroll_timeline::parse_timeline_name_list(v).map(|items| items.join(", "))
        }
        "scroll-timeline-axis" | "view-timeline-axis" => {
            super::parse_scroll_timeline::parse_timeline_axis_list(v).map(|items| items.join(", "))
        }
        "timeline-scope" => super::parse_scroll_timeline::parse_timeline_scope_list(v).map(|items| items.join(", ")),
        "view-timeline-inset" => super::parse_scroll_timeline::fold_view_timeline_inset_specified(v),
        // css-transitions-1 transition 族声明值 canonical（刀 U：timing 步进
        // 缺省省略 + step-* 关键字展开、property 关键字归一小写——css-transitions
        // parsing valid 语料钉面）；identity/invalid 形 None 保留原文零漂移。
        // https://drafts.csswg.org/css-transitions-1/#transition-timing-function-property
        "transition-timing-function" => super::serialize_transitions::canonicalize_timing_function_specified(v),
        "transition-property" => super::serialize_transitions::canonicalize_transition_property_specified(v),
        // 刀 COLS C 站（css-multicol-1/-2 §columns serialisation）：columns 简写
        // 指定值 canonical 串化——width 先 count 后（`2 10px` → `10px 2`）＋
        // auto 槽省略（`auto 3` → `3`；`auto auto` → `auto`）＋unitless zero
        // 归一（`0 1` → `0px 1`）＋height 段非 auto 才带（`10px 2 / auto` →
        // `10px 2`）。css-multicol/parsing columns-valid 语料钉面。非文法形
        // （css-wide 关键字、非法槽）None 保留原文零漂移。
        // https://drafts.csswg.org/css-multicol-2/#propdef-columns
        "columns" => super::parse_extended::columns_shorthand_slots(v).map(|(w, c, h)| {
            super::parse_extended::serialize_columns_canonical(w.as_deref(), c.as_deref(), h.as_deref())
        }),
        // left 槽 math 形 canonical 折叠（calc-nesting-002 left 槽语料驱动
        // ——嵌套 calc 展开、乘积分配 `calc(300px - 1 * (0% + 100px))` →
        // `calc(0% + 200px)`、% 排前；`<length-percentage>` 槽同 margin/
        // text-indent 口径）。sibling 树串化由 [`fold_math_specified`] 内
        // tree-counting 臂承接（`sibling-index( )` 空白归一行为不变）；
        // 非 math 函数值 parse 失败 None 保留原文零漂移。
        "left" => fold_math_specified(v, MathFoldKind::Length),
        // z-index：裸 sibling 函数形归一 + calc 包裹 sibling 树（单 opaque 叶
        // 解包 `calc(sibling-index())` → `sibling-index()` 语料钉面）；非
        // sibling 形不折叠（parse_z_index 通道原文往返）。
        "z-index" => {
            if let Some(canonical) = sibling_bare_fn(v) {
                return Some(canonical.to_string());
            }
            let expr = parse_math_function(v)?;
            if calc_expr_has_tree_counting(&expr) {
                fold_tree_counting_calc(&expr, MathFoldKind::Number, v)
            } else {
                None
            }
        }
        // counter-increment 指定值 canonical 串化：<integer> 位缺省补 1
        //（css-lists-3 canonical serialization——`chapter` → `chapter 1`、
        // `first -1 second third 99` → `first -1 second 1 third 99`，valid 语料
        // 驱动）；math 形整数位原文保留（`section calc(1)` 恒等）；非法形
        // None 保留原文（`a\ 8 9` 转义名超 top-level 分词文法面透传）。
        "counter-increment" => fold_counter_increment_specified(v),
        // css-images-4 §image-set-nota：image-set() 声明值内 calc(<resolution>)
        // 数学形 canonical 折叠（calc-infinity-nan-serialize-resolution 语料
        // 29 案驱动——`image-set(url("") calc(1x * NaN))` → `image-set(url("")
        // calc(NaN * 1dppx))`）；非 image-set 形 / 无 calc( 形 None 保留原文
        // 零漂移（gradient/url/none 等背景值不经本臂）。
        // g41：渐变声明值 canonical 串化前置（css-images-4
        // [§serializing-gradients](https://drafts.csswg.org/css-images-4/#serializing-gradients)：
        // 配置前置/`in <method>` 后置/缺省法冗余省略/xyz→xyz-d65 别名展开）——
        // 渐变面 None 时回落 image-set calc 折叠臂（g40），两臂互斥补全。
        "background-image" => super::serialize_gradient::canonicalize_background_image_specified(v)
            .or_else(|| fold_image_set_specified(v)),
        // css-shapes-2 基本形状四兄弟（shape()/path()/rect()/xywh()）声明值
        // canonical 串化（shape-function-valid `from 0 0` → `0px 0px`、尾空白
        // 剥除、arc 修饰 canonical 序语料钉面）：parse 失败 None 保留原文
        //（invalid 形仍拒）；inset/circle/ellipse/polygon 返 None 走既有
        // 原文通道零漂移。含物理绝对单位（pt/pc/cm/mm/in/Q）的值跳过
        // canonical——共享解析器 parse 期折 px（types.rs:3224 同族），声明级
        // canonical 无法保原单位形，回落原文通道（CSSOM specified 保形）。
        // https://drafts.csswg.org/css-shapes-2/#serializing-basic-shape
        // 刀 S 文本级 clip-path canonical 优先（geometry-box 剥除/裸 0 补 px/
        // 缺省半径省略/nonzero 省略/path 数据规范——css-masking parsing
        // clip-path-valid 语料钉面；文本层保原单位形无物理单位 skip 需求）；
        // identity/不可识别形 None 回落既有 AST 串化通道（含物理单位 guard
        // 保留——AST 往返折 px 面同前）。
        // https://drafts.fxtf.org/css-masking-1/#the-clip-path
        "clip-path" => {
            if let Some(c) = super::parse_basic_shape::canonicalize_clip_path_specified(v) {
                return Some(c);
            }
            if !super::parse_basic_shape::has_physical_length_unit(v) {
                return super::parse_extended_border::parse_clip_path(v)
                    .and_then(|c| super::parse_basic_shape::clip_path_value_to_css(&c));
            }
            // 物理单位 shape() 形：AST 往返折 px 丢单位不可用；parse 门裁形
            // 后走文本级缺省补刀（arc small/rotate 0/控制点缺省参考系丢省
            // ——shape-function-valid + clip-path-shape-parsing 语料钉面），
            // 拒收形与无丢弃形 None passthrough。
            // https://drafts.csswg.org/css-shapes-2/#shape-function
            if super::parse_extended_border::parse_clip_path(v).is_some() {
                return super::parse_basic_shape::canonicalize_shape_fn_text_physical(v);
            }
            None
        }
        // css-shapes-1 §shape-outside-property 声明值 canonical 串化（wptfyi-css
        // 刀 Q：circle/ellipse-002 位置补全 29F×2、-004 位置组 inline 143F×2、
        // inset-003 slash 折叠 52F 靶面）——文本级单源
        // canonicalize_shape_outside_specified（oracle specified 保原单位形，
        // 与 clip-path 臂的物理单位回落不同）；无法识别的合法形 None 保留
        // 原文零漂移，invalid 形由写面 gate 拒收。
        // https://drafts.csswg.org/css-shapes/#shape-outside-property
        "shape-outside" => super::parse_basic_shape::canonicalize_shape_outside_specified(v),
        // css-shapes-1 §shape-margin-property：无单位 0 canonical 补 px（语料
        // shape-margin-valid `0`→`0px` 驱动）；其余形（px/em/%）Chrome specified
        // 级原样保（20em/37.5% 语料零期望差），不接 math 折叠（无语料驱动面）。
        // https://drafts.csswg.org/css-shapes/#shape-margin-property
        "shape-margin" if v == "0" => Some("0px".to_string()),
        // css-shapes-1 §shape-image-threshold-property：`<percentage>` specified
        // canonical 折算 /100（语料 shape-image-threshold-valid 驱动：
        // `-100%`→`-1`、`50%`→`0.5`、`300%`→`3`）——spec「as specified」级不钳
        //（负数 `-7` 原样，钳制只发生在 computed 站）；number 形原样保（None
        // 透传）。f64 Display 最短形恰合语料整数期望（`-1`/`0.5`/`3`）。
        // https://drafts.csswg.org/css-shapes/#shape-image-threshold-property
        "shape-image-threshold" => v
            .strip_suffix('%')
            .and_then(|p| p.trim().parse::<f64>().ok())
            .filter(|n| n.is_finite())
            .map(|n| format!("{}", n / 100.0)),
        _ => None,
    }
}

/// image-set() 选项 calc 分辨率折叠（css-images-4 §image-set-nota）：纯
/// resolution 树 → dppx 基标量（css-values-4 §6.4 parse 期归一）；非纯树/
/// 含 sibling-index() 等不可静态折叠函数 → None（调用方保原文）。g45
/// image-set 刀与 [`fold_image_set_specified`] 共用同一折叠内件
///（[`parse_resolution_calc`] + 纯度门 + [`scalar_value`]）——NaN/Infinity
/// canonical 文本由调用方经 [`format_dimension_inner`] 发射，行为恒等。
/// 返回 `None` = 文法/型别 invalid；`Some(None)` = 合法但静态不可折叠（保形）；
/// `Some(Some(n))` = dppx 基折叠值。
pub(crate) fn fold_resolution_typed(inner: &str) -> Option<Option<f64>> {
    // 负字面维度跟二元算符（`calc(1x + -1x)`，image-set-parsing valid 钉）：
    // 共享 CalcParser 将 `+ -` 序解析为带裸 Number 叶杂树（纯度门 false）——
    // 仅本折叠层做符号归一重试（共享 parse 文法面不放宽，其他消费方零漂移）。
    let signed = inner.contains("+ -") || inner.contains("- -");
    let parsed = parse_resolution_calc(inner).filter(calc_expr_is_pure_resolution);
    let expr = match parsed {
        Some(e) => e,
        None if signed => {
            let norm = inner.replace("+ -", "- ").replace("- -", "+ ");
            parse_resolution_calc(&norm).filter(calc_expr_is_pure_resolution)?
        }
        None => return None,
    };
    // 纯度门三态分流：false = 型别 invalid（number-only/混型——调用方判
    // declaration invalid）；true 且 scalar None = 静态不可折叠合法树
    //（sibling-index()/sign(1em-10px)——调用方保形）。
    Some(scalar_value(&expr))
}

/// image-set() 声明值内数学形 canonical 折叠（css-images-4 §image-set-nota）。
///
/// 仅 `image-set(` 头形且含 `calc(` 时扫描：引号态机（含 `\` 转义）外定位
/// `calc(`（大小写不敏感），配平右括号取 span，经 [`parse_resolution_calc`] +
/// [`calc_expr_is_pure_resolution`] 门（裸 number/混型树整值 None 保原文，
/// fail-closed）+ [`scalar_value`] 求值 + [`dimension_suffix`] 树首维度叶
/// canonical 单位（纯 resolution 树恒 `dppx`，css-values-4 §6.4 parse 期
/// 归一）重拼 `calc(<折叠内文>)`。无变化返 None（原文保留）。嵌套内层
/// `calc(` 随外层 span 整体消费不重扫。
/// <https://drafts.csswg.org/css-images-4/#image-set-nota>
fn fold_image_set_specified(v: &str) -> Option<String> {
    let lower = v.to_ascii_lowercase();
    if !lower.starts_with("image-set(") || !lower.contains("calc(") {
        return None;
    }
    let bytes = v.as_bytes();
    let mut replacements: Vec<(usize, usize, String)> = Vec::new();
    let mut in_quote: Option<u8> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_quote {
            if b == b'\\' {
                i += 2; // 引号内转义：跳过下一字节。
                continue;
            }
            if b == q {
                in_quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            in_quote = Some(b);
            i += 1;
            continue;
        }
        if b < 0x80 && lower[i..].starts_with("calc(") {
            // 配平右括号取 span（引号内括号不计深——url("") 空串形已证）。
            let open = i + 4; // '(' 位置
            let mut depth = 1usize;
            let mut j = open + 1;
            let mut span_quote: Option<u8> = None;
            while j < bytes.len() && depth > 0 {
                let bj = bytes[j];
                if let Some(q) = span_quote {
                    if bj == b'\\' {
                        j += 2;
                        continue;
                    }
                    if bj == q {
                        span_quote = None;
                    }
                } else if bj == b'"' || bj == b'\'' {
                    span_quote = Some(bj);
                } else if bj == b'(' {
                    depth += 1;
                } else if bj == b')' {
                    depth -= 1;
                }
                j += 1;
            }
            if depth != 0 {
                return None; // 括号未闭合：整值保原文。
            }
            let inner = &v[open + 1..j - 1];
            let expr = parse_resolution_calc(inner)?;
            if !calc_expr_is_pure_resolution(&expr) {
                return None;
            }
            let suffix = dimension_suffix(&expr)?;
            let folded = format_dimension_inner(scalar_value(&expr)?, Some(suffix));
            replacements.push((i, j, format!("calc({folded})")));
            i = j; // span 整体消费（内层 calc( 不重扫）。
            continue;
        }
        i += 1;
    }
    if replacements.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(v.len());
    let mut last = 0usize;
    for (start, end, text) in replacements {
        out.push_str(&v[last..start]);
        out.push_str(&text);
        last = end;
    }
    out.push_str(&v[last..]);
    if out == v {
        return None; // 恒等（已 canonical 形）：原文保留。
    }
    Some(out)
}

/// counter-increment 指定值 canonical 串化：文法前置（[`parse_counter_list_grammar`]，
/// 非法形 None = 消费站保留原文），随后按 token 流重放补隐式整数位 1——math 形
/// 位与字面整数位原文保留、单空 join（`calc(10 + (5 * sign(2cqw - 10px)))` 内部
/// 空白保持）。`none` 单置恒等。
fn fold_counter_increment_specified(v: &str) -> Option<String> {
    if v.eq_ignore_ascii_case("none") {
        return Some("none".to_string());
    }
    parse_counter_list_grammar(v)?;
    let tokens = super::transform_helpers::split_top_level_whitespace_args(v)?;
    let mut out: Vec<&str> = Vec::new();
    let mut iter = tokens.iter().copied().peekable();
    while let Some(name) = iter.next() {
        out.push(name);
        match iter.peek().copied() {
            // 整数位：字面或 math 形原文保留；否则缺省位补 1。
            Some(t) if t.parse::<i64>().is_ok() || t.contains('(') => out.push(iter.next().unwrap()),
            _ => out.push("1"),
        }
    }
    Some(out.join(" "))
}

/// transform 列表 wrapper 折叠：rotate/rotatex/rotatey/rotatez/rotate3d 的角度
/// 实参、scale/scalex/scaley/scalez/scale3d 的 number 实参为数学函数时以
/// [`fold_math_specified`] 折叠替换，其余函数与原文大小写保留；无折叠发生返
/// `None`。skew 族未接线（FIXME：无驱动案，WPT serialize 页仅 rotate/scale 族）。
pub fn fold_transform_math_specified(value: &str) -> Option<String> {
    const ANGLE_FNS: [&str; 5] = ["rotate(", "rotatex(", "rotatey(", "rotatez(", "rotate3d("];
    // scale 族 number 槽（hypot-pow-sqrt-serialize `scale(pow(1,1))`、
    // signs-abs-serialize `scale(abs(1))` 案驱动）。
    const SCALE_FNS: [&str; 5] = ["scale(", "scalex(", "scaley(", "scalez(", "scale3d("];
    let lower = value.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut replacements: Vec<(usize, usize, String)> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        // 函数名 + '('；名前不得为 ident 字符（排除嵌套 ident 段误命中；
        // `scalex(`/`scaley(`/`scalez(`/`scale3d(` 起始不同，不命中 `scale(`）。
        let hit = ANGLE_FNS
            .iter()
            .map(|name| (*name, MathFoldKind::Angle))
            .chain(SCALE_FNS.iter().map(|name| (*name, MathFoldKind::Number)))
            .find(|(name, _)| {
                lower[i..].starts_with(name)
                    && (i == 0
                        || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'-' || bytes[i - 1] == b'_'))
            });
        let Some((name, kind)) = hit else {
            i += 1;
            continue;
        };
        let open = i + name.len();
        let mut depth = 1usize;
        let mut j = open;
        while j < bytes.len() && depth > 0 {
            match bytes[j] {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            j += 1;
        }
        if depth != 0 {
            // 括号不平衡——非法面整体保留原文。
            return None;
        }
        // rotate3d(x y z angle)/scale3d(x, y, z) 多实参形逐 token 折叠替换
        //（rotate3d 仅末 token 为角度；scale3d 三 number token 各自折叠）；
        // 其余单参形整体折叠。
        let span = &lower[open..j - 1];
        let folded = if name == "rotate3d(" {
            let trimmed = span.trim_end();
            let tok_rel = trimmed.rfind([' ', ',']).map(|p| p + 1).unwrap_or(0);
            let tok = trimmed[tok_rel..].trim_start();
            let tok_start = open + tok_rel + (trimmed[tok_rel..].len() - tok.len());
            fold_math_specified(tok.trim(), MathFoldKind::Angle).map(|f| (tok_start, j - 1, f))
        } else if name == "scale3d(" {
            fold_scale3d_tokens(&lower, open, j - 1, &mut replacements);
            i = j;
            continue;
        } else {
            fold_math_specified(span.trim(), kind).map(|f| (open, j - 1, f))
        };
        if let Some(f) = folded {
            replacements.push(f);
        }
        i = j;
    }
    if replacements.is_empty() {
        return None;
    }
    // 仅替换折叠跨度，原文其余部分（含大小写）逐字节保留。
    let mut out = String::with_capacity(value.len());
    let mut last = 0;
    for (start, end, text) in replacements {
        out.push_str(&value[last..start]);
        out.push_str(&text);
        last = end;
    }
    out.push_str(&value[last..]);
    Some(out)
}

/// scale3d(sx, sy, sz) 逗号分隔三 number 实参逐 token 折叠（常量数学函数各以
/// [`fold_math_specified`]（Number）替换，大小写保留）。切分括号感知——实参
/// 内嵌 math 函数（`pow(1,1)`）的逗号不分裂 token。任意折叠未发生不产条目。
fn fold_scale3d_tokens(lower: &str, open: usize, close: usize, replacements: &mut Vec<(usize, usize, String)>) {
    let span = &lower[open..close];
    let mut tok_start = open;
    let mut depth = 0usize;
    for (idx, ch) in span.bytes().enumerate() {
        match ch {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b',' if depth == 0 => {
                fold_scale3d_token(lower, tok_start, open + idx, replacements);
                tok_start = open + idx + 1;
            }
            _ => {}
        }
    }
    fold_scale3d_token(lower, tok_start, close, replacements);
}

/// 折叠单个 token 跨度 [start, end)（Number 槽）。
fn fold_scale3d_token(lower: &str, start: usize, end: usize, replacements: &mut Vec<(usize, usize, String)>) {
    let tok = lower[start..end].trim();
    if let Some(f) = fold_math_specified(tok, MathFoldKind::Number) {
        let s = start + (lower[start..end].len() - lower[start..end].trim_start().len());
        replacements.push((s, end, f));
    }
}

/// CSSOM serialize-a-number 口径：最多 6 位小数、去尾零、`-0` 归 `0`；
/// NaN/Infinity 字面（Blink `calc(sin(infinity))` → `calc(NaN)` 驱动）。
fn format_number_6dp(value: f64) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return if value > 0.0 {
            "infinity".into()
        } else {
            "-infinity".into()
        };
    }
    let mut s = format!("{:.6}", value);
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        s = "0".into();
    }
    s
}

/// [`format_number_6dp`] 对外口径（serialize_calc_size basis px 归一/积项
/// 数字因子 canonical 复用——serialize-a-number 单源）。
pub(crate) fn canonical_number_text(value: f64) -> String {
    format_number_6dp(value)
}

/// background-position 指定值 calc() 分量 canonical 串化单源
///（css-values-4 §10.5/§10.6）。
///
/// 顶层（括号深度 0）空格切分为 ≤2 分量逐个走 [`fold_math_specified`]
///（Length 槽）；math 折叠失败的分量（关键字/纯百分数/var 引用）原文保留，
/// 全值无 math 分量或 ≥3 分量（`<bg-position>` 四值形 `left 10px top 20px`）
/// 或括号不平衡返 None 保留原文零漂移。
pub(crate) fn canonicalize_background_position_specified(v: &str) -> Option<String> {
    let parts = super::transform_helpers::split_top_level_whitespace_args(v)?;
    if parts.is_empty() || parts.len() > 2 {
        return None;
    }
    let mut any_math = false;
    let mut out: Vec<String> = Vec::with_capacity(parts.len());
    for p in parts {
        match fold_math_specified(p, MathFoldKind::Length) {
            Some(folded) => {
                any_math = true;
                out.push(folded);
            }
            None => out.push(p.to_string()),
        }
    }
    if !any_math {
        return None;
    }
    Some(out.join(" "))
}

/// aspect-ratio 指定值 canonical 串化单源（css-sizing-4 §aspect-ratio）。
///
/// 文法 `[ auto || <ratio> ]`，`<ratio> = <number [0,∞]> [ / <number [0,∞]> ]`。
/// canonical：auto 前置（`||` 序自由归一）、分量 ` / ` 间隔、单数补 ` / 1`、
/// 数值 [`canonical_number_text`]（serialize-a-number 单源）；零分量退化比
/// 保分量形（`"0 / 9"`、`"0 auto"` → `"auto 0 / 1"`）。非文法形（负数/inf/nan
/// 裸 token/双 auto/残缺斜杠/多余 token）返 None 保留原文——调用方写面
/// validate oracle 拒收同文法。
pub(crate) fn canonicalize_aspect_ratio_specified(v: &str) -> Option<String> {
    // '/' 归一为独立 token 后按空白分段：`16/9`/`16 /9`/`16/ 9`/`16 / 9` 同序
    //（`/` 分量分隔两侧空白可选，css-values-4 §combine-ratio 文法）。
    let norm = v.replace('/', " / ");
    let mut has_auto = false;
    let mut has_slash = false;
    let mut w: Option<f64> = None;
    let mut h: Option<f64> = None;
    for tok in norm.split_ascii_whitespace() {
        if tok.eq_ignore_ascii_case("auto") {
            if has_auto {
                // `||` 组合各至多一：双 auto 拒。
                return None;
            }
            has_auto = true;
        } else if tok == "/" {
            if has_slash || w.is_none() || h.is_some() {
                // 斜杠前置（`/ 9`）、双斜杠、数字后置残缺形拒。
                return None;
            }
            has_slash = true;
        } else {
            let n: f64 = tok.parse().ok()?;
            if !n.is_finite() || n < 0.0 {
                // `<number [0,∞]>` 拒负；inf/nan 仅 math function 内合法
                //（css-values-4），裸 token 拒。
                return None;
            }
            if w.is_none() {
                w = Some(n);
            } else if has_slash && h.is_none() {
                h = Some(n);
            } else {
                // 多余数字 token（"16 9"、"1 / 2 3"）拒。
                return None;
            }
        }
    }
    if has_auto && w.is_none() {
        // 裸 `auto`（无 ratio）：canonical 恒 `auto`。
        return Some("auto".to_string());
    }
    let w = w?;
    // 斜杠后缺分子（"16 /"）拒；无斜杠单数补 h=1。
    let h = if has_slash { h? } else { 1.0 };
    let ratio = format!("{} / {}", canonical_number_text(w), canonical_number_text(h));
    Some(if has_auto { format!("auto {ratio}") } else { ratio })
}

/// 检测 asin/acos/atan（单参反三角）实参跨度内是否出现角度单位叶。
///
/// CSS Values 4 §10.5：asin/acos/atan 实参仅 `<number>`（结果才是 `<angle>`）。
/// CalcParser 把角度叶 parse 期 Number 化（`45deg` → 弧度 Number），型别信息
/// 丢失，须在字符串面拒绝——WPT acos-asin-atan-atan2-invalid
/// `rotate(atan(45deg ))` 驱动。`atan2(`/sin/cos/tan 实参容角度，不受此限。
pub(crate) fn inverse_trig_arg_has_angle_unit(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        // 函数名 + '('；名前不得为 ident 字符（排除 `xasin(` 类嵌套 ident 段；
        // `atan2(` 因 '(' 不紧随 'atan' 天然不命中）。
        let hit = ["asin(", "acos(", "atan("].iter().find(|name| {
            lower[i..].starts_with(*name)
                && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'-' || bytes[i - 1] == b'_'))
        });
        let Some(name) = hit else {
            i += 1;
            continue;
        };
        // 平衡括号取实参跨度；只查**直系顶层叶**（嵌套括号组屏蔽）——
        // `asin(sin(100grad))` 直系实参为函数 `sin(...)`，内层 sin 容角度（§10.5
        // trig 实参 <angle>|<number>，结果 <number> 喂 asin 合法），整段扫会误拒
        // （WPT acos-asin-atan-atan2-computed used 面 6 案驱动）。内层反三角由
        // 下方线性扫描继续深入逐个 gate——`acos(asin(1deg) + 2)` 内层直系叶
        // 照样命中拒绝。
        let open = i + name.len();
        let mut depth = 1usize;
        let mut j = open;
        while j < bytes.len() && depth > 0 {
            match bytes[j] {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            j += 1;
        }
        if depth != 0 {
            // 括号不平衡——上层 parse 整体拒绝，此处不误判放行。
            return false;
        }
        if direct_span_has_angle_unit(&lower[open..j - 1]) {
            return true;
        }
        // 不跳过整段：从函数名后继续扫，嵌套反三角 occurrence 各自 gate。
        i += name.len();
    }
    false
}

/// 直系顶层叶角度单位检测：屏蔽嵌套括号组后的平铺段逐段查
/// [`span_has_angle_unit`]——`asin(1deg + sin(1rad))` 平铺段 '1deg + sin' 命中；
/// `asin(sin(1deg))` 平铺段仅 'sin'（组内内容跳过，由外层线性扫描对内层
/// occurrence 重复 gate）。
fn direct_span_has_angle_unit(span: &str) -> bool {
    let bytes = span.as_bytes();
    let mut seg_start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            // 平铺段为组前文（组内内容由外层线性扫描对内层 occurrence gate）。
            if span_has_angle_unit(&span[seg_start..i]) {
                return true;
            }
            let mut depth = 1usize;
            i += 1;
            while i < bytes.len() && depth > 0 {
                match bytes[i] {
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    _ => {}
                }
                i += 1;
            }
            seg_start = i;
        } else {
            i += 1;
        }
    }
    span_has_angle_unit(&span[seg_start..])
}

/// 跨度内是否出现 `数字 + 角度单位` token：单位前须紧邻数字/点，后须非
/// ident 字符——`45deg`/`3.5grad`/`1turn` 命中；`gradius`/`45radix` 不误报。
pub fn span_has_angle_unit(span: &str) -> bool {
    const UNITS: [&str; 4] = ["deg", "grad", "rad", "turn"];
    let bytes = span.as_bytes();
    for unit in UNITS {
        let mut from = 0;
        while let Some(pos) = span[from..].find(unit) {
            let start = from + pos;
            let end = start + unit.len();
            let prev_is_num = start > 0 && (bytes[start - 1].is_ascii_digit() || bytes[start - 1] == b'.');
            let next_is_ident =
                end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'-' || bytes[end] == b'_');
            if prev_is_num && !next_is_ident {
                return true;
            }
            from = end;
        }
    }
    false
}

/// 跨度内 trig 实参**外**是否出现角度单位叶。
///
/// CSS Values 4 §10.5：sin/cos/tan 实参容 `<angle>`（产出 `<number>`）、
/// asin/acos/atan 实参仅 `<number>`、atan2 同型双实参——角度叶出现在 trig
/// 实参内不代表结果是 `<angle>`（`tan(45deg)` 产出 number，按度直读即错）。
/// 因此顶层判定须屏蔽 trig 调用实参跨度；非 trig 括号组照常扫入
///（`calc((45deg + 1))` 组内角度叶仍命中）。与 [`inverse_trig_arg_has_angle_unit`]
/// 同构：函数名前平铺段先行判定，命中即返回。跨 crate 消费：style-system
/// font-style oblique 槽数学形弧度→度 provenance（font-property-unit-cycles）。
pub fn span_has_top_level_angle_unit(span: &str) -> bool {
    // progress( 与三角同列屏蔽：产出恒 <number>（CSS Values 5 §progress），
    // 实参族一致性（含角度族）由 parse 期逐实参门自裁——嵌套 progress 实参
    //（progress-computed `progress(progress(1deg, 0deg, 1deg), ...)` 混族钉面）
    // 与外层实参家族扫描互不外泄。
    const TRIG: [&str; 8] = ["sin(", "cos(", "tan(", "asin(", "acos(", "atan(", "atan2(", "progress("];
    let lower = span.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut seg_start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        // 函数名 + '('；名前不得为 ident 字符（`xsin(` 不命中；`asin(`/`atan2(`
        // 起始字符不同，不命中 `sin(`/`tan(` 检测）。
        let hit = TRIG.iter().find(|name| {
            lower[i..].starts_with(*name)
                && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'-' || bytes[i - 1] == b'_'))
        });
        let Some(name) = hit else {
            i += 1;
            continue;
        };
        if span_has_angle_unit(&lower[seg_start..i]) {
            return true;
        }
        // 平衡括号取实参跨度整体屏蔽；不平衡时上层 parse 拒绝，此处不误判。
        let open = i + name.len();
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
            return false;
        }
        seg_start = j;
        i = j;
    }
    span_has_angle_unit(&lower[seg_start..])
}

/// 跨度内是否出现产出 `<number>` 的三角函数调用（sin/cos/tan）。
///
/// `<angle>` 槽型别门用：式子含 sin/cos/tan 而无 `<angle>` 产出 provenance
///（反三角/atan2 或 [`span_has_top_level_angle_unit`]）时按度直读违反槽型别
///——`rotate(tan(45deg ))` invalid 案驱动（WPT sin-cos-tan-invalid）。
pub(crate) fn span_has_number_result_trig(span: &str) -> bool {
    const NUMBER_TRIG: [&str; 3] = ["sin(", "cos(", "tan("];
    let lower = span.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    for name in NUMBER_TRIG {
        let mut from = 0;
        while let Some(pos) = lower[from..].find(name) {
            let start = from + pos;
            let prev_ok = start == 0
                || !(bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'-' || bytes[start - 1] == b'_');
            if prev_ok {
                return true;
            }
            from = start + name.len();
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_fold_sin_cos_tan_serialize_table() {
        // WPT sin-cos-tan-serialize.html 期望表（specified 层，type: number）。
        use MathFoldKind::Number;
        assert_eq!(fold_math_specified("cos(0)", Number).as_deref(), Some("calc(1)"));
        assert_eq!(fold_math_specified("sin(0)", Number).as_deref(), Some("calc(0)"));
        assert_eq!(fold_math_specified("tan(0)", Number).as_deref(), Some("calc(0)"));
        assert_eq!(fold_math_specified("calc(cos(0))", Number).as_deref(), Some("calc(1)"));
        assert_eq!(
            fold_math_specified("calc(sin(0) + 0.5)", Number).as_deref(),
            Some("calc(0.5)")
        );
        assert_eq!(
            fold_math_specified("calc(sin(0) + cos(0) + tan(0))", Number).as_deref(),
            Some("calc(1)")
        );
        assert_eq!(fold_math_specified("sin(30deg)", Number).as_deref(), Some("calc(0.5)"));
        assert_eq!(fold_math_specified("cos(60deg)", Number).as_deref(), Some("calc(0.5)"));
        assert_eq!(fold_math_specified("tan(45deg)", Number).as_deref(), Some("calc(1)"));
        assert_eq!(fold_math_specified("cos(180deg)", Number).as_deref(), Some("calc(-1)"));
        assert_eq!(fold_math_specified("sin(270deg)", Number).as_deref(), Some("calc(-1)"));
        assert_eq!(fold_math_specified("sin(-180deg)", Number).as_deref(), Some("calc(0)"));
        assert_eq!(
            fold_math_specified("calc(sin(infinity))", Number).as_deref(),
            Some("calc(NaN)")
        );
        assert_eq!(
            fold_math_specified("calc(cos(NaN))", Number).as_deref(),
            Some("calc(NaN)")
        );
    }

    #[test]
    fn angle_fold_acos_serialize_table() {
        // WPT acos-asin-atan-atan2-serialize.html 期望表（transform: rotate(...)）。
        use MathFoldKind::Angle;
        assert_eq!(fold_math_specified("acos(1)", Angle).as_deref(), Some("calc(0deg)"));
        assert_eq!(fold_math_specified("acos(-1)", Angle).as_deref(), Some("calc(180deg)"));
        assert_eq!(fold_math_specified("acos(0)", Angle).as_deref(), Some("calc(90deg)"));
        assert_eq!(fold_math_specified("acos(0.5)", Angle).as_deref(), Some("calc(60deg)"));
        assert_eq!(fold_math_specified("asin(0.5)", Angle).as_deref(), Some("calc(30deg)"));
        assert_eq!(fold_math_specified("asin(1)", Angle).as_deref(), Some("calc(90deg)"));
        assert_eq!(fold_math_specified("asin(-1)", Angle).as_deref(), Some("calc(-90deg)"));
        assert_eq!(fold_math_specified("atan(1)", Angle).as_deref(), Some("calc(45deg)"));
        assert_eq!(fold_math_specified("atan(0)", Angle).as_deref(), Some("calc(0deg)"));
        assert_eq!(
            fold_math_specified("atan(infinity)", Angle).as_deref(),
            Some("calc(90deg)")
        );
        assert_eq!(
            fold_math_specified("atan2(37.320508075, 10)", Angle).as_deref(),
            Some("calc(75deg)")
        );
        assert_eq!(
            fold_math_specified("atan2(infinity, infinity)", Angle).as_deref(),
            Some("calc(45deg)")
        );
        assert_eq!(
            fold_math_specified("atan2(-infinity, -infinity)", Angle).as_deref(),
            Some("calc(-135deg)")
        );
        // NaN 域外（§10.10 合法）：`calc(NaN * 1deg)`。
        assert_eq!(
            fold_math_specified("acos(1.5)", Angle).as_deref(),
            Some("calc(NaN * 1deg)")
        );
        assert_eq!(
            fold_math_specified("asin(-1.5)", Angle).as_deref(),
            Some("calc(NaN * 1deg)")
        );
        // pi 常量组合。
        assert_eq!(
            fold_math_specified("asin(pi - pi + 1)", Angle).as_deref(),
            Some("calc(90deg)")
        );
    }

    #[test]
    fn fold_rejects_non_math_and_type_mismatch() {
        use MathFoldKind::{Angle, Number};
        // 非数学函数原样保留（None）。
        assert_eq!(fold_math_specified("45deg", Number), None);
        assert_eq!(fold_math_specified("rotate(45deg)", Angle), None);
        assert_eq!(fold_math_specified("none", Number), None);
        // <length> 叶混入：型别不符拒折。
        assert_eq!(fold_math_specified("calc(1px + 2px)", Number), None);
        assert_eq!(fold_math_specified("asin(90px)", Angle), None);
        // <number> 位不容角度产出式（结果为 <angle>）。
        assert_eq!(fold_math_specified("acos(1)", Number), None);
        // 角度位 ±∞ canonical 发射（§10.10 无穷合法非 invalid——
        // calc-infinity-nan-serialize-angle ±∞ 行驱动，旧拒折口径已翻案）。
        assert_eq!(
            fold_math_specified("calc(infinity)", Angle).as_deref(),
            Some("calc(infinity * 1deg)")
        );
    }

    #[test]
    fn inverse_trig_angle_unit_gate_scopes() {
        assert!(inverse_trig_arg_has_angle_unit("atan(45deg )"));
        assert!(inverse_trig_arg_has_angle_unit("asin(30deg + 1rad)"));
        assert!(inverse_trig_arg_has_angle_unit("calc(acos(45deg))"));
        assert!(inverse_trig_arg_has_angle_unit("ACOS(1turn)"));
        // sin/cos/tan 与 atan2 实参容角度——不命中。
        assert!(!inverse_trig_arg_has_angle_unit("sin(30deg)"));
        assert!(!inverse_trig_arg_has_angle_unit("atan2(30deg, 1rad)"));
        assert!(!inverse_trig_arg_has_angle_unit("tan(1turn)"));
        // ident 边界不误报：gradius/45radix/嵌套 ident 段。
        assert!(!inverse_trig_arg_has_angle_unit("asin(gradius)"));
        assert!(!inverse_trig_arg_has_angle_unit("asin(45radix)"));
        // atan2( 不命中 atan( 名扫描。
        assert!(!inverse_trig_arg_has_angle_unit("atan2(1dag, 2deg)"));
        // 括号不平衡不误判。
        assert!(!inverse_trig_arg_has_angle_unit("asin(45deg"));
        // 嵌套非反三角内部角度不命中直系叶（WPT computed used 面 valid 形）。
        assert!(!inverse_trig_arg_has_angle_unit("asin(sin(100grad))"));
        assert!(!inverse_trig_arg_has_angle_unit("atan(tan(30deg + 0.261799rad))"));
        assert!(!inverse_trig_arg_has_angle_unit("asin(sin(0.25turn))"));
        // 嵌套反三角的直系叶照样命中（线性扫描深入逐个 gate）。
        assert!(inverse_trig_arg_has_angle_unit("acos(asin(1deg) + 2)"));
        assert!(inverse_trig_arg_has_angle_unit("asin(atan(45deg))"));
    }

    #[test]
    fn span_top_level_angle_unit_masks_trig_args() {
        // 顶层角度叶命中。
        assert!(span_has_top_level_angle_unit("calc(180deg)"));
        assert!(span_has_top_level_angle_unit("calc(45deg + sin(30deg))"));
        assert!(span_has_top_level_angle_unit("calc((45deg + 1))"));
        assert!(span_has_top_level_angle_unit("90grad"));
        assert!(span_has_top_level_angle_unit("CALC(180DEG)"));
        // trig 实参内角度叶屏蔽（§10.5 trig 实参容角度、产出 <number>）。
        assert!(!span_has_top_level_angle_unit("tan(45deg)"));
        assert!(!span_has_top_level_angle_unit("TAN(45DEG)"));
        assert!(!span_has_top_level_angle_unit("sin(cos(45deg))"));
        assert!(!span_has_top_level_angle_unit("calc(sin(30deg) + tan(45deg))"));
        assert!(!span_has_top_level_angle_unit("atan2(30deg, 1rad)"));
        // ident 边界：xsin( 非 trig 调用，内部照扫。
        assert!(span_has_top_level_angle_unit("xsin(45deg)"));
        // 括号不平衡不误判。
        assert!(!span_has_top_level_angle_unit("tan(45deg"));
    }

    #[test]
    fn span_number_result_trig_detection() {
        assert!(span_has_number_result_trig("tan(45deg )"));
        assert!(span_has_number_result_trig("calc(sin(0))"));
        assert!(span_has_number_result_trig("cos(0deg)"));
        // asin/acos/atan/atan2 产出 <angle>，非 number-result trig；
        // "asin(" 不命中 "sin(" 子串（ident 边界）。
        assert!(!span_has_number_result_trig("asin(0.5)"));
        assert!(!span_has_number_result_trig("acos(1)"));
        assert!(!span_has_number_result_trig("atan(1)"));
        assert!(!span_has_number_result_trig("atan2(1, 1)"));
        assert!(!span_has_number_result_trig("xsin(0)"));
    }

    #[test]
    fn format_number_6dp_rounding() {
        assert_eq!(format_number_6dp(1.0), "1");
        assert_eq!(format_number_6dp(0.5), "0.5");
        assert_eq!(format_number_6dp(0.49999999999999994), "0.5");
        assert_eq!(format_number_6dp(100.0), "100");
        assert_eq!(format_number_6dp(-0.0), "0");
        assert_eq!(format_number_6dp(-1.0), "-1");
        assert_eq!(format_number_6dp(f64::NAN), "NaN");
        assert_eq!(format_number_6dp(f64::INFINITY), "infinity");
        assert_eq!(format_number_6dp(f64::NEG_INFINITY), "-infinity");
    }

    #[test]
    fn fold_decl_dispatch_by_property() {
        // WPT serialize 页驱动形态：transform: rotate(...)、scale: cos(0)。
        assert_eq!(
            fold_decl_specified("transform", "rotate(acos(1))").as_deref(),
            Some("rotate(calc(0deg))")
        );
        // 平角度叶往返恒等（WPT serialize 页对期望值双侧同形断言关键——
        // parse 期 Number 化丢单位标记，含单位叶须按弧度→度还原）。
        assert_eq!(
            fold_decl_specified("transform", "rotate(calc(180deg))").as_deref(),
            Some("rotate(calc(180deg))")
        );
        assert_eq!(
            fold_decl_specified("transform", "rotate(calc(90deg))").as_deref(),
            Some("rotate(calc(90deg))")
        );
        assert_eq!(
            fold_decl_specified("rotate", "calc(180deg)").as_deref(),
            Some("calc(180deg)")
        );
        assert_eq!(fold_decl_specified("scale", "cos(0)").as_deref(), Some("calc(1)"));
        // css-fonts-5 §font-size-adjust-prop：初始 metric ex-height 串化剥离
        // + 其余 metric 前缀保持（font-size-adjust-valid 语料钉面）。
        assert_eq!(
            fold_decl_specified("font-size-adjust", "ex-height 0.5").as_deref(),
            Some("0.5")
        );
        assert_eq!(
            fold_decl_specified("font-size-adjust", "ex-height from-font").as_deref(),
            Some("from-font")
        );
        assert_eq!(
            fold_decl_specified("font-size-adjust", "ex-height calc(0.5)").as_deref(),
            Some("calc(0.5)")
        );
        assert_eq!(
            fold_decl_specified("font-size-adjust", "cap-height calc(0.5 + 1)").as_deref(),
            Some("cap-height calc(1.5)")
        );
        // sign 树形不折叠保留原文（乘法重排挂账）；单 token/未知 metric 形
        // None 保留原文零漂移。
        assert_eq!(
            fold_decl_specified("font-size-adjust", "cap-height calc(10 + (sign(20cqw - 10px) * 5))").as_deref(),
            Some("cap-height calc(10 + (sign(20cqw - 10px) * 5))")
        );
        assert_eq!(fold_decl_specified("font-size-adjust", "0.5"), None);
        assert_eq!(fold_decl_specified("font-size-adjust", "em 1.0"), None);
        assert_eq!(
            fold_decl_specified("rotate", "acos(-1)").as_deref(),
            Some("calc(180deg)")
        );
        // opacity 裸数学函数折叠（hypot-pow-sqrt-serialize `calc(pow(1,1) - 0.5)`
        // → `calc(0.5)` 驱动）；普通值/非数学原样。
        assert_eq!(
            fold_decl_specified("opacity", "calc(pow(1,1) - 0.5)").as_deref(),
            Some("calc(0.5)")
        );
        assert_eq!(fold_decl_specified("opacity", "abs(1)").as_deref(), Some("calc(1)"));
        assert_eq!(fold_decl_specified("opacity", "0.5"), None);
        assert_eq!(fold_decl_specified("opacity", "calc(1px + 2px)"), None);
        // 白名单外属性 / 非数学值 / 空值保留原文；width 已接线（g12 刀2
        // calc-infinity-nan-serialize-length 桶），纯 px 式折叠 canonical 形。
        assert_eq!(
            fold_decl_specified("width", "calc(1px + 2px)").as_deref(),
            Some("calc(3px)")
        );
        assert_eq!(fold_decl_specified("transform", "rotate(45deg) scale(2)"), None);
        assert_eq!(fold_decl_specified("scale", "2"), None);
        assert_eq!(fold_decl_specified("scale", ""), None);
    }

    #[test]
    fn fold_text_size_adjust_percentage_slot() {
        // css-size-adjust-1 §text-size-adjust <percentage> 槽（text-size-adjust-valid
        // 语料两腿）：同 % 加法 canonical 折叠；sibling 树形恒等保留；
        // plain 关键字/百分数 parse 失败 None 保留原文（已 P 形零漂移）。
        assert_eq!(
            fold_decl_specified("text-size-adjust", "calc(10% + 5%)").as_deref(),
            Some("calc(15%)")
        );
        assert_eq!(
            fold_decl_specified("text-size-adjust", "calc(10% * sibling-index())").as_deref(),
            Some("calc(10% * sibling-index())")
        );
        assert_eq!(fold_decl_specified("text-size-adjust", "200%"), None);
        assert_eq!(fold_decl_specified("text-size-adjust", "none"), None);
        assert_eq!(fold_decl_specified("text-size-adjust", "auto"), None);
    }

    #[test]
    fn fold_background_position_calc_components() {
        // css-values-4 §10.5/§10.6 background-position 指定值 calc() 分量
        // canonical 串化（calc-background-position-003 语料六形钉面）：
        // 同型合并 + % 先行 sort + 负项减号形。
        assert_eq!(
            fold_decl_specified("background-position", "calc(2px + 3px) calc(4px + 5px)").as_deref(),
            Some("calc(5px) calc(9px)")
        );
        assert_eq!(
            fold_decl_specified("background-position", "calc(18px - 7px) calc(19px - 7px)").as_deref(),
            Some("calc(11px) calc(12px)")
        );
        assert_eq!(
            fold_decl_specified("background-position", "calc(4 * 5px) calc(6px * 4)").as_deref(),
            Some("calc(20px) calc(24px)")
        );
        assert_eq!(
            fold_decl_specified("background-position", "calc(100px / 4) calc(119px / 7)").as_deref(),
            Some("calc(25px) calc(17px)")
        );
        assert_eq!(
            fold_decl_specified("background-position", "calc(6px + 21%) calc(7em + 22%)").as_deref(),
            Some("calc(21% + 6px) calc(22% + 7em)")
        );
        assert_eq!(
            fold_decl_specified("background-position", "calc(-8px + 23%) calc(-9em + 24%)").as_deref(),
            Some("calc(23% - 8px) calc(24% - 9em)")
        );
        // 单分量 math 同臂。
        assert_eq!(
            fold_decl_specified("background-position", "calc(2px + 3px)").as_deref(),
            Some("calc(5px)")
        );
        // 关键字分量原文保留、math 分量折叠混形。
        assert_eq!(
            fold_decl_specified("background-position", "left calc(2px + 3px)").as_deref(),
            Some("left calc(5px)")
        );
        // 零漂守卫：无 math 分量 None（原文回写）；≥3 分量（<bg-position>
        // 四值形）None；不平衡括号 None。
        assert_eq!(fold_decl_specified("background-position", "left top"), None);
        assert_eq!(fold_decl_specified("background-position", "50% 50%"), None);
        assert_eq!(fold_decl_specified("background-position", "var(--x)"), None);
        assert_eq!(fold_decl_specified("background-position", "left 10px top 20px"), None);
    }

    #[test]
    fn fold_counter_increment_canonical() {
        // counter-increment-valid 语料 canonical 串化：<integer> 位缺省补 1
        //（css-lists-3 canonical serialization）。
        assert_eq!(
            fold_decl_specified("counter-increment", "chapter").as_deref(),
            Some("chapter 1")
        );
        assert_eq!(
            fold_decl_specified("counter-increment", "first -1 second third 99").as_deref(),
            Some("first -1 second 1 third 99")
        );
        // math 形整数位原文保留（单空 join、内部空白保持）；none 单置恒等；
        // 字面整数位恒等。
        assert_eq!(
            fold_decl_specified("counter-increment", "section calc(1)").as_deref(),
            Some("section calc(1)")
        );
        assert_eq!(
            fold_decl_specified("counter-increment", "section calc(10 + (5 * sign(2cqw - 10px)))").as_deref(),
            Some("section calc(10 + (5 * sign(2cqw - 10px)))")
        );
        assert_eq!(
            fold_decl_specified("counter-increment", "none").as_deref(),
            Some("none")
        );
        assert_eq!(
            fold_decl_specified("counter-increment", "a 1 b 2 c 3 d 4 e 5").as_deref(),
            Some("a 1 b 2 c 3 d 4 e 5")
        );
        // 非法形 / 转义名（超 top-level 分词面）None = 保留原文。
        assert_eq!(fold_decl_specified("counter-increment", "none chapter"), None);
        assert_eq!(fold_decl_specified("counter-increment", "a\\ 8 9"), None);
    }

    #[test]
    fn fold_transform_wrapper_replacements() {
        // 混合列表：仅折叠 rotate 族跨度，其余原样（大小写保留）。
        assert_eq!(
            fold_transform_math_specified("rotate(acos(1)) scale(2)"),
            Some("rotate(calc(0deg)) scale(2)".into())
        );
        assert_eq!(
            fold_transform_math_specified("Rotate(ASIN(0.5))"),
            Some("Rotate(calc(30deg))".into())
        );
        assert_eq!(
            fold_transform_math_specified("rotate3d(1, 0, 0, acos(1))"),
            Some("rotate3d(1, 0, 0, calc(0deg))".into())
        );
        assert_eq!(
            fold_transform_math_specified("rotate(acos(1)) rotate(acos(0))"),
            Some("rotate(calc(0deg)) rotate(calc(90deg))".into())
        );
        // 无折叠点 / 括号不平衡 → None（保留原文）。
        assert_eq!(fold_transform_math_specified("scale(2) translateX(10px)"), None);
        assert_eq!(fold_transform_math_specified("rotate(acos(1)"), None);
    }

    #[test]
    fn none_clamp_rewrite_margin_serialize_table() {
        // clamp-length-serialize.html none 形（margin-top 槽，CSS Values 4
        // §comp-func none 实参 = 对应界不限）：clamp(none,A,B)≡min(A,B)、
        // clamp(A,B,none)≡max(A,B)、clamp(none,A,none)≡A（裸值兜底臂）。
        // 空白变体（`clamp(none , 30px, 33px)`）同刀（§comp-func 文法）。
        assert_eq!(
            fold_decl_specified("margin-top", "clamp(none , 30px, 33px)").as_deref(),
            Some("calc(30px)")
        );
        assert_eq!(
            fold_decl_specified("margin-top", "clamp(33px, 30px, none)").as_deref(),
            Some("calc(33px)")
        );
        assert_eq!(
            fold_decl_specified("margin-top", "clamp(none, 30px, none)").as_deref(),
            Some("calc(30px)")
        );
        // 嵌套 none 形内层先归约（clamp-partial-serialize.tentative 混合形）。
        assert_eq!(
            fold_decl_specified("margin-top", "clamp(1px, 2px, clamp(none, 4px, 5em))").as_deref(),
            Some("clamp(1px, 2px, min(4px, 5em))")
        );
        assert_eq!(
            fold_decl_specified("margin-top", "clamp(1px, 2px, clamp(3em, 4px, none))").as_deref(),
            Some("clamp(1px, 2px, max(3em, 4px))")
        );
        assert_eq!(
            fold_decl_specified("margin-top", "clamp(clamp(none, 2em, 3px), 4px, clamp(none, 6px, 7em))").as_deref(),
            Some("clamp(min(2em, 3px), 4px, min(6px, 7em))")
        );
        assert_eq!(
            fold_decl_specified(
                "margin-top",
                "clamp(clamp(none, 2em, none), 4px, clamp(none, 6em, none))"
            )
            .as_deref(),
            Some("clamp(2em, 4px, 6em)")
        );
        // none 首参/尾参单独形（clamp-partial 语料）。
        assert_eq!(
            fold_decl_specified("margin-top", "clamp(none, 2px, 3em)").as_deref(),
            Some("min(2px, 3em)")
        );
        assert_eq!(
            fold_decl_specified("margin-top", "clamp(1em, 2px, none)").as_deref(),
            Some("max(1em, 2px)")
        );
        // none 落 val 位：非法（重写器保原文 → parse 拒）。
        assert_eq!(fold_decl_specified("margin-top", "clamp(10px, none, 20px)"), None);
        assert_eq!(fold_decl_specified("margin-top", "clamp(none, none, none)"), None);
        assert_eq!(fold_decl_specified("z-index", "clamp(10, none, 20)"), None);
    }

    #[test]
    fn clamp_margin_serialize_table() {
        // clamp-length-serialize.html 静态/注释/大小写/负值形（margin-top 槽）。
        assert_eq!(
            fold_decl_specified("margin-top", "clamp(1px, 2px, 3px)").as_deref(),
            Some("calc(2px)")
        );
        assert_eq!(
            fold_decl_specified("margin-top", "clamp(10px, 35px, 30px)").as_deref(),
            Some("calc(30px)")
        );
        // 注释 = 空白（css-syntax-3 §4.4）：`clamp(10px, 35px /*foo*/, 30px)`。
        assert_eq!(
            fold_decl_specified("margin-top", "clamp(10px, 35px /*foo*/, 30px)").as_deref(),
            Some("calc(30px)")
        );
        // 大小写不敏感（单位/函数名）。
        assert_eq!(
            fold_decl_specified("margin-top", "clamp(1PX, 2px, 3px)").as_deref(),
            Some("calc(2px)")
        );
        // calc 包裹负值：标量塌缩臂（既有面）。
        assert_eq!(
            fold_decl_specified("margin-top", "calc(0px - clamp(10px, 20px, 30px))").as_deref(),
            Some("calc(-20px)")
        );
        assert_eq!(
            fold_decl_specified("margin-top", "calc(0px - clamp(30px, 100px, 20px))").as_deref(),
            Some("calc(-30px)")
        );
        // 布局依赖 clamp 节点保形：负首节点 bail → fold None → 原文回显
        //（语料 verbatim 期望经 raw 回显达成——§10.9 指定值语义序）。
        assert_eq!(
            fold_decl_specified("margin-top", "calc(0px - clamp(1px, 1em, 1vh))"),
            None
        );
        // 语法残形拒（clamp-length-invalid 恰集抽样）。
        assert_eq!(fold_decl_specified("margin-top", "clamp()"), None);
        assert_eq!(fold_decl_specified("margin-top", "clamp( )"), None);
        assert_eq!(fold_decl_specified("margin-top", "clamp(,)"), None);
        assert_eq!(fold_decl_specified("margin-top", "clamp(1px, )"), None);
        assert_eq!(fold_decl_specified("margin-top", "clamp(1px, 1px)"), None);
        assert_eq!(fold_decl_specified("margin-top", "clamp(1px, , 1px)"), None);
        assert_eq!(fold_decl_specified("margin-top", "clamp(1px, 1px, )"), None);
        assert_eq!(fold_decl_specified("margin-top", "clamp(1px, 1px, 1px, )"), None);
        assert_eq!(fold_decl_specified("margin-top", "clamp(1px 1px 1px)"), None);
        assert_eq!(fold_decl_specified("margin-top", "clamp(-none, 1px, 1px)"), None);
    }

    #[test]
    fn minmax_canonical_margin_serialize_table() {
        // minmax-percentage/length-percent/length-serialize 期望表（margin-left/
        // margin-top 槽；CSS Values 4 §10.6 sort——% 前置、维度单位 ASCII CI
        // 升序、同单位合并、-0 归一、多实参保序、单参 ≡ calc() 解包）。
        // text-indent 既有接线回归钉（g12 面）。
        assert_eq!(
            fold_decl_specified("text-indent", "calc(20% + 10px)").as_deref(),
            Some("calc(20% + 10px)")
        );
        // % 项化。
        assert_eq!(
            fold_decl_specified("margin-left", "min(1%)").as_deref(),
            Some("calc(1%)")
        );
        assert_eq!(
            fold_decl_specified("margin-left", "min(1% + 1px)").as_deref(),
            Some("calc(1% + 1px)")
        );
        assert_eq!(
            fold_decl_specified("margin-left", "min(1px + 1%)").as_deref(),
            Some("calc(1% + 1px)")
        );
        // 多实参保序、逐实参 canonical。
        assert_eq!(
            fold_decl_specified("margin-left", "min(10% + 30px, 5em + 5%)").as_deref(),
            Some("min(10% + 30px, 5% + 5em)")
        );
        assert_eq!(
            fold_decl_specified("margin-left", "min(20px, 10%)").as_deref(),
            Some("min(20px, 10%)")
        );
        assert_eq!(
            fold_decl_specified("margin-left", "min(3%, 2%, 1%)").as_deref(),
            Some("min(3%, 2%, 1%)")
        );
        assert_eq!(
            fold_decl_specified("margin-left", "min(1em, 21px)").as_deref(),
            Some("min(1em, 21px)")
        );
        assert_eq!(
            fold_decl_specified("margin-left", "min(1px, 1em)").as_deref(),
            Some("min(1px, 1em)")
        );
        // -0 归一（format_number_6dp）。
        assert_eq!(
            fold_decl_specified("margin-left", "min(-0%, 0%)").as_deref(),
            Some("min(0%, 0%)")
        );
        assert_eq!(
            fold_decl_specified("margin-left", "min(-1%, 1%)").as_deref(),
            Some("min(-1%, 1%)")
        );
        // 单参解包和内合并（§10.5 min(X) ≡ calc(X)）。
        assert_eq!(
            fold_decl_specified("margin-top", "calc(min(10% + 1px) + max(1em + 10%) + min(10% + 20px))").as_deref(),
            Some("calc(30% + 1em + 21px)")
        );
        assert_eq!(
            fold_decl_specified("margin-top", "calc(1em + max(10% + 20px) + 5% + min(1em + 10%) + 10px)").as_deref(),
            Some("calc(25% + 2em + 30px)")
        );
        // 可标量折叠 min 节点塌缩 + 不可折叠 max 节点保形殿后（§10.6 sort）。
        assert_eq!(
            fold_decl_specified("margin-top", "calc(min(1px, 1in) + max(100px + 1em, 10px + 1in) + 1px)").as_deref(),
            Some("calc(2px + max(1em + 100px, 106px))")
        );
        // 乘积项：number 系数前置、sum 语境括号化。
        assert_eq!(
            fold_decl_specified("margin-top", "calc(2 * (.2 * min(1em, 1px)) + 1px)").as_deref(),
            Some("calc(1px + (0.4 * min(1em, 1px)))")
        );
        // 和内乘积链 + 节点和排序（minmax-percentage-serialize 钉面）。
        assert_eq!(
            fold_decl_specified("margin-left", "max((min(10%, 30px) + 10px) * 2 + 10px, 5em + 5%)").as_deref(),
            Some("max(10px + (2 * (10px + min(10%, 30px))), 5% + 5em)")
        );
        // 复合形态（UnaryOp）保原文（canonical bail——零回归边界）。
        assert_eq!(fold_decl_specified("margin-left", "calc(abs(-1%) + 1px)"), None);
    }

    #[test]
    fn viewport_provenance_dimension_sort_table() {
        // calc-dimension-serialization-order.html 语料钉面（height 槽；CSS
        // Values 4 §sort-a-calculations-children：% 先于全部维度、维度按单位
        // ASCII CI 升序、sv*/lv*/dv*/vb/vi 单位 provenance 保留不塌缩不合并）。
        // 相邻对扫（语料全矩阵抽样）+ 全序反排重建。
        for (input, expected) in [
            ("calc(1ch + 3%)", "calc(3% + 1ch)"),
            ("calc(3% + 1ch)", "calc(3% + 1ch)"),
            ("calc(1cqh + 1cqb)", "calc(1cqb + 1cqh)"),
            ("calc(1cqw + 1cqi)", "calc(1cqi + 1cqw)"),
            ("calc(1dvh + 1dvb)", "calc(1dvb + 1dvh)"),
            ("calc(1dvw + 1dvi)", "calc(1dvi + 1dvw)"),
            ("calc(1svw + 1svb)", "calc(1svb + 1svw)"),
            ("calc(1vw + 1vi)", "calc(1vi + 1vw)"),
            ("calc(1vh + 1vb)", "calc(1vb + 1vh)"),
            // distinct 单位不合并、排序归一（svh ≠ lvh ≠ dvh；collapse 回归钉）。
            ("calc(1svh + 1lvh)", "calc(1lvh + 1svh)"),
            ("calc(1lvh + 1dvh)", "calc(1dvh + 1lvh)"),
            // 全序：语料 sortedTerms 反排 → canonical 序（43 维度 + %）。
            (
                "calc(1vw + 1vmin + 1vmax + 1vi + 1vh + 1vb + 1svw + 1svmin + 1svmax + 1svi + 1svh + 1svb \
                 + 1rlh + 1ric + 1rex + 1rem + 1rch + 1rcap + 1px + 1lvw + 1lvmin + 1lvmax + 1lvi + 1lvh + 1lvb \
                 + 1lh + 1ic + 1ex + 1em + 1dvw + 1dvmin + 1dvmax + 1dvi + 1dvh + 1dvb + 1cqw + 1cqmin + 1cqmax \
                 + 1cqi + 1cqh + 1cqb + 1ch + 1cap + 3%)",
                "calc(3% + 1cap + 1ch + 1cqb + 1cqh + 1cqi + 1cqmax + 1cqmin + 1cqw + 1dvb + 1dvh + 1dvi \
                 + 1dvmax + 1dvmin + 1dvw + 1em + 1ex + 1ic + 1lh + 1lvb + 1lvh + 1lvi + 1lvmax + 1lvmin + 1lvw \
                 + 1px + 1rcap + 1rch + 1rem + 1rex + 1ric + 1rlh + 1svb + 1svh + 1svi + 1svmax + 1svmin + 1svw \
                 + 1vb + 1vh + 1vi + 1vmax + 1vmin + 1vw)",
            ),
        ] {
            assert_eq!(
                fold_decl_specified("height", input).as_deref(),
                Some(expected),
                "{input}"
            );
        }
        // 非白名单槽零漂移（width 槽既有面）。
        assert_eq!(
            fold_decl_specified("width", "calc(1ch + 3%)").as_deref(),
            Some("calc(3% + 1ch)")
        );
    }

    #[test]
    fn round_mod_rem_opacity_serialize_table() {
        // round-mod-rem-serialize.html spec 腿（opacity 槽；§round-func）。
        assert_eq!(
            fold_decl_specified("opacity", "round(1.1,1)").as_deref(),
            Some("calc(1)")
        );
        assert_eq!(fold_decl_specified("opacity", "mod(1,1)").as_deref(), Some("calc(0)"));
        assert_eq!(fold_decl_specified("opacity", "rem(1,1)").as_deref(), Some("calc(0)"));
        // B=0 → NaN（§10.10 合法）。
        assert_eq!(
            fold_decl_specified("opacity", "calc(round(1,0))").as_deref(),
            Some("calc(NaN)")
        );
        // 非 math 值 / 混族保留原文（既有面）。
        assert_eq!(fold_decl_specified("opacity", "0.5"), None);
    }

    #[test]
    fn anchor_func_canonical_serialize_table() {
        // css-anchor-1 anchor()/anchor-size() 声明值 canonical 串化
        //（anchor-parse-valid / anchor-size-parse-valid 语料 12F 钉面）：
        // ① number 除数转乘系数形（§10.6 number-first，和差树因子括号化）；
        // ② anchor 叶节点项殿后排序（`anchor(…) + 10%` → `10% + anchor(…)`）；
        // ③ fallback 无单位数字补 px + calc 单参解包（`calc(anchor(…))` →
        // `anchor(…)`）。
        let table: [(&str, &str, Option<&str>); 15] = [
            (
                "top",
                "calc((anchor(--foo top) + anchor(--bar bottom)) / 2)",
                Some("calc(0.5 * (anchor(--foo top) + anchor(--bar bottom)))"),
            ),
            (
                "top",
                "calc(anchor(--foo left, 1px) + 10%)",
                Some("calc(10% + anchor(--foo left, 1px))"),
            ),
            // 裸 anchor 形不在 math 函数分派（parse None 保留原文）——fallback
            // 补 px 由写链兜底 canonicalize_anchor_functions（anchor.rs 测试钉）。
            ("top", "anchor(--foo left, 0)", None),
            ("top", "calc(anchor(--foo left, 0))", Some("anchor(--foo left, 0px)")),
            (
                "max-width",
                "calc((anchor-size(--foo width) + anchor-size(--bar height)) / 2)",
                Some("calc(0.5 * (anchor-size(--foo width) + anchor-size(--bar height)))"),
            ),
            (
                "margin-left",
                "calc(anchor-size(--foo width, 1px) + 10%)",
                Some("calc(10% + anchor-size(--foo width, 1px))"),
            ),
            ("width", "anchor-size(--foo width, 0)", None),
            (
                "width",
                "calc(anchor-size(--foo width, 0))",
                Some("anchor-size(--foo width, 0px)"),
            ),
            // 幂等（canonical 输出再折叠恒等——写链 fold → 序换位链式调用面）。
            (
                "top",
                "calc(0.5 * (anchor(--foo top) + anchor(--bar bottom)))",
                Some("calc(0.5 * (anchor(--foo top) + anchor(--bar bottom)))"),
            ),
            // 参数序换位经叶 parse 期 canonical（flip 形语料钉面）。
            ("top", "anchor(50% --foo)", None),
            // 既有普通 calc canonical 面零漂移（inset 槽新增白名单）。
            ("top", "calc(1px + 50%)", Some("calc(50% + 1px)")),
            ("top", "calc(50% + 1px)", Some("calc(50% + 1px)")),
            // 非 math 值 / 非 calc 保留原文。
            ("top", "10px", None),
            ("top", "auto", None),
            ("left", "anchor(bogus, 0)", None),
        ];
        for (prop, input, expected) in table {
            assert_eq!(fold_decl_specified(prop, input).as_deref(), expected, "{prop}: {input}");
        }
    }

    #[test]
    fn aspect_ratio_specified_canonical_table() {
        // css-sizing-4 §aspect-ratio 指定值 canonical 串化（css-sizing
        // aspect-ratio-valid 7F + aspect-ratio-computed 4F 语料钉面）：`||` 序
        // 自由归一 auto 前置、单数补 " / 1"、空白归一、退化比保分量形；非文法形
        // None 保留原文（写面 validate oracle 拒收同面）。
        let table = [
            // canonical 形零漂移（既有回显面恒等）。
            ("auto", Some("auto")),
            ("16 / 9", Some("16 / 9")),
            ("16.3 / 1", Some("16.3 / 1")),
            ("16.3 / 9.4", Some("16.3 / 9.4")),
            ("0 / 9", Some("0 / 9")),
            ("16 / 0", Some("16 / 0")),
            ("0 / 0", Some("0 / 0")),
            // canonical 归一（valid 页 7F 钉面）。
            ("16", Some("16 / 1")),
            ("1/1", Some("1 / 1")),
            ("16/9", Some("16 / 9")),
            ("16 /9", Some("16 / 9")),
            ("16/ 9", Some("16 / 9")),
            ("auto 16", Some("auto 16 / 1")),
            ("16 auto", Some("auto 16 / 1")),
            ("0 auto", Some("auto 0 / 1")),
            // 非文法形 None（echo 保留、validate oracle 拒收）。
            ("16 /", None),
            ("/ 9", None),
            ("16 9", None),
            ("auto auto", None),
            ("auto 16 auto", None),
            ("16 auto auto", None),
            ("-1 / 9", None),
            ("16 / -9", None),
            ("16px / 9px", None),
            ("1 / 2 3", None),
            ("16 /", None),
        ];
        for (input, expected) in table {
            assert_eq!(
                fold_decl_specified("aspect-ratio", input).as_deref(),
                expected,
                "{input}"
            );
        }
        // 邻槽零漂移（width 既有 math 臂不受 aspect-ratio 臂影响）。
        assert_eq!(fold_decl_specified("width", "16").as_deref(), None);
    }
}
