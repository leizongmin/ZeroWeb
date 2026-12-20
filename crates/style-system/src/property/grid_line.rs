//! grid-line 词元与整数槽公共机器（刀 k38356r2）。
//!
//! `parse.rs::parse_grid_line`（computed/GridLineValue 面）与 engine
//! `dom_bindings/grid_cssom.rs`（specified canonical 面）共享的底层：
//!
//! - 转义感知＋括号感知词元化（`\31 st`/`\31st` 单 token＝ident "1st"，
//!   `min(-1, 6)` 内部空格不劈 token——css-syntax §consume-escaped-code-point
//!   十六进制转义后随单个空白被消费为终止符）；
//! - custom-ident 转义往返（unescape 解析值、escape canonical 串化——cssom-1
//!   §serialize-an-identifier 数字首字符十六进制转义＋空格，`\31 st` 形）；
//! - 整数槽函数形（calc()/min()/max()/clamp()——css-values-4 calc in
//!   `<integer>`：specified 保形 canonical（常量项前置、`+` 连接、数值化简
//!   可裸写整数时去 calc 壳）、computed 数值求值舍入钳制）。

/// 转义感知＋括号感知词元化，返回原始文本 token（转义形保留，不解码）。
///
/// - `\` 转义：后随 1-6 个十六进制数字＋可选单个空白终止符（终止符属 token
///   内容，保 raw 形），或后随单字符字面（`\g` → raw `\g`）；
/// - 括号深度 >0 时空白视为 token 内容（`min(-1, 6)` 单 token）；
/// - 空白仅在括号深度 0 处劈分。
pub fn grid_line_raw_tokens(value: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut depth = 0usize;
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            cur.push(c);
            let mut hex = String::new();
            while hex.len() < 6 && chars.peek().is_some_and(|n| n.is_ascii_hexdigit()) {
                hex.push(chars.next().unwrap());
            }
            if !hex.is_empty() {
                cur.push_str(&hex);
                // 十六进制转义后随单个空白＝终止符，消费进 token（css-syntax）。
                if chars.peek().is_some_and(|n| *n == ' ') {
                    cur.push(chars.next().unwrap());
                }
            } else if chars.peek().is_some() {
                // 非十六进制转义：单字符字面（`\g`）。
                cur.push(chars.next().unwrap());
            }
            continue;
        }
        if c == '(' {
            depth += 1;
            cur.push(c);
            continue;
        }
        if c == ')' && depth > 0 {
            depth -= 1;
            cur.push(c);
            continue;
        }
        if c == ' ' && depth == 0 {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            continue;
        }
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// raw token 的 custom-ident 解析值（unescape）：`\31 st`/`\31st` → `"1st"`、
/// `\g` → `"g"`；孤立尾 `\` 保留字面。非法码点（>U+10FFFF/代理区）落 U+FFFD。
pub fn grid_ident_unescape(raw: &str) -> String {
    let mut out = String::new();
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let mut hex = String::new();
        while hex.len() < 6 && chars.peek().is_some_and(|n| n.is_ascii_hexdigit()) {
            hex.push(chars.next().unwrap());
        }
        if hex.is_empty() {
            // 非十六进制转义：单字符字面；尾孤立 `\` 保字面。
            if let Some(n) = chars.next() {
                out.push(n);
            } else {
                out.push('\\');
            }
            continue;
        }
        if chars.peek().is_some_and(|n| *n == ' ') {
            chars.next();
        }
        let v = u32::from_str_radix(&hex, 16).unwrap_or(0xFFFD);
        out.push(char::from_u32(v).unwrap_or('\u{FFFD}'));
    }
    out
}

/// custom-ident canonical 串化（cssom-1 §serialize-an-identifier 域内最小面）：
/// 数字首字符十六进制转义＋空格（`1st` → `\31 st`——WPT grid-area 页
/// computed 严格锚）；其余原样。
pub fn grid_ident_escape(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_digit() => {
            let mut out = format!("\\{:X} ", c as u32);
            out.push_str(chars.as_str());
            out
        }
        _ => name.to_string(),
    }
}

