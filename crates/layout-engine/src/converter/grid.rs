use taffy::prelude::*;
use zero_css_parser::values::LengthValue;
use zero_css_parser::{Token, Tokenizer};
use zero_style_system::{GridAutoFlowValue, GridLineValue};

#[cfg(test)]
pub(super) fn parse_grid_tracks(value: &Option<String>) -> Vec<taffy::style::GridTemplateComponent<String>> {
    parse_grid_tracks_with_context(value, 16.0, 0.0, 0.0)
}

#[cfg(test)]
pub(super) fn parse_grid_tracks_with_context(
    value: &Option<String>,
    font_size: f32,
    vw: f32,
    vh: f32,
) -> Vec<taffy::style::GridTemplateComponent<String>> {
    parse_grid_template_with_context(value, font_size, vw, vh).0
}

/// 将轨道尺寸与同一显式网格线上定义的名称一并转换。
///
/// CSS Grid named lines are annotations at track boundaries. Preserve them in Taffy's
/// parallel line-name list so its named-line resolver can place items by name.
// https://drafts.csswg.org/css-grid-2/#typedef-line-names
pub(super) fn parse_grid_template_with_context(
    value: &Option<String>,
    font_size: f32,
    vw: f32,
    vh: f32,
) -> (Vec<taffy::style::GridTemplateComponent<String>>, Vec<Vec<String>>) {
    let Some(value) = value else {
        return (vec![], vec![]);
    };

    let tokens = tokenize_track_list(value);
    let mut tracks = Vec::new();
    let mut line_names = vec![Vec::new()];

    for token in tokens {
        if is_grid_line_names_token(&token) {
            if let Some(names) = parse_grid_line_names(&token) {
                line_names.last_mut().expect("initial line name set").extend(names);
            }
            continue;
        }
        if let Some(inner) = grid_track_function_inner(&token, "repeat") {
            let (repeat_tracks, repeat_line_names) = parse_repeat_with_context(inner, font_size, vw, vh);
            let auto_repeat = repeat_tracks.len() == 1
                && matches!(
                    repeat_tracks.first(),
                    Some(taffy::style::GridTemplateComponent::Repeat(_))
                );
            tracks.extend(repeat_tracks);
            if auto_repeat {
                // The repetition owns its internal line names; this set is the line after it.
                line_names.push(Vec::new());
            } else if let Some((first, rest)) = repeat_line_names.split_first() {
                line_names
                    .last_mut()
                    .expect("initial line name set")
                    .extend(first.iter().cloned());
                line_names.extend(rest.iter().cloned());
            } else if !tracks.is_empty() {
                line_names.push(Vec::new());
            }
        } else {
            tracks.push(parse_single_track_with_context(&token, font_size, vw, vh));
            line_names.push(Vec::new());
        }
    }

    (tracks, line_names)
}

pub(super) fn parse_grid_line_names(token: &str) -> Option<Vec<String>> {
    let names = token.strip_prefix('[')?.strip_suffix(']')?;
    let mut parsed = Vec::new();
    for token in Tokenizer::new(names).collect_tokens() {
        match token {
            Token::Ident(name) => parsed.push(name.to_string()),
            Token::Whitespace | Token::Comment(_) | Token::Eof => {}
            _ => return None,
        }
    }
    (!parsed.is_empty()).then_some(parsed)
}

pub(super) fn parse_grid_line_name_sets(tokens: &[String]) -> Vec<Vec<String>> {
    let mut line_names = vec![Vec::new()];
    for token in tokens {
        if is_grid_line_names_token(token) {
            if let Some(names) = parse_grid_line_names(token) {
                line_names.last_mut().expect("initial line name set").extend(names);
            }
        } else {
            line_names.push(Vec::new());
        }
    }
    line_names
}

/// 将 grid track 列表字符串拆分为独立的 token。
///
/// 与 `split_whitespace` 不同，此函数会识别括号边界，
/// 将 `repeat(...)` 和 `minmax(...)` 保持为单个 token。
pub(super) fn tokenize_track_list(value: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut depth: u32 = 0;
    let mut line_names = false;

    for ch in value.chars() {
        match ch {
            '[' if !line_names => {
                line_names = true;
                current.push(ch);
            }
            '[' => current.push(ch),
            ']' if line_names => {
                line_names = false;
                current.push(ch);
            }
            ']' => current.push(ch),
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            c if c.is_whitespace() && depth == 0 && !line_names => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            _ => {
                current.push(ch);
            }
        }
    }

    if !current.is_empty() {
        tokens.push(current);
    }

    tokens
}

pub(super) fn is_grid_line_names_token(token: &str) -> bool {
    token.starts_with('[') && token.ends_with(']')
}

