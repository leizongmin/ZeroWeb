//! HTML/CSS 资源提取族（从 `mod.rs` 抽出，run-rules §5 文件大小控制）。
//!
//! 含 `extract_stylesheet_hrefs` / `extract_page_scripts` / `extract_img_resources` /
//! `extract_font_faces` / `extract_import_urls` / `extract_css_image_urls` /
//! `extract_html_style_text` 等纯解析函数（复用 `zero_dom` / `zero_css_parser`，
//! engine 不直接耦合网络）。`mod.rs` 经 `pub use extract::*;` 复用 + 保
//! `zero_engine::*` 外部路径；私有 helper 仅供族内，`strip_cdata` 例外（`pub`，
//! 供 `mod.rs::inject_print_page_dividers` 复用）。

use std::cmp::Ordering;
use std::collections::HashSet;

/// link `type` 属性候选门（HTML §the-link-element candidate stylesheet）：type 缺失或
/// 空串 = 无提示照常候选；非空则须规范化（trim → `;` 前参数段剥离 → ASCII 小写）后
/// 等于 `text/css` 才候选，否则不抓取不应用（chromium 同——`type="application/javascript"`
/// / 无 `/` 非法 MIME / `text/cssDEF` 变体均不加载）。三个 extract 函数与 webview/
/// runner 装载路径共判（s315 driving：link-type-attribute match 页）。
/// https://html.spec.whatwg.org/multipage/links.html#link-type-stylesheet
pub fn link_type_allows_stylesheet(type_attr: Option<&str>) -> bool {
    match type_attr {
        None => true,
        Some(t) if t.trim().is_empty() => true,
        Some(t) => t
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .eq_ignore_ascii_case("text/css"),
    }
}

/// 文档基准 URL 的 `<base href>` 原始值（HTML §document-base-url：文档序首个带
/// href 的 base 元素；href 空 = 无效回落文档 URL）。返回 raw value——join 语义由
/// 调用方按自身基准形态落实（`Url::join` / `Path::join`），engine 不耦合网络。
/// 既有 `script_effective_base_urls` 同款语义的样式表面（s315 driving：
/// stylesheet-with-base match 页）。
/// https://html.spec.whatwg.org/multipage/urls-and-fetching.html#document-base-url
pub fn extract_document_base_href(html: &str) -> Option<String> {
    let doc = zero_dom::parse_html(html);
    doc.get_elements_by_tag_name("base")
        .into_iter()
        .find_map(|id| doc.get_attribute(id, "href"))
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
}

/// 提取 HTML 中所有 `<link rel="stylesheet" href="...">` 的 href 原始值。
///
/// 用于 URL 导航路径下外链样式表的加载（goal doc P1 缺口「外部样式表加载缺失」）：
/// `collect_stylesheets` 仅收集调用方传入 CSS 与文档内 `<style>`，不抓取 `<link>`。
/// 本函数复用 `zero_dom` 解析（DOM 精确，区别于脆弱的正则扫描），返回原始 href
/// 字符串（可能是相对路径）；URL 解析与网络抓取由调用方（webview 层，持有 base URL
/// 与 http client）负责，保持 engine 不直接耦合网络。
///
/// - `rel` 以空白拆分后任一 token 等于 `stylesheet`（大小写不敏感）即匹配，
///   覆盖 `rel="stylesheet"` 与 `rel="stylesheet preload"` 等写法。
/// - 空 href 与 `rel` 不含 stylesheet 的 link（如 icon / preload 非 stylesheet）被忽略。
pub fn extract_stylesheet_hrefs(html: &str) -> Vec<String> {
    extract_stylesheet_links(html)
        .into_iter()
        .map(|(href, _media)| href)
        .collect()
}

/// [`extract_stylesheet_hrefs`] 的 media 属性携带变体（s161）：返回 `(href 原始值,
/// media 属性原文)`（属性缺失 = 空串）。供 webview 外链样式表加载路径做 media 门
/// （media 不匹配环境 → 表仍取回语义上前端不并入级联——spec processing the media
/// attribute）。rel/href 门与 [`extract_stylesheet_hrefs`] 完全一致。
/// https://html.spec.whatwg.org/multipage/semantics.html#processing-the-media-attribute
pub fn extract_stylesheet_links(html: &str) -> Vec<(String, String)> {
    let doc = zero_dom::parse_html(html);
    let mut links = Vec::new();
    for link_id in doc.get_elements_by_tag_name("link") {
        let rel = doc.get_attribute(link_id, "rel").unwrap_or_default();
        let is_stylesheet = rel.split_whitespace().any(|t| t.eq_ignore_ascii_case("stylesheet"));
        if !is_stylesheet {
            continue;
        }
        if !link_type_allows_stylesheet(doc.get_attribute(link_id, "type").as_deref()) {
            continue;
        }
        if let Some(href) = doc.get_attribute(link_id, "href") {
            let href = href.trim();
            if !href.is_empty() {
                let media = doc.get_attribute(link_id, "media").unwrap_or_default();
                links.push((href.to_string(), media));
            }
        }
    }
    links
}

/// s174：link 元素位次结构路径锚定变体（webview 静态外链 CSS entries 化）——返回
/// `(位次结构路径, href 原始值, media 属性原文, nonce 属性值)`，文档序。rel/href 门
/// 与 [`extract_stylesheet_links`] 完全一致；路径形态与 engine
/// `structural_path_selector` 逐字同约定（每段 `tag:nth-child(pos)`、pos 为 1-based
/// 元素序、`" > "` 连接、根元素 `:nth-child(1)`），collector 侧 `find_by_selector`
/// 对该形态走 t8b fastpath。静态发布与 render 同 parser 同输入 → 位次一致可锚定；
/// 页脚本改动树后的漂移按 collector 未锚定尾接语义保留（在册）。
/// 刀rpcsp-ss：nonce 携带（4 段）——CSP link stylesheet 门穿 nonce（style-src
/// nonce 源对 sheet 加载面放行，style-src-stylesheet-nonce-allowed 语料判据）。
pub fn extract_stylesheet_link_anchors(html: &str) -> Vec<(String, String, String, Option<String>)> {
    let doc = zero_dom::parse_html(html);
    let mut links = Vec::new();
    for link_id in doc.get_elements_by_tag_name("link") {
        let rel = doc.get_attribute(link_id, "rel").unwrap_or_default();
        let is_stylesheet = rel.split_whitespace().any(|t| t.eq_ignore_ascii_case("stylesheet"));
        if !is_stylesheet {
            continue;
        }
        if !link_type_allows_stylesheet(doc.get_attribute(link_id, "type").as_deref()) {
            continue;
        }
        if let Some(href) = doc.get_attribute(link_id, "href") {
            let href = href.trim();
            if !href.is_empty() {
                let media = doc.get_attribute(link_id, "media").unwrap_or_default();
                let nonce = doc.get_attribute(link_id, "nonce").filter(|n| !n.is_empty());
                let Some(sel) = positional_structural_path(&doc, link_id) else {
                    continue;
                };
                links.push((sel, href.to_string(), media, nonce));
            }
        }
    }
    links
}

/// s174：零 dom 元素的位次结构路径（形态同 engine `structural_path_selector`——
/// 该函数工作在 engine 桥的 live 文档上；本 helper 服务静态发布侧的解析期锚定，
/// 两树同 parser 产出故位次一致）。非元素（root 伪节点/文本）父链终止即以当前
/// 元素收根段；非元素输入返 None。
fn positional_structural_path(doc: &zero_dom::Document, node: zero_dom::NodeId) -> Option<String> {
    let mut segments: Vec<String> = Vec::new();
    let mut cur = node;
    loop {
        let nd = doc.get(cur)?;
        let zero_dom::NodeKind::Element(e) = &nd.kind else {
            return None;
        };
        let tag = e.local_name().to_string();
        let parent_elem = nd.parent.and_then(|p| match doc.get(p).map(|n| &n.kind) {
            Some(zero_dom::NodeKind::Element(_)) => Some(p),
            _ => None,
        });
        match parent_elem {
            Some(parent) => {
                let pd = doc.get(parent)?;
                // `:nth-child(pos)` 按元素序（1-based，只数元素兄弟——文本/注释不计）。
                let is_elem =
                    |c: &zero_dom::NodeId| matches!(doc.get(*c).map(|n| &n.kind), Some(zero_dom::NodeKind::Element(_)));
                let pos = pd
                    .children
                    .iter()
                    .take_while(|c| **c != cur)
                    .filter(|c| is_elem(c))
                    .count()
                    + 1;
                segments.push(format!("{tag}:nth-child({pos})"));
                cur = parent;
            }
            None => {
                // 根元素（无元素父 = <html>）。
                segments.push(format!("{tag}:nth-child(1)"));
                break;
            }
        }
    }
    segments.reverse();
    Some(segments.join(" > "))
}

/// 页面脚本来源：内联文本或 `<script src>` 原始值。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageScript {
    /// 内联经典脚本。
    Inline(String),
    /// 外链经典脚本 `src`（可能为相对 URL）。
    External(String),
    /// 内联 ES module。
    InlineModule(String),
    /// 外链 ES module `src`（可能为相对 URL）；`integrity` 为 SRI 属性原文（s107——
    /// 顶层模块取回后校验面；classic 外链脚本未建模，FIXME 挂账）。
    ExternalModule {
        /// `src` 属性原文（SVG script 为 href/xlink:href）。
        src: String,
        /// `integrity` 属性原文（空格分隔 integrity metadata，空属性归 None）。
        integrity: Option<String>,
    },
}

/// 解析器插入脚本的调度分类（spec prepare-the-script-element 的 parser-inserted
/// 时序面）：classic 无 defer = parse 位同步执行；`defer` classic 与 module 无
/// `async` = 文档解析完后按文档序执行（deferred 列表——module 脚本隐式 defer）；
/// module 带 `async` = 尽快就绪即执行（asap 列表——本引擎暂按 parse 位/取回完成
/// 执行，s342 未动）。classic 的 `async` 属性本引擎未建模（同 Blocking 槽）。
/// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptSched {
    /// parse 位同步执行（batch 文档序槽）。
    Blocking,
    /// 文档解析完后按文档序执行（deferred 列表——`defer` classic 与无 `async`
    /// module；runner 侧移 batch 尾执行）。
    Deferred,
    /// module 带 `async`——尽快就绪即执行（当前行为同 Blocking 槽，s343 面挂账）。
    AsyncModule,
}

/// HTML「ASCII whitespace」剥离（TAB/LF/FF/CR/SPACE）——s93（classic 脚本属性面）：spec 剥离
/// 仅此五种，不含 Unicode White_Space 充数；旧 `str::trim` 连 \x0B/\x85/\xA0 等一起剥，
/// `type="text/javascript\x0B"` 被误判为 JS 执行（WPT script-type-whitespace 5F 红因）。
/// https://html.spec.whatwg.org/multipage/infrastructure.html#ascii-whitespace
fn trim_ascii_html_ws(s: &str) -> &str {
    s.trim_matches(|c: char| matches!(c, '\t' | '\n' | '\x0C' | '\r' | ' '))
}

/// HTML §scripting languages：JavaScript MIME type essence 集合全表（16 项——含
/// legacy text/javascript1.0-1.5 / text/jscript / text/livescript / x- 变体）。
/// essence match = 值剥首尾 ASCII whitespace 后 ASCII case-insensitive **等值**于
/// 集合成员，无参数语法：`text/javascript;charset=UTF-8` 不是 essence match →
/// data block 不执行（语料 script-type-and-language-with-params 判据；MIME 参数
/// 剥离属 mimesniff 解析，spec 此处是字符串比对）。
/// https://html.spec.whatwg.org/multipage/scripting.html#javascript-mime-type
const JS_MIME_ESSENCE_TYPES: [&str; 16] = [
    "application/ecmascript",
    "application/javascript",
    "application/x-ecmascript",
    "application/x-javascript",
    "text/ecmascript",
    "text/javascript",
    "text/javascript1.0",
    "text/javascript1.1",
    "text/javascript1.2",
    "text/javascript1.3",
    "text/javascript1.4",
    "text/javascript1.5",
    "text/jscript",
    "text/livescript",
    "text/x-ecmascript",
    "text/x-javascript",
];

/// 脚本 type 判 JS（HTML prepare-the-script-element：type 字面空串或缺省 → type
/// string = "text/javascript" → classic；否则 type string essence match → classic，
/// module 形态 → module（既有剥白口径不动）；余为 data block 不执行。s113：旧
/// `ends_with("javascript")` 子串放行 bare `javascript` / `text/javascript1.8` /
/// `\0` 沾染非法 type（语料 script-type-and-language-js 解析插入面 1 缺口），
/// 16 集合收窄后与动态面 `_zwScriptTypeClassify` 同表）。
/// pub（s110）：runner 投递面 `inline_local_scripts` 对非 JS type 外链单元按同判据整段
/// 透传（data-inline 改写剥 src，mutation 重触发面须保 src 语义）。
/// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
pub fn script_type_is_javascript(type_attr: Option<&str>) -> bool {
    match type_attr {
        None => true,
        // 字面空串（剥白区分轨：type=" " 推导串为原值，剥后空串不在集合 → data block，
        // 语料 testTypeShouldNotRun(" ")）。
        Some("") => true,
        Some(t) => {
            JS_MIME_ESSENCE_TYPES
                .iter()
                .any(|m| trim_ascii_html_ws(t).eq_ignore_ascii_case(m))
                || script_is_module(Some(t))
        }
    }
}

/// 脚本 type 判 module（同上步骤：剥首尾 ASCII whitespace 后 ASCII case-insensitive 匹配 `module`）。
fn script_is_module(type_attr: Option<&str>) -> bool {
    type_attr
        .map(|t| trim_ascii_html_ws(t).eq_ignore_ascii_case("module"))
        .unwrap_or(false)
}

/// `nomodule` 门（s94，nomodule face）：元素带 `nomodule` 内容属性且类型为 classic → prepare
/// 中止不执行（支持 module 脚本的 UA 压制 nomodule classic 脚本，含内联/外链/动态插入）；
/// module 脚本不受 nomodule 影响（语料 module/nomodule-attribute：module+nomodule 照跑）。
/// bool 属性按内容属性在场判定，值无意义。
/// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
fn script_suppressed_by_nomodule(nomodule_present: bool, is_module: bool) -> bool {
    nomodule_present && !is_module
}

/// `for`/`event` 门（s94，for-event face）：classic 脚本**同时**带 `for` 与 `event` 内容属性
/// 时，两值各剥首尾 ASCII whitespace 后 `for` 须 ASCII case-insensitive 匹配 `window`、
/// `event` 须 ASCII case-insensitive 匹配 `onload` 或 `onload()`，否则中止不执行；
/// 任一属性缺失则本步骤跳过照常执行（语料单属性臂 true）。NBSP 等非 ASCII 空白不剥
///（语料 `for="window\u{00A0}"` 臂 false）。
/// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
fn script_blocked_by_for_event(for_attr: Option<&str>, event_attr: Option<&str>) -> bool {
    let (Some(for_v), Some(event_v)) = (for_attr, event_attr) else {
        return false;
    };
    let for_v = trim_ascii_html_ws(for_v);
    let event_v = trim_ascii_html_ws(event_v);
    !(for_v.eq_ignore_ascii_case("window")
        && (event_v.eq_ignore_ascii_case("onload") || event_v.eq_ignore_ascii_case("onload()")))
}

/// 判断节点是否位于 `<template>` 子树内（R328——template 内容 inert，脚本不执行）。
fn is_inside_template(doc: &zero_dom::Document, mut id: zero_dom::NodeId) -> bool {
    while let Some(parent) = doc.parent_node(id) {
        if doc.is_template_element(parent) {
            return true;
        }
        id = parent;
    }
    false
}

/// 按文档顺序提取 `<script>` 内联文本与 `src`。
pub fn extract_page_scripts(html: &str) -> Vec<PageScript> {
    extract_page_scripts_indexed(html).into_iter().map(|(s, _)| s).collect()
}

/// 与 [`extract_page_scripts`] 相同，但每个条目附带该 `<script>` 在**所有** `<script>` 元素中的序号
///（含非 JS 类型脚本，如 `<script type="application/json">`）。
///
/// 该序号与 shim `document.getElementsByTagName('script')` 的返回序对齐——后者按文档序返回
/// 全部 `<script>` 元素（不论 type），故宿主在执行 classic 脚本前后据此序号设/清
/// `document.currentScript`（HTML §4.11.3.1：classic 脚本执行期间 currentScript 指向自身元素）。
/// 序号在过滤**之前**递增（每遇一个 `<script>` 即 +1），确保与 `getElementsByTagName('script')` 一一对应。
pub fn extract_page_scripts_indexed(html: &str) -> Vec<(PageScript, usize)> {
    extract_page_scripts_sched(html)
        .into_iter()
        .map(|(script, idx, _)| (script, idx))
        .collect()
}

/// 与 [`extract_page_scripts_indexed`] 相同，且每条目附解析器插入调度分类
/// [`ScriptSched`]（s342：runner 侧按分类把 deferred 条目移 batch 尾——spec
/// 文档解析完后按文档序执行面）。
pub fn extract_page_scripts_sched(html: &str) -> Vec<(PageScript, usize, ScriptSched)> {
    let doc = zero_dom::parse_html(html);
    let mut scripts = Vec::new();
    let mut script_ids = Vec::new();
    for (this_idx, script_id) in doc.get_elements_by_tag_name("script").into_iter().enumerate() {
        let type_attr = doc.get_attribute(script_id, "type");
        if !script_type_is_javascript(type_attr.as_deref()) {
            continue;
        }
        // R328（js-dom M4）：`<template>` 内容是 inert DocumentFragment（spec HTML
        // §the-template-element——内容文档 "scripts are not executed"）。html5ever 的
        // `get_template_contents` 暂返 template 元素自身，脚本留在文档树内；
        // `get_elements_by_tag_name` 全树 DFS 不跳过 template 子树，此前把 template
        // 内联脚本当页面脚本执行——WPT remove-next-sibling-during-replace-with 的
        // template 脚本在测试体前运行、抢先把 `<b>` 摘除（测试体
        // `container.querySelector('script')` 因 template 内 script 的 remove mutation
        // 与查询叠加而 miss → "Cannot read properties of null"）。序号计数不受影响：
        // this_idx 在过滤前递增，与 `getElementsByTagName('script')` 一一对应。
        // https://html.spec.whatwg.org/multipage/scripting.html#the-template-element
        if is_inside_template(&doc, script_id) {
            continue;
        }
        // k434：SVG script 执行纪律——SVG script 仅在 appropriate `</script>` end
        // tag / self-closing 闭合时执行；HTML breakout、父级 end tag 跨层闭合与 EOF
        // 不闭合三面同为「树上存在 script 元素」，DOM 同形树形不可辨——树构建器
        // （html5ever-local）按规范闭合时点经哨兵属性落 zero-dom 侧表
        // （svg_script_closed），未闭合标记面不投递执行（序号计数不受影响，
        // this_idx 过滤前已递增，与 shim getElementsByTagName('script') 对齐不变）。
        // https://html.spec.whatwg.org/multipage/parsing.html#parsing-main-inforeign
        // https://html.spec.whatwg.org/multipage/webappapis.html#execute-the-script-element
        if doc
            .get(script_id)
            .map(|n| match n {
                zero_dom::NodeData {
                    kind: zero_dom::NodeKind::Element(e),
                    ..
                } => e.namespace() == "http://www.w3.org/2000/svg",
                _ => false,
            })
            .unwrap_or(false)
            && !doc.svg_script_closed(script_id)
        {
            continue;
        }
        let is_module = script_is_module(type_attr.as_deref());
        // s94（nomodule / for-event 双门）：HTML prepare 步骤——nomodule 压制 classic
        //（module 不受影响）；for/event 双属性在场的 window/onload 门（classic 限定）。
        // 两门在提取期跳过 = 不投递执行；序号计数不受影响（this_idx 过滤前已递增，
        // 与 shim getElementsByTagName('script') 对齐不变）。
        // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
        if script_suppressed_by_nomodule(doc.get_attribute(script_id, "nomodule").is_some(), is_module) {
            continue;
        }
        if !is_module
            && script_blocked_by_for_event(
                doc.get_attribute(script_id, "for").as_deref(),
                doc.get_attribute(script_id, "event").as_deref(),
            )
        {
            continue;
        }
        // R5005（html-syntax-compat M4 残差重归因）：SVG `<script href=…>`（SVG2 外部
        // 脚本引用——HTML script 用 src，SVG script 用 href/xlink:href）此前只查 src →
        // WPT unclosed-svg-script 的 self-closing 变体不执行。仅 SVG 命名空间元素
        // 降级查 href（HTML script 无 href 属性，不放宽无效标记形态）。
        let src_attr = if doc
            .get(script_id)
            .map(|n| match n {
                zero_dom::NodeData {
                    kind: zero_dom::NodeKind::Element(e),
                    ..
                } => e.namespace() == "http://www.w3.org/2000/svg",
                _ => false,
            })
            .unwrap_or(false)
        {
            doc.get_attribute(script_id, "href")
                .or_else(|| doc.get_attribute(script_id, "src"))
        } else {
            doc.get_attribute(script_id, "src")
        };
        // s342：defer/async 属性 → 解析器插入调度分类（spec prepare-the-script-element
        // 时序面；module 的 defer 属性为 no-op——module 无 async 即隐式 defer）。
        // classic 的 defer 仅外链生效：parser-inserted 无 src classic 一律立即执行
        //（defer no-op，execution-timing/090 实测形态）。
        // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
        let sched = if is_module {
            if doc.get_attribute(script_id, "async").is_some() {
                ScriptSched::AsyncModule
            } else {
                ScriptSched::Deferred
            }
        } else if doc.get_attribute(script_id, "defer").is_some()
            && src_attr.as_deref().is_some_and(|s| !s.trim().is_empty())
        {
            ScriptSched::Deferred
        } else {
            ScriptSched::Blocking
        };
        if let Some(src) = src_attr {
            let src = src.trim();
            // 刀k269 S13：runner 装配投递单元 DOM 保真形（`src` 原文回灌＋`data-zw-inlined`
            // 标记——s261 面升级）按**内联体**分类，不走外链取回（装配体 = 语料原文，
            // host 再取回即双执行）。生产页无该标记（runner 装配专用），零影响。
            let zw_inlined = doc.get_attribute(script_id, "data-zw-inlined").is_some();
            if src.is_empty() || zw_inlined {
                // s106（SVG script href 空串面）：外链形态成立即不落内联臂——SVG
                // script 带 href/xlink:href（含空串）为外链引用，空 URL 取回失败不
                // 执行内联体（WPT execution-timing/137：assert_unreached 须不可达）。
                // HTML script src="" 维持旧内联回落（无语料判据，不扩大）。
                // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
                if doc.get(script_id).is_some_and(|n| {
                    matches!(
                        n,
                        zero_dom::NodeData {
                            kind: zero_dom::NodeKind::Element(e),
                            ..
                        } if e.namespace() == "http://www.w3.org/2000/svg"
                    )
                }) {
                    continue;
                }
            } else {
                if is_module {
                    // s107（SRI）：integrity 属性随外链模块携带——webview 取回后按
                    // integrity metadata 校验（mismatch → 网络错误语义，元素 fire error
                    // + 体不执行）。classic 外链脚本未建模（无语料判据，FIXME）。
                    // https://html.spec.whatwg.org/multipage/semantics.html#integrity-metadata-attribute
                    let integrity = doc
                        .get_attribute(script_id, "integrity")
                        .map(|v| v.trim().to_string())
                        .filter(|v| !v.is_empty());
                    scripts.push((
                        PageScript::ExternalModule {
                            src: src.to_string(),
                            integrity,
                        },
                        this_idx,
                        sched,
                    ));
                } else {
                    scripts.push((PageScript::External(src.to_string()), this_idx, sched));
                }
                script_ids.push(script_id);
                continue;
            }
        }
        // s106（脚本源 = child text content）：spec prepare-the-script-element 的
        // source text = script 元素**直接子**文本节点拼接（child text content），非
        // textContent 递归语义——SVG script（foreign content 按 markup 解析）可嵌套
        // script 子元素，递归版把嵌套脚本文本吞进外层源致 SyntaxError（138/139/143）。
        // HTML script 内容为 raw text 仅文本子节点，二者恒等（零行为变化）。
        // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
        if let Some(raw) = doc.child_text_content(script_id) {
            // XHTML 脚本常以 `<![CDATA[ ... ]]>` 包裹；html5ever 按 HTML 模式解析会把 CDATA
            // 标记作为文本保留。若不剥离，传给 JS 引擎会触发 `SyntaxError: Unexpected token '<'`
            // 致整个脚本失效（函数未定义 → onload 回调再抛 ReferenceError）。CSS21 测试套件
            // 大量 .xht 用 CDATA 包裹脚本（insert-* 动态簇等）。兼容两种写法：裸 `<![CDATA[`
            //（占绝大多数）与 `//<![CDATA[`（JS 注释隐藏，HTML/XHTML 双兼容）。
            let code = strip_script_cdata(raw.trim()).trim();
            // spec 空源判定 = source text is the empty string——source text 是
            // child text content **原文**，无空白剥离：纯空白体
            // `<script>\n  </script>` 非空串，进交付集执行 no-op 并置
            // already-started（s349 预盖章同批），后续 appendChild 注入文本的
            // re-prepare 被 already-started 挡住不执行（execution-timing/057 判据）。
            // 旧 trim 口径把空白体当空源排除出交付集，append 后 re-prepare 无章可
            // 挡按 LIVE 融合文本执行注入码（057 P2F——6e76a6d03 _realTag 末段自证
            // 修正 part01 childList 臂 tag 门后暴露：此前错 tag HTML 恰好让门不放
            // 行，靠错误掩蔽 Pass）。执行体仍取 trim 后的 code（执行 "\n  " 与 ""
            // 等效 no-op，交付体不膨胀）；145 形真空体（""）不进交付集不盖章——
            // 补文本仍可触发（056 判据保持）。伴生表（script_csp_info/base_urls/
            // first_code_lines）均全量 script 元素序空间，本处膨胀零错位。
            // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
            if !code.is_empty() || !raw.is_empty() {
                if is_module {
                    scripts.push((PageScript::InlineModule(code.to_string()), this_idx, sched));
                } else {
                    scripts.push((PageScript::Inline(code.to_string()), this_idx, sched));
                }
                script_ids.push(script_id);
            }
        }
    }
    // s106（SVG script 嵌套 end-tag 序）：foreign content 按 markup 解析，SVG script
    // 可嵌套 script 子元素（WPT execution-timing 138/139/140）——parser-inserted 脚本
    // 于自身 end tag 完成时执行，子脚本 end tag 先闭合先执行。提取为 pre-order（父先
    // 子后），按「pre-order 先行者是后行者祖先 → 后行者先行」重排为 end-tag 序（区间
    // 序，传递一致）。HTML script 内容为 raw text 无元素子节点，无嵌套时序不变；
    // this_idx 仍为全体 script 元素 pre-order 序（与 shim getElementsByTagName('script')
    // 对齐），执行序与序号解耦。
    // https://html.spec.whatwg.org/multipage/syntax.html#the-rules-for-parsing-tokens-in-foreign-content
    let mut entries: Vec<(zero_dom::NodeId, usize, PageScript, ScriptSched)> = scripts
        .into_iter()
        .zip(script_ids)
        .map(|((script, idx, sched), id)| (id, idx, script, sched))
        .collect();
    entries.sort_by(|a, b| match a.1.cmp(&b.1) {
        Ordering::Equal => Ordering::Equal,
        Ordering::Less => {
            if is_ancestor(&doc, a.0, b.0) {
                Ordering::Greater
            } else {
                Ordering::Less
            }
        }
        Ordering::Greater => {
            if is_ancestor(&doc, b.0, a.0) {
                Ordering::Less
            } else {
                Ordering::Greater
            }
        }
    });
    entries
        .into_iter()
        .map(|(_, idx, script, sched)| (script, idx, sched))
        .collect()
}

