//! selectedcontent 解析期初始化（s324，html-semantics M2 切片）。
//!
//! spec：HTML Standard #the-selectedcontent-element（whatwg/html #9799 谱系）——
//! `<selectedcontent>` 反映所属 select 当前选中 option 的内容快照。
//!
//! 文档解析完成后对每个 select 元素运行一次初始化：按**解析期 selectedness 模型**
//! （dirtiness 恒 false，selectedness 全由 `selected` 内容属性 + setting 回落推导）
//! 找出选中 option，把其子节点深克隆进该 select 的每个 **enabled** selectedcontent
//! 后代（replace-all 语义：先清空后追加克隆）；无选中 option 时清空。
//!
//! 时点（刀k510 起双面）：权威面为解析期 pop 钩——spec「When an option element is
//! popped off the stack of open elements of an HTML parser or XML parser, the user
//! agent must run maybe clone an option into selectedcontent」在 option 出栈时刻逐个
//! 结账。AAA 案 option 子树会在出栈前后被搬移/清空（selectedcontent-parser-removal
//! -script-runs-once / csp-strict-dynamic 六测钉面），解析末批量取不到 pop 时点内容
//! ——pop 钩面 [`maybe_clone_on_option_pop`] 由 [`crate::parser::DomBuilder::pop`]
//! 直调，option 内容按出栈时刻快照克隆。html5ever 0.38 原生 maybe_clone 钩仅
//! `</option>` 显式单臂触达（上游 #712 半补丁），刀k510 把树构建器全部出栈路径
//! 补全为 `sink.pop` 漏斗（pop_until 族 / AAA 移除与 truncate / process_end_tag_in_body
//! / 外来内容 truncate）后收口；EOF 未闭合元素由 TreeBuilder `end()` drain 逆序
//! 逐个过漏斗，天然覆盖。`</option>` 半补丁随漏斗化退役（避免双重触发）。
//!
//! 回退面 [`initialize_selects`] 保持解析末单遍，只处理 pop 钩未结账的 select
//! （逐 select 以 pop 已结账账本跳过，两面对同一 select 互斥）：option 出栈时点
//! select 下尚无 enabled selectedcontent 后代（钩面 scs 空早退不落账）、无 option
//! 出栈的空 select 等。
//!
//! spec 差异（corpus 判据优先，见 s323/s324 evidence 账本）：spec「update a select's
//! selectedcontent」只更新首个 enabled selectedcontent（get a select's enabled
//! selectedcontent 取首项）并另有「clear non-primary」清非首项；语料
//! （selectedcontent.html test2 / mutations）钉**全部** enabled selectedcontent 同步
//! 保持 → 本模块与 shim 运行期一致按全量 enabled selectedcontent 施克隆。
//! multiple select：语料（mutations test6 末态 html）钉全体 enabled selectedcontent
//! **清空**（非 spec「null 不施」），与 shim 运行期同判据。
//!
//! enabled 判定（selectedcontent post-connection steps 镜像）：selectedcontent 的
//! 祖先链上出现 option / selectedcontent 祖先，或第二个 select 祖先 → disabled（跳过）。

use super::HTML_NAMESPACE;
use crate::document::Document;
use crate::node::{NodeData, NodeKind};

/// SVG 命名空间（排除清单判定用；同 serializer 字面量口径）。
const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";

/// 文档解析后运行：对每个 select 元素按解析期模型初始化其 enabled selectedcontent
/// 后代。全文档无 selectedcontent 元素时零工作（热路径零回归门）。
/// `pop_fired`＝解析期 pop 钩已结账的 select 账本（见模块文档时点面）——这些
/// select 的 selectedcontent 终态以 pop 时点克隆为准，批量面跳过（批量取到的
/// option 子树可能已被 AAA 搬移/清空，重施会毁掉 pop 面状态）。
pub(crate) fn initialize_selects(doc: &mut Document, pop_fired: &[crate::node::NodeId]) {
    let root = doc.root();
    let mut has_selectedcontent = false;
    for id in doc.collect_descendants(root) {
        if is_html_tag(doc, id, "selectedcontent") {
            has_selectedcontent = true;
            break;
        }
    }
    if !has_selectedcontent {
        return;
    }

    // collect_descendants 树序——select 按出现顺序处理；嵌套 select 在新解析规则下
    // 内层 select 起始标签闭合外层（外层已处理过，内层以自身子树重复处理，幂等）。
    let all = doc.collect_descendants(root);
    for id in all {
        if !is_html_tag(doc, id, "select") {
            continue;
        }
        if pop_fired.contains(&id) {
            continue;
        }
        // multiple：语料判据（mutations test6 末态 html）钉全体 enabled sc **清空**
        // （Chromium update 面清除初始内容）——非 spec「null 不施」；selected=None
        // 走清空面，与 shim 运行期同判据。
        let selected = if has_attribute(doc, id, "multiple") {
            None
        } else {
            selected_option(doc, id)
        };
        for sc in enabled_selectedcontent_descendants(doc, id) {
            match selected {
                Some(opt) => replace_children_with_clones_of(doc, opt, sc),
                None => clear_children(doc, sc),
            }
        }
    }
}

