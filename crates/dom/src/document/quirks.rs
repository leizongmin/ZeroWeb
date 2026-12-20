//! DOCTYPE → quirks mode 推导（k210，wptfyi-dom）。
//!
//! 零 DOM `parse_html` 主路径恒 `NoQuirks`（builder 默认，解析期不推导）。k210 的
//! iframe-doc gCS 重放通道（engine `__zw_iframe_computed_style`）把 shim 序列化的
//! 文档 HTML 独立重放解析，M-world iframe 子文档（`document.write` 流 / srcdoc）的
//! 真实模式只能由写入流 markup 自行推导——quirks 语料（unitless-length 等）差分
//! 断言依赖重放解析与 live 文档同模式。本模块按 spec initial insertion mode 的
//! doctype 判定表推导 [`QuirksMode`]，供重放通道（且仅供该通道）接线。
//! 表内容与 html5ever `tree_builder::data` 同源（spec 判定表的实现基准）。
//!
//! https://html.spec.whatwg.org/multipage/syntax.html#the-initial-insertion-mode

use crate::node::QuirksMode;

/// spec quirks 公共标识前缀表（ASCII 小写前缀比对）。表体与 html5ever 同源——
/// spec 对 IETF/Microsoft 等条目列精确值（含 `//EN` 尾变体），前缀比对等价覆盖。
/// https://html.spec.whatwg.org/multipage/syntax.html#the-table-of-public-identifiers-that-trigger-a-quirks-mode
static QUIRKY_PUBLIC_PREFIXES: &[&str] = &[
    "-//advasoft ltd//dtd html 3.0 aswedit + extensions//",
    "-//as//dtd html 3.0 aswedit + extensions//",
    "-//ietf//dtd html 2.0 level 1//",
    "-//ietf//dtd html 2.0 level 2//",
    "-//ietf//dtd html 2.0 strict level 1//",
    "-//ietf//dtd html 2.0 strict level 2//",
    "-//ietf//dtd html 2.0 strict//",
    "-//ietf//dtd html 2.0//",
    "-//ietf//dtd html 2.1e//",
    "-//ietf//dtd html 3.0//",
    "-//ietf//dtd html 3.2 final//",
    "-//ietf//dtd html 3.2//",
    "-//ietf//dtd html 3//",
    "-//ietf//dtd html level 0//",
    "-//ietf//dtd html level 1//",
    "-//ietf//dtd html level 2//",
    "-//ietf//dtd html level 3//",
    "-//ietf//dtd html strict level 0//",
    "-//ietf//dtd html strict level 1//",
    "-//ietf//dtd html strict level 2//",
    "-//ietf//dtd html strict level 3//",
    "-//ietf//dtd html strict//",
    "-//ietf//dtd html//",
    "-//metrius//dtd metrius presentational//",
    "-//microsoft//dtd internet explorer 2.0 html strict//",
    "-//microsoft//dtd internet explorer 2.0 html//",
    "-//microsoft//dtd internet explorer 2.0 tables//",
    "-//microsoft//dtd internet explorer 3.0 html strict//",
    "-//microsoft//dtd internet explorer 3.0 html//",
    "-//microsoft//dtd internet explorer 3.0 tables//",
    "-//netscape comm. corp.//dtd html//",
    "-//netscape comm. corp.//dtd strict html//",
    "-//o'reilly and associates//dtd html 2.0//",
    "-//o'reilly and associates//dtd html extended 1.0//",
    "-//o'reilly and associates//dtd html extended relaxed 1.0//",
    "-//softquad software//dtd hotmetal pro 6.0::19990601::extensions to html 4.0//",
    "-//softquad//dtd hotmetal pro 4.0::19971010::extensions to html 4.0//",
    "-//spyglass//dtd html 2.0 extended//",
    "-//sq//dtd html 2.0 hotmetal + extensions//",
    "-//sun microsystems corp.//dtd hotjava html//",
    "-//sun microsystems corp.//dtd hotjava strict html//",
    "-//w3c//dtd html 3 1995-03-24//",
    "-//w3c//dtd html 3.2 draft//",
    "-//w3c//dtd html 3.2 final//",
    "-//w3c//dtd html 3.2//",
    "-//w3c//dtd html 3.2s draft//",
    "-//w3c//dtd html 4.0 frameset//",
    "-//w3c//dtd html 4.0 transitional//",
    "-//w3c//dtd html experimental 19960712//",
    "-//w3c//dtd html experimental 970421//",
    "-//w3c//dtd w3 html//",
    "-//w3o//dtd w3 html 3.0//",
    "-//webtechs//dtd mozilla html 2.0//",
    "-//webtechs//dtd mozilla html//",
];

