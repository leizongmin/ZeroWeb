//! 属性选择器内容 token 文法（刀k38395，wptfyi-css）。
//!
//! 判据页 `css/selectors/attribute-selectors/attribute-case/syntax.html` 的
//! invalid-flag 文法矩阵：flag 位必须是**单个 ident token**（转义解码后 ASCII
//! 折叠恰为 `i`/`I`/`s`/`S`），其后到 `]` 之间只许空白；name 位同理单 ident
//! token。修复前的字符串级启发（[`crate::query::strip_attr_case_flag`] 尾字符
//! 剥离）不识 token 边界——`[foo='bar' ii]`、`[foo i]`、`[foo='bar' 1]`、
//! `[foo='bar' url(i)]`、`[foo='bar' \\i]` 等 junk 形全部漏过＝qSA 不抛
//! SyntaxError（selectors-4 §attribute-selectors）。
//!
//! css-syntax-3 §5.2：注释产生**无 token**——注释剥离已由
//! [`crate::query::preprocess_selector`] 前置完成，本扫描不处理注释；NUL 已由
//! 同处 NUL→U+FFFD 归一（`[foo='bar' i\0]` 的尾 ident 解码为 `i\u{FFFD}` ≠
//! flag）。
//! https://drafts.csswg.org/selectors/#attribute-selectors

/// 属性段 token 种类（css-syntax-3 §4 token 子集——junk 判定只关心类别）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AttrTok {
    /// 标识符（含转义；css-syntax §4 ident-token）
    Ident,
    /// 字符串（引号体，内部不二次扫描）
    Str,
    /// 数值 / 维度（`12`、`1.5`、`3px`、`1i`——dimension 单 token）
    Num,
    /// 函数头（`ident(`——`url(`、`i(`；实参域 junk 由外层判定）
    Func,
    /// 其余单字符标点（`( ) { } [ ] , | * %` 等）
    Delim,
    /// CSS 空白 run（space/tab/LF/CR/FF）
    Ws,
}

pub(crate) struct AttrTokScan {
    kind: AttrTok,
    start: usize,
    end: usize,
    /// Ident 的转义解码文本（仅 Ident 携带）
    decoded: String,
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || !c.is_ascii()
}

fn is_ident_cont(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-' || !c.is_ascii()
}

fn is_css_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}')
}

/// 消费一个转义序列（css-syntax §4.3.7/§4.3.8 "consume an escaped code
/// point"）：`\` + 1–6 位十六进制 + 可选单个空白 → 码点（NUL/代理 → U+FFFD）；
/// `\` + 其他字符 → 字面字符。`chars` 停在下一未消费字符；`pos` 按消费的
/// UTF-8 字节数推进（偏移量语义 = 原串字节下标）。
fn consume_escape(chars: &mut std::iter::Peekable<std::str::Chars>, out: &mut String, pos: &mut usize) {
    let mut hex = String::new();
    while hex.len() < 6 {
        match chars.peek() {
            Some(&c) if c.is_ascii_hexdigit() => {
                hex.push(c);
                chars.next();
                *pos += 1;
            }
            _ => break,
        }
    }
    if !hex.is_empty() {
        let cp = u32::from_str_radix(&hex, 16).unwrap_or(0xFFFD);
        out.push(char::from_u32(cp).filter(|&c| c != '\0').unwrap_or('\u{FFFD}'));
        if matches!(chars.peek(), Some(&c) if is_css_ws(c)) {
            *pos += chars.next().unwrap().len_utf8();
        }
    } else if let Some(c) = chars.next() {
        // `\` + EOF → U+FFFD（css-syntax §4.3.8：值 0 → U+FFFD）
        *pos += c.len_utf8();
        out.push(c);
    } else {
        out.push('\u{FFFD}');
    }
}

/// 消费 ident 体（[`is_ident_cont`] 字符 + `\` 转义），解码文本写入 `decoded`，
/// `pos` 同步推进（字节）。
fn consume_ident_body(chars: &mut std::iter::Peekable<std::str::Chars>, decoded: &mut String, pos: &mut usize) {
    while let Some(&c) = chars.peek() {
        if c == '\\' {
            chars.next();
            *pos += 1;
            consume_escape(chars, decoded, pos);
        } else if is_ident_cont(c) {
            decoded.push(c);
            chars.next();
            *pos += c.len_utf8();
        } else {
            break;
        }
    }
}

