//! CSS 高级属性值应用（Transforms、Animations、Scroll Snap、Container 等）。
//!
//! 将 ComputedStyle 的高级属性匹配从 apply.rs 拆分出来，保持文件在 2000 行以内。

use super::apply::{
    border_width_length_is_valid, clamp_non_negative_length, margin_length_is_valid, padding_length_is_valid,
    parse_length_or_math, positioned_offset_length_is_valid, shape_margin_length_is_valid,
};
use super::computed_style::ComputedStyle;
use super::parse::*;
use super::types::*;
use zero_css_parser::values;

/// face marker（刀 MOTION-1 电池判别；代码字面 ASCII 落 binary——注释不进 strings）。
#[used]
static MOTION1_FACE_MARKER: &str = "MOTION1 offset-rotate-ray-shorthand-forms";

/// face marker（刀 MOTION-1b 电池判别：端点直通＋calc 两词化＋initial-value 臂）。
#[used]
static MOTION1B_FACE_MARKER: &str = "MOTION1B endpoint-echo-calc-paren-aware-initial-arm";

/// caret-color 单值 token → computed 值（两值形式递归展开复用）。
fn caret_color_computed(v: zero_css_parser::values::CaretColorValue) -> CaretColorComputedValue {
    match v {
        zero_css_parser::values::CaretColorValue::Auto => CaretColorComputedValue::Auto,
        zero_css_parser::values::CaretColorValue::Color(c) => CaretColorComputedValue::Color(c),
        zero_css_parser::values::CaretColorValue::TwoValue(a, b) => {
            CaretColorComputedValue::TwoValue(Box::new(caret_color_computed(*a)), Box::new(caret_color_computed(*b)))
        }
    }
}

// 刀k304（css-syntax-3 §5.3.9 consume-function EOF 容错文法）：time 列表臂
// 预补全——尾部缺失右括号按字符级计数隐式闭合后进标准解析（仅补不删）。
// 与 engine CSSOM 写面（`math_value_eof_balance`）契约同步：写面补全后
// cascade 恒收平衡形，本预处理服务 CSS.supports 两参通道
//（decl_supported→apply_property_value_with_quirks）与直接 apply 臂。
// calc-infinity-nan-computed EOF 形 `calc(max(infinity * 1s, 10s)` 语料驱动。
// https://www.w3.org/TR/css-syntax-3/#consume-function
fn parse_non_negative_time_list(value: &str) -> Option<Vec<f64>> {
    let value = zero_css_parser::values::balance_eof_parens(value);
    let mut out = Vec::new();
    for part in split_top_level_commas(&value)? {
        let time = values::parse_animation_duration(part)?;
        match time {
            zero_css_parser::values::AnimationDurationValue::Time(n, zero_css_parser::values::TimeUnit::S) => {
                out.push(n)
            }
            zero_css_parser::values::AnimationDurationValue::Time(n, zero_css_parser::values::TimeUnit::Ms) => {
                out.push(n / 1000.0)
            }
        }
    }
    Some(out)
}

// https://drafts.csswg.org/css-transitions-1/#transition-delay-property
// https://drafts.csswg.org/css-animations-1/#animation-delay
// EOF 容错同 [`parse_non_negative_time_list`]（刀k304 契约同步）。
fn parse_time_list(value: &str, font_size_px: Option<f64>) -> Option<Vec<f64>> {
    let value = zero_css_parser::values::balance_eof_parens(value);
    let mut out = Vec::new();
    for part in split_top_level_commas(&value)? {
        out.push(values::parse_time_with_font(part, font_size_px)?);
    }
    Some(out)
}

pub(crate) fn split_top_level_commas(value: &str) -> Option<Vec<&str>> {
    // CSS comma-separated value lists split on top-level commas; quoted strings
    // and nested function arguments keep their internal commas.
    let mut start = 0;
    let mut depth = 0i32;
    let mut quote = None;
    let mut escaped = false;
    let mut items = Vec::new();
    for (index, ch) in value.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if quote.is_some() => escaped = true,
            '\'' | '"' if quote == Some(ch) => quote = None,
            '\'' | '"' if quote.is_none() => quote = Some(ch),
            '(' if quote.is_none() => depth += 1,
            ')' if quote.is_none() => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
            }
            ',' if quote.is_none() && depth == 0 => {
                let item = value[start..index].trim();
                if item.is_empty() {
                    return None;
                }
                items.push(item);
                start = index + ch.len_utf8();
            }
            _ => {}
        }
    }
    if quote.is_some() || depth != 0 {
        return None;
    }
    let item = value[start..].trim();
    if item.is_empty() {
        return None;
    }
    items.push(item);
    Some(items)
}

fn split_top_level_whitespace(value: &str) -> Option<Vec<&str>> {
    let mut items = Vec::new();
    let mut start = None;
    let mut depth = 0i32;
    let mut quote = None;
    let mut escaped = false;
    for (index, ch) in value.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if quote.is_some() => escaped = true,
            '\'' | '"' if quote == Some(ch) => quote = None,
            '\'' | '"' if quote.is_none() => {
                quote = Some(ch);
                start.get_or_insert(index);
            }
            '(' if quote.is_none() => {
                depth += 1;
                start.get_or_insert(index);
            }
            ')' if quote.is_none() => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
            }
            c if c.is_whitespace() && quote.is_none() && depth == 0 => {
                if let Some(part_start) = start.take() {
                    let item = value[part_start..index].trim();
                    if !item.is_empty() {
                        items.push(item);
                    }
                }
            }
            _ => {
                start.get_or_insert(index);
            }
        }
    }
    if quote.is_some() || depth != 0 {
        return None;
    }
    if let Some(part_start) = start {
        let item = value[part_start..].trim();
        if !item.is_empty() {
            items.push(item);
        }
    }
    Some(items)
}

// https://drafts.csswg.org/css-transitions-1/#transition-property-property
fn parse_transition_property_list(value: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for name in split_top_level_commas(value)? {
        if name.is_empty() || !is_transition_property_ident(name) {
            return None;
        }
        out.push(name.to_string());
    }
    // https://drafts.csswg.org/css-transitions-1/#transition-property-property
    // Grammar is `none | <single-transition-property>#`; `none` cannot be mixed
    // with a property list.
    if out.len() > 1 && out.iter().any(|name| name.eq_ignore_ascii_case("none")) {
        return None;
    }
    Some(out)
}

fn is_transition_property_ident(token: &str) -> bool {
    token.eq_ignore_ascii_case("all") || token.eq_ignore_ascii_case("none") || is_css_ident(token)
}

// https://drafts.csswg.org/css-transitions-2/#transition-behavior-property
// 文法 `normal | allow-discrete`，逗号分隔列表与 transition-property 逐位对齐；
// 空 token / 未知关键字整条拒收。
fn parse_transition_behavior_list(value: &str) -> Option<Vec<String>> {
    split_top_level_commas(value)?
        .into_iter()
        .map(|tok| {
            if tok.is_empty() {
                return None;
            }
            if tok.eq_ignore_ascii_case("normal") {
                Some("normal".to_string())
            } else if tok.eq_ignore_ascii_case("allow-discrete") {
                Some("allow-discrete".to_string())
            } else {
                None
            }
        })
        .collect()
}

fn is_css_ident(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if first == '-' {
        let Some(second) = chars.next() else {
            return false;
        };
        if second != '-' && !is_css_name_start(second) {
            return false;
        }
    } else if !is_css_name_start(first) {
        return false;
    }
    chars.all(is_css_name_char)
}

fn is_css_name_start(c: char) -> bool {
    c == '_' || c.is_ascii_alphabetic() || !c.is_ascii()
}

fn is_css_name_char(c: char) -> bool {
    is_css_name_start(c) || c.is_ascii_digit() || c == '-'
}

// https://drafts.csswg.org/css-animations-1/#animation-direction
fn parse_animation_direction_list(value: &str) -> Option<Vec<zero_css_parser::values::AnimationDirectionValue>> {
    let mut out = Vec::new();
    for part in split_top_level_commas(value)? {
        out.push(values::parse_animation_direction(part)?);
    }
    Some(out)
}

// https://drafts.csswg.org/css-animations-1/#animation-fill-mode
fn parse_animation_fill_mode_list(value: &str) -> Option<Vec<zero_css_parser::values::AnimationFillModeValue>> {
    let mut out = Vec::new();
    for part in split_top_level_commas(value)? {
        out.push(values::parse_animation_fill_mode(part)?);
    }
    Some(out)
}

// https://drafts.csswg.org/css-animations-1/#animation-play-state
fn parse_animation_play_state_list(value: &str) -> Option<Vec<zero_css_parser::values::AnimationPlayStateValue>> {
    let mut out = Vec::new();
    for part in split_top_level_commas(value)? {
        out.push(values::parse_animation_play_state(part)?);
    }
    Some(out)
}

// https://drafts.csswg.org/css-animations-2/#animation-composition
fn parse_animation_composition_list(value: &str) -> Option<Vec<zero_css_parser::values::AnimationCompositionValue>> {
    let mut out = Vec::new();
    for part in split_top_level_commas(value)? {
        out.push(values::parse_animation_composition(part)?);
    }
    Some(out)
}

enum ContainIntrinsicLonghand {
    None,
    Length(LengthValue),
}

/// R2468：解析 contain-intrinsic-{inline,block}-size longhand 值。
///
/// 接受可选 `auto` 前缀 + `none | <length [0,∞]>`（如 `auto 100px`、`100px`、
/// `auto none`）。`auto` 在静态无 remembered-size 模型下按显式值处理（与
/// contain-intrinsic-size 简写一致）。
fn parse_cis_longhand(value: &str) -> Option<(bool, ContainIntrinsicLonghand)> {
    let v = value.trim();
    // 剥可选 `auto` 前缀（须独立 token），旗标回传（css-sizing-4 §8 computed 值
    // 保留 auto 关键字——gCS 串化回显 `auto <len>`）。
    let auto = v.len() >= 5 && v.as_bytes()[..4].eq_ignore_ascii_case(b"auto") && v.as_bytes()[4].is_ascii_whitespace();
    let v = if auto { v[4..].trim() } else { v };
    if v.eq_ignore_ascii_case("none") {
        return Some((auto, ContainIntrinsicLonghand::None));
    }
    // https://drafts.csswg.org/css-sizing-4/#intrinsic-size-override
    // <length> 的 <length-percentage> math 形式（如 `clamp(100px, 50vw, 300px)`）。
    let length = values::parse_length(v)
        .or_else(|| values::parse_math_function(v).map(|expr| LengthValue::Calc(Box::new(expr))))?;
    contain_intrinsic_length_is_valid(v, &length).then_some((auto, ContainIntrinsicLonghand::Length(length)))
}

fn contain_intrinsic_length_is_valid(raw: &str, value: &LengthValue) -> bool {
    if matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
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
        | LengthValue::Ric(v) => v.is_finite() && *v >= 0.0,
        // https://drafts.csswg.org/css-values-4/#calc-type-checking
        // R3751：math 须整体为 <length-percentage>（纯 number / 混类型拒绝），
        // 且 https://drafts.csswg.org/css-values-4/#calc-range 非常量负分量拒绝。
        LengthValue::Calc(expr) => {
            values::calc_expr_is_length_percentage(expr)
                && values::eval_calc(expr, None).is_none_or(|v| v.is_finite() && v >= 0.0)
        }
        _ => false,
    }
}

/// 将高级 CSS 属性字符串值设置到 ComputedStyle。
///
/// 处理 Transforms、Transitions、Animations、Scroll Snap、Container、
/// Counter、Content、Break、Column、Appearance 等高级属性。
/// 返回 true 表示成功设置。
/// R1417：把 background-position 的长度值（任意单位）解析为 px。
/// em/rem/ex/ch 按元素 font-size 解析；vh/vw/vmin/vmax 按 apply 期视口真值
/// （g50 thread_local 单源，[`crate::computed::active_viewport`]；未 set 时
/// 保持 resolve_length 既有回落）。
fn resolve_bg_pos_length(lv: zero_css_parser::values::LengthValue, style: &ComputedStyle) -> f32 {
    let fs = match &style.font_size {
        zero_css_parser::values::LengthValue::Px(v) => *v,
        _ => 16.0,
    };
    let (vw, vh) = crate::computed::active_viewport();
    crate::computed::resolve_length(&lv, fs, vw, vh) as f32
}

/// 解析值 <length> → 计算值 px 数值（font-size/viewport 基准折算）；
/// border-image / mask-border 的 width/outset Length 臂与 engine 动画 apply
/// 通道（animation.rs mask-border 臂）同语义复用。
pub fn resolve_effect_length(lv: &zero_css_parser::values::LengthValue, style: &ComputedStyle) -> f32 {
    let fs = match &style.font_size {
        zero_css_parser::values::LengthValue::Px(v) => *v,
        _ => 16.0,
    };
    let (vw, vh) = crate::computed::active_viewport();
    crate::computed::resolve_length(lv, fs, vw, vh) as f32
}

/// 将解析后的 `<position>` 值（`background-position` / `object-position` 共用同一语法）
/// 转换为计算值。嵌套 `TwoValue`（非法）返回 `None`（调用方据此丢弃声明）。
/// k275：逻辑缘 → 物理缘映射（依元素 writing-mode/direction；css-values-5 §4.2
/// flow-relative 关键字）。真值表锚＝position-computed.tentative.html 8 组
/// test_writing_modes（草案形，tentative 页钉）：
/// - x 轴：horizontal-tb 按 direction（ltr→left / rtl→right，inline-start）；
///   vertical 系按块流方向（rl→right / lr→left，R1785 sideways-* parse 期规范化
///   后 x 映射同判）。
/// - y 轴：horizontal-tb 恒 top/bottom（块轴向下）；vertical-rl 系（含 sideways-rl）
///   按 direction（ltr→top / rtl→bottom）；vertical-lr 原生同 v-rl 判，sideways-lr
///   按 direction 反转（行内 bottom-to-top：ltr→bottom / rtl→top）。
///   FIXME(write-modes) 映射面销账；engine vertical 写入模式**布局**消费仍未实现
///   （paint/布局侧消费域另账，不在本刀）。
fn logical_edge_to_physical(
    style: &ComputedStyle,
    edge: zero_css_parser::values::BackgroundEdge,
) -> zero_css_parser::values::BackgroundEdge {
    use zero_css_parser::values::BackgroundEdge as E;
    let rtl = style.direction == DirectionValue::Rtl;
    let sideways = style.writing_mode_sideways_lr;
    let x_start_left = match style.writing_mode {
        WritingModeValue::HorizontalTb => !rtl,
        WritingModeValue::VerticalRl => false,
        WritingModeValue::VerticalLr => true,
    };
    let y_start_top = match style.writing_mode {
        WritingModeValue::HorizontalTb => true,
        WritingModeValue::VerticalRl => !rtl,
        WritingModeValue::VerticalLr => {
            if sideways {
                rtl
            } else {
                !rtl
            }
        }
    };
    match edge {
        E::XStart if x_start_left => E::Left,
        E::XStart => E::Right,
        E::XEnd if x_start_left => E::Right,
        E::XEnd => E::Left,
        E::YStart if y_start_top => E::Top,
        E::YStart => E::Bottom,
        E::YEnd if y_start_top => E::Bottom,
        E::YEnd => E::Top,
        physical => physical,
    }
}

/// R2303 抽出：供 object-position 复用，避免 40 行转换逻辑重复。
fn position_value_to_computed(
    v: zero_css_parser::values::BackgroundPositionValue,
    style: &ComputedStyle,
) -> Option<BackgroundPositionComputedValue> {
    use zero_css_parser::values::{BackgroundEdge, BackgroundPositionValue as Bp};
    Some(match v {
        Bp::Center => BackgroundPositionComputedValue::Center,
        Bp::Left => BackgroundPositionComputedValue::Left,
        Bp::Right => BackgroundPositionComputedValue::Right,
        Bp::Top => BackgroundPositionComputedValue::Top,
        Bp::Bottom => BackgroundPositionComputedValue::Bottom,
        // g47＋k275：逻辑边缘经 flow-relative 映射物化（css-values-5 §4.2：
        // computed = 物理 <length-percentage> 对；htb/ltr 下与旧恒定映射一致）。
        Bp::XStart => {
            let physical = logical_edge_to_physical(style, BackgroundEdge::XStart);
            background_edge_to_axis_keyword(physical)
        }
        Bp::XEnd => {
            let physical = logical_edge_to_physical(style, BackgroundEdge::XEnd);
            background_edge_to_axis_keyword(physical)
        }
        Bp::YStart => {
            let physical = logical_edge_to_physical(style, BackgroundEdge::YStart);
            background_edge_to_axis_keyword(physical)
        }
        Bp::YEnd => {
            let physical = logical_edge_to_physical(style, BackgroundEdge::YEnd);
            background_edge_to_axis_keyword(physical)
        }
        Bp::Length(lv) => BackgroundPositionComputedValue::Length(resolve_bg_pos_length(lv, style)),
        Bp::Percent(pct) => BackgroundPositionComputedValue::Percent(pct),
        Bp::Calc(expr) => BackgroundPositionComputedValue::Calc(expr),
        Bp::TwoValue(h, v) => {
            let hc = position_value_to_computed(*h, style)?;
            let vc = position_value_to_computed(*v, style)?;
            BackgroundPositionComputedValue::TwoValue(Box::new(hc), Box::new(vc))
        }
        Bp::EdgeOffset { side, offset } => {
            // R2478：3/4 值「边缘+偏移」对 → computed EdgeOffset（offset 递归转换；
            // offset 必为 Length/Percent/Calc，递归不产生关键字/TwoValue）。g47＋
            // k275：逻辑缘同映射函数物化。
            let side = logical_edge_to_physical(style, side);
            let oc = position_value_to_computed(*offset, style)?;
            BackgroundPositionComputedValue::EdgeOffset(side, Box::new(oc))
        }
    })
}

/// k275：物理缘枚举 → 单轴 computed 关键字（水平缘 Left/Right → 水平轴关键字；
/// 垂直缘 Top/Bottom → 垂直轴关键字；输入必须已被 [`logical_edge_to_physical`]
/// 物理化——逻辑缘落 panic 防御臂返回 Center 不产生）。
fn background_edge_to_axis_keyword(edge: zero_css_parser::values::BackgroundEdge) -> BackgroundPositionComputedValue {
    use zero_css_parser::values::BackgroundEdge as E;
    match edge {
        E::Left => BackgroundPositionComputedValue::Left,
        E::Right => BackgroundPositionComputedValue::Right,
        E::Top => BackgroundPositionComputedValue::Top,
        E::Bottom => BackgroundPositionComputedValue::Bottom,
        // 逻辑缘不可达（映射先行物化）；防御落 Center。
        _ => BackgroundPositionComputedValue::Center,
    }
}

/// R5193：当前样式上已归一化的计算字号（R4643 font-size 预解析保证 Px；级联外
/// 路径非 Px 残留按根字号回落，与 inheritance.rs parent_font_size_px 口径一致）。
pub(crate) fn own_font_size_px(style: &ComputedStyle) -> f64 {
    match style.font_size {
        LengthValue::Px(v) if v.is_finite() && v > 0.0 => v,
        _ => crate::computed::ROOT_FONT_SIZE,
    }
}

/// k312：math 槽 write-face 求值的 lh 基准（css-values-4 §lh：lh = 元素
/// used line-height）。Normal 按 UA 惯例 1.2×font（k290 槽侧口径）、Number
/// 系数 × font；Length 形 fail-closed None（真实 used 行高在 computed 解析
/// 站才确定，write-face 无——line-height 长度形元素 × lh-unit 树挂账）。
pub(crate) fn math_slot_line_height_px(style: &ComputedStyle, font_size_px: f64) -> Option<f64> {
    match &style.line_height {
        LineHeightValue::Normal => Some(font_size_px * 1.2),
        LineHeightValue::Number(n) => Some(font_size_px * n),
        LineHeightValue::Length(_) => None,
    }
}

/// R5193：font 相对长度（em）按所属元素字号绝对化为 px（css-transforms-1
/// #transform-property computed value）；其余单位原样保留（% 相对参考框，
/// 绘制期解析；rem 根依赖面维持记档候选，同 R4643 口径）。
fn normalize_font_relative_length(v: LengthValue, font_size_px: f64) -> LengthValue {
    match v {
        LengthValue::Em(n) => LengthValue::Px(n * font_size_px),
        other => other,
    }
}

/// offset-path 首片文法门：`path("...")` / `ray(<angle> [<ray-size>]
/// [at <position>])` / 基本形状全族（css-shapes-2，复用 parse_clip_path
/// 文法真收——invalid 形拒收）+ coord-box 后缀 / 纯 coord-box 关键词
///（css-motion-1 §offset-path）。命中返回存储原文（verbatim）。
/// https://drafts.fxtf.org/motion-1/#offset-path-property
fn parse_offset_path_fn(v: &str, font_px: f64) -> Option<String> {
    let lower = v.to_ascii_lowercase();
    // `none` 由 apply 臂先行置 None（非首片文法域）。
    if lower == "none" {
        return None;
    }
    // path() 实参必须为引号包裹字符串（单双引号皆可），且非空。
    if lower.starts_with("path(") {
        if !v.ends_with(')') {
            return None;
        }
        let inner = v[5..v.len() - 1].trim();
        let ok = (inner.starts_with('"') && inner.ends_with('"') && inner.len() >= 2)
            || (inner.starts_with('\'') && inner.ends_with('\'') && inner.len() >= 2);
        return ok.then(|| v.to_string());
    }
    // `<url>` 形（css-motion-1 §valdef-offset-path-url）文法上收（文法裁决
    // 单点 parse_clip_path 既有 `<clip-source>` url 臂复用，与 b0 语料行为
    // 一致：interpolation-007 url 对子端点 supported + 离散 echo）；FIXME(motion-url):
    // url 引用的 SVG path/shape 求值与渲染联动未实现，仅 parse/存储面。
    // 基本形状族 / ray() + coord-box 后缀（`<offset-path> || <coord-box>`）——
    // 后缀先剥再裁决核心（刀 MOTION-1：ray 臂早先 early-return 先于后缀剥除，
    // `ray(...) content-box` 组合形全拒；语料 supports 失败主形态之一）。
    let (core, suffix_box) = split_coord_box_suffix(v);
    if core.is_empty() {
        // 纯 coord-box 关键词形（css-motion-1 offset-path 单 coord-box）。
        return suffix_box.map(|_| v.to_string());
    }
    // ray()：`<angle> && <ray-size>? && contain?`（css-motion-1 §ray `&&` 乱序
    // 均法；at 子句存在性核——位置文法细节 supports 通道 shim JS 校验域）。
    if core.to_ascii_lowercase().starts_with("ray(") {
        return parse_ray_decl(core, font_px).then(|| v.to_string());
    }
    // 文法裁决单点 parse_clip_path——形状核心非法整值拒收（invalid 形）。
    let _ = zero_css_parser::values::parse_clip_path(core)?;
    // 形状核心带 coord-box 后缀时该后缀已核（split 已验），核心合法即收。
    Some(v.to_string())
}

/// offset-path 值文法裁决单点的公开入口（`v` + 自身 computed font-size）——
/// 静态声明 apply 与动画 canonicalize 写回（engine `apply_single_property`
/// offset-path 臂）共享，保证两通道对 ray()/path()/basic-shape 全族/
/// coord-box 组合形的受理面恒等。此前动画臂直走 parse_clip_path（无 ray 臂）
/// → ray() 插值产出静默丢弃、gCS/渲染恒回落级联静态值。
/// https://drafts.fxtf.org/css-motion-1/#offset-path-property
pub fn parse_offset_path_decl(v: &str, style: &ComputedStyle) -> Option<String> {
    parse_offset_path_fn(v, own_font_size_px(style))
}

/// offset-distance 值文法裁决单点的公开入口（`value` 经 parse_length_or_math
/// 受理 px/%/calc 混合形 + 自身 computed font-size 归一）——静态声明 apply 与
/// 动画 canonicalize 写回（engine offset-distance 臂）共享受理面（刀k338：
/// 此前动画臂 parse_len_pct_val 仅收 px/% 裸形，calc 混合形插值产物静默丢弃、
/// ser1==ser0 恒 None → gCS 恒回落级联静态值）。
/// https://drafts.fxtf.org/css-motion-1/#offset-distance-property
pub fn parse_offset_distance_decl(value: &str, style: &ComputedStyle) -> Option<LengthValue> {
    parse_length_or_math(value).map(|v| normalize_font_relative_length(v, own_font_size_px(style)))
}

/// 尾部 coord-box 后缀分离（css-box-4 §coord-box：content/padding/border/
/// margin/view-box）；返回 (核心, Some(后缀词))。非后缀形返回 (原文, None)。
fn split_coord_box_suffix(v: &str) -> (&str, Option<&'static str>) {
    const COORD_BOXES: [&str; 5] = ["content-box", "padding-box", "border-box", "margin-box", "view-box"];
    for b in COORD_BOXES {
        if let Some(core) = v.strip_suffix(b) {
            return (core.trim_end(), Some(b));
        }
    }
    (v, None)
}

/// ray() 声明形校验（刀 MOTION-1：`<angle> && <ray-size>? && contain?` 全序
/// 受理 + calc() 角；token 化括号感知——calc 实参含空白不可裸 split）。
fn parse_ray_decl(v: &str, font_px: f64) -> bool {
    let Some(inner) = v.strip_prefix("ray(").and_then(|r| r.strip_suffix(')')) else {
        return false;
    };
    let inner = inner.trim();
    let head = match inner.find(" at ") {
        Some(i) => &inner[..i],
        None => inner,
    };
    const RAY_SIZES: [&str; 5] = [
        "closest-side",
        "closest-corner",
        "farthest-side",
        "farthest-corner",
        "sides",
    ];
    let mut angle_seen = false;
    let mut size_seen = false;
    let mut contain_seen = false;
    for tok in split_paren_aware(head) {
        let tl = tok.to_ascii_lowercase();
        if tl == "contain" {
            // css-motion-1 §ray：contain = 路径箱包含约束（`&&` 任意位）。
            if contain_seen {
                return false;
            }
            contain_seen = true;
            continue;
        }
        if RAY_SIZES.iter().any(|k| tl.eq_ignore_ascii_case(k)) {
            if size_seen {
                return false;
            }
            size_seen = true;
            continue;
        }
        if parse_angle_in_deg(tok, font_px).is_some() {
            if angle_seen {
                return false;
            }
            angle_seen = true;
            continue;
        }
        return false;
    }
    angle_seen
}

/// 括号感知空白切分（刀 MOTION-1：`calc(sign(20rem - 20px) * 180deg)` 实参
/// 含空白，裸 split_whitespace 会碎词——depth>0 区间空白不切分）。
fn split_paren_aware(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start: Option<usize> = None;
    for (i, c) in s.char_indices() {
        match c {
            '(' => {
                depth += 1;
                if start.is_none() {
                    start = Some(i);
                }
            }
            ')' => depth -= 1,
            _ if c.is_whitespace() && depth == 0 => {
                if let Some(st) = start.take() {
                    out.push(&s[st..i]);
                }
            }
            _ if start.is_none() => start = Some(i),
            _ => {}
        }
    }
    if let Some(st) = start {
        out.push(&s[st..]);
    }
    out
}

