//! Node 基类原生绑定——拆自 mod.rs（RFC §3.2 子模块化 stage 4a，本轮 R3119）。
//!
//! DOM Node 基类面（spec DOM Standard `Node`）：nodeType / nodeName / nodeValue(+setter) /
//! textContent(+setter) / childNodes / parentNode / firstChild / lastChild / nextSibling /
//! previousSibling / hasChildNodes / appendChild / insertBefore / removeChild / replaceChild /
//! cloneNode / contains。Element 特有面（tagName / id / className / getAttribute* / children /
//! querySelector(-All) / innerHTML / outerHTML）仍在 mod.rs（待 element.rs，下一切片 stage 4b）。
//!
//! 可见性：注册于 Element 模板的 getter/invoke 为 `pub(super)`（mod.rs `install_dom_bindings`
//! 注册经 `node::` 调）；`node_name` / `node_value` / `node_relation_getter` / `set_native_element`
//! 为本模块私有助手。读 `super::read_node_id` / `super::node_id_from_value` /
//! `super::get_or_create_native_element` / `super::local_value_to_string`（mod.rs 私有共享——
//! Rust 规则：私有项对后代模块可见）+ `super::gc::{with_dom, with_dom_mut}`。

use v8;

use zero_dom::{Document, DomError, NodeId, NodeKind};

use super::gc::{with_dom, with_dom_mut};
use super::{
    get_or_create_native_element, local_value_to_string, local_value_to_string_null_as_empty, node_id_from_value,
    read_node_id, string_arg,
};

// ── accessor getter（ZST fn；状态经 gc.rs 线程局部）─────────────────

/// `nodeType` getter：读 internal slot[0] NodeId → `Document::node_type` → `v8::Integer`。
///
/// stale（节点移除）或无 NodeId → 留 undefined（spec detached 行为）。
pub(super) fn native_node_type_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    // with_dom 返 Option<Option<u8>>（外层=无 DOM 源，内层=节点无 node_type）。
    let nt: Option<u8> = with_dom(|d| d.node_type(id)).flatten();
    if let Some(nt) = nt {
        rv.set(v8::Integer::new(scope, i32::from(nt)).into());
    }
}

/// Native nodes retain their document when detached from the tree.
pub(super) fn native_owner_document_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let Some(id) = read_node_id(scope, &args.holder()) else {
        return;
    };
    let in_live_document = with_dom(|doc| {
        let ancestor = doc.owner_document(id)?;
        let node_type = doc.node_type(id)?;
        Some(node_type != 9 && (ancestor == doc.root() || doc.node_type(ancestor) != Some(9)))
    })
    .flatten();
    if in_live_document == Some(true) {
        if let Some(doc) = super::document::native_document_object(scope) {
            rv.set(doc.into());
        }
    } else if in_live_document == Some(false) {
        rv.set(v8::null(scope).into());
    }
}

/// `nodeName` getter：spec `dom-node-nodename`——Element=tagName（HTML 大写），
/// 其他节点类型为固定串（#text/#comment/#document/#document-fragment）。
///
/// native 对象经 `get_element_by_id` 创建，均为 Element，故主路径 nodeName==tagName；
/// 非 Element 分支为 spec 合规防御（PI/DocumentType 的 target/name 近似，元素主导）。
pub(super) fn native_node_name_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let nm: Option<String> = with_dom(|d| node_name(d, id)).flatten();
    let Some(nm) = nm else {
        return;
    };
    if let Some(s) = v8::String::new(scope, &nm) {
        rv.set(s.into());
    }
}

/// Rust 侧 nodeName 计算（spec `dom-node-nodename`）。Element == tagName（HTML-uppercased
/// local name，HTML 命名空间大写 / SVG·MathML 原样——见 [`zero_dom::node::ElementData::tag_name`]）。
fn node_name(doc: &Document, id: NodeId) -> Option<String> {
    let n = doc.get(id)?;
    Some(match &n.kind {
        NodeKind::Element(e) => e.tag_name(),
        NodeKind::Text(_) => "#text".into(),
        NodeKind::Comment(_) => "#comment".into(),
        NodeKind::Document(_) => "#document".into(),
        NodeKind::DocumentFragment | NodeKind::ShadowRoot(_) => "#document-fragment".into(),
        // spec `dom-processinginstruction-target`：PI.nodeName == target（同 .target）。
        NodeKind::ProcessingInstruction(p) => p.target.clone(),
        NodeKind::DocumentType(_) => "#document-type".into(),
    })
}

/// `textContent` getter（spec `dom-node-textcontent`）：子树文本拼接（`Document::text_content`，
/// 递归收集后代 Text 节点 data）。空子树 → `""`。
pub(super) fn native_text_content_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let text = with_dom(|d| d.text_content(id)).flatten().unwrap_or_default();
    if let Some(s) = v8::String::new(scope, &text) {
        rv.set(s.into());
    }
}

