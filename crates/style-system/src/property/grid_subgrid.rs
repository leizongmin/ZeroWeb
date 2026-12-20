//! CSS Grid `subgrid` 文法（刀 k380）。
//!
//! `grid-template-columns/rows: subgrid <line-name-list>?` 文法受理与
//! resolved-value 线名展开单源。三写门（style apply / CSS.supports / CSSOM
//! setter）经 [`super::parse::parse_grid_template_track_list`] 共用本模块；
//! apply routing 消费 [`is_grid_template_subgrid_value`] 分流侧槽存储；engine
//! gCS resolved 三臂消费 [`is_grid_template_subgrid_value`] 与
//! [`expand_grid_subgrid_line_names`]。
//!
//! 语料实证（非推演）：WPT css-grid/subgrid 2 页（nogrid 50F 原文回显池 +
//! invalid 14F none 池）与 css-grid-3 lanes tentative 2 页（span 展开池），
//! 勘形与通道账见 `.acceptance/wptfyi-css/k380/probe-notes.md`。
//!
//! 布局隔离不变式（v4）：subgrid 声明在 cascade.rs 不入 typed 级联竞争
//! （k380 前解析弃置同构——下位合法声明照常胜出），旁表捕获的最高优先级
//! subgrid 声明值经 `@subgrid-` 伪键延迟写入 ComputedStyle `*_subgrid`
//! raw-only 侧槽；apply 面 subgrid 分支只服务 supports/setter/var() 直通且
//! typed 槽不触碰（先序声明值存活）——subgrid-baseline-011 域
//! cascade-fallthrough 布局世界恒等（v3 typed=None 翻转会抹掉级联回落胜者，
//! P2F 实证）。typed 槽永不携带 subgrid 串＝converter 零感知。
//!
//! FIXME: taffy 无 subgrid 布局——布局语义（真轨道继承）随专用枚举变体刀
//! （k379 Route A 挂账）一并补。
//!
//! <https://drafts.csswg.org/css-grid-2/#subgrids>

use super::parse::{
    find_top_level_comma, grid_line_names_supported, grid_track_function_inner, tokenize_grid_track_list,
};

/// `subgrid` 文法值解析入口：值以 `subgrid` 关键字（ASCII 大小写不敏感）开头
/// 时走 subgrid 文法，返回 canonical 全值（关键字归小写、token 原文保序——
/// 线名大小写敏感、repeat 实参原样）；`None`＝非 subgrid 形，调用方走普通
/// track-list 文法。
pub fn parse_grid_subgrid_value(value: &str) -> Option<String> {
    const KW_LEN: usize = "subgrid".len();
    if !(value.len() >= KW_LEN
        && value.is_char_boundary(KW_LEN)
        && value[..KW_LEN].eq_ignore_ascii_case("subgrid")
        && value[KW_LEN..]
            .chars()
            .next()
            .is_none_or(|c: char| c.is_ascii_whitespace()))
    {
        return None;
    }
    let rest = value[KW_LEN..].trim();
    if rest.is_empty() {
        // 裸 `subgrid` 合法（nogrid/invalid 页 oracle 首断言形）。
        return Some("subgrid".to_string());
    }
    let tokens = tokenize_grid_track_list(rest)?;
    if tokens.is_empty() {
        return None;
    }
    for token in &tokens {
        if is_line_names_token_loose(token) {
            continue;
        }
        // <repeat()> 体只取线名组，不收 track-size；计数 integer[1,∞]|auto-fill
        // （auto-fit 非 subgrid 文法，css-grid-2 §subgrids，拒绝）。
        let inner = grid_track_function_inner(token, "repeat")?;
        let comma = find_top_level_comma(inner)?;
        let count = inner[..comma].trim();
        let body = tokenize_grid_track_list(inner[comma + 1..].trim())?;
        if body.is_empty() || body.iter().any(|t| !is_line_names_token_loose(t)) {
            return None;
        }
        let subgrid_count = count.eq_ignore_ascii_case("auto-fill") || count.parse::<usize>().is_ok_and(|n| n > 0);
        if !subgrid_count {
            return None;
        }
    }
    Some(format!("subgrid {}", tokens.join(" ")))
}

/// 声明值是否 subgrid 文法 canonical 形。canonical 关键字恒小写（本模块解析
/// 唯一产出源），`subgrid` 全等或 `subgrid ` 前缀即判成立。
pub fn is_grid_template_subgrid_value(value: &str) -> bool {
    value == "subgrid" || value.starts_with("subgrid ")
}

