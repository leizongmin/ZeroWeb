//! css-scroll-animations-1 §view-timelines-ranges：`animation-range-start` /
//! `animation-range-end` 写面文法 + canonical 指定串化 + 计算值串化助手。
//!
//! 文法（side=Start 省略 0%、side=End 省略 100%，css-scroll-animations-1
//! §animation-range-start/§animation-range-end propdef 表）：
//! `normal | [ <timeline-range-name> <length-percentage>? ]#`
//! 名必须在偏移前（`50% exit` 拒）；`normal` 独占整值（不得混列表/偏移）；
//! 单段至多一名一偏移。驱动语料：css-animations/parsing animation-range-*
//! 八页（wptfyi-css DC-2 桶 animation-range 刀）。
//!
//! canonical 规则（valid 页实证）：
//! 1. 裸数偏移补 `px`（`0` → `0px`）
//! 2. calc 形经 [`fold_math_specified`] canonical（percent-first 排序 +
//!    同族折叠保壳：`calc(10px + 10%)` → `calc(10% + 10px)`、
//!    `calc(10% - 10%)` → `calc(0%)`）
//! 3. 省略：Start 侧偏移 `0%`、End 侧偏移 `100%` 时剥偏移（`cover 0%` →
//!    `cover`；`cover 0px` 不剥）
//! 4. 非文法形 parse 返 `None`，写面整拒（invalid 页）；fold 返 `None`
//!    保留原文零漂移。

use super::parse_rule_color::split_top_level_commas;
use super::serialize_math::{MathFoldKind, fold_math_specified};

/// range 侧别（省略规则随侧别不同：Start 省略 0%、End 省略 100%）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationRangeSide {
    /// animation-range-start。
    Start,
    /// animation-range-end。
    End,
}

/// timeline range 名（css-scroll-animations-1 §timeline-range）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationRangeName {
    /// cover。
    Cover,
    /// contain。
    Contain,
    /// entry。
    Entry,
    /// exit。
    Exit,
    /// entry-crossing。
    EntryCrossing,
    /// exit-crossing。
    ExitCrossing,
    /// scroll（view timeline 的滚动范围；css-scroll-animations-1 §timeline-range）。
    Scroll,
}

impl AnimationRangeName {
    /// 名解析（ASCII case-insensitive）。
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "cover" => Some(Self::Cover),
            "contain" => Some(Self::Contain),
            "entry" => Some(Self::Entry),
            "exit" => Some(Self::Exit),
            "entry-crossing" => Some(Self::EntryCrossing),
            "exit-crossing" => Some(Self::ExitCrossing),
            "scroll" => Some(Self::Scroll),
            _ => None,
        }
    }

    /// canonical 名文本。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Contain => "contain",
            Self::Entry => "entry",
            Self::Exit => "exit",
            Self::EntryCrossing => "entry-crossing",
            Self::ExitCrossing => "exit-crossing",
            Self::Scroll => "scroll",
        }
    }
}

/// 单段 range 项形态（`normal` / `名 [偏移]` / 裸偏移）。
#[derive(Debug, Clone, PartialEq)]
pub enum AnimationRangeShape {
    /// normal（独占）。
    Normal,
    /// 名（+ canonical 偏移文本，`None` = 未给偏移）。
    Name(AnimationRangeName, Option<String>),
    /// 裸偏移（canonical 文本）。
    Offset(String),
}

/// 单段 range 项。
#[derive(Debug, Clone, PartialEq)]
pub struct AnimationRangeItem {
    /// 形态。
    pub shape: AnimationRangeShape,
}

/// 解析单侧整值（顶层逗号列表，逐段文法裁决）。
///
/// 返回 `None` = 文法 invalid（写面整拒）；`Some(items)` = 接受
///（canonical 文本由 [`animation_range_side_to_css`] 产出）。
pub fn parse_animation_range_side(v: &str, side: AnimationRangeSide) -> Option<Vec<AnimationRangeItem>> {
    let _ = side;
    let segs = split_top_level_commas(v.trim())?;
    let mut items = Vec::with_capacity(segs.len());
    let mut saw_normal = false;
    for seg in segs {
        let item = parse_single_range_item(seg)?;
        if matches!(item.shape, AnimationRangeShape::Normal) {
            saw_normal = true;
        }
        items.push(item);
    }
    // normal 独占：不得与任何其他段/偏移混排（'normal 10px'/'normal, cover' 拒）。
    if saw_normal && items.len() > 1 {
        return None;
    }
    Some(items)
}

