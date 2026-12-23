//! html5ever 集成 — HTML 解析器和 TreeSink 实现。

mod declarative_shadow;
mod selectedcontent;
mod xhtml_self_close;

use crate::document::Document;
use crate::node::{
    CommentData, DocumentData, DocumentTypeData, NodeData, NodeId, NodeKind, ProcessingInstructionData, QuirksMode,
    TextData,
};
use hashbrown::HashMap;
use html5ever::tree_builder::SanUnwrapCfg;
use markup5ever::interface::{ElemName, ElementFlags, NodeOrText, TreeSink};
use markup5ever::{Attribute, QualName};
use std::borrow::Cow;
use std::default::Default;
use tendril::StrTendril;
use xhtml_self_close::expand_xhtml_self_closing;

/// 使用 html5ever 解析 HTML 字符串并返回 Document。
///
/// 支持完整 HTML5 文档和文档片段。
/// 错误恢复遵循 WHATWG HTML 规范。
///
/// # 示例
///
/// ```
/// use zero_dom::parse_html;
///
/// let doc = parse_html("<!DOCTYPE html><html><body><h1>Hello</h1></body></html>");
/// assert!(doc.root().is_valid());
/// ```
pub fn parse_html(html: &str) -> Document {
    parse_html_with_scripting(html, true)
}

/// `scripting_enabled = false` 变体——DOMParser / createHTMLDocument / template content
/// 等 inert 文档（spec：无 browsing context → scripting disabled；noscript 按 markup
/// 解析、序列化走转义分支）。
pub fn parse_html_with_scripting(html: &str, scripting_enabled: bool) -> Document {
    parse_html_with_builder(html, scripting_enabled, true)
}

/// [`parse_html_with_scripting`] 的**声明式 shadow 不物化**变体（opt-in 语义，
/// whatwg/dom#831）：`<template shadowrootmode=open|close>` 以普通 template 存活
///（contents 可读、属性值还原源码小写）。消费面 = shim 本地视图解析（innerHTML=
/// 产物/DOMParser/query 视图——spec：fragment 上下文与 DOMParser 均不物化声明式
/// 根，物化只属文档加载与 setHTMLUnsafe/parseHTMLUnsafe）。
/// 注意与真实文档路径的区别：本变体不做 slot 解析副作用（无 ShadowRoot 节点）。
/// https://html.spec.whatwg.org/multipage/scripting.html#the-template-element
pub fn parse_html_with_scripting_unmaterialized(html: &str, scripting_enabled: bool) -> Document {
    let mut doc = parse_html_with_builder(html, scripting_enabled, false);
    // 片段路径同款值还原（[`declarative_shadow::restore_shadowrootmode_values`]）：
    // template 以普通元素存活，改写值经 getAttribute/序列化可观测。
    declarative_shadow::restore_shadowrootmode_values(&mut doc);
    doc
}

/// 查询视图 re-parse 专用入口（物化声明式根＋跳过解析末 selectedcontent 回退面）。
///
/// 语义底座：活树序列化（cached html）的 selectedcontent 内容已由**源文档解析期**
/// pop 钩（[`selectedcontent::maybe_clone_on_option_pop`]）结账——克隆终态或清空
/// 终态都已落盘序列化。视图 re-parse 对该序列化重跑解析末回退面
///（[`selectedcontent::initialize_selects`]）会在 AAA/瞬态序列化形态（option 已
/// 被 adoption-agency 搬出 select 子树、sc 持 pop 时点克隆）按「无选中 option」
/// 清空 sc——视图内容与活树相悖，序列化→parse→序列化保恒被破（WPT
/// customizable-select selectedcontent-parser-removal-csp-strict-dynamic 五测
/// `TypeError: null.parentNode` 根因，刀k522）。
/// pop 钩面照常施用（option 在场时克隆行为与源解析一致）。
pub fn parse_html_query_view(html: &str) -> Document {
    parse_html_with_builder_impl(html, true, true, false)
}

/// HTML 片段解析（spec `html-fragment-parsing-algorithm`）——以 `(namespace, local_name)` 标识的
/// context 元素，用 html5ever `parse_fragment` 解析。返回的 `Document` 结构为 `Document > html（合成
/// 包裹）> [片段节点]`，供 innerHTML/outerHTML setter 按目标元素 context 正确解析
///（如 `table.innerHTML='<tr>...'` 在 table context 下解析 → 隐式 tbody 包裹，而非 body context 下
/// foster-parent 丢失）。context 元素的 prefix 对片段解析无影响，故仅需 namespace + local_name。
///
/// spec：https://html.spec.whatwg.org/multipage/parsing.html#html-fragment-parsing-algorithm
pub fn parse_html_fragment(html: &str, namespace: &str, local_name: &str, quirks_quirks: bool) -> Document {
    parse_html_fragment_with_scripting(html, namespace, local_name, true, quirks_quirks, None)
}

/// [`parse_html_fragment`] 的 scripting 变体——fragment 目标为 inert 文档
///（DOMParser/createHTMLDocument/template content）时 false（noscript 按 markup 解析）。
///
/// `quirks_quirks`（刀k395，wptfyi-dom quirks-mode 5F）：context 元素 node document
/// 的 quirks 种子（spec fragment parsing algorithm 步骤 4——「Let document be a new
/// Document node … whose mode is set to the context element's node document's mode」）。
/// 树构建行为面＝in-body `<table>` start tag 的 close-p 门（「If the Document is not
/// set to quirks mode, and the stack of open elements has a p element in button scope,
/// then close a p element」——quirks 下 `<p><table>` 保留嵌套）；与流式会话
/// [`crate::stream_session::HtmlStreamSession::create`] 的 C5 传播同口径。
/// https://html.spec.whatwg.org/multipage/parsing.html#parsing-main-inbody
pub fn parse_html_fragment_with_scripting(
    html: &str,
    namespace: &str,
    local_name: &str,
    scripting_enabled: bool,
    quirks_quirks: bool,
    san_unwrap: Option<SanUnwrapCfg>,
) -> Document {
    use html5ever::driver::ParseOpts;
    use markup5ever::{LocalName, Namespace, QualName};
    use tendril::TendrilSink;

    // R5000 片 b（html-syntax-compat）：foreign context 的 CDATA 段桥接——spec
    // markup-declaration-open-state：`<![CDATA[` 在「adjusted current node 存在且非
    // HTML ns」时进入 CDATA section 状态（fragment 单 context 元素时即 context 本身）。
    // html5ever 0.29.1 该门只看 open_elems（fragment 模式仅合成 html 根），不 consult
    // context_elem → foreign context 的 CDATA 恒落 bogus comment（内容吞掉）。
    // 桥接侧补面：context 非 HTML ns 时把 CDATA 段预变换为转义文本（解析产物 =
    // 等价 character data）。FIXME(html5ever): 0.39 起 adjusted_current_node 已含
    // fragment 特判，升级后移除本预扫描。
    // 已知边界：integration point 内嵌 HTML 元素**之后**的 CDATA（spec 按
    // adjusted current node 逐点判定——HTML ns 元素压栈后 CDATA 应恢复禁用）不做树
    // 状态跟踪；语料面（top-level foreign context）与常见形态为准。
    let owned;
    let html = if namespace == HTML_NAMESPACE {
        html
    } else {
        owned = translate_cdata_sections(html);
        owned.as_str()
    };

    let context_qname = QualName::new(None, Namespace::from(namespace), LocalName::from(local_name));
    // 刀k400：san rwc 路由面——构建器与 opts 双面同配置（构建器持 R2 pop splice
    // 判据，opts 持 R1 插入路由/非空记账判据）。
    let builder = match &san_unwrap {
        Some(cfg) => DomBuilder::with_san_unwrap(cfg.clone()),
        None => DomBuilder::new(),
    };
    let mut opts = ParseOpts::default();
    opts.tree_builder.scripting_enabled = scripting_enabled;
    // 刀k395：quirks 种子（C5 同口径——[`parse_html_fragment_with_scripting`] 文档注）。
    opts.tree_builder.quirks_mode = if quirks_quirks {
        QuirksMode::Quirks
    } else {
        QuirksMode::NoQuirks
    };
    opts.tree_builder.san_unwrap = san_unwrap;
    // html5ever 0.38 起 parse_fragment 增第 5 参 `context_element_allows_scripting`
    //（spec fragment parsing 的 scripting 旗标，影响 context 元素 tokenizer 初始态
    // 甄别）——与文档级 scripting 旗标同值传入。
    let parser = html5ever::parse_fragment(builder, opts, context_qname, Vec::new(), scripting_enabled);
    // 片段路径同享 s173 预变换——html5ever 0.29.1 对 shadowrootmode=open/close 值
    // 精确匹配走 attach 分支且不插入 template（机制见 [`declarative_shadow`] 模块
    // 文档）。文档路径已预变换；片段路径（innerHTML/insertAdjacentHTML/
    // createContextualFragment）此前裸喂 → template 整体消失、contents 扁平化
    // （shadow-dom 扩面 opt-in 矩阵 ~145F 根因）。opt-in 语义：片段解析不物化
    // 声明式 shadow root（whatwg/dom#831），template 须以普通 template 存活；
    // 物化只发生在文档路径与 setHTMLUnsafe/parseHTMLUnsafe。
    // https://html.spec.whatwg.org/multipage/scripting.html#the-template-element
    let prepassed = declarative_shadow::restore_declarative_shadow_templates(html);
    let mut doc = parser.one(prepassed.as_ref());
    declarative_shadow::restore_shadowrootmode_values(&mut doc);
    doc.set_scripting_enabled(scripting_enabled);
    doc.set_quirks_mode(if quirks_quirks {
        QuirksMode::Quirks
    } else {
        QuirksMode::NoQuirks
    });
    if namespace == HTML_NAMESPACE && local_name == "select" {
        drop_fragment_select_input(&mut doc);
    }
    doc
}

/// 刀k339（wptfyi-html html5lib select-fragment 案钉面）：fragment ctx = select 时
/// 滤除 `input` 元素。spec select 插入模式：`input` start tag 解析错误——「act as
/// if ... had been seen → ignore the token」（select 在 select scope 内不建元素，
/// 与文档全路径 InSelect 同语义）。html5ever 0.38 `parse_fragment` 的初始插入模式
/// 派发无 InSelect，ctx=select 落 InBody → input 照常插入（本仓直测
/// `__zw_parse_fragment_children('<input><option>', 'select')` 返 [input, option]
/// 实证）。keygen/textarea 在 select 模式按 spec 建 generic RCDATA/普通元素，不滤。
/// 已知边界：`</select>` 之后 input 应恢复插入（spec `</select>` 弹出 select
/// scope）；html5ever 片段产物不带位置状态，此处全树滤除——语料钉面仅顶层形，
/// `</select><input>` 形语料出现时再按位置收敛。
/// FIXME(html5ever): 0.39+ 核对 fragment InSelect 初始模式派发，可移除本后置滤波。
/// https://html.spec.whatwg.org/multipage/parsing.html#parsing-main-in-select
fn drop_fragment_select_input(doc: &mut Document) {
    let mut stack = vec![doc.root()];
    let mut doomed = Vec::new();
    while let Some(id) = stack.pop() {
        let Some(nd) = doc.get(id) else { continue };
        if let NodeKind::Element(el) = &nd.kind
            && el.name.local == *"input"
            && el.name.ns == *HTML_NAMESPACE
        {
            doomed.push(id);
        }
        stack.extend(nd.children.iter().copied());
    }
    for id in doomed {
        if let Some(parent) = doc.get(id).and_then(|nd| nd.parent) {
            let _ = doc.remove_child(parent, id);
        }
    }
}

/// html5ever 片段解析＋脚本/quirks 元信息显式传入（`parse_html_fragment` 的
/// 全参形——fragment ctx 命名空间与 scripting/quirks 标志由调用方定谳）。
pub fn parse_html_fragment_with_scripting_meta(
    html: &str,
    namespace: &str,
    local_name: &str,
    scripting_enabled: bool,
    quirks_quirks: bool,
) -> Document {
    use html5ever::driver::ParseOpts;
    use markup5ever::{LocalName, Namespace, QualName};
    use tendril::TendrilSink;

    let owned;
    let html = if namespace == HTML_NAMESPACE {
        html
    } else {
        owned = translate_cdata_sections(html);
        owned.as_str()
    };
    let context_qname = QualName::new(None, Namespace::from(namespace), LocalName::from(local_name));
    let builder = DomBuilder::with_token_tracking();
    let mut opts = ParseOpts::default();
    opts.tree_builder.scripting_enabled = scripting_enabled;
    // 刀k395：quirks 种子（与 [`parse_html_fragment_with_scripting`] 同口径）。
    opts.tree_builder.quirks_mode = if quirks_quirks {
        QuirksMode::Quirks
    } else {
        QuirksMode::NoQuirks
    };
    let parser = html5ever::parse_fragment(builder, opts, context_qname, Vec::new(), scripting_enabled);
    let prepassed = declarative_shadow::restore_declarative_shadow_templates(html);
    let mut doc = parser.one(prepassed.as_ref());
    declarative_shadow::restore_shadowrootmode_values(&mut doc);
    doc.set_scripting_enabled(scripting_enabled);
    doc.set_quirks_mode(if quirks_quirks {
        QuirksMode::Quirks
    } else {
        QuirksMode::NoQuirks
    });
    if namespace == HTML_NAMESPACE && local_name == "select" {
        drop_fragment_select_input(&mut doc);
    }
    doc
}

/// [`parse_html_fragment_with_scripting`] 的**声明式 shadow 物化**变体（M3 Batch 2，
/// s180/gethtml）——`setHTMLUnsafe` / `parseHTMLUnsafe` 的解析面（whatwg/dom#831：
/// 物化只属文档加载与 unsafe 双 API）。解析后 [`Document::materialize_declarative_shadow_roots`]
/// 把 `<template shadowrootmode>` 还原为 ShadowRoot 节点（三个 `shadowroot*` 布尔
/// 属性进状态位）；被消费 template 无观测面，skip 路径值还原已由片段路径自带。
/// https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#dom-element-sethtmlunsafe
pub fn parse_html_fragment_with_scripting_materialized(
    html: &str,
    namespace: &str,
    local_name: &str,
    scripting_enabled: bool,
    quirks_quirks: bool,
    san_unwrap: Option<SanUnwrapCfg>,
) -> Document {
    let mut doc = parse_html_fragment_with_scripting(
        html,
        namespace,
        local_name,
        scripting_enabled,
        quirks_quirks,
        san_unwrap,
    );
    doc.materialize_declarative_shadow_roots();
    // s10k62（sanitizer-api sethtml-with-declarative-shadow-root，2026-11-28）：空
    // contents 声明式根**非消费**挂载——与文档路径（[`parse_html_with_builder`]）同
    // 形对齐。html5ever contents 惰性注册使空声明式 template 终不进物化消费臂
    //（宿主 shadow root 缺失 → `deep_entry_json_unsafe` 的 sr 字段空串 → shim
    // handle 域转登门 falsy＝corpus 7F 共享根因）。挂载在物化臂之后、template 元
    // 素存活（非消费——s10k2 二分锚形），scripting 域门同文档路径（inert 不物化）。
    // https://html.spec.whatwg.org/multipage/scripting.html#the-template-element
    if scripting_enabled {
        doc.attach_empty_declarative_shadow_roots();
    }
    doc
}

/// k356（wptfyi-dom）：[`parse_html_fragment_with_scripting_materialized`] 的 token
/// 序记账孪生（流式 inert 底座 opt-in）——解析臂走
/// [`parse_html_fragment_with_scripting_meta`]，物化/空根挂载步骤与原函数逐字节
/// 同形（NodeIds 稳定，物化移模板不失效侧表）。
pub fn parse_html_fragment_with_scripting_materialized_meta(
    html: &str,
    namespace: &str,
    local_name: &str,
    scripting_enabled: bool,
    quirks_quirks: bool,
) -> Document {
    let mut doc =
        parse_html_fragment_with_scripting_meta(html, namespace, local_name, scripting_enabled, quirks_quirks);
    doc.materialize_declarative_shadow_roots();
    if scripting_enabled {
        doc.attach_empty_declarative_shadow_roots();
    }
    doc
}

/// HTML 命名空间常量（`parse_html_fragment` 的 CDATA 门判定 + DomBuilder 侧同值）。
pub(crate) const HTML_NAMESPACE: &str = "http://www.w3.org/1999/xhtml";

