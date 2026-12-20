//! CSS @supports 条件解析。
//!
//! 解析 `@supports` 规则中的条件表达式。

use crate::ast::SupportsCondition;

/// 解析 @supports 条件文本。
///
/// 支持的格式：
/// - `(property: value)` — 属性值测试
/// - `selector(selector)` — 选择器测试
/// - `not <cond>` — 逻辑非
/// - `<cond1> and <cond2>` — 逻辑与
/// - `<cond1> or <cond2>` — 逻辑或
pub fn parse_supports_condition(input: &str) -> Option<SupportsCondition> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }

    parse_or_expression(input)
}

/// 解析 or 表达式（最低优先级）。
fn parse_or_expression(input: &str) -> Option<SupportsCondition> {
    // CSS Conditional §7：同一括号层内 `and` 与 `or` 不可混用——条件须为
    // `in-parens (and in-parens)*` 或 `in-parens (or in-parens)*`。混用 → 非法 → None
    //（整条 @supports 块不应用）。本函数在每个层级（含 parse_primary 对括号内的递归调用）
    // 入口校验，故嵌套混用亦被拒。driving: WPT css-supports-013 `(A) and (B) or (C)`。
    let (has_and, has_or) = top_level_ops(input);
    if has_and && has_or {
        return None;
    }
    // CSS Conditional §7：`not` 是条件前导形式（`not <in-parens>`），不可与顶层 and/or
    // 共现——`not X and/or Y` / `X and/or not Y` 非法（and/or 操作数须为 in-parens）。
    // driving: WPT css-supports-019/029/030。
    if top_level_not(input) && (has_and || has_or) {
        return None;
    }

    let parts = split_top_level(input, " or ");
    if parts.len() > 1 {
        let conditions: Vec<SupportsCondition> = parts
            .into_iter()
            .map(|p| parse_and_expression(p.trim()))
            .collect::<Option<Vec<_>>>()?;
        if conditions.is_empty() {
            return None;
        }
        if conditions.len() == 1 {
            return conditions.into_iter().next();
        }
        return Some(SupportsCondition::Or(conditions));
    }
    parse_and_expression(input)
}

/// 检测字符串**顶层**（括号外）是否含 ` and ` / ` or ` 运算符。
fn top_level_ops(input: &str) -> (bool, bool) {
    let lower = input.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut depth = 0i32;
    let mut has_and = false;
    let mut has_or = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => {
                // 字节比较（ASCII 关键字）：多字节 UTF-8 字节均 > 0x7F，不会与 ASCII 关键字误匹配，
                // 且避开 `lower[i..i+n]` 的 char-boundary 切片 panic（driving: css-variables reftest U+FFFD）。
                if i + 5 <= bytes.len() && &bytes[i..i + 5] == b" and " {
                    has_and = true;
                    i += 5;
                    continue;
                }
                if i + 4 <= bytes.len() && &bytes[i..i + 4] == b" or " {
                    has_or = true;
                    i += 4;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    (has_and, has_or)
}

/// 检测字符串**顶层**（括号外）是否含 `not` 关键字（词边界：前为串首/空格，后为空格）。
fn top_level_not(input: &str) -> bool {
    let lower = input.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut depth = 0i32;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'(' => {
                depth += 1;
                i += 1;
            }
            b')' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            _ => {
                if depth == 0 {
                    let prev_boundary = i == 0 || bytes[i - 1] == b' ';
                    // 字节比较（ASCII "not"）：避开 `lower[i..]` 的 char-boundary 切片 panic。
                    if prev_boundary && bytes[i..].starts_with(b"not") {
                        let after = i + 3;
                        if after == bytes.len() || bytes[after] == b' ' {
                            return true;
                        }
                    }
                }
                i += 1;
            }
        }
    }
    false
}

/// 若 `input` 恰为**单个匹配括号对**包裹（首个 `(` 的匹配 `)` 在末尾），返回其内部；
/// 否则 None。用于 `parse_primary` 递归剥层（`((X))` → `X`）。
fn strip_one_paren_pair(input: &str) -> Option<&str> {
    let input = input.trim();
    if !input.starts_with('(') {
        return None;
    }
    let bytes = input.as_bytes();
    let mut depth = 0i32;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return if i == bytes.len() - 1 { Some(&input[1..i]) } else { None };
                }
            }
            _ => {}
        }
    }
    None
}

/// 解析 and 表达式。
fn parse_and_expression(input: &str) -> Option<SupportsCondition> {
    let parts = split_top_level(input, " and ");
    if parts.len() > 1 {
        let conditions: Vec<SupportsCondition> = parts
            .into_iter()
            .map(|p| parse_not_expression(p.trim()))
            .collect::<Option<Vec<_>>>()?;
        if conditions.is_empty() {
            return None;
        }
        if conditions.len() == 1 {
            return conditions.into_iter().next();
        }
        return Some(SupportsCondition::And(conditions));
    }
    parse_not_expression(input)
}

