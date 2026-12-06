//! CSS 解析器自由辅助函数（从 `mod.rs` 抽出，run-rules §5 文件大小控制）。
//!
//! 这些函数不依赖 `Parser` 的内部状态（非 `&self` 方法），按主题分组：
//! 容器查询条件解析、`@counter-style` 描述符解析、`@font-face` src 提取、`@page` 尺寸/外边距解析。
//! 原 `mod.rs` 内的调用方经 `use super::helpers::*;` 拉入；`pub(super)` 等价于原「parser 模块私有」语义。

use crate::ast::*;
use crate::tokenizer::{Token, Tokenizer};
use crate::values::{
    BackgroundImageValue, CalcContext, CalcExpr, CalcOp, UnaryMathOp, eval_calc_with_context, parse_background_image,
    parse_math_function,
};

/// 解析容器条件文本（括号内文本）。
///
/// 支持格式如 `min-width: 400px`、`width > 300px`、`200px <= width <= 500px`、
/// `not (...)`、整体包裹括号形、`(<a> and/or <b>)` 复合、`style(...)`；
/// 其余（`foo(...)`/`(asdf)`/`size(...)` 等函数/裸 ident 形）路由 general-enclosed
/// Unknown（合法保留、求值恒 false）。
pub(super) fn parse_container_condition(text: &str) -> Option<ContainerCondition> {
    let text = text.trim();

    // `not (...)` 前缀否定（css-contain-3 §container queries 尺寸条件 not 形，
    // driving: css-mixins @function 体条件组 Nested @container；`not style(...)`
    // 由 parse_one_condition 的 token 级 not 臂处理，不经此臂）。解包递归，
    // 多层 not 叠加语义成立；`not` 后非括号形不支持 → None。
    {
        let lower = text.to_ascii_lowercase();
        if lower.starts_with("not ") {
            let tail = text[4..].trim_start();
            if tail.starts_with('(') && tail.ends_with(')') {
                return Some(ContainerCondition::Not(Box::new(parse_container_condition(
                    &tail[1..tail.len() - 1],
                )?)));
            }
            return None;
        }
    }

    // 整体包裹括号形剥壳递归——`((width: 100px))`/`((a) or (b))`（collect_
    // paren_content 保留嵌套括号；剥壳判定交 strip_outer_parens：配对不提前
    // 归零才剥）。k160：此前无此臂——`((min-width: 0px))` 落默认臂 garbage-
    // parse 成 `Size{feature:"(min-width"}` 求值恒 false（at-container-parsing
    // 恒真对 44 键 got-'' 根因；`(not (X))` 内层经递归由此臂承接）。
    if text.starts_with('(') && text.ends_with(')') {
        let inner = strip_outer_parens(text);
        if inner != text {
            return parse_container_condition(inner);
        }
    }

    // 括号包裹 style 形 `(style(--x: v))`（css-contain-3 §container queries：
    // `<container-query>` 括号递归——LParen 臂 collect 后文本以 style( 开头；
    // 无外层括号形 `@container style(...)` 由 token 级 parse_one_condition
    // Function 臂承载，不经此处）。k158。style() 空形仍拒绝（`?` 早退）。
    if let Some(inner) = strip_container_function_prefix(text, "style").and_then(|s| s.strip_suffix(')')) {
        return parse_style_condition(inner.trim());
    }

    // 逻辑组合 `(<a> or <b>)`（css-contain-3：条件级 `or` 关键字，优先级低于
    // `and`——or 为顶层组合符先拆，半段递归承接 and；括号/引号感知扫描）。规则
    // 级 or/逗号由 token 级 prelude 承载（extra_conditions），本臂承接括号内
    // 嵌套 or。k160：此前 string 级无 or 臂——`((a) or (b))` 落默认臂 garbage。
    if let Some(idx) = find_top_level_word(text, "or") {
        let left = parse_container_condition(strip_outer_parens(&text[..idx]))?;
        let right = parse_container_condition(strip_outer_parens(&text[idx + 3..]))?;
        return Some(ContainerCondition::Or(Box::new(left), Box::new(right)));
    }

    // 逻辑组合 `(<a> and <b>)`（css-contain-3：size/style 条件 `and` 连接，
    // 左结合拆 Pair，两半递归——嵌套括号/引号串感知）。k158，driving:
    // css-mixins @function 体复合尺寸臂 `((width >= 110px) and (width <= 140px))`。
    if let Some(idx) = find_top_level_word(text, "and") {
        let left = parse_container_condition(strip_outer_parens(&text[..idx]))?;
        let right = parse_container_condition(strip_outer_parens(&text[idx + 4..]))?;
        return Some(ContainerCondition::And(Box::new(left), Box::new(right)));
    }

    // size()/inline-size() 函数形——css-contain-3 `<container-query>` 终语法无
    // size() 函数（早期草案遗留）→ 函数 token 落 `<general-enclosed>`：合法
    // 保留、求值恒 false。k160：此前解析内层为 Size/InlineSize——`size(width)`
    // 内层 boolean 劫持求值 true 与 unknown 语义相抵（driving: at-container-
    // parsing unknown 组 size(width)/size(grid) 双键；裸形与包装形 `(size(...))`
    // 均落此臂，语义一致）。
    if strip_container_function_prefix(text, "size").is_some()
        || strip_container_function_prefix(text, "inline-size").is_some()
    {
        return Some(ContainerCondition::Unknown(text.to_string()));
    }

    // 默认为 Size 条件（裸条件如 `min-width: 400px`）；Size 语法解析失败路由
    // general-enclosed Unknown（css-conditional-5：未知条件**合法保留**、求值
    // 恒 false，`not unknown` 亦不匹配——`(asdf)`/`(color)`/`foo(width)`、方向
    // 翻转范围链、`==`/链式 `=` 形等；空文本仍拒绝）。k160：此前一律 None →
    // 整规则拒绝（unknown 组 16 键 got-0 根因）。
    parse_size_condition(text).map(ContainerCondition::Size).or_else(|| {
        if text.is_empty() {
            return None;
        }
        Some(ContainerCondition::Unknown(text.to_string()))
    })
}

