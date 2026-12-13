//! CSSOM grid 家族声明值校验与 canonical 序列化（wptfyi-css DC-2 grid 批次 G1）。
//!
//! [`crate::dom_bindings::css_style_declaration`] 的 CSSOM 写入通道
//!（setProperty / named setter）在存储前经 [`canonicalize_grid_decl`] 分派：
//! grid 家族属性按 CSS Grid §3-§7 文法解析，非法值按 CSSOM 语义**丢弃声明**
//!（spec dom-cssstyledeclaration-setproperty：invalid value → declaration
//! ignored），合法值回写 canonical 串（等价于浏览器的 declared-value
//! serialization）。非 grid 属性不受影响（原样存储）。
//!
//! 刀 GRID-PLACE-EXPAND：grid-row / grid-column / grid-area 三 placement
//! 简写在 canonicalize 分派前先经 [`expand_placement_shorthand`] 展开落长手
//! 声明（css-grid-1 §8.3 reset 语义——简写名原样落盘形态使长手读恒空，
//! WPT css-grid/parsing 三页 0P 根因）；var() 与整值全局关键字仍走简写名
//! 存储（[`placement_expand_gate`]）。
//!
//! 为何不复用 style-system 解析器全部家族：`parse_grid_line` 不支持
//! `span <custom-ident>` / `span <integer> <custom-ident>` 形
//!（GridLineValue 无 span+ident 变体，style-system 侧挂账），而语料
//! grid-*-start/end 与 grid-column/row/area 合法锚依赖该形——line 文法在
//! 本模块本地实现（含 span-ident），track-list / auto-flow / areas 三面
//! 仍复用 style-system 公开解析器（形式覆盖经其单测与语料双向锚定）。
//!
//! https://drafts.csswg.org/css-grid-1/#grid-shorthand
//! https://drafts.csswg.org/css-grid-2/#typedef-grid-line

/// grid 家族属性 → canonical 串；非法值返 `None`（调用方丢弃声明）。
/// 非 grid 家族属性调用方不进本分派（原样存储）。
pub(crate) fn canonicalize_grid_decl(prop: &str, value: &str) -> Option<String> {
    let value = value.trim();
    // CSS 全局关键字（css-cascade-4 wide-keywords）任意属性合法，ASCII ci 匹配
    // canonical 小写存储；否则 `grid-template-columns: inherit` 会被文法误拒。
    if ["inherit", "initial", "unset", "revert", "revert-layer"]
        .iter()
        .any(|k| value.eq_ignore_ascii_case(k))
    {
        return Some(value.to_ascii_lowercase());
    }
    // css-variables-1 §3：值含 var() 的声明 parse 期恒有效（token stream 原文
    // 存储，computed-value 期替换后才按属性文法重验）——grid 文法校验器不识别
    // var 文法，先放行。css-typed-om 语料 'Can set grid-* to var() references'
    // 钉面（v5b 9,872P 基线，G1 门引入 -4 回退）。
    // https://drafts.csswg.org/css-variables-1/#using-variables
    if value.contains("var(") {
        return Some(value.to_string());
    }
    match prop {
        "grid-auto-flow" => canonicalize_auto_flow(value),
        "grid-template-columns" | "grid-template-rows" => {
            match zero_style_system::property::parse::parse_grid_template_track_list(value)? {
                None => Some("none".to_string()),
                Some(list) => Some(list),
            }
        }
        "grid-auto-columns" | "grid-auto-rows" => {
            zero_style_system::property::parse::parse_grid_auto_track_list(value)?
        }
        "grid-template-areas" => match zero_style_system::property::parse::parse_grid_template_areas_value(value)? {
            None => Some("none".to_string()),
            Some(areas) => Some(areas),
        },
        "grid-row-start" | "grid-row-end" | "grid-column-start" | "grid-column-end" => parse_grid_line_cssom(value),
        "grid-row" | "grid-column" => {
            let (start, end) = parse_grid_line_pair_cssom(value)?;
            Some(grid_line_pair_canonical(&start, &end))
        }
        "grid-area" => {
            let (rs, cs, re, ce) = parse_grid_area_cssom(value)?;
            Some(grid_area_canonical(&rs, &cs, &re, &ce))
        }
        _ => Some(value.to_string()),
    }
}

