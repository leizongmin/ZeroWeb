//! CSS 简写属性展开。
//!
//! 将 CSS 简写属性（如 `margin: 10px`）展开为对应的长属性列表
//! （如 `margin-top: 10px; margin-right: 10px; ...`）。
//!
//! 展开在级联之前，确保简写属性与长属性的特异性竞争正确处理。

use crate::computed::contains_var_function;

// zw-random-pending（kc5r88 Arm B 刀面指纹）：random()/random-item() 简写值
// pending-substitution 域——bin 内 strings 可验（r82/r87 DCE 课：const 未引用
// 不物化，#[used] static 才落产物）。
#[used]
#[allow(dead_code)]
static KC5R88_RANDOM_PENDING_MARKER: [u8; 28] = *b"zw-random-pending-2026-11-24";

/// 匹配声明类型：(属性名, 属性值, 是否 important, 特异性)
type MatchingDecl = (String, String, bool, (u32, u32, u32));
pub(crate) mod background;
use background::expand_background;
mod mask;
use mask::expand_mask;
mod transition;
use transition::{expand_animation, expand_transition};
pub mod place;

/// 是否为简写层支持的 CSS-wide 关键字（inherit/initial/unset，大小写不敏感）。
///
/// 简写层仅对这三个关键字做整体展开；`revert` 由级联层另行处理，故此处不含。
/// CSS 关键字大小写不敏感（CSS Syntax §：keyword），且简写收到的 value 是级联直传的
/// 原始声明值（parser 仅 lowercase 属性名，不 lowercase 值），故必须用 eq_ignore_ascii_case。
///
/// 覆盖**全部 5 个 CSS-wide 关键字**（inherit/initial/unset/revert/revert-layer，CSS Cascading
/// 4 §? / 5 §6.1），与 `cascade::is_css_wide_keyword` 对齐。R2422 修正：此前仅列前 3 个，
/// 漏 revert/revert-layer——致依赖本 helper 的简写展开器（border 全写/轴/单边、background、
/// text-emphasis）对 `border: revert`/`background: revert-layer` 等跳过 keyword 分支 → 落值解析
/// 失败 → 整条声明静默丢弃（driving: css-cascade inline-style-background.html `background:revert`）。
fn matches_css_wide_keyword(value: &str) -> bool {
    let v = value.trim();
    v.eq_ignore_ascii_case("inherit")
        || v.eq_ignore_ascii_case("initial")
        || v.eq_ignore_ascii_case("unset")
        || v.eq_ignore_ascii_case("revert")
        || v.eq_ignore_ascii_case("revert-layer")
}

/// CSS-wide 关键字透传到所有给定 longhand（R2464 shorthand+wide-keyword gap class）。
///
/// token-classifying 简写（flex-flow/flex/transition/column-rule/animation/border-image）
/// 的 expander 会把 wide keyword 当未知 token 分类失败 → 各 longhand 取默认值。本助手
/// 在 expander 顶部短路：wide keyword → 等价于对所有 longhand 各发一条 `<longhand>: <keyword>`
/// 声明（镜像 R2354 border 助手，语义 = cascade 各 longhand 独立解析关键字）。
fn wide_keyword_to_longhands(
    value: &str,
    longhands: &[&str],
    important: bool,
    specificity: (u32, u32, u32),
) -> Vec<MatchingDecl> {
    longhands
        .iter()
        .map(|p| (p.to_string(), value.to_string(), important, specificity))
        .collect()
}

/// k271：属性是否为本模块在册简写（CSSOM 支持性查询臂——`known_properties()`
/// 长手注册表不含简写名，`CSS.supports('margin: <css-wide 关键字>')` 对简写
/// 恒 false；级联 5 §css-wide-keywords 关键字对简写同受理。驱动：
/// revert-rule-in-fallback `CSS.supports('margin:revert-rule')` 前置门）。
/// 覆盖面与 [`pending_shorthand_longhands`] 表同域（`all` 等表外简写仍
/// false——FIXME: 随表扩展）。
/// <https://drafts.csswg.org/css-cascade-5/#default-keyword>
pub fn is_shorthand_property(property: &str) -> bool {
    pending_shorthand_longhands(property).is_some()
}

/// R2873：常见简写属性展开后的长属性名集合（用于 `var()` pending-substitution）。
///
/// 仅覆盖常见简写。未列出的简写在值含 `var()` 时走既有「展开失败 → 丢弃」行为（无回归，
/// 仅是该项不享受 pending-substitution）。
fn pending_shorthand_longhands(property: &str) -> Option<&'static [&'static str]> {
    Some(match property {
        "margin" => &["margin-top", "margin-right", "margin-bottom", "margin-left"],
        "padding" => &["padding-top", "padding-right", "padding-bottom", "padding-left"],
        "border-width" => &[
            "border-top-width",
            "border-right-width",
            "border-bottom-width",
            "border-left-width",
        ],
        "border-style" => &[
            "border-top-style",
            "border-right-style",
            "border-bottom-style",
            "border-left-style",
        ],
        "border-color" => &[
            "border-top-color",
            "border-right-color",
            "border-bottom-color",
            "border-left-color",
        ],
        "border" => &[
            "border-top-width",
            "border-top-style",
            "border-top-color",
            "border-right-width",
            "border-right-style",
            "border-right-color",
            "border-bottom-width",
            "border-bottom-style",
            "border-bottom-color",
            "border-left-width",
            "border-left-style",
            "border-left-color",
        ],
        "border-top" => &["border-top-width", "border-top-style", "border-top-color"],
        "border-right" => &["border-right-width", "border-right-style", "border-right-color"],
        "border-bottom" => &["border-bottom-width", "border-bottom-style", "border-bottom-color"],
        "border-left" => &["border-left-width", "border-left-style", "border-left-color"],
        "border-inline-start" => &[
            "border-inline-start-width",
            "border-inline-start-style",
            "border-inline-start-color",
        ],
        "border-inline-end" => &[
            "border-inline-end-width",
            "border-inline-end-style",
            "border-inline-end-color",
        ],
        "border-block-start" => &[
            "border-block-start-width",
            "border-block-start-style",
            "border-block-start-color",
        ],
        "border-block-end" => &[
            "border-block-end-width",
            "border-block-end-style",
            "border-block-end-color",
        ],
        "border-inline" => &[
            "border-inline-start-width",
            "border-inline-start-style",
            "border-inline-start-color",
            "border-inline-end-width",
            "border-inline-end-style",
            "border-inline-end-color",
        ],
        "border-block" => &[
            "border-block-start-width",
            "border-block-start-style",
            "border-block-start-color",
            "border-block-end-width",
            "border-block-end-style",
            "border-block-end-color",
        ],
        "border-radius" => &[
            "border-top-left-radius",
            "border-top-right-radius",
            "border-bottom-right-radius",
            "border-bottom-left-radius",
        ],
        // R5181：border-*-radius 侧边简写（css-borders-4 §3.6.1 corner-sizing，
        // tentative）→ 该侧两角的物理 longhand。
        "border-top-radius" => &["border-top-left-radius", "border-top-right-radius"],
        "border-right-radius" => &["border-top-right-radius", "border-bottom-right-radius"],
        "border-bottom-radius" => &["border-bottom-left-radius", "border-bottom-right-radius"],
        "border-left-radius" => &["border-top-left-radius", "border-bottom-left-radius"],
        "border-block-start-radius" => &["border-top-left-radius", "border-top-right-radius"],
        "border-block-end-radius" => &["border-bottom-left-radius", "border-bottom-right-radius"],
        "border-inline-start-radius" => &["border-top-left-radius", "border-bottom-left-radius"],
        "border-inline-end-radius" => &["border-top-right-radius", "border-bottom-right-radius"],
        "inset" => &["top", "right", "bottom", "left"],
        "scroll-margin" => &[
            "scroll-margin-top",
            "scroll-margin-right",
            "scroll-margin-bottom",
            "scroll-margin-left",
        ],
        "scroll-padding" => &[
            "scroll-padding-top",
            "scroll-padding-right",
            "scroll-padding-bottom",
            "scroll-padding-left",
        ],
        "gap" => &["gap", "row-gap", "column-gap"],
        "overflow" => &["overflow-x", "overflow-y"],
        "overscroll-behavior" => &["overscroll-behavior-x", "overscroll-behavior-y"],
        "flex" => &["flex-grow", "flex-shrink", "flex-basis"],
        "flex-flow" => &["flex-direction", "flex-wrap"],
        "background" => &[
            "background-image",
            "background-position",
            "background-size",
            "background-repeat",
            "background-attachment",
            "background-origin",
            "background-clip",
            "background-color",
        ],
        "font" => &["font-style", "font-weight", "font-size", "line-height", "font-family"],
        "text-decoration" => &[
            "text-decoration-line",
            "text-decoration-style",
            "text-decoration-color",
            "text-decoration-thickness",
        ],
        "text-emphasis" => &["text-emphasis-style", "text-emphasis-color"],
        "text-box" => &["text-box-trim", "text-box-edge"],
        "list-style" => &["list-style-image", "list-style-position", "list-style-type"],
        "outline" => &["outline-width", "outline-style", "outline-color"],
        "columns" => &["column-count", "column-width", "column-height"],
        "column-rule" => &["column-rule-width", "column-rule-style", "column-rule-color"],
        "row-rule" => &["row-rule-width", "row-rule-style", "row-rule-color"],
        "rule" => &[
            "column-rule-width",
            "row-rule-width",
            "column-rule-style",
            "row-rule-style",
            "column-rule-color",
            "row-rule-color",
        ],
        "rule-width" => &["column-rule-width", "row-rule-width"],
        "rule-style" => &["column-rule-style", "row-rule-style"],
        "border-image" => &[
            "border-image-source",
            "border-image-slice",
            "border-image-width",
            "border-image-outset",
            "border-image-repeat",
        ],
        "mask-border" => &[
            "mask-border-source",
            "mask-border-slice",
            "mask-border-width",
            "mask-border-outset",
            "mask-border-repeat",
        ],
        "animation" => &[
            "animation-name",
            "animation-duration",
            "animation-timing-function",
            "animation-delay",
            "animation-iteration-count",
            "animation-direction",
            "animation-fill-mode",
            "animation-play-state",
        ],
        // css-scroll-animations-1 §animation-range：`<single-animation-range>#`
        // 展开为 start/end 长手列表（逗号段逐段对位）。
        "animation-range" => &["animation-range-start", "animation-range-end"],
        "timeline-trigger" => &[
            "timeline-trigger-name",
            "timeline-trigger-source",
            "timeline-trigger-activation-range-start",
            "timeline-trigger-activation-range-end",
            "timeline-trigger-active-range-start",
            "timeline-trigger-active-range-end",
        ],
        "scroll-timeline" => &["scroll-timeline-name", "scroll-timeline-axis"],
        "view-timeline" => &["view-timeline-name", "view-timeline-axis", "view-timeline-inset"],
        "transition" => &[
            "transition-property",
            "transition-duration",
            "transition-timing-function",
            "transition-delay",
        ],
        "place-items" => &["align-items", "justify-items"],
        "place-content" => &["align-content", "justify-content"],
        "place-self" => &["align-self", "justify-self"],
        "grid-column" => &["grid-column-start", "grid-column-end"],
        "grid-row" => &["grid-row-start", "grid-row-end"],
        "grid-template" => &["grid-template-areas", "grid-template-rows", "grid-template-columns"],
        // CSS Grid Lanes 简写（刀 GRID-LANES-REGISTER）：k271 css-wide 门
        // （CSS.supports('grid-lanes','inherit')）与 var() pending-substitution 面。
        "grid-lanes" => &[
            "grid-template-areas",
            "grid-template-rows",
            "grid-template-columns",
            "grid-lanes-direction",
        ],
        "margin-block" => &["margin-block-start", "margin-block-end"],
        "margin-inline" => &["margin-inline-start", "margin-inline-end"],
        "padding-block" => &["padding-block-start", "padding-block-end"],
        "padding-inline" => &["padding-inline-start", "padding-inline-end"],
        "inset-block" => &["inset-block-start", "inset-block-end"],
        "inset-inline" => &["inset-inline-start", "inset-inline-end"],
        _ => return None,
    })
}

/// R2873：pending-substitution 标记前缀（SOH 分隔，CSS 值不可能出现 SOH）。
///
/// 标记格式：`\x01zwsp\x01{shorthand}\x01{raw_value}`。`raw_value` 仍含未解析的 `var()`；
/// 经 `resolve_env_and_var` 处理后 `var()` 被代入，前缀结构保持不变。
pub(crate) const ZWSP_SENTINEL_PREFIX: &str = "\x01zwsp\x01";

/// R2873：var() pending-substitution 第二阶段——在 `var()` 解析后，把标记为 pending 的
/// 长属性用解析后的简写值重新展开并应用回该长属性。
///
/// 规范语义（CSS Variables §2 + CSS Cascade）：含 `var()` 的简写在解析期无法展开，故把
/// 简写的每个长属性设为携带原简写文本的「pending substitution value」，各自独立参与级联；
/// `var()` 解析后，用代入后的简写值重新展开，并应用到「仍是 pending 标记」的长属性
/// （被显式长属性 cascade 覆盖的，值已不是标记，自然跳过——等价于显式长属性胜出）。
///
/// kill-switch：`ZW_SHORTHAND_VAR=0` 关闭（回退到旧行为）。
///
/// zw-random-pending 交互（kc5r88 Arm B）：random 哨兵 payload 在 4.6（首趟）
/// 时仍含 random 函数 → [`expand_one`] pending gate 复燃 → 返回哨兵形原样回插
///（幂等保哨兵）；4.7 substitute_random_values 代入 payload 具体化后，第二趟
///（lib.rs 4.85 站）gate 不再命中 → 正常展开落长属性。代入失败（fail-closed
/// 保原文/%-echo 保留形）payload 仍含 random → 哨兵永续 → apply 拒 → 初始值
///（IACVT 等价，与首趟展开失败丢弃 outcome 恒等）。
pub fn expand_pending_shorthands(
    mut resolved: std::collections::HashMap<String, String>,
) -> std::collections::HashMap<String, String> {
    if !crate::env_cache::default_on("ZW_SHORTHAND_VAR") {
        return resolved;
    }
    let mut updates: Vec<(String, Option<String>)> = Vec::new();
    for (prop, val) in resolved.iter() {
        let Some(rest) = val.strip_prefix(ZWSP_SENTINEL_PREFIX) else {
            continue;
        };
        let Some(delim) = rest.find('\x01') else {
            continue;
        };
        let shorthand = &rest[..delim];
        // raw 已经 resolve_env_and_var 处理（var() 已代入）；仍含 var() = 解析失败 → 展开必失败。
        let raw = &rest[delim + 1..];
        // k274（css-variables-1 §substitute-a-var）：替换产物以空白起始/收尾是
        // 合法形——空值自定义属性代入后 `var(--e) green` → " green"。R2127
        // 首尾空白守卫约束的是级联声明原文（consume_declaration deferred-ws
        // 已保证无首尾空白 token），替换产物不受该不变式约束——trim 后交
        // expand_one；转义空白形（`\0020 ` 文本形）不含字面空白字符，trim
        // 零影响。产物整值空白/空 → trim 后空串 → 简写解析失败 → 长属性
        // 移除（IACVT 同既有口径）。
        // <https://drafts.csswg.org/css-variables-1/#substitute-a-var>
        let expanded = expand_one(shorthand, raw.trim(), false, (0, 0, 0));
        let new_val = expanded
            .iter()
            .find(|(p, _, _, _)| p == prop)
            .map(|(_, v, _, _)| v.clone());
        updates.push((prop.clone(), new_val));
    }
    for (prop, new_val) in updates {
        match new_val {
            Some(v) => {
                resolved.insert(prop, v);
            }
            // 简写重新展开未产生该长属性（代入后值非法）→ 该长属性按未声明处理
            //（取 initial/inherit，与规范 invalid-at-computed-time 一致）。
            None => {
                resolved.remove(&prop);
            }
        }
    }
    resolved
}

/// 展开简写属性声明。
///
/// 遍历所有匹配声明，将简写属性展开为长属性列表。
/// 非简写属性原样保留。
///
/// # 参数
///
/// - `declarations` — 原始匹配声明列表
///
/// # 返回值
///
/// 展开后的声明列表（所有属性均为长属性）
/// 展开单个简写为 `(property, value)` 长手列表（动画回写通道复用，跳过
/// 级联 specificity/important 细节）。非简写返回自身单条；非法简写返回空。
pub fn expand_shorthand(property: &str, value: &str) -> Vec<(String, String)> {
    expand_one(property, value, false, (0, 0, 0))
        .into_iter()
        .map(|(p, v, _, _)| (p, v))
        .collect()
}

/// 批量展开简写声明列表（逐条 [`expand_shorthand`]，保序输出长手列表；
/// 样式热路径消费方按声明原始顺序扩展）。
pub fn expand_shorthands(declarations: &[MatchingDecl]) -> Vec<MatchingDecl> {
    let mut result = Vec::with_capacity(declarations.len() * 2);

    for (property, value, important, specificity) in declarations {
        let expanded = expand_one(property, value, *important, *specificity);
        result.extend(expanded);
    }

    result
}

