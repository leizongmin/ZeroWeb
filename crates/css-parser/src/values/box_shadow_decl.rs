//! box-shadow 写面 specified 值严格解析＋canonical 串化（wptfyi-css k38420
//! css-backgrounds F-B/F-C 计分面）。
//!
//! 消费方 grammar 收紧单源：[`parse_box_shadow_list`]（parse_transform）为
//! supports/computed 应用通道的宽松版——长度跑邻接不查、色/inset 先到先得、
//! 负 calc blur 拒。本模块按 css-backgrounds-3 §7.1 消费方文法收紧：
//!
//! `<box-shadow> = none | <shadow>#`，`<shadow> = <color>? && <length>{2,4} && inset?`
//!
//! - 长度 token 单一连续 run（2..=4 个，色/inset 不得劈开——`&&` 组合子中
//!   `<length>{2,4}` 为单项；判官形 `-4px 4px red 0` 拒）。
//! - 色/inset 各至多一次，可在 run 前/后（`inset 1px 2px red` 合法）。
//! - % 全拒：裸 `%` 长度与 math 函数内 `%` 分量（offsets/blur/spread 均为
//!   `<length>` 非 `<length-percentage>`；判官形 `1% 2%`/`1px calc(2px + 2%)`）。
//! - blur（第三长度）裸负值拒；math 函数形豁免 parse 期负值检查
//!   （css-values-4 §calc-range：range-checking 属 computed 期；valid 判官形
//!   `1px 1px calc(-1px)`）。
//! - 关键字长度拒（复用 [`shadow_length_is_valid`] 黑名单臂：auto/thin/
//!   medium/thick/min-content/max-content/fit-content）＋裸非零数拒
//!   （parse_length unitless 臂仅收 0）。
//!
//! canonical（cssom-1 指定值串化，判官页 box-shadow-valid 期望形）：色首、
//! 长度 run 中置（裸 `0` → `0px`，math 形逐字回显不折叠）、`inset` 尾；
//! 多影顶层逗号分段 `", "` join。色 token 原文透传（T48 归一管线先行——
//! hex/legacy 函数已归一，命名色保形）。
//!
//! 零渲染路径接入：仅 CSSOM 写面（engine dom_bindings `box_shadow_cssom` 臂）
//! 消费；render/computed 通道仍走 [`parse_box_shadow_list`] 零扰动。
//!
//! https://drafts.csswg.org/css-backgrounds-3/#box-shadow

use super::color::parse_color_with_scheme;
use super::parse_rule_color::split_top_level_commas;
use super::parse_transform::{shadow_length_is_valid, split_paren_aware_tokens};
use super::types::{LengthValue, parse_length, parse_math_function};

/// 单个长度 token 的指定值形态——[`ShadowLenTok::Plain`] 带解析产物（blur
/// 负值门复用），[`ShadowLenTok::Math`] 仅存原文（逐字回显，parse 期不求值
/// 不折叠——判官形 `calc(1em - 2px)` 原样）。
enum ShadowLenTok {
    Plain(LengthValue, String),
    Math(String),
}

/// 严格长度 token 分类：% 全拒（裸与 math 内分量同拒——shadow 值无字符串
/// token，盲查无歧义）；math 形（calc/min/max/clamp 前缀）经
/// [`parse_math_function`] 文法门后原文回显（负值不查：blur 负 calc 合法）；
/// 其余 [`parse_length`]＋[`shadow_length_is_valid`] 黑名单/finite 门
///（allow_negative=true——负值合法性按槽位另查）。
fn strict_shadow_length(raw: &str) -> Option<ShadowLenTok> {
    let t = raw.trim();
    if t.contains('%') {
        return None;
    }
    if ["calc(", "min(", "max(", "clamp("].iter().any(|p| t.starts_with(p)) {
        return parse_math_function(t).map(|_| ShadowLenTok::Math(t.to_string()));
    }
    let lv = parse_length(t)?;
    if !shadow_length_is_valid(t, &lv, true) {
        return None;
    }
    Some(ShadowLenTok::Plain(lv, t.to_string()))
}

