//! CSS Scroll Snap、变量、分页属性解析。

use super::*;
use crate::tokenizer::{Token, Tokenizer};

// ── CSS Scroll Snap 值类型 ──────────────────────────────────────────

/// CSS scroll-snap-type 值。
#[derive(Debug, Clone, PartialEq)]
pub enum ScrollSnapTypeValue {
    /// none。
    None,
    /// mandatory（必须吸附）。
    Mandatory,
    /// proximity（接近时吸附）。
    Proximity,
}

/// CSS scroll-snap-type 轴。
#[derive(Debug, Clone, PartialEq)]
pub enum ScrollSnapAxis {
    /// x 轴。
    X,
    /// y 轴。
    Y,
    /// 两个轴。
    Both,
}

/// CSS scroll-snap-align 值。
#[derive(Debug, Clone, PartialEq)]
pub enum ScrollSnapAlignValue {
    /// none。
    None,
    /// start。
    Start,
    /// end。
    End,
    /// center。
    Center,
}

/// CSS scroll-snap-stop 值。
#[derive(Debug, Clone, PartialEq)]
pub enum ScrollSnapStopValue {
    /// normal。
    Normal,
    /// always。
    Always,
}

/// CSS container-type 值。
#[derive(Debug, Clone, PartialEq)]
pub enum ContainerTypeValue {
    /// normal。
    Normal,
    /// size。
    Size,
    /// inline-size。
    InlineSize,
}

/// 解析 CSS scroll-snap-type 属性值。
///
/// 支持格式如 `"none"`、`"x mandatory"`、`"y proximity"`、`"both mandatory"`。
/// 返回 (strictness, axis) 元组。
pub fn parse_scroll_snap_type(value: &str) -> Option<(ScrollSnapTypeValue, Option<ScrollSnapAxis>)> {
    let value = value.trim().to_ascii_lowercase();

    if value == "none" {
        return Some((ScrollSnapTypeValue::None, None));
    }

    let parts: Vec<&str> = value.split_whitespace().collect();
    let mut strictness = None;
    let mut axis = None;

    for part in parts {
        match part {
            "mandatory" if strictness.is_none() => strictness = Some(ScrollSnapTypeValue::Mandatory),
            "proximity" if strictness.is_none() => strictness = Some(ScrollSnapTypeValue::Proximity),
            "x" if axis.is_none() => axis = Some(ScrollSnapAxis::X),
            "y" if axis.is_none() => axis = Some(ScrollSnapAxis::Y),
            "both" if axis.is_none() => axis = Some(ScrollSnapAxis::Both),
            _ => return None,
        }
    }

    strictness.map(|s| (s, axis))
}

/// 解析 CSS scroll-snap-align 属性值。
pub fn parse_scroll_snap_align(value: &str) -> Option<ScrollSnapAlignValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" => Some(ScrollSnapAlignValue::None),
        "start" => Some(ScrollSnapAlignValue::Start),
        "end" => Some(ScrollSnapAlignValue::End),
        "center" => Some(ScrollSnapAlignValue::Center),
        _ => None,
    }
}

/// 解析 CSS scroll-snap-stop 属性值。
pub fn parse_scroll_snap_stop(value: &str) -> Option<ScrollSnapStopValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(ScrollSnapStopValue::Normal),
        "always" => Some(ScrollSnapStopValue::Always),
        _ => None,
    }
}

/// 解析 CSS container-type 属性值。
pub fn parse_container_type(value: &str) -> Option<ContainerTypeValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(ContainerTypeValue::Normal),
        "size" => Some(ContainerTypeValue::Size),
        "inline-size" => Some(ContainerTypeValue::InlineSize),
        _ => None,
    }
}

/// CSS vertical-align 值。
#[derive(Debug, Clone, PartialEq)]
pub enum VerticalAlignValue {
    /// baseline（默认值）— 元素基线与父元素基线对齐。
    Baseline,
    /// top — 元素顶部与行盒顶部对齐。
    Top,
    /// middle — 元素中部与父元素基线 + 半 x-height 处对齐。
    Middle,
    /// bottom — 元素底部与行盒底部对齐。
    Bottom,
    /// text-top — 元素顶部与父元素字体的顶部对齐。
    TextTop,
    /// text-bottom — 元素底部与父元素字体的底部对齐。
    TextBottom,
    /// sub — 元素基线下移至适合下标的位置。
    Sub,
    /// super — 元素基线上移至适合上标的位置。
    Super,
    /// `<length-percentage>`（CSS 2.1 vertical-align 文法
    /// <https://www.w3.org/TR/CSS2/visudet.html#propdef-vertical-align>：元素基线
    /// 相对父元素基线抬升该长度/百分比）。`Percentage` 经 [`LengthValue::Percentage`]
    /// 承载（computed 百分比保持原形，对齐 Chromium oracle `50%`）。
    Length(LengthValue),
}

/// CSS cursor 值。
#[derive(Debug, Clone, PartialEq)]
pub enum CursorValue {
    /// auto。
    Auto,
    /// default。
    Default,
    /// pointer。
    Pointer,
    /// move。
    Move,
    /// text。
    Text,
    /// wait。
    Wait,
    /// crosshair。
    Crosshair,
    /// not-allowed。
    NotAllowed,
    /// grab。
    Grab,
    /// grabbing。
    Grabbing,
    /// help。
    Help,
    /// progress。
    Progress,
    /// n-resize。
    NResize,
    /// s-resize。
    SResize,
    /// e-resize。
    EResize,
    /// w-resize。
    WResize,
    /// ne-resize。
    NeResize,
    /// nw-resize。
    NwResize,
    /// se-resize。
    SeResize,
    /// sw-resize。
    SwResize,
    /// col-resize。
    ColResize,
    /// row-resize。
    RowResize,
    /// all-scroll。
    AllScroll,
    /// zoom-in。
    ZoomIn,
    /// zoom-out。
    ZoomOut,
    /// none。
    None,
}