/// 展开单个声明。
fn expand_one(property: &str, value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    // R2920：vendor 前缀 shorthand 别名 canonical 化——须在简写展开前（即 expand_one 顶部）
    // 规范化。否则 `-webkit-flex`/`-webkit-transition`/`-webkit-animation` 落到下方 match 无对应
    // 分支 → 当非简写透传 → 经 cascade canonical_property_name 规范化为标准名时已是简写 →
    // apply 阶段无简写匹配（apply 只消费 longhand）→ 静默 no-op。longhand -webkit- 别名
    //（user-select/transform 簇等）在 cascade canonical_property_name 处理（R2919/R2920），不
    // 经此路径。仅显式列安全 1:1 简写别名（值语法与标准完全一致）；`-webkit-border-radius`/
    // `-webkit-background` 历史值语法差异（per-corner/elliptical/no-suffix）故排除。
    let property = match property {
        "-webkit-flex" => "flex",
        "-webkit-transition" => "transition",
        "-webkit-animation" => "animation",
        // R5157：gap 簇 legacy 别名（css-align-3 §8 gap 属性 Legacy alias：grid-gap/
        // grid-row-gap/grid-column-gap，值语法与标准名完全一致）。grid-gap 为 1:1 简写
        // 别名，须在简写展开前 canonical 化——否则落下方 match 无分支 → 当 longhand
        // 透传 → apply 无 "grid-gap" 槽位 → 静默 no-op（contain-size-grid-002 的
        // `grid-gap: 20px` 实证 row_gap/column_gap 全落初始值）。grid-row-gap/
        // grid-column-gap 为 longhand 别名，canonical 化后经 `_ =>` 透传路径正常应用。
        // driving: css/css-contain/contain-size-grid-002。
        "grid-gap" => "gap",
        "grid-row-gap" => "row-gap",
        "grid-column-gap" => "column-gap",
        other => other,
    };
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    // 简写值首尾空白守卫：consume_declaration 的 deferred-ws（R2127）已保证声明值
    // 无首尾空白 **token**，故值字符串首尾若出现空白，必来自转义序列（如
    // `background:\0020red` → 单个 ident `" red"`）。简写展开用 split_whitespace
    // 重新切分值串，会把这种转义空白当分隔符剥掉（`" red"`→`"red"`），误把非法
    // 颜色当合法应用。此处直接丢弃整个简写声明（与 chromium 一致：含转义首尾空白
    // 的简写值视为非法）。长属性（color 等）不经此路径，由 apply/parse_color 不 trim
    // 自行拒绝（R2127）。driving：escapes-014/015/016（与 R2132 tokenizer `\` 路由联合）。
    // k295：custom property 豁免——其值＝`<declaration-value>?` 原文（含纯空白
    // 值＝单空格形，WPT variable-definition「white space value」判例），不经
    // 简写展开（`_ =>` 透传无 split_whitespace 重切风险），守卫机理不适用。
    if !property.starts_with("--") && (value.starts_with(char::is_whitespace) || value.ends_with(char::is_whitespace)) {
        return vec![];
    }

    // R2873：CSS 变量在简写值中的 pending-substitution。简写在 cascade 前展开，但含
    // `var()` 的值此时无法解析（var 在 cascade 后才解析），强行展开会丢弃整条简写
    // （driving：css-variables vars-font-shorthand-001 / vars-background-shorthand-001 /
    // wide-keyword-fallback-001 的 `border-style: var(--unknown, inherit)`）。改为把简写
    // 的每个长属性标记为 pending（携带原简写名+原值），var() 解析后由
    // `expand_pending_shorthands` 重新展开。kill-switch：`ZW_SHORTHAND_VAR=0`。
    //
    // zw-random-pending（wptfyi-css kc5r88 Arm B）：random()/random-item() 函数形
    // 同构并入 pending 域（css-values-5 §9 arbitrary substitution——random 与 var
    // 同属 parse 期不可解的代入函数）。rect/家族解析器拒函数 token，强行展开丢弃
    // 整条简写（random-computed margin 组/random-item-nested b0 5F 实证）。random
    // 代入在 4.7 站（4.6 之后），故 4.6 重展开时 gate 复燃幂等保哨兵，4.7 代入
    // payload 后由 4.85 第二趟展开落长属性（lib.rs compute 管线）。词级粗扫
    // `crate::decl_value_has_random`（假阳值本就非法 → 哨兵落 apply 拒 → 初始值，
    // 与丢弃路径 outcome 恒等）。kill-switch 与 var 臂同域。
    // <https://drafts.csswg.org/css-values-5/#random-evaluating>
    if crate::env_cache::default_on("ZW_SHORTHAND_VAR")
        && (contains_var_function(value)
            || crate::decl_value_has_random(value)
            // css-mixins-1 §3：`<dashed-function>` 替换函数形（k125）同构并入
            // pending 域——替换站 4.755 在 4.6 之后、4.85 二趟展开之前，哨兵
            // 4.6 复燃幂等保形，代入后由 4.85 落长属性（kc5r88 random 臂同
            // 型）。族解析器拒函数 token，强展开丢弃整条简写（dashed-
            // function-standard-property padding 键探针实证）。
            // https://drafts.csswg.org/css-mixins-1/#substitute-a-dashed-function
            || crate::custom_function::has_dashed_function_call(value))
        && let Some(longhands) = pending_shorthand_longhands(property)
    {
        let sentinel = format!("{ZWSP_SENTINEL_PREFIX}{property}\x01{value}");
        return longhands.iter().map(|lh| mk(lh, &sentinel)).collect();
    }

    match property {
        // ── 4 边简写 ──
        "margin" => {
            // https://drafts.csswg.org/css-box-4/#margin-physical
            let Some((t, r, b, l)) = (if matches_css_wide_keyword(value) {
                parse_rect_values(value)
            } else {
                parse_rect_values_with(value, is_margin_rect_value)
            }) else {
                return vec![];
            };
            vec![
                mk("margin-top", t),
                mk("margin-right", r),
                mk("margin-bottom", b),
                mk("margin-left", l),
            ]
        }
        "padding" => {
            // https://drafts.csswg.org/css-box-4/#padding-physical
            let Some((t, r, b, l)) = (if matches_css_wide_keyword(value) {
                parse_rect_values(value)
            } else {
                parse_rect_values_with(value, is_padding_rect_value)
            }) else {
                return vec![];
            };
            vec![
                mk("padding-top", t),
                mk("padding-right", r),
                mk("padding-bottom", b),
                mk("padding-left", l),
            ]
        }

        // ── border 边简写 ──
        // https://drafts.csswg.org/css-backgrounds-3/#border-width
        // https://drafts.csswg.org/css-backgrounds-3/#border-style
        // https://drafts.csswg.org/css-backgrounds-3/#border-color
        "border-width" => {
            let Some((t, r, b, l)) = (if matches_css_wide_keyword(value) {
                parse_rect_values(value)
            } else {
                parse_rect_values_with(value, is_border_width_rect_value)
            }) else {
                return vec![];
            };
            vec![
                mk("border-top-width", t),
                mk("border-right-width", r),
                mk("border-bottom-width", b),
                mk("border-left-width", l),
            ]
        }
        "border-style" => {
            let Some((t, r, b, l)) = (if matches_css_wide_keyword(value) {
                parse_rect_values(value)
            } else {
                parse_rect_values_with(value, is_border_style_keyword)
            }) else {
                return vec![];
            };
            vec![
                mk("border-top-style", t),
                mk("border-right-style", r),
                mk("border-bottom-style", b),
                mk("border-left-style", l),
            ]
        }
        "border-color" => {
            let Some((t, r, b, l)) = (if matches_css_wide_keyword(value) {
                parse_rect_values(value)
            } else {
                parse_rect_values_with(value, looks_like_color)
            }) else {
                return vec![];
            };
            vec![
                mk("border-top-color", t),
                mk("border-right-color", r),
                mk("border-bottom-color", b),
                mk("border-left-color", l),
            ]
        }

        // ── 单边 border 简写 ──
        "border-top" => expand_border_side(
            value,
            "border-top-width",
            "border-top-style",
            "border-top-color",
            important,
            specificity,
        ),
        "border-right" => expand_border_side(
            value,
            "border-right-width",
            "border-right-style",
            "border-right-color",
            important,
            specificity,
        ),
        "border-bottom" => expand_border_side(
            value,
            "border-bottom-width",
            "border-bottom-style",
            "border-bottom-color",
            important,
            specificity,
        ),
        "border-left" => expand_border_side(
            value,
            "border-left-width",
            "border-left-style",
            "border-left-color",
            important,
            specificity,
        ),

        // ── border 逻辑属性简写（CSS Logical Properties §3）──
        // 展开为 logical longhand（border-{axis}-{side}-{width,style,color}），由
        // apply_advanced 按元素 computed writing-mode 映射到物理边。简写层不感知元素
        // 上下文，故只拆分组件、不做 logical→物理映射。
        "border-inline-start" => expand_border_side(
            value,
            "border-inline-start-width",
            "border-inline-start-style",
            "border-inline-start-color",
            important,
            specificity,
        ),
        "border-inline-end" => expand_border_side(
            value,
            "border-inline-end-width",
            "border-inline-end-style",
            "border-inline-end-color",
            important,
            specificity,
        ),
        "border-block-start" => expand_border_side(
            value,
            "border-block-start-width",
            "border-block-start-style",
            "border-block-start-color",
            important,
            specificity,
        ),
        "border-block-end" => expand_border_side(
            value,
            "border-block-end-width",
            "border-block-end-style",
            "border-block-end-color",
            important,
            specificity,
        ),

        // ── border 逻辑属性轴简写（CSS Logical Properties §3.1）──
        // https://drafts.csswg.org/css-logical-1/#border-shorthands
        // border-inline-width/style/color = 该轴 start+end 两边的同名组件，复用
        // expand_axis_logical（1 值两侧同、2 值 start/end），与 margin-inline 同模式。
        "border-inline-width" => expand_axis_logical_with(
            value,
            "border-inline-start-width",
            "border-inline-end-width",
            is_border_width_rect_value,
            important,
            specificity,
        ),
        "border-inline-style" => expand_axis_logical_with(
            value,
            "border-inline-start-style",
            "border-inline-end-style",
            is_border_style_keyword,
            important,
            specificity,
        ),
        "border-inline-color" => expand_axis_logical_with(
            value,
            "border-inline-start-color",
            "border-inline-end-color",
            looks_like_color,
            important,
            specificity,
        ),
        "border-block-width" => expand_axis_logical_with(
            value,
            "border-block-start-width",
            "border-block-end-width",
            is_border_width_rect_value,
            important,
            specificity,
        ),
        "border-block-style" => expand_axis_logical_with(
            value,
            "border-block-start-style",
            "border-block-end-style",
            is_border_style_keyword,
            important,
            specificity,
        ),
        "border-block-color" => expand_axis_logical_with(
            value,
            "border-block-start-color",
            "border-block-end-color",
            looks_like_color,
            important,
            specificity,
        ),
        // border-inline / border-block 全写：<'border-top-width'> || <'border-top-style'>
        // || <color>，应用于该轴 start+end 两边（6 个 logical longhand），见
        // expand_border_axis_logical。
        "border-inline" => expand_border_axis_logical(
            value,
            "border-inline-start",
            "border-inline-end",
            important,
            specificity,
        ),
        "border-block" => {
            expand_border_axis_logical(value, "border-block-start", "border-block-end", important, specificity)
        }

        // ── border 全写 ──
        "border" => expand_border_all(value, important, specificity),

        // ── overflow ──
        // 单值：同时应用于 overflow-x 和 overflow-y
        // 双值：第一个为 overflow-x，第二个为 overflow-y
        "overflow" => {
            let parts: Vec<&str> = value.split_whitespace().collect();
            if parts.is_empty()
                || parts.len() > 2
                || parts
                    .iter()
                    .any(|part| zero_css_parser::values::parse_overflow(part).is_none())
            {
                return vec![];
            }
            match parts.len() {
                1 => vec![mk("overflow-x", parts[0]), mk("overflow-y", parts[0])],
                2 => vec![mk("overflow-x", parts[0]), mk("overflow-y", parts[1])],
                _ => unreachable!(),
            }
        }

        // ── overscroll-behavior ──
        // 单值：同时应用于 overscroll-behavior-x 和 overscroll-behavior-y
        // 双值：第一个为 x，第二个为 y
        "overscroll-behavior" => {
            let parts: Vec<&str> = value.split_whitespace().collect();
            if parts.is_empty()
                || parts.len() > 2
                || parts
                    .iter()
                    .any(|part| zero_css_parser::values::parse_overscroll_behavior(part).is_none())
            {
                return vec![];
            }
            match parts.len() {
                1 => vec![
                    mk("overscroll-behavior-x", parts[0]),
                    mk("overscroll-behavior-y", parts[0]),
                ],
                2 => vec![
                    mk("overscroll-behavior-x", parts[0]),
                    mk("overscroll-behavior-y", parts[1]),
                ],
                _ => unreachable!(),
            }
        }

        // ── border-radius ──
        "border-radius" => expand_border_radius(value, important, specificity),

        // ── border-*-radius 侧边简写（R5181，css-borders-4 §3.6.1 corner-sizing，
        // tentative）── 值序为该侧两角（规范 prose）。物理侧书写模式无关；逻辑侧
        // FIXME: 此处按 horizontal-tb + ltr 固定映射物理角，垂直书写模式需按元素
        // computed writing-mode 映射——radius 无逻辑 longhand，不能走
        // border-inline-width 的 apply 层映射模式（简写层不感知元素上下文）。
        "border-top-radius" => expand_border_side_radius(
            value,
            "border-top-left-radius",
            "border-top-right-radius",
            important,
            specificity,
        ),
        "border-right-radius" => expand_border_side_radius(
            value,
            "border-top-right-radius",
            "border-bottom-right-radius",
            important,
            specificity,
        ),
        "border-bottom-radius" => expand_border_side_radius(
            value,
            "border-bottom-left-radius",
            "border-bottom-right-radius",
            important,
            specificity,
        ),
        "border-left-radius" => expand_border_side_radius(
            value,
            "border-top-left-radius",
            "border-bottom-left-radius",
            important,
            specificity,
        ),
        "border-block-start-radius" => expand_border_side_radius(
            value,
            "border-top-left-radius",
            "border-top-right-radius",
            important,
            specificity,
        ),
        "border-block-end-radius" => expand_border_side_radius(
            value,
            "border-bottom-left-radius",
            "border-bottom-right-radius",
            important,
            specificity,
        ),
        "border-inline-start-radius" => expand_border_side_radius(
            value,
            "border-top-left-radius",
            "border-bottom-left-radius",
            important,
            specificity,
        ),
        "border-inline-end-radius" => expand_border_side_radius(
            value,
            "border-top-right-radius",
            "border-bottom-right-radius",
            important,
            specificity,
        ),

        // ── flex ──
        "flex" => expand_flex(value, important, specificity),

        // ── flex-flow: <'flex-direction'> || <'flex-wrap'> ──
        // css-flexbox-2 §5.3：`||` 分量按引用文法单元连续匹配（css-values-3
        // §comb || ——wrap 分量内部 token 序列不可跨分量交错），解析单源
        // [`zero_css_parser::values::parse_flex_flow`]：wrap 分量含 balance
        //（刀 k38416，随 §5.2 longhand 文法），nowrap 与 balance 互斥。
        // 缺省分量落初值（direction row / wrap nowrap），始终同时输出两个子属性，
        // 确保简写正确覆盖之前的长写属性值。
        "flex-flow" => {
            if matches_css_wide_keyword(value) {
                return wide_keyword_to_longhands(value, &["flex-direction", "flex-wrap"], important, specificity);
            }
            let Some(parsed) = zero_css_parser::values::parse_flex_flow(value) else {
                return vec![];
            };
            vec![
                mk("flex-direction", parsed.direction.as_token()),
                mk("flex-wrap", &parsed.wrap.to_css_shortest()),
            ]
        }

        // ── inset ──
        "inset" => {
            // https://drafts.csswg.org/css-position-3/#inset-properties
            let Some((t, r, b, l)) = (if matches_css_wide_keyword(value) {
                parse_rect_values(value)
            } else {
                parse_rect_values_with(value, is_inset_rect_value)
            }) else {
                return vec![];
            };
            vec![mk("top", t), mk("right", r), mk("bottom", b), mk("left", l)]
        }
        "scroll-margin" => {
            // https://drafts.csswg.org/css-scroll-snap-1/#margin-longhands-physical
            let Some((t, r, b, l)) = (if matches_css_wide_keyword(value) {
                parse_rect_values(value)
            } else {
                parse_rect_values_with(value, is_scroll_margin_rect_value)
            }) else {
                return vec![];
            };
            vec![
                mk("scroll-margin-top", t),
                mk("scroll-margin-right", r),
                mk("scroll-margin-bottom", b),
                mk("scroll-margin-left", l),
            ]
        }
        "scroll-padding" => {
            // https://drafts.csswg.org/css-scroll-snap-1/#padding-longhands-physical
            let Some((t, r, b, l)) = (if matches_css_wide_keyword(value) {
                parse_rect_values(value)
            } else {
                parse_rect_values_with(value, is_scroll_padding_rect_value)
            }) else {
                return vec![];
            };
            vec![
                mk("scroll-padding-top", t),
                mk("scroll-padding-right", r),
                mk("scroll-padding-bottom", b),
                mk("scroll-padding-left", l),
            ]
        }

        // ── transition 简写 ──
        // transition: <property> <duration> <timing-function> <delay>
        // 简化实现：单组值
        "transition" => expand_transition(value, important, specificity),

        // ── 逻辑属性简写 ──
        // https://drafts.csswg.org/css-logical-1/#propdef-margin-block
        "margin-block" => expand_axis_logical_with(
            value,
            "margin-block-start",
            "margin-block-end",
            is_margin_rect_value,
            important,
            specificity,
        ),
        "margin-inline" => expand_axis_logical_with(
            value,
            "margin-inline-start",
            "margin-inline-end",
            is_margin_rect_value,
            important,
            specificity,
        ),
        // https://drafts.csswg.org/css-logical-1/#propdef-padding-block
        "padding-block" => expand_axis_logical_with(
            value,
            "padding-block-start",
            "padding-block-end",
            is_padding_rect_value,
            important,
            specificity,
        ),
        "padding-inline" => expand_axis_logical_with(
            value,
            "padding-inline-start",
            "padding-inline-end",
            is_padding_rect_value,
            important,
            specificity,
        ),
        // https://drafts.csswg.org/css-logical-1/#propdef-inset-block
        "inset-block" => expand_axis_logical_with(
            value,
            "inset-block-start",
            "inset-block-end",
            is_inset_rect_value,
            important,
            specificity,
        ),
        "inset-inline" => expand_axis_logical_with(
            value,
            "inset-inline-start",
            "inset-inline-end",
            is_inset_rect_value,
            important,
            specificity,
        ),

        // ── animation 简写 ──
        // animation: name duration timing-function delay iteration-count direction fill-mode play-state
        "animation" => expand_animation(value, important, specificity),

        // ── animation-range 简写（css-scroll-animations-1 §animation-range）──
        "animation-range" => {
            let names = ["animation-range-start", "animation-range-end"];
            if matches_css_wide_keyword(value) {
                names.iter().map(|n| mk(n, value.trim())).collect()
            } else if let Some((starts, ends)) = zero_css_parser::values::parse_animation_range_shorthand(value) {
                // 简写段可合法含 normal（如 `normal, cover`），而长手直写文法
                // 拒 normal 混排（WPT longhand invalid 页）。内部哨兵标记简写
                // 展开产物让级联校验放行，apply 存储前剥离。
                const AR_INT: &str = "\u{1}zw-ar-internal\u{1}";
                let sv = format!("{}{}", AR_INT, starts.join(", "));
                let ev = format!("{}{}", AR_INT, ends.join(", "));
                vec![mk("animation-range-start", &sv), mk("animation-range-end", &ev)]
            } else {
                vec![]
            }
        }

        // ── timeline-trigger 简写（css-animations-2）──
        "timeline-trigger" => {
            let names = [
                "timeline-trigger-name",
                "timeline-trigger-source",
                "timeline-trigger-activation-range-start",
                "timeline-trigger-activation-range-end",
                "timeline-trigger-active-range-start",
                "timeline-trigger-active-range-end",
            ];
            if matches_css_wide_keyword(value) {
                names.iter().map(|n| mk(n, value.trim())).collect()
            } else if let Some(sh) = zero_css_parser::values::parse_timeline_trigger_shorthand(value) {
                vec![
                    mk(names[0], &sh.names.join(", ")),
                    mk(names[1], &sh.sources.join(", ")),
                    mk(names[2], &sh.activation_starts.join(", ")),
                    mk(names[3], &sh.activation_ends.join(", ")),
                    mk(names[4], &sh.active_starts.join(", ")),
                    mk(names[5], &sh.active_ends.join(", ")),
                ]
            } else {
                vec![]
            }
        }

        // ── scroll-timeline / view-timeline 简写（css-scroll-animations-1）──
        "scroll-timeline" => {
            let names = ["scroll-timeline-name", "scroll-timeline-axis"];
            if matches_css_wide_keyword(value) {
                names.iter().map(|n| mk(n, value.trim())).collect()
            } else if let Some((timeline_names, axes)) =
                zero_css_parser::values::parse_scroll_timeline::parse_scroll_timeline_shorthand(value)
            {
                vec![mk(names[0], &timeline_names.join(", ")), mk(names[1], &axes.join(", "))]
            } else {
                vec![]
            }
        }
        "view-timeline" => {
            let names = ["view-timeline-name", "view-timeline-axis", "view-timeline-inset"];
            if matches_css_wide_keyword(value) {
                names.iter().map(|n| mk(n, value.trim())).collect()
            } else if let Some((timeline_names, axes, insets)) =
                zero_css_parser::values::parse_scroll_timeline::parse_view_timeline_shorthand(value)
            {
                vec![
                    mk(names[0], &timeline_names.join(", ")),
                    mk(names[1], &axes.join(", ")),
                    mk(names[2], &insets.join(", ")),
                ]
            } else {
                vec![]
            }
        }

        // ── Grid placement 简写 ──
        "grid-column" => expand_grid_axis(value, "grid-column-start", "grid-column-end", important, specificity),
        "grid-row" => expand_grid_axis(value, "grid-row-start", "grid-row-end", important, specificity),
        "grid-area" => expand_grid_area(value, important, specificity),

        // ── Grid 对齐简写 ──
        "place-items" => expand_place(value, "align-items", "justify-items", important, specificity),
        "place-content" => expand_place(value, "align-content", "justify-content", important, specificity),
        "place-self" => expand_place(value, "align-self", "justify-self", important, specificity),

        // ── Grid template 简写 ──
        "grid-template" => expand_grid_template(value, important, specificity),

        // ── CSS Grid Lanes 简写（刀 GRID-LANES-REGISTER）──
        "grid-lanes" => expand_grid_lanes(value, important, specificity),

        // ── Grid 简写（css-grid-2 §8.6）──
        // grid: <'grid-template'> 形（rows[/cols] 轨道列表/areas）复用 grid-template 展开
        //（contain-size-grid-003 等页 `grid: 50px / 100px` 模板串可达性依赖本展开）。
        // 值含 `auto-flow` 关键字为 §8.6 auto-flow 形，与跨长手复位语义未受理，维持丢弃。
        // FIXME(css-grid-2 §8.6): grid 简写的 auto-flow 形与长手复位清单未实现。
        "grid" => {
            if value.split_whitespace().any(|t| t.eq_ignore_ascii_case("auto-flow")) {
                vec![]
            } else {
                expand_grid_template(value, important, specificity)
            }
        }

        // ── background 简写 ──
        "background" => expand_background(value, important, specificity),

        // ── font 简写 ──
        "font" => expand_font(value, important, specificity),

        // ── font-variant 简写（CSS Fonts 4 §6.10）──
        "font-variant" => expand_font_variant(value, important, specificity),

        // ── text-decoration 简写 ──
        "text-decoration" => expand_text_decoration(value, important, specificity),

        // ── text-emphasis 简写（CSS Text Decoration 3 §3.1）──
        // text-emphasis: <text-emphasis-style> || <text-emphasis-color>
        // R2523：color 与 style 均展开为独立 longhand。
        "text-emphasis" => expand_text_emphasis(value, important, specificity),

        // ── text-box 简写（CSS Inline Layout 3 §4.3）──
        // https://drafts.csswg.org/css-inline-3/#propdef-text-box
        "text-box" => {
            if matches_css_wide_keyword(value) {
                vec![mk("text-box-trim", value), mk("text-box-edge", value)]
            } else if let Some((trim, edge)) = crate::property::parse_text_box_shorthand(value) {
                vec![
                    mk("text-box-trim", trim.as_css_str()),
                    mk("text-box-edge", &edge.to_css_string()),
                ]
            } else {
                vec![]
            }
        }

        // ── list-style 简写 ──
        "list-style" => expand_list_style(value, important, specificity),

        // ── outline 简写 ──
        "outline" => expand_outline(value, important, specificity),

        // ── columns 简写 ──
        // columns: <column-count> <column-width>
        // 若值为纯整数 → column-count，其余设为 auto
        // 若值为长度 → column-width，其余设为 auto
        // 双值：依次为 column-count 和 column-width
        "columns" => expand_columns(value, important, specificity),

        // ── container 简写 ──
        // https://drafts.csswg.org/css-contain-3/#container-shorthand
        // container: <'container-name'> [ / <'container-type'> ]?
        // 斜杠形左名右型（词法自识：任一侧非法 → 整条丢弃，与 chromium 一致）；
        // 单值形按 keyword 区分——匹配 container-type 关键字＝type（name 缺省 none），
        // 否则＝name（type 缺省 normal）。k131（css-mixins function-shadow-container
        // `container: --cont / size` 判读容器缺席根因）。
        "container" => {
            if let Some((name_v, type_v)) = value.split_once('/') {
                let name_v = name_v.trim();
                let type_v = type_v.trim();
                if name_v.is_empty()
                    || type_v.is_empty()
                    || crate::property::parse_container_name(name_v).is_none()
                    || crate::property::parse_container_type_computed(type_v).is_none()
                {
                    return vec![];
                }
                vec![mk("container-name", name_v), mk("container-type", type_v)]
            } else if crate::property::parse_container_type_computed(value).is_some() {
                vec![mk("container-name", "none"), mk("container-type", value)]
            } else if crate::property::parse_container_name(value).is_some() {
                vec![mk("container-name", value), mk("container-type", "normal")]
            } else {
                vec![]
            }
        }

        // ── gap 简写 ──
        // https://drafts.csswg.org/css-align-3/#gap-shorthand
        // gap: <row-gap> <column-gap>
        // 单值同时应用于 gap、row-gap 和 column-gap
        "gap" => {
            if matches_css_wide_keyword(value) {
                return wide_keyword_to_longhands(value, &["gap", "row-gap", "column-gap"], important, specificity);
            }
            let parts = split_outside_parens(value);
            if parts.is_empty() || parts.len() > 2 || parts.iter().any(|part| !is_gap_value_token(part)) {
                return vec![];
            }
            match parts.len() {
                1 => vec![
                    mk("gap", &parts[0]),
                    mk("row-gap", &parts[0]),
                    mk("column-gap", &parts[0]),
                ],
                2 => vec![
                    // R4252：双值形态**不再下发 legacy gap 声明**——legacy `gap` 字段被
                    // converter 当作「longhand 未设置」时的回退值（col/row == 0 即回退），
                    // `gap: A 0px` 会因显式 column-gap:0 命中回退 → column-gap 错为 A
                    // （flex-row-block-multiline ref 页 `gap:20px 0px` 实证 1 item/row）。
                    // 双值时长写已完备，gap 留默认 0 即可。
                    mk("row-gap", &parts[0]),
                    mk("column-gap", &parts[1]),
                ],
                _ => unreachable!(),
            }
        }

        // ── column-rule 简写 ──
        // column-rule: [width] [style] [color]
        // 与 outline 类似，各部分顺序无关
        // css-gaps-1：升级为 <gap-rule-list> 联合列表展开（expand_gap_rule）。
        "column-rule" => expand_gap_rule(value, important, specificity, GapRuleTarget::Column),

        // ── row-rule 简写（css-gaps-1 §rule-shorthand-properties）──
        // 与 column-rule 同 <gap-rule-list> 文法，写 row-rule-* 三 longhand。
        "row-rule" => expand_gap_rule(value, important, specificity, GapRuleTarget::Row),

        // ── rule 简写（css-gaps-1 §rule-shorthand-properties）──
        // 同值写 row/column 六 longhand（shorthand.html rule_properties.rule 钉）。
        "rule" => expand_gap_rule(value, important, specificity, GapRuleTarget::Both),

        // ── rule-color 简写（css-gaps-1 §rule-shorthand-properties）──
        // 同值写入 row-rule-color + column-rule-color（列表文法合法性由
        // parse_rule_color_list 裁决）；css-wide 关键字透传双子属性。
        "rule-color" => expand_rule_color(value, important, specificity),

        // ── rule-width / rule-style 简写（css-gaps-1 §rule-shorthand-properties）──
        // 同值双写 row/column 对应 longhand（expand_rule_color 同模板）。
        "rule-width" => expand_rule_dimension(value, important, specificity, "rule-width"),
        "rule-style" => expand_rule_dimension(value, important, specificity, "rule-style"),

        // ── rule-break / rule-visibility-items 简写（css-gaps-1 §break /
        // §visibility-items）── 同值双写 row/column longhand（expand_rule_dimension
        // 同模板；rule-overlap 为单 longhand 无简写）。
        // https://drafts.csswg.org/css-gaps-1/#break
        "rule-break" => expand_rule_dimension(value, important, specificity, "rule-break"),
        "rule-visibility-items" => expand_rule_dimension(value, important, specificity, "rule-visibility-items"),

        // ── rule-inset 简写族（css-gaps-1 §inset，15 简写）──
        // 四槽解析单点 parse_rule_inset_quad + 槽位投影展开（expand_rule_inset，
        // 目标表 rule_inset_targets 按简写名查）。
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
        | "row-rule-inset-end" => expand_rule_inset(value, important, specificity, property),

        // ── border-image 简写 ──
        "border-image" => expand_border_image(value, important, specificity),

        // ── mask-border 简写（css-masking-1 §3.4）──
        "mask-border" => expand_mask_border(value, important, specificity),

        // ── mask 简写（css-masking-1 §3.10）──
        "mask" => expand_mask(value, important, specificity),

        // ── 非简写，原样返回 ──
        _ => vec![mk(property, value)],
    }
}

