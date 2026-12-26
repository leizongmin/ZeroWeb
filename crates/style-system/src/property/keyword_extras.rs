//! 刀 k38351（wptfyi-css，2026-12-20）：离散关键字属性通用文法表与槽位。
//!
//! 背景与取舍：text-underline-position、baseline-source、alignment-baseline、
//! dominant-baseline、forced-color-adjust、scroll-axis-lock、interactivity、
//! color-interpolation-filters、initial-letter、link-parameters 十属性此前
//! 全无管道（registry/apply/inherit/gCS 串化全缺）——interpolation-testcommon
//! 每 test 以 `CSS.supports(prop, from/to)` 前置门（alignment-baseline/
//! dominant-baseline/baseline-source/initial-letter/forced-color-adjust/
//! scroll-axis-lock/interactivity/color-interpolation-filters/
//! link-parameters 各 0P 页 + discrete-no-interpolation text-underline-position
//! 子集全灭）。逐属性仿 word-break 建 typed 枚举需 10×7 触点重复模板；本表
//! 以一张文法表 + `ComputedStyle::keyword_extras` 通用槽位承接：求值/写面校验/
//! 继承复位/gCS 回读/动画写达走同一分派，canonical 串落槽（echo 即串化）。
//! 值形三类：单关键字白名单族（`KEYWORD_TABLE`）、组合文法族
//! （text-underline-position `[ under || [ left | right ] ]`）、函数/数值形
//! （initial-letter、link-parameters）。
//! <https://drafts.csswg.org/css-inline-3/#baseline-source-prop>
//! <https://drafts.csswg.org/css-color-adjust-1/#forced-color-adjust-prop>
//! <https://drafts.csswg.org/css-ui-4/#interactivity>
//! <https://drafts.fxtf.org/filter-effects-1/#ColorInterpolationFiltersProperty>
//!
//! 刀 k38352（wptfyi-css，2026-12-20）：数值族六属性并入同槽——orphans/
//! widows（css-break-3 `<integer [1,∞]>`）、hyphenate-limit-lines（css-text-4
//! `no-limit | <integer>`，WPT/Chrome parity 非 0 负整数才 invalid，语料 to:'0'
//! 合法且插值钳 [0,∞]）、zoom（css-viewport `normal | <number [0,∞]> |
//! <percentage>`，computed 折 number：normal≡1、100%≡1、legacy 0→1 fold，
//! 语料 from:'initial' at(0) 期望 '1'）、text-size-adjust（css-size-adjust
//! `auto | none | <percentage>`，负百分比 invalid）、stroke-color（fill-stroke
//! `<color>`，槽存原文、gCS 读点 resolve currentcolor 后 color_to_css 计算形
//! ——初值 transparent 计算形 `rgba(0, 0, 0, 0)`，语料 from:'initial' at(0)
//! 期望钉）。此前全无管道：interpolation-testcommon `CSS.supports` 前置门
//! 全灭（orphans 120F/widows 192F/zoom 202F/tsa 196F/stroke-color 172F/hll
//! 96F 六页 0P）。插值机械在 engine animation.rs k38352 严格臂（整数 lerp
//! round half towards +∞＋域钳、zoom number lerp＋0→1 fold、百分比 lerp＋
//! 钳 0、颜色 premultiplied lerp 委托 [`crate::animation` 侧 rule-color 臂]）。
//! <https://drafts.csswg.org/css-break-3/#widows-orphans>
//! <https://drafts.csswg.org/css-viewport/#zoom-property>
//! <https://drafts.csswg.org/css-size-adjust/#adjustment-control>
//! <https://drafts.fxtf.org/fill-stroke/#stroke-color>
//! <https://drafts.csswg.org/css-text-4/#propdef-hyphenate-limit-lines>

use super::computed_style::{ComputedStyle, KeywordExtras};