/// 解析 CSS cursor 属性值。
pub fn parse_cursor(value: &str) -> Option<CursorValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(CursorValue::Auto),
        "default" => Some(CursorValue::Default),
        "pointer" => Some(CursorValue::Pointer),
        "move" => Some(CursorValue::Move),
        "text" => Some(CursorValue::Text),
        "wait" => Some(CursorValue::Wait),
        "crosshair" => Some(CursorValue::Crosshair),
        "not-allowed" => Some(CursorValue::NotAllowed),
        "grab" => Some(CursorValue::Grab),
        "grabbing" => Some(CursorValue::Grabbing),
        "help" => Some(CursorValue::Help),
        "progress" => Some(CursorValue::Progress),
        "n-resize" => Some(CursorValue::NResize),
        "s-resize" => Some(CursorValue::SResize),
        "e-resize" => Some(CursorValue::EResize),
        "w-resize" => Some(CursorValue::WResize),
        "ne-resize" => Some(CursorValue::NeResize),
        "nw-resize" => Some(CursorValue::NwResize),
        "se-resize" => Some(CursorValue::SeResize),
        "sw-resize" => Some(CursorValue::SwResize),
        "col-resize" => Some(CursorValue::ColResize),
        "row-resize" => Some(CursorValue::RowResize),
        "all-scroll" => Some(CursorValue::AllScroll),
        "zoom-in" => Some(CursorValue::ZoomIn),
        "zoom-out" => Some(CursorValue::ZoomOut),
        "none" => Some(CursorValue::None),
        _ => None,
    }
}

/// 解析 CSS opacity 属性值。
///
/// 支持数值（0.0-1.0）和百分比（如 `50%` → 0.5）。
/// 结果限制在 [0.0, 1.0] 范围内。
pub fn parse_opacity(value: &str) -> Option<f64> {
    parse_opacity_with_metrics(value, None, None, None, None)
}

/// [`parse_opacity`] 的元素真值形（k312）：math 求值随 sibling/font/root/lh
/// 基准（progress-computed 六链 lh/rex/rem 判例——`calc(progress(sign(1001em
/// − 10lh * progress(100px, 2rex, 10ex)) * 10em, 2rem, 12em) / 2)` 应 0.4，
/// 旧 `eval_calc(expr, None)` 无基准求值 0 入库）。None = 无元素视图维持
/// 既有 16px 约定口径。
///
/// <https://drafts.csswg.org/css-values-4/#font-relative-lengths>
pub fn parse_opacity_with_metrics(
    value: &str,
    sibling: Option<(u64, u64)>,
    font_px: Option<f64>,
    root_font_px: Option<f64>,
    line_height_px: Option<f64>,
) -> Option<f64> {
    let value = value.trim();
    if value.ends_with('%') {
        let pct: f64 = value.trim_end_matches('%').parse().ok()?;
        if !pct.is_finite() {
            return None;
        }
        Some((pct / 100.0).clamp(0.0, 1.0))
    } else if let Ok(num) = value.parse::<f64>() {
        if !num.is_finite() {
            return None;
        }
        Some(num.clamp(0.0, 1.0))
    } else {
        // css-values-4 §5.1 <opacity>：数学函数/calc() 形为合法 number 槽位
        //（round(1.1,1)→1、mod(1,1)→0；driving: round-mod-rem-serialize
        // opacity specified 等价类 + 写面 validity）。number 型门拒 px/deg
        // 混型叶；§10.12 Range Checking：NaN censor-to-zero 在此入库（0.0），
        // ∞ 形 fail-closed None（∞ opacity 有效但槽位承载未建模——
        // FIXME(types.rs:1420 同族) ∞ 管线桶另刀）。
        let expr = parse_math_function(value)?;
        if !calc_expr_is_number(&expr) {
            return None;
        }
        let v = super::types::eval_number_with_font_metrics(&expr, font_px, root_font_px, line_height_px, sibling)?;
        // §10.12 Range Checking：NaN censor-to-zero 在此入库（0.0）；±∞
        // fail-closed None（∞ opacity 有效但槽位承载未建模——
        // FIXME(types.rs:1420 同族) ∞ 管线桶另刀）。
        if v.is_nan() {
            return Some(0.0);
        }
        if !v.is_finite() {
            return None;
        }
        Some(v.clamp(0.0, 1.0))
    }
}

/// 解析 CSS vertical-align 属性值。
pub fn parse_vertical_align(value: &str) -> Option<VerticalAlignValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "baseline" => Some(VerticalAlignValue::Baseline),
        "top" => Some(VerticalAlignValue::Top),
        "middle" => Some(VerticalAlignValue::Middle),
        "bottom" => Some(VerticalAlignValue::Bottom),
        "text-top" => Some(VerticalAlignValue::TextTop),
        "text-bottom" => Some(VerticalAlignValue::TextBottom),
        "sub" => Some(VerticalAlignValue::Sub),
        "super" => Some(VerticalAlignValue::Super),
        _ => {
            let t = value.trim();
            // `<length-percentage>` 臂：数字开头前置门——vertical-align 文法无
            // auto/thin/medium/stretch/min-content 等关键字，防 parse_length 的
            // 关键字臂误收（如 `vertical-align: medium` 非法，thin/medium/thick
            // 会经关键字臂折成 px）。
            let first = t.as_bytes().first()?;
            if !(first.is_ascii_digit() || *first == b'-' || *first == b'+' || *first == b'.') {
                return None;
            }
            parse_length(t).map(VerticalAlignValue::Length)
        }
    }
}

/// 解析 1-4 个长度值的简写属性（如 scroll-margin、scroll-padding）。
///
/// 返回 [top, right, bottom, left]（按 CSS 简写规则展开）。
pub fn parse_length_shorthand(value: &str) -> Option<[LengthValue; 4]> {
    let parts: Vec<&str> = value.split_whitespace().collect();
    match parts.len() {
        1 => {
            let v = parse_length(parts[0])?;
            Some([v.clone(), v.clone(), v.clone(), v])
        }
        2 => {
            let tb = parse_length(parts[0])?;
            let lr = parse_length(parts[1])?;
            Some([tb.clone(), lr.clone(), tb, lr])
        }
        3 => {
            let top = parse_length(parts[0])?;
            let lr = parse_length(parts[1])?;
            let bottom = parse_length(parts[2])?;
            Some([top, lr.clone(), bottom, lr])
        }
        4 => {
            let top = parse_length(parts[0])?;
            let right = parse_length(parts[1])?;
            let bottom = parse_length(parts[2])?;
            let left = parse_length(parts[3])?;
            Some([top, right, bottom, left])
        }
        _ => None,
    }
}

