//! CSS 扩展属性解析（文本、表格、交互、计数器、内容、引用、包含、列）。
//!
//! 视觉效果相关属性见 [`parse_extended_visual`]，边框图像和裁剪路径见 [`parse_extended_border`]。

use super::*;

// ── CSS text-overflow / table / caption / border-collapse / resize 值类型 ──

/// CSS text-overflow 值。
#[derive(Debug, Clone, PartialEq)]
pub enum TextOverflowValue {
    /// clip（默认值）— 裁剪溢出内容。
    Clip,
    /// ellipsis — 显示省略号。
    Ellipsis,
    /// 自定义字符串。
    String(String),
}

/// 解析 CSS text-overflow 属性值。
///
/// 支持 `clip`、`ellipsis` 和自定义字符串（带引号）。
pub fn parse_text_overflow(value: &str) -> Option<TextOverflowValue> {
    let v = value.trim();
    match v {
        "clip" => Some(TextOverflowValue::Clip),
        "ellipsis" => Some(TextOverflowValue::Ellipsis),
        s => {
            // 支持引号包裹的自定义字符串，如 `"…"` 或 `'...'`
            if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
                || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
            {
                let inner = &s[1..s.len() - 1];
                if inner.is_empty() {
                    return None;
                }
                Some(TextOverflowValue::String(inner.to_string()))
            } else {
                None
            }
        }
    }
}

/// CSS table-layout 值。
#[derive(Debug, Clone, PartialEq)]
pub enum TableLayoutValue {
    /// auto（默认值）— 自动表格布局。
    Auto,
    /// fixed — 固定表格布局。
    Fixed,
}

/// 解析 CSS table-layout 属性值。
pub fn parse_table_layout(value: &str) -> Option<TableLayoutValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(TableLayoutValue::Auto),
        "fixed" => Some(TableLayoutValue::Fixed),
        _ => None,
    }
}

/// CSS caption-side 值。
#[derive(Debug, Clone, PartialEq)]
pub enum CaptionSideValue {
    /// top（默认值）— 标题在表格上方。
    Top,
    /// bottom — 标题在表格下方。
    Bottom,
}

/// 解析 CSS caption-side 属性值。
pub fn parse_caption_side(value: &str) -> Option<CaptionSideValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "top" => Some(CaptionSideValue::Top),
        "bottom" => Some(CaptionSideValue::Bottom),
        _ => None,
    }
}

/// CSS border-collapse 值。
#[derive(Debug, Clone, PartialEq)]
pub enum BorderCollapseValue {
    /// separate（默认值）— 分离边框模型。
    Separate,
    /// collapse — 合并边框模型。
    Collapse,
}

/// 解析 CSS border-collapse 属性值。
pub fn parse_border_collapse(value: &str) -> Option<BorderCollapseValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "separate" => Some(BorderCollapseValue::Separate),
        "collapse" => Some(BorderCollapseValue::Collapse),
        _ => None,
    }
}

/// CSS resize 值。
#[derive(Debug, Clone, PartialEq)]
pub enum ResizeValue {
    /// none（默认值）— 不可调整大小。
    None,
    /// both — 水平和垂直均可调整。
    Both,
    /// horizontal — 仅水平。
    Horizontal,
    /// vertical — 仅垂直。
    Vertical,
    /// block — 块方向。
    Block,
    /// inline — 行内方向。
    Inline,
}

/// 解析 CSS resize 属性值。
pub fn parse_resize(value: &str) -> Option<ResizeValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" => Some(ResizeValue::None),
        "both" => Some(ResizeValue::Both),
        "horizontal" => Some(ResizeValue::Horizontal),
        "vertical" => Some(ResizeValue::Vertical),
        "block" => Some(ResizeValue::Block),
        "inline" => Some(ResizeValue::Inline),
        _ => None,
    }
}

/// CSS margin-trim 值（css-box-4 §margin-trim）。
///
/// 表示为四向边 flag（block-start / block-end / inline-start / inline-end），统一
/// 支持单值（`block` / `inline` / `both` / `block-start` / `block-end` /
/// `inline-start` / `inline-end`）与空格分隔组合（如 `block-start inline-start`）。
/// `<inset()>` 形式未实现。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MarginTrimValue {
    /// 裁剪块首边距（首子 margin-block-start）。
    pub block_start: bool,
    /// 裁剪块末边距（末子 margin-block-end）。
    pub block_end: bool,
    /// 裁剪行内首边距（首子 margin-inline-start）。
    pub inline_start: bool,
    /// 裁剪行内末边距（末子 margin-inline-end）。
    pub inline_end: bool,
}

impl MarginTrimValue {
    /// 全 false（`none`，默认）。
    pub const NONE: Self = Self {
        block_start: false,
        block_end: false,
        inline_start: false,
        inline_end: false,
    };
}

/// 解析 CSS margin-trim 属性值（css-box-4）。
///
/// 支持：`none`、`block`、`inline`、`both`、`block-start`、`block-end`、
/// `inline-start`、`inline-end`，以及空格分隔的组合（如 `block-start inline-start`）。
/// `none` 仅单独合法（与其他 token 混用 → 非法）；未识别 token → None（整条声明非法）。
pub fn parse_margin_trim(value: &str) -> Option<MarginTrimValue> {
    let tokens: Vec<&str> = value.split_ascii_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    if tokens.len() == 1 && tokens[0].eq_ignore_ascii_case("none") {
        return Some(MarginTrimValue::NONE);
    }
    let mut v = MarginTrimValue::NONE;
    for tok in tokens {
        match tok.to_ascii_lowercase().as_str() {
            "block" => {
                v.block_start = true;
                v.block_end = true;
            }
            "inline" => {
                v.inline_start = true;
                v.inline_end = true;
            }
            "both" => {
                v.block_start = true;
                v.block_end = true;
                v.inline_start = true;
                v.inline_end = true;
            }
            "block-start" => v.block_start = true,
            "block-end" => v.block_end = true,
            "inline-start" => v.inline_start = true,
            "inline-end" => v.inline_end = true,
            // none 与其他 token 混用 / 未识别 token → 非法。
            _ => return None,
        }
    }
    Some(v)
}

// ── CSS Interaction / Performance Hint 值类型 ──────────────────────────

/// CSS overscroll-behavior 值。
#[derive(Debug, Clone, PartialEq)]
pub enum OverscrollBehaviorValue {
    /// auto（默认值）— 浏览器默认滚动溢出行为。
    Auto,
    /// contain — 阻止滚动链传播到祖先元素。
    Contain,
    /// none — 阻止滚动链和默认溢出行为。
    None,
}

/// 解析 CSS overscroll-behavior 属性值。
pub fn parse_overscroll_behavior(value: &str) -> Option<OverscrollBehaviorValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(OverscrollBehaviorValue::Auto),
        "contain" => Some(OverscrollBehaviorValue::Contain),
        "none" => Some(OverscrollBehaviorValue::None),
        _ => None,
    }
}

/// CSS touch-action 值。
#[derive(Debug, Clone, PartialEq)]
pub enum TouchActionValue {
    /// auto（默认值）— 浏览器处理所有触摸操作。
    Auto,
    /// none — 禁用所有触摸操作。
    None,
    /// pan-x — 仅允许水平平移。
    PanX,
    /// pan-y — 仅允许垂直平移。
    PanY,
    /// pan-x pan-y — 允许水平和垂直平移。
    PanXPanY,
    /// manipulation — 仅允许平移和缩放（禁用双击缩放）。
    Manipulation,
}

/// 解析 CSS touch-action 属性值。
pub fn parse_touch_action(value: &str) -> Option<TouchActionValue> {
    let v = value.trim().to_ascii_lowercase();
    match v.as_str() {
        "auto" => Some(TouchActionValue::Auto),
        "none" => Some(TouchActionValue::None),
        "pan-x" => Some(TouchActionValue::PanX),
        "pan-y" => Some(TouchActionValue::PanY),
        "pan-x pan-y" | "pan-y pan-x" => Some(TouchActionValue::PanXPanY),
        "manipulation" => Some(TouchActionValue::Manipulation),
        _ => None,
    }
}

/// CSS user-select 值。
#[derive(Debug, Clone, PartialEq)]
pub enum UserSelectValue {
    /// auto（默认值）— 由浏览器决定。
    Auto,
    /// text — 可选择文本。
    Text,
    /// none — 禁止选择。
    None,
    /// all — 点击即全选。
    All,
    /// contain — 选择限制在元素内。
    Contain,
}

/// 解析 CSS user-select 属性值。
pub fn parse_user_select(value: &str) -> Option<UserSelectValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(UserSelectValue::Auto),
        "text" => Some(UserSelectValue::Text),
        "none" => Some(UserSelectValue::None),
        "all" => Some(UserSelectValue::All),
        "contain" => Some(UserSelectValue::Contain),
        _ => None,
    }
}

/// CSS will-change 值。
#[derive(Debug, Clone, PartialEq)]
pub enum WillChangeValue {
    /// auto（默认值）— 无特别提示。
    Auto,
    /// scroll-position — 预期滚动位置会变化。
    ScrollPosition,
    /// contents — 预期内容会变化。
    Contents,
    /// 自定义属性名（如 transform、opacity）。
    Custom(String),
}

/// 解析 CSS will-change 属性值。
pub fn parse_will_change(value: &str) -> Option<WillChangeValue> {
    let v = value.trim().to_ascii_lowercase();
    match v.as_str() {
        "auto" => Some(WillChangeValue::Auto),
        "scroll-position" => Some(WillChangeValue::ScrollPosition),
        "contents" => Some(WillChangeValue::Contents),
        _ => {
            // 接受任意标识符（如 transform、opacity、top、left）
            if v.is_empty() {
                return None;
            }
            // 简单验证：只包含字母、数字、连字符
            if v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                Some(WillChangeValue::Custom(v))
            } else {
                None
            }
        }
    }
}