/// 判 `anc` 是否 `desc` 的祖先（沿父链上行）——脚本 end-tag 排序用。
fn is_ancestor(doc: &zero_dom::Document, anc: zero_dom::NodeId, desc: zero_dom::NodeId) -> bool {
    let mut current = doc.parent_node(desc);
    while let Some(node) = current {
        if node == anc {
            return true;
        }
        current = doc.parent_node(node);
    }
    false
}

/// 源码级 `<script>` 文本块（刀k324 document.write 尾合并——写脚本后的源尾切片
/// 数据面）。`text_start..text_end` 为脚本 RAWTEXT 区间，`after_close` 为闭合
/// 标签 `>` 之后的字节偏移（源尾切片起点）。
pub struct ScriptSourceBlock {
    /// 脚本 RAWTEXT 起始偏移（开标签 `>` 后）。
    pub text_start: usize,
    /// 脚本 RAWTEXT 结束偏移（`</script` 的 `<` 处；未闭合至文档尾）。
    pub text_end: usize,
    /// 闭合标签 `>` 后偏移。
    pub after_close: usize,
}

/// 源码级 `<script>` 文本块扫描——逐字节模拟 tokenizer 的 tag/comment 迁移，在
/// 静态解析所消费的同一字节流上定位每个 `<script>` 开标签的 RAWTEXT 区间与
/// `</script>` 后位置。序与静态 DOM 的 `getElementsByTagName('script')` 文档序
/// 对齐（注释内标签跳过；`<template>` 子树照常计数——get_elements_by_tag_name
/// 全树 DFS 同面）。
///
/// 已知不精确面（消费侧 probe 全等验证兜底，不匹配回 None 退现行臂）：RCDATA
///（title/textarea）与 noscript RAWTEXT 内的 `<script>` 字面量入 DOM 前已吞为
/// 文本（幻影块致序漂移）；外来内容 CDATA 段含 `>` 时 bogus-comment 跳读失准；
/// 脚本 RAWTEXT 内 `<!--`＋`<script` 双逃逸态的 `</script>` 语义未建模。
/// https://html.spec.whatwg.org/multipage/parsing.html#script-data-double-escaped-state
pub fn script_source_blocks(html: &str) -> Vec<ScriptSourceBlock> {
    let b = html.as_bytes();
    let len = b.len();
    let mut blocks = Vec::new();
    // quote-aware 属性区跳读：引号内 `>` 不闭合标签；无 `>` 至文档尾。
    let skip_to_gt = |mut k: usize| -> usize {
        let mut quote = 0u8;
        while k < len {
            let c = b[k];
            if quote != 0 {
                if c == quote {
                    quote = 0;
                }
            } else if c == b'"' || c == b'\'' {
                quote = c;
            } else if c == b'>' {
                return k + 1;
            }
            k += 1;
        }
        len
    };
    let mut i = 0usize;
    while i < len {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &html[i..];
        // 注释（`<!--`…`-->`；未闭合至尾）。
        if rest.starts_with("<!--") {
            i = match html[i + 4..].find("-->") {
                Some(p) => i + 4 + p + 3,
                None => len,
            };
            continue;
        }
        // doctype/`<!` bogus comment/`<?` PI-bogus：首个 `>` 终（tokenizer 同形；
        // 引号无关——bogus comment 态引号是普通字符）。
        if rest.starts_with("<!") || rest.starts_with("<?") {
            i = match b[i + 2..].iter().position(|&c| c == b'>') {
                Some(p) => i + 2 + p + 1,
                None => len,
            };
            continue;
        }
        let nb1 = b.get(i + 1).copied();
        let is_letter = nb1.is_some_and(|c| c.is_ascii_alphabetic());
        // RAWTEXT 扫描（script data 态：只认 `</script`＋空白/`/`/`>`/EOF 边界；
        // 大小写不敏感；`</scriptX` 字母后续仍是 RAWTEXT）。标签名比较走字节面
        //（str 切 i+7/i+8 在多字节字符半截处越界 panic——k324 家族腿实证）。
        if is_letter && len - i >= 7 && b[i..i + 7].eq_ignore_ascii_case(b"<script") {
            let nb7 = b.get(i + 7).copied();
            let open_boundary = match nb7 {
                None => false,
                Some(c) => matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'/' | b'>'),
            };
            if open_boundary {
                let text_start = skip_to_gt(i);
                let mut text_end = len;
                let mut e = text_start;
                while let Some(rel) = html[e..].find('<') {
                    let p = e + rel;
                    if len - p >= 8 && b[p..p + 8].eq_ignore_ascii_case(b"</script") {
                        let nb15 = b.get(p + 8).copied();
                        let close_boundary = match nb15 {
                            None => true,
                            Some(c) => {
                                matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'/' | b'>')
                            }
                        };
                        if close_boundary {
                            text_end = p;
                            break;
                        }
                    }
                    e = p + 1;
                }
                i = skip_to_gt(text_end);
                blocks.push(ScriptSourceBlock {
                    text_start,
                    text_end,
                    after_close: i,
                });
                continue;
            }
        }
        if is_letter {
            // 普通 start/end tag：quote-aware 跳到 `>`（属性值可含 `>`）。
            i = skip_to_gt(i);
            continue;
        }
        // `</` 非字母（bogus comment）或裸 `<`（文本）：前者跳 `>`，后者单字节。
        if nb1 == Some(b'/') {
            i = match b[i + 2..].iter().position(|&c| c == b'>') {
                Some(p) => i + 2 + p + 1,
                None => len,
            };
            continue;
        }
        i += 1;
    }
    blocks
}

/// 按文档顺序提取 `<script type="importmap">` 的内联 JSON 文本。
///
/// <https://html.spec.whatwg.org/multipage/webappapis.html#import-maps> —— import map
/// 经内联 script 元素交付（type 属性为 "importmap"，子文本内容为 JSON 表示）；
/// 带 `src` 属性的不合规元素忽略；`<template>` 子树内 inert（R328 同规则）跳过。
/// 多张 map 全部返回、按文档顺序；JSON 合法性由调用方（`ImportMap::parse`）判定。
pub fn extract_import_map_json(html: &str) -> Vec<String> {
    let doc = zero_dom::parse_html(html);
    let mut maps = Vec::new();
    for script_id in doc.get_elements_by_tag_name("script") {
        let Some(type_attr) = doc.get_attribute(script_id, "type") else {
            continue;
        };
        if !type_attr.trim().eq_ignore_ascii_case("importmap") {
            continue;
        }
        if doc.get_attribute(script_id, "src").is_some() {
            continue;
        }
        if is_inside_template(&doc, script_id) {
            continue;
        }
        if let Some(raw) = doc.text_content(script_id) {
            let json = raw.trim();
            if !json.is_empty() {
                maps.push(json.to_string());
            }
        }
    }
    maps
}

/// 提取 HTML 中所有 `<img src="...">` 的 src 原始值。
///
/// 用于 URL 导航路径下图片子资源的加载（goal doc P1 缺口「图片子资源 / ImageCache
/// 未贯通」）。与 `extract_stylesheet_hrefs` 同模式：复用 `zero_dom` 解析（DOM 精确），
/// 返回原始 src 字符串（可能相对）；URL 解析、抓取与解码由调用方（webview 层）负责。
/// 空 src 过滤；`data:` URI 原样返回（由调用方识别处理）。
pub fn extract_img_srcs(html: &str) -> Vec<String> {
    let doc = zero_dom::parse_html(html);
    let mut srcs = Vec::new();
    for img_id in doc.get_elements_by_tag_name("img") {
        // R4162：src → srcset → picture/source 有效图源（replaced-element-012）。
        if let Some(src) = effective_img_src(&doc, img_id) {
            let src = src.trim();
            if !src.is_empty() {
                srcs.push(src.to_string());
            }
        }
        // s70：srcset 全候选预抓取（spec §4.8.4.3.7 select an image source——选中面
        // 随 DPR/sizes 动态，宿主尺寸快照须覆盖每个可能选中 URL；over-collection
        // 无害）。键 = 原始属性串 token，与 shim `__zw_get_image_size` 查询同串。
        if let Some(srcset) = doc.get_attribute(img_id, "srcset") {
            push_srcset_candidates(&srcset, &mut srcs);
        }
    }
    // s70：picture `source` srcset 候选（picture 选中面的 source 分支）。
    // 宿主解码器不支持的 MIME（如 image/avif）跳过：候选入缓存前须能解码，
    // 否则失败候选不进 image_cache，每次 publish 重发同一批请求（bilibili 图片风暴）。
    for source_id in doc.get_elements_by_tag_name("source") {
        if doc
            .get_attribute(source_id, "type")
            .is_some_and(|t| !source_type_supported(&t))
        {
            continue;
        }
        if let Some(srcset) = doc.get_attribute(source_id, "srcset") {
            push_srcset_candidates(&srcset, &mut srcs);
        }
    }
    // R5275（html-semantics M2 切片 68）：`<template>` contents fragment 内声明的
    // `<img>` 也进抓取清单——fragment 不在文档树（zero_dom 解析期侧表
    // template_contents_map，template.children 恒空），get_elements_by_tag_name
    // 不达；naturalWidth-naturalHeight-width-height 族全部图源声明在模板内，
    // 漏抓 → host 尺寸快照空 → shim 静态 settle 扫描全落 broken。
    for template_id in doc.get_elements_by_tag_name("template") {
        let Some(frag_id) = doc.template_contents(template_id) else {
            continue;
        };
        collect_fragment_imgs(&doc, frag_id, &mut srcs);
    }
    // R34xx：SVG `<image>` 元素源（href/xlink:href——2d.pattern.svgimage.zeroheight 的
    // `<svg><image xlink:href="/images/red-zeroheight.svg">` 须进尺寸/像素缓存，
    // createPattern 才能判 0 尺寸 → null）。
    for img_id in doc.get_elements_by_tag_name("image") {
        let src = doc
            .get_attribute(img_id, "href")
            .or_else(|| doc.get_attribute(img_id, "xlink:href"))
            .or_else(|| doc.get_attribute(img_id, "src"));
        if let Some(src) = src {
            let src = src.trim();
            if !src.is_empty() {
                srcs.push(src.to_string());
            }
        }
    }
    srcs
}

/// 刀k530：`<input type=image>` 的 `src` 属性值（trim 后非空者）——宿主抓取/
/// 解码失败定谳集（layout-engine broken-image 基线臂安全门）的提取面。与
/// `extract_img_srcs` 同 trim 纪律（键 = markup 原始串哈希，消费侧
/// layout-engine `image_state::image_src_hash` 同串同哈希）。
pub fn extract_input_image_srcs(html: &str) -> Vec<String> {
    let doc = zero_dom::parse_html(html);
    let mut srcs = Vec::new();
    for input_id in doc.get_elements_by_tag_name("input") {
        if doc
            .get_attribute(input_id, "type")
            .is_some_and(|t| t.eq_ignore_ascii_case("image"))
            && let Some(src) = doc.get_attribute(input_id, "src")
        {
            let src = src.trim();
            if !src.is_empty() {
                srcs.push(src.to_string());
            }
        }
    }
    srcs
}

/// `<img>` 子资源（含 lazy 标记）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImgResource {
    /// `src` 原始值。
    pub src: String,
    /// `loading=lazy`。
    pub lazy: bool,
    /// HTML `fetchpriority` 提示（`high` / `low` / `auto`）。
    pub fetchpriority: Option<String>,
}

/// 需要获取以提交基础加载状态的媒体/资源元素类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaResourceElementKind {
    /// `<audio src>`.
    Audio,
    /// `<video src>`.
    Video,
    /// `<source src>`（仅限 audio/video 子元素）。
    Source,
    /// `<track src>`.
    Track,
}

impl MediaResourceElementKind {
    /// 对应的 HTML 标签名。
    pub const fn tag_name(self) -> &'static str {
        match self {
            Self::Audio => "audio",
            Self::Video => "video",
            Self::Source => "source",
            Self::Track => "track",
        }
    }
}

/// 媒体/资源元素及其待获取 URL。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaResourceElement {
    /// 元素类型。
    pub kind: MediaResourceElementKind,
    /// `src` 原始值。
    pub src: String,
}

/// 提取 `audio`、`video`、其直属 `source` 以及 `track` 的非空 `src`。
///
/// 本层只识别文档关系和 URL 字符串；候选选择、获取与状态提交由 WebView
/// 加载协调器负责。
/// https://html.spec.whatwg.org/multipage/media.html#concept-media-load-resource
pub fn extract_media_resources(html: &str) -> Vec<MediaResourceElement> {
    let doc = zero_dom::parse_html(html);
    let mut out = Vec::new();
    for id in doc.get_elements_by_tag_names(&["audio", "video", "source", "track"]) {
        let Some(node) = doc.get(id) else {
            continue;
        };
        let zero_dom::NodeKind::Element(element) = &node.kind else {
            continue;
        };
        let kind = match element.local_name() {
            "audio" => MediaResourceElementKind::Audio,
            "video" => MediaResourceElementKind::Video,
            "track" => MediaResourceElementKind::Track,
            "source" => {
                let Some(parent) = doc.parent_node(id).and_then(|parent| doc.get(parent)) else {
                    continue;
                };
                let zero_dom::NodeKind::Element(parent) = &parent.kind else {
                    continue;
                };
                if !matches!(parent.local_name(), "audio" | "video") {
                    continue;
                }
                if parent.get_attribute("src").is_some_and(|src| !src.trim().is_empty()) {
                    continue;
                }
                MediaResourceElementKind::Source
            }
            _ => continue,
        };
        let Some(src) = doc.get_attribute(id, "src") else {
            continue;
        };
        let src = src.trim();
        if !src.is_empty() {
            out.push(MediaResourceElement {
                kind,
                src: src.to_string(),
            });
        }
    }
    out
}

/// s246（html-semantics M2）：srcset 候选切分——spec parse-a-srcset-attribute
/// 的 URL 收集口径：URL = 首个非 ASCII 空白序列（**URL 内逗号合法**——data:
/// URL 的 header 分隔逗号（`data:image/svg+xml,<svg…>`）不切组，旧 split(',')
/// 近似把截断 URL（`data:image/svg+xml`）当候选 → 解码失败 → 无固有尺寸快照
/// → layout 拉伸盒 784×0）；仅「URL 以逗号结尾」剥尾逗号（`a.png,` 形态）。
/// 随后描述符区跳至顶层逗号（括号分组不感知——与旧切分同简化面）。返
/// (url, 描述符区原串)——描述符空串 = 无描述符。
/// https://html.spec.whatwg.org/multipage/images.html#parse-a-srcset-attribute
fn srcset_candidates(srcset: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = srcset;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
        if rest.is_empty() {
            break;
        }
        let end = rest.find(|c: char| c.is_ascii_whitespace()).unwrap_or(rest.len());
        let url = rest[..end].to_string();
        rest = &rest[end..];
        if url.ends_with(',') {
            let trimmed = url.trim_end_matches(',');
            if !trimmed.is_empty() {
                out.push((trimmed.to_string(), String::new()));
            }
            continue;
        }
        let (desc, next) = match rest.find(',') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, ""),
        };
        out.push((url, desc.to_string()));
        rest = next;
    }
    out
}

/// 从 `srcset` 属性取首个候选 URL（R2419：srcset-only `<img>` 回退 src）。
///
/// `srcset="a.jpg 1x, b.jpg 2x"` → `a.jpg`。仅取首候选（最小正确性修：
/// srcset-only 图无 src 时用首 URL 作 effective src 抓取+渲染；多分辨率 DPR 选源为后续）。
/// s246：候选切分按 spec URL 收集口径（`srcset_candidates`——URL 内逗号合法，
/// data: URL header 逗号不切组）。
pub fn srcset_first_url(srcset: &str) -> Option<String> {
    srcset_candidates(srcset).into_iter().next().map(|(u, _)| u)
}

/// s219（html-semantics M2）：img 选中像素密度——img 自身 srcset/sizes 的
/// 密度描述符解析与选择（spec parse a srcset attribute + select an image
/// source 的最小镜像，shim `__zwParseSrcsetAttr5277`/`__zwParseSizesAttr5277`
/// /`__zwSelectImageSource5277` 同口径），供 `build_img_intrinsic_all` 密度
/// 折算 layout 固有尺寸（corpus current-pixel-density/basic 8F 单根：密度从
/// 未进入 Rust image_sizes 面，clientWidth 恒 intrinsic）。返 None = 不折算
///（srcset 缺席 / 密度 ≤ 0 / 空源集但有 src 的 default source 面）；
/// +Inf = 无选中源 broken（dim/∞ = 0）。
/// 简化面（FIXME 随选源统一面收编）：候选切分按 spec URL 口径（s246
/// `srcset_candidates`；URL 内逗号合法，描述符内括号分组未建模——描述符区
/// 跳至顶层逗号）；x 描述符数值文法 `parse_srcset_real`（收窄面——
/// IDL 权威面仍归 shim 正则）；sizes 仅 px/vw/vh/vmin/vmax 字面值（media
/// condition 前缀项跳过，全不命中回落 100vw = viewport 宽）；DPR 恒 1.0
///（headless 基准，shim devicePixelRatio 同值）；picture `source` 分支不
/// 在本面。
/// https://html.spec.whatwg.org/multipage/images.html#parse-a-srcset-attribute
/// https://html.spec.whatwg.org/multipage/images.html#select-an-image-source
pub fn img_selected_pixel_density(
    doc: &zero_dom::Document,
    img_id: zero_dom::NodeId,
    viewport_w: f64,
    viewport_h: f64,
) -> Option<f64> {
    let srcset = doc.get_attribute(img_id, "srcset")?;
    // 候选解析：(width 描述符, density 描述符)。文法同 shim：w = 纯数字+'w'
    //（0 → error）、x = HTML 浮点（<0 / 非有限 → error，候选弃——'9e999…x'
    // parse::<f64>() → +Inf 同 shim isFinite 门拒）、h = 兼容描述符（parse
    // error 但继续；width 缺席 → error）。s246：组切分走 spec URL 收集口径
    //（srcset_candidates——URL 内逗号合法，data: URL header 逗号不切组）。
    let mut candidates: Vec<(Option<f64>, Option<f64>)> = Vec::new();
    for (_url, desc_area) in srcset_candidates(&srcset) {
        // 文法校验共用核（s306 抽出，`img_selected_source_url` 同源）。
        if let Some(cand) = parse_srcset_descriptor(&desc_area) {
            candidates.push(cand);
        }
    }
    let has_src = doc.get_attribute(img_id, "src").is_some_and(|s| !s.trim().is_empty());
    if candidates.is_empty() {
        // spec create-a-source-set：全候选 invalid → 空源集；src 非空 → default
        // source 补挂密度 1（等价不折算）；src 缺席/空 → 无选中源 → broken
        //（broken 的 density-corrected intrinsic dimension 0——corpus basic
        // '9e999…x' clientWidth 0 定谳面），以 +Inf 密度表达 dim/∞ = 0。
        // https://html.spec.whatwg.org/multipage/images.html#create-a-source-set
        return if has_src { None } else { Some(f64::INFINITY) };
    }
    // sizes：顶层逗号切分（括号深度感知），首个纯 <source-size-value> 项生效
    //（media condition 前缀项跳过）；全不命中回落 100vw。
    let size = doc
        .get_attribute(img_id, "sizes")
        .and_then(|sizes| {
            split_sizes_entries(&sizes)
                .into_iter()
                .find_map(|e| parse_source_size_value(e, viewport_w, viewport_h))
        })
        .unwrap_or_else(|| viewport_w.max(0.0));
    // 密度归一（create a source set）：w 候选 density = w / size（sizes 0px
    // → +Inf 合法计算态），无描述符 → 1；default src 补挂（无 1x 且无 w 候
    // 选且 src 非空 → 密度 1）。
    let mut densities: Vec<f64> = Vec::new();
    let mut has_d1 = false;
    let mut has_w = false;
    for (w, d) in &candidates {
        let dv = match d {
            Some(v) => *v,
            None => match w {
                Some(wv) => {
                    has_w = true;
                    wv / size
                }
                None => 1.0,
            },
        };
        if dv == 1.0 {
            has_d1 = true;
        }
        densities.push(dv);
    }
    if !has_d1 && !has_w && has_src {
        densities.push(1.0);
    }
    // select an image source：同密度去重（保首）+ DPR 选择（≤ DPR 最大密度，
    // 无则最小密度；DPR = 1.0）。
    let mut uniq: Vec<f64> = Vec::new();
    for d in &densities {
        if !uniq.contains(d) {
            uniq.push(*d);
        }
    }
    let mut best: Option<f64> = None;
    for d in &uniq {
        if *d <= 1.0 && best.is_none_or(|b| *d > b) {
            best = Some(*d);
        }
    }
    let density = best.or_else(|| uniq.iter().copied().reduce(f64::min))?;
    (density > 0.0).then_some(density)
}

/// sizes 顶层逗号切分（括号深度感知，shim `__zwParseSizesAttr5277` 切分同口径）。
fn split_sizes_entries(sizes: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, ch) in sizes.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&sizes[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&sizes[start..]);
    parts
}

/// <source-size-value> 数值解析（px/vw/vh/vmin/vmax 字面值；裸数字仅 0 合法
/// ——CSS <length>；shim `__zwSourceSizeValue5277` 同口径收窄面）。非法 → None。
fn parse_source_size_value(v: &str, vw: f64, vh: f64) -> Option<f64> {
    let s = v.trim();
    let split = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '+' || c == '-'))
        .unwrap_or(s.len());
    let num: f64 = s[..split].parse().ok()?;
    match &s[split..] {
        "" => (num == 0.0).then_some(0.0),
        "px" => Some(num),
        "vw" => Some(num / 100.0 * vw),
        "vh" => Some(num / 100.0 * vh),
        "vmin" => Some(num / 100.0 * vw.min(vh)),
        "vmax" => Some(num / 100.0 * vw.max(vh)),
        _ => None,
    }
}

/// x 描述符数值文法（shim 正则同口径收窄面：可选 '-' + 数字[.数字] + 可选
/// e[±]数字，至少一位数字；'+' 前缀非法同 shim；溢出 → +Inf 由调用方语义
/// 判负候选——非有限密度弃）。'inf'/'NaN' 字面量经 finite 校验拒。
fn parse_srcset_real(s: &str) -> Option<f64> {
    if s.starts_with('+') || s.is_empty() {
        return None;
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// s306（html-semantics M2）：srcset 描述符文法共用核（w/x/h 混排校验）——
/// `img_selected_pixel_density` 与 `img_selected_source_url` 的候选解析同源。
/// 返 (width 描述符, density 描述符)；None = 候选 invalid（spec parse error
/// → 候选弃）。文法同 shim `__zwParseSrcsetAttr5277`：w = 纯数字+'w'（0 →
/// error）、x = HTML 浮点（`parse_srcset_real`，非有限拒）、h = 纯数字+'h'
///（0 → error）；w/x 互斥、h 至多一个；h 在场必须配 w。
/// https://html.spec.whatwg.org/multipage/images.html#parse-a-srcset-attribute
fn parse_srcset_descriptor(desc_area: &str) -> Option<(Option<f64>, Option<f64>)> {
    let mut width = None;
    let mut density = None;
    let mut fch = false;
    for d in desc_area.split_ascii_whitespace() {
        if let Some(num) = d.strip_suffix('w') {
            if width.is_some() || density.is_some() || !num.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let wv: f64 = num.parse().unwrap_or(f64::INFINITY);
            if wv == 0.0 {
                return None;
            }
            width = Some(wv);
        } else if let Some(num) = d.strip_suffix('x') {
            if width.is_some() || density.is_some() || fch {
                return None;
            }
            match parse_srcset_real(num) {
                Some(v) if v >= 0.0 => density = Some(v),
                _ => return None,
            }
        } else {
            let num = d.strip_suffix('h')?;
            if fch || density.is_some() || !num.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            if matches!(num.parse::<f64>(), Ok(v) if v == 0.0) {
                return None;
            }
            fch = true;
        }
    }
    if fch && width.is_none() {
        return None;
    }
    Some((width, density))
}

/// s306：`<source>` type 属性支持性门（shim `__zwSourceSupportedType5277`
/// 白名单镜像：image/{gif,png,jpeg,svg+xml,x-icon,webp}；空值跳过检查；
/// essence 按 RFC 7231 结构解析）。参数（;k=v）面 shim 有语法校验、此处
/// 放行不拒——本仓 corpus 无带参 type 页 FIXME（校验收窄不影响白名单面）。
fn source_type_supported(v: &str) -> bool {
    let s = v.trim();
    if s.is_empty() {
        return true;
    }
    let essence = s.split(';').next().unwrap_or(s).trim();
    let Some((t, st)) = essence.split_once('/') else {
        return false;
    };
    if t.is_empty() || st.is_empty() || st.contains('/') {
        return false;
    }
    let token_ok = |x: &str| {
        !x.is_empty()
            && x.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&c))
    };
    if !token_ok(t) || !token_ok(st) {
        return false;
    }
    let mime = essence.to_ascii_lowercase();
    mime == "image/gif"
        || mime == "image/png"
        || mime == "image/jpeg"
        || mime == "image/svg+xml"
        || mime == "image/x-icon"
        || mime == "image/webp"
}