/// SVG script 闭合哨兵属性名（k434）：html5ever-local 树构建器经
/// `add_attrs_if_missing` 上报「SVG namespace script 元素已按规范语义闭合」——
/// 值恒空，本通道只作信号；树构建器落侧表（[`DomBuilderInner::svg_script_closed`]），
/// 不入内容属性（JS 属性面/序列化零暴露）。
///
/// 执行面（engine `extract_page_scripts_sched`）以此区分规范闭合的 SVG script
///（应执行）与中途出栈/EOF 不闭合面（不执行）——树形无法区分（DOM 同形），
/// 故须构建器发信号。https://html.spec.whatwg.org/multipage/scripting-2.html
pub(crate) const SVG_SCRIPT_CLOSED_SENTINEL: &str = "data-zw-svg-script-closed";

/// foreign context 的 CDATA 段 → 转义文本预变换：`<![CDATA[` 与终止 `]]>`（首个，
/// spec cdata-section-state）之间的内容按文本转义（`&`→`&amp;`、`<`→`&lt;`、`>`→`&gt;`），
/// 解析产物即原内容 character data。未终止的 CDATA 段（EOF）内容同样转义（spec
/// cdata-section-state EOF 产出累计字符）。HTML context 不调用（CDATA 门本就关闭，
/// 须保持 bogus comment 语义）。
fn translate_cdata_sections(html: &str) -> String {
    const OPEN: &str = "<![CDATA[";
    const CLOSE: &str = "]]>";
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find(OPEN) {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + OPEN.len()..];
        let (content, next) = match after_open.find(CLOSE) {
            Some(end) => (&after_open[..end], &after_open[end + CLOSE.len()..]),
            None => (after_open, ""),
        };
        for c in content.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                c => out.push(c),
            }
        }
        rest = next;
    }
    out.push_str(rest);
    out
}

/// 使用 html5ever 从文件解析 HTML。
pub fn parse_html_from_file(path: &std::path::Path) -> std::io::Result<Document> {
    use html5ever::driver::ParseOpts;
    use tendril::TendrilSink;

    let builder = DomBuilder::new();
    let parser = html5ever::parse_document(builder, ParseOpts::default());
    parser.from_utf8().from_file(path)
}

// ── DomBuilder ──────────────────────────────────────────────────────

/// k356（wptfyi-dom）：流式 token 序侧表条目——opt-in fragment 特化解析逐 token
/// 记账。`ord`＝元素/文本/注释 token 发序（1 起，create_element/create_comment/
/// create_pi/append(新文本) 回调序＝token 序）；`fostered`＋`foster_target`＝
/// foster parenting 上下文（html5ever 树构建器 foster 分支唯一入口
/// `append_based_on_parent_node` 回调——target＝last table handle，spec
/// 「appropriate place for inserting a node」foster 分支）。消费端：bridge 深条目
/// JSON per-node `to`/`f`/`fid` 字段 → part15 位置方法族 token 序重放（批解析把
/// 静态 foster 结果烧死在树序里，script 副作用形态的运行态树形状与批解析树形状
/// 本身不同——重放必须解析层带出 token 序；表族 foster 簇 14F 勘根，蓝图见
/// wptfyi-dom evidence 2026-12-12-k356）。仅 opt-in 构建器记账，常规解析零成本。
pub struct TokenMeta {
    /// token 发序（1 起，create_element/create_comment/create_pi/append(新文本)
    /// 回调序＝token 处理序）——重放调度键。
    pub ord: u64,
    /// 该 token 经 foster parenting 插入（html5ever append_based_on_parent_node
    /// 回调入口）。
    pub fostered: bool,
    /// foster 落位目标（last table handle——spec「appropriate place」foster 分支；
    /// 重放时按其**当前**树位解析插入点）。
    pub foster_target: Option<NodeId>,
}

/// DOM 树构建器，实现 html5ever 的 TreeSink trait。
///
/// 使用 `RefCell` 提供内部可变性，使 html5ever 可以通过 `&self` 修改 DOM 树。
/// 解析完成后通过 `finish()` 消费并返回 `Document`。
pub struct DomBuilder {
    inner: std::cell::RefCell<DomBuilderInner>,
}

/// 刀k400：post-parse rwc 目标 splice（见 [`DomBuilder::into_document`] 注）。
/// 深先序——先解 kid 子树内嵌套目标（tc91 table>tbody 双目标逐级提升）与
/// template 内容域，再把 kid 原位换为其子（父 children 内 split_off/truncate/
/// extend 保源序——父可能已有路由期落位的后续子，尾插会翻转序）。提升子
/// parent 指针同步改指接位父（reparent_children 同口径——序列化/遍历走 parent
/// 链，滞留目标指针＝悬空父）。目标节点出树留 arena 随文档释放（与摘除路径
/// 同形）。
fn san_splice_unwrap_targets(
    nodes: &mut slotmap::SlotMap<NodeId, NodeData>,
    parent: NodeId,
    cfg: &SanUnwrapCfg,
    template_contents: &HashMap<NodeId, NodeId>,
) {
    let kids = nodes.get(parent).map(|n| n.children.clone()).unwrap_or_default();
    for kid in kids {
        // template 内容域递归（内容子驻 contents fragment，不在 childNodes）。
        if let Some(&contents) = template_contents.get(&kid) {
            san_splice_unwrap_targets(nodes, contents, cfg, template_contents);
        }
        let is_target = matches!(
            nodes.get(kid).map(|n| &n.kind),
            Some(NodeKind::Element(el)) if cfg.matches(&el.name.ns, &el.name.local)
        );
        if is_target {
            // 先解子树内嵌套目标（深先——tc91 双目标）。
            san_splice_unwrap_targets(nodes, kid, cfg, template_contents);
            let grandkids = nodes.get(kid).map(|n| n.children.clone()).unwrap_or_default();
            if let Some(pd) = nodes.get_mut(parent)
                && let Some(idx) = pd.children.iter().position(|&c| c == kid)
            {
                let tail = pd.children.split_off(idx + 1);
                pd.children.truncate(idx);
                pd.children.extend_from_slice(&grandkids);
                pd.children.extend(tail);
            }
            for &g in &grandkids {
                if let Some(gd) = nodes.get_mut(g) {
                    gd.parent = Some(parent);
                }
            }
            if let Some(nd) = nodes.get_mut(kid) {
                nd.children.clear();
                nd.parent = None;
            }
        } else {
            san_splice_unwrap_targets(nodes, kid, cfg, template_contents);
        }
    }
}

struct DomBuilderInner {
    nodes: slotmap::SlotMap<NodeId, NodeData>,
    root: NodeId,
    quirks_mode: QuirksMode,
    /// WC-M2：template → contents fragment 侧表（解析期构建，finish 后移交 Document——
    /// 见 `into_document` 的 `from_builder_parts` + map 搬移）。
    template_contents_map: HashMap<NodeId, NodeId>,
    /// 解析期 form 元素指针关联侧表（同上搬移通道）：html5ever 维护指针本体
    /// （`TreeBuilder.form_elem`，HTML §13.2.4.4）并按 §13.2.6.1 step 21 约束检查
    /// 通过后回调 [`TreeSink::associate_with_form`]，此处只落表。仅坏标记位有条目
    /// （foster-parented form / 隐式闭合后指针残留），常规嵌套不写表。
    form_owner_map: HashMap<NodeId, NodeId>,
    /// 刀㊽（sanitizer-api）：解析期 is-value 侧表（customized built-in「is value」
    /// ——仅带裸 `is` 内容属性的 HTML ns 元素有条目，绝大多数文档空表；侧表而非
    /// ElementData 字段同 [`DomBuilderInner::template_contents_map`] 尺寸敏感理由）。
    /// finish 后经 `into_document` → `Document::from_builder_parts` 搬移。
    is_value_map: HashMap<NodeId, String>,
    /// k434（wptfyi-html）：SVG script「appropriate `</script>` 闭合 / self-closing
    /// 创建」标记侧表（同 [`Document::svg_script_closed`] 字段注；html5ever-local
    /// 树构建器经 [`TreeSink::add_attrs_if_missing`] 哨兵属性上报，拦截于
    /// [`DomBuilder::add_attrs_if_missing`]）。finish 后经 `into_document` →
    /// `Document::from_builder_parts` 搬移。
    svg_script_closed: Vec<NodeId>,
    /// k356（wptfyi-dom）：流式 token 序侧表（同 [`TokenMeta`] 注）——仅 opt-in
    /// 构建器（[`DomBuilder::with_token_tracking`]）为 Some；counter＝已发 token 数。
    /// finish 后经 `into_document` → `Document::set_token_meta` 搬移。
    token_meta: Option<HashMap<NodeId, TokenMeta>>,
    token_ord: u64,
    /// k358（wptfyi-dom）：流式会话 pop 日志（opt-in——仅
    /// [`DomBuilder::with_stream_tracking`] 为 Some）。html5ever 树构建器逐次
    /// `sink.pop` 回调在此落账（开元素弹出＝元素**完成**点），跨 feed 增量发射
    /// 消费（style 元素 sheet 门——spec update-a-style-block 在元素弹出时才跑，
    /// 流式 style 开元素期间 sheet 恒 null；stream-fragment-context C6 勘根）。
    /// 常规解析 None 零成本。
    stream_pop_log: Option<Vec<NodeId>>,
    /// k360（wptfyi-dom）：流式会话**移动账**（同 pop 日志 opt-in 门）。html5ever
    /// 树构建器对已见节点的结构搬移（AAR——adoption agency algorithm 的
    /// `remove_from_parent`＋`append` 对与 `reparent_children` 批搬移）在此落账，
    /// `stream_ops_json` 以 `{"k":"M","fid","p","to"}` op 补发——已发节点父变更
    /// 永不重发＝shim 活树不感知移动（k359 D 组 4F 根因）。移动反应序（AAR 中间
    /// 态 disc/conn 对）由 shim 以真实 DOM 移动重放派发。常规解析 None 零成本。
    stream_move_log: Option<Vec<StreamMoveEvent>>,
    /// k360：`reparent_children` 目标父登记（AAR 步 16 的替换元素——步 17 才入树；
    /// 该 append 据此判「延迟落位」→ 记 M＋[`DomBuilderInner::stream_move_placed`]
    /// 标记，walk 对标记元素发 `np` 旗（shim 创建不落位，落位由 M op 承担——替换
    /// 壳早落位会对其将移入的子树提前派发连接反应）。
    stream_move_targeted: std::collections::HashSet<NodeId>,
    /// k360：延迟落位标记（fid → 记账落位父）——walk 发 `np` 旗的依据。
    stream_move_placed: HashMap<NodeId, NodeId>,
    /// k360：待决摘除（AAR 步 13.9/14 的 remove_from_parent 前半——后续同节点
    /// append 落位时闭合为 M op；frameset 路径等无后续 append 的摘除不入账＝
    /// shim 保既有陈旧视图语义零变化）。
    stream_move_pending_remove: HashMap<NodeId, u64>,
    /// k360：节点首落位父（创建 append 记账）——walk 发 E op 的 `p` 取**首落位
    /// 父**而非走查时父（终树位）：被移动节点须先落原位派发首轮连接反应，再经
    /// M op 重放移动。未移动节点两值恒等零变化。
    stream_move_first_parent: HashMap<NodeId, NodeId>,
    /// 刀k400：sanitizer parse-time unwrap 目标（opt-in——仅 setHTML rwc 路由面
    /// 经 [`DomBuilder::with_san_unwrap`] 注入；常规解析 None 零成本）。pop 时命中
    /// 目标执行「子就地提升＋目标摘除」splice（R2），与流式移动账互斥 opt-in。
    san_unwrap: Option<SanUnwrapCfg>,
    /// 刀k510（wptfyi-html）：解析期 option 出栈 maybe-clone 已结账 select 账本
    /// （[`selectedcontent::maybe_clone_on_option_pop`] 落账；回退面
    /// [`selectedcontent::initialize_selects`] 逐 select 跳过凭据——pop 面子树为
    /// 出栈时刻快照，批量面重施会毁掉 AAA 搬移后的 pop 状态）。finish 后在
    /// [`DomBuilder::into_document`] 消费，不搬移进 Document。
    selectedcontent_pop_fired: Vec<NodeId>,
    /// 刀k522（wptfyi-html）：解析末 selectedcontent 回退面施行使能（默认 true）。
    /// 查询视图 re-parse 关闭——活树序列化的 sc 内容已由解析期 pop 钩结账，AAA/
    /// 瞬态序列化形态下 option 不在 select 子树，回退面会按「无选中 option」清空
    /// sc，视图与活树相悖（序列化→parse→序列化保恒被破）。
    selectedcontent_fallback: bool,
}

/// k360：移动账条目（`to`＝事件时 token 序锚——创建 op 以 `ord` 计数，M op 取
/// 当前 `token_ord`：同 token 内创建递增后移动取新值，稳定排序载荷序＝sink 调用序）。
struct StreamMoveEvent {
    ord: u64,
    child: NodeId,
    new_parent: NodeId,
}

impl DomBuilder {
    /// 创建新的 DOM 构建器。
    pub fn new() -> Self {
        let mut nodes = slotmap::SlotMap::with_key();
        let root = nodes.insert(NodeData::new(NodeKind::Document(DocumentData {
            quirks_mode: QuirksMode::NoQuirks,
            content_is_xml: false,
        })));

        Self {
            inner: std::cell::RefCell::new(DomBuilderInner {
                nodes,
                root,
                quirks_mode: QuirksMode::NoQuirks,
                template_contents_map: HashMap::new(),
                form_owner_map: HashMap::new(),
                is_value_map: HashMap::new(),
                svg_script_closed: Vec::new(),
                token_meta: None,
                token_ord: 0,
                stream_pop_log: None,
                stream_move_log: None,
                stream_move_targeted: std::collections::HashSet::new(),
                stream_move_placed: HashMap::new(),
                stream_move_pending_remove: HashMap::new(),
                stream_move_first_parent: HashMap::new(),
                san_unwrap: None,
                selectedcontent_pop_fired: Vec::new(),
                selectedcontent_fallback: true,
            }),
        }
    }

    /// 刀k400：注入 sanitizer parse-time unwrap 目标（setHTML rwc 路由面专用）——
    /// pop 时命中目标的节点执行「子就地提升＋目标摘除」；R1 插入路由/非空记账在
    /// html5ever 树构建器 opts 面（[`TreeBuilderOpts::san_unwrap`]）。常规解析走
    /// [`Self::new`]（None 零成本）。
    pub fn with_san_unwrap(san_unwrap: SanUnwrapCfg) -> Self {
        let b = Self::new();
        b.inner.borrow_mut().san_unwrap = Some(san_unwrap);
        b
    }

    /// 刀k522（wptfyi-html）：关闭解析末 selectedcontent 回退面的构建器变体——
    /// 查询视图 re-parse 专用（语义与判据见
    /// [`parse_html_query_view`] 与 [`DomBuilderInner::selectedcontent_fallback`]）。
    /// 常规解析走 [`Self::new`]（回退面照常施用）。
    pub fn without_selectedcontent_fallback() -> Self {
        let b = Self::new();
        b.inner.borrow_mut().selectedcontent_fallback = false;
        b
    }

    /// k356（wptfyi-dom）：创建携带 token 序记账的构建器（流式 inert 底座 opt-in——
    /// 仅 [`parse_html_fragment_with_scripting_meta`] 消费，常规解析零成本）。
    pub fn with_token_tracking() -> Self {
        let b = Self::new();
        b.inner.borrow_mut().token_meta = Some(HashMap::new());
        b
    }

    /// k358（wptfyi-dom）：创建流式会话构建器——token 序记账＋pop 日志双开（
    /// [`HtmlStreamSession`](crate::stream_session::HtmlStreamSession) 底座；
    /// 常规解析零成本）。
    pub fn with_stream_tracking() -> Self {
        let b = Self::with_token_tracking();
        let mut inner = b.inner.borrow_mut();
        inner.stream_pop_log = Some(Vec::new());
        inner.stream_move_log = Some(Vec::new());
        drop(inner);
        b
    }

    /// k360（wptfyi-dom）：取走流式会话移动账并换入空账（同 [`Self::stream_take_pops`]
    /// 换入语义——置 None 会永久杀掉 sink 移动记账）。仅流式会话构建器有账。
    fn stream_take_moves(&self) -> Vec<StreamMoveEvent> {
        let mut inner = self.inner.borrow_mut();
        match inner.stream_move_log.take() {
            Some(log) => {
                inner.stream_move_log = Some(Vec::new());
                log
            }
            None => Vec::new(),
        }
    }