/// 该属性是否 grid 家族（决定 setter 是否丢弃非法声明）。
pub(crate) fn is_grid_family_prop(prop: &str) -> bool {
    matches!(
        prop,
        "grid-auto-flow"
            | "grid-template-columns"
            | "grid-template-rows"
            | "grid-auto-columns"
            | "grid-auto-rows"
            | "grid-template-areas"
            | "grid-row-start"
            | "grid-row-end"
            | "grid-column-start"
            | "grid-column-end"
            | "grid-row"
            | "grid-column"
            | "grid-area"
    )
}

/// grid-auto-flow canonical 序列化（CSS Grid §3.5.3 简写序列化：row 关键字
/// 仅在 dense 同书时被省略——`row dense` → `dense`，`column dense` 全保）。
fn canonicalize_auto_flow(value: &str) -> Option<String> {
    let flow = zero_style_system::property::parse::parse_grid_auto_flow(value)?;
    Some(match flow {
        zero_style_system::property::types::GridAutoFlowValue::Row => "row".to_string(),
        zero_style_system::property::types::GridAutoFlowValue::Column => "column".to_string(),
        zero_style_system::property::types::GridAutoFlowValue::RowDense => "dense".to_string(),
        zero_style_system::property::types::GridAutoFlowValue::ColumnDense => "column dense".to_string(),
    })
}

/// CSSOM grid line 文法（`<grid-line>`，CSS Grid §6.1——本模块本地版，含
/// style-system 未覆盖的 span+ident 与 `<integer> <ident>` 组合形）：
/// `auto` / `<integer>`(≠0) / `<custom-ident>` / `<integer> <custom-ident>`
/// （任意序）/ `[ span && [ <integer> || <custom-ident> ]? ]` 组合。
/// 关键字 ASCII 大小写不敏感（canonical 小写），custom-ident 保原大小写。
/// 0 行号非法；span 后整数须为正；ident 不含 `/`、非数字、非 auto/span。
fn parse_grid_line_cssom(value: &str) -> Option<String> {
    let line = parse_grid_line_token(value)?;
    Some(grid_line_canonical(&line))
}

#[derive(Debug, Clone, PartialEq)]
enum CssomGridLine {
    Auto,
    Line(i64),
    /// `<integer> <custom-ident>`（无 span），canonical "N name"。
    LineName(i64, String),
    /// `span` / `span <integer>` / `span <custom-ident>` /
    /// `span <integer> <custom-ident>`（canonical 保 span 前缀）。
    Span(Option<i64>, Option<String>),
    Name(String),
}

fn grid_line_canonical(line: &CssomGridLine) -> String {
    match line {
        CssomGridLine::Auto => "auto".to_string(),
        CssomGridLine::Line(n) => n.to_string(),
        CssomGridLine::LineName(n, name) => format!("{n} {name}"),
        CssomGridLine::Span(count, name) => match (count, name) {
            (None, None) => "span".to_string(),
            (Some(c), None) => format!("span {c}"),
            (None, Some(n)) => format!("span {n}"),
            // <integer> 1 携带 <custom-ident> 时冗余省略（'span 1 two' →
            // 'span two'——css-grid-2 <grid-line> 串化语料锚，WPT
            // grid-column/area-shorthand 期望形；无 name 时 'span 1' 保留）。
            (Some(1), Some(n)) => format!("span {n}"),
            (Some(c), Some(n)) => format!("span {c} {n}"),
        },
        CssomGridLine::Name(n) => n.clone(),
    }
}