/// `textContent` setter（spec `dom-node-textcontent`）：值 ToString 后**清空全部子节点**，
/// 非空则追加单 Text 节点（`create_text_node` + `append_child`）。空串 → 仅清空（不添空 Text 节点）。
/// **null → 空串**（spec `LegacyNullToEmptyString`：`el.textContent=null` 清子，非写 "null" 文本）。
pub(super) fn native_text_content_setter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    value: v8::Local<v8::Value>,
    args: v8::PropertyCallbackArguments,
    _rv: v8::ReturnValue<()>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let val = local_value_to_string_null_as_empty(scope, value);
    with_dom_mut(|d| {
        // 移除全部子节点（先收集 NodeId 避免边遍历边改）。
        let children = d.child_nodes(id);
        for c in children {
            let _ = d.remove_child(id, c);
        }
        // 非空 → 追加文本节点。
        if !val.is_empty() {
            let text_id = d.create_text_node(&val);
            let _ = d.append_child(id, text_id);
        }
    });
}

/// `childNodes` getter（spec `dom-node-childnodes`）：**全部子节点**（含文本/注释）→ V8 Array of
/// native 对象（文档序）。区别于 [`super::native_children_getter`]（仅元素）——文本/注释节点经同一模板
/// 包后 nodeType(3/8)/nodeName/textContent 正确（node-type-aware getter）。
pub(super) fn native_child_nodes_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let child_ids: Vec<NodeId> = with_dom(|d| d.child_nodes(id)).unwrap_or_default();
    let arr = v8::Array::new(scope, child_ids.len() as i32);
    for (i, cid) in child_ids.into_iter().enumerate() {
        if let Some(obj) = get_or_create_native_element(scope, cid) {
            let _ = arr.set_index(scope, i as u32, obj.into());
        }
    }
    rv.set(arr.into());
}

/// `nodeValue` getter（spec `dom-node-nodevalue`）：Text/Comment/PI=data；其余（Element/Document/
/// DocumentFragment/ShadowRoot/DocumentType）=null。区别于 `textContent`（Element 返子树文本）。
pub(super) fn native_node_value_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let Some(val) = with_dom(|d| node_value(d, id)).flatten() else {
        rv.set(v8::null(scope).into());
        return;
    };
    if let Some(s) = v8::String::new(scope, &val) {
        rv.set(s.into());
    }
}

/// `ProcessingInstruction.target` getter（spec `dom-processinginstruction-target`）：PI.target。
/// 非 PI 节点（Element/Text 等）→ undefined（accessor 注册于共享 Element 模板，仅 PI 返值）。
pub(super) fn native_pi_target_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let target: Option<String> = with_dom(|d| {
        d.get(id).and_then(|n| match &n.kind {
            NodeKind::ProcessingInstruction(p) => Some(p.target.clone()),
            _ => None,
        })
    })
    .flatten();
    if let Some(t) = target
        && let Some(s) = v8::String::new(scope, &t)
    {
        rv.set(s.into());
    }
}

/// `ProcessingInstruction.data` getter（spec `dom-characterdata-data`，PI 继承 CharacterData）：
/// PI.data。非 PI → undefined。等同 nodeValue（PI.data），但 `.data` 是 spec IDL 属性。
pub(super) fn native_pi_data_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let data: Option<String> = with_dom(|d| node_value(d, id)).flatten();
    if let Some(s) = v8::String::new(scope, &data.unwrap_or_default()) {
        rv.set(s.into());
    }
}

/// Rust 侧 nodeValue 计算（spec `dom-node-nodevalue`）。Text/Comment/PI=data；其余 None（→null）。
fn node_value(doc: &Document, id: NodeId) -> Option<String> {
    let n = doc.get(id)?;
    Some(match &n.kind {
        NodeKind::Text(t) => t.content.clone(),
        NodeKind::Comment(c) => c.content.clone(),
        NodeKind::ProcessingInstruction(p) => p.data.clone(),
        // Element/Document/DocumentFragment/ShadowRoot/DocumentType → null（spec）。
        _ => return None,
    })
}

// ── 树 mutation 方法（Node 上：appendChild / insertBefore / removeChild / replaceChild）──

/// `appendChild(child)`：spec `dom-node-appendchild`——`args.this()`=parent，参=child native
/// 若 `node` 为 DocumentFragment，把其子节点逐个移到 `parent`（`ref_node` None→append、Some→insert-before），
/// fragment 清空（spec：insert fragment 等价插其子并清空）；否则直接 append/insert `node`。复用 polyfill
/// `move_fragment_children` 思路（快照子列表，逐个 append/insert——Document 移动操作自动从 fragment detach）。
/// 供 [`native_append_child_invoke`] / [`native_insert_before_invoke`]（R3132）+ [`insert_variadic`] 现代插入族
/// prepend/append/before/after/replaceWith（R3144）共用。
fn insert_with_fragment_flatten(
    doc: &mut Document,
    parent: NodeId,
    node: NodeId,
    ref_node: Option<NodeId>,
) -> Result<(), DomError> {
    let is_fragment = doc
        .get(node)
        .is_some_and(|n| matches!(n.kind, NodeKind::DocumentFragment));
    if is_fragment {
        // 快照 fragment 子列表（移动过程中子从 fragment 移除，故先收集）。
        let kids: Vec<NodeId> = doc.get(node).map(|n| n.children.clone()).unwrap_or_default();
        for child in kids {
            match ref_node {
                Some(r) => doc.insert_before(parent, child, r)?,
                None => doc.append_child(parent, child)?,
            }
        }
        Ok(())
    } else {
        match ref_node {
            Some(r) => doc.insert_before(parent, node, r),
            None => doc.append_child(parent, node),
        }
    }
}