/// 解析 not 表达式。
fn parse_not_expression(input: &str) -> Option<SupportsCondition> {
    let input = input.trim();
    if let Some(rest) = strip_not_prefix(input) {
        let cond = parse_primary(rest.trim())?;
        Some(SupportsCondition::Not(Box::new(cond)))
    } else {
        parse_primary(input)
    }
}

fn strip_not_prefix(input: &str) -> Option<&str> {
    // https://www.w3.org/TR/css-conditional-3/#supports_condition
    // CSS keywords are ASCII case-insensitive; `not` still requires a token boundary.
    let bytes = input.as_bytes();
    if bytes.len() >= 4 && bytes[..3].eq_ignore_ascii_case(b"not") && bytes[3].is_ascii_whitespace() {
        return Some(&input[3..]);
    }
    None
}

/// 解析基本条件（括号表达式或 selector()）。
///
/// `<supports-feature>` = `( <declaration> )` —— 属性值测试**必须在括号内**；
/// 裸 `property: value`（无括号）非法 → None（driving: WPT css-supports-002
/// `@supports color: green` 须不应用）。
fn parse_primary(input: &str) -> Option<SupportsCondition> {
    let input = input.trim();

    // selector() 函数
    if let Some(rest) = strip_function_prefix(input, "selector")
        && let Some(inner) = rest.strip_suffix(')')
    {
        return Some(SupportsCondition::Selector(inner.trim().to_string()));
    }

    // font-format()/font-tech() 函数（CSS Fonts 4 §11：@supports 字体能力谓词）。
    // 参数 = 单个 <font-format>/<font-tech> 关键字；空参/带引号/多关键字（空格或逗号
    // 分隔）均非法 → 不构成谓词（落 general-enclosed=false；driving:
    // at-supports-font-format-001/-tech-001 的 not font-format() 变体）。
    if let Some(rest) = strip_function_prefix(input, "font-format")
        && let Some(inner) = rest.strip_suffix(')')
    {
        let arg = inner.trim();
        if is_single_unquoted_keyword(arg) {
            return Some(SupportsCondition::FontFormat(arg.to_ascii_lowercase()));
        }
        return Some(SupportsCondition::GeneralEnclosed(input.to_string()));
    }
    if let Some(rest) = strip_function_prefix(input, "font-tech")
        && let Some(inner) = rest.strip_suffix(')')
    {
        let arg = inner.trim();
        if is_single_unquoted_keyword(arg) {
            return Some(SupportsCondition::FontTech(arg.to_ascii_lowercase()));
        }
        return Some(SupportsCondition::GeneralEnclosed(input.to_string()));
    }

    // at-rule() 函数（CSS Conditional 5 §supports-at-rule：<supports-at-rule-fn>
    // = `at-rule( <at-keyword-token> )`；wptfyi-css k167
    // at-supports-at-rule-serialization 26F）。参数 = 单个 at-keyword-token
    //（`@` 起头 ident，转义按 css-syntax decode——`\31 23` → `123`）；空白
    // 规范化由 canonical 序列化达成（`at-rule( @media )` → `at-rule(@media)`）。
    // 非单 token 形（`at-rule(@a b)`/空参）→ 落 general-enclosed（恒 false，
    // 布尔组合仍合法参与——css-supports-036 语义）。
    // https://drafts.csswg.org/css-conditional-5/#supports-at-rule
    if let Some(rest) = strip_function_prefix(input, "at-rule")
        && let Some(inner) = rest.strip_suffix(')')
    {
        let arg = inner.trim();
        if let Some(name) = arg.strip_prefix('@')
            && let Some(decoded) = decode_at_keyword_ident(name)
        {
            return Some(SupportsCondition::AtRule(decoded));
        }
        return Some(SupportsCondition::GeneralEnclosed(input.to_string()));
    }

    // 括号包裹：单个匹配括号对（raw_inner = 括号内原文——k311 decl 空格原文形
    // 逐字保留源；结构判定用 trim 形）。
    if let Some(raw_inner) = strip_one_paren_pair(input) {
        let inner = raw_inner.trim();
        // 内含 and/or/not → 递归为条件（复用校验逻辑）；自身仍为括号组（嵌套
        // `((X))`）→ 递归后以 [`SupportsCondition::Parens`] 保留层级（k310：
        // 剥层递归使 canon `((x))`→`(x)` 丢层级，sct 页钉 conditionText 原文形）。
        let (has_and, has_or) = top_level_ops(inner);
        if has_and || has_or || top_level_not(inner) {
            return parse_or_expression(inner);
        }
        if strip_one_paren_pair(inner).is_some() {
            return parse_or_expression(inner).map(|c| SupportsCondition::Parens(Box::new(c)));
        }
        // 括号包裹的 selector() 特性（如 `(selector(&))`、`@supports (selector(> .a))`）
        // → 递归 parse_primary 解析为 Selector，而非落 general-enclosed。
        // driving: supports-rule（`selector(&)` 须为 true；`@supports(...)` 总以括号包条件）。
        if inner.to_ascii_lowercase().starts_with("selector(") {
            return parse_primary(inner);
        }
        // 底层 feature：property: value
        if let Some(colon_pos) = inner.find(':') {
            let property = inner[..colon_pos].trim().to_string();
            let value = inner[colon_pos + 1..].trim().to_string();
            // k311：decl 原文形保留——inner 非规范 `p: v` 形（冗余空格）落
            // [`SupportsCondition::RawProperty`]（序列化保原文逐字，sct 页钉
            // conditionText 原文形，k310 前 canon 重构翻红）；规范形恒等
            // Property（k167/whitespace 钉面零漂）。
            if inner == format!("{property}: {value}") {
                return Some(SupportsCondition::Property(property, value));
            }
            // k311：原文取剥层原文（操作数括号边缘空格保形——`( color:blue )`
            // 钉 `( color:blue )`，trim 形丢边缘空格）。
            return Some(SupportsCondition::RawProperty(raw_inner.to_string()));
        }
        // 非合法 condition/feature 的括号内容 → general-enclosed（恒求值 false）。
        // driving: WPT css-supports-032/033/034/040 `(@page)` / `()`。
        return Some(SupportsCondition::GeneralEnclosed(inner.to_string()));
    }

    // R4120（css-conditional-3 §supports_in_parens → general_enclosed）：裸未知函数
    // `an-extension(of some kind)` = general_enclosed（求值 false，但作为 or/and 操作数
    // 合法参与布尔组合）——旧实现无括号包裹即 None → 整条条件解析失败 → @supports 块
    // 整体被弃（css-supports-036：`an-extension(...) or (color: green)` 应 = Or[false,
    // true] = true 套用，旧全弃致 html 停红色 100% diff）。须：函数名 ident + `(` 紧邻 +
    // 全串平衡括号；内部任意值（含空格）。
    if let Some(open) = input.find('(')
        && open > 0
        && input[..open]
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        && input[open..].ends_with(')')
        && input[open..].bytes().filter(|&b| b == b'(').count() == input[open..].bytes().filter(|&b| b == b')').count()
    {
        // k310：函数产生式落 [`SupportsCondition::GeneralFunction`]（与括号形
        // [`SupportsCondition::GeneralEnclosed`] 分变体——序列化分形：函数形
        // 直连原文，括号形外加包裹；sct 页 `func()` 与 `(func())` 同 AST 单
        // 变体无法同时钉两形）。
        return Some(SupportsCondition::GeneralFunction(input.to_string()));
    }

    // 裸形式（无括号）→ feature 须在括号内，非法
    None
}

