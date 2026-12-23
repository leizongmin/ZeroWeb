//! background 简写 CSSOM 展开/读重组（wptfyi-css k38400 css-backgrounds 计分面）。
//!
//! 写面（[`background_shorthand_expand_json`]）：`__zw_style_shorthand_expand`
//! 分派臂——`background` 简写展开落 8 长手 (名,值) 对 JSON（cssom-1 简写 set
//! 复位语义 + `test_shorthand_value` style.length 记账：简写键不占声明位）。
//! 展开文法单源 style-system [`zero_style_system::expand_shorthands`]；
//! position 值经 [`canon_position`] store-time canonical（长手 getter 原文
//! echo——WPT `top left`→`left top` 判官形，style-system 侧钉保持原形故在
//! engine 落库位裁）。var() / 整值 CSS-wide 关键字返空串 → shim 回落简写名
//! raw 存储（cascade 语义；keyword 页 `background: inherit` cssText 原文
//! 回显判官形）。
//!
//! 读面（[`background_reconstruct_from_style`]）：`__zw_style_shorthand_reconstruct`
//! 分派臂——从 style 声明串（attr 原文域）槽模型合并（简写声明展开发射 8 槽
//! ＋旁路长手按序覆写，末次胜）＋canonical 层串化（初值分量省略；层内空缺
//! `none` 占位保层位——serialization 页判官形）。全 8 槽同 CSS-wide 关键字
//! → 返该关键字；任一槽 CSS-wide（混合）→ 空串（specified 面不可串化）；
//! 任一槽含 var() → 空串。`background-position` 名走同槽模型的 position
//! 投影（x/y 长手缺位合成——cssom style-background-position-longhands 判官形）。
//!
//! 写读双臂由 shim 两读旁路（part03 wired/plain readProp font 臂对偶）与
//! cssText 物理折叠臂（`_zwPhysShorthandFold` background 家族）共同消费；
//! 本模块零 DOM 状态（纯函数）。
//!
//! https://drafts.csswg.org/css-backgrounds-3/#background
//! https://drafts.csswg.org/css-backgrounds-4/#background-position-longhands

use super::css_style_declaration::{StyleDecl, style_attr_decls, ts_split_layers};

/// background 简写展开落库的 8 长手名单（展开发射序 = style-system emission 序；
/// remove 语义与 style.length 记账同名单）。
const BG_LONGHANDS: [&str; 8] = [
    "background-color",
    "background-image",
    "background-repeat",
    "background-position",
    "background-size",
    "background-attachment",
    "background-clip",
    "background-origin",
];

/// CSS-wide 关键字集合（css-cascade-5 wide-keywords；`default` 别名与 font 臂同口径）。
const CSS_WIDE_KEYWORDS: [&str; 6] = ["initial", "inherit", "unset", "revert", "revert-layer", "default"];

/// 写面：`background` 简写展开为 8 长手 (名,值) 对 JSON。
///
/// - 空值 → 8 remove 对（简写 remove 语义，T50 契约）。
/// - var() / 整值 CSS-wide → 空串（gate 让位——shim 回落简写名 raw 存储）。
/// - 展开失败 → 空串（调用方 validate 前置门已拒非法值，防御臂）。
/// - 展开成功 → 8 对 JSON；position 值 store-time [`canon_position`]。
pub(crate) fn background_shorthand_expand_json(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        let pairs: Vec<(String, &str)> = BG_LONGHANDS.iter().map(|n| ((*n).to_string(), "")).collect();
        return serde_json::to_string(&pairs).unwrap_or_default();
    }
    // var()（css-variables-1 §3 parse 期恒有效）与整值 CSS-wide（cascade 语义）
    // gate 让位：简写名 canonical 存储，读面 raw 回显。
    if value.contains("var(") || CSS_WIDE_KEYWORDS.iter().any(|k| value.eq_ignore_ascii_case(k)) {
        return String::new();
    }
    let expanded =
        zero_style_system::expand_shorthands(&[("background".to_string(), value.to_string(), false, (0, 0, 0))]);
    if expanded.is_empty() {
        return String::new();
    }
    let pairs: Vec<(String, String)> = expanded
        .into_iter()
        .map(|(p, v, _, _)| {
            let v = if p == "background-position" {
                canon_position(&v)
            } else {
                v
            };
            (p, v)
        })
        .collect();
    serde_json::to_string(&pairs).unwrap_or_default()
}