/// R3909：border-image 简写 source 槽的渐变函数识别（css-backgrounds-3 §5.1：
/// `border-image-source: <image>`，gradient 函数均为 <image>）。函数名大小写不敏感。
fn is_gradient_source_token(t: &str) -> bool {
    let lower = t.to_ascii_lowercase();
    let name = lower.split('(').next().unwrap_or("");
    matches!(
        name,
        "linear-gradient"
            | "radial-gradient"
            | "conic-gradient"
            | "repeating-linear-gradient"
            | "repeating-radial-gradient"
            | "repeating-conic-gradient"
    )
}

/// 展开 border-image 简写。
///
/// CSS `border-image` 简写格式为：
/// `border-image: source slice / width / outset repeat`
///
/// 简化实现：
/// - 若值为 "none" → border-image-source: none
/// - 若值含 url(...) 或渐变函数 → 提取为 source（R3909：渐变同为 <image>）
/// - 解析 slice、width（/ 后第一组）、outset（/ 后第二组）、repeat 关键字
fn expand_border_image(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    expand_image_border_shorthand_core(value, important, specificity, &BORDER_IMAGE_SHORTHAND)
}

/// border-image / mask-border 简写共享规格（css-backgrounds-3 §5.1 与
/// css-masking-1 §3.4 文法同构：`source || slice [ / width? [ / outset? ]? ]? || repeat`，
/// 差异仅在五属性名与 slice/width 初值——css-masking-1 §3.5 slice 初值 `0`
/// （border-image 为 `100%`）、§3.6 width 初值 `auto`（border-image 为 `1`））。
struct ImageBorderShorthandSpec {
    source: &'static str,
    slice: &'static str,
    width: &'static str,
    outset: &'static str,
    repeat: &'static str,
    initial_slice: &'static str,
    initial_width: &'static str,
    initial_outset: &'static str,
    initial_repeat: &'static str,
}

const BORDER_IMAGE_SHORTHAND: ImageBorderShorthandSpec = ImageBorderShorthandSpec {
    source: "border-image-source",
    slice: "border-image-slice",
    width: "border-image-width",
    outset: "border-image-outset",
    repeat: "border-image-repeat",
    initial_slice: "100%",
    initial_width: "1",
    initial_outset: "0",
    initial_repeat: "stretch",
};

/// mask-border 简写规格（css-masking-1 §3.4）。
const MASK_BORDER_SHORTHAND: ImageBorderShorthandSpec = ImageBorderShorthandSpec {
    source: "mask-border-source",
    slice: "mask-border-slice",
    width: "mask-border-width",
    outset: "mask-border-outset",
    repeat: "mask-border-repeat",
    initial_slice: "0",
    initial_width: "auto",
    initial_outset: "0",
    initial_repeat: "stretch",
};

fn expand_image_border_shorthand_core(
    value: &str,
    important: bool,
    specificity: (u32, u32, u32),
    spec: &ImageBorderShorthandSpec,
) -> Vec<MatchingDecl> {
    let value = value.trim();
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(
            value,
            &[spec.source, spec.slice, spec.width, spec.outset, spec.repeat],
            important,
            specificity,
        );
    }

    // 特殊值 "none"（R2354：关键字大小写不敏感，CSS Syntax §）——走下方统一展开：
    // source 认领 + 省略分量按初值重置（css-cascade-4 §6.4，同简写其余形态）。

    let tokens = split_outside_parens(value);

    // 提取 source（url(...) 或 none）
    let mut source: Option<String> = None;
    let mut remaining: Vec<String> = Vec::new();

    for token in &tokens {
        let t = token.trim();
        if t.is_empty() {
            continue;
        }
        // https://drafts.csswg.org/css-values-4/#urls
        // R2354：none 关键字与 url() 函数名大小写不敏感；URL 内容保持原样。
        // R3909：gradient 函数（linear/radial/conic/repeating-*-gradient）同为 source ——
        // 此前只识别 url()/none，渐变 token 落入 remaining 被并进 slice 组 →
        // parse_border_image_slice 失败 → 整条简写被丢（driving: outset-003
        // linear-gradient 源 + border-image-image-type-003 简写源）。
        // R5024：filter(<image>, <list>?) 图像函数同为 source（filter-effects-1
        // #FilterCSSImageValue）——token 含内层逗号与空格，split_outside_parens 已
        // 保证整体成组，此处只按函数名前缀认领。
        if source.is_none()
            && (t.get(..4).is_some_and(|prefix| prefix.eq_ignore_ascii_case("url("))
                || t.eq_ignore_ascii_case("none")
                || (t.ends_with(')') && is_gradient_source_token(t))
                || (t.get(..7).is_some_and(|prefix| prefix.eq_ignore_ascii_case("filter(")) && t.ends_with(')')))
        {
            source = Some(t.to_string());
        } else {
            remaining.push(t.to_string());
        }
    }

    // 处理斜杠分隔：在 remaining 中将 "/ " 转为独立 token
    // 按 "/" 分割 remaining 为最多 3 组：slice_part / width_part / outset_part
    let mut slash_groups: Vec<Vec<String>> = vec![Vec::new()];
    for token in &remaining {
        if token == "/" {
            slash_groups.push(Vec::new());
            if slash_groups.len() > 3 {
                return vec![];
            }
        } else {
            slash_groups.last_mut().unwrap().push(token.clone());
        }
    }

    let mut source_val = "none".to_string();
    let mut slice_val = String::new();
    let mut width_val = String::new();
    let mut outset_val = String::new();
    let mut repeat_tokens: Vec<String> = Vec::new();

    if let Some(s) = source {
        source_val = s;
    }

    // repeat 关键字
    let is_repeat = |s: &str| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "stretch" | "repeat" | "round" | "space"
        )
    };

    // 从 slash_groups 中提取值
    // 第一组（slice）：可能包含数字和 fill 关键字
    // 第二组（width）：数字/长度
    // 第三组（outset）：数字/长度
    for (gi, group) in slash_groups.iter().enumerate() {
        // 收集非 repeat 的 token 为组值，repeat 关键字单独记录
        let mut group_tokens: Vec<String> = Vec::new();
        for token in group {
            if is_repeat(token) {
                if repeat_tokens.len() == 2 {
                    return vec![];
                }
                repeat_tokens.push(token.clone());
            } else {
                group_tokens.push(token.clone());
            }
        }
        let group_str = group_tokens.join(" ");

        match gi {
            0 => slice_val = group_str,
            1 => width_val = group_str,
            2 => outset_val = group_str,
            _ => {}
        }
    }

    let mut repeat_val = repeat_tokens.join(" ");
    if zero_css_parser::values::parse_border_image_source(&source_val).is_none() {
        return vec![];
    }
    if !slice_val.is_empty() && zero_css_parser::values::parse_border_image_slice(&slice_val).is_none() {
        return vec![];
    }
    if !width_val.is_empty() && zero_css_parser::values::parse_border_image_width(&width_val).is_none() {
        return vec![];
    }
    if !outset_val.is_empty() && zero_css_parser::values::parse_border_image_outset(&outset_val).is_none() {
        return vec![];
    }
    if !repeat_val.is_empty() && zero_css_parser::values::parse_border_image_repeat(&repeat_val).is_none() {
        return vec![];
    }

    // css-cascade-4 §6.4：简写声明的省略分量 = 重置为初值，前置 longhand 不得穿越简写
    // 继续生效（driving: border-image-shorthand-003 —— `border-image-width: 3` 后接
    // `border-image: … / / 2 stretch`，width 未被重置 → 3×border-width 角厚渲染）。
    // 初值出处：border-image slice `100%`（css-backgrounds-3 §5.2）/ width `1`（§7.3）/
    // outset `0`（§8.2）/ repeat `stretch`（§6）；mask-border slice `0`（css-masking-1
    // §3.5）/ width `auto`（§3.6）/ outset `0`（§3.7）/ repeat `stretch`（§3.8）。
    if slice_val.is_empty() {
        slice_val = spec.initial_slice.to_string();
    }
    if width_val.is_empty() {
        width_val = spec.initial_width.to_string();
    }
    if outset_val.is_empty() {
        outset_val = spec.initial_outset.to_string();
    }
    if repeat_val.is_empty() {
        repeat_val = spec.initial_repeat.to_string();
    }

    vec![
        mk(spec.source, &source_val),
        mk(spec.slice, &slice_val),
        mk(spec.width, &width_val),
        mk(spec.outset, &outset_val),
        mk(spec.repeat, &repeat_val),
    ]
}

/// 展开 mask-border 简写（css-masking-1 §3.4：文法与 border-image 同构，
/// 共享内核 [`expand_image_border_shorthand_core`]）。
fn expand_mask_border(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    expand_image_border_shorthand_core(value, important, specificity, &MASK_BORDER_SHORTHAND)
}

// mask 简写展开移至 [`mask`] 模块（刀 MK 全文法重构——`<mask-layer>#` 逐层
// 解析 + 13 形拒收集 + 多层逐 longhand 投影）。

pub(crate) fn border_image_shorthand_supported(value: &str) -> bool {
    !expand_border_image(value, false, (0, 0, 0)).is_empty()
}

/// mask-border 简写支持面（css-masking-1 §3.4，共享内核同款 supported 门）。
pub(crate) fn mask_border_shorthand_supported(value: &str) -> bool {
    !expand_mask_border(value, false, (0, 0, 0)).is_empty()
}