/// s306：source media 属性门（spec：media query list 求值——shim matchMedia
/// 桥同源引擎 zero_css_parser；属性缺席/空 = 全匹配；解析失败 = 不匹配跳过
/// 该 source；逗号列表 OR 同 matcher 求值口径）。
fn source_media_matches(media: &str, ctx: &zero_css_parser::media_query::MediaContext) -> bool {
    let s = media.trim();
    if s.is_empty() {
        return true;
    }
    match zero_css_parser::media_query::parse_media_query(s) {
        Some(list) => list
            .iter()
            .any(|q| zero_css_parser::media_query::evaluate_media_query(q, ctx)),
        None => false,
    }
}

/// s306：picture `source` 子元素选中核（spec update the source set 前半）——
/// 按 DOM 序走到 img 元素为止：SOURCE 元素且 media/type 门通过且 srcset
/// 候选非空即选中（w/x 密度择优在 `img_selected_source_url`）。spec 只取
/// img 前的兄弟 source（img 本身结束 walk）；picture 祖先缺席 → None。
/// https://html.spec.whatwg.org/multipage/images.html#update-the-source-set
pub(crate) fn select_source_element(
    doc: &zero_dom::Document,
    img_id: zero_dom::NodeId,
    ctx: &zero_css_parser::media_query::MediaContext,
) -> Option<zero_dom::NodeId> {
    let parent = doc.parent_node(img_id)?;
    let is_picture = doc
        .get(parent)
        .is_some_and(|n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name() == "picture"));
    if !is_picture {
        return None;
    }
    for child in doc.child_nodes(parent) {
        let Some(n) = doc.get(child) else {
            continue;
        };
        let zero_dom::NodeKind::Element(e) = &n.kind else {
            continue;
        };
        if e.local_name() == "img" {
            return None;
        }
        if e.local_name() != "source" {
            continue;
        }
        if let Some(media) = e.get_attribute("media")
            && !source_media_matches(&media, ctx)
        {
            continue;
        }
        if let Some(ty) = e.get_attribute("type")
            && !source_type_supported(&ty)
        {
            continue;
        }
        if let Some(srcset) = e.get_attribute("srcset")
            && !srcset_candidates(&srcset).is_empty()
        {
            return Some(child);
        }
    }
    None
}

/// s306：候选密度择优（spec select-an-image-source 步骤：密度归一 w/size +
/// 同密度去重保首 + ≤dpr 最大密度、无则最小密度；dpr 1.0 = headless 基准同
/// shim devicePixelRatio）。返胜出 URL；`default_src` = img src 属性补挂
/// 候选（无 1x 且无 w 候选且非空时，spec create-a-source-set 步 4）。
/// https://html.spec.whatwg.org/multipage/images.html#select-an-image-source
fn pick_srcset_candidate_url(pairs: &[(String, String)], size: f64, default_src: Option<&str>) -> Option<String> {
    let mut entries: Vec<(f64, String)> = Vec::new();
    let mut has_d1 = false;
    let mut has_w = false;
    for (url, desc) in pairs {
        if let Some((w, d)) = parse_srcset_descriptor(desc) {
            let dv = match d {
                Some(v) => v,
                None => match w {
                    Some(wv) => {
                        has_w = true;
                        wv / size
                    }
                    None => 1.0,
                },
            };
            if dv == 1.0 {
                has_d1 = true;
            }
            entries.push((dv, url.clone()));
        }
    }
    if !has_d1
        && !has_w
        && let Some(src) = default_src.map(str::trim).filter(|s| !s.is_empty())
    {
        entries.push((1.0, src.to_string()));
    }
    // 同密度去重保首（shim seen 表同口径）后 ≤dpr 最大、无则最小。
    let mut uniq: Vec<(f64, String)> = Vec::new();
    for (d, u) in entries {
        if !uniq.iter().any(|(ud, _)| *ud == d) {
            uniq.push((d, u));
        }
    }
    let mut best: Option<(f64, String)> = None;
    for (d, u) in &uniq {
        if *d <= 1.0 && best.as_ref().is_none_or(|(bd, _)| *d > *bd) {
            best = Some((*d, u.clone()));
        }
    }
    let winner = match best {
        Some(w) => w,
        None => {
            let min = uniq
                .iter()
                .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))?;
            (min.0, min.1.clone())
        }
    };
    (winner.0 > 0.0).then_some(winner.1)
}

/// s306（html-semantics M2）：img 有效选中图源 URL——select an image source
/// 的 host 侧最小镜像（paint/固有尺寸键与 shim 选源同口径：shim 面此前只进
/// currentSrc/available-images/resourceState，paint 面走 R4162 首候选近似 →
/// responsive-image-select-print 红根因）。取源序随 spec（与旧 `effective_img_src`
/// 的 src 优先近似序不同）：picture 祖先且有通过门的 source 子元素 → 其 srcset
/// 按 w/x 密度择优（sizes 缺省 100vw = viewport 宽）；无选中 source → img 自身
/// srcset 密度择优（含 default source 补挂）→ 自身 src。src/srcset 皆缺席时
/// picture source 仍先于"空回落"（spec 语义）。全 corpus reftest 面无 img 同时
/// 带 src 与通过门 picture source 的观测页 FIXME（翻转面收窄依据见 s306 账）。
/// https://html.spec.whatwg.org/multipage/images.html#select-an-image-source
pub fn img_selected_source_url(
    doc: &zero_dom::Document,
    img_id: zero_dom::NodeId,
    viewport_w: f64,
    viewport_h: f64,
) -> Option<String> {
    let has_src = doc.get_attribute(img_id, "src").is_some_and(|s| !s.trim().is_empty());
    if let Some(src_node) = select_source_element(
        doc,
        img_id,
        &zero_css_parser::media_query::MediaContext::new(viewport_w, viewport_h),
    ) {
        let srcset = doc.get_attribute(src_node, "srcset")?;
        let pairs = srcset_candidates(&srcset);
        let size = doc
            .get_attribute(src_node, "sizes")
            .and_then(|sizes| {
                split_sizes_entries(&sizes)
                    .into_iter()
                    .find_map(|e| parse_source_size_value(e, viewport_w, viewport_h))
            })
            .unwrap_or_else(|| viewport_w.max(0.0));
        return pick_srcset_candidate_url(&pairs, size, None);
    }
    if let Some(srcset) = doc.get_attribute(img_id, "srcset") {
        let pairs = srcset_candidates(&srcset);
        if !pairs.is_empty() {
            let size = doc
                .get_attribute(img_id, "sizes")
                .and_then(|sizes| {
                    split_sizes_entries(&sizes)
                        .into_iter()
                        .find_map(|e| parse_source_size_value(e, viewport_w, viewport_h))
                })
                .unwrap_or_else(|| viewport_w.max(0.0));
            let src = doc.get_attribute(img_id, "src");
            return pick_srcset_candidate_url(&pairs, size, src.as_deref());
        }
    }
    if has_src {
        return doc.get_attribute(img_id, "src");
    }
    None
}

/// R5275：template contents fragment 递归收集 `<img>`（fragment 不在文档树，
/// `get_elements_by_tag_name` 不达；嵌套模板/任意深度均覆盖）。s70：img 附带
/// srcset 候选、`source` srcset 候选一并收集（同文档树 s70 面）。
fn collect_fragment_imgs(doc: &zero_dom::Document, id: zero_dom::NodeId, srcs: &mut Vec<String>) {
    for child in doc.child_nodes(id) {
        let is_img = doc
            .get(child)
            .is_some_and(|n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name() == "img"));
        let is_source = doc
            .get(child)
            .is_some_and(|n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name() == "source"));
        if is_img {
            if let Some(src) = effective_img_src(doc, child) {
                let src = src.trim();
                if !src.is_empty() {
                    srcs.push(src.to_string());
                }
            }
            if let Some(srcset) = doc.get_attribute(child, "srcset") {
                push_srcset_candidates(&srcset, srcs);
            }
        } else if is_source
            && doc
                .get_attribute(child, "type")
                .is_none_or(|t| source_type_supported(&t))
            && let Some(srcset) = doc.get_attribute(child, "srcset")
        {
            push_srcset_candidates(&srcset, srcs);
        }
        collect_fragment_imgs(doc, child, srcs);
    }
}

/// s70：srcset 属性候选 URL 收集（spec parse-a-srcset 的 URL 提取采集——
/// s246 起按 `srcset_candidates` 的 spec URL 口径：URL = 首个非空白序列
///（URL 内逗号合法，data: URL header 逗号不切组），组尾逗号剥除（裸 URL
/// 候选 `"a.png,"` 形态）。over-collection 无害：宿主多抓一图只多一条尺寸
/// 快照，选中面由 shim 动态判定。
fn push_srcset_candidates(srcset: &str, srcs: &mut Vec<String>) {
    for (url, _) in srcset_candidates(srcset) {
        srcs.push(url);
    }
}

/// 刀imgrt（wptfyi-network 刀117 imageset 顶层面）：`<img>` 元素 **plain src 属性**
/// 集（trim 非空；不含 srcset 回落/picture source 候选）。Resource Timing 条目面
/// 对应页面实际请求面：runner 的 srcset 候选抓取是 s70 宿主尺寸快照
/// over-collection（spec select an image source 预备面），元素车道零真实请求 →
/// 不产条目；img-only plain src 即 imageset 页判据面
///（getEntriesByName(http src) == 1、srcset 候选 == 0）。
pub fn extract_img_plain_srcs(html: &str) -> Vec<String> {
    let doc = zero_dom::parse_html(html);
    let mut out = Vec::new();
    for img_id in doc.get_elements_by_tag_name("img") {
        if let Some(src) = doc
            .get_attribute(img_id, "src")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            out.push(src);
        }
    }
    out
}

/// `<img>` 的有效图源 URL（HTML §4.8.5 picture/source 选择）：
/// src → srcset 首 URL →（位于 `<picture>` 内且前两者皆缺）首个 `<source srcset>` 首 URL。
/// R4162：replaced-element-012——picture 内 srcset-only img（source 提供资源）此前
/// 三层全空 → 无解码尺寸 + paint 无图元（白块）。不评估 media/type 条件（match-all，
/// 覆盖 WPT 常见形态；条件评估为后续深化）。
pub fn effective_img_src(doc: &zero_dom::Document, img_id: zero_dom::NodeId) -> Option<String> {
    let own = doc
        .get_attribute(img_id, "src")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| doc.get_attribute(img_id, "srcset").and_then(|s| srcset_first_url(&s)));
    if own.is_some() {
        return own;
    }
    let parent = doc.parent_node(img_id)?;
    let is_picture = doc
        .get(parent)
        .is_some_and(|n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name() == "picture"));
    if !is_picture {
        return None;
    }
    doc.child_nodes(parent)
        .iter()
        .filter_map(|c| doc.get(*c))
        .find_map(|n| match &n.kind {
            zero_dom::NodeKind::Element(e) if e.local_name() == "source" => {
                e.get_attribute("srcset").and_then(|s| srcset_first_url(&s))
            }
            _ => None,
        })
}

/// 提取 HTML 中所有 `<img>` 的 src 与 lazy 属性。
pub fn extract_img_resources(html: &str) -> Vec<ImgResource> {
    let doc = zero_dom::parse_html(html);
    let mut out = Vec::new();
    for img_id in doc.get_elements_by_tag_name("img") {
        // R2419：src 缺失/空时回退到 srcset 首 URL（srcset-only `<img>` 正确性修）。
        let src = doc
            .get_attribute(img_id, "src")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| doc.get_attribute(img_id, "srcset").and_then(|s| srcset_first_url(&s)));
        let Some(src) = src else {
            continue;
        };
        let lazy = doc
            .get_attribute(img_id, "loading")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("lazy"));
        out.push(ImgResource {
            src,
            lazy,
            fetchpriority: doc.get_attribute(img_id, "fetchpriority"),
        });
    }
    out
}

/// 从 CSS 文本提取所有 `@font-face` 规则的 `(family, url_sources, weight, is_italic)` 列表
/// （保留 family + weight + is_italic）。
///
/// **保留 family**（`@font-face` 的 `font-family` 描述符值）与 **weight**（`font-weight`
/// 描述符解析为绝对权重 100-900，`None` = 未指定/相对，视为 normal/400）与 **is_italic**
/// （`font-style` 描述符为 `italic`/`oblique` → true，否则 false），供生产 async 加载路径
/// 按声明族名注册字体别名（`FontLoader::register_family_alias`），并按 weight 构
/// `{family}:700` 粗体键（R2417 font-weight matching）、按 is_italic 构 `{family}:italic`
/// italic 键（R2493 font-style matching——painter `resolve_font_id` 对 `font-weight≥600`
/// 查 `{family}:700`、对 `font-style:italic/oblique` 查 `{family}:italic`）。`sources` 为
/// css-parser 解析出的 url() 项（已去 `url()` 包裹与引号，按出现顺序）；family 已去引号。
///
/// `data:` / `local()` 的过滤由抓取层（`AsyncPageLoad::begin_font_fetch`）处理，本函数仅做
/// 透传解析。解析失败或无 @font-face 规则返回空 Vec。
/// 解析后的 `@font-face` `(family, sources, weight, italic, feature settings)`。
pub type ExtractedFontFace = (
    String,
    Vec<String>,
    Option<u16>,
    bool,
    Option<f32>,
    Option<f32>,
    zero_css_parser::values::FontFeatureSettingsValue,
    zero_css_parser::values::FontVariationSettingsValue,
    Vec<(u32, u32)>,
);

/// 递归展开样式表顶层规则中**条件成立的** @media / @supports 块（CSS Conditional 3
/// §contents-of：条件规则体内的 @font-face/@keyframes/@counter-style 等语句级 at-rule
/// 按外层条件生效）。
///
/// 返回克隆展平后的规则序列（FontFace/Keyframes/CounterStyle 等 body 规则体量小，
/// 注册路径低频，克隆成本可忽略）。@media 用 `media_ctx` 求值；@supports 委托
/// style-system 的 [`zero_style_system::evaluate_supports_condition`]（属性支持表 +
/// R3879 selector() 门控 + R3880 font 谓词的单源实现）。嵌套条件块递归。
///
/// driving: at-supports-content-002/003/004、at-media-content-002/003/004——此前
/// `extract_font_faces` / `register_from_stylesheets` / `register_counter_styles`
/// 只扫顶层规则，条件块内的语句级 at-rule 全部丢失。
pub fn flatten_conditional_rules(
    stylesheets: &[zero_css_parser::Stylesheet],
    media_ctx: &zero_css_parser::media_query::MediaContext,
) -> Vec<zero_css_parser::ast::Rule> {
    use zero_css_parser::ast::{AtRuleBody, Rule};

    fn walk(rules: &[Rule], ctx: &mut MediaCtx, out: &mut Vec<Rule>) {
        for rule in rules {
            match rule {
                Rule::At(at_rule) => {
                    let AtRuleBody::Block(inner) = &at_rule.body else {
                        continue;
                    };
                    let name = at_rule.name.as_str();
                    if name.eq_ignore_ascii_case("media") {
                        let Some(queries) = zero_css_parser::media_query::parse_media_query(&at_rule.prelude) else {
                            continue;
                        };
                        if queries
                            .iter()
                            .any(|q| zero_css_parser::media_query::evaluate_media_query(q, ctx.media))
                        {
                            walk(inner, ctx, out);
                        }
                    } else if name.eq_ignore_ascii_case("supports") {
                        // 解析失败的 prelude（畸形条件）→ 条件视为不成立，整块丢弃
                        //（与 consume_supports_rule 的 None→丢弃语义一致）。
                        let Some(condition) =
                            zero_css_parser::supports_condition::parse_supports_condition(&at_rule.prelude)
                        else {
                            continue;
                        };
                        if (ctx.supports_eval)(&condition) {
                            walk(inner, ctx, out);
                        }
                    }
                    // 其余块 at-rule（@layer/@container/@page…）不展开——与各消费方
                    // 既有顶层扫描行为一致，本切片不扩。
                }
                // 顶层 @supports 经专用解析器产出 Rule::Supports（非 Rule::At）。
                Rule::Supports(supports_rule) => {
                    if (ctx.supports_eval)(&supports_rule.condition) {
                        walk(&supports_rule.rules, ctx, out);
                    }
                }
                other => out.push(other.clone()),
            }
        }
    }

    struct MediaCtx<'a> {
        media: &'a zero_css_parser::media_query::MediaContext,
        supports_eval: &'a mut dyn FnMut(&zero_css_parser::ast::SupportsCondition) -> bool,
    }

    let mut ctx = MediaCtx {
        media: media_ctx,
        supports_eval: &mut |cond| zero_style_system::evaluate_supports_condition(cond),
    };
    let mut out = Vec::new();
    for ss in stylesheets {
        walk(&ss.rules, &mut ctx, &mut out);
    }
    out
}

/// 从 CSS 文本提取所有有效的 `@font-face` 规则。
///
/// 条件块（@media/@supports）内条件成立的 @font-face 一并提取（R3881，见
/// [`flatten_conditional_rules`]）。
pub fn extract_font_faces(css: &str) -> Vec<ExtractedFontFace> {
    let stylesheet = zero_css_parser::Parser::parse_stylesheet(css);
    extract_font_faces_from_rules(&flatten_conditional_rules(
        std::slice::from_ref(&stylesheet),
        &media_context_default(),
    ))
}

/// 无视口默认媒体上下文（font 提取的 @media 语义 = 媒体类型/all 恒真 + 静态偏好；
/// 带视口的调用方走 [`extract_font_faces_in_context`]）。
pub fn media_context_default() -> zero_css_parser::media_query::MediaContext {
    zero_css_parser::media_query::MediaContext::new(0.0, 0.0)
}

/// 从（已条件展开的）规则序列提取 `@font-face` 描述符。
fn extract_font_faces_from_rules(rules: &[zero_css_parser::ast::Rule]) -> Vec<ExtractedFontFace> {
    use zero_css_parser::values::types::FontStyleValue;
    rules
        .iter()
        .filter_map(|rule| match rule {
            zero_css_parser::ast::Rule::FontFace(ff) => {
                let is_italic = matches!(
                    ff.style,
                    Some(FontStyleValue::Italic) | Some(FontStyleValue::Oblique(_))
                );
                Some((
                    ff.family.clone(),
                    ff.sources.clone(),
                    ff.weight,
                    is_italic,
                    ff.stretch,
                    ff.size_adjust,
                    ff.feature_settings.clone(),
                    ff.variation_settings.clone(),
                    ff.unicode_ranges.clone(),
                ))
            }
            _ => None,
        })
        .collect()
}

/// 带视口/媒体上下文的 `@font-face` 提取（webview 生产路径用，媒体特性按真 viewport
/// 求值）。
pub fn extract_font_faces_in_context(
    css: &str,
    media_ctx: &zero_css_parser::media_query::MediaContext,
) -> Vec<ExtractedFontFace> {
    let stylesheet = zero_css_parser::Parser::parse_stylesheet(css);
    extract_font_faces_from_rules(&flatten_conditional_rules(std::slice::from_ref(&stylesheet), media_ctx))
}

/// [`extract_used_font_families`] 的结果：静态可解析的「使用侧」族名集合，外加
/// var() 污染标记。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct UsedFontFamilies {
    families: HashSet<String>,
    /// 存在含 `var()` 的 `font-family`/`font` 声明——该声明在 computed value 阶段
    /// 替换、静态提取解析不到最终族名，视为「可能引用任何已声明族」。
    unresolvable_reference: bool,
}

impl UsedFontFamilies {
    /// face 族名（ASCII 小写归一）是否可能被页面引用；`true` 时使用即取门禁不得按
    /// 族名跳过该 face 的抓取。
    pub fn may_reference(&self, family_lowercase: &str) -> bool {
        self.unresolvable_reference || self.families.contains(family_lowercase)
    }
}

/// 声明值是否含 `var()` 函数 token（自定义属性引用——tokenizer 解码转义后按函数名
/// ASCII 大小写不敏感匹配，非裸字符串 `starts_with`）。
fn value_references_var(value: &str) -> bool {
    use zero_css_parser::tokenizer::{Token, Tokenizer};
    Tokenizer::new(value)
        .any(|spanned| matches!(&spanned.token, Token::Function(name) if name.eq_ignore_ascii_case("var")))
}

/// 收集 CSS 中 `font-family` 声明引用的全部族名（去引号、ASCII 小写去重）。
///
/// 使用即取字体抓取门禁的「使用」侧输入：CSS Fonts Level 4 §5.2 字体匹配算法
/// （https://drafts.csswg.org/css-fonts-4/#font-style-matching）只在元素 computed
/// `font-family` 列表引用某族名时才会在该族内选 face——从未被任何 font-family 声明
/// （含 `font` 简写展开，style-system `expand_shorthands` 单源）引用的 `@font-face`
/// 永不可能被选中，抓取层据此跳过。
///
/// 覆盖面取**保守过近似**（宁多收集勿漏收集，漏收集 = 漏抓 = 可见回退字体回归）：
/// 条件块（@media/@supports/@layer/@container）不求值、全部递归展开收集（区别于
/// [`flatten_conditional_rules`] 的按条件过滤——那是声明提取的正确性要求，本函数
/// 只服务于「有没有可能被用到」的存在性判断）；`@font-face` 规则自身的 font-family
/// 是声明名而非使用，跳过；@keyframes 块内声明纳入（font-family 为 discrete 动画属性）。
///
/// 含 `var()` 的声明（含 `font` 简写）标记 [`UsedFontFamilies::may_reference`] 恒真：
/// var() 在 computed value 阶段替换、静态提取解析不到最终族名，且 `parse_font_family`
/// 对含 `(` 的值整声明拒绝——连逗号列表中的合法兄弟族名也会丢，必须在解析前检测。
pub fn extract_used_font_families(css: &str) -> UsedFontFamilies {
    extract_used_font_families_in_context(css, &zero_css_parser::media_query::MediaContext::new(1280.0, 800.0))
}

/// 带视口媒体上下文的 [`extract_used_font_families`]：非匹配 `@media` 块不收集；
/// 同一选择器列表内后声明（或更高 `!important` 优先）的 font-family/font 简写
/// 覆盖先前声明，被覆盖的族名不计入使用侧（避免被 media/级联覆盖的回退字体触发抓取）。
pub fn extract_used_font_families_in_context(
    css: &str,
    media_ctx: &zero_css_parser::media_query::MediaContext,
) -> UsedFontFamilies {
    use zero_css_parser::ast::{AtRuleBody, Rule};

    fn push_family_value(value: &str, out: &mut Vec<String>) {
        for entry in zero_style_system::parse_font_family(value) {
            let name = zero_style_system::font_family_unquote(&entry)
                .trim()
                .to_ascii_lowercase();
            if !name.is_empty() && !out.contains(&name) {
                out.push(name);
            }
        }
    }

    fn declaration_families(declaration: &zero_css_parser::ast::Declaration) -> Option<Vec<String>> {
        let prop = declaration.property.trim();
        let is_family = prop.eq_ignore_ascii_case("font-family");
        let is_shorthand = prop.eq_ignore_ascii_case("font");
        if !is_family && !is_shorthand {
            return None;
        }
        let mut families = Vec::new();
        if is_family {
            push_family_value(&declaration.value, &mut families);
        } else {
            // `font` 简写第五位即 font-family；展开复用 style-system 单源实现。
            for (expanded_prop, expanded_value, _, _) in zero_style_system::expand_shorthands(&[(
                prop.to_string(),
                declaration.value.clone(),
                declaration.important,
                (0, 0, 0),
            )]) {
                if expanded_prop == "font-family" {
                    push_family_value(&expanded_value, &mut families);
                }
            }
        }
        Some(families)
    }

    struct FontDeclaration {
        selector: String,
        families: Vec<String>,
        important: bool,
    }

    fn collect_keyframe_declarations(declarations: &[zero_css_parser::ast::Declaration], out: &mut UsedFontFamilies) {
        for decl in declarations {
            if declaration_families(decl).is_none() {
                continue;
            }
            if value_references_var(&decl.value) {
                out.unresolvable_reference = true;
                continue;
            }
            if let Some(families) = declaration_families(decl) {
                for family in families {
                    out.families.insert(family);
                }
            }
        }
    }

    fn walk(
        rules: &[Rule],
        media_ctx: &zero_css_parser::media_query::MediaContext,
        out: &mut UsedFontFamilies,
        declarations: &mut Vec<FontDeclaration>,
    ) {
        for rule in rules {
            match rule {
                Rule::Style(style) => {
                    let selector = format!("{:?}", style.selectors);
                    for decl in &style.declarations {
                        let Some(families) = declaration_families(decl) else {
                            continue;
                        };
                        let families = if value_references_var(&decl.value) {
                            out.unresolvable_reference = true;
                            Vec::new()
                        } else {
                            families
                        };
                        declarations.push(FontDeclaration {
                            selector: selector.clone(),
                            families,
                            important: decl.important,
                        });
                    }
                }
                Rule::Keyframes(keyframes) => {
                    for block in &keyframes.keyframes {
                        collect_keyframe_declarations(&block.declarations, out);
                    }
                }
                Rule::At(at_rule) => {
                    if let AtRuleBody::Block(inner) = &at_rule.body {
                        if at_rule.name.eq_ignore_ascii_case("media") {
                            let Some(queries) = zero_css_parser::media_query::parse_media_query(&at_rule.prelude)
                            else {
                                continue;
                            };
                            if queries
                                .iter()
                                .any(|query| zero_css_parser::media_query::evaluate_media_query(query, media_ctx))
                            {
                                walk(inner, media_ctx, out, declarations);
                            }
                        } else {
                            walk(inner, media_ctx, out, declarations);
                        }
                    }
                }
                Rule::Layer(layer) => walk(&layer.rules, media_ctx, out, declarations),
                Rule::Supports(supports) => walk(&supports.rules, media_ctx, out, declarations),
                Rule::Container(container) => walk(&container.rules, media_ctx, out, declarations),
                _ => {}
            }
        }
    }

    let stylesheet = zero_css_parser::Parser::parse_stylesheet(css);
    let mut out = UsedFontFamilies::default();
    let mut declarations = Vec::new();
    walk(&stylesheet.rules, media_ctx, &mut out, &mut declarations);

    // 同选择器列表级联覆盖（单选择器精确匹配近似）：逆序应用，important 胜普通，
    // 同重要性后声明胜。仅用于使用侧过近似的收紧；跨不同选择器的依赖仍全部保留。
    let mut seen_selector: HashSet<String> = HashSet::new();
    let mut important_seen: HashSet<String> = HashSet::new();
    for declaration in declarations.into_iter().rev() {
        if seen_selector.contains(&declaration.selector)
            && (important_seen.contains(&declaration.selector) || !declaration.important)
        {
            continue;
        }
        seen_selector.insert(declaration.selector.clone());
        if declaration.important {
            important_seen.insert(declaration.selector);
        }
        for family in declaration.families {
            out.families.insert(family);
        }
    }
    out
}