/// `<custom-ident>` 校验（grid-line 语境：排除 auto/span 关键字、数字开头、
/// 可解析为数值的 token 与 `/`）。
fn grid_line_custom_ident(token: &str) -> Option<String> {
    if token.eq_ignore_ascii_case("auto")
        || token.eq_ignore_ascii_case("span")
        // CSS 全局关键字非 <custom-ident>（grid-area 'auto / initial' 等组合形
        // invalid 矩阵；整值关键字由 canonicalize_grid_decl 置顶臂先截）。
        || [
            "initial",
            "inherit",
            "unset",
            "revert",
            "revert-layer",
            "default",
        ]
        .iter()
        .any(|k| token.eq_ignore_ascii_case(k))
        // 引号串非 ident（"'string'" / '"1st"' invalid 形）。
        || token.starts_with(['\'', '"'])
        // '+' / '.' 不能起头 ident（'+-3' 非法数值字面量不落 ident 槽）；
        // '-' 后接数字为 number token 形（'-1st'）。'-'/'--' 起头且后接非数字
        // 仍按 ident 受理（'-a-'、'--a' 合法锚）。
        || token.starts_with(['+', '.'])
        || (token.starts_with('-') && token.as_bytes().get(1).is_some_and(|b| b.is_ascii_digit()))
        || token.parse::<f64>().is_ok()
        || token.starts_with(|c: char| c.is_ascii_digit())
        || token.contains('/')
    {
        return None;
    }
    Some(token.to_string())
}

/// 单 `<grid-line>` 解析（CSS Grid §6.1）。
fn parse_grid_line_token(value: &str) -> Option<CssomGridLine> {
    let tokens: Vec<&str> = value.trim().split_ascii_whitespace().collect();
    match tokens.as_slice() {
        [] => None,
        [t] => {
            if t.eq_ignore_ascii_case("auto") {
                return Some(CssomGridLine::Auto);
            }
            if t.eq_ignore_ascii_case("span") {
                // span 单独非法：[ span && [<integer> || <custom-ident>] ] 要求
                // int/ident 至少一项（'span' / 'sPaN' invalid 矩阵）。
                return None;
            }
            if let Ok(n) = t.parse::<i64>() {
                return (n != 0).then_some(CssomGridLine::Line(n));
            }
            grid_line_custom_ident(t).map(CssomGridLine::Name)
        }
        [first, ..] => {
            // span && [<integer> || <custom-ident>]（css-grid-2 §grid-line：&&
            // 组合无序约束——span 可居任意位，'5 somegridarea span' 形，WPT
            // css-typed-om grid-start-end 页）。
            let span_first = first.eq_ignore_ascii_case("span");
            let span_at = if span_first {
                None
            } else {
                tokens.iter().position(|t| t.eq_ignore_ascii_case("span"))
            };
            let span = span_first || span_at.is_some();
            if !span && first.eq_ignore_ascii_case("auto") {
                return None;
            }
            // span 不得夹于 int/ident 之间（'2 span first' / 'first span 1'
            // invalid 矩阵）；居首 'span 2 first'、居尾 '2 i span' /
            // '5 somegridarea span' 受理。
            if tokens.len() == 3 && span_at == Some(1) {
                return None;
            }
            // 去 span 位后的余 token 序（span-first 时去首 token，等价原 rest）。
            let others: Vec<&str> = tokens
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != 0 || !span_first)
                .filter(|(i, _)| Some(*i) != span_at)
                .map(|(_, t)| *t)
                .collect();
            match others.as_slice() {
                [t] if span => {
                    if let Ok(n) = t.parse::<i64>() {
                        return (n > 0).then_some(CssomGridLine::Span(Some(n), None));
                    }
                    grid_line_custom_ident(t).map(|n| CssomGridLine::Span(None, Some(n)))
                }
                // `[ <integer> || <custom-ident> ]`（任意序，canonical N name）。
                [a, b] => {
                    let int_a = a.parse::<i64>().ok().filter(|&n| n != 0);
                    let int_b = b.parse::<i64>().ok().filter(|&n| n != 0);
                    let (n, name) = match (int_a, int_b) {
                        (Some(n), None) => (n, grid_line_custom_ident(b)?),
                        (None, Some(n)) => (n, grid_line_custom_ident(a)?),
                        _ => return None,
                    };
                    if span {
                        (n > 0).then_some(CssomGridLine::Span(Some(n), Some(name)))
                    } else {
                        Some(CssomGridLine::LineName(n, name))
                    }
                }
                _ => None,
            }
        }
    }
}

