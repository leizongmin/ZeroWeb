//! css-align-3 place-items / place-content / place-self 简写的 CSSOM 通道严格文法
//! （刀 k365）。
//!
//! cascade 展开走 [`super::expand_place`]（宽松集，刻意不动——既有语料行为零
//! 漂移）；本模块单源服务三个互不知情通道（写面硬拒 [`crate::property::
//! validate_decl_value`] place 臂、CSS.supports（matcher/supports.rs place 臂）、
//! shim inline 写面展开 + 读重组（engine `css_style_declaration.rs` place 臂））。
//!
//! 轴组件集（语料钉面，css-align-3 编辑草案 + parsing/place-*-valid/invalid
//! feeds）：
//! - item/self 轴接受 `safe|unsafe? normal`（'safe normal safe normal' →
//!   'safe normal' 钉形）；content 轴无 overflow?normal。
//! - `first baseline` canonical 化 'baseline'、`last baseline` 保形；baseline
//!   不上 justify-content（'first baseline first baseline' 拒形）。
//! - legacy 仅 justify-items（裸 'legacy' 合法、'<pos> legacy' canonical 取
//!   legacy 前置——'first baseline right legacy' → 'baseline legacy right' 钉形）。
//! - auto 仅 self 轴；distribution 仅 content 轴且不可带 overflow 前缀；left/
//!   right 仅 justify 侧。
//! - flow-start/flow-end 合法位置关键字（specified 级保形，computed 级折叠在
//!   既有 fold 面）。
//!
//! https://drafts.csswg.org/css-align-3/#place-items-property
//! https://drafts.csswg.org/css-align-3/#place-content-property
//! https://drafts.csswg.org/css-align-3/#place-self-property

/// place 简写名 → (align longhand, justify longhand)；非家族名 None。
pub fn place_shorthand_longhands(shorthand: &str) -> Option<(&'static str, &'static str)> {
    match shorthand.trim().to_ascii_lowercase().as_str() {
        "place-items" => Some(("align-items", "justify-items")),
        "place-content" => Some(("align-content", "justify-content")),
        "place-self" => Some(("align-self", "justify-self")),
        _ => None,
    }
}

/// 轴身份（单组件文法按轴收紧——共享 parser 总比消费方 grammar 宽）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Axis {
    AlignItems,
    JustifyItems,
    AlignSelf,
    JustifySelf,
    AlignContent,
    JustifyContent,
}

impl Axis {
    fn is_content(self) -> bool {
        matches!(self, Axis::AlignContent | Axis::JustifyContent)
    }

    fn is_align_side(self) -> bool {
        matches!(self, Axis::AlignItems | Axis::AlignSelf | Axis::AlignContent)
    }
}

fn shorthand_axis(prop: &str) -> Option<(Axis, Axis)> {
    place_shorthand_longhands(prop).map(|(a, j)| {
        let axis = |name: &str| match name {
            "align-items" => Axis::AlignItems,
            "justify-items" => Axis::JustifyItems,
            "align-self" => Axis::AlignSelf,
            "justify-self" => Axis::JustifySelf,
            "align-content" => Axis::AlignContent,
            _ => Axis::JustifyContent,
        };
        (axis(a), axis(j))
    })
}

/// 刀 k365：place 家族 longhand 拆槽槽位合法性门——longhand 既有宽校验器可存
/// place 轴文法外组合形（"baseline safe right"/"self-end safe"/"space-evenly
/// start"/"last baseline start" 混轴三组件形等），shorthand 重组须逐槽过该轴
/// 文法：任一槽不可表示 → 整体不串化（shorthand getter ""——Chromium 简写
/// 串化同语义，default-alignment/shorthand-serialization-001 四拒面）。
/// token 串按空格切分，返回 canonical 串。
pub fn place_axis_component_valid(longhand: &str, value: &str) -> Option<String> {
    let axis = match longhand {
        "align-items" => Axis::AlignItems,
        "justify-items" => Axis::JustifyItems,
        "align-self" => Axis::AlignSelf,
        "justify-self" => Axis::JustifySelf,
        "align-content" => Axis::AlignContent,
        "justify-content" => Axis::JustifyContent,
        _ => return None,
    };
    let toks: Vec<&str> = value.split_whitespace().collect();
    if toks.is_empty() {
        return None;
    }
    axis_component(axis, &toks)
}