/// 剥整体包裹的外层括号（首尾 `(`/`)` 配对且配对不提前归零才剥——and 拆分
/// 半段条件自带括号形 `(<size-condition>)` 剥后进裸条件解析；内部提前归零
/// 视为非包裹形不剥。FIXME(k158+)：引号串内括号深度感知）。
fn strip_outer_parens(s: &str) -> &str {
    let s = s.trim();
    if !(s.starts_with('(') && s.ends_with(')')) || s.len() < 2 {
        return s;
    }
    let bytes = s.as_bytes();
    let mut depth = 0i32;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 && i + 1 != bytes.len() {
                    return s;
                }
            }
            _ => {}
        }
    }
    &s[1..s.len() - 1]
}

/// 找最外层（括号深度 0 且不在引号串内）的逻辑连接词（`and`/`or`，ASCII
/// case-insensitive）位置。返回首个命中索引（左结合拆分锚：词首索引，右半自
/// `词长+1` 起；左半 trim 收尾空白）。k160 自 find_top_level_and 参数化
///（or 臂复用同一扫描器——or 为顶层组合符先于 and 拆分）。
fn find_top_level_word(text: &str, word: &'static str) -> Option<usize> {
    let bytes = text.as_bytes();
    let win = word.len() + 1; // 锚窗口＝连接词＋后随空白（词后必有操作数）
    let first = word.as_bytes()[0];
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => match b {
                b'\'' | b'"' => quote = Some(b),
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ if depth == 0 && text.len() - i > win && (b == first || b == first.to_ascii_uppercase()) => {
                    // 锚＝连接词＋后随空白＋词前一空白字节为词界（防 `border`
                    // 类词内命中）。
                    let w = &text[i..i + win];
                    if w[..win - 1].eq_ignore_ascii_case(word)
                        && w.as_bytes()[win - 1] == b' '
                        && i > 0
                        && bytes[i - 1].is_ascii_whitespace()
                    {
                        return Some(i);
                    }
                }
                _ => {}
            },
        }
        i += 1;
    }
    None
}

/// 找顶层（括号深度 0 且不在引号串内）数学比较操作符（css-values-4 §10.3
/// `<mf-lt>|<mf-gt>|<mf-eq>`：`<`/`>`/`<=`/`>=`/`=`，两字节形最长匹配），
/// 返回 (op, 字节起点) 源序列表。`==` 双等形不属 mf 比较（返回空——调用方
/// 落 Unknown 保形，k160 收账注先例）；attr()/calc() 括号内比较符由深度感知
/// 跳过。k164。
fn find_top_level_cmp_ops(text: &str) -> Vec<(String, usize)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => match b {
                b'\'' | b'"' => quote = Some(b),
                b'(' => depth += 1,
                b')' => depth -= 1,
                b'<' | b'>' | b'=' if depth == 0 => {
                    // `==` 双等形＝非 mf 比较（保形落 Unknown 通道）。
                    if b == b'=' && i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                        return Vec::new();
                    }
                    let two = i + 1 < bytes.len() && bytes[i + 1] == b'=';
                    let op = if two {
                        format!("{}=", b as char)
                    } else {
                        (b as char).to_string()
                    };
                    out.push((op, i));
                    i += if two { 2 } else { 1 };
                    continue;
                }
                _ => {}
            },
        }
        i += 1;
    }
    out
}

/// 解析 style-query 条件内容（`style(` 之内、`)` 之前的文本）。
///
/// `<style-query>`（css-conditional-5 §container style queries）：not 前缀／
/// 整体包裹括号／`or`/`and` 顶层组合／叶。叶形（R4582 廉价子切片）：
///   - `--bar`（无值：属性已设置即真）
///   - `--bar: baz`（值串等值：token 序列空白折叠比较）
///   - 其余（Range 数学比较、注册属性名、general-enclosed `unknown`/`foo(...)`
///     形）路由 Unknown 保形（合法保留、求值恒 false；unknown 与 `or true`
///     组合按整树污染守卫不泄漏——与尺寸域 [`cond_has_unknown`] 同语义）。
///
/// k163：此前仅认两叶形——内层括号 `(--foo: bar)`/内层 not `not (--baz: qux)`/
/// and/or 组合整串落 property（find(':') 落括号内 → property `(--foo` 快照
/// miss）恒 false（query-evaluation-style 布尔组合组 true 期望侧全挂根因）。
/// Range 数学比较叶挂 FIXME(k163+)：query-evaluation-style Range 组
///（`5 >= calc(3 + 1)`/`--x >= 3`/`10px <= 10px < 11px` 等单位换算+var()/attr()/
/// env() substitution 域，AST 承载+求值端比较双深域）。
pub(super) fn parse_style_condition(inner: &str) -> Option<ContainerCondition> {
    let text = inner.trim();

    // `not` 前缀否定（`not <style-query>`）。词界＝后随空白或 `(`（`not(...)`
    // 紧贴形防御）。Style 叶 not 走 negated 字段（与 token 级 `not style(...)`
    // 通道一致）；组合树走 Not 包裹（cond_has_unknown 递归传播——`not unknown`
    // 仍不匹配非取反 true）。递归天然覆盖多层 not 叠加（翻转抵消）。
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("not ") || lower.starts_with("not(") {
        let tail = if text.as_bytes()[3] == b'(' {
            &text[3..]
        } else {
            text[4..].trim_start()
        };
        return parse_style_condition(tail).map(|c| match c {
            mut leaf @ ContainerCondition::Style { .. } => {
                if let ContainerCondition::Style { ref mut negated, .. } = leaf {
                    *negated = !*negated;
                }
                leaf
            }
            mut leaf @ ContainerCondition::StyleRange { .. } => {
                if let ContainerCondition::StyleRange { ref mut negated, .. } = leaf {
                    *negated = !*negated;
                }
                leaf
            }
            other => ContainerCondition::Not(Box::new(other)),
        });
    }

    // 整体包裹括号形剥壳递归（strip_outer_parens：配对不提前归零才剥——
    // `(--foo: bar)` 剥后叶解析；`((a) or (b))` 剥后进组合臂）。
    if text.starts_with('(') && text.ends_with(')') {
        let stripped = strip_outer_parens(text);
        if stripped != text {
            return parse_style_condition(stripped);
        }
    }

    // 逻辑组合（优先级 or < and——or 为顶层组合符先拆，半段递归承接 and/嵌套
    // not/括号；find_top_level_word 括号/引号感知，左结合）。
    if let Some(idx) = find_top_level_word(text, "or") {
        let left = parse_style_condition(&text[..idx])?;
        let right = parse_style_condition(&text[idx + 3..])?;
        return Some(ContainerCondition::Or(Box::new(left), Box::new(right)));
    }
    if let Some(idx) = find_top_level_word(text, "and") {
        let left = parse_style_condition(&text[..idx])?;
        let right = parse_style_condition(&text[idx + 4..])?;
        return Some(ContainerCondition::And(Box::new(left), Box::new(right)));
    }

    // 叶：Range 数学比较形优先（css-values-4 §10.3 `<mf-lt>|<mf-gt>|<mf-eq>`——
    // 顶层比较符存在即 Range 叶，`--x >= 3` 等以 `--` 开头的自定义属性比较形
    // 同样进此臂；attr(xyzzy type(<length>)) 括号内 `<` 由深度感知跳过）。链形
    // 至多双 op（css-values-4 mf comparison 语法上界）；操作数空/`==` 形/越界
    // 链落 Unknown 保形。k164：此前 Range 形按等值叶 miss 或 Unknown（恒 false）。
    let cmp_ops = find_top_level_cmp_ops(text);
    if !cmp_ops.is_empty() {
        let left = text[..cmp_ops[0].1].trim().to_string();
        let mut op_names = Vec::new();
        let mut rights = Vec::new();
        for (i, (op, pos)) in cmp_ops.iter().enumerate() {
            let start = pos + op.len();
            let end = cmp_ops.get(i + 1).map(|(_, p)| *p).unwrap_or(text.len());
            op_names.push(op.clone());
            rights.push(text[start..end].trim().to_string());
        }
        if left.is_empty() || rights.iter().any(|r| r.is_empty()) || op_names.len() > 2 {
            if !text.is_empty() {
                return Some(ContainerCondition::Unknown(text.to_string()));
            }
            return None;
        }
        return Some(ContainerCondition::StyleRange {
            left,
            ops: op_names,
            rights,
            negated: false,
        });
    }

    // 叶：`--` 开头等值形（无值＝属性已设置即真；有值＝token 序列空白折叠
    // 比较）。
    if text.starts_with("--") {
        let (property, value) = match text.find(':') {
            Some(idx) => {
                let val: String = text[idx + 1..].split_whitespace().collect::<Vec<_>>().join(" ");
                (text[..idx].trim(), Some(val))
            }
            None => (text, None),
        };
        if !property.is_empty() {
            return Some(ContainerCondition::Style {
                property: property.to_string(),
                value,
                negated: false,
            });
        }
    }

    // 其余（Range 字面量形、注册属性名、general-enclosed `unknown`/`foo(...)`
    // 形）落 Unknown 保形（合法保留、求值恒 false）。空文本仍拒绝。
    if text.is_empty() {
        return None;
    }
    Some(ContainerCondition::Unknown(text.to_string()))
}