/// 顶层 `/` 切分（grid-line token 内不含 `/`，直接 split 即顶层）。
fn split_slash_components(value: &str) -> impl Iterator<Item = &str> {
    value.split('/').map(str::trim)
}

/// grid-column / grid-row 简写：`(start, end)`；无 `/` 时 end=auto。
/// canonical 序列化最小化（computed_style.rs Chromium oracle 同口径）：
/// start==end → 单值；end==auto 且 start 非 Name → 单值 start；否则 `start / end`。
fn parse_grid_line_pair_cssom(value: &str) -> Option<(CssomGridLine, CssomGridLine)> {
    let mut components = split_slash_components(value);
    let start = parse_grid_line_token(components.next()?)?;
    let end = match components.next() {
        Some(rest) => {
            if components.next().is_some() {
                return None;
            }
            parse_grid_line_token(rest)?
        }
        // 无斜杠缺省端（css-grid-1 §8.3 grid-column/row）：start 为裸
        // <custom-ident> 时 end 复制该 ident（'last' → 两端 'last'），否则 auto。
        None => match &start {
            CssomGridLine::Name(n) => CssomGridLine::Name(n.clone()),
            _ => CssomGridLine::Auto,
        },
    };
    Some((start, end))
}

fn grid_line_pair_canonical(start: &CssomGridLine, end: &CssomGridLine) -> String {
    let s = grid_line_canonical(start);
    let e = grid_line_canonical(end);
    if s == e || (matches!(end, CssomGridLine::Auto) && !matches!(start, CssomGridLine::Name(_))) {
        s
    } else {
        format!("{s} / {e}")
    }
}

/// grid-area 简写：1-4 个 `/` 分量，序 rs / cs / re / ce。缺省分量按
/// CSS Grid §7.4 填充：缺 end 以对应 start 的 custom-ident 填（其余
/// auto）；缺 column-start 以 row-start 的 custom-ident 填。
fn parse_grid_area_cssom(value: &str) -> Option<(CssomGridLine, CssomGridLine, CssomGridLine, CssomGridLine)> {
    let parts: Vec<&str> = split_slash_components(value).collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let mut lines: Vec<CssomGridLine> = Vec::with_capacity(4);
    for part in &parts {
        lines.push(parse_grid_line_token(part)?);
    }
    while lines.len() < 4 {
        // 填充源：cs←rs、re←rs、ce←cs。
        let fill_from = match lines.len() {
            1 | 2 => 0,
            3 => 1,
            _ => break,
        };
        lines.push(match &lines[fill_from] {
            CssomGridLine::Name(n) => CssomGridLine::Name(n.clone()),
            _ => CssomGridLine::Auto,
        });
    }
    Some((lines[0].clone(), lines[1].clone(), lines[2].clone(), lines[3].clone()))
}

/// grid-area canonical（rs / cs / re / ce 序，尾部最小化）：ce==cs|auto 可
/// 弃，re==rs|auto 可弃，cs==auto|rs 可弃（语料锚 `1 / 2` → `1 / 2`、
/// `a / b / c / d` 全保、`auto` → `auto`）。
fn grid_area_canonical(rs: &CssomGridLine, cs: &CssomGridLine, re: &CssomGridLine, ce: &CssomGridLine) -> String {
    let end_droppable = |end: &CssomGridLine, start: &CssomGridLine| end == start || matches!(end, CssomGridLine::Auto);
    let keep = if !end_droppable(ce, cs) {
        4
    } else if !end_droppable(re, rs) {
        3
    } else if matches!(cs, CssomGridLine::Auto) || cs == rs {
        1
    } else {
        2
    };
    match keep {
        1 => grid_line_canonical(rs),
        2 => format!("{} / {}", grid_line_canonical(rs), grid_line_canonical(cs)),
        n => [rs, cs, re, ce][..n]
            .iter()
            .map(|l| grid_line_canonical(l))
            .collect::<Vec<_>>()
            .join(" / "),
    }
}

