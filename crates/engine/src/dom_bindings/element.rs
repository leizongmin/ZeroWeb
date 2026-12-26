//! Element 特有原生绑定——拆自 mod.rs（RFC §3.2 子模块化 stage 4b，本轮 R3120；§3.2 Element bulk 闭合）。
//!
//! DOM `Element` 接口特有面（spec DOM Standard `Element`）：tagName / id·className getter+setter
//!（reflected attribute，+ 私有反射助手 read_reflected_attr/write_reflected_attr）/ getAttribute·
//! hasAttribute·setAttribute·removeAttribute / children / element 子树作用域 querySelector·querySelectorAll
//! / innerHTML·outerHTML getter。Node 基类面（nodeType/nodeName/nodeValue/textContent/childNodes/
//! 导航/树 mutation/cloneNode/contains）在 node 子模块（R3119）。
//!
//! 可见性：注册于 Element 模板的 getter/invoke 为 `pub(super)`（mod.rs `install_dom_bindings`
//! 注册经 `element::` 调）；`read_reflected_attr` / `write_reflected_attr` 为本模块私有助手。
//! 读 `super::read_node_id` / `super::string_arg` / `super::get_or_create_native_element` /
//! `super::local_value_to_string`（mod.rs 私有共享——Rust 规则：私有项对后代模块可见）+
//! `super::gc::{with_dom, with_dom_mut}`。

use v8;

use zero_dom::{NodeId, NodeKind};

use super::gc::{with_dom, with_dom_mut};
use super::{
    get_or_create_native_element, local_value_to_string, local_value_to_string_null_as_empty, read_node_id, string_arg,
};

// ── accessor getter（ZST fn；状态经 gc.rs 线程局部）─────────────────

/// `tagName` getter（spec `dom-element-tagname`）：HTML-uppercased local name——HTML 命名空间
/// 元素 ASCII 大写（`<div>`→`"DIV"`），SVG/MathML 等非 HTML 命名空间元素原样（`<svg>`→`"svg"`）。
/// 非 Element / stale → undefined。
pub(super) fn native_tag_name_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let tag: Option<String> = with_dom(|d| {
        d.get(id).and_then(|n| match &n.kind {
            NodeKind::Element(e) => Some(e.tag_name()),
            _ => None,
        })
    })
    .flatten();
    let Some(tag) = tag else {
        return;
    };
    if let Some(s) = v8::String::new(scope, &tag) {
        rv.set(s.into());
    }
    // 非 Element / stale → undefined（留 ReturnValue 默认）。
}

/// `__zwShimSel` getter（native-dom-routing-rfc §3 S-A.1 身份桥）：本元素在 shim
/// 身份域的唯一选择器（`crate::js_dom_bridge::unique_selector_for_node`——文档锚定
/// 元素可重解析）。shim 混合分派消费：未迁移 API 面经此身份回落 `__zw_*` 字符串
/// wire（RFC §3 分派设计）。非 Element / 派生失败（未锚定 createElement 产物）→
/// 空串（shim 侧空判守卫）。
pub(super) fn native_shim_sel_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let sel: Option<String> = with_dom(|d| crate::js_dom_bridge::unique_selector_for_node(d, id)).flatten();
    let sel = sel.unwrap_or_default();
    if let Some(s) = v8::String::new(scope, &sel) {
        rv.set(s.into());
    }
}

/// S-C.2 身份桥 map（native-dom-routing-rfc §5.1 S-C.2）：handle ↔ selector 正置
/// 表（renderer `handle_selector_map` 同源 Arc，js_worker bootstrap 注入）。原生
/// `__zwHandle`/`__zwSelector` getter 据此反查 shim 身份。
pub(crate) struct IdentityBridgeMaps {
    pub(crate) handle_selector: crate::rect_bridge::HandleSelectorMap,
}

// TLS 去 Drop 包装：带 dtor 的 thread_local! 每个 Android 上耗一个 pthread_key
//（bionic PTHREAD_KEYS_MAX=128 已耗尽 → std rtabort SIGABRT）；状态随线程
//（≈进程）生命周期结束由 OS 回收，语义不变。
type TlsMemo<T> = std::mem::ManuallyDrop<Option<T>>;

thread_local! {
    static IDENTITY_BRIDGE: std::cell::RefCell<TlsMemo<std::sync::Arc<IdentityBridgeMaps>>> =
        const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// 注入身份桥 map（js_worker bootstrap；Arc 同源共享，renderer 侧更新即时可见）。
pub fn set_identity_bridge_maps(map: crate::rect_bridge::HandleSelectorMap) {
    IDENTITY_BRIDGE.with(|slot| {
        **slot.borrow_mut() = Some(std::sync::Arc::new(IdentityBridgeMaps { handle_selector: map }));
    });
}

/// `__zwHandle` getter（S-C.2 身份桥）：优先从 handle_selector 反查（selector →
/// handle——正置表 O(n) 反向扫，调用频率 = shim 互操作面低频）；未命中 → undefined
///（合成 handle 会破坏 shim handle 单调不变式，不做——读取面 only，S-C.2 限制）。
/// 非 Element / 派生失败 → undefined。
pub(super) fn native_identity_handle_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let sel: Option<String> = with_dom(|d| crate::js_dom_bridge::unique_selector_for_node(d, id)).flatten();
    let Some(sel) = sel.filter(|s| !s.is_empty()) else {
        return;
    };
    let handle: Option<String> = IDENTITY_BRIDGE.with(|slot| {
        let guard = slot.borrow();
        guard
            .as_ref()
            .and_then(|maps| maps.handle_selector.lock().ok())
            .and_then(|map| {
                map.iter()
                    .find(|(_, mapped_sel)| mapped_sel.as_str() == sel)
                    .map(|(h, _)| h.clone())
            })
    });
    if let Some(h) = handle
        && let Some(s) = v8::String::new(scope, &h)
    {
        rv.set(s.into());
    }
    // 未命中 → undefined（留 ReturnValue 默认）。
}

/// `__zwSelector` getter（S-C.2 身份桥）：本元素 shim 身份域选择器（与
/// `__zwShimSel` 同语义——显式命名别名，CE/MO/监听器 store 双通消费面）。
/// 非 Element / 派生失败 → undefined。
pub(super) fn native_identity_selector_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let sel: Option<String> = with_dom(|d| crate::js_dom_bridge::unique_selector_for_node(d, id)).flatten();
    let Some(sel) = sel.filter(|s| !s.is_empty()) else {
        return;
    };
    if let Some(s) = v8::String::new(scope, &sel) {
        rv.set(s.into());
    }
}

/// `namespaceURI` getter（spec `dom-node-namespaceuri`）：元素命名空间 URI 字符串，
/// 空 namespace → null；非 Element / stale → undefined（与 tagName getter 一致）。
/// 闭合 R3163 限制②（namespace 经 native 可读）。`createElement` 元素为 XHTML 命名空间
///（`http://www.w3.org/1999/xhtml`），`createElementNS` 元素为指定命名空间（SVG/MathML 等），
/// 使 namespace 检查（如 `el.namespaceURI === 'http://www.w3.org/2000/svg'`）经原生可达。
pub(super) fn native_namespace_uri_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    // with_dom 返 Option<Option<String>>：外层 None = 无 DOM 源；内层 Some(uri) = 元素命名空间，
    // 内层 None = 节点不存在 / 非 Element / 空 namespace（spec namespaceURI 无命名空间 → null）。
    let ns: Option<Option<String>> = with_dom(|d| {
        d.get(id).and_then(|n| match &n.kind {
            NodeKind::Element(e) => {
                let ns = e.namespace();
                if ns.is_empty() { None } else { Some(ns.to_string()) }
            }
            _ => None,
        })
    });
    match ns {
        Some(Some(uri)) => {
            if let Some(s) = v8::String::new(scope, &uri) {
                rv.set(s.into());
            }
        }
        // 空命名空间 → null（spec `Node.namespaceURI` 无命名空间返 null，非 undefined）。
        Some(None) => rv.set(v8::null(scope).into()),
        None => {} // 无 DOM 源 → undefined（留默认）。
    }
}

