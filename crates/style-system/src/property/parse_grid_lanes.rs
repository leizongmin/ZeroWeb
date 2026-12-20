//! CSS Grid Lanes 属性族文法（刀 GRID-LANES-REGISTER）。
//!
//! 属性族：`grid-lanes`（简写，控 grid-template-columns/rows/areas +
//! grid-lanes-direction 四长手，不含 grid-lanes-pack）、`grid-lanes-direction`、
//! `grid-lanes-pack`、`fit-tolerance`、`flow-tolerance`。语料实证文法（非推演）：
//! WPT css-grid/grid-lanes/tentative/parsing 19 页（GTE 代基线全红池 ≈+167F，
//! 勘形与通道账见 .acceptance/wptfyi-css/k341/gridlanes-g-l1-grammar.md）。
//!
//! <https://drafts.csswg.org/css-grid-3/#lane-based-grids>

use super::parse::{
    grid_length_percentage_supported, grid_line_names_supported, grid_single_track_supported,
    grid_track_function_inner, parse_grid_repeat_track_count,
};
use zero_css_parser::values::{self, LengthValue};

/// `grid-lanes` 简写控制的四长手（shorthand-testcommon unrelated-longhands
/// 钉死：grid-lanes-pack 不在列，简写写不得复位它）。
pub const GRID_LANES_SHORTHAND_LONGHANDS: &[&str] = &[
    "grid-template-areas",
    "grid-template-rows",
    "grid-template-columns",
    "grid-lanes-direction",
];

/// 解析 CSS grid-lanes-direction 值。
///
/// 文法 `[row|column|normal] [track-reverse]? [fill-reverse]?`：`normal`
/// 独占（与其余任一词同写即拒）；两枚 reverse 词序任意受理；specified
/// 级保序回读（`'row track-reverse fill-reverse'` 原样，direction-valid
/// 页 P2F 红线），computed 级 canonical 化走 [`canonical_grid_lanes_direction`]。
/// <https://drafts.csswg.org/css-grid-3/#grid-lanes-direction>
pub fn parse_grid_lanes_direction(value: &str) -> Option<String> {
    let tokens: Vec<String> = value.split_ascii_whitespace().map(|t| t.to_ascii_lowercase()).collect();
    if tokens.is_empty() || tokens.len() > 3 {
        return None;
    }
    let mut axis: Option<&str> = None;
    let mut normal = false;
    let mut track_reverse = false;
    let mut fill_reverse = false;
    for token in &tokens {
        match token.as_str() {
            "row" | "column" => {
                if axis.is_some() {
                    return None;
                }
                axis = Some(token);
            }
            "normal" => {
                if normal {
                    return None;
                }
                normal = true;
            }
            "track-reverse" => {
                if track_reverse {
                    return None;
                }
                track_reverse = true;
            }
            "fill-reverse" => {
                if fill_reverse {
                    return None;
                }
                fill_reverse = true;
            }
            _ => return None,
        }
    }
    // normal 独占：与 axis/reverse 任一 co-occur 即拒（invalid 页核心约束）。
    if normal && (axis.is_some() || track_reverse || fill_reverse) {
        return None;
    }
    Some(tokens.join(" "))
}

/// grid-lanes-direction computed canonical 串化：`<row|column> fill-reverse?
/// track-reverse?`（`'row track-reverse fill-reverse'` → `'row fill-reverse
/// track-reverse'`，direction-computed 页 11 案实证）；`normal` 恒等。
pub fn canonical_grid_lanes_direction(value: &str) -> Option<String> {
    let specified = parse_grid_lanes_direction(value)?;
    let mut axis = None;
    let mut fill_reverse = false;
    let mut track_reverse = false;
    for token in specified.split_ascii_whitespace() {
        match token {
            "row" | "column" => axis = Some(token),
            "fill-reverse" => fill_reverse = true,
            "track-reverse" => track_reverse = true,
            _ => {}
        }
    }
    Some(match axis {
        Some(axis) => {
            let mut s = axis.to_string();
            if fill_reverse {
                s.push_str(" fill-reverse");
            }
            if track_reverse {
                s.push_str(" track-reverse");
            }
            s
        }
        None => "normal".to_string(),
    })
}