/// grid placement 简写（grid-row / grid-column / grid-area）所控长手名单
///（css-grid-1 §8.3 reset 语义：空值复位 / 展开让位共享名单）。
/// https://drafts.csswg.org/css-grid-1/#placement-shorthands
pub(crate) fn placement_longhands(prop: &str) -> Option<&'static [&'static str]> {
    match prop {
        "grid-row" => Some(&["grid-row-start", "grid-row-end"]),
        "grid-column" => Some(&["grid-column-start", "grid-column-end"]),
        "grid-area" => Some(&["grid-row-start", "grid-column-start", "grid-row-end", "grid-column-end"]),
        _ => None,
    }
}

/// 简写展开臂门：三 placement 简写且值非 var() 引用、非整值 CSS 全局关键字
///（cascade 语义下简写名声明保留——canonicalize_grid_decl 置顶臂同口径；
/// var() parse 期恒有效、替换期才展开，css-typed-om var() 钉面）。
pub(crate) fn placement_expand_gate(prop: &str, value: &str) -> bool {
    placement_longhands(prop).is_some()
        && !value.contains("var(")
        && !["inherit", "initial", "unset", "revert", "revert-layer"]
            .iter()
            .any(|k| value.eq_ignore_ascii_case(k))
}

/// placement 简写展开为长手 `(prop, canonical 串)` 对。非法值返 `None`（调用方
/// 丢弃声明）。分量 canonical 与长手写面同源（[`grid_line_canonical`]）。
pub(crate) fn expand_placement_shorthand(prop: &str, value: &str) -> Option<Vec<(&'static str, String)>> {
    match prop {
        "grid-row" | "grid-column" => {
            let (start, end) = parse_grid_line_pair_cssom(value)?;
            let (start_prop, end_prop) = if prop == "grid-row" {
                ("grid-row-start", "grid-row-end")
            } else {
                ("grid-column-start", "grid-column-end")
            };
            Some(vec![
                (start_prop, grid_line_canonical(&start)),
                (end_prop, grid_line_canonical(&end)),
            ])
        }
        "grid-area" => {
            let (rs, cs, re, ce) = parse_grid_area_cssom(value)?;
            Some(vec![
                ("grid-row-start", grid_line_canonical(&rs)),
                ("grid-column-start", grid_line_canonical(&cs)),
                ("grid-row-end", grid_line_canonical(&re)),
                ("grid-column-end", grid_line_canonical(&ce)),
            ])
        }
        _ => None,
    }
}

/// placement 简写读重组：从名单长手 canonical 串重组简写 specified 串（css-grid-1
/// §8.3 简写 serialization——[`grid_line_pair_canonical`] / [`grid_area_canonical`]
/// 最小化形）。任一长手缺席/非法返 `None`（调用方回落空值语义）。
pub(crate) fn reconstruct_placement_shorthand(prop: &str, longhands: &[Option<&str>]) -> Option<String> {
    let slot = |i: usize| -> Option<&str> { longhands.get(i).copied().flatten() };
    match prop {
        "grid-row" | "grid-column" => {
            let rs = parse_grid_line_token(slot(0)?)?;
            let re = parse_grid_line_token(slot(1)?)?;
            Some(grid_line_pair_canonical(&rs, &re))
        }
        "grid-area" => {
            let rs = parse_grid_line_token(slot(0)?)?;
            let cs = parse_grid_line_token(slot(1)?)?;
            let re = parse_grid_line_token(slot(2)?)?;
            let ce = parse_grid_line_token(slot(3)?)?;
            Some(grid_area_canonical(&rs, &cs, &re, &ce))
        }
        _ => None,
    }
}