/// M2-S4P：脚本候选预收集——fragment 参 flatten 后实际入文档的是其子（flatten 前快照），
/// 普通节点 → 自身。供 appendChild/insertBefore/replaceChild/insert_variadic 插入路径
/// 在变更前取候选。
fn fragment_or_self_children(node: NodeId) -> Vec<NodeId> {
    with_dom(|d| {
        if d.get(node)
            .is_some_and(|n| matches!(n.kind, NodeKind::DocumentFragment))
        {
            d.get(node).map(|n| n.children.clone()).unwrap_or_default()
        } else {
            vec![node]
        }
    })
    .unwrap_or_default()
}

/// M2-S4P（navigation-compat create-script-set-location）：native 插入后的**动态 classic
/// 脚本执行**——spec「prepare the script element」：无 src 的 inline 脚本元素连接入文档时
/// 同步执行（createElement('script') + textContent + append 是 SPA/分析 SDK 标准装载路径；
/// WPT create-script-set-location「appended script 内 location.href 导航」断言面）。
/// run-once：已执行标记记 native 元素对象 `_zwScriptRan` 属性（同元素同对象——缓存身份），
/// 重插不重跑（spec a "script is not executed" flag）。src 型脚本不在此执行（异步 fetch 面
/// 未接——记账）。`innerHTML`/`insertAdjacentHTML` 路径**不**调本函数（spec 解析注入脚本
/// 不执行）。https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
pub(super) fn run_prepared_scripts(scope: &mut v8::PinScope, candidates: &[NodeId]) {
    for id in candidates {
        let Some((text, has_src)) = with_dom(|d| -> Option<(String, bool)> {
            // 连接态：父链上行到 Document（spec「inserted into a document」前置）。
            let mut connected = false;
            let mut cur = Some(*id);
            while let Some(c) = cur {
                match d.get(c) {
                    Some(n) => match &n.kind {
                        NodeKind::Document(_) => {
                            connected = true;
                            break;
                        }
                        _ => cur = n.parent,
                    },
                    None => break,
                }
            }
            if !connected {
                return None;
            }
            let n = d.get(*id)?;
            let NodeKind::Element(el) = &n.kind else { return None };
            if !el.name.local.as_ref().eq_ignore_ascii_case("script") {
                return None;
            }
            let has_src = el
                .attributes
                .iter()
                .any(|a| a.name.local.as_ref().eq_ignore_ascii_case("src"));
            let mut text = String::new();
            for ch in &n.children {
                if let Some(c) = d.get(*ch)
                    && let NodeKind::Text(t) = &c.kind
                {
                    text.push_str(&t.content);
                }
            }
            Some((text, has_src))
        })
        .flatten() else {
            continue;
        };
        // src 型 / 空 text → 不执行（空 inline script 无语义副作用）。
        if has_src || text.is_empty() {
            continue;
        }
        let Some(obj) = get_or_create_native_element(scope, *id) else {
            continue;
        };
        // run-once 标记（native 元素对象属性——同元素重插不重跑）。
        let marker = v8::String::new(scope, "_zwScriptRan");
        let already_ran = marker
            .and_then(|k| obj.get(scope, k.into()))
            .is_some_and(|v| v.boolean_value(scope));
        if already_ran {
            continue;
        }
        if let Some(k) = marker {
            let _ = obj.set(scope, k.into(), v8::Boolean::new(scope, true).into());
        }
        // 同步执行（spec inline classic script「becomes ready」即跑；异常 best-effort
        // 不阻断插入流——宿主 onerror 上报面挂账）。
        if let Some(code) = v8::String::new(scope, &text)
            && let Some(script) = v8::Script::compile(scope, code, None)
        {
            let _ = script.run(scope);
        }
    }
}

/// dom crate `DomError` → DOMException (name, message) 映射（spec `dom-node-insertbefore` /
/// `dom-node-replacechild` / `dom-node-removechild` 错误步）。
///
/// dom crate 层已实现全部 spec 校验（cycle / 不能插文档根 / not-a-child），返带类型的 `DomError`；
/// 本映射把其转成 spec DOMException name，经 [`super::dom_exception::throw_dom_exception`] 抛出
/// （此前 native invoke 仅 `.is_ok()` 吞掉错误 → best-effort 留 undefined，与 spec/WPT 不符）。
///
/// - `WouldCreateCycle` / `CannotInsertDocumentRoot` → `HierarchyRequestError`
/// - `NotAChild` → `NotFoundError`（replaceChild/removeChild child 不在 context node）
/// - `NodeNotFound` → 节点不在文档（spec 内部不变量；best-effort HierarchyRequestError）
fn dom_error_exception(err: &DomError) -> (&'static str, String) {
    match err {
        DomError::WouldCreateCycle | DomError::CannotInsertDocumentRoot => (
            "HierarchyRequestError",
            "The new child is an ancestor of the parent.".into(),
        ),
        DomError::NotAChild { .. } => (
            "NotFoundError",
            "The child to be replaced is not a child of this node.".into(),
        ),
        DomError::NodeNotFound(_) => ("HierarchyRequestError", "The node does not exist.".into()),
        // ShadowRoot 相关（attachShadow 专用，非 node mutation 路径）：best-effort InvalidStateError。
        DomError::NotAnElement | DomError::AlreadyHasShadowRoot => ("InvalidStateError", err.to_string()),
    }
}

