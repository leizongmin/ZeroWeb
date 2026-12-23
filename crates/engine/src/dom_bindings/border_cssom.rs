//! border 家族简写 CSSOM 展开/读重组（wptfyi-css k38412 F-A css-backgrounds parsing 计分面）。
//!
//! 写面（[`border_family_expand_json`]）：`__zw_style_shorthand_expand` 分派臂
//! ——`border`/`border-{width,style,color}`/`border-{top,right,bottom,left}`
//! 简写展开落长手 (名,值) 对 JSON（cssom-1 简写 set 复位语义 +
//! `test_shorthand_value` style.length 记账：简写键不占声明位）。`border`
//! 全写按 css-backgrounds-3 §border 复位语义同发射 5 个 border-image-*
//! 初值复位对（单边/轴简写不复位）。展开文法单源 style-system
//! [`zero_style_system::expand_shorthands`]（`parse_border_shorthand` 缺省
//! 分量落初值 medium/none/currentcolor；重复组件/负宽度/未知 token 整拒）。
//! var() / 整值 CSS-wide 关键字返 Some("") → shim 回落简写名 raw 存储
//!（cascade 语义）；非家族名返 None（分派链续走 transition/mask 等臂）。
//!
//! 读面（[`border_family_reconstruct_from_style`]）：`__zw_style_shorthand_reconstruct`
//! 分派臂（font 臂后，callbacks 无条件调用、家族门在函数内）——从 style
//! 声明串槽模型合并（家族简写声明经 expand_shorthands 发射落槽＋旁路边长手
//! 按序覆写，末次胜）＋canonical 串化：全写 12 槽四边全等才发射单复合形
//!（初值分量省略——`border-top: thin`→`thin` 判官形）；轴 4 槽 rect 折叠
//!（1-4 值形，无初值省略）；单边 3 槽复合形。css-wide 裁决：目标面全槽同
//! 关键字 → 返该关键字，任一槽混入 → 空串；var() 渗入目标面 → 空串（目标
//! 本名简写声明 var() → 原文回显 pending-substitution——background 臂
//! foo7 判官形同源）；简写声明展开失败（raw 车道残形）→ 整面空串；目标面
//! 零槽声明 → 空串（getter 空值语义——invalid 页 getPropertyValue=="" 判官
//! 通道）。border-image-*/逻辑边/半径邻名不占边槽。
//!
//! 本模块双化身合卷交付：接线面（css_style_declaration.rs 分派臂・callbacks.rs
//! 读臂・part03.js 读旁路・mod.rs 注册）与模块体分头实现后合并，判据单测
//! 为合卷验收面。零 DOM 状态（纯函数）。
//!
//! https://drafts.csswg.org/css-backgrounds-3/#border-shorthands
//! https://drafts.csswg.org/css-backgrounds-3/#border
//! https://drafts.csswg.org/cssom-1/#serialize-a-css-shorthand

use super::css_style_declaration::{StyleDecl, style_attr_decls};

/// CSS-wide 关键字集合（css-cascade-5 wide-keywords；background 臂同口径）。
const CSS_WIDE_KEYWORDS: [&str; 6] = ["initial", "inherit", "unset", "revert", "revert-layer", "default"];

/// `border` 全写复位语义的 border-image-* 初值对（css-backgrounds-3 §border：
/// "the border shorthand resets border-image to its initial value"——初值形
/// 対 `test_shorthand_value` 判官：none/100%/1/0/stretch）。
/// https://drafts.csswg.org/css-backgrounds-3/#border
const BORDER_IMAGE_RESETS: [(&str, &str); 5] = [
    ("border-image-source", "none"),
    ("border-image-slice", "100%"),
    ("border-image-width", "1"),
    ("border-image-outset", "0"),
    ("border-image-repeat", "stretch"),
];