/// 解析单段（不含顶层逗号）。
fn parse_single_range_item(seg: &str) -> Option<AnimationRangeItem> {
    let toks = split_ws_outside_parens(seg.trim());
    if toks.is_empty() {
        return None;
    }
    let lower: Vec<String> = toks.iter().map(|t| t.to_ascii_lowercase()).collect();
    match lower.len() {
        1 => {
            let one = lower[0].as_str();
            if one == "normal" {
                return Some(AnimationRangeItem {
                    shape: AnimationRangeShape::Normal,
                });
            }
            if let Some(name) = AnimationRangeName::parse(one) {
                return Some(AnimationRangeItem {
                    shape: AnimationRangeShape::Name(name, None),
                });
            }
            let offset = canonical_offset(one)?;
            Some(AnimationRangeItem {
                shape: AnimationRangeShape::Offset(offset),
            })
        }
        2 => {
            // 名必须在偏移前（'50% exit' 拒——首 token 非名即整段拒）。
            let name = AnimationRangeName::parse(&lower[0])?;
            let offset = canonical_offset(&lower[1])?;
            Some(AnimationRangeItem {
                shape: AnimationRangeShape::Name(name, Some(offset)),
            })
        }
        _ => None,
    }
}

/// 偏移 canonical 文法裁决 + 串化：裸数补 `px`；calc 形走
/// [`fold_math_specified`]（Length 槽：percent-first 排序 + 同族折叠保壳）。
pub(crate) fn canonical_offset(tok: &str) -> Option<String> {
    if tok.starts_with("calc(") {
        if let Some(folded) = fold_math_specified(tok, MathFoldKind::Length) {
            return Some(folded);
        }
        // sign 树形乘积：fold_math_specified 拒 sign 树（font-size-adjust 臂
        // 同挂账注记）——本槽 narrow 局部重排兜底：顶层单 `*` 积、恰一裸
        // % 叶时 % 移首（animation-range-parsing valid 页
        // `calc(sign(100em - 1px) * 1%)` → `calc(1% * sign(100em - 1px))`
        // 钉面）。其余形返原文保底（接受面不丢）。
        // FIXME: css-values 通用 percent-first 乘积排序挂账（css-parser
        // calc canonical 域，折叠机制统一后收编本兜底）。
        return Some(reorder_percent_product_front(tok).unwrap_or_else(|| tok.to_string()));
    }
    let (num, unit) = split_number_unit(tok)?;
    let value: f64 = num.parse().ok()?;
    let unit = if unit.is_empty() { "px" } else { unit };
    if !is_length_percentage_unit(unit) {
        return None;
    }
    Some(format!("{}{}", fmt_num(value), unit))
}

/// 顶层单 `*` 乘积、恰一裸 % 叶的 percent 移首（窄形——不递归不多项）。
/// `calc(` 包裹与尾 `)` 剥离；实参 span 无嵌套 `(` 时才适用。
fn reorder_percent_product_front(v: &str) -> Option<String> {
    let inner = v.strip_prefix("calc(")?.strip_suffix(')')?;
    if inner.contains('(') {
        // 嵌套函数/括号形不适用（sign 树含内层括号——需按平衡深度切顶层积）。
        let depth = inner.chars().fold(0i32, |d, c| {
            d + if c == '(' {
                1
            } else if c == ')' {
                -1
            } else {
                0
            }
        });
        if depth != 0 {
            return None;
        }
    }
    // 顶层（深度 0）单 `*` 切分。
    let mut depth = 0i32;
    let mut star = None;
    for (i, c) in inner.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            '*' if depth == 0 => {
                if star.is_some() {
                    return None; // 多项积不适用
                }
                star = Some(i);
            }
            _ => {}
        }
    }
    let star = star?;
    let left = inner[..star].trim();
    let right = inner[star + 1..].trim();
    let is_bare_percent =
        |s: &str| -> bool { matches!(split_number_unit(s), Some((_, "%"))) && !s.starts_with("calc(") };
    if is_bare_percent(right) && !is_bare_percent(left) {
        Some(format!("calc({right} * {left})"))
    } else if is_bare_percent(left) && !is_bare_percent(right) {
        Some(format!("calc({left} * {right})"))
    } else {
        None
    }
}