/// 解析 repeat() 函数内部内容为 track sizing function 列表。
///
/// 格式：`3, 100px` 或 `auto-fill, 200px` 或 `2, 1fr auto`。
///
/// 对于 auto-fill/auto-fit，生成 `TrackSizingFunction::Repeat` 变体，
/// 利用 taffy 原生的 auto-fill 支持，根据容器宽度自动计算轨道数量。
/// 对于固定次数，直接展开为对应数量的轨道。
#[cfg(test)]
pub(super) fn parse_repeat(inner: &str) -> Vec<taffy::style::GridTemplateComponent<String>> {
    parse_repeat_with_context(inner, 16.0, 0.0, 0.0).0
}

pub(super) fn parse_repeat_with_context(
    inner: &str,
    font_size: f32,
    vw: f32,
    vh: f32,
) -> (Vec<taffy::style::GridTemplateComponent<String>>, Vec<Vec<String>>) {
    use taffy::style::{GridTemplateComponent, GridTemplateRepetition, RepetitionCount, TrackSizingFunction};

    // 找到第一个不在括号内的逗号
    let comma_pos = find_top_level_comma(inner);
    let Some(comma_pos) = comma_pos else {
        return (vec![TrackSizingFunction::AUTO.into()], vec![Vec::new(), Vec::new()]);
    };

    let count_str = inner[..comma_pos].trim();
    let track_list_str = inner[comma_pos + 1..].trim();

    // 解析内部 track 列表为 TrackSizingFunction（非重复型，0.9.2 = MinMax）
    let inner_tokens = tokenize_track_list(track_list_str);
    let inner_tracks: Vec<TrackSizingFunction> = inner_tokens
        .iter()
        .filter(|token| !is_grid_line_names_token(token))
        .map(|t| parse_single_track_as_non_repeated(t, font_size, vw, vh))
        .collect();
    let inner_line_names = parse_grid_line_name_sets(&inner_tokens);

    if count_str.eq_ignore_ascii_case("auto-fill") {
        // 传递给 taffy 原生 auto-fill，自动根据容器宽度计算轨道数量
        return (
            vec![GridTemplateComponent::Repeat(GridTemplateRepetition {
                count: RepetitionCount::AutoFill,
                tracks: inner_tracks,
                line_names: inner_line_names.clone(),
            })],
            inner_line_names,
        );
    }

    if count_str.eq_ignore_ascii_case("auto-fit") {
        // 传递给 taffy 原生 auto-fit
        return (
            vec![GridTemplateComponent::Repeat(GridTemplateRepetition {
                count: RepetitionCount::AutoFit,
                tracks: inner_tracks,
                line_names: inner_line_names.clone(),
            })],
            inner_line_names,
        );
    }

    // 固定次数：展开为对应数量的轨道
    let Ok(count) = count_str.parse::<usize>() else {
        return (vec![TrackSizingFunction::AUTO.into()], vec![Vec::new(), Vec::new()]);
    };

    let mut result = Vec::with_capacity(count * inner_tracks.len());
    let mut line_names = vec![Vec::new()];
    for _ in 0..count {
        result.extend(inner_tracks.iter().map(|t| GridTemplateComponent::Single(*t)));
        if let Some(first) = inner_line_names.first() {
            line_names
                .last_mut()
                .expect("initial line name set")
                .extend(first.iter().cloned());
        }
        line_names.extend(inner_line_names.iter().skip(1).cloned());
    }

    (result, line_names)
}

/// 将单个 track 值解析为 TrackSizingFunction。
///
/// 用于 repeat() 内部轨道列表的解析。
pub(super) fn parse_single_track_as_non_repeated(
    s: &str,
    font_size: f32,
    vw: f32,
    vh: f32,
) -> taffy::style::TrackSizingFunction {
    use taffy::style::TrackSizingFunction;

    let s = s.trim();

    if s.eq_ignore_ascii_case("auto") {
        return TrackSizingFunction::AUTO;
    }
    // R5038：内容关键字轨道（同 parse_single_track——min-content ≡ minmax(min-content,
    // max-content)、max-content ≡ minmax(max-content, max-content)）。
    if s.eq_ignore_ascii_case("min-content") {
        return taffy::geometry::MinMax {
            min: taffy::style::MinTrackSizingFunction::MIN_CONTENT,
            max: taffy::style::MaxTrackSizingFunction::MAX_CONTENT,
        };
    }
    if s.eq_ignore_ascii_case("max-content") {
        return taffy::geometry::MinMax {
            min: taffy::style::MinTrackSizingFunction::MAX_CONTENT,
            max: taffy::style::MaxTrackSizingFunction::MAX_CONTENT,
        };
    }
    if let Some(flex) = parse_non_negative_number_with_suffix(s, "fr") {
        return TrackSizingFunction::from_fr(flex);
    }
    if let Some(pct) = parse_non_negative_number_with_suffix(s, "%") {
        return TrackSizingFunction::from_percent(pct / 100.0);
    }
    if let Some(inner) = grid_track_function_inner(s, "minmax") {
        return parse_minmax_as_non_repeated_with_context(inner, font_size, vw, vh);
    }
    // fit-content() 函数
    if let Some(inner) = grid_track_function_inner(s, "fit-content") {
        if let Some((val, is_pct)) = parse_length_percentage(inner.trim(), font_size, vw, vh) {
            return TrackSizingFunction {
                min: taffy::style::MinTrackSizingFunction::auto(),
                max: if is_pct {
                    taffy::style::MaxTrackSizingFunction::fit_content_percent(val)
                } else {
                    taffy::style::MaxTrackSizingFunction::fit_content_px(val)
                },
            };
        }
    }
    if let Some((value, is_percent)) = parse_length_percentage(s, font_size, vw, vh) {
        return if is_percent {
            TrackSizingFunction::from_percent(value)
        } else {
            TrackSizingFunction::from_length(value)
        };
    }

    TrackSizingFunction::AUTO
}