/// 判定 `id` 是否为 HTML 命名空间、给定 local name 的元素。
fn is_html_tag(doc: &Document, id: crate::node::NodeId, local: &str) -> bool {
    matches!(doc.get(id), Some(NodeData { kind: NodeKind::Element(elem), .. })
        if elem.namespace() == HTML_NAMESPACE && elem.local_name() == local)
}

/// 属性存在性（HTML 文档属性名 case-insensitive 已由 `has_attribute` 处理）。
fn has_attribute(doc: &Document, id: crate::node::NodeId, name: &str) -> bool {
    matches!(doc.get(id), Some(NodeData { kind: NodeKind::Element(elem), .. })
        if elem.has_attribute(name))
}

/// spec「the list of options」收集（get the list of options 步镜像）：树序遍历
/// select 后代；option 收集；遇 select/hr/option/datalist 或嵌套 optgroup（祖先链上
/// 已有 optgroup）时**跳过其子树**。
/// https://html.spec.whatwg.org/multipage/form-elements.html#concept-select-options
fn list_of_options(doc: &Document, select: crate::node::NodeId) -> Vec<crate::node::NodeId> {
    let mut out = Vec::new();
    // 根 select 自身不整枝（skip 规则只作用于后代——嵌套 select/hr/option/datalist）。
    let children = doc.child_nodes(select);
    for child in children {
        walk_list_of_options(doc, child, false, &mut out);
    }
    out
}

fn walk_list_of_options(
    doc: &Document,
    node: crate::node::NodeId,
    in_optgroup: bool,
    out: &mut Vec<crate::node::NodeId>,
) {
    let Some(NodeData {
        kind: NodeKind::Element(elem),
        children,
        ..
    }) = doc.get(node)
    else {
        return;
    };
    if elem.namespace() != HTML_NAMESPACE {
        // 非 HTML 命名空间子树不产 option、也不设跳过边界（spec 按 HTML 元素名判定）。
        for &child in children {
            walk_list_of_options(doc, child, in_optgroup, out);
        }
        return;
    }
    let local = elem.local_name();
    let is_option = local == "option";
    let skip_descendants =
        local == "select" || local == "hr" || is_option || local == "datalist" || (local == "optgroup" && in_optgroup);
    if is_option {
        out.push(node);
    }
    if skip_descendants {
        return;
    }
    let child_in_optgroup = in_optgroup || local == "optgroup";
    let children = children.clone();
    for child in children {
        walk_list_of_options(doc, child, child_in_optgroup, out);
    }
}

/// 解析期选中 option（selectedness setting 算法解析面）：
/// 1. 列表存在 `selected` 属性 option → 树序**最后一项**胜（setting 步 2 all-but-last
///    清假的净效果；disabled 不影响 selectedness，照选中克隆）。
/// 2. 无属性选中且 display size 1（非 multiple 缺省 1）→ 首个非 disabled option
///    （setting 步 1 回落）。
/// 3. 都不满足 → None（selectedcontent 清空）。
///
/// https://html.spec.whatwg.org/multipage/form-elements.html#selectedness-setting-algorithm
fn selected_option(doc: &Document, select: crate::node::NodeId) -> Option<crate::node::NodeId> {
    let list = list_of_options(doc, select);
    if list.is_empty() {
        return None;
    }
    if let Some(&last) = list.iter().rev().find(|&&opt| has_attribute(doc, opt, "selected")) {
        return Some(last);
    }
    if display_size(doc, select) != 1 {
        return None;
    }
    list.into_iter().find(|&opt| !is_option_disabled(doc, opt))
}

