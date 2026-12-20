//! CSSOM 规则文本序列化（cssom-1 §serializing CSS values）。
//!
//! 当前仅覆盖 `@font-feature-values` 规则 canonical cssText（wptfyi-css
//! knife-fv1：test_font_feature_values_parsing 序列化/round-trip 靶面——
//! 引擎 CSSOM insertRule 写面单源裁决）。
//! https://drafts.csswg.org/cssom-1/#serializing
//! https://drafts.csswg.org/css-fonts-4/#font-feature-values

use crate::ast::{FontFeatureValueDefinition, FontFeatureValueKind, FontFeatureValuesRule};
use std::fmt::Write as _;

/// cssom-1 §serialize-an-identifier：ident 字符集（ASCII 字母数字/`-`/`_`）
/// 与 U+0080 以上字面直写；C0/C1 控制字符（U+0000-U+001F/U+007F）按规范
/// `\` + 十六进制 + 空格转义（corpus `--tab\ttab` → `--tab\9 tab` 钉）；
/// 其余字符 `\` 逐字转义（空格 → `\ `、`:` → `\:`、`;` → `\;`）。名称来自
/// 声明属性位（tokenizer 已解码 `\6e` 转义形并拒绝非 ident 起始），前导
/// 数字/空串形不可达。
/// https://drafts.csswg.org/cssom-1/#serialize-an-identifier
pub fn serialize_css_ident(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        let c = ch as u32;
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || c >= 0x80 {
            out.push(ch);
        } else if c < 0x20 || c == 0x7F {
            out.push('\\');
            let _ = write!(out, "{:x} ", c);
        } else {
            out.push('\\');
            out.push(ch);
        }
    }
    out
}