    /// k360：sink 落位点移动记账（`append`／`append_before_sibling` 的 AppendNode
    /// 臂共用——调用方已持 `inner` borrow_mut，本体直收内结构免二次借用）。三分：
    /// ①子有异父＝真移动（append_before_sibling 内建摘除或异常双插——记 M）；
    /// ②子无父且在待决摘除册＝AAR 摘除-落位对闭合（记 M、清册；首落位父不覆盖
    /// ——保留移动前原位）；③子无父且为 `reparent_children` 目标＝AAR 替换元素
    /// 延迟落位（记 M＋`np` 落位标记）；④其余＝创建首落位（仅记首落位父，零 op）。
    fn stream_move_note_placement(inner: &mut DomBuilderInner, parent: NodeId, child: NodeId) {
        let Some(_) = inner.stream_move_log.as_ref() else {
            return;
        };
        let cur_parent = inner.nodes.get(child).and_then(|n| n.parent);
        let ord = inner.token_ord;
        let is_targeted = inner.stream_move_targeted.contains(&child);
        let pending = inner.stream_move_pending_remove.remove(&child);
        let log = inner.stream_move_log.as_mut().unwrap();
        match cur_parent {
            Some(p) if p != parent => {
                log.push(StreamMoveEvent {
                    ord,
                    child,
                    new_parent: parent,
                });
            }
            _ => {
                if pending.is_some() {
                    log.push(StreamMoveEvent {
                        ord,
                        child,
                        new_parent: parent,
                    });
                } else if is_targeted {
                    log.push(StreamMoveEvent {
                        ord,
                        child,
                        new_parent: parent,
                    });
                    inner.stream_move_placed.insert(child, parent);
                } else {
                    inner.stream_move_first_parent.entry(child).or_insert(parent);
                }
            }
        }
    }

    /// k358（wptfyi-dom）：取走流式会话 pop 日志（开元素弹出序——元素完成点；
    /// 仅流式会话构建器有账，常规解析返空表）。取走后**换入空账**（Option
    /// 置 None 会永久杀掉 `pop` 回调记账——feed≥2 的 pop 与 close 期 EOF 弹栈
    /// pop 全丢，v5 探针 T2 popEof 空册实证）。
    pub fn stream_take_pops(&self) -> Vec<NodeId> {
        let mut inner = self.inner.borrow_mut();
        match inner.stream_pop_log.take() {
            Some(log) => {
                inner.stream_pop_log = Some(Vec::new());
                log
            }
            None => Vec::new(),
        }
    }

    /// k358（wptfyi-dom）：流式会话增量发射——自上次调用以来新建/变更的节点按
    /// 文档序发**扁平 op 流**（消费端＝shim part15 会话重放；条目字段与 k356
    /// deep JSON 元数据协议同形：`to`＝token 发序、`f`＝foster 落位目标 fid、
    /// `fid`＝自身身份（slotmap KeyData as_ffi——会话文档内唯一、删除槽不复用），
    /// 新增 `p`＝父 fid（0＝片段根，消费端走位次锚）、`ap`＝既有文本节点增量
    /// 尾段）。op 形：
    ///   `{"k":"E","tag":..,"attrs":[..],"to","fid","p","f"?,"ns"?}` 元素创建
    ///   `{"k":"T","v":..,"to","fid","p","f"?}`     文本创建（v＝当前全量 data）
    ///   `{"k":"T","fid","ap":..}`                  既有文本增量（跨 feed 追加段）
    ///   `{"k":"C","v":..,"to","fid","p","f"?}`     注释创建
    /// 顶层 payload：`{"ops":[...],"pop":[fid..]}`（pop＝本次发射窗口弹出的元素
    /// ——C6 style sheet 门消费）。`seen`/`text_len` 由调用方（会话）跨 feed 持有。
    /// OPTIMIZATION: 全树遍历 per feed——流式输入为测试小页量级，全量走查开销
    /// 可忽略；大流按 seen 表早退（已发子树仍须下钻探增量文本，无法剪枝）。
    pub fn stream_ops_json(
        &self,
        seen: &mut std::collections::HashSet<NodeId>,
        text_len: &mut HashMap<NodeId, usize>,
    ) -> String {
        // k360：移动账先排空（borrow_mut 窗口须早于下方共享 `inner` 借用；M op
        // 排空序与 ops 阵尾接序无关——walk op 先入阵后 M op 追加）。
        let moves = self.stream_take_moves();
        let inner = self.inner.borrow();
        let mut ops: Vec<String> = Vec::new();
        // 片段根＝文档首个元素子（new_for_fragment 建的合成 html 根；其子＝片段节点）。
        let frag_root = inner.nodes.get(inner.root).and_then(|n| {
            n.children
                .iter()
                .copied()
                .find(|&c| matches!(inner.nodes.get(c).map(|n| &n.kind), Some(NodeKind::Element(_))))
        });
        let Some(frag_root) = frag_root else {
            return "{\"ops\":[],\"pop\":[]}".to_string();
        };
        let pops = inner.stream_pop_log.as_deref().unwrap_or(&[]);
        let pop_json: Vec<String> = pops.iter().map(|n| n.as_ffi().to_string()).collect();
        stream_walk_children(
            &inner.nodes,
            &inner.template_contents_map,
            inner.token_meta.as_ref(),
            &inner.stream_move_first_parent,
            &inner.stream_move_placed,
            frag_root,
            frag_root,
            0,
            seen,
            text_len,
            &mut ops,
        );
        // k360：移动账 op 尾接（walk op 先入阵＝同 `to` 稳定排序时创建先于移动
        // ——sink 调用序内创建恒先于其后的移动；M op 按事件序追加保批内次序。
        // 片段根父写 0 哨兵，消费端落容器位）。
        for mv in moves {
            ops.push(format!(
                "{{\"k\":\"M\",\"fid\":{},\"p\":{},\"to\":{}}}",
                mv.child.as_ffi(),
                if mv.new_parent == frag_root {
                    0
                } else {
                    mv.new_parent.as_ffi()
                },
                mv.ord,
            ));
        }
        format!("{{\"ops\":[{}],\"pop\":[{}]}}", ops.join(","), pop_json.join(","))
    }

    /// 消费构建器，返回 Document。
    pub fn into_document(self) -> Document {
        let mut inner = self.inner.into_inner();
        // 刀k400：post-parse rwc 目标 splice（sanitizer parse-time 收尾——R1 路由
        // 面已在树构建期把路由子落位目标子树外（appropriate_place_for_insertion
        // foster 分支改道），此处把终树上残留的目标元素按源序原位换为其子并出树。
        // 挂解析完成点而非 sink.pop：html5ever 的 sink.pop 通知仅窄路径（显式
        // end tag 单臂＋EOF drain＋remove_from_stack），pop_until 族裸弹栈不通知
        // ——EOF 未闭合目标（tc87）与 pop_until 摘除路径（tc104 td 经
        // close_the_cell）pop 挂点结构性漏盖，终树 splice 全路径闭合。
        // template 目标走 contents 域（k362 同口径——内容子驻 contents，元素
        // childNodes 恒空）。
        // 上游 chrome/firefox/safari 该语料全绿（wptfyi-cache s=O）。
        // https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#sanitize-the-filtered-string
        if let Some(cfg) = inner.san_unwrap.as_ref() {
            san_splice_unwrap_targets(&mut inner.nodes, inner.root, cfg, &inner.template_contents_map);
        }
        // 直接搬移节点表与树结构（NodeId 一致，parent/children 保持有效）——
        // 旧实现逐节点 clone 重建双树（10k 节点 ≈ 峰值内存翻倍 + 每节点
        // QualName/attrs/文本 2 次深拷贝），是 parse_html 30-40% 的开销。
        let mut doc = Document::from_builder_parts(
            inner.nodes,
            inner.root,
            inner.template_contents_map,
            inner.form_owner_map,
            inner.is_value_map,
            // k434：SVG script 闭合标记侧表随树搬移（HashSet 去重收拢）。
            inner.svg_script_closed.into_iter().collect(),
        );

        doc.set_quirks_mode(inner.quirks_mode);
        if let Some(meta) = inner.token_meta {
            doc.set_token_meta(meta);
        }
        // s324/k510（selectedcontent 初始化）：解析末单遍重建 select 的 enabled
        // selectedcontent 后代内容快照——k510 起为 pop 钩面（TreeSink::pop 直调
        // [`selectedcontent::maybe_clone_on_option_pop`]）的回退面：pop 已结账的
        // select 逐个跳过（`selectedcontent_pop_fired` 账本，随 from_builder_parts
        // 部分搬移后 inner 仍持有）。判据与 spec 差异见 selectedcontent.rs 模块文档。
        // 刀k522：查询视图 re-parse 关闭（opt-out 见
        // [`DomBuilderInner::selectedcontent_fallback`]——AAA/瞬态序列化形态下
        // option 不在 select 子树，回退面清空 sc 使视图与活树相悖）。
        if inner.selectedcontent_fallback {
            selectedcontent::initialize_selects(&mut doc, &inner.selectedcontent_pop_fired);
        }
        // 检测 XHTML 文档（DOCTYPE public_id 含 "XHTML"），置位 content_is_xml 供
        // style-system matcher 按大小写敏感语义处理属性值选择器（CSS Selectors §6.3）。
        doc.detect_and_set_content_is_xml();
        doc
    }
}

impl Default for DomBuilder {
    fn default() -> Self {
        Self::new()
    }
}

// ── k358 流式会话增量发射（[`DomBuilder::stream_ops_json`] 底座）──────────

/// k356 同形 token 元数据后缀（`to`／`f`；`with_fid` 追加 `fid`）——字段语义与
/// 引擎侧 `deep_entry_json_unsafe_m` 逐字节一致（消费端 shim 元数据协议共享）。
fn stream_meta_suffix(meta: Option<&HashMap<NodeId, TokenMeta>>, nid: NodeId, with_fid: bool) -> String {
    let Some(m) = meta else { return String::new() };
    let Some(tm) = m.get(&nid) else { return String::new() };
    let mut s = format!(",\"to\":{}", tm.ord);
    if let Some(t) = tm.foster_target {
        s.push_str(&format!(",\"f\":{}", t.as_ffi()));
    }
    if with_fid {
        s.push_str(&format!(",\"fid\":{}", nid.as_ffi()));
    }
    s
}

/// 属性条目（`{"n":..,"v":..}` ＋外来 ns 三键 ans/al/ap）——引擎侧
/// `deep_attr_entry_json` 同形（qname 前缀拼接、HTML ns 归缺省不发）。
fn stream_attr_entry_json(a: &markup5ever::Attribute) -> String {
    let qname = match a.name.prefix.as_deref() {
        Some(p) if !p.is_empty() => format!("{}:{}", p, a.name.local.as_ref()),
        _ => a.name.local.to_string(),
    };
    let jstr = |s: &str| {
        format!(
            "\"{}\"",
            s.replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\n', "\\n")
                .replace('\r', "\\r")
                .replace('\t', "\\t")
                .replace('\u{8}', "\\b")
                .replace('\u{c}', "\\f")
        )
    };
    let mut out = format!("{{\"n\":{},\"v\":{}", jstr(&qname), jstr(&a.value));
    if !a.name.ns.is_empty() && &*a.name.ns != HTML_NAMESPACE {
        out.push_str(&format!(",\"ans\":{}", jstr(&a.name.ns)));
        out.push_str(&format!(",\"al\":{}", jstr(a.name.local.as_ref())));
        if let Some(p) = a.name.prefix.as_deref().filter(|p| !p.is_empty()) {
            out.push_str(&format!(",\"ap\":{}", jstr(p)));
        }
    }
    out.push('}');
    out
}

/// JSON 字符串字面量（控制字符转义）——与引擎侧 `json_str` 同形最小实现。
pub(crate) fn stream_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 前序走查（文档序）发增量 op 流。`parent`＝当前父节点、`parent_fid`＝其条目
/// 身份（片段根＝0）、`frag_root`＝片段根节点（0 哨兵映射）。元素首次见到发创建
/// op（attrs 快照——html5ever 解析器不在创建后改属性，快照即终态）；文本首次
/// 见到发全量创建、已见且增长发 `ap` 增量段；注释首见发创建。template contents
/// 子随宿主 op 流内联（p＝宿主 fid——批解析深 JSON 同形，contents 不再独立成树）。
/// k360：`first_parent` 在席（会话移动账域）时 E/T/C op 的 `p` 取**首落位父**
/// （被移动节点先落原位派发首轮连接反应，移动由 M op 重放；片段根父写 0 哨兵；
/// 未移动节点两值恒等零变化）；`move_placed` 命中（AAR 替换元素——落位由 M op
/// 承担）加 `"np":1` 旗（shim 创建不落位）。
#[allow(clippy::too_many_arguments)]
fn stream_walk_children(
    nodes: &slotmap::SlotMap<NodeId, NodeData>,
    tpl_map: &HashMap<NodeId, NodeId>,
    meta: Option<&HashMap<NodeId, TokenMeta>>,
    first_parent: &HashMap<NodeId, NodeId>,
    move_placed: &HashMap<NodeId, NodeId>,
    frag_root: NodeId,
    parent: NodeId,
    parent_fid: u64,
    seen: &mut std::collections::HashSet<NodeId>,
    text_len: &mut HashMap<NodeId, usize>,
    ops: &mut Vec<String>,
) {
    // 栈条目 (child, 结构真父, 父条目身份)——template contents 子的结构真父＝
    // contents fragment（首落位父记账形），条目身份仍＝宿主元素（p 内联契约）。
    let mut stack: Vec<(NodeId, NodeId, u64)> = nodes
        .get(parent)
        .map(|n| n.children.iter().rev().map(|&c| (c, parent, parent_fid)).collect())
        .unwrap_or_default();
    // 深度预算防病态嵌套（批解析 deep_entry_json 同章 4096/256 形——走查预算按
    // 节点数；超预算静默截断＝解析产物视图面既有语义）。
    let mut budget: usize = 65536;
    while let Some((id, struct_parent, p_fid)) = stack.pop() {
        if budget == 0 {
            break;
        }
        budget -= 1;
        let Some(node) = nodes.get(id) else { continue };
        let meta_suffix = |with_fid: bool| stream_meta_suffix(meta, id, with_fid);
        // k360：首落位父覆写（仅差异面——未移动节点取走查父；片段根写 0 哨兵；
        // contents fragment 子的首落位父＝contents fragment 本尊＝走查真父恒等）。
        let emit_p = match first_parent.get(&id).copied() {
            Some(fp) if fp != struct_parent => {
                if fp == frag_root {
                    0
                } else {
                    fp.as_ffi()
                }
            }
            _ => p_fid,
        };
        match &node.kind {
            NodeKind::Element(e) => {
                if seen.insert(id) {
                    let ns_field = if e.namespace() == HTML_NAMESPACE {
                        String::new()
                    } else {
                        format!(",\"ns\":{}", stream_json_str(e.namespace()))
                    };
                    let attrs: Vec<String> = e.attributes.iter().map(stream_attr_entry_json).collect();
                    let np_field = if move_placed.contains_key(&id) { ",\"np\":1" } else { "" };
                    ops.push(format!(
                        "{{\"k\":\"E\",\"tag\":{}{},\"attrs\":[{}],\"fid\":{},\"p\":{}{}{}}}",
                        stream_json_str(e.local_name()),
                        ns_field,
                        attrs.join(","),
                        id.as_ffi(),
                        emit_p,
                        np_field,
                        meta_suffix(true),
                    ));
                }
                // 子续走（栈序反转保文档序；子父 fid＝本元素）；template contents
                // 子随宿主内联（批解析深 JSON 同形，contents 不独立成树）。
                if let Some(nd) = nodes.get(id) {
                    for &c in nd.children.iter().rev() {
                        stack.push((c, id, id.as_ffi()));
                    }
                }
                if let Some(&tpl) = tpl_map.get(&id)
                    && nodes.get(tpl).is_some()
                {
                    for &c in nodes.get(tpl).unwrap().children.iter().rev() {
                        stack.push((c, tpl, id.as_ffi()));
                    }
                }
            }
            NodeKind::Text(t) => {
                let cur = t.content.len();
                if seen.insert(id) {
                    ops.push(format!(
                        "{{\"k\":\"T\",\"v\":{},\"fid\":{},\"p\":{}{}}}",
                        stream_json_str(&t.content),
                        id.as_ffi(),
                        emit_p,
                        meta_suffix(true),
                    ));
                    text_len.insert(id, cur);
                } else if let Some(prev) = text_len.get(&id)
                    && cur > *prev
                {
                    // ap op 带 to＝该文本节点首 token 序（排序位锚——同 feed 后
                    // 续创建 op 必落在其 token 之后，ap 先处理＝spec 序）。
                    ops.push(format!(
                        "{{\"k\":\"T\",\"fid\":{},\"ap\":{}{}}}",
                        id.as_ffi(),
                        stream_json_str(&t.content[*prev..]),
                        stream_meta_suffix(meta, id, false),
                    ));
                    text_len.insert(id, cur);
                }
            }
            NodeKind::Comment(c) if seen.insert(id) => {
                ops.push(format!(
                    "{{\"k\":\"C\",\"v\":{},\"fid\":{},\"p\":{}{}}}",
                    stream_json_str(&c.content),
                    id.as_ffi(),
                    emit_p,
                    meta_suffix(true),
                ));
            }
            _ => {}
        }
    }
}