/// 属性段 token 扫描（整段扫完；片段经 `start`/`end` 切原文）。
pub(crate) fn attr_tokens(s: &str) -> Vec<AttrTokScan> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    let mut pos = 0usize;
    while let Some(&c) = chars.peek() {
        let start = pos;
        if is_css_ws(c) {
            while matches!(chars.peek(), Some(&c) if is_css_ws(c)) {
                chars.next();
                pos += 1;
            }
            out.push(AttrTokScan {
                kind: AttrTok::Ws,
                start,
                end: pos,
                decoded: String::new(),
            });
        } else if c == '"' || c == '\'' {
            let quote = c;
            chars.next();
            pos += c.len_utf8();
            while let Some(&c2) = chars.peek() {
                if c2 == '\\' {
                    chars.next();
                    // 跳过转义对（`\"` 等）；行尾裸 `\` 同吃一字符（片段层够用）
                    pos += 1;
                    if chars.peek().is_some() {
                        let n = chars.next().unwrap();
                        pos += n.len_utf8();
                    }
                } else {
                    chars.next();
                    pos += c2.len_utf8();
                    if c2 == quote {
                        break;
                    }
                }
            }
            out.push(AttrTokScan {
                kind: AttrTok::Str,
                start,
                end: pos,
                decoded: String::new(),
            });
        } else if c == '\\'
            || is_ident_start(c)
            // css-syntax §4 ident-start：`-` 后随 name-start/`-`/转义 → ident
            //（`-b`、`--foo`）；裸 `-` 是 delim（`[-]` 非 attr 名）。
            //（peek 此时仍指向 `-` 自身——clone 后先越过它再探后继。）
            || (c == '-' && {
                let mut la = chars.clone();
                la.next();
                la.peek().is_some_and(|&n| is_ident_start(n) || n == '-' || n == '\\')
            })
        {
            let mut decoded = String::new();
            if c == '\\' {
                chars.next();
                pos += 1;
                consume_escape(&mut chars, &mut decoded, &mut pos);
            } else {
                decoded.push(c);
                chars.next();
                pos += c.len_utf8();
            }
            consume_ident_body(&mut chars, &mut decoded, &mut pos);
            let end = pos;
            // `<ident>(` → function token（css-syntax §4.3.10——含转义解码形）
            if matches!(chars.peek(), Some('(')) {
                chars.next();
                pos += 1;
                out.push(AttrTokScan {
                    kind: AttrTok::Func,
                    start,
                    end: pos,
                    decoded,
                });
            } else {
                out.push(AttrTokScan {
                    kind: AttrTok::Ident,
                    start,
                    end,
                    decoded,
                });
            }
        } else if c.is_ascii_digit() || (c == '.' && chars.peek().is_some_and(|&n| n.is_ascii_digit())) {
            while matches!(chars.peek(), Some(&c2) if c2.is_ascii_digit() || c2 == '.') {
                chars.next();
                pos += 1;
            }
            // 科学计数（`1e3`/`1e-3`）
            if matches!(chars.peek(), Some('e') | Some('E')) {
                let save = chars.clone();
                let mut npos = pos;
                chars.next();
                npos += 1;
                if matches!(chars.peek(), Some('+') | Some('-')) {
                    chars.next();
                    npos += 1;
                }
                if matches!(chars.peek(), Some(&c2) if c2.is_ascii_digit()) {
                    while matches!(chars.peek(), Some(&c2) if c2.is_ascii_digit()) {
                        chars.next();
                        npos += 1;
                    }
                    pos = npos;
                } else {
                    chars = save;
                }
            }
            // dimension：数值后紧跟 ident 体（`3px`、`1i`）单 token
            let mut dim = String::new();
            consume_ident_body(&mut chars, &mut dim, &mut pos);
            let _ = dim;
            out.push(AttrTokScan {
                kind: AttrTok::Num,
                start,
                end: pos,
                decoded: String::new(),
            });
        } else {
            chars.next();
            pos += c.len_utf8();
            out.push(AttrTokScan {
                kind: AttrTok::Delim,
                start,
                end: pos,
                decoded: String::new(),
            });
        }
    }
    out
}

/// flag 候选判定：ident 解码文本 ASCII 折叠后 ∈ {i, I, s, S}。
/// ASCII-only（selectors-4：`İ`/`ı` 不折叠——`[foo='bar' İ]` 非法）。
fn flag_candidate(decoded: &str) -> Option<bool> {
    match decoded {
        "i" | "I" => Some(true),
        "s" | "S" => Some(false),
        _ => None,
    }
}

/// flag 位剥离：尾非空白 token 是 flag ident 且前面恰有一个值 token 时返回
/// `(净值文本, ci)`——转义解码形态（`[foo='bar' \i]`/`\69`/`\49`/`\s`/`\73`/
/// `\53`）与引号紧邻（`[foo='bar'i]`）同判（css-syntax token 边界）。单 token
/// 值本体（`[a=i]`/`[a=bi]`）非 flag。
pub(crate) fn attr_flag_strip(value: &str) -> Option<(String, bool)> {
    let toks = attr_tokens(value);
    let solid: Vec<&AttrTokScan> = toks.iter().filter(|t| t.kind != AttrTok::Ws).collect();
    let n = solid.len();
    if n < 2 {
        return None;
    }
    let last = solid[n - 1];
    if last.kind != AttrTok::Ident {
        return None;
    }
    let ci = flag_candidate(&last.decoded)?;
    let head = value[..last.start].trim_end();
    Some((head.to_string(), ci))
}