fn strip_container_function_prefix<'a>(input: &'a str, name: &str) -> Option<&'a str> {
    // https://www.w3.org/TR/css-syntax-3/#function-token-diagram
    // CSS-defined function names are ASCII case-insensitive; whitespace before `(` is not a function token.
    let prefix_len = name.len() + 1;
    let bytes = input.as_bytes();
    if bytes.len() >= prefix_len
        && bytes[name.len()] == b'('
        && bytes[..name.len()].eq_ignore_ascii_case(name.as_bytes())
    {
        return Some(&input[prefix_len..]);
    }
    None
}

/// 容器尺寸特征已知名集合（css-contain-3 §size queries 尺寸特征轴：width/
/// height/inline-size/block-size/aspect-ratio，含 min-/max- 前缀形）。特征名
/// ASCII ci（css-conditional-5 mf-name 大小写不敏感——k160 修订：`WIDTH`/
/// `inline-sizE` 此前大小写敏感不匹配 → 降序链/带名形整条件落 general-enclosed
/// Unknown（driving: at-container-serialization `(100px>WIDTH>10px)`/
/// `NAMe (inline-sizE < 1300px)` got 原文回卷根因）。
fn is_known_size_feature(name: &str) -> bool {
    let base = name
        .trim()
        .trim_start_matches("min-")
        .trim_start_matches("max-")
        .to_ascii_lowercase();
    matches!(
        base.as_str(),
        "width" | "height" | "inline-size" | "block-size" | "aspect-ratio" | "orientation"
    )
}

/// 裸 token 是否合法 CSS ident 形（css-syntax-3 ident-token 简化判定：首字节
/// 字母/`-`/`_`/非 ASCII，续字节加数字，不含空白/括号/冒号）。boolean 特征形
/// 守卫（未知 ident 不落 boolean → 上层路由 Unknown）。
fn is_ident_text(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let ident_start = |b: u8| b.is_ascii_alphabetic() || b == b'_' || b == b'-' || b >= 0x80;
    let ident_cont = |b: u8| ident_start(b) || b.is_ascii_digit();
    ident_start(bytes[0]) && bytes[1..].iter().all(|&b| ident_cont(b))
}

/// 顶层比较符扫描（k160）——括号/引号感知（`calc()`/`max()` 值内比较符不计；
/// 此前仅盲扫 `<=` 对——`(100px < width < 200px)` mixed-op 落 op-loop 变
/// garbage）。返回（索引，操作符）升序表。
fn scan_top_level_cmp_ops(text: &str) -> Vec<(usize, &'static str)> {
    let bytes = text.as_bytes();
    let mut ops = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => match b {
                b'\'' | b'"' => quote = Some(b),
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ if depth == 0 => {
                    if (b == b'<' || b == b'>') && bytes.get(i + 1) == Some(&b'=') {
                        ops.push((i, if b == b'<' { "<=" } else { ">=" }));
                        i += 1; // 外层循环再 +1＝跳过双字节操作符
                    } else if b == b'<' || b == b'>' || b == b'=' {
                        ops.push((
                            i,
                            if b == b'<' {
                                "<"
                            } else if b == b'>' {
                                ">"
                            } else {
                                "="
                            },
                        ));
                    }
                }
                _ => {}
            },
        }
        i += 1;
    }
    ops
}