/// 找到字符串中第一个不在括号内的逗号位置。
pub(super) fn find_top_level_comma(s: &str) -> Option<usize> {
    let mut depth: u32 = 0;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => return Some(i),
            _ => {}
        }
    }
    None
}

/// 解析 grid-auto-rows/columns 的 track 定义为 TrackSizingFunction 列表。
///
/// 与 parse_grid_tracks 类似，但返回 TrackSizingFunction
/// （不包含 repeat 变体），用于 taffy 的 grid_auto_rows/grid_auto_columns 字段。
#[cfg(test)]
pub(super) fn parse_grid_auto_tracks(value: &Option<String>) -> Vec<taffy::style::TrackSizingFunction> {
    parse_grid_auto_tracks_with_context(value, 16.0, 0.0, 0.0)
}

pub(super) fn parse_grid_auto_tracks_with_context(
    value: &Option<String>,
    font_size: f32,
    vw: f32,
    vh: f32,
) -> Vec<taffy::style::TrackSizingFunction> {
    let Some(value) = value else {
        return vec![];
    };

    value
        .split_whitespace()
        .filter(|s| !s.is_empty())
        .map(|token| parse_single_auto_track_with_context(token, font_size, vw, vh))
        .collect()
}

/// 解析单个 TrackSizingFunction 值。
#[cfg(test)]
pub(super) fn parse_single_auto_track(s: &str) -> taffy::style::TrackSizingFunction {
    parse_single_auto_track_with_context(s, 16.0, 0.0, 0.0)
}

pub(super) fn parse_single_auto_track_with_context(
    s: &str,
    font_size: f32,
    vw: f32,
    vh: f32,
) -> taffy::style::TrackSizingFunction {
    use taffy::style::TrackSizingFunction;

    let s = s.trim();

    if s.eq_ignore_ascii_case("auto") {
        return TrackSizingFunction::AUTO;
    }
    if let Some(flex) = parse_non_negative_number_with_suffix(s, "fr") {
        return TrackSizingFunction::from_fr(flex);
    }
    if let Some(pct) = parse_non_negative_number_with_suffix(s, "%") {
        return TrackSizingFunction::from_percent(pct / 100.0);
    }
    if let Some(inner) = grid_track_function_inner(s, "minmax") {
        return parse_minmax_as_non_repeated_with_context(inner, font_size, vw, vh);
    }
    if let Some((value, is_percent)) = parse_length_percentage(s, font_size, vw, vh) {
        return if is_percent {
            TrackSizingFunction::from_percent(value)
        } else {
            TrackSizingFunction::from_length(value)
        };
    }

    TrackSizingFunction::AUTO
}

/// 解析 minmax() 函数内部，返回 TrackSizingFunction。
#[cfg(test)]
pub(super) fn parse_minmax_as_non_repeated(inner: &str) -> taffy::style::TrackSizingFunction {
    parse_minmax_as_non_repeated_with_context(inner, 16.0, 0.0, 0.0)
}

pub(super) fn parse_minmax_as_non_repeated_with_context(
    inner: &str,
    font_size: f32,
    vw: f32,
    vh: f32,
) -> taffy::style::TrackSizingFunction {
    let parts: Vec<&str> = inner.split(',').collect();
    if parts.len() != 2 {
        return taffy::style::TrackSizingFunction::AUTO;
    }

    let min = parse_min_track_with_context(parts[0].trim(), font_size, vw, vh);
    let max = parse_max_track_with_context(parts[1].trim(), font_size, vw, vh);

    taffy::geometry::MinMax { min, max }
}