/// 对象；`Document::append_child` 移动（含 re-parent、cycle 检测）。成功返 child 对象（spec），
/// Err（cycle/not-found）→ 抛 DOMException（HierarchyRequestError/NotFoundError，spec 合规）。
/// R3132：DocumentFragment 参 → flatten（子节点移到 parent、fragment 清空，spec）。
// S-C.1（native-dom-routing-rfc §6.2）：树写 mutation 记录——selector 域变体
//（InsertAdjacentSelElement/Remove）。parent/child/ref 需文档锚定（唯一选择器
// 可派生）；任一未锚定 → 不记录（createElement 产物 handle 域记录为 S-C.1 盘点
// 项，限制入档）。removed=true 记 Remove（child 的 selector 须在移除前派生——
// 调用方先取后记）。
fn record_tree_mutation(parent: NodeId, child: NodeId, ref_child: Option<NodeId>, removed: bool) {
    let p_sel = with_dom(|d| crate::js_dom_bridge::unique_selector_for_node(d, parent)).flatten();
    let c_sel = with_dom(|d| crate::js_dom_bridge::unique_selector_for_node(d, child)).flatten();
    if removed {
        if let Some(c) = c_sel {
            super::element::record_mutation(crate::js_dom_bridge::DomMutation::Remove { selector: c });
        }
        return;
    }
    if let (Some(p), Some(c)) = (p_sel, c_sel) {
        let (sel, pos): (String, &str) = match ref_child
            .and_then(|r| with_dom(|d| crate::js_dom_bridge::unique_selector_for_node(d, r)).flatten())
        {
            Some(rs) => (rs, "beforebegin"),
            None => (p, "beforeend"),
        };
        super::element::record_mutation(crate::js_dom_bridge::DomMutation::InsertAdjacentSelElement {
            selector: sel,
            position: pos.to_string(),
            child_selector: c,
        });
    }
}
pub(super) fn native_append_child_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(parent) = read_node_id(scope, &this) else {
        return;
    };
    let Some(child) = node_id_from_value(scope, args.get(0)) else {
        return;
    };
    // M2-S4P：脚本候选预收集（fragment 参 → flatten 后实际入文档的是其子）。
    let script_candidates = fragment_or_self_children(child);
    match with_dom_mut(|d| insert_with_fragment_flatten(d, parent, child, None)) {
        Some(Ok(())) => {
            // S-C.1：树写记录（InsertAdjacentSelElement selector 域）。
            record_tree_mutation(parent, child, None, false);
            // R3266 S5c：custom 元素连接态变化 → 桥接 JS 派发 connectedCallback/disconnectedCallback。
            super::custom_elements::notify_connect_after_insert(scope, parent, child);
            // M2-S4P：动态 classic 脚本执行（prepare the script element）。
            run_prepared_scripts(scope, &script_candidates);
            set_native_element(scope, child, &mut rv);
        }
        Some(Err(e)) => {
            let (name, msg) = dom_error_exception(&e);
            super::dom_exception::throw_dom_exception(scope, name, &msg);
        }
        None => {}
    }
}

/// `insertBefore(newChild, refChild)`：spec `dom-node-insertbefore`——parent=this，参 0=newChild、
/// 参 1=refChild native 对象；`Document::insert_before`。`refChild` 缺省/null → 末尾追加（spec）。
/// 成功返 newChild 对象；Err → 抛 DOMException（HierarchyRequestError/NotFoundError）。
/// R3132：DocumentFragment 参 → flatten（子节点插到 refNode 前、fragment 清空，spec）。
pub(super) fn native_insert_before_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(parent) = read_node_id(scope, &this) else {
        return;
    };
    let Some(new_child) = node_id_from_value(scope, args.get(0)) else {
        return;
    };
    // refChild null/缺省 → 末尾追加（spec：ref 为 null 时同 appendChild）。
    let ref_child = node_id_from_value(scope, args.get(1));
    // M2-S4P：脚本候选预收集（同 appendChild）。
    let script_candidates = fragment_or_self_children(new_child);
    match with_dom_mut(|d| insert_with_fragment_flatten(d, parent, new_child, ref_child)) {
        Some(Ok(())) => {
            // S-C.1：树写记录（ref 有 → beforebegin；无 → beforeend 追加语义）。
            record_tree_mutation(parent, new_child, ref_child, false);
            // R3266 S5c：custom 元素连接态变化 → 桥接 JS 派发（同 appendChild）。
            super::custom_elements::notify_connect_after_insert(scope, parent, new_child);
            // M2-S4P：动态 classic 脚本执行（prepare the script element）。
            run_prepared_scripts(scope, &script_candidates);
            set_native_element(scope, new_child, &mut rv);
        }
        Some(Err(e)) => {
            let (name, msg) = dom_error_exception(&e);
            super::dom_exception::throw_dom_exception(scope, name, &msg);
        }
        None => {}
    }
}