/// display size（spec：size 属性按非负整数解析且须 >0；无效/缺省 → 非 multiple 为 1）。
fn display_size(doc: &Document, select: crate::node::NodeId) -> usize {
    let Some(NodeData {
        kind: NodeKind::Element(elem),
        ..
    }) = doc.get(select)
    else {
        return 1;
    };
    match elem.get_attribute_str("size") {
        Some(v) => match v.trim().parse::<usize>() {
            Ok(n) if n > 0 => n,
            _ => 1,
        },
        None => 1,
    }
}

/// option disabled 判定（spec option disabled 算法解析面）：自身 `disabled` 属性，
/// 或祖先链（逆树序）上 optgroup 带 `disabled`；select/hr/datalist/option 祖先截断。
/// https://html.spec.whatwg.org/multipage/form-elements.html#concept-option-disabled
fn is_option_disabled(doc: &Document, option: crate::node::NodeId) -> bool {
    if has_attribute(doc, option, "disabled") {
        return true;
    }
    let mut cur = doc.parent_node(option);
    while let Some(id) = cur {
        match doc.get(id) {
            Some(NodeData {
                kind: NodeKind::Element(elem),
                ..
            }) if elem.namespace() == HTML_NAMESPACE => match elem.local_name() {
                "select" | "hr" | "datalist" | "option" => return false,
                "optgroup" if elem.has_attribute("disabled") => return true,
                _ => {}
            },
            _ => {}
        }
        cur = doc.parent_node(id);
    }
    false
}

/// select 的 enabled selectedcontent 后代（树序全量——spec 差异见模块文档）。
/// disabled 判定（selectedcontent post-connection steps 镜像）：祖先链上第二个
/// select、或 option / selectedcontent 祖先。
fn enabled_selectedcontent_descendants(doc: &Document, select: crate::node::NodeId) -> Vec<crate::node::NodeId> {
    let mut out = Vec::new();
    for id in doc.collect_descendants(select) {
        if is_html_tag(doc, id, "selectedcontent") && !is_selectedcontent_disabled(doc, id) {
            out.push(id);
        }
    }
    out
}

fn is_selectedcontent_disabled(doc: &Document, sc: crate::node::NodeId) -> bool {
    let mut cur = doc.parent_node(sc);
    let mut select_seen = false;
    while let Some(id) = cur {
        if is_html_tag(doc, id, "select") {
            if select_seen {
                return true; // 第二个 select 祖先
            }
            select_seen = true;
        } else if is_html_tag(doc, id, "option") || is_html_tag(doc, id, "selectedcontent") {
            return true;
        }
        cur = doc.parent_node(id);
    }
    false
}

/// 「clone an option into a selectedcontent」解析面：先清空 sc 现有子，再逐子
/// 深克隆（`Document::clone_node`）追加。克隆节点 id 不入 id_map（与运行期 cloneNode
/// 同口径，调用方克隆后自行赋新 id——解析期克隆持重复 id，语料按位置查询不按 id）。
/// 刀k479 排除清单：script / SVG script / frame / iframe / embed / object 顶层
/// 命中跳过、克隆子树带排除谓词剪枝——克隆不得构造排除元素内自定义元素
///（selectedcontent-does-not-clone-omitted-subtrees 三测钉面）。
/// https://html.spec.whatwg.org/multipage/form-elements.html#clone-an-option-into-a-selectedcontent
fn replace_children_with_clones_of(doc: &mut Document, option: crate::node::NodeId, sc: crate::node::NodeId) {
    clear_children(doc, sc);
    let children = doc.child_nodes(option);
    for child in children {
        // 顶层排除元素整段跳过（spec clone an option's children continue 臂）。
        if is_clone_excluded(doc, child) {
            continue;
        }
        let clone = doc.clone_node(child, true);
        prune_clone_excluded(doc, clone);
        if let Some(nd) = doc.get_mut(sc) {
            nd.children.push(clone);
        }
        if let Some(cd) = doc.get_mut(clone) {
            cd.parent = Some(sc);
        }
    }
}