/// 解析单个 grid track 值。
#[cfg(test)]
pub(super) fn parse_single_track(s: &str) -> taffy::style::GridTemplateComponent<String> {
    parse_single_track_with_context(s, 16.0, 0.0, 0.0)
}

pub(super) fn parse_single_track_with_context(
    s: &str,
    font_size: f32,
    vw: f32,
    vh: f32,
) -> taffy::style::GridTemplateComponent<String> {
    use taffy::style::TrackSizingFunction;

    let s = s.trim();

    if s.eq_ignore_ascii_case("auto") {
        return TrackSizingFunction::AUTO.into();
    }
    // R5038（css-grid-2 §7.2.3）：内容关键字轨道——`min-content` ≡ minmax(min-content,
    // max-content)、`max-content` ≡ minmax(max-content, max-content)。
    if s.eq_ignore_ascii_case("min-content") {
        return taffy::geometry::MinMax {
            min: taffy::style::MinTrackSizingFunction::MIN_CONTENT,
            max: taffy::style::MaxTrackSizingFunction::MAX_CONTENT,
        }
        .into();
    }
    if s.eq_ignore_ascii_case("max-content") {
        return taffy::geometry::MinMax {
            min: taffy::style::MinTrackSizingFunction::MAX_CONTENT,
            max: taffy::style::MaxTrackSizingFunction::MAX_CONTENT,
        }
        .into();
    }
    if let Some(flex) = parse_non_negative_number_with_suffix(s, "fr") {
        return TrackSizingFunction::from_fr(flex).into();
    }
    if let Some(pct) = parse_non_negative_number_with_suffix(s, "%") {
        return TrackSizingFunction::from_percent(pct / 100.0).into();
    }
    if let Some(inner) = grid_track_function_inner(s, "minmax") {
        return parse_minmax_with_context(inner, font_size, vw, vh).into();
    }
    // fit-content() 函数：映射为 taffy 的 FitContent 轨道尺寸
    if let Some(inner) = grid_track_function_inner(s, "fit-content") {
        if let Some((val, is_pct)) = parse_length_percentage(inner.trim(), font_size, vw, vh) {
            return taffy::style::GridTemplateComponent::Single(taffy::geometry::MinMax {
                min: taffy::style::MinTrackSizingFunction::auto(),
                max: if is_pct {
                    taffy::style::MaxTrackSizingFunction::fit_content_percent(val)
                } else {
                    taffy::style::MaxTrackSizingFunction::fit_content_px(val)
                },
            });
        }
    }
    // 默认尝试解析为长度
    if let Some((value, is_percent)) = parse_length_percentage(s, font_size, vw, vh) {
        return if is_percent {
            TrackSizingFunction::from_percent(value).into()
        } else {
            TrackSizingFunction::from_length(value).into()
        };
    }

    // 无法解析，默认 auto
    TrackSizingFunction::AUTO.into()
}

/// k383② bin 指纹（DCE 防剥课：#[used] static，strings 可验）。
#[used]
#[allow(dead_code)]
static K3832_CALC_TRACK_ARM_FACE: [u8; 25] = *b"ZW-K3832-CALCTRACK-ARM-01";