/// 解析 4 边简写的值部分。
///
/// https://drafts.csswg.org/css-box-4/#margin-physical
///
/// 返回 (top, right, bottom, left) 值字符串。
///
/// 模式：
/// - 1 值：全部相同
/// - 2 值：上下, 左右
/// - 3 值：上, 左右, 下
/// - 4 值：上, 右, 下, 左
fn parse_rect_values(value: &str) -> Option<(&str, &str, &str, &str)> {
    let parts = split_top_level_whitespace(value)?;
    parse_rect_tokens(&parts)
}

fn parse_rect_tokens<'a>(parts: &[&'a str]) -> Option<(&'a str, &'a str, &'a str, &'a str)> {
    match parts.len() {
        1 => Some((parts[0], parts[0], parts[0], parts[0])),
        2 => Some((parts[0], parts[1], parts[0], parts[1])),
        3 => Some((parts[0], parts[1], parts[2], parts[1])),
        4 => Some((parts[0], parts[1], parts[2], parts[3])),
        _ => None,
    }
}

fn parse_rect_values_with(value: &str, is_valid: fn(&str) -> bool) -> Option<(&str, &str, &str, &str)> {
    let parts = split_top_level_whitespace(value)?;
    let rect = parse_rect_tokens(&parts)?;
    if [rect.0, rect.1, rect.2, rect.3].iter().all(|part| is_valid(part)) {
        Some(rect)
    } else {
        None
    }
}

fn is_border_width_rect_value(value: &str) -> bool {
    // hairline（css-borders-4 <line-width>）与 thin/medium/thick 同关键字域；
    // border/border-side 简写臂侧见 parse_border_shorthand hairline 分支。
    // https://drafts.csswg.org/css-borders-4/#valdef-line-width-hairline
    if value.eq_ignore_ascii_case("thin")
        || value.eq_ignore_ascii_case("medium")
        || value.eq_ignore_ascii_case("thick")
        || value.eq_ignore_ascii_case("hairline")
    {
        return true;
    }
    match zero_css_parser::values::parse_length(value) {
        Some(zero_css_parser::values::LengthValue::Px(v))
        | Some(zero_css_parser::values::LengthValue::Em(v))
        | Some(zero_css_parser::values::LengthValue::Ex(v))
        | Some(zero_css_parser::values::LengthValue::Rex(v))
        | Some(zero_css_parser::values::LengthValue::Cap(v))
        | Some(zero_css_parser::values::LengthValue::Rcap(v))
        | Some(zero_css_parser::values::LengthValue::Rem(v))
        | Some(zero_css_parser::values::LengthValue::Vh(v))
        | Some(zero_css_parser::values::LengthValue::Vw(v))
        | Some(zero_css_parser::values::LengthValue::Vmin(v))
        | Some(zero_css_parser::values::LengthValue::Vmax(v))
        | Some(zero_css_parser::values::LengthValue::Ch(v))
        | Some(zero_css_parser::values::LengthValue::Rch(v))
        | Some(zero_css_parser::values::LengthValue::Ic(v))
        | Some(zero_css_parser::values::LengthValue::Ric(v)) => v >= 0.0,
        _ => false,
    }
}

fn is_border_radius_rect_value(value: &str) -> bool {
    if matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return false;
    }
    match zero_css_parser::values::parse_length(value) {
        Some(zero_css_parser::values::LengthValue::Px(v))
        | Some(zero_css_parser::values::LengthValue::Em(v))
        | Some(zero_css_parser::values::LengthValue::Ex(v))
        | Some(zero_css_parser::values::LengthValue::Rex(v))
        | Some(zero_css_parser::values::LengthValue::Cap(v))
        | Some(zero_css_parser::values::LengthValue::Rcap(v))
        | Some(zero_css_parser::values::LengthValue::Rem(v))
        | Some(zero_css_parser::values::LengthValue::Vh(v))
        | Some(zero_css_parser::values::LengthValue::Vw(v))
        | Some(zero_css_parser::values::LengthValue::Vmin(v))
        | Some(zero_css_parser::values::LengthValue::Vmax(v))
        | Some(zero_css_parser::values::LengthValue::Ch(v))
        | Some(zero_css_parser::values::LengthValue::Rch(v))
        | Some(zero_css_parser::values::LengthValue::Ic(v))
        | Some(zero_css_parser::values::LengthValue::Ric(v))
        | Some(zero_css_parser::values::LengthValue::Percentage(v)) => v.is_finite() && v >= 0.0,
        Some(zero_css_parser::values::LengthValue::Calc(_)) => true,
        _ => zero_css_parser::values::parse_math_function(value).is_some(),
    }
}

fn is_padding_rect_value(value: &str) -> bool {
    if matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return false;
    }
    match zero_css_parser::values::parse_length(value) {
        Some(zero_css_parser::values::LengthValue::Px(v))
        | Some(zero_css_parser::values::LengthValue::Em(v))
        | Some(zero_css_parser::values::LengthValue::Ex(v))
        | Some(zero_css_parser::values::LengthValue::Rex(v))
        | Some(zero_css_parser::values::LengthValue::Cap(v))
        | Some(zero_css_parser::values::LengthValue::Rcap(v))
        | Some(zero_css_parser::values::LengthValue::Rem(v))
        | Some(zero_css_parser::values::LengthValue::Vh(v))
        | Some(zero_css_parser::values::LengthValue::Vw(v))
        | Some(zero_css_parser::values::LengthValue::Vmin(v))
        | Some(zero_css_parser::values::LengthValue::Vmax(v))
        | Some(zero_css_parser::values::LengthValue::Ch(v))
        | Some(zero_css_parser::values::LengthValue::Rch(v))
        | Some(zero_css_parser::values::LengthValue::Ic(v))
        | Some(zero_css_parser::values::LengthValue::Ric(v))
        | Some(zero_css_parser::values::LengthValue::Percentage(v)) => v.is_finite() && v >= 0.0,
        Some(zero_css_parser::values::LengthValue::Calc(_)) => true,
        _ => zero_css_parser::values::parse_math_function(value).is_some(),
    }
}

fn is_margin_rect_value(value: &str) -> bool {
    if value.eq_ignore_ascii_case("thin") || value.eq_ignore_ascii_case("medium") || value.eq_ignore_ascii_case("thick")
    {
        return false;
    }
    matches!(
        zero_css_parser::values::parse_length(value),
        Some(
            zero_css_parser::values::LengthValue::Px(_)
                | zero_css_parser::values::LengthValue::Em(_)
                | zero_css_parser::values::LengthValue::Ex(_)
                | zero_css_parser::values::LengthValue::Rex(_)
                | zero_css_parser::values::LengthValue::Cap(_)
                | zero_css_parser::values::LengthValue::Rcap(_)
                | zero_css_parser::values::LengthValue::Rem(_)
                | zero_css_parser::values::LengthValue::Vh(_)
                | zero_css_parser::values::LengthValue::Vw(_)
                | zero_css_parser::values::LengthValue::Vmin(_)
                | zero_css_parser::values::LengthValue::Vmax(_)
                | zero_css_parser::values::LengthValue::Ch(_)
                | zero_css_parser::values::LengthValue::Rch(_)
                | zero_css_parser::values::LengthValue::Ic(_)
                | zero_css_parser::values::LengthValue::Ric(_)
                | zero_css_parser::values::LengthValue::Percentage(_)
                | zero_css_parser::values::LengthValue::Auto
                | zero_css_parser::values::LengthValue::Calc(_)
        )
    ) || zero_css_parser::values::parse_math_function(value).is_some()
}

fn is_inset_rect_value(value: &str) -> bool {
    is_margin_rect_value(value)
}

fn is_scroll_margin_rect_value(value: &str) -> bool {
    if matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "auto" | "thin" | "medium" | "thick" | "min-content" | "max-content" | "fit-content"
    ) {
        return false;
    }
    match zero_css_parser::values::parse_length(value) {
        Some(zero_css_parser::values::LengthValue::Px(v))
        | Some(zero_css_parser::values::LengthValue::Em(v))
        | Some(zero_css_parser::values::LengthValue::Ex(v))
        | Some(zero_css_parser::values::LengthValue::Rex(v))
        | Some(zero_css_parser::values::LengthValue::Cap(v))
        | Some(zero_css_parser::values::LengthValue::Rcap(v))
        | Some(zero_css_parser::values::LengthValue::Rem(v))
        | Some(zero_css_parser::values::LengthValue::Vh(v))
        | Some(zero_css_parser::values::LengthValue::Vw(v))
        | Some(zero_css_parser::values::LengthValue::Vmin(v))
        | Some(zero_css_parser::values::LengthValue::Vmax(v))
        | Some(zero_css_parser::values::LengthValue::Ch(v))
        | Some(zero_css_parser::values::LengthValue::Rch(v))
        | Some(zero_css_parser::values::LengthValue::Ic(v))
        | Some(zero_css_parser::values::LengthValue::Ric(v)) => v.is_finite(),
        Some(zero_css_parser::values::LengthValue::Calc(_)) => true,
        _ => zero_css_parser::values::parse_math_function(value).is_some(),
    }
}

fn is_scroll_padding_rect_value(value: &str) -> bool {
    let value = value.trim();
    if value.eq_ignore_ascii_case("auto") {
        return true;
    }
    if matches!(
        value.to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "min-content" | "max-content" | "fit-content"
    ) {
        return false;
    }
    match zero_css_parser::values::parse_length(value) {
        Some(zero_css_parser::values::LengthValue::Px(v))
        | Some(zero_css_parser::values::LengthValue::Em(v))
        | Some(zero_css_parser::values::LengthValue::Ex(v))
        | Some(zero_css_parser::values::LengthValue::Rex(v))
        | Some(zero_css_parser::values::LengthValue::Cap(v))
        | Some(zero_css_parser::values::LengthValue::Rcap(v))
        | Some(zero_css_parser::values::LengthValue::Rem(v))
        | Some(zero_css_parser::values::LengthValue::Vh(v))
        | Some(zero_css_parser::values::LengthValue::Vw(v))
        | Some(zero_css_parser::values::LengthValue::Vmin(v))
        | Some(zero_css_parser::values::LengthValue::Vmax(v))
        | Some(zero_css_parser::values::LengthValue::Ch(v))
        | Some(zero_css_parser::values::LengthValue::Rch(v))
        | Some(zero_css_parser::values::LengthValue::Ic(v))
        | Some(zero_css_parser::values::LengthValue::Ric(v))
        | Some(zero_css_parser::values::LengthValue::Percentage(v)) => v.is_finite() && v >= 0.0,
        _ => false,
    }
}

fn is_gap_value_token(value: &str) -> bool {
    if value.eq_ignore_ascii_case("normal") {
        return true;
    }
    if value.eq_ignore_ascii_case("thin") || value.eq_ignore_ascii_case("medium") || value.eq_ignore_ascii_case("thick")
    {
        return false;
    }
    match zero_css_parser::values::parse_length(value) {
        Some(zero_css_parser::values::LengthValue::Px(v))
        | Some(zero_css_parser::values::LengthValue::Em(v))
        | Some(zero_css_parser::values::LengthValue::Ex(v))
        | Some(zero_css_parser::values::LengthValue::Rex(v))
        | Some(zero_css_parser::values::LengthValue::Cap(v))
        | Some(zero_css_parser::values::LengthValue::Rcap(v))
        | Some(zero_css_parser::values::LengthValue::Rem(v))
        | Some(zero_css_parser::values::LengthValue::Vh(v))
        | Some(zero_css_parser::values::LengthValue::Vw(v))
        | Some(zero_css_parser::values::LengthValue::Vmin(v))
        | Some(zero_css_parser::values::LengthValue::Vmax(v))
        | Some(zero_css_parser::values::LengthValue::Ch(v))
        | Some(zero_css_parser::values::LengthValue::Rch(v))
        | Some(zero_css_parser::values::LengthValue::Ic(v))
        | Some(zero_css_parser::values::LengthValue::Ric(v))
        | Some(zero_css_parser::values::LengthValue::Percentage(v)) => v >= 0.0,
        Some(zero_css_parser::values::LengthValue::Calc(_)) => true,
        _ => zero_css_parser::values::parse_math_function(value).is_some(),
    }
}

/// 展开 border 全写（如 `border: 1px solid red`）。
///
/// 将 `border` 展开为 12 个长属性（4 边 × width/style/color）。
fn expand_border_all(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    // CSS-wide keywords: 展开为所有子属性（R2354：大小写不敏感，CSS Syntax §）
    if matches_css_wide_keyword(value) {
        let mut result = Vec::with_capacity(12);
        for side in &["top", "right", "bottom", "left"] {
            result.push(mk(&format!("border-{side}-width"), value));
            result.push(mk(&format!("border-{side}-style"), value));
            result.push(mk(&format!("border-{side}-color"), value));
        }
        return result;
    }

    let parsed = parse_border_shorthand(value);
    let Some(parsed) = parsed else {
        return vec![];
    };

    let mut result = Vec::with_capacity(12);
    for side in &["top", "right", "bottom", "left"] {
        result.push(mk(&format!("border-{side}-width"), &parsed.width));
        result.push(mk(&format!("border-{side}-style"), &parsed.style));
        result.push(mk(&format!("border-{side}-color"), &parsed.color));
    }
    result
}

/// 展开 border 逻辑轴全写（`border-inline` / `border-block`，CSS Logical Properties §3.1）。
///
/// 语法 `<'border-top-width'> || <'border-top-style'> || <color>` 应用于同一逻辑轴的
/// start 与 end 两边（6 个 logical longhand：start/end × width/style/color）。与
/// `expand_border_all`（4 物理边 × 3 = 12）对称，逻辑轴仅 2 边 × 3 = 6。简写层不感知元素
/// 上下文，logical→物理映射由 apply_advanced 按元素 computed writing-mode 完成。
fn expand_border_axis_logical(
    value: &str,
    start_prefix: &str,
    end_prefix: &str,
    important: bool,
    specificity: (u32, u32, u32),
) -> Vec<MatchingDecl> {
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    // CSS-wide keywords: 展开为所有 6 个子属性（R2354：大小写不敏感，CSS Syntax §）
    if matches_css_wide_keyword(value) {
        return vec![
            mk(&format!("{start_prefix}-width"), value),
            mk(&format!("{start_prefix}-style"), value),
            mk(&format!("{start_prefix}-color"), value),
            mk(&format!("{end_prefix}-width"), value),
            mk(&format!("{end_prefix}-style"), value),
            mk(&format!("{end_prefix}-color"), value),
        ];
    }

    let Some(parsed) = parse_border_shorthand(value) else {
        return vec![];
    };
    vec![
        mk(&format!("{start_prefix}-width"), &parsed.width),
        mk(&format!("{start_prefix}-style"), &parsed.style),
        mk(&format!("{start_prefix}-color"), &parsed.color),
        mk(&format!("{end_prefix}-width"), &parsed.width),
        mk(&format!("{end_prefix}-style"), &parsed.style),
        mk(&format!("{end_prefix}-color"), &parsed.color),
    ]
}

/// 展开 border 单边简写（如 `border-top: 1px solid red`）。
fn expand_border_side(
    value: &str,
    width_prop: &str,
    style_prop: &str,
    color_prop: &str,
    important: bool,
    specificity: (u32, u32, u32),
) -> Vec<MatchingDecl> {
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    // CSS-wide keywords: 展开为所有子属性（R2354：大小写不敏感）
    if matches_css_wide_keyword(value) {
        return vec![mk(width_prop, value), mk(style_prop, value), mk(color_prop, value)];
    }

    let parsed = parse_border_shorthand(value);
    let Some(parsed) = parsed else {
        return vec![];
    };
    vec![
        mk(width_prop, &parsed.width),
        mk(style_prop, &parsed.style),
        mk(color_prop, &parsed.color),
    ]
}

/// border 简写解析结果。
struct BorderShorthand {
    width: String,
    style: String,
    color: String,
}

/// 解析 border 简写值（如 `1px solid red`）。
///
/// 识别 width（长度值）、style（关键字）和 color 部分，
/// 未指定的部分使用初始值。
fn parse_border_shorthand(value: &str) -> Option<BorderShorthand> {
    let toks = zero_css_parser::values::split_paren_aware_tokens(value);
    let parts: Vec<&str> = toks.iter().map(|s| s.as_str()).collect();
    let mut width = "medium".to_string();
    let mut style = "none".to_string();
    let mut color = "currentcolor".to_string();
    // CSS 规范：border 简写的 width/style/color 各至多一个；重复组件值（如
    // `border: red solid 16px red` 的两个 color）使整个声明非法，必须忽略。
    let mut seen_width = false;
    let mut seen_style = false;
    let mut seen_color = false;

    for part in parts {
        if is_border_style_keyword(part) {
            if seen_style {
                return None;
            }
            seen_style = true;
            style = part.to_string();
        } else if part.eq_ignore_ascii_case("hairline") {
            // css-borders-4 <line-width> 新增 hairline 关键字（hairline < thin <
            // medium < thick；border-width-hairline.html test_valid_value 判官形
            // ——border/border-{,side} 简写须受理）。归 width 槽，重复判重同
            // width；border-width/逻辑轴 rect 臂同关键字见
            // [`is_border_width_rect_value`]（文法单源两侧同步）。
            // https://drafts.csswg.org/css-borders-4/#valdef-line-width-hairline
            if seen_width {
                return None;
            }
            seen_width = true;
            width = part.to_string();
        } else if looks_like_length(part) {
            // R5090（CSS2 §8.5.2 <line-width> = <length [0,∞]>）：负宽度使整个简写
            // 非法，整声明忽略——旧实现接受负值展开，`border: red solid -1px` 的
            // red 覆盖前序 border-color: green（border-width-010 driving，chromium
            // 绿边）。
            // OPTIMIZATION: 负号先行短路——env 读取仅在罕见负 token 路径。
            if part.trim_start().starts_with('-') && crate::env_cache::default_on("ZW_SHORTHAND_NEG_WIDTH_INVALID") {
                return None;
            }
            if seen_width {
                return None;
            }
            seen_width = true;
            width = part.to_string();
        } else if looks_like_color(part) {
            if seen_color {
                return None;
            }
            seen_color = true;
            color = part.to_string();
        } else {
            return None;
        }
    }

    Some(BorderShorthand { width, style, color })
}

/// 检查字符串是否为 border-style 关键字（R2354：大小写不敏感，CSS Syntax §）。
fn is_border_style_keyword(s: &str) -> bool {
    const KEYWORDS: &[&str] = &[
        "none", "hidden", "dotted", "dashed", "solid", "double", "groove", "ridge", "inset", "outset",
    ];
    KEYWORDS.iter().any(|k| s.eq_ignore_ascii_case(k))
}