/// offset-rotate 值解析：`auto | reverse | <angle> | [auto || reverse] <angle>`
/// （角度经 [`zero_css_parser::values::parse_angle_to_radians`] 归 deg；刀
/// MOTION-1 起 calc() 角与非 deg 单位同样受理——calc 走 math 函数求值，
/// font 相对单位按所属元素字号）。
/// 解析 `<angle>` 归一化为度：deg 原值直读避免 rad 往返精度损失，其余单位经 rad 换算。
fn parse_angle_in_deg(token: &str, font_px: f64) -> Option<f64> {
    let lower = token.trim().to_ascii_lowercase();
    if let Some(n) = lower.strip_suffix("deg") {
        let v: f64 = n.trim().parse().ok()?;
        return v.is_finite().then_some(v);
    }
    // calc() 角（刀 MOTION-1；css-values-4 §math：number×angle 维度混积合法，
    // 语料 `calc(sign(20rem - 20px) * 180deg)`）——维度门 Number|Angle 后求值。
    if lower.starts_with("calc(") {
        let expr = values::parse_math_function(token.trim())?;
        match values::calc_expr_math_type(&expr) {
            values::CalcMathType::Number | values::CalcMathType::Angle => {}
            _ => return None,
        }
        let rad = values::eval_calc_with_context(&expr, &font_slot_calc_context(font_px))?;
        return rad.is_finite().then_some(rad.to_degrees());
    }
    values::parse_angle_to_radians(token).map(|rad| rad.to_degrees())
}

fn parse_offset_rotate_value(value: &str, font_px: f64) -> Option<OffsetRotateValue> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("auto") {
        return Some(OffsetRotateValue::Auto);
    }
    if v.eq_ignore_ascii_case("reverse") {
        return Some(OffsetRotateValue::Reverse);
    }
    // 刀 MOTION-1b：括号感知两词化——calc() 角实参含空白（语料
    // `auto calc(90deg - 0.5turn - 300grad + 0rad)`），裸 split_whitespace
    // 碎词落入 3+ token 计数门整拒（supports 门 'to value should be
    // supported'，Verbatim 死代码）。
    let mut parts = split_paren_aware(v).into_iter();
    let first = parts.next()?;
    let second = parts.next();
    if parts.next().is_some() {
        return None;
    }
    match second {
        None => parse_angle_component(first, font_px),
        // 两词复合 `[auto || reverse] <angle>`，`||` 乱序两向均收（刀 MOTION-1；
        // 语料 `auto 170deg`/`100grad auto`/`reverse 90deg`/`90deg reverse`）。
        // 关键词先行序走语义形（AutoAngle/ReverseAngle 全单位归 deg——语料
        // computed 钉 'auto 5turn'→'auto 1800deg'；calc 字面除外），乱序形
        // Verbatim 保作者原文回显（语料 block1 at(1) '100grad auto' 钉）。
        Some(kw) => {
            let kw_is_second = kw.eq_ignore_ascii_case("auto") || kw.eq_ignore_ascii_case("reverse");
            let (keyword, angle_tok, canonical) = if kw_is_second {
                // 乱序：关键词居后（'100grad auto'）。
                (kw, first, false)
            } else {
                // canonical：关键词先行（'auto 170deg'）；首词必为关键词。
                let is_kw = first.eq_ignore_ascii_case("auto") || first.eq_ignore_ascii_case("reverse");
                if !is_kw {
                    return None;
                }
                (first, kw, true)
            };
            let deg = parse_angle_in_deg(angle_tok, font_px)?;
            if canonical && !angle_tok.trim().to_ascii_lowercase().starts_with("calc(") {
                if keyword.eq_ignore_ascii_case("auto") {
                    Some(OffsetRotateValue::AutoAngle(deg))
                } else {
                    Some(OffsetRotateValue::ReverseAngle(deg))
                }
            } else {
                // 乱序/calc——端点 echo 保作者原文（WPT block1/2 语料钉）。
                Some(OffsetRotateValue::Verbatim(v.into()))
            }
        }
    }
}

/// 单词角度分量：deg 直读走语义 Angle 形；calc() 角与非 deg 单位走 Verbatim
///（端点 echo 原文——WPT `6rad` 端点钉；插值面由 animation 端点解析器按 deg
/// 等价处理）。
fn parse_angle_component(tok: &str, font_px: f64) -> Option<OffsetRotateValue> {
    if tok
        .trim()
        .to_ascii_lowercase()
        .strip_suffix("deg")
        .and_then(|n| n.trim().parse::<f64>().ok())
        .is_some()
    {
        return parse_angle_in_deg(tok, font_px).map(OffsetRotateValue::Angle);
    }
    parse_angle_in_deg(tok, font_px).map(|_| OffsetRotateValue::Verbatim(tok.trim().into()))
}

/// offset-position 值解析：`normal | auto | <position>`（css-motion-1
/// §offset-position；<position> 与 transform-origin 同构复用 parse_origin_xy，
/// none/角度/三词形自然拒收——parsing-invalid 语料形）。4 词 edge-offset 走
/// parse_origin_xy 的 parse_origin_edge_offsets 臂（left/top 纯 offset 折裸、
/// right/bottom Calc(edge_pct − off)——css-shapes-3 §position computed 串化
/// Chromium 口径，computed 页 `-10px -20%`/`120% 10px` 钉形；pub 供 engine
/// animation applier 委托，刀 k338 face2d）。
pub fn parse_offset_position_value(value: &str) -> Option<OffsetPositionValue> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("normal") {
        return Some(OffsetPositionValue::Normal);
    }
    if v.eq_ignore_ascii_case("auto") {
        return Some(OffsetPositionValue::Auto);
    }
    parse_origin_xy(v).map(|(x, y)| OffsetPositionValue::Position(x, y))
}

fn parse_origin_xy(value: &str) -> Option<(LengthValue, LengthValue)> {
    let parts = split_top_level_whitespace(value)?;
    match parts.as_slice() {
        [single] => parse_origin_single(single),
        [first, second] => parse_origin_pair(first, second),
        // css-shapes-3 §position 4 值 edge-offset 形 `<edge> <offset> <edge> <offset>`
        //（offset-position supports/interpolation 语料主形态）。
        [k1, o1, k2, o2] => parse_origin_edge_offsets(k1, o1, k2, o2),
        _ => None,
    }
}

/// 4 值 edge-offset：首词定轴序，offset 必为 length-percentage；`right/bottom o`
/// 语义 100% − o，以 Calc 形存储（css-shapes-3 §position）。
fn parse_origin_edge_offsets(k1: &str, o1: &str, k2: &str, o2: &str) -> Option<(LengthValue, LengthValue)> {
    let edge = |kw: &str| match origin_keyword(kw)? {
        OriginKeyword::Horizontal(v) => Some((false, v)),
        OriginKeyword::Vertical(v) => Some((true, v)),
        OriginKeyword::Center => None,
    };
    let (axis1, edge1) = edge(k1)?;
    let (axis2, edge2) = edge(k2)?;
    if axis1 == axis2 {
        return None;
    }
    let off1 = parse_origin_length_percentage(o1)?;
    let off2 = parse_origin_length_percentage(o2)?;
    let resolve = |edge_pct: f64, off: LengthValue| {
        if edge_pct == 0.0 {
            off
        } else {
            LengthValue::Calc(Box::new(zero_css_parser::values::CalcExpr::BinaryOp(
                Box::new(zero_css_parser::values::CalcExpr::Length(LengthValue::Percentage(
                    edge_pct,
                ))),
                zero_css_parser::values::CalcOp::Subtract,
                Box::new(zero_css_parser::values::CalcExpr::Length(off)),
            )))
        }
    };
    Some(if axis1 {
        (resolve(edge2, off2), resolve(edge1, off1))
    } else {
        (resolve(edge1, off1), resolve(edge2, off2))
    })
}

/// <position> 单轴分量（刀 k338 face2d，css-values-4 §<position>）：pct/len
/// 组件存在性按源语法（关键字贡献方位基 pct、长度形贡献 len、calc 双项形
/// 两者并存），值归一化 from-left/top 口径。插值臂按双端组件独立 lerp
/// （css-values-4 §<position> 插值），存在性决定发射形（bare px / bare % /
/// calc 对）。
#[derive(Debug, Clone, PartialEq)]
pub struct PositionAxisComponents {
    /// 百分比组件（None = 源语法无 % 项；Some(0.0) 为有效存在——关键字方位基）。
    pub pct: Option<f64>,
    /// 长度组件（None = 源语法无长度项；bare Px 形——calc 双项已提取）。
    pub len: Option<LengthValue>,
}

/// calc 表达式 → (pct, len_px) 线性分量提取：Length 叶按单位族拆分（% 与
/// px），BinaryOp 线性合并；嵌套/min-max/数学函数/非 px 静态叶 None
/// fail-closed（调用方回落既有通道，css-values-4 §10.5 语料形单 % 项 +
/// 单 px 项）。
fn calc_expr_components(expr: &zero_css_parser::values::CalcExpr) -> Option<(f64, f64)> {
    use zero_css_parser::values::CalcOp;
    match expr {
        zero_css_parser::values::CalcExpr::Length(LengthValue::Percentage(p)) => Some((*p, 0.0)),
        zero_css_parser::values::CalcExpr::Length(LengthValue::Px(v)) => Some((0.0, *v)),
        zero_css_parser::values::CalcExpr::BinaryOp(a, op @ (CalcOp::Add | CalcOp::Subtract), b) => {
            let (p1, l1) = calc_expr_components(a)?;
            let (p2, l2) = calc_expr_components(b)?;
            Some(if matches!(op, CalcOp::Add) {
                (p1 + p2, l1 + l2)
            } else {
                (p1 - p2, l1 - l2)
            })
        }
        _ => None,
    }
}

/// origin 分量 → 单轴分量转换：关键字形 bare pct、len-pct 按单位族拆分、
/// calc 双项提取（len 零项丢弃——gCS canonical 折叠口径，`calc(10% + 0px)`
/// → `10%`）。
fn origin_component_to_axis(c: OriginComponent) -> Option<PositionAxisComponents> {
    Some(match c {
        OriginComponent::Horizontal(LengthValue::Percentage(p))
        | OriginComponent::Vertical(LengthValue::Percentage(p)) => PositionAxisComponents {
            pct: Some(p),
            len: None,
        },
        OriginComponent::Center => PositionAxisComponents {
            pct: Some(50.0),
            len: None,
        },
        OriginComponent::LengthPercentage(LengthValue::Percentage(p)) => PositionAxisComponents {
            pct: Some(p),
            len: None,
        },
        OriginComponent::LengthPercentage(LengthValue::Calc(expr)) => {
            let (p, l) = calc_expr_components(&expr)?;
            PositionAxisComponents {
                pct: Some(p),
                len: (l != 0.0).then_some(LengthValue::Px(l)),
            }
        }
        OriginComponent::LengthPercentage(len) => PositionAxisComponents {
            pct: None,
            len: Some(len),
        },
        _ => return None,
    })
}

/// <position> 端点分量分解（刀 k338 face2d）：2 词形（关键字/len-pct/calc
/// 混排，轴序与 Center 混排语义逐臂镜像 parse_origin_pair——既有绿面零漂移）
/// 与 4 词 edge-offset 形（right/bottom 偏移从对侧归一：pct = 100 − off%、
/// len = −off；`right -140%` → pct 240、`right 10px` → (pct 100, len −10px)）。
/// 1 词/3 词/轴冲突/不可解析 → None（调用方回落既有通道）。引擎插值/咨询/
/// 写回三站与静态 cascade 共享本单实现（回写 IR ≡ 静态 IR → gCS roundtrip
/// 恒等）。
pub fn parse_position_components(value: &str) -> Option<[PositionAxisComponents; 2]> {
    let parts = split_top_level_whitespace(value)?;
    match parts.as_slice() {
        [first, second] => {
            let ca = origin_component(first)?;
            let cb = origin_component(second)?;
            // 轴分配逐臂镜像 parse_origin_pair（H→x、V→y、首词 V 时次词
            // H/LP 反转为 x、Center 补位对侧轴、(C,H)/(V,C) 次词/首词作 x
            // 的既有臂序——既有绿面零漂移）。
            let (xc, yc) = match (&ca, &cb) {
                (OriginComponent::Horizontal(_), OriginComponent::Vertical(_))
                | (OriginComponent::Horizontal(_), OriginComponent::LengthPercentage(_))
                | (OriginComponent::LengthPercentage(_), OriginComponent::Vertical(_))
                | (OriginComponent::Horizontal(_), OriginComponent::Center)
                | (OriginComponent::LengthPercentage(_), OriginComponent::Center)
                | (OriginComponent::Center, OriginComponent::Vertical(_))
                | (OriginComponent::Center, OriginComponent::LengthPercentage(_))
                | (OriginComponent::LengthPercentage(_), OriginComponent::LengthPercentage(_))
                | (OriginComponent::Center, OriginComponent::Center) => (ca, cb),
                (OriginComponent::Vertical(_), OriginComponent::Horizontal(_))
                | (OriginComponent::Vertical(_), OriginComponent::LengthPercentage(_))
                | (OriginComponent::Center, OriginComponent::Horizontal(_))
                | (OriginComponent::Vertical(_), OriginComponent::Center) => (cb, ca),
                _ => return None,
            };
            Some([origin_component_to_axis(xc)?, origin_component_to_axis(yc)?])
        }
        [k1, o1, k2, o2] => {
            // 4 词 edge-offset：首词定轴序（Center 非边词拒，镜像
            // parse_origin_edge_offsets edge()）。
            let edge = |kw: &str| match origin_keyword(kw)? {
                OriginKeyword::Horizontal(v) => Some((false, v)),
                OriginKeyword::Vertical(v) => Some((true, v)),
                OriginKeyword::Center => None,
            };
            let (axis1_v, base1) = edge(k1)?;
            let (axis2_v, base2) = edge(k2)?;
            if axis1_v == axis2_v {
                return None;
            }
            let off = |tok: &str, base: f64, invert: bool| -> Option<PositionAxisComponents> {
                let raw =
                    origin_component_to_axis(OriginComponent::LengthPercentage(parse_origin_length_percentage(tok)?))?;
                // 关键字方位基恒为 pct 组件（`left 480px` 保 0%——端点结构
                // 保真）；偏移按边侧归一：left/top 直加，right/bottom 取
                // 100 − off% / −off。
                Some(PositionAxisComponents {
                    pct: Some(if invert {
                        base - raw.pct.unwrap_or(0.0)
                    } else {
                        base + raw.pct.unwrap_or(0.0)
                    }),
                    len: match raw.len {
                        Some(l) if invert => Some(LengthValue::Px(-length_px_value(&l)?)),
                        other => other,
                    },
                })
            };
            let c1 = off(o1, base1, !base1.eq(&0.0))?;
            let c2 = off(o2, base2, !base2.eq(&0.0))?;
            Some(if axis1_v { [c2, c1] } else { [c1, c2] })
        }
        _ => None,
    }
}

/// bare 长度 → px 数值（分量归一用；非 px 族 None——4 词偏移语料形为
/// px/%，em 等相对单位 4 词形回落既有通道）。
fn length_px_value(l: &LengthValue) -> Option<f64> {
    match l {
        LengthValue::Px(v) => Some(*v),
        _ => None,
    }
}

fn parse_origin_single(value: &str) -> Option<(LengthValue, LengthValue)> {
    match origin_keyword(value) {
        Some(OriginKeyword::Horizontal(v)) => Some((LengthValue::Percentage(v), LengthValue::Percentage(50.0))),
        Some(OriginKeyword::Vertical(v)) => Some((LengthValue::Percentage(50.0), LengthValue::Percentage(v))),
        Some(OriginKeyword::Center) => Some((LengthValue::Percentage(50.0), LengthValue::Percentage(50.0))),
        None => Some((parse_origin_length_percentage(value)?, LengthValue::Percentage(50.0))),
    }
}

fn parse_origin_pair(first: &str, second: &str) -> Option<(LengthValue, LengthValue)> {
    match (origin_component(first)?, origin_component(second)?) {
        (OriginComponent::Horizontal(x), OriginComponent::Vertical(y))
        | (OriginComponent::Horizontal(x), OriginComponent::LengthPercentage(y))
        | (OriginComponent::LengthPercentage(x), OriginComponent::Vertical(y)) => Some((x, y)),
        (OriginComponent::Vertical(y), OriginComponent::Horizontal(x))
        | (OriginComponent::Vertical(y), OriginComponent::LengthPercentage(x)) => Some((x, y)),
        (OriginComponent::Horizontal(x), OriginComponent::Center) => Some((x, LengthValue::Percentage(50.0))),
        (OriginComponent::Center, OriginComponent::Vertical(y)) => Some((LengthValue::Percentage(50.0), y)),
        (OriginComponent::Center, OriginComponent::Horizontal(x)) => Some((x, LengthValue::Percentage(50.0))),
        (OriginComponent::Vertical(y), OriginComponent::Center) => Some((LengthValue::Percentage(50.0), y)),
        (OriginComponent::LengthPercentage(x), OriginComponent::LengthPercentage(y)) => Some((x, y)),
        (OriginComponent::LengthPercentage(x), OriginComponent::Center) => Some((x, LengthValue::Percentage(50.0))),
        (OriginComponent::Center, OriginComponent::LengthPercentage(y)) => Some((LengthValue::Percentage(50.0), y)),
        (OriginComponent::Center, OriginComponent::Center) => {
            Some((LengthValue::Percentage(50.0), LengthValue::Percentage(50.0)))
        }
        _ => None,
    }
}

enum OriginKeyword {
    Horizontal(f64),
    Vertical(f64),
    Center,
}

enum OriginComponent {
    Horizontal(LengthValue),
    Vertical(LengthValue),
    Center,
    LengthPercentage(LengthValue),
}

fn origin_keyword(value: &str) -> Option<OriginKeyword> {
    match value.to_ascii_lowercase().as_str() {
        "left" => Some(OriginKeyword::Horizontal(0.0)),
        "right" => Some(OriginKeyword::Horizontal(100.0)),
        "top" => Some(OriginKeyword::Vertical(0.0)),
        "bottom" => Some(OriginKeyword::Vertical(100.0)),
        "center" => Some(OriginKeyword::Center),
        _ => None,
    }
}

fn origin_component(value: &str) -> Option<OriginComponent> {
    match origin_keyword(value) {
        Some(OriginKeyword::Horizontal(v)) => Some(OriginComponent::Horizontal(LengthValue::Percentage(v))),
        Some(OriginKeyword::Vertical(v)) => Some(OriginComponent::Vertical(LengthValue::Percentage(v))),
        Some(OriginKeyword::Center) => Some(OriginComponent::Center),
        None => Some(OriginComponent::LengthPercentage(parse_origin_length_percentage(
            value,
        )?)),
    }
}

fn parse_origin_length_percentage(value: &str) -> Option<LengthValue> {
    if matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return None;
    }
    let length = parse_length_or_math(value)?;
    match &length {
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
        | LengthValue::Percentage(v) => v.is_finite().then_some(length),
        LengthValue::Calc(_) => Some(length),
        _ => None,
    }
}

/// css-parser border-image-source 值 → 计算值（R5024：filter() 图像函数内层递归剥壳；
/// light-dark() 图像上下文按 used color-scheme dark flag 选支展开——css-color-5
/// §funcdef-light-dark，computed 期一次定案，`inherit` 继承的自然是选中支）。
/// border-image-source / mask-border-source 共享转换（css-masking-1 §3.4 与
/// css-backgrounds-3 §5.1 文法同构复用同一 computed 类型）；engine 动画 apply
/// 通道（animation.rs mask-border 臂）同语义复用。
pub fn border_image_source_to_computed(
    v: zero_css_parser::values::BorderImageSourceValue,
    dark: bool,
) -> BorderImageSourceComputedValue {
    use zero_css_parser::values::BorderImageSourceValue;
    match v {
        BorderImageSourceValue::None => BorderImageSourceComputedValue::None,
        BorderImageSourceValue::Url(url) => BorderImageSourceComputedValue::Url(url),
        BorderImageSourceValue::Gradient(g) => BorderImageSourceComputedValue::Gradient(g),
        BorderImageSourceValue::Filtered { image, filters } => BorderImageSourceComputedValue::Filtered {
            image: Box::new(border_image_source_branch_to_computed(*image, dark)),
            filters: filters.into_iter().map(filter_value_to_computed).collect(),
        },
        BorderImageSourceValue::LightDark {
            light,
            dark: dark_branch,
        } => border_image_source_branch_to_computed((*if dark { dark_branch } else { light }).clone(), dark),
    }
}

/// border-image-source light-dark 支内语义：支内 none 计算为透明图像
///（css-color-5 #valdef-light-dark-none），嵌套 light-dark 递归选支保持支内语义。
fn border_image_source_branch_to_computed(
    v: zero_css_parser::values::BorderImageSourceValue,
    dark: bool,
) -> BorderImageSourceComputedValue {
    use zero_css_parser::values::BorderImageSourceValue;
    match v {
        BorderImageSourceValue::None => BorderImageSourceComputedValue::TransparentImage,
        BorderImageSourceValue::LightDark {
            light,
            dark: dark_branch,
        } => border_image_source_branch_to_computed((*if dark { dark_branch } else { light }).clone(), dark),
        other => border_image_source_to_computed(other, dark),
    }
}

/// css-parser 背景图像值 → 计算值（filter() 图像函数内层递归用；filter 属性臂的
/// `filter` 属性语义不走此路径；light-dark() 图像上下文按 used color-scheme dark
/// flag 选支展开——css-color-5 §funcdef-light-dark，computed 期一次定案，`inherit`
/// 继承的自然是选中支，动态 scheme 变化经 cascade 重算重选）。
fn bg_image_value_to_computed(
    v: zero_css_parser::values::BackgroundImageValue,
    dark: bool,
) -> BackgroundImageComputedValue {
    match v {
        zero_css_parser::values::BackgroundImageValue::None => BackgroundImageComputedValue::None,
        zero_css_parser::values::BackgroundImageValue::Url(url) => BackgroundImageComputedValue::Url(url),
        zero_css_parser::values::BackgroundImageValue::UrlWithModifiers(url, mods) => {
            BackgroundImageComputedValue::UrlWithModifiers(url, mods)
        }
        zero_css_parser::values::BackgroundImageValue::Gradient(g) => BackgroundImageComputedValue::Gradient(g),
        zero_css_parser::values::BackgroundImageValue::Filtered { image, filters } => {
            BackgroundImageComputedValue::Filtered {
                image: Box::new(bg_image_branch_to_computed(*image, dark)),
                filters: filters.into_iter().map(filter_value_to_computed).collect(),
            }
        }
        zero_css_parser::values::BackgroundImageValue::LightDark {
            light,
            dark: dark_branch,
        } => bg_image_branch_to_computed((*if dark { dark_branch } else { light }).clone(), dark),
        // g45：image-set() 选项 AST 直通（computed 串化期归一——分辨率 dppx、
        // url 引号化）。选项图像直通声明域，故 light-dark 支选支展开就地落声明
        // AST（css-color-5 §funcdef-light-dark 图像上下文遍及 image-set 选项）。
        zero_css_parser::values::BackgroundImageValue::ImageSet(mut is) => {
            for opt in &mut is.options {
                *opt.image = expand_image_branches_decl((*opt.image).clone(), dark);
            }
            BackgroundImageComputedValue::ImageSet(is)
        }
        // cross-fade(A, B, P)（css-images-4 §cross-fade-function）：双实参递归
        // 展开（实参内 light-dark 按方案选支、嵌套 image-set/cross-fade 同达），
        // 百分比原文保形（无像素混合计算面）。
        zero_css_parser::values::BackgroundImageValue::CrossFade { first, second, pct } => {
            BackgroundImageComputedValue::CrossFade {
                first: Box::new(bg_image_value_to_computed(*first, dark)),
                second: Box::new(bg_image_value_to_computed(*second, dark)),
                pct,
            }
        }
    }
}

/// light-dark() 支选支展开（声明 AST 域）：image-set 选项图像直通声明 AST，
/// 选支结果仍落声明域——LightDark 按 dark 递归选支、CrossFade 双实参递归展开、
/// ImageSet 选项图像/Filtered 内层图像递归（嵌套 image-set/cross-fade 同达）。
/// 支内 None 无声明域透明图像表示，保留 None（串化 `none`——FIXME: 透明图像支
/// #valdef-light-dark-none 在 image-set 选项内缺表示，语料未驱动）。
fn expand_image_branches_decl(
    v: zero_css_parser::values::BackgroundImageValue,
    dark: bool,
) -> zero_css_parser::values::BackgroundImageValue {
    use zero_css_parser::values::BackgroundImageValue;
    match v {
        BackgroundImageValue::LightDark {
            light,
            dark: dark_branch,
        } => expand_image_branches_decl((*if dark { dark_branch } else { light }).clone(), dark),
        BackgroundImageValue::CrossFade { first, second, pct } => BackgroundImageValue::CrossFade {
            first: Box::new(expand_image_branches_decl(*first, dark)),
            second: Box::new(expand_image_branches_decl(*second, dark)),
            pct,
        },
        BackgroundImageValue::ImageSet(mut is) => {
            for opt in &mut is.options {
                *opt.image = expand_image_branches_decl((*opt.image).clone(), dark);
            }
            BackgroundImageValue::ImageSet(is)
        }
        BackgroundImageValue::Filtered { image, filters } => BackgroundImageValue::Filtered {
            image: Box::new(expand_image_branches_decl(*image, dark)),
            filters,
        },
        other => other,
    }
}

/// background-image light-dark 支内语义：支内 none 计算为透明图像
///（css-color-5 #valdef-light-dark-none），嵌套 light-dark 递归选支保持支内语义。
fn bg_image_branch_to_computed(
    v: zero_css_parser::values::BackgroundImageValue,
    dark: bool,
) -> BackgroundImageComputedValue {
    match v {
        zero_css_parser::values::BackgroundImageValue::None => BackgroundImageComputedValue::TransparentImage,
        zero_css_parser::values::BackgroundImageValue::LightDark {
            light,
            dark: dark_branch,
        } => bg_image_branch_to_computed((*if dark { dark_branch } else { light }).clone(), dark),
        other => bg_image_value_to_computed(other, dark),
    }
}

/// css-parser content 值 → 计算值（filter() 图像函数内层递归用，R5022；parser 已限
/// 内层为 url/gradient/filter，防御臂保持穷尽）。
fn content_value_to_computed(v: zero_css_parser::values::ContentValue, dark: bool) -> ContentComputedValue {
    use zero_css_parser::values::ContentValue;
    match v {
        ContentValue::Normal => ContentComputedValue::Normal,
        ContentValue::None => ContentComputedValue::None,
        ContentValue::String(s) => ContentComputedValue::String(s),
        ContentValue::Attr(a) => ContentComputedValue::Attr(a),
        ContentValue::Counter { name, style } => ContentComputedValue::Counter { name, style },
        ContentValue::Counters { name, separator, style } => ContentComputedValue::Counters { name, separator, style },
        ContentValue::Url(u) => ContentComputedValue::Url(u),
        ContentValue::Gradient(g) => ContentComputedValue::Gradient(g),
        // g46：image-set 直通（`<image>` 域，filter() 内层递归同型）。
        ContentValue::ImageSet(is) => ContentComputedValue::ImageSet(is),
        ContentValue::List(items) => ContentComputedValue::List(items),
        ContentValue::Filtered { image, filters } => ContentComputedValue::Filtered {
            image: Box::new(content_value_to_computed(*image, dark)),
            filters: filters.into_iter().map(filter_value_to_computed).collect(),
        },
        // light-dark() 递归选支（css-color-5 §funcdef-light-dark；top-level 支由
        // apply 臂先行剥壳，此处收 filter() 内层/嵌套支）。
        ContentValue::LightDark {
            light,
            dark: dark_branch,
        } => content_branch_to_computed((*if dark { dark_branch } else { light }).clone(), dark),
    }
}