/// 文档是否含加载后字体使用的动态来源（脚本里实际出现字体 API 调用）。
///
/// 使用即取门禁族维度的启用前提：静态 CSS（外链样式表 + inline `<style>` +
/// `extract_html_style_text` 收集的 `style` 属性）提取的族名集合才可信。脚本仅含
/// 业务逻辑、不触碰字体 API 时静态提取仍有效——现代页普遍有脚本，仅凭存在
/// `<script>` 停用族维度会让 CJK 分片子集字体全量抓取。内联脚本文本出现
/// `fontFamily` / `@font-face` / `FontFace` / `document.fonts` / `style.font` /
/// `setProperty` / `ctx.font` 等字体 API 时判为动态来源（静态不可见，族维度停用）。
/// 外部脚本内容静态不可见，此判定不覆盖经外链脚本注入字体引用的页面（`// FIXME:`
/// 渲染触发懒抓取后续补齐）；静态 `style` 属性已纳入族名提取，不构成动态来源。
/// unicode-range 维度不受影响（其文本侧 [`extract_html_text`] 取渲染文本）。
pub fn html_has_dynamic_font_sources(html: &str) -> bool {
    let doc = zero_dom::parse_html(html);
    doc.get_elements_by_tag_name("script").into_iter().any(|script_id| {
        let Some(text) = doc.text_content(script_id) else {
            return false;
        };
        let lower = text.to_ascii_lowercase();
        [
            "fontfamily",
            "font-face",
            "fontface",
            "document.fonts",
            "setproperty",
            ".font=",
            ".font =",
            "ctx.font",
            "context.font",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
    })
}

/// 元素 inline `style` 是否声明 `display: none`（按 `;` 分声明做字面判定；CSS 转义或
/// 注释包裹的写法不识别——方向保守：漏判隐藏只是多收文本，不丢可见文本）。
fn inline_style_hides_element(style: &str) -> bool {
    style.split(';').any(|declaration| {
        let Some((property, value)) = declaration.split_once(':') else {
            return false;
        };
        if !property.trim().eq_ignore_ascii_case("display") {
            return false;
        }
        let value = value.trim();
        let value = value
            .strip_suffix("!important")
            .or_else(|| value.strip_suffix("!IMPORTANT"))
            .unwrap_or(value)
            .trim();
        value.eq_ignore_ascii_case("none")
    })
}

/// 提取 HTML 文档的**可见文本**（跳过不参与页面渲染的节点）。
///
/// 使用即取字体抓取门禁的「文本」侧输入：unicode-range 把 face 限制到码点区间
/// （CSS Fonts Level 4 §4，https://drafts.csswg.org/css-fonts-4/#unicode-range-desc），
/// 文本无任一码点落入区间的子集永不参与匹配。
///
/// 只收渲染可见文本：`<script>`/`<style>`/`<noscript>`/`<template>`/`<title>` 的内容、
/// 注释与 `hidden`/`display:none` 子树不参与页面文本渲染，不计入命中——现代页的内联脚本
/// 常含大量文案/词典/模板字符串，纳入会把 unicode-range 分片字体全量拉下。动态插入的
/// 新文本本切片无渲染触发懒抓取路径（`// FIXME:` 后续切片补），取舍见提交说明。
pub fn extract_html_text(html: &str) -> String {
    fn collect(doc: &zero_dom::Document, node: zero_dom::NodeId, out: &mut String) {
        let Some(data) = doc.get(node) else {
            return;
        };
        match &data.kind {
            zero_dom::NodeKind::Text(text) => out.push_str(&text.content),
            zero_dom::NodeKind::Comment(_)
            | zero_dom::NodeKind::ProcessingInstruction(_)
            | zero_dom::NodeKind::DocumentType(_) => {}
            zero_dom::NodeKind::Element(elem) => {
                let tag = elem.local_name();
                // https://html.spec.whatwg.org/multipage/rendering.html#the-page
                // 渲染无关/不渲染元素（脚本、样式、模板、noscript 回退、文档标题）整棵跳过。
                if tag.eq_ignore_ascii_case("script")
                    || tag.eq_ignore_ascii_case("style")
                    || tag.eq_ignore_ascii_case("noscript")
                    || tag.eq_ignore_ascii_case("template")
                    || tag.eq_ignore_ascii_case("title")
                {
                    return;
                }
                // https://html.spec.whatwg.org/multipage/interaction.html#the-hidden-attribute
                if elem.has_attribute("hidden") {
                    return;
                }
                // https://drafts.csswg.org/css-display/#the-display-properties
                if elem
                    .get_attribute("style")
                    .is_some_and(|style| inline_style_hides_element(&style))
                {
                    return;
                }
                for &child in &data.children {
                    collect(doc, child, out);
                }
            }
            zero_dom::NodeKind::Document(_)
            | zero_dom::NodeKind::DocumentFragment
            | zero_dom::NodeKind::ShadowRoot(_) => {
                for &child in &data.children {
                    collect(doc, child, out);
                }
            }
        }
    }

    let doc = zero_dom::parse_html(html);
    let mut out = String::new();
    collect(&doc, doc.root(), &mut out);
    out
}

/// 将 CSS feature settings 转为字体整形层输入。
pub fn font_feature_settings_to_opentype(
    settings: &zero_css_parser::values::FontFeatureSettingsValue,
) -> Vec<zero_render_foundation::font::OpenTypeFeature> {
    match settings {
        zero_css_parser::values::FontFeatureSettingsValue::Normal => Vec::new(),
        zero_css_parser::values::FontFeatureSettingsValue::Features(features) => features
            .iter()
            .map(|feature| zero_render_foundation::font::OpenTypeFeature::new(feature.tag, feature.value))
            .collect(),
    }
}

/// 将 CSS variation settings 转为字体整形层输入。
pub fn font_variation_settings_to_opentype(
    settings: &zero_css_parser::values::FontVariationSettingsValue,
) -> Vec<zero_render_foundation::font::OpenTypeVariation> {
    match settings {
        zero_css_parser::values::FontVariationSettingsValue::Normal => Vec::new(),
        zero_css_parser::values::FontVariationSettingsValue::Settings(variations) => variations
            .iter()
            .map(|variation| zero_render_foundation::font::OpenTypeVariation::new(variation.tag, variation.value))
            .collect(),
    }
}

/// 从 CSS 文本提取所有 `@import` 规则的 URL（按出现顺序，已去引号/`url()` 包裹）。
///
/// 供生产 async 路径递归抓取被 `@import` 引入的样式表——旧版 css-parser 解析 `@import` 为
/// `Rule::Import` 但 style-system 显式跳过（注释误称「引擎处理」），实际全链路从不 fetch/应用，
/// 致 `@import` 引入的 CSS 静默丢失（与 R2406 @font-face 同类子资源 gap）。媒体查询本期不消费
/// （`@import url(x) screen` 的 `screen` 忽略，无条件导入）。解析失败或无规则返回空。
pub fn extract_import_urls(css: &str) -> Vec<String> {
    use zero_css_parser::ast::Rule as CssRule;
    zero_css_parser::Parser::parse_stylesheet(css)
        .rules
        .iter()
        .filter_map(|rule| match rule {
            CssRule::Import(imp) => Some(imp.url.clone()),
            _ => None,
        })
        .collect()
}

/// R1794：从 CSS 文本提取所有**图片类** `url(...)` 引用。
///
/// 与 `extract_font_faces` 互补：本函数扫描**全部** `url(...)`，但**排除**
/// `@font-face` 块内的 url（字体由 `extract_font_faces` 单独处理，避免重复抓取）。
/// `data:` URI 自 R5357 起纳入（fetch 层解码 + key 与 painter 查找一致，见 Url 臂内
/// 注释）。结果去重并保留首次出现顺序。
///
/// 覆盖 `background-image` / `list-style-image` / `border-image-source` 等所有
/// CSS 图片引用——它们都经 `decode_image_bytes` 解码后入 `image_cache`，painter
/// 按 `image_resource_key(url, document_url)` 查找像素。
pub fn extract_css_image_urls(css: &str) -> Vec<String> {
    // 经 tokenizer 识别 url()（CSS Syntax §5）：函数名 `url` 大小写不敏感且可含转义
    //（如 `URL(`、`U\r\4c (`——tokenizer eq_ignore_ascii_case + consume_escape 解码），
    // 内容亦可含转义（`support/\'green\ block.png`）。Url token 内容**已解码**，与
    // painter 一致（painter 经 tokenizer 解码 url 作 image key）。原 raw `find("url(")`
    // 漏转义函数名（driving：uri-015 `U\r\4c ("...")` 不抓 → painter image_cache miss
    // → 背景滞红；escaped-url-001 仅因 6 div 共享一图、div0 纯 `url()` 预抓而幸免）。
    // @font-face 块内 url 是字体引用（由字体路径抓取）；@import 的 url() 是样式表引用
    // （由 @import 路径抓取）——两者按 token 上下文跳过，不当图片处理。
    use zero_css_parser::tokenizer::{Token, Tokenizer};
    let mut urls: Vec<String> = Vec::new();
    let mut brace_depth: i32 = 0;
    let mut font_face_depth: i32 = 0; // >0 表示当前在 @font-face 块内（记录其 brace 层）
    let mut pending_at: Option<String> = None;
    // g46/R5596：image-set() 实参域深度——css-images-4 #image-set-notation 选项
    // `<image>` 允许**引号串形态**（`image-set("a.png" 1x)`，`<url>` 串形等价
    // url()）；tokenizer 对其发 String 词元而非 Url。粗粒度计数：遇 image-set/
    // -webkit-image-set 函数词元 +1、RParen -1（嵌套非 image-set 函数的开闭
    // 近似抵消，多抓无害——重复入集已去重、多抓仅多一次解码缓存）。
    let mut image_set_depth: i32 = 0;
    for spanned in Tokenizer::new(css) {
        match spanned.token {
            Token::AtKeyword(name) => pending_at = Some(name),
            Token::LBrace => {
                brace_depth += 1;
                if let Some(name) = pending_at.take()
                    && name.eq_ignore_ascii_case("font-face")
                {
                    font_face_depth = brace_depth;
                }
            }
            Token::RBrace => {
                brace_depth = (brace_depth - 1).max(0);
                if brace_depth < font_face_depth {
                    font_face_depth = 0;
                }
            }
            Token::Semicolon => {
                // @import / @namespace / @charset 等 at-rule prelude 以 `;` 结束，清待定 at-keyword。
                pending_at = None;
            }
            Token::Url(u) | Token::UrlWithModifiers(u, _)
                if font_face_depth == 0
                    && !matches!(pending_at.as_deref(), Some(n) if n.eq_ignore_ascii_case("import")) =>
            {
                // R2411：@import 的 url() 是样式表引用（由 @import 路径单独抓取），非图片——跳过，
                // 否则会被当作 background/list/border-image 重复抓取并解码失败（浪费）。
                let raw = u.trim();
                // R5357：data: URI 不再排除——R1794 过滤时调用方（fetch_image_subresources /
                // runner build_image_cache）尚未支持 data:，R1987 补齐调用方解码后此处成为
                // 陈旧缺口：CSS url(data:…) 图片（background/border-image 等）既不抓取也不
                // 入缓存，painter 按 key 查不到 → 整图静默不绘（driving:
                // border-image-repeat-005 `border-image: url("data:image/svg+xml,…") …`
                // 全白）。fetch 层 data: 解码与 key（image_resource_key 对非相对 href 原样
                // 哈希）均与 painter 查找一致，链条闭合。
                if !raw.is_empty() && !urls.iter().any(|x: &String| x == raw) {
                    urls.push(raw.to_string());
                }
            }
            // g46/R5596：image-set() 引号串选项抓取（非空；painter 选源同串哈希
            // ——decode 面闭合，裸串案 image-set-no-url-rendering 绘制不再空白）。
            Token::String(ref s)
                if image_set_depth > 0
                    && font_face_depth == 0
                    && !s.is_empty()
                    && !urls.iter().any(|x: &String| x == s) =>
            {
                urls.push(s.clone());
            }
            Token::Function(ref name)
                if name.eq_ignore_ascii_case("image-set") || name.eq_ignore_ascii_case("-webkit-image-set") =>
            {
                image_set_depth += 1;
            }
            Token::RParen => {
                image_set_depth = (image_set_depth - 1).max(0);
            }
            _ => {}
        }
    }
    urls
}

/// R1794：提取 HTML 中所有文档级 CSS 文本并拼接——`<style>` 块 + 元素 inline `style=` 属性。
///
/// parser 消费方（`extract_font_faces` / `extract_used_font_families`）的输入形态
///（R1796 起覆盖 inline `style="background-image: url(...)"` 等属性内引用）。与
/// `extract_img_srcs` 同模式：复用 `zero_dom` 解析（DOM 精确，比正则稳健）。
/// tokenizer 消费方（图片 url 扫描）走 [`extract_html_css_image_urls`]，不走拼接。
pub fn extract_html_style_text(html: &str) -> String {
    let (style_blocks, inline_attrs) = extract_html_style_blocks(html);
    let mut out = String::new();
    for text in &style_blocks {
        out.push_str(text);
        // 括在注释内：parser 消费方（extract_font_faces / extract_used_font_families）
        // 视整段为单个 comment token，不触发错误恢复吞噬后续规则（裸 `)` 会让解析器
        // 丢弃之后全部规则——inline style 属性块因此在门禁侧全部失联）。tokenizer
        // 消费方对块尾未终止 url( 的终止不依赖分隔符——走
        // [`extract_html_css_image_urls`] 逐块 EOF 边界，见其文档。
        out.push_str("\n/* ) */\n");
    }
    for (index, attr) in inline_attrs.iter().enumerate() {
        // 使用即取字体门禁（extract_used_font_families）按样式表语法解析该文本——声明必须
        // 位于规则块内，故属性值包一层中性选择器块（对 url() 文本扫描无影响；逐属性独立
        // 块还隔离了单个属性内不配对花括号的跨属性吞噬）。选择器按属性序号唯一化，
        // 避免级联覆盖判定把不同元素的 inline 字体声明误当同一选择器互相覆盖。
        out.push_str(&format!("zw-inline-{index}{{"));
        out.push_str(attr);
        out.push_str("}\n");
    }
    out
}

/// [`extract_html_style_text`] 与 [`extract_html_css_image_urls`] 的共享提取面：
/// `<style>` 块原文序列 + inline `style=` 属性值序列（均保持文档顺序）。通配 `"*"`
/// 匹配所有元素（R1796：inline 属性值亦是 CSS 文本）。
fn extract_html_style_blocks(html: &str) -> (Vec<String>, Vec<String>) {
    let doc = zero_dom::parse_html(html);
    let mut style_blocks = Vec::new();
    for style_id in doc.get_elements_by_tag_name("style") {
        if let Some(text) = doc.text_content(style_id) {
            style_blocks.push(text);
        }
    }
    let mut inline_attrs = Vec::new();
    for elem_id in doc.get_elements_by_tag_name_ns(None, "*") {
        if let Some(style_attr) = doc.get_attribute(elem_id, "style") {
            inline_attrs.push(style_attr);
        }
    }
    (style_blocks, inline_attrs)
}

/// R1794/R1796：文档级 CSS `url()` **图片**引用——`<style>` 块与 inline `style=`
/// 属性逐块独立过 [`extract_css_image_urls`]（每块一个 EOF 边界），跨块去重保首次
/// 出现序，@font-face / @import 排除与单文本扫描一致（data: 自 R5357 起纳入）。
///
/// 与「[`extract_html_style_text`] 拼接后一次扫描」的分道原因：块尾未终止 url( 的
/// 终止判定——tokenizer（`consume_url`）在字符串被块界换行截断后要求下一非空白字符
/// 恰为 `)`，注释分隔符不可见即整段判 bad-url 丢弃（`extract_css_urls_unterminated_
/// at_style_close` 回归实证）；裸 `)` 分隔符则毒化 parser 消费方（见
/// [`extract_html_style_text`] 注释）。EOF 恢复对两类消费方均无害：tokenizer 块末
/// EOF 闭合出干净 url（R2134 语义——与 painter 同 key，image cache 不 miss），parser
/// 每块本就独立无需分隔符。
pub fn extract_html_css_image_urls(html: &str) -> Vec<String> {
    fn push_unique(urls: &mut Vec<String>, css: &str) {
        for url in extract_css_image_urls(css) {
            if !urls.contains(&url) {
                urls.push(url);
            }
        }
    }
    let (style_blocks, inline_attrs) = extract_html_style_blocks(html);
    let mut urls = Vec::new();
    for text in &style_blocks {
        push_unique(&mut urls, text);
    }
    // tokenizer 只认 url( token，`zw-inline{}` 包裹仅为 parser 侧声明须位于规则块内，
    // 此处裸属性值扫描即可。
    for attr in &inline_attrs {
        push_unique(&mut urls, attr);
    }
    urls
}

/// 去除 XHTML CDATA 包装（`<![CDATA[...]]>`）。
///
/// html5ever 仅支持 HTML 模式解析，会将 `<style>` 中的 CDATA 标记
/// 作为文本内容保留。CSS 解析器遇到 `<![CDATA[` 时，错误恢复路径
/// 会贪婪吞噬后续所有 token（`[` 触发 `skip_to_rbracket()`），
/// 导致整个样式表提取 0 条规则。因此必须在传递给 CSS 解析器前去除。
pub fn strip_cdata(css: &str) -> std::borrow::Cow<'_, str> {
    if let Some(stripped) = css.strip_prefix("<![CDATA[").and_then(|s| s.strip_suffix("]]>")) {
        std::borrow::Cow::Owned(stripped.to_string())
    } else {
        std::borrow::Cow::Borrowed(css)
    }
}

/// 去除 `<script>` 内的 XHTML CDATA 包装，兼容两种写法：
/// - 裸 `<![CDATA[ ... ]]>`（CSS21 .xht 套件绝大多数）
/// - `//<![CDATA[ ... //]]>`（JS 行注释隐藏 CDATA，HTML/XHTML 双兼容写法）
///
/// 与 [`strip_cdata`]（专用于 `<style>` CSS）的区别：脚本侧另需处理 `//` 注释前缀。
/// `//` 不会出现在 CSS CDATA 中（CSS 注释是 `/* */`），故二者独立。
fn strip_script_cdata(code: &str) -> &str {
    let mut s = code;
    if let Some(rest) = s.strip_prefix("//<![CDATA[").or_else(|| s.strip_prefix("<![CDATA[")) {
        s = rest;
    }
    if let Some(rest) = s.strip_suffix("//]]>").or_else(|| s.strip_suffix("]]>")) {
        s = rest;
    }
    s
}

/// 提取文档级 CSP 政策源（security-hardening M2-s1）：`<meta
/// http-equiv="content-security-policy" content="...">` 的 content 值，文档序。
///
/// spec CSP3 §meta-element（https://www.w3.org/TR/CSP3/#delivery-html-meta-element）：
/// 仅 `<head>` 内的 meta 生效（body 内忽略）；http-equiv 匹配大小写不敏感；同一文档
/// 多个 meta → 多政策并集（任一阻止即阻止）。`Content-Security-Policy-Report-Only`
/// 由调用方单独区分（本函数只返回 enforce 面）。空 content 忽略（无政策语义）。
pub fn extract_meta_csp_policies(html: &str) -> Vec<String> {
    let doc = zero_dom::parse_html(html);
    let head_ids: Vec<zero_dom::NodeId> = doc.get_elements_by_tag_name("head");
    let mut policies = Vec::new();
    for meta_id in doc.get_elements_by_tag_name("meta") {
        let http_equiv = doc.get_attribute(meta_id, "http-equiv").unwrap_or_default();
        if !http_equiv.trim().eq_ignore_ascii_case("content-security-policy") {
            continue;
        }
        // head 祖先检查（spec：body 内 meta 不适用）。head_ids 非空且 meta 在其子树内。
        let in_head = head_ids.iter().any(|head_id| {
            let mut cur = Some(meta_id);
            while let Some(id) = cur {
                if *head_id == id {
                    return true;
                }
                cur = doc.parent_node(id);
            }
            false
        });
        if !in_head {
            continue;
        }
        if let Some(content) = doc.get_attribute(meta_id, "content") {
            let content = content.trim();
            if !content.is_empty() {
                policies.push(content.to_string());
            }
        }
    }
    policies
}

/// 提取文档级 Report-Only CSP 政策源（刀rpscr，wptfyi-network report-only 静态
/// script 门）——`<meta http-equiv="content-security-policy-report-only"
/// content="...">` 的 content 值，文档序。判定链同 [`extract_meta_csp_policies`]（
/// 仅 head 内 meta 生效、大小写不敏感、多政策并集），与 enforce 面独立通道不混并
///（enforce 提取器只认 `content-security-policy` 键）。RO 违规仅上报不执法，
/// disposition='report' 由消费侧（webview 静态 script 门）负责。
/// https://www.w3.org/TR/CSP3/#report-only
pub fn extract_meta_csp_report_only_policies(html: &str) -> Vec<String> {
    let doc = zero_dom::parse_html(html);
    let head_ids: Vec<zero_dom::NodeId> = doc.get_elements_by_tag_name("head");
    let mut policies = Vec::new();
    for meta_id in doc.get_elements_by_tag_name("meta") {
        let http_equiv = doc.get_attribute(meta_id, "http-equiv").unwrap_or_default();
        if !http_equiv
            .trim()
            .eq_ignore_ascii_case("content-security-policy-report-only")
        {
            continue;
        }
        let in_head = head_ids.iter().any(|head_id| {
            let mut cur = Some(meta_id);
            while let Some(id) = cur {
                if *head_id == id {
                    return true;
                }
                cur = doc.parent_node(id);
            }
            false
        });
        if !in_head {
            continue;
        }
        if let Some(content) = doc.get_attribute(meta_id, "content") {
            let content = content.trim();
            if !content.is_empty() {
                policies.push(content.to_string());
            }
        }
    }
    policies
}

/// 提取 `<link rel~=modulepreload>` 的 href 列表（刀mpre，wptfyi-network
/// strict-dynamic modulepreload 判据页），文档序、href 原文（相对/绝对均可能，
/// 归一与源匹配在消费侧按 script src 同链解析）。
///
/// rel 按空白分词后任意 token 等于 `modulepreload`（ASCII 大小写不敏感——HTML
/// rel token 语义）即命中；generic `rel=preload`（含 `as=script`）不命中——
/// 只有 modulepreload 进入 module map，是 strict-dynamic 下 parser-inserted
/// module 的放行依据（generic preload 是 classic fetch，不产 module map 条目；
/// 异 URL modulepreload 亦不放行——精确 URL 匹配在消费侧做）。
/// https://html.spec.whatwg.org/multipage/links.html#link-type-modulepreload
/// https://w3c.github.io/webappsec-csp/#strict-dynamic-usage
pub fn extract_modulepreload_urls(html: &str) -> Vec<String> {
    let doc = zero_dom::parse_html(html);
    let mut urls = Vec::new();
    for link_id in doc.get_elements_by_tag_name("link") {
        let rel = doc.get_attribute(link_id, "rel").unwrap_or_default();
        if !rel
            .split_ascii_whitespace()
            .any(|token| token.eq_ignore_ascii_case("modulepreload"))
        {
            continue;
        }
        if let Some(href) = doc.get_attribute(link_id, "href") {
            let href = href.trim();
            if !href.is_empty() {
                urls.push(href.to_string());
            }
        }
    }
    urls
}

/// 首个生效 CSP meta 元素开标签结束位（刀rpcsp-ss）——`>` 后一位；无 CSP meta 返
/// None。
///
/// CSP meta 位置语义（CSP3 §meta-element 政策注入时机）：meta 只治理文档序在其
/// **之后**的元素——meta 前的 `style` 属性/`<style>`/link 不受文档级政策约束
///（inline-style-attribute-on-html 语料判据：`<html style>` 在 meta 前不阻止）。
/// 原文扫描（引号感知开标签界，同 attr 提取器规）——DOM 树不保源偏移，位置门需
/// 字节区间。FIXME(compat)：仅定位**首个** CSP meta；多 meta 文档中「meta1 后
/// meta2 前」元素应只受 meta1 约束（链式近似为全链，语料单 meta 形态暂无差异面）。
/// https://www.w3.org/TR/CSP3/#delivery-html-meta-element
pub fn extract_first_csp_meta_end(html: &str) -> Option<usize> {
    let lower_all = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let mut cursor = 0usize;
    while let Some(rel) = lower_all[cursor..].find("<meta") {
        let lt = cursor + rel;
        // 标签界完整性：`<meta` 后须非字母数字（`<metark>` 非 meta 元素）。
        let after = lower_all[lt + 5..].chars().next();
        if after.is_some_and(|c| c.is_ascii_alphanumeric()) {
            cursor = lt + 5;
            continue;
        }
        let Some(gt_rel) = open_tag_gt_offset(&bytes[lt..]) else {
            break;
        };
        let open_tag = &html[lt..=lt + gt_rel];
        let equiv = attr_value_span_from_open_tag(open_tag, "http-equiv")
            .map(|(s, e)| open_tag[s..e].trim().eq_ignore_ascii_case("content-security-policy"))
            .unwrap_or(false);
        if equiv {
            return Some(lt + gt_rel + 1);
        }
        cursor = lt + gt_rel + 1;
    }
    None
}