/// `id` getter（reflected attribute，spec `dom-id`）：`get_attribute('id')`，缺省 `""`。
pub(super) fn native_id_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    read_reflected_attr(scope, &args, "id", "", &mut rv);
}

/// `className` getter（reflected attribute，spec `dom-classname`）：`get_attribute('class')`，缺省 `""`。
pub(super) fn native_class_name_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    read_reflected_attr(scope, &args, "class", "", &mut rv);
}

/// 反射属性 getter 共用：读 internal slot NodeId → `Document::get_attribute(name)`，
/// 缺省 `default`（reflected 属性缺省 `""`）。
/// S-B.0（native-dom-routing-rfc §5.1 B-0）：原生 accessor 的 pending-aware attr 读源
/// ——worker bootstrap 注入（`set_pending_attr_read_source`）；`read_reflected_attr`
/// 对非身份属性（≠id——id/name 变更有 shim 补偿链权威，见 callbacks.rs attr_fresh 注）
/// 经 `attr_fresh_attr_read` 消费。thread_local：与 JS 执行线程同线程（js_worker 单线程）。
pub fn set_pending_attr_read_source(
    html: std::sync::Arc<std::sync::Mutex<String>>,
    mutations: std::sync::Arc<std::sync::Mutex<Vec<crate::js_dom_bridge::DomMutation>>>,
) {
    PENDING_ATTR_READ_SOURCE.with(|slot| {
        **slot.borrow_mut() = Some((html, mutations));
    });
}

/// S-C.0（native-dom-routing-rfc §6.2）：原生写面的 mutation 记录漏斗——原生
/// `setAttribute`/`removeAttribute` 写入本地 DOM 源后，经此把等价 `DomMutation`
/// 追加进共享队列（renderer drain apply 的消费契约与 shim 写面完全一致）。未注入
/// （webview live-doc 路径/单测）→ 原生写保持本地语义零变化。
pub fn set_mutation_record_sink(mutations: std::sync::Arc<std::sync::Mutex<Vec<crate::js_dom_bridge::DomMutation>>>) {
    MUTATION_RECORD_SINK.with(|slot| {
        **slot.borrow_mut() = Some(mutations);
    });
}

/// 记录一条 mutation（漏斗未注入 → 不记录，返回 false）。
pub(crate) fn record_mutation(mu: crate::js_dom_bridge::DomMutation) -> bool {
    MUTATION_RECORD_SINK.with(|slot| {
        let guard = slot.borrow();
        match guard.as_ref() {
            Some(m) => {
                m.lock().unwrap_or_else(|e| e.into_inner()).push(mu);
                true
            }
            None => false,
        }
    })
}

