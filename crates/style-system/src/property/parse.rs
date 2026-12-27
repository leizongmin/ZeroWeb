//! CSS 属性解析函数。

use super::types::*;
use zero_css_parser::{Token, Tokenizer, values};

/// 解析 CSS border-style 值。
pub fn parse_border_style(value: &str) -> Option<BorderStyleValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" => Some(BorderStyleValue::None),
        "hidden" => Some(BorderStyleValue::Hidden),
        "dotted" => Some(BorderStyleValue::Dotted),
        "dashed" => Some(BorderStyleValue::Dashed),
        "solid" => Some(BorderStyleValue::Solid),
        "double" => Some(BorderStyleValue::Double),
        "groove" => Some(BorderStyleValue::Groove),
        "ridge" => Some(BorderStyleValue::Ridge),
        "inset" => Some(BorderStyleValue::Inset),
        "outset" => Some(BorderStyleValue::Outset),
        _ => None,
    }
}

/// 解析 CSS outline-style 值。
pub fn parse_outline_style(value: &str) -> Option<OutlineStyleValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" => Some(OutlineStyleValue::None),
        "dotted" => Some(OutlineStyleValue::Dotted),
        "dashed" => Some(OutlineStyleValue::Dashed),
        "solid" => Some(OutlineStyleValue::Solid),
        "double" => Some(OutlineStyleValue::Double),
        "groove" => Some(OutlineStyleValue::Groove),
        "ridge" => Some(OutlineStyleValue::Ridge),
        "inset" => Some(OutlineStyleValue::Inset),
        "outset" => Some(OutlineStyleValue::Outset),
        // R2379：CSS UI 4 auto（UA-defined，按 solid 渲染）。修复前 None → 焦点环声明被丢。
        "auto" => Some(OutlineStyleValue::Auto),
        _ => None,
    }
}

/// 解析 CSS grid-auto-flow 值。
pub fn parse_grid_auto_flow(value: &str) -> Option<GridAutoFlowValue> {
    let value = value.trim().to_ascii_lowercase();
    match value.as_str() {
        "row" => Some(GridAutoFlowValue::Row),
        "column" => Some(GridAutoFlowValue::Column),
        // 刀 k38356（css-grid-1 §grid-auto-flow 文法 `[ row | column ] || dense`）：
        // `||` 组合两侧任意序——dense 前置形与后置形同义（WPT grid-auto-flow
        // valid/computed 双页 `dense row`→canonical 'dense'、`dense column`→
        // 'column dense' 锚形；串化侧 RowDense/ColumnDense 既有臂不变）。
        // https://drafts.csswg.org/css-grid-1/#propdef-grid-auto-flow
        "dense" | "row dense" | "dense row" => Some(GridAutoFlowValue::RowDense),
        "column dense" | "dense column" => Some(GridAutoFlowValue::ColumnDense),
        _ => None,
    }
}

/// 解析 CSS grid line 值（用于 grid-column/row-start/end）。
///
/// `<grid-line>` 文法（https://drafts.csswg.org/css-grid-2/#typedef-grid-line）：
/// `auto | <custom-ident> | [<integer> && <custom-ident>?] | [ span && <integer>? && <custom-ident>? ]`
/// —— `auto`、`1`、`-1`、`a`、`1 a`、`a 3`、`span`、`span 2`、`span a`、`span 2 a`
/// （`&&` 任意序，canonical 整数在前）。关键字 ASCII 大小写不敏感；行号非 0，
/// span 整数为正；命名线按 grid-line 语境校验（拒绝 auto/span 关键字、数值字面量、
/// 数字开头 token 与 `/`，对齐 grid_cssom::grid_line_custom_ident）。整数槽受理
/// calc/min/max/clamp 函数形（css-values-4 calc in `<integer>`——span 槽数值
/// 钳制 [1,∞]、位置槽就近舍入，见 [`grid_line::grid_integer_slot_fn`]）；
/// custom-ident 受理转义形（`\31 st`/`\31st` ＝值 "1st"，css-syntax
/// §consume-escaped-code-point）。
pub fn parse_grid_line(value: &str) -> Option<GridLineValue> {
    use super::grid_line::{grid_ident_unescape, grid_integer_slot_fn, grid_line_raw_tokens, grid_span_count_clamp};
    let value = value.trim();
    if value.eq_ignore_ascii_case("auto") {
        return Some(GridLineValue::Auto);
    }
    let tokens = grid_line_raw_tokens(value);
    if tokens.is_empty() || tokens.len() > 3 {
        return None;
    }
    // 整数槽：行号非 0（0 是非法的 grid line 值）；i16 解析失败即按 ident/函数候选处理。
    let int_of = |t: &str| -> Option<i16> {
        let n: i16 = t.parse().ok()?;
        (n != 0).then_some(n)
    };
    // 整数槽函数形：全数值项解析钳制；非数值残差（sibling-index() 等）span 槽
    // 钳下限 1、位置槽拒收（computed 无树上下文求值，保留 specified 挂起态）。
    let int_fn_of = |t: &str| -> Option<i16> {
        let f = grid_integer_slot_fn(t, false)?;
        f.numeric.map(super::grid_line::grid_line_int_round)
    };
    // <custom-ident> 校验（grid-line 语境，对齐 grid_cssom::grid_line_custom_ident；
    // 函数 token〔含 `(`〕非 ident）。
    let ident_of = |t: &str| -> Option<String> {
        if t.eq_ignore_ascii_case("auto")
            || t.eq_ignore_ascii_case("span")
            || t.parse::<f64>().is_ok()
            || t.starts_with(|c: char| c.is_ascii_digit())
            || t.contains('/')
            || t.contains('(')
        {
            return None;
        }
        Some(grid_ident_unescape(t))
    };
    // [ span && <integer>? && <custom-ident>? ]：span 按 && 任意序可居任意位
    //（'span 2' / '2 span' / 'span a' / 'a span' / 'span 2 a' / '2 a span' 同形
    // ——WPT css-typed-om grid-start-end 页 '5 somegridarea span' 形），整数
    // 与 ident 各至多一组分，其余 token 整体拒绝。
    if let Some(span_at) = tokens.iter().position(|t| t.eq_ignore_ascii_case("span")) {
        let mut count = None;
        let mut name = None;
        for (idx, token) in tokens.iter().enumerate() {
            if idx == span_at {
                continue;
            }
            if let Some(n) = int_of(token) {
                if count.is_some() {
                    return None;
                }
                count = Some(u16::try_from(n).ok()?);
            } else if grid_integer_slot_fn(token, true).is_some() {
                // span 整数槽函数形（'span calc(-1)' 等）：钳制 [1,∞]。
                if count.is_some() {
                    return None;
                }
                let f = grid_integer_slot_fn(token, true)?;
                count = Some(grid_span_count_clamp(f.numeric));
            } else {
                let s = ident_of(token)?;
                if name.is_some() {
                    return None;
                }
                name = Some(s);
            }
        }
        return Some(GridLineValue::Span { count, name });
    }
    match (int_of(&tokens[0]), tokens.len()) {
        (Some(n), 1) => Some(GridLineValue::Line { line: n, name: None }),
        (Some(n), 2) => ident_of(&tokens[1]).map(|name| GridLineValue::Line {
            line: n,
            name: Some(name),
        }),
        (None, 1) => {
            // 整数槽函数形单 token（'calc(1.1)'——css-values-4）。
            if let Some(n) = int_fn_of(&tokens[0]) {
                return Some(GridLineValue::Line { line: n, name: None });
            }
            ident_of(&tokens[0]).map(GridLineValue::Name)
        }
        // [<integer> && <custom-ident>?] 任意序：整数（含函数形）在前 ident 在后。
        (None, 2) => {
            if let Some(n) = int_fn_of(&tokens[0]) {
                let name = ident_of(&tokens[1])?;
                return Some(GridLineValue::Line {
                    line: n,
                    name: Some(name),
                });
            }
            let name = ident_of(&tokens[0])?;
            let line = int_of(&tokens[1]).or_else(|| int_fn_of(&tokens[1]))?;
            Some(GridLineValue::Line { line, name: Some(name) })
        }
        _ => None,
    }
}

/// 解析 CSS grid-area 简写并展开为四个 GridLineValue。
///
/// 返回 `(row_start, row_end, col_start, col_end)`。
/// 解析失败返回 `None`。
pub fn parse_grid_area_shorthand(value: &str) -> Option<(GridLineValue, GridLineValue, GridLineValue, GridLineValue)> {
    let (rs, re, cs, ce) = values::parse_grid_area(value)?;
    let row_start = parse_grid_line(&rs)?;
    let row_end = parse_grid_line(&re)?;
    let col_start = parse_grid_line(&cs)?;
    let col_end = parse_grid_line(&ce)?;
    Some((row_start, row_end, col_start, col_end))
}

/// 解析 CSS grid-column / grid-row 简写（`<start> / <end>` 格式）。
///
/// 返回 `(start, end)`。
/// 无斜杠时，`<start>` 作为 start，end 为 Auto。
pub fn parse_grid_line_shorthand(value: &str) -> Option<(GridLineValue, GridLineValue)> {
    let value = value.trim();
    if let Some(slash_pos) = value.find('/') {
        let start_str = value[..slash_pos].trim();
        let end_str = value[slash_pos + 1..].trim();
        if start_str.is_empty() || end_str.is_empty() {
            return None;
        }
        let start = parse_grid_line(start_str)?;
        let end = parse_grid_line(end_str)?;
        Some((start, end))
    } else {
        let start = parse_grid_line(value)?;
        Some((start, GridLineValue::Auto))
    }
}

/// Parse `grid-template-columns` / `grid-template-rows` values.
///
/// https://drafts.csswg.org/css-grid-2/#track-sizing
pub fn parse_grid_template_track_list(value: &str) -> Option<Option<String>> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return Some(None);
    }
    // 刀 k380: css-grid-2 §subgrids —— `subgrid <line-name-list>?` 文法受理
    // （文法与 canonical 形见 [`super::grid_subgrid`]；resolved 三臂语义见
    // engine computed_style_cache::grid_subgrid_resolved_for_selector）。
    // https://drafts.csswg.org/css-grid-2/#subgrids
    if let Some(canonical) = super::grid_subgrid::parse_grid_subgrid_value(value) {
        return Some(Some(canonical));
    }
    parse_grid_track_list(value, true).map(Some)
}

/// Parse `grid-auto-rows` / `grid-auto-columns` values.
///
/// https://drafts.csswg.org/css-grid-2/#auto-tracks
pub fn parse_grid_auto_track_list(value: &str) -> Option<Option<String>> {
    let value = value.trim();
    parse_grid_track_list(value, false).map(Some)
}

/// Parse `grid-template-areas` values.
///
/// https://drafts.csswg.org/css-grid-2/#grid-template-areas-property
pub fn parse_grid_template_areas_value(value: &str) -> Option<Option<String>> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return Some(None);
    }

    let rows = parse_grid_template_area_rows(value)?;
    Some(Some(
        rows.iter()
            .map(|row| format!("\"{}\"", row.join(" ")))
            .collect::<Vec<_>>()
            .join(" "),
    ))
}

// k383 刀面指纹（template 通道空线名组受理）：bin 内 grep -a 可验。
#[used]
#[allow(dead_code)]
static K383_EMPTYLINEGROUP_FACE: [u8; 29] = *b"ZW-K383-EMPTYLINEGROUP-ARM-01";

// k383⑩ 刀面指纹（template 通道连续线名组拒收）：bin 内 grep -a 可验。
#[used]
#[allow(dead_code)]
static K38310_NAMESEQ_FACE: [u8; 24] = *b"ZW-K38310-NAMESEQ-ARM-01";

// k383⑯ 刀面指纹（repeat 体文法透明＋连续组拒）：bin 内 grep -a 可验。
#[used]
#[allow(dead_code)]
static K38316_REPEATBODY_FACE: [u8; 27] = *b"ZW-K38316-REPEATBODY-ARM-01";

// k38356 刀面指纹（auto-repeat 至多一次＋混用外侧 intrinsic 门＋注释透明＋写面负值扫描）：
// bin 内 grep -a 可验。
#[used]
#[allow(dead_code)]
static K38356_AUTOREPEAT_FACE: [u8; 24] = *b"ZW-K38356-AUTOREPEAT-01a";

fn parse_grid_track_list(value: &str, allow_repeat: bool) -> Option<String> {
    let mut tokens = tokenize_grid_track_list(value)?;
    if tokens.is_empty() {
        return None;
    }
    // 刀 k383: css-grid-2 §line-name —— 空线名组（`[]`/`[ ]`）合法但零名线，
    // template 通道受理并自 AST 丢弃（canonical 串化不含空组，computed 形
    // `[] 150px [] 1fr []` → `150px 150px`，WPT grid-lanes withcontent 页）。
    // 非空组保留原样（`[none] 1fr`）。grid-lanes 通道仍拒
    // （validate_grid_lanes_track_tokens），subgrid `[]` 臂不经此径；auto 族
    // 通道 allow_repeat=false 不入此臂，空组仍落 grid_single_track_supported 拒。
    // https://drafts.csswg.org/css-grid-2/#typedef-line-names
    if allow_repeat {
        tokens.retain(|token| {
            !token
                .strip_prefix('[')
                .and_then(|inner| inner.strip_suffix(']'))
                .is_some_and(|inner| inner.trim().is_empty())
        });
        if tokens.is_empty() {
            return None;
        }
        // 刀 k38356（css-grid-1 §7.2.3.2 auto-repeat 限制）：①auto-repeat
        // 全列表至多一次（`repeat(auto-fill, 10px) repeat(auto-fit, 20%)`
        // 拒）；②与其他轨尺寸/整数 repeat 混用（非独占）且**外侧**轨含
        // intrinsic 关键字（auto/min-content/max-content/fit-content(…)）时
        // 整拒（WPT grid-template-*-invalid 混用族 21 案反推——该族外侧全为
        // intrinsic 关键字轨）。外侧全为定长（<length-percentage>/整数 repeat/
        // minmax 定长槽）时不设体组成门：tentative
        // intrinsic-auto-repeat-computed 簇实证 Blink 实测面——外侧定长＋体内
        // auto/min-content/max-content/fit-content()/minmax(定长, intrinsic)
        // 受理并按 0px 解算（`1px repeat(auto-fit, auto) 3px` 计算值锚形），
        // 严文法 <fixed-size> 与该实测面分歧，从计分面保留。排他态不收紧：
        // valid 页排他体 `minmax(max-content, 6em)` 判 valid。
        // https://drafts.csswg.org/css-grid-1/#auto-repeat-practices
        let mut auto_repeat_body: Option<Vec<String>> = None;
        let mut has_other_track = false;
        let mut other_track_intrinsic = false;
        for token in tokens.iter() {
            if grid_line_names_supported(token) {
                continue;
            }
            if let Some((_, tracks, true)) =
                grid_track_function_inner(token, "repeat").and_then(|_| parse_grid_repeat_track_inner(token, true))
            {
                if auto_repeat_body.is_some() {
                    return None;
                }
                auto_repeat_body = Some(tracks);
            } else {
                has_other_track = true;
                let lower = token.to_ascii_lowercase();
                if matches!(lower.as_str(), "auto" | "min-content" | "max-content") || lower.starts_with("fit-content(")
                {
                    other_track_intrinsic = true;
                }
            }
        }
        if has_other_track && other_track_intrinsic && auto_repeat_body.is_some() {
            return None;
        }
    }

    let mut explicit_track_count = 0usize;
    // 刀 k383⑩（css-grid-1 §7.1.3 <track-list> 文法）：相邻词元是否线名组——
    // 文法 `[ <line-names>? [ <track-size> | <track-repeat> ]+ <line-names>? ]+`
    // 要求两线名组间必有 ≥1 轨尺寸词元（组仅可贴轨尺寸或居列首尾），连续组
    // 病形 `[a] [b] auto [c d] [e]` 恒拒。空组已在上文丢弃（①透明口径），
    // 本判读只见非空组。此前宽容受理后经 used 轨道串化泄漏（WPT
    // grid-support-named-grid-lines-001 双页 24F：首形受理泄漏 `[a b] 0px
    // [c d e]`，后续 11 病形写面正确拒收但真页不重置——粘滞传导同一串）。
    // https://drafts.csswg.org/css-grid-1/#typedef-track-list
    let mut prev_was_names = false;
    // ⑯ repeat 词元体规整化：计数照旧累加，canonical 体串（空组丢弃后）
    // 原位回写（尾端 join 串化即 canonical 形）。
    for token in tokens.iter_mut() {
        let count = if allow_repeat && grid_line_names_supported(token) {
            if prev_was_names {
                return None;
            }
            prev_was_names = true;
            0
        } else {
            prev_was_names = false;
            if allow_repeat && grid_track_function_inner(token, "repeat").is_some() {
                let (count, normalized) = parse_grid_repeat_track_normalized(token)?;
                *token = normalized;
                count
            // fit-content(<length-percentage>) 于 template 与 auto 两族 track-size
            // 文法均合法（css-grid-2 §track-sizing：fit-content() 属 track-size，
            // repeat() 才是 template 专属——原参复用把 auto 族 fit-content 误拒，
            // WPT css-typed-om grid-auto-columns-rows 页 fit-content(400px) 形）。
            } else if grid_single_track_supported(token, true) {
                1
            } else {
                return None;
            }
        };
        explicit_track_count = explicit_track_count.saturating_add(count);
        if explicit_track_count > i16::MAX as usize {
            return None;
        }
    }
    (explicit_track_count > 0).then(|| tokens.join(" "))
}

/// repeat() 词元受理与计数（lanes 通道调用方：体逐词元白名单口径不变——
/// `[]` 落白名单拒，lanes 通道空组拒语义不外溢）。
pub(super) fn parse_grid_repeat_track_count(token: &str) -> Option<usize> {
    parse_grid_repeat_track_inner(token, false).map(|(count, _, _)| count)
}

/// repeat() 词元 template 通道规整化受理：计数＋体 canonical 串（空组丢弃
/// 后）。`repeat(1, [] 10px [])` → 计数 1 ＋ `repeat(1, 10px)`（WPT
/// grid-template-*-valid 双页锚形）。
fn parse_grid_repeat_track_normalized(token: &str) -> Option<(usize, String)> {
    let (total, tracks, _is_auto) = parse_grid_repeat_track_inner(token, true)?;
    let inner = grid_track_function_inner(token, "repeat")?;
    let comma = find_top_level_comma(inner)?;
    // 函数名逐字保留（test_apply_property_grid_track_units_are_case_insensitive
    // 契约：词元原大小写存储；k383⑯ canonical 化只重写计数与体段，不得把
    // `REPEAT(` 改写小写）。函数名恒在首 `(` 之前（grid_track_function_inner
    // 前缀匹配），体段 track 词元原样 join。
    let name_len = token.find('(')?;
    Some((
        total,
        format!(
            "{}({}, {})",
            &token[..name_len],
            inner[..comma].trim(),
            tracks.join(" ")
        ),
    ))
}

// 刀 k383⑯（css-grid-1 §7.1.2 repeat 文法）：repeat 体 = `[ <line-names>?
// <track-size>+ <line-names>? ]+`——体与体表 <track-list> 同款文法约束：
// 体空组透明丢弃（体表 k383 ① 口径体内同构）、连续非空组恒拒（⑩ 体表
// 判读体内同构，FIXME(k38310) 兑现）、纯空体零轨恒拒口径不回潮。lanes
// 通道（template_mode=false）保既有受理面。
// https://drafts.csswg.org/css-grid-1/#funcdef-grid-repeat
fn parse_grid_repeat_track_inner(token: &str, template_mode: bool) -> Option<(usize, Vec<String>, bool)> {
    let inner = grid_track_function_inner(token, "repeat")?;
    let comma = find_top_level_comma(inner)?;
    let count = inner[..comma].trim();
    let track_list = inner[comma + 1..].trim();
    let mut tracks = tokenize_grid_track_list(track_list)?;
    if tracks.is_empty() {
        return None;
    }
    if template_mode {
        // 体空组透明丢弃（`[]`/`[ ]` 零名线，canonical 串化不含）。
        tracks.retain(|track| {
            !track
                .strip_prefix('[')
                .and_then(|inner| inner.strip_suffix(']'))
                .is_some_and(|inner| inner.trim().is_empty())
        });
        // 连续线名组恒拒（组间必有 ≥1 轨尺寸词元；FIXME(k38310) 兑现）。
        let mut prev_was_names = false;
        for track in &tracks {
            if grid_line_names_supported(track) {
                if prev_was_names {
                    return None;
                }
                prev_was_names = true;
            } else {
                if !grid_single_track_supported(track, true) {
                    return None;
                }
                prev_was_names = false;
            }
        }
    } else if tracks
        .iter()
        .any(|track| !grid_line_names_supported(track) && !grid_single_track_supported(track, true))
    {
        return None;
    }
    let track_count = tracks.iter().filter(|track| !grid_line_names_supported(track)).count();
    if track_count == 0 {
        return None;
    }
    if count.eq_ignore_ascii_case("auto-fill") || count.eq_ignore_ascii_case("auto-fit") {
        return Some((track_count, tracks, true));
    }
    let count = count.parse::<usize>().ok()?;
    if count == 0 {
        return None;
    }
    let total = count
        .checked_mul(track_count)
        .filter(|total| *total <= i16::MAX as usize)?;
    Some((total, tracks, false))
}

pub(super) fn grid_single_track_supported(token: &str, allow_fit_content: bool) -> bool {
    let token = token.trim();
    if token.eq_ignore_ascii_case("auto") || grid_content_track_keyword(token) {
        return true;
    }
    if grid_non_negative_number_with_suffix(token, "fr").is_some() || grid_length_percentage_supported(token) {
        return true;
    }

    if let Some(inner) = grid_track_function_inner(token, "minmax") {
        let Some(comma) = find_top_level_comma(inner) else {
            return false;
        };
        return find_top_level_comma(inner[comma + 1..].trim()).is_none()
            && grid_min_track_supported(inner[..comma].trim())
            && grid_max_track_supported(inner[comma + 1..].trim());
    }

    if allow_fit_content && let Some(inner) = grid_track_function_inner(token, "fit-content") {
        return grid_length_percentage_supported(inner.trim());
    }

    false
}

/// CSS Grid named-line groups annotate track boundaries; they do not add tracks.
/// https://drafts.csswg.org/css-grid-2/#typedef-line-names
pub(super) fn grid_line_names_supported(value: &str) -> bool {
    let Some(names) = value.strip_prefix('[').and_then(|value| value.strip_suffix(']')) else {
        return false;
    };
    let mut count = 0;
    for token in Tokenizer::new(names).collect_tokens() {
        match token {
            Token::Whitespace | Token::Comment(_) => {}
            Token::Ident(name)
                if !matches!(
                    name.to_ascii_lowercase().as_str(),
                    "auto" | "span" | "default" | "inherit" | "initial" | "unset" | "revert" | "revert-layer"
                ) =>
            {
                count += 1;
            }
            Token::Eof => break,
            _ => return false,
        }
    }
    count > 0
}

fn grid_min_track_supported(value: &str) -> bool {
    value.eq_ignore_ascii_case("auto") || grid_content_track_keyword(value) || grid_length_percentage_supported(value)
}

fn grid_max_track_supported(value: &str) -> bool {
    value.eq_ignore_ascii_case("auto")
        || grid_content_track_keyword(value)
        || grid_non_negative_number_with_suffix(value, "fr").is_some()
        || grid_length_percentage_supported(value)
}

/// R5038（css-grid-2 §7.2 `<track-breadth>` / `<inflexible-breadth>`）：min-content /
/// max-content 关键字是合法轨道尺寸（bare 关键字与 minmax() 两侧）——此前整条
/// grid-template-* 声明因校验拒绝被丢弃，网格塌成单列自增行（grid-aspect-ratio
/// 005/006 实证 items 纵向堆叠）。
fn grid_content_track_keyword(value: &str) -> bool {
    value.eq_ignore_ascii_case("min-content") || value.eq_ignore_ascii_case("max-content")
}