fn strip_function_prefix<'a>(input: &'a str, name: &str) -> Option<&'a str> {
    // https://www.w3.org/TR/css-syntax-3/#function-token-diagram
    // Function names are ASCII case-insensitive, but whitespace before `(` is not a function token.
    let prefix_len = name.len() + 1;
    let bytes = input.as_bytes();
    if bytes.len() >= prefix_len
        && bytes[name.len()] == b'('
        && bytes[..name.len()].eq_ignore_ascii_case(name.as_bytes())
    {
        return Some(&input[prefix_len..]);
    }
    None
}

/// 参数是否为单个无引号关键字（`opentype` ✓、`"opentype"` ✗、`a b` ✗、`a,b` ✗、空 ✗）。
/// font-format()/font-tech() 的合法参数形（CSS Fonts 4 §11）。
fn is_single_unquoted_keyword(arg: &str) -> bool {
    !arg.is_empty()
        && !arg.contains('"')
        && !arg.contains('\'')
        && !arg.contains(',')
        && !arg.contains(char::is_whitespace)
}

/// 在顶层（不在括号内）按关键字分割字符串。
fn split_top_level<'a>(input: &'a str, keyword: &str) -> Vec<&'a str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    let keyword_len = keyword.len();
    let lower = input.to_ascii_lowercase();

    let bytes = lower.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            depth += 1;
        } else if bytes[i] == b')' {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && i + keyword_len <= bytes.len() && &bytes[i..i + keyword_len] == keyword.as_bytes() {
            parts.push(&input[start..i]);
            start = i + keyword_len;
            i += keyword_len;
            continue;
        }
        i += 1;
    }
    parts.push(&input[start..]);
    parts
}