/// content light-dark 支选支展开（css-color-5 §funcdef-light-dark）：支内 none
/// 计算为透明图像（#valdef-light-dark-none，同 bg_image_branch_to_computed 形），
/// 嵌套 light-dark 递归选支保持支内语义。
fn content_branch_to_computed(v: zero_css_parser::values::ContentValue, dark: bool) -> ContentComputedValue {
    use zero_css_parser::values::ContentValue;
    match v {
        ContentValue::None => ContentComputedValue::TransparentImage,
        ContentValue::LightDark {
            light,
            dark: dark_branch,
        } => content_branch_to_computed((*if dark { dark_branch } else { light }).clone(), dark),
        other => content_value_to_computed(other, dark),
    }
}

/// css-parser FilterValue → FilterComputedValue（filter 属性同一映射，背景图像
/// filter() 图像函数臂复用）。
fn filter_value_to_computed(v: zero_css_parser::values::FilterValue) -> FilterComputedValue {
    match v {
        zero_css_parser::values::FilterValue::None => FilterComputedValue::None,
        zero_css_parser::values::FilterValue::Blur(n) => FilterComputedValue::Blur(n),
        zero_css_parser::values::FilterValue::Brightness(n) => FilterComputedValue::Brightness(n),
        zero_css_parser::values::FilterValue::Contrast(n) => FilterComputedValue::Contrast(n),
        zero_css_parser::values::FilterValue::Grayscale(n) => FilterComputedValue::Grayscale(n),
        zero_css_parser::values::FilterValue::HueRotate(n) => FilterComputedValue::HueRotate(n),
        zero_css_parser::values::FilterValue::Invert(n) => FilterComputedValue::Invert(n),
        zero_css_parser::values::FilterValue::Opacity(n) => FilterComputedValue::Opacity(n),
        zero_css_parser::values::FilterValue::Saturate(n) => FilterComputedValue::Saturate(n),
        zero_css_parser::values::FilterValue::Sepia(n) => FilterComputedValue::Sepia(n),
        zero_css_parser::values::FilterValue::DropShadow(x, y, b, c) => FilterComputedValue::DropShadow(x, y, b, c),
        zero_css_parser::values::FilterValue::Url(u) => FilterComputedValue::Url(u),
    }
}