/// border 家族简写名判定（物理域：全写 + 三轴 + 四边；逻辑边/轴不在本刀
/// F 页判据域，站账）。返 Some(长手名单)＝简写名；None＝非家族名。
pub(crate) fn border_family_longhands(prop: &str) -> Option<Vec<&'static str>> {
    let p = prop.to_ascii_lowercase();
    let wings = |axis: &str| -> Vec<&'static str> {
        ["top", "right", "bottom", "left"]
            .iter()
            .map(|s| -> &'static str {
                // 常量名拼接在 const 上下文不可行，物理名全集在此逐轴枚举。
                match (axis, *s) {
                    ("width", "top") => "border-top-width",
                    ("width", "right") => "border-right-width",
                    ("width", "bottom") => "border-bottom-width",
                    ("width", "left") => "border-left-width",
                    ("style", "top") => "border-top-style",
                    ("style", "right") => "border-right-style",
                    ("style", "bottom") => "border-bottom-style",
                    ("style", "left") => "border-left-style",
                    (_, "top") => "border-top-color",
                    (_, "right") => "border-right-color",
                    (_, "bottom") => "border-bottom-color",
                    (_, "left") => "border-left-color",
                    _ => unreachable!(),
                }
            })
            .collect()
    };
    match p.as_str() {
        "border" => {
            let mut names: Vec<&'static str> = Vec::with_capacity(17);
            for side in ["top", "right", "bottom", "left"] {
                names.push(match side {
                    "top" => "border-top-width",
                    "right" => "border-right-width",
                    "bottom" => "border-bottom-width",
                    _ => "border-left-width",
                });
                names.push(match side {
                    "top" => "border-top-style",
                    "right" => "border-right-style",
                    "bottom" => "border-bottom-style",
                    _ => "border-left-style",
                });
                names.push(match side {
                    "top" => "border-top-color",
                    "right" => "border-right-color",
                    "bottom" => "border-bottom-color",
                    _ => "border-left-color",
                });
            }
            names.extend(BORDER_IMAGE_RESETS.iter().map(|(n, _)| *n));
            Some(names)
        }
        "border-width" => Some(wings("width")),
        "border-style" => Some(wings("style")),
        "border-color" => Some(wings("color")),
        "border-top" => Some(vec!["border-top-width", "border-top-style", "border-top-color"]),
        "border-right" => Some(vec!["border-right-width", "border-right-style", "border-right-color"]),
        "border-bottom" => Some(vec![
            "border-bottom-width",
            "border-bottom-style",
            "border-bottom-color",
        ]),
        "border-left" => Some(vec!["border-left-width", "border-left-style", "border-left-color"]),
        _ => None,
    }
}

/// 写面：border 家族简写展开为长手 (名,值) 对 JSON。
///
/// - `None`：非家族名（分派链续走其余简写臂）。
/// - `Some("")`：var() / 整值 CSS-wide / 展开失败（validate 门前置已拒非法
///   值，防御臂）→ shim 回落简写名 raw 存储。
/// - `Some(json)`：空值 → 名单 remove 对（简写 remove 语义，T50 契约；
///   `border` 含 border-image 复位对全清）；展开成功 → (12|4|3 + border
///   全写加 5 复位对) JSON。
pub(crate) fn border_family_expand_json(prop: &str, value: &str) -> Option<String> {
    let longhands = border_family_longhands(prop)?;
    let value = value.trim();
    if value.is_empty() {
        let pairs: Vec<(String, &str)> = longhands.iter().map(|n| ((*n).to_string(), "")).collect();
        return Some(serde_json::to_string(&pairs).unwrap_or_default());
    }
    if value.contains("var(") || CSS_WIDE_KEYWORDS.iter().any(|k| value.eq_ignore_ascii_case(k)) {
        return Some(String::new());
    }
    let expanded =
        zero_style_system::expand_shorthands(&[(prop.to_ascii_lowercase(), value.to_string(), false, (0, 0, 0))]);
    if expanded.is_empty() {
        return Some(String::new());
    }
    let mut pairs: Vec<(String, String)> = expanded.into_iter().map(|(p, v, _, _)| (p, v)).collect();
    if prop.eq_ignore_ascii_case("border") {
        // border 全写复位语义（css-backgrounds-3 §border）——展开名单长手后
        // 追加 border-image 初值复位对。
        pairs.extend(
            BORDER_IMAGE_RESETS
                .iter()
                .map(|(n, v)| ((*n).to_string(), (*v).to_string())),
        );
    }
    Some(serde_json::to_string(&pairs).unwrap_or_default())
}