/// at-keyword-token 参数解码：`<ident>` 序列（转义按 css-syntax-3
/// #consume-an-escaped-code-point——1-6 hex 位＋可选单个终止空白，或非 hex
/// 单字面，EOF → U+FFFD）。全串须构成单一 ident 残余空 → None。
/// driving: at-supports-at-rule-serialization `@a\ b`/`@\31 23`/`@--\31 23`。
/// https://drafts.csswg.org/css-syntax-3/#consume-an-escaped-code-point
fn decode_at_keyword_ident(raw: &str) -> Option<String> {
    let chars: Vec<char> = raw.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            i += 1;
            // EOF 转义 → U+FFFD（css-syntax §consume an escaped code point）。
            if i >= chars.len() {
                out.push('\u{FFFD}');
                break;
            }
            let e = chars[i];
            if e.is_ascii_hexdigit() {
                let mut val: u32 = e.to_digit(16).unwrap();
                let mut n = 1;
                while n < 6 && i + n < chars.len() && chars[i + n].is_ascii_hexdigit() {
                    val = val * 16 + chars[i + n].to_digit(16).unwrap();
                    n += 1;
                }
                i += n;
                // 单个终止空白消费（值不含它）。
                if i < chars.len() && matches!(chars[i], ' ' | '\t' | '\n' | '\r' | '\x0C') {
                    i += 1;
                }
                out.push(char::from_u32(val).unwrap_or('\u{FFFD}'));
            } else {
                // 非 hex → 字面单字符（含空白转义 `\ `）。
                out.push(e);
                i += 1;
            }
        } else if matches!(c,
            'a'..='z' | 'A'..='Z' | '0'..='9' | '_' | '-' | '\u{80}'..='\u{10ffff}')
        {
            out.push(c);
            i += 1;
        } else {
            // 非 ident 字符且非转义 → 双 token 形（`@a b`）非法。
            return None;
        }
    }
    Some(out)
}

