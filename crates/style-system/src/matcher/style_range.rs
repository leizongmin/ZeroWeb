//! style() Range 数学比较求值（k164，css-conditional-5 `<style-test>` range 形
//! + css-values-4 §10.3 数学比较——自 [`crate::matcher`] 抽出独立模块，run-rules
//! §7 文件大小控制：matcher/mod.rs 已超 2000 行上限不再扩）。
//!
//! 操作数廉价子切片（`<mf-value>`）：字面量 dimension/number/percentage、
//! `--custom`（快照 raw 直读）、`var(--p)`/`var(--p, default)`（一层查表）、
//! `calc()`（var substitution 后求值）、`env(safe-area-inset-*)`（0px 缺省——
//! 无 viewport insets 模型）、`attr(name type(<syntax>)?, fallback?)`（k165，
//! 容器元素属性快照通道；math 通道 untyped 回退语义见 [`eval_attr_operand`]）。
//!
//! kind 可比性（WPT query-evaluation-style 判据实证归纳）：
//!   - 同 kind 标量比较（Length→px / Angle→deg / Time→ms / Resolution→dpi 换算）；
//!   - 零 `<number>` 仅与 `<length>` 跨类可比（`0 = 0px` true 而 `0 = 0deg`
//!     false；非零 number 与任何 dimension 不可比——`3px > 3`/`--number > 3px`
//!     均 false）；
//!   - Percentage 与 Length 不可比（无参考基准——`1px >= 1%` false）；
//!   - 不可比/不可解析 = 查询 invalid → false（规则不应用，规范行为）。
//!
//! <https://drafts.csswg.org/css-conditional-5/#container-rule>
//! <https://drafts.csswg.org/css-values-4/#math-comparison>

use std::collections::HashMap;
use std::sync::Arc;

/// 数学操作数值类别（css-values-4 math function 类型域——比较前统一换算标量）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MfKind {
    /// 无单位数。
    Number,
    /// 长度（标量域 px，相对单位按根 16px 字号换算）。
    Length,
    /// 百分比（无参考基准——仅同类可比）。
    Percentage,
    /// 角度（标量域 deg）。
    Angle,
    /// 时间（标量域 ms）。
    Time,
    /// 分辨率（标量域 dpi）。
    Resolution,
}

/// 字面量 dimension/number/percentage 解析（`3`/`3px`/`3%`/`3turn`/`3s`/`3dppx`）
/// ——(kind, 换算标量)。视口相对单位（vw/vh 系）与未知单位 = invalid（无
/// viewport 引用通道，页面语料无此形）。
pub(crate) fn parse_mf_literal(v: &str) -> Option<(MfKind, f64)> {
    let v = v.trim();
    let split = v.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '+' || c == '-'));
    let (num_part, unit) = match split {
        Some(i) => (&v[..i], &v[i..]),
        None => (v, ""),
    };
    let n: f64 = num_part.parse().ok()?;
    let (kind, scale) = match unit.to_ascii_lowercase().as_str() {
        "" => (MfKind::Number, 1.0),
        "%" => (MfKind::Percentage, 1.0),
        "px" => (MfKind::Length, 1.0),
        // 相对字号单位按根 16px 缺省（css-values-4；k153 eval_calc_with_default_
        // font 同口径）。
        "em" | "rem" => (MfKind::Length, 16.0),
        "ex" | "ch" => (MfKind::Length, 8.0),
        "in" => (MfKind::Length, 96.0),
        "cm" => (MfKind::Length, 96.0 / 2.54),
        "mm" => (MfKind::Length, 96.0 / 25.4),
        "q" => (MfKind::Length, 96.0 / 101.6),
        "pt" => (MfKind::Length, 96.0 / 72.0),
        "pc" => (MfKind::Length, 16.0),
        "deg" => (MfKind::Angle, 1.0),
        "grad" => (MfKind::Angle, 0.9),
        "turn" => (MfKind::Angle, 360.0),
        "rad" => (MfKind::Angle, 57.295_779_513_082_32),
        "s" => (MfKind::Time, 1000.0),
        "ms" => (MfKind::Time, 1.0),
        "dpi" => (MfKind::Resolution, 1.0),
        "dppx" | "x" => (MfKind::Resolution, 96.0),
        "dpcm" => (MfKind::Resolution, 2.54),
        _ => return None,
    };
    Some((kind, n * scale))
}

/// 剥 `fn(...)` 函数包裹（ASCII ci 前缀＋整体右括号校验——非函数形 None）。
fn strip_fn<'a>(t: &'a str, name: &str) -> Option<&'a str> {
    let prefix_len = name.len() + 1;
    if t.len() < prefix_len + 1 {
        return None;
    }
    if !t[..name.len()].eq_ignore_ascii_case(name) || t.as_bytes()[name.len()] != b'(' {
        return None;
    }
    // 剥 `name(` 前缀＋整体右括号（只剥尾括号会把前缀留进 inner——calc 误判
    // kind、env/var 查表 miss）。
    let inner = &t[prefix_len..];
    inner.strip_suffix(')')
}