/// name 位单 ident 门：trim 后恰一个 ident token（`[i foo='bar']`/`[foo i]`/
/// `[foo/**/i]` 剥注释同形的 junk 名拒；转义名 `[fo\6f]` 放行）。
pub(crate) fn attr_name_single_ident(name: &str) -> bool {
    let toks = attr_tokens(name);
    let solid: Vec<&AttrTokScan> = toks.iter().filter(|t| t.kind != AttrTok::Ws).collect();
    solid.len() == 1 && solid[0].kind == AttrTok::Ident
}

/// value 区 junk 门（flag 剥离后调用）：恰一个值 token 直认；多 token 仅放行
/// 「Ident/Num/Delim('.') 连写」宽容 run（R157 `[class*= banana ]` 单 token、
/// `[a*=b c]` 裸值 run、`[a=.pdf]` 点缀 run 既有行为零漂移）——引号后残余
/// （`'bar' ii`/`'bar' 1`/`'bar' 'i'`）、函数形（`url(i)`）、结构标点
///（`( ) { } [ ] , | *`）一概拒。
pub(crate) fn attr_value_region_ok(head: &str) -> bool {
    let toks = attr_tokens(head);
    let solid: Vec<&AttrTokScan> = toks.iter().filter(|t| t.kind != AttrTok::Ws).collect();
    if solid.len() <= 1 {
        return true;
    }
    solid.iter().all(|t| match t.kind {
        AttrTok::Ident | AttrTok::Num => true,
        AttrTok::Delim => &head[t.start..t.end] == ".",
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn k38395_flag_strip_escape_forms() {
        // 转义解码 flag（selectors-4 §attribute-case 判据页 valid 集）
        for (v, ci) in [
            (r#""bar" \i"#, true),
            (r#""bar" \69"#, true),
            (r#""bar" \49"#, true),
            (r#""quux" \s"#, false),
            (r#""quux" \73"#, false),
            (r#""quux" \53"#, false),
            ("'bar'i", true),
            ("'bar's", false),
            ("bar i", true),
        ] {
            let (head, got) = attr_flag_strip(v).unwrap_or_else(|| panic!("no flag: {v:?}"));
            assert_eq!(got, ci, "ci mismatch: {v:?}");
            assert!(
                head == "\"bar\"" || head == "'quux'" || head == "\"quux\"" || head == "'bar'" || head == "bar",
                "head={head:?}"
            );
        }
        // 单 token 值本体非 flag
        assert!(attr_flag_strip("bi").is_none());
        assert!(attr_flag_strip("i").is_none());
        assert!(attr_flag_strip("'i'").is_none());
    }

    #[test]
    fn k38395_name_gate_junk() {
        assert!(attr_name_single_ident("foo"));
        assert!(attr_name_single_ident(r"fo\6f"));
        // css-syntax `-`-ident（`-b`、`--foo` ident token；裸 `-` delim 非名）
        assert!(attr_name_single_ident("-b"));
        assert!(attr_name_single_ident("--foo"));
        assert!(!attr_name_single_ident("-"));
        assert!(!attr_name_single_ident("i foo"));
        assert!(!attr_name_single_ident("foo i"));
        assert!(!attr_name_single_ident(""));
    }

    #[test]
    fn k38395_value_region_junk() {
        assert!(attr_value_region_ok("'bar'"));
        assert!(attr_value_region_ok("bar"));
        assert!(attr_value_region_ok(".pdf"));
        assert!(attr_value_region_ok("b c"));
        // junk 形拒
        assert!(!attr_value_region_ok("'bar' ii"));
        assert!(!attr_value_region_ok("'bar' 1"));
        assert!(!attr_value_region_ok("'bar' 'i'"));
        assert!(!attr_value_region_ok("'bar' url(x)"));
        assert!(!attr_value_region_ok("'bar' (x)"));
        assert!(!attr_value_region_ok("'bar' {x}"));
        assert!(!attr_value_region_ok("'bar' [x]"));
        assert!(!attr_value_region_ok("'bar' ,x"));
        assert!(!attr_value_region_ok("'bar' |x"));
    }

    #[test]
    fn k38395_flag_junk_pairs() {
        // 尾 ident 是 flag 但 head 多 token → 整体非干净 flag 形（调用方区 gate 拒）
        // `i i`：剥尾 flag 后 head `'bar' i` 落 region gate 的 Str-tail 拒
        let (head, _) = attr_flag_strip("'bar' i i").unwrap();
        assert_eq!(head, "'bar' i");
        assert!(!attr_value_region_ok(&head));
        // `\\i` 解码 `\i` ∉ flag → 无 flag
        assert!(attr_flag_strip(r"'bar' \\i").is_none());
        // NUL→FFFD（上游 preprocess）解码非 flag
        assert!(attr_flag_strip("'bar' i\u{FFFD}").is_none());
        // 土耳其 İ/ı 不折叠
        assert!(attr_flag_strip("'bar' İ").is_none());
        assert!(attr_flag_strip("'bar' ı").is_none());
    }
}