/// 解析 CSS grid-lanes-pack 值：`normal | dense`（初始 normal，单值）。
pub fn parse_grid_lanes_pack(value: &str) -> Option<String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some("normal".to_string()),
        "dense" => Some("dense".to_string()),
        _ => None,
    }
}

/// 解析 CSS fit-tolerance / flow-tolerance 值。
///
/// 文法 `normal | infinite | <length-percentage [0,∞]>`：负 plain 形
///（'-1px'/'-10%'）parse 期拒；负 calc 形 parse 期受理（无法静态证伪），
/// computed 期钳 0px（engine 序列化臂）；无单位数字仅 0 入并规范化
/// '0px'（parse_length 解 Px(0)；'10' 无单位拒）；'1fr' 非
/// <length-percentage> 拒；关键字/calc/合法长度恒等回读（保留原 spacing，
/// 'calc(2em + 3ex)' 形 valid 页钉死）。
pub fn parse_grid_lanes_tolerance(value: &str) -> Option<String> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("normal") || value.eq_ignore_ascii_case("infinite") {
        return Some(value.to_ascii_lowercase());
    }
    // 负 plain 形：[0,∞) 域仅容负零形（'-0px'/'-0' → '0px' 规范化）。
    if value.starts_with('-') {
        let zero = matches!(
            values::parse_length(value),
            Some(LengthValue::Px(v)) | Some(LengthValue::Percentage(v)) if v == 0.0
        );
        return zero.then(|| "0px".to_string());
    }
    // calc() 形（parse_length 不吃 calc——同 grid_length_percentage_supported
    // 的独立 calc 臂先例）：型别裁决过即恒等回读（负值 computed 期钳 0px）。
    if let Some(expr) = values::parse_calc(value) {
        return values::calc_expr_is_length_percentage(&expr).then(|| value.to_string());
    }
    // 无单位数字：仅 0 入（parse_length 特例），规范化 '0px'（valid 页钉死）。
    if let Ok(n) = value.parse::<f64>() {
        return (n == 0.0 && n.is_sign_positive()).then(|| "0px".to_string());
    }
    match values::parse_length(value)? {
        // 关键字 length 形（auto/min-content/max-content/stretch）与
        // fit-content(<lp>) 包装形均非裸 <length-percentage>。
        LengthValue::Auto
        | LengthValue::MinContent
        | LengthValue::MaxContent
        | LengthValue::Stretch
        | LengthValue::FitContent(_) => None,
        LengthValue::Percentage(p) => (p.is_finite() && p >= 0.0).then(|| value.to_string()),
        // f64 载值长度族（px/em/ex/rem/vh/…）：值首非 '-' 即非负，恒等回读。
        _ => Some(value.to_string()),
    }
}