// ── OwnedElemName ───────────────────────────────────────────────────

/// 拥有数据的元素名称包装器，用于解决 RefCell 借用生命周期问题。
#[derive(Debug, Clone)]
pub struct OwnedElemName {
    /// 命名空间。
    ns: markup5ever::Namespace,
    /// 本地名。
    local: markup5ever::LocalName,
}

impl ElemName for OwnedElemName {
    fn ns(&self) -> &markup5ever::Namespace {
        &self.ns
    }

    fn local_name(&self) -> &markup5ever::LocalName {
        &self.local
    }
}

impl TreeSink for DomBuilder {
    type Handle = NodeId;
    type Output = Document;
    type ElemName<'a>
        = OwnedElemName
    where
        Self: 'a;

    fn finish(self) -> Self::Output {
        self.into_document()
    }

    fn parse_error(&self, _msg: Cow<'static, str>) {
        // 解析错误：html5ever 自动进行错误恢复
    }

    // k358（wptfyi-dom）：流式会话 pop 落账（树构建器弹出开元素＝元素**完成**点
    // ——pop 日志仅 opt-in 会话构建器记录，常规解析零成本）。默认实现 no-op 同。
    // 刀k510（wptfyi-html）：option 出栈时刻结账 selectedcontent 克隆——spec
    // 「When an option element is popped off the stack of open elements of an HTML
    // parser or XML parser, the user agent must run maybe clone an option into
    // selectedcontent」（漏斗覆盖面见 selectedcontent.rs 模块文档时点段；非 option
    // 仅一次元素名匹配，零结构开销）。
    // https://html.spec.whatwg.org/multipage/form-elements.html#maybe-clone-an-option-into-a-selectedcontent
    fn pop(&self, node: &Self::Handle) {
        let mut inner = self.inner.borrow_mut();
        if let Some(log) = inner.stream_pop_log.as_mut() {
            log.push(*node);
        }
        if selectedcontent::is_html_option(&inner, *node) {
            selectedcontent::maybe_clone_on_option_pop(&mut inner, *node);
        }
    }

    fn get_document(&self) -> Self::Handle {
        self.inner.borrow().root
    }

    fn elem_name<'a>(&'a self, target: &'a Self::Handle) -> Self::ElemName<'a> {
        let inner = self.inner.borrow();
        match inner.nodes.get(*target) {
            Some(NodeData {
                kind: NodeKind::Element(elem),
                ..
            }) => OwnedElemName {
                ns: elem.name.ns.clone(),
                local: elem.name.local.clone(),
            },
            _ => OwnedElemName {
                ns: markup5ever::Namespace::from(""),
                local: markup5ever::LocalName::from(""),
            },
        }
    }

    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, _flags: ElementFlags) -> Self::Handle {
        let mut inner = self.inner.borrow_mut();
        // 刀㊽（sanitizer-api）：解析期 is-value 印记——HTML ns 元素首个裸 `is` 内容
        // 属性的值随元素入侧表（spec create-an-element-for-a-token 的 is 值取法：
        // token 属性表首个 `is`）。与内容属性生命期解耦：removeAttribute('is') 不清
        // is-value，序列化面重物化 `is="value"`（customized built-in「is value」
        // 语义；corpus sanitizer-custom-elements-is kept 套件「"is" is re-created
        // even after removing the attribute」）。attrs 移入 ElementData 前取值。
        // https://html.spec.whatwg.org/multipage/custom-elements.html#customized-built-in-element
        let is_value = if name.ns == *HTML_NAMESPACE {
            attrs
                .iter()
                .find(|a| a.name.prefix.is_none() && a.name.ns.is_empty() && &*a.name.local == "is")
                .map(|a| a.value.to_string())
        } else {
            None
        };
        let elem_data = crate::node::ElementData::new(name, attrs);
        let id = inner.nodes.insert(NodeData::new(NodeKind::Element(elem_data)));
        if let Some(v) = is_value {
            inner.is_value_map.insert(id, v);
        }
        // k356：token 序记账（opt-in）——create_element 回调＝start tag token 处理点。
        let inner = &mut *inner;
        if let Some(tm) = inner.token_meta.as_mut() {
            inner.token_ord += 1;
            tm.insert(
                id,
                TokenMeta {
                    ord: inner.token_ord,
                    fostered: false,
                    foster_target: None,
                },
            );
        }
        id
    }

    fn create_comment(&self, text: StrTendril) -> Self::Handle {
        let mut inner = self.inner.borrow_mut();
        let id = inner
            .nodes
            .insert(NodeData::new(NodeKind::Comment(CommentData::new(&text))));
        let inner = &mut *inner;
        if let Some(tm) = inner.token_meta.as_mut() {
            inner.token_ord += 1;
            tm.insert(
                id,
                TokenMeta {
                    ord: inner.token_ord,
                    fostered: false,
                    foster_target: None,
                },
            );
        }
        id
    }

    fn create_pi(&self, target: StrTendril, data: StrTendril) -> Self::Handle {
        let mut inner = self.inner.borrow_mut();
        let id = inner.nodes.insert(NodeData::new(NodeKind::ProcessingInstruction(
            ProcessingInstructionData {
                target: target.to_string(),
                data: data.to_string(),
            },
        )));
        let inner = &mut *inner;
        if let Some(tm) = inner.token_meta.as_mut() {
            inner.token_ord += 1;
            tm.insert(
                id,
                TokenMeta {
                    ord: inner.token_ord,
                    fostered: false,
                    foster_target: None,
                },
            );
        }
        id
    }

    fn append(&self, parent: &Self::Handle, child: NodeOrText<Self::Handle>) {
        let mut inner = self.inner.borrow_mut();
        match child {
            NodeOrText::AppendNode(node_id) => {
                // 检查是否需要合并相邻文本节点
                let should_merge = inner
                    .nodes
                    .get(*parent)
                    .and_then(|p| p.children.last().copied())
                    .map(|last| {
                        let is_new_text = matches!(inner.nodes.get(node_id).map(|n| &n.kind), Some(NodeKind::Text(_)));
                        let is_last_text = matches!(inner.nodes.get(last).map(|n| &n.kind), Some(NodeKind::Text(_)));
                        is_new_text && is_last_text
                    })
                    .unwrap_or(false);

                if should_merge {
                    let last_child = inner.nodes.get(*parent).unwrap().children.last().copied().unwrap();
                    let new_content = match inner.nodes.get(node_id).map(|n| n.kind.clone()) {
                        Some(NodeKind::Text(data)) => data.content,
                        _ => return,
                    };
                    if let Some(NodeKind::Text(data)) = inner.nodes.get_mut(last_child).map(|n| &mut n.kind) {
                        data.content.push_str(&new_content);
                    }
                    inner.nodes.remove(node_id);
                } else {
                    // k360：落位记账先于树变更（账读移动前父位——真移动判据）。
                    Self::stream_move_note_placement(&mut inner, *parent, node_id);
                    if let Some(child_data) = inner.nodes.get_mut(node_id) {
                        child_data.parent = Some(*parent);
                    }
                    if let Some(parent_data) = inner.nodes.get_mut(*parent) {
                        parent_data.children.push(node_id);
                    }
                }
            }
            NodeOrText::AppendText(text) => {
                // 检查是否需要合并到上一个文本节点
                let last_child = inner.nodes.get(*parent).and_then(|p| p.children.last().copied());

                let should_merge = last_child
                    .map(|last| matches!(inner.nodes.get(last).map(|n| &n.kind), Some(NodeKind::Text(_))))
                    .unwrap_or(false);

                if should_merge {
                    let last = last_child.unwrap();
                    if let Some(NodeKind::Text(data)) = inner.nodes.get_mut(last).map(|n| &mut n.kind) {
                        data.content.push_str(&text);
                    }
                } else {
                    let text_id = inner.nodes.insert(NodeData::new(NodeKind::Text(TextData::new(&text))));
                    // k356：character token 记账（opt-in）——新建文本节点＝文本 token。
                    let inner = &mut *inner;
                    if let Some(tm) = inner.token_meta.as_mut() {
                        inner.token_ord += 1;
                        tm.insert(
                            text_id,
                            TokenMeta {
                                ord: inner.token_ord,
                                fostered: false,
                                foster_target: None,
                            },
                        );
                    }
                    if let Some(child_data) = inner.nodes.get_mut(text_id) {
                        child_data.parent = Some(*parent);
                    }
                    if let Some(parent_data) = inner.nodes.get_mut(*parent) {
                        parent_data.children.push(text_id);
                    }
                }
            }
        }
    }

    fn append_based_on_parent_node(
        &self,
        element: &Self::Handle,
        prev_element: &Self::Handle,
        child: NodeOrText<Self::Handle>,
    ) {
        // k356（wptfyi-dom）：本回调＝html5ever 树构建器 foster parenting 唯一入口
        // （spec「appropriate place for inserting a node」foster 分支——last table
        // 有 parent → 其前位；无 parent → prev_element 位）。opt-in 记账： fostered
        // 旗标＋target（last table）落侧表；文本 token 在此就地建节点（append 臂
        // 建的文本拿不到 foster 上下文），随元素同形标 fostered。
        // https://html.spec.whatwg.org/multipage/parsing.html#appropriate-place-for-inserting-a-node
        let tracking = {
            let inner = self.inner.borrow();
            inner.token_meta.is_some()
        };
        let child = if tracking {
            match child {
                NodeOrText::AppendText(text) => {
                    let mut inner = self.inner.borrow_mut();
                    let inner = &mut *inner;
                    let ord = inner.token_ord + 1;
                    let text_id = inner.nodes.insert(NodeData::new(NodeKind::Text(TextData::new(&text))));
                    if let Some(tm) = inner.token_meta.as_mut() {
                        inner.token_ord = ord;
                        tm.insert(
                            text_id,
                            TokenMeta {
                                ord,
                                fostered: true,
                                foster_target: Some(*element),
                            },
                        );
                    }
                    NodeOrText::AppendNode(text_id)
                }
                NodeOrText::AppendNode(node_id) => {
                    let mut inner = self.inner.borrow_mut();
                    let inner = &mut *inner;
                    if let Some(tm) = inner.token_meta.as_mut()
                        && let Some(meta) = tm.get_mut(&node_id)
                    {
                        meta.fostered = true;
                        meta.foster_target = Some(*element);
                    }
                    NodeOrText::AppendNode(node_id)
                }
            }
        } else {
            child
        };
        let has_parent = {
            let inner = self.inner.borrow();
            inner.nodes.get(*element).and_then(|n| n.parent).is_some()
        };

        if has_parent {
            self.append_before_sibling(element, child);
        } else {
            self.append(prev_element, child);
        }
    }

    fn append_doctype_to_document(&self, name: StrTendril, public_id: StrTendril, system_id: StrTendril) {
        let mut inner = self.inner.borrow_mut();
        let root = inner.root;
        let doctype_id = inner
            .nodes
            .insert(NodeData::new(NodeKind::DocumentType(DocumentTypeData {
                name: name.to_string(),
                public_id: if public_id.is_empty() {
                    None
                } else {
                    Some(public_id.to_string())
                },
                system_id: if system_id.is_empty() {
                    None
                } else {
                    Some(system_id.to_string())
                },
            })));

        if let Some(dt_data) = inner.nodes.get_mut(doctype_id) {
            dt_data.parent = Some(root);
        }
        if let Some(root_data) = inner.nodes.get_mut(root) {
            root_data.children.push(doctype_id);
        }
    }

    fn get_template_contents(&self, target: &Self::Handle) -> Self::Handle {
        // WC-M2（web-components goal，spec the-template-element）：`<template>` 的内容
        // 解析进**独立 inert DocumentFragment**——不在文档树（template.children 恒空），
        // 对查询/序列化/克隆按 contents 语义走（Document::template_contents 访问 +
        // serializer template 分支）。fragment 惰性创建：html5ever 首次向 template 追加
        // 内容时调用本方法；同一 template 的多次调用须返回同一 fragment（树构建器在
        // template open 状态期间反复查询）。
        // https://html.spec.whatwg.org/multipage/scripting.html#the-template-element
        let mut inner = self.inner.borrow_mut();
        {
            let is_template = matches!(
                inner.nodes.get(*target),
                Some(NodeData {
                    kind: NodeKind::Element(elem),
                    ..
                }) if elem.local_name() == "template"
            );
            if !is_template {
                return *target;
            }
            if let Some(existing) = inner.template_contents_map.get(target) {
                return *existing;
            }
        }
        let frag = inner.nodes.insert(NodeData::new(NodeKind::DocumentFragment));
        if let Some(node_data) = inner.nodes.get_mut(frag) {
            node_data.parent = Some(*target);
        }
        inner.template_contents_map.insert(*target, frag);
        frag
    }

    fn same_node(&self, x: &Self::Handle, y: &Self::Handle) -> bool {
        x == y
    }

    fn set_quirks_mode(&self, mode: QuirksMode) {
        self.inner.borrow_mut().quirks_mode = mode;
    }

    fn append_before_sibling(&self, sibling: &Self::Handle, new_node: NodeOrText<Self::Handle>) {
        let mut inner = self.inner.borrow_mut();

        // 获取 sibling 的父节点
        let parent = inner.nodes.get(*sibling).and_then(|n| n.parent);

        let parent = match parent {
            Some(p) => p,
            None => return,
        };

        // 找到 sibling 在父节点子列表中的位置
        let sibling_idx = inner
            .nodes
            .get(parent)
            .and_then(|p| p.children.iter().position(|&id| id == *sibling));

        let sibling_idx = match sibling_idx {
            Some(idx) => idx,
            None => return,
        };

        match new_node {
            NodeOrText::AppendNode(node_id) => {
                // k360：落位记账先于树变更（本臂内建旧父摘除＝真移动面）。
                Self::stream_move_note_placement(&mut inner, parent, node_id);
                // 从旧父节点移除
                let old_parent = inner.nodes.get(node_id).and_then(|n| n.parent);
                if let Some(old_p) = old_parent
                    && let Some(old_pd) = inner.nodes.get_mut(old_p)
                {
                    old_pd.children.retain(|&id| id != node_id);
                }

                if let Some(child_data) = inner.nodes.get_mut(node_id) {
                    child_data.parent = Some(parent);
                }
                if let Some(parent_data) = inner.nodes.get_mut(parent) {
                    parent_data.children.insert(sibling_idx, node_id);
                }
            }
            NodeOrText::AppendText(text) => {
                // 如果 sibling 前面有文本节点，合并
                let should_merge = if sibling_idx > 0 {
                    let prev_id = inner.nodes.get(parent).unwrap().children[sibling_idx - 1];
                    matches!(inner.nodes.get(prev_id).map(|n| &n.kind), Some(NodeKind::Text(_)))
                } else {
                    false
                };

                if should_merge {
                    let prev_id = inner.nodes.get(parent).unwrap().children[sibling_idx - 1];
                    if let Some(NodeKind::Text(data)) = inner.nodes.get_mut(prev_id).map(|n| &mut n.kind) {
                        data.content.push_str(&text);
                    }
                } else {
                    let text_id = inner.nodes.insert(NodeData::new(NodeKind::Text(TextData::new(&text))));
                    if let Some(child_data) = inner.nodes.get_mut(text_id) {
                        child_data.parent = Some(parent);
                    }
                    if let Some(parent_data) = inner.nodes.get_mut(parent) {
                        parent_data.children.insert(sibling_idx, text_id);
                    }
                }
            }
        }
    }

    fn add_attrs_if_missing(&self, target: &Self::Handle, attrs: Vec<Attribute>) {
        // k434：SVG script 闭合哨兵拦截（`data-zw-svg-script-closed`，空 ns——
        // html5ever-local 树构建器两闭合时点上报）。落侧表不入内容属性＝JS 属性面/
        // 序列化零暴露。与下方 Element 分支互斥（哨兵不落 attributes）。
        if attrs
            .iter()
            .any(|a| a.name.ns.is_empty() && &*a.name.local == SVG_SCRIPT_CLOSED_SENTINEL)
        {
            let mut inner = self.inner.borrow_mut();
            if !inner.svg_script_closed.contains(target) {
                inner.svg_script_closed.push(*target);
            }
            return;
        }
        let mut inner = self.inner.borrow_mut();
        if let Some(NodeKind::Element(elem)) = inner.nodes.get_mut(*target).map(|n| &mut n.kind) {
            for attr in attrs {
                if !elem.has_attribute(&attr.name.local) {
                    let local = attr.name.local.clone();
                    elem.attributes.push(attr);
                    if &*local == "id" {
                        elem.id = elem
                            .attributes
                            .iter()
                            .find(|a| &*a.name.local == "id")
                            .map(|a| a.value.to_string());
                    } else if &*local == "class" {
                        elem.class_list = elem
                            .attributes
                            .iter()
                            .find(|a| &*a.name.local == "class")
                            .map(|a| crate::node::split_ascii_whitespace(&a.value))
                            .unwrap_or_default();
                    }
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &Self::Handle) {
        let mut inner = self.inner.borrow_mut();
        // k360：待决摘除记账（会话门——AAR 摘除-落位对的前半；无后续落位的摘除
        // 如 frameset 臂不入 M 账＝shim 保既有语义）。
        if inner.stream_move_log.is_some() {
            let ord = inner.token_ord;
            inner.stream_move_pending_remove.insert(*target, ord);
        }
        let parent = inner.nodes.get(*target).and_then(|n| n.parent);

        if let Some(parent) = parent
            && let Some(parent_data) = inner.nodes.get_mut(parent)
        {
            parent_data.children.retain(|&id| id != *target);
        }

        if let Some(target_data) = inner.nodes.get_mut(*target) {
            target_data.parent = None;
        }
    }

    /// R5004（html-syntax-compat M4 残差重归因）：MathML `annotation-xml` HTML
    /// integration point 判定——html5ever 把 encoding 属性的持有方委托给 sink
    ///（属性存储在宿主树，core 不查），trait 默认恒 false → `encoding=text/html`
    /// 的 annotation-xml 未按 integration point 处理（p 错误 breakout 出 math，
    /// WPT math-parse03 两断言根因）。spec：encoding 属性 ASCII case-insensitive
    /// 全值匹配 `text/html` / `application/xhtml+xml`。
    /// https://html.spec.whatwg.org/multipage/parsing.html#tree-construction
    fn is_mathml_annotation_xml_integration_point(&self, handle: &Self::Handle) -> bool {
        const MATHML_NS: &str = "http://www.w3.org/1998/Math/MathML";
        let inner = self.inner.borrow();
        match inner.nodes.get(*handle) {
            Some(NodeData {
                kind: NodeKind::Element(elem),
                ..
            }) if elem.name.ns == *MATHML_NS && elem.name.local == *"annotation-xml" => {
                elem.get_attribute("encoding").is_some_and(|v| {
                    let v = v.to_ascii_lowercase();
                    v == "text/html" || v == "application/xhtml+xml"
                })
            }
            _ => false,
        }
    }

    fn reparent_children(&self, node: &Self::Handle, new_parent: &Self::Handle) {
        let mut inner = self.inner.borrow_mut();

        let children: Vec<NodeId> = inner.nodes.get(*node).map(|n| n.children.clone()).unwrap_or_default();

        // k360：AAR 步 16 批搬移记账（逐子 M op——shim 真实 DOM 移动派发反应；
        // 目标父登记＝步 17 延迟落位判据）。
        if inner.stream_move_log.is_some() {
            let ord = inner.token_ord;
            inner.stream_move_targeted.insert(*new_parent);
            let log = inner.stream_move_log.as_mut().unwrap();
            for &child in &children {
                log.push(StreamMoveEvent {
                    ord,
                    child,
                    new_parent: *new_parent,
                });
            }
        }

        if let Some(node_data) = inner.nodes.get_mut(*node) {
            node_data.children.clear();
        }

        for child in children {
            if let Some(child_data) = inner.nodes.get_mut(child) {
                child_data.parent = Some(*new_parent);
            }
            if let Some(new_parent_data) = inner.nodes.get_mut(*new_parent) {
                new_parent_data.children.push(child);
            }
        }
    }

    /// HTML §13.2.6.1「create an element」step 21——form-associated 元素与 form
    /// 元素指针的解析期关联。html5ever 已完成全部指针约束检查（form-associated
    /// 元素集、指针非空、非 template 内容、listed 元素无 `form` 属性），这里只落
    /// 侧表供 [`Document::parse_form_owner`] 查询；指针本体的设/清（§13.2.4.4：
    /// form 起始标签设含 in-table foster-parenting 特例、`</form>` 看见时清）由
    /// html5ever `TreeBuilder.form_elem` 维护。`_nodes` 为插入位置目标（本侧表不
    /// 需要——关联对即 (target, form) 本体）。
    fn associate_with_form(
        &self,
        target: &Self::Handle,
        form: &Self::Handle,
        _nodes: (&Self::Handle, Option<&Self::Handle>),
    ) {
        self.inner.borrow_mut().form_owner_map.insert(*target, *form);
    }
}

/// 使用 DomBuilder 解析 HTML（推荐方式）。`declarative_shadows` = 声明式 shadow root
/// 物化开关（真实文档路径 true；视图路径 false——opt-in 语义见
/// [`parse_html_with_scripting_unmaterialized`]）。
fn parse_html_with_builder(html: &str, scripting_enabled: bool, declarative_shadows: bool) -> Document {
    parse_html_with_builder_impl(html, scripting_enabled, declarative_shadows, true)
}

/// 刀k522：解析管线本体（`sc_fallback`＝解析末 selectedcontent 回退面行使，
/// 语义与判据见 [`parse_html_query_view`]）。
fn parse_html_with_builder_impl(
    html: &str,
    scripting_enabled: bool,
    declarative_shadows: bool,
    sc_fallback: bool,
) -> Document {
    use html5ever::driver::ParseOpts;
    use tendril::TendrilSink;

    // R5314（XHTML 自闭合桥接）：非 void 自闭合起始标签预变换（机制与判据详见
    // [`xhtml_self_close`] 模块文档）。
    let expanded = expand_xhtml_self_closing(html);
    // s173（html5ever 0.29.1 声明式 shadow 解析缺陷绕道）：`shadowrootmode` 值
    // 首字母大写出其精确匹配集（机制与判据详见 [`declarative_shadow`] 模块文档）。
    let prepassed = declarative_shadow::restore_declarative_shadow_templates(expanded.as_ref());
    let html: &str = prepassed.as_ref();

    let encoding_label = sniff_meta_charset(html);
    let builder = if sc_fallback {
        DomBuilder::new()
    } else {
        DomBuilder::without_selectedcontent_fallback()
    };
    let mut opts = ParseOpts::default();
    // R5001 M3 片 a：scripting 旗标进树构造（html5ever TreeBuilderOpts.scripting_enabled
    // ——noscript 解析形态分流：enabled = raw text，disabled = markup）。
    opts.tree_builder.scripting_enabled = scripting_enabled;
    let parser = html5ever::parse_document(builder, opts);
    let mut doc = parser.one(html);
    // s168：声明式 Shadow DOM 重建——序列化面（serializer ShadowRoot 分支）以
    // `<template shadowrootmode>` 形态落盘，此处解析后还原为 ShadowRoot 节点，
    // drain 重序列化 → 视图重放回环闭合。spec 声明式 shadow DOM：
    // https://html.spec.whatwg.org/multipage/scripting.html#the-template-element
    if declarative_shadows {
        doc.materialize_declarative_shadow_roots();
        // s10k2 刀②续站点 v3：空 contents 声明式根**非消费**挂载——html5ever 惰性
        // contents 注册使空声明式 template 终不进物化消费臂（宿主 shadow root 缺失，
        // WPT scoped-registry-effective-global-registry 主病根）。物化臂之后补挂空根
        //（template 元素存活——消费型站点实测致查询可见模板清单回归，机制与证据见
        // [`Document::attach_empty_declarative_shadow_roots`] 文档）。
        // 域门 = scripting_enabled：惰性文档（createHTMLDocument/DOMParser/XHR
        // responseXML——无 browsing context）不物化声明式根（spec 同款域——
        // declarative-shadow-dom-opt-in 的 not-supported 群断言 template 保留 +
        // shadowRoot 缺席，字绑实测无门即 −4F）。
        // https://html.spec.whatwg.org/multipage/scripting.html#the-template-element
        if scripting_enabled {
            doc.attach_empty_declarative_shadow_roots();
        }
    }
    doc.set_encoding_label(encoding_label);
    doc.set_scripting_enabled(scripting_enabled);
    doc
}

/// R5003（html-syntax-compat P5 落地面）：文档字节 → 解码字符串——spec「encoding
/// sniffing」对 file:// 形态的近似（无 HTTP 头通道）：BOM 优先（spec「determine the
/// encoding」BOM 步），否则 `<meta charset>` 预扫描（[`sniff_meta_charset`]；meta
/// 标签结构为 ASCII，单/多字节编码对其 ASCII 透明，字节面 lossy 近似成立），缺省
/// UTF-8 lossy。供 runner reftest 文件载入链消费——`read_to_string` 对非 UTF-8
/// 文件恒 `Err`，windows-1251 等编码案此前被整案剔除出通道。
/// https://encoding.spec.whatwg.org/#decode-a-byte-stream
pub fn decode_document_bytes(bytes: &[u8]) -> String {
    if let Some((enc, _)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode(bytes).0.into_owned();
    }
    // 预扫描窗口取前 4096 字节：每字符至少 1 字节，lossy 后字符数 ≥ sniff 的
    // 1024 字符窗口，不漏首屏 meta。
    let prescan_window = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
    match sniff_meta_charset(&prescan_window).and_then(|label| encoding_rs::Encoding::for_label(label.as_bytes())) {
        Some(enc) => enc.decode(bytes).0.into_owned(),
        None => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// R5000 片 c（html-syntax-compat P5）：`<meta charset>` 预扫描——spec「encoding
/// sniffing → prescan a byte stream to determine its encoding」的字符串近似（runner
/// 以已解码字符串载入页面；BOM/HTTP 头优先级在载入链上游）。前 1024 字符内的 `<meta`：
/// charset 属性优先，否则 http-equiv=content-type 的 content 属性内 `charset=` 提取；
/// 首个产出编码的 meta 生效。属性收集引号语义（单/双引号/无引号）；「算法提取 meta
/// 元素编码」的**无闭引号 → failure**规则保留（quotes-in-meta 首个 meta
/// `content='charset="windows-1251'` 据此弃权，次个 meta 生效）。label 归一（名称）由
/// 消费方（engine 经 encoding_rs for_label→name）完成。
pub(crate) fn sniff_meta_charset(html: &str) -> Option<String> {
    let window: String = html.chars().take(1024).collect();
    let lower = window.to_ascii_lowercase();
    let mut search = 0usize;
    loop {
        // 注释跳过（spec prescan：`<!--` → 推进到 `-->` 后回到主循环）——注释内的
        // `<meta` 不参与嗅探（meta-commented-out 等 8 案毒化注释面）。未闭合注释
        // → 同 spec：扫描窗尽，返回 None。`<!` 非注释形态（DOCTYPE/谬误声明）无
        // `<meta` 字面，逐字符走自然跳过。
        let rel_meta = lower[search..].find("<meta");
        let rel_comment = lower[search..].find("<!--");
        if rel_comment.is_some_and(|rc| rel_meta.is_none_or(|rm| rc < rm)) {
            let rc = search + rel_comment.unwrap();
            search = rc + 4 + lower[rc + 4..].find("-->")? + 3;
            continue;
        }
        let rel = rel_meta?;
        let tag_start = search + rel + "<meta".len();
        let (attrs, tag_end) = collect_meta_attrs(&window, tag_start)?;
        // charset 属性优先（spec：有 charset 属性 → 提取）；label 不可识别 → spec
        // prescan 规则「返回 failure 则继续扫描」——不立返（序列化快照里 value 含
        // &quot; 等实体的形态经解码 + 失败规则落到后续 meta——quotes-in-meta 面）。
        if let Some((_, v)) = attrs.iter().find(|(n, _)| n == "charset")
            && let Some(label) = extract_charset_value(v)
            && encoding_rs::Encoding::for_label(label.as_bytes()).is_some()
        {
            return Some(label);
        }
        if let (Some((_, he)), Some((_, content))) = (
            attrs.iter().find(|(n, _)| n == "http-equiv"),
            attrs.iter().find(|(n, _)| n == "content"),
        ) && he.eq_ignore_ascii_case("content-type")
            && let Some(label) = extract_charset_from_content(content)
            && encoding_rs::Encoding::for_label(label.as_bytes()).is_some()
        {
            return Some(label);
        }
        search = tag_end;
    }
}

/// 收集 meta 标签属性至标签闭（'>'；引号内不截断）。返 (attr 列表, 标签闭后位置)。
/// 未找到标签闭（EOF）→ None（spec prescan 对截断 meta 同样放弃）。
fn collect_meta_attrs(s: &str, start: usize) -> Option<(Vec<(String, String)>, usize)> {
    let bytes = s.as_bytes();
    let mut i = start;
    let mut attrs: Vec<(String, String)> = Vec::new();
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'>' {
            return Some((attrs, i + 1));
        }
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // 属性名：读到 '=' / 空白 / '>'
        let name_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' && bytes[i] != b'>' {
            i += 1;
        }
        let name = s[name_start..i].to_ascii_lowercase();
        let mut value = String::new();
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let vstart = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                value = s[vstart..i].to_string();
                if i < bytes.len() {
                    i += 1; // 闭引号
                }
            } else {
                let vstart = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                value = s[vstart..i].to_string();
            }
        }
        if !name.is_empty() {
            attrs.push((name, decode_basic_entities(&value)));
        }
    }
    None
}