/// 反向操作符归一（css-conditional-5 mf-range reversed form：`v < f` ≡ `f > v`；
/// `=` 对称恒等）。
fn reverse_cmp_op(op: &str) -> &'static str {
    match op {
        "<" => ">",
        "<=" => ">=",
        ">" => "<",
        ">=" => "<=",
        _ => "=",
    }
}

/// 解析尺寸条件。
///
/// 支持格式如 `min-width: 400px`、`width > 300px`、`200px <= width <= 500px`、
/// 反向形 `100px < width`（归一化 feature 右置）、降序链 `100px > width > 200px`
///（min/max 互换）、boolean 裸特征形 `width`（value 空串标记）。None＝非 Size
/// 语法（调用方路由 general-enclosed Unknown）；方向翻转链/`==`/三链以上亦 None
///（css-conditional-5：unknown-accept 形，规则合法保留求值恒 false）。
fn parse_size_condition(text: &str) -> Option<ContainerSizeCondition> {
    let text = text.trim();

    let ops = scan_top_level_cmp_ops(text);
    // 特征名小写化（css-conditional-5 mf-name 序列化规范形——`(MAX-WIDTH:100px)`
    // → `max-width`；求值端此前已独立 to_ascii_lowercase，解析端正形化单源）。
    let mk = |feature: String,
              value: String,
              operator: Option<&str>,
              range_min: Option<String>,
              range_max: Option<String>| {
        Some(ContainerSizeCondition {
            feature: feature.to_ascii_lowercase(),
            value,
            operator: operator.map(str::to_string),
            range_min,
            range_max,
            range_text: None,
        })
    };

    match ops.len() {
        // 无比较符：冒号形 `min-width: 400px` 或 boolean 裸特征形 `(width)`
        0 => {
            if let Some(colon_pos) = text.find(':') {
                let feature = text[..colon_pos].trim().to_string();
                let value = text[colon_pos + 1..].trim().to_string();
                if feature.is_empty() || value.is_empty() {
                    return None;
                }
                return mk(feature, value, None, None, None);
            }
            // boolean 特征形（css-conditional-5：无值＝轴/比率 > 0 存在性查询；
            // value 空串标记 boolean）。仅已知特征且 ident 形——未知裸 ident 返回
            // None → 上层路由 Unknown。k160：此前 None → 整条件拒绝（boolean 组
            // got-0 根因）。
            if is_known_size_feature(text) && is_ident_text(text) {
                return mk(text.to_string(), String::new(), None, None, None);
            }
            None
        }
        // 单比较符：正向 `width > 300px`／反向 `100px < width` 归一
        1 => {
            let (pos, op) = ops[0];
            let left = text[..pos].trim();
            let right = text[pos + op.len()..].trim();
            if left.is_empty() || right.is_empty() {
                return None;
            }
            // 反向形（reversed range，css-conditional-5）：右操作数为已知尺寸特征
            // → 归一化 feature 右置。k160：此前盲目以左为 feature——`(100px <
            // width)` 落 feature="100px" garbage 恒 false（at-container-parsing
            // 反向 13 键根因）。
            if is_known_size_feature(right) {
                return mk(
                    right.to_string(),
                    left.to_string(),
                    Some(reverse_cmp_op(op)),
                    None,
                    None,
                );
            }
            mk(left.to_string(), right.to_string(), Some(op), None, None)
        }
        // 双比较符：mf-range 方向一致链。升序 min/max 直取；降序链 min/max 互换
        //（`100px > width > 200px`＝语法合法语义空集，求值端恒 false→tautology
        // 对承真）。方向翻转（`<` 后 `>`）或含 `=` → None → 上层 Unknown
        //（unknown-accept 列 4 键）。k160。
        2 => {
            let (p1, o1) = ops[0];
            let (p2, o2) = ops[1];
            let left = text[..p1].trim();
            let feature = text[p1 + o1.len()..p2].trim();
            let right = text[p2 + o2.len()..].trim();
            if left.is_empty() || feature.is_empty() || right.is_empty() || !is_known_size_feature(feature) {
                return None;
            }
            let asc = |o: &str| o == "<" || o == "<=";
            let desc = |o: &str| o == ">" || o == ">=";
            let (min_val, max_val) = if asc(o1) && asc(o2) {
                (left, right)
            } else if desc(o1) && desc(o2) {
                (right, left)
            } else {
                return None;
            };
            // k160 修订：2-op 链存规范源序文本（原方向原操作符＋空白规范化＋特征
            // 小写）——上游 conditionText 序列化保源序（css-conditional-5
            // mf-range serialization：升/降链均不换 min/max 回卷；driving:
            // at-container-serialization `(10px < width < 100px)` 保 `<`、
            // `(100px>WIDTH>10px)` → `(100px > width > 10px)`）。
            let range_text = Some(format!(
                "{} {} {} {} {}",
                left,
                o1,
                feature.to_ascii_lowercase(),
                o2,
                right
            ));
            let mut cond = mk(
                feature.to_string(),
                String::new(),
                None,
                Some(min_val.to_string()),
                Some(max_val.to_string()),
            );
            if let Some(c) = cond.as_mut() {
                c.range_text = range_text;
            }
            cond
        }
        // 三比较符以上（链式 `=` 等非 mf-range 形）→ None → 上层 Unknown
        _ => None,
    }
}