/// 解析并解析 CSS Grid 轨道的 length-percentage，返回 (值, 是否百分比)。
///
/// em/rem 与 viewport 单位按现有样式系统计算值转换，再交给 Taffy。
/// https://drafts.csswg.org/css-grid-2/#typedef-track-breadth
/// https://drafts.csswg.org/css-values-4/#lengths
/// fit-content 轨道使用同一转换（Taffy 0.12.1 接受 px/percent 的 f32）。
pub(super) fn parse_length_percentage(s: &str, font_size: f32, vw: f32, vh: f32) -> Option<(f32, bool)> {
    // css-grid-2 §7.2 `<track-breadth>` 不含 border-width 关键字；共享 parse_length 会把
    // thin/medium/thick 映射为 Px(1/3/5)（CSS 2.1 §8.5.1），按消费方 grammar 排除，
    // 与其它非法轨道值一致由上层回退 auto。
    if matches!(s.trim().to_ascii_lowercase().as_str(), "thin" | "medium" | "thick") {
        return None;
    }
    // 刀 k383②（css-values-4 §10.8）：calc() 在 <track-breadth> 槽位等价可用
    // ——parse_length 顶层 math 臂最小面只收 min/max（clamp 专臂），此处补
    // calc() 回退（型别门 LengthPercentage 族，calc_expr_is_length_percentage
    // 同 computed 页口径；flex-basis length 臂同形先例），LengthValue::Calc
    // 承载走下方维度分型三臂。round()/random() 等其余数学函数维持拒面
    //（random 逐元素求值无按声明缓存，types.rs MATHFN 臂拒口径同源）。
    let Some(value) = zero_css_parser::values::parse_length(s.trim()).or_else(|| {
        zero_css_parser::values::parse_calc(s.trim())
            .filter(zero_css_parser::values::calc_expr_is_length_percentage)
            .map(|expr| LengthValue::Calc(Box::new(expr)))
    }) else {
        return Some((parse_non_negative_number(s)?, false));
    };
    if let LengthValue::Percentage(percent) = value {
        return (percent.is_finite() && percent >= 0.0).then_some((percent as f32 / 100.0, true));
    }
    // 刀 k383②（css-values-4 §10.5 型别分型＋§10.1 calc 解析期不做范围门）：
    // calc() 轨道尺寸此前一律 None → 整轨回退 auto（withcontent 页 calc 5 形
    // 全塌 300px 单轨）。维度分型三臂：
    // - 纯长度型：复用 [`resolve_length`] 全叶求值，负 used 值钳 0（css-grid-2
    //   §12.1 used 期非负钳制——oracle calc(-0.5em + 10px) → 0px 驱动；裸负
    //   长度维持下方 `<length-percentage [0,∞]>` 文法拒口径，两臂语义不同源，
    //   统一另刀挂账）。
    // - 纯百分比型：parent_length=1 归一求值（% 和＝分数，与裸 % 通道同型）。
    // - 混型（%＋px 双叶并存）：% 基＝轨道轴 content box，转换期未知 → 维持
    //   auto 回退。
    // FIXME(calc-track-mixed): taffy CompactLength::calc + calc_resolver 休眠
    // 基建接线后解混型红。
    // https://drafts.csswg.org/css-values-4/#calc-values
    if let LengthValue::Calc(expr) = &value {
        use zero_css_parser::values::CalcDimensionClass;
        return match zero_css_parser::values::classify_calc_dimension(expr) {
            CalcDimensionClass::PureLength => {
                let resolved =
                    zero_style_system::resolve_length(&value, font_size as f64, Some(vw as f64), Some(vh as f64))
                        as f32;
                (resolved.is_finite()).then_some((resolved.max(0.0), false))
            }
            CalcDimensionClass::PurePercentage => {
                let ctx = zero_css_parser::values::CalcContext {
                    parent_length: Some(1.0),
                    ..Default::default()
                };
                zero_css_parser::values::eval_calc_with_context(expr, &ctx)
                    .filter(|v| v.is_finite())
                    .map(|fraction| (fraction as f32, true))
            }
            CalcDimensionClass::Mixed => None,
        };
    }
    // R5588（css-values-4 #lengths + css-grid-2 §7.2 <track-breadth>）：`<length>`
    // 全族（字体相对 ex/ch/cap/ic/lh/rlh＋r* 根变体、viewport sv*/lv*/dv*/vi/vb、
    // 容器 cq*）交 [`resolve_length`] 求值——此前白名单缺 ch 等，`1ch` 轨道回退
    // auto（style-system 同源校验白名单同刀放行，声明不再整条丢弃）。关键字/数学
    // 式成员不在此文法位：auto/min-content/max-content 由上层分支先行受理，
    // calc() 顶部 arm 按结果型别裁决，fit-content() 仅整体 track 合法（minmax
    // 两侧不收）。
    if matches!(
        value,
        LengthValue::Auto
            | LengthValue::MinContent
            | LengthValue::MaxContent
            | LengthValue::Stretch
            | LengthValue::FitContent(_)
    ) {
        return None;
    }
    let resolved = zero_style_system::resolve_length(&value, font_size as f64, Some(vw as f64), Some(vh as f64)) as f32;
    (resolved.is_finite() && resolved >= 0.0).then_some((resolved, false))
}

#[cfg(test)]
pub(super) fn parse_minmax(inner: &str) -> taffy::style::TrackSizingFunction {
    parse_minmax_with_context(inner, 16.0, 0.0, 0.0)
}

pub(super) fn parse_minmax_with_context(
    inner: &str,
    font_size: f32,
    vw: f32,
    vh: f32,
) -> taffy::style::TrackSizingFunction {
    let parts: Vec<&str> = inner.split(',').collect();
    if parts.len() != 2 {
        return taffy::style::TrackSizingFunction::AUTO;
    }

    let min = parse_min_track_with_context(parts[0].trim(), font_size, vw, vh);
    let max = parse_max_track_with_context(parts[1].trim(), font_size, vw, vh);

    taffy::geometry::MinMax { min, max }
}

/// 解析 minmax 的最小值。
///
/// 支持 auto、内容关键字及 CSS length-percentage 值。
#[cfg(test)]
pub(super) fn parse_min_track(s: &str) -> taffy::style::MinTrackSizingFunction {
    parse_min_track_with_context(s, 16.0, 0.0, 0.0)
}

