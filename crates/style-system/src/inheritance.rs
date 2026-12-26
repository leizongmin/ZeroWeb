//! CSS 属性继承。
//!
//! 为元素计算继承样式：处理 inherit、initial、unset、revert 关键字，
//! 以及隐式继承（无显式值时从父元素继承）。

use std::collections::HashMap;

use zero_css_parser::values::{ColorValue, FontWeightValue, LengthValue};
use zero_dom::QuirksMode;

use crate::cascade::{CascadeOrder, is_css_wide_keyword};
use crate::computed::INITIAL_ROOT_LINE_HEIGHT_PX;
use crate::property::apply_advanced::logical_alias_physical_slot;
use crate::property::types::JustifyItemsValue;
use crate::property::types::LineHeightValue;
use crate::property::{
    ComputedStyle, PropertyRegistry, apply_initial_value, apply_property_value_with_quirks, inherit_property,
};

/// R4643：父元素 font-size 的 Px 解析基准（Em/Percentage font-size 归一化用）。
/// 父样式恒为归一化后形态（自根向下递归保证），非 Px 残留（如 Ex 系 metric 依赖单位）
/// 按初始值回落，与 resolve_effect_length 既有口径一致。
/// R5089：绝对字号表步进（css-fonts-3 §font-size absolute-size 映射；表值与
/// apply.rs parse_font_size_keyword 同源）。命中父值 → 相邻档（larger 上/smaller 下，
/// 端点钳制 chromium 同）；未命中 → None（调用方回退倍率）。
pub(crate) fn step_absolute_font_size(parent_px: f64, larger: bool) -> Option<f64> {
    const TABLE: [f64; 8] = [9.0, 10.0, 13.0, 16.0, 18.0, 24.0, 32.0, 48.0];
    let idx = TABLE.iter().position(|&v| (v - parent_px).abs() < 0.01)?;
    // 端点钳制（chromium 同）：顶档 larger 停 48px、底档 smaller 停 9px。
    Some(if larger {
        TABLE[(idx + 1).min(7)]
    } else {
        TABLE[idx.saturating_sub(1)]
    })
}

fn parent_font_size_px(parent_style: Option<&ComputedStyle>) -> f64 {
    parent_style
        .map(|p| match p.font_size {
            LengthValue::Px(v) => v,
            _ => crate::computed::ROOT_FONT_SIZE,
        })
        .unwrap_or(crate::computed::ROOT_FONT_SIZE)
}

/// 为元素计算继承样式。
///
/// # 参数
///
/// - `parent_style` — 父元素的计算样式（根元素为 None）
/// - `cascaded` — 级联后的属性值映射
/// - `quirks_mode` — 文档 quirks mode 状态
///
/// # 返回值
///
/// 返回包含继承和初始值的完整计算样式。
pub fn compute_inherited_style(
    parent_style: Option<&ComputedStyle>,
    cascaded: &HashMap<String, String>,
) -> ComputedStyle {
    compute_inherited_style_with_quirks(
        parent_style,
        cascaded,
        &HashMap::new(),
        QuirksMode::NoQuirks,
        false,
        false,
        None,
        None,
        &HashMap::new(),
    )
}

/// 为元素计算继承样式（支持 quirks mode）。
///
/// `prefers_dark` 为用户颜色偏好（`prefers-color-scheme` 媒体查询 = dark），
/// 参与 `color-scheme` 属性的 used-scheme 合成（见 `parse_color_scheme_dark`）。
/// `document_scheme_dark` 为文档级 meta color-scheme 扫描结果（根元素自身
/// color-scheme 为 normal 时的 used-scheme fallback——css-color-adjust-1 §used
/// color scheme：根的 parent scheme = 文档 scheme；非根路径不受影响，继承父链）。
/// 可继承且非 canonical 别名的已知属性表（进程级静态，免每元素重复遍历
/// `known_properties()` 并逐项做 string-match 分类）。
fn inherited_canonical_properties() -> &'static [&'static str] {
    static LIST: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        PropertyRegistry::known_properties()
            .iter()
            .copied()
            .filter(|property| {
                super::cascade::canonical_property_name(property) == *property
                    && PropertyRegistry::is_inherited(property)
            })
            .collect()
    })
    .as_slice()
}

