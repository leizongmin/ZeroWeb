//! transform-origin 声明文法单源解析＋指定值 canonical 串化——刀 K281
//!（wptfyi-css，2026-12-05）。
//!
//! css-transforms-1 §transform-origin-property 文法：
//! `[ left | center | right | <length-percentage> ] || [ top | center | bottom |
//! <length-percentage> ] || <length>?`。三消费面共享本单点：style-system 写面
//! [`crate::values::fold_decl_specified`] canonical 臂、apply 链槽位解析
//!（CSS.supports 经 apply oracle 同源裁决）与级联同一臂。
//!
//! 关键字槽位规则（WPT css-transforms/parsing/transform-origin-invalid 上游
//! 10 形 + valid 页 16 形驱动；与 [`parse_extended_visual`] background-position
//! 两值文法同族但无 3/4 值 edge-offset 形——transform-origin 文法无该形，
//! `bottom 10% right 20%` 拒）：
//! - 关键字与非关键字值配对时关键字必须落**自然槽**：水平关键字在前
//!   （`right 40%` 收 / `1px left` 拒）、垂直关键字在后（`30% top` 收 /
//!   `top 1px` 拒）；
//! - 关键字-关键字序自由（`top left`/`bottom right` 收），同轴对拒
//!   （`right left`/`top bottom`）；center 兼容两轴；
//! - z 位仅 `<length>`（`1px 2px 3%` / `1px 2px left` 拒；含 % 的 calc 树同拒
//!   ——transform-origin-z 长手臂数据）；
//! - 4 值 edge-offset 形拒（perspective-origin/`<position>` 专属）。
//!
//! 指定值 canonical 串化（Chrome 口径）：水平轴先行、缺省轴补 `center`、
//! z 缺省省略、关键字保形（`center left 6px` → `left center 6px`、`top` →
//! `center top`、`-4%` → `-4% center`）。
//! https://drafts.csswg.org/css-transforms-1/#transform-origin-property

use super::calc_mix::expr_has_percentage_leaf;
use super::types::LengthValue;
use super::{parse_extended_visual::split_top_level_whitespace, parse_length, parse_math_function};

/// transform-origin 解析产物：槽位值（关键字已归一 %——left→0%/center→50%/
/// right→100%/top→0%/bottom→100%，同 parse_origin_xy 口径）＋各分量 canonical
/// 文本（关键字保形、长度/百分比/calc 保原文——写面 fold 消费）。
pub struct TransformOriginSpec {
    /// 水平轴槽值。
    pub x: LengthValue,
    /// 垂直轴槽值。
    pub y: LengthValue,
    /// z 分量（`<length>`，文法无百分比）。
    pub z: Option<LengthValue>,
    /// 水平分量 canonical 文本。
    pub x_text: String,
    /// 垂直分量 canonical 文本（缺省补 `center`）。
    pub y_text: String,
    /// z 分量 canonical 文本（缺省 None 串化省略）。
    pub z_text: Option<String>,
}