/// 读面：从 style 声明串重组 `background` 简写 specified 串（或
/// `background-position` 长手投影）。非本家族名 / 不可串化 → 空串。
pub(crate) fn background_reconstruct_from_style(raw: &str, prop: &str) -> String {
    let position_only = prop.eq_ignore_ascii_case("background-position");
    if !position_only && !prop.eq_ignore_ascii_case("background") {
        return String::new();
    }
    if raw.trim().is_empty() {
        return String::new();
    }
    let mut slots = BgSlotsRead::default();
    let mut shorthand_invalid = false;
    for StyleDecl { prop, value, .. } in style_attr_decls(raw) {
        if value.trim().is_empty() {
            continue;
        }
        match prop.as_str() {
            "background" => {
                let v = value.trim();
                // var() 简写声明：pending-substitution 原文回显（shorthand getter
                // 对 var 简写返原 token 流——cssom shorthand-serialization foo7 判官形）。
                if v.contains("var(") {
                    return v.to_string();
                }
                let expanded = zero_style_system::expand_shorthands(&[(
                    "background".to_string(),
                    v.to_string(),
                    false,
                    (0, 0, 0),
                )]);
                if expanded.is_empty() {
                    // 简写声明文法非法（raw 车道残形）→ 整块不可串化（Blink：
                    // 声明 parse 期已弃，getter 空值语义）。
                    shorthand_invalid = true;
                    continue;
                }
                for (p, val, _, _) in expanded {
                    assign_slot(&mut slots, &p, &val);
                }
            }
            name => assign_slot(&mut slots, name, value.trim()),
        }
    }
    if shorthand_invalid {
        return String::new();
    }
    // 刀csp-clone（wptfyi-network DC-2）：零 background 家族声明 → 简写读空值语义
    //——raw 无任何 background 长手/简写声明时（如 `color: red` 单声明块），简写
    // getter 返空串（CSSOM §serialize：无声明可串化；Chromium 活体
    // `cssText='color: red'` 后 background getter 为 ""，corpus
    // inline-style-allowed-while-cloning-objects 子测 12 判官形）。既有 'none'
    // 占位形（下方 parts.is_empty 臂）只服务**已声明**槽的全初值层（multi-layer
    // 中位判官形），零声明面不发射层位。position 投影（position_only）维持既有形
    //（该车道本刀无判据，不扩面）。
    // https://drafts.csswg.org/css-backgrounds-3/#background
    if !position_only
        && slots.color.is_none()
        && slots.image.is_none()
        && slots.repeat.is_none()
        && slots.position.is_none()
        && slots.position_x.is_none()
        && slots.position_y.is_none()
        && slots.size.is_none()
        && slots.attachment.is_none()
        && slots.clip.is_none()
        && slots.origin.is_none()
    {
        return String::new();
    }
    let resolved = resolve_slots(&slots);
    // 任一槽含 var() → specified 面不可串化（token 流无简写整体形）。
    if resolved.iter().any(|(_, v)| v.contains("var(")) {
        return String::new();
    }
    // CSS-wide 裁决：全 8 槽同关键字 → 该关键字；任一槽 CSS-wide（混合）→ 空串
    //（css-cascade-5：shorthand getter 无可表达关键字整体形——serialization 页
    // 'initial keyword not surviving an override' 判官形）。
    let wide: Vec<bool> = resolved
        .iter()
        .map(|(_, v)| CSS_WIDE_KEYWORDS.iter().any(|k| v.eq_ignore_ascii_case(k)))
        .collect();
    if wide.iter().all(|w| *w) {
        let first = &resolved[0].1;
        return if resolved.iter().all(|(_, v)| v.eq_ignore_ascii_case(first)) {
            first.to_string()
        } else {
            String::new()
        };
    }
    if wide.iter().any(|w| *w) {
        return String::new();
    }
    // 层化逗号列表拆层（ts_split_layers 括号/引号感知；单值返回单段）。
    let color = resolved[0].1.trim().to_string();
    let image = resolved[1].1.trim().to_string();
    let repeat = resolved[2].1.trim().to_string();
    let size = resolved[4].1.trim().to_string();
    let attachment = resolved[5].1.trim().to_string();
    let origin = resolved[7].1.trim().to_string();
    let clip = resolved[6].1.trim().to_string();
    let image_parts = ts_split_layers(&image);
    let layer_count = image_parts.len().max(1);
    let repeat_parts = pad_layers(ts_split_layers(&repeat), "repeat", layer_count);
    let size_parts = pad_layers(ts_split_layers(&size), "auto", layer_count);
    let attachment_parts = pad_layers(ts_split_layers(&attachment), "scroll", layer_count);
    // position 槽解析：x/y 长手在列 → 合成（单值复式全层；列表形不收，语料单层）；
    // 否则 whole 槽逐层 canon（2 词 v-h 换序 / 1 词补 center——WPT 判官形）。
    let position_parts: Vec<String> = if slots.position_x.is_some() || slots.position_y.is_some() {
        let x = slots.position_x.clone().unwrap_or_else(|| "0%".to_string());
        let y = slots.position_y.clone().unwrap_or_else(|| "0%".to_string());
        vec![canon_position_composite(&x, &y); layer_count]
    } else {
        let whole = pad_layers(ts_split_layers(&resolved[3].1), "0% 0%", layer_count);
        whole.iter().map(|p| canon_position(p)).collect()
    };
    let mut layers_out: Vec<String> = Vec::new();
    for i in 0..layer_count {
        let img = canon_image(image_parts.get(i).map(String::as_str).unwrap_or("none"));
        let pos_str = position_parts.get(i).map(String::as_str).unwrap_or("0% 0%");
        let size_str = size_parts.get(i).map(String::as_str).unwrap_or("auto");
        let mut parts: Vec<String> = Vec::new();
        // 初值分量省略（cssom-1 serialize：shorthand 只串非初值——serialization 页判官形）。
        if img != "none" {
            parts.push(img);
        }
        if pos_str != "0% 0%" || size_str != "auto" {
            // size 非初值强制 position 发射（<bg-size> 只能跟随 <bg-position>）且恒
            // 双值形（csswg-drafts#7802——`/ 10rem` → `/ 10rem auto`）。
            if size_str != "auto" {
                parts.push(format!("{} / {}", pos_str, canon_size(size_str)));
            } else {
                parts.push(pos_str.to_string());
            }
        }
        let rep = repeat_parts.get(i).map(String::as_str).unwrap_or("repeat").trim();
        if !rep.eq_ignore_ascii_case("repeat") {
            parts.push(rep.to_string());
        }
        let att = attachment_parts.get(i).map(String::as_str).unwrap_or("scroll").trim();
        if !att.eq_ignore_ascii_case("scroll") {
            parts.push(att.to_string());
        }
        // origin/clip 槽位（单值存储——首层裁决；per-layer 列表不采，slice 3 记账）：
        // border-area/text 专有形只发 clip（origin 初值 border-box 时）或 `origin clip`
        // 对；plain box 同值非初值发单值、双初值全省、异值发对。
        let ol = origin.trim().to_ascii_lowercase();
        let cl = clip.trim().to_ascii_lowercase();
        let clip_is_area = matches!(cl.as_str(), "border-area" | "text" | "border-area text");
        if clip_is_area {
            if ol == "border-box" {
                parts.push(clip.trim().to_string());
            } else {
                parts.push(format!("{} {}", origin.trim(), clip.trim()));
            }
        } else if ol == cl {
            if ol != "padding-box" {
                parts.push(origin.trim().to_string());
            }
        } else if !(ol == "padding-box" && cl == "border-box") {
            // 双初值（padding-box + border-box）全省略；其余异值对发射。
            parts.push(format!("{} {}", origin.trim(), clip.trim()));
        }
        // color 仅末层（css-backgrounds-3：color 只允许末层声明）。
        if i + 1 == layer_count && !color.eq_ignore_ascii_case("transparent") {
            parts.push(color.clone());
        }
        // 层内全初值 → `none` 占位（保层位——'an all-initial layer between two
        // others' 判官形：单层全初值同理，'padding-box border-box' → 'none'）。
        layers_out.push(if parts.is_empty() {
            "none".to_string()
        } else {
            parts.join(" ")
        });
    }
    let joined = layers_out.join(", ");
    if position_only {
        // position 投影：逗号列表原形（单层单值）。
        return position_parts.join(", ");
    }
    joined
}