thread_local! {
    static MUTATION_RECORD_SINK:
        std::cell::RefCell<
            TlsMemo<std::sync::Arc<std::sync::Mutex<Vec<crate::js_dom_bridge::DomMutation>>>>,
        > = const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// S-C.0 原生写记录：锚定元素（唯一选择器可派生）→ selector 域变体记录；未锚定
/// （createElement 产物等——handle 域属 S-C.1 盘点项）→ 不记录（本地语义，限制入档）。
pub(crate) fn record_attr_write(node: zero_dom::NodeId, name: &str, value: Option<&str>) -> bool {
    let sel = with_dom(|d| crate::js_dom_bridge::unique_selector_for_node(d, node))
        .flatten()
        .filter(|s| !s.is_empty());
    let Some(sel) = sel else { return false };
    match value {
        Some(v) => record_mutation(crate::js_dom_bridge::DomMutation::SetAttr {
            selector: sel,
            name: name.to_string(),
            value: v.to_string(),
        }),
        None => record_mutation(crate::js_dom_bridge::DomMutation::RemoveAttr {
            selector: sel,
            name: name.to_string(),
        }),
    }
}

/// S-C.0 原生写记录：reflected 属性 setter 面（id 除外——身份属性由 drain 侧
/// id_map 更新，同 shim；attr-fresh 视图排除 id/name 重放的限制与此一致）。
fn record_reflected_attr_write(node: zero_dom::NodeId, attr: &str, value: Option<&str>) -> bool {
    if attr == "id" {
        return false;
    }
    record_attr_write(node, attr, value)
}

/// 源借用（未注入 → None——webview 路径/单测回落快照读零变化）。
pub(crate) fn with_pending_attr_read_source<R>(
    f: impl FnOnce(
        &std::sync::Arc<std::sync::Mutex<String>>,
        &std::sync::Arc<std::sync::Mutex<Vec<crate::js_dom_bridge::DomMutation>>>,
    ) -> R,
) -> Option<R> {
    PENDING_ATTR_READ_SOURCE.with(|slot| {
        let guard = slot.borrow();
        guard.as_ref().map(|(h, m)| f(h, m))
    })
}

// 源 cell（worker 线程注入一次——Arc 身份跨导航 reset 稳定，仅内容换代）。
thread_local! {
    static PENDING_ATTR_READ_SOURCE:
        std::cell::RefCell<
            TlsMemo<(
                std::sync::Arc<std::sync::Mutex<String>>,
                std::sync::Arc<std::sync::Mutex<Vec<crate::js_dom_bridge::DomMutation>>>,
            )>,
        > = const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// per-node 属性 memo 条目（§5.3 增量失效：该 node 的 attr 写时整条移除）。
struct PendingNodeAttrs {
    attrs: std::collections::HashMap<String, Option<String>>,
}

// §5.3 状态 cell：源对 + drain/view 代际 + scanned（失效扫描推进位）+ per-node memo。
// 写风暴下 count 逐写 bump 不再全量失效（增量扫描只作废受影响 node 条目）。
thread_local! {
    static PENDING_ATTR_READ_STATE:
        std::cell::RefCell<
            TlsMemo<(
                std::sync::Arc<std::sync::Mutex<String>>,
                std::sync::Arc<std::sync::Mutex<Vec<crate::js_dom_bridge::DomMutation>>>,
                usize,
                usize,
                usize,
                std::collections::HashMap<u64, PendingNodeAttrs>,
            )>,
        > = const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// R3030 读后写语义（native-dom-routing-rfc §5.1 B-0）：shim 属性写（mutation 记录）
/// 后、drain 应用前，原生 accessor 读须反映 pending 值——wire 通道（`__zw_get_attr_lw`）
/// 的 pending overlay 由此下沉承接。非身份属性经 attr-fresh 视图 consult；id accessor
/// 保持快照读（id/name 身份属性变更有 shim 补偿链权威，attr-fresh 视图排除 id/name
/// 重放——native id 读在 id pending 窗口内回落快照前值，限制入档 RFC §5.1）。
fn read_reflected_attr(
    scope: &mut v8::PinScope,
    args: &v8::PropertyCallbackArguments,
    attr: &str,
    default: &str,
    rv: &mut v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    // §5.3：非身份属性经增量失效 memo + attr-fresh 视图 consult。memo 命中即答
    //（写风暴下 per-node 条目仅在该 node 的 attr 写时移除）；miss 走 selector 派生
    // + consult + 回填。源未注入 → 快照路径零变化。id 保持快照读（见上注）。
    if attr != "id" {
        let node_u64 = crate::hit_test::node_id_to_u64(id);
        let consulted = with_pending_attr_read_source(|h, m| {
            let count = m.lock().unwrap_or_else(|e| e.into_inner()).len();
            let drain_gen = crate::js_dom_bridge::MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed);
            let view_gen = crate::js_dom_bridge::DOM_VIEW_GEN.load(std::sync::atomic::Ordering::Relaxed);
            PENDING_ATTR_READ_STATE
                .with(|slot| {
                    let mut guard = slot.borrow_mut();
                    let reset = match guard.as_ref() {
                        Some((kh, km, kd, kv, _sc, _nodes)) => {
                            !(std::sync::Arc::ptr_eq(kh, h)
                                && std::sync::Arc::ptr_eq(km, m)
                                && *kd == drain_gen
                                && *kv == view_gen)
                        }
                        None => true,
                    };
                    if reset {
                        **guard = Some((
                            std::sync::Arc::clone(h),
                            std::sync::Arc::clone(m),
                            drain_gen,
                            view_gen,
                            0,
                            std::collections::HashMap::new(),
                        ));
                    }
                    let (_kh, km, _kd, _kv, scanned, nodes) = guard.as_mut().unwrap();
                    // §5.3 增量失效扫描 [scanned..count)：attr 写移除该 node 条目；结构性写
                    // 全清（选择器位次重映射，保守方向）；解析失败跳过（节点不在原生源，
                    // 不可能命中原生锚定条目）；SetFormValue/SetText 等不触属性面跳过。
                    if count > *scanned {
                        let region: Vec<crate::js_dom_bridge::DomMutation> = {
                            let g = km.lock().unwrap_or_else(|e| e.into_inner());
                            let hi = count.min(g.len());
                            if *scanned < hi {
                                g[*scanned..hi].to_vec()
                            } else {
                                Vec::new()
                            }
                        };
                        for mu in &region {
                            let structural = matches!(
                                mu,
                                crate::js_dom_bridge::DomMutation::SetInnerHtml { .. }
                                    | crate::js_dom_bridge::DomMutation::SetOuterHtml { .. }
                                    | crate::js_dom_bridge::DomMutation::Remove { .. }
                            );
                            if structural {
                                nodes.clear();
                                continue;
                            }
                            let sel: Option<&String> = match mu {
                                crate::js_dom_bridge::DomMutation::SetAttr { selector, .. } => Some(selector),
                                crate::js_dom_bridge::DomMutation::RemoveAttr { selector, .. } => Some(selector),
                                crate::js_dom_bridge::DomMutation::SetStyle { selector, .. } => Some(selector),
                                crate::js_dom_bridge::DomMutation::RemoveStyle { selector, .. } => Some(selector),
                                _ => None,
                            };
                            if let Some(sel) = sel
                                && let Some(node) =
                                    with_dom(|d| crate::js_dom_bridge::find_by_selector(d, sel)).flatten()
                            {
                                nodes.remove(&crate::hit_test::node_id_to_u64(node));
                            }
                        }
                        *scanned = count;
                    }
                    // 读（memo）。
                    nodes.get(&node_u64).and_then(|e| e.attrs.get(attr)).cloned()
                })
                .or_else(|| {
                    // memo miss：selector 派生 + attr-fresh consult + 回填。
                    let sel = with_dom(|d| crate::js_dom_bridge::unique_selector_for_node(d, id))
                        .flatten()
                        .filter(|s| !s.is_empty())?;
                    let v = crate::js_dom_bridge::attr_fresh_attr_read(h, m, &sel, attr);
                    PENDING_ATTR_READ_STATE.with(|slot| {
                        if let Some((kh, km, _kd, _kv, _sc, nodes)) = slot.borrow_mut().as_mut()
                            && std::sync::Arc::ptr_eq(kh, h)
                            && std::sync::Arc::ptr_eq(km, m)
                        {
                            nodes
                                .entry(node_u64)
                                .or_insert(PendingNodeAttrs {
                                    attrs: std::collections::HashMap::new(),
                                })
                                .attrs
                                .insert(attr.to_string(), v.clone());
                        }
                    });
                    Some(v)
                })
        });
        // consulted: Option<Option<String>>——外层 None = 源未注入（回落快照）；内层
        // tri = Some(v) 存在值 / None 不存在（reflected 缺省）。
        if let Some(tri) = consulted {
            // tri: Option<Option<String>>（源存在 → memo/consult tri-state）。
            // 外层 None = tri 缺失（视图漂移等）→ reflected 缺省；内层 None = absent。
            let val = tri.unwrap_or(None).unwrap_or_else(|| default.to_string());
            if let Some(s) = v8::String::new(scope, &val) {
                rv.set(s.into());
            }
            return;
        }
    }
    let val = with_dom(|d| d.get_attribute(id, attr))
        .flatten()
        .unwrap_or_else(|| default.to_string());
    if let Some(s) = v8::String::new(scope, &val) {
        rv.set(s.into());
    }
}
/// `id` setter（reflected，spec `dom-id`）：值 ToString 后 `set_attribute('id', val)`。
/// 经 [`with_dom_mut`] 写真实 DOM（更新 id_map）。**null → 空串**（spec `[LegacyNullToEmptyString]`）。
pub(super) fn native_id_setter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    value: v8::Local<v8::Value>,
    args: v8::PropertyCallbackArguments,
    _rv: v8::ReturnValue<()>,
) {
    write_reflected_attr(scope, &args, "id", value, true);
}

/// `className` setter（reflected，spec `dom-classname`）：值 ToString 后 `set_attribute('class', val)`。
/// `className` **非** `[LegacyNullToEmptyString]`（spec：plain DOMString，null→"null"）。
pub(super) fn native_class_name_setter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    value: v8::Local<v8::Value>,
    args: v8::PropertyCallbackArguments,
    _rv: v8::ReturnValue<()>,
) {
    write_reflected_attr(scope, &args, "class", value, false);
}

/// 反射属性 setter 共用：读 internal slot NodeId → 值 ToString → `Document::set_attribute(name, val)`。
///
/// `null_as_empty`：spec `[LegacyNullToEmptyString]` 的属性（id/title/lang/accessKey）传 `true`——null→""；
/// 非 LegacyNull 属性（className/dir/aria*/role）传 `false`——null 经 ToString→"null"（spec plain DOMString）。
fn write_reflected_attr(
    scope: &mut v8::PinScope,
    args: &v8::PropertyCallbackArguments,
    attr: &str,
    value: v8::Local<v8::Value>,
    null_as_empty: bool,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let val = if null_as_empty {
        local_value_to_string_null_as_empty(scope, value)
    } else {
        local_value_to_string(scope, value)
    };
    with_dom_mut(|d| d.set_attribute(id, attr, &val));
    // S-C.0：reflected setter 写记录（id 除外——身份属性补偿链权威）。
    record_reflected_attr_write(id, attr, Some(&val));
}

// ── R3155 tabIndex 反射 long 属性（spec HTML `tabindex` content ↔ `tabIndex` IDL long）──
//
// 与 string 反射（id/className/aria*）不同——`tabIndex` 反射 `long`（i32）类型：
// - **getter**：解析 `tabindex` content 属性为整数（HTML「rules for parsing integers」，缺省/非法 → -1）。
//   headless 简化：spec 当元素为原生可聚焦候选时默认返 0、否则 -1，此处统一退化 -1（无原生可聚焦性判定，
//   匹配 `<div>`/`<span>` 等通用元素的实际行为——`document.createElement('div').tabIndex === -1`）。
// - **setter**：值经 V8 ToInt32 强转（spec long setter 经 ToInt32：NaN→0、3.7→3、"12"→12）→
//   写 `tabindex` content 属性为整数字符串。
//
// **a11y 相关**：补充 R3148 焦点工作（focus/blur + activeElement）——`tabIndex` 是程序化控制焦点序的
// 核心属性（FocusManager Tab 导航排序依赖 tabindex 值；0=自然序、正值=显式序、-1=可聚焦但不在 Tab 序）。

