//! R3151 CSSStyleDeclaration（`element.style`）原生绑定——拆自 mod.rs（RFC §3.2 子模块化）。
//!
//! 内聚内联样式面：`style` getter（Element 模板注册）+ CSSStyleDeclaration 模板（cssText(+setter) /
//! length / item / getPropertyValue / setProperty / removeProperty + **named-property-handler** 拦
//! camelCase 动态属性 `el.style.color` / `el.style.backgroundColor`）。internal slot[0] = owner element
//! NodeId；**live**——读经 owner 元素当前 `style` 属性 `parse_style`，mutation 经 `set_attribute("style",`
//! `serialize)` 写回（与 polyfill CSSStyleDeclaration 一致）。
//!
//! named-property-handler（V8 `ObjectTemplate::set_named_property_handler`）：getter/setter/deleter
//! 拦**任意**属性名——camelCase→kebab 转 CSS 属性名（`backgroundColor`→`background-color`），读/写/删
//! owner `style` 属性。cssText/length/item/getPropertyValue/setProperty/removeProperty 等**保留名**返
//! `Intercepted::kNo`（fallthrough 到模板上注册的方法/accessor），避免被动态属性拦截器吞掉。
//!
//! 身份缓存 STYLE_OBJECTS（同元素返同对象，spec identity——polyfill 旧每调新建，native 修正为 spec 合规）；
//! R3134/R3145 同 pattern weak 化（JS 丢引用即 GC）。
//!
//! 可见性：`native_style_getter` / [`build_and_cache_template`] 为 `pub(super)`（mod.rs 的 Element 模板
//! 注册 + install_dom_bindings 调）；余私有。读 `super::read_node_id` / `super::string_arg` /
//! `super::local_value_to_string` + `super::gc::{...}`。

use v8;

use zero_dom::NodeId;

use super::gc::{
    cache_style, cached_style, decode_node_id, encode_node_id, set_style_template, style_template_local, with_dom,
    with_dom_mut,
};
use super::{local_value_to_string, read_node_id, string_arg};

/// named handler 对这些名返 `kNo`（fallthrough）：① CSSStyleDeclaration 模板方法/accessor
///（cssText/length/item/getPropertyValue/setProperty/removeProperty——避免被动态拦截器吞）；② Object/
/// Promise 协议名（constructor/toString/valueOf/then 等——让原型提供真值，避免 `el.style.constructor` 返
/// 空串破坏对象互操作）。其余任意 string 名按 CSS 属性处理（camelCase→kebab，返值或空串）。
const RESERVED: &[&str] = &[
    "cssText",
    "length",
    "item",
    "getPropertyValue",
    "getPropertyPriority",
    "setProperty",
    "removeProperty",
    // Object / Promise 协议名（fallthrough 到原型，保互操作正确）。
    "constructor",
    "toString",
    "toLocaleString",
    "valueOf",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "__proto__",
    "then",
];

/// 从 CSSStyleDeclaration 对象 internal slot[0] 读 owner element NodeId。slot[0]=owner ffi（External 值）。
/// 非 CSD 对象 / stale → `None`。
fn csd_owner(scope: &mut v8::PinScope, obj: &v8::Local<v8::Object>) -> Option<NodeId> {
    let ffi = obj.get_internal_field(scope, 0)?.cast::<v8::External>().value() as usize as u64;
    Some(decode_node_id(ffi))
}

// ── style 属性 parse / serialize（CSSOM § 声明序列化简化）──────────────

/// 一条 CSS 声明（属性名 kebab / 值 / `!important` 标志）。R3171：priority 经 parse→serialize 全程
/// 跟踪——`!important` 从值剥离（CSSOM `getPropertyValue` 返不含 priority 的值，`getPropertyPriority`
/// 单独返 "important"/""），serialize 重新附加。
pub(crate) struct StyleDecl {
    pub(crate) prop: String,
    pub(crate) value: String,
    important: bool,
}

/// 从值串剥离 `!important` priority（`red !important`→(`red`, true)）。`!` 后跟 `important`
///（大小写不敏感，去空白）才视为 priority；否则保留原值（如 content `"a!b"` 不误剥）。
fn split_priority(v: &str) -> (String, bool) {
    if let Some(idx) = v.find('!') {
        let after = v[idx + 1..].trim().to_ascii_lowercase();
        if after == "important" {
            return (v[..idx].trim().to_string(), true);
        }
    }
    (v.trim().to_string(), false)
}

/// 解析 `style` 属性串为有序 `StyleDecl` 列表（去重，**首次位置 + 末次值胜**）。格式 `prop: value; prop2: val2`。
/// 空段 / 无冒号段 / **空值段跳过**；重复 prop **原位更新**值+important（保首次出现位置、末次值胜）。
/// prop/value trim，`!important` 剥离入 `important`。
fn parse_style(s: &str) -> Vec<StyleDecl> {
    let mut out: Vec<StyleDecl> = Vec::new();
    for seg in s.split(';') {
        let Some((k, v)) = seg.split_once(':') else { continue };
        let prop = k.trim().to_ascii_lowercase();
        if prop.is_empty() {
            continue;
        }
        let (value, important) = split_priority(v);
        // R3212：空值声明丢弃（spec「parse a list of declarations」：无值声明 invalid 不入 declarations）。
        // `width:` / `width:  ` 无效——与 R3211 空值 setter 移除对称（set 与 parse 两路均丢空值，行为一致）。
        // 旧保留致 cssText 序列化 dangling `width: ` + length/item 计空值声明（spec 应不计）。
        if value.is_empty() {
            continue;
        }
        // R3213：重复 prop **原位更新**（spec「set a CSS declaration」in-place replace——保首次出现位置、
        // 末次值胜）。旧「去重保首」丢末次值，致 getPropertyValue/cssText 对 duplicate 返首值（spec 应末值）。
        // 实测 `color:red;margin:5px;color:blue` 旧 cssText=`color: red; margin: 5px`（红），spec=`color: blue;
        // margin: 5px`（蓝）。
        if let Some(existing) = out.iter_mut().find(|d| d.prop == prop) {
            existing.value = value;
            existing.important = important;
        } else {
            out.push(StyleDecl { prop, value, important });
        }
    }
    out
}