/// 整数槽函数形解析结果（css-values-4 calc/min/max/clamp in `<integer>`）。
#[derive(Debug, Clone, PartialEq)]
pub struct GridIntegerSlotFn {
    /// canonical 文本：全数值且可裸写（span 槽 ≥1、位置槽 ≠0 的整数）时化简
    /// 裸整数，否则 `calc(V)`/保形（`calc(-2 + sibling-index())` 常量项前置）。
    pub canonical: String,
    /// 全数值实参求值结果；含非数值项（`sibling-index()` 等）时 `None`。
    pub numeric: Option<f64>,
}

/// 解析整数槽函数 token（`calc(...)`/`min(...)`/`max(...)`/`clamp(...)`，
/// ASCII 大小写不敏感，括号须闭合）。维度/百分比实参（`5px`/`5%`）非法，
/// 整 token 拒收。`span_slot` 决定可裸写整数判据（span 槽 [1,∞]）。
pub fn grid_integer_slot_fn(token: &str, span_slot: bool) -> Option<GridIntegerSlotFn> {
    let open = token.find('(')?;
    if !token.ends_with(')') {
        return None;
    }
    let close = token.len() - 1;
    let name = token[..open].to_ascii_lowercase();
    let inner = &token[open + 1..close];
    // 括号净深度须为 0（tokenizer 已保证 token 完整，防御再核）。
    let mut depth = 0i32;
    for c in inner.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return None;
        }
    }
    if depth != 0 {
        return None;
    }
    match name.as_str() {
        "calc" => {
            let (canonical, numeric) = calc_term_list(inner, span_slot)?;
            Some(GridIntegerSlotFn { canonical, numeric })
        }
        "min" | "max" | "clamp" => {
            let args: Vec<&str> = split_top_level(inner, ',');
            let want = if name == "clamp" { 3 } else { 2 };
            if args.len() != want {
                return None;
            }
            let mut vals = Vec::with_capacity(args.len());
            let mut all_num = true;
            for a in &args {
                match number_term(a.trim()) {
                    Some(v) => vals.push(v),
                    None => {
                        all_num = false;
                        break;
                    }
                }
            }
            let numeric = if all_num {
                Some(match name.as_str() {
                    "min" => vals.iter().cloned().fold(f64::INFINITY, f64::min),
                    "max" => vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
                    _ => vals[1].max(vals[0]).min(vals[2]),
                })
            } else {
                None
            };
            let canonical = canonical_for(numeric, span_slot).unwrap_or_else(|| token.trim().to_string());
            Some(GridIntegerSlotFn { canonical, numeric })
        }
        _ => None,
    }
}

/// span 槽数值钳制（[1,∞]，css-grid-2 §grid-line span 整数为正；非数值残差
/// 钳下限 1——WPT grid-area-computed `span calc(sibling-index() - 2)` 锚）。
pub fn grid_span_count_clamp(numeric: Option<f64>) -> u16 {
    let n = numeric.unwrap_or(1.0);
    let n = if n < 1.0 { 1.0 } else { n };
    n.round().min(f64::from(u16::MAX)) as u16
}

/// 位置槽整数舍入（css-values-4：就近取整、半值向 +∞）。越界钳 i16 值域。
pub fn grid_line_int_round(numeric: f64) -> i16 {
    let r = (numeric + 0.5).floor();
    r.clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16
}

/// canonical 文本组装：可裸写整数 → 裸整数；全数值不可裸写 → `calc(V)`；
/// 非数值 → `None`（调用方保形）。
fn canonical_for(numeric: Option<f64>, span_slot: bool) -> Option<String> {
    let v = numeric?;
    let writable = if span_slot { v >= 1.0 } else { v != 0.0 };
    Some(if writable && v.fract() == 0.0 {
        format_num(v)
    } else {
        format!("calc({})", format_num(v))
    })
}