/// 继承属性级联取值入口（quirks/prefers-dark/scheme-dark/sibling/revert 旁表
/// 全参数形态）：以 `parent_style` 为继承基线，对 `cascaded` 中命中继承表
/// （`canonical_property_name` 原名 + `PropertyRegistry::is_inherited`）的
/// 属性逐项求值，env 开关与树计数上下文随参数注入；revert 消费臂的
/// UA 回退段与槽位豁免数据源由调用方按 k319 语义提供。
#[allow(clippy::too_many_arguments)]
pub fn compute_inherited_style_with_quirks(
    parent_style: Option<&ComputedStyle>,
    cascaded: &HashMap<String, String>,
    cascade_orders: &HashMap<String, CascadeOrder>,
    quirks_mode: QuirksMode,
    prefers_dark: bool,
    document_scheme_dark: bool,
    // CSS Values 5 §tree-counting：源元素 `(兄弟序, 兄弟总数)`（1 基），
    // sibling-index()/sibling-count() 树求值随真实 apply 注入（None fail-closed）。
    sibling: Option<(u64, u64)>,
    // k319（R5993）：author origin 裸 `revert` 胜者的 UA 段回退旁表
    //（css-cascade-4 #default：author revert 回退到 UA origin 重新级联取值；
    // None = 无 author revert 胜者页，零成本门）。条目 = UA 段声明
    //（键名＋值文本＋order），Revert 消费臂按元素最终 writing-mode 映射
    // 物理槽过滤（UA h1 `margin-block-start` ↔ author 物理 `margin-top` 同槽）。
    ua_fallback_segment: Option<&[(String, String, CascadeOrder)]>,
    // k319（R5993）：revert 截止胜者旁表——键＝胜者经普通 `revert` 截止产生的
    // 属性，值＝触发 revert 的 author 声明 order。槽位竞争豁免判定数据源：
    // author 槽位胜者若为 revert（触发声明 order 高于同槽物理 author 声明），
    // 该槽位整个 author origin 撤除重级联（css-cascade-4 #default）——物理
    // author 声明不再淘汰逻辑键的 UA 截止产物。
    revert_won_original_orders: &HashMap<String, CascadeOrder>,
) -> ComputedStyle {
    let mut style = ComputedStyle::default();

    // 预解析 color-scheme：它影响本元素 light-dark() 颜色解析，须在颜色属性应用前确定
    //（CSS 规定 color-scheme 先于其他属性计算）。复用 keyword 解析保证 inherit/initial 等正确。
    // 主循环仍会按既有路径处理 color-scheme（idempotent）；未显式声明则继承父元素。
    if let Some(cs) = cascaded.get("color-scheme") {
        style.color_scheme_dark = match resolve_keyword(cs, "color-scheme", parent_style) {
            KeywordResolution::Concrete(v) => {
                // s169：decl 存 CSSOM 序列化规范形（keyword 小写、token 单空格）——
                // gCS computed 值断言面直接输出该串（cssom-1 §serializing-css-values；
                // used 面的 token 解析 eq_ignore_ascii_case，不受原形影响）。
                style.color_scheme_decl = Some(
                    v.split_whitespace()
                        .map(|tok| tok.to_ascii_lowercase())
                        .collect::<Vec<_>>()
                        .join(" "),
                );
                let (has_light, has_dark) = crate::property::apply::color_scheme_tokens(v);
                if !has_light && !has_dark {
                    // `normal`（及任何无 light/dark token 的声明）：used scheme 回落文档
                    // scheme——css-color-adjust-1 §color-scheme：normal 的 used = 文档
                    // color-scheme（非 parent——语料 normal-descendant-change 钉死：
                    // meta 改 light 后显式 normal 的后代须离开父元素 dark scheme）。
                    document_scheme_dark
                } else {
                    crate::property::apply::parse_color_scheme_dark(v, prefers_dark)
                }
            }
            KeywordResolution::Inherit | KeywordResolution::Unset | KeywordResolution::Revert => {
                let inherited = parent_style
                    .map(|p| p.color_scheme_dark)
                    .unwrap_or(document_scheme_dark);
                style.color_scheme_decl = parent_style.and_then(|p| p.color_scheme_decl.clone());
                inherited
            }
            KeywordResolution::Initial | KeywordResolution::RevertLayer => false,
        };
    } else if let Some(parent) = parent_style {
        style.color_scheme_dark = parent.color_scheme_dark;
        style.color_scheme_decl = parent.color_scheme_decl.clone();
    } else {
        // 根元素自身未声明 color-scheme：used-scheme fallback = 文档级 scheme
        //（meta color-scheme；computed color-scheme 本身保持 normal——meta 不改
        // 根元素 computed 属性，仅改系统色解析所用的 used scheme）。
        style.color_scheme_dark = document_scheme_dark;
    }

    // 先处理所有级联属性
    // g29：font-* 槽数学形（font-weight/font-size-adjust/font-stretch calc 形）
    // 的 font 相对单位按**父级**字体解析（css-properties-values-api
    // #dependency-cycles-via-relative-units tentative 口径，与 font-size 属性
    // 同基准防循环；font-property-unit-cycles parent em 30 vs 自身 10 分离
    // 驱动）——须在 font-size 单点预应用覆盖自身值之前捕获。无父上下文存
    // None，apply 期回落自身 font_size（CSSOM 写面/CSS.supports 哨兵口径）。
    style.parent_font_size = parent_style.map(|p| parent_font_size_px(Some(p)) as f32);
    // k252：rem 根真值环境位下发（css-values-4 §rem——rem = 根元素 font-size
    // computed value）。子孙复制父链位（字号 Px 化后复制即终值）；根元素臂
    // 在下方 font-size 预应用落值后写自身最终 Px（非 Px 形不写 = None 回落
    // 16px 约定，与 parent_font_size_px 非 Px 口径同式）。
    style.root_font_size = parent_style.and_then(|p| p.root_font_size);
    // k257：rlh 根真值环境位下发（css-values-4 #font-relative-lengths——rlh =
    // 根元素 used line-height）。子孙复制父链位（根臂在下方预应用段按
    // cascaded 胜者串落位）；根元素臂落自身 used line-height Px（形见
    // 下方落位表）。
    style.root_line_height = parent_style.and_then(|p| p.root_line_height);
    // k253：容器基环境位下发（css-contain-3 §container-lengths：cq 单位按
    // 最近 container-type ≠ normal 祖先的 content 尺寸求值）。子孙复制父链
    // 位（最近容器沿祖先链不变）；查询容器自身臂在主循环后按自身 cascaded
    // width 落位（下方尾臂——依赖 width/padding/border 槽解析终值）。
    style.container_inline_size = parent_style.and_then(|p| p.container_inline_size);
    // R4642（css-cascade computed values）：`font-size` 先行应用——所有 font 相对长度
    //（em）在 apply 期急切解析时读取 `style.font_size`（如 box-shadow/text-shadow/
    // border-image-outset 的 `resolve_effect_length`），而主循环按胜者 HashMap 迭代序
    // 应用属性，font-size 与 em 属性的相对顺序随进程随机（box-shadow-overlapping-003
    // 双相实证：同一 `box-shadow: 0em -1em` offset 在 -100/-16 间翻转）。规范要求 em 于
    // computed value 时按元素自身最终 font-size 解析、与声明应用顺序无关：
    // https://drafts.csswg.org/css-cascade-4/#computed
    //（`font` 简写已在级联前展开为 longhands，故 font-size 单点预应用即覆盖依赖根。）
    // R5193：**非级联** font-size 同样先行继承——主循环期 em 急切解析（R4642
    // resolve_effect_length、R5193 transform em 归一）须读最终计算字号；仅继承
    // 字号时旧路径迟至主循环后的默认继承 pass 才落值，其间 em 按默认 16px 解析。
    // 父样式自根向下恒为归一化 Px（parent_font_size_px 口径），复制即终值；
    // 主循环后默认 pass 重复继承为幂等字段复制，无副作用。
    if !cascaded.contains_key("font-size") {
        if let Some(parent) = parent_style {
            inherit_property(parent, &mut style, "font-size");
        }
    }
    if let Some(fs) = cascaded.get("font-size") {
        match resolve_keyword(fs, "font-size", parent_style) {
            KeywordResolution::Concrete(v) => {
                apply_property_value_with_quirks(
                    &mut style,
                    "font-size",
                    v,
                    quirks_mode == QuirksMode::Quirks,
                    prefers_dark,
                    sibling,
                );
            }
            KeywordResolution::Initial => {
                apply_initial_value(&mut style, "font-size");
            }
            // font-size 为继承属性：inherit/unset/revert/revert-layer 均回退父值或初始值
            //（与主循环同语义；revert-layer 简化实现 ≈ unset，见主循环注）。
            _ => {
                if let Some(parent) = parent_style {
                    inherit_property(parent, &mut style, "font-size");
                } else {
                    apply_initial_value(&mut style, "font-size");
                }
            }
        }
        // R4643（css-fonts-4 §font-size computed value）：font-size 计算值须为绝对长度——
        // em/percentage/相对关键字（larger/smaller 解析为 Em(1.2)/Em(0.8333)）按**父元素**
        // font-size 解析并归一化为 Px 存储。此前非 Px 值直存消费端（resolve_effect_length、
        // engine paint resolve_length(…,16.0)）一律按常量 16 解析，父元素 font-size ≠ 16px
        // 时全部 em/font 相对属性基准错误（003 同根：resolve_effect_length `_ => 16.0`
        // 回落臂）。归一化后下游恒见 Px。
        // 归一化范围限定 **Em/Percentage**（父值即可解析、无字体 metrics 依赖）；Ex/Rex/
        // Cap/Rcap/Ch 系单位依赖字体 metrics，保持既有后置 metrics-aware 解析层（root_font_
        // units 测试覆盖该层）；rem 根依赖面维持记档候选（跨 crate 签名变更另立项）。
        // https://drafts.csswg.org/css-fonts-4/#font-size-prop
        let normalized_px = match style.font_size {
            LengthValue::Em(v) => Some(v * parent_font_size_px(parent_style)),
            LengthValue::Percentage(v) => Some(v / 100.0 * parent_font_size_px(parent_style)),
            _ => None,
        };
        if let Some(px) = normalized_px
            && px.is_finite()
            && px > 0.0
        {
            style.font_size = LengthValue::Px(px);
        }
        // R5089（css-fonts-3 §font-size 相对关键字）：larger/smaller = 绝对字号表
        // **上一档/下一档**（父 computed 命中表值时，端点钳制）；未命中表 → 回退既有
        // 1.2/0.8333 倍率（R4643 判例 20px→24px 保持）。旧实现恒倍率 →
        // xx-small→larger 10.8px（应为 10px）、嵌套链逐级复合漂移
        //（driving: font-size-121 七级 larger/smaller 嵌套链）。
        // 判别 = cascaded 原始声明串（Em(1.2) 与字面 `1.2em` 在类型层不可分，
        // winner map 串值无歧义）；kill-switch ZW_FONT_RELATIVE_TABLE=0 恒倍率。
        // OPTIMIZATION: 进程级开关缓存 + eq_ignore_ascii_case 零分配——compute 热路径
        // 每元素一次 hash lookup 上限，无 env 轮询/字符串分配（bench compute_styles_200
        // 定界）。
        static FONT_REL_TABLE: std::sync::LazyLock<bool> =
            std::sync::LazyLock::new(|| std::env::var("ZW_FONT_RELATIVE_TABLE").as_deref() != Ok("0"));
        if *FONT_REL_TABLE && let Some(kw_raw) = cascaded.get("font-size") {
            let kw_trimmed = kw_raw.trim();
            let is_larger = kw_trimmed.eq_ignore_ascii_case("larger");
            let is_smaller = !is_larger && kw_trimmed.eq_ignore_ascii_case("smaller");
            if is_larger || is_smaller {
                let parent_px = parent_font_size_px(parent_style);
                let stepped = step_absolute_font_size(parent_px, is_larger).or(match style.font_size {
                    LengthValue::Em(v) => Some(v * parent_px),
                    _ => None,
                });
                if let Some(px) = stepped
                    && px.is_finite()
                    && px > 0.0
                {
                    style.font_size = LengthValue::Px(px);
                }
            }
        }
    }
    // k275：writing-mode/direction 先行应用——object-position 逻辑缘关键字
    // （x-start 等，css-values-5 §4.2）在 apply 期按元素 writing-mode/direction
    // 物化为物理缘（apply_advanced `logical_edge_to_physical`），而主循环按
    // 胜者 HashMap 迭代序应用属性（R4642 同族：相对顺序随进程随机——
    // position-computed.tentative 18F 双相翻转实证）。规范上 flow-relative
    // 映射按元素最终写向，与声明应用顺序无关。两属性均为继承属性：
    // 非级联时先行继承（R5193 同形，主循环后默认 pass 重复为幂等复制）；
    // 主循环重 apply 同值幂等（物化是 (wm,dir) 的纯函数）。
    // <https://drafts.csswg.org/css-values-5/#position>
    for pre in ["writing-mode", "direction"] {
        if let Some(v) = cascaded.get(pre) {
            match resolve_keyword(v, pre, parent_style) {
                KeywordResolution::Concrete(v) => {
                    apply_property_value_with_quirks(
                        &mut style,
                        pre,
                        v,
                        quirks_mode == QuirksMode::Quirks,
                        prefers_dark,
                        sibling,
                    );
                }
                KeywordResolution::Initial => {
                    apply_initial_value(&mut style, pre);
                }
                // 继承属性：inherit/unset/revert/revert-layer 回退父值或初始值
                //（与主循环同语义）。
                _ => {
                    if let Some(parent) = parent_style {
                        inherit_property(parent, &mut style, pre);
                    } else {
                        apply_initial_value(&mut style, pre);
                    }
                }
            }
        } else if let Some(parent) = parent_style {
            inherit_property(parent, &mut style, pre);
        }
    }
    // k252：根元素 rem 基写自身最终 Px（含未声明 font-size 的 initial 16 形；
    // Em/Percentage 已 R4643 归一化落 Px；非 Px 形＝字体 metrics 单位保持 None
    // 回落 16px 约定，与 parent_font_size_px 非 Px 口径同式）。
    if parent_style.is_none()
        && let LengthValue::Px(px) = style.font_size
    {
        style.root_font_size = Some(px as f32);
    }
    // k257：根元素行高真值环境位（css-values-4 #font-relative-lengths——rlh =
    // 根元素 used line-height）。line-height 主循环才应用，而根自身长度字段
    // rlh（`padding-left: 2rlh` 等）同循环即消费位——按 k252 同序论证在预应用
    // 段按 cascaded 胜者串预落位。落位表：Px 直存；Number = fs×n（layout
    // Number 路径精确式同源）；Normal = floor(fs×1.164)（layout
    // constant_normal_line_height 于 ZW_INT_FONT_METRICS 默认开同式，initial
    // strut 18.0 / 142px 165 双点探针锚定）；Lh/Rlh（根自身 line-height/
    // font-size 属性）＝ initial 度量例外基乘倍数
    //（INITIAL_ROOT_LINE_HEIGHT_PX）；其余字形（Rem/Ex 系 metrics 依赖）不写
    // = None 回落 initial 常数，FIXME: 精确 used 值记档候选。
    // <https://drafts.csswg.org/css-values-4/#font-relative-lengths>
    if parent_style.is_none() {
        let own_fs = parent_font_size_px(Some(&style));
        style.root_line_height = match cascaded
            .get("line-height")
            .and_then(|raw| crate::property::parse::parse_line_height_with_font(raw, Some(own_fs)))
        {
            Some(LineHeightValue::Length(LengthValue::Px(v))) => Some(v as f32),
            Some(LineHeightValue::Number(n)) => Some((own_fs * n) as f32),
            Some(LineHeightValue::Normal) => Some((own_fs * 1.164).floor() as f32),
            Some(LineHeightValue::Length(LengthValue::Lh(v) | LengthValue::Rlh(v))) => {
                Some((INITIAL_ROOT_LINE_HEIGHT_PX * v) as f32)
            }
            // 无声明（initial Normal 16px 形）与非法声明同落 initial 基。
            // FIXME: Rem/Ex 系 metrics 依赖字形——精确 used 值记档候选，
            // 暂落 INITIAL_ROOT_LINE_HEIGHT_PX 约定（与 root_font_size 非 Px 口径同式）。
            Some(LineHeightValue::Length(_)) | None => Some(INITIAL_ROOT_LINE_HEIGHT_PX as f32),
        };
    }
    // R4448：逻辑属性（margin/padding/inset/border 的 -inline-/-block- 系列）延迟到
    // 主循环 + 继承完成后应用——其物理映射依赖元素**最终** writing-mode/sideways 标记，
    // apply 期即时解析受胜者 map 迭代序影响（writing-mode 声明与逻辑声明应用顺序不定，
    // UA ul padding-inline-start 40px 在 slr 元素上错轴实证）。css-cascade：逻辑与物理
    // 属性在 computed-value 时统一解析。
    // k318（R5992）：条目携带完整 KeywordResolution——逻辑别名的关键字声明
    // （inherit/initial/unset/revert/revert-layer）与 Concrete 同构入队，消解面
    // 统一按 CascadeOrder 别名竞争裁决（见循环后延迟段注释）。
    let mut deferred_logical: Vec<(&str, KeywordResolution)> = Vec::new();
    // k380：subgrid 侧槽伪键延迟——应用顺序必须在 typed 胜者与继承填充之后
    // （胜者 map 迭代序不定，主循环内先应用会被 normal 胜者的清槽臂抹掉，
    // R4448/k318 同族顺序硬币）。
    let mut deferred_subgrid_slots: Vec<(&str, &str)> = Vec::new();
    for (property, value) in cascaded {
        // R4643：font-size 已由预应用 pass 全权处理（应用 + 归一化 Px），主循环跳过——
        // 主循环重应用 raw 值会把归一化结果覆盖回 Em/百分比（1.5em 覆写回 Em 实证）。
        if property == "font-size" {
            continue;
        }
        if matches!(
            property.as_str(),
            "@subgrid-grid-template-columns" | "@subgrid-grid-template-rows"
        ) {
            deferred_subgrid_slots.push((property, value));
            continue;
        }
        let resolved = resolve_keyword(value, property, parent_style);
        match resolved {
            // k318（R5992）：逻辑别名的关键字声明与 Concrete 同构延迟——此前五臂
            // 即时 apply_initial_value/inherit_property，经逻辑→物理槽映射**立即**
            // 覆写同槽物理 Concrete 胜者，胜负随胜者 HashMap 实例迭代序＝per-render
            // 硬币（k317 rl003 同族：R5991 只修 cascade 侧 winner.is_none() 保留
            // 关键字形，本臂覆盖显式 winner=Some 关键字声明形，如
            // `{ width: 100px; inline-size: unset }`）。消解在主循环后（writing-mode
            // 已定态，同 R4448 论证）按 CascadeOrder 竞争裁决。
            // https://drafts.csswg.org/css-cascade-4/#logical-declaration-only
            KeywordResolution::Inherit
            | KeywordResolution::Initial
            | KeywordResolution::Unset
            | KeywordResolution::Revert
            | KeywordResolution::RevertLayer
                if is_logical_property_name(property) =>
            {
                deferred_logical.push((property, resolved));
                continue;
            }
            KeywordResolution::Concrete(v) => {
                if is_logical_property_name(property) {
                    deferred_logical.push((property, resolved));
                    continue;
                }
                apply_property_value_with_quirks(
                    &mut style,
                    property,
                    v,
                    quirks_mode == QuirksMode::Quirks,
                    prefers_dark,
                    sibling,
                );
            }
            // 非逻辑属性的关键字臂维持即时应用（语义收拢到
            // [`apply_keyword_resolution`]，与延迟消解臂共用同一实现）。
            // k319（R5993）：物理键裸 `revert` 且 UA 回退段在场时同样延迟——回退
            // 候选的槽位映射依赖元素最终 writing-mode（主循环期 wm 可能未定态，
            // R4448 同论证），即时落槽会随胜者 map 迭代序翻面。
            other => {
                if matches!(other, KeywordResolution::Revert) && ua_fallback_segment.is_some() {
                    deferred_logical.push((property, other));
                    continue;
                }
                apply_keyword_resolution(
                    &mut style,
                    property,
                    other,
                    parent_style,
                    ua_fallback_segment,
                    quirks_mode,
                    prefers_dark,
                    sibling,
                );
            }
        }
    }

    // 刀 k38371：text/white-space 家族同块多键定序重应用（css-text-4
    // §text-wrap-property + §white-space-property）。text-wrap-mode 槽被
    // text-wrap 与 white-space 双简写跨家族共享（collapse/trim/style 槽同族
    // 长手同理），级联胜者 map（HashMap）迭代序不定 → 同块
    // `{text-wrap:...; white-space:...}` 应用顺序随进程翻硬币
    //（white-space-shorthand-text-wrap 页「white-space 覆写先前
    // text-wrap-mode」案：tw 后应用灭 ws 的 mode 复位分量，gCS 随机
    // "nowrap balance"/"balance" 翻面 12 跑实测两臂皆有）。≥2 家族键同块时
    // 主循环后按 CascadeOrder 升序**重**应用家族键胜者（家族臂皆幂等槽位
    // 写＋写点 image 重派生，重应用净效＝单次有序应用）：后声明胜共享槽
    // ＝css-cascade 源序语义；关键字形（inherit/revert 等）经同一
    // resolve_keyword 通道语义不变，revert+UA 段角形仍延后进
    // deferred_logical（writing-mode 定态论证同主循环）。单键同块/无家族键
    // 页本块零触发零漂移。
    // https://drafts.csswg.org/css-cascade-4/#cascade-order
    const TW_WS_FAMILY_KEYS: [&str; 6] = [
        "text-wrap",
        "white-space",
        "text-wrap-mode",
        "white-space-collapse",
        "white-space-trim",
        "text-wrap-style",
    ];
    let tw_ws_family_conflict = TW_WS_FAMILY_KEYS.iter().filter(|k| cascaded.contains_key(**k)).count() >= 2;
    if tw_ws_family_conflict {
        let mut family_keys: Vec<&String> = cascaded
            .keys()
            .filter(|k| TW_WS_FAMILY_KEYS.contains(&k.as_str()))
            .collect();
        family_keys.sort_by_key(|k| cascade_orders.get(*k).cloned());
        for property in family_keys {
            let value = &cascaded[property];
            let resolved = resolve_keyword(value, property, parent_style);
            match resolved {
                KeywordResolution::Concrete(v) => {
                    apply_property_value_with_quirks(
                        &mut style,
                        property,
                        v,
                        quirks_mode == QuirksMode::Quirks,
                        prefers_dark,
                        sibling,
                    );
                }
                other if matches!(other, KeywordResolution::Revert) && ua_fallback_segment.is_some() => {
                    deferred_logical.push((property.as_str(), other));
                }
                other => {
                    apply_keyword_resolution(
                        &mut style,
                        property,
                        other,
                        parent_style,
                        ua_fallback_segment,
                        quirks_mode,
                        prefers_dark,
                        sibling,
                    );
                }
            }
        }
    }

    // 对没有级联值的继承属性，从父元素继承
    if let Some(parent) = parent_style {
        for property in inherited_canonical_properties() {
            if !cascaded.contains_key(*property) {
                // 刀 k38365：white-space 家族继承哨（css-text-4 §white-space-
                // property）。简写经 CSSOM face 展开落三长手（级联表只含长手名、
                // 简写名永不入表）或简写/长手单边声明：简写与长手互为对方填充
                // 的阻断者——否则 apply 臂刚落的槽位被父默认整槽回写（探针实证
                // gCS 回落 initial：white-space:pre 后 gCS=normal）。trim 非继承
                // 不入本臂；无家族声明的元素哨不触发、零漂移。
                // https://drafts.csswg.org/css-text-4/#propdef-white-space
                const WS_LONGHANDS: [&str; 3] = ["white-space-collapse", "text-wrap-mode", "white-space-trim"];
                if *property == "white-space" && WS_LONGHANDS.iter().any(|m| cascaded.contains_key(*m)) {
                    continue;
                }
                // 刀 k38371：mode 共享槽归属哨（白空间填充侧，上哨的简写补全）。
                // text-wrap 简写无 cascade 展开面（white-space 经 face 展开落三
                // 长手、简写名永不入表；text-wrap 名 verbatim 入表），上哨对其
                // 不可见——子 `text-wrap: initial` 复位 mode 后白空间整槽填充
                // 把父 nowrap 回填覆盖（inheritance.html「Property text-wrap
                // inherits」P2F）。改走保 mode 部分拷：collapse 仍继承、
                // mode/style 保本元素声明值。
                // https://drafts.csswg.org/css-text-4/#text-wrap-property
                if *property == "white-space" && cascaded.contains_key("text-wrap") {
                    super::property::inherit::inherit_white_space_keep_mode(parent, &mut style);
                    continue;
                }
                if matches!(*property, "white-space-collapse" | "text-wrap-mode")
                    && cascaded.contains_key("white-space")
                {
                    continue;
                }
                // 刀 k38370：text-spacing 家族继承哨（css-text-4 §9.4）。简写无
                // 独立槽（状态由 text-spacing-trim＋text-autospace 双长手槽完整
                // 表达），简写声明在级联表时 apply 臂已落双槽——双长手按「未
                // 声明」从父槽回填会覆盖简写分量（k38365 同机理：`no-autospace
                // space-all` 回填 normal 后 fold 回落 "space-all"，computed 页
                // "none" 全灭）。text-spacing 非继承不入填充臂，故仅单边哨。
                // 无家族声明的元素哨不触发、零漂移。
                // https://drafts.csswg.org/css-text-4/#text-spacing-property
                if matches!(*property, "text-autospace" | "text-spacing-trim") && cascaded.contains_key("text-spacing")
                {
                    continue;
                }
                // 刀 k38371：text-wrap 家族继承哨（css-text-4 §text-wrap-property）。
                // 简写声明在级联表时 apply 臂已落 mode/style 双长手槽（缺省分量落
                // 初值——简写 reset 语义）；mode 为 white-space 家族共享槽（k38365
                // 哨前置），style 为 text-wrap 家族独占槽。长手按「未声明」从父槽
                // 回填会覆盖简写分量（white-space-shorthand-text-wrap 页「父
                // text-wrap-mode 被子 white-space 覆写、style 继承保持」案驱动——
                // style 无哨时父 nowrap 泄漏进子序列化）。无家族声明的元素哨不
                // 触发、零漂移。
                // https://drafts.csswg.org/css-text-4/#text-wrap-property
                if *property == "text-wrap"
                    && (cascaded.contains_key("text-wrap-mode") || cascaded.contains_key("text-wrap-style"))
                {
                    continue;
                }
                if matches!(*property, "text-wrap-mode" | "text-wrap-style") && cascaded.contains_key("text-wrap") {
                    continue;
                }
                // 刀 k38371：对称侧——white-space verbatim 入表路径（face 展开不
                // 可达，直接声明构造）时 text-wrap 整槽填充会把父 mode 回填覆盖
                // 子 white-space 声明的 mode 分量；改走保 mode 部分拷：style 仍
                // 继承。
                if *property == "text-wrap" && cascaded.contains_key("white-space") {
                    super::property::inherit::inherit_text_wrap_keep_mode(parent, &mut style);
                    continue;
                }
                inherit_property(parent, &mut style, property);
            }
        }
    }

    // interpolate-size 隐式继承（css-values-5 §interpolate-size：Inherited: yes，
    // k182 刀）。该属性不在 known_properties 注册面（G1a 刀边界——apply/gCS/
    // validate 通道直连 ComputedStyle 槽），上方填充循环不可达：非级联时在此
    // 拷父链值。级联胜者（含 explicit initial）由主循环 apply 臂全权处理，
    // 不进本块；显式 inherit/unset 关键字经 inherit_property 臂拷父。
    // driving: calc-size animation 页 `:root{interpolate-size:allow-keywords}`
    // 后代 .target——折叠门 kw×intrinsic-calc-size 族全 Fail 根因。
    // https://drafts.csswg.org/css-values-5/#interpolate-size
    if !cascaded.contains_key("interpolate-size")
        && let Some(parent) = parent_style
    {
        style.interpolate_size = parent.interpolate_size;
    }

    // R4448：延迟逻辑属性应用（见主循环处注释）——writing-mode/sideways 标记此时已定态
    //（显式声明主循环已应用、未声明则继承完成），物理映射不再依赖胜者 map 迭代序。
    // R4449：overlapping aliases 消解（css-cascade）——逻辑属性按**最终** writing-mode
    // 映射物理槽位，与该槽位的物理别名胜者按 CascadeOrder 择一：物理别名胜出时逻辑声明
    // 被级联淘汰（如 author `padding-bottom: 0` 压 UA `padding-inline-start: 40px`）；
    // 无物理别名共存（或逻辑更晚）时逻辑正常应用。R4448 A/B 实证缺此消解时 UA logical
    // 反向覆盖 author 物理声明（marker-*/counter-styles −9 翻红 + slr-060 ul h=220）。
    // R5128：sizing 族（inline-size/block-size 及 min/max 变体）物理槽位按**帧朝向**定——
    // taffy 帧是否轴交换由父 wm 判（layout tree.rs is_vertical 同判）：交换帧（父 vertical）
    // 按自身 wm 定轴（css-writing-modes-3 §7.1）；正交根（自身 vertical + 父 htb，帧不交换）
    // 周边机制按 htb 槽约定（div-*-orthogonal-* 族 A/B 实证）。消解与应用同槽（物理名直应）。
    let frame_vertical = parent_style.is_some_and(|p| p.writing_mode.is_vertical_block_flow());
    // k318（R5992）：延迟条目按 CascadeOrder 稳定排序——同槽多条逻辑声明（含
    // 关键字形）的相对顺序不再依赖胜者 map 实例迭代序（后声明胜＝css-cascade-4
    // §overlapping-aliases）；与物理槽位的竞争判定逐条独立，排序不影响该判定。
    deferred_logical.sort_by_key(|(property, _)| cascade_orders.get(*property).cloned());
    for (property, resolution) in deferred_logical {
        let mut frame_vertical_sizing = frame_vertical;
        if frame_vertical
            && !crate::cascade::logical_size_deferred_enabled()
            && matches!(
                property,
                "inline-size"
                    | "block-size"
                    | "min-inline-size"
                    | "min-block-size"
                    | "max-inline-size"
                    | "max-block-size"
            )
        {
            // 默认（全局逻辑尺寸延迟关闭）下正交根/auto 尺寸父的交换帧须保持 htb
            // 槽约定（css-sizing div-*-orthogonal-* 回归）；仅父级物理宽高均为定值
            // Px 的竖排容器启用按元素自身 writing-mode 交换映射（scroll x/y 用例）。
            let parent_definite_px = parent_style.is_some_and(|p| {
                matches!((&p.width, &p.height), (LengthValue::Px(w), LengthValue::Px(h)) if w.is_finite() && h.is_finite() && *w > 0.0 && *h > 0.0)
            });
            if !parent_definite_px {
                frame_vertical_sizing = false;
            }
        }
        let physical_slot = logical_alias_physical_slot(property, &style, frame_vertical_sizing);
        if let Some(physical_slot) = physical_slot.as_ref()
            && let Some(phys_order) = cascade_orders.get(physical_slot)
            && let Some(logical_order) = cascade_orders.get(property)
            && phys_order > logical_order
        {
            // k319（R5993）：槽位级 revert 撤除豁免——逻辑键胜者经普通 `revert`
            // 截止产生（R5189 slow path 截止产物，UA 值）且触发 revert 的 author
            // 声明 order 高于同槽物理 author 胜者时，author origin 的槽位竞争
            // 已由 revert 胜出（css-cascade-4 #default 槽位级语义：撤整个 author
            // origin 重级联）——物理 author 声明不再淘汰逻辑键，UA 截止产物落槽
            // （revert-val-005 logical：margin:0px＋margin-block-start:revert →
            // margin-top 21.44px 而非 0px）。
            // https://drafts.csswg.org/css-cascade-4/#default
            let slot_revert_won = revert_won_original_orders
                .get(property)
                .is_some_and(|revert_order| revert_order > phys_order);
            if !slot_revert_won {
                continue;
            }
        }
        // sizing 族把胜出值直落物理槽（该轴唯一生效字段）；side 族 Concrete 值仍按
        // 逻辑名走 apply 臂（apply_logical_margin wm 映射）；k319（R5993）：side 族
        // **关键字臂**落物理槽——apply_initial_value/inherit_property 无逻辑名臂，
        // 逻辑名直落为 no-op（margin-inline-start: unset 槽位残留前值）。
        let apply_name: &str = match physical_slot.as_deref() {
            Some(slot)
                if matches!(
                    property,
                    "inline-size"
                        | "block-size"
                        | "min-inline-size"
                        | "min-block-size"
                        | "max-inline-size"
                        | "max-block-size"
                ) =>
            {
                slot
            }
            // k319：side 族关键字（非 Concrete）落物理槽——关键字语义（initial/
            // inherit/unset 及 k319 revert 回退值）以物理槽名应用，与 Concrete 臂的
            // 逻辑名通道互不影响。
            Some(slot) if !matches!(resolution, KeywordResolution::Concrete(_)) => slot,
            _ => property,
        };
        match resolution {
            KeywordResolution::Concrete(v) => {
                apply_property_value_with_quirks(
                    &mut style,
                    apply_name,
                    v,
                    quirks_mode == QuirksMode::Quirks,
                    prefers_dark,
                    sibling,
                );
            }
            // 关键字形胜出：按关键字语义落槽（inherit/initial/unset/revert/revert-layer
            // 同一套判定，见 [`apply_keyword_resolution`]）。
            other => {
                apply_keyword_resolution(
                    &mut style,
                    apply_name,
                    other,
                    parent_style,
                    ua_fallback_segment,
                    quirks_mode,
                    prefers_dark,
                    sibling,
                );
            }
        }
    }

    // k380：subgrid 侧槽伪键应用（最后写手——typed 胜者/继承填充/逻辑延迟之后；
    // 伪键 apply 臂只写 raw-only 侧槽、typed 槽不触碰）。
    for (key, value) in deferred_subgrid_slots {
        apply_property_value_with_quirks(
            &mut style,
            key,
            value,
            quirks_mode == QuirksMode::Quirks,
            prefers_dark,
            sibling,
        );
    }

    // R3771：`-webkit-line-clamp` legacy 溯源（css-overflow-3：legacy 别名仅在
    // display:-webkit-box 上下文生效，且 clamp 限容器自身 IFC——跨块 clamp pass 须跳过，
    // postprocess 读 `line_clamp_legacy_webkit` 门控）。cascade 的分组合并已保证
    // prefixed 声明在 `line-clamp` 槽位胜出时才置合成键；主循环对该未知键 apply no-op。
    if cascaded.contains_key("-webkit-line-clamp-origin") {
        style.line_clamp_legacy_webkit = true;
    }

    // R5401：`-webkit-box-flex-origin` 溯源键（cascade 置，见 R3798 水平映射 + 胜者
    // 溯源）→ `legacy_webkit_box_flex`。layout 侧据此抑制子项 align_self——legacy box
    // 的 item 对齐只由 `-webkit-box-align` 映射的 align-items 控制。
    if cascaded.contains_key("-webkit-box-flex-origin") {
        style.legacy_webkit_box_flex = true;
    }

    // https://drafts.csswg.org/css-fonts-4/#font-weight-prop
    // `bolder`/`lighter` 的 computed value 依赖父元素，须在继承完成后解析为绝对字重，
    // 使 layout、paint 与 getComputedStyle 消费同一结果。
    style.font_weight = resolve_relative_font_weight(&style.font_weight, parent_style);

    // CSS Text 3 §6.1：`match-parent` 在 compute 阶段按父元素定型——继承父元素 text-align，
    // 但父值为 start/end 时按**父 direction** 解析为 left/right（区别于普通 inherit：inherit
    // 保留 start/end 由子元素自身 direction 在 layout 解析）。根元素无父 → initial (start)。
    // 此处 parent 的 text-align 已是其 computed 值（不会再是 MatchParent）。
    if style.text_align == crate::property::TextAlignValue::MatchParent {
        style.text_align = match parent_style {
            Some(parent) => resolve_match_parent(&parent.text_align, &parent.direction),
            None => crate::property::TextAlignValue::Start,
        };
    }

    // CSS Color 3 §currentColor / css-color-5 §light-dark：`color` 属性值内的
    // currentColor（含 light-dark() 选中分支的 currentColor）computed 值 = inherit，
    // 即父元素计算色。继承完成后解析（相对字重 resolve_relative_font_weight 同型
    // 后置位；shim plain 臂 __zwComputedColor propCtx 'color' 已有同语义——宿主
    // cascade 面此前缺失直落黑）。根元素无父保持 CurrentColor（gCS resolve 回落黑，
    // 旧行为）。parent.color 已递归归一（父元素 compute 同一本函数）。
    // driving: light-dark-currentcolor-in-color（期望 parent green，此前 got 黑）。
    if style.color == ColorValue::CurrentColor
        && let Some(parent) = parent_style
    {
        style.color = parent.color.clone();
    }

    // css-color-4 §currentcolor：`color` 属性值**内嵌**的 currentColor（color-mix 分量/
    // 相对色 origin/contrast-color 实参）computed 值同为继承色。上一臂只覆盖整值
    // currentcolor；嵌套形此前在 gCS 经 element_color 自引用解析（元素自身 mix 值递归
    // 当 currentcolor，父色变更后读到陈旧自身值——color-mix-variadic-invalidation
    // three-colors 行 1/3 灰→4/9 灰）。其余属性（background-color 等）的嵌套
    // currentColor 保留未解析（used 值期按元素解析，inherit 透传语义不动）。
    // 根元素无父保持未解析（gCS 回落黑 = color 初值同语义）。
    // driving: color-mix-currentcolor-parent-change / color-mix-variadic-invalidation。
    if let Some(parent) = parent_style
        && style.color != ColorValue::CurrentColor
        && color_value_contains_currentcolor(&style.color)
    {
        style.color = substitute_currentcolor_in_color_property(style.color.clone(), &parent.color);
    }

    // css-align-3 §5.2.2：bare `legacy` 的 computed value 依赖**父元素**的 legacy
    // 位置分量——父 computed justify-items 为 legacy left/center/right 时取同值，
    // 否则 = normal（`justify-items legacy depends on inherited value` 语料：
    // target `legacy` + 容器 legacy center → `legacy center`；容器 flex-end →
    // `normal`）。链式解析由父元素已递归归一保证（父元素 compute 同一本函数）；
    // 无父（根）或父非 legacy 位置 → normal。legacy left/center/right 显式形
    // 无继承依赖（apply 臂直存）。place-items 简写 justify 分量 bare legacy
    // 同过此槽（place-items-computed `flex-end legacy` → `flow-end legacy center`）。
    // driving: css-align justify-items-computed / place-items-computed legacy 臂。
    // https://drafts.csswg.org/css-align-3/#propdef-justify-items
    if style.justify_items == JustifyItemsValue::Legacy {
        style.justify_items = match parent_style.map(|p| &p.justify_items) {
            Some(
                inherited @ (JustifyItemsValue::LegacyLeft
                | JustifyItemsValue::LegacyCenter
                | JustifyItemsValue::LegacyRight),
            ) => inherited.clone(),
            _ => JustifyItemsValue::Normal,
        };
    }

    // k253：查询容器 inline-size 环境位收口（css-contain-3 §container-lengths）。
    // 查询容器（container-type ≠ normal）以自身 content-box inline size 为子树
    // cq 求值基，覆写预应用段复制的父链位；非容器保持父链位。content inline
    // size 按 box-sizing 差减（content-box：width 即 content；border-box：
    // width 含 padding/border 须差减——css-sizing-3 §box-sizing）。任一槽非
    // Px（%/auto/stretch 等，R4086 同口径）或差值为负/非有限 → None = 链上
    // 容器尺寸不可静态判定，cq 叶维持 fail-closed 拒式（零漂移）。块轴
    //（cqh/cqb）与 vertical writing-mode 轴交换同域挂账，本位仅 inline 轴。
    // https://drafts.csswg.org/css-contain-3/#container-lengths
    if style.container_type != crate::property::ContainerType::Normal {
        let (pad_l, pad_r, bord_l, bord_r) = match style.box_sizing {
            crate::property::types::BoxSizingValue::BorderBox => (
                style.padding_left.clone(),
                style.padding_right.clone(),
                style.border_left_width.clone(),
                style.border_right_width.clone(),
            ),
            // content-box：width 即 content 宽，无差减项。
            crate::property::types::BoxSizingValue::ContentBox => (
                LengthValue::Px(0.0),
                LengthValue::Px(0.0),
                LengthValue::Px(0.0),
                LengthValue::Px(0.0),
            ),
        };
        if let (
            LengthValue::Px(w),
            LengthValue::Px(pl),
            LengthValue::Px(pr),
            LengthValue::Px(bl),
            LengthValue::Px(br),
        ) = (&style.width, &pad_l, &pad_r, &bord_l, &bord_r)
        {
            let size = w - pl - pr - bl - br;
            if size.is_finite() && size >= 0.0 {
                style.container_inline_size = Some(size as f32);
            }
        }
    }

    style
}

