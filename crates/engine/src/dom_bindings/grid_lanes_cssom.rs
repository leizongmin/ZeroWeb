//! CSS Grid Lanes 简写 CSSOM 读面（刀 GRID-LANES-REGISTER）。
//!
//! 写面展开单点在 style-system [`zero_style_system::property::parse_grid_lanes`]
//!（CSSOM 展开与级联展开共用）；本模块只承载读面重组（specified decl 域与
//! attr 域对偶 + gCS 域）与 direction computed canonical 桥——GTE
//!（GRID-TEMPLATE-EXPAND）grid_cssom 读面对偶结构。语料实证文法见
//! .acceptance/wptfyi-css/k341/gridlanes-g-l1-grammar.md。
//!
//! <https://drafts.csswg.org/css-grid-3/#grid-lanes-shorthand>

/// `grid-lanes` 简写 → 控四长手名单（shorthand-testcommon unrelated-longhands
/// 钉死：不含 grid-lanes-pack）。
pub(crate) fn grid_lanes_longhands(prop: &str) -> Option<&'static [&'static str]> {
    (prop == "grid-lanes").then_some(zero_style_system::property::GRID_LANES_SHORTHAND_LONGHANDS)
}

/// 写面展开门：简写名 + 非 var() + 非 css-wide（var()/全局关键字让位
/// canonical 原文存储——cascade 语义，GTE 同约）。
pub(crate) fn grid_lanes_expand_gate(prop: &str, value: &str) -> bool {
    let value = value.trim();
    prop == "grid-lanes"
        && !value.is_empty()
        && !value.contains("var(")
        && !["inherit", "initial", "unset", "revert", "revert-layer"]
            .iter()
            .any(|k| value.eq_ignore_ascii_case(k))
}

/// 写面展开：四长手 (名, 值) 对（文法单源 style-system）。
pub(crate) fn expand_grid_lanes_shorthand(prop: &str, value: &str) -> Option<Vec<(&'static str, String)>> {
    if !grid_lanes_expand_gate(prop, value) {
        return None;
    }
    zero_style_system::property::grid_lanes_longhand_values(value.trim())
}

/// 读面重组核心：四长手值 → `grid-lanes` canonical specified/computed 串
///（serialization 页双通道同形钉死）。
///
/// - 轨道 = direction 首 token 为 row ⇒ rows，column/normal ⇒ columns；
///   另轴不取。轨道 none/缺席且区串缺席 ⇒ 轨道段省略。
/// - 区串 = areas 行主序 flatten 恒单引号串（'"b" "a"' + row ⇒ '"b a"'）。
/// - 方向段恒在（'repeat(5, auto)' ⇒ 尾接 'column'；全空 ⇒ 'column'）；
///   **保序回读**（specified 序列化写入形——serialization 页
///   'column track-reverse fill-reverse' 原序钉）；canonical fill-first 形
///   仅 computed gCS 通道（computed_style 臂对字段先行 canonical 再传入）。
/// - 任一长手值 css-wide 关键字 → None（不可重组）；四值全缺 → None
///   （调用方回落空值语义——decl 域无简写含义，gCS 域另有初值兜底）。
/// - 独立 `calc(单项)` 轨道 token 解包（'calc(10px)' → '10px'，shorthand-valid
///   页钉死）；minmax/fit-content 内嵌 calc 保形。
pub(crate) fn reconstruct_grid_lanes_shorthand(
    areas: Option<&str>,
    rows: Option<&str>,
    columns: Option<&str>,
    direction: Option<&str>,
) -> Option<String> {
    const WIDE: [&str; 5] = ["inherit", "initial", "unset", "revert", "revert-layer"];
    let is_wide = |v: &str| WIDE.iter().any(|k| v.trim().eq_ignore_ascii_case(k));
    if [areas, rows, columns, direction].into_iter().flatten().any(is_wide) {
        return None;
    }
    if areas.is_none() && rows.is_none() && columns.is_none() && direction.is_none() {
        return None;
    }
    // direction 段保序回读（specified 语义——serialization 页
    // 'column track-reverse fill-reverse' 原序钉）；canonical 化（fill-first）
    // 仅 computed gCS 通道，由 computed_style 臂先行处理后传入。
    let dir_canonical = match direction.map(str::trim).filter(|s| !s.is_empty()) {
        Some(d) => d.to_string(),
        None => "column".to_string(),
    };
    // 轴 = canonical 串首 token（'row fill-reverse track-reverse' ≠ "row"，
    // 整串比较恒 false 取错轴——引擎 pin 抓出）。
    let row = dir_canonical.split_whitespace().next() == Some("row");
    let track = if row { rows } else { columns };
    let track = track
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"));
    let area_flat = areas.and_then(|a| zero_style_system::property::grid_lanes_flatten_areas(a.trim()));
    let mut parts: Vec<String> = Vec::new();
    if let Some(a) = area_flat {
        parts.push(a);
    }
    if let Some(t) = track {
        parts.push(simplify_grid_lanes_track(t));
    }
    parts.push(dir_canonical);
    Some(parts.join(" "))
}