/// 逐段严格解析＋canonical 串化（`<shadow>` 单段）。文法违例 → None。
/// 文法：长度 token 单一连续 run 2..=4；色/inset 各至多一次，位于 run 前/后。
fn canonical_shadow_segment(segment: &str, dark: bool) -> Option<String> {
    let tokens = split_paren_aware_tokens(segment);
    if tokens.is_empty() {
        return None;
    }
    let mut color: Option<String> = None;
    let mut inset = false;
    let mut run: Vec<ShadowLenTok> = Vec::new();
    // 长度 run 终结旗：run 非空后再遇色/inset 关闭之，此后长度 = 劈裂违例。
    let mut run_closed = false;
    for tok in &tokens {
        if tok.eq_ignore_ascii_case("inset") {
            if inset {
                return None;
            }
            if !run.is_empty() {
                run_closed = true;
            }
            inset = true;
            continue;
        }
        if parse_color_with_scheme(tok, dark).is_some() {
            if color.is_some() {
                return None;
            }
            if !run.is_empty() {
                run_closed = true;
            }
            color = Some(tok.trim().to_string());
            continue;
        }
        if run_closed {
            return None;
        }
        run.push(strict_shadow_length(tok)?);
    }
    if !(2..=4).contains(&run.len()) {
        return None;
    }
    // blur（第三长度）裸负值拒（css-backgrounds-3 §7.1 非负约束）；math 形
    // 豁免（见模块 doc）。Plain 臂复用 [`shadow_length_is_valid`] 非负检查
    //（allow_negative=false——黑名单已在分类期拒，此处只看数值符号）。
    if let Some(ShadowLenTok::Plain(lv, raw)) = run.get(2)
        && !shadow_length_is_valid(raw, lv, false)
    {
        return None;
    }
    let mut parts: Vec<String> = Vec::with_capacity(run.len() + 2);
    if let Some(c) = color {
        parts.push(c);
    }
    for tok in &run {
        match tok {
            ShadowLenTok::Math(raw) => parts.push(raw.clone()),
            ShadowLenTok::Plain(_, raw) => {
                // 裸零归一 `0` → `0px`（判官形 `-4px 4px 0 green` →
                // `green -4px 4px 0px`）；其余保形（round-trip 不动点）。
                if raw == "0" {
                    parts.push("0px".to_string());
                } else {
                    parts.push(raw.clone());
                }
            }
        }
    }
    if inset {
        parts.push("inset".to_string());
    }
    Some(parts.join(" "))
}

/// box-shadow 指定值严格解析＋canonical 串化（CSSOM 写面单源）。
///
/// `none` 全值 → `Some("none")`（R4137：`none` 只能作为完整值，段级混排
/// 整拒——同 [`parse_box_shadow_list`] 口径）；任一段文法违例 → None。
/// `dark` 仅影响系统色接受判定（token 原文透传不依赖解析产物），写面无
/// 元素上下文恒传 false。
pub fn box_shadow_specified_canonical(value: &str, dark: bool) -> Option<String> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("none") {
        return Some("none".to_string());
    }
    let parts = split_top_level_commas(v)?;
    if parts.is_empty() {
        return None;
    }
    let mut out: Vec<String> = Vec::with_capacity(parts.len());
    for p in &parts {
        // 空段拒（`a,,b`/尾逗号——parse_rule_color 切分不过滤空段，判官语义
        // 同 parse_transform::split_top_level_commas 的空段即拒）。
        if p.is_empty() {
            return None;
        }
        if p.eq_ignore_ascii_case("none") {
            return None;
        }
        out.push(canonical_shadow_segment(p, dark)?);
    }
    Some(out.join(", "))
}

#[cfg(test)]
mod tests {
    use super::box_shadow_specified_canonical as canon;

    /// 判官页 box-shadow-valid.html 全 38 期望形逐字对照
    ///（tests/wpt-runner/wpt-data/css/css-backgrounds/parsing/）。
    const VALID: [(&str, &str); 38] = [
        ("none", "none"),
        ("1px 2px", "1px 2px"),
        ("red 1px 2px 3px -4px inset", "red 1px 2px 3px -4px inset"),
        ("inset 1px 2px red", "red 1px 2px inset"),
        ("1px -2px inset, red -3px 4px", "1px -2px inset, red -3px 4px"),
        ("inset 1px -2px, -3px 4px red", "1px -2px inset, red -3px 4px"),
        ("4px 4px green", "green 4px 4px"),
        ("green -4px 4px", "green -4px 4px"),
        ("-4px 4px 0 green", "green -4px 4px 0px"),
        ("green -4px 4px 0", "green -4px 4px 0px"),
        ("-4px 4px 0 0 green", "green -4px 4px 0px 0px"),
        ("green -4px 4px 0 0", "green -4px 4px 0px 0px"),
        ("4px -4px inset", "4px -4px inset"),
        ("inset 4px -4px", "4px -4px inset"),
        ("4px -4px 0 inset", "4px -4px 0px inset"),
        ("inset 4px -4px 0", "4px -4px 0px inset"),
        ("4px -4px 0 0 inset", "4px -4px 0px 0px inset"),
        ("inset 4px -4px 0 0", "4px -4px 0px 0px inset"),
        ("4px -4px green inset", "green 4px -4px inset"),
        ("4px -4px inset green", "green 4px -4px inset"),
        ("inset green 4px -4px", "green 4px -4px inset"),
        ("green inset 4px -4px", "green 4px -4px inset"),
        ("green 4px -4px inset", "green 4px -4px inset"),
        ("inset 4px -4px green", "green 4px -4px inset"),
        ("inset green 4px -4px 0", "green 4px -4px 0px inset"),
        ("green inset 4px -4px 0", "green 4px -4px 0px inset"),
        ("4px -4px 0 green inset", "green 4px -4px 0px inset"),
        ("4px -4px 0 inset green", "green 4px -4px 0px inset"),
        ("green 4px -4px 0 inset", "green 4px -4px 0px inset"),
        ("inset 4px -4px 0 green", "green 4px -4px 0px inset"),
        ("inset green 4px -4px 0 0", "green 4px -4px 0px 0px inset"),
        ("green inset 4px -4px 0 0", "green 4px -4px 0px 0px inset"),
        ("4px -4px 0 0 green inset", "green 4px -4px 0px 0px inset"),
        ("4px -4px 0 0 inset green", "green 4px -4px 0px 0px inset"),
        ("green 4px -4px 0 0 inset", "green 4px -4px 0px 0px inset"),
        ("inset 4px -4px 0 0 green", "green 4px -4px 0px 0px inset"),
        ("1px 1px calc(-1px)", "1px 1px calc(-1px)"),
        ("1px 1px calc(1em - 2px)", "1px 1px calc(1em - 2px)"),
    ];