/// 引擎已识别（结构化解析或 CSSOM 已知）的 at-rule 名集合——`at-rule()`
/// 特征求值单源（css-conditional-5 §supports-at-rule：at-rule 为 supported
/// 即真）。§2.1.2 定义：处理器「在任何上下文都会接受以该 at-keyword 开头的
/// at-rule」即视为支持。<https://drafts.csswg.org/css-conditional-5/#at-rules>
/// 集合 = css-parser 顶层结构化 Rule 名（parser/mod.rs）＋ @function/
/// @mixin（css-mixins-1 通道）＋ @swash（font-feature-values §sub-at-rule 名）。
/// @charset 不在集合：规范明注「@charset 不是合法 at-rule，故按此定义不受
/// 支持」（css-syntax 3 @charset 为编码声明伪规则）；@starting-style 等引擎
/// 未接受名不在集合（诚实 false）。
pub fn is_known_at_rule(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "media"
            | "import"
            | "namespace"
            | "supports"
            | "container"
            | "layer"
            | "keyframes"
            | "font-face"
            | "font-feature-values"
            | "font-palette-values"
            | "page"
            | "property"
            | "counter-style"
            | "position-try"
            | "function"
            | "mixin"
            | "swash"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_at_rule_feature() {
        // k167：at-rule() 特征（css-conditional-5 §supports-at-rule）——单
        // at-keyword-token；空白规范化交 canonical 序列化；转义 decode。
        assert_eq!(
            parse_supports_condition("at-rule(@supports)").unwrap(),
            SupportsCondition::AtRule("supports".to_string())
        );
        assert_eq!(
            parse_supports_condition("at-rule( @media )").unwrap(),
            SupportsCondition::AtRule("media".to_string())
        );
        // 转义 decode：`\ `（字面空白）、hex  escape＋终止空白、多段复合。
        assert_eq!(
            parse_supports_condition("at-rule(@a\\ b)").unwrap(),
            SupportsCondition::AtRule("a b".to_string())
        );
        assert_eq!(
            parse_supports_condition("at-rule(@\\31 23)").unwrap(),
            SupportsCondition::AtRule("123".to_string())
        );
        assert_eq!(
            parse_supports_condition("at-rule(@--\\31 23)").unwrap(),
            SupportsCondition::AtRule("--123".to_string())
        );
        assert_eq!(
            parse_supports_condition("at-rule(@support\\73)").unwrap(),
            SupportsCondition::AtRule("supports".to_string())
        );
        // 非 at-keyword 形（空参/多 token）→ general-enclosed 保形。
        assert_eq!(
            parse_supports_condition("at-rule()").unwrap(),
            SupportsCondition::GeneralEnclosed("at-rule()".to_string())
        );
        assert_eq!(
            parse_supports_condition("at-rule(@a b)").unwrap(),
            SupportsCondition::GeneralEnclosed("at-rule(@a b)".to_string())
        );
    }

    #[test]
    fn test_at_rule_canon_serialization() {
        // canonical 单源：组合树＋at-keyword escape 重编码（页判据三转义形——
        // `--123` 无需转义直写、`a b` → `a\ b`、前导数字 → `\31 23`）。
        use crate::serialize::supports_condition_canon;
        assert_eq!(
            supports_condition_canon(&SupportsCondition::AtRule("supports".to_string())),
            "at-rule(@supports)"
        );
        assert_eq!(
            supports_condition_canon(&SupportsCondition::AtRule("--123".to_string())),
            "at-rule(@--123)"
        );
        assert_eq!(
            supports_condition_canon(&SupportsCondition::AtRule("a b".to_string())),
            "at-rule(@a\\ b)"
        );
        assert_eq!(
            supports_condition_canon(&SupportsCondition::AtRule("123".to_string())),
            "at-rule(@\\31 23)"
        );
        // and/or/not 组合：at-rule 与 decl 混合（页判据组合域）。
        assert_eq!(
            supports_condition_canon(&parse_supports_condition("at-rule(@supports) and (color: red)").unwrap()),
            "at-rule(@supports) and (color: red)"
        );
        assert_eq!(
            supports_condition_canon(&parse_supports_condition("(color: red) or at-rule(@doesnotexist)").unwrap()),
            "(color: red) or at-rule(@doesnotexist)"
        );
        assert_eq!(
            supports_condition_canon(&parse_supports_condition("not at-rule(@media)").unwrap()),
            "not at-rule(@media)"
        );
        // 空白规范化：`at-rule( @supports )` → `at-rule(@supports)`。
        assert_eq!(
            supports_condition_canon(&parse_supports_condition("at-rule( @supports )").unwrap()),
            "at-rule(@supports)"
        );
    }

    #[test]
    fn test_known_at_rule_set() {
        // 求值集合单源：已实现名 true；未实现名（@starting-style）与任意名 false。
        for known in [
            "media",
            "supports",
            "import",
            "container",
            "layer",
            "keyframes",
            "font-face",
            "font-feature-values",
            "page",
            "property",
            "counter-style",
            "position-try",
            "function",
            "mixin",
        ] {
            assert!(is_known_at_rule(known), "{known} 应为已知 at-rule");
        }
        assert!(is_known_at_rule("MEDIA"), "名大小写不敏感");
        assert!(!is_known_at_rule("doesnotexist"));
        assert!(
            !is_known_at_rule("charset"),
            "@charset 非合法 at-rule（css-conditional-5 §2.1.2 注）"
        );
        assert!(!is_known_at_rule("starting-style"), "未实现名诚实 false");
    }

    #[test]
    fn test_parse_property_condition() {
        let cond = parse_supports_condition("(display: grid)").unwrap();
        assert_eq!(
            cond,
            SupportsCondition::Property("display".to_string(), "grid".to_string())
        );
    }

    #[test]
    fn test_parse_selector_condition() {
        let cond = parse_supports_condition("selector(.a > .b)").unwrap();
        assert_eq!(cond, SupportsCondition::Selector(".a > .b".to_string()));
    }

    /// R3880：font-format()/font-tech() 谓词解析（CSS Fonts 4 §11）。
    /// 单个无引号关键字合法（大小写归一）；空参/引号/多关键字/逗号 → general-enclosed。
    #[test]
    fn test_parse_font_format_tech_predicates() {
        use SupportsCondition::*;
        assert_eq!(
            parse_supports_condition("font-format(opentype)").unwrap(),
            FontFormat("opentype".to_string())
        );
        // 关键字 ASCII 大小写不敏感（TrueType/Woff 变体）
        assert_eq!(
            parse_supports_condition("font-format(TrueType)").unwrap(),
            FontFormat("truetype".to_string())
        );
        assert_eq!(
            parse_supports_condition("font-tech(color-COLRv0)").unwrap(),
            FontTech("color-colrv0".to_string())
        );
        // 非法参数形 → general-enclosed（恒 false）
        for bad in [
            "font-format()",
            "font-format(\"opentype\")",
            "font-format(truetype opentype)",
            "font-tech(features-opentype, color-colrv0)",
        ] {
            assert_eq!(
                parse_supports_condition(bad).unwrap(),
                GeneralEnclosed(bad.to_string()),
                "{bad} 应该落 general-enclosed"
            );
        }
    }

    #[test]
    fn test_parse_supports_condition_keywords_and_selector_are_case_insensitive() {
        // https://www.w3.org/TR/css-conditional-3/#typedef-supports-selector-fn
        let cond = parse_supports_condition("NOT (SELECTOR(.a > .b))").unwrap();
        assert_eq!(
            cond,
            SupportsCondition::Not(Box::new(SupportsCondition::Selector(".a > .b".to_string())))
        );
    }

    #[test]
    /// R2283：多字节 UTF-8（如非 UTF-8 流解码的 U+FFFD，或 CJK）在 @supports 条件中不应触发
    /// char-boundary 切片 panic。修复前 `lower[i..i+n]` 在 U+FFFD（bytes 2..5）中间切片会 panic
    /// （driving: css-variables reftest 的 CSS2 i18n 非 UTF-8 流 → make reftest-upstream exit 101）。
    fn test_supports_multibyte_no_panic() {
        // U+FFFD（3 字节 EF BF BD）紧贴关键字位置：i=0 时旧代码 `lower[0..5]` 命中 byte 4（在 FFFD 内）panic。
        let s = "ab\u{FFFD} and (x) or y";
        let _ = top_level_ops(s); // 修复前在此 panic
        let _ = top_level_not(s);
        let _ = split_top_level(s, "and");
        let _ = parse_supports_condition(s);
        // CJK（3 字节）同理；确认 and 仍被正确检出（跳过多字节字符）。
        let cjk = "(display: 中) and (grid: 1)";
        assert_eq!(top_level_ops(cjk), (true, false), "CJK 后仍检出 and");
        let parts = split_top_level(cjk, "and");
        assert_eq!(parts.len(), 2, "按 and 分割得 2 段");
    }

    #[test]
    fn test_parse_paren_wrapped_selector_condition() {
        // `@supports(...)` 总以括号包裹条件，故 `(selector(&))` 须递归解析为 Selector，
        // 而非落 general-enclosed（恒 false）。driving: supports-rule。
        assert_eq!(
            parse_supports_condition("(selector(&))").unwrap(),
            SupportsCondition::Selector("&".to_string())
        );
        assert_eq!(
            parse_supports_condition("(selector(> .test-1))").unwrap(),
            SupportsCondition::Selector("> .test-1".to_string())
        );
        // 回归：property 仍走 Property 分支，非 selector 的括号内容仍 general-enclosed。
        assert!(matches!(
            parse_supports_condition("(color: green)").unwrap(),
            SupportsCondition::Property(_, _)
        ));
        assert!(matches!(
            parse_supports_condition("(@page)").unwrap(),
            SupportsCondition::GeneralEnclosed(_)
        ));
    }

    #[test]
    fn test_parse_not_condition() {
        let cond = parse_supports_condition("not (display: grid)").unwrap();
        match cond {
            SupportsCondition::Not(inner) => {
                assert_eq!(
                    *inner,
                    SupportsCondition::Property("display".to_string(), "grid".to_string())
                );
            }
            _ => panic!("Expected Not"),
        }
    }

    #[test]
    fn test_parse_and_condition() {
        let cond = parse_supports_condition("(display: grid) and (gap: 10px)").unwrap();
        match cond {
            SupportsCondition::And(conditions) => {
                assert_eq!(conditions.len(), 2);
            }
            _ => panic!("Expected And"),
        }
    }

    #[test]
    fn test_parse_or_condition() {
        let cond = parse_supports_condition("(display: grid) or (display: flex)").unwrap();
        match cond {
            SupportsCondition::Or(conditions) => {
                assert_eq!(conditions.len(), 2);
            }
            _ => panic!("Expected Or"),
        }
    }

    #[test]
    fn test_parse_empty() {
        assert_eq!(parse_supports_condition(""), None);
    }

    #[test]
    fn test_parse_mixed_and_or_invalid() {
        // CSS Conditional §7：顶层 and/or 不可混用（须全 and 或全 or，否则非法 → None，
        // 整条 @supports 块不应用）。driving: WPT css-supports-013
        // `(A) and (B) or (C)`。
        assert_eq!(
            parse_supports_condition("(color: green) and (color: green) or (color: green)"),
            None
        );
        assert_eq!(
            parse_supports_condition("(color: green) or (color: green) and (color: green)"),
            None
        );
    }

    #[test]
    fn test_parse_nested_mixed_in_parens_invalid() {
        // 括号内顶层 and/or 混用同样非法（递归层级独立校验）。
        assert_eq!(
            parse_supports_condition("((color: green) and (color: green) or (color: green))"),
            None
        );
    }

    #[test]
    fn test_parse_parenthesized_mix_is_valid() {
        // `(A and B) or C` 合法：顶层仅 or；and 在括号内（非顶层）。
        let cond = parse_supports_condition("(color: red) and (color: blue) or (color: green)");
        // 注意：上一行的 `(A) and (B) or (C)` 是非法（顶层混用）；这里改用合法形式
        let cond = parse_supports_condition("((color: red) and (color: blue)) or (color: green)");
        assert!(cond.is_some(), "括号包裹的 and 链与 or 混用合法");
    }

    #[test]
    fn test_parse_not_mixed_with_and_or_invalid() {
        // CSS Conditional §7：`not` 是条件**前导**形式（`not <in-parens>`），不可与顶层
        // and/or 共现——`not X and/or Y` 非法（and/or 操作数须为 in-parens，非 `not X`）。
        // driving: WPT css-supports-019/029/030。
        assert_eq!(
            parse_supports_condition("not (color: rainbow) and not (color: iridescent)"),
            None
        );
        assert_eq!(parse_supports_condition("not (color: rainbow) or (color: green)"), None);
        assert_eq!(
            parse_supports_condition("(color: green) and not (color: rainbow)"),
            None
        );
        // 括号包裹的 `not X or Y` 内层非法 → 外层整体非法（030）。
        assert_eq!(
            parse_supports_condition("(not (color: rainbow) or (color: green))"),
            None
        );
    }

    #[test]
    fn test_parse_and_or_reject_invalid_operands() {
        // https://www.w3.org/TR/css-conditional-3/#typedef-supports-condition
        // `and`/`or` 链中每个操作数都必须是 <supports-in-parens>；不能把非法半句静默丢掉。
        assert_eq!(parse_supports_condition("(color: green) or color: red"), None);
        assert_eq!(parse_supports_condition("color: red or (color: green)"), None);
        assert_eq!(parse_supports_condition("(display: grid) and display: flex"), None);
        assert_eq!(parse_supports_condition("display: flex and (display: grid)"), None);
    }

    #[test]
    fn test_parse_not_alone_valid() {
        // 回归：`not (X)` 单独合法。
        assert!(parse_supports_condition("not (color: green)").is_some());
    }

    #[test]
    fn test_parse_bare_property_invalid() {
        // feature 须在括号内：裸 `property: value`（无括号）非法 → None。
        // driving: WPT css-supports-002 `@supports color: green`。
        assert_eq!(parse_supports_condition("color: green"), None);
    }

    #[test]
    fn test_parse_double_not_invalid() {
        // `not` 取单个 in-parens；`not not (X)` 中外层 not 的操作数 `not (X)` 非 in-parens
        // → 非法 → None。driving: WPT css-supports-017。
        assert_eq!(parse_supports_condition("not not (color: green)"), None);
    }

    #[test]
    fn test_parse_general_enclosed_is_false_not_inverts() {
        // CSS Conditional §7：`(<any-value>)` 非合法 condition/feature 时为 general-enclosed，
        // 恒求值为 false；故 `not (@page)` / `not ()` 求值为 true（块应用）。
        // driving: WPT css-supports-032/033/034/040。parse 须返回 Some（非 None）。
        assert!(
            parse_supports_condition("(@page)").is_some(),
            "`(@page)` 应解析为 general-enclosed"
        );
        assert!(
            parse_supports_condition("()").is_some(),
            "`()` 应解析为 general-enclosed"
        );
        assert!(
            parse_supports_condition("not (@page)").is_some(),
            "`not (@page)` 应解析（求值 true）"
        );
        assert!(
            parse_supports_condition("not ()").is_some(),
            "`not ()` 应解析（求值 true）"
        );
    }

    #[test]
    fn test_parse_general_enclosed_regression_property_still_works() {
        // 回归：合法 feature 仍解析为 Property，不误判为 general-enclosed。
        let cond = parse_supports_condition("(color: green)");
        assert!(matches!(cond, Some(SupportsCondition::Property(_, _))));
    }

    #[test]
    fn test_parse_nested_extra_parens_valid() {
        // 任意子表达式可被额外一层括号包裹：`((X))` 合法（CSS Conditional §7），
        // 且应解析为正确的 Property（不应把 "(" 并入属性名）。
        // driving: WPT css-supports-003。
        // k310：解析为 [`SupportsCondition::Parens`] 包裹 Property（层级保留——
        // sct 页 `(())`/`((x))` 钉 conditionText 原文形）；求值透传，布尔语义
        // 与剥层形恒等（css-supports-003 零漂）。
        let cond = parse_supports_condition("((color: green))");
        let Some(SupportsCondition::Parens(ref inner)) = cond else {
            panic!(
                "`((color: green))` 应解析为 Parens(Property(color, green))，实际: {:?}",
                cond
            );
        };
        let (p, v) = match &**inner {
            SupportsCondition::Property(p, v) => (p, v),
            other => panic!("`((color: green))` 内层应为 Property(color, green)，实际: {:?}", other),
        };
        assert_eq!(p, "color", "属性名不应含括号");
        assert_eq!(v, "green");
        use crate::serialize::supports_condition_canon;
        assert_eq!(supports_condition_canon(&cond.unwrap()), "((color: green))");
        assert!(parse_supports_condition("(((display: grid)))").is_some());
    }

    #[test]
    fn test_parse_k310_sct_form_pins() {
        // k310：sct 页 conditionText 原文形钉——canon 恒等原文（GeneralFunction
        // 直连＋Parens 层级保留＋general-enclosed 括号形包裹）。六靶形（改前
        // 7F 中 6 案）＋八既有绿形伴生恒等（8P 面零漂）。
        // driving: WPT css/css-conditional/js/supports-conditionText.html。
        use crate::serialize::supports_condition_canon;
        let cases = [
            ("func()", "func()"),
            ("func(x)", "func(x)"),
            ("({})", "({})"),
            ("({x})", "({x})"),
            ("(())", "(())"),
            ("((x))", "((x))"),
            ("(func())", "(func())"),
            ("(func(x))", "(func(x))"),
            ("([])", "([])"),
            ("([x])", "([x])"),
            ("(x)", "(x)"),
            ("()", "()"),
            ("(color: red)", "(color: red)"),
            ("not (color: red)", "not (color: red)"),
        ];
        for (text, expected) in cases {
            let cond = parse_supports_condition(text).unwrap_or_else(|| panic!("`{text}` 应解析成功"));
            assert_eq!(supports_condition_canon(&cond), expected, "`{text}` canon 形");
        }
    }

    /// k311：decl 原文形钉——括号内 decl 文本非规范 `p: v` 形（冗余空格）走
    /// [`SupportsCondition::RawProperty`]，序列化逐字保形（sct 页
    /// supports-conditionText 案 `(color : red) or ( color:blue )` 钉
    /// conditionText 原文形）；规范形恒走 [`SupportsCondition::Property`]
    /// canon 归一（k167/whitespace 钉面构造性零漂）。
    #[test]
    fn test_parse_k311_raw_property_pins() {
        use crate::serialize::supports_condition_canon;
        let cases = [
            ("(color : red) or ( color:blue )", "(color : red) or ( color:blue )"),
            ("( color:blue )", "( color:blue )"),
        ];
        for (text, expected) in cases {
            let cond = parse_supports_condition(text).unwrap_or_else(|| panic!("`{text}` 应解析成功"));
            assert_eq!(supports_condition_canon(&cond), expected, "`{text}` canon 形");
        }
        // 变体+canon 双钉：规范形仍走 Property 归一臂（不落 RawProperty）。
        let cond = parse_supports_condition("(color: red)").expect("(color: red) 应解析成功");
        assert!(
            matches!(cond, crate::ast::SupportsCondition::Property(_, _)),
            "规范形应走 Property 变体，实际 {cond:?}"
        );
        assert_eq!(supports_condition_canon(&cond), "(color: red)");
    }
}