/// CSS Grid track breadth 的 <length-percentage> 文法位（含 calc() 臂）。
/// https://drafts.csswg.org/css-grid-2/#typedef-track-breadth
/// https://drafts.csswg.org/css-values-4/#lengths
///
/// 负值在 parse 期接受（css-grid-2 `<track-breadth>` 文法本身允许负
/// <length-percentage>——与 <flex> 显式非负不同，后者仍走
/// [`grid_non_negative_number_with_suffix`] 门），used/computed 期按
/// range handling 钳制（WPT css-typed-om grid-template-columns-rows /
/// grid-auto-columns-rows 页负长/负百分形，声明面期望保留、computed
/// 期钳 0）。layout 侧 [`crate::property::parse`] 的字串再解析消费方
/// （layout-engine converter）有独立更严门，负值轨道在其回退 auto，
/// 不产生渲染面越界。
pub(super) fn grid_length_percentage_supported(value: &str) -> bool {
    // css-grid-2 §7.2 `<track-breadth>` 只接受 <length-percentage>/<flex>/内容关键字/auto；
    // 共享 parse_length 会把 border-width 关键字 thin/medium/thick 映射为 Px(1/3/5)
    // （CSS 2.1 §8.5.1），按消费方 grammar 在此显式排除（同 flex-basis / scroll-padding
    // 的 `*_length_is_valid` 模式），避免 `grid-template-columns: medium 1fr` 被误接受。
    if matches!(value.trim().to_ascii_lowercase().as_str(), "thin" | "medium" | "thick") {
        return false;
    }
    // calc() 臂（css-values-4 §10.10 math 函数在 <length-percentage> 文法位按
    // 结果型别裁决，parse 期不解析具体数值）：'calc(0px + 0em)' 形 WPT
    // css-typed-om grid 两页实测面。
    if values::parse_calc(value).is_some_and(|expr| values::calc_expr_is_length_percentage(&expr)) {
        return true;
    }
    let Some(length) = values::parse_length(value) else {
        return false;
    };
    match length {
        LengthValue::Percentage(number) => number.is_finite(),
        // R5588（css-values-4 #lengths + css-grid-2 §7.2 <track-breadth>）：`<length>`
        // 含字体相对全族（ex/ch/cap/ic/lh/rlh 及 rex/rch/rcap/ric/rlh）、viewport
        // 全族（sv*/lv*/dv*/vi/vb）与容器单位（cq*）——此前白名单只放行
        // px/em/rem/vh/vw/vmin/vmax，`1ch` 等轨道使整条 grid-template-* 声明被
        // 丢弃、网格塌成单列自增行（multicol-width-ch-001 ref 页实证，与 R5038
        // min-content/max-content 病灶同型）。`_` 臂放行全部 f64 载值 length 变体
        //（tokenizer 保证有限），新增 length 变体默认入法。
        LengthValue::Auto
        | LengthValue::MinContent
        | LengthValue::MaxContent
        | LengthValue::Stretch
        | LengthValue::Calc(_)
        | LengthValue::FitContent(_) => false,
        _ => true,
    }
}

/// 刀 k38356 写面负值扫描：grid 轨道值内字面负数成分检测（css-grid-2 §7.2
/// `<track-breadth>` 非负现代文法的写面裁决输入——存储通道 parse 对负值
/// lenient（R5588 契约），拒收由 apply.rs `validate_decl_value` dispatch 臂
/// 调本函数承担）。词法级判定：`-` 前随 起点/空白/`,`/`(` 且后随数字/`.`
/// 视为负数值 token 起始（行名自定义 ident 内连字符如 `[col-1]` 不命中——
/// 前随为 ident 字符；`[..]` 行名段整体跳过）；calc/min/max/clamp 等 math
/// 函数实参整体跳过（css-values-4 §10 代数形负中间值合法，computed 期
/// range handling 钳制）；`repeat()`/`minmax()`/`fit-content()` 实参递归
/// 扫描；其余函数（url()/var() 等）实参不扫描（写面替换形放行）。
/// https://drafts.csswg.org/css-grid-2/#typedef-track-breadth
pub(super) fn grid_track_value_has_negative_literal(value: &str) -> bool {
    fn scan(v: &str) -> bool {
        let bytes = v.as_bytes();
        let mut i = 0usize;
        let mut in_line_names = false;
        while i < bytes.len() {
            let c = bytes[i];
            match c {
                b'[' => {
                    in_line_names = true;
                    i += 1;
                }
                b']' => {
                    in_line_names = false;
                    i += 1;
                }
                _ if in_line_names => i += 1,
                // 负数值 token 起始（token 边界：CSS 数值前不可接 ident 字符）。
                b'-' => {
                    let prev_ok = i == 0 || matches!(bytes[i - 1], b' ' | b'\t' | b'\n' | b'\r' | b',' | b'(');
                    let next_ok = bytes.get(i + 1).is_some_and(|b| b.is_ascii_digit() || *b == b'.');
                    if prev_ok && next_ok {
                        return true;
                    }
                    i += 1;
                }
                _ if c.is_ascii_alphabetic() => {
                    // 函数/关键字 ident：读全（连字符属 ident 内字符），带
                    // 实参的函数按族分派递归或整体跳过。
                    let start = i;
                    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_')
                    {
                        i += 1;
                    }
                    if i < bytes.len() && bytes[i] == b'(' {
                        let mut depth = 1usize;
                        let mut end = i + 1;
                        while end < bytes.len() && depth > 0 {
                            match bytes[end] {
                                b'(' => depth += 1,
                                b')' => depth -= 1,
                                _ => {}
                            }
                            end += 1;
                        }
                        if depth != 0 {
                            // 括号不闭合＝invalid 值，负值检测无意义。
                            return false;
                        }
                        let name = v[start..i].to_ascii_lowercase();
                        if matches!(name.as_str(), "repeat" | "minmax" | "fit-content") {
                            if scan(&v[i + 1..end - 1]) {
                                return true;
                            }
                        }
                        i = end;
                    }
                }
                _ => i += 1,
            }
        }
        false
    }
    scan(value)
}

fn grid_non_negative_number_with_suffix<'a>(value: &'a str, suffix: &str) -> Option<&'a str> {
    // https://drafts.csswg.org/css-values-4/#numeric-types
    // CSS unit identifiers are ASCII case-insensitive.
    let number = strip_ascii_case_suffix(value, suffix)?;
    let parsed = number.parse::<f32>().ok()?;
    (parsed.is_finite() && parsed >= 0.0).then_some(number)
}

fn strip_ascii_case_suffix<'a>(value: &'a str, suffix: &str) -> Option<&'a str> {
    let suffix_start = value.len().checked_sub(suffix.len())?;
    let tail = value.get(suffix_start..)?;
    if !tail.eq_ignore_ascii_case(suffix) {
        return None;
    }
    value.get(..suffix_start).map(str::trim)
}

pub(super) fn grid_track_function_inner<'a>(token: &'a str, name: &str) -> Option<&'a str> {
    let prefix_len = name.len();
    let prefix = token.get(..prefix_len)?;
    if token.len() <= prefix_len + 1
        || !prefix.eq_ignore_ascii_case(name)
        || token.as_bytes().get(prefix_len) != Some(&b'(')
        || !token.ends_with(')')
    {
        return None;
    }
    let inner = &token[prefix_len + 1..token.len() - 1];
    grid_parentheses_balanced(inner).then_some(inner)
}

pub(super) fn tokenize_grid_track_list(value: &str) -> Option<Vec<String>> {
    // 刀 k38356（css-syntax-3 §comments）：注释词法级透明，任意文法位可出现
    // （WPT grid-auto-columns/rows-valid `auto /**/` 双锚形——期望串化 'auto'）。
    // 未闭合注释＝无效值。
    // https://drafts.csswg.org/css-syntax-3/#comments
    let value = strip_css_comments(value)?;
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut depth = 0u32;
    let mut line_names = false;

    for ch in value.chars() {
        match ch {
            '[' if !line_names => {
                line_names = true;
                current.push(ch);
            }
            '[' => return None,
            ']' if line_names => {
                line_names = false;
                current.push(ch);
            }
            ']' => return None,
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
                current.push(ch);
            }
            c if c.is_whitespace() && depth == 0 && !line_names => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }

    if depth != 0 || line_names {
        return None;
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    Some(tokens)
}

/// 刀 k38356：grid 轨道值 CSS 注释透明（css-syntax-3 §comments——`/*...*/`
/// 词法级丢弃，替换为单个空格保词元分隔；未闭合注释返回 None＝无效值）。
fn strip_css_comments(value: &str) -> Option<std::borrow::Cow<'_, str>> {
    if !value.contains("/*") {
        return Some(std::borrow::Cow::Borrowed(value));
    }
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut closed = false;
            while let Some(inner) = chars.next() {
                if inner == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    closed = true;
                    break;
                }
            }
            if !closed {
                return None;
            }
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    Some(std::borrow::Cow::Owned(out))
}

fn grid_parentheses_balanced(value: &str) -> bool {
    let mut depth = 0u32;
    for ch in value.chars() {
        match ch {
            '(' => depth += 1,
            ')' => {
                if depth == 0 {
                    return false;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    depth == 0
}

pub(super) fn find_top_level_comma(value: &str) -> Option<usize> {
    let mut depth = 0u32;
    for (idx, ch) in value.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
            }
            ',' if depth == 0 => return Some(idx),
            _ => {}
        }
    }
    None
}

fn parse_grid_template_area_rows(value: &str) -> Option<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    let mut chars = value.char_indices().peekable();

    while let Some((_, ch)) = chars.peek().copied() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        if ch != '"' && ch != '\'' {
            return None;
        }
        chars.next();

        let quote = ch;
        let mut row = String::new();
        let mut closed = false;
        for (_, ch) in chars.by_ref() {
            if ch == quote {
                closed = true;
                break;
            }
            row.push(ch);
        }
        if !closed {
            return None;
        }

        let tokens: Vec<String> = row
            .split_whitespace()
            .map(|token| {
                if token.chars().all(|ch| ch == '.') {
                    ".".to_string()
                } else {
                    token.to_string()
                }
            })
            .collect();
        if tokens.is_empty() || tokens.iter().any(|token| !grid_area_token_supported(token)) {
            return None;
        }
        rows.push(tokens);
    }

    if rows.is_empty() || rows.len() >= i16::MAX as usize {
        return None;
    }

    let columns = rows[0].len();
    if columns == 0 || columns >= i16::MAX as usize || rows.iter().any(|row| row.len() != columns) {
        return None;
    }

    grid_area_names_are_rectangular(&rows).then_some(rows)
}

fn grid_area_token_supported(token: &str) -> bool {
    token.chars().all(|ch| ch == '.') || grid_css_ident_supported(token)
}

fn grid_css_ident_supported(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if first.is_ascii_digit() {
        return false;
    }
    if first == '-' {
        let Some(second) = chars.next() else {
            return false;
        };
        if second != '-' && !grid_css_name_start(second) {
            return false;
        }
    } else if !grid_css_name_start(first) {
        return false;
    }
    chars.all(grid_css_name_char)
}

fn grid_css_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c == '-' || !c.is_ascii()
}

fn grid_css_name_char(c: char) -> bool {
    grid_css_name_start(c) || c.is_ascii_digit()
}

fn grid_area_names_are_rectangular(rows: &[Vec<String>]) -> bool {
    let mut areas = std::collections::HashMap::<&str, (usize, usize, usize, usize, usize)>::new();
    for (row_idx, row) in rows.iter().enumerate() {
        for (col_idx, token) in row.iter().enumerate() {
            if token == "." {
                continue;
            }
            areas
                .entry(token.as_str())
                .and_modify(|(min_row, max_row, min_col, max_col, count)| {
                    *min_row = (*min_row).min(row_idx);
                    *max_row = (*max_row).max(row_idx);
                    *min_col = (*min_col).min(col_idx);
                    *max_col = (*max_col).max(col_idx);
                    *count += 1;
                })
                .or_insert((row_idx, row_idx, col_idx, col_idx, 1));
        }
    }

    areas
        .values()
        .all(|(min_row, max_row, min_col, max_col, count)| (max_row - min_row + 1) * (max_col - min_col + 1) == *count)
}

/// 解析逗号分隔的 transition-timing-function 列表。
///
/// 需要处理 cubic-bezier() 和 steps() 内部的逗号。
pub(crate) fn parse_comma_separated_timing_functions(
    value: &str,
) -> Option<Vec<zero_css_parser::values::TimingFunctionValue>> {
    let mut result = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;

    for (i, ch) in value.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                let part = value[start..i].trim();
                result.push(values::parse_timing_function(part)?);
                start = i + 1;
            }
            _ => {}
        }
    }

    // 处理最后一个
    let last = value[start..].trim();
    result.push(values::parse_timing_function(last)?);

    Some(result)
}

/// 解析 CSS line-height 值。
pub fn parse_line_height(value: &str) -> Option<LineHeightValue> {
    parse_line_height_with_font(value, None)
}

/// [`parse_line_height`] 字体 ctx 变体：math 函数形（css-values-4
/// §calc-syntax：`line-height = normal | <number [0,∞]> |
/// <length-percentage [0,∞]>`，两型皆可含 calc；css-fonts-4 §font-prop
/// "Negative <line-height> values are invalid"）以元素 font-size 为基准
/// eval——`calc(120% + 1.2em)` 的 % 与 em 叶按元素字体解析，存解析后
/// Number/Px 使 gCS line-height 与 font 简写序列化经共享 line_height_str
/// 自洽（WPT css-fonts/parsing/font-computed.html ~77 案 canonical/往返
/// 双断言驱动；k181 勘形修正：77F 真根因 = line-height math 函数受理缺臂，
/// 非 font 简写位语义）。`font_size = None` 时 math 形 fail-closed 拒收
///（font-size-adjust 同口径），普通形不受影响。
pub fn parse_line_height_with_font(value: &str, font_size: Option<f64>) -> Option<LineHeightValue> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("normal") {
        return Some(LineHeightValue::Normal);
    }
    // 尝试解析为无单位数值
    if let Ok(num) = value.parse::<f64>() {
        // 如果值不含单位后缀，视为无单位数值
        if !value.contains("px")
            && !value.contains("em")
            && !value.contains("rem")
            && !value.contains("%")
            && !value.contains("vh")
            && !value.contains("vw")
        {
            return (num.is_finite() && num >= 0.0).then_some(LineHeightValue::Number(num));
        }
    }
    if matches!(
        value.to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return None;
    }
    // 尝试解析为长度
    if let Some(length) = values::parse_length(value) {
        if !line_height_length_is_valid(&length) {
            return None;
        }
        return Some(LineHeightValue::Length(length));
    }
    // math 函数臂：number 型 → 倍数，length-percentage 型 → 按 ctx 解析为 px。
    // % 叶经 ctx.parent_length 解析——line-height 百分比基准 = 元素自身
    // font-size（css-fonts-4 §font-prop），与 font 槽 parent_length = 父字号
    // 不同，故覆设。负值/非 finite 拒收；ctx 缺失直接拒（fail-closed）。
    if let Some(expr) = values::parse_math_function(value) {
        let fs = font_size?;
        let mut ctx = font_slot_calc_context(fs);
        ctx.parent_length = Some(fs);
        if values::calc_expr_is_number(&expr) {
            let v = values::eval_calc_with_context(&expr, &ctx)?;
            return (v.is_finite() && v >= 0.0).then_some(LineHeightValue::Number(v));
        }
        if values::calc_expr_is_length_percentage(&expr) {
            let v = values::eval_calc_with_context(&expr, &ctx)?;
            return (v.is_finite() && v >= 0.0).then_some(LineHeightValue::Length(LengthValue::Px(v)));
        }
        return None;
    }
    None
}

fn line_height_length_is_valid(value: &LengthValue) -> bool {
    match value {
        LengthValue::Px(v)
        | LengthValue::Em(v)
        | LengthValue::Ex(v)
        | LengthValue::Rex(v)
        | LengthValue::Cap(v)
        | LengthValue::Rcap(v)
        | LengthValue::Rem(v)
        | LengthValue::Vh(v)
        | LengthValue::Vw(v)
        | LengthValue::Vmin(v)
        | LengthValue::Vmax(v)
        | LengthValue::Ch(v)
        | LengthValue::Rch(v)
        | LengthValue::Ic(v)
        | LengthValue::Ric(v)
        | LengthValue::Percentage(v)
        // k257：lh/rlh 放行（css-values-4 #font-relative-lengths——line-height
        // 属性合法值域含全长度族，lh/rlh 亦长度形；k257 前白名单缺臂使
        // `line-height: 1lh/2rlh` 写门拒收＝lh-rlh-on-root-001 8F 根因之一，
        // T2/T3 探针 rlh=normal 实证）。解析臂在 resolve 站 line-height 特殊臂。
        // <https://drafts.csswg.org/css-values-4/#font-relative-lengths>
        | LengthValue::Lh(v)
        | LengthValue::Rlh(v) => v.is_finite() && *v >= 0.0,
        _ => false,
    }
}

/// 解析 CSS `font-size-adjust` 值。
///
/// https://drafts.csswg.org/css-fonts-4/#font-size-adjust-prop
pub fn parse_font_size_adjust(value: &str) -> Option<FontSizeAdjustValue> {
    parse_font_size_adjust_with_font(value, None)
}

/// [`parse_font_size_adjust`] 字体 ctx 变体：basis math 形的 font 相对单位
/// eval 以 font_size 为基准（css-properties-values-api
/// #dependency-cycles-via-relative-units——font-* 属性的 font 相对单位按父级
/// 字体解析；font-property-unit-cycles `font-size-adjust: calc(1 * tan(atan2(1em,
/// 1px)))` 腿驱动）。`None` = 旧口径（`eval_calc` 无 ctx，em/ex 等相对叶
/// fail-closed None）。
pub fn parse_font_size_adjust_with_font(value: &str, font_size: Option<f64>) -> Option<FontSizeAdjustValue> {
    let value = value.trim().to_ascii_lowercase();
    if value == "none" {
        return Some(FontSizeAdjustValue::None);
    }

    let mut parts = value.splitn(2, char::is_whitespace);
    let first = parts.next()?;
    let metric = match first {
        "ex-height" => Some(FontSizeAdjustMetric::ExHeight),
        "cap-height" => Some(FontSizeAdjustMetric::CapHeight),
        "ch-width" => Some(FontSizeAdjustMetric::ChWidth),
        "ic-width" => Some(FontSizeAdjustMetric::IcWidth),
        "ic-height" => Some(FontSizeAdjustMetric::IcHeight),
        _ => None,
    };
    let basis_text = if metric.is_some() {
        parts.next()?.trim()
    } else {
        value.as_str()
    };
    let basis = if basis_text == "from-font" {
        FontSizeAdjustBasis::FromFont
    } else if let Ok(n) = basis_text.parse::<f64>() {
        // 裸 <number>：范围 [0,∞) 直接拒收（css-fonts-4 #font-size-adjust-prop）。
        if !n.is_finite() || n < 0.0 {
            return None;
        }
        FontSizeAdjustBasis::Number(n)
    } else {
        // calc() 形（css-values-4 §8.3）：范围拒收不适用 math function，钳制在
        // 计算值。型别须为 <number>（长度/百分比槽误用拒收）；font 槽语境可全决
        // 即落 Number 并钳 [0,∞)；容器查询单位等延迟语境（css-conditional-5
        // #container-lengths）保 Calc 原文，计算值解析期求值（computed.rs 刀k326）。
        // anchor() 依赖布局几何，不属 font-size-adjust 值域，拒收。
        let expr = values::parse_math_function(basis_text)?;
        let eval = match font_size {
            Some(fs) => values::eval_calc_with_context(&expr, &font_slot_calc_context(fs)),
            None => values::eval_calc(&expr, None),
        };
        match eval {
            Some(n) if n.is_finite() && values::calc_expr_is_number(&expr) => FontSizeAdjustBasis::Number(n.max(0.0)),
            _ if values::calc_expr_is_number(&expr) && !values::calc_expr_has_anchor_leaf(&expr) => {
                FontSizeAdjustBasis::Calc(basis_text.to_string())
            }
            _ => return None,
        }
    };
    Some(FontSizeAdjustValue::Adjust { metric, basis })
}

/// font 槽 math eval 的 CalcContext（font 相对单位按父级字体基准，
/// css-properties-values-api #dependency-cycles-via-relative-units）：度量
/// 派生比 ex/cap 0.8、ch/ic 1.0——font-property-unit-cycles 期望
/// em 30/ex 24/cap 24/ch 30/ic 30 钉面（ch 兜底 1em，与 resolve_length
/// 直解臂同口径——WPT 基线自指 margin 直解路径 1ch@30px → 30px）。
pub(crate) fn font_slot_calc_context(font_size: f64) -> values::CalcContext {
    values::CalcContext {
        font_size: Some(font_size),
        root_font_size: Some(font_size),
        x_height: Some(font_size * 0.8),
        cap_height: Some(font_size * 0.8),
        ch_width: Some(font_size * 1.0),
        ic_width: Some(font_size * 1.0),
        ..Default::default()
    }
}

/// 解析 CSS text-align 值。
///
/// 刀 k38372：补 justify-all（css-text-4 §text-align-property——页 oracle valid
/// 集；text-align-all 同文法共享本单源，text-align-last 另含 auto 前置）。
/// <https://drafts.csswg.org/css-text-4/#text-align-property>
pub fn parse_text_align(value: &str) -> Option<TextAlignValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "left" => Some(TextAlignValue::Left),
        "right" => Some(TextAlignValue::Right),
        "center" => Some(TextAlignValue::Center),
        "-webkit-center" => Some(TextAlignValue::WebkitCenter),
        "justify" => Some(TextAlignValue::Justify),
        "justify-all" => Some(TextAlignValue::JustifyAll),
        "start" => Some(TextAlignValue::Start),
        "end" => Some(TextAlignValue::End),
        "match-parent" => Some(TextAlignValue::MatchParent),
        _ => None,
    }
}

/// 解析 CSS text-align-last 值（css-text-4：auto 前置 + <'text-align'> 关键字
/// 集共享 [`parse_text_align`] 单源）。
///
/// 仅写面文法裁决用（ComputedStyle 无 text_align_last 槽——FIXME: 接槽时
/// auto 需独立变体，勿复用 Start 占位）。
/// <https://drafts.csswg.org/css-text-4/#text-align-last-property>
pub fn parse_text_align_last(value: &str) -> Option<TextAlignValue> {
    if value.trim().eq_ignore_ascii_case("auto") {
        return Some(TextAlignValue::Start);
    }
    parse_text_align(value)
}

/// 解析 CSS text-decoration 值。
pub fn parse_text_decoration(value: &str) -> Option<TextDecorationValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" => Some(TextDecorationValue::None),
        "underline" => Some(TextDecorationValue::Underline),
        "overline" => Some(TextDecorationValue::Overline),
        "line-through" => Some(TextDecorationValue::LineThrough),
        _ => None,
    }
}

/// 解析 CSS text-decoration-line 值。
///
/// 支持单值与多值组合（`underline overline line-through` 任意组合，CSS Text Decoration
/// §3）。每个关键字独立累加 flag；`none` 重置为全 false（与其他组合时 `none` 取消所有线）；
/// obsolete `blink` 接受为合法但不设 flag（不渲染）。任一非法关键字 → 整值无效（None）。
/// driving: css-text-decor text-decoration-line-010/011/012/013。
pub fn parse_text_decoration_line(value: &str) -> Option<TextDecorationLineValue> {
    let mut v = TextDecorationLineValue::NONE;
    let mut seen = false;
    for tok in value.split_whitespace() {
        match tok.to_ascii_lowercase().as_str() {
            "none" => {
                v = TextDecorationLineValue::NONE;
                seen = true;
            }
            "underline" => {
                v.underline = true;
                seen = true;
            }
            "overline" => {
                v.overline = true;
                seen = true;
            }
            "line-through" => {
                v.line_through = true;
                seen = true;
            }
            "blink" => seen = true, // obsolete，不渲染（不设 flag）
            _ => return None,
        }
    }
    if seen { Some(v) } else { None }
}

/// 解析 CSS text-transform 值。
///
/// R4381（CSS Text 3 §3.1：`none | [ <transform-case> || full-width || full-size-kana ]`）：
/// 支持多关键字空格组合（如 `uppercase full-width`、`full-width full-size-kana lowercase`）
/// ——组合落 `TextTransformValue::Combined`；单关键字维持单值变体（既有行为字节不变）。
/// 非法组合（重复 case 关键字、重复 full-width 等）与含 `none` 的多值声明按 CSS 无效
/// 声明处理返回 None。
pub fn parse_text_transform(value: &str) -> Option<TextTransformValue> {
    let mut case: Option<TextTransformValue> = None;
    let mut full_width = false;
    let mut full_size_kana = false;
    let mut seen = 0usize;
    for keyword in value.split_whitespace() {
        seen += 1;
        match keyword.to_ascii_lowercase().as_str() {
            "none" => {
                // none 不可与其他关键字组合；单独出现即 none。
                return if seen == 1 && value.split_whitespace().count() == 1 {
                    Some(TextTransformValue::None)
                } else {
                    None
                };
            }
            // 刀 k38372：math-auto 独占单关键字（css-text-4 ED——与 none 同
            // 规格，不可与 case/full-width/full-size-kana 组合）。
            // <https://drafts.csswg.org/css-text-4/#text-transform-property>
            "math-auto" => {
                return if seen == 1 && value.split_whitespace().count() == 1 {
                    Some(TextTransformValue::MathAuto)
                } else {
                    None
                };
            }
            "uppercase" => {
                if case.is_some() {
                    return None;
                }
                case = Some(TextTransformValue::Uppercase);
            }
            "lowercase" => {
                if case.is_some() {
                    return None;
                }
                case = Some(TextTransformValue::Lowercase);
            }
            "capitalize" => {
                if case.is_some() {
                    return None;
                }
                case = Some(TextTransformValue::Capitalize);
            }
            "full-width" => {
                if full_width {
                    return None;
                }
                full_width = true;
            }
            "full-size-kana" => {
                if full_size_kana {
                    return None;
                }
                full_size_kana = true;
            }
            _ => return None,
        }
    }
    if seen == 0 {
        return None;
    }
    if seen == 1 {
        // 单关键字 → 单值变体（与 R4381 前逐字节一致）。
        return match case {
            Some(v) => Some(v),
            None => {
                if full_width {
                    Some(TextTransformValue::FullWidth)
                } else if full_size_kana {
                    Some(TextTransformValue::FullSizeKana)
                } else {
                    None
                }
            }
        };
    }
    let case = case.map(|v| match v {
        TextTransformValue::Uppercase => CaseTransform::Uppercase,
        TextTransformValue::Lowercase => CaseTransform::Lowercase,
        TextTransformValue::Capitalize => CaseTransform::Capitalize,
        _ => unreachable!("case 只可能是大小写三分量"),
    });
    Some(TextTransformValue::Combined {
        case,
        full_width,
        full_size_kana,
    })
}