/// `@property` 规则 canonical cssText（css-properties-values-api-1 §at-property-rule +
/// cssom-1 serialize；corpus at-property-cssom.html cssText 断言钉形）：
/// `@property <ident> { syntax: "<content>"; inherits: b; initial-value: <text>; }`
/// ——描述符固定序 syntax→inherits→initial-value、缺 initial-value 段省略（universal
/// 无初值钉）。syntax 内容 = string 字面内文（tokenizer 解码后的原文 whitespace 保形，
/// corpus `' <color># '` 钉）；名按 serialize_css_ident 重转义（corpus `--tab\ttab` →
/// `--tab\9 tab` 钉）。刀 ATP（wptfyi-css 2026-11-18）。
/// https://drafts.css-houdini.org/css-properties-values-api-1/
pub fn serialize_property_rule_css_text(rule: &crate::ast::PropertyRule) -> String {
    let mut out = String::with_capacity(rule.name.len() + rule.syntax.len() + 48);
    out.push_str("@property ");
    out.push_str(&serialize_css_ident(&rule.name));
    out.push_str(" { syntax: \"");
    // string 字面内文（tokenizer 解码后、外引号剥除——存储面 decl.value 原文含引号，
    // 解码抽取归 property_validate::syntax_string_content 单源）。
    let content =
        crate::parser::property_validate::syntax_string_content(&rule.syntax).unwrap_or_else(|| rule.syntax.clone());
    for ch in content.chars() {
        match ch {
            '"' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out.push_str("\"; inherits: ");
    out.push_str(if rule.inherits { "true" } else { "false" });
    out.push(';');
    if let Some(iv) = &rule.initial_value {
        out.push_str(" initial-value: ");
        out.push_str(iv);
        out.push(';');
    }
    out.push_str(" }");
    out
}

/// `@font-feature-values` 规则 canonical cssText：
/// `@font-feature-values <fam>, <fam> { @styleset { n: 1 2; ... } @swash { ... } }`。
/// 值定义按类型首现顺序聚块、块内保持源序（invalid 定义已在解析站丢弃——
/// 「invalid declarations should not affect valid ones」wpt 段钉）；空定义
/// 序列化为 `... { }`（「no value definitions」段钉）。族名序列化只须
/// round-trip 可再解析（wpt valuesText 比较不含族名段——上游注释
/// 「family names are serialized inconsistently」钉）。
pub fn serialize_font_feature_values_css_text(rule: &FontFeatureValuesRule) -> String {
    let mut out = String::from("@font-feature-values ");
    let families: Vec<String> = rule.families.iter().map(|f| serialize_font_family(f)).collect();
    out.push_str(&families.join(", "));
    out.push_str(" {");
    let mut order: Vec<FontFeatureValueKind> = Vec::new();
    for definition in &rule.definitions {
        if !order.contains(&definition.kind) {
            order.push(definition.kind);
        }
    }
    for kind in order {
        out.push_str(" @");
        out.push_str(kind_css_name(kind));
        out.push_str(" {");
        for definition in rule
            .definitions
            .iter()
            .filter(|d: &&FontFeatureValueDefinition| d.kind == kind)
        {
            out.push(' ');
            out.push_str(&serialize_css_ident(&definition.name));
            out.push(':');
            for value in &definition.values {
                out.push(' ');
                out.push_str(&value.to_string());
            }
            out.push(';');
        }
        out.push_str(" }");
    }
    out.push_str(" }");
    out
}

/// 族名序列化：ident 安全形（含多词 ident 族——空格连写可再解析为同族）
/// 裸排；含非 ident 字符的加引号并转义 `\`/`"`。
fn serialize_font_family(family: &str) -> String {
    if family.is_empty() {
        return "\"\"".to_string();
    }
    let ident_safe = family
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' || c as u32 >= 0x80);
    if ident_safe {
        family.to_string()
    } else {
        format!("\"{}\"", family.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

fn kind_css_name(kind: FontFeatureValueKind) -> &'static str {
    match kind {
        FontFeatureValueKind::Stylistic => "stylistic",
        FontFeatureValueKind::Styleset => "styleset",
        FontFeatureValueKind::CharacterVariant => "character-variant",
        FontFeatureValueKind::Swash => "swash",
        FontFeatureValueKind::Ornaments => "ornaments",
        FontFeatureValueKind::Annotation => "annotation",
    }
}

/// 关键帧选择器列表 canonical 串化：from/to 保词、百分比整数去小数尾
///（`50%`；非整数保 f64 最短形），列表 `, ` 连（css-animations-1
/// §CSSKeyframeRule keyText 串化形——`serialize-a-keyframe-selector`）。
/// https://drafts.csswg.org/css-animations-1/#csskeyframerule
pub fn serialize_keyframe_selectors(selectors: &[crate::ast::KeyframeSelector]) -> String {
    selectors
        .iter()
        .map(|s| match s {
            crate::ast::KeyframeSelector::From => "from".to_string(),
            crate::ast::KeyframeSelector::To => "to".to_string(),
            crate::ast::KeyframeSelector::Percentage(p) => {
                if p.fract() == 0.0 {
                    format!("{}%", *p as i64)
                } else {
                    format!("{}%", p)
                }
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `@keyframes` 规则 canonical cssText（css-animations-1 §at-ruledef-keyframes +
/// cssom-1 serializing；wptfyi-css 刀 KF：cssRules 读面 wire cssText 与 insertRule
/// 写面经 `__zw_parse_keyframes_rule` 单源共用，property-rule 同型）。形：
/// `@keyframes <name> { <sel-list> { decls } }`——名按 [`serialize_css_ident`]
/// 重转义；声明 `p: v;`（`!important` 保形）空格连；空关键帧 `@keyframes n { }`
/// 单空格形（Chrome 同形，property-rule 空块钉同型）。
/// https://drafts.csswg.org/css-animations-1/#at-ruledef-keyframes
pub fn serialize_keyframes_css_text(rule: &crate::ast::KeyframesRule) -> String {
    let mut out = String::with_capacity(48);
    out.push_str("@keyframes ");
    if rule.name_is_string {
        // string 形名带引号重排（css-animations-1 §typedef-keyframes-name <string>
        // 支——`\`/`"` 转义保 round-trip 再解析归 String token，绕 custom-ident
        // CSS-wide 排除——`"none"` 名规则 cssRules 读面不断链）。
        let mut quoted = String::with_capacity(rule.name.len() + 2);
        quoted.push('"');
        for ch in rule.name.chars() {
            match ch {
                '"' | '\\' => {
                    quoted.push('\\');
                    quoted.push(ch);
                }
                _ => quoted.push(ch),
            }
        }
        quoted.push('"');
        out.push_str(&quoted);
    } else {
        out.push_str(&serialize_css_ident(&rule.name));
    }
    out.push_str(" {");
    for kf in &rule.keyframes {
        out.push(' ');
        out.push_str(&serialize_keyframe_selectors(&kf.selectors));
        out.push_str(" {");
        if !kf.declarations.is_empty() {
            let decls = kf
                .declarations
                .iter()
                .map(|d| {
                    if d.important {
                        format!("{}: {} !important;", d.property, d.value)
                    } else {
                        format!("{}: {};", d.property, d.value)
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            out.push(' ');
            out.push_str(&decls);
            out.push(' ');
        }
        out.push('}');
    }
    out.push_str(" }");
    out
}

/// 像素值 canonical 格式（整值去 `.0`——cssom-1 serialize float 惯例）。
fn serialize_px(v: f32) -> String {
    if v == v.trunc() && v.abs() < i32::MAX as f32 {
        format!("{}px", v as i32)
    } else {
        format!("{v}px")
    }
}

/// `@page` 规则 canonical cssText（cssom-1 serialize + css-page-3 §page-rule）：
/// `@page { size: <w>px <h>px; margin: <shorthand>; }`——缺省描述符省略。
/// margin 四元 (t,r,b,l) 回拼 CSS 简写形（1/2/3/4 值规则）；size `None` 省略。
/// wptfyi-css 刀 FONT-2（sibling-function-descriptors @page ×2 style.margin
/// 读回门；random-in-descriptors 无 @page 面）。
/// https://drafts.csswg.org/css-page-3/#at-page-rule
pub fn serialize_page_rule_css_text(rule: &crate::ast::PageRule) -> String {
    let mut out = String::from("@page {");
    if let Some((w, h)) = rule.size {
        let _ = write!(out, " size: {} {};", serialize_px(w), serialize_px(h));
    }
    if let Some((t, r, b, l)) = rule.margin {
        let (t, r, b, l) = (serialize_px(t), serialize_px(r), serialize_px(b), serialize_px(l));
        let shorthand = if t == r && t == b && t == l {
            t
        } else if t == b && r == l {
            format!("{t} {r}")
        } else if r == l {
            format!("{t} {r} {b}")
        } else {
            format!("{t} {r} {b} {l}")
        };
        let _ = write!(out, " margin: {shorthand};");
    }
    out.push_str(" }");
    out
}

/// `@counter-style` 规则 canonical cssText（cssom-1 serialize +
/// css-counter-styles-3 §counter-style-rule）：`@counter-style <name> { … }`。
/// 只发射非初始值描述符（cssom-1 canonical 惯例——prefix `""`/suffix `". "`/
/// fallback `"decimal"`/negative `("-","")`/range `None`/pad `None` 为初始形）。
/// range `i32::MIN`/`MAX` 回拼 `infinite`。wptfyi-css 刀 FONT-2
///（sibling-function-descriptors @counter-style ×2 七接口读回门）。
/// https://drafts.csswg.org/css-counter-styles-3/#the-counter-style-rule
pub fn serialize_counter_style_css_text(rule: &crate::ast::CounterStyleRule) -> String {
    use crate::ast::CounterSystem;
    let mut out = String::from("@counter-style ");
    out.push_str(&serialize_css_ident(&rule.name));
    out.push_str(" {");
    // system 恒发射（断言面 system 读回；缺省 symbolic 也显式）。
    let _ = write!(
        out,
        " system: {}",
        match &rule.system {
            CounterSystem::Cyclic => "cyclic".to_string(),
            CounterSystem::Fixed(None) => "fixed".to_string(),
            CounterSystem::Fixed(Some(n)) => format!("fixed {n}"),
            CounterSystem::Symbolic => "symbolic".to_string(),
            CounterSystem::Alphabetic => "alphabetic".to_string(),
            CounterSystem::Numeric => "numeric".to_string(),
            CounterSystem::Additive => "additive".to_string(),
            CounterSystem::Extends(name) => format!("extends {}", serialize_css_ident(name)),
        }
    );
    out.push(';');
    if !rule.symbols.is_empty() {
        let syms: Vec<String> = rule.symbols.iter().map(|s| serialize_css_ident(s)).collect();
        let _ = write!(out, " symbols: {};", syms.join(" "));
    }
    if !rule.additive_symbols.is_empty() {
        let pairs: Vec<String> = rule
            .additive_symbols
            .iter()
            .map(|(w, s)| format!("{w} {}", serialize_css_ident(s)))
            .collect();
        let _ = write!(out, " additive-symbols: {};", pairs.join(", "));
    }
    if !rule.prefix.is_empty() {
        let _ = write!(out, " prefix: {};", serialize_css_ident(&rule.prefix));
    }
    if rule.suffix != ". " {
        let _ = write!(out, " suffix: {};", serialize_css_ident(&rule.suffix));
    }
    if rule.fallback != "decimal" {
        let _ = write!(out, " fallback: {};", serialize_css_ident(&rule.fallback));
    }
    if let Some(pairs) = &rule.range {
        let rendered: Vec<String> = pairs
            .iter()
            .map(|(lo, hi)| {
                format!(
                    "{} {}",
                    if *lo == i32::MIN {
                        "infinite".to_string()
                    } else {
                        lo.to_string()
                    },
                    if *hi == i32::MAX {
                        "infinite".to_string()
                    } else {
                        hi.to_string()
                    }
                )
            })
            .collect();
        let _ = write!(out, " range: {};", rendered.join(", "));
    }
    if rule.negative != ("-".to_string(), String::new()) {
        let (p, s) = &rule.negative;
        let mut value = serialize_css_ident(p);
        if !s.is_empty() {
            let _ = write!(value, " {}", serialize_css_ident(s));
        }
        let _ = write!(out, " negative: {value};");
    }
    if let Some((n, sym)) = &rule.pad {
        let _ = write!(out, " pad: {n} {};", serialize_css_ident(sym));
    }
    out.push_str(" }");
    out
}

/// `@font-palette-values` 规则 canonical cssText（cssom-1 serialize +
/// css-fonts-4 §font-palette-values）：`@font-palette-values <ident> { … }`。
/// 缺省描述符省略。wptfyi-css 刀 FONT-2（random-in-descriptors
/// basePalette ×2＋sibling-function-descriptors overrideColors 读回门）。
/// https://drafts.csswg.org/css-fonts-4/#font-palette-values-rule
pub fn serialize_font_palette_values_css_text(rule: &crate::ast::FontPaletteValuesRule) -> String {
    let mut out = String::from("@font-palette-values ");
    out.push_str(&serialize_css_ident(&rule.name));
    out.push_str(" {");
    if let Some(f) = &rule.font_family {
        let _ = write!(out, " font-family: {};", serialize_font_family(f));
    }
    if let Some(p) = &rule.base_palette {
        let _ = write!(out, " base-palette: {p};");
    }
    if let Some(c) = &rule.override_colors {
        let _ = write!(out, " override-colors: {c};");
    }
    out.push_str(" }");
    out
}

/// @supports 条件 canonical 序列化单源（css-conditional-3 §serialization of
/// supports-conditions + css-conditional-5 at-rule() 特征；wptfyi-css k167
/// at-supports-at-rule-serialization 26F）。引擎侧共用两通道：`__zw_parse_...`
/// 回调轻序列化（k146 `@function` body 条件树＋k167 `@supports` prelude
/// canonical）与条件求值不相关。特征形恒括号/函数自饰（`and`/`or`/`not`
/// 组合不外加括号）；`at-rule(@name)` 的 name 经 css-syntax
/// #serialize-an-identifier 重编码（decode 后 `--123` 无需转义直写、`a b` →
/// `a\ b`、前导数字 `123` → `\31 23`——页判据三转义形）。
/// https://drafts.csswg.org/css-conditional-5/#supports-at-rule
pub fn supports_condition_canon(c: &crate::ast::SupportsCondition) -> String {
    use crate::ast::SupportsCondition;
    match c {
        SupportsCondition::Property(p, v) => format!("({p}: {v})"),
        // k311：decl 原文形直连（括号内 decl 文本逐字——`({inner})` 外加包裹）。
        SupportsCondition::RawProperty(s) => format!("({s})"),
        SupportsCondition::Selector(s) => format!("selector({s})"),
        SupportsCondition::FontFormat(f) => format!("font-format({f})"),
        SupportsCondition::FontTech(t) => format!("font-tech({t})"),
        SupportsCondition::AtRule(name) => {
            format!("at-rule(@{})", crate::tokenizer::escape_css_ident(name))
        }
        SupportsCondition::And(cs) => cs
            .iter()
            .map(supports_condition_canon)
            .collect::<Vec<_>>()
            .join(" and "),
        SupportsCondition::Or(cs) => cs.iter().map(supports_condition_canon).collect::<Vec<_>>().join(" or "),
        SupportsCondition::Not(c) => format!("not {}", supports_condition_canon(c)),
        SupportsCondition::GeneralEnclosed(s) => format!("({s})"),
        // k310：函数形 general-enclosed 直连原文（自身带括号——`func()`/
        // `func(x)`/`an-extension(...)`；括号形 [`SupportsCondition::GeneralEnclosed`]
        // 才外加包裹。sct 页钉 conditionText 原文形，`(func())` 误包裹根因）。
        SupportsCondition::GeneralFunction(s) => s.clone(),
        // k310：嵌套括号层级保留（`((x))`/`(())`——剥层 canon 丢层级根因）。
        SupportsCondition::Parens(inner) => format!("({})", supports_condition_canon(inner)),
    }
}
