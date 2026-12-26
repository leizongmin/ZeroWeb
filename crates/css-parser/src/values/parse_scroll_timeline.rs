//! css-scroll-animations-1：scroll-timeline-* / view-timeline-* / timeline-scope
//! 与 animation-timeline 写面文法 + canonical 指定串化 + 计算值串化助手。
//!
//! 覆盖属性：
//! - `scroll-timeline-name` / `view-timeline-name`：`none | <dashed-ident>#`
//! - `scroll-timeline-axis` / `view-timeline-axis`：`<axis>#`（block|inline|x|y）
//! - `timeline-scope`：`none | all | <dashed-ident>#`（none/all 独占）
//! - `view-timeline-inset`：`[ auto | <length-percentage> ]{1,2}#`
//! - `animation-timeline`：
//!   `auto | none | <dashed-ident> | scroll(...) | view(...)` 的逗号列表
//!
//! canonical 细节（由 WPT parsing/computed 页锁定）：
//! - 轴名/滚动器关键字小写；scroll() 省略默认 block/nearest，顺序 scroller 后 axis。
//! - view() 轴 block 省略、inset 缺省 auto、双等值塌缩单值、轴优先串化。
//! - 列表逐项 canonical 后 `", "` 连接。
//!
//! <https://drafts.csswg.org/scroll-animations-1/#scroll-timeline-name>
//! <https://drafts.csswg.org/scroll-animations-1/#scroll-timeline-axis>
//! <https://drafts.csswg.org/scroll-animations-1/#view-timeline-name>
//! <https://drafts.csswg.org/scroll-animations-1/#view-timeline-axis>
//! <https://drafts.csswg.org/scroll-animations-1/#view-timeline-inset>
//! <https://drafts.csswg.org/scroll-animations-1/#propdef-timeline-scope>
//! <https://drafts.csswg.org/scroll-animations-1/#animation-timeline>

use super::parse_animation_range::canonical_offset;
use super::parse_rule_color::split_top_level_commas;

/// `<dashed-ident>` 词法最小面：`--` 后跟 [A-Za-z0-9_-] 或非 ASCII。
fn is_dashed_ident(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() < 3 || b[0] != b'-' || b[1] != b'-' {
        return false;
    }
    b[2..]
        .iter()
        .all(|&c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c == b'\\' || c >= 0x80)
}

fn parse_axis_keyword(tok: &str) -> Option<&'static str> {
    match tok.to_ascii_lowercase().as_str() {
        "block" => Some("block"),
        "inline" => Some("inline"),
        "x" => Some("x"),
        "y" => Some("y"),
        _ => None,
    }
}

fn parse_scroller_keyword(tok: &str) -> Option<&'static str> {
    match tok.to_ascii_lowercase().as_str() {
        "root" => Some("root"),
        "nearest" => Some("nearest"),
        "self" => Some("self"),
        _ => None,
    }
}

/// name 列表（scroll-timeline-name / view-timeline-name）。
pub fn parse_timeline_name_list(v: &str) -> Option<Vec<String>> {
    let segs = split_top_level_commas(v.trim())?;
    if segs.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(segs.len());
    for seg in segs {
        let item = seg.trim();
        if item.is_empty() {
            return None;
        }
        if item.eq_ignore_ascii_case("none") {
            out.push("none".to_string());
        } else if is_dashed_ident(item) {
            out.push(item.to_string());
        } else {
            return None;
        }
    }
    Some(out)
}

/// axis 列表（scroll-timeline-axis / view-timeline-axis）。
pub fn parse_timeline_axis_list(v: &str) -> Option<Vec<String>> {
    let segs = split_top_level_commas(v.trim())?;
    if segs.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(segs.len());
    for seg in segs {
        let item = seg.trim();
        if item.is_empty() || item.chars().any(char::is_whitespace) {
            return None;
        }
        let axis = parse_axis_keyword(item)?;
        out.push(axis.to_string());
    }
    Some(out)
}