/// `removeChild(child)`：spec `dom-node-removechild`——parent=this，参=child native 对象；
/// `Document::remove_child`。成功返被移除的 child 对象（spec）；Err → 抛 NotFoundError（child 不在 parent）。
pub(super) fn native_remove_child_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(parent) = read_node_id(scope, &this) else {
        return;
    };
    let Some(child) = node_id_from_value(scope, args.get(0)) else {
        // R126：WebIDL Node 类型校验——null/undefined/非对象（无 nodeType）抛 TypeError
        //（WPT Node-removeChild "Passing a value that is not a Node reference should
        // throw TypeError"）。带 nodeType 但无 internal slot 的对象（叠加路径的
        // polyfill document 等）走 spec NotFound 语义——child 恒不在 parent 子列表。
        let arg = args.get(0);
        if arg.is_null_or_undefined() || !arg.is_object() {
            if let Some(m) = v8::String::new(
                scope,
                "Failed to execute 'removeChild' on 'Node': parameter 1 is not of type 'Node'.",
            ) {
                scope.throw_exception(v8::Exception::type_error(scope, m));
            }
            return;
        }
        // polyfill 节点（有 nodeType 无 slot）：按「不是 this 的子」抛 NotFound
        //（WPT Node-removeChild `s.removeChild(doc)`——叠加路径下 doc 是 shim 对象，
        // 真 native-only 路径 document 有 slot、remove_child 返 NotFound 同语义）。
        super::dom_exception::throw_dom_exception(
            scope,
            "NotFoundError",
            "Failed to execute 'removeChild' on 'Node': The node to be removed is not a child of this node.",
        );
        return;
    };
    // S-C.1：child selector 须在移除前派生（移除后节点离场，唯一选择器不可派生）。
    let child_sel = with_dom(|d| crate::js_dom_bridge::unique_selector_for_node(d, child)).flatten();
    match with_dom_mut(|d| d.remove_child(parent, child)) {
        Some(Ok(_removed)) => {
            // S-C.1：树写记录（Remove selector 域变体）。
            if let Some(cs) = child_sel {
                super::element::record_mutation(crate::js_dom_bridge::DomMutation::Remove { selector: cs });
            }
            // R3266 S5c：custom 元素断开 document → 桥接 JS 派发 disconnectedCallback（子树 DFS）。
            super::custom_elements::notify_disconnect_after_remove(scope, child);
            set_native_element(scope, child, &mut rv);
        }
        Some(Err(e)) => {
            let (name, msg) = dom_error_exception(&e);
            super::dom_exception::throw_dom_exception(scope, name, &msg);
        }
        None => {}
    }
}

/// `replaceChild(newChild, oldChild)`：spec `dom-node-replace-child`——parent=this，参为两个 native
/// 元素对象（读 internal slot NodeId）；`Document::replace_child`。成功返 oldChild（spec）。
/// Err → 抛 DOMException（HierarchyRequestError 闭环 / NotFoundError child 不在 parent）。
pub(super) fn native_replace_child_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(parent) = read_node_id(scope, &this) else {
        return;
    };
    let Some(new_child) = node_id_from_value(scope, args.get(0)) else {
        return;
    };
    let Some(old_child) = node_id_from_value(scope, args.get(1)) else {
        return;
    };
    // M2-S4P：脚本候选预收集（同 appendChild）。
    let script_candidates = fragment_or_self_children(new_child);
    match with_dom_mut(|d| d.replace_child(parent, new_child, old_child)) {
        Some(Ok(_old)) => {
            // R3266 S5c：newChild 连入（connect）+ oldChild 断开（disconnect）→ 桥接派发。
            super::custom_elements::notify_connect_after_insert(scope, parent, new_child);
            super::custom_elements::notify_disconnect_after_remove(scope, old_child);
            // M2-S4P：动态 classic 脚本执行（prepare the script element）。
            run_prepared_scripts(scope, &script_candidates);
            // spec：返被替换的 oldChild。
            set_native_element(scope, old_child, &mut rv);
        }
        Some(Err(e)) => {
            let (name, msg) = dom_error_exception(&e);
            super::dom_exception::throw_dom_exception(scope, name, &msg);
        }
        None => {}
    }
}

/// `element.remove()`：spec `dom-childnode-remove`——**自移除**（从父节点摘除自身）。无父（detached）
/// → no-op（spec）。区别于 `removeChild`（parent.removeChild(child)）：remove 在子节点上调用，找自身
/// parent 后 remove_child(self)。ChildNode mixin（Element/Text/Comment 均可，注册于 Element 模板）。
pub(super) fn native_element_remove_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        return;
    };
    // R3266 S5c：自移除需在 remove 后触发 disconnect（custom 子树），故取 parent + remove 拆出闭包。
    let removed = with_dom_mut(|d| {
        // 找自身 parent，有则 remove_child(parent, self)；无 parent（detached）no-op（spec）。
        if let Some(parent) = d.parent_node(id) {
            d.remove_child(parent, id).is_ok()
        } else {
            false
        }
    })
    .unwrap_or(false);
    if removed {
        super::custom_elements::notify_disconnect_after_remove(scope, id);
    }
}

// ── R3143 现代 ChildNode/ParentNode 插入族（prepend/append/before/after/replaceWith）──

/// 插入位置（spec prepend/append/before/after/replaceWith）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum InsertPos {
    Prepend,
    Append,
    Before,
    After,
    ReplaceWith,
}

/// variadic 插入项：既有节点（NodeId）或文本（字符串 → 后续 create_text_node）。
enum InsertItem {
    Node(NodeId),
    Text(String),
}