/// 提取每个 `<script>` 元素是否位于首个生效 CSP meta **之前**（刀cspmeta——
/// meta 政策插入点作用域，M2-s2 FIXME 脚本车道收口）。true = script 开标签起点
/// 在首个生效 CSP meta 开标签结束位（[`extract_first_csp_meta_end`]）之前 → 该
/// parser-inserted script 不受该 meta 政策约束（CSP3 §meta-element 政策注入时
/// 机：meta 只治理其插入**之后**解析的元素——default-src/default-src-inline-blocked
/// 判据面：meta 前注册 SPV listener 的 inline 必须放行，否则页面收不到任何违规）。
///
/// 序号口径 = 原文 `<script` 元素开标签出现序，与 [`extract_script_csp_info`] 的
/// DOM 全量 script 序号对齐。扫描按 HTML tokenizer 语义做内容感知：script/style
/// raw text 与注释内的 `<script` 字面量不计（投递面 harness 块内联整份
/// testharness.js 源，其 JS 注释含 `<script>` 字面量——朴素 find 扫描把它计入，
/// 旗标表多一项且其后序号整体前移，body inline 读到 harness 注释项 true＝误豁免
/// 逃检，probe-meta2 定谳）。残差：attribute value/template 内容含 `<script` 等
/// 病态形态仍可能错位（同 [`extract_script_source_positions`] 口径注记）。
/// 无 CSP meta → 空 vec（宿主侧缺位恒不豁免——政策装配唯一喂源是 meta 提取，
/// header 面缺席无越界豁免风险）。
/// https://www.w3.org/TR/CSP3/#delivery-html-meta-element
/// https://html.spec.whatwg.org/multipage/parsing.html#script-data-state
pub fn extract_script_before_csp_meta_flags(html: &str) -> Vec<bool> {
    let Some(meta_end) = extract_first_csp_meta_end(html) else {
        return Vec::new();
    };
    let lower = html.to_ascii_lowercase();
    let mut flags = Vec::new();
    // 刀nonceable：tokenizer 走位扫描（与 extract_style_elements_csp 同构）——
    // `<script`/`<style` 开标签只在「注释/doctype/其他开标签（含其引号属性区）/
    // RAWTEXT 体外」可达。旧全局 find 把属性值内字面量（non-nonceable-elements
    // 语料 `data="<style">`）误认成开标签：幻影条目吞掉后续真 script 的旗标位，
    // flags 序号与 script_csp_info 错位（meta 前脚本误获豁免/后脚本误受治理）。
    let bl = lower.as_bytes();
    let len = bl.len();
    let skip_to_gt = |mut k: usize| -> usize {
        let mut quote = 0u8;
        while k < len {
            let c = bl[k];
            if quote != 0 {
                if c == quote {
                    quote = 0;
                }
            } else if c == b'"' || c == b'\'' {
                quote = c;
            } else if c == b'>' {
                return k + 1;
            }
            k += 1;
        }
        len
    };
    let name_boundary = |k: usize| -> bool {
        bl.get(k)
            .is_some_and(|&c| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'/' | b'>'))
    };
    // raw text 体跳读：`</tag` 边界感知（`</scriptx` 字母后续仍是 RAWTEXT，tokenizer
    // end-tag 名全等语义）。闭合找不到（文档截断）→ 扫描毕。
    let skip_rawtext = |body_at: usize, close: &str| -> Option<usize> {
        let mut search_at = body_at;
        loop {
            let rc = lower[search_at..].find(close)?;
            let at = search_at + rc;
            let after = lower[at + close.len()..].chars().next();
            if !after.is_some_and(|c| c.is_ascii_alphanumeric()) {
                return Some(at);
            }
            search_at = at + close.len();
        }
    };
    let mut i = 0usize;
    while i < len {
        if bl[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &lower[i..];
        if rest.starts_with("<!--") {
            // 注释体无元素开标签：跳到 "-->" 之后（`<!--` 本身不含 '>'，注释体
            // 内的 '>' 不构成开标签界——必须走闭合序列）。
            i = match lower[i + 4..].find("-->") {
                Some(rc) => i + 4 + rc + 3,
                None => len,
            };
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            i = match bl[i + 2..].iter().position(|&c| c == b'>') {
                Some(p) => i + 2 + p + 1,
                None => len,
            };
            continue;
        }
        let nb1 = bl.get(i + 1).copied();
        let is_letter = nb1.is_some_and(|c| c.is_ascii_alphabetic());
        if is_letter && len - i >= 7 && bl[i..i + 7].eq_ignore_ascii_case(b"<script") && name_boundary(i + 7) {
            flags.push(i < meta_end);
            let body_at = skip_to_gt(i);
            i = match skip_rawtext(body_at, "</script") {
                Some(at) => match lower[at..].find('>') {
                    Some(cgt) => at + cgt + 1,
                    None => len,
                },
                None => len,
            };
            continue;
        }
        if is_letter && len - i >= 6 && bl[i..i + 6].eq_ignore_ascii_case(b"<style") && name_boundary(i + 6) {
            let body_at = skip_to_gt(i);
            i = match skip_rawtext(body_at, "</style") {
                Some(at) => match lower[at..].find('>') {
                    Some(cgt) => at + cgt + 1,
                    None => len,
                },
                None => len,
            };
            continue;
        }
        if is_letter {
            // 普通开标签：整标签跳读（属性值字面量 `<script`/`<style` 同被跳过）。
            i = skip_to_gt(i);
            continue;
        }
        if nb1 == Some(b'/') {
            i = match bl[i + 2..].iter().position(|&c| c == b'>') {
                Some(p) => i + 2 + p + 1,
                None => len,
            };
            continue;
        }
        i += 1;
    }
    flags
}

/// 单个 `<script>` 元素的 CSP 检查点输入面（security-hardening M2-s1）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptElementCsp {
    /// `nonce` 属性值（缺失/空 → None）。
    pub nonce: Option<String>,
    /// `data-zw-harness` 标记（runner 注入的基础设施脚本——harness、testdriver
    /// stub、inline_extras）。上游这些脚本为同源外链（天然过 'self'），本地无网络
    /// 投递才内联——属投递形态差异而非页面内容，CSP 检查点豁免。
    pub zw_harness: bool,
    /// s261：`data-inline` 原始 src 记录（runner 投递内联的**页面内容**脚本——
    /// `data-zw-inlined` 标记面）。上游为外链（'self'/nonce/hash 按其 URL/属性
    /// 检查），内联投递丢 src——宿主检查点按此值走外链 URL 检查路径（同源放行/
    /// 异源阻止），不按内联 hash 路径误判。
    pub inlined_src: Option<String>,
    /// s349：元素 child text content **原文**（CSP inline hash 源——spec
    /// source-list hash matching 对 inline script 按元素 child text content 原文
    /// 摘要，不做 trim。执行体（`extract_page_scripts`）为 trim 后文本，JS 语义
    /// 等价但不可作 hash 源——带缘空白/多行内联脚本原文摘要 ≠ trim 摘要
    ///（script-text-modifications-csp 语料 pin = 含首换行原文摘要实证）。
    /// 外链 src 形元素无文本子 → 恒空串（消费侧仅内联形态读取且空串摘要无意义）。
    /// https://w3c.github.io/webappsec-csp/#source-list-hash-matching-algorithm
    /// https://html.spec.whatwg.org/multipage/infrastructure.html#child-text-content
    pub raw_text: Option<String>,
    /// 刀sdprop2（wptfyi-network Step B）：`integrity` 属性原文（SRI metadata，空格
    /// 分隔多 hash；缺失/空 → None）。CSP3 §6.6.2.3：hash source 可匹配 script 元素
    /// 的 integrity 属性（外链 script 的 hash 匹配无须取回响应体）——strict-dynamic
    /// 丢弃语义下 integrity 匹配是外链唯一 hash 放行道（hashes 语料 SRI 子测）。
    /// https://w3c.github.io/webappsec-csp/#match-element-to-source-list
    pub integrity: Option<String>,
    /// 刀nonceable：CSP3 §6.7.3.1 is-element-nonceable 反走私判定——任一属性
    /// **名或值**含 ASCII 大小写不敏感 `<script`/`<style`/`<link` → true（Not
    /// Nonceable，nonce 源不采信，nonce-only 政策下阻断）。true = 属性标记序列
    /// 可被走私进 nonce 政策面（markup 拼接注入形态），真浏览器同拒（本地
    /// chromium oracle 实证：`data="<script"`/`"<sCRIpt"`/`"<style"`/`"<link"`
    /// 均抑制执行，`"aaa<scri"`/`"xyz"` 不抑制）。或开标签含**重复属性名**
    /// （duplicate-attribute parse error——DOM 丢弃重名视图，回原文开标签区判，
    /// 刀nonceline 臂）→ true。
    /// https://w3c.github.io/webappsec-csp/#is-element-nonceable
    pub nonce_poisoned: bool,
}

/// 提取每个 `<script>` 元素的 CSP 检查点输入（nonce + harness 标记 + 内联投递
/// 原始 src）。
///
/// 返回向量按**全部** `<script>` 元素（含非 JS 类型——与
/// [`extract_page_scripts_indexed`] 的 `this_idx` 序号口径一致）文档序对齐：第 n 项
/// 即第 n 个 script 元素。宿主 CSP 检查点据此以 O(1) 取当前脚本元素的检查输入，
/// 无需改 [`extract_page_scripts`] 返回形状。
pub fn extract_script_csp_info(html: &str) -> Vec<ScriptElementCsp> {
    let doc = zero_dom::parse_html(html);
    // 刀nonceline：重复属性名臂（CSP3 §6.7.3.1 第 3 步）——DOM 已丢弃重名属性，
    // 下方 marker 扫描只见存活属性；重名形态（scriptTest8/9 判据）回原文开标签
    // 区判（序号口径 = script_open_tag_spans 扫描序 = DOM script 文档序）。
    let duplicate_attrs = extract_script_duplicate_attributes(html);
    doc.get_elements_by_tag_name("script")
        .into_iter()
        .enumerate()
        .map(|(script_ord, script_id)| ScriptElementCsp {
            nonce: doc
                .get_attribute(script_id, "nonce")
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty()),
            zw_harness: doc.get_attribute(script_id, "data-zw-harness").is_some(),
            inlined_src: doc
                .get_attribute(script_id, "data-inline")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            raw_text: doc.child_text_content(script_id),
            integrity: doc
                .get_attribute(script_id, "integrity")
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty()),
            nonce_poisoned: doc.get(script_id).is_some_and(|node| match node {
                zero_dom::NodeData {
                    kind: zero_dom::NodeKind::Element(e),
                    ..
                } => e.attributes.iter().any(|a| {
                    let poisoned = |s: &str| {
                        let low = s.to_ascii_lowercase();
                        low.contains("<script") || low.contains("<style") || low.contains("<link")
                    };
                    let name = match a.name.prefix.as_ref() {
                        Some(p) => format!("{}:{}", &**p, &*a.name.local),
                        None => a.name.local.to_string(),
                    };
                    poisoned(&name) || poisoned(&a.value)
                }),
                _ => false,
            }) || duplicate_attrs.get(script_ord).copied().unwrap_or(false),
        })
        .collect()
}

/// 提取每个 `<script>` 元素的 `referrerpolicy` 属性原文（html-semantics s268——
/// referrer-policies.sub 判据面：module 脚本元素级策略 govern 其静态 import 图
/// 的取回 Referer）。
///
/// 返回向量序号口径同 [`extract_script_csp_info`]（全部 script 元素文档序）。属性
/// 缺失/空 → None（继承文档策略/spec 默认——label 合法性校验在消费侧，非法
/// label 按 spec 忽略后顺延）。
/// https://w3c.github.io/webappsec-referrer-policy/#referrer-policy-attribute
/// https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
pub fn extract_script_referrer_policies(html: &str) -> Vec<Option<String>> {
    let doc = zero_dom::parse_html(html);
    doc.get_elements_by_tag_name("script")
        .into_iter()
        .map(|script_id| {
            doc.get_attribute(script_id, "referrerpolicy")
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
        })
        .collect()
}

/// 提取每个 `<script>` 元素的 credentials mode（html-semantics s338——dynamic-import
/// credentials 判据面：模块脚本元素 `crossorigin` 属性决定其 credentials mode，动态
/// `import()` 取回沿用该 mode）。
///
/// 返回向量序号口径同 [`extract_script_csp_info`]（全部 script 元素文档序）。
/// `use-credentials`（ASCII 大小写不敏感）→ `Some("include")`；缺失/`anonymous`/
/// 非法值（spec invalid value default = anonymous）→ `None`（消费侧缺省
/// same-origin）。
/// https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
pub fn extract_script_credentials(html: &str) -> Vec<Option<String>> {
    let doc = zero_dom::parse_html(html);
    doc.get_elements_by_tag_name("script")
        .into_iter()
        .map(|script_id| {
            doc.get_attribute(script_id, "crossorigin").and_then(|v| {
                if v.trim().eq_ignore_ascii_case("use-credentials") {
                    Some("include".to_string())
                } else {
                    None
                }
            })
        })
        .collect()
}

/// 提取每个 `<script>` 元素 `crossorigin` 属性**在场**布尔（刀k576b——classic 外链
/// 脚本基 URL 消毒判据面）。[`extract_script_credentials`] 只区分
/// `use-credentials`，`anonymous`/空值与缺失同归 `None`，无法表达「属性在场」；
/// classic 车道 spec CORS setting 判定需要的是在场性：无属性 → request mode
/// no-cors（跨源 response → mutedErrors → 脚本基 URL 消毒 about:blank），任一值
/// 在场 → CORS mode（不消毒）。
///
/// 返回向量序号口径同 [`extract_script_csp_info`]（全部 script 元素文档序）。
/// https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-classic-script
pub fn extract_script_crossorigin_any(html: &str) -> Vec<bool> {
    let doc = zero_dom::parse_html(html);
    doc.get_elements_by_tag_name("script")
        .into_iter()
        .map(|script_id| doc.get_attribute(script_id, "crossorigin").is_some())
        .collect()
}

/// `<script>` 开标签 tokenizer 走位 span（刀nonceline——四消费面共用扫描序）：
/// 返回（开标签 `<` 偏移, `>` 后内容起点偏移）按文档序。
///
/// 与 [`extract_script_before_csp_meta_flags`] 同构走位：注释体（`<!--`→`-->`）、
/// doctype/处理指令（`<!`/`<?`→`>`）、普通开标签（引号感知跳 `>`——属性值内
/// `>` 不闭合标签）整段跳读；`<script`/`<style` 开标签（tag-name 边界感知）记录
/// 后按 RAWTEXT 体跳读（`</script`/`</style` 边界感知——`</scriptx` 字母后续仍是
/// 体）。脚本体**字符串字面量**中的 `<script`（nonce-enforce-blocked 判据形）不构
/// 成开标签——旧全局 find 逐体字面量幻影插表，吞掉后续真开标签的序位（位置表
/// 行号错位判例）。消费面：[`extract_script_source_positions`]、
/// [`extract_script_first_code_lines`]、[`extract_script_duplicate_attributes`] 与
/// runner `remap_prepared_scripts`（runner prepared 序号空间同源）。
/// **序号口径 = 原文 `<script` 开标签文档序**，与 [`extract_page_scripts_indexed`]
/// 的 DOM 全量 script 序号对齐（分歧仅在 template/textarea-title RCDATA 体等病态
/// 形态——FIXME：遇到时按 DOM 源偏移改表）。
/// https://html.spec.whatwg.org/multipage/parsing.html#script-data-state
pub fn script_open_tag_spans(html: &str) -> Vec<(usize, usize)> {
    let lower = html.to_ascii_lowercase();
    let bl = lower.as_bytes();
    let len = bl.len();
    let skip_to_gt = |mut k: usize| -> usize {
        let mut quote = 0u8;
        while k < len {
            let c = bl[k];
            if quote != 0 {
                if c == quote {
                    quote = 0;
                }
            } else if c == b'"' || c == b'\'' {
                quote = c;
            } else if c == b'>' {
                return k + 1;
            }
            k += 1;
        }
        len
    };
    let name_boundary = |k: usize| -> bool {
        bl.get(k)
            .is_some_and(|&c| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'/' | b'>'))
    };
    // raw text 体跳读：`</tag` 边界感知（`</scriptx` 字母后续仍是 RAWTEXT，tokenizer
    // end-tag 名全等语义）。闭合找不到（文档截断）→ 扫描毕。
    let skip_rawtext = |body_at: usize, close: &str| -> Option<usize> {
        let mut search_at = body_at;
        loop {
            let rc = lower[search_at..].find(close)?;
            let at = search_at + rc;
            let after = lower[at + close.len()..].chars().next();
            if !after.is_some_and(|c| c.is_ascii_alphanumeric()) {
                return Some(at);
            }
            search_at = at + close.len();
        }
    };
    let mut spans = Vec::new();
    let mut i = 0usize;
    while i < len {
        if bl[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &lower[i..];
        if rest.starts_with("<!--") {
            // 注释体无元素开标签：跳到 "-->" 之后。
            i = match lower[i + 4..].find("-->") {
                Some(rc) => i + 4 + rc + 3,
                None => len,
            };
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            i = match bl[i + 2..].iter().position(|&c| c == b'>') {
                Some(p) => i + 2 + p + 1,
                None => len,
            };
            continue;
        }
        let nb1 = bl.get(i + 1).copied();
        let is_letter = nb1.is_some_and(|c| c.is_ascii_alphabetic());
        if is_letter && len - i >= 7 && bl[i..i + 7].eq_ignore_ascii_case(b"<script") && name_boundary(i + 7) {
            // 内容起点 = 引号感知 `>` 后首字符。
            let content_at = skip_to_gt(i);
            spans.push((i, content_at));
            i = match skip_rawtext(content_at, "</script") {
                Some(at) => match lower[at..].find('>') {
                    Some(cgt) => at + cgt + 1,
                    None => len,
                },
                None => len,
            };
            continue;
        }
        if is_letter && len - i >= 6 && bl[i..i + 6].eq_ignore_ascii_case(b"<style") && name_boundary(i + 6) {
            let body_at = skip_to_gt(i);
            i = match skip_rawtext(body_at, "</style") {
                Some(at) => match lower[at..].find('>') {
                    Some(cgt) => at + cgt + 1,
                    None => len,
                },
                None => len,
            };
            continue;
        }
        if is_letter {
            // 普通开标签：整标签跳读（属性值字面量 `<script` 同被跳过）。
            i = skip_to_gt(i);
            continue;
        }
        if nb1 == Some(b'/') {
            i = match bl[i + 2..].iter().position(|&c| c == b'>') {
                Some(p) => i + 2 + p + 1,
                None => len,
            };
            continue;
        }
        i += 1;
    }
    spans
}

/// 每个 `<script>` 开标签是否含**重复属性名**（tokenizer 原文走读，DOM 侧不可见）。
///
/// HTML 解析对重名属性首现生效、后续丢弃——DOM `attributes` 已无重名视图，
/// CSP3 §6.7.3.1 第 3 步（duplicate-attribute parse error → Not Nonceable）只能
/// 回原文开标签区判。属性名态走读：名段止于 ASCII 空白/`/`/`>`/`=`（ASCII 小写
/// 归一判重）；`=` 后取值区按 tokenizer 三态整段跳（双/单引号至配对引号，无引号
/// 止于空白/eof），引号内 `=`/空白不误开新属性名。序号口径 =
/// [`script_open_tag_spans`] 同一扫描序。判据形：non-nonceable-elements
/// scriptTest8/9（`attribute attribute` 重名形）——DOM 形态丢重名恒漏判，
/// 本表补原文臂。
/// https://html.spec.whatwg.org/multipage/parsing.html#attribute-name-state
/// https://w3c.github.io/webappsec-csp/#is-element-nonceable
pub fn extract_script_duplicate_attributes(html: &str) -> Vec<bool> {
    script_open_tag_spans(html)
        .into_iter()
        .map(|(open_at, content_at)| {
            // 属性区 = 开标签名后至 `>` 前（content_at 指向 `>` 后首字符）。
            let region = &html.as_bytes()[open_at + 7..content_at.saturating_sub(1)];
            let mut seen: Vec<String> = Vec::new();
            let mut k = 0usize;
            while k < region.len() {
                // before-attribute-name 态：空白与 `/` 丢弃。
                if matches!(region[k], b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'/') {
                    k += 1;
                    continue;
                }
                // 属性名态：名段止于空白/`/`/`>`/`=`（`>` 已排除出区域）。
                let start = k;
                while k < region.len() && !matches!(region[k], b'=' | b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'/') {
                    k += 1;
                }
                let name = String::from_utf8_lossy(&region[start..k]).to_ascii_lowercase();
                if seen.contains(&name) {
                    return true;
                }
                seen.push(name);
                if k < region.len() && region[k] == b'=' {
                    k += 1;
                    // before-attribute-value 态：空白丢弃。
                    while k < region.len() && matches!(region[k], b' ' | b'\t' | b'\n' | b'\r' | b'\x0C') {
                        k += 1;
                    }
                    if k < region.len() && (region[k] == b'"' || region[k] == b'\'') {
                        let quote = region[k];
                        k += 1;
                        while k < region.len() && region[k] != quote {
                            k += 1;
                        }
                        if k < region.len() {
                            k += 1; // 配对引号
                        }
                    } else {
                        // 无引号值态：止于空白/eof（'>' 不在区域内）。
                        while k < region.len() && !matches!(region[k], b' ' | b'\t' | b'\n' | b'\r' | b'\x0C') {
                            k += 1;
                        }
                    }
                }
            }
            false
        })
        .collect()
}

/// 提取每个 `<script>` 元素**内容起始位置**的 1-based 行/列号（security-hardening
/// M2-s2）——CSP 违规事件 `lineNumber`/`columnNumber` 源（spec CSP3
/// §create-violation-for-global 第 2 步：正在执行脚本且可提取时设置——被阻内联
/// 脚本位置 = 内容首字符在文档源的行列）。
///
/// 走 [`script_open_tag_spans`]（tokenizer 走位——脚本体字符串字面量/注释/RAWTEXT
/// 体内 `<script` 不占表位；引号内 `>` 不闭合开标签）。**序号口径 = 原文开标签
/// 文档序**，与 [`extract_page_scripts_indexed`] 的 DOM 全量 script 序号对齐
/// （分歧仅在 template/textarea-title RCDATA 体等病态形态——FIXME：遇到时按 DOM
/// 源偏移改表）。向量含全部 `<script>`（含非 JS），与 this_idx 口径一致。
pub fn extract_script_source_positions(html: &str) -> Vec<(u32, u32)> {
    script_open_tag_spans(html)
        .into_iter()
        .map(|(_open_at, content_abs)| {
            // 1-based 行 = 前缀 '\n' 计数 + 1；1-based 列 = 行内偏移 + 1。
            let prefix = &html[..content_abs];
            let line = prefix.bytes().filter(|b| *b == b'\n').count() as u32 + 1;
            let line_start = prefix.rfind('\n').map(|i| i + 1).unwrap_or(0);
            let column = (content_abs - line_start) as u32 + 1;
            (line, column)
        })
        .collect()
}

/// 每个 `<script>` 开标签内**内容首非空白字符**的文档行（1-based，与
/// [`extract_script_source_positions`] 同一 [`script_open_tag_spans`] 扫描序）。
///
/// k270（s336 报告位置保真）：strict 车道编译源 = trim 后脚本内容——V8 message
/// 行是 trim 后内容相对坐标，catch 片换算文档行需「内容首非空白字符」所在文档行
/// 作基（内容起点自身可能是换行/空白，首码行 ≠ 内容起点行）。全空白/空内容取
/// 内容起点行（不被 strict 车道编译，无消费面）。
pub fn extract_script_first_code_lines(html: &str) -> Vec<u32> {
    script_open_tag_spans(html)
        .into_iter()
        .map(|(_open_at, content_abs)| {
            // 内容起点行（1-based）+ 起点至首非空白字符间换行数 = 首码行。
            let prefix = &html[..content_abs];
            let line = prefix.bytes().filter(|b| *b == b'\n').count() as u32 + 1;
            let leading_newlines = html[content_abs..]
                .bytes()
                .take_while(|b| b.is_ascii_whitespace())
                .filter(|b| *b == b'\n')
                .count() as u32;
            line + leading_newlines
        })
        .collect()
}

/// 每个 `<script>` 元素（DOM 文档序）位置生效的文档基 URL（绝对；无 `<base>` → 页面 URL）。
///
/// s90（string-compilation base URL 面）spec
/// https://html.spec.whatwg.org/multipage/webappapis.html#concept-scripts-base-url
/// ——内联脚本的基 URL 在脚本创建（parse）时刻取文档基 URL 快照（后续 `<base>`
/// 变更不回溯）；调用方对外链经典脚本另用其绝对 src（外链脚本基 URL = 自身
/// URL），不经本表。DOM 前序遍历（与 [`extract_page_scripts_indexed`] 的
/// this_idx 同一序号空间——全部 `<script>` 元素、含 template 内计数项）。
/// `<base>` 无 href 跳过（spec first base **with an href attribute**）；href
/// 解析失败回落页面 URL。
pub fn script_effective_base_urls(html: &str, page_url: &str) -> Vec<String> {
    let doc = zero_dom::parse_html(html);
    let mut bases: Vec<String> = Vec::new();
    let mut current_base: Option<String> = None;
    // 显式栈 DFS（子节点逆序入栈 = 前序文档序）。
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get(id) else { continue };
        if let zero_dom::NodeKind::Element(e) = &node.kind {
            // tag_name HTML 命名空间 ASCII 大写（node.rs tag_name 契约）——归一小写匹配。
            match e.tag_name().to_ascii_lowercase().as_str() {
                "base" => {
                    if let Some(href) = doc.get_attribute(id, "href").filter(|h| !h.is_empty()) {
                        current_base = Some(
                            url::Url::parse(page_url)
                                .ok()
                                .and_then(|u| u.join(&href).ok())
                                .map(|u| u.to_string())
                                .unwrap_or_else(|| page_url.to_string()),
                        );
                    }
                }
                "script" => {
                    bases.push(current_base.clone().unwrap_or_else(|| page_url.to_string()));
                }
                _ => {}
            }
        }
        for child in node.children.iter().rev() {
            stack.push(*child);
        }
    }
    bases
}

/// 单个 `<style>` 元素的 CSP 检查点输入面（security-hardening M2-s3）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleElementCsp {
    /// `nonce` 属性值（缺失/空 → None）。
    pub nonce: Option<String>,
    /// 内容原始文本（未 trim——hash 由调用方对 trim 后内容计算）。
    pub content: String,
    /// 内容起始字节偏移（原文）。
    pub content_start: usize,
    /// 内容结束字节偏移（原文， exclusive——`</style` 之前）。
    pub content_end: usize,
    /// s412（html-semantics M2）：声明式 CSS module 判定——开标签 `type` 属性
    /// （trim 后 ASCII 大小写不敏感）恰为 `module`。此类元素按 CSS module scripts
    /// 提案（tentative，Edge explainer）具 module script + style 双重身份，宿主
    /// 检查点须**同时**过 style-src 与 script-src（普通 style 只查 style-src），
    /// 阻断时另派 error 事件（module 语义——普通 style 无 error 面）。
    /// https://github.com/MicrosoftEdge/MSEdgeExplainers/blob/main/ShadowDOM/explainer.md
    pub is_module: bool,
    /// s413（html-semantics M2）：`specifier` 属性值（缺失/空 → None）——声明式
    /// module 的模块名，宿主据此注册 parse 期 module map（specifier→内联 CSS）。
    /// https://github.com/MicrosoftEdge/MSEdgeExplainers/blob/main/ShadowDOM/explainer.md
    pub specifier: Option<String>,
    /// s413（html-semantics M2）：开标签起始偏移（原文，`<` 处）——parse 期标记
    /// 幂等守卫（已标记开标签跳过重插）。
    pub open_tag_start: usize,
    /// s413（html-semantics M2）：开标签结束偏移（原文，`>` 之后 exclusive）——
    /// 宿主 parse 期标记（`data-zw-declmod`）插入点（`>` 之前），身份标记经序列化
    /// 快照跨 mutation 重 parse 存活。
    pub open_tag_end: usize,
}