/// `in` 检查用 supported property 名单（CSSOM supported property names 的
/// 引擎支持面）。grid 家族全量 + 核心 box/typography/color 常用簇——语料
/// `prop in el.style` 动态检查按此应答；未列属性（冷门新特性）暂 `false`
/// （与缺 query 回调时的全 false 相比已是收窄缺口，扩面按语料驱动追加）。
pub(crate) const SUPPORTED_STYLE_PROPS: &[&str] = &[
    // grid 家族（本批次校验+序列化面）
    "grid-auto-flow",
    "grid-template-columns",
    "grid-template-rows",
    "grid-auto-columns",
    "grid-auto-rows",
    "grid-template-areas",
    "grid-template",
    "grid-row-start",
    "grid-row-end",
    "grid-column-start",
    "grid-column-end",
    "grid-row",
    "grid-column",
    "grid-area",
    // 核心簇（语料 in-style 动态检查实测面：grid-layout-properties 等页）
    "display",
    "position",
    "color",
    "opacity",
    "visibility",
    "overflow",
    "z-index",
    "width",
    "height",
    "min-width",
    "min-height",
    "max-width",
    "max-height",
    "margin",
    "margin-top",
    "margin-right",
    "margin-bottom",
    "margin-left",
    "padding",
    "padding-top",
    "padding-right",
    "padding-bottom",
    "padding-left",
    "border",
    "border-width",
    "border-style",
    "border-color",
    "background",
    "background-color",
    "background-image",
    "font",
    "font-family",
    "font-size",
    "font-weight",
    "font-style",
    "line-height",
    "letter-spacing",
    "text-align",
    "text-decoration",
    "text-transform",
    "white-space",
    "vertical-align",
    "flex",
    "flex-direction",
    "flex-wrap",
    "flex-grow",
    "flex-shrink",
    "flex-basis",
    "justify-content",
    "align-items",
    "align-self",
    "align-content",
    "gap",
    "row-gap",
    "column-gap",
    "top",
    "right",
    "bottom",
    "left",
    "inset",
    "float",
    "clear",
    "content",
    "cursor",
    "transform",
    "transition",
    "animation",
    "box-sizing",
    // 刀 CLR：clip-rule 注册（style-system known_properties 同批）——
    // css-conditional/js/CSS-supports-CSSStyleDeclaration 每 prop 断言
    // `CSS.supports(prop,'inherit') === (camelCase in styledecl)`，probe 通道
    // 翻真后本清单必须同步列名，否则该页 clip-rule 两子测（camel/dashed）
    // 新增假红。语料驱动扩面（本清单头部注释口径）。
    "clip-rule",
];

#[cfg(test)]
mod tests {
    use super::*;

    // css-variables-1 §3：值含 var() 的声明 parse 期恒有效（G1 门曾误拒，
    // css-typed-om 'Can set grid-* to var() references' 钉面 -4 回退）。
    // https://drafts.csswg.org/css-variables-1/#using-variables
    #[test]
    fn test_grid_decl_var_reference_accepted_at_parse_time() {
        for prop in [
            "grid-auto-flow",
            "grid-template-columns",
            "grid-template-rows",
            "grid-template-areas",
            "grid-row-start",
            "grid-area",
        ] {
            assert_eq!(
                canonicalize_grid_decl(prop, "var(--A)").as_deref(),
                Some("var(--A)"),
                "var() reference must be accepted for {prop}"
            );
        }
        // CSS-wide keyword 臂不回退；非 var 非法值仍拒（声明忽略语义保持）。
        assert_eq!(
            canonicalize_grid_decl("grid-auto-flow", "INHERIT").as_deref(),
            Some("inherit")
        );
        assert_eq!(canonicalize_grid_decl("grid-auto-flow", "nonsense"), None);
    }