/// 解析单个 will-change 标识符（非 auto/scroll-position/contents 的 custom-ident）。
fn parse_will_change_ident(token: &str) -> Option<WillChangeValue> {
    let t = token.trim().to_ascii_lowercase();
    match t.as_str() {
        "scroll-position" => Some(WillChangeValue::ScrollPosition),
        "contents" => Some(WillChangeValue::Contents),
        // `<custom-ident>` excludes CSS-wide keywords/default；will-change 另
        // 外排除 will-change/none/all（css-will-change-1 §will-change-property）。
        // auto 仅作为整体值合法，不能混入 ident 列表。
        "" | "auto" | "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "revert-rule" | "default"
        | "will-change" | "none" | "all" => None,
        _ => {
            if t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                Some(WillChangeValue::Custom(t))
            } else {
                None
            }
        }
    }
}

/// 解析 will-change 多 ident 列表（CSS Will Change：`auto | scroll-position | contents | <custom-ident>+`）。
/// `auto` → 空 Vec（默认值）；否则按 `#` 语法使用逗号分隔，逐个解析 ident，任一失败 → None。
/// 空 Vec = auto。
pub fn parse_will_change_list(value: &str) -> Option<Vec<WillChangeValue>> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("auto") {
        return Some(Vec::new());
    }
    // https://drafts.csswg.org/css-will-change-1/#will-change
    // `#` is comma-separated; whitespace alone must not create a second item.
    let mut list = Vec::new();
    for item in v.split(',') {
        let item = item.trim();
        if item.is_empty() {
            return None;
        }
        list.push(parse_will_change_ident(item)?);
    }
    Some(list)
}

/// CSS pointer-events 值。
#[derive(Debug, Clone, PartialEq)]
pub enum PointerEventsValue {
    /// auto（默认值）— 元素是指针事件的目标。
    Auto,
    /// bounding-box（css-ui-4：HTML 元素新值域，元素边界盒为指针事件目标）。
    BoundingBox,
    /// none — 元素不是指针事件的目标。
    None,
    /// visiblePainted — SVG：可见且填充/描边区域。
    VisiblePainted,
    /// visibleFill — SVG：可见且填充区域。
    VisibleFill,
    /// visibleStroke — SVG：可见且描边区域。
    VisibleStroke,
    /// visible — SVG：可见区域。
    Visible,
    /// painted — SVG：填充/描边区域（不论可见性）。
    Painted,
    /// fill — SVG：填充区域。
    Fill,
    /// stroke — SVG：描边区域。
    Stroke,
    /// all — SVG：所有区域。
    All,
    /// inherit — 显式继承。
    Inherit,
}

/// 解析 CSS pointer-events 属性值。
pub fn parse_pointer_events(value: &str) -> Option<PointerEventsValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(PointerEventsValue::Auto),
        "bounding-box" => Some(PointerEventsValue::BoundingBox),
        "none" => Some(PointerEventsValue::None),
        "visiblepainted" => Some(PointerEventsValue::VisiblePainted),
        "visiblefill" => Some(PointerEventsValue::VisibleFill),
        "visiblestroke" => Some(PointerEventsValue::VisibleStroke),
        "visible" => Some(PointerEventsValue::Visible),
        "painted" => Some(PointerEventsValue::Painted),
        "fill" => Some(PointerEventsValue::Fill),
        "stroke" => Some(PointerEventsValue::Stroke),
        "all" => Some(PointerEventsValue::All),
        "inherit" => Some(PointerEventsValue::Inherit),
        _ => None,
    }
}

// ── CSS Counter 值类型 ──────────────────────────────────────────────

/// CSS counter-increment / counter-reset 单个计数器操作值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct CounterActionValue {
    /// 计数器名称。
    pub name: String,
    /// 增量或重置值，None 表示默认（increment=1, reset=0）。
    ///
    /// R2473：i64（原 i32）—— CSS 计数器值在规范上无界，CJK counter 测试用 10^16 量级
    /// counter-reset（simp/trad-chinese 等），i32 会静默溢出丢弃声明。i64 覆盖到 ~9.2×10^18。
    pub value: Option<i64>,
    /// `reversed(name)` 形（css-lists-3 §counter-reset：仅 counter-reset 文法
    /// 合法——列表 reversed 序计数；counter-increment/counter-set 无此形）。
    pub reversed: bool,
}

/// 解析单个计数器操作值。
///
/// 格式：`"counter-name"` 或 `"counter-name 5"`。
pub fn parse_counter_action(input: &str) -> Option<CounterActionValue> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    let parts: Vec<&str> = input.split_whitespace().collect();
    let name = parts.first()?.to_string();
    // https://drafts.csswg.org/css-lists-3/#propdef-counter-reset
    // Counter names are custom identifiers; extra numeric-looking tokens must not be reclassified
    // as counter names after an invalid integer.
    if !is_counter_name(&name) {
        return None;
    }
    let value = if parts.len() > 1 {
        if parts.len() != 2 {
            return None;
        }
        Some(parts[1].parse::<i64>().ok()?)
    } else {
        None
    };
    Some(CounterActionValue {
        name,
        value,
        reversed: false,
    })
}

/// `reversed(name)` 形拆解：关键字 ASCII 大小写不敏感（CSS 关键字词法），括号内
/// <counter-style-name>（custom-ident 文法——css-wide 关键字/none/default 排除，
/// 不含括号形）。css-lists-3 §counter-reset。
/// <https://drafts.csswg.org/css-lists-3/#counter-reset>
fn reversed_counter_name(token: &str) -> Option<&str> {
    let open = token.find('(')?;
    let inner = token.get(open + 1..token.len().checked_sub(1)?)?;
    if !token[..open].eq_ignore_ascii_case("reversed")
        || !token.ends_with(')')
        || inner.contains('(')
        || inner.contains(')')
        || !is_counter_name(inner)
    {
        return None;
    }
    Some(inner)
}

