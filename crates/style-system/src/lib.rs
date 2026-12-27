//! # zero-style-system
//!
//! 自建样式系统 — 级联、继承、初始值、计算值。
//!
//! 与 DOM 集成，为 DOM 节点计算样式。
//!
//! ## 核心模块
//!
//! - [`property`] — 属性定义和 `ComputedStyle` 结构体
//! - [`cascade`] — CSS 级联算法
//! - [`inheritance`] — 属性继承
//! - [`computed`] — 计算值生成（相对单位转换）
//! - [`matcher`] — 选择器匹配
//! - [`shorthand`] — CSS 简写属性展开

#![warn(missing_docs)]
#![cfg_attr(test, allow(unused_imports))]
#![cfg_attr(test, allow(unused_variables))]
#![cfg_attr(test, allow(dead_code))]
#![allow(clippy::field_reassign_with_default)]
#![allow(clippy::type_complexity)]
#![allow(clippy::collapsible_if)]
#![allow(clippy::assertions_on_constants)]
#![allow(clippy::unnecessary_get_then_check)]

pub mod cascade;
pub mod computed;
mod custom_function;
mod env_cache;
mod font_feature_values;
mod if_function;
pub mod inheritance;
pub mod matcher;
pub mod probe;
pub mod property;
pub mod shorthand;
pub mod zoom;

/// R4264：进程级「存在 scroll 伪样式」快照（单调置真）——style 相位任何
/// scroll-marker-group / scroll-button 伪样式存储即置位；layout 提取的兄弟
/// 合成 pass 据此整体跳过（无此类规则的页面合成扫描零成本，bench-gate
/// wide_tree_500_children 实证 +51% 为逐子 styles 查表成本）。
pub static SCROLL_PSEUDO_PRESENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub use cascade::*;
pub use computed::*;
pub use inheritance::*;
pub use matcher::*;
pub use property::*;
pub use shorthand::*;

use custom_function::{DashOutcome, collect_custom_functions, has_dashed_function_call, substitute_dashed_functions};
use font_feature_values::{FontFeatureValuesRegistry, collect_font_feature_values, resolve_font_variant_alternates};
use std::collections::HashMap;
use zero_css_parser::media_query::{MediaType, PrefersColorSchemeValue};
use zero_css_parser::{FunctionRule, Stylesheet};
use zero_dom::{Document, NodeId, NodeKind, QuirksMode};

/// s168（html-semantics M2）：shadow 树作者级联作用域——一个 shadow root 的样式表
/// 集（CSS Scoping：shadow 树的作者级联源 = 其树内 link/style 引入的表，树序；
/// 与文档表互不可见）。经 [`StyleSystem::compute_styles_with_shadow`] 进入走查。
pub struct ShadowScopeStylesheets {
    /// shadow root 节点。
    pub root: NodeId,
    /// 本树样式表（树序）。
    pub sheets: Vec<Stylesheet>,
}

// cfg(test) 钉面观测：`:has()` 空代跳过发生计数（t-g2b 返修 fix-E）。thread_local
// 与 `Document` 的单线程使用语义对齐，测试线程天然隔离；消费方
// [`read_has_empty_gen_skips`]。
#[cfg(test)]
thread_local! {
    static HAS_EMPTY_GEN_SKIPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// 读 [`HAS_EMPTY_GEN_SKIPS`] 当前值（cfg(test) 钉面）。
#[cfg(test)]
pub(crate) fn read_has_empty_gen_skips() -> u64 {
    HAS_EMPTY_GEN_SKIPS.with(|c| c.get())
}

/// s168：走查期作用域视图——scopes 与预建索引的并行表 + 空表兜底（无记录
/// shadow root = UA + host 继承）。生命周期：一次 compute 调用内。
struct ShadowScopeView<'a> {
    scopes: &'a [ShadowScopeStylesheets],
    indexes: &'a [matcher::StylesheetIndex],
    empty_index: &'a matcher::StylesheetIndex,
    /// 文档表级联源（k133：`::part` 段文档表通道——css-shadow-1 §5.4 判据形
    /// `my-element::part(x)`/裸 `::part(x)` 规则在文档表；增量路径恒空视图）。
    doc_sheets: &'a [Stylesheet],
    doc_index: &'a matcher::StylesheetIndex,
}

impl ShadowScopeView<'_> {
    /// shadow root 的级联源 `(sheets, index)`；无记录 → 空表兜底。
    fn for_root(&self, root: NodeId) -> (&[Stylesheet], &matcher::StylesheetIndex) {
        match self.scopes.iter().position(|s| s.root == root) {
            Some(i) => (&self.scopes[i].sheets, &self.indexes[i]),
            None => (&[], self.empty_index),
        }
    }

    /// 文档表的级联源 `(sheets, index)`（part 段文档表通道专用）。
    fn for_document(&self) -> (&[Stylesheet], &matcher::StylesheetIndex) {
        (self.doc_sheets, self.doc_index)
    }
}

/// 返回 HTML 元素的 UA 默认 display 值。
///
/// 根据 HTML 规范，不同元素有不同的默认 display 类型。
/// 未列出的元素默认为 CSS 初始值 `inline`。
pub fn ua_default_display(tag: &str) -> Option<DisplayValue> {
    // R1679：option/optgroup 抑制（select 渲染切片，≡ R1675 datalist/source/track 谱系）。
    // ZW 无 select popup shadow tree，option/optgroup 默认 inline 会把所有 option 文本串联显示
    // 在 select 按钮内（chromium 只显示 selected option 标签，其余进 popup）。display:none 使
    // option 不生成盒，并让 has_direct_paintable_text 对 select 返回 false（paint_text 跳过），
    // 由 paint_select_value（controls.rs）绘 selected option 文本。select 失去内容测宽后由
    // select 固有宽（见 collect UA 宽）兜底，避免 R1659 width 回归。
    // kill-switch `ZW_SELECT_SUPPRESS_OPTIONS=0` 关闭（default-on）。
    if crate::env_cache::default_on("ZW_SELECT_SUPPRESS_OPTIONS")
        && (tag.eq_ignore_ascii_case("option") || tag.eq_ignore_ascii_case("optgroup"))
    {
        return Some(DisplayValue::None);
    }
    Some(match tag {
        // slice25-D4 双面裁决（t-fup-s24-flip-red）：li → list-item（HTML 渲染规范 UA sheet
        // `li { display: list-item; }`——https://html.spec.whatwg.org/multipage/rendering.html#the-css-user-agent-style-sheet-and-presentational-hints
        // ；JS 回落面 part01 `_zwUaDisplay` slice25 已同值，s161 handle 通道使 host 面
        // 直接可见故两面必须同值）。ZW 布局把 ListItem 归块流盒域（sizing.rs/postprocess.rs
        // 与 Block 同域 taffy Block 语义），marker 门控 tree.rs `ListItem||is_html_list_item`
        // 或臂与 paint_list_marker（tag 键）行为不变——翻转零布局差，CSSOM 计算值归位。
        "li" => DisplayValue::ListItem,
        // canvas → inline：replaced 元素不在 UA sheet display 集，回落 display 初始值
        // 'inline'（同上 spec 链接；Chromium gCS(canvas).display='inline'）。块容器内
        // replaced-inline 由 collect_items R3987 `is_replaced_inline` 原子 inline +
        // R57 attr 尺寸回退承接，布局不塌缩（svg 为 driving 已在案）。
        "canvas" => DisplayValue::Inline,
        // 块级元素（对齐 HTML Living Standard UA 样式表的 display:block 列表）
        "html" | "address" | "article" | "aside" | "blockquote" | "body" | "center" | "dd" | "details" | "dir"
        | "div" | "dl" | "dt" | "fieldset" | "figcaption" | "figure" | "footer" | "form" | "h1" | "h2" | "h3"
        | "h4" | "h5" | "h6" | "header" | "hgroup" | "hr" | "legend" | "listing" | "main" | "menu" | "nav" | "ol"
        | "p" | "plaintext" | "pre" | "search" | "section" | "summary" | "ul" | "xmp" => DisplayValue::Block,

        // 表格元素
        "table" => DisplayValue::Table,
        "thead" => DisplayValue::TableHeaderGroup,
        "tbody" => DisplayValue::TableRowGroup,
        "tfoot" => DisplayValue::TableFooterGroup,
        "tr" => DisplayValue::TableRow,
        "td" | "th" => DisplayValue::TableCell,
        "caption" => DisplayValue::TableCaption,
        "col" => DisplayValue::TableColumn,
        "colgroup" => DisplayValue::TableColumnGroup,

        // 内联块级元素（表单控件组——UA sheet 15.4 控件默认 inline-block，Chromium gCS
        // input/button/select/textarea 同值）。replaced 非控件族 img/video/audio/iframe/
        // embed/object 的 spec 值同为 inline（UA sheet 无 display 规则），ZW 暂归本组作
        // 内在尺寸布局近似——族级两面裁决不在本切片（t-fup-s24-flip-red 只裁 canvas/li
        // 两面可见分叉），留待后续任务同规翻转。
        "img" | "video" | "audio" | "iframe" | "embed" | "object" | "input" | "button" | "select" | "textarea"
        | "keygen" | "progress" | "meter" => DisplayValue::InlineBlock,

        // display:none
        // R1669：+ `area`（image map 区域，HTML 渲染规范 area{display:none}——仅定义可点击区不渲染盒）
        //   + `frame`（frameset 子元素，是 nested browsing context 非普通 CSS 盒；ZW 未实现 frameset
        //   帧模式网格渲染，display:none 避免把 frame 渲成 6×24.6 断盒，见 legacy-html fixture 46）。
        // R1675：+ `datalist`（自动补全建议容器，HTML 渲染规范 datalist{display:none}——其 option 仅作
        //   input 建议不渲染；ZW 误把 option 文本当 inline 渲染）+ `source`/`track`（media 子元素，
        //   分别提供 src / 文本轨道，自身无盒——ZW 误渲成 6×24.6 断盒致 video collapsed-container）。
        // R1676：+ `rp`（ruby 括号 fallback，ruby-capable UA 应 rp{display:none}——"("/")" 仅在不支持
        //   ruby 的 UA 显示；ZW 误把括号当 inline 渲染，见 legacy-html fixture 48）。
        "script" | "style" | "link" | "meta" | "head" | "title" | "base" | "basefont" | "bgsound" | "noframes"
        | "noembed" | "param" | "noscript" | "template" | "dialog" | "area" | "frame" | "datalist" | "source"
        | "track" | "rp" => DisplayValue::None,
        // R1688（ruby Slice 1 探针）：rt/rtc → display:none（kill rt 垂直堆叠盒 + rt 文本出父 IFC）。
        // ruby base 文本经 collect_text_excluding 收集进父 IFC（owner=ruby），R1022 overlay 据此绘
        // segment annotation。env `ZW_RUBY_RT_NONE=0` 关闭（A/B 探针，default-on 试）。
        "rt" | "rtc" if crate::env_cache::default_on("ZW_RUBY_RT_NONE") => DisplayValue::None,

        // 内联元素 — 无需覆盖（CSS 初始值即为 inline）
        _ => return None,
    })
}

/// s428：element 的 select 祖先是否 listbox 形态（`multiple` 在场，或 `size`
/// 属性解析值大于 1；HTML 渲染规范
/// <https://html.spec.whatwg.org/multipage/rendering.html#the-select-element-2>，
/// size 非法/缺席按默认 1 计）。style-system 不能反向依赖 layout-engine——谓词与
/// layout 侧 tree.rs `select_is_listbox_form` 同判据本地副本；gate 由调用方承担。
/// driving: WPT select-listbox-touch.optional / select-multiple-resize（s388 判例①面）。
/// select 元素本体是否 listbox 形态（判据同 [`select_ancestor_is_listbox_form`]，
/// 主体即 select 而非其后代）。k509：picker 盒仅 dropdown box select 存在（box
/// type 随 size/multiple 属性），listbox select 不参与 `::picker(select)` 伪元素
/// 槽计算。driving: WPT select-picker-pseudo-box-type。
fn select_is_listbox_form(doc: &Document, select: NodeId) -> bool {
    if doc.get_attribute(select, "multiple").is_some() {
        return true;
    }
    doc.get_attribute(select, "size")
        .and_then(|v| v.trim().parse::<u32>().ok())
        .is_some_and(|size| size > 1)
}

fn select_ancestor_is_listbox_form(doc: &Document, element: NodeId) -> bool {
    let mut cur = doc.parent_node(element);
    while let Some(pid) = cur {
        if doc
            .get(pid)
            .is_some_and(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("select")))
        {
            return select_is_listbox_form(doc, pid);
        }
        cur = doc.parent_node(pid);
    }
    false
}

/// 刀k509：element 祖先链上最近 select 的 picker 是否开启（customizable select
/// picker 弹层内容可见性面——checkVisibility 断言 select-pseudo-open-display/-size/
/// -move-remove「The picker should still be showing」）。注入通道同 `:open` 判定
///（`Document::is_select_picker_open`，gCS 代际槽 `apply_runner_select_open_state`
/// 逐代注入）。遍历形态镜像 [`select_ancestor_is_listbox_form`]。
fn select_ancestor_picker_open(doc: &Document, element: NodeId) -> bool {
    let mut cur = doc.parent_node(element);
    while let Some(pid) = cur {
        if doc
            .get(pid)
            .is_some_and(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("select")))
        {
            return doc.is_select_picker_open(pid);
        }
        cur = doc.parent_node(pid);
    }
    false
}

/// 刀k217（wptfyi-html）：menuitem 是否处于 showing menulist（implicit popover 开态）
/// 内——遍历祖先链取最近 menulist（遍历形态镜像 `select_ancestor_is_listbox_form`）。
/// 仅供下方 menuitem UA display 臂判定（Chromium menu UA sheet menuitem 纵向堆叠仅
/// 菜单开态形态面；menubar/submenu 系 item 不在注入面）。引擎侧 showing 判定与
/// menulist 臂同源（`Document::is_popover_showing`，k215 通道）。
/// https://open-ui.org/components/menu.explainer
fn menuitem_in_showing_menulist(doc: &Document, element: NodeId) -> bool {
    let mut cur = doc.parent_node(element);
    while let Some(pid) = cur {
        if doc
            .get(pid)
            .is_some_and(|n| matches!(&n.kind, NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("menulist")))
        {
            return doc.is_popover_showing(pid);
        }
        cur = doc.parent_node(pid);
    }
    false
}

/// 刀k457（wptfyi-html rendering lists 簇）：`element` 祖先链上命中 `names`
/// 集合的元素个数（不计自身）。UA lists 块嵌套语义用——margin-block 0 规则
/// `:is(dir,dl,menu,ol,ul) :is(dir,dl,menu,ol,ul)` 与 list-style-type 嵌套层级
/// `disc→circle→square` 的后代选择器按「任意祖先命中」计数（后代组合子不要求
/// 邻接，两层规则 ＝ 深度 ≥1，三层规则 ＝ 深度 ≥2）。
/// <https://html.spec.whatwg.org/multipage/rendering.html#lists>
fn ancestor_tag_depth(doc: &Document, element: NodeId, names: &[&str]) -> usize {
    let mut depth = 0;
    let mut cur = doc.parent_node(element);
    while let Some(pid) = cur {
        if doc.get(pid).is_some_and(
            |n| matches!(&n.kind, NodeKind::Element(e) if names.iter().any(|t| e.local_name().eq_ignore_ascii_case(t))),
        ) {
            depth += 1;
        }
        cur = doc.parent_node(pid);
    }
    depth
}

/// R2856：`<q>` 元素 `quotes: auto` 时按内容语言解析的默认引号对表（CSS Generated
/// Content §4.2 + CLDR typographical 引号数据）。
///
/// 每条目为引号对列表（primary + 可选 nested）；`<q>` 嵌套取 `pairs[min(depth, len-1)]`。
/// 仅收录 quotes-034 所测语言 + 英语 root；其他语言按 CLDR 增补须附 driving test，避免
/// 引入未验证数据。driving: WPT css-content quotes-034。
fn lang_quote_table(lang: &str) -> Option<&'static [(&'static str, &'static str)]> {
    // 每条目：[primary open/close, nested open/close（可省，省则嵌套复用 primary）]
    let pairs: &'static [(&'static str, &'static str)] = match lang {
        "en" => &[("\u{201C}", "\u{201D}"), ("\u{2018}", "\u{2019}")], // " " / ' '
        "fr" => &[("\u{00AB}", "\u{00BB}"), ("\u{2039}", "\u{203A}")], // « » / ‹ ›
        "de" => &[("\u{201E}", "\u{201C}"), ("\u{201A}", "\u{2018}")], // „ " / ‚ '
        "fi" => &[("\u{201D}", "\u{201D}")],                           // "
        "he" => &[("\u{201D}", "\u{201D}")],                           // "
        "ja" => &[("\u{300C}", "\u{300D}"), ("\u{300E}", "\u{300F}")], // 「 」 / 『 』
        // R5146（CSS Content 3 §quotes-default）：zh-Hant 用角引号，与 ja 同形；
        // zh/zh-Hans 惯用弯引号（WPT quotes-025/026/027 实证）。「zh-hans」经 BCP 47
        // 前缀 fallback 落到「zh」，无需单列。
        "zh" => &[("\u{201C}", "\u{201D}"), ("\u{2018}", "\u{2019}")], // " " / ' '
        "zh-hant" => &[("\u{300C}", "\u{300D}"), ("\u{300E}", "\u{300F}")], // 「 」 / 『 』
        _ => return None,
    };
    Some(pairs)
}

/// R2856：BCP 47 区域 fallback 解析语言默认引号对——从最长前缀（含 region/script）逐级
/// 缩短匹配（`fr-FR` → `fr` → root）。返未收录语言的 `None`（调用方回落英语 root）。
fn lang_quote_pairs(lang: &str) -> Option<&'static [(&'static str, &'static str)]> {
    let lower = lang.to_ascii_lowercase();
    let tags: Vec<&str> = lower.split('-').collect();
    for end in (1..=tags.len()).rev() {
        let key = tags[..end].join("-");
        if let Some(pairs) = lang_quote_table(&key) {
            return Some(pairs);
        }
    }
    None
}

/// R2856：`<q>` 元素 `quotes: auto` 的默认引号对——按内容语言（区域 fallback）解析，
/// 未收录语言回落英语 root（depth 0 “ ”，depth 1+ ‘ ’）。
fn q_default_quote_pair(lang: Option<&str>, depth: usize) -> (String, String) {
    if let Some(l) = lang.filter(|s| !s.is_empty())
        && let Some(pairs) = lang_quote_pairs(l)
    {
        let idx = depth.min(pairs.len() - 1);
        return (pairs[idx].0.to_string(), pairs[idx].1.to_string());
    }
    // 英语 root 兜底（depth 0 双引号 / depth 1+ 单引号）。
    if depth == 0 {
        ("\u{201C}".to_string(), "\u{201D}".to_string())
    } else {
        ("\u{2018}".to_string(), "\u{2019}".to_string())
    }
}

/// R2856：沿 DOM 祖先链解析元素的有效内容语言（`xml:lang` 优先于 `lang`，XML 规范；
/// 最近的祖先属性胜出，与 `:lang()` 选择器语义一致）。空属性终止继承（HTML：空 lang =
/// 无语言）。k38363-B 起 layout-engine 消费同款通道（line-break PO/CPM/PR 禁断的
/// CJ 语言门，容器级）。
pub fn effective_lang(doc: &Document, mut node: NodeId) -> Option<String> {
    loop {
        if let Some(lang) = doc
            .get_attribute(node, "xml:lang")
            .or_else(|| doc.get_attribute(node, "lang"))
        {
            return if lang.is_empty() { None } else { Some(lang) };
        }
        node = match doc.parent_node(node) {
            Some(p) => p,
            None => break,
        };
    }
    None
}

/// R2246：解析 `<q>` 元素在给定 `depth` 的开/闭引号字符串。
///
/// `depth` = 该 `<q>` 的 `<q>` 祖先数（CSS `open-quote` 深度；`<q>`-only 嵌套 ≡ 祖先数）。
/// `lang` = 元素有效内容语言（R2856：`quotes: auto` 兜底按语言解析，区域 fallback）。
/// `quotes` 属性优先：`Pairs` 取 `pairs[min(depth, len-1)]`（空 Pairs 回落默认）；
/// `Auto`/无声明 → [`q_default_quote_pair`]；`None` → 无引号（返回 `None`，`<q>` 不注入）。
/// driving: WPT css-content quotes-*（`<q>` 自动引号 + quotes-034 区域 fallback）。
pub fn resolve_q_quotes(quotes: &QuotesComputedValue, lang: Option<&str>, depth: usize) -> Option<(String, String)> {
    match quotes {
        QuotesComputedValue::None => None,
        QuotesComputedValue::Auto => Some(q_default_quote_pair(lang, depth)),
        QuotesComputedValue::Pairs(pairs) => {
            if pairs.is_empty() {
                Some(q_default_quote_pair(lang, depth))
            } else {
                let idx = depth.min(pairs.len() - 1);
                Some((pairs[idx].0.clone(), pairs[idx].1.clone()))
            }
        }
    }
}

/// R2246：统计节点的 `<q>` 祖先数（沿 DOM parent 链向上，含嵌套）。
///
/// 用于 `<q>` 自动引号的 depth（CSS open-quote 深度 = 当前打开的 `<q>` 祖先数）。
fn count_q_ancestors(doc: &Document, mut node: NodeId) -> usize {
    let mut count = 0usize;
    while let Some(parent) = doc.parent_node(node) {
        if let Some(pn) = doc.get(parent)
            && let NodeKind::Element(e) = &pn.kind
            && e.local_name().eq_ignore_ascii_case("q")
        {
            count += 1;
        }
        node = parent;
    }
    count
}

/// R1679：返回 `<option>` 的标签文本（HTML §4.10.10）。
///
/// `label` 属性非空时优先（trim 后），否则回落到 option 的 text content。
fn option_label(doc: &Document, id: NodeId) -> String {
    if let Some(l) = doc.get_attribute(id, "label") {
        let trimmed = l.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    doc.text_content(id).unwrap_or_default().trim().to_string()
}

/// R1679：计算 `<select>` 的固有宽度（px）= 最宽 option 标签宽 + 下拉 chrome。
///
/// 遍历 select 直接 option 子 + optgroup 内 option（HTML 允许两种嵌套）。字符宽近似
/// `CHAR_PX`（≡ R1659 input sizing，默认字体平均字符宽）。chrome = 下拉箭头 + padding/border
///（chromium ≈ 20px 箭头 + 4px ≈ 24px）。无 option 时回落 chrome 最小宽。
fn select_intrinsic_width(doc: &Document, select: NodeId) -> f32 {
    const CHAR_PX: f32 = 7.0;
    const CHROME: f32 = 24.0;
    let mut max_chars: usize = 0;
    for child in doc.child_nodes(select) {
        let Some(node) = doc.get(child) else { continue };
        let NodeKind::Element(e) = &node.kind else { continue };
        let name = e.local_name();
        if name.eq_ignore_ascii_case("option") {
            max_chars = max_chars.max(option_label(doc, child).chars().count());
        } else if name.eq_ignore_ascii_case("optgroup") {
            for gc in doc.child_nodes(child) {
                if let Some(gn) = doc.get(gc)
                    && let NodeKind::Element(ge) = &gn.kind
                    && ge.local_name().eq_ignore_ascii_case("option")
                {
                    max_chars = max_chars.max(option_label(doc, gc).chars().count());
                }
            }
        }
    }
    (max_chars as f32 * CHAR_PX + CHROME).max(CHROME)
}

fn parse_positive_finite_html_dimension_attr(value: &str) -> Option<f32> {
    // https://html.spec.whatwg.org/multipage/common-microsyntaxes.html#rules-for-parsing-non-negative-integers
    value.trim().parse::<f32>().ok().filter(|n| n.is_finite() && *n >= 1.0)
}

/// 增量样式通道的样式表派生分析缓存（规则分桶索引、@media 命中表、伪元素/缓存安全
/// 旗标、`@property`/`@font-feature-values`/`@function` 注册表）。键由调用方管理的
/// 失效序号 + stylesheets 切片地址/长度 + 上下文版本组成，样式表集合被重建或替换时
/// 调用方须调用 [`StyleSystem::invalidate_incremental_sheet_cache`]。
struct IncrementalSheetAnalysis {
    sheets_ptr: usize,
    sheets_len: usize,
    context_version: u64,
    serial: u64,
    has_has: bool,
    rule_index: matcher::StylesheetIndex,
    registered_properties: HashMap<String, RegisteredProperty>,
    font_feature_values: FontFeatureValuesRegistry,
    custom_functions: HashMap<String, FunctionRule>,
    has_pseudo_rules: bool,
    has_scroll_button_rules: bool,
    has_selection_rules: bool,
    has_first_letter_rules: bool,
    has_first_line_rules: bool,
    has_marker_rules: bool,
    other_pseudo_keys: Vec<Box<str>>,
    // FIXME(style-gate): 只写字段——判定已折入 `cache_safe`（1055/1516 局部量），
    // 结构体副无读者；peer lane 后续接线或删除，`expect` 在读取时自动失效提醒。
    #[expect(dead_code)]
    tree_counting_active: bool,
    #[expect(dead_code)]
    random_active: bool,
    /// 历史两态安全域派生值——键域判定已由 [`Self::style_key_mode`] 承接，本字段
    /// 仅留存于分析缓存条目形状（伴随条目守卫测试/未来 peer lane 消费），不再参与判定。
    #[expect(dead_code)]
    cache_safe: bool,
    /// S11 键域三态（perf-mem bilibili 装载轮放宽，见 [`StyleKeyCacheMode`]）。
    /// `cache_safe` = (mode != Off) 的派生保留值；`WithAttrs` 时增量递归携带
    /// [`Self::style_key_attr_names`]。
    style_key_mode: StyleKeyCacheMode,
    style_key_attr_names: std::collections::HashSet<String>,
    /// WithVars + 位次伪类页：递归键需 own-sibling-index 组件。
    sibling_pos_in_key: bool,
}

impl IncrementalSheetAnalysis {
    fn matches(&self, stylesheets: &[Stylesheet], context_version: u64, serial: u64) -> bool {
        self.sheets_ptr == stylesheets.as_ptr() as usize
            && self.sheets_len == stylesheets.len()
            && self.context_version == context_version
            && self.serial == serial
    }
}

/// 样式系统，负责为文档中的元素计算样式。
///
/// 整合选择器匹配、级联、继承和计算值生成。
pub struct StyleSystem {
    /// 自定义属性存储（--variable）。R5114：`Arc` 共享——每元素 `compute` 装配不可变表，
    /// 随 `ComputedStyle.custom_properties` 一并下发（子链继承 Arc 克隆，免全量 map 复制）。
    custom_properties: CustomProperties,
    /// `@property` 注册的自定义属性（名称 → 注册信息）。由 `compute_styles` 预扫描
    /// 样式表填充，在 `gather_custom_properties` 中为未显式声明的注册属性提供
    /// `initial-value` 兜底默认值（并按 `inherits` 控制继承）。
    registered_properties: HashMap<String, RegisteredProperty>,
    /// `@font-feature-values` family-scoped alias 表。
    font_feature_values: FontFeatureValuesRegistry,
    /// `@function` 注册表（名称 → 规则，css-mixins-1 §2.1；k109）。由
    /// compute 入口预扫描样式表填充，4.755 `<dashed-function>` 替换站消费。
    /// k131 Face C 起仅收文档表（shadow 表按作用域分桶入
    /// [`Self::scope_fn_tables`]——无作用域声明的默认查表，行为与 Face C 前
    /// 文档面一致）。
    custom_functions: HashMap<String, FunctionRule>,
    /// k131 Face C（css-shadow-1 §css-tree-scoped-name）：per-shadow-根
    /// `@function` 表——树作用域函数解析按声明 origin 链查表（内层树定义屏蔽
    /// 外层、链尾落文档表 [`Self::custom_functions`]）。compute_styles_with_shadow
    /// 入口装填，一次 compute 调用内有效；无 shadow 页恒空（零开销）。
    scope_fn_tables: HashMap<zero_dom::NodeId, HashMap<String, FunctionRule>>,
    /// k131 Face C 续（css-contain-3 §container-queries ×CSS Shadow §3.3 flat
    /// tree）：容器节点 → push 后累积链快照——slotted 元素容器链按 flat tree
    /// 语义取 slot 位快照（slot 的最近容器祖先快照＝其全量祖先容器链）。容器
    /// 稀少，clone 量有界；compute 入口清空（一次 compute 调用内有效）。
    container_chain_snapshots: HashMap<zero_dom::NodeId, Vec<matcher::ContainerEntry>>,
    /// 可作为 first available font 的 family → 字体相对单位 aspect。
    font_relative_metrics: HashMap<String, computed::FontRelativeMetrics>,
    /// 根元素字体的已用 x-height（px），用于 `rex`。
    root_x_height: Option<f64>,
    /// 根元素字体的已用 cap-height（px），用于 `rcap`。
    root_cap_height: Option<f64>,
    /// 根元素字体的已用 U+0030 advance（px），用于 `rch`。
    root_ch_width: Option<f64>,
    /// 根元素字体的已用 U+6C34 advance（px），用于 `ric`。
    root_ic_width: Option<f64>,
    /// 视口宽度（px），用于 vh/vw 计算。
    viewport_width: Option<f64>,
    /// 视口高度（px），用于 vh/vw 计算。
    viewport_height: Option<f64>,
    /// 用户颜色方案偏好（对应 `prefers-color-scheme` 媒体查询）。
    prefers_color_scheme: PrefersColorSchemeValue,
    /// 文档级 color-scheme（meta color-scheme 扫描结果——html spec §4.2.5.3 meta
    /// color-scheme：文档树序首个有效 content 决定文档 scheme）。仅作根元素自身
    /// color-scheme 为 normal（未声明）时 used-scheme 的 fallback（css-color-adjust-1
    /// §used color scheme：根的 parent scheme = 文档 scheme；meta 不改变根元素自身的
    /// computed color-scheme——语料断言 gCS(root).colorScheme === 'normal' 钉死）。
    /// 每次 compute_styles 入口重扫（meta insert/remove/content 变更经全量重算天然反
    /// 应；增量路径扫得不同值即退全量）。driving: html/semantics the-meta-element/
    /// color-scheme 24 案。
    document_color_scheme_dark: bool,
    /// 渲染媒体类型（对应 `@media screen/print/all`）。默认 Screen；
    /// 设为 Print 时 `@media print` 规则生效、`@media screen` 规则失效（CSS §7）。
    media_type: MediaType,
    /// S1 文档级指纹的样式上下文版本：viewport/font metrics/prefers-color-scheme/
    /// media type 任一 setter 变更即递增（设计卡 §2.1 doc_ctx_version）。供上层
    /// 指纹键刻画「HTML/CSS 之外影响级联输出的样式上下文」；`@property`/
    /// `@font-feature-values` 注册表每轮 `compute_styles` 从样式表重建，不入版本。
    context_version: u64,
    /// R4124：容器查询容器链（自根向下的祖先容器栈，compute_styles_recursive
    /// push/pop）。每项 = 最近 container-type ≠ normal 祖先的 name + content-box
    /// 尺寸（静态可推时），@container 条件按链顶求值。
    container_chain: Vec<matcher::ContainerEntry>,
    /// 本轮样式表集合是否含容器查询消费者（@container/@function 或 cq* 单位）。
    /// false 时容器链/容器条目/属性快照与 ContainerContext 全部不可观察，跳过压链与
    /// 每元素属性快照分配（现代大页无容器特性时显著降低级联分配与拷贝）。
    container_context_active: bool,
    /// 增量入口因 `:has()` 退化为全量的次数（DC-2"全量回退有计数"审计，
    /// incremental-rendering-oracle goal）。实例字段而非进程级 static：测试
    /// 并行下互不污染，oracle 可精确断言。
    incremental_has_fallbacks: u64,
    /// T13：声明组合级联缓存（帧内/跨帧复用 expand+cascade 纯函数段）。
    /// 键 = cascade 输入全源声明序列（hints+matching+inline+UA 注入）+ quirks；
    /// 命中判定做完整序列比对，哈希仅桶定位（零碰撞错样式）。见 [`CascadeCache`]。
    cascade_cache: CascadeCache,
    /// impl-010 键级跳过状态（univ_hinted per-hint-key；persisted 实例跨代）
    uh_skip: UHSkipState,
    /// s220：自定义属性 gather 组合缓存（帧内复用 gather 纯函数段）。真实站点上
    /// 同 (父表, 自身 `--` 声明组合) 的元素成百上千（github.com 每元素 ~2 条 `--`
    /// 声明 × 3.5k 元素，全部走 gather 深拷贝 ~2.2k 项父表 = 每轮 3.6s），组合数
    /// 只有几十。见 [`CustomGatherKey`]。
    custom_gather_cache: Vec<(CustomGatherKey, CustomProperties)>,
    /// s220：`@property` 注册表代数——每次从样式表重建自增，作 gather 组合缓存
    /// 键的一部分（注册表内容变化后旧组合条目自然失效，容量上界内惰性逐出）。
    registered_properties_gen: u64,
    /// 增量样式通道的样式表派生分析缓存（见 [`IncrementalSheetAnalysis`]）；仅由
    /// [`Self::compute_styles_incremental_cached`] 使用，样式表重建时经
    /// [`Self::invalidate_incremental_sheet_cache`] 作废。保留少量条目（选择器槽与
    /// handle 视图槽各自样式表集合可交替命中，避免单条目抖动重建）。
    incremental_sheet_cache: Vec<IncrementalSheetAnalysis>,
    /// 样式表分析缓存失效序号（每次作废自增，防指针复用假命中）。
    sheet_cache_serial: u64,
}

/// 进程级字体相对单位度量映射（CHMETRIC：三通道单一口径的兜底注入点）。
///
/// 背景：pipeline 持有的 StyleSystem 经 `set_font_metric_map` 显式接线（初始布局
/// 通道），而 engine `compute_styles_for_doc`（getComputedStyle / pending view
/// 现算 / 全量兜底共享汇点）每次调用 `StyleSystem::new()` 独立构造——两通道旧各
/// 自解析字体相对单位，接线面漂移即 ch 口径分裂（同页盒宽与 gCS 各走各的兜底）。
/// 宿主在派生度量映射处（同 [`FontLoader`](https://docs.rs/zero_render_foundation)
/// build_line_metric_map 来源）调用 [`set_process_font_metric_map`] 一次，此后全部
/// `new()` 实例带同份映射。未设置（默认）零行为变更；`ZW_FIRST_AVAILABLE_FONT_METRICS=0`
/// 经实例 setter 继承灭活。
static PROCESS_FONT_METRIC_MAP: std::sync::OnceLock<std::sync::RwLock<HashMap<String, computed::FontRelativeMetrics>>> =
    std::sync::OnceLock::new();

/// 设置进程级字体相对单位度量映射（见 [`PROCESS_FONT_METRIC_MAP`]）。
///
/// 调用方：runner/reftest harness 接线（与 `webview.set_font_metric_map` 同 loader
/// 派生，调用一次全进程生效）。整体替换语义（clear + clone，同实例 setter）。
pub fn set_process_font_metric_map(map: &HashMap<String, computed::FontRelativeMetrics>) {
    let cell = PROCESS_FONT_METRIC_MAP.get_or_init(|| std::sync::RwLock::new(HashMap::new()));
    let mut slot = cell.write().unwrap_or_else(|e| e.into_inner());
    slot.clear();
    slot.extend(map.iter().map(|(k, v)| (k.clone(), *v)));
}

/// 伪元素 `::before`/`::after` 匹配声明是否可能改变元素存储门或继承态：仅
/// `content`/`color`/`background`/`background-color`/`all` 与自定义属性（`--*`）
/// 参与 `before_pseudo`/`after_pseudo` 存储判据或 custom 属性宿主状态；全站 reset 类
/// `*,::before,::after{box-sizing:inherit;...}` 不触门（伪样式等价默认早返：content
/// Normal、color 继承、背景 Transparent，零存储）。
/// https://drafts.csswg.org/css-pseudo-4/#generated-content
fn pseudo_decls_affect_gate(decls: &[matcher::MatchingDecl]) -> bool {
    decls.iter().any(|(prop, ..)| {
        let p = prop.as_str();
        p.eq_ignore_ascii_case("content")
            || p.eq_ignore_ascii_case("color")
            || p.eq_ignore_ascii_case("background")
            || p.eq_ignore_ascii_case("background-color")
            || p.eq_ignore_ascii_case("all")
            || p.starts_with("--")
            || p.starts_with("margin")
            || p.starts_with("padding")
    })
}

/// 样式表集合是否含容器查询消费者：`@container`、`@function` 条件组容器分支，或声明值内
/// `cq*` 容器相对单位（含 keyframes/@position-try/@property initial-value）。
/// 全部缺席时容器链、`ContainerContext` 与 `ContainerEntry.attrs` 快照均不可观察，
/// 可跳过每元素容器条目构造与属性快照分配。
fn stylesheets_require_container_context(stylesheets: &[Stylesheet]) -> bool {
    use zero_css_parser::ast::{AtRuleBody, Declaration, FunctionBodyItem, FunctionCondKind, Rule};
    fn decls_have(decls: &[Declaration]) -> bool {
        decls.iter().any(|d| computed::declaration_has_container_unit(&d.value))
    }
    fn function_body_has(items: &[FunctionBodyItem]) -> bool {
        items.iter().any(|item| match item {
            FunctionBodyItem::Decl(d) => computed::declaration_has_container_unit(&d.value),
            FunctionBodyItem::Conditional(group) => {
                matches!(group.kind, FunctionCondKind::Container(_)) || function_body_has(&group.children)
            }
        })
    }
    fn rules_have(rules: &[Rule]) -> bool {
        for rule in rules {
            let hit = match rule {
                Rule::Style(s) => decls_have(&s.declarations),
                Rule::At(a) => match &a.body {
                    AtRuleBody::Block(inner) => rules_have(inner),
                    AtRuleBody::Statement => false,
                },
                Rule::Keyframes(k) => k.keyframes.iter().any(|b| decls_have(&b.declarations)),
                Rule::Layer(l) => rules_have(&l.rules),
                Rule::Import(_) => false,
                Rule::Supports(s) => rules_have(&s.rules),
                Rule::Container(_) => true,
                Rule::FontFace(_) => false,
                Rule::FontFeatureValues(_) | Rule::FontPaletteValues(_) | Rule::Page(_) => false,
                Rule::Property(p) => p
                    .initial_value
                    .as_deref()
                    .is_some_and(computed::declaration_has_container_unit),
                Rule::CounterStyle(_) => false,
                Rule::PositionTry(p) => decls_have(&p.declarations),
                Rule::Function(f) => function_body_has(&f.body),
            };
            if hit {
                return true;
            }
        }
        false
    }
    stylesheets.iter().any(|s| rules_have(&s.rules))
}

/// 元素内联 `style` 属性是否含 `cq*` 容器相对单位——内联声明不经样式表扫描，
/// 无 @container 规则也依赖容器链解析。
fn document_has_inline_container_unit(doc: &Document) -> bool {
    fn walk(doc: &Document, root: NodeId) -> bool {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            if doc
                .get_attribute_str(id, "style")
                .is_some_and(computed::declaration_has_container_unit)
            {
                return true;
            }
            stack.extend(doc.child_nodes(id));
        }
        false
    }
    doc.shadow_root_ids().into_iter().any(|sr| walk(doc, sr)) || walk(doc, doc.root())
}

impl StyleSystem {
    /// 创建新的样式系统实例。
    pub fn new() -> Self {
        let mut sys = Self {
            // R5114：空共享表起步（LazyLock 静态，零分配）。
            custom_properties: ComputedStyle::empty_custom_properties(),
            registered_properties: HashMap::new(),
            font_feature_values: HashMap::new(),
            custom_functions: HashMap::new(),
            scope_fn_tables: HashMap::new(),
            container_chain_snapshots: HashMap::new(),
            font_relative_metrics: HashMap::new(),
            root_x_height: None,
            root_cap_height: None,
            root_ch_width: None,
            root_ic_width: None,
            viewport_width: None,
            viewport_height: None,
            prefers_color_scheme: PrefersColorSchemeValue::Light,
            document_color_scheme_dark: false,
            media_type: MediaType::Screen,
            context_version: 0,
            container_chain: Vec::new(),
            container_context_active: false,
            incremental_has_fallbacks: 0,
            cascade_cache: CascadeCache {
                enabled: CASCADE_CACHE_DEFAULT_ENABLED.as_ref().copied().unwrap_or(true),
                map: HashMap::new(),
            },
            custom_gather_cache: Vec::new(),
            registered_properties_gen: 0,
            incremental_sheet_cache: Vec::new(),
            sheet_cache_serial: 0,
            uh_skip: UHSkipState::default(),
        };
        // CHMETRIC：进程级度量兜底注入——独立 StyleSystem 通道（engine gCS
        // `compute_styles_for_doc` 每次 `new()`、pending view 现算布局、全量兜底）
        // 与 pipeline 实例同源消费一份 loader 派生映射，字体相对单位（ch/ex/ic）
        // 全通道单一口径。未接线（生产/单元测试进程默认）零行为变更；实例
        // `set_font_metric_map` 后续调用仍可覆盖。走实例 setter 以继承
        // `ZW_FIRST_AVAILABLE_FONT_METRICS` 灭活开关与 context_version 语义。
        if let Some(cell) = PROCESS_FONT_METRIC_MAP.get() {
            let map = cell.read().unwrap_or_else(|e| e.into_inner());
            if !map.is_empty() {
                sys.set_font_metric_map(&map);
            }
        }
        sys
    }

    /// 覆盖声明组合级联缓存的启用开关（`ZW_CASCADE_CACHE` env 的程序化旁路）。
    ///
    /// 供测试双路径对比（开/关缓存输出必须逐字段一致）与实验定位使用；
    /// 生产默认取 `ZW_CASCADE_CACHE`（缺省开）。
    #[doc(hidden)]
    pub fn set_cascade_cache_enabled(&mut self, enabled: bool) {
        self.cascade_cache.enabled = enabled;
    }

    /// 增量入口因 `:has()` 退化为全量的累计次数（DC-2 审计，只增不减）。
    pub fn incremental_has_fallback_count(&self) -> u64 {
        self.incremental_has_fallbacks
    }

    /// 作废增量样式通道的样式表派生分析缓存。
    ///
    /// 调用方在样式表集合被重建/替换后调用（规则索引与 `@media` 命中表不可跨
    /// 不同样式表集合复用）；失效序号递增，防已释放切片地址被新切片复用时假命中。
    pub fn invalidate_incremental_sheet_cache(&mut self) {
        self.incremental_sheet_cache.clear();
        self.sheet_cache_serial = self.sheet_cache_serial.wrapping_add(1);
    }

    /// 设置视口尺寸。
    ///
    /// S1：值相等时不 bump [`context_version`](Self::context_version)——版本刻画
    /// 上下文「值」的变化而非调用次数（预算路径 Style 步每会话幂等重放本调用）。
    pub fn set_viewport(&mut self, width: f64, height: f64) {
        if self.viewport_width == Some(width) && self.viewport_height == Some(height) {
            return;
        }
        self.viewport_width = Some(width);
        self.viewport_height = Some(height);
        // g50：镜像 apply 期 thread_local 单源（apply_advanced 急切 px 化臂的
        // vw/vh 真值——border-spacing 等无 viewport 参数的自由函数消费）。
        computed::set_active_viewport(width, height);
        self.context_version = self.context_version.wrapping_add(1);
    }

    /// 设置 first available font 的字体相对单位度量。
    ///
    /// 宿主（pipeline `set_font_metric_map`）从 `FontLoader::build_line_metric_map()`
    /// 派生本映射（metrics 单一 owner，zeroweb-guidelines #3）；`ZW_FIRST_AVAILABLE_
    /// FONT_METRICS=0` 为全局灭活开关（清空即回到 1em 兜底口径）。
    pub fn set_font_metric_map(&mut self, map: &HashMap<String, computed::FontRelativeMetrics>) {
        if std::env::var("ZW_FIRST_AVAILABLE_FONT_METRICS").as_deref() == Ok("0") {
            if !self.font_relative_metrics.is_empty() {
                self.font_relative_metrics.clear();
                self.context_version = self.context_version.wrapping_add(1);
            }
            return;
        }
        if self.font_relative_metrics == *map {
            return;
        }
        self.font_relative_metrics.clone_from(map);
        self.context_version = self.context_version.wrapping_add(1);
    }

    fn font_relative_metrics_for(&self, families: &[String]) -> Option<computed::FontRelativeMetrics> {
        let chmetric_dbg =
            std::env::var_os("ZW_CHMETRIC_DBG").is_some() && families.iter().any(|f| f.contains("monospace"));
        if chmetric_dbg {
            eprintln!(
                "[CHMETRIC-DBG-STYLE] families={families:?} map_len={} hit={:?}",
                self.font_relative_metrics.len(),
                self.font_relative_metrics_for_inner(families).map(|m| m.ch_width)
            );
        }
        self.font_relative_metrics_for_inner(families)
    }

    fn font_relative_metrics_for_inner(&self, families: &[String]) -> Option<computed::FontRelativeMetrics> {
        families.iter().find_map(|family| {
            let bare = family.trim_matches('"').trim_matches('\'');
            self.font_relative_metrics.get(bare).copied().or_else(|| {
                self.font_relative_metrics
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case(bare))
                    .map(|(_, metrics)| *metrics)
            })
        })
    }

    /// 设置用户颜色方案偏好。
    pub fn set_prefers_color_scheme(&mut self, scheme: PrefersColorSchemeValue) {
        if self.prefers_color_scheme == scheme {
            return;
        }
        self.prefers_color_scheme = scheme;
        self.context_version = self.context_version.wrapping_add(1);
    }

    /// 设置渲染媒体类型（`MediaType::Print` 用于 `@media print` 渲染，如打印预览）。
    pub fn set_media_type(&mut self, media_type: MediaType) {
        if self.media_type == media_type {
            return;
        }
        self.media_type = media_type;
        self.context_version = self.context_version.wrapping_add(1);
    }

    /// 读取渲染媒体类型（R1999：供 layout 层判断是否触发 Print 分页 post-process）。
    pub fn media_type(&self) -> MediaType {
        self.media_type
    }

    /// 读取样式上下文版本（S1 文档级指纹键用，见字段注记）。
    pub fn context_version(&self) -> u64 {
        self.context_version
    }

    /// 读取用户颜色方案偏好（S1 文档级指纹键用）。
    pub fn prefers_color_scheme(&self) -> PrefersColorSchemeValue {
        self.prefers_color_scheme
    }

    /// 当前渲染的 media 查询上下文（P124：viewport + 深浅色 + 媒体类型；无视口 → None）。
    /// 一轮 compute_styles 内不变——@media 命中预计算（build_stylesheet_index_with_media）
    /// 与各 collect 调用点共用同一上下文。
    fn media_ctx_for(&self) -> Option<zero_css_parser::media_query::MediaContext> {
        match (self.viewport_width, self.viewport_height) {
            (Some(w), Some(h)) => {
                let mut ctx = zero_css_parser::media_query::MediaContext::new(w, h);
                ctx.prefers_color_scheme = self.prefers_color_scheme;
                ctx.media_type = self.media_type;
                Some(ctx)
            }
            _ => None,
        }
    }

    /// meta color-scheme 文档级方案扫描：文档树序首个「name ≈ ci color-scheme 且
    /// content 含 light/dark token」的 meta 决定文档 scheme（HTML §4.2.5.3 meta
    /// color-scheme：无效 content 跳过继续下一 meta——空串/invalid/仅 'normal'
    /// 均无 effect，语料三案钉死）。prefers 参与 light dark 双 token 合成（同元素
    /// used-scheme 语义）。
    fn scan_document_color_scheme(&self, doc: &Document) -> bool {
        let prefers_dark = matches!(self.prefers_color_scheme, PrefersColorSchemeValue::Dark);
        for node in doc.get_elements_by_tag_name("meta") {
            // shadow tree 内 meta 不参与（HTML §4.2.5.3：meta color-scheme 只作用于
            // 文档树；shadow-root 节点挂在宿主 children 下，get_elements_by_tag_name
            // 裸递归会穿透封装边界——语料 shadow-tree 负案钉死，须显式排除）。
            let mut ancestor = Some(node);
            let mut in_shadow = false;
            while let Some(a) = ancestor {
                if doc.get_shadow_root_mode(a).is_some() {
                    in_shadow = true;
                    break;
                }
                ancestor = doc.parent_node(a);
            }
            if in_shadow {
                continue;
            }
            if !doc
                .get_attribute(node, "name")
                .map(|n| n.eq_ignore_ascii_case("color-scheme"))
                .unwrap_or(false)
            {
                continue;
            }
            let Some(content) = doc.get_attribute(node, "content") else {
                continue;
            };
            let (has_light, has_dark) = crate::property::apply::color_scheme_tokens(&content);
            if !has_light && !has_dark {
                continue;
            }
            return crate::property::apply::parse_color_scheme_dark(&content, prefers_dark);
        }
        false
    }

    /// 为整个文档计算样式。
    ///
    /// 遍历文档中的所有元素节点，为每个元素计算完整的计算样式。
    ///
    /// # 参数
    ///
    /// - `doc` — DOM 文档
    /// - `stylesheets` — CSS 样式表列表
    ///
    /// # 返回值
    ///
    /// 返回一个 HashMap，键为元素 NodeId，值为对应的 ComputedStyle。
    /// impl-010：css 指纹换代通知（full cascade 汇点调用；inline `<style>` 变更
    /// 经表形状指纹同样触发）——置换代旗，下一入口处理全清重观察。
    pub fn uh_note_css_epoch(&mut self, fp: u64) {
        if self.uh_skip.last_css != Some(fp) {
            self.uh_skip.css_changed = true;
        }
        self.uh_skip.last_css = Some(fp);
    }

    /// impl-010：处理上一代 UH_CENSUS → 更新连续零命中 streak / 跳过表 /
    /// 观察窗轮转。返回 (本代跳过键集, 本代观察键)——探测闭包据此门控。
    fn uh_process_and_rotate(
        &mut self,
    ) -> (
        std::collections::HashSet<(u8, u64)>,
        std::collections::HashSet<(u8, u64)>,
    ) {
        if !*UH_SKIP_ENABLED {
            if let Ok(mut m) = matcher::DFS_DIAG_UH_CENSUS.lock() {
                m.clear();
            }
            return (std::collections::HashSet::new(), std::collections::HashSet::new());
        }
        if self.uh_skip.css_changed {
            self.uh_skip.css_changed = false;
            // 规则集换代：不清跳过表——全量跳过键放入本代观察集重验证一代
            //（新规则下命中 → 康复出表；仍零命中 → 留在跳过表，无需 K 代重学习）。
            let obs_keys: std::collections::HashSet<(u8, u64)> = self.uh_skip.skipped.keys().copied().collect();
            self.uh_skip.obs_probe = obs_keys.clone();
            if let Ok(mut m) = matcher::DFS_DIAG_UH_CENSUS.lock() {
                m.clear();
            }
            return (std::collections::HashSet::new(), obs_keys);
        }
        let census = matcher::DFS_DIAG_UH_CENSUS
            .lock()
            .ok()
            .map(|mut m| std::mem::take(&mut *m))
            .unwrap_or_default();
        for (key, (cand, hit, _)) in &census {
            if *cand == 0 {
                continue;
            }
            if *hit > 0 {
                self.uh_skip.streaks.insert(*key, 0);
                self.uh_skip.skipped.remove(key);
                if self.uh_skip.obs_probe.contains(key) {
                    self.uh_skip.obs_probe.remove(key);
                }
            } else {
                let st = self.uh_skip.streaks.entry(*key).or_insert(0);
                *st = st.saturating_add(1);
                if *st >= UH_SKIP_K {
                    self.uh_skip.skipped.insert(*key, ());
                }
            }
        }
        self.uh_skip.generation = self.uh_skip.generation.wrapping_add(1);
        let mut obs_keys: std::collections::HashSet<(u8, u64)> = std::collections::HashSet::new();
        if self.uh_skip.generation.is_multiple_of(UH_SKIP_M) && !self.uh_skip.skipped.is_empty() {
            let keys: Vec<_> = self.uh_skip.skipped.keys().copied().collect();
            let k = keys[self.uh_skip.obs_pos % keys.len()];
            self.uh_skip.obs_pos = self.uh_skip.obs_pos.wrapping_add(1);
            obs_keys.insert(k);
        }
        self.uh_skip.obs_probe = obs_keys.clone();
        (self.uh_skip.skipped.keys().copied().collect(), obs_keys)
    }
    /// 全文档样式计算（无 shadow 作用域）——入口见 [`Self::compute_styles_with_shadow`]。
    pub fn compute_styles(&mut self, doc: &Document, stylesheets: &[Stylesheet]) -> HashMap<NodeId, ComputedStyle> {
        self.compute_styles_with_shadow(doc, stylesheets, &[])
    }

    /// s168（html-semantics M2）：shadow 作用域变体——每个 shadow root 子树的作者
    /// 级联源 = 本树样式表（CSS Scoping：文档表与 shadow 表互不可见，
    /// https://drafts.csswg.org/css-scoping/#shadow-cascade）；无记录/空表 shadow
    /// root = UA 默认 + host 继承。`shadow_scopes` 空（默认 [`Self::compute_styles`]）
    /// 时文档表路径与旧全量逐位一致——ShadowRoot 子树下降处仅切到空表（不命中
    /// 任何作者规则）。
    pub fn compute_styles_with_shadow(
        &mut self,
        doc: &Document,
        stylesheets: &[Stylesheet],
        shadow_scopes: &[ShadowScopeStylesheets],
    ) -> HashMap<NodeId, ComputedStyle> {
        self.invalidate_incremental_sheet_cache();
        // impl-010 键级跳过：处理上一代 UH_CENSUS 并安装本代探测闭包（skipped
        // 键不采集候选，观察键放回）——walk 判定量按白费键压缩。
        let (uh_skipped, uh_obs) = self.uh_process_and_rotate();
        let _uh_guard = matcher::install_uh_probe(std::rc::Rc::new(uh_skipped), std::rc::Rc::new(uh_obs));
        self.container_context_active = stylesheets_require_container_context(stylesheets)
            || shadow_scopes
                .iter()
                .any(|s| stylesheets_require_container_context(&s.sheets))
            || document_has_inline_container_unit(doc);
        // t-g2b impl-010：DFS 细分诊断门控初始化+累积器复位（OnceLock 边界快照，
        // learning #9）。
        let dfs_diag = *DFS_DIAG_ON.get_or_init(|| std::env::var("ZW_INNERTEXT_STAGE_MS").is_ok());
        if dfs_diag {
            DFS_DIAG_WALK_US.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_ELEM_US.store(0, std::sync::atomic::Ordering::Relaxed);
            // 刀 9z-C2：分段计数器复位
            DFS_DIAG_PROBE_US.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_DRAIN_US.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_VERIFY_US.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_PUSH_US.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_MEDIA_EVAL_US.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_MEDIA_HIT.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_MEDIA_MISS.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_WALKRIS_LEN.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_AT_RULES.store(0, std::sync::atomic::Ordering::Relaxed);
            // 刀 9z-E：walk_ris 形态普查复位
            DFS_DIAG_WR_NESTED.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_WR_FLAT.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_WR_ZERO.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_WR_NOHIT.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_WR_SUP_FLAT.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_WR_SUP_ZERO.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_WR_SUP_FALSE.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_WR_LAYER_STMT.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_WR_LAYER_BLOCK.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_WR_CONTAINER.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_WR_OTHER.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_ELEMS.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_WALK_CANDS.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_WALK_HITS.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_CAND_BUILD_US.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_PROBE_US.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_CAND_SORT_US.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_SRC_UNIVERSAL.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_SRC_IDS.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_SRC_CLASSES.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_SRC_TAGGED.store(0, std::sync::atomic::Ordering::Relaxed);
            if let Ok(mut m) = DFS_DIAG_UH_CENSUS.lock() {
                m.clear();
            }
            for slot in DFS_DIAG_BHITS.iter() {
                slot.store(0, std::sync::atomic::Ordering::Relaxed);
            }
            DFS_DIAG_SRC_HINTED.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_SRC_UNIV_HINTED.store(0, std::sync::atomic::Ordering::Relaxed);
            DFS_DIAG_SRC_UNIV_ATTR.store(0, std::sync::atomic::Ordering::Relaxed);
        }
        // 刀 9z-E2：元素探针缓存换代（doc 在样式重算内只读，跨代失效守卫）。
        matcher::bump_probe_generation();
        // P-g2b：祖先链键摘要装填（descendant/child 组合器 O(1) 预过滤，g18 诊断
        // 真站全量 cascade 匹配成本主项）。守卫析构恢复先前槽值，嵌套 pass 安全。
        let _pass_summaries = matcher::install_pass_ancestor_summaries(doc);
        let mut styles = if !crate::env_cache::default_on("ZW_STYLE_MAP_EXACT_CAPACITY") {
            HashMap::new()
        } else {
            HashMap::with_capacity(doc.element_count())
        };
        self.root_x_height = None;
        self.root_cap_height = None;
        self.root_ch_width = None;
        self.root_ic_width = None;

        // 预扫描所有样式表的 `@property` 规则，注册自定义属性（syntax/inherits/initial-value）。
        // 注册信息在 `gather_custom_properties` 中为未显式声明的注册属性提供 initial-value
        // 兜底默认值（CSS Properties and Values API）。
        // s168：并集含 shadow 作用域表（漏并集会错注册兜底默认/错跳过 per-元素伪
        // 计算；scopes 空时 chain 迭代零开销）。
        self.registered_properties = build_registered_properties(
            stylesheets
                .iter()
                .chain(shadow_scopes.iter().flat_map(|s| s.sheets.iter())),
        );
        // s220：注册表重建即换代——gather 组合缓存旧条目按键失配惰性逐出。
        self.registered_properties_gen = self.registered_properties_gen.wrapping_add(1);
        self.font_feature_values = collect_font_feature_values(
            stylesheets
                .iter()
                .chain(shadow_scopes.iter().flat_map(|s| s.sheets.iter())),
        );
        // k131 Face C（css-shadow-1 §css-tree-scoped-name）：`@function` 表按
        // 作用域分桶——文档表单独收集（无作用域声明默认查表）；shadow 根各一表，
        // 站内按声明 origin 链并查（内层屏蔽外层、链尾落文档表）。Face C 前形态
        // ＝全作用域并集单一全局表（同名跨树 winner 按收集序漂移：function-shadow
        // 系四键需各自树值，全局表数学上不可同时满足；跨树互引并集还会铸出
        // `--a→--b→--a` 假环 → 消费声明整体 IACVT）。
        self.custom_functions = collect_custom_functions(stylesheets.iter());
        // k131：容器链快照换代（一次 compute 调用内有效——NodeId 跨调用失效）。
        self.container_chain_snapshots = HashMap::new();
        self.scope_fn_tables = shadow_scopes
            .iter()
            .map(|s| (s.root, collect_custom_functions(s.sheets.iter())))
            .filter(|(_, t)| !t.is_empty())
            .collect();

        // 读取文档 quirks mode
        let quirks_mode = doc.quirks_mode();

        // 文档级 meta color-scheme 扫描（每轮 compute 入口重扫——meta insert/remove/
        // content 变更经全量重算天然反应；见字段注记）。
        self.document_color_scheme_dark = self.scan_document_color_scheme(doc);

        // 性能门禁优化 S10（2026-08-08）：文档级预扫描——样式表是否含任何
        // ::before/::after/::marker 伪元素规则。无则完全跳过每元素的伪元素计算
        //（旧实现每元素仍执行 2 次 collect_pseudo_declarations 全规则扫描——
        // medium 4400 元素 × 2 次 × 全规则扫描是 style 阶段的大头）。
        // s168：四旗标均为「任一表命中」语义，并集 shadow 表。
        let has_pseudo_rules = stylesheets
            .iter()
            .chain(shadow_scopes.iter().flat_map(|s| s.sheets.iter()))
            .any(|s| stylesheet_has_pseudo_rules(&s.rules));
        // R4262：scroll-button 规则预扫描（S10 同型）——无则跳过每元素按钮探针。
        let has_scroll_button_rules = stylesheets
            .iter()
            .chain(shadow_scopes.iter().flat_map(|s| s.sheets.iter()))
            .any(|s| stylesheet_has_scroll_button_rules(&s.rules));
        // R5054：`::selection` 规则在页扫描——通用元素 owner 伪样式存储的零成本门禁
        //（无规则页逐元素伪计算跳过；≡ has_scroll_button_rules S10 同型）。
        let has_selection_rules = stylesheets
            .iter()
            .chain(shadow_scopes.iter().flat_map(|s| s.sheets.iter()))
            .any(|s| stylesheet_has_selection_rules(&s.rules));
        // P-g2b：`::first-letter`/`::first-line`/`::marker` 规则在页扫描（S10 同型
        // 门禁）——无则跳过每元素对应探针与伪计算（collect-空探测前移到每帧一次）。
        let has_first_letter_rules = stylesheets
            .iter()
            .chain(shadow_scopes.iter().flat_map(|s| s.sheets.iter()))
            .any(|s| stylesheet_has_pseudo_element_rules(&s.rules, "first-letter"));
        let has_first_line_rules = stylesheets
            .iter()
            .chain(shadow_scopes.iter().flat_map(|s| s.sheets.iter()))
            .any(|s| stylesheet_has_pseudo_element_rules(&s.rules, "first-line"));
        let has_marker_rules = stylesheets
            .iter()
            .chain(shadow_scopes.iter().flat_map(|s| s.sheets.iter()))
            .any(|s| stylesheet_has_pseudo_element_rules(&s.rules, "marker"));
        // k136：异种伪元素检索键页扫描（S10/R5054 同型零成本门禁；shadow 表并集）。
        let mut other_pseudo_keys: Vec<Box<str>> = Vec::new();
        for s in stylesheets
            .iter()
            .chain(shadow_scopes.iter().flat_map(|sc| sc.sheets.iter()))
        {
            stylesheet_other_pseudo_keys(&s.rules, &mut other_pseudo_keys);
        }
        // S11：样式键缓存可用性（无属性选择器/伪类/var——计算样式仅依赖键）。
        // s168：键安全旗标保守并集（shadow 表含键外依赖时禁用缓存）。
        // g19：树计数规则页禁用 style_cache——StyleKey 同键兄弟（同 tag/class/id/
        // 父链）共享 ComputedStyle，sibling-index()/sibling-count() 序数敏感求值
        // 会毒化（同键第二兄弟复用第一兄弟的求值值）。CSS Values 5 §tree-counting。
        let tree_counting_active = stylesheets
            .iter()
            .chain(shadow_scopes.iter().flat_map(|s| s.sheets.iter()))
            .any(|s| stylesheet_has_tree_counting(&s.rules));
        // g21：random 求值规则页同禁 style_cache（同键兄弟共享 ComputedStyle
        // 而 seed 含元素标识——§9.4 sharing 毒化；g19 同型）。
        let random_active = stylesheets
            .iter()
            .chain(shadow_scopes.iter().flat_map(|s| s.sheets.iter()))
            .any(|s| stylesheet_has_random(&s.rules));
        let shared_clean = !tree_counting_active
            && !random_active
            // k131 Face C：页带 shadow @function 时禁用 style_cache——StyleKey
            // 不含声明定义树，跨树同键兄弟会复用首树的替换产物（错树查表）。
            && self.scope_fn_tables.is_empty();
        let base_safe = shared_clean
            && stylesheet_cache_safe(stylesheets)
            && shadow_scopes.iter().all(|s| stylesheet_cache_safe(&s.sheets));
        // S11 键域放宽（perf-mem bilibili 装载轮）：Base 不安全时按属性/var 放宽
        // 谓词选 WithAttrs/WithVars 键。WithVars 额外门 = 注册表双空（CSS @property
        // + JS registerProperty 镜像——注册属性引入键外初始值/继承语义）。
        // kill-switch `ZW_STYLE_KEY_ATTR=0` 回退两态。
        let var_eligible =
            shared_clean && self.registered_properties.is_empty() && js_registered_properties_snapshot().is_empty();
        let style_key_mode = resolve_style_key_mode(base_safe, var_eligible, stylesheets, shadow_scopes);
        let style_key_attr_names = if matches!(
            style_key_mode,
            StyleKeyCacheMode::WithAttrs | StyleKeyCacheMode::WithVars
        ) {
            Some(style_key_attr_names(stylesheets))
        } else {
            None
        };
        let sibling_pos_in_key = matches!(style_key_mode, StyleKeyCacheMode::WithVars)
            && stylesheet_has_positional_pseudo(stylesheets)
            && shadow_scopes
                .iter()
                .all(|s| stylesheet_has_positional_pseudo(&s.sheets));
        let delay_parent_insert = crate::env_cache::default_on("ZW_STYLE_DELAY_PARENT_INSERT");
        let mut style_cache: std::collections::HashMap<std::rc::Rc<StyleKey>, ComputedStyle> =
            std::collections::HashMap::new();

        // 选择器 tag 分桶索引（每帧一次，元素共享——见 matcher::build_stylesheet_index）。
        // P124：随构建预计算 @media 命中表（本轮渲染 media_ctx 固定，命中与元素无关）。
        let media_ctx = self.media_ctx_for();
        let rule_index = matcher::build_stylesheet_index_with_media(stylesheets, media_ctx.as_ref());

        // s168：per-scope 索引一次预建（shadow 表很小，每代一次）；空表兜底索引
        // 共享一份（无记录 shadow root = UA + host 继承）。
        let scope_indexes: Vec<matcher::StylesheetIndex> = shadow_scopes
            .iter()
            .map(|s| matcher::build_stylesheet_index_with_media(&s.sheets, media_ctx.as_ref()))
            .collect();
        let empty_index = matcher::build_stylesheet_index_with_media(&[], media_ctx.as_ref());
        let shadow_view = ShadowScopeView {
            scopes: shadow_scopes,
            indexes: &scope_indexes,
            empty_index: &empty_index,
            doc_sheets: stylesheets,
            doc_index: &rule_index,
        };

        // 从文档根开始 DFS
        let root = doc.root();
        self.compute_styles_recursive(
            doc,
            root,
            stylesheets,
            &rule_index,
            None,
            &ComputedStyle::empty_custom_properties(),
            &mut styles,
            quirks_mode,
            has_pseudo_rules,
            has_scroll_button_rules,
            has_selection_rules,
            has_first_letter_rules,
            has_first_line_rules,
            has_marker_rules,
            &other_pseudo_keys,
            style_key_mode,
            &mut style_cache,
            delay_parent_insert,
            None,
            0, // R4322：根的祖先链指纹空
            &shadow_view,
            style_key_attr_names.as_ref(),
            sibling_pos_in_key,
        );

        if dfs_diag {
            let w = DFS_DIAG_WALK_US.load(std::sync::atomic::Ordering::Relaxed);
            let e = DFS_DIAG_ELEM_US.load(std::sync::atomic::Ordering::Relaxed);
            let n = DFS_DIAG_ELEMS.load(std::sync::atomic::Ordering::Relaxed);
            let c = DFS_DIAG_WALK_CANDS.load(std::sync::atomic::Ordering::Relaxed);
            let h = DFS_DIAG_WALK_HITS.load(std::sync::atomic::Ordering::Relaxed);
            let cb = DFS_DIAG_CAND_BUILD_US.load(std::sync::atomic::Ordering::Relaxed);
            eprintln!(
                "[innertext-stage] dfs elems={} elem_total_ms={} walk_ms={}（cand_build_ms={} drain_ms={}） rest_ms={} walk_cand_total={} hits={}（avg {} cand /elem，命中率 {:.1}%）",
                n,
                e / 1000,
                w / 1000,
                cb / 1000,
                w.saturating_sub(cb) / 1000,
                e.saturating_sub(w) / 1000,
                c,
                h,
                c.checked_div(n).unwrap_or(0),
                if c > 0 { h as f64 * 100.0 / c as f64 } else { 0.0 }
            );
            let pr = DFS_DIAG_PROBE_US.load(std::sync::atomic::Ordering::Relaxed);
            let cs = DFS_DIAG_CAND_SORT_US.load(std::sync::atomic::Ordering::Relaxed);
            let su = DFS_DIAG_SRC_UNIVERSAL.load(std::sync::atomic::Ordering::Relaxed);
            let si = DFS_DIAG_SRC_IDS.load(std::sync::atomic::Ordering::Relaxed);
            let sc = DFS_DIAG_SRC_CLASSES.load(std::sync::atomic::Ordering::Relaxed);
            let st = DFS_DIAG_SRC_TAGGED.load(std::sync::atomic::Ordering::Relaxed);
            let sh = DFS_DIAG_SRC_HINTED.load(std::sync::atomic::Ordering::Relaxed);
            let suh = DFS_DIAG_SRC_UNIV_HINTED.load(std::sync::atomic::Ordering::Relaxed);
            let sua = DFS_DIAG_SRC_UNIV_ATTR.load(std::sync::atomic::Ordering::Relaxed);
            eprintln!(
                "[innertext-stage] cand_build breakdown probe_ms={} cand_sort_ms={} src_universal={} src_ids={} src_classes={} src_tagged={} src_hinted={} src_univ_hinted={} src_univ_attr={}",
                pr / 1000,
                cs / 1000,
                su,
                si,
                sc,
                st,
                sh,
                suh,
                sua
            );
            // 阶段 3：renderer stderr 由宿主管道消费不转发——同 engine 级联文件面
            // （ZW_INNERTEXT_STAGE_FILE）供真页装载窗候选普查采集（impl-010 RFC 数据）。
            if let Ok(path) = std::env::var("ZW_INNERTEXT_STAGE_FILE") {
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                    use std::io::Write;
                    let w = DFS_DIAG_WALK_US.load(std::sync::atomic::Ordering::Relaxed);
                    let n = DFS_DIAG_ELEMS.load(std::sync::atomic::Ordering::Relaxed);
                    let c = DFS_DIAG_WALK_CANDS.load(std::sync::atomic::Ordering::Relaxed);
                    let h = DFS_DIAG_WALK_HITS.load(std::sync::atomic::Ordering::Relaxed);
                    let su = DFS_DIAG_SRC_UNIVERSAL.load(std::sync::atomic::Ordering::Relaxed);
                    let si = DFS_DIAG_SRC_IDS.load(std::sync::atomic::Ordering::Relaxed);
                    let sc = DFS_DIAG_SRC_CLASSES.load(std::sync::atomic::Ordering::Relaxed);
                    let st = DFS_DIAG_SRC_TAGGED.load(std::sync::atomic::Ordering::Relaxed);
                    let sh = DFS_DIAG_SRC_HINTED.load(std::sync::atomic::Ordering::Relaxed);
                    let _ = writeln!(
                        f,
                        "[style-dfs] elems={} walk_us={} probe_us={} drain_us={} verify_us={} push_us={} media_eval_us={} media_miss={} walkris_len={} at_rules={} cand_total={} cand_per_elem={} hit_pct={:.1} src_universal={} src_ids={} src_classes={} src_tagged={} src_hinted={} src_univ_hinted={} src_univ_attr={}",
                        n,
                        w,
                        crate::DFS_DIAG_PROBE_US.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_DRAIN_US.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_VERIFY_US.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_PUSH_US.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_MEDIA_EVAL_US.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_MEDIA_MISS.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_WALKRIS_LEN.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_AT_RULES.load(std::sync::atomic::Ordering::Relaxed),
                        c,
                        c.checked_div(n).unwrap_or(0),
                        if c > 0 { h as f64 * 100.0 / c as f64 } else { 0.0 },
                        su,
                        si,
                        sc,
                        st,
                        sh,
                        suh,
                        sua
                    );
                    // 刀 9z-E：walk_ris 形态普查行（构建期计数 × 帧；可剔除位 =
                    // zero + sup_zero + sup_false，At 位扁平化第一层取证面）。
                    let _ = writeln!(
                        f,
                        "[style-dfs-wrcat] nested={} flat={} zero={} no_hit={} sup_flat={} sup_zero={} sup_false={} layer_stmt={} layer_block={} container={} other={} removable_sum={}",
                        crate::DFS_DIAG_WR_NESTED.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_WR_FLAT.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_WR_ZERO.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_WR_NOHIT.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_WR_SUP_FLAT.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_WR_SUP_ZERO.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_WR_SUP_FALSE.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_WR_LAYER_STMT.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_WR_LAYER_BLOCK.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_WR_CONTAINER.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_WR_OTHER.load(std::sync::atomic::Ordering::Relaxed),
                        crate::DFS_DIAG_WR_ZERO.load(std::sync::atomic::Ordering::Relaxed)
                            + crate::DFS_DIAG_WR_SUP_ZERO.load(std::sync::atomic::Ordering::Relaxed)
                            + crate::DFS_DIAG_WR_SUP_FALSE.load(std::sync::atomic::Ordering::Relaxed),
                    );
                    let bh: Vec<u64> = DFS_DIAG_BHITS
                        .iter()
                        .map(|a| a.load(std::sync::atomic::Ordering::Relaxed))
                        .collect();
                    let _ = writeln!(
                        f,
                        "[style-dfs-bhits] b_ids={} b_classes={} b_tagged={} b_hinted={} b_univ_hinted={} b_univ_attr={} b_universal={} b_other={} b_univ_always={} b_univ_dir={} b_pc_first={} b_pc_last={} b_hint_attr={}",
                        bh[1], bh[2], bh[3], bh[4], bh[5], bh[6], bh[7], bh[0], bh[8], bh[9], bh[10], bh[11], bh[12]
                    );
                    if let Ok(sm) = crate::matcher::DFS_DIAG_UH_SEL.lock() {
                        for ((tb, hsh), sels) in sm.iter().take(6) {
                            let tag = match *tb {
                                b't' => "tag",
                                b'c' => "class",
                                _ => "?",
                            };
                            let _ = writeln!(
                                f,
                                "[style-dfs-uh-sel] {} hint=0x{:016x} sels={:?}",
                                tag,
                                hsh,
                                sels.iter().take(8),
                            );
                        }
                    }
                    if let Ok(m) = DFS_DIAG_UH_CENSUS.lock() {
                        let mut rows: Vec<_> = m.iter().collect();
                        rows.sort_by_key(|x| std::cmp::Reverse((x.1).0));
                        for ((tb, hsh), (cand, hit, name)) in rows.iter().take(12) {
                            let tag = match *tb {
                                b't' => "tag",
                                b'c' => "class",
                                _ => "?",
                            };
                            let pct = if *cand > 0 {
                                *hit as f64 * 100.0 / *cand as f64
                            } else {
                                0.0
                            };
                            let _ = writeln!(
                                f,
                                "[style-dfs-uh] {} hint=0x{:016x} name={:?} cand={} hit={} hit_pct={:.1}",
                                tag,
                                hsh,
                                name.as_deref().unwrap_or("?"),
                                cand,
                                hit,
                                pct
                            );
                        }
                    }
                }
            }
        }
        // K3 探针（T105）：compute 出口 flush——分相账 + DOM/样式表指纹逐带落盘。
        probe::flush(doc, stylesheets);

        styles
    }

    /// 增量样式计算：只重算变更节点及其子树（+ 祖先链恢复 custom 继承），其余复用。
    ///
    /// M3-S9：mutation 路径每帧全量 `compute_styles`——JS 改 1 个元素也重算全文档
    ///（medium 页面 ~1.3ms/帧）。本 API 把重算范围收敛到变更节点 + 后代：
    /// - 祖先链单节点重算（自根向下）恢复父样式与 `--custom` 继承链（父未变则
    ///   输入相同输出相同，写回无害；changed 重复时幂等）
    /// - 从变更节点调 `compute_styles_recursive`（含伪元素 ::before/::after 与
    ///   `<q>` 引号注入等既有完整逻辑）
    /// - 样式表含 `:has()` 时退化全量（后代变化影响祖先匹配，增量不安全）；
    ///   零变更代例外——changed 空且既有样式非空时文档与样式表均无变化，级联输
    ///   出恒等，跳过兜底重算、保持原 styles
    ///
    /// # 参数
    ///
    /// - `styles` — 既有样式表（in-out：变更节点及子树覆盖更新，其余保留）。
    pub fn compute_styles_incremental(
        &mut self,
        doc: &Document,
        stylesheets: &[Stylesheet],
        changed: &[NodeId],
        styles: &mut HashMap<NodeId, ComputedStyle>,
    ) {
        self.invalidate_incremental_sheet_cache();
        self.compute_styles_incremental_impl(doc, stylesheets, changed, styles, false);
    }

    /// 同 [`Self::compute_styles_incremental`]，但复用并缓存随样式表集合不变的派生
    /// 分析（规则分桶索引、`@media` 命中表、伪元素/缓存安全旗标与 at-rule 注册表）。
    /// 调用方须在样式表集合重建/替换后调用 [`Self::invalidate_incremental_sheet_cache`]，
    /// 且调用期间保持 slice 内容与地址不变。
    pub fn compute_styles_incremental_cached(
        &mut self,
        doc: &Document,
        stylesheets: &[Stylesheet],
        changed: &[NodeId],
        styles: &mut HashMap<NodeId, ComputedStyle>,
    ) {
        self.compute_styles_incremental_impl(doc, stylesheets, changed, styles, true);
    }

    fn compute_styles_incremental_impl(
        &mut self,
        doc: &Document,
        stylesheets: &[Stylesheet],
        changed: &[NodeId],
        styles: &mut HashMap<NodeId, ComputedStyle>,
        use_cache: bool,
    ) {
        self.container_context_active =
            stylesheets_require_container_context(stylesheets) || document_has_inline_container_unit(doc);
        let cache_pos = if use_cache {
            self.incremental_sheet_cache
                .iter()
                .position(|c| c.matches(stylesheets, self.context_version, self.sheet_cache_serial))
        } else {
            None
        };
        let has_has = match cache_pos {
            Some(pos) => self.incremental_sheet_cache[pos].has_has,
            None => stylesheets.iter().any(|s| stylesheet_has_has_selector(&s.rules)),
        };
        if has_has {
            // OPTIMIZATION：零变更代跳过 :has() 全量兜底。changed 空 = 后缀重放
            // 零条目（文档未变），且调用方 finish_generation_update 仅在 sheets
            // 未脏时保持 changed 为空（脏则推根入集）——级联输入 (doc, css) 恒
            // 等，输出恒等，styles 保持原样即精确语义。否则 :has() 密集页的空
            // 队列换代每代白付一次全文档 cascade（实测 github.com 首页 3-5s/次，
            // 每轮 6-7 次，live 轻探针因此持续饿死）。styles 空仍是首次计算，
            // 维持全量兜底。
            if changed.is_empty() && !styles.is_empty() {
                #[cfg(test)]
                HAS_EMPTY_GEN_SKIPS.with(|c| c.set(c.get() + 1));
                return;
            }
            self.incremental_has_fallbacks += 1;
            *styles = self.compute_styles(doc, stylesheets);
            return;
        }
        // 文档级 meta color-scheme 变更检测：扫描值与既有不同即退全量（scheme 作根
        // used-scheme fallback 影响全文档系统色/继承链，变更节点子树重算覆盖不了）。
        let scanned_scheme_dark = self.scan_document_color_scheme(doc);
        if scanned_scheme_dark != self.document_color_scheme_dark {
            self.document_color_scheme_dark = scanned_scheme_dark;
            *styles = self.compute_styles(doc, stylesheets);
            return;
        }
        // s168：shadow 树内变更 → 退化全量（增量走查按文档表求值，对 shadow 子树
        // 会错级联作用域；shadow 页稀少，退化可接受。全量空 scopes = shadow 内容
        // UA + host 继承，与 compute_styles 语义一致）。
        if changed.iter().any(|&n| Self::is_shadow_enclosed(doc, n)) {
            *styles = self.compute_styles(doc, stylesheets);
            return;
        }
        // 45 号 M2：slotted 面变更 → 退化全量（增量走查无 shadow 作用域输入，
        // `::slotted` 段声明与 slot 继承父会静默丢失；与上同口径）。触发面：
        // 变更节点是 shadow host（其 light 子即 slotted 面），或变更节点自身/
        // 祖先被分配到 slot（slotted 子树重算丢段）。
        if changed.iter().any(|&n| {
            if doc.shadow_root(n).is_some() {
                return true;
            }
            let mut cur = Some(n);
            while let Some(id) = cur {
                if doc.assigned_slot(id).is_some() {
                    return true;
                }
                cur = doc.parent_node(id);
            }
            false
        }) {
            *styles = self.compute_styles(doc, stylesheets);
            return;
        }
        let cache_hit = cache_pos.is_some();
        let prepared = if let Some(pos) = cache_pos {
            self.incremental_sheet_cache.remove(pos)
        } else {
            self.build_incremental_sheet_analysis(stylesheets)
        };
        self.registered_properties.clone_from(&prepared.registered_properties);
        if !cache_hit {
            // s220：注册表换代——gather 组合缓存旧条目按键失配惰性逐出。
            self.registered_properties_gen = self.registered_properties_gen.wrapping_add(1);
        }
        self.font_feature_values.clone_from(&prepared.font_feature_values);
        self.custom_functions.clone_from(&prepared.custom_functions);
        // k131 Face C：增量路径无 shadow 作用域输入——清空 shadow @function 表
        //（上轮全量遗留的表键为旧代 NodeId，跨代错树查表毒化；文档表链＝
        // Face C 前形态）。
        self.scope_fn_tables = HashMap::new();
        // k131：增量路径容器链快照同批清空（同 scope_fn_tables 换代口径）。
        self.container_chain_snapshots = HashMap::new();
        let quirks_mode = doc.quirks_mode();
        let has_pseudo_rules = prepared.has_pseudo_rules;
        let has_scroll_button_rules = prepared.has_scroll_button_rules;
        let has_selection_rules = prepared.has_selection_rules;
        let has_first_letter_rules = prepared.has_first_letter_rules;
        let has_first_line_rules = prepared.has_first_line_rules;
        let has_marker_rules = prepared.has_marker_rules;
        let key_mode = prepared.style_key_mode;
        let style_key_names_owned = prepared.style_key_attr_names.clone();
        let key_attr_names: Option<&std::collections::HashSet<String>> =
            if matches!(key_mode, StyleKeyCacheMode::WithAttrs | StyleKeyCacheMode::WithVars) {
                Some(&style_key_names_owned)
            } else {
                None
            };
        let sibling_pos_in_key = matches!(key_mode, StyleKeyCacheMode::WithVars) && prepared.sibling_pos_in_key;
        let delay_parent_insert = crate::env_cache::default_on("ZW_STYLE_DELAY_PARENT_INSERT");
        let mut style_cache: std::collections::HashMap<std::rc::Rc<StyleKey>, ComputedStyle> =
            std::collections::HashMap::new();
        // P-g2b：增量路径同款摘要装填（changed 子树重算同样走祖先链组合器匹配）。
        let _pass_summaries = matcher::install_pass_ancestor_summaries(doc);
        let rule_index = &prepared.rule_index;
        let other_pseudo_keys = &prepared.other_pseudo_keys;
        // OPTIMIZATION：多 changed 节点共享祖先链时复用祖先链计算结果——同一调用内
        // 每个 changed 逐级从根重算父样式/自定义属性/容器条目（N 项 × 深度），
        // bilibili 装载期 122–2484 项批次 comp 80–112ms。changed 含祖先-后代时，
        // 祖先项的子树递归已按最终 DOM 重算全部后代，过滤被祖先覆盖的后代/重复项；
        // 剩余项必互无祖先关系（:has 已退全量），可统一缓存 (style, custom,
        // container_entry) 并避免嵌套 changed 的重复子树递归（批量新增子树 O(N²)→O(N)）。
        let process_changed: Vec<NodeId> = if changed.len() > 1 {
            let changed_set: std::collections::HashSet<NodeId> = changed.iter().copied().collect();
            let mut seen = std::collections::HashSet::new();
            changed
                .iter()
                .copied()
                .filter(|&n| {
                    if !seen.insert(n) {
                        return false;
                    }
                    let mut cur = doc.parent_node(n);
                    while let Some(p) = cur {
                        if changed_set.contains(&p) {
                            return false;
                        }
                        cur = doc.parent_node(p);
                    }
                    true
                })
                .collect()
        } else {
            changed.to_vec()
        };
        let mut chain_cache: Option<
            std::collections::HashMap<NodeId, (ComputedStyle, CustomProperties, Option<matcher::ContainerEntry>)>,
        > = if process_changed.len() > 1 {
            Some(std::collections::HashMap::new())
        } else {
            None
        };
        let incremental_empty_index = matcher::build_stylesheet_index_with_media(&[], None);
        let incremental_shadow_view = ShadowScopeView {
            scopes: &[],
            indexes: &[],
            empty_index: &incremental_empty_index,
            // 增量路径恒 light 子树（shadow 封闭变更入口已退全量）——文档表通道
            // 不可达，空视图对齐 scopes 面。
            doc_sheets: &[],
            doc_index: &incremental_empty_index,
        };
        for &nid in &process_changed {
            // 祖先链（父级及以上）单节点重算 → 恢复父 style + custom 继承链。
            let mut chain: Vec<NodeId> = Vec::new();
            let mut cur = doc.parent_node(nid);
            while let Some(id) = cur {
                chain.push(id);
                cur = doc.parent_node(id);
            }
            chain.reverse();
            let mut parent_style: Option<ComputedStyle> = None;
            let mut parent_custom: CustomProperties = ComputedStyle::empty_custom_properties();
            // 链走自根向下压入的容器条目数——本 changed 项结束后弹回，
            // 下一 changed 项从干净链开始（≡ 全量递归的平衡 push/pop）。
            let mut pushed_containers = 0usize;
            // OPTIMIZATION：祖先链缓存命中项延迟物化——旧实现对每个命中祖先克隆
            // 整份 ComputedStyle + CustomProperties（多 changed 节点 × 深度 × 每项
            // 3KB 表拷贝，bilibili 装载期增量样式 30-50ms/次）；改为只记最近命中
            // cid，下一未命中祖先或链尾递归前一次性物化，语义与逐层覆盖等价。
            let mut cached_last: Option<NodeId> = None;
            for &cid in &chain {
                let Some(node_data) = doc.get(cid) else { continue };
                if !matches!(&node_data.kind, NodeKind::Element(_)) {
                    continue;
                }
                if let Some(cache) = chain_cache.as_ref()
                    && let Some((_cs, _cc, ce)) = cache.get(&cid)
                {
                    if let Some(ce) = ce {
                        let ce_clone = ce.clone();
                        self.container_chain.push(ce_clone);
                        pushed_containers += 1;
                    }
                    cached_last = Some(cid);
                    continue;
                }
                if let Some(prev_cid) = cached_last.take() {
                    if let Some((cs, cc, _ce)) = chain_cache.as_ref().and_then(|c| c.get(&prev_cid)) {
                        parent_style = Some(cs.clone());
                        parent_custom = cc.clone();
                        self.custom_properties = cc.clone();
                    }
                }
                let mut s = *self.compute_element_style_internal(
                    doc,
                    cid,
                    stylesheets,
                    rule_index,
                    parent_style.as_ref(),
                    &parent_custom,
                    quirks_mode,
                    None,
                    // s168：增量路径无 shadow 作用域输入（shadow 封闭变更入口已退全量，
                    // 见 :813 注释）——宿主段级联段在此不可达。
                    None,
                );
                // 反例 B 修复：祖先链重算与全量递归同源——伪元素就地挂载，
                // 防 ::before/::after 等伪样式被无伪样式结果覆盖（含 CSSOM
                // 同帧变更时的重算，而非沿用旧值）。
                self.attach_pseudo_elements(
                    doc,
                    cid,
                    node_data,
                    stylesheets,
                    rule_index,
                    parent_style.as_ref(),
                    &mut s,
                    quirks_mode,
                    has_pseudo_rules,
                    has_scroll_button_rules,
                    has_selection_rules,
                    has_first_letter_rules,
                    has_first_line_rules,
                    has_marker_rules,
                    other_pseudo_keys,
                    // s168：增量路径无 shadow 作用域输入（shadow 封闭/宿主面变更入口
                    // 已退全量，见 :813 与 :732 注释）——伪元素 shadow 段在此不可达。
                    None,
                );
                parent_custom = self.custom_properties.clone();
                // 反例 C 修复：≡ 全量递归下行语义（R4124/k158 style query 全祖先
                // 资格）——全元素压链（is_size 尺寸语义资格不变，见全量递归位注），
                // 更深祖先与变更子树的 @container / cq 单位按真实祖先容器求值。
                let centry = if self.container_context_active {
                    Some(container_entry_for(
                        &s,
                        Some(std::sync::Arc::clone(&parent_custom)),
                        element_attrs_snapshot(doc, cid),
                        parent_style.as_ref(),
                    ))
                } else {
                    None
                };
                if let Some(cache) = chain_cache.as_mut() {
                    cache.insert(cid, (s.clone(), parent_custom.clone(), centry.clone()));
                }
                if let Some(centry) = centry {
                    self.container_chain.push(centry);
                    pushed_containers += 1;
                }
                parent_style = Some(s.clone());
                styles.insert(cid, s);
            }
            if let Some(prev_cid) = cached_last {
                if let Some((cs, cc, _ce)) = chain_cache.as_ref().and_then(|c| c.get(&prev_cid)) {
                    parent_style = Some(cs.clone());
                    parent_custom = cc.clone();
                    self.custom_properties = cc.clone();
                }
            }
            // 变更节点 + 子树重算（含伪元素与既有递归完整逻辑）。递归内部按
            // 下行语义自行压/弹变更节点自身条目，这里先弹回链走压入的部分。
            // s168：增量路径无 shadow 作用域输入——shadow 封闭变更已在入口退全量，
            // 此处恒 light 子树，空视图即可（ShadowRoot 分支不可达）。
            self.compute_styles_recursive(
                doc,
                nid,
                stylesheets,
                rule_index,
                parent_style.as_ref(),
                &parent_custom,
                styles,
                quirks_mode,
                has_pseudo_rules,
                has_scroll_button_rules,
                has_selection_rules,
                has_first_letter_rules,
                has_first_line_rules,
                has_marker_rules,
                other_pseudo_keys,
                key_mode,
                &mut style_cache,
                delay_parent_insert,
                None,
                0, // R4322：增量起点祖先链指纹空（局部 style_cache）
                &incremental_shadow_view,
                key_attr_names,
                sibling_pos_in_key,
            );
            for _ in 0..pushed_containers {
                self.container_chain.pop();
            }
        }
        if use_cache {
            if self.incremental_sheet_cache.len() >= 2 {
                self.incremental_sheet_cache.remove(0);
            }
            self.incremental_sheet_cache.push(prepared);
        }
        // K3 探针（T105）：增量出口同 flush——残账不跨调用（退化全量分支已在上游
        // compute_styles 内 flush，此处只覆盖增量子树重算路径）。
        probe::flush(doc, stylesheets);
    }

    /// 构建增量样式通道的样式表派生分析（规则索引、`@media` 命中表、伪元素/缓存
    /// 安全旗标与 at-rule 注册表）；由 [`Self::compute_styles_incremental_cached`] 在
    /// 缓存未命中时调用。
    fn build_incremental_sheet_analysis(&self, stylesheets: &[Stylesheet]) -> IncrementalSheetAnalysis {
        let has_has = stylesheets.iter().any(|s| stylesheet_has_has_selector(&s.rules));
        let mut other_pseudo_keys: Vec<Box<str>> = Vec::new();
        for s in stylesheets {
            stylesheet_other_pseudo_keys(&s.rules, &mut other_pseudo_keys);
        }
        let has_pseudo_rules = stylesheets.iter().any(|s| stylesheet_has_pseudo_rules(&s.rules));
        let has_scroll_button_rules = stylesheets.iter().any(|s| stylesheet_has_scroll_button_rules(&s.rules));
        let has_selection_rules = stylesheets.iter().any(|s| stylesheet_has_selection_rules(&s.rules));
        let has_first_letter_rules = stylesheets
            .iter()
            .any(|s| stylesheet_has_pseudo_element_rules(&s.rules, "first-letter"));
        let has_first_line_rules = stylesheets
            .iter()
            .any(|s| stylesheet_has_pseudo_element_rules(&s.rules, "first-line"));
        let has_marker_rules = stylesheets
            .iter()
            .any(|s| stylesheet_has_pseudo_element_rules(&s.rules, "marker"));
        let tree_counting_active = stylesheets.iter().any(|s| stylesheet_has_tree_counting(&s.rules));
        let random_active = stylesheets.iter().any(|s| stylesheet_has_random(&s.rules));
        let shared_clean = !tree_counting_active && !random_active;
        let cache_safe = shared_clean && stylesheet_cache_safe(stylesheets);
        // S11 键域放宽：增量路径无 scope_fn_tables（调用方清空），shared_clean 即全门；
        // WithVars 额外门 = 注册表双空（CSS 侧构建集 + JS 镜像快照）。
        let registered = build_registered_properties(stylesheets);
        let var_eligible = shared_clean && registered.is_empty() && js_registered_properties_snapshot().is_empty();
        let style_key_mode = resolve_style_key_mode(cache_safe, var_eligible, stylesheets, &[]);
        let style_key_attr_names = if matches!(
            style_key_mode,
            StyleKeyCacheMode::WithAttrs | StyleKeyCacheMode::WithVars
        ) {
            style_key_attr_names(stylesheets)
        } else {
            Default::default()
        };
        let sibling_pos_in_key =
            matches!(style_key_mode, StyleKeyCacheMode::WithVars) && stylesheet_has_positional_pseudo(stylesheets);
        let media_ctx = self.media_ctx_for();
        let rule_index = matcher::build_stylesheet_index_with_media(stylesheets, media_ctx.as_ref());
        IncrementalSheetAnalysis {
            sheets_ptr: stylesheets.as_ptr() as usize,
            sheets_len: stylesheets.len(),
            context_version: self.context_version,
            serial: self.sheet_cache_serial,
            has_has,
            rule_index,
            registered_properties: registered,
            font_feature_values: collect_font_feature_values(stylesheets),
            custom_functions: collect_custom_functions(stylesheets),
            has_pseudo_rules,
            has_scroll_button_rules,
            has_selection_rules,
            has_first_letter_rules,
            has_first_line_rules,
            has_marker_rules,
            other_pseudo_keys,
            tree_counting_active,
            random_active,
            cache_safe,
            style_key_mode,
            style_key_attr_names,
            sibling_pos_in_key,
        }
    }

    /// s168：节点是否处于 shadow 树内（父链含 ShadowRoot）——增量退化门用。
    fn is_shadow_enclosed(doc: &Document, node: NodeId) -> bool {
        let mut cur = doc.parent_node(node);
        while let Some(p) = cur {
            if matches!(doc.get(p).map(|n| &n.kind), Some(NodeKind::ShadowRoot(_))) {
                return true;
            }
            cur = doc.parent_node(p);
        }
        false
    }

    /// R4322：祖先属性链指纹累积——把本元素的 (tag, attrs) 混入父链哈希。
    /// FNV-1a 逐属性（name=value）+ tag；顺序敏感（同集合异序父链按异构处理，
    /// 保守正确）。属性值字符串哈希经 DefaultHasher（SipHash，碰撞面可忽略）。
    fn mix_chain_hash(chain: u64, node_data: &zero_dom::NodeData) -> u64 {
        let NodeKind::Element(e) = &node_data.kind else {
            return chain;
        };
        let mut h = chain;
        for b in e.name.local.as_ref().as_bytes().iter() {
            h = (h ^ (*b as u64)).wrapping_mul(0x100000001b3);
        }
        for a in &e.attributes {
            h = (h ^ 0xff).wrapping_mul(0x100000001b3);
            for b in a.name.local.as_ref().as_bytes().iter() {
                h = (h ^ (*b as u64)).wrapping_mul(0x100000001b3);
            }
            h = (h ^ 0x1f).wrapping_mul(0x100000001b3);
            for b in a.value.as_bytes().iter() {
                h = (h ^ (*b as u64)).wrapping_mul(0x100000001b3);
            }
        }
        h
    }

    /// 伪元素计算与挂载（::before/::after/::marker/::placeholder/::selection/
    /// scroll-marker 族/::first-letter）——全量递归与增量祖先链恢复共用的
    /// 唯一实现（incremental-rendering-oracle 反例 B：链走丢伪样式）。
    ///
    /// `computed` 为本元素已算好的元素样式，伪样式就地挂载。进入时
    /// `self.custom_properties` 为父链继承态，返回时已恢复（块内 save/restore）；
    /// 伪元素求值期本元素是查询容器时临时自链（R4127），返回时弹出。
    /// R3867 帧体量纪律：块内大局部（before/after/marker 等）留在本 helper 帧，
    /// 不占 [`Self::compute_styles_recursive`] 递归帧。
    #[allow(clippy::too_many_arguments)]
    fn attach_pseudo_elements(
        &mut self,
        doc: &Document,
        node: NodeId,
        node_data: &zero_dom::NodeData,
        stylesheets: &[Stylesheet],
        rule_index: &matcher::StylesheetIndex,
        parent_style: Option<&ComputedStyle>,
        computed: &mut ComputedStyle,
        quirks_mode: QuirksMode,
        has_pseudo_rules: bool,
        has_scroll_button_rules: bool,
        has_selection_rules: bool,
        has_first_letter_rules: bool,
        has_first_line_rules: bool,
        has_marker_rules: bool,
        // k136：异种伪元素检索键表（页扫描去重保序；空表页零开销）。
        other_pseudo_keys: &[Box<str>],
        // 45 号 M2：shadow 作用域视图穿线——伪元素路径的宿主段（`:host::before`）
        // 与 slotted 段（`::slotted(x)::before`）收集依赖它定位 shadow 树 sheets。
        shadow_view: Option<&ShadowScopeView>,
    ) {
        let is_q = matches!(
            &node_data.kind,
            NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("q")
        );
        let q_quotes = if is_q {
            // R2856：`<q>` 自动引号按**父元素**的内容语言解析（CSS spec quotes-030：quotes
            // based on the parent language, not the element's own lang——`<q lang="ja">` 在
            // 英语父级中仍用英语 depth-1 单引号，自身 lang 仅影响其子级）；depth = `<q>` 祖先数。
            let depth = count_q_ancestors(doc, node);
            let lang = doc.parent_node(node).and_then(|p| effective_lang(doc, p));
            resolve_q_quotes(&computed.quotes, lang.as_deref(), depth)
        } else {
            None
        };
        let pseudo_node_tag = match &node_data.kind {
            NodeKind::Element(e) => e.local_name(),
            _ => "",
        };
        let pseudo_block_skip = if has_pseudo_rules
            && !is_q
            && !has_first_letter_rules
            && !has_first_line_rules
            && !has_selection_rules
            && !has_scroll_button_rules
            && !(has_marker_rules && pseudo_node_tag.eq_ignore_ascii_case("li"))
            && other_pseudo_keys.is_empty()
            && computed.scroll_marker_group.is_none()
            && parent_style.is_none_or(|p| p.scroll_marker_group.is_none())
            && !pseudo_node_tag.eq_ignore_ascii_case("input")
            && !pseudo_node_tag.eq_ignore_ascii_case("textarea")
            && doc.shadow_root(node).is_none()
            && doc.assigned_slot(node).is_none()
            && doc.get_attribute_str(node, "part").is_none_or(|v| v.is_empty())
        {
            // OPTIMIZATION：本页仅含全局 before/after reset 类伪规则时，整块伪元素
            // 处理（含 elem_style 大对象克隆、容器条目、custom 快照）结果恒零存储；
            // 以同源媒体/容器上下文预收双伪声明判定（无任何其他伪元素产源为前置门），
            // 双端均不涉门则整块跳过（K3 探针 963 元素 1927 次伪计算 → ~38 次）。
            let pseudo_container_pushed = self.container_context_active;
            if pseudo_container_pushed {
                self.container_chain.push(container_entry_for(
                    &*computed,
                    Some(std::sync::Arc::clone(&computed.custom_properties)),
                    element_attrs_snapshot(doc, node),
                    parent_style,
                ));
            }
            let media_ctx = match (self.viewport_width, self.viewport_height) {
                (Some(w), Some(h)) => {
                    let mut ctx = zero_css_parser::media_query::MediaContext::new(w, h);
                    ctx.prefers_color_scheme = self.prefers_color_scheme;
                    ctx.media_type = self.media_type;
                    Some(ctx)
                }
                _ => None,
            };
            let container_ctx = if pseudo_container_pushed {
                container_context_from_chain(&self.container_chain)
            } else {
                None
            };
            let before_decls = matcher::collect_pseudo_gate_declarations_with_media(
                doc,
                node,
                stylesheets,
                rule_index,
                media_ctx.as_ref(),
                container_ctx.as_ref(),
                "before",
            );
            let skip = if pseudo_decls_affect_gate(&before_decls) {
                false
            } else {
                let after_decls = matcher::collect_pseudo_gate_declarations_with_media(
                    doc,
                    node,
                    stylesheets,
                    rule_index,
                    media_ctx.as_ref(),
                    container_ctx.as_ref(),
                    "after",
                );
                !pseudo_decls_affect_gate(&after_decls)
            };
            if pseudo_container_pushed {
                self.container_chain.pop();
            }
            skip
        } else {
            false
        };
        if !pseudo_block_skip && (has_pseudo_rules || is_q) {
            let saved_custom = self.custom_properties.clone();
            let elem_style = computed.clone();
            // R4127（css-conditional-5 §container-queries + css-pseudo-4）：伪元素
            // 的查询容器 = originating element 的最近查询容器**含其自身**——伪元素
            // 不是元素，向上找 container-type 祖先时 originating element 计入
            //（driving: pseudo-elements-002b `#c5::first-letter` @container
            // max-width:300 按 c5 自身 300px 求值，ref 全 green）。元素自身样式的
            // @container 不含自身（R4124 语义，已按父链顶算完），此处为伪元素
            // 求值临时把自身入链，完毕弹出。
            // R4582/k158：伪元素 style 查询容器＝originating element（css-contain-3
            // §style queries——::before 的 @container 查其 originating element）；
            // k158 判据页 #target::before（--x: before）查 #target 命中形。custom
            // 快照 = originating element 最终产物表（elem_style 已是完整级联产物，
            // 含自身声明——先前 None 保守形解开）。
            let pseudo_container_pushed = self.container_context_active;
            if pseudo_container_pushed {
                self.container_chain.push(container_entry_for(
                    &elem_style,
                    Some(std::sync::Arc::clone(&elem_style.custom_properties)),
                    element_attrs_snapshot(doc, node),
                    parent_style,
                ));
            }
            // OPTIMIZATION：页含任一伪元素规则即 has_pseudo_rules=true，旧路径对每元素
            // 无条件计算 ::before/::after 两次完整伪级联（媒体/容器上下文构建 + 候选
            // 匹配 + 大对象克隆；bilibili K3 探针 963 元素 1927 次伪计算）。先以同源
            // 媒体/容器上下文预收双伪元素声明：仅当无 shadow/宿主/slotted/part 额外
            // 来源、非 <q>，且双端声明都不含 content/color/background 族（含 all 与
            // 自定义属性）时，伪样式等价早返默认值（content Normal、color 继承
            // elem_style、bg Transparent）且不触发任何存储门，直接跳过两次伪级联；
            // 全站 `::before,::after` reset 类（box-sizing/tap-highlight 等）即此列。
            let pseudo_ba_skip = if !is_q
                && doc.shadow_root(node).is_none()
                && doc.assigned_slot(node).is_none()
                && doc.get_attribute_str(node, "part").is_none_or(|v| v.is_empty())
            {
                let media_ctx = match (self.viewport_width, self.viewport_height) {
                    (Some(w), Some(h)) => {
                        let mut ctx = zero_css_parser::media_query::MediaContext::new(w, h);
                        ctx.prefers_color_scheme = self.prefers_color_scheme;
                        ctx.media_type = self.media_type;
                        Some(ctx)
                    }
                    _ => None,
                };
                let container_ctx = container_context_from_chain(&self.container_chain);
                let before_decls = matcher::collect_pseudo_gate_declarations_with_media(
                    doc,
                    node,
                    stylesheets,
                    rule_index,
                    media_ctx.as_ref(),
                    container_ctx.as_ref(),
                    "before",
                );
                if pseudo_decls_affect_gate(&before_decls) {
                    false
                } else {
                    let after_decls = matcher::collect_pseudo_gate_declarations_with_media(
                        doc,
                        node,
                        stylesheets,
                        rule_index,
                        media_ctx.as_ref(),
                        container_ctx.as_ref(),
                        "after",
                    );
                    !pseudo_decls_affect_gate(&after_decls)
                }
            } else {
                false
            };
            let before = if pseudo_ba_skip {
                None
            } else {
                Some(*self.compute_element_style_internal(
                    doc,
                    node,
                    stylesheets,
                    rule_index,
                    Some(&elem_style),
                    &saved_custom,
                    quirks_mode,
                    Some("before"),
                    // 45 号 M2：宿主段伪元素（`:host::before`）与 slotted 段伪元素
                    //（`::slotted(x)::before`）经 shadow_view 接线。
                    shadow_view,
                ))
            };
            let after = if pseudo_ba_skip {
                None
            } else {
                Some(*self.compute_element_style_internal(
                    doc,
                    node,
                    stylesheets,
                    rule_index,
                    Some(&elem_style),
                    &saved_custom,
                    quirks_mode,
                    Some("after"),
                    shadow_view,
                ))
            };
            // ::marker 伪元素（CSS Lists 3）：仅 `<li>` 计算（paint_list_marker 同 gate；
            // ZW 以 tag 名 `li` 判定 list-item，非 display:list-item）。继承自本元素 → 默认
            // color 等同本元素；仅当 ::marker 实际改变 content 或 color 时存储（省内存 +
            // paint 仅在 Some 时走覆盖路径，默认 marker 零行为变更）。
            let is_li = matches!(
                &node_data.kind,
                NodeKind::Element(e) if e.local_name().eq_ignore_ascii_case("li")
            );
            if is_li && has_marker_rules {
                // P-g2b：门禁前置（S10 同型）——无 `::marker` 规则时 marker 伪样式
                // 与元素继承态全等（content Normal、color/letter-spacing 继承），
                // 存储 gate 恒 false，跳过逐点等价。
                // R3867 帧体量纪律（R4261 深嵌套页测试实证临界）：持 Box 指针不解引用——
                // `*compute` 会把 3.3KB ComputedStyle 落回本递归帧。
                let marker = self.compute_element_style_internal(
                    doc,
                    node,
                    stylesheets,
                    rule_index,
                    Some(&elem_style),
                    &saved_custom,
                    quirks_mode,
                    Some("marker"),
                    shadow_view,
                );
                // R3911：letter-spacing/word-spacing 等 ::marker 支持的文本属性也触发存储
                //（css-pseudo-4 #content-properties；driving: marker-letter-spacing 显式臂）。
                // k243：font 位同入（::marker 允许 font 属性，css-pseudo-4
                // #content-properties）——paint 消费域不读槽 font_size（marker 字号走
                // originating 元素，text_list marker 绘制），font-only 槽 Some 化三消费
                // 字段（color/variation/letter-spacing）同值＝渲染零变化，仅扩 gCS 第
                // 二参投影读面（attr() font-only invalidation 页形）。
                // <https://drafts.csswg.org/css-pseudo-4/#marker-pseudo>
                if !matches!(marker.content, property::types::ContentComputedValue::Normal)
                    || marker.color != elem_style.color
                    || marker.letter_spacing != elem_style.letter_spacing
                    || marker.font_size != elem_style.font_size
                    || marker.font_weight != elem_style.font_weight
                {
                    computed.marker_pseudo = Some(marker);
                }
            }
            // R5051（css-pseudo-4 §4 placeholder-pseudo）：`::placeholder` 伪样式——
            // 占位文本 paint 默认 UA 灰（engine 兜底），作者 color 需经 owner 存储
            // 传递（≡ R3867 ::marker 模式）。门：带非空 placeholder 属性的文本类
            // input/textarea（≡ R1659 `_` 臂类型集 + textarea）；仅 color 与元素
            // 不同时存储（本切片 paint 只消费 color，未消费属性不入账）。
            let is_placeholder_host = |kind: &NodeKind| -> bool {
                let NodeKind::Element(e) = kind else { return false };
                let tag = e.local_name();
                if tag != "input" && tag != "textarea" {
                    return false;
                }
                if !doc.get_attribute(node, "placeholder").is_some_and(|p| !p.is_empty()) {
                    return false;
                }
                // input 类型集门（≡ R1659 `_` 臂 + 排除不可见/非文本类型）
                if tag == "input" {
                    let itype = doc.get_attribute(node, "type").unwrap_or_default().to_lowercase();
                    !matches!(
                        itype.as_str(),
                        "checkbox"
                            | "radio"
                            | "color"
                            | "submit"
                            | "reset"
                            | "button"
                            | "image"
                            | "hidden"
                            | "file"
                            | "range"
                    )
                } else {
                    true
                }
            };
            let is_placeholder_host = is_placeholder_host(&node_data.kind);
            if is_placeholder_host {
                let ph = self.compute_element_style_internal(
                    doc,
                    node,
                    stylesheets,
                    rule_index,
                    Some(&elem_style),
                    &saved_custom,
                    quirks_mode,
                    Some("placeholder"),
                    shadow_view,
                );
                // k135：background 判据同 before/after 门——Transparent 值探针
                //（background 非 inherited，比 elem_style 会吃 UA 表单默认差而误存，
                // R5052 陷阱同型；见 before 位注）。k244：font 位同入（::placeholder
                // 允许 font/color/background 系属性，css-pseudo-4 §4）——attr()%
                // font-only 声明此前不存槽 → gCS 回落宿主（attr-pseudo-elem-
                // invalidation-2 ::placeholder 键根因）。
                // <https://drafts.csswg.org/css-pseudo-4/#placeholder-pseudo>
                let ph_color_differs = ph.color != elem_style.color;
                if ph_color_differs
                    || !matches!(ph.background_color, ColorValue::Transparent)
                    || ph.font_size != elem_style.font_size
                    || ph.font_weight != elem_style.font_weight
                {
                    // k244 显式性位：槽 font 位入门后 Some 不再蕴含作者 color——
                    // font-only/bg-only 页形槽携宿主继承色，paint 消费门（engine 占位
                    // 字形色）按 placeholder_color_authored 回落 UA 灰。值差＝作者
                    // color 充分证据；同值/歧义形走 collect 探针判作者声明存在性
                    //（R5321 ::selection 位同构），值域 parse_color 门拒绝非法值/
                    // revert 族（R5321 教训：按名裸判会复活 invalid 族；此处 false 只
                    // 回落 UA 灰，与无规则页同形零风险）。探针仅命中存储门且 color
                    // 同值页形（font-only/bg-only），非热路径。
                    computed.placeholder_color_authored = ph_color_differs || {
                        let media_ctx = match (self.viewport_width, self.viewport_height) {
                            (Some(w), Some(h)) => {
                                let mut ctx = zero_css_parser::media_query::MediaContext::new(w, h);
                                ctx.prefers_color_scheme = self.prefers_color_scheme;
                                ctx.media_type = self.media_type;
                                Some(ctx)
                            }
                            _ => None,
                        };
                        let container_ctx = container_context_from_chain(&self.container_chain);
                        matcher::collect_pseudo_declarations_with_media(
                            doc,
                            node,
                            stylesheets,
                            rule_index,
                            media_ctx.as_ref(),
                            container_ctx.as_ref(),
                            "placeholder",
                        )
                        .iter()
                        .any(|(prop, value, ..)| {
                            prop == "color" && zero_css_parser::values::parse_color(value).is_some()
                        })
                    };
                    computed.placeholder_pseudo = Some(ph);
                }
            }
            // R5052（css-pseudo-4 §highlight-selectors）：`::selection` 伪样式——
            // 脚本化选区（reftest harness 回流，照 R4241 focus 模式）的选中行高亮
            // 与字形色需经 owner 存储传递（≡ R5051 ::placeholder 模式）。门：文本类
            // input/textarea（≡ placeholder 宿主类型集再排除 password——paint 侧
            // bullet 逐字符映射选区歧义）；R5054 扩：页面含 `::selection` 规则
            //（has_selection_rules 零成本前置门）时通用元素同存——paint_text 已
            // owner 泛化消费（R5053），display:none/contents 不产盒跳过；存储判据
            // = 作者规则改了 color，或设了非 transparent 背景（不能比 elem_style
            // ——UA 表单默认值是非继承属性，无规则时 pseudo 计算回落 initial 值即
            // 与元素 UA 背景相异，误存）。UA 默认高亮色未实现（FIXME）：无作者
            // 规则不存储，paint 无高亮（零新红——老页面选区渲染零变化）。
            // R5321 扩：值歧义形（transparent/同值声明）以 collect 探针判作者
            // 声明存在性（见下方存储位注）。
            let is_selection_host = |kind: &NodeKind| -> bool {
                let NodeKind::Element(e) = kind else { return false };
                let tag = e.local_name();
                if tag == "textarea" {
                    return true;
                }
                if tag == "input" {
                    let itype = doc.get_attribute(node, "type").unwrap_or_default().to_lowercase();
                    return !matches!(
                        itype.as_str(),
                        "checkbox"
                            | "radio"
                            | "color"
                            | "submit"
                            | "reset"
                            | "button"
                            | "image"
                            | "hidden"
                            | "file"
                            | "range"
                            | "password"
                    );
                }
                // R5054：通用元素（div/span 等）——仅页面含 ::selection 规则时到达
                //（has_selection_rules 前置）；无盒形态跳过。
                if !has_selection_rules {
                    return false;
                }
                !matches!(elem_style.display, DisplayValue::None | DisplayValue::Contents)
            };
            if is_selection_host(&node_data.kind) {
                let sel = self.compute_element_style_internal(
                    doc,
                    node,
                    stylesheets,
                    rule_index,
                    Some(&elem_style),
                    &saved_custom,
                    quirks_mode,
                    Some("selection"),
                    shadow_view,
                );
                // R5065（css-pseudo-4 §highlight-styling）：UA 默认高亮表面——
                // ::selection 规则改动了非 bg/color 高亮属性（text-decoration 族）
                // 而未声明 bg/color 时，未指定面按 UA 默认取 Highlight 背景 +
                // HighlightText 前景（active-selection-014 型）。判据全部后值比较：
                // 作者声明 bg/color（含显式 transparent/同值——011/003/currentcolor
                // 族）→ 不种子；规则无有效声明（invalid/empty——051/053/054 族，
                // 旧模型锁定绿）→ 不种子。kill-switch
                // `ZW_SELECTION_HIGHLIGHT_DEFAULT=0` 回退。
                let highlight_default = crate::env_cache::default_on("ZW_SELECTION_HIGHLIGHT_DEFAULT")
                    && matches!(sel.background_color, ColorValue::Transparent)
                    && sel.color == elem_style.color
                    && (sel.text_decoration_line != elem_style.text_decoration_line
                        || sel.text_decoration_color != elem_style.text_decoration_color
                        || sel.text_decoration_style != elem_style.text_decoration_style);
                let mut sel = sel;
                if highlight_default {
                    if let Some(bg) = zero_css_parser::values::parse_named_color("highlight") {
                        sel.background_color = bg;
                    }
                    if let Some(fg) = zero_css_parser::values::parse_named_color("highlighttext") {
                        sel.color = fg;
                    }
                }
                // R5321（css-pseudo-4 §highlight-cascading）：后值判据不可判别
                // 「作者显式 transparent/同值声明」与「无规则」（同落 Transparent/同
                // color）——此形误不存储 → paint 侧 R5272 UA 默认高亮回落给作者已
                // 声明页再铺 OS 高亮底（driving: selection-background-color-transparent
                // mismatch 型 0 差异 fail；作者声明须压过 UA origin，test 与 notref
                // 必异）。值歧义形才走 collect 探针（≡ R4257 scroll-button 位同构：
                // 媒体+容器链顶），invalid/empty 规则族（051/053/054）探针空维持
                // 不存储旧判。
                let sel_value_differs =
                    sel.color != elem_style.color || !matches!(sel.background_color, ColorValue::Transparent);
                // R5321 值歧义探针（P-g2b 门禁前置）：无 `::selection` 规则时探针
                // collect 必空，sel_stored ≡ sel_value_differs——跳过逐点等价。
                let sel_stored = sel_value_differs
                    || (has_selection_rules && {
                        let media_ctx = match (self.viewport_width, self.viewport_height) {
                            (Some(w), Some(h)) => {
                                let mut ctx = zero_css_parser::media_query::MediaContext::new(w, h);
                                ctx.prefers_color_scheme = self.prefers_color_scheme;
                                ctx.media_type = self.media_type;
                                Some(ctx)
                            }
                            _ => None,
                        };
                        let container_ctx = container_context_from_chain(&self.container_chain);
                        matcher::collect_pseudo_declarations_with_media(
                            doc,
                            node,
                            stylesheets,
                            rule_index,
                            media_ctx.as_ref(),
                            container_ctx.as_ref(),
                            "selection",
                        )
                        .iter()
                        // 只认 background 面的**字面 transparent 值**声明——探针返回
                        // 未过滤的原始声明（未知属性 `foo: bar`、非法值
                        // `background-color: bar`（active-selection-054）、`revert`
                        // 回落 UA origin 都在列，级联期才丢弃），按名或按值域判存会
                        // 复活 invalid/revert 族（corpus 实测 +2 红）；color/decoration
                        // 面已有后值判据覆盖。
                        .any(|(prop, value, ..)| {
                            (prop == "background-color" || prop == "background")
                                && value.trim().eq_ignore_ascii_case("transparent")
                        })
                    });
                if sel_stored {
                    computed.selection_pseudo = Some(sel);
                }
            }
            // R4257（CSS Overflow 5 §scroll-marker-group）：`::scroll-marker-group`
            // 伪元素——元素声明 `scroll-marker-group` 非 none 时计算并存储。组盒的
            // 布局生成（tree.rs before/after 滚动内容）与绘制（paint 伪样式覆盖）
            // 均消费本样式；与 ::marker 同型的「伪样式存 owner ComputedStyle」路径。
            if let Some(pseudo) = &mut computed.scroll_marker_group {
                pseudo.style = self.compute_element_style_internal(
                    doc,
                    node,
                    stylesheets,
                    rule_index,
                    Some(&elem_style),
                    &saved_custom,
                    quirks_mode,
                    Some("scroll-marker-group"),
                    shadow_view,
                );
            }
            // R4261（CSS Overflow 5 §scroll-marker）：`::scroll-marker` per-item 伪元素——
            // 生成主体是 scroll 容器的**子元素**（组盒 per-item 伪盒，group-015 型
            // `#scroller>*::scroll-marker`），故 gate = 父元素声明 scroll-marker-group 非
            // none（本元素自身的组盒声明在上方相位已补齐伪样式，子元素此时可见）。
            // 与 ::marker 同型 owner-存储；仅 content 非 normal 时存储（伪盒无 IFC 文本
            // 语义，仅背景/边框参与布局与绘制——零行为面）。
            // R3867 帧体量纪律：持有 Box 指针不解引用（`*compute` 会把 3.3KB
            // ComputedStyle 落回本递归帧，深嵌套页测试栈顶实证）。
            if parent_style.is_some_and(|p| p.scroll_marker_group.is_some()) {
                let marker = self.compute_element_style_internal(
                    doc,
                    node,
                    stylesheets,
                    rule_index,
                    Some(&elem_style),
                    &saved_custom,
                    quirks_mode,
                    Some("scroll-marker"),
                    shadow_view,
                );
                if !matches!(marker.content, property::types::ContentComputedValue::Normal) {
                    computed.scroll_marker_pseudo = Some(marker);
                }
            }
            // R4262（CSS Overflow 5 §scroll-buttons）：`::scroll-button(<direction>)`
            // per-direction 伪样式——先以裸键 `"scroll-button"` 探针（特异性/普通键 +
            // `*` 通配均命中）判定本元素是否有按钮规则，非空才按 4 个 canonical 方向
            // 各自完整级联（`"scroll-button(<dir>)"` 检索键，`*` 规则经 matcher 通配
            // 并入）。仅 content 非 normal 的方向生成按钮盒（零默认行为面）。Box 直持
            // 不解引用（R3867 帧体量纪律）。探针上下文与 compute_element_style_internal
            // 同构（媒体/容器链顶），@media/@container 内按钮规则不漏探。
            // P-g2b：探针门禁前置——无规则页（has_scroll_button_rules=false）探针
            // collect 必空，先判门再探测（旧形态探针先跑、门控后判，零规则页每
            // 元素白付一轮全量候选匹配）。
            let scroll_button_probe = has_scroll_button_rules && {
                let media_ctx = match (self.viewport_width, self.viewport_height) {
                    (Some(w), Some(h)) => {
                        let mut ctx = zero_css_parser::media_query::MediaContext::new(w, h);
                        ctx.prefers_color_scheme = self.prefers_color_scheme;
                        ctx.media_type = self.media_type;
                        Some(ctx)
                    }
                    _ => None,
                };
                let container_ctx = container_context_from_chain(&self.container_chain);
                !matcher::collect_pseudo_declarations_with_media(
                    doc,
                    node,
                    stylesheets,
                    rule_index,
                    media_ctx.as_ref(),
                    container_ctx.as_ref(),
                    "scroll-button",
                )
                .is_empty()
            };
            if scroll_button_probe {
                const SCROLL_BUTTON_DIRECTIONS: [&str; 4] = ["block-start", "block-end", "inline-start", "inline-end"];
                let mut buttons = Vec::new();
                for (slot, dir) in SCROLL_BUTTON_DIRECTIONS.iter().enumerate() {
                    let style = self.compute_element_style_internal(
                        doc,
                        node,
                        stylesheets,
                        rule_index,
                        Some(&elem_style),
                        &saved_custom,
                        quirks_mode,
                        Some(&format!("scroll-button({dir})")),
                        shadow_view,
                    );
                    if !matches!(style.content, property::types::ContentComputedValue::Normal) {
                        buttons.push((slot as u8, style));
                    }
                }
                if !buttons.is_empty() {
                    computed.scroll_buttons = Some(Box::new(property::types::ScrollButtonsPseudo { buttons }));
                    SCROLL_PSEUDO_PRESENT.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            // ::first-letter 伪元素（CSS2 §5.12.2）：样式作用于块容器首个格式化行的首字母
            //（穿透嵌套 inline，first-letter-nested-001..007 族）。compute_element_style_internal
            // 的伪元素收集对 first-letter 通用（PseudoElementSelector::Standard 路由已存在）。
            // 先廉价探测是否有 `::first-letter` 声明匹配——compute 内部对空匹配返回
            // ComputedStyle::default()（color 黑），无法与「真实声明把 color 设为黑」之外的
            // 无匹配路径区分（background-image-first-line 回归：同页 ::first-line 规则使
            // has_pseudo_rules 为真 → 对 color:transparent 元素存了 default 黑 → 首字符变黑）。
            // 探测为空直接跳过（零存储零 paint 影响）；非空才走完整级联（届时 compute 重复
            // 收集一次——仅 ::first-letter 真实使用的页面，罕见路径）。
            // 存储 gate = color ≠ 元素 color（paint 侧当前切片只应用 color；font/metrics 类
            // 需 IFC 分词切片改几何，FIXME 挂账不存储）。
            // **帧体量纪律（R3867）**：本块抽为独立 helper——compute_styles_recursive 的 debug
            // 栈帧已 ~90KB（20 层嵌套即触 2MB 测试线程栈顶），帧内任何新增大局部（哪怕位于
            // 运行时不可达分支）都会把 test_pipeline_deeply_nested_html 推过临界。helper 的
            // 局部进 helper 自己的帧。
            // P-g2b：门禁前置——无 `::first-letter` 规则时 collect-空探测必 None，
            // 跳过逐点等价（探测成本前移到每帧一次的规则扫描）。
            // R5258（CSS2 §5.12.1）：`::first-line` 伪样式先于 `::first-letter` 计算，
            // 使 `::first-letter` 依 CSS Pseudo-Elements 4 §2.2 从 `::first-line` 继承。
            // https://drafts.csswg.org/css-pseudo-4/#first-letter-styling
            if has_first_line_rules
                && let Some(fline) = self.compute_first_line_pseudo(
                    doc,
                    node,
                    stylesheets,
                    rule_index,
                    &elem_style,
                    &saved_custom,
                    quirks_mode,
                    shadow_view,
                )
            {
                computed.first_line_pseudo = Some(fline);
            }
            if has_first_letter_rules
                && let Some(fl) = self.compute_first_letter_pseudo(
                    doc,
                    node,
                    stylesheets,
                    rule_index,
                    &elem_style,
                    computed.first_line_pseudo.as_deref(),
                    &saved_custom,
                    quirks_mode,
                    shadow_view,
                )
            {
                computed.first_letter_pseudo = Some(fl);
            }
            // k136（css-shadow-1 §5.4 缀后伪元素 × css-pseudo-4 异种伪元素 gCS 读面）：
            // ::backdrop/::details-content/::file-selector-button/::grammar-error/
            // ::highlight(name)/::search-text/::spelling-error/::target-text 伪样式
            // 存储。检索键表门（页扫描，空表页零开销）→ 每键一次 compute（伪元素
            // 空匹配早退门回落 originating 元素自身样式）→ 存储门（color 相异或
            // 背景非透明——background 非 inherited 不可比 elem_style，R5052 表单
            // 默认陷阱同型；k135 三门同型）。键 = 归一小写名（函数形带实参全形，
            // 见 [`other_pseudo_key`]）。消费面 = gCS 第二参投影读取
            //（serialize_pseudo_element_property 按 exact-key 查表）；无 paint/
            // 布局消费（伪盒未生成——::part 伪元素盒布局域 FIXME(k136+) 挂账）。
            // R3867 帧体量纪律：Vec 局部仅在存储命中时分配。
            if !other_pseudo_keys.is_empty() {
                let mut other_slots: Vec<(Box<str>, Box<ComputedStyle>)> = Vec::new();
                for key in other_pseudo_keys {
                    // k509：listbox select 无 picker 盒（box type 随 size/multiple
                    // 属性，HTML 渲染 §the-select-element-2）——不参与
                    // `::picker(select)` 槽计算，作者规则不命中、gCS 第二参读回落
                    // 宿主样式（box-type 语料 sized/multiple 断言面）。
                    if &**key == "picker(select)" && select_is_listbox_form(doc, node) {
                        continue;
                    }
                    let st = self.compute_element_style_internal(
                        doc,
                        node,
                        stylesheets,
                        rule_index,
                        Some(&elem_style),
                        &saved_custom,
                        quirks_mode,
                        Some(key),
                        shadow_view,
                    );
                    // k243：门 +font 位（font_size/font_weight 差异也存储）——k135 bg
                    // 位/k242 first-letter/line 槽门同型；attr()% font-only 声明此前不
                    // 存槽 → gCS 回落宿主。k509 +appearance 位——`::picker(select)`
                    // 的 `appearance: base-select` 声明（仅改 appearance 不动色/字面）
                    // 此前不存槽 → gCS 回落宿主样式。other_pseudos 无 paint/布局消费
                    //（k136 注，伪盒未生成）＝门扩展零行为面，纯 gCS 第二参投影读面。
                    // <https://drafts.csswg.org/css-pseudo-4/#pseudo-element>
                    if st.color != elem_style.color
                        || !matches!(st.background_color, ColorValue::Transparent)
                        || st.font_size != elem_style.font_size
                        || st.font_weight != elem_style.font_weight
                        || st.appearance != elem_style.appearance
                    {
                        other_slots.push((Box::from(&**key), st));
                    }
                }
                if !other_slots.is_empty() {
                    computed.other_pseudos = Some(Box::new(other_slots));
                }
            }
            self.custom_properties = saved_custom;

            // R3806：Url（content:url() 图片）也保留——pipeline inject_pseudo_text_nodes
            // 据此注入 <img>（R1988 机制），旧 gate 漏 Url 致 ::before/::after content:url()
            // 整体失配（content-004 族 driving）。
            // R5340：单值 Counters（`content: counters(c, ".", style)`，CSS Lists 3
            // §counter-functions）同样保留——旧 gate 漏该臂致伪元素整体无生成内容
            //（counter-hebrew-nested driving；多 item List 形态经 List 臂本就保留）。
            if let Some(before) = before {
                if matches!(
                    before.content,
                    property::types::ContentComputedValue::String(_)
                        | property::types::ContentComputedValue::Attr(_)
                        | property::types::ContentComputedValue::Counter { .. }
                        | property::types::ContentComputedValue::Counters { .. }
                        | property::types::ContentComputedValue::List(_)
                        | property::types::ContentComputedValue::Url(_)
                ) {
                    computed.before_pseudo = Some(Box::new(before));
                } else if is_q
                    && matches!(before.content, property::types::ContentComputedValue::Normal)
                    && let Some((open, _)) = &q_quotes
                {
                    let mut b = before.clone();
                    b.content = property::types::ContentComputedValue::String(open.clone());
                    computed.before_pseudo = Some(Box::new(b));
                }
                // k133（css-shadow-parts §3.2.2 判据面：pseudo-elements-after-part gCS
                // 断言读 `::part(x)::before { color }` 无 content 形）：无 content 生成
                // 但伪样式 ≠ originating 元素样式（color 面首驱）时也存储——gCS 第二参
                // 投影读取依赖存储槽（serialize_pseudo_element_property）。R3867 marker
                // diff 门同型：无差异不存（帧体量纪律不变），layout/paint 合成门仍以
                // content ≠ Normal 驱动（纯 color 存储不生成盒，零行为面）。
                // k135（css-shadow-parts 同页 background 读形 `::part(x)::before
                // { background: ... }`）：background 判据不比 elem_style——background-color
                // 非 inherited，无规则伪计算回落 initial（Transparent）即可能与元素 UA
                // 背景相异而误存（R5052 表单默认陷阱同型）——用 Transparent 值探针，
                // 作者规则设非透明背景才存（R5065 selection 门先例同型）。
                else if before.color != elem_style.color
                    || !matches!(before.background_color, ColorValue::Transparent)
                    || before.margin_left != elem_style.margin_left
                    || before.margin_right != elem_style.margin_right
                    || before.margin_top != elem_style.margin_top
                    || before.margin_bottom != elem_style.margin_bottom
                {
                    computed.before_pseudo = Some(Box::new(before));
                }
            }
            if let Some(after) = after {
                if matches!(
                    after.content,
                    property::types::ContentComputedValue::String(_)
                        | property::types::ContentComputedValue::Attr(_)
                        | property::types::ContentComputedValue::Counter { .. }
                        | property::types::ContentComputedValue::Counters { .. }
                        | property::types::ContentComputedValue::List(_)
                        | property::types::ContentComputedValue::Url(_)
                ) {
                    computed.after_pseudo = Some(Box::new(after));
                } else if is_q
                    && matches!(after.content, property::types::ContentComputedValue::Normal)
                    && let Some((_, close)) = &q_quotes
                {
                    let mut a = after.clone();
                    a.content = property::types::ContentComputedValue::String(close.clone());
                    computed.after_pseudo = Some(Box::new(a));
                }
                // k133：after diff 门同 before（见上注；is_q 引号臂优先）。k135：background
                // 判据同 before——Transparent 值探针（见 before 位注，不比 elem_style）。
                else if after.color != elem_style.color
                    || !matches!(after.background_color, ColorValue::Transparent)
                    || after.margin_left != elem_style.margin_left
                    || after.margin_right != elem_style.margin_right
                    || after.margin_top != elem_style.margin_top
                    || after.margin_bottom != elem_style.margin_bottom
                {
                    computed.after_pseudo = Some(Box::new(after));
                }
            }
            // k158：伪元素 originating element 恒入链（1150 区 push 对称弹）。
            if pseudo_container_pushed {
                self.container_chain.pop();
            }
        } // if has_pseudo_rules || is_q（S10）
        // R5258 切片 2（css-pseudo-4 §first-line-inheritance）：首格式行 inline 后代
        // 从祖先块的 `::first-line` 伪样式继承可继承属性——本切片只传播 color
        //（bg-image 渐变的 currentcolor 经元素 color 解析随之，driving:
        // linear-gradient-currentcolor-first-line）。判据 = 解析 color == 父 color
        //（≈继承、无显式声明），显式 `span { color }` 声明自然胜出。流外盒
        //（float / absolute / fixed）不参与行内格式化，不传播。跨行 inline 的次行
        // 本应回落元素值——style 期无法按行分裂，整随伪样式（FIXME：paint 期按行
        // 拆分挂账）；仅直亲传播，中间块容器不穿透（深结构域 FIXME）。
        if matches!(computed.display, property::types::DisplayValue::Inline)
            && matches!(computed.float, zero_css_parser::values::FloatValue::None)
            && !matches!(
                computed.position,
                property::types::PositionValue::Absolute | property::types::PositionValue::Fixed
            )
            && let Some(parent) = parent_style
            && let Some(fl) = &parent.first_line_pseudo
            && computed.color == parent.color
        {
            computed.color = fl.color.clone();
        }
    }

    /// 递归计算样式。
    #[allow(clippy::too_many_arguments)]
    fn compute_styles_recursive(
        &mut self,
        doc: &Document,
        node: NodeId,
        stylesheets: &[Stylesheet],
        rule_index: &matcher::StylesheetIndex,
        parent_style: Option<&ComputedStyle>,
        parent_custom: &CustomProperties,
        styles: &mut HashMap<NodeId, ComputedStyle>,
        quirks_mode: QuirksMode,
        has_pseudo_rules: bool,
        has_scroll_button_rules: bool,
        has_selection_rules: bool,
        has_first_letter_rules: bool,
        has_first_line_rules: bool,
        has_marker_rules: bool,
        // k136：异种伪元素检索键表（页扫描去重保序；空表页零开销，见
        // [`stylesheet_other_pseudo_keys`]）。
        other_pseudo_keys: &[Box<str>],
        key_mode: StyleKeyCacheMode,
        style_cache: &mut std::collections::HashMap<std::rc::Rc<StyleKey>, ComputedStyle>,
        delay_parent_insert: bool,
        parent_key: Option<std::rc::Rc<StyleKey>>,
        // R4322：父链属性指纹——从根到本元素父的 (tag, attrs) 逐级哈希累积。
        // 本元素不可键时，子元素键以它为 unkeyed_parent_chain 组件。
        chain_hash: u64,
        // s168：shadow 作用域视图——子代下降遇 ShadowRoot 时切级联源（见
        // [`Self::compute_styles_with_shadow`]）。
        shadow_view: &ShadowScopeView,
        // WithAttrs 模式键域属性名（样式表引用 ∪ style ∪ presentational）——
        // Off/Base 模式不读；全量路径每帧一次求值下行共享，增量路径自 prepared。
        key_attr_names: Option<&std::collections::HashSet<String>>,
        // WithVars + 位次伪类页：键需 own-sibling-index 组件（调用方按样式表集判定）。
        sibling_pos_in_key: bool,
    ) {
        let node_data = match doc.get(node) {
            Some(n) => n,
            None => return,
        };

        // 判断是否为元素节点
        let is_element = matches!(&node_data.kind, NodeKind::Element(_));

        // S11：样式键缓存——三态键域（见 [`StyleKeyCacheMode`]）。Base：属性仅
        // class/id 的元素可键（style 属性与 presentational hints 属性都是键外依赖）；
        // WithAttrs：键携引用属性值，任意元素可键。父无键（Off 模式父/属性超集）时
        // 子元素禁用缓存（继承链不完整；WithAttrs 父恒可键不触发）。声明在
        // is_element 块外供子节点循环使用。
        let mut cache_key: Option<std::rc::Rc<StyleKey>> = None;
        // Keep the large value off recursive stack frames; deeply nested pages
        // otherwise overflow before the delayed insert can unwind.
        let mut delayed_style: Option<Box<ComputedStyle>> = None;

        // 只为元素节点计算样式
        if is_element {
            // t-g2b impl-010：元素级总时长（含 S11 键查/匹配/级联/伪元素挂载）。
            let elem_t = (DFS_DIAG_ON.get().copied() == Some(true)).then(std::time::Instant::now);
            // R4322：父不可键（class/id 外属性）→ parent=None 丢失继承链，
            // 改用 unkeyed_parent_chain（祖先属性链指纹）刻画继承态——同构父链
            // 同指纹（S11 跨子树复用保住），异构父链异指纹（碰撞消除）。
            cache_key = match key_mode {
                StyleKeyCacheMode::Off => None,
                StyleKeyCacheMode::Base => match &node_data.kind {
                    NodeKind::Element(e)
                        if e.attributes.iter().all(|a| {
                            let n = a.name.local.as_ref();
                            n == "class" || n == "id"
                        }) =>
                    {
                        let unkeyed = if parent_key.is_some() { 0 } else { chain_hash };
                        Some(std::rc::Rc::new(StyleKey::from_element(e, parent_key.clone(), unkeyed)))
                    }
                    _ => None,
                },
                // WithAttrs/WithVars 同键形：键域属性名集来源不同（attr 引用集 vs
                // 同集——var 页 attr 选择器引用名同样入集，style/presentational 恒入），
                // 键形一致即两模式间无碰撞面（页面单一模式，跨模式复用不存在）。
                StyleKeyCacheMode::WithAttrs | StyleKeyCacheMode::WithVars => {
                    match (&node_data.kind, key_attr_names) {
                        (NodeKind::Element(e), Some(names)) => {
                            // 两放宽模式父恒可键（任意元素入键）→ unkeyed 恒 0；
                            // 防御分支保留 chain_hash（模式组合约束由调用方保证）。
                            let unkeyed = if parent_key.is_some() { 0 } else { chain_hash };
                            let k = StyleKey::from_element_with_attrs(
                                e,
                                names,
                                if sibling_pos_in_key {
                                    // 位次伪类页：own (元素序, 同类型序) 入键闭合
                                    // :first-child/:nth-of-type 等键外依赖。
                                    let mut pos_el = 0u32;
                                    let mut pos_type = 0u32;
                                    if let Some(p) = doc.parent_node(node) {
                                        let tag = e.name.local.to_ascii_lowercase();
                                        for c in doc.child_nodes(p) {
                                            if let Some(zero_dom::NodeKind::Element(ce)) = doc.get(c).map(|n| &n.kind) {
                                                pos_el += 1;
                                                if ce.name.local.to_ascii_lowercase() == tag {
                                                    pos_type += 1;
                                                }
                                                if c == node {
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                    (pos_el, pos_type)
                                } else {
                                    (0, 0)
                                },
                                parent_key.clone(),
                                unkeyed,
                            );
                            Some(std::rc::Rc::new(k))
                        }
                        _ => None,
                    }
                }
            };
            let mut computed = match cache_key.as_ref().and_then(|k| style_cache.get(k).cloned()) {
                Some(c) => {
                    // K3 探针（T105）：键缓存命中计数（跳过整段元素计算，不进 elements）。
                    probe::note_style_cache_hit();
                    c
                }
                None => {
                    let c = self.compute_element_style_internal(
                        doc,
                        node,
                        stylesheets,
                        rule_index,
                        parent_style,
                        parent_custom,
                        quirks_mode,
                        None,
                        // 45 号 M1：主走查携带 shadow 作用域视图——元素为 shadow host 时
                        // 收集宿主段级联段（:host 族声明，tree_context=1 排序轴）。
                        Some(shadow_view),
                    );
                    if let Some(k) = &cache_key {
                        style_cache.insert(k.clone(), (*c).clone());
                    }
                    *c
                }
            };
            // 计算伪元素（::before/::after）：继承自本元素的计算样式。save/restore
            // custom_properties 以防伪元素规则定义的 var 污染后续子元素继承。
            // compute_element_style_internal 在无匹配规则时早返默认（content:Normal），
            // 故无伪元素规则的元素仅多 2 次（廉价的）声明收集。
            //
            // 性能门禁优化 S10（2026-08-08）：样式表无任何伪元素规则时，伪元素
            // 计算恒为默认值——直接跳过整块（每元素省 2 次全规则扫描）。`<q>` 元素
            // 的自动引号注入依赖 before/after 默认对象（content:Normal 时注入），
            // 故 q 元素保留原路径。
            // 伪元素计算与挂载抽为共享 helper（延续 R3867 帧体量纪律：大局部进
            // helper 自身帧）；增量祖先链恢复走同一段代码——两条路径必须产出
            // 一致的伪样式与容器上下文（incremental-rendering-oracle 反例 B）。
            self.attach_pseudo_elements(
                doc,
                node,
                node_data,
                stylesheets,
                rule_index,
                parent_style,
                &mut computed,
                quirks_mode,
                has_pseudo_rules,
                has_scroll_button_rules,
                has_selection_rules,
                has_first_letter_rules,
                has_first_line_rules,
                has_marker_rules,
                other_pseudo_keys,
                // 45 号 M2：伪元素路径 shadow 段收集（:host::before / ::slotted(x)::before）。
                Some(shadow_view),
            );
            if delay_parent_insert {
                delayed_style = Some(Box::new(computed));
            } else {
                styles.insert(node, computed);
            }
            if let Some(t) = elem_t {
                DFS_DIAG_ELEM_US.fetch_add(t.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
                DFS_DIAG_ELEMS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }

        // 收集子节点列表
        let children = doc.child_nodes(node);
        if children.is_empty() {
            if let Some(computed) = delayed_style {
                styles.insert(node, *computed);
            }
            return;
        }

        // 对于子节点：如果当前节点是元素节点且有计算样式，
        // 需要从 styles 中取出作为 parent_style。
        // OPTIMIZATION: keep the owned style local and lend it directly to
        // child recursion instead of cloning it back from the result map.
        let cloned_style = if !delay_parent_insert && is_element {
            styles.get(&node).cloned()
        } else {
            None
        };
        let parent_ref = delayed_style.as_deref().or(cloned_style.as_ref()).or(parent_style);

        // 子元素继承当前元素已解析的自定义属性（自定义属性是继承属性）。
        // 非元素节点不计算样式，其子节点沿用 parent_custom（隔代继承到最近元素祖先）。
        // 注意：必须在进入子树前一次性捕获，因为递归会覆写 self.custom_properties。
        let current_custom = if is_element {
            self.custom_properties.clone()
        } else {
            // 非元素节点：父链传入的是共享 Arc（DF-1 返修后全链穿线 &CustomProperties）
            // ——Arc 克隆共享（旧 `CustomProperties::new(parent.clone())` 是全量深拷贝，
            // 与注释宣称相反；文本节点密集页同样逐节点膨胀）。
            parent_custom.clone()
        };

        // R4124（css-conditional-5 §container-queries）：容器链按父链下行维护，
        // 子树内 @container 按链求值，子树退出弹出（最近容器语义）。尺寸静态推导：
        // 容器 content 尺寸取**本元素显式 Px 声明**（width/height: Px → content 或
        // border-box 减可解析框），否则 None（unknown 轴 → 条件 false，规范行为）；
        // container-type: inline-size 的高度轴恒 None。
        // 本元素自身样式已在上方用**父链顶**计算完（规范：元素自身的 @container 规则
        // 查询祖先容器，不含自己），此处 push 不影响本元素。
        // R4582/k158（css-contain-3 §style queries）：style query 不要求 containment
        // ——**任何祖先元素都是 style 查询容器**，全元素入链（is_size 仅尺寸语义
        // 资格：尺寸查询/cq 单位走 find(is_size)、style_named 只收具名——非容器
        // 条目对两通道不可见；无名 style 条件 nearest_custom 取链顶＝最近祖先，
        // k158 判据页 #parent 无 type/name 命中形）；custom 快照 = 本元素已解析的
        // 自定义属性（含自身声明，与子元素继承同源 current_custom）。
        let pushed_container = (self.container_context_active && is_element)
            .then(|| {
                let elem_style = delayed_style.as_deref().or_else(|| styles.get(&node))?;
                Some(container_entry_for(
                    elem_style,
                    // R5114：current_custom 已是共享 Arc，直传（旧径在此处克隆全量 map）。
                    Some(std::sync::Arc::clone(&current_custom)),
                    element_attrs_snapshot(doc, node),
                    parent_style,
                ))
            })
            .flatten();
        if let Some(entry) = &pushed_container {
            self.container_chain.push(entry.clone());
            // k131 Face C 续（css-contain-3 §container-queries ×CSS Shadow §3.3
            // flat tree）：容器节点 push 后链快照——slotted 元素容器链按 flat tree
            // 语义取 slot 位快照（slot 的最近容器祖先快照＝全量祖先容器链，节点
            // 键兼作「本节点是容器」判定，delay_parent_insert 下 styles 表缺席
            // 不影响）。快照换代清空见 compute 各入口。
            self.container_chain_snapshots
                .insert(node, self.container_chain.clone());
        }

        // R4322：子元素的祖先属性链指纹 = 本元素（tag, attrs）混入父链指纹。
        // 本元素不可键时它刻画子元素继承态的全部来源（cache_safe 已排除
        // 属性选择器/伪类/伪元素等键外依赖）。
        let child_chain = Self::mix_chain_hash(chain_hash, node_data);
        // 45 号 M2/R5（CSS Shadow §3.3 flat tree 继承）：子循环两遍走——ShadowRoot
        // 子树先行，slot 元素的样式/自定义属性先于 slotted light 子写入 styles 表
        //（slotted 元素继承自 originating slot，见 light 遍历的 slotted 分支）；
        // light 子保持文档序，shadow 树内文档序不变。非 shadow 页（无 ShadowRoot
        // 子）filter 恒空，首遍零行为、次遍全序——与旧单遍形态逐步等价。
        for child in children
            .iter()
            .copied()
            .filter(|&c| matches!(doc.get(c).map(|n| &n.kind), Some(NodeKind::ShadowRoot(_))))
        {
            // s168：ShadowRoot 边界切换级联源——shadow 子树只用本树样式表
            //（CSS Scoping：文档表不匹配 shadow 内容；无记录/空表 = UA + host
            // 继承，ShadowRoot 节点非元素不产样式，继承链经 parent_ref 自然贯通）。
            let (child_sheets, child_index) = shadow_view.for_root(child);
            self.compute_styles_recursive(
                doc,
                child,
                child_sheets,
                child_index,
                parent_ref,
                &current_custom,
                styles,
                quirks_mode,
                has_pseudo_rules,
                has_scroll_button_rules,
                has_selection_rules,
                has_first_letter_rules,
                has_first_line_rules,
                has_marker_rules,
                other_pseudo_keys,
                // ShadowRoot 子树键域跟随本层模式：WithAttrs 属性名集为文档级
                // 引用集（shadow 表在完整路径判定时并入；增量路径无 shadow 输入）。
                key_mode,
                style_cache,
                delay_parent_insert,
                cache_key.clone(),
                child_chain,
                shadow_view,
                key_attr_names,
                sibling_pos_in_key,
            );
        }
        for child in children
            .iter()
            .copied()
            .filter(|&c| !matches!(doc.get(c).map(|n| &n.kind), Some(NodeKind::ShadowRoot(_))))
        {
            // light 子沿用当前作用域（文档表规则）。
            let (child_sheets, child_index) = (stylesheets, rule_index);
            // 45 号 M2/R5：被分配到 slot 的 light 子继承自 slot（CSS Shadow §3.3
            // flat tree：slotted 元素从 originating slot 继承样式与自定义属性——
            // 首遍 shadow 子树遍历已把 slot 结果写入 styles 表，此处克隆出借，
            // 规避 styles 可变借用冲突）。样式键缓存禁用：StyleKey 的 parent_key
            // 刻画 light 父链，slotted 继承链经 slot，跨上下文复用会错命中。
            // 分配表空（非 shadow 页常态）assigned_slot 快返 None，零开销回落。
            let child_slot = doc.assigned_slot(child);
            let slot_style = child_slot.and_then(|slot| styles.get(&slot).cloned());
            let (child_parent_style, child_parent_custom, child_key_mode) = if let Some(ref slot_computed) = slot_style
            {
                (
                    Some(slot_computed),
                    &slot_computed.custom_properties,
                    StyleKeyCacheMode::Off,
                )
            } else {
                (parent_ref, &current_custom, key_mode)
            };
            // k131 Face C 续（css-contain-3 §container-queries ×CSS Shadow §3.3）：
            // slotted 元素容器链按 **flat tree** 语义——本元素子树 descent 换成
            // slot 位 flat 容器链（含本元素 @container 条件收集与函数体求值站），
            // 子树退出复原 home 链。无 slot 页 assigned_slot 快返 None，零开销
            // 回落；flat 路径无容器＝空链（规范语义，不回落 home 链）。
            let flat_chain_override = child_slot.map(|slot| self.flat_container_chain_for_slot(doc, slot));
            let restored_flat_chain = flat_chain_override.map(|fc| std::mem::replace(&mut self.container_chain, fc));
            self.compute_styles_recursive(
                doc,
                child,
                child_sheets,
                child_index,
                child_parent_style,
                child_parent_custom,
                styles,
                quirks_mode,
                has_pseudo_rules,
                has_scroll_button_rules,
                has_selection_rules,
                has_first_letter_rules,
                has_first_line_rules,
                has_marker_rules,
                other_pseudo_keys,
                child_key_mode,
                style_cache,
                delay_parent_insert,
                cache_key.clone(),
                child_chain,
                shadow_view,
                key_attr_names,
                sibling_pos_in_key,
            );
            if let Some(orig) = restored_flat_chain {
                self.container_chain = orig;
            }
        }
        if pushed_container.is_some() {
            self.container_chain.pop();
        }
        if let Some(computed) = delayed_style {
            styles.insert(node, *computed);
        }
    }

    /// R3867：`::first-letter`（CSS2 §5.12.2）伪元素计算——独立 helper 保持
    /// R5258（CSS2 §5.12.1）：`::first-line` 伪样式计算——镜像
    /// [`Self::compute_first_letter_pseudo`]：collect 空 → None（零存储零 paint
    /// 影响）；非空走完整级联，color 或 background-color 与元素不同才存储
    ///（R5320 补 background-color 位，帧体量纪律 R3867 同款独立 helper，
    /// 不占 [`Self::compute_styles_recursive`] 的 debug 栈帧体量）。
    #[allow(clippy::too_many_arguments)]
    fn compute_first_line_pseudo(
        &mut self,
        doc: &Document,
        element: NodeId,
        stylesheets: &[Stylesheet],
        rule_index: &matcher::StylesheetIndex,
        elem_style: &ComputedStyle,
        parent_custom: &CustomProperties,
        quirks_mode: QuirksMode,
        // k136：shadow 作用域视图下传——`::part(x)::first-line` 缀后形收集经
        // compute_element_style_internal 的 part 段（1.3，k133 双通道）需要
        // view.for_root/for_document 取表；None 时 part 段收集恒空＝part 通道
        // 结构性缺席（interaction-with-pseudo-elements / pseudo-elements-after-part
        // 判据页 driving）。
        shadow_view: Option<&ShadowScopeView>,
    ) -> Option<Box<ComputedStyle>> {
        let fl_media_ctx = match (self.viewport_width, self.viewport_height) {
            (Some(w), Some(h)) => {
                let mut ctx = zero_css_parser::media_query::MediaContext::new(w, h);
                ctx.prefers_color_scheme = self.prefers_color_scheme;
                ctx.media_type = self.media_type;
                Some(ctx)
            }
            _ => None,
        };
        // k136：探针放宽——标准伪元素通道声明非空，或元素带 part 属性（廉价
        // attr 检查）即进入级联。part 通道是否真有 `::part(x)::first-line` 声明
        // 由 compute 的早退门裁决（全段空＝早退回落元素样式 → 存储门
        // color/bg 恒等 → 不存），无需在此复刻 1.3 段双通道走查。
        let has_part_attr = doc.get_attribute_str(element, "part").is_some_and(|v| !v.is_empty());
        // 探针容器上下文同 first-letter 探针（R4127 自身入链口径）——恒 None
        // 会使 @container 内 ::first-line 规则对探针不可见，与完整 compute 分歧。
        let fl_container_ctx = container_context_from_chain(&self.container_chain);
        if matcher::collect_pseudo_declarations_with_media(
            doc,
            element,
            stylesheets,
            rule_index,
            fl_media_ctx.as_ref(),
            fl_container_ctx.as_ref(),
            "first-line",
        )
        .is_empty()
            && !has_part_attr
        {
            return None;
        }
        let first_line = *self.compute_element_style_internal(
            doc,
            element,
            stylesheets,
            rule_index,
            Some(elem_style),
            parent_custom,
            quirks_mode,
            Some("first-line"),
            shadow_view,
        );
        // R5320（CSS2 §5.12.1 切片 2 bg 位）：background-color 与元素不同也
        // 存储——bg-only 页（`p:first-line { background: green }`）此前 None
        // → paint 侧无伪样式可取（c25-pseudo-elmnt-000 driving）。
        // k242（css-values-5 §tree-counting）：font 位——font-size/font-weight
        // 差异也存储（gCS 第二参投影读面依赖槽；paint 侧 font 消费仍是 IFC
        // 分词切片域 FIXME 挂账不变，storage 仅扩 gCS 读面零 paint 行为）。
        // sibling-function-invalidation ::first-line font 位 driving。
        (first_line.color != elem_style.color
            || first_line.background_color != elem_style.background_color
            || first_line.font_size != elem_style.font_size
            || first_line.font_weight != elem_style.font_weight)
            .then(|| Box::new(first_line))
    }

    /// `::first-letter` 伪样式计算抽为独立 helper，不占
    /// [`Self::compute_styles_recursive`] 的 debug 栈帧体量（该帧已 ~90KB，深嵌套页
    /// 逼近 2MB 测试线程栈顶；见调用点「帧体量纪律」注释）。
    ///
    /// 无 `::first-letter` 声明匹配时返回 `None`（compute 内部对空匹配返回 default，
    /// 无法与真实声明区分——background-image-first-line 回归：同页 `::first-line`
    /// 规则使 has_pseudo_rules 为真，default 黑被误存为伪元素色 → color:transparent
    /// 元素首字符被染黑）。故先廉价探测声明非空，再走完整级联。
    #[allow(clippy::too_many_arguments)]
    fn compute_first_letter_pseudo(
        &mut self,
        doc: &Document,
        element: NodeId,
        stylesheets: &[Stylesheet],
        rule_index: &matcher::StylesheetIndex,
        elem_style: &ComputedStyle,
        first_line_style: Option<&ComputedStyle>,
        parent_custom: &CustomProperties,
        quirks_mode: QuirksMode,
        // k136：同 [`Self::compute_first_line_pseudo`]——part 通道 plumbing。
        shadow_view: Option<&ShadowScopeView>,
    ) -> Option<Box<ComputedStyle>> {
        let fl_media_ctx = match (self.viewport_width, self.viewport_height) {
            (Some(w), Some(h)) => {
                let mut ctx = zero_css_parser::media_query::MediaContext::new(w, h);
                ctx.prefers_color_scheme = self.prefers_color_scheme;
                ctx.media_type = self.media_type;
                Some(ctx)
            }
            _ => None,
        };
        // k136：探针放宽同 first-line——part 属性廉价门（`::part(x)::first-letter`
        // 缀后形收集由 compute part 段裁决，早退门＋存储门兜底）。
        let has_part_attr = doc.get_attribute_str(element, "part").is_some_and(|v| !v.is_empty());
        // 探针容器上下文同 placeholder/selection/scroll-button 探针（originating
        // element 已由 attach 入链，R4127）——恒 None 会使 @container 内伪元素
        // 规则对探针恒不可见（条件求值 false→collect 空→早退），与完整 compute
        //（链顶构建 ctx）逐点分歧（DF-1 回归：@container ::first-letter 不存储）。
        let fl_container_ctx = container_context_from_chain(&self.container_chain);
        if matcher::collect_pseudo_declarations_with_media(
            doc,
            element,
            stylesheets,
            rule_index,
            fl_media_ctx.as_ref(),
            fl_container_ctx.as_ref(),
            "first-letter",
        )
        .is_empty()
            && !has_part_attr
        {
            return None;
        }
        let inherit_parent = first_line_style.unwrap_or(elem_style);
        let first_letter = *self.compute_element_style_internal(
            doc,
            element,
            stylesheets,
            rule_index,
            Some(inherit_parent),
            parent_custom,
            quirks_mode,
            Some("first-letter"),
            shadow_view,
        );
        // k136：bg 位（镜像 R5320 first-line 切片 2）——bg-only 判据页
        //（pseudo-elements-after-part `::part(mypart)::first-letter { background }`
        // gCS 读形）此前 color-only 门不存。paint 侧 bg 消费自带 Transparent
        // 过滤（first_letter_bg_color filter），透明 bg 误存无行为面。
        // k242：font 位同 first-line（font-size/font-weight 差异也存储——gCS
        // 第二参投影读面；paint 消费域不变）。sibling-function-invalidation
        // ::first-letter font 位 driving。
        // css-inline-3：非 normal 的 `initial-letter` 必须保留伪样式供管线合成首字下沉盒。
        let has_initial_letter = first_letter
            .keyword_extras
            .get("initial-letter")
            .and_then(|v| property::keyword_extras::parse_initial_letter_value(v))
            .is_some();
        (has_initial_letter
            || first_letter.color != elem_style.color
            || first_letter.background_color != elem_style.background_color
            || first_letter.font_size != elem_style.font_size
            || first_letter.font_weight != elem_style.font_weight)
            .then(|| Box::new(first_letter))
    }

    /// 为单个元素计算样式。
    ///
    /// 完整流程：选择器匹配 → 级联 → 继承 → 计算值。
    pub fn compute_element_style(
        &mut self,
        doc: &Document,
        element: NodeId,
        stylesheets: &[Stylesheet],
        parent_style: Option<&ComputedStyle>,
    ) -> ComputedStyle {
        self.registered_properties = build_registered_properties(stylesheets);
        // s220：注册表重建即换代——gather 组合缓存旧条目按键失配惰性逐出。
        self.registered_properties_gen = self.registered_properties_gen.wrapping_add(1);
        self.font_feature_values = collect_font_feature_values(stylesheets);
        self.custom_functions = collect_custom_functions(stylesheets);
        // k131 Face C：单元素路径无 shadow 作用域输入（shadow 页走
        // compute_styles_with_shadow）——清空 shadow @function 表（同增量路径
        // 跨代错树查表毒化防；文档表链＝Face C 前形态）。
        self.scope_fn_tables = HashMap::new();
        // k131：单元素路径容器链快照同批清空（同 scope_fn_tables 换代口径）。
        self.container_chain_snapshots = HashMap::new();
        // P124：单元素重算同样预计算 @media 命中表。
        let media_ctx = self.media_ctx_for();
        let rule_index = matcher::build_stylesheet_index_with_media(stylesheets, media_ctx.as_ref());
        // P-g2b：单元素路径同款摘要装填（容器 style() 查询等单点重算共享预过滤）。
        let _pass_summaries = matcher::install_pass_ancestor_summaries(doc);
        *self.compute_element_style_internal(
            doc,
            element,
            stylesheets,
            &rule_index,
            parent_style,
            &ComputedStyle::empty_custom_properties(),
            doc.quirks_mode(),
            None,
            // 单元素路径无 shadow 作用域输入（shadow 页走 compute_styles_with_shadow）。
            None,
        )
    }

    /// k131 Face C：元素所在树作用域根——父链上行首个 ShadowRoot 节点
    /// （ShadowRoot parent=host）；无 shadow 祖先＝`None`（文档作用域）。与
    /// s168 ShadowRoot 下降（[`Self::compute_styles_recursive`] 子代切换级联源）
    /// 同源定界，单元素/增量路径同式可达。
    fn owning_scope_root(doc: &Document, element: NodeId) -> Option<NodeId> {
        let mut cur = doc.parent_node(element);
        while let Some(id) = cur {
            if matches!(doc.get(id).map(|n| &n.kind), Some(NodeKind::ShadowRoot(_))) {
                return Some(id);
            }
            cur = doc.parent_node(id);
        }
        None
    }

    /// k131 Face C 续（css-contain-3 §container-queries ×CSS Shadow §3.3 flat
    /// tree，https://drafts.csswg.org/css-shadow-1/#flat-tree）：slotted 元素
    /// 容器链取 **flat tree** 语义——自 slot（含 slot 自身，slot 也可为容器）
    /// 沿 flat 祖先链上行（ShadowRoot parent=host 恰为 flat 跳边）取首个容器
    /// 链快照；快照＝push 后全量祖先容器链（外层在前、就近在链尾，与 descent
    /// push 序一致）。flat 路径无容器＝空链（查询按无容器处置，不回落 home
    /// 链——跨树祖先容器非 flat 语义）。无快照命中且到根＝空链。
    fn flat_container_chain_for_slot(&self, doc: &Document, slot: NodeId) -> Vec<matcher::ContainerEntry> {
        let mut cur = slot;
        loop {
            if let Some(chain) = self.container_chain_snapshots.get(&cur) {
                return chain.clone();
            }
            match doc.parent_node(cur) {
                Some(parent) => cur = parent,
                None => return Vec::new(),
            }
        }
    }

    /// k131 Face C（css-shadow-1 §css-tree-scoped-name，
    /// https://drafts.csswg.org/css-shadow-1/#css-tree-scoped-reference）：声明
    /// 定义域 `@function` 查表链——自 `scope_root`（`None`＝文档作用域）沿
    /// ShadowRoot parent=host 上行逐树收表：内层树表在前、链尾＝文档表
    /// [`Self::custom_functions`]。链查 [`custom_function::FnChain::lookup`]：
    /// 链首命中＝同名裁决（内层屏蔽外层），命中位置界定体内嵌套调用的定义域
    /// 子链（外树声明不可见内树定义）。表空根照常走查（空表＝透明层，不截断
    /// 外层可见性）。
    fn merged_fn_chain<'a>(&'a self, doc: &Document, scope_root: Option<NodeId>) -> custom_function::FnChain<'a> {
        let mut tables = Vec::new();
        let mut cur = scope_root;
        while let Some(root) = cur {
            if let Some(table) = self.scope_fn_tables.get(&root) {
                tables.push(table);
            }
            cur = doc
                .parent_node(root)
                .and_then(|host| Self::owning_scope_root(doc, host));
        }
        tables.push(&self.custom_functions);
        custom_function::FnChain::new(tables)
    }

    /// k157（css-mixins shadow-animations × css-shadow-1 tree-scoped）：
    /// `@keyframes` 声明值 custom function 调用**注册站字面化**——动画注册/
    /// 采样站无求值接入（求值站只在级联站 4.755），shadow keyframes 进注册
    /// 表前按 scope 链就地求值成纯字面端点（feed-time evaluation）。链查
    /// [`Self::merged_fn_chain`]（scope 表→宿主链→文档表；scope 优先＝
    /// tree-scoped 遮蔽文档同名——判据页 shadow `--from(){0px}` 遮蔽文档
    /// decoy `1000px`）。元素依赖语境缺位：var()/attr() 元素值、random()
    /// 种子均空/None（常量函数体语料面零依赖；FIXME(k157+)：元素依赖/
    /// 动态函数体的采样站装链求值宽刀）。Cycle/Invalid（调用环/缺 result
    /// 等）保原字面——注册面保守零回归，插值端回落离散语义。
    /// <https://drafts.csswg.org/css-mixins-1/#using-custom-functions>
    pub fn literalize_keyframes_rule(
        &self,
        doc: &Document,
        scope_root: Option<NodeId>,
        rule: &mut zero_css_parser::ast::KeyframesRule,
    ) {
        let empty_env: HashMap<String, String> = HashMap::new();
        let fn_types: HashMap<String, String> = HashMap::new();
        let fn_random_ctx = zero_css_parser::values::RandomEvalContext {
            element_seed: None,
            pct_typed: false,
            font_base_px: None,
        };
        let fn_cond_ctx = custom_function::CondEvalCtx {
            media: self.media_ctx_for(),
            container: None,
        };
        let noop_attr = |_name: &str| -> Option<String> { None };
        let mut call_stack: Vec<usize> = Vec::new();
        let chain = self.merged_fn_chain(doc, scope_root);
        for block in &mut rule.keyframes {
            for d in &mut block.declarations {
                if !has_dashed_function_call(&d.value) {
                    continue;
                }
                match substitute_dashed_functions(
                    &d.value,
                    &d.property,
                    &chain,
                    &empty_env,
                    None,
                    None,
                    0,
                    &mut call_stack,
                    &noop_attr,
                    &fn_random_ctx,
                    &fn_types,
                    &fn_cond_ctx,
                ) {
                    DashOutcome::Value(sub, _) if sub != d.value => d.value = sub,
                    _ => {}
                }
            }
        }
    }

    /// 内部实现：计算单个元素的样式。
    ///
    /// `pseudo` 为 `Some(name)` 时计算指定伪元素（`::before`/`::after`）的样式：
    /// 仅收集该伪元素的声明，跳过内联样式与 UA 默认值（伪元素无 style 属性、无标签），
    /// 继承自 `parent_style`（伪元素的 originating 元素）。
    #[allow(clippy::too_many_arguments)]
    fn compute_element_style_internal(
        &mut self,
        doc: &Document,
        element: NodeId,
        stylesheets: &[Stylesheet],
        rule_index: &matcher::StylesheetIndex,
        parent_style: Option<&ComputedStyle>,
        parent_custom: &CustomProperties,
        quirks_mode: QuirksMode,
        pseudo: Option<&str>,
        shadow_view: Option<&ShadowScopeView>,
    ) -> Box<ComputedStyle> {
        // K3 探针（T105）：三分计时入口（T95 env 门遥测先例形制——禁用时 None，
        // 零 Instant/thread_local 开销；三处 mark 边界见 crate::probe 模块文档）。
        let mut k3t = probe::elem_enter();
        // R3867：返回 Box——把 3.3KB 的 ComputedStyle 返回值从调用方（compute_styles_recursive，
        // 每元素递归一帧）的 sret 栈槽移到堆。深嵌套页 debug 构建的递归帧曾逼近 2MB 测试线程栈顶
        //（test_pipeline_deeply_nested_html 20 层即栈溢出），帧内每份 ComputedStyle 临时 +8B 字段
        // 即破临界。Box 化后调用方帧仅持 8B 指针。
        // 0. 构建媒体查询上下文
        let media_ctx = match (self.viewport_width, self.viewport_height) {
            (Some(w), Some(h)) => {
                let mut ctx = zero_css_parser::media_query::MediaContext::new(w, h);
                ctx.prefers_color_scheme = self.prefers_color_scheme;
                ctx.media_type = self.media_type;
                Some(ctx)
            }
            _ => None,
        };

        // 0.5 构建容器查询上下文。
        // R4124（css-conditional-5 §container-queries）：@container 条件按**最近
        // container-type ≠ normal 祖先**的 content-box 尺寸求值（旧实现恒视口 → 定宽
        // 容器页全错）。容器链由 compute_styles_recursive 自根向下维护（self.container_chain
        // push/pop），此处取链顶构造 ctx；某轴静态不可推时保持 None（该轴条件 unknown
        // → false）；链空（页无容器）时 @container 全不适用（无最近容器 → false）。
        // R4582：尺寸维度取链上最近 is_size 条目；style_named/nearest_custom 供
        // style() 条件求值（css-contain-3 §style queries）。
        let container_ctx = if self.container_context_active {
            container_context_from_chain(&self.container_chain)
        } else {
            None
        };

        // 0.7 k131 Face C（css-shadow-1 §css-tree-scoped-name）：本元素所在树
        // 作用域根——仅 scope_fn_tables 非空（页带 shadow @function）时走查，
        // 其余页恒 None 零开销（Face C 前形态）。常规匹配段/内联样式声明按此
        // 归域（级联源切片已随 ShadowRoot 下降切换——声明 provenance＝其所在
        // 树）；宿主段/slotted 段定义树根见 1.1/1.2。
        let element_scope_root = if self.scope_fn_tables.is_empty() {
            None
        } else {
            Self::owning_scope_root(doc, element)
        };
        // 45 号 M1：宿主段声明定义树根＝宿主自身 shadow 树（:host 族声明写在
        // 该树样式表，收集见步骤 1.1）。
        let host_scope_root = doc.shadow_root(element);

        // 1. 收集匹配的声明（带媒体查询和容器查询评估）
        //    pseudo=Some(name) 时收集该伪元素的声明（::before/::after 路由）。
        // t-g2b impl-010：walk 段计时（诊断门控下 Instant 开销 ~40ns/元素，热路径
        // 零变化）。
        let walk_diag = DFS_DIAG_ON.get().copied() == Some(true);
        let walk_t = walk_diag.then(std::time::Instant::now);
        // k133：mut——1.3 part 段声明并入本段（extend）。
        let mut matching = match pseudo {
            None => matcher::collect_matching_declarations_with_media(
                doc,
                element,
                stylesheets,
                rule_index,
                media_ctx.as_ref(),
                container_ctx.as_ref(),
            ),
            Some(name) => matcher::collect_pseudo_declarations_with_media(
                doc,
                element,
                stylesheets,
                rule_index,
                media_ctx.as_ref(),
                container_ctx.as_ref(),
                name,
            ),
        };
        if let Some(t) = walk_t {
            DFS_DIAG_WALK_US.fetch_add(t.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
        }

        // 1.1. 宿主段级联段收集（45 号 M1，CSS Scoping §3，https://drafts.csswg.org/css-scoping/#host-selector）：
        // 本元素挂有 shadow root 且该树带样式表时，从其 shadow sheets 收集 `:host` 族
        // 声明（独立 tree_context=1 排序轴，见 cascade.rs / 下方展开段）。文档表规则不经
        // 此通道——matcher 常规路径对 `:host` 族恒不匹配，宿主段语义只在 host 元素自身
        // 生效；shadow sheets 无 `:host` 规则时走查为空、零开销兜底。
        // 45 号 M2：伪元素路径接线（`:host::before` 族）——`pseudo` 作伪元素尾下传
        //（`selector_tail_for_pseudo` 对齐：Some("before") 只收带 `::before` 尾的宿主段
        // 规则；None 收裸 `:host` 族）。
        let host_matching: Vec<matcher::MatchingDecl> = match shadow_view.zip(doc.shadow_root(element)) {
            Some((view, root)) => {
                let (sheets, _index) = view.for_root(root);
                matcher::collect_host_declarations_with_media(doc, element, sheets, media_ctx.as_ref(), pseudo)
            }
            None => Vec::new(),
        };

        // 1.2. slotted 段级联段收集（45 号 M2，CSS Shadow §3.2.4，
        // https://drafts.csswg.org/css-shadow-1/#slotted-pseudo）：本元素被分配到 slot
        // 时，从所属 shadow 树 sheets 收集 `::slotted(<compound>)` 声明（tree_context=1
        // 级联段，同宿主段；css-cascade-5 §6.1）。分配表空（非 shadow 页常态）快返
        // 零开销；slot 只会把宿主 light 子纳入分配（resolve_slots 面不变式），slot 沿
        // light 父链上行的 ShadowRoot 必在 shadow_view 内。伪元素路径同宿主段口径：
        // `::slotted(x)::before` 只收带 `::before` 尾的规则。
        // k131 Face C：slotted 段声明定义树根＝slot 所属 ShadowRoot（slot →
        // light 父链上行；与 1.2 收集同源，展开段按此归域）。
        let slotted_scope_root: Option<NodeId> = doc.assigned_slot(element).and_then(|slot| {
            // slot → light 父链上行 → 所属 ShadowRoot 节点（前缀组合子沿该 slot
            // 的 flat tree 上行匹配，见 matcher::matches_slotted_target）。
            let mut cur = doc.parent_node(slot);
            loop {
                match cur {
                    Some(id) if matches!(doc.get(id).map(|n| &n.kind), Some(NodeKind::ShadowRoot(_))) => {
                        break Some(id);
                    }
                    Some(id) => cur = doc.parent_node(id),
                    None => break None,
                }
            }
        });
        let slotted_matching: Vec<matcher::MatchingDecl> = match doc.assigned_slot(element) {
            Some(slot) => match shadow_view.zip(slotted_scope_root) {
                Some((view, root)) => {
                    let (sheets, _index) = view.for_root(root);
                    matcher::collect_slotted_declarations_with_media(
                        doc,
                        element,
                        slot,
                        sheets,
                        media_ctx.as_ref(),
                        pseudo,
                    )
                }
                None => Vec::new(),
            },
            None => Vec::new(),
        };
        // 1.3. part 段收集（k133，CSS Shadow §5.4，
        // https://drafts.csswg.org/css-shadow-1/#part）：本元素 `part` 属性命中
        // `::part(<ident-list>)` 规则时收集其声明。双级联源：①所属 shadow 树 sheets
        //（树内裸形/`:host::part` 形）；②文档表 sheets（§5.2 首例判据形——
        // `my-element::part(x)`/`#c-e::part(x)::before`/裸 `::part(x)`，pre-Part
        // 复合段剥臂对 originating element（host）求值，见 part_selector_matches）。
        // `::part(x)::before` 族缀后伪元素规则按 `pseudo` 下传对齐
        //（`selector_tail_for_pseudo` 尾剥，同宿主段/slotted 段口径）。快门：`part`
        // 属性非空才上行找所属 ShadowRoot（非 shadow 页零开销）。树内裸形
        // `::part(x)` 不命中（§5.4 originating element 须为 shadow host，
        // host-stylesheet 判据页形——bare_form_matches 仅文档表通道放行）。
        // 树上下文排序（css-cascade-5 §6.1）：part 竞争窗内元素自身树声明与
        // shadow 树内 part 声明升 inner 上下文（tree_context=1）；文档表 part
        // 声明单列保持外树（0）——normal 外树胜/important 内树反转由 cascade 轴
        // 完成（simple-important-important 判据页形）；FIXME(k134+)：嵌套树深排
        // 序与 exportparts 转发域待判据精化。
        let mut part_matching_shadow: Vec<matcher::MatchingDecl> = Vec::new();
        let mut part_matching_doc: Vec<matcher::MatchingDecl> = Vec::new();
        if doc.get_attribute_str(element, "part").is_some_and(|v| !v.is_empty()) {
            let mut cur = doc.parent_node(element);
            let part_scope_root = loop {
                match cur {
                    Some(id) if matches!(doc.get(id).map(|n| &n.kind), Some(NodeKind::ShadowRoot(_))) => {
                        break Some(id);
                    }
                    Some(id) => cur = doc.parent_node(id),
                    None => break None,
                }
            };
            // host＝所属 ShadowRoot 的宿主（§5.4 originating element）。
            let part_host = part_scope_root.and_then(|root| {
                doc.get(root).and_then(|n| match &n.kind {
                    NodeKind::ShadowRoot(data) => data.host,
                    _ => None,
                })
            });
            if let Some((view, root)) = shadow_view.zip(part_scope_root) {
                let (sheets, _index) = view.for_root(root);
                part_matching_shadow = matcher::collect_part_declarations_with_media(
                    doc,
                    element,
                    part_host,
                    sheets,
                    media_ctx.as_ref(),
                    pseudo,
                    false,
                );
                let (doc_sheets, _doc_index) = view.for_document();
                part_matching_doc = matcher::collect_part_declarations_with_media(
                    doc,
                    element,
                    part_host,
                    doc_sheets,
                    media_ctx.as_ref(),
                    pseudo,
                    true,
                );
            }
        }
        // css-cascade-5 §6.1 树上下文：part 竞争窗（元素带 part 属性且段声明非空
        // ⇒ 元素在 shadow 树内）把元素自身树声明（主匹配段/随机展开段/inline）与
        // shadow 树内 part 声明升 inner 上下文（tree_context=1）；文档表 part 声明
        // 保持外树（0，下方独立展开段）。normal 外树胜、important 内树胜由
        // cascade 轴自带反转完成。非竞争窗恒 0，既有级联零变化。
        let own_tree_ctx: u8 = if part_matching_shadow.is_empty() && part_matching_doc.is_empty() {
            0
        } else {
            1
        };
        // k272：part 段 rule_seq 独立 vec 计数（0 基）——并入主段时加段偏移
        // 1_000_000 防与主匹配段同值误组（同组＝revert-rule 回退排除域）。
        matching.extend(
            part_matching_shadow
                .into_iter()
                .map(|(p, v, i, s, l, q)| (p, v, i, s, l, q + 1_000_000)),
        );
        let doc_part_matching = std::mem::take(&mut part_matching_doc);
        // K3 探针（T105）：match 相闭合（matcher 主匹配 + 宿主段 + slotted 段收集完）。
        if let Some(t) = k3t.as_mut() {
            t.mark_match();
        }

        // 伪元素无匹配规则时直接返回 originating element 自身样式（content 恒
        // Normal，before/after 合成门不受影响），跳过整条级联/继承/计算管线——
        // 避免对无伪元素规则的元素产生 2× 额外开销。曾返回 default()：scoped
        // ::selection 页（如仅 `div::selection` 规则）的非匹配后代经「color 差异」
        // 存储判据误存 initial 黑（R5257 paint 侧 per-owner 消费首触即黑字）。
        // 45 号 M2：早返门并入宿主段/slotted 段——`::slotted(x)::before` /
        // `:host::before` 页主匹配恒空但 shadow 段非空，不得早返。
        // k133：文档表 part 段同型——仅文档表 `::part(x)::before` 页（pseudo
        // 通道收集只含尾对齐声明）主匹配恒空但 doc 段非空，不得早返。
        if pseudo.is_some()
            && matching.is_empty()
            && host_matching.is_empty()
            && slotted_matching.is_empty()
            && doc_part_matching.is_empty()
        {
            // K3 探针（T105）：伪元素空匹配早退——match 相已闭合，cascade/computed
            // 两相金额为零，出口照常入账（伪元素计数）。
            if let Some(t) = k3t {
                t.finish(true);
            }
            return match parent_style {
                Some(p) => {
                    let mut s = p.clone();
                    // content 恒 Normal（before/after 合成门不变）、背景恒透明
                    //（存储判据「非透明 bg」必须拒绝——UA 表单默认白底是非继承
                    // 属性，比 elem_style 会误存）；color 留 origin 值（继承属性，
                    // ≡ 无作者高亮样式时伪样式继承 originating element）。
                    s.content = property::types::ContentComputedValue::Normal;
                    s.background_color = property::types::ColorValue::Transparent;
                    Box::new(s)
                }
                None => Box::new(ComputedStyle::default()),
            };
        }

        // 1.5. 表现提示与内联声明的键前收集（展开移至下方级联缓存未命中分支——
        // expand_shorthands 是输入声明的纯函数，与 cascade 同为组合级可复用段）。
        // 1.5a. CSS2 Appendix D 表现提示（img 的 width/height 属性 → 作者样式）。
        // Author origin + specificity (0,0,0) + 最早位置（cascade 按 origin/layer/specificity/
        // position 排序，(0,0,0) 低于任意真实选择器 ≥(0,0,1) 与 inline (1,0,0)，高于 UA 默认）。
        let hints = if pseudo.is_none() {
            collect_presentational_hints(doc, element)
        } else {
            Vec::new()
        };
        // 1.6. 解析内联样式（style 属性）。
        // 内联样式的优先级高于任何选择器，使用 (1, 0, 0) 特异性。
        // 伪元素无 style 属性，恒空。
        let inline_decls: Vec<(String, String, bool)> = if pseudo.is_none() {
            doc.get_attribute(element, "style")
                .map(|style_attr| parse_inline_style(&style_attr))
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        // 1.7. 注入 UA 默认声明（最低优先级，可被作者样式覆盖）
        // 伪元素无标签、无 UA 默认值（::before/::after 默认 display:inline 由 ComputedStyle::default 提供）；
        // 置 tag_name=None 同时跳过下方 UA 推送与步骤 7 的 tag-based quirks。
        let tag_name = if pseudo.is_none() {
            doc.get(element).and_then(|n| {
                if let NodeKind::Element(elem) = &n.kind {
                    Some(elem.local_name().to_lowercase())
                } else {
                    None
                }
            })
        } else {
            None
        };
        // s161：UA 默认 display 表仅适用于 HTML 命名空间元素。HTML 渲染规范 UA 样式表在
        // real UA 经 `@namespace xhtml` 限定（Firefox html.css 先例，bug 1470150）——
        // createElementNS(SVG, "noscript") 等异命名空间同名元素不得吃到 `noscript{display:none}`
        // 等 HTML 层规则（wpt html/semantics/scripting-1/the-noscript-element/
        // non-html-noscript.html）。此前 localname 盲匹配 → 异命名空间元素被误隐藏；
        // 动态 gCS 回落通道（s161 handle 视图）暴露真实计算值后翻红。
        const HTML_NS: &str = "http://www.w3.org/1999/xhtml";
        let is_html_ns = doc
            .get(element)
            .is_some_and(|n| matches!(&n.kind, NodeKind::Element(elem) if &*elem.name.ns == HTML_NS));
        const MATHML_NS: &str = "http://www.w3.org/1998/Math/MathML";
        let is_mathml_ns = doc
            .get(element)
            .is_some_and(|n| matches!(&n.kind, NodeKind::Element(elem) if &*elem.name.ns == MATHML_NS));
        #[allow(clippy::type_complexity)]
        let mut ua_decl_inputs: Vec<(String, String, bool, (u32, u32, u32), Option<usize>)> = Vec::new();
        // MathML Core UA 样式面：所有 MathML 元素默认 math-style:compact；writing-mode
        // 强制 horizontal-tb（UA !important 压作者规则）；mi 默认 math-auto；none/
        // mprescripts 处于下标深度 1；merror 默认浅黄底。
        // <https://w3c.github.io/mathml-core/#user-agent-stylesheet>
        if pseudo.is_none() && is_mathml_ns {
            ua_decl_inputs.push((
                "writing-mode".to_string(),
                "horizontal-tb".to_string(),
                true,
                (0, 0, 0),
                None,
            ));
            // MathML Core 数学盒承载在 inline-level 盒上；以 inline-block 让 CSS
            // width/height/min/max/padding/border/margin/out-of-flow 对内部 MathML
            // 元素生效（纯 inline 忽略盒尺寸，min-max-width 族实测恒退回内容宽）。
            // <https://w3c.github.io/mathml-core/#layout-algorithms>
            let mathml_display = match tag_name.as_deref() {
                Some("mfrac") | Some("munderover") | Some("mover") | Some("munder") => "inline-flex",
                _ => "inline-block",
            };
            ua_decl_inputs.push((
                "display".to_string(),
                mathml_display.to_string(),
                false,
                (0, 0, 0),
                None,
            ));
            match tag_name.as_deref() {
                // 分式/上下标按 MathML 布局纵向堆叠（feature-detection 与布局测试依赖
                // 子盒纵列而非默认行内并排）。
                Some("mfrac") | Some("munderover") | Some("mover") | Some("munder") => {
                    ua_decl_inputs.push((
                        "flex-direction".to_string(),
                        "column".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                }
                // 根号符号占位使 msqrt 比同内容 mrow 宽（feature-detection has_msqrt
                // 以宽度差 >5px 判定支持）。border-box 保证 width/min-width 测试仍
                // 以总盒宽计（不因根号占位叠加 frame）。
                Some("msqrt") | Some("mroot") => {
                    ua_decl_inputs.push(("padding-left".to_string(), "10px".to_string(), false, (0, 0, 0), None));
                    ua_decl_inputs.push((
                        "box-sizing".to_string(),
                        "border-box".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                }
                Some("math") => {
                    ua_decl_inputs.push(("math-style".to_string(), "compact".to_string(), false, (0, 0, 0), None))
                }
                Some("mi") => ua_decl_inputs.push((
                    "text-transform".to_string(),
                    "math-auto".to_string(),
                    false,
                    (0, 0, 0),
                    None,
                )),
                Some("none") | Some("mprescripts") => {
                    ua_decl_inputs.push(("math-depth".to_string(), "1".to_string(), false, (0, 0, 0), None));
                }
                Some("merror") => {
                    ua_decl_inputs.push((
                        "background-color".to_string(),
                        "rgb(255, 255, 224)".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                }
                _ => {}
            }
        }
        // k509：UA 默认 `::picker(select) { appearance: none }`（css-ui-6 §picker——
        // picker 关态 UA 面真相；UA origin 排 author 之下，作者 `appearance:
        // auto`/`appearance: base-select` 声明照常覆盖。ComputedStyle 默认 Auto 是
        // appearance 属性 initial 值，非 picker UA 值——switch-picker-appearance
        // closed 断言 expected 'none'）。
        if pseudo.map(|k| k == "picker(select)") == Some(true) {
            ua_decl_inputs.push(("appearance".to_string(), "none".to_string(), false, (0, 0, 0), None));
        }
        // https://html.spec.whatwg.org/multipage/rendering.html#hiddenCSS
        if pseudo.is_none()
            && doc
                .get_attribute(element, "hidden")
                .is_some_and(|value| !value.eq_ignore_ascii_case("until-found"))
        {
            ua_decl_inputs.push(("display".to_string(), "none".to_string(), true, (0, 0, 0), None));
        }
        // hidden=until-found 态不隐藏元素本体（display 保持默认），UA 规则改投
        // content-visibility:hidden；属性值 ASCII 大小写不敏感（选择器 i 限定符），
        // embed 由规则选择器 `:not(embed)` 排除。UA 普通声明（非 !important），
        // 作者样式可覆盖。
        // https://html.spec.whatwg.org/multipage/rendering.html#hiddenCSS
        if pseudo.is_none()
            && tag_name.as_deref() != Some("embed")
            && doc
                .get_attribute(element, "hidden")
                .is_some_and(|value| value.eq_ignore_ascii_case("until-found"))
        {
            ua_decl_inputs.push((
                "content-visibility".to_string(),
                "hidden".to_string(),
                false,
                (0, 0, 0),
                None,
            ));
        }
        // r2s1：`<input type=hidden>` 不渲染且作者样式不可覆盖。HTML 规范 Hidden state
        // 硬性要求「The element is not rendered」（渲染规范 UA 样式表同列
        // `input[type=hidden i] { display: none }`）。Chrome 154 实测：作者
        // `style="display:block;width:100px;height:30px"` 仍 computed display:none、
        // gBCR 0×0、不占布局空间——故按 UA !important 注入（CSS Cascade 4：UA important
        // 高于 author important，任何作者 display 声明均不可覆盖）。此前缺失 → hidden
        // input 按 tag 默认 inline-block 生成盒并占位（baidu 首页 15 个 hidden input
        // cs=inline-block、兄弟被推移；Chrome 侧恒 none）。
        // https://html.spec.whatwg.org/multipage/input.html#hidden-state-(type=hidden)
        // https://html.spec.whatwg.org/multipage/rendering.html#hidden-elements
        if tag_name.as_deref() == Some("input")
            && doc
                .get_attribute(element, "type")
                .is_some_and(|value| value.eq_ignore_ascii_case("hidden"))
        {
            ua_decl_inputs.push(("display".to_string(), "none".to_string(), true, (0, 0, 0), None));
        }
        // 刀k527（wptfyi-html rendering resets 簇）：HTML 渲染规范 UA 样式表表单控件
        // 文本/盒面规则——此前缺失 → 控件继承父级作者值（resets 页 #tests 容器置 5px/
        // uppercase 等非初值，控件 computed letter-spacing/word-spacing/line-height/
        // text-indent 吃 5px、text-transform 吃 uppercase、text-shadow 吃继承串；
        // WPT resets.html 228F 主簇＝期望 initial 派生值）。注入面逐条对齐规范
        // UA 样式表（选择器展开为代码臂——`i` 限定符按 ASCII 大小写不敏感匹配）：
        // ① `input, select, button, textarea` 六文本属性 initial（继承断开）；
        // ② `input, select, textarea { text-align: initial }`；
        // ③ `input[type=reset i]/[button i]/[submit i], button { text-align: center }`；
        // ④ `input[type=radio i]/[checkbox i]/[reset i]/[button i]/[submit i]/[color i]/
        //    [search i], select, button { box-sizing: border-box }`；
        // ⑤ `input:not([type=range i], [type=checkbox i], [type=radio i]) { overflow:
        //    clip; overflow-clip-margin: 0 }`；
        // ⑥ `input[type=image i] { overflow-clip-margin: content-box }`（与⑤同特异性
        //    (0,1,1)，规范样式表源序在后胜出——代码臂按互斥分支表达）；
        // ⑦ `marquee { overflow: hidden; text-align: initial }`；
        // ⑧ `table { box-sizing: border-box }` + `table { text-indent: initial }`。
        // UA 优先级 (0,0,0)，作者声明可覆盖；inherited 作者值对元素自身 UA 声明无效
        // （级联继承层恒低于命中声明）。display: inline-block 控件组走
        // `ua_default_display` 既有臂不重复注入；`input[type=hidden i]` display:none
        // !important 为 r2s1 上臂。
        // https://html.spec.whatwg.org/multipage/rendering.html#form-controls
        // https://html.spec.whatwg.org/multipage/rendering.html#the-css-user-agent-style-sheet-and-presentational-hints
        // https://html.spec.whatwg.org/multipage/rendering.html#flow-content-3
        // https://html.spec.whatwg.org/multipage/rendering.html#tables
        if pseudo.is_none() && is_html_ns && tag_name.is_some() {
            let tag = tag_name.as_deref().unwrap_or_default();
            let input_type = doc.get_attribute(element, "type").map(|v| v.to_ascii_lowercase());
            let is_buttonish_input = input_type
                .as_deref()
                .is_some_and(|t| t == "reset" || t == "button" || t == "submit");
            let is_boxing_input = input_type.as_deref().is_some_and(|t| {
                t == "radio"
                    || t == "checkbox"
                    || t == "reset"
                    || t == "button"
                    || t == "submit"
                    || t == "color"
                    || t == "search"
            });
            // ① 六文本属性 initial——继承断开面（text 属性族 + text-shadow）。
            if matches!(tag, "input" | "select" | "button" | "textarea") {
                for prop in [
                    "letter-spacing",
                    "word-spacing",
                    "line-height",
                    "text-transform",
                    "text-indent",
                    "text-shadow",
                ] {
                    ua_decl_inputs.push((prop.to_string(), "initial".to_string(), false, (0, 0, 0), None));
                }
            }
            // ②③ 文本对齐——文本类 initial（start），按钮三型 center（同特异性按臂序
            // 后推覆盖，镜像规范样式表源序）。
            if matches!(tag, "input" | "select" | "textarea") {
                ua_decl_inputs.push(("text-align".to_string(), "initial".to_string(), false, (0, 0, 0), None));
            }
            if tag == "button" || is_buttonish_input {
                ua_decl_inputs.push(("text-align".to_string(), "center".to_string(), false, (0, 0, 0), None));
            }
            // ④ 盒模型——七控件型 input + select + button border-box。
            if tag == "select" || tag == "button" || is_boxing_input {
                ua_decl_inputs.push((
                    "box-sizing".to_string(),
                    "border-box".to_string(),
                    false,
                    (0, 0, 0),
                    None,
                ));
            }
            // ⑤⑥ 溢出裁剪——文本类 input clip + clip-margin 0px；image 型 clip-margin
            // content-box（⑤排除 range/checkbox/radio，⑥在此之上覆盖 clip-margin）。
            if tag == "input" {
                let not_clip_exempt = input_type
                    .as_deref()
                    .is_some_and(|t| t != "range" && t != "checkbox" && t != "radio");
                if not_clip_exempt {
                    ua_decl_inputs.push(("overflow".to_string(), "clip".to_string(), false, (0, 0, 0), None));
                    ua_decl_inputs.push((
                        "overflow-clip-margin".to_string(),
                        if input_type.as_deref() == Some("image") {
                            "content-box".to_string()
                        } else {
                            "0px".to_string()
                        },
                        false,
                        (0, 0, 0),
                        None,
                    ));
                }
            }
            // ⑦ marquee——滚动域溢出隐藏 + 文本对齐断开。
            if tag == "marquee" {
                ua_decl_inputs.push(("overflow".to_string(), "hidden".to_string(), false, (0, 0, 0), None));
                ua_decl_inputs.push(("text-align".to_string(), "initial".to_string(), false, (0, 0, 0), None));
            }
            // ⑧ table——盒模型 border-box + 缩进断开。
            if tag == "table" {
                ua_decl_inputs.push((
                    "box-sizing".to_string(),
                    "border-box".to_string(),
                    false,
                    (0, 0, 0),
                    None,
                ));
                ua_decl_inputs.push(("text-indent".to_string(), "initial".to_string(), false, (0, 0, 0), None));
            }
        }
        if let Some(ref tag) = tag_name
            && is_html_ns
            && let Some(display) = ua_default_display(tag)
        {
            let mut display_str = match display {
                DisplayValue::Block => "block",
                DisplayValue::Table => "table",
                DisplayValue::InlineTable => "inline-table",
                DisplayValue::TableRow => "table-row",
                DisplayValue::TableCell => "table-cell",
                DisplayValue::TableCaption => "table-caption",
                DisplayValue::TableColumn => "table-column",
                DisplayValue::TableColumnGroup => "table-column-group",
                DisplayValue::TableRowGroup => "table-row-group",
                DisplayValue::TableHeaderGroup => "table-header-group",
                DisplayValue::TableFooterGroup => "table-footer-group",
                DisplayValue::InlineBlock => "inline-block",
                DisplayValue::None => "none",
                // t-fup-s24-flip-red：li UA 默认 list-item（ua_default_display slice25-D4
                // 双面裁决臂）须回注原值——catch-all 曾把 ListItem 折成 inline。
                DisplayValue::ListItem => "list-item",
                _ => "inline",
            };
            // s428 listbox 形态 carve-out：`<select multiple>` / `size>1` 上游不落
            // picker-none 包裹，option/optgroup 行以 inline listbox 渲染（HTML 渲染
            // 规范 the-select-element-2）——UA display 由 none 改 block（行盒近似，
            // 谓词与 layout 侧 tree.rs 抑制臂同判据）。closed 形态 UA none 路径不变。
            // kill-switch `ZW_SELECT_LISTBOX_FORM=0` 回退（R5346 纪律：LazyLock 单读）。
            static SELECT_LISTBOX_FORM: std::sync::LazyLock<bool> =
                std::sync::LazyLock::new(|| std::env::var("ZW_SELECT_LISTBOX_FORM").as_deref() != Ok("0"));
            if matches!(display, DisplayValue::None)
                && (tag.eq_ignore_ascii_case("option") || tag.eq_ignore_ascii_case("optgroup"))
                && *SELECT_LISTBOX_FORM
                && (select_ancestor_is_listbox_form(doc, element)
                    // 刀k509：picker 开态 carve-out——picker 弹层内 option/optgroup
                    // 行可见（closed 形态 UA none 路径不变）。
                    || select_ancestor_picker_open(doc, element))
            {
                display_str = "block";
            }
            ua_decl_inputs.push(("display".to_string(), display_str.to_string(), false, (0, 0, 0), None));
        }
        // R3290：HTMLDialogElement.open 显式覆盖——`<dialog>` 默认 display:none（ua_default_display），
        // 但 `dialog[open]`（经 show/showModal 或 open 属性）应渲染（HTML UA 样式表 `dialog:not([open]){display:none}`
        // → 反之 `[open]` 走默认渲染，real browser 实测为 block）。spec：
        // https://html.spec.whatwg.org/multipage/rendering.html#the-dialog-element-2
        // 仅当 open 内容属性 present 时注入 display:block（UA 优先级 0,0,0，可被作者样式覆盖）。
        if tag_name.as_deref() == Some("dialog") && doc.get_attribute(element, "open").is_some() {
            ua_decl_inputs.push(("display".to_string(), "block".to_string(), false, (0, 0, 0), None));
        }
        // s372：`[popover]` UA 定位——规范 UA 样式表
        // `[popover] { position: fixed; inset: 0; width: fit-content; height: fit-content;
        // margin: auto; border: solid; padding: 0.25em; overflow: auto; color: CanvasText;
        // background-color: Canvas; }` 仅注入 position:fixed：inset:0/margin:auto/
        // fit-content 居中语义依赖布局侧 abspos 收缩/fit-content 求值（R-s31 dialog 定位
        // 注入实验回退先例——满视口拉伸/出流重叠回归），随该缺口一并挂账渲染流；
        // display:none-when-closed（`:not(:popover-open)`）不在本刀——show/hide 为 shim
        // JS 态（R3071）无 display 通道。UA 优先级 0,0,0，作者样式可覆盖。此前缺失 →
        // popover in-flow 布局，slot 嵌套形态（closedby-complex shadow 段）popover 盒叠
        // dialog 中心 → elementFromPoint 命中 popover → light-dismiss 分类错（under/over
        // dismiss 双形态）。
        // https://html.spec.whatwg.org/multipage/rendering.html#the-css-user-agent-style-sheet-and-presentational-hints
        if pseudo.is_none() && doc.get_attribute(element, "popover").is_some() {
            ua_decl_inputs.push(("position".to_string(), "fixed".to_string(), false, (0, 0, 0), None));
        }
        // s373：`dialog` UA 色面——规范 UA 样式表 `dialog { margin: auto; border: solid;
        // padding: 1em; background-color: Canvas; color: CanvasText }` 仅注入色两项：
        // margin/border/padding 改盒几何（随 R-s31 定位挂账面），色为纯绘制声明零几何
        // 影响。此前缺失 → dialog 背景 transparent（default-color「background should
        // match Canvas」红态）。UA 优先级 0,0,0 作者可覆盖；Canvas/CanvasText 静态
        // 解析（named_colors light 形映射），color-scheme dark 分支随系统色 scheme
        // 感知面挂账。
        // https://html.spec.whatwg.org/multipage/rendering.html#the-dialog-element-2
        if pseudo.is_none() && tag_name.as_deref() == Some("dialog") {
            ua_decl_inputs.push(("color".to_string(), "CanvasText".to_string(), false, (0, 0, 0), None));
            ua_decl_inputs.push((
                "background-color".to_string(),
                "Canvas".to_string(),
                false,
                (0, 0, 0),
                None,
            ));
        }
        // s373：`dialog:modal { visibility: visible }`——模态 dialog 从 UA 层强制可见，
        // 父链 visibility:hidden 不再隐匿模态 dialog（modal-dialog-in-visibility-hidden
        // 「Modal dialog should have visibility: visible by default in UA sheet」钉面）；
        // 作者显式声明仍可覆盖（UA 优先级 0,0,0，该案第三断言同验）。非模态 dialog 不
        // 注入——visibility 按常规继承（该案第一断言「Non-modal … inherit」钉面）。
        // modal 判定与 CSS matcher 同源（Document::is_modal_dialog，镜像 :focus 注入
        // 通道）。
        // https://html.spec.whatwg.org/multipage/rendering.html#flow-content-3
        if pseudo.is_none() && tag_name.as_deref() == Some("dialog") && doc.is_modal_dialog(element) {
            ua_decl_inputs.push(("visibility".to_string(), "visible".to_string(), false, (0, 0, 0), None));
            // s377：`dialog:modal { overlay: auto }`（CSS Position 4 §overlay——top layer
            // 成员资格由 UA 规则授予，Chromium UA sheet 同形）。modal-dialog 处于 top
            // layer 期间 computed overlay 为 auto，关闭后回落 none
            //（dialog-overlay「changes computed overlay to 'auto' and back to 'none'」
            // 钉面）。::backdrop 不注入（`pseudo.is_none()` 门——backdrop 的 overlay
            // 恒 none，同案「does not get its overlay property changed」钉面）。
            // https://drafts.csswg.org/css-position-4/#overlay
            ua_decl_inputs.push(("overlay".to_string(), "auto".to_string(), false, (0, 0, 0), None));
        }
        // R-s31 备注：dialog UA **定位**（`dialog { position: absolute; inset-inline: 0;
        // margin: auto }` + `dialog:modal { position: fixed; inset-block: 0 }`，
        // rendering.html#the-dialog-element-2/#modal-dialogs）本轮实验后**不注入**——
        // 依赖 abspos 指定偏移下的 shrink-to-fit/fit-content 布局求值：规范形态注入实测
        // 满视口拉伸盒（light-dismiss 盒外点击 9 回归）、inset auto 近似注入实测出流
        // 重叠（selection/editing 点击几何 3 回归）；`:modal` 状态通道与 matcher 判定已
        // 落地（`Document::is_modal_dialog`，镜像 :focus 注入通道），UA 规则待布局侧
        // abspos 收缩/fit-content 语义补齐后按规范回填（挂账渲染流）。
        // https://html.spec.whatwg.org/multipage/rendering.html#the-dialog-element-2
        // 刀k215（wptfyi-html）：menulist 关态 UA display——menu redesign（Chrome menu
        // explainer）menulist 是 implicit popover（k209：无 popover 内容属性时
        // showPopover/:popover-open 仍按 auto popover 工作，popover IDL 恒 null＝WPT
        // menulist-popover-attribute 钉面），关态不渲染占位。showing 态只在 shim JS
        // top-layer 表（R3071），Rust 侧经 `Document::is_popover_showing` 运行时集注入
        //（镜像 `is_modal_dialog` 通道）——静态解析/未注入恒关态＝menulist 初态 closed
        // 同语义。关态 display:none 使布局/命中测试不再占位（menuitem-activate test6
        // 相 3 坐标命中重定向根因：密排页关态 menulist inline 盒与邻项重叠）。开态由
        // 刀k217 注入 display:block（下臂——此前维持 UA 缺省 inline）；开态定位面
        // （position:fixed/position-area，ref 对期望形态）随 s372 popover 定位缺口一并
        // 挂账渲染流；带 popover 属性元素的通用关态 display:none
        //（`[popover]:not(:popover-open)` UA 规则）独立挂账（刀168 注记——影响面全
        // popover 语料）。UA 优先级 0,0,0，作者样式可覆盖。
        // https://html.spec.whatwg.org/multipage/rendering.html#the-css-user-agent-style-sheet-and-presentational-hints
        // https://open-ui.org/components/menu.explainer
        if pseudo.is_none() && is_html_ns && tag_name.as_deref() == Some("menulist") && !doc.is_popover_showing(element)
        {
            ua_decl_inputs.push(("display".to_string(), "none".to_string(), false, (0, 0, 0), None));
        }
        // 刀k217（wptfyi-html）：menulist 开态 UA display block——Chromium menu UA
        // sheet 开态纵向堆叠（ref 对 menu-elements-styles.css `.menulist { display:
        // block }` 同形）。此前开态 inline：开单内容一行横排，连续 inline 兄弟
        // menuitem 全零盒（k216 案卷勘界面②——gBCR/命中环/runner origin 解析全落空，
        // menuitem-drag-click-event ×3 恒红根因）。showing 态注入 block 后 item 走块
        // 容器子元素路径获得独立盒（k216 探针矩阵 `<p><span>` 双真铁证），drag-pick
        // click 落点（Arm B upEff 命中环）命中真靶。menubar/submenu 系 menuitem 不在
        // 注入面（保持横向形态，menu-elements-links-hidden 对零触碰）。回归面注记：
        // long-menulist-appearance 开前为双侧 item 零盒不绘制的伪绿；本臂后实测仍绿
        //（0.24% diff，近似通过档）＝test 侧 200 item 真实纵向绘制与 ref 侧（div+
        // author flex）形态对齐，伪绿翻真绿（案卷记录，无回退）。UA 优先级 0,0,0，
        // 作者样式可覆盖。
        // https://open-ui.org/components/menu.explainer
        if pseudo.is_none() && is_html_ns && tag_name.as_deref() == Some("menulist") && doc.is_popover_showing(element)
        {
            ua_decl_inputs.push(("display".to_string(), "block".to_string(), false, (0, 0, 0), None));
            // 开态 `position: fixed`（inset 初值 auto＝静态位出流）——镜像 ref 对
            // `.menulist { display: block; position: fixed; inset: auto }`。纯
            // block 会把开单塞回 inline 祖先（submenu 未知标签缺省 inline）流内：
            // block-in-inline 匿名盒改组打散相邻 invoker menuitem 的盒身份（刀k217
            // 事件序 trace：Arm A 开单后 up 命中从 invoker 漂移到 menubar＝
            // menuitem-activate test1/4/5 P→F 根因）；出流后 menubar/submenu 行盒
            // 恒等（探针 fxItem 开单前后 109.6x18.6@8,27 双读同值），开单本体落
            // 静态位（fxMenu 35x36@8,44）收缩适配宽度。width:max-content/
            // max-block-size:stretch/overflow:auto/position-area（ref 其余段）随
            // s372 定位缺口继续挂账渲染流。
            ua_decl_inputs.push(("position".to_string(), "fixed".to_string(), false, (0, 0, 0), None));
        }
        // 刀k217（wptfyi-html）：开单内 menuitem UA display block——Chromium menu UA
        // sheet menuitem 块级堆叠（ref 对 `.menulist .menuitem { display: flex }` 的
        // 块级形态子集；flex 内层面挂账）。开态 menulist block（上臂）只使 item 获独立
        // 盒（k216 探针矩阵块容器子元素铁证），item 仍 inline 横排一行；本臂使开单内
        // item 纵向堆叠＝Chromium menu 纵向形态。menubar/submenu 系 item（无 showing
        // menulist 祖先）不在注入面——横向形态保持，menu-elements-links-hidden 对零
        // 触碰。UA 优先级 0,0,0，作者样式可覆盖（interestfor 页 author inline
        // `display:block` 先例）。
        // https://open-ui.org/components/menu.explainer
        if pseudo.is_none()
            && is_html_ns
            && tag_name.as_deref() == Some("menuitem")
            && menuitem_in_showing_menulist(doc, element)
        {
            ua_decl_inputs.push(("display".to_string(), "block".to_string(), false, (0, 0, 0), None));
        }

        // R4174（CSS Overflow 3 §3.1 + SVG2 §7.2）：`<svg>` 根元素 UA `overflow: hidden`
        //（chromium UA 样式表同——SVG 视口默认裁剪溢出内容）。CSS 初始值 visible 使 ZW
        // 的 svg 计算溢出恒为 Visible，paint 侧失去「作者声明轴级 overflow」与「UA 默认」
        // 的区分信号（overflow-clip-x-visible-y-svg / overflow-clip-y-visible-x-svg：
        // `overflow-x: clip; overflow-y: visible` 轴级语义无从落地）。UA 优先级 0,0,0，
        // 作者样式可按轴覆盖。
        // https://drafts.csswg.org/css-overflow-3/#valdef-overflow-clip
        if tag_name.as_deref() == Some("svg") {
            ua_decl_inputs.push(("overflow".to_string(), "hidden".to_string(), false, (0, 0, 0), None));
        }

        // R5095（HTML 渲染规范 UA 表格默认）：td/th UA `vertical-align: middle`——
        // chromium/firefox 事实默认（行高分配后高 cell 内容垂直居中；ZW 旧默认 Baseline
        // 使内容锚行顶，css-tables-3 §3.10.5 行高分配落地后与 test 页锚定差 21px 超模糊
        // 阈值：box-offsets-rel-pos-vlr-005/vrl-004 ref 页中行 img 实证）。presentational
        // hint（valign 属性）在 cascade 中高于 UA 声明不受影响；作者样式可覆盖。
        // https://html.spec.whatwg.org/multipage/rendering.html#tables-2
        if matches!(tag_name.as_deref(), Some("td") | Some("th")) {
            ua_decl_inputs.push((
                "vertical-align".to_string(),
                "middle".to_string(),
                false,
                (0, 0, 0),
                None,
            ));
            // R5406（chromium/firefox UA html.css 同款事实默认）：td/th UA `padding: 1px`
            // ——chrome oracle 直测定谳（无声明 cell 文字偏移 = 显式 padding:1px，
            // padding:0 少 1px）；clip-text-background-table-cell 案面双侧 1px 错位实证
            // （chromium 侧 test〔top:1px+td padding〕与 ref〔top:2px〕文字带完全对齐，
            // ZW 缺 td padding → test 带顶 9 vs ref 10）。content-box 下 padding 参与
            // cell 尺寸（width:100px 实宽 102），表尺寸面随 A/B 验证。
            static TD_UA_PADDING: std::sync::LazyLock<bool> =
                std::sync::LazyLock::new(|| std::env::var("ZW_TD_UA_PADDING").as_deref() != Ok("0"));
            if *TD_UA_PADDING {
                ua_decl_inputs.push(("padding".to_string(), "1px".to_string(), false, (0, 0, 0), None));
            }
        }

        // UA 默认样式
        if let Some(ref tag) = tag_name {
            match tag.as_str() {
                // body margin: 8px（浏览器默认值）
                "body" => {
                    ua_decl_inputs.push(("margin".to_string(), "8px".to_string(), false, (0, 0, 0), None));
                }
                // h1-h6 默认 margin、font-size 和 font-weight（HTML 渲染规范 UA 样式表）
                // R4451：默认 margin 逻辑化（chromium UA html.css 同构 `margin-block: Xem`）
                //——margin-block shorthand 未注册，用 -start/-end 两条单边（css-logical-1
                // §logical 别名，apply_logical_margin 按 wm 映射：htb→top/bottom 字节恒等，
                // vrl/vlr/slr→物理 right/left 列 gap 正确落位）。物理 `margin: Xem 0`
                // 时代 vrl 页标题/段落 margin 滞留物理 top/bottom（inline 轴错误偏移＋
                // 无块轴列 gap，wm-propagation-body 族残差源）。
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    ua_decl_inputs.push((
                        "font-size".to_string(),
                        match tag.as_str() {
                            "h1" => "2em",
                            "h2" => "1.5em",
                            "h3" => "1.17em",
                            "h4" => "1em",
                            "h5" => "0.83em",
                            "h6" => "0.67em",
                            _ => "1em",
                        }
                        .to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    let h_margin = match tag.as_str() {
                        "h1" => "0.67em",
                        "h2" => "0.83em",
                        "h3" => "1em",
                        "h4" => "1.33em",
                        "h5" => "1.67em",
                        "h6" => "2.33em",
                        _ => "1em",
                    };
                    ua_decl_inputs.push((
                        "margin-block-start".to_string(),
                        h_margin.to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    ua_decl_inputs.push((
                        "margin-block-end".to_string(),
                        h_margin.to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    ua_decl_inputs.push(("font-weight".to_string(), "bold".to_string(), false, (0, 0, 0), None));
                }
                // p 默认 margin（R4451 逻辑化，同 h1-h6）
                "p" => {
                    ua_decl_inputs.push((
                        "margin-block-start".to_string(),
                        "1em".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    ua_decl_inputs.push((
                        "margin-block-end".to_string(),
                        "1em".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                }
                // https://html.spec.whatwg.org/multipage/rendering.html#the-fieldset-and-legend-elements
                "fieldset" => {
                    ua_decl_inputs.push((
                        "border".to_string(),
                        "2px groove #c0c0c0".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                }
                "legend" => {
                    ua_decl_inputs.push(("padding".to_string(), "0 2px".to_string(), false, (0, 0, 0), None));
                }
                // html 根色 = CanvasText（CSS Color 4 §system-colors：color 初始值
                // CanvasText，浏览器 UA 对根即系统色；HTML 渲染 UA sheet 不设 color）。
                // light scheme 解析黑 = 既有默认字节等价零回归；dark scheme（meta
                // color-scheme）随 used scheme 翻白——根色进 {light, dark} 探针集合
                //（compute-root-color-scheme.js assert_in_array）。specificity 0,0,0
                // 可被作者覆盖。driving: html/semantics the-meta-element/color-scheme。
                "html" => {
                    ua_decl_inputs.push(("color".to_string(), "canvastext".to_string(), false, (0, 0, 0), None));
                }
                // R1690：HTML 渲染规范 UA 块级元素的默认 margin（chromium UA 样式表）。
                // ZW 此前仅给 display:block 无 margin → blockquote/dd/figure 内容无缩进，
                // 与 chromium 发散。R4451：逻辑化（chromium UA `margin-block:1em;
                // margin-inline:40px` / `dd { margin-inline-start: 40px }` 同构）。
                "blockquote" | "figure" => {
                    ua_decl_inputs.push((
                        "margin-block-start".to_string(),
                        "1em".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    ua_decl_inputs.push((
                        "margin-block-end".to_string(),
                        "1em".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    ua_decl_inputs.push((
                        "margin-inline-start".to_string(),
                        "40px".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    ua_decl_inputs.push((
                        "margin-inline-end".to_string(),
                        "40px".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                }
                // 刀k457（wptfyi-html rendering lists 簇）：HTML 渲染规范 UA lists 块
                //（html.spec rendering.html#lists，chromium UA 同构）。dir 并入 dl
                // margin 臂（规范 `dir, dl, menu, ol, ul { margin-block: 1em }`）；
                // 嵌套列表 margin-block 0（`:is(dir,dl,menu,ol,ul) :is(dir,dl,menu,ol,ul)`
                // (0,0,2) 规则语义——祖先 M 集非空即 0px，1em 声明不再推，作者覆盖面
                // 等价（UA origin 0,0,0 恒可覆盖）。
                "dir" | "dl" | "menu" | "ol" | "ul" => {
                    let nested = ancestor_tag_depth(doc, element, &["dir", "dl", "menu", "ol", "ul"]) > 0;
                    let m = if nested { "0px" } else { "1em" };
                    ua_decl_inputs.push(("margin-block-start".to_string(), m.to_string(), false, (0, 0, 0), None));
                    ua_decl_inputs.push(("margin-block-end".to_string(), m.to_string(), false, (0, 0, 0), None));
                    // padding-inline-start: 40px（`dir, menu, ol, ul`，全层级无条件；
                    // dl 不在选择器内）。R4449 逻辑声明同口径。
                    if tag != "dl" {
                        ua_decl_inputs.push((
                            "padding-inline-start".to_string(),
                            "40px".to_string(),
                            false,
                            (0, 0, 0),
                            None,
                        ));
                    }
                    // counter-reset: list-item（`ol, ul, menu`——dir 不在规范选择器内；
                    // 计数器功能在 paint 侧 update_counters，computed 序列化供 gCS 面）。
                    if matches!(tag.as_str(), "ol" | "ul" | "menu") {
                        ua_decl_inputs.push((
                            "counter-reset".to_string(),
                            "list-item".to_string(),
                            false,
                            (0, 0, 0),
                            None,
                        ));
                    }
                    // list-style-type 嵌套层级：`dir, menu, ul` disc → 一层 L 集祖先
                    // circle → 两层以上 square（`:is(L) :is(LUL)` (0,0,2)／
                    // `:is(L) :is(L) :is(LUL)` (0,0,3) 规则按深度条件化，等价级联）；
                    // ol 恒 decimal（嵌套规则目标集不含 ol）。
                    if tag == "ol" {
                        ua_decl_inputs.push((
                            "list-style-type".to_string(),
                            "decimal".to_string(),
                            false,
                            (0, 0, 0),
                            None,
                        ));
                    } else if tag != "dl" {
                        let lst = match ancestor_tag_depth(doc, element, &["dir", "menu", "ol", "ul"]) {
                            0 => "disc",
                            1 => "circle",
                            _ => "square",
                        };
                        ua_decl_inputs.push(("list-style-type".to_string(), lst.to_string(), false, (0, 0, 0), None));
                    }
                    // quirks 模式 list-style-position 三规则（html.spec rendering.html
                    // #quirks-mode-lists；只在此处条件化，标准模式无 UA list-style-position
                    // 声明）。rule2 `li :is(dir,menu,ol,ul)` outside (0,0,2) 先推、rule3
                    // `:is(dir,menu,ol,ul) :is(dir,menu,ol,ul,li)` unset＝inherit
                    // （继承属性等价）(0,0,2) 后推——同 specificity 后位者胜＝规范表内
                    // 后规则胜。
                    if quirks_mode == QuirksMode::Quirks {
                        if ancestor_tag_depth(doc, element, &["li"]) > 0 {
                            ua_decl_inputs.push((
                                "list-style-position".to_string(),
                                "outside".to_string(),
                                false,
                                (0, 0, 2),
                                None,
                            ));
                        }
                        if ancestor_tag_depth(doc, element, &["dir", "menu", "ol", "ul"]) > 0 {
                            ua_decl_inputs.push((
                                "list-style-position".to_string(),
                                "inherit".to_string(),
                                false,
                                (0, 0, 2),
                                None,
                            ));
                        }
                    }
                }
                // 刀k457：`li { text-align: match-parent }`（html.spec rendering.html
                // #lists；css-text-3 §6.1 computed 决算在 inheritance.rs
                // resolve_match_parent——父值 start/end 按父 direction 定型 left/right）。
                // quirks list-style-position rule1 `li { inside }` (0,0,1)＋rule3
                // `:is(dir,menu,ol,ul) :is(...,li)` unset＝inherit (0,0,2) 后推同
                // specificity 后位者胜。
                "li" => {
                    ua_decl_inputs.push((
                        "text-align".to_string(),
                        "match-parent".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    if quirks_mode == QuirksMode::Quirks {
                        ua_decl_inputs.push((
                            "list-style-position".to_string(),
                            "inside".to_string(),
                            false,
                            (0, 0, 1),
                            None,
                        ));
                        if ancestor_tag_depth(doc, element, &["dir", "menu", "ol", "ul"]) > 0 {
                            ua_decl_inputs.push((
                                "list-style-position".to_string(),
                                "inherit".to_string(),
                                false,
                                (0, 0, 2),
                                None,
                            ));
                        }
                    }
                }
                "dd" => {
                    ua_decl_inputs.push((
                        "margin-inline-start".to_string(),
                        "40px".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                }
                // pre/xmp/listing/plaintext：HTML 渲染规范 UA 样式表 white-space:pre（保留空白/换行）。
                // R1658：ZW default_impl white_space 默认 Normal，故 <pre> 此前折叠空白/换行（真 bug）。
                // 仅 white-space:pre（monospace 字体属 font-wall 高方差，单独 A/B 切片）。
                "pre" | "xmp" | "listing" | "plaintext" => {
                    ua_decl_inputs.push(("white-space".to_string(), "pre".to_string(), false, (0, 0, 0), None));
                }
                "b" | "strong" => {
                    ua_decl_inputs.push(("font-weight".to_string(), "bold".to_string(), false, (0, 0, 0), None));
                }
                "th" => {
                    ua_decl_inputs.push(("font-weight".to_string(), "bold".to_string(), false, (0, 0, 0), None));
                    ua_decl_inputs.push(("text-align".to_string(), "center".to_string(), false, (0, 0, 0), None));
                }
                // R3763：chromium UA `table { box-sizing: border-box }`（html.css，Chrome 64 起
                // 显式化，blink-dev "Intent to Implement and Ship: table box-sizing"——Blink 表格
                // 内部早已按 border-box 行为）。CSS2.1 §17.5.2 table 的 width 作用于含 border
                // 的边到边尺寸：`width:452px; border:8px` 总宽 452（内容 436），与 div 的
                // content-box（总宽 468）发散。driving：WPT diagonal-percentage-vector-background
                // ref 页 table `width:452px /* 436px wide plus 2×8px borders */`。specificity
                // 0,0,0 可被作者 box-sizing:content-box 覆盖（min-max-size-table-content-box）。
                "table" => {
                    ua_decl_inputs.push((
                        "box-sizing".to_string(),
                        "border-box".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                }
                // R1698：HTML 渲染规范 UA `caption { text-align: center }`（chromium UA）。
                // caption 默认水平居中（caption-side 上下定位由 R1653 top_caption_extent 独立处理）。
                // ZW 此前无 → caption 文本左对齐，与 chromium 发散。specificity 0,0,0 可被作者覆盖。
                "caption" => {
                    ua_decl_inputs.push(("text-align".to_string(), "center".to_string(), false, (0, 0, 0), None));
                }
                "i" | "em" => {
                    ua_decl_inputs.push(("font-style".to_string(), "italic".to_string(), false, (0, 0, 0), None));
                }
                // R1691：HTML 渲染规范 UA font-style:italic 短语元素（≡ i/em，chromium UA）。
                // address（block+italic，block 已在 display 列表）+ cite/var/dfn（inline italic）。
                "address" | "cite" | "var" | "dfn" => {
                    ua_decl_inputs.push(("font-style".to_string(), "italic".to_string(), false, (0, 0, 0), None));
                }
                // R1691/R1697：HTML 渲染规范 UA text-decoration（chromium UA）。
                // u|ins → underline；s/del/strike → line-through（deprecated strike ≡ s）。
                // ins 是 del 的对称对（编辑标记：插入/删除），chromium UA 把 ins 与 u 同组 underline。
                "u" | "ins" => {
                    ua_decl_inputs.push((
                        "text-decoration".to_string(),
                        "underline".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                }
                "s" | "del" | "strike" => {
                    ua_decl_inputs.push((
                        "text-decoration".to_string(),
                        "line-through".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                }
                // R1692：HTML 渲染规范 UA font-size/vertical-align（chromium UA `smaller` ≈0.83em，
                // ZW 无 smaller 关键字 → 用 0.83em 显式）。ZW vertical-align:sub/super 已支持
                //（parse + layout 基线偏移 inline/mod.rs:1189）。specificity 0,0,0 可被作者覆盖。
                "small" => {
                    ua_decl_inputs.push(("font-size".to_string(), "0.83em".to_string(), false, (0, 0, 0), None));
                }
                // R1714：HTML 渲染规范 UA `big { font-size: larger }`（≡ small 的对称对，chromium UA
                // `larger` ≈1.2em；ZW 无 larger 关键字 → 用 1.2em 显式，与 small 0.83em 对称）。
                // `<big>` 已废弃（HTML5）但 legacy 页仍用；ZW 此前无 → 渲成普通 inline（无放大）。
                // specificity 0,0,0 可被作者覆盖。corpus 0（WPT 罕用），legacy fixture 34 可见。
                "big" => {
                    ua_decl_inputs.push(("font-size".to_string(), "1.2em".to_string(), false, (0, 0, 0), None));
                }
                "sub" => {
                    ua_decl_inputs.push(("font-size".to_string(), "0.83em".to_string(), false, (0, 0, 0), None));
                    ua_decl_inputs.push(("vertical-align".to_string(), "sub".to_string(), false, (0, 0, 0), None));
                }
                "sup" => {
                    ua_decl_inputs.push(("font-size".to_string(), "0.83em".to_string(), false, (0, 0, 0), None));
                    ua_decl_inputs.push((
                        "vertical-align".to_string(),
                        "super".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                }
                // R1693：HTML 渲染规范 UA font-family:monospace（chromium UA
                // `code,kbd,samp,tt { font-family: monospace }`）。ZW 解析 monospace →
                // DejaVu Sans Mono（font/loader.rs:258）。pre 已 R1658 white-space:pre；
                // pre 的 monospace 字体同此（pre-family monospace A/B 见 R1658 forward，本 slice
                // 只 code/kbd/samp/tt，pre 另切片避 font-wall 耦合）。specificity 0,0,0 可被作者覆盖。
                "code" | "kbd" | "samp" | "tt" => {
                    ua_decl_inputs.push((
                        "font-family".to_string(),
                        "monospace".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                }
                // mark：HTML 渲染规范 UA `mark { background-color: yellow; color: black }`
                //（高亮文本）。ZW 默认无 → <mark> 渲成普通 inline（无高亮）。R1685：补 UA 默认值
                //（≡ pre white-space / h1 bold 谱系，specificity 0,0,0 可被作者样式覆盖）。
                "mark" => {
                    ua_decl_inputs.push((
                        "background-color".to_string(),
                        "#ffff00".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    ua_decl_inputs.push(("color".to_string(), "black".to_string(), false, (0, 0, 0), None));
                }
                // summary：为 disclosure 标记（▶/▼，R1686 paint_summary_marker）让出左侧空间。
                // chromium 标记占首行行首 ~0.4em + gap，text 让位 ≈1.2em。padding-left 给标记绘区，
                // 否则标记压字（无 padding 时 paint_summary_marker 跳过）。specificity 0,0,0 可被作者覆盖。
                "summary" => {
                    ua_decl_inputs.push(("padding-left".to_string(), "1.2em".to_string(), false, (0, 0, 0), None));
                }
                "a" if is_html_ns => {
                    // UA 链接色 = LinkText 系统色关键词声明（system-color-consistency
                    // 页 dark 轮驱动——「color: LinkText == 链接 UA 色」两轮自洽）：
                    // 关键词经 parse_color_with_scheme 按元素 used color-scheme 解析
                    //（dark 面板见 css-parser color.rs；light = 既有 #0000ee 同值
                    // rgb(0,0,238) 零漂移）。body[link] 属性保留静态 hex（legacy
                    // 作者信号，scheme 无关）。R1396 表单族同款先例。
                    let link_color = html_body_link_color(doc).unwrap_or_else(|| "LinkText".to_string());
                    ua_decl_inputs.push(("color".to_string(), link_color, false, (0, 0, 0), None));
                    ua_decl_inputs.push((
                        "text-decoration".to_string(),
                        "underline".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                }
                // hr 默认渲染为水平线（HTML 渲染规范 / Chromium UA）：
                // display:block（已在 ua_default_display）+ 0.5em 上下 margin + inset 1px 边框。
                // 元素无内容（height:auto≈0），1px inset 上下边框合成 ~2px 阴影线。
                // SIZE/NOSHADE/WIDTH/ALIGN 由 presentational hints 覆盖（见 collect_presentational_hints）。
                // 注：pixel-diff 趋势上可能因上游 line-metric glyph 位置偏移而短期上升，但 DC-13
                // legacy 验收口径是「结构不崩」（goal line 318），hr 可见 = 结构正确性提升。
                "hr" => {
                    ua_decl_inputs.push(("margin".to_string(), "0.5em 0".to_string(), false, (0, 0, 0), None));
                    ua_decl_inputs.push(("border-style".to_string(), "inset".to_string(), false, (0, 0, 0), None));
                    ua_decl_inputs.push(("border-width".to_string(), "1px".to_string(), false, (0, 0, 0), None));
                }
                // R1396：表单控件默认外观（Chromium UA html.css）。旧实现把 button/input 渲成
                // 纯文本（无 bg/border/padding），legacy 表单页不可读。此处补 ButtonFace 近似灰
                // bg + 边框 + padding 使控件可见（产品验收口径「结构不崩、核心语义可见」）。
                // S1（2026-11-14，css-color 系统色批）：色面从近似 hex 改系统色关键词声明——
                // button 走 ButtonText/ButtonFace/ButtonBorder，input 按钮族（type=button|
                // submit|reset|color，Chromium html.css 同组）走 ButtonFace/ButtonBorder，
                // 文本族与 select/textarea 走 Field。关键词经 parse_color_with_scheme 按
                // 元素 used color-scheme 解析（dark 面板见 css-parser color.rs），使
                // system-color-consistency 页「系统色 == 控件对应属性读数」自洽成立（此前
                // 近似 hex 与关键词静态值错位 239/240、8/0，且 dark 轮不随 scheme 翻转）。
                // border-color 以显式 longhand 声明后置覆盖 border 简写展开的色槽（简写
                // 几何 2px/1px solid 不变）。文本族不加 color 声明：继承 html 默认色
                //（light 黑/dark 白）已与 FieldText 两轮同值，显式声明反覆写作者继承面。
                // https://html.spec.whatwg.org/multipage/rendering.html#the-button-element
                // https://www.w3.org/TR/css-color-4/#css-system-colors
                "button" => {
                    ua_decl_inputs.push(("color".to_string(), "ButtonText".to_string(), false, (0, 0, 0), None));
                    ua_decl_inputs.push((
                        "background-color".to_string(),
                        "ButtonFace".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    ua_decl_inputs.push((
                        "border".to_string(),
                        "2px solid #767676".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    ua_decl_inputs.push((
                        "border-color".to_string(),
                        "ButtonBorder".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    ua_decl_inputs.push((
                        "box-sizing".to_string(),
                        "border-box".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    ua_decl_inputs.push(("border-radius".to_string(), "2px".to_string(), false, (0, 0, 0), None));
                    ua_decl_inputs.push(("appearance".to_string(), "button".to_string(), false, (0, 0, 0), None));
                    ua_decl_inputs.push(("padding".to_string(), "1px 6px".to_string(), false, (0, 0, 0), None));
                }
                "input" | "select" | "textarea" => {
                    // input 按钮族判定（type 属性大小写不敏感，缺省 = text）：HTML 渲染
                    // 规范将 submit/reset/color 与 button 同组呈现（Chromium UA html.css
                    // `[type=button i]` 等选择器同形）。缺失/非按钮族 → Field。
                    let input_buttonish = if tag == "input" {
                        matches!(
                            doc.get_attribute(element, "type")
                                .unwrap_or_else(|| "text".to_string())
                                .to_ascii_lowercase()
                                .as_str(),
                            "button" | "submit" | "reset" | "color"
                        )
                    } else {
                        false
                    };
                    ua_decl_inputs.push((
                        "background-color".to_string(),
                        if input_buttonish { "ButtonFace" } else { "Field" }.to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    ua_decl_inputs.push((
                        "border".to_string(),
                        if tag == "input" {
                            "2px solid #767676".to_string()
                        } else {
                            "1px solid #767676".to_string()
                        },
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    if input_buttonish {
                        ua_decl_inputs.push((
                            "border-color".to_string(),
                            "ButtonBorder".to_string(),
                            false,
                            (0, 0, 0),
                            None,
                        ));
                    }
                    ua_decl_inputs.push(("padding".to_string(), "2px".to_string(), false, (0, 0, 0), None));
                    if tag == "textarea" {
                        // https://html.spec.whatwg.org/multipage/rendering.html#the-textarea-element-2
                        ua_decl_inputs.push(("resize".to_string(), "both".to_string(), false, (0, 0, 0), None));
                    }

                    // R1659：`<input>` 固有尺寸（form-control intrinsic sizing）。
                    // `<input>` 是 void inline-block（无子节点），无固有尺寸时 ZW 把 auto 宽度当
                    // 全容器宽（fixture 37 实测 784×6 = body 内容宽 × padding/border），致包裹它的
                    // `<label>` 被迫换行 → 同父 label 盒大面积重叠（DC-13 struct FAIL）+ submit
                    // input 与 `<button>` 重叠。Chromium 把表单控件建模为有固有尺寸的替换类元素
                    //（text 默认 size=20 字符宽、checkbox/radio ~13px 方框、submit/reset 按 value
                    // 文本宽）。此处按 HTML 渲染规范补 UA width/height（同 h1/p/hr/button UA 谱系，
                    // 最低优先级 specificity(0,0,0)，可被作者/内联样式覆盖）。select/textarea 已按
                    // 内容（option/文本子节点）正确测宽，不加 width 以免覆盖内容尺寸。
                    if tag == "input" {
                        let itype = doc.get_attribute(element, "type").unwrap_or_default().to_lowercase();
                        // 字符宽度近似因子（默认字体平均字符宽，≈7px）。
                        const CHAR_PX: f32 = 7.0;
                        match itype.as_str() {
                            // checkbox/radio：固定方框（Chromium ~13px）。
                            "checkbox" | "radio" => {
                                ua_decl_inputs.push(("width".to_string(), "13px".to_string(), false, (0, 0, 0), None));
                                ua_decl_inputs.push(("height".to_string(), "13px".to_string(), false, (0, 0, 0), None));
                                ua_decl_inputs.push((
                                    "box-sizing".to_string(),
                                    "border-box".to_string(),
                                    true,
                                    (0, 0, 0),
                                    None,
                                ));
                                ua_decl_inputs.push(("padding".to_string(), "0".to_string(), true, (0, 0, 0), None));
                                ua_decl_inputs.push(("border".to_string(), "0".to_string(), true, (0, 0, 0), None));
                                ua_decl_inputs.push(("appearance".to_string(), itype.clone(), false, (0, 0, 0), None));
                                ua_decl_inputs.push((
                                    "margin".to_string(),
                                    if itype == "checkbox" {
                                        "3px 3px 3px 4px"
                                    } else {
                                        "3px 3px 0 5px"
                                    }
                                    .to_string(),
                                    false,
                                    (0, 0, 0),
                                    None,
                                ));
                            }
                            "color" => {
                                ua_decl_inputs.push(("width".to_string(), "13px".to_string(), false, (0, 0, 0), None));
                                ua_decl_inputs.push(("height".to_string(), "13px".to_string(), false, (0, 0, 0), None));
                            }
                            // submit/reset/button/image：按 value 文本字符数估宽（value 即按钮标签）。
                            // image 有 src 走替换元素路径，给个最小宽兜底。
                            "submit" | "reset" | "button" | "image" => {
                                let value = doc.get_attribute(element, "value").unwrap_or_default();
                                let chars = value.chars().count().max(1) as f32;
                                // +14 ≈ 按钮左右 padding/border chrome（1px 6px padding + 2px border）。
                                let w = chars * CHAR_PX + 14.0;
                                ua_decl_inputs.push((
                                    "width".to_string(),
                                    format!("{:.0}px", w),
                                    false,
                                    (0, 0, 0),
                                    None,
                                ));
                            }
                            // 文本类（默认无 type 当 text）：按 size 属性（默认 20 字符）估宽 + 行高。
                            // height 给文本字段合理内容高（content-box，+padding/border 共 ~21px 总高）。
                            _ => {
                                let size = doc
                                    .get_attribute(element, "size")
                                    .and_then(|s| parse_positive_finite_html_dimension_attr(&s))
                                    .unwrap_or(20.0);
                                // +8 ≈ 输入框左右 padding/border chrome（2px padding + 1px border ×2）。
                                let w = size * 8.5 + 8.0;
                                ua_decl_inputs.push((
                                    "width".to_string(),
                                    format!("{:.0}px", w),
                                    false,
                                    (0, 0, 0),
                                    None,
                                ));
                                ua_decl_inputs.push(("height".to_string(), "24px".to_string(), false, (0, 0, 0), None));
                            }
                        }
                    } else if tag == "select" && crate::env_cache::default_on("ZW_SELECT_SUPPRESS_OPTIONS") {
                        // R1679：select 固有宽 = 最宽 option 标签宽 + 下拉 chrome（form-control
                        // intrinsic sizing，≡ R1659 input）。option/optgroup 经 ua_default_display
                        // 抑制为 display:none 后，select 失去 inline 内容测宽（R1659 width 回归——
                        // inline-block width:auto 会塌缩/拉满），此处补 UA width 兜底（最低优先级
                        // specificity(0,0,0)，可被作者/内联样式覆盖）。
                        let w = select_intrinsic_width(doc, element);
                        ua_decl_inputs.push(("width".to_string(), format!("{w:.0}px"), false, (0, 0, 0), None));
                    } else if tag == "textarea" && crate::env_cache::default_on("ZW_TEXTAREA_INTRINSIC_SIZE") {
                        // R1681：textarea 固有尺寸 = cols×char宽 + rows×行高（form-control intrinsic
                        // sizing，≡ R1659 input / R1679 select 谱系）。textarea 现 width:auto 按 text
                        // content 测宽（短内容塌缩/长内容拉满），chromium 按 cols（默认 20）/rows
                        //（默认 2）属性定尺寸。最低优先级 specificity(0,0,0)，可被作者/内联样式覆盖。
                        const CHAR_PX: f32 = 7.0; // ≡ R1659 input/select 平均字符宽
                        const ROW_PX: f32 = 19.0; // ≈ 默认 16px font × 1.2 line-height（行高）
                        const WIDTH_CHROME: f32 = 8.0; // ≡ R1659 input：左右 padding(4)+border(2)+边距
                        let cols = doc
                            .get_attribute(element, "cols")
                            .and_then(|s| parse_positive_finite_html_dimension_attr(&s))
                            .unwrap_or(20.0);
                        let rows = doc
                            .get_attribute(element, "rows")
                            .and_then(|s| parse_positive_finite_html_dimension_attr(&s))
                            .unwrap_or(2.0);
                        let w = cols * CHAR_PX + WIDTH_CHROME;
                        let h = rows * ROW_PX;
                        ua_decl_inputs.push(("width".to_string(), format!("{w:.0}px"), false, (0, 0, 0), None));
                        ua_decl_inputs.push(("height".to_string(), format!("{h:.0}px"), false, (0, 0, 0), None));
                    }
                }
                // R1669：`<keygen>` deprecated void 表单控件（≡ R1659 `<input>` / R1396 form-control 谱系）。
                // keygen 是 void inline-block（无子节点），无固有尺寸时 ZW 把 auto 宽当 6px sliver 致
                // 包裹它的 `<p>` 塌缩（legacy-html fixture 45 struct FAIL: collapsed container h=0 < h=25）。
                // Chromium 把 keygen 建模为 menulist 替换控件（已废弃，Chrome 57+/Firefox 69+ 移除）。
                // 此处补 bg/border/padding（控件可见，与 input/select 同 R1396 外观）+ UA width/height
                //（menulist 近似 90×24，最低优先级 specificity(0,0,0)，可被作者/内联样式覆盖）。
                "keygen" => {
                    ua_decl_inputs.push((
                        "background-color".to_string(),
                        "white".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    ua_decl_inputs.push((
                        "border".to_string(),
                        "1px solid #767676".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    ua_decl_inputs.push(("padding".to_string(), "2px".to_string(), false, (0, 0, 0), None));
                    ua_decl_inputs.push(("width".to_string(), "90px".to_string(), false, (0, 0, 0), None));
                    ua_decl_inputs.push(("height".to_string(), "24px".to_string(), false, (0, 0, 0), None));
                }
                // R1670：`<progress>`/`<meter>` inline-block 替换控件固有尺寸（sizing 半，≡ R1659 input
                // 谱系；value-bar/gauge 绘制 = paint 半，forward）。progress/meter 是 replaced inline-block，
                // 无固有尺寸时 ZW 按默认 inline 渲成 fallback 文本宽的薄盒（fixture 45：progress 61.6×18 /
                // meter 22.4×18，应 chromium progress 10em×1em=160×16 / meter 5em=80×16，chrome-127 oracle
                // 实测 progress x[8,167]=160 value-fill 60%=96px；meter x[8,87]=80 value-fill 30%=24px）。
                // 此处补 track 外观（border + 灰 bg，近似 chromium track）+ UA width/height（最低优先级
                // specificity(0,0,0)，可被作者样式覆盖）。
                //
                // ★ fallback-content forward（本轮不修，架构缺口）：chromium 把 progress/meter 当 replaced
                // 元素，**渲染时不显示 fallback 子节点**（"60% done" 等仅在不支持时显示）。ZW 无「replaced
                // 元素抑制子节点 layout」机制——`<select>` 的 `<option>` 同样当 inline 文本渲染（latent gap，
                // 非 progress/meter 独有）；`is_replaced` 仅影响 sizing 不抑制子节点。真修须 tree.rs 加
                // replaced-element 子节点抑制（跨 select/object/embed/applet/progress/meter），多 session。
                // 故本轮 fallback 文本仍会渲染在 track 盒内（与 select 现状一致，非新引入 bug 类）。
                "progress" | "meter" => {
                    ua_decl_inputs.push((
                        "background-color".to_string(),
                        "#efefef".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    ua_decl_inputs.push((
                        "border".to_string(),
                        "1px solid #767676".to_string(),
                        false,
                        (0, 0, 0),
                        None,
                    ));
                    let (w, h) = if tag == "progress" {
                        ("160px", "16px")
                    } else {
                        ("80px", "16px")
                    };
                    ua_decl_inputs.push(("width".to_string(), w.to_string(), false, (0, 0, 0), None));
                    ua_decl_inputs.push(("height".to_string(), h.to_string(), false, (0, 0, 0), None));
                }
                _ => {}
            }
        }

        // T13：声明组合级联缓存——四源（hints+matching+inline+UA 注入）即 expand+cascade
        // 的完整输入，二者是输入声明的纯函数，命中跳过。真实站点匹配组合数远小于元素数
        //（cnblogs 首页 796 元素主样式仅 11 种组合、伪元素 1 种），逐元素重复求值收敛为
        // 组合数次。键含 quirks（级联合法性判定的传参，见 cascade.rs is_cascade_value_valid）；
        // media/container 上下文只影响上方 matching 收集（键前已执行）；custom properties
        // 与继承只影响下方阶段（不在缓存范围）。命中判定做键的逐字段完整比对（见
        // CascadeCache——预过滤哈希仅桶定位，碰撞退化为桶内线性查找而非错误命中）。
        // CSS Values 5 §attr-notations：attr() 替换函数形——级联输入**前**做元素级替换
        //（is_cascade_value_valid 的 attr 门按文法放行真调用，替换落在此处）：替换产物
        // 若为 css-wide 关键字（attr(fallback, inherit) / data-foo="revert" 等）须进入
        // 既有级联关键字机制（revert origin 截止、longhand 展开），故必须先于 expand+
        // cascade。替换后值逐元素异（同声明文本不同属性值）——attr 活跃时跳过级联缓存
        // 读写（同下方 custom-gather 缓存 own_attr_active 先例）。IACVT（属性缺失/型
        // 不合且无 fallback）→ 丢该声明（级联门「按未声明处理」同口径——FIXME:
        // guaranteed-invalid 语义细化）。伪元素按 originating element 解析属性——
        // element 指针在 pseudo 场景非 originating，暂不替换（attr 文本走既有级联门
        // 放行路径）。https://drafts.csswg.org/css-values-5/#attr-notations
        let author_attr_active = pseudo.is_none()
            && (hints.iter().any(|(_, v)| zero_css_parser::values::has_attr_word(v))
                || matching
                    .iter()
                    .any(|(_, v, ..)| zero_css_parser::values::has_attr_word(v))
                || host_matching
                    .iter()
                    .any(|(_, v, ..)| zero_css_parser::values::has_attr_word(v))
                || slotted_matching
                    .iter()
                    .any(|(_, v, ..)| zero_css_parser::values::has_attr_word(v))
                || inline_decls
                    .iter()
                    .any(|(_, v, _)| zero_css_parser::values::has_attr_word(v)));
        let mut hints = hints;
        let mut host_matching = host_matching;
        let mut slotted_matching = slotted_matching;
        let mut inline_decls = inline_decls;
        // 延迟调用结构冻结档案（css-values-5 §attr-notations）：prop → 延迟
        // 调用 parse 实参部数（扫描序）。4.75 重裁站按此拒绝 substitution
        // 新增实参分隔（argument-grammar sub8 形：声明无 fallback、var 代入
        // 产出 fallback → IACVT）。跨层同名 prop 档案按扫描序拼接——胜出层
        // 之外的档案混入时序对齐近似（FIXME: 随 corpus 扩面再按层归属精化）。
        let mut attr_deferred_parts: HashMap<String, Vec<usize>> = HashMap::new();
        if author_attr_active {
            let reader = |name: &str| doc.get_attribute(element, name);
            // k151：mixin 帧尾注（css-parser 展开站写入 `/* zwmx{n[,m…] */`）
            // 展开 frames 键名集——seq → 改名全名集（`--zwmx{seq}{orig}`，含
            // 参数绑定与体级局部）。带尾注声明的 attr() 代入属性值文本经
            // [`substitute_attr_values_mixin`] 按链改写（内层实例优先遮蔽，
            // mixins.rs lookup_rename 链序同构）；尾注为站间信道，替换完成后
            // 剥除（不入级联/文法门）。非 attr 页零尾注零扫描＝零漂移。
            // <https://drafts.csswg.org/css-mixins-1/#mixin-arguments>
            let any_mixin_marker = hints
                .iter()
                .map(|(p, v)| (p, v))
                .chain(matching.iter().map(|(p, v, ..)| (p, v)))
                .chain(host_matching.iter().map(|(p, v, ..)| (p, v)))
                .chain(slotted_matching.iter().map(|(p, v, ..)| (p, v)))
                .chain(inline_decls.iter().map(|(p, v, _)| (p, v)))
                .any(|(_, v)| zero_css_parser::values::mixin_attr_chain(v.as_str()).is_some());
            let mut mixin_names: HashMap<u32, std::collections::HashSet<String>> = HashMap::new();
            if any_mixin_marker {
                let mut collect = |name: &str| {
                    let Some(rest) = name.strip_prefix("--zwmx") else {
                        return;
                    };
                    let seq_end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
                    if seq_end == 0 {
                        return;
                    }
                    if let Ok(seq) = rest[..seq_end].parse::<u32>() {
                        mixin_names.entry(seq).or_default().insert(name.to_string());
                    }
                };
                for (p, ..) in matching.iter() {
                    collect(p);
                }
                for (p, ..) in hints.iter() {
                    collect(p);
                }
                for (p, ..) in host_matching.iter() {
                    collect(p);
                }
                for (p, ..) in slotted_matching.iter() {
                    collect(p);
                }
                for (p, _, _) in inline_decls.iter() {
                    collect(p);
                }
            }
            // 取 URL 属性集收口 [`attr_target_fetches_url`]（css-values-5 §attr
            // security 共享清单——写面门同源）。content 的 attr() 为标准字符串
            // 形态不取 URL，不在集合；FIXME: 集合随 ZW 取 URL 面扩展
            //（mask/filter src() 等）。
            let fetches_url = |prop: &str| zero_css_parser::values::attr_target_fetches_url(prop);
            // 污染自定义项登记（css-values-4 §attr security）：`--x: attr(…)`
            // 替换成功即记名——attr 产物文本已入值、词痕就此消失，本函数后续
            // 各站无从重认。
            // <https://drafts.csswg.org/css-values-4/#attr-security>
            let mut tainted_customs: Vec<String> = Vec::new();
            // k278：attr 环检测 guard（css-values-5 Appendix A substitution
            // context——每声明替换前设置声明属性名重置环状态，替换后查 prop
            // 域环标记按 IACVT 收口）。
            // <https://drafts.csswg.org/css-values-5/#attr-cycles>
            let mut attr_guards = zero_css_parser::values::AttrCycleGuards::new();
            let mut subst = |prop: &str, v: &mut String| -> bool {
                if !zero_css_parser::values::has_attr_word(v) {
                    return true;
                }
                attr_guards.set_declaration_prop(prop);
                // k151：带帧尾注展开声明 → mixin 帧域通道（实参替换形延迟同
                // Defer；Syntax 型别属性值 splice＋帧改名——attr 代入产物续解
                // 经本站先置值走 4.5 var 站，css-mixins-1 §mixin-args）。
                let chain = zero_css_parser::values::mixin_attr_chain(v.as_str());
                let checked = if let Some(chain) = &chain {
                    let rename = |name: &str| {
                        chain.iter().find_map(|&seq| {
                            let cand = format!("--zwmx{}{}", seq, name);
                            if mixin_names.get(&seq).is_some_and(|s| s.contains(&cand)) {
                                Some(cand)
                            } else {
                                None
                            }
                        })
                    };
                    zero_css_parser::values::substitute_attr_values_mixin(v.as_str(), &reader, &rename)
                } else {
                    // 替换函数序 var→attr（css-values-5 §substitution）：实参含
                    // var()/env() 的 deferred 形不求值不拒——原文保留至 4.75 重裁站
                    //（var 代入后 attr 调用具体化重评）。具体形照常求值。
                    // https://drafts.csswg.org/css-values-5/#attr-notations
                    zero_css_parser::values::substitute_attr_values_deferring_guarded(
                        v.as_str(),
                        &reader,
                        &mut attr_guards,
                    )
                };
                match checked {
                    Some((cow, tainted, deferred)) => {
                        // k278：attr→var 环边命中声明属性（材料 var(--self) 引
                        // 用本声明——css-values-5 §attr-cycles「Cycle with
                        // var()」形：guard «"property", --self» 撞活跃域 →
                        // property replacement 顶层 guaranteed-invalid）→ 声明
                        // IACVT，attr() 级 fallback 不救。
                        // <https://drafts.csswg.org/css-values-5/#attr-cycles>
                        if attr_guards.declaration_prop_is_cyclic() {
                            return false;
                        }
                        let has_deferred = !deferred.is_empty();
                        if has_deferred {
                            attr_deferred_parts
                                .entry(prop.to_string())
                                .or_default()
                                .extend(deferred);
                        }
                        // k151：尾注是站间信道非值文本——Borrowed/Owned 两形
                        // 均在写回前剥除（延迟调用按档案于 4.75 重裁）。
                        let sub = match cow {
                            // 无 attr 词误扫或替换无变化（attr 词在注释/字符串内、
                            // 全 deferred 调用等）→ 原值保留（零分配快路径）。
                            std::borrow::Cow::Borrowed(_) if chain.is_none() => return true,
                            std::borrow::Cow::Borrowed(b) => {
                                zero_css_parser::values::strip_mixin_attr_marker(b).into_owned()
                            }
                            std::borrow::Cow::Owned(s) => {
                                if chain.is_some() {
                                    // 替换产物携带尾注（attr 调用 span 外的尾部
                                    // 注释透传）——剥除后落值。
                                    zero_css_parser::values::strip_mixin_attr_marker(&s).into_owned()
                                } else {
                                    s
                                }
                            }
                        };
                        // 污染替换进取 URL 属性 → 声明 invalid（initial 即 none 形，
                        // attr-security 语料钉面）。
                        // https://drafts.csswg.org/css-values-5/#attr-security
                        if tainted && fetches_url(prop) {
                            return false;
                        }
                        // k260.2（css-variables-2 §replace-a-var-function ＋
                        // css-values-5 §attr-security）：var()/env() 实参位
                        // attr() 调用使替换值整体 attr 污染——取 URL 属性消费
                        // → 声明 invalid（variable-reference-name-substitution-
                        // attr-taint 钉面：background-image var(attr(…)) → none；
                        // width var(attr(…)) 非取 URL 面不受扰 → 10px）。
                        // <https://drafts.csswg.org/css-values-5/#attr-security>
                        if fetches_url(prop) && zero_css_parser::values::has_attr_in_var_call(v) {
                            return false;
                        }
                        // k260 S7 窄化（css-values-5 §attr-notations）：url 污染
                        // 产物入 custom property，仅声明 <url> 型调用 →
                        // guaranteed-invalid（attr-all-types `--x: attr(data-foo
                        // type(<url>))` unset 钉面）；其余污染形（image-set(attr(
                        // …)) 字符串形态等）原文保留＋登记——消费站 var_refs_custom
                        // 收口（attr-security --x 形 gCS 须呈替换产物）。
                        // <https://drafts.csswg.org/css-values-5/#attr-notations>
                        if tainted && prop.starts_with("--") {
                            if zero_css_parser::values::attr_declares_url_type(v) {
                                return false;
                            }
                            tainted_customs.push(prop.to_string());
                        }
                        // k260.2 替换产物 oracle（css-values-5 §attr：产物对属性
                        // 无效 → 具体终形裁 IACVT、破形 attr( 残迹 fallback 胜）。
                        // 续解形（var()/env() 引用、可再解 attr() 嵌套、裸
                        // css-wide 关键字产物、deferred/hint/custom/random/
                        // dashed-function）原文放行交后续站——oracle 误裁续解形
                        // 会丢合法替换（k260 recon P2F 面：width var(attr(…)) 名
                        // 位、mixin-parameters var() 参、attr-all-types 77/78
                        // 双替换链、css-wide 关键字产物四形钉面）。
                        let sub_has_attr = zero_css_parser::values::has_attr_call(&sub);
                        let nested_attr_resolvable =
                            sub_has_attr && zero_css_parser::values::substitute_attr_values(&sub, &reader).is_some();
                        // font-size 例外：var() 产物交下游属性级代入会绕开
                        // 注册属性 font 相对单位环检测（css-properties-values-api-1
                        // §2.7——attr-cycle attr 32 钉面：--data-baz 注册
                        // `<length>` 值 `3em` 求值依赖 font-size 成环）→ 保持
                        // oracle 裁决（产物 var() 无法在 dummy 样式解 → IACVT
                        // ＝环检测 unset 同果；font-property-unit-cycles 域
                        // FIXME 整体挂账）。其余属性（mixin 参数 color 等）
                        // token 代换无属性依赖 → 放行。
                        let substitution_fn_skip = has_substitution_fn_call(&sub) && prop != "font-size";
                        if has_deferred
                            || prop.is_empty()
                            || prop.starts_with("--")
                            || has_dashed_function_call(&sub)
                            || decl_value_has_random(&sub)
                            || substitution_fn_skip
                            || nested_attr_resolvable
                            || is_css_wide_keyword_value(&sub)
                        {
                            if tainted && prop.starts_with("--") {
                                tainted_customs.push(prop.to_string());
                            }
                            // k261 font-size em 环窄站（css-properties-values-api-1
                            // §2.7.1 Dependency Cycles via Relative Units，attr 通
                            // 道形）：声明无 var() 而 attr() 产物引入 var() 引用、
                            // 属性为 font-size——注册 font 相对单位自订属性计算值
                            // （em↔元素 font-size 连边）与 font-size 声明（经 attr
                            // 值引用该属性）闭环 → 整声明 invalid at computed-value
                            // time（attr-cycle「Cycle in non-custom property」16px
                            // 钉面；对照 no-cycle 形 var 在声明 fallback 位＝非环
                            // 引入 48px 不受扰、嵌套 attr 全解产物无 var 同不受
                            // 扰）。窄域缘由：注册表在 engine 侧 style-system 不
                            // 可见——真值站＝注册表跨层桥接＋依赖边追踪
                            //（font-property-unit-cycles 65F 族挂账域）。
                            // FIXME(k261+): 注册表桥接后按注册 em 值精确连边。
                            if prop == "font-size" && !has_substitution_fn_call(v) && has_substitution_fn_call(&sub) {
                                return false;
                            }
                        } else if crate::property::apply::apply_property_value(
                            &mut crate::property::ComputedStyle::default(),
                            prop,
                            &sub,
                        ) {
                            *v = sub;
                            return true;
                        } else if sub_has_attr {
                            // 替换产物仍含不可再解 attr( 残迹（`attr(` 破形）
                            // → fallback 强制臂（css-values-5 §attr：产物无效
                            // fallback 胜——语料 animation-name `type(*), anim`
                            // 产物 `attr(` → `anim`、font-weight `type(<number>),
                            // 10` 产物 `attr(` → `10`）。强制产物再过 oracle
                            //（fallback 亦可无效），仍无效 → IACVT。
                            // <https://drafts.csswg.org/css-values-5/#attr-notations>
                            match zero_css_parser::values::substitute_attr_values_fallback_forced(v, &reader) {
                                Some(std::borrow::Cow::Owned(sub2))
                                    if crate::property::apply::apply_property_value(
                                        &mut crate::property::ComputedStyle::default(),
                                        prop,
                                        &sub2,
                                    ) =>
                                {
                                    *v = sub2;
                                    return true;
                                }
                                _ => return false,
                            }
                        } else {
                            // 具体终形产物对属性文法无效 → IACVT（css-values-5
                            // §attr：fallback 只覆盖 attr 级失败，属性文法级
                            // 无效是声明级 invalid、不得 fallback 重试——
                            // width `attr(data-foo type(<number>), 30px)` 产物
                            // 10 → unset 钉面）。
                            // <https://drafts.csswg.org/css-values-5/#attr-notations>
                            return false;
                        }
                        *v = sub;
                        true
                    }
                    // IACVT → 调用方丢整条声明。
                    None => false,
                }
            };
            // k271：attr 材料自定义项登记（subst 改值前按原件收名——css-
            // values-4 §attr-security：attr() 产物文本替换后词痕消失，仅凭
            // `tainted` 旗（产物取 URL 形）漏 `type(*)` 名字产物形；经 var()
            // 名字实参通道引用的消费声明在 drops 收口）。
            // <https://drafts.csswg.org/css-values-4/#attr-security>
            let mut attr_material_customs: Vec<String> = Vec::new();
            fn collect_attr_material(out: &mut Vec<String>, p: &str, v: &str) {
                if p.starts_with("--") && zero_css_parser::values::has_attr_word(v) && !out.iter().any(|n| n == p) {
                    out.push(p.to_string());
                }
            }
            for (p, v, ..) in matching.iter() {
                collect_attr_material(&mut attr_material_customs, p, v);
            }
            for (p, v, ..) in host_matching.iter() {
                collect_attr_material(&mut attr_material_customs, p, v);
            }
            for (p, v, ..) in slotted_matching.iter() {
                collect_attr_material(&mut attr_material_customs, p, v);
            }
            for (p, v, _) in inline_decls.iter() {
                collect_attr_material(&mut attr_material_customs, p, v);
            }
            hints.retain_mut(|(_, v)| subst("", v));
            matching.retain_mut(|(p, v, ..)| subst(p, v));
            host_matching.retain_mut(|(p, v, ..)| subst(p, v));
            slotted_matching.retain_mut(|(p, v, ..)| subst(p, v));
            inline_decls.retain_mut(|(p, v, _)| subst(p, v));
            // 取 URL 属性经 var() 取污染自定义项 → 整条声明丢弃（IACVT，
            // 回落初值——background-image 初值 none）。attr 产物只经文本替换
            // 进入自定义项值，须在代入后的级联输入上按名追引用（词痕已消失，
            // 4.75 重裁站失察此链）。驱动：attr-security-animation/transition/
            // universal-selector 三页 `image-set(var(--s))` 链（g45 image-set
            // 文法位放行前被文法拒意外遮蔽）。跨元素继承同名项不在本站视野
            //（FIXME: 污染旗标随 custom map 传递后按消费站收口）。
            // <https://drafts.csswg.org/css-values-4/#attr-security>
            // k271 补名字实参通道（css-values-5 §attr-security＋css-variables-2
            // §replace-a-var-function）：`--name: attr(…type(*))`（名字产物，
            // 非 URL 形不入 tainted_customs）经 `var(var(--name))` 名字实参通
            // 道引用时污染代入值整体（驱动：variable-reference-name-substitution
            // -attr-taint 页 through-another-custom-property／earlier-value 两键）。
            // 名字实参＝顶层逗号前段整段扫描（`var(var(--name))` 名字段内嵌
            // var() 命中；值通道纯名引用不误伤——污染只对 <url> 生效）；fallback
            // 非名字通道不扫。FIXME: 传递闭包（`--mid: var(--name)` 二跳链）未
            // 建，语料未覆盖。
            // <https://drafts.csswg.org/css-values-5/#attr-security>
            if !tainted_customs.is_empty() || !attr_material_customs.is_empty() {
                fn var_refs_custom(value: &str, name: &str) -> bool {
                    let mut from = 0;
                    while let Some(rel) = value[from..].find("var(") {
                        let start = from + rel + 4;
                        let rest = value[start..].trim_start();
                        let ident_end = rest
                            .find(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_'))
                            .unwrap_or(rest.len());
                        if &rest[..ident_end] == name {
                            return true;
                        }
                        from = start;
                    }
                    false
                }
                // 名字实参通道引用扫描：每 var( 调用整消费取名字段（顶层逗号
                // 前段），字段内嵌 var() 引用即命中（`var(var(--name))`）。
                fn var_name_arg_refs_custom(value: &str, name: &str) -> bool {
                    let mut idx = 0usize;
                    while let Some(rel) = value[idx..].find("var(") {
                        let off = idx + rel;
                        let inner_start = off + 4;
                        let Some(end) = crate::computed::find_matching_paren(value, inner_start) else {
                            return false;
                        };
                        let (name_part, _) = crate::computed::split_var_name_fallback(&value[inner_start..end]);
                        if var_refs_custom(name_part, name) {
                            return true;
                        }
                        idx = end + 1;
                    }
                    false
                }
                let drops = |prop: &str, v: &str| {
                    !prop.starts_with("--")
                        && zero_css_parser::values::attr_target_fetches_url(prop)
                        && (tainted_customs.iter().any(|name| var_refs_custom(v, name))
                            || attr_material_customs
                                .iter()
                                .any(|name| var_name_arg_refs_custom(v, name)))
                };
                matching.retain_mut(|(p, v, ..)| !drops(p, v));
                host_matching.retain_mut(|(p, v, ..)| !drops(p, v));
                slotted_matching.retain_mut(|(p, v, ..)| !drops(p, v));
                inline_decls.retain_mut(|(p, v, _)| !drops(p, v));
            }
        }
        let cache_key_ref = CascadeKeyRef {
            hints: &hints,
            matching: &matching,
            host_matching: &host_matching,
            slotted_matching: &slotted_matching,
            inline: &inline_decls,
            ua: &ua_decl_inputs,
            quirks: quirks_mode == QuirksMode::Quirks,
        };
        // k131 Face C：shadow @function 页禁用级联组合缓存——键＝声明文本，
        // 不含声明定义树（scope_root NodeId）；跨树同键会以首元素的作用域归域
        // 回放（错树查表）。表空页门恒开＝Face C 前形态。
        // k133：文档表 part 声明未入 CascadeKeyRef 键序列（FIXME(k134+)：键集成
        // 随嵌套树排序一并做）——该源非空时禁用组合缓存防跨调用陈旧命中（罕见
        // 源：仅带 part 属性且命中文档表规则的元素；常规页零影响）。
        let cascade_cacheable = !author_attr_active && self.scope_fn_tables.is_empty() && doc_part_matching.is_empty();
        let outcome: std::sync::Arc<CascadeOutcome> = match if cascade_cacheable {
            self.cascade_cache.lookup_ref(&cache_key_ref)
        } else {
            None
        } {
            Some(hit) => {
                // K3 探针（T105）：级联缓存命中计数（跨带持续表——skeleton→styled
                // 带间命中率即既有复用资产的实测产出）。
                probe::note_cascade_cache(true);
                hit
            }
            None => {
                // K3 探针（T105）：未命中仅在查找确有发生时计数（attr() 活跃臂
                // 与 k131 禁用臂跳过查找，不入账）。
                if cascade_cacheable {
                    probe::note_cascade_cache(false);
                }
                // 1.5. 展开简写属性（保留层索引）：非 UA 段 = 表现提示 + 匹配声明 + 内联样式
                // + 宿主段（45 号 M1，仅 host 元素非空）。末三位 = style 属性标志、
                // tree_context（CSS Scoping §5 树上下文轴，cascade.rs CascadeOrder）与
                // 声明 origin 树作用域根（k131 Face C——4.755 站按胜者作用域链查函数表；
                // 排序不消费该轴，cascade.rs CascadeOrder::scope_root）。末位 = k272
                // rule_seq（声明所属样式规则标识；段间偏移防同值误组——各段独立
                // vec 计数，matching 主段原值、part 并入段 +1_000_000（上方合并点）、
                // doc_part/host/slotted 段 +2/3/4_000_000、hints u32::MAX-3、内联
                // u32::MAX-2；同段内同值＝同规则）。
                #[allow(clippy::type_complexity)]
                let mut expanded_with_layer: Vec<(
                    String,
                    String,
                    bool,
                    (u32, u32, u32),
                    Option<usize>,
                    bool,
                    u8,
                    Option<NodeId>,
                    u32,
                )> = Vec::new();
                if !hints.is_empty() {
                    #[allow(clippy::type_complexity)]
                    let input: Vec<(String, String, bool, (u32, u32, u32))> = hints
                        .iter()
                        .map(|(p, v)| (p.clone(), v.clone(), false, (0, 0, 0)))
                        .collect();
                    for (prop, val, imp, spec) in shorthand::expand_shorthands(&canon_random_inputs(input)) {
                        expanded_with_layer.push((
                            prop,
                            val,
                            imp,
                            spec,
                            None,
                            false,
                            own_tree_ctx,
                            element_scope_root,
                            u32::MAX - 3,
                        ));
                    }
                }
                for (property, value, important, specificity, layer_index, rule_seq) in &matching {
                    let input = vec![(property.clone(), value.clone(), *important, *specificity)];
                    let expanded = shorthand::expand_shorthands(&canon_random_inputs(input));
                    for (prop, val, imp, spec) in expanded {
                        expanded_with_layer.push((
                            prop,
                            val,
                            imp,
                            spec,
                            *layer_index,
                            false,
                            own_tree_ctx,
                            element_scope_root,
                            *rule_seq,
                        ));
                    }
                }
                // k133：文档表 part 声明独立展开——保持外树上下文（tree_context=0），
                // §6.1 normal 外树胜/important 内树反转由 cascade 轴完成。
                for (property, value, important, specificity, layer_index, rule_seq) in &doc_part_matching {
                    let input = vec![(property.clone(), value.clone(), *important, *specificity)];
                    let expanded = shorthand::expand_shorthands(&canon_random_inputs(input));
                    for (prop, val, imp, spec) in expanded {
                        expanded_with_layer.push((
                            prop,
                            val,
                            imp,
                            spec,
                            *layer_index,
                            false,
                            0,
                            element_scope_root,
                            rule_seq + 2_000_000,
                        ));
                    }
                }
                // 45 号 M1：宿主段声明展开——tree_context=1（shadow 树上下文）。
                // 仅本元素为 shadow host 且其树有样式表时非空（收集见上方步骤 1）。
                for (property, value, important, specificity, layer_index, rule_seq) in &host_matching {
                    let input = vec![(property.clone(), value.clone(), *important, *specificity)];
                    let expanded = shorthand::expand_shorthands(&canon_random_inputs(input));
                    for (prop, val, imp, spec) in expanded {
                        expanded_with_layer.push((
                            prop,
                            val,
                            imp,
                            spec,
                            *layer_index,
                            false,
                            1,
                            host_scope_root,
                            rule_seq + 3_000_000,
                        ));
                    }
                }
                // 45 号 M2：slotted 段声明展开——tree_context=1（shadow 树上下文，同
                // 宿主段；css-cascade-5 §6.1：外树 normal 胜 shadow 段 normal、important
                // 反转）。仅被分配元素非空（收集见上方步骤 1.2）。
                for (property, value, important, specificity, layer_index, rule_seq) in &slotted_matching {
                    let input = vec![(property.clone(), value.clone(), *important, *specificity)];
                    let expanded = shorthand::expand_shorthands(&canon_random_inputs(input));
                    for (prop, val, imp, spec) in expanded {
                        expanded_with_layer.push((
                            prop,
                            val,
                            imp,
                            spec,
                            *layer_index,
                            false,
                            1,
                            slotted_scope_root,
                            rule_seq + 4_000_000,
                        ));
                    }
                }
                if !inline_decls.is_empty() {
                    #[allow(clippy::type_complexity)]
                    let input: Vec<(String, String, bool, (u32, u32, u32))> = inline_decls
                        .iter()
                        .map(|(p, v, imp)| (p.clone(), v.clone(), *imp, (1, 0, 0)))
                        .collect();
                    let expanded = shorthand::expand_shorthands(&canon_random_inputs(input));
                    for (prop, val, imp, spec) in expanded {
                        // 内联样式没有 layer，使用 None；R4245：标记 style 属性级联上下文
                        //（排序在 unlayered 之上；revert-layer 回退「上一上下文」= author origin）
                        // 45 号 M1：style 属性属宿主元素自身（外树上下文），tree_context=0。
                        // k131 Face C：内联声明归属元素所在树（作用域根同主匹配段）。
                        // k133：part 竞争窗内内联声明随元素所在树（shadow 内树）升
                        // tree_context（§6.1 外树 part 规则 normal 胜内联）。
                        expanded_with_layer.push((
                            prop,
                            val,
                            imp,
                            spec,
                            None,
                            true,
                            own_tree_ctx,
                            element_scope_root,
                            u32::MAX - 2,
                        ));
                    }
                }
                // UA 展开列表（原 1.7 尾段：借用在 declarations 构造，此处随 outcome 缓存）。
                let ua_expanded: Vec<(String, String, bool, (u32, u32, u32))> = if !ua_decl_inputs.is_empty() {
                    let shorthand_inputs: Vec<(String, String, bool, (u32, u32, u32))> = ua_decl_inputs
                        .iter()
                        .map(|(property, value, important, specificity, _layer_index)| {
                            (property.clone(), value.clone(), *important, *specificity)
                        })
                        .collect();
                    shorthand::expand_shorthands(&canon_random_inputs(shorthand_inputs))
                } else {
                    Vec::new()
                };
                // 2. 构建 CascadedDeclaration 列表（借用展开段，不克隆）。UA 段与 author 段的
                // position 各自从 0 起（既有语义：origin 优先级先于 position，position 仅在
                // 同 origin 内比较，两段内部各自唯一）。
                let mut declarations: Vec<CascadedDeclaration> =
                    Vec::with_capacity(ua_expanded.len() + expanded_with_layer.len());
                for (position, (property, value, important, specificity)) in ua_expanded.iter().enumerate() {
                    declarations.push(CascadedDeclaration {
                        property: property.as_str(),
                        value: value.as_str(),
                        order: CascadeOrder::new(Origin::UserAgent, None, *specificity, position, *important),
                    });
                }
                for (
                    position,
                    (
                        property,
                        value,
                        important,
                        specificity,
                        layer_index,
                        style_attribute,
                        tree_context,
                        scope_root,
                        rule_seq,
                    ),
                ) in expanded_with_layer.iter().enumerate()
                {
                    declarations.push(CascadedDeclaration {
                        property: property.as_str(),
                        value: value.as_str(),
                        order: CascadeOrder {
                            origin: Origin::Author,
                            layer_index: *layer_index,
                            specificity: *specificity,
                            position,
                            important: *important,
                            style_attribute: *style_attribute,
                            tree_context: *tree_context,
                            scope_root: *scope_root,
                            rule_seq: *rule_seq,
                        },
                    });
                }
                // 3. 运行级联算法（apply-on-dummy 合法性探测：非法值声明按未声明处理，
                //    较低优先级合法声明可胜出；driving：keywords-000 `background:"red"`）
                // R4449：级联同时产出各属性胜者 CascadeOrder 旁表——供 compute 延迟臂做
                // logical/physical 别名消解（键名经 resolve_var/expand_pending_shorthands 变换
                // 后保持稳定，旁表按键名对齐）。
                let (
                    cascaded,
                    cascade_orders,
                    custom_revert_fallbacks,
                    kw_subst_decls,
                    ua_fallback_segment,
                    revert_won_original_orders,
                ) = cascade::cascade_with_orders(declarations, quirks_mode == QuirksMode::Quirks);
                // k319：UA 段旁表 owned 化（借声明原文 → String；仅 author revert 胜者页
                // 付费，Outcome 进组合缓存后命中页零重复）。
                let ua_fallback_segment = ua_fallback_segment.map(|seg| {
                    seg.into_iter()
                        .map(|(k, v, o)| (k.to_string(), v.to_string(), o))
                        .collect::<Vec<_>>()
                });
                // 刀 I important-tier（css-cascade-4 §importance）：胜者 order 带
                // `!important` 的属性集——动画声明排序低于 important 声明，
                // `AnimationClock::apply_to_computed_style` 施值门数据源。
                let mut important_won_props: Vec<String> = cascade_orders
                    .iter()
                    .filter(|(_, order)| order.important)
                    .map(|(name, _)| name.clone())
                    .collect();
                important_won_props.sort();
                important_won_props.dedup();
                let produced = std::sync::Arc::new(CascadeOutcome {
                    expanded: expanded_with_layer,
                    cascaded,
                    orders: cascade_orders,
                    custom_revert_fallbacks,
                    kw_subst_decls,
                    important_won_props: std::sync::Arc::new(important_won_props),
                    ua_fallback_segment,
                    revert_won_original_orders,
                });
                // attr 活跃元素：替换后值逐元素异（键=声明文本），不入共享缓存防毒化。
                // k131 Face C：shadow @function 页同门（键无声明定义树——见上方
                // cascade_cacheable 注）。
                if cascade_cacheable {
                    self.cascade_cache
                        .insert_ref(&cache_key_ref, std::sync::Arc::clone(&produced));
                }
                produced
            }
        };
        // K3 探针（T105）：cascade 相闭合（展开 + 声明装配 + 级联缓存 + 级联算法产出）。
        if let Some(t) = k3t.as_mut() {
            t.mark_cascade();
        }
        // 后续阶段按共享引用消费（Arc 只读安全；继承/计算值仍每元素执行——依赖父链，
        // 不在缓存范围）。
        let expanded_with_layer = &outcome.expanded;
        let cascaded = &outcome.cascaded;
        let mut cascade_orders = &outcome.orders;
        let custom_revert_fallbacks = &outcome.custom_revert_fallbacks;

        // 4. 收集自定义属性（继承父元素 + 当前元素自身声明覆盖）
        // CSS 自定义属性是继承属性：`:root { --x }` 定义的变量需对后代可见。
        // R5114：装配为不可变共享表（子链经 Arc 克隆继承；ComputedStyle 随计算样式持有同 Arc）。
        // DF-1（R5114 返修）：元素级联无自身 `--` 声明、且注册表对父表无增删时，gather
        // 结果与父表逐键相同——直接共享父 Arc。旧实现逐元素全量深拷贝（注释宣称共享
        // 实则零共享），内存随「元素数 × 继承变量数」线性膨胀（3000 元素 × 300 变量
        // 实测 293MB 保留；github.com 形态根声明主题变量、全树继承，估算上百 MB）。
        // OPTIMIZATION: 三项门控（无自身 `--` / k153 zwmt 标记 / k248 typed 注册属性）
        // 合并为对 cascaded 的单趟扫描：旧实现分别 keys().all + iter().any + 再来
        // iter().any，无 `--` 键页（bilibili 多数元素）仍对每个声明值做整串
        // contains("/* zwmt */") 扫描并重复遍历 map。
        let mut no_own_custom = true;
        let mut own_zwmt_active = false;
        // k248：registered `<length>` typed 求值 own 级联门——gather 缓存读写
        // 双向旁路（同 own_zwmt_active 先例：typed 产物 font 依赖，缓存键无
        // font 维度）。站级扫描在 gather 建成后（4.5 前，见下方 k248 块）。
        // k263：扩数值 syntax（<number>/<integer>/<angle>/<percentage>——
        // calc 形 font 相对单位 typed 站同域，font 基依赖同缓存旁路缘由）。
        // k292：扩 <color>（分型门站同域——IACVT inherit 臂产物依赖父表，
        // gather 缓存键无本元素 IACVT 维度，同旁路缘由）。
        let mut own_typed_registered_active = false;
        let has_registered_properties = !self.registered_properties.is_empty();
        for (k, v) in cascaded {
            if !k.starts_with("--") {
                continue;
            }
            no_own_custom = false;
            // k153：typed `<length>` mixin 参数绑定标记（css-parser 展开站
            // `/* zwmt */` 尾注）在 own `--*` 级联值——gather 缓存**读写双向
            // 旁路**（typed 计算值产物 font 依赖，缓存键无 font 维度；仿
            // own_attr_active 旁路先例）。表级计算在 gather 建成后（下方
            // 4.5 前）。父表值随父元素 compute 期已变换（标记已消失）。
            if v.contains("/* zwmt */") {
                own_zwmt_active = true;
            }
            if has_registered_properties
                && !own_typed_registered_active
                && self.registered_properties.get(k.as_str()).is_some_and(|reg| {
                    matches!(
                        reg.syntax.as_deref(),
                        Some("<length>")
                            | Some("<number>")
                            | Some("<integer>")
                            | Some("<angle>")
                            | Some("<percentage>")
                            | Some("<color>")
                    )
                })
            {
                own_typed_registered_active = true;
            }
        }
        let parent_shareable = no_own_custom
            && self.registered_properties.iter().all(|(name, reg)| {
                let present = parent_custom.contains_key(name);
                if reg.inherits {
                    // 步骤 3 初值兜底仅父表缺名时插入：父表已有 → no-op，可共享。
                    reg.initial_value.is_none() || present
                } else {
                    // 非继承：父表含名须剔除（gather 步骤 1）、父表缺名且有初值须补
                    // （步骤 3）——任一成立都改变父表，不可共享。
                    !present && reg.initial_value.is_none()
                }
            });
        self.custom_properties = if parent_shareable {
            parent_custom.clone()
        } else {
            // OPTIMIZATION s220：gather 组合记忆化——`gather_custom_properties` 是
            // (父表, 自身 `--` 子集, 注册表) 的纯函数，而真实站点上同组合的元素
            // 数量远大于组合数（github.com 上 10.7k 次 gather/轮实际只有 ~10 个
            // 元素带自身 `--`、注册表 1 项且逐元素注册检查失败，组合数 <20；深拷贝
            // ~2.2k 项父表每轮累计 3.6s）。键的身份语义见 [`CustomGatherKey`]；
            // CSS Cascading 5 §custom-properties 继承语义不变
            //（https://drafts.csswg.org/css-variables/#inheritance）——命中复用的
            // 表与重算产出逐键相同，未命中才真正 gather。
            let mut own_custom: Vec<(String, String)> = cascaded
                .iter()
                .filter(|(k, _)| k.starts_with("--"))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            own_custom.sort();
            // CSS Values 5 §attr-notations：attr() 在 custom property 值内
            // 识别（--x: attr(data-foo) 语料面）——compute 期元素级替换，var
            // 消费方经 resolve_var 拿已替换文本。含 attr( 的组合逐元素异值
            // （缓存键＝声明文本，不区分属性表状态）——跳过缓存读写防毒化；
            // 父表值已在本元素祖先 compute 期替换（attr( 已消失），无需重扫。
            // 替换失败（属性缺失/型不合且无 fallback——IACVT）→ 丢自身项
            // （回落继承同名——FIXME: guaranteed-invalid 语义细化）。
            // https://drafts.csswg.org/css-values-5/#attr-notations
            let own_attr_active = own_custom
                .iter()
                .any(|(_, v)| zero_css_parser::values::has_attr_word(v));
            // CSS Values 5 §attr-notations：attr() 在 custom property 值内
            // 识别（--x: attr(data-foo) 语料面）——compute 期元素级替换，var
            // 消费方经 resolve_var 拿已替换文本。outcome 为同键兄弟共享缓存
            //（属性表逐元素异值）——替换落本地视图，共享 Arc 只读不回写防
            // 毒化；含 attr( 的组合逐元素异值（缓存键＝声明文本，不区分属性
            // 表状态）——跳过 s220 缓存读写。父表值已在本元素祖先 compute 期
            // 替换（attr( 已消失），无需重扫。替换失败（属性缺失/型不合且无
            // fallback——IACVT）→ 丢自身项（回落继承同名——FIXME:
            // guaranteed-invalid 语义细化）。
            // https://drafts.csswg.org/css-values-5/#attr-notations
            // k272：revert-layer/revert-rule 替换产物消费 k159 旁表（级联段序——
            // 层/规则回退目标），gather 结果多出旁表依赖：缓存键＝声明文本不含
            // 级联段序（同声明异层栈的组合回退目标异值）——旁表非空时跳过缓存
            // 读写防毒化（attr 先例同款；revert 族页罕见，常态零开销）。
            let own_revert_fallback_active = !custom_revert_fallbacks.is_empty();
            let cached =
                if own_attr_active || own_zwmt_active || own_typed_registered_active || own_revert_fallback_active {
                    None
                } else {
                    self.custom_gather_cache.iter().rev().find(|(k, _)| {
                        k.registered_gen == self.registered_properties_gen
                            && std::sync::Arc::ptr_eq(&k.parent, parent_custom)
                            && k.own_custom == own_custom
                    })
                };
            if let Some((_, hit)) = cached {
                hit.clone()
            } else if own_attr_active {
                let reader = |name: &str| doc.get_attribute(element, name);
                let mut view = cascaded.clone();
                let mut iacvt: Vec<String> = Vec::new();
                for (k, v) in view.iter_mut() {
                    if !k.starts_with("--") || !zero_css_parser::values::has_attr_word(v) {
                        continue;
                    }
                    match zero_css_parser::values::substitute_attr_values(v, &reader) {
                        Some(std::borrow::Cow::Owned(sub)) => {
                            // css-values-5 §attr-notations：替换产物携带 url
                            // → custom property guaranteed-invalid（custom
                            // 属性不接纳 url 对象——语料 `--x: attr(data-foo
                            // type(<url>))` 行 expected unset 钉面）。丢自身
                            // 项（gCS 回 ''，同 IACVT 观测）。
                            // <https://drafts.csswg.org/css-values-5/#attr-notations>
                            if sub.to_ascii_lowercase().contains("url(") {
                                iacvt.push(k.clone());
                            } else {
                                *v = sub;
                            }
                        }
                        Some(std::borrow::Cow::Borrowed(_)) => {}
                        None => iacvt.push(k.clone()),
                    }
                }
                // IACVT：丢自身项（回落继承同名——FIXME: guaranteed-invalid
                // 语义细化）。
                for k in iacvt {
                    view.remove(&k);
                }
                CustomProperties::new(gather_custom_properties(
                    &view,
                    parent_custom,
                    &self.registered_properties,
                    custom_revert_fallbacks,
                ))
            } else {
                let built = CustomProperties::new(gather_custom_properties(
                    cascaded,
                    parent_custom,
                    &self.registered_properties,
                    custom_revert_fallbacks,
                ));
                if self.custom_gather_cache.len() >= CUSTOM_GATHER_CACHE_CAP {
                    self.custom_gather_cache.remove(0);
                }
                // k153：own_zwmt_active（typed 绑定标记）不入缓存——产物
                // font 依赖，缓存键无 font 维度（旁路读写见 own_zwmt_active
                // 检测点）。
                if !own_zwmt_active && !own_typed_registered_active && !own_revert_fallback_active {
                    self.custom_gather_cache.push((
                        CustomGatherKey {
                            parent: std::sync::Arc::clone(parent_custom),
                            own_custom,
                            registered_gen: self.registered_properties_gen,
                        },
                        std::sync::Arc::clone(&built),
                    ));
                }
                built
            }
        };

        // k153：typed `<length>` mixin 参数绑定计算值代入（css-mixins-1
        // §mixin-arguments「computed values of the arguments are substituted」
        // ——m8/m15）。展开站绑定值带 `/* zwmt */` 尾注（parse 期无元素语境），
        // 本站按应用元素级联 font-size 胜者解算 px 后回写表值；typed 解析失败
        // 删键（typed 强制失败＝guaranteed-invalid＝不绑定语义，m9 同构）。
        // gather 缓存已双向旁路（own_zwmt_active 检测点）。父表值随父元素
        // compute 期已变换（标记已消失），此处仅 own 值扫描。
        // <https://drafts.csswg.org/css-mixins-1/#mixin-arguments>
        if own_zwmt_active {
            // font-size 级联胜者窄解：Px 直取；em/% 相对**父 font-size**
            //（font-size 自身 em/% 语义＝父基，resolve_computed_style_with_container
            // font-size 臂同式）；rem 根基；他单位走 resolve_length 父基；
            // var/函数形未解（4.5 在后）回落根 font——窄域记档
            // FIXME(k153+): font-size: var(...) 等未解形。
            let font_px = own_font_size_px(cascaded, parent_style, self.viewport_width, self.viewport_height);
            let table = std::sync::Arc::make_mut(&mut self.custom_properties);
            let mut drop_keys: Vec<String> = Vec::new();
            for (k, v) in table.iter_mut() {
                if !k.starts_with("--") || !v.contains("/* zwmt */") {
                    continue;
                }
                let stripped = v.replace("/* zwmt */", "").trim().to_string();
                match typed_length_px(&stripped, font_px) {
                    Some(px) => *v = px,
                    None => drop_keys.push(k.clone()),
                }
            }
            for k in drop_keys {
                table.remove(&k);
            }
        }

        // k248：@property 注册 custom property typed `<length>` 求值站
        //（css-properties-values-api：syntax ≠ `*` 的注册属性计算值按 syntax
        // 分量类型求值——本站把表内注册键值解算成 px 串，var() 消费端与
        // getComputedStyle 见 typed 产物）。窄域四重门：
        // ① gate＝own 级联含注册 `<length>`/`<color>` 键（parent_shareable 快道天然无
        // own custom 不进站；父表值随父元素 compute 期已变换——px 串重解
        // 幂等，em 不会二次缩放）；② gather 缓存读写双向旁路
        //（own_typed_registered_active——产物 font 依赖，own_zwmt_active
        // 同型）；③ 值含未消解替换函数 var(/env(/attr(/inherit(/if( → 原样
        // 保留（本站无先序替换语境，typed 拒＝删键会翻转既有 raw 直通行——
        // FIXME(k248+): 预序替换后 typed 求值）；③b 字体度量单位 ex/cap/ch/
        // ic 及 em 环形（font-size 胜者 var() 形——消费端父基语义）→ 原样
        // 保留（首轮电池 pva P2F=4 收窄——见循环内注）；④ 求值失败
        //（语法外：percentage/关键字/裸数/非色文法等不可解）→ k292 IACVT
        // inherit 臂（inherits:true 取父表计算态值——css-properties-values-api-1
        // §2.4；父表缺名/非继承 → 删键：guaranteed-invalid 域后代 gather 回落
        // 注册初值）。k293 勘形订正：消费端 var() 引用未声明注册名由 gather
        // 步骤 3 initial 兜底直解（registered-properties-inheritance
        // 「--non-inherited-length-3 → 50px」判例既有绿）；k292 时误挂账的
        // 缺口实形＝继承面携带 raw 残形（已由 k288 站 k293 计算值落表收口）。
        // <https://drafts.css-houdini.org/css-properties-values-api/#registering-custom-properties>
        // k286：分型失败标记旁表（IACVT 标记，装配点挂 style；
        // 非继承、每元素重算）。
        let mut typed_invalid_custom_props: Vec<String> = Vec::new();
        if own_typed_registered_active {
            let font_px = own_font_size_px(cascaded, parent_style, self.viewport_width, self.viewport_height);
            // k287：根元素位（rem 环域判定——rem 根基仅在根元素 font-size
            // 槽自引成环，§2.7.1）。
            let at_root = parent_style.is_none();
            // k263：§2.7.1 环臂父基——本元素 font-* 槽声明 var() 引用本属性
            // 即与元素 font-size 连边闭环 → font 相对单位按**父级** font 解析
            //（font-* 槽 eval_font_slot_* 站同基约定；tentative 页
            // 「uses parent <unit>」判例——19.2 双基分裂收口）。
            let parent_font_px = parent_style
                .map(|ps| match &ps.font_size {
                    zero_css_parser::values::LengthValue::Px(v) => *v,
                    _ => computed::ROOT_FONT_SIZE,
                })
                .unwrap_or(computed::ROOT_FONT_SIZE);
            let table = std::sync::Arc::make_mut(&mut self.custom_properties);
            let mut drop_keys: Vec<String> = Vec::new();
            for (k, v) in table.iter_mut() {
                let Some(reg) = self.registered_properties.get(k) else {
                    continue;
                };
                let lower = v.to_ascii_lowercase();
                if ["var(", "env(", "attr(", "inherit(", "if("]
                    .iter()
                    .any(|f| lower.contains(f))
                {
                    continue;
                }
                match reg.syntax.as_deref() {
                    Some("<length>") => {
                        // k258：calc 混写 lh 形保 raw 先于 k263 臂（lh 在 calc
                        // 求值器无环信号域——k258 消费站据 raw lh 文本判环；
                        // plain lh 形归下方 k287 单位分路域）。
                        if lower.contains("calc(") && computed::contains_lh_rlh_unit(v) {
                            continue;
                        }
                        // k263：calc 形＋font 相对单位 token（词边界精确，
                        // em≠rem）——font-* 槽 var() 引用形＝父基（§2.7.1 环
                        // 臂），否则自身 font 基（「no cycle uses element
                        // <unit>」判例，metric ctx 补 cap/ic 缺口）；font-size
                        // 未解（var() 形/缺省）非引用值含 em 保 raw（既有 em
                        // 环守卫域——typed px 会抹 font-size em 环信号）。
                        // plain 维量形维持下方既有 skip 域——unit-cycles
                        // normative 页「may not be referenced」unset 判例不受扰。
                        if lower.contains("calc(") && contains_font_relative_unit(&lower) {
                            let referenced = font_slot_references_var(cascaded, k);
                            let basis = if referenced { parent_font_px } else { font_px };
                            let font_size_unresolved = !referenced
                                && cascaded.get("font-size").is_none_or(|raw| {
                                    let raw = raw.trim();
                                    raw.is_empty() || raw.to_ascii_lowercase().contains("var(")
                                });
                            if !(font_size_unresolved && lower.contains("em")) {
                                if let Some(px) = typed_registered_calc_font_unit_px(
                                    v,
                                    basis,
                                    self.viewport_width,
                                    self.viewport_height,
                                ) {
                                    *v = px;
                                }
                            }
                            // 成败都离开——None 保 raw（新域保守，不删键：
                            // raw 直通维持既有读面行为）。
                            continue;
                        }
                        // k287：plain 维量形按单位分路（css-properties-values-api-1
                        // §2.7.1 Dependency Cycles via Relative Units——环域判定
                        // 精确到单位与槽消费关系；词边界 parse_length 类型分路
                        // 取代既有 ex/ch/lh 子串门＋em 守卫）：
                        // · cap/ic/r- 根变体族——本站无度量/根基 ctx，保 raw
                        //   （既有 skip 域——resolve_length 默认度量产 0）；
                        // · rem——根基独立于槽（仅根元素 font-size 槽引用成环，
                        //   归 4.75 k287 环站）；非环域 typed 绝对化 '2rem'→
                        //   '32px'（gCS 读面 rem×元素 font 漂移根除）；
                        // · lh/rlh——line-height 槽（k258 域）或 font-size 槽
                        //   引用成环（lh→line-height→font-size 依赖链）；非环
                        //   域 typed 绝对化 @ 自身行高基；
                        // · em/ex/ch——font-size 槽 var() 形（含直引用，引用形
                        //   ⊆ var( 子串形）保 raw 归 4.75 k287 环站走查；槽已解
                        //   （字面）或缺省（基＝父 font，own_font_size_px k287
                        //   缺省臂）→ 声明元素绝对化（unit-cycles「Inherited
                        //   lengths with em/ex units may be used」判例族）。
                        let fs_var_form = cascaded.get("font-size").is_some_and(|raw| {
                            let raw = raw.trim();
                            raw.is_empty() || raw.to_ascii_lowercase().contains("var(")
                        });
                        let skip_raw = match zero_css_parser::values::parse_length(v.trim()) {
                            Some(zero_css_parser::values::LengthValue::Rem(_)) => {
                                at_root && font_slot_references_var(cascaded, k)
                            }
                            Some(zero_css_parser::values::LengthValue::Lh(_))
                            | Some(zero_css_parser::values::LengthValue::Rlh(_)) => {
                                font_slot_references_var(cascaded, k) || line_height_slot_references_var(cascaded, k)
                            }
                            Some(zero_css_parser::values::LengthValue::Em(_))
                            | Some(zero_css_parser::values::LengthValue::Ex(_))
                            | Some(zero_css_parser::values::LengthValue::Ch(_)) => fs_var_form,
                            Some(
                                zero_css_parser::values::LengthValue::Cap(_)
                                | zero_css_parser::values::LengthValue::Ic(_)
                                | zero_css_parser::values::LengthValue::Rex(_)
                                | zero_css_parser::values::LengthValue::Rcap(_)
                                | zero_css_parser::values::LengthValue::Rch(_)
                                | zero_css_parser::values::LengthValue::Ric(_),
                            ) => true,
                            // 绝对单位/视口/数值形 → 直落 typed 求值（既有域）。
                            Some(_) => false,
                            // 不可分型残形（多 token/未知单位族）——既有子串门兜底
                            // 保 raw（'rex' 等可分型族已归上臂）。
                            None => ["ex", "cap", "ch", "ic", "lh"].iter().any(|m| lower.contains(m)),
                        };
                        if skip_raw {
                            continue;
                        }
                        let own_lh_px = own_line_height_px(cascaded, parent_style, font_px);
                        match typed_registered_length_px(
                            v,
                            font_px,
                            own_lh_px,
                            self.viewport_width,
                            self.viewport_height,
                        ) {
                            Some(px) => *v = px,
                            // k292：IACVT inherit 臂（css-properties-values-api-1
                            // §2.4「invalid at computed-value time」× inherits）。
                            None => match iacvt_inherited_value(parent_style, k, reg.inherits) {
                                Some(pv) => *v = pv.clone(),
                                None => drop_keys.push(k.clone()),
                            },
                        }
                    }
                    // k292：<color> 分型门（css-properties-values-api-1 §3
                    // compute the value；解析器与 engine gCS 读面
                    // canonicalize_scalar 同源 parse_color——合法保 raw，读面
                    // 分型串化「pink→rgb(255,192,203)」registered-property-cssom
                    // test8 既有绿）；失败＝invalid at computed-value time 走
                    // IACVT inherit 臂（inherits:true 取父表计算态值——
                    // registered-property-cssom test4「hello」判例应得继承父值
                    // rgb(0,0,255)；inherits:false 删键→读面 initial 兜底既有
                    // 「banana→0px」判例）。
                    Some("<color>") => {
                        if zero_css_parser::values::parse_color(v.trim()).is_none() {
                            match iacvt_inherited_value(parent_style, k, reg.inherits) {
                                Some(pv) => *v = pv.clone(),
                                None => drop_keys.push(k.clone()),
                            }
                        }
                    }
                    // k263：数值 syntax calc 形 font 相对单位 typed 站（
                    // css-properties-values-api-1 §2.4 computed value——数值
                    // 分量计算值期解算；基判同 <length> 环臂）。非 calc 形/
                    // 纯数值 calc 形维持读面 canonicalize（幂等，typed 直通
                    // 预核）。None 保 raw 不删键（外形不符时 raw 直通同既有
                    // 读面行为）。
                    Some(syntax @ ("<number>" | "<integer>" | "<angle>" | "<percentage>"))
                        if lower.contains("calc(") && contains_font_relative_unit(&lower) =>
                    {
                        let referenced = font_slot_references_var(cascaded, k);
                        let basis = if referenced { parent_font_px } else { font_px };
                        if let Some(typed) = typed_registered_numeric_value(v, syntax, basis) {
                            *v = typed;
                        }
                    }
                    _ => {}
                }
            }
            for k in drop_keys {
                table.remove(&k);
                // k286：分型失败＝invalid at computed-value time——标记旁表
                // （engine gCS 直读落既有 computed_value initial 兜底＝
                // registered-property-cssom「banana→0px」判例；替换视图剔除
                // →消费端 var() 替换失败传播 IACVT＝var-reference-registered-
                // properties「空串」判例；继承侧后代 gather initial 兜底不受扰。
                // 表键缺席无法与未声明/合法空值区分，不能靠删键自表达）。
                typed_invalid_custom_props.push(k);
            }
        }

        // 4.47. k288：注册属性 var() 消费端 IACVT 裁定站（css-variables-1 §3.4
        // Cycles × css-properties-values-api-1 §3 compute the value）。成员侧
        // 已覆盖（k269 gather 2.4 环成员除名＋gather 步骤 3 typed 注册 initial
        // 兜底——cycles 页 test1 判例），本站补消费端：注册属性声明值 var()
        // 代入失败（guaranteed-invalid＝invalid at computed-value time）→
        // typed 回填 inherit/initial（k292：inherits:true 取父表计算态值——
        // css-properties-values-api-1 §2.4「invalid at computed-value time」×
        // inherits，invalid-at-computed-value-time 页「--p3 → 42px」判例；
        // inherits:false/无父值回落 initial——cycles 页 test2
        // 「--registered-2-e → 5px」判例）、universal 除名＋IACVT 标记旁表
        // （gCS 直读 guaranteed-invalid ''——test4-c/test5「universal syntax
        // becomes guaranteed-invalid」判例，initial 不救 universal IACVT）。
        // k292：代入成功键补分型产物门（替换成功但产物不合 syntax 同＝
        // invalid at computed-value time——同页「--p5/--p7 → 42px」判例，
        // inherits:true 取父值/inherits:false 回落 initial）。
        // k293：代入成功且产物合法的计算值落表（css-properties-values-api-1
        // §2.3/§3 × css-variables-1 §2.3「computed value: specified value
        // with variables substituted」——替换在声明元素 computed-value 期
        // 一次完成，继承面传计算值。raw 直通只与逐读替换在同元素读面等价，
        // 跨元素继承携带 raw 残形会让后代用后代表重代——registered-
        // properties-inheritance test1「--inherited-length-2 应得父计算值
        // 22px，got 40px」判例（后代自有 --non-inherited-length-1: 40px
        // 污染代入语境）。落表域收窄＝**纯绝对产物**（contains_font_relative_
        // unit 守卫）：<length> 落 typed px／其余落替换产物原文（与逐读替换
        // 同串＝gCS 零漂）；font 相对产物保 raw——§2.7.1 环检测依赖表内
        // var(/font 相对单位证据（unit-cycles「via-var」族 P2F 首轮电池
        // 归因）＋读面逐读 canonicalize 域不变）。拓扑序（Kahn，被引用者
        // 先裁）：a: var(--b)
        // 且 b 同败时 a 按 b 终值裁定，HashMap 序漂移下 stamp 链结果稳定。
        // 标记旁表＝k286 typed_invalid_custom_props（engine gCS universal
        // 拦截消费；非继承每元素重算）。
        // FIXME(k288+): 跨代引用环（环成员侧仅父表）子代 gather k269 可见、
        // 本站父表已除名不可见；fallback 引用环注册属性合取形未列（k287+
        // FIXME 同族）。
        // <https://drafts.csswg.org/css-variables-1/#cycles>
        let has_var_values =
            !self.registered_properties.is_empty() && self.custom_properties.values().any(|v| v.contains("var("));
        if has_var_values {
            let nodes: Vec<String> = self
                .custom_properties
                .iter()
                .filter(|(k, v)| v.contains("var(") && self.registered_properties.contains_key(*k))
                .map(|(k, _)| k.clone())
                .collect();
            if !nodes.is_empty() {
                // Kahn 边 n → r（n 的 var() 名参引用 r ∈ nodes）＝r 先裁。紧凑
                // `var(--name` 扫描（k287 var_reference_names 单源；边集超集
                // 仅过约束，fallback 内嵌引用不成环——环形已由 k269 除名）。
                let node_set: std::collections::HashSet<&str> = nodes.iter().map(String::as_str).collect();
                let mut indeg: HashMap<&str, usize> = HashMap::new();
                let mut dependents: HashMap<&str, Vec<&str>> = HashMap::new();
                for n in &nodes {
                    indeg.entry(n.as_str()).or_insert(0);
                    let raw = &self.custom_properties[n.as_str()];
                    for r in var_reference_names(raw) {
                        if let Some(&rc) = node_set.get(r.as_str()) {
                            *indeg.entry(n.as_str()).or_insert(0) += 1;
                            dependents.entry(rc).or_default().push(n.as_str());
                        }
                    }
                }
                let mut queue: Vec<&str> = indeg.iter().filter(|(_, d)| **d == 0).map(|(k, _)| *k).collect();
                let table = std::sync::Arc::make_mut(&mut self.custom_properties);
                let mut iacvt_universal: Vec<String> = Vec::new();
                // k292：IACVT 回填共享臂（css-properties-values-api-1 §2.4 ×
                // css-variables-2 §invalid-at-computed-value-time）——inherits:
                // true 取父表计算态值（gather 步骤 3 initial 兜底保证注册键
                // 恒在，IACVT 链按父 compute 期归纳同基）；inherits:false/父
                // 缺名 → initial 回填（typed 缺 initial 注册门外残形按
                // universal 口径除名）。
                let iacvt_fill = |n: &str,
                                  reg: Option<&RegisteredProperty>,
                                  table: &mut HashMap<String, String>,
                                  iacvt_universal: &mut Vec<String>| {
                    let inherits = reg.is_some_and(|r| r.inherits);
                    match iacvt_inherited_value(parent_style, n, inherits) {
                        Some(pv) => {
                            table.insert(n.to_string(), pv.clone());
                        }
                        None => match reg.and_then(|r| r.initial_value.clone()) {
                            Some(iv) => {
                                table.insert(n.to_string(), iv);
                            }
                            None => {
                                table.remove(n);
                                iacvt_universal.push(n.to_string());
                            }
                        },
                    }
                };
                while let Some(n) = queue.pop() {
                    // 已被前序 stamp 成 plain（initial 回填无 var(）→ 裁定幂等跳过。
                    let Some(raw) = table.get(n).filter(|v| v.contains("var(")).cloned() else {
                        continue;
                    };
                    let reg = self.registered_properties.get(n);
                    let resolved = computed::resolve_var_checked(&raw, table);
                    let fail = resolved.is_none();
                    if fail {
                        match reg.and_then(|r| r.syntax.as_deref()) {
                            // universal（syntax 描述符剥取失败 None 维持 raw
                            // 直通零漂移——engine 侧未注册同形）。typed 缺
                            // initial（注册门本应拒的规则形）按 universal
                            // 口径除名。
                            Some("*") => {
                                table.remove(n);
                                iacvt_universal.push(n.to_string());
                            }
                            Some(_) => iacvt_fill(n, reg, table, &mut iacvt_universal),
                            None => {}
                        }
                    } else if let (Some(prod), Some(reg)) = (resolved.as_deref(), reg) {
                        // k292：分型产物门（替换成功但产物不合 syntax ＝
                        // invalid at computed-value time，css-properties-values-api-1
                        // §3 compute the value 步骤 2——「--p5: var(--incompatible)」
                        // inherits:true 应得继承父值 42px/inherits:false 回落
                        // initial 0px 判例）。残 var( 链（resolve 不递归尽形的
                        // 防御位）不裁不落表。
                        // k293：**单位洁净产物**计算值落表（css-properties-values-api-1
                        // §2.3/§3 × css-variables-1 §2.3「computed value:
                        // specified value with variables substituted」——替换在
                        // 声明元素 computed-value 期一次完成，继承面传计算值，
                        // 后代不再用后代表重代——registered-properties-inheritance
                        // test1「--inherited-length-2 应得父计算值 22px，got
                        // 40px」判例）。<length> 落 typed px；其余 syntax 落替
                        // 换产物原文（与逐读替换同串＝gCS 零漂）。
                        // font/root/line 相对产物（em/ex/cap/ch/ic/rem/lh/rlh
                        // 词边界扫描）保 raw：§2.7.1 环检测依赖表内 var(/相对
                        // 单位词形证据（unit-cycles「via-var」族——font-size 槽
                        // var() 引用即环成员裁 initial，落表抹证＝环失明 P2F；
                        // k287 消费端父基语义域零扰），且读面逐读解析后
                        // canonicalize（absolute before inheritance）域不变。
                        // 分型有效性门与落表门解耦：typed_len 恒全产物求值
                        //（font 相对单位合法值——「Inherited lengths with em
                        // units may be used」判例域），洁净门只管落表。
                        // FIXME(k293+): font 相对产物的继承面 absolute-before-
                        // inheritance（test7 var 形）仍走逐读通道——需环证据
                        // 旁表化后收口。
                        let prod_live = !prod.contains("var(");
                        let prod_unit_clean = !contains_word_boundary_units(
                            &prod.to_lowercase(),
                            &["em", "ex", "cap", "ch", "ic", "rem", "lh", "rlh"],
                        );
                        let typed_len = if prod_live && reg.syntax.as_deref() == Some("<length>") {
                            let font_px =
                                own_font_size_px(cascaded, parent_style, self.viewport_width, self.viewport_height);
                            let lh_px = own_line_height_px(cascaded, parent_style, font_px);
                            typed_registered_length_px(prod, font_px, lh_px, self.viewport_width, self.viewport_height)
                        } else {
                            None
                        };
                        let prod_invalid = match reg.syntax.as_deref() {
                            Some("<length>") if prod_live => typed_len.is_none(),
                            Some("<color>") if prod_live => zero_css_parser::values::parse_color(prod.trim()).is_none(),
                            _ => false,
                        };
                        if prod_invalid {
                            iacvt_fill(n, Some(reg), table, &mut iacvt_universal);
                        } else if prod_live && prod_unit_clean {
                            match reg.syntax.as_deref() {
                                Some("<length>") => {
                                    if let Some(px) = typed_len {
                                        table.insert(n.to_string(), px);
                                    }
                                }
                                _ => {
                                    table.insert(n.to_string(), prod.to_string());
                                }
                            }
                        }
                    }
                    for dep in dependents.get(n).into_iter().flatten() {
                        if let Some(d) = indeg.get_mut(*dep) {
                            *d -= 1;
                            if *d == 0 {
                                queue.push(dep);
                            }
                        }
                    }
                }
                typed_invalid_custom_props.extend(iacvt_universal);
            }
        }

        // 4.5. 在级联值中解析 var() 引用
        let mut resolved_cascaded =
            resolve_var_in_cascaded(cascaded, &self.custom_properties, &self.registered_properties);

        // 4.53. k270：var() 替换产物 revert 族级联重解释（css-variables-1 §3
        // substitute-a-var＋css-cascade-4 §revert / cascade-5 §revert-layer /
        // cascade-7 §revert-rule）。字面关键字已在级联 slow path（R2388/R5189）
        // 消解；替换产物（`margin: var(--unknown, revert)` → `revert`）到达本站
        // 已晚于级联选择——按消费声明（pass-1 胜者）的级联位置做截止重选：
        // revert＝origin 截止、revert-layer＝cascade context 截止、revert-rule＝
        // 排除该声明自身取紧邻次优。旁表见 [`CascadeOutcome::kw_subst_decls`]。
        // 探测形态三臂：--* 键 4.5 不代入（原样透传）、pending 哨兵（简写 var()
        // 值）4.5 同样不代入——两臂就地补 `resolve_var_checked`；常规键取 4.5
        // 产物。重选命中 → `resolved_cascaded` 覆写终值（哨兵形落明值后 4.6
        // pending 展开自然跳过该长手）；`--*` 键同步 post-fix 自订表（gather
        // 步骤 4 已按未重解释视图处置——step 2.5 关键字臂）；orders 旁表重绑
        // （下游 dashed 作用域链与 inheritance 消费须见重选后 order）。重选耗尽
        // （None）零动作：常规属性交 inheritance lone 关键字 ≈unset、`--*` 键
        // 交 step 2.5 既有处置。
        // <https://drafts.csswg.org/css-variables-1/#substitute-a-var>
        let mut kw_orders_owned: Option<HashMap<String, CascadeOrder>> = None;
        let mut kw_custom_fixups: Vec<(String, String)> = Vec::new();
        if !outcome.kw_subst_decls.is_empty() {
            let mut kw_dummy = ComputedStyle::default();
            let kw_quirks = quirks_mode == QuirksMode::Quirks;
            for (kw_prop, kw_decls) in &outcome.kw_subst_decls {
                let kw_substituted = match cascaded.get(kw_prop).map(String::as_str) {
                    Some(raw) if raw.starts_with(shorthand::ZWSP_SENTINEL_PREFIX) => computed::resolve_var_checked(
                        raw.strip_prefix(shorthand::ZWSP_SENTINEL_PREFIX)
                            .and_then(|s| s.split('\x01').nth(1))
                            .unwrap_or(""),
                        &self.custom_properties,
                    ),
                    Some(raw) if kw_prop.starts_with("--") => {
                        computed::resolve_var_checked(raw, &self.custom_properties)
                    }
                    Some(_) => resolved_cascaded.get(kw_prop).cloned(),
                    None => None,
                };
                let Some(kw_substituted) = kw_substituted else {
                    continue;
                };
                let kw_name = kw_substituted.trim();
                let kw_name = if kw_name.eq_ignore_ascii_case("revert") {
                    "revert"
                } else if kw_name.eq_ignore_ascii_case("revert-layer") {
                    "revert-layer"
                } else if kw_name.eq_ignore_ascii_case("revert-rule") {
                    "revert-rule"
                } else {
                    continue;
                };
                let Some(kw_winner_order) = cascade_orders.get(kw_prop) else {
                    continue;
                };
                if let Some((kw_value, kw_order)) = cascade::kw_subst_cutoff_select(
                    kw_prop,
                    kw_decls,
                    kw_winner_order,
                    kw_name,
                    kw_quirks,
                    &mut kw_dummy,
                ) {
                    // k272：重选目标为声明值原文，可能仍含 var()（revert-rule-to-var：
                    // 回退目标＝前一规则的 `var(--green)`）——常规属性 4.5 已过站，
                    // 就地补解（解不开保原文＝apply IACVT 同既有 lone 关键字口径）；
                    // `--*` 键保原文落表（表持声明文本，消费期 resolve_var 解引用）。
                    let kw_value = if kw_prop.starts_with("--") {
                        kw_value
                    } else {
                        computed::resolve_var(&kw_value, &self.custom_properties)
                    };
                    resolved_cascaded.insert(kw_prop.clone(), kw_value.clone());
                    kw_orders_owned
                        .get_or_insert_with(|| (*cascade_orders).clone())
                        .insert(kw_prop.clone(), kw_order);
                    if kw_prop.starts_with("--") {
                        kw_custom_fixups.push((kw_prop.clone(), kw_value));
                    }
                }
            }
        }
        for (kw_prop, kw_value) in kw_custom_fixups {
            let table = std::sync::Arc::make_mut(&mut self.custom_properties);
            table.insert(kw_prop, kw_value);
        }
        let kw_orders_merged;
        if let Some(owned) = kw_orders_owned {
            kw_orders_merged = owned;
            cascade_orders = &kw_orders_merged;
        }

        // 4.52. k258：line-height 依赖环消费站（css-properties-values-api-1
        // §2.7.1 Dependency Cycles via Relative Units——注册 `<length>` 自订
        // 属性值含 lh/rlh 单位 → 与「当前元素 line-height」连边；line-height
        // 声明经 var() 引用该属性即闭环 → 整声明 invalid at computed-value
        // time（css-variables-1 §3：fallback 不触发，属性回 initial＝
        // normal）。判据取代入后文本级残差：原声明文本无 lh/rlh 单位而 4.5
        // 代入产物含 → 环引入（作者直写 fallback 形 `var(--undef, 2lh)` 的
        // lh 在原文内＝非环引入，保留解析；直写 `line-height: 2lh` 无 var
        // 不进本站——根例外解析语义＝k257 面）。JS registerProperty 通道
        // 注册表在 engine 侧（style-system 表只见 @property 规则），raw 链
        // 透传覆盖两通道同观测（unit-cycles「detected via var references」
        // 链式形同判）；@property 通道 lh/rlh 由 typed 站 ③b 保 raw 直通。
        // 拦截先于 4.6 简写展开——font 简写行高分量形不进本站（FIXME:
        // k258+ 简写分量展开后重扫）。本刀窄域 line-height；font-size em 族
        // 环（unit-cycles 同页预存 F）挂账未动。
        // <https://drafts.css-houdini.org/css-properties-values-api-1/#dependency-cycles-via-relative-units>
        {
            let orig_has_lh = cascaded
                .get("line-height")
                .is_none_or(|raw| computed::contains_lh_rlh_unit(raw));
            if !orig_has_lh {
                let mut lh_cycle_drops: Vec<String> = Vec::new();
                for (prop, val) in resolved_cascaded.iter_mut() {
                    if prop == "line-height"
                        && cascaded
                            .get("line-height")
                            .is_some_and(|raw| computed::contains_var_function(raw))
                        && computed::contains_lh_rlh_unit(val)
                    {
                        lh_cycle_drops.push(prop.clone());
                    }
                }
                for k in lh_cycle_drops {
                    resolved_cascaded.remove(&k);
                }
            }
        }

        // 4.45. k246（css-values-5 §inherit-notation）：常规属性值 inherit(
        // --name[, fallback]) 重裁站（序 var 后——4.5 代入产物若含 inherit(
        // 同在本站收口；if() 条件文本随本站预剥后进 4.76 if 求值）。查值站
        // ＝父元素计算态 custom 表（parent_custom pre-merge——本元素自身同名
        // 声明不参与，`inherit() on value set on parent` z-index=父 2 而非自
        // 身 13 的语义位）。查无其名且无 fallback → IACVT 丢整条声明（attr()
        // 4.75 站同构）。-- 声明值已在 gather 站解析，此处跳过。
        // <https://drafts.csswg.org/css-values-5/#inherit-notation>
        if resolved_cascaded
            .iter()
            .any(|(p, v)| !p.starts_with("--") && contains_inherit_call(v))
        {
            let mut iacvt_props: Vec<String> = Vec::new();
            for (prop, val) in resolved_cascaded.iter_mut() {
                if prop.starts_with("--") || !contains_inherit_call(val) {
                    continue;
                }
                match substitute_inherit_calls(val, parent_custom) {
                    Ok(sub) => {
                        // k247：替换产物含 if() 调用（inherit() within if()
                        // 条件/支路形，css-values-5 §5.4 条件实参同替换函数
                        // 域）且 inherit() 已全量消解 → 尾插 k154 zwif 尾注
                        // ＝4.76 S5 门窄放行凭据（mixin @result 展开产物同形
                        // 同消费端剥注）。残 unresolved inherit(（空参
                        // `inherit()` 求值未实现 FIXME）不插——裸 if() 文本
                        // 下游 IACVT＝k247 前行为零变。
                        // <https://drafts.csswg.org/css-values-5/#if-notation>
                        if if_function::has_if_call(&sub) && !contains_inherit_call(&sub) {
                            *val = format!("{sub} /* zwif */");
                        } else {
                            *val = sub;
                        }
                    }
                    Err(()) => iacvt_props.push(prop.clone()),
                }
            }
            for k in iacvt_props {
                resolved_cascaded.remove(&k);
            }
        }

        // 4.6. R2873：var() pending-substitution 第二阶段——把含 var() 的简写（4.5 步已代入）
        // 重新展开为长属性。须在 var() 解析之后、计算继承样式之前。
        let mut resolved_cascaded = shorthand::expand_pending_shorthands(resolved_cascaded);

        // 4.75. CSS Values 5 §attr-notations：attr() 重裁站（替换函数序
        // var→attr）。预级联站对实参含 var()/env() 的 deferred 调用原文保留
        //（substitute_attr_values_deferring），4.5 代入后本站重扫：attr 调用
        // 已具体化，任一文法 invalid / IACVT → 丢整条声明；替换产物 url 污染
        // + 取 URL 属性 → 同预级联站 attr-security 口径拒。延迟调用按
        // attr_deferred_parts 档案结构冻结（substitution 不得新增实参分隔）。
        // 每元素独立（attribute 值依赖），置 outcome 缓存之后。
        // <https://drafts.csswg.org/css-values-5/#attr-notations>
        if resolved_cascaded
            .values()
            .any(|v| zero_css_parser::values::has_attr_word(v))
        {
            let attr_reader = |name: &str| doc.get_attribute(element, name);
            let mut iacvt_props: Vec<String> = Vec::new();
            for (prop, val) in resolved_cascaded.iter_mut() {
                if prop.starts_with("--") || !zero_css_parser::values::has_attr_word(val) {
                    continue;
                }
                let checked = match attr_deferred_parts.get(prop) {
                    Some(expected) => {
                        zero_css_parser::values::substitute_attr_values_readjudicate(val, &attr_reader, expected)
                    }
                    None => zero_css_parser::values::substitute_attr_values_checked(val, &attr_reader),
                };
                match checked {
                    Some((std::borrow::Cow::Owned(sub), tainted)) => {
                        // k260.2 续解形豁免门（与预级联站同臂）：var()/env() 引
                        // 用、可再解 attr() 嵌套、裸 css-wide 关键字产物、
                        // dashed-function/random 后续站形——oracle 文法域不覆盖
                        // 续解形，误裁会丢合法替换（width var(attr(…)) 名位、
                        // mixin-parameters var() 参钉面）。
                        let sub_has_attr = zero_css_parser::values::has_attr_call(&sub);
                        let nested_attr_resolvable = sub_has_attr
                            && zero_css_parser::values::substitute_attr_values(&sub, &attr_reader).is_some();
                        if tainted && zero_css_parser::values::attr_target_fetches_url(prop) {
                            iacvt_props.push(prop.clone());
                        } else if has_dashed_function_call(&sub)
                            || decl_value_has_random(&sub)
                            // font-size 例外同预级联站（注册属性 font 相对单位
                            // 环检测缺口——§2.7；保持 oracle 裁决路径）。
                            || (has_substitution_fn_call(&sub) && prop != "font-size")
                            || nested_attr_resolvable
                            || is_css_wide_keyword_value(&sub)
                        {
                            // 替换函数/求值函数后续站承担（4.755 dashed-function
                            // /4.7 random）；var()/attr() 续解与关键字产物按
                            // 级联/变量语义处置——先放行。
                            *val = sub;
                        } else if crate::property::apply::apply_property_value(
                            &mut crate::property::ComputedStyle::default(),
                            prop,
                            &sub,
                        ) {
                            *val = sub;
                        } else if sub_has_attr {
                            // 替换产物仍含不可再解 attr( 残迹（`attr(` 破形）
                            // → fallback 强制臂重试（css-values-5 §attr：产物
                            // 无效 fallback 胜——语料 animation-name
                            // `type(*), anim` 产物 `attr(` → `anim`）。强制
                            // 产物再过 oracle（fallback 亦可无效），仍无效
                            // → IACVT。
                            // <https://drafts.csswg.org/css-values-5/#attr-notations>
                            match zero_css_parser::values::substitute_attr_values_fallback_forced(val, &attr_reader) {
                                Some(std::borrow::Cow::Owned(sub2))
                                    if crate::property::apply::apply_property_value(
                                        &mut crate::property::ComputedStyle::default(),
                                        prop,
                                        &sub2,
                                    ) =>
                                {
                                    *val = sub2;
                                }
                                _ => iacvt_props.push(prop.clone()),
                            }
                        } else {
                            // 具体终形产物对属性文法无效 → IACVT（css-values-5
                            // §attr：fallback 只覆盖 attr 级失败，属性文法级
                            // 无效不得 fallback 重试——width
                            // `attr(data-foo type(<number>), 30px)` 产物 10
                            // → unset 钉面）。
                            // <https://drafts.csswg.org/css-values-5/#attr-notations>
                            iacvt_props.push(prop.clone());
                        }
                    }
                    // 无真调用（词假阳/全延迟残留——4.5 未代入的 env() 等）
                    // → 原值保留。
                    Some((std::borrow::Cow::Borrowed(_), _)) => {}
                    // IACVT / 文法 invalid / 结构冻结违反 → 丢整条声明。
                    None => {
                        iacvt_props.push(prop.clone());
                    }
                }
            }
            for k in iacvt_props {
                resolved_cascaded.remove(&k);
            }
        }

        // k287：§2.7.1 Dependency Cycles via Relative Units 传递环站（取代
        // k285 直引环臂——直引形含于链走查）。判据在 var 代入（4.5）＋attr
        // 重裁（4.75）之后：槽代入终形真实落在环单位上（懒正确入口——attr
        // fallback 未消费形终形无单位不进站，attr 36 判例）→ 从槽 raw 级联
        // var() 引用名 BFS 展开 raw 表链：注册 <length> plain 形（calc 形
        // k263 已父基裁定离场）且链单位内容命中槽环判据＝环成员 → 表值裁
        // initial；可达成员的非成员键（传递桥——「detected via var
        // references」簇与 var-reference-unit-cycles 桥键）→ 除名
        //（guaranteed-invalid，消费端 var() 替换失败传播）；链外消费者声明
        // 原样保留（gCS 读面据裁后表替换/落 fallback）。槽后果：font-size
        // 裁除（IACVT 继承回退）；line-height 槽 k258（4.52）已裁。环判据
        // 按槽分域：font-size 槽 em/ex/ch＋lh/rlh（lh→line-height→font-size
        // 依赖链）＋根元素 rem（根基自引）；line-height 槽 lh/rlh（em/ex 与
        // line-height 无依赖边非环）。
        // FIXME(k287+): attr 主值产环单位＋fallback 引用环单位注册属性的
        // 合取形按 raw 种子误连边（k285 同域挂账，语料无此形）。
        // <https://drafts.css-houdini.org/css-properties-values-api-1/#dependency-cycles-via-relative-units>
        {
            let at_root = parent_style.is_none();
            let fs_slot_cycle_unit = resolved_cascaded.get("font-size").is_some_and(|fs| {
                let lo = fs.to_ascii_lowercase();
                contains_font_relative_unit(&lo)
                    || computed::contains_lh_rlh_unit(&lo)
                    || (at_root && contains_rem_unit(&lo))
            });
            // line-height 槽 k258 裁除后键缺席——raw var 形时按表重算代入
            // 产物判门（4.5 同式 resolve_env_and_var）。
            let lh_slot_substituted = resolved_cascaded.get("line-height").cloned().unwrap_or_else(|| {
                cascaded
                    .get("line-height")
                    .map(|raw| computed::resolve_env_and_var(raw, &self.custom_properties))
                    .unwrap_or_default()
            });
            let lh_slot_cycle_unit = computed::contains_lh_rlh_unit(&lh_slot_substituted.to_ascii_lowercase());
            let mut members: Vec<String> = Vec::new();
            let mut bridges: Vec<String> = Vec::new();
            let mut fs_cycle_hit = false;
            if fs_slot_cycle_unit {
                let seeds = cascaded
                    .get("font-size")
                    .map(|raw| var_reference_names(raw))
                    .unwrap_or_default();
                let (m, b) = walk_relative_unit_cycle(
                    &self.custom_properties,
                    &self.registered_properties,
                    &seeds,
                    |lo: &str| {
                        contains_font_relative_unit(lo)
                            || computed::contains_lh_rlh_unit(lo)
                            || (at_root && contains_rem_unit(lo))
                    },
                );
                fs_cycle_hit = !m.is_empty();
                members.extend(m);
                bridges.extend(b);
            }
            if lh_slot_cycle_unit {
                let seeds = cascaded
                    .get("line-height")
                    .map(|raw| var_reference_names(raw))
                    .unwrap_or_default();
                let (m, b) = walk_relative_unit_cycle(
                    &self.custom_properties,
                    &self.registered_properties,
                    &seeds,
                    computed::contains_lh_rlh_unit,
                );
                members.extend(m);
                bridges.extend(b);
            }
            if !members.is_empty() || !bridges.is_empty() {
                // 成员优先于桥（同键双域命中——em＋lh 混写形以成员 initial
                // 裁定胜出）。
                bridges.retain(|b| !members.iter().any(|m| m == b));
                let table = std::sync::Arc::make_mut(&mut self.custom_properties);
                for m in members {
                    match self.registered_properties.get(&m).and_then(|r| r.initial_value.clone()) {
                        Some(iv) => {
                            table.insert(m, iv);
                        }
                        None => {
                            table.remove(&m);
                        }
                    }
                }
                for b in bridges {
                    table.remove(&b);
                }
                if fs_cycle_hit {
                    resolved_cascaded.remove("font-size");
                }
            }
        }

        // 4.755. css-mixins-1 §3：`<dashed-function>` 替换站（k109）。站序＝
        // var 代入（4.5）后、attr 重裁（4.75）后、random 求值（4.7）前：
        // 实参按调用属性语境替换（§3 arbitrary substitution 先行），untyped
        // 函数 body 原文替换（random as-is 交 4.7 按消费属性键求值），typed
        // 函数会话内求值（键 fname-internal ua-ident 捕获，css-values-5
        // §9.4.1）。guaranteed-invalid（未注册名/求值失败）调用形保留原文
        // 交下游拒。
        // <https://drafts.csswg.org/css-mixins-1/#function-notation>
        if resolved_cascaded.values().any(|v| has_dashed_function_call(v)) {
            use slotmap::Key as _;
            // γ1 font-size 槽 % 基准（4.7 同式——实参 % 叶调用属性语境求值）。
            let fn_parent_font_px = parent_style.map(|ps| match &ps.font_size {
                zero_css_parser::values::LengthValue::Px(v) => *v,
                _ => computed::ROOT_FONT_SIZE,
            });
            // K2 落表暂存（4.7 同构）：custom 消费面是步骤 4 gather 表
            //（gCS 直读＋var 源），resolved_cascaded 的 --* 键是死端——站内
            // 替换产物必须落 self.custom_properties，否则 untyped 产物虽经
            // 4.7 K2 补写，typed/字面产物（无 random 词、4.7 skip）无人落表
            // → gCS 读 raw 函数形 → 注册语法拒空值。
            // k112：站语境加挂 attr 读取器＋random 语境（会话内 if() 站
            // 4.76 同构）＋调用环栈（互调环 → 消费声明 IACVT）。
            let fn_attr_reader = |name: &str| doc.get_attribute(element, name);
            let fn_random_ctx = zero_css_parser::values::RandomEvalContext {
                element_seed: Some(element.data().as_ffi()),
                pct_typed: false,
                font_base_px: fn_parent_font_px,
            };
            // k122：style() 冒号等值类型感知比较——顶层调用帧型别表
            //（@property 注册语法；@function 参数型别由帧链穿线——k123a
            // 修正：全局 params 联合对同名跨函数参数迭代序不定＝非确定
            // 型别，改 per-frame 归属后此处只留元素级注册表）。
            let mut fn_types: HashMap<String, String> = HashMap::new();
            for (name, rp) in &self.registered_properties {
                if let Some(t) = &rp.syntax {
                    fn_types.insert(name.clone(), t.clone());
                }
            }
            let mut fn_call_stack: Vec<usize> = Vec::new();
            // k124：条件组判定语境（css-mixins-1 §conditional-rules——@media
            // 视口语境＋@container 容器链快照；@supports 无状态）。容器链由
            // compute_styles_recursive 自根向下维护，此处为当前元素链快照。
            let fn_cond_ctx = custom_function::CondEvalCtx {
                media: self.media_ctx_for(),
                container: container_context_from_chain(&self.container_chain),
            };
            let mut fn_custom_writes: Vec<(String, String)> = Vec::new();
            // k121：整值 CSS 宽关键字产物落地 absent 集（初始/revert 臂——
            // 与 fn_cycle_props 同机制「表移除兑现回退」，归因分立）。
            let mut fn_kw_absent: Vec<String> = Vec::new();
            let mut fn_cycle_props: Vec<String> = Vec::new();
            for (prop, val) in resolved_cascaded.iter_mut() {
                if has_dashed_function_call(val) {
                    // k131 Face C：胜者声明定义域链查表——级联胜者旁表（R4449）
                    // 随身给出胜者 scope_root；旁表缺项（var 代入改名/别名臂）
                    // 回落本元素树作用域。装链与同名裁决语义见
                    // [`Self::merged_fn_chain`]。
                    let fn_chain = self.merged_fn_chain(
                        doc,
                        cascade_orders
                            .get(prop)
                            .map(|order| order.scope_root)
                            .unwrap_or(element_scope_root),
                    );
                    match substitute_dashed_functions(
                        val,
                        prop,
                        &fn_chain,
                        &self.custom_properties,
                        Some(element.data().as_ffi()),
                        fn_parent_font_px,
                        0,
                        &mut fn_call_stack,
                        &fn_attr_reader,
                        &fn_random_ctx,
                        &fn_types,
                        &fn_cond_ctx,
                    ) {
                        // Cycle（调用环，k112）与 Invalid（调用求值失败——缺
                        // result 描述符/必需实参缺席，k119）同消费声明 IACVT
                        // 处置（css-mixins-1 §3 invalid at substitution）。
                        DashOutcome::Cycle | DashOutcome::Invalid => {
                            fn_cycle_props.push(prop.clone());
                        }
                        DashOutcome::Value(sub, fn_tainted) => {
                            if &sub != val {
                                if prop.starts_with("--") {
                                    // k121：元素级 CSS 宽关键字落地臂
                                    //（css-variables-1 §2＋css-cascade-4 §5）。
                                    // 求值端对 result 产物关键字字面透传不解
                                    //（WPT 判据「left unresolved on result
                                    // descriptor」——k119 会话分类只覆盖
                                    // locals/缺省）；替换产物**整值**为关键字
                                    // 时按消费元素 custom property 语义落地：
                                    // initial＝guaranteed-invalid（表移除兑现
                                    // var 回退/gCS ''）；inherit/unset＝父计
                                    // 算值代入（custom property 继承传递）；
                                    // revert＝回退 author origin 声明后按继承
                                    // 性质取父计算值（探针一代定谳：revert 非
                                    // guaranteed-invalid——custom property
                                    // 无 author 声明时值＝inherited，缺席父
                                    // 值才 guaranteed-invalid；缺席父值→同
                                    // absent）；revert-layer/revert-rule 见
                                    // k159 臂（级联站预记回退目标旁表——
                                    // CustomRevertFallback，产物关键字消费）。
                                    // 部分值关键字不
                                    // 认（整值才是关键字）。注册属性
                                    // unset/revert=initial 值缺口：站内无注
                                    // 册表，FIXME 随注册表接线刀对齐。
                                    let kw = sub.trim().to_ascii_lowercase();
                                    match kw.as_str() {
                                        "initial" => {
                                            fn_kw_absent.push(prop.clone());
                                        }
                                        "inherit" | "unset" | "revert" => {
                                            match parent_style.and_then(|ps| ps.custom_properties.get(prop)) {
                                                Some(v) => fn_custom_writes.push((prop.clone(), v.trim().to_string())),
                                                None => fn_kw_absent.push(prop.clone()),
                                            }
                                        }
                                        // k159：revert-layer/revert-rule 产物回退臂
                                        //（css-mixins-1 result descriptor 域；
                                        // csswg-drafts#10443「revert-layer/revert-rule
                                        // keyword left unresolved」）。级联站预记
                                        // 旁表（compute_custom_kw_fallbacks 两轴，
                                        // 槽 0 = revert-rule 紧邻次条 / 槽 1 =
                                        // revert-layer 低上下文次优），此处按产物
                                        // 关键字消费对应轴。无目标 → 同 unset 语义
                                        //（fn_kw_absent 表移除 → var() 回落）。
                                        "revert-layer" | "revert-rule" => {
                                            let fb = custom_revert_fallbacks.get(prop);
                                            let target = if kw == "revert-rule" {
                                                fb.and_then(|f| f.0.as_deref())
                                            } else {
                                                fb.and_then(|f| f.1.as_deref())
                                            };
                                            match target {
                                                Some(v) => fn_custom_writes.push((prop.clone(), v.to_string())),
                                                None => fn_kw_absent.push(prop.clone()),
                                            }
                                        }
                                        // 非关键字：
                                        // 保原文透传——判别用小写，落表保 trim 原
                                        // 文（大小写敏感产物零漂移）。
                                        _ => {
                                            fn_custom_writes.push((prop.clone(), sub.trim().to_string()));
                                        }
                                    }
                                } else if fn_tainted && zero_css_parser::values::attr_target_fetches_url(prop) {
                                    // k126：css-values-5 §attr-security——
                                    // 函数求值端 attr() 替换产物携带 url
                                    //（taint 随 DashOutcome::Value 通道自
                                    // 三域替换点逐层合并上传）＋消费属性取
                                    // URL 域 → 声明 invalid（IACVT，继承
                                    // 回落）——与 4.75 attr 重裁站同口径。
                                    // custom property 消费域 taint 穿透
                                    //（var() 间接消费重裁）FIXME 随间接消
                                    // 费域刀。
                                    // https://drafts.csswg.org/css-values-5/#attr-security
                                    fn_cycle_props.push(prop.clone());
                                } else if zero_css_parser::values::has_attr_word(&sub) || has_dashed_function_call(&sub)
                                {
                                    // k125：函数产物残不可解调用形（attr() 词
                                    // ——函数体 attr() 求值缺位产物原文回落；
                                    // dashed 调用形——未注册名/guaranteed-
                                    // invalid 嵌套残，「保留原文」口径系
                                    // custom property 值域宽松承载）→ 标准属
                                    // 性值域不可解（4.75 站在本站之前已过，
                                    // 产物无重裁口；apply 拒＝槽默认非继承回
                                    // 落，与级联丢观测断裂）→ 消费声明 IACVT
                                    //（css-mixins-1 §3 invalid at substitution；
                                    // 继承属性继承回落＝级联丢同观测）。
                                    fn_cycle_props.push(prop.clone());
                                }
                                *val = sub;
                            }
                        }
                    }
                }
            }
            if !fn_custom_writes.is_empty() {
                let table = std::sync::Arc::make_mut(&mut self.custom_properties);
                for (name, value) in fn_custom_writes {
                    table.insert(name, value);
                }
            }
            // k121：关键字落地 absent 臂（guaranteed-invalid）——级联移除＋
            // gather 表项移除，机制与 fn_cycle_props 块同口径（表缺席才兑现
            // var(--x, fallback) 回退；gCS 缺席序列化 ''）。
            if !fn_kw_absent.is_empty() {
                let table = std::sync::Arc::make_mut(&mut self.custom_properties);
                for k in fn_kw_absent {
                    resolved_cascaded.remove(&k);
                    table.remove(&k);
                }
            }
            // 函数调用环（css-mixins-1 §3 invalid at substitution）→ 消费
            // 声明 IACVT：级联移除＋gather 表项移除——表缺席才兑现
            // var(--x, fallback) 回退（写 '' 会作为空值代入不触发回退——
            // 探针 b0 证据）；gCS 缺席同序列化 ''。与 4.76 R1 写 '' 分叉，
            // FIXME 随 guaranteed-invalid 表语义刀对齐。
            if !fn_cycle_props.is_empty() {
                let table = std::sync::Arc::make_mut(&mut self.custom_properties);
                for k in fn_cycle_props {
                    resolved_cascaded.remove(&k);
                    table.remove(&k);
                }
            }
        }

        // 4.76. css-values-5 §if-notation：if() 替换站（k111）。站序＝
        // dashed-function（4.755）后、random 求值（4.7）前：条件/支路内
        // random 按原始声明源序整文本预代入（§9.4 序号空间跨条件与支路，
        // 未取支路序号占位丢弃无观察面——若留给 4.7 后置站按支路化文本
        // 重扫描，序数错位）。S5 常规属性门：if() 只在自订属性声明代入，
        // 常规属性保持裸文本（下游 IACVT＝现行为，FIXME 随全值域刀放开；
        // attr-security 17P 空洞 skip 稳持赖此门）。条件求值（style() 等
        // 值/truthiness/关系符/not-and-or）＋支路选取代入（var/attr/嵌套
        // if 共站；attr 走 4.75 同 checked 口径）；S4 cycle 六规则：R1 达
        // 被求值声明环 → 整声明 IACVT → 表写 ''（DF-2 gCS '' 口径）＋级联
        // 移除；R2 局部环 → 条件 false 照常代入；R4 first-match-wins 未取
        // 支路不求值；无命中支路无 else → IACVT。K2 落表（4.755 同构——
        // resolved_cascaded 的 --* 键死端，产物必须落 gather 表）。
        // <https://drafts.csswg.org/css-values-5/#if-notation>
        // k154：常规属性窄放开——唯 mixin @result 展开产物带 zwif 尾注
        //（mixins.rs Result ctx 发射）的声明进站；直写声明门照拦（attr-
        // security-if 空洞 skip 稳持）。k273：第二凭据——值内出现 revert 族
        // 关键字（级联 [`crate::cascade`] if() 窄放行臂同判）的常规属性声明
        // 进站（if-function-revert-rule 语料直靶；产物交 4.77 站重选）。
        // FIXME(k154+)：全值域放开挂账。
        if resolved_cascaded.iter().any(|(p, v)| {
            if_function::has_if_call(v)
                && (p.starts_with("--") || v.contains("/* zwif */") || contains_revert_family_keyword(v))
        }) {
            use slotmap::Key as _;
            // γ1 font-size 槽 % 基准（4.7 同式）。
            let if_parent_font_px = parent_style.map(|ps| match &ps.font_size {
                zero_css_parser::values::LengthValue::Px(v) => *v,
                _ => computed::ROOT_FONT_SIZE,
            });
            let random_ctx = zero_css_parser::values::RandomEvalContext {
                element_seed: Some(element.data().as_ffi()),
                pct_typed: false,
                font_base_px: if_parent_font_px,
            };
            let attr_reader = |name: &str| doc.get_attribute(element, name);
            let if_ctx = if_function::IfEvalCtx {
                customs: &self.custom_properties,
                attr_reader: &attr_reader,
                random_ctx: &random_ctx,
                // k122：元素站不查型别（会话内站独占——行为零变）。
                type_lookup: None,
                font_base_px: if_parent_font_px,
                // k143：元素站不触发 style() 查询值 CSS-wide keyword 局部
                // 解释臂（字面比较行为零变）。
                param_inits: None,
                caller_frame: None,
            };
            // K2 落表暂存＋IACVT 集装（4.75/4.755 同构）：循环内借 customs
            // 只读，落表延到循环后 Arc::make_mut。
            let mut if_custom_writes: Vec<(String, String)> = Vec::new();
            let mut iacvt_props: Vec<String> = Vec::new();
            for (prop, val) in resolved_cascaded.iter_mut() {
                // S5 常规属性门（k154 窄放开形＋k273 第二凭据）：自订属性照常；
                // 常规属性 zwif 尾注形或 revert 族关键字形进站（mixin 展开产物
                // 源凭据／if-function-revert-rule 直靶——产物交 4.77 重选）。
                let is_custom = prop.starts_with("--");
                let marked = !is_custom && (val.contains("/* zwif */") || contains_revert_family_keyword(val));
                if (!is_custom && !marked) || !if_function::has_if_call(val) {
                    continue;
                }
                // marked 常规属性先进站剥尾注（三臂产物无残留；Unchanged
                // 保持剥后原文——下游 IACVT 行为同门拦态）。
                let raw: String = if marked {
                    val.replace("/* zwif */", "").trim().to_string()
                } else {
                    val.to_string()
                };
                // random 整文本预代入（§9.4 源序——条件与支路同一序号空间）；
                // 预代入后声明无直接 random 词，4.7 后置站不再触。
                let work: String = if decl_value_has_random(&raw) {
                    match zero_css_parser::values::substitute_random_values(&raw, prop, &random_ctx) {
                        Some(std::borrow::Cow::Owned(o)) => o,
                        _ => raw.clone(),
                    }
                } else {
                    raw.clone()
                };
                match if_function::substitute_if_calls(&work, prop, &if_ctx, 0) {
                    if_function::IfOutcome::Substituted(sub) => {
                        // K2 落表仅自订属性（gather 表键形 `--*`；常规属性
                        // 级联内联改即达下游 apply）。
                        if is_custom {
                            if_custom_writes.push((prop.clone(), sub.trim().to_string()));
                        }
                        *val = sub;
                    }
                    // R1 环/无命中支路无 else/支路代入 invalid → 整声明
                    // IACVT：级联移除＋表写 ''（声明在而非 absent——gCS ''
                    // 口径与 var-cycle 现行 DF-2 对齐；常规属性无表面，
                    // 级联移除即 initial，k154 同构）。
                    if_function::IfOutcome::Iacvt => {
                        iacvt_props.push(prop.clone());
                        if is_custom {
                            if_custom_writes.push((prop.clone(), String::new()));
                        }
                    }
                    // 无可代入调用（形不全解析失败保原文）→ 下游 IACVT＝
                    // 现行为（常规属性保持剥后原文）。
                    if_function::IfOutcome::Unchanged => {
                        if marked {
                            *val = raw.clone();
                        }
                    }
                }
            }
            for k in iacvt_props {
                resolved_cascaded.remove(&k);
            }
            if !if_custom_writes.is_empty() {
                let table = std::sync::Arc::make_mut(&mut self.custom_properties);
                for (name, value) in if_custom_writes {
                    table.insert(name, value);
                }
            }
        }

        // 4.77. k273：替换产物 revert 族关键字级联重解释站（css-values-5
        // §attr-notations＋§if-notation：替换产物 CSS-wide 关键字按消费声明
        // 级联语义——css-variables-1 §3 substitute-a-var 同域）。4.75/4.76
        // 替换产物为裸 revert/revert-layer/revert-rule 时已晚于 4.53 站（var
        // 产物同源问题 k270）——按消费声明（pass-1 胜者）级联位置截止重选
        //（[`cascade::kw_subst_cutoff_select`]）。常规属性窄域：`--*` 键关键
        // 字产物交 gather 步骤 2.5／k159 旁表既有处置（FIXME(k159+) 递归解释
        // 域）；4.53 已重选成功的键产物非关键字（幂等——无目标残留关键字重
        // 跑恒 None 零动作）；简写键 4.6 展开后缺席长手表（skip）。
        // <https://drafts.csswg.org/css-variables-1/#substitute-a-var>
        let kw_orders_merged77;
        if !outcome.kw_subst_decls.is_empty() {
            let mut kw_dummy = ComputedStyle::default();
            let kw_quirks = quirks_mode == QuirksMode::Quirks;
            let mut kw77_orders: Option<HashMap<String, CascadeOrder>> = None;
            for (kw_prop, kw_decls) in &outcome.kw_subst_decls {
                if kw_prop.starts_with("--") {
                    continue;
                }
                let Some(kw_substituted) = resolved_cascaded.get(kw_prop) else {
                    continue;
                };
                let kw_name = kw_substituted.trim();
                let kw_name = if kw_name.eq_ignore_ascii_case("revert") {
                    "revert"
                } else if kw_name.eq_ignore_ascii_case("revert-layer") {
                    "revert-layer"
                } else if kw_name.eq_ignore_ascii_case("revert-rule") {
                    "revert-rule"
                } else {
                    continue;
                };
                let Some(kw_winner_order) = cascade_orders.get(kw_prop) else {
                    continue;
                };
                if let Some((kw_value, kw_order)) = cascade::kw_subst_cutoff_select(
                    kw_prop,
                    kw_decls,
                    kw_winner_order,
                    kw_name,
                    kw_quirks,
                    &mut kw_dummy,
                ) {
                    // 重选目标为声明值原文，可能仍含 var()（k272 ④ 同口径）——
                    // 4.5 已过站，就地补解（解不开保原文＝apply IACVT 同既有
                    // lone 关键字口径）。
                    let kw_value = computed::resolve_var(&kw_value, &self.custom_properties);
                    resolved_cascaded.insert(kw_prop.clone(), kw_value);
                    kw77_orders
                        .get_or_insert_with(|| (*cascade_orders).clone())
                        .insert(kw_prop.clone(), kw_order);
                }
            }
            if let Some(owned) = kw77_orders {
                kw_orders_merged77 = owned;
                cascade_orders = &kw_orders_merged77;
            }
        }

        // 4.7. CSS Values 5 §9：random()/random-item() 播种求值替换（compute 期
        // 元素视图——element seed 入 cache name，§9.4 sharing；写面 canonical
        // key 已显式化，var 代入值的 omitted-key 展开由替换器内补，序数与写面
        // canonicalize 同 1 基合并序）。全数值可解析调用原位改写级联文本（下游
        // apply 消费数值形，typed 字段照常承载）；% 叶 fixed-echo 保留形存
        // [`ComputedStyle::random_computed`]（gCS 直读），级联文本保原文（apply
        // oracle 拒 raw 形 → typed 字段回落继承/初始——保留形仅为 gCS 观察面）。
        // custom property：注册者参与替换（css-properties-values-api——registered
        // custom 计算值像标准属性一样求值替换函数），未注册 §9.4 substitution
        // 语义不识别 random——raw 保持。kc5r91：注册 custom 的 var()/env() 间接
        // 形级联值裸文本无 random 词（var 源未注册 custom 存 raw），站台门同步
        // 加宽进站（循环内先代入再判 random）。
        // <https://drafts.css-houdini.org/css-properties-values-api/#registered-custom-properties>
        // <https://drafts.csswg.org/css-values-5/#random-evaluating>
        let mut random_computed: HashMap<String, String> = HashMap::new();
        if resolved_cascaded.values().any(|v| decl_value_has_random(v))
            || resolved_cascaded
                .iter()
                .any(|(p, v)| p.starts_with("--") && decl_value_has_var_ref(v))
        {
            use slotmap::Key as _;
            // γ1 font-size 槽 % 基准：父元素 computed font-size px
            //（% × parent → px，§9.3 分界＝计算值阶段可数值化）。无父视图
            // → None（% 叶维持 fixed-echo 保留形）。
            let parent_font_px = parent_style.map(|ps| match &ps.font_size {
                zero_css_parser::values::LengthValue::Px(v) => *v,
                _ => computed::ROOT_FONT_SIZE,
            });
            // k108 刀池 alias 刀定谳（css-values-5 §random-sharing）：seed 分量
            // 只取 element（NodeId as_ffi——slotmap 槽位身份，跨重算恒定）；
            // Document 地址型标识曾入 seed 但 Document 结构随 style 变异搬迁
            //（同元素同调用跨态异值）→ 移除文档分量，spec 种子组无此项。
            // <https://drafts.csswg.org/css-values-5/#random-sharing>
            let random_ctx = zero_css_parser::values::RandomEvalContext {
                element_seed: Some(element.data().as_ffi()),
                pct_typed: false,
                font_base_px: parent_font_px,
            };
            let registered = &self.registered_properties;
            let customs = &self.custom_properties;
            // K1（css-values-5 #funcdef-random-item）resolve 回调：整值失败
            // （不可解无 fallback）返 None，fallback 代入成功返具体文本。
            let resolve_var_text = |text: &str| -> Option<String> {
                let resolved = computed::resolve_env_and_var(text, customs);
                if resolved.to_ascii_lowercase().contains("var(") {
                    None
                } else {
                    Some(resolved)
                }
            };
            // K2 落表暂存：custom 消费面是步骤 4 gather 表（gCS 直读＋步骤 6
            // var 源），resolved_cascaded 的 --* 键是死端——循环内借 `customs`
            // 只读，落表延到循环后 Arc::make_mut。
            let mut custom_writes: Vec<(String, String)> = Vec::new();
            for (prop, val) in resolved_cascaded.iter_mut() {
                let is_custom = prop.starts_with("--");
                if is_custom && !registered.contains_key(prop) {
                    continue;
                }
                let mut work = val.to_string();
                if !decl_value_has_random(val) {
                    // kc5r91 加法臂（css-values-5 §9.4 custom 求值语义）：注册
                    // custom 的 var()/env() 间接形 raw 无 random 词——var 源未注
                    // 册 custom 不求值存 raw（vh 形），代入后在消费属性处求值、
                    // 键文取消费属性（el1/el2 同 --x 同键同值，--y 异键异值）。
                    // 先代入再看，解析文本含 random 才进下方共用支路。skip 分支
                    // 构造性无 'random' 词（decl_value_has_random 词级前缀扫，
                    // random-item 形恒命中上门）＝K1 域零触。标准属性 var 已由
                    // 4.5 以同 customs 视图代入，此处维持 skip。
                    // <https://drafts.csswg.org/css-values-5/#random-evaluating>
                    if !is_custom || !decl_value_has_var_ref(val) {
                        continue;
                    }
                    work = computed::resolve_env_and_var(&work, customs);
                    if !decl_value_has_random(&work) {
                        continue;
                    }
                }
                if is_custom {
                    // K2 补 var/env 代入：4.5 对 --* 键整键跳过（css-variables-1
                    // §2.3 注册 custom 计算值代 var），本站补算。
                    let lower = work.to_ascii_lowercase();
                    if lower.contains("var(") || lower.contains("env(") {
                        work = computed::resolve_env_and_var(&work, customs);
                    }
                }
                let lower = work.to_ascii_lowercase();
                if lower.contains("var(") && lower.trim().starts_with("random-item(") {
                    // K1 预写：key 节 substituted before being parsed；item 节
                    // 可解代入、不可解哨兵占位（槽位不变，选位数学不动）。选中项
                    // 不可解 → 产物含哨兵 → 不写回（级联保原文 → 下游拒函数形
                    // IACVT＝spec 钉形）；仅未选中项不可解 → 产物无哨兵正常写回。
                    // 非整值形 helper 返 None 零扰动——FIXME: 嵌入形语料缺席，
                    // g21 不展开。
                    if let Some(rewritten) =
                        zero_css_parser::values::rewrite_random_item_var_items(&work, &resolve_var_text)
                    {
                        work = rewritten;
                    }
                }
                // γ1 typed <percentage> custom 槽授权（css-values-5 §9.4.1
                // registered custom 计算值期自求值）：注册 syntax 恰为
                // `<percentage>` 的 custom 开 pct_typed 槽（% 叶基 100，保
                // % 形串化）。γ2 扩 `<transform-function>` 域——custom 无
                // 槽型概念，% 叶塌缩直解保 % 形不换算（`translate(random(
                // 30%, 10%))` → `translate(30%)`，同 §9.4.1 自求值语义）。
                // 其余语法域零触——universal/Number/Length 等维持既有面
                //（in-animations `--number` typed 15 键 P2F 红线池不越域；
                // transform-function 域语料全域仅 random-computed 页
                // --transform-function 一处注册）。
                // <https://drafts.csswg.org/css-values-5/#random-evaluating>
                let prop_ctx = if is_custom
                    && registered
                        .get(prop)
                        .and_then(|r| r.syntax.as_deref())
                        .is_some_and(|s| matches!(s, "<percentage>" | "<transform-function>"))
                {
                    zero_css_parser::values::RandomEvalContext {
                        pct_typed: true,
                        ..random_ctx
                    }
                } else {
                    random_ctx
                };
                if let Some(std::borrow::Cow::Owned(sub)) =
                    zero_css_parser::values::substitute_random_values(&work, prop, &prop_ctx)
                {
                    if sub.contains(zero_css_parser::values::RANDOM_ITEM_UNRESOLVED_ITEM) {
                        // 选中项不可解：级联保原文（下游 apply 拒函数形 → IACVT）。
                        continue;
                    }
                    if decl_value_has_random(&sub) {
                        // % 叶 fixed-echo 保留形——计算值表承载，级联保原文。
                        // γ3（css-values-5 §9.3＋Chrome 观察形）：background-image
                        // gradient 混合形组件重组——at 槽 echo 维持、色标槽塌缩
                        // 直解＋命名色解（serialize_gradient 侧窄域 helper，不
                        // 匹配形返 None 保全域保留形现状）。表仍含 at 槽 random
                        // 保留形 → 本表承载不变。
                        // <https://drafts.csswg.org/css-values-5/#random-evaluating>
                        let stored = if prop == "background-image" {
                            zero_css_parser::values::gradient_random_mixed_form(&sub)
                                .unwrap_or_else(|| sub.trim().to_string())
                        } else {
                            sub.trim().to_string()
                        };
                        random_computed.insert(prop.clone(), stored);
                    } else {
                        if is_custom {
                            custom_writes.push((prop.clone(), sub.trim().to_string()));
                        }
                        *val = sub;
                    }
                }
                // 无真调用（假阳）/fail-closed（var 实参等）→ 保原文。
            }
            // K2 落表（css-properties-values-api：注册 custom 计算值已代入）。
            // <https://drafts.css-houdini.org/css-properties-values-api/#registered-custom-properties>
            if !custom_writes.is_empty() {
                let table = std::sync::Arc::make_mut(&mut self.custom_properties);
                for (name, value) in custom_writes {
                    table.insert(name, value);
                }
            }
        }

        // 4.85. zw-random-pending 第二趟简写展开（wptfyi-css kc5r88 Arm B）：
        // 4.6 首趟时 random 哨兵 payload 仍含 random 函数 → expand_one pending
        // gate 复燃 → 幂等保哨兵；4.7 代入 payload 具体化后本趟 gate 不命中 →
        // 正常展开落长属性（rect/家族解析器拒函数 token，故必须待 random 代入
        // 后展开——时序在 4.7 之后、计算继承之前）。4.7 代入失败（fail-closed
        // 保原文/%-echo 保留形）哨兵永续 → apply 拒 → 初始值（IACVT 等价，
        // 与首趟展开失败丢弃 outcome 恒等）。kill-switch 同 `ZW_SHORTHAND_VAR`。
        // <https://drafts.csswg.org/css-values-5/#random-evaluating>
        let mut resolved_cascaded = shorthand::expand_pending_shorthands(resolved_cascaded);
        let prefers_dark = matches!(self.prefers_color_scheme, PrefersColorSchemeValue::Dark);

        // 4.9. k294：标准属性槽产物无效 IACVT 裁定站（css-variables-1 §3.4
        // invalid at computed-value time × css-properties-values-api-1 §4.1
        // 注册示例——var() 代入成功但产物不合属性文法＝消费声明 invalid at
        // computed-value time → 声明弃置＝unset 语义：继承属性回父值、非继承
        // 属性回 initial（与既有 apply 失败钉 initial 同观测零漂）。
        // property-cascade「未注册 --my-color: url(not-a-color) → color 应
        // 继承 rgb(1,1,1)，got 钉 initial rgb(0,0,0)」判例直靶。仅裁 var()
        // 污染声明（cascaded raw 含 var(）——未污染声明解析期已按文法裁，
        // oracle 全量复裁会误丢上下文依赖合法值；oracle 值形＝消费端
        // resolve_keyword Concrete(trimmed) 同式（代入产物首尾空白非文法
        // invalid——universal 空值代换「var(--x) green」→「 green」判例）；
        // 简写 var() 形经 pending-
        // substitution 展开的长手不在 cascaded 直查域，维持既有处置
        //（FIXME(k294+): pending-value 长手 fallback 语义）。oracle 豁免门同
        // 4.75 k260.2 续解形臂：css-wide 关键字产物（4.53 级联重解释域）、
        // dashed-function/random/substitution-fn（var/env 残）/树计数/
        // attr(/ident( 残形＝4.755/4.7/4.76/4.75/k287/g19 后续站域。
        // <https://drafts.csswg.org/css-variables-1/#invalid-variables>
        {
            // OPTIMIZATION：只查 color 族两个键（旧实现对 resolved_cascaded 全量
            // 属性逐项 cascaded.get + 前缀/白名单判断，再过滤掉其余属性——每次
            // 全量/增量元素计算白做几十次哈希查找）。两键互异，就地校验并移除
            // 与旧收集后统一移除语义一致。
            for prop in ["color", "background-color"] {
                let invalid = {
                    let Some(val) = resolved_cascaded.get(prop) else {
                        continue;
                    };
                    let Some(raw) = cascaded.get(prop) else {
                        continue;
                    };
                    // oracle 域门：本站收窄 color 族（语料钉死产物无效→unset 处置
                    // 的属性面——property-cascade color 槽判例；k288 cycles test5
                    // color 槽同族）。全域 oracle 存在 apply 缺臂盲区：known_
                    // properties 是 supports 注册面（stroke-dasharray 等在册但
                    // apply 无臂、值走 svg_presentation_decl 表外承载 k277 面），
                    // 缺臂属性 oracle 恒 false＝合法代换产物被误杀（svgpres
                    // stroke-dasharray/offset 2P2F 实证）。缺臂感知 oracle
                    //（arm-aware probe）挂 FIXME(k294+)。
                    // FIXME(k294+): pending-value 长手 fallback 语义＋arm-aware
                    // oracle 全族扩展。
                    if !raw.contains("var(")
                        || is_css_wide_keyword_value(val)
                        || has_dashed_function_call(val)
                        || decl_value_has_random(val)
                        || has_substitution_fn_call(val)
                        || decl_value_has_tree_counting(val)
                        || val.contains("attr(")
                        || val.contains("ident(")
                    {
                        false
                    } else {
                        !crate::property::apply::apply_property_value_with_quirks(
                            &mut crate::property::ComputedStyle::default(),
                            prop,
                            val.trim(),
                            quirks_mode == QuirksMode::Quirks,
                            prefers_dark,
                            None,
                        )
                    }
                };
                if invalid {
                    resolved_cascaded.remove(prop);
                }
            }
        }

        // 5. 计算继承样式（prefers-color-scheme 参与 color-scheme used-scheme 合成）
        // g19：级联值含 sibling-index()/sibling-count() 形时计算元素兄弟序位置
        //（1 基；伪元素用 originating element 位置——`element` 即宿主）。var()
        // 已代入（4.5 后检测），inline/UA 源同覆盖。
        // https://drafts.csswg.org/css-values-5/#tree-counting
        let sibling = cascaded_has_tree_counting(&resolved_cascaded).then(|| sibling_position(doc, element));
        let mut style = inheritance::compute_inherited_style_with_quirks(
            parent_style,
            &resolved_cascaded,
            cascade_orders,
            quirks_mode,
            prefers_dark,
            self.document_color_scheme_dark,
            sibling,
            // k319：author revert 胜者的 UA 段回退旁表（None 页零成本）。
            outcome.ua_fallback_segment.as_deref(),
            // k319：revert 截止胜者旁表——消解面槽位级撤除豁免判定数据源。
            &outcome.revert_won_original_orders,
        );
        // Chromium `-webkit-center`（`<center>` UA 值）遇 table 元素重置为 start，
        // 避免居中外层容器把整张代码化表格的单元格文本居中（`center` 作者值仍按
        // CSS 继承进入表格；见 html.spec rendering center-element）。
        if style.text_align == crate::property::TextAlignValue::WebkitCenter
            && !resolved_cascaded.contains_key("text-align")
            && matches!(
                tag_name.as_deref(),
                Some("table" | "thead" | "tbody" | "tfoot" | "tr" | "td" | "th" | "colgroup" | "col")
            )
        {
            style.text_align = crate::property::TextAlignValue::Start;
        }
        // g21：random % 叶 fixed-echo 保留形挂表（compute 期承载；非继承，
        // 每元素独立——gCS 序列化直读，见 4.7 步）。
        style.random_computed = random_computed;
        // k277（SVG 2 Appendix M）：无 typed 槽的 SVG presentation 属性指定值
        // 承载（gCS 暴露 face——variable-presentation-attribute 语料 20 属性
        // gCS 表外返 "" 实证；typed 槽属性（stroke-width 等）走既有 apply
        // 路径不进表）。取 4.85 后 resolved_cascaded＝var() 已替换。
        style.svg_presentation_decl = collect_svg_presentation_decls(&resolved_cascaded);
        // k285：typed 分型失败注册属性标记挂表（engine gCS guaranteed-invalid
        // 消费——直读面与替换视图两点，见 js_dom_bridge computed_style）。
        style.typed_invalid_custom_props = typed_invalid_custom_props;
        // 刀 I important-tier（css-cascade-4 §importance）：级联 important 胜出
        // 属性集挂表（Arc 共享 CascadeOutcome 派生面；动画施值门数据源，
        // animation.rs `apply_to_computed_style` 消费）。
        style.important_won_props = std::sync::Arc::clone(&outcome.important_won_props);

        // 6. 解析计算值（相对单位转换）
        // 提取父元素的计算 font-size，用于子元素 font-size 的 em 解析
        let parent_fs = parent_style.map(|ps| {
            // 父元素的 font_size 已经被解析为 Px
            match &ps.font_size {
                zero_css_parser::values::LengthValue::Px(v) => *v,
                _ => computed::ROOT_FONT_SIZE,
            }
        });
        let font_metrics = self.font_relative_metrics_for(&style.font_family);
        let parent_font_metrics = parent_style.and_then(|parent| {
            computed::adjusted_font_relative_metrics(parent, self.font_relative_metrics_for(&parent.font_family))
        });
        let mut resolved = computed::resolve_computed_style_with_container_owned(
            style,
            &self.custom_properties,
            self.viewport_width,
            self.viewport_height,
            parent_fs,
            computed::FontRelativeContext {
                current: font_metrics,
                parent: parent_font_metrics,
                root_x_height: self.root_x_height,
                root_cap_height: self.root_cap_height,
                root_ch_width: self.root_ch_width,
                root_ic_width: self.root_ic_width,
            },
            // R4125：cq 单位按容器链顶（最近查询容器）content 尺寸解析。
            // R4582：链含 style-only 容器后取最近 is_size 条目（cq 单位语义 = 尺寸容器）。
            self.container_chain
                .iter()
                .rev()
                .find(|e| e.is_size)
                .map(|c| (c.width, c.height)),
            // k241：g19 已计算的兄弟序 ctx 贯通计算值 resolve 主通道——LengthValue::
            // Calc 内 tree-counting 叶（width/height/margin/inset/font-size 长度族）
            // 随真值求值（此前仅 apply 通道 z-index/int-math 消费，长度族 0 折叠
            // ＝ sibling-function-invalidation 12F 根因）。
            sibling,
        );

        // 6.5 CSS Viewport 1 §4.2（https://drafts.csswg.org/css-viewport/#zoom-property）：
        // 沿祖先链累乘有效缩放因子（`parent.effective_zoom * own_zoom`）。
        // 级联与继承期长度保持未缩放，使 `inherit` 与 `getComputedStyle()` 返回未缩放计算值；
        // 布局与绘制前经 `crate::zoom` 按 `effective_zoom` 缩放物理长度。
        {
            let parent_zoom = parent_style.map_or(1.0_f32, |p| p.effective_zoom);
            let own_zoom = resolved
                .keyword_extras
                .get("zoom")
                .and_then(|s| s.parse::<f32>().ok())
                .filter(|z| z.is_finite() && *z > 0.0)
                .unwrap_or(1.0_f32);
            let eff_zoom = parent_zoom * own_zoom;
            resolved.effective_zoom = if eff_zoom.is_finite() && eff_zoom > 0.0 {
                eff_zoom
            } else {
                1.0_f32
            };
            resolved.zoom_applied = false;
        }

        // 7. Quirks mode 调整（复用步骤 1.7 已提取的 tag_name）
        if quirks_mode == QuirksMode::Quirks {
            apply_quirks_mode_adjustments(&mut resolved, parent_style, tag_name.as_deref());
        }

        // 8. CSS 2.1 §9.7 / css-display-3 §2.7：float ≠ none 或 position absolute/
        //    fixed 时的计算 display 块化。表单源 [`DisplayValue::blockified`]——
        //    table-internal（含 caption）→ block、inline-level → 对应 block-level
        //    （§9.7 row 2-3：浮动元素必须是 block-level；float-applies-to-012 先例），
        //    ruby-base/ruby-text → block。k383⑭ 扩：触发半区补 position absolute/
        //    fixed（§2.7 同规——修复 display-computed 双页 position 4 键）、表补
        //    table-caption/ruby-base/ruby-text 三缺臂（WPT displayValues 列表锚）。
        //    lanes 域串棱同步块化（css-grid-3：inline 形 → grid-lanes，block 形原样）。
        if !matches!(resolved.float, zero_css_parser::values::FloatValue::None)
            || matches!(
                resolved.position,
                zero_css_parser::values::PositionValue::Absolute | zero_css_parser::values::PositionValue::Fixed
            )
        {
            // s426：块化前保留原 inline 性——abspos 静态位锚发射门需要原始声明
            // （css-position-3 §4.1.1 × CSS2 §10.3.7「假想 position:static」语义，
            // 见 `ComputedStyle::display_blockified_from_inline_level` 文档）。
            let declared_inline_level = matches!(resolved.display, DisplayValue::Inline | DisplayValue::InlineBlock);
            resolved.display = resolved.display.blockified();
            resolved.display_blockified_from_inline_level = declared_inline_level;
            if let Some(s) = resolved.display_lanes_canonical.as_ref() {
                if &**s != "grid-lanes" {
                    resolved.display_lanes_canonical = Some("grid-lanes".into());
                }
            }
        }

        // 9. CSS Display 3 §2.6「The Root Element's Principal Box」：根元素的 display 类型恒
        //    块化，且 `display: contents` 在根元素上 **computes to block**——根元素必有主盒
        //    （初始包含块的子），contents 的「不生成盒」语义对根不适用。driving: WPT
        //    css-display display-contents-root-background（:root{display:contents;
        //    background-image} 应铺满画布，ref=html{background:green}——旧实现 contents 盒
        //    未生成/背景传播被 R2469 no_principal_box 抑制 → 99.98% fail）。
        //    判定：父节点为 Document 根的元素（HTML 文档中即 <html>）。
        if pseudo.is_none()
            && tag_name.as_deref() == Some("html")
            && doc.parent_node(element) == Some(doc.root())
            && matches!(resolved.display, zero_css_parser::values::DisplayValue::Contents)
        {
            resolved.display = zero_css_parser::values::DisplayValue::Block;
        }

        // 9.2 whatwg/html#3748 / bugzil.la/2028130 收敛语义：select 内 option 的样式继承
        //    父是 UA shadow tree 中 computed display:contents 的 slot（Chrome 恒 slot 化、
        //    Firefox 2026-04 picker 落地后同；Emilio bug 内实测 Chrome classic 亦返回
        //    contents），author `display:inherit` 在 option 上解析为 contents 而非继承
        //    select 的 display 值。closed select 的不渲染面由 UA origin display:none
        //    （R1679 suppress）独立承载——本步只改写显式 `inherit` 声明的胜出值，
        //    无 author 声明时 UA none 胜出路径不变。optgroup 面无语料钉子，不在本步。
        //    作用域限 select 祖先（谓词与 layout 侧 tree.rs 抑制臂同判据）：select 之外的
        //    option（自由浮置等）继承父是真实父节点，`inherit` 语义不变。谓词挂在
        //    tag+级联值双门之后，非热路径。driving: WPT select-option-display-inherit
        //    （display:inherit → "contents" ×2 + closed 单选 option 零 gBCR——layout 侧
        //    盒面抑制见 tree.rs build_subtree 汇聚点臂；与本步同 gate（R5346 纪律：
        //    LazyLock 进程级单读）。
        static SELECT_SUPPRESS_OPTIONS: std::sync::LazyLock<bool> =
            std::sync::LazyLock::new(|| crate::env_cache::default_on("ZW_SELECT_SUPPRESS_OPTIONS"));
        let in_select_ancestor = tag_name.as_deref() == Some("option")
            && resolved_cascaded
                .get("display")
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("inherit"))
            && {
                let mut cur = doc.parent_node(element);
                let mut hit = false;
                while let Some(pid) = cur {
                    if let Some(n) = doc.get(pid)
                        && let NodeKind::Element(pe) = &n.kind
                        && pe.local_name().eq_ignore_ascii_case("select")
                    {
                        hit = true;
                        break;
                    }
                    cur = doc.parent_node(pid);
                }
                hit
            };
        if *SELECT_SUPPRESS_OPTIONS && in_select_ancestor {
            resolved.display = zero_css_parser::values::DisplayValue::Contents;
        }

        // 9.5 R5049（css-sizing-4 §4.2 transferred size suggestion × R1679 select UA width
        // 兜底）：作者未声明 definite width 的 select，R1679 的 UA width 兜底是显式宽度
        // ——不参与比传送（ratio 失效），且作者 width:auto 会胜过它塌成 sliver
        //（select-element-001：test 三子态内容宽应 50/50/205，ZW 旧 24/199/199；ref
        // width:auto 子态塌 ~6px vs Chromium 205）。按 Chromium select 内容式 sizing 语义
        // 在 cascade 后改写 resolved.width（作者 definite width 胜出形态不动）：
        //   - ratio + definite content-box height → 传送宽 = height × ratio（§4.2 与
        //     block 传递同源）；否则 → 内容宽 = select_intrinsic_width（最宽 option 标签
        //     + chrome，≡ R1679 兜底口径——width 缺席形态结果与旧径相同）
        //   - 地板 = 内容宽，仅 min-width:auto（automatic content-based minimum，
        //     css-sizing-3 §5.2）时生效——作者 min-width 非 auto（0px）清除地板，
        //     >width 的 Px 由 used-value 既有钳制处理
        // 门：作者 definite width / border-box / ratio 形态高非 Px → 不改写。kill-switch
        // `ZW_SELECT_AR_TRANSFER=0`。
        // 作者 definite width 判定按 canonical 槽位（物理 width + 逻辑 inline-size，
        // css-logical-1 §2.2 htb 映射同 cascade canonical_property_name）——只匹配
        // 字面 "width" 会漏作者 inline-size 形（R5128 起级联 canonical 化 logical
        // sizing 名，但 expanded_with_layer 保留声明原名）。
        let author_definite_width = expanded_with_layer
            .iter()
            .any(|(p, v, ..)| (p == "width" || p == "inline-size") && !v.trim().eq_ignore_ascii_case("auto"));
        // k527：border-box 门按作者级联判——UA 层规范 border-box（HTML rendering
        // UA 样式表表单控件臂，本文件注入）origin 最低且语义等同 Chromium UA sheet
        // 自带形态（校准即在其下测得），不关传送；resolved.box_sizing 在 UA 注入后
        // 对控件恒 BorderBox，不能作门。
        let author_border_box = expanded_with_layer
            .iter()
            .any(|(p, v, ..)| p == "box-sizing" && v.trim().eq_ignore_ascii_case("border-box"));
        if tag_name.as_deref() == Some("select")
            && crate::env_cache::default_on("ZW_SELECT_SUPPRESS_OPTIONS")
            && crate::env_cache::default_on("ZW_SELECT_AR_TRANSFER")
            && !author_definite_width
            && !author_border_box
        {
            let transferred = match resolved.aspect_ratio.filter(|&r| r > 0.0) {
                Some(ratio) => match resolved.height {
                    zero_css_parser::values::LengthValue::Px(h) if h > 0.0 => Some(h as f32 * ratio),
                    _ => None,
                },
                None => None,
            };
            if let Some(t) = transferred {
                // 地板 = 自动内容最小宽（min-width:auto），作者 min-width 非 auto 清除。
                let floor = if matches!(resolved.min_width, zero_css_parser::values::LengthValue::Auto) {
                    select_intrinsic_width(doc, element)
                } else {
                    0.0
                };
                resolved.width = zero_css_parser::values::LengthValue::Px(t.max(floor) as f64);
            } else if matches!(resolved.width, zero_css_parser::values::LengthValue::Auto) {
                // 作者 width:auto：内容式 sizing（≡ Chromium menulist 固有宽），
                // 修复 R1679 UA width 被 auto 胜出后塌 sliver 的 R1659 遗留。
                resolved.width = zero_css_parser::values::LengthValue::Px(select_intrinsic_width(doc, element) as f64);
            }
        }

        // 9.6 R5050（css-sizing-3 §6 form-control intrinsic sizes × R1659/R1681 常量谱系）：
        // 文本类 input/textarea 的 content 关键字与 size/cols/rows 固有值升级为字体相对：
        //   - 关键字翻译：converter 把 min/max-content 映射 0（R5048-047 同款地板全丢，
        //     max-content-input-001 input width:max-content 塌 8px）——input width 关键字 =
        //     value 字符 advance（单行不折，无 chrome——与作者 `11ch` 显式宽同口径），
        //     height 关键字 = 单行行高；textarea width 关键字 = 最宽逻辑行 advance +
        //     WIDTH_CHROME（≡ cols 公式口径，与 ref cols=N 同式），height 关键字 =
        //     逻辑行数 × 行高（white-space:pre 不折行近似；min-content 高 = 单行地板）
        //   - 字体相对升级：size/cols 宽、rows 高从 8.5/7/19px 固定常量升级为
        //     ch_width × font_size 与 font_size × 1.2（默认 16px 下 ≈ 旧常量幅度，styled
        //     font 页面与 Chromium cols=平均字符宽语义一致；仅作者未声明该轴时改写）
        // 门：text-like input（≡ R1659 `_` 臂类型集）/ textarea + content-box；作者声明的
        // Px/%/% 轴胜出形态不动。kill-switch `ZW_FORM_INTRINSIC_FONT=0`。
        if pseudo.is_none()
            && matches!(tag_name.as_deref(), Some("input") | Some("textarea"))
            && crate::env_cache::default_on("ZW_FORM_INTRINSIC_FONT")
            // k527 同 R5049 门：作者级 border-box 才关固有合成（UA 层规范 border-box
            // 只落七控件型 input，text-like 的 search 仍须合成——见上方 author_border_box）。
            && !author_border_box
        {
            let is_input = tag_name.as_deref() == Some("input");
            let text_like = !is_input || {
                let itype = doc.get_attribute(element, "type").unwrap_or_default().to_lowercase();
                !matches!(
                    itype.as_str(),
                    "checkbox" | "radio" | "color" | "submit" | "reset" | "button" | "image"
                )
            };
            if text_like {
                let fs = match resolved.font_size {
                    zero_css_parser::values::LengthValue::Px(v) => v as f32,
                    _ => 16.0,
                };
                let ch_px = (self
                    .font_relative_metrics_for(&resolved.font_family)
                    .map(|m| m.ch_width)
                    .unwrap_or(0.5)) as f32
                    * fs;
                let row_px = fs * 1.2;
                let is_kw = |v: &zero_css_parser::values::LengthValue| {
                    matches!(
                        v,
                        zero_css_parser::values::LengthValue::MinContent
                            | zero_css_parser::values::LengthValue::MaxContent
                    ) || matches!(
                        v,
                        // k203：裸 `fit-content`（apply 层映射 FitContent(100%)）承
                        // R1018 塌缩时代 is_kw 判定——input/textarea 固有合成按
                        // value/lines chars 走（fill 别名会丢合成延展 CB）。显式
                        // fit-content(arg) 非 100% 形不触（R3925 定长域 b0 同判）。
                        zero_css_parser::values::LengthValue::FitContent(inner)
                            if matches!(
                                inner.as_ref(),
                                zero_css_parser::values::LengthValue::Percentage(p)
                                    if (*p - 100.0).abs() < f64::EPSILON
                            )
                    )
                };
                // 作者声明判定按 canonical 槽位（width/height + 逻辑 inline-size/
                // block-size，css-logical-1 §2.2 htb 映射同上方 9.5 门）——只匹配
                // 字面 "width"/"height" 时，作者 inline-size:0/block-size:20px 形
                // （级联已胜出 resolved.width=Px(0)）被判为无作者声明 → 固有值
                // 覆写级联胜者（stretch-min-inline-size-001 input/textarea got 178：
                // R5050 合成 20ch+8=168 覆写作者 0；block-size 页 textarea 同形）。
                let author_w = expanded_with_layer
                    .iter()
                    .any(|(p, ..)| p == "width" || p == "inline-size");
                let author_h = expanded_with_layer
                    .iter()
                    .any(|(p, ..)| p == "height" || p == "block-size");
                if is_input {
                    let chars = doc
                        .get_attribute(element, "value")
                        .map(|v| v.chars().count())
                        .unwrap_or(0) as f32;
                    let size = doc
                        .get_attribute(element, "size")
                        .and_then(|s| parse_positive_finite_html_dimension_attr(&s))
                        .unwrap_or(20.0);
                    if is_kw(&resolved.width) {
                        resolved.width = zero_css_parser::values::LengthValue::Px((chars * ch_px) as f64);
                    } else if !author_w {
                        resolved.width = zero_css_parser::values::LengthValue::Px((size * ch_px + 8.0) as f64);
                    }
                    if is_kw(&resolved.height) {
                        resolved.height = zero_css_parser::values::LengthValue::Px(row_px as f64);
                    }
                } else {
                    let text = doc.text_content(element).unwrap_or_default();
                    let line_chars = text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32;
                    let line_count = text.lines().count().max(1) as f32;
                    let cols = doc
                        .get_attribute(element, "cols")
                        .and_then(|s| parse_positive_finite_html_dimension_attr(&s))
                        .unwrap_or(20.0);
                    let rows = doc
                        .get_attribute(element, "rows")
                        .and_then(|s| parse_positive_finite_html_dimension_attr(&s))
                        .unwrap_or(2.0);
                    if is_kw(&resolved.width) {
                        // 最宽逻辑行 + WIDTH_CHROME（≡ cols 公式口径）
                        resolved.width = zero_css_parser::values::LengthValue::Px((line_chars * ch_px + 8.0) as f64);
                    } else if !author_w {
                        resolved.width = zero_css_parser::values::LengthValue::Px((cols * ch_px + 8.0) as f64);
                    }
                    if is_kw(&resolved.height) {
                        let h = if matches!(resolved.height, zero_css_parser::values::LengthValue::MinContent) {
                            row_px
                        } else {
                            line_count * row_px
                        };
                        resolved.height = zero_css_parser::values::LengthValue::Px(h as f64);
                    } else if !author_h {
                        resolved.height = zero_css_parser::values::LengthValue::Px((rows * row_px) as f64);
                    }
                }
            }
        }

        resolve_font_variant_alternates(&mut resolved, &self.font_feature_values);
        if parent_style.is_none() && pseudo.is_none() {
            let root_font_size = match &resolved.font_size {
                zero_css_parser::values::LengthValue::Px(value) => *value,
                _ => computed::ROOT_FONT_SIZE,
            };
            let root_metrics = computed::adjusted_font_relative_metrics(&resolved, font_metrics);
            self.root_x_height = Some(root_font_size * root_metrics.map_or(0.8, |metrics| metrics.ex_height));
            self.root_cap_height = Some(root_font_size * root_metrics.map_or(0.8, |metrics| metrics.cap_height));
            self.root_ch_width = Some(root_font_size * root_metrics.map_or(0.5, |metrics| metrics.ch_width));
            self.root_ic_width = Some(root_font_size * root_metrics.map_or(1.0, |metrics| metrics.ic_width));
        }
        // R5114（css-variables-1）：本元素自定义属性随计算样式下发（getComputedStyle
        // `--` 查询暴露）。Arc 共享——调用方子链捕获（current_custom）与本字段同 Arc。
        resolved.custom_properties = std::sync::Arc::clone(&self.custom_properties);
        // k320/R6910（css-cascade-4 §default）：UA 段声明原文对随计算样式下发——
        // 关键帧 `revert` 端点回退数据源（cssa start / WAAPI 首咨询消费；槽位映射
        // 与 em→px 基准在消费点按元素终态 wm/font-size 就地解析，见
        // inheritance::ua_revert_endpoint_value）。UA 段非空才物化（body/h1-h6/p/
        // td/svg 等 per-tag 注入元素才付费；div/span 等零 UA 段元素恒 None）。
        // OPTIMIZATION: per-tag 静态 OnceLock 表可免 per-element 克隆——UA 段含
        // 条件注入（td/th env 门、hidden 状态位），静态键不精确，暂取按计算克隆
        // 的精确形。
        if !ua_decl_inputs.is_empty() {
            resolved.ua_revert_values = Some(std::sync::Arc::new(
                ua_decl_inputs.iter().map(|(n, v, ..)| (n.clone(), v.clone())).collect(),
            ));
        }
        // K3 探针（T105）：computed 相闭合 + 元素出口计数（继承/gather/计算值解析/
        // 修正段全在桶内）。
        if let Some(t) = k3t {
            t.finish(pseudo.is_some());
        }
        Box::new(resolved)
    }
}

/// 在级联属性值中解析 env() / var() 引用。
///
/// 自定义属性（--*）本身不解析，仅解析标准属性的值。
fn resolve_var_in_cascaded(
    cascaded: &HashMap<String, String>,
    custom_properties: &HashMap<String, String>,
    registered_properties: &HashMap<String, RegisteredProperty>,
) -> HashMap<String, String> {
    // OPTIMIZATION: filter_map().collect() 的 size_hint lower=0 会让 HashMap 从零
    // 容量反复扩容；先按输入全量预分配再 extend。
    let mut out = HashMap::with_capacity(cascaded.len());
    out.extend(cascaded.iter().filter_map(|(k, v)| {
        if k.starts_with("--") {
            return Some((k.clone(), v.clone()));
        }
        // OPTIMIZATION: 无 env()/var()/ident() 调用的普通声明经下方完整流程仍逐值
        // 克隆回原文并重复扫描三次；直接原样返回，语义等价。
        if !computed::contains_env_function(v)
            && !computed::contains_var_function(v)
            && !crate::property::ident::has_ident_call(v)
        {
            return Some((k.clone(), v.clone()));
        }
        // k288：槽级 IACVT 裁定（css-variables-1 §3.4 invalid at
        // computed-value time——var() 代入失败＝guaranteed-invalid → 声明
        // 弃置＝unset 语义：继承属性自然继承父计算值（cycles 页 test5
        // color 槽 'rgb(0,128,0)' 判例；b0 原文回写→解析失败→字段 initial
        // 把继承属性也钉在 initial 'rgb(0,0,0)'＝本刀直靶），非继承属性
        // 下游取 initial 同观测。
        // k289：惰性求值函数域不进本站判死（css-values-5）——random-item
        // 选元前不取未选分支值，分支内 var(--missing) 不构成 IACVT
        // （random-item-unresolvable-argument 判例选中可解析项得
        // rgb(1,2,3)）；ident() 求值需调用方注入 sibling/font 上下文
        // （k279 语义），checked 站尾部 ident 求值 None ctx 提前判死曾把
        // ident(sibling-index())/ident(…random()) 声明整体弃置（cv
        // ident-function-substitution/random-computed 判例）。两域保 b0
        // raw 直通：random-item 由下游域门（apply.rs eval_random_item_call）
        // 选元后才代入选中分支，ident() 带上下文于消费面求值。其余值仍走
        // checked＋弃置（var() 代入失败传播 guaranteed-invalid）。
        // <https://drafts.csswg.org/css-variables-1/#invalid-variables>
        // <https://drafts.csswg.org/css-values-5/#funcdef-random-item>
        let after_env = computed::resolve_env(v).unwrap_or_else(|| v.to_string());
        let after = if after_env.contains("random-item(") || after_env.contains("ident(") {
            computed::resolve_env_and_var(&after_env, custom_properties)
        } else {
            match computed::resolve_var_checked(&after_env, custom_properties) {
                Some(sub) => sub,
                // k287：var() 代入产物 env() 残留再裁（css-env-1——自定义属
                // 性值内嵌 env(test, 0px) 经 var() 引入消费属性；首遍 env 先
                // 行只裁原文形，产物残留 env( 恒留 → 消费属性解析失败
                // IACVT）。无 env( 残留时二次扫描零替换原样返回（contains
                // 预门零代价）。
                // k294：缺失注册属性 initial 换入臂（css-properties-values-
                // api-1 §2.7「registered custom properties substitute as
                // their computed value」× §2.4——typed 注册属性声明值不合
                // syntax＝invalid at computed-value time，计算值＝注册
                // initial；标准属性槽消费端代入合法拿到该值。property-
                // cascade「注册后 color 应得 initial rgb(3,3,3)/rgb(4,4,4)」
                // 判例直靶——k292 typed 门删键后槽级 None 弃置＝unset 继承，
                // 消费端误取父值。universal 语法注册（无 initial 语义）与
                // 未注册缺失键不入本臂——guaranteed-invalid 传播不变
                // （invalid-at/universal「空串」判例域）。自定义属性消费端
                // 读面不经本站——传播通道不受扰。
                // <https://drafts.css-houdini.org/css-properties-values-api-1/#substitution-via-var>
                None => {
                    let mut aug = custom_properties.clone();
                    for (name, reg) in registered_properties {
                        if reg.syntax.as_deref().is_some_and(|s| s.trim() != "*")
                            && let Some(iv) = &reg.initial_value
                        {
                            aug.entry(name.clone()).or_insert_with(|| iv.clone());
                        }
                    }
                    match computed::resolve_var_checked(&after_env, &aug) {
                        Some(sub) => sub,
                        None => return None,
                    }
                }
            }
        };
        let after = computed::resolve_env(&after).unwrap_or(after);
        Some((k.clone(), after))
    }));
    out
}

impl Default for StyleSystem {
    fn default() -> Self {
        Self::new()
    }
}

/// 解析 HTML 元素的 inline style 属性值。
///
/// 将 `"background-color: red; width: 200px"` 格式的字符串解析为
/// `(property, value, important)` 三元组列表。
/// CSS2 Appendix D 表现提示：把 HTML 表现属性映射为作者样式声明（property, value）。
/// specificity 由调用方设为 (0,0,0)。
/// R5197：% attr 值回写 hint 文本——整值去 `.0`（50.0 → "50"，12.5 → "12.5"）。
fn trim_pct(pct: f64) -> String {
    if pct.fract() == 0.0 && pct.abs() < 1e15 {
        format!("{}", pct as i64)
    } else {
        format!("{pct}")
    }
}

fn collect_presentational_hints(doc: &Document, element: NodeId) -> Vec<(String, String)> {
    let Some(n) = doc.get(element) else {
        return Vec::new();
    };
    let NodeKind::Element(elem) = &n.kind else {
        return Vec::new();
    };
    let tag = elem.local_name().to_ascii_lowercase();
    let mut hints = Vec::new();

    // R5198（SVG2 Appendix M presentation attributes：font-size 对任意 SVG 命名空间
    // 元素有效）：SVG 元素 `font-size` 属性映射 CSS font-size 声明（filter-region-
    // units-001：`<filter font-size="10px">` 是其 region 长度 `width="1em"` 的 em
    // 解析语境，computed font-size 经 styles 供 paint 侧 region 单位换算）。SVG2
    // `<length>` 无单位 = 用户单位，翻译为 CSS px；HTML 命名空间元素不受影响
    //（presentation attribute 按 namespace 归属，HTML 无 font-size 属性）。
    if elem.namespace() == "http://www.w3.org/2000/svg"
        && let Some(v) = elem_attr(elem, "font-size")
    {
        let v = v.trim();
        if !v.is_empty() {
            let val = if v.parse::<f64>().is_ok() {
                format!("{v}px")
            } else {
                v.to_string()
            };
            hints.push(("font-size".to_string(), val));
        }
    }

    // k277（SVG2 Appendix M presentation attributes：stroke-width 对任意 SVG
    // 命名空间元素有效）：attr 值映射 CSS stroke-width hint（作者源 (0,0,0)）。
    // var() 形原文透传走级联 var 替换（variable-presentation-attribute box1-3：
    // stroke-width="var(--stroke1)" + inline --stroke1: 10px → computed 10px）。
    // 无单位数字 = 用户单位翻译 px（R5198 同口径）。
    if elem.namespace() == "http://www.w3.org/2000/svg"
        && let Some(v) = elem_attr(elem, "stroke-width")
    {
        let v = v.trim();
        if !v.is_empty() {
            let val = if v.parse::<f64>().is_ok() {
                format!("{v}px")
            } else {
                v.to_string()
            };
            hints.push(("stroke-width".to_string(), val));
        }
    }

    // MathML Core presentational attributes：mathcolor/mathbackground/mathsize/
    // mathvariant(normal on mi)/scriptlevel/displaystyle → CSS 声明映射（作者源
    // (0,0,0)，低于真实选择器与内联 style；旧 MathML3 属性不映射）。
    // <https://w3c.github.io/mathml-core/#attributes-common-to-html-and-mathml-elements>
    if elem.namespace() == "http://www.w3.org/1998/Math/MathML" {
        if let Some(v) = elem_attr(elem, "mathcolor") {
            let v = v.trim();
            if !v.is_empty() {
                hints.push(("color".to_string(), normalize_html_color(v)));
            }
        }
        if let Some(v) = elem_attr(elem, "mathbackground") {
            let v = v.trim();
            if !v.is_empty() {
                hints.push(("background-color".to_string(), normalize_html_color(v)));
            }
        }
        if let Some(v) = elem_attr(elem, "mathsize") {
            let v = v.trim();
            if !v.is_empty() {
                hints.push(("font-size".to_string(), v.to_string()));
            }
        }
        if tag == "mi"
            && let Some(v) = elem_attr(elem, "mathvariant")
            && v.trim().eq_ignore_ascii_case("normal")
        {
            hints.push(("text-transform".to_string(), "none".to_string()));
        }
        let disp = elem_attr(elem, "displaystyle");
        if let Some(v) = disp.as_deref() {
            let lv = v.trim().to_ascii_lowercase();
            if lv == "true" {
                hints.push(("math-style".to_string(), "normal".to_string()));
            } else if lv == "false" {
                hints.push(("math-style".to_string(), "compact".to_string()));
            }
        } else if tag == "math"
            && let Some(d) = elem_attr(elem, "display")
            && d.trim().eq_ignore_ascii_case("block")
        {
            hints.push(("math-style".to_string(), "normal".to_string()));
        }
        if tag == "mspace" {
            let mathml_len = |raw: &str| -> Option<String> {
                let v = raw.trim();
                if v.is_empty() {
                    return None;
                }
                Some(if v.parse::<f64>().is_ok() {
                    format!("{v}px")
                } else {
                    v.to_string()
                })
            };
            if let Some(v) = elem_attr(elem, "width").as_deref().and_then(mathml_len) {
                hints.push(("width".to_string(), v));
            }
            let h = elem_attr(elem, "height").as_deref().and_then(mathml_len);
            let d = elem_attr(elem, "depth").as_deref().and_then(mathml_len);
            match (h, d) {
                (Some(h), Some(d)) => hints.push(("height".to_string(), format!("calc({h} + {d})"))),
                (Some(h), None) => hints.push(("height".to_string(), h)),
                (None, Some(d)) => hints.push(("height".to_string(), d)),
                (None, None) => {}
            }
        }
        if tag == "mo" {
            if let Some(v) = elem_attr(elem, "lspace") {
                let v = v.trim();
                if !v.is_empty() {
                    let val = if v.parse::<f64>().is_ok() {
                        format!("{v}px")
                    } else {
                        v.to_string()
                    };
                    hints.push(("padding-left".to_string(), val));
                }
            }
            if let Some(v) = elem_attr(elem, "rspace") {
                let v = v.trim();
                if !v.is_empty() {
                    let val = if v.parse::<f64>().is_ok() {
                        format!("{v}px")
                    } else {
                        v.to_string()
                    };
                    hints.push(("padding-right".to_string(), val));
                }
            }
        }
        if let Some(v) = elem_attr(elem, "scriptlevel") {
            let sv = v.trim();
            let digits_ok = |rest: &str| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit());
            let valid = if let Some(rest) = sv.strip_prefix('+') {
                digits_ok(rest)
            } else if let Some(rest) = sv.strip_prefix('-') {
                digits_ok(rest)
            } else {
                digits_ok(sv)
            };
            if valid {
                let num = if let Some(rest) = sv.strip_prefix('+') {
                    rest
                } else {
                    sv
                };
                if let Ok(n) = num.parse::<i32>() {
                    hints.push(("math-depth".to_string(), n.to_string()));
                }
            }
        }
    }
    if let Some(text) = elem_attr(elem, "text") {
        hints.push(("color".to_string(), normalize_html_color(&text)));
    }

    match tag.as_str() {
        // R4054（SVG2 §7.2 width/height presentation attributes + css-contain-1 §3）：
        // `<svg width/height>` 属性映射为 CSS width/height presentational hints——svg
        // 尺寸属性是 CSS 声明（非固有尺寸），contain:size 只抑制 content-based（auto）
        // 尺寸，不定值声明不折叠（contain-size-replaced-002：width="100" + contain:size
        // → used 100 宽；旧实现 attr 只进 layout 层 attr sizing，converter 的 contain
        // 臂读 computed width=Auto → CIS-or-0 折叠为 0 → svg 整体消失）。
        // R5197：% 值透传（同函数 svg 臂 % 分支注）——abspos % attr 高仍由 R4018
        // sizing 臂覆写（该臂门已改判 Auto | Percentage 双收，r4018 锚 96 维持）。
        "svg" => {
            for attr in ["width", "height"] {
                // R5000（SVG2 §7.2 width/height attribute）：attr 值接受 CSS 长度——
                // `width="100px"` 与 `width="100"` 同为 definite 100。旧过滤只收纯数字，
                // px 后缀 attr 被丢 → computed width Auto → R4000 viewBox ratio-only 臂
                // 「隐式 100%」把 svg 拉满容器（replaced-element-008：ar 1/1 + w:100px
                // → 784×784，chromium 100×100）。
                if let Some(v) = elem_attr(elem, attr)
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty())
                {
                    let digits = v.strip_suffix("px").unwrap_or(&v);
                    let is_len = !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit() || c == '.');
                    if is_len {
                        hints.push((attr.to_string(), format!("{digits}px")));
                        continue;
                    }
                    // R5197（SVG2 §7.2 geometry properties：width/height =
                    // <length-percentage> | auto，presentation attr 同映射）：%
                    // attr 透传为 CSS % hint（chromium 同模型——svg-intrinsic-size-005
                    // 以「CSS % 侧与 attr % 侧恒等」构造，两侧必须走同一 computed 面）。
                    // 旧版不透传使 attr %/% svg 在 abspos（R4018 单臂补）与
                    // definite 容器（transform-percent-010 布局高）双语境各自为政。
                    // 负 % 非法（SVG2 值域非负）→ 无 hint 落默认。
                    if v.ends_with('%')
                        && let Ok(pct) = v[..v.len() - 1].trim().parse::<f64>()
                        && pct.is_finite()
                        && pct >= 0.0
                    {
                        hints.push((attr.to_string(), format!("{}%", trim_pct(pct))));
                    }
                }
            }
        }
        "img" => {
            if let Some(bg) = elem_attr(elem, "bgcolor") {
                hints.push(("background-color".to_string(), normalize_html_color(&bg)));
            }
            for attr in ["width", "height"] {
                if let Some(v) = elem_attr(elem, attr) {
                    if let Some(val) = html_length_attr(&v) {
                        hints.push((attr.to_string(), val));
                    }
                }
            }
            if let Some(align) = elem_attr(elem, "align") {
                if let Some(va) = html_align_to_vertical_align(&align) {
                    hints.push(("vertical-align".to_string(), va));
                }
            }
            // R1710：HTML4 §13.7.3 `<img border=N>` → border:Npx solid（currentColor；
            // <a> 内经继承自动取链接色）。隔离实测 border 单独 net −381px（fixture 24
            // 0.79%→0.71%，border ring 匹配 chromium）；hspace/vspace 因 font-wall 文本宽
            // + inline 垂直 margin 发散（+168/+541px），defer。
            let bw = table_border_width_attr(elem);
            if bw > 0 {
                hints.push(("border".to_string(), format!("{bw}px solid")));
            }
            push_hvspace_hints(elem, &mut hints);
        }
        // s396（HTML rendering #attr-dimensions）：object/embed 的 width/height 内容属性
        // 与 img 同面映射 dimension 属性（rules for parsing dimension attribute values，
        // html_length_attr 同口径）。object-attributes（getComputedStyle width=100px/
        // height=50px）与 embed-dimension（100px/100px）钉面。
        "object" | "embed" => {
            for attr in ["width", "height"] {
                if let Some(v) = elem_attr(elem, attr).and_then(|v| html_length_attr(&v)) {
                    hints.push((attr.to_string(), v));
                }
            }
            push_hvspace_hints(elem, &mut hints);
        }
        // 刀k456（wptfyi-html rendering 计分面）：iframe/video 的 width/height 属性
        // dimension 提示（keep-zero）。此前无 CSS 提示，computed 恒 auto；video 另有
        // layout 固有尺寸旁路（js_dom_bridge/computed_style.rs，digits 前缀整数解析）
        // 只补小数/%/非法形态缺口——hint 为 author origin，valid 形态压旁路；invalid
        // 形态由该旁路 dimension 化回落 300×150 缺省（同提交）。
        // https://html.spec.whatwg.org/multipage/rendering.html#maps-to-the-dimension-property
        "video" => {
            for attr in ["width", "height"] {
                if let Some(v) = elem_attr(elem, attr).and_then(|v| html_length_attr(&v)) {
                    hints.push((attr.to_string(), v));
                }
            }
        }
        // iframe 只发 px 形 hint——% 形留给 R115 iframe 占位管道直读（svg-in-iframe-
        // percentage placeholder 期望宽 300，% hint 介入后占位宽算到 800＝全腿 P2F
        // 实证，% 形净负不收）。
        "iframe" => {
            for attr in ["width", "height"] {
                if let Some((v, false)) = elem_attr(elem, attr).and_then(|s| parse_html_dimension(&s)) {
                    hints.push((attr.to_string(), format_dimension_attr(v, false)));
                }
            }
        }
        // input[type=image]：image button 的 width/height/hspace/vspace（与 img 同面）。
        "input" if elem_attr(elem, "type").is_some_and(|t| t.trim().eq_ignore_ascii_case("image")) => {
            for attr in ["width", "height"] {
                if let Some(v) = elem_attr(elem, attr).and_then(|v| html_length_attr(&v)) {
                    hints.push((attr.to_string(), v));
                }
            }
            push_hvspace_hints(elem, &mut hints);
        }
        // marquee（legacy 非标元素）：width/height/hspace/vspace 同面（Chromium UA
        // 同映射；dimension-attributes 页 4 行 152 子测计分面）。
        "marquee" => {
            for attr in ["width", "height"] {
                if let Some(v) = elem_attr(elem, attr).and_then(|v| html_length_attr(&v)) {
                    hints.push((attr.to_string(), v));
                }
            }
            push_hvspace_hints(elem, &mut hints);
        }
        // col：width 属性 dimension 提示（keep-zero）。
        "col" => {
            if let Some(v) = elem_attr(elem, "width").and_then(|v| html_length_attr(&v)) {
                hints.push(("width".to_string(), v));
            }
        }
        "table" => {
            if let Some(bg) = elem_attr(elem, "bgcolor") {
                hints.push(("background-color".to_string(), normalize_html_color(&bg)));
            }
            let w = table_border_width_attr(elem);
            if w > 0 {
                hints.push(("border".to_string(), format!("{w}px solid")));
            }
            if elem_attr(elem, "cellpadding").is_some() {
                hints.push(("border-collapse".to_string(), "separate".to_string()));
            }
            if let Some(cs) = elem_attr(elem, "cellspacing").and_then(|v| parse_html_px(&v)) {
                hints.push(("border-spacing".to_string(), format!("{cs}px")));
            }
            for attr in ["width", "height"] {
                // width 是「ignoring zero」面（0 值回落缺省）；height keep-zero。
                let mapped = if attr == "width" {
                    elem_attr(elem, attr).and_then(|v| html_length_attr_ignoring_zero(&v))
                } else {
                    elem_attr(elem, attr).and_then(|v| html_length_attr(&v))
                };
                if let Some(v) = mapped {
                    hints.push((attr.to_string(), v));
                }
            }
            // R1716：HTML4 §11.2.4 `<table align>` 表现提示（chromium UA）。
            // center → margin-left/right:auto（display:table 块居中，非浮动）；
            // left/right → float:left/right（HTML4 表格浮动，后续块内容环绕）。
            if let Some(align) = elem_attr(elem, "align") {
                match align.trim().to_ascii_lowercase().as_str() {
                    "center" => {
                        hints.push(("margin-left".to_string(), "auto".to_string()));
                        hints.push(("margin-right".to_string(), "auto".to_string()));
                    }
                    "left" => hints.push(("float".to_string(), "left".to_string())),
                    "right" => hints.push(("float".to_string(), "right".to_string())),
                    _ => {}
                }
            }
            // R5284：WHATWG §15.3.3 legacy `rules` 属性，仅实现 groups 值（rules-groups
            // reftest 唯一消费方；其余值 none/rows/cols/all 未实现，// FIXME:）。
            // groups → 表 hidden/collapse；行/列组子元素 1px solid 组边框见 rowgroup 臂。
            // 表 hidden 在 collapse 消解中最高优先、压掉外缘组边框，组边框仅内格线出现
            // ——与 ref 页（显式 collapse + thead/tbody border-block-end）几何等价。
            // https://html.spec.whatwg.org/multipage/rendering.html#tables
            if elem_attr(elem, "rules").is_some_and(|r| r.trim().eq_ignore_ascii_case("groups")) {
                hints.push(("border-style".to_string(), "hidden".to_string()));
                hints.push(("border-collapse".to_string(), "collapse".to_string()));
            }
        }
        "td" | "th" => {
            if let Some(bg) = parent_tr_bgcolor(doc, element) {
                hints.push(("background-color".to_string(), bg));
            }
            if let Some(bg) = elem_attr(elem, "bgcolor") {
                hints.push(("background-color".to_string(), normalize_html_color(&bg)));
            }
            if let Some(table_id) = ancestor_table(doc, element) {
                if table_border_width_attr_from_doc(doc, table_id) > 0 {
                    hints.push(("border".to_string(), "1px solid".to_string()));
                }
                if let Some(cp) = doc
                    .get_attribute(table_id, "cellpadding")
                    .and_then(|v| parse_html_px(&v))
                {
                    hints.push(("padding".to_string(), format!("{cp}px")));
                }
            }
            if let Some(align) = elem_attr(elem, "align") {
                if let Some(ta) = html_align_to_text_align(&align) {
                    hints.push(("text-align".to_string(), ta));
                }
            }
            // R1715：HTML4 `valign` 属性 → vertical-align（CSS2 App D）。td/th 自身
            // valign 优先；否则继承父 `<tr valign>`（chromium 行级 valign 传播到单元格）。
            let valign = elem_attr(elem, "valign").or_else(|| parent_tr_valign(doc, element));
            if let Some(va) = valign.and_then(|v| html_valign_to_vertical_align(&v)) {
                hints.push(("vertical-align".to_string(), va));
            }
            for attr in ["width", "height"] {
                // td width/height 都是「ignoring zero」面（0 值回落缺省）。
                if let Some(v) = elem_attr(elem, attr).and_then(|v| html_length_attr_ignoring_zero(&v)) {
                    hints.push((attr.to_string(), v));
                }
            }
        }
        "tr" => {
            if let Some(table_id) = ancestor_table(doc, element) {
                if table_border_width_attr_from_doc(doc, table_id) > 0 {
                    hints.push(("border".to_string(), "1px solid".to_string()));
                }
            }
            // 刀k456：tr height 属性 dimension 提示（keep-zero）。
            if let Some(v) = elem_attr(elem, "height").and_then(|v| html_length_attr(&v)) {
                hints.push(("height".to_string(), v));
            }
        }
        // R5284：`table[rules=groups] > 行/列组` 的组边框提示（WHATWG §15.3.3；逻辑
        // 长手经 apply_advanced 按元素 writing-mode 映射物理边）。rowgroup → block 轴、
        // colgroup → inline 轴，均 1px solid。作者规则（如 `#a > * { border-block-start:
        // none }`）以更高特异性覆盖单侧，组间边界仍由另一侧提供。外缘被表
        // border-style:hidden 压制。cell 提示（1px none，几何上被一切实样式压过）与
        // rules 其余值未实现（// FIXME:）。
        // https://html.spec.whatwg.org/multipage/rendering.html#tables
        "thead" | "tbody" | "tfoot" | "colgroup" => {
            if let Some(table_id) = ancestor_table(doc, element)
                && doc
                    .get_attribute(table_id, "rules")
                    .is_some_and(|r| r.trim().eq_ignore_ascii_case("groups"))
            {
                if tag == "colgroup" {
                    hints.push(("border-inline-width".to_string(), "1px".to_string()));
                    hints.push(("border-inline-style".to_string(), "solid".to_string()));
                } else {
                    hints.push(("border-block-width".to_string(), "1px".to_string()));
                    hints.push(("border-block-style".to_string(), "solid".to_string()));
                }
            }
        }
        // HTML 3.2/4 <font> 元素的展示属性（COLOR/SIZE/FACE）。color/font-size/font-family
        // 均为继承属性，设置在 <font> 上会传播到其文本子节点。SIZE 用 em 倍数以正确随父
        // font-size 缩放（HTML 七级字号非线性刻度，HTML5 §10.4）。
        "font" => {
            if let Some(color) = elem_attr(elem, "color") {
                hints.push(("color".to_string(), normalize_html_color(&color)));
            }
            if let Some(face) = elem_attr(elem, "face") {
                let fam = font_family_from_face(&face);
                if !fam.is_empty() {
                    hints.push(("font-family".to_string(), fam));
                }
            }
            // HTML 七级字号映射（HTML5 §10.4）。
            if let Some(size_attr) = elem_attr(elem, "size") {
                if let Some(em) = html_font_size_to_em(&size_attr) {
                    hints.push(("font-size".to_string(), format!("{em}em")));
                }
            }
        }
        // HTML <center>：Chromium UA 等价 `text-align: -webkit-center`（继承并居中
        // 块/行内内容，但 table 元素继承时重置为 start——详见 compute 阶段表格重置）。
        // <https://html.spec.whatwg.org/multipage/rendering.html#the-center-element>
        "center" => {
            hints.push(("text-align".to_string(), "-webkit-center".to_string()));
        }
        // hr presentational hints（HTML 4 §13.2）：SIZE/NOSHADE/WIDTH/ALIGN。
        // chromium 实测：<hr size="3" noshade> = 3px 实心满宽带。模型：noshade→solid，
        // size=N→border-top-width:N（实心或 inset 的 N px 线，覆盖 UA 默认 1px 四边）。
        "hr" => {
            let noshade = elem_attr(elem, "noshade").is_some();
            let size = elem_attr(elem, "size").and_then(|v| parse_html_px(&v));
            if noshade {
                hints.push(("border-style".to_string(), "solid".to_string()));
            }
            if let Some(s) = size {
                if s >= 1.0 {
                    hints.push(("border-width".to_string(), format!("{s}px 0 0 0")));
                }
            }
            if let Some(v) = elem_attr(elem, "width").and_then(|v| html_length_attr(&v)) {
                hints.push(("width".to_string(), v));
            }
            if let Some(align) = elem_attr(elem, "align") {
                match align.to_ascii_lowercase().as_str() {
                    "left" => hints.push(("margin-right".to_string(), "auto".to_string())),
                    "right" => hints.push(("margin-left".to_string(), "auto".to_string())),
                    "center" => {
                        hints.push(("margin-left".to_string(), "auto".to_string()));
                        hints.push(("margin-right".to_string(), "auto".to_string()));
                    }
                    _ => {}
                }
            }
        }
        // R1700：ol/ul/li 的 HTML4 `type` 属性 → list-style-type（CSS2 App D 表现提示）。
        // 刀k457 补规范细分（html.spec rendering.html#preshints）：ol 仅序数类型
        // 1/a/A/i/I（大小写敏感）；ul 仅标记类型 none/disc/circle/square（`i` 标记
        // ——ASCII 大小写不敏感）；li 两组皆收（序数优先）。start=/value=/reversed
        // 计数器表现提示同区补齐（counter-reset/counter-set，值序列化
        // reversed(list-item) 形供 paint/gCS 双消费）。
        "ol" | "ul" | "li" => {
            let ty = elem_attr(elem, "type");
            let lst = match tag.as_str() {
                "ol" => ty.as_deref().and_then(html_ordinal_list_type),
                "ul" => ty.as_deref().and_then(html_marker_list_type),
                _ => ty
                    .as_deref()
                    .and_then(|v| html_ordinal_list_type(v).or_else(|| html_marker_list_type(v))),
            };
            if let Some(t) = lst {
                hints.push(("list-style-type".to_string(), t.to_string()));
            }
            if tag == "ol" {
                let start = elem_attr(elem, "start").and_then(|v| html_signed_int_prefix(&v));
                // ol[reversed] → counter-reset: reversed(list-item)；reversed＋start
                // → reversed(list-item) (start+1)（start=20 语料枚举 20xyz/20e10 同
                // 前导整数解析）。非 reversed 的 ol[start] → counter-reset: list-item
                // (start-1)。UA `ol,ul,menu{counter-reset:list-item}` 声明不重推
                //（preshint 优先级高于 UA 声明，单条生效）。
                if elem_attr(elem, "reversed").is_some() {
                    let v = start.map_or(0, |s| s + 1);
                    hints.push(("counter-reset".to_string(), format!("reversed(list-item) {v}")));
                } else if let Some(s) = start {
                    hints.push(("counter-reset".to_string(), format!("list-item {}", s - 1)));
                }
            }
            if tag == "li"
                && let Some(val) = elem_attr(elem, "value").and_then(|v| html_signed_int_prefix(&v))
            {
                hints.push(("counter-set".to_string(), format!("list-item {val}")));
            }
        }
        _ => {
            if let Some(bg) = elem_attr(elem, "bgcolor") {
                hints.push(("background-color".to_string(), normalize_html_color(&bg)));
            }
        }
    }

    // HTML §14.3.5 Bidirectional text: `dir` attribute → direction + unicode-bidi.
    // https://html.spec.whatwg.org/multipage/rendering.html#bidi-rendering
    if let Some(dir) = elem_attr(elem, "dir") {
        let dir_lower = dir.trim().to_ascii_lowercase();
        let is_bdo = tag == "bdo";
        match dir_lower.as_str() {
            "ltr" => {
                hints.push(("direction".to_string(), "ltr".to_string()));
                if is_bdo {
                    hints.push(("unicode-bidi".to_string(), "isolate-override".to_string()));
                } else {
                    hints.push(("unicode-bidi".to_string(), "isolate".to_string()));
                }
            }
            "rtl" => {
                hints.push(("direction".to_string(), "rtl".to_string()));
                if is_bdo {
                    hints.push(("unicode-bidi".to_string(), "isolate-override".to_string()));
                } else {
                    hints.push(("unicode-bidi".to_string(), "isolate".to_string()));
                }
            }
            "auto" => {
                // dir="auto" → unicode-bidi: isolate (direction determined by first strong char;
                // full auto-direction requires first-strong algorithm which we don't implement yet,
                // so we only set unicode-bidi to get the isolation behavior).
                if is_bdo {
                    hints.push(("unicode-bidi".to_string(), "isolate-override".to_string()));
                } else {
                    hints.push(("unicode-bidi".to_string(), "isolate".to_string()));
                }
            }
            _ => {}
        }
    } else if tag == "bdo" {
        // <bdo> without dir: spec says unicode-bidi: isolate-override regardless
        hints.push(("unicode-bidi".to_string(), "isolate-override".to_string()));
    } else if tag == "bdi" {
        // <bdi> without dir: spec says unicode-bidi: isolate (implicit dir=auto isolation)
        hints.push(("unicode-bidi".to_string(), "isolate".to_string()));
    }

    hints
}

fn elem_attr(elem: &zero_dom::ElementData, name: &str) -> Option<String> {
    elem.get_attribute(name)
}

fn normalize_html_color(value: &str) -> String {
    value.trim().to_string()
}

/// 将 `<font face>` 属性值转为 CSS font-family 值：逗号分隔的字体名，含非标识符字符
///（空格等）的名字加引号。
fn font_family_from_face(face: &str) -> String {
    face.split(',')
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .map(|f| {
            let needs_quote = f.chars().any(|c| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'));
            if needs_quote {
                // 去掉既有引号后重新加，避免双引号
                let inner = f.trim_matches(|c| c == '"' || c == '\'');
                format!("\"{inner}\"")
            } else {
                f.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// 将 `<font size>` 属性（HTML 七级字号 1-7，或相对 ±N）转为 em 倍数。
/// 绝对值映射自 HTML5 §10.4 的非线性刻度（基准 size 3 = 1.0em）；相对值从基准 3 解析。
fn html_font_size_to_em(size: &str) -> Option<f32> {
    let v = size.trim();
    let (sign, n_str) = if let Some(rest) = v.strip_prefix('+') {
        (1i32, rest.trim())
    } else if let Some(rest) = v.strip_prefix('-') {
        (-1i32, rest.trim())
    } else {
        (0, v)
    };
    let n: i32 = n_str.parse().ok()?;
    // 相对值 ±N 解析为绝对级（从基准 3），并钳到 1..=7。
    let abs = if sign != 0 {
        (3 + sign * n).clamp(1, 7)
    } else if (1..=7).contains(&n) {
        n
    } else {
        return None;
    };
    let em = match abs {
        1 => 0.63,
        2 => 0.82,
        3 => 1.0,
        4 => 1.13,
        5 => 1.5,
        6 => 2.0,
        _ => 3.0, // 7
    };
    Some(em)
}

// https://html.spec.whatwg.org/multipage/rendering.html#presentational-hints
fn parse_html_px(value: &str) -> Option<f32> {
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    if let Ok(n) = v.parse::<f32>() {
        return n.is_finite().then_some(n);
    }
    v.strip_suffix("px")
        .and_then(|n| n.parse::<f32>().ok())
        .filter(|n| n.is_finite())
}

/// WHATWG HTML rendering §「maps to the dimension property」维值解析：左裁 ASCII
/// 空白 → 前导 ASCII 数字段（必非空——`.`/`-`/`+` 起始一律非法）→ 可选 `.` 小数段
///（`.` 后无数字也消费：`200.` 与 `200.%` 同落 200）→ 紧贴 `%` 即百分比（空格相隔
/// 算 px 尾缀：`200 %` → 200px）→ 其余尾缀一律丢弃（`200in` → 200px、`20.25e2` →
/// 20.25px——指数形不是数字语法）。
/// https://html.spec.whatwg.org/multipage/rendering.html#maps-to-the-dimension-property
pub fn parse_html_dimension(value: &str) -> Option<(f64, bool)> {
    let b = value.as_bytes();
    let mut i = 0;
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    let start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == start {
        return None;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    }
    let num = std::str::from_utf8(&b[start..i]).ok()?.parse::<f64>().ok()?;
    Some((num, i < b.len() && b[i] == b'%'))
}

fn format_dimension_attr(v: f64, pct: bool) -> String {
    format!("{}{}", v, if pct { "%" } else { "px" })
}

/// HTML width/height 类属性 → CSS 长度声明（keep-zero 面：0 值合法——img/embed/
/// video/iframe/col/tr/hr 等）。
fn html_length_attr(value: &str) -> Option<String> {
    let (v, pct) = parse_html_dimension(value)?;
    Some(format_dimension_attr(v, pct))
}

/// 同 [`html_length_attr`]，0 值（px/%）非法——table width、td/th width/height 的
///「ignoring zero」映射面（zero 值回落元素默认，零值形态期望为缺省值非 0px/0%）。
fn html_length_attr_ignoring_zero(value: &str) -> Option<String> {
    let (v, pct) = parse_html_dimension(value)?;
    (v != 0.0).then(|| format_dimension_attr(v, pct))
}

/// hspace/vspace → margin 提示（dimension 语义 keep-zero；R1710 defer 解除——
/// wpt dimension-attributes 页 10 行 340 子测计分面，layout 影响经全量腿 A/B 复核）。
fn push_hvspace_hints(elem: &zero_dom::ElementData, hints: &mut Vec<(String, String)>) {
    for (attr, p1, p2) in [
        ("hspace", "margin-left", "margin-right"),
        ("vspace", "margin-top", "margin-bottom"),
    ] {
        if let Some(v) = elem_attr(elem, attr).and_then(|v| html_length_attr(&v)) {
            hints.push((p1.to_string(), v.clone()));
            hints.push((p2.to_string(), v));
        }
    }
}

fn table_border_width_attr(elem: &zero_dom::ElementData) -> u32 {
    match elem_attr(elem, "border") {
        None => 0,
        Some(v) if v.trim().is_empty() => 1,
        Some(v) => v.trim().parse::<u32>().unwrap_or(1),
    }
}

fn table_border_width_attr_from_doc(doc: &Document, table_id: NodeId) -> u32 {
    doc.get(table_id)
        .and_then(|n| match &n.kind {
            NodeKind::Element(e) => Some(table_border_width_attr(e)),
            _ => None,
        })
        .unwrap_or(0)
}

fn parent_tr_bgcolor(doc: &Document, element: NodeId) -> Option<String> {
    let parent = doc.parent_node(element)?;
    let n = doc.get(parent)?;
    let NodeKind::Element(tr) = &n.kind else {
        return None;
    };
    if !tr.local_name().eq_ignore_ascii_case("tr") {
        return None;
    }
    elem_attr(tr, "bgcolor").map(|bg| normalize_html_color(&bg))
}

/// R1715：取父 `<tr valign>` 属性（行级 valign 传播到单元格，≡ parent_tr_bgcolor 模式）。
fn parent_tr_valign(doc: &Document, element: NodeId) -> Option<String> {
    let parent = doc.parent_node(element)?;
    let n = doc.get(parent)?;
    let NodeKind::Element(tr) = &n.kind else {
        return None;
    };
    if !tr.local_name().eq_ignore_ascii_case("tr") {
        return None;
    }
    elem_attr(tr, "valign")
}

fn ancestor_table(doc: &Document, mut node: NodeId) -> Option<NodeId> {
    loop {
        if let Some(n) = doc.get(node)
            && let NodeKind::Element(e) = &n.kind
            && e.local_name().eq_ignore_ascii_case("table")
        {
            return Some(node);
        }
        node = doc.parent_node(node)?;
    }
}

fn html_align_to_text_align(align: &str) -> Option<String> {
    match align.trim().to_ascii_lowercase().as_str() {
        "left" => Some("left".to_string()),
        "center" | "middle" => Some("center".to_string()),
        "right" => Some("right".to_string()),
        _ => None,
    }
}

fn html_align_to_vertical_align(align: &str) -> Option<String> {
    match align.trim().to_ascii_lowercase().as_str() {
        "top" => Some("top".to_string()),
        "middle" | "center" => Some("middle".to_string()),
        "bottom" => Some("bottom".to_string()),
        _ => None,
    }
}

/// R1715：HTML4 `valign` 属性值 → CSS vertical-align（CSS2 App D 表现提示）。
/// chromium UA `<td/th/tr valign>` 传播到单元格：top/middle/bottom/baseline +
/// 同义词 center(=middle)/texttop(=text-top)/textbottom(=text-bottom)。
/// 非法值返回 None（忽略，回落到 td/th 默认）。注意与 `html_align_to_vertical_align`
/// 区别：后者映射 `<img align>`（align 取 top/middle/bottom 表垂直），本函数映射
/// `valign` 专用属性（语义独立，多 baseline/text-top/text-bottom 值）。
fn html_valign_to_vertical_align(valign: &str) -> Option<String> {
    match valign.trim().to_ascii_lowercase().as_str() {
        "top" => Some("top".to_string()),
        "middle" | "center" => Some("middle".to_string()),
        "bottom" => Some("bottom".to_string()),
        "baseline" => Some("baseline".to_string()),
        "texttop" => Some("text-top".to_string()),
        "textbottom" => Some("text-bottom".to_string()),
        _ => None,
    }
}

/// R1700：HTML4 `<ol/li type>` 序数属性值 → CSS list-style-type 关键字（CSS2 App D）。
/// 1/a/A/i/I → decimal/lower-alpha/upper-alpha/lower-roman/upper-roman。
/// 注意：type 大小写敏感（`a` vs `A` 是不同 list-style-type），故不 to_lowercase。
fn html_ordinal_list_type(attr: &str) -> Option<&'static str> {
    match attr.trim() {
        "1" => Some("decimal"),
        "a" => Some("lower-alpha"),
        "A" => Some("upper-alpha"),
        "i" => Some("lower-roman"),
        "I" => Some("upper-roman"),
        _ => None,
    }
}

/// 刀k457：HTML4 `<ul/li type>` 标记属性值 → CSS list-style-type 关键字。规范表现
/// 提示选择器带 `i` 标记（html.spec rendering.html#preshints `ul[type=disc i]`）——
/// ASCII 大小写不敏感；none 形补齐（R1700 旧函数缺）。非法值返回 None（忽略）。
fn html_marker_list_type(attr: &str) -> Option<&'static str> {
    match attr.trim().to_ascii_lowercase().as_str() {
        "none" => Some("none"),
        "disc" => Some("disc"),
        "circle" => Some("circle"),
        "square" => Some("square"),
        _ => None,
    }
}

/// 刀k457：ol start/li value 属性前导有符号整数解析（html.spec 无符号/有符号整数
/// 属性通用词法——左裁空白＋可选符号＋ASCII 数字段，尾缀丢弃；语料 `10xyz`/
/// `10e10` 枚举形同前导整数）。无数字段返回 None（属性不映射）。
fn html_signed_int_prefix(attr: &str) -> Option<i64> {
    let s = attr.trim();
    let (sign, digits) = match s.strip_prefix('-') {
        Some(rest) => (-1i64, rest),
        None => (1i64, s.strip_prefix('+').unwrap_or(s)),
    };
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    if end == 0 {
        return None;
    }
    digits[..end].parse::<i64>().ok().map(|v| sign * v)
}

fn html_body_link_color(doc: &Document) -> Option<String> {
    doc.get_elements_by_tag_name("body")
        .into_iter()
        .next()
        .and_then(|body| doc.get_attribute(body, "link"))
        .map(|c| normalize_html_color(&c))
}

/// k277（SVG 2 Appendix M presentation attributes）：无 typed 槽的 SVG
/// presentation 属性 → 级联胜者指定值承载表收集。var() 已替换（取 4.85 后
/// resolved_cascaded）；CSS-wide 关键字不进表（lone 关键字交主循环 keyword
/// 臂 ≈unset 既有口径）；无命中返回共享空表（零分配）。继承承接
/// FIXME(k277+) 挂账（语料无断言页）。
/// <https://drafts.fxtf.org/svg2/attendee.html#presentation-attributes>
fn collect_svg_presentation_decls(resolved: &HashMap<String, String>) -> CustomProperties {
    const SVG_PRESENTATION_PROPS: [&str; 20] = [
        "alignment-baseline",
        "baseline-shift",
        "color-interpolation-filters",
        "dominant-baseline",
        "fill-opacity",
        "fill-rule",
        "flood-color",
        "flood-opacity",
        "glyph-orientation-vertical",
        "kerning",
        "lighting-color",
        "stop-color",
        "stop-opacity",
        "stroke-dasharray",
        "stroke-dashoffset",
        "stroke-linecap",
        "stroke-linejoin",
        "stroke-miterlimit",
        "stroke-opacity",
        "text-anchor",
    ];
    let mut table = std::collections::HashMap::new();
    for name in SVG_PRESENTATION_PROPS {
        if let Some(v) = resolved.get(name) {
            let v = v.trim();
            if v.is_empty() {
                continue;
            }
            let lower = v.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "inherit" | "initial" | "unset" | "revert" | "revert-layer"
            ) {
                continue;
            }
            table.insert(name.to_string(), v.to_string());
        }
    }
    if table.is_empty() {
        return ComputedStyle::empty_custom_properties();
    }
    std::sync::Arc::new(table)
}

fn parse_inline_style(style_attr: &str) -> Vec<(String, String, bool)> {
    let mut declarations = Vec::new();
    // k564 css-syntax-3 §comments：注释在标准属性值/属性名上剥离（`/* c */ overflow`
    // 属性名污染、注释内 `;` 假边界 R4441 vlr-017），但自定义属性值是任意
    // token 流，内部注释必须保留（css-variables-1 §2——serialize-consecutive-
    // tokens.html `--result: a/* comment */b` 读回原注释；var() 替换边界的
    // 注释由 computed::resolve_var 按 token 边界规则处置）。
    // 顶层分号 split 本身字符串/注释感知（§split_top_level_semicolons），故
    // 改为先拆段、再按属性分臂剥注释。
    // <https://drafts.csswg.org/css-syntax-3/#comments>
    for raw_decl in zero_css_parser::parser::split_top_level_semicolons(style_attr) {
        let decl = raw_decl.trim();
        if decl.is_empty() {
            continue;
        }
        // 找注释/字符串外的首个冒号（注释内冒号不参与属性分割）。
        let Some(colon_pos) = find_inline_decl_colon(decl) else {
            continue;
        };
        // 属性名：先剥注释再归一（`/* c */ --x` / `/* c */ color`）。
        let raw_slice = &decl[..colon_pos];
        let name_clean = zero_css_parser::parser::strip_css_comments(raw_slice);
        let raw_name = name_clean.trim();
        if raw_name.starts_with("--") && raw_name.contains(char::is_whitespace) {
            continue;
        }
        let property = if raw_name == "--" {
            continue;
        } else if raw_name.starts_with("--") {
            raw_name.to_string()
        } else {
            raw_name.to_lowercase()
        };
        let raw_value = &decl[colon_pos + 1..];
        let mut value = if property.starts_with("--") {
            raw_value.trim().to_string()
        } else {
            zero_css_parser::parser::strip_css_comments(raw_value)
                .trim()
                .to_string()
        };
        // k288：custom property 空值声明合法（值文法 `<declaration-value>?`
        //——「Empty universal custom property」判例 `--x:;` 落表，var()
        // 代入后接续 token 解析）；标准属性空值声明非法维持丢弃。
        // k295：空值/纯空白值（首尾 trim 后空）的计算值＝单个空格
        //（css-variables-1 §2 序列化形，WPT variable-definition「white
        // space value」「can overwrite with no value」判例期望 " "）——键
        // 在表＝空值实值，与 guaranteed-invalid（除名缺席）恒可区分；替换
        // 视图内 " " 与 "" token 等价（var() 消费端零漂，var-reference
        // 「Empty universal」判例代入空值不断 fallback）。
        // FIXME(k295+): sheet 通道（consume_declaration 延迟空白）空值
        // 落 '' 同步单空格化未做——语料未观测，挂账。
        // <https://drafts.csswg.org/css-variables-1/#syntax>
        if property.is_empty() {
            continue;
        }
        if value.is_empty() {
            if property.starts_with("--") {
                value.push(' ');
            } else {
                continue;
            }
        }
        // 检查 !important
        let important = if let Some(bang_pos) = value.rfind("!important") {
            value = value[..bang_pos].trim().to_string();
            true
        } else if let Some(bang_pos) = value.rfind("! important") {
            value = value[..bang_pos].trim().to_string();
            true
        } else {
            false
        };
        declarations.push((property, value, important));
    }
    declarations
}

/// inline style 声明段首个注释/字符串外冒号（`find_inline_decl_colon` 仅本
/// 文件 parse_inline_style 用；与 split_top_level_semicolons 同词法观）。
fn find_inline_decl_colon(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut quote = 0u8;
    while i < bytes.len() {
        let c = bytes[i];
        if quote != 0 {
            if c == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if c == quote {
                quote = 0;
            }
            i += 1;
            continue;
        }
        if c == b'"' || c == b'\'' {
            quote = c;
            i += 1;
            continue;
        }
        if c == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if c == b':' {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// 从级联值中收集自定义属性（继承父元素 + 当前元素自身声明覆盖）。
///
/// 自定义属性是继承属性：先继承父元素（`inherited`），再用当前元素自身级联声明覆盖
///（自身优先）。值中的 var() 引用**不在收集期预解析**——[`computed::resolve_var`] 在
/// 使用点（常规属性解析时）做完全传递解析 + 环检测，使用元素自身的 custom_properties
/// 上下文（更正确：子元素可覆盖被引用的变量）。旧实现的收集期迭代预解析在 var() 环引用
/// 下指数膨胀 → 6GB OOM（driving: WPT variable-declaration-48/49），已移除。
/// k153：typed `<length>` 绑定值计算值解算（css-mixins-1 §mixin-arguments
/// 「computed values of the arguments are substituted」——m8/m15）。
/// plain token 先行、calc()/math 形回落 parse_calc（custom_function
/// `typed_component` Length 臂同式）；`font_px`＝应用元素级联 font-size
/// 胜者（em/rem/% 相对该值）。None＝typed 强制失败（guaranteed-invalid
/// ——调用方删键＝不绑定语义，m9 同构）。
/// <https://drafts.csswg.org/css-mixins-1/#mixin-arguments>
fn typed_length_px(text: &str, font_px: f64) -> Option<String> {
    let expr = match zero_css_parser::values::parse_length(text) {
        Some(lv) => zero_css_parser::values::CalcExpr::Length(lv),
        None => zero_css_parser::values::parse_calc(text)?,
    };
    let ctx = zero_css_parser::values::CalcContext {
        font_size: Some(font_px),
        root_font_size: Some(font_px),
        ..zero_css_parser::values::CalcContext::default()
    };
    let px = zero_css_parser::values::eval_calc_with_context(&expr, &ctx)?;
    Some(format!("{px}px"))
}

/// k153/k248 共用：应用元素自身计算 font-size（px）窄解——级联 font-size
/// 胜者：Px 直取；em/% 相对**父 font-size**（font-size 自身 em/% 语义＝父基，
/// resolve_computed_style_with_container font-size 臂同式）；rem 根基；他单位
/// 走 resolve_length 父基；var/函数形未解（4.5 在后）回落根 font——窄域记档
/// FIXME(k153+): font-size: var(...) 等未解形。k287：声明缺省＝继承父计算
/// font（css-fonts-4 §font-size inherited 语义——嵌套深度根 font 回落＝错
/// 基；registered <length> 声明元素 em/lh 绝对化非环域按父 font）。mixin
/// 参数绑定（k153 zwmt 站）与 registered custom property typed 求值（k248
/// 站）共消费。
fn own_font_size_px(
    cascaded: &HashMap<String, String>,
    parent_style: Option<&ComputedStyle>,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
) -> f64 {
    let parent_font_px = parent_style
        .map(|ps| match &ps.font_size {
            zero_css_parser::values::LengthValue::Px(v) => *v,
            _ => computed::ROOT_FONT_SIZE,
        })
        .unwrap_or(computed::ROOT_FONT_SIZE);
    let resolved = cascaded.get("font-size").and_then(|raw| {
        let raw = raw.trim();
        if raw.is_empty() || raw.to_ascii_lowercase().contains("var(") {
            return None;
        }
        match zero_css_parser::values::parse_length(raw)? {
            zero_css_parser::values::LengthValue::Px(v) => Some(v),
            zero_css_parser::values::LengthValue::Em(v) => Some(v * parent_font_px),
            zero_css_parser::values::LengthValue::Percentage(v) => Some(v / 100.0 * parent_font_px),
            zero_css_parser::values::LengthValue::Rem(v) => Some(v * computed::ROOT_FONT_SIZE),
            other => Some(computed::resolve_length(
                &other,
                parent_font_px,
                viewport_width,
                viewport_height,
            )),
        }
    });
    match cascaded.get("font-size") {
        Some(_) => resolved.unwrap_or(computed::ROOT_FONT_SIZE),
        None => parent_font_px,
    }
}

/// k248：registered custom property typed `<length>` 求值（css-properties-
/// values-api computed value steps：syntax 分量类型化）。数值/单位形走
/// [`computed::resolve_length`]（与标准属性消费端同分辨率语义——em/rem/vw
/// 及 ex/ic 等字体相对单位同引擎度量，消费端零漂移）；calc 形走 parse_calc
/// ＋字体/视口上下文求值（rem＝根 font 基、percentage 无 basis → None）。
/// k292：注册属性 IACVT inherit 兜底源（css-properties-values-api-1 §2.4
/// 「invalid at computed-value time」× css-variables-2
/// <https://drafts.csswg.org/css-variables-2/#invalid-at-computed-value-time>）：
/// 声明值分型失败/替换失败时 `inherits: true` 的计算值取**父表计算态值**
///（gather 步骤 3 initial 兜底保证注册键恒在——无空链；IACVT 链按父元素
/// compute 期本规则已消解归纳同基）；`inherits: false` → None（调用方回落
/// initial 兜底既有臂，registered-property-cssom「banana→0px」判例）。
fn iacvt_inherited_value<'a>(
    parent_style: Option<&'a ComputedStyle>,
    name: &str,
    inherits: bool,
) -> Option<&'a String> {
    if !inherits {
        return None;
    }
    parent_style.and_then(|ps| ps.custom_properties.get(name))
}

/// k248：registered custom property typed `<length>` 求值（css-properties-
/// values-api computed value steps：syntax 分量类型化）。数值/单位形走
/// [`computed::resolve_length`]（与标准属性消费端同分辨率语义——em/rem/vw
/// 及 ex/ic 等字体相对单位同引擎度量，消费端零漂移）；calc 形走 parse_calc
/// ＋字体/视口上下文求值（rem＝根 font 基、percentage 无 basis → None）。
/// k287：lh 基＝调用方传入的元素 used line-height（css-values-4 #lh——
/// registered-property-computation `10lh` @ `line-height: 20px` → `200px`
/// 判例；None 缺省回落通用 1.2em 近似臂）。首字节门拒关键字/函数残形
///（auto/thin 等 `<length>` 语法外形）。返回 None＝不合 `<length>` 语法 →
/// 调用方删键回落（guaranteed-invalid）。
fn typed_registered_length_px(
    text: &str,
    font_px: f64,
    line_height_px: Option<f64>,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
) -> Option<String> {
    let trimmed = text.trim();
    let first = trimmed.as_bytes().first()?;
    let number_form = first.is_ascii_digit() || *first == b'+' || *first == b'-' || *first == b'.';
    if !number_form && !trimmed.to_ascii_lowercase().starts_with("calc(") {
        return None;
    }
    if let Some(lv) = zero_css_parser::values::parse_length(trimmed) {
        if matches!(lv, zero_css_parser::values::LengthValue::Percentage(_)) {
            // `<length>` 语法不含 percentage（<length-percentage> 才含）。
            return None;
        }
        // k287：lh 基优先（used line-height 判例），其余单位通用臂。
        let px = match (&lv, line_height_px) {
            (zero_css_parser::values::LengthValue::Lh(mul), Some(lh)) => mul * lh,
            _ => computed::resolve_length(&lv, font_px, viewport_width, viewport_height),
        };
        return Some(format!("{px}px"));
    }
    let expr = zero_css_parser::values::parse_calc(trimmed)?;
    let ctx = zero_css_parser::values::CalcContext {
        font_size: Some(font_px),
        root_font_size: Some(computed::ROOT_FONT_SIZE),
        viewport_width,
        viewport_height,
        ..zero_css_parser::values::CalcContext::default()
    };
    let px = zero_css_parser::values::eval_calc_with_context(&expr, &ctx)?;
    Some(format!("{px}px"))
}

/// k287：元素 used line-height（px）——typed 站 lh 单位基（css-values-4
/// #lh：1lh = 元素自身 used line-height）。级联 line-height 声明优先（px
/// 直用、em/percentage/number @ 自身 font）；缺省继承父计算态（父 px 直用、
/// 父 number 形 @ 本元素 font 重乘——css-fonts-4 number 继承语义）；normal
/// /var 残形/未解形 → None（调用方回落通用 1.2em 近似臂）。
fn own_line_height_px(
    cascaded: &std::collections::HashMap<String, String>,
    parent_style: Option<&ComputedStyle>,
    font_px: f64,
) -> Option<f64> {
    if let Some(raw) = cascaded.get("line-height") {
        if raw.to_ascii_lowercase().contains("var(") {
            return None;
        }
        return match crate::property::parse::parse_line_height_with_font(raw.trim(), Some(font_px)) {
            Some(LineHeightValue::Length(LengthValue::Px(v))) => Some(v),
            Some(LineHeightValue::Length(LengthValue::Em(v))) => Some(v * font_px),
            Some(LineHeightValue::Length(LengthValue::Percentage(v))) => Some(v * font_px / 100.0),
            Some(LineHeightValue::Number(n)) => Some(n * font_px),
            _ => None,
        };
    }
    match parent_style.map(|ps| &ps.line_height) {
        Some(LineHeightValue::Length(LengthValue::Px(v))) => Some(*v),
        Some(LineHeightValue::Number(n)) => Some(n * font_px),
        _ => None,
    }
}

/// k263：注册属性 calc 形 font 相对单位 typed 求值（css-properties-values-api-1
/// §2.7.1 环臂/自身基共用核）——metric ctx 同 font_slot_calc_context Ahem
/// 口径（ex/cap 0.8×、ch/ic 1.0×——resolve_length 默认度量产 0 的缺口收口），
/// rem＝根 font 基（typed_registered_length_px 同式），font 基由调用方按
/// §2.7.1 判定传入（font-* 槽 var() 引用＝父基，否则元素自身基）。返回
/// None＝不可解 → 调用方保 raw。
fn typed_registered_calc_font_unit_px(
    text: &str,
    basis_font_px: f64,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
) -> Option<String> {
    let trimmed = text.trim();
    let expr = zero_css_parser::values::parse_calc(trimmed)?;
    let mut ctx = crate::property::parse::font_slot_calc_context(basis_font_px);
    ctx.root_font_size = Some(computed::ROOT_FONT_SIZE);
    ctx.viewport_width = viewport_width;
    ctx.viewport_height = viewport_height;
    let px = zero_css_parser::values::eval_calc_with_context(&expr, &ctx)?;
    px.is_finite().then_some(format!("{px}px"))
}

/// k263：注册属性数值 syntax（<number>/<integer>/<angle>/<percentage>）calc
/// 形 typed 求值（css-properties-values-api-1 §2.4：计算值期按 syntax 分量
/// 类型化）。求值器＝font-* 槽站同源（eval_font_slot_math_number/
/// percentage/angle_deg——font 相对实参按调用方传入的 §2.7.1 基准解析）；
/// <integer> 计算值非整数四舍五入（css-values-4 §10.5 <integer> 位 round
/// 口径，同 parse_font_feature_settings 整数位）。
/// FIXME(k263+): rem/rlh 实参基准未定域挂账（tentative 语料无 r- 形）。
fn typed_registered_numeric_value(text: &str, syntax: &str, basis_font_px: f64) -> Option<String> {
    let trimmed = text.trim();
    match syntax {
        "<number>" => {
            let v = crate::property::apply::eval_font_slot_math_number(trimmed, basis_font_px, None)?;
            Some(format!("{v}"))
        }
        "<integer>" => {
            let v = crate::property::apply::eval_font_slot_math_number(trimmed, basis_font_px, None)?;
            Some(format!("{}", v.round() as i64))
        }
        "<percentage>" => {
            let v = crate::property::apply::eval_font_slot_math_percentage(trimmed, basis_font_px)?;
            Some(format!("{v}%"))
        }
        "<angle>" => {
            let deg = crate::property::apply::eval_font_slot_math_angle_deg(trimmed, basis_font_px)?;
            Some(format!("{deg}deg"))
        }
        _ => None,
    }
}

/// k263：值文本是否含 font 相对单位 token（em/ex/cap/ch/ic——css-values-4
/// §5.1.1 font-relative lengths；lh/rlh 族不入列——环信号域由
/// [`computed::contains_lh_rlh_unit`] 前置守卫）。词边界扫描同
/// contains_lh_rlh_unit 口径：单位前须紧邻数字/小数点（`1em`/`atan2(1em,·)`
/// 命中；`2rem` 的 em 前邻 `r` 非数字不命中——rem 非环单位），数段起点前须
/// 非字母数字（整 ident 不命中），单位后须非 ident 续字。入参须已小写化。
fn contains_font_relative_unit(value_lower: &str) -> bool {
    contains_word_boundary_units(value_lower, &["em", "ex", "cap", "ch", "ic"])
}

/// k287：词边界单位扫描共用核（contains_font_relative_unit 与 rem 门同式
/// 去重）。单位前须紧邻数字/小数点（数段起点前须非字母数字——整 ident 不
/// 命中），单位后须非 ident 续字。入参须已小写化。
fn contains_word_boundary_units(value_lower: &str, units: &[&str]) -> bool {
    let bytes = value_lower.as_bytes();
    for unit in units {
        let mut from = 0usize;
        while let Some(rel) = value_lower[from..].find(unit) {
            let start = from + rel;
            let end = start + unit.len();
            let prev = if start > 0 { bytes[start - 1] } else { b' ' };
            if prev.is_ascii_digit() || prev == b'.' {
                let mut num_start = start;
                while num_start > 0 && (bytes[num_start - 1].is_ascii_digit() || bytes[num_start - 1] == b'.') {
                    num_start -= 1;
                }
                let prev_ok = num_start == 0 || !bytes[num_start - 1].is_ascii_alphanumeric();
                let rest = &value_lower[end..];
                let next_ok = rest.is_empty() || rest.starts_with(|c: char| !(c.is_ascii_alphanumeric() || c == '-'));
                if prev_ok && next_ok {
                    return true;
                }
            }
            from = end;
        }
    }
    false
}

/// k287：值文本是否含词边界 rem 单位（根元素 font-size 槽环门——rem 根基
/// 独立于非根 font-size 槽，仅根元素自引成环，§2.7.1）。入参须已小写化。
fn contains_rem_unit(value_lower: &str) -> bool {
    contains_word_boundary_units(value_lower, &["rem"])
}

/// k263：本元素 font-* 槽（`font` 简写与 `font-` 前缀属性）级联声明是否
/// var() 引用给定自订属性（css-properties-values-api-1 §2.7.1 环判定的
/// 消费半边——font-size/font-weight 等槽引用注册 font 相对单位属性即连边
/// 闭环，tentative 页「uses parent <unit>」判例基）。名边界核对（`--x` ≠
/// `--x2` 前缀撞名——var( 名后须达值尾/右括号/逗号/空白，fallback 形同名
/// 命中）。FIXME(k263+): `var( --x )` 空格形与转义名不识别（tentative 语
/// 料紧凑形；替换器同域时对齐）。
fn font_slot_references_var(cascaded: &HashMap<String, String>, name: &str) -> bool {
    let needle = format!("var({name}");
    for (p, v) in cascaded {
        if p != "font" && !p.starts_with("font-") {
            continue;
        }
        let mut from = 0usize;
        while let Some(rel) = v[from..].find(&needle) {
            let after = from + rel + needle.len();
            let rest = &v[after..];
            if rest.is_empty()
                || rest.starts_with(')')
                || rest.starts_with(',')
                || rest.starts_with(|c: char| c.is_whitespace())
            {
                return true;
            }
            from = after;
        }
    }
    false
}

/// k287：line-height 槽级联声明 var() 引用探测（font_slot_references_var
/// 对应物——lh/rlh 环域消费半边，k287 typed 站分路域）。名边界核对同域
///（`--x` ≠ `--x2` 前缀撞名）。FIXME: `var( --x )` 空格形与转义名不识别
///（font_slot_references_var 同域）。
fn line_height_slot_references_var(cascaded: &HashMap<String, String>, name: &str) -> bool {
    let needle = format!("var({name}");
    let Some(v) = cascaded.get("line-height") else {
        return false;
    };
    let mut from = 0usize;
    while let Some(rel) = v[from..].find(&needle) {
        let after = from + rel + needle.len();
        let rest = &v[after..];
        if rest.is_empty()
            || rest.starts_with(')')
            || rest.starts_with(',')
            || rest.starts_with(|c: char| c.is_whitespace())
        {
            return true;
        }
        from = after;
    }
    false
}

/// k287：值文本 var() 实参名提取（k287 环站种子/链展开——紧凑 `var(--name`
/// 形；词边界核对：名后须达值尾或非 ident 续字，fallback 形同名命中）。
/// 种子用途属保守超集：未消费 fallback 名多提不误裁（环站门在槽代入终形）。
/// FIXME: `var( --x )` 空格形不识别（font_slot_references_var 同域）。
fn var_reference_names(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut from = 0usize;
    while let Some(rel) = text[from..].find("var(--") {
        let after = from + rel + 6;
        let rest = &text[after..];
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(rest.len());
        if end > 0 {
            names.push(format!("--{}", &rest[..end]));
        }
        from = after;
    }
    names
}

/// k287：var() 调用剥除（链单位内容传播——fallback 未消费形不参与单位判
/// 定：`var(--x, 3em)` 剥除后 fallback 单位不入判）。括号配对深度扫描；
/// 未配对残形剥至值尾（保守——单位内容不增判）。
fn strip_var_calls(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut idx = 0usize;
    while let Some(rel) = text[idx..].find("var(") {
        let start = idx + rel;
        out.push_str(&text[idx..start]);
        let open = start + 3;
        let mut depth = 1usize;
        let mut end = open + 1;
        while end < text.len() && depth > 0 {
            match text.as_bytes()[end] {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            end += 1;
        }
        idx = end;
    }
    out.push_str(&text[idx..]);
    out
}

/// k287：§2.7.1 传递环链走查——从槽 var() 引用种子沿 raw 表引用关系 BFS
///（visited 环安全；深度 64 键顶——病态深链保守放弃，超出键不展开），
/// 逆序自底向上传播两位：单位内容位（var() 剥除后本键单位＋子键传播位）
/// 与成员亲和位（自身成员或后代达成员）。返回 (members, bridges)：
/// 成员＝注册 `<length>`＋plain 形（无 calc——k263 typed 站已父基裁定离场）
/// ＋单位内容命中槽环判据；桥＝可达成员的非成员键（值依赖被裁成员 →
/// guaranteed-invalid）。两表均 discovery 序。
fn walk_relative_unit_cycle(
    table: &HashMap<String, String>,
    registered: &HashMap<String, RegisteredProperty>,
    seeds: &[String],
    unit_pred: impl Fn(&str) -> bool,
) -> (Vec<String>, Vec<String>) {
    const MAX_CHAIN_KEYS: usize = 64;
    let mut discovery: Vec<String> = Vec::new();
    let mut children: HashMap<String, Vec<String>> = HashMap::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut queue: std::collections::VecDeque<String> = seeds.iter().cloned().collect();
    while let Some(name) = queue.pop_front() {
        if !seen.insert(name.clone()) {
            continue;
        }
        if discovery.len() >= MAX_CHAIN_KEYS {
            break;
        }
        let Some(raw) = table.get(&name) else {
            continue;
        };
        discovery.push(name.clone());
        let kids: Vec<String> = var_reference_names(raw)
            .into_iter()
            .filter(|r| table.contains_key(r))
            .collect();
        for r in &kids {
            queue.push_back(r.clone());
        }
        children.insert(name, kids);
    }
    let mut unit_content: HashMap<String, bool> = HashMap::new();
    for name in discovery.iter().rev() {
        let raw = &table[name];
        let own = unit_pred(&strip_var_calls(&raw.to_ascii_lowercase()));
        let thru = children[name]
            .iter()
            .any(|c| unit_content.get(c).copied().unwrap_or(false));
        unit_content.insert(name.clone(), own || thru);
    }
    let members: Vec<String> = discovery
        .iter()
        .filter(|n| {
            matches!(registered.get(*n), Some(reg) if reg.syntax.as_deref() == Some("<length>"))
                && !table[*n].to_ascii_lowercase().contains("calc(")
                && unit_content.get(*n).copied().unwrap_or(false)
        })
        .cloned()
        .collect();
    let member_set: std::collections::HashSet<&String> = members.iter().collect();
    let mut reach_member: HashMap<String, bool> = HashMap::new();
    for name in discovery.iter().rev() {
        let r = member_set.contains(name)
            || children[name]
                .iter()
                .any(|c| reach_member.get(c).copied().unwrap_or(false));
        reach_member.insert(name.clone(), r);
    }
    let bridges: Vec<String> = discovery
        .iter()
        .filter(|n| !member_set.contains(*n) && reach_member.get(*n).copied().unwrap_or(false))
        .cloned()
        .collect();
    (members, bridges)
}

/// 值文本是否含 ident 边界的 `inherit(` 调用（写门/替换站快门——大小写不
/// 敏感contains，精度裁决在 [`inherit_call_spans`]）。
pub(crate) fn contains_inherit_call(value: &str) -> bool {
    // OPTIMIZATION: 无分配 ASCII 大小写不敏感字节扫描（旧实现每值 to_ascii_lowercase 分配）。
    const NEEDLE: &[u8] = b"inherit(";
    value.len() >= NEEDLE.len()
        && value
            .as_bytes()
            .windows(NEEDLE.len())
            .any(|w| w.eq_ignore_ascii_case(NEEDLE))
}

/// `inherit(` 调用实参跨度（css-values-5 §inherit-notation 扫描核）。产出
/// (调用起点, 实参内容起点, 闭合右括号位, 闭合右括号后一字节) 表——引号
/// 字面内函数名不识别、实参内嵌套括号/引号状态感知（状态机口径同
/// random-item 写门）；任一调用未闭合 → None（整值原样交既有通道）。
/// <https://drafts.csswg.org/css-values-5/#inherit-notation>
pub(crate) fn inherit_call_spans(lower: &str) -> Option<Vec<(usize, usize, usize, usize)>> {
    let needle = b"inherit(";
    let bytes = lower.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0usize;
    let mut in_string: Option<u8> = None;
    let mut escaped = false;
    while i < bytes.len() {
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        let b = bytes[i];
        if let Some(q) = in_string {
            if b == b'\\' {
                escaped = true;
            } else if b == q {
                in_string = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            in_string = Some(b);
            i += 1;
            continue;
        }
        if i + needle.len() > bytes.len() || bytes[i..i + needle.len()] != needle[..] {
            i += 1;
            continue;
        }
        // ident 边界：前随 ident 字母属更长 ident（`no-inherit(`、`myinherit(`）。
        if i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'-' || bytes[i - 1] == b'_') {
            i += 1;
            continue;
        }
        let args_start = i + needle.len();
        // 括号配平扫描（引号感知）。
        let mut depth = 1i32;
        let mut j = args_start;
        while j < bytes.len() {
            if escaped {
                escaped = false;
                j += 1;
                continue;
            }
            let bj = bytes[j];
            if let Some(q) = in_string {
                if bj == b'\\' {
                    escaped = true;
                } else if bj == q {
                    in_string = None;
                }
            } else if bj == b'"' || bj == b'\'' {
                in_string = Some(bj);
            } else if bj == b'(' {
                depth += 1;
            } else if bj == b')' {
                depth -= 1;
                if depth == 0 {
                    spans.push((i, args_start, j, j + 1));
                    i = j + 1;
                    break;
                }
            }
            j += 1;
        }
        if depth != 0 {
            return None;
        }
        continue;
    }
    Some(spans)
}

/// `var(` 调用实参跨度（css-variables-2 §funcdef-var 扫描核）。产出 (实参内容起点,
/// 闭合右括号位) 表——引号字面内函数名不识别、前随 ident 字母属更长 ident
///（`myvar(`）、实参内嵌套括号/引号状态感知（状态机口径同 [`inherit_call_spans`]）；
/// 任一调用未闭合 → None。外层调用吞并内层调用跨度，内层由消费方对实参子串
/// 复扫（[`var_call_args_valid`] 递归）。
/// <https://drafts.csswg.org/css-variables-2/#funcdef-var>
pub(crate) fn var_call_spans(lower: &str) -> Option<Vec<(usize, usize)>> {
    let needle = b"var(";
    let bytes = lower.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0usize;
    let mut in_string: Option<u8> = None;
    let mut escaped = false;
    while i < bytes.len() {
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        let b = bytes[i];
        if let Some(q) = in_string {
            if b == b'\\' {
                escaped = true;
            } else if b == q {
                in_string = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            in_string = Some(b);
            i += 1;
            continue;
        }
        if i + needle.len() > bytes.len() || bytes[i..i + needle.len()] != needle[..] {
            i += 1;
            continue;
        }
        // ident 边界：前随 ident 字母属更长 ident（`no-var(`、`myvar(`）。
        if i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'-' || bytes[i - 1] == b'_') {
            i += 1;
            continue;
        }
        let args_start = i + needle.len();
        // 括号配平扫描（引号感知）。
        let mut depth = 1i32;
        let mut j = args_start;
        while j < bytes.len() {
            if escaped {
                escaped = false;
                j += 1;
                continue;
            }
            let bj = bytes[j];
            if let Some(q) = in_string {
                if bj == b'\\' {
                    escaped = true;
                } else if bj == q {
                    in_string = None;
                }
            } else if bj == b'"' || bj == b'\'' {
                in_string = Some(bj);
            } else if bj == b'(' {
                depth += 1;
            } else if bj == b')' {
                depth -= 1;
                if depth == 0 {
                    spans.push((args_start, j));
                    i = j + 1;
                    break;
                }
            }
            j += 1;
        }
        if depth != 0 {
            return None;
        }
        continue;
    }
    Some(spans)
}

/// var() 实参文法裁决（刀 K276-VARARGS，写门消费）：css-variables-2 §funcdef-var
/// + css-values-5 §component-function-commas——name 实参自由形：
/// - 非 `{}` 包裹形：非空（`var()`/`var(, 10px)` 拒），顶层无 `,`（顶层逗号引出
///   fallback），顶层无 `{` 块（`--x {--y}` 拒——块与逗号混排须 `{}` 包裹）；
/// - `{}` 包裹形（`var({--x, --y})`）：块内容非空（`var({})` 拒），块后仅允许
///   `,fallback`（`{--x} --y` 拒）；
/// - fallback 段（首顶层逗号后）任意 declaration-value 不裁决；内嵌 var() 对
///   实参子串递归裁决。
///   <https://drafts.csswg.org/css-variables-2/#funcdef-var>
pub(crate) fn var_call_args_valid(lower: &str) -> bool {
    let Some(spans) = var_call_spans(lower) else {
        return false;
    };
    for (args_start, close_idx) in spans {
        let args = &lower[args_start..close_idx];
        if !var_call_single_args_valid(args) || !var_call_args_valid(args) {
            return false;
        }
    }
    true
}

/// 单个 var() 调用实参文法（不递归内嵌调用——递归在 [`var_call_args_valid`]）。
fn var_call_single_args_valid(args: &str) -> bool {
    let t = args.trim();
    if t.is_empty() {
        return false;
    }
    if let Some(rest) = t.strip_prefix('{') {
        // `{}` 包裹形：块内容非空，块后仅 `,fallback`。
        let Some(close_rel) = rest.find('}') else {
            return false;
        };
        if rest[..close_rel].trim().is_empty() {
            return false;
        }
        let after = rest[close_rel + 1..].trim_start();
        return after.is_empty() || after.starts_with(',');
    }
    // 非 `{}` 包裹形：首顶层逗号前为 name 段——非空且不含顶层 `{`（顶层 `}`
    // 块与裸 name 混排拒；嵌套 `(`/`[` 内的 `{` 不计——free-form 允许）。
    let bytes = t.as_bytes();
    let mut depth = 0i32;
    let mut name_end = t.len();
    for (k, &b) in bytes.iter().enumerate() {
        match b {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b'{' if depth == 0 => return false,
            b',' if depth == 0 => {
                name_end = k;
                break;
            }
            _ => {}
        }
    }
    !t[..name_end].trim().is_empty()
}

/// 实参文法裁决（写门消费）：空参（或纯空白）合法；非空首实参（顶层逗号
/// 前段）trim 后须为 custom-property-name——`--` 前缀且余部为无空白 ident
/// 字符（`inherit(!!, foo)`/`inherit(, foo)` 拒）。fallback 段任意平衡值
/// 不裁决（文法 = <custom-property-name> <fallback-value>?）。
pub(crate) fn inherit_call_args_valid(lower: &str) -> bool {
    let Some(spans) = inherit_call_spans(lower) else {
        return false;
    };
    for (_call_start, args_start, close_idx, _) in spans {
        let args = lower[args_start..close_idx].trim();
        if args.is_empty() {
            continue;
        }
        let first = args.split(',').next().unwrap_or("").trim();
        if !(first.len() > 2
            && first.starts_with("--")
            && first[2..]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        {
            return false;
        }
    }
    true
}

/// inherit(--name[, fallback]) 替换（css-values-5 §inherit-notation）：
/// 实参名查 `inherited`（＝父元素计算态 custom 表——**非**本元素合并表，
/// 元素自身同名声明不参与；css-values-5 §5.3 父级计算值语义，e2 链式
/// `--v: e2 inherit(--v)` 自引用环因此消解）。命中 → 代入父值原文；
/// 查无其名 → fallback 段原文代入；二者皆无 → Err（IACVT——调用方丢整条
/// 声明，attr() 站先例）。fallback 内嵌 inherit( 经逐轮再扫收口
///（INHERIT_SUBST_MAX_PASSES 上限防环）。空参 `inherit()` 文法合法但
/// 求值未实现——原样保留（下游 parse 失败回落默认，FIXME: 无参形读父级
/// 同属性计算值挂账）。
pub(crate) fn substitute_inherit_calls(
    value: &str,
    inherited: &std::collections::HashMap<String, String>,
) -> Result<String, ()> {
    const INHERIT_SUBST_MAX_PASSES: usize = 4;
    let mut work = value.to_string();
    for _ in 0..INHERIT_SUBST_MAX_PASSES {
        let lower = work.to_ascii_lowercase();
        let Some(spans) = inherit_call_spans(&lower) else {
            return Err(());
        };
        if spans.is_empty() {
            return Ok(work);
        }
        let mut out = String::with_capacity(work.len());
        let mut last = 0usize;
        let mut changed = false;
        for (call_start, args_start, close_idx, after) in spans {
            let args = work[args_start..close_idx].trim().to_string();
            // 空参：文法合法、求值未实现——原样保留整调用。
            if args.is_empty() {
                out.push_str(&work[last..after]);
                last = after;
                continue;
            }
            let name = args.split(',').next().unwrap_or("").trim().to_string();
            let name_ok = name.len() > 2
                && name.starts_with("--")
                && name[2..]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            let resolved = if name_ok { inherited.get(&name).cloned() } else { None };
            match resolved {
                Some(v) => {
                    out.push_str(&work[last..call_start]);
                    out.push_str(v.trim());
                    last = after;
                    changed = true;
                }
                None => {
                    let fallback = args.split_once(',').map(|(_, fb)| fb.trim().to_string());
                    match fallback.filter(|fb| !fb.is_empty()) {
                        Some(fb) => {
                            out.push_str(&work[last..call_start]);
                            out.push_str(&fb);
                            last = after;
                            changed = true;
                        }
                        // 查无其名且无 fallback → IACVT（Err）；名文法非法
                        // 同 IACVT（写面文法门已拒面，此处兜底丢声明）。
                        None => return Err(()),
                    }
                }
            }
        }
        out.push_str(&work[last..]);
        work = out;
        if !changed {
            return Ok(work);
        }
    }
    Ok(work)
}

/// 自定义属性值位的 CSS-wide 关键字归类（[`gather_custom_properties`] 步骤 2.5
/// 语义分派）。`default` 不在列（css-cascade-5 已弃用，语料无双臂消费面）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CustomPropCssWideKeyword {
    Initial,
    Inherit,
    Unset,
    Revert,
    /// 裸字面量残余（@layer 低层回退已由 cascade slow path 消解后才落 gather）。
    RevertLayer,
    /// k272：裸字面/替换产物 `revert-rule`（css-cascade-5 §7.3.6）——消费
    /// k159 旁表槽 0 规则粒度回退目标。
    RevertRule,
}

/// 值是否恰为一个 CSS-wide 关键字（剥首尾 ASCII 空白后唯一 token、ASCII 大小写
/// 不敏感），返回归一归类。css-variables-2 §defining-variables「sole non-whitespace
/// token」判定：关键字均为单 ident（无内部空白），trim+等值足以覆盖；含转义
/// ident（`\69 nitial`）等罕见形态保守不识别（保留原文＝刀前行为）。
fn css_wide_keyword_of(value: &str) -> Option<CustomPropCssWideKeyword> {
    match value.trim().to_ascii_lowercase().as_str() {
        "initial" => Some(CustomPropCssWideKeyword::Initial),
        "inherit" => Some(CustomPropCssWideKeyword::Inherit),
        "unset" => Some(CustomPropCssWideKeyword::Unset),
        "revert" => Some(CustomPropCssWideKeyword::Revert),
        "revert-layer" => Some(CustomPropCssWideKeyword::RevertLayer),
        "revert-rule" => Some(CustomPropCssWideKeyword::RevertRule),
        _ => None,
    }
}

fn gather_custom_properties(
    cascaded: &HashMap<String, String>,
    inherited: &HashMap<String, String>,
    registered: &HashMap<String, RegisteredProperty>,
    custom_revert_fallbacks: &HashMap<String, cascade::CustomKwFallback>,
) -> HashMap<String, String> {
    let mut props: HashMap<String, String> = HashMap::new();
    // 1. 继承父元素的自定义属性。`inherits: false` 的注册属性不继承——在子元素重置为
    //    初值（由步骤 3 兜底），符合 CSS Properties and Values API 语义。
    for (k, v) in inherited {
        if let Some(reg) = registered.get(k)
            && !reg.inherits
        {
            continue;
        }
        props.insert(k.clone(), v.clone());
    }
    // 2. 当前元素自身的级联声明覆盖（自身优先）。
    //    k246（css-values-5 §inherit-notation）：own 值含 inherit(--name) 调用
    //    时查 `inherited`（＝父元素计算态 custom 表——非本元素合并表，元素自
    //    身同名声明不参与，`--v: e2 inherit(--v)` 链式自引用环消解）；查无其
    //    名且无 fallback → IACVT 丢自身项（回落继承同名——attr() 站先例）。
    //    纯函数消费纯输入（inherited/own 原文），s220 缓存键语义不变。
    //    <https://drafts.csswg.org/css-values-5/#inherit-notation>
    for (k, v) in cascaded.iter().filter(|(k, _)| k.starts_with("--")) {
        if contains_inherit_call(v) {
            match substitute_inherit_calls(v, inherited) {
                Ok(sub) => props.insert(k.clone(), sub),
                Err(()) => continue,
            };
        } else {
            props.insert(k.clone(), v.clone());
        }
    }
    // 2.4 var() 依赖环检测（css-variables-1 §3.4 Cycles，k269）：合并表上以
    //    声明值内 var() 字面名引用为边，环上（自可达）属性除名＝guaranteed-
    //    invalid——消费端引用按缺席走 fallback、gCS 读回空串；fallback 不救
    //    环（三环判例全 invalid）。除名先于步骤 2.5 关键字步与步骤 3 注册
    //    initial 兜底，消费面一致按缺席处置。详注见
    //    [`computed::remove_var_cycles`]。
    //    <https://drafts.csswg.org/css-variables-1/#cycles>
    computed::remove_var_cycles(&mut props, registered);
    // 2.5 CSS-wide 关键字作为 custom property 值。css-variables-1 §2「The CSS-wide
    //    keywords can be used in custom properties, with the same meaning as in any
    //    another property」＋§2.2「using the keyword `initial` will [reset the custom
    //    property to the guaranteed-invalid value]」（guaranteed-invalid 序列化为空
    //    串，var() 按缺席处置走 fallback）；css-variables-2 §defining-variables：值
    //    经任意替换函数后「唯一非空白 token 的 CSS-wide 关键字」同等对待。语义：
    //    initial＝注册取 initial-value、未注册（或注册缺初值）→ 除名
    //    （guaranteed-invalid）；inherit＝父表计算值（注册 `inherits: false` 的显式
    //    inherit 仍取父值——css-cascade-4 §3.2 显式继承胜过继承性开关）、父表缺名
    //    回落 initial；unset＝inherits:false→initial、否则（custom 属性默认继承，
    //    css-variables-1 §2 Inherited: yes）同 inherit；revert＝自身声明级联回退、
    //    revert-layer/revert-rule＝k272 层/规则粒度级联回退（k159 旁表目标消费，
    //    见各臂注）——字面量形的低层回退已由 cascade slow path（R2388/R5189）消解，
    //    此处兜 var() 替换产物与 slow path 耗尽残余形态。
    //    关键字经 var() 替换到达（`--y: var(--is-initial, inherit)`）同样生效：
    //    `resolve_var_checked` 对合并表逐名解引用，环/未定义无 fallback → None →
    //    保留原文零漂移。仅处理自身声明键（键序排序保证跨键引用自底向上）；父表
    //    值在父元素 compute 期已按本节解析，不再复检。
    //    <https://drafts.csswg.org/css-variables-1/#guaranteed-invalid>
    //    <https://drafts.csswg.org/css-variables-2/#defining-variables>
    let mut kw_keys: Vec<(&String, &String)> = cascaded.iter().filter(|(k, _)| k.starts_with("--")).collect();
    kw_keys.sort();
    for (k, raw) in kw_keys {
        let keyword = css_wide_keyword_of(raw).or_else(|| {
            if !computed::contains_var_function(raw) {
                return None;
            }
            resolve_var_checked(raw, &props).and_then(|sub| css_wide_keyword_of(&sub))
        });
        let Some(keyword) = keyword else { continue };
        // initial 语义：注册属性取 initial-value，其余 → 除名（guaranteed-invalid，
        // 步骤 3 注册初值兜底只对注册属性补值——除名后注册缺初值仍缺席）。
        let apply_initial = |props: &mut HashMap<String, String>, name: &str| match registered
            .get(name)
            .and_then(|r| r.initial_value.clone())
        {
            Some(iv) => {
                props.insert(name.to_string(), iv);
            }
            None => {
                props.remove(name);
            }
        };
        match keyword {
            CustomPropCssWideKeyword::Initial => apply_initial(&mut props, k),
            CustomPropCssWideKeyword::Inherit => match inherited.get(k) {
                Some(v) => {
                    props.insert(k.clone(), v.clone());
                }
                None => apply_initial(&mut props, k),
            },
            CustomPropCssWideKeyword::Unset => {
                if registered.get(k).map(|r| r.inherits).unwrap_or(true) {
                    match inherited.get(k) {
                        Some(v) => {
                            props.insert(k.clone(), v.clone());
                        }
                        None => apply_initial(&mut props, k),
                    }
                } else {
                    apply_initial(&mut props, k);
                }
            }
            // k272：revert-rule/revert-layer 替换产物层/规则粒度级联回退——
            // cascade-5 §7.3.5「as if no rules were specified in the current
            // cascade layer」/§7.3.6「as if the current style rule had not been
            // present at all」。字面量形（无 var()）的低层回退已由 cascade slow
            // path（R2388/R5189）消解——到达本臂者＝var() 替换产物（级联期关键字
            // 不可见）或 slow path 耗尽的裸残余。k159 旁表
            //（[`cascade::compute_custom_kw_fallbacks`]）预记回退目标：槽 0 =
            // revert-rule 异规则次优、槽 1 = revert-layer 低上下文次优；命中即
            // 按级联重选语义取目标值（不问继承性——§7.3.5 回退按层不按继承）。
            // 无目标 → 保留裸关键字残余口径（revert 同款除名/继承兜底）。
            // <https://drafts.csswg.org/css-cascade-5/#revert-layer-keyword>
            // <https://drafts.csswg.org/css-cascade-5/#revert-rule-keyword>
            CustomPropCssWideKeyword::RevertLayer => match custom_revert_fallbacks.get(k).and_then(|f| f.1.clone()) {
                Some(target) => {
                    props.insert(k.clone(), target);
                }
                None => {
                    if registered.get(k).map(|r| r.inherits).unwrap_or(true) {
                        match inherited.get(k) {
                            Some(v) => {
                                props.insert(k.clone(), v.clone());
                            }
                            None => {
                                props.remove(k);
                            }
                        }
                    } else {
                        props.remove(k);
                    }
                }
            },
            CustomPropCssWideKeyword::RevertRule => {
                match custom_revert_fallbacks.get(k).and_then(|f| f.0.clone()) {
                    Some(target) => {
                        props.insert(k.clone(), target);
                    }
                    // 链式字面 revert-rule 目标不在此递归解释——FIXME(k159+)：
                    // 4.53 站链式截止覆盖级联重选面；此处无目标按残余口径兜底。
                    None => {
                        props.remove(k);
                    }
                }
            }
            // revert：回退自身声明——「视同声明不存在」：恢复步骤 1 已继承的父表
            // 值（步骤 2 覆写须还原）；继承性关闭的注册属性按 unset 同径回初值
            //（继承过滤在步骤 1 已行，恢复会越 `inherits: false`）。无父值 →
            // 除名交步骤 3 注册初值兜底。
            CustomPropCssWideKeyword::Revert => {
                if registered.get(k).map(|r| r.inherits).unwrap_or(true) {
                    match inherited.get(k) {
                        Some(v) => {
                            props.insert(k.clone(), v.clone());
                        }
                        None => {
                            props.remove(k);
                        }
                    }
                } else {
                    props.remove(k);
                }
            }
        }
    }
    // 3. 注册属性的 initial-value 作为兜底默认（未显式声明/继承时）。这使得
    //    `@property --x { initial-value: green; }` 后，未声明 `--x` 处的 `var(--x)`
    //    解析为 green（而非 invalid at computed-value-time）。
    for (name, reg) in registered {
        if let Some(iv) = &reg.initial_value {
            props.entry(name.clone()).or_insert_with(|| iv.clone());
        }
    }
    props
}

/// `@property` 注册的自定义属性信息（仅消费 var() 解析所需的最小语义）。
#[derive(Debug, Clone)]
struct RegisteredProperty {
    /// 是否继承。`true` 时像普通自定义属性一样继承；`false` 时每个元素从初值起算。
    inherits: bool,
    /// `initial-value` 描述符原始值；`None` = 缺省（仅 `syntax: "*"` 时合法，此时无兜底）。
    initial_value: Option<String>,
    /// `syntax` 描述符内容（引号剥取后原文，ASCII 小写归一；`None` = 剥取
    /// 失败——random 槽授权与 k248 typed `<length>` 求值门消费）。
    syntax: Option<String>,
}

/// 扫描样式表中的 `@property` 规则，构建「自定义属性名 → 注册信息」映射。
///
/// 后注册的同名属性覆盖先注册者（CSS Properties and Values API：后者胜出）。仅顶层
/// `@property` 规则有效（不递归进入 @media 等条件块——@property 是全局注册，无作用域）。
fn collect_registered_properties<'a>(
    stylesheets: impl IntoIterator<Item = &'a Stylesheet>,
) -> HashMap<String, RegisteredProperty> {
    use zero_css_parser::ast::Rule;
    let mut map: HashMap<String, RegisteredProperty> = HashMap::new();
    for ss in stylesheets {
        for rule in &ss.rules {
            if let Rule::Property(pr) = rule {
                // γ4 initial-value 不确定替换函数拒（css-properties-values-api
                // §initial-value computational independence：initial-value 须
                // 计算独立——random() 等不确定替换函数 → descriptor invalid →
                // 整条规则不注册）。窄门只 random 域（var()/env() 域后续刀）；
                // 函数名 ASCII 大小写不敏感。
                // <https://drafts.css-houdini.org/css-properties-values-api/#dom-csspropertyrulereventinit-initialvalue>
                if pr
                    .initial_value
                    .as_deref()
                    .is_some_and(|iv| iv.to_ascii_lowercase().contains("random("))
                {
                    continue;
                }
                map.insert(
                    pr.name.clone(),
                    RegisteredProperty {
                        inherits: pr.inherits,
                        initial_value: pr.initial_value.clone(),
                        // γ1 typed <percentage> custom 槽授权面（级联站
                        // random 上下文 pct_typed 开槽判据）：syntax 内容
                        // 剥引号（engine 侧 syntax_string_content 同源单入口）
                        // 小写归一。
                        syntax: zero_css_parser::parser::syntax_string_content(&pr.syntax)
                            .map(|s| s.trim().to_ascii_lowercase()),
                    },
                );
            }
        }
    }
    map
}

// k285：JS `CSS.registerProperty` 运行时注册镜像桥（style-system compute 期
// 注册视图的第二通道；协议详见 [`note_js_registered_property`]）。
//
// engine 侧注册表（`js_dom_bridge::registered_properties` thread_local）是
// 注册真值；style-system 侧 [`RegisteredProperty`] 消费面（typed 站门/
// gather 兜底/random 授权/fn_types）此前只见 `@property` 规则通道
//（[`collect_registered_properties`]）——JS 注册不可见＝k261 FIXME 缺口
//（attr-cycle attr 33 判例面）。镜像协议：engine 注册成功即推送、文档重置
// 即清空（成对调用）；注册表重建点在规则收集之后并入快照（JS 后注册胜出
// ＝spec 注册序语义近似），每 compute 入口重建即含最新注册（s220 换代键
// 随之失配逐出）。engine 与 style-system 同进程同线程 compute，
// thread_local 与 engine 注册表同模式。
// <https://drafts.css-houdini.org/css-properties-values-api-1/#dom-css-registerproperty>
thread_local! {
    static JS_REGISTERED_PROPERTIES: std::cell::RefCell<HashMap<String, RegisteredProperty>> =
        std::cell::RefCell::new(HashMap::new());
}

/// k285 face 指纹（bin 字节锚——`#[used]` 防 release DCE；电池链 gen 门
/// grep 消费）。
#[used]
#[allow(dead_code)]
static K285_JSREG_BRIDGE_FACE: [u8; 25] = *b"ZW-K285-JSREG-BRIDGE-FACE";

/// k286 face 指纹（bin 字节锚——`#[used]` 防 release DCE；电池链 gen 门
/// grep 消费）。
#[used]
#[allow(dead_code)]
static K286_TYPED_IACVT_SIDETAB_FACE: [u8; 32] = *b"ZW-K286-TYPED-IACVT-SIDETAB-FACE";

/// k287 face 指纹（bin 字节锚——`#[used]` 防 release DCE；电池链 gen 门
/// grep 消费）。
#[used]
#[allow(dead_code)]
static K287_UNIT_CYCLE_FULL_FACE: [u8; 30] = *b"ZW-K287-UNIT-CYCLE-FULL-FACE00";

/// k288 face 指纹（bin 字节锚——`#[used]` 防 release DCE；电池链 gen 门
/// grep 消费）。
#[used]
#[allow(dead_code)]
static K288_VAR_CYCLE_IACVT_FACE: [u8; 28] = *b"ZW-K288-VAR-CYCLE-IACVT-FACE";

/// k290 face 指纹（bin 字节锚——`#[used]` 防 release DCE；电池链 gen 门
/// grep 消费）。
#[used]
#[allow(dead_code)]
static K290_MB_LH_WHITELIST_FACE: [u8; 31] = *b"ZW-K290-MB-LH-WHITELIST-FACE000";

/// k291 face 指纹（bin 字节锚——`#[used]` 防 release DCE；电池链 gen 门
/// grep 消费）。
#[used]
#[allow(dead_code)]
static K291_CALC_LH_CTX_FACE: [u8; 27] = *b"ZW-K291-CALC-LH-CTX-FACE000";

/// k292 face 指纹（bin 字节锚——`#[used]` 防 release DCE；电池链 gen 门
/// grep 消费）。
#[used]
#[allow(dead_code)]
static K292_IACVT_INHERIT_FACE: [u8; 27] = *b"ZW-K292-IACVT-INHERIT-FACE0";

/// k293 face 指纹（bin 字节锚——`#[used]` 防 release DCE；电池链 gen 门
/// grep 消费）。
#[used]
#[allow(dead_code)]
static K293_INHERIT_COMPUTED_FACE: [u8; 30] = *b"ZW-K293-INHERIT-COMPUTED-FACE0";

/// k294 face 指纹（bin 字节锚——`#[used]` 防 release DCE；电池链 gen 门
/// grep 消费）。
#[used]
#[allow(dead_code)]
static K294_SLOT_IACVT_FACE: [u8; 24] = *b"ZW-K294-SLOT-IACVT-FACE0";

/// k295 face 指纹（bin 字节锚——`#[used]` 防 release DCE；电池链 gen 门
/// grep 消费）。
#[used]
#[allow(dead_code)]
static K295_VARDEF_FACE: [u8; 20] = *b"ZW-K295-VARDEF-FACE0";

/// k297 face 指纹（bin 字节锚——`#[used]` 防 release DCE；电池链 gen 门
/// grep 消费）。
#[used]
#[allow(dead_code)]
static K297_CONTAINER_GATE_FACE: [u8; 28] = *b"ZW-K297-CONTAINER-GATE-FACE0";

/// k285：engine 注册真值单向推送镜像（`CSS.registerProperty` 成功后调用；
/// 同名覆盖＝spec 后注册胜出）。`syntax` 为归一描述符内容（engine 侧注册
/// 表回取），按 `@property` 通道同形小写归一——消费门窄域只匹配 typed
/// 分量，ident 字面量大小写差异不受扰。
pub fn note_js_registered_property(
    name: String,
    syntax: Option<String>,
    inherits: bool,
    initial_value: Option<String>,
) {
    JS_REGISTERED_PROPERTIES.with(|slot| {
        slot.borrow_mut().insert(
            name,
            RegisteredProperty {
                inherits,
                initial_value,
                syntax: syntax.map(|s| s.trim().to_ascii_lowercase()),
            },
        );
    });
}

/// k285：文档重置清空镜像（engine 注册表 `clear_all` 成对调用——注册为
/// 文档作用域，不跨导航泄漏）。
pub fn clear_js_registered_properties() {
    JS_REGISTERED_PROPERTIES.with(|slot| slot.borrow_mut().clear());
}

/// k285：镜像快照（注册表重建点并入——规则收集后 extend，JS 后注册胜出）。
fn js_registered_properties_snapshot() -> HashMap<String, RegisteredProperty> {
    JS_REGISTERED_PROPERTIES.with(|slot| slot.borrow().clone())
}

/// k285：注册表全量重建＝`@property` 规则收集＋JS 注册镜像并入。s220 换代
/// 键随重建失效（每 compute 入口重建即含最新 JS 注册）。
fn build_registered_properties<'a>(
    stylesheets: impl IntoIterator<Item = &'a Stylesheet>,
) -> HashMap<String, RegisteredProperty> {
    let mut map = collect_registered_properties(stylesheets);
    map.extend(js_registered_properties_snapshot());
    map
}

/// 应用 quirks mode 样式调整。
///
/// 在 quirks mode 下，以下行为会改变：
/// - 百分比高度 quirks：当父元素高度为 auto 时，块级子元素的 `height: <percentage>` 视为 `auto`
/// - 表格高度 quirks：`<table>` 元素的 `height` 视为 `min-height`（height 设为 auto）
/// - inline 元素宽高 quirks：inline 元素的 `width`/`height` 在 quirks mode 下被保留
fn apply_quirks_mode_adjustments(
    style: &mut ComputedStyle,
    parent_style: Option<&ComputedStyle>,
    tag_name: Option<&str>,
) {
    use zero_css_parser::values::{DisplayValue, LengthValue};

    // 1. （已移除，R2016）原「百分比高度 quirks」规则**反向**：它在 quirks mode 把
    //    height:<percentage>（auto 父）compute-to-auto，但那是 **standards** 行为（CSS §10.5），
    //    layout 的 `apply_indefinite_percent_height_to_auto` 已为 standards 实现。quirks mode 的
    //    正确行为是百分比按 ICB（viewport）解析（「百分比高度生效」legacy 行为），由 layout 的
    //    quirks 分支（R2016）处理。故本 style-system 规则删除——保留百分比，交 layout 按模式裁决。
    let _ = parent_style; // 保留签名稳定（其他 quirks 规则未来可能用 parent_style）。

    // 2. 表格高度 quirks：
    // 在 quirks mode 下，<table> 元素的 height 被视为 min-height（CSS 2.1 §17.5.2）。
    // 实际高度由内容决定，但不会小于指定的 height 值。
    if let Some(tag) = tag_name
        && tag == "table"
        && !matches!(style.height, LengthValue::Auto)
    {
        style.min_height = style.height.clone();
        style.height = LengthValue::Auto;
    }

    // 3. inline 元素宽高 quirks：
    // 在 quirks mode 下，inline 元素的 width/height 被保留（CSS 2.1 规定 width/height 不适用于 inline non-replaced 元素）。
    // 当前的 layout engine 将 inline 映射为 block，所以此 quirks 实际上已经生效。
    // 这里不做额外处理——inline 元素的 width/height 自然保留。
    // 当 inline layout 正确实现后，需要在 standards mode 下将 inline 元素的 width/height 重置为 auto。
    let _ = DisplayValue::Inline; // suppress unused import warning
}

/// 性能门禁优化 S11（2026-08-08）：计算样式键缓存。
///
/// 计算样式仅依赖 (tag, classes, id, 父链样式)——样式表无属性选择器/伪类/
/// var()/自定义属性时，相同键的元素（如 4000 个 `.item`）计算样式完全相同，
/// 命中直接 clone（~1µs）替代全量级联+继承+计算值（~48µs/元素）。
///
/// R4322：`unkeyed_parent_chain` = 祖先**属性链指纹**（父可键时为 0，此时继承态
/// 已由 `parent` 键链完整刻画）。S11 原键在父不可键（带 style/dir 等 class/id 外
/// 属性，继承链无法进键）时 parent=None——不同不可键父下的同 tag/class/id 子
/// **键碰撞**，后者直接 clone 前者的继承态（`<ul dir=rtl><li>A` 后 `<ul><li>B`
/// 的 B 错误继承 A 的 direction=Rtl 实锤；row 上 style="color:red" 差异同理）。
/// 身份组件（NodeId）可修碰撞但打散跨子树复用（medium 4000 同构 row 下
/// style_ms 8.4× 实测回归）——属性链指纹两全：同构父链同指纹（复用保住），
/// 异构父链必异指纹（碰撞消除）。稳健性：cache_safe 样式表无属性选择器/
/// 伪类（键外依赖已排除），子元素计算态 = f(自身 attrs, 祖先 attrs 链)。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct StyleKey {
    tag: String,
    classes: Vec<String>,
    id: Option<String>,
    /// WithAttrs 键模式扩展：键入键域的额外 (name, value) 属性对（已排序；恒排除
    /// class/id——两字段独立入键）。Base 模式构造恒空，派生 Eq/Hash 与历史键形态
    /// 逐位一致（空 Vec 对哈希贡献恒同）。
    attrs: Vec<(String, String)>,
    /// WithVars + 位次伪类页 own-sibling-index：(元素序, 同类型序)；非位次页 (0,0)。
    sibling_pos: (u32, u32),
    parent: Option<std::rc::Rc<StyleKey>>,
    unkeyed_parent_chain: u64,
}

impl StyleKey {
    fn from_element(
        e: &zero_dom::ElementData,
        parent: Option<std::rc::Rc<StyleKey>>,
        unkeyed_parent_chain: u64,
    ) -> Self {
        let mut classes = e.class_list.clone();
        classes.sort();
        Self {
            tag: e.name.local.to_string().to_ascii_lowercase(),
            classes,
            id: e.id.clone(),
            attrs: Vec::new(),
            sibling_pos: (0, 0),
            parent,
            unkeyed_parent_chain,
        }
    }

    /// WithAttrs 键模式构造：`key_attr_names`（样式表属性选择器引用名 ∪ style ∪
    /// presentational 属性集）与本元素属性求交（恒排除 class/id——独立字段），排序
    /// 后入键。属性选择器/内联 style/presentational hints 的全部键外依赖由此闭合；
    /// 祖先链经 `parent` 键递归携带（本模式每元素可键，父键恒 Some）。
    fn from_element_with_attrs(
        e: &zero_dom::ElementData,
        key_attr_names: &std::collections::HashSet<String>,
        pos: (u32, u32),
        parent: Option<std::rc::Rc<StyleKey>>,
        unkeyed_parent_chain: u64,
    ) -> Self {
        let mut key = Self::from_element(e, parent, unkeyed_parent_chain);
        let mut attrs: Vec<(String, String)> = e
            .attributes
            .iter()
            .map(|a| (a.name.local.to_string(), a.value.to_string()))
            .filter(|(n, _)| n != "class" && n != "id")
            .filter(|(n, _)| n == "style" || key_attr_names.contains(n))
            .collect();
        attrs.sort_unstable();
        key.attrs = attrs;
        key.sibling_pos = pos;
        key
    }
}

/// T13：`ZW_CASCADE_CACHE` 缺省值快照（=0 关闭，缺省开）。进程/pass 内稳定的
/// 开关在边界读一次（OPTIMIZATION：compute_element_style_internal 每元素一次
/// 查询是热路径，不得逐元素 getenv——同 FONT_REL_TABLE 既有模式）。
static CASCADE_CACHE_DEFAULT_ENABLED: std::sync::LazyLock<Option<bool>> =
    std::sync::LazyLock::new(|| match std::env::var("ZW_CASCADE_CACHE").as_deref() {
        Ok("0") => Some(false),
        _ => None,
    });

/// 声明组合级联缓存的键：cascade 输入**全部五个源**的原始声明序列 + quirks。
///
/// 正确性边界：[`cascade::cascade_with_orders`]（cascade.rs）与
/// [`shorthand::expand_shorthands`] 是输入声明序列的纯函数——键必须唯一决定
/// 该输入。五源按 `compute_element_style_internal` 生产顺序排列（同段内顺序
/// 即源码/生产序；段序恒定），逐字段完整比对命中（哈希仅桶定位，见
/// [`CascadeCache`]）。quirks 影响级联合法性判定（cascade.rs
/// `is_cascade_value_valid` 传参），进键保证跨文档安全；media/container 上下文
/// 只影响 matching 收集（键前已执行），custom properties/继承只影响 cascade
/// 之后的阶段（不在缓存范围）。45 号 M1 起新增宿主段源、M2 起 slotted 段源——
/// 仅 shadow host / 被分配元素各自非空；其余元素为空切片，不贡献哈希字节、
/// 比对恒等（非 shadow 页键与历史形态一致）。
#[derive(Debug)]
struct CascadeKeySources {
    /// CSS2 Appendix D 表现提示（`collect_presentational_hints` 输出）。
    hints: Vec<(String, String)>,
    /// 选择器匹配收集（`matcher::collect_matching_declarations_with_media` /
    /// `collect_pseudo_declarations_with_media` 输出）。k272：六元组尾位
    /// rule_seq（同规则声明组标识）入键——revert-rule 产物回退目标随规则
    /// 分组异值，position 不区分分组（两规则各一条 vs 单规则两条同内容
    /// 声明 position 序相同）。
    matching: Vec<(String, String, bool, (u32, u32, u32), Option<usize>, u32)>,
    /// 45 号 M1：宿主段收集（`collect_host_declarations_with_media` 输出，
    /// tree_context=1 级联段；非 host 元素恒空）。
    host_matching: Vec<(String, String, bool, (u32, u32, u32), Option<usize>, u32)>,
    /// 45 号 M2：slotted 段收集（`collect_slotted_declarations_with_media` 输出，
    /// tree_context=1 级联段；非被分配元素恒空）。
    slotted_matching: Vec<(String, String, bool, (u32, u32, u32), Option<usize>, u32)>,
    /// 内联 style 属性（`parse_inline_style` 输出）。
    inline: Vec<(String, String, bool)>,
    /// UA 默认注入（`ua_decl_inputs`，含 hidden/UA display/dialog/svg/td-th/body/h1-6 等）。
    ua: Vec<(String, String, bool, (u32, u32, u32), Option<usize>)>,
    quirks: bool,
}

/// [`CascadeKeySources`] 的借用版键：查询路径零克隆（热路径每元素一次查询，
/// owned 键构造需克隆全部匹配声明——命中省下的 expand+cascade 会被克隆吃掉一部分）。
#[derive(Debug)]
struct CascadeKeyRef<'a> {
    hints: &'a [(String, String)],
    matching: &'a [(String, String, bool, (u32, u32, u32), Option<usize>, u32)],
    host_matching: &'a [(String, String, bool, (u32, u32, u32), Option<usize>, u32)],
    slotted_matching: &'a [(String, String, bool, (u32, u32, u32), Option<usize>, u32)],
    inline: &'a [(String, String, bool)],
    ua: &'a [(String, String, bool, (u32, u32, u32), Option<usize>)],
    quirks: bool,
}

/// FNV-1a 预过滤哈希：覆盖六源全部字段。桶定位用，正确性由完整比对
///（[`cascade_key_eq`]）保证。owned/借用两形态共用同一函数，保证同键同哈希。
fn cascade_key_hash(
    hints: &[(String, String)],
    matching: &[(String, String, bool, (u32, u32, u32), Option<usize>, u32)],
    host_matching: &[(String, String, bool, (u32, u32, u32), Option<usize>, u32)],
    slotted_matching: &[(String, String, bool, (u32, u32, u32), Option<usize>, u32)],
    inline: &[(String, String, bool)],
    ua: &[(String, String, bool, (u32, u32, u32), Option<usize>)],
    quirks: bool,
) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    fn mix(h: &mut u64, bytes: &[u8]) {
        for b in bytes {
            *h = (*h ^ (*b as u64)).wrapping_mul(0x100000001b3);
        }
    }
    fn mix_str(h: &mut u64, s: &str) {
        mix(h, s.as_bytes());
        *h = (*h ^ 0x1f).wrapping_mul(0x100000001b3);
    }
    for (p, v) in hints {
        mix_str(&mut h, p);
        mix_str(&mut h, v);
    }
    for (p, v, imp, spec, layer, rule_seq) in matching {
        mix_str(&mut h, p);
        mix_str(&mut h, v);
        mix(&mut h, &[*imp as u8]);
        mix(&mut h, &spec.0.to_ne_bytes());
        mix(&mut h, &spec.1.to_ne_bytes());
        mix(&mut h, &spec.2.to_ne_bytes());
        mix(&mut h, &layer.map(|l| l as u64 + 1).unwrap_or(0).to_ne_bytes());
        mix(&mut h, &rule_seq.to_ne_bytes());
    }
    for (p, v, imp, spec, layer, rule_seq) in host_matching {
        mix_str(&mut h, p);
        mix_str(&mut h, v);
        mix(&mut h, &[*imp as u8]);
        mix(&mut h, &spec.0.to_ne_bytes());
        mix(&mut h, &spec.1.to_ne_bytes());
        mix(&mut h, &spec.2.to_ne_bytes());
        mix(&mut h, &layer.map(|l| l as u64 + 1).unwrap_or(0).to_ne_bytes());
        mix(&mut h, &rule_seq.to_ne_bytes());
    }
    for (p, v, imp, spec, layer, rule_seq) in slotted_matching {
        mix_str(&mut h, p);
        mix_str(&mut h, v);
        mix(&mut h, &[*imp as u8]);
        mix(&mut h, &spec.0.to_ne_bytes());
        mix(&mut h, &spec.1.to_ne_bytes());
        mix(&mut h, &spec.2.to_ne_bytes());
        mix(&mut h, &layer.map(|l| l as u64 + 1).unwrap_or(0).to_ne_bytes());
        mix(&mut h, &rule_seq.to_ne_bytes());
    }
    for (p, v, imp) in inline {
        mix_str(&mut h, p);
        mix_str(&mut h, v);
        mix(&mut h, &[*imp as u8]);
    }
    for (p, v, imp, spec, layer) in ua {
        mix_str(&mut h, p);
        mix_str(&mut h, v);
        mix(&mut h, &[*imp as u8]);
        mix(&mut h, &spec.0.to_ne_bytes());
        mix(&mut h, &spec.1.to_ne_bytes());
        mix(&mut h, &spec.2.to_ne_bytes());
        mix(&mut h, &layer.map(|l| l as u64 + 1).unwrap_or(0).to_ne_bytes());
    }
    mix(&mut h, &[quirks as u8]);
    h
}

/// 借用键与存储键的逐字段完整比对（属性/值/important/specificity/layer/quirks；
/// 45 号 M1 增宿主段源、M2 增 slotted 段源）。
fn cascade_key_eq(a: &CascadeKeyRef<'_>, b: &CascadeKeySources) -> bool {
    a.hints == b.hints.as_slice()
        && a.matching == b.matching.as_slice()
        && a.host_matching == b.host_matching.as_slice()
        && a.slotted_matching == b.slotted_matching.as_slice()
        && a.inline == b.inline.as_slice()
        && a.ua == b.ua.as_slice()
        && a.quirks == b.quirks
}

/// 级联缓存的值：expand+cascade 两段的完整输出（命中时跳过二者）。UA 段展开
/// 结果不缓存——仅未命中分支局部用于 declarations 构造，命中后无消费方。
#[derive(Debug)]
struct CascadeOutcome {
    /// 非 UA 段展开结果（hints+matching+host+inline，九元组：末四位 style 属性标志、
    /// tree_context——45 号 M1、声明 origin 树作用域根——k131 Face C、
    /// rule_seq 规则组标识——k272），即 `expanded_with_layer`；后半段
    /// author width/height 判定（select/input intrinsic sizing 门）仍从它读取。
    expanded: Vec<(
        String,
        String,
        bool,
        (u32, u32, u32),
        Option<usize>,
        bool,
        u8,
        Option<NodeId>,
        u32,
    )>,
    /// `cascade_with_orders` 输出（步骤 4 起按 `&` 消费，Arc 共享不可变安全）。
    cascaded: HashMap<String, String>,
    orders: HashMap<String, CascadeOrder>,
    /// k159：--* winner 的 revert-* 产物回退目标旁表（css-mixins-1 result
    /// descriptor 域，csswg-drafts#10443）——compute 站函数应用臂按产物关键字
    /// 消费，见 [`cascade::CustomKwFallback`]（`0` = revert-rule 轴，
    /// `1` = revert-layer 轴）。
    custom_revert_fallbacks: HashMap<String, cascade::CustomKwFallback>,
    /// k270：var() 替换产物 revert 族级联重解释旁表（css-variables-1 §3
    /// substitute-a-var）——pass-1 胜者值含 var() 的属性 → 其全部声明（值＋
    /// order）。compute 站替换产物整值为 revert 族关键字时按消费声明位置截止
    /// 重选（[`cascade::kw_subst_cutoff_select`]）。声明纯派生，组合缓存共享
    /// 安全（与 `orders` 同据）。ZW_REVERT_LAYER=0 时表恒空＝域关闭。
    kw_subst_decls: HashMap<String, Vec<cascade::KwSubstDecl>>,
    /// 刀 I important-tier（css-cascade-4 §importance）：胜出声明带 `!important`
    /// 的属性名集（升序——HashMap 迭代序不定，排序保 PartialEq 确定性）。
    /// 纯函数于 `orders` 派生一次，组合缓存共享，元素侧 `Arc` 克隆零拷贝。
    important_won_props: std::sync::Arc<Vec<String>>,
    /// k319（R5993）：author origin 裸 `revert` 胜者的 UA 段回退旁表
    /// （css-cascade-4 #default——回退到 UA origin 重新级联取值）。None = 页面
    /// 无 author revert 胜者（零成本门）；Some = UA 段全量声明（键名＋值文本＋
    /// order），inheritance 消费臂按元素最终 writing-mode 映射物理槽过滤。
    /// UA 段纯函数派生，组合缓存共享安全（与 `orders` 同据）。
    ua_fallback_segment: Option<Vec<(String, String, CascadeOrder)>>,
    /// k319（R5993）：revert 截止胜者旁表——键＝胜者经普通 `revert` 截止产生的
    /// 属性，值＝触发 revert 的 author 声明 order（css-cascade-4 #default 槽位级
    /// 语义：author 槽位胜者若为 revert，该槽位整个 author origin 重级联）。
    /// inheritance 消解面据此豁免同槽物理 author 声明的竞争淘汰，UA 截止产物落槽。
    /// 纯函数派生（仅 revert 页非空），组合缓存共享安全（与 `orders` 同据）。
    revert_won_original_orders: HashMap<String, CascadeOrder>,
}

/// s220：自定义属性 gather 组合缓存容量上界（FIFO 逐出）。
///
/// 每条目持有父表强引用 + 自身 `--` 子集键 + 产出表三个对象（真实站点父表可达
/// 数千项），64 条 ≈ 十几 MB 上界，远小于一次全量深拷贝路径的内存峰值
///（R5114 记录的 3000 元素 × 300 变量 ≈ 293MB）。
const CUSTOM_GATHER_CACHE_CAP: usize = 64;

/// s220：自定义属性 gather 组合缓存的键（见 [`StyleSystem::custom_gather_cache`]）。
///
/// `gather_custom_properties` 是 (继承父表, 自身 `--` 级联子集, 注册表) 的纯函数。
/// 父表是构造后不可变的 `Arc<HashMap>`（R5114），以「Arc 指针 + 缓存持有强引用」
/// 作身份键：强引用钉住对象生存期，指针相等 ⇔ 同一对象 ⇔ 内容相等——无哈希、
/// 无碰撞面。自身子集按键值对全量比对（升序规范化，序等价于同集合；T13 同款
/// 「完整序列比对」纪律），不用整个级联产出作键——非 `--` 声明不参与 gather
/// 结果，按整产出分键会把同结果组合错切成千键（github.com 实测 ownf=10 而级联
/// 组合数百）。注册表内容随样式表变化（重建见 `collect_registered_properties`），
/// 以重建代数入键。
struct CustomGatherKey {
    /// 父继承表（强引用，防 Arc 地址复用造成假命中）。
    parent: CustomProperties,
    /// 自身 `--` 级联子集（升序规范化的全量比对键）。
    own_custom: Vec<(String, String)>,
    /// 注册表代数（`registered_properties_gen` 快照）。
    registered_gen: u64,
}

/// 声明组合级联缓存：把「同 cascade 输入」的 expand_shorthands + cascade_with_orders
/// 求值收敛为组合数级别（真实站点匹配组合数远小于元素数——cnblogs 首页 796 元素
/// 实测主样式仅 11 种组合、伪元素 1 种）。
///
/// 结构与 S11 [`StyleKey`] 缓存同族：StyleSystem 实例字段（单线程所有权），
/// 键完整刻画纯函数输入。**命中判定做键的逐字段完整比对**——FNV 预过滤哈希
/// 仅桶定位，哈希碰撞退化为桶内线性查找而非错误命中（级联语义不可让步）。
/// 跨帧/跨文档保留正确（键含 quirks；样式表变化只改变 matching 收集结果，
/// 本身就是键的一部分）；容量超限时整体清空防无界增长。
struct CascadeCache {
    enabled: bool,
    map: HashMap<u64, Vec<(CascadeKeySources, std::sync::Arc<CascadeOutcome>)>>,
}

// t-g2b impl-010：DFS 段细分诊断累积器（ZW_INNERTEXT_STAGE_MS 门控，compute 入口
// 复位/收尾输出）。g30 live + p142 本地档定谳 match（compute_styles）为换代臂主项
// （3.4MB 外部表 debug 21s，walk=匹配收集 76%/rest=24%）——细分 walk 内候选总量
// （候选数 × 单候选判定 = walk 成本模型），定向 impl-010 压缩。
pub(crate) static DFS_DIAG_ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
pub(crate) static DFS_DIAG_WALK_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_ELEM_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
// 刀 9z-C2：walk 内部分段——probe = element_candidates 桶收集（复用既有
// DFS_DIAG_PROBE_US，9845 行定义）；drain = 候选消费（matches_selector 验证 +
// 声明收集）为新增。[style-dfs] 行增列，match_ms 下探定向。
pub(crate) static DFS_DIAG_DRAIN_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
// 刀 9z-C4：@media 求值分段——预计算命中/miss 现场求值审计（drain 主体下探第四层）。
pub(crate) static DFS_DIAG_MEDIA_EVAL_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_MEDIA_HIT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_MEDIA_MISS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
// 刀 9z-C5：walk_ris 量级计数（At 位遍历成本第四层下探）。
pub(crate) static DFS_DIAG_WALKRIS_LEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_AT_RULES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
// 刀 9z-E：walk_ris 块形态普查（At 位扁平化前置取证）——构建期按可剔除性
// 分列：zero/sup_zero/sup_false = 走查位可整体剔除（主/pseudo 双面零贡献或
// 恒假）；flat/sup_flat = 平子树有候选；nested = 含嵌套块；no_hit = 未预
// 计算；layer_stmt/layer_block/container = 副作用或元素相关，不可剔除。
pub(crate) static DFS_DIAG_WR_NESTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_WR_FLAT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_WR_ZERO: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_WR_NOHIT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_WR_SUP_FLAT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_WR_SUP_ZERO: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_WR_SUP_FALSE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_WR_LAYER_STMT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_WR_LAYER_BLOCK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_WR_CONTAINER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_WR_OTHER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
// 刀 9z-C3：drain 段内部分层——verify（matches_selector）vs push（声明收集）。
pub(crate) static DFS_DIAG_VERIFY_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_PUSH_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_ELEMS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_WALK_CANDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_WALK_HITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_CAND_BUILD_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// t-g2b impl-010：cand_build 内部细分（两级 hinted 探测 / 候选终排序）——剩余
/// 主项归因探针。
pub(crate) static DFS_DIAG_PROBE_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_CAND_SORT_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// t-g2b impl-010：drain 候选来源桶普查（候选数按来源桶计数）——drain 压缩定向。
pub(crate) static DFS_DIAG_SRC_UNIVERSAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_SRC_IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_SRC_CLASSES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_SRC_TAGGED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static DFS_DIAG_SRC_HINTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// t-g2b impl-010 刀 5：univ_hinted 桶增量（右端 universal 的祖先提示桶）。
pub(crate) static DFS_DIAG_SRC_UNIV_HINTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// per-bucket 命中普查（impl-010 RFC：桶 × 命中 → 压缩收益排序）。下标 =
/// matcher B_* 桶常量（0=其他/root_only）。
/// 刀 L1-measure：最近一次全量级联的 css epoch 指纹（布局 measure 内容缓存
/// 的 css 分量键——css 文本变更 ⇒ epoch 变更 ⇒ 缓存键失效，字体等级联产物
/// 变更无损覆盖）。发布点 = engine 侧全量级联汇点（uh_fp 同源）。
pub static LAST_CASCADE_CSS_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// 刀 L1-measure：读取最近全量级联的 css epoch 指纹（布局侧 measure 缓存
/// 键分量）。
pub fn current_cascade_css_epoch() -> u64 {
    LAST_CASCADE_CSS_EPOCH.load(std::sync::atomic::Ordering::Relaxed)
}

/// 刀 L-a（增量布局战役）：最近一次级联的样式变更集（NodeId ffi u64 列表）。
///
/// 发布/消费契约：
/// - **增量级联成功臂**（engine 侧 sync/incremental 路径）发布本次样式面实际
///   变更的节点集合——布局侧 subtree_hash 增量维护据此只重算改节点 own 层
///   + 祖先链 sub 层（~1-5ms/代，vs 全页重哈希 40-100ms 净负）。
/// - **全量级联**（css 文本换代等）发布空表 + `take_cascade_changed_full()`
///   置位——布局侧整体 `build_full` 重建缓存。
/// - 消费面 `take_cascade_changed()` 取走并清空（`drain` 语义）——未消费时
///   跨代际累积由发布侧 `clear_cascade_changed()` 代际清空兜底。
///
/// 跨线程（renderer drain → js worker 布局咨询）经由 `Mutex`。
static LAST_CASCADE_CHANGED: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());
static LAST_CASCADE_CHANGED_FULL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 增量级联成功臂发布：样式面变更节点集（NodeId ffi u64）。
pub fn publish_cascade_changed(ids: &[u64]) {
    if let Ok(mut q) = LAST_CASCADE_CHANGED.lock() {
        q.extend_from_slice(ids);
    }
}

/// 全量级联发布：变更集语义失效（布局侧整体重建子树哈希缓存）。
pub fn publish_cascade_changed_full() {
    if let Ok(mut q) = LAST_CASCADE_CHANGED.lock() {
        q.clear();
    }
    LAST_CASCADE_CHANGED_FULL.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// 布局侧消费：取走变更集 + full 标志（drain 语义——消费即清空）。
pub fn take_cascade_changed() -> (Vec<u64>, bool) {
    let ids = LAST_CASCADE_CHANGED
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default();
    let full = LAST_CASCADE_CHANGED_FULL.swap(false, std::sync::atomic::Ordering::Relaxed);
    (ids, full)
}

pub(crate) static DFS_DIAG_BHITS: [std::sync::atomic::AtomicU64; 16] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 16];

pub(crate) static DFS_DIAG_SRC_UNIV_ATTR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// impl-010 键级跳过开关：**缺省开**（同探针差分定谳 -113ms/次全量级联正收益；
/// 诊断探针自身开销曾污染跨态对比——探针关后 loadMs 回基线带证实）。`ZW_UH_SKIP=0`
/// 关闭回退全探测旧行为。
static UH_SKIP_ENABLED: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_UH_SKIP").as_deref() != Ok("0"));

/// univ_hinted 键级跳过连续零命中阈值（代）
const UH_SKIP_K: u32 = 3;
/// 跳过键观察窗轮转周期（代）——每 M 代放回一个跳过键探测
const UH_SKIP_M: u32 = 3;

/// impl-010 键级跳过状态机（univ_hinted per-hint-key）：连续 K 代零命中的
/// 提示键移入跳过表（候选不采集），每 M 代轮转一个键回观察窗（命中即康复、
/// 零命中回表——误差有界自愈）。css 指纹换代即全清（规则集换代重观察）。
#[derive(Default)]
struct UHSkipState {
    streaks: HashMap<(u8, u64), u32>,
    skipped: HashMap<(u8, u64), ()>,
    obs_probe: std::collections::HashSet<(u8, u64)>,
    obs_pos: usize,
    generation: u32,
    last_css: Option<u64>,
    css_changed: bool,
}

/// 组合数上限：超过即清空（防长会话多页累积无界）。真实页面组合数为十级，
/// 上限仅为病态构造页的兜底。
const CASCADE_CACHE_CAPACITY: usize = 8192;

impl CascadeCache {
    /// 查询：桶内完整比对键，命中返回 outcome 的 Arc 克隆（立即解除 `&self`
    /// 借用——调用方后续步骤需要 `&mut self` 写 custom properties）。
    fn lookup_ref(&self, key: &CascadeKeyRef<'_>) -> Option<std::sync::Arc<CascadeOutcome>> {
        if !self.enabled {
            return None;
        }
        let h = cascade_key_hash(
            key.hints,
            key.matching,
            key.host_matching,
            key.slotted_matching,
            key.inline,
            key.ua,
            key.quirks,
        );
        self.map
            .get(&h)?
            .iter()
            .find(|(k, _)| cascade_key_eq(key, k))
            .map(|(_, o)| std::sync::Arc::clone(o))
    }

    /// 插入（未命中时调用）：借用键转 owned 存储，命中路径不承担克隆成本。
    /// 容量超限先清空。
    fn insert_ref(&mut self, key: &CascadeKeyRef<'_>, outcome: std::sync::Arc<CascadeOutcome>) {
        if !self.enabled {
            return;
        }
        if self.map.len() >= CASCADE_CACHE_CAPACITY {
            self.map.clear();
        }
        let owned = CascadeKeySources {
            hints: key.hints.to_vec(),
            matching: key.matching.to_vec(),
            host_matching: key.host_matching.to_vec(),
            slotted_matching: key.slotted_matching.to_vec(),
            inline: key.inline.to_vec(),
            ua: key.ua.to_vec(),
            quirks: key.quirks,
        };
        let h = cascade_key_hash(
            &owned.hints,
            &owned.matching,
            &owned.host_matching,
            &owned.slotted_matching,
            &owned.inline,
            &owned.ua,
            owned.quirks,
        );
        self.map.entry(h).or_default().push((owned, outcome));
    }
}

/// 样式表是否可安全使用样式键缓存：选择器无属性选择器/伪类/伪元素/嵌套
///（仅类型/类/id/通用），声明无 var() 与自定义属性（--*）——这些都会引入
/// 键外依赖（元素属性/文档状态/继承链），缓存会错误命中。
fn stylesheet_cache_safe(stylesheets: &[Stylesheet]) -> bool {
    stylesheets.iter().all(|s| rules_cache_safe(&s.rules))
}

/// S11 键域放宽（perf-mem bilibili 装载轮）：`ZW_STYLE_KEY_ATTR` kill-switch
///（`0` 关闭回退两态；工厂单读，同 [`CASCADE_CACHE_DEFAULT_ENABLED`] 模式）。
static STYLE_KEY_ATTR_ENABLED: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("ZW_STYLE_KEY_ATTR").as_deref() != Ok("0"));

/// S11 元素样式键缓存的三态模式：
/// - [`Self::Off`]——历史两态的禁用臂；
/// - [`Self::Base`]——历史安全域（无属性选择器/伪类/兄弟组合器/var/cq）；
/// - [`Self::WithAttrs`]——放宽域：在 Base 排除域基础上**允许属性选择器**，
///   StyleKey 以「元素自身属性 ∩ 键域属性名（样式表引用名 ∪ style ∪
///   presentational 集），排除 class/id」扩展键。属性选择器匹配 = f(元素属性值)，
///   键内即闭合；兄弟组合器仍排除（兄弟匹配在键外），伪类/伪元素/var/cq/
///   tree-counting/random/scope_fn 门与 Base 共用排除。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StyleKeyCacheMode {
    Off,
    Base,
    WithAttrs,
    /// var() 页放宽：在 WithAttrs 键域基础上允许 `--*` 声明与 `var()` 值。
    /// 正确性论证：声明匹配 = f(元素身份键)；custom props 求值 = f(自身匹配
    /// 声明 + 祖先求值态)，祖先求值态随祖先键递归携带 → 键链闭合全部输入。
    /// 启用门（见 [`resolve_style_key_mode`]）：tree-counting/random/scope_fn
    /// 共用排除 + **注册表双空**（CSS `@property` 与 JS `CSS.registerProperty`
    /// 镜像均空——注册属性引入键外初始值/继承语义）。
    WithVars,
}

/// [`rules_cache_safe`] 的属性选择器放宽版：`Attribute` 子类选择器入安全域
///（WithAttrs 键携带属性值闭合其依赖），其余排除域逐位同源——兄弟组合器/
/// 伪类/伪元素/嵌套、`--*`/`var()`、cq 单位、@container 全部维持禁用。
fn rules_attr_key_safe(rules: &[zero_css_parser::ast::Rule]) -> bool {
    use zero_css_parser::ast::{AtRuleBody, Combinator, Rule, SubclassSelector};
    /// ` :not/:is/:where/:nth-child(of) ` 参数选择器的放宽域判定——参数内可含完整
    /// 复合/复杂选择器，兄弟组合器与非 Id/Class/Attribute 子类逐位同主选择器门。
    fn selector_attr_key_safe(sel: &zero_css_parser::ast::Selector) -> bool {
        for (compound, combinator) in &sel.complex.parts {
            if matches!(
                combinator,
                Some(zero_css_parser::ast::Combinator::NextSibling)
                    | Some(zero_css_parser::ast::Combinator::SubsequentSibling)
            ) {
                return false;
            }
            for sub in &compound.subclass_selectors {
                match sub {
                    zero_css_parser::ast::SubclassSelector::Id(_)
                    | zero_css_parser::ast::SubclassSelector::Class(_)
                    | zero_css_parser::ast::SubclassSelector::Attribute(_) => {}
                    _ => return false,
                }
            }
        }
        true
    }
    /// 伪类参数选择器列表的放宽域判定（Not/Is/Where/NthChildOf 共用）。
    fn pseudo_arg_attr_key_safe(v: &[zero_css_parser::ast::Selector]) -> bool {
        v.iter().all(selector_attr_key_safe)
    }
    for rule in rules {
        match rule {
            Rule::Style(st) => {
                for sel in &st.selectors {
                    for (compound, combinator) in &sel.complex.parts {
                        if matches!(
                            combinator,
                            Some(Combinator::NextSibling) | Some(Combinator::SubsequentSibling)
                        ) {
                            return false;
                        }
                        for sub in &compound.subclass_selectors {
                            match sub {
                                SubclassSelector::Id(_)
                                | SubclassSelector::Class(_)
                                | SubclassSelector::Attribute(_) => {}
                                // 逻辑伪类参数走子选择器门（参数内属性选择器键依赖
                                // 由 WithAttrs 属性值闭合；参数内伪类/兄弟组合器仍禁）。
                                SubclassSelector::PseudoClass(
                                    zero_css_parser::ast::PseudoClassSelector::Not(v)
                                    | zero_css_parser::ast::PseudoClassSelector::Is(v)
                                    | zero_css_parser::ast::PseudoClassSelector::Where(v)
                                    | zero_css_parser::ast::PseudoClassSelector::NthChildOf(_, v),
                                ) => {
                                    // 逻辑伪类参数走子选择器门（参数内属性选择器键依赖
                                    // 由 WithAttrs 属性值闭合；参数内伪类/兄弟组合器仍禁）。
                                    if !pseudo_arg_attr_key_safe(v) {
                                        return false;
                                    }
                                }
                                _ => return false,
                            }
                        }
                    }
                }
                for decl in &st.declarations {
                    if decl.property.starts_with("--") || computed::contains_var_function(&decl.value) {
                        return false;
                    }
                    if computed::declaration_has_container_unit(&decl.value) {
                        return false;
                    }
                }
            }
            Rule::At(at) => {
                if let AtRuleBody::Block(nested) = &at.body
                    && !rules_attr_key_safe(nested)
                {
                    return false;
                }
            }
            Rule::Container(_) => return false,
            _ => {}
        }
    }
    true
}

/// WithAttrs 键域的属性名收集：样式表全部属性选择器引用的 local name
///（`[attr]`/`[attr=val i]` 等操作形态统一按名收集；`:not/:is/:where` 参数内
/// 属性选择器同样键依赖，一并收集）。@container 整域排除（其内属性名不收集，
/// 该类页整表 Off）。
fn collect_attr_selector_names(rules: &[zero_css_parser::ast::Rule], out: &mut std::collections::HashSet<String>) {
    use zero_css_parser::ast::{AtRuleBody, Rule};
    for rule in rules {
        match rule {
            Rule::Style(st) => {
                for sel in &st.selectors {
                    collect_sel_attr_names(sel, out);
                }
            }
            Rule::At(at) => {
                if let AtRuleBody::Block(nested) = &at.body {
                    collect_attr_selector_names(nested, out);
                }
            }
            Rule::Layer(layer) => collect_attr_selector_names(&layer.rules, out),
            Rule::Supports(sup) => collect_attr_selector_names(&sup.rules, out),
            _ => {}
        }
    }
}

fn collect_sel_attr_names(sel: &zero_css_parser::ast::Selector, out: &mut std::collections::HashSet<String>) {
    use zero_css_parser::ast::SubclassSelector;
    for (compound, _) in &sel.complex.parts {
        for sub in &compound.subclass_selectors {
            match sub {
                SubclassSelector::Attribute(a) => {
                    out.insert(a.name.to_ascii_lowercase());
                }
                SubclassSelector::PseudoClass(
                    zero_css_parser::ast::PseudoClassSelector::Not(v)
                    | zero_css_parser::ast::PseudoClassSelector::Is(v)
                    | zero_css_parser::ast::PseudoClassSelector::Where(v)
                    | zero_css_parser::ast::PseudoClassSelector::NthChildOf(_, v),
                ) => {
                    for child in v {
                        collect_sel_attr_names(child, out);
                    }
                }
                _ => {}
            }
        }
    }
}

/// 全局键域模式判定：Base 安全 → [`StyleKeyCacheMode::Base`]（最小键，复用面
/// 最大）；否则 `ZW_STYLE_KEY_ATTR` 开启且文档表与 shadow 表全走属性放宽谓词
/// → WithAttrs；再否则 Off（历史禁用）。shared_clean（tree-counting/random/
/// scope_fn 三门）由调用方先行并入 `base_clean`——WithAttrs 分支同样受其约束
///（门内任一命中即整体 Off，与 Base 门并集语义一致）。
fn resolve_style_key_mode(
    base_clean: bool,
    var_eligible: bool,
    stylesheets: &[Stylesheet],
    shadow_scopes: &[ShadowScopeStylesheets],
) -> StyleKeyCacheMode {
    if base_clean {
        return StyleKeyCacheMode::Base;
    }
    if !*STYLE_KEY_ATTR_ENABLED {
        return StyleKeyCacheMode::Off;
    }
    let sheet_clean = stylesheets.iter().all(|s| rules_attr_key_safe(&s.rules))
        && shadow_scopes
            .iter()
            .all(|sc| sc.sheets.iter().all(|sh| rules_attr_key_safe(&sh.rules)));
    if sheet_clean {
        return StyleKeyCacheMode::WithAttrs;
    }
    // WithVars（var() 页放宽）：声明域（--* 声明/var() 值）放开，其余排除域
    // （兄弟组合器/伪类/伪元素/cq/@container）与 attr 门共用；var_eligible =
    // tree-counting/random/scope_fn 排除 + 注册表双空（调用方并入）。
    if var_eligible && rules_var_key_safe_all(stylesheets, shadow_scopes) {
        return StyleKeyCacheMode::WithVars;
    }
    StyleKeyCacheMode::Off
}

/// [`rules_var_key_safe`] 的文档表 + shadow 表并集判定。
fn rules_var_key_safe_all(stylesheets: &[Stylesheet], shadow_scopes: &[ShadowScopeStylesheets]) -> bool {
    stylesheets.iter().all(|s| rules_var_key_safe(&s.rules))
        && shadow_scopes
            .iter()
            .all(|sc| sc.sheets.iter().all(|sh| rules_var_key_safe(&sh.rules)))
}

/// [`rules_attr_key_safe`] 的 var() 页放宽版：声明域放开（--* 声明与 var() 值——
/// 求值输入已由键链闭合，见 [`StyleKeyCacheMode::WithVars`]），其余排除域逐位同
/// attr 门。`attr()` 函数值引用键外属性名，保守排除（含 `attr(` 即 false——误报
/// 方向为 Off，安全）。
fn rules_var_key_safe(rules: &[zero_css_parser::ast::Rule]) -> bool {
    use zero_css_parser::ast::{AtRuleBody, Combinator, Rule, SubclassSelector};
    fn selector_var_key_safe(sel: &zero_css_parser::ast::Selector) -> bool {
        for (compound, combinator) in &sel.complex.parts {
            if matches!(
                combinator,
                Some(Combinator::NextSibling) | Some(Combinator::SubsequentSibling)
            ) {
                return false;
            }
            for sub in &compound.subclass_selectors {
                match sub {
                    // 命名伪类白名单：root（位置/状态无关）+ 恒不匹配集（matcher R
                    // 索引跳过门同名集——零键依赖）+ per-pass 冻结态（style_cache
                    // 每次调用内建内毁，pass 内 DOM/状态冻结 → 键缓存不跨 pass）。
                    zero_css_parser::ast::SubclassSelector::PseudoClass(
                        zero_css_parser::ast::PseudoClassSelector::Simple(name),
                    ) if {
                        let n = name.to_ascii_lowercase();
                        n == "root"
                            || matches!(
                                n.as_str(),
                                "hover"
                                    | "active"
                                    | "focus-visible"
                                    | "autofill"
                                    | "-webkit-autofill"
                                    | "focus"
                                    | "visited"
                                    | "target"
                                    // 兄弟位次族（WithVars + 位次伪类页 sibling_pos
                                    // 入键闭合——谓词允许，键由 own-sibling-index
                                    // 组件保证正确性）。
                                    | "first-child"
                                    | "last-child"
                                    | "only-child"
                                    | "first-of-type"
                                    | "last-of-type"
                                    | "only-of-type"
                            )
                    } => {}
                    SubclassSelector::Id(_)
                    | SubclassSelector::Class(_)
                    | SubclassSelector::Attribute(_)
                    | SubclassSelector::PseudoElement(_) => {}
                    SubclassSelector::PseudoClass(pc) => match pc {
                        zero_css_parser::ast::PseudoClassSelector::Not(v)
                        | zero_css_parser::ast::PseudoClassSelector::Is(v)
                        | zero_css_parser::ast::PseudoClassSelector::Where(v)
                        | zero_css_parser::ast::PseudoClassSelector::NthChildOf(_, v) => {
                            if !v.iter().all(selector_var_key_safe) {
                                return false;
                            }
                        }
                        // 兄弟位次专用变体（WithVars + 位次伪类页 sibling_pos 入键
                        // 闭合——谓词允许，键由 own-sibling-index 组件保证正确性）。
                        zero_css_parser::ast::PseudoClassSelector::NthChild(_)
                        | zero_css_parser::ast::PseudoClassSelector::NthLastChild(_)
                        | zero_css_parser::ast::PseudoClassSelector::NthOfType(_)
                        | zero_css_parser::ast::PseudoClassSelector::NthLastOfType(_) => {}
                        _ => return false,
                    },
                    _ => return false,
                }
            }
        }
        true
    }
    for rule in rules {
        match rule {
            Rule::Style(st) => {
                for sel in &st.selectors {
                    if !selector_var_key_safe(sel) {
                        return false;
                    }
                }
                for decl in &st.declarations {
                    if computed::declaration_has_container_unit(&decl.value) {
                        return false;
                    }
                    if decl.value.contains("attr(") {
                        return false;
                    }
                }
            }
            Rule::At(at) => {
                if let AtRuleBody::Block(nested) = &at.body
                    && !rules_var_key_safe(nested)
                {
                    return false;
                }
            }
            Rule::Container(_) => return false,
            _ => {}
        }
    }
    true
}

/// WithAttrs 键域属性名全集：样式表引用名 ∪ style ∪ presentational 属性集。
/// presentational 集为 [`collect_presentational_hints`] 读取的属性面闭包
///（该集任一属性值变都改 hints → 改级联，必须入键）。
fn style_key_attr_names(stylesheets: &[Stylesheet]) -> std::collections::HashSet<String> {
    const PRESENTATIONAL_ATTRS: [&str; 16] = [
        "align",
        "bgcolor",
        "cellpadding",
        "cellspacing",
        "color",
        "face",
        "font-size",
        "height",
        "noshade",
        "rules",
        "size",
        "stroke-width",
        "text",
        "type",
        "valign",
        "width",
    ];
    let mut out = std::collections::HashSet::new();
    for s in stylesheets {
        collect_attr_selector_names(&s.rules, &mut out);
    }
    out.insert("style".to_string());
    for a in PRESENTATIONAL_ATTRS {
        out.insert(a.to_string());
    }
    out
}

/// 样式表集是否含兄弟位次伪类（WithVars 键需 own-sibling-index 组件的判定面）。
/// 覆盖 Simple 命名位次族与专用 Nth* 变体；逻辑伪类参数内同样键依赖，一并递归。
fn stylesheet_has_positional_pseudo(stylesheets: &[Stylesheet]) -> bool {
    const POSITIONAL: [&str; 8] = [
        "first-child",
        "last-child",
        "only-child",
        "first-of-type",
        "last-of-type",
        "only-of-type",
        "nth-last-child",
        "nth-last-of-type",
    ];
    fn sel_has(sel: &zero_css_parser::ast::Selector) -> bool {
        use zero_css_parser::ast::PseudoClassSelector as Pc;
        for (compound, _) in &sel.complex.parts {
            for sub in &compound.subclass_selectors {
                if let zero_css_parser::ast::SubclassSelector::PseudoClass(pc) = sub {
                    match pc {
                        Pc::Simple(name) => {
                            let n = name.to_ascii_lowercase();
                            if POSITIONAL.iter().any(|p| *p == n) {
                                return true;
                            }
                        }
                        Pc::NthChild(_) | Pc::NthLastChild(_) | Pc::NthOfType(_) | Pc::NthLastOfType(_) => {
                            return true;
                        }
                        Pc::NthChildOf(_, v) | Pc::Not(v) | Pc::Is(v) | Pc::Where(v) if v.iter().any(sel_has) => {
                            return true;
                        }
                        _ => {}
                    }
                }
            }
        }
        false
    }
    fn rules_has(rules: &[zero_css_parser::ast::Rule]) -> bool {
        use zero_css_parser::ast::{AtRuleBody, Rule};
        for rule in rules {
            match rule {
                Rule::Style(st) => {
                    if st.selectors.iter().any(sel_has) {
                        return true;
                    }
                }
                Rule::At(at) => {
                    if let AtRuleBody::Block(nested) = &at.body
                        && rules_has(nested)
                    {
                        return true;
                    }
                }
                Rule::Layer(layer) if rules_has(&layer.rules) => return true,
                Rule::Supports(sup) if rules_has(&sup.rules) => return true,
                _ => {}
            }
        }
        false
    }
    stylesheets.iter().any(|s| rules_has(&s.rules))
}

/// 增量级联对结构追加/插入与属性突变的敏感度。
///
/// 子节点追加到父元素末尾时，新节点子树之外只有 `:last-child` / `:last-of-type`
/// 族的旧末尾兄弟可能改变匹配；`force_parent` 表示存在按尾部计数的 `:nth-last-*`、
/// `:has()`、容器查询/容器单位或 tree-counting 等依赖，调用方须保守重算父节点子树。
/// `sibling_combinator` / `nth_of` 是属性突变轴：元素属性变更可翻转自身匹配，
/// 依赖兄弟关系的兄弟元素匹配随之联动（k536 state-css-selector-nth-of 漂移面）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StructuralMutationSensitivity {
    /// 需要保守重算父节点整棵子树（尾部计数/容器/树计数等）。
    pub force_parent: bool,
    /// 存在 `:last-child` / `:only-child` 选择器（追加后旧末元素失配）。
    pub last_child: bool,
    /// 存在 `:last-of-type` / `:only-of-type` 选择器（追加后旧末同类型失配）。
    pub last_of_type: bool,
    /// 存在 `:empty` 选择器（追加/移除文本节点或增删元素子会改变父元素匹配）。
    pub empty: bool,
    /// 存在兄弟组合器（`+`/`~`）：元素属性变更翻转其对左侧复合的匹配时，
    /// `A + B` / `A ~ B` 右侧兄弟（含 `A + B + C` 级联链后缀）须重匹配。
    pub sibling_combinator: bool,
    /// 存在 of 过滤树计数（`:nth-child(… of S)` / `:nth-last-child(… of S)`）：
    /// 元素进出过滤集使其后（前向计数）/其前（反向计数）兄弟的序位漂移，
    /// 须重匹配全部兄弟。
    pub nth_of: bool,
}

/// 扫描样式表集合，返回子节点追加时的增量级联结构敏感度。
pub fn structural_mutation_sensitivity(stylesheets: &[Stylesheet]) -> StructuralMutationSensitivity {
    let mut s = StructuralMutationSensitivity::default();
    for sheet in stylesheets {
        if stylesheet_has_has_selector(&sheet.rules) || stylesheet_has_tree_counting(&sheet.rules) {
            s.force_parent = true;
        }
        scan_structural_sensitivity_rules(&sheet.rules, &mut s);
    }
    s
}

fn scan_structural_sensitivity_rules(rules: &[zero_css_parser::ast::Rule], s: &mut StructuralMutationSensitivity) {
    use zero_css_parser::ast::{AtRuleBody, Rule};
    for rule in rules {
        match rule {
            Rule::Style(st) => {
                for sel in &st.selectors {
                    scan_structural_sensitivity_selector(sel, s);
                }
                for decl in &st.declarations {
                    if computed::declaration_has_container_unit(&decl.value) {
                        s.force_parent = true;
                    }
                }
            }
            Rule::At(at) => {
                if let AtRuleBody::Block(nested) = &at.body {
                    scan_structural_sensitivity_rules(nested, s);
                }
            }
            Rule::Layer(layer) => scan_structural_sensitivity_rules(&layer.rules, s),
            Rule::Supports(sup) => scan_structural_sensitivity_rules(&sup.rules, s),
            Rule::Container(c) => {
                s.force_parent = true;
                scan_structural_sensitivity_rules(&c.rules, s);
            }
            _ => {}
        }
    }
}

fn scan_structural_sensitivity_selector(sel: &zero_css_parser::ast::Selector, s: &mut StructuralMutationSensitivity) {
    use zero_css_parser::ast::{Combinator, PseudoClassSelector as Pc, SubclassSelector};
    for (compound, comb) in &sel.complex.parts {
        if matches!(comb, Some(Combinator::NextSibling | Combinator::SubsequentSibling)) {
            s.sibling_combinator = true;
        }
        for sub in &compound.subclass_selectors {
            if let SubclassSelector::PseudoClass(pc) = sub {
                match pc {
                    Pc::Simple(name) => match name.as_str() {
                        "last-child" | "only-child" => s.last_child = true,
                        "last-of-type" | "only-of-type" => s.last_of_type = true,
                        "empty" => s.empty = true,
                        "nth-last-child" | "nth-last-of-type" => s.force_parent = true,
                        _ => {}
                    },
                    Pc::NthLastChild(_) | Pc::NthLastOfType(_) => s.force_parent = true,
                    Pc::Has(_) => s.force_parent = true,
                    Pc::Not(v) | Pc::Is(v) | Pc::Where(v) => {
                        for child in v {
                            scan_structural_sensitivity_selector(child, s);
                        }
                    }
                    Pc::NthChildOf(_, v) => {
                        // of 过滤计数对结构追加不敏感（前向计数、无后继），但对属性
                        // 突变敏感：元素进出过滤集使其后兄弟序位漂移。
                        s.nth_of = true;
                        for child in v {
                            scan_structural_sensitivity_selector(child, s);
                        }
                    }
                    Pc::NthLastChildOf(_, v) => {
                        s.force_parent = true;
                        // 反向计数：属性突变使其前兄弟序位漂移。
                        s.nth_of = true;
                        for child in v {
                            scan_structural_sensitivity_selector(child, s);
                        }
                    }
                    Pc::Host(Some(v)) | Pc::HostContext(v) => {
                        for child in v {
                            scan_structural_sensitivity_selector(child, s);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

/// R4124/R4127：从元素的 computed style 构造容器链条目（最近查询容器信息）。
///
/// content 尺寸静态推导：显式 Px 声明（Px 即 content，BorderBox 减可解析框）；
/// 块级 auto width 由父 content Px 减自身 margin/frame 推导；否则
/// None（unknown 轴 → 条件 false，规范行为）；container-type: inline-size 的高度轴恒
/// None。供 compute_styles_recursive 的子树入链与伪元素求值的自身入链共用。
fn container_entry_for(
    style: &ComputedStyle,
    custom: Option<std::sync::Arc<HashMap<String, String>>>,
    attrs: Option<std::sync::Arc<HashMap<String, String>>>,
    parent_style: Option<&ComputedStyle>,
) -> matcher::ContainerEntry {
    let resolve_axis = |v: &zero_css_parser::values::LengthValue| -> Option<f64> {
        match v {
            zero_css_parser::values::LengthValue::Px(p) if p.is_finite() => Some(*p),
            _ => None,
        }
    };
    let border_box = matches!(style.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox);
    let frame_x = resolve_axis(&style.padding_left)
        .and_then(|pl| resolve_axis(&style.padding_right).map(|pr| pl + pr))
        .map(|p| {
            let bl = resolve_axis(&style.border_left_width).unwrap_or(0.0);
            let br = resolve_axis(&style.border_right_width).unwrap_or(0.0);
            p + bl + br
        })
        .unwrap_or(0.0);
    let frame_y = resolve_axis(&style.padding_top)
        .and_then(|pt| resolve_axis(&style.padding_bottom).map(|pb| pt + pb))
        .map(|p| {
            let bt = resolve_axis(&style.border_top_width).unwrap_or(0.0);
            let bb = resolve_axis(&style.border_bottom_width).unwrap_or(0.0);
            p + bt + bb
        })
        .unwrap_or(0.0);
    let mut w = resolve_axis(&style.width).map(|w| if border_box { w - frame_x } else { w });
    let mut h = resolve_axis(&style.height).map(|h| if border_box { h - frame_y } else { h });
    // css-conditional-5 §container-queries / CSS2 §10.3.3：块级 auto width 的
    // used content 宽度 = 包含块 content 宽 − 自身 margin/border/padding；容器
    // 查询以 used 尺寸求值（#container { container-type:size } 无显式 width 时
    // 仍须随父级宽度变化）。仅静态可推父 content Px 时生效，百分比/未知父宽
    // 保持 None（unknown → 条件 false）。
    if w.is_none()
        && matches!(style.width, zero_css_parser::values::LengthValue::Auto)
        && matches!(
            style.display,
            zero_css_parser::values::DisplayValue::Block
                | zero_css_parser::values::DisplayValue::Flow
                | zero_css_parser::values::DisplayValue::FlowRoot
                | zero_css_parser::values::DisplayValue::ListItem
                | zero_css_parser::values::DisplayValue::Flex
                | zero_css_parser::values::DisplayValue::Grid
                | zero_css_parser::values::DisplayValue::Table
        )
        && let Some(parent) = parent_style
        && let zero_css_parser::values::LengthValue::Px(pw) = parent.width
        && pw.is_finite()
    {
        let parent_frame_x = resolve_axis(&parent.padding_left)
            .and_then(|pl| resolve_axis(&parent.padding_right).map(|pr| pl + pr))
            .map(|p| {
                p + resolve_axis(&parent.border_left_width).unwrap_or(0.0)
                    + resolve_axis(&parent.border_right_width).unwrap_or(0.0)
            })
            .unwrap_or(0.0);
        let parent_content_w = if matches!(parent.box_sizing, zero_css_parser::values::BoxSizingValue::BorderBox) {
            pw - parent_frame_x
        } else {
            pw
        };
        let margin_x =
            resolve_axis(&style.margin_left).unwrap_or(0.0) + resolve_axis(&style.margin_right).unwrap_or(0.0);
        w = Some((parent_content_w - margin_x - frame_x).max(0.0));
    }
    // k160（css-contain-3 §inline-size containment）：inline-size 遏制仅 inline 轴
    // 已知、block 轴恒 unknown——vertical 容器（vertical-rl/lr）inline 轴＝高，
    // 故遏制轴随书写模式（horizontal 封高度、vertical 封宽度）。
    let vertical_flow = style.writing_mode.is_vertical_block_flow();
    if matches!(style.container_type, property::types::ContainerType::InlineSize) {
        if vertical_flow {
            w = None;
        } else {
            h = None;
        }
    }
    matcher::ContainerEntry {
        name: style.container_name.clone(),
        width: w,
        height: h,
        // R4582：container-type ≠ normal = 尺寸查询/cq 单位容器；仅 container-name
        // 的 style-only 容器对尺寸查询恒 unknown（无尺寸遏制）。
        is_size: !matches!(style.container_type, property::types::ContainerType::Normal),
        custom,
        // k165：元素属性快照（style() Range attr() 操作数通道）。
        attrs,
        // k160：容器块流方向——inline/block 尺寸特征轴换轴判定。
        vertical_flow,
    }
}

/// k165：元素属性快照（小写名→值）——style() Range 条件 attr() 操作数读取。
/// 无属性元素 None（attr() 查缺席属性同 invalid → false，观察等价零开销）。
fn element_attrs_snapshot(doc: &Document, node: zero_dom::NodeId) -> Option<std::sync::Arc<HashMap<String, String>>> {
    let names = doc.attribute_names(node);
    if names.is_empty() {
        return None;
    }
    let mut m = HashMap::new();
    for name in names {
        if let Some(v) = doc.get_attribute(node, &name) {
            m.insert(name.to_ascii_lowercase(), v);
        }
    }
    Some(std::sync::Arc::new(m))
}

/// R4582：由容器链构造 ContainerContext——尺寸维度取链上**最近的 is_size 条目**
/// （链含 style-only 容器后链顶未必是尺寸容器；与旧行为「链顶=尺寸容器」在纯尺寸链
/// 下精确一致）；style_named 收集链上具名条目（近端在后）；nearest_custom 取链顶。
pub(crate) fn container_context_from_chain(chain: &[matcher::ContainerEntry]) -> Option<matcher::ContainerContext> {
    let top = chain.last()?;
    let size_entry = chain.iter().rev().find(|e| e.is_size);
    let style_named = chain
        .iter()
        .rev()
        .filter_map(|e| e.name.as_ref().map(|n| (n.clone(), e.custom.clone())))
        .collect();
    Some(matcher::ContainerContext {
        container_width: size_entry.and_then(|e| e.width),
        container_height: size_entry.and_then(|e| e.height),
        style_named,
        nearest_custom: top.custom.clone(),
        // k165：链顶元素属性快照（style() Range attr() 操作数通道）。
        nearest_attrs: top.attrs.clone(),
        // k160：尺寸特征 inline/block 轴换轴判定取被查询尺寸容器的块流方向。
        container_vertical: size_entry.is_some_and(|e| e.vertical_flow),
    })
}

fn rules_cache_safe(rules: &[zero_css_parser::ast::Rule]) -> bool {
    use zero_css_parser::ast::{AtRuleBody, Combinator, Rule, SubclassSelector};
    for rule in rules {
        match rule {
            Rule::Style(st) => {
                for sel in &st.selectors {
                    for (compound, combinator) in &sel.complex.parts {
                        // R3804：兄弟组合器（+ / ~）引入 StyleKey 键外的「前一元素兄弟
                        // 匹配」依赖——同 tag/class/id 的兄弟元素 StyleKey 相同，缓存会
                        // 把首个兄弟的计算样式错误复用到后续兄弟（div + div 失配实锤，
                        // margin-bottom-043/044/055/056 族 driving）。父/祖先组合器
                        //（ descendant / >）由 key.parent 链覆盖，仍安全。
                        if matches!(
                            combinator,
                            Some(Combinator::NextSibling) | Some(Combinator::SubsequentSibling)
                        ) {
                            return false;
                        }
                        for sub in &compound.subclass_selectors {
                            match sub {
                                SubclassSelector::Id(_) | SubclassSelector::Class(_) => {}
                                // Attribute / PseudoClass / PseudoElement / Nesting → 键外依赖
                                _ => return false,
                            }
                        }
                    }
                }
                for decl in &st.declarations {
                    if decl.property.starts_with("--") || computed::contains_var_function(&decl.value) {
                        return false;
                    }
                    // R4178：cq 长度单位（cqw/cqi/cqh/cqb/cqmin/cqmax）→ 键缓存不安全。
                    // cq 单位的 computed 值依赖「最近查询容器尺寸」（容器链顶，R4124 静态
                    // 推导），而 StyleKey 只含 tag/class/id + 父键链——同键元素在不同容器
                    // 下会错误复用首个元素的解析值（container-units-rule-cache 实锤：两个
                    // container-type:size 容器（100px/200px 高）内的 .half{height:50cqh}
                    // 同键，第二容器复用 50 而非 100）。@container 规则同理（R4126 先例）。
                    // cq 页面极少，整表禁缓存成本可忽略。
                    if computed::declaration_has_container_unit(&decl.value) {
                        return false;
                    }
                }
            }
            Rule::At(at) => {
                if let AtRuleBody::Block(nested) = &at.body
                    && !rules_cache_safe(nested)
                {
                    return false;
                }
            }
            // R4126：@container 规则 → 键缓存不安全。@container 内声明的 computed
            // 值依赖「最近查询容器尺寸」（容器链顶，R4124/R4125），而 StyleKey 只含
            // tag/class/id + 父键链——不同容器下同键元素（如各容器内的 div）会错误
            // 复用首个元素的 computed（multiple-conditions-001 四卡全 cyan 实锤：
            // B/C/D div 复用 A div 的 cyan，pink 规则的求值根本没发生）。
            // @container 页面极少，整表禁缓存成本可忽略。
            Rule::Container(_) => return false,
            _ => {}
        }
    }
    true
}

/// 性能门禁优化 S10（2026-08-08）：规则树是否含任何伪元素选择器
/// （::before / ::after / ::marker）。无则跳过每元素的伪元素计算。
fn stylesheet_has_pseudo_rules(rules: &[zero_css_parser::ast::Rule]) -> bool {
    for rule in rules {
        match rule {
            zero_css_parser::ast::Rule::Style(style_rule) => {
                for selector in &style_rule.selectors {
                    if matcher::selector_pseudo_element(selector).is_some() {
                        return true;
                    }
                }
            }
            zero_css_parser::ast::Rule::At(at) => {
                if let zero_css_parser::ast::AtRuleBody::Block(nested) = &at.body
                    && stylesheet_has_pseudo_rules(nested)
                {
                    return true;
                }
            }
            // 层叠层/条件组可达作用域同须穿透（merge 审查 DF-1 同形）：漏递归使
            // @layer/@supports/@container 内伪元素规则的页被整块跳过伪挂载
            //（attach_pseudo_elements 的 has_pseudo_rules 总门）。@keyframes/
            // @import/@font-face 等仍不入（无内嵌选择器规则体或非级联域）。
            zero_css_parser::ast::Rule::Layer(layer) if stylesheet_has_pseudo_rules(&layer.rules) => {
                return true;
            }
            zero_css_parser::ast::Rule::Supports(supports) if stylesheet_has_pseudo_rules(&supports.rules) => {
                return true;
            }
            zero_css_parser::ast::Rule::Container(container) if stylesheet_has_pseudo_rules(&container.rules) => {
                return true;
            }
            _ => {}
        }
    }
    false
}

/// k136：异种伪元素规则页扫描（S10 同型零成本门禁）——收集页内实际出现的
/// 检索键（去重保序）：静态名裸键（`backdrop` 等 7 名）＋函数形全形键
///（`highlight(name)`，与 [`matcher::selector_pseudo_element`] 产出同形）。
/// 空表页完全跳过每元素异种槽计算（R5054 has_selection_rules 先例同型）。
/// 检索键直接作 `compute_element_style_internal` 的伪元素名收集
///（`matches_selector_for_pseudo` 精确命中；裸基名探针通配臂对本名单不可达
/// ——静态名不含 `(`，函数键全形精确）。扫描口径与
/// [`stylesheet_has_pseudo_rules`] 同：Style 规则选择器尾 + 嵌套 @块递归。
pub(crate) const OTHER_PSEUDO_NAMES: [&str; 8] = [
    "backdrop",
    "details-content",
    "file-selector-button",
    "grammar-error",
    "highlight",
    "search-text",
    "spelling-error",
    "target-text",
];

/// k136：伪元素尾 → 异种检索键（名单外尾 → None；函数形带实参全形）。
fn other_pseudo_key(tail: &str) -> Option<Box<str>> {
    match tail.split_once('(') {
        Some(("highlight", rest)) => {
            // 函数形：实参闭合校验（`::highlight(x` 残形不入键）；实参归一小写
            // 已由解析器 Functional 臂完成（`Token::Ident` → ascii_lowercase）。
            rest.ends_with(')').then(|| Box::from(tail))
        }
        // k509：`::picker(select)` 函数形（css-select-6 §picker；解析层实参已限定
        // `select`，见 css-parser is_functional_pseudo_element_arg_valid）。全形键
        // `picker(select)` 与 [`matcher::selector_pseudo_element`] 产出同形。
        Some(("picker", rest)) => rest.ends_with(')').then(|| Box::from(tail)),
        Some((_, _)) => None,
        None if OTHER_PSEUDO_NAMES.contains(&tail) => Some(Box::from(tail)),
        None => None,
    }
}

fn stylesheet_other_pseudo_keys(rules: &[zero_css_parser::ast::Rule], out: &mut Vec<Box<str>>) {
    for rule in rules {
        match rule {
            zero_css_parser::ast::Rule::Style(style_rule) => {
                for selector in &style_rule.selectors {
                    if let Some(key) = matcher::selector_pseudo_element(selector)
                        .as_deref()
                        .and_then(other_pseudo_key)
                        && !out.contains(&key)
                    {
                        out.push(key);
                    }
                }
            }
            zero_css_parser::ast::Rule::At(at) => {
                if let zero_css_parser::ast::AtRuleBody::Block(nested) = &at.body {
                    stylesheet_other_pseudo_keys(nested, out);
                }
            }
            // 其余 @规则（@keyframes/@layer/@import/@font-face...）选择器扫描同
            // [`stylesheet_has_pseudo_rules`] 口径（@layer 内 @media 非直嵌块，
            // 与该扫描同等近似——FIXME 既有口径不变）。
            _ => {}
        }
    }
}

/// CSS Values 5 §tree-counting 规则在页扫描（S10 同型零成本门禁）：样式表
/// 声明值含 sibling-index()/sibling-count() 时启用。用途仅 S11 style_cache
/// 禁用（同键兄弟序数敏感共享毒化）；每元素的兄弟序计算由级联值检测门控
///（[`cascaded_has_tree_counting`]，含 inline/var 源）。扫描范围与
/// [`stylesheet_has_pseudo_rules`] 同口径：Style 规则声明 + 嵌套 @块
///（@keyframes 页本批不接）。
/// <https://drafts.csswg.org/css-values-5/#tree-counting>
fn stylesheet_has_tree_counting(rules: &[zero_css_parser::ast::Rule]) -> bool {
    for rule in rules {
        match rule {
            zero_css_parser::ast::Rule::Style(style_rule) => {
                for decl in &style_rule.declarations {
                    if decl_value_has_tree_counting(&decl.value) {
                        return true;
                    }
                }
            }
            zero_css_parser::ast::Rule::At(at) => {
                if let zero_css_parser::ast::AtRuleBody::Block(nested) = &at.body
                    && stylesheet_has_tree_counting(nested)
                {
                    return true;
                }
            }
            // 其余 @规则（@import/@font-face...）不含声明值。
            _ => {}
        }
    }
    false
}

/// 声明值含 tree-counting 函数形（大小写不敏感——函数名 parse 期
/// eq_ignore_ascii_case 同口径）。
fn decl_value_has_tree_counting(value: &str) -> bool {
    value
        .as_bytes()
        .windows(14)
        .any(|w| w.eq_ignore_ascii_case(b"sibling-index(") || w.eq_ignore_ascii_case(b"sibling-count("))
}

/// 级联值表含 tree-counting 函数形（每元素求值门控：仅 sibling 页承担
/// 兄弟序遍历开销；var() 已代入后检测，覆盖 inline/UA 源）。
fn cascaded_has_tree_counting(cascaded: &HashMap<String, String>) -> bool {
    cascaded.values().any(|v| decl_value_has_tree_counting(v))
}

/// 声明值含 random 函数词（`random`/`random-item` 共同前缀，ASCII 大小写
/// 不敏感词级粗扫——精确调用识别在 css-parser 替换器内部；字符串字面/更长
/// ident 内命中属无害假阳，替换器按词边界+括号配对甄别）。
/// 值含 var()/env() 调用（词级粗扫，ASCII 大小写不敏感——k260.2 续解形
/// oracle 豁免门；字符串字面内词假阳无害，假阳方向＝放行后续站＝
/// k259 前行为）。
pub(crate) fn has_substitution_fn_call(value: &str) -> bool {
    // OPTIMIZATION: 无分配字节窗口扫描（旧实现每值 to_ascii_lowercase 分配）。
    let b = value.as_bytes();
    for (i, window) in b.windows(4).enumerate() {
        if (window.eq_ignore_ascii_case(b"var(") || window.eq_ignore_ascii_case(b"env("))
            && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'-' || b[i - 1] == b'_'))
        {
            return true;
        }
    }
    false
}

/// 替换产物为裸 CSS-wide 关键字（css-values-5 §attr：产物关键字按级联
/// 关键字语义处置，非属性值文法——attr-css-wide-keywords 语料钉面
/// font-style `attr(type(*))` 产物 `inherit` → normal）。k273：`revert-rule`
/// 入列（css-cascade-5 §7.3.6 cascade-dependent keyword）——产物放行后级联
/// 按 [`crate::cascade`] k272 机制（旁表登记＋4.53 站规则粒度重选）消费；
/// 常规属性 deferred 形（attr(var(--y), revert-rule)）产物经 4.77 站重选。
fn is_css_wide_keyword_value(value: &str) -> bool {
    let v = value.trim();
    v.eq_ignore_ascii_case("inherit")
        || v.eq_ignore_ascii_case("initial")
        || v.eq_ignore_ascii_case("unset")
        || v.eq_ignore_ascii_case("revert")
        || v.eq_ignore_ascii_case("revert-layer")
        || v.eq_ignore_ascii_case("revert-rule")
}

/// 值内出现 revert 族关键字（revert/revert-layer/revert-rule）——k273 if()/
/// attr() 产物重选窄门共用谓词（级联 if() 放行臂＋4.76 S5 常规属性进站凭据
/// ＋4.77 站产物闸＋engine supports attr 窄门）。ident 词元级扫描（非 ident
/// 边界切分）；字符串字面内命中属假阳，消费端均有 if()/attr() 结构门前置，
/// 且 if() 支路字符串产物（content 等）误放行后按产物闸回退 benign。
pub fn contains_revert_family_keyword(value: &str) -> bool {
    value
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .any(|t| {
            t.eq_ignore_ascii_case("revert")
                || t.eq_ignore_ascii_case("revert-layer")
                || t.eq_ignore_ascii_case("revert-rule")
        })
}

pub(crate) fn decl_value_has_random(value: &str) -> bool {
    value.as_bytes().windows(6).any(|w| w.eq_ignore_ascii_case(b"random"))
}

/// 声明值含 var()/env() 引用（kc5r91 加法臂触发粗扫——ASCII 大小写不敏感无
/// 分配；精确代入在 `computed::resolve_env_and_var`）。
fn decl_value_has_var_ref(value: &str) -> bool {
    value
        .as_bytes()
        .windows(4)
        .any(|w| w.eq_ignore_ascii_case(b"var(") || w.eq_ignore_ascii_case(b"env("))
}

/// kc5r91 K3 bin 指纹（DCE 防剥课：#[used] static，strings 可验）。
#[used]
#[allow(dead_code)]
static KC5R91_VARIND_FACE: [u8; 21] = *b"ZW-KC5R91-VARIND-FACE";

/// k266 css-wide 关键字 custom property 值刀指纹（DCE 防剥课：#[used] static，
/// strings 可验；gather 步骤 2.5——variable-css-wide-keywords 33F 族直靶）。
#[used]
#[allow(dead_code)]
static K266_CSSWIDE_FACE: [u8; 21] = *b"ZW-K266-CSSWIDE-FACE2";

/// k269 var() 名字实参替换＋依赖环刀指纹（DCE 防剥课：#[used] static，strings
/// 可验；gather 步骤 2.4＋resolve_var_reference_at name 站——variable-reference-
/// name-substitution 22F／variable-cycles 8F 族直靶）。
#[used]
#[allow(dead_code)]
static K269_VARNAME_CYCLE_FACE: [u8; 26] = *b"ZW-K269-VARNAME-CYCLE-FACE";

/// k273 if()/attr() 产物 revert 族关键字重选刀指纹（DCE 防剥课：#[used]
/// static，strings 可验；级联 if() 窄放行臂＋4.76 S5 第二凭据＋4.77 站＋
/// 胜者旁表登记加宽——if-function-revert-rule/attr-revert-rule 3 键直靶）。
#[used]
#[allow(dead_code)]
static K273_IFATTR_REVERT_FACE: [u8; 26] = *b"ZW-K273-IFATTR-REVERT-FACE";

/// k274 空值替换产物简写 pending 重展开 trim 刀指纹（DCE 防剥课：#[used]
/// static，strings 可验；4.6 站替换产物首尾空白放行——variable-css-wide-
/// keywords-after-substitution revert-layer 消费键直靶）。
#[used]
#[allow(dead_code)]
static K274_EMPTY_SUBST_TRIM_FACE: [u8; 25] = *b"ZW-K274-EMPTY-SUBST-FACE1";

/// k275 object-position 逻辑缘 flow-relative 物理映射刀指纹（css-values-5
/// §4.2——position-computed.tentative test_writing_modes 8 组真值表，apply_
/// advanced logical_edge_to_physical）。
#[used]
#[allow(dead_code)]
static K275_OBJPOS_LOGICAL_EDGE_FACE: [u8; 29] = *b"ZW-K275-OBJPOS-LOGICAL-FACE01";

/// k276 declaration-value 文法刀指纹（css-variables-1 §2 custom 值括号配平 +
/// css-variables-2 §funcdef-var var() 写面实参文法——legal-values/var-parsing
/// 语料；`#[used]` 防 DCE 剥除，电池 FM 门 strings 判别）。
#[used]
#[allow(dead_code)]
static K276_DECLVAL_FACE: [u8; 27] = *b"ZW-K276-DECLVAL-GATE-FACE01";

/// k277 SVG presentation 承载刀指纹（SVG 2 Appendix M 20 属性 specified 承载
/// 表 + gCS 暴露 + stroke-width typed 臂 + cursor 8 向恒等枚举——
/// variable-presentation-attribute 语料；`#[used]` 防 DCE 剥除，电池 FM 门
/// strings 判别）。
#[used]
#[allow(dead_code)]
static K277_SVGP_FACE: [u8; 24] = *b"ZW-K277-SVGP-BOOT-FACE01";

/// kc5r92 math-depth 属性刀指纹（DCE 防剥课：#[used] static，strings 可验）。
#[used]
#[allow(dead_code)]
static KC5R92_MATHDEPTH_FACE: [u8; 24] = *b"ZW-KC5R92-MATHDEPTH-FACE";

/// kc5r93 view-transition-name 属性＋ident() 函数刀指纹（同上防剥课）。
#[used]
#[allow(dead_code)]
static KC5R93_VTN_FACE: [u8; 18] = *b"ZW-KC5R93-VTN-FACE";

/// kc5r94 font-palette 属性＋palette-mix calc 折叠刀指纹（同上防剥课）。
#[used]
#[allow(dead_code)]
static KC5R94_FONTPALETTE_FACE: [u8; 26] = *b"ZW-KC5R94-FONTPALETTE-FACE";

/// kc5r95 animation-timeline 属性＋view()/scroll() 刀指纹（同上防剥课）。
#[used]
#[allow(dead_code)]
static KC5R95_ANIMTIMELINE_FACE: [u8; 27] = *b"ZW-KC5R95-ANIMTIMELINE-FACE";

/// kc5r96 color 相对色刀指纹（random 值 gCS 判定改道＋通道叶＋supports 门；
/// DCE 防剥课：#[used] static，strings 可验）。
#[used]
#[allow(dead_code)]
static KC5R96_RELATIVECOLOR_FACE: [u8; 28] = *b"ZW-KC5R96-RELATIVECOLOR-FACE";

/// kc5r99 inline random 声明写面刀指纹（validate_decl_value SENTINEL 预替换
/// 判决＋shim gradient 臂 random 豁免；DCE 防剥课：#[used] static，strings 可验）。
#[used]
#[allow(dead_code)]
static KC5R99_INLINERANDOM_FACE: [u8; 27] = *b"ZW-KC5R99-INLINERANDOM-FACE";

/// kc5r100 刀 β 串化规范形指纹（Angle 叶 deg 直换＋fixed 越上量化存活钳＋
/// aspect-ratio 分量保形＋drop-shadow color 前置；DCE 防剥课同上）。
#[used]
#[allow(dead_code)]
static KC5R100_SERIALIZE_FACE: [u8; 25] = *b"ZW-KC5R100-SERIALIZE-FACE";

/// kc5r102 刀 γ 布防实施指纹（γ4 initial-value random 拒收编＋γ1 % 槽
/// resolvable 扩域：font-size parent 基／font-palette % 形／typed
/// `<percentage>` custom pct_typed 槽；DCE 防剥课同上）。
#[used]
#[allow(dead_code)]
static KC5R102_PCTSLOT_FACE: [u8; 23] = *b"ZW-KC5R102-PCTSLOT-FACE";

/// kc5r103 刀 γ 残批指纹（γ2 typed `<transform-function>` custom pct_typed
/// 槽直解＋γ3 radial-gradient 混合形组件重组：at 槽 echo／色标槽塌缩直解
/// ＋命名色解；DCE 防剥课同上）。
#[used]
#[allow(dead_code)]
static KC5R103_GAMMA_FACE: [u8; 21] = *b"ZW-KC5R103-GAMMA-FACE";

/// kc5r104 刀 δ 指纹（corner supports 门 P10＝corner_prop_validate 入口
/// random 叶 SENTINEL 预替换，写面 SENTINEL 判决同口径；DCE 防剥课同上）。
#[used]
#[allow(dead_code)]
static KC5R104_DELTA_FACE: [u8; 21] = *b"ZW-KC5R104-DELTA-FACE";

/// kc5r108 刀池小刀批指纹（alias 别名保形三面＋unresolvable 写面门加宽
/// 双站＝is_cascade_value_valid/validate_decl_value anchor-size defer 臂；
/// DCE 防剥同 k104 形——#[used] static 字节数组物化 bin 指纹）。
#[used]
#[allow(dead_code)]
static KC5R108_ALIAS_IACVT_FACE: [u8; 27] = *b"ZW-KC5R108-ALIAS-IACVT-FACE";

/// kc5r109 框架域大刀首轮指纹（@function at-rule 框架＋dashed-function
/// 替换站 4.755＋css-values-5 §9.4.1 函数内键 ua-ident 捕获；DCE 防剥
/// 同 k104 形——#[used] static 字节数组物化 bin 指纹）。
#[used]
#[allow(dead_code)]
static KC5R109_FUNCTION_FACE: [u8; 24] = *b"ZW-KC5R109-FUNCTION-FACE";

/// kc5r111 if() 替换站指纹（css-values-5 §if-notation 五站——S1 结构
/// 解析＋S2 style() 条件求值＋S3 支路选取代入＋S4 cycle 六规则＋S5
/// 常规属性门；DCE 防剥同 k104 形——#[used] static 字节数组物化 bin
/// 指纹）。
#[used]
#[allow(dead_code)]
static KC5R111_IF_FACE: [u8; 18] = *b"ZW-KC5R111-IF-FACE";

/// kc5r112 会话内 if() 站指纹（css-mixins-1 §locally-substitute-a-var ×
/// css-values-5 §if-notation：函数体内 locals/result 会话级求值＋调用环
/// IACVT；DCE 防剥同 k111 形——#[used] static 字节数组物化 bin 指纹）。
#[used]
#[allow(dead_code)]
static KC5R112_IF_FN_FACE: [u8; 21] = *b"ZW-KC5R112-IF-FN-FACE";

/// k272 revert-rule 刀指纹（rule_seq 规则粒度回退轴——关键字识别＋4.53 站链式
/// 规则截止＋gather 步骤 2.5 旁表消费臂＋级联缓存键 rule_seq 维度；DCE 防剥
/// 同 k112 形——#[used] static 字节数组物化 bin 指纹）。
#[used]
#[allow(dead_code)]
static K272_REVERTRULE_FACE: [u8; 23] = *b"ZW-K272-REVERTRULE-FACE";

/// 级联输入声明 random key 展开前 canonical 化（CSS Values 5 §9.4.1）：
/// omitted/auto key 以**原声明属性名**展开（`margin: V1 V2` → `ua-margin-1` /
/// `ua-margin-2` 显式 key），简写拆分后的各 longhand 共享同一显式 key——
/// top/bottom 同值、left/right 同值（§9.4 sharing 属性分量取自原声明）。
/// 展开后（longhand 视图）再展开会以 longhand 名分键——margin-top/bottom
/// 异 seed 语义破（random-computed 语料 shorthand 桶钉面）。非简写声明的
/// canonical 化与 compute 期 omitted 展开 same-seed（单调用 ordinal 双路同 1），
/// 预 canonical 化幂等无害。custom property 与无 random 词声明零改动快路径。
/// <https://drafts.csswg.org/css-values-5/#random-key-simplification>
fn canon_random_inputs(
    input: Vec<(String, String, bool, (u32, u32, u32))>,
) -> Vec<(String, String, bool, (u32, u32, u32))> {
    input
        .into_iter()
        .map(|(prop, val, imp, spec)| {
            if prop.starts_with("--") || !decl_value_has_random(&val) {
                return (prop, val, imp, spec);
            }
            let canon = zero_css_parser::values::canonicalize_random_keys(&val, &prop).unwrap_or(val);
            (prop, canon, imp, spec)
        })
        .collect()
}

/// 样式表规则含 random 函数形声明值（g21 compute 期播种求值的门禁
/// prescan——命中页禁用 style_cache：StyleKey 同键兄弟共享 ComputedStyle，
/// 而 random seed 含元素标识（§9.4 element-scoped/省略 key sharing），第二
/// 兄弟复用第一兄弟求值值即毒化。tree-counting prescan 同型）。
/// <https://drafts.csswg.org/css-values-5/#random-sharing>
fn stylesheet_has_random(rules: &[zero_css_parser::ast::Rule]) -> bool {
    for rule in rules {
        match rule {
            zero_css_parser::ast::Rule::Style(style_rule) => {
                for decl in &style_rule.declarations {
                    if decl_value_has_random(&decl.value) {
                        return true;
                    }
                }
            }
            zero_css_parser::ast::Rule::At(at) => {
                if let zero_css_parser::ast::AtRuleBody::Block(nested) = &at.body
                    && stylesheet_has_random(nested)
                {
                    return true;
                }
            }
            // 其余 @规则（@import/@font-face...）不含声明值。
            _ => {}
        }
    }
    false
}

/// 元素兄弟序位置（CSS Values 5 §tree-counting）：父元素的子**元素**列表中的
/// 1 基序数 + 总数。父为非元素节点（document——根元素路径）或 detached →
/// (1, 1)（规范：根元素序 1、计数 1）；伪元素用 originating element 位置
///（调用方传宿主 element）。子列表遍历 O(兄弟数)，仅树计数页执行。
/// <https://drafts.csswg.org/css-values-5/#tree-counting>
pub fn sibling_position(doc: &Document, element: NodeId) -> (u64, u64) {
    let Some(parent) = doc.parent_node(element) else {
        return (1, 1);
    };
    let mut ordinal = 0u64;
    let mut count = 0u64;
    for child in doc.child_nodes(parent) {
        let Some(node) = doc.get(child) else { continue };
        if matches!(node.kind, NodeKind::Element(_)) {
            count += 1;
            if child == element {
                ordinal = count;
            }
        }
    }
    if ordinal == 0 {
        // element 不在父的元素子列表（detached 等）——规范 (1, 1)。
        (1, 1)
    } else {
        (ordinal, count)
    }
}

/// R4262（CSS Overflow 5 §scroll-buttons）：规则树是否含 `::scroll-button` 选择器
/// （含函数形式）。无则跳过每元素的按钮探针（S10 同型：零成本门禁）。
fn stylesheet_has_scroll_button_rules(rules: &[zero_css_parser::ast::Rule]) -> bool {
    for rule in rules {
        match rule {
            zero_css_parser::ast::Rule::Style(style_rule) => {
                for selector in &style_rule.selectors {
                    if matcher::selector_pseudo_element(selector).is_some_and(|p| p.starts_with("scroll-button")) {
                        return true;
                    }
                }
            }
            zero_css_parser::ast::Rule::At(at) => {
                if let zero_css_parser::ast::AtRuleBody::Block(nested) = &at.body
                    && stylesheet_has_scroll_button_rules(nested)
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// R5054（css-pseudo-4 §highlight-selectors）：规则树是否含 `::selection` 选择器。
/// 通用元素 owner 伪样式存储的零成本门禁（无规则页不逐元素计算）。
fn stylesheet_has_selection_rules(rules: &[zero_css_parser::ast::Rule]) -> bool {
    for rule in rules {
        match rule {
            zero_css_parser::ast::Rule::Style(style_rule) => {
                for selector in &style_rule.selectors {
                    if matcher::selector_pseudo_element(selector).is_some_and(|p| p == "selection") {
                        return true;
                    }
                }
            }
            zero_css_parser::ast::Rule::At(at) => {
                if let zero_css_parser::ast::AtRuleBody::Block(nested) = &at.body
                    && stylesheet_has_selection_rules(nested)
                {
                    return true;
                }
            }
            // 层叠层/条件组规则的内嵌规则列表同属可达作用域——漏递归会使
            // @layer/@supports/@container 内的伪元素规则被页扫描误判缺席、
            // 探针被门禁跳过、伪样式不存储（merge 审查 DF-1）。
            zero_css_parser::ast::Rule::Layer(layer) if stylesheet_has_selection_rules(&layer.rules) => {
                return true;
            }
            zero_css_parser::ast::Rule::Supports(supports) if stylesheet_has_selection_rules(&supports.rules) => {
                return true;
            }
            zero_css_parser::ast::Rule::Container(container) if stylesheet_has_selection_rules(&container.rules) => {
                return true;
            }
            _ => {}
        }
    }
    false
}

/// 伪元素尾名规则在页扫描（S10 同型零成本门禁，P-g2b）：规则树是否含尾部
/// 伪元素名等于 `tail` 的选择器（含嵌套 @块递归，与
/// [`stylesheet_has_selection_rules`] 同口径）。无则每帧一次否定，每元素跳过
/// 对应探针与伪计算——门闭 ⇒ 该尾 collect 候选必空 ⇒ 探测 None/false，逐点
/// 等价（github.com ~1100 条 `:before/:after` 规则使 has_pseudo_rules 恒真，
/// 零 first-letter/first-line/marker 规则页不再每元素白付探针 collect）。
fn stylesheet_has_pseudo_element_rules(rules: &[zero_css_parser::ast::Rule], tail: &str) -> bool {
    for rule in rules {
        match rule {
            zero_css_parser::ast::Rule::Style(style_rule) => {
                for selector in &style_rule.selectors {
                    if matcher::selector_pseudo_element(selector).is_some_and(|p| p == tail) {
                        return true;
                    }
                }
            }
            zero_css_parser::ast::Rule::At(at) => {
                if let zero_css_parser::ast::AtRuleBody::Block(nested) = &at.body
                    && stylesheet_has_pseudo_element_rules(nested, tail)
                {
                    return true;
                }
            }
            // 同 stylesheet_has_selection_rules：Layer/Supports/Container 的
            // 内嵌规则列表漏递归 ⇒ 旗标误 false ⇒ 伪样式不存储（DF-1）。
            zero_css_parser::ast::Rule::Layer(layer) if stylesheet_has_pseudo_element_rules(&layer.rules, tail) => {
                return true;
            }
            zero_css_parser::ast::Rule::Supports(supports)
                if stylesheet_has_pseudo_element_rules(&supports.rules, tail) =>
            {
                return true;
            }
            zero_css_parser::ast::Rule::Container(container)
                if stylesheet_has_pseudo_element_rules(&container.rules, tail) =>
            {
                return true;
            }
            _ => {}
        }
    }
    false
}

/// 样式表是否含 `:has()` 关系伪类选择器（Selectors L4，R2669）。
///
/// 增量样式不安全信号：`:has()` 使**后代变化影响祖先匹配**——只重算变更节点及
/// 后代会漏掉祖先的匹配更新。AST 遍历（含 `:is()`/`:not()`/`:where()` 嵌套）。
fn stylesheet_has_has_selector(rules: &[zero_css_parser::ast::Rule]) -> bool {
    use zero_css_parser::ast::{CompoundSelector, PseudoClassSelector, SubclassSelector};

    fn selector_has(sel: &zero_css_parser::ast::Selector) -> bool {
        fn compound_has(c: &CompoundSelector) -> bool {
            c.subclass_selectors.iter().any(|s| match s {
                SubclassSelector::PseudoClass(pc) => match pc {
                    PseudoClassSelector::Has(_) => true,
                    PseudoClassSelector::Is(list)
                    | PseudoClassSelector::Not(list)
                    | PseudoClassSelector::Where(list) => list.iter().any(selector_has),
                    _ => false,
                },
                _ => false,
            })
        }
        sel.complex.parts.iter().any(|(c, _)| compound_has(c))
    }

    for rule in rules {
        match rule {
            zero_css_parser::ast::Rule::Style(style_rule) if style_rule.selectors.iter().any(selector_has) => {
                return true;
            }
            zero_css_parser::ast::Rule::At(at) => {
                if let zero_css_parser::ast::AtRuleBody::Block(nested) = &at.body
                    && stylesheet_has_has_selector(nested)
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod quirks_tests;

#[cfg(test)]
mod ua_display_tests;

#[cfg(test)]
mod presentational_hint_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod style_cache_tests {
    use super::*;
    use zero_css_parser::ast::{Declaration, Rule, StyleRule};

    #[test]
    fn stylesheet_cache_safe_treats_var_function_case_insensitively() {
        let stylesheet = Stylesheet {
            rules: vec![Rule::Style(StyleRule {
                selectors: vec![],
                declarations: vec![Declaration {
                    property: "color".to_string(),
                    value: "VAR(--color)".to_string(),
                    important: false,
                }],
                apply_expanded: false,
            })],
        };

        assert!(!stylesheet_cache_safe(&[stylesheet]));
    }

    // R3804：兄弟组合器（+ / ~）选择器使样式键缓存失格——StyleKey 只含
    // tag/class/id/parent 链，同键兄弟会错误复用首兄弟的计算样式（`div + div`
    // 对第二 div 不生效实锤；margin-bottom-043 族 / background-026 族 driving）。
    #[test]
    fn stylesheet_cache_safe_rejects_sibling_combinators() {
        for css in ["div + div { color: red; }", "h1 ~ p { color: red; }"] {
            let stylesheet = zero_css_parser::Parser::parse_stylesheet(css);
            assert!(
                !stylesheet_cache_safe(&[stylesheet]),
                "{css} must disable the style-key cache"
            );
        }
        // 父/祖先组合器由 key.parent 链覆盖，保持安全（缓存语义不回退）。
        let descendant = zero_css_parser::Parser::parse_stylesheet("div p { color: red; }");
        assert!(stylesheet_cache_safe(&[descendant]));
        let child = zero_css_parser::Parser::parse_stylesheet("div > p { color: red; }");
        assert!(stylesheet_cache_safe(&[child]));
    }

    /// R4322：不可键父（class/id 外属性，如 style/dir）的子元素 StyleKey 不得跨父
    /// 碰撞——S11 原键 parent=None 使「不同不可键父下的同 tag/class/id 子」共享键，
    /// 后者直接 clone 前者的继承态（`<ul dir=rtl><li>A` 后 `<ul><li>B` 的 B 错误
    /// 继承 A 的 direction=Rtl 实锤；style 属性同理）。parent_node 组件修复后，
    /// 各父下的 li 各自计算，direction 按各自父继承。
    #[test]
    fn style_key_children_of_unkeyable_parents_do_not_collide() {
        let html =
            r#"<ul dir="rtl" style="font: 20px Ahem"><li>one</li></ul><ul style="font: 20px Ahem"><li>two</li></ul>"#;
        let doc = zero_dom::parse_html(html);
        let mut system = StyleSystem::new();
        let styles = system.compute_styles(&doc, &[]);
        let lis = doc.get_elements_by_tag_name("li");
        assert_eq!(lis.len(), 2, "probe setup: two li");
        let d0 = styles.get(&lis[0]).expect("li#0 style").direction.clone();
        let d1 = styles.get(&lis[1]).expect("li#1 style").direction.clone();
        assert_eq!(
            d0,
            property::types::DirectionValue::Rtl,
            "li#0 继承 dir=rtl 父的 direction"
        );
        assert_eq!(
            d1,
            property::types::DirectionValue::Ltr,
            "li#1（无 dir 父）不得复用 li#0 的键缓存继承态（R4322 键碰撞修复）"
        );
    }
}

#[cfg(test)]
mod q_quotes_tests {
    use super::*;

    /// R2246/R2856：resolve_q_quotes 引号对解析——None 无引号；Auto 按内容语言（区域
    /// fallback）解析默认引号；Pairs 取对应 depth（clamp 到末对）。
    #[test]
    fn test_resolve_q_quotes() {
        use property::types::QuotesComputedValue;
        // None → 无引号。
        assert!(
            resolve_q_quotes(&QuotesComputedValue::None, None, 0).is_none(),
            "None 无引号"
        );
        // Auto 无 lang（英语 root）depth 0 → “ ”，depth 1 → ‘ ’。
        let (o, c) = resolve_q_quotes(&QuotesComputedValue::Auto, None, 0).unwrap();
        assert_eq!(o, "\u{201C}", "Auto depth 0 开引号 “");
        assert_eq!(c, "\u{201D}", "Auto depth 0 闭引号 ”");
        let (o, c) = resolve_q_quotes(&QuotesComputedValue::Auto, None, 1).unwrap();
        assert_eq!(o, "\u{2018}", "Auto depth 1 开引号 ‘");
        assert_eq!(c, "\u{2019}", "Auto depth 1 闭引号 ’");
        // R2856：Auto 按内容语言解析（quotes-034 区域 fallback）。
        // fr / fr-FR → « »；de → „ "；fi → " "；ja → 「 」；未知 aa → 英语 root。
        let (o, c) = resolve_q_quotes(&QuotesComputedValue::Auto, Some("fr"), 0).unwrap();
        assert_eq!((o.as_str(), c.as_str()), ("\u{00AB}", "\u{00BB}"), "fr → « »");
        let (o, c) = resolve_q_quotes(&QuotesComputedValue::Auto, Some("fr-FR"), 0).unwrap();
        assert_eq!(
            (o.as_str(), c.as_str()),
            ("\u{00AB}", "\u{00BB}"),
            "fr-FR → fr fallback « »"
        );
        let (o, c) = resolve_q_quotes(&QuotesComputedValue::Auto, Some("de"), 0).unwrap();
        assert_eq!((o.as_str(), c.as_str()), ("\u{201E}", "\u{201C}"), "de → „ “");
        let (o, c) = resolve_q_quotes(&QuotesComputedValue::Auto, Some("fi"), 0).unwrap();
        assert_eq!((o.as_str(), c.as_str()), ("\u{201D}", "\u{201D}"), "fi → ” ”");
        let (o, c) = resolve_q_quotes(&QuotesComputedValue::Auto, Some("ja"), 0).unwrap();
        assert_eq!((o.as_str(), c.as_str()), ("\u{300C}", "\u{300D}"), "ja → 「 」");
        // R5146：zh-Hant 角引号；zh / zh-Hans 弯引号（zh-hans 经前缀 fallback 落 zh）。
        let (o, c) = resolve_q_quotes(&QuotesComputedValue::Auto, Some("zh-Hant"), 0).unwrap();
        assert_eq!((o.as_str(), c.as_str()), ("\u{300C}", "\u{300D}"), "zh-Hant → 「 」");
        let (o, c) = resolve_q_quotes(&QuotesComputedValue::Auto, Some("zh-Hant"), 1).unwrap();
        assert_eq!(
            (o.as_str(), c.as_str()),
            ("\u{300E}", "\u{300F}"),
            "zh-Hant depth 1 → 『 』"
        );
        let (o, c) = resolve_q_quotes(&QuotesComputedValue::Auto, Some("zh"), 0).unwrap();
        assert_eq!((o.as_str(), c.as_str()), ("\u{201C}", "\u{201D}"), "zh → “ ”");
        let (o, c) = resolve_q_quotes(&QuotesComputedValue::Auto, Some("zh-Hans"), 0).unwrap();
        assert_eq!(
            (o.as_str(), c.as_str()),
            ("\u{201C}", "\u{201D}"),
            "zh-Hans → zh fallback “ ”"
        );
        let (o, c) = resolve_q_quotes(&QuotesComputedValue::Auto, Some("aa"), 0).unwrap();
        assert_eq!(
            (o.as_str(), c.as_str()),
            ("\u{201C}", "\u{201D}"),
            "aa 未知 → 英语 root “ ”"
        );
        // fr 嵌套（depth 1）→ ‹ ›（language nested pair）。
        let (o, c) = resolve_q_quotes(&QuotesComputedValue::Auto, Some("fr"), 1).unwrap();
        assert_eq!((o.as_str(), c.as_str()), ("\u{2039}", "\u{203A}"), "fr depth 1 → ‹ ›");
        // 大小写不敏感：DE / FR-fr。
        let (o, _) = resolve_q_quotes(&QuotesComputedValue::Auto, Some("DE"), 0).unwrap();
        assert_eq!(o, "\u{201E}", "DE 大写 → de „");
        let (o, _) = resolve_q_quotes(&QuotesComputedValue::Auto, Some("FR-fr"), 0).unwrap();
        assert_eq!(o, "\u{00AB}", "FR-fr 大小写 → fr «");
        // Pairs → 取对应 depth，clamp 到末对。
        let pairs = QuotesComputedValue::Pairs(vec![
            ("«".to_string(), "»".to_string()),
            ("‹".to_string(), "›".to_string()),
        ]);
        let (o, c) = resolve_q_quotes(&pairs, None, 0).unwrap();
        assert_eq!((o.as_str(), c.as_str()), ("«", "»"), "Pairs depth 0");
        let (o, c) = resolve_q_quotes(&pairs, None, 1).unwrap();
        assert_eq!((o.as_str(), c.as_str()), ("‹", "›"), "Pairs depth 1");
        // depth 超过 Pairs 长度 → clamp 到末对。
        let (o, c) = resolve_q_quotes(&pairs, None, 5).unwrap();
        assert_eq!((o.as_str(), c.as_str()), ("‹", "›"), "Pairs depth 5 clamp");
        // 空 Pairs → 回落按 lang 解析的默认。
        let (o, _) = resolve_q_quotes(&QuotesComputedValue::Pairs(vec![]), Some("fr"), 0).unwrap();
        assert_eq!(o, "\u{00AB}", "空 Pairs 回落 fr 默认 «");
    }

    /// 辅助：在 doc 中按标签名查找首个元素 NodeId。
    fn find_first_tag(doc: &Document, root: NodeId, tag: &str) -> Option<NodeId> {
        if let Some(n) = doc.get(root)
            && let NodeKind::Element(e) = &n.kind
            && e.local_name().eq_ignore_ascii_case(tag)
        {
            return Some(root);
        }
        for child in doc.child_nodes(root) {
            if let Some(found) = find_first_tag(doc, child, tag) {
                return Some(found);
            }
        }
        None
    }

    /// R2246：`<q>text</q>` 经 compute_styles 注入 before_pseudo=“ / after_pseudo=”
    ///（英语默认，经既有 before_pseudo + pipeline 文本节点渲染）。
    #[test]
    fn test_q_element_auto_quotes_default() {
        let doc = zero_dom::parse_html("<html><body><q>hello</q></body></html>");
        let body = doc.root();
        let q = find_first_tag(&doc, body, "q").expect("应找到 <q>");
        let mut sys = StyleSystem::new();
        let styles = sys.compute_styles(&doc, &[]);
        let q_style = styles.get(&q).expect("<q> 应有计算样式");
        let before = q_style.before_pseudo.as_ref().expect("<q> 应注入 before_pseudo");
        assert!(
            matches!(&before.content, property::types::ContentComputedValue::String(s) if s == "\u{201C}"),
            "<q> before_pseudo content 须为 “，got {:?}",
            before.content
        );
        let after = q_style.after_pseudo.as_ref().expect("<q> 应注入 after_pseudo");
        assert!(
            matches!(&after.content, property::types::ContentComputedValue::String(s) if s == "\u{201D}"),
            "<q> after_pseudo content 须为 ”，got {:?}",
            after.content
        );
    }

    /// R2246：`quotes` 属性覆盖默认对（作者声明 `quotes: « »`）。
    #[test]
    fn test_q_element_quotes_property_override() {
        let doc =
            zero_dom::parse_html("<html><head><style>q{quotes:\"«\" \"»\"}</style></head><body><q>x</q></body></html>");
        let body = doc.root();
        let q = find_first_tag(&doc, body, "q").expect("应找到 <q>");
        // 解析样式表
        let css = "q{quotes:\"«\" \"»\"}";
        let stylesheet = zero_css_parser::Parser::parse_stylesheet(css);
        let mut sys = StyleSystem::new();
        let styles = sys.compute_styles(&doc, &[stylesheet]);
        let q_style = styles.get(&q).expect("<q> 应有计算样式");
        let before = q_style.before_pseudo.as_ref().expect("<q> 应注入 before_pseudo");
        assert!(
            matches!(&before.content, property::types::ContentComputedValue::String(s) if s == "«"),
            "quotes:« » 覆盖 → before 须为 «，got {:?}",
            before.content
        );
    }

    /// R2246：嵌套 `<q><q>` — 内层 depth=1 用单引号对（英语默认 depth 1 = ‘ ’）。
    #[test]
    fn test_q_element_nested_depth() {
        let doc = zero_dom::parse_html("<html><body><q>outer <q>inner</q></q></body></html>");
        let body = doc.root();
        // 找到内层 <q>（DFS 最后一个 q = inner）。
        fn find_last_tag(doc: &Document, root: NodeId, tag: &str, found: &mut Option<NodeId>) {
            if let Some(n) = doc.get(root)
                && let NodeKind::Element(e) = &n.kind
                && e.local_name().eq_ignore_ascii_case(tag)
            {
                *found = Some(root);
            }
            for child in doc.child_nodes(root) {
                find_last_tag(doc, child, tag, found);
            }
        }
        let mut inner = None;
        find_last_tag(&doc, body, "q", &mut inner);
        let inner = inner.expect("应找到内层 <q>");
        let mut sys = StyleSystem::new();
        let styles = sys.compute_styles(&doc, &[]);
        let q_style = styles.get(&inner).expect("内层 <q> 应有计算样式");
        let before = q_style.before_pseudo.as_ref().expect("内层 <q> 应注入 before_pseudo");
        assert!(
            matches!(&before.content, property::types::ContentComputedValue::String(s) if s == "\u{2018}"),
            "内层 <q> depth=1 → before 须为 ‘，got {:?}",
            before.content
        );
    }
}

// S11 键域放宽（perf-mem bilibili 装载轮）——WithAttrs 三态钉面：
// ①谓词域（attr 安全 / 伪类-兄弟-var-cq-container 仍排除）；②属性选择器页
// 同构元素按属性值分键（不串色）；③同属性值跨子树复用（命中计数 > 0）；
// ④ 兄弟组合器页整表 Off（不启用键缓存）；⑤ kill-switch 关闭回退两态。
#[cfg(test)]
mod attr_style_key_tests {
    use super::{StyleKeyCacheMode, resolve_style_key_mode, rules_attr_key_safe};
    use crate::StyleSystem;
    use std::collections::HashMap;
    use zero_css_parser::values::ColorValue;
    use zero_dom::{NodeId, parse_html};

    fn stylesheets(css: &str) -> Vec<zero_css_parser::Stylesheet> {
        vec![zero_css_parser::Parser::parse_stylesheet(css)]
    }

    #[test]
    fn attr_key_predicate_domain() {
        assert!(rules_attr_key_safe(
            &stylesheets("div[data-x='1'] p.red{color:red}").remove(0).rules
        ));
        assert!(!rules_attr_key_safe(
            &stylesheets("div:hover{color:red}").remove(0).rules
        ));
        assert!(!rules_attr_key_safe(
            &stylesheets("div + div{color:red}").remove(0).rules
        ));
        assert!(!rules_attr_key_safe(&stylesheets("p{color:var(--x)}").remove(0).rules));
        assert!(!rules_attr_key_safe(&stylesheets("p{width:10cqw}").remove(0).rules));
        // :not/:is 内属性选择器同键依赖 → 收名集判定谓词仍安全。
        assert!(rules_attr_key_safe(
            &stylesheets("p:not([hidden]){color:red}").remove(0).rules
        ));
    }

    #[test]
    fn mode_resolution_domains() {
        let ss = stylesheets("div[data-x='1'] p.red{color:red}");
        let shadow: Vec<crate::ShadowScopeStylesheets> = Vec::new();
        // Base 不安全（attr 选择器）→ 放宽域命中 WithAttrs。
        assert_eq!(
            resolve_style_key_mode(false, true, &ss, &shadow),
            StyleKeyCacheMode::WithAttrs
        );
        // Base 安全 → Base（最小键优先，不放宽）。
        let ss_base = stylesheets("p.red{color:red}");
        assert_eq!(
            resolve_style_key_mode(true, false, &ss_base, &shadow),
            StyleKeyCacheMode::Base
        );
        // 兄弟组合器页整表 Off。
        let ss_sib = stylesheets("div + div{color:red}");
        assert_eq!(
            resolve_style_key_mode(false, false, &ss_sib, &shadow),
            StyleKeyCacheMode::Off
        );
    }

    #[test]
    fn with_attrs_keys_distinct_by_attr_value() {
        // ① 属性选择器页：同结构不同 data-flag 值必须分键（不串色）；② 同值跨子树
        // 复用；③ 伪类页整表 Off 下同结构不串色（旧两态行为兜底）。
        let css = "[data-flag='1'] p.msg{color:rgb(1,2,3)}[data-flag='2'] p.msg{color:rgb(4,5,6)}";
        let html = "<html><head><style>".to_string()
            + css
            + "</style></head><body>"
            + "<section data-flag='1'><p class='msg' id='a'>a</p></section>"
            + "<section data-flag='2'><p class='msg' id='b'>b</p></section>"
            + "<section data-flag='1'><p class='msg' id='c'>c</p></section>"
            + "</body></html>";
        let doc = parse_html(&html);
        let sheets = stylesheets(css);
        let mut sys = StyleSystem::default();
        let styles = sys.compute_styles(&doc, &sheets);
        let color = |id: &str| -> String {
            let nid = doc.query_selector(doc.root(), id).expect(id);
            styles
                .get(&nid)
                .map(|c| match c.color {
                    ColorValue::Rgba(r, g, b, _) => format!("rgb({r},{g},{b})"),
                    _ => format!("{:?}", c.color),
                })
                .unwrap_or_default()
        };
        assert!(color("#a") == "rgb(1,2,3)", "flag=1 → 红 (got {})", color("#a"));
        assert!(color("#b") == "rgb(4,5,6)", "flag=2 → 蓝 (got {})", color("#b"));
        assert_eq!(color("#a"), color("#c"), "同值同结构 → 同色（键复用）");

        // Off 兜底（kill-switch 形态）：伪类页同 tag/class 不同属性不串色。
        let css_pseudo = "p{color:rgb(9,9,9)}p:first-child{color:rgb(1,1,1)}";
        let html_pseudo = "<html><head><style>".to_string()
            + css_pseudo
            + "</style></head><body>"
            + "<div><p id='x'>x</p><p id='y'>y</p></div></body></html>";
        let doc_p = parse_html(&html_pseudo);
        let sheets_p = stylesheets(css_pseudo);
        let styles_p = sys.compute_styles(&doc_p, &sheets_p);
        let cx = |id: &str| -> String {
            let nid = doc_p.query_selector(doc_p.root(), id).expect(id);
            styles_p
                .get(&nid)
                .map(|c| match c.color {
                    ColorValue::Rgba(r, g, b, _) => format!("rgb({r},{g},{b})"),
                    _ => format!("{:?}", c.color),
                })
                .unwrap_or_default()
        };
        assert_ne!(cx("#x"), cx("#y"), "first-child 兄弟位次不得串色");
    }

    // ── WithVars（var() 页放宽）钉面 ──

    use super::rules_var_key_safe;

    #[test]
    fn var_key_predicate_domain() {
        // var()/--* 声明入安全域（本放宽的核心解锁面）。
        assert!(rules_var_key_safe(
            &stylesheets(":root{--c:red}p{color:var(--c)}").remove(0).rules
        ));
        assert!(rules_var_key_safe(
            &stylesheets("[data-t='dark']{--c:blue}body{color:var(--c)}")
                .remove(0)
                .rules
        ));
        // 排除域维持：兄弟组合器/cq/@container/attr() 值/`:lang`（lang 属性键外）。
        assert!(!rules_var_key_safe(&stylesheets("div + p{color:red}").remove(0).rules));
        assert!(!rules_var_key_safe(&stylesheets("p{width:10cqw}").remove(0).rules));
        assert!(!rules_var_key_safe(
            &stylesheets("p{color:attr(data-x)}").remove(0).rules
        ));
        assert!(!rules_var_key_safe(
            &stylesheets("p:lang(zh){color:red}").remove(0).rules
        ));
        // 恒不匹配/per-pass 冻结态伪类入安全域（matcher R 索引跳过门同名集）。
        assert!(rules_var_key_safe(&stylesheets("p:hover{color:red}").remove(0).rules));
        assert!(rules_var_key_safe(&stylesheets("p:focus{color:red}").remove(0).rules));
        assert!(rules_var_key_safe(&stylesheets("p:target{color:red}").remove(0).rules));
        // 兄弟位次伪类由 positional 门单独判定（谓词允许 + own-sibling-index 入键）。
        assert!(rules_var_key_safe(
            &stylesheets("p:first-child{color:red}").remove(0).rules
        ));
    }

    #[test]
    fn mode_resolution_var_gate() {
        let shadow: Vec<crate::ShadowScopeStylesheets> = Vec::new();
        let ss_var = stylesheets(":root{--c:red}p{color:var(--c)}");
        // var 页 + var_eligible=true → WithVars；false（如 @property 注册）→ Off。
        assert_eq!(
            resolve_style_key_mode(false, true, &ss_var, &shadow),
            StyleKeyCacheMode::WithVars
        );
        assert_eq!(
            resolve_style_key_mode(false, false, &ss_var, &shadow),
            StyleKeyCacheMode::Off
        );
        // attr 页 var_eligible=true 仍走 WithAttrs（最小键优先）。
        let ss_attr = stylesheets("div[data-x='1'] p.red{color:red}");
        assert_eq!(
            resolve_style_key_mode(false, true, &ss_attr, &shadow),
            StyleKeyCacheMode::WithAttrs
        );
    }

    #[test]
    fn with_vars_custom_prop_resolution_pinned() {
        // ① :root 自定义属性 + var() 引用 → 两树解析正确；
        // ② 子树级自定义属性覆写（[data-t] 声明 --c）→ 分键不串色；
        // ③ 内联 style 自定义属性（style 属性在键）→ 祖先差异分键。
        let css = ":root{--c:rgb(0,128,0)}p.msg{color:var(--c)}[data-t='dark']{--c:rgb(0,0,128)}";
        let html = "<html><head><style>".to_string()
            + css
            + "</style></head><body>"
            + "<p class='msg' id='a'>a</p>"
            + "<section data-t='dark'><p class='msg' id='b'>b</p></section>"
            + "<section><p class='msg' id='c'>c</p></section>"
            + "</body></html>";
        let doc = parse_html(&html);
        let sheets = stylesheets(css);
        let mut sys = StyleSystem::default();
        let styles = sys.compute_styles(&doc, &sheets);
        let color = |id: &str| -> String {
            let nid = doc.query_selector(doc.root(), id).expect(id);
            styles
                .get(&nid)
                .map(|c| match c.color {
                    ColorValue::Rgba(r, g, b, _) => format!("rgb({r},{g},{b})"),
                    _ => format!("{:?}", c.color),
                })
                .unwrap_or_default()
        };
        assert!(color("#a") == "rgb(0,128,0)", ":root var 解析 (got {})", color("#a"));
        assert!(
            color("#c") == "rgb(0,128,0)",
            "无覆写子树继承 root (got {})",
            color("#c")
        );
        assert!(
            color("#b") == "rgb(0,0,128)",
            "data-t 覆写子树分键 (got {})",
            color("#b")
        );

        // 内联 style 自定义属性差异 → 祖先 style 属性差异入键，不串色。
        let css2 = "p.msg{color:var(--c)}";
        let html2 = "<html><head><style>".to_string()
            + css2
            + "</style></head><body>"
            + "<div style='--c:rgb(255,0,0)'><p class='msg' id='r'>r</p></div>"
            + "<div style='--c:rgb(0,0,255)'><p class='msg' id='u'>u</p></div>"
            + "</body></html>";
        let doc2 = parse_html(&html2);
        let sheets2 = stylesheets(css2);
        let styles2 = sys.compute_styles(&doc2, &sheets2);
        let color2 = |id: &str| -> String {
            let nid = doc2.query_selector(doc2.root(), id).expect(id);
            styles2
                .get(&nid)
                .map(|c| match c.color {
                    ColorValue::Rgba(r, g, b, _) => format!("rgb({r},{g},{b})"),
                    _ => format!("{:?}", c.color),
                })
                .unwrap_or_default()
        };
        assert!(color2("#r") == "rgb(255,0,0)", "内联 --c 红 (got {})", color2("#r"));
        assert!(color2("#u") == "rgb(0,0,255)", "内联 --c 蓝 (got {})", color2("#u"));
    }
}