/// 数+单位拆分（`-3.14%` → `("-3.14", "%")`；`0` → `("0", "")`）。
/// 指数仅在后随 [sign]数字 时消费（`1e3px` 数=`1e3`；`1em` 数=`1` 单位=`em`
/// ——'e' 贪吃会吞单位首字母，须状态机扫描）。非数前缀返 `None`。
fn split_number_unit(tok: &str) -> Option<(&str, &str)> {
    let b = tok.as_bytes();
    let mut i = 0usize;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let int_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    }
    // 无整数亦无小数位：非数形（ident/裸符号）。
    if i == int_start {
        return None;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        if j < b.len() && b[j].is_ascii_digit() {
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            i = j;
        }
    }
    let (num, unit) = tok.split_at(i);
    if num.parse::<f64>().is_err() {
        return None;
    }
    if !unit.is_empty() && !(unit.ends_with('%') || unit.bytes().all(|c| c.is_ascii_alphabetic())) {
        return None;
    }
    Some((num, unit))
}

/// `<length-percentage>` 单位族（css-values-4 length/percentage 全集）。
fn is_length_percentage_unit(unit: &str) -> bool {
    matches!(
        unit,
        "%" | "px"
            | "em"
            | "rem"
            | "ex"
            | "ch"
            | "cm"
            | "mm"
            | "in"
            | "pt"
            | "pc"
            | "q"
            | "vw"
            | "vh"
            | "vmin"
            | "vmax"
    )
}

/// canonical 数文本（整值无小数点；小数走 f64 最短 roundtrip Display）。
pub(crate) fn fmt_num(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{}", v)
    }
}

/// 括号感知空白切分（calc() 内空白不切）。
pub(crate) fn split_ws_outside_parens(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = None;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => {
                depth += 1;
                if start.is_none() {
                    start = Some(i);
                }
            }
            ')' => depth -= 1,
            c if c.is_ascii_whitespace() && depth == 0 => {
                if let Some(st) = start.take() {
                    out.push(&s[st..i]);
                }
            }
            _ => {
                if start.is_none() {
                    start = Some(i);
                }
            }
        }
    }
    if let Some(st) = start {
        out.push(&s[st..]);
    }
    out
}

/// 单侧 canonical 指定串化：逐段 canonical + 侧别省略 + `", "` 连接。
/// 空 items 输出空串（调用方不产空声明）。
pub fn animation_range_side_to_css(items: &[AnimationRangeItem], side: AnimationRangeSide) -> String {
    let parts: Vec<String> = items.iter().map(|it| item_to_css(&it.shape, side)).collect();
    parts.join(", ")
}

/// 单项 canonical 文本（含侧别省略）。
fn item_to_css(shape: &AnimationRangeShape, side: AnimationRangeSide) -> String {
    match shape {
        AnimationRangeShape::Normal => "normal".to_string(),
        AnimationRangeShape::Name(name, None) => name.as_str().to_string(),
        AnimationRangeShape::Name(name, Some(offset)) => {
            if range_offset_elides(offset, side) {
                name.as_str().to_string()
            } else {
                format!("{} {}", name.as_str(), offset)
            }
        }
        AnimationRangeShape::Offset(offset) => offset.clone(),
    }
}

/// 侧别省略判定：Start 侧 `0%`、End 侧 `100%` 剥偏移（css-scroll-animations-1
/// propdef 缺省偏移——Start 0%、End 100%；px 偏移不剥）。
pub fn range_offset_elides(offset: &str, side: AnimationRangeSide) -> bool {
    match side {
        AnimationRangeSide::Start => offset == "0%",
        AnimationRangeSide::End => offset == "100%",
    }
}

/// 写面 fold 入口（[`super::serialize_math::fold_decl_specified`] 分派臂）：
/// parse 成功 → canonical 文本；失败 → `None` 保留原文零漂移。
pub fn fold_animation_range_specified(v: &str, side: AnimationRangeSide) -> Option<String> {
    let items = parse_animation_range_side(v, side)?;
    Some(animation_range_side_to_css(&items, side))
}

