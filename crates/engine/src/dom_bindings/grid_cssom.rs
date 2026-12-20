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
        "grid" | "grid-template" => {
            // 简写名声明（gate 让位面——展开臂已先取走合法展开值，此处仅收
            // var()/CSS-wide 透传 + 文法核验保形拒非法）。
            if parse_template_parts(value, prop == "grid").is_some() {
                Some(value.to_string())
            } else {
                None
            }
        }
        // 刀 GRID-LANES-REGISTER：grid-lanes 简写名声明（gate 让位面同上——
        // var()/CSS-wide 已在函数顶放行，此处仅收 gate 让位透传 + 文法核验拒
        // 非法）。四长手值为 style-system 展开单点产出的 canonical 形。
        "grid-lanes" => {
            if zero_style_system::property::grid_lanes_longhand_values(value).is_some() {
                Some(value.to_string())
            } else {
                None
            }
        }
        "grid-lanes-direction" => zero_style_system::property::parse_grid_lanes_direction(value),
        "grid-lanes-pack" => zero_style_system::property::parse_grid_lanes_pack(value),
        "fit-tolerance" | "flow-tolerance" => zero_style_system::property::parse_grid_lanes_tolerance(value),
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
        "grid"
            | "grid-template"
            | "grid-auto-flow"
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
            // 刀 GRID-LANES-REGISTER：CSS Grid Lanes 属性族。
            | "grid-lanes"
            | "grid-lanes-direction"
            | "grid-lanes-pack"
            | "fit-tolerance"
            | "flow-tolerance"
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
    /// 整数槽函数形（calc/min/max/clamp，css-values-4；canonical 已按槽语义化
    /// 简）＋可选 custom-ident（`calc(1.1) -a-` fn+ident 形）。
    LineFn(String, Option<String>),
    /// `span` / `span <integer>` / `span <custom-ident>` /
    /// `span <integer> <custom-ident>`（canonical 保 span 前缀）。
    Span(Option<i64>, Option<String>),
    /// `span` + 整数槽函数形（'span calc(-1)'／'span min(-1, 6)'）＋可选 ident。
    SpanFn(String, Option<String>),
    Name(String),
}

fn grid_line_canonical(line: &CssomGridLine) -> String {
    use zero_style_system::property::grid_line::grid_ident_escape;
    match line {
        CssomGridLine::Auto => "auto".to_string(),
        CssomGridLine::Line(n) => n.to_string(),
        CssomGridLine::LineName(n, name) => format!("{n} {}", grid_ident_escape(name)),
        CssomGridLine::LineFn(c, name) => match name {
            Some(n) => format!("{c} {}", grid_ident_escape(n)),
            None => c.clone(),
        },
        CssomGridLine::Span(count, name) => match (count, name) {
            (None, None) => "span".to_string(),
            (Some(c), None) => format!("span {c}"),
            (None, Some(n)) => format!("span {}", grid_ident_escape(n)),
            // <integer> 1 携带 <custom-ident> 时冗余省略（'span 1 two' →
            // 'span two'——css-grid-2 <grid-line> 串化语料锚，WPT
            // grid-column/area-shorthand 期望形；无 name 时 'span 1' 保留）。
            (Some(1), Some(n)) => format!("span {}", grid_ident_escape(n)),
            (Some(c), Some(n)) => format!("span {c} {}", grid_ident_escape(n)),
        },
        CssomGridLine::SpanFn(c, name) => match name {
            None => format!("span {c}"),
            Some(n) => format!("span {c} {}", grid_ident_escape(n)),
        },
        CssomGridLine::Name(n) => grid_ident_escape(n),
    }
}

/// `<custom-ident>` 校验（grid-line 语境：排除 auto/span 关键字、数字开头、
/// 可解析为数值的 token、`/` 与函数 token）。返回解析值（转义已解码——
/// `\31 st`/`\31st` → `"1st"`，css-syntax §consume-escaped-code-point）。
fn grid_line_custom_ident(token: &str) -> Option<String> {
    use zero_style_system::property::grid_line::grid_ident_unescape;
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
        // 函数 token（calc(...) 等）非 ident（刀 k38356r2：整数槽函数形
        // 走专用槽位分支，不再落 ident 兜底）。
        || token.contains('(')
    {
        return None;
    }
    Some(grid_ident_unescape(token))
}

