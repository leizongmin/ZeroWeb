//! 选择器匹配 / 子树查询 host 实现。从 js_dom_bridge.rs 拆出（R2975，文件大小治理 slice 3）。
//! `element.matches()` / `closest()` / 元素子树 querySelector(All) / children / sibling / parent
//! 选择器（经 `__zw_matches` / `__zw_closest` / `__zw_query_*_sub` / `__zw_children` 等回调）。
//! `use super::*` 复用父模块 find_by_selector / unique_selector_for_node / element_parent /
//! json_str（子模块可访祖先私有项）+ zero_dom::parse_html_query_view。pub 函数经 `pub use selector_match::*`
//! 重导出，register_dom_callbacks 调用点零改动。

use super::*;
use zero_dom::NodeId;

/// `element.matches(selector)`——元素是否匹配选择器（含组合器，querySelectorAll 全匹配语义）。
/// 求全匹配集，判 elem 是否在集中。供 `__zw_matches` 回调 → shim `el.matches()`。
pub fn element_matches_test_selector(html: &str, elem_sel: &str, test_sel: &str) -> bool {
    // M2-S196：字符串路径逐次现 parse（快照初态无按压态）——字符串路径自注按压态
    //（[`sync_active_state`] 幂等覆盖）；视图路径改由 [`with_query_view_doc`] 各臂注入。
    let mut doc = zero_dom::parse_html_query_view(html);
    sync_active_state(&mut doc);
    element_matches_test_selector_doc(&doc, elem_sel, test_sel)
}

/// [`element_matches_test_selector`] 的文档核心（刀178）——在**给定文档**上求匹配集。
/// `__zw_matches` 回调改接 [`with_query_view_doc_attr_fresh`] 视图路径（pending
/// 属性级 mutation 重放后现行态）时复用；字符串路径保留 parse+委托（静态测试与
/// 既有调用面不变）。按压态注入由调用方负责（字符串路径 parse 后自注；视图路径
/// 各臂已注入——`with_query_view_doc_mode` 的 live/命中/重建臂 `sync_active_state`
/// 幂等覆盖）。
pub fn element_matches_test_selector_doc(doc: &zero_dom::Document, elem_sel: &str, test_sel: &str) -> bool {
    let Some(node) = find_by_selector(doc, elem_sel) else {
        return false;
    };
    // s176（html-semantics M2）：匹配域 = 元素所在树（spec：matches 按元素 root 的
    // tree 求值）。shadow 内容经 compound 定位选择器寻址进 shadow 树后，匹配集若从
    // doc root 求会被封装门剪空（shadow 子树缺席）——元素在 shadow 树内时以 shadow
    // 根为求值根。https://dom.spec.whatwg.org/#dom-element-matches
    let scope = shadow_scope_root(doc, node);
    doc.query_selector_all(scope, zero_dom::trim_ascii_ws(test_sel))
        .into_iter()
        .any(|n| n == node)
}

/// `element.closest(selector)`——自身或最近祖先中首个匹配 test_sel 的元素，返其唯一选择器；
/// 无匹配返空串。沿 parent_node 链（含自身）逐层判全匹配集（含组合器）。供 `__zw_closest` 回调
/// → shim `el.closest()`（返元素 proxy 或 null）。
pub fn closest_matching_selector(html: &str, elem_sel: &str, test_sel: &str) -> String {
    // M2-S196：同 `element_matches_test_selector`——字符串路径自注按压态。
    let mut doc = zero_dom::parse_html_query_view(html);
    sync_active_state(&mut doc);
    closest_matching_selector_doc(&doc, elem_sel, test_sel)
}