/// 从开标签文本提取属性值（security-hardening M2-s3 / s92 string-compilation CSP
/// nonce 面——`nonce="v"` / `nonce='v'` / `nonce=v` / 裸 `nonce`；大小写不敏感匹配
/// 名；runner 内联投递保留原标签 nonce 复用）。
pub fn attr_from_open_tag(open_tag: &str, name: &str) -> Option<String> {
    let lower = open_tag.to_ascii_lowercase();
    let needle = name.to_ascii_lowercase();
    let mut search_from = 0;
    while let Some(pos) = lower[search_from..].find(&needle) {
        let abs = search_from + pos;
        let after_lower = &lower[abs + needle.len()..];
        // 属性名边界：后随空白 / =（排除前缀撞名，如 `data-nonce`）。
        let prev_ok = abs == 0
            || open_tag[..abs]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_whitespace());
        if !prev_ok {
            search_from = abs + needle.len();
            continue;
        }
        if let Some(rest) = after_lower.trim_start().strip_prefix('=') {
            let val_raw = rest.trim_start();
            let (quote, val) = match val_raw.chars().next()? {
                '"' => ('"', &val_raw[1..]),
                '\'' => ('\'', &val_raw[1..]),
                _ => ('\0', val_raw),
            };
            let end = if quote == '\0' {
                val.find(|c: char| c.is_ascii_whitespace() || c == '>')
                    .unwrap_or(val.len())
            } else {
                val.find(quote).unwrap_or(val.len())
            };
            // s100：值面从**原文**切片（lower 定位镜像仅 ASCII 小写化、等字节长，偏移
            // 通用；值内多字节 UTF-8 序列小写化不变，find 偏移两侧一致）——旧版从
            // lower 切值把大小写敏感值降为小写（`onLoad(t1)` → `onload(t1)` 失效；
            // base64 nonce 同面）。
            let val_start = lower.len() - val.len();
            return Some(open_tag[val_start..val_start + end].trim().to_string());
        }
        // 裸属性（无值）——nonce 无值视作缺失。
        return None;
    }
    None
}

/// 开标签属性**在场**判定（s94，nomodule face 投递保真）：bool 属性裸形/空值形/任意值形
/// 一律算在场（HTML bool 属性语义——值无关，在场即 true）。与 [`attr_from_open_tag` 的
/// 分工：nonce 语义「裸形视作缺失」由该函数承担，本函数不做值判定；前后缀撞名
///（`data-nomodule`/`nomodulefoo`）不算在场。
/// https://html.spec.whatwg.org/multipage/common-microsyntaxes.html#boolean-attributes
pub fn open_tag_has_attr(open_tag: &str, name: &str) -> bool {
    let lower = open_tag.to_ascii_lowercase();
    let needle = name.to_ascii_lowercase();
    let mut search_from = 0;
    while let Some(pos) = lower[search_from..].find(&needle) {
        let abs = search_from + pos;
        let end = abs + needle.len();
        let prev_ok = abs == 0
            || open_tag[..abs]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_whitespace());
        let next_ok = lower[end..]
            .chars()
            .next()
            .is_none_or(|c| c.is_ascii_whitespace() || c == '=' || c == '>');
        if prev_ok && next_ok {
            return true;
        }
        search_from = end;
    }
    false
}

/// 提取每个 `<style>` 元素的 CSP 检查点输入（security-hardening M2-s3）。
///
/// 原文扫描（`<style` … `</style`），向量按文档序对齐全量 `<style>` 元素序——
/// 宿主据此检查 nonce/hash 并对被阻止元素**原地清空内容**（span 置空白，元素保留
/// ——DOM 中元素必须存在：targeting corpus 断言 violation target 为该 style 元素）。
pub fn extract_style_elements_csp(html: &str) -> Vec<StyleElementCsp> {
    let mut infos = Vec::new();
    // ASCII 小写镜像（等字节长）——大小写不敏感扫描 `<style`（HTML 标签名大小写
    // 不敏感；原文切片仍取自 html）。
    let lower_all = html.to_ascii_lowercase();
    let b = lower_all.as_bytes();
    let len = b.len();
    // 引号感知跳 `>`（属性值内 `>` 不闭合标签——script_source_blocks skip_to_gt
    // 同形）。
    let skip_to_gt = |mut k: usize| -> usize {
        let mut quote = 0u8;
        while k < len {
            let c = b[k];
            if quote != 0 {
                if c == quote {
                    quote = 0;
                }
            } else if c == b'"' || c == b'\'' {
                quote = c;
            } else if c == b'>' {
                return k + 1;
            }
            k += 1;
        }
        len
    };
    // 刀nonceable：tokenizer 走位扫描——`<style` 开标签只在「注释/doctype/其他开
    // 标签（含其引号属性区）/script RAWTEXT 体外」可达。旧全局 find("<style") 把
    // 属性值内 `<style` 字面量（non-nonceable-elements 语料 `data="<style">`）误
    // 认成开标签：幻影元素 nonce 缺席被 style-src 拦截，等长空白替换把脚本体至文
    // 档尾抹成空白 → 交付空脚本 → 沙箱拒收页杀「script is empty」。
    let mut i = 0usize;
    while i < len {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &lower_all[i..];
        if rest.starts_with("<!--") {
            i = match lower_all[i + 4..].find("-->") {
                Some(p) => i + 4 + p + 3,
                None => len,
            };
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            i = match b[i + 2..].iter().position(|&c| c == b'>') {
                Some(p) => i + 2 + p + 1,
                None => len,
            };
            continue;
        }
        let nb1 = b.get(i + 1).copied();
        let is_letter = nb1.is_some_and(|c| c.is_ascii_alphabetic());
        // script 开标签 + RAWTEXT 体整段跳读（`<style` 在 script 体/属性区内不触发
        // ——tokenizer script data 态；`</script` 边界感知同 script_source_blocks，
        // `</scriptx` 字母后续仍是 RAWTEXT。字节面比较防 str 切半截 panic，k324 同
        // 防）。
        if is_letter && len - i >= 7 && b[i..i + 7].eq_ignore_ascii_case(b"<script") {
            let nb7 = b.get(i + 7).copied();
            let open_boundary = match nb7 {
                None => true,
                Some(c) => matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'/' | b'>'),
            };
            if open_boundary {
                let text_start = skip_to_gt(i);
                let mut e = text_start;
                let mut after_close = len;
                while let Some(rel) = lower_all[e..].find('<') {
                    let p = e + rel;
                    if len - p >= 8 && b[p..p + 8].eq_ignore_ascii_case(b"</script") {
                        let nb15 = b.get(p + 8).copied();
                        let close_boundary = match nb15 {
                            None => true,
                            Some(c) => matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'/' | b'>'),
                        };
                        if close_boundary {
                            after_close = skip_to_gt(p);
                            break;
                        }
                    }
                    e = p + 1;
                }
                i = after_close;
                continue;
            }
        }
        if is_letter
            && len - i >= 6
            && b[i..i + 6].eq_ignore_ascii_case(b"<style")
            && b.get(i + 6)
                .is_some_and(|&c| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'/' | b'>'))
        {
            let content_abs_start = skip_to_gt(i);
            let open_tag = &html[i..content_abs_start];
            let close_rel = lower_all[content_abs_start..].find("</style");
            let content_len = close_rel.unwrap_or(html.len() - content_abs_start);
            infos.push(StyleElementCsp {
                nonce: attr_from_open_tag(open_tag, "nonce").filter(|n| !n.is_empty()),
                content: html[content_abs_start..content_abs_start + content_len].to_string(),
                content_start: content_abs_start,
                content_end: content_abs_start + content_len,
                is_module: attr_from_open_tag(open_tag, "type")
                    .is_some_and(|t| t.trim().eq_ignore_ascii_case("module")),
                specifier: attr_from_open_tag(open_tag, "specifier").filter(|s| !s.is_empty()),
                open_tag_start: i,
                open_tag_end: content_abs_start,
            });
            // RAWTEXT 体（style data 态）内不再有元素开标签：跳到闭合 `>` 之后
            //（找不到 `</style`（文档截断）→ 扫描毕）。
            i = match close_rel {
                Some(rel) => {
                    let close_abs = content_abs_start + rel;
                    match lower_all[close_abs..].find('>') {
                        Some(cgt) => close_abs + cgt + 1,
                        None => len,
                    }
                }
                None => len,
            };
            continue;
        }
        if is_letter {
            // 普通开标签：整标签跳读（属性值字面量 `<style` 同被跳过）。
            i = skip_to_gt(i);
            continue;
        }
        // `</` 非字母（bogus comment）或裸 `<`（文本）：前者跳 `>`，后者单字节。
        if nb1 == Some(b'/') {
            i = match b[i + 2..].iter().position(|&c| c == b'>') {
                Some(p) => i + 2 + p + 1,
                None => len,
            };
            continue;
        }
        i += 1;
    }
    infos
}

/// 单个携带 `style` 属性元素的 CSP 检查点输入面（刀rpcsp-ss）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleAttrElementCsp {
    /// 元素标签名（ASCII 小写）——violation 元素站 target（tag+ordinal 派发形）。
    pub tag: String,
    /// 同标签文档序 0-based 序号（shim `getElementsByTagName[tag][ordinal]` 同基）。
    pub tag_ordinal: usize,
    /// style 属性值字节区间（原文，引号内原文——剥前不 trim；`[value_start, value_end)`）。
    pub value_start: usize,
    /// 区间独占端（值末字节后一位——裸值形为空白/`>` 前，引号形为闭引号位）。
    pub value_end: usize,
}

/// 提取每个携带非空 `style` 属性的元素（文档序，HTML/SVG/MathML 标签不限）——
/// 刀rpcsp-ss parse 期 style 属性 CSP 门（style-src-attr 面）的检查点输入。
/// 开标签扫描引号感知（属性值内 `>` 不终止标签）；空值属性不提取（宿主门幂等
/// ——mutation 重 parse 的已剥形不重复入队）。
pub fn extract_style_attribute_elements_csp(html: &str) -> Vec<StyleAttrElementCsp> {
    let lower_all = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let mut infos = Vec::new();
    let mut tag_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut cursor = 0usize;
    while let Some(rel) = lower_all[cursor..].find('<') {
        let lt = cursor + rel;
        // 标签候选：`<` + ASCII 字母。`!` 形按 HTML tokenizer 分状态跳过——注释
        //（`<!--` … `-->`，tokenizer comment state）与 doctype/CDATA（至 `>`）；
        // 注释体内 `<tag style=…>` 不得扫描（语料判据）。闭合标签（`</`）无属性
        // 语义，跳至 `>`。
        let Some(first) = lower_all[lt + 1..].chars().next() else {
            break;
        };
        if first == '!' {
            if lower_all[lt..].starts_with("<!--") {
                match lower_all[lt + 4..].find("-->") {
                    Some(end_rel) => {
                        cursor = lt + 4 + end_rel + 3;
                        continue;
                    }
                    None => break,
                }
            }
            match bytes[lt..].iter().position(|&b| b == b'>') {
                Some(gt) => {
                    cursor = lt + gt + 1;
                    continue;
                }
                None => break,
            }
        }
        if first == '/' {
            match bytes[lt..].iter().position(|&b| b == b'>') {
                Some(gt) => {
                    cursor = lt + gt + 1;
                    continue;
                }
                None => break,
            }
        }
        if !first.is_ascii_alphabetic() {
            cursor = lt + 1;
            continue;
        }
        // 开标签界：引号感知找 `>`（属性值引号段内 `>` 字面——tokenizer attribute
        // value (double/single)-quoted state）。
        let Some(gt_rel) = open_tag_gt_offset(&bytes[lt..]) else {
            break;
        };
        let abs_gt = lt + gt_rel;
        let open_tag = &html[lt..=abs_gt];
        let tag = tag_name_of_open_tag(open_tag);
        *tag_counts.entry(tag.clone()).or_insert(0) += 1;
        if let Some((vs, ve)) = attr_value_span_from_open_tag(open_tag, "style") {
            let value = html[lt + vs..lt + ve].trim();
            if !value.is_empty() {
                let tag_ordinal = tag_counts[&tag] - 1;
                infos.push(StyleAttrElementCsp {
                    tag,
                    tag_ordinal,
                    value_start: lt + vs,
                    value_end: lt + ve,
                });
            }
        }
        cursor = abs_gt + 1;
    }
    infos
}

/// 开标签内引号感知 `>` 定位（`bytes[0] == '<'`；返回 `>` 相对偏移）。
fn open_tag_gt_offset(bytes: &[u8]) -> Option<usize> {
    let mut i = 1usize;
    let mut quote = 0u8;
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
        } else if b == b'"' || b == b'\'' {
            quote = b;
        } else if b == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// 开标签标签名（ASCII 小写；`<tag ...>` 形——调用方保证首字符为 ASCII 字母）。
fn tag_name_of_open_tag(open_tag: &str) -> String {
    open_tag[1..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == ':' || *c == '-')
        .collect::<String>()
        .to_ascii_lowercase()
}