/// timeline-scope 列表：none/all 独占；否则纯 dashed-ident 列表。
pub fn parse_timeline_scope_list(v: &str) -> Option<Vec<String>> {
    let segs = split_top_level_commas(v.trim())?;
    if segs.is_empty() {
        return None;
    }
    if segs.len() == 1 {
        let item = segs[0].trim();
        let lower = item.to_ascii_lowercase();
        if lower == "none" || lower == "all" {
            return Some(vec![lower]);
        }
    }
    let mut out = Vec::with_capacity(segs.len());
    for seg in segs {
        let item = seg.trim();
        if item.is_empty() || !is_dashed_ident(item) {
            return None;
        }
        out.push(item.to_string());
    }
    Some(out)
}

fn parse_inset_token_with<F: Fn(&str) -> Option<String>>(tok: &str, resolve: &F) -> Option<String> {
    let t = tok.trim();
    if t.is_empty() || t.chars().any(|c| c == '"' || c == '\'') {
        return None;
    }
    if t.eq_ignore_ascii_case("auto") {
        return Some("auto".to_string());
    }
    resolve(t)
}

fn canonical_inset_pair(tokens: Vec<String>) -> Option<Vec<String>> {
    if tokens.len() > 2 {
        return None;
    }
    if tokens.is_empty() || tokens.len() == 1 {
        return Some(tokens);
    }
    if tokens[0] == tokens[1] {
        return Some(vec![tokens[0].clone()]);
    }
    Some(tokens)
}

fn parse_inset_segment_with<F: Fn(&str) -> Option<String>>(seg: &str, resolve: &F) -> Option<String> {
    let toks = super::parse_animation_range::split_ws_outside_parens(seg.trim());
    if toks.is_empty() || toks.len() > 2 {
        return None;
    }
    let mut insets = Vec::with_capacity(toks.len());
    for tok in toks {
        insets.push(parse_inset_token_with(tok, resolve)?);
    }
    let collapsed = canonical_inset_pair(insets)?;
    Some(collapsed.join(" "))
}

fn parse_inset_list_with<F: Fn(&str) -> Option<String>>(v: &str, resolve: &F) -> Option<Vec<String>> {
    let segs = split_top_level_commas(v.trim())?;
    if segs.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(segs.len());
    for seg in segs {
        out.push(parse_inset_segment_with(seg, resolve)?);
    }
    Some(out)
}

/// view-timeline-inset 指定值解析（canonical 逐段，双等值塌缩单值）。
pub fn parse_view_timeline_inset_list(v: &str) -> Option<Vec<String>> {
    parse_inset_list_with(v, &canonical_offset)
}

/// view-timeline-inset 指定值 fold（CSSOM 写面 canonical 串）。
pub fn fold_view_timeline_inset_specified(v: &str) -> Option<String> {
    Some(parse_view_timeline_inset_list(v)?.join(", "))
}

/// view-timeline-inset computed：逐段长度 resolve（em→px/calc 折叠）。
pub fn view_timeline_inset_computed_css<F: Fn(&str) -> String>(v: &str, resolve_len: &F) -> String {
    if v.trim().is_empty() {
        return "auto".to_string();
    }
    let resolver = |tok: &str| Some(resolve_len(tok));
    match parse_inset_list_with(v, &resolver) {
        Some(list) => list.join(", "),
        None => v.to_string(),
    }
}

fn strip_function<'a>(item: &'a str, name: &str) -> Option<&'a str> {
    if item.len() <= name.len() + 1 {
        return None;
    }
    if !item[..name.len()].eq_ignore_ascii_case(name) {
        return None;
    }
    if item.as_bytes()[name.len()] != b'(' || !item.ends_with(')') {
        return None;
    }
    Some(&item[name.len() + 1..item.len() - 1])
}

fn canonical_scroll_function(inner: &str) -> Option<String> {
    if inner.contains('"') || inner.contains('\'') {
        return None;
    }
    let toks = super::parse_animation_range::split_ws_outside_parens(inner);
    if toks.len() > 2 {
        return None;
    }
    let mut axis: Option<&str> = None;
    let mut scroller: Option<&str> = None;
    for tok in toks {
        if tok.contains('(') || tok.contains(')') {
            return None;
        }
        if let Some(a) = parse_axis_keyword(tok) {
            if axis.is_some() {
                return None;
            }
            axis = Some(a);
        } else if let Some(s) = parse_scroller_keyword(tok) {
            if scroller.is_some() {
                return None;
            }
            scroller = Some(s);
        } else {
            return None;
        }
    }
    let mut parts = Vec::new();
    if let Some(s) = scroller {
        if s != "nearest" {
            parts.push(s.to_string());
        }
    }
    if let Some(a) = axis {
        if a != "block" {
            parts.push(a.to_string());
        }
    }
    Some(format!("scroll({})", parts.join(" ")))
}

