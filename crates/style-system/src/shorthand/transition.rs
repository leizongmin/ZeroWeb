//! `transition` / `animation` 简写展开族（从 `mod.rs` 抽出，run-rules §5 文件大小控制）。
//!
//! 含 `expand_transition` / `expand_animation` + 其私有辅助（parse_single_transition /
//! parse_single_animation / split_top_level_commas / is_time_value /
//! is_timing_function_keyword / is_animation_direction / is_animation_fill_mode /
//! is_animation_play_state）。仅 `expand_transition` / `expand_animation` 对外
//!（`pub(super)`，供 `mod.rs::expand_one` 调度）；其余为族内私有。共享的
//! `split_outside_parens` 仍留在 `mod.rs`（border-image / list-style 亦用），经 `use super::` 引用。

use super::{MatchingDecl, matches_css_wide_keyword, split_outside_parens, wide_keyword_to_longhands};

/// 展开 transition 简写。
///
/// CSS `transition` 简写格式为：
/// `transition: [property] [duration] [timing-function] [delay] [behavior]`
///
/// 简化实现：解析空格分隔的标记，识别类型：
/// - 时间值（带 s/ms 后缀）→ duration 或 delay
/// - timing-function 关键字 → timing-function
/// - behavior 关键字（normal|allow-discrete）→ transition-behavior
/// - 其他 → property
pub(super) fn expand_transition(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    let value = value.trim();
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(
            value,
            &[
                "transition-property",
                "transition-duration",
                "transition-timing-function",
                "transition-delay",
                "transition-behavior",
            ],
            important,
            specificity,
        );
    }

    if value.eq_ignore_ascii_case("none") {
        return vec![
            mk("transition-property", "none"),
            mk("transition-duration", "0s"),
            mk("transition-timing-function", "ease"),
            mk("transition-delay", "0s"),
            mk("transition-behavior", "normal"),
        ];
    }

    // R2307：CSS Transitions — `transition: <single-transition>#`（逗号分隔多过渡）。
    // 顶层逗号分割（paren-aware：cubic-bezier(...)/steps(...) 内部逗号保持一体），
    // 每条单独解析，各 longhand 跨条目用 ", " 连接（longhand apply 已按逗号 split 成 Vec）。
    let mut entries = split_top_level_commas(value);
    if entries.is_empty() {
        entries.push(String::new());
    }
    let mut properties = Vec::with_capacity(entries.len());
    let mut durations = Vec::with_capacity(entries.len());
    let mut timings = Vec::with_capacity(entries.len());
    let mut delays = Vec::with_capacity(entries.len());
    let mut behaviors = Vec::with_capacity(entries.len());
    for entry in &entries {
        let Some((p, d, ti, de, be)) = parse_single_transition(entry) else {
            return vec![];
        };
        properties.push(p);
        durations.push(d);
        timings.push(ti);
        delays.push(de);
        behaviors.push(be);
    }

    let properties_str = properties.join(", ");
    let durations_str = durations.join(", ");
    let timings_str = timings.join(", ");
    let delays_str = delays.join(", ");
    let behaviors_str = behaviors.join(", ");
    vec![
        mk("transition-property", &properties_str),
        mk("transition-duration", &durations_str),
        mk("transition-timing-function", &timings_str),
        mk("transition-delay", &delays_str),
        mk("transition-behavior", &behaviors_str),
    ]
}

/// 解析单个 transition 条目（不含顶层逗号）→ (property, duration, timing, delay, behavior)。
/// 空白条目或重复组件返回 `None`，由上层丢弃整条 shorthand。
fn parse_single_transition(entry: &str) -> Option<(String, String, String, String, String)> {
    let tokens = split_outside_parens(entry);
    if tokens.is_empty() {
        return None;
    }
    let mut property = "all".to_string();
    let mut duration = "0s".to_string();
    let mut timing = "ease".to_string();
    let mut delay = "0s".to_string();
    let mut behavior = "normal".to_string();
    let mut found_time_count = 0u32;
    let mut found_timing = false;
    let mut found_property = false;
    let mut found_behavior = false;

    for token in &tokens {
        let t = token.trim();
        if t.is_empty() {
            continue;
        }
        // 判断是否为时间值（duration/delay）
        if is_time_value(t) {
            found_time_count += 1;
            if found_time_count == 1 {
                // R3882：第一个时间位是 duration——非负（CSS Animations/Transitions：
                // duration 负值非法）。is_time_value 放宽负号是为第二个位（delay）。
                if zero_css_parser::values::parse_time(t).is_some_and(|secs| secs < 0.0) {
                    return None;
                }
                duration = t.to_string();
            } else if found_time_count == 2 {
                delay = t.to_string();
            } else {
                return None;
            }
        } else if zero_css_parser::values::parse_timing_function(t).is_some() {
            if found_timing {
                return None;
            }
            timing = t.to_string();
            found_timing = true;
        } else if is_transition_behavior_keyword(t) {
            // https://drafts.csswg.org/css-transitions-2/#transition-behavior-property
            // `normal | allow-discrete`——均为合法 ident，须在 property 分支之前识别。
            if found_behavior {
                return None;
            }
            behavior = t.to_string();
            found_behavior = true;
        } else {
            if found_property || !is_transition_property_ident(t) {
                return None;
            }
            property = t.to_string();
            found_property = true;
        }
    }
    Some((property, duration, timing, delay, behavior))
}