/// 单组件文法：轴 token 串 → canonical 串；None = 非法。token 已 ASCII
/// lowercase（token 边界由空格切分保证——词法层面的转义/嵌套 ident 非法形
/// 不在本表，落到 None）。
fn axis_component(axis: Axis, tokens: &[&str]) -> Option<String> {
    // legacy 仅 justify-items：裸 'legacy' 合法；'legacy <pos>'/'<pos> legacy'
    // 双序合法、canonical 取 legacy 前置；不可带 overflow 前缀
    //（'legacy right unsafe' 拒形）。
    if axis == Axis::JustifyItems {
        match tokens {
            ["legacy"] => return Some("legacy".to_string()),
            ["legacy", p] | [p, "legacy"] if matches!(*p, "left" | "right" | "center") => {
                return Some(format!("legacy {p}"));
            }
            _ => {}
        }
    }
    // overflow 前缀剥前：safe/unsafe 后必须还有组件（'safe' 裸前缀拒形）。
    let (overflow, rest) = match tokens {
        ["safe", rest @ ..] => (Some("safe"), rest),
        ["unsafe", rest @ ..] => (Some("unsafe"), rest),
        _ => (None, tokens),
    };
    if overflow.is_some() && rest.is_empty() {
        return None;
    }
    // baseline 位置（css-align-3 §baseline-position：[first || last]? baseline
    // ——first/last 至多一枚且前置；'first baseline' canonical 化 'baseline'、
    // 'last baseline' 保形；overflow 前缀非法；justify-content 无 baseline）。
    match rest {
        ["baseline"] | ["first", "baseline"] if overflow.is_none() && axis != Axis::JustifyContent => {
            return Some("baseline".to_string());
        }
        ["last", "baseline"] if overflow.is_none() && axis != Axis::JustifyContent => {
            return Some("last baseline".to_string());
        }
        _ => {}
    }
    if rest.len() != 1 {
        return None;
    }
    let kw = rest[0];
    // normal：全轴裸形合法；overflow?normal 仅 item/self 轴（'safe normal'
    // 钉形，content 轴无该文法）。
    if kw == "normal" {
        return match overflow {
            None => Some("normal".to_string()),
            Some(o) if !axis.is_content() => Some(format!("{o} normal")),
            Some(_) => None,
        };
    }
    // stretch 双栖（item 轴自有槽 + content distribution 槽）；space-* 仅
    // content 轴；两者均不可带 overflow 前缀（'safe stretch'/'unsafe stretch'
    // 拒形）。
    if kw == "stretch" || kw == "space-between" || kw == "space-around" || kw == "space-evenly" {
        if !axis.is_content() && kw != "stretch" {
            return None;
        }
        return if overflow.is_none() { Some(kw.to_string()) } else { None };
    }
    // auto 仅 self 轴，无 overflow 形。
    if kw == "auto" {
        return if matches!(axis, Axis::AlignSelf | Axis::JustifySelf) && overflow.is_none() {
            Some("auto".to_string())
        } else {
            None
        };
    }
    // 位置组件：self-position 全集 / content-position 去 self-start|self-end；
    // left/right 仅 justify 侧；overflow 前缀合法组合。
    let position = match kw {
        "center" | "start" | "end" | "flex-start" | "flex-end" | "flow-start" | "flow-end" => true,
        "self-start" | "self-end" => !axis.is_content(),
        "left" | "right" => !axis.is_align_side(),
        _ => false,
    };
    if position {
        return Some(match overflow {
            Some(o) => format!("{o} {kw}"),
            None => kw.to_string(),
        });
    }
    None
}