/// 去掉 CSS 字符串值两端的引号（单引号或双引号）。
pub(super) fn strip_css_quotes(s: &str) -> String {
    let s = s.trim();
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && (bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"')
        || (bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\'')
    {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

/// 判定 `@counter-style` rule name（CSS Counter Styles 3 §3）是否可自定义。
///
/// https://www.w3.org/TR/css-counter-styles-3/#the-counter-style-rule
/// 该名称是 `<custom-ident>`，但不能为 `none`、CSS-wide keywords 或不可重定义的内置名。
pub(super) fn is_valid_counter_style_rule_name(name: &str) -> bool {
    is_counter_style_name_reference(name)
        && !matches!(
            name.to_ascii_lowercase().as_str(),
            "decimal" | "disc" | "square" | "circle" | "disclosure-open" | "disclosure-closed"
        )
}

/// 解析单个 `<counter-style-name>` 引用（如 `fallback` / `system: extends`）。
///
/// https://www.w3.org/TR/css-counter-styles-3/#typedef-counter-style-name
pub(super) fn parse_counter_style_name_reference(value: &str) -> Option<String> {
    let tokens: Vec<Token> = Tokenizer::new(value)
        .filter_map(|spanned| match spanned.token {
            Token::Whitespace | Token::Comment(_) => None,
            token => Some(token),
        })
        .collect();
    match tokens.as_slice() {
        [Token::Ident(s)] if is_counter_style_name_reference(s) => Some(s.clone()),
        _ => None,
    }
}

fn is_counter_style_name_reference(name: &str) -> bool {
    !matches!(
        name.to_ascii_lowercase().as_str(),
        "none" | "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    )
}

/// 解析 `@counter-style` 的 `system` 描述符为类型化算法（CSS Counter Styles 3 §3.1.4）。
///
/// https://www.w3.org/TR/css-counter-styles-3/#counter-style-system
/// driving: R2392。`None` = 非法 system（at-rule 无效）。
pub(super) fn parse_counter_system(value: Option<&str>) -> Option<CounterSystem> {
    let v = value.unwrap_or("symbolic").trim(); // 缺省 symbolic
    let parts = split_top_level_whitespace(v)?;
    let head = parts.first()?.to_ascii_lowercase();
    let system = match head.as_str() {
        "cyclic" if parts.len() == 1 => CounterSystem::Cyclic,
        "fixed" => {
            // `fixed <integer>?`：首符号值（缺省 1）。
            if parts.len() > 2 {
                return None;
            }
            let first = match parts.get(1) {
                Some(value) => Some(parse_counter_integer(value)?),
                None => None,
            };
            CounterSystem::Fixed(first)
        }
        "symbolic" if parts.len() == 1 => CounterSystem::Symbolic,
        "alphabetic" if parts.len() == 1 => CounterSystem::Alphabetic,
        "numeric" if parts.len() == 1 => CounterSystem::Numeric,
        "additive" if parts.len() == 1 => CounterSystem::Additive,
        "extends" if parts.len() == 2 => CounterSystem::Extends(parse_counter_style_name_reference(parts[1])?),
        _ => return None,
    };
    Some(system)
}

/// 切分 `@counter-style` 的 `symbols` 描述符值为独立符号列表（CSS Counter Styles 3 §3.1.5）。
/// 符号可为带引号串（`"a"` / `'◆'`）或裸标识/字形（`◆`），按空白分隔；逐个去引号。
/// driving: R2392。
pub(super) fn split_counter_symbols(value: &str) -> Vec<String> {
    // https://www.w3.org/TR/css-counter-styles-3/#counter-style-symbols
    // `<symbol>` 可为 string 或 custom-ident；裸 number 不是合法 symbol。
    let mut symbols = Vec::new();
    for spanned in Tokenizer::new(value) {
        match spanned.token {
            Token::Whitespace | Token::Comment(_) => {}
            Token::String(s) => symbols.push(s),
            Token::Ident(s) if is_counter_symbol_ident(&s) => symbols.push(s),
            _ => return Vec::new(),
        }
    }
    symbols
}

fn is_counter_symbol_ident(s: &str) -> bool {
    !matches!(
        s.to_ascii_lowercase().as_str(),
        "default" | "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    )
}

/// 解析 `prefix` / `suffix` 的单个 `<symbol>` 描述符值（CSS Counter Styles 3 §3.1.6/§3.1.7）。
///
/// https://www.w3.org/TR/css-counter-styles-3/#typedef-symbol
/// `<symbol>` 可为 string、image 或 custom-ident；多个 component value 或非法 token 整体拒绝。
pub(super) fn parse_counter_affix_symbol(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }

    if matches!(
        parse_background_image(value),
        Some(
            BackgroundImageValue::Url(_)
                | BackgroundImageValue::UrlWithModifiers(_, _)
                | BackgroundImageValue::Gradient(_)
        )
    ) {
        return Some(value.to_string());
    }

    let tokens: Vec<Token> = Tokenizer::new(value)
        .filter_map(|spanned| match spanned.token {
            Token::Whitespace | Token::Comment(_) => None,
            token => Some(token),
        })
        .collect();
    match tokens.as_slice() {
        [Token::String(s)] => Some(s.clone()),
        [Token::Ident(s)] if is_counter_symbol_ident(s) => Some(s.clone()),
        _ => None,
    }
}

/// 解析 `negative` 描述符（CSS Counter Styles 3 §3.1.10）。
///
/// https://drafts.csswg.org/css-counter-styles-3/#counter-style-negative
/// 语法为 `<symbol> <symbol>?`；非法 token 或多余 component value 整体拒绝。
pub(super) fn parse_counter_negative(value: &str) -> Option<(String, String)> {
    let tokens = split_top_level_whitespace(value)?;
    match tokens.as_slice() {
        [prefix] => Some((parse_counter_affix_symbol(prefix)?, String::new())),
        [prefix, suffix] => Some((parse_counter_affix_symbol(prefix)?, parse_counter_affix_symbol(suffix)?)),
        _ => None,
    }
}

/// 解析 `pad` 描述符（CSS Counter Styles 3 §3.1.9）。
///
/// https://drafts.csswg.org/css-counter-styles-3/#counter-style-pad
/// 语法为 `<integer [0,∞]> && <symbol>`；整数与符号顺序可互换，整数可使用 `calc()`。
pub(super) fn parse_counter_pad(value: &str) -> Option<(i32, String)> {
    let tokens = split_top_level_whitespace(value)?;
    if tokens.len() != 2 {
        return None;
    }
    let (width, symbol) = match (parse_counter_integer(tokens[0]), parse_counter_integer(tokens[1])) {
        (Some(width), None) => (width, parse_counter_affix_symbol(tokens[1])?),
        (None, Some(width)) => (width, parse_counter_affix_symbol(tokens[0])?),
        _ => return None,
    };
    (width >= 0).then_some((width, symbol))
}

/// 解析 `additive-symbols` 描述符（CSS Counter Styles 3 §3.1.8）。
///
/// https://www.w3.org/TR/css-counter-styles-3/#the-additive-symbols-descriptor
/// 格式：逗号分隔的 `<integer [0,∞]> && <symbol>` 对，如 `6 \2685, 5 \2684, ...` 或
/// `3 "a", 2 "b"`。每对中整数与符号（引号串/裸字形）顺序可互换。权重须按声明顺序严格递减。
/// 任一对缺整数或符号 → descriptor 无效。
/// driving: R2394 slice 2。
pub(super) fn parse_counter_additive_symbols(value: &str) -> Option<Vec<(i32, String)>> {
    let mut pairs: Vec<(i32, String)> = Vec::new();
    let mut previous_weight: Option<i32> = None;
    for part in split_top_level_commas(value)? {
        let tokens = split_top_level_whitespace(part)?;
        if tokens.len() != 2 {
            return None;
        }
        // 整数与符号二元组：整数可能在首或次位置。
        let (weight, symbol) = match (parse_counter_integer(tokens[0]), parse_counter_integer(tokens[1])) {
            (Some(w), None) => (w, strip_css_quotes(tokens[1])),
            (None, Some(w)) => (w, strip_css_quotes(tokens[0])),
            _ => return None, // 两端都非整数 / 都为整数 → 非法对。
        };
        if weight < 0 || previous_weight.is_some_and(|previous| weight >= previous) {
            return None;
        }
        previous_weight = Some(weight);
        pairs.push((weight, symbol));
    }
    (!pairs.is_empty()).then_some(pairs)
}

/// 解析 `range` 描述符（CSS Counter Styles 3 §3.1.2）。
///
/// https://www.w3.org/TR/css-counter-styles-3/#the-range-descriptor
/// 格式：逗号分隔的 `[lower upper]` 对，每对两值，`infinite` → i32::{MIN,MAX}。
/// 如 `1 5`、`1 5, 10 20`、`infinite -1`。仅当所有对解析成功时返回 Some；任一畸形返回 None
/// （缺省 range 由系统默认决定，slice 2 不应用）。`auto` 关键字返回 None（走系统默认）。
/// driving: R2394 slice 2。
pub(super) fn parse_counter_range(value: &str) -> Option<Vec<(i32, i32)>> {
    let lower = value.to_ascii_lowercase();
    if split_top_level_whitespace(&lower)?.as_slice() == ["auto"] {
        return None;
    }
    let mut ranges = Vec::new();
    for part in split_top_level_commas(&lower)? {
        let bounds = split_top_level_whitespace(part)?;
        if bounds.len() != 2 {
            return None;
        }
        // lower 为 infinite → -∞（i32::MIN）；upper 为 infinite → +∞（i32::MAX）。
        let lo = parse_range_bound(bounds[0], false)?;
        let hi = parse_range_bound(bounds[1], true)?;
        if lo > hi {
            return None;
        }
        ranges.push((lo, hi));
    }
    if ranges.is_empty() { None } else { Some(ranges) }
}

/// 解析单个 range 边界：`infinite` → 极值（lower→MIN，upper→MAX），否则十进制整数。
fn parse_range_bound(tok: &str, is_upper: bool) -> Option<i32> {
    match tok {
        "infinite" => Some(if is_upper { i32::MAX } else { i32::MIN }),
        _ => parse_counter_integer(tok),
    }
}

fn parse_counter_integer(value: &str) -> Option<i32> {
    if let Ok(number) = value.trim().parse::<i32>() {
        return Some(number);
    }

    // https://drafts.csswg.org/css-values-4/#calc-notation
    // calc() may be used where an <integer> is expected; the result is rounded
    // to the nearest integer, with ties toward positive infinity.
    let expr = parse_math_function(value)?;
    if !counter_integer_calc_has_number_type(&expr) {
        return None;
    }
    let computed = eval_calc_with_context(&expr, &counter_style_calc_context())?;
    if !computed.is_finite() {
        return None;
    }
    let rounded = (computed + 0.5).floor();
    if rounded < i32::MIN as f64 || rounded > i32::MAX as f64 {
        return None;
    }
    Some(rounded as i32)
}

#[derive(Clone, Copy, PartialEq)]
enum CounterCalcType {
    Number,
    Length,
}

fn counter_integer_calc_has_number_type(expr: &CalcExpr) -> bool {
    counter_calc_type(expr) == Some(CounterCalcType::Number)
}

fn counter_calc_type(expr: &CalcExpr) -> Option<CounterCalcType> {
    match expr {
        CalcExpr::Number(_) => Some(CounterCalcType::Number),
        CalcExpr::Length(_) => Some(CounterCalcType::Length),
        // counter() 槽无 calc-mix() 文法位（CSS Values 5 tentative 未接线，
        // 无语料驱动案）——fail-closed 兜底。
        CalcExpr::Mix(_) => None,
        // counter() 槽无 tree-counting 文法位（DOM 兄弟序与计数器求值域正交，
        // 无语料驱动案）——fail-closed 兜底。
        CalcExpr::TreeCounting(_) => None,
        // counter() 槽无 <time> 文法位——Time 叶无效（parse_time_calc 门控
        // 之外本不可达，fail-closed 兜底）。
        CalcExpr::Time(_) => None,
        // counter() 槽无 <resolution> 文法位（css-values-4 §6.4 维度族与
        // 计数器求值域正交，parse_resolution_calc 门控之外本不可达，
        // fail-closed 兜底）。
        CalcExpr::Resolution(_) => None,
        // counter() 槽无 anchor()/anchor-size() 文法位（inset/size 族函数与
        // 计数器求值域正交）——fail-closed 兜底。
        CalcExpr::Anchor { .. } => None,
        // progress() 恒产出 <number>（css-values-5 §progress——静态可求值，
        // 与 tree-counting DOM 序号不同族）。
        CalcExpr::Progress { .. } => Some(CounterCalcType::Number),
        CalcExpr::BinaryOp(left, op, right) => {
            let left = counter_calc_type(left)?;
            let right = counter_calc_type(right)?;
            match op {
                CalcOp::Add | CalcOp::Subtract if left == right => Some(left),
                CalcOp::Multiply if left == CounterCalcType::Number && right == CounterCalcType::Number => {
                    Some(CounterCalcType::Number)
                }
                CalcOp::Multiply
                    if left == CounterCalcType::Number && right == CounterCalcType::Length
                        || left == CounterCalcType::Length && right == CounterCalcType::Number =>
                {
                    Some(CounterCalcType::Length)
                }
                CalcOp::Divide if left == CounterCalcType::Number && right == CounterCalcType::Number => {
                    Some(CounterCalcType::Number)
                }
                CalcOp::Divide if left == CounterCalcType::Length && right == CounterCalcType::Number => {
                    Some(CounterCalcType::Length)
                }
                _ => None,
            }
        }
        CalcExpr::Min(args) | CalcExpr::Max(args) => {
            let mut iter = args.iter();
            let first = counter_calc_type(iter.next()?)?;
            iter.all(|arg| counter_calc_type(arg) == Some(first)).then_some(first)
        }
        CalcExpr::Clamp { min, val, max } => {
            let min = counter_calc_type(min)?;
            let val = counter_calc_type(val)?;
            let max = counter_calc_type(max)?;
            (min == val && val == max).then_some(val)
        }
        CalcExpr::UnaryOp(UnaryMathOp::Sign, inner) => counter_calc_type(inner).map(|_| CounterCalcType::Number),
        CalcExpr::UnaryOp(UnaryMathOp::Abs, inner) => counter_calc_type(inner),
        CalcExpr::UnaryOp(_, inner) => {
            (counter_calc_type(inner)? == CounterCalcType::Number).then_some(CounterCalcType::Number)
        }
        CalcExpr::BinaryMathOp(_, left, right) => (counter_calc_type(left)? == CounterCalcType::Number
            && counter_calc_type(right)? == CounterCalcType::Number)
            .then_some(CounterCalcType::Number),
    }
}

fn counter_style_calc_context() -> CalcContext {
    CalcContext {
        font_size: Some(16.0),
        x_height: Some(16.0 * 0.8),
        root_font_size: Some(16.0),
        root_x_height: Some(16.0 * 0.8),
        cap_height: Some(16.0 * 0.8),
        root_cap_height: Some(16.0 * 0.8),
        ch_width: Some(16.0 * 0.5),
        root_ch_width: Some(16.0 * 0.5),
        ic_width: Some(16.0),
        root_ic_width: Some(16.0),
        viewport_width: Some(800.0),
        viewport_height: Some(600.0),
        ..Default::default()
    }
}

fn split_top_level_commas(input: &str) -> Option<Vec<&str>> {
    split_top_level(input, ',')
}

fn split_top_level_whitespace(input: &str) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut start: Option<usize> = None;

    for (idx, ch) in input.char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }

        match ch {
            '"' | '\'' => {
                quote = Some(ch);
                start.get_or_insert(idx);
            }
            '(' => {
                depth += 1;
                start.get_or_insert(idx);
            }
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            ch if ch.is_whitespace() && depth == 0 => {
                if let Some(begin) = start.take() {
                    let part = input[begin..idx].trim();
                    if !part.is_empty() {
                        parts.push(part);
                    }
                }
            }
            _ => {
                start.get_or_insert(idx);
            }
        }
    }

    if depth != 0 || quote.is_some() {
        return None;
    }
    if let Some(begin) = start {
        let part = input[begin..].trim();
        if !part.is_empty() {
            parts.push(part);
        }
    }
    (!parts.is_empty()).then_some(parts)
}

fn split_top_level(input: &str, delimiter: char) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut start = 0usize;

    for (idx, ch) in input.char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }

        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            ch if ch == delimiter && depth == 0 => {
                let part = input[start..idx].trim();
                if part.is_empty() {
                    return None;
                }
                parts.push(part);
                start = idx + ch.len_utf8();
            }
            _ => {}
        }
    }

    if depth != 0 || quote.is_some() {
        return None;
    }
    let part = input[start..].trim();
    if part.is_empty() {
        return None;
    }
    parts.push(part);
    Some(parts)
}