pub(super) fn parse_min_track_with_context(
    s: &str,
    font_size: f32,
    vw: f32,
    vh: f32,
) -> taffy::style::MinTrackSizingFunction {
    use taffy::style::MinTrackSizingFunction;

    if s.eq_ignore_ascii_case("auto") {
        return MinTrackSizingFunction::auto();
    }
    // R5038（css-grid-2 §7.2 `<inflexible-breadth>`）：minmax() min 侧接受内容关键字。
    if s.eq_ignore_ascii_case("min-content") {
        return MinTrackSizingFunction::MIN_CONTENT;
    }
    if s.eq_ignore_ascii_case("max-content") {
        return MinTrackSizingFunction::MAX_CONTENT;
    }
    if let Some((value, is_percent)) = parse_length_percentage(s, font_size, vw, vh) {
        return if is_percent {
            MinTrackSizingFunction::percent(value)
        } else {
            MinTrackSizingFunction::length(value)
        };
    }

    MinTrackSizingFunction::auto()
}

/// 解析 minmax 的最大值。
///
/// 支持 auto、fr、内容关键字及 CSS length-percentage 值。
#[cfg(test)]
pub(super) fn parse_max_track(s: &str) -> taffy::style::MaxTrackSizingFunction {
    parse_max_track_with_context(s, 16.0, 0.0, 0.0)
}

pub(super) fn parse_max_track_with_context(
    s: &str,
    font_size: f32,
    vw: f32,
    vh: f32,
) -> taffy::style::MaxTrackSizingFunction {
    use taffy::style::MaxTrackSizingFunction;

    if s.eq_ignore_ascii_case("auto") {
        return MaxTrackSizingFunction::auto();
    }
    // R5038（css-grid-2 §7.2 `<track-breadth>`）：minmax() max 侧接受内容关键字。
    if s.eq_ignore_ascii_case("min-content") {
        return MaxTrackSizingFunction::MIN_CONTENT;
    }
    if s.eq_ignore_ascii_case("max-content") {
        return MaxTrackSizingFunction::MAX_CONTENT;
    }
    if let Some(flex) = parse_non_negative_number_with_suffix(s, "fr") {
        return MaxTrackSizingFunction::from_fr(flex);
    }
    if let Some((value, is_percent)) = parse_length_percentage(s, font_size, vw, vh) {
        return if is_percent {
            MaxTrackSizingFunction::percent(value)
        } else {
            MaxTrackSizingFunction::length(value)
        };
    }

    MaxTrackSizingFunction::auto()
}

pub(super) fn parse_non_negative_number_with_suffix(value: &str, suffix: &str) -> Option<f32> {
    // https://drafts.csswg.org/css-values-4/#numeric-types
    // CSS unit identifiers are ASCII case-insensitive.
    let number = strip_ascii_case_suffix(value.trim(), suffix)?;
    let parsed = number.parse::<f32>().ok()?;
    (parsed.is_finite() && parsed >= 0.0).then_some(parsed)
}

pub(super) fn parse_non_negative_number(value: &str) -> Option<f32> {
    let parsed = value.trim().parse::<f32>().ok()?;
    (parsed.is_finite() && parsed >= 0.0).then_some(parsed)
}

pub(super) fn strip_ascii_case_suffix<'a>(value: &'a str, suffix: &str) -> Option<&'a str> {
    let suffix_start = value.len().checked_sub(suffix.len())?;
    let tail = value.get(suffix_start..)?;
    if !tail.eq_ignore_ascii_case(suffix) {
        return None;
    }
    value.get(..suffix_start).map(str::trim)
}

pub(super) fn grid_track_function_inner<'a>(value: &'a str, name: &str) -> Option<&'a str> {
    let value = value.trim();
    let prefix_len = name.len();
    let prefix = value.get(..prefix_len)?;
    if value.len() <= prefix_len + 1
        || !prefix.eq_ignore_ascii_case(name)
        || value.as_bytes().get(prefix_len) != Some(&b'(')
        || !value.ends_with(')')
    {
        return None;
    }
    Some(&value[prefix_len + 1..value.len() - 1])
}

/// 转换 grid-auto-flow 值。
pub(super) fn convert_grid_auto_flow(value: &GridAutoFlowValue) -> taffy::style::GridAutoFlow {
    match value {
        GridAutoFlowValue::Row => taffy::style::GridAutoFlow::Row,
        GridAutoFlowValue::Column => taffy::style::GridAutoFlow::Column,
        GridAutoFlowValue::RowDense => taffy::style::GridAutoFlow::RowDense,
        GridAutoFlowValue::ColumnDense => taffy::style::GridAutoFlow::ColumnDense,
    }
}