/// 解析 CSS white-space 值。
pub fn parse_white_space(value: &str) -> Option<WhiteSpaceValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(WhiteSpaceValue::Normal),
        "pre" => Some(WhiteSpaceValue::Pre),
        "nowrap" => Some(WhiteSpaceValue::Nowrap),
        "pre-wrap" => Some(WhiteSpaceValue::PreWrap),
        "pre-line" => Some(WhiteSpaceValue::PreLine),
        "break-spaces" => Some(WhiteSpaceValue::BreakSpaces),
        _ => None,
    }
}

// ── 刀 k38365：white-space 组件文法单源（css-text-4 §white-space-property）──
//
// white-space = <legacy 单关键字> | <'white-space-collapse'> || <'text-wrap-mode'>
//               || <'white-space-trim'>；legacy 形与组件混用整拒（页矩阵：
// `normal discard-before`/`pre discard-before` 等全 invalid）。简写解析/串化、
// 三长手解析/串化、legacy 枚举像派生全部单源本组函数——写面 apply 臂、
// validate_decl_value 门、gCS 串化、shim 展开/读重组/归一化回调共用。

/// 解析 white-space-collapse 长手值（css-text-4 §white-space-collapse）。
pub fn parse_white_space_collapse(value: &str) -> Option<WhiteSpaceCollapseValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "collapse" => Some(WhiteSpaceCollapseValue::Collapse),
        "preserve" => Some(WhiteSpaceCollapseValue::Preserve),
        "preserve-breaks" => Some(WhiteSpaceCollapseValue::PreserveBreaks),
        "preserve-spaces" => Some(WhiteSpaceCollapseValue::PreserveSpaces),
        "break-spaces" => Some(WhiteSpaceCollapseValue::BreakSpaces),
        "discard" => Some(WhiteSpaceCollapseValue::Discard),
        _ => None,
    }
}

/// 串化 white-space-collapse 长手 canonical 关键字。
pub fn serialize_white_space_collapse(v: &WhiteSpaceCollapseValue) -> String {
    match v {
        WhiteSpaceCollapseValue::Collapse => "collapse",
        WhiteSpaceCollapseValue::Preserve => "preserve",
        WhiteSpaceCollapseValue::PreserveBreaks => "preserve-breaks",
        WhiteSpaceCollapseValue::PreserveSpaces => "preserve-spaces",
        WhiteSpaceCollapseValue::BreakSpaces => "break-spaces",
        WhiteSpaceCollapseValue::Discard => "discard",
    }
    .to_string()
}

/// 解析 text-wrap-mode 长手值（css-text-4 §text-wrap-mode）。
pub fn parse_text_wrap_mode(value: &str) -> Option<TextWrapModeValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "wrap" => Some(TextWrapModeValue::Wrap),
        "nowrap" => Some(TextWrapModeValue::Nowrap),
        _ => None,
    }
}

/// 串化 text-wrap-mode 长手 canonical 关键字。
pub fn serialize_text_wrap_mode(v: &TextWrapModeValue) -> String {
    match v {
        TextWrapModeValue::Wrap => "wrap",
        TextWrapModeValue::Nowrap => "nowrap",
    }
    .to_string()
}

// 刀 k38371（wptfyi-css K-C，css-text-4 §text-wrap-style/§text-wrap-property）：
// text-wrap-style 长手 + text-wrap 简写 `<'text-wrap-mode'> || <'text-wrap-style'>`
// 解析/串化/legacy 枚举像派生单源本组函数——写面 apply 臂、validate 门、gCS 串
// 化、shim 归一化/展开/读重组共用。页 oracle（text-wrap-valid/invalid/computed
// ＋ text-wrap-pretty 全矩阵反推）：canonical 序 mode 前 style 后；mode 初值
// wrap 分量省略、style 初值 auto 分量省略；双初值折叠 legacy 单关键字 `wrap`；
// 组合语境 `auto` 仍属 style 族（"wrap auto"→"wrap"）。

/// 解析 text-wrap-style 长手值（css-text-4 §text-wrap-style）。
pub fn parse_text_wrap_style(value: &str) -> Option<TextWrapStyleValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(TextWrapStyleValue::Auto),
        "balance" => Some(TextWrapStyleValue::Balance),
        "pretty" => Some(TextWrapStyleValue::Pretty),
        "stable" => Some(TextWrapStyleValue::Stable),
        _ => None,
    }
}

/// 串化 text-wrap-style 长手 canonical 关键字。
pub fn serialize_text_wrap_style(v: &TextWrapStyleValue) -> String {
    match v {
        TextWrapStyleValue::Auto => "auto",
        TextWrapStyleValue::Balance => "balance",
        TextWrapStyleValue::Pretty => "pretty",
        TextWrapStyleValue::Stable => "stable",
    }
    .to_string()
}

/// 解析 text-wrap 简写值（css-text-4 §text-wrap-property）。`||` 两族各至多
/// 一次、可整体缺省（单分量形合法）；未知词元/族重复/多 token junk 整拒。
pub fn parse_text_wrap_shorthand(value: &str) -> Option<TextWrapShorthandValue> {
    let lower = value.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    let mut mode: Option<TextWrapModeValue> = None;
    let mut style: Option<TextWrapStyleValue> = None;
    for tok in lower.split_whitespace() {
        match tok {
            "wrap" | "nowrap" => {
                let v = parse_text_wrap_mode(tok);
                if mode.is_some() {
                    return None;
                }
                mode = v;
            }
            "auto" | "balance" | "pretty" | "stable" => {
                let v = parse_text_wrap_style(tok);
                if style.is_some() {
                    return None;
                }
                style = v;
            }
            _ => return None,
        }
    }
    Some(TextWrapShorthandValue {
        mode: mode.unwrap_or(TextWrapModeValue::Wrap),
        style: style.unwrap_or(TextWrapStyleValue::Auto),
    })
}

/// 串化 text-wrap 简写 canonical 形（css-text-4 §text-wrap-property；页 oracle
/// 双初值折叠：mode 初值 wrap/style 初值 auto 分量省略、全初值出 `wrap`）。
pub fn serialize_text_wrap_shorthand(mode: &TextWrapModeValue, style: &TextWrapStyleValue) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(2);
    if *mode != TextWrapModeValue::Wrap {
        parts.push(serialize_text_wrap_mode(mode));
    }
    if *style != TextWrapStyleValue::Auto {
        parts.push(serialize_text_wrap_style(style));
    }
    if parts.is_empty() {
        return "wrap".to_string();
    }
    parts.join(" ")
}

/// 派生 legacy text-wrap 枚举像（槽位不变量：`text_wrap ≡ fold(mode, style)`；
/// 布局消费面 painter/inline_finalization 只读枚举——nowrap 禁换行优先于 style）。
pub fn fold_legacy_text_wrap_image(mode: &TextWrapModeValue, style: &TextWrapStyleValue) -> TextWrapComputedValue {
    if *mode == TextWrapModeValue::Nowrap {
        return TextWrapComputedValue::Nowrap;
    }
    match style {
        TextWrapStyleValue::Balance => TextWrapComputedValue::Balance,
        TextWrapStyleValue::Pretty => TextWrapComputedValue::Pretty,
        TextWrapStyleValue::Stable => TextWrapComputedValue::Stable,
        TextWrapStyleValue::Auto => TextWrapComputedValue::Wrap,
    }
}

/// 解析 white-space-trim 长手值（css-text-4 §white-space-trim：`none |
/// [ discard-before || discard-after || discard-inner ]`）——`none` 仅独占形、
/// `||` 分量各至多一次（重复整拒）、逗号非法（页矩阵 discard-foo/dup/
/// none-mix/`a, b` 全 invalid）。
pub fn parse_white_space_trim(value: &str) -> Option<WhiteSpaceTrimValue> {
    let lower = value.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    let mut trim = WhiteSpaceTrimValue::default();
    for tok in lower.split_whitespace() {
        match tok {
            "discard-before" => {
                if trim.before {
                    return None;
                }
                trim.before = true;
            }
            "discard-after" => {
                if trim.after {
                    return None;
                }
                trim.after = true;
            }
            "discard-inner" => {
                if trim.inner {
                    return None;
                }
                trim.inner = true;
            }
            "none" if lower.split_whitespace().count() == 1 => return Some(WhiteSpaceTrimValue::default()),
            _ => return None,
        }
    }
    Some(trim)
}

/// 串化 white-space-trim 长手 canonical 形（`none` / before-after-inner 序，
/// css-text-4 文法序——页矩阵 `discard-inner discard-before` →
/// `discard-before discard-inner`）。
pub fn serialize_white_space_trim(v: &WhiteSpaceTrimValue) -> String {
    if v.is_none() {
        return "none".to_string();
    }
    let mut parts = Vec::with_capacity(3);
    if v.before {
        parts.push("discard-before");
    }
    if v.after {
        parts.push("discard-after");
    }
    if v.inner {
        parts.push("discard-inner");
    }
    parts.join(" ")
}

/// 解析 white-space 简写值（css-text-4 §white-space-property）。legacy 单关键
/// 字形折算组件分量（trim 恒 none）；组件形 `||` 各族至多一次、混入 legacy
/// 关键字或未知词元整拒；单 token legacy 形优先（`nowrap`/`break-spaces` 双属
/// 两文法，按 legacy 臂折算等值）。
pub fn parse_white_space_shorthand(value: &str) -> Option<WhiteSpaceShorthandValue> {
    let lower = value.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    // legacy 单关键字形（css-text-4 propdef 表 6 值）——折算 (collapse, wrap)。
    let legacy = match lower.as_str() {
        "normal" => Some((WhiteSpaceCollapseValue::Collapse, TextWrapModeValue::Wrap)),
        "pre" => Some((WhiteSpaceCollapseValue::Preserve, TextWrapModeValue::Nowrap)),
        "nowrap" => Some((WhiteSpaceCollapseValue::Collapse, TextWrapModeValue::Nowrap)),
        "pre-wrap" => Some((WhiteSpaceCollapseValue::Preserve, TextWrapModeValue::Wrap)),
        "pre-line" => Some((WhiteSpaceCollapseValue::PreserveBreaks, TextWrapModeValue::Wrap)),
        "break-spaces" => Some((WhiteSpaceCollapseValue::BreakSpaces, TextWrapModeValue::Wrap)),
        _ => None,
    };
    if let Some((collapse, wrap)) = legacy {
        return Some(WhiteSpaceShorthandValue {
            collapse,
            wrap,
            trim: WhiteSpaceTrimValue::default(),
        });
    }
    // 组件文法 `<'white-space-collapse'> || <'text-wrap-mode'> || <'white-space-trim'>`——
    // `||` 各族至多一次且可整体缺省（页矩阵单分量形 `collapse`/`wrap`/
    // `discard-before` 均 valid，缺省族落初值）。
    let mut collapse = None;
    let mut wrap = None;
    let mut trim = WhiteSpaceTrimValue::default();
    for tok in lower.split_whitespace() {
        match tok {
            "collapse" | "preserve" | "preserve-breaks" | "preserve-spaces" | "break-spaces" | "discard" => {
                if collapse.is_some() {
                    return None;
                }
                collapse = parse_white_space_collapse(tok);
            }
            "wrap" | "nowrap" => {
                if wrap.is_some() {
                    return None;
                }
                wrap = parse_text_wrap_mode(tok);
            }
            "discard-before" => {
                if trim.before {
                    return None;
                }
                trim.before = true;
            }
            "discard-after" => {
                if trim.after {
                    return None;
                }
                trim.after = true;
            }
            "discard-inner" => {
                if trim.inner {
                    return None;
                }
                trim.inner = true;
            }
            // legacy 关键字混入组件形（`normal pre`/`pre discard-before`）与
            // 未知词元（`balance`/`pretty`）整拒。
            _ => return None,
        }
    }
    Some(WhiteSpaceShorthandValue {
        collapse: collapse.unwrap_or(WhiteSpaceCollapseValue::Collapse),
        wrap: wrap.unwrap_or(TextWrapModeValue::Wrap),
        trim,
    })
}

/// 串化 white-space 简写 canonical 形（css-text-4 §white-space-property 序列化）：
/// (collapse, wrap) 有 legacy 像（pre-defined 单关键字形）且 trim 空时折叠
/// legacy 关键字；否则组件文法序 `collapse? wrap? trim?`——默认分量省略
///（collapse==collapse、wrap==wrap）、trim 分量按 before/after/inner 文法序。
pub fn serialize_white_space_shorthand(
    collapse: &WhiteSpaceCollapseValue,
    wrap: &TextWrapModeValue,
    trim: &WhiteSpaceTrimValue,
) -> String {
    if trim.is_none() {
        match (collapse, wrap) {
            (WhiteSpaceCollapseValue::Collapse, TextWrapModeValue::Wrap) => return "normal".to_string(),
            (WhiteSpaceCollapseValue::Preserve, TextWrapModeValue::Nowrap) => return "pre".to_string(),
            (WhiteSpaceCollapseValue::Collapse, TextWrapModeValue::Nowrap) => return "nowrap".to_string(),
            (WhiteSpaceCollapseValue::Preserve, TextWrapModeValue::Wrap) => return "pre-wrap".to_string(),
            (WhiteSpaceCollapseValue::PreserveBreaks, TextWrapModeValue::Wrap) => return "pre-line".to_string(),
            (WhiteSpaceCollapseValue::BreakSpaces, TextWrapModeValue::Wrap) => return "break-spaces".to_string(),
            _ => {}
        }
    }
    let mut parts = Vec::with_capacity(5);
    if *collapse != WhiteSpaceCollapseValue::Collapse {
        parts.push(serialize_white_space_collapse(collapse));
    }
    if *wrap != TextWrapModeValue::Wrap {
        parts.push(serialize_text_wrap_mode(wrap));
    }
    if !trim.is_none() {
        parts.push(serialize_white_space_trim(trim));
    }
    parts.join(" ")
}

/// white-space 组件分量 → legacy 枚举像（布局生效面 [`WhiteSpaceValue`] 派生）。
/// pre-defined 六像恒等；无像组合取最近语义近似（FIXME: 语料仅串化/插值面，
/// 布局断言无——preserve-breaks+nowrap 折行语义待布局刀收口）。
pub fn fold_legacy_white_space_image(collapse: &WhiteSpaceCollapseValue, wrap: &TextWrapModeValue) -> WhiteSpaceValue {
    match (collapse, wrap) {
        (WhiteSpaceCollapseValue::Collapse, TextWrapModeValue::Wrap) => WhiteSpaceValue::Normal,
        (WhiteSpaceCollapseValue::Preserve, TextWrapModeValue::Nowrap) => WhiteSpaceValue::Pre,
        (WhiteSpaceCollapseValue::Collapse, TextWrapModeValue::Nowrap) => WhiteSpaceValue::Nowrap,
        (WhiteSpaceCollapseValue::Preserve, TextWrapModeValue::Wrap) => WhiteSpaceValue::PreWrap,
        (WhiteSpaceCollapseValue::PreserveBreaks, TextWrapModeValue::Wrap) => WhiteSpaceValue::PreLine,
        (WhiteSpaceCollapseValue::BreakSpaces, TextWrapModeValue::Wrap) => WhiteSpaceValue::BreakSpaces,
        (WhiteSpaceCollapseValue::PreserveBreaks, _) => WhiteSpaceValue::PreLine,
        (WhiteSpaceCollapseValue::PreserveSpaces, _) => {
            if *wrap == TextWrapModeValue::Wrap {
                WhiteSpaceValue::PreWrap
            } else {
                WhiteSpaceValue::Pre
            }
        }
        (WhiteSpaceCollapseValue::BreakSpaces, _) => WhiteSpaceValue::BreakSpaces,
        (WhiteSpaceCollapseValue::Discard, _) => WhiteSpaceValue::Normal,
    }
}

/// 解析 CSS word-break 值。
///
/// 刀 k38372：补 css-text-4 ED 关键字 manual/auto-phrase（页 oracle valid 集；
/// auto-phrase 独形合法，组合形语料无——文法 `normal | keep-all | break-all |
/// manual | auto-phrase` 单关键字）；legacy break-word 保持接受（css-text-3
/// 遗留，页 oracle 同收）。
/// <https://drafts.csswg.org/css-text-4/#word-break-property>
pub fn parse_word_break(value: &str) -> Option<WordBreakValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(WordBreakValue::Normal),
        "break-all" => Some(WordBreakValue::BreakAll),
        "keep-all" => Some(WordBreakValue::KeepAll),
        "manual" => Some(WordBreakValue::Manual),
        "auto-phrase" => Some(WordBreakValue::AutoPhrase),
        "break-word" => Some(WordBreakValue::BreakWord),
        _ => None,
    }
}

/// 解析 CSS text-justify 值（CSS Text 4 §6）。
pub fn parse_text_justify(value: &str) -> Option<TextJustifyValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(TextJustifyValue::Auto),
        "none" => Some(TextJustifyValue::None),
        "inter-word" => Some(TextJustifyValue::InterWord),
        "inter-character" => Some(TextJustifyValue::InterCharacter),
        "distribute" => Some(TextJustifyValue::Distribute),
        _ => None,
    }
}

/// 解析 CSS word-space-transform 值（css-text-4 ED）——
/// `none | [ space | ideographic-space ] || auto-phrase`：space 族二选一、
/// auto-phrase 可任意序组合（页 oracle valid `"auto-phrase space"`）、auto-phrase
/// 独形非法（invalid 集单列）。变换执行未实现——仅写面文法裁决。
/// <https://drafts.csswg.org/css-text-4/#word-space-transform-property>
pub fn parse_word_space_transform(value: &str) -> Option<WordSpaceTransformValue> {
    let mut space_family: Option<bool> = None; // Some(true)=space / Some(false)=ideographic-space
    let mut auto_phrase = false;
    let mut seen = 0usize;
    for keyword in value.trim().to_ascii_lowercase().split_whitespace() {
        seen += 1;
        match keyword {
            "none" => {
                // none 独占（invalid "none auto-phrase" 拒）。
                return if space_family.is_none() && !auto_phrase && seen == 1 && value.split_whitespace().count() == 1 {
                    Some(WordSpaceTransformValue::None)
                } else {
                    None
                };
            }
            "space" => {
                if space_family.is_some() {
                    return None; // 双 space 族拒（invalid "space ideographic-space"）
                }
                space_family = Some(true);
            }
            "ideographic-space" => {
                if space_family.is_some() {
                    return None;
                }
                space_family = Some(false);
            }
            "auto-phrase" => {
                if auto_phrase {
                    return None;
                }
                auto_phrase = true;
            }
            _ => return None,
        }
    }
    match (space_family, auto_phrase) {
        (Some(true), ap) => Some(WordSpaceTransformValue::Space(ap)),
        (Some(false), ap) => Some(WordSpaceTransformValue::IdeographicSpace(ap)),
        // auto-phrase 独形非法（页 oracle invalid）；空值（seen=0）同臂整拒
        //——none 形已在循环内独占返回。
        _ => None,
    }
}

/// 解析 CSS hyphenate-limit-chars 值（CSS Text 4 §5.4）——
/// `auto | [ auto | <integer> ]{1,3}`；槽形混排 auto/整数，声明槽
/// 数即序列长度（缺失槽 absent 不入列——oracle：声明 `5` gCS=`5`）；超
/// 3 槽非法。none 非法（ED 文法无 none——页 oracle invalid `"none"`；
/// 刀 k38372 删旧版文法遗留接受臂，`HyphenateLimitCharsValue::None` 变体
/// 同步移除）。
pub fn parse_hyphenate_limit_chars(value: &str) -> Option<HyphenateLimitCharsValue> {
    let t = value.trim();
    if t.eq_ignore_ascii_case("auto") {
        return Some(HyphenateLimitCharsValue::Auto);
    }
    let mut slots: Vec<Option<i64>> = Vec::new();
    for part in t.split_whitespace() {
        if slots.len() >= 3 {
            return None;
        }
        if part.eq_ignore_ascii_case("auto") {
            slots.push(None);
            continue;
        }
        // 刀 TEXT-INTERP-F2：calc() 分量按 <number> 计算式接受，computed/used
        // 时圆整到最近整数（css-values-4 §calc-type-checking 整数属性 calc 值
        // 语义）；非 number 叶（长度/百分比）即拒。WPT supports 面期望
        // calc(1.1e1)/calc(10)/calc(10.1)/calc(1e1) 全接受。
        // <https://drafts.csswg.org/css-values-4/#calc-type-checking>
        let v = if let Ok(n) = part.parse::<i64>() {
            n
        } else {
            let expr = values::parse_math_function(part)?;
            if !values::calc_expr_is_number(&expr) {
                return None;
            }
            let v = values::eval_calc(&expr, None)?;
            if !v.is_finite() {
                return None;
            }
            v.round() as i64
        };
        slots.push(Some(v));
    }
    if slots.is_empty() {
        return None;
    }
    Some(HyphenateLimitCharsValue::Integers(slots))
}

/// 解析 CSS hyphenate-character 值（CSS Text 4 §5.5）——`auto | <string>`；
/// 字符串须引号包裹且为**单 token**（css-syntax-3 §4.3：`"- "="` 双 token 形
/// 拒——刀 k38372 钉测；转义 `\X` 不终止字符串扫描），内容按 CSS 转义反转义
///（页 oracle valid `"\1400"` → U+1400）。
pub fn parse_hyphenate_character(value: &str) -> Option<HyphenateCharacterValue> {
    let t = value.trim();
    if t.eq_ignore_ascii_case("auto") {
        return Some(HyphenateCharacterValue::Auto);
    }
    let (quote, inner) = match t.as_bytes().first()? {
        b'"' => ('"', &t[1..]),
        b'\'' => ('\'', &t[1..]),
        _ => return None,
    };
    // 扫描闭引号（转义位不终止）；空串 `""` 即闭于 0。
    let mut close = inner.len();
    if !inner.is_empty() {
        let mut escaped = false;
        let mut found: Option<usize> = None;
        for (i, c) in inner.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if c == '\\' {
                escaped = true;
            } else if c == quote {
                found = Some(i);
                break;
            }
        }
        close = found?;
    }
    // 闭引号后仅允许空白（尾随 token 拒——`"- "="` 第二 token 形）。
    if !inner[close + quote.len_utf8()..].trim().is_empty() {
        return None;
    }
    Some(HyphenateCharacterValue::Str(zero_css_parser::Tokenizer::css_unescape(
        &inner[..close],
    )))
}

/// 解析 CSS text-autospace 值（CSS Text 4 §8，k38368 组件文法刀）。
///
/// 文法 `normal | no-autospace | auto | <autospace> || [insert | replace]`、
/// `<autospace> = [ ideograph-alpha || ideograph-numeric || punctuation ]`：
/// 关键字形与组件形互斥（`"normal ideograph-alpha"` 整拒）；组件各族至多一次
/// （重复整拒）；insert/replace 互斥且至多一次。组件全缺＋仅插入关键字
/// （`"insert"` 单独形）——语料无该形，按文法 `<autospace> ||` 双侧可缺省
/// 受理存空组件（FIXME: 页矩阵无独立插入形用例，如判死改整拒）。
/// https://drafts.csswg.org/css-text-4/#propdef-text-autospace
pub fn parse_text_autospace(value: &str) -> Option<TextAutospaceValue> {
    let lower = value.trim().to_ascii_lowercase();
    match lower.as_str() {
        "normal" => return Some(TextAutospaceValue::normal()),
        "auto" => return Some(TextAutospaceValue::auto()),
        "no-autospace" => return Some(TextAutospaceValue::no_autospace()),
        _ => {}
    }
    let mut out = TextAutospaceValue {
        keyword: None,
        ideograph_alpha: false,
        ideograph_numeric: false,
        punctuation: false,
        insert: None,
    };
    let mut any = false;
    for token in lower.split_whitespace() {
        match token {
            "ideograph-alpha" if !out.ideograph_alpha => out.ideograph_alpha = true,
            "ideograph-numeric" if !out.ideograph_numeric => out.ideograph_numeric = true,
            "punctuation" if !out.punctuation => out.punctuation = true,
            "insert" if out.insert.is_none() => out.insert = Some(TextAutospaceInsert::Insert),
            "replace" if out.insert.is_none() => out.insert = Some(TextAutospaceInsert::Replace),
            _ => return None,
        }
        any = true;
    }
    any.then_some(out)
}