/// 「clone an option's children」排除清单判定：HTML script/frame/iframe/embed/object，
/// SVG 命名空间 script 同列（spec 同款清单——嵌套 select/optgroup 等其他元素照克隆）。
/// https://html.spec.whatwg.org/multipage/form-elements.html#clone-an-option's-children
fn is_clone_excluded(doc: &Document, id: crate::node::NodeId) -> bool {
    match doc.get(id) {
        Some(NodeData {
            kind: NodeKind::Element(elem),
            ..
        }) => {
            let local = elem.local_name();
            if elem.namespace() == HTML_NAMESPACE {
                matches!(local, "script" | "frame" | "iframe" | "embed" | "object")
            } else if elem.namespace() == SVG_NAMESPACE {
                local == "script"
            } else {
                false
            }
        }
        _ => false,
    }
}

/// 克隆子树排除剪枝（spec subtree clone 的 excludeDescendant 谓词臂）：克隆尚未
/// 附着，手工摘除不走 remove_child（同 clear_children 免记录口径——解析期路径
/// 不发 mutation record、不入 id_map）。时点：initialize_selects 先于声明式影根
/// 物化（parser.rs），影树内容尚以 template contents 在树，contents 遍历即覆盖
/// 影内排除元素（物化消费臂随后只见剪后 contents）。
fn prune_clone_excluded(doc: &mut Document, node: crate::node::NodeId) {
    let children = doc.child_nodes(node);
    for child in children {
        if is_clone_excluded(doc, child) {
            if let Some(nd) = doc.get_mut(node) {
                nd.children.retain(|&c| c != child);
            }
            if let Some(cd) = doc.get_mut(child) {
                cd.parent = None;
            }
        } else {
            prune_clone_excluded(doc, child);
        }
    }
    if let Some(frag) = doc.template_contents(node) {
        prune_clone_excluded(doc, frag);
    }
}

/// 「clear a selectedcontent」解析面：清空全部子节点并断开父链。
fn clear_children(doc: &mut Document, sc: crate::node::NodeId) {
    // children 结构变化 → 位置索引全清（失效契约见 mod.rs invalidate_query_pos_index）。
    doc.invalidate_query_pos_index();
    let old = match doc.get_mut(sc) {
        Some(nd) => std::mem::take(&mut nd.children),
        None => return,
    };
    for child in old {
        if let Some(cd) = doc.get_mut(child) {
            cd.parent = None;
        }
    }
}

// ── 解析期 pop 钩面（刀k510）────────────────────────────────────────────────
//
// 解析期操作的是 [`super::DomBuilderInner`] 的裸 arena（Document 在 finish 才
// 成形），故备一套裸 arena 镜像 helper——克隆/排除/清空语义与上方 Document 面
// 逐条同口径（kind 与 synthetic 复制、template contents 深复制、id 不入
// id_map、免 mutation record）。双面终态由同一批 corpus 双臂电池钉住。
// 解析期无 query 位置索引，免失效调用。

use super::DomBuilderInner;

/// spec「maybe clone an option into selectedcontent」解析期入口：option 出栈
/// 时刻由 `TreeSink::pop` 漏斗调用（漏斗覆盖面见模块文档时点段）。
/// https://html.spec.whatwg.org/multipage/form-elements.html#maybe-clone-an-option-into-a-selectedcontent
pub(super) fn maybe_clone_on_option_pop(inner: &mut DomBuilderInner, option: crate::node::NodeId) {
    // select = option's nearest ancestor select；无 → 不施。
    let Some(select) = raw_nearest_ancestor_select(inner, option) else {
        return;
    };
    let scs = raw_enabled_selectedcontent_descendants(inner, select);
    if scs.is_empty() {
        return;
    }
    if raw_has_attribute(inner, select, "multiple") {
        // multiple：语料判据全体 enabled sc 清空（同 Document 面注——非 spec「null 不施」）。
        for sc in &scs {
            raw_clear_children(inner, *sc);
        }
    } else {
        // 解析期 selectedness 模型（dirtiness 恒 false）：selected 内容属性即真值；
        // 全列表无属性选中时镜像 selectedness setting algorithm 回落臂（display
        // size==1 → 首个非 disabled option 置真）——adoption-agency 案 option 无
        // `selected` 属性仍须按出栈时点子树克隆（WPT
        // selectedcontent-parser-adoption-agency 钉面）。
        if !raw_option_selectedness_at_pop(inner, select, option) {
            return;
        }
        for sc in &scs {
            raw_replace_children_with_clones_of(inner, option, *sc);
        }
    }
    // 结账凭据：回退面 initialize_selects 对该 select 跳过（两面对同一终态互斥）。
    inner.selectedcontent_pop_fired.push(select);
}