/// 单 `<grid-line>` 解析（CSS Grid §6.1）。
fn parse_grid_line_token(value: &str) -> Option<CssomGridLine> {
    use zero_style_system::property::grid_line::{grid_integer_slot_fn, grid_line_raw_tokens};
    let tokens = grid_line_raw_tokens(value);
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
            // 整数槽函数形单 token（'calc(1.1)'，canonical 按位置槽语义化简）。
            if let Some(f) = grid_integer_slot_fn(t, false) {
                return Some(CssomGridLine::LineFn(f.canonical, None));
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
            let others: Vec<&String> = tokens
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != 0 || !span_first)
                .filter(|(i, _)| Some(*i) != span_at)
                .map(|(_, t)| t)
                .collect();
            match others.as_slice() {
                [t] if span => {
                    if let Ok(n) = t.parse::<i64>() {
                        return (n > 0).then_some(CssomGridLine::Span(Some(n), None));
                    }
                    // span 整数槽函数形（'span calc(-1)'／'span min(-1, 6)'，
                    // canonical 按 span 槽语义化简）。
                    if let Some(f) = grid_integer_slot_fn(t, true) {
                        return Some(CssomGridLine::SpanFn(f.canonical, None));
                    }
                    grid_line_custom_ident(t).map(|n| CssomGridLine::Span(None, Some(n)))
                }
                // `[ <integer> || <custom-ident> ]`（任意序，canonical N name；
                // 整数含函数形，css-values-4 calc in `<integer>`）。
                [a, b] => {
                    let int_a = a.parse::<i64>().ok().filter(|&n| n != 0);
                    let int_b = b.parse::<i64>().ok().filter(|&n| n != 0);
                    let fn_a = grid_integer_slot_fn(a, span);
                    let fn_b = grid_integer_slot_fn(b, span);
                    // 统一（canonical 文本、裸写整数值、ident）三重；ident 必需。
                    let (int_text, int_val, name) = match (int_a, int_b, fn_a, fn_b) {
                        (Some(n), _, _, _) => (n.to_string(), Some(n), grid_line_custom_ident(b)?),
                        (_, Some(n), _, _) => (n.to_string(), Some(n), grid_line_custom_ident(a)?),
                        (None, None, Some(f), None) => {
                            let v = f.canonical.parse::<i64>().ok();
                            (f.canonical, v, grid_line_custom_ident(b)?)
                        }
                        (None, None, None, Some(f)) => {
                            let v = f.canonical.parse::<i64>().ok();
                            (f.canonical, v, grid_line_custom_ident(a)?)
                        }
                        _ => return None,
                    };
                    if span {
                        match int_val {
                            // ≥1 落 Span；负 plain int 恒拒（span 整数为正）。
                            Some(c) if c > 0 => Some(CssomGridLine::Span(Some(c), Some(name))),
                            None => Some(CssomGridLine::SpanFn(int_text, Some(name))),
                            _ => None,
                        }
                    } else {
                        match int_val {
                            // 位置槽整数非零（'calc(0) i' 恒拒）。
                            Some(c) if c != 0 => Some(CssomGridLine::LineName(c, name)),
                            None => Some(CssomGridLine::LineFn(int_text, Some(name))),
                            _ => None,
                        }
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
    // 端槽可弃判据与 [`grid_area_canonical`] 同源（弃后重解析同值，dadedb9a2
    // 同族回环判据）：端==start 且为 Name 可弃（§7.4 单值填充复制 Name）；端为
    // auto 仅 start 非 Name 可弃。整数/span 等值端不可按串值相等塌缩——
    // `grid-row: 2 / 2` 曾塌缩 `2`，重解析端落 auto 值变且读面重组短于
    // Chromium 简写序列化形（end≠auto 必保）。
    let end_droppable = (end == start && matches!(end, CssomGridLine::Name(_)))
        || (matches!(end, CssomGridLine::Auto) && !matches!(start, CssomGridLine::Name(_)));
    if end_droppable { s } else { format!("{s} / {e}") }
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

/// grid-area canonical（rs / cs / re / ce 序，尾部最小化）。端槽可弃当且仅当
/// 弃后重解析同值：css-grid-1 §7.4 单值填充规则——缺省端填 auto、唯 Name 端
/// 复制对应 start，故端==start 且为 Name 可弃；端为 auto 须对应 start 非 Name
/// 才可弃（Name start 会把缺省端复制成 start，`a / b / auto` 弃尾成 `a / b`
/// 重解析 re=a 漂移）；整数/span 等值端（`1 / 1`、`2 / 2 / 2 / 2`）不可塌缩为
/// 裸 start（重解析 cs/re 落 auto 值变——曾按 cs==rs 无条件塌缩
/// `1 / 1`→`1`，写面 normalize→expand 链非幂等：expand 按单值文法把
/// column-start 折 auto，动态 `style.gridArea` 定位丢列（WPT
/// positioned-grid-descendants 族 offsetX 全红根因））。
/// https://drafts.csswg.org/css-grid-1/#placement-shorthands
fn grid_area_canonical(rs: &CssomGridLine, cs: &CssomGridLine, re: &CssomGridLine, ce: &CssomGridLine) -> String {
    let end_droppable = |end: &CssomGridLine, start: &CssomGridLine| {
        end == start && matches!(end, CssomGridLine::Name(_))
            || (matches!(end, CssomGridLine::Auto) && !matches!(start, CssomGridLine::Name(_)))
    };
    let cs_droppable = matches!(cs, CssomGridLine::Auto) && !matches!(rs, CssomGridLine::Name(_))
        || (matches!(cs, CssomGridLine::Name(_)) && cs == rs);
    let keep = if !end_droppable(ce, cs) {
        4
    } else if !end_droppable(re, rs) {
        3
    } else if cs_droppable {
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
    // CSS Grid Lanes 属性族（刀 GRID-LANES-REGISTER）
    "grid-lanes",
    "grid-lanes-direction",
    "grid-lanes-pack",
    "fit-tolerance",
    "flow-tolerance",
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

/// grid / grid-template 简写所控长手名单（css-grid-1 §7.3/§7.6 reset 语义：
/// `grid-template` 控 template 三长手，`grid` 另控 auto 三长手；`grid: none`
/// 全六复位）。
/// https://drafts.csswg.org/css-grid-1/#grid-template-shorthand
/// https://drafts.csswg.org/css-grid-1/#grid-shorthand
pub(crate) fn grid_template_longhands(prop: &str) -> Option<&'static [&'static str]> {
    match prop {
        "grid-template" => Some(&["grid-template-areas", "grid-template-rows", "grid-template-columns"]),
        "grid" => Some(&[
            "grid-template-areas",
            "grid-template-rows",
            "grid-template-columns",
            "grid-auto-flow",
            "grid-auto-rows",
            "grid-auto-columns",
        ]),
        _ => None,
    }
}

/// grid/grid-template 简写展开臂门：值非 var() 引用、非整值 CSS 全局关键字
///（[`placement_expand_gate`] 同口径——cascade 语义下简写名声明保留，
/// var() parse 期恒有效）。
pub(crate) fn grid_template_expand_gate(prop: &str, value: &str) -> bool {
    grid_template_longhands(prop).is_some()
        && !value.contains("var(")
        && !["inherit", "initial", "unset", "revert", "revert-layer"]
            .iter()
            .any(|k| value.eq_ignore_ascii_case(k))
}

/// 简写值词元：行名组 `[...]`（组内可空格）、区串 `"..."`（可含空格）、
/// 其余 word（函数形 `repeat(...)`/`minmax(...)` 整体一词元）。引号/括号外
/// 空白切分；括号/引号不配平返 `None`。空组 `[]` 合法词元（语料
/// `[] "a" [] [] "b"` 形——canonical 化时丢组）。
#[derive(Debug, PartialEq, Clone)]
enum TemplateTok {
    Names(String),
    Str(String),
    Word(String),
}

fn tokenize_template_value(value: &str) -> Option<Vec<TemplateTok>> {
    let mut toks = Vec::new();
    let mut cur = String::new();
    let mut depth = 0u32;
    let mut names = false;
    let mut quote: Option<char> = None;
    for ch in value.chars() {
        if let Some(q) = quote {
            if ch == q {
                // 闭合引号不入词元（Str 存内文）。
                toks.push(TemplateTok::Str(std::mem::take(&mut cur)));
                quote = None;
            } else {
                cur.push(ch);
            }
            continue;
        }
        match ch {
            '"' | '\'' if !names && depth == 0 => {
                if !cur.is_empty() {
                    return None;
                }
                quote = Some(ch);
            }
            '[' if !names && depth == 0 => {
                if !cur.is_empty() {
                    return None;
                }
                names = true;
            }
            ']' if names && depth == 0 => {
                names = false;
                toks.push(TemplateTok::Names(std::mem::take(&mut cur)));
            }
            ']' => return None,
            '(' => {
                depth += 1;
                cur.push(ch);
            }
            ')' => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
                cur.push(ch);
            }
            c if c.is_whitespace() && depth == 0 && !names => {
                if !cur.is_empty() {
                    toks.push(TemplateTok::Word(std::mem::take(&mut cur)));
                }
            }
            c => {
                if names && (c == '"' || c == '\'') {
                    return None;
                }
                cur.push(c);
            }
        }
    }
    if names || quote.is_some() {
        return None;
    }
    if !cur.is_empty() {
        toks.push(TemplateTok::Word(cur));
    }
    Some(toks)
}

/// 顶层 `/` 切分（引号/行名组/括号内 `/` 不计）。
fn split_template_slash(value: &str) -> Option<(String, String)> {
    let mut depth = 0u32;
    let mut names = false;
    let mut quote: Option<char> = None;
    for (idx, ch) in value.char_indices() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' if !names && depth == 0 => quote = Some(ch),
            '[' if !names && depth == 0 => names = true,
            ']' if names => names = false,
            '(' if !names => depth += 1,
            ')' if !names => depth = depth.saturating_sub(1),
            '/' if !names && depth == 0 => {
                let left = value[..idx].trim();
                let right = value[idx + 1..].trim();
                if left.is_empty() || right.is_empty() {
                    return None;
                }
                return Some((left.to_string(), right.to_string()));
            }
            _ => {}
        }
    }
    None
}

/// 零值长度词元 canonical 化：`0` / `0.0` / `-0` 等零值 <length> → `0px`
///（CSSOM 长度 canonical 单位——语料锚 `grid-template: "a" / 0` → `"a" / 0px`）。
/// 非零值或非长度词元保形。刀 k369 CSSTEXT-SER size 家族展开共用本站
///（`min-size: 0` → `0px` 语料锚 min-size-valid 页同形）。
pub(crate) fn canonical_zero_length_token(token: &str) -> String {
    let t = token.trim();
    let digits = t.strip_prefix('+').or(t.strip_prefix('-')).unwrap_or(t);
    if digits.parse::<f64>().is_ok_and(|n| n == 0.0) && zero_css_parser::values::parse_length(t).is_some() {
        return "0px".to_string();
    }
    t.to_string()
}

/// track-list 分量 canonical 化（template 形斜杠两侧 / auto 行列）：词元级
/// 重拼（零值长度折 `0px`），整值合法性单源 style-system
/// [`zero_style_system::property::parse::parse_grid_template_track_list`]。
/// 返 `Some(None)` = 合法 `none`。
fn canonical_track_component(value: &str, allow_none: bool) -> Option<Option<String>> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return allow_none.then_some(None);
    }
    // 词元级重拼（空行名组 `[]` 弃——语料 `none / [] 0px` → `none / 0px`；
    // 零值长度折 `0px`；行名组保 `[..]` 形）后以整值合法性单源 style-system
    // 解析器终验（style-system 词法面拒空组——`[] 10px []` 语料 valid 形，
    // 校验跑在弃空组后的串上）。
    let list = tokenize_template_value(value)?
        .iter()
        .filter(|t| !matches!(t, TemplateTok::Names(n) if n.is_empty()))
        .map(|tok| match tok {
            TemplateTok::Names(n) => format!("[{n}]"),
            TemplateTok::Word(w) => canonical_zero_length_token(w),
            TemplateTok::Str(_) => String::new(),
        })
        .collect::<Vec<_>>()
        .join(" ");
    let parsed = zero_style_system::property::parse::parse_grid_template_track_list(&list)?;
    parsed.as_ref()?; // 内层 none 形已先行分支，此处不可达（防御保留拒形）
    Some(Some(list))
}