/// HTML「rules for parsing integers」简化版：去首尾 ASCII 空白 + 可选 `+`/`-` + 前导 ASCII 数字 → i32。
/// 无数字 / 仅符号 → None；溢出 clamp 至 i32 边界（spec：超 ±2147483647 截断至边界）。遇首个非数字停
/// （spec「collect sequence of ASCII digits」），故 `"12abc"` → `12`。
fn parse_html_integer(s: &str) -> Option<i32> {
    let s = s.trim();
    let bytes = s.as_bytes();
    let (sign, rest) = match bytes.first() {
        Some(b'+') => (1i64, &bytes[1..]),
        Some(b'-') => (-1i64, &bytes[1..]),
        _ => (1i64, bytes),
    };
    if rest.is_empty() || !rest[0].is_ascii_digit() {
        return None;
    }
    let end = rest.iter().position(|b| !b.is_ascii_digit()).unwrap_or(rest.len());
    let num_str = std::str::from_utf8(&rest[..end]).ok()?;
    // i64 解析（避免 usize 前导零 OK）后 clamp 至 i32（spec 溢出截断至 ±2147483647）。
    let n: i64 = num_str.parse().ok()?;
    let n = sign.saturating_mul(n);
    Some(n.clamp(i32::MIN as i64, i32::MAX as i64) as i32)
}

/// `tabIndex` getter（spec HTML `tabIndex`，`tabindex` content 反射 long）：解析 content 属性为整数
/// （HTML 整数解析）；缺省 / 非法 → -1（headless 简化：无原生可聚焦性判定，统一默认 -1）。
pub(super) fn native_tab_index_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let idx = with_dom(|d| d.get_attribute(id, "tabindex"))
        .flatten()
        .and_then(|s| parse_html_integer(&s))
        .unwrap_or(-1);
    rv.set(v8::Integer::new(scope, idx).into());
}

/// `tabIndex` setter：值经 V8 ToInt32 强转（spec long setter）→ 写 `tabindex` content 属性为整数字符串。
/// ToInt32：NaN→0、布尔/字符串→数值（经 JS Number 强转）、3.7→3。
pub(super) fn native_tab_index_setter(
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
    // ToInt32 强转；NaN/undefined → 0（int32_value 返 0）。
    let n = value.int32_value(scope).unwrap_or(0);
    with_dom_mut(|d| d.set_attribute(id, "tabindex", &n.to_string()));
}

// ── R3156 hidden 反射 boolean 属性（spec HTML `hidden` content ↔ `hidden` IDL boolean）──
//
// 第三种反射子类型——`hidden` 反射 `boolean`（与 string id/className/aria*、long tabIndex 均不同）：
// - **getter**：`hidden` content 属性在且值非 `"until-found"` → true（spec：boolean 属性在 = true；
//   `"until-found"` 为独立「hidden until found」状态，IDL getter 返 false）。缺省 → false。
// - **setter**：值经 V8 ToBoolean 强转（spec boolean setter）→ true 设 `hidden` content 属性为 `""`
//   （boolean content 属性空串 = 存在）、false 移除属性。
//
// `el.hidden = true/false` 是现代代码高频（条件显隐组件），且 `hidden` content 属性经 UA 样式表映射
// `display: none`（layout/渲染相关）——native 反射补 spec 合规 boolean 属性面。

/// `hidden` getter（spec HTML `hidden`，content 反射 boolean）：`hidden` 属性在且值非 `"until-found"`
/// → true；缺省 → false。
pub(super) fn native_hidden_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let hidden = with_dom(|d| d.get_attribute(id, "hidden"))
        .flatten()
        .is_some_and(|v| v != "until-found");
    rv.set(v8::Boolean::new(scope, hidden).into());
}

/// `hidden` setter：值经 V8 ToBoolean 强转（spec boolean setter）→ true 设 `hidden` 属性为 `""`、
/// false 移除属性。ToBoolean：`""`/0/NaN/null/undefined → false，余真值 → true。
pub(super) fn native_hidden_setter(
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
    let v = value.boolean_value(scope);
    with_dom_mut(|d| {
        if v {
            d.set_attribute(id, "hidden", ""); // boolean content 属性空串 = 存在
        } else {
            d.remove_attribute(id, "hidden");
        }
    });
}

// ── R3167 contentEditable 枚举反射 + isContentEditable / spellcheck 继承走查 ──
//
// 第四/五种反射子类型——`contentEditable` 反射**枚举**属性（spec HTML `contenteditable`），
// `spellcheck` 反射**带继承的 boolean**（spec HTML `spellcheck`，IDL boolean 经继承走查）：
// - **contentEditable getter**：返 "true" / "false" / "inherit"（content 属性 keyword ""/"true"/"false"，
//   缺省/非法/"inherit" → "inherit" 状态，ASCII 大小写不敏感）。
// - **contentEditable setter**：值 ASCII 大小写不敏感为 "true"→设 "true"、"false"→设 "false"、
//   "inherit"→移除属性；其它 → 抛 SyntaxError（spec `dom-contenteditable` setter）。
// - **isContentEditable getter**：沿祖先链（含 self）找最近显式 true/false contenteditable 状态——
//   最近为 true → 真（可编辑），false → 假，无显式 → 假（spec 编辑宿主简化）。
// - **spellcheck getter/setter**：boolean getter 经同款继承走查（最近显式 true→true / false→false /
//   无→false），setter ToBoolean 强转设 "true"/"false"。
//
// `contentEditable` / `isContentEditable` 是富文本编辑器（contenteditable 高频 API）核心；`spellcheck`
// 为输入控件拼写检查开关。共享 [`nearest_enumerated_ancestor`] 走查助手（isContentEditable + spellcheck 复用）。

/// 沿祖先链（含 `id` 自身）找最近的「显式 true/false」`attr` 枚举值。
///
/// 用于 `isContentEditable` / `spellcheck` 的**继承走查**：返最近的 ancestor（含 self）的 content
/// 属性是否 ASCII 大小写不敏感匹配 "true"（→ `Some(true)`）或 "false"（→ `Some(false)`）。
/// 其它值（incl 缺省 / "inherit" / garbage）→ 视为 inherit 状态，继续向上。无显式 → `None`。
///
/// **R3187 空串 keyword**：spec HTML `contenteditable`/`spellcheck` 为枚举属性，关键字为「空串、true、
/// false」——**空串与 `true` 同映射 true 状态**（故 `contenteditable=""` 是经典可编辑元素写法，等价
/// `contenteditable="true"`）。故空串亦返 `Some(true)`（非 inherit）。`false` 状态仍需显式 "false"。
fn nearest_enumerated_ancestor(doc: &zero_dom::Document, id: NodeId, attr: &str) -> Option<bool> {
    let mut cur = Some(id);
    while let Some(cid) = cur {
        if let Some(v) = doc.get_attribute(cid, attr) {
            // 空串 keyword → true 状态（spec：空串与 "true" 同映射）。case-insensitive "true" 同。
            if v.is_empty() || v.eq_ignore_ascii_case("true") {
                return Some(true);
            }
            if v.eq_ignore_ascii_case("false") {
                return Some(false);
            }
            // "inherit" / 非法 → inherit 状态，继续向上走查。
        }
        cur = doc.parent_node(cid);
    }
    None
}