/// [`closest_matching_selector`] 的文档核心（刀178 拆分）——在**给定文档**上求最近
/// 匹配祖先。`__zw_closest` 回调保持字符串路径（s82 handle 链爬升钉面依赖
/// 「host miss → shim registry 回落」前提，视图命中改写返回 sel 即破链）——本核心
/// 当前仅字符串包装委托消费，保留 doc 形态与 [`element_matches_test_selector_doc`]
/// 对称。按压态注入同 [`element_matches_test_selector_doc`]。
pub fn closest_matching_selector_doc(doc: &zero_dom::Document, elem_sel: &str, test_sel: &str) -> String {
    let Some(start) = find_by_selector(doc, elem_sel) else {
        return String::new();
    };
    // R153（js-dom M4）：`:scope` 伪类的 closest 作用域语义——spec selectors-4 §6.4
    // 「:scope = the element itself when evaluated against a scoping root; closest 的
    // scoping root = 调用元素」。全匹配集经文档级 querySelectorAll（`:scope` 由 dom crate
    // `is_scope_element` 判为文档根元素 html）→ `test4.closest(':scope')` 命中 html 而非
    // 自身。此处把 test_sel 中的独立 `:scope` token 文本替换为 start 的唯一选择器（WPT
    // Element-closest 四形态：`:scope`/`select > :scope`/`div > :scope`/`:has(> :scope)`）。
    // https://dom.spec.whatwg.org/#dom-element-closest
    let sel_raw = zero_dom::trim_ascii_ws(test_sel);
    let resolved_sel = if sel_raw.contains(":scope") {
        match unique_selector_for_node(doc, start) {
            Some(unique) => replace_scope_tokens(sel_raw, &unique),
            None => sel_raw.to_string(),
        }
    } else {
        sel_raw.to_string()
    };
    // s176（html-semantics M2）：匹配域 = 调用元素所在树（spec：closest 沿祖先链
    // 求值，祖先不穿 shadow 边界——ShadowRoot 的 spec 父为 null，宿主链不入祖先集）。
    // 匹配集从树作用域根求值：shadow 调用者的命中候选只在其 shadow 树内（light 树的
    // dialog 不入选），物理 parent_node 链虽经 SR→host 续走但命中集不含界外节点，
    // 结果与 spec 同树祖先语义一致。此前匹配集恒从 doc root 求 + parent 链跨界 →
    // shadow 内 form method=dialog 的 `closest('dialog')` 命中 light 宿主链上的
    // dialog（form-submit-dialog-shadow 跨界提交——s176 实地址化后暴露的真缺口）。
    // https://dom.spec.whatwg.org/#dom-element-closest
    // https://dom.spec.whatwg.org/#shadow-trees
    let root = shadow_scope_root(doc, start);
    let matched: std::collections::HashSet<NodeId> = doc
        .query_selector_all(root, zero_dom::trim_ascii_ws(&resolved_sel))
        .into_iter()
        .collect();
    let doc_root = doc.root();
    let mut cur = Some(start);
    while let Some(n) = cur {
        if n == doc_root {
            break; // 文档根非元素，不可匹配选择器。
        }
        if matched.contains(&n) {
            // shadow 内容命中：全局唯一选择器被封装门拒识——回落 compound 定位
            // 选择器（[`shadow_content_entry_selector`]，同 `node_entry_json` 口径）。
            return unique_selector_for_node(doc, n)
                .or_else(|| shadow_content_entry_selector(doc, n))
                .unwrap_or_default();
        }
        cur = doc.parent_node(n);
    }
    String::new()
}