fn is_counter_name(name: &str) -> bool {
    // `default` 保留（css-counter-styles-3 §counter-style-name；counter-increment
    // invalid 语料 `default 1` 拒形驱动，valid 语料零 default 名形）。
    if matches!(
        name.to_ascii_lowercase().as_str(),
        "none" | "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "default"
    ) {
        return false;
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '-' || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

/// 解析计数器操作列表。
///
/// 格式：`"section 1 subsection"` → `[CounterActionValue { name: "section", value: Some(1) }, CounterActionValue { name: "subsection", value: None }]`。
/// 特殊值 `"none"` 返回空列表。
pub fn parse_counter_list(input: &str) -> Option<Vec<CounterActionValue>> {
    let input = input.trim();
    if input.eq_ignore_ascii_case("none") {
        return Some(vec![]);
    }
    let mut result = Vec::new();
    let mut tokens = input.split_whitespace().peekable();
    while let Some(name) = tokens.next() {
        if !is_counter_name(name) {
            return None;
        }
        // 检查下一个 token 是否为整数
        let value = if tokens.peek().is_some_and(|t| t.parse::<i64>().is_ok()) {
            tokens.next().and_then(|t| t.parse::<i64>().ok())
        } else {
            None
        };
        result.push(CounterActionValue {
            name: name.to_string(),
            value,
            reversed: false,
        });
    }
    if result.is_empty() {
        return None;
    }
    Some(result)
}

/// [`parse_counter_list`] sibling ctx 变体：整数 token 为数学函数形时按
/// <integer> 文法位求值（CSS Values 4 §10.5 型别表 + CSS Values 5
/// §tree-counting；tree-counting 页 `counter-increment: foo calc(sibling-count())`
/// computed 'foo 5' 断言驱动）。top-level 空白分词（括号内空白不分词——
/// `calc(2 * x)` 保持单 token）。
/// <https://drafts.csswg.org/css-values-5/#tree-counting>
pub fn parse_counter_list_with_sibling(input: &str, sibling: Option<(u64, u64)>) -> Option<Vec<CounterActionValue>> {
    let input = input.trim();
    if input.eq_ignore_ascii_case("none") {
        return Some(vec![]);
    }
    let tokens = super::transform_helpers::split_top_level_whitespace_args(input)?;
    let mut result = Vec::new();
    let mut iter = tokens.iter().copied().peekable();
    while let Some(name) = iter.next() {
        // `reversed(name)` 形（css-lists-3 §counter-reset 专属——reversed 序计数；
        // counter-increment 文法无此形，apply 站 counter-increment 臂拒 reversed
        // 位，本解析供 reset/increment 双属性共用）。整数位可省（缺省 0——
        // 序列化站 default），后随整数 token 消费。
        // <https://drafts.csswg.org/css-lists-3/#counter-reset>
        if let Some(inner) = reversed_counter_name(name) {
            let value = match iter.peek().copied() {
                Some(t) if t.parse::<i64>().is_ok() => {
                    iter.next();
                    t.parse::<i64>().ok()
                }
                _ => None,
            };
            result.push(CounterActionValue {
                name: inner.to_string(),
                value,
                reversed: true,
            });
            continue;
        }
        if !is_counter_name(name) {
            return None;
        }
        // 下一 token 为整数（字面或数学形）则消费；否则整数位缺省。
        let value = match iter.peek().copied() {
            Some(t) if t.parse::<i64>().is_ok() => {
                iter.next();
                t.parse::<i64>().ok()
            }
            // math 形守卫：函数形必含 `(`，custom-ident 不含——名后跟名形
            // （counter-increment-computed `myCounter otherCounter -8`）此前
            // 误吞名 token 送 parse_math_function 整拒。`reversed(` 形同理留给
            // 下一轮名 token 臂（混形 `section reversed(chapter) 3`）。
            Some(t) if t.contains('(') && reversed_counter_name(t).is_none() => {
                let expr = parse_math_function(t)?;
                if !calc_expr_is_number(&expr) {
                    return None;
                }
                let v = match sibling {
                    Some((ordinal, count)) => eval_calc_with_context(
                        &expr,
                        &CalcContext {
                            sibling_ordinal: Some(ordinal),
                            sibling_count: Some(count),
                            ..Default::default()
                        },
                    )?,
                    None => eval_calc(&expr, None)?,
                };
                if !v.is_finite() {
                    return None;
                }
                iter.next();
                Some(v.round() as i64)
            }
            // 名后跟名形：整数位缺省，名 token 留给下一轮。
            Some(_) | None => None,
        };
        result.push(CounterActionValue {
            name: name.to_string(),
            value,
            reversed: false,
        });
    }
    if result.is_empty() {
        return None;
    }
    Some(result)
}

/// counter-increment 写面文法门：仅文法裁决、不求值（CSS Lists 3 §counter-increment
/// `[ <counter-name> <integer>? ]#`，<https://drafts.csswg.org/css-lists-3/#counter-increment>）。
/// 名 = <custom-ident>（[`is_counter_name`]——css-wide 关键字与 `none` 排除），
/// 整数位 = <integer> 字面或 <math-function> 形（型别 <number>；求值延后到 apply
/// 站——supports/写面门无容器 ctx，eval fail-closed 会误拒 `sign(2cqw - 10px)`
/// 类合法形）。`none` 单置返空列表。非法形返 None：`none chapter`（none 非单置）、
/// `reversed(chapter)`（counter-reset 专属；custom-ident 文法不含括号）、首位非名
/// （`3`/`99 imagenum`）、顶层逗号分隔（`section -1, imagenum 99`）、非整数槽
/// （`section 3.14`）、css-wide 关键字带后缀（`inherit 1`）。
pub fn parse_counter_list_grammar(input: &str) -> Option<Vec<CounterActionValue>> {
    let input = input.trim();
    if input.eq_ignore_ascii_case("none") {
        return Some(vec![]);
    }
    let tokens = super::transform_helpers::split_top_level_whitespace_args(input)?;
    // counter 文法无逗号分隔；math 形内逗号合法（`min(1px, 2px)` 括号内
    // 不分词单 token，`(` 存在豁免）。
    if tokens.iter().any(|t| !t.contains('(') && t.contains(',')) {
        return None;
    }
    let mut result = Vec::new();
    let mut iter = tokens.iter().copied().peekable();
    while let Some(name) = iter.next() {
        if !is_counter_name(name) {
            return None;
        }
        // 整数位文法（不消费求值）：字面 <integer> 或 math 形（型别 <number>，
        // `reversed(chapter)` 等非数学函数名单形拒）。
        if let Some(t) = iter.peek().copied() {
            if t.parse::<i64>().is_ok() || t.contains('(') {
                if t.contains('(') {
                    let expr = parse_math_function(t)?;
                    if !calc_expr_is_number(&expr) {
                        return None;
                    }
                }
                iter.next();
            }
        }
        // 文法门不求值：value 位 None（求值在 apply 站
        // [`parse_counter_list_with_sibling`]）。
        result.push(CounterActionValue {
            name: name.to_string(),
            value: None,
            reversed: false,
        });
    }
    if result.is_empty() {
        return None;
    }
    Some(result)
}

// ── CSS Content 值类型 ──────────────────────────────────────────────

/// CSS content 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum ContentValue {
    /// normal（默认值）。
    Normal,
    /// none。
    None,
    /// 字符串内容。
    String(String),
    /// attr() 函数引用。
    Attr(String),
    /// counter() 函数引用。
    Counter {
        /// 计数器名称。
        name: String,
        /// 可选的列表样式类型。
        style: Option<String>,
    },
    /// counters() 函数引用（嵌套计数器，CSS Lists 3 §counter-functions）。
    /// `counters(name, sep[, style])`：取计数器在所有祖先作用域的值，按 sep 拼接
    ///（如嵌套 `<ol>` 生成 "1.2.1"）。
    Counters {
        /// 计数器名称。
        name: String,
        /// 分隔字符串（引号字面量内容，可为空串或含逗号）。
        separator: String,
        /// 可选的列表样式类型。
        style: Option<String>,
    },
    /// `url(...)` 图片引用（generated content image，如 `content: url(icon.png)`）。
    /// R1988：伪元素 content:url() 渲染为替换图片。
    Url(String),
    /// 渐变函数（`linear-gradient(...)` / `radial-gradient(...)` / `conic-gradient(...)` 及
    /// repeating 变体）——R4045（CSS Content 3 §content-property：content 值接受 \<image\>，
    /// 渐变是 image 的子类型）。元素 content:\<gradient\> → element-becomes-replaced-with-
    /// gradient，按 content 盒绘制渐变。
    Gradient(crate::values::parse_transform::GradientValue),
    /// image-set() 响应式图像（css-content-3 #content-property：content-list
    /// 接受 `<image>`，image-set 是 image 子型；g46 content×image-set 支持门刀）。
    /// 内层复用 background-image 同一选项文法单实现点
    ///（[`parse_extended_visual::parse_image_set_value`]）。
    ImageSet(crate::values::ImageSetValue),
    /// filter(<image>, <filter-value-list>?) 图像函数（filter-effects-1 #FilterCSSImageValue，
    /// R5022）——content 接受 \<image\>，filter() 是 image 的函数形态。内层限 url/gradient/
    /// filter（\<image\> 语法域）；滤镜列表空 = 无滤镜等价内层图像。
    Filtered {
        /// 被滤镜的内层图像（url / gradient / 嵌套 filter）。
        image: Box<ContentValue>,
        /// 空格分隔的滤镜函数列表（filter 属性同一语法，可为空）。
        filters: Vec<crate::values::FilterValue>,
    },
    /// light-dark(L, D) — CSS Color 5 图像上下文分支函数（content-list 接受
    /// \<image\>；https://drafts.csswg.org/css-color-5/#funcdef-light-dark）。恰两参，
    /// 各支为 \<image\> 语法域（url/gradient/image-set/filter/嵌套 light-dark；支内
    /// none 合法——https://drafts.csswg.org/css-color-5/#valdef-light-dark-none，
    /// computed 期展开为 image(transparent)）；字符串/counter/attr/色值支经分域门
    /// 自然拒绝。声明期暂存双支 AST，computed 期按 used color-scheme 选支展开。
    LightDark {
        /// light 支图像（按 used scheme 为 light 时选中）。
        light: Box<ContentValue>,
        /// dark 支图像（按 used scheme 为 dark 时选中）。
        dark: Box<ContentValue>,
    },
    /// 多 item 混合内容序列（如 `content: "Chapter " counter(c) ": "`）。
    /// CSS Content §content-property：content 值可是多个 component value 串联，
    /// 字符串与 counter() 交替（counter() 真实用法）。仅 string + counter() item；
    /// 含 url()/attr() 的多 item 暂不支持（defer，回退 None 同旧行为）。
    List(Vec<ContentListItem>),
}

impl ContentValue {
    /// filter() 包裹时返回内层图像，否则返回自身（消费方递归剥壳用，R5022）。
    pub fn inner(&self) -> &ContentValue {
        match self {
            ContentValue::Filtered { image, .. } => image,
            other => other,
        }
    }
}

/// content 混合序列的单个 item（CSS Content §content-property 多 component value）。
#[derive(Debug, Clone, PartialEq)]
pub enum ContentListItem {
    /// 字符串字面量。
    Str(String),
    /// counter(name[, style]) 引用。
    Counter {
        /// 计数器名称。
        name: String,
        /// 可选的列表样式类型。
        style: Option<String>,
    },
    /// counters(name, sep[, style]) 引用（嵌套计数器）。
    Counters {
        /// 计数器名称。
        name: String,
        /// 分隔字符串。
        separator: String,
        /// 可选的列表样式类型。
        style: Option<String>,
    },
    /// url(...) 图片项（R5237，CSS Content §content-property：序列内的 \<image\> 项，
    /// 如 `content: counter(c) url(icon.png) " label"`；单 item url 仍走 ContentValue::Url）。
    Url(String),
    /// attr(name) 属性引用项（R5237；单 item attr 仍走 ContentValue::Attr）。
    Attr(String),
    /// open-quote（CSS2 §12.4：按 quotes 属性与引号嵌套深度产出开引号字形，深度 +1）。
    OpenQuote,
    /// close-quote（CSS2 §12.4：深度 -1 并产出匹配闭引号字形；深度已 0 时无字形）。
    CloseQuote,
    /// no-open-quote（CSS2 §12.4：不产出字形，引号嵌套深度 +1）。
    NoOpenQuote,
    /// no-close-quote（CSS2 §12.4：不产出字形，引号嵌套深度 -1）。
    NoCloseQuote,
}

/// 若 input 恰为单个完整函数调用 `fn_open ... )`（fn_open 含末尾 '('，如 "counter("），
/// 且匹配闭括号在 input 末尾（无后续 token = 单 item），返回括号内 inner（已 trim）。
///
/// 替代 `input.ends_with(')')` 的宽松匹配——后者会误匹配多 item 序列（首 fn( + 末 )）
/// 或未平衡输入（如 `counter(c counter(d)`）。单 item 分支须确保只捕获真单 item，
/// 多 item / 畸形交由 parse_content_list 或返回 None。
fn extract_single_function_inner<'a>(input: &'a str, fn_open: &str) -> Option<&'a str> {
    // https://www.w3.org/TR/css-syntax-3/#consume-function
    // 函数名后须紧随 '('；边界切片须 char-boundary 安全（非 ASCII 前缀/后缀的
    // content 值如 `"中文"url(x.png)` 不得 panic——R3754 reftest 崩溃归因）。
    if input.len() < fn_open.len() || !input.is_char_boundary(fn_open.len()) {
        return None;
    }
    if !input.get(..fn_open.len())?.eq_ignore_ascii_case(fn_open) {
        return None;
    }
    let bytes = input.as_bytes();
    let mut depth = 1i32; // fn_open 末尾的 '(' 已开一层
    let mut i = fn_open.len();
    while i < bytes.len() && depth > 0 {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    // 须平衡（depth==0）且匹配 ) 在末尾（i==len，无后续 token）才是单 item。
    if depth != 0 || i != input.len() {
        return None;
    }
    let tail = input.len() - 1;
    if !input.is_char_boundary(tail) {
        return None;
    }
    Some(input[fn_open.len()..tail].trim())
}