/// 解析 CSS var() 函数引用。
///
/// 支持格式如 `var(--name)` 和 `var(--name, fallback)`。
pub fn parse_var(value: &str) -> Option<VarReference> {
    let value = value.trim();

    // CSS Values §4：函数名大小写不敏感（VAR ≡ Var ≡ var）。
    // https://www.w3.org/TR/css-variables-1/#using-variables
    // 自定义属性名（--x）大小写敏感，须保留原样。
    if !(value.len() >= 4 && value[..4].eq_ignore_ascii_case("var(") && value.ends_with(')')) {
        return None;
    }

    // 提取括号内的内容
    let inner = value.get(4..value.len() - 1)?.trim();

    // 找到逗号（如果有）
    if let Some(comma_pos) = inner.find(',') {
        let name = inner[..comma_pos].trim();
        if !is_custom_property_name(name) {
            return None;
        }
        let fallback = inner[comma_pos + 1..].trim().to_string();
        Some(VarReference {
            name: name.to_string(),
            fallback: Some(fallback),
        })
    } else {
        if !is_custom_property_name(inner) {
            return None;
        }
        Some(VarReference {
            name: inner.to_string(),
            fallback: None,
        })
    }
}

fn is_custom_property_name(name: &str) -> bool {
    let mut tokens = Tokenizer::new(name).collect_tokens().into_iter();
    matches!(tokens.next(), Some(Token::Ident(ident)) if ident.starts_with("--") && ident.len() > 2)
        && tokens.next().is_none()
}

// ── CSS Page Break 值类型 ──────────────────────────────────────────────

/// CSS page-break 属性值（page-break-before、page-break-after、page-break-inside）。
#[derive(Debug, Clone, PartialEq)]
pub enum PageBreakValue {
    /// auto。
    Auto,
    /// always。
    Always,
    /// avoid。
    Avoid,
    /// left。
    Left,
    /// right。
    Right,
}

/// 解析 CSS page-break 属性值。
pub fn parse_page_break(value: &str) -> Option<PageBreakValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(PageBreakValue::Auto),
        "always" => Some(PageBreakValue::Always),
        "avoid" => Some(PageBreakValue::Avoid),
        "left" => Some(PageBreakValue::Left),
        "right" => Some(PageBreakValue::Right),
        _ => None,
    }
}

/// CSS box-decoration-break 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum BoxDecorationBreakValue {
    /// slice。
    Slice,
    /// clone。
    Clone,
}

/// 解析 CSS box-decoration-break 属性值。
pub fn parse_box_decoration_break(value: &str) -> Option<BoxDecorationBreakValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "slice" => Some(BoxDecorationBreakValue::Slice),
        "clone" => Some(BoxDecorationBreakValue::Clone),
        _ => None,
    }
}

/// CSS image-rendering 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum ImageRenderingValue {
    /// auto。
    Auto,
    /// smooth。
    Smooth,
    /// high-quality。
    HighQuality,
    /// pixelated。
    Pixelated,
    /// crisp-edges。
    CrispEdges,
}

/// 解析 CSS image-rendering 属性值。
pub fn parse_image_rendering(value: &str) -> Option<ImageRenderingValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(ImageRenderingValue::Auto),
        "smooth" => Some(ImageRenderingValue::Smooth),
        "high-quality" => Some(ImageRenderingValue::HighQuality),
        "pixelated" => Some(ImageRenderingValue::Pixelated),
        "crisp-edges" => Some(ImageRenderingValue::CrispEdges),
        _ => None,
    }
}

/// CSS isolation 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum IsolationValue {
    /// auto。
    Auto,
    /// isolate。
    Isolate,
}

/// 解析 CSS isolation 属性值。
pub fn parse_isolation(value: &str) -> Option<IsolationValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(IsolationValue::Auto),
        "isolate" => Some(IsolationValue::Isolate),
        _ => None,
    }
}

/// CSS overlay 属性值（CSS Position 4）。
/// https://drafts.csswg.org/css-position-4/#overlay
#[derive(Debug, Clone, PartialEq)]
pub enum OverlayValue {
    /// none（初始值——不进 top layer）。
    None,
    /// auto（top layer 成员由 UA 规则/作者声明授予）。
    Auto,
}

/// 解析 CSS overlay 属性值。
pub fn parse_overlay(value: &str) -> Option<OverlayValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" => Some(OverlayValue::None),
        "auto" => Some(OverlayValue::Auto),
        _ => None,
    }
}

/// CSS break-inside 值。
#[derive(Debug, Clone, PartialEq)]
pub enum BreakInsideValue {
    /// auto。
    Auto,
    /// avoid。
    Avoid,
    /// avoid-page。
    AvoidPage,
    /// avoid-column。
    AvoidColumn,
    /// avoid-region（css-break-3 §break-between-and-inside，WPT css-typed-om
    /// break 页 break-inside avoid-region 键）。
    AvoidRegion,
}

/// CSS break-before / break-after 值。
#[derive(Debug, Clone, PartialEq)]
pub enum BreakValue {
    /// auto。
    Auto,
    /// avoid。
    Avoid,
    /// column。
    Column,
    /// page。
    Page,
    /// avoid-page。
    AvoidPage,
    /// avoid-column。
    AvoidColumn,
    /// region（WPT css-typed-om break 页 break-after/before region 关键字面；
    /// 上游 WPT 语料将 region 列为合法关键字，corpus 即权威）。
    Region,
    /// left（css-break-3 §break-between `<break-before>` 关键字；WPT
    /// css-typed-om break 页合法值面）。
    Left,
    /// right（css-break-3 §break-between）。
    Right,
    /// recto（css-break-3 §break-between）。
    Recto,
    /// verso（css-break-3 §break-between）。
    Verso,
}

/// CSS column-rule-width 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ColumnRuleWidthValue {
    /// medium。
    Medium,
    /// thin。
    Thin,
    /// thick。
    Thick,
    /// 长度值。
    Length(LengthValue),
}

/// CSS column-rule-style 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ColumnRuleStyleValue {
    /// none。
    None,
    /// hidden。
    Hidden,
    /// dotted。
    Dotted,
    /// dashed。
    Dashed,
    /// solid。
    Solid,
    /// double。
    Double,
    /// groove。
    Groove,
    /// ridge。
    Ridge,
    /// inset。
    Inset,
    /// outset。
    Outset,
}

/// 解析 CSS break-inside 属性值。
pub fn parse_break_inside(value: &str) -> Option<BreakInsideValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(BreakInsideValue::Auto),
        "avoid" => Some(BreakInsideValue::Avoid),
        "avoid-page" => Some(BreakInsideValue::AvoidPage),
        "avoid-column" => Some(BreakInsideValue::AvoidColumn),
        "avoid-region" => Some(BreakInsideValue::AvoidRegion),
        _ => None,
    }
}