/// 检查字符串是否看起来像长度值。
///
/// 单位后缀集须与 live `parse_length`（css-parser values/types.rs）保持一致，
/// 否则 border/outline 简写中的长度 token 会落回 medium/0 默认值
/// （R1231：缺 `ex` 致 `border-bottom: 6ex solid black` 丢 6ex → medium 3px，
/// top-091/092/bottom-091/092 簇 15-16% diff）。`%` 不列入——border-width/outline-width
/// 不接受百分比，`border: 5%` 应判非法落回默认（与 parse_length 接受 % 但 border-width
/// 拒绝无关）。`Q` 单位大小写敏感（CSS 规范 `Q`）。
fn looks_like_length(s: &str) -> bool {
    use zero_css_parser::values::LengthValue;

    matches!(
        zero_css_parser::values::parse_length(s),
        Some(
            LengthValue::Px(_)
                | LengthValue::Em(_)
                | LengthValue::Ex(_)
                | LengthValue::Rex(_)
                | LengthValue::Cap(_)
                | LengthValue::Rcap(_)
                | LengthValue::Rem(_)
                | LengthValue::Vh(_)
                | LengthValue::Vw(_)
                | LengthValue::Vmin(_)
                | LengthValue::Vmax(_)
                | LengthValue::Ch(_)
                | LengthValue::Rch(_)
                | LengthValue::Ic(_)
                | LengthValue::Ric(_)
        )
    ) || s.eq_ignore_ascii_case("thin")
        || s.eq_ignore_ascii_case("medium")
        || s.eq_ignore_ascii_case("thick")
}

fn looks_like_color(s: &str) -> bool {
    zero_css_parser::values::parse_color(s).is_some()
}

/// 展开 border-radius 简写。
///
/// https://drafts.csswg.org/css-backgrounds-3/#border-radius
/// 支持 1-4 值模式，与 4 边简写相同。
fn expand_border_radius(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    // R4574：斜杠形式 `<h-radii> / <v-radii>`（CSS Backgrounds §5.5 椭圆双轴）——两侧各自
    // 按 1-4 值展开后逐角配对 `h_i v_i`（长hand 双值语义：第二值为垂直半径，见 apply.rs
    // parse_radius_two_axis）。旧实现整串走 parse_rect_values（含 '/' 必败）→ 零 longhand
    // → 直角方块；树内原 FIXME「slash-separated elliptical radii need two-axis storage」
    // 由 ComputedStyle border_*_radius_y 四字段解除（消费侧 rx 通道即刻生效，ry 消费见
    // paint 后续切片）。非斜杠路径不变。
    if matches_css_wide_keyword(value) {
        if let Some(rect) = parse_rect_values(value) {
            let mk =
                |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };
            return vec![
                mk("border-top-left-radius", rect.0),
                mk("border-top-right-radius", rect.1),
                mk("border-bottom-right-radius", rect.2),
                mk("border-bottom-left-radius", rect.3),
            ];
        }
        return vec![];
    }
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };
    if let Some((h_str, v_str)) = split_top_level_slash(value) {
        let (Some((htl, htr, hbr, hbl)), Some((vtl, vtr, vbr, vbl))) = (
            parse_rect_values_with(h_str, is_border_radius_rect_value),
            parse_rect_values_with(v_str, is_border_radius_rect_value),
        ) else {
            return vec![];
        };
        return vec![
            mk("border-top-left-radius", &format!("{htl} {vtl}")),
            mk("border-top-right-radius", &format!("{htr} {vtr}")),
            mk("border-bottom-right-radius", &format!("{hbr} {vbr}")),
            mk("border-bottom-left-radius", &format!("{hbl} {vbl}")),
        ];
    }
    let Some((tl, tr, br, bl)) = parse_rect_values_with(value, is_border_radius_rect_value) else {
        return vec![];
    };
    vec![
        mk("border-top-left-radius", tl),
        mk("border-top-right-radius", tr),
        mk("border-bottom-right-radius", br),
        mk("border-bottom-left-radius", bl),
    ]
}

/// 顶层（括号外）斜杠切分——`<h-radii> / <v-radii>`（R4574）。斜杠在 calc() 内部
/// （如 `calc(40px/2)`）不构成简写分隔符。
fn split_top_level_slash(value: &str) -> Option<(&str, &str)> {
    let mut depth = 0i32;
    for (index, ch) in value.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            '/' if depth == 0 => return Some((&value[..index], &value[index + 1..])),
            _ => {}
        }
    }
    None
}

/// 展开 border-*-radius 侧边简写（R5181，css-borders-4 §3.6.1 corner-sizing，
/// tentative）。
///
/// 语法：`<length-percentage [0,∞]>{1,2} [ / <length-percentage [0,∞]>{1,2} ]?`，
/// 值序为该侧两角（border-top-radius 为 top-left、top-right，余类推）。无斜杠：
/// 单值两角同用、双值按序分配，各值同时设该角水平+垂直半径（`<h> <v>?` longhand
/// 语义，见 apply.rs parse_radius_two_axis）；有斜杠：斜杠前为第一角完整值
/// （`<h> <v>?`）、斜杠后为第二角完整值。
///
/// 注：css-borders-4 编辑草案散文（2026-10 版）把斜杠描述为「前组设水平半径、
/// 后组设垂直半径」，但 WPT css-borders/tentative/border-radius-side-shorthands
/// 的 test/ref 配对（规范编辑本人维护、目前唯一实现 WebKit 的可执行判据）只有按
/// 「前组=第一角完整值、后组=第二角完整值」才自洽（001/002 各案 test 值与 ref
/// longhand 逐值对表验证，水平/垂直组读法 8 值全不匹配）。按 test 配对语义实现，
/// 散文歧义挂账跟踪上游。
fn expand_border_side_radius(
    value: &str,
    corner_a: &str,
    corner_b: &str,
    important: bool,
    specificity: (u32, u32, u32),
) -> Vec<MatchingDecl> {
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };
    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(value, &[corner_a, corner_b], important, specificity);
    }
    if let Some((first, second)) = split_top_level_slash(value) {
        let (Some(a), Some(b)) = (border_radius_side_group(first), border_radius_side_group(second)) else {
            return vec![];
        };
        return vec![mk(corner_a, &a), mk(corner_b, &b)];
    }
    match split_top_level_whitespace(value).as_deref() {
        Some([only]) if is_border_radius_rect_value(only) => vec![mk(corner_a, only), mk(corner_b, only)],
        Some([a, b]) if is_border_radius_rect_value(a) && is_border_radius_rect_value(b) => {
            vec![mk(corner_a, a), mk(corner_b, b)]
        }
        _ => vec![],
    }
}

/// 校验侧边简写斜杠组的 1-2 个半径值（`<h> <v>?`），返回原样拼接串交给 longhand
/// 解析（parse_radius_two_axis）。>2 值或含非法值 → None（整条声明按非法忽略）。
fn border_radius_side_group(value: &str) -> Option<String> {
    let parts = split_top_level_whitespace(value)?;
    if parts.len() > 2 || !parts.iter().all(|p| is_border_radius_rect_value(p)) {
        return None;
    }
    Some(parts.join(" "))
}

/// 展开 flex 简写（CSS Flexbox §7.1）。
///
/// 语法：`none | auto | initial | [ <'flex-grow'> <'flex-shrink'>? || <'flex-basis'> ]`
///
/// 解析是 **type-based**（非位置式）：`||` 组合文法允许分量任意序——裸
/// `<number>`（含 <number> 型 math）按出现序计入 grow、shrink，任何
/// `<width>`/百分比/关键字（auto/content 等）计入 basis（k38443，旧实现按
/// parts.len() 逐位判定，与 `flex: 7% 8` 等 reorder 形相悖）。因此：
/// - `none` → grow: 0, shrink: 0, basis: auto
/// - `auto` → grow: 1, shrink: 1, basis: auto
/// - `initial` → grow: 0, shrink: 1, basis: auto
/// - 单值 `<number>`（如 `flex:1`）→ grow, shrink: 1, basis: 0%
/// - 单值 `<width>`（如 `flex:50%`）→ grow: 1, shrink: 1, basis: <width>
///   （k38443，旧实现 grow=0 与 Chromium oracle `flex:100px`→`1 1 100px` 相悖）
/// - 多值（如 `flex:1 2` / `flex:1 100px` / `flex:0 auto` / `flex:7% 8`）→
///   number 槽序 + basis；省略 grow/shrink 补 "1"、省略 basis 补 "0%"，
///   basis 裸零 canonical "0px"
fn expand_flex(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    let value = value.trim();
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    // 判定一个 token 是否为裸 `<number>`（可作 flex-grow/shrink）。
    // `f64::parse` 拒绝带单位的长度/百分比（"100px"/"50%"），但接受 "inf"/"nan"，
    // 故用 `is_finite()` 排除这两个非有效 CSS 数字的边界；grow/shrink 文法 =
    // <number [0,∞)>（§7.1）——裸负数拒（k38443，flex-invalid `-2` 钉面；slot
    // 失位落 basis、parse_flex_basis 负值同拒 → 整条无效）。
    let is_number = |s: &str| s.parse::<f64>().map(|n| n.is_finite() && n >= 0.0).unwrap_or(false);
    // grow/shrink 槽文法 = <number>（css-values-4 §8.1：math functions 在 <number>
    // 语境合法）——裸数字直解；math 表达式须 <number> 型（calc_expr_is_number 型别
    // 表）：`calc(infinity)`/`calc(1 + 2)` 过门交长手 R5333 臂求值（∞/负值语义拒绝
    // 在长手），`calc(1px)` 型别 Length 不过门（单值臂落到 basis、三值臂整条无效，
    // 与 `flex: 100px 1 0px` 同判）。R5562：旧裸 parse 门把 `flex: calc(infinity)
    // 0 0px`（flex-grow-009 页形）三长手整条丢弃 → grow 回落 0。
    let is_number_slot = |s: &str| {
        is_number(s)
            || zero_css_parser::values::parse_math_function(s)
                .map(|e| zero_css_parser::values::parse_extended::calc_expr_is_number(&e))
                .unwrap_or(false)
    };

    if value.eq_ignore_ascii_case("none") {
        return vec![mk("flex-grow", "0"), mk("flex-shrink", "0"), mk("flex-basis", "auto")];
    }
    if value.eq_ignore_ascii_case("auto") {
        return vec![mk("flex-grow", "1"), mk("flex-shrink", "1"), mk("flex-basis", "auto")];
    }
    if value.eq_ignore_ascii_case("initial") {
        return vec![mk("flex-grow", "0"), mk("flex-shrink", "1"), mk("flex-basis", "auto")];
    }
    // R2464：其余 CSS-wide 关键字（inherit/unset/revert/revert-layer）透传到 grow/shrink/basis
    //（initial 已由上式特化为 spec 初值 0/1/auto）。
    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(
            value,
            &["flex-grow", "flex-shrink", "flex-basis"],
            important,
            specificity,
        );
    }

    // R3750：math 函数内部空白不是组件边界（`flex: 1 calc(100px + 2em)`）。
    let Some(parts) = split_top_level_whitespace(value) else {
        return vec![];
    };
    // k38443：`||` 组合文法重序（css-flexbox-1 §7.1，type-based 非逐位）。
    // `<'flex-grow'> <'flex-shrink'>?` 是 `||` 的**原子复合**——number 槽
    // （两长手均为 <number>，含 <number> 型 math，R5562 同门）按出现序填充
    // grow、shrink，整体位于 basis 前**或**后，不得横跨两侧（`1 3px 2` 非法，
    // flex-invalid 钉面）；非 number 槽唯一 → basis，经 is_flex_basis_token 文法
    // 单源校验（R4086 sizing 关键字识别＋k206 Stretch 过门臂同源）。第三个
    // number 槽或第二个非 number 槽 → 整条无效。supports 门（engine
    // `decl_supported` flex 前置臂）与 shim inline 写面展开臂同源消费本函数
    // ——无效形必须返回空，否则 CSS.supports 对非法简写形判伪真。
    // https://drafts.csswg.org/css-flexbox-1/#flex-property
    let mut nums_before: Vec<&str> = Vec::with_capacity(2);
    let mut nums_after: Vec<&str> = Vec::with_capacity(2);
    let mut basis: Option<&str> = None;
    for part in &parts {
        if is_number_slot(part) {
            let slot = if basis.is_some() {
                &mut nums_after
            } else {
                &mut nums_before
            };
            if slot.len() < 2 {
                slot.push(part);
                continue;
            }
            // 双 number 槽已满且 basis 缺席：第三槽 unitless zero 双文法消解
            // 取 basis（§7.1.1 `flex: 1 2 0` → grow 1 shrink 2 basis 0，WPT
            // flex-valid `'1 2 0'`→`'1 2 0px'` 钉面）；其余第三 number 槽
            //（`1 2 3`）整条无效。
            if basis.is_none() && crate::property::parse::parse_flex_basis(part).is_some() {
                basis = Some(part);
                continue;
            }
            return vec![];
        } else if basis.is_some() || !crate::property::parse::is_flex_basis_token(part) {
            return vec![];
        } else {
            basis = Some(part);
        }
    }
    // number 槽横跨 basis 两侧 → grow/shrink 复合被拆分，整条无效。
    if !nums_before.is_empty() && !nums_after.is_empty() {
        return vec![];
    }
    let nums = if nums_before.is_empty() {
        &nums_after
    } else {
        &nums_before
    };
    // §7.1.1 省略规则：grow/shrink 省略 → "1"（单值 basis 形 `flex: 50%` ≡
    // `1 1 50%`，WPT flex-serialization-from-longhands oracle 钉面）；basis
    // 省略（纯 number 形）→ "0%"——百分比非长度 0，Chromium getComputedStyle
    // `flex: 1` → flex-basis "0%"（R2754 oracle 核实）。
    let grow = nums.first().copied().unwrap_or("1");
    let shrink = nums.get(1).copied().unwrap_or("1");
    // basis 裸零单位形 canonical "0px"（css-values-4 §serializing-lengths：
    // unitless 0 串化 0px；WPT flex-valid `'1 2 0'`→`'1 2 0px'`＋
    // flex-serialization-from-longhands 'A unitless zero flex-basis serializes
    // as 0px' 钉面。接受面镜像 parse_length 的 `"" if num == 0.0` 臂，不引入
    // 新文法）。
    let basis_canon = match basis {
        Some(b) if b.parse::<f64>().is_ok_and(|n| n == 0.0) => "0px",
        Some(b) => b,
        None => "0%",
    };
    vec![
        mk("flex-grow", grow),
        mk("flex-shrink", shrink),
        mk("flex-basis", basis_canon),
    ]
}

/// 按空格分割字符串，但保留括号内的内容不分割。
fn split_outside_parens(s: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;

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
            ' ' | '\t' if depth == 0 => {
                if !current.is_empty() {
                    result.push(std::mem::take(&mut current));
                }
            }
            _ => {
                current.push(ch);
            }
        }
    }

    if !current.is_empty() {
        result.push(current);
    }

    result
}

// https://drafts.csswg.org/css-syntax-3/#component-value
pub(crate) fn split_top_level_whitespace(value: &str) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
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
                    let part = value[part_start..index].trim();
                    if !part.is_empty() {
                        parts.push(part);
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
        let part = value[part_start..].trim();
        if !part.is_empty() {
            parts.push(part);
        }
    }
    Some(parts)
}

fn expand_axis_logical_with(
    value: &str,
    start_prop: &str,
    end_prop: &str,
    is_valid: fn(&str) -> bool,
    important: bool,
    specificity: (u32, u32, u32),
) -> Vec<MatchingDecl> {
    let Some(parts) = split_top_level_whitespace(value) else {
        return vec![];
    };
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };
    let valid = matches_css_wide_keyword(value) || parts.iter().all(|part| is_valid(part));
    match parts.len() {
        1 if valid => vec![mk(start_prop, parts[0]), mk(end_prop, parts[0])],
        2 if valid => vec![mk(start_prop, parts[0]), mk(end_prop, parts[1])],
        _ => vec![],
    }
}

/// 展开 grid-column / grid-row 简写。
///
/// https://drafts.csswg.org/css-grid-2/#placement-shorthands
///
/// `grid-column: 1` → `grid-column-start: 1; grid-column-end: auto`
/// `grid-column: 1 / 3` → `grid-column-start: 1; grid-column-end: 3`
/// `grid-column: span 2` → `grid-column-start: span 2; grid-column-end: auto`
fn expand_grid_axis(
    value: &str,
    start_prop: &str,
    end_prop: &str,
    important: bool,
    specificity: (u32, u32, u32),
) -> Vec<MatchingDecl> {
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };
    if matches_css_wide_keyword(value) {
        return vec![mk(start_prop, value), mk(end_prop, value)];
    }
    if crate::property::parse::parse_grid_line_shorthand(value).is_none() {
        return vec![];
    }
    if let Some(slash_pos) = value.find('/') {
        let start = value[..slash_pos].trim();
        let end = value[slash_pos + 1..].trim();
        vec![mk(start_prop, start), mk(end_prop, end)]
    } else {
        vec![mk(start_prop, value.trim()), mk(end_prop, "auto")]
    }
}

/// 展开 grid-area 简写。
///
/// https://drafts.csswg.org/css-grid-2/#placement-shorthands
///
/// 单个命名区域会同时设置四个 line longhand；单个数字/auto 只设置 row-start。
///
/// `grid-area: 1` → row-start: 1
/// `grid-area: header` → row-start/end and column-start/end: header
/// `grid-area: 1 / 2` → row-start: 1, col-start: 2
/// `grid-area: 1 / 2 / 3` → row-start: 1, col-start: 2, row-end: 3
/// `grid-area: 1 / 2 / 3 / 4` → row-start: 1, col-start: 2, row-end: 3, col-end: 4
fn expand_grid_area(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };
    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(
            value,
            &["grid-row-start", "grid-row-end", "grid-column-start", "grid-column-end"],
            important,
            specificity,
        );
    }
    if crate::property::parse::parse_grid_area_shorthand(value).is_none() {
        return vec![];
    }
    // 用 `/` 分割，但 span 内部可能有空格
    let parts: Vec<&str> = value.split('/').map(|s| s.trim()).collect();
    match parts.len() {
        1 if matches!(
            crate::property::parse::parse_grid_line(parts[0]),
            Some(crate::property::GridLineValue::Name(_))
        ) =>
        {
            vec![
                mk("grid-row-start", parts[0]),
                mk("grid-row-end", parts[0]),
                mk("grid-column-start", parts[0]),
                mk("grid-column-end", parts[0]),
            ]
        }
        1 => vec![
            mk("grid-row-start", parts[0]),
            mk("grid-row-end", "auto"),
            mk("grid-column-start", "auto"),
            mk("grid-column-end", "auto"),
        ],
        2 => vec![
            mk("grid-row-start", parts[0]),
            mk("grid-row-end", "auto"),
            mk("grid-column-start", parts[1]),
            mk("grid-column-end", "auto"),
        ],
        3 => vec![
            mk("grid-row-start", parts[0]),
            mk("grid-row-end", parts[2]),
            mk("grid-column-start", parts[1]),
            mk("grid-column-end", "auto"),
        ],
        4 => vec![
            mk("grid-row-start", parts[0]),
            mk("grid-row-end", parts[2]),
            mk("grid-column-start", parts[1]),
            mk("grid-column-end", parts[3]),
        ],
        _ => vec![],
    }
}