/// 解析 `grid-lanes` 简写并展开为四长手 (名, 值) 对。
///
/// 值形 `[方向组] | [轨道组] | 交错`（方向组与轨道组顺序任意）；轨道组 =
/// 单区串 `"name..."`（多区串拒、名重复合法）+ 带内嵌 interior 线名组的
/// track-list（前导/尾随/空组拒、负 plain 长度拒、裸 'none' 仅整值形）。
/// 返回对序恒 (areas, rows, columns, direction)；无方向组 ⇒ direction
/// 'column'；方向 row ⇒ 轨道入 rows 另轴 none；column/normal ⇒ columns；
/// 区串 row 方向逐名单行 / 其余单行。CSSOM 展开与级联展开（cascade 展开
/// `expand_grid_lanes`）共用本单点。
pub fn grid_lanes_longhand_values(value: &str) -> Option<Vec<(&'static str, String)>> {
    let value = value.trim();
    // 'none' 整值形：四长手 none/none/none/column（shorthand-valid 页钉死）。
    if value.eq_ignore_ascii_case("none") {
        return Some(vec![
            ("grid-template-areas", "none".to_string()),
            ("grid-template-rows", "none".to_string()),
            ("grid-template-columns", "none".to_string()),
            ("grid-lanes-direction", "column".to_string()),
        ]);
    }

    let tokens = tokenize_grid_lanes_value(value)?;
    let mut direction_tokens: Vec<&str> = Vec::new();
    let mut track_tokens: Vec<&str> = Vec::new();
    let mut area_string: Option<String> = None;
    for token in &tokens {
        if token.starts_with('"') {
            // 区串：单串（多区串拒）；inner 非空（空区串拒）。
            let inner = token.strip_prefix('"').and_then(|t| t.strip_suffix('"'))?;
            if area_string.is_some() || inner.trim().is_empty() {
                return None;
            }
            area_string = Some(inner.to_string());
        } else if is_grid_lanes_direction_keyword(token) {
            direction_tokens.push(token);
        } else if token.eq_ignore_ascii_case("none") {
            // 裸 'none' 仅整值形（'none auto …' 拒）。
            return None;
        } else {
            track_tokens.push(token);
        }
    }

    let direction = if direction_tokens.is_empty() {
        "column".to_string()
    } else {
        parse_grid_lanes_direction(&direction_tokens.join(" "))?
    };
    let tracks = validate_grid_lanes_track_tokens(&track_tokens, area_string.is_some())?;
    // 轴 = 方向串首 token（'row fill-reverse' ≠ "row"，整串比较恒 false——
    // 组合方向案轨道/areas 全落错轴，valid 页 9F 孪生根因，展开/重组两侧同坑）。
    let row = direction.split_whitespace().next() == Some("row");

    let areas_val = match &area_string {
        None => "none".to_string(),
        Some(names) => grid_lanes_areas_from_string(names, row),
    };
    let (rows_val, columns_val) = match (&tracks, row) {
        (None, _) => ("none".to_string(), "none".to_string()),
        (Some(t), true) => (t.clone(), "none".to_string()),
        (Some(t), false) => ("none".to_string(), t.clone()),
    };
    Some(vec![
        ("grid-template-areas", areas_val),
        ("grid-template-rows", rows_val),
        ("grid-template-columns", columns_val),
        ("grid-lanes-direction", direction),
    ])
}

/// 区串 → areas 存储形：row 方向逐名单行（'"b" "b" "a"'），其余单行
///（'"b a"'）。名重复合法（'"b b a"' 语料实证）。
pub fn grid_lanes_areas_from_string(names: &str, row: bool) -> String {
    let names: Vec<&str> = names.split_whitespace().collect();
    if row {
        names.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(" ")
    } else {
        format!("\"{}\"", names.join(" "))
    }
}

/// areas 存储形（'"b a"' 或 '"b" "b" "a"'）→ 行主序 flatten 单引号串
///（'"b a"'）。读面重组（serialization 页双通道钉死）用；畸形存储值返 None
/// fail-soft。
pub fn grid_lanes_flatten_areas(areas_value: &str) -> Option<String> {
    if areas_value.eq_ignore_ascii_case("none") {
        return None;
    }
    // 引号感知拆串（区串 inner 可含空格：'"b a"'）——同 engine
    // split_grid_area_strings 口径。
    let mut strings: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_quote = false;
    for ch in areas_value.chars() {
        if ch == '"' {
            in_quote = !in_quote;
            current.push(ch);
            if !in_quote {
                strings.push(std::mem::take(&mut current));
            }
        } else if in_quote {
            current.push(ch);
        }
    }
    if in_quote || strings.is_empty() {
        // 无引号串（非 areas 值形）→ None fail-soft。
        return None;
    }
    let mut names: Vec<&str> = Vec::new();
    for s in &strings {
        let inner = s.strip_prefix('"')?.strip_suffix('"')?;
        names.extend(inner.split_whitespace());
    }
    Some(format!("\"{}\"", names.join(" ")))
}

fn is_grid_lanes_direction_keyword(token: &str) -> bool {
    matches!(
        token.to_ascii_lowercase().as_str(),
        "row" | "column" | "normal" | "track-reverse" | "fill-reverse"
    )
}