/// 属性值基础实体解码（序列化快照重解析面：`&quot;` `&amp;` `&lt;` `&gt;` `&apos;`
/// + 数字/十六进制字符引用——prescan 的引号语义须作用于解码后的真实值）。
fn decode_basic_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'&' {
            let start = i;
            while i < bytes.len() && bytes[i] != b'&' {
                i += 1;
            }
            out.push_str(&s[start..i]);
            continue;
        }
        let rest = &s[i + 1..];
        let decoded: Option<(char, usize)> = if let Some(semi) = rest.find(';') {
            let ent = &rest[..semi];
            let n = semi + 1;
            let mapped = match ent {
                "quot" => Some('"'),
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "apos" => Some('\''),
                _ => {
                    if let Some(hex) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
                        u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                    } else if let Some(dec) = ent.strip_prefix('#') {
                        dec.parse::<u32>().ok().and_then(char::from_u32)
                    } else {
                        None
                    }
                }
            };
            mapped.map(|c| (c, n))
        } else {
            None
        };
        match decoded {
            Some((c, n)) => {
                out.push(c);
                i += 1 + n;
            }
            None => {
                out.push('&');
                i += 1;
            }
        }
    }
    out
}

/// HTML5 命名字符引用表成员判定（`&name;` 形）——供 engine XML WF 前置校验在文档声明
/// HTML Living Standard §13.2 规定的 XHTML/MathML DTD PUBLIC ID 时查询（无该类 DOCTYPE
/// 的普通 XML 文档仍严格按 XML 1.0 WF 拒绝未声明命名实体）。
/// https://html.spec.whatwg.org/multipage/xhtml.html#parsing-xhtml-documents
/// https://html.spec.whatwg.org/multipage/named-characters.html#named-character-references
pub fn html5_named_entity_ref_known(name: &str) -> bool {
    let key = format!("{name};");
    matches!(
        markup5ever::data::NAMED_ENTITIES.get(key.as_str()),
        Some(&(cp1, cp2)) if cp1 != 0 || cp2 != 0
    )
}