/// 单关键字白名单族：属性 → 合法关键字全集（canonical 小写形）。
const KEYWORD_TABLE: &[(&str, &[&str])] = &[
    // css-inline-3 §baseline-source-prop：auto | first | last（初值 auto）。
    ("baseline-source", &["auto", "first", "last"]),
    // css-inline-3 §alignment-baseline：初值 baseline。
    (
        "alignment-baseline",
        &[
            "baseline",
            "text-bottom",
            "alphabetic",
            "ideographic",
            "middle",
            "central",
            "mathematical",
            "text-top",
            "sub",
            "super",
        ],
    ),
    // css-inline-3 §dominant-baseline：初值 auto。
    (
        "dominant-baseline",
        &[
            "auto",
            "text-bottom",
            "alphabetic",
            "ideographic",
            "middle",
            "central",
            "mathematical",
            "text-top",
            "hanging",
        ],
    ),
    // css-color-adjust-1 §forced-color-adjust-prop：auto | none |
    // preserve-user-color（初值 auto）。
    ("forced-color-adjust", &["auto", "none", "preserve-user-color"]),
    // css-overflow-4 §scroll-axis-lock（草案）：auto | none（初值 auto）。
    ("scroll-axis-lock", &["auto", "none"]),
    // css-ui-4 §interactivity：auto | inert（初值 auto）。
    ("interactivity", &["auto", "inert"]),
    // filter-effects-1 §ColorInterpolationFiltersProperty：auto | linearRGB |
    // sRGB（初值 auto）。合法集存小写形（ASCII case-insensitive 解析），
    // canonical 规范拼写由 canonical_keyword 回映（linearRGB/sRGB 大小写敏感）。
    ("color-interpolation-filters", &["auto", "linearrgb", "srgb"]),
];

/// 是否 keyword_extras 表族属性（求值/写面/继承/串化分派守卫；k38352 数值族
/// 六属性并入同表分派）。
pub fn is_keyword_extra(prop: &str) -> bool {
    matches!(
        prop,
        "text-underline-position"
            | "baseline-source"
            | "alignment-baseline"
            | "dominant-baseline"
            | "forced-color-adjust"
            | "scroll-axis-lock"
            | "interactivity"
            | "color-interpolation-filters"
            | "initial-letter"
            | "link-parameters"
            | "orphans"
            | "widows"
            | "hyphenate-limit-lines"
            | "zoom"
            | "text-size-adjust"
            | "stroke-color"
    )
}

/// 是否继承属性（css-color-adjust-1 forced-color-adjust、filter-effects-1
/// color-interpolation-filters、css-text-decor-3 text-underline-position、
/// k38352 数值族（css-break-3 orphans/widows、css-text-4 hyphenate-limit-lines、
/// css-size-adjust text-size-adjust、fill-stroke stroke-color）Inherited: yes。
/// 刀 k38353 勘误：zoom 非继承（csswg-drafts#10872 决议——包含块层应用不参与
/// 继承，zoom-interpolation from [unset] at(0) expect 初值实证）；显式
/// `inherit` 强制拷父走 keyword_extras 拷臂，与继承性质无关）。其余初值即
/// 个体值不继承。
pub fn keyword_extra_inherited(prop: &str) -> bool {
    matches!(
        prop,
        "forced-color-adjust"
            | "color-interpolation-filters"
            | "text-underline-position"
            | "orphans"
            | "widows"
            | "hyphenate-limit-lines"
            | "text-size-adjust"
            | "stroke-color"
    )
}

/// 缺省（未声明且无继承）回读关键字。link-parameters 无规范初值关键字形——
/// 返 None，串化臂落既有裸 '' 尾形。stroke-color 返 None——gCS 读点专用臂
/// 产出计算形 `rgba(0, 0, 0, 0)`（initial transparent，语料 from:'initial'
/// at(0) 期望钉；关键字形不满足 harness 颜色比较通道）。
pub fn keyword_extra_initial(prop: &str) -> Option<&'static str> {
    match prop {
        "text-underline-position"
        | "baseline-source"
        | "dominant-baseline"
        | "forced-color-adjust"
        | "scroll-axis-lock"
        | "interactivity"
        | "color-interpolation-filters"
        | "text-size-adjust" => Some("auto"),
        "alignment-baseline" => Some("baseline"),
        "initial-letter" => Some("normal"),
        // css-break-3：orphans/widows 初值 2（语料 from:'initial' at(0) 期望 '2'）。
        "orphans" | "widows" => Some("2"),
        // css-viewport zoom：normal 初值，computed 折 number 1（语料
        // from:'initial' at(0) 期望 '1'——gCS 形即 number，非关键字）。
        "zoom" => Some("1"),
        // css-text-4：初值 no-limit（语料未测 initial 缺省形，表完备性）。
        "hyphenate-limit-lines" => Some("no-limit"),
        _ => None,
    }
}

