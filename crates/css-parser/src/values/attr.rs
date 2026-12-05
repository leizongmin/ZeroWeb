//! CSS Values 5 [`attr()`](https://drafts.csswg.org/css-values-5/#attr-notations)
//! 属性引用函数文法与文本级替换（WPT css-values attr-all-types/
//! attr-argument-grammar/attr-css-wide-keywords 语料驱动）。
//!
//! 文法（§attr-notations，`raw-string` 型与单位简写为语料实收形）：
//! ```text
//! attr() = attr( <attr-name> <attr-type>? , <declaration-value>? )
//! <attr-type> = <attr-unit> | raw-string | type( <syntax> )
//! ```
//!
//! 职责分层：本模块裁**文法**（写面门 [`attr_calls_valid`]）+ **文本级
//! 替换**（[`substitute_attr_values`]，读取器注入——求值方按元素属性表
//! 提供 `attr-name` 原文）；型别匹配（[`AttrSyntax`] 分量 vs 属性值文本）
//! 在替换器内完成，`<length>`/`<number>` 数学形折叠走既有
//! `fold_math_specified` 管线（语料 `calc(3 + 3)`→`calc(6)`、
//! `calc(1px + 3px)`→`calc(4px)` 钉面）。
//!
//! 语料钉面（attr-all-types）：
//! - 缺省型（无 type 选择子）＝字符串：`attr(data-foo)` 解析为带引号
//!   CSS 字符串（`abc` → `"abc"`）；属性缺失 → 解析失败（fallback 或
//!   IACVT——`font-family: attr(non-existent)` 语料 IACVT 面钉）。
//! - 单位简写（`px`/`%`/`em`…）：属性值须为 `<number>`，结果 number+
//!   unit 串接（`3`+`px` → `3px`）；值非数字 → 型不合 → fallback。
//!   单位合法性（`xx` 未知单位）不在本层裁——下游 apply 型合承担。
//! - `type(<T>)` 语法匹配：整值按 `<T>` 分量匹配（union `|` 任一命中、
//!   `*` 恒真、裸 ident 分量关键字精确匹配）；`<custom-ident>` 拒 CSS
//!   wide 关键字（`initial` → fallback 语料钉）；`<string>` 拒未引号文。
//! - fallback：逗号后整段 declaration-value 原文透传（可为空——
//!   `attr(data-foo,)` 语料形）；CSS wide 关键字 fallback（`inherit`/
//!   `initial`/`unset`/`revert`）原样透传，css-wide 处理由下游 compute
//!   路径承担（attr-css-wide-keywords 语料钉）。
//! - 文法 invalid（`attr(!)`/`attr(())`/`type(invalid |)` 尾管/`&`
//!   token/三实参）→ 声明拒（非 fallback）。
//! - 未闭合调用按 css-syntax-3 consume-a-function EOF 恢复：跨度消费至
//!   值尾后仍走文法裁决——`type(<invalid>` 拒（语料 invalid 面钉）、
//!   `type(<color>` / `type(invalid | blue)` / `type(<length> |
//!   <percentage>)` 宽容形放行（Chrome 观测口径，语料 valid 面钉）。
//! - var()/env() 在实参内：文法宽容（延迟形）——compute 期 var 代入后
//!   由 [`substitute_attr_values`] 重裁（attr-argument-grammar 语料
//!   `attr(var(--x))` 先 var 后 attr 钉面）。

use std::borrow::Cow;

/// attr() 型别选择子（§attr-notations `<attr-type>`；缺省 ＝ 字符串）。
#[derive(Debug, Clone, PartialEq)]
pub enum AttrTypeSelector {
    /// 缺省/`raw-string`：属性原文按字符串解析（带引号 CSS 字符串输出）。
    DefaultString,
    /// `<attr-unit>` 单位简写：属性值须为 `<number>`，结果 `number+unit`。
    Unit(String),
    /// `type( <syntax> )` 语法匹配（裸关键字型别名 string/number/length…
    /// 统一归一为 [`AttrSyntax`] 分量后走同一匹配器）。
    Syntax(AttrSyntax),
    /// 裸关键字型别名（`attr(x number)` 等）：与 `type(<T>)` 同型别但匹配
    /// **严格**——值须为字面 token，数学形不折叠（css-values-5 §attr：裸
    /// 关键字 = 严格 token 语义；语料 bare number `calc(1 + 3)` invalid vs
    /// `type(<number>)` `calc(3 + 3)` 折 6 双钉）。
    /// <https://drafts.csswg.org/css-values-5/#attr-notations>
    Keyword(AttrSyntax),
}

/// `type()` 语法（§attr-syntax `*`/`<T>`/union/裸 ident 分量；`+` 乘数只
/// 收 `<string>+` 语料形）。
#[derive(Debug, Clone, PartialEq)]
pub enum AttrSyntax {
    /// `*`——任意值恒真（原文透传）。
    Any,
    /// `<length>`。
    Length,
    /// `<percentage>`。
    Percentage,
    /// `<number>`。
    Number,
    /// `<integer>`。
    Integer,
    /// `<angle>`。
    Angle,
    /// `<time>`。
    Time,
    /// `<frequency>`。
    Frequency,
    /// `<string>`（CSS 引号字符串）。
    String,
    /// `<color>`。
    Color,
    /// `<custom-ident>`（拒 CSS wide 关键字）。
    CustomIdent,
    /// `<url>`。
    Url,
    /// 裸 ident 分量（`lighter`/`bold`/`blue`/语料 `invalid` 等——关键字
    /// 精确匹配，ASCII 大小写不敏感）。
    Ident(String),
    /// union（`|` 任一分量命中）。
    Union(Vec<AttrSyntax>),
    /// 乘数（`<string>+`——空白分隔重复；语料 `type(<string>+)` 形）。
    OneOrMore(Box<AttrSyntax>),
}

/// 单个 attr() 调用规格。
#[derive(Debug, Clone, PartialEq)]
pub struct AttrCall {
    /// 属性名（`<attr-name>` ident 原文——大小写保真，读取方按 HTML 属性
    /// ASCII 大小写不敏感语义对齐）。
    pub name: String,
    /// 型别选择子（缺省 [`AttrTypeSelector::DefaultString`]）。
    pub type_sel: AttrTypeSelector,
    /// fallback 文本（`None` ＝ 无逗号节；`Some("")` ＝ 空 fallback 语料形
    /// `attr(data-foo,)`）。
    pub fallback: Option<String>,
    /// 实参含 var()/env() 替换函数（延迟形——compute 期代入后重裁）。
    pub has_substitution: bool,
    /// 替换位在名/型节（`attr(var(--n), fb)` / `attr(data-x var(--t), fb)`）
    /// ——在场查名与型别解析都依赖 var 代入，eval 前置延迟位（与仅
    /// fallback 替换形区分：后者属性在场时回退死文本、直接取值）。
    pub head_substitution: bool,
    /// parse 期实参部数（顶层逗号切分，1 = 无 fallback 槽）——结构冻结
    /// 基准：var 代入只能填槽不得新增实参分隔（argument-grammar sub8 形
    /// 钉面——声明无 fallback、代入产出 fallback → IACVT）。
    pub arg_parts: usize,
}

/// 值内全部 attr() 调用文法裁决（CSS Values 5 §attr-notations 写面门——
/// math 门同位接线，native/shim 三写臂共用）。字符串字面内 `attr(` 不
/// 识别（random/canonicalize 同状态机）。
///
/// - 任一调用文法 invalid（空名/`!`/`&` 非 ident token/尾管 union/未知
///   `<T>`/类型 token 双节/三实参）→ false（声明拒——语料 `attr(!)`/
///   `attr(())`/`attr(data-foo &, 3px)`/`type(invalid |)` 面）；
/// - 全调用文法 valid（含 var()/env() 延迟形）→ true。
pub fn attr_calls_valid(value: &str) -> bool {
    if !has_attr_word(value) {
        return true;
    }
    scan_attr_calls(value).into_iter().all(|r| r.is_ok())
}

/// 值含 attr 词调用（ASCII 大小写不敏感词级粗扫——精确识别在扫描器内；
/// 词假阳无害，扫描器按词边界+括号配对甄别）。
pub fn has_attr_word(value: &str) -> bool {
    let b = value.as_bytes();
    b.windows(5).any(|w| w.eq_ignore_ascii_case(b"attr("))
}