/// grid/grid-template 值语法树（展开与读重组共享分量形态；canonical 串已
/// 经分量解析器归一）。
struct TemplateParts {
    /// `None` = none；`Some` = canonical 区串（`"a" "b"` 形）。
    areas: Option<String>,
    rows: String,
    cols: String,
    flow: String,
    arows: String,
    acols: String,
}

/// 区串行数（canonical 形 `\"..\" \"..\"` 引号对计数）。
fn area_row_count(areas: &str) -> usize {
    areas.matches('"').count() / 2
}

/// track-list 轨数（行名组不计；`none` = 0）。
fn track_count(list: &str) -> usize {
    if list.eq_ignore_ascii_case("none") {
        return 0;
    }
    tokenize_template_value(list)
        .map(|toks| toks.iter().filter(|t| !matches!(t, TemplateTok::Names(_))).count())
        .unwrap_or(0)
}

/// 区串行行名组与轨道尺寸提取（canonical rows 串形：`[n] s [n] s [n]`）。
/// 返 `(边界行名组, 尺寸)`；边界 0..=N 共 N+1 组（长手写面 `[a] [b] 10px`
/// 连续组并一组——语料 valid `"a" [a] [b] "b"` → `[a b]` 同规则），尺寸 N 个
///（组/尺寸数不匹配返 `None` 交调用方拒）。
fn split_rows_boundaries(rows: &str) -> Option<(Vec<Vec<String>>, Vec<String>)> {
    let toks = tokenize_template_value(rows)?;
    let mut boundaries: Vec<Vec<String>> = vec![Vec::new()];
    let mut sizes: Vec<String> = Vec::new();
    for tok in &toks {
        match tok {
            TemplateTok::Names(n) => {
                if !n.is_empty() {
                    boundaries.last_mut()?.push(n.clone());
                }
            }
            TemplateTok::Word(w) => {
                sizes.push(w.clone());
                boundaries.push(Vec::new());
            }
            TemplateTok::Str(_) => return None,
        }
    }
    (boundaries.len() == sizes.len() + 1).then_some((boundaries, sizes))
}

/// 区串形（areas-form）解析：`[ <line-names>? <string> <track-size>? <line-names>? ]+`
/// 结构 + 行名组合法性（起组 ≤1、行间 ≤2、尾组 ≤1——语料 invalid 矩阵
/// `[] [] "a"` / `"a" [a] [a]` 拒、`"a" [a] [a] "b"` 并组收）。行尺寸逐词元
/// 过 track-size 文法（`none` / `repeat()` 拒——§7.3 区串形尺寸为
/// `<track-size>` 非 track-list）。返 `(区串 canonical, rows 串 canonical)`。
fn parse_template_areas_form(value: &str) -> Option<(String, String)> {
    let toks = tokenize_template_value(value)?;
    let mut strings: Vec<String> = Vec::new();
    let mut sizes: Vec<String> = Vec::new();
    // boundary[i] = 行 i 前的行名组串（相邻 post+pre 已并组；i = 0..=N）
    let mut boundaries: Vec<Vec<String>> = vec![Vec::new()];
    let mut idx = 0usize;
    // 起始至多一组行名（`[] [] "a"` 拒；空组弃）。
    if let Some(TemplateTok::Names(n)) = toks.first() {
        if !n.is_empty() {
            boundaries[0].push(n.clone());
        }
        idx = 1;
    }
    while idx < toks.len() {
        let Some(TemplateTok::Str(s)) = toks.get(idx) else {
            return None; // 每行必须以区串起
        };
        strings.push(s.clone());
        idx += 1;
        // 尺寸至多一个、紧跟区串（`none` / `repeat()` 拒——§7.3 区串形尺寸为
        // `<track-size>` 非 track-list）。
        if let Some(TemplateTok::Word(w)) = toks.get(idx) {
            if w.eq_ignore_ascii_case("none") || w.contains("repeat(") {
                return None;
            }
            let Some(Some(c)) = canonical_track_component(w, false) else {
                return None;
            };
            sizes.push(c);
            idx += 1;
        } else {
            sizes.push("auto".to_string());
        }
        // 行尾新边界组：本行 post 组 + 下行 pre 组同归一组，行间至多两组
        //（语料 `"a" [a] [a] "b"` 并组收、`"a" [a] [a]` 尾双组拒）。
        boundaries.push(Vec::new());
        let mut trailing = 0usize;
        while let Some(TemplateTok::Names(n)) = toks.get(idx) {
            if trailing >= 2 {
                return None;
            }
            if trailing == 1 && !matches!(toks.get(idx + 1), Some(TemplateTok::Str(_))) {
                return None; // 第二组后必须紧跟下一行区串
            }
            if !n.is_empty() {
                boundaries.last_mut()?.push(n.clone());
            }
            trailing += 1;
            idx += 1;
        }
    }
    // 区串 canonical 单源 style-system 区串解析（矩形校验 + 引号形）。
    let joined = strings.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(" ");
    let areas = zero_style_system::property::parse::parse_grid_template_areas_value(&joined)??;
    // rows 串：边界行名组 + 尺寸交错；全组已并组形，track-list 解析只作
    // 终验（尺寸逐个已过文法，此处恒过——防御分支保留）。
    let mut parts: Vec<String> = Vec::new();
    for i in 0..sizes.len() {
        if !boundaries[i].is_empty() {
            parts.push(format!("[{}]", boundaries[i].join(" ")));
        }
        parts.push(sizes[i].clone());
    }
    if let Some(last) = boundaries.get(sizes.len())
        && !last.is_empty()
    {
        parts.push(format!("[{}]", last.join(" ")));
    }
    let rows = if parts.is_empty() {
        String::new()
    } else {
        let s = zero_style_system::property::parse::parse_grid_template_track_list(&parts.join(" "))??;
        canonicalize_rows_zero(&s)
    };
    Some((areas, rows))
}