/// 解析 CSS break-before 属性值。
pub fn parse_break_before(value: &str) -> Option<BreakValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(BreakValue::Auto),
        "avoid" => Some(BreakValue::Avoid),
        "column" => Some(BreakValue::Column),
        "page" => Some(BreakValue::Page),
        "avoid-page" => Some(BreakValue::AvoidPage),
        "avoid-column" => Some(BreakValue::AvoidColumn),
        "region" => Some(BreakValue::Region),
        "left" => Some(BreakValue::Left),
        "right" => Some(BreakValue::Right),
        "recto" => Some(BreakValue::Recto),
        "verso" => Some(BreakValue::Verso),
        _ => None,
    }
}

/// 解析 CSS break-after 属性值。
pub fn parse_break_after(value: &str) -> Option<BreakValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(BreakValue::Auto),
        "avoid" => Some(BreakValue::Avoid),
        "column" => Some(BreakValue::Column),
        "page" => Some(BreakValue::Page),
        "avoid-page" => Some(BreakValue::AvoidPage),
        "avoid-column" => Some(BreakValue::AvoidColumn),
        "region" => Some(BreakValue::Region),
        "left" => Some(BreakValue::Left),
        "right" => Some(BreakValue::Right),
        "recto" => Some(BreakValue::Recto),
        "verso" => Some(BreakValue::Verso),
        _ => None,
    }
}

/// 解析 CSS column-rule-width 属性值。
pub fn parse_column_rule_width(value: &str) -> Option<ColumnRuleWidthValue> {
    let v = value.trim().to_ascii_lowercase();
    match v.as_str() {
        "medium" => Some(ColumnRuleWidthValue::Medium),
        "thin" => Some(ColumnRuleWidthValue::Thin),
        "thick" => Some(ColumnRuleWidthValue::Thick),
        _ => {
            let length = parse_length(&v)?;
            if length_is_negative(&length) {
                return None;
            }
            Some(ColumnRuleWidthValue::Length(length))
        }
    }
}

fn length_is_negative(value: &LengthValue) -> bool {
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
        | LengthValue::Percentage(v) => *v < 0.0,
        _ => false,
    }
}

/// 解析 CSS column-rule-style 属性值。
pub fn parse_column_rule_style(value: &str) -> Option<ColumnRuleStyleValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" => Some(ColumnRuleStyleValue::None),
        "hidden" => Some(ColumnRuleStyleValue::Hidden),
        "dotted" => Some(ColumnRuleStyleValue::Dotted),
        "dashed" => Some(ColumnRuleStyleValue::Dashed),
        "solid" => Some(ColumnRuleStyleValue::Solid),
        "double" => Some(ColumnRuleStyleValue::Double),
        "groove" => Some(ColumnRuleStyleValue::Groove),
        "ridge" => Some(ColumnRuleStyleValue::Ridge),
        "inset" => Some(ColumnRuleStyleValue::Inset),
        "outset" => Some(ColumnRuleStyleValue::Outset),
        _ => None,
    }
}

/// CSS direction 值。
#[derive(Debug, Clone, PartialEq)]
pub enum DirectionValue {
    /// ltr（默认值）— 从左到右。
    Ltr,
    /// rtl — 从右到左。
    Rtl,
}

/// 解析 CSS direction 属性值。
pub fn parse_direction(value: &str) -> Option<DirectionValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "ltr" => Some(DirectionValue::Ltr),
        "rtl" => Some(DirectionValue::Rtl),
        _ => None,
    }
}

/// CSS unicode-bidi 值。
#[derive(Debug, Clone, PartialEq)]
pub enum UnicodeBidiValue {
    /// normal（默认值）。
    Normal,
    /// embed。
    Embed,
    /// isolate。
    Isolate,
    /// bidi-override。
    BidiOverride,
    /// isolate-override。
    IsolateOverride,
    /// plaintext。
    Plaintext,
}

/// 解析 CSS unicode-bidi 属性值。
pub fn parse_unicode_bidi(value: &str) -> Option<UnicodeBidiValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(UnicodeBidiValue::Normal),
        "embed" => Some(UnicodeBidiValue::Embed),
        "isolate" => Some(UnicodeBidiValue::Isolate),
        "bidi-override" => Some(UnicodeBidiValue::BidiOverride),
        "isolate-override" => Some(UnicodeBidiValue::IsolateOverride),
        "plaintext" => Some(UnicodeBidiValue::Plaintext),
        _ => None,
    }
}

/// CSS tab-size 值。
#[derive(Debug, Clone, PartialEq)]
pub enum TabSizeValue {
    /// 数字值（空格数；k38359 放宽 f64——css-text-3 `<number>` 实数域，
    /// 插值中点小数落槽，同 style-system types.rs 双 enum 同步）。
    Number(f64),
    /// 长度值（如 px、em）。
    Length(LengthValue),
}

/// 解析 CSS tab-size 属性值。
///
/// 支持实数（如 `4`、`6.5`）和长度值（如 `20px`、`1em`）。
pub fn parse_tab_size(value: &str) -> Option<TabSizeValue> {
    let value = value.trim();
    // 先尝试解析为实数（<number [0,∞]>：负值无效 IACVT——css-text-3
    // §tab-size-property "negative values are invalid"，既有 u32 面同拒）。
    if let Ok(n) = value.parse::<f64>() {
        // NaN/inf 字面量 Rust FromStr 可解析但 CSS 声明值非法
        //（css-values-4 §math-function：仅 math 树可达 inf/NaN）。
        return if n.is_finite() && n >= 0.0 {
            Some(TabSizeValue::Number(n))
        } else {
            None
        };
    }
    if matches!(
        value.to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return None;
    }
    // css-values-4 §10.5 math 函数形（calc-numbers calc(2 * 3)/calc(2 / 4)/
    // calc(10px) 语料钉面）：Number 树钳 0 取整（<number [0,∞]>，负值钳 0 与
    // OM computed clamp 同口径）；无 % 叶 LengthPercentage 树 px eval 存
    // Length（负长拒——槽域 [0,∞]）。% 叶/混维树拒（槽无 % 文法，calc(100%)
    // 置值即拒；`1px * sign(10%)` 内层 % 叶毒化同拒）。em/rem 形求值需元素
    // 字号（parse 期不可知）→ None（既有 IACVT 面不变；FIXME: math 树挂载
    // TabSizeValue 后收编 em 形）。
    // https://drafts.csswg.org/css-values-4/#math-function
    if let Some(expr) = parse_math_function(value) {
        return match calc_expr_math_type(&expr) {
            CalcMathType::Number => eval_calc(&expr, None).map(|n| {
                // <number [0,∞]>：math 形负值钳 0（css-values-4 §10.10 range
                // check，OM computed clamp 同口径）；k38359 Number 域放宽 f64
                // （FIXME 票落刀）——分数树收编（calc(2 / 4)=0.5 落槽）。
                TabSizeValue::Number(n.max(0.0))
            }),
            CalcMathType::LengthPercentage if !calc_expr_has_percentage_leaf(&expr) => {
                eval_calc(&expr, None).and_then(|px| {
                    if px >= 0.0 {
                        Some(TabSizeValue::Length(LengthValue::Px(px)))
                    } else {
                        None
                    }
                })
            }
            _ => None,
        };
    }
    // 再尝试解析为长度值
    let length = parse_length(value)?;
    if !tab_size_length_is_valid(&length) {
        return None;
    }
    Some(TabSizeValue::Length(length))
}