/// 解析 CSS content 属性值。
///
/// 支持格式：`normal`、`none`、字符串、`attr(name)`、`counter(name)` 或 `counter(name, style)`、
/// `url(...)`（R1988 generated content image，伪元素 content:url() 渲染为替换图片）、
/// 多 item 混合序列（`"Chapter " counter(c)`，CSS Content §content-property）。
pub fn parse_content(input: &str) -> Option<ContentValue> {
    let input = input.trim();
    if input.eq_ignore_ascii_case("normal") {
        return Some(ContentValue::Normal);
    }
    if input.eq_ignore_ascii_case("none") {
        return Some(ContentValue::None);
    }
    // 多 item 混合内容优先（如 `"Chapter " counter(c) ": "`）。须在单 item 分支之前：
    // 单 counter() 分支用 ends_with(')') 会误匹配多 item 输入（首 counter( + 末 )），
    // 故先让 parse_content_list 拦截 ≥2 item 序列；单 item 它返回 None，自然落回下方分支。
    if let Some(v) = parse_content_list(input) {
        return Some(v);
    }
    // 字符串：引号包裹
    if (input.starts_with('"') && input.ends_with('"')) || (input.starts_with('\'') && input.ends_with('\'')) {
        if input.len() < 2 {
            return None;
        }
        return Some(ContentValue::String(input[1..input.len() - 1].to_string()));
    }
    // attr(name) — CSS Values §4：函数名大小写不敏感（ATTR ≡ attr）；属性名内容保持原样。
    if let Some(inner) = extract_single_function_inner(input, "attr(") {
        if inner.is_empty() {
            return None;
        }
        return Some(ContentValue::Attr(inner.to_string()));
    }
    // counter(name) 或 counter(name, style)
    // counter(name[, style]) — CSS Values §4：函数名大小写不敏感（COUNTER ≡ counter）；计数器名/样式保持原样。
    if let Some(inner) = extract_single_function_inner(input, "counter(") {
        let (name, style) = parse_counter_call_args(inner)?;
        return Some(ContentValue::Counter { name, style });
    }
    // counters(name, sep[, style]) — CSS Lists 3 §counter-functions：嵌套计数器，函数名大小写不敏感。
    // sep 为引号字符串（可含逗号，故不能按逗号简单 split）；name/sep/style 保持原样。
    if let Some(inner) = extract_single_function_inner(input, "counters(") {
        let (name, separator, style) = parse_counters_call_args(inner)?;
        return Some(ContentValue::Counters { name, separator, style });
    }
    // url(...) — generated content image（R1988）。支持引号包裹的 url："url('x.png')" / 'url("x.png")'。
    if let Some(inner) = extract_single_function_inner(input, "url(") {
        let url = super::parse_extended_visual::parse_css_url_payload(inner)?;
        return Some(ContentValue::Url(url));
    }
    // filter(<image>, <filter-value-list>?) 图像函数（filter-effects-1 #FilterCSSImageValue，
    // R5022）——首个顶层逗号分参（内层渐变的逗号不越级），image 递归限 \<image\> 语法域
    //（url/gradient/filter，其余 content 值如 counter 非图像拒收），filter 列表复用
    // filter 属性同一语法；单参形态 filter(<image>) = 空滤镜。
    if let Some(args) = extract_single_function_inner(input, "filter(") {
        let (image_part, filters_part) = match super::parse_extended_visual::split_top_level_comma(args) {
            Some((l, r)) => (l, Some(r)),
            None => (args, None),
        };
        let image = parse_content_image(image_part)?;
        let filters = match filters_part {
            Some(f) => super::parse_extended_visual::parse_filter_list(f)?,
            None => Vec::new(),
        };
        return Some(ContentValue::Filtered {
            image: Box::new(image),
            filters,
        });
    }
    // 渐变函数（R4045，CSS Content 3：content 接受 \<image\>，渐变为 image 子类型）。
    // 函数名大小写不敏感（LINEAR-GRADIENT ≡ linear-gradient）；函数体内的大小写/空白由
    // parse_gradient 自行处理。非渐变函数 parse_gradient 返 None 自然回落。
    if input.contains('(')
        && let Some(g) = super::parse_transform::parse_gradient(input)
    {
        return Some(ContentValue::Gradient(g));
    }
    // image-set() 响应式图像（g46，css-content-3 #content-property：content-list
    // 接受 `<image>`）：复用 background-image 选项文法单实现点；`-webkit-` 别名
    // parse 期剥除。置于渐变分支后（image-set 非渐变函数，parse_gradient 返 None
    // 不冲突）。
    if let Some(is) = super::parse_extended_visual::parse_image_set_value(input) {
        return Some(ContentValue::ImageSet(is));
    }
    // light-dark(L, D)（css-color-5 §funcdef-light-dark 图像上下文）：恰两参顶层
    // 逗号，各支 <image> 语法域递归（支内 none 合法，[#valdef-light-dark-none]）。
    // 色值/字符串/counter 支经分域门自然拒绝。
    if let Some(inner) = extract_single_function_inner(input, "light-dark(") {
        let (light_part, dark_part) = super::parse_extended_visual::split_top_level_comma(inner)?;
        // 三参及以上：首个顶层逗号右侧仍有顶层逗号 → 非法（arity 判定）。
        if super::parse_extended_visual::split_top_level_comma(dark_part).is_some() {
            return None;
        }
        let light = parse_content_light_dark_branch(light_part.trim())?;
        let dark = parse_content_light_dark_branch(dark_part.trim())?;
        return Some(ContentValue::LightDark {
            light: Box::new(light),
            dark: Box::new(dark),
        });
    }
    None
}

/// 解析 content light-dark 支的 \<image\> 语法域（css-color-5 §funcdef-light-dark
/// 图像上下文）：url/gradient/image-set/filter/嵌套 light-dark + none
///（#valdef-light-dark-none 支内语义——computed 期展开透明图像）；
/// string/counter/attr/list/normal 非图像拒收。
fn parse_content_light_dark_branch(input: &str) -> Option<ContentValue> {
    match parse_content(input)? {
        v @ ContentValue::None
        | v @ ContentValue::Url(_)
        | v @ ContentValue::Gradient(_)
        | v @ ContentValue::ImageSet(_)
        | v @ ContentValue::Filtered { .. }
        | v @ ContentValue::LightDark { .. } => Some(v),
        _ => None,
    }
}

/// 解析 content 的 \<image\> 语法域（filter() 图像函数内层递归用）：仅 url/gradient/
/// image-set/filter 合法，其余 content 值（string/counter/attr/none/normal/list）
/// 非图像拒收。
fn parse_content_image(input: &str) -> Option<ContentValue> {
    match parse_content(input)? {
        v @ ContentValue::Url(_)
        | v @ ContentValue::Gradient(_)
        | v @ ContentValue::ImageSet(_)
        | v @ ContentValue::Filtered { .. } => Some(v),
        _ => None,
    }
}