/// 数值文本（整数去小数尾、小数原样——`1.1` 保形）。
fn format_num(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// calc 项列表：顶层 `+`/`-` 切分（括号感知），常量项求和折叠、非数值项保形，
/// canonical 常量在前 ` + ` 连接（`sibling-index() - 2` → `-2 + sibling-index()`
/// ——WPT grid-area-valid specified 锚）。
fn calc_term_list(inner: &str, span_slot: bool) -> Option<(String, Option<f64>)> {
    let terms = split_top_level_terms(inner);
    if terms.is_empty() {
        return None;
    }
    let mut sum = 0.0;
    let mut all_num = true;
    let mut opaque: Vec<String> = Vec::new();
    for (sign, term) in &terms {
        match number_term(term) {
            Some(v) => sum += *sign * v,
            None => {
                all_num = false;
                // 维度/百分比形拒收（integer 槽非法）；纯不透明函数形保形。
                if is_dimension_like(term) {
                    return None;
                }
                let t = term.trim();
                if t.is_empty() {
                    return None;
                }
                opaque.push(if *sign < 0.0 { format!("-{t}") } else { t.to_string() });
            }
        }
    }
    if all_num {
        let canonical = canonical_for(Some(sum), span_slot)?;
        return Some((canonical, Some(sum)));
    }
    let mut parts: Vec<String> = Vec::new();
    if sum != 0.0 {
        parts.push(format_num(sum));
    }
    parts.extend(opaque);
    if parts.is_empty() {
        return None;
    }
    // 不透明项在场＝保 calc 壳（'span calc(sibling-index() - 2)' specified
    // 锚 `span calc(-2 + sibling-index())`——裸式非函数形非法）。
    Some((format!("calc({})", parts.join(" + ")), None))
}

/// 顶层 `+`/`-` 项切分（括号感知；项前导符号归项；函数名内连字符不劈分）。
fn split_top_level_terms(inner: &str) -> Vec<(f64, String)> {
    let chars: Vec<char> = inner.chars().collect();
    let mut out: Vec<(f64, String)> = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    let mut sign = 1.0f64;
    let mut pending_sign = true;
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '(' => {
                depth += 1;
                cur.push(c);
            }
            ')' => {
                depth -= 1;
                cur.push(c);
            }
            // 函数名内连字符（'sibling-index()'）不劈分——函数 token＝ident
            // 紧随 `(`（css-syntax §function-token；calc `+`/`-` 运算符两侧
            // 必有空白，紧连形非运算符）。
            '-' if depth == 0 && !pending_sign && is_fn_name_hyphen(&chars, i) => {
                cur.push(c);
            }
            '+' | '-' if depth == 0 => {
                let t = cur.trim().to_string();
                if pending_sign || t.is_empty() {
                    // 项首符号。
                    if c == '-' {
                        sign = -sign;
                    }
                    pending_sign = true;
                } else {
                    if !t.is_empty() {
                        out.push((sign, t));
                    }
                    sign = if c == '-' { -1.0 } else { 1.0 };
                    cur.clear();
                    pending_sign = true;
                }
            }
            ' ' if depth == 0 && pending_sign => {}
            _ => {
                cur.push(c);
                if !c.is_ascii_whitespace() {
                    pending_sign = false;
                }
            }
        }
        i += 1;
    }
    let t = cur.trim().to_string();
    if !t.is_empty() {
        out.push((sign, t));
    }
    out
}

/// depth-0 `-` 是否属紧随的函数名（连字符后 ident 主体直抵 `(`——
/// 'sibling-|index()' 形；' 2' 空白起头＝真运算符）。
fn is_fn_name_hyphen(chars: &[char], hyphen: usize) -> bool {
    let mut j = hyphen + 1;
    match chars.get(j) {
        Some(c) if c.is_alphabetic() || *c == '_' => {}
        _ => return false,
    }
    while j < chars.len() && (chars[j].is_alphanumeric() || matches!(chars[j], '_' | '-')) {
        j += 1;
    }
    chars.get(j) == Some(&'(')
}