/// R4448：逻辑属性名判定（margin/padding/inset/border 的 -inline-/-block- 系列）。
/// 这些属性的物理映射依赖元素最终 writing-mode/sideways 标记，须延迟到继承完成后应用。
// face marker（刀 CS-1c 电池判别；代码字面 ASCII 落 binary——注释不进 strings）
#[used]
static CS1C_FACE_MARKER: &str = "CS-1c corner-logical-alias-cascade-order";

// R5991（k317）：cascade slow path 关键字保留臂复用本判定（逻辑别名名的
// revert-* 保留关键字不入级联结果——见 cascade.rs R5991 注释）。
pub(crate) fn is_logical_property_name(property: &str) -> bool {
    matches!(
        property,
        "margin-block-start"
            | "margin-block-end"
            | "margin-inline-start"
            | "margin-inline-end"
            | "padding-block-start"
            | "padding-block-end"
            | "padding-inline-start"
            | "padding-inline-end"
            | "inset-block-start"
            | "inset-block-end"
            | "inset-inline-start"
            | "inset-inline-end"
            | "border-block-start-width"
            | "border-block-end-width"
            | "border-inline-start-width"
            | "border-inline-end-width"
            | "border-block-start-style"
            | "border-block-end-style"
            | "border-inline-start-style"
            | "border-inline-end-style"
            | "border-block-start-color"
            | "border-block-end-color"
            | "border-inline-start-color"
            | "border-inline-end-color"
            // R5128：sizing 族延迟（物理映射依赖元素最终 writing-mode，同上）——
            // 级联 canonical 化移除后（ZW_LOGICAL_SIZE）这些名字以本名到达此处。
            | "inline-size"
            | "block-size"
            | "min-inline-size"
            | "min-block-size"
            | "max-inline-size"
            | "max-block-size"
            // 刀 CS-1c：corner 逻辑 shape longhand 4（css-borders-4 §corner-shaping）
            // ——与同槽物理名（corner-top-left-shape 等）竞争此前由胜者 map 迭代序
            // 裁决（确定性 hasher 下每键集固定但任意：实证槽 0 物理恒胜/槽 1-3 逻辑
            // 恒胜，与声明序无关），违反 css-cascade-4 §overlapping-aliases 后声明
            // 胜。延迟臂按 CascadeOrder 消解（物理映射见
            // [`logical_alias_physical_slot`] corner 分支，horizontal-tb ltr 同
            // [`CORNER_LOGICAL_SHAPE_LONGHANDS`] 读面约定）。driving:
            // corner-shape-computed :46/:48/:49。
            | "corner-start-start-shape"
            | "corner-start-end-shape"
            | "corner-end-end-shape"
            | "corner-end-start-shape"
    )
}