/// `contentEditable` getter（spec HTML `dom-contenteditable`）：枚举属性 → "true"/"false"/"inherit"。
pub(super) fn native_content_editable_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    // 闭包内完成枚举状态求值，返 &'static str（with_dom 包装为 Option<&'static str>，
    // 外层 None = 无 DOM 源 → 留 undefined）。
    let val: Option<&str> = with_dom(|d| {
        match d.get_attribute(id, "contenteditable").as_deref() {
            // R3187：空串 keyword → true 状态（spec：空串与 "true" 同映射 true 状态）。
            Some(s) if s.is_empty() || s.eq_ignore_ascii_case("true") => "true",
            Some(s) if s.eq_ignore_ascii_case("false") => "false",
            // "inherit" / 缺省 / 非法 → "inherit" 状态（spec 枚举属性默认 inherit）。
            _ => "inherit",
        }
    });
    if let Some(s) = val.and_then(|s| v8::String::new(scope, s)) {
        rv.set(s.into());
    }
}

/// `contentEditable` setter（spec HTML `dom-contenteditable`）：值 ASCII 大小写不敏感匹配
/// "true"→设 "true"、"false"→设 "false"、"inherit"→移除属性；其它 → 抛 SyntaxError。
pub(super) fn native_content_editable_setter(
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
    let v = local_value_to_string(scope, value);
    with_dom_mut(|d| {
        if v.eq_ignore_ascii_case("true") {
            d.set_attribute(id, "contenteditable", "true");
        } else if v.eq_ignore_ascii_case("false") {
            d.set_attribute(id, "contenteditable", "false");
        } else if v.eq_ignore_ascii_case("inherit") {
            d.remove_attribute(id, "contenteditable");
        } else {
            // spec：非法值抛 SyntaxError（"An invalid or illegal string was specified"）。
            if let Some(msg) = v8::String::new(scope, "An invalid or illegal string was specified") {
                scope.throw_exception(v8::Exception::syntax_error(scope, msg));
            }
        }
    });
}

/// `isContentEditable` getter（spec HTML `dom-iscontenteditable`）：沿祖先链继承走查——
/// 最近显式 contenteditable=true → 真，false → 假，无显式 → 假（缺省不可编辑）。
pub(super) fn native_is_content_editable_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let editable = with_dom(|d| nearest_enumerated_ancestor(d, id, "contenteditable"))
        .flatten()
        .unwrap_or(false);
    rv.set(v8::Boolean::new(scope, editable).into());
}

/// `spellcheck` getter（spec HTML `dom-spellcheck`）：带继承的 boolean——沿祖先链走查最近显式
/// spellcheck=true→true / false→false / 无显式→false（headless 简化：缺省 false，spec 实际依赖
/// 可编辑性默认 true）。
pub(super) fn native_spellcheck_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let sp = with_dom(|d| nearest_enumerated_ancestor(d, id, "spellcheck"))
        .flatten()
        .unwrap_or(false);
    rv.set(v8::Boolean::new(scope, sp).into());
}

/// `spellcheck` setter：值经 V8 ToBoolean 强转 → true 设 `spellcheck="true"`、false 设 `"false"`。
pub(super) fn native_spellcheck_setter(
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
    let v = value.boolean_value(scope);
    with_dom_mut(|d| d.set_attribute(id, "spellcheck", if v { "true" } else { "false" }));
}

// ── R3157 通用字符串反射属性（spec HTML title/lang/dir/accessKey 等，IDL 名 = content 名小写）──
//
// title/lang/dir/accessKey 等「IDL 名 = content 属性名（小写）」的字符串反射属性共用一对 getter/setter
//（镜像 R3153 aria* name-dispatch 模式，但映射为 to_ascii_lowercase——accessKey→accesskey，余 identity）。
// 复用既有 [`read_reflected_attr`] / [`write_reflected_attr`]（缺省 ""），零 per-attr 逻辑。

/// `title`/`lang`/`dir`/`accessKey` 等字符串反射 getter：accessor name（IDL 名）经 to_ascii_lowercase →
/// content 属性名 → [`read_reflected_attr`]（缺省 ""）。
pub(super) fn native_string_reflected_getter(
    scope: &mut v8::PinScope,
    name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let attr = name_to_content_attr(scope, name);
    read_reflected_attr(scope, &args, &attr, "", &mut rv);
}

/// 字符串反射 setter：accessor name → 小写 content 名 → [`write_reflected_attr`]（值 ToString）。
/// title/lang/accessKey 为 spec `[LegacyNullToEmptyString]`（null→""），`dir` 为 enumerated **非**
/// LegacyNull（null→"null"）。按 content 名判定（dir 唯一非 LegacyNull）。
pub(super) fn native_string_reflected_setter(
    scope: &mut v8::PinScope,
    name: v8::Local<v8::Name>,
    value: v8::Local<v8::Value>,
    args: v8::PropertyCallbackArguments,
    _rv: v8::ReturnValue<()>,
) {
    let attr = name_to_content_attr(scope, name);
    let null_as_empty = attr != "dir";
    write_reflected_attr(scope, &args, &attr, value, null_as_empty);
}

/// `dir` 反射 getter（spec HTML https://html.spec.whatwg.org/multipage/dom.html#the-dir-attribute）。
///
/// `dir` 为 **enumerated** attribute（关键字 `ltr`/`rtl`/`auto`），区别于 title/lang/accessKey 的 plain
/// DOMString 反射——getter 不可直读 content 属性：① ASCII case-insensitive 命中关键字 → 返规范小写（`<div
/// dir="RTL">` → `"rtl"`）；② missing 或 invalid（`"null"`/`"foo"`/`""` 等，spec invalid value default 与
/// missing value default 均为空串）→ 返 `""`。setter 复用 plain 字符串反射 setter（`dir` 非 LegacyNull，
/// `el.dir=null` 写内容属性 `"null"`，getter 随后返空串 = invalid）。闭合 R3185 已知限制①。
pub(super) fn native_dir_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let val = with_dom(|d| d.get_attribute(id, "dir"))
        .flatten()
        // ASCII case-insensitive 关键字匹配（spec enumerated attribute）：命中 → 规范小写，余丢弃（→ 空串）。
        .filter(|s| matches!(s.to_ascii_lowercase().as_bytes(), b"ltr" | b"rtl" | b"auto"))
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if let Some(s) = v8::String::new(scope, &val) {
        rv.set(s.into());
    }
}

/// accessor name（IDL 名）→ content 属性名（HTML content 属性小写约定，故 to_ascii_lowercase：
/// accessKey→accesskey，title/lang/dir identity）。非 string 名 → 空串（不应发生）。
fn name_to_content_attr(scope: &mut v8::PinScope, name: v8::Local<v8::Name>) -> String {
    if let Ok(s) = v8::Local::<v8::String>::try_from(name) {
        s.to_rust_string_lossy(scope).to_ascii_lowercase()
    } else {
        String::new()
    }
}

// ── R3157 inert 反射 boolean 属性（spec HTML `inert` content ↔ `inert` IDL boolean）──
//
// `inert` 为纯 boolean content 属性（区别 hidden：无 until-found 状态）——getter 存在性判定（属性在 →
// true）、setter ToBoolean 强转 set ""/remove。`el.inert = true` 使整个子树非交互（焦点/编辑/-selection
// 禁用，UA 样式 `pointer-events: none` 等价），a11y/交互高频（modal 对话框背景 inert）。