/// 轨道段 token 级独立 calc(单项) 解包（'calc(10px)' → '10px'）；
/// 顶层含 +/- 运算的 calc 与内嵌 calc 保形（'calc(30% + 5px)'、
/// 'minmax(calc(30% + 5px), 200px)'、'fit-content(calc(0.5em + 10px))'）。
fn simplify_grid_lanes_track(track: &str) -> String {
    track
        .split_whitespace()
        .map(|token| {
            let Some(inner) = token.strip_prefix("calc(").and_then(|t| t.strip_suffix(')')) else {
                return token.to_string();
            };
            let inner = inner.trim();
            if calc_inner_is_single_term(inner) {
                inner.to_string()
            } else {
                token.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// calc 内文是否单项（无顶层二元 +/- 运算；前导符号单项 '-10px' 不算运算）。
fn calc_inner_is_single_term(inner: &str) -> bool {
    let mut depth = 0u32;
    let chars: Vec<char> = inner.chars().collect();
    for (idx, &ch) in chars.iter().enumerate() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            '+' | '-' if depth == 0 => {
                let prev = if idx == 0 { None } else { Some(chars[idx - 1]) };
                let unary = matches!(
                    (ch, prev),
                    ('-', None)
                        | ('-', Some('('))
                        | ('-', Some(' '))
                        | ('-', Some('+'))
                        | ('-', Some('-'))
                        | ('-', Some('*'))
                        | ('-', Some('/'))
                );
                if !unary {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

/// shim 读通道（`__zw_style_shorthand_reconstruct` grid-lanes 臂）：style
/// attribute 原文域重组（GTE [`crate::dom_bindings::css_style_declaration::
/// grid_template_reconstruct_from_style`] 对偶——声明串切分，同名末次出现
/// 覆盖，空值段 = 移除语义置缺席）。非 `grid-lanes` 名 / 不可重组返空串。
pub(crate) fn grid_lanes_reconstruct_from_style(raw: &str, prop: &str) -> String {
    if prop != "grid-lanes" {
        return String::new();
    }
    let mut areas = None;
    let mut rows = None;
    let mut columns = None;
    let mut direction = None;
    for seg in raw.split(';') {
        let Some(colon) = seg.find(':') else { continue };
        let name = seg[..colon].trim();
        let value = seg[colon + 1..].trim();
        if value.is_empty() {
            continue;
        }
        match name.to_ascii_lowercase().as_str() {
            "grid-template-areas" => areas = Some(value.to_string()),
            "grid-template-rows" => rows = Some(value.to_string()),
            "grid-template-columns" => columns = Some(value.to_string()),
            "grid-lanes-direction" => direction = Some(value.to_string()),
            _ => {}
        }
    }
    reconstruct_grid_lanes_shorthand(
        areas.as_deref(),
        rows.as_deref(),
        columns.as_deref(),
        direction.as_deref(),
    )
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recon(areas: &str, rows: &str, cols: &str, dir: &str) -> String {
        reconstruct_grid_lanes_shorthand(Some(areas), Some(rows), Some(cols), Some(dir)).unwrap()
    }

    #[test]
    fn reconstruct_axis_selection_and_omission() {
        // serialization 页矩阵：轴按 direction 动态选取。
        assert_eq!(recon("none", "10px 20px", "none", "row"), "10px 20px row");
        assert_eq!(recon("none", "10px 20px", "10% 20%", "row"), "10px 20px row");
        assert_eq!(
            recon("\"a a b\"", "none", "1fr 1fr 3fr", "column"),
            "\"a a b\" 1fr 1fr 3fr column"
        );
        assert_eq!(recon("\"b\" \"a\"", "20% 40%", "none", "row"), "\"b a\" 20% 40% row");
        // rows 设但 direction column ⇒ 取 cols（none）⇒ 轨道省略。
        assert_eq!(recon("none", "10px", "none", "column"), "column");
        // direction normal ⇒ 取 cols。
        assert_eq!(
            recon("\"a b\"", "repeat(2, 1fr)", "10px 20px", "normal"),
            "\"a b\" 10px 20px normal"
        );
        // 全空 ⇒ 'column'。
        assert_eq!(recon("none", "none", "none", "column"), "column");
    }

    #[test]
    fn reconstruct_direction_canonical_and_always_present() {
        // 方向段恒在 + 保序回读（specified 序列化写入形——serialization 页
        // 'column track-reverse fill-reverse' 原序钉；canonical fill-first
        // 仅 computed gCS 通道，见 computed_style 臂先行 canonical）。
        assert_eq!(recon("none", "none", "none", ""), "column");
        assert_eq!(
            recon(
                "none",
                "none",
                "fit-content(calc(0.5em + 10px))",
                "column track-reverse fill-reverse"
            ),
            "fit-content(calc(0.5em + 10px)) column track-reverse fill-reverse"
        );
        assert_eq!(
            recon(
                "none",
                "none",
                "fit-content(calc(0.5em + 10px))",
                "column fill-reverse track-reverse"
            ),
            "fit-content(calc(0.5em + 10px)) column fill-reverse track-reverse"
        );
        assert_eq!(
            recon(
                "\"a\" \"b\" \"c\"",
                "10% 20% 40%",
                "none",
                "row fill-reverse track-reverse"
            ),
            "\"a b c\" 10% 20% 40% row fill-reverse track-reverse"
        );
        // 方向换 normal 而旧轨道在另轴 ⇒ 轨道省略仅余 'normal'（serialization 页钉）。
        assert_eq!(recon("none", "100px", "none", "normal"), "normal");
        assert_eq!(recon("none", "none", "100px", "normal"), "100px normal");
    }

    #[test]
    fn reconstruct_absence_semantics() {
        // 四值全缺 → None（无简写含义）。
        assert_eq!(reconstruct_grid_lanes_shorthand(None, None, None, None), None);
        // 仅方向 → 'column' 补全形（部分缺省仍重组）。
        assert_eq!(
            reconstruct_grid_lanes_shorthand(None, None, None, Some("row")),
            Some("row".to_string())
        );
        // css-wide 任一 → None。
        assert_eq!(
            reconstruct_grid_lanes_shorthand(Some("inherit"), Some("10px"), None, None),
            None
        );
    }

    #[test]
    fn reconstruct_calc_simplification() {
        // 独立 calc(单项) 解包；运算/内嵌 calc 保形。
        assert_eq!(recon("\"a\"", "none", "calc(10px)", "column"), "\"a\" 10px column");
        assert_eq!(
            recon("none", "none", "minmax(calc(30% + 5px), 200px)", "column"),
            "minmax(calc(30% + 5px), 200px) column"
        );
        assert_eq!(
            recon("none", "none", "calc(20% + 10px)", "column"),
            "calc(20% + 10px) column"
        );
        assert_eq!(
            recon("none", "none", "calc(-0.5em + 10px)", "column"),
            "calc(-0.5em + 10px) column"
        );
        // 负单项 calc 解包（'-10px' 单项）。
        assert_eq!(recon("none", "none", "calc(-10px)", "column"), "-10px column");
    }

    #[test]
    fn from_style_attr_domain() {
        assert_eq!(
            grid_lanes_reconstruct_from_style(
                "grid-template-areas: \"b\" \"a\"; grid-template-rows: 20% 40%; grid-lanes-direction: row",
                "grid-lanes"
            ),
            "\"b a\" 20% 40% row"
        );
        // 同名末次覆盖 + 空值段缺席。
        assert_eq!(
            grid_lanes_reconstruct_from_style(
                "grid-template-columns: 10px; grid-lanes-direction: column; grid-template-columns: 20px",
                "grid-lanes"
            ),
            "20px column"
        );
        // 非 grid-lanes 名 / 不可重组 → 空串（shim 回落，CSSOM 无声明 = ""）。
        assert_eq!(
            grid_lanes_reconstruct_from_style("grid-template-columns: 10px", "grid-template-columns"),
            ""
        );
        assert_eq!(grid_lanes_reconstruct_from_style("color: red", "grid-lanes"), "");
    }

    #[test]
    fn expand_gate_matrix() {
        assert!(grid_lanes_expand_gate("grid-lanes", "row 100px"));
        assert!(!grid_lanes_expand_gate("grid-lanes", "repeat(auto-fill, var(--size))"));
        assert!(!grid_lanes_expand_gate("grid-lanes", "inherit"));
        assert!(!grid_lanes_expand_gate("grid-lanes", ""));
        assert!(!grid_lanes_expand_gate("grid-template", "10px"));
    }

    #[test]
    fn expand_pairs_via_style_system() {
        let expanded = expand_grid_lanes_shorthand("grid-lanes", "row 100px").unwrap();
        assert_eq!(
            expanded,
            vec![
                ("grid-template-areas", "none".to_string()),
                ("grid-template-rows", "100px".to_string()),
                ("grid-template-columns", "none".to_string()),
                ("grid-lanes-direction", "row".to_string()),
            ]
        );
        assert_eq!(expand_grid_lanes_shorthand("grid-lanes", "bogus bogus"), None);
    }
}