/// 读面槽模型（Option=None=未声明→初值兜底在 [`resolve_slots`]）。
#[derive(Default)]
struct BgSlotsRead {
    color: Option<String>,
    image: Option<String>,
    repeat: Option<String>,
    position: Option<String>,
    position_x: Option<String>,
    position_y: Option<String>,
    size: Option<String>,
    attachment: Option<String>,
    clip: Option<String>,
    origin: Option<String>,
}

fn assign_slot(slots: &mut BgSlotsRead, name: &str, value: &str) {
    match name {
        "background-color" => slots.color = Some(value.to_string()),
        "background-image" => slots.image = Some(value.to_string()),
        "background-repeat" => slots.repeat = Some(value.to_string()),
        "background-position" => slots.position = Some(value.to_string()),
        "background-position-x" => slots.position_x = Some(value.to_string()),
        "background-position-y" => slots.position_y = Some(value.to_string()),
        "background-size" => slots.size = Some(value.to_string()),
        "background-attachment" => slots.attachment = Some(value.to_string()),
        "background-clip" => slots.clip = Some(value.to_string()),
        "background-origin" => slots.origin = Some(value.to_string()),
        _ => {}
    }
}

/// 槽解析为 8 长手定序对（初值兜底；css-backgrounds-3 初值表）。
/// 序：color/image/repeat/position/size/attachment/clip/origin。
fn resolve_slots(slots: &BgSlotsRead) -> Vec<(&'static str, String)> {
    let d = |v: &Option<String>, def: &str| v.clone().unwrap_or_else(|| def.to_string());
    vec![
        ("background-color", d(&slots.color, "transparent")),
        ("background-image", d(&slots.image, "none")),
        ("background-repeat", d(&slots.repeat, "repeat")),
        ("background-position", d(&slots.position, "0% 0%")),
        ("background-size", d(&slots.size, "auto")),
        ("background-attachment", d(&slots.attachment, "scroll")),
        ("background-clip", d(&slots.clip, "border-box")),
        ("background-origin", d(&slots.origin, "padding-box")),
    ]
}