fn canonical_view_function<F: Fn(&str) -> Option<String>>(inner: &str, resolve: &F) -> Option<String> {
    if inner.contains('"') || inner.contains('\'') {
        return None;
    }
    let toks = super::parse_animation_range::split_ws_outside_parens(inner);
    let mut axis: Option<&str> = None;
    let mut axis_pos: Option<usize> = None;
    let mut insets: Vec<String> = Vec::new();
    let mut inset_before_axis = 0usize;
    let mut inset_after_axis = 0usize;
    for (idx, tok) in toks.iter().enumerate() {
        if let Some(a) = parse_axis_keyword(tok) {
            if axis.is_some() {
                return None;
            }
            axis = Some(a);
            axis_pos = Some(idx);
        } else {
            let resolved = parse_inset_token_with(tok, resolve)?;
            if axis_pos.is_some() {
                inset_after_axis += 1;
            } else {
                inset_before_axis += 1;
            }
            insets.push(resolved);
        }
    }
    if inset_before_axis > 0 && inset_after_axis > 0 {
        return None;
    }
    let insets = canonical_inset_pair(insets)?;
    // 单值 auto 等价缺省 inset。
    let insets = if insets.len() == 1 && insets[0] == "auto" {
        Vec::new()
    } else {
        insets
    };
    let mut parts = Vec::new();
    if let Some(a) = axis {
        if a != "block" {
            parts.push(a.to_string());
        }
    }
    parts.extend(insets);
    Some(format!("view({})", parts.join(" ")))
}

fn parse_timeline_item_with<F: Fn(&str) -> Option<String>>(item: &str, resolve: &F) -> Option<String> {
    let t = item.trim();
    if t.is_empty() {
        return None;
    }
    let lower = t.to_ascii_lowercase();
    if lower == "auto" || lower == "none" {
        return Some(lower);
    }
    if is_dashed_ident(t) {
        return Some(t.to_string());
    }
    if let Some(inner) = strip_function(t, "scroll") {
        return canonical_scroll_function(inner);
    }
    if let Some(inner) = strip_function(t, "view") {
        return canonical_view_function(inner, resolve);
    }
    None
}

fn parse_timeline_list_with<F: Fn(&str) -> Option<String>>(v: &str, resolve: &F) -> Option<Vec<String>> {
    let segs = split_top_level_commas(v.trim())?;
    if segs.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(segs.len());
    for seg in segs {
        out.push(parse_timeline_item_with(seg, resolve)?);
    }
    Some(out)
}

/// animation-timeline 指定值解析（逐项 canonical 列表）。
pub fn parse_animation_timeline_list(v: &str) -> Option<Vec<String>> {
    parse_timeline_list_with(v, &canonical_offset)
}

/// animation-timeline 指定值 fold（CSSOM 写面 canonical 串）。
pub fn fold_animation_timeline_specified(v: &str) -> Option<String> {
    Some(parse_animation_timeline_list(v)?.join(", "))
}

/// animation-timeline computed：view() 内长度叶按 font-size resolve（em→px/
/// calc 折叠），其余项原样；解析失败保原文。
pub fn animation_timeline_computed_css<F: Fn(&str) -> String>(v: &str, resolve_len: &F) -> String {
    let resolver = |tok: &str| Some(resolve_len(tok));
    match parse_timeline_list_with(v, &resolver) {
        Some(list) => list.join(", "),
        None => v.to_string(),
    }
}