/// 转换 GridLineValue 到 taffy GridPlacement。
///
/// 显式命名线保留为 Taffy 的 NamedLine，供父级 grid-template line-name 列表解析。
// https://drafts.csswg.org/css-grid-2/#typedef-grid-line
pub(super) fn convert_grid_line(value: &GridLineValue) -> taffy::style::GridPlacement {
    match value {
        GridLineValue::Auto => taffy::style::GridPlacement::Auto,
        // 带命名线的行号/span 落位按整数域处理；命名线在布局侧未消费（无模板
        // line-names 解析面）。FIXME(css-grid-2 §8): 消费模板命名线表后改
        // NamedLine/NamedSpan 精确落位。
        GridLineValue::Line { line, .. } => taffy::style::GridPlacement::from_line_index(*line),
        GridLineValue::Span {
            count: Some(count),
            name: None,
        } => taffy::style::GridPlacement::from_span(*count),
        // 'span a' / 'span 2 a'：span 至第 n 条命名线（css-grid-2 §8.3——命名线
        // 不足时计所有隐式线）。
        GridLineValue::Span {
            count,
            name: Some(name),
        } => taffy::style::GridPlacement::NamedSpan(name.clone(), count.unwrap_or(1)),
        // 裸 `span`：无计数无名线，span 1（css-grid-2 §8.3 缺省跨度）。
        GridLineValue::Span {
            count: None,
            name: None,
        } => taffy::style::GridPlacement::Span(1),
        GridLineValue::Name(name) => taffy::style::GridPlacement::NamedLine(name.clone(), 0),
    }
}

// ── 刀 A'：grid-template-columns/rows resolved used 值串化 ──────────────────
//
// CSS Grid §7.2.6（resolved value special case property）：元素生成 grid 容器盒
// 时 resolved value = used value——全部轨道（隐式+显式）逐条 px 列出、不用
// repeat() 记法、线名按显式模板边界插名；不生成盒（display:none/非 grid）时
// resolved = computed（engine gCS 通道 None 回落静态串化承接）。
// https://drafts.csswg.org/css-grid-1/#resolved-track-list