/// 序列化 `StyleDecl` 列表为 `style` 属性串（`prop: value; prop2: val2`，important 附 ` !important`）。
fn serialize_style(props: &[StyleDecl]) -> String {
    props
        .iter()
        .map(|d| {
            if d.important {
                format!("{}: {} !important", d.prop, d.value)
            } else {
                format!("{}: {}", d.prop, d.value)
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// 读 owner 元素当前 style 声明（live——经 `style` 属性 `parse_style`）。
fn current_props(doc: &zero_dom::Document, id: NodeId) -> Vec<StyleDecl> {
    doc.get_attribute(id, "style")
        .map(|s| parse_style(&s))
        .unwrap_or_default()
}

/// 写回 owner 元素 `style` 属性（空列表 → 移除属性，spec：无声明时 style 属性为空串；dom set_attribute 写空串）。
fn write_props(doc: &mut zero_dom::Document, id: NodeId, props: &[StyleDecl]) {
    let joined = serialize_style(props);
    doc.set_attribute(id, "style", &joined);
}

// ── camelCase ↔ kebab-case 转换（CSSOM 属性名映射简化）────────────────

/// camelCase → kebab-case CSS 属性名（`backgroundColor`→`background-color`）。标准转换：大写前插 '-' + 转小写。
/// 特例 `cssFloat`/`styleFloat` → `float`（spec `float` 暴露为 cssFloat）。
/// **已知限制**：厂商前缀（`webkitTransform` 浏览器→`-webkit-transform`，本实现→`webkit-transform`）不特殊处理
///（headless 现代代码极少用厂商前缀，documented）。
fn camel_to_kebab(name: &str) -> String {
    if name == "cssFloat" || name == "styleFloat" {
        return "float".into();
    }
    let mut out = String::with_capacity(name.len() + 2);
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

// ── css-gaps 刀 B：gap-rule 简写族 inline 通道（css-gaps-1 §rule-shorthand-properties）──
// 写面：简写展开落 longhand（style-system `expand_shorthands` 单源，简写名本身
// 不落盘——Chromium cssText 同形态）；读面：无本名声明时从名单 longhand 重组
// specified 串（段结构对齐 + 初始分量省略）。gCS computed 重组在 js_dom_bridge
// computed_style.rs（used px/rgb 解析域），本块为 specified 原文域。

/// 简写 → 覆盖的 longhand 名单（`rule` 双维度全 6）。shim inline 通道
///（[`gap_rule_shorthand_expand_json`]）同源复用。
fn gap_rule_shorthand_longhands(prop: &str) -> Option<&'static [&'static str]> {
    match prop {
        // kc5r87：overflow 家族写面展开名单（css-overflow-3 §propdef-overflow——
        // 简写写展开落双槽＝声明组 longhand 化，无简写声明残留；后续 longhand 写
        // 自然覆盖——Chrome 声明块语义。读面折叠重组走 overflow_family_value 专臂
        //（分派链早退，不经下方 gap_rule_reconstruct 通用双槽全等门）。
        "overflow" => Some(&["overflow-x", "overflow-y"]),
        "column-rule" => Some(&["column-rule-width", "column-rule-style", "column-rule-color"]),
        "row-rule" => Some(&["row-rule-width", "row-rule-style", "row-rule-color"]),
        "rule-width" => Some(&["column-rule-width", "row-rule-width"]),
        "rule-style" => Some(&["column-rule-style", "row-rule-style"]),
        "rule-color" => Some(&["column-rule-color", "row-rule-color"]),
        "rule" => Some(&[
            "column-rule-width",
            "column-rule-style",
            "column-rule-color",
            "row-rule-width",
            "row-rule-style",
            "row-rule-color",
        ]),
        // rule-inset 族（css-gaps-1 §inset，15 简写）：槽位投影展开目标表
        //（style-system expand_rule_inset 同映射，写面名单/读面重组共用）。
        // https://drafts.csswg.org/css-gaps-1/#inset
        "rule-inset" => Some(&[
            "column-rule-inset-cap-start",
            "column-rule-inset-cap-end",
            "column-rule-inset-junction-start",
            "column-rule-inset-junction-end",
            "row-rule-inset-cap-start",
            "row-rule-inset-cap-end",
            "row-rule-inset-junction-start",
            "row-rule-inset-junction-end",
        ]),
        "column-rule-inset" => Some(&[
            "column-rule-inset-cap-start",
            "column-rule-inset-cap-end",
            "column-rule-inset-junction-start",
            "column-rule-inset-junction-end",
        ]),
        "row-rule-inset" => Some(&[
            "row-rule-inset-cap-start",
            "row-rule-inset-cap-end",
            "row-rule-inset-junction-start",
            "row-rule-inset-junction-end",
        ]),
        "rule-inset-cap" => Some(&[
            "column-rule-inset-cap-start",
            "column-rule-inset-cap-end",
            "row-rule-inset-cap-start",
            "row-rule-inset-cap-end",
        ]),
        "column-rule-inset-cap" => Some(&["column-rule-inset-cap-start", "column-rule-inset-cap-end"]),
        "row-rule-inset-cap" => Some(&["row-rule-inset-cap-start", "row-rule-inset-cap-end"]),
        "rule-inset-junction" => Some(&[
            "column-rule-inset-junction-start",
            "column-rule-inset-junction-end",
            "row-rule-inset-junction-start",
            "row-rule-inset-junction-end",
        ]),
        "column-rule-inset-junction" => Some(&["column-rule-inset-junction-start", "column-rule-inset-junction-end"]),
        "row-rule-inset-junction" => Some(&["row-rule-inset-junction-start", "row-rule-inset-junction-end"]),
        "rule-inset-start" => Some(&[
            "column-rule-inset-cap-start",
            "column-rule-inset-junction-start",
            "row-rule-inset-cap-start",
            "row-rule-inset-junction-start",
        ]),
        "column-rule-inset-start" => Some(&["column-rule-inset-cap-start", "column-rule-inset-junction-start"]),
        "row-rule-inset-start" => Some(&["row-rule-inset-cap-start", "row-rule-inset-junction-start"]),
        "rule-inset-end" => Some(&[
            "column-rule-inset-cap-end",
            "column-rule-inset-junction-end",
            "row-rule-inset-cap-end",
            "row-rule-inset-junction-end",
        ]),
        "column-rule-inset-end" => Some(&["column-rule-inset-cap-end", "column-rule-inset-junction-end"]),
        "row-rule-inset-end" => Some(&["row-rule-inset-cap-end", "row-rule-inset-junction-end"]),
        _ => None,
    }
}

/// 简写展开为 inline longhand 声明（非法值 → None——调用方声明忽略；非简写名
/// → None 透传）。shim inline 通道（[`gap_rule_shorthand_expand_json`]）同源复用。
fn gap_rule_expand_decls(prop: &str, val: &str, important: bool) -> Option<Vec<StyleDecl>> {
    gap_rule_shorthand_longhands(prop)?;
    let expanded = zero_style_system::expand_shorthands(&[(prop.to_string(), val.to_string(), important, (0, 0, 0))]);
    if expanded.is_empty() {
        return None;
    }
    Some(
        expanded
            .into_iter()
            .map(|(p, v, imp, _)| StyleDecl {
                prop: p,
                value: v,
                important: imp,
            })
            .collect(),
    )
}

/// rule-inset 族简写名判定（读面重组分流用）。
fn is_rule_inset_shorthand(prop: &str) -> bool {
    matches!(
        prop,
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
            | "row-rule-inset-end"
    )
}

/// 简写读重组：从名单 longhand 声明重组 specified 串。缺任一 longhand / 三维
/// 段结构失配 → None（调用方落空串——Chrome shorthand serialization 同口径）。
/// shim inline 通道（[`gap_rule_shorthand_reconstruct_from_style`]）同源复用。
fn gap_rule_reconstruct(props: &[StyleDecl], prop: &str) -> Option<String> {
    let get = |name: &str| -> Option<String> { props.iter().find(|d| d.prop == name).map(|d| d.value.clone()) };
    let longhands = gap_rule_shorthand_longhands(prop)?;
    // rule-inset 族重组（css-gaps-1 §inset canonical 形，语料 valid 页钉）：
    // 四槽全等 → 单值；否则恒 `cap-start cap-end / junction-start junction-end`
    //（侧内等值不折叠——`10px / 20px` → `10px 10px / 20px 20px`）。槽对简写
    //（cap/junction/start/end）：轴内对等值塌缩后双轴全等 → 该值，否则 None
    //（与 quad 侧内不折叠不同源——轴间失配无可重组形，落空串 Chrome 同口径）。
    // https://drafts.csswg.org/css-gaps-1/#inset
    if is_rule_inset_shorthand(prop) {
        let vals: Vec<String> = longhands.iter().map(|n| get(n)).collect::<Option<Vec<_>>>()?;
        // 四槽重组（全值形）：全等塌缩单值，否则恒全形（侧内等值不折叠）。
        let quad = |cs: &str, ce: &str, js: &str, je: &str| -> String {
            if cs == ce && ce == js && js == je {
                cs.to_string()
            } else {
                format!("{cs} {ce} / {js} {je}")
            }
        };
        return match vals.len() {
            4 => {
                if prop.starts_with("rule-inset-") {
                    // 轴对简写：cap/junction/start/end 双轴——轴内对 (0,1) 与 (2,3)。
                    let pair = |a: &str, b: &str| -> String { if a == b { a.to_string() } else { format!("{a} {b}") } };
                    let c = pair(&vals[0], &vals[1]);
                    let r = pair(&vals[2], &vals[3]);
                    if c == r { Some(c) } else { None }
                } else {
                    // 全值简写：四槽 canonical（全等塌缩 / 恒全形）。
                    Some(quad(&vals[0], &vals[1], &vals[2], &vals[3]))
                }
            }
            8 => {
                // 全值简写 rule-inset（8 longhand 双轴四槽，名单序列四槽+行四槽）：
                // 双轴各四槽重组后全等 → 该值，否则 None（gCS rule-inset 臂跨轴
                // 等值模型同口径，bidirectional-shorthands 页 oracle）。
                let c = quad(&vals[0], &vals[1], &vals[2], &vals[3]);
                let r = quad(&vals[4], &vals[5], &vals[6], &vals[7]);
                if c == r { Some(c) } else { None }
            }
            2 => {
                let (a, b) = (&vals[0], &vals[1]);
                Some(if a == b { a.clone() } else { format!("{a} {b}") })
            }
            _ => None,
        };
    }
    // 维度简写（rule-width/rule-style/rule-color）：双列全等 → 该值。
    if longhands.len() == 2 {
        let (a, b) = (get(longhands[0])?, get(longhands[1])?);
        return if a == b { Some(a) } else { None };
    }
    // 三元组（column-rule/row-rule）或 `rule`（双三元组全等）。
    let triple = |base: &str| -> Option<String> {
        let (w, s, c) = (
            get(&format!("{base}-width"))?,
            get(&format!("{base}-style"))?,
            get(&format!("{base}-color"))?,
        );
        gap_rule_triple_reconstruct(&w, &s, &c)
    };
    if prop == "rule" {
        let r = triple("row-rule")?;
        let c = triple("column-rule")?;
        return if r == c { Some(r) } else { None };
    }
    triple(prop)
}

/// shim inline 通道展开（cssom-1 简写语义，T50/M face 双通道单源——grid
/// `__zw_grid_normalize_decl` 同型）：gap-rule/inset 简写名 → 名单 longhand
/// canonical `(名, 值)` 列表 JSON（裸零折 `0px`、单侧复制、`/` 全形；css-wide
/// 关键字逐 longhand 透传）。空值 → `(名, "")` 列表（shim 侧逐名 remove 语义
/// ——R3211 简写空值 = 名单 longhand 一并清）。非家族简写名 / 展开失败 →
/// 空串（shim 判空回落通用写路径零漂移——position-try split 臂同约定）。
/// 刀 GRID-PLACE-EXPAND 读面：placement 简写 specified 串重组（native
/// getPropertyValue 臂——简写名无本名声明时从名单 longhand 重组，gap_rule_reconstruct
/// 对偶面；canonical 最小化单源 grid_cssom）。任一长手缺席/非法返 None（调用方
/// 回落空值语义）。
fn grid_placement_reconstruct(props: &[StyleDecl], prop: &str) -> Option<String> {
    let longhands = super::grid_cssom::placement_longhands(prop)?;
    let vals: Vec<Option<&str>> = longhands
        .iter()
        .map(|lh| props.iter().find(|d| d.prop == *lh).map(|d| d.value.as_str()))
        .collect();
    super::grid_cssom::reconstruct_placement_shorthand(prop, &vals)
}

/// shim 读通道（`__zw_style_shorthand_reconstruct` grid 臂）：style attribute
/// 原文域重组（[`grid_placement_reconstruct`] 对偶——声明串切分，同名末次出现
/// 覆盖，空值段 = 移除语义置缺席）。非家族名 / 任一长手缺席 / 非法返空串（shim
/// 判空回落空值语义，font/gap 臂同约定）。
pub(crate) fn grid_placement_reconstruct_from_style(raw: &str, prop: &str) -> String {
    let Some(longhands) = super::grid_cssom::placement_longhands(prop) else {
        return String::new();
    };
    let mut vals: Vec<Option<&str>> = vec![None; longhands.len()];
    for seg in raw.split(';') {
        let Some(colon) = seg.find(':') else {
            continue;
        };
        let name = seg[..colon].trim();
        let val = seg[colon + 1..].trim();
        if let Some(idx) = longhands.iter().position(|lh| lh.eq_ignore_ascii_case(name)) {
            vals[idx] = if val.is_empty() { None } else { Some(val) };
        }
    }
    super::grid_cssom::reconstruct_placement_shorthand(prop, &vals).unwrap_or_default()
}

/// 刀 GRID-TEMPLATE-EXPAND 读面：grid/grid-template 简写 specified 串重组
///（native getPropertyValue/named getter 臂——placement 臂对偶面，简写名无
/// 本名声明时从名单长手重组）。任一长手缺席/非法返 None（调用方回落空值
/// 语义——serialization 页 `grid-template:*` 单设后 `style.grid` 空串钉）。
fn grid_template_reconstruct(props: &[StyleDecl], prop: &str) -> Option<String> {
    let longhands = super::grid_cssom::grid_template_longhands(prop)?;
    let vals: Vec<Option<&str>> = longhands
        .iter()
        .map(|lh| props.iter().find(|d| d.prop == *lh).map(|d| d.value.as_str()))
        .collect();
    super::grid_cssom::reconstruct_grid_template_shorthand(prop, &vals)
}

/// shim 读通道（`__zw_style_shorthand_reconstruct` grid 臂）：style attribute
/// 原文域重组（[`grid_template_reconstruct`] 对偶——声明串切分，同名末次
/// 出现覆盖，空值段 = 移除语义置缺席）。非家族名 / 任一长手缺席 / 非法返
/// 空串（shim 判空回落空值语义，placement 臂同约定）。
pub(crate) fn grid_template_reconstruct_from_style(raw: &str, prop: &str) -> String {
    let Some(longhands) = super::grid_cssom::grid_template_longhands(prop) else {
        return String::new();
    };
    let mut vals: Vec<Option<&str>> = vec![None; longhands.len()];
    for seg in raw.split(';') {
        let Some(colon) = seg.find(':') else {
            continue;
        };
        let name = seg[..colon].trim();
        let val = seg[colon + 1..].trim();
        if let Some(idx) = longhands.iter().position(|lh| lh.eq_ignore_ascii_case(name)) {
            vals[idx] = if val.is_empty() { None } else { Some(val) };
        }
    }
    super::grid_cssom::reconstruct_grid_template_shorthand(prop, &vals).unwrap_or_default()
}

/// 刀 GRID-LANES-REGISTER 读面：grid-lanes 简写 specified 串重组
///（native getPropertyValue/named getter 臂——grid-template 臂对偶面）。
/// 四长手全缺 / 任一 css-wide / 不可重组返 None（调用方回落空值语义）。
fn grid_lanes_reconstruct(props: &[StyleDecl], prop: &str) -> Option<String> {
    if prop != "grid-lanes" {
        return None;
    }
    let mut areas = None;
    let mut rows = None;
    let mut columns = None;
    let mut direction = None;
    for d in props {
        match d.prop.as_str() {
            "grid-template-areas" => areas = Some(d.value.as_str()),
            "grid-template-rows" => rows = Some(d.value.as_str()),
            "grid-template-columns" => columns = Some(d.value.as_str()),
            "grid-lanes-direction" => direction = Some(d.value.as_str()),
            _ => {}
        }
    }
    super::grid_lanes_cssom::reconstruct_grid_lanes_shorthand(areas, rows, columns, direction)
}

/// shim 读通道（`__zw_style_shorthand_reconstruct` grid-lanes 臂）：style
/// attribute 原文域重组（attr 域切分/末次覆盖/空值段缺席语义在
/// [`super::grid_lanes_cssom::grid_lanes_reconstruct_from_style`] 内聚）。
pub(crate) fn grid_lanes_reconstruct_from_style(raw: &str, prop: &str) -> String {
    super::grid_lanes_cssom::grid_lanes_reconstruct_from_style(raw, prop)
}

/// 刀 CSZ-SER：css-sizing-4 size 简写家族三成员 → 维度 longhand 对
///（§5.1-5.2 tentative——`size` 控 width/height、`min-size` 控 min-width/
/// min-height、`max-size` 控 max-width/max-height）。
/// https://drafts.csswg.org/css-sizing-4/#sizing-shorthand-properties
fn size_shorthand_longhands(prop: &str) -> Option<(&'static str, &'static str)> {
    match prop.to_ascii_lowercase().as_str() {
        "size" => Some(("width", "height")),
        "min-size" => Some(("min-width", "min-height")),
        "max-size" => Some(("max-width", "max-height")),
        _ => None,
    }
}

/// size 家族单分量文法（css-sizing-4 §5.2：`<length-percentage [0,∞]> | auto`，
/// min/max 槽 min-content/max-content/fit-content() 同 width 文法）。宽度语法
/// 单源 [`zero_css_parser::values::parse_length`]（auto/min-content/max-content/
/// fit-content()/calc() 全在其域），唯 border-width 关键字 thin/medium/thick
/// 非维度语法显式拒；`none` 仅 max-size 槽合法（max-width 文法初始值，
/// css-sizing-3 §4.3——min-size/size width 文法不含）。
fn size_shorthand_component_ok(prop: &str, tok: &str) -> bool {
    let t = tok.trim();
    if t.eq_ignore_ascii_case("none") {
        return prop.eq_ignore_ascii_case("max-size");
    }
    if t.eq_ignore_ascii_case("thin") || t.eq_ignore_ascii_case("medium") || t.eq_ignore_ascii_case("thick") {
        return false;
    }
    zero_css_parser::values::parse_length(t).is_some()
}

/// 刀 CSZ-SER 写面（shim cssText 写臂经 `__zw_style_shorthand_expand` 单源）：
/// `size` 家族展开落维度 longhand（单值复制双槽、双值按序）；`var()` /
/// CSS-wide keyword 让位返空串（简写名 canonical 存储，grid gate 同约）；
/// 非法值返空串回落通用写路径（原文存储同既有语义）；空值返 remove 名单
///（双 longhand 逐名清）。
fn size_shorthand_expand_json(prop: &str, value: &str) -> String {
    let Some((w, h)) = size_shorthand_longhands(prop) else {
        return String::new();
    };
    if value.is_empty() {
        return serde_json::to_string(&[(w, ""), (h, "")]).unwrap_or_default();
    }
    let is_css_wide = ["inherit", "initial", "unset", "revert", "revert-layer"]
        .iter()
        .any(|k| value.eq_ignore_ascii_case(k));
    if value.contains("var(") || is_css_wide {
        return String::new();
    }
    let toks: Vec<&str> = value.split_whitespace().collect();
    let (wv, hv) = match toks.len() {
        1 if size_shorthand_component_ok(prop, toks[0]) => (toks[0], toks[0]),
        2 if size_shorthand_component_ok(prop, toks[0]) && size_shorthand_component_ok(prop, toks[1]) => {
            (toks[0], toks[1])
        }
        _ => return String::new(),
    };
    // 零值长度 canonical 化（`0` → `0px`，CSSOM 长度 canonical 单位——grid 站
    // canonical_zero_length_token 共用，语料锚 min-size-valid '0'→'0px'）。
    let wv = super::grid_cssom::canonical_zero_length_token(wv);
    let hv = super::grid_cssom::canonical_zero_length_token(hv);
    serde_json::to_string(&[(w, wv), (h, hv)]).unwrap_or_default()
}

/// 刀 CSZ-SER supports 面（`CSS.supports` / `decl_supported` shim 通道 host
/// 裁决单源）：值文法可展开 ⇔ 支持。空值与 CSS-wide / `var()` 由展开器返空
/// 判不支持——supports 裁决值文法（声明存在性语义），`var()` 替换引用由
/// decl_supported 臂先行截真（grid-lanes 臂同口径），css-wide 关键字值由
/// decl_supported 置顶关键字臂先截（注册表外回落 false）。
/// https://drafts.csswg.org/css-sizing-4/#size-shorthand
pub(crate) fn size_shorthand_supported(prop: &str, val: &str) -> bool {
    if val.trim().is_empty() {
        return false;
    }
    !size_shorthand_expand_json(prop, val).is_empty()
}

/// 刀 CSZ-SER 读面（shim `__zw_style_reconstruct` size 臂单源）：style 声明串
///（attribute 原文域）重组 `size`/`min-size`/`max-size` specified 串——双
/// longhand 全在且无 CSS-wide / `!important`（简写不可串化带 priority 态）→
/// `<w> <h>` 双值形；缺任一 / 带 priority → 空串（shim 判空回落空值语义）。
/// 同名末次覆盖、空值段 = 移除语义置缺席（grid_template_reconstruct_from_style
/// 切分模型对偶）。
pub(crate) fn size_shorthand_reconstruct_from_style(raw: &str, prop: &str) -> String {
    let Some((w, h)) = size_shorthand_longhands(prop) else {
        return String::new();
    };
    let mut wv: Option<&str> = None;
    let mut hv: Option<&str> = None;
    for seg in raw.split(';') {
        let Some(colon) = seg.find(':') else {
            continue;
        };
        let name = seg[..colon].trim();
        let val = seg[colon + 1..].trim();
        if val.is_empty() || val.contains('!') {
            continue;
        }
        if name.eq_ignore_ascii_case(w) {
            wv = Some(val);
        } else if name.eq_ignore_ascii_case(h) {
            hv = Some(val);
        }
    }
    match (wv, hv) {
        // 双槽恒等折叠单值形（css-sizing-4 §5.2 serialization 页钉："Identical
        // dimensions serialize as a single value"——'100px 100px'→'100px'、
        // 'auto auto'→'auto'；size-valid 页 auto 形 P2F 根因即缺此折叠）。
        (Some(a), Some(b)) if a.eq_ignore_ascii_case(b) => a.to_string(),
        (Some(a), Some(b)) => format!("{a} {b}"),
        _ => String::new(),
    }
}

#[cfg(test)]
mod size_shorthand_tests {
    use super::*;

    /// size-shorthand-serialization.tentative.html 钉形：单值复制双槽、双值
    /// 按序落位（css-sizing-4 §5.2 tentative）。
    #[test]
    fn test_size_expand_shapes() {
        assert_eq!(
            size_shorthand_expand_json("size", "100px"),
            r#"[["width","100px"],["height","100px"]]"#
        );
        assert_eq!(
            size_shorthand_expand_json("size", "100px 200px"),
            r#"[["width","100px"],["height","200px"]]"#
        );
        assert_eq!(
            size_shorthand_expand_json("min-size", "10em"),
            r#"[["min-width","10em"],["min-height","10em"]]"#
        );
        // 零值长度 canonical 化（min-size-valid 页 '0'→'0px' 语料锚）。
        assert_eq!(
            size_shorthand_expand_json("min-size", "0"),
            r#"[["min-width","0px"],["min-height","0px"]]"#
        );
        assert_eq!(
            size_shorthand_expand_json("max-size", "auto 5%"),
            r#"[["max-width","auto"],["max-height","5%"]]"#
        );
        // `none` 仅 max-size 槽合法（max-width 文法初始值，css-sizing-3）。
        assert_eq!(
            size_shorthand_expand_json("max-size", "none"),
            r#"[["max-width","none"],["max-height","none"]]"#
        );
        assert_eq!(size_shorthand_expand_json("size", "none"), "");
        assert_eq!(size_shorthand_expand_json("min-size", "none"), "");
    }

    /// var() / CSS-wide 让位（简写名 canonical 存储）；非法分量回落原文存储；
    /// border-width 关键字非维度语法显式拒；空值 = remove 名单。
    #[test]
    fn test_size_expand_gates() {
        assert_eq!(size_shorthand_expand_json("size", "var(--x)"), "");
        assert_eq!(size_shorthand_expand_json("size", "inherit"), "");
        assert_eq!(size_shorthand_expand_json("size", "landscape"), "");
        assert_eq!(size_shorthand_expand_json("size", "medium"), "");
        assert_eq!(size_shorthand_expand_json("size", "10px medium"), "");
        assert_eq!(size_shorthand_expand_json("size", "thin 10px"), "");
        assert_eq!(
            size_shorthand_expand_json("size", ""),
            r#"[["width",""],["height",""]]"#
        );
    }

    /// 重组：双 longhand 全在 → `<w> <h>`；缺任一 / 带 priority → 空；
    /// 同名末次覆盖；大小写无关匹配。
    #[test]
    fn test_size_reconstruct_from_style() {
        assert_eq!(
            size_shorthand_reconstruct_from_style("width: 100px; height: 200px", "size"),
            "100px 200px"
        );
        assert_eq!(
            size_shorthand_reconstruct_from_style("width: 10px; color: red; height: 20px", "size"),
            "10px 20px"
        );
        assert_eq!(
            size_shorthand_reconstruct_from_style("width: 1px; width: 2px; height: 3px", "size"),
            "2px 3px"
        );
        assert_eq!(size_shorthand_reconstruct_from_style("width: 100px", "size"), "");
        assert_eq!(
            size_shorthand_reconstruct_from_style("width: 100px !important; height: 1px", "size"),
            ""
        );
        assert_eq!(
            size_shorthand_reconstruct_from_style("WIDTH: 7px; Height: 8px", "size"),
            "7px 8px"
        );
        assert_eq!(
            size_shorthand_reconstruct_from_style("min-width: 1px; min-height: 2px", "min-size"),
            "1px 2px"
        );
        // 双槽恒等折叠单值形（size-valid 页 'auto' P2F 钉 + serialization 页
        // "Identical dimensions serialize as a single value" 注释钉）。
        assert_eq!(
            size_shorthand_reconstruct_from_style("width: auto; height: auto", "size"),
            "auto"
        );
        assert_eq!(
            size_shorthand_reconstruct_from_style("width: 100px; height: 100px", "size"),
            "100px"
        );
    }

    /// supports 面：合法文法 ⇔ 真（空值恒假——expand 空值返 remove 名单非空，
    /// 须守卫）；非法文法（landscape/medium/三 token）假；remove 名单形不冒真。
    #[test]
    fn test_size_shorthand_supported() {
        // 三 shorthand parsing 页 test_shorthand_value `CSS.supports` 前置门
        // 实测值形（100px/auto/min-content max-content/none）。
        assert!(size_shorthand_supported("size", "100px"));
        assert!(size_shorthand_supported("size", "100px 200px"));
        assert!(size_shorthand_supported("size", "auto"));
        assert!(size_shorthand_supported("min-size", "min-content max-content"));
        assert!(size_shorthand_supported("max-size", "none"));
        assert!(size_shorthand_supported("min-size", "0"));
        // 非法文法假；landscape/medium 是 expand 显式拒形。
        assert!(!size_shorthand_supported("size", "landscape"));
        assert!(!size_shorthand_supported("size", "medium"));
        assert!(!size_shorthand_supported("size", "10px medium"));
        // 空值守卫（expand('') 返 remove 名单 JSON 非空——不守卫会误真）。
        assert!(!size_shorthand_supported("size", ""));
        assert!(!size_shorthand_supported("size", "   "));
        // 未知简写名假（longhands 查表 miss）。
        assert!(!size_shorthand_supported("grid", "100px"));
    }
}

/// priority 由 shim 按 `!important` 后缀逐名回拼，本函数恒返非 important 形。
/// driving: css-gaps 语料 rule-inset-shorthand / gap-decorations-rule-shorthand
/// inline roundtrip 页（wptfyi-css 刀 D inline 站）。
/// https://drafts.csswg.org/cssom-1/#serialize-a-css-declaration
pub(crate) fn gap_rule_shorthand_expand_json(prop: &str, value: &str) -> String {
    let value = value.trim();
    // 刀 k38400：background 简写共用本站（shim 写面 miss 兜底链任意名直达，
    // 本站内分派——transition/mask 臂同型）。8 长手展开落库 + position
    // store-time canonical；var()/CSS-wide gate 让位返空串（简写名 raw 存储，
    // keyword 页原文回显判官形）。展开/裁决单源见
    // [`super::background_cssom::background_shorthand_expand_json`]。
    // https://drafts.csswg.org/css-backgrounds-3/#background
    if prop.eq_ignore_ascii_case("background") {
        return super::background_cssom::background_shorthand_expand_json(value);
    }
    // 刀 k38420：box-shadow 单属性写面门（css-backgrounds-3 §box-shadow——
    // background 臂同型分派；无长手族，自身占声明位——Chromium 槽模型）。
    // 严格文法＋canonical 串化单源 css-parser box_shadow_decl（% 全拒/长度
    // 单连跑 {2,4}/负 blur 裸值拒 calc 豁免/色首 inset 尾/裸 0 → 0px）。非法
    // 值返 `box-shadow:""` 清键（flex-flow 臂同型——invalid setter 语义，
    // test_invalid_value getPropertyValue=="" 判官通道）；var()/CSS-wide 让位
    // 返空串（简写名 raw 存储，级联 resolve 臂解析）。此前无臂 → shim 兜底
    // 返空串 → 原文透传落 'box-shadow' 键（box-shadow-invalid 61F＋
    // box-shadow-valid 29F 根因）。
    // https://drafts.csswg.org/css-backgrounds-3/#box-shadow
    if prop.eq_ignore_ascii_case("box-shadow") {
        return super::box_shadow_cssom::box_shadow_shorthand_expand_json(value);
    }
    // 刀 k38412：border 家族共用本站（css-backgrounds-3 §border-shorthands——
    // transition/mask 臂同型；家族判定/展开/自清兜底见分派函数域块，展开/
    // 读重组单源 [`super::border_cssom`]。`border` 全写另发 border-image 五槽
    // 初值复位对，单边简写不复位——style.length 非关联长手记账判官形）。
    if let Some(json) = super::border_cssom::border_family_expand_json(prop, value) {
        return json;
    }
    // 刀 TS：transition 家族共用本站（shim T50 写面 miss 兜底链任意名直达，
    // 本站内分派——font 臂回调内分派先例同型，免共享文件 callbacks.rs 编辑）。
    if prop.eq_ignore_ascii_case("transition") {
        return transition_shorthand_expand_json(value);
    }
    // 刀 MK：mask 家族共用本站（shim 写面 miss 兜底链任意名直达，本站内分派
    // ——transition 臂同型，免共享文件 callbacks.rs 编辑）。
    if prop.eq_ignore_ascii_case("mask") {
        return mask_shorthand_expand_json(value);
    }
    // 刀 AR：animation-range 简写共用本站（shim 写面 miss 兜底链任意名直达，
    // 本站内分派——transition/mask 臂同型）。
    if prop.eq_ignore_ascii_case("animation-range") {
        return animation_range_shorthand_expand_json(value);
    }
    if prop.eq_ignore_ascii_case("timeline-trigger-active-range") {
        return trigger_range_shorthand_expand_json(value, true);
    }
    if prop.eq_ignore_ascii_case("timeline-trigger-activation-range") {
        return trigger_range_shorthand_expand_json(value, false);
    }
    if prop.eq_ignore_ascii_case("timeline-trigger") {
        return timeline_trigger_shorthand_expand_json(value);
    }
    if prop.eq_ignore_ascii_case("scroll-timeline") {
        return scroll_timeline_shorthand_expand_json(value);
    }
    if prop.eq_ignore_ascii_case("view-timeline") {
        return view_timeline_shorthand_expand_json(value);
    }
    if prop.eq_ignore_ascii_case("animation") {
        return animation_shorthand_expand_json(value);
    }
    // 刀 CS-1：corner 家族共用本站（css-borders-4 §corner-shaping——transition/
    // mask/animation-range 臂同型；家族名判定/展开/自清兜底见本函数域块）。
    if let Some(json) = corner_family_expand_json(prop, value) {
        return json;
    }
    // 刀 k212：flex 简写共用本站（shim 写面 miss 兜底链任意名直达，本站内分派
    // ——transition/mask 臂同型）。此前无臂 → shim 兜底返空串 → `flex: 1 0 stretch`
    // 原文落 'flex' 键，三长手槽全空（e.style.flexBasis/flexGrow/flexShrink 回读
    // 皆空串，stretch/parsing.html 3F 根因）。展开文法单源 style-system
    // expand_shorthands（expand_flex：none/auto/initial/位序分量全在该文法内）。
    // https://drafts.csswg.org/css-flexbox-1/#flex-property
    if prop.eq_ignore_ascii_case("flex") {
        return flex_shorthand_expand_json(value);
    }
    // 刀 k38416：flex-flow 简写共用本站（k212 flex 臂同型——shim 写面 miss 兜底
    // 链任意名直达，本站内分派）。合法值经 expand_shorthands 展开落双长手
    //（flex-direction＋flex-wrap；§5.3 `||` 文法含 balance，k38414 挂账承接）；
    // var()/CSS-wide 让位返空串（简写名 raw 存储，级联 resolve 臂解析）；
    // 非法值返 `flex-flow:""` 清键（长手不动——Chromium invalid setter 保留
    // 前值），不走通用 raw 存储路径（垃圾声明同 k212 域）。
    // https://drafts.csswg.org/css-flexbox-2/#flex-flow-property
    if prop.eq_ignore_ascii_case("flex-flow") {
        return flex_flow_shorthand_expand_json(value);
    }
    // 刀 k365：place-* 家族共用本站（shim 写面 miss 兜底链任意名直达——
    // transition/mask/animation-range 臂同型）。严格文法单源 style-system
    // [`place_shorthand_parse`]（轴组件集 + legacy 对 + first baseline
    // canonical + 缺省 justify 复制/baseline 回落 start）。
    // https://drafts.csswg.org/css-align-3/#place-items-property
    if zero_style_system::shorthand::place::place_shorthand_longhands(prop).is_some() {
        return place_shorthand_expand_json(prop, value);
    }
    // 刀 GRID-PLACE-EXPAND：grid placement 三简写共用本站（shim 写面 miss 兜底
    // 链任意名直达——flex/place 臂同型；native setter 臂同源同语义）。value 参
    // 为 shim normalize 后 core canonical 串（_zwNormalizeDeclValue grid 臂先行
    // ——canonical 形恒在本展开文法域内：缺省端复制 / span 1 冗余省略幂等）。
    // 非法值返空串 → shim 判空回落通用写路径 → grid normalize 'null' 拒（声明
    // 忽略同 native 语义）；var() / 整值全局关键字 gate 让位返空串 → 简写名
    // canonical 存储（cascade 语义，typed-om var() 钉面不回退）。
    if let Some(longhands) = super::grid_cssom::placement_longhands(prop) {
        if value.is_empty() {
            // remove 语义：名单 longhand 逐名清（值空）。
            let pairs: Vec<(String, &str)> = longhands.iter().map(|n| ((*n).to_string(), "")).collect();
            return serde_json::to_string(&pairs).unwrap_or_default();
        }
        if super::grid_cssom::placement_expand_gate(prop, value)
            && let Some(expanded) = super::grid_cssom::expand_placement_shorthand(prop, value)
        {
            let pairs: Vec<(String, String)> = expanded.into_iter().map(|(p, v)| (p.to_string(), v)).collect();
            return serde_json::to_string(&pairs).unwrap_or_default();
        }
        return String::new();
    }
    // 刀 GRID-TEMPLATE-EXPAND：grid/grid-template 简写共用本站（placement 臂
    // 同型——shim 写面 miss 兜底链任意名直达，native setter/setProperty 臂同
    // 源同语义）。合法值展开落名单长手（css-grid-1 §7.3/§7.6 简写 reset 语义
    // ——`grid` 控六长手、`grid-template` 控三）；非法值返空串 → shim 判空
    // 回落通用写路径 → grid normalize 'null' 拒（声明忽略同 native）；var() /
    // 整值全局关键字 gate 让位返空串 → 简写名 canonical 存储（cascade 语义）。
    if let Some(longhands) = super::grid_cssom::grid_template_longhands(prop) {
        if value.is_empty() {
            // remove 语义：名单 longhand 逐名清（值空；`grid: none` 全六复位）。
            let pairs: Vec<(String, &str)> = longhands.iter().map(|n| ((*n).to_string(), "")).collect();
            return serde_json::to_string(&pairs).unwrap_or_default();
        }
        if super::grid_cssom::grid_template_expand_gate(prop, value)
            && let Some(expanded) = super::grid_cssom::expand_grid_template_shorthand(prop, value)
        {
            let pairs: Vec<(String, String)> = expanded.into_iter().map(|(p, v)| (p.to_string(), v)).collect();
            return serde_json::to_string(&pairs).unwrap_or_default();
        }
        return String::new();
    }
    // 刀 GRID-LANES-REGISTER：grid-lanes 简写共用本站（placement/template 臂
    // 同型——shim 写面 miss 兜底链任意名直达，native setter/setProperty 臂同
    // 源同语义）。合法值展开落四长手（css-grid-3 简写 reset 语义——控
    // template-columns/rows/areas/direction，不含 grid-lanes-pack）；非法值
    // 返空串 → shim 判空回落通用写路径 → grid normalize 'null' 拒；var() /
    // 整值全局关键字 gate 让位返空串 → 简写名 canonical 存储（cascade 语义，
    // shorthand-crash 页 var() 形不炸）。
    if let Some(longhands) = super::grid_lanes_cssom::grid_lanes_longhands(prop) {
        if value.is_empty() {
            // remove 语义：名单 longhand 逐名清（值空）。
            let pairs: Vec<(String, &str)> = longhands.iter().map(|n| ((*n).to_string(), "")).collect();
            return serde_json::to_string(&pairs).unwrap_or_default();
        }
        if super::grid_lanes_cssom::grid_lanes_expand_gate(prop, value)
            && let Some(expanded) = super::grid_lanes_cssom::expand_grid_lanes_shorthand(prop, value)
        {
            let pairs: Vec<(String, String)> = expanded.into_iter().map(|(p, v)| (p.to_string(), v)).collect();
            return serde_json::to_string(&pairs).unwrap_or_default();
        }
        return String::new();
    }
    // 刀 CSZ-SER：size 简写家族共用本站（grid-lanes 臂同型——shim 写面 miss
    // 兜底链任意名直达，cssText 写臂同源同语义）。展开落维度 longhand 双槽；
    // 非法值返空串 → shim 判空回落通用写路径原文存储；var() / CSS-wide 让位。
    if size_shorthand_longhands(prop).is_some() {
        return size_shorthand_expand_json(prop, value);
    }
    // 刀 k38365：white-space 简写共用本站（css-text-4 §white-space-property
    // ——placement/grid-template 臂同型，shim 写面 normalize 后直达）。展开落
    // 三长手 canonical（collapse/wrap/trim；缺省分量落 initial——简写 reset
    // 语义，longhands 页「shorthand 覆写先前 longhand」案驱动：attr 域既有
    // white-space-trim 声明由 shim 家族滤除＋末位三长手重写）；css-wide/var()
    // 让位返空串 → 简写名原文存储（级联 resolve_keyword 臂解析）；非法值返
    // 空串（normalize 通道已先拒，本臂对 cssText/兜底通道同口径）。
    // https://drafts.csswg.org/css-text-4/#propdef-white-space
    if prop.eq_ignore_ascii_case("white-space") {
        return white_space_shorthand_expand_json(value);
    }
    // 刀 k38371：text-wrap 简写共用本站（css-text-4 §text-wrap-property
    // ——white-space 臂同型，shim 写面 normalize 后直达）。展开落
    // text-wrap-mode/text-wrap-style 双长手 canonical（缺省分量落 initial
    // ——简写 reset 语义）；css-wide/var() 让位返空串 → 简写名原文存储（级联
    // resolve_keyword 臂解析）；非法值返空串（normalize 通道已先拒，cssText/
    // 兜底通道同口径）。
    // https://drafts.csswg.org/css-text-4/#text-wrap-property
    if prop.eq_ignore_ascii_case("text-wrap") {
        return text_wrap_shorthand_expand_json(value);
    }
    if let Some(longhands) = gap_rule_shorthand_longhands(prop) {
        if value.is_empty() {
            // remove 语义：名单 longhand 逐名清（值空）。
            let pairs: Vec<(String, &str)> = longhands.iter().map(|n| ((*n).to_string(), "")).collect();
            return serde_json::to_string(&pairs).unwrap_or_default();
        }
        if let Some(decls) = gap_rule_expand_decls(prop, value, false) {
            let pairs: Vec<(String, String)> = decls.into_iter().map(|d| (d.prop, d.value)).collect();
            return serde_json::to_string(&pairs).unwrap_or_default();
        }
    }
    String::new()
}

/// shim inline 通道读重组（[`gap_rule_shorthand_expand_json`] 对偶面）：从
/// style 声明串（`n: v; n2: v2` 形，attribute 原文域）重组家族简写 specified
/// 串。名比对 ASCII case-insensitive（attr 源名未归一形兜底）；值串剥
/// `!important`（重组为值等值模型，priority 不参与比对）。非家族简写名 /
/// 名单 longhand 缺任一 / 不可重组 → 空串（shim 判空回落空值语义）。
/// style attribute 原文域（`n: v; n2: v2` 形）→ 声明列表（名 ASCII lowercase、
/// 值剥 `!important`——gap/transition 两族读重组站共享解析）。
pub(crate) fn style_attr_decls(raw: &str) -> Vec<StyleDecl> {
    // T49 DF-2 同源保真（Rust 侧，k38400 background 重组站现形）：引号形值内
    // `;`、注释内 `;`、括号内 `;` 不切分——`url("data:image/png;base64,AAA")`
    // 整值保留（css-syntax-3 string/comment/url token；JS 侧 _parseDeclarations
    // 同语义，基线朴素切分仅 JS propNames 读侧已知限制披露保留）。
    // https://www.w3.org/TR/css-syntax-3/#string-token-diagram
    // https://www.w3.org/TR/css-syntax-3/#comment-diagram
    let mut segs: Vec<&str> = Vec::new();
    let mut start = 0usize;
    let mut quote: Option<u8> = None;
    let mut escaped = false;
    let mut in_comment = false;
    let mut depth = 0i32;
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_comment {
            if b == b'*' && bytes.get(i + 1) == Some(&b'/') {
                in_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                in_comment = true;
                i += 1;
            }
            b'(' => depth += 1,
            b')' if depth > 0 => depth -= 1,
            b';' if depth == 0 => {
                segs.push(&raw[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    segs.push(&raw[start..]);
    segs.into_iter()
        .filter_map(|seg| {
            let seg = seg.trim();
            if seg.is_empty() {
                return None;
            }
            let (name, val) = seg.split_once(':')?;
            let name = name.trim();
            if name.is_empty() {
                return None;
            }
            let (core, _important) = split_priority(val.trim());
            Some(StyleDecl {
                prop: name.to_ascii_lowercase(),
                value: core,
                important: false,
            })
        })
        .collect()
}

pub(crate) fn gap_rule_shorthand_reconstruct_from_style(raw: &str, prop: &str) -> String {
    // 刀 k38400：background 简写读重组共用本站（shim readProp 通用 miss 兜底
    // 任意名直达——gap/transition 臂同源；`background-position` 名走同槽模型
    // position 投影）。槽模型合并 + canonical 层串化（初值分量省略）单源见
    // [`super::background_cssom::background_reconstruct_from_style`]。
    // https://drafts.csswg.org/css-backgrounds-3/#background
    if prop.eq_ignore_ascii_case("background") || prop.eq_ignore_ascii_case("background-position") {
        return super::background_cssom::background_reconstruct_from_style(raw, prop);
    }
    // 刀 TS：transition 家族读重组共用本站（shim readProp 通用 miss 兜底任意名
    // 直达——raw attr `n: v; ...` 域解析与 gap 臂同源）。家族名简写 raw 存储
    // 形（attr 车道原文）与展开存储形（CSSOM 写面展开落库）双兼容，
    // [`ts_family_value`] 单源裁决。
    if prop.eq_ignore_ascii_case("transition") {
        return ts_family_value(&style_attr_decls(raw), "transition").unwrap_or_default();
    }
    // 刀 MK：mask 家族读重组共用本站（shim readProp 通用 miss 兜底任意名直达
    // ——raw attr `n: v; ...` 域解析与 gap/transition 臂同源）。raw 简写存储形
    //（attr 车道原文）与展开存储形（CSSOM 写面展开落库）双兼容。
    if prop.eq_ignore_ascii_case("mask") {
        return mask_family_value(&style_attr_decls(raw), "mask").unwrap_or_default();
    }
    // 刀 AR：animation-range 读重组共用本站（shim readProp 通用 miss 兜底
    // 任意名直达——gap/transition/mask 臂同源）。raw 简写存储形（attr 车道
    // 原文）与展开存储形（CSSOM 写面展开落库）双兼容。
    if prop.eq_ignore_ascii_case("animation-range") {
        return animation_range_shorthand_reconstruct(raw);
    }
    if prop.eq_ignore_ascii_case("timeline-trigger-active-range") {
        return trigger_range_shorthand_reconstruct(raw, true);
    }
    if prop.eq_ignore_ascii_case("timeline-trigger-activation-range") {
        return trigger_range_shorthand_reconstruct(raw, false);
    }
    if prop.eq_ignore_ascii_case("timeline-trigger") {
        return timeline_trigger_shorthand_reconstruct(raw);
    }
    if prop.eq_ignore_ascii_case("scroll-timeline") {
        return scroll_timeline_shorthand_reconstruct(raw);
    }
    if prop.eq_ignore_ascii_case("view-timeline") {
        return view_timeline_shorthand_reconstruct(raw);
    }
    if prop.eq_ignore_ascii_case("animation") {
        return animation_shorthand_reconstruct(raw);
    }
    // 刀 k38365：white-space 简写读重组（写面展开臂对偶——shim readProp 本名
    // miss 后从三长手声明重组 canonical 简写串；css-text-4 shorthand 页
    // `getPropertyValue('white-space')` 断言通道）。
    // https://drafts.csswg.org/css-text-4/#propdef-white-space
    if prop.eq_ignore_ascii_case("white-space") {
        return white_space_shorthand_reconstruct(raw);
    }
    // 刀 k38371：text-wrap 简写读重组（写面展开臂对偶——shim readProp 本名
    // miss 后从双长手声明重组 canonical 简写串；css-text shorthand 页
    // `getPropertyValue('text-wrap')` 断言通道）。
    // https://drafts.csswg.org/css-text-4/#text-wrap-property
    if prop.eq_ignore_ascii_case("text-wrap") {
        return text_wrap_shorthand_reconstruct(raw);
    }
    // 刀 k38416：flex-flow 简写读重组（写面展开臂对偶——shim readProp 本名
    // miss 通用兜底回调直达；css-flexbox-2 balance 族 flex-flow-valid 页
    // `getPropertyValue('flex-flow')` canonical 串化断言通道）。
    // https://drafts.csswg.org/css-flexbox-2/#flex-flow-property
    if prop.eq_ignore_ascii_case("flex-flow") {
        return flex_flow_shorthand_reconstruct(raw);
    }
    // 刀 k38443：flex 简写读重组（写面展开臂对偶——shim readProp 本名 miss
    // 通用兜底回调直达；css-flexbox-1 §7.1 parsing flex-valid 页
    // test_valid_value 与 flex-serialization-from-longhands 页 specified 面
    // 断言通道）。
    // https://drafts.csswg.org/css-flexbox-1/#flex-property
    if prop.eq_ignore_ascii_case("flex") {
        return flex_shorthand_reconstruct(raw);
    }
    // 刀 CS-1：corner 家族读重组共用本站（写面展开臂对偶——简写 getter 串化）。
    if let Some(v) = corner_family_reconstruct(raw, prop) {
        return v;
    }
    // kc5r87：overflow 家族读面家族反查（css-overflow-3 §propdef-overflow，shim
    // inline 通道 miss 兜底任意名直达——gap/transition/mask 臂同源）。读面缺口
    // 两形：①longhand 写（raw 只有 overflow-x/overflow-y 双声明）→简写 getter
    // 重组折叠形；②简写写（raw 只有 'overflow: x y' 原文声明）→longhand getter
    // 拆槽。写面/存储形零改动（简写声明原文落库直读已通，cssText/test 名零波）。
    if prop.eq_ignore_ascii_case("overflow")
        || prop.eq_ignore_ascii_case("overflow-x")
        || prop.eq_ignore_ascii_case("overflow-y")
    {
        return overflow_family_value(&style_attr_decls(raw), prop).unwrap_or_default();
    }
    // 刀 k365：place-* 家族读面（简写 getter 重组折叠 + longhand getter 拆槽
    // ——kc5r87 overflow 家族双面对偶先例，shim readProp 通用 miss 兜底任意名
    // 直达）。写面展开形（CSSOM 写落库 longhand 声明）与 attr 车道 raw 原文
    // 形（setAttribute 不展开——拆槽严格文法单源）双兼容。
    if place_family_of(prop).is_some() {
        return place_family_value(&style_attr_decls(raw), prop).unwrap_or_default();
    }
    if gap_rule_shorthand_longhands(prop).is_none() {
        return String::new();
    }
    let decls: Vec<StyleDecl> = style_attr_decls(raw);
    gap_rule_reconstruct(&decls, prop).unwrap_or_default()
}

/// 刀 k38365：white-space 简写展开为三长手 canonical 对 JSON（css-text-4
/// §white-space-property——placement 臂同型；shim 写面 normalize 后直达）。
/// 文法单源 [`zero_style_system::property::parse_white_space_shorthand`]；
/// css-wide/var() 让位返空串（简写名原文存储，级联 resolve_keyword 臂解析）；
/// 非法值返空串（shim normalize 通道已先拒，cssText/兜底通道同口径回落）。
/// https://drafts.csswg.org/css-text-4/#propdef-white-space
fn white_space_shorthand_expand_json(value: &str) -> String {
    let v = value.trim();
    if v.is_empty() {
        // remove 语义：三长手逐名清（shim 家族滤除臂消费 `(名, "")` 对）。
        return serde_json::to_string(&[
            ("white-space-collapse".to_string(), String::new()),
            ("text-wrap-mode".to_string(), String::new()),
            ("white-space-trim".to_string(), String::new()),
        ])
        .unwrap_or_default();
    }
    if v.contains("var(")
        || ["inherit", "initial", "unset", "revert", "revert-layer"]
            .iter()
            .any(|k| v.eq_ignore_ascii_case(k))
    {
        return String::new();
    }
    let Some(ws) = zero_style_system::property::parse_white_space_shorthand(v) else {
        return String::new();
    };
    serde_json::to_string(&[
        (
            "white-space-collapse".to_string(),
            zero_style_system::property::serialize_white_space_collapse(&ws.collapse),
        ),
        (
            "text-wrap-mode".to_string(),
            zero_style_system::property::serialize_text_wrap_mode(&ws.wrap),
        ),
        (
            "white-space-trim".to_string(),
            zero_style_system::property::serialize_white_space_trim(&ws.trim),
        ),
    ])
    .unwrap_or_default()
}

/// 刀 k38365：white-space 简写读重组（[`white_space_shorthand_expand_json`]
/// 对偶面——shim readProp 本名 miss 后从 style 声明串重组）。三长手声明齐备
/// 才可重组（缺任一 → 空串——CSSOM 简写 getter 空）、各长手经文法 parse
/// 失败 → 空串（非法原文不重组）；canonical 序列化与 gCS computed 同一单源
/// [`serialize_white_space_shorthand`]（legacy 像折叠/默认分量省略/trim 文法序）。
/// https://drafts.csswg.org/css-text-4/#propdef-white-space
fn white_space_shorthand_reconstruct(raw: &str) -> String {
    let decls = style_attr_decls(raw);
    let get = |name: &str| -> Option<String> {
        let mut found = None;
        for d in &decls {
            if d.prop.eq_ignore_ascii_case(name) {
                if d.value.is_empty() {
                    return None;
                }
                found = Some(d.value.clone());
            }
        }
        found
    };
    let (Some(c), Some(w), Some(t)) = (
        get("white-space-collapse"),
        get("text-wrap-mode"),
        get("white-space-trim"),
    ) else {
        return String::new();
    };
    let (Some(cv), Some(wv), Some(tv)) = (
        zero_style_system::property::parse_white_space_collapse(&c),
        zero_style_system::property::parse_text_wrap_mode(&w),
        zero_style_system::property::parse_white_space_trim(&t),
    ) else {
        return String::new();
    };
    zero_style_system::property::serialize_white_space_shorthand(&cv, &wv, &tv)
}

/// 刀 k38371：text-wrap 简写展开为双长手 canonical 对 JSON（css-text-4
/// §text-wrap-property——white-space 臂同型；shim 写面 normalize 后直达）。
/// 文法单源 [`zero_style_system::property::parse_text_wrap_shorthand`]；
/// 缺省分量落 initial（简写 reset 语义）；css-wide/var() 让位返空串（简写名
/// 原文存储，级联 resolve_keyword 臂解析）；非法值返空串（normalize 通道已
/// 先拒，cssText/兜底通道同口径回落）。
/// https://drafts.csswg.org/css-text-4/#text-wrap-property
fn text_wrap_shorthand_expand_json(value: &str) -> String {
    let v = value.trim();
    if v.is_empty() {
        // remove 语义：双长手逐名清（shim 家族滤除臂消费 `(名, "")` 对）。
        return serde_json::to_string(&[
            ("text-wrap-mode".to_string(), String::new()),
            ("text-wrap-style".to_string(), String::new()),
        ])
        .unwrap_or_default();
    }
    if v.contains("var(")
        || ["inherit", "initial", "unset", "revert", "revert-layer"]
            .iter()
            .any(|k| v.eq_ignore_ascii_case(k))
    {
        return String::new();
    }
    let Some(tw) = zero_style_system::property::parse_text_wrap_shorthand(v) else {
        return String::new();
    };
    serde_json::to_string(&[
        (
            "text-wrap-mode".to_string(),
            zero_style_system::property::serialize_text_wrap_mode(&tw.mode),
        ),
        (
            "text-wrap-style".to_string(),
            zero_style_system::property::serialize_text_wrap_style(&tw.style),
        ),
    ])
    .unwrap_or_default()
}

/// 刀 k38371：text-wrap 简写读重组（[`text_wrap_shorthand_expand_json`]
/// 对偶面——shim readProp 本名 miss 后从 style 声明串重组）。双长手声明齐备
/// 才可重组（缺任一 → 空串——CSSOM 简写 getter 空）、各长手经文法 parse
/// 失败 → 空串（非法原文不重组）；canonical 序列化与 gCS computed 同一单源
/// [`serialize_text_wrap_shorthand`]（mode 前 style 后/初值分量省略/全初值
/// 折叠 `wrap`）。
/// https://drafts.csswg.org/css-text-4/#text-wrap-property
fn text_wrap_shorthand_reconstruct(raw: &str) -> String {
    let decls = style_attr_decls(raw);
    let get = |name: &str| -> Option<String> {
        let mut found = None;
        for d in &decls {
            if d.prop.eq_ignore_ascii_case(name) {
                if d.value.is_empty() {
                    return None;
                }
                found = Some(d.value.clone());
            }
        }
        found
    };
    let (Some(m), Some(s)) = (get("text-wrap-mode"), get("text-wrap-style")) else {
        return String::new();
    };
    let (Some(mv), Some(sv)) = (
        zero_style_system::property::parse_text_wrap_mode(&m),
        zero_style_system::property::parse_text_wrap_style(&s),
    ) else {
        return String::new();
    };
    zero_style_system::property::serialize_text_wrap_shorthand(&mv, &sv)
}

/// 刀 k38416：flex-flow 简写读重组（[`flex_flow_shorthand_expand_json`]
/// 对偶面——shim readProp 本名 miss 后从双长手声明重组）。双长手声明齐备
/// 才可重组（缺任一 → 空串——CSSOM 简写 getter 空值语义）；css-wide/var()
/// 原文域由本名声明直读先行（不落本臂）；长手经文法 parse 失败 → 空串
///（非法原文不重组）。inline 串化按 cssom-1 §serialize-a-css-shorthand
/// 初值分量省略（Chromium oracle 实证 2026-12-24）：wrap 分量初值 nowrap
/// → 恒发 direction（`row nowrap`→"row"、`nowrap`→"row"、`column nowrap`
/// →"column"）；wrap 非初值 → direction 初值 row 省略（`wrap balance`→
/// "balance"、`balance`→"balance"、`wrap`→"wrap"、`column wrap`→
/// "column wrap"、`column wrap-reverse balance`→全形）。
/// https://drafts.csswg.org/cssom-1/#serialize-a-css-shorthand
fn flex_flow_shorthand_reconstruct(raw: &str) -> String {
    let decls = style_attr_decls(raw);
    let get = |name: &str| -> Option<String> {
        let mut found = None;
        for d in &decls {
            if d.prop.eq_ignore_ascii_case(name) {
                if d.value.is_empty() {
                    return None;
                }
                found = Some(d.value.clone());
            }
        }
        found
    };
    let (Some(d), Some(w)) = (get("flex-direction"), get("flex-wrap")) else {
        return String::new();
    };
    let (Some(dir), Some(wrap)) = (
        zero_css_parser::values::parse_flex_direction(&d),
        zero_css_parser::values::parse_flex_wrap(&w),
    ) else {
        return String::new();
    };
    let shortest = wrap.to_css_shortest();
    if wrap.wrap == zero_css_parser::values::FlexWrapValue::Nowrap {
        // wrap 初值省略：direction 恒发（初值 row 不省——`nowrap`→"row"）
        dir.as_token().to_string()
    } else if dir == zero_css_parser::values::FlexDirectionValue::Row {
        // direction 初值省略
        shortest
    } else {
        format!("{} {}", dir.as_token(), shortest)
    }
}

/// 刀 k38443：flex 简写读重组（shim readProp 本名 miss 通用兜底回调的 flex 臂
/// ——raw attr 域解析与 flex-flow 臂同源）。cssom-1 §serialize-a-css-shorthand：
/// specified 串 = 当前三长手声明值 canonical join——缺任一长手 → 空串
///（flex-serialization-from-longhands `{ }`/grow-only 钉形，无初值补全——补全
/// 面是 computed 通道 `flex_shorthand_to_css` 单源）；basis 裸零直读存储形
/// "0px"（写面 expand/normalize 双臂已 canonical，k38443）。无塌缩：`flex:none`
/// 后改 grow=1.5 → `"1.5 0 auto"`（同页钉形，auto/none 不回叠——Chromium
/// specified 面按长手现值重组）。css-wide 关键字三槽全等 → 小写单关键字透传
///（简写展开存储形 roundtrip）；混合 css-wide / 重组串展开失效（长手值非
/// `||` 文法合法形，如 var() 残留）→ 空串不重组。
/// https://drafts.csswg.org/cssom-1/#serialize-a-css-shorthand
fn flex_shorthand_reconstruct(raw: &str) -> String {
    let decls = style_attr_decls(raw);
    let get = |name: &str| -> Option<String> {
        let mut found = None;
        for d in &decls {
            if d.prop.eq_ignore_ascii_case(name) {
                if d.value.is_empty() {
                    return None;
                }
                found = Some(d.value.clone());
            }
        }
        found
    };
    let (Some(g), Some(s), Some(b)) = (get("flex-grow"), get("flex-shrink"), get("flex-basis")) else {
        return String::new();
    };
    // css-wide 关键字：三槽全等（case-insensitive）→ 小写单关键字透传；混合
    // 态不可简写串化 → 空串。
    let css_wide = |v: &str| {
        matches!(
            v.to_ascii_lowercase().as_str(),
            "inherit" | "initial" | "unset" | "revert" | "revert-layer"
        )
    };
    if css_wide(&g) || css_wide(&s) || css_wide(&b) {
        return if g.eq_ignore_ascii_case(&s) && s.eq_ignore_ascii_case(&b) {
            g.to_ascii_lowercase()
        } else {
            String::new()
        };
    }
    // 形态单源门：重组串经展开器（expand_flex `||` 文法，k38443）roundtrip 回
    // 三长手相等 → canonical；展开失效（文法非法/槽型错位/var() 残留）→ 空串。
    let joined = format!("{} {} {}", g, s, b);
    let expanded = zero_style_system::expand_shorthands(&[("flex".to_string(), joined.clone(), false, (0, 0, 0))]);
    let find = |name: &str, list: &[(String, String, bool, (u32, u32, u32))]| -> Option<String> {
        list.iter().find(|(p, _, _, _)| p == name).map(|(_, v, _, _)| v.clone())
    };
    let (Some(eg), Some(es), Some(eb)) = (
        find("flex-grow", &expanded),
        find("flex-shrink", &expanded),
        find("flex-basis", &expanded),
    ) else {
        return String::new();
    };
    if eg == g && es == s && eb == b {
        joined
    } else {
        String::new()
    }
}

/// kc5r87：overflow 家族值（简写 getter 折叠重组／longhand getter 拆槽）。
/// 槽源优先 `overflow` 简写声明（单 token 双槽同值——含 css-wide keyword 透传，
/// css-overflow-3 serialization 折叠形；恰双 token 槽0/槽1；>2 token 不可拆 →
/// None），回落双 longhand（缺任一 → None——清空臂语义：双清后简写 getter ''，
/// 单槽残留不可串化 Chrome 同口径）。prop='overflow' → x==y 折叠 else "x y"
///（与 rule-inset 轴对 pair 形同构，不触通用双槽全等门——rule-width/style/color
/// 失配 None 是 css-gaps 语料钉形，零变化）；prop='overflow-x'/'overflow-y' →
/// 拆槽。末次非空匹配覆盖（R3213 同型）。
/// https://drafts.csswg.org/css-overflow/#propdef-overflow
fn overflow_family_value(decls: &[StyleDecl], prop: &str) -> Option<String> {
    let get = |name: &str| -> Option<String> {
        let mut found = None;
        for d in decls {
            if d.prop.eq_ignore_ascii_case(name) && !d.value.is_empty() {
                found = Some(d.value.clone());
            }
        }
        found
    };
    let (x, y) = if let Some(v) = get("overflow") {
        let toks: Vec<&str> = v.split_whitespace().collect();
        match toks.as_slice() {
            [one] => (one.to_string(), one.to_string()),
            [a, b] => ((*a).to_string(), (*b).to_string()),
            _ => return None,
        }
    } else {
        (get("overflow-x")?, get("overflow-y")?)
    };
    if prop.eq_ignore_ascii_case("overflow-x") {
        return Some(x);
    }
    if prop.eq_ignore_ascii_case("overflow-y") {
        return Some(y);
    }
    Some(if x == y { x } else { format!("{x} {y}") })
}

#[used]
#[allow(dead_code)]
static KC5R87_OVERFLOW_FAMILY_MARKER: [u8; 29] = *b"zw-overflow-family-2026-11-24";

/// 刀 k365：place-* 家族名归属（简写 3 名 + longhand 6 名）→ (简写名, align
/// longhand, justify longhand)；非家族名 None。
/// https://drafts.csswg.org/css-align-3/#place-items-property
fn place_family_of(prop: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match prop.trim().to_ascii_lowercase().as_str() {
        "place-items" | "align-items" | "justify-items" => Some(("place-items", "align-items", "justify-items")),
        "place-content" | "align-content" | "justify-content" => {
            Some(("place-content", "align-content", "justify-content"))
        }
        "place-self" | "align-self" | "justify-self" => Some(("place-self", "align-self", "justify-self")),
        _ => None,
    }
}

#[used]
#[allow(dead_code)]
static K365_PLACE_FAMILY_MARKER: [u8; 26] = *b"zw-place-family-2026-12-13";

/// 刀 k365：place-* 简写展开（css-align-3 §place-shorthand shim inline 通道）
/// ——严格文法单源 [`zero_style_system::shorthand::place::place_shorthand_parse`]
/// → canonical (align, justify) 对 JSON。css-wide 关键字逐 longhand 透传
///（Cascading-4 §7.3，animation-range 臂同口径）；空值 → 名单 longhand 一并清
///（R3211 简写空值同约）；非法值 → 空串（shim 写面已先过 validate_decl_value
/// place 臂硬拒，此处防御回落通用写路径）。
/// https://drafts.csswg.org/css-align-3/#place-self-property
fn place_shorthand_expand_json(prop: &str, value: &str) -> String {
    let Some((align_prop, justify_prop)) = zero_style_system::shorthand::place::place_shorthand_longhands(prop) else {
        return String::new();
    };
    let v = value.trim();
    if matches!(
        v.to_ascii_lowercase().as_str(),
        "inherit" | "initial" | "unset" | "revert" | "revert-layer"
    ) {
        return serde_json::to_string(&[
            (align_prop.to_string(), v.to_string()),
            (justify_prop.to_string(), v.to_string()),
        ])
        .unwrap_or_default();
    }
    if v.is_empty() {
        return serde_json::to_string(&[
            (align_prop.to_string(), String::new()),
            (justify_prop.to_string(), String::new()),
        ])
        .unwrap_or_default();
    }
    match zero_style_system::shorthand::place::place_shorthand_parse(prop, v) {
        Some((a, j)) => {
            serde_json::to_string(&[(align_prop.to_string(), a), (justify_prop.to_string(), j)]).unwrap_or_default()
        }
        None => String::new(),
    }
}

/// 刀 k365：place-* 家族值（简写 getter 重组折叠／longhand getter 拆槽）。
/// 槽源：显式 longhand 声明优先（末次非空匹配覆盖——R3213 同型），回落 raw
/// place-* 声明严格文法轴切分（[`place_shorthand_parse`]——非法原文不拆槽）。
/// 简写 getter = 双槽齐备折叠（全等折叠单值形——'stretch stretch' →
/// 'stretch'）；缺任一槽 → None（不可串化 → shim 判空回落空值语义）。
/// https://drafts.csswg.org/css-align-3/#place-content-property
fn place_family_value(decls: &[StyleDecl], prop: &str) -> Option<String> {
    let (shorthand, align_prop, justify_prop) = place_family_of(prop)?;
    let get = |name: &str| -> Option<String> {
        let mut found = None;
        for d in decls {
            if d.prop.eq_ignore_ascii_case(name) && !d.value.is_empty() {
                found = Some(d.value.clone());
            }
        }
        found
    };
    let raw_shorthand = get(shorthand);
    let slot = |longhand: &str, align: bool| -> Option<String> {
        if let Some(v) = get(longhand) {
            // 拆槽合法性门（Cascading-4 §7.3 拆槽语义 + Chromium 简写串化）：
            // 既有宽校验器可存 place 轴文法外组合形（shorthand-serialization-001
            // 四拒面）——css-wide 关键字透传（原文形），其余槽位须过该轴文法，
            // 不可表示 → None（整体 ""）。
            if matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "inherit" | "initial" | "unset" | "revert" | "revert-layer"
            ) {
                return Some(v.trim().to_string());
            }
            return zero_style_system::shorthand::place::place_axis_component_valid(longhand, &v);
        }
        let raw = raw_shorthand.clone()?;
        // css-wide 关键字逐 longhand 透传（Cascading-4 §7.3——简写收到关键字
        // 即逐分量展开同名关键字；setAttribute 原文槽位无展开臂，拆槽在此
        // 补齐，关键字母保留原文形——place-items-shorthand-003 `initial`
        // expanded value 断言面）。
        if matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "inherit" | "initial" | "unset" | "revert" | "revert-layer"
        ) {
            return Some(raw.trim().to_string());
        }
        let (a, j) = zero_style_system::shorthand::place::place_shorthand_parse(shorthand, &raw)?;
        Some(if align { a } else { j })
    };
    let a = slot(align_prop, true)?;
    let j = slot(justify_prop, false)?;
    let lower = prop.trim().to_ascii_lowercase();
    if lower == shorthand {
        // 简写串化折叠门（Cascading-4/CSSOM shorthand serialization——全
        // longhand 可表为轴文法形才串化；宽松写面收下的越界组合形整串化空，
        // place_axis_component_valid 单源裁决）：longhand getter 分支不过门
        // （显式声明原文回显）。shorthand-serialization-001 四拒面。
        if zero_style_system::shorthand::place::place_axis_component_valid(align_prop, &a).is_none()
            || zero_style_system::shorthand::place::place_axis_component_valid(justify_prop, &j).is_none()
        {
            return None;
        }
        Some(if a == j { a } else { format!("{a} {j}") })
    } else if lower == align_prop {
        Some(a)
    } else {
        Some(j)
    }
}

fn trigger_range_shorthand_names(allow_auto: bool) -> (&'static str, &'static str, &'static str) {
    if allow_auto {
        (
            "timeline-trigger-active-range",
            "timeline-trigger-active-range-start",
            "timeline-trigger-active-range-end",
        )
    } else {
        (
            "timeline-trigger-activation-range",
            "timeline-trigger-activation-range-start",
            "timeline-trigger-activation-range-end",
        )
    }
}

fn trigger_range_shorthand_expand_json(value: &str, allow_auto: bool) -> String {
    let value = value.trim();
    let (_sh, start_prop, end_prop) = trigger_range_shorthand_names(allow_auto);
    if matches!(
        value.to_ascii_lowercase().as_str(),
        "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    ) {
        return serde_json::to_string(&[
            (start_prop.to_string(), value.to_string()),
            (end_prop.to_string(), value.to_string()),
        ])
        .unwrap_or_default();
    }
    if value.is_empty() {
        return serde_json::to_string(&[
            (start_prop.to_string(), String::new()),
            (end_prop.to_string(), String::new()),
        ])
        .unwrap_or_default();
    }
    let Some((starts, ends)) = zero_css_parser::values::parse_trigger_range_shorthand(value, allow_auto) else {
        return String::new();
    };
    serde_json::to_string(&[
        (start_prop.to_string(), starts.join(", ")),
        (end_prop.to_string(), ends.join(", ")),
    ])
    .unwrap_or_default()
}

fn trigger_range_shorthand_reconstruct(raw: &str, allow_auto: bool) -> String {
    let (_sh, start_prop, end_prop) = trigger_range_shorthand_names(allow_auto);
    let mut starts: Vec<String> = Vec::new();
    let mut ends: Vec<String> = Vec::new();
    let mut raw_shorthand: Option<String> = None;
    for d in style_attr_decls(raw) {
        match d.prop.as_str() {
            p if p == start_prop => {
                starts = zero_css_parser::values::split_top_level_commas(&d.value)
                    .unwrap_or_default()
                    .iter()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            p if p == end_prop => {
                ends = zero_css_parser::values::split_top_level_commas(&d.value)
                    .unwrap_or_default()
                    .iter()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            p if p == trigger_range_shorthand_names(allow_auto).0 => raw_shorthand = Some(d.value),
            _ => {}
        }
    }
    if starts.is_empty()
        && ends.is_empty()
        && let Some(v) = raw_shorthand
        && let Some((s, e)) = zero_css_parser::values::parse_trigger_range_shorthand(&v, allow_auto)
    {
        return zero_css_parser::values::serialize_trigger_range_shorthand(&s, &e, allow_auto);
    }
    if starts.is_empty() && ends.is_empty() {
        return String::new();
    }
    zero_css_parser::values::serialize_trigger_range_shorthand(&starts, &ends, allow_auto)
}

const TIMELINE_TRIGGER_LONGHANDS: [&str; 6] = [
    "timeline-trigger-name",
    "timeline-trigger-source",
    "timeline-trigger-activation-range-start",
    "timeline-trigger-activation-range-end",
    "timeline-trigger-active-range-start",
    "timeline-trigger-active-range-end",
];

fn timeline_trigger_shorthand_expand_json(value: &str) -> String {
    let value = value.trim();
    if matches!(
        value.to_ascii_lowercase().as_str(),
        "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    ) || value.is_empty()
    {
        let pairs: Vec<(String, String)> = TIMELINE_TRIGGER_LONGHANDS
            .iter()
            .map(|n| ((*n).to_string(), value.to_string()))
            .collect();
        return serde_json::to_string(&pairs).unwrap_or_default();
    }
    let Some(sh) = zero_css_parser::values::parse_timeline_trigger_shorthand(value) else {
        return String::new();
    };
    let pairs = [
        (TIMELINE_TRIGGER_LONGHANDS[0].to_string(), sh.names.join(", ")),
        (TIMELINE_TRIGGER_LONGHANDS[1].to_string(), sh.sources.join(", ")),
        (
            TIMELINE_TRIGGER_LONGHANDS[2].to_string(),
            sh.activation_starts.join(", "),
        ),
        (TIMELINE_TRIGGER_LONGHANDS[3].to_string(), sh.activation_ends.join(", ")),
        (TIMELINE_TRIGGER_LONGHANDS[4].to_string(), sh.active_starts.join(", ")),
        (TIMELINE_TRIGGER_LONGHANDS[5].to_string(), sh.active_ends.join(", ")),
    ];
    serde_json::to_string(&pairs).unwrap_or_default()
}

fn timeline_trigger_range_longhand_list(
    value: &str,
    side: zero_css_parser::values::AnimationRangeSide,
    allow_auto: bool,
) -> Option<Vec<String>> {
    let parts = zero_css_parser::values::split_top_level_commas(value.trim())?;
    if parts.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(parts.len());
    for part in parts {
        let part = part.trim();
        if part.is_empty() {
            return None;
        }
        let segs = zero_css_parser::values::parse_trigger_range_segments(part, side, allow_auto)?;
        if segs.len() != 1 {
            return None;
        }
        out.push(segs[0].clone());
    }
    Some(out)
}

fn timeline_trigger_from_longhands(raw: &str) -> Option<String> {
    let mut names = None;
    let mut sources = None;
    let mut act_starts = None;
    let mut act_ends = None;
    let mut active_starts = None;
    let mut active_ends = None;
    for d in style_attr_decls(raw) {
        match d.prop.as_str() {
            "timeline-trigger-name" => {
                names = Some(zero_css_parser::values::parse_timeline_trigger_name_list(&d.value)?);
            }
            "timeline-trigger-source" => {
                sources = Some(zero_css_parser::values::parse_timeline_trigger_source_list(&d.value)?);
            }
            "timeline-trigger-activation-range-start" => {
                act_starts = Some(timeline_trigger_range_longhand_list(
                    &d.value,
                    zero_css_parser::values::AnimationRangeSide::Start,
                    false,
                )?);
            }
            "timeline-trigger-activation-range-end" => {
                act_ends = Some(timeline_trigger_range_longhand_list(
                    &d.value,
                    zero_css_parser::values::AnimationRangeSide::End,
                    false,
                )?);
            }
            "timeline-trigger-active-range-start" => {
                active_starts = Some(timeline_trigger_range_longhand_list(
                    &d.value,
                    zero_css_parser::values::AnimationRangeSide::Start,
                    true,
                )?);
            }
            "timeline-trigger-active-range-end" => {
                active_ends = Some(timeline_trigger_range_longhand_list(
                    &d.value,
                    zero_css_parser::values::AnimationRangeSide::End,
                    true,
                )?);
            }
            _ => {}
        }
    }
    zero_css_parser::values::serialize_timeline_trigger_shorthand(
        &names?,
        &sources?,
        &act_starts?,
        &act_ends?,
        &active_starts?,
        &active_ends?,
    )
}

fn timeline_trigger_shorthand_reconstruct(raw: &str) -> String {
    if let Some(s) = timeline_trigger_from_longhands(raw) {
        return s;
    }
    for d in style_attr_decls(raw) {
        if d.prop == "timeline-trigger"
            && let Some(sh) = zero_css_parser::values::parse_timeline_trigger_shorthand(&d.value)
            && let Some(s) = zero_css_parser::values::serialize_timeline_trigger_shorthand(
                &sh.names,
                &sh.sources,
                &sh.activation_starts,
                &sh.activation_ends,
                &sh.active_starts,
                &sh.active_ends,
            )
        {
            return s;
        }
    }
    String::new()
}

fn timeline_shorthand_is_wide(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    )
}

fn scroll_timeline_shorthand_expand_json(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() || timeline_shorthand_is_wide(value) {
        return serde_json::to_string(&[
            ("scroll-timeline-name".to_string(), value.to_string()),
            ("scroll-timeline-axis".to_string(), value.to_string()),
        ])
        .unwrap_or_default();
    }
    let Some((names, axes)) = zero_css_parser::values::parse_scroll_timeline::parse_scroll_timeline_shorthand(value)
    else {
        return String::new();
    };
    serde_json::to_string(&[
        ("scroll-timeline-name".to_string(), names.join(", ")),
        ("scroll-timeline-axis".to_string(), axes.join(", ")),
    ])
    .unwrap_or_default()
}

fn scroll_timeline_shorthand_reconstruct(raw: &str) -> String {
    let decls = style_attr_decls(raw);
    let mut name_raw: Option<String> = None;
    let mut axis_raw: Option<String> = None;
    let mut shorthand_raw: Option<String> = None;
    for d in &decls {
        match d.prop.as_str() {
            "scroll-timeline-name" => name_raw = Some(d.value.clone()),
            "scroll-timeline-axis" => axis_raw = Some(d.value.clone()),
            "scroll-timeline" => shorthand_raw = Some(d.value.clone()),
            _ => {}
        }
    }
    if let (Some(n), Some(a)) = (name_raw, axis_raw) {
        let names = zero_css_parser::values::parse_scroll_timeline::parse_timeline_name_list(&n);
        let axes = zero_css_parser::values::parse_scroll_timeline::parse_timeline_axis_list(&a);
        return match (names, axes) {
            (Some(names), Some(axes)) => {
                zero_css_parser::values::parse_scroll_timeline::serialize_scroll_timeline_shorthand(&names, &axes)
            }
            _ => String::new(),
        };
    }
    if let Some(v) = shorthand_raw
        && let Some((names, axes)) = zero_css_parser::values::parse_scroll_timeline::parse_scroll_timeline_shorthand(&v)
    {
        return zero_css_parser::values::parse_scroll_timeline::serialize_scroll_timeline_shorthand(&names, &axes);
    }
    String::new()
}

fn view_timeline_shorthand_expand_json(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() || timeline_shorthand_is_wide(value) {
        return serde_json::to_string(&[
            ("view-timeline-name".to_string(), value.to_string()),
            ("view-timeline-axis".to_string(), value.to_string()),
            ("view-timeline-inset".to_string(), value.to_string()),
        ])
        .unwrap_or_default();
    }
    let Some((names, axes, insets)) =
        zero_css_parser::values::parse_scroll_timeline::parse_view_timeline_shorthand(value)
    else {
        return String::new();
    };
    serde_json::to_string(&[
        ("view-timeline-name".to_string(), names.join(", ")),
        ("view-timeline-axis".to_string(), axes.join(", ")),
        ("view-timeline-inset".to_string(), insets.join(", ")),
    ])
    .unwrap_or_default()
}

fn view_timeline_shorthand_reconstruct(raw: &str) -> String {
    let decls = style_attr_decls(raw);
    let mut name_raw: Option<String> = None;
    let mut axis_raw: Option<String> = None;
    let mut inset_raw: Option<String> = None;
    let mut shorthand_raw: Option<String> = None;
    for d in &decls {
        match d.prop.as_str() {
            "view-timeline-name" => name_raw = Some(d.value.clone()),
            "view-timeline-axis" => axis_raw = Some(d.value.clone()),
            "view-timeline-inset" => inset_raw = Some(d.value.clone()),
            "view-timeline" => shorthand_raw = Some(d.value.clone()),
            _ => {}
        }
    }
    if let (Some(n), Some(a), Some(i)) = (name_raw, axis_raw, inset_raw) {
        let names = zero_css_parser::values::parse_scroll_timeline::parse_timeline_name_list(&n);
        let axes = zero_css_parser::values::parse_scroll_timeline::parse_timeline_axis_list(&a);
        let insets = zero_css_parser::values::parse_scroll_timeline::parse_view_timeline_inset_list(&i);
        return match (names, axes, insets) {
            (Some(names), Some(axes), Some(insets)) => {
                zero_css_parser::values::parse_scroll_timeline::serialize_view_timeline_shorthand(
                    &names, &axes, &insets,
                )
            }
            _ => String::new(),
        };
    }
    if let Some(v) = shorthand_raw
        && let Some((names, axes, insets)) =
            zero_css_parser::values::parse_scroll_timeline::parse_view_timeline_shorthand(&v)
    {
        return zero_css_parser::values::parse_scroll_timeline::serialize_view_timeline_shorthand(
            &names, &axes, &insets,
        );
    }
    String::new()
}

fn animation_shorthand_expand_json(value: &str) -> String {
    let value = value.trim();
    const ANIMATION_LONGHANDS: [&str; 11] = [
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
    ];
    if value.is_empty() {
        let pairs: Vec<(String, String)> = ANIMATION_LONGHANDS
            .iter()
            .map(|n| ((*n).to_string(), String::new()))
            .collect();
        return serde_json::to_string(&pairs).unwrap_or_default();
    }
    let expanded =
        zero_style_system::expand_shorthands(&[("animation".to_string(), value.to_string(), false, (0, 0, 0))]);
    if expanded.is_empty() {
        return String::new();
    }
    let pairs: Vec<(String, String)> = expanded.into_iter().map(|(p, v, _, _)| (p, v)).collect();
    serde_json::to_string(&pairs).unwrap_or_default()
}

fn animation_shorthand_reconstruct(raw: &str) -> String {
    const ANIMATION_LONGHANDS: [&str; 11] = [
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
    ];
    let mut values: [Option<String>; 11] = Default::default();
    for d in style_attr_decls(raw) {
        if let Some(idx) = ANIMATION_LONGHANDS.iter().position(|n| *n == d.prop) {
            values[idx] = Some(d.value);
        }
    }
    let mut vals: Vec<String> = Vec::with_capacity(11);
    for v in values {
        let Some(v) = v else {
            return String::new();
        };
        vals.push(v);
    }
    let first_lower = vals[0].trim().to_ascii_lowercase();
    if matches!(
        first_lower.as_str(),
        "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    ) && vals.iter().all(|v| v.trim().eq_ignore_ascii_case(&first_lower))
    {
        return first_lower;
    }
    if !vals[8].trim().eq_ignore_ascii_case("auto")
        || !vals[9].trim().eq_ignore_ascii_case("normal")
        || !vals[10].trim().eq_ignore_ascii_case("normal")
    {
        return String::new();
    }
    let mut lists: Vec<Vec<String>> = Vec::with_capacity(8);
    for v in &vals[..8] {
        let Some(parts) = zero_css_parser::values::split_top_level_commas(v.trim()) else {
            return String::new();
        };
        let items: Vec<String> = parts.iter().map(|p| p.trim().to_string()).collect();
        if items.is_empty() || items.iter().any(|p| p.is_empty()) {
            return String::new();
        }
        lists.push(items);
    }
    let n = lists[0].len();
    if lists.iter().any(|l| l.len() != n) {
        return String::new();
    }
    let mut layers = Vec::with_capacity(n);
    for i in 0..n {
        let name = &lists[0][i];
        let dur = &lists[1][i];
        let tf = &lists[2][i];
        let delay = &lists[3][i];
        let iter = &lists[4][i];
        let dir = &lists[5][i];
        let fill = &lists[6][i];
        let play = &lists[7][i];
        let mut parts: Vec<&str> = Vec::new();
        if !dur.eq_ignore_ascii_case("0s") {
            parts.push(dur);
        }
        if !tf.eq_ignore_ascii_case("ease") {
            parts.push(tf);
        }
        if !delay.eq_ignore_ascii_case("0s") {
            parts.push(delay);
        }
        if !iter.eq_ignore_ascii_case("1") {
            parts.push(iter);
        }
        if !dir.eq_ignore_ascii_case("normal") {
            parts.push(dir);
        }
        if !fill.eq_ignore_ascii_case("none") {
            parts.push(fill);
        }
        if !play.eq_ignore_ascii_case("running") {
            parts.push(play);
        }
        if !name.eq_ignore_ascii_case("none") {
            parts.push(name);
        }
        if parts.is_empty() {
            layers.push("none".to_string());
        } else {
            layers.push(parts.join(" "));
        }
    }
    layers.join(", ")
}

/// 刀 AR：animation-range 简写展开（css-scroll-animations-1 §animation-range
/// shim inline 通道）——[`zero_css_parser::values::parse_animation_range_shorthand`]
/// 单源解析 → start/end 两 longhand canonical 逗号段 JSON（段内侧别省略已在
/// 解析层施）。css-wide 关键字逐 longhand 透传（Cascading-4 §7.3）；非法值 →
/// 空串（shim 判空回落通用写路径整拒）；空值 → 两 longhand 一并清（R3211
/// 简写空值同约）。
/// https://drafts.csswg.org/css-scroll-animations-1/#animation-range
fn animation_range_shorthand_expand_json(value: &str) -> String {
    let value = value.trim();
    if matches!(
        value.to_ascii_lowercase().as_str(),
        "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    ) {
        return serde_json::to_string(&[
            ("animation-range-start".to_string(), value.to_string()),
            ("animation-range-end".to_string(), value.to_string()),
        ])
        .unwrap_or_default();
    }
    if value.is_empty() {
        return serde_json::to_string(&[
            ("animation-range-start".to_string(), String::new()),
            ("animation-range-end".to_string(), String::new()),
        ])
        .unwrap_or_default();
    }
    let Some((starts, ends)) = zero_css_parser::values::parse_animation_range_shorthand(value) else {
        return String::new();
    };
    serde_json::to_string(&[
        ("animation-range-start".to_string(), starts.join(", ")),
        ("animation-range-end".to_string(), ends.join(", ")),
    ])
    .unwrap_or_default()
}

/// 刀 AR：animation-range 简写读重组（[`animation_range_shorthand_expand_json`]
/// 对偶面）：从 style 声明串收集 start/end longhand 逐段 canonical
///（[`zero_css_parser::values::serialize_animation_range_shorthand`] zip 重组
/// ——同形塌缩/offset-only start 的 end 缺省省略 Chrome 实证规则）；raw
/// 简写形（attr 车道原文未经展开）兼容直解析。均缺 → 空串（shim 空值语义）。
fn animation_range_shorthand_reconstruct(raw: &str) -> String {
    let mut starts: Vec<String> = Vec::new();
    let mut ends: Vec<String> = Vec::new();
    let mut raw_shorthand: Option<String> = None;
    for d in style_attr_decls(raw) {
        match d.prop.as_str() {
            "animation-range-start" => {
                // 括号感知顶层逗号切分（calc()/min() 内逗号不破段）。
                starts = zero_css_parser::values::split_top_level_commas(&d.value)
                    .unwrap_or_default()
                    .iter()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "animation-range-end" => {
                ends = zero_css_parser::values::split_top_level_commas(&d.value)
                    .unwrap_or_default()
                    .iter()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "animation-range" => raw_shorthand = Some(d.value),
            _ => {}
        }
    }
    if starts.is_empty()
        && ends.is_empty()
        && let Some(v) = raw_shorthand
        && let Some((s, e)) = zero_css_parser::values::parse_animation_range_shorthand(&v)
    {
        return zero_css_parser::values::serialize_animation_range_shorthand(&s, &e);
    }
    if starts.is_empty() && ends.is_empty() {
        return String::new();
    }
    zero_css_parser::values::serialize_animation_range_shorthand(&starts, &ends)
}

// ── 刀 CS-1：corner 家族 inline 通道（css-borders-4 §corner-shaping）────────
// 写面：简写（corner-shape/edge shape 8/pair 16/corner mega）展开落 longhand
// canonical（specified 域——关键字保形、superellipse 数值 canonical、长度组前
// shape 组后、无 absolutize）；shape longhand 8 本名 self-pair canonical。
// 读面：longhand 重组简写 specified 串（corner-shape 4 角折叠、pair/mega 组
// 串化 + `0px round`→'normal' 塌缩）。corners（2025-08 更名废弃名）恒自清。
// 文法单源 [`zero_css_parser::values::parse_corner_*`]（本仓 corner 域）。

/// corner 物理 4 角 shape longhand（角序 TL,TR,BR,BL——border-radius 同序）。
const CORNER_SHAPE_LONGHANDS: [&str; 4] = [
    "corner-top-left-shape",
    "corner-top-right-shape",
    "corner-bottom-right-shape",
    "corner-bottom-left-shape",
];

/// corner 逻辑 4 角 shape longhand（horizontal-tb ltr 映射角序 TL,TR,BR,BL）。
const CORNER_LOGICAL_SHAPE_LONGHANDS: [&str; 4] = [
    "corner-start-start-shape",
    "corner-start-end-shape",
    "corner-end-end-shape",
    "corner-end-start-shape",
];

/// edge shape 简写 → (longhand, longhand)（物理 4 + 逻辑 4；语料 valid 页
/// test_corner_shape_shorthand 8 臂展开目标）。
fn corner_edge_shape_targets(prop: &str) -> Option<(&'static str, &'static str)> {
    match prop {
        "corner-top-shape" => Some(("corner-top-left-shape", "corner-top-right-shape")),
        "corner-right-shape" => Some(("corner-top-right-shape", "corner-bottom-right-shape")),
        "corner-bottom-shape" => Some(("corner-bottom-left-shape", "corner-bottom-right-shape")),
        "corner-left-shape" => Some(("corner-top-left-shape", "corner-bottom-left-shape")),
        "corner-block-start-shape" => Some(("corner-start-start-shape", "corner-start-end-shape")),
        "corner-block-end-shape" => Some(("corner-end-start-shape", "corner-end-end-shape")),
        "corner-inline-start-shape" => Some(("corner-start-start-shape", "corner-end-start-shape")),
        "corner-inline-end-shape" => Some(("corner-start-end-shape", "corner-end-end-shape")),
        _ => None,
    }
}

/// pair 简写 → (radius A, shape A, radius B, shape B, max_groups)。
/// 单角对 max_groups=1（禁 slash）、边对 2。物理 4 + 逻辑边 4 + 逻辑单角 4
///（逻辑单角语料未测，对称注册）。
fn corner_pair_targets(prop: &str) -> Option<(&'static str, &'static str, &'static str, &'static str, usize)> {
    const S: usize = 1;
    const D: usize = 2;
    match prop {
        "corner-top-left" => Some(("border-top-left-radius", "corner-top-left-shape", "", "", S)),
        "corner-top-right" => Some(("border-top-right-radius", "corner-top-right-shape", "", "", S)),
        "corner-bottom-right" => Some(("border-bottom-right-radius", "corner-bottom-right-shape", "", "", S)),
        "corner-bottom-left" => Some(("border-bottom-left-radius", "corner-bottom-left-shape", "", "", S)),
        "corner-start-start" => Some(("border-start-start-radius", "corner-start-start-shape", "", "", S)),
        "corner-start-end" => Some(("border-start-end-radius", "corner-start-end-shape", "", "", S)),
        "corner-end-start" => Some(("border-end-start-radius", "corner-end-start-shape", "", "", S)),
        "corner-end-end" => Some(("border-end-end-radius", "corner-end-end-shape", "", "", S)),
        "corner-top" => Some((
            "border-top-left-radius",
            "corner-top-left-shape",
            "border-top-right-radius",
            "corner-top-right-shape",
            D,
        )),
        "corner-right" => Some((
            "border-top-right-radius",
            "corner-top-right-shape",
            "border-bottom-right-radius",
            "corner-bottom-right-shape",
            D,
        )),
        "corner-bottom" => Some((
            "border-bottom-left-radius",
            "corner-bottom-left-shape",
            "border-bottom-right-radius",
            "corner-bottom-right-shape",
            D,
        )),
        "corner-left" => Some((
            "border-top-left-radius",
            "corner-top-left-shape",
            "border-bottom-left-radius",
            "corner-bottom-left-shape",
            D,
        )),
        "corner-block-start" => Some((
            "border-start-start-radius",
            "corner-start-start-shape",
            "border-start-end-radius",
            "corner-start-end-shape",
            D,
        )),
        "corner-block-end" => Some((
            "border-end-start-radius",
            "corner-end-start-shape",
            "border-end-end-radius",
            "corner-end-end-shape",
            D,
        )),
        "corner-inline-start" => Some((
            "border-start-start-radius",
            "corner-start-start-shape",
            "border-end-start-radius",
            "corner-end-start-shape",
            D,
        )),
        "corner-inline-end" => Some((
            "border-start-end-radius",
            "corner-start-end-shape",
            "border-end-end-radius",
            "corner-end-end-shape",
            D,
        )),
        _ => None,
    }
}

/// shape longhand 名判定（物理 4 + 逻辑 4）→ 角序 idx。
fn corner_shape_longhand_index(prop: &str) -> Option<usize> {
    CORNER_SHAPE_LONGHANDS
        .iter()
        .position(|n| *n == prop)
        .or_else(|| CORNER_LOGICAL_SHAPE_LONGHANDS.iter().position(|n| *n == prop))
}

fn corner_is_css_wide(value: &str) -> bool {
    matches!(
        value.to_ascii_lowercase().as_str(),
        "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    )
}

/// corner-shape 1-4 值 → 四角展开（1 值全同、2 值 [TL,TR] BR=TL BL=TR、3 值
/// BL=TR、4 值全序），逐 token canonical。
fn corner_shape_expanded4(value: &str) -> Option<[String; 4]> {
    let toks: Vec<&str> = value.split_ascii_whitespace().collect();
    if toks.is_empty() || toks.len() > 4 {
        return None;
    }
    let mut v: Vec<String> = Vec::with_capacity(4);
    for t in toks {
        v.push(zero_css_parser::values::canonical_corner_shape_token(t)?);
    }
    let [a, b, c] = [
        v[0].clone(),
        v.get(1).cloned().unwrap_or_else(|| v[0].clone()),
        v.get(2).cloned().unwrap_or_else(|| v[0].clone()),
    ];
    Some(match v.len() {
        1 => [a.clone(), a.clone(), a.clone(), a],
        2 => [a.clone(), b.clone(), a, b],
        3 => [a.clone(), b.clone(), c, b],
        4 => [a, b, c, v[3].clone()],
        _ => return None,
    })
}

/// corner 家族展开 JSON（shim inline 写面站）。Some(json)＝家族名已裁决；
/// None＝非家族名（站回落其他臂）；空串＝回落通用写路径（css-wide/longhand
/// 空值）；自清形 `[["名",""]]`＝invalid 兜底（validate 层首拒，双保险）。
fn corner_family_expand_json(prop: &str, value: &str) -> Option<String> {
    let lower = prop.to_ascii_lowercase();
    let value = value.trim();
    // corners：2025-08 更名 `corner`，废弃名全形拒收（含合法 corner 形——语料
    // corners-invalid 23F）。展开层自清兜底（validate 层恒 false 首拒）。
    if lower == "corners" {
        return Some(serde_json::to_string(&[(lower.clone(), String::new())]).unwrap_or_default());
    }
    let pairs_json = |pairs: Vec<(&str, String)>| -> String {
        serde_json::to_string(&pairs.into_iter().map(|(n, v)| (n.to_string(), v)).collect::<Vec<_>>())
            .unwrap_or_default()
    };
    // corner-shape 四角简写
    if lower == "corner-shape" {
        if value.is_empty() {
            return Some(pairs_json(
                CORNER_SHAPE_LONGHANDS.iter().map(|n| (*n, String::new())).collect(),
            ));
        }
        if corner_is_css_wide(value) {
            return Some(pairs_json(
                CORNER_SHAPE_LONGHANDS.iter().map(|n| (*n, value.to_string())).collect(),
            ));
        }
        // kc5r99 刀 α：random() 形让位 None（回调空串 shim 判空回落通用写路径
        // ——简写键原文落库，fold_decl_specified canonicalize_random_keys 折叠
        // explicit key；compute 期级联 4.7 替换站按 corner-shape 键求值，四角
        // sharing 同种子）。不走展开站：canonical_corner_shape_token 逐 token
        // 文法不认 random 叶 → 自清对（声明整丢，wptfyi-css k98 P10 inline 第
        // 三毒化点——validate/fold 双站放行后残余）；展开落 8 longhand 则键
        // 分裂（ua-corner-<longhand>-1 ≠ ua-corner-shape-1）破 §9.4.1 sharing。
        // https://drafts.csswg.org/css-values-5/#random-cascading
        if value.to_ascii_lowercase().contains("random(") {
            return None;
        }
        let Some(exp) = corner_shape_expanded4(value) else {
            return Some(pairs_json(vec![(lower.as_str(), String::new())]));
        };
        return Some(pairs_json(
            CORNER_SHAPE_LONGHANDS.iter().zip(exp).map(|(n, s)| (*n, s)).collect(),
        ));
    }
    // edge shape 简写 8（1 值两边同形）
    if let Some((l1, l2)) = corner_edge_shape_targets(&lower) {
        if value.is_empty() {
            return Some(pairs_json(vec![(l1, String::new()), (l2, String::new())]));
        }
        if corner_is_css_wide(value) {
            return Some(pairs_json(vec![(l1, value.to_string()), (l2, value.to_string())]));
        }
        let toks: Vec<&str> = value.split_ascii_whitespace().collect();
        let canon: Option<Vec<String>> = if toks.is_empty() || toks.len() > 2 {
            None
        } else {
            toks.iter()
                .map(|t| zero_css_parser::values::canonical_corner_shape_token(t))
                .collect()
        };
        let Some(c) = canon else {
            return Some(pairs_json(vec![(lower.as_str(), String::new())]));
        };
        let v2 = c.first().cloned().unwrap_or_default();
        return Some(pairs_json(vec![
            (l1, v2),
            (l2, c.into_iter().next_back().unwrap_or_default()),
        ]));
    }
    // pair 简写 16
    if let Some((ra, sa, rb, sb, max)) = corner_pair_targets(&lower) {
        if value.is_empty() {
            return Some(pairs_json(vec![
                (ra, String::new()),
                (sa, String::new()),
                (rb, String::new()),
                (sb, String::new()),
            ]));
        }
        if corner_is_css_wide(value) {
            return Some(pairs_json(vec![
                (ra, value.to_string()),
                (sa, value.to_string()),
                (rb, value.to_string()),
                (sb, value.to_string()),
            ]));
        }
        let Some(groups) = zero_css_parser::values::parse_corner_groups(value, max) else {
            return Some(pairs_json(vec![(lower.as_str(), String::new())]));
        };
        let to_decl = |g: &(Option<String>, String)| -> (String, String) {
            match g {
                // 'normal' 组 → radius 缺省 '0px' + shape 缺省 'round'（语料
                // corner-top-left valid 页 shorthand 面钉）
                (None, _) => ("0px".into(), "round".into()),
                (Some(r), s) => (r.clone(), s.clone()),
            }
        };
        let (r0, s0) = to_decl(&groups[0]);
        if max == 1 {
            return Some(pairs_json(vec![(ra, r0), (sa, s0)]));
        }
        // 1 组→两角镜像（css-borders-4 组缺省镜像惯例，同 border-radius；
        // 语料 corner-top valid 页 shorthand 面 '10px bevel'→两角同值锚）。
        let (r1, s1) = groups.get(1).map(to_decl).unwrap_or_else(|| (r0.clone(), s0.clone()));
        return Some(pairs_json(vec![(ra, r0), (sa, s0), (rb, r1), (sb, s1)]));
    }
    // corner mega（1-4 组角序 TL,TR,BR,BL）
    if lower == "corner" {
        let radii4 = [
            "border-top-left-radius",
            "border-top-right-radius",
            "border-bottom-right-radius",
            "border-bottom-left-radius",
        ];
        if value.is_empty() {
            return Some(pairs_json(
                CORNER_SHAPE_LONGHANDS
                    .iter()
                    .copied()
                    .zip(radii4)
                    .flat_map(|(s, r)| vec![(s, String::new()), (r, String::new())])
                    .collect(),
            ));
        }
        if corner_is_css_wide(value) {
            return Some(pairs_json(
                CORNER_SHAPE_LONGHANDS
                    .iter()
                    .copied()
                    .zip(radii4)
                    .flat_map(|(s, r)| vec![(s, value.to_string()), (r, value.to_string())])
                    .collect(),
            ));
        }
        let Some(groups) = zero_css_parser::values::parse_corner_groups(value, 4) else {
            return Some(pairs_json(vec![(lower.as_str(), String::new())]));
        };
        // 组→角镜像（border-radius 惯例 css-borders-4 §corner-shaping：
        // 1→[g0×4]、2→[g0,g1,g0,g1]、3→[g0,g1,g2,g1]、4 原序——语料
        // corner valid 页 :107-115 读面折叠与 computed 页 ：140-141 两锚）。
        let order: [usize; 4] = match groups.len() {
            1 => [0, 0, 0, 0],
            2 => [0, 1, 0, 1],
            3 => [0, 1, 2, 1],
            _ => [0, 1, 2, 3],
        };
        let mut pairs: Vec<(&str, String)> = Vec::new();
        // 角位=enumerate 序，组号=order[角位]——k 曾被同时当组号与角号（1 组时
        // 四次全写 corner 0，TR/BR/BL 永不写＝corner-computed 14F 根因）。
        for (corner, gi) in order.iter().enumerate() {
            let g = &groups[*gi];
            let (r, s) = match g {
                (None, _) => ("0px".to_string(), "round".to_string()),
                (Some(rv), sv) => (rv.clone(), sv.clone()),
            };
            pairs.push((radii4[corner], r));
            pairs.push((CORNER_SHAPE_LONGHANDS[corner], s));
        }
        return Some(pairs_json(pairs));
    }
    // shape longhand 8：self-pair canonical（css-wide/空值回落通用路径）
    if corner_shape_longhand_index(&lower).is_some() {
        if value.is_empty() || corner_is_css_wide(value) {
            return Some(String::new());
        }
        let Some(canonical) = zero_css_parser::values::parse_corner_shape_specified(value) else {
            return Some(serde_json::to_string(&[(lower, String::new())]).unwrap_or_default());
        };
        return Some(serde_json::to_string(&[(lower, canonical)]).unwrap_or_default());
    }
    None
}

/// corner 家族读重组（[`corner_family_expand_json`] 对偶面）：longhand 重组
/// 简写 specified 串。组塌缩规则：radius '0px' + shape 'round' → 'normal'
///（'normal' 展开存储形逆转）；shape 简写折叠同写面。Some("")＝家族名无
/// 完整声明（shim 空值语义）；None＝非家族名。
fn corner_family_reconstruct(raw: &str, prop: &str) -> Option<String> {
    let lower = prop.to_ascii_lowercase();
    if lower == "corners" {
        return Some(String::new());
    }
    if lower == "corner-shape"
        || corner_edge_shape_targets(&lower).is_some()
        || corner_pair_targets(&lower).is_some()
        || lower == "corner"
    {
        // 简写名：走重组；非家族 longhand 名 None 回落通用读
    } else {
        return None;
    }
    let decls = style_attr_decls(raw);
    let get = |name: &str| -> Option<String> { decls.iter().find(|d| d.prop == name).map(|d| d.value.clone()) };
    // 简写不可表达形：任一成员声明为 css-wide keyword → 空串（font 防逐出同型）
    // corner-shape：4 物理 shape 齐备折叠
    if lower == "corner-shape" {
        let [tl, tr, br, bl] = [
            get(CORNER_SHAPE_LONGHANDS[0])?,
            get(CORNER_SHAPE_LONGHANDS[1])?,
            get(CORNER_SHAPE_LONGHANDS[2])?,
            get(CORNER_SHAPE_LONGHANDS[3])?,
        ];
        if [&tl, &tr, &br, &bl].iter().any(|v| corner_is_css_wide(v)) {
            return Some(String::new());
        }
        return Some(crate::js_dom_bridge::computed_style::corner_shape_fold(
            &tl, &tr, &br, &bl,
        ));
    }
    // edge shape：2 longhand 等值塌缩单值
    if let Some((l1, l2)) = corner_edge_shape_targets(&lower) {
        let v1 = get(l1)?;
        let v2 = get(l2)?;
        if corner_is_css_wide(&v1) || corner_is_css_wide(&v2) {
            return Some(String::new());
        }
        return Some(if v1 == v2 { v1 } else { format!("{v1} {v2}") });
    }
    // pair / mega：组串化（'0px round'→'normal' 塌缩）
    let group_str = |r: Option<String>, s: Option<String>| -> Option<String> {
        let r = r?;
        let s = s?;
        if corner_is_css_wide(&r) || corner_is_css_wide(&s) {
            return None;
        }
        Some(if r == "0px" && s == "round" {
            "normal".into()
        } else {
            format!("{r} {s}")
        })
    };
    if let Some((ra, sa, rb, sb, _max)) = corner_pair_targets(&lower) {
        let g0 = group_str(get(ra), get(sa))?;
        if get(rb).is_none() && get(sb).is_none() {
            return Some(g0);
        }
        let g1 = group_str(get(rb), get(sb))?;
        // 两角等值→单组折叠（镜像展开回读最小化——语料 corner-top valid 页
        // 'normal' 读单组锚）
        return Some(if g0 == g1 { g0 } else { format!("{g0} / {g1}") });
    }
    // corner mega：角序 TL,TR,BR,BL 前缀重组 + 组折叠（4 同→1 / TL=BR&&TR=BL→2 /
    // TR=BL→3——镜像展开回读与语料 valid 页 :107 单组、:109 ABAB、:113 ABCB 三锚）
    let radii = [
        "border-top-left-radius",
        "border-top-right-radius",
        "border-bottom-right-radius",
        "border-bottom-left-radius",
    ];
    let mut parts: Vec<String> = Vec::new();
    for k in 0..4 {
        match group_str(get(radii[k]), get(CORNER_SHAPE_LONGHANDS[k])) {
            Some(g) => parts.push(g),
            None => break,
        }
    }
    if parts.is_empty() {
        return Some(String::new());
    }
    if parts.len() == 4 {
        let p = |i: usize| parts[i].as_str();
        if p(0) == p(1) && p(1) == p(2) && p(2) == p(3) {
            return Some(parts.remove(0));
        }
        if p(0) == p(2) && p(1) == p(3) {
            parts.truncate(2);
            return Some(parts.join(" / "));
        }
        if p(1) == p(3) {
            parts.truncate(3);
            return Some(parts.join(" / "));
        }
    }
    Some(parts.join(" / "))
}

/// 刀 N 三期：font 简写 inline specified 读重组（css-fonts-4 §font-prop
/// serialization 面——shorthand getter 串化）。写面原文落库单点不变（
/// raw `font:` 声明 + 旁路 longhand 覆写声明共存），本函数从 style
/// attribute 原文域整体裁决：
/// - system font 关键字（caption 族）与整条 CSS-wide keyword 声明原样回显
///   （specified 面保留关键字形态，Blink 同形）。
/// - 位解析走 style-system [`zero_style_system::parse_font_shorthand_parts`]
///   文法单源（刀 N 三期抽出——与 expand_font 展开判定同源）。
/// - 旁路 longhand 覆写合并（core 位替换；`font-variant` 简写覆写按位
///   解释）；CSS-wide keyword 落在任一 core 覆写 → 空串（specified 面防逐出）。
/// - 防逐出门（简写不可表达 → 空串）：reset 长手非初始（size-adjust/
///   kerning/ligatures/position/numeric/alternates/east-asian/feature-settings/
///   variation-settings/language-override/optical-sizing/emoji/synthesis）、
///   variant 位超 CSS2 子集（仅 normal|small-caps 可串化）、stretch 位
///   非关键字（% 形简写位不收——css-fonts-4 §font-width-prop）。
/// - canonical 序 = style variant-caps weight stretch size [/ lh] family
///   （normal 位省略；非 normal lh 用 ` / ` 间隔——font-valid.html canonical
///   面驱动；序列化顺序与 [font_shorthand_to_css] computed 面一致）。
///
/// 非 font 名由调用方分派；无 `font` 声明 / 文法 invalid / 防逐出命中 →
/// 空串（shim 判空按 spec 空值语义直返）。
/// <https://drafts.csswg.org/css-fonts-4/#font-prop>
pub(crate) fn font_shorthand_reconstruct_from_style(raw: &str) -> String {
    // 1. 声明串解析（`n: v; n2: v2` attr 原文域；名 lowercase 兜底未归一源形；
    //    值剥 `!important`（priority 不参与位模型）；last-wins（R3213 同口径）。
    //    刀 N 三期 b2：段序仲裁——attr 串序即声明序，font 之后的覆写才生效
    //    （CSSOM 简写 set 复位子属性：font 前的旧长手声明被简写覆写屏蔽；
    //    font 之后的长手覆写合法获胜）。驱动：test_font_family_parsing.html
    //    102F——fontFamily setter 先行落库的旧 font-family 覆盖简写位。
    let mut font_value: Option<String> = None;
    let mut font_idx: usize = usize::MAX;
    let mut overrides: Vec<(String, String, usize)> = Vec::new();
    for (idx, seg) in raw.split(';').enumerate() {
        let seg = seg.trim();
        if seg.is_empty() {
            continue;
        }
        let Some((name, val)) = seg.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        if name.is_empty() {
            continue;
        }
        let (core, _) = split_priority(val.trim());
        if name == "font" {
            font_value = Some(core);
            font_idx = idx;
        } else {
            overrides.push((name, core, idx));
        }
    }
    let Some(font_value) = font_value else {
        return String::new();
    };
    let lower = font_value.to_ascii_lowercase();
    // system font 关键字：原样回显。
    const SYSTEM_FONTS: [&str; 6] = ["caption", "icon", "menu", "message-box", "small-caption", "status-bar"];
    if SYSTEM_FONTS.contains(&lower.as_str()) {
        return font_value;
    }
    // 整条 CSS-wide keyword 声明：原样回显（cssom-1 §serialize 惯例）。
    if matches!(
        lower.as_str(),
        "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "default"
    ) {
        return font_value;
    }
    // 2. 位解析（style-system 文法单源）。
    let mut bits = match zero_style_system::parse_font_shorthand_parts(&font_value) {
        Some(bits) => bits,
        None => return String::new(),
    };
    // 3. 旁路覆写合并 + 防逐出门（仅 font 声明之后的段参与；段序仲裁见 1）。
    let mut ligatures_nonnormal = false;
    for (name, value, idx) in &overrides {
        if *idx <= font_idx {
            continue;
        }
        let vl = value.to_ascii_lowercase();
        // CSS-wide keyword 落任一覆写 → specified 面不可串化（css-cascade-5
        // §css-wide-keywords：shorthand getter 无关键字整体形可表达）。
        if matches!(
            vl.as_str(),
            "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "default"
        ) {
            return String::new();
        }
        match name.as_str() {
            // core 位替换（verbatim declared 文本）。
            "font-style" => bits.style = value.clone(),
            "font-weight" => bits.weight = value.clone(),
            "font-size" => bits.size = value.clone(),
            "line-height" => bits.line_height = value.clone(),
            "font-family" => bits.family = value.clone(),
            "font-variant-caps" => bits.variant_caps = Some(value.clone()),
            "font-stretch" => bits.stretch = Some(value.clone()),
            // `font-variant` 简写覆写按位解释（css-fonts-4 §font-variant-prop）：
            // normal = 全 normal；none = ligatures none；单 token caps 位 →
            // variant 位；其余复合形态简写不可表达 → 空串。
            "font-variant" => {
                if vl == "none" {
                    ligatures_nonnormal = true;
                } else if vl != "normal" {
                    let caps_table = [
                        "small-caps",
                        "all-small-caps",
                        "petite-caps",
                        "all-petite-caps",
                        "unicase",
                        "titling-caps",
                    ];
                    if !caps_table.contains(&vl.as_str()) {
                        return String::new();
                    }
                    bits.variant_caps = Some(value.clone());
                }
            }
            // reset 长手非初始 → 防逐出（css-fonts-4 §font-prop serialization：
            // 简写不可表达的长手值阻止 shorthand getter 串化）。
            "font-size-adjust" if vl != "none" => return String::new(),
            "font-kerning" if vl != "auto" => return String::new(),
            "font-variant-ligatures" if vl != "normal" => return String::new(),
            "font-variant-position"
            | "font-variant-numeric"
            | "font-variant-alternates"
            | "font-variant-east-asian"
            | "font-variant-emoji"
            | "font-feature-settings"
            | "font-variation-settings"
            | "font-language-override"
            | "font-synthesis"
            | "font-synthesis-weight"
            | "font-synthesis-style"
            | "font-synthesis-small-caps"
            | "font-synthesis-position"
                if vl != "normal" && vl != "auto" =>
            {
                return String::new();
            }
            "font-optical-sizing" if vl != "auto" => return String::new(),
            _ => {}
        }
    }
    if ligatures_nonnormal {
        return String::new();
    }
    // 4. 位门：variant 位 CSS2 子集（css-fonts-4 §font-prop <font-variant-css21>）
    //    与 stretch 位关键字（九关键字；% 形不可串化）。
    if let Some(caps) = &bits.variant_caps
        && !matches!(caps.to_ascii_lowercase().as_str(), "normal" | "small-caps")
    {
        return String::new();
    }
    if let Some(stretch) = &bits.stretch
        && !matches!(
            stretch.to_ascii_lowercase().as_str(),
            "normal"
                | "ultra-condensed"
                | "extra-condensed"
                | "condensed"
                | "semi-condensed"
                | "semi-expanded"
                | "expanded"
                | "extra-expanded"
                | "ultra-expanded"
        )
    {
        return String::new();
    }
    // 5. canonical 组合（normal 位省略；declared 原文 verbatim）。
    let mut parts: Vec<String> = Vec::new();
    if bits.style != "normal" {
        parts.push(bits.style);
    }
    if let Some(caps) = &bits.variant_caps
        && caps != "normal"
    {
        parts.push(caps.clone());
    }
    if bits.weight != "normal" {
        parts.push(bits.weight);
    }
    if let Some(stretch) = &bits.stretch
        && stretch != "normal"
    {
        parts.push(stretch.clone());
    }
    if bits.line_height != "normal" {
        parts.push(format!("{} / {}", bits.size, bits.line_height));
    } else {
        parts.push(bits.size);
    }
    parts.push(bits.family);
    parts.join(" ")
}

/// 三维段联合重组：逐维 top-level 逗号拆段、段数全等才联合；段结构（Plain /
/// repeat head+循环长）逐段一致；单段形初始分量省略（style none / color
/// currentcolor / width medium——其余全省时保 width 锚，语料 valid 页钉）。
fn gap_rule_triple_reconstruct(w: &str, s: &str, c: &str) -> Option<String> {
    let ws = zero_css_parser::values::split_top_level_commas(w)?;
    let ss = zero_css_parser::values::split_top_level_commas(s)?;
    let cs = zero_css_parser::values::split_top_level_commas(c)?;
    if ws.len() != ss.len() || ws.len() != cs.len() {
        return None;
    }
    // 文法校验（style attribute 长手声明未过写面校验门——垃圾联合拒收）。
    if zero_css_parser::values::parse_rule_width_list(w).is_none()
        || zero_css_parser::values::parse_rule_style_list(s).is_none()
        || zero_css_parser::values::parse_rule_color_list(c).is_none()
    {
        return None;
    }
    let items: Option<Vec<String>> = (0..ws.len())
        .map(|i| gap_rule_joint_item(ws[i], ss[i], cs[i]))
        .collect();
    Some(items?.join(", "))
}

/// repeat 段拆解（head 小写 + 循环体 top-level 逗号列表）；非 repeat 形 → None。
fn gap_rule_repeat_parts(t: &str) -> Option<(String, Vec<&str>)> {
    let lower = t.to_ascii_lowercase();
    if !(lower.starts_with("repeat(") && lower.ends_with(')')) {
        return None;
    }
    let inner = &t[7..t.len() - 1];
    let (head, body) = inner.split_once(',')?;
    Some((
        head.trim().to_ascii_lowercase(),
        zero_css_parser::values::split_top_level_commas(body)?,
    ))
}

/// 段联合：repeat 段三维 head/循环长一致才逐位联合；Plain 段单点联合。
fn gap_rule_joint_item(w: &str, s: &str, c: &str) -> Option<String> {
    if gap_rule_repeat_parts(w).is_some() || gap_rule_repeat_parts(s).is_some() || gap_rule_repeat_parts(c).is_some() {
        let (wh, wb) = gap_rule_repeat_parts(w)?;
        let (sh, sb) = gap_rule_repeat_parts(s)?;
        let (ch, cb) = gap_rule_repeat_parts(c)?;
        if wh != sh || wh != ch || wb.len() != sb.len() || wb.len() != cb.len() {
            return None;
        }
        let items: Option<Vec<String>> = (0..wb.len())
            .map(|k| gap_rule_joint_tokens(wb[k], sb[k], cb[k]))
            .collect();
        return Some(format!("repeat({}, {})", wh, items?.join(", ")));
    }
    gap_rule_joint_tokens(w.trim(), s.trim(), c.trim())
}

/// 单点联合（初始分量省略；全省保 width 锚——`currentcolor none medium`→
/// `medium`，语料 valid 页钉）。
fn gap_rule_joint_tokens(w: &str, s: &str, c: &str) -> Option<String> {
    let style_initial = s.eq_ignore_ascii_case("none");
    let color_initial = c.eq_ignore_ascii_case("currentcolor");
    let width_initial = w.eq_ignore_ascii_case("medium");
    let mut tokens: Vec<&str> = Vec::with_capacity(3);
    if !width_initial || (style_initial && color_initial) {
        tokens.push(w);
    }
    if !style_initial {
        tokens.push(s);
    }
    if !color_initial {
        tokens.push(c);
    }
    if tokens.is_empty() {
        return None;
    }
    Some(tokens.join(" "))
}

// ── `style` getter：返 owner 元素的 CSSStyleDeclaration（缓存保身份）──

/// `style` getter（spec `dom-element-style`）：返 owner 元素的 CSSStyleDeclaration（缓存保身份）。
pub(super) fn native_style_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let ffi = encode_node_id(id);
    // 缓存命中 → 同对象（spec `el.style === el.style`）。
    if let Some(cached) = cached_style(scope, ffi) {
        rv.set(cached.into());
        return;
    }
    let Some(tmpl) = style_template_local(scope) else {
        return;
    };
    let Some(obj) = tmpl.new_instance(scope) else {
        return;
    };
    let ptr = ffi as usize as *mut std::ffi::c_void;
    let external = v8::External::new(scope, ptr);
    let _ = obj.set_internal_field(0, external.into());
    cache_style(scope, ffi, obj);
    rv.set(obj.into());
}

// ── 刀 TS：transition 简写族 CSSOM 车道（写面展开落 longhand + 读面 canonical 重组）──

/// transition 简写所控 longhand 名单（css-transitions-1 §transition-property-property /
/// §transition-duration-property / §transition-timing-function-property /
/// §transition-delay-property + css-transitions-2 §transition-behavior-property）。
const TRANSITION_LONGHANDS: [&str; 5] = [
    "transition-property",
    "transition-duration",
    "transition-timing-function",
    "transition-delay",
    "transition-behavior",
];

/// css-wide keyword 判定（CSS Cascading-4 §7.3；本文件局部面用）。
fn ts_is_css_wide_keyword(value: &str) -> bool {
    matches!(
        value.to_ascii_lowercase().as_str(),
        "inherit" | "initial" | "unset" | "revert" | "revert-layer"
    )
}

/// transition 简写展开落 longhand（style-system `expand_shorthands` 单源，同
/// [`gap_rule_expand_decls`] 形态）。展开空（`asdf display` 类非法形 / 重复
/// 组件）→ `None`，调用方声明忽略（spec setProperty 语义）。
fn ts_expand_decls(val: &str, important: bool) -> Option<Vec<StyleDecl>> {
    let expanded =
        zero_style_system::expand_shorthands(&[("transition".to_string(), val.to_string(), important, (0, 0, 0))]);
    if expanded.is_empty() {
        return None;
    }
    Some(
        expanded
            .into_iter()
            .map(|(p, v, imp, _)| StyleDecl {
                prop: p,
                value: v,
                important: imp,
            })
            .collect(),
    )
}

/// 顶层逗号切分（paren-aware：cubic-bezier(...)/steps(...) 内部逗号保持一体；
/// transition.rs 同款本地面）。k38400：background_cssom 读面层化列表同源复用。
pub(crate) fn ts_split_layers(s: &str) -> Vec<String> {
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

fn ts_gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { ts_gcd(b, a % b) }
}

/// transition 简写 canonical 重组（css-transitions-1 §serializing-shorthand-values）：
/// 每层 `<property> <duration> <timing> <delay> <behavior>`，等于初值的组件省略；
/// 例外——delay 非零时 duration 即使 0s 也强制输出（消歧两个 `<time>` 位）；
/// property 初值 `all` 同样省略，但当层全初值时保留（重组非空底座，"all"
/// /"all, all" 形不减——WPT transition-valid 期望串锚定："1s"→"1s" 非
/// "all 1s"、"all 1s"→"1s"）。
/// 五 longhand 全等 css-wide keyword（简写 inherit 等展开存储形）→ 原样回。
fn ts_serialize_from_longhands(props: &[StyleDecl]) -> Option<String> {
    let get = |name: &str| {
        props
            .iter()
            .find(|d| d.prop == name)
            .map(|d| d.value.trim().to_string())
    };
    if TRANSITION_LONGHANDS.iter().all(|n| get(n).is_none()) {
        return None;
    }
    let p = get("transition-property").unwrap_or_else(|| "all".into());
    let d = get("transition-duration").unwrap_or_else(|| "0s".into());
    let t = get("transition-timing-function").unwrap_or_else(|| "ease".into());
    let de = get("transition-delay").unwrap_or_else(|| "0s".into());
    let b = get("transition-behavior").unwrap_or_else(|| "normal".into());
    let first = p.clone();
    if [d.as_str(), t.as_str(), de.as_str(), b.as_str()]
        .iter()
        .all(|v| *v == first.as_str())
        && ts_is_css_wide_keyword(&first)
    {
        return Some(first);
    }
    let (pl, dl, tl, del, bl) = (
        ts_split_layers(&p),
        ts_split_layers(&d),
        ts_split_layers(&t),
        ts_split_layers(&de),
        ts_split_layers(&b),
    );
    // 逐层序列化：下标按各名单长度取模环绕（spec 列表 LCM 展开的最小实现——
    // 各名单等长（简写展开形）时即逐层直取）。
    let mut n = 1usize;
    for len in [pl.len(), dl.len(), tl.len(), del.len(), bl.len()] {
        n = n / ts_gcd(n, len) * len;
    }
    let layers = (0..n)
        .map(|i| {
            let pi = &pl[i % pl.len()];
            let di = &dl[i % dl.len()];
            let ti = &tl[i % tl.len()];
            let dei = &del[i % del.len()];
            let bi = &bl[i % bl.len()];
            let pi_init = pi.eq_ignore_ascii_case("all");
            let di_init = di.eq_ignore_ascii_case("0s");
            let ti_init = ti.eq_ignore_ascii_case("ease");
            let dei_init = dei.eq_ignore_ascii_case("0s");
            let bi_init = bi.eq_ignore_ascii_case("normal");
            // 初值组件一律省略（css-transitions-1 §serializing-shorthand-values；
            // WPT transition-valid 实测 "all 1s"→"1s"、"1s -3s"→"1s -3s"）：property
            // 初值 all 同省，唯全层皆初值时保留 all——空串不是合法 <single-transition>。
            if pi_init && di_init && ti_init && dei_init && bi_init {
                return pi.clone();
            }
            let mut parts: Vec<&str> = Vec::with_capacity(5);
            if !pi_init {
                parts.push(pi.as_str());
            }
            if !di_init || !dei_init {
                // duration 非初值，或 delay 非初值时强制输出（两位 <time> 消歧）
                parts.push(di.as_str());
            }
            if !ti_init {
                parts.push(ti.as_str());
            }
            if !dei_init {
                parts.push(dei.as_str());
            }
            if !bi_init {
                parts.push(bi.as_str());
            }
            parts.join(" ")
        })
        .collect::<Vec<_>>()
        .join(", ");
    Some(layers)
}

/// transition 简写族读面派生：简写名 → canonical 重组（raw 存储形优先展开同形，
/// css-wide keyword 原样）；longhand 名 → 直查优先，本名落空且简写声明在时按
/// 层序展开提取（spec：简写置后遮蔽 longhand，longhand 置后直查命中）。非本族
/// 名 → `None` 调用方走通用臂。
fn ts_family_value(props: &[StyleDecl], prop: &str) -> Option<String> {
    let raw = props.iter().find(|d| d.prop == "transition");
    if prop == "transition" {
        if let Some(raw) = raw {
            if ts_is_css_wide_keyword(raw.value.trim()) {
                return Some(raw.value.clone());
            }
            // inline attr 车道（parse_style）raw 简写存储形 → 展开 canonical 重组
            //（与 CSSOM 展开存储车道读回同形；attr 车道引擎侧级联展开不受此影响）。
            let expanded = ts_expand_decls(raw.value.trim(), false)?;
            return ts_serialize_from_longhands(&expanded);
        }
        return ts_serialize_from_longhands(props);
    }
    let idx = TRANSITION_LONGHANDS.iter().position(|&n| n == prop)?;
    if let Some(found) = props.iter().find(|d| d.prop == prop) {
        return Some(found.value.clone());
    }
    // longhand 直查落空 → raw 简写声明遮蔽展开按层提取。
    let raw = raw?;
    let expanded = ts_expand_decls(raw.value.trim(), false)?;
    expanded.get(idx).map(|d| d.value.clone())
}

/// transition 简写家族 shim inline 通道展开（cssom-1 §dom-cssstyledeclaration-
/// setproperty 简写语义 + css-transitions-1 §transition-shorthand-property，
/// [`gap_rule_shorthand_expand_json`] 站同约定：空串 = 非家族回落通用写路径）。
/// - 空值 → 名单 longhand 逐名清声明（R3211 remove 语义，gap 站同形 JSON）；
/// - 非法形（[`ts_expand_decls`] 空，"asdf display" 类）→ `[["transition",""]]`
///   自清形——简写键本车道不落声明位（展开臂先清后落），清键即无残留，净效果
///   ＝ spec 声明忽略（invalid set 留原声明不动：单声明位净空两形态等价）；
/// - 合法 → (名, canonical 值) 名单 longhand JSON（shim 逐名落库，简写键清除）。
///
/// 宿主回调 `__zw_style_shorthand_expand`（callbacks.rs 站）经
/// [`gap_rule_shorthand_expand_json`] 分派消费。
pub(crate) fn transition_shorthand_expand_json(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        let pairs: Vec<(String, &str)> = TRANSITION_LONGHANDS.iter().map(|n| ((*n).to_string(), "")).collect();
        return serde_json::to_string(&pairs).unwrap_or_default();
    }
    if let Some(decls) = ts_expand_decls(value, false) {
        let pairs: Vec<(String, String)> = decls.into_iter().map(|d| (d.prop, d.value)).collect();
        return serde_json::to_string(&pairs).unwrap_or_default();
    }
    serde_json::to_string(&[("transition".to_string(), "")]).unwrap_or_default()
}

/// flex 简写 inline 通道展开（[`transition_shorthand_expand_json`] 同型）：
/// `none | auto | initial | [ <'flex-grow'> <'flex-shrink'>? || <'flex-basis'> ]`
/// 展开落三长手 JSON 对。空值 = 名单清声明（remove 语义）；非法形（expand_flex
/// 返回空——k212 三值形逐分量文法门拒收）→ `flex:""` 清键，不走 shim 兜底
/// 通用写路径（原文落库会产垃圾 flex 声明）。文法单源 style-system
/// `expand_shorthands`（expand_flex）。
/// https://drafts.csswg.org/css-flexbox-1/#flex-property
fn flex_shorthand_expand_json(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        let pairs: Vec<(String, &str)> = ["flex-grow", "flex-shrink", "flex-basis"]
            .iter()
            .map(|n| ((*n).to_string(), ""))
            .collect();
        return serde_json::to_string(&pairs).unwrap_or_default();
    }
    let expanded = zero_style_system::expand_shorthands(&[("flex".to_string(), value.to_string(), false, (0, 0, 0))]);
    if expanded.is_empty() {
        return serde_json::to_string(&[("flex".to_string(), "")]).unwrap_or_default();
    }
    let pairs: Vec<(String, String)> = expanded.into_iter().map(|(p, v, _, _)| (p, v)).collect();
    serde_json::to_string(&pairs).unwrap_or_default()
}

/// flex-basis 写面文法门＋canonical（k38444，shim `__zw_flex_basis_normalize_decl`
/// 委托宿主——grid `__zw_grid_normalize_decl` 臂同型）：css-flexbox-1 §7.2
/// `<'flex-basis'> = content | <'width'>` 文法单源
/// [`zero_style_system::parse_flex_basis`]（含 css-sizing-4 §5.2 `stretch(<lp>)`
/// 函数式）。返回约定（shim 臂消费）：非法 → `"null"`（赋值忽略保留原值，
/// T47 DF-3 同语义——flex-basis-invalid `none`/`-1px`/`3px 4%` 5 钉 +
/// stretch/fit-content 函数式非法内参 3+3 钉）；合法 → canonical 文本——裸零
/// 数字面 → `"0px"`（css-values-4 §serializing-lengths，k38443 原臂语义收编
/// 单源）、CSS-wide keyword 小写回显（shim `_zwNormalizeDeclValue` ① 同口径）、
/// var() 保形（声明值替换在级联期，写面不裁内参文法）、其余保形 echo。
/// 纯函数，无 DOM 状态。
/// https://drafts.csswg.org/css-flexbox-1/#flex-basis-property
pub(crate) fn flex_basis_normalize_decl(value: &str) -> String {
    let t = value.trim();
    let lower = t.to_ascii_lowercase();
    // CSS-wide keyword 全属性合法（ASCII 小写回显）。
    if matches!(
        lower.as_str(),
        "inherit" | "initial" | "unset" | "revert" | "revert-layer"
    ) {
        return lower;
    }
    // var() 替换函数原文保形。
    if lower.starts_with("var(") {
        return t.to_string();
    }
    // 裸零数字面 canonical "0px"（k38443 原臂语义：十进制数字面且数值 0——
    // '0'/'0.0'/'-0'/'+0'/'0e2' 归一；hex 字面 CSS 非法不误归）。
    // https://drafts.csswg.org/css-values-4/#serializing-lengths
    if is_unitless_zero_number_literal(t) {
        return "0px".to_string();
    }
    // css-values-5 §8 calc-size()：flex-basis 是尺寸文法槽且支持 calc-size
    // （apply 层 apply_calc_size_definite / calc_size_slot_capture 已消费）。写面
    // 文法门与 validate_decl_value 共用 calc_size_decl_supports_verdict 单源，
    // 合法 calc-size 保形放行，非法 calc-size 形态拒收（calc-size-parsing invalid
    // 与 calc-size-flex-basis on-row/column 钉面）。
    // https://drafts.csswg.org/css-values-5/#calc-size
    if let Some(verdict) = zero_style_system::calc_size_decl_supports_verdict("flex-basis", t) {
        return if verdict { t.to_string() } else { "null".to_string() };
    }
    if zero_style_system::parse_flex_basis(t).is_none() {
        return "null".to_string();
    }
    t.to_string()
}

/// 十进制数字面判定（k38443 shim 臂正则 `/^[+-]?[0-9.]*[0-9]([eE][+-]?[0-9]+)?$/`
/// 的 Rust 侧镜像——尾数字、指数带符可选、全串数字/点/符）：供
/// [`flex_basis_normalize_decl`] 裸零归一接受面用，`f64` 解析在调用方补
///（排除 char 类内假阳性已由 parse 精确判零收口）。
fn is_unitless_zero_number_literal(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = usize::from(matches!(b.first(), Some(b'+') | Some(b'-')));
    let mut last_was_digit = false;
    while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
        last_was_digit = b[i].is_ascii_digit();
        i += 1;
    }
    if !last_was_digit {
        return false;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if matches!(b.get(i), Some(b'+') | Some(b'-')) {
            i += 1;
        }
        let mut exp_digit = false;
        while i < b.len() && b[i].is_ascii_digit() {
            exp_digit = true;
            i += 1;
        }
        if !exp_digit {
            return false;
        }
    }
    i == b.len() && s.parse::<f64>() == Ok(0.0)
}

/// flex-flow 简写 inline 通道展开（[`flex_shorthand_expand_json`] 同型＋
/// [`text_wrap_shorthand_expand_json`] css-wide/var() gate 同门）：§5.3
/// `<'flex-direction'> || <'flex-wrap'>` 展开落双长手 JSON 对（wrap 分量
/// 最短形——balance 蕴含 wrap、初值省略，k38416）。空值 = 双长手清声明
///（remove 语义）；css-wide/var() 让位返空串（简写名 raw 存储，级联
/// resolve 臂解析——Chromium `style.flexFlow='inherit'` 原文落键同形）；
/// 非法值 → `flex-flow:""` 清键（长手不动，不走 shim 兜底通用写路径）。
/// 文法单源 style-system `expand_shorthands`（parse_flex_flow）。
/// https://drafts.csswg.org/css-flexbox-2/#flex-flow-property
fn flex_flow_shorthand_expand_json(value: &str) -> String {
    let v = value.trim();
    if v.is_empty() {
        let pairs: Vec<(String, &str)> = ["flex-direction", "flex-wrap"]
            .iter()
            .map(|n| ((*n).to_string(), ""))
            .collect();
        return serde_json::to_string(&pairs).unwrap_or_default();
    }
    if v.contains("var(")
        || ["inherit", "initial", "unset", "revert", "revert-layer"]
            .iter()
            .any(|k| v.eq_ignore_ascii_case(k))
    {
        return String::new();
    }
    let expanded = zero_style_system::expand_shorthands(&[("flex-flow".to_string(), v.to_string(), false, (0, 0, 0))]);
    if expanded.is_empty() {
        return serde_json::to_string(&[("flex-flow".to_string(), String::new())]).unwrap_or_default();
    }
    let pairs: Vec<(String, String)> = expanded.into_iter().map(|(p, v, _, _)| (p, v)).collect();
    serde_json::to_string(&pairs).unwrap_or_default()
}

// ── 刀 MK：mask 简写 inline 通道（css-masking-1 §3.10）────────────────

/// mask 简写 8 列表长手（层化逗号列表；读面重组名单——style-system
/// `expand_mask` 文法单源的投影子集）。
const MASK_FAMILY_LONGHANDS: [&str; 8] = [
    "mask-image",
    "mask-position",
    "mask-size",
    "mask-repeat",
    "mask-origin",
    "mask-clip",
    "mask-composite",
    "mask-mode",
];

/// mask 声明 reset 名单全量（css-masking-1 §3.10：8 列表长手 + mask-border
/// 五件套初值；写面 retain/清名单，与 style-system 投影名单同形）。
const MASK_RESET_LONGHANDS: [&str; 13] = [
    "mask-image",
    "mask-position",
    "mask-size",
    "mask-repeat",
    "mask-origin",
    "mask-clip",
    "mask-composite",
    "mask-mode",
    "mask-border-source",
    "mask-border-slice",
    "mask-border-width",
    "mask-border-outset",
    "mask-border-repeat",
];

/// mask 简写展开落 longhand（style-system `expand_shorthands` 单源，同
/// [`ts_expand_decls`] 形）。非法形（`add intersect` 双 composite 类）→ None。
fn mask_expand_decls(val: &str, important: bool) -> Option<Vec<StyleDecl>> {
    let expanded = zero_style_system::expand_shorthands(&[("mask".to_string(), val.to_string(), important, (0, 0, 0))]);
    if expanded.is_empty() {
        return None;
    }
    Some(
        expanded
            .into_iter()
            .map(|(p, v, imp, _)| StyleDecl {
                prop: p,
                value: v,
                important: imp,
            })
            .collect(),
    )
}

/// mask 简写 canonical 重组（css-masking-1 §3.10 serializing，语料
/// mask-valid.sub.html 期望串锚定）。每层槽序 `image position [/ size] repeat
/// origin [clip|no-clip] composite mode`，初值组件省略（image none /
/// position `0% 0%` / size auto / repeat repeat / composite add / mode
/// match-source）；origin==clip 折叠单写（`stroke-box stroke-box` →
/// `stroke-box`）；双盒异值恒双写（`border-box content-box` 折叠单写会令
/// 重解析把 origin 折到 clip 位——有损，语料钉）；clip `no-clip` 单写
/// （origin 初值省略，`border-box no-clip` → `no-clip`——`no-clip` 不触发
/// 单盒 origin+clip 同置语义，回读无损）；层全初值 → `none`（空串非合法
/// `<mask-layer>`）。8 列表长手全等 css-wide keyword（简写 inherit 展开
/// 存储形）→ 原样回。
fn mask_serialize_from_longhands(props: &[StyleDecl]) -> Option<String> {
    let get = |name: &str| {
        props
            .iter()
            .find(|d| d.prop == name)
            .map(|d| d.value.trim().to_string())
    };
    if MASK_FAMILY_LONGHANDS.iter().all(|n| get(n).is_none()) {
        return None;
    }
    let image = get("mask-image").unwrap_or_else(|| "none".into());
    let position = get("mask-position").unwrap_or_else(|| "0% 0%".into());
    let size = get("mask-size").unwrap_or_else(|| "auto".into());
    let repeat = get("mask-repeat").unwrap_or_else(|| "repeat".into());
    let origin = get("mask-origin").unwrap_or_else(|| "border-box".into());
    let clip = get("mask-clip").unwrap_or_else(|| "border-box".into());
    let composite = get("mask-composite").unwrap_or_else(|| "add".into());
    let mode = get("mask-mode").unwrap_or_else(|| "match-source".into());
    let first = image.clone();
    if [
        position.as_str(),
        size.as_str(),
        repeat.as_str(),
        origin.as_str(),
        clip.as_str(),
        composite.as_str(),
        mode.as_str(),
    ]
    .iter()
    .all(|v| *v == first.as_str())
        && ts_is_css_wide_keyword(&first)
    {
        return Some(first);
    }
    let (il, pl, sl, rl, ol, cl, ml, col) = (
        ts_split_layers(&image),
        ts_split_layers(&position),
        ts_split_layers(&size),
        ts_split_layers(&repeat),
        ts_split_layers(&origin),
        ts_split_layers(&clip),
        ts_split_layers(&mode),
        ts_split_layers(&composite),
    );
    // 逐层序列化：下标按各名单长度取模环绕（spec 列表 LCM 展开的最小实现，
    // ts_serialize_from_longhands 同型——展开存储形各名单等长时即逐层直取）。
    let mut n = 1usize;
    for len in [
        il.len(),
        pl.len(),
        sl.len(),
        rl.len(),
        ol.len(),
        cl.len(),
        ml.len(),
        col.len(),
    ] {
        n = n / ts_gcd(n, len) * len;
    }
    let layers = (0..n)
        .map(|i| {
            let img = &il[i % il.len()];
            let pos = &pl[i % pl.len()];
            let sz = &sl[i % sl.len()];
            let rep = &rl[i % rl.len()];
            let ori = &ol[i % ol.len()];
            let clp = &cl[i % cl.len()];
            let md = &ml[i % ml.len()];
            let cmp = &col[i % col.len()];
            let mut parts: Vec<&str> = Vec::with_capacity(8);
            if !img.eq_ignore_ascii_case("none") {
                parts.push(img.as_str());
            }
            let pos_init = pos.eq_ignore_ascii_case("0% 0%");
            let size_init = sz.eq_ignore_ascii_case("auto");
            // size 位附 position（文法 `position [/ size]` 无裸 size 位——size
            // 非初值时 position 即使初值也强制输出锚定 `/` 结构）。
            let pos_sz = if size_init {
                pos.clone()
            } else {
                format!("{pos} / {sz}")
            };
            if !pos_init || !size_init {
                parts.push(pos_sz.as_str());
            }
            if !rep.eq_ignore_ascii_case("repeat") {
                parts.push(rep.as_str());
            }
            // origin/clip 配对（语料锚定形）：no-clip 单写（origin 初值省）；
            // origin==clip 折叠单写；异值恒双写（防重解析折叠，见函数注）。
            let clip_noclip = clp.eq_ignore_ascii_case("no-clip");
            if clip_noclip {
                if !ori.eq_ignore_ascii_case("border-box") {
                    parts.push(ori.as_str());
                }
                parts.push(clp.as_str());
            } else if ori.eq_ignore_ascii_case(clp) {
                if !ori.eq_ignore_ascii_case("border-box") {
                    parts.push(ori.as_str());
                }
            } else {
                parts.push(ori.as_str());
                parts.push(clp.as_str());
            }
            if !cmp.eq_ignore_ascii_case("add") {
                parts.push(cmp.as_str());
            }
            if !md.eq_ignore_ascii_case("match-source") {
                parts.push(md.as_str());
            }
            if parts.is_empty() {
                return img.clone();
            }
            parts.join(" ")
        })
        .collect::<Vec<_>>()
        .join(", ");
    Some(layers)
}

/// mask 简写族读面派生（[`ts_family_value`] 同型）：简写名 → canonical 重组
///（raw 存储形优先展开同形，css-wide 原样）；非本族名 → None 调用方走通用臂
///（8 长手名直查由调用方既有 find 臂承担）。
fn mask_family_value(props: &[StyleDecl], prop: &str) -> Option<String> {
    if prop != "mask" {
        return None;
    }
    if let Some(raw) = props.iter().find(|d| d.prop == "mask") {
        if ts_is_css_wide_keyword(raw.value.trim()) {
            return Some(raw.value.clone());
        }
        // attr 车道 raw 简写存储形 → 展开后 canonical 重组（与 CSSOM 展开存储
        // 车道读回同形；var() 替换函数形展开回落单声明 → 8 长手全缺 → None，
        // 调用方回落 raw 直读保形）。
        let expanded = mask_expand_decls(raw.value.trim(), false)?;
        return mask_serialize_from_longhands(&expanded);
    }
    mask_serialize_from_longhands(props)
}

/// mask 简写家族 shim inline 通道展开（cssom-1 §dom-cssstyledeclaration-
/// setproperty 简写语义，[`transition_shorthand_expand_json`] 站同约定）。
/// - 空值 → reset 名单 13 长手逐名清声明（§3.10 reset + R3211 remove 语义）；
/// - 非法形（`add intersect` 类）→ `[["mask",""]]` 自清形（声明忽略净效果，
///   TS 站同形）；var() 替换函数形 → `[["mask", 原文]]`（style-system 放行
///   单声明，store 原文）；
/// - 合法 → (名, canonical 值) 13 长手 JSON（shim 逐名落库，简写键清除）。
pub(crate) fn mask_shorthand_expand_json(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        let pairs: Vec<(String, &str)> = MASK_RESET_LONGHANDS.iter().map(|n| ((*n).to_string(), "")).collect();
        return serde_json::to_string(&pairs).unwrap_or_default();
    }
    if let Some(decls) = mask_expand_decls(value, false) {
        let pairs: Vec<(String, String)> = decls.into_iter().map(|d| (d.prop, d.value)).collect();
        return serde_json::to_string(&pairs).unwrap_or_default();
    }
    serde_json::to_string(&[("mask".to_string(), "")]).unwrap_or_default()
}

// ── named-property-handler：拦 camelCase 动态属性 ──────────────────────

/// reserved 名（模板方法/accessor）→ `kNo`（fallthrough）；非 string 名 → `kNo`。否则返该 CSS 属性值
///（camelCase→kebab，读 owner `style`，未设返空串）。**恒拦截**（CSSStyleDeclaration 对任意名返值）。
fn native_style_named_getter(
    scope: &mut v8::PinScope,
    key: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) -> v8::Intercepted {
    let holder = args.holder();
    let Some(owner) = csd_owner(scope, &holder) else {
        return v8::Intercepted::kNo;
    };
    let Ok(s) = v8::Local::<v8::String>::try_from(key) else {
        return v8::Intercepted::kNo; // Symbol 等非 string → fallthrough
    };
    let name = s.to_rust_string_lossy(scope);
    if RESERVED.contains(&name.as_str()) {
        return v8::Intercepted::kNo; // 模板方法/accessor → fallthrough
    }
    let prop = camel_to_kebab(&name);
    let val = with_dom(|d| {
        let props = current_props(d, owner);
        // 刀 TS：transition 简写族读面（简写 canonical 重组 / longhand 遮蔽派生）。
        if let Some(v) = ts_family_value(&props, &prop) {
            return Some(v);
        }
        // 刀 MK：mask 简写读面 canonical 重组（简写名重组 / 展开存储形长手直查
        // 由下方 find 臂承担，ts 臂同分工）。
        if let Some(v) = mask_family_value(&props, &prop) {
            return Some(v);
        }
        if let Some(found) = props.iter().find(|d| d.prop == prop) {
            return Some(found.value.clone());
        }
        // css-gaps 刀 B：简写名无本名声明时从名单 longhand 重组 specified 串。
        gap_rule_shorthand_longhands(&prop)
            .and_then(|_| gap_rule_reconstruct(&props, &prop))
            // 刀 GRID-TEMPLATE-EXPAND：grid/grid-template 简写读重组（gap/placement
            // 臂同形态——展开落长手后简写名无本名声明，valid 页
            // `style.grid` 断言通道）。
            .or_else(|| grid_template_reconstruct(&props, &prop))
            // 刀 GRID-LANES-REGISTER：grid-lanes 简写读重组（同上形态——serialization
            // 页 `style.gridLanes` 断言通道）。
            .or_else(|| grid_lanes_reconstruct(&props, &prop))
    })
    .flatten()
    .unwrap_or_default();
    if let Some(vs) = v8::String::new(scope, &val) {
        rv.set(vs.into());
    }
    v8::Intercepted::kYes
}

/// reserved / 非 string → `kNo`；否则 camelCase→kebab 写 owner `style` 属性（upsert + 重新序列化）。
fn native_style_named_setter(
    scope: &mut v8::PinScope,
    key: v8::Local<v8::Name>,
    value: v8::Local<v8::Value>,
    args: v8::PropertyCallbackArguments,
    _rv: v8::ReturnValue<()>,
) -> v8::Intercepted {
    let holder = args.holder();
    let Some(owner) = csd_owner(scope, &holder) else {
        return v8::Intercepted::kNo;
    };
    let Ok(s) = v8::Local::<v8::String>::try_from(key) else {
        return v8::Intercepted::kNo;
    };
    let name = s.to_rust_string_lossy(scope);
    if RESERVED.contains(&name.as_str()) {
        return v8::Intercepted::kNo;
    }
    let prop = camel_to_kebab(&name);
    let val = local_value_to_string(scope, value);
    // R3211：空值语义 = 移除声明（spec IDL setter ≡ setProperty(prop, value) 无 priority；value 空串 →
    // removeProperty）。`el.style.display = ''` 是 reset inline 样式事实标准高频用法——旧实现 upsert 空值
    // 致 dangling `prop: `（与 setProperty / polyfill merge_style_property 三处同病，本片对称闭合）。
    // css-anchor-1 canonical serialization 与 setProperty 同款（自定义属性原样保留）。
    // grid 家族声明值 CSSOM 校验 + canonical 序列化（grid_cssom 模块头注）。
    let val = if prop.starts_with("--") || val.trim().is_empty() {
        val
    } else if !zero_style_system::validate_decl_value(&prop, val.trim()) {
        // T54（cssom-1 §CSSStyleDeclaration 属性写 + css-values-4 文法校验）：白名单
        // 属性（transform 族/数值槽——[`zero_style_system::validate_decl_value`] 裁决，
        // 表外属性/shorthand/css-wide keyword 放行）非法值整体拒绝——赋值忽略、已有
        // 声明保留（spec setProperty 语义，同下方 grid 非法值臂同形态）。WPT css-values
        // acos-asin-atan-atan2-invalid 63 子测试以 `rotate(asin())` 形态驱动（wptfyi-css
        // DC-2 values trig 桶）。
        return v8::Intercepted::kYes;
    } else if gap_rule_shorthand_longhands(&prop).is_some() {
        // css-gaps 刀 B：简写展开落 longhand（非法值已被 validate 臂拒；简写名
        // 本身与名单旧声明一并让位——upsert 语义，Chromium cssText 同形态）。
        let Some(expanded) = gap_rule_expand_decls(&prop, val.trim(), false) else {
            return v8::Intercepted::kYes;
        };
        with_dom_mut(|d| {
            let mut props = current_props(d, owner);
            props.retain(|d| d.prop != prop);
            if let Some(longhands) = gap_rule_shorthand_longhands(&prop) {
                props.retain(|d| !longhands.contains(&d.prop.as_str()));
            }
            props.extend(expanded);
            write_props(d, owner, &props);
        });
        return v8::Intercepted::kYes;
    } else if prop == "transition" {
        // 刀 TS：transition 简写展开落 longhand（[`ts_expand_decls`] 单源，同
        // css-gaps 刀 B 形态——简写名与其所控 longhand 旧声明一并让位）；非法值
        //（"asdf display" 类展开空）→ 声明忽略（spec setProperty 语义）。
        let Some(expanded) = ts_expand_decls(val.trim(), false) else {
            return v8::Intercepted::kYes;
        };
        with_dom_mut(|d| {
            let mut props = current_props(d, owner);
            props.retain(|d| d.prop != prop);
            props.retain(|d| !TRANSITION_LONGHANDS.contains(&d.prop.as_str()));
            props.extend(expanded);
            write_props(d, owner, &props);
        });
        return v8::Intercepted::kYes;
    } else if prop == "mask" {
        // 刀 MK：mask 简写展开落 13 长手（css-masking-1 §3.10 reset 名单，
        // [`mask_expand_decls`] 单源——transition 臂同形态）；非法值 → 声明
        // 忽略；css-wide 逐长手透传、var() 替换函数形单声明原文放行
        //（style-system expand_mask 口径）。
        let Some(expanded) = mask_expand_decls(val.trim(), false) else {
            return v8::Intercepted::kYes;
        };
        with_dom_mut(|d| {
            let mut props = current_props(d, owner);
            props.retain(|d| d.prop != prop);
            props.retain(|d| !MASK_RESET_LONGHANDS.contains(&d.prop.as_str()));
            props.extend(expanded);
            write_props(d, owner, &props);
        });
        return v8::Intercepted::kYes;
    } else if super::grid_cssom::placement_expand_gate(&prop, val.trim()) {
        // 刀 GRID-PLACE-EXPAND：grid placement 简写展开落长手（setProperty 臂
        // 同型同源——named setter ≡ setProperty 无 priority）。
        let Some(expanded) = super::grid_cssom::expand_placement_shorthand(&prop, val.trim()) else {
            return v8::Intercepted::kYes;
        };
        let longhands = super::grid_cssom::placement_longhands(&prop).unwrap_or(&[]);
        with_dom_mut(|d| {
            let mut props = current_props(d, owner);
            props.retain(|d| d.prop != prop);
            props.retain(|d| !longhands.contains(&d.prop.as_str()));
            props.extend(expanded.into_iter().map(|(p, v)| StyleDecl {
                prop: p.to_string(),
                value: v,
                important: false,
            }));
            write_props(d, owner, &props);
        });
        return v8::Intercepted::kYes;
    } else if super::grid_lanes_cssom::grid_lanes_expand_gate(&prop, val.trim()) {
        // 刀 GRID-LANES-REGISTER：grid-lanes 简写展开落四长手（template 臂同型
        // ——css-grid-3 简写 reset 语义，控 template-columns/rows/areas/direction
        // 不含 grid-lanes-pack；非法值声明忽略，gate 让位简写名 canonical 存储）。
        let Some(expanded) = super::grid_lanes_cssom::expand_grid_lanes_shorthand(&prop, val.trim()) else {
            return v8::Intercepted::kYes;
        };
        let longhands = super::grid_lanes_cssom::grid_lanes_longhands(&prop).unwrap_or(&[]);
        with_dom_mut(|d| {
            let mut props = current_props(d, owner);
            props.retain(|d| d.prop != prop);
            props.retain(|d| !longhands.contains(&d.prop.as_str()));
            props.extend(expanded.into_iter().map(|(p, v)| StyleDecl {
                prop: p.to_string(),
                value: v,
                important: false,
            }));
            write_props(d, owner, &props);
        });
        return v8::Intercepted::kYes;
    } else if super::grid_cssom::grid_template_expand_gate(&prop, val.trim()) {
        // 刀 GRID-TEMPLATE-EXPAND：grid/grid-template 简写展开落长手（placement
        // 臂同型同源——css-grid-1 §7.3/§7.6 简写 reset 语义，`grid` 控六长手 /
        // `grid-template` 控三；非法值声明忽略，gate 让位简写名 canonical 存储）。
        let Some(expanded) = super::grid_cssom::expand_grid_template_shorthand(&prop, val.trim()) else {
            return v8::Intercepted::kYes;
        };
        let longhands = super::grid_cssom::grid_template_longhands(&prop).unwrap_or(&[]);
        with_dom_mut(|d| {
            let mut props = current_props(d, owner);
            props.retain(|d| d.prop != prop);
            props.retain(|d| !longhands.contains(&d.prop.as_str()));
            props.extend(expanded.into_iter().map(|(p, v)| StyleDecl {
                prop: p.to_string(),
                value: v,
                important: false,
            }));
            write_props(d, owner, &props);
        });
        return v8::Intercepted::kYes;
    } else if super::grid_cssom::is_grid_family_prop(&prop) {
        match super::grid_cssom::canonicalize_grid_decl(&prop, val.trim()) {
            Some(v) => v,
            // 非法 grid 值 → 声明忽略（spec setProperty 语义），已有声明保留。
            None => return v8::Intercepted::kYes,
        }
    } else if prop == "position-area" {
        match super::position_area::canonicalize_decl(val.trim()) {
            Some(v) => v,
            // 非法 position-area → 声明忽略（css-anchor-position-1，语料
            // position-area-parsing invalid 矩阵），已有声明保留。
            None => return v8::Intercepted::kYes,
        }
    } else if let Some(folded) = zero_css_parser::values::fold_decl_specified(&prop, val.trim()) {
        // r2320（CSS Values 4 §10.11）：数学函数 specified 值常量折叠——
        // `rotate(acos(1))` 存为 `rotate(calc(0deg))`（WPT css-values
        // serialize 桶：sin-cos-tan-serialize / acos-asin-atan-atan2-serialize
        // 以 specified 读回等价断言驱动；无折叠点返 None 走原值臂）。
        // g41：background-image 渐变 canonical 串化在 fold_decl_specified
        // 分派内单点接线（写面四站 + mutation replay 三站共享）。
        folded
    } else {
        zero_css_parser::values::canonicalize_anchor_functions(val.trim())
    };
    with_dom_mut(|d| {
        let mut props = current_props(d, owner);
        if val.trim().is_empty() {
            props.retain(|d| d.prop != prop);
            // css-gaps 刀 B：简写空值 = 名单 longhand 一并复位（spec 简写 removeProperty
            // 覆盖其所控 longhand）。
            if let Some(longhands) = gap_rule_shorthand_longhands(&prop) {
                props.retain(|d| !longhands.contains(&d.prop.as_str()));
            }
            // 刀 TS：transition 简写空值 = 所控 longhand 一并复位（同上形态）。
            if prop == "transition" {
                props.retain(|d| !TRANSITION_LONGHANDS.contains(&d.prop.as_str()));
            }
            // 刀 GRID-PLACE-EXPAND：grid placement 简写空值 = 所控长手一并复位
            //（spec 简写 remove 语义，同上形态）。
            if let Some(longhands) = super::grid_cssom::placement_longhands(&prop) {
                props.retain(|d| !longhands.contains(&d.prop.as_str()));
            }
            // 刀 GRID-TEMPLATE-EXPAND：grid/grid-template 简写空值 = 所控长手
            // 一并复位（`grid` 六长手 / `grid-template` 三长手，同上形态）。
            if let Some(longhands) = super::grid_cssom::grid_template_longhands(&prop) {
                props.retain(|d| !longhands.contains(&d.prop.as_str()));
            }
            // 刀 GRID-LANES-REGISTER：grid-lanes 简写空值 = 所控四长手一并复位
            //（不含 grid-lanes-pack——shorthand-testcommon unrelated 钉面，同上形态）。
            if let Some(longhands) = super::grid_lanes_cssom::grid_lanes_longhands(&prop) {
                props.retain(|d| !longhands.contains(&d.prop.as_str()));
            }
        } else if let Some(decl) = props.iter_mut().find(|d| d.prop == prop) {
            // upsert（已存在→更新值）；named setter 等价 setProperty(prop, value) 无 priority → 重置 important。
            decl.value = val.clone();
            decl.important = false;
        } else {
            props.push(StyleDecl {
                prop,
                value: val,
                important: false,
            });
        }
        write_props(d, owner, &props);
    });
    v8::Intercepted::kYes
}

/// reserved / 非 string → `kNo`；否则 camelCase→kebab 移除 owner `style` 该属性（重序列化）。返 true（已删）。
fn native_style_named_deleter(
    scope: &mut v8::PinScope,
    key: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Boolean>,
) -> v8::Intercepted {
    let holder = args.holder();
    let Some(owner) = csd_owner(scope, &holder) else {
        return v8::Intercepted::kNo;
    };
    let Ok(s) = v8::Local::<v8::String>::try_from(key) else {
        return v8::Intercepted::kNo;
    };
    let name = s.to_rust_string_lossy(scope);
    if RESERVED.contains(&name.as_str()) {
        return v8::Intercepted::kNo;
    }
    let prop = camel_to_kebab(&name);
    with_dom_mut(|d| {
        let mut props = current_props(d, owner);
        props.retain(|d| d.prop != prop);
        write_props(d, owner, &props);
    });
    rv.set_bool(true);
    v8::Intercepted::kYes
}

/// `in` 动态检查（spec supported property names）：引擎支持面内属性名返
/// `kYes` + 无 attribute（`'grid-template-columns' in el.style` → true）；
/// reserved 名与非 CSD fallthrough（`in` false）。缺 query 回调时 V8 对
/// handler 名恒答 false——grid-layout-properties 等语料
/// `assert_true(prop in style)` 全挂的主因。
/// 支持面清单见 grid_cssom::SUPPORTED_STYLE_PROPS（枚举器/length 面另账）。
fn native_style_named_query(
    scope: &mut v8::PinScope,
    key: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Integer>,
) -> v8::Intercepted {
    let holder = args.holder();
    let Some(_) = csd_owner(scope, &holder) else {
        return v8::Intercepted::kNo;
    };
    let Ok(s) = v8::Local::<v8::String>::try_from(key) else {
        return v8::Intercepted::kNo;
    };
    let name = s.to_rust_string_lossy(scope);
    if RESERVED.contains(&name.as_str()) {
        return v8::Intercepted::kNo;
    }
    let prop = camel_to_kebab(&name);
    let supported = prop.starts_with("--") || super::grid_cssom::SUPPORTED_STYLE_PROPS.contains(&prop.as_str());
    if supported {
        rv.set(v8::Integer::new(scope, 0));
        v8::Intercepted::kYes
    } else {
        v8::Intercepted::kNo
    }
}

// ── cssText / length / item / getPropertyValue / setProperty / removeProperty ──

/// `cssText` getter（spec `dom-cssstyledeclaration-csstext`）：owner `style` 属性的规范化序列化（parse→serialize）。
fn native_style_css_text_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(owner) = csd_owner(scope, &holder) else {
        return;
    };
    let text = with_dom(|d| serialize_style(&current_props(d, owner))).unwrap_or_default();
    if let Some(s) = v8::String::new(scope, &text) {
        rv.set(s.into());
    }
}

/// `cssText` setter（spec）：值 ToString → `set_attribute("style", val)`（整体替换，无解析校验）。
fn native_style_css_text_setter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    value: v8::Local<v8::Value>,
    args: v8::PropertyCallbackArguments,
    _rv: v8::ReturnValue<()>,
) {
    let holder = args.holder();
    let Some(owner) = csd_owner(scope, &holder) else {
        return;
    };
    let val = local_value_to_string(scope, value);
    with_dom_mut(|d| d.set_attribute(owner, "style", &val));
}

/// `length` getter（spec）：owner style 声明数（去重后唯一属性数）。
fn native_style_length_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(owner) = csd_owner(scope, &holder) else {
        rv.set(v8::Integer::new(scope, 0).into());
        return;
    };
    let len = with_dom(|d| current_props(d, owner).len()).unwrap_or(0);
    rv.set(v8::Integer::new(scope, len as i32).into());
}

/// `item(index)`（spec `dom-cssstyledeclaration-item`）：index 处属性名（kebab），越界 → 空串。
fn native_style_item_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(owner) = csd_owner(scope, &this) else {
        rv.set(v8::String::new(scope, "").unwrap().into());
        return;
    };
    let idx = args.get(0).integer_value(scope).unwrap_or(-1);
    let name = with_dom(|d| current_props(d, owner).get(idx as usize).map(|d| d.prop.clone())).flatten();
    let name = name.unwrap_or_default();
    if let Some(s) = v8::String::new(scope, &name) {
        rv.set(s.into());
    }
}

/// `getPropertyValue(prop)`（spec）：prop（kebab）值，未设 → 空串。
fn native_style_get_property_value_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(owner) = csd_owner(scope, &this) else {
        rv.set(v8::String::new(scope, "").unwrap().into());
        return;
    };
    let prop = string_arg(scope, &args, 0).to_ascii_lowercase();
    let val = with_dom(|d| {
        let props = current_props(d, owner);
        // 刀 TS：transition 简写族读面（同 named getter 钩）。
        if let Some(v) = ts_family_value(&props, &prop) {
            return Some(v);
        }
        if let Some(found) = props.iter().find(|d| d.prop == prop) {
            return Some(found.value.clone());
        }
        // css-gaps 刀 B：简写名无本名声明时从名单 longhand 重组 specified 串。
        gap_rule_shorthand_longhands(&prop)
            .and_then(|_| gap_rule_reconstruct(&props, &prop))
            // 刀 GRID-PLACE-EXPAND：placement 简写读重组（同 gap 臂形态——展开
            // 落长手后简写名无本名声明，valid 页 `getPropertyValue('grid-area')`
            // 断言通道）。
            .or_else(|| grid_placement_reconstruct(&props, &prop))
            // 刀 GRID-TEMPLATE-EXPAND：grid/grid-template 简写读重组（同上形态）。
            .or_else(|| grid_template_reconstruct(&props, &prop))
            // 刀 GRID-LANES-REGISTER：grid-lanes 简写读重组（同上形态）。
            .or_else(|| grid_lanes_reconstruct(&props, &prop))
    })
    .flatten()
    .unwrap_or_default();
    if let Some(s) = v8::String::new(scope, &val) {
        rv.set(s.into());
    }
}

/// `getPropertyPriority(prop)`（spec `dom-cssstyledeclaration-getpropertypriority`）：prop 的 priority
///（"important" 若 `!important`，否则 ""）。
fn native_style_get_property_priority_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(owner) = csd_owner(scope, &this) else {
        rv.set(v8::String::new(scope, "").unwrap().into());
        return;
    };
    let prop = string_arg(scope, &args, 0).to_ascii_lowercase();
    let important = with_dom(|d| {
        current_props(d, owner)
            .into_iter()
            .find(|d| d.prop == prop)
            .is_some_and(|d| d.important)
    })
    .unwrap_or(false);
    let s = if important { "important" } else { "" };
    if let Some(v) = v8::String::new(scope, s) {
        rv.set(v.into());
    }
}

/// `setProperty(prop, value, priority?)`（spec）：prop（kebab）upsert + 重序列化写回。priority 非空
/// 且 ASCII 大小写不敏感 "important" → 设 important，否则非 important（priority 空/其它 → 非 important）。
/// 返 undefined（spec）。
fn native_style_set_property_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(owner) = csd_owner(scope, &this) else {
        return;
    };
    let prop = string_arg(scope, &args, 0).to_ascii_lowercase();
    // WebIDL nullable `CSSOMString? value = ""`：JS null 归空串（cssom-1 `dom-cssstyledeclaration-
    // setproperty` 空值臂 ≡ removeProperty）。string_arg 的 ToString(null)="null" 会把 null 写成
    // 4 字符串毒化空值臂——清理面 `setProperty(prop, null)` 恒被值校验拒 → 既有声明永移除不掉。
    // https://drafts.csswg.org/cssom-1/#dom-cssstyledeclaration-setproperty
    let val = super::local_value_to_string_null_as_empty(scope, args.get(1));
    if prop.is_empty() {
        return;
    }
    // priority 第 3 参：spec 仅 "important" 生效（空/其它 → 非 important）。
    let important = string_arg(scope, &args, 2).eq_ignore_ascii_case("important");
    // R3211：空值语义 = 移除声明（spec `dom-cssstyledeclaration-setproperty`：value 空串 → removeProperty，
    // 不论 priority）。`el.style.setProperty('x','')` 是 reset inline 样式高频用法——旧实现 upsert 空值
    // 致 dangling `prop: `（同 named setter / polyfill merge_style_property 三处同病）。
    if val.trim().is_empty() {
        with_dom_mut(|d| {
            let mut props = current_props(d, owner);
            props.retain(|d| d.prop != prop);
            // css-gaps 刀 B：简写空值 = 名单 longhand 一并复位（spec 简写
            // removeProperty 覆盖其所控 longhand）。
            if let Some(longhands) = gap_rule_shorthand_longhands(&prop) {
                props.retain(|d| !longhands.contains(&d.prop.as_str()));
            }
            // 刀 TS：transition 简写空值 = 所控 longhand 一并复位（同上形态）。
            if prop == "transition" {
                props.retain(|d| !TRANSITION_LONGHANDS.contains(&d.prop.as_str()));
            }
            // 刀 GRID-PLACE-EXPAND：grid placement 简写空值 = 所控长手一并复位
            //（spec 简写 remove 语义，同上形态）。
            if let Some(longhands) = super::grid_cssom::placement_longhands(&prop) {
                props.retain(|d| !longhands.contains(&d.prop.as_str()));
            }
            // 刀 GRID-TEMPLATE-EXPAND：grid/grid-template 简写空值 = 所控长手
            // 一并复位（`grid` 六长手 / `grid-template` 三长手，同上形态）。
            if let Some(longhands) = super::grid_cssom::grid_template_longhands(&prop) {
                props.retain(|d| !longhands.contains(&d.prop.as_str()));
            }
            // 刀 GRID-LANES-REGISTER：grid-lanes 简写空值 = 所控四长手一并复位
            //（不含 grid-lanes-pack，同上形态）。
            if let Some(longhands) = super::grid_lanes_cssom::grid_lanes_longhands(&prop) {
                props.retain(|d| !longhands.contains(&d.prop.as_str()));
            }
            write_props(d, owner, &props);
        });
        return;
    }
    // css-anchor-1 canonical serialization：anchor()/anchor-size() 参数序归一（锚元素
    // dashed-ident 固定在前）；自定义属性值 spec 语义原样保留（values::anchor 模块头注）。
    // grid 家族声明值 CSSOM 校验 + canonical 序列化（grid_cssom 模块头注）。
    let val = if prop.starts_with("--") {
        val
    } else if !zero_style_system::validate_decl_value(&prop, val.trim()) {
        // T54：白名单属性非法值整体拒绝（同 [`native_style_named_setter`] T54 臂——
        // setProperty 与 IDL setter 同语义）。
        return;
    } else if gap_rule_shorthand_longhands(&prop).is_some() {
        // css-gaps 刀 B：简写展开落 longhand（同 [`native_style_named_setter`] 展开臂，
        // priority 经展开声明透传）。
        let Some(expanded) = gap_rule_expand_decls(&prop, val.trim(), important) else {
            return;
        };
        with_dom_mut(|d| {
            let mut props = current_props(d, owner);
            props.retain(|d| d.prop != prop);
            if let Some(longhands) = gap_rule_shorthand_longhands(&prop) {
                props.retain(|d| !longhands.contains(&d.prop.as_str()));
            }
            props.extend(expanded);
            write_props(d, owner, &props);
        });
        return;
    } else if prop == "transition" {
        // 刀 TS：transition 简写展开落 longhand（同 [`native_style_named_setter`]
        // 展开臂，priority 经展开声明透传）。
        let Some(expanded) = ts_expand_decls(val.trim(), important) else {
            return;
        };
        with_dom_mut(|d| {
            let mut props = current_props(d, owner);
            props.retain(|d| d.prop != prop);
            props.retain(|d| !TRANSITION_LONGHANDS.contains(&d.prop.as_str()));
            props.extend(expanded);
            write_props(d, owner, &props);
        });
        return;
    } else if super::grid_cssom::placement_expand_gate(&prop, val.trim()) {
        // 刀 GRID-PLACE-EXPAND：grid placement 简写展开落长手（css-grid-1 §8.3
        // 简写 reset 语义；原 canonicalize 通道把简写名原样落盘使 shorthand-
        // testcommon 长手读恒空——WPT css-grid/parsing grid-row/column/area
        // 三页 0P 机制根因）。展开语义与 gap-rule/transition 臂同型；canonical
        // 分量串化 grid_cssom 单源。
        let Some(expanded) = super::grid_cssom::expand_placement_shorthand(&prop, val.trim()) else {
            return;
        };
        let longhands = super::grid_cssom::placement_longhands(&prop).unwrap_or(&[]);
        with_dom_mut(|d| {
            let mut props = current_props(d, owner);
            props.retain(|d| d.prop != prop);
            props.retain(|d| !longhands.contains(&d.prop.as_str()));
            props.extend(expanded.into_iter().map(|(p, v)| StyleDecl {
                prop: p.to_string(),
                value: v,
                important,
            }));
            write_props(d, owner, &props);
        });
        return;
    } else if super::grid_lanes_cssom::grid_lanes_expand_gate(&prop, val.trim()) {
        // 刀 GRID-LANES-REGISTER：grid-lanes 简写展开落四长手（template 臂同型
        // ——css-grid-3 简写 reset 语义，不含 grid-lanes-pack；展开声明
        // priority 透传；非法值声明忽略，gate 让位简写名 canonical 存储）。
        let Some(expanded) = super::grid_lanes_cssom::expand_grid_lanes_shorthand(&prop, val.trim()) else {
            return;
        };
        let longhands = super::grid_lanes_cssom::grid_lanes_longhands(&prop).unwrap_or(&[]);
        with_dom_mut(|d| {
            let mut props = current_props(d, owner);
            props.retain(|d| d.prop != prop);
            props.retain(|d| !longhands.contains(&d.prop.as_str()));
            props.extend(expanded.into_iter().map(|(p, v)| StyleDecl {
                prop: p.to_string(),
                value: v,
                important,
            }));
            write_props(d, owner, &props);
        });
        return;
    } else if super::grid_cssom::grid_template_expand_gate(&prop, val.trim()) {
        // 刀 GRID-TEMPLATE-EXPAND：grid/grid-template 简写展开落长手（css-grid-1
        // §7.3/§7.6 简写 reset 语义；placement 臂同型——展开声明 priority 透传）。
        let Some(expanded) = super::grid_cssom::expand_grid_template_shorthand(&prop, val.trim()) else {
            return;
        };
        let longhands = super::grid_cssom::grid_template_longhands(&prop).unwrap_or(&[]);
        with_dom_mut(|d| {
            let mut props = current_props(d, owner);
            props.retain(|d| d.prop != prop);
            props.retain(|d| !longhands.contains(&d.prop.as_str()));
            props.extend(expanded.into_iter().map(|(p, v)| StyleDecl {
                prop: p.to_string(),
                value: v,
                important,
            }));
            write_props(d, owner, &props);
        });
        return;
    } else if super::grid_cssom::is_grid_family_prop(&prop) {
        match super::grid_cssom::canonicalize_grid_decl(&prop, val.trim()) {
            Some(v) => v,
            // 非法 grid 值 → 声明忽略（spec setProperty 语义）。
            None => return,
        }
    } else if prop == "position-area" {
        match super::position_area::canonicalize_decl(val.trim()) {
            Some(v) => v,
            // 非法 position-area → 声明忽略（同 named setter 臂语义）。
            None => return,
        }
    } else if let Some(folded) = zero_css_parser::values::fold_decl_specified(&prop, val.trim()) {
        // r2320（CSS Values 4 §10.11）：数学函数 specified 值常量折叠（同
        // [`native_style_named_setter`] r2320 臂）。
        folded
    } else {
        zero_css_parser::values::canonicalize_anchor_functions(val.trim())
    };
    with_dom_mut(|d| {
        let mut props = current_props(d, owner);
        if let Some(decl) = props.iter_mut().find(|d| d.prop == prop) {
            decl.value = val.clone();
            decl.important = important;
        } else {
            props.push(StyleDecl {
                prop,
                value: val,
                important,
            });
        }
        write_props(d, owner, &props);
    });
}