/// `inert` getter（spec HTML `inert`，content 反射 boolean）：`inert` content 属性在 → true；缺省 → false。
/// 区别 [`native_hidden_getter`]：inert 无 until-found 状态，纯存在性判定。
pub(super) fn native_inert_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let inert = with_dom(|d| d.get_attribute(id, "inert")).flatten().is_some();
    rv.set(v8::Boolean::new(scope, inert).into());
}

/// `inert` setter：值经 V8 ToBoolean 强转（spec boolean setter）→ true 设 `inert` 属性为 `""`、
/// false 移除属性。
pub(super) fn native_inert_setter(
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
    let v = value.boolean_value(scope);
    with_dom_mut(|d| {
        if v {
            d.set_attribute(id, "inert", "");
        } else {
            d.remove_attribute(id, "inert");
        }
    });
}

// ── R3158 draggable 反射 enumerated-boolean 属性（spec HTML `draggable`）──
//
// 第四种反射子类型——`draggable` 为 enumerated content 属性（关键字 `"true"`/`"false"`），IDL 反射为
// `boolean`。区别 pure-boolean（hidden/inert，content 属性为空串存在性）：enumerated content 属性取字面
// `"true"`/`"false"` 值。
// - **getter**（R3188）：关键字 true/false ASCII case-insensitive（`draggable="TRUE"` → true 状态）；
//   缺省/非法 → auto 状态 → [`default_draggable`]（spec/Chrome：`img`/`audio`/`video`/`a[href]` 默认可拖拽，余 false）。
// - **setter**：值经 V8 ToBoolean 强转 → 写 content 属性为 `"true"`/`"false"` **字面串**（区别 pure-boolean
//   写空串）——enumerated 属性值是关键字字符串而非存在性。
//
// `el.draggable = true/false` 是 DnD（drag-and-drop）高频；native 反射补 enumerated→boolean 反射类型。

// `default_draggable` / getter 状态判定移至 [`crate::drag_source`]（core 面，dnd-compat M3
// 命中快照与反射共用同一语义源）。

/// `draggable` getter（spec HTML `draggable`，enumerated content 反射 boolean）：关键字 true/false
/// ASCII case-insensitive（`draggable="TRUE"` → true 状态）；缺省/非法 → auto 状态 → 默认可拖判定。
pub(super) fn native_draggable_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let draggable = with_dom(|d| crate::drag_source::element_draggable(d, id)).unwrap_or(false);
    rv.set(v8::Boolean::new(scope, draggable).into());
}

/// `draggable` setter：值经 V8 ToBoolean 强转 → 写 content 属性为 `"true"`/`"false"` 字面串
///（区别 pure-boolean 写空串——enumerated 属性值为关键字字符串）。
pub(super) fn native_draggable_setter(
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
    let lit = if value.boolean_value(scope) { "true" } else { "false" };
    with_dom_mut(|d| d.set_attribute(id, "draggable", lit));
}

// ── R3153 aria* / role 反射属性（spec WAI-ARIA IDL reflection）──
//
// aria* IDL 属性 ↔ content 属性反射：`el.ariaLabel` ↔ `aria-label`、`el.ariaLabelledBy` ↔
// `aria-labelledby`、`el.role` ↔ `role`。与 camelCase→kebab **不同**：aria 前缀后整体小写单 hyphen
//（`ariaLabelledBy`→`aria-labelledby` 非 `aria-labelled-by`），因 ARIA content 属性名为预定义集合。
// **共用一对 getter/setter**——accessor `name` 参即注册名（ariaLabel/role/...），经 [`idl_to_attr`]
// 转 content 属性名后复用 [`read_reflected_attr`] / [`write_reflected_attr`]（零 per-attr 逻辑重复）。

/// aria*/role IDL 名 → content 属性名：`ariaLabel`→`aria-label`、`ariaLabelledBy`→`aria-labelledby`、
/// `role`→`role`。aria 前缀（4 字符）后跟大写 → `aria-` + 小写(余)；否则原样（role）。
fn idl_to_attr(idl: &str) -> String {
    if idl == "role" {
        return "role".into();
    }
    if let Some(rest) = idl.strip_prefix("aria")
        && rest.chars().next().is_some_and(|c| c.is_ascii_uppercase())
    {
        return format!("aria-{}", rest.to_ascii_lowercase());
    }
    idl.into()
}

/// aria*/role 反射 getter（spec WAI-ARIA IDL reflection）：name 参即 IDL 名（ariaLabel/role/...）→
/// [`idl_to_attr`] 转 content 属性名 → [`read_reflected_attr`]（缺省 `""`）。
pub(super) fn native_aria_reflected_getter(
    scope: &mut v8::PinScope,
    name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let attr = name_to_attr(scope, name);
    read_reflected_attr(scope, &args, &attr, "", &mut rv);
}

/// aria*/role 反射 setter：name 参即 IDL 名 → content 属性名 → [`write_reflected_attr`]（值 ToString）。
/// aria*/role 为 spec plain DOMString **非** `[LegacyNullToEmptyString]`（null→"null"）。
pub(super) fn native_aria_reflected_setter(
    scope: &mut v8::PinScope,
    name: v8::Local<v8::Name>,
    value: v8::Local<v8::Value>,
    args: v8::PropertyCallbackArguments,
    _rv: v8::ReturnValue<()>,
) {
    let attr = name_to_attr(scope, name);
    write_reflected_attr(scope, &args, &attr, value, false);
}

/// accessor `name` 参 → IDL 名 → [`idl_to_attr`] content 属性名。非 string 名 → 原样（不应发生）。
fn name_to_attr(scope: &mut v8::PinScope, name: v8::Local<v8::Name>) -> String {
    if let Ok(s) = v8::Local::<v8::String>::try_from(name) {
        idl_to_attr(&s.to_rust_string_lossy(scope))
    } else {
        String::new()
    }
}

// ── 方法回调（Element 上：getAttribute / hasAttribute / setAttribute / removeAttribute）──

/// `getAttribute(name)`：读 internal slot NodeId → `Document::get_attribute`。
/// spec `dom-element-getattribute`：缺省/非 Element → `null`。
///
/// S-B 扩展（native-dom-routing-rfc §5.1 B-0）：非身份属性名经 attr-fresh 视图
/// consult（pending overlay 集成——shim 写后 drain 前读到 pending 值）。身份属性
/// id 与 consult 未命中（视图无此元素/属性）回落快照读（null 语义不变）。
pub(super) fn native_get_attribute_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        return;
    };
    let name = string_arg(scope, &args, 0);
    // S-B：非身份属性名 pending consult（read_reflected_attr 同族语义；null-for-absent
    // 与快照路径一致）。
    if name != "id" {
        let sel = with_dom(|d| crate::js_dom_bridge::unique_selector_for_node(d, id))
            .flatten()
            .filter(|s| !s.is_empty());
        if let Some(sel) = sel {
            let consulted =
                with_pending_attr_read_source(|h, m| crate::js_dom_bridge::attr_fresh_attr_read(h, m, &sel, &name));
            if let Some(tri) = consulted {
                match tri {
                    Some(v) => {
                        if let Some(s) = v8::String::new(scope, &v) {
                            rv.set(s.into());
                        }
                    }
                    None => rv.set(v8::null(scope).into()),
                }
                return;
            }
        }
    }
    let val = with_dom(|d| d.get_attribute(id, &name)).flatten();
    match val {
        Some(v) => {
            if let Some(s) = v8::String::new(scope, &v) {
                rv.set(s.into());
            }
        }
        None => rv.set(v8::null(scope).into()),
    }
}