/// 物理别名属性判定（k381）——[`is_logical_property_name`] 各族的物理孪生名
/// （css-logical-1 §overlapping-aliases 同槽竞争对侧）。k381 cascade 保留键
/// 弃置门消费：revert 族保留键在物理别名名下入 result 后，R4449 槽位仲裁按
/// CascadeOrder 消解——author order 恒 > UA order，物理别名保留键确定性压掉
/// UA 逻辑名胜者（blockquote `margin: revert-layer` → margin 0px，探针 C2/B3
/// 实证），弃置后由同 map 内逻辑名 UA 胜者喂槽（css-cascade-5 #revert-layer
/// 「as if the property was not declared」语义）。
/// <https://drafts.csswg.org/css-logical-1/#logical-propset-physical-equivalents>
pub(crate) fn is_physical_alias_property_name(property: &str) -> bool {
    matches!(
        property,
        "margin-top"
            | "margin-right"
            | "margin-bottom"
            | "margin-left"
            | "padding-top"
            | "padding-right"
            | "padding-bottom"
            | "padding-left"
            | "top"
            | "right"
            | "bottom"
            | "left"
            | "border-top-width"
            | "border-right-width"
            | "border-bottom-width"
            | "border-left-width"
            | "border-top-style"
            | "border-right-style"
            | "border-bottom-style"
            | "border-left-style"
            | "border-top-color"
            | "border-right-color"
            | "border-bottom-color"
            | "border-left-color"
            | "width"
            | "height"
            | "min-width"
            | "min-height"
            | "max-width"
            | "max-height"
            | "corner-top-left-shape"
            | "corner-top-right-shape"
            | "corner-bottom-left-shape"
            | "corner-bottom-right-shape"
    )
}

// css-fonts-4 §5.2 #relative-weights 相对权重表（bolder：<350→400、350-549→
// 700、550-899→900、≥900 保持原值；lighter：<100 保持、100-549→100、
// 550-749→400、≥750→700）——边界 350/550/900 与 100/550/750 实证钉面
//（font-weight-lighter-bolder 页 22 腿：base 99 lighter 保 99 / 901 bolder
// 保 901）。旧 css-fonts-3 400/600/800 边界整表淘汰。
// <https://drafts.csswg.org/css-fonts-4/#relative-weights>
fn resolve_relative_font_weight(weight: &FontWeightValue, parent_style: Option<&ComputedStyle>) -> FontWeightValue {
    let parent_weight = parent_style
        .map(|parent| font_weight_absolute(&parent.font_weight))
        .unwrap_or(400);
    match weight {
        FontWeightValue::Bolder => FontWeightValue::Absolute(if parent_weight < 350 {
            400
        } else if parent_weight < 550 {
            700
        } else if parent_weight < 900 {
            900
        } else {
            parent_weight
        }),
        FontWeightValue::Lighter => FontWeightValue::Absolute(if parent_weight < 100 {
            parent_weight
        } else if parent_weight < 550 {
            100
        } else if parent_weight < 750 {
            400
        } else {
            700
        }),
        _ => weight.clone(),
    }
}

fn font_weight_absolute(weight: &FontWeightValue) -> u16 {
    match weight {
        FontWeightValue::Absolute(value) => *value,
        FontWeightValue::Normal => 400,
        FontWeightValue::Bold => 700,
        FontWeightValue::Bolder | FontWeightValue::Lighter => 400,
    }
}

/// 把 `match-parent` 解析为具体 text-align 值：继承 origin，但 start/end 按父 direction
/// 解析（CSS Text 3 §6.1）。origin 须为父元素 computed text-align（非 MatchParent）。
fn resolve_match_parent(
    origin: &crate::property::TextAlignValue,
    direction: &crate::property::DirectionValue,
) -> crate::property::TextAlignValue {
    use crate::property::{DirectionValue, TextAlignValue};
    let is_rtl = matches!(direction, DirectionValue::Rtl);
    match origin {
        TextAlignValue::Start => {
            if is_rtl {
                TextAlignValue::Right
            } else {
                TextAlignValue::Left
            }
        }
        TextAlignValue::End => {
            if is_rtl {
                TextAlignValue::Left
            } else {
                TextAlignValue::Right
            }
        }
        other => other.clone(),
    }
}

/// CSS 全局关键字解析结果。
#[derive(Debug, Clone, Copy, PartialEq)]
enum KeywordResolution<'a> {
    /// inherit 关键字。
    Inherit,
    /// initial 关键字。
    Initial,
    /// unset 关键字。
    Unset,
    /// revert 关键字 — 回退到上一层来源级联值。
    ///
    /// 简化实现：跳过作者级联，继承属性使用父元素值，
    /// 非继承属性使用初始值（即回退到 UA/User 来源的行为）。
    Revert,
    /// revert-layer 关键字 — 回退到上一个 @layer。
    ///
    /// 简化实现：等同于 unset（跳过当前层声明后按 unset 规则处理）。
    RevertLayer,
    /// 具体属性值（借用级联值，不克隆——热路径每属性每元素省一次 String 分配）。
    Concrete(&'a str),
}

/// 解析 CSS 全局关键字。
///
/// 返回关键字类型或具体值（具体值借用输入，调用方不得在 `cascaded` 生命周期
/// 之外使用——本函数仅在同一函数内消费）。
fn resolve_keyword<'a>(value: &'a str, _property: &str, _parent: Option<&ComputedStyle>) -> KeywordResolution<'a> {
    let trimmed = value.trim();
    match trimmed {
        "inherit" => KeywordResolution::Inherit,
        "initial" => KeywordResolution::Initial,
        "unset" => KeywordResolution::Unset,
        // revert 回退到上一层来源级联值（Author -> User -> UA），
        // 简化实现：跳过作者级联，继承属性使用父元素值，非继承属性使用初始值
        "revert" => KeywordResolution::Revert,
        // revert-layer 回退到上一个 @layer，
        // 简化实现：等同于 unset（跳过当前层声明后按 unset 规则处理）
        "revert-layer" => KeywordResolution::RevertLayer,
        _ => KeywordResolution::Concrete(trimmed),
    }
}

/// 应用关键字解析结果（k318/R5992：主循环非逻辑关键字臂与延迟逻辑消解臂共用）。
///
/// 两处语义必须恒等——延迟路径只改变应用时机（主循环后、writing-mode 已定态）
/// 与是否参与 CascadeOrder 别名竞争，不改变关键字语义本身。`apply_name` 为逻辑
/// 别名消解后的落槽名（k319 起恒为物理槽位名：sizing/side 族＝帧向修正后的物理
/// 槽、其余＝原名，与 Concrete 臂 `apply_property_value_with_quirks` 的落槽约定
/// 同构）。
#[allow(clippy::too_many_arguments)]
fn apply_keyword_resolution(
    style: &mut ComputedStyle,
    apply_name: &str,
    resolution: KeywordResolution,
    parent_style: Option<&ComputedStyle>,
    ua_fallback_segment: Option<&[(String, String, CascadeOrder)]>,
    quirks_mode: QuirksMode,
    prefers_dark: bool,
    sibling: Option<(u64, u64)>,
) {
    match resolution {
        KeywordResolution::Inherit => {
            if let Some(parent) = parent_style {
                inherit_property(parent, style, apply_name);
            } else {
                // 根元素没有父，inherit 等于 initial
                apply_initial_value(style, apply_name);
            }
        }
        KeywordResolution::Initial => {
            apply_initial_value(style, apply_name);
        }
        // k319（R5993）：裸 `revert` 的来源回退（css-cascade-4 #default）——UA 回退段
        // 在场时按元素最终 writing-mode 在 UA 段重级联取该槽位的胜者值（author revert
        // → user → UA；h1 `margin-top: revert` 回 UA `margin-block-start: 0.67em` 同槽
        // 映射实证 revert-val-005）。UA 值为 css-wide 关键字的候选剔除（UA 段现无此
        // 形，防御递归）。无候选回落下方 unset 既有简化语义（含 revert-layer 简化注
        // ——revert-layer 层回退语义另账，本臂只服务 Revert）。
        KeywordResolution::Revert if ua_fallback_segment.is_some() => {
            let segment = ua_fallback_segment.expect("checked above");
            let frame_vertical = parent_style.is_some_and(|p| p.writing_mode.is_vertical_block_flow());
            if let Some(ua_value) = find_revert_fallback(apply_name, segment, style, frame_vertical) {
                apply_property_value_with_quirks(
                    style,
                    apply_name,
                    ua_value,
                    quirks_mode == QuirksMode::Quirks,
                    prefers_dark,
                    sibling,
                );
                return;
            }
            apply_unset_semantics(style, apply_name, parent_style);
        }
        // unset/revert/revert-layer 同构：继承属性回父值（无父落 initial），
        // 非继承属性落 initial（revert 的来源回退在上方 UA 段臂；revert-layer 的
        // 层回退为既有简化实现）。
        KeywordResolution::Unset | KeywordResolution::Revert | KeywordResolution::RevertLayer => {
            apply_unset_semantics(style, apply_name, parent_style);
        }
        KeywordResolution::Concrete(_) => {}
    }
}

/// unset 族既有简化语义（继承属性回父值、非继承落 initial）——k319 revert 无 UA
/// 回退候选时的回落路径，与 RevertLayer 简化实现共用。
fn apply_unset_semantics(style: &mut ComputedStyle, apply_name: &str, parent_style: Option<&ComputedStyle>) {
    if PropertyRegistry::is_inherited(apply_name) {
        if let Some(parent) = parent_style {
            inherit_property(parent, style, apply_name);
        } else {
            apply_initial_value(style, apply_name);
        }
    } else {
        apply_initial_value(style, apply_name);
    }
}

/// k319（R5993）：UA 段中映射到 `target_slot`（物理槽名）的胜者值——逐条声明经
/// `logical_alias_physical_slot` 按元素最终 writing-mode 映射物理槽后取 order 最大
/// 者（UA origin 内部级联胜者语义）。
fn find_revert_fallback<'a>(
    target_slot: &str,
    ua_segment: &'a [(String, String, CascadeOrder)],
    style: &ComputedStyle,
    frame_vertical: bool,
) -> Option<&'a str> {
    ua_segment
        .iter()
        .filter(|(key, value, _)| {
            !is_css_wide_keyword(value)
                && logical_alias_physical_slot(key, style, frame_vertical)
                    .as_deref()
                    .unwrap_or(key)
                    == target_slot
        })
        .max_by(|a, b| a.2.cmp(&b.2))
        .map(|(_, value, _)| value.as_str())
}

/// k320/R6910（css-cascade-4 §default）：关键帧 `revert` 端点的 UA origin 槽位值
/// 解析——engine 动画两侧共用消费口：cssa start（animation.rs 关键帧预处理，
/// underlying = 元素 computed）与 WAAPI 首咨询（js_anim query_core，base = 元素
/// computed）。UA 段原文对（[`ComputedStyle::ua_revert_values`]，compute 尾段
/// 物化）逐条经 [`logical_alias_physical_slot`] 映射物理槽；`margin`/`padding`
/// 简写键按单值形展开四物理边（body `margin: 8px`、td/th `padding: 1px`）。
/// 同槽多候选取注入序末（UA per-tag 注入无同槽竞争）。长度域就地 px 化：px
/// 原形直通、em × 元素终态 font-size（h1 UA `margin-block-start: 0.67em` ×
/// 32px = 21.44px——R4451 UA 段 em 形与 margin apply 臂惰性原形合同不同，动画
/// 插值端点需数值 px）。非长度域（font-weight bold 等）、百分比（需包含块宽，
/// 动画注册点不可达）、多值简写、css-wide 关键字、解析失败 → `None` ＝端点
/// 保持原值走既有离散回退。`frame_vertical` 恒 `false`：边族映射只用自身 wm；
/// sizing 逻辑名垂直帧映射另账（无语料驱动）。
/// https://drafts.csswg.org/css-cascade-4/#default
pub fn ua_revert_endpoint_value(style: &ComputedStyle, property: &str) -> Option<String> {
    let ua_segment = style.ua_revert_values.as_ref()?;
    let property_slot = logical_alias_physical_slot(property, style, false);
    let target_slot = property_slot.as_deref().unwrap_or(property);
    let key_matches_slot = |key: &str| -> bool {
        if let Some(slot) = logical_alias_physical_slot(key, style, false) {
            return slot == target_slot;
        }
        // UA 段 margin/padding 简写键（无逻辑别名注册）——单值形展开四物理边。
        if matches!(key, "margin" | "padding")
            && let Some(side) = target_slot.strip_prefix(key)
        {
            return matches!(side, "-top" | "-right" | "-bottom" | "-left");
        }
        key == target_slot
    };
    ua_segment
        .iter()
        .rev()
        .find(|(key, value)| !is_css_wide_keyword(value) && key_matches_slot(key))
        .and_then(|(_, value)| resolve_ua_length_px(value, style))
}