/// `removeProperty(prop)`（spec）：移除 prop（kebab），返旧值（未设 → 空串）。重序列化写回。
fn native_style_remove_property_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(owner) = csd_owner(scope, &this) else {
        rv.set(v8::String::new(scope, "").unwrap().into());
        return;
    };
    let prop = string_arg(scope, &args, 0).to_ascii_lowercase();
    let old = with_dom_mut(|d| {
        let mut props = current_props(d, owner);
        let old = props
            .iter()
            .find(|d| d.prop == prop)
            .map(|d| d.value.clone())
            .or_else(|| {
                // 刀 TS：transition 简写族——本名无声明时旧值取读面同款重组形。
                (prop == "transition")
                    .then(|| ts_family_value(&props, "transition"))
                    .flatten()
            })
            .unwrap_or_default();
        let had_longhands =
            prop == "transition" && props.iter().any(|d| TRANSITION_LONGHANDS.contains(&d.prop.as_str()));
        if old.is_empty() && !had_longhands {
            return old;
        }
        props.retain(|d| d.prop != prop);
        // 刀 TS：简写 removeProperty 覆盖其所控 longhand（spec 简写 remove 语义，
        // 同 css-gaps 刀 B 空值臂形态）。
        if prop == "transition" {
            props.retain(|d| !TRANSITION_LONGHANDS.contains(&d.prop.as_str()));
        }
        write_props(d, owner, &props);
        old
    })
    .unwrap_or_default();
    if let Some(s) = v8::String::new(scope, &old) {
        rv.set(s.into());
    }
}