/// 单轴 used 轨道串化。入参：`sizes` = taffy DetailedGridTracksInfo::sizes
///（[负隐式, 显式, 正隐式] 原序，gutter 不含）；`neg`/`exp` = 负隐式/显式轨道数；
/// `outer_names` = taffy Style `grid_template_*_names` 名集（converter 固定
/// repeat 已展开 → 显式轨道 N+1 集形）。
///
/// 名集拼接快速路径：`outer_names.len() == exp+1` 时按显式区边界插名（空集跳过
///——`[] auto [ ]` 的空名集不产空括号）。auto-repeat 模板名集未展开（len 不符）
/// → 退纯尺寸串。
/// FIXME(css-grid §7.2.6): auto-repeat + 线名模板的名集展开挂账后续刀。
///
/// px 整数串化沿 gCS 串通道 half-down 契约（kc5r105 刀 ε 双通道双形——used
/// width 同形；frac>0.5 上取整、≤0.5 下取整）。
pub(crate) fn serialize_grid_resolved_axis(
    sizes: &[f32],
    neg: u16,
    exp: u16,
    outer_names: &[Vec<String>],
) -> Option<String> {
    // 零轨道（模板 none/invalid 且无 item 隐式轨）→ "none"（named-lines 无效值
    // 用例期望形：emptyGrid + 无效模板 → "none"）。
    if sizes.is_empty() {
        return Some("none".to_string());
    }
    let exp_us = exp as usize;
    let neg_us = neg as usize;
    let names = (outer_names.len() == exp_us + 1).then_some(outer_names);
    let mut out = String::new();
    for (i, &s) in sizes.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        // 线名仅插显式区边界（names[j] 在显式轨 j 前缘，j∈0..=exp；j=exp 落在
        // 首条正隐式轨前缘或串尾）。集内空名与空集同跳（`[] auto [ ]` 期望 "0px"）。
        if let Some(n) = names {
            if (neg_us..=neg_us + exp_us).contains(&i) {
                let joined = n[i - neg_us].join(" ");
                if !joined.is_empty() {
                    out.push('[');
                    out.push_str(&joined);
                    out.push_str("] ");
                }
            }
        }
        let fl = s.floor();
        let q = if s - fl > 0.5 { fl + 1.0 } else { fl };
        out.push_str(&format!("{}px", q as i64));
    }
    // 尾名集 names[exp]：无正隐式轨时贴串尾（`[a] 90px [b] 0px [c]` 形）。
    if let Some(n) = names {
        if sizes.len() == neg_us + exp_us {
            let joined = n[exp_us].join(" ");
            if !joined.is_empty() {
                out.push(' ');
                out.push('[');
                out.push_str(&joined);
                out.push(']');
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod grid_resolved_tests {
    use super::serialize_grid_resolved_axis;

    fn names(sets: &[&[&str]]) -> Vec<Vec<String>> {
        sets.iter().map(|s| s.iter().map(|n| n.to_string()).collect()).collect()
    }

    #[test]
    fn named_sets_interleave_at_explicit_boundaries() {
        // CSS Grid §7.2.6：used 串在显式区边界插名集；空名集跳过（`[] auto [ ]`
        // named-lines 无效名用例形）。
        let n = names(&[&["a"], &[], &["c"]]);
        assert_eq!(
            serialize_grid_resolved_axis(&[90.0, 0.0], 0, 2, &n).unwrap(),
            "[a] 90px 0px [c]"
        );
    }

    #[test]
    fn implicit_tracks_omit_names() {
        // [负隐式, 显式, 正隐式] 原序全轨入串；names[exp] 落首条正隐式轨前缘。
        let n = names(&[&["x"], &["y"]]);
        assert_eq!(
            serialize_grid_resolved_axis(&[5.0, 90.0, 10.0], 1, 1, &n).unwrap(),
            "5px [x] 90px [y] 10px"
        );
    }

    #[test]
    fn zero_tracks_serialize_none() {
        // 无效模板 + 无 item → 零轨道 → "none"（named-lines emptyGrid 无效值期望形）。
        assert_eq!(serialize_grid_resolved_axis(&[], 0, 0, &[]).unwrap(), "none");
    }

    #[test]
    fn name_count_mismatch_falls_back_to_plain_sizes() {
        // auto-repeat 模板名集未展开（len != exp+1）→ 纯尺寸串（FIXME 挂账面）。
        let n = names(&[&["a"], &["b"]]);
        assert_eq!(
            serialize_grid_resolved_axis(&[100.0, 100.0], 0, 2, &n).unwrap(),
            "100px 100px"
        );
    }

    #[test]
    fn half_down_integer_px() {
        // gCS 串通道 half-down（kc5r105 契约）：90.5 → 90、90.6 → 91。
        assert_eq!(
            serialize_grid_resolved_axis(&[90.5, 90.6], 0, 2, &[]).unwrap(),
            "90px 91px"
        );
    }
}

#[cfg(test)]
mod track_calc_dimension_tests {
    use super::parse_length_percentage;

    /// 刀 k383②（css-values-4 §10.5 型别分型＋css-grid-2 §12.1 used 期非负
    /// 钳制）：calc() 轨道尺寸三臂——纯长度求值、负 used 钳 0、纯百分比归一、
    /// 混型维持 auto 回退（withcontent 页 oracle 5 形驱动；此前 calc 一律
    /// 回退 auto 全塌）。
    #[test]
    fn calc_track_dimension_classification() {
        // 纯长度型：em 叶随字号求值（oracle calc(0.5em + 10px) @40px → 30px）。
        assert_eq!(
            parse_length_percentage("calc(0.5em + 10px)", 40.0, 0.0, 0.0),
            Some((30.0, false))
        );
        assert_eq!(
            parse_length_percentage("calc(10px + 20px)", 16.0, 0.0, 0.0),
            Some((30.0, false))
        );
        // 负 used 值钳 0（oracle calc(-0.5em + 10px) @40px → 0px）。
        assert_eq!(
            parse_length_percentage("calc(-0.5em + 10px)", 40.0, 0.0, 0.0),
            Some((0.0, false))
        );
        // 裸负长度维持文法 [0,∞] 拒口径（与 calc used 钳制两臂语义不同源）。
        assert_eq!(parse_length_percentage("-10px", 16.0, 0.0, 0.0), None);
        // 纯百分比型：parent_length=1 归一（% 和＝分数，与裸 % 通道同型）。
        assert_eq!(
            parse_length_percentage("calc(20% + 10%)", 16.0, 0.0, 0.0),
            Some((0.3, true))
        );
        // 混型恒拒（% 基转换期未知，auto 回退挂账 FIXME(calc-track-mixed)）。
        assert_eq!(parse_length_percentage("calc(30% + 40px)", 16.0, 0.0, 0.0), None);
        assert_eq!(parse_length_percentage("calc(20% + 1em)", 16.0, 0.0, 0.0), None);
    }

    /// 轨道级恒等：calc 纯长度轨道与同值裸长度轨道同构；混型轨道维持 auto。
    #[test]
    fn calc_track_matches_bare_length_track() {
        let calc_track = super::parse_single_track_with_context("calc(20px + 10px)", 16.0, 0.0, 0.0);
        let ref_track = super::parse_single_track_with_context("30px", 16.0, 0.0, 0.0);
        assert_eq!(calc_track, ref_track);

        let mixed_track = super::parse_single_track_with_context("calc(30% + 40px)", 16.0, 0.0, 0.0);
        let auto_track = super::parse_single_track_with_context("auto", 16.0, 0.0, 0.0);
        assert_eq!(mixed_track, auto_track);
    }
}