/// resolved-value 线名展开（css-grid-2 §subgrid-expanded-tracking）：lanes/有效
/// subgrid 轴 computed 串化按轴 span 展开——每线位一组线名（格数 = span+1）；
/// 整数 repeat 平铺后按格数截断；auto-fill 以非 repeat 组数的余位容量取整
/// （`repeat(auto-fill, [a])` span 2 → `[a] [a] [a]`）；组数不足补空组
/// （`subgrid [a]` span 2 → `[a] [] []`）。oracle 形：css-grid-3 lanes
/// grid-*-subgrid-computed tentative 页。
///
/// <https://drafts.csswg.org/css-grid-2/#subgrid-expanded-tracking>
pub fn expand_grid_subgrid_line_names(declared: &str, span: u32) -> String {
    let rest = declared.strip_prefix("subgrid").unwrap_or("").trim();
    let tokens = tokenize_grid_track_list(rest).unwrap_or_default();
    let line_slots = span.saturating_add(1).max(1) as usize;
    // 顺序源展开：线名组直落；整数 repeat 平铺；auto-fill 占位待容量求值。
    enum Source {
        Group(Vec<String>),
        Fill(Vec<Vec<String>>),
    }
    let mut sources: Vec<Source> = Vec::new();
    let mut fixed = 0usize;
    for token in &tokens {
        if let Some(names) = line_names_group(token) {
            fixed += 1;
            sources.push(Source::Group(names));
            continue;
        }
        let Some(inner) = grid_track_function_inner(token, "repeat") else {
            continue;
        };
        let Some(comma) = find_top_level_comma(inner) else {
            continue;
        };
        let count = inner[..comma].trim();
        let body: Vec<Vec<String>> = tokenize_grid_track_list(inner[comma + 1..].trim())
            .unwrap_or_default()
            .iter()
            .filter_map(|t| line_names_group(t))
            .collect();
        if body.is_empty() {
            continue;
        }
        if count.eq_ignore_ascii_case("auto-fill") {
            sources.push(Source::Fill(body));
        } else if let Ok(n) = count.parse::<usize>() {
            fixed += n.max(1) * body.len();
            for _ in 0..n.max(1) {
                for group in &body {
                    sources.push(Source::Group(group.clone()));
                }
            }
        }
    }
    // auto-fill 各按序取余位容量（多 fill 顺序分摊；oracle 单 fill 形）。
    let mut fill_remaining = line_slots.saturating_sub(fixed);
    let mut groups: Vec<Vec<String>> = Vec::new();
    for source in sources {
        match source {
            Source::Group(names) => groups.push(names),
            Source::Fill(body) => {
                let per = body.len();
                let n = fill_remaining / per;
                fill_remaining -= n * per;
                for _ in 0..n {
                    groups.extend(body.iter().cloned());
                }
            }
        }
    }
    groups.resize(line_slots, Vec::new());
    let rendered = groups
        .iter()
        .map(|g| format!("[{}]", g.join(" ")))
        .collect::<Vec<_>>()
        .join(" ");
    if rendered.is_empty() {
        "subgrid".to_string()
    } else {
        format!("subgrid {}", rendered)
    }
}

/// subgrid 域线名组验证：放行空组 `[]`（css-grid-2 `<line-names> = '['
/// <custom-ident>* ']'` 允许空；全域 [`grid_line_names_supported`] 要求非空
/// count>0，subgrid 域局部放宽零全域漂移）。
/// FIXME: 普通 track 文法的空组放行随文法刀一并勘形。
fn is_line_names_token_loose(token: &str) -> bool {
    token == "[]" || grid_line_names_supported(token)
}

/// 线名组 token → 名单（`[]` → 空组；名单用空白切分，名字内无空白）。
fn line_names_group(token: &str) -> Option<Vec<String>> {
    if !is_line_names_token_loose(token) {
        return None;
    }
    let names = token.strip_prefix('[')?.strip_suffix(']')?;
    Some(names.split_whitespace().map(str::to_string).collect())
}

#[cfg(test)]
mod k380_grid_subgrid_tests {
    use super::*;