/// 层列表补齐到 layer_count（缺层回落默认初值——层计数以 image 列表为准）。
fn pad_layers(parts: Vec<String>, default: &str, layer_count: usize) -> Vec<String> {
    let mut out = parts;
    while out.len() < layer_count {
        out.push(default.to_string());
    }
    out
}

/// position 值 canonical（css-backgrounds-3 `<bg-position>` 串化形）：
/// 1 词补 `center`（v 轴单词补 x 轴——`top`→`center top`）；2 词 v-h 换序
///（`top left`→`left top`）；3-4 词组合形拆 x/y 对（裸 length-percentage
/// 单词沿默认边补锚关键字——csswg 判官形 `right 10px top 0%`）。
fn canon_position(value: &str) -> String {
    let toks: Vec<&str> = value.split_whitespace().collect();
    let is_kw = |t: &str| {
        matches!(
            t.to_ascii_lowercase().as_str(),
            "left" | "right" | "top" | "bottom" | "center"
        )
    };
    let is_lp = |t: &str| !is_kw(t);
    match toks.len() {
        0 => value.to_string(),
        1 => {
            let t = toks[0];
            match t.to_ascii_lowercase().as_str() {
                "top" | "bottom" => format!("center {t}"),
                _ => format!("{t} center"),
            }
        }
        2 => {
            let (a, b) = (toks[0], toks[1]);
            if matches!(a.to_ascii_lowercase().as_str(), "top" | "bottom")
                && matches!(b.to_ascii_lowercase().as_str(), "left" | "center" | "right")
            {
                format!("{b} {a}")
            } else {
                value.to_string()
            }
        }
        3 => {
            let (a, b, c) = (toks[0], toks[1], toks[2]);
            if is_lp(b) {
                if matches!(a.to_ascii_lowercase().as_str(), "top" | "bottom") {
                    // y 对在首（词序 `top 20px left`）——复合输出恒 x 先 y 后，
                    // x 单词沿默认边补锚。
                    format!("{} {a} {b}", anchor_single(c, true))
                } else {
                    // x 对（`left 10px <y>`）——y 单词沿默认边补锚。
                    format!("{a} {b} {}", anchor_single(c, false))
                }
            } else {
                // x 单词 + y 对——x 单词沿默认边补锚。
                format!("{} {b} {c}", anchor_single(a, true))
            }
        }
        4 => {
            // 双对组合（`left 10px top 20px`）——x/y 各 2 词直发。
            format!("{} {} {} {}", toks[0], toks[1], toks[2], toks[3])
        }
        _ => value.to_string(),
    }
}