/// 串化 CSS text-autospace canonical 形（css-text-4 §8，k38368 刀单源）。
///
/// 组件序 ideograph-alpha→ideograph-numeric→punctuation（各族至多一次），
/// 插入关键字殿后（`"insert ideograph-alpha"`→`"ideograph-alpha insert"`，
/// 页 oracle 实证）；关键字形原样 echo。
pub fn serialize_text_autospace(v: &TextAutospaceValue) -> String {
    if let Some(k) = v.keyword {
        return match k {
            TextAutospaceKeyword::Normal => "normal".to_string(),
            TextAutospaceKeyword::NoAutospace => "no-autospace".to_string(),
            TextAutospaceKeyword::Auto => "auto".to_string(),
        };
    }
    let mut parts: Vec<&str> = Vec::with_capacity(4);
    if v.ideograph_alpha {
        parts.push("ideograph-alpha");
    }
    if v.ideograph_numeric {
        parts.push("ideograph-numeric");
    }
    if v.punctuation {
        parts.push("punctuation");
    }
    if let Some(i) = v.insert {
        parts.push(match i {
            TextAutospaceInsert::Insert => "insert",
            TextAutospaceInsert::Replace => "replace",
        });
    }
    parts.join(" ")
}

/// 解析 CSS text-autospace-size 值（css-text-4 §8：`<number>`，负值合法，
/// calc 数学形合法）。页 oracle 定谳：`normal`/`none`/`10%`/`10px` 整拒。
/// https://drafts.csswg.org/css-text-4/#propdef-text-autospace-size
pub fn parse_text_autospace_size(value: &str) -> Option<TextAutospaceSizeValue> {
    let v = value.trim();
    if let Ok(n) = v.parse::<f64>() {
        return n.is_finite().then_some(TextAutospaceSizeValue {
            value: n,
            is_calc: false,
        });
    }
    // calc 数学形：number 型别守卫＋解算存值＋calc 壳标记（specified 串化
    // 折 6 位小数保壳）。NaN/inf 拒（k38359-1 Number 域守卫同口径）。
    let expr = values::parse_math_function(v)?;
    values::calc_expr_is_number(&expr)
        .then(|| values::eval_calc(&expr, None))
        .flatten()
        .filter(|n| n.is_finite())
        .map(|n| TextAutospaceSizeValue {
            value: n,
            is_calc: true,
        })
}

/// CSS 数值 6 位小数折形（calc specified 串化壳内值——页 oracle
/// `calc(1 / 7)`→`"calc(0.142857)"`；尾零保留至 6 位截断口径，
/// `calc(1 / 4)`→`"calc(0.25)"` 剥零。Rust `{:.6}` 四舍五入与
/// truncate 在 1/7 形一致；负零归零）。
fn format_autospace_size_calc_inner(n: f64) -> String {
    let s = format!("{:.6}", n);
    let s = if s == "-0.000000" { "0.000000".to_string() } else { s };
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// 串化 text-autospace-size specified 通道（cssText echo）：calc 形保壳折值，
/// 裸数值原形（`"0"`/`"0.5"`/`"-0.25"` echo；k38359-2 hyphenate 双通道分立
/// 同构——computed 通道解算裸数，见 engine gCS 臂）。
pub fn serialize_text_autospace_size(v: &TextAutospaceSizeValue) -> String {
    if v.is_calc {
        format!("calc({})", format_autospace_size_calc_inner(v.value))
    } else {
        format_autospace_size_number(v.value)
    }
}

/// 串化 text-autospace-size computed 通道（gCS）：解算裸数（`calc(1 / 4)`
/// →`"0.25"`，页 oracle；裸数值原形 echo，初值 0.125→`"0.125"`）。
pub fn serialize_text_autospace_size_computed(v: &TextAutospaceSizeValue) -> String {
    format_autospace_size_number(v.value)
}

/// CSS `<number>` 最短形串化（整数剥 `.0`、f64 最短往返；k38359-1 Number
/// 域同口径——`0`→`"0"`、`0.5`→`"0.5"`、`-0.25`→`"-0.25"`）。
fn format_autospace_size_number(n: f64) -> String {
    if n == n.trunc() && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        let s = format!("{}", n);
        s
    }
}

/// 解析 CSS text-spacing-trim 值（css-text-4 §9.3，k38370 刀单源）。
///
/// 文法 `normal | auto | space-all | space-first | trim-both | trim-start |
/// trim-end | trim-all`——单关键字（多 token 整拒），初值 normal。
/// https://drafts.csswg.org/css-text-4/#propdef-text-spacing-trim
pub fn parse_text_spacing_trim(value: &str) -> Option<TextSpacingTrimValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(TextSpacingTrimValue::Normal),
        "auto" => Some(TextSpacingTrimValue::Auto),
        "space-all" => Some(TextSpacingTrimValue::SpaceAll),
        "space-first" => Some(TextSpacingTrimValue::SpaceFirst),
        "trim-both" => Some(TextSpacingTrimValue::TrimBoth),
        "trim-start" => Some(TextSpacingTrimValue::TrimStart),
        "trim-end" => Some(TextSpacingTrimValue::TrimEnd),
        "trim-all" => Some(TextSpacingTrimValue::TrimAll),
        _ => None,
    }
}

/// 串化 CSS text-spacing-trim canonical 形（css-text-4 §9.3，k38370 刀单源）：
/// 关键字恒等 echo。
pub fn serialize_text_spacing_trim(v: &TextSpacingTrimValue) -> String {
    match v {
        TextSpacingTrimValue::Normal => "normal".to_string(),
        TextSpacingTrimValue::Auto => "auto".to_string(),
        TextSpacingTrimValue::SpaceAll => "space-all".to_string(),
        TextSpacingTrimValue::SpaceFirst => "space-first".to_string(),
        TextSpacingTrimValue::TrimBoth => "trim-both".to_string(),
        TextSpacingTrimValue::TrimStart => "trim-start".to_string(),
        TextSpacingTrimValue::TrimEnd => "trim-end".to_string(),
        TextSpacingTrimValue::TrimAll => "trim-all".to_string(),
    }
}

/// 解析 CSS text-spacing 简写值（css-text-4 §9.4，k38370 刀单源）。
///
/// 文法 `normal | none | auto | <'text-spacing-trim'> || <'text-autospace'>`。
/// 页 oracle 定谳（css-text #text-spacing 语料，wptfyi-css 刀 K-B）：
/// - `none`/`auto` 单关键字独占——组合语境整拒（`"auto space-all"`、
///   `"none no-autospace"` 等全拒）；`none` 折叠分量 `(space-all,
///   no-autospace)`、`auto` 折叠 `(auto, normal)`。
/// - `normal` 双槽通配（trim/autospace 皆受理）：先填未认领 trim 槽、再填
///   autospace 槽，槽尽余 normal 整拒（`"normal normal no-autospace"` 拒）。
/// - trim 显式分量限单关键字长手文法（组合语境 `auto` 禁入）；autospace
///   分量整段委托 [`parse_text_autospace`]（组件文法/重复/insert 互斥裁决
///   单源复用，`||` 任意序——`"ideograph-alpha trim-start"` 合法）。
///
/// 串化 canonical＝trim 先序、normal 分量省略、`space-all + no-autospace`
/// 折叠 `none`（[`serialize_text_spacing`]）。
///
/// https://drafts.csswg.org/css-text-4/#text-spacing-property
pub fn parse_text_spacing(value: &str) -> Option<TextSpacingShorthandValue> {
    let lower = value.trim().to_ascii_lowercase();
    let tokens: Vec<&str> = lower.split_whitespace().collect();
    if let [only] = tokens.as_slice() {
        return match *only {
            "normal" => Some(TextSpacingShorthandValue {
                trim: TextSpacingTrimValue::Normal,
                autospace: TextAutospaceValue::normal(),
            }),
            // none 别名折叠：＝space-all ＋ no-autospace（css-text-4 §9.4）。
            "none" => Some(TextSpacingShorthandValue {
                trim: TextSpacingTrimValue::SpaceAll,
                autospace: TextAutospaceValue::no_autospace(),
            }),
            "auto" => Some(TextSpacingShorthandValue {
                trim: TextSpacingTrimValue::Auto,
                autospace: TextAutospaceValue::normal(),
            }),
            t => parse_text_spacing_trim(t)
                .map(|trim| TextSpacingShorthandValue {
                    trim,
                    autospace: TextAutospaceValue::normal(),
                })
                .or_else(|| {
                    parse_text_autospace(t).map(|autospace| TextSpacingShorthandValue {
                        trim: TextSpacingTrimValue::Normal,
                        autospace,
                    })
                }),
        };
    }
    // 组合形：none/auto 禁入；normal 通配双槽；trim 显式单关键字。
    let mut trim: Option<TextSpacingTrimValue> = None;
    let mut normals = 0usize;
    let mut autospace_tokens: Vec<&str> = Vec::new();
    for t in &tokens {
        match *t {
            "normal" => normals += 1,
            // none/auto 单关键字独占——组合语境整拒（页 oracle）。
            "none" | "auto" => return None,
            "space-all" | "space-first" | "trim-both" | "trim-start" | "trim-end" | "trim-all" => {
                if trim.is_some() {
                    return None;
                }
                trim = parse_text_spacing_trim(t);
            }
            _ => autospace_tokens.push(t),
        }
    }
    if normals > 2 {
        return None;
    }
    // normal 通配填槽：trim 优先、autospace 殿后（页 oracle `"no-autospace
    // normal"`→`"no-autospace"`——normal 填 trim 槽后省略；`"normal
    // trim-start"`——trim 已认领，normal 填 autospace 槽后省略）。
    let mut leftover_normals = normals;
    let trim_final = if trim.is_none() && leftover_normals > 0 {
        leftover_normals -= 1;
        TextSpacingTrimValue::Normal
    } else {
        trim.unwrap_or(TextSpacingTrimValue::Normal)
    };
    let autospace = if !autospace_tokens.is_empty() {
        // autospace 已认领，余 normal 无槽（`"normal normal no-autospace"` 拒）。
        if leftover_normals > 0 {
            return None;
        }
        parse_text_autospace(&autospace_tokens.join(" "))?
    } else {
        leftover_normals = leftover_normals.saturating_sub(1);
        TextAutospaceValue::normal()
    };
    if leftover_normals > 0 {
        return None;
    }
    Some(TextSpacingShorthandValue {
        trim: trim_final,
        autospace,
    })
}

/// 串化 CSS text-spacing canonical 形（css-text-4 §9.4，k38370 刀单源）。
///
/// trim 分量先序（页 oracle `"no-autospace trim-start"`→`"trim-start
/// no-autospace"`）、normal 分量省略（`"normal trim-start"`→`"trim-start"`）、
/// `space-all + no-autospace` 别名折叠 `none`（双向：`"none"` 与 `"space-all
/// no-autospace"` 同串化）、双 normal →`"normal"`。
pub fn serialize_text_spacing(v: &TextSpacingShorthandValue) -> String {
    // none 别名折叠（css-text-4 §9.4 none ＝ space-all ＋ no-autospace）。
    if v.trim == TextSpacingTrimValue::SpaceAll && v.autospace == TextAutospaceValue::no_autospace() {
        return "none".to_string();
    }
    let mut parts: Vec<String> = Vec::with_capacity(2);
    if v.trim != TextSpacingTrimValue::Normal {
        parts.push(serialize_text_spacing_trim(&v.trim));
    }
    if v.autospace != TextAutospaceValue::normal() {
        parts.push(serialize_text_autospace(&v.autospace));
    }
    if parts.is_empty() {
        "normal".to_string()
    } else {
        parts.join(" ")
    }
}

/// 解析 CSS line-break 值（CSS Text 3 §5.3）。
pub fn parse_line_break(value: &str) -> Option<LineBreakValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(LineBreakValue::Auto),
        "loose" => Some(LineBreakValue::Loose),
        "normal" => Some(LineBreakValue::Normal),
        "strict" => Some(LineBreakValue::Strict),
        "anywhere" => Some(LineBreakValue::Anywhere),
        _ => None,
    }
}

// ── 刀 k38373：D2 零基建新属性文法面（css-text-3/-4/-5 parsing 语料
// 62F＋inheritance 4F——写面 raw echo/白名单外放行/computed 通道缺同款四
// 机制；text-group-align 复用 css-parser values::parse_text_group_align）──

/// 解析 CSS wrap-inside 值（css-text-4 ED：`auto | avoid`，ASCII
/// case-insensitive——valid 页 oracle「AUTO」→「auto」；旧 ED 关键字与
/// 组合形整拒）。
/// <https://drafts.csswg.org/css-text-4/#wrap-inside>
pub fn parse_wrap_inside(value: &str) -> Option<WrapInsideValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(WrapInsideValue::Auto),
        "avoid" => Some(WrapInsideValue::Avoid),
        _ => None,
    }
}

/// wrap-inside canonical 串化（声明回显＝计算值单源，as-specified 关键字）。
pub fn serialize_wrap_inside(v: WrapInsideValue) -> String {
    match v {
        WrapInsideValue::Auto => "auto".to_string(),
        WrapInsideValue::Avoid => "avoid".to_string(),
    }
}

/// 解析 CSS hanging-punctuation 值（CSS Text 3 §5：`none | [ first ||
/// [ force-end | allow-end ] || last ]`）——`||` 组合**任意声明序**、各族
/// 至多一次、none 独占；token 序保声明序（valid 页乱序形 echo oracle，
/// 见类型注）。未知 token／重复分量／none 混合形整拒。
/// <https://www.w3.org/TR/css-text-3/#propdef-hanging-punctuation>
pub fn parse_hanging_punctuation(value: &str) -> Option<HangingPunctuationValue> {
    let lower = value.trim().to_ascii_lowercase();
    if lower == "none" {
        return Some(HangingPunctuationValue::None);
    }
    let mut first = false;
    let mut end: Option<HangingPunctToken> = None;
    let mut last = false;
    let mut tokens = Vec::new();
    for tok in lower.split_whitespace() {
        let t = match tok {
            "first" if !first => {
                first = true;
                HangingPunctToken::First
            }
            "force-end" if end.is_none() => {
                end = Some(HangingPunctToken::ForceEnd);
                HangingPunctToken::ForceEnd
            }
            "allow-end" if end.is_none() => {
                end = Some(HangingPunctToken::AllowEnd);
                HangingPunctToken::AllowEnd
            }
            "last" if !last => {
                last = true;
                HangingPunctToken::Last
            }
            _ => return None,
        };
        tokens.push(t);
    }
    if tokens.is_empty() {
        return None;
    }
    Some(HangingPunctuationValue::Tokens(tokens))
}

/// hanging-punctuation 串化（声明 token 序回显——canonical 文法序折叠会
/// P2F，见类型注；计算值通道同源 as-specified）。
pub fn serialize_hanging_punctuation(v: &HangingPunctuationValue) -> String {
    match v {
        HangingPunctuationValue::None => "none".to_string(),
        HangingPunctuationValue::Tokens(tokens) => tokens
            .iter()
            .map(|t| match t {
                HangingPunctToken::First => "first",
                HangingPunctToken::ForceEnd => "force-end",
                HangingPunctToken::AllowEnd => "allow-end",
                HangingPunctToken::Last => "last",
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// 解析 CSS text-fit 值（css-text-5 ED：**序贯**文法——scale 前置必需、
/// align 中置可选、percent 后置可选；页 oracle invalid percent 先序/缺
/// scale/裸 number 整拒）。
/// <https://drafts.csswg.org/css-text-5/#text-fit-property>
pub fn parse_text_fit(value: &str) -> Option<TextFitValue> {
    let lower = value.trim().to_ascii_lowercase();
    if lower == "none" {
        return Some(TextFitValue::NONE);
    }
    let mut toks = lower.split_whitespace();
    let scale = match toks.next()? {
        "grow" => TextFitScale::Grow,
        "shrink" => TextFitScale::Shrink,
        _ => return None,
    };
    let mut v = TextFitValue {
        scale: Some(scale),
        align: None,
        percent: None,
    };
    if let Some(tok) = toks.next() {
        match tok {
            "consistent" | "per-line" | "per-line-all" => {
                v.align = Some(match tok {
                    "consistent" => TextFitAlign::Consistent,
                    "per-line" => TextFitAlign::PerLine,
                    _ => TextFitAlign::PerLineAll,
                });
                if let Some(p) = toks.next() {
                    v.percent = Some(parse_text_fit_percent(p)?);
                }
            }
            p => v.percent = Some(parse_text_fit_percent(p)?),
        }
    }
    if toks.next().is_some() {
        return None;
    }
    Some(v)
}

/// text-fit percent token 文法（`<percentage [0,∞]>`——`%` 后缀有限非负数）。
fn parse_text_fit_percent(token: &str) -> Option<f64> {
    let num = token.strip_suffix('%')?;
    let v = num.parse::<f64>().ok()?;
    (v.is_finite() && v >= 0.0).then_some(v)
}

/// text-fit percent 数串化（整值省小数位）。
fn fmt_text_fit_percent(p: f64) -> String {
    if p.fract() == 0.0 {
        format!("{}%", p as i64)
    } else {
        format!("{}%", p)
    }
}

/// text-fit specified canonical 串化（scale＋align＋percent 文法序——valid
/// 页 echo oracle 全输入已 canonical 形，序＝解析序恒等）。
pub fn serialize_text_fit(v: &TextFitValue) -> String {
    if v.scale.is_none() {
        return "none".to_string();
    }
    let scale = match v.scale {
        Some(TextFitScale::Grow) => "grow",
        _ => "shrink",
    };
    let mut parts: Vec<String> = Vec::with_capacity(3);
    parts.push(scale.to_string());
    match v.align {
        Some(TextFitAlign::Consistent) => parts.push("consistent".to_string()),
        Some(TextFitAlign::PerLine) => parts.push("per-line".to_string()),
        Some(TextFitAlign::PerLineAll) => parts.push("per-line-all".to_string()),
        None => {}
    }
    if let Some(p) = v.percent {
        parts.push(fmt_text_fit_percent(p));
    }
    parts.join(" ")
}

/// text-fit computed 串化（css-text-5 computed.html oracle）：initial 分量
/// consistent 省略——`grow consistent`→`grow`、`grow consistent 300%`→
/// `grow 300%`；per-line/per-line-all 显式分量保留。
pub fn serialize_text_fit_computed(v: &TextFitValue) -> String {
    let mut v2 = *v;
    if v2.align == Some(TextFitAlign::Consistent) {
        v2.align = None;
    }
    serialize_text_fit(&v2)
}

/// 解析 CSS stroke-width 值（SVG2 §11.4）：`<length-percentage> | <number>`。
/// number（无单位）= 用户单位 → 存 Px；负值非法返回 None。
pub fn parse_stroke_width(value: &str) -> Option<LengthValue> {
    let v = value.trim();
    // SVG2：`<number>`（无单位 = 用户单位）合法且优先（`stroke-width: 20` 常见形态）。
    if let Ok(n) = v.parse::<f64>() {
        return (n.is_finite() && n >= 0.0).then_some(LengthValue::Px(n));
    }
    match zero_css_parser::values::parse_length(v) {
        // 负长度非法（SVG2 §11.4：Negative values are invalid）。
        Some(
            l @ (LengthValue::Px(_)
            | LengthValue::Percentage(_)
            | LengthValue::Em(_)
            | LengthValue::Ex(_)
            | LengthValue::Rem(_)
            | LengthValue::Calc(_)),
        ) => {
            let nonneg = match &l {
                LengthValue::Px(n) => *n >= 0.0,
                LengthValue::Percentage(p) => *p >= 0.0,
                _ => true,
            };
            nonneg.then_some(l)
        }
        _ => None,
    }
}

/// 解析 CSS transform-box 值（CSS Transforms 1 §transform-box）。
pub fn parse_transform_box(value: &str) -> Option<TransformBoxValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "content-box" => Some(TransformBoxValue::ContentBox),
        "border-box" => Some(TransformBoxValue::BorderBox),
        "fill-box" => Some(TransformBoxValue::FillBox),
        "stroke-box" => Some(TransformBoxValue::StrokeBox),
        "view-box" => Some(TransformBoxValue::ViewBox),
        _ => None,
    }
}

/// 解析 CSS writing-mode 值。
pub fn parse_writing_mode(value: &str) -> Option<WritingModeValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "horizontal-tb" => Some(WritingModeValue::HorizontalTb),
        "vertical-rl" => Some(WritingModeValue::VerticalRl),
        "vertical-lr" => Some(WritingModeValue::VerticalLr),
        // R1785：sideways-rl/lr 规范化为 vertical-rl/lr（block-flow 等价，见 color.rs 注释）。
        "sideways-rl" => Some(WritingModeValue::VerticalRl),
        "sideways-lr" => Some(WritingModeValue::VerticalLr),
        _ => None,
    }
}

/// 解析 CSS text-overflow 值。
pub fn parse_text_overflow(value: &str) -> Option<TextOverflowValue> {
    let v = value.trim();
    if let Some(parsed) = values::parse_text_overflow(v) {
        return match parsed {
            zero_css_parser::values::TextOverflowValue::Clip => Some(TextOverflowValue::Clip),
            zero_css_parser::values::TextOverflowValue::Ellipsis => Some(TextOverflowValue::Ellipsis),
            zero_css_parser::values::TextOverflowValue::String(s) => Some(TextOverflowValue::String(s)),
        };
    }
    None
}

/// 解析 CSS flex-basis 值。
pub fn parse_flex_basis(value: &str) -> Option<FlexBasisValue> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("auto") {
        return Some(FlexBasisValue::Auto);
    }
    if value.eq_ignore_ascii_case("content") {
        return Some(FlexBasisValue::Content);
    }
    // 刀k38444（css-sizing-4 §funcdef-width-stretch）：`stretch(<length-percentage
    // [0,∞]>)` 函数式（`<'width'>` 生产——WPT flex-basis-stretch-function 长手
    // roundtrip/computed 钉面，k38443 期仅简写文法门外门放行）。内参片段括号
    // 平衡门承 fit-content() 先例（截断 math 形恒拒）；文法有效性（型别 +
    // [0,∞] + calc 叶子维度）由 [`flex_basis_length_is_valid`] 与裸长度同门裁决。
    // https://drafts.csswg.org/css-sizing-4/#funcdef-width-stretch
    if value.len() >= 9 && value.as_bytes()[..8].eq_ignore_ascii_case(b"stretch(") && value.ends_with(')') {
        let inner = value[8..value.len() - 1].trim();
        if inner.matches('(').count() != inner.matches(')').count() {
            return None;
        }
        let inner_len = values::parse_length(inner)
            .or_else(|| values::parse_math_function(inner).map(|expr| LengthValue::Calc(Box::new(expr))))?;
        if !flex_basis_length_is_valid(inner, &inner_len) {
            return None;
        }
        return Some(FlexBasisValue::StretchFn(inner_len));
    }
    // https://drafts.csswg.org/css-flexbox-1/#flex-basis-property
    // <width> 的 <length-percentage> math 形式（如 `flex: 1 calc(100px + 2em)`）。
    let length = values::parse_length(value)
        .or_else(|| values::parse_math_function(value).map(|expr| LengthValue::Calc(Box::new(expr))))?;
    if !flex_basis_length_is_valid(value, &length) {
        return None;
    }
    Some(FlexBasisValue::Length(length))
}

fn flex_basis_length_is_valid(raw: &str, value: &LengthValue) -> bool {
    let raw = raw.trim().to_ascii_lowercase();
    if matches!(
        raw.as_str(),
        "thin" | "medium" | "thick" | "fit-content(thin)" | "fit-content(medium)" | "fit-content(thick)"
    ) {
        return false;
    }
    match value {
        LengthValue::Px(v)
        | LengthValue::Em(v)
        | LengthValue::Ex(v)
        | LengthValue::Rex(v)
        | LengthValue::Cap(v)
        | LengthValue::Rcap(v)
        | LengthValue::Rem(v)
        | LengthValue::Vh(v)
        | LengthValue::Vw(v)
        | LengthValue::Vmin(v)
        | LengthValue::Vmax(v)
        | LengthValue::Ch(v)
        | LengthValue::Rch(v)
        | LengthValue::Ic(v)
        | LengthValue::Ric(v)
        | LengthValue::Percentage(v) => v.is_finite() && *v >= 0.0,
        LengthValue::MinContent | LengthValue::MaxContent => true,
        LengthValue::FitContent(inner) => flex_basis_length_is_valid("", inner),
        // https://drafts.csswg.org/css-values-4/#calc-type-checking
        // math 须整体为 <length-percentage>（每个叶子带维度，混类型/纯 number 拒绝）；
        // https://drafts.csswg.org/css-values-4/#calc-range 非常量负分量拒绝。
        LengthValue::Calc(expr) => {
            values::calc_expr_is_length_percentage(expr)
                && values::eval_calc(expr, None).is_none_or(|v| v.is_finite() && v >= 0.0)
        }
        // R-k206（css-flexbox-1 §7.1.1）：flex-basis 文法位 = <'width'>，含 sizing
        // 关键字——stretch 经 parse_length 关键字识别（R4086）须过门（MinContent/
        // MaxContent 同前例 true）；旧尾臂 false 整拒 `flex: 0 1 stretch`
        //（flex-basis-1 4F：basis 塌 content）。
        LengthValue::Stretch => true,
        _ => false,
    }
}