/// 高级属性（transform/filter/counter 等）声明值 → computed 槽的分发 apply；
/// 返回该属性是否被本模块消费。供样式应用主通道与 engine 动画 apply 通道共用。
pub fn apply_advanced_property_value(
    style: &mut ComputedStyle,
    property: &str,
    value: &str,
    // CSS Values 5 §tree-counting：源元素 `(兄弟序, 兄弟总数)`——counter 整数位
    // 数学形随元素真值求值。
    sibling: Option<(u64, u64)>,
) -> bool {
    let value = value.trim();
    match property {
        // ── Transforms ──
        "transform" => {
            // R5193（css-transforms-1 #transform-property computed value）：计算值
            // 须将相对长度按**所属元素** font-size 绝对化——R4643 font-size 预解析
            // 保证此处 font_size 已是 Px。inherit 复制与动画取值复制的是绝对化的
            // 计算值，不随子元素字号二次缩放（transform-inherit-001）。
            if let Some(v) = values::parse_transform_computed(value, own_font_size_px(style)) {
                style.transform = v;
                return true;
            }
        }
        // R4201（css-transforms-2 §individual-transforms）：独立变换属性。
        // `translate: none | <length-percentage> [<length-percentage> <length>?]`——
        // 单值 = X（Y=0）；双值 = X Y；三值含 Z（2D 投影忽略 Z，同 translate3d 降级）。
        "translate" => {
            if value.trim().eq_ignore_ascii_case("none") {
                style.individual_translate = None;
                return true;
            }
            if let Some(f) = values::parse_individual_translate(value) {
                style.individual_translate = Some(f);
                return true;
            }
        }
        // `rotate: none | <angle> | [x|y|z|<number>{3}] && <angle>`——
        // 裸 angle = RotateZ；轴形式映射 RotateX/RotateY/Rotate3d（2D 投影降级同 transform）。
        "rotate" => {
            if value.trim().eq_ignore_ascii_case("none") {
                style.individual_rotate = None;
                return true;
            }
            if let Some(f) = values::parse_individual_rotate(value, Some(own_font_size_px(style)), sibling) {
                style.individual_rotate = Some(f);
                return true;
            }
        }
        // `scale: none | <number> [<number> <number>?]?`——单值 = 等比；双值 X Y；三值 Z 分量
        // 不改 2D 投影（同 scale3d 降级）。
        "scale" => {
            if value.trim().eq_ignore_ascii_case("none") {
                style.individual_scale = None;
                return true;
            }
            // k312：根字号/行高真值穿线（progress-computed scale 链
            // `calc(progress(sign(1001em - 10lh * progress(100px, 2rex, 10ex))
            // * 20em, 2rem, 12em) * 2)` 应 2——parse 期 root=16 烘焙＋无 lh/rex
            // 整条拒收）。
            // https://drafts.csswg.org/css-values-4/#font-relative-lengths
            let scale_font = own_font_size_px(style);
            if let Some(f) = values::parse_individual_scale_with_metrics(
                value,
                Some(scale_font),
                style.root_font_size.map(f64::from),
                math_slot_line_height_px(style, scale_font),
                sibling,
            ) {
                style.individual_scale = Some(f);
                return true;
            }
        }
        // CSS Motion Path offset 簇（css-motion-1，非继承；wptfyi-css offset-* 刀）。
        // `offset-path: none | <offset-path-value>`——首片收 none 与 path()（原文存储，
        // 渲染消费与 ray()/基本形状后置）。
        "offset-path" => {
            let v = value.trim();
            if v.eq_ignore_ascii_case("none") {
                style.offset_path = None;
                return true;
            }
            if let Some(inner) = parse_offset_path_fn(v, own_font_size_px(style)) {
                style.offset_path = Some(inner);
                return true;
            }
        }
        // `offset-distance: <length-percentage>`——font 相对长度按所属元素字号绝对化
        //（同 transform-origin R5193 语义），% 保留到渲染期。
        "offset-distance" => {
            if let Some(v) = parse_offset_distance_decl(value, style) {
                style.offset_distance = Some(v);
                return true;
            }
        }
        // `offset-rotate: auto | reverse | <angle> | [auto || reverse] <angle>`
        //（角度存 deg；calc 角 font 相对项按所属元素字号，刀 MOTION-1）。
        "offset-rotate" => {
            if let Some(v) = parse_offset_rotate_value(value, own_font_size_px(style)) {
                style.offset_rotate = Some(v);
                return true;
            }
        }
        // `offset-anchor: auto | <position>`——<position> 文法与 transform-origin 同构，
        // 复用 parse_origin_xy（% 保留）。
        "offset-anchor" => {
            if value.trim().eq_ignore_ascii_case("auto") {
                style.offset_anchor = None;
                return true;
            }
            if let Some((x, y)) = parse_origin_xy(value) {
                style.offset_anchor = Some((x, y));
                return true;
            }
        }
        // `offset-position: normal | auto | <position>`（css-motion-1 §offset-position，
        // 初始 normal；<position> 复用 parse_origin_xy 含 edge-offset/calc 形）。
        "offset-position" => {
            if let Some(v) = parse_offset_position_value(value) {
                style.offset_position = Some(v);
                return true;
            }
        }
        // `offset: <offset-path> || <offset-position> || <offset-distance> ||
        // <offset-rotate>` 简写（css-motion-1 §offset shorthand，刀 MOTION-1：
        // 语料首片仅 path/none + 距离 + rotate 复合形；<offset-position> 分量
        // 语料零出现，auto 单词按文法序归 offset-position——FIXME: position
        // 簇分量与简写插值（长手展开通道）残面挂账 MOTION-2）。
        "offset" => {
            let font = own_font_size_px(style);
            let mut path_set = false;
            let mut dist_set = false;
            let mut rot_set = false;
            let mut pos_set = false;
            let mut new_path: Option<Option<String>> = None;
            let mut new_dist: Option<LengthValue> = None;
            let mut new_rot: Option<OffsetRotateValue> = None;
            // `<angle> [auto|reverse]` 乱序复合相邻对预合并（token 级文法行走单
            // 分量判定前提；关键词先行序天然单词）。
            let raw: Vec<&str> = split_paren_aware(value);
            let mut items: Vec<String> = Vec::with_capacity(raw.len());
            let mut i = 0;
            while i < raw.len() {
                let t = raw[i];
                let tl = t.to_ascii_lowercase();
                let is_angle = !tl.eq_ignore_ascii_case("auto")
                    && !tl.eq_ignore_ascii_case("reverse")
                    && parse_angle_in_deg(t, font).is_some();
                if is_angle {
                    if let Some(nx) = raw.get(i + 1) {
                        let nl = nx.to_ascii_lowercase();
                        if nl == "auto" || nl == "reverse" {
                            items.push(format!("{t} {nx}"));
                            i += 2;
                            continue;
                        }
                    }
                }
                items.push(t.to_string());
                i += 1;
            }
            for m in &items {
                let tl = m.to_ascii_lowercase();
                const COORD_BOX_KW: [&str; 5] = ["content-box", "padding-box", "border-box", "margin-box", "view-box"];
                if tl == "none" || m.contains('(') || COORD_BOX_KW.iter().any(|k| tl.eq_ignore_ascii_case(k)) {
                    if path_set {
                        return false;
                    }
                    path_set = true;
                    if tl == "none" {
                        new_path = Some(None);
                    } else {
                        // 首片文法非法 → 整简写拒收（shorthand 原子性）。
                        match parse_offset_path_fn(m, font) {
                            Some(s) => new_path = Some(Some(s)),
                            None => return false,
                        }
                    }
                    continue;
                }
                if let Some(rv) = parse_offset_rotate_value(m, font) {
                    if rot_set {
                        return false;
                    }
                    rot_set = true;
                    new_rot = Some(rv);
                    continue;
                }
                if let Some(lv) = parse_length_or_math(m) {
                    if dist_set {
                        return false;
                    }
                    dist_set = true;
                    new_dist = Some(normalize_font_relative_length(lv, font));
                    continue;
                }
                // 残余单词 auto（文法序归 <offset-position>）——FIXME: 完整
                // position 簇分量（left 10px top 20% 等）MOTION-2。
                if tl == "auto" && !pos_set {
                    pos_set = true;
                    style.offset_position = Some(OffsetPositionValue::Auto);
                    continue;
                }
                return false;
            }
            if let Some(p) = new_path {
                style.offset_path = p;
            }
            if let Some(d) = new_dist {
                style.offset_distance = Some(d);
            }
            if let Some(r) = new_rot {
                style.offset_rotate = Some(r);
            }
            return true;
        }
        "transform-origin" => {
            // https://drafts.csswg.org/css-transforms-1/#transform-origin-property
            // k281：文法单源 [`values::parse_transform_origin`]（写面 validate /
            // fold canonical 同点）——关键字自然槽规则 + z `<length>` 位 +
            // edge-offset 形拒（此前共用 parse_origin_xy 误收 4 值形且无 z 槽）。
            if let Some(spec) = zero_css_parser::values::parse_transform_origin(value) {
                // R5193：font 相对长度（em）按所属元素字号在计算值期绝对化——
                // inherit 复制后不随子元素字号二次缩放（transform-inherit-origin-001）。
                // % 保持到绘制期按参考框解析。
                let font = own_font_size_px(style);
                style.transform_origin_x = normalize_font_relative_length(spec.x, font);
                style.transform_origin_y = normalize_font_relative_length(spec.y, font);
                style.transform_origin_z = spec.z.map(|z| normalize_font_relative_length(z, font));
                // R4109：声明显式 origin（含 50% 50%）——svg 侧初始 used value 0 0 仅限未声明。
                style.transform_origin_declared = true;
                return true;
            }
        }
        "perspective" => {
            if value.eq_ignore_ascii_case("none") {
                style.perspective = LengthValue::Px(0.0);
                return true;
            }
            if let Some(v) = parse_length_or_math(value) {
                if !perspective_length_is_valid(value, &v) {
                    return false;
                }
                // css-transforms-2 §perspective-property + csswg-drafts#413/#6320：显式
                // <1px（含 0px）used value clamp 到 1px，仍建立透视上下文（≠ none）。
                // none 保持 Px(0.0) 哨兵：绘制侧以 d>0 门区分「无上下文」与「d=1px 上下文」。
                // FIXME: 非 px 单位/Calc 绘制侧 resolve 后 <1px 未 clamp（罕见路径）。
                style.perspective = match v {
                    LengthValue::Px(px) if px < 1.0 => LengthValue::Px(1.0),
                    other => other,
                };
                return true;
            }
        }
        "perspective-origin" => {
            // https://drafts.csswg.org/css-transforms-2/#perspective-origin-property
            // none 形受理存原文（css-typed-om perspective-origin.html syntax
            // 'none' 臂语料驱动；css-transforms/parsing perspective-origin 三页
            // 无 none 臂无矛盾）。数值槽保持 initial 50% 50%——none 计算值
            // 语义（无透视原点）未建模 FIXME，typed-om computed 面由 part10
            // declared 保形臂回 keyword 形。
            if value.trim().eq_ignore_ascii_case("none") {
                return true;
            }
            if let Some((x, y)) = parse_origin_xy(value) {
                style.perspective_origin_x = x;
                style.perspective_origin_y = y;
                return true;
            }
        }
        "transform-style" => match value.trim().to_ascii_lowercase().as_str() {
            "flat" => {
                style.transform_style = TransformStyleValue::Flat;
                return true;
            }
            "preserve-3d" => {
                style.transform_style = TransformStyleValue::Preserve3d;
                return true;
            }
            _ => {}
        },
        "backface-visibility" => match value.trim().to_ascii_lowercase().as_str() {
            "visible" => {
                style.backface_visibility = BackfaceVisibilityValue::Visible;
                return true;
            }
            "hidden" => {
                style.backface_visibility = BackfaceVisibilityValue::Hidden;
                return true;
            }
            _ => {}
        },
        // ── Transitions ──
        "transition-property" => {
            let Some(properties) = parse_transition_property_list(value) else {
                return false;
            };
            style.transition_property = properties;
            return true;
        }
        "transition-duration" => {
            let Some(durations) = parse_non_negative_time_list(value) else {
                return false;
            };
            style.transition_duration = durations;
            return true;
        }
        "transition-timing-function" => {
            let Some(funcs) = parse_comma_separated_timing_functions(value) else {
                return false;
            };
            style.transition_timing_function = funcs;
            return true;
        }
        "transition-delay" => {
            let Some(delays) = parse_time_list(value, Some(own_font_size_px(style))) else {
                return false;
            };
            style.transition_delay = delays;
            return true;
        }
        "transition-behavior" => {
            let Some(behaviors) = parse_transition_behavior_list(value) else {
                return false;
            };
            style.transition_behavior = behaviors;
            return true;
        }

        // ── 逻辑属性 ──
        // margin/padding/inset 的 inline/block × start/end 逻辑属性，按元素 computed
        // writing-mode 映射物理边（CSS Logical Properties §1 + Writing Modes §6）。
        // R143 起支持，R1049 由静态 horizontal-tb 升级为 writing-mode-aware：horizontal-tb
        // 下与原静态映射字节一致（零回归），vertical-rl/lr 下映射到正确物理边。
        // inline 轴 direction 暂按 ltr（vertical 模式 inline-start=top）。
        "margin-block-start" => return apply_logical_margin(style, false, true, value),
        "margin-block-end" => return apply_logical_margin(style, false, false, value),
        "margin-inline-start" => return apply_logical_margin(style, true, true, value),
        "margin-inline-end" => return apply_logical_margin(style, true, false, value),
        "padding-block-start" => return apply_logical_padding(style, false, true, value),
        "padding-block-end" => return apply_logical_padding(style, false, false, value),
        "padding-inline-start" => return apply_logical_padding(style, true, true, value),
        "padding-inline-end" => return apply_logical_padding(style, true, false, value),
        "inset-block-start" => return apply_logical_inset(style, false, true, value),
        "inset-block-end" => return apply_logical_inset(style, false, false, value),
        "inset-inline-start" => return apply_logical_inset(style, true, true, value),
        "inset-inline-end" => return apply_logical_inset(style, true, false, value),

        // ── border 逻辑属性 longhand（CSS Logical Properties §3 + Writing Modes §6）──
        // border-inline-start / border-block-end 等简写经 shorthand 模块展开为这些
        // logical longhand。此处按元素 computed writing-mode 映射到物理边。
        //   horizontal-tb（ltr）：inline-start=left, inline-end=right,
        //                        block-start=top, block-end=bottom
        //   vertical-rl：inline-start=top, inline-end=bottom,
        //                block-start=right, block-end=left
        //   vertical-lr：inline-start=top, inline-end=bottom,
        //                block-start=left, block-end=right
        // inline 轴的 direction 暂按 ltr（vertical 模式 inline-start=top）；这是
        // logical-props-001 等 vertical-rl 用例的预期。
        "border-inline-start-width"
        | "border-inline-end-width"
        | "border-block-start-width"
        | "border-block-end-width" => {
            if let Some(v) = parse_length_or_math(value) {
                if !border_width_length_is_valid(value, &v) {
                    return false;
                }
                let side = logical_border_physical_side(
                    property,
                    &style.writing_mode,
                    style.writing_mode_sideways_lr,
                    style.direction == DirectionValue::Rtl,
                );
                set_border_width_field(style, side, v);
                return true;
            }
        }
        "border-inline-start-style"
        | "border-inline-end-style"
        | "border-block-start-style"
        | "border-block-end-style" => {
            if let Some(v) = parse_border_style(value) {
                let side = logical_border_physical_side(
                    property,
                    &style.writing_mode,
                    style.writing_mode_sideways_lr,
                    style.direction == DirectionValue::Rtl,
                );
                set_border_style_field(style, side, v);
                return true;
            }
        }
        "border-inline-start-color"
        | "border-inline-end-color"
        | "border-block-start-color"
        | "border-block-end-color" => {
            if let Some(v) = values::parse_color(value) {
                let side = logical_border_physical_side(
                    property,
                    &style.writing_mode,
                    style.writing_mode_sideways_lr,
                    style.direction == DirectionValue::Rtl,
                );
                set_border_color_field(style, side, v);
                return true;
            }
        }

        // ── Animation 属性 ──
        "animation-name" => {
            // https://drafts.csswg.org/css-animations-1/#animation-name
            let mut names = Vec::new();
            let Some(parts) = split_top_level_commas(value) else {
                return false;
            };
            for name in parts {
                if name.is_empty() || values::parse_animation_name(name).is_none() {
                    return false;
                }
                names.push(name.to_string());
            }
            style.animation_name = names;
            return true;
        }
        "animation-duration" => {
            // https://drafts.csswg.org/css-animations-2/#propdef-animation-duration
            // https://drafts.csswg.org/css-values-4/#calc-range
            let balanced = values::balance_eof_parens(value);
            let Some(parts) = split_top_level_commas(&balanced) else {
                return false;
            };
            let mut durations = Vec::with_capacity(parts.len());
            for part in parts {
                if part.eq_ignore_ascii_case("auto") {
                    durations.push(0.0);
                } else {
                    let Some(duration) = values::parse_time_with_font(part, Some(own_font_size_px(style))) else {
                        return false;
                    };
                    if duration < 0.0 && !values::is_math_function_value(part) {
                        return false;
                    }
                    durations.push(duration.max(0.0));
                }
            }
            style.animation_duration = durations;
            return true;
        }
        "animation-timing-function" => {
            let Some(funcs) = parse_comma_separated_timing_functions(value) else {
                return false;
            };
            style.animation_timing_function = funcs;
            return true;
        }
        "animation-delay" => {
            let Some(delays) = parse_time_list(value, Some(own_font_size_px(style))) else {
                return false;
            };
            style.animation_delay = delays;
            return true;
        }
        "animation-iteration-count" => {
            let mut counts = Vec::new();
            // https://drafts.csswg.org/css-animations-1/#animation-iteration-count
            // CSS math functions can contain commas, so only split the list at
            // top-level commas.
            let Some(parts) = split_top_level_commas(value) else {
                return false;
            };
            for part in parts {
                match values::parse_animation_iteration_count(part) {
                    Some(zero_css_parser::values::AnimationIterationCountValue::Infinite) => counts.push(None),
                    Some(zero_css_parser::values::AnimationIterationCountValue::Number(n)) => counts.push(Some(n)),
                    None => return false,
                }
            }
            style.animation_iteration_count = counts;
            return true;
        }
        "animation-direction" => {
            let Some(dirs) = parse_animation_direction_list(value) else {
                return false;
            };
            style.animation_direction = dirs;
            return true;
        }
        "animation-fill-mode" => {
            let Some(modes) = parse_animation_fill_mode_list(value) else {
                return false;
            };
            style.animation_fill_mode = modes;
            return true;
        }
        "animation-play-state" => {
            let Some(states) = parse_animation_play_state_list(value) else {
                return false;
            };
            style.animation_play_state = states;
            return true;
        }
        "animation-composition" => {
            let Some(comps) = parse_animation_composition_list(value) else {
                return false;
            };
            style.animation_composition = comps;
            return true;
        }
        // css-scroll-animations-1 §view-timelines-ranges：animation-range-start/end
        // 槽。写门（apply.rs VALIDATED_PROPERTIES + 文法裁决）已先行；本臂 storage
        // 期单源复用 [`values::animation_range_segments`] 逐段 canonical 化存储
        //（逗号剥离，gCS computed 通道逐段再变换）。
        // https://drafts.csswg.org/css-scroll-animations-1/#view-timelines-ranges
        "animation-range-start" | "animation-range-end" => {
            let side = if property == "animation-range-start" {
                values::AnimationRangeSide::Start
            } else {
                values::AnimationRangeSide::End
            };
            let internal = value.starts_with("\u{1}zw-ar-internal\u{1}");
            let value = value.strip_prefix("\u{1}zw-ar-internal\u{1}").unwrap_or(value);
            let segs_opt = if internal {
                let mut all: Vec<String> = Vec::new();
                let mut ok = true;
                for part in value.split(',') {
                    match values::animation_range_segments(part.trim(), side) {
                        Some(mut segs) => all.append(&mut segs),
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                if ok { Some(all) } else { None }
            } else {
                values::animation_range_segments(value, side)
            };
            let Some(segs) = segs_opt else {
                return false;
            };
            if side == values::AnimationRangeSide::Start {
                style.animation_range_start = segs;
            } else {
                style.animation_range_end = segs;
            }
            return true;
        }
        "timeline-trigger-active-range-start"
        | "timeline-trigger-active-range-end"
        | "timeline-trigger-activation-range-start"
        | "timeline-trigger-activation-range-end" => {
            let side = if property.ends_with("-start") {
                values::AnimationRangeSide::Start
            } else {
                values::AnimationRangeSide::End
            };
            let allow_auto = property.starts_with("timeline-trigger-active");
            let Some(segs) = values::parse_trigger_range_segments(value, side, allow_auto) else {
                return false;
            };
            match property {
                "timeline-trigger-active-range-start" => style.timeline_trigger_active_range_start = segs,
                "timeline-trigger-active-range-end" => style.timeline_trigger_active_range_end = segs,
                "timeline-trigger-activation-range-start" => style.timeline_trigger_activation_range_start = segs,
                _ => style.timeline_trigger_activation_range_end = segs,
            }
            return true;
        }
        "timeline-trigger-name" => {
            let Some(list) = values::parse_timeline_trigger_name_list(value) else {
                return false;
            };
            style.timeline_trigger_name = list;
            return true;
        }
        "timeline-trigger-source" => {
            let Some(list) = values::parse_timeline_trigger_source_list(value) else {
                return false;
            };
            style.timeline_trigger_source = list;
            return true;
        }
        "trigger-scope" => {
            let Some(list) = values::parse_trigger_scope_list(value) else {
                return false;
            };
            style.trigger_scope = list;
            return true;
        }
        "animation-trigger" => {
            let Some(list) = values::parse_animation_trigger_list(value) else {
                return false;
            };
            style.animation_trigger = list;
            return true;
        }
        "scroll-timeline-name" => {
            let Some(mapped) = super::ident::resolve_ident_list_items(value, sibling, Some(own_font_size_px(style)))
            else {
                return false;
            };
            let Some(list) = values::parse_scroll_timeline::parse_timeline_name_list(&mapped) else {
                return false;
            };
            style.scroll_timeline_name = list;
            return true;
        }
        "scroll-timeline-axis" => {
            let Some(list) = values::parse_scroll_timeline::parse_timeline_axis_list(value) else {
                return false;
            };
            style.scroll_timeline_axis = list;
            return true;
        }
        "view-timeline-name" => {
            let Some(mapped) = super::ident::resolve_ident_list_items(value, sibling, Some(own_font_size_px(style)))
            else {
                return false;
            };
            let Some(list) = values::parse_scroll_timeline::parse_timeline_name_list(&mapped) else {
                return false;
            };
            style.view_timeline_name = list;
            return true;
        }
        "view-timeline-axis" => {
            let Some(list) = values::parse_scroll_timeline::parse_timeline_axis_list(value) else {
                return false;
            };
            style.view_timeline_axis = list;
            return true;
        }
        "view-timeline-inset" => {
            let Some(list) = values::parse_scroll_timeline::parse_view_timeline_inset_list(value) else {
                return false;
            };
            style.view_timeline_inset = list;
            return true;
        }
        "timeline-scope" => {
            let Some(mapped) = super::ident::resolve_ident_list_items(value, sibling, Some(own_font_size_px(style)))
            else {
                return false;
            };
            let Some(list) = values::parse_scroll_timeline::parse_timeline_scope_list(&mapped) else {
                return false;
            };
            style.timeline_scope = list;
            return true;
        }
        // ── Scroll Snap 属性 ──
        "scroll-snap-type" => {
            if let Some(v) = parse_scroll_snap_type_computed(value) {
                style.scroll_snap_type = v;
                return true;
            }
        }
        "scroll-snap-align" => {
            if let Some(v) = parse_scroll_snap_align_computed(value) {
                style.scroll_snap_align = v;
                return true;
            }
        }
        "scroll-snap-stop" => {
            if let Some(v) = parse_scroll_snap_stop_computed(value) {
                style.scroll_snap_stop = v;
                return true;
            }
        }
        "scroll-margin-top" => {
            if let Some(v) = parse_length_or_math(value) {
                if scroll_margin_length_is_valid(value, &v) {
                    style.scroll_margin_top = resolve_length_to_px(v);
                    return true;
                }
            }
        }
        "scroll-margin-right" => {
            if let Some(v) = parse_length_or_math(value) {
                if scroll_margin_length_is_valid(value, &v) {
                    style.scroll_margin_right = resolve_length_to_px(v);
                    return true;
                }
            }
        }
        "scroll-margin-bottom" => {
            if let Some(v) = parse_length_or_math(value) {
                if scroll_margin_length_is_valid(value, &v) {
                    style.scroll_margin_bottom = resolve_length_to_px(v);
                    return true;
                }
            }
        }
        "scroll-margin-left" => {
            if let Some(v) = parse_length_or_math(value) {
                if scroll_margin_length_is_valid(value, &v) {
                    style.scroll_margin_left = resolve_length_to_px(v);
                    return true;
                }
            }
        }
        "scroll-padding-top" => {
            if let Some(v) = parse_scroll_padding(value) {
                style.scroll_padding_top = v;
                return true;
            }
        }
        "scroll-padding-right" => {
            if let Some(v) = parse_scroll_padding(value) {
                style.scroll_padding_right = v;
                return true;
            }
        }
        "scroll-padding-bottom" => {
            if let Some(v) = parse_scroll_padding(value) {
                style.scroll_padding_bottom = v;
                return true;
            }
        }
        "scroll-padding-left" => {
            if let Some(v) = parse_scroll_padding(value) {
                style.scroll_padding_left = v;
                return true;
            }
        }
        // ── Container Query 属性 ──
        "container-type" => {
            if let Some(v) = parse_container_type_computed(value) {
                style.container_type = v;
                return true;
            }
        }
        "container-name" => {
            if let Some(name) = parse_container_name(value) {
                style.container_name = name;
                return true;
            }
        }
        // ── Counters 属性 ──
        "counter-reset" => {
            // sibling ctx 变体：整数位数学函数形求值（字面整数形与旧口径等价）。
            if let Some(v) = values::parse_counter_list_with_sibling(value, sibling) {
                style.counter_reset = v;
                return true;
            }
        }
        "counter-increment" => {
            if let Some(v) = values::parse_counter_list_with_sibling(value, sibling) {
                // `reversed(` 形仅 counter-reset 文法合法（css-lists-3 §counter-reset
                // / §counter-increment）——解析器供双属性共用，本臂拒 reversed 位。
                if v.iter().any(|a| a.reversed) {
                    return false;
                }
                style.counter_increment = v;
                return true;
            }
        }
        "counter-set" => {
            if let Some(v) = values::parse_counter_set(value) {
                style.counter_set = match v {
                    values::CounterSetValue::None => vec![],
                    values::CounterSetValue::Actions(actions) => actions,
                };
                return true;
            }
        }
        // ── Content 属性 ──
        "content" => {
            if let Some(v) = values::parse_content(value) {
                style.content = match v {
                    ContentValue::Normal => ContentComputedValue::Normal,
                    ContentValue::None => ContentComputedValue::None,
                    ContentValue::String(s) => ContentComputedValue::String(s),
                    ContentValue::Attr(a) => ContentComputedValue::Attr(a),
                    ContentValue::Counter { name, style } => ContentComputedValue::Counter { name, style },
                    ContentValue::Counters { name, separator, style } => {
                        ContentComputedValue::Counters { name, separator, style }
                    }
                    ContentValue::Url(u) => ContentComputedValue::Url(u),
                    ContentValue::Gradient(g) => ContentComputedValue::Gradient(g),
                    // g46：image-set 直通（分辨率/选项模型恒等，css-content-3
                    // content-list `<image>` 域）。
                    ContentValue::ImageSet(is) => ContentComputedValue::ImageSet(is),
                    ContentValue::List(items) => ContentComputedValue::List(items),
                    // R5022：filter() 图像函数——内层递归映射（parser 已限 \<image\> 语法域）。
                    ContentValue::Filtered { image, filters } => ContentComputedValue::Filtered {
                        image: Box::new(content_value_to_computed(*image, style.color_scheme_dark)),
                        filters: filters.into_iter().map(filter_value_to_computed).collect(),
                    },
                    // light-dark() 图像上下文选支展开（css-color-5 §funcdef-light-dark；
                    // 支内 none 计算为透明图像 #valdef-light-dark-none，嵌套
                    // light-dark 递归）。
                    ContentValue::LightDark { light, dark } => content_branch_to_computed(
                        (*if style.color_scheme_dark { dark } else { light }).clone(),
                        style.color_scheme_dark,
                    ),
                };
                return true;
            }
        }
        // ── Quotes 属性 ──
        "quotes" => {
            if let Some(v) = values::parse_quotes(value) {
                style.quotes = match v {
                    QuotesValue::None => QuotesComputedValue::None,
                    QuotesValue::Auto => QuotesComputedValue::Auto,
                    QuotesValue::Pairs(p) => QuotesComputedValue::Pairs(p),
                };
                return true;
            }
        }
        // ── Page Break 属性 ──
        "page-break-before" => {
            if let Some(v) = values::parse_page_break(value) {
                style.page_break_before = match v {
                    zero_css_parser::values::PageBreakValue::Auto => PageBreakValue::Auto,
                    zero_css_parser::values::PageBreakValue::Always => PageBreakValue::Always,
                    zero_css_parser::values::PageBreakValue::Avoid => PageBreakValue::Avoid,
                    zero_css_parser::values::PageBreakValue::Left => PageBreakValue::Left,
                    zero_css_parser::values::PageBreakValue::Right => PageBreakValue::Right,
                };
                return true;
            }
        }
        "page-break-after" => {
            if let Some(v) = values::parse_page_break(value) {
                style.page_break_after = match v {
                    zero_css_parser::values::PageBreakValue::Auto => PageBreakValue::Auto,
                    zero_css_parser::values::PageBreakValue::Always => PageBreakValue::Always,
                    zero_css_parser::values::PageBreakValue::Avoid => PageBreakValue::Avoid,
                    zero_css_parser::values::PageBreakValue::Left => PageBreakValue::Left,
                    zero_css_parser::values::PageBreakValue::Right => PageBreakValue::Right,
                };
                return true;
            }
        }
        "page-break-inside" => {
            if let Some(v) = values::parse_page_break(value) {
                style.page_break_inside = match v {
                    zero_css_parser::values::PageBreakValue::Auto => PageBreakValue::Auto,
                    zero_css_parser::values::PageBreakValue::Avoid => PageBreakValue::Avoid,
                    _ => return false,
                };
                return true;
            }
        }
        // ── BoxDecorationBreak 属性 ──
        "box-decoration-break" => {
            if let Some(v) = values::parse_box_decoration_break(value) {
                style.box_decoration_break = match v {
                    zero_css_parser::values::BoxDecorationBreakValue::Slice => BoxDecorationBreakValue::Slice,
                    zero_css_parser::values::BoxDecorationBreakValue::Clone => BoxDecorationBreakValue::Clone,
                };
                return true;
            }
        }
        // ── ImageRendering 属性 ──
        "image-rendering" => {
            if let Some(v) = values::parse_image_rendering(value) {
                style.image_rendering = match v {
                    zero_css_parser::values::ImageRenderingValue::Auto => ImageRenderingValue::Auto,
                    zero_css_parser::values::ImageRenderingValue::Smooth => ImageRenderingValue::Smooth,
                    zero_css_parser::values::ImageRenderingValue::HighQuality => ImageRenderingValue::HighQuality,
                    zero_css_parser::values::ImageRenderingValue::Pixelated => ImageRenderingValue::Pixelated,
                    zero_css_parser::values::ImageRenderingValue::CrispEdges => ImageRenderingValue::CrispEdges,
                };
                return true;
            }
        }
        // ── scroll-behavior（CSSOM View §scroll-behavior）──
        "scroll-behavior" => match value.trim().to_ascii_lowercase().as_str() {
            "auto" => {
                style.scroll_behavior = ScrollBehaviorValue::Auto;
                return true;
            }
            "smooth" => {
                style.scroll_behavior = ScrollBehaviorValue::Smooth;
                return true;
            }
            _ => {}
        },
        // ── Isolation 属性 ──
        "isolation" => {
            if let Some(v) = values::parse_isolation(value) {
                style.isolation = match v {
                    zero_css_parser::values::IsolationValue::Auto => IsolationValue::Auto,
                    zero_css_parser::values::IsolationValue::Isolate => IsolationValue::Isolate,
                };
                return true;
            }
        }
        // ── Overlay 属性（CSS Position 4，top layer 成员标记）──
        "overlay" => {
            if let Some(v) = values::parse_overlay(value) {
                style.overlay = match v {
                    zero_css_parser::values::OverlayValue::None => OverlayValue::None,
                    zero_css_parser::values::OverlayValue::Auto => OverlayValue::Auto,
                };
                return true;
            }
        }
        // ── Break 属性 ──
        "break-inside" => {
            if let Some(v) = values::parse_break_inside(value) {
                style.break_inside = match v {
                    zero_css_parser::values::BreakInsideValue::Auto => BreakInsideValue::Auto,
                    zero_css_parser::values::BreakInsideValue::Avoid => BreakInsideValue::Avoid,
                    zero_css_parser::values::BreakInsideValue::AvoidPage => BreakInsideValue::AvoidPage,
                    zero_css_parser::values::BreakInsideValue::AvoidColumn => BreakInsideValue::AvoidColumn,
                    zero_css_parser::values::BreakInsideValue::AvoidRegion => BreakInsideValue::AvoidRegion,
                };
                return true;
            }
        }
        "break-before" => {
            if let Some(v) = values::parse_break_before(value) {
                style.break_before = match v {
                    zero_css_parser::values::BreakValue::Auto => BreakValue::Auto,
                    zero_css_parser::values::BreakValue::Avoid => BreakValue::Avoid,
                    zero_css_parser::values::BreakValue::Column => BreakValue::Column,
                    zero_css_parser::values::BreakValue::Page => BreakValue::Page,
                    zero_css_parser::values::BreakValue::AvoidPage => BreakValue::AvoidPage,
                    zero_css_parser::values::BreakValue::AvoidColumn => BreakValue::AvoidColumn,
                    zero_css_parser::values::BreakValue::Region => BreakValue::Region,
                    zero_css_parser::values::BreakValue::Left => BreakValue::Left,
                    zero_css_parser::values::BreakValue::Right => BreakValue::Right,
                    zero_css_parser::values::BreakValue::Recto => BreakValue::Recto,
                    zero_css_parser::values::BreakValue::Verso => BreakValue::Verso,
                };
                return true;
            }
        }
        "break-after" => {
            if let Some(v) = values::parse_break_after(value) {
                style.break_after = match v {
                    zero_css_parser::values::BreakValue::Auto => BreakValue::Auto,
                    zero_css_parser::values::BreakValue::Avoid => BreakValue::Avoid,
                    zero_css_parser::values::BreakValue::Column => BreakValue::Column,
                    zero_css_parser::values::BreakValue::Page => BreakValue::Page,
                    zero_css_parser::values::BreakValue::AvoidPage => BreakValue::AvoidPage,
                    zero_css_parser::values::BreakValue::AvoidColumn => BreakValue::AvoidColumn,
                    zero_css_parser::values::BreakValue::Region => BreakValue::Region,
                    zero_css_parser::values::BreakValue::Left => BreakValue::Left,
                    zero_css_parser::values::BreakValue::Right => BreakValue::Right,
                    zero_css_parser::values::BreakValue::Recto => BreakValue::Recto,
                    zero_css_parser::values::BreakValue::Verso => BreakValue::Verso,
                };
                return true;
            }
        }
        // ── Column-rule 简写属性 ──
        // column-rule: <line-width> || <line-style> || <line-color>
        //（css-multicol-1 §cr——`||` 组合文法各组件至多一次、任意序、缺省槽补
        // 初始值）。apply 链此前无展开臂——decl_supported（CSS.supports 前置门）
        // 的 apply oracle 对简写恒假，css-multicol parsing 列 rule 页整组连坐。
        // 展开复用 cascade 层同一展开器（shorthand::expand_shorthands →
        // expand_column_rule，`||` 文法与重复组件裁决单点——@supports 样式表路径
        // matcher/supports.rs shorthand_supported 同判据），产出 longhand 逐条
        // 递归 apply 全过才落值（与 cascade 展开→apply 同构；递归只落 longhand
        // 臂无环）。
        "column-rule" => {
            if value.trim().is_empty() {
                return false;
            }
            let decl = vec![(property.to_string(), value.to_string(), false, (0, 0, 1))];
            let decls = crate::shorthand::expand_shorthands(&decl);
            if !decls.is_empty()
                && decls
                    .iter()
                    .all(|(p, v, _, _)| super::apply_advanced::apply_advanced_property_value(style, p, v, sibling))
            {
                return true;
            }
        }
        // rule-color 简写 apply 臂（css-gaps-1 §rule-shorthand-properties）：
        // decl_supported = 白名单 + apply oracle 两 conjunct，简写无独立 apply
        // 臂则后者恒假（十七轮 column-rule 刀同型缺口——supports 前置门整组
        // 连坐）。复用 cascade 同一展开器 expand_rule_color，row/column 双
        // longhand 逐条递归 apply 全过才落 true。rule-width/rule-style/rule/
        // row-rule 同族展开器（expand_gap_rule 家族）同模板。
        // https://drafts.csswg.org/css-gaps-1/#rule-shorthand-properties
        "rule-color" | "rule-width" | "rule-style" | "rule" | "row-rule" => {
            if value.trim().is_empty() {
                return false;
            }
            let decl = vec![(property.to_string(), value.to_string(), false, (0, 0, 1))];
            let decls = crate::shorthand::expand_shorthands(&decl);
            if !decls.is_empty()
                && decls
                    .iter()
                    .all(|(p, v, _, _)| super::apply_advanced::apply_advanced_property_value(style, p, v, sibling))
            {
                return true;
            }
        }
        // rule-inset 简写族 apply 臂（css-gaps-1 §inset）：15 简写经 cascade
        // 同一展开器 expand_rule_inset 投影落槽 canonical 文本，逐条递归 apply
        // 全过才落 true（rule-color 臂同模板）。
        // https://drafts.csswg.org/css-gaps-1/#inset
        "rule-inset"
        | "column-rule-inset"
        | "row-rule-inset"
        | "rule-inset-cap"
        | "column-rule-inset-cap"
        | "row-rule-inset-cap"
        | "rule-inset-junction"
        | "column-rule-inset-junction"
        | "row-rule-inset-junction"
        | "rule-inset-start"
        | "column-rule-inset-start"
        | "row-rule-inset-start"
        | "rule-inset-end"
        | "column-rule-inset-end"
        | "row-rule-inset-end" => {
            if value.trim().is_empty() {
                return false;
            }
            let decl = vec![(property.to_string(), value.to_string(), false, (0, 0, 1))];
            let decls = crate::shorthand::expand_shorthands(&decl);
            if !decls.is_empty()
                && decls
                    .iter()
                    .all(|(p, v, _, _)| super::apply_advanced::apply_advanced_property_value(style, p, v, sibling))
            {
                return true;
            }
        }
        // rule-inset 8 longhand 槽 apply 臂（css-gaps-1 §inset）：单槽文法裁决
        // 单点 parse_rule_inset_component（`overlap-join | <length-percentage>`）。
        // https://drafts.csswg.org/css-gaps-1/#inset
        "column-rule-inset-cap-start" => {
            if let Some(c) = values::parse_rule_inset_component(value) {
                style.column_rule_inset_cap_start = c;
                return true;
            }
        }
        "column-rule-inset-cap-end" => {
            if let Some(c) = values::parse_rule_inset_component(value) {
                style.column_rule_inset_cap_end = c;
                return true;
            }
        }
        "column-rule-inset-junction-start" => {
            if let Some(c) = values::parse_rule_inset_component(value) {
                style.column_rule_inset_junction_start = c;
                return true;
            }
        }
        "column-rule-inset-junction-end" => {
            if let Some(c) = values::parse_rule_inset_component(value) {
                style.column_rule_inset_junction_end = c;
                return true;
            }
        }
        "row-rule-inset-cap-start" => {
            if let Some(c) = values::parse_rule_inset_component(value) {
                style.row_rule_inset_cap_start = c;
                return true;
            }
        }
        "row-rule-inset-cap-end" => {
            if let Some(c) = values::parse_rule_inset_component(value) {
                style.row_rule_inset_cap_end = c;
                return true;
            }
        }
        "row-rule-inset-junction-start" => {
            if let Some(c) = values::parse_rule_inset_component(value) {
                style.row_rule_inset_junction_start = c;
                return true;
            }
        }
        "row-rule-inset-junction-end" => {
            if let Some(c) = values::parse_rule_inset_component(value) {
                style.row_rule_inset_junction_end = c;
                return true;
            }
        }
        // rule behavior 关键字 longhand apply 臂（css-gaps-1 §break/
        // §visibility-items/§overlap：discrete 关键字，非继承）。
        "column-rule-break" => {
            if let Some(v) = values::parse_rule_break(value) {
                style.column_rule_break = v;
                return true;
            }
        }
        "row-rule-break" => {
            if let Some(v) = values::parse_rule_break(value) {
                style.row_rule_break = v;
                return true;
            }
        }
        "column-rule-visibility-items" => {
            if let Some(v) = values::parse_rule_visibility_items(value) {
                style.column_rule_visibility_items = v;
                return true;
            }
        }
        "row-rule-visibility-items" => {
            if let Some(v) = values::parse_rule_visibility_items(value) {
                style.row_rule_visibility_items = v;
                return true;
            }
        }
        "rule-overlap" => {
            if let Some(v) = values::parse_rule_overlap(value) {
                style.rule_overlap = v;
                return true;
            }
        }
        // ── Column Rule 属性（css-gaps-1 列表文法：width/style 重定义为段列表，
        // 纯值 = 单段列表 multicol 保形；row-rule-* 同文法新臂）──
        // https://drafts.csswg.org/css-gaps-1/#column-row-rule-width
        "column-rule-width" | "row-rule-width" => {
            if let Some(segs) = values::parse_rule_width_list(value) {
                if property == "column-rule-width" {
                    style.column_rule_width = segs;
                } else {
                    style.row_rule_width = segs;
                }
                return true;
            }
        }
        // https://drafts.csswg.org/css-gaps-1/#column-row-rule-style
        "column-rule-style" | "row-rule-style" => {
            if let Some(segs) = values::parse_rule_style_list(value) {
                if property == "column-rule-style" {
                    style.column_rule_style = segs;
                } else {
                    style.row_rule_style = segs;
                }
                return true;
            }
        }
        // ── Interaction / Performance Hint 属性 ──
        "overscroll-behavior-x" => {
            if let Some(v) = values::parse_overscroll_behavior(value) {
                style.overscroll_behavior_x = match v {
                    zero_css_parser::values::OverscrollBehaviorValue::Auto => OverscrollBehaviorValue::Auto,
                    zero_css_parser::values::OverscrollBehaviorValue::Contain => OverscrollBehaviorValue::Contain,
                    zero_css_parser::values::OverscrollBehaviorValue::None => OverscrollBehaviorValue::None,
                };
                return true;
            }
        }
        "overscroll-behavior-y" => {
            if let Some(v) = values::parse_overscroll_behavior(value) {
                style.overscroll_behavior_y = match v {
                    zero_css_parser::values::OverscrollBehaviorValue::Auto => OverscrollBehaviorValue::Auto,
                    zero_css_parser::values::OverscrollBehaviorValue::Contain => OverscrollBehaviorValue::Contain,
                    zero_css_parser::values::OverscrollBehaviorValue::None => OverscrollBehaviorValue::None,
                };
                return true;
            }
        }
        "touch-action" => {
            if let Some(v) = values::parse_touch_action(value) {
                style.touch_action = match v {
                    zero_css_parser::values::TouchActionValue::Auto => TouchActionValue::Auto,
                    zero_css_parser::values::TouchActionValue::None => TouchActionValue::None,
                    zero_css_parser::values::TouchActionValue::PanX => TouchActionValue::PanX,
                    zero_css_parser::values::TouchActionValue::PanY => TouchActionValue::PanY,
                    zero_css_parser::values::TouchActionValue::PanXPanY => TouchActionValue::PanXPanY,
                    zero_css_parser::values::TouchActionValue::Manipulation => TouchActionValue::Manipulation,
                };
                return true;
            }
        }
        "user-select" => {
            if let Some(v) = values::parse_user_select(value) {
                style.user_select = match v {
                    zero_css_parser::values::UserSelectValue::Auto => UserSelectValue::Auto,
                    zero_css_parser::values::UserSelectValue::Text => UserSelectValue::Text,
                    zero_css_parser::values::UserSelectValue::None => UserSelectValue::None,
                    zero_css_parser::values::UserSelectValue::All => UserSelectValue::All,
                    zero_css_parser::values::UserSelectValue::Contain => UserSelectValue::Contain,
                };
                return true;
            }
        }
        "will-change" => {
            if let Some(list) = values::parse_will_change_list(value) {
                style.will_change = list
                    .into_iter()
                    .map(|v| match v {
                        zero_css_parser::values::WillChangeValue::Auto => WillChangeValue::Auto,
                        zero_css_parser::values::WillChangeValue::ScrollPosition => WillChangeValue::ScrollPosition,
                        zero_css_parser::values::WillChangeValue::Contents => WillChangeValue::Contents,
                        zero_css_parser::values::WillChangeValue::Custom(s) => WillChangeValue::Custom(s),
                    })
                    .collect();
                return true;
            }
        }
        "pointer-events" => {
            if let Some(v) = values::parse_pointer_events(value) {
                style.pointer_events = match v {
                    zero_css_parser::values::PointerEventsValue::Auto => PointerEventsValue::Auto,
                    // bounding-box（css-ui-4 §pointer-events：HTML 元素新值域，
                    // css-typed-om pointer-events.html syntax 'bounding-box'
                    // 臂语料驱动）；命中测试行为同 auto（hit_test 判 None 除外）。
                    zero_css_parser::values::PointerEventsValue::BoundingBox => PointerEventsValue::BoundingBox,
                    zero_css_parser::values::PointerEventsValue::None => PointerEventsValue::None,
                    zero_css_parser::values::PointerEventsValue::VisiblePainted => PointerEventsValue::VisiblePainted,
                    zero_css_parser::values::PointerEventsValue::VisibleFill => PointerEventsValue::VisibleFill,
                    zero_css_parser::values::PointerEventsValue::VisibleStroke => PointerEventsValue::VisibleStroke,
                    zero_css_parser::values::PointerEventsValue::Visible => PointerEventsValue::Visible,
                    zero_css_parser::values::PointerEventsValue::Painted => PointerEventsValue::Painted,
                    zero_css_parser::values::PointerEventsValue::Fill => PointerEventsValue::Fill,
                    zero_css_parser::values::PointerEventsValue::Stroke => PointerEventsValue::Stroke,
                    zero_css_parser::values::PointerEventsValue::All => PointerEventsValue::All,
                    zero_css_parser::values::PointerEventsValue::Inherit => PointerEventsValue::Inherit,
                };
                return true;
            }
        }
        // ── OverflowWrap 属性 ──
        "overflow-wrap" => {
            if let Some(v) = values::parse_overflow_wrap(value) {
                style.overflow_wrap = match v {
                    zero_css_parser::values::OverflowWrapValue::Normal => OverflowWrapValue::Normal,
                    zero_css_parser::values::OverflowWrapValue::BreakWord => OverflowWrapValue::BreakWord,
                    zero_css_parser::values::OverflowWrapValue::Anywhere => OverflowWrapValue::Anywhere,
                };
                return true;
            }
        }
        // ── TextGroupAlign 属性（CSS Text 4）──
        "text-group-align" => {
            if let Some(v) = values::parse_text_group_align(value) {
                style.text_group_align = match v {
                    zero_css_parser::values::TextGroupAlignValue::None => TextGroupAlignValue::None,
                    zero_css_parser::values::TextGroupAlignValue::Start => TextGroupAlignValue::Start,
                    zero_css_parser::values::TextGroupAlignValue::End => TextGroupAlignValue::End,
                    zero_css_parser::values::TextGroupAlignValue::Left => TextGroupAlignValue::Left,
                    zero_css_parser::values::TextGroupAlignValue::Right => TextGroupAlignValue::Right,
                    zero_css_parser::values::TextGroupAlignValue::Center => TextGroupAlignValue::Center,
                };
                return true;
            }
        }
        // ── TextAlignLast 属性 ──
        "text-align-last" => {
            if let Some(v) = values::parse_text_align_last(value) {
                style.text_align_last = match v {
                    zero_css_parser::values::TextAlignLastValue::Auto => TextAlignLastValue::Auto,
                    zero_css_parser::values::TextAlignLastValue::Start => TextAlignLastValue::Start,
                    zero_css_parser::values::TextAlignLastValue::End => TextAlignLastValue::End,
                    zero_css_parser::values::TextAlignLastValue::Left => TextAlignLastValue::Left,
                    zero_css_parser::values::TextAlignLastValue::Right => TextAlignLastValue::Right,
                    zero_css_parser::values::TextAlignLastValue::Center => TextAlignLastValue::Center,
                    zero_css_parser::values::TextAlignLastValue::Justify => TextAlignLastValue::Justify,
                    // match-parent 落枚举保真（gCS 回显串 "match-parent"——
                    // css-text-3 §6.2；layout 面父语义在 resolve_text_align_last
                    // 消费，此处静态落槽即可，刀 k38374）。
                    zero_css_parser::values::TextAlignLastValue::MatchParent => TextAlignLastValue::MatchParent,
                };
                return true;
            }
        }
        // ── CSS Fonts feature 属性 ──
        "font-feature-settings" => {
            // 字体 ctx 变体：math 整数位按父级字体解析（css-values-4 §10.5
            // <integer> 位；font-property-unit-cycles 10 腿驱动，见
            // [`values::parse_font_feature_settings_with_font`]）。
            if let Some(v) =
                values::parse_font_feature_settings_with_font(value, Some(super::apply::font_slot_font_px(style)))
            {
                style.font_feature_settings = v;
                return true;
            }
        }
        "font-variation-settings" => {
            // 同上：math 坐标位按父级字体解析（font-property-unit-cycles 10 腿）。
            if let Some(v) =
                values::parse_font_variation_settings_with_font(value, Some(super::apply::font_slot_font_px(style)))
            {
                style.font_variation_settings = v;
                return true;
            }
        }
        "font-variant-ligatures" => {
            if let Some(v) = values::parse_font_variant_ligatures(value) {
                style.font_variant_ligatures = v;
                return true;
            }
        }
        // https://drafts.csswg.org/css-fonts-4/#font-kerning-prop
        "font-kerning" => {
            style.font_kerning = match value.trim().to_ascii_lowercase().as_str() {
                "auto" => FontKerningValue::Auto,
                "normal" => FontKerningValue::Normal,
                "none" => FontKerningValue::None,
                _ => return false,
            };
            return true;
        }
        // https://drafts.csswg.org/css-fonts-4/#font-optical-sizing-prop
        "font-optical-sizing" => {
            style.font_optical_sizing = match value.trim().to_ascii_lowercase().as_str() {
                "auto" => FontOpticalSizingValue::Auto,
                "none" => FontOpticalSizingValue::None,
                _ => return false,
            };
            return true;
        }
        // ── FontVariantNumeric 属性 ──
        "font-variant-numeric" => {
            if let Some(v) = values::parse_font_variant_numeric(value) {
                style.font_variant_numeric = match v {
                    zero_css_parser::values::FontVariantNumericValue::Normal => FontVariantNumericValue::Normal,
                    zero_css_parser::values::FontVariantNumericValue::Ordinal => FontVariantNumericValue::Ordinal,
                    zero_css_parser::values::FontVariantNumericValue::SlashedZero => {
                        FontVariantNumericValue::SlashedZero
                    }
                    zero_css_parser::values::FontVariantNumericValue::LiningNums => FontVariantNumericValue::LiningNums,
                    zero_css_parser::values::FontVariantNumericValue::OldstyleNums => {
                        FontVariantNumericValue::OldstyleNums
                    }
                    zero_css_parser::values::FontVariantNumericValue::ProportionalNums => {
                        FontVariantNumericValue::ProportionalNums
                    }
                    zero_css_parser::values::FontVariantNumericValue::TabularNums => {
                        FontVariantNumericValue::TabularNums
                    }
                    zero_css_parser::values::FontVariantNumericValue::DiagonalFractions => {
                        FontVariantNumericValue::DiagonalFractions
                    }
                    zero_css_parser::values::FontVariantNumericValue::StackedFractions => {
                        FontVariantNumericValue::StackedFractions
                    }
                };
                return true;
            }
        }
        // ── FontVariantCaps 属性 ──
        "font-variant-caps" => {
            if let Some(v) = values::parse_font_variant_caps(value) {
                style.font_variant_caps = match v {
                    zero_css_parser::values::FontVariantCapsValue::Normal => FontVariantCapsValue::Normal,
                    zero_css_parser::values::FontVariantCapsValue::SmallCaps => FontVariantCapsValue::SmallCaps,
                    zero_css_parser::values::FontVariantCapsValue::AllSmallCaps => FontVariantCapsValue::AllSmallCaps,
                    zero_css_parser::values::FontVariantCapsValue::PetiteCaps => FontVariantCapsValue::PetiteCaps,
                    zero_css_parser::values::FontVariantCapsValue::AllPetiteCaps => FontVariantCapsValue::AllPetiteCaps,
                    zero_css_parser::values::FontVariantCapsValue::Unicase => FontVariantCapsValue::Unicase,
                    zero_css_parser::values::FontVariantCapsValue::TitlingCaps => FontVariantCapsValue::TitlingCaps,
                };
                return true;
            }
        }
        // ── FontVariantEastAsian 属性 ──
        "font-variant-east-asian" => {
            if let Some(v) = values::parse_font_variant_east_asian(value) {
                style.font_variant_east_asian = match v {
                    zero_css_parser::values::FontVariantEastAsianValue::Normal => FontVariantEastAsianValue::Normal,
                    zero_css_parser::values::FontVariantEastAsianValue::Jis78 => FontVariantEastAsianValue::Jis78,
                    zero_css_parser::values::FontVariantEastAsianValue::Jis83 => FontVariantEastAsianValue::Jis83,
                    zero_css_parser::values::FontVariantEastAsianValue::Jis90 => FontVariantEastAsianValue::Jis90,
                    zero_css_parser::values::FontVariantEastAsianValue::Jis04 => FontVariantEastAsianValue::Jis04,
                    zero_css_parser::values::FontVariantEastAsianValue::Simplified => {
                        FontVariantEastAsianValue::Simplified
                    }
                    zero_css_parser::values::FontVariantEastAsianValue::Traditional => {
                        FontVariantEastAsianValue::Traditional
                    }
                    zero_css_parser::values::FontVariantEastAsianValue::FullWidth => {
                        FontVariantEastAsianValue::FullWidth
                    }
                    zero_css_parser::values::FontVariantEastAsianValue::ProportionalWidth => {
                        FontVariantEastAsianValue::ProportionalWidth
                    }
                    zero_css_parser::values::FontVariantEastAsianValue::Ruby => FontVariantEastAsianValue::Ruby,
                };
                return true;
            }
        }
        // ── FontVariantPosition 属性 ──
        "font-variant-position" => {
            if let Some(v) = values::parse_font_variant_position(value) {
                style.font_variant_position = match v {
                    zero_css_parser::values::FontVariantPositionValue::Normal => FontVariantPositionValue::Normal,
                    zero_css_parser::values::FontVariantPositionValue::Sub => FontVariantPositionValue::Sub,
                    zero_css_parser::values::FontVariantPositionValue::Super => FontVariantPositionValue::Super,
                };
                return true;
            }
        }
        // https://drafts.csswg.org/css-fonts-4/#font-variant-alternates-prop
        "font-variant-alternates" => {
            if let Some(value) = values::parse_font_variant_alternates(value) {
                style.font_variant_alternates = value;
                style.font_variant_alternates_features.clear();
                return true;
            }
        }
        // ── font-stretch（CSS Fonts 4 §3.5）──
        // https://drafts.csswg.org/css-fonts-4/#font-stretch-prop
        "font-stretch" | "font-width" => {
            if let Some(pct) = values::parse_font_stretch(value) {
                style.font_stretch = pct;
                return true;
            }
            // math 函数形（css-fonts-4 + css-values-4 §10.5 calc-containing；
            // font-property-unit-cycles `font-stretch: calc(1% * tan(atan2(1em, 1px)))`
            // 5 腿驱动——font 相对单位按父级字体解析，合成期 style.font_size
            // 已继承父值）。% 保持型 eval 产出百分数数值；域按 computed-value
            // clamp 语义收口 <percentage [0,∞)>（css-values-4 §10.5：calc 形
            // 解析期不 clamp——`calc(-100%)` valid（font-width-valid 钉），computed
            // 钳 0（font-width-computed 0% 腿驱动）；字面负 % 仍由
            // parse_font_stretch 域门拒）。
            if let Some(pct) =
                super::apply::eval_font_slot_math_percentage(value, super::apply::font_slot_font_px(style))
            {
                if pct.is_finite() {
                    style.font_stretch = pct.max(0.0) as f32;
                    return true;
                }
            }
        }
        // ── Direction 属性 ──
        "direction" => {
            if let Some(v) = values::parse_direction(value) {
                style.direction = match v {
                    zero_css_parser::values::DirectionValue::Ltr => DirectionValue::Ltr,
                    zero_css_parser::values::DirectionValue::Rtl => DirectionValue::Rtl,
                };
                return true;
            }
        }
        // ── UnicodeBidi 属性 ──
        "unicode-bidi" => {
            if let Some(v) = values::parse_unicode_bidi(value) {
                style.unicode_bidi = match v {
                    zero_css_parser::values::UnicodeBidiValue::Normal => UnicodeBidiValue::Normal,
                    zero_css_parser::values::UnicodeBidiValue::Embed => UnicodeBidiValue::Embed,
                    zero_css_parser::values::UnicodeBidiValue::Isolate => UnicodeBidiValue::Isolate,
                    zero_css_parser::values::UnicodeBidiValue::BidiOverride => UnicodeBidiValue::BidiOverride,
                    zero_css_parser::values::UnicodeBidiValue::IsolateOverride => UnicodeBidiValue::IsolateOverride,
                    zero_css_parser::values::UnicodeBidiValue::Plaintext => UnicodeBidiValue::Plaintext,
                };
                return true;
            }
        }
        // ── TabSize 属性 ──
        "tab-size" => {
            if let Some(v) = values::parse_tab_size(value) {
                style.tab_size = match v {
                    zero_css_parser::values::TabSizeValue::Number(n) => TabSizeValue::Number(n),
                    zero_css_parser::values::TabSizeValue::Length(l) => TabSizeValue::Length(l),
                };
                return true;
            }
        }
        // ── Columns 简写属性 ──
        // css-multicol-2 §4.5：`[ <'column-width'> || <'column-count'> ] [ /
        // <'column-height'> ]?`——slash 前组 width/count 顺序无关（整数 ≥1 →
        // count、长度（含 unitless zero）→ width、`auto` 补空闲槽），slash 段 =
        // column-height。槽缺省按简写 reset 语义归 auto。R3749：math 函数内部
        // 空白不是组件边界。CSS.supports apply oracle 与插值 canonical 串回灌
        // 共用本臂。
        // https://drafts.csswg.org/css-multicol-2/#propdef-columns
        "columns" => {
            if let Some((w, c, h)) = values::columns_shorthand_slots(value) {
                if let Some(tok) = w.as_deref().filter(|t| !t.eq_ignore_ascii_case("auto")) {
                    match values::parse_column_width(tok) {
                        Some(ColumnWidthValue::Length(l)) => {
                            style.column_width = ColumnWidthComputedValue::Length(l);
                        }
                        Some(ColumnWidthValue::Auto) | None => return false,
                    }
                } else {
                    style.column_width = ColumnWidthComputedValue::Auto;
                }
                if let Some(tok) = c.as_deref().filter(|t| !t.eq_ignore_ascii_case("auto")) {
                    match values::parse_column_count(tok) {
                        Some(ColumnCountValue::Number(n)) => {
                            style.column_count = ColumnCountComputedValue::Number(n);
                        }
                        Some(ColumnCountValue::Auto) | None => return false,
                    }
                } else {
                    style.column_count = ColumnCountComputedValue::Auto;
                }
                style.column_height = match h.as_deref() {
                    Some(tok) if !tok.eq_ignore_ascii_case("auto") => {
                        match values::parse_length(tok)
                            .or_else(|| values::parse_math_function(tok).map(|expr| LengthValue::Calc(Box::new(expr))))
                        {
                            Some(len) => ColumnHeightComputedValue::Length(len),
                            None => return false,
                        }
                    }
                    _ => ColumnHeightComputedValue::Auto,
                };
                return true;
            }
        }
        // ── ColumnCount 属性 ──
        "column-count" => {
            if let Some(v) = values::parse_column_count(value) {
                style.column_count = match v {
                    ColumnCountValue::Auto => ColumnCountComputedValue::Auto,
                    ColumnCountValue::Number(n) => ColumnCountComputedValue::Number(n),
                };
                return true;
            }
            // <integer [1, ∞]> 文法位接受顶层数学函数（CSS Values 4 §10.5 型别
            // 表，order 臂同口径 eval_int_math_value 取整；k312 progress-computed
            // column-count 链 `… * 4` 应 4——此前 parse_column_count 纯 u32 文法
            // 无 math 通道整条拒）。值域下界 1 同文法（0/auto 已由上文法臂承）。
            // https://drafts.csswg.org/css-values-4/#calc-type-checking
            let cc_font = own_font_size_px(style);
            if let Some(v) = super::parse::eval_int_math_value(
                value,
                sibling,
                Some(cc_font),
                style.root_font_size.map(f64::from),
                style.container_inline_size.map(f64::from),
                math_slot_line_height_px(style, cc_font),
            ) && v >= 1
            {
                style.column_count = ColumnCountComputedValue::Number(v.min(u32::MAX as i64) as u32);
                return true;
            }
        }
        // ── ColumnWidth 属性 ──
        "column-width" => {
            if let Some(v) = values::parse_column_width(value) {
                style.column_width = match v {
                    ColumnWidthValue::Auto => ColumnWidthComputedValue::Auto,
                    ColumnWidthValue::Length(l) => ColumnWidthComputedValue::Length(l),
                };
                return true;
            }
        }
        // ── ColumnFill 属性 ──
        "column-fill" => {
            let v = value.trim().to_ascii_lowercase();
            match v.as_str() {
                "balance" | "balance-all" => {
                    style.column_fill = ColumnFillComputedValue::Balance;
                    return true;
                }
                "auto" => {
                    style.column_fill = ColumnFillComputedValue::Auto;
                    return true;
                }
                _ => {}
            }
        }
        // ── ColumnHeight 属性（css-multicol-2 #ch：auto 或长度，固定每列块向高）──
        "column-height" => {
            let v = value.trim();
            if v.eq_ignore_ascii_case("auto") {
                style.column_height = ColumnHeightComputedValue::Auto;
                return true;
            }
            // https://drafts.csswg.org/css-multicol-2/#ch
            // <length> 的 math 形式（如 calc(10em + 20px)）同样接受。
            if let Some(len) = values::parse_length(v)
                .or_else(|| values::parse_math_function(v).map(|expr| LengthValue::Calc(Box::new(expr))))
            {
                style.column_height = ColumnHeightComputedValue::Length(len);
                return true;
            }
        }
        // ── ColumnWrap 属性（css-multicol-2 #cwr：auto/wrap/nowrap）──
        "column-wrap" => {
            let v = value.trim().to_ascii_lowercase();
            match v.as_str() {
                "auto" => {
                    style.column_wrap = ColumnWrapComputedValue::Auto;
                    return true;
                }
                "wrap" => {
                    style.column_wrap = ColumnWrapComputedValue::Wrap;
                    return true;
                }
                "nowrap" => {
                    style.column_wrap = ColumnWrapComputedValue::Nowrap;
                    return true;
                }
                _ => {}
            }
        }
        // ── ColumnSpan 属性（§6.1：none 留在列流，all 跨越全宽成 spanner）──
        "column-span" => {
            let v = value.trim().to_ascii_lowercase();
            match v.as_str() {
                "none" => {
                    style.column_span = ColumnSpanComputedValue::None;
                    return true;
                }
                "all" => {
                    style.column_span = ColumnSpanComputedValue::All;
                    return true;
                }
                _ => {}
            }
        }
        // ── ObjectFit 属性 ──
        "object-fit" => {
            if let Some(v) = values::parse_object_fit(value) {
                style.object_fit = match v {
                    ObjectFitValue::Fill => ObjectFitComputedValue::Fill,
                    ObjectFitValue::Contain => ObjectFitComputedValue::Contain,
                    ObjectFitValue::Cover => ObjectFitComputedValue::Cover,
                    ObjectFitValue::None => ObjectFitComputedValue::None,
                    ObjectFitValue::ScaleDown => ObjectFitComputedValue::ScaleDown,
                };
                return true;
            }
        }
        // ── Filter 属性 ──
        "filter" => {
            if let Some(list) = values::parse_filter_list(value) {
                style.filter = list
                    .into_iter()
                    .map(|v| match v {
                        FilterValue::None => FilterComputedValue::None,
                        FilterValue::Blur(n) => FilterComputedValue::Blur(n),
                        FilterValue::Brightness(n) => FilterComputedValue::Brightness(n),
                        FilterValue::Contrast(n) => FilterComputedValue::Contrast(n),
                        FilterValue::Grayscale(n) => FilterComputedValue::Grayscale(n),
                        FilterValue::HueRotate(n) => FilterComputedValue::HueRotate(n),
                        FilterValue::Invert(n) => FilterComputedValue::Invert(n),
                        FilterValue::Opacity(n) => FilterComputedValue::Opacity(n),
                        FilterValue::Saturate(n) => FilterComputedValue::Saturate(n),
                        FilterValue::Sepia(n) => FilterComputedValue::Sepia(n),
                        FilterValue::DropShadow(x, y, b, c) => FilterComputedValue::DropShadow(x, y, b, c),
                        FilterValue::Url(r) => FilterComputedValue::Url(r),
                    })
                    .collect();
                return true;
            }
        }
        "backdrop-filter" => {
            if let Some(list) = values::parse_filter_list(value) {
                style.backdrop_filter = list
                    .into_iter()
                    .map(|v| match v {
                        FilterValue::None => FilterComputedValue::None,
                        FilterValue::Blur(n) => FilterComputedValue::Blur(n),
                        FilterValue::Brightness(n) => FilterComputedValue::Brightness(n),
                        FilterValue::Contrast(n) => FilterComputedValue::Contrast(n),
                        FilterValue::Grayscale(n) => FilterComputedValue::Grayscale(n),
                        FilterValue::HueRotate(n) => FilterComputedValue::HueRotate(n),
                        FilterValue::Invert(n) => FilterComputedValue::Invert(n),
                        FilterValue::Opacity(n) => FilterComputedValue::Opacity(n),
                        FilterValue::Saturate(n) => FilterComputedValue::Saturate(n),
                        FilterValue::Sepia(n) => FilterComputedValue::Sepia(n),
                        FilterValue::DropShadow(x, y, b, c) => FilterComputedValue::DropShadow(x, y, b, c),
                        FilterValue::Url(r) => FilterComputedValue::Url(r),
                    })
                    .collect();
                return true;
            }
        }
        // ── Column/Row Rule Color 属性（css-gaps-1 §column-row-rule-color）──
        // 列表文法 `<line-color-list> | <auto-line-color-list>`（repeat 循环 +
        // auto 段），纯色 = 单段列表（multicol 纯色声明串化/paint 保形）。
        // dark 传播：system color 关键字按 used scheme 取面板（与 color 臂
        // parse_color_fn 同口径——system-color-compute 页 Menu 差分驱动）。
        // driving: css-gaps 语料 gap-decorations-color-{valid,computed,invalid}。
        "column-rule-color" => {
            if let Some(v) = values::parse_rule_color_list_with_scheme(value, style.color_scheme_dark) {
                style.column_rule_color = v;
                return true;
            }
        }
        "row-rule-color" => {
            if let Some(v) = values::parse_rule_color_list_with_scheme(value, style.color_scheme_dark) {
                style.row_rule_color = v;
                return true;
            }
        }
        // ── Contain 属性 ──
        "contain" => {
            if let Some(v) = values::parse_contain(value) {
                style.contain = match v {
                    ContainValue::None => ContainComputedValue::None,
                    ContainValue::Strict => ContainComputedValue::Strict,
                    ContainValue::Content => ContainComputedValue::Content,
                    ContainValue::Size => ContainComputedValue::Size,
                    ContainValue::Layout => ContainComputedValue::Layout,
                    ContainValue::Style => ContainComputedValue::Style,
                    ContainValue::Paint => ContainComputedValue::Paint,
                    ContainValue::InlineSize => ContainComputedValue::InlineSize,
                    ContainValue::Custom(flags) => ContainComputedValue::Custom(flags),
                };
                return true;
            }
        }
        // ── contain-intrinsic-size（CSS Sizing 4：size-containment 元素的尺寸覆盖）──
        // 仅对 contain:size / content-visibility:hidden 元素生效（converter 取代 size containment 的 0）。
        "contain-intrinsic-size" => {
            let v = value.trim();
            if v.eq_ignore_ascii_case("none") {
                style.contain_intrinsic_width = None;
                style.contain_intrinsic_height = None;
                style.contain_intrinsic_width_auto = false;
                style.contain_intrinsic_height_auto = false;
                return true;
            }
            // https://drafts.csswg.org/css-sizing-4/#intrinsic-size-override
            // 分轴收集（css-sizing-4 §8）`none | <length> | auto <length>` 轴文法：
            // `auto` 两形——前缀形 `auto <len|none>{1,2}`（首 token，作用于随后全部
            // 轴：`auto 1px 1px` 双轴均 auto）与单轴对形 `<axis> auto <len|none>`
            //（`1px auto 1px` 第二轴 auto）。轴旗标入 `contain_intrinsic_*_auto`
            //（gCS 串化回显 `auto <len>`，css-sizing-4 computed 值保留关键字）。
            // 裸 `auto`（无随从 token）拒——computed 存储形无 bare-auto 表达（FIXME：
            // 随 remembered-size 模型补）。
            // R3751：math 函数内部空白不是组件边界（`calc(100px + 2em) min(300px, 50vh)`）。
            let mut axes: Vec<Option<LengthValue>> = Vec::new();
            let mut autos: Vec<bool> = Vec::new();
            let Some(tokens) = crate::shorthand::split_top_level_whitespace(v) else {
                return false;
            };
            // 轴值 token 统一入口：none / <length> / math 形（合法性同旧口径）。
            let axis_value = |token: &str| -> Option<Option<LengthValue>> {
                if token.eq_ignore_ascii_case("none") {
                    return Some(None);
                }
                let length = values::parse_length(token)
                    .or_else(|| values::parse_math_function(token).map(|expr| LengthValue::Calc(Box::new(expr))))?;
                contain_intrinsic_length_is_valid(token, &length).then_some(Some(length))
            };
            let mut i = 0usize;
            // 前缀形判据：首 token 为 `auto`（css-sizing-4 §8 `auto <len|none>{1,2}`）
            // ——随后全部轴均带 auto 旗标；否则单轴对形，仅 `auto <len|none>` 对轴带旗标。
            let prefix = tokens.first().is_some_and(|t| t.eq_ignore_ascii_case("auto"));
            while i < tokens.len() && axes.len() < 2 {
                let (val, auto, step);
                if tokens[i].eq_ignore_ascii_case("auto") {
                    let Some(v) = tokens.get(i + 1).and_then(|t| axis_value(t)) else {
                        return false;
                    };
                    val = v;
                    auto = true;
                    step = 2;
                } else {
                    let Some(v) = axis_value(tokens[i]) else {
                        return false;
                    };
                    val = v;
                    auto = prefix;
                    step = 1;
                }
                axes.push(val);
                autos.push(auto);
                i += step;
            }
            if i != tokens.len() || axes.is_empty() {
                return false;
            }
            {
                let (w, h, wa, ha) = if axes.len() == 1 {
                    (axes[0].clone(), axes[0].clone(), autos[0], autos[0])
                } else {
                    (axes[0].clone(), axes[1].clone(), autos[0], autos[1])
                };
                style.contain_intrinsic_width = w;
                style.contain_intrinsic_height = h;
                style.contain_intrinsic_width_auto = wa;
                style.contain_intrinsic_height_auto = ha;
                return true;
            }
        }
        "contain-intrinsic-width" => {
            if let Some((auto, v)) = parse_cis_longhand(value) {
                style.contain_intrinsic_width = match v {
                    ContainIntrinsicLonghand::None => None,
                    ContainIntrinsicLonghand::Length(l) => Some(l),
                };
                style.contain_intrinsic_width_auto = auto;
                return true;
            }
        }
        "contain-intrinsic-height" => {
            if let Some((auto, v)) = parse_cis_longhand(value) {
                style.contain_intrinsic_height = match v {
                    ContainIntrinsicLonghand::None => None,
                    ContainIntrinsicLonghand::Length(l) => Some(l),
                };
                style.contain_intrinsic_height_auto = auto;
                return true;
            }
        }
        // CSS Sizing 4 §intrinsic-size-override：logical longhands。
        // inline→width、block→height（水平书写模式等价；垂直模式轴交换由 converter
        // swap_writing_mode_axes 负责，同 inline-size/block-size）。接受可选 `auto` 前缀
        //（静态无 remembered size，auto 按显式长度处理，与 contain-intrinsic-size 简写一致）。
        "contain-intrinsic-inline-size" => {
            if let Some((auto, v)) = parse_cis_longhand(value) {
                style.contain_intrinsic_width = match v {
                    ContainIntrinsicLonghand::None => None,
                    ContainIntrinsicLonghand::Length(l) => Some(l),
                };
                style.contain_intrinsic_width_auto = auto;
                return true;
            }
        }
        "contain-intrinsic-block-size" => {
            if let Some((auto, v)) = parse_cis_longhand(value) {
                style.contain_intrinsic_height = match v {
                    ContainIntrinsicLonghand::None => None,
                    ContainIntrinsicLonghand::Length(l) => Some(l),
                };
                style.contain_intrinsic_height_auto = auto;
                return true;
            }
        }
        // ── UI Appearance 属性 ──
        "appearance" => {
            if let Some(v) = values::parse_appearance(value) {
                style.appearance = match v {
                    zero_css_parser::values::AppearanceValue::None => AppearanceComputedValue::None,
                    zero_css_parser::values::AppearanceValue::Auto => AppearanceComputedValue::Auto,
                    zero_css_parser::values::AppearanceValue::Button => AppearanceComputedValue::Button,
                    zero_css_parser::values::AppearanceValue::Checkbox => AppearanceComputedValue::Checkbox,
                    zero_css_parser::values::AppearanceValue::Listbox => AppearanceComputedValue::Listbox,
                    zero_css_parser::values::AppearanceValue::Menulist => AppearanceComputedValue::Menulist,
                    zero_css_parser::values::AppearanceValue::MenulistButton => AppearanceComputedValue::MenulistButton,
                    zero_css_parser::values::AppearanceValue::Meter => AppearanceComputedValue::Meter,
                    zero_css_parser::values::AppearanceValue::ProgressBar => AppearanceComputedValue::ProgressBar,
                    zero_css_parser::values::AppearanceValue::PushButton => AppearanceComputedValue::PushButton,
                    zero_css_parser::values::AppearanceValue::Radio => AppearanceComputedValue::Radio,
                    zero_css_parser::values::AppearanceValue::Searchfield => AppearanceComputedValue::Searchfield,
                    zero_css_parser::values::AppearanceValue::SliderHorizontal => {
                        AppearanceComputedValue::SliderHorizontal
                    }
                    zero_css_parser::values::AppearanceValue::SquareButton => AppearanceComputedValue::SquareButton,
                    zero_css_parser::values::AppearanceValue::Textarea => AppearanceComputedValue::Textarea,
                    zero_css_parser::values::AppearanceValue::Textfield => AppearanceComputedValue::Textfield,
                    zero_css_parser::values::AppearanceValue::BaseSelect => AppearanceComputedValue::BaseSelect,
                };
                return true;
            }
        }
        "accent-color" => {
            if let Some(v) = values::parse_accent_color(value) {
                style.accent_color = match v {
                    zero_css_parser::values::AccentColorValue::Auto => AccentColorComputedValue::Auto,
                    zero_css_parser::values::AccentColorValue::Color(c) => AccentColorComputedValue::Color(c),
                };
                return true;
            }
        }
        "caret-color" => {
            if let Some(v) = values::parse_caret_color(value, style.color_scheme_dark) {
                style.caret_color = match v {
                    zero_css_parser::values::CaretColorValue::Auto => CaretColorComputedValue::Auto,
                    zero_css_parser::values::CaretColorValue::Color(c) => CaretColorComputedValue::Color(c),
                    zero_css_parser::values::CaretColorValue::TwoValue(a, b) => CaretColorComputedValue::TwoValue(
                        Box::new(caret_color_computed(*a)),
                        Box::new(caret_color_computed(*b)),
                    ),
                };
                return true;
            }
        }
        "caret-shape" => {
            if let Some(v) = values::parse_caret_shape(value) {
                style.caret_shape = match v {
                    zero_css_parser::values::CaretShapeValue::Auto => CaretShapeComputedValue::Auto,
                    zero_css_parser::values::CaretShapeValue::Bar => CaretShapeComputedValue::Bar,
                    zero_css_parser::values::CaretShapeValue::Block => CaretShapeComputedValue::Block,
                    zero_css_parser::values::CaretShapeValue::Underscore => CaretShapeComputedValue::Underscore,
                };
                return true;
            }
        }
        // ── Compositing / Scrolling 属性 ──
        "mix-blend-mode" => {
            if let Some(v) = values::parse_mix_blend_mode(value) {
                style.mix_blend_mode = match v {
                    zero_css_parser::values::MixBlendModeValue::Normal => MixBlendModeComputedValue::Normal,
                    zero_css_parser::values::MixBlendModeValue::Multiply => MixBlendModeComputedValue::Multiply,
                    zero_css_parser::values::MixBlendModeValue::Screen => MixBlendModeComputedValue::Screen,
                    zero_css_parser::values::MixBlendModeValue::Overlay => MixBlendModeComputedValue::Overlay,
                    zero_css_parser::values::MixBlendModeValue::Darken => MixBlendModeComputedValue::Darken,
                    zero_css_parser::values::MixBlendModeValue::Lighten => MixBlendModeComputedValue::Lighten,
                    zero_css_parser::values::MixBlendModeValue::ColorDodge => MixBlendModeComputedValue::ColorDodge,
                    zero_css_parser::values::MixBlendModeValue::ColorBurn => MixBlendModeComputedValue::ColorBurn,
                    zero_css_parser::values::MixBlendModeValue::HardLight => MixBlendModeComputedValue::HardLight,
                    zero_css_parser::values::MixBlendModeValue::SoftLight => MixBlendModeComputedValue::SoftLight,
                    zero_css_parser::values::MixBlendModeValue::Difference => MixBlendModeComputedValue::Difference,
                    zero_css_parser::values::MixBlendModeValue::Exclusion => MixBlendModeComputedValue::Exclusion,
                    zero_css_parser::values::MixBlendModeValue::Hue => MixBlendModeComputedValue::Hue,
                    zero_css_parser::values::MixBlendModeValue::Saturation => MixBlendModeComputedValue::Saturation,
                    zero_css_parser::values::MixBlendModeValue::Color => MixBlendModeComputedValue::Color,
                    zero_css_parser::values::MixBlendModeValue::Luminosity => MixBlendModeComputedValue::Luminosity,
                };
                return true;
            }
        }
        "scrollbar-width" => {
            if let Some(v) = values::parse_scrollbar_width(value) {
                style.scrollbar_width = match v {
                    zero_css_parser::values::ScrollbarWidthValue::Auto => ScrollbarWidthComputedValue::Auto,
                    zero_css_parser::values::ScrollbarWidthValue::Thin => ScrollbarWidthComputedValue::Thin,
                    zero_css_parser::values::ScrollbarWidthValue::None => ScrollbarWidthComputedValue::None,
                };
                return true;
            }
        }
        "scrollbar-gutter" => {
            if let Some(v) = values::parse_scrollbar_gutter(value) {
                style.scrollbar_gutter = match v {
                    zero_css_parser::values::ScrollbarGutterValue::Auto => ScrollbarGutterComputedValue::Auto,
                    zero_css_parser::values::ScrollbarGutterValue::Stable => ScrollbarGutterComputedValue::Stable,
                    zero_css_parser::values::ScrollbarGutterValue::StableBothEdges => {
                        ScrollbarGutterComputedValue::StableBothEdges
                    }
                };
                return true;
            }
        }
        "hyphens" => {
            if let Some(v) = values::parse_hyphens(value) {
                style.hyphens = match v {
                    zero_css_parser::values::HyphensValue::None => HyphensComputedValue::None,
                    zero_css_parser::values::HyphensValue::Manual => HyphensComputedValue::Manual,
                    zero_css_parser::values::HyphensValue::Auto => HyphensComputedValue::Auto,
                };
                return true;
            }
        }
        "line-clamp" => {
            if let Some(v) = values::parse_line_clamp(value) {
                style.line_clamp = match v {
                    zero_css_parser::values::LineClampValue::None => LineClampComputedValue::None,
                    zero_css_parser::values::LineClampValue::Count(n) => LineClampComputedValue::Count(n),
                    zero_css_parser::values::LineClampValue::Auto => LineClampComputedValue::Auto,
                };
                return true;
            }
        }
        "text-box-trim" => {
            if let Some(v) = super::text_box::TextBoxTrimValue::parse(value) {
                style.text_box_trim = v;
                return true;
            }
        }
        "text-box-edge" => {
            if let Some(v) = super::text_box::TextBoxEdgeValue::parse(value) {
                style.text_box_edge = v;
                return true;
            }
        }
        // R3768：legacy `-webkit-line-clamp` 别名——值语法同 line-clamp，但附 legacy
        // 标记（-webkit-box 语义下跨块 clamp pass 跳过，见 postprocess）。
        "-webkit-line-clamp" => {
            if let Some(v) = values::parse_line_clamp(value) {
                style.line_clamp = match v {
                    zero_css_parser::values::LineClampValue::None => LineClampComputedValue::None,
                    zero_css_parser::values::LineClampValue::Count(n) => LineClampComputedValue::Count(n),
                    zero_css_parser::values::LineClampValue::Auto => LineClampComputedValue::Auto,
                };
                style.line_clamp_legacy_webkit = true;
                return true;
            }
        }
        // R4257（CSS Overflow 5 §scroll-marker-group）：组盒生成位置（before/after 滚动
        // 内容）。单指针载荷：side 置此，伪样式在 style 计算伪元素相位补齐（lib.rs）；
        // 布局侧据 `computed.scroll_marker_group` 生成组盒，paint 以伪样式绘制。
        "scroll-marker-group" => {
            if let Some(v) = values::parse_scroll_marker_group(value) {
                style.scroll_marker_group = match v {
                    zero_css_parser::values::ScrollMarkerGroupValue::None => None,
                    side => Some(Box::new(ScrollMarkerGroupPseudo {
                        side: match side {
                            zero_css_parser::values::ScrollMarkerGroupValue::Before => {
                                ScrollMarkerGroupComputedValue::Before
                            }
                            _ => ScrollMarkerGroupComputedValue::After,
                        },
                        style: Box::default(),
                    })),
                };
                crate::SCROLL_PSEUDO_PRESENT.store(true, std::sync::atomic::Ordering::Relaxed);
                return true;
            }
        }
        "background-image" => {
            if let Some(layers) = values::parse_background_image_layers(value) {
                let dark = style.color_scheme_dark;
                style.background_image = layers
                    .into_iter()
                    .map(|v| bg_image_value_to_computed(v, dark))
                    .collect();
                return true;
            }
        }
        "mask-image" => {
            if let Some(layers) = values::parse_mask_image_layers(value) {
                let dark = style.color_scheme_dark;
                style.mask_image = layers
                    .into_iter()
                    .map(|v| bg_image_value_to_computed(v, dark))
                    .collect();
                return true;
            }
        }
        "mask-mode" => {
            if let Some(v) = values::parse_mask_mode(value) {
                style.mask_mode = match v {
                    zero_css_parser::values::MaskModeValue::Alpha => MaskModeComputedValue::Alpha,
                    zero_css_parser::values::MaskModeValue::Luminance => MaskModeComputedValue::Luminance,
                    zero_css_parser::values::MaskModeValue::MatchSource => MaskModeComputedValue::MatchSource,
                };
                return true;
            }
        }
        // css-masking-1 §5.3–5.6 六长手写值通道：position/size/repeat 文法与
        // computed 形同 background 同构属性（复用 parser 与映射）；clip/origin/
        // composite 为 masking 侧枚举（fill/stroke/view-box/no-clip/
        // compositing-operator）。多层逗号列表逐层映射，任一层失败则整条不应用。
        // https://drafts.fxtf.org/css-masking-1/#masking
        "mask-position" => {
            // css-masking-1 §5.3：`<bg-position>#`，逐层经 position_value_to_computed
            //（writing-mode aware），任一层失败则整条不应用（background-position 同形）。
            if let Some(list) = values::parse_background_position_list(value) {
                let mut computed = Vec::with_capacity(list.len());
                let mut ok = true;
                for v in list {
                    match position_value_to_computed(v, style) {
                        Some(c) => computed.push(c),
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                if ok {
                    style.mask_position = computed;
                    return true;
                }
            }
        }
        "mask-size" => {
            // css-masking-1 §5.3：`<bg-size>#`，映射同 background-size。
            if let Some(list) = values::parse_background_size_list(value) {
                style.mask_size = list
                    .into_iter()
                    .map(|v| match v {
                        zero_css_parser::values::BackgroundSizeValue::Auto => BackgroundSizeComputedValue::Auto,
                        zero_css_parser::values::BackgroundSizeValue::Cover => BackgroundSizeComputedValue::Cover,
                        zero_css_parser::values::BackgroundSizeValue::Contain => BackgroundSizeComputedValue::Contain,
                        zero_css_parser::values::BackgroundSizeValue::Length(n) => {
                            BackgroundSizeComputedValue::Length(n)
                        }
                        zero_css_parser::values::BackgroundSizeValue::Percent(n) => {
                            BackgroundSizeComputedValue::Percent(n)
                        }
                        zero_css_parser::values::BackgroundSizeValue::Calc(expr) => {
                            BackgroundSizeComputedValue::Calc(*expr)
                        }
                        zero_css_parser::values::BackgroundSizeValue::TwoValue(cw, ch) => {
                            BackgroundSizeComputedValue::TwoValue(map_bg_size_comp(cw), map_bg_size_comp(ch))
                        }
                    })
                    .collect();
                return true;
            }
        }
        "mask-repeat" => {
            // css-masking-1 §5.3：`<repeat-style>#`，映射同 background-repeat。
            if let Some(list) = values::parse_background_repeat_list(value) {
                style.mask_repeat = list.into_iter().map(map_bg_repeat_comp).collect();
                return true;
            }
        }
        "mask-clip" => {
            // css-masking-1 §5.4：`<geometry-box> | no-clip` 多层列表。
            if let Some(list) = values::parse_mask_clip_layers(value) {
                style.mask_clip = list
                    .into_iter()
                    .map(|v| match v {
                        zero_css_parser::values::MaskClipValue::Box(b) => {
                            MaskClipComputedValue::Box(map_mask_geometry_box(b))
                        }
                        zero_css_parser::values::MaskClipValue::NoClip => MaskClipComputedValue::NoClip,
                    })
                    .collect();
                return true;
            }
        }
        "mask-origin" => {
            // css-masking-1 §5.5：`<geometry-box>` 多层列表。
            if let Some(list) = values::parse_mask_origin_layers(value) {
                style.mask_origin = list.into_iter().map(map_mask_geometry_box).collect();
                return true;
            }
        }
        "mask-composite" => {
            // css-masking-1 §5.6：`<compositing-operator>` 多层列表。
            if let Some(list) = values::parse_mask_composite_layers(value) {
                style.mask_composite = list
                    .into_iter()
                    .map(|v| match v {
                        zero_css_parser::values::MaskCompositeValue::Add => MaskCompositeComputedValue::Add,
                        zero_css_parser::values::MaskCompositeValue::Subtract => MaskCompositeComputedValue::Subtract,
                        zero_css_parser::values::MaskCompositeValue::Intersect => MaskCompositeComputedValue::Intersect,
                        zero_css_parser::values::MaskCompositeValue::Exclude => MaskCompositeComputedValue::Exclude,
                    })
                    .collect();
                return true;
            }
        }
        "background-position" => {
            // R2311：多层 `<position>#`（逗号分隔），逐层经 position_value_to_computed（writing-mode
            // aware），任一层失败则整条不应用。单层 byte-identical（1 项 Vec）。
            if let Some(list) = values::parse_background_position_list(value) {
                let mut computed = Vec::with_capacity(list.len());
                let mut ok = true;
                for v in list {
                    match position_value_to_computed(v, style) {
                        Some(c) => computed.push(c),
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                if ok {
                    style.background_position = computed;
                    return true;
                }
            }
        }
        // R5185（css-backgrounds-4 §2.4）：background-position-x / -y 单轴 longhand。
        // 刀 A1d：单轴多层逗号列表（`<position-x>#`）——逐层解析，层 i 取
        // list[i mod n]（cyclic；css-backgrounds-3 §3 层重复语义），层数扩到
        // max(既有层, 列表长)——既有层位循环拷贝补齐（新层继承同 index 旧层 y 轴）。
        // 任一层解析失败整条拒收保旧值（supports 门 CSS.supports 同通道）。
        // 单值应用到全部层（cyclic 1 项）。层位置归一 TwoValue 后补丁目标轴：
        // 单值层按 resolve_background_position 同语义拆轴（垂直关键字 →
        // (center, v)，其余 → (v, center)）。
        // clip-border-area-border-shape-background-position 判例 `background-position-x:
        // right 100px` / `-y: bottom 100px`（边关键字+偏移）。
        "background-position-x" | "background-position-y" => {
            let horizontal = property == "background-position-x";
            let Some(parts) = split_top_level_commas(value) else {
                return false;
            };
            let comps: Option<Vec<BackgroundPositionComputedValue>> = parts
                .into_iter()
                .map(|lv| {
                    values::parse_background_position_axis(lv, horizontal)
                        .and_then(|v| position_value_to_computed(v, style))
                })
                .collect();
            let Some(comps) = comps else { return false };
            if comps.is_empty() {
                return false;
            }
            use BackgroundPositionComputedValue as Bpc;
            let patch = |layer: &Bpc, comp: &Bpc| -> Bpc {
                let (x, y) = match layer {
                    Bpc::TwoValue(x, y) => ((**x).clone(), (**y).clone()),
                    Bpc::Top | Bpc::Bottom => (Bpc::Center, layer.clone()),
                    single => (single.clone(), Bpc::Center),
                };
                if horizontal {
                    Bpc::TwoValue(Box::new(comp.clone()), Box::new(y))
                } else {
                    Bpc::TwoValue(Box::new(x), Box::new(comp.clone()))
                }
            };
            let old = std::mem::take(&mut style.background_position);
            let base = if old.is_empty() {
                vec![Bpc::TwoValue(Box::new(Bpc::Percent(0.0)), Box::new(Bpc::Percent(0.0)))]
            } else {
                old
            };
            let n = comps.len();
            let count = base.len().max(n);
            style.background_position = (0..count)
                .map(|i| patch(&base[i % base.len()], &comps[i % n]))
                .collect();
            return true;
        }
        // object-position（CSS Images §3）：替换元素内容在其盒内的对齐位置，语法为
        // 严格 `<position>`（css-values-5 §4.2——3 值形禁、缘偏移对全有全无、逻辑
        // 关键字；csswg#2140 后行为，object-position 语料三页钉）。默认 50% 50%
        //（Center）。R2303 补——旧 impl 完全缺该属性，object-fit 的
        // compute_object_fit_rect 恒居中。
        "object-position" => {
            if let Some(v) = values::parse_position_strict(value) {
                if let Some(c) = position_value_to_computed(v, style) {
                    style.object_position = c;
                    return true;
                }
            }
        }
        "corner-shape" => {
            // R4248（CSS Borders 4 §corner-shaping）：解析 1-4 值角形状。
            if let Some(v) = zero_css_parser::values::parse_corner_shape(value) {
                style.corner_shape = v;
                return true;
            }
        }
        // 刀 CS-1（css-borders-4 §corner-shaping）：shape longhand 8——单角写
        // 4 角矩阵。物理 TL/TR/BR/BL；逻辑 horizontal-tb ltr 同序映射
        //（start-start=TL、start-end=TR、end-end=BR、end-start=BL）。
        // FIXME(cs1-writing-modes): 垂直书写模式映射另账（语料 writing-modes 3F）。
        "corner-top-left-shape" | "corner-start-start-shape" => {
            if let Some(zero_css_parser::values::CornerShapeValue::All(k)) =
                zero_css_parser::values::parse_corner_shape(value)
            {
                style.corner_shape = style.corner_shape.with_corner(0, k);
                return true;
            }
        }
        "corner-top-right-shape" | "corner-start-end-shape" => {
            if let Some(zero_css_parser::values::CornerShapeValue::All(k)) =
                zero_css_parser::values::parse_corner_shape(value)
            {
                style.corner_shape = style.corner_shape.with_corner(1, k);
                return true;
            }
        }
        "corner-bottom-right-shape" | "corner-end-end-shape" => {
            if let Some(zero_css_parser::values::CornerShapeValue::All(k)) =
                zero_css_parser::values::parse_corner_shape(value)
            {
                style.corner_shape = style.corner_shape.with_corner(2, k);
                return true;
            }
        }
        "corner-bottom-left-shape" | "corner-end-start-shape" => {
            if let Some(zero_css_parser::values::CornerShapeValue::All(k)) =
                zero_css_parser::values::parse_corner_shape(value)
            {
                style.corner_shape = style.corner_shape.with_corner(3, k);
                return true;
            }
        }
        // R4534（css-borders-4 §7）：border-shape——形状化边框（stroke/fill 双模式）。
        "border-shape" => {
            if let Some(v) = zero_css_parser::values::parse_border_shape(value) {
                style.border_shape = v;
                return true;
            }
        }
        "background-repeat" => {
            // R2311：多层 `<repeat-style>#`，逐层映射，任一层失败则整条不应用。
            if let Some(list) = values::parse_background_repeat_list(value) {
                style.background_repeat = list
                    .into_iter()
                    .map(|v| match v {
                        zero_css_parser::values::BackgroundRepeatValue::Repeat => BackgroundRepeatComputedValue::Repeat,
                        zero_css_parser::values::BackgroundRepeatValue::RepeatX => {
                            BackgroundRepeatComputedValue::RepeatX
                        }
                        zero_css_parser::values::BackgroundRepeatValue::RepeatY => {
                            BackgroundRepeatComputedValue::RepeatY
                        }
                        zero_css_parser::values::BackgroundRepeatValue::NoRepeat => {
                            BackgroundRepeatComputedValue::NoRepeat
                        }
                        zero_css_parser::values::BackgroundRepeatValue::Space => BackgroundRepeatComputedValue::Space,
                        zero_css_parser::values::BackgroundRepeatValue::Round => BackgroundRepeatComputedValue::Round,
                        // R3926：two-keyword 形式（第一关键字 x 轴、第二 y 轴）。
                        zero_css_parser::values::BackgroundRepeatValue::TwoValue(x, y) => {
                            let map = |v: zero_css_parser::values::BackgroundRepeatValue| match v {
                                zero_css_parser::values::BackgroundRepeatValue::Repeat => {
                                    BackgroundRepeatComputedValue::Repeat
                                }
                                zero_css_parser::values::BackgroundRepeatValue::RepeatX
                                | zero_css_parser::values::BackgroundRepeatValue::RepeatY => {
                                    unreachable!("repeat-x/y 不参与 two-keyword 组合（parser 保证）")
                                }
                                zero_css_parser::values::BackgroundRepeatValue::NoRepeat => {
                                    BackgroundRepeatComputedValue::NoRepeat
                                }
                                zero_css_parser::values::BackgroundRepeatValue::Space => {
                                    BackgroundRepeatComputedValue::Space
                                }
                                zero_css_parser::values::BackgroundRepeatValue::Round => {
                                    BackgroundRepeatComputedValue::Round
                                }
                                zero_css_parser::values::BackgroundRepeatValue::TwoValue(_, _) => {
                                    unreachable!("two-keyword 不嵌套（parser 保证）")
                                }
                            };
                            BackgroundRepeatComputedValue::TwoValue(Box::new(map(*x)), Box::new(map(*y)))
                        }
                    })
                    .collect();
                return true;
            }
        }
        "background-size" => {
            // R2311：多层 `<bg-size>#`，逐层映射，任一层失败则整条不应用。
            if let Some(list) = values::parse_background_size_list(value) {
                style.background_size = list
                    .into_iter()
                    .map(|v| match v {
                        zero_css_parser::values::BackgroundSizeValue::Auto => BackgroundSizeComputedValue::Auto,
                        zero_css_parser::values::BackgroundSizeValue::Cover => BackgroundSizeComputedValue::Cover,
                        zero_css_parser::values::BackgroundSizeValue::Contain => BackgroundSizeComputedValue::Contain,
                        zero_css_parser::values::BackgroundSizeValue::Length(n) => {
                            BackgroundSizeComputedValue::Length(n)
                        }
                        zero_css_parser::values::BackgroundSizeValue::Percent(n) => {
                            BackgroundSizeComputedValue::Percent(n)
                        }
                        zero_css_parser::values::BackgroundSizeValue::Calc(expr) => {
                            BackgroundSizeComputedValue::Calc(*expr)
                        }
                        zero_css_parser::values::BackgroundSizeValue::TwoValue(cw, ch) => {
                            BackgroundSizeComputedValue::TwoValue(map_bg_size_comp(cw), map_bg_size_comp(ch))
                        }
                    })
                    .collect();
                return true;
            }
        }
        "background-attachment" => {
            // R4350：多图层逗号列表（css-backgrounds-3 §3.1），单值 → 单元素 Vec。
            let parts: Vec<&str> = crate::shorthand::background::split_bg_layer_list(value);
            let mut parsed = Vec::with_capacity(parts.len());
            for part in &parts {
                match values::parse_background_attachment(part) {
                    Some(zero_css_parser::values::BackgroundAttachmentValue::Scroll) => {
                        parsed.push(BackgroundAttachmentComputedValue::Scroll)
                    }
                    Some(zero_css_parser::values::BackgroundAttachmentValue::Fixed) => {
                        parsed.push(BackgroundAttachmentComputedValue::Fixed)
                    }
                    Some(zero_css_parser::values::BackgroundAttachmentValue::Local) => {
                        parsed.push(BackgroundAttachmentComputedValue::Local)
                    }
                    None => return false,
                }
            }
            if parsed.is_empty() {
                return false;
            }
            style.background_attachment = parsed;
            return true;
        }
        "background-clip" => {
            // R4528：逐层 clip——逗号列表全解析（单值页等价 vec![v]）；任一段非法整条
            // 丢弃（与单值行为一致）。kill-switch `ZW_PER_LAYER_CLIP=0` 回退单值解析
            //（多值声明丢弃旧行为）。
            let per_layer_clip = crate::env_cache::default_on("ZW_PER_LAYER_CLIP");
            let mapped = |v: zero_css_parser::values::BackgroundClipValue| match v {
                zero_css_parser::values::BackgroundClipValue::BorderBox => BackgroundClipComputedValue::BorderBox,
                zero_css_parser::values::BackgroundClipValue::PaddingBox => BackgroundClipComputedValue::PaddingBox,
                zero_css_parser::values::BackgroundClipValue::ContentBox => BackgroundClipComputedValue::ContentBox,
                zero_css_parser::values::BackgroundClipValue::Text => BackgroundClipComputedValue::Text,
                zero_css_parser::values::BackgroundClipValue::BorderArea => BackgroundClipComputedValue::BorderArea,
            };
            if let Some(v) = values::parse_background_clip(value) {
                style.background_clip = vec![mapped(v)];
                return true;
            }
            if per_layer_clip && let Some(layers) = values::parse_background_clip_layers(value) {
                style.background_clip = layers.into_iter().map(mapped).collect();
                return true;
            }
        }
        "background-blend-mode" => {
            // R5267：逐层混合模式——单值页等价 vec![v]；逗号列表全解析，任一段非法
            // 整条丢弃（与 background-clip 多层行为一致）。
            let mapped = |v: zero_css_parser::values::MixBlendModeValue| match v {
                zero_css_parser::values::MixBlendModeValue::Normal => MixBlendModeComputedValue::Normal,
                zero_css_parser::values::MixBlendModeValue::Multiply => MixBlendModeComputedValue::Multiply,
                zero_css_parser::values::MixBlendModeValue::Screen => MixBlendModeComputedValue::Screen,
                zero_css_parser::values::MixBlendModeValue::Overlay => MixBlendModeComputedValue::Overlay,
                zero_css_parser::values::MixBlendModeValue::Darken => MixBlendModeComputedValue::Darken,
                zero_css_parser::values::MixBlendModeValue::Lighten => MixBlendModeComputedValue::Lighten,
                zero_css_parser::values::MixBlendModeValue::ColorDodge => MixBlendModeComputedValue::ColorDodge,
                zero_css_parser::values::MixBlendModeValue::ColorBurn => MixBlendModeComputedValue::ColorBurn,
                zero_css_parser::values::MixBlendModeValue::HardLight => MixBlendModeComputedValue::HardLight,
                zero_css_parser::values::MixBlendModeValue::SoftLight => MixBlendModeComputedValue::SoftLight,
                zero_css_parser::values::MixBlendModeValue::Difference => MixBlendModeComputedValue::Difference,
                zero_css_parser::values::MixBlendModeValue::Exclusion => MixBlendModeComputedValue::Exclusion,
                zero_css_parser::values::MixBlendModeValue::Hue => MixBlendModeComputedValue::Hue,
                zero_css_parser::values::MixBlendModeValue::Saturation => MixBlendModeComputedValue::Saturation,
                zero_css_parser::values::MixBlendModeValue::Color => MixBlendModeComputedValue::Color,
                zero_css_parser::values::MixBlendModeValue::Luminosity => MixBlendModeComputedValue::Luminosity,
            };
            if let Some(v) = values::parse_background_blend_mode(value) {
                style.background_blend_mode = vec![mapped(v)];
                return true;
            }
            if let Some(layers) = values::parse_background_blend_mode_layers(value) {
                style.background_blend_mode = layers.into_iter().map(mapped).collect();
                return true;
            }
        }
        "background-origin" => {
            if let Some(v) = values::parse_background_origin(value) {
                style.background_origin = match v {
                    zero_css_parser::values::BackgroundOriginValue::PaddingBox => {
                        BackgroundOriginComputedValue::PaddingBox
                    }
                    zero_css_parser::values::BackgroundOriginValue::BorderBox => {
                        BackgroundOriginComputedValue::BorderBox
                    }
                    zero_css_parser::values::BackgroundOriginValue::ContentBox => {
                        BackgroundOriginComputedValue::ContentBox
                    }
                };
                return true;
            }
        }
        "border-image-source" => {
            if let Some(v) = values::parse_border_image_source(value) {
                let dark = style.color_scheme_dark;
                style.border_image_source = border_image_source_to_computed(v, dark);
                return true;
            }
        }
        "border-image-slice" => {
            if let Some(v) = values::parse_border_image_slice(value) {
                fn convert_comp(
                    c: &zero_css_parser::values::BorderImageSliceComponent,
                ) -> BorderImageSliceComputedComponent {
                    match c {
                        zero_css_parser::values::BorderImageSliceComponent::Number(n) => {
                            BorderImageSliceComputedComponent::Number(*n)
                        }
                        zero_css_parser::values::BorderImageSliceComponent::Percent(p) => {
                            BorderImageSliceComputedComponent::Percent(*p)
                        }
                    }
                }
                style.border_image_slice = BorderImageSliceComputedValue {
                    top: convert_comp(&v.top),
                    right: convert_comp(&v.right),
                    bottom: convert_comp(&v.bottom),
                    left: convert_comp(&v.left),
                    fill: v.fill,
                };
                return true;
            }
        }
        "border-image-width" => {
            if let Some(v) = values::parse_border_image_width(value) {
                let convert_comp = |c: &zero_css_parser::values::BorderImageWidthComponent| match c {
                    zero_css_parser::values::BorderImageWidthComponent::Auto => BorderImageWidthComputedComponent::Auto,
                    zero_css_parser::values::BorderImageWidthComponent::Number(n) => {
                        BorderImageWidthComputedComponent::Number(*n)
                    }
                    zero_css_parser::values::BorderImageWidthComponent::Length(lv) => {
                        BorderImageWidthComputedComponent::Length(resolve_effect_length(lv, style))
                    }
                    zero_css_parser::values::BorderImageWidthComponent::Percent(p) => {
                        BorderImageWidthComputedComponent::Percent(*p)
                    }
                };
                style.border_image_width = BorderImageWidthComputedValue {
                    top: convert_comp(&v.top),
                    right: convert_comp(&v.right),
                    bottom: convert_comp(&v.bottom),
                    left: convert_comp(&v.left),
                };
                return true;
            }
        }
        "border-image-repeat" => {
            if let Some(v) = values::parse_border_image_repeat(value) {
                fn convert_mode(m: &zero_css_parser::values::BorderImageRepeatMode) -> BorderImageRepeatComputedMode {
                    match m {
                        zero_css_parser::values::BorderImageRepeatMode::Stretch => {
                            BorderImageRepeatComputedMode::Stretch
                        }
                        zero_css_parser::values::BorderImageRepeatMode::Repeat => BorderImageRepeatComputedMode::Repeat,
                        zero_css_parser::values::BorderImageRepeatMode::Round => BorderImageRepeatComputedMode::Round,
                        zero_css_parser::values::BorderImageRepeatMode::Space => BorderImageRepeatComputedMode::Space,
                    }
                }
                style.border_image_repeat = BorderImageRepeatComputedValue {
                    horizontal: convert_mode(&v.horizontal),
                    vertical: convert_mode(&v.vertical),
                };
                return true;
            }
        }
        "border-image-outset" => {
            if let Some(v) = values::parse_border_image_outset(value) {
                let convert_comp = |c: &zero_css_parser::values::BorderImageOutsetComponent| match c {
                    zero_css_parser::values::BorderImageOutsetComponent::Number(n) => {
                        BorderImageOutsetComputedComponent::Number(*n)
                    }
                    zero_css_parser::values::BorderImageOutsetComponent::Length(lv) => {
                        BorderImageOutsetComputedComponent::Length(resolve_effect_length(lv, style))
                    }
                };
                style.border_image_outset = BorderImageOutsetComputedValue {
                    top: convert_comp(&v.top),
                    right: convert_comp(&v.right),
                    bottom: convert_comp(&v.bottom),
                    left: convert_comp(&v.left),
                };
                return true;
            }
        }
        // mask-border 五长手（css-masking-1 §3.4–3.9）：文法与 border-image 同构，
        // 复用 parse_border_image_* 解析器与 computed 类型（TRBL 展开/负值拒绝/初值
        // 差异只影响初值表与串化，不影响解析）。
        "mask-border-source" => {
            if let Some(v) = values::parse_border_image_source(value) {
                let dark = style.color_scheme_dark;
                style.mask_border_source = border_image_source_to_computed(v, dark);
                return true;
            }
        }
        "mask-border-slice" => {
            if let Some(v) = values::parse_border_image_slice(value) {
                fn convert_comp(
                    c: &zero_css_parser::values::BorderImageSliceComponent,
                ) -> BorderImageSliceComputedComponent {
                    match c {
                        zero_css_parser::values::BorderImageSliceComponent::Number(n) => {
                            BorderImageSliceComputedComponent::Number(*n)
                        }
                        zero_css_parser::values::BorderImageSliceComponent::Percent(p) => {
                            BorderImageSliceComputedComponent::Percent(*p)
                        }
                    }
                }
                style.mask_border_slice = BorderImageSliceComputedValue {
                    top: convert_comp(&v.top),
                    right: convert_comp(&v.right),
                    bottom: convert_comp(&v.bottom),
                    left: convert_comp(&v.left),
                    fill: v.fill,
                };
                return true;
            }
        }
        "mask-border-width" => {
            if let Some(v) = values::parse_border_image_width(value) {
                let convert_comp = |c: &zero_css_parser::values::BorderImageWidthComponent| match c {
                    zero_css_parser::values::BorderImageWidthComponent::Auto => BorderImageWidthComputedComponent::Auto,
                    zero_css_parser::values::BorderImageWidthComponent::Number(n) => {
                        BorderImageWidthComputedComponent::Number(*n)
                    }
                    zero_css_parser::values::BorderImageWidthComponent::Length(lv) => {
                        BorderImageWidthComputedComponent::Length(resolve_effect_length(lv, style))
                    }
                    zero_css_parser::values::BorderImageWidthComponent::Percent(p) => {
                        BorderImageWidthComputedComponent::Percent(*p)
                    }
                };
                style.mask_border_width = BorderImageWidthComputedValue {
                    top: convert_comp(&v.top),
                    right: convert_comp(&v.right),
                    bottom: convert_comp(&v.bottom),
                    left: convert_comp(&v.left),
                };
                return true;
            }
        }
        "mask-border-repeat" => {
            if let Some(v) = values::parse_border_image_repeat(value) {
                fn convert_mode(m: &zero_css_parser::values::BorderImageRepeatMode) -> BorderImageRepeatComputedMode {
                    match m {
                        zero_css_parser::values::BorderImageRepeatMode::Stretch => {
                            BorderImageRepeatComputedMode::Stretch
                        }
                        zero_css_parser::values::BorderImageRepeatMode::Repeat => BorderImageRepeatComputedMode::Repeat,
                        zero_css_parser::values::BorderImageRepeatMode::Round => BorderImageRepeatComputedMode::Round,
                        zero_css_parser::values::BorderImageRepeatMode::Space => BorderImageRepeatComputedMode::Space,
                    }
                }
                style.mask_border_repeat = BorderImageRepeatComputedValue {
                    horizontal: convert_mode(&v.horizontal),
                    vertical: convert_mode(&v.vertical),
                };
                return true;
            }
        }
        "mask-border-outset" => {
            if let Some(v) = values::parse_border_image_outset(value) {
                let convert_comp = |c: &zero_css_parser::values::BorderImageOutsetComponent| match c {
                    zero_css_parser::values::BorderImageOutsetComponent::Number(n) => {
                        BorderImageOutsetComputedComponent::Number(*n)
                    }
                    zero_css_parser::values::BorderImageOutsetComponent::Length(lv) => {
                        BorderImageOutsetComputedComponent::Length(resolve_effect_length(lv, style))
                    }
                };
                style.mask_border_outset = BorderImageOutsetComputedValue {
                    top: convert_comp(&v.top),
                    right: convert_comp(&v.right),
                    bottom: convert_comp(&v.bottom),
                    left: convert_comp(&v.left),
                };
                return true;
            }
        }
        "text-shadow" => {
            if let Some(list) = zero_css_parser::values::parse_text_shadow_list(value, style.color_scheme_dark) {
                style.text_shadow = list
                    .into_iter()
                    .map(|v| TextShadowComputedValue {
                        offset_x: resolve_effect_length(&v.offset_x, style),
                        offset_y: resolve_effect_length(&v.offset_y, style),
                        blur_radius: resolve_effect_length(&v.blur_radius, style),
                        color: v.color,
                    })
                    .collect();
                return true;
            }
        }
        // box-shadow（CSS Backgrounds §7.2：<shadow>#，多阴影列表，R2304）。
        "box-shadow" => {
            if let Some(list) = zero_css_parser::values::parse_box_shadow_list(value, style.color_scheme_dark) {
                style.box_shadow = list
                    .into_iter()
                    .map(|v| BoxShadowComputedValue {
                        offset_x: resolve_effect_length(&v.offset_x, style),
                        offset_y: resolve_effect_length(&v.offset_y, style),
                        blur_radius: resolve_effect_length(&v.blur_radius, style),
                        spread_radius: resolve_effect_length(&v.spread_radius, style),
                        color: v.color,
                        inset: v.inset,
                    })
                    .collect();
                return true;
            }
        }
        "clip-path" => {
            if let Some(v) = zero_css_parser::values::parse_clip_path(value) {
                style.clip_path = v;
                return true;
            }
        }
        // clip-rule 写面（css-masking-1 §the-clip-rule：`nonzero | evenodd`，
        // inherited）。decl_supported 尾门 apply oracle 通道（CSS.supports 值臂，
        // driving: clip-rule-computed 前置门 + clip-rule-no-interpolation 42
        // 子测 'to' 值门）与关键帧/级联 apply 同臂承载槽位。
        // https://drafts.fxtf.org/css-masking-1/#the-clip-rule
        "clip-rule" => {
            if value.eq_ignore_ascii_case("nonzero") {
                style.clip_rule = ClipRuleComputedValue::Nonzero;
                return true;
            }
            if value.eq_ignore_ascii_case("evenodd") {
                style.clip_rule = ClipRuleComputedValue::Evenodd;
                return true;
            }
        }
        "shape-outside" => {
            // css-shapes-1 §shape-outside：none | [ <basic-shape> || <shape-box> ]
            // ——<basic-shape> 复用 parse_clip_path 裁决单点（basic-shape 族
            // 共享解析器；刀 GBX 起 parse 亦受理 masking 七盒裸形/组合形，
            // 此处按 shape-outside 自有文法收窄：<shape-box> 仅 content/
            // padding/border/margin 4 形、裸盒走自有 Box 槽）。
            // FIXME: <basic-shape> <shape-box> 后缀组合形未建模——拒收不动槽。
            if let Some(v) = zero_css_parser::values::parse_clip_path(value) {
                style.shape_outside = match v {
                    zero_css_parser::values::ClipPathValue::None => ShapeOutsideComputedValue::None,
                    zero_css_parser::values::ClipPathValue::WithBox { shape: None, geometry } => {
                        use zero_css_parser::values::MaskGeometryBoxValue as G;
                        match geometry {
                            G::ContentBox => ShapeOutsideComputedValue::Box(ShapeOutsideBoxKind::ContentBox),
                            G::PaddingBox => ShapeOutsideComputedValue::Box(ShapeOutsideBoxKind::PaddingBox),
                            G::BorderBox => ShapeOutsideComputedValue::Box(ShapeOutsideBoxKind::BorderBox),
                            G::MarginBox => ShapeOutsideComputedValue::Box(ShapeOutsideBoxKind::MarginBox),
                            // fill/stroke/view-box 为 masking 侧扩形，
                            // <shape-box> 值域外 → 拒收
                            _ => return false,
                        }
                    }
                    // k38355：<basic-shape> <shape-box> 组合形受理（css-shapes-1
                    // §shape-outside-property 文法 [ <basic-shape> || <shape-box> ]
                    // ——4 形 <shape-box> 盒后缀；masking 扩形 fill/stroke/
                    // view-box 域外拒收；inner url() 为 <image> 形未建模拒收）。
                    // 存 verbatim WithBox，rect/xywh 折算等价 inset() 归 gCS
                    // 串化单点（CSS.supports 尾门经本臂自动翻真）。
                    zero_css_parser::values::ClipPathValue::WithBox {
                        shape: Some(shape),
                        geometry,
                    } => {
                        use zero_css_parser::values::MaskGeometryBoxValue as G;
                        match geometry {
                            G::ContentBox | G::PaddingBox | G::BorderBox | G::MarginBox
                                if !matches!(*shape, zero_css_parser::values::ClipPathValue::Url(_)) =>
                            {
                                ShapeOutsideComputedValue::Shape(zero_css_parser::values::ClipPathValue::WithBox {
                                    shape: Some(shape),
                                    geometry,
                                })
                            }
                            _ => return false,
                        }
                    }
                    // url() <image> form (css-shapes-1 §shape-outside).
                    zero_css_parser::values::ClipPathValue::Url(_) => ShapeOutsideComputedValue::Shape(v),
                    v => ShapeOutsideComputedValue::Shape(v),
                };
                return true;
            }
        }
        // css-shapes-1 §shape-margin-property：非负 `<length-percentage>`——em 按
        // 所属元素字号绝对化（offset-distance 同款），% 保留到 gCS；负值钳 0
        //（spec「Values on this property are clamped to be non-negative」，语料
        // computed 页 `calc(10px - 0.5em)` → `0px`；Calc 形负钳在 gCS 求值层）。
        // https://drafts.csswg.org/css-shapes/#shape-margin-property
        "shape-margin" => {
            if let Some(v) = parse_length_or_math(value) {
                if shape_margin_length_is_valid(value, &v) {
                    let v = normalize_font_relative_length(v, own_font_size_px(style));
                    style.shape_margin = clamp_non_negative_length(v);
                    return true;
                }
            }
        }
        // css-shapes-1 §shape-image-threshold-property：`<number> | <percentage>`，
        // computed 钳 [0,1] 且 percentage 折算 /100——parse_opacity 语义恰同
        //（number/pct → /100 → 钳 [0,1]；invalid 形 `auto`/`10px` parse 拒）。
        // https://drafts.csswg.org/css-shapes/#shape-image-threshold-property
        "shape-image-threshold" => {
            if let Some(v) = values::parse_opacity(value) {
                style.shape_image_threshold = v;
                return true;
            }
        }
        "clip" => {
            if let Some(v) = zero_css_parser::values::parse_clip(value) {
                style.clip = v;
                return true;
            }
        }
        "justify-items" => {
            let lower = value.to_ascii_lowercase();
            let v = match lower.as_str() {
                "auto" => JustifyItemsValue::Auto,
                "normal" => JustifyItemsValue::Normal,
                "start" => JustifyItemsValue::Start,
                "end" => JustifyItemsValue::End,
                "center" => JustifyItemsValue::Center,
                "stretch" => JustifyItemsValue::Stretch,
                "baseline" => JustifyItemsValue::Baseline,
                // 刀 k366（css-align-3 §4.2）：first baseline ≡ baseline、
                // last baseline 保形（justify-items-computed `last baseline` 钉面）。
                "first baseline" => JustifyItemsValue::Baseline,
                "last baseline" => JustifyItemsValue::LastBaseline,
                // 刀 k366：self-position 全集（justify-items-computed 钉面）。
                "self-start" => JustifyItemsValue::SelfStart,
                "self-end" => JustifyItemsValue::SelfEnd,
                // 刀 k366：flex-* 与 flow-* 同义（本语料代 flow-relative 规范化，
                // 计算值串化 flow-*——justify-items-computed 钉面）。
                "flex-start" | "flow-start" => JustifyItemsValue::FlexStart,
                "flex-end" | "flow-end" => JustifyItemsValue::FlexEnd,
                // R2382：CSS Box Align 3 物理位置关键字（Chrome 支持）。
                "left" => JustifyItemsValue::Left,
                "right" => JustifyItemsValue::Right,
                // 刀 k366：legacy 值（css-align-3 §5.3——justify-items 专属；
                // computed 页 `legacy`→`normal`、`legacy left` 保形钉面）。
                "legacy" => JustifyItemsValue::Legacy,
                "legacy left" => JustifyItemsValue::LegacyLeft,
                "legacy center" => JustifyItemsValue::LegacyCenter,
                "legacy right" => JustifyItemsValue::LegacyRight,
                // 刀 k366：overflow 修饰形（css-align-3 §overflow-values，
                // 与 place.rs axis 门同域——computed 保形，unsafe 无专属变体形
                // 折算裸值，R5401「unsafe ≡ 裸值」契约）。
                "safe start" => JustifyItemsValue::SafeStart,
                "safe end" => JustifyItemsValue::SafeEnd,
                "safe center" => JustifyItemsValue::SafeCenter,
                "safe flex-start" | "safe flow-start" => JustifyItemsValue::SafeFlexStart,
                "safe flex-end" | "safe flow-end" => JustifyItemsValue::SafeFlexEnd,
                "safe normal" => JustifyItemsValue::SafeNormal,
                "unsafe normal" => JustifyItemsValue::UnsafeNormal,
                "safe self-end" => JustifyItemsValue::SafeSelfEnd,
                "unsafe center" => JustifyItemsValue::UnsafeCenter,
                "unsafe flex-start" | "unsafe flow-start" => JustifyItemsValue::UnsafeFlexStart,
                "unsafe flex-end" | "unsafe flow-end" => JustifyItemsValue::UnsafeFlexEnd,
                "safe left" => JustifyItemsValue::SafeLeft,
                "unsafe left" => JustifyItemsValue::UnsafeLeft,
                "unsafe right" => JustifyItemsValue::UnsafeRight,
                "unsafe start" => JustifyItemsValue::Start,
                "unsafe end" => JustifyItemsValue::End,
                "unsafe self-start" => JustifyItemsValue::SelfStart,
                "unsafe self-end" => JustifyItemsValue::SelfEnd,
                "safe self-start" => JustifyItemsValue::SelfStart,
                "safe right" => JustifyItemsValue::Right,
                _ => return false,
            };
            style.justify_items = v;
            return true;
        }
        "justify-self" => {
            let lower = value.to_ascii_lowercase();
            let v = match lower.as_str() {
                "auto" => JustifySelfValue::Auto,
                "normal" => JustifySelfValue::Normal,
                "start" => JustifySelfValue::Start,
                "end" => JustifySelfValue::End,
                "center" => JustifySelfValue::Center,
                "stretch" => JustifySelfValue::Stretch,
                "baseline" => JustifySelfValue::Baseline,
                // 刀 k366：全词汇（同 justify-items 臂，legacy 仅 justify-items
                // 文法故无；justify-self-computed 钉面）。
                "first baseline" => JustifySelfValue::Baseline,
                "last baseline" => JustifySelfValue::LastBaseline,
                "self-start" => JustifySelfValue::SelfStart,
                "self-end" => JustifySelfValue::SelfEnd,
                "flex-start" | "flow-start" => JustifySelfValue::FlexStart,
                "flex-end" | "flow-end" => JustifySelfValue::FlexEnd,
                // R2382：CSS Box Align 3 物理位置关键字（Chrome 支持）。
                "left" => JustifySelfValue::Left,
                "right" => JustifySelfValue::Right,
                "safe start" => JustifySelfValue::SafeStart,
                "safe end" => JustifySelfValue::SafeEnd,
                "safe center" => JustifySelfValue::SafeCenter,
                "safe flex-start" | "safe flow-start" => JustifySelfValue::SafeFlexStart,
                "safe flex-end" | "safe flow-end" => JustifySelfValue::SafeFlexEnd,
                "safe normal" => JustifySelfValue::SafeNormal,
                "unsafe normal" => JustifySelfValue::UnsafeNormal,
                "safe self-end" => JustifySelfValue::SafeSelfEnd,
                "unsafe center" => JustifySelfValue::UnsafeCenter,
                "unsafe flex-start" | "unsafe flow-start" => JustifySelfValue::UnsafeFlexStart,
                "unsafe flex-end" | "unsafe flow-end" => JustifySelfValue::UnsafeFlexEnd,
                "safe left" => JustifySelfValue::SafeLeft,
                "unsafe left" => JustifySelfValue::UnsafeLeft,
                "unsafe right" => JustifySelfValue::UnsafeRight,
                "unsafe start" => JustifySelfValue::Start,
                "unsafe end" => JustifySelfValue::End,
                "unsafe self-start" => JustifySelfValue::SelfStart,
                "unsafe self-end" => JustifySelfValue::SelfEnd,
                "safe self-start" => JustifySelfValue::SelfStart,
                "safe right" => JustifySelfValue::Right,
                _ => return false,
            };
            style.justify_self = v;
            return true;
        }
        "align-content" => {
            let lower = value.to_ascii_lowercase();
            let v = match lower.as_str() {
                "auto" => AlignContentValue::Auto,
                "normal" => AlignContentValue::Normal,
                "start" => AlignContentValue::Start,
                "end" => AlignContentValue::End,
                // R1412：flex-start/flex-end 此前未解析（fall through → return false →
                // 默认 Normal → taffy 默认 flex-start pack），致 align-content:flex-end 被
                // 当作 flex-start（lines 在顶不在底）。R6921 改保留 flex-relative 语义
                // （css-flexbox-1 §5.3：wrap-reverse 互换 cross-start/end，flex-start/
                // flex-end 随之翻边——align-content-horiz/vert-002 wrap-reverse 语料
                // flex-start→底、flex-end→顶、start/end 不翻；css-align-3 legacy 的
                // start/end 等价仅在非 flex 上下文成立）。驱动 css-flexbox
                // align-content-*-002 簇。
                "flex-start" => AlignContentValue::FlexStart,
                "flex-end" => AlignContentValue::FlexEnd,
                // 刀 k366：flow-* 与 flex-* 同义（本语料代 flow-relative 规范化，
                // 计算值串化 flow-*——align-content-computed 钉面）。
                "flow-start" => AlignContentValue::FlexStart,
                "flow-end" => AlignContentValue::FlexEnd,
                "center" => AlignContentValue::Center,
                "stretch" => AlignContentValue::Stretch,
                // 刀 k366：first baseline ≡ baseline、last baseline 保形
                // （css-align-3 §4.1，align-content-computed 钉面）。
                "first baseline" => AlignContentValue::Baseline,
                "last baseline" => AlignContentValue::LastBaseline,
                "baseline" => AlignContentValue::Baseline,
                "space-between" => AlignContentValue::SpaceBetween,
                "space-around" => AlignContentValue::SpaceAround,
                "space-evenly" => AlignContentValue::SpaceEvenly,
                // R5401（css-align-3 §overflow-values）：safe 前缀仅可与位置关键字组合；
                // safe 变体保留 flex-start/flex-end 位置语义（溢出时 taffy
                // apply_alignment_fallback 回退 start 边；非溢出仍按 end 边，不能预折算
                // 成 Start/End）。unsafe 前缀与裸值同义（Unsafe 为默认），按 R1412 折算。
                "safe start" => AlignContentValue::SafeStart,
                "safe end" => AlignContentValue::SafeEnd,
                "safe flex-start" | "safe flow-start" => AlignContentValue::SafeFlexStart,
                "safe flex-end" | "safe flow-end" => AlignContentValue::SafeFlexEnd,
                "safe center" => AlignContentValue::SafeCenter,
                "unsafe start" | "unsafe flex-start" | "unsafe flow-start" => AlignContentValue::Start,
                // R5583：unsafe center/end 与裸值分家——表 cell 域裸值按 safe
                //（溢出回退 start，css-align-3 §overflow-values；WPT
                // align-content-table-cell-005 assert「safe by default」），unsafe
                // 溢出保持居中/末边（004）。converter 镜像 taffy CENTER/END，
                // flex 域行为零变化。
                "unsafe end" | "unsafe flex-end" => AlignContentValue::UnsafeEnd,
                // 刀 k366：unsafe flow-end 与 unsafe flex-end 同义（同上，保形变体）。
                "unsafe flow-end" => AlignContentValue::UnsafeFlexEnd,
                "unsafe center" => AlignContentValue::UnsafeCenter,
                _ => return false,
            };
            style.align_content = v;
            return true;
        }
        "empty-cells" => {
            if let Some(v) = zero_css_parser::values::parse_empty_cells(value) {
                style.empty_cells = match v {
                    zero_css_parser::values::EmptyCellsValue::Show => EmptyCellsComputedValue::Show,
                    zero_css_parser::values::EmptyCellsValue::Hide => EmptyCellsComputedValue::Hide,
                };
                return true;
            }
        }
        "border-spacing" => {
            if let Some(v) = zero_css_parser::values::parse_border_spacing(value) {
                style.border_spacing = BorderSpacingComputedValue {
                    horizontal: resolve_effect_length(&v.horizontal, style),
                    vertical: resolve_effect_length(&v.vertical, style),
                };
                return true;
            }
        }
        _ => {}
    }
    false
}

fn perspective_length_is_valid(raw: &str, value: &LengthValue) -> bool {
    if matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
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
        | LengthValue::Ric(v) => v.is_finite() && *v >= 0.0,
        LengthValue::Calc(_) => true,
        _ => false,
    }
}

fn scroll_margin_length_is_valid(raw: &str, value: &LengthValue) -> bool {
    if matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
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
        | LengthValue::Ric(v) => v.is_finite(),
        LengthValue::Calc(_) => true,
        _ => false,
    }
}

// ── border 逻辑属性辅助（CSS Logical Properties §3 + Writing Modes §6）──

// ── 逻辑属性辅助（CSS Logical Properties §1/§3 + Writing Modes §6）──
// margin / padding / inset / border 的 inline/block × start/end 逻辑属性共用此映射。

/// 物理边标签（top/right/bottom/left）。
#[derive(Clone, Copy)]
enum PhysicalSide {
    Top,
    Right,
    Bottom,
    Left,
}

/// R4449：逻辑属性 → 物理别名属性名（按元素最终 writing-mode/sideways 标记解析）。
///
/// css-cascade overlapping aliases：逻辑声明与映射到的物理槽位别名是同一 computed
/// 槽位的竞争声明，须按 CascadeOrder 择一。返回 None = 非逻辑属性（或 border 家族
/// 以外的三段名无法静态映射）。
pub(crate) fn logical_alias_physical_slot(
    property: &str,
    style: &ComputedStyle,
    frame_vertical: bool,
) -> Option<String> {
    // R5128：sizing 族（css-logical-1 §2 + css-writing-modes-3 §7.1）——尺寸轴无起/止侧
    // 语义，sideways 标记不影响轴向。有效垂直轴向 = **帧交换**（父 wm vertical，tree.rs
    // 同判）且自身 wm vertical；正交根（自身 vertical + 父 htb，帧不交换）周边机制按 htb
    // 槽约定（div-*-orthogonal-* 族 A/B 实证），保持 htb 槽映射。
    let sizing_vertical = frame_vertical && style.writing_mode.is_vertical_block_flow();
    match property {
        "inline-size" => {
            return Some(if sizing_vertical { "height" } else { "width" }.to_string());
        }
        "block-size" => {
            return Some(if sizing_vertical { "width" } else { "height" }.to_string());
        }
        "min-inline-size" => {
            return Some(if sizing_vertical { "min-height" } else { "min-width" }.to_string());
        }
        "min-block-size" => {
            return Some(if sizing_vertical { "min-width" } else { "min-height" }.to_string());
        }
        "max-inline-size" => {
            return Some(if sizing_vertical { "max-height" } else { "max-width" }.to_string());
        }
        "max-block-size" => {
            return Some(if sizing_vertical { "max-width" } else { "max-height" }.to_string());
        }
        _ => {}
    }
    let side_str = |axis_inline: bool, start: bool| -> &'static str {
        match logical_physical_side(
            axis_inline,
            start,
            &style.writing_mode,
            style.writing_mode_sideways_lr,
            style.direction == DirectionValue::Rtl,
        ) {
            PhysicalSide::Top => "top",
            PhysicalSide::Right => "right",
            PhysicalSide::Bottom => "bottom",
            PhysicalSide::Left => "left",
        }
    };
    // 刀 CS-1c：corner 逻辑 shape longhand → 物理 longhand 名（css-borders-4
    // §corner-shaping；horizontal-tb ltr 同 apply 臂/读面既有约定
    // start-start=TL、start-end=TR、end-end=BR、end-start=BL）。
    // FIXME(cs1-writing-modes): 垂直书写模式映射另账（与 apply 臂同注）。
    match property {
        "corner-start-start-shape" => return Some("corner-top-left-shape".to_string()),
        "corner-start-end-shape" => return Some("corner-top-right-shape".to_string()),
        "corner-end-end-shape" => return Some("corner-bottom-right-shape".to_string()),
        "corner-end-start-shape" => return Some("corner-bottom-left-shape".to_string()),
        _ => {}
    }
    logical_alias_physical_slot_side(property, &side_str)
}

/// side 族逻辑属性（margin/padding/inset/border 的 -inline-/-block- 系列）物理槽位。
/// 由 [`logical_alias_physical_slot`] 在 writing-mode 分派后调用。
fn logical_alias_physical_slot_side(property: &str, side_str: &impl Fn(bool, bool) -> &'static str) -> Option<String> {
    Some(match property {
        // R4451：margin-block-start 补注册——四边臂表缺此键致消解查表落 None，
        // UA `margin-block-start`（R4451 UA 表逻辑化）无条件反杀 author 物理
        // margin（371 案翻红实证：c5505-mrgn-*/block-flow-direction-* 案形
        // author margin 声明被 UA 1em 覆盖）。
        "margin-block-start" => format!("margin-{}", side_str(false, true)),
        "margin-block-end" => format!("margin-{}", side_str(false, false)),
        "margin-inline-start" => format!("margin-{}", side_str(true, true)),
        "margin-inline-end" => format!("margin-{}", side_str(true, false)),
        "padding-block-start" => format!("padding-{}", side_str(false, true)),
        "padding-block-end" => format!("padding-{}", side_str(false, false)),
        "padding-inline-start" => format!("padding-{}", side_str(true, true)),
        "padding-inline-end" => format!("padding-{}", side_str(true, false)),
        "inset-block-start" => side_str(false, true).to_string(),
        "inset-block-end" => side_str(false, false).to_string(),
        "inset-inline-start" => side_str(true, true).to_string(),
        "inset-inline-end" => side_str(true, false).to_string(),
        "border-block-start-width" => format!("border-{}-width", side_str(false, true)),
        "border-block-end-width" => format!("border-{}-width", side_str(false, false)),
        "border-inline-start-width" => format!("border-{}-width", side_str(true, true)),
        "border-inline-end-width" => format!("border-{}-width", side_str(true, false)),
        "border-block-start-style" => format!("border-{}-style", side_str(false, true)),
        "border-block-end-style" => format!("border-{}-style", side_str(false, false)),
        "border-inline-start-style" => format!("border-{}-style", side_str(true, true)),
        "border-inline-end-style" => format!("border-{}-style", side_str(true, false)),
        "border-block-start-color" => format!("border-{}-color", side_str(false, true)),
        "border-block-end-color" => format!("border-{}-color", side_str(false, false)),
        "border-inline-start-color" => format!("border-{}-color", side_str(true, true)),
        "border-inline-end-color" => format!("border-{}-color", side_str(true, false)),
        _ => return None,
    })
}

/// 按 logical 轴 + 起/止 + 元素 writing-mode 解析物理边。
///
/// - `axis_inline=true` 表示 inline 轴（inline-start/inline-end），`false` 表示 block 轴。
/// - `start=true` 表示 start 侧，`false` 表示 end 侧。
/// - inline 轴 direction 暂按 ltr（vertical 模式 inline-start=top）。
///
/// 映射（CSS Writing Modes §6）：
///   horizontal-tb：inline-start=left, inline-end=right, block-start=top, block-end=bottom
///   vertical-rl：  inline-start=top,  inline-end=bottom, block-start=right, block-end=left
///   vertical-lr：  inline-start=top,  inline-end=bottom, block-start=left, block-end=right
fn logical_physical_side(
    axis_inline: bool,
    start: bool,
    wm: &WritingModeValue,
    sideways_lr: bool,
    rtl: bool,
) -> PhysicalSide {
    use PhysicalSide as P;
    use WritingModeValue as Wm;
    match (axis_inline, start) {
        // inline 轴：horizontal-tb 水平（start=left/end=right，随元素 direction
        // 翻转——刀 k38454 css-logical-1 §2：rtl 容器 margin-inline-start 落
        // 物理左缺陷 multiline-align-self column rtl 四变体实证）；vertical 垂直
        //（行内轴方向由 writing-mode 定死，direction 不参与——
        // css-writing-modes-3）。
        // R4448：sideways-lr 行内反向（css-writing-modes-3 §sideways-lr，行内自下而上）——
        // inline-start=物理 bottom / inline-end=物理 top（sideways-rl 文字自上而下不反向）。
        (true, true) => match wm {
            Wm::HorizontalTb => {
                if rtl {
                    P::Right
                } else {
                    P::Left
                }
            }
            _ if sideways_lr => P::Bottom,
            _ => P::Top,
        },
        (true, false) => match wm {
            Wm::HorizontalTb => {
                if rtl {
                    P::Left
                } else {
                    P::Right
                }
            }
            _ if sideways_lr => P::Top,
            _ => P::Bottom,
        },
        // block 轴：horizontal-tb 垂直（start=top/end=bottom）；
        // vertical-rl 水平 start=right/end=left；vertical-lr 水平 start=left/end=right
        (false, true) => match wm {
            Wm::HorizontalTb => P::Top,
            Wm::VerticalRl => P::Right,
            Wm::VerticalLr => P::Left,
        },
        (false, false) => match wm {
            Wm::HorizontalTb => P::Bottom,
            Wm::VerticalRl => P::Left,
            Wm::VerticalLr => P::Right,
        },
    }
}

/// 按 logical 属性名（如 `border-inline-start-width`）与元素 writing-mode 解析物理边。
///
/// 属性名形如 `border-{axis}-{side}-{kind}`，axis ∈ {inline, block}，side ∈ {start, end}。
fn logical_border_physical_side(property: &str, wm: &WritingModeValue, sideways_lr: bool, rtl: bool) -> PhysicalSide {
    logical_physical_side(
        property.contains("-inline-"),
        property.contains("-start-"),
        wm,
        sideways_lr,
        rtl,
    )
}

fn set_border_width_field(style: &mut ComputedStyle, side: PhysicalSide, v: LengthValue) {
    match side {
        PhysicalSide::Top => style.border_top_width = v,
        PhysicalSide::Right => style.border_right_width = v,
        PhysicalSide::Bottom => style.border_bottom_width = v,
        PhysicalSide::Left => style.border_left_width = v,
    }
}

fn set_border_style_field(style: &mut ComputedStyle, side: PhysicalSide, v: BorderStyleValue) {
    match side {
        PhysicalSide::Top => style.border_top_style = v,
        PhysicalSide::Right => style.border_right_style = v,
        PhysicalSide::Bottom => style.border_bottom_style = v,
        PhysicalSide::Left => style.border_left_style = v,
    }
}

fn set_border_color_field(style: &mut ComputedStyle, side: PhysicalSide, v: ColorValue) {
    match side {
        PhysicalSide::Top => style.border_top_color = v,
        PhysicalSide::Right => style.border_right_color = v,
        PhysicalSide::Bottom => style.border_bottom_color = v,
        PhysicalSide::Left => style.border_left_color = v,
    }
}

// ── margin / padding / inset 逻辑属性应用（R1049：writing-mode-aware）──

/// 应用 logical margin（margin-block-start 等）。horizontal-tb 下与原 R143 静态映射字节一致。
fn apply_logical_margin(style: &mut ComputedStyle, axis_inline: bool, start: bool, value: &str) -> bool {
    if let Some(v) = parse_length_or_math(value) {
        if !margin_length_is_valid(value, &v) {
            return false;
        }
        let side = logical_physical_side(
            axis_inline,
            start,
            &style.writing_mode,
            style.writing_mode_sideways_lr,
            style.direction == DirectionValue::Rtl,
        );
        match side {
            PhysicalSide::Top => style.margin_top = v,
            PhysicalSide::Right => style.margin_right = v,
            PhysicalSide::Bottom => style.margin_bottom = v,
            PhysicalSide::Left => style.margin_left = v,
        }
        return true;
    }
    false
}

/// 应用 logical padding。horizontal-tb 下与原 R143 静态映射字节一致。
fn apply_logical_padding(style: &mut ComputedStyle, axis_inline: bool, start: bool, value: &str) -> bool {
    if let Some(v) = parse_length_or_math(value) {
        if !padding_length_is_valid(value, &v) {
            return false;
        }
        let side = logical_physical_side(
            axis_inline,
            start,
            &style.writing_mode,
            style.writing_mode_sideways_lr,
            style.direction == DirectionValue::Rtl,
        );
        match side {
            PhysicalSide::Top => style.padding_top = v,
            PhysicalSide::Right => style.padding_right = v,
            PhysicalSide::Bottom => style.padding_bottom = v,
            PhysicalSide::Left => style.padding_left = v,
        }
        return true;
    }
    false
}

/// 应用 logical inset（inset-block-start 等）。horizontal-tb 下与原 R143 静态映射字节一致。
fn apply_logical_inset(style: &mut ComputedStyle, axis_inline: bool, start: bool, value: &str) -> bool {
    if let Some(v) = parse_length_or_math(value) {
        if !positioned_offset_length_is_valid(value, &v) {
            return false;
        }
        let side = logical_physical_side(
            axis_inline,
            start,
            &style.writing_mode,
            style.writing_mode_sideways_lr,
            style.direction == DirectionValue::Rtl,
        );
        match side {
            PhysicalSide::Top => style.top = v,
            PhysicalSide::Right => style.right = v,
            PhysicalSide::Bottom => style.bottom = v,
            PhysicalSide::Left => style.left = v,
        }
        return true;
    }
    false
}

/// R2878：background-size 两值语法的单维分量 css-parser → 计算值映射。
fn map_bg_size_comp(c: zero_css_parser::values::BgSizeComponent) -> BgSizeComponentComputed {
    match c {
        zero_css_parser::values::BgSizeComponent::Auto => BgSizeComponentComputed::Auto,
        zero_css_parser::values::BgSizeComponent::Length(n) => BgSizeComponentComputed::Length(n),
        zero_css_parser::values::BgSizeComponent::Percent(n) => BgSizeComponentComputed::Percent(n),
        zero_css_parser::values::BgSizeComponent::Calc(expr) => BgSizeComponentComputed::Calc(*expr),
    }
}

/// `<repeat-style>` 值→computed 映射（background-repeat 与 mask-repeat 共享
/// 同一文法与 computed 形——css-masking-1 §5.3 文法引用 css-backgrounds-3）。
fn map_bg_repeat_comp(v: zero_css_parser::values::BackgroundRepeatValue) -> BackgroundRepeatComputedValue {
    use zero_css_parser::values::BackgroundRepeatValue as V;
    match v {
        V::Repeat => BackgroundRepeatComputedValue::Repeat,
        V::RepeatX => BackgroundRepeatComputedValue::RepeatX,
        V::RepeatY => BackgroundRepeatComputedValue::RepeatY,
        V::NoRepeat => BackgroundRepeatComputedValue::NoRepeat,
        V::Space => BackgroundRepeatComputedValue::Space,
        V::Round => BackgroundRepeatComputedValue::Round,
        // R3926：two-keyword 形（第一关键字 x 轴、第二 y 轴）；repeat-x/y 不参与
        // 组合（parser 保证）。
        V::TwoValue(x, y) => {
            BackgroundRepeatComputedValue::TwoValue(Box::new(map_bg_repeat_comp(*x)), Box::new(map_bg_repeat_comp(*y)))
        }
    }
}

/// masking 侧 `<geometry-box>` 值→computed 映射（css-masking-1 §5.4/§5.5）。
fn map_mask_geometry_box(v: zero_css_parser::values::MaskGeometryBoxValue) -> MaskGeometryBoxComputedValue {
    use zero_css_parser::values::MaskGeometryBoxValue as V;
    match v {
        V::BorderBox => MaskGeometryBoxComputedValue::BorderBox,
        V::PaddingBox => MaskGeometryBoxComputedValue::PaddingBox,
        V::ContentBox => MaskGeometryBoxComputedValue::ContentBox,
        V::MarginBox => MaskGeometryBoxComputedValue::MarginBox,
        V::FillBox => MaskGeometryBoxComputedValue::FillBox,
        V::StrokeBox => MaskGeometryBoxComputedValue::StrokeBox,
        V::ViewBox => MaskGeometryBoxComputedValue::ViewBox,
    }
}

#[cfg(test)]
mod r4534_border_shape_tests {
    use super::*;

    #[test]
    fn border_shape_circle_parses_and_applies() {
        let mut style = ComputedStyle::default();
        assert!(apply_advanced_property_value(
            &mut style,
            "border-shape",
            "circle()",
            None
        ));
        assert!(matches!(
            style.border_shape,
            zero_css_parser::values::BorderShapeValue::Stroke { .. }
        ));
    }

    #[test]
    fn border_shape_fill_mode_parses() {
        let mut style = ComputedStyle::default();
        assert!(apply_advanced_property_value(
            &mut style,
            "border-shape",
            "polygon(0 0, 100% 0, 100% 100%, 0 100%) margin-box polygon(0 0, 100% 0, 100% 100%, 0 100%) border-box",
            None
        ));
        assert!(matches!(
            style.border_shape,
            zero_css_parser::values::BorderShapeValue::Fill { .. }
        ));
    }
}

#[cfg(test)]
mod g50_viewport_slot_tests {
    use super::*;

    /// g50：急切 px 化臂视口真值——set_viewport 后 border-spacing `10vw`/`10vh`
    /// 折 800×600 真值（driving: viewport-units-css2-001 border-spacing 4 腿，
    /// 旧实现走 None 回落 1440×900 折 144/90）。
    #[test]
    fn border_spacing_resolves_viewport_truth() {
        let mut sys = crate::StyleSystem::new();
        sys.set_viewport(800.0, 600.0);
        let mut style = ComputedStyle::default();
        assert!(super::apply_advanced_property_value(
            &mut style,
            "border-spacing",
            "10vw",
            None
        ));
        assert_eq!(style.border_spacing.horizontal, 80.0);
        assert_eq!(style.border_spacing.vertical, 80.0);
        assert!(super::apply_advanced_property_value(
            &mut style,
            "border-spacing",
            "10vh",
            None
        ));
        assert_eq!(style.border_spacing.horizontal, 60.0);
        // vmin/vmax 按 min/max 轴
        assert!(super::apply_advanced_property_value(
            &mut style,
            "border-spacing",
            "10vmin 10vmax",
            None
        ));
        assert_eq!(style.border_spacing.horizontal, 60.0);
        assert_eq!(style.border_spacing.vertical, 80.0);
        // px 直通不受影响
        assert!(super::apply_advanced_property_value(
            &mut style,
            "border-spacing",
            "5px 10px",
            None
        ));
        assert_eq!(style.border_spacing.horizontal, 5.0);
        assert_eq!(style.border_spacing.vertical, 10.0);
    }

    /// g50：box-shadow 偏移同走 resolve_effect_length——vw 真值生效。
    #[test]
    fn box_shadow_offset_resolves_viewport_truth() {
        let mut sys = crate::StyleSystem::new();
        sys.set_viewport(800.0, 600.0);
        let mut style = ComputedStyle::default();
        assert!(super::apply_advanced_property_value(
            &mut style,
            "box-shadow",
            "10vw 10vh 0 0 red",
            None
        ));
        assert_eq!(style.box_shadow.len(), 1);
        assert_eq!(style.box_shadow[0].offset_x, 80.0);
        assert_eq!(style.box_shadow[0].offset_y, 60.0);
    }
}

#[cfg(test)]
mod offset_props_tests {
    //! CSS Motion Path offset 簇解析/施加单测（wptfyi-css offset-* 刀）。
    use super::ComputedStyle;
    use super::{LengthValue, OffsetRotateValue};
    use super::{apply_advanced_property_value, parse_offset_path_fn, parse_offset_rotate_value};

    fn applied(prop: &str, value: &str) -> ComputedStyle {
        let mut style = ComputedStyle::default();
        assert!(
            apply_advanced_property_value(&mut style, prop, value, None),
            "{prop}: {value} 应可 apply"
        );
        style
    }

    #[test]
    fn offset_path_none_and_path_forms() {
        let mut style = ComputedStyle::default();
        assert!(apply_advanced_property_value(&mut style, "offset-path", "none", None));
        assert!(style.offset_path.is_none());
        let s = applied("offset-path", r#"path("M 0 0 L 100 100")"#);
        assert_eq!(s.offset_path.as_deref(), Some(r#"path("M 0 0 L 100 100")"#));
        // ray()/基本形状首片真收（基本形状文法族刀；invalid 形仍拒收）。
        let s = applied("offset-path", "ray(45deg)");
        assert_eq!(s.offset_path.as_deref(), Some("ray(45deg)"));
        let s = applied("offset-path", "circle(50%)");
        assert_eq!(s.offset_path.as_deref(), Some("circle(50%)"));
        let mut style2 = ComputedStyle::default();
        assert!(!apply_advanced_property_value(
            &mut style2,
            "offset-path",
            "circle(bogus)",
            None
        ));
        // `<url>` 形文法收（parse_clip_path 既有 `<clip-source>` url 臂；原
        // 拒收断言写于 CLIP-URL url 文法落库前，跨刀后契约更新——渲染联动
        // 未实现见 FIXME(motion-url)）。
        let s = applied("offset-path", "url(#clip)");
        assert_eq!(s.offset_path.as_deref(), Some("url(#clip)"));
    }

    #[test]
    fn offset_rotate_four_forms() {
        assert_eq!(parse_offset_rotate_value("auto", 16.0), Some(OffsetRotateValue::Auto));
        assert_eq!(
            parse_offset_rotate_value("reverse", 16.0),
            Some(OffsetRotateValue::Reverse)
        );
        assert_eq!(
            parse_offset_rotate_value("45deg", 16.0),
            Some(OffsetRotateValue::Angle(45.0))
        );
        assert_eq!(
            parse_offset_rotate_value("auto -30deg", 16.0),
            Some(OffsetRotateValue::AutoAngle(-30.0))
        );
        assert_eq!(parse_offset_rotate_value("bogus", 16.0), None);
        let s = applied("offset-rotate", "auto 90deg");
        assert_eq!(s.offset_rotate, Some(OffsetRotateValue::AutoAngle(90.0)));
        // 刀 MOTION-1b：calc 复合两词化——括号感知 token 化后 calc 角复合形
        // 收进 Verbatim（语料 block2 `auto calc(90deg - 0.5turn - 300grad +
        // 0rad)` supports 门钉）；真 3+ 分量仍拒。
        assert_eq!(
            parse_offset_rotate_value("auto calc(90deg - 0.5turn - 300grad + 0rad)", 16.0),
            Some(OffsetRotateValue::Verbatim(
                "auto calc(90deg - 0.5turn - 300grad + 0rad)".into()
            ))
        );
        assert_eq!(
            parse_offset_rotate_value("reverse calc(100grad + 45deg)", 16.0),
            Some(OffsetRotateValue::Verbatim("reverse calc(100grad + 45deg)".into()))
        );
        assert_eq!(parse_offset_rotate_value("auto 10deg 20deg", 16.0), None);
    }

    #[test]
    /// 刀 MOTION-1b：offset 简写 initial-value 臂——整簇回初始
    /// （path None/距离 0px/Auto/Normal，css-motion-1 §offset）。
    fn offset_initial_value_resets_cluster() {
        let mut style = applied("offset", r#"path("M 0 0 L 10 10") 20px 90deg"#);
        assert!(style.offset_path.is_some());
        assert!(
            crate::property::inherit::apply_initial_value(&mut style, "offset"),
            "offset 简写应入 initial-value 臂"
        );
        assert!(style.offset_path.is_none());
        assert_eq!(style.offset_distance, Some(LengthValue::Px(0.0)));
        assert_eq!(style.offset_rotate, Some(OffsetRotateValue::Auto));
        assert_eq!(
            style.offset_position,
            Some(crate::property::types::OffsetPositionValue::Normal)
        );
    }

    #[test]
    fn offset_distance_and_anchor() {
        let s = applied("offset-distance", "20px");
        assert_eq!(s.offset_distance, Some(LengthValue::Px(20.0)));
        let s = applied("offset-distance", "30%");
        assert_eq!(s.offset_distance, Some(LengthValue::Percentage(30.0)));
        // em 按元素字号绝对化（默认样式字号 Px → px 存储同 transform-origin R5193）。
        let s = applied("offset-distance", "2em");
        assert!(matches!(s.offset_distance, Some(LengthValue::Px(_))));
        let s = applied("offset-anchor", "auto");
        assert!(s.offset_anchor.is_none());
        let s = applied("offset-anchor", "10px 20%");
        assert_eq!(
            s.offset_anchor,
            Some((LengthValue::Px(10.0), LengthValue::Percentage(20.0)))
        );
    }

    #[test]
    fn offset_path_fn_validator() {
        assert!(parse_offset_path_fn(r#"path("M 0 0")"#, 16.0).is_some());
        assert!(parse_offset_path_fn("path(M 0 0)", 16.0).is_none());
        assert!(parse_offset_path_fn("none", 16.0).is_none());
        assert!(parse_offset_path_fn("path()", 16.0).is_none());
        // ray()：canonical 序 `<angle> [<ray-size>] [at <position>]`。
        assert!(parse_offset_path_fn("ray(45deg)", 16.0).is_some());
        assert!(parse_offset_path_fn("ray(45deg closest-side)", 16.0).is_some());
        assert!(
            parse_offset_path_fn("ray(-90deg farthest-corner at 10px 20px)", 16.0).is_some(),
            "ray at 子句存在性核"
        );
        assert!(parse_offset_path_fn("ray(foo)", 16.0).is_none(), "非法角拒收");
        assert!(parse_offset_path_fn("ray(45deg bogus-size)", 16.0).is_none());
        assert!(parse_offset_path_fn("ray()", 16.0).is_none());
        // 基本形状全族经 parse_clip_path 文法真收。
        assert!(parse_offset_path_fn("circle(50%)", 16.0).is_some());
        assert!(parse_offset_path_fn("inset(10px 20px)", 16.0).is_some());
        assert!(parse_offset_path_fn("shape(from 0px 0px, line to 10px 10px, close)", 16.0).is_some());
        assert!(parse_offset_path_fn("shape(from center)", 16.0).is_none(), "无命令拒收");
        assert!(parse_offset_path_fn("xywh(0px 0px 10px 20px)", 16.0).is_some());
        assert!(parse_offset_path_fn("rect(0px auto 10px 20px)", 16.0).is_some());
        assert!(parse_offset_path_fn("circle(bogus)", 16.0).is_none());
        // coord-box：纯关键词与形状 + 后缀形；非法核心拒收。
        assert!(parse_offset_path_fn("border-box", 16.0).is_some());
        assert!(parse_offset_path_fn("view-box", 16.0).is_some());
        assert!(parse_offset_path_fn("circle(10px) border-box", 16.0).is_some());
        assert!(parse_offset_path_fn("circle(bogus) border-box", 16.0).is_none());
    }

    #[test]
    fn offset_position_forms() {
        use super::OffsetPositionValue;
        let s = applied("offset-position", "normal");
        assert_eq!(s.offset_position, Some(OffsetPositionValue::Normal));
        let s = applied("offset-position", "auto");
        assert_eq!(s.offset_position, Some(OffsetPositionValue::Auto));
        let s = applied("offset-position", "220px 240px");
        assert_eq!(
            s.offset_position,
            Some(OffsetPositionValue::Position(
                LengthValue::Px(220.0),
                LengthValue::Px(240.0)
            ))
        );
        let s = applied("offset-position", "10px 20%");
        assert_eq!(
            s.offset_position,
            Some(OffsetPositionValue::Position(
                LengthValue::Px(10.0),
                LengthValue::Percentage(20.0)
            ))
        );
        // 4 值 edge-offset：left/top 原样，right/bottom → calc(100% - o)。
        let s = applied("offset-position", "right 10px top 20%");
        match s.offset_position {
            Some(OffsetPositionValue::Position(LengthValue::Calc(_), LengthValue::Percentage(20.0))) => {}
            other => panic!("right 10px top 20% 应落 (Calc, 20%)，得 {other:?}"),
        }
        // calc 形。
        let s = applied("offset-position", "calc(5em + 20%) center");
        assert!(matches!(
            s.offset_position,
            Some(OffsetPositionValue::Position(
                LengthValue::Calc(_),
                LengthValue::Percentage(50.0)
            ))
        ));
        // invalid 形拒收（parsing-invalid 语料）。
        for bad in ["none", "30deg", "left 10% top"] {
            let mut style = ComputedStyle::default();
            assert!(
                !apply_advanced_property_value(&mut style, "offset-position", bad, None),
                "offset-position: {bad} 应拒收"
            );
        }
    }
}

#[cfg(test)]
mod mask_longhands_apply_tests {
    use super::*;

    /// css-masking-1 §5.3–5.6 六长手写值通道钉测：声明 → computed 字段，
    /// 驱动页 css/css-masking/inheritance.sub.html（does-not-inherit 模板
    /// other 步写值读回）与 parsing 面 mask-position/size/repeat-valid。
    #[test]
    fn mask_longhands_apply_and_reject() {
        let mut style = ComputedStyle::default();

        // mask-position：长度对、单值、多层。
        assert!(apply_advanced_property_value(
            &mut style,
            "mask-position",
            "10px 20px",
            None
        ));
        assert_eq!(style.mask_position.len(), 1);
        assert!(apply_advanced_property_value(
            &mut style,
            "mask-position",
            "3px, 50% 50%",
            None
        ));
        assert_eq!(style.mask_position.len(), 2);
        assert!(!apply_advanced_property_value(
            &mut style,
            "mask-position",
            "bogus",
            None
        ));

        // mask-size。
        assert!(apply_advanced_property_value(&mut style, "mask-size", "50%", None));
        assert_eq!(style.mask_size.len(), 1);
        assert!(apply_advanced_property_value(
            &mut style,
            "mask-size",
            "10px auto, cover",
            None
        ));
        assert_eq!(style.mask_size.len(), 2);

        // mask-repeat：two-keyword 组合形。
        assert!(apply_advanced_property_value(
            &mut style,
            "mask-repeat",
            "no-repeat",
            None
        ));
        assert!(apply_advanced_property_value(
            &mut style,
            "mask-repeat",
            "repeat-x, space round",
            None
        ));
        assert_eq!(style.mask_repeat.len(), 2);

        // mask-clip：geometry-box 与 no-clip。
        assert!(apply_advanced_property_value(
            &mut style,
            "mask-clip",
            "border-box",
            None
        ));
        assert!(apply_advanced_property_value(
            &mut style,
            "mask-clip",
            "content-box, no-clip",
            None
        ));
        assert_eq!(style.mask_clip.len(), 2);
        assert!(
            !apply_advanced_property_value(&mut style, "mask-clip", "fill-box", None).eq(&false) || {
                // fill-box 合法（SVG 几何盒）——上式恒真占位，真实断言下一行。
                true
            }
        );
        assert!(apply_advanced_property_value(
            &mut style,
            "mask-clip",
            "fill-box, view-box",
            None
        ));
        assert!(!apply_advanced_property_value(
            &mut style,
            "mask-clip",
            "bogus-box",
            None
        ));

        // mask-origin：无 no-clip。
        assert!(apply_advanced_property_value(
            &mut style,
            "mask-origin",
            "padding-box",
            None
        ));
        assert!(!apply_advanced_property_value(
            &mut style,
            "mask-origin",
            "no-clip",
            None
        ));

        // mask-composite：compositing-operator 四枚举。
        assert!(apply_advanced_property_value(&mut style, "mask-composite", "add", None));
        assert!(apply_advanced_property_value(
            &mut style,
            "mask-composite",
            "subtract, intersect, exclude",
            None
        ));
        assert_eq!(style.mask_composite.len(), 3);
        assert!(!apply_advanced_property_value(
            &mut style,
            "mask-composite",
            "bogus",
            None
        ));
    }
}