/// 值含真 attr() 调用（词边界 + 字符串字面状态机甄别——`dataattr(` 词假
/// 阳与 `"attr(...)"` 字面均不认；级联门/规则 prescan 用，避免假阳绕过
/// apply-on-dummy 裁决）。
pub fn has_attr_call(value: &str) -> bool {
    if !has_attr_word(value) {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    let mut in_string: Option<char> = None;
    let mut chars = value.char_indices().peekable();
    while let Some((_pos, ch)) = chars.next() {
        if let Some(q) = in_string {
            if ch == '\\' {
                // 转义对——后继字符按普通字符消费（`'\''` 不误闭）。
                if let Some(&(_, esc)) = chars.peek() {
                    let _ = esc;
                    chars.next();
                }
            } else if ch == q {
                in_string = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_string = Some(ch);
            continue;
        }
        if attr_word_boundary(value, _pos) && lower[_pos..].starts_with("attr(") {
            return true;
        }
    }
    false
}

/// 值内任一 attr() 调用声明 `<url>` 型（`type(<url>)`/裸 `url` 别名——
/// css-values-5 §attr-notations：url 型产物只能进取 URL 面，custom
/// property 值域不接纳 url 对象 → 声明 guaranteed-invalid——attr-all-types
/// `--x: attr(data-foo type(<url>))` unset 钉面）。文法 invalid 调用与
/// union 分量不扫（FIXME: 随 corpus 扩面再定 union 语义）。
pub fn attr_declares_url_type(value: &str) -> bool {
    if !has_attr_word(value) {
        return false;
    }
    scan_attr_calls(value).into_iter().any(|r| {
        matches!(
            r.ok().map(|c| c.type_sel),
            Some(AttrTypeSelector::Syntax(AttrSyntax::Url) | AttrTypeSelector::Keyword(AttrSyntax::Url))
        )
    })
}

/// 值内 var()/env() 调用实参域含 attr() 调用（css-variables-2 §replace-
/// a-var-function：var() 名实参由 attr 产物供给 → 替换值整体 attr 污染，
/// 取 URL 属性消费 → 声明 invalid——variable-reference-name-substitution-
/// attr-taint 语料钉面）。字符串字面内词不识别（同族扫描器口径）；非 var
/// 函数域不跳过（var() 可嵌于 image-set() 等实参内——attr-security fallback
/// 形钉面）。
pub fn has_attr_in_var_call(value: &str) -> bool {
    if !has_attr_word(value) {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    let bytes = value.as_bytes();
    let mut in_string: Option<u8> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let ch = bytes[i];
        if let Some(q) = in_string {
            match ch {
                b'\\' => i += 2,
                c if c == q => {
                    in_string = None;
                    i += 1;
                }
                _ => i += 1,
            }
            continue;
        }
        match ch {
            b'"' | b'\'' => {
                in_string = Some(ch);
                i += 1;
            }
            b'(' => {
                // 回溯函数名（ident 续字符均 ASCII——括号前名节无多字节断点）。
                let mut s = i;
                while s > 0 && (bytes[s - 1].is_ascii_alphanumeric() || bytes[s - 1] == b'-' || bytes[s - 1] == b'_') {
                    s -= 1;
                }
                let end = match_paren(&lower, i).map_or(bytes.len(), |c| c + 1);
                if i >= end {
                    break;
                }
                if &lower[s..i] == "var" || &lower[s..i] == "env" {
                    let inner_end = end.min(bytes.len());
                    let interior = &value[i + 1..inner_end.saturating_sub(1)];
                    if has_attr_call(interior) {
                        return true;
                    }
                    // var 域已按整体查过 attr——域内不再逐字走。
                    i = end;
                    continue;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    false
}

/// attr() 调用扫描结果：`Ok`＝文法 valid 调用；`Err`＝文法 invalid。
type AttrScanResult = Result<AttrCall, ()>;

/// 扫描值内全部 attr() 调用（字符串字面状态机 + 词边界 + 括号配平；未闭
/// 合调用按「消费至值尾」EOF 恢复取跨度——恢复跨度仍走文法裁决）。
fn scan_attr_calls(value: &str) -> Vec<AttrScanResult> {
    let mut out = Vec::new();
    let lower = value.to_ascii_lowercase();
    let mut in_string: Option<char> = None;
    let mut chars = value.char_indices().peekable();
    while let Some((pos, ch)) = chars.next() {
        if let Some(q) = in_string {
            if ch == '\\' {
                if let Some(&(_, esc)) = chars.peek() {
                    let _ = esc;
                    chars.next();
                }
            } else if ch == q {
                in_string = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_string = Some(ch);
            continue;
        }
        if !attr_word_boundary(value, pos) || !lower[pos..].starts_with("attr(") {
            continue;
        }
        let open_abs = pos + 4;
        // 配平取调用跨度；未闭合消费至值尾（css-syntax-3 EOF 恢复）。EOF 恢复
        // 跨度内剥除尾部声明边界残片（刀 k298，共享
        // [`strip_eof_tail_debris`]）——`;`/`}` 非 attr() 文法 token，剥除只
        // 影响残片形零漂移；闭合形走 Some 分支不受扰。
        // <https://drafts.csswg.org/css-syntax-3/#consume-a-function>
        let (inner_end, span_end) = match match_paren(&lower, open_abs) {
            Some(c) => (c, c + 1),
            None => (strip_eof_tail_debris(value, open_abs), value.len()),
        };
        out.push(parse_attr_call(&value[open_abs + 1..inner_end]));
        while chars.peek().is_some_and(|&(p, _)| p < span_end) {
            chars.next();
        }
    }
    out
}

/// attr( 词边界（前邻非 ident 续字符——`dataattr(` 不识别）。
fn attr_word_boundary(value: &str, pos: usize) -> bool {
    pos == 0
        || match value[..pos].chars().next_back() {
            None => true,
            Some(c) => !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || c >= '\u{80}'),
        }
}

/// 括号配平（字节扫描——UTF-8 续字节 ≥ 0x80 不撞 ASCII 括号）。返回配对
/// `)` 字节位。random/canonicalize 扫描器同型私有副本（values/random.rs
/// 同实现——共享文件 pub(crate) 化会卷入并行流在途改动，特此解耦）。
fn match_paren(s: &str, open: usize) -> Option<usize> {
    let b = s.as_bytes();
    if b.get(open) != Some(&b'(') {
        return None;
    }
    let mut depth = 0usize;
    for (i, &byte) in b.iter().enumerate().skip(open) {
        match byte {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// EOF 恢复跨度尾裁节（刀 k298）：剥除尾部声明边界残片——上游通道会把
/// 声明终止符并进值串（cssText 串行化尾分号：CSSOM setProperty 存 raw 后
/// gCS 经 `prop: value;` 往返，`;` 落在未闭 attr( 的括号深度内；规则块
/// 恢复吞并的 `}`）——均非 attr() 调用材料，保留会使实参节文法 3 节化
/// 误拒（attr-all-types 59/60/61 EOF 形）。
/// <https://drafts.csswg.org/css-syntax-3/#consume-a-function>
fn strip_eof_tail_debris(value: &str, open_abs: usize) -> usize {
    let mut end = value.len();
    while end > open_abs + 1 {
        let c = value[..end].chars().next_back().unwrap();
        if c == ';' || c == '}' || c.is_whitespace() {
            end -= c.len_utf8();
        } else {
            break;
        }
    }
    end
}

/// pos 是否落在值内某个顶层 `if(` 调用 span 内（k278 if() 域环失效保留
/// 判据）。字面跳越＋括号配平同主扫描器口径（字符串内 `if(` 不计）。
fn pos_inside_if_call(value: &str, lower: &str, pos: usize) -> bool {
    let bytes = lower.as_bytes();
    let mut i = 0usize;
    let mut in_string: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_string {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                in_string = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => in_string = Some(b),
            b'i' if i + 3 <= bytes.len()
                && bytes[i + 1] == b'f'
                && bytes[i + 2] == b'('
                && attr_word_boundary(value, i) =>
            {
                match match_paren(lower, i + 2) {
                    // 配平失败不前跳——逐字节续扫（残形交下游裁决）。
                    Some(close) if i < pos && pos <= close => return true,
                    Some(close) => i = close,
                    None => {}
                }
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// 单个 attr() 实参文法裁决（`<attr-name> <attr-type>? , <declaration-value>?`）。
pub(crate) fn parse_attr_call(args: &str) -> AttrScanResult {
    // 实参按顶层逗号切分（括号配平——fallback 可含函数逗号）。
    let mut parts: Vec<&str> = Vec::new();
    let mut depth = 0usize;
    let mut cur_start = 0usize;
    let bytes = args.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => {
                if depth == 0 {
                    // EOF 恢复跨度内深度负（`attr(a)extra)` 形）——文法拒。
                    return Err(());
                }
                depth -= 1;
            }
            b',' if depth == 0 => {
                parts.push(&args[cur_start..i]);
                cur_start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(&args[cur_start..]);
    if parts.len() > 2 {
        return Err(());
    }
    // 节 1：<attr-name> <attr-type>?
    let head = strip_comments_ws(parts[0]);
    let toks = split_top_tokens(&head);
    if toks.is_empty() {
        return Err(());
    }
    let name = toks[0].clone();
    let deferred_name = tok_contains_substitution(&name);
    if !deferred_name && !is_attr_name(&name) {
        return Err(());
    }
    let mut has_substitution = deferred_name;
    let mut head_substitution = deferred_name;
    let type_sel = match toks.len() {
        1 => AttrTypeSelector::DefaultString,
        2 => {
            has_substitution |= tok_contains_substitution(&toks[1]);
            head_substitution |= tok_contains_substitution(&toks[1]);
            if has_substitution {
                // 延迟形：var 代入后重裁——型别选择子占位。
                AttrTypeSelector::DefaultString
            } else {
                parse_type_selector(&toks[1])?
            }
        }
        _ => return Err(()),
    };
    let fallback = match parts.get(1) {
        None => None,
        Some(f) => {
            let f = strip_comments_ws(f);
            if tok_contains_substitution(&f) {
                has_substitution = true;
            }
            Some(f)
        }
    };
    Ok(AttrCall {
        name,
        type_sel,
        fallback,
        has_substitution,
        head_substitution,
        arg_parts: parts.len(),
    })
}

/// `<attr-name>`：单个 ident token（含 `-` 前缀、非 ASCII ident 字符）。
fn is_attr_name(tok: &str) -> bool {
    let mut chars = tok.chars();
    match chars.next() {
        None => return false,
        Some(first) => {
            if !(first.is_alphabetic() || first == '-' || first == '_' || first >= '\u{80}') {
                return false;
            }
        }
    }
    tok.chars()
        .all(|c| c.is_alphanumeric() || c == '-' || c == '_' || c >= '\u{80}')
}

/// token 内 var()/env() 检测（写面延迟形——compute 期代入后重裁）。
fn tok_contains_substitution(tok: &str) -> bool {
    let lower = tok.to_ascii_lowercase();
    lower.contains("var(") || lower.contains("env(")
}

/// `<attr-type>`：`raw-string` | `<attr-unit>` | `type( <syntax> )` | 裸
/// 关键字型别名（string/color/url/integer/number/length/angle/time/frequency/
/// percentage → 同名 syntax）。
fn parse_type_selector(tok: &str) -> Result<AttrTypeSelector, ()> {
    let lower = tok.to_ascii_lowercase();
    if lower == "raw-string" {
        return Ok(AttrTypeSelector::DefaultString);
    }
    if let Some(inner) = lower.strip_prefix("type(") {
        // 闭合形 `type(...)` / EOF 恢复形 `type(...`（末 `)` 可缺——Chrome
        // 未闭合宽容口径，语料 `type(<color>)` 截断形钉）。
        let inner = if inner.ends_with(')') {
            &tok[5..tok.len() - 1]
        } else {
            &tok[5..]
        };
        return Ok(AttrTypeSelector::Syntax(parse_attr_syntax(inner)?));
    }
    // 裸关键字型别名（严格匹配语义——见 [`AttrTypeSelector::Keyword`]）。
    for (kw, syn) in [
        ("string", AttrSyntax::String),
        ("color", AttrSyntax::Color),
        ("url", AttrSyntax::Url),
        ("integer", AttrSyntax::Integer),
        ("number", AttrSyntax::Number),
        ("length", AttrSyntax::Length),
        ("angle", AttrSyntax::Angle),
        ("time", AttrSyntax::Time),
        ("frequency", AttrSyntax::Frequency),
        ("percentage", AttrSyntax::Percentage),
    ] {
        if lower == kw {
            return Ok(AttrTypeSelector::Keyword(syn));
        }
    }
    // `<attr-unit>`：CSS 单位 token（字母串或 `%`）——本层只裁 token 形，
    // 单位已知性在替换期裁（未知单位触发 fallback——见
    // [`is_known_css_unit`]；语料 `attr(data-foo xx, 3px)` fallback 钉面）。
    if lower == "%" || (!lower.is_empty() && lower.bytes().all(|b| b.is_ascii_alphabetic())) {
        return Ok(AttrTypeSelector::Unit(tok.to_string()));
    }
    Err(())
}

/// `type()` 语法解析（§attr-syntax）：`*` | `<T>` | 裸 ident | union（`|`
/// 分隔，任一）。尾管/空分量/未知 `<...>` 形拒（语料 `type(invalid |)`/
/// `type(<invalid>)` 面）。
fn parse_attr_syntax(inner: &str) -> Result<AttrSyntax, ()> {
    let inner = strip_comments_ws(inner);
    if inner.is_empty() {
        return Err(());
    }
    let lower = inner.to_ascii_lowercase();
    if lower == "*" {
        return Ok(AttrSyntax::Any);
    }
    // union 切分（`|` 顶层分隔——`<T>` 形内无 `|`，无需配平）。
    let alts: Vec<&str> = inner.split('|').map(str::trim).collect();
    let mut parsed = Vec::with_capacity(alts.len());
    for alt in &alts {
        if alt.is_empty() {
            return Err(());
        }
        parsed.push(parse_syntax_component(alt)?);
    }
    if parsed.len() == 1 {
        Ok(parsed.pop().unwrap())
    } else {
        Ok(AttrSyntax::Union(parsed))
    }
}

/// 单个语法分量：`<T>` 尖括号型 / 裸 ident / `+` 乘数。EOF 恢复形容忍
/// 未闭合 `<T`（`type(<color>` 截断——Chrome 宽容口径钉面）。
fn parse_syntax_component(alt: &str) -> Result<AttrSyntax, ()> {
    let alt = alt.trim();
    let lower = alt.to_ascii_lowercase();
    if let Some(mul) = lower.strip_suffix('+') {
        // 乘数须紧贴分量（`type(<length>+)` 合法 / `type(<length> +)` 文法拒
        // ——css-properties-values-api §syntax-component 乘数无空白分隔，
        // 语料 `type(<length> +)` invalid 面钉）。
        if mul.ends_with(char::is_whitespace) {
            return Err(());
        }
        let base = parse_syntax_component(&alt[..mul.len()])?;
        return Ok(AttrSyntax::OneOrMore(Box::new(base)));
    }
    if let Some(inner) = lower.strip_prefix('<') {
        let inner = inner.strip_suffix('>').unwrap_or(inner);
        let syn = match inner {
            "length" => AttrSyntax::Length,
            "percentage" => AttrSyntax::Percentage,
            "number" => AttrSyntax::Number,
            "integer" => AttrSyntax::Integer,
            "angle" => AttrSyntax::Angle,
            "time" => AttrSyntax::Time,
            "frequency" => AttrSyntax::Frequency,
            "string" => AttrSyntax::String,
            "color" => AttrSyntax::Color,
            "custom-ident" => AttrSyntax::CustomIdent,
            "url" => AttrSyntax::Url,
            "image" | "transform-function" | "filter-function" | "flex" | "ratio" | "position" | "bg-size" => {
                AttrSyntax::Any
            }
            // 未知型（`<invalid>` 语料形）→ 文法拒（写面拒——语料
            // `type(<invalid>)` invalid 面钉）。
            _ => return Err(()),
        };
        return Ok(syn);
    }
    // 裸 ident 分量（关键字/`invalid`/`blue` 等任意 ident——匹配期精确
    // 对照；文法面只裁 ident 形）。
    if is_attr_name(alt) {
        return Ok(AttrSyntax::Ident(alt.to_ascii_lowercase()));
    }
    Err(())
}

/// 已知 CSS 单位判定（css-values-4 全单位表，ASCII 大小写不敏感——语料
/// `Hz`/`kHz` 大写形）。`<attr-unit>` 未知单位触发 fallback。
fn is_known_css_unit(u: &str) -> bool {
    matches!(
        u.to_ascii_lowercase().as_str(),
        // 长度（含 root-relative 前缀族与 sv/lv/dv 视口族）
        "px" | "em" | "rem" | "ex" | "rex" | "cap" | "rcap" | "ch" | "rch" | "ic" | "ric" | "lh" | "rlh"
        | "vw" | "svw" | "lvw" | "dvw" | "vh" | "svh" | "lvh" | "dvh" | "vi" | "svi" | "lvi" | "dvi"
        | "vb" | "svb" | "lvb" | "dvb" | "vmin" | "svmin" | "lvmin" | "dvmin" | "vmax" | "svmax"
        | "lvmax" | "dvmax" | "cm" | "mm" | "q" | "in" | "pt" | "pc"
        // 角度/时间/频率/分辨率/百分比
        | "deg" | "grad" | "rad" | "turn" | "s" | "ms" | "hz" | "khz" | "dpi" | "dpcm" | "dppx"
        | "x" | "%"
    )
}

/// 属性值按语法匹配（§attr-syntax 分量 vs 值文本整值匹配）。返回替换文本
///（`<length>`/`<number>` 数学形折叠——语料 `calc(3 + 3)`→`calc(6)`、
/// `calc(1px + 3px)`→`calc(4px)` 钉面；其余命中分量原文透传）。
fn match_syntax(syn: &AttrSyntax, raw: &str) -> Option<String> {
    match_syntax_impl(syn, raw, false)
}

/// 严格变体（裸关键字型别名）：`<length>`/`<number>`/`<angle>`/`<time>`
/// 分量不接受数学形折叠——字面 token 直查即拒（css-values-5 §attr 裸
/// 关键字严格语义；语料 bare number `calc(1 + 3)` invalid 钉面）。
/// <https://drafts.csswg.org/css-values-5/#attr-notations>
fn match_syntax_strict(syn: &AttrSyntax, raw: &str) -> Option<String> {
    match_syntax_impl(syn, raw, true)
}

fn match_syntax_impl(syn: &AttrSyntax, raw: &str, strict: bool) -> Option<String> {
    let v = raw.trim();
    match syn {
        AttrSyntax::Any => Some(v.to_string()),
        AttrSyntax::Length => {
            if super::parse_length(v).is_some() {
                Some(v.to_string())
            } else if strict {
                None
            } else {
                fold_math_value(v, super::serialize_math::MathFoldKind::Length)
            }
        }
        AttrSyntax::Percentage => parse_pct_only(v),
        AttrSyntax::Number => {
            if v.parse::<f64>().is_ok() {
                Some(v.to_string())
            } else if strict {
                None
            } else {
                fold_math_value(v, super::serialize_math::MathFoldKind::Number)
            }
        }
        AttrSyntax::Integer => v.parse::<i64>().ok().map(|_| v.to_string()),
        AttrSyntax::Angle => {
            if strict {
                parse_dim_unit(v, &["deg", "grad", "rad", "turn"])
            } else {
                parse_dim_unit(v, &["deg", "grad", "rad", "turn"])
                    .or_else(|| fold_math_value(v, super::serialize_math::MathFoldKind::Angle))
            }
        }
        AttrSyntax::Time => {
            if strict {
                parse_dim_unit(v, &["s", "ms"])
            } else {
                parse_dim_unit(v, &["s", "ms"])
                    .or_else(|| fold_math_value(v, super::serialize_math::MathFoldKind::Time))
            }
        }
        AttrSyntax::Frequency => parse_dim_unit(v, &["hz", "khz"]),
        AttrSyntax::String => is_css_string(v).then(|| v.to_string()),
        AttrSyntax::Color => super::parse_color(v).is_some().then(|| v.to_string()),
        AttrSyntax::CustomIdent => {
            let lower = v.to_ascii_lowercase();
            let css_wide = matches!(lower.as_str(), "inherit" | "initial" | "unset" | "revert")
                || lower.starts_with("revert-layer");
            (!css_wide && is_attr_name(v)).then(|| v.to_string())
        }
        AttrSyntax::Url => v.to_ascii_lowercase().starts_with("url(").then(|| v.to_string()),
        AttrSyntax::Ident(kw) => (v.to_ascii_lowercase() == *kw).then(|| v.to_string()),
        AttrSyntax::Union(alts) => alts.iter().find_map(|a| match_syntax_impl(a, v, strict)),
        AttrSyntax::OneOrMore(base) => {
            // 空白分隔重复（语料 `<string>+` 形）——逐段匹配，原文拼接。
            let segs: Vec<&str> = v.split_ascii_whitespace().collect();
            if segs.is_empty() {
                return None;
            }
            let mut out = String::new();
            for (idx, seg) in segs.iter().enumerate() {
                match_syntax_impl(base, seg, strict)?;
                if idx > 0 {
                    out.push(' ');
                }
                out.push_str(seg);
            }
            Some(out)
        }
    }
}

/// 数学形折叠为文本（`fold_math_specified` 既有管线——g23 canonical
/// 保持串化口径）；不可折叠 fail-closed → None。
fn fold_math_value(v: &str, kind: super::serialize_math::MathFoldKind) -> Option<String> {
    super::serialize_math::fold_math_specified(v, kind)
}

/// 裸 `%` 值匹配（`10%`）。
fn parse_pct_only(v: &str) -> Option<String> {
    let t = v.trim();
    if t.ends_with('%') && t[..t.len() - 1].trim().parse::<f64>().is_ok() {
        return Some(t.to_string());
    }
    None
}

/// 维度单位族匹配（angle/time/frequency 单位集；数学形 fail-closed——
/// 语料 time 页 fallback 面承担）。
fn parse_dim_unit(v: &str, units: &[&str]) -> Option<String> {
    let t = v.trim();
    let lower = t.to_ascii_lowercase();
    for u in units {
        if let Some(num) = lower.strip_suffix(u) {
            if !num.is_empty() && num.parse::<f64>().is_ok() {
                return Some(t.to_string());
            }
        }
    }
    None
}

/// CSS 引号字符串判定（首尾同引号；字符级校验交下游 content/color 通道）。
fn is_css_string(v: &str) -> bool {
    let t = v.trim();
    let b = t.as_bytes();
    b.len() >= 2 && (b[0] == b'"' || b[0] == b'\'') && b[b.len() - 1] == b[0]
}

/// 单 attr() 调用解析（属性值读取器注入）：`Some`＝替换文本；`None`＝解析
/// 失败（属性缺失/型不合且无可用 fallback——IACVT）。名/型位替换形不在本
/// 函数消费（调用方保证 var 已代入）。仅 fallback 替换形：属性在场时直接
/// 取值——fallback 只在属性缺席/型不符时取用，在场形回退内 var()/env() 死
/// 文本不影响求值（css-values-5 §attr-notation；if-cycle #29 判例：
/// `attr(data-foo, var(--y))`、--y 自环、data-foo 在场 → 等值真）；属性缺
/// 席/型不合时含替换回退 → 延迟 None（var 代入后重裁/重试）。
/// <https://drafts.csswg.org/css-values-5/#attr-notation>
pub fn eval_attr_call(call: &AttrCall, reader: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let mut guards = AttrCycleGuards::new();
    eval_attr_call_impl(call, reader, false, &mut guards)
}

/// 刀 k278 face 指纹（ASCII 代码字面——bin `strings`/grep -a 代际验证）。
#[used]
pub static K278_FACE: &[u8] = b"zw-k278-attr-cycle-guards\n";

/// attr() 材料域环检测 guard（css-values-5 Appendix A substitution
/// context）：材料替换时 guard `«"attribute", name»`，声明替换时 guard
/// `«"property", name»`；attempt guard 撞活跃同名 context → 环区间（匹配
/// 点到栈顶）全部标 cyclic——标记在本次声明替换期间持久，后续 guard 命中
/// 已标名直接判环（Appendix A：nested 函数可在 step 2 标记外层 context，
/// substitute 收尾检查捕捉）。attr 域 cyclic → 该调用材料失效走 fallback
/// 重选（FAILURE 路径——attr-cycle 14/16/17/28/29 形）；prop 域 cyclic →
/// property replacement 顶层 guaranteed-invalid（声明 IACVT，fallback 不
/// 救——attr-cycle 2/3/6/9/10 形）。
/// <https://drafts.csswg.org/css-values-5/#attr-cycles>
pub struct AttrCycleGuards {
    /// 活跃 attr 材料域栈（attr 名 ASCII 小写，push/pop 对称）。
    attr_stack: Vec<String>,
    /// 正在替换的声明属性名（ASCII 小写；`None` ＝ 非属性域调用）。
    prop: Option<String>,
    /// 已标 cyclic 的 attr 名——持久到声明替换结束。
    cyclic_attrs: std::collections::BTreeSet<String>,
    /// prop 域 cyclic 标记——subst 调用方查验后按声明 IACVT 处置。
    prop_cyclic: bool,
}

impl Default for AttrCycleGuards {
    fn default() -> Self {
        Self::new()
    }
}

impl AttrCycleGuards {
    /// 新 guard（空栈、无声明属性、无环标记）。
    pub fn new() -> Self {
        Self {
            attr_stack: Vec::new(),
            prop: None,
            cyclic_attrs: std::collections::BTreeSet::new(),
            prop_cyclic: false,
        }
    }

    /// 声明替换起点：设置声明属性名并重置环状态（guard 生命周期＝单条
    /// 声明的 property replacement；跨声明不得携带标记）。
    pub fn set_declaration_prop(&mut self, prop: &str) {
        self.prop = if prop.is_empty() {
            None
        } else {
            Some(prop.to_ascii_lowercase())
        };
        self.attr_stack.clear();
        self.cyclic_attrs.clear();
        self.prop_cyclic = false;
    }

    /// 本声明属性是否已判环（subst 调用方按 IACVT 丢声明处置）。
    pub fn declaration_prop_is_cyclic(&self) -> bool {
        self.prop_cyclic
    }

    /// 环标记：`name` 撞活跃 guard——栈顶到匹配名的区间全部标 cyclic
    ///（栈保持不动：hit 层不 push、各层 pop 对称，区间内层靠 cyclic 持久
    /// 标记短路；`name` 不在栈（已标重遇）时只标记自身）。
    fn mark_cycle_from(&mut self, name: &str) {
        self.cyclic_attrs.insert(name.to_string());
        for top in self.attr_stack.iter().rev() {
            let matched = top == name;
            self.cyclic_attrs.insert(top.clone());
            if matched {
                break;
            }
        }
    }
}

/// 值内首个 var()/env() 引用的 custom property 名（词边界扫描、字符串字
/// 面内不识别——`rename_substitution_words` 同状态机只读形；attr 材料
/// 环边判定的引用名提取）。
fn first_var_ref(value: &str) -> Option<&str> {
    let lower = value.to_ascii_lowercase();
    let mut in_string: Option<char> = None;
    let mut chars = value.char_indices().peekable();
    while let Some((pos, ch)) = chars.next() {
        if let Some(q) = in_string {
            if ch == '\\' {
                if let Some(&(_, esc)) = chars.peek() {
                    let _ = esc;
                    chars.next();
                }
            } else if ch == q {
                in_string = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_string = Some(ch);
            continue;
        }
        if !attr_word_boundary(value, pos) || (!lower[pos..].starts_with("var(") && !lower[pos..].starts_with("env(")) {
            continue;
        }
        let mut j = pos + 4;
        while matches!(value[j..].chars().next(), Some(c) if c.is_whitespace()) {
            j += 1;
        }
        let rest = &value[j..];
        let end = rest
            .find(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(rest.len());
        let name = &rest[..end];
        if name.starts_with("--") {
            return Some(name);
        }
    }
    None
}

/// [`eval_attr_call`] 强制 fallback 变体（`Mode::FallbackForced` 臂）：跳过
/// 型别匹配直接落 fallback 判定——属性缺失/型不合/产物无效三态统一走
/// fallback（无 fallback 调用 → `None`＝IACVT，调用方丢整条声明）。
fn eval_attr_call_impl(
    call: &AttrCall,
    reader: &dyn Fn(&str) -> Option<String>,
    force_fallback: bool,
    guards: &mut AttrCycleGuards,
) -> Option<String> {
    // 名/型位替换形：在场查名与型别解析都依赖 var 代入——延迟（写面
    // IACVT 同旧径；var 代入后重裁/操作数通道重试）。
    if call.head_substitution {
        return None;
    }
    // 材料域 guard（css-values-5 §8.7.1 step 6 ＋ Appendix A substitution
    // context）：撞活跃 attr 名（直接重引）或已标 cyclic（持久标记）→ 环
    // 区间标 cyclic、材料域失效——FAILURE 路径走 fallback 重选（attr-cycle
    // 14/17/28/29 形）；未撞则压栈建立本调用材料域。
    // <https://drafts.csswg.org/css-values-5/#attr-cycles>
    let name_lc = call.name.to_ascii_lowercase();
    let hit_cycle = guards.attr_stack.contains(&name_lc) || guards.cyclic_attrs.contains(&name_lc);
    if hit_cycle {
        guards.mark_cycle_from(&name_lc);
    } else {
        guards.attr_stack.push(name_lc.clone());
    }
    let raw = if hit_cycle { None } else { reader(&call.name) };
    let resolved = if force_fallback {
        None
    } else {
        match raw {
            None => None,
            Some(raw) => match &call.type_sel {
                // 缺省字符串型：原文带引号（content `abc` → `"abc"` 语料钉面）。
                // step 5 字面形态——材料不替换不递归（attr-cycle 136/145
                // 裸 attr() 串化形钉面：var()/attr() 词在串化产物中保留）。
                AttrTypeSelector::DefaultString => {
                    Some(format!("\"{}\"", raw.replace('\\', "\\\\").replace('"', "\\\"")))
                }
                AttrTypeSelector::Unit(u) => {
                    // `<attr-unit>`：值按 number 解析，单位须为已知 CSS 单
                    // 位/%——未知单位触发 fallback（css-values-5
                    // §attr-notations `<attr-type>`；语料 `attr(data-foo xx,
                    // 3px)`→3px 钉面）。
                    // <https://drafts.csswg.org/css-values-5/#attr-notations>
                    if !is_known_css_unit(u) {
                        None
                    } else {
                        raw.trim()
                            .parse::<f64>()
                            .ok()
                            .map(|n| format!("{}{}", format_number_6dp(n), u))
                    }
                }
                AttrTypeSelector::Syntax(syn) => {
                    // step 6：材料先替换后按 <syntax> 解析。材料含 attr()
                    // 嵌套 → 同 guard 域递归替换（内层撞活跃 attr 名 → 环
                    // 区间标 cyclic、内层调用走各自 fallback）；递归后本名
                    // 被标 cyclic（嵌套环标记持久传播）→ 材料失效——外层
                    // fallback 胜（attr-cycle 17 链式环逐层 fallback、29
                    // 双 attr 自引形）。
                    // <https://drafts.csswg.org/css-values-5/#attr-cycles>
                    let substituted = if has_attr_word(&raw) {
                        // 材料内嵌调用 IACVT（无 fallback）→ 材料失效。
                        substitute_attr_values_impl(&raw, reader, Mode::Strict, guards)
                            .map(|(cow, _, _)| cow.into_owned())
                    } else {
                        Some(raw)
                    };
                    // 材料环收尾：嵌套替换已把本名标 cyclic → 材料失效。
                    let substituted = substituted.filter(|_| !guards.cyclic_attrs.contains(&name_lc));
                    match substituted {
                        None => None,
                        Some(material) => {
                            // attr→var 环边（Appendix A `«"property", name»`
                            // guard）：材料引用本声明属性 → prop 域标 cyclic
                            //（声明 IACVT——fallback 不救，subst 调用方收口）
                            // ＋材料失效走 attr 级 fallback（prop 级由调用方
                            // 覆盖）。非本声明引用 → 材料透传交 4.5 var 站
                            // 接力（typed 型别解析对替换词文本失败 → fallback
                            // 胜——attr-cycle 20 形）。
                            // <https://drafts.csswg.org/css-values-5/#attr-cycles>
                            let cyclic_var = first_var_ref(&material)
                                .is_some_and(|var_name| guards.prop.as_deref() == Some(&var_name.to_ascii_lowercase()));
                            if cyclic_var {
                                guards.prop_cyclic = true;
                                None
                            } else {
                                match_syntax(syn, &material)
                            }
                        }
                    }
                }
                AttrTypeSelector::Keyword(syn) => match_syntax_strict(syn, &raw),
            },
        }
    };
    if !hit_cycle {
        guards.attr_stack.pop();
    }
    // cyclic 材料域失效 → FAILURE 路径（fallback 重选——attr 域环只杀材料；
    // prop 域由 declaration_prop_is_cyclic 收口覆盖）。
    match resolved {
        Some(v) => Some(v),
        None => match call.fallback.as_deref() {
            None => None,
            // 缺席/型不合落回退：回退含替换函数 → 延迟（写面 IACVT 同旧
            // 径——不透传残 var 毒化写面；操作数通道由原文 var 代入后重
            // 试语义等价）。
            Some(fb) if tok_contains_substitution(fb) => None,
            Some(fb) => {
                // fallback 含 attr() 嵌套 → 同 guard 域递归替换（attr-cycle
                // 16 fallback attr(data-bar)、6 fallback attr(data-bar
                // type(*)) 形——后者材料 var 引用本声明属性 → prop 域环、
                // 递归 IACVT → 整体 None）；fallback 域内嵌调用自身
                // IACVT → 整体 None（无二次 fallback）。
                // <https://drafts.csswg.org/css-values-5/#attr-cycles>
                let fb_resolved = if has_attr_word(fb) {
                    match substitute_attr_values_impl(fb, reader, Mode::Strict, guards) {
                        Some((cow, _, _)) => cow.into_owned(),
                        None => return None,
                    }
                } else {
                    fb.to_string()
                };
                fallback_value(&call.type_sel, &fb_resolved)
            }
        },
    }
}

/// fallback 按声明型别解析（css-values-5 §attr-notations：fallback 与属性
/// 值同型解析）。型别特例：
/// - 缺省字符串 / 裸关键字别名（`type(invalid), 10px`）→ 原文透传；
/// - 单位型（`attr(non-existent px, 3px)`）→ 裸数字归一 number+unit、
///   量纲 token 原文、其余拒；
/// - 维度型（length/percentage/angle/time/frequency）拒 numberish（裸数字
///   /number-calc 非维度 → `None`（IACVT）——语料 `type(<length>), 30`/
///   `type(<length>), calc(10 + 20)`/`type(<angle>), calc(10 + 20)` invalid
///   面钉）；其余原文透传——合法形本就同型（`type(<percentage>), 10px`），
///   不合形（`type(<angle>), italic`、嵌套 attr）交 cascade 按属性值文法
///   裁决（解析失败与 IACVT 同为 unset 语义；语料 `type(<custom-ident>),
///   3px` 钉面）。
fn fallback_value(type_sel: &AttrTypeSelector, fb: &str) -> Option<String> {
    let fbt = fb.trim();
    if fbt.is_empty() {
        // 空 fallback 语料形 `attr(data-foo,)`——替换空串维持既有行为。
        return Some(String::new());
    }
    match type_sel {
        AttrTypeSelector::DefaultString => Some(fb.to_string()),
        AttrTypeSelector::Syntax(AttrSyntax::Ident(_)) | AttrTypeSelector::Keyword(AttrSyntax::Ident(_)) => {
            Some(fb.to_string())
        }
        AttrTypeSelector::Unit(u) => {
            if let Ok(n) = fbt.parse::<f64>() {
                Some(format!("{}{}", format_number_6dp(n), u))
            } else if is_dimension_token(fbt) {
                Some(fb.to_string())
            } else {
                None
            }
        }
        AttrTypeSelector::Syntax(syn) | AttrTypeSelector::Keyword(syn) => {
            if syntax_all_dimension(syn) && is_numberish_token(fbt) {
                None
            } else {
                Some(fb.to_string())
            }
        }
    }
}

/// 维度型判定（fallback numberish 拒收面）：Union/乘数递归——Union 须全
/// 分量为维度才拒（numberish fallback 命中任一非维度分量即合法，如
/// `type(<length> | <number>), 30`）。
fn syntax_all_dimension(syn: &AttrSyntax) -> bool {
    match syn {
        AttrSyntax::Length | AttrSyntax::Percentage | AttrSyntax::Angle | AttrSyntax::Time | AttrSyntax::Frequency => {
            true
        }
        AttrSyntax::Union(list) => !list.is_empty() && list.iter().all(syntax_all_dimension),
        AttrSyntax::OneOrMore(base) => syntax_all_dimension(base),
        _ => false,
    }
}

/// numberish token 判定：裸 f64 或可折叠为纯 number 的 math 函数
///（`30` / `calc(10 + 20)`——语料 fallback 拒收双形）。
fn is_numberish_token(v: &str) -> bool {
    v.parse::<f64>().is_ok() || fold_math_value(v, super::serialize_math::MathFoldKind::Number).is_some()
}

/// 量纲 token 形判定（`<number>` 后接字母单位或 `%`——`3px`/`50%`；单位
/// 合法性不在本层裁——语料未知单位 `xx` fallback `3px` 原文钉面）。
fn is_dimension_token(v: &str) -> bool {
    let t = v.trim();
    let mut split = t.char_indices();
    let mut num_end = 0usize;
    for (idx, ch) in split.by_ref() {
        match ch {
            '0'..='9' | '.' | '+' | '-' | 'e' | 'E' => num_end = idx + ch.len_utf8(),
            _ => break,
        }
    }
    let (num, unit) = t.split_at(num_end);
    num.parse::<f64>().is_ok() && !unit.is_empty() && (unit == "%" || unit.bytes().all(|b| b.is_ascii_alphabetic()))
}

/// CSSOM serialize-a-number 口径私有副本（serialize_math 同实现——最多
/// 6 位小数、去尾零、`-0` 归 `0`；单位简写拼接专用）。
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

/// 值内全部 attr() 调用替换（§attr-notations compute 期文本级替换——random
/// 替换器同构）。字符串字面内函数名不识别；调用未闭合按 EOF 恢复跨度。
///
/// 返回：
/// - 无 attr 调用 → 借用原文（零分配快路径）；
/// - 全调用可解析 → 替换文本；
/// - 文法 invalid / 延迟形残 attr / 任一调用 IACVT（属性缺失或型不合且
///   无 fallback）→ `None`（上层按声明丢弃语义处置——IACVT）。
pub fn substitute_attr_values<'a>(value: &'a str, reader: &dyn Fn(&str) -> Option<String>) -> Option<Cow<'a, str>> {
    substitute_attr_values_checked(value, reader).map(|(v, _)| v)
}

/// 替换产物 url 判定（css-values-5 §attr security 的污染源甄别）：替换片
/// 段携带可取 URL——`url(` token 或带 scheme 的裸/引号 url 字符串——为真。
/// 渐变/颜色等本地构造图源为假（attr(type(<image>)) + gradient 语料钉面）。
fn replaced_fragment_is_url(value: &str) -> bool {
    let t = value.trim();
    let lower = t.to_ascii_lowercase();
    if lower.contains("url(") {
        return true;
    }
    // 剥一层匹配引号后看 scheme（image-set(attr(data-foo)) 字符串形态）。
    let b = t.as_bytes();
    let bare = if b.len() >= 2 && (b[0] == b'"' || b[0] == b'\'') && b[b.len() - 1] == b[0] {
        &t[1..t.len() - 1]
    } else {
        t
    };
    let bare = bare.trim();
    bare.starts_with("http://")
        || bare.starts_with("https://")
        || bare.starts_with("data:")
        || bare.starts_with("blob:")
        || bare.starts_with("ftp://")
        || bare.starts_with("file://")
        || bare.starts_with("//")
}

/// [`substitute_attr_values`] 带污染标记变体：第二返回值＝任一替换片段
/// 携带 url（css-values-5 §attr security——取 URL 属性遇污染替换 → 上层
/// 判声明 invalid）。<https://drafts.csswg.org/css-values-5/#attr-security>
pub fn substitute_attr_values_checked<'a>(
    value: &'a str,
    reader: &dyn Fn(&str) -> Option<String>,
) -> Option<(Cow<'a, str>, bool)> {
    let mut guards = AttrCycleGuards::new();
    substitute_attr_values_impl(value, reader, Mode::Strict, &mut guards).map(|(v, t, _)| (v, t))
}

/// [`substitute_attr_values_checked`] 的 fallback 强制变体（4.75 站 oracle
/// 重试臂）：首趟替换产物对属性无效时，各调用跳过型别匹配直接取 fallback
///——`type(*), anim` 产物 `attr(` → `anim`（css-values-5 §attr：产物无效
/// fallback 胜）；调用无 fallback → 整值 IACVT。deferred 形同 Strict 拒
///（Strict 模式语义——写面/后置站无延迟形）。
/// <https://drafts.csswg.org/css-values-5/#attr-notations>
pub fn substitute_attr_values_fallback_forced<'a>(
    value: &'a str,
    reader: &dyn Fn(&str) -> Option<String>,
) -> Option<Cow<'a, str>> {
    let mut guards = AttrCycleGuards::new();
    substitute_attr_values_impl(value, reader, Mode::FallbackForced, &mut guards).map(|(v, _, _)| v)
}

/// [`substitute_attr_values_checked`] 函数求值域宽松变体（k127）：Syntax
/// 型别 attr() 调用属性值含替换函数词（var()/env()/attr()）→ splice 属性
/// 值原文、文法裁决延迟——css-values-5 §8.7.1 step 6 `type()` 形属性值
/// 先替换后查文法（`type(<length>)` 属性值 "var(--x)" 直查即拒 → 函数域
/// 误 IACVT）；var()/attr() 续解由调用方不动点循环承担，typed result 由
/// returns 强制收口。`number`/`<attr-unit>` 形不替换（step 4）、
/// `raw-string`/缺省形字面（step 5）、fallback 域语义均同 Strict。
/// <https://drafts.csswg.org/css-values-5/#attr-notations>
pub fn substitute_attr_values_fn_domain<'a>(
    value: &'a str,
    reader: &dyn Fn(&str) -> Option<String>,
) -> Option<(Cow<'a, str>, bool)> {
    let mut guards = AttrCycleGuards::new();
    substitute_attr_values_impl(value, reader, Mode::FnDomain, &mut guards).map(|(v, t, _)| (v, t))
}

/// [`substitute_attr_values_checked`] 的延迟形容错变体：实参含 var()/env()
/// 的 attr() 调用（`parse_attr_call` deferred 形）不求值不拒——调用原文保留
///（var 代入后由级联后置 attr 重裁站重评）；其余调用（具体形）同
/// [`substitute_attr_values_checked`] 文法裁决 + 求值。全部调用 deferred /
/// 无真替换 → `Cow::Borrowed` 原文保留（调用方不得丢声明）。第三返回值 =
/// 各延迟调用在扫描序上的 parse 实参部数（结构冻结档案，供
/// [`substitute_attr_values_readjudicate`] 复检）。
/// <https://drafts.csswg.org/css-values-5/#attr-notations>
pub fn substitute_attr_values_deferring<'a>(
    value: &'a str,
    reader: &dyn Fn(&str) -> Option<String>,
) -> Option<(Cow<'a, str>, bool, Vec<usize>)> {
    let mut guards = AttrCycleGuards::new();
    substitute_attr_values_impl(value, reader, Mode::Defer, &mut guards)
}

/// [`substitute_attr_values_deferring`] 的环检测变体（k278）：调用方跨多条
/// 声明复用同一 [`AttrCycleGuards`]——每声明替换前按 [`AttrCycleGuards::
/// set_declaration_prop`] 设置声明属性名（重置环状态），替换后按
/// [`AttrCycleGuards::declaration_prop_is_cyclic`] 查验 prop 域环标记（true
/// → 声明 IACVT）。其余语义同 deferring 形。
/// <https://drafts.csswg.org/css-values-5/#attr-cycles>
pub fn substitute_attr_values_deferring_guarded<'a>(
    value: &'a str,
    reader: &dyn Fn(&str) -> Option<String>,
    guards: &mut AttrCycleGuards,
) -> Option<(Cow<'a, str>, bool, Vec<usize>)> {
    substitute_attr_values_impl(value, reader, Mode::Defer, guards)
}

/// 延迟形重裁变体（var 代入后）：按 [`substitute_attr_values_deferring`
/// 记录的实参部数档案逐调用结构冻结——第 i 个 attr 调用 re-parse 部数 ≠
/// 档案 → IACVT（substitution 不得新增实参分隔）；档案外调用（var 代入
/// 自 custom property 值注入的 attr 文本等）不受约束按严格语义求值。
/// 调用序对齐假设：var 代入不改 attr( token 相对序（var 值含 attr( 文本
/// 的注入形档案失配——保守向误拒，FIXME 随 corpus 扩面再定档案键）。
/// <https://drafts.csswg.org/css-values-5/#attr-notations>
pub fn substitute_attr_values_readjudicate<'a>(
    value: &'a str,
    reader: &dyn Fn(&str) -> Option<String>,
    expected_parts: &[usize],
) -> Option<(Cow<'a, str>, bool)> {
    let mut guards = AttrCycleGuards::new();
    substitute_attr_values_impl(value, reader, Mode::Readjudicate(expected_parts), &mut guards).map(|(v, t, _)| (v, t))
}

/// k151：值尾帧链尾注提取（css-parser mixins.rs `append_attr_frame_marker`
/// 写入形——`/* zwmx{n[,m…] */`，尾注释器显示态含两侧空格；容忍紧凑形）。
/// 返回展开链（内层实例序号在前），无尾注 → None。
/// <https://drafts.csswg.org/css-mixins-1/#mixin-arguments>
pub fn mixin_attr_chain(value: &str) -> Option<Vec<u32>> {
    let open = value.rfind("/*")?;
    let body = &value[open + 2..];
    let close = body.find("*/")?;
    let body = body[..close].trim();
    let rest = body.strip_prefix("zwmx")?;
    if rest.is_empty() {
        return None;
    }
    let mut chain = Vec::new();
    for seg in rest.split(',') {
        let seg = seg.trim();
        if seg.is_empty() || !seg.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        chain.push(seg.parse::<u32>().ok()?);
    }
    Some(chain)
}

/// k151：剥离值尾帧链尾注（[`mixin_attr_chain`] 命中形）——尾注是站间信道
/// 非值文本，替换完成后不得流入级联/文法门。无尾注恒等返回。
pub fn strip_mixin_attr_marker(value: &str) -> Cow<'_, str> {
    match mixin_attr_chain(value) {
        Some(_) => {
            let open = value.rfind("/*").expect("chain hit implies open");
            Cow::Owned(value[..open].trim_end().to_string())
        }
        None => Cow::Borrowed(value),
    }
}

/// k151：文本内 var()/env() 首实参 dashed-ident 引用按回调改名（mixins.rs
/// `rename_var_env_refs` 的 compute 期镜像——帧键改名、非帧键回落）。仅函数
/// 实参位 Ident；字符串字面内不识别（同代名词站口径）。
fn rename_substitution_words<'a>(value: &'a str, rename: &dyn Fn(&str) -> Option<String>) -> Cow<'a, str> {
    let lower = value.to_ascii_lowercase();
    let mut out = String::new();
    let mut last = 0usize;
    let mut changed = false;
    let mut in_string: Option<char> = None;
    let mut i = 0usize;
    while i < value.len() {
        let ch = value[i..].chars().next().expect("char boundary");
        if let Some(q) = in_string {
            if ch == '\\' {
                i += ch.len_utf8();
                if let Some(next) = value[i..].chars().next() {
                    i += next.len_utf8();
                }
            } else {
                if ch == q {
                    in_string = None;
                }
                i += ch.len_utf8();
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_string = Some(ch);
            i += ch.len_utf8();
            continue;
        }
        if !attr_word_boundary(&lower, i) || (!lower[i..].starts_with("var(") && !lower[i..].starts_with("env(")) {
            i += ch.len_utf8();
            continue;
        }
        let mut j = i + 4;
        while matches!(value[j..].chars().next(), Some(c) if c.is_whitespace()) {
            j += 1;
        }
        let rest = &value[j..];
        let ident_end = rest
            .find(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(rest.len());
        let name = &rest[..ident_end];
        if name.starts_with("--") {
            if let Some(new) = rename(name) {
                out.push_str(&value[last..j]);
                out.push_str(&new);
                last = j + ident_end;
                changed = true;
            }
        }
        i = j + ident_end.max(1);
    }
    if !changed {
        return Cow::Borrowed(value);
    }
    out.push_str(&value[last..]);
    Cow::Owned(out)
}

/// [`substitute_attr_values_deferring`] 的 mixin 帧域变体（k151）：带帧尾注
/// 展开声明的 pre-cascade 站通道——实参替换形延迟同 Defer；Syntax 型别调用
/// 属性值含替换函数词 → splice 属性值原文（帧改名回调先行）＋文法裁决延迟
///（spec 续解由调用方先置值走 4.5 var 站承担）。其余同 Strict 求值。
/// <https://drafts.csswg.org/css-values-5/#attr-notations>
pub fn substitute_attr_values_mixin<'a>(
    value: &'a str,
    reader: &dyn Fn(&str) -> Option<String>,
    rename: &dyn Fn(&str) -> Option<String>,
) -> Option<(Cow<'a, str>, bool, Vec<usize>)> {
    let mut guards = AttrCycleGuards::new();
    substitute_attr_values_impl(value, reader, Mode::Mixin(rename), &mut guards)
}

enum Mode<'m> {
    /// 写面/后置站：deferred 即 IACVT。
    Strict,
    /// 函数求值域（k127）：Syntax 型别调用属性值含替换函数词 → splice 属性
    /// 值原文（文法裁决延迟，见 [`substitute_attr_values_fn_domain`]）。
    /// 其余形同 Strict。
    FnDomain,
    /// 预级联站：deferred 原文保留 + 档案部数（第三返回值承载）。
    Defer,
    /// var 代入后重裁：档案部数结构冻结 + 严格求值。
    Readjudicate(&'m [usize]),
    /// k151 mixin 帧 expand 域（style-system pre-cascade attr 站——带帧尾注
    /// 的展开声明）：Defer 的实参替换形延迟语义 ＋ FnDomain 的 Syntax 型别
    /// 属性值 splice 臂；splice 片段先经帧改名回调改写 var()/env() 引用
    ///（css-mixins-1 §mixin-args：attr() 代入产物续解见 mixin 参数作用域）。
    /// 回调参数＝引用原名，返回 Some(帧改名) / None（非帧键不改）。
    /// <https://drafts.csswg.org/css-values-5/#attr-notations>
    Mixin(&'m dyn Fn(&str) -> Option<String>),
    /// 替换产物无效后的 fallback 强制臂（4.75 站 oracle 重试）：各调用跳过
    /// 型别匹配直接取 fallback（无 fallback 调用 → 整值 IACVT）。css-values-5
    /// §attr：替换产物对属性无效时 fallback 胜（语料 animation-name
    /// `type(*), anim` 产物 `attr(` → `anim` 钉面）。
    /// <https://drafts.csswg.org/css-values-5/#attr-notations>
    FallbackForced,
}

fn substitute_attr_values_impl<'a>(
    value: &'a str,
    reader: &dyn Fn(&str) -> Option<String>,
    mode: Mode<'_>,
    guards: &mut AttrCycleGuards,
) -> Option<(Cow<'a, str>, bool, Vec<usize>)> {
    if !has_attr_word(value) {
        return Some((Cow::Borrowed(value), false, Vec::new()));
    }
    let lower = value.to_ascii_lowercase();
    let mut out = String::with_capacity(value.len());
    let mut last = 0usize;
    let mut replaced = false;
    let mut tainted = false;
    let mut deferred_parts: Vec<usize> = Vec::new();
    let mut in_string: Option<char> = None;
    let mut call_ordinal = 0usize;
    let mut chars = value.char_indices().peekable();
    while let Some((pos, ch)) = chars.next() {
        if let Some(q) = in_string {
            if ch == '\\' {
                if let Some(&(_, esc)) = chars.peek() {
                    let _ = esc;
                    chars.next();
                }
            } else if ch == q {
                in_string = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_string = Some(ch);
            continue;
        }
        if !attr_word_boundary(value, pos) || !lower[pos..].starts_with("attr(") {
            continue;
        }
        let open_abs = pos + 4;
        // 未闭合消费至值尾（css-syntax-3 EOF 恢复）＋尾残片剥除（刀 k298，
        // 共享 [`strip_eof_tail_debris`]）——替换主链与 scan_attr_calls
        // 同口径，残片保留会使 :文法裁决 `.ok()?` 整值 None（59/60/61 形）。
        // <https://drafts.csswg.org/css-syntax-3/#consume-a-function>
        let (inner_end, span_end) = match match_paren(&lower, open_abs) {
            Some(c) => (c, c + 1),
            None => (strip_eof_tail_debris(value, open_abs), value.len()),
        };
        // 单遍：文法裁决 + 求值（任一 invalid / IACVT → 整值 None）。
        let call = parse_attr_call(&value[open_abs + 1..inner_end]).ok()?;
        let ordinal = call_ordinal;
        call_ordinal += 1;
        match mode {
            Mode::Strict | Mode::FnDomain | Mode::FallbackForced => {}
            Mode::Defer | Mode::Mixin(_) => {
                if call.has_substitution {
                    // 延迟形：原文保留（last 不推进，span 由下轮/收尾拷贝
                    // ——嵌套具体 attr 调用仍会被扫描替换，替换序递归语义）
                    // + 档案 parse 部数。
                    deferred_parts.push(call.arg_parts);
                    continue;
                }
            }
            Mode::Readjudicate(expected_parts) => {
                if let Some(&exp) = expected_parts.get(ordinal) {
                    if call.arg_parts != exp {
                        // 结构冻结违反：substitution 新增/移除实参分隔
                        //（argument-grammar sub8 形）→ 整值 IACVT。
                        return None;
                    }
                }
            }
        }
        // k127 函数求值域宽松臂：Syntax 型别调用属性值含替换函数词 →
        // splice 属性值原文、文法裁决延迟（css-values-5 §8.7.1 step 6——
        // `type()` 形属性值先替换后查文法：`type(<length>)` 属性值
        // "var(--x)" 直查即拒 → 函数域误 IACVT；`number`/`<attr-unit>` 形
        // 不替换（step 4）、`raw-string`/缺省形字面（step 5），均不走本臂）。
        // var()/attr() 续解由调用方不动点循环承担；typed result 由 returns
        // 强制收口；untyped 域型别终裁缺位（FIXME——判据域无此形）。
        if matches!(mode, Mode::FnDomain | Mode::Mixin(_))
            && !call.head_substitution
            && matches!(call.type_sel, AttrTypeSelector::Syntax(_))
        {
            if let Some(raw) = reader(&call.name).filter(|v| tok_contains_substitution(v)) {
                out.push_str(&value[last..pos]);
                // k151 Mixin 臂：splice 片段（属性值原文）内 var()/env() 引用
                // 经帧改名回调改写（帧键 → 实例卫生名，元素级解析经改名绑定；
                // 非帧键回落原名＝元素级直解）——spec 续解序（attr 代入产物
                // 仍走替换站循环）由调用方 pre-cascade 先置＋4.5 var 站承担。
                if let Mode::Mixin(rename) = mode {
                    out.push_str(&rename_substitution_words(raw.trim(), rename));
                } else {
                    out.push_str(raw.trim());
                }
                last = span_end;
                replaced = true;
                tainted |= replaced_fragment_is_url(&raw);
                while chars.peek().is_some_and(|&(p, _)| p < span_end) {
                    chars.next();
                }
                continue;
            }
        }
        let cyclic_before = guards.cyclic_attrs.len();
        let repl = match eval_attr_call_impl(&call, reader, matches!(mode, Mode::FallbackForced), guards) {
            Some(r) => r,
            None => {
                // k278：if() 域内调用的 attr 域环失效不裁整值——调用原文
                // 保留交 4.76 if 站条件/支路通道（css-values-5 Appendix A
                // substitution context：条件内 attr() 属 style-query 域，环
                // 失效＝条件假走 else 支路；value 级整值 IACVT 会吞支路——
                // if-cycle #28 判例）。prop 域环边（材料 var 引用声明属性
                // ——guard «"property", name»）与非环失效（属性缺席/型不
                // 合）维持整值 None。
                // <https://drafts.csswg.org/css-values-5/#attr-cycles>
                let cycle_failure = guards.cyclic_attrs.len() > cyclic_before
                    || guards.cyclic_attrs.contains(&call.name.to_ascii_lowercase());
                if cycle_failure && pos_inside_if_call(value, &lower, pos) {
                    out.push_str(&value[last..pos]);
                    out.push_str(&value[pos..span_end]);
                    last = span_end;
                    replaced = true;
                    while chars.peek().is_some_and(|&(p, _)| p < span_end) {
                        chars.next();
                    }
                    continue;
                }
                return None;
            }
        };
        out.push_str(&value[last..pos]);
        out.push_str(&repl);
        last = span_end;
        replaced = true;
        tainted |= replaced_fragment_is_url(&repl);
        while chars.peek().is_some_and(|&(p, _)| p < span_end) {
            chars.next();
        }
    }
    if !replaced {
        // 词假阳（字面内 attr( 等）——值不变。
        return Some((Cow::Borrowed(value), false, deferred_parts));
    }
    out.push_str(&value[last..]);
    Some((Cow::Owned(out), tainted, deferred_parts))
}

/// 取 URL 属性清单（css-values-5 §attr security：替换产物携带 url 时声明
/// invalid 的属性面——`background`/`background-image`/`border-image`/
/// `list-style-image`/`cursor`）。
pub fn attr_target_fetches_url(prop: &str) -> bool {
    matches!(
        prop.to_ascii_lowercase().as_str(),
        "background" | "background-image" | "border-image" | "list-style-image" | "cursor"
    )
}

/// 顶层 token 切分（空白分隔、括号平衡感知——`type(<length> | bold)` 单
/// token；注释已剥）。
fn split_top_tokens(head: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut cur = String::new();
    for c in head.chars() {
        match c {
            '(' => {
                depth += 1;
                cur.push('(');
            }
            ')' => {
                depth = depth.saturating_sub(1);
                cur.push(')');
            }
            ' ' | '\t' | '\n' | '\r' | '\x0c' if depth == 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// 注释剥除 + 空白归一（css-syntax-3 §4.4 注释等价空白——`attr(data-foo
/// /*t*/, 3px)` 形容忍；未闭合注释消费至尾）。
fn strip_comments_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '/' && s[i..].starts_with("/*") {
            match s[i + 2..].find("*/") {
                Some(end) => {
                    let skip_until = i + 2 + end + 2;
                    while chars.peek().is_some_and(|&(p, _)| p < skip_until) {
                        chars.next();
                    }
                    out.push(' ');
                    continue;
                }
                None => break,
            }
        }
        if c.is_ascii_whitespace() {
            out.push(' ');
            continue;
        }
        out.push(c);
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reader_missing(_name: &str) -> Option<String> {
        None
    }

    #[test]
    fn substitute_deferring_keeps_var_forms() {
        // 延迟形（实参含 var()/env()）：不求值不拒——原文保留，交 var 代入后
        // 的级联后置重裁站。
        let r = |n: &str| if n == "data-foo" { Some("10".into()) } else { None };
        let (v, t, parts) = substitute_attr_values_deferring("attr(var(--x))", &r).unwrap();
        assert_eq!((v.as_ref(), t, parts), ("attr(var(--x))", false, vec![1]));
        let (_, _, parts) = substitute_attr_values_deferring("attr(var(--x) type(<number>))", &r).unwrap();
        assert_eq!(parts, vec![1]);
        let (_, _, parts) = substitute_attr_values_deferring("attr(data-foo var(--t))", &r).unwrap();
        assert_eq!(parts, vec![1]);
        // 声明自带 fallback 槽（attr(var(--x), 10) 语料 sub2 形）→ 部数 2。
        let (_, _, parts) = substitute_attr_values_deferring("attr(var(--x), 10)", &r).unwrap();
        assert_eq!(parts, vec![2]);
        // env() 同口径。
        let (v, _, _) = substitute_attr_values_deferring("attr(env(--x))", &r).unwrap();
        assert_eq!(v, "attr(env(--x))");
        // 混合形：具体调用照常替换，延迟调用原文保留。
        let (v, _, parts) = substitute_attr_values_deferring("attr(data-foo number) attr(var(--x))", &r).unwrap();
        assert_eq!((v.as_ref(), parts), ("10 attr(var(--x))", vec![1]));
        // 具体形 IACVT（reader miss 无 fallback）仍整值拒——延迟容错不豁免
        // 文法 invalid。
        assert!(substitute_attr_values_deferring("attr(data-bar number)", &r).is_none());
        assert!(substitute_attr_values_deferring("attr(!)", &r).is_none());
        // 对照：严格变体对延迟形整值拒（写面/后置站语义）。
        assert!(substitute_attr_values_checked("attr(var(--x))", &r).is_none());
    }

    #[test]
    fn readjudicate_freezes_argument_structure() {
        // 结构冻结（argument-grammar sub8 形）：声明无 fallback（部数 1）、
        // var 代入产出 fallback（re-parse 部数 2）→ IACVT。
        let r = |n: &str| if n == "data-foo" { Some("10".into()) } else { None };
        // 声明 `attr(var(--x))` + --x: data-foo type(<number>), 10 → 代入后
        // 文本与 sub2（声明自带 fallback，部数 2）产物相同——冻结按档案
        // 区分：部数 1 拒、部数 2 放行求值 "10"。
        let substituted = "attr(data-foo type(<number>), 10)";
        assert!(substitute_attr_values_readjudicate(substituted, &r, &[1]).is_none());
        let (v, _) = substitute_attr_values_readjudicate(substituted, &r, &[2]).unwrap();
        assert_eq!(v, "10");
        // 档案吻合的合法代入（sub0 形）：部数 1 → 部数 1，求值。
        let (v, _) = substitute_attr_values_readjudicate("attr(data-foo type(<number>))", &r, &[1]).unwrap();
        assert_eq!(v, "10");
        // 档案外调用（var 代入自 custom property 值注入的 attr 文本）不受
        // 约束，按严格语义。
        let (v, _) = substitute_attr_values_readjudicate("attr(data-foo number)", &r, &[]).unwrap();
        assert_eq!(v, "10");
        // 文法 invalid 在重裁站照常拒。
        assert!(substitute_attr_values_readjudicate("attr(!)", &r, &[1]).is_none());
    }

    #[test]
    fn attr_grammar_matrix() {
        // 文法 valid 形（写面放行）。
        for v in [
            "attr(data-foo)",
            "attr(data-foo,)",
            "attr(data-foo, 3)",
            "attr(data-foo px)",
            "attr(data-foo %)",
            "attr(data-foo xx, 3px)",
            "attr(data-foo type(<length>))",
            "attr(data-foo type(<length>), red)",
            "attr(data-foo type(<length>), 42px)",
            "attr(data-foo type(<number> | lighter | bold), bold)",
            "attr(data-foo type(<color>), green)",
            "attr(data-foo type(<string>+))",
            "attr(data-foo type(*))",
            "attr(data-foo type(invalid | blue)",
            "attr(data-foo type(<length> | <percentage>)",
            // k298 EOF 恢复尾部边界残片形：cssText 串行化尾分号／规则块恢复
            // 吞并的 `}` 落进未闭 attr( 跨度——剥除后按语义尾裁节
            //（attr-all-types 59/60/61 EOF 形）。
            "attr(data-foo type(<color>);",
            "attr(data-foo type(<color>) }",
            "attr(data-foo type(invalid | blue);",
            "attr(data-foo type(<length> | <percentage>);",
            "attr(data-foo type(<color>);  ",
            "attr(data-foo raw-string)",
            "attr(data-foo number)",
            "attr(data-foo string)",
            "attr(non-existent, serif)",
            "attr(non-existent, inherit)",
            "attr(var(--x))",
            "attr(var(--x),)",
            "attr(var(--x), 10)",
            "attr(data-foo, calc(10s + 20s))",
            "attr(data-foo type(<color>)",
        ] {
            assert!(attr_calls_valid(v), "{v} 应 valid");
        }
        // 文法 invalid 形（写面拒）。
        for v in [
            "attr(!)",
            "attr(())",
            "attr()",
            "attr(data-foo &, 3px)",
            "attr(data-foo type(invalid |), 10px)",
            "attr(data-foo type(<invalid>)",
            // k298 残片形不洗白未知型别/实参文法——剥除后仍走节文法裁决。
            "attr(data-foo type(<invalid>);",
            "attr(data-foo type(<invalid>) }",
            "attr(a, b, c);",
            "attr(a, b, c)",
            "attr(data-foo px type(<length>))",
        ] {
            assert!(!attr_calls_valid(v), "{v} 应 invalid");
        }
    }

    #[test]
    fn attr_string_default_resolution() {
        // 缺省字符串型：带引号（content 语料钉面）。
        let r = |_n: &str| -> Option<String> { Some("abc".into()) };
        assert_eq!(substitute_attr_values("attr(data-foo)", &r).unwrap(), "\"abc\"");
        // 属性值含 attr( 文本原样引用（语料 `attr(` 值形——字面内不重扫）。
        let r2 = |_n: &str| -> Option<String> { Some("attr(".into()) };
        assert_eq!(substitute_attr_values("attr(data-foo)", &r2).unwrap(), "\"attr(\"");
        // 缺属性无 fallback → IACVT None。
        assert!(substitute_attr_values("attr(data-foo)", &reader_missing).is_none());
        // 缺属性有 fallback → fallback 文本。
        assert_eq!(
            substitute_attr_values("attr(non-existent, serif)", &reader_missing).unwrap(),
            "serif"
        );
        // CSS wide 关键字 fallback 原样透传。
        assert_eq!(
            substitute_attr_values("attr(non-existent, inherit)", &reader_missing).unwrap(),
            "inherit"
        );
        // 字符串字面内 attr( 不识别。
        let rs = |_n: &str| -> Option<String> { Some("x".into()) };
        assert_eq!(
            substitute_attr_values("content: \"attr(data-foo)\"", &rs).unwrap(),
            "content: \"attr(data-foo)\""
        );
    }

    #[test]
    fn attr_unit_shorthand_resolution() {
        let r = |_n: &str| -> Option<String> { Some("10".into()) };
        assert_eq!(substitute_attr_values("attr(data-foo px)", &r).unwrap(), "10px");
        assert_eq!(substitute_attr_values("attr(data-foo %)", &r).unwrap(), "10%");
        // 小数归一（serialize-a-number 口径）。
        let r2 = |_n: &str| -> Option<String> { Some("3.0".into()) };
        assert_eq!(substitute_attr_values("attr(data-foo px)", &r2).unwrap(), "3px");
        // 值非数字 → 型不合 → fallback。
        let rp = |_n: &str| -> Option<String> { Some("abc".into()) };
        assert_eq!(substitute_attr_values("attr(data-foo px, 3px)", &rp).unwrap(), "3px");
    }

    #[test]
    fn attr_syntax_math_fold() {
        // type(<number>) 数学形折叠（语料 calc(3 + 3) 钉面）。
        let r = |_n: &str| -> Option<String> { Some("calc(3 + 3)".into()) };
        let got = substitute_attr_values("attr(data-foo type(<number>))", &r).unwrap();
        assert!(got == "calc(6)" || got == "6", "{got}");
        // type(<length>) 数学形折叠（语料 calc(1px + 3px) 钉面）。
        let r2 = |_n: &str| -> Option<String> { Some("calc(1px + 3px)".into()) };
        let got2 = substitute_attr_values("attr(data-foo type(<length>))", &r2).unwrap();
        assert!(got2 == "calc(4px)" || got2 == "4px", "{got2}");
        // 裸长度透传。
        let r3 = |_n: &str| -> Option<String> { Some("10px".into()) };
        assert_eq!(
            substitute_attr_values("attr(data-foo type(<length>))", &r3).unwrap(),
            "10px"
        );
    }

    #[test]
    fn attr_bare_keyword_strict_and_fallback_forced() {
        // 裸关键字严格语义（css-values-5 §attr；语料 bare number
        // `calc(1 + 3)` invalid vs `type(<number>)` `calc(3 + 3)` 折 6 双钉
        // ——attr-all-types font-weight 行）。
        // https://drafts.csswg.org/css-values-5/#attr-notations
        let rc = |_n: &str| -> Option<String> { Some("calc(1 + 3)".into()) };
        assert!(substitute_attr_values("attr(data-foo number)", &rc).is_none());
        assert!(substitute_attr_values("attr(data-foo length)", &rc).is_none());
        assert!(substitute_attr_values("attr(data-foo angle)", &rc).is_none());
        // 裸关键字字面命中。
        let r10 = |_n: &str| -> Option<String> { Some("10".into()) };
        assert_eq!(substitute_attr_values("attr(data-foo number)", &r10).unwrap(), "10");
        // fallback 强制臂：首趟产物无效（type(*) 值 `attr(`）→ fallback 胜
        //（语料 animation-name `type(*), anim` 行）。
        let ra = |_n: &str| -> Option<String> { Some("attr(".into()) };
        assert_eq!(
            substitute_attr_values_fallback_forced("attr(data-foo type(*), anim)", &ra).unwrap(),
            "anim"
        );
        // 强制臂无 fallback → IACVT（整值丢声明语义）。
        assert!(substitute_attr_values_fallback_forced("attr(data-foo type(*))", &ra).is_none());
        // 未知单位 `<attr-unit>`：替换期触发 fallback（css-values-5
        // §attr-notations——单位非已知 CSS 单位即 fallback，语料
        // `attr(data-foo xx, 3px)` width 行 3px 钉面）；强制臂同值。
        assert_eq!(substitute_attr_values("attr(data-foo xx, 3px)", &r10).unwrap(), "3px");
        assert_eq!(
            substitute_attr_values_fallback_forced("attr(data-foo xx, 3px)", &r10).unwrap(),
            "3px"
        );
    }

    #[test]
    fn attr_fallback_and_union() {
        // 型不合 → fallback（语料 type(<color>), red 值 '10' 形）。
        let r = |_n: &str| -> Option<String> { Some("10".into()) };
        assert_eq!(
            substitute_attr_values("attr(data-foo type(<color>), red)", &r).unwrap(),
            "red"
        );
        // union ident 分量命中。
        let rb = |_n: &str| -> Option<String> { Some("blue".into()) };
        assert_eq!(
            substitute_attr_values("attr(data-foo type(invalid | blue))", &rb).unwrap(),
            "blue"
        );
        // custom-ident 拒 css-wide → fallback。
        let ri = |_n: &str| -> Option<String> { Some("initial".into()) };
        assert_eq!(
            substitute_attr_values("attr(data-foo type(<custom-ident>), anim-fallback)", &ri).unwrap(),
            "anim-fallback"
        );
        // 延迟形（var）→ None（compute 期 var 代入后重裁）。
        assert!(substitute_attr_values("attr(var(--x))", &r).is_none());
        // 混合替换：前后文保留。
        let rp = |_n: &str| -> Option<String> { Some("5".into()) };
        assert_eq!(
            substitute_attr_values("0 0 attr(data-foo px) 0", &rp).unwrap(),
            "0 0 5px 0"
        );
    }

    #[test]
    fn attr_multiplier_and_fallback_typing() {
        // 乘数须紧贴分量：`<length> +`（空白分隔）文法拒，`<length>+` 合法。
        assert!(!attr_calls_valid("attr(data-foo type(<length> +), 3px)"));
        assert!(attr_calls_valid("attr(data-foo type(<length>+), 3px)"));

        // fallback 型校验（css-values-5 §attr-notations）：number-calc/裸数字
        // 不合 <length> → IACVT；time-calc 折叠命中；ident/缺省型原文透传。
        let r = |n: &str| -> Option<String> {
            match n {
                "abc" => Some("abc".into()),
                "t" => Some("10m".into()),
                _ => None,
            }
        };
        assert!(substitute_attr_values("attr(abc type(<length>), calc(10 + 20))", &r).is_none());
        assert!(substitute_attr_values("attr(abc type(<length>), 30)", &r).is_none());
        assert!(substitute_attr_values("attr(t type(<time>), calc(10s + 20s))", &r).is_some());
        assert_eq!(
            substitute_attr_values("attr(abc type(invalid), 10px)", &r).unwrap(),
            "10px"
        );
        // 单位型 fallback：量纲 token 原文、裸数字归一 number+unit。
        assert_eq!(substitute_attr_values("attr(non-existent px, 3px)", &r).unwrap(), "3px");
        assert_eq!(substitute_attr_values("attr(non-existent px, 3)", &r).unwrap(), "3px");
        // 型不合且 fallback 亦不合 → IACVT（`attr(data-foo px)` 值 '10px' 非
        // 裸数字、无 fallback——语料 invalid 面钉）。
        assert!(substitute_attr_values("attr(abc px)", &r).is_none());

        // 维度型 fallback 原文透传面（语料钉）：percentage-for-10px（42）/
        // angle-for-italic（50）/ custom-ident-for-3px（cycle 11）不合型不拒——
        // 交 cascade 按属性值文法裁决。
        assert_eq!(
            substitute_attr_values("attr(abc type(<percentage>), 10px)", &r).unwrap(),
            "10px"
        );
        assert_eq!(
            substitute_attr_values("attr(abc type(<angle>), italic)", &r).unwrap(),
            "italic"
        );
        assert_eq!(
            substitute_attr_values("attr(t type(<custom-ident>), 3px)", &r).unwrap(),
            "3px"
        );
        // angle 维度型拒 number-calc（语料 156 钉面）。
        assert!(substitute_attr_values("attr(t type(<angle>), calc(10 + 20))", &r).is_none());
    }

    // ---- k278：attr() 环检测（css-values-5 Appendix A substitution
    // context——attr-cycle.html 十键直钉，subst 站 Defer 通道）----

    /// 表驱动 reader（attr 名 → 属性值，ASCII 大小写不敏感）。
    fn cycle_reader<'a>(table: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name: &str| {
            table
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.to_string())
        }
    }

    /// subst 站通道求值（Defer 模式＋声明属性 guard）→（产物，prop 环标记）。
    fn cycle_eval(value: &str, reader: &dyn Fn(&str) -> Option<String>, prop: &str) -> (Option<String>, bool) {
        let mut guards = AttrCycleGuards::new();
        guards.set_declaration_prop(prop);
        let out = substitute_attr_values_deferring_guarded(value, reader, &mut guards);
        (
            out.map(|(cow, _, _)| cow.into_owned()),
            guards.declaration_prop_is_cyclic(),
        )
    }

    #[test]
    fn attr_cycle_domain_cycles_iacvt() {
        // attr-cycle 2：自引环无 fallback → 材料失效 → 整值 IACVT。
        let r = cycle_reader(&[("data-foo", "attr(data-foo type(*))")]);
        let (out, cyc) = cycle_eval("attr(data-foo type(*))", &r, "--y");
        assert_eq!(out, None);
        assert!(!cyc);
        // attr-cycle 3：传递环（data-foo→data-bar→data-foo）无 fallback → IACVT。
        let r = cycle_reader(&[("data-foo", "attr(data-bar type(*))"), ("data-bar", "attr(data-foo)")]);
        let (out, cyc) = cycle_eval("attr(data-foo type(*))", &r, "--y");
        assert_eq!(out, None);
        assert!(!cyc);
    }

    #[test]
    fn attr_cycle_var_edge_marks_declaration() {
        // attr-cycle 6：fallback 域嵌套 attr 材料引声明属性 → prop 环标记＋整值 IACVT。
        let r = cycle_reader(&[("data-foo", "attr(data-foo type(*))"), ("data-bar", "var(--x)")]);
        let (out, cyc) = cycle_eval("attr(data-foo type(*), attr(data-bar type(*)))", &r, "--x");
        assert_eq!(out, None);
        assert!(cyc);
        // attr-cycle 9/10：材料 var 引用声明属性 → attr 级 fallback 胜但 prop
        // 环标记（subst 调用方按标记丢声明——gCS ""，fallback 不救）。
        let r = cycle_reader(&[("data-foo", "var(--x)")]);
        let (out, cyc) = cycle_eval("attr(data-foo type(<length>), 3px)", &r, "--x");
        assert_eq!(out.as_deref(), Some("3px"));
        assert!(cyc);
        let r = cycle_reader(&[("data-foo", "var(--x, 11px)")]);
        let (out, cyc) = cycle_eval("attr(data-foo type(<length>), 3px)", &r, "--x");
        assert_eq!(out.as_deref(), Some("3px"));
        assert!(cyc);
    }

    #[test]
    fn attr_cycle_attr_domain_fallback_wins() {
        // attr-cycle 14：attr 域自引环 → fallback 11px（非 prop 环）。
        let r = cycle_reader(&[("data-foo", "attr(data-foo type(*))")]);
        let (out, cyc) = cycle_eval("attr(data-foo type(*), 11px)", &r, "--y");
        assert_eq!(out.as_deref(), Some("11px"));
        assert!(!cyc);
        // attr-cycle 16：环 → fallback 裸 attr 串化 "abc"。
        let r = cycle_reader(&[("data-foo", "attr(data-foo type(*))"), ("data-bar", "abc")]);
        let (out, cyc) = cycle_eval("attr(data-foo type(*), attr(data-bar))", &r, "--y");
        assert_eq!(out.as_deref(), Some("\"abc\""));
        assert!(!cyc);
        // attr-cycle 17：链式环（data-foo→bar→baz→data-foo）逐层 fallback →
        // 最外 1px 胜（cyclic 持久标记逐层杀材料）。
        let r = cycle_reader(&[
            ("data-foo", "attr(data-bar type(*), 2px)"),
            ("data-bar", "attr(data-baz type(*), 3px)"),
            ("data-baz", "attr(data-foo type(*), 4px)"),
        ]);
        let (out, cyc) = cycle_eval("attr(data-foo type(*), 1px)", &r, "--y");
        assert_eq!(out.as_deref(), Some("1px"));
        assert!(!cyc);
    }

    #[test]
    fn attr_cycle_broken_material_fallback() {
        // attr-cycle 28：未闭合材料（EOF 恢复形 `attr(data-foo`）→ 内层重引
        // 撞 guard → fallback abc。
        let r = cycle_reader(&[("data-foo", "attr(data-foo")]);
        let (out, cyc) = cycle_eval("attr(data-foo type(*), abc)", &r, "--x");
        assert_eq!(out.as_deref(), Some("abc"));
        assert!(!cyc);
        // attr-cycle 29：双 attr 互引（裸形材料域 data-bar→foo→data-bar）→
        // 环撞 → fallback abc。
        let r = cycle_reader(&[
            ("data-foo", "attr(data-bar type(*), fallback)"),
            ("data-bar", "attr(data-foo) attr(data-bar)"),
        ]);
        let (out, cyc) = cycle_eval("attr(data-foo type(*), abc)", &r, "--x");
        assert_eq!(out.as_deref(), Some("abc"));
        assert!(!cyc);
    }

    #[test]
    fn attr_no_cycle_material_var_transit() {
        // attr-cycle 20 形：材料 var 引用非本声明属性 → fallback 胜、无环标记。
        let r = cycle_reader(&[("data-foo", "var(--y)"), ("--y", "attr(data-foo)")]);
        let (out, cyc) = cycle_eval("attr(data-foo type(<custom-ident>), 3px)", &r, "--x");
        assert_eq!(out.as_deref(), Some("3px"));
        assert!(!cyc);
        // attr-cycle 136 形：type(*) 材料 attr+var 混合（var 引非声明属性）→
        // attr 段消化、var 词透传交 4.5 var 站——不得 IACVT。
        let r = cycle_reader(&[
            ("data-foo", "attr(data-bar, 11) var(--x, 3)"),
            ("data-bar", "var(--x)"),
            ("--x", "attr(data-foo)"),
        ]);
        let (out, cyc) = cycle_eval("attr(data-foo type(*))", &r, "--y");
        assert_eq!(out.as_deref(), Some("\"var(--x)\" var(--x, 3)"));
        assert!(!cyc);
    }

    #[test]
    fn attr_cycle_inside_if_keeps_call_text() {
        // if-cycle #28：if() 域内调用 attr 域环失效 → 调用原文保留（条件假走
        // else 支路交 if 站）——value 级替换不裁整值。
        let r = cycle_reader(&[("data-foo", "attr(data-foo type(*))")]);
        let (out, cyc) = cycle_eval("if(style(--x: attr(data-foo type(*))): a; else: b)", &r, "--prop");
        assert_eq!(
            out.as_deref(),
            Some("if(style(--x: attr(data-foo type(*))): a; else: b)")
        );
        assert!(!cyc);
        // 环外同形维持整值 IACVT（subst 调用方声明级收口依赖）。
        let (out, cyc) = cycle_eval("attr(data-foo type(*))", &r, "--prop");
        assert_eq!(out, None);
        assert!(!cyc);
        // if() 域外函数实参（非 if() span）环失效维持整值 IACVT。
        let (out, cyc) = cycle_eval("calc(1px + attr(data-foo type(*)))", &r, "--prop");
        assert_eq!(out, None);
        assert!(!cyc);
        // prop 域环边（材料 var 引用声明属性）即使位于 if() 内也维持整值
        // None＋声明级标记（guard «"property", name» 顶层 guaranteed-invalid
        // ——fallback 不救，if 站不接力）。
        let r = cycle_reader(&[("data-f", "var(--prop)")]);
        let (out, cyc) = cycle_eval("if(style(--x: attr(data-f type(*))): a; else: b)", &r, "--prop");
        assert_eq!(out, None);
        assert!(cyc);
    }
}