/// 展开 place-items / place-content / place-self 简写。
///
/// https://drafts.csswg.org/css-align-3/#place-items-property
/// https://drafts.csswg.org/css-align-3/#place-content-property
/// https://drafts.csswg.org/css-align-3/#place-self-property
///
/// `place-items: center` → align-items: center; justify-items: center
/// `place-items: start end` → align-items: start; justify-items: end
///
/// 单值时两个子属性获得相同值，双值时分别对应 align 和 justify。两侧长手值
/// 各自可为多 token（css-align-3 `first/last baseline`、R5401 `safe/unsafe
/// <position>`），按 `<align> <justify>?` 语法先试 align 贪婪取最长合法前缀的
/// 双值形，无合法切分再试单值形（整值同给两侧，如 `place-content: safe center`）。
fn expand_place(
    value: &str,
    align_prop: &str,
    justify_prop: &str,
    important: bool,
    specificity: (u32, u32, u32),
) -> Vec<MatchingDecl> {
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };
    if matches_css_wide_keyword(value) {
        return vec![mk(align_prop, value), mk(justify_prop, value)];
    }
    let parts: Vec<&str> = value.split_whitespace().collect();
    for k in (1..parts.len()).rev() {
        let (align_val, justify_val) = (parts[..k].join(" "), parts[k..].join(" "));
        if is_place_longhand_value(align_prop, &align_val) && is_place_longhand_value(justify_prop, &justify_val) {
            return vec![mk(align_prop, &align_val), mk(justify_prop, &justify_val)];
        }
    }
    let whole = parts.join(" ");
    if is_place_longhand_value(align_prop, &whole) && is_place_longhand_value(justify_prop, &whole) {
        return vec![mk(align_prop, &whole), mk(justify_prop, &whole)];
    }
    vec![]
}

fn is_place_longhand_value(property: &str, value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    match property {
        "align-items" | "align-self" | "justify-content" => {
            zero_css_parser::values::parse_alignment_for(property, value).is_some()
        }
        "align-content" => {
            // R5401（css-align-3 §overflow-values）：safe/unsafe 前缀仅可与位置关键字
            // 组合（与 apply_advanced 接受集一致，不放宽；`safe stretch` 等仍非法）。
            let (rest, has_overflow) = if let Some(r) = lower.strip_prefix("safe ") {
                (r, true)
            } else if let Some(r) = lower.strip_prefix("unsafe ") {
                (r, false)
            } else {
                (lower.as_str(), false)
            };
            let bare = matches!(
                rest,
                "auto"
                    | "normal"
                    | "start"
                    | "end"
                    | "flex-start"
                    | "flex-end"
                    | "center"
                    | "stretch"
                    | "baseline"
                    | "space-between"
                    | "space-around"
                    | "space-evenly"
            );
            bare && (!has_overflow || matches!(rest, "start" | "end" | "flex-start" | "flex-end" | "center"))
        }
        "justify-items" | "justify-self" => matches!(
            lower.as_str(),
            "auto" | "normal" | "start" | "end" | "center" | "stretch" | "baseline" | "left" | "right"
        ),
        _ => false,
    }
}

/// 展开 grid-template 简写。
///
/// 简单形式：`grid-template: <rows> / <columns>`
/// - 按 `/` 分割，第一部分为 grid-template-rows，第二部分为 grid-template-columns
/// - 若 rows 部分含引号字符串，提取为 grid-template-areas
///
/// 示例：
/// - `grid-template: 100px 200px / 1fr 1fr 1fr`
///   → grid-template-rows: 100px 200px; grid-template-columns: 1fr 1fr 1fr
/// - `grid-template: "header header" 50px "main main" 1fr / 1fr 1fr`
///   → grid-template-areas + grid-template-rows + grid-template-columns
///
/// CSS Grid Lanes 简写级联展开（刀 GRID-LANES-REGISTER）：文法与四长手
/// 产出单点复用 [`crate::property::grid_lanes_longhand_values`]（CSSOM
/// 展开同源），原子校验——文法不过整条丢弃，不产生部分展开。
/// <https://drafts.csswg.org/css-grid-3/#grid-lanes-shorthand>
fn expand_grid_lanes(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    let value = value.trim();
    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(
            value,
            crate::property::GRID_LANES_SHORTHAND_LONGHANDS,
            important,
            specificity,
        );
    }
    crate::property::grid_lanes_longhand_values(value)
        .map(|pairs| {
            pairs
                .into_iter()
                .map(|(prop, val)| (prop.to_string(), val, important, specificity))
                .collect()
        })
        .unwrap_or_default()
}

fn expand_grid_template(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };
    let value = value.trim();

    // https://drafts.csswg.org/css-grid-2/#explicit-grid-shorthand
    // Validate expanded longhands atomically so unsupported track/area grammar cannot partially
    // survive cascade via the shorthand path.
    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(
            value,
            &["grid-template-areas", "grid-template-rows", "grid-template-columns"],
            important,
            specificity,
        );
    }
    if value.eq_ignore_ascii_case("none") {
        return vec![
            mk("grid-template-areas", "none"),
            mk("grid-template-rows", "none"),
            mk("grid-template-columns", "none"),
        ];
    }

    // 按 `/` 分割为 rows 部分和 columns 部分
    if let Some(slash_pos) = value.find('/') {
        let rows_part = value[..slash_pos].trim();
        let cols_part = value[slash_pos + 1..].trim();
        if rows_part.is_empty() || cols_part.is_empty() || cols_part.contains('/') {
            return vec![];
        }

        // 从 rows 部分提取引号字符串作为 grid-template-areas
        let Some((areas_str, rows_only)) = extract_quoted_areas(rows_part) else {
            return vec![];
        };
        let areas = if areas_str.is_empty() {
            None
        } else if let Some(Some(areas)) = crate::property::parse_grid_template_areas_value(&areas_str) {
            Some(areas)
        } else {
            return vec![];
        };
        let rows = if rows_only.is_empty() {
            None
        } else if let Some(Some(rows)) = crate::property::parse_grid_template_track_list(rows_only.trim()) {
            Some(rows)
        } else {
            return vec![];
        };
        let Some(Some(columns)) = crate::property::parse_grid_template_track_list(cols_part) else {
            return vec![];
        };

        let mut result = Vec::with_capacity(3);
        if let Some(areas) = areas {
            result.push(mk("grid-template-areas", &areas));
        }
        if let Some(rows) = rows {
            result.push(mk("grid-template-rows", &rows));
        }
        result.push(mk("grid-template-columns", &columns));
        result
    } else {
        // 无 `/`：整个值作为 rows
        let Some((areas_str, rows_only)) = extract_quoted_areas(value) else {
            return vec![];
        };
        let areas = if areas_str.is_empty() {
            None
        } else if let Some(Some(areas)) = crate::property::parse_grid_template_areas_value(&areas_str) {
            Some(areas)
        } else {
            return vec![];
        };
        let rows = if rows_only.is_empty() {
            None
        } else if let Some(Some(rows)) = crate::property::parse_grid_template_track_list(rows_only.trim()) {
            Some(rows)
        } else {
            return vec![];
        };

        let mut result = Vec::with_capacity(2);
        if let Some(areas) = areas {
            result.push(mk("grid-template-areas", &areas));
        }
        if let Some(rows) = rows {
            result.push(mk("grid-template-rows", &rows));
        }
        result
    }
}

/// 从 grid-template 的 rows 部分提取引号区域字符串和纯行尺寸。
///
/// `"header header" 50px "main main" 1fr` →
///   areas: `"header header" "main main"`, rows_only: `50px 1fr`
fn extract_quoted_areas(rows_part: &str) -> Option<(String, String)> {
    let mut areas = String::new();
    let mut rows_tokens: Vec<String> = Vec::new();
    let mut quote: Option<char> = None;
    let mut current_area = String::new();
    let mut current_row_token = String::new();

    let flush_row_token = |token: &mut String, tokens: &mut Vec<String>| {
        let trimmed = token.trim().to_string();
        if !trimmed.is_empty() {
            tokens.push(trimmed);
        }
        token.clear();
    };

    for ch in rows_part.chars() {
        if ch == '"' || ch == '\'' {
            if quote == Some(ch) {
                // 闭引号
                current_area.push(ch);
                if !areas.is_empty() {
                    areas.push(' ');
                }
                areas.push_str(&current_area);
                current_area.clear();
                quote = None;
            } else if quote.is_none() {
                // 开引号 — 先 flush 任何正在累积的 row token
                flush_row_token(&mut current_row_token, &mut rows_tokens);
                current_area.clear();
                current_area.push(ch);
                quote = Some(ch);
            } else {
                current_area.push(ch);
            }
        } else if quote.is_some() {
            current_area.push(ch);
        } else {
            // 不在引号内，属于行尺寸
            current_row_token.push(ch);
        }
    }

    if quote.is_some() {
        return None;
    }

    // flush 最后一个 row token
    flush_row_token(&mut current_row_token, &mut rows_tokens);

    Some((areas, rows_tokens.join(" ")))
}

/// 展开 list-style 简写。
///
/// CSS `list-style` 简写格式为：
/// `list-style: [type] [position] [image]`
///
/// 识别每个部分：type 是关键字，position 是 inside/outside，其余视为 image。
/// 未指定的部分保持初始值。
fn expand_list_style(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    let value = value.trim();
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(
            value,
            &["list-style-position", "list-style-type", "list-style-image"],
            important,
            specificity,
        );
    }

    // CSS Lists 3 §5.1：`list-style: [<'list-style-position'> || <'list-style-image'> || <'list-style-type'>]`。
    // R2487 修三处缺口：① 旧实现 is_type 硬编码枚举，漏 R2445-R2450 预定义计数器样式（lower-greek/
    // georgian/hebrew/...）与全部自定义 @counter-style 名（`Custom-Style` 等）→ 这些 token 落「其他值
    // 暂不处理」→ type 退回默认 disc；② list-style-image（url()/image()）从不展开；③ 简写未复位 image。
    // 新实现：position→position 槽；url()/image()→image 槽；其余 token（含 `none` + 任意计数器样式名/
    // 自定义 ident，**保留大小写**——计数器样式名大小写敏感）→ type 槽。`none` 同时把 type 与 image
    // 默认置 none（CSS Lists 3：「The none keyword sets list-style-image to none and list-style-type
    // to none; other values are assigned to the property they fit」）。
    let tokens = split_outside_parens(value);
    let mut list_type: Option<String> = None;
    let mut position = "outside".to_string();
    let mut image: Option<String> = None;
    let mut none_seen = false;
    let mut seen_position = false;
    let mut seen_type = false;
    let mut seen_image = false;

    for token in &tokens {
        let t = token.trim();
        if t.is_empty() {
            continue;
        }
        let lower = t.to_ascii_lowercase();
        if t.eq_ignore_ascii_case("inside") || t.eq_ignore_ascii_case("outside") {
            if seen_position {
                return vec![];
            }
            seen_position = true;
            position = t.to_ascii_lowercase();
        } else if lower.starts_with("url(") || lower.starts_with("image(") || lower.starts_with("image-set(") {
            if seen_image {
                return vec![];
            }
            seen_image = true;
            image = Some(t.to_string());
        } else if t.eq_ignore_ascii_case("none") {
            none_seen = true;
        } else {
            if seen_type {
                return vec![];
            }
            seen_type = true;
            // 任意计数器样式（内置关键字或自定义 @counter-style 名）——保留原样大小写，
            // 由 list-style-type longhand parser 负责关键字匹配/自定义名解析。
            list_type = Some(t.to_string());
        }
    }

    // type 默认：显式 token > none_seen→none > 初始 disc。
    let final_type = list_type
        .clone()
        .or_else(|| if none_seen { Some("none".to_string()) } else { None })
        .unwrap_or_else(|| "disc".to_string());
    // image 默认 none（初始值即 none；显式 url 覆盖；`none` 关键字亦 none——简写须复位 image）。
    let final_image = image.unwrap_or_else(|| "none".to_string());

    if zero_css_parser::values::parse_list_style_type(&final_type).is_none()
        || zero_css_parser::values::parse_list_style_position(&position).is_none()
        || zero_css_parser::values::parse_list_style_image(&final_image).is_none()
    {
        return vec![];
    }

    vec![
        mk("list-style-type", &final_type),
        mk("list-style-position", &position),
        mk("list-style-image", &final_image),
    ]
}

/// 展开 outline 简写。
///
/// CSS `outline` 简写格式为：
/// `outline: [width] [style] [color]`
///
/// 各部分顺序无关，未指定的部分使用初始值。
fn expand_outline(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    let value = value.trim();
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    // "none" → 全部重置（R2354：关键字大小写不敏感）
    if value.eq_ignore_ascii_case("none") {
        return vec![
            mk("outline-width", "0px"),
            mk("outline-style", "none"),
            mk("outline-color", "currentcolor"),
        ];
    }
    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(
            value,
            &["outline-width", "outline-style", "outline-color"],
            important,
            specificity,
        );
    }

    let toks = zero_css_parser::values::split_paren_aware_tokens(value);
    let parts: Vec<&str> = toks.iter().map(|s| s.as_str()).collect();
    let mut width = "0px";
    let mut style = "none";
    let mut color = "currentcolor";
    let mut seen_width = false;
    let mut seen_style = false;
    let mut seen_color = false;

    for part in parts {
        if is_border_style_keyword(part) {
            if seen_style {
                return vec![];
            }
            seen_style = true;
            style = part;
        } else if looks_like_length(part) {
            // R5090：同 border——<line-width> 非负（css-ui-3 §outline-width）。
            // OPTIMIZATION: 负号先行短路——env 读取仅在罕见负 token 路径。
            if part.trim_start().starts_with('-') && crate::env_cache::default_on("ZW_SHORTHAND_NEG_WIDTH_INVALID") {
                return vec![];
            }
            if seen_width {
                return vec![];
            }
            seen_width = true;
            width = part;
        } else if looks_like_color(part) {
            if seen_color {
                return vec![];
            }
            seen_color = true;
            color = part;
        } else {
            return vec![];
        }
    }

    vec![
        mk("outline-width", width),
        mk("outline-style", style),
        mk("outline-color", color),
    ]
}

/// 展开 columns 简写。
///
/// CSS `columns` 简写格式为：
/// `columns: [column-count] [column-width]`
///
/// - 单个整数（如 `3`）→ column-count: 3, column-width: auto
/// - 单个长度值（如 `200px`）→ column-count: auto, column-width: 200px
/// - 双值（如 `3 200px`）→ column-count: 3, column-width: 200px
fn expand_columns(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    let value = value.trim();
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    // css-multicol-2 §4.5：columns 声明同时复位 column-wrap（ED 2026-02）。
    // css-wide 关键字经 wide 通道落全部四 longhand。
    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(
            value,
            &["column-width", "column-count", "column-height", "column-wrap"],
            important,
            specificity,
        );
    }

    /// 检查值是否为有效的 column-count 值（正整数或 auto）。
    /// CSS Multicol §3.2：column-count 须为正整数；0 非法（zero-column-width-layout：
    /// `columns: 0` 的 0 不可归 column-count，须归 column-width）。
    fn is_valid_column_count(s: &str) -> bool {
        s.eq_ignore_ascii_case("auto") || s.parse::<u32>().is_ok_and(|n| n >= 1)
    }

    /// 检查值是否为有效的 column-width 值（非负长度、math 长度或 auto）。
    /// CSS Multi-column §3.1: <length [0,∞]> | auto.
    fn is_valid_column_width(s: &str) -> bool {
        use zero_css_parser::values::{ColumnWidthValue, LengthValue};

        if s.eq_ignore_ascii_case("auto") {
            return true;
        }
        if s.eq_ignore_ascii_case("thin")
            || s.eq_ignore_ascii_case("medium")
            || s.eq_ignore_ascii_case("thick")
            || s.eq_ignore_ascii_case("min-content")
            || s.eq_ignore_ascii_case("max-content")
            || s.eq_ignore_ascii_case("fit-content")
        {
            return false;
        }
        // R3749：与 `column-width` longhand 共用消费端 grammar（CSS Values §4
        // <length-percentage> math + calc-range 非常量负分量拒绝）。
        match zero_css_parser::values::parse_column_width(s) {
            Some(ColumnWidthValue::Auto) => true,
            Some(ColumnWidthValue::Length(length)) => match length {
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
                | LengthValue::Ric(v) => v >= 0.0,
                LengthValue::Calc(_) => true,
                _ => false,
            },
            None => false,
        }
    }

    // R3749：math 函数内部空白不是组件边界（`columns: 2 calc(6em + 5px)`）。
    // css-multicol-2 §4.5：文法扩为 `[ <'column-width'> || <'column-count'> ]
    // [ / <'column-height'> ]?`——斜杠段（若在）为 column-height 单值。先按
    // 括号外空白切分（calc 内 '/' 不碎），再对含 '/' 的括号外段补拆（CSS
    // tokenization 中 '/' 自成 token、空白可选：'10/100px' ≡ '10 / 100px'）。
    let Some(parts) = split_top_level_whitespace(value) else {
        return vec![];
    };
    let mut tokens: Vec<&str> = Vec::new();
    let mut slash_count = 0usize;
    for part in parts {
        if part.contains('(') {
            // 函数形整体保留（calc 内斜杠是运算符不是分隔符）
            tokens.push(part);
        } else if part.contains('/') {
            // CSS tokenization：'/' 自成 token、与相邻 token 空白可选——'10/100px'
            // （粘连）、'12em/ 14em'（左粘）、'/14em'（右粘）、'12em / 14em'
            //（'/' 单独成段）四形同构。split 的段首/段尾空 segment 是粘连边界
            // 产物（跳过），中段空（'a//b'）残缺拒收。
            let segs: Vec<&str> = part.split('/').collect();
            let n = segs.len();
            if n > 2 && segs[1..n - 1].iter().any(|s| s.is_empty()) {
                return vec![]; // 'a//b' 连续斜杠残缺
            }
            let mut first = true;
            for (i, seg) in segs.iter().enumerate() {
                if !first {
                    tokens.push("/");
                    slash_count += 1;
                }
                first = false;
                if seg.is_empty() {
                    if i == 0 || i == n - 1 {
                        continue; // 粘连边界空段
                    }
                    return vec![];
                }
                tokens.push(seg);
            }
        } else {
            tokens.push(part);
        }
    }
    if slash_count > 1 {
        return vec![]; // 文法仅容一个斜杠段
    }
    let slash_pos = tokens.iter().position(|t| *t == "/");
    let (pre, height_seg) = match slash_pos {
        Some(pos) => {
            let height_seg = &tokens[pos + 1..];
            if height_seg.len() != 1 {
                return vec![]; // 斜杠后须恰一个 column-height 值
            }
            (&tokens[..pos], Some(height_seg[0]))
        }
        None => (&tokens[..], None),
    };
    // column-height 文法 = auto | <length [0,∞]>（css-multicol-2 §4.2）——与
    // column-width 同形，共用 [`is_valid_column_width`] 文法门。
    if let Some(h) = height_seg {
        if !is_valid_column_width(h) {
            return vec![];
        }
    }
    let mut longhands = match pre.len() {
        // 斜杠前 width||count 组为文法必选（无 `?`）——空 pre（如 `columns: / 20px`）无效。
        0 => return vec![],
        1 => {
            // 单值：判断是正整数（column-count）还是长度（column-width）。
            // 0 非正整数 → 归 column-width（CSS Multicol §3.2：column-count 须 ≥1）。
            let is_positive_int = pre[0].parse::<u32>().is_ok_and(|n| n >= 1);
            if is_positive_int || pre[0] == "auto" {
                vec![mk("column-count", pre[0]), mk("column-width", "auto")]
            } else if is_valid_column_width(pre[0]) {
                vec![mk("column-count", "auto"), mk("column-width", pre[0])]
            } else {
                // 无效值 — 整个声明无效
                return vec![];
            }
        }
        2 => {
            // 双值：CSS Multicol §3.4 `columns: <column-width> || <column-count>`，顺序无关。
            // 消歧规则：正整数 → column-count；长度 → column-width；auto 填余下槽位。
            // R1425 修复：旧逻辑 `parts[0]=="auto"` 把 auto 当 count 指示，致 `auto 6` 误解析为
            // column-count:auto + column-width:6（应 column-count:6 + column-width:auto），使
            // `columns: auto N` 案（如 multicol-columns-007）列数变 auto → 退回 column-width 驱动。
            let p0_int = pre[0].parse::<u32>().is_ok_and(|n| n >= 1);
            let p1_int = pre[1].parse::<u32>().is_ok_and(|n| n >= 1);
            let (count_val, width_val) = if p0_int {
                (pre[0], pre[1])
            } else if p1_int {
                (pre[1], pre[0])
            } else if is_valid_column_width(pre[0]) && !pre[0].eq_ignore_ascii_case("auto") {
                // pre[0] 是长度 → width，pre[1]（auto 或长度）→ count
                (pre[1], pre[0])
            } else {
                // pre[0] 非 int/length（即 auto）→ count，pre[1] → width
                (pre[0], pre[1])
            };
            // 验证两个值都有效：count 必须是整数/auto，width 必须是长度/auto
            if is_valid_column_count(count_val) && is_valid_column_width(width_val) {
                vec![mk("column-count", count_val), mk("column-width", width_val)]
            } else {
                // 无效值（如 "8 normal"）— 整个声明无效，不覆盖先前值
                return vec![];
            }
        }
        _ => return vec![],
    };
    // column-height 是 columns 文法内 longhand（css-multicol-2 §4.5）——省略段
    // 按简写语义落初值 auto（css-cascade 简写规则：文法内省略组件 = initial）。
    longhands.push(mk("column-height", height_seg.unwrap_or("auto")));
    // 有效 columns 声明复位 column-wrap 初值（css-multicol-2 §4.5 明文；
    // column-wrap 不在文法内，同节明文规定复位）。
    longhands.push(mk("column-wrap", "auto"));
    longhands
}