/// UA 段值原文 → px 串（引擎 per-tag 注入的简单形：`Npx` / `Nem` 单值）。
/// em 基准 = 元素终态 font-size（Px，resolve 后恒 Px 形；异形回落
/// [`crate::computed::ROOT_FONT_SIZE`]）。串化取 `format!("{x}px")` raw f64 形
/// ——与 R5189 `underlying_cascade_value` 端点串化同款：端点串仅进动画插值
/// 解析器（f64 逆解析无损），可见值走 gCS used-value echo 通道舍入。
fn resolve_ua_length_px(value: &str, style: &ComputedStyle) -> Option<String> {
    let v = value.trim();
    let font_px = match &style.font_size {
        zero_css_parser::values::LengthValue::Px(px) => *px,
        _ => crate::computed::ROOT_FONT_SIZE,
    };
    if let Some(n) = v.strip_suffix("px").and_then(|s| s.trim().parse::<f64>().ok()) {
        return Some(format!("{n}px"));
    }
    if let Some(n) = v.strip_suffix("em").and_then(|s| s.trim().parse::<f64>().ok()) {
        let px = n * font_px;
        return Some(format!("{px}px"));
    }
    None
}

/// 判定 [`ColorValue`] 内是否**嵌有** currentColor（color-mix 分量 / 相对色 origin /
/// contrast-color 实参递归下行；顶层 CurrentColor 由调用方先于本判定处理）。
fn color_value_contains_currentcolor(c: &ColorValue) -> bool {
    match c {
        ColorValue::CurrentColor => true,
        ColorValue::Mix(spec) => spec.sides.iter().any(|s| color_value_contains_currentcolor(&s.color)),
        ColorValue::RelativeColor(spec) => color_value_contains_currentcolor(&spec.origin),
        ColorValue::ContrastColor(arg) => color_value_contains_currentcolor(arg),
        _ => false,
    }
}

