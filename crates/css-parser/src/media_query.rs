//! CSS 媒体查询解析与评估。
//!
//! 支持解析常见的媒体查询条件并在给定视口和媒体类型下评估。
//!
//! ## 支持的媒体特性
//!
//! - `width`, `min-width`, `max-width`
//! - `height`, `min-height`, `max-height`
//! - `orientation` (portrait/landscape)
//! - Level 4 范围语法：`width > 600px`、`width >= 600px`、`width < 1000px`、`width <= 1000px`、`width = 800px`（`=` ≡ `:`）
//! - Level 4 组合范围：`600px <= width <= 1000px`
//! - 布尔特性：`hover`、`color`
//! - 媒体类型：`screen`, `print`, `all`

/// 媒体查询条件。
///
/// 表示 `@media` 规则中括号内的查询条件。
#[derive(Debug, Clone, PartialEq)]
pub struct MediaQuery {
    /// 媒体类型限制（如 `screen`、`print`）。
    /// `None` 表示不限制（等价于 `all`）。
    pub media_type: Option<MediaType>,
    /// 是否取反（`not`）。
    pub negated: bool,
    /// 媒体特性条件列表（用 `combinator` 指定的连接词相连）。
    pub conditions: Vec<MediaCondition>,
    /// 条件连接词（MQ4 §media conditions：`<media-condition> =
    /// <media-in-parens> [ <media-and>* | <media-or>* ]`——and/or 可用但不混用，
    /// 混用整条 query 解析失败。k462：sizes-2d 刀面
    /// `(max-width: 0px) or (min-height: 0px)` 原恒 false）。
    pub combinator: MediaCombinator,
}

/// 媒体条件连接词。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaCombinator {
    /// `and`（全真）。
    #[default]
    And,
    /// `or`（任一真）。
    Or,
}

/// 媒体类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaType {
    /// screen。
    Screen,
    /// print。
    Print,
    /// all。
    All,
}

/// 单个媒体特性条件。
#[derive(Debug, Clone, PartialEq)]
pub enum MediaCondition {
    /// width 特性。
    Width(MediaFeatureOp, f64),
    /// min-width 特性。
    MinWidth(f64),
    /// max-width 特性。
    MaxWidth(f64),
    /// height 特性。
    Height(MediaFeatureOp, f64),
    /// min-height 特性。
    MinHeight(f64),
    /// max-height 特性。
    MaxHeight(f64),
    /// orientation 特性。
    Orientation(OrientationValue),
    /// hover 布尔特性（是否有悬停能力）。
    Hover,
    /// color 布尔特性（是否支持彩色）。
    Color,
    /// 用户颜色方案偏好。
    PrefersColorScheme(PrefersColorSchemeValue),
    /// 用户动画偏好。
    PrefersReducedMotion(ReducedMotionValue),
    /// 指针设备类型。
    Pointer(PointerValue),
    /// 分辨率（dpi）。
    Resolution(MediaFeatureOp, f64),
    /// `not` 前缀否定（Media Queries 5 §media conditions：`<media-not> = not
    /// <media-in-parens>`）。括号包裹形 `@media (not (height: 99999999px))`
    /// 由 parse_conditions_from_inner 产出；query 级 `not` 前缀由
    /// parse_single_media_query 的 negated 字段承载，不经本变体。
    /// （driving: css-mixins @function 体条件组 Nested @media。）
    Not(Box<MediaCondition>),
}

/// 媒体特性比较操作。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MediaFeatureOp {
    /// 精确匹配（`=` 或 `:`）。
    Exact,
    /// 大于（`>`）。
    GreaterThan,
    /// 大于等于（`>=`）。
    GreaterEqual,
    /// 小于（`<`）。
    LessThan,
    /// 小于等于（`<=`）。
    LessEqual,
}

/// 方向值。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrientationValue {
    /// 竖屏（width < height）。
    Portrait,
    /// 横屏（width >= height）。
    Landscape,
}

/// 用户颜色方案偏好。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefersColorSchemeValue {
    /// 深色模式。
    Dark,
    /// 浅色模式。
    Light,
}

/// 用户动画偏好。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReducedMotionValue {
    /// 减少动画。
    Reduce,
    /// 无偏好。
    NoPreference,
}

/// 指针设备类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerValue {
    /// 无指针设备。
    None,
    /// 粗指针（如触摸屏）。
    Coarse,
    /// 精细指针（如鼠标）。
    Fine,
}

/// 媒体查询评估上下文。
#[derive(Debug, Clone)]
pub struct MediaContext {
    /// 视口宽度（px）。
    pub viewport_width: f64,
    /// 视口高度（px）。
    pub viewport_height: f64,
    /// 当前媒体类型。
    pub media_type: MediaType,
    /// 用户颜色方案偏好。
    pub prefers_color_scheme: PrefersColorSchemeValue,
    /// 用户动画偏好。
    pub prefers_reduced_motion: ReducedMotionValue,
    /// 指针设备类型。
    pub pointer_type: PointerValue,
    /// 分辨率（dpi），默认 96.0。
    pub resolution_dpi: f64,
}

impl MediaContext {
    /// 创建新的媒体上下文。
    pub fn new(width: f64, height: f64) -> Self {
        Self {
            viewport_width: width,
            viewport_height: height,
            media_type: MediaType::Screen,
            prefers_color_scheme: PrefersColorSchemeValue::Light,
            prefers_reduced_motion: ReducedMotionValue::NoPreference,
            pointer_type: PointerValue::Coarse,
            resolution_dpi: 96.0,
        }
    }

    /// 创建指定媒体类型的上下文。
    pub fn with_type(width: f64, height: f64, media_type: MediaType) -> Self {
        Self {
            viewport_width: width,
            viewport_height: height,
            media_type,
            prefers_color_scheme: PrefersColorSchemeValue::Light,
            prefers_reduced_motion: ReducedMotionValue::NoPreference,
            pointer_type: PointerValue::Coarse,
            resolution_dpi: 96.0,
        }
    }
}

/// 解析 @media 规则的 prelude 字符串为 MediaQuery 列表。
///
/// 逗号分隔的查询表示 OR 关系——只要其中任意一个匹配，整体即为真。
///
/// 支持的格式示例：
/// - `"(min-width: 600px)"`
/// - `"screen and (max-width: 768px)"`
/// - `"print"`
/// - `"(orientation: landscape)"`
/// - `"screen and (min-width: 600px) and (max-width: 1024px)"`
/// - `"(width > 600px)"` — Level 4 范围语法
/// - `"(600px <= width <= 1000px)"` — Level 4 组合范围
/// - `"(hover)"` — 布尔特性
/// - `"only screen and ..."` — only 前缀（兼容旧浏览器）
/// - `"screen, print"` — 逗号分隔 OR 查询
pub fn parse_media_query(input: &str) -> Option<Vec<MediaQuery>> {
    // R4246（CSS Syntax L3 §4.4）：媒体查询内 block comment 等价 whitespace——`@import "x.css"
    // (w) and /* c */ (h), t` 的注释使 strip_joiner_prefix 见 `/` 而非 `(`，整条 query 解析失败
    // 按 no-match 丢弃（driving: import-conditional-001 的 `and /* assuming screen < 1km */`）。
    // 串感知剥离（media query 无合法字符串 token，保守仍跳过引号内容）。
    let input = strip_block_comments(input);
    let input = input.trim();
    if input.is_empty() {
        // CSS Media Queries §3：媒体查询列表省略时隐含 `all`（`@media { ... }` ≡
        // `@media all { ... }`，匹配一切）。返回无类型限制 + 无条件的查询（evaluate = true）。
        // 旧实现返回 None 导致 `@media{...}`（prelude 为空，含 `@media` 后无空格的
        // whitespace-optional 形式）规则不应用。driving: WPT at-media-whitespace-optional-001。
        return Some(vec![MediaQuery {
            media_type: None,
            negated: false,
            conditions: Vec::new(),
            combinator: MediaCombinator::And,
        }]);
    }

    // 按逗号分割为多个查询
    let parts = split_media_queries(input);
    let mut queries = Vec::new();

    for part in parts {
        if let Some(q) = parse_single_media_query(part.trim()) {
            queries.push(q);
        }
    }

    if queries.is_empty() { None } else { Some(queries) }
}