/// 轨道组校验：interior-only 线名组、非空组、负 plain 长度拒、
/// fit-content 负参拒、repeat() 计数形校验。空组返 `Some(None)`（轨道缺省）。
/// `has_area_string`：区串在场的整值（区串占据轨道段前导位）。
fn validate_grid_lanes_track_tokens(tokens: &[&str], has_area_string: bool) -> Option<Option<String>> {
    if tokens.is_empty() {
        return Some(None);
    }
    // 前导/尾随线名组拒（'[one] 10px' / '[two] [three]' invalid 页钉死）。
    // interior 判定相对整值：区串占据前导位时，紧随的线名组合法
    //（'"a b" [line1] 1fr [line2] 2fr' shorthand-computed 页见证）。
    if tokens.last()?.starts_with('[') || (tokens.first()?.starts_with('[') && !has_area_string) {
        return None;
    }
    for token in tokens {
        if token.starts_with('[') {
            // 线名组：空组（'[]'）与坏名组拒。
            if !grid_line_names_supported(token) {
                return None;
            }
        } else if token.starts_with('-') {
            // 负 plain 长度拒（grid-template track-breadth parse 期容负——
            // lanes 简写域按语料收紧）。
            return None;
        } else if let Some(inner) = grid_track_function_inner(token, "fit-content") {
            // fit-content(-10px) 拒（invalid 页钉死）。
            let arg = inner.trim();
            if arg.starts_with('-') || !grid_length_percentage_supported(arg) {
                return None;
            }
        } else if grid_track_function_inner(token, "repeat").is_some() {
            parse_grid_repeat_track_count(token)?;
        } else if !grid_single_track_supported(token, true) {
            return None;
        }
    }
    Some(Some(tokens.join(" ")))
}