fn tab_size_length_is_valid(value: &LengthValue) -> bool {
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
        _ => false,
    }
}

/// CSS overflow-wrap 值。
#[derive(Debug, Clone, PartialEq)]
pub enum OverflowWrapValue {
    /// normal。
    Normal,
    /// break-word。
    BreakWord,
    /// anywhere。
    Anywhere,
}

/// 解析 CSS overflow-wrap 属性值。
pub fn parse_overflow_wrap(value: &str) -> Option<OverflowWrapValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(OverflowWrapValue::Normal),
        "break-word" => Some(OverflowWrapValue::BreakWord),
        "anywhere" => Some(OverflowWrapValue::Anywhere),
        _ => None,
    }
}

/// CSS text-align-last 值。
#[derive(Debug, Clone, PartialEq)]
pub enum TextAlignLastValue {
    /// auto。
    Auto,
    /// start。
    Start,
    /// end。
    End,
    /// left。
    Left,
    /// right。
    Right,
    /// center。
    Center,
    /// justify。
    Justify,
    /// match-parent（css-text-3 §6.2——块末行对齐取父 computed text-align；
    /// 刀 k38374，插值页 end→match-parent 对＋computed 页 gCS 回显闭环）。
    MatchParent,
}

/// 解析 CSS text-align-last 属性值。
pub fn parse_text_align_last(value: &str) -> Option<TextAlignLastValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(TextAlignLastValue::Auto),
        "start" => Some(TextAlignLastValue::Start),
        "end" => Some(TextAlignLastValue::End),
        "left" => Some(TextAlignLastValue::Left),
        "right" => Some(TextAlignLastValue::Right),
        "center" => Some(TextAlignLastValue::Center),
        "justify" => Some(TextAlignLastValue::Justify),
        "match-parent" => Some(TextAlignLastValue::MatchParent),
        _ => None,
    }
}

/// CSS text-group-align 值（CSS Text 4 #text-group-align-property）。
#[derive(Debug, Clone, PartialEq)]
pub enum TextGroupAlignValue {
    /// none（默认——行组不对齐）。
    None,
    /// start。
    Start,
    /// end。
    End,
    /// left。
    Left,
    /// right。
    Right,
    /// center。
    Center,
}

/// 解析 CSS text-group-align 属性值。
pub fn parse_text_group_align(value: &str) -> Option<TextGroupAlignValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" => Some(TextGroupAlignValue::None),
        "start" => Some(TextGroupAlignValue::Start),
        "end" => Some(TextGroupAlignValue::End),
        "left" => Some(TextGroupAlignValue::Left),
        "right" => Some(TextGroupAlignValue::Right),
        "center" => Some(TextGroupAlignValue::Center),
        _ => None,
    }
}

/// CSS font-variant-numeric 值。
#[derive(Debug, Clone, PartialEq)]
pub enum FontVariantNumericValue {
    /// normal。
    Normal,
    /// ordinal。
    Ordinal,
    /// slashed-zero。
    SlashedZero,
    /// lining-nums。
    LiningNums,
    /// oldstyle-nums。
    OldstyleNums,
    /// proportional-nums。
    ProportionalNums,
    /// tabular-nums。
    TabularNums,
    /// diagonal-fractions。
    DiagonalFractions,
    /// stacked-fractions。
    StackedFractions,
}

/// 解析 CSS font-variant-numeric 属性值。
pub fn parse_font_variant_numeric(value: &str) -> Option<FontVariantNumericValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(FontVariantNumericValue::Normal),
        "ordinal" => Some(FontVariantNumericValue::Ordinal),
        "slashed-zero" => Some(FontVariantNumericValue::SlashedZero),
        "lining-nums" => Some(FontVariantNumericValue::LiningNums),
        "oldstyle-nums" => Some(FontVariantNumericValue::OldstyleNums),
        "proportional-nums" => Some(FontVariantNumericValue::ProportionalNums),
        "tabular-nums" => Some(FontVariantNumericValue::TabularNums),
        "diagonal-fractions" => Some(FontVariantNumericValue::DiagonalFractions),
        "stacked-fractions" => Some(FontVariantNumericValue::StackedFractions),
        _ => None,
    }
}

/// CSS font-variant-caps 属性值。
/// https://drafts.csswg.org/css-fonts-4/#font-variant-caps-prop
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontVariantCapsValue {
    /// normal。
    Normal,
    /// small-caps。
    SmallCaps,
    /// all-small-caps。
    AllSmallCaps,
    /// petite-caps。
    PetiteCaps,
    /// all-petite-caps。
    AllPetiteCaps,
    /// unicase。
    Unicase,
    /// titling-caps。
    TitlingCaps,
}

/// 解析 CSS font-variant-caps 属性值。
pub fn parse_font_variant_caps(value: &str) -> Option<FontVariantCapsValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(FontVariantCapsValue::Normal),
        "small-caps" => Some(FontVariantCapsValue::SmallCaps),
        "all-small-caps" => Some(FontVariantCapsValue::AllSmallCaps),
        "petite-caps" => Some(FontVariantCapsValue::PetiteCaps),
        "all-petite-caps" => Some(FontVariantCapsValue::AllPetiteCaps),
        "unicase" => Some(FontVariantCapsValue::Unicase),
        "titling-caps" => Some(FontVariantCapsValue::TitlingCaps),
        _ => None,
    }
}