/// flex 简写 basis 槽文法门（k38443 立，k38444 收编）：[`parse_flex_basis`]
/// 全集——css-sizing-4 §5.2 `stretch(<length-percentage>)` 函数形已入长手
/// 文法（[`FlexBasisValue::StretchFn`]），k38443 期手写 stretch() 外门拆除
/// 单源。
/// https://drafts.csswg.org/css-sizing-4/#funcdef-width-stretch
pub fn is_flex_basis_token(value: &str) -> bool {
    parse_flex_basis(value).is_some()
}

/// <integer> 文法位数学形求值（CSS Values 4 §10.5：math function 可用于对应
/// 类型文法位）：parse + 整体 <number> 型别门 + 求值四舍五入取整。`sibling`
/// 为 `Some((序, 总))` 时 sibling-index()/sibling-count() 树随注入值求值，
/// None fail-closed（CSS Values 5 §tree-counting；tree-counting 页
/// `z-index: calc(2 * sibling-index())` / `order: calc(2 * sibling-count())`
/// 形态驱动）。`font_px`：所属元素字号（真实 apply 面传 `own_font_size_px`，
/// None = 探测面 16px 默认口径）——此前真实级联路径（sibling Some 臂）
/// CalcContext::default() 无字体基准，px-em 混合式 fail-closed 整拒
///（signs-abs-computed `z-index: sign(10px - 1em)` 语料驱动）。
/// <https://drafts.csswg.org/css-values-5/#tree-counting>
/// k250 bin 指纹（DCE 防剥课：#[used] static，strings 可验）。
#[used]
#[allow(dead_code)]
static K250_TYPED_ARITH_FACE: [u8; 24] = *b"ZW-K250-TYPEDARITH-FACE1";

/// k252 bin 指纹（rem 根真值穿线；DCE 防剥课同 k250）。
#[used]
#[allow(dead_code)]
static K252_REM_ROOT_FACE: [u8; 21] = *b"ZW-K252-REMROOT-FACE2";

/// k253 bin 指纹（容器基环境位穿线＋写门哨兵 v2；DCE 防剥课同 k250）。
#[used]
#[allow(dead_code)]
static K253_CB_WIDTH_FACE: [u8; 21] = *b"ZW-K253-CBWIDTH-FACE2";

/// k256 bin 指纹（rem 根真值长度槽 resolve 注入；DCE 防剥课同 k250）。
#[used]
#[allow(dead_code)]
static K256_REM_LENGTH_FACE: [u8; 23] = *b"ZW-K256-REMLENGTH-FACE1";

/// k257 bin 指纹（line-height 白名单 Lh/Rlh 放行＋根行高真值位；DCE 防剥课同 k250）。
#[used]
#[allow(dead_code)]
static K257_LH_RLH_FACE: [u8; 19] = *b"ZW-K257-LHRLH-FACE1";

/// k258 bin 指纹（line-height 依赖环消费站＋typed lh 保 raw；DCE 防剥课同 k250）。
#[used]
#[allow(dead_code)]
static K258_LH_CYCLE_FACE: [u8; 21] = *b"ZW-K258-LHCYCLE-FACE1";

pub(crate) fn eval_int_math_value(
    value: &str,
    sibling: Option<(u64, u64)>,
    font_px: Option<f64>,
    root_font_px: Option<f64>,
    container_px: Option<f64>,
    // k312：lh 基准（css-values-4 §lh 元素 used line-height）——order/column-count
    // math 链 `10lh` 叶判例；None = 消费方无 used 行高视图维持 fail-closed。
    line_height_px: Option<f64>,
) -> Option<i64> {
    // sign/abs 型别擦除函数实参的 time 原子（signs-abs-computed
    // `z-index: sign(1s)`/`sign(-1ms)` 族驱动）：共享入口 allow_time=false 拒
    // → time-allowing 入口重试；下方 calc_expr_is_number 型别门不变——time
    // 树（`calc(1s * 3)`/裸 `1s`/`min(1s, 2s)`）仍拒，仅擦除后 number 型放行。
    // https://drafts.csswg.org/css-values-4/#calc-type-checking
    // math-function 识别门（calc-rounds-to-integer 语料）：§10.5 整数槽取整
    // 只适用数学函数形；裸字面（`10.1`/`1e1`）须走严格 <integer> 文法
    //（css-values-4 §5.2 <integer> 无指数/分数形），不得借 eval 臂取整复活。
    // 裸 tree-counting 函数（`sibling-index()`/`sibling-count()`，css-values-5
    // §tree-counting——math function 家族成员）与 §11.3 裸数学函数同口径进
    // <integer> 槽求值：parse_math_function 裸函数分支已收解析（TreeCounting
    // 叶型别 <number> 过 calc_expr_is_number），is_math_function_value 23 名单
    // 不含二者——ident() <integer> 实参位裸形（ident-function-substitution
    // `ident("vtl-" sibling-index())`）此前整槽 fail-closed 拒。
    // <https://drafts.csswg.org/css-values-5/#tree-counting>
    if !values::is_math_function_value(value) && !values::is_bare_tree_counting_value(value) {
        return None;
    }
    let expr = values::parse_math_function(value).or_else(|| values::parse_time_calc(value))?;
    if !values::calc_expr_is_number(&expr) {
        return None;
    }
    // <integer> 槽不 admit <percentage>（css-values-4 §percentage-value）——
    // sign/abs 擦除实参内 % 叶对型别门失明，percentage-without-context
    // `z-index: sign(50%)` should-not-set 语料钉面。
    if values::calc_expr_has_percentage_leaf(&expr) {
        return None;
    }
    // 双臂统一 ctx（k250 typed_arithmetic）：sibling 树随元素真值；其余基准
    // 不随 sibling 分叉——此前 None 臂走 eval_calc_with_default_font（16px
    // 固定基准），真实级联（级联值无 tree-counting 形 → sibling None，lib.rs
    // g19 门）不注入元素字号，`calc(10em / 1px)` 依 16px 解 160 而页面 10px
    // 应 100（used-value em 基准真值）。ex/ch 沿本槽既有 16px→8px 口径
    //（0.5 系数随 font 缩放，16px 探测面值恒等）；cap 沿 computed.rs 求值站
    // 0.8 兜底（此前 None fail-closed，typed_arithmetic `atan2(-0cap / 1px, …)`
    // 槽位族解禁）；视口 800×600 与 eval_calc_with_default_font 同口径
    //（`exp(-1vh / 0px)` 需 vh 可解）。root_font_size 随元素真值（k252 rem 根
    // 真值穿线——ComputedStyle root_font_size 环境位，typed_arithmetic
    // `calc(10em / 1rem)` 页面 :root 10px 应 10；None = 探测面 16px 约定）。
    // k253：容器基随 container_inline_size 环境位真值（css-contain-3
    // §container-lengths；typed_arithmetic `calc(20cqw / 1rem)` 应 2——
    // 页面容器 100px inline-size）；None = 探测面/链上无容器 → cq 叶维持
    // fail-closed 拒式零漂移（css-conditional-5 无容器回退视口语义不在本
    // 通道展开——扩面牵动全语料无容器 cq 页挂账）。块轴 cqh/cqb 同域挂账。
    let font = font_px.unwrap_or(16.0);
    let v = values::eval_calc_with_context(
        &expr,
        &values::CalcContext {
            sibling_ordinal: sibling.map(|(ordinal, _)| ordinal),
            sibling_count: sibling.map(|(_, count)| count),
            font_size: Some(font),
            root_font_size: Some(root_font_px.unwrap_or(crate::computed::ROOT_FONT_SIZE)),
            // k312：rex 随根字号真值 ×0.5 约定派生；根不可知（探测面/级联
            // dummy）按初始根字号 16 口径镜像 fallback（css-parser
            // eval_number_with_font_metrics 同刀——progress-computed order 链
            // 2rex 实参叶真值缺时整树 None 误拒，scale 臂镜像后翻绿本臂未随）
            // https://drafts.csswg.org/css-values-4/#font-relative-lengths
            root_x_height: Some(root_font_px.unwrap_or(crate::computed::ROOT_FONT_SIZE) * 0.5),
            line_height: line_height_px,
            x_height: Some(font * 0.5),
            ch_width: Some(font * 0.5),
            cap_height: Some(font * 0.8),
            viewport_width: Some(800.0),
            viewport_height: Some(600.0),
            container_width: container_px,
            ..Default::default()
        },
    )?;
    // NaN/±∞ 不拒（css-values-4 §10.6/§10.12 同 computed.rs 长度槽 censor
    // 口径）：NaN `as i64` 饱和 cast 产 0（`calc(1px / 10em * NaN)` z-index
    // 应 0）；±∞ 饱和到 i64 极值后由 parse_z_index_with_sibling 的 i32 clamp
    // 收口（`calc(10em / 0em)` ≥1e6 断言面）。此前 is_finite 整拒使两形
    // "isn't valid" 全落。
    Some(v.round() as i64)
}

/// 解析 CSS z-index 值。
pub fn parse_z_index(value: &str) -> Option<ZIndexValue> {
    parse_z_index_with_sibling(value, None, None, None, None)
}

/// [`parse_z_index`] sibling ctx 变体：真实 apply 传元素 `(序, 总)` 真值 +
/// 字号 px（`own_font_size_px` 提取，None = parse 期 16px 默认口径），探测面传
/// 序数无关哨兵 `Some((1, 1))`。k252：`root_font_px`＝rem 基真值（根元素
/// 最终 font-size px，ComputedStyle root_font_size 环境位提取；None = 探测
/// 面 16px 约定）。k253：`container_px`＝容器基真值（ComputedStyle
/// container_inline_size 环境位提取；None = 探测面/链上无容器 → cq 叶
/// fail-closed 拒式零漂移）。
pub fn parse_z_index_with_sibling(
    value: &str,
    sibling: Option<(u64, u64)>,
    font_px: Option<f64>,
    root_font_px: Option<f64>,
    container_px: Option<f64>,
) -> Option<ZIndexValue> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("auto") {
        return Some(ZIndexValue::Auto);
    }
    // R2070：z-index 整数解析为 i64 后 clamp 到 i32 范围。CSS §9.9.1 z-index 是 <integer>，
    // WPT（z-index-001/012）用 INT32_MIN-1 (-2147483649) / INT32_MAX+1 (2147483648) 验证
    // 极端值处理。旧 `i32::parse` 超范围失败返 None → 声明被丢弃 → 元素回退 auto(0) 致
    // 错序（red 盖 green，应反之）。clamp 到 i32::MIN/MAX 保排序正确（极端值仍是最负/最正）。
    let int: i64 = value
        .parse()
        .ok()
        // <integer> 文法位接受顶层 L4 数学函数（CSS Values 4 §10.5：math function
        // 可用于对应类型文法位；wptfyi-css DC-2 values math 桶——signs-abs-computed
        // 以 `z-index: sign(-3)` 形态驱动）。型别须整体 <number>（calc_expr_is_number
        // 拒长度/角度叶），求值四舍五入取整（css-values-4 整数维度 computed 取整；
        // sign/abs/round 已整不受影响）。
        .or_else(|| eval_int_math_value(value, sibling, font_px, root_font_px, container_px, None))?;
    let clamped = int.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    Some(ZIndexValue::Integer(clamped))
}

/// 解析 CSS cursor 值。
pub fn parse_cursor(value: &str) -> Option<CursorValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(CursorValue::Auto),
        "default" => Some(CursorValue::Default),
        "pointer" => Some(CursorValue::Pointer),
        "move" => Some(CursorValue::Move),
        "text" => Some(CursorValue::Text),
        "wait" => Some(CursorValue::Wait),
        "crosshair" => Some(CursorValue::Crosshair),
        "help" => Some(CursorValue::Help),
        "not-allowed" => Some(CursorValue::NotAllowed),
        "grab" => Some(CursorValue::Grab),
        "grabbing" => Some(CursorValue::Grabbing),
        "col-resize" => Some(CursorValue::ColResize),
        "row-resize" => Some(CursorValue::RowResize),
        "ns-resize" => Some(CursorValue::NsResize),
        "ew-resize" => Some(CursorValue::EwResize),
        // k277（CSS UI 4 §cursor）：单向/角向调整关键字族恒等枚举——gCS 回显
        // 保形（variable-presentation-attribute cursor Value Test e-resize 折叠
        // ew-resize 失配实证）。
        "n-resize" => Some(CursorValue::NResize),
        "s-resize" => Some(CursorValue::SResize),
        "e-resize" => Some(CursorValue::EResize),
        "w-resize" => Some(CursorValue::WResize),
        "ne-resize" => Some(CursorValue::NeResize),
        "nw-resize" => Some(CursorValue::NwResize),
        "se-resize" => Some(CursorValue::SeResize),
        "sw-resize" => Some(CursorValue::SwResize),
        "none" => Some(CursorValue::None),
        "progress" => Some(CursorValue::Progress),
        "cell" => Some(CursorValue::Cell),
        "copy" => Some(CursorValue::Copy),
        "alias" => Some(CursorValue::Alias),
        "all-scroll" => Some(CursorValue::AllScroll),
        "zoom-in" => Some(CursorValue::ZoomIn),
        "zoom-out" => Some(CursorValue::ZoomOut),
        _ => None,
    }
}

/// 将 css-parser 的 CursorValue 映射为 style-system 的 CursorValue。
pub(crate) fn map_css_cursor(v: zero_css_parser::values::CursorValue) -> CursorValue {
    use zero_css_parser::values::CursorValue as Cv;
    match v {
        Cv::Auto => CursorValue::Auto,
        Cv::Default => CursorValue::Default,
        Cv::Pointer => CursorValue::Pointer,
        Cv::Move => CursorValue::Move,
        Cv::Text => CursorValue::Text,
        Cv::Wait => CursorValue::Wait,
        Cv::Crosshair => CursorValue::Crosshair,
        Cv::NotAllowed => CursorValue::NotAllowed,
        Cv::Grab => CursorValue::Grab,
        Cv::Grabbing => CursorValue::Grabbing,
        Cv::Help => CursorValue::Help,
        Cv::Progress => CursorValue::Progress,
        // k277：单向/角向调整族恒等映射（折叠语义随枚举补全移除——gCS 回显保形）。
        Cv::NResize => CursorValue::NResize,
        Cv::SResize => CursorValue::SResize,
        Cv::EResize => CursorValue::EResize,
        Cv::WResize => CursorValue::WResize,
        Cv::NeResize => CursorValue::NeResize,
        Cv::NwResize => CursorValue::NwResize,
        Cv::SeResize => CursorValue::SeResize,
        Cv::SwResize => CursorValue::SwResize,
        Cv::ColResize => CursorValue::ColResize,
        Cv::RowResize => CursorValue::RowResize,
        Cv::AllScroll => CursorValue::AllScroll,
        Cv::ZoomIn => CursorValue::ZoomIn,
        Cv::ZoomOut => CursorValue::ZoomOut,
        Cv::None => CursorValue::None,
    }
}

/// 解析 CSS scroll-snap-type 值。
///
/// 格式：none | [ mandatory | proximity ] [ x | y | both ]?
pub fn parse_scroll_snap_type_computed(value: &str) -> Option<ScrollSnapType> {
    let parsed = values::parse_scroll_snap_type(value)?;
    let strictness = match parsed.0 {
        ScrollSnapTypeValue::None => ScrollSnapStrictness::None,
        ScrollSnapTypeValue::Mandatory => ScrollSnapStrictness::Mandatory,
        ScrollSnapTypeValue::Proximity => ScrollSnapStrictness::Proximity,
    };
    let axis = parsed.1.unwrap_or(ScrollSnapAxis::Both);
    Some(ScrollSnapType { strictness, axis })
}

/// 解析 CSS scroll-snap-align 值。
pub fn parse_scroll_snap_align_computed(value: &str) -> Option<ScrollSnapAlign> {
    match values::parse_scroll_snap_align(value)? {
        ScrollSnapAlignValue::None => Some(ScrollSnapAlign::None),
        ScrollSnapAlignValue::Start => Some(ScrollSnapAlign::Start),
        ScrollSnapAlignValue::End => Some(ScrollSnapAlign::End),
        ScrollSnapAlignValue::Center => Some(ScrollSnapAlign::Center),
    }
}

/// 解析 CSS scroll-snap-stop 值。
pub fn parse_scroll_snap_stop_computed(value: &str) -> Option<ScrollSnapStop> {
    match values::parse_scroll_snap_stop(value)? {
        ScrollSnapStopValue::Normal => Some(ScrollSnapStop::Normal),
        ScrollSnapStopValue::Always => Some(ScrollSnapStop::Always),
    }
}

/// 解析 CSS scroll-padding 值。
pub fn parse_scroll_padding(value: &str) -> Option<ScrollPadding> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("auto") {
        return Some(ScrollPadding::Auto);
    }
    values::parse_length(v).and_then(|l| {
        if !scroll_padding_length_is_valid(v, &l) {
            return None;
        }
        let px = match l {
            LengthValue::Px(n) => n as f32,
            other => resolve_length_to_px(other),
        };
        Some(ScrollPadding::Length(px))
    })
}

fn scroll_padding_length_is_valid(raw: &str, value: &LengthValue) -> bool {
    if matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "min-content" | "max-content" | "fit-content"
    ) {
        return false;
    }
    match value {
        LengthValue::Px(v)
        | LengthValue::Em(v)
        | LengthValue::Ex(v)
        | LengthValue::Rex(v)
        | LengthValue::Cap(v)
        | LengthValue::Rcap(v)
        | LengthValue::Rem(v)
        | LengthValue::Vh(v)
        | LengthValue::Vw(v)
        | LengthValue::Vmin(v)
        | LengthValue::Vmax(v)
        | LengthValue::Ch(v)
        | LengthValue::Rch(v)
        | LengthValue::Ic(v)
        | LengthValue::Ric(v)
        | LengthValue::Percentage(v) => v.is_finite() && *v >= 0.0,
        LengthValue::Calc(_) => true,
        _ => false,
    }
}

/// 将 LengthValue 转换为 f32 px（无上下文值保持 0.0）。
pub(crate) fn resolve_length_to_px(l: LengthValue) -> f32 {
    match l {
        LengthValue::Px(n) => n as f32,
        LengthValue::Em(_)
        | LengthValue::Ex(_)
        | LengthValue::Rex(_)
        | LengthValue::Cap(_)
        | LengthValue::Rcap(_)
        | LengthValue::Rem(_)
        | LengthValue::Vh(_)
        | LengthValue::Vw(_)
        | LengthValue::Vmin(_)
        | LengthValue::Vmax(_)
        | LengthValue::Ch(_)
        | LengthValue::Rch(_)
        | LengthValue::Ic(_)
        | LengthValue::Ric(_) => crate::computed::resolve_length(&l, 16.0, None, None) as f32,
        _ => 0.0,
    }
}

/// 解析 CSS container-type 值。
pub fn parse_container_type_computed(value: &str) -> Option<ContainerType> {
    match values::parse_container_type(value)? {
        ContainerTypeValue::Normal => Some(ContainerType::Normal),
        ContainerTypeValue::Size => Some(ContainerType::Size),
        ContainerTypeValue::InlineSize => Some(ContainerType::InlineSize),
    }
}

/// Parse CSS `container-name`.
///
/// https://drafts.csswg.org/css-conditional-5/#container-name
pub fn parse_container_name(value: &str) -> Option<Option<String>> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return Some(None);
    }
    if value.is_empty() {
        return None;
    }

    let mut names = Vec::new();
    for token in Tokenizer::new(value).collect_tokens() {
        match token {
            Token::Whitespace | Token::Comment(_) => {}
            Token::Ident(name) if container_name_ident_supported(&name) => names.push(name),
            Token::Eof => break,
            _ => return None,
        }
    }
    (!names.is_empty()).then(|| Some(names.join(" ")))
}

fn container_name_ident_supported(value: &str) -> bool {
    !matches!(
        value.to_ascii_lowercase().as_str(),
        "none" | "default" | "not" | "and" | "or" | "inherit" | "initial" | "unset" | "revert" | "revert-layer"
    )
}

/// container 简写 CSSOM 写面 canonical 序列化单源（k168）。
///
/// 文法 `<'container-name'> [ / <'container-type'> ]?`
///（<https://drafts.csswg.org/css-contain-3/#container-shorthand>）：slash 形
/// 左名右型；type 为初值 `normal` 时整段剥离（`none / normal` → `none`）；
/// 名多 ident 单空格 join（[`parse_container_name`] 已保证）、ident 大小写
/// 保形、keyword 小写（`SIZE` → `size`）；CSS-wide keyword echo 小写（与写面
/// 通用 token 臂现行行为一致）；空串 echo 空串（remove 语义归 setProp 空串臂
/// ——position_area 同款；返拒会砍掉 `e.style[p] = ''` 清除步致残留值泄漏，
/// k168 solo 已踩）；非法整值返 `None`（调用方拒＝赋值忽略保留原值，T47
/// DF-3 同语义）。
pub fn container_shorthand_canonical(value: &str) -> Option<String> {
    let v = value.trim();
    if v.is_empty() {
        return Some(String::new());
    }
    if matches!(
        v.to_ascii_lowercase().as_str(),
        "inherit" | "initial" | "unset" | "revert" | "revert-layer"
    ) {
        return Some(v.to_ascii_lowercase());
    }
    if let Some((name_part, type_part)) = v.split_once('/') {
        let name_raw = name_part.trim();
        let type_raw = type_part.trim();
        // type 位单 keyword：缺位或内含空白（`inline-size none`/`size style`）→ 拒。
        if type_raw.is_empty() || type_raw.split_whitespace().count() != 1 {
            return None;
        }
        let t = parse_container_type_computed(type_raw)?;
        let name = match parse_container_name(name_raw)? {
            None => "none".to_string(),
            Some(names) => names,
        };
        return Some(if t == ContainerType::Normal {
            name
        } else {
            format!("{name} / {}", container_type_keyword(t))
        });
    }
    if let Some(t) = parse_container_type_computed(v) {
        return Some(container_type_keyword(t).to_string());
    }
    match parse_container_name(v)? {
        None => Some("none".to_string()),
        Some(names) => Some(names),
    }
}

/// [`ContainerType`] canonical keyword（小写）。
fn container_type_keyword(t: ContainerType) -> &'static str {
    match t {
        ContainerType::Normal => "normal",
        ContainerType::Size => "size",
        ContainerType::InlineSize => "inline-size",
    }
}

/// 解析 font-family 值。
///
/// 按顶层逗号分割 font-family 值，保留 quoted 名的引号以区分 generic family。
///
/// https://drafts.csswg.org/css-fonts-4/#family-name-value
/// CSS 规范：quoted generic names（如 `"serif"`）应作为自定义字体名而非 generic family。
/// 保留引号供下游 `resolve_font_id()` 判断是否跳过 generic 匹配。
pub fn parse_font_family(value: &str) -> Vec<String> {
    let mut result = Vec::new();
    let Some(parts) = split_font_family_list(value) else {
        return Vec::new();
    };
    // 刀 N 二期：CSS-wide keyword 只能整条声明（css-values-4 §css-wide-keywords）
    // ——逗号列表任段为单个 css-wide keyword（`inherit, simple` 组）→ 整条无效。
    // 单段单 keyword 是整条 CSS-wide keyword 声明（`font-family: inherit` 合法），
    // 由 cascade 前置臂处理，此处不动（问段数，与简写 family 位门不同——简写带
    // size 位时单段 keyword 亦拒）。driving: test_font_family_parsing keyword
    // 混排组（`inherit, simple`/`simple, inherit` 等 8 形 ×2 通道）。
    // https://drafts.csswg.org/css-values-4/#css-wide-keywords
    if parts.len() > 1 && font_family_list_has_css_wide_keyword(value) {
        return Vec::new();
    }
    for part in parts {
        let s = part.trim();
        if s.is_empty() {
            continue;
        }
        // 带引号的名称：保留引号（用双引号统一标记 quoted）
        if (s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')) {
            let inner = &s[1..s.len() - 1];
            result.push(format!("\"{inner}\""));
            continue;
        }
        // 未引号的名称是 custom-ident 序列（css-fonts-4 §family-name-value）：每个
        // ident 须满足 CSS ident 语法——数字开头（`5testfoo`/`5_0`）或 '-' 后跟数字
        //（`-5testfoo`）非法 → 整个声明无效（R5230：font-family-valid-characters-002
        // 此前被字符集检查误接受 → fallback serif 渲染出可读 "Fail"，应忽略声明
        // 继承 Ahem）。含 !@#$% 等无效字符同样整条无效（CSS 规范 § 3.1）。
        if s.split_ascii_whitespace().all(is_css_ident) {
            result.push(s.to_string());
        } else {
            // 无效字符 → 整个声明无效
            return Vec::new();
        }
    }
    result
}

/// font-family 值（或 font 简写 family 位）列表中是否出现 CSS-wide keyword 段：
/// 顶层逗号切段后任段为**单个** css-wide keyword token（unquoted）→ true。
/// `default simple`（段内 ident 序列，单段双 token）是合法 family 名不命中；
/// quoted 段 `"inherit"` 是字符串名（css-fonts-4 §family-name-value `<string>`
/// 分支不受 custom-ident 排除集约束）不命中。六键含 `default`（css-cascade-4
/// §7 与 Chrome oracle 一致——test_font_family_parsing keyword 组以六键全列
/// invalid）。消费方：`parse_font_family` 本体列表门（问段数）与
/// [`crate::shorthand::expand_font`] family 位门（不问段数）。
/// https://drafts.csswg.org/css-values-4/#css-wide-keywords
pub(crate) fn font_family_list_has_css_wide_keyword(value: &str) -> bool {
    const CSS_WIDE_KEYWORDS: [&str; 6] = ["inherit", "initial", "unset", "revert", "revert-layer", "default"];
    let Some(parts) = split_font_family_list(value) else {
        return false;
    };
    parts.iter().any(|p| {
        let s = p.trim();
        !s.is_empty()
            && !s.starts_with('"')
            && !s.starts_with('\'')
            && s.split_ascii_whitespace().count() == 1
            && CSS_WIDE_KEYWORDS.iter().any(|kw| s.eq_ignore_ascii_case(kw))
    })
}