/// rule-color 简写展开（css-gaps-1 §rule-shorthand-properties）：同值写入
/// row/column 双 rule-color。列表文法裁决单点 parse_rule_color_list
///（css-wide 关键字先判透传，column-rule 臂同款）。非法值空 Vec = 展开拒。
/// driving: css-gaps 语料 gap-decorations-color-{valid,invalid} rule-color 槽。
/// https://drafts.csswg.org/css-gaps-1/#rule-shorthand-properties
fn expand_rule_color(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    let value = value.trim();
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(value, &["row-rule-color", "column-rule-color"], important, specificity);
    }

    if zero_css_parser::values::parse_rule_color_list(value).is_none() {
        return vec![];
    }
    vec![mk("row-rule-color", value), mk("column-rule-color", value)]
}

/// rule-width / rule-style 简写展开（css-gaps-1 §rule-shorthand-properties）：
/// 同值双写 row/column 对应 longhand（expand_rule_color 同模板）。列表文法
/// 裁决单点（width `parse_rule_width_list` / style `parse_rule_style_list`）。
/// css-wide 关键字透传双子属性。
/// driving: css-gaps 语料 gap-decorations-{width,style}-{valid,computed} 槽。
fn expand_rule_dimension(value: &str, important: bool, specificity: (u32, u32, u32), dim: &str) -> Vec<MatchingDecl> {
    let value = value.trim();
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    let (row_prop, col_prop) = (format!("row-{dim}"), format!("column-{dim}"));
    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(value, &[&row_prop, &col_prop], important, specificity);
    }

    let ok = match dim {
        "rule-width" => zero_css_parser::values::parse_rule_width_list(value).is_some(),
        "rule-break" => zero_css_parser::values::parse_rule_break(value).is_some(),
        "rule-visibility-items" => zero_css_parser::values::parse_rule_visibility_items(value).is_some(),
        _ => zero_css_parser::values::parse_rule_style_list(value).is_some(),
    };
    if !ok {
        return vec![];
    }
    vec![mk(&row_prop, value), mk(&col_prop, value)]
}

// ── css-gaps-1 §inset：rule-inset 简写族展开 ──────────────────────────────

/// rule-inset 四槽位（quad 投影键）。
#[derive(Clone, Copy, PartialEq)]
enum RuleInsetSlot {
    /// cap 侧 start 槽。
    CapStart,
    /// cap 侧 end 槽。
    CapEnd,
    /// junction 侧 start 槽。
    JunctionStart,
    /// junction 侧 end 槽。
    JunctionEnd,
}

/// 简写名 → 覆盖 (longhand, 槽位) 目标表（css-gaps-1 §inset 15 简写；
/// shorthand-testcommon rule_properties 映射同源）。
fn rule_inset_targets(prop: &str) -> Option<&'static [(&'static str, RuleInsetSlot)]> {
    use RuleInsetSlot::*;
    match prop {
        "rule-inset" => Some(&[
            ("column-rule-inset-cap-start", CapStart),
            ("column-rule-inset-cap-end", CapEnd),
            ("column-rule-inset-junction-start", JunctionStart),
            ("column-rule-inset-junction-end", JunctionEnd),
            ("row-rule-inset-cap-start", CapStart),
            ("row-rule-inset-cap-end", CapEnd),
            ("row-rule-inset-junction-start", JunctionStart),
            ("row-rule-inset-junction-end", JunctionEnd),
        ]),
        "column-rule-inset" => Some(&[
            ("column-rule-inset-cap-start", CapStart),
            ("column-rule-inset-cap-end", CapEnd),
            ("column-rule-inset-junction-start", JunctionStart),
            ("column-rule-inset-junction-end", JunctionEnd),
        ]),
        "row-rule-inset" => Some(&[
            ("row-rule-inset-cap-start", CapStart),
            ("row-rule-inset-cap-end", CapEnd),
            ("row-rule-inset-junction-start", JunctionStart),
            ("row-rule-inset-junction-end", JunctionEnd),
        ]),
        "rule-inset-cap" => Some(&[
            ("column-rule-inset-cap-start", CapStart),
            ("column-rule-inset-cap-end", CapEnd),
            ("row-rule-inset-cap-start", CapStart),
            ("row-rule-inset-cap-end", CapEnd),
        ]),
        "column-rule-inset-cap" => Some(&[
            ("column-rule-inset-cap-start", CapStart),
            ("column-rule-inset-cap-end", CapEnd),
        ]),
        "row-rule-inset-cap" => Some(&[
            ("row-rule-inset-cap-start", CapStart),
            ("row-rule-inset-cap-end", CapEnd),
        ]),
        "rule-inset-junction" => Some(&[
            ("column-rule-inset-junction-start", JunctionStart),
            ("column-rule-inset-junction-end", JunctionEnd),
            ("row-rule-inset-junction-start", JunctionStart),
            ("row-rule-inset-junction-end", JunctionEnd),
        ]),
        "column-rule-inset-junction" => Some(&[
            ("column-rule-inset-junction-start", JunctionStart),
            ("column-rule-inset-junction-end", JunctionEnd),
        ]),
        "row-rule-inset-junction" => Some(&[
            ("row-rule-inset-junction-start", JunctionStart),
            ("row-rule-inset-junction-end", JunctionEnd),
        ]),
        "rule-inset-start" => Some(&[
            ("column-rule-inset-cap-start", CapStart),
            ("column-rule-inset-junction-start", JunctionStart),
            ("row-rule-inset-cap-start", CapStart),
            ("row-rule-inset-junction-start", JunctionStart),
        ]),
        "column-rule-inset-start" => Some(&[
            ("column-rule-inset-cap-start", CapStart),
            ("column-rule-inset-junction-start", JunctionStart),
        ]),
        "row-rule-inset-start" => Some(&[
            ("row-rule-inset-cap-start", CapStart),
            ("row-rule-inset-junction-start", JunctionStart),
        ]),
        "rule-inset-end" => Some(&[
            ("column-rule-inset-cap-end", CapEnd),
            ("column-rule-inset-junction-end", JunctionEnd),
            ("row-rule-inset-cap-end", CapEnd),
            ("row-rule-inset-junction-end", JunctionEnd),
        ]),
        "column-rule-inset-end" => Some(&[
            ("column-rule-inset-cap-end", CapEnd),
            ("column-rule-inset-junction-end", JunctionEnd),
        ]),
        "row-rule-inset-end" => Some(&[
            ("row-rule-inset-cap-end", CapEnd),
            ("row-rule-inset-junction-end", JunctionEnd),
        ]),
        _ => None,
    }
}

/// rule-inset 简写族展开（css-gaps-1 §inset）：全值解析单点
/// `parse_rule_inset_quad`（双侧 `/` 结构与 {1,2} 复制语义单点），目标表槽位
/// 投影落 canonical 槽文本（`rule_inset_component_to_css`——裸零折 `0px`、
/// 单位保形）。非法值空 Vec = 展开拒。css-wide 关键字透传目标 longhand。
/// driving: css-gaps 语料 rule-inset-{valid,invalid,shorthand,…} 20 页。
/// https://drafts.csswg.org/css-gaps-1/#inset
fn expand_rule_inset(value: &str, important: bool, specificity: (u32, u32, u32), prop: &str) -> Vec<MatchingDecl> {
    let value = value.trim();
    let Some(targets) = rule_inset_targets(prop) else {
        return vec![];
    };
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    if matches_css_wide_keyword(value) {
        let names: Vec<&str> = targets.iter().map(|(name, _)| *name).collect();
        return wide_keyword_to_longhands(value, &names, important, specificity);
    }

    let Some(quad) = zero_css_parser::values::parse_rule_inset_quad(value) else {
        return vec![];
    };
    let slot_value = |slot: RuleInsetSlot| -> Option<String> {
        let c = match slot {
            RuleInsetSlot::CapStart => &quad.cap_start,
            RuleInsetSlot::CapEnd => &quad.cap_end,
            RuleInsetSlot::JunctionStart => &quad.junction_start,
            RuleInsetSlot::JunctionEnd => &quad.junction_end,
        };
        zero_css_parser::values::rule_inset_component_to_css(c)
    };
    let Some(decls) = targets
        .iter()
        .map(|(name, slot)| slot_value(*slot).map(|v| mk(name, &v)))
        .collect::<Option<Vec<_>>>()
    else {
        return vec![];
    };
    decls
}

/// gap-rule 联合简写展开目标（column-rule / row-rule / rule 三简写共享）。
#[derive(Clone, Copy, PartialEq)]
enum GapRuleTarget {
    /// 写 column-rule-{width,style,color}。
    Column,
    /// 写 row-rule-{width,style,color}。
    Row,
    /// 同值写 row/column 六 longhand。
    Both,
}

/// gap-rule 联合简写展开（css-gaps-1 §rule-shorthand-properties `<gap-rule-list>`）：
/// `column-rule` / `row-rule` / `rule` 共享。段模型三维度顺序无关（`||`），缺省
/// 分量展开期补初值（width→medium、style→none、color→currentcolor——shorthand.html
/// 页 `dashed` → width 'medium' 钉）；repeat 结构保形逐维对齐。联合文法裁决单点
/// `parse_gap_rule_list` + 投影 `project_{widths,styles,colors}`（specified 原文）。
/// css-wide 关键字透传全部目标 longhand。
/// driving: css-gaps 语料 gap-decorations-rule-shorthand{,-valid,-invalid,-computed}。
/// https://drafts.csswg.org/css-gaps-1/#rule-shorthand-properties
fn expand_gap_rule(
    value: &str,
    important: bool,
    specificity: (u32, u32, u32),
    target: GapRuleTarget,
) -> Vec<MatchingDecl> {
    let value = value.trim();
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    let parts: [&str; 6] = match target {
        GapRuleTarget::Column => [
            "column-rule-width",
            "column-rule-style",
            "column-rule-color",
            "",
            "",
            "",
        ],
        GapRuleTarget::Row => ["row-rule-width", "row-rule-style", "row-rule-color", "", "", ""],
        GapRuleTarget::Both => [
            "column-rule-width",
            "column-rule-style",
            "column-rule-color",
            "row-rule-width",
            "row-rule-style",
            "row-rule-color",
        ],
    };
    let n = if target == GapRuleTarget::Both { 6 } else { 3 };

    if matches_css_wide_keyword(value) {
        let names: Vec<&str> = parts[..n].to_vec();
        return wide_keyword_to_longhands(value, &names, important, specificity);
    }

    let Some(gap_parts) = zero_css_parser::values::parse_gap_rule_list(value) else {
        return vec![];
    };
    let Some(w) = zero_css_parser::values::project_widths(&gap_parts) else {
        return vec![];
    };
    let Some(s) = zero_css_parser::values::project_styles(&gap_parts) else {
        return vec![];
    };
    let Some(c) = zero_css_parser::values::project_colors(&gap_parts) else {
        return vec![];
    };
    let triples = [w, s, c];
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        out.push(mk(parts[i], triples[i % 3].as_str()));
    }
    out
}

/// @supports 求值用：`font` 简写值是否合法可解析（CSS Conditional §7：声明 supported
/// 的充要条件是 UA 能解析该值）。复用 `expand_font` 的严格校验（无 font-size 或负
/// line-height 等非法值 → 空 Vec = 不支持）。driving: WPT css-supports-024 `(font: 16px serif)`。
pub(crate) fn font_shorthand_supported(value: &str) -> bool {
    !expand_font(value, false, (0, 0, 0)).is_empty()
}

/// @supports 求值用：`font-variant` 简写值是否合法可解析。
/// https://drafts.csswg.org/css-fonts-4/#font-variant-prop
pub(crate) fn font_variant_shorthand_supported(value: &str) -> bool {
    !expand_font_variant(value, false, (0, 0, 0)).is_empty()
}

/// @supports 求值用：`background` 简写值是否合法可解析。
/// https://drafts.csswg.org/css-backgrounds-3/#the-background
pub(crate) fn background_shorthand_supported(value: &str) -> bool {
    !expand_background(value, false, (0, 0, 0)).is_empty()
}

/// @supports 求值用：`list-style` 简写值是否合法可解析。
/// https://drafts.csswg.org/css-lists-3/#list-style-property
pub(crate) fn list_style_shorthand_supported(value: &str) -> bool {
    !expand_list_style(value, false, (0, 0, 0)).is_empty()
}

/// 展开 font 简写。
///
/// 简化实现：`font: [style] [weight] <size>[/<line-height>] <family>`
/// 识别 font-weight 关键字、font-size 和 line-height（通过 `/` 分隔）以及 font-family。
fn expand_font(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    let value = value.trim();
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(
            value,
            &[
                "font-style",
                "font-weight",
                "font-size",
                "line-height",
                "font-family",
                "font-variant-ligatures",
                "font-variant-caps",
                "font-variant-numeric",
                "font-variant-east-asian",
                "font-variant-position",
                "font-variant-alternates",
                "font-stretch",
                "font-kerning",
                // css-fonts-4 §font-prop：简写 set 先复位全部子属性（同 bits 臂）。
                "font-size-adjust",
                "font-optical-sizing",
                "font-feature-settings",
                "font-variation-settings",
            ],
            important,
            specificity,
        );
    }

    let system_fonts = ["caption", "icon", "menu", "message-box", "small-caption", "status-bar"];
    if system_fonts.contains(&value.to_ascii_lowercase().as_str()) {
        // 系统字体关键字：设置所有子属性为 normal
        return vec![
            mk("font-style", "normal"),
            mk("font-weight", "normal"),
            mk("font-size", "medium"),
            mk("line-height", "normal"),
            mk("font-family", value),
            mk("font-variant-ligatures", "normal"),
            mk("font-variant-caps", "normal"),
            mk("font-variant-numeric", "normal"),
            mk("font-variant-east-asian", "normal"),
            mk("font-variant-position", "normal"),
            mk("font-variant-alternates", "normal"),
            mk("font-stretch", "normal"),
            mk("font-kerning", "auto"),
            mk("font-optical-sizing", "auto"),
            // css-fonts-4 §font-prop：简写 set 先复位全部子属性。
            mk("font-size-adjust", "none"),
            mk("font-feature-settings", "normal"),
            mk("font-variation-settings", "normal"),
        ];
    }

    // 刀 N 三期：位解析单源抽出（[parse_font_shorthand_parts]——展开面与
    // inline specified 重组面（engine font_shorthand_reconstruct）共用位模型）。
    let Some(bits) = parse_font_shorthand_parts(value) else {
        return vec![];
    };

    vec![
        mk("font-style", &bits.style),
        mk("font-weight", &bits.weight),
        mk("font-size", &bits.size),
        mk("line-height", &bits.line_height),
        mk("font-family", &bits.family),
        // CSS Fonts 4 §4: font shorthand resets font-variant, font-stretch, and font-kerning.
        mk("font-variant-ligatures", "normal"),
        // R3890：font-variant 位存在时以其值覆盖 reset（否则保持 reset 到 normal）。
        mk("font-variant-caps", bits.variant_caps.as_deref().unwrap_or("normal")),
        mk("font-variant-numeric", "normal"),
        mk("font-variant-east-asian", "normal"),
        mk("font-variant-position", "normal"),
        mk("font-variant-alternates", "normal"),
        // 刀 N：font-stretch 位存在时以其关键字值覆盖 reset（否则 reset 到 normal）。
        mk("font-stretch", bits.stretch.as_deref().unwrap_or("normal")),
        mk("font-kerning", "auto"),
        mk("font-optical-sizing", "auto"),
        // css-fonts-4 §font-prop：简写 set 先复位全部子属性（"All subproperties
        // of the font property are first reset to their initial values"）。
        // FIXME: font-synthesis(+weight/style/small-caps/position) 与 font-width
        // 亦属复位集，apply 面接受形未验证，暂缓。
        mk("font-size-adjust", "none"),
        mk("font-feature-settings", "normal"),
        mk("font-variation-settings", "normal"),
    ]
}

/// font 简写 declared 值位结构（[parse_font_shorthand_parts] 产物）。
/// 位值均为 declared 原文形（不归一不计算），展开面与 inline specified
/// 重组面（engine `font_shorthand_reconstruct`）共用同一份位语义。
pub struct FontShorthandParts {
    /// font-style 位（italic/oblique 原文；`normal` = 未出现占位）。
    pub style: String,
    /// font-variant 位（<'font-variant-caps'> 单 token 原文；`None` = 未出现）。
    pub variant_caps: Option<String>,
    /// font-weight 位（normal/bold/bolder/lighter/100–900 原文）。
    pub weight: String,
    /// font-stretch 位（九关键字原文；`None` = 未出现）。
    pub stretch: Option<String>,
    /// font-size 位（必填；关键字/长度/math 函数原文）。
    pub size: String,
    /// line-height 位（`normal` = 未出现占位）。
    pub line_height: String,
    /// font-family 位（必填；文法校验后的原文）。
    pub family: String,
}