/// CSS font-variant-east-asian 属性值。
/// https://drafts.csswg.org/css-fonts-4/#font-variant-east-asian-prop
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontVariantEastAsianValue {
    /// normal。
    Normal,
    /// jis78。
    Jis78,
    /// jis83。
    Jis83,
    /// jis90。
    Jis90,
    /// jis04。
    Jis04,
    /// simplified。
    Simplified,
    /// traditional。
    Traditional,
    /// full-width。
    FullWidth,
    /// proportional-width。
    ProportionalWidth,
    /// ruby。
    Ruby,
}

/// 解析 CSS font-variant-east-asian 属性值。
pub fn parse_font_variant_east_asian(value: &str) -> Option<FontVariantEastAsianValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(FontVariantEastAsianValue::Normal),
        "jis78" => Some(FontVariantEastAsianValue::Jis78),
        "jis83" => Some(FontVariantEastAsianValue::Jis83),
        "jis90" => Some(FontVariantEastAsianValue::Jis90),
        "jis04" => Some(FontVariantEastAsianValue::Jis04),
        "simplified" => Some(FontVariantEastAsianValue::Simplified),
        "traditional" => Some(FontVariantEastAsianValue::Traditional),
        "full-width" => Some(FontVariantEastAsianValue::FullWidth),
        "proportional-width" => Some(FontVariantEastAsianValue::ProportionalWidth),
        "ruby" => Some(FontVariantEastAsianValue::Ruby),
        _ => None,
    }
}

/// CSS font-variant-position 属性值。
/// https://drafts.csswg.org/css-fonts-4/#font-variant-position-prop
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontVariantPositionValue {
    /// normal。
    Normal,
    /// sub。
    Sub,
    /// super。
    Super,
}

/// 解析 CSS font-variant-position 属性值。
pub fn parse_font_variant_position(value: &str) -> Option<FontVariantPositionValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(FontVariantPositionValue::Normal),
        "sub" => Some(FontVariantPositionValue::Sub),
        "super" => Some(FontVariantPositionValue::Super),
        _ => None,
    }
}

/// CSS `font-variant-alternates` 的组合值。
/// https://drafts.csswg.org/css-fonts-4/#font-variant-alternates-prop
#[derive(Debug, Clone, PartialEq, Eq, Default, Hash)]
pub enum FontVariantAlternatesValue {
    /// normal。
    #[default]
    Normal,
    /// 关键字/函数组合。
    Values(FontVariantAlternates),
}

/// `font-variant-alternates` 各独立分量。
#[derive(Debug, Clone, PartialEq, Eq, Default, Hash)]
pub struct FontVariantAlternates {
    /// historical-forms → OpenType `hist`。
    pub historical_forms: bool,
    /// stylistic(<feature-value-name>)。
    pub stylistic: Option<String>,
    /// styleset(<feature-value-name>#)。
    pub styleset: Vec<String>,
    /// character-variant(<feature-value-name>)。
    pub character_variant: Vec<String>,
    /// swash(<feature-value-name>)。
    pub swash: Option<String>,
    /// ornaments(<feature-value-name>)。
    pub ornaments: Option<String>,
    /// annotation(<feature-value-name>)。
    pub annotation: Option<String>,
}

/// 解析 CSS `font-variant-alternates` 的关键字/函数组合。
pub fn parse_font_variant_alternates(value: &str) -> Option<FontVariantAlternatesValue> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("normal") {
        return Some(FontVariantAlternatesValue::Normal);
    }

    let mut result = FontVariantAlternates::default();
    let mut rest = value;
    while !rest.trim_start().is_empty() {
        rest = rest.trim_start();
        const HISTORICAL_FORMS: &str = "historical-forms";
        if rest
            .get(..HISTORICAL_FORMS.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(HISTORICAL_FORMS))
        {
            let tail = &rest[HISTORICAL_FORMS.len()..];
            if result.historical_forms || tail.starts_with(|ch: char| !ch.is_whitespace()) {
                return None;
            }
            result.historical_forms = true;
            rest = tail;
            continue;
        }

        let open = rest.find('(')?;
        let function = rest[..open].trim().to_ascii_lowercase();
        if function.is_empty() || rest[..open].chars().any(char::is_whitespace) {
            return None;
        }
        let close = rest[open + 1..].find(')')? + open + 1;
        let mut args = Vec::new();
        for arg in rest[open + 1..close].split(',').map(str::trim) {
            if arg.is_empty() || !valid_feature_value_name(arg) {
                return None;
            }
            args.push(arg.to_string());
        }
        if args.is_empty() {
            return None;
        }
        match function.as_str() {
            "stylistic" if args.len() == 1 && result.stylistic.is_none() => {
                result.stylistic = args.into_iter().next();
            }
            "styleset" if result.styleset.is_empty() => result.styleset = args,
            // css-fonts-4 §font-variant-alternates-prop 文法 `character-variant(
            // <feature-value-name>#)`——逗号列表与 styleset 同形（wpt
            // font-variant-alternates-valid 钉 `character-variant(more, than, one)` 合法）；
            // 恒一次函数形与同函数重复仍由空表守卫拒。
            "character-variant" if result.character_variant.is_empty() => {
                result.character_variant = args;
            }
            "swash" if args.len() == 1 && result.swash.is_none() => {
                result.swash = args.into_iter().next();
            }
            "ornaments" if args.len() == 1 && result.ornaments.is_none() => {
                result.ornaments = args.into_iter().next();
            }
            "annotation" if args.len() == 1 && result.annotation.is_none() => {
                result.annotation = args.into_iter().next();
            }
            _ => return None,
        }
        rest = &rest[close + 1..];
    }
    Some(FontVariantAlternatesValue::Values(result))
}

fn valid_feature_value_name(value: &str) -> bool {
    let mut chars = value.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first == '-' || first.is_ascii_alphabetic())
        && chars.all(|ch| ch == '_' || ch == '-' || ch.is_ascii_alphanumeric())
}