/// 解析 content 多 item 混合序列。返回 List 当且仅当 ≥2 个合法 string/counter item；
/// 否则 None（单 item 由 parse_content 上方分支处理，畸形/含不支持函数亦 None）。
fn parse_content_list(input: &str) -> Option<ContentValue> {
    let bytes = input.as_bytes();
    let mut items: Vec<ContentListItem> = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        // 跳过空白
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        if bytes[pos] == b'"' || bytes[pos] == b'\'' {
            // 引号字符串（转义解码与单 item String 分支一致：取原始子串）
            let quote = bytes[pos];
            pos += 1;
            let start = pos;
            while pos < bytes.len() && bytes[pos] != quote {
                pos += 1;
            }
            if pos >= bytes.len() {
                return None; // 未闭合引号
            }
            items.push(ContentListItem::Str(input[start..pos].to_string()));
            pos += 1; // 消费闭合引号
        } else {
            // 函数 token：读 ident 后须紧跟 '('；ident 含 '-'（open-quote 等关键字，
            // R5237）。含 '-' 的未知 ident 若无 '(' 仍 None，与旧行为一致。
            let id_start = pos;
            while pos < bytes.len() && (bytes[pos].is_ascii_alphabetic() || bytes[pos] == b'-') {
                pos += 1;
            }
            let ident = &input[id_start..pos];
            // 引号关键字（CSS2 §12.4）：裸 ident 无括号（open-quote / close-quote /
            // no-open-quote / no-close-quote，大小写不敏感同 CSS 关键字口径）。
            if ident.eq_ignore_ascii_case("open-quote") {
                items.push(ContentListItem::OpenQuote);
                continue;
            } else if ident.eq_ignore_ascii_case("close-quote") {
                items.push(ContentListItem::CloseQuote);
                continue;
            } else if ident.eq_ignore_ascii_case("no-open-quote") {
                items.push(ContentListItem::NoOpenQuote);
                continue;
            } else if ident.eq_ignore_ascii_case("no-close-quote") {
                items.push(ContentListItem::NoCloseQuote);
                continue;
            }
            if ident.is_empty() || pos >= bytes.len() || bytes[pos] != b'(' {
                return None; // 非法 token
            }
            // 消费平衡括号
            let inner_start = pos + 1;
            let mut depth = 1;
            pos += 1;
            while pos < bytes.len() && depth > 0 {
                match bytes[pos] {
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    _ => {}
                }
                pos += 1;
            }
            if depth != 0 {
                return None; // 未闭合括号
            }
            let inner = input[inner_start..pos - 1].trim();
            if ident.eq_ignore_ascii_case("counter") {
                let (name, style) = parse_counter_call_args(inner)?;
                items.push(ContentListItem::Counter { name, style });
            } else if ident.eq_ignore_ascii_case("counters") {
                let (name, separator, style) = parse_counters_call_args(inner)?;
                items.push(ContentListItem::Counters { name, separator, style });
            } else if ident.eq_ignore_ascii_case("url") {
                // R5237：序列内 url() 图片项（载荷解析与单 item url 分支同源）。
                let url = super::parse_extended_visual::parse_css_url_payload(inner)?;
                items.push(ContentListItem::Url(url));
            } else if ident.eq_ignore_ascii_case("attr") {
                // R5237：序列内 attr() 项（空 inner 拒收，同单 item attr 分支）。
                if inner.is_empty() {
                    return None;
                }
                items.push(ContentListItem::Attr(inner.to_string()));
            } else {
                // 其余函数在多 item 序列不支持 → None（defer，同旧行为）
                return None;
            }
        }
    }
    // ≥2 item 恒 List；单 item 仅引号关键字入 List（它们无单 item 表示，且旧解析
    // 对单关键字返 None——`content: open-quote` 旧形态整体无生成内容，新形态注入
    // 单引号字形/深度项）。单 string/counter/url/attr 仍由 parse_content 单 item
    // 分支处理（此处返回 None 自然落回），保持既有计算值表示不变。
    if items.len() >= 2
        || (items.len() == 1
            && matches!(
                items[0],
                ContentListItem::OpenQuote
                    | ContentListItem::CloseQuote
                    | ContentListItem::NoOpenQuote
                    | ContentListItem::NoCloseQuote
            ))
    {
        Some(ContentValue::List(items))
    } else {
        None
    }
}

/// 解析 counter() 函数参数 inner（`name` 或 `name, style`）。
fn parse_counter_call_args(inner: &str) -> Option<(String, Option<String>)> {
    if inner.is_empty() {
        return None;
    }
    let parts: Vec<&str> = inner.split(',').map(|s| s.trim()).collect();
    if parts.len() > 2 {
        return None;
    }
    let name = parts.first()?.to_string();
    if !is_counter_name(&name) {
        return None;
    }
    let style = if parts.len() > 1 {
        if parts[1].is_empty() {
            return None;
        }
        Some(parts[1].to_string())
    } else {
        None
    };
    Some((name, style))
}

/// 解析 counters() 函数参数 inner（`name, sep` 或 `name, sep, style`）。
///
/// CSS Lists 3：`counters(<counter-name>, <string>, <counter-style>?)`。sep 为引号字符串，
/// **可含逗号**（如 `counters(c, ", ")`），故不可按逗号 split——须先取首逗号前的 name，
/// 再解析引号包裹的 separator，最后取可选 `, style`。返回 (name, separator, optional style)。
fn parse_counters_call_args(inner: &str) -> Option<(String, String, Option<String>)> {
    let inner = inner.trim();
    // name = 首个逗号前的 ident（计数器名不含逗号）。
    let comma1 = inner.find(',')?;
    let name = inner[..comma1].trim().to_string();
    if !is_counter_name(&name) {
        return None;
    }
    let rest = inner[comma1 + 1..].trim();
    // separator 须为引号字符串（" 或 '）。
    let bytes = rest.as_bytes();
    if bytes.is_empty() || (bytes[0] != b'"' && bytes[0] != b'\'') {
        return None;
    }
    let quote = bytes[0];
    let mut i = 1;
    while i < bytes.len() && bytes[i] != quote {
        i += 1;
    }
    if i >= bytes.len() {
        return None; // 未闭合引号
    }
    let separator = rest[1..i].to_string();
    let after = rest[i + 1..].trim();
    // 可选 `, style`。
    let style = if after.is_empty() {
        None
    } else {
        let after = after.strip_prefix(',').map(str::trim)?;
        if after.is_empty() {
            return None; // 尾随逗号无 style → 畸形
        }
        Some(after.to_string())
    };
    Some((name, separator, style))
}

// ── CSS Quotes 值类型 ──────────────────────────────────────────────

/// CSS quotes 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum QuotesValue {
    /// none — 不使用引号。
    None,
    /// auto — 使用基于内容语言的引号。
    Auto,
    /// 引号对列表，每对为 (open, close)。
    Pairs(Vec<(String, String)>),
}

/// 解析 CSS quotes 属性值。
///
/// 支持格式：
/// - `none`
/// - `auto`
/// - 引号对列表：`"«" "»" "‹" "›"`（开引号和闭引号交替出现）
pub fn parse_quotes(input: &str) -> Option<QuotesValue> {
    let input = input.trim();
    if input.eq_ignore_ascii_case("none") {
        return Some(QuotesValue::None);
    }
    if input.eq_ignore_ascii_case("auto") {
        return Some(QuotesValue::Auto);
    }
    // 解析引号对：交替出现的引号字符串
    let mut pairs = Vec::new();
    let mut chars = input.chars().peekable();
    loop {
        // 跳过空白
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        if chars.peek().is_none() {
            break;
        }
        // 读取开引号
        let open = parse_quoted_string_chars(&mut chars)?;
        // 跳过空白
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        // 读取闭引号
        let close = parse_quoted_string_chars(&mut chars)?;
        pairs.push((open, close));
    }
    if pairs.is_empty() {
        return None;
    }
    Some(QuotesValue::Pairs(pairs))
}

/// 从字符流中解析引号包裹的字符串内容。
fn parse_quoted_string_chars(chars: &mut std::iter::Peekable<std::str::Chars>) -> Option<String> {
    let quote = chars.peek()?;
    if *quote != '"' && *quote != '\'' {
        return None;
    }
    let q = chars.next()?; // 消费开头引号
    let mut result = String::new();
    while let Some(c) = chars.next() {
        if c == q {
            return Some(result);
        }
        if c == '\\' {
            if let Some(escaped) = chars.next() {
                result.push(escaped);
            }
        } else {
            result.push(c);
        }
    }
    None
}

// ── CSS Contain 值类型 ──────────────────────────────────────────────

/// CSS contain 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum ContainValue {
    /// none（默认值）。
    None,
    /// strict — 等价于 size layout paint style（CSS Containment §2）。
    Strict,
    /// content — 等价于 layout paint style（不含 size）。
    Content,
    /// size。
    Size,
    /// layout。
    Layout,
    /// style。
    Style,
    /// paint。
    Paint,
    /// inline-size（CSS Containment 3：仅内联轴 size containment）。
    InlineSize,
    /// 多个值的位掩码组合。
    Custom(u8),
}

/// contain 属性的位标志常量。
impl ContainValue {
    /// size 标志位。
    pub const FLAG_SIZE: u8 = 0x01;
    /// layout 标志位。
    pub const FLAG_LAYOUT: u8 = 0x02;
    /// style 标志位。
    pub const FLAG_STYLE: u8 = 0x04;
    /// paint 标志位。
    pub const FLAG_PAINT: u8 = 0x08;
    /// inline-size 标志位（CSS Containment 3）。
    pub const FLAG_INLINE_SIZE: u8 = 0x10;
}

/// 解析 CSS contain 属性值。
///
/// 支持格式：
/// - `"none"` — 无包含。
/// - `"strict"` — 等价于 `size layout paint style`。
/// - `"content"` — 等价于 `layout paint style`（不含 size）。
/// - 单个关键字：`"size"`、`"layout"`、`"style"`、`"paint"`。
/// - 多个空格分隔的关键字：`"layout style paint"`。
pub fn parse_contain(value: &str) -> Option<ContainValue> {
    let value = value.trim().to_ascii_lowercase();

    match value.as_str() {
        "none" => Some(ContainValue::None),
        "strict" => Some(ContainValue::Strict),
        "content" => Some(ContainValue::Content),
        "size" => Some(ContainValue::Size),
        "layout" => Some(ContainValue::Layout),
        "style" => Some(ContainValue::Style),
        "paint" => Some(ContainValue::Paint),
        "inline-size" => Some(ContainValue::InlineSize),
        _ => {
            // 解析空格分隔的关键字列表
            let parts: Vec<&str> = value.split_whitespace().collect();
            if parts.is_empty() {
                return None;
            }

            let mut flags: u8 = 0;
            for part in parts {
                match part {
                    "size" => flags |= ContainValue::FLAG_SIZE,
                    "layout" => flags |= ContainValue::FLAG_LAYOUT,
                    "style" => flags |= ContainValue::FLAG_STYLE,
                    "paint" => flags |= ContainValue::FLAG_PAINT,
                    "inline-size" => flags |= ContainValue::FLAG_INLINE_SIZE,
                    _ => return None,
                }
            }

            if flags == 0 {
                None
            } else {
                Some(ContainValue::Custom(flags))
            }
        }
    }
}

// ── CSS Column 值类型 ──────────────────────────────────────────────

/// CSS column-count 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum ColumnCountValue {
    /// auto。
    Auto,
    /// 正整数值。
    Number(u32),
}

/// 解析 CSS column-count 属性值。
///
/// 支持格式如 `"auto"`、`"3"`。
pub fn parse_column_count(value: &str) -> Option<ColumnCountValue> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("auto") {
        return Some(ColumnCountValue::Auto);
    }
    let n: u32 = value.parse().ok()?;
    if n > 0 { Some(ColumnCountValue::Number(n)) } else { None }
}