/// font 简写值文法解析（位提取，css-fonts-4 §font-prop 文法单源）。
/// 文法门与 [expand_font] 展开判定完全同源：size/family 必填、非 normal
/// 值逐位至多一次（`||` 组合器）、family 位委托
/// [crate::property::parse::parse_font_family]（含刀 N 二期 CSS-wide
/// keyword 列表拒收门）。system font 关键字与整条 CSS-wide keyword 声明
/// 由调用方前置臂处理，不在本文法内。`None` = 文法 invalid。
pub fn parse_font_shorthand_parts(value: &str) -> Option<FontShorthandParts> {
    let mut weight = "normal".to_string();
    let mut style = "normal".to_string();
    // R3890：font 简写的 font-variant 位（CSS2.1 语法仅 normal | small-caps；
    // Fonts 4 将其扩展为 <'font-variant-caps'> 值域）。
    let mut variant_caps: Option<String> = None;
    // 刀 N（css-fonts-4 §font-prop 语法）：font-stretch 位（<font-stretch-css3>
    // = normal | 九关键字；% 形仅 longhand 文法，简写位不收）。
    let mut stretch: Option<String> = None;
    // 刀 N：非 normal 值逐位至多一次（css-fonts-4 `||` 组合器语义；normal 是
    // 四位各自合法值、可多次出现作占位——font-computed.html 排列空间驱动）。
    let mut style_seen = false;
    let mut variant_seen = false;
    let mut weight_seen = false;
    let mut stretch_seen = false;
    let mut size = "medium".to_string();
    let mut line_height = "normal".to_string();
    let mut family = String::new();

    let is_weight = |s: &str| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "normal"
                | "bold"
                | "bolder"
                | "lighter"
                | "100"
                | "200"
                | "300"
                | "400"
                | "500"
                | "600"
                | "700"
                | "800"
                | "900"
        )
    };

    let is_style = |s: &str| matches!(s.to_ascii_lowercase().as_str(), "italic" | "oblique");
    // 刀 N：font-stretch 位文法（<font-stretch-css3> = normal | 九关键字）——
    // 复用 [`zero_css_parser::values::parse_font_stretch`] 关键字表（同一映射
    // 单源；% 形简写位拒收，longhand 才收 css-fonts-4 §font-width-prop）。
    let is_stretch = |s: &str| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "ultra-condensed"
                | "extra-condensed"
                | "condensed"
                | "semi-condensed"
                | "semi-expanded"
                | "expanded"
                | "extra-expanded"
                | "ultra-expanded"
        )
    };
    // R3890：font 简写 font-variant 位可接受的 token——CSS2.1 为 normal | small-caps；
    // Fonts 4 扩展为 <'font-variant-caps'> 全值域（与 expand_font_variant 的 caps 臂同表）。
    let is_variant_caps_token = |s: &str| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "normal" | "small-caps" | "all-small-caps" | "petite-caps" | "all-petite-caps" | "unicase" | "titling-caps"
        )
    };

    let is_font_size = |s: &str| {
        use zero_css_parser::values::LengthValue;

        if matches!(
            s.to_ascii_lowercase().as_str(),
            "xx-small"
                | "x-small"
                | "small"
                | "medium"
                | "large"
                | "x-large"
                | "xx-large"
                | "xxx-large"
                | "smaller"
                | "larger"
        ) {
            return true;
        }
        matches!(
            zero_css_parser::values::parse_length(s),
            Some(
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
                    | LengthValue::Percentage(v)
            ) if v >= 0.0
        ) || zero_css_parser::values::parse_math_function(s).is_some()
    };

    // 找到 size 部分：包含数字或者带 / 的部分。
    // R3752：math 函数内部空白不是组件边界（`font: min(10px, 2em) serif`、
    // `font: calc(2em + 4px)/1.5 serif`）——括号/引号感知顶层空白切分。
    let parts = split_top_level_whitespace(value)?;
    let mut size_found = false;
    let mut family_parts: Vec<&str> = Vec::new();

    // R2486：`font-size / line-height` 的 `/` 允许两侧空白（CSS Fonts §4 font shorthand）。
    // spaced `/` 经顶层空白切分成独立 token；用 expect_line_height 旗在遇 `/` 后把下一
    // token 归 line-height（而非 family）。attached `16px/1.5`（含 math 前缀
    // `calc(2em + 4px)/1.5`）仍走 contains('/') 分支——math 内部 `/` 不存在（math 函数
    // 名与括号内不会有顶层 `/`），故 contains('/') 判定安全。
    let mut expect_line_height = false;
    for part in &parts {
        if expect_line_height {
            line_height = part.to_string();
            expect_line_height = false;
            continue;
        }
        if size_found {
            if *part == "/" {
                expect_line_height = true;
            } else {
                family_parts.push(part);
            }
        } else if part.eq_ignore_ascii_case("normal") {
            // 刀 N：`normal` 是 style/variant/weight/stretch 四位各自合法值，
            // 可多次出现作占位（css-fonts-4 `||` 组合器；font-computed.html
            // 排列空间 'normal normal normal italic 10px/normal Menu' 驱动）
            // ——不占槽位直接略过，缺省值已为 normal。
            continue;
        } else if part.contains('/') {
            // attached size/line-height 格式
            let sub: Vec<&str> = part.splitn(2, '/').collect();
            if !is_font_size(sub[0]) {
                return None;
            }
            size = sub[0].to_string();
            if sub.len() > 1 {
                line_height = sub[1].to_string();
            }
            size_found = true;
        } else if !size_found && is_font_size(part) {
            size = part.to_string();
            size_found = true;
        } else if !size_found && is_weight(part) && !weight_seen {
            weight = part.to_string();
            weight_seen = true;
        } else if !size_found && is_style(part) && !style_seen {
            style = part.to_string();
            style_seen = true;
        } else if variant_caps.is_none() && is_variant_caps_token(part) && !variant_seen {
            // R3890：font 简写的 font-variant 位（CSS2.1 §15.8 语法位 [normal | small-caps]）。
            // 旧实现未知 token 直接丢弃整条声明——font-011..015 族
            // （`font: italic small-caps bold 1in Ahem`）整简写失效。
            variant_caps = Some(part.to_string());
            variant_seen = true;
        } else if !size_found && is_stretch(part) && !stretch_seen {
            stretch = Some(part.to_string());
            stretch_seen = true;
        } else {
            return None;
        }
    }

    if !family_parts.is_empty() {
        family = family_parts.join(" ");
    }

    // CSS 规范：font 简写必须至少包含 font-size 和 font-family
    // 如果没有找到 size 部分，声明无效（除非是系统字体关键字）
    if !size_found {
        // 无效的 font 简写声明
        return None;
    }
    // 刀 N：font-family 亦为必填位（css-fonts-4 §font-prop：<'font-size'>
    // 与 <'font-family'> 不可省；`font: 16px` 形此前落入空 family 声明
    // 半展开——font-invalid 拒面）。
    if family_parts.is_empty() {
        return None;
    }
    // 刀 N：family 文法校验委托 longhand 单源（[`parse_font_family`]——ident
    // 字符集/引号形同一裁决，css-fonts-4 §family-name-value）。简写 family 位
    // 是 `<family-name>#` 逗号列表（css-fonts-4 §font-prop——`font: 14px Arial,
    // sans-serif` 合法，test_font_shorthand_supported_valid/字体栈语料锚定）；
    // 解析空 Vec（含非法字符如 `font: 16px 0simple`）整条拒收。
    // 刀 N 二期：family 位出现 CSS-wide keyword 段（`font: 16px inherit`）拒收
    // ——简写带 size 位必非整条 CSS-wide keyword 声明，keyword 出现在
    // `<family-name>#` 槽位恒非法（css-values-4 §custom-idents 排除集；不问段
    // 数——单段 `inherit` 同拒，与 longhand 本体「仅列表多段拒」门不同）。
    // driving: test_font_family_parsing `16px inherit`/`16px inherit, simple`
    // 简写组 556F。
    if crate::property::parse::font_family_list_has_css_wide_keyword(&family)
        || crate::property::parse::parse_font_family(&family).is_empty()
    {
        return None;
    }

    // CSS 规范：font 简写中 line-height 为负值时，整个声明无效
    // CSS Fonts §3.7: "Values have the same meanings as for their non-shorthand equivalents.
    // Negative <line-height> values are illegal."
    if line_height.starts_with('-') {
        return None;
    }

    Some(FontShorthandParts {
        style,
        variant_caps,
        weight,
        stretch,
        size,
        line_height,
        family,
    })
}

/// 展开 text-decoration 简写。
///
/// `text-decoration: [line] [style] [color]`
/// line: underline, overline, line-through, none
/// style: solid, double, dotted, dashed, wavy
/// color: 颜色值
fn expand_text_decoration(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    let value = value.trim();
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(
            value,
            &[
                "text-decoration-line",
                "text-decoration-style",
                "text-decoration-color",
                "text-decoration-thickness",
            ],
            important,
            specificity,
        );
    }

    if value.eq_ignore_ascii_case("none") {
        return vec![
            mk("text-decoration-line", "none"),
            mk("text-decoration-style", "solid"),
            mk("text-decoration-color", "currentcolor"),
            mk("text-decoration-thickness", "auto"),
        ];
    }

    let toks = zero_css_parser::values::split_paren_aware_tokens(value);
    let parts: Vec<&str> = toks.iter().map(|s| s.as_str()).collect();
    // https://drafts.csswg.org/css-text-decor-4/#text-decoration-property
    // 多值组合支持（CSS Text Decoration §3）：`text-decoration: underline overline red`
    // 需把多个 line 关键字累加为 `text-decoration-line: underline overline`（旧实现 `line = part`
    // 覆盖致仅保留最后一个）。driving: css-text-decor text-decoration-line-010/011/012/013。
    let mut line_toks: Vec<&str> = Vec::new();
    let mut dec_style = "solid".to_string();
    let mut color = "currentcolor".to_string();
    // CSS Text Decoration 4：`text-decoration` 简写含第 4 个 longhand `text-decoration-thickness`
    // （§2.3）。简写应把未显式给定的 longhand 重置为 initial（与 style:solid / color:currentcolor
    // 同谱），故默认 auto（initial）。R2592。driving: text-decoration-shorthands-001(auto)/002(100px)。
    let mut thickness = "auto".to_string();
    let mut seen_none_line = false;
    let mut seen_style = false;
    let mut seen_color = false;
    let mut seen_thickness = false;

    let is_line = |s: &str| matches!(s, "underline" | "overline" | "line-through" | "blink" | "none");

    let is_dec_style = |s: &str| matches!(s, "solid" | "double" | "dotted" | "dashed" | "wavy");

    // text-decoration-thickness 值域 = `auto | from-font | <length-percentage>`，与 line/style/color
    // 值域无交集，故未匹配前三类的 token 落到此分类（旧实现静默丢弃致 thickness 永远是 initial auto）。
    // thin/medium/thick 是 border-width 关键字非 thickness 合法值，排除避免误分类。
    let is_thickness = |s: &str| -> bool {
        if s.eq_ignore_ascii_case("auto") || s.eq_ignore_ascii_case("from-font") {
            return true;
        }
        if let Some(num) = s.strip_suffix('%') {
            return num.trim().parse::<f64>().map(|n| n.is_finite()).unwrap_or(false);
        }
        !(s.eq_ignore_ascii_case("thin") || s.eq_ignore_ascii_case("medium") || s.eq_ignore_ascii_case("thick"))
            && looks_like_length(s)
    };

    for part in &parts {
        if is_line(part) {
            if part.eq_ignore_ascii_case("none") {
                if seen_none_line || !line_toks.is_empty() {
                    return vec![];
                }
                seen_none_line = true;
            } else if seen_none_line || line_toks.iter().any(|line| line.eq_ignore_ascii_case(part)) {
                return vec![];
            }
            line_toks.push(part); // 累加多值（underline overline → "underline overline"）
        } else if is_dec_style(part) {
            if seen_style {
                return vec![];
            }
            seen_style = true;
            dec_style = part.to_string();
        } else if looks_like_color(part) {
            if seen_color {
                return vec![];
            }
            seen_color = true;
            color = part.to_string();
        } else if is_thickness(part) {
            if seen_thickness {
                return vec![];
            }
            seen_thickness = true;
            thickness = part.to_string();
        } else {
            return vec![];
        }
    }
    let line = if line_toks.is_empty() {
        "none".to_string()
    } else {
        line_toks.join(" ")
    };

    vec![
        mk("text-decoration-line", &line),
        mk("text-decoration-style", &dec_style),
        mk("text-decoration-color", &color),
        mk("text-decoration-thickness", &thickness),
    ]
}

/// 展开 text-emphasis 简写（CSS Text Decoration 3 §3.1）。
///
/// `text-emphasis: <text-emphasis-style> || <text-emphasis-color>`
/// color token 展开为 text-emphasis-color longhand，剩余 token 拼回作为 style 值
/// （支持 `circle`、`filled circle`、`"*"` 等形式）。R2523。
fn expand_text_emphasis(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    let value = value.trim();
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    // CSS-wide keywords：透传到 style longhand（R2354：大小写不敏感）
    if matches_css_wide_keyword(value) {
        return wide_keyword_to_longhands(
            value,
            &["text-emphasis-style", "text-emphasis-color"],
            important,
            specificity,
        );
    }

    let toks = zero_css_parser::values::split_paren_aware_tokens(value);
    let mut style_parts: Vec<String> = Vec::new();
    let mut color_part: Option<String> = None;
    for tok in &toks {
        if looks_like_color(tok) {
            if color_part.is_some() {
                return vec![];
            }
            // R2523：text-emphasis-color 现已存储，展开为独立 longhand（CSS Text Decor 3 §3）。
            color_part = Some(tok.clone());
            continue;
        }
        style_parts.push(tok.clone());
    }
    let style_part = style_parts.join(" ");
    if !style_part.is_empty() && zero_css_parser::values::parse_text_emphasis_style(&style_part).is_none() {
        return vec![];
    }

    let mut out: Vec<MatchingDecl> = Vec::new();
    if let Some(c) = color_part {
        out.push(mk("text-emphasis-color", &c));
    }
    if !style_part.is_empty() {
        out.push(mk("text-emphasis-style", &style_part));
    }
    out
}

// https://drafts.csswg.org/css-fonts-4/#font-variant-prop
fn expand_font_variant(value: &str, important: bool, specificity: (u32, u32, u32)) -> Vec<MatchingDecl> {
    let value = value.trim();
    let mk = |prop: &str, val: &str| -> MatchingDecl { (prop.to_string(), val.to_string(), important, specificity) };

    if matches_css_wide_keyword(value) {
        return vec![
            mk("font-variant-ligatures", value),
            mk("font-variant-caps", value),
            mk("font-variant-numeric", value),
            mk("font-variant-east-asian", value),
            mk("font-variant-position", value),
            mk("font-variant-alternates", value),
        ];
    }

    let lower = value.to_ascii_lowercase();
    if lower == "normal" {
        return vec![
            mk("font-variant-ligatures", "normal"),
            mk("font-variant-caps", "normal"),
            mk("font-variant-numeric", "normal"),
            mk("font-variant-east-asian", "normal"),
            mk("font-variant-position", "normal"),
            mk("font-variant-alternates", "normal"),
        ];
    }
    if lower == "none" {
        return vec![
            mk("font-variant-ligatures", "none"),
            mk("font-variant-caps", "normal"),
            mk("font-variant-numeric", "normal"),
            mk("font-variant-east-asian", "normal"),
            mk("font-variant-position", "normal"),
            mk("font-variant-alternates", "normal"),
        ];
    }

    let mut ligatures: Option<String> = None;
    let mut caps: Option<String> = None;
    let mut numeric: Option<String> = None;
    let mut east_asian: Option<String> = None;
    let mut position: Option<String> = None;
    let mut alternates: Option<String> = None;

    for token in zero_css_parser::values::split_paren_aware_tokens(&lower) {
        match token.as_str() {
            // font-variant-ligatures keywords
            "no-common-ligatures"
            | "common-ligatures"
            | "no-discretionary-ligatures"
            | "discretionary-ligatures"
            | "no-historical-ligatures"
            | "historical-ligatures"
            | "no-contextual"
            | "contextual" => {
                let value = ligatures.get_or_insert_with(String::new);
                if !value.is_empty() {
                    value.push(' ');
                }
                value.push_str(&token);
                if zero_css_parser::values::parse_font_variant_ligatures(value).is_none() {
                    return vec![];
                }
            }
            // font-variant-caps keywords
            "small-caps" | "all-small-caps" | "petite-caps" | "all-petite-caps" | "unicase" | "titling-caps" => {
                if caps.is_some() {
                    return vec![];
                }
                caps = Some(token.to_string());
            }
            // font-variant-numeric keywords
            "lining-nums" | "oldstyle-nums" | "proportional-nums" | "tabular-nums" | "ordinal" | "slashed-zero"
            | "diagonal-fractions" | "stacked-fractions" => {
                if numeric.is_some() {
                    return vec![];
                }
                numeric = Some(token.to_string());
            }
            // font-variant-east-asian keywords
            "jis78" | "jis83" | "jis90" | "jis04" | "simplified" | "traditional" | "full-width"
            | "proportional-width" | "ruby" => {
                if east_asian.is_some() {
                    return vec![];
                }
                east_asian = Some(token.to_string());
            }
            // font-variant-position keywords
            "sub" | "super" => {
                if position.is_some() {
                    return vec![];
                }
                position = Some(token.to_string());
            }
            "historical-forms" => {
                let value = alternates.get_or_insert_with(String::new);
                if !value.is_empty() {
                    value.push(' ');
                }
                value.push_str(&token);
                if zero_css_parser::values::parse_font_variant_alternates(value).is_none() {
                    return vec![];
                }
            }
            _ if zero_css_parser::values::parse_font_variant_alternates(&token).is_some() => {
                let value = alternates.get_or_insert_with(String::new);
                if !value.is_empty() {
                    value.push(' ');
                }
                value.push_str(&token);
                if zero_css_parser::values::parse_font_variant_alternates(value).is_none() {
                    return vec![];
                }
            }
            _ => return vec![],
        }
    }

    vec![
        mk("font-variant-ligatures", ligatures.as_deref().unwrap_or("normal")),
        mk("font-variant-caps", caps.as_deref().unwrap_or("normal")),
        mk("font-variant-numeric", numeric.as_deref().unwrap_or("normal")),
        mk("font-variant-east-asian", east_asian.as_deref().unwrap_or("normal")),
        mk("font-variant-position", position.as_deref().unwrap_or("normal")),
        mk("font-variant-alternates", alternates.as_deref().unwrap_or("normal")),
    ]
}

#[cfg(test)]
mod tests;