/// 引号 url 载荷的请求修饰符尾剥除（刀k308，css-values-5 §request-url-modifiers
/// @font-face src 通道）：`"…" <modifiers>` → `"…"`。tokenizer 对引号载体产
/// `UrlWithModifiers`、decl 值以 canonical 串化保形——`parse_css_url_payload`
/// 只认纯载荷，提取侧剥修饰符段再取载荷。文法核在 tokenizer/值层单源（重键/
/// 参量违例形词法层已拒，到不了 decl 值）；unknown 修饰符 serialize 语义透明
///（canonical 串已丢弃——不拒源项）。纯载荷（无引号或闭引号后无尾段）原样
/// 返回；转义引号（`\"`）不误断。
fn strip_url_request_modifiers_tail(inner: &str) -> &str {
    let s = inner.trim();
    let Some(first) = s.chars().next() else {
        return s;
    };
    if first != '"' && first != '\'' {
        return s;
    }
    let b = s.as_bytes();
    let mut i = 1usize;
    while i < b.len() {
        if b[i] == b'\\' {
            i += 2;
            continue;
        }
        if b[i] == first as u8 {
            if s[i + 1..].trim().is_empty() {
                return s;
            }
            return &s[..=i];
        }
        i += 1;
    }
    s
}

/// 从 `src` 描述符值中提取所有 `url(...)` 内的 URL（按出现顺序，去引号）。
///
/// 支持 `url("X.woff")`、`url(X.woff)`、`url('X.woff')`，忽略 `format(...)` 等
/// 其他部分；引号载荷带请求修饰符段形（`url("X.ttf" cross-origin(anonymous))`）
/// 剥修饰符尾后照常提取（刀k308）。
pub(super) fn extract_urls_from_src(src: &str) -> Vec<String> {
    let mut urls = Vec::new();
    for source in split_top_level_src_items(src) {
        let source = source.trim();
        if source.len() < 4 || !source[..4].eq_ignore_ascii_case("url(") {
            continue;
        }
        let Some(close) = find_matching_paren(source, 3) else {
            continue;
        };
        let inner = strip_url_request_modifiers_tail(source[4..close].trim());
        let tail = source[close + 1..].trim();
        if !src_url_tail_is_valid(tail) {
            continue;
        }
        if let Some(url) = crate::values::parse_extended_visual::parse_css_url_payload(inner) {
            urls.push(url);
        }
    }
    urls
}