/// option 出栈时点 selectedness 判定（解析期模型，与 Document 面
/// [`selected_option`] 同口径）：`selected` 内容属性直真；全列表无属性选中且
/// display size==1 时回落首个非 disabled option。
/// https://html.spec.whatwg.org/multipage/form-elements.html#selectedness-setting-algorithm
fn raw_option_selectedness_at_pop(
    inner: &DomBuilderInner,
    select: crate::node::NodeId,
    option: crate::node::NodeId,
) -> bool {
    if raw_has_attribute(inner, option, "selected") {
        return true;
    }
    let list = raw_list_of_options(inner, select);
    if list.iter().any(|&opt| raw_has_attribute(inner, opt, "selected")) {
        return false;
    }
    if raw_display_size(inner, select) != 1 {
        return false;
    }
    list.into_iter().find(|&opt| !raw_is_option_disabled(inner, opt)) == Some(option)
}

/// spec「the list of options」解析期收集（裸 arena 镜像 [`list_of_options`]／
/// [`walk_list_of_options`]）：树序遍历 select 后代；option 收集；遇
/// select/hr/option/datalist 或嵌套 optgroup（祖先链上已有 optgroup）时跳过其子树。
fn raw_list_of_options(inner: &DomBuilderInner, select: crate::node::NodeId) -> Vec<crate::node::NodeId> {
    let mut out = Vec::new();
    let Some(children) = inner.nodes.get(select).map(|nd| nd.children.clone()) else {
        return out;
    };
    for child in children {
        raw_walk_list_of_options(inner, child, false, &mut out);
    }
    out
}

fn raw_walk_list_of_options(
    inner: &DomBuilderInner,
    node: crate::node::NodeId,
    in_optgroup: bool,
    out: &mut Vec<crate::node::NodeId>,
) {
    let Some(nd) = inner.nodes.get(node) else {
        return;
    };
    let elem = match &nd.kind {
        NodeKind::Element(elem) => elem,
        _ => return,
    };
    let is_html = elem.name.ns == *HTML_NAMESPACE;
    // 判定先落值（借随语句结束），子列表克隆后递归。
    let is_option = is_html && &*elem.name.local == "option";
    let is_optgroup = is_html && &*elem.name.local == "optgroup";
    let skip_descendants = (is_html && (is_option || matches!(&*elem.name.local, "select" | "hr" | "datalist")))
        || (is_optgroup && in_optgroup);
    let child_in_optgroup = in_optgroup || is_optgroup;
    let children = nd.children.clone();
    if is_option {
        out.push(node);
    }
    if skip_descendants {
        return;
    }
    for child in children {
        raw_walk_list_of_options(inner, child, child_in_optgroup, out);
    }
}

/// display size 解析面（裸 arena 镜像 [`display_size`]）：size 属性按非负整数
/// 解析且须 >0；无效/缺省 → 1（本门仅在非 multiple 臂可达）。
fn raw_display_size(inner: &DomBuilderInner, select: crate::node::NodeId) -> usize {
    match inner.nodes.get(select) {
        Some(NodeData {
            kind: NodeKind::Element(elem),
            ..
        }) => match elem.get_attribute_str("size") {
            Some(v) => match v.trim().parse::<usize>() {
                Ok(n) if n > 0 => n,
                _ => 1,
            },
            None => 1,
        },
        _ => 1,
    }
}