/// spec quirks 公共标识精确表补充项（html5ever `QUIRKY_PUBLIC_MATCHES` 同源；
/// Silmaril 条目 spec 在册而 html5ever 缺席——按 spec 补齐）。
static QUIRKY_PUBLIC_MATCHES: &[&str] = &[
    "+//silmaril//dtd html pro v0r11 19970101//en",
    "-//w3o//dtd w3 html strict 3.0//en//",
    "-/w3c/dtd html 4.0 transitional/en",
    "html",
];

/// spec quirks 系统标识精确表（ASCII 小写比对）。
static QUIRKY_SYSTEM_MATCHES: &[&str] = &["http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd"];

/// spec limited-quirks 公共标识前缀表（XHTML 1.0 两形）。
/// https://html.spec.whatwg.org/multipage/syntax.html#the-table-of-public-identifiers-that-trigger-a-limited-quirks-mode
static LIMITED_QUIRKY_PUBLIC_PREFIXES: &[&str] = &[
    "-//w3c//dtd xhtml 1.0 frameset//",
    "-//w3c//dtd xhtml 1.0 transitional//",
];

/// spec HTML4 4.01 transitional/frameset 前缀——无 systemId → Quirks、有 →
/// LimitedQuirks（spec 判定分支 8；4.0 形已在 [`QUIRKY_PUBLIC_PREFIXES`] 恒 Quirks）。
static HTML4_PUBLIC_PREFIXES: &[&str] = &[
    "-//w3c//dtd html 4.01 frameset//",
    "-//w3c//dtd html 4.01 transitional//",
];

/// 从文档 markup 头部首个 DOCTYPE 推导 quirks 模式（spec initial insertion mode
/// doctype 判定，顺序同 spec）。判据：name 非 "html" → Quirks；publicId 精确表 →
/// Quirks；systemId 精确表 → Quirks；publicId 前缀表（quirks 形）→ Quirks；
/// publicId 前缀表（limited 形）→ LimitedQuirks；4.01 前缀带 systemId →
/// LimitedQuirks、无 → Quirks；其余 → NoQuirks。头段空白/注释跳过（spec initial
/// 模式忽略面）；首实体 token 非 DOCTYPE（含普通元素流）→ Quirks；空 markup
///（about:blank 形，`document.open` 新建文档语义）→ NoQuirks。近似：force-quirks
/// 旗标与 `<!`/`<?` 畸形头段不作 bogus-comment 展开（语料零消费面）。
/// https://html.spec.whatwg.org/multipage/syntax.html#the-initial-insertion-mode
pub fn quirks_mode_from_markup(markup: &str) -> QuirksMode {
    let head = markup.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let head = match skip_initial_comments(head) {
        Some(h) => h,
        None => return QuirksMode::Quirks,
    };
    // 首 DOCTYPE 提取：`<!doctype` ASCII 大小写不敏感。
    let rest = match head.strip_prefix("<!") {
        Some(r) if "doctype".len() <= r.len() && r.as_bytes()[.."doctype".len()].eq_ignore_ascii_case(b"doctype") => {
            Some(&r["doctype".len()..])
        }
        _ => None,
    };
    let rest = match rest {
        Some(r) => r,
        // 非空白/注释/doctype 开头的流 → Quirks；空流（全空白）→ NoQuirks。
        None => {
            return if head.is_empty() {
                QuirksMode::NoQuirks
            } else {
                QuirksMode::Quirks
            };
        }
    };
    let (name, public_id, system_id) = match parse_doctype_fields(rest) {
        Some(fields) => fields,
        None => return QuirksMode::Quirks,
    };
    if !name.eq_ignore_ascii_case("html") {
        return QuirksMode::Quirks;
    }
    let public_lower = public_id.map(|s| s.to_ascii_lowercase());
    let system_lower = system_id.map(|s| s.to_ascii_lowercase());
    if let Some(p) = &public_lower
        && (QUIRKY_PUBLIC_MATCHES.contains(&p.as_str()) || QUIRKY_PUBLIC_PREFIXES.iter().any(|x| p.starts_with(x)))
    {
        return QuirksMode::Quirks;
    }
    if let Some(s) = &system_lower
        && QUIRKY_SYSTEM_MATCHES.contains(&s.as_str())
    {
        return QuirksMode::Quirks;
    }
    if let Some(p) = &public_lower {
        if LIMITED_QUIRKY_PUBLIC_PREFIXES.iter().any(|x| p.starts_with(x)) {
            return QuirksMode::LimitedQuirks;
        }
        if HTML4_PUBLIC_PREFIXES.iter().any(|x| p.starts_with(x)) {
            return match system_lower.as_deref() {
                Some(_) => QuirksMode::LimitedQuirks,
                None => QuirksMode::Quirks,
            };
        }
    }
    QuirksMode::NoQuirks
}