// ── 模板构建 ──────────────────────────────────────────────────────────

/// 建 CSSStyleDeclaration ObjectTemplate（cssText(+setter) / length / item / getPropertyValue /
/// setProperty / removeProperty + named-property-handler 拦 camelCase 动态属性）并缓存（`set_style_template`）。
/// `install_dom_bindings` 调（Element 模板建之后）。
pub(super) fn build_and_cache_template(scope: &mut v8::PinScope) {
    let csd = v8::ObjectTemplate::new(scope);
    csd.set_internal_field_count(1);
    // cssText accessor（getter 规范化序列化 / setter 整体替换）。
    if let Some(k) = v8::String::new(scope, "cssText") {
        csd.set_accessor_with_setter(k.into(), native_style_css_text_getter, native_style_css_text_setter);
    }
    // length getter。
    if let Some(k) = v8::String::new(scope, "length") {
        csd.set_accessor(k.into(), native_style_length_getter);
    }
    let item = v8::FunctionTemplate::builder(native_style_item_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "item") {
        csd.set(k.into(), item.into());
    }
    let gpv = v8::FunctionTemplate::builder(native_style_get_property_value_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "getPropertyValue") {
        csd.set(k.into(), gpv.into());
    }
    // R3171 getPropertyPriority（spec priority 单独读：!"important"/""）。
    let gpp = v8::FunctionTemplate::builder(native_style_get_property_priority_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "getPropertyPriority") {
        csd.set(k.into(), gpp.into());
    }
    let sp = v8::FunctionTemplate::builder(native_style_set_property_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "setProperty") {
        csd.set(k.into(), sp.into());
    }
    let rp = v8::FunctionTemplate::builder(native_style_remove_property_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "removeProperty") {
        csd.set(k.into(), rp.into());
    }
    // named-property-handler：拦 camelCase 动态属性（reserved 名 fallthrough 到上面模板方法/accessor）。
    csd.set_named_property_handler(
        v8::NamedPropertyHandlerConfiguration::new()
            .getter(native_style_named_getter)
            .setter(native_style_named_setter)
            .query(native_style_named_query)
            .deleter(native_style_named_deleter),
    );
    set_style_template(scope, csd);
}