/// border-image 简写 getter 读臂（css-backgrounds-3 §border 全写复位后
/// getter 形——border-style-length 'Set border as 1px solid black'
/// `borderImage=="none"` 判官形）：块内无 border-image 本名声明且五长手
/// 全在列全初值 → "none"；有本名声明 → last-wins raw echo（parsing/
/// border-image-valid `should set the property value` 判官形——精确归一
/// 序列化域另刀站账）；任一长手非初值（非复位形）或缺槽 → 空串。
fn border_image_reconstruct(raw: &str) -> String {
    // 本名声明 last-wins（级联末次胜——与 base readDeclValue 末次胜语义同形；
    // 重复声明形仲裁件收口：首现即返＝first-wins 分叉，语料虽未覆盖仍按
    // 级联语义归位）。本名值优先于复位形与长手否决（base echo 域——
    // base getter 对本名声明回显存储值，不因后位长手覆写改道）。
    let decls = style_attr_decls(raw);
    if let Some(d) = decls.iter().rev().find(|d| d.prop == "border-image") {
        return d.value.clone();
    }
    let mut seen = [false; 5];
    for StyleDecl { prop, value, .. } in decls {
        match prop.as_str() {
            "border-image" => {}
            "border-image-source" => {
                if !value.trim().eq_ignore_ascii_case("none") {
                    return String::new();
                }
                seen[0] = true;
            }
            "border-image-slice" => {
                if !value.trim().eq_ignore_ascii_case("100%") {
                    return String::new();
                }
                seen[1] = true;
            }
            "border-image-width" => {
                if !value.trim().eq_ignore_ascii_case("1") {
                    return String::new();
                }
                seen[2] = true;
            }
            "border-image-outset" => {
                if !value.trim().eq_ignore_ascii_case("0") {
                    return String::new();
                }
                seen[3] = true;
            }
            "border-image-repeat" => {
                if !value.trim().eq_ignore_ascii_case("stretch") {
                    return String::new();
                }
                seen[4] = true;
            }
            _ => {}
        }
    }
    if seen.iter().all(|s| *s) {
        "none".to_string()
    } else {
        String::new()
    }
}

/// 读面槽模型：4 边（top/right/bottom/left 序）× 宽/式/色。
#[derive(Default)]
struct BorderSlotsRead {
    width: [Option<String>; 4],
    style: [Option<String>; 4],
    color: [Option<String>; 4],
}

/// 读面目标域：全写 12 槽 / 轴 4 槽（0=width 1=style 2=color）/ 单边 3 槽。
enum BorderReadTarget {
    Full,
    Wing(u8),
    Side(u8),
}

/// 路手槽赋值（旁路边长手直接覆写；border-image-*/逻辑边/半径邻名不占边槽）。
fn assign_border_slot(slots: &mut BorderSlotsRead, name: &str, value: &str) {
    match name {
        "border-top-width" => slots.width[0] = Some(value.to_string()),
        "border-right-width" => slots.width[1] = Some(value.to_string()),
        "border-bottom-width" => slots.width[2] = Some(value.to_string()),
        "border-left-width" => slots.width[3] = Some(value.to_string()),
        "border-top-style" => slots.style[0] = Some(value.to_string()),
        "border-right-style" => slots.style[1] = Some(value.to_string()),
        "border-bottom-style" => slots.style[2] = Some(value.to_string()),
        "border-left-style" => slots.style[3] = Some(value.to_string()),
        "border-top-color" => slots.color[0] = Some(value.to_string()),
        "border-right-color" => slots.color[1] = Some(value.to_string()),
        "border-bottom-color" => slots.color[2] = Some(value.to_string()),
        "border-left-color" => slots.color[3] = Some(value.to_string()),
        _ => {}
    }
}

/// 槽解析：初值兜底（css-backgrounds-3 初值表 width=medium/style=none/
/// color=currentcolor），返目标面相关槽值列（Full=12：逐边 [w,s,c]；Wing=4；
/// Side=3）＋任一槽是否已声明。
fn resolve_border_slots(slots: &BorderSlotsRead, target: &BorderReadTarget) -> (Vec<String>, bool) {
    let d = |v: &Option<String>, def: &str| v.clone().unwrap_or_else(|| def.to_string());
    let mut out = Vec::new();
    let mut declared = false;
    match target {
        BorderReadTarget::Full => {
            for i in 0..4 {
                for (arr, def) in [
                    (&slots.width, "medium"),
                    (&slots.style, "none"),
                    (&slots.color, "currentcolor"),
                ] {
                    if arr[i].is_some() {
                        declared = true;
                    }
                    out.push(d(&arr[i], def));
                }
            }
        }
        BorderReadTarget::Wing(axis) => {
            let arr = match *axis {
                0 => &slots.width,
                1 => &slots.style,
                _ => &slots.color,
            };
            let def = match *axis {
                0 => "medium",
                1 => "none",
                _ => "currentcolor",
            };
            for v in arr {
                if v.is_some() {
                    declared = true;
                }
                out.push(d(v, def));
            }
        }
        BorderReadTarget::Side(side) => {
            let i = *side as usize;
            for (arr, def) in [
                (&slots.width, "medium"),
                (&slots.style, "none"),
                (&slots.color, "currentcolor"),
            ] {
                if arr[i].is_some() {
                    declared = true;
                }
                out.push(d(&arr[i], def));
            }
        }
    }
    (out, declared)
}