/// CSS column-width 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum ColumnWidthValue {
    /// auto。
    Auto,
    /// 长度值。
    Length(LengthValue),
}

/// 解析 CSS column-width 属性值。
///
/// 支持格式如 `"auto"`、`"200px"`、`"10em"`、`"calc(6em + 5px)"`。
pub fn parse_column_width(value: &str) -> Option<ColumnWidthValue> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("auto") {
        return Some(ColumnWidthValue::Auto);
    }
    if matches!(
        value.to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "min-content" | "max-content" | "fit-content"
    ) {
        return None;
    }
    // https://drafts.csswg.org/css-multicol-1/#column-width
    // <length [0,∞]> 的 <length-percentage> math 形式（如 `columns: 2 calc(6em + 5px)`）；
    // 非常量负分量由 column_width_length_is_valid 拒绝。
    // calc 片段括号平衡门（MATHFN 刀 parse_math_function §5.3.9 EOF 容错
    // 的全值入口守卫）：截断片段（r3749 `calc(6em + 5px`）此前借容错复活。
    // 完整 calc 形括号恒平衡，片段恒不平衡：此门只滤片段，不动 EOF 容错
    // 的整值语义（signs-abs scale 槽语料不经此路径）。
    let t = value.trim();
    if t.matches('(').count() != t.matches(')').count() {
        return None;
    }
    let length =
        parse_length(value).or_else(|| parse_math_function(value).map(|expr| LengthValue::Calc(Box::new(expr))))?;
    if !column_width_length_is_valid(&length) {
        return None;
    }
    Some(ColumnWidthValue::Length(length))
}

/// `columns` 简写槽分派（css-multicol-2 §4.5
/// `[ <'column-width'> || <'column-count'> ] [ / <'column-height'> ]?`）：
/// paren-aware 顶层分割后按槽归类——显式值 token（整数 ≥1 → count、长度
/// token（含 unitless zero `0`）→ width）顺序无关，`auto` 逐个补入空闲槽，
/// 斜杠段 = column-height（`auto` 或长度，R3749：math 函数内部空白不是组件
/// 边界）。槽以原 token 文本承载；`None` = 槽缺省或显式 auto，消费方按简写
/// reset 语义归 auto。文法非法（前置组空或 >2、斜杠后组空或 >1、同槽重复、
/// 未知 token）返 None。消费方：style-system apply 臂（cascade/CSS.supports
/// apply oracle/插值串回灌）与 [`serialize_columns_canonical`]（指定值串化）。
/// https://drafts.csswg.org/css-multicol-2/#propdef-columns
pub fn columns_shorthand_slots(value: &str) -> Option<(Option<String>, Option<String>, Option<String>)> {
    let parts = super::parse_extended_visual::split_top_level_whitespace(value);
    let slash = parts.iter().position(|p| p == "/");
    let (pre, post) = match slash {
        Some(i) => (&parts[..i], &parts[i + 1..]),
        None => (&parts[..], &[][..]),
    };
    if pre.is_empty() || pre.len() > 2 || post.len() > 1 || (slash.is_some() && post.is_empty()) {
        return None;
    }
    let mut width: Option<String> = None;
    let mut count: Option<String> = None;
    let mut autos = 0usize;
    for tok in pre {
        if tok.eq_ignore_ascii_case("auto") {
            autos += 1;
            continue;
        }
        let is_count = matches!(parse_column_count(tok), Some(ColumnCountValue::Number(_)));
        if is_count {
            if count.is_some() {
                return None;
            }
            count = Some(tok.clone());
        } else if parse_column_width(tok).is_some() {
            if width.is_some() {
                return None;
            }
            width = Some(tok.clone());
        } else {
            return None;
        }
    }
    for _ in 0..autos {
        if width.is_none() {
            width = Some("auto".to_string());
        } else if count.is_none() {
            count = Some("auto".to_string());
        } else {
            return None;
        }
    }
    let height = match post.first() {
        Some(h) if h.eq_ignore_ascii_case("auto") => None,
        Some(h) => {
            if parse_length(h).is_none() && parse_math_function(h).is_none() {
                return None;
            }
            Some(h.clone())
        }
        None => None,
    };
    Some((width, count, height))
}

/// `columns` 简写指定值 canonical 串化（css-multicol-1/-2 §columns
/// serialisation）：width 槽先、count 槽后（声明序无关），auto 槽省略、双 auto
/// → `auto`；height 段非 auto 才带（`/ <height>`）；unitless zero 归一
/// `0px`。token 文本原样保留（`10em`/`calc(…)` 不重写单位），仅槽序与省略形
/// canonical 化——与 gCS（engine `columns_shorthand_to_css`）computed 形同构。
/// https://drafts.csswg.org/css-multicol/#propdef-columns
pub fn serialize_columns_canonical(width: Option<&str>, count: Option<&str>, height: Option<&str>) -> String {
    let norm = |t: &str| if t == "0" { "0px".to_string() } else { t.to_string() };
    let w = width.filter(|t| !t.eq_ignore_ascii_case("auto"));
    let c = count.filter(|t| !t.eq_ignore_ascii_case("auto"));
    let width_count = match (w, c) {
        (Some(wv), Some(cv)) => format!("{} {}", norm(wv), cv),
        (Some(wv), None) => norm(wv),
        (None, Some(cv)) => cv.to_string(),
        (None, None) => "auto".to_string(),
    };
    match height {
        Some(h) if !h.eq_ignore_ascii_case("auto") => format!("{} / {}", width_count, norm(h)),
        _ => width_count,
    }
}

fn column_width_length_is_valid(value: &LengthValue) -> bool {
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
        | LengthValue::Ric(v) => *v >= 0.0,
        // https://drafts.csswg.org/css-values-4/#calc-type-checking
        // math 须为 <length-percentage> 类型（纯 number math 拒绝），且
        // https://drafts.csswg.org/css-values-4/#calc-range 非常量负分量拒绝。
        LengthValue::Calc(expr) => {
            calc_expr_is_length_percentage(expr) && eval_calc(expr, None).is_none_or(|v| v.is_finite() && v >= 0.0)
        }
        _ => false,
    }
}

/// CSS Values 4 §10.5 math 函数结果文法族（型别表归类结果）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalcMathType {
    /// `<number>`（无单位数）。
    Number,
    /// `<length-percentage>`（长度/百分比同族，%可混 px）。
    LengthPercentage,
    /// `<angle>`（asin/acos/atan/atan2 产出；f64 承载弧度）。
    Angle,
    /// `<time>`（css-values-4 §6.3；CalcExpr::Time 叶秒值承载）。
    Time,
    /// `<resolution>`（css-values-4 §6.4；CalcExpr::Resolution 叶 dppx 承载）。
    Resolution,
    /// `<length-percentage>` 乘积指数族（css-values-5 typed arithmetic：
    /// `%·%` 等同族因子积的 % 指数代数——i32 承载 length-percentage 族
    /// 乘法次数与除法次数之差，css-values-4 §10.9 percent-hint 模型下
    /// `<percentage>` 参与「% 相对其他型别解析」上下文的维度计数）。
    /// 指数 1/0 在构造点规范化回 LengthPercentage/Number
    ///（[`normalize_product`]），本变体只承载其余指数形——消费侧既有
    /// `calc_expr_is_length_percentage`/`calc_expr_is_number` 门不受扰动，
    /// 槽族门（未规范化指数）按各自文法族自然拒绝。
    /// https://drafts.csswg.org/css-values-5/#typed-arithmetic
    LengthProduct(i32),
    /// 型别不一致（混族/实参型别不符）——整式无效。
    Invalid,
}

use CalcMathType::{
    Angle as MTAngle, Invalid as MTInvalid, LengthPercentage as MTLength, LengthProduct as MTProduct,
    Number as MTNumber, Resolution as MTResolution, Time as MTTime,
};

/// % 乘积指数规范化（typed arithmetic 构造点单点）：指数 1 →
/// `<length-percentage>`、0 → `<number>`，其余保留
/// [`CalcMathType::LengthProduct`]。
///
/// <https://drafts.csswg.org/css-values-5/#typed-arithmetic>
fn normalize_product(exp: i32) -> CalcMathType {
    match exp {
        0 => MTNumber,
        1 => MTLength,
        _ => MTProduct(exp),
    }
}

/// k251 bin 指纹（DCE 防剥课：#[used] static，strings 可验）。
#[used]
#[allow(dead_code)]
static K251_PCTEXP_FACE: [u8; 20] = *b"ZW-K251-PCTEXP-FACE1";