/// 解析 CSS `font-stretch` / `font-width` 值为百分比（`normal` = 100）。
///
/// https://drafts.csswg.org/css-fonts-4/#font-width-prop
pub fn parse_font_stretch(value: &str) -> Option<f32> {
    let value = value.trim().to_ascii_lowercase();
    match value.as_str() {
        "normal" => Some(100.0),
        "ultra-condensed" => Some(50.0),
        "extra-condensed" => Some(62.5),
        "condensed" => Some(75.0),
        "semi-condensed" => Some(87.5),
        "semi-expanded" => Some(112.5),
        "expanded" => Some(125.0),
        "extra-expanded" => Some(150.0),
        "ultra-expanded" => Some(200.0),
        _ => value
            .strip_suffix('%')
            .and_then(|number| number.parse::<f32>().ok())
            // css-fonts-4 §font-width-prop 文法 `normal | <percentage [0,∞]> |
            // 关键字`：0% valid（font-width-computed round-trip 0% 腿驱动）、
            // 负 % invalid。
            .filter(|percentage| percentage.is_finite() && *percentage >= 0.0),
    }
}

/// CSS `font-feature-settings` 中的单个 OpenType feature。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FontFeatureSetting {
    /// 四字节 OpenType tag。
    pub tag: [u8; 4],
    /// feature 值（`on` = 1，`off` = 0，也可为非负整数）。
    pub value: u32,
}

/// CSS `font-feature-settings` 计算值。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FontFeatureSettingsValue {
    /// UA/字体默认设置。
    Normal,
    /// 显式 feature 列表，后出现的同 tag 项覆盖先出现项。
    Features(Vec<FontFeatureSetting>),
}

/// 解析 CSS `font-feature-settings`。
///
/// https://drafts.csswg.org/css-fonts-4/#font-feature-settings-prop
pub fn parse_font_feature_settings(value: &str) -> Option<FontFeatureSettingsValue> {
    parse_font_feature_settings_with_font(value, None)
}

/// [`parse_font_feature_settings`] 的字体基准变体：整数值位接受顶层 math
/// 函数形（css-values-4 §10.5 math function 可用于 <integer> 文法位，结果
/// 非整数四舍五入；font-property-unit-cycles
/// `"tnum" calc(1 * tan(atan2(1em, 1px)))` 10 腿驱动）。font 相对实参
/// （em/ex/ch/ic/cap）按给定字号解析——font-* 槽传父级 computed font-size
///（css-properties-values-api #dependency-cycles-via-relative-units），
/// None 保持纯字面解析（无基准不可求值）。
pub fn parse_font_feature_settings_with_font(value: &str, font_size: Option<f64>) -> Option<FontFeatureSettingsValue> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("normal") {
        return Some(FontFeatureSettingsValue::Normal);
    }
    if value.is_empty() {
        return None;
    }

    let mut features = Vec::new();
    for item in split_font_settings_list(value)? {
        let quote = item.as_bytes().first().copied()?;
        if quote != b'\'' && quote != b'"' {
            return None;
        }
        let close = item[1..].find(quote as char)? + 1;
        let tag_text = &item[1..close];
        if tag_text.len() != 4 || !tag_text.is_ascii() {
            return None;
        }
        let mut tag = [0; 4];
        tag.copy_from_slice(tag_text.as_bytes());
        let suffix = item[close + 1..].trim();
        let setting = if suffix.is_empty() || suffix.eq_ignore_ascii_case("on") {
            1
        } else if suffix.eq_ignore_ascii_case("off") {
            0
        } else if let Ok(v) = suffix.parse::<u32>() {
            v
        } else {
            font_slot_math_integer(suffix, font_size)?
        };
        features.push(FontFeatureSetting { tag, value: setting });
    }
    (!features.is_empty()).then_some(FontFeatureSettingsValue::Features(features))
}

/// settings 整数值位 math 求值（§10.5 <integer> 位 round 口径）。
fn font_slot_math_integer(suffix: &str, font_size: Option<f64>) -> Option<u32> {
    let font_size = font_size?;
    let expr = parse_math_function(suffix)?;
    if calc_expr_math_type(&expr) != CalcMathType::Number {
        return None;
    }
    let v = eval_calc_with_context(&expr, &font_settings_calc_context(font_size))?;
    v.is_finite().then(|| v.round() as u32)
}

/// settings 数值位 math 求值（<number> 位，f32 承载）。
fn font_slot_math_number_f32(suffix: &str, font_size: Option<f64>) -> Option<f32> {
    let font_size = font_size?;
    let expr = parse_math_function(suffix)?;
    if calc_expr_math_type(&expr) != CalcMathType::Number {
        return None;
    }
    let v = eval_calc_with_context(&expr, &font_settings_calc_context(font_size))?;
    v.is_finite().then_some(v as f32)
}

/// font settings math 实参求值的字体基准 CalcContext：度量派生比 ex/cap
/// 0.8、ch/ic 1.0（ch 兜底 1em——css-values-4 §5.1.2 Ahem 口径，同
/// style-system 合成 ctx；font-property-unit-cycles ch 腿期望 30 钉面）。
fn font_settings_calc_context(font_size: f64) -> CalcContext {
    CalcContext {
        font_size: Some(font_size),
        root_font_size: Some(font_size),
        x_height: Some(font_size * 0.8),
        cap_height: Some(font_size * 0.8),
        ch_width: Some(font_size * 1.0),
        ic_width: Some(font_size * 1.0),
        ..Default::default()
    }
}

/// CSS `font-variation-settings` 中的单个 OpenType variation axis。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontVariationSetting {
    /// 四字节 OpenType axis tag。
    pub tag: [u8; 4],
    /// axis 坐标。
    pub value: f32,
}

// rustc 1.99 移除 `impl Hash for f32/f64`（NaN ≠ NaN / -0.0 == 0.0 违反 Hash
// 契约）。指纹用途下 Debug 串哈希：确定性（shortest-roundtrip 跨运行稳定）且
// 对本类型字段 injective（-0.0/-0.0e… 与 0.0 文本可区分）；全 NaN 形并桶仅
// 影响 memo 命中率（NaN 值本身非法 CSS，不产正确性问题）。
impl std::hash::Hash for FontVariationSetting {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        format!("{self:?}").hash(state);
    }
}

/// CSS `font-variation-settings` 计算值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum FontVariationSettingsValue {
    /// 使用字体/高级字体属性决定的默认 axis。
    Normal,
    /// 显式 axis 列表。
    Settings(Vec<FontVariationSetting>),
}

/// 解析 CSS `font-variation-settings`。
///
/// https://drafts.csswg.org/css-fonts-4/#font-variation-settings-def
pub fn parse_font_variation_settings(value: &str) -> Option<FontVariationSettingsValue> {
    parse_font_variation_settings_with_font(value, None)
}