/// 按顶层逗号分割媒体查询字符串（不分割括号内的逗号）。
fn split_media_queries(input: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;

    for (i, b) in input.bytes().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                parts.push(&input[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&input[start..]);
    parts
}

/// 剥离 CSS block comment（`/* ... */`），等价 whitespace；引号内容跳过（不成对引号
/// 按 EOF 终止注释扫描，保守不改动其后文本的注释语义）。
fn strip_block_comments(input: &str) -> String {
    if !input.contains("/*") {
        return input.to_string();
    }
    let bytes = input.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < n {
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let q = bytes[i];
            out.push(bytes[i] as char);
            i += 1;
            while i < n {
                out.push(bytes[i] as char);
                if bytes[i] == q {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'/' && i + 1 < n && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < n && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(n);
            out.push(' '); // 注释等价一个空白
            continue;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// 解析单个媒体查询（不含逗号分隔）。
fn parse_single_media_query(input: &str) -> Option<MediaQuery> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }

    let mut remaining = input;
    let mut negated = false;
    let mut media_type = None;

    // 处理 "not" 前缀（CSS 关键字不区分大小写）
    {
        let lower = remaining.to_ascii_lowercase();
        if lower.starts_with("not ") {
            negated = true;
            remaining = remaining[4..].trim_start();
        }
    }

    // 处理 "only" 前缀（兼容旧浏览器，忽略不影响行为）
    {
        let lower = remaining.to_ascii_lowercase();
        if lower.starts_with("only ") {
            remaining = remaining[5..].trim_start();
        }
    }

    // 尝试提取媒体类型（CSS 关键字不区分大小写）
    let after_prefix = remaining; // not/only 剥离后、media-type 提取前的剩余（R2426 未知 type 检测）
    let lower_remaining = remaining.to_ascii_lowercase();
    let mut combinator: Option<MediaCombinator> = None;
    if let Some(after) = strip_media_type_prefix(remaining, &lower_remaining, "screen") {
        let joiner = strip_joiner_prefix(after);
        if after.is_empty() || joiner.is_some() {
            media_type = Some(MediaType::Screen);
            if let Some((cj, rest)) = joiner {
                combinator = Some(cj);
                remaining = rest;
            } else {
                remaining = after;
            }
        }
    } else if let Some(after) = strip_media_type_prefix(remaining, &lower_remaining, "print") {
        let joiner = strip_joiner_prefix(after);
        if after.is_empty() || joiner.is_some() {
            media_type = Some(MediaType::Print);
            if let Some((cj, rest)) = joiner {
                combinator = Some(cj);
                remaining = rest;
            } else {
                remaining = after;
            }
        }
    } else if let Some(after) = strip_media_type_prefix(remaining, &lower_remaining, "all") {
        let joiner = strip_joiner_prefix(after);
        if after.is_empty() || joiner.is_some() {
            media_type = Some(MediaType::All);
            if let Some((cj, rest)) = joiner {
                combinator = Some(cj);
                remaining = rest;
            } else {
                remaining = after;
            }
        }
    }

    // R2426：未知 media type（裸标识符非 screen/print/all 且非括号条件开头）→ 不匹配
    // （MQ4 §3.6: "Unknown media types evaluate to false"）。此前 media_type=None 丢失
    // 「曾出现未知 type」信息，evaluate_media_query 把 None 当 "all"→匹配，致 `@media nonsense`
    // / `@import "x.css" (..), nonsense` 中未知 type 误判匹配。返回 None（解析失败）让调用方
    // 按 no-match 处理（与既有 `@media screen` / `(condition)` 行为不变——那些 media_type 非 None
    // 或 after_prefix 以 `(` 开头）。
    if media_type.is_none() && !after_prefix.is_empty() && !after_prefix.starts_with('(') {
        // R3874：`not <unknown-type>` 语义修正——MQ4 §3.6 unknown type 整条查询求值 false，
        // 前缀 not 取反后**恒匹配**。旧实现无论 not 与否一律 return None（no-match），
        // `@media not unknown` 块被丢弃（at-media-001 test3 缺绿）。规范化为恒匹配：
        // media_type=All、negated 复位（残余条件对结果无影响——unknown 已使整体为 false，
        // not 后恒 true）。
        if negated {
            media_type = Some(MediaType::All);
            negated = false;
            remaining = "";
        } else {
            return None;
        }
    }

    // 解析括号内的条件
    let mut conditions = Vec::new();
    while remaining.starts_with('(') {
        // 找到匹配的右括号
        let end = find_matching_paren(remaining)?;
        let inner = remaining[1..end].trim();
        // 组合范围可能产生两个条件，所以用 extend
        let parsed_conditions = parse_conditions_from_inner(inner);
        // https://drafts.csswg.org/mediaqueries-4/#error-handling
        // 无法解析为已知条件的**非空** inner → 该 query 必须不匹配，不能退化为空
        // 条件 all（此前仅拒值/比较形态——未知布尔 feature `(!)`/`(foo)` 退化空
        // 条件恒匹配，select-an-image-source 对 source media 走偏，
        // update-the-source-set media='all and (!)' 行实证）。
        if parsed_conditions.is_empty() && !inner.is_empty() {
            return None;
        }
        conditions.extend(parsed_conditions);

        remaining = remaining[end + 1..].trim_start();

        // 连接词（k462 扩 and→and/or：MQ4 §media conditions 条件表不混用，
        // 混用 → 解析失败）
        if remaining.is_empty() {
            break;
        }
        let (cj, rest) = strip_joiner_prefix(remaining)?;
        match combinator {
            None => combinator = Some(cj),
            Some(prev) if prev == cj => {}
            Some(_) => return None,
        }
        remaining = rest;
    }
    if !remaining.is_empty() {
        return None;
    }

    Some(MediaQuery {
        media_type,
        negated,
        conditions,
        combinator: combinator.unwrap_or(MediaCombinator::And),
    })
}

fn strip_media_type_prefix<'a>(remaining: &'a str, lower_remaining: &str, media_type: &str) -> Option<&'a str> {
    if !lower_remaining.starts_with(media_type) {
        return None;
    }
    let after = &remaining[media_type.len()..];
    (after.is_empty() || after.starts_with(char::is_whitespace)).then(|| after.trim_start())
}

fn strip_joiner_prefix(input: &str) -> Option<(MediaCombinator, &str)> {
    let lower = input.to_ascii_lowercase();
    for (kw, cj) in [("and", MediaCombinator::And), ("or", MediaCombinator::Or)] {
        if lower.starts_with(kw) {
            let after = &input[3..];
            if after.starts_with(char::is_whitespace) || after.starts_with('(') {
                return Some((cj, after.trim_start()));
            }
        }
    }
    None
}

/// 评估媒体查询在给定上下文中是否为真。
pub fn evaluate_media_query(query: &MediaQuery, ctx: &MediaContext) -> bool {
    let mut result = true;

    // 检查媒体类型
    if let Some(ref mt) = query.media_type {
        result = match mt {
            MediaType::All => true,
            MediaType::Screen => ctx.media_type == MediaType::Screen,
            MediaType::Print => ctx.media_type == MediaType::Print,
        };
    }

    // 检查所有条件（k462：and 全真 / or 任一真——连接词不混用见 MediaQuery.combinator）
    if result {
        result = match query.combinator {
            MediaCombinator::And => query.conditions.iter().all(|c| evaluate_condition(c, ctx)),
            MediaCombinator::Or => query.conditions.iter().any(|c| evaluate_condition(c, ctx)),
        };
    }

    // 应用取反
    if query.negated {
        result = !result;
    }

    result
}

/// 评估单个媒体条件。
fn evaluate_condition(cond: &MediaCondition, ctx: &MediaContext) -> bool {
    match cond {
        MediaCondition::Width(op, v) => match op {
            MediaFeatureOp::Exact => (ctx.viewport_width - *v).abs() < 0.01,
            MediaFeatureOp::GreaterThan => ctx.viewport_width > *v,
            MediaFeatureOp::GreaterEqual => ctx.viewport_width >= *v,
            MediaFeatureOp::LessThan => ctx.viewport_width < *v,
            MediaFeatureOp::LessEqual => ctx.viewport_width <= *v,
        },
        MediaCondition::MinWidth(v) => ctx.viewport_width >= *v,
        MediaCondition::MaxWidth(v) => ctx.viewport_width <= *v,
        MediaCondition::Height(op, v) => match op {
            MediaFeatureOp::Exact => (ctx.viewport_height - *v).abs() < 0.01,
            MediaFeatureOp::GreaterThan => ctx.viewport_height > *v,
            MediaFeatureOp::GreaterEqual => ctx.viewport_height >= *v,
            MediaFeatureOp::LessThan => ctx.viewport_height < *v,
            MediaFeatureOp::LessEqual => ctx.viewport_height <= *v,
        },
        MediaCondition::MinHeight(v) => ctx.viewport_height >= *v,
        MediaCondition::MaxHeight(v) => ctx.viewport_height <= *v,
        MediaCondition::Orientation(orient) => {
            let is_portrait = ctx.viewport_height > ctx.viewport_width;
            match orient {
                OrientationValue::Portrait => is_portrait,
                OrientationValue::Landscape => !is_portrait,
            }
        }
        MediaCondition::Hover => true,
        MediaCondition::Color => true,
        MediaCondition::PrefersColorScheme(val) => ctx.prefers_color_scheme == *val,
        MediaCondition::PrefersReducedMotion(val) => ctx.prefers_reduced_motion == *val,
        MediaCondition::Pointer(val) => ctx.pointer_type == *val,
        MediaCondition::Resolution(op, v) => match op {
            MediaFeatureOp::Exact => (ctx.resolution_dpi - *v).abs() < 0.01,
            MediaFeatureOp::GreaterThan => ctx.resolution_dpi > *v,
            MediaFeatureOp::GreaterEqual => ctx.resolution_dpi >= *v,
            MediaFeatureOp::LessThan => ctx.resolution_dpi < *v,
            MediaFeatureOp::LessEqual => ctx.resolution_dpi <= *v,
        },
        MediaCondition::Not(inner) => !evaluate_condition(inner, ctx),
    }
}

/// 解析括号内的条件字符串，返回零个或多个条件。
///
/// 支持四种格式：
/// - 布尔特性：`hover`、`color`（无值，仅检查是否支持）
/// - 传统冒号语法：`min-width: 600px`、`orientation: landscape`
/// - Level 4 范围语法：`width > 600px`、`width >= 600px`、`width < 1000px`、`width <= 1000px`
/// - Level 4 组合范围：`600px <= width <= 1000px`（展开为两个条件）
fn parse_conditions_from_inner(s: &str) -> Vec<MediaCondition> {
    let s = s.trim();
    let lower = s.to_ascii_lowercase();

    // 0) `not (...)` 前缀否定（mediaqueries-5 §media conditions：括号包裹的
    // media-condition 可含 not——`@media (not (height: 99999999px))`；query 级
    // not 前缀由 parse_single_media_query 处理，不经此臂。driving: css-mixins
    // @function 体条件组 Nested @media）。内层不可解析（含 `not` 后非括号形）
    // → 空 vec 按未知条件处理（mediaqueries-4 §error-handling：整 query 不匹配）。
    if lower.starts_with("not ") {
        let tail = s[4..].trim_start();
        if tail.starts_with('(') {
            if let Some(end) = find_matching_paren(tail) {
                let parsed = parse_conditions_from_inner(tail[1..end].trim());
                if parsed.len() == 1 {
                    return vec![MediaCondition::Not(Box::new(parsed.into_iter().next().unwrap()))];
                }
            }
        }
        return vec![];
    }

    // 1) 布尔特性：纯特性名，无冒号也无运算符
    if !lower.contains(':') && !contains_range_op(&lower) {
        match lower.as_str() {
            "hover" => return vec![MediaCondition::Hover],
            "color" => return vec![MediaCondition::Color],
            "prefers-reduced-motion" => {
                // 布尔特性：当值为 reduce 时为真
                return vec![MediaCondition::PrefersReducedMotion(ReducedMotionValue::Reduce)];
            }
            "pointer" => {
                // 布尔特性：当指针设备不为 none 时为真
                return vec![MediaCondition::Pointer(PointerValue::Coarse)];
            }
            // prefers-color-scheme 无布尔语义，需要明确值
            _ => return vec![],
        }
    }

    // 2) 传统冒号语法
    if let Some(colon_pos) = s.find(':') {
        if let Some(cond) = parse_colon_syntax(s, colon_pos) {
            return vec![cond];
        }
        return vec![];
    }

    // 3) 范围语法（含组合范围）
    parse_range_syntax_vec(s)
}

/// 解析传统冒号语法（如 `min-width: 600px`）。
fn parse_colon_syntax(s: &str, colon_pos: usize) -> Option<MediaCondition> {
    let feature = s[..colon_pos].trim().to_ascii_lowercase();
    let value = s[colon_pos + 1..].trim();

    match feature.as_str() {
        "orientation" => {
            let lower = value.to_ascii_lowercase();
            match lower.as_str() {
                "portrait" => Some(MediaCondition::Orientation(OrientationValue::Portrait)),
                "landscape" => Some(MediaCondition::Orientation(OrientationValue::Landscape)),
                _ => None,
            }
        }
        "prefers-color-scheme" => {
            let lower = value.to_ascii_lowercase();
            match lower.as_str() {
                "dark" => Some(MediaCondition::PrefersColorScheme(PrefersColorSchemeValue::Dark)),
                "light" => Some(MediaCondition::PrefersColorScheme(PrefersColorSchemeValue::Light)),
                _ => None,
            }
        }
        "prefers-reduced-motion" => {
            let lower = value.to_ascii_lowercase();
            match lower.as_str() {
                "reduce" => Some(MediaCondition::PrefersReducedMotion(ReducedMotionValue::Reduce)),
                "no-preference" => Some(MediaCondition::PrefersReducedMotion(ReducedMotionValue::NoPreference)),
                _ => None,
            }
        }
        "pointer" => {
            let lower = value.to_ascii_lowercase();
            match lower.as_str() {
                "none" => Some(MediaCondition::Pointer(PointerValue::None)),
                "coarse" => Some(MediaCondition::Pointer(PointerValue::Coarse)),
                "fine" => Some(MediaCondition::Pointer(PointerValue::Fine)),
                _ => None,
            }
        }
        "resolution" => {
            let num = parse_dpi_value(value)?;
            Some(MediaCondition::Resolution(MediaFeatureOp::Exact, num))
        }
        "min-resolution" => {
            let num = parse_dpi_value(value)?;
            Some(MediaCondition::Resolution(MediaFeatureOp::GreaterEqual, num))
        }
        "max-resolution" => {
            let num = parse_dpi_value(value)?;
            Some(MediaCondition::Resolution(MediaFeatureOp::LessEqual, num))
        }
        _ => {
            let num = parse_px_value(value)?;
            match feature.as_str() {
                "width" => Some(MediaCondition::Width(MediaFeatureOp::Exact, num)),
                "min-width" => Some(MediaCondition::MinWidth(num)),
                "max-width" => Some(MediaCondition::MaxWidth(num)),
                "height" => Some(MediaCondition::Height(MediaFeatureOp::Exact, num)),
                "min-height" => Some(MediaCondition::MinHeight(num)),
                "max-height" => Some(MediaCondition::MaxHeight(num)),
                _ => None,
            }
        }
    }
}

/// 检查字符串是否包含范围运算符（`<`, `<=`, `>`, `>=`, `=`）。
///
/// 含 `=`（CSS MQ L4 §7.1 `<mf-comparison>` 包含 `=` 精确相等）——
/// `(width = 800px)` 须路由到范围语法分支而非布尔特性分支。
fn contains_range_op(s: &str) -> bool {
    s.as_bytes().iter().any(|&b| b == b'<' || b == b'>' || b == b'=')
}

/// 解析 Level 4 范围语法，返回条件向量。
///
/// 两种形式：
/// - 简单范围：`width > 600px` → 一个条件
/// - 组合范围：`600px <= width <= 1000px` → 两个条件
fn parse_range_syntax_vec(s: &str) -> Vec<MediaCondition> {
    // 先尝试组合范围：`value op feature op value`
    if let Some(conds) = try_parse_combined_range(s) {
        return conds;
    }

    // 简单范围：`feature op value`
    if let Some(cond) = parse_simple_range(s) {
        return vec![cond];
    }

    vec![]
}

/// 尝试解析组合范围（如 `600px <= width <= 1000px`）。
///
/// 组合范围会展开为两个独立条件。
/// 例如 `600px <= width <= 1000px` 展开为：
/// - `Width(GreaterEqual, 600.0)`  （即 width >= 600px）
/// - `Width(LessEqual, 1000.0)`    （即 width <= 1000px）
fn try_parse_combined_range(s: &str) -> Option<Vec<MediaCondition>> {
    let (left_val, after_left) = parse_leading_value(s)?;
    let (left_op, after_op1) = parse_op(after_left)?;
    let (feature, after_feature) = parse_feature_name(after_op1)?;
    let (right_op, after_op2) = parse_op(after_feature)?;
    let right_val = parse_px_value(after_op2)?;

    // 组合范围 `600px <= width <= 1000px` 中：
    // 左侧 `600px <= width` 等价于 `width >= 600px`，需翻转运算符
    let left_cond = make_feature_condition(feature, flip_op(left_op), left_val)?;
    let right_cond = make_feature_condition(feature, right_op, right_val)?;

    Some(vec![left_cond, right_cond])
}

/// 翻转比较运算符方向。
///
/// 组合范围 `600px <= width` 等价于 `width >= 600px`，
/// 所以左侧的 `<=` 需要翻转为 `>=`。
fn flip_op(op: MediaFeatureOp) -> MediaFeatureOp {
    match op {
        MediaFeatureOp::LessThan => MediaFeatureOp::GreaterThan,
        MediaFeatureOp::LessEqual => MediaFeatureOp::GreaterEqual,
        MediaFeatureOp::GreaterThan => MediaFeatureOp::LessThan,
        MediaFeatureOp::GreaterEqual => MediaFeatureOp::LessEqual,
        MediaFeatureOp::Exact => MediaFeatureOp::Exact,
    }
}

/// 从字符串开头解析数值（如 `600px`），返回数值和剩余字符串。
fn parse_leading_value(s: &str) -> Option<(f64, &str)> {
    let s = s.trim();
    let end = s.as_bytes().iter().position(|&b| !b.is_ascii_digit() && b != b'.')?;
    let num_str = &s[..end];
    let num = parse_finite_css_number(num_str)?;
    let rest = s[end..].trim_start();
    let rest = rest.strip_prefix("px").unwrap_or(rest).trim_start();
    Some((num, rest))
}

/// 从字符串开头解析比较运算符，返回运算符和剩余字符串。
fn parse_op(s: &str) -> Option<(MediaFeatureOp, &str)> {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix(">=") {
        Some((MediaFeatureOp::GreaterEqual, rest.trim_start()))
    } else if let Some(rest) = s.strip_prefix("<=") {
        Some((MediaFeatureOp::LessEqual, rest.trim_start()))
    } else if let Some(rest) = s.strip_prefix('>') {
        Some((MediaFeatureOp::GreaterThan, rest.trim_start()))
    } else if let Some(rest) = s.strip_prefix('<') {
        Some((MediaFeatureOp::LessThan, rest.trim_start()))
    } else if let Some(rest) = s.strip_prefix('=') {
        // CSS MQ L4 §7.1 `<mf-comparison>` 包含 `=`：`(width = 800px)` ≡ `(width: 800px)`。
        // Exact 同冒号形式生成的 op，evaluate 路径已存在。
        Some((MediaFeatureOp::Exact, rest.trim_start()))
    } else {
        None
    }
}

/// 从字符串开头解析特性名（如 `width`、`height`），返回特性名和剩余字符串。
fn parse_feature_name(s: &str) -> Option<(&str, &str)> {
    let s = s.trim();
    let end = s
        .as_bytes()
        .iter()
        .position(|&b| !b.is_ascii_alphanumeric() && b != b'-')?;
    let name = &s[..end];
    match name {
        "width" | "height" => Some((name, s[end..].trim_start())),
        _ => None,
    }
}

/// 根据特性名和运算符创建对应的 MediaCondition。
fn make_feature_condition(feature: &str, op: MediaFeatureOp, value: f64) -> Option<MediaCondition> {
    match feature {
        "width" => Some(MediaCondition::Width(op, value)),
        "height" => Some(MediaCondition::Height(op, value)),
        _ => None,
    }
}

/// 解析简单范围语法（如 `width > 600px`）。
fn parse_simple_range(s: &str) -> Option<MediaCondition> {
    let s = s.trim();
    let lower = s.to_ascii_lowercase();

    let op_pos = find_range_op_pos(&lower)?;

    let feature = s[..op_pos].trim().to_ascii_lowercase();
    let (op, value_str) = parse_op(&lower[op_pos..])?;
    let num = parse_px_value(value_str)?;

    make_feature_condition(&feature, op, num)
}

/// 找到字符串中第一个范围运算符的位置。
///
/// `<`/`>` 优先于 `=` 命中（`width >= 600px` 命中 `>` 而非 `=`，确保 `parse_op` 见到完整 `>=`）。
fn find_range_op_pos(s: &str) -> Option<usize> {
    s.as_bytes().iter().position(|&b| b == b'<' || b == b'>' || b == b'=')
}

/// 从 CSS 值字符串解析像素数值。
///
/// 支持 `"600px"`、`"1in"`、`"50.5px"` 等格式；裸数字按历史行为解析为 px。
fn parse_px_value(s: &str) -> Option<f64> {
    let s = s.trim();
    let lower = s.to_ascii_lowercase();
    // R4246（CSS Values 4 §6 绝对单位换算，CSS Media Queries 4 §5.1 媒体特征值）：
    // 媒体特征值支持全部绝对长度单位——旧实现 ends_with 检查放行 `in/pt/pc/cm/mm/q`
    // 但 match 只收 Px，非 px 单位恒 None → 整条 query 解析失败按 no-match 丢弃
    //（import-conditional-001：`(max-width: 40000in)` 恒假致 green @import 被丢）。
    // 换算（CSS Values 4）：1in=96px、1cm=96/2.54px、1mm=1/10cm、1q=1/40cm、
    // 1pt=1/72in、1pc=12pt。
    // R5582（CSS Media Queries 4 §Units 字体相对单位）：em/rem/ex/ch 按**初始**
    // font-size 基准换算——「units are never based on results of declarations」，
    // 不用作者样式化 root（relative-units-001..004：`:root{font-size:100000px}`
    // 下 1em 仍=16px，800px 视口 min-width 应匹配）。ex/ch 取 0.5em 缺省，与
    // style-system matcher style_range.rs（k153/k164）同口径。rem 排在 em 前
    // （`ends_with("em")` 会误吞 rem 尾缀留 `1r` 解析失败）。
    // <https://www.w3.org/TR/mediaqueries-4/#units>
    let unit = ["px", "in", "pt", "pc", "cm", "mm", "q", "rem", "em", "ex", "ch"]
        .iter()
        .find(|u| lower.ends_with(*u));
    if let Some(unit) = unit {
        let num_part = &s[..s.len() - unit.len()];
        let num: f64 = match num_part.parse::<f64>() {
            Ok(v) if v.is_finite() => v,
            _ => return None,
        };
        let px = match *unit {
            "px" => num,
            "in" => num * 96.0,
            "cm" => num * 96.0 / 2.54,
            "mm" => num * 96.0 / 25.4,
            "q" => num * 96.0 / 101.6,
            "pt" => num * 96.0 / 72.0,
            "pc" => num * 16.0,
            "rem" | "em" => num * 16.0,
            "ex" | "ch" => num * 8.0,
            _ => return None,
        };
        return px.is_finite().then_some(px);
    }

    parse_finite_css_number(s)
}

/// 从 CSS 值字符串解析分辨率（dpi）数值。
///
/// 支持 CSS Values 4 §7.3 `<resolution>` 全部单位（大小写不敏感，CSS Syntax §4.3）：
/// - `dpi`（dots per inch，换算 1）；
/// - `dpcm`（dots per cm，1 inch = 2.54 cm → 换算 2.54）；
/// - `dppx`（dots per px unit，1 px = 1/96 inch → 换算 96）；
/// - `x`（`dppx` 别名，换算 96）。
///
/// 裸数字按 dpi 解析（向后兼容既有 `96` / `150.5` 行为）。
/// 支持 `"96dpi"`、`"2dppx"`、`"10dpcm"`、`"1x"`、`"96"` 等格式。
fn parse_dpi_value(s: &str) -> Option<f64> {
    let lower = s.trim().to_ascii_lowercase();
    // 先匹配最长单位（`dppx` 优先于 `dpi`），避免误剥前缀重叠的单位。
    let (num_str, factor) = if let Some(n) = lower.strip_suffix("dppx") {
        (n, 96.0)
    } else if let Some(n) = lower.strip_suffix("dpcm") {
        (n, 2.54)
    } else if let Some(n) = lower.strip_suffix("dpi") {
        (n, 1.0)
    } else if let Some(n) = lower.strip_suffix("x") {
        (n, 96.0)
    } else {
        (s.trim(), 1.0)
    };
    let dpi = parse_finite_css_number(num_str.trim())? * factor;
    dpi.is_finite().then_some(dpi)
}

/// 解析 CSS 数字，拒绝 Rust 浮点语法额外接受的 NaN/Inf。
///
/// https://drafts.csswg.org/css-values-4/#numbers
fn parse_finite_css_number(s: &str) -> Option<f64> {
    let value = s.parse::<f64>().ok()?;
    value.is_finite().then_some(value)
}

/// 找到第一个 `(` 对应的 `)` 的位置。
fn find_matching_paren(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.first()? != &b'(' {
        return None;
    }
    let mut depth = 1;
    for (i, &b) in bytes.iter().enumerate().skip(1) {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 辅助：从 parse_media_query 结果中取第一个查询。
    fn first_query(input: &str) -> MediaQuery {
        parse_media_query(input).unwrap().into_iter().next().unwrap()
    }

    // ── 解析测试 ──

    /// R3874：`not <unknown-type>` 规范化为恒匹配（MQ4 §3.6 unknown → false，not 取反 → true）。
    /// 旧实现 return None（no-match）致块被丢弃（at-media-001）。
    #[test]
    fn test_not_unknown_type_normalizes_to_match() {
        let q = first_query("not unknown");
        assert_eq!(q.media_type, Some(MediaType::All));
        assert!(!q.negated);
        assert!(q.conditions.is_empty());
        // 已知 type 的 not 语义不受影响
        let q2 = first_query("not screen");
        assert!(q2.negated);
        assert_eq!(q2.media_type, Some(MediaType::Screen));
    }

    /// k462：`or` 连接词（MQ4 §media conditions 条件表；sizes-2d 刀面判别形）。
    #[test]
    fn test_or_combinator_parse_and_evaluate() {
        let q = first_query("(max-width: 0px) or (min-height: 0px)");
        assert_eq!(q.combinator, MediaCombinator::Or);
        assert_eq!(q.conditions.len(), 2);
        // 800×600：max-width: 0px 假、min-height: 0px 真 → or 表真
        assert!(evaluate_media_query(&q, &MediaContext::new(800.0, 600.0)));
        let q_false = first_query("(max-width: 0px) or (max-height: 0px)");
        assert!(!evaluate_media_query(&q_false, &MediaContext::new(800.0, 600.0)));
        // and 语义不变
        let q_and = first_query("(min-width: 0px) and (min-height: 0px)");
        assert_eq!(q_and.combinator, MediaCombinator::And);
        assert!(evaluate_media_query(&q_and, &MediaContext::new(800.0, 600.0)));
    }

    /// k462：and/or 混用违反 MQ4 条件表文法 → 整条解析失败（no-match）。
    #[test]
    fn test_mixed_combinators_rejected() {
        assert!(parse_media_query("(min-width: 0px) and (min-height: 0px) or (max-width: 0px)").is_none());
        assert!(parse_media_query("(min-width: 0px) or (min-height: 0px) and (max-width: 0px)").is_none());
        // type 连接词与条件表连接词混用同样拒绝
        assert!(parse_media_query("screen and (min-width: 0px) or (max-width: 0px)").is_none());
        // `screen or (...)` 合法（MQ4：<media-type> <media-or>* <media-condition>）
        let q = first_query("screen or (max-width: 0px)");
        assert_eq!(q.combinator, MediaCombinator::Or);
        assert!(!evaluate_media_query(&q, &MediaContext::new(800.0, 600.0)));
    }

    #[test]
    fn test_parse_simple_min_width() {
        let q = first_query("(min-width: 600px)");
        assert_eq!(q.media_type, None);
        assert!(!q.negated);
        assert_eq!(q.conditions.len(), 1);
        assert_eq!(q.conditions[0], MediaCondition::MinWidth(600.0));
    }

    #[test]
    fn test_parse_max_width() {
        let q = first_query("(max-width: 768px)");
        assert_eq!(q.conditions[0], MediaCondition::MaxWidth(768.0));
    }

    #[test]
    fn test_parse_screen_and() {
        let q = first_query("screen and (min-width: 600px)");
        assert_eq!(q.media_type, Some(MediaType::Screen));
        assert_eq!(q.conditions.len(), 1);
    }

    #[test]
    fn test_media_type_and_keyword_require_token_boundary() {
        assert!(parse_media_query("screenand (min-width: 600px)").is_none());
        assert!(parse_media_query("screen andfoo (min-width: 600px)").is_none());
        assert!(parse_media_query("printand (min-width: 600px)").is_none());
        assert!(parse_media_query("alland (min-width: 600px)").is_none());

        let q = first_query("screen and(min-width: 600px)");
        assert_eq!(q.media_type, Some(MediaType::Screen));
        assert_eq!(q.conditions, vec![MediaCondition::MinWidth(600.0)]);
    }

    #[test]
    fn test_media_query_rejects_trailing_tokens_after_condition() {
        assert!(parse_media_query("(min-width: 600px) garbage").is_none());
        assert!(parse_media_query("(min-width: 600px) andfoo (max-width: 800px)").is_none());
        assert!(parse_media_query("screen and (min-width: 600px) garbage").is_none());

        let q = first_query("(min-width: 600px) and(max-width: 800px)");
        assert_eq!(
            q.conditions,
            vec![MediaCondition::MinWidth(600.0), MediaCondition::MaxWidth(800.0)]
        );
    }

    #[test]
    fn test_parse_print() {
        let q = first_query("print");
        assert_eq!(q.media_type, Some(MediaType::Print));
        assert!(q.conditions.is_empty());
    }

    #[test]
    fn test_parse_multiple_conditions() {
        let q = first_query("screen and (min-width: 600px) and (max-width: 1024px)");
        assert_eq!(q.media_type, Some(MediaType::Screen));
        assert_eq!(q.conditions.len(), 2);
        assert_eq!(q.conditions[0], MediaCondition::MinWidth(600.0));
        assert_eq!(q.conditions[1], MediaCondition::MaxWidth(1024.0));
    }

    #[test]
    fn test_parse_orientation() {
        let q = first_query("(orientation: landscape)");
        assert_eq!(
            q.conditions[0],
            MediaCondition::Orientation(OrientationValue::Landscape)
        );
    }

    #[test]
    fn test_parse_height() {
        let q = first_query("(min-height: 400px)");
        assert_eq!(q.conditions[0], MediaCondition::MinHeight(400.0));
    }

    #[test]
    fn test_parse_font_relative_units_initial_font_basis() {
        // R5582（CSS Media Queries 4 §Units）：MQ 内字体相对单位按**初始**
        // font-size（16px）换算，与作者声明的 root 字号无关——
        // driving: WPT relative-units-001..004 `:root{font-size:100000px}` +
        // `@media (min-width: 1em/rem/ex/ch)`，800px 视口应匹配。
        // <https://www.w3.org/TR/mediaqueries-4/#units>
        let ctx_match = MediaContext::new(800.0, 600.0);
        let ctx_no = MediaContext::new(10.0, 600.0);

        // em/rem = 16px
        let q = first_query("(min-width: 1em)");
        assert_eq!(q.conditions[0], MediaCondition::MinWidth(16.0));
        assert!(evaluate_media_query(&q, &ctx_match));
        assert!(!evaluate_media_query(&q, &ctx_no));

        let qr = first_query("(min-width: 1rem)");
        assert_eq!(qr.conditions[0], MediaCondition::MinWidth(16.0));

        // ex/ch = 0.5em 缺省 = 8px（style_range.rs k153/k164 同口径）
        let qe = first_query("(min-width: 1ex)");
        assert_eq!(qe.conditions[0], MediaCondition::MinWidth(8.0));
        let qc = first_query("(min-width: 1ch)");
        assert_eq!(qc.conditions[0], MediaCondition::MinWidth(8.0));

        // L4 范围语法共用 parse_px_value 咽喉
        let q4 = first_query("(width >= 1em)");
        assert_eq!(
            q4.conditions[0],
            MediaCondition::Width(MediaFeatureOp::GreaterEqual, 16.0)
        );

        // max-width 同通道（800 视口下 1em 上限不成立）
        let qm = first_query("(max-width: 1em)");
        assert_eq!(qm.conditions[0], MediaCondition::MaxWidth(16.0));
        assert!(!evaluate_media_query(&qm, &ctx_match));
    }

    #[test]
    fn test_parse_not() {
        let q = first_query("not screen");
        assert!(q.negated);
        assert_eq!(q.media_type, Some(MediaType::Screen));
    }

    #[test]
    fn test_parse_empty() {
        // CSS Media Queries §3：空媒体查询列表 ≡ `all`（匹配一切），非 None。
        // driving: WPT at-media-whitespace-optional-001 `@media{...}`。
        let queries = parse_media_query("").expect("空媒体查询应解析为隐含 all");
        let q = &queries[0];
        assert!(q.media_type.is_none(), "media_type 不限制 ≡ all");
        assert!(q.conditions.is_empty());
        assert!(!q.negated);
        // 评估：无类型限制 + 无条件 → 匹配（screen ctx 下也为 true）
        let ctx = MediaContext::with_type(800.0, 600.0, MediaType::Screen);
        assert!(evaluate_media_query(q, &ctx), "空查询应匹配（≡ all）");
    }

    #[test]
    fn test_parse_just_parentheses() {
        let q = first_query("(width: 800px)");
        assert_eq!(q.conditions[0], MediaCondition::Width(MediaFeatureOp::Exact, 800.0));
    }

    #[test]
    fn test_media_l4_equality_operator() {
        // (width = 800px) — CSS MQ L4 §7.1 <mf-comparison> `=`，≡ (width: 800px)
        let q = first_query("(width = 800px)");
        assert_eq!(q.conditions.len(), 1);
        assert_eq!(q.conditions[0], MediaCondition::Width(MediaFeatureOp::Exact, 800.0));

        // 评估：800 通过（精确相等），799/801 不通过
        let ctx_pass = MediaContext::new(800.0, 600.0);
        let ctx_fail = MediaContext::new(799.0, 600.0);
        assert!(evaluate_media_query(&q, &ctx_pass));
        assert!(!evaluate_media_query(&q, &ctx_fail));

        // height 同理
        let qh = first_query("(height = 600px)");
        assert_eq!(qh.conditions[0], MediaCondition::Height(MediaFeatureOp::Exact, 600.0));
    }

    // ── Level 4 范围语法测试 ──

    #[test]
    fn test_media_range_greater_than() {
        // (width > 600px) — 大于，不含 600
        let q = first_query("(width > 600px)");
        assert_eq!(q.conditions.len(), 1);
        assert_eq!(
            q.conditions[0],
            MediaCondition::Width(MediaFeatureOp::GreaterThan, 600.0)
        );

        // 评估：601 通过，600 不通过（严格大于）
        let ctx_pass = MediaContext::new(601.0, 400.0);
        let ctx_fail = MediaContext::new(600.0, 400.0);
        assert!(evaluate_media_query(&q, &ctx_pass));
        assert!(!evaluate_media_query(&q, &ctx_fail));
    }

    #[test]
    fn test_media_range_less_than() {
        // (width < 1000px) — 小于，不含 1000
        let q = first_query("(width < 1000px)");
        assert_eq!(q.conditions.len(), 1);
        assert_eq!(q.conditions[0], MediaCondition::Width(MediaFeatureOp::LessThan, 1000.0));

        // 评估：999 通过，1000 不通过（严格小于）
        let ctx_pass = MediaContext::new(999.0, 400.0);
        let ctx_fail = MediaContext::new(1000.0, 400.0);
        assert!(evaluate_media_query(&q, &ctx_pass));
        assert!(!evaluate_media_query(&q, &ctx_fail));
    }

    #[test]
    fn test_media_range_combined() {
        // (600px <= width <= 1000px) — 组合范围
        let q = first_query("(600px <= width <= 1000px)");
        assert_eq!(q.conditions.len(), 2);
        assert_eq!(
            q.conditions[0],
            MediaCondition::Width(MediaFeatureOp::GreaterEqual, 600.0)
        );
        assert_eq!(
            q.conditions[1],
            MediaCondition::Width(MediaFeatureOp::LessEqual, 1000.0)
        );

        // 评估：800 在范围内通过
        assert!(evaluate_media_query(&q, &MediaContext::new(800.0, 600.0)));
        // 600 恰好下界通过（>=）
        assert!(evaluate_media_query(&q, &MediaContext::new(600.0, 400.0)));
        // 1000 恰好上界通过（<=）
        assert!(evaluate_media_query(&q, &MediaContext::new(1000.0, 400.0)));
        // 599 太小不通过
        assert!(!evaluate_media_query(&q, &MediaContext::new(599.0, 400.0)));
        // 1001 太大不通过
        assert!(!evaluate_media_query(&q, &MediaContext::new(1001.0, 400.0)));
    }

    #[test]
    fn test_media_boolean_feature() {
        // (hover) — 布尔特性
        let q = first_query("(hover)");
        assert_eq!(q.conditions.len(), 1);
        assert_eq!(q.conditions[0], MediaCondition::Hover);

        // 布尔特性始终为真（假设支持）
        assert!(evaluate_media_query(&q, &MediaContext::new(1024.0, 768.0)));

        // (color) — 布尔特性
        let q_color = first_query("(color)");
        assert_eq!(q_color.conditions.len(), 1);
        assert_eq!(q_color.conditions[0], MediaCondition::Color);
        assert!(evaluate_media_query(&q_color, &MediaContext::new(1024.0, 768.0)));
    }

    #[test]
    fn test_media_range_greater_equal() {
        // (width >= 600px) — 大于等于
        let q = first_query("(width >= 600px)");
        assert_eq!(
            q.conditions[0],
            MediaCondition::Width(MediaFeatureOp::GreaterEqual, 600.0)
        );

        assert!(evaluate_media_query(&q, &MediaContext::new(600.0, 400.0)));
        assert!(evaluate_media_query(&q, &MediaContext::new(601.0, 400.0)));
        assert!(!evaluate_media_query(&q, &MediaContext::new(599.0, 400.0)));
    }

    #[test]
    fn test_media_range_less_equal() {
        // (width <= 1000px) — 小于等于
        let q = first_query("(width <= 1000px)");
        assert_eq!(
            q.conditions[0],
            MediaCondition::Width(MediaFeatureOp::LessEqual, 1000.0)
        );

        assert!(evaluate_media_query(&q, &MediaContext::new(1000.0, 400.0)));
        assert!(evaluate_media_query(&q, &MediaContext::new(999.0, 400.0)));
        assert!(!evaluate_media_query(&q, &MediaContext::new(1001.0, 400.0)));
    }

    #[test]
    fn test_media_range_height() {
        // (height > 400px)
        let q = first_query("(height > 400px)");
        assert_eq!(
            q.conditions[0],
            MediaCondition::Height(MediaFeatureOp::GreaterThan, 400.0)
        );

        assert!(evaluate_media_query(&q, &MediaContext::new(800.0, 401.0)));
        assert!(!evaluate_media_query(&q, &MediaContext::new(800.0, 400.0)));
    }

    #[test]
    fn test_media_range_combined_with_type() {
        // screen and (600px <= width <= 1000px)
        let q = first_query("screen and (600px <= width <= 1000px)");
        assert_eq!(q.media_type, Some(MediaType::Screen));
        assert_eq!(q.conditions.len(), 2);
        assert_eq!(
            q.conditions[0],
            MediaCondition::Width(MediaFeatureOp::GreaterEqual, 600.0)
        );
        assert_eq!(
            q.conditions[1],
            MediaCondition::Width(MediaFeatureOp::LessEqual, 1000.0)
        );
    }

    // ── 评估测试 ──

    #[test]
    fn test_eval_min_width_pass() {
        let q = first_query("(min-width: 600px)");
        let ctx = MediaContext::new(1024.0, 768.0);
        assert!(evaluate_media_query(&q, &ctx));
    }

    #[test]
    fn test_eval_min_width_fail() {
        let q = first_query("(min-width: 600px)");
        let ctx = MediaContext::new(400.0, 300.0);
        assert!(!evaluate_media_query(&q, &ctx));
    }

    #[test]
    fn test_eval_max_width_pass() {
        let q = first_query("(max-width: 768px)");
        let ctx = MediaContext::new(600.0, 400.0);
        assert!(evaluate_media_query(&q, &ctx));
    }

    #[test]
    fn test_eval_max_width_fail() {
        let q = first_query("(max-width: 768px)");
        let ctx = MediaContext::new(1024.0, 768.0);
        assert!(!evaluate_media_query(&q, &ctx));
    }

    #[test]
    fn test_eval_screen_type() {
        let q = first_query("screen and (min-width: 600px)");
        let ctx_screen = MediaContext::with_type(1024.0, 768.0, MediaType::Screen);
        let ctx_print = MediaContext::with_type(1024.0, 768.0, MediaType::Print);
        assert!(evaluate_media_query(&q, &ctx_screen));
        assert!(!evaluate_media_query(&q, &ctx_print));
    }

    #[test]
    fn test_eval_print_type() {
        let q = first_query("print");
        let ctx_print = MediaContext::with_type(800.0, 600.0, MediaType::Print);
        let ctx_screen = MediaContext::with_type(800.0, 600.0, MediaType::Screen);
        assert!(evaluate_media_query(&q, &ctx_print));
        assert!(!evaluate_media_query(&q, &ctx_screen));
    }

    #[test]
    fn test_eval_orientation_portrait() {
        let q = first_query("(orientation: portrait)");
        let portrait = MediaContext::new(400.0, 800.0);
        let landscape = MediaContext::new(800.0, 400.0);
        assert!(evaluate_media_query(&q, &portrait));
        assert!(!evaluate_media_query(&q, &landscape));
    }

    #[test]
    fn test_eval_orientation_landscape() {
        let q = first_query("(orientation: landscape)");
        let landscape = MediaContext::new(1024.0, 768.0);
        let portrait = MediaContext::new(400.0, 800.0);
        assert!(evaluate_media_query(&q, &landscape));
        assert!(!evaluate_media_query(&q, &portrait));
    }

    #[test]
    fn test_eval_multiple_conditions_and() {
        let q = first_query("(min-width: 600px) and (max-width: 1024px)");
        // 在范围内
        assert!(evaluate_media_query(&q, &MediaContext::new(800.0, 600.0)));
        // 太小
        assert!(!evaluate_media_query(&q, &MediaContext::new(400.0, 300.0)));
        // 太大
        assert!(!evaluate_media_query(&q, &MediaContext::new(1200.0, 800.0)));
    }

    #[test]
    fn test_eval_negated() {
        let q = first_query("not screen");
        let ctx_screen = MediaContext::with_type(800.0, 600.0, MediaType::Screen);
        let ctx_print = MediaContext::with_type(800.0, 600.0, MediaType::Print);
        assert!(!evaluate_media_query(&q, &ctx_screen));
        assert!(evaluate_media_query(&q, &ctx_print));
    }

    #[test]
    fn test_eval_no_condition_always_true() {
        let q = MediaQuery {
            media_type: None,
            negated: false,
            conditions: vec![],
            combinator: MediaCombinator::And,
        };
        let ctx = MediaContext::new(100.0, 100.0);
        assert!(evaluate_media_query(&q, &ctx));
    }

    #[test]
    fn test_eval_boundary_exact() {
        let q = first_query("(min-width: 600px)");
        // 恰好 600px 应该通过
        assert!(evaluate_media_query(&q, &MediaContext::new(600.0, 400.0)));
        // 599.99 不通过
        assert!(!evaluate_media_query(&q, &MediaContext::new(599.99, 400.0)));
    }

    // ── 辅助函数测试 ──

    #[test]
    fn test_parse_px_value() {
        assert_eq!(parse_px_value("600px"), Some(600.0));
        assert_eq!(parse_px_value("600"), Some(600.0));
        assert_eq!(parse_px_value("1in"), Some(96.0));
        assert_eq!(parse_px_value("50.5px"), Some(50.5));
        assert_eq!(parse_px_value("invalid"), None);
    }

    #[test]
    fn r3688_media_query_rejects_non_finite_feature_values() {
        assert!(parse_media_query("(min-width: 1e999px)").is_none());
        assert!(parse_media_query("(width < 1e999px)").is_none());
        assert!(parse_media_query("(height: NaNpx)").is_none());
        assert!(parse_media_query("(resolution: 1e999dppx)").is_none());
    }

    #[test]
    fn test_find_matching_paren() {
        assert_eq!(find_matching_paren("(test)"), Some(5));
        assert_eq!(find_matching_paren("(test) and (more)"), Some(5));
        assert_eq!(find_matching_paren("no paren"), None);
    }

    // ── "only" 前缀测试 ──

    #[test]
    fn test_parse_only_screen() {
        // "only screen" 应等价于 "screen"
        let q = first_query("only screen");
        assert_eq!(q.media_type, Some(MediaType::Screen));
        assert!(!q.negated);
        assert!(q.conditions.is_empty());
    }

    #[test]
    fn test_parse_only_screen_with_conditions() {
        let q = first_query("only screen and (min-width: 600px)");
        assert_eq!(q.media_type, Some(MediaType::Screen));
        assert_eq!(q.conditions.len(), 1);
        assert_eq!(q.conditions[0], MediaCondition::MinWidth(600.0));
    }

    // ── 逗号分隔 OR 查询测试 ──

    #[test]
    fn test_comma_separated_or_queries() {
        let queries = parse_media_query("screen, print").unwrap();
        assert_eq!(queries.len(), 2);
        assert_eq!(queries[0].media_type, Some(MediaType::Screen));
        assert_eq!(queries[1].media_type, Some(MediaType::Print));
    }

    #[test]
    fn test_comma_separated_or_evaluation() {
        // screen, print — screen 上下文应匹配（第一个）
        let queries = parse_media_query("screen, print").unwrap();
        let ctx_screen = MediaContext::with_type(800.0, 600.0, MediaType::Screen);
        let screen_matches = queries.iter().any(|q| evaluate_media_query(q, &ctx_screen));
        assert!(screen_matches);

        // print 上下文也应匹配（第二个）
        let ctx_print = MediaContext::with_type(800.0, 600.0, MediaType::Print);
        let print_matches = queries.iter().any(|q| evaluate_media_query(q, &ctx_print));
        assert!(print_matches);
    }

    #[test]
    fn test_comma_separated_with_conditions() {
        let queries = parse_media_query("screen and (min-width: 600px), print").unwrap();
        assert_eq!(queries.len(), 2);
        assert_eq!(queries[0].media_type, Some(MediaType::Screen));
        assert_eq!(queries[0].conditions.len(), 1);
        assert_eq!(queries[1].media_type, Some(MediaType::Print));
    }

    // ── prefers-color-scheme 测试 ──

    #[test]
    fn test_parse_prefers_color_scheme_dark() {
        let q = first_query("(prefers-color-scheme: dark)");
        assert_eq!(q.conditions.len(), 1);
        assert_eq!(
            q.conditions[0],
            MediaCondition::PrefersColorScheme(PrefersColorSchemeValue::Dark)
        );
    }

    #[test]
    fn test_parse_prefers_color_scheme_light() {
        let q = first_query("(prefers-color-scheme: light)");
        assert_eq!(q.conditions.len(), 1);
        assert_eq!(
            q.conditions[0],
            MediaCondition::PrefersColorScheme(PrefersColorSchemeValue::Light)
        );
    }

    #[test]
    fn test_eval_prefers_color_scheme() {
        let q = first_query("(prefers-color-scheme: dark)");

        // 深色模式上下文应匹配
        let mut ctx_dark = MediaContext::new(1024.0, 768.0);
        ctx_dark.prefers_color_scheme = PrefersColorSchemeValue::Dark;
        assert!(evaluate_media_query(&q, &ctx_dark));

        // 浅色模式上下文不应匹配
        let ctx_light = MediaContext::new(1024.0, 768.0);
        assert!(!evaluate_media_query(&q, &ctx_light));
    }

    #[test]
    fn test_prefers_color_scheme_not_boolean() {
        // "(prefers-color-scheme)" 无值：该 feature 无布尔语境（MQ4 §media
        // feature 表）→ 非法 query，按 error handling 整条不匹配（返回 None）。
        // 旧实现退化空条件 all → 恒匹配，与浏览器 matchMedia false 相悖。
        assert!(parse_media_query("(prefers-color-scheme)").is_none());
    }

    // ── prefers-reduced-motion 测试 ──

    #[test]
    fn test_parse_prefers_reduced_motion_reduce() {
        let q = first_query("(prefers-reduced-motion: reduce)");
        assert_eq!(q.conditions.len(), 1);
        assert_eq!(
            q.conditions[0],
            MediaCondition::PrefersReducedMotion(ReducedMotionValue::Reduce)
        );
    }

    #[test]
    fn test_parse_prefers_reduced_motion_no_preference() {
        let q = first_query("(prefers-reduced-motion: no-preference)");
        assert_eq!(q.conditions.len(), 1);
        assert_eq!(
            q.conditions[0],
            MediaCondition::PrefersReducedMotion(ReducedMotionValue::NoPreference)
        );
    }

    #[test]
    fn test_eval_prefers_reduced_motion() {
        let q = first_query("(prefers-reduced-motion: reduce)");

        let mut ctx_reduce = MediaContext::new(1024.0, 768.0);
        ctx_reduce.prefers_reduced_motion = ReducedMotionValue::Reduce;
        assert!(evaluate_media_query(&q, &ctx_reduce));

        let ctx_no_pref = MediaContext::new(1024.0, 768.0);
        assert!(!evaluate_media_query(&q, &ctx_no_pref));
    }

    #[test]
    fn test_prefers_reduced_motion_boolean() {
        // "(prefers-reduced-motion)" 布尔形式 — 当 reduce 时为真
        let q = first_query("(prefers-reduced-motion)");
        assert_eq!(q.conditions.len(), 1);
        assert_eq!(
            q.conditions[0],
            MediaCondition::PrefersReducedMotion(ReducedMotionValue::Reduce)
        );

        let mut ctx_reduce = MediaContext::new(1024.0, 768.0);
        ctx_reduce.prefers_reduced_motion = ReducedMotionValue::Reduce;
        assert!(evaluate_media_query(&q, &ctx_reduce));

        let mut ctx_no_pref = MediaContext::new(1024.0, 768.0);
        ctx_no_pref.prefers_reduced_motion = ReducedMotionValue::NoPreference;
        assert!(!evaluate_media_query(&q, &ctx_no_pref));
    }

    // ── pointer 测试 ──

    #[test]
    fn test_parse_pointer_none() {
        let q = first_query("(pointer: none)");
        assert_eq!(q.conditions[0], MediaCondition::Pointer(PointerValue::None));
    }

    #[test]
    fn test_parse_pointer_coarse() {
        let q = first_query("(pointer: coarse)");
        assert_eq!(q.conditions[0], MediaCondition::Pointer(PointerValue::Coarse));
    }

    #[test]
    fn test_parse_pointer_fine() {
        let q = first_query("(pointer: fine)");
        assert_eq!(q.conditions[0], MediaCondition::Pointer(PointerValue::Fine));
    }

    #[test]
    fn test_eval_pointer() {
        let q = first_query("(pointer: fine)");

        let mut ctx_fine = MediaContext::new(1024.0, 768.0);
        ctx_fine.pointer_type = PointerValue::Fine;
        assert!(evaluate_media_query(&q, &ctx_fine));

        let mut ctx_coarse = MediaContext::new(1024.0, 768.0);
        ctx_coarse.pointer_type = PointerValue::Coarse;
        assert!(!evaluate_media_query(&q, &ctx_coarse));
    }

    #[test]
    fn test_pointer_boolean() {
        // "(pointer)" 布尔形式 — 当指针不为 none 时为真
        let q = first_query("(pointer)");
        assert_eq!(q.conditions.len(), 1);

        let mut ctx_coarse = MediaContext::new(1024.0, 768.0);
        ctx_coarse.pointer_type = PointerValue::Coarse;
        assert!(evaluate_media_query(&q, &ctx_coarse));

        let mut ctx_fine = MediaContext::new(1024.0, 768.0);
        ctx_fine.pointer_type = PointerValue::Fine;
        // 布尔形式解析为 Pointer(Coarse)，fine 上下文不匹配
        assert!(!evaluate_media_query(&q, &ctx_fine));

        let mut ctx_none = MediaContext::new(1024.0, 768.0);
        ctx_none.pointer_type = PointerValue::None;
        assert!(!evaluate_media_query(&q, &ctx_none));
    }

    // ── resolution 测试 ──

    #[test]
    fn test_parse_resolution_exact() {
        let q = first_query("(resolution: 150dpi)");
        assert_eq!(
            q.conditions[0],
            MediaCondition::Resolution(MediaFeatureOp::Exact, 150.0)
        );
    }

    #[test]
    fn test_parse_min_resolution() {
        let q = first_query("(min-resolution: 96dpi)");
        assert_eq!(
            q.conditions[0],
            MediaCondition::Resolution(MediaFeatureOp::GreaterEqual, 96.0)
        );
    }

    #[test]
    fn test_parse_max_resolution() {
        let q = first_query("(max-resolution: 300dpi)");
        assert_eq!(
            q.conditions[0],
            MediaCondition::Resolution(MediaFeatureOp::LessEqual, 300.0)
        );
    }

    #[test]
    fn test_eval_resolution_exact() {
        let q = first_query("(resolution: 96dpi)");

        let mut ctx_96 = MediaContext::new(1024.0, 768.0);
        ctx_96.resolution_dpi = 96.0;
        assert!(evaluate_media_query(&q, &ctx_96));

        let mut ctx_150 = MediaContext::new(1024.0, 768.0);
        ctx_150.resolution_dpi = 150.0;
        assert!(!evaluate_media_query(&q, &ctx_150));
    }

    #[test]
    fn test_eval_min_resolution() {
        let q = first_query("(min-resolution: 150dpi)");

        let mut ctx_200 = MediaContext::new(1024.0, 768.0);
        ctx_200.resolution_dpi = 200.0;
        assert!(evaluate_media_query(&q, &ctx_200));

        let mut ctx_96 = MediaContext::new(1024.0, 768.0);
        ctx_96.resolution_dpi = 96.0;
        assert!(!evaluate_media_query(&q, &ctx_96));
    }

    #[test]
    fn test_eval_max_resolution() {
        let q = first_query("(max-resolution: 150dpi)");

        let mut ctx_96 = MediaContext::new(1024.0, 768.0);
        ctx_96.resolution_dpi = 96.0;
        assert!(evaluate_media_query(&q, &ctx_96));

        let mut ctx_200 = MediaContext::new(1024.0, 768.0);
        ctx_200.resolution_dpi = 200.0;
        assert!(!evaluate_media_query(&q, &ctx_200));
    }

    // ── MediaContext 默认值测试 ──

    #[test]
    fn test_media_context_defaults() {
        let ctx = MediaContext::new(800.0, 600.0);
        assert_eq!(ctx.media_type, MediaType::Screen);
        assert_eq!(ctx.prefers_color_scheme, PrefersColorSchemeValue::Light);
        assert_eq!(ctx.prefers_reduced_motion, ReducedMotionValue::NoPreference);
        assert_eq!(ctx.pointer_type, PointerValue::Coarse);
        assert!((ctx.resolution_dpi - 96.0).abs() < 0.01);
    }

    #[test]
    fn test_media_context_with_type_defaults() {
        let ctx = MediaContext::with_type(800.0, 600.0, MediaType::Print);
        assert_eq!(ctx.media_type, MediaType::Print);
        assert_eq!(ctx.prefers_color_scheme, PrefersColorSchemeValue::Light);
        assert_eq!(ctx.prefers_reduced_motion, ReducedMotionValue::NoPreference);
        assert_eq!(ctx.pointer_type, PointerValue::Coarse);
        assert!((ctx.resolution_dpi - 96.0).abs() < 0.01);
    }

    // ── parse_dpi_value 辅助函数测试 ──

    #[test]
    fn test_parse_dpi_value() {
        assert_eq!(parse_dpi_value("96dpi"), Some(96.0));
        assert_eq!(parse_dpi_value("150dpi"), Some(150.0));
        assert_eq!(parse_dpi_value("96"), Some(96.0));
        assert_eq!(parse_dpi_value("invalid"), None);
    }

    // ── CSS Values 4 §7.3 <resolution> 全单位（dpi/dpcm/dppx/x）转换测试 ──

    #[test]
    fn test_parse_dpi_value_dppx() {
        // 1 dppx = 96 dpi；2 dppx = 192 dpi
        assert_eq!(parse_dpi_value("1dppx"), Some(96.0));
        assert_eq!(parse_dpi_value("2dppx"), Some(192.0));
        assert_eq!(parse_dpi_value("1.5dppx"), Some(144.0));
    }

    #[test]
    fn test_parse_dpi_value_dpcm() {
        // 1 dpcm = 2.54 dpi；10 dpcm = 25.4 dpi
        assert_eq!(parse_dpi_value("1dpcm"), Some(2.54));
        assert_eq!(parse_dpi_value("10dpcm"), Some(25.4));
    }

    #[test]
    fn test_parse_dpi_value_x_alias() {
        // x 是 dppx 的别名（CSS Values 4 §7.3）：1 x = 96 dpi
        assert_eq!(parse_dpi_value("1x"), Some(96.0));
        assert_eq!(parse_dpi_value("2x"), Some(192.0));
    }

    #[test]
    fn test_parse_dpi_value_case_insensitive() {
        // CSS 单位大小写不敏感（CSS Syntax §4.3）
        assert_eq!(parse_dpi_value("96DPI"), Some(96.0));
        assert_eq!(parse_dpi_value("2DPPX"), Some(192.0));
        assert_eq!(parse_dpi_value("1X"), Some(96.0));
    }

    #[test]
    fn test_parse_resolution_dppx_full_query() {
        // 端到端：@media (resolution: 2dppx) 应转换为 Resolution(Exact, 192 dpi)
        let q = first_query("(resolution: 2dppx)");
        assert_eq!(
            q.conditions[0],
            MediaCondition::Resolution(MediaFeatureOp::Exact, 192.0)
        );
    }

    #[test]
    fn test_eval_resolution_dppx() {
        // 2dppx = 192 dpi：在 192dpi 设备上匹配，在 96dpi 设备上不匹配
        let q = first_query("(resolution: 2dppx)");

        let mut ctx_192 = MediaContext::new(1024.0, 768.0);
        ctx_192.resolution_dpi = 192.0;
        assert!(evaluate_media_query(&q, &ctx_192));

        let mut ctx_96 = MediaContext::new(1024.0, 768.0);
        ctx_96.resolution_dpi = 96.0;
        assert!(!evaluate_media_query(&q, &ctx_96));
    }

    // ── 组合测试：新特性与媒体类型混合 ──

    #[test]
    fn test_screen_with_prefers_color_scheme() {
        let q = first_query("screen and (prefers-color-scheme: dark)");
        assert_eq!(q.media_type, Some(MediaType::Screen));
        assert_eq!(q.conditions.len(), 1);

        let mut ctx = MediaContext::new(1024.0, 768.0);
        ctx.prefers_color_scheme = PrefersColorSchemeValue::Dark;
        assert!(evaluate_media_query(&q, &ctx));

        let ctx_light = MediaContext::new(1024.0, 768.0);
        assert!(!evaluate_media_query(&q, &ctx_light));
    }
}