/// 共享 variadic 插入助手（prepend/append/before/after/replaceWith 用）。spec：
/// - `append(...items)`：插到 `self`（作 parent）末尾；
/// - `prepend(...items)`：插到 `self`（作 parent）首子前；
/// - `before(...items)` / `after(...items)`：插到 `self` 的父中 self 前/后；
/// - `replaceWith(...items)`：在 self 位置插 items 后移除 self。
///
/// items 含节点（native 元素读 NodeId）与字符串（→ 文本节点）；非节点参 ToString。**两遍**：① 经 scope 收集
/// items（Node/Text，避 scope 跨 DOM borrow）；② `with_dom_mut` 按 position 算 (parent, ref_node, remove_self)
/// 逐 item 插入 ref_node 前（ref 固定 = 原首子/原 next sibling/self，故 arg 序 = DOM 序）。before/after/
/// replaceWith 无 parent（detached）→ no-op。
///
/// R3144：DocumentFragment 参 → flatten（子节点展开进 parent、fragment 清空，spec），与 R3132
/// appendChild/insertBefore 同语义——经 [`insert_with_fragment_flatten`] 统一处理（非 fragment 直接 insert/append，
/// fragment 快照子逐个插；ref 固定保证子内序 = fragment 内序）。
fn insert_variadic(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, self_id: NodeId, pos: InsertPos) {
    // Pass 1：收集 items（Node 或 Text）——经 scope 读 NodeId / ToString，不持 DOM borrow。
    let n = args.length();
    let mut items: Vec<InsertItem> = Vec::with_capacity(n.max(0) as usize);
    for i in 0..n {
        let arg = args.get(i);
        match node_id_from_value(scope, arg) {
            Some(id) => items.push(InsertItem::Node(id)),
            None => items.push(InsertItem::Text(local_value_to_string(scope, arg))),
        }
    }
    // Pass 2：DOM mutation——算 (parent, ref_node, remove_self) 后逐 item 插入。返
    // (parent, inserted_node_ids, removed_self?) 供 R3266 S5c lifecycle 桥接（闭包外触发）。
    // detached（before/after/replaceWith 无 parent）→ outer None（no-op，不派发 lifecycle）。
    // M2-S4P：Node 参的脚本候选预收集（fragment → flatten 前子快照，普通 → 自身）。
    let script_candidates: Vec<NodeId> = items
        .iter()
        .filter_map(|item| match item {
            InsertItem::Node(id) => Some(fragment_or_self_children(*id)),
            InsertItem::Text(_) => None,
        })
        .flatten()
        .collect();
    let outcome = with_dom_mut(|d| {
        let (parent, ref_node, remove_self) = match pos {
            InsertPos::Append => (self_id, None, false),
            InsertPos::Prepend => (self_id, d.first_child(self_id), false),
            InsertPos::Before | InsertPos::ReplaceWith => {
                // 无 parent → no-op（`?` 返 None，外层 and_then 拍平双层 Option）。
                let parent = d.parent_node(self_id)?;
                (parent, Some(self_id), pos == InsertPos::ReplaceWith)
            }
            InsertPos::After => {
                let parent = d.parent_node(self_id)?;
                (parent, d.next_sibling(self_id), false)
            }
        };
        let mut inserted: Vec<NodeId> = Vec::with_capacity(items.len());
        for item in &items {
            let node_id = match item {
                InsertItem::Node(id) => *id,
                InsertItem::Text(s) => d.create_text_node(s),
            };
            // R3144：DocumentFragment 参 → flatten（子节点移到 parent、fragment 清空，spec）；
            // 非 fragment 直接 insert_before/append_child（与 flatten 内非 fragment 分支等价）。
            if insert_with_fragment_flatten(d, parent, node_id, ref_node).is_ok() {
                inserted.push(node_id);
            }
        }
        let removed_self = if remove_self && d.remove_child(parent, self_id).is_ok() {
            Some(self_id)
        } else {
            None
        };
        Some((parent, inserted, removed_self))
    });
    // R3266 S5c：插入的节点子树 connect（经 parent 链）+ 移除的 self disconnect。
    // with_dom_mut 返 Option<Option<...>>（外层=有无 DOM 源，内层= detached no-op），and_then 拍平。
    if let Some((parent, inserted, removed_self)) = outcome.and_then(|inner| inner) {
        for id in inserted {
            super::custom_elements::notify_connect_after_insert(scope, parent, id);
        }
        if let Some(removed) = removed_self {
            super::custom_elements::notify_disconnect_after_remove(scope, removed);
        }
        // M2-S4P：动态 classic 脚本执行（prepare the script element）。
        run_prepared_scripts(scope, &script_candidates);
    }
}

/// `element.prepend(...items)`：spec `dom-parentnode-prepend`——items 插到 self（作 parent）首子前。
pub(super) fn native_element_prepend_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        return;
    };
    insert_variadic(scope, args, id, InsertPos::Prepend);
}

/// `element.append(...items)`：spec `dom-parentnode-append`——items 插到 self（作 parent）末尾。
pub(super) fn native_element_append_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        return;
    };
    insert_variadic(scope, args, id, InsertPos::Append);
}

/// `element.before(...items)`：spec `dom-childnode-before`——items 插到 self 父中 self 前。detached → no-op。
pub(super) fn native_element_before_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        return;
    };
    insert_variadic(scope, args, id, InsertPos::Before);
}

/// `element.after(...items)`：spec `dom-childnode-after`——items 插到 self 父中 self 后。detached → no-op。
pub(super) fn native_element_after_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        return;
    };
    insert_variadic(scope, args, id, InsertPos::After);
}

/// `element.replaceWith(...items)`：spec `dom-childnode-replacewith`——在 self 位置插 items 后移除 self。detached → no-op。
pub(super) fn native_element_replace_with_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        return;
    };
    insert_variadic(scope, args, id, InsertPos::ReplaceWith);
}