/// 文法裁决 + canonical 串产出（落槽值）。关键字族大小写归一小写；
/// 组合/函数族保留原词法（双侧同源自洽 echo）。
pub fn parse_keyword_extra(prop: &str, value: &str) -> Option<String> {
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    match prop {
        // css-text-decor-3 §text-underline-position-prop：auto | from-font |
        // [ under || [ left | right ] ]（初值 auto）。
        "text-underline-position" => parse_text_underline_position(v),
        // css-inline-3 §initial-letter-styling：normal | <number [1,∞]>
        // <integer [1,∞]>?（初值 normal）。
        "initial-letter" => parse_initial_letter(v),
        // css-link-params（草案）：param( --<custom-ident> : <value> ) 形。
        "link-parameters" => parse_link_parameters(v),
        // k38352 数值族：css-break-3 `<integer [1,∞]>`（域钳求值侧——插值外推
        // 结果钳 [1,∞]，声明侧仅域下界拒）。
        "orphans" | "widows" => parse_integer_min(v, 1),
        // css-text-4 §propdef-hyphenate-limit-lines：no-limit | <integer>。
        // WPT/Chrome parity：非负整数合法（语料 to:'0' 过 supports 门且插值
        // 期望钳 [0,∞]，页注释「Only non-negative integers are valid」），
        // 负整数拒。
        "hyphenate-limit-lines" => {
            let lower = v.to_ascii_lowercase();
            if lower == "no-limit" {
                Some(lower)
            } else {
                parse_integer_min(v, 0)
            }
        }
        // css-viewport §zoom-property：normal | <number [0,∞]> | <percentage>。
        // computed 折 number（语料 from:'100%' at(0) 期望 '1'、from:'normal'
        // at(0.5) 期望 '2'）——normal≡1、100%≡1、legacy `zoom: 0`→1 fold
        //（语料 from:'1' at(-5) 注释钉：clamp ≥0 后 0 fold 为 1）；负值拒。
        "zoom" => parse_zoom_extra(v),
        // css-size-adjust §adjustment-control：auto | none | <percentage>。
        // 负百分比 invalid（写面既有文法门同口径——invalid 语料 reverse/0/
        // 10px/-100% 拒形）。
        "text-size-adjust" => parse_text_size_adjust_extra(v),
        // fill-stroke §stroke-color：`<color>`——parse_color_with_scheme 裁
        // 有效性，槽存 trim 原文（gCS 读点解析＋resolve currentcolor 出计算形；
        // 插值写达 rgb()/rgba() 计算串同门受理）。
        "stroke-color" => {
            if zero_css_parser::values::parse_color_with_scheme(v, false).is_some() {
                Some(v.trim().to_string())
            } else {
                None
            }
        }
        _ => {
            let lower = v.to_ascii_lowercase();
            KEYWORD_TABLE
                .iter()
                .find(|(n, _)| *n == prop)
                .and_then(|(_, words)| words.contains(&lower.as_str()).then_some(lower))
                .map(|lw| canonical_keyword(prop, &lw))
        }
    }
}

/// 规范串形：多数关键字 canonical 即小写；filter-effects-1 的 linearRGB/sRGB
/// 为大小写敏感规范拼写（SVG 沿革——解析 ASCII case-insensitive、computed
/// 值保留规范形，gCS 回读与 WPT 断言逐字符比较）。
fn canonical_keyword(prop: &str, lower: &str) -> String {
    match (prop, lower) {
        ("color-interpolation-filters", "linearrgb") => "linearRGB".to_string(),
        ("color-interpolation-filters", "srgb") => "sRGB".to_string(),
        _ => lower.to_string(),
    }
}