#[cfg(test)]
mod gap_rule_cssom_tests {
    use super::*;

    /// 单点联合初始分量省略（语料 valid 页钉：`currentcolor hidden medium`→
    /// `hidden`、`currentcolor none medium`→`medium` 保 width 锚）。
    #[test]
    fn test_joint_tokens_initial_omission() {
        assert_eq!(
            gap_rule_joint_tokens("medium", "hidden", "currentcolor"),
            Some("hidden".into())
        );
        assert_eq!(
            gap_rule_joint_tokens("medium", "none", "currentcolor"),
            Some("medium".into())
        );
        assert_eq!(gap_rule_joint_tokens("6px", "none", "blue"), Some("6px blue".into()));
        assert_eq!(
            gap_rule_joint_tokens("5px", "solid", "red"),
            Some("5px solid red".into())
        );
        assert_eq!(
            gap_rule_joint_tokens("medium", "double", "currentcolor"),
            Some("double".into())
        );
    }

    /// 三维段联合：单段 + repeat 段逐位（语料 valid/computed 页混合列表形）。
    #[test]
    fn test_triple_reconstruct_mixed_segments() {
        let r = gap_rule_triple_reconstruct(
            "5px, repeat(4, 5px)",
            "double, repeat(4, ridge)",
            "rgb(58, 58, 16), repeat(4, rgb(18, 18, 18))",
        );
        assert_eq!(
            r.as_deref(),
            Some("5px double rgb(58, 58, 16), repeat(4, 5px ridge rgb(18, 18, 18))")
        );
        // 多位循环体逐位（valid 页 `repeat(3, 16px, thin dashed purple, 10px dotted)` 形）。
        let r = gap_rule_triple_reconstruct(
            "repeat(3, 16px, thin, 10px)",
            "repeat(3, none, dashed, dotted)",
            "repeat(3, currentcolor, purple, currentcolor)",
        );
        assert_eq!(r.as_deref(), Some("repeat(3, 16px, thin dashed purple, 10px dotted)"));
    }