/// 从 `src` 描述符值中提取所有 `local(...)` 源项（按出现顺序，`local(…)`
/// 原样形保留）。css-fonts-4 §src-desc `local(<family-name>)` 为合法源形——
/// FontFaceRule.sources 以 `local(` 前缀与裸 url 载荷判别（wire 串化侧同
/// 约定回拼）。local() 文法上不带 format()/tech() 尾注，尾有内容即拒；
/// 内层 family-name 合法性 defer（face 受理性由字体选择期裁）。
/// <https://drafts.csswg.org/css-fonts-4/#descdef-font-face-src>
pub(super) fn extract_local_sources_from_src(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    for source in split_top_level_src_items(src) {
        let source = source.trim();
        if source.len() < 6 || !source[..6].eq_ignore_ascii_case("local(") {
            continue;
        }
        let Some(close) = find_matching_paren(source, 5) else {
            continue;
        };
        if !source[close + 1..].trim().is_empty() {
            continue;
        }
        out.push(source[..=close].trim().to_string());
    }
    out
}

fn split_top_level_src_items(src: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut start = 0usize;
    for (idx, ch) in src.char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => depth += 1,
            ')' => depth = (depth - 1).max(0),
            ',' if depth == 0 => {
                parts.push(&src[start..idx]);
                start = idx + ch.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&src[start..]);
    parts
}