    // 刀 TO-GRID（css-grid-2 §grid-line）：span && [<integer> || <custom-ident>]
    // 的 && 组合无序约束——span 可居任意位（WPT css-typed-om grid-start-end 页
    // '5 somegridarea span' 形）。
    #[test]
    fn test_grid_line_span_any_order_canonical() {
        assert_eq!(
            canonicalize_grid_decl("grid-row-start", "5 somegridarea span").as_deref(),
            Some("span 5 somegridarea")
        );
        assert_eq!(
            canonicalize_grid_decl("grid-row-end", "somegridarea span").as_deref(),
            Some("span somegridarea")
        );
        assert_eq!(
            canonicalize_grid_decl("grid-column-start", "span 3").as_deref(),
            Some("span 3")
        );
        assert_eq!(
            canonicalize_grid_decl("grid-column-end", "3 somegridarea").as_deref(),
            Some("3 somegridarea")
        );
        // 双整数 / 双 span / 非法 ident 恒拒。
        assert_eq!(canonicalize_grid_decl("grid-row-start", "span 2 3"), None);
        assert_eq!(canonicalize_grid_decl("grid-row-start", "span span"), None);
        assert_eq!(canonicalize_grid_decl("grid-row-start", "5 2 span"), None);
    }

    // 刀 GRID-PLACE-EXPAND（css-grid-1 §8.3 placement 简写）：CSSOM 写面展开
    // 落长手 + 分量 canonical。语料锚 = WPT css-grid/parsing grid-row/column/
    // area-shorthand 三页期望矩阵（无斜杠缺省端裸 ident 复制、span 1 冗余
    // 省略、area 缺省填充、middle-span / 引号 / 全局关键字拒绝）。
    // https://drafts.csswg.org/css-grid-1/#placement-shorthands
    #[test]
    fn test_placement_shorthand_expand_matrix() {
        assert_eq!(
            expand_placement_shorthand("grid-row", "last"),
            Some(vec![
                ("grid-row-start", "last".to_string()),
                ("grid-row-end", "last".to_string())
            ])
        );
        assert_eq!(
            expand_placement_shorthand("grid-row", "10"),
            Some(vec![
                ("grid-row-start", "10".to_string()),
                ("grid-row-end", "auto".to_string())
            ])
        );
        assert_eq!(
            expand_placement_shorthand("grid-column", "span 1 two / four 3 span"),
            Some(vec![
                ("grid-column-start", "span two".to_string()),
                ("grid-column-end", "span 3 four".to_string()),
            ])
        );
        assert_eq!(
            expand_placement_shorthand("grid-area", "a / b / c"),
            Some(vec![
                ("grid-row-start", "a".to_string()),
                ("grid-column-start", "b".to_string()),
                ("grid-row-end", "c".to_string()),
                ("grid-column-end", "b".to_string()),
            ])
        );
        assert_eq!(
            expand_placement_shorthand("grid-area", "+90 -a- / 2 i span"),
            Some(vec![
                ("grid-row-start", "90 -a-".to_string()),
                ("grid-column-start", "span 2 i".to_string()),
                ("grid-row-end", "auto".to_string()),
                ("grid-column-end", "auto".to_string()),
            ])
        );
        // 拒面：middle-span / 裸 span / 引号串 / 全局关键字组合形 / 空分量。
        assert_eq!(expand_placement_shorthand("grid-row", "2 span first"), None);
        assert_eq!(expand_placement_shorthand("grid-row", "first span 1 / last"), None);
        assert_eq!(expand_placement_shorthand("grid-row", "span / span"), None);
        assert_eq!(expand_placement_shorthand("grid-area", "'s'"), None);
        assert_eq!(expand_placement_shorthand("grid-area", "auto / initial"), None);
        assert_eq!(expand_placement_shorthand("grid-row", "5 /"), None);
        // 展开臂门：var() 与整值全局关键字让位（cascade 语义简写名保留）。
        assert!(!placement_expand_gate("grid-row", "var(--A)"));
        assert!(!placement_expand_gate("grid-area", "inherit"));
        assert!(placement_expand_gate("grid-area", "auto"));
        // 长手写面 canonical 同源：span 1 + ident 冗余省略。
        assert_eq!(
            canonicalize_grid_decl("grid-row-start", "span 1 two").as_deref(),
            Some("span two")
        );
    }