/// 整值解析并产出逐段 canonical 文本（style-system apply 存储槽用：
/// `Vec<String>` 每元素一段——逗号语义已剥离，gCS computed 通道逐段
/// 再做 em→px/calc 折叠变换后重判省略）。
pub fn animation_range_segments(v: &str, side: AnimationRangeSide) -> Option<Vec<String>> {
    let items = parse_animation_range_side(v, side)?;
    Some(items.iter().map(|it| item_to_css(&it.shape, side)).collect())
}

/// animation-range 简写解析（css-scroll-animations-1 §animation-range）：
/// `[ normal | <start-half> [<end-half>]? ]#`——每逗号段含至多两半，各半
/// `[ <timeline-range-name>? <length-percentage>? ]`（名前偏移后、至多一
/// 名一偏移；`normal` 只能独占一半不得带偏移）。单值段两侧同值（'cover'
/// ⇒ start=end=cover）；双半段 start=前半 end=后半。
///
/// 返回 `(start 段列表, end 段列表)`（逐段 canonical，侧别省略已施）；
/// 文法不符 → `None`。驱动语料：css-animations/parsing
/// animation-range-shorthand.html（33 valid + 22 invalid）+
/// animation-range-shorthand-end-zero-offset.html（6 valid）。
pub fn parse_animation_range_shorthand(v: &str) -> Option<(Vec<String>, Vec<String>)> {
    let segs = split_top_level_commas(v.trim())?;
    let mut start_segs = Vec::with_capacity(segs.len());
    let mut end_segs = Vec::with_capacity(segs.len());
    for seg in segs {
        let (start, end) = parse_shorthand_segment(seg)?;
        start_segs.push(start);
        end_segs.push(end);
    }
    Some((start_segs, end_segs))
}

/// 解析单段（无顶层逗号）：切半 → 各半 canonical（侧别省略随半侧）。
fn parse_shorthand_segment(seg: &str) -> Option<(String, String)> {
    let toks = split_ws_outside_parens(seg.trim());
    if toks.is_empty() {
        return None;
    }
    let halves = split_halves(&toks)?;
    match halves.len() {
        1 => {
            // 单值段展开（Chrome 实证，animation-range-shorthand.html
            // test_shorthand_value 合同）：start 半按 Start 侧 canonical（0%
            // 省略施 Start 阈值）；end 半按形——normal/裸名两侧同值，裸偏移
            // 回 normal（'100px' → start '100px' end 'normal'），名+偏移剥
            // 偏移取裸名（'exit calc(10% + 50px)' → start 同形 end 'exit'
            // ——偏移整剥非侧别省略；对应塌回序列化见
            // [`serialize_animation_range_shorthand`] 名前缀塌缩臂）。
            let start = canonical_half(&halves[0], AnimationRangeSide::Start)?;
            let end = match halves[0].len() {
                // 名+偏移半：end 取裸名（偏移不随侧别省略——End 侧无省略阈值，
                // 'cover 50%' → end 'cover' 而非 'cover 50%'）。
                2 => AnimationRangeName::parse(&halves[0][0].to_ascii_lowercase())?
                    .as_str()
                    .to_string(),
                // 单 token 半：normal/裸名两侧同值；裸偏移 end 缺省 normal。
                _ => {
                    let lower0 = halves[0][0].to_ascii_lowercase();
                    if lower0 == "normal" || AnimationRangeName::parse(&lower0).is_some() {
                        start.clone()
                    } else {
                        "normal".to_string()
                    }
                }
            };
            Some((start, end))
        }
        2 => {
            let start = canonical_half(&halves[0], AnimationRangeSide::Start)?;
            let end = canonical_half(&halves[1], AnimationRangeSide::End)?;
            Some((start, end))
        }
        _ => None,
    }
}

/// 半进行态：Empty（未起半）/ NameOnly（一名，偏移可续）/ WithOffset
///（名+偏移或裸偏移已完备，任何后续合法 token 开新半）。
#[derive(Clone, Copy, PartialEq)]
enum HalfState {
    Empty,
    NameOnly,
    WithOffset,
}