/// CSS Values 4 §10.5 型别表：递归计算 math 式的结果文法族。
///
/// 关键规则：`sign(X)` 结果恒 `<number>`（实参任意型别——`sign(1px)`=1，
/// signs-abs-computed 30 案驱动）；`abs(A)`/`round/mod/rem/hypot` 结果随同族
/// 实参（`abs(10px)` 在长度槽合法）；乘除按 §8.1 维度算术（number·length=length、
/// length/number=length）；同族 length-percentage 因子积走 % 指数代数
///（[`CalcMathType::LengthProduct`]，css-values-5 typed arithmetic——
/// typed_arithmetic 语料 `calc(1% * 100% / 10%)`=10% 钉面）；`sqrt/exp/log/
/// sin/cos/tan` 实参仅 `<number>`；反三角产出 `<angle>`。
///
/// <https://drafts.csswg.org/css-values-4/#calc-type-checking>
pub fn calc_expr_math_type(expr: &CalcExpr) -> CalcMathType {
    match expr {
        CalcExpr::Number(_) => MTNumber,
        CalcExpr::Length(_) => MTLength,
        // anchor()/anchor-size() 产出 <length-percentage>（css-anchor-1 §3/§4
        // 型别表）——% 槽/长度槽同族可混。
        CalcExpr::Anchor { .. } => MTLength,
        CalcExpr::Time(_) => MTTime,
        CalcExpr::Resolution(_) => MTResolution,
        CalcExpr::BinaryOp(left, op, right) => {
            let lt = calc_expr_math_type(left);
            let rt = calc_expr_math_type(right);
            if lt == MTInvalid || rt == MTInvalid {
                return MTInvalid;
            }
            match op {
                CalcOp::Add | CalcOp::Subtract => {
                    if lt == rt {
                        lt
                    } else {
                        MTInvalid
                    }
                }
                CalcOp::Multiply => match (lt, rt) {
                    (MTNumber, MTNumber) => MTNumber,
                    // number·X → X（§8.1 维度算术；含 % 乘积族透传——
                    // typed_arithmetic `calc(1% * 1% * 3)` 指数不变）。
                    (MTNumber, other) | (other, MTNumber) => other,
                    // % 乘积指数代数（css-values-5 typed arithmetic）：
                    // 同族 <length-percentage> 因子相乘指数累加——
                    // `calc(1% * 100%)` → 指数 2、`calc(1% * 100% * 3%)` → 3；
                    // 除法归一（指数 1 → LengthPercentage、0 → Number）由
                    // [`normalize_product`] 构造点承接，typed_arithmetic
                    // `calc(1% * 100% / 10%)` → LengthPercentage、
                    // `calc(10% * 10% / 1px / 10px)` → Number 语料驱动。
                    // 跨族乘积（LP 族 × Angle/Time/Resolution 及其乘积族）
                    // 保守维持 Invalid（§8.1 无量纲型别无效；既有拒面与
                    // '/' 逃生口径零漂移）。
                    // https://drafts.csswg.org/css-values-5/#typed-arithmetic
                    (MTLength, MTLength) => normalize_product(2),
                    (MTLength, MTProduct(a)) | (MTProduct(a), MTLength) => normalize_product(a + 1),
                    (MTProduct(a), MTProduct(b)) => normalize_product(a + b),
                    _ => MTInvalid, // length²·angle²·length·angle 无量纲型别，§8.1 无效
                },
                CalcOp::Divide => match (lt, rt) {
                    (MTNumber, MTNumber) => MTNumber,
                    // X/number → X（§8.1 维度算术；含 % 乘积族——指数不变）。
                    (l @ (MTLength | MTAngle | MTTime | MTResolution | MTProduct(_)), MTNumber) => l,
                    // CSS Values 5 typed arithmetic：同族维度相除 → <number>
                    //（比值基准消去——`calc(10em / 1em)`=10、`calc(10% / 10%)`=1，
                    // typed_arithmetic.html 语料驱动；求值侧 px 化比值自然承接，
                    // %/% 走 eval_number_ratio_pct_free 上下文无关消解）。
                    // https://drafts.csswg.org/css-values-5/#typed-arithmetic
                    (MTLength, MTLength) | (MTAngle, MTAngle) | (MTTime, MTTime) | (MTResolution, MTResolution) => {
                        MTNumber
                    }
                    // % 乘积指数代数除法臂（指数相减，构造点规范化）：
                    // `calc(1% * 100% / 10%)` → 2−1 → LengthPercentage；
                    // `calc(10% * 10% / 1px / 10px)` → 2−1−1 → Number；
                    // `calc(1px / (1% * 1%))` → 1−2 = −1（倒数维保留积族，
                    // 非文法族由槽族门自然拒绝）。
                    (MTProduct(a), MTLength) => normalize_product(a - 1),
                    (MTLength, MTProduct(a)) => normalize_product(1 - a),
                    (MTProduct(a), MTProduct(b)) => normalize_product(a - b),
                    _ => MTInvalid,
                },
            }
        }
        CalcExpr::Min(args) | CalcExpr::Max(args) => {
            let Some(first) = args.first() else {
                return MTInvalid;
            };
            let first = calc_expr_math_type(first);
            if first != MTInvalid && args.iter().all(|a| calc_expr_math_type(a) == first) {
                first
            } else {
                MTInvalid
            }
        }
        CalcExpr::Clamp { min, val, max } => {
            let t = calc_expr_math_type(min);
            if t != MTInvalid && calc_expr_math_type(val) == t && calc_expr_math_type(max) == t {
                t
            } else {
                MTInvalid
            }
        }
        // calc-mix()：项族同型 → 结果同族（angle 叶原文 provenance 判定在
        // parse_mix_args 门已完成，此处树内同族一致性复核）。
        CalcExpr::Mix(items) => {
            let mut first: Option<CalcMathType> = None;
            for it in items {
                let t = calc_expr_math_type(&it.value);
                if t == MTInvalid {
                    return MTInvalid;
                }
                match first {
                    None => first = Some(t),
                    Some(f) if f != t => return MTInvalid,
                    _ => {}
                }
            }
            first.unwrap_or(MTInvalid)
        }
        // tree-counting 函数产出 <integer>（§tree-counting 型别表 <number> 族
        // 同口径）——`1 * sibling-index()` 乘法臂据此按 number × number 合法。
        CalcExpr::TreeCounting(_) => MTNumber,
        CalcExpr::UnaryOp(op, inner) => {
            let it = calc_expr_math_type(inner);
            match op {
                // abs(A) 结果随 A 型别（§10.5 表）。
                UnaryMathOp::Abs => it,
                // sign(X) 结果恒 <number>，实参任意型别（§10.5）。
                UnaryMathOp::Sign => MTNumber,
                // sqrt/exp/log：实参仅 <number>，结果 <number>。sin/cos/tan
                //（css-values-4 §10.6 <https://drafts.csswg.org/css-values-4/#funcdef-sin>）
                // 实参 <number> 或 <angle>：字面角度 parse 期已弧度 Number 化，
                // atan2/asin 族与角度算术复合产出 <angle> 型子树（两形 eval 同为
                // 弧度 f64，型别门此前误拒后者）——font-property-unit-cycles
                // `calc(1px * tan(atan2(1em, 1px)))` 与 acos-asin-atan-atan2-computed
                // `atan(tan(180deg * …))` 页面族驱动。
                UnaryMathOp::Sqrt | UnaryMathOp::Exp | UnaryMathOp::Log => {
                    if it == MTNumber {
                        MTNumber
                    } else {
                        MTInvalid
                    }
                }
                UnaryMathOp::Sin | UnaryMathOp::Cos | UnaryMathOp::Tan => {
                    if it == MTNumber || it == MTAngle {
                        MTNumber
                    } else {
                        MTInvalid
                    }
                }
                // 反三角：实参仅 <number>，结果 <angle>。
                UnaryMathOp::Asin | UnaryMathOp::Acos | UnaryMathOp::Atan => {
                    if it == MTNumber {
                        MTAngle
                    } else {
                        MTInvalid
                    }
                }
            }
        }
        CalcExpr::BinaryMathOp(op, a, b) => {
            let at = calc_expr_math_type(a);
            let bt = calc_expr_math_type(b);
            match op {
                // pow(X, Y) 实参仅 <number>，结果 <number>。
                BinaryMathOp::Pow => {
                    if at == MTNumber && bt == MTNumber {
                        MTNumber
                    } else {
                        MTInvalid
                    }
                }
                // atan2(Y, X) 同族实参（任意族），结果 <angle>。
                BinaryMathOp::Atan2 => {
                    if at == bt && at != MTInvalid {
                        MTAngle
                    } else {
                        MTInvalid
                    }
                }
                // round/mod/rem/hypot：同族实参，结果同族（round(<strategy>, A)
                // 缺省 step 的 Number(1.0) 补位叶同族）。
                _ => {
                    if at == bt && at != MTInvalid {
                        at
                    } else {
                        MTInvalid
                    }
                }
            }
        }
        // progress()：三实参同族（number/dimension/percentage——% 与维度同
        // length-percentage 族可混），结果恒 <number>（css-values-5 §progress；
        // parse 期已先裁不一致形与 % 乘积族实参，此处树内复核同面——
        // LengthProduct 实参同判 invalid）。
        CalcExpr::Progress { value, start, end, .. } => {
            let vt = calc_expr_math_type(value);
            if vt != MTInvalid
                && !matches!(vt, MTProduct(_))
                && calc_expr_math_type(start) == vt
                && calc_expr_math_type(end) == vt
            {
                MTNumber
            } else {
                MTInvalid
            }
        }
    }
}

/// 判断 math 表达式是否整体为 <length-percentage> 类型（§10.5 型别表归类；
/// `abs(10px)`/`hypot(1px, 2px)` 等长度族函数式随型别表合法化）。
pub fn calc_expr_is_length_percentage(expr: &CalcExpr) -> bool {
    calc_expr_math_type(expr) == MTLength
}

/// 判断 math 表达式是否整体为 <number> 类型（§10.5 型别表归类：角度产出函数
/// 结果为 <angle> 非 number——scale/z-index 等槽位借此拒绝 `scale: atan2(1,2)`
/// 类混型；`sign(1px)` 为合法 number 放行）。
pub fn calc_expr_is_number(expr: &CalcExpr) -> bool {
    calc_expr_math_type(expr) == MTNumber
}