/// css-text-decor-3：`auto | from-font | [ under || [ left | right ] ]`——
/// under 与 left/right 顺序自由、各至多一次。canonical 按 under 在前。
fn parse_text_underline_position(v: &str) -> Option<String> {
    let lower = v.to_ascii_lowercase();
    if lower == "auto" || lower == "from-font" {
        return Some(lower);
    }
    let mut under = false;
    let mut side: Option<&str> = None;
    for t in lower.split_whitespace() {
        match t {
            "under" if !under => under = true,
            "left" if side.is_none() => side = Some("left"),
            "right" if side.is_none() => side = Some("right"),
            _ => return None,
        }
    }
    if !under && side.is_none() {
        return None;
    }
    let mut out = String::new();
    if under {
        out.push_str("under");
    }
    if let Some(s) = side {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(s);
    }
    Some(out)
}

/// css-inline-3：`normal | <number [1,∞]> [ drop | raise | <integer [1,∞]> ]?`
/// （`drop`/`raise` 关键字与 `<number>` 亦允许前置序）。
/// https://drafts.csswg.org/css-inline-3/#sizing-drop-initials
fn parse_initial_letter(v: &str) -> Option<String> {
    let lower = v.to_ascii_lowercase();
    if lower == "normal" {
        return Some(lower);
    }
    let tokens: Vec<&str> = lower.split_whitespace().collect();
    if tokens.is_empty() || tokens.len() > 2 {
        return None;
    }
    let parse_size = |s: &str| -> Option<f64> {
        let n: f64 = s.parse().ok()?;
        (n.is_finite() && n >= 1.0).then_some(n)
    };
    if tokens.len() == 1 {
        parse_size(tokens[0])?;
        return Some(tokens[0].to_string());
    }
    let (a, b) = (tokens[0], tokens[1]);
    if parse_size(a).is_some() {
        if matches!(b, "drop" | "raise") {
            return Some(format!("{a} {b}"));
        }
        let i: i64 = b.parse().ok()?;
        if i < 1 {
            return None;
        }
        return Some(format!("{a} {b}"));
    }
    if matches!(a, "drop" | "raise") && parse_size(b).is_some() {
        return Some(format!("{b} {a}"));
    }
    None
}

/// 将已规整的 `initial-letter` 计算值解析为 `(size, sink)` 行数对。
/// `normal` 返回 `None`；省略或 `drop` 时 `sink = size.floor().max(1.0)`；
/// `raise` 时 `sink = 1.0`。
/// https://drafts.csswg.org/css-inline-3/#sizing-drop-initials
pub fn parse_initial_letter_value(v: &str) -> Option<(f32, f32)> {
    let lower = v.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "normal" {
        return None;
    }
    let mut parts = lower.split_whitespace();
    let size_tok = parts.next()?;
    let size: f32 = size_tok.parse().ok()?;
    if !(size.is_finite() && size >= 1.0) {
        return None;
    }
    let sink = match parts.next() {
        None | Some("drop") => size.floor().max(1.0),
        Some("raise") => 1.0,
        Some(int_tok) => {
            let i: i64 = int_tok.parse().ok()?;
            if i < 1 {
                return None;
            }
            i as f32
        }
    };
    if parts.next().is_some() {
        return None;
    }
    Some((size, sink))
}