/// 顶层分隔符切分（括号感知）。
fn split_top_level(inner: &str, sep: char) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (i, c) in inner.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            c if c == sep && depth == 0 => {
                out.push(&inner[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&inner[start..]);
    out
}

/// 数值项（无符号裸数字，符号由项切分层携带）。
fn number_term(term: &str) -> Option<f64> {
    let t = term.trim();
    if t.is_empty() {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// 维度/百分比形判据（带符号数字起头且非纯数字——`5px`/`5%`/`5.5.5` 拒收形）。
fn is_dimension_like(term: &str) -> bool {
    let t = term.trim().trim_start_matches(['+', '-']);
    t.chars().next().is_some_and(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 词元化：转义形单 token（`\31 st` 空白终止符属 token）、括号内空白不劈。
    #[test]
    fn grid_line_raw_tokens_escape_and_paren() {
        assert_eq!(grid_line_raw_tokens("\\31 st"), vec!["\\31 st"]);
        assert_eq!(grid_line_raw_tokens("\\31st"), vec!["\\31st"]);
        assert_eq!(grid_line_raw_tokens("calc(1.1) -a-"), vec!["calc(1.1)", "-a-"]);
        assert_eq!(grid_line_raw_tokens("min(-1, 6)"), vec!["min(-1, 6)"]);
        assert_eq!(
            grid_line_raw_tokens("span calc(sibling-index() - 2)"),
            vec!["span", "calc(sibling-index() - 2)"]
        );
        assert_eq!(grid_line_raw_tokens("1 a"), vec!["1", "a"]);
    }

    /// unescape/escape 往返（cssom-1 数字首字符 canonical `\31 st` 形）。
    #[test]
    fn grid_ident_escape_roundtrip() {
        assert_eq!(grid_ident_unescape("\\31 st"), "1st");
        assert_eq!(grid_ident_unescape("\\31st"), "1st");
        assert_eq!(grid_ident_unescape("\\g"), "g");
        assert_eq!(grid_ident_escape("1st"), "\\31 st");
        assert_eq!(grid_ident_escape("-a-"), "-a-");
        assert_eq!(grid_ident_escape("a"), "a");
    }

    /// 整数槽函数：canonical 槽语义化简＋非数值残差。
    #[test]
    fn grid_integer_slot_fn_canonical() {
        let f = grid_integer_slot_fn("calc(-1)", false).unwrap();
        assert_eq!(f.canonical, "-1");
        assert_eq!(f.numeric, Some(-1.0));
        let f = grid_integer_slot_fn("min(-1, 6)", true).unwrap();
        assert_eq!(f.canonical, "calc(-1)");
        assert_eq!(f.numeric, Some(-1.0));
        let f = grid_integer_slot_fn("calc(1.1)", false).unwrap();
        assert_eq!(f.canonical, "calc(1.1)");
        assert_eq!(f.numeric, Some(1.1));
        let f = grid_integer_slot_fn("calc(10)", false).unwrap();
        assert_eq!(f.canonical, "10");
        let f = grid_integer_slot_fn("calc(sibling-index() - 2)", true).unwrap();
        assert_eq!(f.canonical, "calc(-2 + sibling-index())");
        assert_eq!(f.numeric, None);
        // 函数名内连字符不劈项（'sign(2cqw-10px)' 维度拒收、非数槽保形）。
        assert!(grid_integer_slot_fn("calc(sibling-index() - 2) * 2", true).is_none());
        let f = grid_integer_slot_fn("min(sibling-index(), 6)", true).unwrap();
        assert_eq!(f.canonical, "min(sibling-index(), 6)");
        assert_eq!(f.numeric, None);
        // 维度拒收、非函数 token 拒收、括号不闭合拒收。
        assert!(grid_integer_slot_fn("calc(5px)", false).is_none());
        assert!(grid_integer_slot_fn("-a-", false).is_none());
        assert!(grid_integer_slot_fn("calc(1", false).is_none());
    }

    /// span/位置钳制与舍入。
    #[test]
    fn grid_slot_clamp_and_round() {
        assert_eq!(grid_span_count_clamp(Some(-1.0)), 1);
        assert_eq!(grid_span_count_clamp(None), 1);
        assert_eq!(grid_span_count_clamp(Some(4.0)), 4);
        assert_eq!(grid_line_int_round(1.1), 1);
        assert_eq!(grid_line_int_round(-1.5), -1);
        assert_eq!(grid_line_int_round(10.0), 10);
    }
}