/// option disabled 判定解析面（裸 arena 镜像 [`is_option_disabled`]）：自身
/// `disabled` 属性，或祖先链（逆树序）上 optgroup 带 `disabled`；
/// select/hr/datalist/option 祖先截断。
fn raw_is_option_disabled(inner: &DomBuilderInner, option: crate::node::NodeId) -> bool {
    if raw_has_attribute(inner, option, "disabled") {
        return true;
    }
    let mut cur = inner.nodes.get(option).and_then(|nd| nd.parent);
    while let Some(id) = cur {
        match inner.nodes.get(id) {
            Some(NodeData {
                kind: NodeKind::Element(elem),
                ..
            }) if elem.name.ns == *HTML_NAMESPACE => match &*elem.name.local {
                "select" | "hr" | "datalist" | "option" => return false,
                "optgroup" if elem.has_attribute("disabled") => return true,
                _ => {}
            },
            _ => {}
        }
        cur = inner.nodes.get(id).and_then(|nd| nd.parent);
    }
    false
}

fn raw_is_html_tag(inner: &DomBuilderInner, id: crate::node::NodeId, local: &str) -> bool {
    matches!(inner.nodes.get(id), Some(NodeData { kind: NodeKind::Element(elem), .. })
        if elem.name.ns == *HTML_NAMESPACE && &*elem.name.local == local)
}

/// option 出栈结账门（`TreeSink::pop` 漏斗调用）：HTML 命名空间 option 判定。
pub(super) fn is_html_option(inner: &DomBuilderInner, id: crate::node::NodeId) -> bool {
    raw_is_html_tag(inner, id, "option")
}

fn raw_has_attribute(inner: &DomBuilderInner, id: crate::node::NodeId, name: &str) -> bool {
    matches!(inner.nodes.get(id), Some(NodeData { kind: NodeKind::Element(elem), .. })
        if elem.has_attribute(name))
}

fn raw_nearest_ancestor_select(inner: &DomBuilderInner, option: crate::node::NodeId) -> Option<crate::node::NodeId> {
    let mut cur = inner.nodes.get(option).and_then(|nd| nd.parent);
    while let Some(id) = cur {
        if raw_is_html_tag(inner, id, "select") {
            return Some(id);
        }
        cur = inner.nodes.get(id).and_then(|nd| nd.parent);
    }
    None
}

/// 裸 arena 树序后代收集（镜像 `Document::collect_descendants`——children 直下
/// 递归，不含 template contents 域）。
fn raw_collect_descendants(inner: &DomBuilderInner, root: crate::node::NodeId, out: &mut Vec<crate::node::NodeId>) {
    let Some(children) = inner.nodes.get(root).map(|nd| nd.children.clone()) else {
        return;
    };
    for child in children {
        out.push(child);
        raw_collect_descendants(inner, child, out);
    }
}

/// select 的 enabled selectedcontent 后代（树序全量——spec 差异见模块文档）；
/// disabled 判定镜像 [`is_selectedcontent_disabled`]。
fn raw_enabled_selectedcontent_descendants(
    inner: &DomBuilderInner,
    select: crate::node::NodeId,
) -> Vec<crate::node::NodeId> {
    let mut all = Vec::new();
    raw_collect_descendants(inner, select, &mut all);
    let mut out = Vec::new();
    for id in all {
        if raw_is_html_tag(inner, id, "selectedcontent") && !raw_is_selectedcontent_disabled(inner, id) {
            out.push(id);
        }
    }
    out
}

fn raw_is_selectedcontent_disabled(inner: &DomBuilderInner, sc: crate::node::NodeId) -> bool {
    let mut cur = inner.nodes.get(sc).and_then(|nd| nd.parent);
    let mut select_seen = false;
    while let Some(id) = cur {
        if raw_is_html_tag(inner, id, "select") {
            if select_seen {
                return true; // 第二个 select 祖先
            }
            select_seen = true;
        } else if raw_is_html_tag(inner, id, "option") || raw_is_html_tag(inner, id, "selectedcontent") {
            return true;
        }
        cur = inner.nodes.get(id).and_then(|nd| nd.parent);
    }
    false
}

/// 「clone an option into a selectedcontent」解析期 pop 面（镜像
/// [`replace_children_with_clones_of`]，克隆源为出栈时刻子树）。
fn raw_replace_children_with_clones_of(
    inner: &mut DomBuilderInner,
    option: crate::node::NodeId,
    sc: crate::node::NodeId,
) {
    raw_clear_children(inner, sc);
    let Some(children) = inner.nodes.get(option).map(|nd| nd.children.clone()) else {
        return;
    };
    for child in children {
        if raw_is_clone_excluded(inner, child) {
            continue;
        }
        let clone = raw_clone_deep(inner, child);
        raw_prune_clone_excluded(inner, clone);
        if let Some(nd) = inner.nodes.get_mut(sc) {
            nd.children.push(clone);
        }
        if let Some(cd) = inner.nodes.get_mut(clone) {
            cd.parent = Some(sc);
        }
    }
}