/// `hasAttribute(name)`：读 internal slot NodeId → `Document::has_attribute` → `v8::Boolean`。
/// spec `dom-element-hasattribute`。
pub(super) fn native_has_attribute_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        return;
    };
    let name = string_arg(scope, &args, 0);
    let has = with_dom(|d| d.has_attribute(id, &name)).unwrap_or(false);
    rv.set(v8::Boolean::new(scope, has).into());
}

/// `setAttribute(name, value)`：读 internal slot NodeId → 两参 ToString →
/// `Document::set_attribute`（更新 id_map 当 name=='id'）。spec `dom-element-setattribute`
/// 返 `undefined`（留 ReturnValue 默认）。非 native element `this` → no-op。
///
/// R3267 S5d：custom 元素的 attributeChangedCallback 派发——mutation 前读 oldVal + tag，
/// mutation 后桥接 JS（`__zw_native_ce_notify_attr_change`，复用 polyfill `_ce_dispatchAttrChange`
/// 查 observedAttributes + 值真变判定，this=native 实例）。native_dom 路径绕过 polyfill setAttribute
/// trap，故需此桥接（同 S5c connect 模式）。
pub(super) fn native_set_attribute_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        return;
    };
    let name = string_arg(scope, &args, 0);
    let value = string_arg(scope, &args, 1);
    // S5d：mutation 前读 oldVal + tag（custom 元素才需派发；非 custom tag 仍读但 JS 侧 registry 查询过滤）。
    let (old_val, tag) = super::custom_elements::read_attr_change_context(id, &name);
    with_dom_mut(|d| d.set_attribute(id, &name, &value));
    // S-C.0：写记录（selector 域 mutation——renderer drain apply 消费契约同 shim 写面）。
    record_attr_write(id, &name, Some(&value));
    super::custom_elements::notify_attribute_change(scope, id, &name, old_val.as_deref(), Some(&value), tag.as_deref());
}

/// `removeAttribute(name)`：读 internal slot NodeId → `Document::remove_attribute`（name=='id'
/// 时清 id_map）。spec `dom-element-removeattribute` 返 `undefined`。
///
/// R3267 S5d：custom 元素 attributeChangedCallback 派发（newVal=null），同 [`native_set_attribute_invoke`]。
pub(super) fn native_remove_attribute_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        return;
    };
    let name = string_arg(scope, &args, 0);
    // S5d：mutation 前读 oldVal + tag（remove newVal=null）。
    let (old_val, tag) = super::custom_elements::read_attr_change_context(id, &name);
    with_dom_mut(|d| d.remove_attribute(id, &name));
    // S-C.0：移除记录（RemoveAttr 变体——布尔属性存在性语义与 shim RemoveAttrOnHandle 同族）。
    record_attr_write(id, &name, None);
    super::custom_elements::notify_attribute_change(scope, id, &name, old_val.as_deref(), None, tag.as_deref());
}

/// `toggleAttribute(name, force?)`：spec `dom-element-toggleattribute`——切换属性存在性，返切换后是否在。
/// force 缺省：在→移除返 false、不在→设空串 `""` 返 true（toggle 语义）；force 给定：force=true →
/// 确保在（不在则设 `""`）返 true、force=false → 确保移除（在则移除）返 false。
/// 经 [`with_dom_mut`] `has_attribute` + `set_attribute("")` / `remove_attribute`；幂等（已目标态不冗余写）。
/// 注：toggleAttribute 添加属性时值为 `""`（spec），非 `"true"` 或属性名（区别于旧 HTML boolean attr）。
pub(super) fn native_toggle_attribute_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        return;
    };
    let name = string_arg(scope, &args, 0);
    let force_defined = !args.get(1).is_undefined();
    let force = force_defined && args.get(1).boolean_value(scope);
    // S5d：mutation 前读 oldVal + tag（custom 元素 attr change 派发用）。
    let (old_val, tag) = super::custom_elements::read_attr_change_context(id, &name);
    // mutation 返 (now_present, changed_to: Option<Option<&str>>——Some(Some(v))=set v, Some(None)=removed, None=未变)。
    let (now_present, changed_to) = with_dom_mut(|d| {
        let has = d.has_attribute(id, &name);
        // force 缺省 → toggle（want = !has）；force 给定 → want = force（ensure present/absent）。
        let want = if force_defined { force } else { !has };
        if want {
            if !has {
                d.set_attribute(id, &name, ""); // 添加时值为空串（spec）
                (true, Some(Some("")))
            } else {
                (true, None) // 已在，无变
            }
        } else if has {
            d.remove_attribute(id, &name);
            (false, Some(None))
        } else {
            (false, None) // 已不在，无变
        }
    })
    .unwrap_or((false, None));
    // S5d：attr 真变才派发（同 setAttribute/removeAttribute 桥接）。
    if let Some(new_val) = changed_to {
        super::custom_elements::notify_attribute_change(scope, id, &name, old_val.as_deref(), new_val, tag.as_deref());
    }
    rv.set(v8::Boolean::new(scope, now_present).into());
}

/// `hasAttributes()`（spec `dom-element-hasattributes`）：元素是否有任意属性（经
/// `Document::attribute_names` 非空判定）→ `v8::Boolean`。
pub(super) fn native_has_attributes_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        return;
    };
    let has = with_dom(|d| !d.attribute_names(id).is_empty()).unwrap_or(false);
    rv.set(v8::Boolean::new(scope, has).into());
}

/// `getAttributeNames()`（spec `dom-element-getattributenames`）：元素全部属性名（文档序）→
/// V8 Array of 字符串（空属性集 → 空 Array）。经 `Document::attribute_names`。
pub(super) fn native_get_attribute_names_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        return;
    };
    let names: Vec<String> = with_dom(|d| d.attribute_names(id)).unwrap_or_default();
    let arr = v8::Array::new(scope, names.len() as i32);
    for (i, name) in names.into_iter().enumerate() {
        if let Some(s) = v8::String::new(scope, &name) {
            let _ = arr.set_index(scope, i as u32, s.into());
        }
    }
    rv.set(arr.into());
}

// ── 元素子树作用域查询（element.querySelector(-all)，注册于 Element 模板）──
// 区别于 global `__zw_native_query_selector(-all)`（factories 子模块，R3118）。

/// `element.querySelector(sel)`：spec `dom-parentnode-queryselector`（**元素子树作用域**）——
/// 元素**后代**中首个匹配 → native 对象。区别于文档级 [`factories::native_query_selector_invoke`]：
/// root = `args.this()` 元素 NodeId，且**排除元素自身**（dom `query_selector_all` 含 root 候选，
/// spec descendants-only，镜像 polyfill `query_match_in_subtree` 的 `.filter(|n| *n != root)`）。
///
/// 经 `query_selector_all` + filter + first 取首个后代（比 polyfill `query_selector` + filter 更
/// 正确：后者若元素自身匹配则返 None，本实现继续找首个后代）。
/// OPTIMIZATION: 当前 collect-all-then-first；超大子树可短路（find_first_matching 跳 root）。
/// 无匹配 / 空 / 非法 → `null`；非 native element `this` → `undefined`（getter 一致）。
pub(super) fn native_element_query_selector_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(root) = read_node_id(scope, &this) else {
        return;
    };
    let sel = string_arg(scope, &args, 0);
    let id: Option<NodeId> = with_dom(|d| d.query_selector_all(root, sel.trim()))
        .unwrap_or_default()
        .into_iter()
        .find(|id| *id != root);
    match id {
        Some(id) => {
            if let Some(obj) = get_or_create_native_element(scope, id) {
                rv.set(obj.into());
            }
        }
        None => rv.set(v8::null(scope).into()),
    }
}