// ── R3146 element.insertAdjacentElement / insertAdjacentText（spec dom-element-insertadjacent*）──

/// `insertAdjacent` 错误类型：非法 position / beforebegin·afterend 无父（spec 抛 NotFoundError，
/// headless 无 DOMException，统一经 [`throw_adjacent_error`] 抛最接近的 TypeError）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum AdjacentError {
    Invalid,
    NoParent,
}

/// 解析 `insertAdjacent` position → (parent, ref_node)，镜像 polyfill `insert_nodes_at_position`
///（js_dom_bridge.rs）同款 (parent, ref) 映射：
/// - `beforeend` → (target, None)：末子追加；
/// - `afterbegin` → (target, first_child)：首子前插；
/// - `beforebegin` → (parent(target), Some(target))：父中 target 前插；
/// - `afterend` → (parent(target), next_sibling(target))：父中 target 后插；
/// - 非法 position / beforebegin·afterend 无父 → `Err`。
fn parse_adjacent_position(
    doc: &Document,
    target: NodeId,
    position: &str,
) -> Result<(NodeId, Option<NodeId>), AdjacentError> {
    match position.trim().to_ascii_lowercase().as_str() {
        "beforeend" => Ok((target, None)),
        "afterbegin" => Ok((target, doc.first_child(target))),
        "beforebegin" => doc
            .parent_node(target)
            .map(|p| (p, Some(target)))
            .ok_or(AdjacentError::NoParent),
        "afterend" => doc
            .parent_node(target)
            .map(|p| (p, doc.next_sibling(target)))
            .ok_or(AdjacentError::NoParent),
        _ => Err(AdjacentError::Invalid),
    }
}

/// 抛 insertAdjacent 错误（headless 无 DOMException，spec TypeError/NotFoundError 统一取最接近的 TypeError）。
fn throw_adjacent_error(scope: &mut v8::PinScope, err: AdjacentError, position: &str) {
    let msg = match err {
        AdjacentError::Invalid => format!(
            "The value provided ('{position}') is not one of 'beforebegin', 'afterbegin', 'beforeend', or 'afterend'."
        ),
        AdjacentError::NoParent => {
            format!("insertAdjacent('{position}'): element has no parent (spec NotFoundError).")
        }
    };
    if let Some(m) = v8::String::new(scope, &msg) {
        scope.throw_exception(v8::Exception::type_error(scope, m));
    }
}

/// `element.insertAdjacentElement(position, element)`：spec `dom-element-insertadjacentelement`——
/// 按 position 把参 element 移动插入到相对 `this` 的位置（移动语义，复用 `insert_before`/`append_child`
/// reparent）。返插入的 element（spec）；非法 position / 无父 → 抛 TypeError；非节点参 → 宽容早退 undefined
///（同 [`native_append_child_invoke`] lenient 风格，不抛中断脚本）。DocumentFragment 参经
/// [`insert_with_fragment_flatten`] 自动 flatten（R3144 同语义）。
pub(super) fn native_element_insert_adjacent_element_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(target) = read_node_id(scope, &this) else {
        return;
    };
    let position = string_arg(scope, &args, 0);
    let Some(node) = node_id_from_value(scope, args.get(1)) else {
        return; // 非节点参 → 宽容早退（同 appendChild lenient 风格）
    };
    // 解析 position（读 &Document）+ 插入（&mut Document）合一：closure 返 Result<NodeId, AdjacentError>，
    // with_dom_mut 包 Option（None = 无 DOM → 早退）。throw 须在 scope（closure 外）发生。
    let outcome: Option<Result<(NodeId, NodeId), AdjacentError>> = with_dom_mut(|d| {
        let (parent, ref_node) = parse_adjacent_position(d, target, &position)?;
        let _ = insert_with_fragment_flatten(d, parent, node, ref_node);
        Ok((parent, node))
    });
    match outcome {
        None => (), // 无 DOM
        Some(Ok((parent, id))) => {
            // R3266 S5c：插入元素 connect（custom 子树）。
            super::custom_elements::notify_connect_after_insert(scope, parent, id);
            set_native_element(scope, id, &mut rv);
        }
        Some(Err(e)) => throw_adjacent_error(scope, e, &position),
    }
}

/// `element.insertAdjacentText(position, string)`：spec `dom-element-insertadjacenttext`——字符串作
/// **字面 Text 节点**（不解析 HTML，区别于 insertAdjacentHTML）按 position 插入。返 `undefined`（spec）；
/// 非法 position / 无父 → 抛 TypeError。复用 [`parse_adjacent_position`] + [`insert_with_fragment_flatten`]。
pub(super) fn native_element_insert_adjacent_text_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(target) = read_node_id(scope, &this) else {
        return;
    };
    let position = string_arg(scope, &args, 0);
    let text = string_arg(scope, &args, 1);
    let outcome: Option<Result<(), AdjacentError>> = with_dom_mut(|d| {
        let (parent, ref_node) = parse_adjacent_position(d, target, &position)?;
        let tn = d.create_text_node(&text);
        let _ = insert_with_fragment_flatten(d, parent, tn, ref_node);
        Ok(())
    });
    match outcome {
        None => (),        // 无 DOM
        Some(Ok(())) => {} // 返 undefined（留 ReturnValue 默认）
        Some(Err(e)) => throw_adjacent_error(scope, e, &position),
    }
}