/// 开标签内属性值字节区间（相对 open_tag 起点；`[start, end)` 引号内原文/裸值段）。
/// 属性名边界与 [`attr_from_open_tag`] 同规（前导空白界定、大小写不敏感）；属性
/// 缺席或值不存在返 None。
fn attr_value_span_from_open_tag(open_tag: &str, name: &str) -> Option<(usize, usize)> {
    let lower = open_tag.to_ascii_lowercase();
    let needle = name.to_ascii_lowercase();
    let mut search_from = 0;
    while let Some(pos) = lower[search_from..].find(&needle) {
        let abs = search_from + pos;
        let after_lower = &lower[abs + needle.len()..];
        let prev_ok = abs == 0
            || open_tag[..abs]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_whitespace());
        if !prev_ok {
            search_from = abs + needle.len();
            continue;
        }
        let eq_rel = abs + needle.len() + after_lower.len() - after_lower.trim_start().len();
        let Some(rest) = lower[eq_rel..].strip_prefix('=') else {
            search_from = abs + needle.len();
            continue;
        };
        let val_rel = eq_rel + 1 + rest.len() - rest.trim_start().len();
        let (quote, _) = match open_tag[val_rel..].chars().next()? {
            '"' => ('"', &open_tag[val_rel + 1..]),
            '\'' => ('\'', &open_tag[val_rel + 1..]),
            _ => ('\0', &open_tag[val_rel..]),
        };
        let end_rel = if quote == '\0' {
            val_rel
                + open_tag[val_rel..]
                    .find(|c: char| c.is_ascii_whitespace() || c == '>')
                    .unwrap_or(open_tag.len() - val_rel)
        } else {
            // 引号内原文（排除两引号）——闭引号绝对位 val_rel+1+f，独占端即该值。
            val_rel
                + 1
                + open_tag[val_rel + 1..]
                    .find(quote)
                    .unwrap_or(open_tag.len() - val_rel - 1)
        };
        let start_rel = if quote == '\0' { val_rel } else { val_rel + 1 };
        return Some((start_rel, end_rel));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{
        MediaResourceElementKind, PageScript, extract_media_resources, extract_meta_csp_policies,
        extract_meta_csp_report_only_policies, extract_modulepreload_urls, extract_page_scripts_indexed,
        extract_script_before_csp_meta_flags, extract_script_csp_info, extract_script_first_code_lines,
        extract_script_referrer_policies, extract_script_source_positions, extract_style_attribute_elements_csp,
        extract_style_elements_csp, open_tag_has_attr, script_effective_base_urls,
    };

    const BASE_PAGE: &str = "https://wpt.test/a/b/page.html";

    #[test]
    fn script_type_strip_is_ascii_whitespace_only() {
        // s93（classic 脚本属性面）：type 首尾剥离仅 ASCII whitespace（TAB/LF/FF/CR/SPACE）——
        // 尾随 \x0B/\x85/\xA0/ /　 使 type 非 JavaScript MIME type essence match →
        // data block 不提取；ASCII 空白照剥（WPT script-type-whitespace 五例红因）。
        let script_type =
            |type_attr: &str| extract_page_scripts_indexed(&format!(r#"<script type="{type_attr}">x();</script>"#));
        assert!(matches!(
            script_type(" text/javascript ")[..],
            [(PageScript::Inline(_), _)]
        ));
        assert!(matches!(
            script_type("\t\n\x0C\r module")[..],
            [(PageScript::InlineModule(_), _)]
        ));
        assert!(script_type("text/javascript\u{000B}").is_empty());
        assert!(script_type("text/javascript\u{0085}").is_empty());
        assert!(script_type("text/javascript\u{00A0}").is_empty());
        assert!(script_type("text/javascript\u{1680}").is_empty());
        assert!(script_type("text/javascript\u{3000}").is_empty());
    }

    #[test]
    fn nomodule_suppresses_classic_but_not_module() {
        // s94（nomodule face）：nomodule 内容属性在场压制 classic 提取（内联/外链同门，
        // bool 属性值无意义）；module 形态不受 nomodule 影响（语料 module/nomodule-attribute：
        // module+nomodule 照跑，this.js 顶层 this=undefined 才入 log）。
        let scripts = |html: &str| extract_page_scripts_indexed(&format!(r#"<body>{html}</body>"#));
        assert!(scripts(r#"<script nomodule>x();</script>"#).is_empty());
        assert!(scripts(r#"<script nomodule="">x();</script>"#).is_empty());
        assert!(scripts(r#"<script src="a.js" nomodule></script>"#).is_empty());
        assert!(matches!(
            scripts(r#"<script type="module" nomodule>x();</script>"#)[..],
            [(PageScript::InlineModule(_), _)]
        ));
        assert!(matches!(
            scripts(r#"<script>x();</script>"#)[..],
            [(PageScript::Inline(_), _)]
        ));
    }

    #[test]
    fn script_type_js_mime_essence_set_s113() {
        // s113（type essence 16 集合）：legacy 集合成员提取（含 text/javascript1.x、
        // x- 变体、UPPER）；bare `javascript`/legacy 1.8+/\0 沾染/剥后空串/参数串
        // 一律 data block 不提取（语料 script-type-and-language-js 解析面 +
        // with-params：`text/javascript;charset=UTF-8` 不跑——essence 无参数语法）。
        // 字面空串照提取（type string = "text/javascript"）；type=" " 不提取。
        let scripts = |html: &str| extract_page_scripts_indexed(&format!(r#"<body>{html}</body>"#));
        for ty in [
            "text/javascript1.5",
            "TEXT/ECMASCRIPT",
            "application/x-javascript",
            " application/javascript ",
        ] {
            assert!(
                !scripts(&format!(r#"<script type="{ty}">x();</script>"#)).is_empty(),
                "essence 集合成员须提取: {ty}"
            );
        }
        for ty in [
            "javascript",
            "text/javascript1.8",
            "text/javascript\u{0000}",
            " ",
            "text/javascript;charset=UTF-8",
        ] {
            assert!(
                scripts(&format!(r#"<script type="{ty}">x();</script>"#)).is_empty(),
                "非 essence 值须为 data block 不提取: {ty}"
            );
        }
        assert!(matches!(
            scripts(r#"<script type="">x();</script>"#)[..],
            [(PageScript::Inline(_), _)]
        ));
    }

    #[test]
    fn for_event_gate_blocks_unless_window_onload() {
        // s94（for-event face）：双属性在场 → 剥 ASCII whitespace 后 for≈"window" 且
        // event≈"onload"|"onload()"（ASCII case-insens）才提取；任一属性缺失照常提取
        //（语料单属性臂 true）；NBSP 等非 ASCII 空白不剥（语料   沾染臂 false）。
        let blocked = |html: &str| extract_page_scripts_indexed(&format!(r#"<body>{html}</body>"#)).is_empty();
        let ran = |html: &str| {
            matches!(
                extract_page_scripts_indexed(&format!(r#"<body>{html}</body>"#))[..],
                [(PageScript::Inline(_), _)]
            )
        };
        // 阻塞臂（语料 expected false 形态）
        assert!(blocked(r#"<script for="wİndow" event="onload">x();</script>"#));
        assert!(blocked(r#"<script for="window" event="onload x">x();</script>"#));
        assert!(blocked(r#"<script for="window" event="onload(x)">x();</script>"#));
        assert!(blocked(r#"<script for="window" event="onclick">x();</script>"#));
        assert!(blocked(r#"<script for="" event="">x();</script>"#));
        assert!(blocked(r#"<script for="&#xA0;window" event="onload">x();</script>"#));
        assert!(blocked(r#"<script for="object" event="handler">x();</script>"#));
        // 放行臂（语料 expected true 形态）
        assert!(ran(r#"<script for=" window " event=" onload ">x();</script>"#));
        assert!(ran(r#"<script for=" WINDOW " event=" ONLOAD() ">x();</script>"#));
        assert!(ran(r#"<script event="handler">x();</script>"#));
        assert!(ran(r#"<script for="object">x();</script>"#));
    }

    #[test]
    fn open_tag_attr_presence_covers_bare_and_valued_forms() {
        // s94（nomodule face，投递保真）：bool 属性裸形/空值形/任意值形一律在场；
        // 前后缀撞名（data-nomodule / nomodulefoo）不算。
        assert!(open_tag_has_attr("<script nomodule src=\"a.js\">", "nomodule"));
        assert!(open_tag_has_attr("<script NOMODULE=\"\" src=\"a.js\">", "nomodule"));
        assert!(open_tag_has_attr("<script nomodule=\"x\">", "nomodule"));
        assert!(!open_tag_has_attr("<script src=\"a.js\">", "nomodule"));
        assert!(!open_tag_has_attr("<script data-nomodule=\"y\">", "nomodule"));
        assert!(!open_tag_has_attr("<script nomodulefoo=\"y\">", "nomodule"));
    }

    #[test]
    fn script_bases_capture_parse_time_base_and_skip_hrefless() {
        // s90：脚本前 `<base>` 捕获（脚本**执行中**动态换 base 不入解析树序之外——
        // 表纯函数于原文）；无 href 的 base 跳过；无 base 回落页面 URL。
        let html = r#"<html><head><base id="x"><base href="scripts/foo/"></head>
<body><script>a</script><script>b</script></body></html>"#;
        let bases = script_effective_base_urls(html, BASE_PAGE);
        assert_eq!(
            bases,
            ["https://wpt.test/a/b/scripts/foo/", "https://wpt.test/a/b/scripts/foo/"]
        );
        assert_eq!(
            script_effective_base_urls("<p>no scripts</p>", BASE_PAGE),
            Vec::<String>::new()
        );
        assert_eq!(script_effective_base_urls("<script>a</script>", BASE_PAGE), [BASE_PAGE]);
    }

    #[test]
    fn script_bases_count_template_and_later_base_only_for_later_scripts() {
        // base 仅影响其树序**之后**的脚本（前序遍历顺序语义）；template 内 script
        // 计数不跳过（与 extract_page_scripts_indexed 的 this_idx 同空间）。
        let html = r#"<script>a</script><base href="../"><script>b</script>"#;
        let bases = script_effective_base_urls(html, BASE_PAGE);
        assert_eq!(bases, [BASE_PAGE, "https://wpt.test/a/"]);
    }

    #[test]
    fn media_resource_extraction_respects_owner_and_direct_src() {
        let resources = extract_media_resources(
            r#"<audio src="audio.mp3"><source src="ignored-audio.ogg"></audio>
               <video><source src="fallback.webm"></video>
               <picture><source src="image.webp"><img src="image.png"></picture>
               <track src="captions.vtt">"#,
        );
        assert_eq!(
            resources
                .iter()
                .map(|resource| (resource.kind, resource.src.as_str()))
                .collect::<Vec<_>>(),
            vec![
                (MediaResourceElementKind::Audio, "audio.mp3"),
                (MediaResourceElementKind::Source, "fallback.webm"),
                (MediaResourceElementKind::Track, "captions.vtt"),
            ]
        );
    }

    /// R328（js-dom M4）：`<template>` 内容 inert——内联/外链脚本不进页面脚本序列，
    /// template 外脚本正常提取；序号（含 template 内 script）仍按全文档 script 序递增。
    /// Driving WPT：dom/nodes/remove-next-sibling-during-replace-with（template 脚本
    /// 抢跑使测试体 `container.querySelector('script')` miss）。
    /// https://html.spec.whatwg.org/multipage/scripting.html#the-template-element
    #[test]
    fn extract_page_scripts_skips_template_contents_r328() {
        let html = "<html><body><div id=\"container\"><div id=\"target\"></div><b></b></div>\
            <template><span>New </span><script>window.__inTemplate=1;</script><span>content</span></template>\
            <script>window.__topLevel=1;</script></body></html>";
        let scripts = extract_page_scripts_indexed(html);
        // 仅 template 外的顶层脚本进入执行序列。
        assert_eq!(scripts.len(), 1, "template inline script must not execute");
        assert!(matches!(&scripts[0].0, PageScript::Inline(c) if c.contains("__topLevel")));
        // WC-M2 收敛：contents 真实化后 template 内 script 不在文档树——
        // `get_elements_by_tag_name`（与 shim gEBTN 一致）不含它，序号从 0 起。
        // （旧断言基于 parser 内联占位——template 内 script 误占 index 0。spec：
        // contents 非文档树后代，真实浏览器 gEBTN 亦不含，两者一致。）
        assert_eq!(scripts[0].1, 0, "template scripts are not in the document tree");
    }

    /// R5005（html-syntax-compat M4 残差重归因）：SVG `<script href=…>` 外部脚本提取
    ///——SVG2 script 以 href（非 src）引用外链，仅 SVG 命名空间元素降级查 href；
    /// HTML `<script href>`（无效形态）不放宽。Driving WPT：unclosed-svg-script
    /// 「SVG scripts with self-closing start tag should run」。
    #[test]
    fn extract_page_scripts_svg_href_external_r5005() {
        // SVG script href → External；HTML script href → 不视为外链（无效形态不放宽）。
        let html = "<svg><script href=\"support/svg-script-self-closing.js\"/></svg>\
            <script href=\"x.js\">console.log(1)</script>";
        let scripts = extract_page_scripts_indexed(html);
        assert_eq!(scripts.len(), 2, "SVG href 外链 + HTML 内联各一条");
        assert!(
            matches!(&scripts[0].0, PageScript::External(s) if s == "support/svg-script-self-closing.js"),
            "SVG script href 应按外部脚本提取，实得 {:?}",
            scripts[0].0
        );
        assert!(
            matches!(&scripts[1].0, PageScript::Inline(c) if c.contains("console.log")),
            "HTML script href 不应视为外链（内联仍执行），实得 {:?}",
            scripts[1].0
        );
    }

    /// s106 回归钉：SVG script 嵌套（foreign content 按 markup 解析，嵌套 script 为
    /// 真实子元素）——①外层源 = child text content（不含嵌套脚本文本，旧递归
    /// textContent 吞入致 SyntaxError）；②执行序 = end-tag 序（子脚本先闭合先执行，
    /// 旧 pre-order 父先子后）；③序号仍为全体 script pre-order 序。
    /// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
    #[test]
    fn svg_nested_script_child_source_and_end_tag_order_s106() {
        let html = "<svg><script>\nlog(\"outer-start\");\nvar a = {\n  <script>\n    log(\"inner\")\n  </script>\na:1}\nlog(\"outer-end\");\n</script></svg>";
        let scripts = extract_page_scripts_indexed(html);
        assert_eq!(scripts.len(), 2, "嵌套内外两条脚本均提取");
        assert!(
            matches!(&scripts[0].0, PageScript::Inline(c) if c.contains("inner") && !c.contains("outer")),
            "end-tag 序：嵌套子脚本先执行，实得 {:?}",
            scripts[0].0
        );
        assert!(
            matches!(&scripts[1].0, PageScript::Inline(c) if c.contains("outer-start") && c.contains("a:1}") && !c.contains("inner")),
            "外层源 = child text content（不吞嵌套脚本文本），实得 {:?}",
            scripts[1].0
        );
        assert!(
            scripts[0].1 > scripts[1].1,
            "序号保持全体 script 元素 pre-order 序（父小子大）：{:?}",
            (scripts[0].1, scripts[1].1)
        );
    }

    /// s106 回归钉：外链 SVG script 嵌套内联（140 形态）——end-tag 序子先父后，
    /// 外链经 href 提取。
    #[test]
    fn svg_external_script_nested_inline_end_tag_order_s106() {
        let html = "<svg><script xlink:href=\"scripts/include-1.js\">\n  <script>\n    log(\"inline script #1\")\n  </script>\n</script></svg>";
        let scripts = extract_page_scripts_indexed(html);
        assert_eq!(scripts.len(), 2);
        assert!(
            matches!(&scripts[0].0, PageScript::Inline(c) if c.contains("inline script #1")),
            "嵌套内联先执行，实得 {:?}",
            scripts[0].0
        );
        assert!(
            matches!(&scripts[1].0, PageScript::External(s) if s == "scripts/include-1.js"),
            "外链父脚本后执行，实得 {:?}",
            scripts[1].0
        );
    }

    /// s106 回归钉：SVG script href/xlink:href 空串——外链形态成立不落内联臂（137
    /// 判据 assert_unreached 须不可达）；HTML script src="" 维持旧内联回落。
    #[test]
    fn svg_script_empty_href_skips_inline_body_s106() {
        let svg_html = "<svg><script xlink:href=\"\">log(\"should-not-run\")</script></svg>";
        assert!(
            extract_page_scripts_indexed(svg_html).is_empty(),
            "SVG script 空href 不提取（不执行内联体）"
        );
        let html_html = "<script src=\"\">log(\"html-fallback\")</script>";
        assert_eq!(
            extract_page_scripts_indexed(html_html).len(),
            1,
            "HTML script src=\"\" 维持旧内联回落（不扩大）"
        );
    }

    /// s106 回归钉：无嵌套（HTML script raw text）时提取序与序号零变化。
    #[test]
    fn classic_scripts_order_unchanged_without_nesting_s106() {
        let html = "<script>a()</script><script src=\"x.js\"></script><script>c()</script>";
        let scripts = extract_page_scripts_indexed(html);
        assert_eq!(scripts.len(), 3);
        assert!(matches!(&scripts[0].0, PageScript::Inline(c) if c == "a()"));
        assert!(matches!(&scripts[1].0, PageScript::External(s) if s == "x.js"));
        assert!(matches!(&scripts[2].0, PageScript::Inline(c) if c == "c()"));
        assert_eq!(
            (scripts[0].1, scripts[1].1, scripts[2].1),
            (0, 1, 2),
            "无嵌套时序号与执行序均不变"
        );
    }

    /// s107 回归钉（SRI）：外链模块 integrity 属性随 PageScript 携带（原文、trim、
    /// 空属性归 None）；classic 外链脚本不带。
    #[test]
    fn external_module_integrity_attr_extraction_s107() {
        let html = "<script type=\"module\" src=\"m.js\" integrity=\"sha384-kc1K2K\"></script>\
                    <script type=\"module\" src=\"n.js\" integrity=\"  \"></script>\
                    <script type=\"module\" src=\"o.js\"></script>\
                    <script src=\"p.js\" integrity=\"sha256-AA\"></script>";
        let scripts = extract_page_scripts_indexed(html);
        assert_eq!(scripts.len(), 4);
        assert!(
            matches!(&scripts[0].0, PageScript::ExternalModule { src, integrity: Some(v) }
                if src == "m.js" && v == "sha384-kc1K2K"),
            "integrity 原文随外链模块携带"
        );
        assert!(
            matches!(&scripts[1].0, PageScript::ExternalModule { integrity: None, .. }),
            "空白 integrity 归 None"
        );
        assert!(
            matches!(&scripts[2].0, PageScript::ExternalModule { integrity: None, .. }),
            "无 integrity 归 None"
        );
        assert!(
            matches!(&scripts[3].0, PageScript::External(_)),
            "classic 外链脚本不带 integrity（FIXME 挂账）"
        );
    }

    /// script 内容起始行列提取（security-hardening M2-s2）：1-based 行列 + 全量
    /// script 序号口径。blockeduri-inline 期望形态：`<script>` 开标签同行内容起点
    /// = line 15 / column 9。
    #[test]
    fn extract_script_source_positions_one_based_sh1_m2s2() {
        let html = "<!doctype html>\n<meta http-equiv=\"x\">\n<script nonce=\"a\" src=\"t.js\"></script>\n<script>alert(1)</script>\n";
        // script#0：`<script nonce="a" src="t.js">` 共 38 字符，内容起点在其后同行。
        let positions = extract_script_source_positions(html);
        assert_eq!(positions.len(), 2);
        assert_eq!(positions[0], (3, 30), "内容起点 = 开标签 > 后首字符（1-based）");
        assert_eq!(
            positions[1],
            (4, 9),
            "<script> 8 字符 → 内容起点列 9（blockeduri-inline 形态）"
        );
    }

    /// 刀nonceline：脚本体**字符串字面量** `<script` 不占位置表位
    /// （nonce-enforce-blocked 判据形——旧全局 find 幻影插表吞真开标签序位，
    /// 行号断言错位判例）。
    #[test]
    fn extract_script_source_positions_skips_body_string_literal_open_tags() {
        let html = "<p>1</p>\n<script>\nvar s = \"'<script' literal\";\n</script>\n<script>alert(2)</script>\n";
        assert_eq!(extract_script_source_positions(html), vec![(2, 9), (5, 9)]);
    }

    /// 引号属性区内 `>` 不闭合开标签——内容起点 = 真 `>` 后（引号感知跳读，
    /// 与 flags walk 同构）。
    #[test]
    fn extract_script_source_positions_quote_aware_gt() {
        let html = "<script data-x=\"a>b\">1;</script>";
        assert_eq!(extract_script_source_positions(html), vec![(1, 22)]);
    }

    /// 注释体与 style RAWTEXT 体内 `<script` 不占位。
    #[test]
    fn extract_script_source_positions_skips_comment_and_style_bodies() {
        let html = "<!-- <script>hidden</script> -->\n<style>a <script>nope</script></style>\n<script>ok;</script>";
        assert_eq!(extract_script_source_positions(html), vec![(3, 9)]);
    }

    /// 首码行同一走位序：字面量形态不占位（与 positions 联动钉）。
    #[test]
    fn extract_script_first_code_lines_skips_body_string_literal_open_tags() {
        let html = "<script>\n\nvar x = '<script';\n</script>\n<script>\n\treal();\n</script>\n";
        assert_eq!(extract_script_first_code_lines(html), vec![3, 6]);
    }

    /// 重复属性名臂（CSP3 §6.7.3.1 第 3 步）：DOM 丢弃重名属性后 marker 扫描
    /// 不可见——重名判定回原文开标签区（scriptTest8/9 判据形；#2 标记 `<style`
    /// 恰在被 DOM 丢弃的重名属性值上，仅原文臂可见）。值标记臂（#3，DOM 存活
    /// 形）不受影响。
    #[test]
    fn extract_script_csp_info_nonce_poisoned_duplicate_attribute_names() {
        let html = concat!(
            "<script nonce='abc'>1;</script>",                               // 0 干净
            "<script attribute attribute nonce='abc'>1;</script>",           // 1 重名
            "<script attribute attribute=<style nonce='abc'>1;</script>",    // 2 重名＋标记属性被 DOM 丢弃
            "<script data-x='<script' nonce='abc'>1;</script>",              // 3 值标记（DOM 存活）
            "<script src='/x.js' nonce='abc'></script>",                     // 4 外链干净
            "<script src='/x.js' attribute attribute nonce='abc'></script>", // 5 外链重名
        );
        let flags: Vec<bool> = extract_script_csp_info(html)
            .into_iter()
            .map(|i| i.nonce_poisoned)
            .collect();
        assert_eq!(flags, vec![false, true, true, true, false, true]);
    }

    /// style 元素 CSP 输入提取（security-hardening M2-s3）：nonce 提取 + 内容 span
    /// 偏移 + 大小写不敏感闭合标签。
    #[test]
    fn extract_style_elements_csp_spans_sh1_m2s3() {
        let html = "<html><head>\
            <style nonce=\"ok\">body{color:red}</style>\
            <STYLE>p { color: blue }</STYLE>\
            </head><body></body></html>";
        let infos = extract_style_elements_csp(html);
        assert_eq!(infos.len(), 2);
        assert_eq!(infos[0].nonce.as_deref(), Some("ok"));
        assert_eq!(infos[0].content, "body{color:red}");
        assert_eq!(&html[infos[0].content_start..infos[0].content_end], "body{color:red}");
        assert_eq!(infos[1].nonce, None);
        assert_eq!(infos[1].content, "p { color: blue }");
        assert_eq!(&html[infos[1].content_start..infos[1].content_end], "p { color: blue }");
    }

    /// s412（html-semantics M2）：声明式 CSS module 判定——开标签 `type` 属性
    /// trim 后 ASCII 大小写不敏感恰为 `module`；缺省/普通 `text/css`/其他值均为
    /// false。序号对齐全量 `<style>` 元素文档序（CSP 检查点消费口径不变）。
    /// s413：`specifier` 属性值与开标签结束偏移同批钉（map 注册 + parse 期标记
    /// 插入点消费面）。
    #[test]
    fn extract_style_elements_csp_module_flag_s412() {
        let html = "<html><head>\
            <style type=\"module\" specifier=\"foo\">#a{color:blue}</style>\
            <style type=\"TEXT/CSS\">#b{color:red}</style>\
            <style TYPE=' Module '>#c{color:green}</style>\
            <style>#d{color:black}</style>\
            <style type=module specifier=bar data-x>#e{color:gray}</style>\
            </head><body></body></html>";
        let infos = extract_style_elements_csp(html);
        assert_eq!(infos.len(), 5);
        assert!(infos[0].is_module, "type=module 判定为声明式 CSS module");
        assert_eq!(infos[0].specifier.as_deref(), Some("foo"), "specifier 属性值提取");
        assert!(!infos[1].is_module, "type=text/css 为普通 style");
        assert_eq!(infos[1].specifier, None, "普通 style 无 specifier");
        assert!(infos[2].is_module, "type 值含缘空白 + 大小写混合仍判定 module");
        assert_eq!(infos[2].specifier, None, "module 缺 specifier → None");
        assert!(!infos[3].is_module, "缺省 type 非 module");
        assert!(infos[4].is_module, "无引号属性值 + 前缀异名属性不扰 specifier 提取");
        assert_eq!(infos[4].specifier.as_deref(), Some("bar"));
        // s413：open_tag_end 指向 `>` 之后（内容起点）——标记插入点 = `>` 之前。
        for (i, info) in infos.iter().enumerate() {
            assert_eq!(
                info.open_tag_end, info.content_start,
                "元素 {i} open_tag_end 与 content_start 对齐（`>` 后 exclusive）"
            );
            assert_eq!(
                &html[info.open_tag_end - 1..info.open_tag_end],
                ">",
                "元素 {i} open_tag_end 前一字节为开标签 `>`"
            );
        }
    }

    /// 刀nonceable：属性值内 `<style` 字面量非标签起点——标签名边界（后随空白/
    /// `/`/`>`）与引号感知跳 `>` 双门。误认会把脚本体至文档尾当 style 内容，
    /// CSP 阻止面等长空白替换把脚本体抹成空白 → 交付空脚本 → 沙箱拒收页杀
    ///（non-nonceable-elements 语料 `data="<style">` 判据形的扫描侧根因）。
    #[test]
    fn extract_style_elements_csp_attr_literal_not_tag_nonceable() {
        // 属性值内 `<style"`（后随引号）与 `<style >`（引号内 `>`）均非开标签。
        let html = "<html><head>\
            <script nonce=\"n\" data=\"<style\">var a = 1;</script>\
            <script nonce=\"n\" data=\"<stYlE >\">var b = 2;</script>\
            <style nonce=\"n\">body{color:red}</style>\
            </head><body></body></html>";
        let infos = extract_style_elements_csp(html);
        assert_eq!(infos.len(), 1, "属性值字面量不入提取；真 style 元素唯一");
        assert_eq!(infos[0].content, "body{color:red}");
        assert_eq!(
            &html[infos[0].content_start..infos[0].content_end],
            "body{color:red}",
            "真 style 元素内容 span 不受属性字面量扰"
        );
        // 大写变体 `<stYlE`（小写镜像扫描命中）同门拒绝。
        let html2 = "<script nonce=\"n\" data=\"<stYlE\">var c = 3;</script><style>x{}</style>";
        let infos2 = extract_style_elements_csp(html2);
        assert_eq!(infos2.len(), 1, "大小写混合属性字面量同门拒绝");
        assert_eq!(infos2[0].content, "x{}");
        // `<styleX`（字母后随）非标签名边界——不提取（`<stylex` 是别的元素）。
        let html3 = "<div title=\"<stylex\">y</div><style>z{}</style>";
        assert_eq!(extract_style_elements_csp(html3).len(), 1);
    }

    /// 刀nonceable：meta 作用域旗标扫描同面——script 开标签属性值内 `<style`
    /// 字面量不得吞掉后续真 script 元素的旗标条目（flags 序号 = script_csp_info
    /// 全量文档序，错位即 meta 前脚本误获豁免/后脚本误受治理）。
    #[test]
    fn extract_script_before_csp_meta_flags_attr_literal_not_tag_nonceable() {
        let html = "<html><head>\
            <script nonce=\"n\" data=\"<style\">var a = 1;</script>\
            <script nonce=\"n\" data=\"<stYlE >\">var b = 2;</script>\
            <meta http-equiv=\"content-security-policy\" content=\"script-src 'nonce-n'\">\
            </head><body>\
            <script>window.zwBodyRan = true;</script>\
            </body></html>";
        assert_eq!(
            extract_script_before_csp_meta_flags(html),
            vec![true, true, false],
            "属性值字面量不产生幻影条目；meta 前两脚本旗标 true（豁免）、meta 后 false（受治理）"
        );
    }

    /// 刀nonceable：CSP3 §6.7.3.1 is-element-nonceable 判定——script 元素任一
    /// 属性名/值含 ASCII 大小写不敏感 `<script`/`<style`/`<link` → true。非
    /// script 元素不适用（本表只含 script）；干净属性 false。
    /// https://w3c.github.io/webappsec-csp/#is-element-nonceable
    #[test]
    fn extract_script_csp_info_nonce_poisoned_markers() {
        let html = "<html><body>\
            <script nonce=\"n\" data=\"<script\">a();</script>\
            <script nonce=\"n\" data=\"<sCRIpt\">b();</script>\
            <script nonce=\"n\" data=\"<style\">c();</script>\
            <script nonce=\"n\" data=\"aaa<sCripTbb\">d();</script>\
            <script nonce=\"n\" data=\"cc<lInKddd\">e();</script>\
            <script nonce=\"n\">f();</script>\
            <script nonce=\"n\" data=\"aaa<scri\">g();</script>\
            </body></html>";
        let infos = extract_script_csp_info(html);
        let poisoned: Vec<bool> = infos.iter().map(|i| i.nonce_poisoned).collect();
        assert_eq!(
            poisoned,
            vec![true, true, true, true, true, false, false],
            "标记序列全变体（含大小写混合与前后缀包裹）判 Not Nonceable；干净/近似串 Nonceable"
        );
        // 属性名形态（tokenizer 属性名可含 `<`）：`<script nonce=n <style=y>`。
        let name_form = "<script nonce=\"n\" <style=\"\">h();</script>";
        assert!(
            extract_script_csp_info(name_form)[0].nonce_poisoned,
            "属性名含标记序列同判 Not Nonceable"
        );
    }

    /// meta CSP 政策提取（security-hardening M2-s1）：head 内生效、body 内忽略、
    /// http-equiv 大小写不敏感、多 meta 多政策、空 content 忽略。
    #[test]
    fn extract_meta_csp_policies_head_scoped_sh1_m2s1() {
        let html = "<html><head>\
            <meta http-equiv=\"Content-Security-Policy\" content=\"script-src 'self'\">\
            <meta HTTP-EQUIV=\"content-security-policy\" content=\"img-src 'none'\">\
            <meta http-equiv=\"x-other\" content=\"ignored\">\
            <meta http-equiv=\"content-security-policy\" content=\"\">\
            </head><body>\
            <meta http-equiv=\"content-security-policy\" content=\"default-src 'none'\">\
            </body></html>";
        assert_eq!(
            extract_meta_csp_policies(html),
            vec!["script-src 'self'", "img-src 'none'"],
            "head 内两个政策按文档序提取；body 内 / 非 CSP / 空 content 忽略"
        );
    }

    /// RO meta CSP 政策提取（刀rpscr）：enforce 键不串道、head 作用域与大小写不敏感
    /// 同 enforce 提取器。
    #[test]
    fn extract_meta_csp_report_only_policies_channel_isolated_rpscr() {
        let html = "<html><head>\
            <meta http-equiv=\"Content-Security-Policy\" content=\"script-src 'self'\">\
            <meta http-equiv=\"Content-Security-Policy-Report-Only\" content=\"script-src 'nonce-abc'\">\
            <meta HTTP-EQUIV=\"content-security-policy-report-only\" content=\"img-src https:\">\
            </head><body>\
            <meta http-equiv=\"content-security-policy-report-only\" content=\"default-src 'none'\">\
            </body></html>";
        assert_eq!(
            extract_meta_csp_report_only_policies(html),
            vec!["script-src 'nonce-abc'", "img-src https:"],
            "head 内两 RO 政策按文档序；enforce 键与 body 内 RO 忽略"
        );
        assert_eq!(
            extract_meta_csp_policies(html),
            vec!["script-src 'self'"],
            "enforce 面不收 RO meta——双通道不混并"
        );
    }

    /// modulepreload link 提取（刀mpre）：只收 rel~=modulepreload 的 href（大小写
    /// 不敏感、多 token rel 命中）；generic `preload as=script` 与非 link 元素不收。
    #[test]
    fn extract_modulepreload_urls_rel_token_gate_mpre() {
        let html = "<html><head>\
            <link rel=\"modulepreload\" href=\"module.js?modulepreloaded-module\">\
            <link rel=\"preload\" as=\"script\" href=\"classic.js?preload-as-script\">\
            <link REL=\"ModulePreload\" href=\"/abs/other.js?modulepreloaded-other\">\
            <link rel=\"preload modulepreload\" href=\"multi-token.js\">\
            <link rel=\"modulepreload\">\
            <link rel=\"modulepreload\" href=\"   \">\
            </head><body></body></html>";
        assert_eq!(
            extract_modulepreload_urls(html),
            vec![
                "module.js?modulepreloaded-module",
                "/abs/other.js?modulepreloaded-other",
                "multi-token.js",
            ],
            "只收 modulepreload token 的 href（含大小写/多 token 形）；generic preload、空/缺 href 忽略"
        );
    }

    /// script CSP 输入提取序号对齐（security-hardening M2-s1）：全量 script 元素口径
    /// 与 extract_page_scripts_indexed 的 this_idx 一致（含非 JS type）；harness 标记
    /// 按属性判定；s261 inlined_src 按 data-inline 原始 src 提取。
    #[test]
    fn extract_script_csp_info_aligns_with_script_ordinal_sh1_m2s1() {
        let html = "<html><head>\
            <script nonce=\"abc\" src=\"/resources/testharness.js\"></script>\
            <script type=\"application/json\">{\"x\":1}</script>\
            </head><body>\
            <script data-zw-harness>alert(1)</script>\
            <script src=\"x.js\"></script>\
            <script data-zw-inlined data-inline=\"support/helper.js\">var x=1;</script>\
            </body></html>";
        let infos = extract_script_csp_info(html);
        assert_eq!(
            infos,
            vec![
                super::ScriptElementCsp {
                    nonce: Some("abc".to_string()),
                    zw_harness: false,
                    inlined_src: None,
                    raw_text: Some(String::new()),
                    integrity: None,
                    nonce_poisoned: false
                },
                super::ScriptElementCsp {
                    nonce: None,
                    zw_harness: false,
                    inlined_src: None,
                    raw_text: Some("{\"x\":1}".to_string()),
                    integrity: None,
                    nonce_poisoned: false
                },
                super::ScriptElementCsp {
                    nonce: None,
                    zw_harness: true,
                    inlined_src: None,
                    raw_text: Some("alert(1)".to_string()),
                    integrity: None,
                    nonce_poisoned: false
                },
                super::ScriptElementCsp {
                    nonce: None,
                    zw_harness: false,
                    inlined_src: None,
                    raw_text: Some(String::new()),
                    integrity: None,
                    nonce_poisoned: false
                },
                super::ScriptElementCsp {
                    nonce: None,
                    zw_harness: false,
                    inlined_src: Some("support/helper.js".to_string()),
                    raw_text: Some("var x=1;".to_string()),
                    integrity: None,
                    nonce_poisoned: false
                },
            ],
            "nonce + harness 标记 + 内联投递原始 src + child text content 原文按全量 script 文档序对齐（含非 JS type 占位）"
        );
        // s349：raw_text 为 child text content 原文（不 trim）——带缘空白内联的
        // hash 源保真（script-text-modifications-csp 语料 pin = 含首换行原文）。
        let raw_html = "<html><body><script>\nvar a = 1;\n</script></body></html>";
        assert_eq!(
            extract_script_csp_info(raw_html)[0].raw_text.as_deref(),
            Some("\nvar a = 1;\n"),
            "raw_text 保留首尾换行原文（hash 源不 trim）"
        );
        let scripts = extract_page_scripts_indexed(html);
        // 页面脚本序列 4 条（JSON type 过滤，占位 1 号），this_idx 与 info 向量对位。
        assert_eq!(scripts.len(), 4);
        assert_eq!(scripts[0].1, 0);
        assert_eq!(infos[scripts[0].1].nonce.as_deref(), Some("abc"));
        assert_eq!(scripts[1].1, 2);
        assert!(infos[scripts[1].1].zw_harness);
        assert_eq!(scripts[2].1, 3);
        assert!(!infos[scripts[2].1].zw_harness);
        assert_eq!(scripts[3].1, 4);
        assert!(infos[scripts[3].1].inlined_src.is_some());
    }

    /// meta 插入点作用域旗标（刀cspmeta）：首个生效 CSP meta 前的 script → true
    ///（不受该政策约束——meta 前注册 SPV listener 的 inline 必须放行），之后的
    /// script → false；无 CSP meta → 空 vec（宿主侧缺位恒不豁免）。
    /// https://www.w3.org/TR/CSP3/#delivery-html-meta-element
    #[test]
    fn extract_script_before_csp_meta_flags_cspmeta() {
        // default-src/default-src-inline-blocked 形态：listener 在 meta 前、body
        // 脚本在 meta 后。
        let html = "<html><head>\
            <script>var t = 1;</script>\
            <meta http-equiv=\"content-security-policy\" content=\"default-src 'self';\">\
            </head><body>\
            <script>window.zwBodyRan = true;</script>\
            </body></html>";
        assert_eq!(
            extract_script_before_csp_meta_flags(html),
            vec![true, false],
            "meta 前 listener 旗标 true（豁免）；meta 后 body 脚本 false（受治理）"
        );
        // 无 CSP meta → 空 vec（无豁免面——header 政策面缺席无越界豁免）。
        assert_eq!(
            extract_script_before_csp_meta_flags("<html><script>a()</script></html>"),
            Vec::<bool>::new()
        );
        // 政策 meta 在场但为非 CSP http-equiv → 同无 meta。
        let non_csp = "<html><head><meta http-equiv=\"refresh\" content=\"1\">\
            </head><body><script>b()</script></body></html>";
        assert_eq!(extract_script_before_csp_meta_flags(non_csp), Vec::<bool>::new());
        // raw text 内容感知（probe-meta2 判据形）：meta 前 inline 脚本体含
        // `<script>` 字面量（harness 块内联 testharness.js 源的 JS 注释同形）——
        // 字面量不计元素，旗标表保持 2 项（body 旗标读本体位，不读字面量位）。
        let literal = "<html><head>\
            <script>/* doc: first <script> tag in page */ var s = \"<script>\";</script>\
            <meta http-equiv=\"content-security-policy\" content=\"default-src 'self';\">\
            </head><body>\
            <script>window.zwBodyRan = true;</script>\
            </body></html>";
        assert_eq!(
            extract_script_before_csp_meta_flags(literal),
            vec![true, false],
            "脚本体 `<script>` 字面量不计元素——body 旗标不被字面量前移误豁免"
        );
        // 注释体与 style raw text 内的字面量同不计；`</scriptx` 非闭合标签不终止
        // raw text（tokenizer end-tag 名全等）。
        let rawtext = "<html><head>\
            <!-- probe note <script> literal -->\
            <style>p::before { content: \"<script>\"; }</style>\
            <script>var t = \"</scriptx> stays open\"; a();</script>\
            <meta http-equiv=\"content-security-policy\" content=\"default-src 'self';\">\
            </head><body>\
            <script>u();</script>\
            </body></html>";
        assert_eq!(
            extract_script_before_csp_meta_flags(rawtext),
            vec![true, false],
            "注释/style raw text 字面量不计元素；</scriptx 不终止 raw text"
        );
        // meta 前 style 块（真元素）不进 script 旗标表，meta 前/后 script 各归位。
        let with_style = "<html><head>\
            <style>c()</style>\
            <script>d();</script>\
            <meta http-equiv=\"content-security-policy\" content=\"default-src 'self';\">\
            <style>e()</style>\
            </head><body>\
            <script>f();</script>\
            </body></html>";
        assert_eq!(
            extract_script_before_csp_meta_flags(with_style),
            vec![true, false],
            "style 元素不占 script 旗标序号"
        );
    }

    /// script 元素级 referrerpolicy 提取（html-semantics s268）：全量 script 文档序
    /// 对齐（同 csp_info 口径含非 JS type 占位）；属性缺失/空白 → None。
    /// https://w3c.github.io/webappsec-referrer-policy/#referrer-policy-attribute
    #[test]
    fn extract_script_referrer_policies_aligns_with_script_ordinal_s268() {
        let html = "<html><head>\
            <script src=\"/resources/testharness.js\"></script>\
            <script type=\"module\" referrerpolicy=\"origin\">import x from './a.js';</script>\
            <script type=\"application/json\">{\"x\":1}</script>\
            </head><body>\
            <script type=\"module\" referrerpolicy=\"  no-referrer  \">import y from './b.py' with { type: \"text\" };</script>\
            <script type=\"module\" referrerpolicy=\"   \">globalThis.z = 1;</script>\
            </body></html>";
        let policies = extract_script_referrer_policies(html);
        assert_eq!(policies.len(), 5, "全量 script 元素文档序（含 harness/JSON 占位）");
        assert_eq!(policies[0], None, "缺属性 → None（继承文档策略链）");
        assert_eq!(policies[1].as_deref(), Some("origin"));
        assert_eq!(policies[2], None, "非 JS type 占位");
        assert_eq!(
            policies[3].as_deref(),
            Some("no-referrer"),
            "属性值 trim（spec 解析非空白包络）"
        );
        assert_eq!(policies[4], None, "空白属性 → None（空 label 按 spec 忽略顺延）");
        // 序号对位消费契约：运行序 script（0 号 classic / 1 号 module / 3 号 module）
        // 落对应策略——顶层静态图按 script_index O(1) 取元素策略。
        let scripts = extract_page_scripts_indexed(html);
        assert_eq!(scripts.len(), 4);
        assert_eq!(scripts[0].1, 0);
        assert_eq!(policies[scripts[0].1], None);
        assert_eq!(scripts[1].1, 1);
        assert_eq!(policies[scripts[1].1].as_deref(), Some("origin"));
        assert_eq!(scripts[2].1, 3);
        assert_eq!(policies[scripts[2].1].as_deref(), Some("no-referrer"));
    }

    #[test]
    fn link_anchors_positional_paths_s174() {
        use super::extract_stylesheet_link_anchors;
        // 嵌套位次：body 第 2 子 div 的第 2 子 link（1-based 元素序）。
        let anchors = extract_stylesheet_link_anchors(
            r#"<html><body><p>x</p><div><span>s</span>
            <link rel="stylesheet" href="a.css"></div></body></html>"#,
        );
        assert_eq!(
            anchors,
            vec![(
                "html:nth-child(1) > body:nth-child(2) > div:nth-child(2) > link:nth-child(2)".to_string(),
                "a.css".to_string(),
                String::new(),
                None,
            )]
        );
        // media 属性原文携带 + 文档序多 link；rel 非 stylesheet / 空 href 不出锚。
        let anchors = extract_stylesheet_link_anchors(
            r#"<head>
            <link rel="alternate" href="no.css">
            <link rel="stylesheet" href="one.css" media="screen and (min-width: 100px)">
            <link rel="stylesheet icon" href="">
            <link rel="STYLESheet" href="two.css">
            </head>"#,
        );
        assert_eq!(
            anchors,
            vec![
                (
                    "html:nth-child(1) > head:nth-child(1) > link:nth-child(2)".to_string(),
                    "one.css".to_string(),
                    "screen and (min-width: 100px)".to_string(),
                    None,
                ),
                (
                    "html:nth-child(1) > head:nth-child(1) > link:nth-child(4)".to_string(),
                    "two.css".to_string(),
                    String::new(),
                    None,
                ),
            ]
        );
        // 无 link 页零锚。
        assert!(extract_stylesheet_link_anchors("<p>no links</p>").is_empty());
    }

    #[test]
    fn style_attr_elements_extraction_rpcsp_ss() {
        use super::extract_style_attribute_elements_csp;
        // 三引号形态 + 值内 `>` 引号感知 + tag 序号同基 getElementsByTagName。
        let html = r#"<body><div style="color: red">a</div><p>mid</p><svg STYLE='a>b'><em style=bold>x</em></svg>
            <!-- <span style="comment-off"> --><i data-style="keep">t</i><div style="">empty</div></body>"#;
        let infos = extract_style_attribute_elements_csp(html);
        assert_eq!(infos.len(), 3, "引号/裸值三形态提取；注释/data-style/空值不提");
        assert_eq!(infos[0].tag, "div");
        assert_eq!(infos[0].tag_ordinal, 0);
        assert_eq!(infos[0].value_start, infos[0].value_end - "color: red".len());
        assert_eq!(infos[1].tag, "svg");
        assert_eq!(infos[1].tag_ordinal, 0);
        assert_eq!(infos[1].value_start, infos[1].value_end - "a>b".len());
        assert_eq!(infos[2].tag, "em");
        assert_eq!(infos[2].tag_ordinal, 0);
        // 同标签跨文档序计数（第二个 div → ordinal 1）。
        let infos = extract_style_attribute_elements_csp(
            r#"<div style="a:b"><p style="c:d"></p><div style="e:f"></div></div>"#,
        );
        assert_eq!(infos.len(), 3);
        assert_eq!((infos[0].tag.as_str(), infos[0].tag_ordinal), ("div", 0));
        assert_eq!((infos[2].tag.as_str(), infos[2].tag_ordinal), ("div", 1));
    }

    #[test]
    fn first_csp_meta_end_rpcsp_ss() {
        use super::{extract_first_csp_meta_end, extract_style_attribute_elements_csp};
        // 大小写不敏感 + 开标签结束位 = `>` 后一位；meta 前的 attr 项被位置门排除。
        let html = r#"<html style="color: red"><HEAD><META HTTP-EQUIV='Content-Security-Policy'
            content="style-src 'none'"><body style="a:b"><p>t</p></body>"#;
        let meta_end = extract_first_csp_meta_end(html);
        assert_eq!(
            meta_end,
            Some(html.find("<body").unwrap()),
            "结束位即 meta 开标签尾后一位（多行开标签）"
        );
        let infos = extract_style_attribute_elements_csp(html);
        assert_eq!(infos.len(), 2);
        let kept: Vec<_> = infos
            .iter()
            .filter(|i| meta_end.is_none_or(|m| i.value_start >= m))
            .collect();
        assert_eq!(kept.len(), 1, "meta 前 html attr 排除，meta 后 body attr 保留");
        assert_eq!(kept[0].tag, "body");
        // 非 CSP http-equiv 与普通 meta 不命中。
        assert_eq!(
            extract_first_csp_meta_end(r#"<meta http-equiv="refresh" content="1"><meta name="x" content="y">"#,),
            None
        );
        // 无 meta 页 None。
        assert_eq!(extract_first_csp_meta_end("<p>no meta</p>"), None);
    }

    #[test]
    fn img_selected_source_url_density_picks_max_le_dpr_s306() {
        use super::effective_img_src;
        use super::img_selected_source_url;
        // responsive-image-select-print 形态：source srcset w 描述符两候选，sizes
        // 缺省 100vw。vw 800：red 1/800、green 200/800=0.25 均 ≤ dpr 1.0 → 取最大
        // 密度 green（旧 effective_img_src 首候选近似取 red → 定谳假红根因）。
        let doc = zero_dom::parse_html(
            r#"<body><picture><source srcset="./resources/red.png 1w, ./resources/green.png 200w"><img></picture></body>"#,
        );
        let img = doc.get_elements_by_tag_name("img")[0];
        assert_eq!(
            img_selected_source_url(&doc, img, 800.0, 600.0).as_deref(),
            Some("./resources/green.png")
        );
        assert_eq!(effective_img_src(&doc, img).as_deref(), Some("./resources/red.png"));
        // vw 100：green 密度 2.0 > dpr → 弃，回落 ≤dpr 最大 = red。
        assert_eq!(
            img_selected_source_url(&doc, img, 100.0, 600.0).as_deref(),
            Some("./resources/red.png")
        );
    }

    #[test]
    fn img_selected_source_url_own_srcset_and_default_src_s306() {
        use super::img_selected_source_url;
        // x 描述符：≤dpr 最大密度 = b（1x）。
        let doc = zero_dom::parse_html(r#"<body><img src="fallback.png" srcset="a.png 2x, b.png 1x"></body>"#);
        let img = doc.get_elements_by_tag_name("img")[0];
        assert_eq!(
            img_selected_source_url(&doc, img, 800.0, 600.0).as_deref(),
            Some("b.png")
        );
        // x 描述符无 1x → default source（src）补挂密度 1（shim create-source-set
        // `!hasD1 && !hasW` 同口径）→ ≤dpr 最大 = fallback。
        let doc = zero_dom::parse_html(r#"<body><img src="fallback.png" srcset="a.png 2x"></body>"#);
        let img = doc.get_elements_by_tag_name("img")[0];
        assert_eq!(
            img_selected_source_url(&doc, img, 800.0, 600.0).as_deref(),
            Some("fallback.png")
        );
        // w 候选在场 → src 不补挂（hasW 门）→ 密度 0.25 ≤ dpr → a.png。
        let doc = zero_dom::parse_html(r#"<body><img src="fallback.png" srcset="a.png 200w"></body>"#);
        let img = doc.get_elements_by_tag_name("img")[0];
        assert_eq!(
            img_selected_source_url(&doc, img, 800.0, 600.0).as_deref(),
            Some("a.png")
        );
        // 全候选 invalid → 空源集 → default source（src）补挂密度 1。
        let doc = zero_dom::parse_html(r#"<body><img src="fallback.png" srcset="a.png bogus"></body>"#);
        let img = doc.get_elements_by_tag_name("img")[0];
        assert_eq!(
            img_selected_source_url(&doc, img, 800.0, 600.0).as_deref(),
            Some("fallback.png")
        );
        // srcset 缺席 → src 直取；两者皆缺 → None。
        let doc = zero_dom::parse_html(r#"<body><img src="only.png"><img></body>"#);
        let imgs = doc.get_elements_by_tag_name("img");
        assert_eq!(
            img_selected_source_url(&doc, imgs[0], 800.0, 600.0).as_deref(),
            Some("only.png")
        );
        assert_eq!(img_selected_source_url(&doc, imgs[1], 800.0, 600.0), None);
    }

    #[test]
    fn img_selected_source_url_source_sizes_and_walk_stop_s306() {
        use super::img_selected_source_url;
        // source sizes=50vw → size 400：a 300/400=0.75、b 600/400=1.5 → ≤dpr 最大 = a。
        let doc = zero_dom::parse_html(
            r#"<body><picture><source sizes="50vw" srcset="a.png 300w, b.png 600w"><img></picture></body>"#,
        );
        let img = doc.get_elements_by_tag_name("img")[0];
        assert_eq!(
            img_selected_source_url(&doc, img, 800.0, 600.0).as_deref(),
            Some("a.png")
        );
        // img 后置 source 不进候选（walk 止于 img）→ 回落 img 自身 src。
        let doc =
            zero_dom::parse_html(r#"<body><picture><img src="own.png"><source srcset="late.png"></picture></body>"#);
        let img = doc.get_elements_by_tag_name("img")[0];
        assert_eq!(
            img_selected_source_url(&doc, img, 800.0, 600.0).as_deref(),
            Some("own.png")
        );
    }

    #[test]
    fn select_source_element_gates_s306() {
        use super::select_source_element;
        use zero_css_parser::media_query::MediaContext;
        // 门序：source 1 media 不命中 → 弃；source 2 type 不在白名单 → 弃；
        // source 3 srcset 空 → 弃；source 4 全过 → 选中。
        let doc = zero_dom::parse_html(
            r#"<body><picture>
                <source srcset="a.png" media="(min-width: 4000px)">
                <source srcset="b.png" type="image/unsupported-format">
                <source srcset="">
                <source srcset="d.png" media="(min-width: 400px)" type="image/png">
                <img></picture></body>"#,
        );
        let img = doc.get_elements_by_tag_name("img")[0];
        let ctx = MediaContext::new(800.0, 600.0);
        // 期望节点 = picture 下第 4 个 source 子元素（前三个过门失败）。
        let expected = doc
            .child_nodes(doc.get_elements_by_tag_name("picture")[0])
            .into_iter()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|n| matches!(&n.kind, zero_dom::NodeKind::Element(e) if e.local_name() == "source"))
            })
            .nth(3);
        assert_eq!(select_source_element(&doc, img, &ctx), expected);
        // media 解析失败（病态串）→ 不匹配弃；picture 祖先缺席 → None。
        let doc = zero_dom::parse_html(
            r#"<body><picture><source srcset="a.png" media="(min-width:"><img></picture><img id=x srcset="b.png"></body>"#,
        );
        let imgs = doc.get_elements_by_tag_name("img");
        assert_eq!(
            select_source_element(&doc, imgs[0], &MediaContext::new(800.0, 600.0)),
            None
        );
        assert_eq!(
            select_source_element(&doc, imgs[1], &MediaContext::new(800.0, 600.0)),
            None
        );
    }

    #[test]
    fn source_type_supported_whitelist_s306() {
        use super::source_type_supported;
        // shim `__zwSourceSupportedType5277` 白名单镜像面：六 essence 命中、
        // 大小写不敏感、参数串放行；空值 true；未知/无 '/'/空 token false。
        assert!(source_type_supported("image/png"));
        assert!(source_type_supported("IMAGE/JPEG"));
        assert!(source_type_supported("image/svg+xml"));
        assert!(source_type_supported("Image/X-Icon"));
        assert!(source_type_supported("image/webp; charset=binary"));
        assert!(source_type_supported("  image/gif  "));
        assert!(source_type_supported(""));
        assert!(source_type_supported("   "));
        assert!(!source_type_supported("image/bmp"));
        assert!(!source_type_supported("text/plain"));
        assert!(!source_type_supported("noslash"));
        assert!(!source_type_supported("image/"));
    }

    #[test]
    fn extract_img_srcs_skips_unsupported_source_mime() {
        use crate::extract_img_srcs;
        let html = r#"<picture>
            <source srcset="cover.avif" type="image/avif">
            <source srcset="cover.webp" type="image/webp">
            <img src="cover.jpg">
        </picture>
        <template><picture>
            <source srcset="tpl.avif" type="image/avif">
            <source srcset="tpl.webp" type="image/webp">
            <img src="tpl.jpg">
        </picture></template>"#;
        let srcs = extract_img_srcs(html);
        assert!(srcs.contains(&"cover.webp".to_string()));
        assert!(srcs.contains(&"cover.jpg".to_string()));
        assert!(srcs.contains(&"tpl.webp".to_string()));
        assert!(srcs.contains(&"tpl.jpg".to_string()));
        assert!(
            !srcs.iter().any(|src| src.ends_with(".avif")),
            "unsupported source type must not be prefetched: {srcs:?}"
        );
    }

    #[test]
    fn parse_srcset_descriptor_grammar_s306() {
        use super::parse_srcset_descriptor;
        // w/x/h 文法（shim 同口径）：纯数字+'w'（0 拒）、HTML 浮点 x（负/非有限拒）、
        // h 兼容位（0 拒、必须配 w）；w/x 互斥；多余 token 拒。
        assert_eq!(parse_srcset_descriptor("1w"), Some((Some(1.0), None)));
        assert_eq!(parse_srcset_descriptor("2.0x"), Some((None, Some(2.0))));
        assert_eq!(
            parse_srcset_descriptor("200w 1x"),
            None,
            "同一候选 w/x 互斥（spec error）"
        );
        assert_eq!(parse_srcset_descriptor(""), Some((None, None)));
        assert_eq!(parse_srcset_descriptor("100h 200w"), Some((Some(200.0), None)));
        assert_eq!(parse_srcset_descriptor("0w"), None, "w=0 → error");
        assert_eq!(parse_srcset_descriptor("-1x"), None, "x 负 → error");
        assert_eq!(parse_srcset_descriptor("9e999x"), None, "x 非有限 → error");
        assert_eq!(parse_srcset_descriptor("+1x"), None, "x '+' 前缀 → error");
        assert_eq!(parse_srcset_descriptor("1w 2x"), None, "w/x 互斥");
        assert_eq!(parse_srcset_descriptor("100h"), None, "h 缺 w → error");
        assert_eq!(parse_srcset_descriptor("0h 1w"), None, "h=0 → error");
        assert_eq!(parse_srcset_descriptor("1w junk"), None, "多余 token → error");
    }

    #[test]
    fn link_type_allows_stylesheet_matrix_s315() {
        use super::link_type_allows_stylesheet as allows;
        // 缺失/空串 = 无提示候选；text/css（ASCII 大小写/参数段放行）；非 CSS MIME/
        // 非法 MIME 拒（link-type-attribute 五形态全拒）。
        assert!(allows(None));
        assert!(allows(Some("")));
        assert!(allows(Some("  ")));
        assert!(allows(Some("text/css")));
        assert!(allows(Some("Text/CSS")));
        assert!(allows(Some("text/css; charset=utf-8")));
        assert!(!allows(Some("application/javascript")));
        assert!(!allows(Some("ABCtext/css")));
        assert!(!allows(Some("text/cssDEF")));
        assert!(!allows(Some("text/invalid")));
        assert!(!allows(Some("invalid")));
    }

    #[test]
    fn extract_stylesheet_type_gate_and_base_href_s315() {
        use super::{extract_document_base_href, extract_stylesheet_hrefs};
        // type 门：全非法 type 的 5 link 均不入候选（link-type-attribute 页形）；
        // 无 type / 带参数 text/css 照常。
        let typed = r#"<head>
            <link rel="stylesheet" type="application/javascript" href="a.css">
            <link rel="stylesheet" type="ABCtext/css" href="b.css">
            <link rel="stylesheet" type="text/cssDEF" href="c.css">
            <link rel="stylesheet" type="text/invalid" href="d.css">
            <link rel="stylesheet" type="invalid" href="e.css">
            <link rel="stylesheet" href="f.css">
            <link rel="stylesheet" type="text/css; charset=utf-8" href="g.css">
        </head>"#;
        assert_eq!(extract_stylesheet_hrefs(typed), vec!["f.css", "g.css"]);
        // base 提取：文档序首个带 href 的 base（raw value）；无 base/空 href 回落 None。
        assert_eq!(
            extract_document_base_href(r#"<head><base href="resources/"><base href="other/"></head>"#),
            Some("resources/".to_string())
        );
        assert_eq!(
            extract_document_base_href(r#"<head><base target="_b"><base href="res/"></head>"#),
            Some("res/".to_string())
        );
        assert_eq!(extract_document_base_href("<head></head>"), None);
        assert_eq!(extract_document_base_href(r#"<head><base href=""></head>"#), None);
    }

    /// s342（script 调度面）：解析器插入脚本按 spec prepare-the-script-element 分桶
    /// ——module 无 `async` 一律 Deferred（`defer` 属性对 module 是 no-op，隐式
    /// defer 已覆盖）；module 带 `async` 走 AsyncModule（当前引擎按 Blocking 槽执行，
    /// s343 面）；classic 的 `defer` 仅外链生效（parser-inserted 无 src classic 一律
    /// 立即执行），其余 Blocking。Driving WPT：module/module-vs-script-1.html、
    /// module/charset-01.html（外链 module 文档序交错）、execution-timing/090.html
    ///（inline defer no-op）。
    /// https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
    #[test]
    fn extract_page_scripts_sched_classification_s342() {
        use super::{ScriptSched, extract_page_scripts_sched};
        let html = r#"<body>
            <script type="module" src="m1.js"></script>
            <script type="module" async src="m2.js"></script>
            <script type="module" defer src="m3.js"></script>
            <script defer src="d1.js"></script>
            <script defer>inline_defer_noop();</script>
            <script defer src="">empty_src_falls_inline();</script>
            <script>plain();</script>
        </body>"#;
        let scheds: Vec<ScriptSched> = extract_page_scripts_sched(html)
            .into_iter()
            .map(|(_, _, s)| s)
            .collect();
        assert_eq!(
            scheds,
            vec![
                ScriptSched::Deferred,    // module 无 async（隐式 defer）
                ScriptSched::AsyncModule, // module async（s343 执行面）
                ScriptSched::Deferred,    // module defer 属性 no-op，仍隐式 defer
                ScriptSched::Deferred,    // classic defer 外链生效
                ScriptSched::Blocking,    // classic defer 内联 no-op
                ScriptSched::Blocking,    // classic defer 空 src 落内联臂（defer no-op）
                ScriptSched::Blocking,    // plain classic parse 位
            ]
        );
    }

    #[test]
    fn script_source_blocks_basic_offsets_and_tail() {
        use super::script_source_blocks;
        let html = "<html><head><script>write('<i');</script>\n>Filler</i>";
        let blocks = script_source_blocks(html);
        assert_eq!(blocks.len(), 1);
        assert_eq!(&html[blocks[0].text_start..blocks[0].text_end], "write('<i');");
        assert_eq!(&html[blocks[0].after_close..], "\n>Filler</i>");
    }

    #[test]
    fn script_source_blocks_quote_attr_comment_bogus_skip() {
        use super::script_source_blocks;
        let html = concat!(
            "<!DOCTYPE html>\n",
            "<!-- <script>fake()</script> -->\n",
            "<?php echo 1; ?>\n",
            "<script data-x=\"a>b\">one();</script>\n",
            "<p>tail</p>"
        );
        let blocks = script_source_blocks(html);
        assert_eq!(blocks.len(), 1, "注释/doctype/PI 内标签不入块");
        assert_eq!(&html[blocks[0].text_start..blocks[0].text_end], "one();");
        assert_eq!(&html[blocks[0].after_close..], "\n<p>tail</p>");
    }

    #[test]
    fn script_source_blocks_close_case_boundary_unterminated() {
        use super::script_source_blocks;
        // 大写闭合＋`</scriptx` 仍 RAWTEXT＋未闭合至尾。
        let html = "<SCRIPT>a();</scriptX>b();</SCRIPT>tail";
        let blocks = script_source_blocks(html);
        assert_eq!(blocks.len(), 1);
        assert_eq!(&html[blocks[0].text_start..blocks[0].text_end], "a();</scriptX>b();");
        assert_eq!(&html[blocks[0].after_close..], "tail");
        let html2 = "<script>never_closed()";
        let blocks2 = script_source_blocks(html2);
        assert_eq!(blocks2.len(), 1);
        assert_eq!(blocks2[0].text_end, html2.len(), "未闭合 RAWTEXT 至文档尾");
        assert_eq!(blocks2[0].after_close, html2.len());
    }

    #[test]
    fn script_source_blocks_aligns_with_dom_ordinals() {
        // 刀k324 对齐不变量：源码块序 = getElementsByTagName('script') 文档序，
        // RAWTEXT 内容 = child text content（s365 序表/extraction script_index 同
        // 空间——尾合并切片与抑制界的序号基座）。
        use super::script_source_blocks;
        let html = concat!(
            "<html><head>\n",
            "<script>var a = 1;</script>\n",
            "<!-- <script>fake()</script> -->\n",
            "<script data-x=\"a>b\">var b = 2;</script>\n",
            "<SCRIPT>var c = 3;</SCRIPT>\n",
            "</head><body><script>var d = 4;</script></body></html>"
        );
        let blocks = script_source_blocks(html);
        let doc = zero_dom::parse_html(html);
        let dom_texts: Vec<String> = doc
            .get_elements_by_tag_name("script")
            .into_iter()
            .filter_map(|id| doc.child_text_content(id))
            .collect();
        assert_eq!(blocks.len(), dom_texts.len());
        for (blk, dom_text) in blocks.iter().zip(dom_texts.iter()) {
            assert_eq!(html[blk.text_start..blk.text_end].trim(), dom_text.trim());
        }
    }

    #[test]
    fn script_source_blocks_multibyte_no_panic_k324() {
        // k324 家族腿实证：str 切 i+7/i+8 在多字节字符半截处 panic（`</scrip挂`
        // 的 p+8 落 CJK 首字节后）——标签名比较走字节面，比较失败按 RAWTEXT
        // 文本继续（真 `</script` 处闭合）。
        use super::script_source_blocks;
        let html = "<script>var s = \"</scrip挂\";</script>\n<p>尾</p>";
        let blocks = script_source_blocks(html);
        assert_eq!(blocks.len(), 1);
        assert_eq!(
            &html[blocks[0].text_start..blocks[0].text_end],
            "var s = \"</scrip挂\";"
        );
        assert_eq!(&html[blocks[0].after_close..], "\n<p>尾</p>");
    }

    #[test]
    fn page_source_tail_contract_fail_closed_k324() {
        // 刀k324 桥契约：publish→probe first-match 切片 Some；未命中/尾空一概
        // None（fail-closed——尾合并资格外页退现行扣留回挂臂零变化）。
        let html = "<html><head><script>W();</script>\n<i>x</i><script>tail();</script>";
        crate::js_dom_bridge::publish_page_source(html);
        // 命中：writer probe → writer 闭合标签后至文档尾。
        assert_eq!(
            crate::js_dom_bridge::page_source_tail_after_probe("W();"),
            Some("\n<i>x</i><script>tail();</script>".to_string())
        );
        // CRLF 归一（html5ever 输入流规范化同形）。
        assert_eq!(
            crate::js_dom_bridge::page_source_tail_after_probe("W();\r\n"),
            Some("\n<i>x</i><script>tail();</script>".to_string())
        );
        // probe 不合（无任何块匹配）。
        assert_eq!(crate::js_dom_bridge::page_source_tail_after_probe("W2();"), None);
        // 重复体 first-match：同体两块 → 首块后尾。
        let dup = "<script>D();</script><b>mid</b><script>D();</script>end";
        crate::js_dom_bridge::publish_page_source(dup);
        assert_eq!(
            crate::js_dom_bridge::page_source_tail_after_probe("D();"),
            Some("<b>mid</b><script>D();</script>end".to_string())
        );
        // 文档尾 script（尾空 → None）。
        crate::js_dom_bridge::publish_page_source("<script>only();");
        assert_eq!(crate::js_dom_bridge::page_source_tail_after_probe("only();"), None);
        // 发布复位抑制界（跨文档残留清零）。
        crate::js_dom_bridge::docwrite_session_suppress_from(3);
        crate::js_dom_bridge::publish_page_source("");
        assert_eq!(crate::js_dom_bridge::docwrite_session_suppress_threshold(), u32::MAX);
    }
}