/// 把选择器串中的独立 `:scope` 伪类 token 替换为 `scope_sel`（closest 调用元素的唯一
/// 选择器）。只匹配 `:scope` 后随空白/组合器/`,`)`/串尾 的独立 token（`:scope` 是合法
/// 伪类名，无参数形态；`:scope()` 非法保持原样由引擎拒配）——不做裸子串替换，避免误伤
/// 未来的 `:scope-x` 类名伪类（当前引擎无此伪类，防御性）。
fn replace_scope_tokens(selector: &str, scope_sel: &str) -> String {
    let bytes = selector.as_bytes();
    let mut out = String::with_capacity(selector.len() + scope_sel.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b':' && selector[i..].starts_with(":scope") {
            let after = i + ":scope".len();
            let boundary = after >= bytes.len()
                || matches!(
                    bytes[after],
                    b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'+' | b'~' | b',' | b')'
                );
            if boundary {
                out.push_str(scope_sel);
                i = after;
                continue;
            }
        }
        // 非 token 起点：逐字符拷贝（保留原选择器文本）。
        let ch = selector[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// `element.querySelector(selector)`——元素**子树**内首个匹配元素（spec：仅后代，不含元素自身），
/// 返其唯一选择器；无匹配返空串。区别于文档作用域的 [`query_match_selector`]。供
/// `__zw_query_match_sub` 回调 → shim 元素 `el.querySelector()`。
pub fn query_match_in_subtree(html: &str, elem_sel: &str, selector: &str) -> String {
    let doc = zero_dom::parse_html_query_view(html);
    query_match_in_subtree_doc(&doc, elem_sel, selector)
}

/// [`query_match_in_subtree`] 的 doc 版（js-dom M1 L2 R102：调用方经
/// `with_query_doc_live_aware` 供 doc——live 读 or 快照缓存）。
pub fn query_match_in_subtree_doc(doc: &Document, elem_sel: &str, selector: &str) -> String {
    let Some(root) = find_by_selector(doc, elem_sel) else {
        return String::new();
    };
    // R298（js-dom M4）：`:scope` 伪类的子树查询作用域语义（同 closest 的 R153 模式）——
    // spec selectors-4 §6.4「:scope = scoping root itself」；querySelector(All) 的
    // scoping root = 调用元素。dom crate 静态匹配把 `:scope` 判为文档根 html，须先把
    // 独立 `:scope` token 替换为 root 的唯一选择器（WPT ParentNode-querySelector-scope
    // 的 `div.querySelector(':scope > p')`）。
    // https://dom.spec.whatwg.org/#dom-parentnode-queryselector
    let sel_raw = zero_dom::trim_ascii_ws(selector);
    let resolved = resolve_subtree_scope(doc, root, sel_raw);
    // 子树作用域：排除元素自身（dom crate query_selector 含 root，spec descendants-only）。
    // 根自身为引擎首命中时单查被本过滤清空——但后代命中仍在（`[id]` 对 id 容器 /
    // `:not([class])` 对无 class 容器：调用元素匹配即首命中，qS 恒空；WPT
    // ParentNode-querySelector-attribute-change initial 断言族定谳，k353）。降级
    // query_selector_all 取首个非 root 命中（树序同源；dom_bindings native 臂
    // query_selector_all + find 首个非 root 同形——element.rs
    // native_element_query_selector_invoke）。
    // OPTIMIZATION：root 未命中 / 全 miss 两快路径维持单查（querySelector 热面），
    // 仅 root 自命中窗付全查成本。
    // https://dom.spec.whatwg.org/#dom-parentnode-queryselector
    // https://dom.spec.whatwg.org/#concept-tree-descendant
    match doc.query_selector(root, resolved.as_str()) {
        None => String::new(),
        Some(n) if n != root => unique_selector_for_node(doc, n).unwrap_or_default(),
        Some(_) => doc
            .query_selector_all(root, resolved.as_str())
            .into_iter()
            .find(|id| *id != root)
            .and_then(|n| unique_selector_for_node(doc, n))
            .unwrap_or_default(),
    }
}

/// 子树查询的 `:scope` token 解析：选择器含 `:scope` 时替换为 root 的唯一选择器
///（root 无唯一选择器时原样返回——`:scope` 走 dom crate 的文档根语义，兜底不劣化）。
fn resolve_subtree_scope(doc: &Document, root: NodeId, sel_raw: &str) -> String {
    if sel_raw.contains(":scope") {
        match unique_selector_for_node(doc, root) {
            Some(unique) => replace_scope_tokens(sel_raw, &unique),
            None => sel_raw.to_string(),
        }
    } else {
        sel_raw.to_string()
    }
}

/// `element.querySelectorAll(selector)`——元素**子树**内全部匹配元素（spec：仅后代），
/// 返 `|` 分隔的唯一选择器串；无匹配返空串。区别于文档作用域的 [`query_all_selector_list`]。
/// 供 `__zw_query_all_sub` 回调 → shim 元素 `el.querySelectorAll()`。
pub fn query_all_in_subtree(html: &str, elem_sel: &str, selector: &str) -> String {
    let doc = zero_dom::parse_html_query_view(html);
    query_all_in_subtree_doc(&doc, elem_sel, selector)
}

/// [`query_all_in_subtree`] 的 doc 版（js-dom M1 L2 R102：见 [`query_match_in_subtree_doc`]）。
pub fn query_all_in_subtree_doc(doc: &Document, elem_sel: &str, selector: &str) -> String {
    let Some(root) = find_by_selector(doc, elem_sel) else {
        return String::new();
    };
    // R298：`:scope` 子树作用域解析（同 query_match_in_subtree_doc 注记）。
    let sel_raw = zero_dom::trim_ascii_ws(selector);
    let resolved = resolve_subtree_scope(doc, root, sel_raw);
    doc.query_selector_all(root, resolved.as_str())
        .into_iter()
        // 子树作用域：排除元素自身（dom crate collect_matching 含 root，spec descendants-only）。
        .filter(|id| *id != root)
        .filter_map(|id| unique_selector_for_node(doc, id))
        .collect::<Vec<_>>()
        .join("|")
}

/// 元素的**元素子**（跳过文本/注释）唯一选择器，`|` 分隔；无返空串。供 `__zw_element_children`
/// 回调 → shim `el.children` / `firstElementChild` / `lastElementChild` / `childElementCount`。
pub fn element_children_selectors(html: &str, elem_sel: &str) -> String {
    let doc = zero_dom::parse_html_query_view(html);
    element_children_selectors_doc(&doc, elem_sel)
}

/// [`element_children_selectors`] 的 doc 版（`with_query_doc` 缓存——js-dom R52 per-op 成本：
/// DOM 遍历族回调旧实现每次全文档 re-parse，`body.firstChild` 实测 1.2ms/次）。
pub fn element_children_selectors_doc(doc: &Document, elem_sel: &str) -> String {
    let Some(node) = find_by_selector(doc, elem_sel) else {
        return String::new();
    };
    doc.child_nodes(node)
        .into_iter()
        .filter(|c| doc.get(*c).is_some_and(|n| matches!(n.kind, NodeKind::Element(_))))
        .filter_map(|c| unique_selector_for_node(doc, c))
        .collect::<Vec<_>>()
        .join("|")
}

/// 元素的**前/后元素兄弟**唯一选择器，`prev|next` 格式（空字段 = 无该方向兄弟）；元素无父或
/// elem_sel 不解析返 `|`（两空）。供 `__zw_element_siblings` 回调 → shim `previousElementSibling`
/// / `nextElementSibling`。
pub fn element_sibling_selectors(html: &str, elem_sel: &str) -> String {
    let doc = zero_dom::parse_html_query_view(html);
    element_sibling_selectors_doc(&doc, elem_sel)
}

/// [`element_sibling_selectors`] 的 doc 版（`with_query_doc` 缓存——js-dom R52）。
pub fn element_sibling_selectors_doc(doc: &Document, elem_sel: &str) -> String {
    let empty = || String::from("|");
    let Some(node) = find_by_selector(doc, elem_sel) else {
        return empty();
    };
    let Some(parent) = doc.parent_node(node) else {
        return empty();
    };
    let sibs: Vec<NodeId> = doc
        .child_nodes(parent)
        .into_iter()
        .filter(|c| doc.get(*c).is_some_and(|n| matches!(n.kind, NodeKind::Element(_))))
        .collect();
    let Some(idx) = sibs.iter().position(|s| *s == node) else {
        return empty();
    };
    let prev = if idx > 0 {
        unique_selector_for_node(doc, sibs[idx - 1]).unwrap_or_default()
    } else {
        String::new()
    };
    let next = if idx + 1 < sibs.len() {
        unique_selector_for_node(doc, sibs[idx + 1]).unwrap_or_default()
    } else {
        String::new()
    };
    format!("{prev}|{next}")
}

/// 元素的**元素父**唯一选择器（`#outer > #inner` 的 inner → `#outer`）；无元素父（根 `<html>` /
/// elem_sel 不解析）返空串。供 `__zw_parent` 回调 → shim `el.parentNode` / `el.parentElement`
///（修正旧 stub 对嵌套元素恒返 body 的 bug）。复用 [`element_parent`]。
pub fn parent_selector_for(html: &str, elem_sel: &str) -> String {
    let doc = zero_dom::parse_html_query_view(html);
    parent_selector_for_doc(&doc, elem_sel)
}

/// [`parent_selector_for`] 的 doc 版（`with_query_doc` 缓存——js-dom R52）。
pub fn parent_selector_for_doc(doc: &Document, elem_sel: &str) -> String {
    parent_selector_for_doc_with(
        doc,
        elem_sel,
        |sel| find_by_selector(doc, sel),
        |node| unique_selector_for_node(doc, node),
    )
}

/// 视图代 memo 变体：节点/父选择器物化均走 `find_by_selector_cached` /
/// `unique_selector_for_node_cached`，重复 parentNode 读塌缩为表查。
pub fn parent_selector_for_doc_cached(doc: &Document, ctx: UniqSelCtx, elem_sel: &str) -> String {
    parent_selector_for_doc_with(
        doc,
        elem_sel,
        |sel| find_by_selector_cached(doc, ctx, sel),
        |node| unique_selector_for_node_cached(doc, ctx, node),
    )
}


/
/
/
 
i
m
p
l
-
0
1
0
 
f
o
l
l
o
w
 
(
b
u
n
d
l
e
 
R
F
C
 
p
a
t
h
 
2
)
:
 
o
n
e
-
r
o
u
n
d
-
t
r
i
p
 
a
n
c
e
s
t
o
r
 
i
d
e
n
t
i
t
y
 
c
h
a
i
n


/
/
/
 
-
-
 
p
e
r
-
l
e
v
e
l
 
i
d
e
n
t
i
t
y
 
s
a
m
e
 
s
o
u
r
c
e
 
a
s
 
[
`
p
a
r
e
n
t
_
s
e
l
e
c
t
o
r
_
f
o
r
_
d
o
c
_
c
a
c
h
e
d
`
]
 
(
r
o
o
t


/
/
/
 
e
l
e
m
e
n
t
 
b
a
r
e
 
`
h
t
m
l
`
;
 
s
h
a
d
o
w
 
f
a
l
l
s
 
b
a
c
k
 
t
o
 
s
h
a
d
o
w
_
c
o
n
t
e
n
t
_
e
n
t
r
y
_
s
e
l
e
c
t
o
r
)
.


/
/
/
 
`
|
`
-
s
e
p
a
r
a
t
e
d
;
 
e
m
p
t
y
 
s
e
g
m
e
n
t
 
=
 
c
h
a
i
n
 
b
r
e
a
k
.
 
V
i
s
i
b
i
l
i
t
y
 
(
d
i
s
p
l
a
y
/
o
p
a
c
i
t
y
)


/
/
/
 
b
e
l
o
n
g
s
 
t
o
 
t
h
e
 
s
t
y
l
e
 
s
y
s
t
e
m
 
-
-
 
n
o
t
 
j
u
d
g
e
d
 
h
e
r
e
 
(
p
r
o
t
o
t
y
p
e
:
 
i
d
e
n
t
i
t
y
 
c
h
a
i
n


/
/
/
 
f
i
r
s
t
;
 
v
i
s
i
b
i
l
i
t
y
 
c
h
a
i
n
 
e
x
t
e
n
d
s
 
v
i
a
 
t
h
e
 
g
C
S
 
c
h
a
n
n
e
l
 
l
a
t
e
r
)
.


p
u
b
 
f
n
 
p
a
r
e
n
t
_
c
h
a
i
n
_
f
o
r
_
d
o
c
_
c
a
c
h
e
d
(


 
 
 
 
d
o
c
:
 
&
D
o
c
u
m
e
n
t
,


 
 
 
 
c
t
x
:
 
U
n
i
q
S
e
l
C
t
x
,


 
 
 
 
e
l
e
m
_
s
e
l
:
 
&
s
t
r
,


 
 
 
 
m
a
x
_
d
e
p
t
h
:
 
u
s
i
z
e
,


)
 
-
>
 
S
t
r
i
n
g
 
{


 
 
 
 
l
e
t
 
f
i
n
d
 
=
 
|
s
e
l
:
 
&
s
t
r
|
 
f
i
n
d
_
b
y
_
s
e
l
e
c
t
o
r
_
c
a
c
h
e
d
(
d
o
c
,
 
&
c
t
x
,
 
s
e
l
)
;


 
 
 
 
l
e
t
 
u
n
i
q
 
=
 
|
n
o
d
e
:
 
N
o
d
e
I
d
|
 
u
n
i
q
u
e
_
s
e
l
e
c
t
o
r
_
f
o
r
_
n
o
d
e
_
c
a
c
h
e
d
(
d
o
c
,
 
&
c
t
x
,
 
n
o
d
e
)
;


 
 
 
 
l
e
t
 
m
u
t
 
p
a
r
t
s
:
 
V
e
c
<
S
t
r
i
n
g
>
 
=
 
V
e
c
:
:
n
e
w
(
)
;


 
 
 
 
l
e
t
 
m
u
t
 
c
u
r
 
=
 
m
a
t
c
h
 
f
i
n
d
(
e
l
e
m
_
s
e
l
)
 
{


 
 
 
 
 
 
 
 
S
o
m
e
(
n
)
 
=
>
 
n
,


 
 
 
 
 
 
 
 
N
o
n
e
 
=
>
 
r
e
t
u
r
n
 
S
t
r
i
n
g
:
:
n
e
w
(
)
,


 
 
 
 
}
;


 
 
 
 
f
o
r
 
_
 
i
n
 
0
.
.
m
a
x
_
d
e
p
t
h
 
{


 
 
 
 
 
 
 
 
l
e
t
 
S
o
m
e
(
p
)
 
=
 
e
l
e
m
e
n
t
_
p
a
r
e
n
t
(
d
o
c
,
 
c
u
r
)
 
e
l
s
e
 
{


 
 
 
 
 
 
 
 
 
 
 
 
b
r
e
a
k
;


 
 
 
 
 
 
 
 
}
;


 
 
 
 
 
 
 
 
l
e
t
 
p
_
i
s
_
d
o
c
_
e
l
e
m
 
=
 
d
o
c
.
g
e
t
(
p
)
.
i
s
_
s
o
m
e
_
a
n
d
(
|
n
|
 
n
.
p
a
r
e
n
t
 
=
=
 
S
o
m
e
(
d
o
c
.
r
o
o
t
(
)
)
)
;


 
 
 
 
 
 
 
 
l
e
t
 
i
d
 
=
 
i
f
 
p
_
i
s
_
d
o
c
_
e
l
e
m
 
{


 
 
 
 
 
 
 
 
 
 
 
 
S
t
r
i
n
g
:
:
f
r
o
m
(
"
h
t
m
l
"
)


 
 
 
 
 
 
 
 
}
 
e
l
s
e
 
{


 
 
 
 
 
 
 
 
 
 
 
 
u
n
i
q
(
p
)


 
 
 
 
 
 
 
 
 
 
 
 
 
 
 
 
.
o
r
_
e
l
s
e
(
|
|
 
s
h
a
d
o
w
_
c
o
n
t
e
n
t
_
e
n
t
r
y
_
s
e
l
e
c
t
o
r
(
d
o
c
,
 
p
)
)


 
 
 
 
 
 
 
 
 
 
 
 
 
 
 
 
.
u
n
w
r
a
p
_
o
r
_
d
e
f
a
u
l
t
(
)


 
 
 
 
 
 
 
 
}
;


 
 
 
 
 
 
 
 
i
f
 
i
d
.
i
s
_
e
m
p
t
y
(
)
 
{


 
 
 
 
 
 
 
 
 
 
 
 
b
r
e
a
k
;


 
 
 
 
 
 
 
 
}


 
 
 
 
 
 
 
 
p
a
r
t
s
.
p
u
s
h
(
i
d
)
;


 
 
 
 
 
 
 
 
c
u
r
 
=
 
p
;


 
 
 
 
}


 
 
 
 
p
a
r
t
s
.
j
o
i
n
(
"
|
"
)


}

fn parent_selector_for_doc_with<F, U>(doc: &Document, elem_sel: &str, find: F, uniq: U) -> String
where
    F: Fn(&str) -> Option<NodeId>,
    U: Fn(NodeId) -> Option<String>,
{
    let Some(node) = find(elem_sel) else {
        return String::new();
    };
    element_parent(doc, node)
        .and_then(|p| {
            // R5385（reftest caret-eol ×4）：父是根元素（`<html>`，parent 链直达 doc
            // root）→ 返 shim 钉死的裸名规范键 `html`。shim 侧 documentElement 恒
            // `_wrapSelector('html')`（part06 document 常量）、`_parentNodeFor` 的
            // document 跳（html.parentNode = document）特例亦只认裸名 `html`；id/class
            // 锚存续时 [`unique_selector_for_node`] 会把根落成 `html.foo` 式第二键——
            // 该键无元素父（`__zw_parent` 对根返空串）且错过裸名特例，父链在
            // html→document 跳断链（html.parentNode null → document.contains false →
            // Selection in-doc 门 no-op）。body/head 自身带 id/class 的寻址同被本门
            // 收敛（判定在「父是根」侧，与子的寻址形态无关）。
            let p_is_doc_elem = doc.get(p).is_some_and(|n| n.parent == Some(doc.root()));
            if p_is_doc_elem {
                return Some(String::from("html"));
            }
            // s176：父是 shadow 内容（封装查询门使 [`unique_selector_for_node`] 恒
            // None——slot.parentNode === dialog 面）→ compound 定位选择器回落（与
            // s176 读写通道同命名空间，[`find_by_selector`] 单漏斗可解析）。嵌套
            // shadow 内容回落不着（[shadow_content_entry_selector] 守卫）→ 空串，
            // 与本模块 shadow 定位边界一致。
            uniq(p).or_else(|| shadow_content_entry_selector(doc, p))
        })
        .unwrap_or_default()
}

/// impl-010 follow (bundle RFC path 2): one-round-trip ancestor identity chain
/// -- per-level identity same source as [`parent_selector_for_doc_cached`] (root
/// element bare `html`; shadow falls back to shadow_content_entry_selector).
/// `|`-separated; empty segment = chain break. Visibility (display/opacity)
/// belongs to the style system -- not judged here (prototype: identity chain
/// first; visibility chain extends via the gCS channel later).
pub fn parent_chain_for_doc_cached(doc: &Document, ctx: UniqSelCtx, elem_sel: &str, max_depth: usize) -> String {
    let find = |sel: &str| find_by_selector_cached(doc, ctx, sel);
    let uniq = |node: NodeId| unique_selector_for_node_cached(doc, ctx, node);
    let mut parts: Vec<String> = Vec::new();
    let mut cur = match find(elem_sel) {
        Some(n) => n,
        None => return String::new(),
    };
    for _ in 0..max_depth {
        let Some(p) = element_parent(doc, cur) else {
            break;
        };
        let p_is_doc_elem = doc.get(p).is_some_and(|n| n.parent == Some(doc.root()));
        let id = if p_is_doc_elem {
            String::from("html")
        } else {
            uniq(p)
                .or_else(|| shadow_content_entry_selector(doc, p))
                .unwrap_or_default()
        };
        if id.is_empty() {
            break;
        }
        parts.push(id);
        cur = p;
    }
    parts.join("|")
}