/// spec「getting an attribute's value」+ charset 直接提取：原值 trim。
fn extract_charset_value(v: &str) -> Option<String> {
    let trimmed = v.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// spec「algorithm for extracting a character encoding from a Meta element」的 content
/// 属性分支——`charset=` 后可选引号包裹值，**无闭引号 → failure**（None）。
fn extract_charset_from_content(content: &str) -> Option<String> {
    const KEY: &str = "charset";
    let lower = content.to_ascii_lowercase();
    let mut search = 0usize;
    while let Some(rel) = lower[search..].find(KEY) {
        let mut pos = search + rel + KEY.len();
        let bytes = content.as_bytes();
        while pos < bytes.len() && (bytes[pos] as char).is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() || bytes[pos] != b'=' {
            // 非 charset= 形态——跳过本命中继续找。
            search = pos.max(search + 1);
            continue;
        }
        pos += 1;
        while pos < bytes.len() && (bytes[pos] as char).is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            return None;
        }
        let first = bytes[pos];
        if first == b'"' || first == b'\'' {
            let vstart = pos + 1;
            let mut end = vstart;
            while end < bytes.len() && bytes[end] != first {
                end += 1;
            }
            if end >= bytes.len() {
                return None; // 无闭引号 → failure（quotes-in-meta 面）
            }
            return Some(content[vstart..end].trim().to_string());
        }
        let vstart = pos;
        let mut end = vstart;
        while end < bytes.len() && !(bytes[end] as char).is_ascii_whitespace() && bytes[end] != b';' {
            end += 1;
        }
        let v = content[vstart..end].trim().to_string();
        return if v.is_empty() { None } else { Some(v) };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── 基础解析 ──

    /// 空文档应产生仅包含 document 根的树。
    #[test]
    fn test_parse_empty_html() {
        let doc = parse_html("");
        assert!(doc.root().is_valid());
        assert!(doc.node_count() >= 1, "空文档应有根节点");
    }

    /// HTML5 命名实体表成员判定：真名放行，前缀占位与表外名拒绝。
    #[test]
    fn test_html5_named_entity_ref_known() {
        assert!(html5_named_entity_ref_known("Aacute"));
        assert!(html5_named_entity_ref_known("nbsp"));
        assert!(html5_named_entity_ref_known("ThickSpace"));
        assert!(!html5_named_entity_ref_known("Aacu"));
        assert!(!html5_named_entity_ref_known("noSuchEntity"));
        assert!(!html5_named_entity_ref_known(""));
    }

    /// 最简文档：仅文本。
    #[test]
    fn test_parse_text_only() {
        let doc = parse_html("Hello");
        assert!(doc.node_count() > 1, "应有文本节点");
    }

    /// 完整 HTML5 文档。
    #[test]
    fn test_parse_full_html5_document() {
        let html = r#"<!DOCTYPE html><html><head><title>Test</title></head><body><h1>Hello</h1></body></html>"#;
        let doc = parse_html(html);
        assert!(doc.node_count() > 5, "完整文档应包含多个节点");
    }

    /// 纯空白输入。
    #[test]
    fn test_parse_whitespace_only() {
        let doc = parse_html("   \n\t  ");
        assert!(doc.root().is_valid());
    }

    // ── selectedcontent 解析期初始化（s324） ──

    /// 解析后 select 的 enabled selectedcontent 后代应克隆选中 option 子节点
    ///（无 `selected` 属性时 display size 1 回落首个非 disabled）。
    #[test]
    fn test_selectedcontent_parse_initial_clone_fallback() {
        let doc = parse_html(
            "<body><select><button><selectedcontent></selectedcontent></button>\
             <option>one</option><option>two</option></select></body>",
        );
        let mut sc = None;
        for id in doc.collect_descendants(doc.root()) {
            if matches!(
                doc.get(id),
                Some(NodeData { kind: NodeKind::Element(el), .. })
                    if el.local_name() == "selectedcontent"
            ) {
                sc = Some(id);
                break;
            }
        }
        let sc = sc.expect("selectedcontent 应存在");
        assert_eq!(
            doc.text_content(sc),
            Some("one".to_string()),
            "回落首个非 disabled option 内容"
        );
    }

    /// `selected` 属性 option 优后者胜；multiple 的 enabled selectedcontent **清空**
    /// （预置内容被清除——语料 mutations test6 末态判据，非 spec「null 不施」）。
    #[test]
    fn test_selectedcontent_parse_selected_attr_and_multiple() {
        let doc = parse_html(
            "<body><select><button><selectedcontent></selectedcontent></button>\
             <option>one</option><option selected>two</option><option selected>three</option>\
             </select><select multiple><button><selectedcontent id=m>legacy</selectedcontent>\
             </button><option>x</option></select></body>",
        );
        let mut sc = None;
        let mut sc_m = None;
        for id in doc.collect_descendants(doc.root()) {
            if let Some(NodeData {
                kind: NodeKind::Element(el),
                ..
            }) = doc.get(id)
                && el.local_name() == "selectedcontent"
            {
                match el.get_attribute_str("id") {
                    Some("m") => sc_m = Some(id),
                    _ => sc = Some(id),
                }
            }
        }
        let sc = sc.expect("selectedcontent 应存在");
        assert_eq!(doc.text_content(sc), Some("three".to_string()), "selected 属性后者胜");
        let sc_m = sc_m.expect("multiple select 的 selectedcontent 应存在");
        assert_eq!(doc.text_content(sc_m), Some(String::new()), "multiple 预置内容被清空");
    }

    // ── 元素和属性 ──

    /// 带属性的元素。
    #[test]
    fn test_parse_element_with_attributes() {
        let doc = parse_html(r#"<div id="main" class="container" data-value="123">Content</div>"#);
        assert!(doc.node_count() > 1);
    }

    /// 嵌套元素。
    #[test]
    fn test_parse_nested_elements() {
        let html = "<div><p><span>Deep</span></p></div>";
        let doc = parse_html(html);
        assert!(doc.node_count() > 3, "嵌套元素应产生多个节点");
    }

    /// 自闭合 void 元素。
    #[test]
    fn test_parse_void_elements() {
        let html = "<div><br><img src='test.png'><input type='text'></div>";
        let doc = parse_html(html);
        assert!(doc.node_count() > 2, "void 元素应被正确解析");
    }

    /// 多 class 属性。
    #[test]
    fn test_parse_multiple_classes() {
        let doc = parse_html(r#"<div class="a b c"></div>"#);
        assert!(doc.node_count() > 0);
    }

    // ── 错误恢复 ──

    /// 未闭合标签：html5ever 自动恢复。
    #[test]
    fn test_parse_unclosed_tags() {
        let html = "<div><p>text<span>more";
        let doc = parse_html(html);
        // html5ever 自动闭合标签
        assert!(doc.node_count() > 2, "未闭合标签应被自动恢复");
    }

    /// 错误嵌套标签。
    #[test]
    fn test_parse_misnested_tags() {
        let html = "<b><i>bold italic</b></i>";
        let doc = parse_html(html);
        // html5ever 处理错误嵌套
        assert!(doc.node_count() > 1, "错误嵌套应被恢复");
    }

    /// 重复属性。
    #[test]
    fn test_parse_duplicate_attributes() {
        let html = r#"<div class="a" class="b">text</div>"#;
        let doc = parse_html(html);
        assert!(doc.node_count() > 0, "重复属性不应导致解析失败");
    }

    /// 仅关闭标签无开始标签。
    #[test]
    fn test_parse_closing_tag_without_open() {
        let html = "</div></p>text";
        let doc = parse_html(html);
        assert!(doc.root().is_valid());
    }

    // ── 特殊内容 ──

    /// HTML 实体。
    #[test]
    fn test_parse_html_entities() {
        let html = "<p>&amp; &lt; &gt; &quot; &#x2603;</p>";
        let doc = parse_html(html);
        assert!(doc.node_count() > 0, "实体应被正确解析");
    }

    /// 注释。
    #[test]
    fn test_parse_comment() {
        let html = "<div><!-- this is a comment -->text</div>";
        let doc = parse_html(html);
        assert!(doc.node_count() > 1, "注释应被保留在 DOM 中");
    }

    /// script 标签内容。
    #[test]
    fn test_parse_script_content() {
        let html = r#"<script>var x = 1 < 2; if (a && b) {}</script>"#;
        let doc = parse_html(html);
        assert!(doc.node_count() > 0, "script 内容应被正确处理");
    }

    /// style 标签内容。
    #[test]
    fn test_parse_style_content() {
        let html = "<style>body { color: red; }</style>";
        let doc = parse_html(html);
        assert!(doc.node_count() > 0, "style 内容应被正确处理");
    }

    /// DOCTYPE 声明。
    #[test]
    fn test_parse_doctype() {
        let html = "<!DOCTYPE html><html><body>ok</body></html>";
        let doc = parse_html(html);
        assert!(doc.node_count() > 2);
    }

    // ── 文档结构 ──

    /// 无 html/body 标签时自动补全。
    #[test]
    fn test_parse_auto_body() {
        let doc = parse_html("<p>paragraph</p>");
        assert!(doc.node_count() > 1, "html5ever 应自动添加 html/body");
    }

    /// head 中的 link/meta。
    #[test]
    fn test_parse_head_elements() {
        let html = r#"<head><meta charset="utf-8"><link rel="stylesheet" href="style.css"><title>T</title></head>"#;
        let doc = parse_html(html);
        assert!(doc.node_count() > 3);
    }

    /// 多层嵌套（10 层）。
    #[test]
    fn test_parse_deeply_nested() {
        let html = "<div>".repeat(10) + "text" + &"</div>".repeat(10);
        let doc = parse_html(&html);
        assert!(doc.node_count() > 10, "深层嵌套应被正确解析");
    }

    /// Unicode 文本。
    #[test]
    fn test_parse_unicode_text() {
        let html = "<p>你好世界 🌍 こんにちは 안녕하세요</p>";
        let doc = parse_html(html);
        assert!(doc.node_count() > 0, "Unicode 文本应被正确解析");
    }

    /// 大文档（1000 个段落）。
    #[test]
    fn test_parse_large_document() {
        let paragraphs: Vec<String> = (0..1000).map(|i| format!("<p>Paragraph {i}</p>")).collect();
        let html = format!("<html><body>{}</body></html>", paragraphs.join(""));
        let doc = parse_html(&html);
        assert!(doc.node_count() > 1000, "大文档应被正确解析");
    }

    // ── TreeSink 实现的覆盖率测试 ──

    use markup5ever::interface::TreeSink;
    use markup5ever::{LocalName, Namespace, QualName};
    use tendril::StrTendril;

    /// 测试 append 方法：NodeOrText::AppendNode 且需要合并相邻文本节点
    #[test]
    fn test_append_merge_adjacent_text_nodes() {
        let builder = DomBuilder::new();
        let root = builder.get_document();

        // 创建文本节点并添加到根
        let text1_id = builder
            .inner
            .borrow_mut()
            .nodes
            .insert(NodeData::new(NodeKind::Text(TextData::new("Hello"))));
        if let Some(child_data) = builder.inner.borrow_mut().nodes.get_mut(text1_id) {
            child_data.parent = Some(root);
        }
        if let Some(root_data) = builder.inner.borrow_mut().nodes.get_mut(root) {
            root_data.children.push(text1_id);
        }

        // 创建另一个文本节点
        let text2_id = builder
            .inner
            .borrow_mut()
            .nodes
            .insert(NodeData::new(NodeKind::Text(TextData::new(" World"))));

        // 添加相邻文本节点，应该自动合并
        builder.append(&root, markup5ever::interface::NodeOrText::AppendNode(text2_id));

        // 验证合并后的内容
        let inner = builder.inner.borrow();
        let root_data = inner.nodes.get(root).unwrap();
        assert_eq!(root_data.children.len(), 1, "应该只有一个合并后的文本节点");
        if let NodeKind::Text(data) = &inner.nodes.get(root_data.children[0]).unwrap().kind {
            assert_eq!(data.content, "Hello World", "文本节点应该被合并");
        }
    }

    /// 测试 append 方法：NodeOrText::AppendText 且需要合并到上一个文本节点
    #[test]
    fn test_append_text_merge_with_existing_text() {
        let builder = DomBuilder::new();
        let root = builder.get_document();

        // 创建文本节点
        let text_id = builder
            .inner
            .borrow_mut()
            .nodes
            .insert(NodeData::new(NodeKind::Text(TextData::new("Hello"))));
        if let Some(child_data) = builder.inner.borrow_mut().nodes.get_mut(text_id) {
            child_data.parent = Some(root);
        }
        if let Some(root_data) = builder.inner.borrow_mut().nodes.get_mut(root) {
            root_data.children.push(text_id);
        }

        // 添加新的文本内容，应该合并到现有文本节点
        builder.append(
            &root,
            markup5ever::interface::NodeOrText::AppendText(StrTendril::from(" World")),
        );

        // 验证合并
        let inner = builder.inner.borrow();
        let root_data = inner.nodes.get(root).unwrap();
        assert_eq!(root_data.children.len(), 1, "应该只有一个合并后的文本节点");
        if let NodeKind::Text(data) = &inner.nodes.get(root_data.children[0]).unwrap().kind {
            assert_eq!(data.content, "Hello World", "文本应该被合并");
        }
    }

    /// 测试 append 方法：NodeOrText::AppendText 不合并（前一个不是文本节点）
    #[test]
    fn test_append_text_no_merge_after_element() {
        let builder = DomBuilder::new();
        let root = builder.get_document();

        // 创建元素节点
        let elem_id = builder.create_element(
            QualName::new(None, Namespace::from(""), LocalName::from("div")),
            vec![],
            Default::default(),
        );
        if let Some(child_data) = builder.inner.borrow_mut().nodes.get_mut(elem_id) {
            child_data.parent = Some(root);
        }
        if let Some(root_data) = builder.inner.borrow_mut().nodes.get_mut(root) {
            root_data.children.push(elem_id);
        }

        // 添加文本（前面是元素，不应合并）
        builder.append(
            &root,
            markup5ever::interface::NodeOrText::AppendText(StrTendril::from("text")),
        );

        let inner = builder.inner.borrow();
        let root_data = inner.nodes.get(root).unwrap();
        assert_eq!(root_data.children.len(), 2, "应该有两个子节点");
    }

    /// 测试 append_before_sibling：从旧父节点移除子节点
    #[test]
    fn test_append_before_sibling_remove_from_old_parent() {
        let builder = DomBuilder::new();
        let root = builder.get_document();

        // 创建父节点和子节点
        let parent_id =
            builder
                .inner
                .borrow_mut()
                .nodes
                .insert(NodeData::new(NodeKind::Element(crate::node::ElementData::new(
                    QualName::new(None, Namespace::from(""), LocalName::from("div")),
                    vec![],
                ))));

        let child_id = builder
            .inner
            .borrow_mut()
            .nodes
            .insert(NodeData::new(NodeKind::Text(TextData::new("text"))));

        // 设置父子关系
        if let Some(child_data) = builder.inner.borrow_mut().nodes.get_mut(child_id) {
            child_data.parent = Some(parent_id);
        }
        if let Some(parent_data) = builder.inner.borrow_mut().nodes.get_mut(parent_id) {
            parent_data.children.push(child_id);
        }

        // 创建 sibling 并添加到根
        let sibling_id = builder
            .inner
            .borrow_mut()
            .nodes
            .insert(NodeData::new(NodeKind::Text(TextData::new("sibling"))));
        if let Some(sibling_data) = builder.inner.borrow_mut().nodes.get_mut(sibling_id) {
            sibling_data.parent = Some(root);
        }
        if let Some(root_data) = builder.inner.borrow_mut().nodes.get_mut(root) {
            root_data.children.push(sibling_id);
        }

        // 插入子节点到 sibling 之前
        builder.append_before_sibling(&sibling_id, markup5ever::interface::NodeOrText::AppendNode(child_id));

        // 验证
        let inner = builder.inner.borrow();
        let parent_data = inner.nodes.get(parent_id).unwrap();
        assert!(!parent_data.children.contains(&child_id), "子节点已从原父节点移除");

        let root_data = inner.nodes.get(root).unwrap();
        assert_eq!(root_data.children.len(), 2);
        assert_eq!(root_data.children[0], child_id, "子节点应在 sibling 之前");
    }

    /// 测试 append_before_sibling：文本合并到 sibling 前面的节点
    #[test]
    fn test_append_before_sibling_text_merge() {
        let builder = DomBuilder::new();
        let root = builder.get_document();

        // 前一个文本节点
        let prev_text_id = builder
            .inner
            .borrow_mut()
            .nodes
            .insert(NodeData::new(NodeKind::Text(TextData::new("Previous"))));
        if let Some(c) = builder.inner.borrow_mut().nodes.get_mut(prev_text_id) {
            c.parent = Some(root);
        }
        builder
            .inner
            .borrow_mut()
            .nodes
            .get_mut(root)
            .unwrap()
            .children
            .push(prev_text_id);

        // sibling
        let sibling_id =
            builder
                .inner
                .borrow_mut()
                .nodes
                .insert(NodeData::new(NodeKind::Element(crate::node::ElementData::new(
                    QualName::new(None, Namespace::from(""), LocalName::from("span")),
                    vec![],
                ))));
        if let Some(c) = builder.inner.borrow_mut().nodes.get_mut(sibling_id) {
            c.parent = Some(root);
        }
        builder
            .inner
            .borrow_mut()
            .nodes
            .get_mut(root)
            .unwrap()
            .children
            .push(sibling_id);

        // 在 sibling 前添加文本，应该合并到 prev_text
        builder.append_before_sibling(
            &sibling_id,
            markup5ever::interface::NodeOrText::AppendText(StrTendril::from(" More")),
        );

        let inner = builder.inner.borrow();
        let root_data = inner.nodes.get(root).unwrap();
        assert_eq!(root_data.children.len(), 2, "应该只有两个子节点");
        if let NodeKind::Text(data) = &inner.nodes.get(root_data.children[0]).unwrap().kind {
            assert_eq!(data.content, "Previous More", "文本应该被合并");
        }
    }

    /// 测试 append_before_sibling：sibling 没有父节点（早期返回）
    #[test]
    fn test_append_before_sibling_no_parent() {
        let builder = DomBuilder::new();
        let sibling_id = builder
            .inner
            .borrow_mut()
            .nodes
            .insert(NodeData::new(NodeKind::Text(TextData::new("orphan"))));

        let node_id = builder
            .inner
            .borrow_mut()
            .nodes
            .insert(NodeData::new(NodeKind::Text(TextData::new("new"))));

        // 不应该 panic
        builder.append_before_sibling(&sibling_id, markup5ever::interface::NodeOrText::AppendNode(node_id));

        let inner = builder.inner.borrow();
        assert_eq!(inner.nodes.get(sibling_id).unwrap().parent, None);
    }

    /// 测试 append_before_sibling：文本不合并（前面不是文本节点）
    #[test]
    fn test_append_before_sibling_text_no_merge() {
        let builder = DomBuilder::new();
        let root = builder.get_document();

        // 前一个是元素节点
        let elem_id = builder.create_element(
            QualName::new(None, Namespace::from(""), LocalName::from("div")),
            vec![],
            Default::default(),
        );
        if let Some(c) = builder.inner.borrow_mut().nodes.get_mut(elem_id) {
            c.parent = Some(root);
        }
        builder
            .inner
            .borrow_mut()
            .nodes
            .get_mut(root)
            .unwrap()
            .children
            .push(elem_id);

        // sibling
        let sibling_id = builder
            .inner
            .borrow_mut()
            .nodes
            .insert(NodeData::new(NodeKind::Text(TextData::new("sibling"))));
        if let Some(c) = builder.inner.borrow_mut().nodes.get_mut(sibling_id) {
            c.parent = Some(root);
        }
        builder
            .inner
            .borrow_mut()
            .nodes
            .get_mut(root)
            .unwrap()
            .children
            .push(sibling_id);

        // 在 sibling 前添加文本（前面是元素，不应合并）
        builder.append_before_sibling(
            &sibling_id,
            markup5ever::interface::NodeOrText::AppendText(StrTendril::from("text")),
        );

        let inner = builder.inner.borrow();
        let root_data = inner.nodes.get(root).unwrap();
        assert_eq!(root_data.children.len(), 3, "应该有三个子节点");
    }

    /// 测试 reparent_children：移动所有子节点到新父节点
    #[test]
    fn test_reparent_children() {
        let builder = DomBuilder::new();
        let _root = builder.get_document();

        let old_parent_id =
            builder
                .inner
                .borrow_mut()
                .nodes
                .insert(NodeData::new(NodeKind::Element(crate::node::ElementData::new(
                    QualName::new(None, Namespace::from(""), LocalName::from("div")),
                    vec![],
                ))));

        let new_parent_id =
            builder
                .inner
                .borrow_mut()
                .nodes
                .insert(NodeData::new(NodeKind::Element(crate::node::ElementData::new(
                    QualName::new(None, Namespace::from(""), LocalName::from("span")),
                    vec![],
                ))));

        let child1 = builder
            .inner
            .borrow_mut()
            .nodes
            .insert(NodeData::new(NodeKind::Text(TextData::new("Child 1"))));
        let child2 = builder
            .inner
            .borrow_mut()
            .nodes
            .insert(NodeData::new(NodeKind::Text(TextData::new("Child 2"))));

        for &child_id in &[child1, child2] {
            if let Some(c) = builder.inner.borrow_mut().nodes.get_mut(child_id) {
                c.parent = Some(old_parent_id);
            }
            builder
                .inner
                .borrow_mut()
                .nodes
                .get_mut(old_parent_id)
                .unwrap()
                .children
                .push(child_id);
        }

        builder.reparent_children(&old_parent_id, &new_parent_id);

        let inner = builder.inner.borrow();
        assert_eq!(inner.nodes.get(old_parent_id).unwrap().children.len(), 0);
        assert_eq!(inner.nodes.get(new_parent_id).unwrap().children.len(), 2);
        assert_eq!(inner.nodes.get(child1).unwrap().parent, Some(new_parent_id));
    }

    /// 测试 remove_from_parent：移除节点
    #[test]
    fn test_remove_from_parent() {
        let builder = DomBuilder::new();
        let _root = builder.get_document();

        let parent_id =
            builder
                .inner
                .borrow_mut()
                .nodes
                .insert(NodeData::new(NodeKind::Element(crate::node::ElementData::new(
                    QualName::new(None, Namespace::from(""), LocalName::from("div")),
                    vec![],
                ))));
        let child_id = builder
            .inner
            .borrow_mut()
            .nodes
            .insert(NodeData::new(NodeKind::Text(TextData::new("text"))));

        if let Some(c) = builder.inner.borrow_mut().nodes.get_mut(child_id) {
            c.parent = Some(parent_id);
        }
        builder
            .inner
            .borrow_mut()
            .nodes
            .get_mut(parent_id)
            .unwrap()
            .children
            .push(child_id);

        builder.remove_from_parent(&child_id);

        let inner = builder.inner.borrow();
        assert!(!inner.nodes.get(parent_id).unwrap().children.contains(&child_id));
        assert_eq!(inner.nodes.get(child_id).unwrap().parent, None);
    }

    /// 测试 remove_from_parent：没有父节点的节点
    #[test]
    fn test_remove_from_parent_no_parent() {
        let builder = DomBuilder::new();
        let child_id = builder
            .inner
            .borrow_mut()
            .nodes
            .insert(NodeData::new(NodeKind::Text(TextData::new("orphan"))));

        builder.remove_from_parent(&child_id);

        let inner = builder.inner.borrow();
        assert!(inner.nodes.contains_key(child_id));
        assert_eq!(inner.nodes.get(child_id).unwrap().parent, None);
    }

    /// 测试 add_attrs_if_missing：添加新属性（包括 id 和 class）
    #[test]
    fn test_add_attrs_if_missing_new_attributes() {
        let builder = DomBuilder::new();

        let elem_id = builder.create_element(
            QualName::new(None, Namespace::from(""), LocalName::from("div")),
            vec![markup5ever::interface::Attribute {
                name: QualName::new(None, Namespace::from(""), LocalName::from("existing")),
                value: StrTendril::from("value"),
            }],
            Default::default(),
        );

        let new_attrs = vec![
            markup5ever::interface::Attribute {
                name: QualName::new(None, Namespace::from(""), LocalName::from("id")),
                value: StrTendril::from("test-id"),
            },
            markup5ever::interface::Attribute {
                name: QualName::new(None, Namespace::from(""), LocalName::from("class")),
                value: StrTendril::from("container active"),
            },
            markup5ever::interface::Attribute {
                name: QualName::new(None, Namespace::from(""), LocalName::from("data-custom")),
                value: StrTendril::from("custom-value"),
            },
        ];
        builder.add_attrs_if_missing(&elem_id, new_attrs);

        if let Some(NodeKind::Element(elem)) = builder.inner.borrow().nodes.get(elem_id).map(|n| &n.kind) {
            assert!(elem.has_attribute("id"));
            assert!(elem.has_attribute("class"));
            assert_eq!(elem.id, Some("test-id".to_string()));
            assert_eq!(elem.class_list, vec!["container", "active"]);
        }
    }

    /// 测试 add_attrs_if_missing：重复属性不被添加
    #[test]
    fn test_add_attrs_if_missing_duplicate() {
        let builder = DomBuilder::new();

        let elem_id = builder.create_element(
            QualName::new(None, Namespace::from(""), LocalName::from("div")),
            vec![markup5ever::interface::Attribute {
                name: QualName::new(None, Namespace::from(""), LocalName::from("class")),
                value: StrTendril::from("original"),
            }],
            Default::default(),
        );

        builder.add_attrs_if_missing(
            &elem_id,
            vec![markup5ever::interface::Attribute {
                name: QualName::new(None, Namespace::from(""), LocalName::from("class")),
                value: StrTendril::from("duplicate"),
            }],
        );

        if let Some(NodeKind::Element(elem)) = builder.inner.borrow().nodes.get(elem_id).map(|n| &n.kind) {
            assert_eq!(elem.class_list, vec!["original"], "class 应保持原值");
        }
    }

    /// 测试 elem_name：非元素节点返回空名称
    #[test]
    fn test_elem_name_non_element() {
        let builder = DomBuilder::new();
        let root = builder.get_document();

        let name = builder.elem_name(&root);
        assert_eq!(name.local_name(), "");
    }

    /// 测试 create_pi：创建处理指令节点
    #[test]
    fn test_create_processing_instruction() {
        let builder = DomBuilder::new();
        let pi_id = builder.create_pi(
            StrTendril::from("xml-stylesheet"),
            StrTendril::from("href=\"style.css\""),
        );

        let inner = builder.inner.borrow();
        if let NodeKind::ProcessingInstruction(pi) = &inner.nodes.get(pi_id).unwrap().kind {
            assert_eq!(pi.target, "xml-stylesheet");
            assert_eq!(pi.data, "href=\"style.css\"");
        } else {
            panic!("应该是 ProcessingInstruction 节点");
        }
    }

    /// 测试 append_based_on_parent_node：有父节点时调用 append_before_sibling
    #[test]
    fn test_append_based_on_parent_node_with_parent() {
        let builder = DomBuilder::new();
        let root = builder.get_document();

        // 创建带父节点的元素
        let elem_id =
            builder
                .inner
                .borrow_mut()
                .nodes
                .insert(NodeData::new(NodeKind::Element(crate::node::ElementData::new(
                    QualName::new(None, Namespace::from(""), LocalName::from("div")),
                    vec![],
                ))));
        if let Some(c) = builder.inner.borrow_mut().nodes.get_mut(elem_id) {
            c.parent = Some(root);
        }
        builder
            .inner
            .borrow_mut()
            .nodes
            .get_mut(root)
            .unwrap()
            .children
            .push(elem_id);

        // 调用 append_based_on_parent_node（有父节点 → append_before_sibling）
        let text_id = builder
            .inner
            .borrow_mut()
            .nodes
            .insert(NodeData::new(NodeKind::Text(TextData::new("new"))));

        builder.append_based_on_parent_node(
            &elem_id,
            &elem_id, // prev_element（未使用）
            markup5ever::interface::NodeOrText::AppendNode(text_id),
        );

        let inner = builder.inner.borrow();
        let root_data = inner.nodes.get(root).unwrap();
        // text_id 应该插入到 elem_id 之前
        assert!(root_data.children.contains(&text_id));
    }

    /// 测试 append_based_on_parent_node：没有父节点时调用 append
    #[test]
    fn test_append_based_on_parent_node_without_parent() {
        let builder = DomBuilder::new();
        let _root = builder.get_document();

        // 创建没有父节点的元素
        let elem_id =
            builder
                .inner
                .borrow_mut()
                .nodes
                .insert(NodeData::new(NodeKind::Element(crate::node::ElementData::new(
                    QualName::new(None, Namespace::from(""), LocalName::from("div")),
                    vec![],
                ))));

        // 调用 append_based_on_parent_node（无父节点 → append）
        builder.append_based_on_parent_node(
            &elem_id,
            &elem_id,
            markup5ever::interface::NodeOrText::AppendText(StrTendril::from("text")),
        );

        let inner = builder.inner.borrow();
        let elem_data = inner.nodes.get(elem_id).unwrap();
        assert_eq!(elem_data.children.len(), 1, "文本应该被添加到元素中");
    }

    /// 测试 set_quirks_mode
    #[test]
    fn test_set_quirks_mode() {
        let builder = DomBuilder::new();
        builder.set_quirks_mode(QuirksMode::Quirks);
        assert_eq!(builder.inner.borrow().quirks_mode, QuirksMode::Quirks);
    }

    /// 测试 get_template_contents：返回目标节点自身
    #[test]
    fn test_get_template_contents() {
        let builder = DomBuilder::new();
        let root = builder.get_document();
        let contents = builder.get_template_contents(&root);
        assert_eq!(contents, root);
    }

    /// 测试 same_node
    #[test]
    fn test_same_node() {
        let builder = DomBuilder::new();
        let root = builder.get_document();
        assert!(builder.same_node(&root, &root));

        let other = builder
            .inner
            .borrow_mut()
            .nodes
            .insert(NodeData::new(NodeKind::Text(TextData::new("x"))));
        assert!(!builder.same_node(&root, &other));
    }

    /// 测试 parse_error（确保不 panic）
    #[test]
    fn test_parse_error() {
        let builder = DomBuilder::new();
        builder.parse_error(std::borrow::Cow::Borrowed("test error"));
    }

    /// 测试 DomBuilder::default
    #[test]
    fn test_dom_builder_default() {
        let builder = DomBuilder::default();
        let root = builder.get_document();
        assert!(root.is_valid());
    }

    /// 测试 into_document：验证各种节点类型的转换
    #[test]
    fn test_into_document_converts_all_node_types() {
        let doc = parse_html(
            r#"<?xml-stylesheet href="style.css"?><!DOCTYPE html><html><body><!-- comment --><div id="test" class="a b">text</div></body></html>"#,
        );
        assert!(doc.node_count() > 5);
        // 验证文档不为空，各类节点已被转换
        assert!(doc.query_selector(doc.root(), "div").is_some());
    }

    /// 测试 into_document：空构建器
    #[test]
    fn test_into_document_empty_builder() {
        let builder = DomBuilder::new();
        let doc = builder.into_document();
        assert!(doc.root().is_valid());
        assert!(doc.node_count() >= 1);
    }

    /// 测试 DOCTYPE 带 public_id 和 system_id
    #[test]
    fn test_parse_doctype_with_ids() {
        let html = r#"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Strict//EN" "http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd"><html><body>ok</body></html>"#;
        let doc = parse_html(html);
        assert!(doc.node_count() > 2);
    }

    /// 测试复杂的错误恢复：多层未闭合标签
    #[test]
    fn test_parse_complex_error_recovery() {
        let html = "<div><p><span><a href='#'>link</div>";
        let doc = parse_html(html);
        assert!(doc.node_count() > 3, "多层未闭合标签应被自动恢复");
    }

    /// 测试表格自动修复
    #[test]
    fn test_parse_table_auto_fix() {
        let html = "<table><tr><td>cell1<td>cell2</table>";
        let doc = parse_html(html);
        assert!(doc.node_count() > 3);
    }

    /// 测试 adoption agency algorithm（嵌套格式化元素）
    #[test]
    fn test_parse_adoption_agent() {
        // 经典的 adoption agency 场景
        let html = "<b><i></b></i>";
        let doc = parse_html(html);
        assert!(doc.node_count() > 1);
    }

    /// 测试 template 元素
    #[test]
    fn test_parse_template_element() {
        let html = "<template><div>shadow content</div></template>";
        let doc = parse_html(html);
        assert!(doc.node_count() > 0);
    }

    /// 测试 svg 命名空间元素
    #[test]
    fn test_parse_svg_namespace() {
        let html = r#"<svg width="100" height="100"><rect x="10" y="10" width="80" height="80"/></svg>"#;
        let doc = parse_html(html);
        assert!(doc.node_count() > 0);
    }

    /// 测试大量连续文本节点合并
    #[test]
    fn test_parse_consecutive_text_merge() {
        // html5ever 会把连续文本合并成 AppendText 调用
        let html = "<div>a&b<c>d</div>";
        let doc = parse_html(html);
        assert!(doc.node_count() > 0);
    }
}

#[cfg(test)]
mod cdata_fragment_tests {
    use super::*;

    #[test]
    fn translate_cdata_sections_escapes_and_terminates() {
        assert_eq!(translate_cdata_sections("x<![CDATA[y]]>"), "xy");
        assert_eq!(translate_cdata_sections("a<![CDATA[b<c&d]]>e"), "ab&lt;c&amp;de");
        // 首个 ]]> 终止（spec cdata-section-state）——后续 ]]> 为字面文本。
        assert_eq!(translate_cdata_sections("<![CDATA[a]]>]]>"), "a]]>");
        // 未终止（EOF）——内容照转义。
        assert_eq!(translate_cdata_sections("<![CDATA[tail"), "tail");
        // 多段。
        assert_eq!(translate_cdata_sections("<![CDATA[a]]><![CDATA[b]]>"), "ab");
        // 无 CDATA 原样。
        assert_eq!(
            translate_cdata_sections("plain <!-- comment -->"),
            "plain <!-- comment -->"
        );
    }

    #[test]
    fn sniff_meta_charset_prescan() {
        // charset 属性优先于 content 属性（meta-inhead-insertion-mode）。
        assert_eq!(
            sniff_meta_charset(
                r#"<meta http-equiv="Content-Type" content="text/html; charset=koi8-r" charset="iso-8859-15">"#,
            ),
            Some("iso-8859-15".to_string())
        );
        // content 属性 charset 提取 + 无闭引号 → failure（quotes-in-meta 首个 meta 弃权）。
        assert_eq!(
            sniff_meta_charset(
                "<meta http-equiv=\"Content-Type\" content='charset=\"windows-1251'>\n<meta charset=windows-1250>"
            ),
            Some("windows-1250".to_string())
        );
        // 无引号值。
        assert_eq!(sniff_meta_charset("<meta charset=utf-8>"), Some("utf-8".to_string()));
        // 序列化快照形态：content 值含 &quot; 实体——解码后无闭引号 → failure → 次个
        // meta 生效（quotes-in-meta 经 dom_html 序列化串的实际形态）。
        assert_eq!(
            sniff_meta_charset(
                "<meta http-equiv=\"Content-Type\" content='charset=&quot;windows-1251'>\n<meta charset=\"windows-1250\">"
            ),
            Some("windows-1250".to_string())
        );
        // 不可识别 label → 继续扫描（spec prescan failure 规则）。
        assert_eq!(
            sniff_meta_charset("<meta charset=nonexistent-enc><meta charset=koi8-r>"),
            Some("koi8-r".to_string())
        );
        // 无 meta → None。
        assert_eq!(sniff_meta_charset("<html><body>x</body></html>"), None);
        // 1024 字符窗外不扫。
        let far = format!("<html>{}<meta charset=koi8-r>", "x".repeat(2000));
        assert_eq!(sniff_meta_charset(&far), None);
        // 1024 窗内生效。
        let near = format!("<html>{}<meta charset=koi8-r>", "x".repeat(500));
        assert_eq!(sniff_meta_charset(&near), Some("koi8-r".to_string()));
        // 注释内 meta 不参与嗅探（meta-commented-out 毒化注释面）——注释后真 meta 生效。
        assert_eq!(
            sniff_meta_charset("<!--<meta charset=\"ISO-8859-8\">--><meta charset=\"ISO-8859-5\">"),
            Some("ISO-8859-5".to_string())
        );
        // 仅注释 meta → None（缺省 UTF-8 面成立的前提）。
        assert_eq!(sniff_meta_charset("<!--<meta charset=\"ISO-8859-8\">-->"), None);
        // 未闭合注释 → 扫描窗尽返回 None。
        assert_eq!(sniff_meta_charset("<!--<meta charset=koi8-r>"), None);
        // 先真 meta 后注释——首个产出编码的 meta 生效，注释不回扫。
        assert_eq!(
            sniff_meta_charset("<meta charset=koi8-r><!--<meta charset=ISO-8859-8>-->"),
            Some("koi8-r".to_string())
        );
        // raw-text 元素内 meta 同样命中——spec prescan 是字节级扫描、不跟踪
        // tokenizer raw-text 态（charset/in-script・in-style・in-title 等
        // mismatch 案的语义依据：嗅探生效 → 乱码 → 与 UTF-8 ref 像素不同）。
        assert_eq!(
            sniff_meta_charset("<head><script><meta charset=\"windows-1251\"></script>"),
            Some("windows-1251".to_string())
        );
    }

    #[test]
    fn decode_document_bytes_sniffing() {
        // BOM 优先于 meta（spec determine the encoding 步骤序）。
        let bom_utf8 = b"\xEF\xBB\xBF<meta charset=\"windows-1251\"><p>x";
        assert_eq!(decode_document_bytes(bom_utf8), "<meta charset=\"windows-1251\"><p>x");
        // 非 UTF-8 字节 + meta 嗅探 → 按声明解码（此前 read_to_string 恒 Err 的案面）。
        let cp1251 = b"<html><head><meta charset=\"windows-1251\"></head><body><p>\xC6\xE0\xE2\xE0\xEB";
        assert_eq!(
            decode_document_bytes(cp1251),
            encoding_rs::WINDOWS_1251.decode(cp1251).0.into_owned()
        );
        // raw-text 内 meta 嗅探生效（in-script 案形态——文件本体是合法 UTF-8，
        // 但声明 windows-1251 → 字节按 windows-1251 解码产生不同于 ref 的乱码）。
        let in_script = b"<!DOCTYPE html>\n<head><script><meta charset=\"windows-1251\"></script></head>";
        assert_eq!(
            decode_document_bytes(in_script),
            encoding_rs::WINDOWS_1251.decode(in_script).0.into_owned()
        );
        // 无 meta 非 UTF-8 → 缺省 UTF-8 lossy。
        assert_eq!(decode_document_bytes(b"<p>\xFF"), "<p>\u{FFFD}");
        // 合法 UTF-8 无 meta → 原文。
        assert_eq!(decode_document_bytes("<p>ж</p>".as_bytes()), "<p>ж</p>");
    }

    #[test]
    fn parse_html_sets_encoding_label() {
        let doc = parse_html("<meta charset=windows-1250><body>x</body>");
        assert_eq!(doc.encoding_label(), Some("windows-1250"));
        let plain = parse_html("<html><body>x</body></html>");
        assert_eq!(plain.encoding_label(), None);
    }

    #[test]
    fn foreign_context_cdata_is_character_data() {
        // WPT html/syntax/parsing/cdata-in-integration-point-fragment：MathML/SVG
        // context 下 CDATA 应为 character data（textContent "xy"），HTML context 下
        // 保持 bogus comment（吞掉）。
        let mi = parse_html_fragment("x<![CDATA[y]]>", "http://www.w3.org/1998/Math/MathML", "mi", false);
        assert_eq!(mi.text_content(mi.root()), Some("xy".to_string()));
        let path = parse_html_fragment("x<![CDATA[y]]>", "http://www.w3.org/2000/svg", "path", false);
        assert_eq!(path.text_content(path.root()), Some("xy".to_string()));
        let body = parse_html_fragment("x<![CDATA[y]]>", "http://www.w3.org/1999/xhtml", "body", false);
        assert_eq!(body.text_content(body.root()), Some("x".to_string()));
    }
}

#[cfg(test)]
mod declarative_materialize_contents_tests {
    use super::*;

    /// M3 清单 1（attachment/basic 勘根）：声明式模板落在**外层普通 template 的
    /// contents 内**——[`crate::document::Document::materialize_declarative_shadow_roots`]
    /// 候选枚举须下探 template contents（spec：contents 片段内的声明式模板解析期
    /// 即 attach；`collect_by_tag_name` 只走 children 边不可达，枚举盲区）。
    /// https://html.spec.whatwg.org/multipage/scripting.html#the-template-element
    #[test]
    fn materializes_declarative_template_inside_template_contents() {
        let doc = parse_html_with_scripting(
            "<template><div><template shadowrootmode=open><span>s</span></template></div></template>",
            true,
        );
        // 外层普通 template 保留（非声明式，无 attach 面）。
        let outer = doc.query_selector(doc.root(), "template").expect("外层 template 保留");
        // contents 内 div 宿主已 attach open 根。
        let kids = doc.template_contents_children(outer);
        assert_eq!(kids.len(), 1, "contents 顶层应为 div 宿主");
        let root = doc.shadow_root(kids[0]).expect("contents 内宿主已 attach");
        assert!(matches!(
            doc.get_shadow_root_mode(root),
            Some(crate::ShadowRootMode::Open)
        ));
        // 内层声明式 template 已消费（span 直挂 shadow 树）。
        let span = doc.query_selector_shadow(root, "span").expect("span 入 shadow 树");
        assert!(doc.get(span).is_some());
    }

    /// 嵌套声明式（外层 contents 内再嵌声明式）——快照枚举按序物化：外层消费把
    /// 内层 template 随 contents 移入 shadow 树，内层仍在快照内、按新父级 attach
    /// （与 spec 解析期 attach 等价终态）。
    #[test]
    fn nested_declarative_templates_materialize_through_contents() {
        let doc = parse_html_with_scripting(
            "<div><template shadowrootmode=open><section><template shadowrootmode=closed><b>x</b></template></section></template></div>",
            true,
        );
        let host = doc.query_selector(doc.root(), "div").expect("div 宿主");
        let root = doc.shadow_root(host).expect("外层 open 根");
        let section = doc
            .query_selector_shadow(root, "section")
            .expect("section 入 shadow 树");
        let inner_root = doc.shadow_root(section).expect("内层 closed 根（嵌套族）");
        assert!(matches!(
            doc.get_shadow_root_mode(inner_root),
            Some(crate::ShadowRootMode::Closed)
        ));
    }

    /// 跳过路径的 s173 值还原覆盖 contents 内层——不可物化模板（宿主非法）以
    /// 普通元素存活，`shadowrootmode` 须还原源码小写形态（getAttribute 观测面）。
    #[test]
    fn skipped_contents_template_restores_lowercase_value() {
        let doc = parse_html_with_scripting(
            "<template><ul><template shadowrootmode=open><span>s</span></template></ul></template>",
            true,
        );
        let outer = doc.query_selector(doc.root(), "template").expect("外层 template 保留");
        let kids = doc.template_contents_children(outer);
        assert_eq!(kids.len(), 1, "contents 顶层应为 ul");
        // ul ∉ valid shadow host 名单 → 内层 template 保留普通形态 + 值还原。
        let tpl = doc.child_nodes(kids[0]);
        assert_eq!(tpl.len(), 1, "ul 内声明式 template 保留");
        assert_eq!(
            doc.get_attribute(tpl[0], "shadowrootmode").as_deref(),
            Some("open"),
            "s173 预变换值还原（Open → open）"
        );
        assert!(doc.shadow_root(kids[0]).is_none(), "ul 非 valid 宿主不 attach");
    }

    // ── k360 流式会话移动账（AAR MV op）──

    use crate::stream_session::HtmlStreamSession;

    /// 会话 op 流 M op 提取（`"k":"M","fid":X,"p":Y,"to":Z` 三元组序表）。
    fn mv_ops(text: &str) -> Vec<(String, String, String)> {
        let mut out = Vec::new();
        let mut rest = text;
        while let Some(i) = rest.find("\"k\":\"M\",\"fid\":") {
            let seg = &rest[i + "\"k\":\"M\",\"fid\":".len()..];
            let num = |s: &str| -> String { s.chars().take_while(|c| c.is_ascii_digit()).collect() };
            let fid = num(seg);
            let after_fid = &seg[fid.len()..];
            let p = after_fid.strip_prefix(",\"p\":").map(num).unwrap_or_default();
            let after_p = &after_fid[p.len() + ",\"p\":".len()..];
            let to = after_p.strip_prefix(",\"to\":").map(num).unwrap_or_default();
            out.push((fid, p, to));
            rest = &rest[i + 1..];
        }
        out
    }

    /// E op fid 提取（首个 `"k":"E","tag":<tag>` 的 `"fid":N`）。
    fn e_fid(tag: &str, text: &str) -> Option<String> {
        let marker = format!("\"k\":\"E\",\"tag\":\"{tag}\",");
        let i = text.find(&marker)?;
        let rest = &text[i + marker.len()..];
        let j = rest.find("\"fid\":")?;
        Some(
            rest[j + "\"fid\":".len()..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect(),
        )
    }

    /// k359 D 组钉面：misnested `<b><div><my-ce></b></div>` 单写 AAR——op 流须
    /// 补发移动账三条 M op（div→片段根、my-ce→替换 b、替换 b→div），替换 b 走
    /// `np` 延迟落位旗（落位由第三条 M 承担——壳早落位会对其移入子树提前派发
    /// 连接反应），被移动子 E op `p`＝首落位父（my-ce 落 div 非终树位替换 b）。
    /// 反应序预期（shim 真实 DOM 移动派发）：constructed, connected, disconnected,
    /// connected, disconnected, connected。
    #[test]
    fn stream_session_aar_moves_emit_mv_ops() {
        let mut s = HtmlStreamSession::create("http://www.w3.org/1999/xhtml", "body", false, false);
        let pay = s.feed("<b><div><my-ce>text</my-ce></b></div>");
        let tail = s.close();
        assert_eq!(pay.matches("\"k\":\"M\"").count(), 3, "AAR 三次搬移须落 M 账: {pay}");
        assert_eq!(pay.matches("\"np\":1").count(), 1, "AAR 替换元素须唯一 np 旗: {pay}");
        assert!(!tail.contains("\"k\":\"M\""), "移动账单次发射（feed 排空）: {tail}");
        let b_fid = e_fid("b", &pay).expect("原 b E op 在案");
        let div_fid = e_fid("div", &pay).expect("div E op 在案");
        let myce_fid = e_fid("my-ce", &pay).expect("my-ce E op 在案");
        let mv = mv_ops(&pay);
        assert_eq!(
            mv[0],
            (div_fid.clone(), "0".into(), mv[0].2.clone()),
            "首 M＝div→片段根: {pay}"
        );
        assert_eq!(
            mv[1],
            (myce_fid.clone(), mv[1].1.clone(), mv[1].2.clone()),
            "次 M 子＝my-ce: {pay}"
        );
        let newb_fid = mv[1].1.clone();
        assert_ne!(newb_fid, b_fid, "替换 b 须为新节点: {pay}");
        assert_eq!(
            mv[2],
            (newb_fid.clone(), div_fid.clone(), mv[2].2.clone()),
            "末 M＝替换 b→div: {pay}"
        );
        // np 旗与替换 b 同 op；my-ce E op p＝首落位父 div。
        let np_i = pay.find("\"np\":1").expect("np 旗在案");
        assert!(
            pay[..np_i]
                .rfind(&format!("\"k\":\"E\",\"tag\":\"b\",\"attrs\":[],\"fid\":{newb_fid}"))
                .is_some(),
            "np 旗挂替换 b E op: {pay}"
        );
        let myce_op_i = pay
            .find(&format!(
                "\"k\":\"E\",\"tag\":\"my-ce\",\"attrs\":[],\"fid\":{myce_fid}"
            ))
            .expect("my-ce E op");
        assert!(
            pay[myce_op_i..].starts_with(&format!(
                "\"k\":\"E\",\"tag\":\"my-ce\",\"attrs\":[],\"fid\":{myce_fid},\"p\":{div_fid}"
            )),
            "my-ce E op p＝首落位父 div: {pay}"
        );
        // to 序：首 M（div→根）先于替换 b E op（同 token 内创建递增后移动取旧值
        // ——M0.to < newb.to；替换后两 M 与 newb 同 to＝sink 调用序保序）。
        let m0_to: u64 = mv[0].2.parse().expect("to 数值");
        let op_start = pay[..np_i].rfind("{\"k\":\"E\"").expect("np op 起点");
        let op_end = pay[np_i..].find('}').map(|i| np_i + i).expect("np op 终点");
        let op_seg = &pay[op_start..op_end];
        let newb_to: u64 = op_seg
            .find("\"to\":")
            .map(|i| {
                op_seg[i + 5..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse()
                    .expect("to 数值")
            })
            .expect("替换 b to 在案");
        assert!(m0_to < newb_to, "M0 先于替换 b 创建序: {pay}");
    }

    /// k360 钉面：两写 AAR（chunk 界跨 AAR）——移动账随第二写 payload 补发，
    /// 首写 payload 零 M（`</b>` 未至树形未变）。
    #[test]
    fn stream_session_aar_moves_two_chunk() {
        let mut s = HtmlStreamSession::create("http://www.w3.org/1999/xhtml", "body", false, false);
        let p1 = s.feed("<b><div><my-ce>text</my-ce>");
        assert_eq!(p1.matches("\"k\":\"M\"").count(), 0, "AAR 未触发首写零 M: {p1}");
        let p2 = s.feed("</b></div>");
        let _tail = s.close();
        assert_eq!(p2.matches("\"k\":\"M\"").count(), 3, "次写补发三条 M: {p2}");
        assert_eq!(p2.matches("\"np\":1").count(), 1, "替换 b np 旗随次写: {p2}");
    }
}