/// `nodeValue` setter（spec `dom-node-nodevalue`）：值 ToString 后，Text/Comment/PI 改 content/data
///（`Document::set_node_value`），其余 no-op（spec）。写入经 R3108 `sync_render_after_native_dom` 重渲染。
pub(super) fn native_node_value_setter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    value: v8::Local<v8::Value>,
    args: v8::PropertyCallbackArguments,
    _rv: v8::ReturnValue<()>,
) {
    let this = args.holder();
    let Some(id) = read_node_id(scope, &this) else {
        return;
    };
    let s = value
        .to_string(scope)
        .map(|v| v.to_rust_string_lossy(scope))
        .unwrap_or_default();
    with_dom_mut(|d| d.set_node_value(id, &s));
}

/// mutation 方法成功尾共用：把 NodeId 包成 native 对象 set 到 `rv`（appendChild/insertBefore/
/// removeChild 成功返被操作节点对象）。抽离以避 `if ok { if let ... }` 嵌套（MSRV 1.85 无 let-chains）。
fn set_native_element(scope: &mut v8::PinScope, id: NodeId, rv: &mut v8::ReturnValue<v8::Value>) {
    if let Some(obj) = get_or_create_native_element(scope, id) {
        rv.set(obj.into());
    }
}

// ── cloneNode / contains（Node 上）──

/// `cloneNode(deep)`（spec `dom-node-clonenode`）：复用 `Document::clone_node`——克隆元素 + 属性，
/// deep=true 递归克隆子树；返新 native 元素（**未挂载**，需 appendChild；克隆节点 id 不注册 id_map，
/// 与源共享 id 值，调用方挂载后应改设唯一 id）。
pub(super) fn native_clone_node_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        return;
    };
    // deep 缺省 → false（spec：cloneNode() 浅克隆）。
    let deep = args.get(0).boolean_value(scope);
    let Some(new_id) = with_dom_mut(|d| d.clone_node(id, deep)) else {
        return;
    };
    if let Some(obj) = get_or_create_native_element(scope, new_id) {
        rv.set(obj.into());
    }
}

/// `contains(node)`（spec `dom-node-contains`）：node 是否为本元素自身或后代（walk parent 链）。
/// null/undefined/非 native 参 → false（spec：contains(null)===false）。
pub(super) fn native_contains_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(self_id) = read_node_id(scope, &this) else {
        rv.set(v8::Boolean::new(scope, false).into());
        return;
    };
    let Some(target_id) = node_id_from_value(scope, args.get(0)) else {
        rv.set(v8::Boolean::new(scope, false).into());
        return;
    };
    // 从 target 沿 parent 链上溯，命中 self_id 则 true（含自身）。
    let contains = with_dom(|d| {
        let mut cur = Some(target_id);
        while let Some(c) = cur {
            if c == self_id {
                return true;
            }
            cur = d.parent_node(c);
        }
        false
    })
    .unwrap_or(false);
    rv.set(v8::Boolean::new(scope, contains).into());
}

// ── 节点导航 getter（parentNode / firstChild / lastChild / nextSibling / previousSibling / hasChildNodes）──

/// 节点导航 getter 共用尾：读 holder NodeId → 经 `rel` 取相关 NodeId → 包 native 节点对象（或 null）。
/// 5 个 getter（parentNode/firstChild/lastChild/nextSibling/previousSibling）均为 ZST fn 项（v8 accessor
/// 须 fn 项不能 cast fn 指针），故逐成员薄壳调本共用尾（镜像 install_dom_bindings 既有 getter 模式）。
fn node_relation_getter(
    scope: &mut v8::PinScope,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
    rel: impl Fn(&Document, NodeId) -> Option<NodeId>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    match with_dom(|d| rel(d, id)).flatten() {
        Some(rid) => {
            if let Some(obj) = get_or_create_native_element(scope, rid) {
                rv.set(obj.into());
            }
        }
        None => rv.set(v8::null(scope).into()),
    }
}

pub(super) fn native_parent_node_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    rv: v8::ReturnValue<v8::Value>,
) {
    node_relation_getter(scope, args, rv, |d, id| d.parent_node(id));
}

pub(super) fn native_first_child_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    rv: v8::ReturnValue<v8::Value>,
) {
    node_relation_getter(scope, args, rv, |d, id| d.first_child(id));
}

pub(super) fn native_last_child_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    rv: v8::ReturnValue<v8::Value>,
) {
    node_relation_getter(scope, args, rv, |d, id| d.last_child(id));
}

pub(super) fn native_next_sibling_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    rv: v8::ReturnValue<v8::Value>,
) {
    node_relation_getter(scope, args, rv, |d, id| d.next_sibling(id));
}

pub(super) fn native_previous_sibling_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    rv: v8::ReturnValue<v8::Value>,
) {
    node_relation_getter(scope, args, rv, |d, id| d.previous_sibling(id));
}

/// `hasChildNodes()`（spec `dom-node-has-child-nodes`）：this 有子节点 → true。
pub(super) fn native_has_child_nodes_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let has = match read_node_id(scope, &this) {
        Some(id) => with_dom(|d| d.has_child_nodes(id)).unwrap_or(false),
        None => false,
    };
    rv.set(v8::Boolean::new(scope, has).into());
}