/// `color` 属性嵌套 currentColor 替换为继承色（父元素计算色，css-color-4 §currentcolor）。
/// 分量/origin 内 Mix/RelativeColor 递归下行；其余变体为叶子原样返回。RCS 通道为
/// 引用/字面量不含 currentColor，不下行。
fn substitute_currentcolor_in_color_property(c: ColorValue, inherited: &ColorValue) -> ColorValue {
    match c {
        ColorValue::CurrentColor => inherited.clone(),
        ColorValue::Mix(mut spec) => {
            for side in &mut spec.sides {
                side.color = substitute_currentcolor_in_color_property(side.color.clone(), inherited);
            }
            ColorValue::Mix(spec)
        }
        ColorValue::RelativeColor(mut spec) => {
            spec.origin = substitute_currentcolor_in_color_property(spec.origin.clone(), inherited);
            ColorValue::RelativeColor(spec)
        }
        ColorValue::ContrastColor(arg) => ColorValue::ContrastColor(Box::new(
            substitute_currentcolor_in_color_property((*arg).clone(), inherited),
        )),
        other => other,
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::property::{ComputedStyle, LineHeightValue};
    use zero_css_parser::values::{
        ColorValue, DisplayValue, LengthValue, PositionValue, TransformFunction, TransformValue, VisibilityValue,
    };

    /// 创建一个带自定义 color 和 font-size 的父样式。
    fn make_parent_style() -> ComputedStyle {
        let mut style = ComputedStyle::default();
        style.color = ColorValue::Rgba(255, 0, 0, 255);
        style.font_size = LengthValue::Px(20.0);
        style.visibility = VisibilityValue::Hidden;
        style
    }

    #[test]
    fn test_inherit_color_from_parent() {
        let parent = make_parent_style();
        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "inherit".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style.color, ColorValue::Rgba(255, 0, 0, 255));
    }

    #[test]
    fn test_initial_resets_to_default() {
        let parent = make_parent_style();
        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "initial".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style.color, ColorValue::Rgba(0, 0, 0, 255)); // initial = black
    }

    #[test]
    fn test_unset_inherited_property() {
        let parent = make_parent_style();
        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "unset".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        // color 是继承属性，unset = inherit
        assert_eq!(style.color, ColorValue::Rgba(255, 0, 0, 255));
    }

    #[test]
    fn test_unset_non_inherited_property() {
        let parent = make_parent_style();
        let mut cascaded = HashMap::new();
        cascaded.insert("display".to_string(), "unset".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        // display 不是继承属性，unset = initial
        assert_eq!(style.display, DisplayValue::Inline);
    }

    #[test]
    fn test_implicit_inheritance() {
        let parent = make_parent_style();
        let cascaded = HashMap::new(); // 没有任何级联属性

        let style = compute_inherited_style(Some(&parent), &cascaded);
        // color 应该从父元素隐式继承
        assert_eq!(style.color, ColorValue::Rgba(255, 0, 0, 255));
        // font-size 也应该继承
        assert_eq!(style.font_size, LengthValue::Px(20.0));
    }

    #[test]
    fn test_no_parent_uses_initial() {
        let cascaded = HashMap::new();
        let style = compute_inherited_style(None, &cascaded);
        // 根元素：所有属性使用初始值
        assert_eq!(style.color, ColorValue::Rgba(0, 0, 0, 255));
        assert_eq!(style.font_size, LengthValue::Px(16.0));
    }

    #[test]
    fn test_concrete_value_applied() {
        let parent = make_parent_style();
        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "blue".to_string());
        cascaded.insert("display".to_string(), "flex".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style.color, ColorValue::Rgba(0, 0, 255, 255));
        assert_eq!(style.display, DisplayValue::Flex);
    }

    #[test]
    fn test_non_inherited_property_not_from_parent() {
        let mut parent = ComputedStyle::default();
        parent.display = DisplayValue::Flex;
        let cascaded = HashMap::new();

        let style = compute_inherited_style(Some(&parent), &cascaded);
        // display 不继承，应该使用初始值
        assert_eq!(style.display, DisplayValue::Inline);
    }

    #[test]
    fn test_revert_keyword() {
        let parent = make_parent_style();
        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "revert".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        // revert 跳过作者级联，color 是继承属性所以使用父元素值
        assert_eq!(style.color, ColorValue::Rgba(255, 0, 0, 255));
    }

    #[test]
    /// revert 对继承属性使用父元素的值
    fn test_revert_uses_inherited_value() {
        let parent = make_parent_style();
        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "revert".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        // color 是继承属性，revert 回退到父元素计算值（即 red）
        assert_eq!(style.color, ColorValue::Rgba(255, 0, 0, 255));
    }

    #[test]
    /// revert 对非继承属性使用初始值
    fn test_revert_non_inherited_uses_initial() {
        let mut parent = ComputedStyle::default();
        parent.margin_top = LengthValue::Px(10.0);
        let mut cascaded = HashMap::new();
        cascaded.insert("margin-top".to_string(), "revert".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        // margin-top 不是继承属性，revert 使用初始值 0
        assert_eq!(style.margin_top, LengthValue::Px(0.0));
    }

    #[test]
    /// revert 在根元素上回退到初始值
    fn test_revert_on_root_uses_initial() {
        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "revert".to_string());

        let style = compute_inherited_style(None, &cascaded);
        // 根元素无父元素，revert 使用初始值 black
        assert_eq!(style.color, ColorValue::Rgba(0, 0, 0, 255));
    }

    #[test]
    fn test_inherit_on_root_uses_initial() {
        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "inherit".to_string());

        let style = compute_inherited_style(None, &cascaded);
        // 根元素没有父，inherit 等于 initial
        assert_eq!(style.color, ColorValue::Rgba(0, 0, 0, 255));
    }

    #[test]
    fn test_multiple_properties_mixed() {
        let parent = make_parent_style();
        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "green".to_string());
        cascaded.insert("display".to_string(), "block".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style.color, ColorValue::Rgba(0, 128, 0, 255)); // green
        assert_eq!(style.display, DisplayValue::Block);
        // font-size 应该隐式继承
        assert_eq!(style.font_size, LengthValue::Px(20.0));
    }

    #[test]
    fn test_visibility_inherited() {
        let parent = make_parent_style();
        let cascaded = HashMap::new();

        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style.visibility, VisibilityValue::Hidden);
    }

    #[test]
    /// opacity 按 CSS 规范不是继承属性，子元素默认为 1.0
    fn test_opacity_not_inherited() {
        let mut parent = ComputedStyle::default();
        parent.opacity = 0.5;
        let cascaded = HashMap::new();

        let style = compute_inherited_style(Some(&parent), &cascaded);
        // opacity 不继承，子元素默认 1.0
        assert_eq!(style.opacity, 1.0);
    }

    #[test]
    /// cursor 按 CSS 规范是继承属性
    fn test_cursor_inherited() {
        use crate::CursorValue;
        let mut parent = ComputedStyle::default();
        parent.cursor = CursorValue::Pointer;
        let cascaded = HashMap::new();

        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style.cursor, CursorValue::Pointer);
    }

    #[test]
    /// text-decoration 按 CSS 规范不是继承属性
    fn test_text_decoration_not_inherited() {
        use super::super::property::TextDecorationValue;
        let mut parent = ComputedStyle::default();
        parent.text_decoration = TextDecorationValue::Underline;
        let cascaded = HashMap::new();

        let style = compute_inherited_style(Some(&parent), &cascaded);
        // text-decoration 不继承，子元素默认 None
        assert_eq!(style.text_decoration, TextDecorationValue::None);
    }

    // ═══════════════════════════════════════════════════════════════════
    // 新增继承测试
    // ═══════════════════════════════════════════════════════════════════

    #[test]
    /// color 通过 DOM 树多层继承
    fn test_color_inheritance_through_tree() {
        // grandparent 有 color: red
        let mut grandparent = ComputedStyle::default();
        grandparent.color = ColorValue::Rgba(255, 0, 0, 255);

        // parent 无级联值，隐式继承
        let parent_cascaded = HashMap::new();
        let parent = compute_inherited_style(Some(&grandparent), &parent_cascaded);
        assert_eq!(parent.color, ColorValue::Rgba(255, 0, 0, 255));

        // child 也无级联值，继续继承
        let child_cascaded = HashMap::new();
        let child = compute_inherited_style(Some(&parent), &child_cascaded);
        assert_eq!(child.color, ColorValue::Rgba(255, 0, 0, 255));
    }

    #[test]
    /// font 系列属性继承（font-weight, font-style, line-height）
    fn test_font_properties_inheritance() {
        let mut parent = ComputedStyle::default();
        parent.font_weight = zero_css_parser::values::FontWeightValue::Bold;
        parent.font_style = zero_css_parser::values::FontStyleValue::Italic;
        parent.line_height = crate::property::LineHeightValue::Number(1.5);

        let cascaded = HashMap::new();
        let style = compute_inherited_style(Some(&parent), &cascaded);

        assert_eq!(style.font_weight, zero_css_parser::values::FontWeightValue::Bold);
        assert_eq!(style.font_style, zero_css_parser::values::FontStyleValue::Italic);
        assert_eq!(style.line_height, crate::property::LineHeightValue::Number(1.5));
    }

    #[test]
    fn test_relative_font_weight_mapping() {
        let cases = [
            (100, 400, 100),
            (300, 400, 100),
            (400, 700, 100),
            (500, 700, 100),
            (600, 900, 400),
            (700, 900, 400),
            (800, 900, 700),
            (900, 900, 700),
        ];
        for (parent_weight, expected_bolder, expected_lighter) in cases {
            let mut parent = ComputedStyle::default();
            parent.font_weight = FontWeightValue::Absolute(parent_weight);

            let mut bolder = HashMap::new();
            bolder.insert("font-weight".to_string(), "bolder".to_string());
            assert_eq!(
                compute_inherited_style(Some(&parent), &bolder).font_weight,
                FontWeightValue::Absolute(expected_bolder)
            );

            let mut lighter = HashMap::new();
            lighter.insert("font-weight".to_string(), "lighter".to_string());
            assert_eq!(
                compute_inherited_style(Some(&parent), &lighter).font_weight,
                FontWeightValue::Absolute(expected_lighter)
            );
        }
    }

    #[test]
    fn test_relative_font_weight_resolves_through_parent_chain() {
        let mut grandparent = ComputedStyle::default();
        grandparent.font_weight = FontWeightValue::Absolute(300);

        let mut cascaded = HashMap::new();
        cascaded.insert("font-weight".to_string(), "bolder".to_string());
        let parent = compute_inherited_style(Some(&grandparent), &cascaded);
        let child = compute_inherited_style(Some(&parent), &cascaded);

        assert_eq!(parent.font_weight, FontWeightValue::Absolute(400));
        assert_eq!(child.font_weight, FontWeightValue::Absolute(700));
    }

    #[test]
    fn test_root_relative_font_weight_uses_normal_parent() {
        let mut cascaded = HashMap::new();
        cascaded.insert("font-weight".to_string(), "bolder".to_string());
        assert_eq!(
            compute_inherited_style(None, &cascaded).font_weight,
            FontWeightValue::Absolute(700)
        );

        cascaded.insert("font-weight".to_string(), "lighter".to_string());
        assert_eq!(
            compute_inherited_style(None, &cascaded).font_weight,
            FontWeightValue::Absolute(100)
        );
    }

    #[test]
    /// 非继承属性（border, margin, padding）不从父元素继承
    fn test_non_inherited_border_margin_padding() {
        let mut parent = ComputedStyle::default();
        parent.border_top_width = LengthValue::Px(5.0);
        parent.margin_top = LengthValue::Px(10.0);
        parent.padding_top = LengthValue::Px(8.0);

        let cascaded = HashMap::new();
        let style = compute_inherited_style(Some(&parent), &cascaded);

        // 这些属性不继承，子元素使用初始值（border-width 初始 = medium=3px，CSS §8.5.1）
        assert_eq!(style.border_top_width, LengthValue::Px(3.0));
        assert_eq!(style.margin_top, LengthValue::Px(0.0));
        assert_eq!(style.padding_top, LengthValue::Px(0.0));
    }

    #[test]
    /// 显式 inherit 关键字获取父元素的值
    fn test_explicit_inherit_keyword() {
        let mut parent = ComputedStyle::default();
        parent.color = ColorValue::Rgba(0, 128, 0, 255); // green
        parent.font_size = LengthValue::Px(24.0);

        let mut cascaded = HashMap::new();
        cascaded.insert("font-size".to_string(), "inherit".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        // 显式 inherit 取父元素的值
        assert_eq!(style.font_size, LengthValue::Px(24.0));
    }

    #[test]
    /// left/top/right/bottom 显式 inherit 取父元素计算值（CSS 2.1：inset 的 computed
    /// value 是 specified value，即使父 position:static 不应用，值仍保留供 inherit 取用）。
    /// 对应 WPT CSS2/visuren/inherit-static-offset-001/003、positioning/left-113。
    fn test_inset_inherit_keyword() {
        let mut parent = ComputedStyle::default();
        parent.left = LengthValue::Px(50.0);
        parent.top = LengthValue::Px(50.0);
        parent.right = LengthValue::Px(30.0);
        parent.bottom = LengthValue::Px(30.0);

        let mut cascaded = HashMap::new();
        cascaded.insert("left".to_string(), "inherit".to_string());
        cascaded.insert("top".to_string(), "inherit".to_string());
        cascaded.insert("right".to_string(), "inherit".to_string());
        cascaded.insert("bottom".to_string(), "inherit".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style.left, LengthValue::Px(50.0), "left:inherit 应取父 left");
        assert_eq!(style.top, LengthValue::Px(50.0), "top:inherit 应取父 top");
        assert_eq!(style.right, LengthValue::Px(30.0), "right:inherit 应取父 right");
        assert_eq!(style.bottom, LengthValue::Px(30.0), "bottom:inherit 应取父 bottom");
    }

    #[test]
    /// text-align 继承
    fn test_text_align_inherited() {
        let mut parent = ComputedStyle::default();
        parent.text_align = crate::property::TextAlignValue::Center;

        let cascaded = HashMap::new();
        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style.text_align, crate::property::TextAlignValue::Center);
    }

    #[test]
    /// text-align: match-parent — 继承父值，但 start/end 按父 direction 解析（CSS Text 3 §6.1）
    fn test_text_align_match_parent() {
        use crate::property::{DirectionValue, TextAlignValue};

        let mut cascaded = HashMap::new();
        cascaded.insert("text-align".to_string(), "match-parent".to_string());

        // 父 LTR + start → match-parent 解析为 Left
        let mut parent_ltr = ComputedStyle::default();
        parent_ltr.text_align = TextAlignValue::Start;
        parent_ltr.direction = DirectionValue::Ltr;
        let style = compute_inherited_style(Some(&parent_ltr), &cascaded);
        assert_eq!(
            style.text_align,
            TextAlignValue::Left,
            "match-parent: parent LTR start → Left"
        );

        // 父 RTL + start → Right
        let mut parent_rtl = ComputedStyle::default();
        parent_rtl.text_align = TextAlignValue::Start;
        parent_rtl.direction = DirectionValue::Rtl;
        let style = compute_inherited_style(Some(&parent_rtl), &cascaded);
        assert_eq!(
            style.text_align,
            TextAlignValue::Right,
            "match-parent: parent RTL start → Right"
        );

        // 父 RTL + end → Left
        let mut parent_end = ComputedStyle::default();
        parent_end.text_align = TextAlignValue::End;
        parent_end.direction = DirectionValue::Rtl;
        let style = compute_inherited_style(Some(&parent_end), &cascaded);
        assert_eq!(
            style.text_align,
            TextAlignValue::Left,
            "match-parent: parent RTL end → Left"
        );

        // 父值非 start/end（Center）→ 直接继承 Center
        let mut parent_center = ComputedStyle::default();
        parent_center.text_align = TextAlignValue::Center;
        let style = compute_inherited_style(Some(&parent_center), &cascaded);
        assert_eq!(
            style.text_align,
            TextAlignValue::Center,
            "match-parent: parent center inherited as-is"
        );

        // 根元素（无父）match-parent → initial (start)
        let style = compute_inherited_style(None, &cascaded);
        assert_eq!(
            style.text_align,
            TextAlignValue::Start,
            "match-parent root → initial start"
        );
    }

    #[test]
    /// word-spacing 继承
    fn test_word_spacing_inherited() {
        let mut parent = ComputedStyle::default();
        parent.word_spacing = LengthValue::Px(4.0);

        let cascaded = HashMap::new();
        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style.word_spacing, LengthValue::Px(4.0));
    }

    #[test]
    /// revert-layer 关键字简化为 unset 行为
    fn test_revert_layer_keyword() {
        let mut parent = ComputedStyle::default();
        parent.color = ColorValue::Rgba(255, 0, 0, 255);

        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "revert-layer".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        // revert-layer 等同于 unset，color 是继承属性所以使用父元素值
        assert_eq!(style.color, ColorValue::Rgba(255, 0, 0, 255));
    }

    #[test]
    /// revert-layer 对非继承属性使用初始值
    fn test_revert_layer_non_inherited_uses_initial() {
        let mut parent = ComputedStyle::default();
        parent.margin_top = LengthValue::Px(10.0);

        let mut cascaded = HashMap::new();
        cascaded.insert("margin-top".to_string(), "revert-layer".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        // margin-top 不是继承属性，revert-layer 等同于 unset = initial
        assert_eq!(style.margin_top, LengthValue::Px(0.0));
    }

    // ═══════════════════════════════════════════════════════════════════
    // 新增继承边界条件测试
    // ═══════════════════════════════════════════════════════════════════

    #[test]
    /// inherit 关键字对所有属性（包括非继承属性）都从父元素复制计算值
    fn test_explicit_inherit_on_non_inherited_property() {
        let mut parent = ComputedStyle::default();
        parent.margin_top = LengthValue::Px(42.0);

        let mut cascaded = HashMap::new();
        cascaded.insert("margin-top".to_string(), "inherit".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        // margin-top 虽非继承属性，但 inherit 关键字显式要求从父元素复制
        assert_eq!(style.margin_top, LengthValue::Px(42.0));
    }

    #[test]
    /// initial 关键字重置继承属性为初始值（不取父元素值）
    fn test_initial_resets_inherited_property() {
        let mut parent = ComputedStyle::default();
        parent.color = ColorValue::Rgba(255, 0, 0, 255);
        parent.font_size = LengthValue::Px(32.0);

        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "initial".to_string());
        cascaded.insert("font-size".to_string(), "initial".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style.color, ColorValue::Rgba(0, 0, 0, 255));
        assert_eq!(style.font_size, LengthValue::Px(16.0));
    }

    #[test]
    /// unset 关键字：继承属性 = inherit，非继承属性 = initial
    fn test_unset_dual_behavior() {
        let mut parent = ComputedStyle::default();
        parent.color = ColorValue::Rgba(0, 128, 0, 255);
        parent.display = DisplayValue::Flex;

        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "unset".to_string());
        cascaded.insert("display".to_string(), "unset".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        // color 继承 → 取父元素值
        assert_eq!(style.color, ColorValue::Rgba(0, 128, 0, 255));
        // display 非继承 → 初始值 Inline
        assert_eq!(style.display, DisplayValue::Inline);
    }

    #[test]
    /// 隐式继承：无级联值的继承属性自动从父元素取值
    fn test_implicit_inheritance_multiple_properties() {
        let mut parent = ComputedStyle::default();
        parent.color = ColorValue::Rgba(255, 0, 0, 255);
        parent.font_size = LengthValue::Px(24.0);
        parent.visibility = VisibilityValue::Hidden;
        parent.line_height = LineHeightValue::Number(1.8);

        let cascaded = HashMap::new();
        let style = compute_inherited_style(Some(&parent), &cascaded);

        assert_eq!(style.color, ColorValue::Rgba(255, 0, 0, 255));
        assert_eq!(style.font_size, LengthValue::Px(24.0));
        assert_eq!(style.visibility, VisibilityValue::Hidden);
        assert_eq!(style.line_height, LineHeightValue::Number(1.8));
    }

    #[test]
    /// 根元素：inherit 等同于 initial（无父元素）
    fn test_root_inherit_equals_initial() {
        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "inherit".to_string());
        cascaded.insert("font-size".to_string(), "inherit".to_string());

        let style = compute_inherited_style(None, &cascaded);
        assert_eq!(style.color, ColorValue::Rgba(0, 0, 0, 255));
        assert_eq!(style.font_size, LengthValue::Px(16.0));
    }

    #[test]
    /// 根元素：unset 继承属性也等同于 initial（无父元素）
    fn test_root_unset_inherited_equals_initial() {
        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "unset".to_string());

        let style = compute_inherited_style(None, &cascaded);
        assert_eq!(style.color, ColorValue::Rgba(0, 0, 0, 255));
    }

    #[test]
    /// 非继承属性在无级联值时使用初始值
    fn test_non_inherited_default_values() {
        let mut parent = ComputedStyle::default();
        parent.width = LengthValue::Px(500.0);
        parent.margin_top = LengthValue::Px(10.0);
        parent.padding_left = LengthValue::Px(5.0);
        parent.border_top_width = LengthValue::Px(3.0);
        parent.display = DisplayValue::Grid;

        let cascaded = HashMap::new();
        let style = compute_inherited_style(Some(&parent), &cascaded);

        assert_eq!(style.width, LengthValue::Auto);
        assert_eq!(style.margin_top, LengthValue::Px(0.0));
        assert_eq!(style.padding_left, LengthValue::Px(0.0));
        // border-width 初始 = medium=3px（CSS §8.5.1）
        assert_eq!(style.border_top_width, LengthValue::Px(3.0));
        assert_eq!(style.display, DisplayValue::Inline);
    }

    #[test]
    /// 混合级联属性：一个显式值，一个 inherit，一个 unset
    fn test_mixed_keyword_resolution() {
        let mut parent = ComputedStyle::default();
        parent.color = ColorValue::Rgba(255, 0, 0, 255);
        parent.font_size = LengthValue::Px(20.0);

        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "blue".to_string());
        cascaded.insert("font-size".to_string(), "inherit".to_string());
        cascaded.insert("display".to_string(), "unset".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style.color, ColorValue::Rgba(0, 0, 255, 255));
        assert_eq!(style.font_size, LengthValue::Px(20.0));
        assert_eq!(style.display, DisplayValue::Inline);
    }

    #[test]
    /// revert 对非继承属性使用初始值
    fn test_revert_non_inherited_uses_initial_display() {
        let mut parent = ComputedStyle::default();
        parent.display = DisplayValue::Grid;

        let mut cascaded = HashMap::new();
        cascaded.insert("display".to_string(), "revert".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style.display, DisplayValue::Inline);
    }

    #[test]
    /// 值带前后空格时应正确解析关键字
    fn test_keyword_with_whitespace() {
        let mut parent = ComputedStyle::default();
        parent.color = ColorValue::Rgba(255, 0, 0, 255);

        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "  inherit  ".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style.color, ColorValue::Rgba(255, 0, 0, 255));
    }

    // ── 新增边界测试 ──

    #[test]
    /// 根元素无父样式时，inherit 对非继承属性使用初始值
    fn test_inherit_no_parent_non_inherited() {
        let mut cascaded = HashMap::new();
        cascaded.insert("display".to_string(), "inherit".to_string());

        let style = compute_inherited_style(None, &cascaded);
        // display 非继承，无父样式 → 回退到 initial
        assert_eq!(
            style.display,
            DisplayValue::Inline,
            "无父样式时 inherit 对非继承属性应使用 initial"
        );
    }

    #[test]
    /// 空级联属性映射应使用所有默认初始值
    fn test_empty_cascaded_all_initial() {
        let cascaded = HashMap::new();
        let style = compute_inherited_style(None, &cascaded);

        assert_eq!(style.display, DisplayValue::Inline);
        assert_eq!(style.position, PositionValue::Static);
        assert_eq!(style.width, LengthValue::Auto);
    }

    #[test]
    /// initial 关键字对继承属性恢复默认值
    fn test_initial_on_inherited_property() {
        let mut parent = ComputedStyle::default();
        parent.color = ColorValue::Rgba(255, 0, 0, 255);
        parent.font_size = LengthValue::Px(24.0);

        let mut cascaded = HashMap::new();
        cascaded.insert("color".to_string(), "initial".to_string());
        cascaded.insert("font-size".to_string(), "initial".to_string());

        let style = compute_inherited_style(Some(&parent), &cascaded);
        // color initial = black (default), font-size initial = medium (16px)
        assert_eq!(
            style.color,
            ColorValue::Rgba(0, 0, 0, 255),
            "initial 应恢复 color 默认值"
        );
    }

    #[test]
    /// writing-mode 隐式继承和显式 inherit 关键字测试
    fn test_writing_mode_inheritance() {
        use crate::property::PropertyRegistry;
        use crate::property::types::WritingModeValue;

        // writing-mode 是继承属性
        assert!(
            PropertyRegistry::is_inherited("writing-mode"),
            "writing-mode should be in inherited property list"
        );

        // 隐式继承：子元素从父元素继承 writing-mode
        let mut parent = ComputedStyle::default();
        parent.writing_mode = WritingModeValue::VerticalRl;
        let cascaded = HashMap::new();
        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(
            style.writing_mode,
            WritingModeValue::VerticalRl,
            "writing-mode should implicitly inherit from parent"
        );

        // 显式 inherit 关键字
        let mut cascaded2 = HashMap::new();
        cascaded2.insert("writing-mode".to_string(), "inherit".to_string());
        let style2 = compute_inherited_style(Some(&parent), &cascaded2);
        assert_eq!(
            style2.writing_mode,
            WritingModeValue::VerticalRl,
            "writing-mode with explicit 'inherit' should use parent value"
        );
    }

    /// R3771：`-webkit-line-clamp-origin` 合成键置 `line_clamp_legacy_webkit`
    /// （css-overflow-3：legacy 别名 clamp 限自身 IFC，跨块 pass 跳过）。
    #[test]
    fn r3771_webkit_line_clamp_origin_sets_legacy_flag() {
        let mut cascaded = HashMap::new();
        cascaded.insert("line-clamp".to_string(), "3".to_string());
        cascaded.insert("-webkit-line-clamp-origin".to_string(), "true".to_string());
        let style = compute_inherited_style(None, &cascaded);
        assert!(style.line_clamp_legacy_webkit, "origin 键存在 → legacy 标记置位");

        // 无 origin 键（标准 line-clamp 胜出或无 prefixed 声明）→ 标记不置位。
        let mut cascaded2 = HashMap::new();
        cascaded2.insert("line-clamp".to_string(), "3".to_string());
        let style2 = compute_inherited_style(None, &cascaded2);
        assert!(!style2.line_clamp_legacy_webkit, "无 origin 键 → legacy 标记不置位");
    }

    /// R5401：`-webkit-box-flex-origin` 合成键置 `legacy_webkit_box_flex`
    /// （legacy `-webkit-box` 水平映射 flex 的胜者溯源；layout 据此抑制子项 align-self）。
    #[test]
    fn r5401_webkit_box_flex_origin_sets_legacy_flag() {
        let mut cascaded = HashMap::new();
        cascaded.insert("display".to_string(), "flex".to_string());
        cascaded.insert("-webkit-box-flex-origin".to_string(), "true".to_string());
        let style = compute_inherited_style(None, &cascaded);
        assert!(style.legacy_webkit_box_flex, "origin 键存在 → legacy box 标记置位");

        // 真 flex 容器（无 origin 键）→ 标记不置位。
        let mut cascaded2 = HashMap::new();
        cascaded2.insert("display".to_string(), "flex".to_string());
        let style2 = compute_inherited_style(None, &cascaded2);
        assert!(!style2.legacy_webkit_box_flex, "无 origin 键 → legacy box 标记不置位");
    }

    /// R4642 回归锚（css-cascade computed values）：em 长度按元素自身**最终** font-size
    /// 解析、与胜者 HashMap 迭代序无关。主循环按随机序应用属性，box-shadow/text-shadow
    /// 的 em 若在 font-size 应用前急切解析会误取初始 16px——上游 WPT
    /// box-shadow-overlapping-003 渲染双相（offset -100/-16 翻转）根因。
    /// https://drafts.csswg.org/css-cascade-4/#computed
    #[test]
    fn r4642_font_size_prepass_em_dependent_properties() {
        // HashMap 迭代序每进程随机，多次重复构造以覆盖两种相对应用序。
        for _ in 0..16 {
            let mut cascaded = HashMap::new();
            cascaded.insert("font-size".to_string(), "100px".to_string());
            cascaded.insert("box-shadow".to_string(), "0em -1em".to_string());
            cascaded.insert("text-shadow".to_string(), "0.5em 0.25em".to_string());
            let style = compute_inherited_style(None, &cascaded);
            assert_eq!(style.font_size, LengthValue::Px(100.0));
            let shadow = style.box_shadow.first().expect("box-shadow 应解析出一条阴影");
            assert_eq!(shadow.offset_x, 0.0, "0em 横向偏移须解析为 0");
            assert_eq!(shadow.offset_y, -100.0, "-1em 须按 100px font-size 解析");
            let tshadow = style.text_shadow.first().expect("text-shadow 应解析出一条阴影");
            assert_eq!(tshadow.offset_x, 50.0, "0.5em 须按 100px font-size 解析");
            assert_eq!(tshadow.offset_y, 25.0, "0.25em 须按 100px font-size 解析");
        }
    }

    /// R4643 回归锚（css-fonts-4 §font-size computed value）：font-size 计算值为绝对长度——
    /// em/percentage/larger/smaller 按**父元素** font-size 解析并归一化为 Px 存储；
    /// 此前非 Px 值直存，消费端（resolve_effect_length 等）一律按常量 16 解析，
    /// 父元素 font-size ≠ 16px 时 em/font 相对属性基准错误。
    #[test]
    fn r4643_font_size_em_percentage_normalization() {
        use crate::computed::ROOT_FONT_SIZE;

        // 父 20px ≠ 默认 16px：em/percentage/larger 均须按父值解析。
        let mut parent = ComputedStyle::default();
        parent.font_size = LengthValue::Px(20.0);

        let mut cascaded = HashMap::new();
        cascaded.insert("font-size".to_string(), "1.5em".to_string());
        cascaded.insert("box-shadow".to_string(), "0 -1em".to_string());
        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(
            style.font_size,
            LengthValue::Px(30.0),
            "1.5em 须按父 20px 解析为 30px 并归一化 Px"
        );
        let shadow = style.box_shadow.first().expect("box-shadow 应解析出一条阴影");
        assert_eq!(shadow.offset_y, -30.0, "-1em 须按归一化后 30px 解析（非 16px 回落）");

        let mut cascaded_pct = HashMap::new();
        cascaded_pct.insert("font-size".to_string(), "120%".to_string());
        let style_pct = compute_inherited_style(Some(&parent), &cascaded_pct);
        assert_eq!(
            style_pct.font_size,
            LengthValue::Px(24.0),
            "120% 须按父 20px 解析为 24px"
        );

        let mut cascaded_larger = HashMap::new();
        cascaded_larger.insert("font-size".to_string(), "larger".to_string());
        let style_larger = compute_inherited_style(Some(&parent), &cascaded_larger);
        assert_eq!(
            style_larger.font_size,
            LengthValue::Px(24.0),
            "larger(1.2em) 须按父 20px 解析为 24px"
        );

        let mut cascaded_smaller = HashMap::new();
        cascaded_smaller.insert("font-size".to_string(), "smaller".to_string());
        let style_smaller = compute_inherited_style(Some(&parent), &cascaded_smaller);
        assert_eq!(
            style_smaller.font_size,
            LengthValue::Px(0.8333 * 20.0),
            "smaller(0.8333em) 须按父 20px 解析（≈16.67px）"
        );

        // 根元素（无父）em font-size 按 ROOT_FONT_SIZE 初始值解析。
        let mut cascaded_root = HashMap::new();
        cascaded_root.insert("font-size".to_string(), "1.5em".to_string());
        let style_root = compute_inherited_style(None, &cascaded_root);
        assert_eq!(style_root.font_size, LengthValue::Px(1.5 * ROOT_FONT_SIZE));
    }

    /// R5089（css-fonts-3 §font-size 相对关键字）：larger/smaller = 绝对字号表相邻档
    /// （父命中表值）；端点钳制；未命中表回退倍率（R4643 判例）。
    #[test]
    fn r5089_font_size_relative_keyword_table_step() {
        // xx-small(9) → larger = x-small(10)（旧倍率 10.8）。
        let mut parent = ComputedStyle::default();
        parent.font_size = LengthValue::Px(9.0);
        let mut cascaded = HashMap::new();
        cascaded.insert("font-size".to_string(), "larger".to_string());
        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style.font_size, LengthValue::Px(10.0), "9px larger 须步进 10px");

        // 顶档钳制：48px larger → 48px（旧倍率 57.6 溢出表顶）。
        parent.font_size = LengthValue::Px(48.0);
        let style_top = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style_top.font_size, LengthValue::Px(48.0), "顶档 larger 钳制 48px");

        // 底档钳制：9px smaller → 9px（chromium 同：表端钳制）。
        parent.font_size = LengthValue::Px(9.0);
        let mut cascaded_sm = HashMap::new();
        cascaded_sm.insert("font-size".to_string(), "smaller".to_string());
        let style_floor = compute_inherited_style(Some(&parent), &cascaded_sm);
        assert_eq!(style_floor.font_size, LengthValue::Px(9.0), "底档 smaller 钳制 9px");

        // 非表值（20px）larger → 倍率 24px（R4643 判例保持）。
        parent.font_size = LengthValue::Px(20.0);
        let style20 = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(style20.font_size, LengthValue::Px(24.0), "非表值回退 1.2 倍率");

        // 字面 1.2em 不受表步进影响（判别 = cascaded 原始串）。
        let mut cascaded_em = HashMap::new();
        cascaded_em.insert("font-size".to_string(), "1.2em".to_string());
        parent.font_size = LengthValue::Px(9.0);
        let style_em = compute_inherited_style(Some(&parent), &cascaded_em);
        assert!(
            matches!(style_em.font_size, LengthValue::Px(v) if (v - 10.8).abs() < 1e-6),
            "字面 1.2em 走 Em 通道，实际 {:?}",
            style_em.font_size
        );
    }

    // ═══ R5193：transform 系 inherit 复制绝对化计算值（css-transforms-1
    // #transform-property computed value——相对长度按所属元素字号绝对化后再继承） ═══

    #[test]
    fn test_transform_inherit_copies_absolute_computed_value() {
        // transform-inherit-001 形状：父 font 25px + translate(1em,1em)，
        // 子 font 100px + transform:inherit → 复制 25px 绝对值，不按子字号重解析。
        let mut parent = ComputedStyle::default();
        parent.font_size = LengthValue::Px(25.0);
        let mut cascaded_p = HashMap::new();
        cascaded_p.insert("transform".to_string(), "translate(1em, 1em)".to_string());
        let parent_style = compute_inherited_style(Some(&parent), &cascaded_p);
        assert!(
            matches!(
                &parent_style.transform,
                TransformValue::List(fns) if fns[0] == TransformFunction::Translate(25.0, 25.0)
            ),
            "父 transform 计算值应为 25px 平移，实际 {:?}",
            parent_style.transform
        );

        let mut cascaded_c = HashMap::new();
        cascaded_c.insert("font-size".to_string(), "100px".to_string());
        cascaded_c.insert("transform".to_string(), "inherit".to_string());
        let child_style = compute_inherited_style(Some(&parent_style), &cascaded_c);
        assert_eq!(child_style.transform, parent_style.transform, "inherit 复制父计算值");
    }

    #[test]
    fn test_transform_origin_em_normalized_then_inherited_absolute() {
        // transform-inherit-origin-001 形状：父 font 10px + origin 5em 10em →
        // 50px/100px；子 font 20px + origin:inherit → 复制绝对值（非 100px/200px）。
        let mut parent = ComputedStyle::default();
        parent.font_size = LengthValue::Px(10.0);
        let mut cascaded_p = HashMap::new();
        cascaded_p.insert("transform-origin".to_string(), "5em 10em".to_string());
        let parent_style = compute_inherited_style(Some(&parent), &cascaded_p);
        assert_eq!(parent_style.transform_origin_x, LengthValue::Px(50.0));
        assert_eq!(parent_style.transform_origin_y, LengthValue::Px(100.0));
        assert!(parent_style.transform_origin_declared);

        let mut cascaded_c = HashMap::new();
        cascaded_c.insert("font-size".to_string(), "20px".to_string());
        cascaded_c.insert("transform-origin".to_string(), "inherit".to_string());
        let child_style = compute_inherited_style(Some(&parent_style), &cascaded_c);
        assert_eq!(child_style.transform_origin_x, LengthValue::Px(50.0));
        assert_eq!(child_style.transform_origin_y, LengthValue::Px(100.0));
    }

    #[test]
    fn test_inherited_font_size_bases_transform_em() {
        // 非级联 font-size（仅继承）时 transform em 仍按最终计算字号解析——
        // R5193 预解析继承臂：主循环前落值，非 16px 默认。
        let mut parent = ComputedStyle::default();
        parent.font_size = LengthValue::Px(32.0);
        // 子级联只有 transform；font-size 靠继承。
        let mut cascaded = HashMap::new();
        cascaded.insert("transform".to_string(), "translateX(1em)".to_string());
        let style = compute_inherited_style(Some(&parent), &cascaded);
        assert!(
            matches!(
                &style.transform,
                TransformValue::List(fns) if fns[0] == TransformFunction::TranslateX(32.0)
            ),
            "继承字号 32px 应为 em 基准，实际 {:?}",
            style.transform
        );
    }

    #[test]
    fn test_relative_font_weight_table_css_fonts_4() {
        // css-fonts-4 §5.2 #relative-weights 表（font-weight-lighter-bolder 页
        // 22 腿实证边界：bolder 350/550/900、lighter 100/550/750；≥900 bolder
        // 与 <100 lighter 保持原值）。
        let parent_of = |w: u16| {
            let mut s = ComputedStyle::default();
            s.font_weight = FontWeightValue::Absolute(w);
            s
        };
        let resolve = |w: u16, rel: FontWeightValue| match resolve_relative_font_weight(&rel, Some(&parent_of(w))) {
            FontWeightValue::Absolute(n) => n,
            other => panic!("expected Absolute, got {other:?}"),
        };
        for (base, expect) in [
            (99u16, 400u16),
            (100, 400),
            (349, 400),
            (350, 700),
            (549, 700),
            (550, 900),
            (749, 900),
            (899, 900),
            (900, 900),
            (901, 901),
        ] {
            assert_eq!(resolve(base, FontWeightValue::Bolder), expect, "bolder for {base}");
        }
        for (base, expect) in [
            (99u16, 99u16),
            (100, 100),
            (349, 100),
            (350, 100),
            (549, 100),
            (550, 400),
            (749, 400),
            (750, 700),
            (899, 700),
            (900, 700),
        ] {
            assert_eq!(resolve(base, FontWeightValue::Lighter), expect, "lighter for {base}");
        }
    }

    /// wptfyi-css 刀 E 钉（css-cascade-4 §7.3）：rule-inset 8 longhand 非继承属性
    /// 的**显式 inherit** = 复制父 computed（inheritance-ness 无关）——TRANS 通道
    /// inherit→10px 块 from=20px 期望实证（interpolation-testcommon gCS 读父元素）。
    #[test]
    fn test_rule_inset_longhand_explicit_inherit() {
        use zero_css_parser::values::RuleInsetComponent;
        let mut parent = ComputedStyle::default();
        parent.column_rule_inset_cap_start = RuleInsetComponent::Length(LengthValue::Px(20.0));
        parent.row_rule_inset_junction_end = RuleInsetComponent::Length(LengthValue::Percentage(35.0));

        let mut child = ComputedStyle::default();
        assert!(inherit_property(&parent, &mut child, "column-rule-inset-cap-start"));
        assert_eq!(
            child.column_rule_inset_cap_start,
            RuleInsetComponent::Length(LengthValue::Px(20.0))
        );
        assert!(inherit_property(&parent, &mut child, "row-rule-inset-junction-end"));
        assert_eq!(
            child.row_rule_inset_junction_end,
            RuleInsetComponent::Length(LengthValue::Percentage(35.0))
        );

        // 未设槽保持自身值不串位（其余 6 槽不随单槽继承污染）。
        assert_eq!(
            child.column_rule_inset_junction_start,
            ComputedStyle::default().column_rule_inset_junction_start
        );
    }

    /// wptfyi-css 刀 E 钉：「rule-inset」简写全值复位臂（apply_initial_value 内）
    /// per-slot 默认——junction 槽复位 0%（不是 cap 默认 0px 污染），cap 槽复位 0px。
    #[test]
    fn test_rule_inset_shorthand_reset_per_slot_defaults() {
        use zero_css_parser::values::RuleInsetComponent;
        let mut style = ComputedStyle::default();
        style.column_rule_inset_cap_start = RuleInsetComponent::Length(LengthValue::Px(9.0));
        style.column_rule_inset_junction_start = RuleInsetComponent::Length(LengthValue::Percentage(12.0));
        assert!(apply_initial_value(&mut style, "rule-inset"));
        assert_eq!(
            style.column_rule_inset_cap_start,
            RuleInsetComponent::Length(LengthValue::Px(0.0))
        );
        assert_eq!(
            style.column_rule_inset_junction_start,
            RuleInsetComponent::Length(LengthValue::Percentage(0.0)),
            "junction 复位取自身默认 0%（WPT junction oracle）"
        );
    }

    /// k318/R5992 钉：显式 `inline-size:unset`（winner=Some 关键字形）与物理
    /// `width:100px` 同槽竞争按 CascadeOrder 裁决——物理 order 更高时关键字声明
    /// 被淘汰（css-cascade-4 §overlapping-aliases）。旧码关键字臂即时 apply 按胜者
    /// map 实例迭代序覆写＝per-render 硬币（k317 rl003 同族；本测试直驱 inheritance
    /// 层，绕过 cascade 的 R5991 winner.is_none() skip 臂）。
    #[test]
    fn test_k318_explicit_logical_unset_loses_to_higher_order_physical() {
        use crate::cascade::Origin;
        let mut cascaded = HashMap::new();
        cascaded.insert("width".to_string(), "100px".to_string());
        cascaded.insert("inline-size".to_string(), "unset".to_string());
        let mut orders = HashMap::new();
        orders.insert(
            "width".to_string(),
            CascadeOrder::new(Origin::Author, None, (0, 0, 0), 2, false),
        );
        orders.insert(
            "inline-size".to_string(),
            CascadeOrder::new(Origin::Author, None, (0, 0, 0), 1, false),
        );
        let style = compute_inherited_style_with_quirks(
            None,
            &cascaded,
            &orders,
            QuirksMode::NoQuirks,
            false,
            false,
            None,
            None,
            &HashMap::new(),
        );
        assert_eq!(style.width, LengthValue::Px(100.0), "物理胜者存活，逻辑关键字淘汰");
    }

    /// k318/R5992 钉（反向）：`inline-size:unset` 声明更晚（order 更高）→ 关键字
    /// 胜出，width 落 initial(auto)。旧码同为迭代序掷币。
    #[test]
    fn test_k318_explicit_logical_unset_beats_lower_order_physical() {
        use crate::cascade::Origin;
        let mut cascaded = HashMap::new();
        cascaded.insert("width".to_string(), "100px".to_string());
        cascaded.insert("inline-size".to_string(), "unset".to_string());
        let mut orders = HashMap::new();
        orders.insert(
            "width".to_string(),
            CascadeOrder::new(Origin::Author, None, (0, 0, 0), 1, false),
        );
        orders.insert(
            "inline-size".to_string(),
            CascadeOrder::new(Origin::Author, None, (0, 0, 0), 2, false),
        );
        let style = compute_inherited_style_with_quirks(
            None,
            &cascaded,
            &orders,
            QuirksMode::NoQuirks,
            false,
            false,
            None,
            None,
            &HashMap::new(),
        );
        assert_eq!(style.width, LengthValue::Auto, "后声明逻辑关键字胜＝规范");
    }

    /// k318/R5992 零漂钉：无物理竞争者时 `inline-size:unset` 仍复位 width＝auto
    /// （延迟化不改变 lone 关键字语义；compute_inherited_style 空 orders 形）。
    #[test]
    fn test_k318_logical_unset_without_competitor_resets_width() {
        let mut cascaded = HashMap::new();
        cascaded.insert("inline-size".to_string(), "unset".to_string());
        let style = compute_inherited_style(None, &cascaded);
        assert_eq!(style.width, LengthValue::Auto);
    }

    /// k318/R5992 钉（Inherit 臂同构延迟）：父 width 200px，子
    /// `{ width: 100px; inline-size: inherit }`（inherit 声明更晚）→ 子 width＝200px。
    /// 旧码 inherit 臂即时按迭代序与 width Concrete 互相覆写＝同一枚硬币。
    #[test]
    fn test_k318_logical_inherit_deferred_wins_by_cascade_order() {
        use crate::cascade::Origin;
        let mut parent = ComputedStyle::default();
        parent.width = LengthValue::Px(200.0);
        let mut cascaded = HashMap::new();
        cascaded.insert("width".to_string(), "100px".to_string());
        cascaded.insert("inline-size".to_string(), "inherit".to_string());
        let mut orders = HashMap::new();
        orders.insert(
            "width".to_string(),
            CascadeOrder::new(Origin::Author, None, (0, 0, 0), 1, false),
        );
        orders.insert(
            "inline-size".to_string(),
            CascadeOrder::new(Origin::Author, None, (0, 0, 0), 2, false),
        );
        let style = compute_inherited_style_with_quirks(
            Some(&parent),
            &cascaded,
            &orders,
            QuirksMode::NoQuirks,
            false,
            false,
            None,
            None,
            &HashMap::new(),
        );
        assert_eq!(style.width, LengthValue::Px(200.0), "后声明 inherit 胜＝规范");
    }

    /// k319（R5993）钉 1：物理键裸 `revert` 的 UA 段回退——author `margin-top: revert`
    /// 胜者回退到 UA origin 段的 `margin-block-start: 0.67em`（htb 默认 wm 同槽映射
    /// margin-top），css-cascade-4 #default（revert-val-005 physical 子测试形）。
    #[test]
    fn test_k319_physical_revert_falls_back_to_ua_slot_mapped_value() {
        use crate::cascade::Origin;
        let mut cascaded = HashMap::new();
        cascaded.insert("margin-top".to_string(), "revert".to_string());
        let mut orders = HashMap::new();
        orders.insert(
            "margin-top".to_string(),
            CascadeOrder::new(Origin::Author, None, (0, 0, 0), 1, false),
        );
        let ua_segment = vec![(
            "margin-block-start".to_string(),
            "0.67em".to_string(),
            CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, false),
        )];
        let style = compute_inherited_style_with_quirks(
            None,
            &cascaded,
            &orders,
            QuirksMode::NoQuirks,
            false,
            false,
            None,
            Some(&ua_segment),
            &HashMap::new(),
        );
        // margin apply 臂保留 em 原形（layout 期按最终 font-size 解析＝引擎合同；
        // 真页 h1 2em=32px 基准 gCS 面 21.44px）。槽位字段被 fallback 写入（默认
        // Px(0) → Em(0.67)）即证 UA 回退值落物理槽。
        assert_eq!(
            style.margin_top,
            LengthValue::Em(0.67),
            "author revert 回退 UA 槽位值 0.67em（em 惰性解析原形）"
        );
    }

    /// k319（R5993）钉 2：逻辑键裸 `revert` 的 UA 段回退＋side 族关键字落物理槽
    /// ——`margin-block-start: revert` 胜者经逻辑→物理槽映射取 UA 同槽值并落
    /// margin-top（revert-val-005 logical 子测试形）。
    #[test]
    fn test_k319_logical_revert_fallback_lands_in_physical_slot() {
        use crate::cascade::Origin;
        let mut cascaded = HashMap::new();
        cascaded.insert("margin-block-start".to_string(), "revert".to_string());
        let mut orders = HashMap::new();
        orders.insert(
            "margin-block-start".to_string(),
            CascadeOrder::new(Origin::Author, None, (0, 0, 0), 1, false),
        );
        let ua_segment = vec![(
            "margin-block-start".to_string(),
            "0.67em".to_string(),
            CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, false),
        )];
        let style = compute_inherited_style_with_quirks(
            None,
            &cascaded,
            &orders,
            QuirksMode::NoQuirks,
            false,
            false,
            None,
            Some(&ua_segment),
            &HashMap::new(),
        );
        assert_eq!(
            style.margin_top,
            LengthValue::Em(0.67),
            "逻辑 revert 落物理槽 margin-top"
        );
    }

    /// k319（R5993）钉 3：side 族关键字落槽修复——`margin-inline-start: unset`
    /// 胜者（order 高于物理前值）落物理槽 initial（0px），修复前逻辑名直落
    /// apply_initial_value no-op＝槽位残留 7px。
    #[test]
    fn test_k319_side_family_keyword_keyword_lands_in_physical_slot() {
        use crate::cascade::Origin;
        let mut cascaded = HashMap::new();
        cascaded.insert("margin-left".to_string(), "7px".to_string());
        cascaded.insert("margin-inline-start".to_string(), "unset".to_string());
        let mut orders = HashMap::new();
        orders.insert(
            "margin-left".to_string(),
            CascadeOrder::new(Origin::Author, None, (0, 0, 0), 0, false),
        );
        orders.insert(
            "margin-inline-start".to_string(),
            CascadeOrder::new(Origin::Author, None, (0, 0, 0), 1, false),
        );
        let style = compute_inherited_style_with_quirks(
            None,
            &cascaded,
            &orders,
            QuirksMode::NoQuirks,
            false,
            false,
            None,
            None,
            &HashMap::new(),
        );
        assert_eq!(style.margin_left, LengthValue::Px(0.0), "逻辑 unset 落物理槽 initial");
    }

    /// k319（R5993）钉 4：UA 段无同槽候选的物理 revert 回落既有 unset 语义
    /// （margin 非继承 → initial 0px）——零漂钉（None 段同路径）。
    #[test]
    fn test_k319_revert_without_ua_candidate_keeps_unset_semantics() {
        use crate::cascade::Origin;
        let mut cascaded = HashMap::new();
        cascaded.insert("margin-top".to_string(), "revert".to_string());
        let mut orders = HashMap::new();
        orders.insert(
            "margin-top".to_string(),
            CascadeOrder::new(Origin::Author, None, (0, 0, 0), 1, false),
        );
        let style = compute_inherited_style_with_quirks(
            None,
            &cascaded,
            &orders,
            QuirksMode::NoQuirks,
            false,
            false,
            None,
            None,
            &HashMap::new(),
        );
        assert_eq!(style.margin_top, LengthValue::Px(0.0), "无 UA 段＝既有 unset 语义");
    }

    // ── k320/R6910：关键帧 revert 端点 UA origin 槽位值解析 ──

    /// k320 钉 1：h1 全管线 compute 物化 ua_revert_values（UA 段原文对随计算样式
    /// 下发；div 零 UA 段恒 None）。
    #[test]
    fn test_k320_ua_revert_values_materialized_for_h1() {
        use crate::StyleSystem;
        use zero_dom::{Document, NodeId};
        let mut doc = Document::new();
        let root = doc.root();
        let html = doc.create_element("html");
        doc.append_child(root, html).unwrap();
        let body = doc.create_element("body");
        doc.append_child(html, body).unwrap();
        let h1 = doc.create_element("h1");
        doc.append_child(body, h1).unwrap();
        let div = doc.create_element("mywidget");
        doc.append_child(body, div).unwrap();
        let mut sys = StyleSystem::new();
        let h1_style = sys.compute_element_style(&doc, h1, &[], None);
        let ua = h1_style.ua_revert_values.as_ref().expect("h1 UA 段应物化");
        assert!(
            ua.iter().any(|(n, v)| n == "margin-block-start" && v == "0.67em"),
            "h1 UA 段含 margin-block-start 0.67em"
        );
        assert!(
            ua.iter().any(|(n, v)| n == "font-size" && v == "2em"),
            "h1 UA 段含 font-size 2em"
        );
        let div_style = sys.compute_element_style(&doc, div, &[], None);
        assert!(div_style.ua_revert_values.is_none(), "零 UA 段自定义 tag 恒 None");
    }

    /// k320 钉 2：em 端点按元素终态 font-size 基准 px 化（h1 font-size 32px →
    /// margin-top 槽 0.67em = 21.44px）。
    #[test]
    fn test_k320_ua_revert_endpoint_em_resolves_px() {
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Px(32.0);
        style.ua_revert_values = Some(std::sync::Arc::new(vec![(
            "margin-block-start".to_string(),
            "0.67em".to_string(),
        )]));
        let resolved = ua_revert_endpoint_value(&style, "margin-top").expect("em 端点应解析");
        let px = resolved.strip_suffix("px").and_then(|s| s.parse::<f64>().ok()).unwrap();
        assert!((px - 21.44).abs() < 1e-9, "0.67em × 32px = 21.44px，got {resolved}");
    }

    /// k320 钉 3：margin 简写键单值形展开四物理边（body `margin: 8px`）。
    #[test]
    fn test_k320_ua_revert_endpoint_shorthand_margin_expands() {
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Px(16.0);
        style.ua_revert_values = Some(std::sync::Arc::new(vec![("margin".to_string(), "8px".to_string())]));
        for side in ["margin-top", "margin-right", "margin-bottom", "margin-left"] {
            assert_eq!(
                ua_revert_endpoint_value(&style, side).as_deref(),
                Some("8px"),
                "简写展开 {side}"
            );
        }
    }

    /// k320 钉 4：非长度域（font-weight bold）与 css-wide 关键字候选 → None
    /// ＝既有离散回退保持（FIXME(revert-keyframe-custom) 余项同路径）。
    #[test]
    fn test_k320_ua_revert_endpoint_non_length_returns_none() {
        let mut style = ComputedStyle::default();
        style.font_size = LengthValue::Px(16.0);
        style.ua_revert_values = Some(std::sync::Arc::new(vec![
            ("font-weight".to_string(), "bold".to_string()),
            ("display".to_string(), "inherit".to_string()),
        ]));
        assert_eq!(ua_revert_endpoint_value(&style, "font-weight"), None, "非长度域 None");
        assert_eq!(ua_revert_endpoint_value(&style, "display"), None, "css-wide 候选剔除");
        assert_eq!(ua_revert_endpoint_value(&style, "opacity"), None, "UA 段无该槽 None");
    }

    /// k319（R5993）钉 5：side 族 inherit 关键字落物理槽——`margin-inline-start:
    /// inherit` 拷父 margin-left（修复前逻辑名直落 no-op＝槽位残留 7px）。
    #[test]
    fn test_k319_side_family_inherit_keyword_lands_in_physical_slot() {
        use crate::cascade::Origin;
        let mut parent = ComputedStyle::default();
        parent.margin_left = LengthValue::Px(5.0);
        let mut cascaded = HashMap::new();
        cascaded.insert("margin-left".to_string(), "7px".to_string());
        cascaded.insert("margin-inline-start".to_string(), "inherit".to_string());
        let mut orders = HashMap::new();
        orders.insert(
            "margin-left".to_string(),
            CascadeOrder::new(Origin::Author, None, (0, 0, 0), 0, false),
        );
        orders.insert(
            "margin-inline-start".to_string(),
            CascadeOrder::new(Origin::Author, None, (0, 0, 0), 1, false),
        );
        let style = compute_inherited_style_with_quirks(
            Some(&parent),
            &cascaded,
            &orders,
            QuirksMode::NoQuirks,
            false,
            false,
            None,
            None,
            &HashMap::new(),
        );
        assert_eq!(style.margin_left, LengthValue::Px(5.0), "逻辑 inherit 落物理槽拷父值");
    }

    /// k319/R5993 钉：槽位级 revert 撤除豁免——author `margin: 0px`（物理
    /// margin-top，Author pos1）与同槽逻辑键 `margin-block-start` 的 UA 截止产物
    /// （R5189 slow path 截止产物，UA order）竞争：触发 revert 的 author 声明
    /// order（pos2）高于物理胜者 → author origin 该槽位已被 revert 撤除重级联
    /// （css-cascade-4 #default 槽位级语义）→ UA 0.67em 落 margin-top 槽。
    /// 修复前物理 Author order 淘汰 UA order ＝ 0px（revert-val-005 logical 残红
    /// 根因）。真实页形：cascaded 值均为 Concrete（revert 文本已截止消解），
    /// ua_fallback_segment None——豁免只依赖 revert_won 旁表。
    #[test]
    fn test_k319_slot_level_revert_removal_lets_ua_cutoff_product_land() {
        use crate::cascade::Origin;
        let mut cascaded = HashMap::new();
        cascaded.insert("margin-top".to_string(), "0px".to_string());
        cascaded.insert("margin-block-start".to_string(), "0.67em".to_string());
        let mut orders = HashMap::new();
        orders.insert(
            "margin-top".to_string(),
            CascadeOrder::new(Origin::Author, None, (0, 0, 0), 1, false),
        );
        orders.insert(
            "margin-block-start".to_string(),
            CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 1, false),
        );
        let mut revert_won = HashMap::new();
        revert_won.insert(
            "margin-block-start".to_string(),
            CascadeOrder::new(Origin::Author, None, (0, 0, 0), 2, false),
        );
        let style = compute_inherited_style_with_quirks(
            None,
            &cascaded,
            &orders,
            QuirksMode::NoQuirks,
            false,
            false,
            None,
            None,
            &revert_won,
        );
        assert_eq!(
            style.margin_top,
            LengthValue::Em(0.67),
            "槽位级 revert 撤除＝UA 截止产物落 margin-top 槽（非物理 0px）"
        );
    }
}