/// grid-lanes 值 tokenizer：引号串/线名组/括号组内空白不切分。
/// 引号/线名组/括号不闭合返 None。
fn tokenize_grid_lanes_value(value: &str) -> Option<Vec<String>> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut depth = 0u32;
    let mut in_quote = false;
    let mut in_line_names = false;
    for ch in value.chars() {
        match ch {
            '"' if depth == 0 && !in_line_names => {
                in_quote = !in_quote;
                current.push(ch);
                if !in_quote {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            _ if in_quote => current.push(ch),
            '[' if !in_line_names => {
                in_line_names = true;
                current.push(ch);
            }
            '[' => return None,
            ']' if in_line_names => {
                in_line_names = false;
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
            c if c.is_whitespace() && depth == 0 && !in_line_names => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }
    if depth != 0 || in_line_names || in_quote {
        return None;
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    Some(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_valid_specified_order_preserved() {
        // direction-valid 页 11 案：specified 保序。
        assert_eq!(parse_grid_lanes_direction("row"), Some("row".into()));
        assert_eq!(parse_grid_lanes_direction("column"), Some("column".into()));
        assert_eq!(
            parse_grid_lanes_direction("row track-reverse"),
            Some("row track-reverse".into())
        );
        assert_eq!(
            parse_grid_lanes_direction("row fill-reverse"),
            Some("row fill-reverse".into())
        );
        assert_eq!(
            parse_grid_lanes_direction("row track-reverse fill-reverse"),
            Some("row track-reverse fill-reverse".into())
        );
        assert_eq!(
            parse_grid_lanes_direction("row fill-reverse track-reverse"),
            Some("row fill-reverse track-reverse".into())
        );
        assert_eq!(
            parse_grid_lanes_direction("column track-reverse fill-reverse"),
            Some("column track-reverse fill-reverse".into())
        );
        assert_eq!(parse_grid_lanes_direction("normal"), Some("normal".into()));
    }

    #[test]
    fn direction_invalid_matrix() {
        // direction-invalid 页核心约束：normal 独占、重复、未知词。
        assert_eq!(parse_grid_lanes_direction("normal row"), None);
        assert_eq!(parse_grid_lanes_direction("normal track-reverse"), None);
        assert_eq!(parse_grid_lanes_direction("normal fill-reverse"), None);
        assert_eq!(parse_grid_lanes_direction("row row"), None);
        assert_eq!(parse_grid_lanes_direction("fill-reverse fill-reverse"), None);
        assert_eq!(parse_grid_lanes_direction("auto"), None);
        assert_eq!(parse_grid_lanes_direction("row-reverse"), None);
        assert_eq!(parse_grid_lanes_direction("column-reverse"), None);
        assert_eq!(parse_grid_lanes_direction("reverse"), None);
        assert_eq!(parse_grid_lanes_direction(""), None);
    }

    #[test]
    fn direction_computed_canonical() {
        assert_eq!(
            canonical_grid_lanes_direction("row track-reverse fill-reverse"),
            Some("row fill-reverse track-reverse".into())
        );
        assert_eq!(
            canonical_grid_lanes_direction("row fill-reverse track-reverse"),
            Some("row fill-reverse track-reverse".into())
        );
        assert_eq!(
            canonical_grid_lanes_direction("column track-reverse"),
            Some("column track-reverse".into())
        );
        assert_eq!(canonical_grid_lanes_direction("normal"), Some("normal".into()));
        assert_eq!(canonical_grid_lanes_direction("bogus"), None);
    }

    #[test]
    fn pack_matrix() {
        assert_eq!(parse_grid_lanes_pack("normal"), Some("normal".into()));
        assert_eq!(parse_grid_lanes_pack("dense"), Some("dense".into()));
        assert_eq!(parse_grid_lanes_pack("auto"), None);
        assert_eq!(parse_grid_lanes_pack("100px"), None);
        assert_eq!(parse_grid_lanes_pack("normal dense"), None);
        assert_eq!(parse_grid_lanes_pack("dense reverse"), None);
    }

    #[test]
    fn tolerance_valid_forms() {
        assert_eq!(parse_grid_lanes_tolerance("normal"), Some("normal".into()));
        assert_eq!(parse_grid_lanes_tolerance("infinite"), Some("infinite".into()));
        assert_eq!(parse_grid_lanes_tolerance("1px"), Some("1px".into()));
        assert_eq!(parse_grid_lanes_tolerance("4%"), Some("4%".into()));
        assert_eq!(parse_grid_lanes_tolerance("5vmin"), Some("5vmin".into()));
        assert_eq!(
            parse_grid_lanes_tolerance("calc(2em + 3ex)"),
            Some("calc(2em + 3ex)".into())
        );
        // '0' → '0px' 规范化（valid 页钉死）。
        assert_eq!(parse_grid_lanes_tolerance("0"), Some("0px".into()));
        assert_eq!(parse_grid_lanes_tolerance("0px"), Some("0px".into()));
    }

    #[test]
    fn tolerance_invalid_forms() {
        assert_eq!(parse_grid_lanes_tolerance("10"), None);
        assert_eq!(parse_grid_lanes_tolerance("10px 20px"), None);
        assert_eq!(parse_grid_lanes_tolerance("1fr"), None);
        assert_eq!(parse_grid_lanes_tolerance("-1px"), None);
        assert_eq!(parse_grid_lanes_tolerance("-10%"), None);
        assert_eq!(parse_grid_lanes_tolerance("normal 10px"), None);
        assert_eq!(parse_grid_lanes_tolerance("10px normal"), None);
        assert_eq!(parse_grid_lanes_tolerance("normal infinite"), None);
        assert_eq!(parse_grid_lanes_tolerance("auto"), None);
        // 负 calc 形 parse 期受理（computed 期钳 0px）。
        assert_eq!(
            parse_grid_lanes_tolerance("calc(-0.5em + 10px)"),
            Some("calc(-0.5em + 10px)".into())
        );
    }

    #[test]
    fn shorthand_expand_pairs() {
        let pairs = |v: &str| grid_lanes_longhand_values(v).unwrap();
        // shorthand-valid 页 expand 矩阵。
        assert_eq!(
            pairs("none"),
            vec![
                ("grid-template-areas", "none".to_string()),
                ("grid-template-rows", "none".to_string()),
                ("grid-template-columns", "none".to_string()),
                ("grid-lanes-direction", "column".to_string()),
            ]
        );
        assert_eq!(
            pairs("10px"),
            vec![
                ("grid-template-areas", "none".to_string()),
                ("grid-template-rows", "none".to_string()),
                ("grid-template-columns", "10px".to_string()),
                ("grid-lanes-direction", "column".to_string()),
            ]
        );
        assert_eq!(
            pairs("\"b a\" 20% 40% column"),
            vec![
                ("grid-template-areas", "\"b a\"".to_string()),
                ("grid-template-rows", "none".to_string()),
                ("grid-template-columns", "20% 40%".to_string()),
                ("grid-lanes-direction", "column".to_string()),
            ]
        );
        assert_eq!(
            pairs("\"b b a\" 1fr 2fr 3fr row"),
            vec![
                ("grid-template-areas", "\"b\" \"b\" \"a\"".to_string()),
                ("grid-template-rows", "1fr 2fr 3fr".to_string()),
                ("grid-template-columns", "none".to_string()),
                ("grid-lanes-direction", "row".to_string()),
            ]
        );
        // 组合方向案（valid 页 9F 回归钉）：轴取首 token，'row fill-reverse'
        // 整串比较恒 false 曾致轨道/areas 全落错轴。
        assert_eq!(
            pairs("\"b a\" 20% 40% row fill-reverse"),
            vec![
                ("grid-template-areas", "\"b\" \"a\"".to_string()),
                ("grid-template-rows", "20% 40%".to_string()),
                ("grid-template-columns", "none".to_string()),
                ("grid-lanes-direction", "row fill-reverse".to_string()),
            ]
        );
        assert_eq!(
            pairs("row track-reverse repeat(3, 1fr) \"a b b\""),
            vec![
                ("grid-template-areas", "\"a\" \"b\" \"b\"".to_string()),
                ("grid-template-rows", "repeat(3, 1fr)".to_string()),
                ("grid-template-columns", "none".to_string()),
                ("grid-lanes-direction", "row track-reverse".to_string()),
            ]
        );
        // 方向组保序存写序；normal 透传。
        assert_eq!(
            pairs("repeat(2, auto) row track-reverse fill-reverse")[3],
            ("grid-lanes-direction", "row track-reverse fill-reverse".to_string())
        );
        assert_eq!(
            pairs("\"b a\" 20% 40% normal")[3],
            ("grid-lanes-direction", "normal".to_string())
        );
        // 方向组与轨道组顺序任意。
        assert_eq!(pairs("row 10px 20px \"a b\""), pairs("\"a b\" 10px 20px row"));
        // normal ⇒ columns 轴。
        assert_eq!(pairs("normal 100px")[2], ("grid-template-columns", "100px".to_string()));
        assert_eq!(pairs("normal 100px")[1], ("grid-template-rows", "none".to_string()));
    }

    #[test]
    fn shorthand_invalid_matrix() {
        // shorthand-invalid 页钉死面。
        for v in [
            "\"a a\" 1fr row normal extra",
            "\"a a a\" \"b b b\" 1fr 1fr 1fr column normal",
            "row normal \"a a\" 1fr",
            "\"a a\" 1fr invalid normal",
            "10px reverse invalid",
            "fit-content(-10px)",
            "[] normal",
            "[] repeat(auto-fill, 10px) \"a\" row-reverse",
            "[one] 10px [two] [three]",
            "[auto] 1px",
            "20% 40% column, reverse",
            "none auto column-reverse reverse",
            "\"a a\" 1fr normal track-reverse fill-reverse",
            "repeat(auto-fill, 10px) row-reverse",
            "100px 100px column-reverse",
            "10px 20px \"a a\" \"b b\" row",
            "\"a\" \"b\" track-reverse fill-reverse row",
        ] {
            assert_eq!(grid_lanes_longhand_values(v), None, "should reject: {v}");
        }
    }

    #[test]
    fn shorthand_valid_interior_line_names() {
        // shorthand-computed 页 interior 线名组见证；轨道段原样透传。
        let pairs = grid_lanes_longhand_values("column \"a b\" [line1] 1fr [line2] 2fr").unwrap();
        assert_eq!(
            pairs[2],
            ("grid-template-columns", "[line1] 1fr [line2] 2fr".to_string())
        );
        assert_eq!(pairs[0], ("grid-template-areas", "\"a b\"".to_string()));
        // var() 值形不进本 parser（gate 上游拦），tokenizer 不炸即可。
        assert!(tokenize_grid_lanes_value("repeat(auto-fill, var(--size))").is_some());
    }

    #[test]
    fn areas_flatten_round_trip() {
        assert_eq!(grid_lanes_flatten_areas("\"b a\""), Some("\"b a\"".into()));
        assert_eq!(grid_lanes_flatten_areas("\"b\" \"b\" \"a\""), Some("\"b b a\"".into()));
        assert_eq!(grid_lanes_flatten_areas("\"a\" \"b\" \"c\""), Some("\"a b c\"".into()));
        assert_eq!(grid_lanes_flatten_areas("none"), None);
        assert_eq!(grid_lanes_flatten_areas("10px"), None);
        // 区串→areas→flatten 恒等（row 方向逐名展开读回单串）。
        let expanded = grid_lanes_areas_from_string("b b a", true);
        assert_eq!(grid_lanes_flatten_areas(&expanded), Some("\"b b a\"".into()));
    }
}