/// [`parse_font_variation_settings`] 的字体基准变体：坐标位接受顶层 math
/// 函数形（css-fonts-4 §font-variation-settings-def <number> 位 + css-values-4
/// §10.5；font-property-unit-cycles `"xhgt" calc(1 * tan(atan2(1em, 1px)))`
/// 10 腿驱动）。font 相对实参按给定字号解析（dependency-cycles 口径，见
/// [`parse_font_feature_settings_with_font`]）。
pub fn parse_font_variation_settings_with_font(
    value: &str,
    font_size: Option<f64>,
) -> Option<FontVariationSettingsValue> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("normal") {
        return Some(FontVariationSettingsValue::Normal);
    }
    if value.is_empty() {
        return None;
    }

    let mut settings = Vec::new();
    for item in split_font_settings_list(value)? {
        let quote = item.as_bytes().first().copied()?;
        if quote != b'\'' && quote != b'"' {
            return None;
        }
        let close = item[1..].find(quote as char)? + 1;
        let tag_text = &item[1..close];
        if tag_text.len() != 4 || !tag_text.is_ascii() {
            return None;
        }
        let mut tag = [0; 4];
        tag.copy_from_slice(tag_text.as_bytes());
        let value = item[close + 1..]
            .trim()
            .parse::<f32>()
            .ok()
            .or_else(|| font_slot_math_number_f32(item[close + 1..].trim(), font_size))?;
        if !value.is_finite() {
            return None;
        }
        settings.push(FontVariationSetting { tag, value });
    }
    (!settings.is_empty()).then_some(FontVariationSettingsValue::Settings(settings))
}

fn split_font_settings_list(value: &str) -> Option<Vec<&str>> {
    // https://drafts.csswg.org/css-fonts-4/#font-feature-settings-prop
    // 顶层逗号感知：函数实参内逗号非分隔——math 整数位
    // `"tnum" calc(1 * tan(atan2(1em, 1px)))` 的 atan2 实参逗号曾被当项
    // 分隔（split 只感知引号态），suffix 破形整解析 None（font-property-
    // unit-cycles settings 10 直写腿驱动）。括号深度计数（引号字面内
    // 括号/逗号不计数）；变体设置坐标位（font-variation-settings）同此
    // 分隔语义。
    let mut items = Vec::new();
    let mut quote = None;
    let mut start = 0;
    let mut depth = 0usize;

    for (idx, ch) in value.char_indices() {
        match quote {
            Some(active) if ch == active => quote = None,
            Some(_) => {}
            None if ch == '\'' || ch == '"' => quote = Some(ch),
            None if ch == '(' || ch == '[' || ch == '{' => depth += 1,
            None if ch == ')' || ch == ']' || ch == '}' => depth = depth.saturating_sub(1),
            None if ch == ',' && depth == 0 => {
                let item = value[start..idx].trim();
                if item.is_empty() {
                    return None;
                }
                items.push(item);
                start = idx + ch.len_utf8();
            }
            None => {}
        }
    }
    if quote.is_some() {
        return None;
    }
    let item = value[start..].trim();
    if item.is_empty() {
        return None;
    }
    items.push(item);
    Some(items)
}

/// CSS `font-variant-ligatures` 计算值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct FontVariantLigaturesValue {
    /// `liga` / `clig`；`None` 表示 normal。
    pub common: Option<bool>,
    /// `dlig`；`None` 表示 normal。
    pub discretionary: Option<bool>,
    /// `hlig`；`None` 表示 normal。
    pub historical: Option<bool>,
    /// `calt`；`None` 表示 normal。
    pub contextual: Option<bool>,
}

/// 解析 CSS `font-variant-ligatures`。
///
/// https://drafts.csswg.org/css-fonts-4/#font-variant-ligatures-prop
pub fn parse_font_variant_ligatures(value: &str) -> Option<FontVariantLigaturesValue> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("normal") {
        return Some(FontVariantLigaturesValue::default());
    }
    if value.eq_ignore_ascii_case("none") {
        return Some(FontVariantLigaturesValue {
            common: Some(false),
            discretionary: Some(false),
            historical: Some(false),
            contextual: Some(false),
        });
    }

    let mut result = FontVariantLigaturesValue::default();
    let mut saw_keyword = false;
    for keyword in value.split_ascii_whitespace() {
        let (slot, enabled) = match keyword.to_ascii_lowercase().as_str() {
            "common-ligatures" => (&mut result.common, true),
            "no-common-ligatures" => (&mut result.common, false),
            "discretionary-ligatures" => (&mut result.discretionary, true),
            "no-discretionary-ligatures" => (&mut result.discretionary, false),
            "historical-ligatures" => (&mut result.historical, true),
            "no-historical-ligatures" => (&mut result.historical, false),
            "contextual" => (&mut result.contextual, true),
            "no-contextual" => (&mut result.contextual, false),
            _ => return None,
        };
        if slot.replace(enabled).is_some() {
            return None;
        }
        saw_keyword = true;
    }
    saw_keyword.then_some(result)
}

/// https://drafts.csswg.org/css-fonts-4/#font-synthesis
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FontSynthesisValue {
    /// Synthesize bold weight.
    pub weight: bool,
    /// Synthesize italic style.
    pub style: bool,
    /// Synthesize small-caps.
    pub small_caps: bool,
    /// Synthesize sub/super position.
    pub position: bool,
}

impl Default for FontSynthesisValue {
    fn default() -> Self {
        Self {
            weight: true,
            style: true,
            small_caps: true,
            position: true,
        }
    }
}

/// https://drafts.csswg.org/css-fonts-4/#font-synthesis
pub fn parse_font_synthesis(value: &str) -> Option<FontSynthesisValue> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return Some(FontSynthesisValue {
            weight: false,
            style: false,
            small_caps: false,
            position: false,
        });
    }

    let mut result = FontSynthesisValue {
        weight: false,
        style: false,
        small_caps: false,
        position: false,
    };
    let mut saw_keyword = false;
    for token in value.split_whitespace() {
        match token.to_ascii_lowercase().as_str() {
            "weight" => {
                if result.weight {
                    return None;
                }
                result.weight = true;
            }
            "style" => {
                if result.style {
                    return None;
                }
                result.style = true;
            }
            "small-caps" => {
                if result.small_caps {
                    return None;
                }
                result.small_caps = true;
            }
            "position" => {
                if result.position {
                    return None;
                }
                result.position = true;
            }
            _ => return None,
        }
        saw_keyword = true;
    }
    saw_keyword.then_some(result)
}