/// R3880：多余右括号的 @supports 须整条丢弃且不吞掉其后规则（CSS Syntax 恢复语义）。
///
/// `(margin: 0))` 闭括号多于开括号，条件非法 → 规则丢弃；其后合法规则须存活。
/// 实证 bug：prelude 扫描的顶层守卫用 `== 0`，负 depth 使 `;`/`{` 全部失配，
/// prelude 吞到 EOF（at-supports-023/028/031 的绿规则消失根因）。
#[test]
fn test_extra_close_paren_recovery() {
    let ss =
        crate::Parser::parse_stylesheet("@supports (margin: 0)) {}\n@supports (margin:0) { div { color: green } }");
    assert_eq!(ss.rules.len(), 1, "畸形 @supports 丢弃，其后规则存活");
    match ss.rules.first() {
        Some(crate::ast::Rule::Supports(supports)) => {
            // k311：`margin:0` 非规范 `p: v` 形 → RawProperty（conditionText 原文
            // 逐字；恢复语义断言本身不变）。
            assert_eq!(
                supports.condition,
                SupportsCondition::RawProperty("margin:0".to_string())
            );
        }
        other => panic!("应为 @supports 规则，实际 {:?}", other.map(std::mem::discriminant)),
    }

    // 无块 + 分号恢复变体
    let ss = crate::Parser::parse_stylesheet("@supports (margin: 0));\ndiv { color: red }");
    assert_eq!(ss.rules.len(), 1, "分号恢复后 div 规则存活");
}