/// 单边复合形串化（width style color 序；初值分量省略——cssom-1 shorthand
/// serialization：`border-top: thin` → `thin` 判官形；全初值 → 空串）。
fn side_triple(w: &str, s: &str, c: &str) -> String {
    let mut parts: Vec<&str> = Vec::with_capacity(3);
    if !w.eq_ignore_ascii_case("medium") {
        parts.push(w);
    }
    if !s.eq_ignore_ascii_case("none") {
        parts.push(s);
    }
    if !c.eq_ignore_ascii_case("currentcolor") {
        parts.push(c);
    }
    parts.join(" ")
}

/// 轴 4 槽 rect 折叠（cssom-1 rect serialization 1-4 值形；无初值省略——
/// rect 形不空发）。
fn rect_collapse(v: &[String]) -> String {
    let eq = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let (t, r, b, l) = (v[0].as_str(), v[1].as_str(), v[2].as_str(), v[3].as_str());
    if eq(t, r) && eq(r, b) && eq(b, l) {
        t.to_string()
    } else if eq(t, b) && eq(r, l) {
        format!("{t} {r}")
    } else if eq(r, l) {
        format!("{t} {r} {b}")
    } else {
        format!("{t} {r} {b} {l}")
    }
}

/// 读面：从 style 声明串重组 border 家族简写 specified 串。非家族名 /
/// 不可串化 / 目标面槽位不全 → 空串。
///
/// 覆盖门（续轮补，cssom-1 shorthand serialization 判官形）：简写 getter
/// 只在自身组件长手**全部在列**才串化（Chromium 三引擎活体——WPT
/// style-border-shorthand-var `border==''`（width-only 态）＋
/// border-shorthand-keyword `border-bottom==''`（color-only 态）判官；
/// 简写集全展开时缺省分量初值填充 → 恒覆盖，-valid 页回显不受影响）。
pub(crate) fn border_family_reconstruct_from_style(raw: &str, prop: &str) -> String {
    let p = prop.to_ascii_lowercase();
    if p == "border-image" {
        return border_image_reconstruct(raw);
    }
    let target = match p.as_str() {
        "border" => BorderReadTarget::Full,
        "border-width" => BorderReadTarget::Wing(0),
        "border-style" => BorderReadTarget::Wing(1),
        "border-color" => BorderReadTarget::Wing(2),
        "border-top" => BorderReadTarget::Side(0),
        "border-right" => BorderReadTarget::Side(1),
        "border-bottom" => BorderReadTarget::Side(2),
        "border-left" => BorderReadTarget::Side(3),
        _ => return String::new(),
    };
    if raw.trim().is_empty() {
        return String::new();
    }
    let mut slots = BorderSlotsRead::default();
    let mut shorthand_invalid = false;
    for StyleDecl { prop, value, .. } in style_attr_decls(raw) {
        let v = value.trim();
        if v.is_empty() {
            continue;
        }
        match prop.as_str() {
            "border" | "border-width" | "border-style" | "border-color" | "border-top" | "border-right"
            | "border-bottom" | "border-left" => {
                // var() 简写声明：目标本名 → pending-substitution 原文回显
                //（shorthand getter 对 var 简写返原 token 流——cssom shorthand
                // serialization foo7 判官形，background 臂同源）；非目标家族
                // 简写 → 变量渗入目标面组件，specified 面不可串化。
                if v.contains("var(") {
                    if prop == p {
                        return v.to_string();
                    }
                    return String::new();
                }
                let expanded = zero_style_system::expand_shorthands(&[(prop.clone(), v.to_string(), false, (0, 0, 0))]);
                if expanded.is_empty() {
                    // 简写声明文法非法（raw 车道残形）→ 整面不可串化（Blink：
                    // 声明 parse 期已弃，getter 空值语义——background 臂同口径）。
                    shorthand_invalid = true;
                    continue;
                }
                for (n, val, _, _) in expanded {
                    assign_border_slot(&mut slots, &n, &val);
                }
            }
            name => assign_border_slot(&mut slots, name, v),
        }
    }
    if shorthand_invalid {
        return String::new();
    }
    let (resolved, _declared) = resolve_border_slots(&slots, &target);
    // 覆盖门：目标面组件槽全声明才串化（cssom-1 shorthand serialization
    // ——部分槽态 getter 空值语义，style-border-shorthand-var/
    // border-shorthand-keyword 三引擎判官形；零声明是其子集）。
    let covered = match &target {
        BorderReadTarget::Full => {
            slots.width.iter().all(|v| v.is_some())
                && slots.style.iter().all(|v| v.is_some())
                && slots.color.iter().all(|v| v.is_some())
        }
        BorderReadTarget::Wing(axis) => {
            let arr = match *axis {
                0 => &slots.width,
                1 => &slots.style,
                _ => &slots.color,
            };
            arr.iter().all(|v| v.is_some())
        }
        BorderReadTarget::Side(side) => {
            let i = *side as usize;
            slots.width[i].is_some() && slots.style[i].is_some() && slots.color[i].is_some()
        }
    };
    if !covered {
        return String::new();
    }
    // 任一相关槽含 var()（旁路长手直写变量）→ specified 面不可串化。
    if resolved.iter().any(|v| v.contains("var(")) {
        return String::new();
    }
    // CSS-wide 裁决：目标面全槽同关键字 → 该关键字；任一槽 CSS-wide（混合）
    // → 空串（css-cascade-5：shorthand getter 无可表达关键字整体形——
    // background 臂 'initial keyword not surviving an override' 判官形同源）。
    let wide: Vec<bool> = resolved
        .iter()
        .map(|v| CSS_WIDE_KEYWORDS.iter().any(|k| v.eq_ignore_ascii_case(k)))
        .collect();
    if wide.iter().all(|w| *w) {
        let first = &resolved[0];
        return if resolved.iter().all(|v| v.eq_ignore_ascii_case(first)) {
            first.clone()
        } else {
            String::new()
        };
    }
    if wide.iter().any(|w| *w) {
        return String::new();
    }
    match target {
        BorderReadTarget::Full => {
            // 四边 (w,s,c) 全等才可单复合形串化（css-backgrounds-3：边间不均
            // 时 shorthand 无整体形）；逐边初值分量省略。
            let eq = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
            let trip = |i: usize| {
                (
                    resolved[i * 3].as_str(),
                    resolved[i * 3 + 1].as_str(),
                    resolved[i * 3 + 2].as_str(),
                )
            };
            let (w0, s0, c0) = trip(0);
            for i in 1..4 {
                let (wi, si, ci) = trip(i);
                if !(eq(w0, wi) && eq(s0, si) && eq(c0, ci)) {
                    return String::new();
                }
            }
            side_triple(w0, s0, c0)
        }
        BorderReadTarget::Wing(_) => rect_collapse(&resolved),
        // Side 目标：resolve 已投影该边 3 槽。
        BorderReadTarget::Side(_) => side_triple(&resolved[0], &resolved[1], &resolved[2]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_family_longhands_scope() {
        // 家族名判定：8 名在册；逻辑边/轴不在本刀域；非家族名 None。
        assert!(border_family_longhands("border").is_some());
        assert!(border_family_longhands("Border-Width").is_some());
        assert!(border_family_longhands("border-top").is_some());
        assert!(border_family_longhands("border-left").is_some());
        assert!(border_family_longhands("border-inline-start").is_none());
        assert!(border_family_longhands("border-radius").is_none());
        assert!(border_family_longhands("border-image").is_none());
        assert!(border_family_longhands("background").is_none());
        // `border` 名单 = 12 边长手 + 5 border-image 复位名。
        let names = border_family_longhands("border").unwrap();
        assert_eq!(names.len(), 17);
        assert_eq!(names[0], "border-top-width");
        assert_eq!(names[2], "border-top-color");
        assert_eq!(names[16], "border-image-repeat");
        assert_eq!(border_family_longhands("border-width").unwrap().len(), 4);
        assert_eq!(border_family_longhands("border-top").unwrap().len(), 3);
    }

    #[test]
    fn test_expand_empty_returns_remove_list() {
        let json = border_family_expand_json("border", "").unwrap();
        let pairs: Vec<(String, String)> = serde_json::from_str(&json).unwrap();
        assert_eq!(pairs.len(), 17);
        assert!(pairs.iter().all(|(_, v)| v.is_empty()));
        assert_eq!(pairs[0].0, "border-top-width");
        let json4 = border_family_expand_json("border-style", " ").unwrap();
        let pairs4: Vec<(String, String)> = serde_json::from_str(&json4).unwrap();
        assert_eq!(pairs4.len(), 4);
    }

    #[test]
    fn test_expand_csswide_and_var_gate_yields_raw() {
        // 整值 CSS-wide / var() → Some("")（shim 回落简写名 raw 存储）。
        assert_eq!(border_family_expand_json("border", "inherit"), Some(String::new()));
        assert_eq!(border_family_expand_json("border", "var(--x)"), Some(String::new()));
        assert_eq!(border_family_expand_json("border-top", "unset"), Some(String::new()));
    }

    #[test]
    fn test_expand_border_full_writes_17_pairs() {
        let json = border_family_expand_json("border", "5px dotted blue").unwrap();
        let pairs: Vec<(String, String)> = serde_json::from_str(&json).unwrap();
        let get = |n: &str| pairs.iter().find(|(p, _)| p == n).unwrap().1.clone();
        assert_eq!(get("border-top-width"), "5px");
        assert_eq!(get("border-right-style"), "dotted");
        assert_eq!(get("border-bottom-color"), "blue");
        assert_eq!(get("border-left-width"), "5px");
        // border-image 复位初值判官形（parsing/border-shorthand.html）。
        assert_eq!(get("border-image-source"), "none");
        assert_eq!(get("border-image-slice"), "100%");
        assert_eq!(get("border-image-width"), "1");
        assert_eq!(get("border-image-outset"), "0");
        assert_eq!(get("border-image-repeat"), "stretch");
        assert_eq!(pairs.len(), 17);
    }

    #[test]
    fn test_expand_side_fills_initials() {
        // 缺省分量落初值判官形：`border-top: thin` → style none・color
        // currentcolor（thin ∈ <line-width> 关键字）；`border-right: double`
        // → width medium 判官形（parsing/border-shorthand.html）。
        let json = border_family_expand_json("border-top", "thin").unwrap();
        let pairs: Vec<(String, String)> = serde_json::from_str(&json).unwrap();
        let get = |n: &str| pairs.iter().find(|(p, _)| p == n).unwrap().1.clone();
        assert_eq!(get("border-top-width"), "thin");
        assert_eq!(get("border-top-style"), "none");
        assert_eq!(get("border-top-color"), "currentcolor");
        assert_eq!(pairs.len(), 3);
        let json2 = border_family_expand_json("border-right", "double").unwrap();
        let pairs2: Vec<(String, String)> = serde_json::from_str(&json2).unwrap();
        let get2 = |n: &str| pairs2.iter().find(|(p, _)| p == n).unwrap().1.clone();
        assert_eq!(get2("border-right-width"), "medium");
        assert_eq!(get2("border-right-style"), "double");
        assert_eq!(get2("border-right-color"), "currentcolor");
    }

    #[test]
    fn test_expand_wing_rect_spread() {
        let json = border_family_expand_json("border-width", "1px 2px").unwrap();
        let pairs: Vec<(String, String)> = serde_json::from_str(&json).unwrap();
        let get = |n: &str| pairs.iter().find(|(p, _)| p == n).unwrap().1.clone();
        assert_eq!(get("border-top-width"), "1px");
        assert_eq!(get("border-right-width"), "2px");
        assert_eq!(get("border-bottom-width"), "1px");
        assert_eq!(get("border-left-width"), "2px");
    }

    #[test]
    fn test_expand_invalid_yields_empty_defensive() {
        // validate 前置已拒；本臂对漏网非法值防御性返 Some("")（回落 raw
        // 存储，与 background 臂同口径）。判官形取 parsing/invalid 页实集。
        assert_eq!(
            border_family_expand_json("border", "2px solid color-mix(42deg)"),
            Some(String::new())
        );
        assert_eq!(border_family_expand_json("border", "auto"), Some(String::new()));
        assert_eq!(
            border_family_expand_json("border", "thin double green 1px"),
            Some(String::new())
        );
        assert_eq!(border_family_expand_json("border", "-2em"), Some(String::new()));
        assert_eq!(border_family_expand_json("border-width", "none"), Some(String::new()));
        assert_eq!(
            border_family_expand_json("border-width", "thin medium thick medium thin"),
            Some(String::new())
        );
        assert_eq!(border_family_expand_json("border-width", "-1px"), Some(String::new()));
        assert_eq!(
            border_family_expand_json("border-color", "black, white"),
            Some(String::new())
        );
        assert_eq!(
            border_family_expand_json("border-color", "black white red green blue"),
            Some(String::new())
        );
    }

    #[test]
    fn test_non_family_name_yields_none() {
        // 非家族名 None＝分派链续走其余简写臂（transition/mask/...）。
        assert_eq!(border_family_expand_json("border-radius", "4px"), None);
        assert_eq!(border_family_expand_json("color", "red"), None);
        assert_eq!(border_family_expand_json("border-collapse", "collapse"), None);
    }

    #[test]
    fn test_reconstruct_non_family_and_empty() {
        assert_eq!(border_family_reconstruct_from_style("color: red", "border-radius"), "");
        assert_eq!(border_family_reconstruct_from_style("", "border"), "");
        // 目标面零槽声明 → 空串（getter 空值语义）。
        assert_eq!(border_family_reconstruct_from_style("color: red", "border"), "");
        assert_eq!(border_family_reconstruct_from_style("color: red", "border-width"), "");
        // 相关域外槽声明不触发（style 槽在、width 槽零声明 → width 轴空面）。
        assert_eq!(
            border_family_reconstruct_from_style("border-top-style: solid", "border-width"),
            ""
        );
    }

    #[test]
    fn test_reconstruct_side_triple_and_initial_omission() {
        let raw = "border-top-width: 1px; border-top-style: dotted; border-top-color: red";
        assert_eq!(
            border_family_reconstruct_from_style(raw, "border-top"),
            "1px dotted red"
        );
        // 初值分量省略（border-valid.html 判官形）——简写集全展开缺省分量
        // 初值填充 → 侧三槽全覆盖，单初值分量发射合法形。
        assert_eq!(
            border_family_reconstruct_from_style(
                "border-top-width: thin; border-top-style: none; border-top-color: currentcolor",
                "border-top"
            ),
            "thin"
        );
        // 覆盖门：部分槽态 getter 空值语义（cssom-1 shorthand serialization
        // ——border-shorthand-keyword var 判官形 `border-bottom==''`）。
        assert_eq!(
            border_family_reconstruct_from_style("border-top-width: thin", "border-top"),
            ""
        );
        assert_eq!(
            border_family_reconstruct_from_style("border-right-style: double", "border-right"),
            ""
        );
        assert_eq!(
            border_family_reconstruct_from_style("border-bottom-color: green", "border-bottom"),
            ""
        );
    }

    #[test]
    fn test_reconstruct_full_uniform_and_reorder() {
        // 家族简写声明落槽（decl loop 展开通道）＋canonical 重排（border-valid.html：
        // 'green double thin' → 'thin double green'）。
        assert_eq!(
            border_family_reconstruct_from_style("border: green double thin", "border"),
            "thin double green"
        );
        assert_eq!(
            border_family_reconstruct_from_style("border: 1px dotted red", "border"),
            "1px dotted red"
        );
        // 边间不均 → 无整体形。
        assert_eq!(
            border_family_reconstruct_from_style("border: 1px solid red; border-top-color: blue", "border"),
            ""
        );
    }

    #[test]
    fn test_reconstruct_wing_rect_collapse() {
        assert_eq!(
            border_family_reconstruct_from_style("border-width: 1px 2px", "border-width"),
            "1px 2px"
        );
        assert_eq!(
            border_family_reconstruct_from_style("border-width: 1px 2px 3px 4px", "border-width"),
            "1px 2px 3px 4px"
        );
        // 覆盖门：部分槽声明 → 空串（cssom-1 shorthand serialization——
        // style-border-shorthand-var `border==''` width-only 判官同族）。
        assert_eq!(
            border_family_reconstruct_from_style("border-left-width: 2px", "border-width"),
            ""
        );
    }

    #[test]
    fn test_reconstruct_full_coverage_gate() {
        // 覆盖门 Full 面：width-only 态 → 空串（style-border-shorthand-var
        // 'border==""' 三引擎判官）；简写集全展开（含初值填充）→ 复合形。
        assert_eq!(
            border_family_reconstruct_from_style(
                "border-top-width: 2px; border-right-width: 2px; border-bottom-width: 2px; border-left-width: 2px",
                "border"
            ),
            ""
        );
        assert_eq!(
            border_family_reconstruct_from_style(
                "border-top-width: 1px; border-right-width: 1px; border-bottom-width: 1px; border-left-width: 1px; border-top-style: solid; border-right-style: solid; border-bottom-style: solid; border-left-style: solid; border-top-color: red; border-right-color: red; border-bottom-color: red; border-left-color: red",
                "border"
            ),
            "1px solid red"
        );
    }

    #[test]
    fn test_reconstruct_border_image_reset_arm() {
        // border 全写复位形（border-style-length 'Set border as 1px solid
        // black' 判官）：五长手全初值 → "none"；缺槽/非初值 → 空串；本名
        // 声明 → last-wins raw echo（parsing/border-image-valid 判官形）。
        assert_eq!(
            border_family_reconstruct_from_style(
                "border-image-source: none; border-image-slice: 100%; border-image-width: 1; border-image-outset: 0; border-image-repeat: stretch",
                "border-image"
            ),
            "none"
        );
        assert_eq!(
            border_family_reconstruct_from_style("border-image-source: none; border-image-slice: 100%", "border-image"),
            ""
        );
        assert_eq!(
            border_family_reconstruct_from_style(
                "border-image-source: url(a.png); border-image-slice: 100%; border-image-width: 1; border-image-outset: 0; border-image-repeat: stretch",
                "border-image"
            ),
            ""
        );
        // 本名声明 raw echo：border-image-valid 判官形（e.style['border-image']
        // 赋值后 getter ≠ ""，css-backgrounds-3 last-wins 域）。
        assert_eq!(
            border_family_reconstruct_from_style("border-image: url(a.png)", "border-image"),
            "url(a.png)"
        );
        assert_eq!(
            border_family_reconstruct_from_style("border-image: none", "border-image"),
            "none"
        );
        // 重复声明 last-wins（级联末次胜，仲裁件收口）：末次值回显；
        // 本名声明不被后位长手否决改道（base echo 域）。
        assert_eq!(
            border_family_reconstruct_from_style("border-image: url(a.png); border-image: url(b.png)", "border-image"),
            "url(b.png)"
        );
        assert_eq!(
            border_family_reconstruct_from_style("border-image: url(a.png); border-image-source: red", "border-image"),
            "url(a.png)"
        );
    }

    #[test]
    fn test_reconstruct_csswide_adjudication() {
        // 全槽同关键字 → 该关键字；混合 → 空串。
        assert_eq!(
            border_family_reconstruct_from_style("border: inherit", "border"),
            "inherit"
        );
        assert_eq!(
            border_family_reconstruct_from_style("border-top: unset", "border-top"),
            "unset"
        );
        assert_eq!(
            border_family_reconstruct_from_style("border-width: initial", "border-width"),
            "initial"
        );
        assert_eq!(
            border_family_reconstruct_from_style("border-top-width: inherit; border-top-style: solid", "border-top"),
            ""
        );
    }

    #[test]
    fn test_reconstruct_var_gate_and_echo() {
        // 目标本名 var() 简写声明 → 原文回显（pending-substitution）。
        assert_eq!(
            border_family_reconstruct_from_style("border-top: var(--x)", "border-top"),
            "var(--x)"
        );
        assert_eq!(
            border_family_reconstruct_from_style("border-width: var(--w)", "border-width"),
            "var(--w)"
        );
        // 非目标家族 var() 渗入 / 旁路长手 var() → 不可串化。
        assert_eq!(
            border_family_reconstruct_from_style("border: 1px solid red; border-top: var(--x)", "border"),
            ""
        );
        assert_eq!(
            border_family_reconstruct_from_style("border-top-width: var(--w)", "border-top"),
            ""
        );
    }

    #[test]
    fn test_reconstruct_invalid_decl_defense() {
        // raw 车道残形（简写声明展开失败）→ 整面空串。
        assert_eq!(border_family_reconstruct_from_style("border: auto", "border"), "");
        assert_eq!(
            border_family_reconstruct_from_style("border-width: none", "border-width"),
            ""
        );
        assert_eq!(
            border_family_reconstruct_from_style("border-color: black, white", "border-color"),
            ""
        );
    }
}