/// css-link-params（草案）轻文法：`param( --<custom-ident> : <value> )`——
/// 页语料 `param(--color: red)` 形。custom-ident 大小写敏感，值域保留原词法。
fn parse_link_parameters(v: &str) -> Option<String> {
    let inner = v.strip_prefix("param(")?.strip_suffix(')')?.trim();
    let colon = inner.find(':')?;
    let name = inner[..colon].trim();
    let value = inner[colon + 1..].trim();
    // --<custom-ident>：`--` 前缀 + 合法 ident 尾（字母/数字/-/_）；值非空。
    if !(name.len() > 2
        && name.starts_with("--")
        && name[2..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && !value.is_empty())
    {
        return None;
    }
    Some(v.to_string())
}

/// k38352：`<integer [min,∞]>` 文法——整数解析（容忍 `10`/`+10` 形，小数
/// 拒）＋域下界拒（orphans/widows min=1、hyphenate-limit-lines min=0）。
/// canonical 即整数十进制串。
fn parse_integer_min(v: &str, min: i64) -> Option<String> {
    let n: i64 = v.parse().ok()?;
    if n < min {
        return None;
    }
    Some(n.to_string())
}

/// k38352：css-viewport zoom——`normal | <number [0,∞]> | <percentage>`，
/// canonical 折 number（normal≡1、100%≡n/100、0→1 legacy fold）。插值写达
/// number 串（'0.7'/'2'）同门受理。
fn parse_zoom_extra(v: &str) -> Option<String> {
    let lower = v.to_ascii_lowercase();
    if lower == "normal" {
        return Some("1".to_string());
    }
    let n = if let Some(pct) = lower.strip_suffix('%') {
        pct.trim().parse::<f64>().ok()? / 100.0
    } else {
        lower.parse::<f64>().ok()?
    };
    if !n.is_finite() || n < 0.0 {
        return None;
    }
    // legacy `zoom: 0`→1 fold（csswg-drafts #10872 parity；语料
    // from:'1' at(-5) 注释钉 clamp 后 0 fold 1）。
    Some(format_zoom_number(if n <= f64::EPSILON { 1.0 } else { n }))
}

/// zoom number canonical：f64 最短 Display（1.0→"1"、0.7→"0.7"、2.5→"2.5"，
/// 与语料期望形逐字符恒等）。
fn format_zoom_number(n: f64) -> String {
    format!("{}", n)
}

/// k38352：css-size-adjust text-size-adjust——`auto | none | <percentage>`
/// （负百分比 invalid；纯 number/length 拒——invalid 语料 '0'/'10px' 拒形）。
/// canonical 百分比保 trim 原文（插值写达 '63%' 同门受理）。
fn parse_text_size_adjust_extra(v: &str) -> Option<String> {
    let lower = v.to_ascii_lowercase();
    if lower == "auto" || lower == "none" {
        return Some(lower);
    }
    let pct = lower.strip_suffix('%')?.trim().parse::<f64>().ok()?;
    if !pct.is_finite() || pct < 0.0 {
        return None;
    }
    Some(v.trim().to_string())
}

/// 落槽（canonical 串）。`Arc::make_mut` 写时复制（共享空表起步零分配）。
pub fn store(style: &mut ComputedStyle, prop: &str, canonical: String) {
    std::sync::Arc::make_mut(&mut style.keyword_extras).insert(prop.to_string(), canonical);
}

/// 复位（显式 initial/unset/`all` 展开路径）——移除槽位即回 initial
///（串化臂缺省回各属性 initial 关键字）。
pub fn reset(style: &mut ComputedStyle, prop: &str) {
    std::sync::Arc::make_mut(&mut style.keyword_extras).remove(prop);
}

/// 继承拷父（inherit.rs k38351 继承族臂消费）。父无槽位则子保持缺席态。
pub fn inherit_into(parent: &ComputedStyle, child: &mut KeywordExtras, prop: &str) {
    if let Some(v) = parent.keyword_extras.get(prop) {
        std::sync::Arc::make_mut(child).insert(prop.to_string(), v.clone());
    }
}

#[cfg(test)]
mod k38351_keyword_extras_pins {
    //! 刀 k38351 钉测：keyword_extras 文法表与槽位生命周期（style-system 层——
    //! 解析/求值/写面校验/继承复位单源；引擎 apply→串化往返钉见
    //! engine/js_dom_bridge/computed_style.rs k38351 钉）。

    use super::super::apply::{apply_property_value, validate_decl_value};
    use super::super::computed_style::ComputedStyle;
    use super::super::inherit::{apply_initial_value, inherit_property};
    use super::{is_keyword_extra, keyword_extra_inherited, parse_initial_letter_value, parse_keyword_extra};

    /// 文法表族：解析 case-insensitive、canonical 规范拼写回映、非法拒。
    #[test]
    fn keyword_table_parse_canonical_and_rejects() {
        // 大小写不敏感解析＋规范形保留（filter-effects-1 linearRGB/sRGB）。
        assert_eq!(
            parse_keyword_extra("color-interpolation-filters", "sRGB").as_deref(),
            Some("sRGB")
        );
        assert_eq!(
            parse_keyword_extra("color-interpolation-filters", "linearrgb").as_deref(),
            Some("linearRGB")
        );
        assert_eq!(
            parse_keyword_extra("color-interpolation-filters", "AUTO").as_deref(),
            Some("auto")
        );
        assert_eq!(parse_keyword_extra("color-interpolation-filters", "p3"), None);
        assert_eq!(
            parse_keyword_extra("dominant-baseline", "Middle").as_deref(),
            Some("middle")
        );
        assert_eq!(
            parse_keyword_extra("dominant-baseline", "hanging").as_deref(),
            Some("hanging")
        );
        assert_eq!(parse_keyword_extra("interactivity", "inert").as_deref(), Some("inert"));
        assert_eq!(
            parse_keyword_extra("forced-color-adjust", "preserve-user-color").as_deref(),
            Some("preserve-user-color")
        );
        assert_eq!(
            parse_keyword_extra("baseline-source", "first").as_deref(),
            Some("first")
        );
        assert_eq!(
            parse_keyword_extra("alignment-baseline", "central").as_deref(),
            Some("central")
        );
        // 非法值与空值拒收。
        assert_eq!(parse_keyword_extra("forced-color-adjust", " garbage "), None);
        assert_eq!(parse_keyword_extra("scroll-axis-lock", ""), None);
        assert_eq!(parse_keyword_extra("baseline-source", "auto first"), None);
    }

    /// 组合/函数族文法：text-underline-position 组合顺序自由＋重复拒；
    /// initial-letter 数值域；link-parameters param() 形。
    #[test]
    fn combo_and_function_forms() {
        // [ under || [ left | right ] ]：顺序自由，canonical under 在前。
        assert_eq!(
            parse_keyword_extra("text-underline-position", "left under").as_deref(),
            Some("under left")
        );
        assert_eq!(
            parse_keyword_extra("text-underline-position", "UNDER").as_deref(),
            Some("under")
        );
        assert_eq!(
            parse_keyword_extra("text-underline-position", "from-font").as_deref(),
            Some("from-font")
        );
        assert_eq!(
            parse_keyword_extra("text-underline-position", "auto").as_deref(),
            Some("auto")
        );
        assert_eq!(parse_keyword_extra("text-underline-position", "under left right"), None);
        // initial-letter：normal | <number [1,∞]> [ drop | raise | <integer [1,∞]> ]?。
        assert_eq!(parse_keyword_extra("initial-letter", "123").as_deref(), Some("123"));
        assert_eq!(parse_keyword_extra("initial-letter", "3 2").as_deref(), Some("3 2"));
        assert_eq!(
            parse_keyword_extra("initial-letter", "3 drop").as_deref(),
            Some("3 drop")
        );
        assert_eq!(
            parse_keyword_extra("initial-letter", "3 raise").as_deref(),
            Some("3 raise")
        );
        assert_eq!(
            parse_keyword_extra("initial-letter", "drop 2.5").as_deref(),
            Some("2.5 drop")
        );
        assert_eq!(parse_initial_letter_value("3 drop"), Some((3.0, 3.0)));
        assert_eq!(parse_initial_letter_value("2.5 drop"), Some((2.5, 2.0)));
        assert_eq!(parse_initial_letter_value("3 raise"), Some((3.0, 1.0)));
        assert_eq!(parse_initial_letter_value("3 2"), Some((3.0, 2.0)));
        assert_eq!(parse_initial_letter_value("normal"), None);
        assert_eq!(
            parse_keyword_extra("initial-letter", "normal").as_deref(),
            Some("normal")
        );
        assert_eq!(parse_keyword_extra("initial-letter", "0.5"), None);
        assert_eq!(parse_keyword_extra("initial-letter", "3 0"), None);
        assert_eq!(parse_keyword_extra("initial-letter", "drop"), None);
        assert_eq!(parse_keyword_extra("initial-letter", "drop raise"), None);
        // link-parameters：param( --<custom-ident> : <value> )。
        assert!(parse_keyword_extra("link-parameters", "param(--color: red)").is_some());
        assert_eq!(parse_keyword_extra("link-parameters", "param(color: red)"), None);
        assert_eq!(parse_keyword_extra("link-parameters", "param(--x)"), None);
        // 分派守卫与继承面注册一致。
        assert!(is_keyword_extra("text-underline-position") && is_keyword_extra("link-parameters"));
        assert!(!is_keyword_extra("line-break"));
        assert!(keyword_extra_inherited("forced-color-adjust"));
        assert!(!keyword_extra_inherited("initial-letter"));
    }

    /// 刀 k38352 数值族文法：整数域钳（orphans/widows ≥1、hll ≥0 且 no-limit）、
    /// zoom 折 number（normal/pct/0-fold）、text-size-adjust 百分比域、
    /// stroke-color 颜色受理。
    #[test]
    fn k38352_numeric_family_grammar() {
        // orphans/widows：<integer [1,∞]>。
        assert_eq!(parse_keyword_extra("orphans", "20").as_deref(), Some("20"));
        assert_eq!(parse_keyword_extra("widows", "10").as_deref(), Some("10"));
        assert_eq!(parse_keyword_extra("orphans", "0"), None);
        assert_eq!(parse_keyword_extra("widows", "-3"), None);
        assert_eq!(parse_keyword_extra("orphans", "2.5"), None);
        // hyphenate-limit-lines：no-limit | <integer [0,∞]>（WPT parity——语料
        // to:'0' 过 supports 门）。
        assert_eq!(parse_keyword_extra("hyphenate-limit-lines", "0").as_deref(), Some("0"));
        assert_eq!(
            parse_keyword_extra("hyphenate-limit-lines", "no-limit").as_deref(),
            Some("no-limit")
        );
        assert_eq!(parse_keyword_extra("hyphenate-limit-lines", "-1"), None);
        // zoom：normal≡1、百分比折 number、0→1 legacy fold、负值拒。
        assert_eq!(parse_keyword_extra("zoom", "normal").as_deref(), Some("1"));
        assert_eq!(parse_keyword_extra("zoom", "100%").as_deref(), Some("1"));
        assert_eq!(parse_keyword_extra("zoom", "300%").as_deref(), Some("3"));
        assert_eq!(parse_keyword_extra("zoom", "0.5").as_deref(), Some("0.5"));
        assert_eq!(parse_keyword_extra("zoom", "0").as_deref(), Some("1"));
        assert_eq!(parse_keyword_extra("zoom", "-0.3"), None);
        // text-size-adjust：auto | none | <percentage>；负/纯 number 拒。
        assert_eq!(parse_keyword_extra("text-size-adjust", "50%").as_deref(), Some("50%"));
        assert_eq!(parse_keyword_extra("text-size-adjust", "none").as_deref(), Some("none"));
        assert_eq!(parse_keyword_extra("text-size-adjust", "-100%"), None);
        assert_eq!(parse_keyword_extra("text-size-adjust", "10px"), None);
        assert_eq!(parse_keyword_extra("text-size-adjust", "0"), None);
        // stroke-color：<color> 受理、槽存 trim 原文、非色拒。
        assert_eq!(parse_keyword_extra("stroke-color", " green ").as_deref(), Some("green"));
        assert_eq!(
            parse_keyword_extra("stroke-color", "rgba(0, 255, 0, 0.75)").as_deref(),
            Some("rgba(0, 255, 0, 0.75)")
        );
        assert_eq!(parse_keyword_extra("stroke-color", "bogus"), None);
        // initial 形（gCS 缺席臂同源）。
        assert_eq!(super::keyword_extra_initial("orphans"), Some("2"));
        assert_eq!(super::keyword_extra_initial("zoom"), Some("1"));
        assert_eq!(super::keyword_extra_initial("hyphenate-limit-lines"), Some("no-limit"));
        assert_eq!(super::keyword_extra_initial("stroke-color"), None);
        // 刀 k38353 勘误：zoom 非继承（csswg-drafts#10872——unset 落初值、
        // 显式 inherit 走拷臂强制拷父），其余五属性继承。
        assert!(super::keyword_extra_inherited("orphans") && super::keyword_extra_inherited("stroke-color"));
        assert!(!super::keyword_extra_inherited("zoom"));
    }

    /// 槽位生命周期：求值落槽→写面校验同源→initial/unset 复位→继承拷臂；
    /// 拒收值槽位不动（k177 委托臂同契约宁缺勿错）。
    #[test]
    fn slot_lifecycle_apply_validate_reset_inherit() {
        let mut st = ComputedStyle::default();
        // 求值臂：合法落槽、非法拒且槽位不动。
        assert!(apply_property_value(&mut st, "text-underline-position", "under left"));
        assert_eq!(
            st.keyword_extras.get("text-underline-position").map(String::as_str),
            Some("under left")
        );
        assert!(!apply_property_value(&mut st, "text-underline-position", " bogus "));
        assert_eq!(
            st.keyword_extras.get("text-underline-position").map(String::as_str),
            Some("under left")
        );
        // 写面校验与求值同源。
        assert!(validate_decl_value("dominant-baseline", "middle"));
        assert!(!validate_decl_value("dominant-baseline", "bogus"));
        // initial 复位：移除槽位即回缺席态。
        assert!(apply_initial_value(&mut st, "text-underline-position"));
        assert!(!st.keyword_extras.contains_key("text-underline-position"));
        // 继承族：父有槽位拷入，父缺席子保持缺席。
        let mut parent = ComputedStyle::default();
        assert!(apply_property_value(&mut parent, "forced-color-adjust", "none"));
        let mut child = ComputedStyle::default();
        assert!(inherit_property(&parent, &mut child, "forced-color-adjust"));
        assert_eq!(
            child.keyword_extras.get("forced-color-adjust").map(String::as_str),
            Some("none")
        );
        let mut child2 = ComputedStyle::default();
        assert!(inherit_property(&parent, &mut child2, "text-underline-position"));
        assert!(!child2.keyword_extras.contains_key("text-underline-position"));
        // 缺席态回读走 initial 关键字（引擎串化臂缺省臂同源表）。
        assert_eq!(super::keyword_extra_initial("text-underline-position"), Some("auto"));
        assert_eq!(super::keyword_extra_initial("alignment-baseline"), Some("baseline"));
        assert_eq!(super::keyword_extra_initial("link-parameters"), None);
    }

    /// 刀 k38353 继承族拷父臂：六数值属性 inherit_property 拷父槽（默认继承
    /// 填充循环与显式 inherit/unset 关键字同消费口——k38352 面缺臂落 no-op，
    /// orphans: inherit 回初值、zoom-interpolation from [inherit] 全挂实证）。
    /// 父无槽位＝子保持缺席态（拷臂 no-op，initial 由串化臂缺省承担）。
    #[test]
    fn k38353_inherited_extras_copy_parent_slot() {
        let mut parent = ComputedStyle::default();
        assert!(apply_property_value(&mut parent, "orphans", "7"));
        assert!(apply_property_value(&mut parent, "zoom", "300%"));
        assert!(apply_property_value(&mut parent, "stroke-color", "rgb(1, 2, 3)"));
        let mut child = ComputedStyle::default();
        for p in [
            "orphans",
            "widows",
            "hyphenate-limit-lines",
            "zoom",
            "text-size-adjust",
            "stroke-color",
        ] {
            assert!(inherit_property(&parent, &mut child, p), "{p} inherit arm");
            assert_eq!(
                child.keyword_extras.get(p),
                parent.keyword_extras.get(p),
                "{p} slot copy"
            );
        }
        // 父无槽位：拷臂 no-op＝缺席态。
        let mut child2 = ComputedStyle::default();
        assert!(inherit_property(&ComputedStyle::default(), &mut child2, "orphans"));
        assert!(!child2.keyword_extras.contains_key("orphans"));
    }
}