/// place-* 简写整体文法（`<'align-content'> <'justify-content'>?` 形）：align
/// 贪婪取最长合法前缀切分（expand_place 同序）；缺省 justify = 整值对 justify
/// 轴合法则复制（item/self 轴 justify 恒超集），content 轴 baseline 不上
/// justify-content → 回落 'start'（'first baseline' → 'baseline start' 钉形）。
/// 返回 canonical (align, justify) 对；None = 整值非法。
pub fn place_shorthand_parse(shorthand: &str, value: &str) -> Option<(String, String)> {
    let (align_axis, justify_axis) = shorthand_axis(shorthand)?;
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    let toks: Vec<&str> = v.split_whitespace().collect();
    for k in (1..toks.len()).rev() {
        if let (Some(a), Some(j)) = (
            axis_component(align_axis, &toks[..k]),
            axis_component(justify_axis, &toks[k..]),
        ) {
            return Some((a, j));
        }
    }
    let a = axis_component(align_axis, &toks)?;
    let j = match axis_component(justify_axis, &toks) {
        Some(j) => j,
        // 缺省回落仅 content 轴 baseline 形可达（item/self 轴 justify 超集）。
        None if justify_axis.is_content() && (a == "baseline" || a == "last baseline") => "start".to_string(),
        None => return None,
    };
    Some((a, j))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_place_parse_valid_canonical() {
        // css-align/parsing/place-items-valid.html 钉面。
        for (prop, value, expect) in [
            ("place-items", "normal", ("normal", "normal")),
            ("place-items", "stretch stretch", ("stretch", "stretch")),
            ("place-items", "first baseline", ("baseline", "baseline")),
            (
                "place-items",
                "last baseline last baseline",
                ("last baseline", "last baseline"),
            ),
            ("place-items", "flow-start", ("flow-start", "flow-start")),
            ("place-items", "flow-start flow-end", ("flow-start", "flow-end")),
            ("place-items", "safe normal safe normal", ("safe normal", "safe normal")),
            ("place-items", "normal safe normal", ("normal", "safe normal")),
            ("place-items", "stretch baseline", ("stretch", "baseline")),
            ("place-items", "last baseline center", ("last baseline", "center")),
            ("place-items", "safe self-end normal", ("safe self-end", "normal")),
            (
                "place-items",
                "safe normal unsafe normal",
                ("safe normal", "unsafe normal"),
            ),
            ("place-items", "normal right", ("normal", "right")),
            ("place-items", "baseline unsafe left", ("baseline", "unsafe left")),
            ("place-items", "flex-end legacy", ("flex-end", "legacy")),
            ("place-items", "stretch legacy left", ("stretch", "legacy left")),
            (
                "place-items",
                "first baseline right legacy",
                ("baseline", "legacy right"),
            ),
            ("place-content", "normal normal", ("normal", "normal")),
            ("place-content", "first baseline", ("baseline", "start")),
            ("place-content", "baseline", ("baseline", "start")),
            ("place-content", "first baseline start", ("baseline", "start")),
            ("place-content", "last baseline", ("last baseline", "start")),
            ("place-content", "first baseline stretch", ("baseline", "stretch")),
            (
                "place-content",
                "last baseline flex-start",
                ("last baseline", "flex-start"),
            ),
            ("place-content", "space-between", ("space-between", "space-between")),
            ("place-content", "stretch", ("stretch", "stretch")),
            (
                "place-content",
                "safe flow-end unsafe flow-start",
                ("safe flow-end", "unsafe flow-start"),
            ),
            ("place-content", "center normal", ("center", "normal")),
            ("place-content", "normal right", ("normal", "right")),
            ("place-content", "baseline unsafe left", ("baseline", "unsafe left")),
            ("place-self", "auto auto", ("auto", "auto")),
            ("place-self", "auto last baseline", ("auto", "last baseline")),
            ("place-self", "unsafe center stretch", ("unsafe center", "stretch")),
            ("place-self", "auto safe normal", ("auto", "safe normal")),
            ("place-self", "normal right", ("normal", "right")),
            ("place-self", "baseline unsafe left", ("baseline", "unsafe left")),
        ] {
            let got = place_shorthand_parse(prop, value);
            assert_eq!(
                got,
                Some((expect.0.to_string(), expect.1.to_string())),
                "{prop}: {value}"
            );
        }
    }

    #[test]
    fn test_place_parse_invalid() {
        // parsing/place-*-invalid.html + place-*-shorthand-004.html 钉面。
        for (prop, value) in [
            ("place-items", "auto"),
            ("place-items", "space-around"),
            ("place-items", "space-between"),
            ("place-items", "space-evenly"),
            ("place-items", "left"),
            ("place-items", "unsafe right"),
            ("place-items", "left baseline"),
            ("place-items", "unsafe right flex-end"),
            ("place-items", "legacy center"),
            ("place-items", "legacy left"),
            ("place-items", "legacy"),
            ("place-items", "legacy right flex-start"),
            ("place-items", "legacy normal"),
            ("place-items", "normal flex-start baseline"),
            ("place-items", "baseline safe"),
            ("place-items", "normal safe"),
            ("place-items", "normal unsafe"),
            ("place-items", "center end start"),
            ("place-items", "left start"),
            ("place-items", "right center"),
            ("place-items", "10px left"),
            ("place-items", "right 10%"),
            ("place-content", "auto"),
            ("place-content", "self-end unsafe"),
            ("place-content", "self-start"),
            ("place-content", "left"),
            ("place-content", "unsafe right"),
            ("place-content", "left normal"),
            ("place-content", "unsafe right stretch"),
            ("place-content", "normal flex-start baseline"),
            ("place-content", "first baseline first baseline"),
            ("place-content", "baseline safe"),
            ("place-content", "center space-between start"),
            ("place-content", "left start"),
            ("place-content", "right center"),
            ("place-content", "start baseline"),
            ("place-content", "end last baseline"),
            ("place-content", "10px end"),
            ("place-content", "start 10%"),
            ("place-content", "auto right"),
            ("place-content", "auto auto"),
            ("place-content", "start auto"),
            ("place-content", "center self-end"),
            ("place-content", "self-end start"),
            ("place-self", "space-around"),
            ("place-self", "space-between"),
            ("place-self", "space-evenly"),
            ("place-self", "right"),
            ("place-self", "unsafe left"),
            ("place-self", "right start"),
            ("place-self", "unsafe left stretch"),
            ("place-self", "normal flex-start baseline"),
            ("place-self", "baseline safe"),
            ("place-self", "normal safe"),
            ("place-self", "normal unsafe"),
            ("place-self", "center end start"),
            ("place-self", "left start"),
            ("place-self", "right center"),
            ("place-self", "10px left"),
            ("place-self", "right 10%"),
        ] {
            assert_eq!(
                place_shorthand_parse(prop, value),
                None,
                "{prop}: {value} should be invalid"
            );
        }
    }

    #[test]
    fn test_place_axis_component_valid_gate() {
        // 混轴三组件拒形（shorthand-serialization-001 四拒面）。
        assert_eq!(place_axis_component_valid("align-content", "baseline safe right"), None);
        assert_eq!(
            place_axis_component_valid("justify-content", "space-evenly start"),
            None
        );
        assert_eq!(place_axis_component_valid("align-self", "self-end safe"), None);
        assert_eq!(place_axis_component_valid("justify-self", "last baseline start"), None);
        // 合法形 canonical 回显。
        assert_eq!(
            place_axis_component_valid("align-content", "safe start"),
            Some("safe start".to_string())
        );
        assert_eq!(
            place_axis_component_valid("justify-items", "left legacy"),
            Some("legacy left".to_string())
        );
        assert_eq!(
            place_axis_component_valid("align-items", "first baseline"),
            Some("baseline".to_string())
        );
        assert_eq!(place_axis_component_valid("align-items", ""), None);
        assert_eq!(place_axis_component_valid("color", "red"), None);
    }

    #[test]
    fn test_place_longhands_non_family() {
        assert_eq!(place_shorthand_longhands("align-items"), None);
        assert_eq!(
            place_shorthand_longhands("PLACE-SELF"),
            Some(("align-self", "justify-self"))
        );
        assert_eq!(place_shorthand_parse("align-items", "center"), None);
    }
}