    /// 段数失配 → None（语料 from-longhands 页 misaligned 钉）。
    #[test]
    fn test_triple_reconstruct_misaligned_none() {
        assert!(gap_rule_triple_reconstruct("15px, 25px, 35px", "solid, dotted", "green").is_none());
        assert!(gap_rule_triple_reconstruct("repeat(auto, 5px)", "solid, double", "repeat(7, red)").is_none());
        // 同计数同循环长但 auto 多位循环体失配形（from-longhands 页钉）。
        assert!(gap_rule_triple_reconstruct("repeat(auto, 5px)", "repeat(auto, solid)", "repeat(auto, red)").is_some());
    }

    /// 写面展开 → 读面重组全链 roundtrip（语料 valid 页 canonical 序 + 简写页
    /// 展开值）。`solid 10px rgb(0, 0, 255)` → `10px solid rgb(0, 0, 255)`。
    #[test]
    fn test_expand_then_reconstruct_roundtrip() {
        for (input, expected) in [
            ("solid 10px rgb(0, 0, 255)", "10px solid rgb(0, 0, 255)"),
            ("5px solid red", "5px solid red"),
            ("double", "double"),
            ("blue 6px", "6px blue"),
            ("currentcolor hidden medium", "hidden"),
            ("currentcolor none medium", "medium"),
            ("repeat(4, 15px dotted pink)", "repeat(4, 15px dotted pink)"),
            ("thick, dashed, hotpink", "thick, dashed, hotpink"),
        ] {
            let decls = gap_rule_expand_decls("column-rule", input, false)
                .unwrap_or_else(|| panic!("valid form rejected: {input}"));
            assert_eq!(decls.len(), 3, "expansion count for {input}");
            assert_eq!(
                gap_rule_reconstruct(&decls, "column-rule").as_deref(),
                Some(expected),
                "{input}"
            );
        }
    }