    /// nogrid 页 oracle 形（expected＝specified 原文）：解析受理＋canonical
    /// 等于原文（输入已 canonical 空格形）。
    #[test]
    fn k380_subgrid_grammar_accepts_oracle_forms() {
        for form in [
            "subgrid",
            "subgrid []",
            "subgrid [a]",
            "subgrid [a] [b]",
            "subgrid [] [b]",
            "subgrid [a] [b] [b] [c]",
            "subgrid [a b c] [d] [e f]",
            "subgrid repeat(auto-fill, [c])",
            "subgrid repeat(auto-fill, [])",
            "subgrid repeat(auto-fill, [c]) [g] [h i]",
            "subgrid [a] repeat(auto-fill, [c] [d e])",
            "subgrid repeat(2, [] [a] [])",
            "subgrid repeat(2, [] [] []) repeat(auto-fill, [] [] [])",
            "subgrid [a] [b c] repeat(2, [d e]) [f] [g h] repeat(auto-fill, [i] [j k]) [l] repeat(2, [m n]) [o]",
        ] {
            assert_eq!(
                parse_grid_subgrid_value(form).as_deref(),
                Some(form),
                "subgrid oracle 形受理: {form}"
            );
        }
    }

    /// 关键字 ASCII 大小写不敏感、canonical 归小写；线名大小写保真。
    #[test]
    fn k380_subgrid_keyword_case_canonicalized() {
        assert_eq!(parse_grid_subgrid_value("SUBGRID [a]"), Some("subgrid [a]".to_string()));
        assert_eq!(parse_grid_subgrid_value("SubGrid []"), Some("subgrid []".to_string()));
    }

    /// 非 subgrid 文法拒绝：track-size 混入、auto-fit 计数、零计数、空 repeat 体、
    /// 非关键字同前缀词。
    #[test]
    fn k380_subgrid_grammar_rejects_non_line_name_forms() {
        for form in [
            "subgrid 100px",
            "subgrid [a] 1fr",
            "subgrid repeat(auto-fit, [a])",
            "subgrid repeat(0, [a])",
            "subgrid repeat(2, 100px)",
            "subgrid repeat(auto-fill)",
            "subgrid [a",
            "subgridfoo",
            "subgridfoo [a]",
        ] {
            assert!(parse_grid_subgrid_value(form).is_none(), "subgrid 非法形拒绝: {form}");
        }
    }

    /// engine gCS 门判定：canonical 形成立，普通 track 串/空串不成立。
    #[test]
    fn k380_is_subgrid_value_gate() {
        assert!(is_grid_template_subgrid_value("subgrid"));
        assert!(is_grid_template_subgrid_value("subgrid [a] []"));
        assert!(!is_grid_template_subgrid_value("none"));
        assert!(!is_grid_template_subgrid_value("[a] auto"));
        assert!(!is_grid_template_subgrid_value("repeat(2, 100px)"));
        assert!(!is_grid_template_subgrid_value(""));
    }

    /// lanes 页 oracle 展开形（span 2 → 线位格数 3）逐条对上。
    #[test]
    fn k380_expansion_matches_lanes_oracle() {
        let cases = [
            ("subgrid", "subgrid [] [] []"),
            ("subgrid [a]", "subgrid [a] [] []"),
            ("subgrid [a] [b]", "subgrid [a] [b] []"),
            ("subgrid [a] [] [b]", "subgrid [a] [] [b]"),
            ("subgrid repeat(auto-fill, [a])", "subgrid [a] [a] [a]"),
            ("subgrid repeat(2, [a] [b])", "subgrid [a] [b] [a]"),
            ("subgrid [a] repeat(auto-fill, [b]) [c]", "subgrid [a] [b] [c]"),
        ];
        for (declared, expected) in cases {
            assert_eq!(
                expand_grid_subgrid_line_names(declared, 2),
                expected,
                "lanes 展开 oracle 形: {declared}"
            );
        }
    }

    /// 缺省 span（1 → 格数 2）与空 repeat 体退化路径。
    #[test]
    fn k380_expansion_default_span_and_degenerate_fill() {
        assert_eq!(expand_grid_subgrid_line_names("subgrid [a]", 1), "subgrid [a] []");
        assert_eq!(
            expand_grid_subgrid_line_names("subgrid repeat(auto-fill, [a] [b])", 1),
            "subgrid [a] [b]"
        );
        // 格数 1 时单组 fill 恰填满（余位 1 → 1 次填充）。
        assert_eq!(
            expand_grid_subgrid_line_names("subgrid repeat(auto-fill, [a])", 0),
            "subgrid [a]"
        );
        // fill 容量不足一轮（余位 1 < 体 2 组）→ 零填充，空组补齐。
        assert_eq!(
            expand_grid_subgrid_line_names("subgrid [x] repeat(auto-fill, [a] [b])", 1),
            "subgrid [x] []"
        );
    }
}