fn find_matching_paren(s: &str, open_idx: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (idx, ch) in s.char_indices().skip_while(|(idx, _)| *idx < open_idx) {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(idx);
                }
                if depth < 0 {
                    return None;
                }
            }
            _ => {}
        }
    }
    None
}

fn src_url_tail_is_valid(mut tail: &str) -> bool {
    while !tail.is_empty() {
        let trimmed = tail.trim_start();
        if trimmed.is_empty() {
            return true;
        }
        let Some(open) = trimmed.find('(') else {
            return false;
        };
        let name = trimmed[..open].trim();
        if name.is_empty() || name.chars().any(char::is_whitespace) {
            return false;
        }
        let Some(close) = find_matching_paren(trimmed, open) else {
            return false;
        };
        tail = &trimmed[close + 1..];
    }
    true
}

/// 解析 @page `size` 描述符为像素 `(width, height)`（@96dpi）。
///
/// 支持：
/// - 命名尺寸：`a3` / `a4` / `a5` / `b5` / `letter` / `legal` / `ledger`（portrait 朝向）
/// - 朝向修饰：`<name> portrait` / `<name> landscape`（或单独 `portrait` / `landscape`，默认 A4）
/// - 显式长度：`<length>`（正方页）或 `<length> <length>`（宽 高）
///
/// 其他值（`auto` / 未知关键字 / 相对单位）→ `None`（调用方回退默认 A4）。
pub fn resolve_page_size_px(size: &str) -> Option<(f32, f32)> {
    use crate::values::{LengthValue, parse_length};

    /// @96dpi 命名页尺寸 `(width, height)`，portrait 朝向（w ≤ h）。
    fn named(name: &str) -> Option<(f32, f32)> {
        const PX_PER_MM: f32 = 96.0 / 25.4;
        const PX_PER_IN: f32 = 96.0;
        match name {
            "a5" => Some((148.0 * PX_PER_MM, 210.0 * PX_PER_MM)),
            "a4" => Some((210.0 * PX_PER_MM, 297.0 * PX_PER_MM)),
            "a3" => Some((297.0 * PX_PER_MM, 420.0 * PX_PER_MM)),
            "b5" => Some((176.0 * PX_PER_MM, 250.0 * PX_PER_MM)),
            "letter" => Some((8.5 * PX_PER_IN, 11.0 * PX_PER_IN)),
            "legal" => Some((8.5 * PX_PER_IN, 14.0 * PX_PER_IN)),
            "ledger" => Some((11.0 * PX_PER_IN, 17.0 * PX_PER_IN)),
            _ => None,
        }
    }

    let lower = size.trim().to_ascii_lowercase();
    let parts: Vec<&str> = lower.split_whitespace().collect();
    match parts.as_slice() {
        [one] => {
            if let Some(b) = named(one) {
                return Some(b);
            }
            if *one == "portrait" {
                return named("a4");
            }
            if *one == "landscape" {
                return named("a4").map(|(w, h)| (h, w));
            }
            // 单长度 → 正方页
            match parse_length(one) {
                Some(LengthValue::Px(p)) => Some((p as f32, p as f32)),
                _ => None,
            }
        }
        [a, b] => {
            let base = named(a).or_else(|| named(b));
            let orient_is_landscape = *a == "landscape" || *b == "landscape";
            if let Some((w, h)) = base {
                // named 返回 portrait（w ≤ h）；landscape 交换两轴。
                return Some(if orient_is_landscape { (h, w) } else { (w, h) });
            }
            // `<length> <length>`（宽 高）
            match (parse_length(a), parse_length(b)) {
                (Some(LengthValue::Px(w)), Some(LengthValue::Px(h))) => Some((w as f32, h as f32)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// 解析 @page `margin` 描述符为像素 `(top, right, bottom, left)`。
///
/// 同 CSS `margin` 1-4 值简写：1 值四边同；2 值 `(top bottom, right left)`；
/// 3 值 `(top, right left, bottom)`；4 值 `(top, right, bottom, left)`。仅绝对长度
/// （px/in/cm/mm/pt/pc），相对单位 / 未知 / 空串 → `None`。
pub fn resolve_page_margin_px(margin: &str) -> Option<(f32, f32, f32, f32)> {
    use crate::values::{LengthValue, parse_length};
    let to_px = |s: &str| match parse_length(s) {
        Some(LengthValue::Px(p)) => Some(p as f32),
        _ => None,
    };
    let parts: Vec<&str> = margin.split_whitespace().collect();
    match parts.as_slice() {
        [a] => to_px(a).map(|v| (v, v, v, v)),
        [a, b] => Some((to_px(a)?, to_px(b)?, to_px(a)?, to_px(b)?)),
        [a, b, c] => Some((to_px(a)?, to_px(b)?, to_px(c)?, to_px(b)?)),
        [a, b, c, d] => Some((to_px(a)?, to_px(b)?, to_px(c)?, to_px(d)?)),
        _ => None,
    }
}