    /// 非法值展开拒收（语料 invalid 页钉——validate 门已拒，展开层防御性 None）。
    #[test]
    fn test_expand_invalid_rejected() {
        assert!(gap_rule_expand_decls("column-rule", "red 5px solid red", false).is_none());
        assert!(gap_rule_expand_decls("column-rule", "repeat(0, 5px red)", false).is_none());
        assert!(gap_rule_expand_decls("column-rule", "auto", false).is_none());
    }

    /// `rule` 双维度全等重组 / 失配空串（gCS rule-color 简写臂同口径）。
    #[test]
    fn test_rule_shorthand_pair_equality() {
        let mut decls = gap_rule_expand_decls("rule", "5px solid red", false).unwrap();
        assert_eq!(decls.len(), 6);
        assert_eq!(gap_rule_reconstruct(&decls, "rule").as_deref(), Some("5px solid red"));
        // column 侧改值 → 失配 None。
        for d in decls.iter_mut() {
            if d.prop == "column-rule-color" {
                d.value = "blue".into();
            }
        }
        assert_eq!(gap_rule_reconstruct(&decls, "rule"), None);
    }

    /// shim inline 通道展开 JSON（刀 D inline 站钉面）：canonical 槽投影、
    /// 裸零折、css-wide 透传、空值 remove 列表、非家族名空串。
    #[test]
    fn test_shorthand_expand_json_shapes() {
        // inset 简写 canonical 展开（裸零折 0px、四槽全形）。
        assert_eq!(
            gap_rule_shorthand_expand_json("column-rule-inset", "0"),
            r#"[["column-rule-inset-cap-start","0px"],["column-rule-inset-cap-end","0px"],["column-rule-inset-junction-start","0px"],["column-rule-inset-junction-end","0px"]]"#
        );
        assert_eq!(
            gap_rule_shorthand_expand_json("rule-inset", "10px 20px"),
            r#"[["column-rule-inset-cap-start","10px"],["column-rule-inset-cap-end","20px"],["column-rule-inset-junction-start","10px"],["column-rule-inset-junction-end","20px"],["row-rule-inset-cap-start","10px"],["row-rule-inset-cap-end","20px"],["row-rule-inset-junction-start","10px"],["row-rule-inset-junction-end","20px"]]"#
        );
        // css-wide 关键字逐 longhand 透传。
        assert_eq!(
            gap_rule_shorthand_expand_json("column-rule-inset", "inherit"),
            r#"[["column-rule-inset-cap-start","inherit"],["column-rule-inset-cap-end","inherit"],["column-rule-inset-junction-start","inherit"],["column-rule-inset-junction-end","inherit"]]"#
        );
        // 空值 = 名单 remove 列表。
        assert_eq!(
            gap_rule_shorthand_expand_json("column-rule-inset", ""),
            r#"[["column-rule-inset-cap-start",""],["column-rule-inset-cap-end",""],["column-rule-inset-junction-start",""],["column-rule-inset-junction-end",""]]"#
        );
        // 非法值 / 非家族名 → 空串（回落通用写路径）。
        assert_eq!(gap_rule_shorthand_expand_json("column-rule-inset", "auto"), "");
        assert_eq!(gap_rule_shorthand_expand_json("color", "red"), "");
        // gap-rule 三维简写同通道（`solid 10px red` → canonical 序）。
        let j = gap_rule_shorthand_expand_json("column-rule", "solid 10px red");
        assert_eq!(
            j,
            r#"[["column-rule-width","10px"],["column-rule-style","solid"],["column-rule-color","red"]]"#
        );
    }

    /// k365 place-* 家族：写面展开 canonical 对（first baseline canonical +
    /// legacy 对序 + 缺省 justify 复制/baseline 回落 start）+ css-wide/空值 +
    /// 读重组（简写 getter 全等塌缩折叠 + longhand 拆槽 + 显式 longhand 优先 +
    /// 非法原文不拆槽）。
    #[test]
    fn test_place_shorthand_expand_and_reconstruct() {
        // 展开：canonical 对（css-align parsing/place-*-valid 钉形）。
        assert_eq!(
            gap_rule_shorthand_expand_json("place-items", "first baseline"),
            r#"[["align-items","baseline"],["justify-items","baseline"]]"#
        );
        assert_eq!(
            gap_rule_shorthand_expand_json("place-items", "first baseline right legacy"),
            r#"[["align-items","baseline"],["justify-items","legacy right"]]"#
        );
        assert_eq!(
            gap_rule_shorthand_expand_json("place-content", "first baseline"),
            r#"[["align-content","baseline"],["justify-content","start"]]"#
        );
        assert_eq!(
            gap_rule_shorthand_expand_json("place-self", "unsafe center stretch"),
            r#"[["align-self","unsafe center"],["justify-self","stretch"]]"#
        );
        // css-wide 逐 longhand 透传 / 空值 remove 列表 / 非法空串。
        assert_eq!(
            gap_rule_shorthand_expand_json("place-content", "initial"),
            r#"[["align-content","initial"],["justify-content","initial"]]"#
        );
        assert_eq!(
            gap_rule_shorthand_expand_json("place-items", ""),
            r#"[["align-items",""],["justify-items",""]]"#
        );
        assert_eq!(gap_rule_shorthand_expand_json("place-items", "auto"), "");
        // 读重组：展开形 longhand 声明 → 简写 getter 全等塌缩折叠。
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style(
                "align-items: baseline; justify-items: last baseline",
                "place-items"
            ),
            "baseline last baseline"
        );
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("align-items: stretch; justify-items: stretch", "place-items"),
            "stretch"
        );
        // attr 车道 raw 原文拆槽（setAttribute 通道——longhand getter）。
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("place-items: first baseline last baseline", "align-items"),
            "baseline"
        );
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("place-items: first baseline last baseline", "justify-items"),
            "last baseline"
        );
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("place-content: first baseline", "justify-content"),
            "start"
        );
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("place-items: center safe end", "align-items"),
            "center"
        );
        // 显式 longhand 优先于 raw 简写拆槽（混存合并——Chromium serialize 同形）。
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("place-items: center; align-items: end", "place-items"),
            "end center"
        );
        // css-wide 关键字拆槽逐 longhand 透传（Cascading-4 §7.3——setAttribute
        // 原文槽位，place-items-shorthand-003 expanded value 断言面）。
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("place-items: initial", "align-items"),
            "initial"
        );
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("place-content: inherit", "justify-content"),
            "inherit"
        );
        // 简写串化折叠门：显式 longhand 越界组合形（宽松写面收下）不可串化
        //（place_axis_component_valid 单源——shorthand-serialization-001 四拒
        // 形 P2F 修复面；双 longhand 同置＝页 harness 逐 case 全置形）。
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style(
                "align-content: baseline safe right; justify-content: normal",
                "place-content"
            ),
            ""
        );
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("align-self: auto; justify-self: self-end safe", "place-self"),
            ""
        );
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style(
                "align-content: normal; justify-content: space-evenly start",
                "place-content"
            ),
            ""
        );
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style(
                "align-self: auto; justify-self: last baseline start",
                "place-self"
            ),
            ""
        );
        // 正控：双槽合法仍折叠（门不误伤）。
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("align-content: normal; justify-content: start", "place-content"),
            "normal start"
        );
        // 拆槽合法性门：宽校验器存下的混轴非法组合形不串化（任一槽不可表示
        // → 整体 ""——shorthand-serialization-001 四拒面，battery recon P2F
        // 揭示后补刀）。
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style(
                "align-content: baseline safe right; justify-content: normal",
                "place-content"
            ),
            ""
        );
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style(
                "justify-content: space-evenly start; align-content: normal",
                "place-content"
            ),
            ""
        );
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("align-self: self-end safe; justify-self: auto", "place-self"),
            ""
        );
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style(
                "justify-self: last baseline start; align-self: auto",
                "place-self"
            ),
            ""
        );
        // 非法原文不拆槽 → 空串；缺槽不可串化 → 空串；非家族名空串。
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("place-items: left", "align-items"),
            ""
        );
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("align-items: center", "place-items"),
            ""
        );
        assert_eq!(gap_rule_shorthand_reconstruct_from_style("color: red", "color"), "");
    }

    /// shim inline 通道读重组（style 声明串域）：longhand 集重组 / 跨轴失配
    /// 空串 / attr 源大小写兜底 / priority 剥离。
    #[test]
    fn test_shorthand_reconstruct_from_style() {
        // inset 简写：4 长手声明串 → canonical 全形。
        let raw = "column-rule-inset-cap-start: 10px; column-rule-inset-cap-end: 20px; \
                   column-rule-inset-junction-start: 10px; column-rule-inset-junction-end: 20px";
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style(raw, "column-rule-inset"),
            "10px 20px / 10px 20px"
        );
        // 全等塌缩单值。
        let raw = "column-rule-inset-cap-start: 0px; column-rule-inset-cap-end: 0px; \
                   column-rule-inset-junction-start: 0px; column-rule-inset-junction-end: 0px";
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style(raw, "column-rule-inset"),
            "0px"
        );
        // 缺任一 longhand → 空串。
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("column-rule-inset-cap-start: 10px", "column-rule-inset"),
            ""
        );
        // 非 family 简写名（长手名直接查）→ 空串。
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style(raw, "column-rule-inset-cap-start"),
            ""
        );
        // gap-rule 三维：`solid 10px red` 展开 → `10px solid red` canonical 序；
        // priority 后缀不参与比对。
        let raw = "column-rule-width: 10px !important; column-rule-style: solid; \
                   column-rule-color: red";
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style(raw, "column-rule"),
            "10px solid red"
        );
    }

    /// 刀 k38365：white-space 简写展开三长手 canonical 对（页矩阵
    /// white-space-shorthand 钉形）；css-wide/var() 让位空串；空值 remove 名单。
    #[test]
    fn test_white_space_shorthand_expand_json() {
        // legacy 形折算展开（longhands 页 25-30 行钉形）。
        assert_eq!(
            white_space_shorthand_expand_json("pre"),
            r#"[["white-space-collapse","preserve"],["text-wrap-mode","nowrap"],["white-space-trim","none"]]"#
        );
        assert_eq!(
            white_space_shorthand_expand_json("normal"),
            r#"[["white-space-collapse","collapse"],["text-wrap-mode","wrap"],["white-space-trim","none"]]"#
        );
        // 组件形缺省族落初值、trim 重排 canonical 序。
        assert_eq!(
            white_space_shorthand_expand_json("discard-inner discard-before discard-after"),
            r#"[["white-space-collapse","collapse"],["text-wrap-mode","wrap"],["white-space-trim","discard-before discard-after discard-inner"]]"#
        );
        assert_eq!(
            white_space_shorthand_expand_json("preserve nowrap discard-inner"),
            r#"[["white-space-collapse","preserve"],["text-wrap-mode","nowrap"],["white-space-trim","discard-inner"]]"#
        );
        // css-wide / var() 让位（简写名原文存储）；非法空串。
        assert_eq!(white_space_shorthand_expand_json("inherit"), "");
        assert_eq!(white_space_shorthand_expand_json("var(--x)"), "");
        assert_eq!(white_space_shorthand_expand_json("balance"), "");
        assert_eq!(white_space_shorthand_expand_json("normal discard-before"), "");
        // 空值 remove 名单（三长手逐名清）。
        assert_eq!(
            white_space_shorthand_expand_json(""),
            r#"[["white-space-collapse",""],["text-wrap-mode",""],["white-space-trim",""]]"#
        );
    }

    /// 刀 k38365：white-space 简写读重组（三长手齐备 → canonical 全形 / 像折叠；
    /// 缺一 / 非法 / priority 剥离）。
    #[test]
    fn test_white_space_shorthand_reconstruct() {
        // 组件展开形 → legacy 像折叠（longhands 页 26 行钉形）。
        assert_eq!(
            white_space_shorthand_reconstruct(
                "white-space-collapse: preserve; text-wrap-mode: nowrap; white-space-trim: none"
            ),
            "pre"
        );
        // trim 非空禁折叠，省略默认分量（页矩阵 collapse wrap discard-before）。
        assert_eq!(
            white_space_shorthand_reconstruct(
                "white-space-collapse: collapse; text-wrap-mode: wrap; white-space-trim: discard-before"
            ),
            "discard-before"
        );
        // trim 乱序声明 canonical 重排。
        assert_eq!(
            white_space_shorthand_reconstruct(
                "white-space-collapse: collapse; text-wrap-mode: wrap; white-space-trim: discard-inner discard-before"
            ),
            "discard-before discard-inner"
        );
        // 缺任一长手 → 空串（CSSOM 简写 getter 空）。
        assert_eq!(
            white_space_shorthand_reconstruct("white-space-collapse: preserve; text-wrap-mode: nowrap"),
            ""
        );
        // 长手值非法 → 空串。
        assert_eq!(
            white_space_shorthand_reconstruct(
                "white-space-collapse: balance; text-wrap-mode: nowrap; white-space-trim: none"
            ),
            ""
        );
        // priority 后缀剥离（style_attr_decls split_priority——rule 车道
        // !important 形值取 core，重组照常）。
        assert_eq!(
            white_space_shorthand_reconstruct(
                "white-space-collapse: preserve !important; text-wrap-mode: nowrap; white-space-trim: none"
            ),
            "pre"
        );
    }
}