/// `element.querySelectorAll(sel)`：spec `dom-parentnode-queryselectorall`（**元素子树作用域**）——
/// 元素**后代**全部匹配 → V8 `Array` of native 对象（文档序，排除元素自身）。非 native element
/// `this` → 空 `Array`（避免 `.length` 访问报错）。
pub(super) fn native_element_query_selector_all_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(root) = read_node_id(scope, &this) else {
        rv.set(v8::Array::new(scope, 0).into());
        return;
    };
    let sel = string_arg(scope, &args, 0);
    let ids: Vec<NodeId> = with_dom(|d| d.query_selector_all(root, sel.trim()))
        .unwrap_or_default()
        .into_iter()
        .filter(|id| *id != root)
        .collect();
    let arr = v8::Array::new(scope, ids.len() as i32);
    for (i, id) in ids.into_iter().enumerate() {
        if let Some(obj) = get_or_create_native_element(scope, id) {
            let _ = arr.set_index(scope, i as u32, obj.into());
        }
    }
    rv.set(arr.into());
}

/// `element.matches(selector)`（spec `dom-element-matches`）：本元素是否匹配选择器 → bool。
/// 复合选择器（tag/`*`/`#id`/`.class`/`[attr]`+运算符/伪类）；组合器不支持（best-effort，
/// 见 `Document::matches`）。非 native element `this` → false（spec matches 仅 Element）。
pub(super) fn native_element_matches_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        rv.set(v8::Boolean::new(scope, false).into());
        return;
    };
    let sel = string_arg(scope, &args, 0);
    let m = with_dom(|d| d.matches(id, sel.trim())).unwrap_or(false);
    rv.set(v8::Boolean::new(scope, m).into());
}

/// `element.closest(selector)`（spec `dom-element-closest`）：本元素 + 祖先链首个匹配选择器的节点
/// → native 元素或 `null`。复合选择器（同 [`native_element_matches_invoke`]）；无匹配 / 非法 → `null`。
pub(super) fn native_element_closest_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let this = args.this();
    let Some(id) = read_node_id(scope, &this) else {
        rv.set(v8::null(scope).into());
        return;
    };
    let sel = string_arg(scope, &args, 0);
    let found = with_dom(|d| d.closest(id, sel.trim())).flatten();
    match found {
        Some(fid) => {
            if let Some(obj) = get_or_create_native_element(scope, fid) {
                rv.set(obj.into());
            }
        }
        None => rv.set(v8::null(scope).into()),
    }
}

/// `children` getter（spec `dom-parentnode-children`）：元素**子元素**（跳过文本/注释）
/// → V8 Array of native 对象（文档序）。非 Element 子节点不返（native 仅 Element 对象；
/// `childNodes` 含文本/注释需 native 非 Element 节点，后续切片）。
pub(super) fn native_children_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let child_ids: Vec<NodeId> = with_dom(|d| {
        d.child_nodes(id)
            .into_iter()
            .filter(|c| d.get(*c).is_some_and(|n| matches!(n.kind, NodeKind::Element(_))))
            .collect()
    })
    .unwrap_or_default();
    let arr = v8::Array::new(scope, child_ids.len() as i32);
    for (i, cid) in child_ids.into_iter().enumerate() {
        if let Some(obj) = get_or_create_native_element(scope, cid) {
            let _ = arr.set_index(scope, i as u32, obj.into());
        }
    }
    rv.set(arr.into());
}

// ── innerHTML / outerHTML 序列化 getter（spec `dom-element-innerhtml` / `-outerhtml`）──

/// `innerHTML` getter（spec `dom-element-innerhtml`）：子节点 `outer_html` 拼接（markup 序列化）。
pub(super) fn native_inner_html_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let html = with_dom(|d| {
        let mut s = String::new();
        for child in d.child_nodes(id) {
            s.push_str(&d.outer_html(child));
        }
        s
    })
    .unwrap_or_default();
    if let Some(s) = v8::String::new(scope, &html) {
        rv.set(s.into());
    }
}

/// `outerHTML` getter（spec `dom-element-outerhtml`）：本元素 `outer_html`（含自身 tag）。
pub(super) fn native_outer_html_getter(
    scope: &mut v8::PinScope,
    _name: v8::Local<v8::Name>,
    args: v8::PropertyCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let holder = args.holder();
    let Some(id) = read_node_id(scope, &holder) else {
        return;
    };
    let html = with_dom(|d| d.outer_html(id)).unwrap_or_default();
    if let Some(s) = v8::String::new(scope, &html) {
        rv.set(s.into());
    }
}

// ── innerHTML / outerHTML setter（spec `dom-element-innerhtml` / `-outerhtml`，R3123）──
//
// 闭合 R3113 getter-only 限制：复用 polyfill 路径既有 fragment parse + 子树深拷贝（
// `crate::js_dom_bridge::replace_inner_html` / `replace_outer_html_node`），经 [`with_dom_mut`]
// 写真实 live Document。native 写触发重渲染由 webview `sync_render_after_native_dom`（R3108）
// 拾取——live Document 序列化后与 cached_html 比，变则重绘。
//
// 错误：outerHTML setter 对无父元素（文档根）抛 DOMException 是 spec 行为，但 native 路径尚无
// 异常传递（RFC §3.4 后续）；当前失败记 tracing::warn + no-op（不静默吞，便于排障）。innerHTML
// 极少失败（仅 remove/append 节点级错误）。

/// `innerHTML` setter（spec `dom-element-innerhtml`）：值 ToString 后清空元素现有子节点，
/// 解析 HTML 片段，深拷贝顶层节点追加。复用 [`crate::js_dom_bridge::replace_inner_html`]。
/// **null → 空串**（spec `LegacyNullToEmptyString`：`el.innerHTML=null` 清子，非写 "null" 文本）。
pub(super) fn native_inner_html_setter(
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
    let html = local_value_to_string_null_as_empty(scope, value);
    let res = with_dom_mut(|d| crate::js_dom_bridge::replace_inner_html(d, id, &html));
    if let Some(Err(e)) = res {
        tracing::warn!(error = %e, "native innerHTML setter failed");
    }
    // S-C.0 写面：selector 域 SetInnerHtml mutation 记录（与 attr 写同漏斗模式——
    // renderer drain apply 消费契约同 shim 写面；unique selector 可解析时入队）。
    let sel = with_dom(|d| crate::js_dom_bridge::unique_selector_for_node(d, id))
        .flatten()
        .filter(|s| !s.is_empty());
    if let Some(sel) = sel {
        record_mutation(crate::js_dom_bridge::DomMutation::SetInnerHtml { selector: sel, html });
    }
}

/// `outerHTML` setter（spec `dom-element-outerhtml`）：值 ToString 后把元素整体替换为解析的
/// 片段顶层节点（在父节点中、目标位置前逐个插入，再移除目标自身）。需父节点（文档根无父 →
/// 失败）。复用 [`crate::js_dom_bridge::replace_outer_html_node`]。
/// **null → 空串**（spec `LegacyNullToEmptyString`：`el.outerHTML=null` 移除自身，非替换为 "null" 文本）。
pub(super) fn native_outer_html_setter(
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
    let html = local_value_to_string_null_as_empty(scope, value);
    let res = with_dom_mut(|d| crate::js_dom_bridge::replace_outer_html_node(d, id, &html));
    if let Some(Err(e)) = res {
        tracing::warn!(error = %e, "native outerHTML setter failed");
    }
}
