//! css-animations-2 §animation-trigger / §timeline-trigger 系列解析：
//! `timeline-trigger-name`、`timeline-trigger-source`、`trigger-scope`、
//! `animation-trigger` 的写面文法裁决与 canonical 串化。
//!
//! 语料驱动：scroll-animations/animation-trigger/parsing 四页（name/source/
//! trigger-scope/animation-trigger）。均按顶层逗号列表逐项裁决。
//!
//! - `timeline-trigger-name`：`none | <dashed-ident>`#
//! - `timeline-trigger-source`：`auto | none | <dashed-ident> | scroll() | view()`#
//! - `trigger-scope`：`none | all | <dashed-ident>#`（none/all 独占）
//! - `animation-trigger`：`none | <dashed-ident> <trigger-action>{1,2}`#
//!
//! scroll()/view() 的 canonical 形对齐 css-scroll-animations-1 #scroll-notation/
//! #view-notation：缺省轴 block 省略、缺省 scroller nearest 省略、scroller 排在
//! axis 前；view() 的 auto inset 省略、双值相等折叠为单值。

use super::parse_animation_range::{canonical_offset, split_ws_outside_parens};
use super::parse_rule_color::split_top_level_commas;

/// `<dashed-ident>` 最小文法面：`--` 前缀 + 至少一字符 ident 续体（允许
/// `---aBc`；拒绝裸 `-abc`/字符串/函数/空白）。FIXME: CSS 转义序列未实现。
fn is_dashed_ident(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("--") else {
        return false;
    };
    if rest.is_empty() {
        return false;
    }
    rest.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || !c.is_ascii())
}

fn split_commas_trimmed(v: &str) -> Option<Vec<&str>> {
    let t = v.trim();
    if t.is_empty() {
        return None;
    }
    let parts = split_top_level_commas(t)?;
    if parts.is_empty() || parts.iter().any(|p| p.trim().is_empty()) {
        return None;
    }
    Some(parts.into_iter().map(str::trim).collect())
}

/// `timeline-trigger-name` 写面文法裁决 + canonical 列表存储。
pub fn parse_timeline_trigger_name_list(v: &str) -> Option<Vec<String>> {
    let parts = split_commas_trimmed(v)?;
    let mut out = Vec::with_capacity(parts.len());
    for p in parts {
        if p.eq_ignore_ascii_case("none") {
            out.push("none".to_string());
        } else if is_dashed_ident(p) {
            out.push(p.to_string());
        } else {
            return None;
        }
    }
    Some(out)
}

/// `trigger-scope` 写面文法裁决 + canonical 列表存储（none/all 独占）。
pub fn parse_trigger_scope_list(v: &str) -> Option<Vec<String>> {
    let parts = split_commas_trimmed(v)?;
    if parts.len() == 1 {
        if parts[0].eq_ignore_ascii_case("none") {
            return Some(vec!["none".to_string()]);
        }
        if parts[0].eq_ignore_ascii_case("all") {
            return Some(vec!["all".to_string()]);
        }
    }
    let mut out = Vec::with_capacity(parts.len());
    for p in parts {
        if !is_dashed_ident(p) {
            return None;
        }
        out.push(p.to_string());
    }
    Some(out)
}

fn function_inner<'a>(tok: &'a str, name: &str) -> Option<&'a str> {
    let open = tok.find('(')?;
    if !tok[..open].eq_ignore_ascii_case(name) || !tok.ends_with(')') {
        return None;
    }
    // 仅接受整值函数：闭合 ')' 必须是末字符（ends_with 已保证）；内参剥壳。
    Some(&tok[open + 1..tok.len() - 1])
}

/// scroll( <axis>? <scroller>? ) canonical 串化。
fn canonical_scroll_function(tok: &str) -> Option<String> {
    let inner = function_inner(tok, "scroll")?;
    let mut axis: Option<String> = None;
    let mut scroller: Option<String> = None;
    for raw in split_ws_outside_parens(inner.trim()) {
        let l = raw.to_ascii_lowercase();
        match l.as_str() {
            "block" | "inline" | "x" | "y" => {
                if axis.is_some() {
                    return None;
                }
                axis = Some(l);
            }
            "root" | "nearest" | "self" => {
                if scroller.is_some() {
                    return None;
                }
                scroller = Some(l);
            }
            _ => return None,
        }
    }
    let mut parts = Vec::new();
    if let Some(sc) = scroller
        && sc != "nearest"
    {
        parts.push(sc);
    }
    if let Some(ax) = axis
        && ax != "block"
    {
        parts.push(ax);
    }
    Some(format!("scroll({})", parts.join(" ")))
}