/// 检查字符串是否为 transition-behavior 关键字（`normal | allow-discrete`）。
fn is_transition_behavior_keyword(s: &str) -> bool {
    let t = s.trim();
    t.eq_ignore_ascii_case("normal") || t.eq_ignore_ascii_case("allow-discrete")
}

/// 顶层逗号分割（paren-aware：括号内逗号不分割，保留 cubic-bezier()/steps() 一体）。
fn split_top_level_commas(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut current = String::new();
    for ch in s.chars() {
        match ch {
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth -= 1;
                current.push(ch);
            }
            ',' if depth == 0 => {
                parts.push(current.trim().to_string());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    parts.push(current.trim().to_string());
    parts
}

/// 检查字符串是否为 CSS 时间值。
///
/// R3882：接受**负**时间——`animation`/`transition` 简写的第二个时间位是 delay，
/// 负 delay 合法（CSS Animations §animation-delay：负值使动画在时间轴上前跳）。
/// 旧实现复用 parse_animation_duration（非负把关）→ 简写里的负 delay 落到
/// animation-name 分支失败 → 整条 shorthand 被丢弃。负 duration 仍被 longhand
/// 解析（parse_animation_duration ≥0）拒绝，回退默认 0s，语义不受影响。
fn is_time_value(s: &str) -> bool {
    zero_css_parser::values::parse_time(s).is_some()
}

// https://drafts.csswg.org/css-transitions-1/#transition-property-property
// `<single-transition-property> = all | <custom-ident>`——custom-ident 排除
// css-wide keyword（CSS Values 4 §custom-idents）：`transition: initial 1s`
// 类组件位 css-wide 形整条拒绝（WPT transition-invalid.html 锚定）。
fn is_transition_property_ident(token: &str) -> bool {
    let t = token.trim();
    if matches_css_wide_keyword(t) {
        return false;
    }
    t.eq_ignore_ascii_case("all") || t.eq_ignore_ascii_case("none") || is_css_ident(t)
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

/// 展开 animation 简写。
///
/// CSS `animation` 简写格式：
/// `animation: [name] [duration] [timing-function] [delay] [iteration-count] [direction] [fill-mode] [play-state]`
///
/// 简化实现：按空格分割，根据值的类型推断对应的子属性。
pub(super) fn expand_animation(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    let value = value.trim();
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(
            value,
            &[
                "animation-name",
                "animation-duration",
                "animation-timing-function",
                "animation-delay",
                "animation-iteration-count",
                "animation-direction",
                "animation-fill-mode",
                "animation-play-state",
                "animation-timeline",
                "animation-range-start",
                "animation-range-end",
            ],
            important,
            specificity,
        );
    }

    // 特殊值 "none" 表示无动画（R2354：关键字大小写不敏感）
    if value.eq_ignore_ascii_case("none") {
        return vec![
            mk("animation-name", "none"),
            mk("animation-duration", "0s"),
            mk("animation-timing-function", "ease"),
            mk("animation-delay", "0s"),
            mk("animation-iteration-count", "1"),
            mk("animation-direction", "normal"),
            mk("animation-fill-mode", "none"),
            mk("animation-play-state", "running"),
            mk("animation-timeline", "auto"),
            mk("animation-range-start", "normal"),
            mk("animation-range-end", "normal"),
        ];
    }

    // R2307：CSS Animations — `animation: <single-animation>#`（逗号分隔多动画）。
    // 顶层逗号分割（paren-aware），每条单独解析，各 longhand 跨条目用 ", " 连接。
    let mut entries = split_top_level_commas(value);
    if entries.is_empty() {
        entries.push(String::new());
    }
    let mut names = Vec::with_capacity(entries.len());
    let mut durations = Vec::with_capacity(entries.len());
    let mut timings = Vec::with_capacity(entries.len());
    let mut delays = Vec::with_capacity(entries.len());
    let mut iteration_counts = Vec::with_capacity(entries.len());
    let mut directions = Vec::with_capacity(entries.len());
    let mut fill_modes = Vec::with_capacity(entries.len());
    let mut play_states = Vec::with_capacity(entries.len());
    for entry in &entries {
        let Some((n, d, ti, de, ic, di, fm, ps)) = parse_single_animation(entry) else {
            return vec![];
        };
        names.push(n);
        durations.push(d);
        timings.push(ti);
        delays.push(de);
        iteration_counts.push(ic);
        directions.push(di);
        fill_modes.push(fm);
        play_states.push(ps);
    }

    vec![
        mk("animation-name", &names.join(", ")),
        mk("animation-duration", &durations.join(", ")),
        mk("animation-timing-function", &timings.join(", ")),
        mk("animation-delay", &delays.join(", ")),
        mk("animation-iteration-count", &iteration_counts.join(", ")),
        mk("animation-direction", &directions.join(", ")),
        mk("animation-fill-mode", &fill_modes.join(", ")),
        mk("animation-play-state", &play_states.join(", ")),
        mk("animation-timeline", "auto"),
        mk("animation-range-start", "normal"),
        mk("animation-range-end", "normal"),
    ]
}

/// 解析单个 animation 条目（不含顶层逗号）→ 8 个 longhand 值。
/// 空白条目或重复组件返回 `None`，由上层丢弃整条 shorthand。
fn parse_single_animation(entry: &str) -> Option<(String, String, String, String, String, String, String, String)> {
    let tokens = split_outside_parens(entry);
    if tokens.is_empty() {
        return None;
    }
    let mut name = "none".to_string();
    let mut duration = "0s".to_string();
    let mut timing = "ease".to_string();
    let mut delay = "0s".to_string();
    let mut iteration_count = "1".to_string();
    let mut direction = "normal".to_string();
    let mut fill_mode = "none".to_string();
    let mut play_state = "running".to_string();
    let mut found_time_count = 0u32;
    let mut found_timing = false;
    let mut found_iteration_count = false;
    let mut found_direction = false;
    let mut found_fill_mode = false;
    let mut found_play_state = false;
    let mut found_name = false;

    for token in &tokens {
        let t = token.trim();
        if t.is_empty() {
            continue;
        }

        // 时间值（duration/delay）；css-animations-2 §propdef-animation-duration
        // 允许 `auto` 独占 duration 位（delay 位仍仅 <time>）。
        if t.eq_ignore_ascii_case("auto") && found_time_count == 0 {
            found_time_count = 1;
            duration = "auto".to_string();
        } else if is_time_value(t) {
            found_time_count += 1;
            if found_time_count == 1 {
                // R3882：第一个时间位是 duration——非负（CSS Animations/Transitions：
                // duration 负值非法）。is_time_value 放宽负号是为第二个位（delay）。
                if zero_css_parser::values::parse_time(t).is_some_and(|secs| secs < 0.0) {
                    return None;
                }
                duration = t.to_string();
            } else if found_time_count == 2 {
                delay = t.to_string();
            } else {
                return None;
            }
        } else if zero_css_parser::values::parse_timing_function(t).is_some() {
            if found_timing {
                return None;
            }
            timing = t.to_string();
            found_timing = true;
        } else if zero_css_parser::values::parse_animation_iteration_count(t).is_some() {
            if found_iteration_count {
                return None;
            }
            iteration_count = "infinite".to_string();
            if !t.eq_ignore_ascii_case("infinite") {
                iteration_count = t.to_string();
            }
            found_iteration_count = true;
        } else if is_animation_direction(t) {
            if found_direction {
                return None;
            }
            direction = t.to_string();
            found_direction = true;
        } else if is_animation_fill_mode(t) {
            if found_fill_mode {
                if !found_name && fill_mode.eq_ignore_ascii_case("none") {
                    found_name = true;
                } else {
                    return None;
                }
            }
            fill_mode = t.to_string();
            found_fill_mode = true;
        } else if is_animation_play_state(t) {
            if found_play_state {
                return None;
            }
            play_state = t.to_string();
            found_play_state = true;
        } else if t.parse::<f64>().is_ok() {
            return None;
        } else {
            // 其他 → animation-name
            if found_name || zero_css_parser::values::parse_animation_name(t).is_none() {
                return None;
            }
            name = t.to_string();
            found_name = true;
        }
    }
    Some((
        name,
        duration,
        timing,
        delay,
        iteration_count,
        direction,
        fill_mode,
        play_state,
    ))
}

/// 检查字符串是否为 animation-direction 关键字。
fn is_animation_direction(s: &str) -> bool {
    matches!(s, "normal" | "reverse" | "alternate" | "alternate-reverse")
}

/// 检查字符串是否为 animation-fill-mode 关键字。
fn is_animation_fill_mode(s: &str) -> bool {
    matches!(s, "none" | "forwards" | "backwards" | "both")
}

/// 检查字符串是否为 animation-play-state 关键字。
fn is_animation_play_state(s: &str) -> bool {
    matches!(s, "running" | "paused")
}