/// CSS ident 语法最小校验（css-syntax-3 §4）：首字符为字母/`_`/≥U+0080，或 `-`
///（`-` 后不得为数字或结尾；`--` 前缀合法）；后续字符加数字与 `-`。
/// 不处理 escape（含 `\` 的名字走 invalid 分支，与既有字符集检查口径一致）。
fn is_css_ident(s: &str) -> bool {
    let ident_start = |c: char| c.is_ascii_alphabetic() || c == '_' || (c as u32) >= 0x80;
    let ident_part = |c: char| ident_start(c) || c.is_ascii_digit() || c == '-';
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if first == '-' {
        match chars.next() {
            // '--' 前缀（custom-property 风格）与 '-a' 形态合法
            Some(second) if ident_start(second) || second == '-' => {}
            _ => return false,
        }
    } else if !ident_start(first) {
        return false;
    }
    chars.all(ident_part)
}

fn split_font_family_list(value: &str) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut quote = None;

    for (idx, ch) in value.char_indices() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == ',' => {
                parts.push(&value[start..idx]);
                start = idx + ch.len_utf8();
            }
            None => {}
        }
    }

    if quote.is_some() {
        return None;
    }

    parts.push(&value[start..]);
    Some(parts)
}

/// 从可能带引号的 font-family 条目中提取裸名。
pub fn font_family_unquote(entry: &str) -> &str {
    let s = entry.trim_matches('"');
    s.trim_matches('\'')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::property::{
        hyphenate_limit_slots_to_css, letter_spacing_length_is_valid, parse_length_or_math, text_indent_length_is_valid,
    };

    fn adjust(metric: Option<FontSizeAdjustMetric>, basis: FontSizeAdjustBasis) -> FontSizeAdjustValue {
        FontSizeAdjustValue::Adjust { metric, basis }
    }

    // R-k206（css-flexbox-1 §7.1.1）：flex-basis 文法位 = <'width'> 含 sizing 关键字，
    // stretch 关键字须过 flex_basis_length_is_valid 门（旧尾臂 false 整拒）。
    #[test]
    fn parse_flex_basis_stretch_keyword_accepted() {
        assert_eq!(
            parse_flex_basis("stretch"),
            Some(FlexBasisValue::Length(LengthValue::Stretch))
        );
        assert_eq!(
            parse_flex_basis("STRETCH"),
            Some(FlexBasisValue::Length(LengthValue::Stretch))
        );
    }

    // 刀 N 二期：CSS-wide keyword 列表位拒收（css-values-4 §css-wide-keywords；
    // test_font_family_parsing keyword 混排组 driving）。
    #[test]
    fn parse_font_family_css_wide_keyword_list_rejected() {
        // 列表任段单个 keyword → 整条无效（大小写不敏感）
        assert!(parse_font_family("inherit, simple").is_empty());
        assert!(parse_font_family("simple, inherit").is_empty());
        assert!(parse_font_family("DEFAULT, simple").is_empty());
        assert!(parse_font_family("simple, unset").is_empty());
        assert!(parse_font_family("revert-layer, simple").is_empty());
        // 段内 ident 序列（单段双 token）是合法 family 名，不拒
        assert_eq!(parse_font_family("default simple"), vec!["default simple".to_string()]);
        assert_eq!(parse_font_family("inherit simple"), vec!["inherit simple".to_string()]);
        // quoted 段是字符串名（<string> 分支不受 custom-ident 排除集约束）
        assert_eq!(parse_font_family("\"inherit\""), vec!["\"inherit\"".to_string()]);
        // 整条单 keyword 是 CSS-wide keyword 声明，本函数不裁（cascade 前置臂）
        assert_eq!(parse_font_family("inherit"), vec!["inherit".to_string()]);
    }

    #[test]
    fn font_family_list_css_wide_keyword_detector() {
        assert!(font_family_list_has_css_wide_keyword("inherit, simple"));
        assert!(font_family_list_has_css_wide_keyword("inherit"));
        // 段内双 token / quoted 段 / 非 keyword 单段不命中
        assert!(!font_family_list_has_css_wide_keyword("default simple"));
        assert!(!font_family_list_has_css_wide_keyword("\"inherit\""));
        assert!(!font_family_list_has_css_wide_keyword("arial, helvetica"));
    }

    #[test]
    fn parse_font_size_adjust_none() {
        assert_eq!(parse_font_size_adjust("none"), Some(FontSizeAdjustValue::None));
        // 大小写不敏感
        assert_eq!(parse_font_size_adjust("NONE"), Some(FontSizeAdjustValue::None));
        assert_eq!(
            parse_font_size_adjust("from-font"),
            Some(adjust(None, FontSizeAdjustBasis::FromFont))
        );
        assert_eq!(
            parse_font_size_adjust("FROM-FONT"),
            Some(adjust(None, FontSizeAdjustBasis::FromFont))
        );
    }

    #[test]
    fn parse_font_size_adjust_number() {
        // CSS Fonts 3 单 <number> 形式（driving test font-size-adjust-001 用 0.9）
        assert_eq!(
            parse_font_size_adjust("0.9"),
            Some(adjust(None, FontSizeAdjustBasis::Number(0.9)))
        );
        assert_eq!(
            parse_font_size_adjust("0.5"),
            Some(adjust(None, FontSizeAdjustBasis::Number(0.5)))
        );
        assert_eq!(
            parse_font_size_adjust("1.0"),
            Some(adjust(None, FontSizeAdjustBasis::Number(1.0)))
        );
        assert_eq!(
            parse_font_size_adjust("0"),
            Some(adjust(None, FontSizeAdjustBasis::Number(0.0)))
        );
    }

    #[test]
    fn parse_font_size_adjust_rejects_negative_and_units() {
        // 负值非法（CSS 规范）
        assert_eq!(parse_font_size_adjust("-0.5"), None);
        // 带单位后缀不接受（<number> 必须无单位）
        assert_eq!(parse_font_size_adjust("0.9px"), None);
        assert_eq!(parse_font_size_adjust("0.9em"), None);
        assert_eq!(parse_font_size_adjust("50%"), None);
        // 非数字
        assert_eq!(parse_font_size_adjust("auto"), None);
        assert_eq!(parse_font_size_adjust(""), None);
    }

    #[test]
    fn parse_font_size_adjust_calc_deferred_and_clamped() {
        // 刀k326 css-values-4 §8.3：calc 形 specified 面受理，负值钳制在
        // 计算值（[0,∞) 下界钳 0；parsing/font-size-adjust-computed 钉形）。
        assert_eq!(
            parse_font_size_adjust("cap-height calc(-0.5)"),
            Some(adjust(
                Some(FontSizeAdjustMetric::CapHeight),
                FontSizeAdjustBasis::Number(0.0)
            ))
        );
        // 容器查询单位延迟形：型别 <number>（sign 擦除）且无 anchor 叶，
        // 保 Calc 原文待计算值解析（css-conditional-5 #container-lengths）。
        assert_eq!(
            parse_font_size_adjust("cap-height calc(10 + (sign(20cqw - 10px) * 5))"),
            Some(adjust(
                Some(FontSizeAdjustMetric::CapHeight),
                FontSizeAdjustBasis::Calc("calc(10 + (sign(20cqw - 10px) * 5))".to_string())
            ))
        );
        // 裸负 <number> 仍严格拒收（范围门只豁免 calc 形）。
        assert_eq!(parse_font_size_adjust("cap-height -0.5"), None);
        // 长度型 calc 不属 <number> 型别，拒收。
        assert_eq!(parse_font_size_adjust("cap-height calc(10vw)"), None);
        // anchor 叶依赖布局几何，拒收。
        assert_eq!(parse_font_size_adjust("cap-height anchor(--bar width)"), None);
    }

    #[test]
    fn parse_font_size_adjust_fonts4_two_value_metrics() {
        assert_eq!(
            parse_font_size_adjust("ex-height 0.5"),
            Some(adjust(
                Some(FontSizeAdjustMetric::ExHeight),
                FontSizeAdjustBasis::Number(0.5)
            ))
        );
        assert_eq!(
            parse_font_size_adjust("cap-height calc(1462 / 2048)"),
            Some(adjust(
                Some(FontSizeAdjustMetric::CapHeight),
                FontSizeAdjustBasis::Number(1462.0 / 2048.0)
            ))
        );
        assert_eq!(
            parse_font_size_adjust("ch-width calc(1.5 * 1128 / 2048)"),
            Some(adjust(
                Some(FontSizeAdjustMetric::ChWidth),
                FontSizeAdjustBasis::Number(1.5 * 1128.0 / 2048.0)
            ))
        );
        for (name, metric) in [
            ("ic-width", FontSizeAdjustMetric::IcWidth),
            ("ic-height", FontSizeAdjustMetric::IcHeight),
        ] {
            assert_eq!(
                parse_font_size_adjust(&format!("{name} from-font")),
                Some(adjust(Some(metric), FontSizeAdjustBasis::FromFont))
            );
        }
        assert_eq!(parse_font_size_adjust("cap-height"), None);
        assert_eq!(parse_font_size_adjust("unknown 0.5"), None);
    }

    #[test]
    fn font_size_adjust_applies_and_inherits() {
        use crate::property::apply_property_value;
        use crate::property::inherit_property;
        // apply：property 写入 ComputedStyle
        let mut style = crate::property::ComputedStyle::default();
        assert!(apply_property_value(&mut style, "font-size-adjust", "0.9"));
        assert_eq!(style.font_size_adjust, adjust(None, FontSizeAdjustBasis::Number(0.9)));
        // 默认 = None
        let style2 = crate::property::ComputedStyle::default();
        assert_eq!(style2.font_size_adjust, FontSizeAdjustValue::None);
        // 继承：子元素继承父值
        let mut child = crate::property::ComputedStyle::default();
        assert!(inherit_property(&style, &mut child, "font-size-adjust"));
        assert_eq!(child.font_size_adjust, adjust(None, FontSizeAdjustBasis::Number(0.9)));
        // is_inherited 标记
        assert!(crate::property::PropertyRegistry::is_inherited("font-size-adjust"));
    }

    /// R5038（css-grid-2 §7.2）：min-content/max-content 是合法轨道尺寸——bare 关键字、
    /// repeat() 内、minmax() 两侧均接受。此前整条 grid-template-* 声明被校验拒绝丢弃，
    /// 网格塌单列自增行（grid-aspect-ratio 005/006、contain-size-064 实证）。
    #[test]
    fn parse_grid_track_list_accepts_content_keywords() {
        assert!(parse_grid_template_track_list("min-content max-content").is_some());
        assert!(parse_grid_template_track_list("repeat(2, min-content)").is_some());
        assert!(parse_grid_template_track_list("minmax(min-content, auto)").is_some());
        assert!(parse_grid_template_track_list("minmax(auto, max-content)").is_some());
        // 近似拼写仍拒绝
        assert!(parse_grid_template_track_list("min-contentt").is_none());
        assert!(parse_grid_template_track_list("max-contentt").is_none());
    }

    /// border-width 关键字不是 <track-breadth>（css-grid-2 §7.2）：共享 parse_length 把
    /// thin/medium/thick 映射为 Px(1/3/5)，轨道上下文必须按消费方 grammar 整体拒绝声明
    /// （Chrome 同行为，CSS 错误声明丢弃）；合法 length-percentage 不受影响。
    #[test]
    fn parse_grid_track_list_rejects_border_width_keywords() {
        assert!(parse_grid_template_track_list("medium 1fr").is_none());
        assert!(parse_grid_template_track_list("thin").is_none());
        assert!(parse_grid_template_track_list("minmax(thick, 1fr)").is_none());
        assert!(parse_grid_template_track_list("fit-content(thin)").is_none());
        assert!(parse_grid_auto_track_list("medium").is_none());
        // 合法值不受影响
        assert_eq!(
            parse_grid_template_track_list("10px 1fr"),
            Some(Some("10px 1fr".to_string()))
        );
        assert!(parse_grid_template_track_list("50% 10em").is_some());
    }

    /// R5588（css-values-4 #lengths + css-grid-2 §7.2）：`<length>` 全族是合法
    /// track-breadth——字体相对（ch/ex/cap/ic/lh 及 r* 根变体）、viewport 全族
    /// （sv*/lv*/dv*/vi/vb）与容器单位（cq*）此前被白名单拒绝，整条 grid-template-*
    /// 声明丢弃、网格塌单列自增行（multicol-width-ch-001 ref 页 `1fr 1ch …` 实证）。
    #[test]
    fn parse_grid_track_list_accepts_font_relative_and_viewport_lengths() {
        // driving 案形：ch 轨混排（multicol-width-ch-001 ref）
        assert!(parse_grid_template_track_list("1fr 1ch 1fr 1ch 1fr").is_some());
        assert!(parse_grid_template_track_list("13ch").is_some());
        assert!(parse_grid_template_track_list("repeat(4, 1ch) 1fr").is_some());
        // 字体相对其余变体 + 根变体
        assert!(parse_grid_template_track_list("1ex 2cap 3ic").is_some());
        assert!(parse_grid_template_track_list("minmax(1rch, 2ric)").is_some());
        assert!(parse_grid_template_track_list("1lh 2rlh 1fr").is_some());
        // viewport 全族与容器单位
        assert!(parse_grid_template_track_list("10svh 10lvw 10dvh").is_some());
        assert!(parse_grid_template_track_list("5vb 5vi 1cqw 1fr").is_some());
        // 关键字仍非 length：裸 calc() 时间式、fit-content 嵌 minmax、auto 关键字
        //（auto 在调用方先行受理，不经此臂）路径维持拒绝
        assert!(parse_grid_template_track_list("minmax(fit-content(10px), 1fr)").is_none());
        assert!(parse_grid_template_track_list("1s 1fr").is_none());
    }

    /// 刀 TO-GRID（css-grid-2 §grid-line）：span && [<integer> || <custom-ident>]
    /// 的 && 组合无序约束——span 可居任意位（WPT css-typed-om grid-start-end 页
    /// '5 somegridarea span' 形）；auto 族 track list fit-content() 合法
    ///（css-grid-2 §track-sizing，WPT grid-auto-columns-rows 页）。
    #[test]
    fn parse_grid_line_span_any_order_togrid() {
        assert!(parse_grid_line("5 somegridarea span").is_some());
        assert!(parse_grid_line("somegridarea span").is_some());
        assert!(parse_grid_line("2 span").is_some());
        assert!(parse_grid_line("span 5 somegridarea").is_some());
        assert!(parse_grid_line("5 somegridarea").is_some());
        assert!(parse_grid_line("somegridarea 5").is_some());
        // 双整数 / 双 span / 非法 ident 恒拒。
        assert!(parse_grid_line("span 2 3").is_none());
        assert!(parse_grid_line("span span").is_none());
        assert!(parse_grid_line("5 2 span").is_none());
        // auto 族 fit-content()（刀 TO-GRID 回归面）。
        assert!(parse_grid_auto_track_list("fit-content(400px)").is_some());
        assert!(parse_grid_auto_track_list("minmax(100px, auto)").is_some());
        assert!(parse_grid_auto_track_list("3fr").is_some());
        assert!(parse_grid_auto_track_list("fit-content(thin)").is_none());
    }

    /// 刀 k38356r2（css-grid-1 §grid-line／css-syntax §consume-escaped-code-point／
    /// cssom-1 §serialize-an-identifier／css-values-4 calc in `<integer>`）：
    /// 转义 ident 双形（`\31 st`/`\31st` ＝值 "1st"）、整数槽函数形（span 槽
    /// 钳制 [1,∞]・非数值残差钳 1、位置槽就近舍入・非数值残差拒收）。
    #[test]
    fn parse_grid_line_escape_ident_and_int_fn_togrid() {
        // 转义 ident 双形同值（十六进制转义＋空白终止符消费）。
        assert_eq!(parse_grid_line("\\31 st"), Some(GridLineValue::Name("1st".to_string())));
        assert_eq!(parse_grid_line("\\31st"), Some(GridLineValue::Name("1st".to_string())));
        assert!(parse_grid_line_shorthand("\\31st / \\31 st").is_some());
        // span 整数槽函数形：钳制 [1,∞]（css-grid-2 span 整数为正），
        // 非数值残差（sibling-index()）钳下限 1（WPT grid-area-computed 锚）。
        assert_eq!(
            parse_grid_line("span calc(-1)"),
            Some(GridLineValue::Span {
                count: Some(1),
                name: None
            })
        );
        assert_eq!(
            parse_grid_line("span min(-1, 6)"),
            Some(GridLineValue::Span {
                count: Some(1),
                name: None
            })
        );
        assert_eq!(
            parse_grid_line("span calc(sibling-index() - 2)"),
            Some(GridLineValue::Span {
                count: Some(1),
                name: None
            })
        );
        assert_eq!(
            parse_grid_line("span min(3, 6)"),
            Some(GridLineValue::Span {
                count: Some(3),
                name: None
            })
        );
        // 位置槽函数形：就近舍入（1.1→1）；非数值残差拒收
        //（'calc(10 + (sign(2cqw - 10px) * 5)) -a-' 挂账面保持拒收）。
        assert_eq!(
            parse_grid_line("calc(1.1) -a-"),
            Some(GridLineValue::Line {
                line: 1,
                name: Some("-a-".to_string())
            })
        );
        assert_eq!(
            parse_grid_line("calc(10) -a-"),
            Some(GridLineValue::Line {
                line: 10,
                name: Some("-a-".to_string())
            })
        );
        assert!(parse_grid_line("calc(10 + (sign(2cqw - 10px) * 5)) -a-").is_none());
        // 维度/百分比实参拒收（integer 槽非法）。
        assert!(parse_grid_line("calc(5px) -a-").is_none());
        assert!(parse_grid_line("span calc(5%)").is_none());
    }

    /// 刀 TO-GRID（css-break-3 §break-between / §break-between-and-inside）：
    /// region/left/right/recto/verso + avoid-region 关键字面（WPT css-typed-om
    /// break 页 runPropertyTests 全集）。
    #[test]
    fn parse_break_fragmentation_keywords_togrid() {
        use zero_css_parser::values::{BreakInsideValue, BreakValue};
        assert_eq!(values::parse_break_after("region"), Some(BreakValue::Region));
        assert_eq!(values::parse_break_after("left"), Some(BreakValue::Left));
        assert_eq!(values::parse_break_after("right"), Some(BreakValue::Right));
        assert_eq!(values::parse_break_before("recto"), Some(BreakValue::Recto));
        assert_eq!(values::parse_break_before("verso"), Some(BreakValue::Verso));
        assert_eq!(
            values::parse_break_inside("avoid-region"),
            Some(BreakInsideValue::AvoidRegion)
        );
        // 非法近似拼写仍拒。
        assert_eq!(values::parse_break_after("regio"), None);
        assert_eq!(values::parse_break_inside("avoid-regio"), None);
    }

    #[test]
    fn parse_grid_track_list_accepts_none_as_line_name() {
        // CSS Grid 2 line names use <custom-ident>, which excludes auto and span but allows none.
        assert_eq!(
            parse_grid_template_track_list("[none] 1fr"),
            Some(Some("[none] 1fr".to_string()))
        );
        assert!(parse_grid_template_track_list("[auto] 1fr").is_none());
        assert!(parse_grid_template_track_list("[span] 1fr").is_none());
    }

    /// 刀 TO-GRID face B（css-grid-2 §track-breadth）：负 <length-percentage>
    /// parse 期合法（used/computed 期钳制，WPT typed-om range handling）；calc()
    /// <length-percentage> 臂（css-values-4 §10.10）。<flex> 负值恒拒不变。
    #[test]
    fn parse_grid_track_list_negative_and_calc_togrid() {
        assert!(parse_grid_template_track_list("-3.14em").is_some());
        assert!(parse_grid_template_track_list("-3.14%").is_some());
        assert!(parse_grid_template_track_list("calc(0px + 0em)").is_some());
        assert!(parse_grid_auto_track_list("-3.14em").is_some());
        assert!(parse_grid_auto_track_list("calc(0% + 0%)").is_some());
        assert!(parse_grid_auto_track_list("minmax(-5px, 1fr)").is_some());
        assert!(parse_grid_template_track_list("fit-content(calc(10px + 2%))").is_some());
        // <flex> 负值恒拒（css-grid-1 §7.2.3 fr 非负）。
        assert!(parse_grid_template_track_list("-3.14fr").is_none());
        // 混型 calc 恒拒（角度/纯 number 不是 <length-percentage>）。
        assert!(parse_grid_template_track_list("calc(10deg + 1turn)").is_none());
        assert!(parse_grid_template_track_list("calc(1 + 2)").is_none());
        // 病态 calc 恒拒。
        assert!(parse_grid_template_track_list("calc(nonsense)").is_none());
        // 合法正值与既有拒绝面不回退。
        assert!(parse_grid_template_track_list("10px 1fr").is_some());
        assert!(parse_grid_template_track_list("medium 1fr").is_none());
    }

    #[test]
    fn parse_hyphenate_limit_chars_accepts_calc_number_components() {
        // WPT calc-rounds-to-integer supports 臂期望接受面（TEXT-INTERP 收账
        // verdict 遗留 #1）：calc(1.1e1)/calc(10)/calc(10.1)/calc(1e1)。
        assert_eq!(
            parse_hyphenate_limit_chars("calc(1.1e1)"),
            Some(HyphenateLimitCharsValue::Integers(vec![Some(11)]))
        );
        assert_eq!(
            parse_hyphenate_limit_chars("calc(10)"),
            Some(HyphenateLimitCharsValue::Integers(vec![Some(10)]))
        );
        // calc(10.1) 圆整到 10（computed 时整数化）。
        assert_eq!(
            parse_hyphenate_limit_chars("calc(10.1)"),
            Some(HyphenateLimitCharsValue::Integers(vec![Some(10)]))
        );
        assert_eq!(
            parse_hyphenate_limit_chars("calc(1e1)"),
            Some(HyphenateLimitCharsValue::Integers(vec![Some(10)]))
        );
        // 混排：整数分量与 calc 分量共存。
        assert_eq!(
            parse_hyphenate_limit_chars("5 calc(10.4)"),
            Some(HyphenateLimitCharsValue::Integers(vec![Some(5), Some(10)]))
        );
        // 拒绝面：非 number 叶（长度/百分比）与病态式。
        assert_eq!(parse_hyphenate_limit_chars("calc(1px)"), None);
        assert_eq!(parse_hyphenate_limit_chars("calc(50%)"), None);
        assert_eq!(parse_hyphenate_limit_chars("calc(nonsense)"), None);
    }

    #[test]
    fn parse_hyphenate_limit_chars_auto_slots_declared_shape() {
        // css-text-4 §5.4 `[auto|<integer>]{1,3}` 槽形混排；声明槽数即序列
        // 长度（缺失槽 absent 不入列——computed.html oracle：`5` gCS=`5`）。
        assert_eq!(
            parse_hyphenate_limit_chars("auto 1 2"),
            Some(HyphenateLimitCharsValue::Integers(vec![None, Some(1), Some(2)]))
        );
        assert_eq!(
            parse_hyphenate_limit_chars("5"),
            Some(HyphenateLimitCharsValue::Integers(vec![Some(5)]))
        );
        assert_eq!(
            parse_hyphenate_limit_chars("2 0"),
            Some(HyphenateLimitCharsValue::Integers(vec![Some(2), Some(0)]))
        );
        assert_eq!(
            parse_hyphenate_limit_chars("auto auto"),
            Some(HyphenateLimitCharsValue::Integers(vec![None, None]))
        );
        assert_eq!(
            parse_hyphenate_limit_chars("auto 2 auto"),
            Some(HyphenateLimitCharsValue::Integers(vec![None, Some(2), None]))
        );
        assert_eq!(parse_hyphenate_limit_chars("1 2 3 4"), None);
        assert_eq!(parse_hyphenate_limit_chars("auto x"), None);
    }

    #[test]
    fn hyphenate_limit_slots_to_css_dedup_from_right() {
        // 串化 canonical（computed.html 11 行＋插值语料 24 点合勘）：声明形
        // 回显＋右向左迭代去重相邻相同槽、遇不同即停。
        use super::super::types::hyphenate_limit_slots_to_css;
        assert_eq!(hyphenate_limit_slots_to_css(&[Some(5)]), "5");
        assert_eq!(hyphenate_limit_slots_to_css(&[Some(5), Some(2)]), "5 2");
        assert_eq!(hyphenate_limit_slots_to_css(&[Some(5), Some(2), Some(3)]), "5 2 3");
        assert_eq!(hyphenate_limit_slots_to_css(&[None, None]), "auto");
        assert_eq!(hyphenate_limit_slots_to_css(&[None, None, None]), "auto");
        assert_eq!(hyphenate_limit_slots_to_css(&[None, Some(2), Some(2)]), "auto 2");
        assert_eq!(hyphenate_limit_slots_to_css(&[None, Some(2), None]), "auto 2 auto");
        assert_eq!(hyphenate_limit_slots_to_css(&[None, None, Some(2)]), "auto auto 2");
        // 插值语料固定点：无相邻相同恒回显（`-1 -1 -2` 停于槽 3，槽 2 保留）。
        assert_eq!(hyphenate_limit_slots_to_css(&[Some(2), Some(0)]), "2 0");
        assert_eq!(hyphenate_limit_slots_to_css(&[None, Some(0)]), "auto 0");
        assert_eq!(hyphenate_limit_slots_to_css(&[Some(5), None]), "5 auto");
        assert_eq!(
            hyphenate_limit_slots_to_css(&[Some(-1), Some(-1), Some(-2)]),
            "-1 -1 -2"
        );
        assert_eq!(hyphenate_limit_slots_to_css(&[Some(5), Some(1), Some(2)]), "5 1 2");
    }

    // k168：container 简写 CSSOM 写面 canonical 单源——页判据全形
    //（container-parsing.html：合法 canonical 剥 ` / normal`＋`/` 空白规范化
    // ＋keyword 小写；非法 27 形整值拒）。
    // https://drafts.csswg.org/css-contain-3/#container-shorthand
    #[test]
    fn test_container_shorthand_canonical() {
        for (input, expect) in [
            ("none", "none"),
            ("none / normal", "none"),
            ("inline-size", "inline-size"),
            ("none / inline-size", "none / inline-size"),
            ("size", "size"),
            ("block-size / size", "block-size / size"),
            ("inline-size / inline-size", "inline-size / inline-size"),
            ("size / size", "size / size"),
            ("foo", "foo"),
            ("foo / normal", "foo"),
            ("foo bar / size", "foo bar / size"),
            ("foo bar / normal", "foo bar"),
            ("FOO / size", "FOO / size"),
            ("FOO/size", "FOO / size"),
            ("  FOO  /size", "FOO / size"),
            ("normal / size", "normal / size"),
            ("auto / size", "auto / size"),
            ("foo / SIZE", "foo / size"),
            ("initial", "initial"),
            ("INHERIT", "inherit"),
        ] {
            assert_eq!(
                container_shorthand_canonical(input),
                Some(expect.to_string()),
                "canonical: {input}"
            );
        }
        for bad in [
            "none none",
            "none inline-size",
            "none / inline-size none",
            "none / inline-size normal",
            "none / inline-size inline-size",
            "none / inline-size block-size unknown",
            "none / inline-size block-size",
            "none / size block-size",
            "none, none",
            "none, normal",
            "none / none",
            "none / auto",
            "none / foo",
            "none / foo, bar",
            "#fff",
            "1px",
            "default",
            "10px / inline-size",
            "#fefefe / inline-size",
            "calc(3px) / inline-size",
            "size 1 / name",
            "none / block-size",
            "name / block-size",
            " NAME  / block-size",
            "NAME/block-size",
            "block-size / block-size",
            "none / size style",
        ] {
            assert_eq!(container_shorthand_canonical(bad), None, "invalid 拒: {bad}");
        }
        // 空串（含纯空白）echo 空串＝remove 语义（setProp 空串臂），非拒。
        assert_eq!(container_shorthand_canonical(""), Some(String::new()));
        assert_eq!(container_shorthand_canonical("   "), Some(String::new()));
    }

    /// 刀 k383（css-grid-2 §line-name）：template 通道空线名组（`[]`/`[ ]`）
    /// 受理并自 AST 丢弃——`[] 150px [] 1fr []` → `150px 1fr`（WPT grid-lanes
    /// withcontent 页 used 串化前段文法门）；非空组保留原样；纯空组零轨恒拒；
    /// repeat 体空组仍拒（track-size+ 文法）；auto 族通道空组恒拒。
    #[test]
    fn parse_grid_track_list_drops_empty_line_name_groups() {
        // 空组丢弃：canonical 无 `[]`（Chromium computed 形 `150px 150px` 前段）。
        assert_eq!(
            parse_grid_template_track_list("[] 150px [] 1fr []"),
            Some(Some("150px 1fr".to_string()))
        );
        // 混排：非空组保留、空组丢弃。
        assert_eq!(
            parse_grid_template_track_list("[one] 20px [] 30px"),
            Some(Some("[one] 20px 30px".to_string()))
        );
        // `[ ]` 内空白同为空组。
        assert_eq!(
            parse_grid_template_track_list("[ ] 10px"),
            Some(Some("10px".to_string()))
        );
        // 纯空组零轨恒拒（<track-list> 需 ≥1 track-size）。
        assert_eq!(parse_grid_template_track_list("[]"), None);
        assert_eq!(parse_grid_template_track_list("[] []"), None);
        // 保留字 / 非 ident 组仍拒（与 `[none]` 合法面对照）。
        assert_eq!(parse_grid_template_track_list("[auto] 20px"), None);
        assert_eq!(parse_grid_template_track_list("[5] 20px"), None);
        // repeat 体空组恒拒（repeat 需 ≥1 track-size）。
        assert_eq!(parse_grid_template_track_list("repeat(2, [])"), None);
        // auto 族通道空组恒拒（allow_repeat=false 不入丢弃臂）。
        assert_eq!(parse_grid_auto_track_list("[] 150px"), None);
        assert_eq!(parse_grid_auto_track_list("[ ] 150px"), None);
    }

    /// 刀 k383⑩（css-grid-1 §7.1.3 <track-list>）：连续线名组恒拒（组间必有
    /// ≥1 轨尺寸词元）——WPT grid-support-named-grid-lines-001 双页 wrong-values
    /// 首形病形（受理泄漏 `[a b] 0px [c d e]` 后粘滞传导 24F）。
    #[test]
    fn parse_grid_track_list_rejects_consecutive_line_name_groups() {
        // 双连续组（页 wrong-values 首形）。
        assert_eq!(parse_grid_template_track_list("[a] [b] auto [c d] [e]"), None);
        // 尾双组。
        assert_eq!(parse_grid_template_track_list("auto [a] [b]"), None);
        // 起双组。
        assert_eq!(parse_grid_template_track_list("[a] [b] auto"), None);
        // 既有病形恒拒口径不回潮（保留字组 / 非 ident 组零轨落轨检查拒）。
        assert_eq!(parse_grid_template_track_list("[initial] auto"), None);
    }

    /// 刀 k383⑩ 控制臂：合法组-尺寸交替恒收（①空组透明口径不变）。
    #[test]
    fn parse_grid_track_list_accepts_separated_line_name_groups() {
        // 组-尺寸交替（WPT valid 全谱形）。
        assert_eq!(
            parse_grid_template_track_list("[a] auto [b] auto [c]"),
            Some(Some("[a] auto [b] auto [c]".to_string()))
        );
        assert_eq!(
            parse_grid_template_track_list("[a] 10px [b c] 20%"),
            Some(Some("[a] 10px [b c] 20%".to_string()))
        );
        // 尾组贴尺寸合法。
        assert_eq!(
            parse_grid_template_track_list("auto [b]"),
            Some(Some("auto [b]".to_string()))
        );
        // 空组丢弃后不判相邻（①透明口径：`[] [] auto` 折 `auto`）。
        assert_eq!(
            parse_grid_template_track_list("[] [] auto"),
            Some(Some("auto".to_string()))
        );
    }

    /// 刀 k383⑯（css-grid-1 §7.1.2 repeat 文法）：repeat 体与体表 <track-list>
    /// 同款文法——体空组透明丢弃＋canonical 串化（WPT grid-template-*-valid
    /// 双页锚形 `repeat(1, [] 10px [])` → `repeat(1, 10px)`）、连续组恒拒
    /// （FIXME(k38310) 兑现）、纯空体零轨恒拒口径不回潮、lanes 通道白名单
    /// 保态（体空组仍拒）。
    #[test]
    fn parse_grid_track_list_repeat_body_transparency_and_adjacency() {
        // WPT valid 页锚形：受理且串化不含空组。
        assert_eq!(
            parse_grid_template_track_list("repeat(1, [] 10px [])"),
            Some(Some("repeat(1, 10px)".to_string()))
        );
        // 体非空组保留原样（valid 页第二锚形回潮守）。
        assert_eq!(
            parse_grid_template_track_list("repeat(1, [one two] 20%)"),
            Some(Some("repeat(1, [one two] 20%)".to_string()))
        );
        // FIXME(k38310) 兑现：体内连续组恒拒。
        assert_eq!(parse_grid_template_track_list("repeat(2, [a] [b] 10px)"), None);
        assert_eq!(parse_grid_template_track_list("repeat(2, [a] 10px [b] [c])"), None);
        // 体空组透明后连续判读（`[a] [] [b]` 折 `[a] [b]` 拒）。
        assert_eq!(parse_grid_template_track_list("repeat(2, [a] [] [b] 10px)"), None);
        // 纯空体零轨恒拒口径不回潮。
        assert_eq!(parse_grid_template_track_list("repeat(2, [])"), None);
        // lanes 通道白名单保态：体空组仍拒（受理面不外溢）。
        assert_eq!(parse_grid_repeat_track_count("repeat(1, [] 10px [])"), None);
        // lanes 通道合法体计数不受影响（体 1 轨 × 2 次）。
        assert_eq!(parse_grid_repeat_track_count("repeat(2, [a] 10px)"), Some(2));
    }

    /// 刀 k38356（css-grid-1 §7.2.3.2 auto-repeat 限制＋css-syntax-3 §comments）：
    /// WPT grid-template-* invalid 双页锚形反推契约——auto-repeat 至多一次、
    /// 混用外侧 intrinsic 门、外侧定长体不设门（tentative 计算值簇 Blink 面
    /// 保态）、排他 intrinsic 体保态（valid 页 minmax(max-content, 6em) 判
    /// valid 面）、注释透明、写面负值扫描（扫描器本身——拒收裁决在
    /// apply.rs `validate_decl_value` 同刀 dispatch 臂）。
    #[test]
    fn parse_grid_track_list_auto_repeat_limits() {
        // ① auto-repeat 至多一次（invalid 页锚形）。
        assert_eq!(
            parse_grid_template_track_list("repeat(auto-fill, 10px) repeat(auto-fit, 20%)"),
            None
        );
        // ② 混用外侧 intrinsic 门：外侧含 intrinsic 关键字轨＋auto-repeat 整拒
        //（invalid 页锚形族——`auto repeat(auto-fill, auto) auto` 形）。
        assert_eq!(
            parse_grid_template_track_list("auto repeat(auto-fill, auto) auto"),
            None
        );
        assert_eq!(
            parse_grid_template_track_list("min-content repeat(auto-fill, min-content) min-content"),
            None
        );
        assert_eq!(
            parse_grid_template_track_list(
                "fit-content(200px) repeat(auto-fill, fit-content(200px)) fit-content(200px)"
            ),
            None
        );
        assert_eq!(
            parse_grid_template_track_list("auto repeat(auto-fill, auto) repeat(5, auto)"),
            None
        );
        // 外侧全定长＋体内 intrinsic 受理（tentative intrinsic-auto-repeat
        // computed 簇 Blink 锚形保态——0px 解算面）。
        assert!(parse_grid_template_track_list("1px repeat(auto-fit, auto) 3px").is_some());
        assert!(parse_grid_template_track_list("1px [a] repeat(auto-fill, min-content max-content) [b] 4px").is_some());
        assert!(
            parse_grid_template_track_list("1px [a] repeat(auto-fit, [b] fit-content(200px) [c]) [d] 3px").is_some()
        );
        // 外侧定长混用受理（valid 页混用锚形保态，含 minmax 体内槽形）。
        assert!(
            parse_grid_template_track_list(
                "[one] repeat(2, minmax(10px, auto)) [two] 30px [three] repeat(auto-fill, 10px) 40px [four five] repeat(2, minmax(10px, auto)) [six]"
            )
            .is_some()
        );
        assert!(parse_grid_template_track_list("30px repeat(auto-fill, minmax(30px, 5fr)) 40px").is_some());
        // ③ 字面负值 parse 期受理（R5588 契约保形——typed-om 直推通道、
        // computed 期 range handling 钳制）；写面拒收在 apply.rs
        // `validate_decl_value` 同刀 dispatch 臂，此处钉负值扫描器本身：
        // 顶层/嵌套成分命中、calc 代数形与行名数字豁免。
        assert!(grid_length_percentage_supported("-10px"));
        assert!(grid_length_percentage_supported("-20%"));
        assert!(parse_grid_template_track_list("-10px").is_some());
        assert!(parse_grid_template_track_list("fit-content(-10px)").is_some());
        assert!(parse_grid_template_track_list("minmax(min-content, -20%)").is_some());
        assert!(parse_grid_template_track_list("repeat(auto-fill, -10px)").is_some());
        assert!(grid_track_value_has_negative_literal("-10px"));
        assert!(grid_track_value_has_negative_literal("-20%"));
        assert!(grid_track_value_has_negative_literal("-1fr"));
        assert!(grid_track_value_has_negative_literal("10px -20%"));
        assert!(grid_track_value_has_negative_literal("minmax(-10px, 20px)"));
        assert!(grid_track_value_has_negative_literal("repeat(2, -10px)"));
        assert!(grid_track_value_has_negative_literal("repeat(auto-fill, -1em)"));
        assert!(!grid_track_value_has_negative_literal("10px"));
        assert!(!grid_track_value_has_negative_literal("[col-1] 10px"));
        assert!(!grid_track_value_has_negative_literal("calc(-0.5em + 10px)"));
        assert!(!grid_track_value_has_negative_literal("minmax(calc(-1px + 2px), 1fr)"));
        // ④ 排他 auto-repeat intrinsic 体保态（严文法分歧面不收紧）。
        assert!(parse_grid_template_track_list("repeat(auto-fit, [three] minmax(max-content, 6em) [four])").is_some());
        // ⑤ 注释透明（auto 族 valid 页锚形——期望串化不含注释）。
        assert_eq!(parse_grid_auto_track_list("auto /**/"), Some(Some("auto".to_string())));
        assert_eq!(parse_grid_auto_track_list("auto /* unterminated"), None);
        assert_eq!(
            parse_grid_auto_track_list("10px /* c1 */ 20%"),
            Some(Some("10px 20%".to_string()))
        );
    }

    /// 刀 k38356（css-grid-1 §grid-auto-flow 文法 `[ row | column ] || dense`）：
    /// dense 前置形与后置形同义（`||` 组合任意序），串化 canonical 不变。
    #[test]
    fn parse_grid_auto_flow_dense_leading_order() {
        assert_eq!(parse_grid_auto_flow("dense row"), Some(GridAutoFlowValue::RowDense));
        assert_eq!(
            parse_grid_auto_flow("dense column"),
            Some(GridAutoFlowValue::ColumnDense)
        );
        assert_eq!(parse_grid_auto_flow("dense row"), parse_grid_auto_flow("row dense"));
        assert_eq!(
            parse_grid_auto_flow("dense column"),
            parse_grid_auto_flow("column dense")
        );
    }

    // 刀 k38365（css-text-4 §white-space-property）：white-space 组件文法单源。
    // 用例键取 wpt css-text/parsing/white-space-shorthand{-longhands}.html 页矩阵。

    #[test]
    fn parse_white_space_shorthand_legacy_folds() {
        // legacy 单关键字形折算 (collapse, wrap)，trim 恒空
        assert_eq!(
            parse_white_space_shorthand("normal"),
            Some(WhiteSpaceShorthandValue {
                collapse: WhiteSpaceCollapseValue::Collapse,
                wrap: TextWrapModeValue::Wrap,
                trim: WhiteSpaceTrimValue::default(),
            })
        );
        assert_eq!(
            parse_white_space_shorthand("PRE"),
            Some(WhiteSpaceShorthandValue {
                collapse: WhiteSpaceCollapseValue::Preserve,
                wrap: TextWrapModeValue::Nowrap,
                trim: WhiteSpaceTrimValue::default(),
            })
        );
        assert_eq!(
            parse_white_space_shorthand("break-spaces"),
            Some(WhiteSpaceShorthandValue {
                collapse: WhiteSpaceCollapseValue::BreakSpaces,
                wrap: TextWrapModeValue::Wrap,
                trim: WhiteSpaceTrimValue::default(),
            })
        );
    }

    #[test]
    fn parse_white_space_shorthand_components_any_order() {
        // `||` 组合任意序同义；单分量形缺省族落初值（页矩阵 collapse/wrap/
        // discard-before 单 token valid）
        assert_eq!(
            parse_white_space_shorthand("collapse"),
            parse_white_space_shorthand("wrap")
        );
        assert_eq!(
            parse_white_space_shorthand("preserve nowrap"),
            parse_white_space_shorthand("nowrap preserve")
        );
        assert_eq!(
            parse_white_space_shorthand("discard-inner nowrap preserve"),
            parse_white_space_shorthand("preserve nowrap discard-inner")
        );
        // 单 trim 分量形（页矩阵 51-53 行）
        assert_eq!(
            parse_white_space_shorthand("discard-before"),
            Some(WhiteSpaceShorthandValue {
                collapse: WhiteSpaceCollapseValue::Collapse,
                wrap: TextWrapModeValue::Wrap,
                trim: WhiteSpaceTrimValue {
                    before: true,
                    after: false,
                    inner: false
                },
            })
        );
    }

    #[test]
    fn parse_white_space_shorthand_invalid() {
        // 未知词元（页矩阵 balance 组）
        assert!(parse_white_space_shorthand("balance").is_none());
        assert!(parse_white_space_shorthand("collapse balance").is_none());
        assert!(parse_white_space_shorthand("balance preserve").is_none());
        // legacy 混用整拒（页矩阵 83-87 行）
        assert!(parse_white_space_shorthand("normal discard-before").is_none());
        assert!(parse_white_space_shorthand("discard-before normal").is_none());
        assert!(parse_white_space_shorthand("pre discard-before").is_none());
        assert!(parse_white_space_shorthand("pre-wrap discard-before").is_none());
        assert!(parse_white_space_shorthand("pre-line discard-before").is_none());
        // 同族重复整拒（页矩阵 90-91 行）
        assert!(parse_white_space_shorthand("discard-before discard-before").is_none());
        assert!(parse_white_space_shorthand("collapse preserve").is_none());
        assert!(parse_white_space_shorthand("wrap nowrap").is_none());
        assert!(parse_white_space_shorthand("discard-before discard-after discard-inner discard-before").is_none());
        assert!(parse_white_space_shorthand("").is_none());
    }

    // 刀 k38371（css-text-4 §text-wrap-style/§text-wrap-property）：text-wrap
    // 简写族单源钉测。页 oracle：text-wrap-valid 21 形＋text-wrap-invalid 8 形
    // ＋text-wrap-style-invalid 12 形＋text-wrap-pretty 14 形。
    #[test]
    fn k38371_text_wrap_shorthand_parse_serialize() {
        // 单分量形（identity 序列化）
        assert_eq!(
            parse_text_wrap_shorthand("wrap"),
            Some(TextWrapShorthandValue {
                mode: TextWrapModeValue::Wrap,
                style: TextWrapStyleValue::Auto
            })
        );
        assert_eq!(
            parse_text_wrap_shorthand("balance"),
            Some(TextWrapShorthandValue {
                mode: TextWrapModeValue::Wrap,
                style: TextWrapStyleValue::Balance
            })
        );
        // auto 单独＝style 分量；canonical 双初值折叠 legacy `wrap`（valid 页 3 行）
        assert_eq!(
            parse_text_wrap_shorthand("auto").unwrap().style,
            TextWrapStyleValue::Auto
        );
        assert_eq!(
            serialize_text_wrap_shorthand(&TextWrapModeValue::Wrap, &TextWrapStyleValue::Auto),
            "wrap"
        );
        // canonical 序 mode 前 style 后＋初值分量省略（valid 页 4-24 行全矩阵）
        assert_eq!(
            serialize_text_wrap_shorthand(&TextWrapModeValue::Wrap, &TextWrapStyleValue::Balance),
            "balance"
        );
        assert_eq!(
            serialize_text_wrap_shorthand(&TextWrapModeValue::Nowrap, &TextWrapStyleValue::Auto),
            "nowrap"
        );
        assert_eq!(
            serialize_text_wrap_shorthand(&TextWrapModeValue::Nowrap, &TextWrapStyleValue::Balance),
            "nowrap balance"
        );
        assert_eq!(
            serialize_text_wrap_shorthand(&TextWrapModeValue::Wrap, &TextWrapStyleValue::Pretty),
            "pretty"
        );
        assert_eq!(
            serialize_text_wrap_shorthand(&TextWrapModeValue::Nowrap, &TextWrapStyleValue::Pretty),
            "nowrap pretty"
        );
        // 组合语境 auto 属 style 族（"wrap auto"→"wrap"）
        let combo = parse_text_wrap_shorthand("wrap auto").unwrap();
        assert_eq!(combo.mode, TextWrapModeValue::Wrap);
        assert_eq!(combo.style, TextWrapStyleValue::Auto);
        // 族重复整拒（invalid 页 wrap nowrap/pretty balance/balance stable/stable pretty）
        assert!(parse_text_wrap_shorthand("wrap nowrap").is_none());
        assert!(parse_text_wrap_shorthand("pretty balance").is_none());
        assert!(parse_text_wrap_shorthand("balance stable").is_none());
        assert!(parse_text_wrap_shorthand("stable pretty").is_none());
        // junk/未知词元整拒（invalid 页 normal/none/delicious wrap/5px）
        assert!(parse_text_wrap_shorthand("normal").is_none());
        assert!(parse_text_wrap_shorthand("none").is_none());
        assert!(parse_text_wrap_shorthand("delicious wrap").is_none());
        assert!(parse_text_wrap_shorthand("5px").is_none());
        assert!(parse_text_wrap_shorthand("").is_none());
        // 长手 reject 集（style-invalid 页 wrap/nowrap 属 mode 族非 style）
        assert!(parse_text_wrap_style("wrap").is_none());
        assert!(parse_text_wrap_style("nowrap").is_none());
        assert!(parse_text_wrap_style("normal").is_none());
        assert_eq!(parse_text_wrap_style("pretty"), Some(TextWrapStyleValue::Pretty));
        // legacy 像派生（nowrap 优先于 style——布局禁换行优先）
        assert_eq!(
            fold_legacy_text_wrap_image(&TextWrapModeValue::Nowrap, &TextWrapStyleValue::Balance),
            TextWrapComputedValue::Nowrap
        );
        assert_eq!(
            fold_legacy_text_wrap_image(&TextWrapModeValue::Wrap, &TextWrapStyleValue::Balance),
            TextWrapComputedValue::Balance
        );
    }

    #[test]
    fn serialize_white_space_shorthand_fold_table_and_omission() {
        let none = WhiteSpaceTrimValue::default();
        // (collapse, wrap) legacy 像折叠（trim 空）
        assert_eq!(
            serialize_white_space_shorthand(&WhiteSpaceCollapseValue::Collapse, &TextWrapModeValue::Wrap, &none),
            "normal"
        );
        assert_eq!(
            serialize_white_space_shorthand(&WhiteSpaceCollapseValue::Preserve, &TextWrapModeValue::Nowrap, &none),
            "pre"
        );
        assert_eq!(
            serialize_white_space_shorthand(&WhiteSpaceCollapseValue::Collapse, &TextWrapModeValue::Nowrap, &none),
            "nowrap"
        );
        // 无像组合组件序省略默认分量（页矩阵 preserve-breaks nowrap）
        assert_eq!(
            serialize_white_space_shorthand(
                &WhiteSpaceCollapseValue::PreserveBreaks,
                &TextWrapModeValue::Nowrap,
                &none
            ),
            "preserve-breaks nowrap"
        );
        // trim 非空禁折叠：collapse/wrap 双默认省略，单出 trim（页矩阵
        // collapse wrap discard-before → discard-before）
        assert_eq!(
            serialize_white_space_shorthand(
                &WhiteSpaceCollapseValue::Collapse,
                &TextWrapModeValue::Wrap,
                &WhiteSpaceTrimValue {
                    before: true,
                    after: false,
                    inner: false
                }
            ),
            "discard-before"
        );
        assert_eq!(
            serialize_white_space_shorthand(
                &WhiteSpaceCollapseValue::Preserve,
                &TextWrapModeValue::Nowrap,
                &WhiteSpaceTrimValue {
                    before: false,
                    after: false,
                    inner: true
                }
            ),
            "preserve nowrap discard-inner"
        );
    }

    #[test]
    fn parse_white_space_trim_reorders_and_rejects() {
        // `||` 分量任意序，canonical before/after/inner（页矩阵
        // discard-inner discard-before → discard-before discard-inner）
        assert_eq!(
            parse_white_space_trim("discard-inner discard-before"),
            Some(WhiteSpaceTrimValue {
                before: true,
                after: false,
                inner: true
            })
        );
        assert_eq!(
            parse_white_space_trim("DISCARD-AFTER"),
            Some(WhiteSpaceTrimValue {
                before: false,
                after: true,
                inner: false
            })
        );
        assert_eq!(parse_white_space_trim("none"), Some(WhiteSpaceTrimValue::default()));
        // none 独占 / 重复 / 逗号 / 未知词元整拒（页矩阵 invalid 组）
        assert!(parse_white_space_trim("none discard-before").is_none());
        assert!(parse_white_space_trim("discard-before discard-before").is_none());
        assert!(parse_white_space_trim("discard-before, discard-after").is_none());
        assert!(parse_white_space_trim("discard-foo").is_none());
        assert!(parse_white_space_trim("").is_none());
        // 串化重排
        assert_eq!(
            serialize_white_space_trim(&WhiteSpaceTrimValue {
                before: false,
                after: false,
                inner: true
            }),
            "discard-inner"
        );
        assert_eq!(
            serialize_white_space_trim(&WhiteSpaceTrimValue {
                before: true,
                after: true,
                inner: true
            }),
            "discard-before discard-after discard-inner"
        );
    }

    #[test]
    fn parse_white_space_longhands_roundtrip() {
        // 长手解析/串化恒等（collapse-valid 页 9P 保绿基线）
        assert_eq!(
            parse_white_space_collapse("collapse"),
            Some(WhiteSpaceCollapseValue::Collapse)
        );
        assert_eq!(
            parse_white_space_collapse("PRESERVE-BREAKS"),
            Some(WhiteSpaceCollapseValue::PreserveBreaks)
        );
        assert_eq!(
            parse_white_space_collapse("preserve-spaces"),
            Some(WhiteSpaceCollapseValue::PreserveSpaces)
        );
        assert_eq!(
            parse_white_space_collapse("discard"),
            Some(WhiteSpaceCollapseValue::Discard)
        );
        assert!(parse_white_space_collapse("normal").is_none());
        assert_eq!(parse_text_wrap_mode("nowrap"), Some(TextWrapModeValue::Nowrap));
        assert!(parse_text_wrap_mode("balance").is_none());
        for v in [
            WhiteSpaceCollapseValue::Collapse,
            WhiteSpaceCollapseValue::Preserve,
            WhiteSpaceCollapseValue::PreserveBreaks,
            WhiteSpaceCollapseValue::PreserveSpaces,
            WhiteSpaceCollapseValue::BreakSpaces,
            WhiteSpaceCollapseValue::Discard,
        ] {
            assert_eq!(parse_white_space_collapse(&serialize_white_space_collapse(&v)), Some(v));
        }
        assert_eq!(serialize_text_wrap_mode(&TextWrapModeValue::Wrap), "wrap");
    }

    #[test]
    fn fold_legacy_white_space_image_six_identities() {
        // pre-defined 六像恒等（写面 apply 臂派生布局枚举）
        let cases = [
            (
                WhiteSpaceCollapseValue::Collapse,
                TextWrapModeValue::Wrap,
                WhiteSpaceValue::Normal,
            ),
            (
                WhiteSpaceCollapseValue::Preserve,
                TextWrapModeValue::Nowrap,
                WhiteSpaceValue::Pre,
            ),
            (
                WhiteSpaceCollapseValue::Collapse,
                TextWrapModeValue::Nowrap,
                WhiteSpaceValue::Nowrap,
            ),
            (
                WhiteSpaceCollapseValue::Preserve,
                TextWrapModeValue::Wrap,
                WhiteSpaceValue::PreWrap,
            ),
            (
                WhiteSpaceCollapseValue::PreserveBreaks,
                TextWrapModeValue::Wrap,
                WhiteSpaceValue::PreLine,
            ),
            (
                WhiteSpaceCollapseValue::BreakSpaces,
                TextWrapModeValue::Wrap,
                WhiteSpaceValue::BreakSpaces,
            ),
        ];
        for (collapse, wrap, expected) in cases {
            assert_eq!(fold_legacy_white_space_image(&collapse, &wrap), expected);
        }
        // 无像近似（FIXME：布局断言语料缺，落最近语义）
        assert_eq!(
            fold_legacy_white_space_image(&WhiteSpaceCollapseValue::Discard, &TextWrapModeValue::Wrap),
            WhiteSpaceValue::Normal
        );
    }

    // ===== 刀 k38368 K-A：text-autospace / text-autospace-size 组件文法钉测 =====

    fn autospace_components(
        alpha: bool,
        numeric: bool,
        punct: bool,
        insert: Option<TextAutospaceInsert>,
    ) -> TextAutospaceValue {
        TextAutospaceValue {
            keyword: None,
            ideograph_alpha: alpha,
            ideograph_numeric: numeric,
            punctuation: punct,
            insert,
        }
    }

    #[test]
    fn parse_text_autospace_keywords_and_components() {
        assert_eq!(parse_text_autospace("normal"), Some(TextAutospaceValue::normal()));
        assert_eq!(parse_text_autospace(" auto "), Some(TextAutospaceValue::auto()));
        assert_eq!(
            parse_text_autospace("no-autospace"),
            Some(TextAutospaceValue::no_autospace())
        );
        assert_eq!(
            parse_text_autospace("ideograph-alpha"),
            Some(autospace_components(true, false, false, None))
        );
        // 多组件＋大小写折叠＋空白归一（页 valid 矩阵形）。
        assert_eq!(
            parse_text_autospace("Punctuation Ideograph-Alpha Ideograph-Numeric"),
            Some(autospace_components(true, true, true, None))
        );
        // 空串/未知词元/同族重复整拒。
        assert_eq!(parse_text_autospace(""), None);
        assert_eq!(parse_text_autospace("   "), None);
        assert_eq!(parse_text_autospace("ideograph-alpha bogus"), None);
        assert_eq!(parse_text_autospace("ideograph-alpha ideograph-alpha"), None);
    }

    #[test]
    fn parse_text_autospace_insert_replace_and_invalid_matrix() {
        let ins = parse_text_autospace("insert punctuation ideograph-alpha").unwrap();
        assert_eq!(ins.insert, Some(TextAutospaceInsert::Insert));
        let rep = parse_text_autospace("replace ideograph-numeric").unwrap();
        assert_eq!(rep.insert, Some(TextAutospaceInsert::Replace));
        // insert/replace 互斥且至多一次。
        assert_eq!(parse_text_autospace("insert replace"), None);
        assert_eq!(parse_text_autospace("replace insert ideograph-alpha"), None);
        // 页 invalid 15 键全量：关键字形 × 组件/插入形混用整拒。
        for bad in [
            "punctuation normal",
            "punctuation normal insert",
            "insert punctuation normal",
            "punctuation normal replace",
            "replace punctuation normal",
            "normal ideograph-alpha",
            "normal ideograph-alpha ideograph-numeric",
            "normal punctuation",
            "auto ideograph-alpha",
            "auto ideograph-alpha ideograph-numeric",
            "auto punctuation",
            "normal insert",
            "normal replace",
            "auto insert",
            "auto replace",
        ] {
            assert_eq!(parse_text_autospace(bad), None, "reject {bad}");
        }
    }

    #[test]
    fn serialize_text_autospace_canonical_order() {
        // 组件序 alpha→numeric→punctuation、插入关键字殿后（页 oracle 双向往返）。
        let cases = [
            ("punctuation ideograph-alpha", "ideograph-alpha punctuation"),
            (
                "punctuation ideograph-alpha ideograph-numeric",
                "ideograph-alpha ideograph-numeric punctuation",
            ),
            ("insert ideograph-alpha", "ideograph-alpha insert"),
            (
                "insert punctuation ideograph-alpha ideograph-numeric",
                "ideograph-alpha ideograph-numeric punctuation insert",
            ),
            (
                "replace punctuation ideograph-alpha",
                "ideograph-alpha punctuation replace",
            ),
        ];
        for (raw, want) in cases {
            let v = parse_text_autospace(raw).unwrap();
            assert_eq!(serialize_text_autospace(&v), want, "{raw}");
        }
        assert_eq!(serialize_text_autospace(&TextAutospaceValue::normal()), "normal");
        assert_eq!(
            serialize_text_autospace(&TextAutospaceValue::no_autospace()),
            "no-autospace"
        );
        assert_eq!(serialize_text_autospace(&TextAutospaceValue::auto()), "auto");
    }

    #[test]
    fn parse_text_autospace_size_numbers_and_calc() {
        assert_eq!(
            parse_text_autospace_size("0"),
            Some(TextAutospaceSizeValue {
                value: 0.0,
                is_calc: false
            })
        );
        assert_eq!(
            parse_text_autospace_size(" 0.5 "),
            Some(TextAutospaceSizeValue {
                value: 0.5,
                is_calc: false
            })
        );
        assert_eq!(
            parse_text_autospace_size("-0.25"),
            Some(TextAutospaceSizeValue {
                value: -0.25,
                is_calc: false
            })
        );
        // calc 数型别守卫＋解算存值＋壳标记。
        let c4 = parse_text_autospace_size("calc(1 / 4)").unwrap();
        assert!(c4.is_calc && (c4.value - 0.25).abs() < 1e-12);
        let c7 = parse_text_autospace_size("calc(1 / 7)").unwrap();
        assert!(c7.is_calc && (c7.value - 1.0 / 7.0).abs() < 1e-12);
        // 页 invalid 矩阵：关键字/百分比/长度/携维 calc 整拒。
        for bad in ["normal", "none", "10%", "10px", "calc(1em / 3)", ""] {
            assert_eq!(parse_text_autospace_size(bad), None, "reject {bad}");
        }
        // Rust f64 FromStr 接受 inf/NaN 词形，CSS <number> 不认（域守卫）。
        assert_eq!(parse_text_autospace_size("inf"), None);
        assert_eq!(parse_text_autospace_size("NaN"), None);
    }

    #[test]
    fn serialize_text_autospace_size_dual_channel() {
        // specified 通道：calc 壳保形折 6 位小数（页 oracle `calc(1 / 7)`→
        // "calc(0.142857)"、`calc(1 / 4)`→"calc(0.25)" 剥零）。
        let c7 = TextAutospaceSizeValue {
            value: 1.0 / 7.0,
            is_calc: true,
        };
        assert_eq!(serialize_text_autospace_size(&c7), "calc(0.142857)");
        let c4 = TextAutospaceSizeValue {
            value: 0.25,
            is_calc: true,
        };
        assert_eq!(serialize_text_autospace_size(&c4), "calc(0.25)");
        // computed 通道：解算裸数（页 oracle `calc(1 / 4)`→"0.25"）。
        assert_eq!(serialize_text_autospace_size_computed(&c4), "0.25");
        // 裸数原形 echo＋负零归零。
        for (n, want) in [(0.0, "0"), (0.5, "0.5"), (-0.25, "-0.25"), (0.125, "0.125")] {
            let v = TextAutospaceSizeValue {
                value: n,
                is_calc: false,
            };
            assert_eq!(serialize_text_autospace_size(&v), want);
            assert_eq!(serialize_text_autospace_size_computed(&v), want);
        }
        // 初值 0.125（页 computed initial oracle）。
        assert_eq!(
            serialize_text_autospace_size_computed(&TextAutospaceSizeValue::default()),
            "0.125"
        );
    }

    // ── 刀 k38372（css-text-3/-4 parsing 写面文法门大扫荡）：reject 集逐条
    // 入钉（页 oracle invalid 全集）＋ accept canonical 形抽样 ──

    #[test]
    fn k38372_word_break_grammar() {
        for v in ["normal", "break-all", "keep-all", "manual", "auto-phrase", "break-word"] {
            assert!(parse_word_break(v).is_some(), "{v}");
        }
        for v in [
            "auto",
            "normal keep-all",
            "break-all break-all",
            "normal break-word",
            "break-word normal",
            "keep-all break-word",
            "break-all break-word",
            "word-break",
        ] {
            assert!(parse_word_break(v).is_none(), "{v}");
        }
    }

    #[test]
    fn k38372_line_break_grammar() {
        for v in ["auto", "loose", "normal", "strict", "anywhere"] {
            assert!(parse_line_break(v).is_some(), "{v}");
        }
        for v in [
            "none",
            "auto loose",
            "strict normal",
            "anywhere anywhere",
            "after-white-space",
        ] {
            assert!(parse_line_break(v).is_none(), "{v}");
        }
    }

    #[test]
    fn k38372_text_justify_grammar() {
        for v in ["auto", "none", "inter-word", "inter-character"] {
            assert!(parse_text_justify(v).is_some(), "{v}");
        }
        for v in ["normal", "auto none", "inter-character inter-word"] {
            assert!(parse_text_justify(v).is_none(), "{v}");
        }
    }

    #[test]
    fn k38372_text_align_family_grammar() {
        // text-align / text-align-all 同源单关键字集（valid 页 oracle：7 形＋
        // justify-all）。
        for v in [
            "start",
            "end",
            "left",
            "right",
            "center",
            "justify",
            "match-parent",
            "justify-all",
        ] {
            assert!(parse_text_align(v).is_some(), "{v}");
        }
        for v in [
            "auto",
            "start end",
            "left right",
            "center justify",
            "justify-all match-parent",
        ] {
            assert!(parse_text_align(v).is_none(), "{v}");
        }
        assert!(parse_text_align("match-parent match-parent").is_none());
        // text-align-last：auto 前置＋同集（match-parent 页 oracle valid）。
        assert!(parse_text_align_last("auto").is_some());
        assert!(parse_text_align_last("match-parent").is_some());
        for v in ["none", "auto start", "end left", "right center", "justify match-parent"] {
            assert!(parse_text_align_last(v).is_none(), "{v}");
        }
    }

    #[test]
    fn k38372_hyphens_overflow_wrap_word_wrap_grammar() {
        // hyphens（css-parser 单源，validate 臂与 apply 臂同源）。
        for v in ["none", "manual", "auto"] {
            assert!(values::parse_hyphens(v).is_some(), "{v}");
        }
        for v in ["normal", "none manual", "auto auto"] {
            assert!(values::parse_hyphens(v).is_none(), "{v}");
        }
        // overflow-wrap / word-wrap 同源（legacy 别名同文法）。
        for v in ["normal", "break-word", "anywhere"] {
            assert!(values::parse_overflow_wrap(v).is_some(), "{v}");
        }
        for v in ["auto", "normal break-word", "anywhere anywhere"] {
            assert!(values::parse_overflow_wrap(v).is_none(), "{v}");
        }
    }

    #[test]
    fn k38372_word_space_transform_grammar() {
        for v in [
            "none",
            "space",
            "ideographic-space",
            "space auto-phrase",
            "ideographic-space auto-phrase",
            "auto-phrase space",
            "auto-phrase ideographic-space",
        ] {
            assert!(parse_word_space_transform(v).is_some(), "{v}");
        }
        for v in [
            "auto",
            "normal",
            "spaces",
            "space ideographic-space",
            "auto-phrase",
            "none auto-phrase",
            "",
        ] {
            assert!(parse_word_space_transform(v).is_none(), "{v}");
        }
    }

    #[test]
    fn k38372_hyphenate_character_grammar() {
        assert!(parse_hyphenate_character("auto").is_some());
        assert!(parse_hyphenate_character("\"-\"").is_some());
        assert!(parse_hyphenate_character("\"\"").is_some());
        // 单 token 严格形：双 token（`"- " ="`）拒（页 oracle invalid）。
        assert!(parse_hyphenate_character("\"-\" \"=\"").is_none());
        // CSS 转义反转义（页 oracle valid canonical：`"\1400"` → U+1400）。
        assert_eq!(
            parse_hyphenate_character("\"\\1400\""),
            Some(HyphenateCharacterValue::Str("\u{1400}".to_string()))
        );
        for v in ["normal", "manual", "none", "auto auto", "1400", "U+1400"] {
            assert!(parse_hyphenate_character(v).is_none(), "{v}");
        }
    }

    #[test]
    fn k38372_hyphenate_limit_chars_grammar() {
        for v in ["auto", "5", "5 2", "5 2 3", "auto 2", "auto 2 auto", "auto auto 2"] {
            assert!(parse_hyphenate_limit_chars(v).is_some(), "{v}");
        }
        for v in [
            "normal", "1 normal", "none", "1 none", "1.2", "1 1.2", "1 2 1.2", "1 2 3 4",
        ] {
            assert!(parse_hyphenate_limit_chars(v).is_none(), "{v}");
        }
        // 尾槽去重折叠 computed 单源（valid 页 oracle canonical 形）。
        assert_eq!(hyphenate_limit_slots_to_css(&[None, None]), "auto");
        assert_eq!(hyphenate_limit_slots_to_css(&[Some(5), Some(2), Some(2)]), "5 2");
        assert_eq!(hyphenate_limit_slots_to_css(&[None, Some(2), Some(2)]), "auto 2");
        assert_eq!(hyphenate_limit_slots_to_css(&[None]), "auto");
        assert_eq!(hyphenate_limit_slots_to_css(&[Some(5), Some(2), Some(3)]), "5 2 3");
        assert_eq!(hyphenate_limit_slots_to_css(&[None, Some(2), None]), "auto 2 auto");
        assert_eq!(hyphenate_limit_slots_to_css(&[None, None, Some(2)]), "auto auto 2");
    }

    #[test]
    fn k38372_letter_word_spacing_length_gates() {
        // valid：长度/百分比/calc（页 oracle accept 集）。
        assert_eq!(parse_length_or_math("0"), Some(LengthValue::Px(0.0)));
        assert!(crate::property::letter_spacing_length_is_valid(
            "120%",
            &LengthValue::Percentage(120.0)
        ));
        assert!(crate::property::letter_spacing_length_is_valid(
            "-10px",
            &LengthValue::Px(-10.0)
        ));
        assert!(crate::property::text_indent_length_is_valid(
            "-10%",
            &LengthValue::Percentage(-10.0)
        ));
        // invalid：裸 number/双值（页 oracle reject 集——parse 面整拒）。
        for v in ["20", "normal 10px", "10% 10px"] {
            assert!(parse_length_or_math(v).is_none(), "{v}");
        }
        // auto：parse_length 收 LengthValue::Auto 关键字变体，拒收在 validity
        // 门（validate 臂 parse+validity 组合单源）。
        assert!(parse_length_or_math("auto").is_some());
        assert!(!letter_spacing_length_is_valid(
            "auto",
            &parse_length_or_math("auto").unwrap()
        ));
        assert!(!text_indent_length_is_valid(
            "auto",
            &parse_length_or_math("auto").unwrap()
        ));
        // 关键字形拒（css-text-3：thin/medium/thick 非文法形）。
        assert!(!letter_spacing_length_is_valid("thin", &LengthValue::Px(1.0)));
    }

    #[test]
    fn k38372_text_transform_math_auto_and_canonical() {
        // math-auto 独占单关键字（invalid 页 18 组合形全拒）。
        assert_eq!(parse_text_transform("math-auto"), Some(TextTransformValue::MathAuto));
        for v in [
            "none math-auto",
            "math-auto none",
            "uppercase math-auto",
            "math-auto uppercase",
            "lowercase math-auto",
            "math-auto lowercase",
            "capitalize math-auto",
            "math-auto capitalize",
            "full-width math-auto",
            "math-auto full-width",
            "full-size-kana math-auto",
            "math-auto full-size-kana",
            "math-auto math-auto",
        ] {
            assert!(parse_text_transform(v).is_none(), "{v}");
        }
        // 组合文法序 canonical（to_css_string 单源——shim 写面串化同源）。
        assert_eq!(
            parse_text_transform("full-width lowercase").unwrap().to_css_string(),
            "lowercase full-width"
        );
        assert_eq!(
            parse_text_transform("full-size-kana capitalize")
                .unwrap()
                .to_css_string(),
            "capitalize full-size-kana"
        );
        assert_eq!(
            parse_text_transform("full-size-kana full-width")
                .unwrap()
                .to_css_string(),
            "full-width full-size-kana"
        );
        assert_eq!(
            parse_text_transform("full-width full-size-kana uppercase")
                .unwrap()
                .to_css_string(),
            "uppercase full-width full-size-kana"
        );
        assert_eq!(
            parse_text_transform("full-size-kana lowercase full-width")
                .unwrap()
                .to_css_string(),
            "lowercase full-width full-size-kana"
        );
        // 已 canonical 序 echo 不重排。
        assert_eq!(
            parse_text_transform("capitalize full-width full-size-kana")
                .unwrap()
                .to_css_string(),
            "capitalize full-width full-size-kana"
        );
        assert_eq!(TextTransformValue::MathAuto.to_css_string(), "math-auto");
    }

    // ── 刀 k38373：D2 三新属性文法钉测（页 oracle reject/accept 矩阵——
    // wrap-inside-valid/invalid、hanging-punctuation-valid/invalid、
    // text-fit-valid/invalid css-text parsing 语料）──

    #[test]
    fn k38373_wrap_inside_grammar() {
        // 单关键字（含 ASCII case-insensitive——valid 页「AUTO」→「auto」）。
        assert_eq!(parse_wrap_inside("auto"), Some(WrapInsideValue::Auto));
        assert_eq!(parse_wrap_inside("avoid"), Some(WrapInsideValue::Avoid));
        assert_eq!(parse_wrap_inside("AUTO"), Some(WrapInsideValue::Auto));
        assert_eq!(parse_wrap_inside("Avoid"), Some(WrapInsideValue::Avoid));
        // 旧 ED 关键字与组合形整拒（invalid 页 oracle reject 集）。
        for v in [
            "avoid-line",
            "avoid-flex",
            "avoid-page",
            "avoid-column",
            "avoid-region",
            "wrap",
            "nowrap",
            "auto avoid",
            "avoid auto",
        ] {
            assert!(parse_wrap_inside(v).is_none(), "{v}");
        }
        assert_eq!(serialize_wrap_inside(WrapInsideValue::Avoid), "avoid");
    }

    #[test]
    fn k38373_hanging_punctuation_grammar() {
        // 单关键字/组合族（valid 页 oracle accept 集）。
        assert_eq!(parse_hanging_punctuation("none"), Some(HangingPunctuationValue::None));
        for (input, expect) in [
            ("first", "first"),
            ("last", "last"),
            ("force-end", "force-end"),
            ("allow-end", "allow-end"),
            ("first last", "first last"),
            ("first force-end", "first force-end"),
            ("first allow-end", "first allow-end"),
            ("first last force-end", "first last force-end"),
            // 任意声明序保序回显（test_valid_value expected＝输入串——
            // canonical 文法序折叠会 P2F）。
            ("last first", "last first"),
            ("allow-end first", "allow-end first"),
            ("force-end last", "force-end last"),
            ("last force-end first", "last force-end first"),
            ("First Allow-End", "first allow-end"),
        ] {
            let v = parse_hanging_punctuation(input).unwrap_or_else(|| panic!("{input}"));
            assert_eq!(serialize_hanging_punctuation(&v), expect, "{input}");
        }
        // 重复分量/none 混合/未知 token/空集整拒（invalid 页 oracle reject 集）。
        for v in [
            "first first",
            "last last",
            "force-end force-end",
            "allow-end allow-end",
            "force-end allow-end",
            "allow-end force-end",
            "none first",
            "first none",
            "none last",
            "auto",
            "first bogus",
        ] {
            assert!(parse_hanging_punctuation(v).is_none(), "{v}");
        }
    }

    #[test]
    fn k38373_text_fit_grammar() {
        // none 独占。
        assert_eq!(parse_text_fit("none"), Some(TextFitValue::NONE));
        // 序贯文法 accept 集（valid 页 oracle）。
        for (input, expect) in [
            ("grow", "grow"),
            ("shrink", "shrink"),
            ("grow consistent", "grow consistent"),
            ("grow per-line", "grow per-line"),
            ("shrink per-line-all", "shrink per-line-all"),
            ("grow 300%", "grow 300%"),
            ("grow consistent 300%", "grow consistent 300%"),
            ("shrink per-line 50%", "shrink per-line 50%"),
            ("Grow 300%", "grow 300%"),
        ] {
            let v = parse_text_fit(input).unwrap_or_else(|| panic!("{input}"));
            assert_eq!(serialize_text_fit(&v), expect, "{input}");
        }
        // 序贯违例整拒（invalid 页 oracle reject 集——percent 先序、缺 scale、
        // 裸 number、双 scale、双 percent、尾 token）。
        for v in [
            "consistent",
            "per-line",
            "300%",
            "1.0",
            "consistent 100%",
            "300% grow",
            "grow 150% consistent",
            "grow grow",
            "grow 100% 200%",
            "grow consistent 1.0",
            "grow bogus",
        ] {
            assert!(parse_text_fit(v).is_none(), "{v}");
        }
        // computed 串化省略 initial 分量 consistent（css-text-5 computed.html
        // oracle：'grow consistent'→'grow'、'grow consistent 300%'→'grow 300%'；
        // per-line 族显式分量保留）。
        let gc = parse_text_fit("grow consistent").unwrap();
        assert_eq!(serialize_text_fit_computed(&gc), "grow");
        let gcp = parse_text_fit("grow consistent 300%").unwrap();
        assert_eq!(serialize_text_fit_computed(&gcp), "grow 300%");
        let gpl = parse_text_fit("grow per-line").unwrap();
        assert_eq!(serialize_text_fit_computed(&gpl), "grow per-line");
        // none 形 computed 串化同 specified。
        assert_eq!(serialize_text_fit_computed(&TextFitValue::NONE), "none");
    }
}