    // 刀 GRID-PLACE-EXPAND 读面：placement 简写读重组（css-grid-1 §8.3 简写
    // serialization 最小化——等值塌缩单值 / 缺省端省略；valid 页
    // getPropertyValue 断言通道）。任一长手缺席恒 None（回落空值语义）。
    #[test]
    fn test_placement_shorthand_reconstruct() {
        assert_eq!(
            reconstruct_placement_shorthand("grid-row", &[Some("auto"), Some("auto")]).as_deref(),
            Some("auto")
        );
        assert_eq!(
            reconstruct_placement_shorthand("grid-row", &[Some("10"), Some("auto")]).as_deref(),
            Some("10")
        );
        assert_eq!(
            reconstruct_placement_shorthand("grid-row", &[Some("one"), Some("2")]).as_deref(),
            Some("one / 2")
        );
        assert_eq!(
            reconstruct_placement_shorthand("grid-area", &[Some("a"), Some("b"), Some("c"), Some("b")]).as_deref(),
            Some("a / b / c")
        );
        assert_eq!(
            reconstruct_placement_shorthand("grid-area", &[Some("auto"), Some("auto"), Some("auto"), Some("auto")])
                .as_deref(),
            Some("auto")
        );
        assert_eq!(reconstruct_placement_shorthand("grid-row", &[Some("10"), None]), None);
        assert_eq!(
            reconstruct_placement_shorthand("grid-area", &[Some("a"), Some("b"), Some("c"), None]),
            None
        );
    }

    // 刀 TO-GRID face B（css-grid-2 §track-breadth）：负 <length-percentage> 与
    // calc() 在 CSSOM 写面 parse 期接受（used/computed 期钳制；WPT typed-om
    // grid-template-columns-rows / grid-auto-columns-rows 页负长/负百分/calc
    // 形，声明面期望保留）。<flex> 负值恒拒；line-name 组合不回退。
    #[test]
    fn test_grid_track_negative_and_calc_accepted() {
        assert_eq!(
            canonicalize_grid_decl("grid-template-columns", "-3.14em").as_deref(),
            Some("-3.14em")
        );
        assert_eq!(
            canonicalize_grid_decl("grid-template-rows", "-3.14%").as_deref(),
            Some("-3.14%")
        );
        assert_eq!(
            canonicalize_grid_decl("grid-auto-columns", "calc(0px + 0em)").as_deref(),
            Some("calc(0px + 0em)")
        );
        assert_eq!(
            canonicalize_grid_decl("grid-auto-rows", "calc(0% + 0%)").as_deref(),
            Some("calc(0% + 0%)")
        );
        assert_eq!(
            canonicalize_grid_decl("grid-template-columns", "100px -3.14em").as_deref(),
            Some("100px -3.14em")
        );
        // <flex> 负值恒拒；混型 calc / 病态 token 恒拒。
        assert_eq!(canonicalize_grid_decl("grid-template-columns", "-3.14fr"), None);
        assert_eq!(
            canonicalize_grid_decl("grid-template-columns", "calc(10deg + 1turn)"),
            None
        );
        assert_eq!(canonicalize_grid_decl("grid-template-columns", "calc(nonsense)"), None);
        assert_eq!(
            canonicalize_grid_decl("grid-template-columns", "[linename1] 100px [linename2 linename3]").as_deref(),
            Some("[linename1] 100px [linename2 linename3]")
        );
    }
}