    /// 判官页 box-shadow-invalid.html 全 61 非法形逐字对照。
    const INVALID: [&str; 61] = [
        "auto",
        "1 2",
        "1% 2%",
        "1px calc(2px + 2%)",
        "1px",
        "1px 2px 3px 4px 5px",
        "red 1px 2px blue",
        "red",
        "4px red",
        "red 4px",
        "-4px red 4px",
        "red -4px 4px red",
        "-4px 4px red 0",
        "-4px 4px 0 red 0",
        "-4px 4px red green",
        "-4px 4px inset inset",
        "-4px 4px inset 8px -8px",
        "-4px 4px 2px inset 8px -8px",
        "-4px 4px 2px 2px inset 8px -8px",
        "-4px 4px 2px 2px inset 8px -8px 2px",
        "-4px 4px 2px 2px inset 8px -8px 2px 2px",
        "-4px 4px red 8px -8px",
        "-4px 4px 2px red 8px -8px",
        "-4px 4px 2px 2px red 8px -8px",
        "-4px 4px 2px 2px red 8px -8px 2px",
        "-4px 4px 2px 2px red 8px -8px 2px 2px",
        "inset",
        "inset 4px",
        "4px inset",
        "4px inset -4px",
        "inset 4px -4px inset",
        "4px -4px inset 0",
        "4px -4px 0 inset 0",
        "red inset",
        "inset red",
        "4px red inset",
        "red inset 4px",
        "4px inset red",
        "inset red 4px",
        "4px red inset -4px",
        "4px inset red -4px",
        "inset 4px red -4px",
        "4px red 4px inset",
        "red 4px inset -4px",
        "4px inset -4px red",
        "4px -4px red inset 0",
        "4px -4px inset red 0",
        "inset 4px -4px red 0",
        "inset inset -4px 4px",
        "inset inset -4px 4px red",
        "inset -4px 4px inset",
        "inset green -4px 4px inset",
        "inset -4px 4px 8px 8px 2px 2px",
        "4px -4px red 0 inset",
        "red 4px -4px inset 0",
        "red green -4px 4px",
        "red -4px 4px green",
        "red inset -4px 4px red",
        "red -4px 4px 8px 8px 2px 2px",
        "4px -4px inset 0 red",
        "1px 1px -1px",
    ];

    #[test]
    fn judge_valid_forms_canonicalize() {
        for (input, expected) in VALID {
            assert_eq!(canon(input, false).as_deref(), Some(expected), "input: {input}");
        }
    }

    #[test]
    fn judge_invalid_forms_rejected() {
        for input in INVALID {
            assert_eq!(canon(input, false), None, "input: {input}");
        }
    }

    /// test_valid_value round-trip 臂：canonical 形必须再解析为同一串。
    #[test]
    fn canonical_form_is_roundtrip_fixed_point() {
        for (input, _) in VALID {
            let c = canon(input, false).expect("valid input");
            assert_eq!(canon(&c, false).as_deref(), Some(c.as_str()), "input: {input}");
        }
    }

    #[test]
    fn none_list_mixing_rejected() {
        // R4137：none 段级混排整拒；全值 none 透传；空串拒。
        assert_eq!(canon("red 0 0, none, green 1px 1px", false), None);
        assert_eq!(canon("none", false).as_deref(), Some("none"));
        assert_eq!(canon("NONE", false).as_deref(), Some("none"));
        assert_eq!(canon("", false), None);
        assert_eq!(canon("  ", false), None);
    }

    #[test]
    fn extra_grammar_shapes() {
        // 裸非零数、关键字长度、色后劈裂、段内空 run、math 形文法坏参。
        assert_eq!(canon("2em -1rem", false).as_deref(), Some("2em -1rem"));
        assert_eq!(canon("thin 1px", false), None);
        assert_eq!(canon("1px 2px auto", false), None);
        assert_eq!(
            canon("rgb(0, 128, 0) 1px 2px", false).as_deref(),
            Some("rgb(0, 128, 0) 1px 2px")
        );
        assert_eq!(canon("1px 1px calc(bogus)", false), None);
        assert_eq!(
            canon("currentColor 1px 2px", false).as_deref(),
            Some("currentColor 1px 2px")
        );
    }
}