fn shorthand_name_and_rest<'a>(seg: &'a str) -> Option<(String, Vec<&'a str>)> {
    let toks = super::parse_animation_range::split_ws_outside_parens(seg.trim());
    let first = *toks.first()?;
    let name = if first.eq_ignore_ascii_case("none") {
        "none".to_string()
    } else if is_dashed_ident(first) {
        first.to_string()
    } else {
        return None;
    };
    Some((name, toks[1..].to_vec()))
}

/// scroll-timeline 简写：`[ <'scroll-timeline-name'> <'scroll-timeline-axis'>? ]#`。
/// 返回 (names, axes)，两列表等长（axis 缺省 block）。
pub fn parse_scroll_timeline_shorthand(v: &str) -> Option<(Vec<String>, Vec<String>)> {
    let segs = split_top_level_commas(v.trim())?;
    if segs.is_empty() {
        return None;
    }
    let mut names = Vec::with_capacity(segs.len());
    let mut axes = Vec::with_capacity(segs.len());
    for seg in segs {
        let (name, rest) = shorthand_name_and_rest(seg)?;
        if rest.len() > 1 {
            return None;
        }
        let axis = match rest.first() {
            Some(tok) => parse_axis_keyword(tok)?,
            None => "block",
        };
        names.push(name);
        axes.push(axis.to_string());
    }
    Some((names, axes))
}

/// view-timeline 简写：`[ <'view-timeline-name'> [ <'view-timeline-axis'> || <'view-timeline-inset'> ]? ]#`。
/// 返回 (names, axes, insets)，三列表等长（axis 缺省 block、inset 缺省 auto）。
pub fn parse_view_timeline_shorthand(v: &str) -> Option<(Vec<String>, Vec<String>, Vec<String>)> {
    let segs = split_top_level_commas(v.trim())?;
    if segs.is_empty() {
        return None;
    }
    let mut names = Vec::with_capacity(segs.len());
    let mut axes = Vec::with_capacity(segs.len());
    let mut all_insets = Vec::with_capacity(segs.len());
    for seg in segs {
        let (name, rest) = shorthand_name_and_rest(seg)?;
        let mut axis: Option<&str> = None;
        let mut insets: Vec<String> = Vec::new();
        for tok in rest {
            if let Some(a) = parse_axis_keyword(tok) {
                if axis.is_some() {
                    return None;
                }
                axis = Some(a);
            } else {
                if insets.len() >= 2 {
                    return None;
                }
                let resolved = parse_inset_token_with(tok, &canonical_offset)?;
                insets.push(resolved);
            }
        }
        let collapsed = canonical_inset_pair(insets)?;
        let inset = if collapsed.is_empty() {
            "auto".to_string()
        } else {
            collapsed.join(" ")
        };
        names.push(name);
        axes.push(axis.unwrap_or("block").to_string());
        all_insets.push(inset);
    }
    Some((names, axes, all_insets))
}

/// scroll-timeline 简写 canonical 串：axis==block 省略；长手列表长度不等 → 空串
///（Linked property round-trip 不可能，CSSOM shorthand getter 空值语义）。
pub fn serialize_scroll_timeline_shorthand(names: &[String], axes: &[String]) -> String {
    if names.is_empty() || axes.len() != names.len() {
        return String::new();
    }
    let mut parts = Vec::with_capacity(names.len());
    for (name, axis) in names.iter().zip(axes.iter()) {
        if axis == "block" {
            parts.push(name.clone());
        } else {
            parts.push(format!("{name} {axis}"));
        }
    }
    parts.join(", ")
}

/// view-timeline 简写 canonical 串：axis==block 与 inset==auto 省略；
/// 三长手列表长度不等 → 空串。
pub fn serialize_view_timeline_shorthand(names: &[String], axes: &[String], insets: &[String]) -> String {
    if names.is_empty() || axes.len() != names.len() || insets.len() != names.len() {
        return String::new();
    }
    let mut parts = Vec::with_capacity(names.len());
    for ((name, axis), inset) in names.iter().zip(axes.iter()).zip(insets.iter()) {
        let mut part = name.clone();
        if axis != "block" {
            part.push(' ');
            part.push_str(axis);
        }
        if !inset.is_empty() && inset != "auto" {
            part.push(' ');
            part.push_str(inset);
        }
        parts.push(part);
    }
    parts.join(", ")
}