/// track-list 串零值长度词元 canonical 化（`0` → `0px`；tokenize-rejoin 形，
/// 行名组保形）。
fn canonicalize_rows_zero(list: &str) -> String {
    tokenize_template_value(list)
        .map(|toks| {
            toks.iter()
                .filter(|t| !matches!(t, TemplateTok::Names(n) if n.is_empty()))
                .map(|tok| match tok {
                    TemplateTok::Names(n) => format!("[{n}]"),
                    TemplateTok::Word(w) => canonical_zero_length_token(w),
                    TemplateTok::Str(_) => String::new(),
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_else(|| list.to_string())
}

/// grid / grid-template 简写值解析为分量形态（css-grid-1 §7.3/§7.6 文法，
/// 语料实证形）：
/// `none`；`rows / cols`（template 形——斜杠两侧全 track-list 文法，
/// `none` 收）；区串形（含 `"` 的侧 = 区串 + 行名组 + 行尺寸，斜杠右侧为
/// explicit-track-list——`none`/`repeat()` 拒）；`grid` 另收 auto-flow 两形
///（`rows / auto-flow [dense] [acols]` 列向 / `auto-flow [dense] [arows] / cols`
/// 行向——`auto-flow`/`dense` 词序任意，canonical 归 `auto-flow [dense]`）。
/// 裸 track-list（无斜杠无区串）拒（`10px` / `[a] 10px` 语料 invalid 形）。
fn parse_template_parts(value: &str, is_grid: bool) -> Option<TemplateParts> {
    let initial = TemplateParts {
        areas: None,
        rows: "none".to_string(),
        cols: "none".to_string(),
        flow: "row".to_string(),
        arows: "auto".to_string(),
        acols: "auto".to_string(),
    };
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return Some(initial);
    }
    let (left, right) = match split_template_slash(value) {
        Some(pair) => pair,
        None => {
            // 无斜杠：区串形（裸 track-list 拒）。
            let has_str = tokenize_template_value(value)?
                .iter()
                .any(|t| matches!(t, TemplateTok::Str(_)));
            if !has_str {
                return None;
            }
            let (areas, rows) = parse_template_areas_form(value)?;
            return Some(TemplateParts {
                areas: Some(areas),
                rows,
                ..initial
            });
        }
    };
    // 斜杠形：判哪侧含区串。
    let left_toks = tokenize_template_value(&left)?;
    let right_toks = tokenize_template_value(&right)?;
    let left_has_str = left_toks.iter().any(|t| matches!(t, TemplateTok::Str(_)));
    let right_has_str = right_toks.iter().any(|t| matches!(t, TemplateTok::Str(_)));
    if left_has_str {
        // 区串形 + 斜杠 cols（explicit-track-list：none/repeat 拒、词元无区串）。
        if right_has_str {
            return None;
        }
        let cols = parse_explicit_track_list(&right)?;
        let (areas, rows) = parse_template_areas_form(&left)?;
        return Some(TemplateParts {
            areas: Some(areas),
            rows,
            cols,
            ..initial
        });
    }
    if right_has_str {
        return None; // template/auto-flow 形右侧不得含区串（`none / "a"` 拒）
    }
    // auto-flow 形（grid 专属）：`auto-flow` / `dense` 词元任意序起头侧。
    let is_flow_side = |toks: &[TemplateTok]| -> Option<(bool, usize)> {
        // 返 (dense?, auto-flow 词元后尺寸词元起位)
        let flow_at = toks
            .iter()
            .position(|t| matches!(t, TemplateTok::Word(w) if w.eq_ignore_ascii_case("auto-flow")))?;
        let mut idx = flow_at + 1;
        let mut dense = false;
        if let Some(TemplateTok::Word(w)) = toks.get(idx)
            && w.eq_ignore_ascii_case("dense")
        {
            dense = true;
            idx += 1;
        }
        // auto-flow 前不得有其他词元（`dense auto-flow` 形：dense 居前——
        // && 组合任意序，语料 `dense auto-flow 1fr / 100px` 收）。
        if flow_at > 1 || (flow_at == 1 && !matches!(&toks[0], TemplateTok::Word(w) if w.eq_ignore_ascii_case("dense")))
        {
            return None;
        }
        if flow_at == 1 {
            dense = true;
            idx = 2;
        }
        Some((dense, idx))
    };
    if is_grid && let Some((dense, size_at)) = is_flow_side(&left_toks) {
        // 行向形：auto-flow [dense] [arows] / cols。
        let arows = auto_track_component(&left_toks, size_at)?;
        let cols = canonical_track_component(&right, true)?
            .map(|s| canonicalize_rows_zero(&s))
            .unwrap_or_else(|| "none".to_string());
        return Some(TemplateParts {
            flow: if dense { "dense".to_string() } else { "row".to_string() },
            arows,
            cols,
            ..initial
        });
    }
    if is_grid && let Some((dense, size_at)) = is_flow_side(&right_toks) {
        // 列向形：rows / auto-flow [dense] [acols]。
        let rows = canonical_track_component(&left, true)?
            .map(|s| canonicalize_rows_zero(&s))
            .unwrap_or_else(|| "none".to_string());
        let acols = auto_track_component(&right_toks, size_at)?;
        return Some(TemplateParts {
            flow: if dense {
                "column dense".to_string()
            } else {
                "column".to_string()
            },
            rows,
            acols,
            ..initial
        });
    }
    // template 形：rows / cols（双侧全 track-list 文法）。
    let rows = canonical_track_component(&left, true)?
        .map(|s| canonicalize_rows_zero(&s))
        .unwrap_or_else(|| "none".to_string());
    let cols = canonical_track_component(&right, true)?
        .map(|s| canonicalize_rows_zero(&s))
        .unwrap_or_else(|| "none".to_string());
    Some(TemplateParts { rows, cols, ..initial })
}

/// auto-track-list 分量（auto-flow 形尾段）：词元全 Word（行名组/区串拒——
/// auto list 无行名文法，style-system 解析同拒），整值合法性单源
/// [`zero_style_system::property::parse::parse_grid_auto_track_list`]，词元级
/// 零值折 `0px`；空段 = `auto`（缺省）。
fn auto_track_component(toks: &[TemplateTok], start: usize) -> Option<String> {
    let mut words: Vec<&str> = Vec::new();
    for t in &toks[start..] {
        match t {
            TemplateTok::Word(w) => words.push(w.as_str()),
            _ => return None,
        }
    }
    if words.is_empty() {
        return Some("auto".to_string());
    }
    zero_style_system::property::parse::parse_grid_auto_track_list(&words.join(" "))?
        .map(|s| canonicalize_rows_zero(&s))
}

/// explicit-track-list（区串形斜杠右侧）：`none`/`repeat()` 拒、≥1 轨
///（css-grid-1 §7.3 —— 区串形斜杠右侧无 none 形，语料 `"a" / none` 拒）。
fn parse_explicit_track_list(value: &str) -> Option<String> {
    if value.eq_ignore_ascii_case("none") {
        return None;
    }
    let toks = tokenize_template_value(value)?;
    if toks
        .iter()
        .any(|t| matches!(t, TemplateTok::Word(w) if w.contains("repeat(")))
    {
        return None;
    }
    let mut words: Vec<String> = Vec::new();
    for t in &toks {
        match t {
            TemplateTok::Names(n) if !n.is_empty() => words.push(format!("[{n}]")),
            TemplateTok::Names(_) => {}
            TemplateTok::Word(w) => words.push(canonical_zero_length_token(w)),
            TemplateTok::Str(_) => return None,
        }
    }
    let joined = words.join(" ");
    let c = zero_style_system::property::parse::parse_grid_template_track_list(&joined)??;
    let c = canonicalize_rows_zero(&c);
    (track_count(&c) > 0).then_some(c)
}

/// grid / grid-template 简写展开为长手 `(prop, canonical 串)` 对。非法值返
/// `None`（调用方丢弃声明）。分量 canonical 与长手写面同源（track-list /
/// 区串 / auto-flow 三解析器 + 零值长度折 `0px`）。
pub(crate) fn expand_grid_template_shorthand(prop: &str, value: &str) -> Option<Vec<(&'static str, String)>> {
    let is_grid = prop == "grid";
    if !is_grid && prop != "grid-template" {
        return None;
    }
    let parts = parse_template_parts(value, is_grid)?;
    let mut out = vec![
        (
            "grid-template-areas",
            parts.areas.clone().unwrap_or_else(|| "none".to_string()),
        ),
        ("grid-template-rows", parts.rows.clone()),
        ("grid-template-columns", parts.cols.clone()),
    ];
    if is_grid {
        out.push(("grid-auto-flow", parts.flow.clone()));
        out.push(("grid-auto-rows", parts.arows.clone()));
        out.push(("grid-auto-columns", parts.acols.clone()));
    }
    Some(out)
}

/// grid / grid-template 简写读重组（specified 串 serialization——Chromium
/// round-trip 口径，语料 serialization/valid 两页钉形）：
/// - 前提门：名单长手全在声明内（CSSOM 简写序列化——`grid-template:*` 单设后
///   `style.grid` 恒空串；`grid` 自设后六长手全在 → 可串 `none`）。
/// - 区串非 none：行数与 rows 轨数等才可串（失配 → `None` 空串语义）——
///   串形 `[names] "row" [size]...`，`auto` 行尺寸逐行省（语料 `"a" auto` →
///   `"a"`、`"a" 10px` → `"a" 10px`）；cols 非 none 时 ` / cols` 尾缀。
/// - 区串 none：rows/cols 全 none → `none`；否则 `rows / cols`（none 分量
///   保形——`none / [a] 0px`）。
/// - `grid` 分型：flow=row ∧ arows=auto ∧ acols=auto → template 形；flow=column
///   系 → `rows / auto-flow [dense] [acols]`（cols 非 none / arows 非 auto
///   不可串——serialization 页 `grid-auto-rows: 3px` 形空串钉）；其余 →
///   `auto-flow [dense] [arows] / cols`（rows 非 none / acols 非 auto 不可串）。
/// - 任一长手值 CSS-wide 关键字 → `None`（`grid-auto-flow: inherit` 形空串钉）。
pub(crate) fn reconstruct_grid_template_shorthand(prop: &str, vals: &[Option<&str>]) -> Option<String> {
    let longhands = grid_template_longhands(prop)?;
    // 名单长手全在（声明域缺席 = None）——序列化前提门。
    let slot = |name: &str| -> Option<&str> {
        longhands
            .iter()
            .position(|l| *l == name)
            .and_then(|i| vals.get(i).copied().flatten())
    };
    let (areas, rows, cols) = (
        slot("grid-template-areas")?,
        slot("grid-template-rows")?,
        slot("grid-template-columns")?,
    );
    let is_css_wide = |v: &str| {
        ["inherit", "initial", "unset", "revert", "revert-layer"]
            .iter()
            .any(|k| v.eq_ignore_ascii_case(k))
    };
    if [areas, rows, cols].iter().copied().any(is_css_wide) {
        return None;
    }
    let template_form = |areas: &str, rows: &str, cols: &str| -> Option<String> {
        if areas != "none" {
            let n = area_row_count(areas);
            if rows == "none" {
                return None; // rows none = 0 轨，区串 ≥1 行恒失配
            }
            let (names, sizes) = split_rows_boundaries(rows)?;
            if sizes.len() != n {
                return None;
            }
            let mut parts: Vec<String> = Vec::new();
            let mut row_strings = Vec::new();
            // 区串行拆词（canonical `"a" "b"` 形引号对）。
            let mut segs = areas.split('"');
            segs.next(); // 首空段
            while let Some(inner) = segs.next() {
                row_strings.push(inner.to_string());
                segs.next(); // 行间空段
            }
            for (i, size) in sizes.iter().enumerate() {
                if let Some(g) = names.get(i).filter(|g| !g.is_empty()) {
                    parts.push(format!("[{}]", g.join(" ")));
                }
                parts.push(format!("\"{}\"", row_strings.get(i)?));
                // 行尺寸 `auto` 逐行省（语料 `"a" auto` → `"a"`；非 auto 保形）。
                if !size.eq_ignore_ascii_case("auto") {
                    parts.push(size.clone());
                }
            }
            if let Some(g) = names.get(n).filter(|g| !g.is_empty()) {
                parts.push(format!("[{}]", g.join(" ")));
            }
            if cols != "none" {
                parts.push("/".to_string());
                parts.push(cols.to_string());
            }
            return Some(parts.join(" "));
        }
        if rows == "none" && cols == "none" {
            return Some("none".to_string());
        }
        Some(format!("{rows} / {cols}"))
    };
    if prop == "grid-template" {
        return template_form(areas, rows, cols);
    }
    // grid：分型（auto 三手亦须在声明内——前提门同 template 三手）。
    let flow = slot("grid-auto-flow")?;
    let arows = slot("grid-auto-rows")?;
    let acols = slot("grid-auto-columns")?;
    if [flow, arows, acols].iter().copied().any(is_css_wide) {
        return None;
    }
    if flow == "row" && arows == "auto" && acols == "auto" {
        return template_form(areas, rows, cols);
    }
    if areas != "none" {
        return None; // 区串形仅 template 分型可串（flow/auto 非初值 → 空串语义）
    }
    if flow == "column" || flow == "column dense" {
        // 列向形：rows / auto-flow [dense] [acols]——cols 非 none（round-trip
        // 失真，serialization 页 `grid: 30px 40px / 50px 60px; flow: column` → ''）
        // 或 arows 非 auto（`grid: 1px / auto-flow 2px; grid-auto-rows: 3px`
        // → ''）不可串。
        if cols != "none" || arows != "auto" {
            return None;
        }
        let mut s = format!("{rows} / auto-flow");
        if flow == "column dense" {
            s.push_str(" dense");
        }
        if acols != "auto" {
            s.push(' ');
            s.push_str(acols);
        }
        return Some(s);
    }
    // 行向形（flow=row [dense]）：auto-flow [dense] [arows] / cols——rows 非
    // none（serialization 页 `grid: auto-flow 1px / none; grid-template-rows: 3px`
    // → ''）或 acols 非 auto（`grid: auto-flow 1px / 2px; grid-auto-columns: 3px`
    // → ''）不可串。
    if rows != "none" || acols != "auto" {
        return None;
    }
    let mut s = String::from("auto-flow");
    if flow == "dense" {
        s.push_str(" dense");
    }
    if arows != "auto" {
        s.push(' ');
        s.push_str(arows);
    }
    s.push_str(" / ");
    s.push_str(cols);
    Some(s)
}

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
        // 等值端塌缩界定（css-grid-1 §7.4 单值填充回环——整数/span 端不可弃，
        // 重解析落 auto 值变；Name 端单值复制语义仍塌缩）。写面 normalize→expand
        // 链幂等性前提（expand 值参恒 canonical）。
        assert_eq!(canonicalize_grid_decl("grid-area", "1 / 1").as_deref(), Some("1 / 1"));
        assert_eq!(
            canonicalize_grid_decl("grid-area", "2 / 2 / 2 / 2").as_deref(),
            Some("2 / 2 / 2 / 2")
        );
        assert_eq!(canonicalize_grid_decl("grid-area", "a / a").as_deref(), Some("a"));
        assert_eq!(
            reconstruct_placement_shorthand("grid-area", &[Some("1"), Some("1"), Some("auto"), Some("auto")])
                .as_deref(),
            Some("1 / 1")
        );
        // 端=auto 且对应 start 为 Name 不可弃（单值填充复制 Name——弃后重解析
        // re 漂移 auto→start）。
        assert_eq!(
            reconstruct_placement_shorthand("grid-area", &[Some("a"), Some("b"), Some("auto"), Some("b")]).as_deref(),
            Some("a / b / auto")
        );
        // cs=auto 且 rs 为 Name 同理不可弃（cs 槽镜像——`a / auto / a` 曾塌缩
        // `a`，重解析 cs 被复制成 a 漂移；收紧后弃 re 落 `a / auto` 回环精确）。
        assert_eq!(
            canonicalize_grid_decl("grid-area", "a / auto / a").as_deref(),
            Some("a / auto")
        );
        // grid-row/column pair 回环钉测（判据与 grid-area 同源）：整数/span 等值端
        // 保双值（`2 / 2` 塌缩 `2` 重解析端落 auto 值变，且读面重组短于 Chromium
        // end≠auto 必保形）；裸 Name 单值填充复制端仍塌缩；Name start + auto 端
        // 不可弃（复制漂移）。
        assert_eq!(canonicalize_grid_decl("grid-row", "2 / 2").as_deref(), Some("2 / 2"));
        assert_eq!(canonicalize_grid_decl("grid-row", "2").as_deref(), Some("2"));
        assert_eq!(canonicalize_grid_decl("grid-column", "a").as_deref(), Some("a"));
        assert_eq!(
            canonicalize_grid_decl("grid-column", "a / auto").as_deref(),
            Some("a / auto")
        );
        assert_eq!(
            canonicalize_grid_decl("grid-row", "span 1 / span 1").as_deref(),
            Some("span 1 / span 1")
        );
        assert_eq!(
            reconstruct_placement_shorthand("grid-row", &[Some("2"), Some("2")]).as_deref(),
            Some("2 / 2")
        );
        assert_eq!(
            reconstruct_placement_shorthand("grid-row", &[Some("2"), Some("auto")]).as_deref(),
            Some("2")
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

    // ==== 刀 GRID-TEMPLATE-EXPAND（css-grid-1 §7.3/§7.6）钉面 ====
    // 语料锚：css-grid/parsing grid-shorthand-valid / grid-shorthand-invalid /
    // grid-shorthand-serialization / grid-template-shorthand-* 五页。

    /// 六长手槽 vals 构造（槽位名对齐 [`grid_template_longhands`]）。
    fn tvals<'a>(pairs: &[(&'a str, &'a str)]) -> Vec<Option<&'a str>> {
        let all = [
            "grid-template-areas",
            "grid-template-rows",
            "grid-template-columns",
            "grid-auto-flow",
            "grid-auto-rows",
            "grid-auto-columns",
        ];
        all.iter()
            .map(|l| pairs.iter().find(|(n, _)| *n == *l).map(|(_, v)| *v))
            .collect()
    }

    fn exp_pairs(expanded: Option<Vec<(&'static str, String)>>) -> Vec<(String, String)> {
        expanded
            .unwrap_or_default()
            .into_iter()
            .map(|(p, v)| (p.to_string(), v))
            .collect()
    }

    fn ev(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(p, v)| ((*p).to_string(), (*v).to_string()))
            .collect()
    }

    #[test]
    fn test_grid_template_expand_valid_forms() {
        // none / template 形（语料 grid-shorthand-valid 17-24 行钉形）。
        assert_eq!(
            exp_pairs(expand_grid_template_shorthand("grid", "none")),
            ev(&[
                ("grid-template-areas", "none"),
                ("grid-template-rows", "none"),
                ("grid-template-columns", "none"),
                ("grid-auto-flow", "row"),
                ("grid-auto-rows", "auto"),
                ("grid-auto-columns", "auto")
            ])
        );
        assert_eq!(
            exp_pairs(expand_grid_template_shorthand("grid", "none / [a] 0px")),
            ev(&[
                ("grid-template-areas", "none"),
                ("grid-template-rows", "none"),
                ("grid-template-columns", "[a] 0px"),
                ("grid-auto-flow", "row"),
                ("grid-auto-rows", "auto"),
                ("grid-auto-columns", "auto")
            ])
        );
        // 空行名组弃（语料 `[] 10px [] / [] auto []` → `10px / auto`）。
        assert_eq!(
            exp_pairs(expand_grid_template_shorthand("grid", "[] 10px [] / [] auto []")),
            ev(&[
                ("grid-template-areas", "none"),
                ("grid-template-rows", "10px"),
                ("grid-template-columns", "auto"),
                ("grid-auto-flow", "row"),
                ("grid-auto-rows", "auto"),
                ("grid-auto-columns", "auto")
            ])
        );
        // 区串形：行名组并组 + 缺省行尺寸补 auto（语料 `"a" [a] [a] "b" 10px`
        // → `"a" [a a] "b" 10px`；rows 长手 auto 保形——serialization 页 rows
        // 长手 `[header-top] auto ...` 钉形）。
        assert_eq!(
            exp_pairs(expand_grid_template_shorthand("grid", "\"a\" [a] [a] \"b\" 10px")),
            ev(&[
                ("grid-template-areas", "\"a\" \"b\""),
                ("grid-template-rows", "auto [a a] 10px"),
                ("grid-template-columns", "none"),
                ("grid-auto-flow", "row"),
                ("grid-auto-rows", "auto"),
                ("grid-auto-columns", "auto")
            ])
        );
        // 零值长度折 0px（语料 `"a" / 0` → `"a" / 0px`）。
        assert_eq!(
            exp_pairs(expand_grid_template_shorthand("grid", "\"a\" / 0")),
            ev(&[
                ("grid-template-areas", "\"a\""),
                ("grid-template-rows", "auto"),
                ("grid-template-columns", "0px"),
                ("grid-auto-flow", "row"),
                ("grid-auto-rows", "auto"),
                ("grid-auto-columns", "auto")
            ])
        );
        // 行向 auto-flow 形 + dense 前置词序归一（语料 `dense auto-flow 1fr / 100px`
        // → `auto-flow dense 1fr / 100px`）。
        assert_eq!(
            exp_pairs(expand_grid_template_shorthand("grid", "dense auto-flow 1fr / 100px")),
            ev(&[
                ("grid-template-areas", "none"),
                ("grid-template-rows", "none"),
                ("grid-template-columns", "100px"),
                ("grid-auto-flow", "dense"),
                ("grid-auto-rows", "1fr"),
                ("grid-auto-columns", "auto")
            ])
        );
        // 列向形（语料 `100px / dense auto-flow 100px` → `100px / auto-flow dense 100px`）。
        assert_eq!(
            exp_pairs(expand_grid_template_shorthand("grid", "100px / dense auto-flow 100px")),
            ev(&[
                ("grid-template-areas", "none"),
                ("grid-template-rows", "100px"),
                ("grid-template-columns", "none"),
                ("grid-auto-flow", "column dense"),
                ("grid-auto-rows", "auto"),
                ("grid-auto-columns", "100px")
            ])
        );
        // grid-template 三长手（语料 serialization 页 template 区串形钉——
        // rows 长手含全边界组并组形）。
        assert_eq!(
            exp_pairs(expand_grid_template_shorthand(
                "grid-template",
                "[header-top] \"a a a\" [header-bottom] [main-top] \"b b b\" 1fr [main-bottom] / auto 1fr auto"
            )),
            ev(&[
                ("grid-template-areas", "\"a a a\" \"b b b\""),
                (
                    "grid-template-rows",
                    "[header-top] auto [header-bottom main-top] 1fr [main-bottom]"
                ),
                ("grid-template-columns", "auto 1fr auto")
            ])
        );
    }

    #[test]
    fn test_grid_template_expand_invalid_forms() {
        // 语料 grid-shorthand-invalid / grid-template-shorthand-invalid 钉形。
        for (prop, value) in [
            ("grid", "none none"),
            ("grid", "none []"),
            ("grid", "\"a\" none"),
            ("grid", "\"a\" [a] [a] / none"),
            ("grid", "\"a\" / none"),
            ("grid", "none / \"a\""),
            ("grid", "none / [] \"a\""),
            ("grid", "none / \"a\" [] 10px"),
            ("grid", "\"a\" [a] [a]"),                // 尾双组拒
            ("grid", "10px"),                         // 裸 track-list 拒
            ("grid", "[a] 10px"),                     // 裸 track-list 拒
            ("grid", "auto-flow 100px"),              // 裸 flow 形拒（须斜杠对侧）
            ("grid", "column auto-flow 1fr / 100px"), // flow 前置异词拒
            ("grid-template", "\"a\" / none"),
            ("grid-template", "none / \"a\" [] repeat(2, 10px)"),
        ] {
            assert_eq!(
                expand_grid_template_shorthand(prop, value),
                None,
                "{prop}: {value} must be rejected"
            );
        }
    }

    #[test]
    fn test_grid_template_areas_form_parse_pins() {
        // 区串形解析分量钉（展开面组件级——行名组并组 + 缺省尺寸补 auto）。
        let toks = tokenize_template_value("\"a\" [a] [a] \"b\" 10px");
        assert_eq!(
            toks,
            Some(vec![
                TemplateTok::Str("a".to_string()),
                TemplateTok::Names("a".to_string()),
                TemplateTok::Names("a".to_string()),
                TemplateTok::Str("b".to_string()),
                TemplateTok::Word("10px".to_string()),
            ]),
            "tokenize: {toks:?}"
        );
        assert_eq!(
            canonical_track_component("10px", false),
            Some(Some("10px".to_string())),
            "canonical 10px"
        );
        assert!(
            zero_style_system::property::parse::parse_grid_template_areas_value("\"a\" \"b\"").is_some(),
            "areas joined parse"
        );
        assert!(
            zero_style_system::property::parse::parse_grid_template_track_list("auto [a a] 10px").is_some(),
            "rows joined parse"
        );
        let (areas, rows) = parse_template_areas_form("\"a\" [a] [a] \"b\" 10px").expect("areas form must parse");
        assert_eq!(areas, "\"a\" \"b\"");
        assert_eq!(rows, "auto [a a] 10px");
        let (areas, rows) = parse_template_areas_form("\"a\" [] [] \"b\"").expect("empty group form must parse");
        assert_eq!(areas, "\"a\" \"b\"");
        assert_eq!(rows, "auto auto");
        let (areas, rows) =
            parse_template_areas_form("[header-top] \"a a a\" [header-bottom] [main-top] \"b b b\" 1fr [main-bottom]")
                .expect("boundary merge must parse");
        assert_eq!(areas, "\"a a a\" \"b b b\"");
        assert_eq!(rows, "[header-top] auto [header-bottom main-top] 1fr [main-bottom]");
        assert_eq!(parse_template_areas_form("\"a\" [a] [a]"), None); // 尾双组拒
        assert_eq!(parse_template_areas_form("\"a\" none"), None); // none 尺寸拒
    }

    #[test]
    fn test_grid_template_expand_gate_yields() {
        // gate 让位面（placement_expand_gate 同口径）：var() / CSS-wide 关键字
        // 保简写名声明；placement 简写不触本 gate。
        assert!(!grid_template_expand_gate("grid", "var(--A)"));
        assert!(!grid_template_expand_gate("grid", "inherit"));
        assert!(!grid_template_expand_gate("grid-template", "unset"));
        assert!(grid_template_expand_gate("grid", "none"));
        assert!(!grid_template_expand_gate("grid-row", "1 / 2"));
        assert!(!grid_template_expand_gate("gap", "10px"));
        // canonicalize 臂：合法保形 / 非法拒（normalize 兜底面）。
        assert_eq!(canonicalize_grid_decl("grid", "none").as_deref(), Some("none"));
        assert_eq!(canonicalize_grid_decl("grid", "nonsense"), None);
    }

    #[test]
    fn test_grid_template_reconstruct_serialization() {
        // 语料 grid-shorthand-serialization / grid-shorthand-valid 钉形。rt 以
        // 展开落盘态建模（简写写恒落全名单长手，缺席槽补 initial）。
        let rt = |prop: &str, pairs: &[(&str, &str)]| {
            let mut full: Vec<(&str, &str)> = pairs.to_vec();
            for (n, v) in [
                ("grid-template-areas", "none"),
                ("grid-template-rows", "none"),
                ("grid-template-columns", "none"),
                ("grid-auto-flow", "row"),
                ("grid-auto-rows", "auto"),
                ("grid-auto-columns", "auto"),
            ] {
                if !pairs.iter().any(|(n2, _)| *n2 == n) {
                    full.push((n, v));
                }
            }
            reconstruct_grid_template_shorthand(prop, &tvals(&full))
        };
        // grid 自设：template 分型（`auto-flow auto / 100px 100px` → `none / 100px 100px`）。
        assert_eq!(
            rt(
                "grid",
                &[("grid-template-rows", "none"), ("grid-template-columns", "100px 100px")]
            )
            .as_deref(),
            Some("none / 100px 100px")
        );
        // `grid: none`（全六初值落盘）→ `none`。
        assert_eq!(rt("grid", &[]).as_deref(), Some("none"));
        // 区串形逐行 auto 省（`"a" auto` → `"a"`；`"a" 10px` 保形；展开落盘
        // rows 缺省行补 auto）。
        assert_eq!(
            rt(
                "grid",
                &[("grid-template-areas", "\"a\""), ("grid-template-rows", "auto")]
            )
            .as_deref(),
            Some("\"a\"")
        );
        assert_eq!(
            rt(
                "grid",
                &[("grid-template-areas", "\"a\""), ("grid-template-rows", "10px")]
            )
            .as_deref(),
            Some("\"a\" 10px")
        );
        // 零值锚 round-trip（`"a" / 0` → `"a" / 0px`）。
        assert_eq!(
            rt(
                "grid",
                &[
                    ("grid-template-areas", "\"a\""),
                    ("grid-template-rows", "auto"),
                    ("grid-template-columns", "0px")
                ]
            )
            .as_deref(),
            Some("\"a\" / 0px")
        );
        // serialization 页 template 区串形全钉（行名组边界并组回放 + 逐行 auto 省）。
        assert_eq!(
            rt(
                "grid-template",
                &[
                    ("grid-template-areas", "\"a a a\" \"b b b\""),
                    (
                        "grid-template-rows",
                        "[header-top] auto [header-bottom main-top] 1fr [main-bottom]"
                    ),
                    ("grid-template-columns", "auto 1fr auto"),
                ]
            )
            .as_deref(),
            Some("[header-top] \"a a a\" [header-bottom main-top] \"b b b\" 1fr [main-bottom] / auto 1fr auto")
        );
        // `grid-template:*` 单设（auto 三手缺席）→ 空串语义 None
        //（serialization 页 `grid-template: none;` → grid ''——前提门建模：
        // 直调不补缺省）。
        assert_eq!(
            reconstruct_grid_template_shorthand(
                "grid",
                &tvals(&[
                    ("grid-template-areas", "none"),
                    ("grid-template-rows", "none"),
                    ("grid-template-columns", "none")
                ])
            ),
            None
        );
        // 行向 auto-flow 形（`auto-flow 1px / 2px`、`auto-flow dense / 2px`、
        // `auto-flow 1fr / none`）。
        assert_eq!(
            rt(
                "grid",
                &[
                    ("grid-template-columns", "2px"),
                    ("grid-auto-flow", "row"),
                    ("grid-auto-rows", "1px")
                ]
            )
            .as_deref(),
            Some("auto-flow 1px / 2px")
        );
        assert_eq!(
            rt("grid", &[("grid-template-columns", "2px"), ("grid-auto-flow", "dense")]).as_deref(),
            Some("auto-flow dense / 2px")
        );
        assert_eq!(
            rt("grid", &[("grid-auto-flow", "row"), ("grid-auto-rows", "1fr")]).as_deref(),
            Some("auto-flow 1fr / none")
        );
        // 列向形（`1px / auto-flow 2px`、`1px / auto-flow`、`auto / auto-flow 100px`）。
        assert_eq!(
            rt(
                "grid",
                &[
                    ("grid-template-rows", "1px"),
                    ("grid-auto-flow", "column"),
                    ("grid-auto-columns", "2px")
                ]
            )
            .as_deref(),
            Some("1px / auto-flow 2px")
        );
        assert_eq!(
            rt("grid", &[("grid-template-rows", "1px"), ("grid-auto-flow", "column")]).as_deref(),
            Some("1px / auto-flow")
        );
        assert_eq!(
            rt(
                "grid",
                &[
                    ("grid-template-rows", "auto"),
                    ("grid-auto-flow", "column"),
                    ("grid-auto-columns", "100px")
                ]
            )
            .as_deref(),
            Some("auto / auto-flow 100px")
        );
    }

    #[test]
    fn test_grid_template_reconstruct_unserializable_yields_none() {
        let rt = |prop: &str, pairs: &[(&str, &str)]| {
            let mut full: Vec<(&str, &str)> = pairs.to_vec();
            for (n, v) in [
                ("grid-template-areas", "none"),
                ("grid-template-rows", "none"),
                ("grid-template-columns", "none"),
                ("grid-auto-flow", "row"),
                ("grid-auto-rows", "auto"),
                ("grid-auto-columns", "auto"),
            ] {
                if !pairs.iter().any(|(n2, _)| *n2 == n) {
                    full.push((n, v));
                }
            }
            reconstruct_grid_template_shorthand(prop, &tvals(&full))
        };
        // serialization 页空串钉形：round-trip 失真恒 ''（None）。
        // 区串行数 ≠ rows 轨数。
        assert_eq!(
            rt(
                "grid",
                &[
                    ("grid-template-areas", "\"one two\" \"three four\""),
                    ("grid-template-columns", "100px 100px")
                ]
            ),
            None
        );
        // flow=column 系 + cols 非 none（`grid: 30px 40px / 50px 60px; flow: column`）。
        assert_eq!(
            rt(
                "grid",
                &[
                    ("grid-template-rows", "30px 40px"),
                    ("grid-template-columns", "50px 60px"),
                    ("grid-auto-flow", "column")
                ]
            ),
            None
        );
        // flow=column 系 + arows 非 auto（`grid: 1px / auto-flow 2px; grid-auto-rows: 3px`）。
        assert_eq!(
            rt(
                "grid",
                &[
                    ("grid-template-rows", "1px"),
                    ("grid-auto-flow", "column"),
                    ("grid-auto-columns", "2px"),
                    ("grid-auto-rows", "3px")
                ]
            ),
            None
        );
        // 行向形 + rows 非 none（`grid: auto-flow 1px / none; grid-template-rows: 3px`）。
        assert_eq!(
            rt(
                "grid",
                &[
                    ("grid-template-rows", "3px"),
                    ("grid-auto-flow", "row"),
                    ("grid-auto-rows", "1px")
                ]
            ),
            None
        );
        // 行向形 + acols 非 auto（`grid: auto-flow 1px / 2px; grid-auto-columns: 3px`）。
        assert_eq!(
            rt(
                "grid",
                &[
                    ("grid-template-columns", "2px"),
                    ("grid-auto-flow", "row"),
                    ("grid-auto-rows", "1px"),
                    ("grid-auto-columns", "3px")
                ]
            ),
            None
        );
        // CSS-wide 关键字长手（`grid-auto-flow: inherit` → ''）。
        assert_eq!(
            rt(
                "grid",
                &[
                    ("grid-template-rows", "1px"),
                    ("grid-template-columns", "2px"),
                    ("grid-auto-flow", "inherit")
                ]
            ),
            None
        );
        // 名单长手缺席（template 部分单设——直调不补缺省）。
        assert_eq!(
            reconstruct_grid_template_shorthand("grid-template", &tvals(&[("grid-template-rows", "20px")])),
            None
        );
    }
}