/// 跳过头段注释（spec initial insertion mode 忽略注释 token）。返回剩余串；
/// 遇到未闭合注释（畸形流）返回 `None` → 上层按 Quirks 收口。
fn skip_initial_comments(mut s: &str) -> Option<&str> {
    loop {
        s = s.trim_start_matches(|c: char| c.is_ascii_whitespace());
        if !s.starts_with("<!--") {
            return Some(s);
        }
        let idx = s[4..].find("-->")?;
        s = &s[idx + 4 + 3..];
    }
}

/// 解析 doctype 体字段：`name [PUBLIC "pub" "sys" | SYSTEM "sys"]`（引号双/单形；
/// spec tokenizer 的未闭合引号错误路径按 Quirks 收口——返 `None`）。返回
/// `(name, public_id, system_id)`。
fn parse_doctype_fields(body: &str) -> Option<(String, Option<String>, Option<String>)> {
    let body = body.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let mut pos = 0usize;
    let bytes = body.as_bytes();
    while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() && bytes[pos] != b'>' {
        pos += 1;
    }
    let name = body[..pos].trim().to_string();
    let rest = body[pos..].trim_start_matches(|c: char| c.is_ascii_whitespace());
    let lower = rest.to_ascii_lowercase();
    let (public_id, system_id);
    if let Some(after) = lower.strip_prefix("public") {
        let offset = rest.len() - after.len();
        let tail = rest[offset..].trim_start_matches(|c: char| c.is_ascii_whitespace());
        let (pub_id, after_pub) = take_quoted(tail)?;
        let after_pub = after_pub.trim_start_matches(|c: char| c.is_ascii_whitespace());
        let (sys_id, _tail2) = take_quoted(after_pub)?;
        public_id = Some(pub_id);
        system_id = Some(sys_id);
    } else if let Some(after) = lower.strip_prefix("system") {
        let offset = rest.len() - after.len();
        let tail = rest[offset..].trim_start_matches(|c: char| c.is_ascii_whitespace());
        let (sys_id, _tail2) = take_quoted(tail)?;
        public_id = None;
        system_id = Some(sys_id);
    } else {
        public_id = None;
        system_id = None;
    }
    Some((name, public_id, system_id))
}