/// 排除清单判定（镜像 [`is_clone_excluded`]）。
fn raw_is_clone_excluded(inner: &DomBuilderInner, id: crate::node::NodeId) -> bool {
    match inner.nodes.get(id) {
        Some(NodeData {
            kind: NodeKind::Element(elem),
            ..
        }) => {
            let local = elem.local_name();
            if elem.name.ns == *HTML_NAMESPACE {
                matches!(local, "script" | "frame" | "iframe" | "embed" | "object")
            } else if elem.name.ns == *SVG_NAMESPACE {
                local == "script"
            } else {
                false
            }
        }
        _ => false,
    }
}

/// 克隆子树排除剪枝（镜像 [`prune_clone_excluded`]，含 template contents 域）。
fn raw_prune_clone_excluded(inner: &mut DomBuilderInner, node: crate::node::NodeId) {
    let Some(children) = inner.nodes.get(node).map(|nd| nd.children.clone()) else {
        return;
    };
    for child in children {
        if raw_is_clone_excluded(inner, child) {
            if let Some(nd) = inner.nodes.get_mut(node) {
                nd.children.retain(|&c| c != child);
            }
            if let Some(cd) = inner.nodes.get_mut(child) {
                cd.parent = None;
            }
        } else {
            raw_prune_clone_excluded(inner, child);
        }
    }
    if let Some(&frag) = inner.template_contents_map.get(&node) {
        raw_prune_clone_excluded(inner, frag);
    }
}

/// 「clear a selectedcontent」解析期 pop 面（镜像 [`clear_children`]）。
fn raw_clear_children(inner: &mut DomBuilderInner, sc: crate::node::NodeId) {
    let old = match inner.nodes.get_mut(sc) {
        Some(nd) => std::mem::take(&mut nd.children),
        None => return,
    };
    for child in old {
        if let Some(cd) = inner.nodes.get_mut(child) {
            cd.parent = None;
        }
    }
}

/// 深克隆（镜像 `Document::clone_node` deep 臂）：kind 与 synthetic 复制、子树
/// 递归、template contents 深复制进新 fragment 并登记 contents 侧表；id 不入
/// id_map（解析期 id_map 未建，重建按终树走，与 Document 面同口径）。
fn raw_clone_deep(inner: &mut DomBuilderInner, src: crate::node::NodeId) -> crate::node::NodeId {
    let Some((kind, synthetic)) = inner.nodes.get(src).map(|nd| (nd.kind.clone(), nd.synthetic)) else {
        return src;
    };
    let new_id = inner.nodes.insert(NodeData::new(kind));
    if let Some(nd) = inner.nodes.get_mut(new_id) {
        nd.synthetic = synthetic;
    }
    if let Some(&frag_src) = inner.template_contents_map.get(&src) {
        let frag_copy = inner.nodes.insert(NodeData::new(NodeKind::DocumentFragment));
        let frag_children = inner
            .nodes
            .get(frag_src)
            .map(|nd| nd.children.clone())
            .unwrap_or_default();
        for child in frag_children {
            let cc = raw_clone_deep(inner, child);
            if let Some(nd) = inner.nodes.get_mut(frag_copy) {
                nd.children.push(cc);
            }
            if let Some(cd) = inner.nodes.get_mut(cc) {
                cd.parent = Some(frag_copy);
            }
        }
        inner.template_contents_map.insert(new_id, frag_copy);
    }
    let children = inner.nodes.get(src).map(|nd| nd.children.clone()).unwrap_or_default();
    for child in children {
        let cc = raw_clone_deep(inner, child);
        if let Some(nd) = inner.nodes.get_mut(new_id) {
            nd.children.push(cc);
        }
        if let Some(cd) = inner.nodes.get_mut(cc) {
            cd.parent = Some(new_id);
        }
    }
    new_id
}