/// x/y 长手缺位合成（css-backgrounds-4 长手模型）：单侧 offset 对 + 对侧裸
/// `<length-percentage>` 时裸值沿默认边补锚（WPT 判官形 `right 10px top 0%` /
/// `left 0% bottom 20px`）；双侧单词或双侧对直发。
fn canon_position_composite(x: &str, y: &str) -> String {
    let xt: Vec<&str> = x.split_whitespace().collect();
    let yt: Vec<&str> = y.split_whitespace().collect();
    let is_kw = |t: &str| {
        matches!(
            t.to_ascii_lowercase().as_str(),
            "left" | "right" | "top" | "bottom" | "center"
        )
    };
    let xs = if xt.len() == 1 && yt.len() >= 2 && !is_kw(xt[0]) {
        format!("left {x}")
    } else {
        x.trim().to_string()
    };
    let ys = if yt.len() == 1 && xt.len() >= 2 && !is_kw(yt[0]) {
        format!("top {y}")
    } else {
        y.trim().to_string()
    };
    format!("{xs} {ys}")
}

/// 组合形单词轴锚定（x 轴补 `left`、y 轴补 `top`；关键字单词不锚）。
fn anchor_single(t: &str, is_x: bool) -> String {
    let is_kw = matches!(
        t.to_ascii_lowercase().as_str(),
        "left" | "right" | "top" | "bottom" | "center"
    );
    if is_kw {
        t.to_string()
    } else if is_x {
        format!("left {t}")
    } else {
        format!("top {t}")
    }
}