/// 单分量分类：水平/垂直专属关键字、center（兼容两轴）、length-percentage 值。
enum TOComp {
    /// 水平专属关键字（canonical 文本，% 值）。
    Hx(&'static str, f64),
    /// 垂直专属关键字（canonical 文本，% 值）。
    Vy(&'static str, f64),
    /// center。
    Ctr,
    /// <length-percentage> 值（槽值，canonical 原文）。
    Lp(LengthValue, String),
}

fn keyword_component(s: &str) -> Option<TOComp> {
    match s {
        "left" => Some(TOComp::Hx("left", 0.0)),
        "right" => Some(TOComp::Hx("right", 100.0)),
        "top" => Some(TOComp::Vy("top", 0.0)),
        "bottom" => Some(TOComp::Vy("bottom", 100.0)),
        "center" => Some(TOComp::Ctr),
        _ => None,
    }
}

/// 值分量：<length-percentage>（排除 transform-origin 非法长度关键字——thin/
/// medium/thick/auto/min-content/max-content/fit-content，同 style-system
/// parse_origin_length_percentage 排除表）；calc/min/max 整函数经
/// [`parse_math_function`]（% 叶由 z 位门拒、x/y 位合法）。
fn value_component(s: &str) -> Option<(LengthValue, String)> {
    if matches!(
        s,
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return None;
    }
    if ["calc(", "min(", "max(", "clamp("].iter().any(|p| s.starts_with(p)) {
        let expr = parse_math_function(s)?;
        // x/y 位 % 与混维 calc 合法（绘制期按轴基解析）；仅挡解析失败形。
        return Some((LengthValue::Calc(Box::new(expr)), s.to_string()));
    }
    let lv = parse_length(s)?;
    match lv {
        LengthValue::Percentage(p) => Some((LengthValue::Percentage(p), s.to_string())),
        LengthValue::Px(_)
        | LengthValue::Em(_)
        | LengthValue::Rem(_)
        | LengthValue::Ex(_)
        | LengthValue::Ch(_)
        | LengthValue::Vw(_)
        | LengthValue::Vh(_)
        | LengthValue::Vmin(_)
        | LengthValue::Vmax(_) => Some((lv, s.to_string())),
        _ => None,
    }
}

fn component(s: &str) -> Option<TOComp> {
    if let Some(kw) = keyword_component(s) {
        return Some(kw);
    }
    value_component(s).map(|(v, t)| TOComp::Lp(v, t))
}

/// z 分量：仅 `<length>`（css-transforms-2 §transform-origin——z 无百分比位；
/// 裸 % 叶与含 % calc 树拒，`expr_has_percentage_leaf` 同 transform-origin-z
/// 长手臂数据）。关键字天然拒（parse_length 不收）。
fn z_component(s: &str) -> Option<(LengthValue, String)> {
    if matches!(
        s,
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return None;
    }
    if ["calc(", "min(", "max(", "clamp("].iter().any(|p| s.starts_with(p)) {
        let expr = parse_math_function(s)?;
        if expr_has_percentage_leaf(&expr) {
            return None;
        }
        return Some((LengthValue::Calc(Box::new(expr)), s.to_string()));
    }
    let lv = parse_length(s)?;
    match lv {
        LengthValue::Percentage(_) => None,
        _ => Some((lv, s.to_string())),
    }
}

/// 两分量（x/y 对）解析：返回 (x 值, x 文本, y 值, y 文本)。序自由关键字对
/// 交换归一水平先行；关键字-值配对按自然槽规则（模块头）。
fn origin_pair(a: TOComp, b: TOComp) -> Option<(LengthValue, String, LengthValue, String)> {
    let pct = |v: f64| LengthValue::Percentage(v);
    match (a, b) {
        // 关键字-关键字：序自由（水平先行归一），同轴对拒（无匹配臂）。
        (TOComp::Hx(t1, p1), TOComp::Vy(t2, p2)) | (TOComp::Vy(t2, p2), TOComp::Hx(t1, p1)) => {
            Some((pct(p1), t1.to_string(), pct(p2), t2.to_string()))
        }
        (TOComp::Hx(t1, p1), TOComp::Ctr) | (TOComp::Ctr, TOComp::Hx(t1, p1)) => {
            Some((pct(p1), t1.to_string(), pct(50.0), "center".to_string()))
        }
        (TOComp::Vy(t2, p2), TOComp::Ctr) | (TOComp::Ctr, TOComp::Vy(t2, p2)) => {
            Some((pct(50.0), "center".to_string(), pct(p2), t2.to_string()))
        }
        (TOComp::Ctr, TOComp::Ctr) => Some((pct(50.0), "center".to_string(), pct(50.0), "center".to_string())),
        // 关键字-值：水平关键字在前 / 垂直关键字在后；center 与值配对时值落
        // center 对侧轴（`center 50px` = x center/y 50px、`50px center` = x
        // 50px/y center——first=x second=y 同 <position> 槽位）。
        // `1px left`（值+水平）/`top 1px`（垂直+值）落不进任何臂 → None。
        (TOComp::Hx(t1, p1), TOComp::Lp(v2, s2)) => Some((pct(p1), t1.to_string(), v2, s2)),
        (TOComp::Ctr, TOComp::Lp(v2, s2)) => Some((pct(50.0), "center".to_string(), v2, s2)),
        (TOComp::Lp(v2, s2), TOComp::Ctr) => Some((v2, s2, pct(50.0), "center".to_string())),
        (TOComp::Lp(v1, s1), TOComp::Vy(t2, p2)) => Some((v1, s1, pct(p2), t2.to_string())),
        (TOComp::Lp(v1, s1), TOComp::Lp(v2, s2)) => Some((v1, s1, v2, s2)),
        _ => None,
    }
}

/// transform-origin 声明值解析单点（写面 validate / apply 槽位 / fold canonical
/// 三消费面共享）。1 值 = x 缺 y center；2 值 = x/y 对；3 值 = 对 + z `<length>`；
/// 4 值以上拒（edge-offset 形非本文法）。
pub fn parse_transform_origin(value: &str) -> Option<TransformOriginSpec> {
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    let toks = split_top_level_whitespace(v);
    let (x, x_text, y, y_text, z, z_text) = match toks.len() {
        1 => {
            let t = &toks[0];
            match component(t)? {
                TOComp::Hx(kw, p) => (
                    LengthValue::Percentage(p),
                    kw.to_string(),
                    LengthValue::Percentage(50.0),
                    "center".to_string(),
                    None,
                    None,
                ),
                TOComp::Vy(kw, p) => (
                    LengthValue::Percentage(50.0),
                    "center".to_string(),
                    LengthValue::Percentage(p),
                    kw.to_string(),
                    None,
                    None,
                ),
                TOComp::Ctr => (
                    LengthValue::Percentage(50.0),
                    "center".to_string(),
                    LengthValue::Percentage(50.0),
                    "center".to_string(),
                    None,
                    None,
                ),
                TOComp::Lp(val, txt) => (
                    val,
                    txt.clone(),
                    LengthValue::Percentage(50.0),
                    "center".to_string(),
                    None,
                    None,
                ),
            }
        }
        2 => {
            let a = component(&toks[0])?;
            let b = component(&toks[1])?;
            let (x, xt, y, yt) = origin_pair(a, b)?;
            (x, xt, y, yt, None, None)
        }
        3 => {
            let a = component(&toks[0])?;
            let b = component(&toks[1])?;
            let (x, xt, y, yt) = origin_pair(a, b)?;
            let (z, zt) = z_component(&toks[2])?;
            (x, xt, y, yt, Some(z), Some(zt))
        }
        _ => return None,
    };
    Some(TransformOriginSpec {
        x,
        y,
        z,
        x_text,
        y_text,
        z_text,
    })
}

/// 指定值 canonical 串化（写面 fold 臂消费）：水平轴先行 + 缺省轴补 center +
/// z 缺省省略 + 关键字保形。解析失败 None 保留原文（substitution 函数形
/// var()/attr() 天然 None——fold 消费方原样透传）。
pub fn canonicalize_transform_origin_specified(value: &str) -> Option<String> {
    let spec = parse_transform_origin(value)?;
    let mut out = format!("{} {}", spec.x_text, spec.y_text);
    if let Some(zt) = &spec.z_text {
        out.push(' ');
        out.push_str(zt);
    }
    Some(out)
}

#[cfg(test)]
mod k281_transform_origin_tests {
    use super::*;

    fn slots(v: &str) -> Option<(String, String, Option<String>)> {
        parse_transform_origin(v).map(|s| (fmt(&s.x), fmt(&s.y), s.z.as_ref().map(fmt)))
    }
    fn fmt(v: &LengthValue) -> String {
        match v {
            LengthValue::Percentage(p) => format!("{p}%"),
            LengthValue::Px(p) => format!("{p}px"),
            _ => "calc".to_string(),
        }
    }

    #[test]
    fn valid_forms_parse_with_keyword_normalization() {
        assert_eq!(slots("10%"), Some(("10%".into(), "50%".into(), None)));
        assert_eq!(slots("20px 30px"), Some(("20px".into(), "30px".into(), None)));
        assert_eq!(slots("left"), Some(("0%".into(), "50%".into(), None)));
        assert_eq!(slots("top"), Some(("50%".into(), "0%".into(), None)));
        assert_eq!(slots("center"), Some(("50%".into(), "50%".into(), None)));
        assert_eq!(slots("top left"), Some(("0%".into(), "0%".into(), None)));
        assert_eq!(slots("bottom right"), Some(("100%".into(), "100%".into(), None)));
        assert_eq!(slots("right 40%"), Some(("100%".into(), "40%".into(), None)));
        // center-值对：值落 center 对侧轴（`center 50px` = x center/y 50px——
        // computed 页 'center 50px' → "100px 50px" 锚）。
        assert_eq!(slots("center 50px"), Some(("50%".into(), "50px".into(), None)));
        assert_eq!(slots("50px center"), Some(("50px".into(), "50%".into(), None)));
        assert_eq!(
            slots("-1px bottom 5px"),
            Some(("-1px".into(), "100%".into(), Some("5px".into())))
        );
        assert_eq!(
            slots("left center 6px"),
            Some(("0%".into(), "50%".into(), Some("6px".into())))
        );
        assert_eq!(
            slots("-1px -2px -3px"),
            Some(("-1px".into(), "-2px".into(), Some("-3px".into())))
        );
    }

    #[test]
    fn invalid_forms_reject() {
        // 上游 invalid 页 10 形全表。
        for v in [
            "1px 2px 3%",             // z 百分比
            "1px 2px left",           // z 关键字
            "1px 2px 3px 4px",        // 4 值
            "1px left",               // 值+水平关键字（非自然槽）
            "top 1px",                // 垂直关键字+值（非自然槽）
            "right left",             // 同轴水平对
            "top bottom",             // 同轴垂直对
            "bottom 10% right 20%",   // edge-offset 形（非本文法）
            "right 30% top -60px",    // edge-offset 形
            "right 20px bottom 30px", // edge-offset 形
        ] {
            assert!(parse_transform_origin(v).is_none(), "{v} 应拒");
        }
    }

    #[test]
    fn z_percent_calc_rejected_but_pure_calc_ok() {
        assert!(slots("50% 50% calc(10px + 2em)").is_some(), "纯长度 calc z 收");
        assert!(slots("50% 50% calc(10% + 2px)").is_none(), "含 % calc z 拒");
        assert!(slots("50% 50% 3%").is_none(), "裸 % z 拒");
    }

    #[test]
    fn canonical_specified_serialization() {
        // valid 页 11 形 canonical 表（数组交集单一目标形）。
        let c = canonicalize_transform_origin_specified;
        assert_eq!(c("left").as_deref(), Some("left center"));
        assert_eq!(c("center").as_deref(), Some("center center"));
        assert_eq!(c("top").as_deref(), Some("center top"));
        assert_eq!(c("-1px").as_deref(), Some("-1px center"));
        assert_eq!(c("-4%").as_deref(), Some("-4% center"));
        assert_eq!(c("calc(2em + 3ex)").as_deref(), Some("calc(2em + 3ex) center"));
        assert_eq!(c("center left 6px").as_deref(), Some("left center 6px"));
        assert_eq!(c("top center").as_deref(), Some("center top"));
        assert_eq!(c("bottom right 7px").as_deref(), Some("right bottom 7px"));
        // 现役通过形恒等（fold 零漂移）。
        assert_eq!(c("left center").as_deref(), Some("left center"));
        assert_eq!(c("center top").as_deref(), Some("center top"));
        assert_eq!(c("right -4%").as_deref(), Some("right -4%"));
        assert_eq!(c("center 50px").as_deref(), Some("center 50px"));
        assert_eq!(c("-1px bottom 5px").as_deref(), Some("-1px bottom 5px"));
        assert_eq!(c("-1px -2px -3px").as_deref(), Some("-1px -2px -3px"));
        // substitution 形 None 保留原文。
        assert_eq!(c("var(--x)"), None);
    }
}