/// 判断 math 表达式是否含 <length> 叶（角度/纯 number 文法位无效混入——acos(1px)、
/// calc(10px) 类混型据此拒绝；atan2 混型（`atan2(0, 1px)`）由型别表 at==bt 门拒绝，
/// 同族维度形（`atan2(1px, -1px)`）合法不拒；角度 parse 期已 Number 化，Length 是
/// 唯一非法叶型）。
pub fn calc_expr_has_length(expr: &CalcExpr) -> bool {
    match expr {
        CalcExpr::Length(_) => true,
        // anchor()/anchor-size() 产出 <length-percentage>（§3/§4 型别表）。
        CalcExpr::Anchor { .. } => true,
        CalcExpr::Number(_) => false,
        CalcExpr::Time(_) | CalcExpr::Resolution(_) => false,
        CalcExpr::BinaryOp(left, _, right) => calc_expr_has_length(left) || calc_expr_has_length(right),
        CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().any(calc_expr_has_length),
        CalcExpr::Clamp { min, val, max } => {
            calc_expr_has_length(min) || calc_expr_has_length(val) || calc_expr_has_length(max)
        }
        // sign() 型别擦除（CSS Values 4 §10.5 型别表 sign(X)→<number>）：实参
        // 维度族不外泄树级 length 性——`rotate: calc(90deg + 30deg *
        // sign(42px - 2em))` 角度槽合法（signs-abs-computed 语料驱动）。abs()
        // 不豁免（abs(X) 型随 X，abs(10px) 仍 length 性）。progress() 同口径
        // 先例（下方臂）。
        // https://drafts.csswg.org/css-values-4/#calc-type-checking
        CalcExpr::UnaryOp(op, inner) => *op != UnaryMathOp::Sign && calc_expr_has_length(inner),
        // atan2 同族维度实参合法（css-values-4 §10.6 型表：Y/X 同族维度，
        // 结果恒 <angle>——`atan2(1px, -1px)`=135deg，acos-asin-atan-atan2-computed
        // 语料驱动）；实参内 length 叶不外泄角度结果树的 length 性。
        // 豁免带型别条件：同族判据＝型别表非 Invalid——混型 atan2（`atan2(2,
        // 1px)` number×length、`atan2(2, 1%)`，invalid 语料 should-not-set
        // 钉面）型表 Invalid，length 性照常外泄拒收。round/mod/rem/hypot
        // 结果随实参族，length 叶照常外泄。
        // https://drafts.csswg.org/css-values-4/#calc-type-checking
        CalcExpr::BinaryMathOp(op, left, right) => {
            if *op == BinaryMathOp::Atan2 && calc_expr_math_type(expr) != CalcMathType::Invalid {
                false
            } else {
                calc_expr_has_length(left) || calc_expr_has_length(right)
            }
        }
        CalcExpr::Mix(items) => items.iter().any(|it| {
            calc_expr_has_length(&it.value)
                || matches!(&it.weight, Some(CalcMixWeight::Expr(w)) if calc_expr_has_length(w))
        }),
        // tree-counting 叶是 DOM 序号产出（无维度单位，非 <length>）。
        CalcExpr::TreeCounting(_) => false,
        // progress() 节点恒产出 <number>（css-values-5 §progress）——实参维度
        // 在函数内比值消解不外泄单位，树级 length 性只看节点外叶子：
        // `opacity: progress(100px, 0px, 100px)` 须过 Number 位折叠（语料
        // progress-serialize 钉面）。实参型别一致性由 parse 期型别门裁决
        //（try_parse_progress），混合实参树不可达此处。
        // https://drafts.csswg.org/css-values-5/#progress
        CalcExpr::Progress { .. } => false,
    }
}

/// 判断 math 表达式是否含角度产出函数（asin/acos/atan/atan2）——求值结果为
/// 弧度（f64），消费方转度后入 <angle> 文法位（individual rotate 批次）。
pub fn calc_expr_has_angle_result(expr: &CalcExpr) -> bool {
    match expr {
        CalcExpr::UnaryOp(op, inner) => {
            matches!(op, UnaryMathOp::Asin | UnaryMathOp::Acos | UnaryMathOp::Atan) || calc_expr_has_angle_result(inner)
        }
        CalcExpr::BinaryMathOp(op, left, right) => {
            *op == BinaryMathOp::Atan2 || calc_expr_has_angle_result(left) || calc_expr_has_angle_result(right)
        }
        CalcExpr::BinaryOp(left, _, right) => calc_expr_has_angle_result(left) || calc_expr_has_angle_result(right),
        CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().any(calc_expr_has_angle_result),
        CalcExpr::Clamp { min, val, max } => {
            calc_expr_has_angle_result(min) || calc_expr_has_angle_result(val) || calc_expr_has_angle_result(max)
        }
        CalcExpr::Mix(items) => items.iter().any(|it| {
            calc_expr_has_angle_result(&it.value)
                || matches!(&it.weight, Some(CalcMixWeight::Expr(w)) if calc_expr_has_angle_result(w))
        }),
        _ => false,
    }
}

/// 判断 math 表达式是否含 anchor()/anchor-size() 叶（css-anchor-1 §3/§4）——
/// Length 位纯 anchor 树 dimension_suffix 缺维度叶的放行门与 canonical 串化
/// 臂的拦截谓词。
pub fn calc_expr_has_anchor(expr: &CalcExpr) -> bool {
    match expr {
        CalcExpr::Anchor { .. } => true,
        CalcExpr::Number(_) | CalcExpr::Length(_) | CalcExpr::Time(_) | CalcExpr::Resolution(_) => false,
        CalcExpr::BinaryOp(left, _, right) => calc_expr_has_anchor(left) || calc_expr_has_anchor(right),
        CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().any(calc_expr_has_anchor),
        CalcExpr::Clamp { min, val, max } => {
            calc_expr_has_anchor(min) || calc_expr_has_anchor(val) || calc_expr_has_anchor(max)
        }
        CalcExpr::UnaryOp(_, inner) => calc_expr_has_anchor(inner),
        CalcExpr::BinaryMathOp(_, left, right) => calc_expr_has_anchor(left) || calc_expr_has_anchor(right),
        CalcExpr::Mix(items) => items.iter().any(|it| calc_expr_has_anchor(&it.value)),
        CalcExpr::Progress { value, start, end, .. } => {
            calc_expr_has_anchor(value) || calc_expr_has_anchor(start) || calc_expr_has_anchor(end)
        }
        _ => false,
    }
}

/// 判断 math 表达式是否含 tree-counting 叶（sibling-index()/sibling-count()）——
/// 写面门分派与 canonical 串化臂的拦截谓词。
pub fn calc_expr_has_tree_counting(expr: &CalcExpr) -> bool {
    match expr {
        CalcExpr::TreeCounting(_) => true,
        CalcExpr::Number(_) | CalcExpr::Length(_) | CalcExpr::Time(_) | CalcExpr::Resolution(_) => false,
        CalcExpr::BinaryOp(left, _, right) => calc_expr_has_tree_counting(left) || calc_expr_has_tree_counting(right),
        CalcExpr::Min(args) | CalcExpr::Max(args) => args.iter().any(calc_expr_has_tree_counting),
        CalcExpr::Clamp { min, val, max } => {
            calc_expr_has_tree_counting(min) || calc_expr_has_tree_counting(val) || calc_expr_has_tree_counting(max)
        }
        CalcExpr::UnaryOp(_, inner) => calc_expr_has_tree_counting(inner),
        CalcExpr::BinaryMathOp(_, left, right) => {
            calc_expr_has_tree_counting(left) || calc_expr_has_tree_counting(right)
        }
        // calc-mix() 项/权重内 sibling 叶：serialize 通道走 fold_mix_dimension
        // 既有原文保留口径，不在本谓词拦截面（写面门对 mix 形放行挂账）。
        CalcExpr::Mix(_) => false,
        // anchor()/anchor-size() 叶非 sibling。
        CalcExpr::Anchor { .. } => false,
        // progress() 实参内 sibling 叶（`progress(sibling-index(), 1, 3)` 形）
        // ——递归上报。
        CalcExpr::Progress { value, start, end, .. } => {
            calc_expr_has_tree_counting(value) || calc_expr_has_tree_counting(start) || calc_expr_has_tree_counting(end)
        }
    }
}

/// sibling-index()/sibling-count() 槽族门（写面门消费，CSS Values 5
/// §tree-counting）：calc 树整体型别（[`calc_expr_math_type`]；sibling 叶产出
/// `<integer>` 归 number）与属性槽文法族一致时放行。角度槽同时接受 number 型别
/// ——角度/`pi` 常量叶 parse 期已弧度化 number（`calc(2rad * pi)` rotate 语料
/// 钉面）；角度产出函数混入的 angle 型别同槽放行。表外槽放行（complex 槽
/// 无语料钉面，同 [`random_family_allowed`] 口径）。
///
/// <https://drafts.csswg.org/css-values-5/#tree-counting>
pub fn tree_counting_slot_valid(prop: &str, expr: &CalcExpr) -> bool {
    match calc_expr_math_type(expr) {
        MTInvalid => false,
        MTNumber => matches!(prop, "scale" | "opacity" | "z-index" | "rotate"),
        MTLength => {
            matches!(
                prop,
                "width" | "margin-left" | "text-indent" | "transform-origin-z" | "left"
                    // text-size-adjust 为 <percentage> 槽（css-size-adjust-1）——
                    // % 叶经 LengthPercentage 归 MTLength（text-size-adjust-valid
                    // `calc(10% * sibling-index())` 接受腿驱动）。
                    | "text-size-adjust"
            )
        }
        MTTime => matches!(
            prop,
            "transition-delay" | "transition-duration" | "animation-delay" | "animation-duration"
        ),
        MTAngle => matches!(prop, "rotate"),
        // % 乘积指数形（typed arithmetic 未归一指数）非任何槽文法族——
        // fail-closed（同 <resolution> 口径）。
        MTProduct(_) => false,
        // tree-counting 槽无 <resolution> 文法位（css-values-5 §tree-counting
        // 属性槽清单不含分辨率族）——fail-closed。
        MTResolution => false,
    }
}