/// view( <axis>? <inset>{0,2} ) canonical 串化；axis 只允许在所有 inset 之前
/// 或之后（`view(1px y 3px)` invalid）。
fn canonical_view_function(tok: &str) -> Option<String> {
    let inner = function_inner(tok, "view")?;
    let toks = split_ws_outside_parens(inner.trim());
    let mut axis: Option<String> = None;
    let mut insets: Vec<String> = Vec::new();
    let mut axis_after_insets = false;
    for raw in toks {
        let l = raw.to_ascii_lowercase();
        if matches!(l.as_str(), "block" | "inline" | "x" | "y") {
            if axis.is_some() {
                return None;
            }
            if !insets.is_empty() {
                axis_after_insets = true;
            }
            axis = Some(l);
        } else if l == "auto" {
            if axis_after_insets {
                return None;
            }
            insets.push("auto".to_string());
        } else {
            let canon = canonical_offset(&l)?;
            if axis_after_insets {
                return None;
            }
            insets.push(canon);
        }
        if insets.len() > 2 {
            return None;
        }
    }
    let mut parts = Vec::new();
    if let Some(ax) = axis
        && ax != "block"
    {
        parts.push(ax);
    }
    match insets.len() {
        0 => {}
        1 => {
            if insets[0] != "auto" {
                parts.push(insets[0].clone());
            }
        }
        2 => {
            let (s, e) = (&insets[0], &insets[1]);
            if !(s == "auto" && e == "auto") {
                if s == e {
                    parts.push(s.clone());
                } else {
                    parts.push(s.clone());
                    parts.push(e.clone());
                }
            }
        }
        _ => return None,
    }
    Some(format!("view({})", parts.join(" ")))
}

fn canonical_trigger_source_item(seg: &str) -> Option<String> {
    let lower = seg.to_ascii_lowercase();
    if lower == "auto" || lower == "none" {
        return Some(lower);
    }
    if is_dashed_ident(seg) {
        return Some(seg.to_string());
    }
    if lower.starts_with("scroll(") {
        return canonical_scroll_function(seg);
    }
    if lower.starts_with("view(") {
        return canonical_view_function(seg);
    }
    None
}

/// `timeline-trigger-source` 写面文法裁决 + canonical 列表存储。
pub fn parse_timeline_trigger_source_list(v: &str) -> Option<Vec<String>> {
    let parts = split_commas_trimmed(v)?;
    let mut out = Vec::with_capacity(parts.len());
    for p in parts {
        out.push(canonical_trigger_source_item(p)?);
    }
    Some(out)
}

fn is_trigger_action(tok: &str) -> bool {
    matches!(
        tok,
        "play" | "pause" | "reset" | "play-once" | "play-forwards" | "play-backwards" | "replay" | "none"
    )
}

/// `animation-trigger` 写面文法裁决 + canonical 列表存储。
pub fn parse_animation_trigger_list(v: &str) -> Option<Vec<String>> {
    let parts = split_commas_trimmed(v)?;
    let mut out = Vec::with_capacity(parts.len());
    for p in parts {
        if p.eq_ignore_ascii_case("none") {
            out.push("none".to_string());
            continue;
        }
        let toks = split_ws_outside_parens(p);
        if toks.len() < 2 || toks.len() > 3 {
            return None;
        }
        let name = toks[0];
        if !is_dashed_ident(name) {
            return None;
        }
        let mut actions = Vec::new();
        for t in &toks[1..] {
            let l = t.to_ascii_lowercase();
            if !is_trigger_action(&l) {
                return None;
            }
            actions.push(l);
        }
        out.push(format!("{} {}", name, actions.join(" ")));
    }
    Some(out)
}