/// 取引号字符串（双/单引号）；未闭合/缺引号 → `None`。返回 `(值, 余串)`。
fn take_quoted(s: &str) -> Option<(String, &str)> {
    let mut chars = s.char_indices();
    let (_, quote) = chars.next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let content_start = quote.len_utf8();
    let rest = &s[content_start..];
    let end = rest.find(quote)?;
    Some((rest[..end].to_string(), &rest[end + quote.len_utf8()..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_empty_markup_no_quirks() {
        // about:blank 形——`document.open` 新建文档语义。
        assert_eq!(quirks_mode_from_markup(""), QuirksMode::NoQuirks);
        assert_eq!(quirks_mode_from_markup("   "), QuirksMode::NoQuirks);
    }

    #[test]
    fn test_no_doctype_quirks() {
        // 无 doctype 的非空流（unitless-length quirks iframe 写入流形）。
        assert_eq!(
            quirks_mode_from_markup("<style id=style></style><div id=test></div>"),
            QuirksMode::Quirks
        );
    }

    #[test]
    fn test_html_doctype_no_quirks() {
        assert_eq!(quirks_mode_from_markup("<!DOCTYPE html><html>"), QuirksMode::NoQuirks);
        assert_eq!(quirks_mode_from_markup("<!doctype HTML>\n<html>"), QuirksMode::NoQuirks);
    }

    #[test]
    fn test_comment_before_doctype() {
        assert_eq!(
            quirks_mode_from_markup("<!-- c --><!-- d -->\n<!DOCTYPE html><html>"),
            QuirksMode::NoQuirks
        );
        // 未闭合注释 → 畸形流按 Quirks 收口。
        assert_eq!(quirks_mode_from_markup("<!-- open"), QuirksMode::Quirks);
    }

    #[test]
    fn test_non_html_name_quirks() {
        assert_eq!(quirks_mode_from_markup("<!DOCTYPE svg><svg>"), QuirksMode::Quirks);
    }

    #[test]
    fn test_limited_quirks_transitional_with_system() {
        // unitless-length limited-quirks 页写入形——4.01 transitional 带 systemId。
        let markup = "<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01 Transitional//EN\" \
                      \"http://www.w3.org/TR/html4/loose.dtd\"><html>";
        assert_eq!(quirks_mode_from_markup(markup), QuirksMode::LimitedQuirks);
    }

    #[test]
    fn test_html4_401_transitional_without_system_quirks() {
        let markup = "<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01 Transitional//EN\"><html>";
        assert_eq!(quirks_mode_from_markup(markup), QuirksMode::Quirks);
    }

    #[test]
    fn test_html4_40_transitional_with_system_quirks() {
        // 4.0 transitional 恒 Quirks（带不带 systemId 皆然；spec 判定表 4.0 形在
        // quirks 前缀表内）。
        let markup = "<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.0 Transitional//EN\" \
                      \"http://www.w3.org/TR/REC-html40/loose.dtd\"><html>";
        assert_eq!(quirks_mode_from_markup(markup), QuirksMode::Quirks);
    }

    #[test]
    fn test_xhtml_10_transitional_limited() {
        let markup = "<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Transitional//EN\" \"x\">";
        assert_eq!(quirks_mode_from_markup(markup), QuirksMode::LimitedQuirks);
    }

    #[test]
    fn test_ibm_system_id_quirks() {
        let markup = "<!DOCTYPE html PUBLIC \"-//W3C//DTD HTML 4.01//EN\" \
                      \"http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd\">";
        assert_eq!(quirks_mode_from_markup(markup), QuirksMode::Quirks);
    }

    #[test]
    fn test_legacy_public_id_quirks() {
        let markup = "<!DOCTYPE html PUBLIC \"-//IETF//DTD HTML 2.0//EN\">";
        assert_eq!(quirks_mode_from_markup(markup), QuirksMode::Quirks);
    }

    #[test]
    fn test_strict_40_no_quirks() {
        let markup = "<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.0//EN\" \
                      \"http://www.w3.org/TR/REC-html40/strict.dtd\"><html>";
        assert_eq!(quirks_mode_from_markup(markup), QuirksMode::NoQuirks);
    }

    #[test]
    fn test_legacy_compat_system_no_quirks() {
        assert_eq!(
            quirks_mode_from_markup("<!DOCTYPE html SYSTEM \"about:legacy-compat\">"),
            QuirksMode::NoQuirks
        );
    }

    #[test]
    fn test_single_quoted_ids() {
        let markup = "<!DOCTYPE html PUBLIC '-//W3C//DTD HTML 4.01 Transitional//EN' 'x'>";
        assert_eq!(quirks_mode_from_markup(markup), QuirksMode::LimitedQuirks);
    }
}