/// calc() 内 `var(--p)` 一层 substitution（快照 raw 文本替换；查表 miss 无
/// default = None）。裸 `--p`（calc 操作数不认 custom property 名——
/// `calc(--x + 1)` 页判据 invalid）不替换、后续 parse 自然失败。
fn substitute_var_shallow(expr: &str, custom: Option<&HashMap<String, String>>) -> Option<String> {
    let bytes = expr.as_bytes();
    let lower = expr.to_ascii_lowercase();
    let mut out = String::with_capacity(expr.len());
    let mut i = 0;
    while i < bytes.len() {
        if lower[i..].starts_with("var(") {
            let open = i + 4;
            // 配对右括号（var() 内无嵌套括号形——廉价子切片）。
            let close = expr[open..].find(')')? + open;
            let inner = &expr[open..close];
            let (name, default) = match inner.find(',') {
                Some(c) => (&inner[..c], Some(inner[c + 1..].trim())),
                None => (inner, None),
            };
            match custom.and_then(|m| m.get(name.trim())) {
                Some(raw) => out.push_str(raw),
                None => {
                    let d = default?;
                    out.push_str(d);
                }
            }
            i = close + 1;
        } else {
            // 多字节 char 安全推进。
            let ch = expr[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    Some(out)
}

/// 数学操作数求值（`<mf-value>` 廉价子切片）——(kind, 标量)。
/// `attr()` 走容器元素属性快照通道（k165，[`eval_attr_operand`]）。
pub(crate) fn eval_style_range_operand(
    op: &str,
    custom: Option<&HashMap<String, String>>,
    attrs: Option<&HashMap<String, String>>,
) -> Option<(MfKind, f64)> {
    use zero_css_parser::values::{eval_calc_with_default_font, parse_calc, parse_math_function};
    let t = op.trim();
    if t.starts_with("--") {
        let raw = custom.and_then(|m| m.get(t))?;
        return parse_mf_literal(raw);
    }
    if let Some(inner) = strip_fn(t, "var") {
        let (name, default) = match inner.find(',') {
            Some(c) => (&inner[..c], Some(inner[c + 1..].trim())),
            None => (inner, None),
        };
        let raw = custom.and_then(|m| m.get(name.trim()));
        return match raw {
            Some(raw) => parse_mf_literal(raw),
            None => default.and_then(parse_mf_literal),
        };
    }
    if let Some(inner) = strip_fn(t, "calc") {
        let substituted = substitute_var_shallow(inner, custom)?;
        let expr = parse_calc(&format!("calc({substituted})"))
            .or_else(|| parse_math_function(&format!("calc({substituted})")))?;
        let v = eval_calc_with_default_font(&expr)?;
        // kind 判定：substitution 后含 ASCII 字母（长度单位 token）→ Length，
        // 纯数字算式 → Number（页面判据 `5 >= calc(3 + 1)` number／
        // `--x >= calc(3px + 3px)` length 双形）。
        let has_unit = substituted.bytes().any(|b| b.is_ascii_alphabetic());
        return Some((if has_unit { MfKind::Length } else { MfKind::Number }, v));
    }
    if let Some(inner) = strip_fn(t, "env") {
        // safe-area insets 0px 缺省（无 viewport insets 模型；页判据双键
        // `0px <= env(top)` true / `0px > env(bottom)` false 即零假设）。
        if matches!(
            inner.trim().to_ascii_lowercase().as_str(),
            "safe-area-inset-top" | "safe-area-inset-bottom" | "safe-area-inset-left" | "safe-area-inset-right"
        ) {
            return Some((MfKind::Length, 0.0));
        }
        return None;
    }
    if let Some(inner) = strip_fn(t, "attr") {
        return eval_attr_operand(inner, attrs);
    }
    parse_mf_literal(t)
}

/// 顶层逗号切分（引号/括号感知）——`(head, Some(fallback))`；无逗号
/// `(inner, None)`。`attr(x, "a,b")` 引号内逗号、`type(<length>)` 括号内
/// 字符不切分。
fn split_attr_fallback(inner: &str) -> (&str, Option<&str>) {
    let bytes = inner.as_bytes();
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;
    for (i, &b) in bytes.iter().enumerate() {
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => match b {
                b'"' | b'\'' => quote = Some(b),
                b'(' => depth += 1,
                b')' => depth = depth.saturating_sub(1),
                b',' if depth == 0 => return (&inner[..i], Some(&inner[i + 1..])),
                _ => {}
            },
        }
    }
    (inner, None)
}

/// `type(<syntax>)` 选择子解析——六类 math 可比型别（无逗号嵌套形，廉价
/// 子切片）。`<string>` 等非 math 型别与单位词形 = None（invalid 保形；
/// 单位形 `attr(name px)` 挂 FIXME(k165+)：页判据无此形）。
fn parse_attr_type(tok: &str) -> Option<MfKind> {
    let t = tok.trim();
    let inner = t.strip_prefix("type(")?.strip_suffix(')')?.trim();
    let inner = inner.strip_prefix('<')?.strip_suffix('>')?;
    match inner.to_ascii_lowercase().as_str() {
        "length" => Some(MfKind::Length),
        "number" => Some(MfKind::Number),
        "percentage" => Some(MfKind::Percentage),
        "angle" => Some(MfKind::Angle),
        "time" => Some(MfKind::Time),
        "resolution" => Some(MfKind::Resolution),
        _ => None,
    }
}

/// attr() 操作数（k165，style-test range math 通道）——css-values-4 §10.3
/// math 形 `attr(name type(<syntax>)?, fallback?)`，读取自容器元素属性快照。
/// 语义与属性值 attr() 通道（css-parser values/attr.rs eval_attr_call）在
/// math 语境分叉：typed 形 attr 值与回退都按目标型别解析（kind 不符 =
/// invalid）；untyped 形**有属性** = string 查询 invalid → false，无属性带
/// token 回退 = 按回退自身字面量型别解析（判据页 `attr(xyzzy type(<length>))`
/// true／`attr(plugh, 5px)` true／`attr(xyzzy)` false／`attr(plugh, "5px")`
/// false）。
/// <https://drafts.csswg.org/css-values-4/#math-function-attr>
fn eval_attr_operand(inner: &str, attrs: Option<&HashMap<String, String>>) -> Option<(MfKind, f64)> {
    let (head, fallback) = split_attr_fallback(inner);
    let mut parts = head.split_ascii_whitespace();
    let name = parts.next()?.to_ascii_lowercase();
    let target = parts.next().and_then(parse_attr_type);
    let raw = attrs.and_then(|m| m.get(&name));
    match target {
        // typed 形：attr 值/回退都按目标型别解析（kind 不符 = invalid）。
        Some(target) => {
            let v = match raw {
                Some(raw) => parse_mf_literal(raw)?,
                None => parse_mf_literal(fallback?.trim())?,
            };
            (v.0 == target).then_some(v)
        }
        // untyped 形：有属性 = string → invalid；无属性 → 回退按自身型别。
        None => match raw {
            Some(_) => None,
            None => parse_mf_literal(fallback?.trim()),
        },
    }
}

/// kind 可比性门（见模块注）。
fn mf_comparable(a: (MfKind, f64), b: (MfKind, f64)) -> bool {
    if a.0 == b.0 {
        return true;
    }
    let zero_num = |v: &(MfKind, f64)| v.0 == MfKind::Number && v.1 == 0.0;
    (zero_num(&a) && b.0 == MfKind::Length) || (zero_num(&b) && a.0 == MfKind::Length)
}

/// 单 op 比较（op 原文 `<`/`>`/`<=`/`>=`/`=`；不可比 = false）。
fn mf_compare(a: (MfKind, f64), op: &str, b: (MfKind, f64)) -> bool {
    if !mf_comparable(a, b) {
        return false;
    }
    let (x, y) = (a.1, b.1);
    match op {
        "<" => x < y,
        ">" => x > y,
        "<=" => x <= y,
        ">=" => x >= y,
        "=" => x == y,
        _ => false,
    }
}

/// style() Range 条件求值入口（css-values-4 链形源序两两比较 AND——右操作数
/// 滚为下一段左操作数：`(left op1 r1) and (r1 op2 r2)`）。操作数 invalid /
/// 不可比 = false（查询不应用，规范行为；`not` 由调用方取反）。
pub(crate) fn eval_style_range_chain(
    left: &str,
    ops: &[String],
    rights: &[String],
    custom: Option<&Arc<HashMap<String, String>>>,
    attrs: Option<&Arc<HashMap<String, String>>>,
) -> bool {
    let mut lhs = match eval_style_range_operand(left, custom.map(|m| m.as_ref()), attrs.map(|m| m.as_ref())) {
        Some(v) => v,
        None => return false,
    };
    for (op, r) in ops.iter().zip(rights.iter()) {
        let rhs = match eval_style_range_operand(r, custom.map(|m| m.as_ref()), attrs.map(|m| m.as_ref())) {
            Some(v) => v,
            None => return false,
        };
        if !mf_compare(lhs, op, rhs) {
            return false;
        }
        lhs = rhs;
    }
    true
}