/// 段内切半：token 流 → 至多两半（css-scroll-animations-1
/// `<single-animation-range>`：`normal | [ <name> || <length-percentage> ]`
/// 至多两组）。状态机：`normal` 独占半即时落盘；名 token 于 NameOnly
///（'cover exit'）/WithOffset（'cover 50% exit 0%'）半前开新半；偏移
/// token 于 WithOffset（'0% 100%'）半前开新半；未知 token（'thing'、
/// '#ff0000'、'/'、时间）→ 整段拒。>2 半 → `None`。
fn split_halves<'a>(toks: &'a [&'a str]) -> Option<Vec<Vec<&'a str>>> {
    let is_range_name = |t: &str| -> bool { AnimationRangeName::parse(&t.to_ascii_lowercase()).is_some() };
    let mut halves: Vec<Vec<&str>> = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    let mut state = HalfState::Empty;
    for t in toks {
        let lower = t.to_ascii_lowercase();
        let kind = if lower == "normal" {
            0u8
        } else if is_range_name(t) {
            1
        } else if canonical_offset(&lower).is_some() {
            2
        } else {
            return None;
        };
        match (kind, state) {
            // normal 独占半：收尾当前半（若有）后自成一完备半。
            (0, _) => {
                if state != HalfState::Empty {
                    halves.push(std::mem::take(&mut cur));
                }
                halves.push(vec![t]);
                state = HalfState::Empty;
            }
            (1, HalfState::Empty) => {
                cur.push(t);
                state = HalfState::NameOnly;
            }
            (1, _) => {
                halves.push(std::mem::take(&mut cur));
                cur.push(t);
                state = HalfState::NameOnly;
            }
            (2, HalfState::WithOffset) => {
                halves.push(std::mem::take(&mut cur));
                cur.push(t);
                state = HalfState::WithOffset;
            }
            (2, _) => {
                cur.push(t);
                state = HalfState::WithOffset;
            }
            // kind 按构造只取 0/1/2（未知 token 已提前整段拒），此臂不可达，
            // 仅为 match 穷尽性；语义与前置拒收一致。
            _ => return None,
        }
    }
    if state != HalfState::Empty {
        halves.push(cur);
    }
    if halves.is_empty() || halves.len() > 2 {
        return None;
    }
    Some(halves)
}

/// 半 canonical（css-scroll-animations-1 propdef 侧别缺省偏移：省略随
/// [`AnimationRangeSide`]——start 侧 0%、end 侧 100%，与长手
/// [`animation_range_side_to_css`] 同规；裸偏移不省）。返回 `None` = 半
/// 非法（名后偏移序错误/偏移文法不符）。
fn canonical_half(half: &[&str], side: AnimationRangeSide) -> Option<String> {
    let lower: Vec<String> = half.iter().map(|t| t.to_ascii_lowercase()).collect();
    match lower.len() {
        1 => {
            if lower[0] == "normal" {
                return Some("normal".to_string());
            }
            if let Some(name) = AnimationRangeName::parse(&lower[0]) {
                return Some(name.as_str().to_string());
            }
            canonical_offset(&lower[0])
        }
        2 => {
            // 名前偏移后（face A parse_single_range_item 同规）。
            let name = AnimationRangeName::parse(&lower[0])?;
            let offset = canonical_offset(&lower[1])?;
            if range_offset_elides(&offset, side) {
                Some(name.as_str().to_string())
            } else {
                Some(format!("{} {}", name.as_str(), offset))
            }
        }
        _ => None,
    }
}

/// animation-range 简写读回重组（CSD getPropertyValue 与 gCS 简写臂共用）：
/// 逐索引 zip start/end 段（CSSOM 列表简写最小化口径，等长假设由展开
/// 保证），Chrome 实证序列化规则——
/// 1. 两半 canonical 相等 → 单值（'cover cover'→'cover'）
/// 2. start 半为裸偏移且 end 半 ∈ {'normal', 裸 '100%'} → 省 end
///    （'10% normal'→'10%'、'0% 100%'→'0%'；'entry normal'→保双值——
///    start 半带名不省）
/// 3. 其余 → `"{start} {end}"`；全空 → `normal`。
pub fn serialize_animation_range_shorthand(start_segs: &[String], end_segs: &[String]) -> String {
    if start_segs.is_empty() && end_segs.is_empty() {
        return "normal".to_string();
    }
    let mut parts: Vec<String> = Vec::new();
    let n = start_segs.len().max(end_segs.len());
    for i in 0..n {
        let s = start_segs.get(i);
        let e = end_segs.get(i);
        let (sv, ev) = match (s, e) {
            (Some(s), Some(e)) => (s.as_str(), e.as_str()),
            (Some(s), None) => (s.as_str(), "normal"),
            (None, Some(e)) => ("normal", e.as_str()),
            (None, None) => unreachable!(),
        };
        // 半 canonical 相等 → 塌缩。
        if sv == ev {
            parts.push(sv.to_string());
            continue;
        }
        // 名+偏移单值段塌回（[`parse_shorthand_segment`] 单值段展开的对偶，
        // Chrome 序列化最小化）：end 半 == start 半的裸名前缀 → 回读单值
        //（'exit calc(10% + 50px)' 对 (start 'exit calc(10% + 50px)',
        // end 'exit') → 'exit calc(10% + 50px)'；'cover 50%' 对
        // (cover 50%, cover) → 'cover 50%'——重解析展开恒等该对，序列化
        // 往返一致）。token 切分括号感知（calc 内空白不破名+偏移二形）。
        if AnimationRangeName::parse(ev).is_some() {
            let toks = split_ws_outside_parens(sv);
            if toks.len() == 2 && toks[0].eq_ignore_ascii_case(ev) {
                parts.push(sv.to_string());
                continue;
            }
        }
        let s_offset_only = !sv.contains(' ') && sv != "normal" && AnimationRangeName::parse(sv).is_none();
        let end_defaultish =
            ev == "normal" || (!ev.contains(' ') && AnimationRangeName::parse(ev).is_none() && ev == "100%");
        if s_offset_only && end_defaultish {
            parts.push(sv.to_string());
        } else {
            parts.push(format!("{} {}", sv, ev));
        }
    }
    parts.join(", ")
}

/// timeline-trigger 系列 range 长手解析（css-animations-2 §animation-trigger）：
/// 与 animation-range 侧同源，active-range 额外允许独占 `auto`。
pub fn parse_trigger_range_segments(v: &str, side: AnimationRangeSide, allow_auto: bool) -> Option<Vec<String>> {
    let segs = split_top_level_commas(v.trim())?;
    if segs.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(segs.len());
    for seg in segs {
        let seg = seg.trim();
        if seg.is_empty() {
            return None;
        }
        if seg.eq_ignore_ascii_case("auto") {
            if !allow_auto {
                return None;
            }
            out.push("auto".to_string());
            continue;
        }
        let items = parse_animation_range_side(seg, side)?;
        if items.len() != 1 {
            return None;
        }
        out.push(strip_trigger_calc_elision(&item_to_css(&items[0].shape, side), side));
    }
    Some(out)
}

fn strip_trigger_calc_elision(seg: &str, side: AnimationRangeSide) -> String {
    let suffix = match side {
        AnimationRangeSide::Start => " calc(0%)",
        AnimationRangeSide::End => " calc(100%)",
    };
    seg.strip_suffix(suffix).unwrap_or(seg).to_string()
}

/// timeline-trigger range 长手 canonical 指定串化。
pub fn fold_trigger_range_specified(v: &str, side: AnimationRangeSide, allow_auto: bool) -> Option<String> {
    let segs = parse_trigger_range_segments(v, side, allow_auto)?;
    Some(segs.join(", "))
}

/// timeline-trigger-*-range shorthand 半切分（allow_auto 时 auto 作独占半，同 normal）。
fn split_trigger_halves<'a>(toks: &'a [&'a str], allow_auto: bool) -> Option<Vec<Vec<&'a str>>> {
    let is_range_name = |t: &str| -> bool { AnimationRangeName::parse(&t.to_ascii_lowercase()).is_some() };
    let mut halves: Vec<Vec<&str>> = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    let mut state = HalfState::Empty;
    for t in toks {
        let lower = t.to_ascii_lowercase();
        let kind = if lower == "normal" || (allow_auto && lower == "auto") {
            0u8
        } else if is_range_name(t) {
            1
        } else if canonical_offset(&lower).is_some() {
            2
        } else {
            return None;
        };
        match (kind, state) {
            (0, _) => {
                if state != HalfState::Empty {
                    halves.push(std::mem::take(&mut cur));
                }
                halves.push(vec![t]);
                state = HalfState::Empty;
            }
            (1, HalfState::Empty) => {
                cur.push(t);
                state = HalfState::NameOnly;
            }
            (1, _) => {
                halves.push(std::mem::take(&mut cur));
                cur.push(t);
                state = HalfState::NameOnly;
            }
            (2, HalfState::WithOffset) => {
                halves.push(std::mem::take(&mut cur));
                cur.push(t);
                state = HalfState::WithOffset;
            }
            (2, _) => {
                cur.push(t);
                state = HalfState::WithOffset;
            }
            _ => return None,
        }
    }
    if state != HalfState::Empty {
        halves.push(cur);
    }
    if halves.is_empty() || halves.len() > 2 {
        return None;
    }
    Some(halves)
}

fn canonical_trigger_half(half: &[&str], side: AnimationRangeSide, allow_auto: bool) -> Option<String> {
    if half.len() == 1 && allow_auto && half[0].eq_ignore_ascii_case("auto") {
        return Some("auto".to_string());
    }
    let seg = canonical_half(half, side)?;
    Some(strip_trigger_calc_elision(&seg, side))
}

fn trigger_shorthand_single_end(half: &[&str], default_end: &str) -> Option<String> {
    match half.len() {
        1 => {
            let lower = half[0].to_ascii_lowercase();
            if let Some(name) = AnimationRangeName::parse(&lower) {
                return Some(name.as_str().to_string());
            }
            Some(default_end.to_string())
        }
        2 => {
            let lower = half[0].to_ascii_lowercase();
            Some(AnimationRangeName::parse(&lower)?.as_str().to_string())
        }
        _ => None,
    }
}

/// timeline-trigger-active-range / timeline-trigger-activation-range shorthand。
pub fn parse_trigger_range_shorthand(v: &str, allow_auto: bool) -> Option<(Vec<String>, Vec<String>)> {
    let segs = split_top_level_commas(v.trim())?;
    let default_end = if allow_auto { "auto" } else { "normal" };
    let mut starts = Vec::with_capacity(segs.len());
    let mut ends = Vec::with_capacity(segs.len());
    for seg in segs {
        let toks = split_ws_outside_parens(seg.trim());
        if toks.is_empty() {
            return None;
        }
        let halves = split_trigger_halves(&toks, allow_auto)?;
        match halves.len() {
            1 => {
                starts.push(canonical_trigger_half(
                    &halves[0],
                    AnimationRangeSide::Start,
                    allow_auto,
                )?);
                ends.push(trigger_shorthand_single_end(&halves[0], default_end)?);
            }
            2 => {
                starts.push(canonical_trigger_half(
                    &halves[0],
                    AnimationRangeSide::Start,
                    allow_auto,
                )?);
                ends.push(canonical_trigger_half(&halves[1], AnimationRangeSide::End, allow_auto)?);
            }
            _ => return None,
        }
    }
    Some((starts, ends))
}

fn trigger_single_end_for_start(start: &str, allow_auto: bool) -> String {
    let default_end = if allow_auto { "auto" } else { "normal" };
    let toks = split_ws_outside_parens(start);
    if let Some(first) = toks.first() {
        let lower = first.to_ascii_lowercase();
        if let Some(name) = AnimationRangeName::parse(&lower) {
            return name.as_str().to_string();
        }
    }
    default_end.to_string()
}

/// timeline-trigger range shorthand 重组串化。
pub fn serialize_trigger_range_shorthand(starts: &[String], ends: &[String], allow_auto: bool) -> String {
    if starts.is_empty() && ends.is_empty() {
        return String::new();
    }
    let default_value = if allow_auto { "auto" } else { "normal" };
    let n = starts.len().max(ends.len());
    let mut parts = Vec::with_capacity(n);
    for i in 0..n {
        let s = starts.get(i).map(String::as_str).unwrap_or(default_value);
        let e = ends.get(i).map(String::as_str).unwrap_or(default_value);
        if e == trigger_single_end_for_start(s, allow_auto) {
            parts.push(s.to_string());
        } else {
            parts.push(format!("{} {}", s, e));
        }
    }
    parts.join(", ")
}