/// image 函数 canonical：裸 `url(...)` 恒双引号包裹（cssom-1 serialize URL——
/// `url(/favicon.ico)` → `url("/favicon.ico")`，内部 `"` 与 `\` 反斜杠转义）；
/// 渐变等其余函数保形。
fn canon_image(img: &str) -> String {
    let t = img.trim();
    if !(t.len() >= 5 && t.as_bytes()[..4].eq_ignore_ascii_case(b"url(") && t.ends_with(')')) {
        return t.to_string();
    }
    let inner = t[4..t.len() - 1].trim();
    // 既有引号形先剥壳反转义（`\"`→`"`、`\\`→`\`），统一重新转义双引号形。
    let raw: String = if inner.len() >= 2
        && ((inner.starts_with('"') && inner.ends_with('"')) || (inner.starts_with('\'') && inner.ends_with('\'')))
    {
        let core = &inner[1..inner.len() - 1];
        let mut out = String::with_capacity(core.len());
        let mut escaped = false;
        for ch in core.chars() {
            if escaped {
                out.push(ch);
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else {
                out.push(ch);
            }
        }
        out
    } else {
        inner.to_string()
    };
    let mut out = String::from("url(\"");
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push_str("\")");
    out
}

/// size 双值形 canonical（csswg-drafts#7802：`<length-percentage>` 单词恒补
/// `auto`——`10rem` → `10rem auto`）；cover/contain/双词保形。
fn canon_size(size: &str) -> String {
    let t = size.trim();
    let low = t.to_ascii_lowercase();
    if t.is_empty() || low == "cover" || low == "contain" {
        return t.to_string();
    }
    if t.split_whitespace().count() == 1 {
        format!("{t} auto")
    } else {
        t.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_expand_empty_returns_remove_list() {
        let json = background_shorthand_expand_json("");
        let pairs: Vec<(String, String)> = serde_json::from_str(&json).unwrap();
        assert_eq!(pairs.len(), 8);
        assert!(pairs.iter().all(|(_, v)| v.is_empty()));
        assert_eq!(pairs[0].0, "background-color");
        assert_eq!(pairs[7].0, "background-origin");
    }

    #[test]
    fn test_expand_csswide_and_var_gate_yields_raw() {
        // 整值 CSS-wide / var() → 空串（shim 回落简写名 raw 存储）。
        assert_eq!(background_shorthand_expand_json("inherit"), "");
        assert_eq!(background_shorthand_expand_json("initial"), "");
        assert_eq!(background_shorthand_expand_json("var(--x)"), "");
    }

    #[test]
    fn test_expand_valid_position_canonical() {
        let json = background_shorthand_expand_json("purple url(\"https://example.com/\") repeat-x top left");
        let pairs: Vec<(String, String)> = serde_json::from_str(&json).unwrap();
        let get = |n: &str| pairs.iter().find(|(p, _)| p == n).unwrap().1.clone();
        assert_eq!(get("background-color"), "purple");
        assert_eq!(get("background-image"), "url(\"https://example.com/\")");
        assert_eq!(get("background-repeat"), "repeat-x");
        // WPT 判官形：'top left' → 'left top'（store-time canon）。
        assert_eq!(get("background-position"), "left top");
        assert_eq!(get("background-attachment"), "scroll");
        assert_eq!(get("background-origin"), "padding-box");
        assert_eq!(get("background-clip"), "border-box");
        assert_eq!(pairs.len(), 8);
    }

    #[test]
    fn test_expand_single_token_positions() {
        let get_pos = |v: &str| {
            let json = background_shorthand_expand_json(v);
            let pairs: Vec<(String, String)> = serde_json::from_str(&json).unwrap();
            pairs
                .iter()
                .find(|(p, _)| p == "background-position")
                .unwrap()
                .1
                .clone()
        };
        assert_eq!(get_pos("repeat center"), "center center");
        assert_eq!(get_pos("12px"), "12px center");
        assert_eq!(get_pos("left 50px"), "left 50px");
        assert_eq!(get_pos("50% 50%"), "50% 50%");
    }

    #[test]
    fn test_expand_area_forms() {
        let get = |v: &str| {
            let json = background_shorthand_expand_json(v);
            let pairs: Vec<(String, String)> = serde_json::from_str(&json).unwrap();
            (
                pairs.iter().find(|(p, _)| p == "background-origin").unwrap().1.clone(),
                pairs.iter().find(|(p, _)| p == "background-clip").unwrap().1.clone(),
            )
        };
        // css-backgrounds-4 判官形（background-valid.html）。
        assert_eq!(
            get("border-area"),
            ("border-box".to_string(), "border-area".to_string())
        );
        assert_eq!(
            get("border-area text"),
            ("border-box".to_string(), "border-area text".to_string())
        );
        assert_eq!(
            get("text border-area"),
            ("border-box".to_string(), "border-area text".to_string())
        );
        assert_eq!(
            get("padding-box border-area"),
            ("padding-box".to_string(), "border-area".to_string())
        );
        assert_eq!(
            get("border-box content-box"),
            ("border-box".to_string(), "content-box".to_string())
        );
    }

    #[test]
    fn test_expand_repeat_pair() {
        let json = background_shorthand_expand_json("space round");
        let pairs: Vec<(String, String)> = serde_json::from_str(&json).unwrap();
        assert_eq!(
            pairs.iter().find(|(p, _)| p == "background-repeat").unwrap().1,
            "space round"
        );
    }

    #[test]
    fn test_reconstruct_initial_omission() {
        // 'padding-box border-box' 双初值 → 层空 → 'none'（serialization 判官形）。
        assert_eq!(
            background_reconstruct_from_style(
                "background-color: transparent; background-image: none; background-repeat: repeat; \
                 background-position: 0% 0%; background-size: auto; background-attachment: scroll; \
                 background-clip: border-box; background-origin: padding-box",
                "background"
            ),
            "none"
        );
        // 单初值分量旁路非初值 → 分量丢弃不弃层（'repeat red' → 'red'）。
        assert_eq!(
            background_reconstruct_from_style(
                "background-color: red; background-image: none; background-repeat: repeat; \
                 background-position: 0% 0%; background-size: auto; background-attachment: scroll; \
                 background-clip: border-box; background-origin: padding-box",
                "background"
            ),
            "red"
        );
    }

    #[test]
    fn test_reconstruct_url_and_attachment() {
        assert_eq!(
            background_reconstruct_from_style(
                "background-image: url(/favicon.ico); background-attachment: scroll",
                "background"
            ),
            "url(\"/favicon.ico\")"
        );
    }

    #[test]
    fn test_reconstruct_size_forces_position_two_value() {
        assert_eq!(
            background_reconstruct_from_style("background-image: none; background-size: 10rem", "background"),
            "0% 0% / 10rem auto"
        );
        assert_eq!(
            background_reconstruct_from_style("background-image: none; background-size: contain", "background"),
            "0% 0% / contain"
        );
    }

    #[test]
    fn test_reconstruct_multi_layer_placeholder() {
        assert_eq!(
            background_reconstruct_from_style(
                "background-image: url(/favicon.ico), none, url(/favicon.ico); background-repeat: repeat, repeat, repeat; \
                 background-position: 0% 0%, 0% 0%, 0% 0%; background-size: auto, auto, auto; \
                 background-attachment: scroll, scroll, scroll",
                "background"
            ),
            "url(\"/favicon.ico\"), none, url(\"/favicon.ico\")"
        );
    }

    #[test]
    fn test_reconstruct_varying_layers() {
        // serialization 'multiple backgrounds with varying values' 判官形。
        assert_eq!(
            background_reconstruct_from_style(
                "background-image: url(/favicon.ico), url(/favicon.ico), url(/favicon.ico); \
                 background-repeat: no-repeat, no-repeat, repeat; \
                 background-position: top left, center, 0% 0%; \
                 background-size: auto, 100% 100%, auto; \
                 background-color: white",
                "background"
            ),
            "url(\"/favicon.ico\") left top no-repeat, url(\"/favicon.ico\") center center / 100% 100% no-repeat, \
             url(\"/favicon.ico\") white"
                .replace('\n', " ")
        );
    }

    #[test]
    fn test_reconstruct_csswide_keyword_forms() {
        // keyword 页 test1：raw 简写声明 css-wide → 关键字回显。
        assert_eq!(
            background_reconstruct_from_style("background: inherit", "background"),
            "inherit"
        );
        // keyword 页 test2：css-wide + 长手覆写混合 → 空串。
        assert_eq!(
            background_reconstruct_from_style("background: inherit; background-color: red", "background"),
            ""
        );
        // var() 简写声明 → 原文回显。
        assert_eq!(
            background_reconstruct_from_style("background: var(--a)", "background"),
            "var(--a)"
        );
    }

    #[test]
    fn test_reconstruct_area_clip_forms() {
        // clip 页判官形：初值 clip 覆写吸收、非初值 `origin clip` 对发射。
        assert_eq!(
            background_reconstruct_from_style("background: red; background-clip: border-box", "background"),
            "red"
        );
        assert_eq!(
            background_reconstruct_from_style("background: red; background-clip: content-box", "background"),
            "padding-box content-box red"
        );
        assert_eq!(
            background_reconstruct_from_style(
                "background: content-box red; background-clip: padding-box",
                "background"
            ),
            "content-box padding-box red"
        );
        assert_eq!(
            background_reconstruct_from_style(
                "background: border-box content-box red; background-clip: padding-box",
                "background"
            ),
            "border-box padding-box red"
        );
    }

    #[test]
    fn test_reconstruct_position_composites() {
        // cssom style-background-position-longhands + serialization 判官形。
        assert_eq!(
            background_reconstruct_from_style("background: none; background-position-x: right 10px", "background"),
            "right 10px top 0%"
        );
        assert_eq!(
            background_reconstruct_from_style("background: none; background-position-y: bottom 20px", "background"),
            "left 0% bottom 20px"
        );
        assert_eq!(
            background_reconstruct_from_style(
                "background-position-x: right 10px; background-position-y: bottom 20px",
                "background-position"
            ),
            "right 10px bottom 20px"
        );
    }

    #[test]
    fn test_reconstruct_empty_raw_and_position_projection() {
        assert_eq!(background_reconstruct_from_style("", "background"), "");
        // 仅 color 长手 → 简写 'red'（Blink 同形）。
        assert_eq!(
            background_reconstruct_from_style("background-color: red", "background"),
            "red"
        );
        // 非家族名 → 空串。
        assert_eq!(
            background_reconstruct_from_style("background-color: red", "background-image"),
            ""
        );
    }

    #[test]
    fn test_canon_image_quoting() {
        assert_eq!(canon_image("url(/favicon.ico)"), "url(\"/favicon.ico\")");
        assert_eq!(
            canon_image("url(\"https://example.com/\")"),
            "url(\"https://example.com/\")"
        );
        assert_eq!(canon_image("url('a b.png')"), "url(\"a b.png\")");
        assert_eq!(canon_image("none"), "none");
        assert_eq!(canon_image("linear-gradient(red, blue)"), "linear-gradient(red, blue)");
    }

    #[test]
    fn test_canon_size_and_position() {
        assert_eq!(canon_size("10rem"), "10rem auto");
        assert_eq!(canon_size("3px 4px"), "3px 4px");
        assert_eq!(canon_size("contain"), "contain");
        assert_eq!(canon_size("0 0"), "0 0");
        assert_eq!(canon_position("top left"), "left top");
        assert_eq!(canon_position("center"), "center center");
        assert_eq!(canon_position("top"), "center top");
        assert_eq!(canon_position("12px"), "12px center");
        assert_eq!(canon_position("left 50px"), "left 50px");
        assert_eq!(canon_position("left 10px center"), "left 10px center");
        assert_eq!(canon_position("left -20px top 60px"), "left -20px top 60px");
    }
}