#[cfg(test)]
mod knife_ts_cssom_tests {
    use super::*;

    fn decl(prop: &str, value: &str) -> StyleDecl {
        StyleDecl {
            prop: prop.into(),
            value: value.into(),
            important: false,
        }
    }

    /// 刀 TS 钉测：canonical 重组——缺省省略 + delay 非零 duration 强制 +
    /// 多层环绕 + css-wide keyword 原样（WPT css-transitions/parsing/
    /// transition-behavior.html 期望串逐形锚定，DOA 预核后落库）。
    #[test]
    fn knife_ts_shorthand_serialize_verdicts() {
        let s = |props: &[StyleDecl]| ts_serialize_from_longhands(props);
        assert_eq!(
            s(&[
                decl("transition-property", "display"),
                decl("transition-duration", "3s")
            ])
            .as_deref(),
            Some("display 3s")
        );
        // duration 0s + delay 1s：duration 强制输出（两位 <time> 消歧）
        assert_eq!(
            s(&[decl("transition-property", "display"), decl("transition-delay", "1s")]).as_deref(),
            Some("display 0s 1s")
        );
        assert_eq!(
            s(&[
                decl("transition-property", "display"),
                decl("transition-behavior", "allow-discrete")
            ])
            .as_deref(),
            Some("display allow-discrete")
        );
        assert_eq!(
            s(&[
                decl("transition-property", "display"),
                decl("transition-duration", "3s"),
                decl("transition-timing-function", "ease-in-out"),
                decl("transition-delay", "1s"),
                decl("transition-behavior", "allow-discrete"),
            ])
            .as_deref(),
            Some("display 3s ease-in-out 1s allow-discrete")
        );
        // 多层：behavior 仅首层非初值；等长名单逐层直取
        assert_eq!(
            s(&[
                decl("transition-property", "display, opacity, color"),
                decl("transition-behavior", "allow-discrete, normal, normal"),
            ])
            .as_deref(),
            Some("display allow-discrete, opacity, color")
        );
        // 五 longhand 全等 css-wide keyword → 原样回
        let inh: Vec<StyleDecl> = TRANSITION_LONGHANDS.iter().map(|n| decl(n, "inherit")).collect();
        assert_eq!(s(&inh).as_deref(), Some("inherit"));
        // 全缺 → None
        assert_eq!(s(&[]), None);
        // P2F 回归钉（电池 v2 实测）：property=初值 all 省略——部分组件形不回显 all
        assert_eq!(s(&[decl("transition-duration", "1s")]).as_deref(), Some("1s"));
        assert_eq!(
            s(&[decl("transition-timing-function", "cubic-bezier(0, -2, 1, 3)")]).as_deref(),
            Some("cubic-bezier(0, -2, 1, 3)")
        );
        assert_eq!(
            s(&[decl("transition-duration", "1s"), decl("transition-delay", "-3s")]).as_deref(),
            Some("1s -3s")
        );
        // 全层初值：保留 all（空串不是合法 <single-transition>）
        assert_eq!(s(&[decl("transition-property", "all")]).as_deref(), Some("all"));
        // 混层：首层全初值保 all、次层省略 all（LCM 取模两证）
        assert_eq!(
            s(&[
                decl("transition-property", "all, top"),
                decl("transition-duration", "0s, 2s"),
            ])
            .as_deref(),
            Some("all, top 2s")
        );
    }

    /// 刀 TS 钉测：读面派生——raw 展开重组 canonical / 层提取 / longhand 直查
    /// 优先 / 非法形拒（WPT css-transitions/parsing/transition-shorthand.html
    /// 形面锚定，DOA 预核后落库）。
    #[test]
    fn knife_ts_family_value_verdicts() {
        let raw = |v: &str| vec![decl("transition", v)];
        assert_eq!(
            ts_family_value(&raw("allow-discrete display"), "transition").as_deref(),
            Some("display allow-discrete")
        );
        // 任意序合法形 → canonical 同串（WPT behavior.html 期望串）
        assert_eq!(
            ts_family_value(&raw("display allow-discrete 3s ease-in-out 1s"), "transition").as_deref(),
            Some("display 3s ease-in-out 1s allow-discrete")
        );
        // 非法形展开空 → None（setter 臂声明忽略的读面对偶）
        assert_eq!(ts_family_value(&raw("asdf display"), "transition"), None);
        // css-wide keyword raw 原样
        assert_eq!(
            ts_family_value(&raw("inherit"), "transition").as_deref(),
            Some("inherit")
        );
        // 层提取：raw "1s -3s cubic-bezier(0, -2, 1, 3) top"（WPT shorthand.html 形）
        let props = raw("1s -3s cubic-bezier(0, -2, 1, 3) top");
        assert_eq!(ts_family_value(&props, "transition-property").as_deref(), Some("top"));
        assert_eq!(ts_family_value(&props, "transition-duration").as_deref(), Some("1s"));
        assert_eq!(ts_family_value(&props, "transition-delay").as_deref(), Some("-3s"));
        assert_eq!(
            ts_family_value(&props, "transition-timing-function").as_deref(),
            Some("cubic-bezier(0, -2, 1, 3)")
        );
        assert_eq!(
            ts_family_value(&props, "transition-behavior").as_deref(),
            Some("normal")
        );
        // longhand 直查优先于 raw 遮蔽
        let mixed = vec![decl("transition", "width 2s"), decl("transition-property", "color")];
        assert_eq!(ts_family_value(&mixed, "transition-property").as_deref(), Some("color"));
    }

    /// 刀 TS 钉测：shim inline 通道展开站（`transition_shorthand_expand_json`，
    /// WPT behavior.html/shorthand.html 形面锚定——写面 F2P 直通路）。
    #[test]
    fn knife_ts_expand_json_verdicts() {
        // 合法形 → 名单 longhand canonical JSON（WPT shorthand.html 层期望串）
        let j = transition_shorthand_expand_json("1s -3s cubic-bezier(0, -2, 1, 3) top");
        let pairs: Vec<(String, String)> = serde_json::from_str(&j).expect("json");
        assert_eq!(pairs.len(), 5);
        let get = |n: &str| pairs.iter().find(|(p, _)| p == n).map(|(_, v)| v.as_str());
        assert_eq!(get("transition-property"), Some("top"));
        assert_eq!(get("transition-duration"), Some("1s"));
        assert_eq!(get("transition-timing-function"), Some("cubic-bezier(0, -2, 1, 3)"));
        assert_eq!(get("transition-delay"), Some("-3s"));
        assert_eq!(get("transition-behavior"), Some("normal"));
        // 任意序 behavior 形（WPT behavior.html）
        let j2 = transition_shorthand_expand_json("allow-discrete display 3s ease-in-out 1s");
        let pairs2: Vec<(String, String)> = serde_json::from_str(&j2).expect("json2");
        let get2 = |n: &str| pairs2.iter().find(|(p, _)| p == n).map(|(_, v)| v.as_str());
        assert_eq!(get2("transition-property"), Some("display"));
        assert_eq!(get2("transition-duration"), Some("3s"));
        assert_eq!(get2("transition-timing-function"), Some("ease-in-out"));
        assert_eq!(get2("transition-delay"), Some("1s"));
        assert_eq!(get2("transition-behavior"), Some("allow-discrete"));
        // 空值 → 名单逐名清（R3211 remove 语义）
        let je = transition_shorthand_expand_json("");
        let pe: Vec<(String, String)> = serde_json::from_str(&je).expect("json-empty");
        assert_eq!(pe.len(), 5);
        assert!(pe.iter().all(|(_, v)| v.is_empty()));
        // 非法形 → 自清形（＝声明忽略净效果，expand 车道无 "[]" shim 契约改）
        assert_eq!(
            transition_shorthand_expand_json("asdf display"),
            r#"[["transition",""]]"#
        );
        assert_eq!(
            transition_shorthand_expand_json("display asdf"),
            r#"[["transition",""]]"#
        );
        // css-wide keyword 仅整值形合法（WPT invalid 页 "initial 1s" should-not-set）：
        // 混形组件展开 → 自清形（声明忽略），整值形原路 expand
        assert_eq!(transition_shorthand_expand_json("initial 1s"), r#"[["transition",""]]"#);
        assert_eq!(
            transition_shorthand_expand_json("inherit top"),
            r#"[["transition",""]]"#
        );
    }

    /// 刀 TS 钉测：inline 读重组站 transition 臂（`gap_rule_shorthand_
    /// reconstruct_from_style` 分派——raw attr 原文域双存储形兼容）。
    #[test]
    fn knife_ts_reconstruct_from_style_verdicts() {
        // 展开存储形（CSSOM 写面落库后的 attr 原文）
        let raw = "transition-property: top; transition-duration: 1s; transition-timing-function: \
                   cubic-bezier(0, -2, 1, 3); transition-delay: -3s; transition-behavior: normal";
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style(raw, "transition"),
            "top 1s cubic-bezier(0, -2, 1, 3) -3s"
        );
        // 简写 raw 存储形（attr 车道原文落库）→ 展开 canonical 重组
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("transition: allow-discrete display", "transition"),
            "display allow-discrete"
        );
        // 全缺 → 空串（无简写语义）
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("color: red", "transition"),
            ""
        );
        // 非本族名 → 空串（gap/font 臂不受扰）
        assert_eq!(gap_rule_shorthand_reconstruct_from_style("color: red", "color"), "");
        // omit-initial：property 初值 all 与其余初值组件一并省略（WPT valid 页
        // "1s"→"1s"、"all 1s"→"1s" 显式期望串）；全初值时保留 all（空串非法）
        let all_d = "transition-property: all; transition-duration: 1s; \
                     transition-timing-function: ease; transition-delay: 0s; \
                     transition-behavior: normal";
        assert_eq!(gap_rule_shorthand_reconstruct_from_style(all_d, "transition"), "1s");
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("transition: all 1s", "transition"),
            "1s"
        );
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("transition: all", "transition"),
            "all"
        );
        // 两位 <time>：duration+delay 均非初值全保留（WPT "1s -3s"→"1s -3s"）
        let both_t = "transition-property: all; transition-duration: 1s; \
                      transition-timing-function: ease; transition-delay: -3s; \
                      transition-behavior: normal";
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style(both_t, "transition"),
            "1s -3s"
        );
    }
}

/// 刀 MK 钉测：mask 简写 CSSOM 双通道（expand_json 写站 + reconstruct 读站），
/// 语料 mask-valid.sub.html canonical 期望串锚定（语料 26 断言逐形抽取）。
#[cfg(test)]
mod knife_mk_cssom_tests {
    use super::*;

    /// 写站：合法形 → 13 长手 JSON；invalid 形自清；空值 13 清；css-wide 透传。
    #[test]
    fn knife_mk_expand_json_verdicts() {
        // 双盒异值（语料 'border-box content-box' 原样锚定）。
        let j = mask_shorthand_expand_json("border-box content-box");
        let pairs: Vec<(String, String)> = serde_json::from_str(&j).expect("json");
        assert_eq!(pairs.len(), 13);
        let get = |n: &str| pairs.iter().find(|(p, _)| p == n).map(|(_, v)| v.as_str());
        assert_eq!(get("mask-image"), Some("none"));
        assert_eq!(get("mask-origin"), Some("border-box"));
        assert_eq!(get("mask-clip"), Some("content-box"));
        assert_eq!(get("mask-border-width"), Some("auto"));
        // 复杂双层（语料 canonical 期望串锚定形的展开存储域）。
        let j2 = mask_shorthand_expand_json(
            "url(\"https://x/\") 1px 2px / contain, linear-gradient(to left bottom, red, blue) stroke-box",
        );
        let pairs2: Vec<(String, String)> = serde_json::from_str(&j2).expect("json2");
        let get2 = |n: &str| pairs2.iter().find(|(p, _)| p == n).map(|(_, v)| v.as_str());
        assert_eq!(
            get2("mask-image"),
            Some("url(\"https://x/\"), linear-gradient(to left bottom, red, blue)")
        );
        assert_eq!(get2("mask-position"), Some("1px 2px, 0% 0%"));
        assert_eq!(get2("mask-size"), Some("contain, auto"));
        assert_eq!(get2("mask-origin"), Some("border-box, stroke-box"));
        assert_eq!(get2("mask-clip"), Some("border-box, stroke-box"));
        // 空值 → reset 名单 13 逐名清。
        let je = mask_shorthand_expand_json("");
        let pe: Vec<(String, String)> = serde_json::from_str(&je).expect("json-empty");
        assert_eq!(pe.len(), 13);
        assert!(pe.iter().all(|(_, v)| v.is_empty()));
        // 非法形 → 自清形（声明忽略净效果，TS 站同形）。
        assert_eq!(mask_shorthand_expand_json("add intersect"), r#"[["mask",""]]"#);
        assert_eq!(mask_shorthand_expand_json("margin-box"), r#"[["mask",""]]"#);
        assert_eq!(mask_shorthand_expand_json("1px 2px 3px"), r#"[["mask",""]]"#);
        // css-wide → 逐长手透传（gap 站同口径）。
        let ji = mask_shorthand_expand_json("inherit");
        let pi: Vec<(String, String)> = serde_json::from_str(&ji).expect("json-inherit");
        assert_eq!(pi.len(), 13);
        assert!(pi.iter().all(|(_, v)| v == "inherit"));
    }

    /// 读站：展开存储形 → canonical 重组（语料期望串逐形锚定）。
    #[test]
    fn knife_mk_reconstruct_verdicts() {
        let s = |props: &[StyleDecl]| mask_serialize_from_longhands(props);
        let d = |p: &str, v: &str| StyleDecl {
            prop: p.to_string(),
            value: v.to_string(),
            important: false,
        };
        // 全初值 → none。
        let all_init = vec![d("mask-image", "none")];
        assert_eq!(s(&all_init).as_deref(), Some("none"));
        // origin==clip 折叠（'content-box content-box' → 'content-box'）。
        let collapse = vec![
            d("mask-image", "none"),
            d("mask-origin", "content-box"),
            d("mask-clip", "content-box"),
        ];
        assert_eq!(s(&collapse).as_deref(), Some("content-box"));
        // 双盒异值恒双写（'border-box content-box'，防重解析折叠）。
        let two_box = vec![
            d("mask-image", "none"),
            d("mask-origin", "border-box"),
            d("mask-clip", "content-box"),
        ];
        assert_eq!(s(&two_box).as_deref(), Some("border-box content-box"));
        // no-clip 单写（origin 初值省，'border-box no-clip' → 'no-clip'）。
        let noclip = vec![
            d("mask-image", "none"),
            d("mask-origin", "border-box"),
            d("mask-clip", "no-clip"),
        ];
        assert_eq!(s(&noclip).as_deref(), Some("no-clip"));
        // composite/mode 初值省（'url(...) add' → 'url(...)'、'none alpha' → 'alpha'）。
        let add = vec![d("mask-image", "url(\"https://x/\")"), d("mask-composite", "add")];
        assert_eq!(s(&add).as_deref(), Some("url(\"https://x/\")"));
        let alpha = vec![d("mask-image", "none"), d("mask-mode", "alpha")];
        assert_eq!(s(&alpha).as_deref(), Some("alpha"));
        // 语料复杂双层 canonical 全形。
        let complex = vec![
            d("mask-image", "none, linear-gradient(to left bottom, red, blue)"),
            d("mask-position", "1px 2px, 0% 0%"),
            d("mask-size", "contain, auto"),
            d("mask-repeat", "space round, repeat"),
            d("mask-origin", "view-box, stroke-box"),
            d("mask-clip", "no-clip, stroke-box"),
            d("mask-composite", "intersect, add"),
            d("mask-mode", "match-source, luminance"),
        ];
        assert_eq!(
            s(&complex).as_deref(),
            Some(
                "1px 2px / contain space round view-box no-clip intersect, \
                 linear-gradient(to left bottom, red, blue) stroke-box luminance"
            )
        );
        // 长手直查落空时 raw 简写声明遮蔽展开（attr 车道原文域）。
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("mask: url(\"https://x/\") add", "mask"),
            "url(\"https://x/\")"
        );
        // css-wide 原样回。
        assert_eq!(
            gap_rule_shorthand_reconstruct_from_style("mask: inherit", "mask"),
            "inherit"
        );
    }
}

#[cfg(test)]
mod corner_family_expand_tests {
    use super::corner_family_expand_json;

    /// CS-1b C1（css-borders-4 §corner-shaping mega 简写组→角镜像）：1 组输入
    /// 四角全写（修复前 order 值同时充当组号与角号，TR/BR/BL 永不写＝
    /// corner-computed 14F 根因）。
    #[test]
    fn mega_one_group_writes_all_four_corners() {
        let j = corner_family_expand_json("corner", "4px 5% round").expect("mega 臂");
        let pairs: Vec<(String, String)> = serde_json::from_str(&j).unwrap();
        assert_eq!(pairs.len(), 8, "四角 × (radius+shape)，got {pairs:?}");
        let corner_names = ["top-left", "top-right", "bottom-right", "bottom-left"];
        for (i, cn) in corner_names.iter().enumerate() {
            assert_eq!(
                pairs[i * 2],
                (format!("border-{cn}-radius"), "4px 5%".to_string()),
                "角 {cn} radius 对"
            );
            assert_eq!(
                pairs[i * 2 + 1],
                (format!("corner-{cn}-shape"), "round".to_string()),
                "角 {cn} shape 对"
            );
        }
    }

    /// CS-1b C1 三组镜像 [0,1,2,1]：TR 与 BL 同组（g1），BR 取 g2。
    #[test]
    fn mega_three_groups_mirror_tr_bl() {
        let j = corner_family_expand_json("corner", "10px 10% round / 10px 20% bevel / 16px round").expect("mega 臂");
        let pairs: Vec<(String, String)> = serde_json::from_str(&j).unwrap();
        assert_eq!(pairs.len(), 8);
        assert_eq!(
            pairs[2],
            ("border-top-right-radius".to_string(), "10px 20%".to_string())
        );
        assert_eq!(pairs[3], ("corner-top-right-shape".to_string(), "bevel".to_string()));
        assert_eq!(pairs[4], ("border-bottom-right-radius".to_string(), "16px".to_string()));
        assert_eq!(pairs[5], ("corner-bottom-right-shape".to_string(), "round".to_string()));
        assert_eq!(
            pairs[6],
            ("border-bottom-left-radius".to_string(), "10px 20%".to_string())
        );
        assert_eq!(pairs[7], ("corner-bottom-left-shape".to_string(), "bevel".to_string()));
    }
}

#[cfg(test)]
mod knife_k212_flex_cssom_tests {
    use super::flex_shorthand_expand_json;

    /// 刀 k212 钉测：shim inline 通道展开站（`flex_shorthand_expand_json`）。
    /// WPT css-sizing stretch/parsing.html `test_shorthand_value('flex',
    /// '1 0 stretch', …)` 期望对逐形锚定（DOA 预核后落库）：合法三值形
    /// → 3 长手 JSON 对；空值 → 3 清名单；非法形（grow/shrink 非 number、
    /// basis 非文法）→ `[["flex",""]]` 清键不走 shim 兜底原文落库。
    #[test]
    fn knife_k212_flex_expand_json_verdicts() {
        // k38444 前置钉：flex-basis 写面文法门 canonical 矩阵（shim
        // `__zw_flex_basis_normalize_decl` 委托宿主——非法 'null' 拒 / 裸零
        // '0px' canonical / CSS-wide 小写 / var() 保形 / stretch() 函数式过门）。
        {
            use super::flex_basis_normalize_decl;
            // flex-basis-invalid 5 钉（拒收面——k38443 期原文回显缺口）。
            for bad in ["none", "auto content", "-1px", "-2%", "3px 4%"] {
                assert_eq!(flex_basis_normalize_decl(bad), "null", "bad={bad}");
            }
            // stretch() 函数式：合法过门保形 / 非法内参拒。
            assert_eq!(flex_basis_normalize_decl("stretch(10px)"), "stretch(10px)");
            assert_eq!(
                flex_basis_normalize_decl("stretch(calc(10% - 0.5em))"),
                "stretch(calc(10% - 0.5em))"
            );
            assert_eq!(flex_basis_normalize_decl("stretch(-10px)"), "null");
            assert_eq!(flex_basis_normalize_decl("stretch(auto)"), "null");
            assert_eq!(flex_basis_normalize_decl("stretch()"), "null");
            // calc-size()：合法尺寸槽形保形（apply 层承载），非法形态拒收。
            assert_eq!(
                flex_basis_normalize_decl("calc-size(any, 357px)"),
                "calc-size(any, 357px)"
            );
            assert_eq!(
                flex_basis_normalize_decl("calc-size(max-content, 31%)"),
                "calc-size(max-content, 31%)"
            );
            assert_eq!(
                flex_basis_normalize_decl("calc-size(min-content, size / 2)"),
                "calc-size(min-content, size / 2)"
            );
            assert_eq!(flex_basis_normalize_decl("calc-size(bogus, 10px)"), "null");
            assert_eq!(
                flex_basis_normalize_decl("calc(foo + calc-size(any, 10px))"),
                "null"
            );
            // fit-content 函数式非法内参拒（负/auto/空）。
            assert_eq!(flex_basis_normalize_decl("fit-content(-10px)"), "null");
            assert_eq!(flex_basis_normalize_decl("fit-content(auto)"), "null");
            assert_eq!(flex_basis_normalize_decl("fit-content()"), "null");
            // 裸零数字面 canonical "0px"（k38443 原臂语义收编）。
            for zero in ["0", "0.0", "-0", "+0", "0e2"] {
                assert_eq!(flex_basis_normalize_decl(zero), "0px", "zero={zero}");
            }
            // CSS-wide 小写回显 / var() 保形 / 合法值保形。
            assert_eq!(flex_basis_normalize_decl("INHERIT"), "inherit");
            assert_eq!(flex_basis_normalize_decl("var(--b)"), "var(--b)");
            assert_eq!(flex_basis_normalize_decl("10px"), "10px");
            assert_eq!(flex_basis_normalize_decl("fit-content"), "fit-content");
            // 引擎腿空串入参防护（shim `_fbCore !== ''` 先剥，直调兜底）。
            assert_eq!(flex_basis_normalize_decl(""), "null");
        }
        // 目标形：`1 0 stretch`（stretch/parsing.html :33 原样）。
        let j = flex_shorthand_expand_json("1 0 stretch");
        let pairs: Vec<(String, String)> = serde_json::from_str(&j).expect("json");
        assert_eq!(
            pairs,
            vec![
                ("flex-grow".to_string(), "1".to_string()),
                ("flex-shrink".to_string(), "0".to_string()),
                ("flex-basis".to_string(), "stretch".to_string())
            ]
        );
        // 数字基、auto 基同站放行（同页控制形）。
        let j2 = flex_shorthand_expand_json("1 0%");
        let p2: Vec<(String, String)> = serde_json::from_str(&j2).expect("json2");
        assert_eq!(p2[2], ("flex-basis".to_string(), "0%".to_string()));
        let j3 = flex_shorthand_expand_json("1 auto");
        let p3: Vec<(String, String)> = serde_json::from_str(&j3).expect("json3");
        assert_eq!(p3[2], ("flex-basis".to_string(), "auto".to_string()));
        // 关键字 none/auto/initial 全经 expand_flex 文法内。
        let j4 = flex_shorthand_expand_json("none");
        let p4: Vec<(String, String)> = serde_json::from_str(&j4).expect("json4");
        assert_eq!(
            p4,
            vec![
                ("flex-grow".to_string(), "0".to_string()),
                ("flex-shrink".to_string(), "0".to_string()),
                ("flex-basis".to_string(), "auto".to_string())
            ]
        );
        // 空值 → 3 长手清名单（remove 语义）。
        let je = flex_shorthand_expand_json("");
        let pe: Vec<(String, String)> = serde_json::from_str(&je).expect("json-empty");
        assert_eq!(
            pe,
            vec![
                ("flex-grow".to_string(), "".to_string()),
                ("flex-shrink".to_string(), "".to_string()),
                ("flex-basis".to_string(), "".to_string())
            ]
        );
        // 非法形：basis 位非文法 / 复合被 basis 拆分
        // → `[["flex",""]]` 清键（expand 返回空，不落原文垃圾声明）。
        // k38443：`stretch 1 2` 在 `||` 文法下是合法 basis-first 形（stretch 为
        // basis 分量，number 复合后置），原「grow 位非 number」判读随逐位式实现作废。
        let js = flex_shorthand_expand_json("stretch 1 2");
        let ps: Vec<(String, String)> = serde_json::from_str(&js).expect("json-stretch");
        assert_eq!(
            ps,
            vec![
                ("flex-grow".to_string(), "1".to_string()),
                ("flex-shrink".to_string(), "2".to_string()),
                ("flex-basis".to_string(), "stretch".to_string())
            ]
        );
        assert_eq!(flex_shorthand_expand_json("1 bogus auto"), r#"[["flex",""]]"#);
        assert_eq!(flex_shorthand_expand_json("1 0 bogus"), r#"[["flex",""]]"#);
    }
}

/// ── 刀 k38416：flex-flow inline 写读面（css-flexbox-2 §5.3）──────────
/// 串化形逐项 Chromium oracle 实证（headless 2026-12-24，css-flexbox-2
/// balance 族 flex-flow-valid/invalid 页判官）。
#[cfg(test)]
mod k38416_flex_flow_cssom_tests {
    use super::*;

    #[test]
    fn test_flex_flow_expand_json_k38416() {
        // balance 单独出现：direction 落初值 row、wrap 落最短形
        assert_eq!(
            flex_flow_shorthand_expand_json("balance"),
            r#"[["flex-direction","row"],["flex-wrap","balance"]]"#
        );
        // 任意序组合＋wrap 分量连续匹配；非法 nowrap|balance 互斥随 longhand 文法
        assert_eq!(
            flex_flow_shorthand_expand_json("column wrap-reverse balance"),
            r#"[["flex-direction","column"],["flex-wrap","wrap-reverse balance"]]"#
        );
        assert_eq!(
            flex_flow_shorthand_expand_json("balance wrap row"),
            r#"[["flex-direction","row"],["flex-wrap","balance"]]"#
        );
        // wrap 分量省略落初值 nowrap
        assert_eq!(
            flex_flow_shorthand_expand_json("column"),
            r#"[["flex-direction","column"],["flex-wrap","nowrap"]]"#
        );
        assert_eq!(
            flex_flow_shorthand_expand_json("wrap row balance"),
            r#"[["flex-flow",""]]"#
        );
        assert_eq!(
            flex_flow_shorthand_expand_json("nowrap balance"),
            r#"[["flex-flow",""]]"#
        );
        // css-wide/var() 让位返空串（简写名 raw 存储）
        assert_eq!(flex_flow_shorthand_expand_json("inherit"), "");
        assert_eq!(flex_flow_shorthand_expand_json("var(--x)"), "");
        // 空值 = 双长手清名单
        assert_eq!(
            flex_flow_shorthand_expand_json(""),
            r#"[["flex-direction",""],["flex-wrap",""]]"#
        );
    }

    #[test]
    fn test_flex_flow_reconstruct_k38416() {
        // wrap 初值 nowrap：direction 恒发（`row nowrap`→"row"、`column nowrap`→"column"）
        assert_eq!(
            flex_flow_shorthand_reconstruct("flex-direction: row; flex-wrap: nowrap"),
            "row"
        );
        assert_eq!(
            flex_flow_shorthand_reconstruct("flex-direction: column; flex-wrap: nowrap"),
            "column"
        );
        // wrap 非初值：direction 初值 row 省略
        assert_eq!(
            flex_flow_shorthand_reconstruct("flex-direction: row; flex-wrap: balance"),
            "balance"
        );
        assert_eq!(
            flex_flow_shorthand_reconstruct("flex-direction: row; flex-wrap: wrap"),
            "wrap"
        );
        assert_eq!(
            flex_flow_shorthand_reconstruct("flex-direction: column; flex-wrap: balance"),
            "column balance"
        );
        assert_eq!(
            flex_flow_shorthand_reconstruct("flex-direction: row-reverse; flex-wrap: wrap-reverse balance"),
            "row-reverse wrap-reverse balance"
        );
        // 缺任一长手 → 空串（CSSOM 简写 getter 空值语义）
        assert_eq!(flex_flow_shorthand_reconstruct("flex-direction: row"), "");
        assert_eq!(flex_flow_shorthand_reconstruct(""), "");
    }
}
