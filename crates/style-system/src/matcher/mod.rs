//! CSS 选择器匹配。
//!
//! 实现选择器与 DOM 元素的匹配逻辑，从右到左遍历选择器部分，
//! 检查标签名、ID、类、属性和伪类。

/// k164：style() Range 数学比较求值（独立模块——本文件超 2000 行上限不再扩）。
pub(crate) mod style_range;

/// 匹配声明结果类型：(属性名, 属性值, 是否important, 特异性, 层索引, 规则序)
/// k272：第 6 元 `rule_seq` ＝ [`push_style_rule_decls`] 入口 `results.len()`
/// 快照——同一次规则出栈的全部声明同值（css-cascade-5 §7.3.6 `revert-rule`
/// 按**样式规则**回滚需要规则身份；同规则声明在级联重选中一体排除）。
pub(crate) type MatchingDecl = (String, String, bool, (u32, u32, u32), Option<usize>, u32);

use hashbrown::{HashMap as FastHashMap, HashSet as FastHashSet};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use zero_css_parser::ast::{
    AttrCaseModifier, AttrNamespace, AttributeMatcher, AttributeSelector, Combinator, ComplexSelector,
    CompoundSelector, PseudoClassSelector, Selector, SubclassSelector, TypeSelector,
};
use zero_dom::{AttrNsScope, Document, NodeId, NodeKind};

// ── 祖先链键摘要预过滤（P-g2b）─────────────────────────────────────────
// 真站形态（g18 诊断，github.com 快照 525KB html + 3.4MB 外部 CSS）：每次样式
// 换代全量 cascade 匹配 2077 元素 × 均值 979 候选 ≈ 204 万次候选匹配，其中
// 后代/子组合器的祖先逐点匹配（O(选择器链) × O(树深) 次 matches_compound）为
// 绝对主项（debug 全量 cascade 17s，其中 parse 280ms 已 memo 化、索引构建 29ms）。
// 预过滤原理：compound 匹配某节点的必要条件是该节点持有 compound 的 tag/id/class
// 键；把这些键沿祖先链做并集摘要（含自身），缺失即整段祖先链无可匹配节点——
// O(1) 精确拒绝，替代 O(树深) 逐点尝试。摘要为**必要条件**集合：命中照旧走原
// 遍历，语义逐位不变；pass 未装填（thread_local 槽空）时完全旁路。

/// 单节点的祖先链键并集：该元素自身 + 全部严格祖先的 (tag 小写, id 值, class token)。
#[derive(Default, Clone)]
struct NodeKeySet {
    /// 严格祖先+自身的 tag 名（ASCII 小写，与 `matches_type` 的
    /// `local_name.eq_ignore_ascii_case` 语义对齐）。
    tags: FastHashSet<String>,
    /// id 属性值（精确串，与 `matches_id` 一致）。
    ids: FastHashSet<String>,
    /// class token（精确串，与 `matches_class` 一致）。
    classes: FastHashSet<String>,
}

impl NodeKeySet {
    fn merge_element(&mut self, doc: &Document, element: NodeId) {
        let node = match doc.get(element) {
            Some(n) => n,
            None => return,
        };
        let NodeKind::Element(elem) = &node.kind else {
            return;
        };
        self.tags.insert(elem.local_name().to_ascii_lowercase());
        if let Some(id) = doc.get_attribute_str(element, "id") {
            self.ids.insert(id.to_string());
        }
        for cls in &elem.class_list {
            self.classes.insert(cls.clone());
        }
    }

    /// compound 的必含键是否全部缺失自祖先链并集（`prev_compound` 匹配任何祖先的
    /// 必要条件逐键核对：tag 至多一个；id/class 各自全部要求在**同一节点**成立，
    /// 但任一键不在整条链并集 ⇒ 该键无所指节点 ⇒ 整个 compound 无可匹配祖先）。
    fn compound_impossible_on_chain(compound: &CompoundSelector, set: &NodeKeySet) -> bool {
        // OPTIMIZATION: 摘要 tag 集合恒为 ASCII 小写；选择器 tag 已小写时直接
        // 借用查找（旧实现每次祖先链预判都 to_ascii_lowercase 分配 String）。
        fn contains_tag(set: &FastHashSet<String>, tag: &str) -> bool {
            if tag.is_ascii() && !tag.bytes().any(|b| b.is_ascii_uppercase()) {
                set.contains(tag)
            } else {
                set.contains(tag.to_ascii_lowercase().as_str())
            }
        }
        match &compound.type_selector {
            Some(TypeSelector::Tag(tag)) if !contains_tag(&set.tags, tag) => {
                return true;
            }
            // 命名空间名与 tag 同键语义（R3757：name 参与分桶/匹配）。
            Some(TypeSelector::Namespaced { name, .. }) if !name.is_empty() && !contains_tag(&set.tags, name) => {
                return true;
            }
            _ => {}
        }
        for sub in &compound.subclass_selectors {
            match sub {
                SubclassSelector::Id(id) if !set.ids.contains(id) => return true,
                SubclassSelector::Class(cls) if !set.classes.contains(cls) => return true,
                // 属性/伪类/伪元素/嵌套标记不构成链级必要键（伪类含状态求值、
                // 属性含值匹配）——缺失判定保守跳过，回退原遍历。
                _ => {}
            }
        }
        false
    }
}

/// 全文档节点 → 祖先链键摘要表（pass 级，`install_pass_ancestor_summaries` 构建）。
struct AncestorSummaries {
    nodes: FastHashMap<NodeId, Rc<NodeKeySet>>,
}

// TLS 去 Drop 包装：带 dtor 的 thread_local! 每个 Android 上耗一个 pthread_key
//（bionic PTHREAD_KEYS_MAX=128 已耗尽 → std rtabort SIGABRT）；缓存随线程
//（≈进程）生命周期结束由 OS 回收，语义不变。
type TlsMemo<T> = std::mem::ManuallyDrop<Option<T>>;

thread_local! {
    /// 当前样式计算 pass 的摘要槽。非元素上下文（如裸 probe）不装填 → 预过滤
    /// 旁路，匹配行为与装填前逐位一致。
    static PASS_ANCESTOR_SUMMARIES: RefCell<TlsMemo<Rc<AncestorSummaries>>> =
        const { RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// pass 级摘要装填守卫：构造时构建并装入摘要，析构时恢复先前值（嵌套 pass 安全）。
pub(crate) struct PassSummariesGuard(Option<Rc<AncestorSummaries>>);

impl Drop for PassSummariesGuard {
    fn drop(&mut self) {
        PASS_ANCESTOR_SUMMARIES.with(|slot| **slot.borrow_mut() = self.0.take());
    }
}

/// pass 入口装填：一次全文档 DFS 构建每节点祖先链键摘要。构建成本 O(节点 ×
/// 链上键数)，远低于其节省的逐候选祖先遍历（g18：github 快照 ~3ms vs cascade 17s）。
pub(crate) fn install_pass_ancestor_summaries(doc: &Document) -> PassSummariesGuard {
    let mut nodes = FastHashMap::new();
    let mut stack = vec![(doc.root(), Rc::new(NodeKeySet::default()))];
    while let Some((nid, parent_set)) = stack.pop() {
        let node = match doc.get(nid) {
            Some(n) => n,
            None => continue,
        };
        let set = match &node.kind {
            NodeKind::Element(_) => {
                let mut s = (*parent_set).clone();
                s.merge_element(doc, nid);
                Rc::new(s)
            }
            _ => parent_set,
        };
        nodes.insert(nid, Rc::clone(&set));
        for child in &node.children {
            stack.push((*child, Rc::clone(&set)));
        }
    }
    let prev = PASS_ANCESTOR_SUMMARIES.with(|slot| slot.borrow_mut().replace(Rc::new(AncestorSummaries { nodes })));
    PassSummariesGuard(prev)
}

/// 读 `current` 的祖先链摘要并判断 compound 是否整链不可能匹配；槽未装填或
/// 节点不在表 → false（旁路回退原遍历）。借用求值，免每次调用克隆 Rc。
fn chain_impossible_on_chain(current: NodeId, compound: &CompoundSelector) -> bool {
    PASS_ANCESTOR_SUMMARIES.with(|slot| {
        let borrowed = slot.borrow();
        let Some(s) = borrowed.as_ref() else {
            return false;
        };
        let Some(set) = s.nodes.get(&current) else {
            return false;
        };
        NodeKeySet::compound_impossible_on_chain(compound, set)
    })
}

/// 检查选择器是否匹配指定 DOM 元素。
///
/// 从右到左遍历选择器的复合选择器链，逐个验证匹配条件。
pub fn matches_selector(doc: &Document, element: NodeId, selector: &Selector) -> bool {
    let parts = &selector.complex.parts;
    if parts.is_empty() {
        return false;
    }

    // 从最后一个复合选择器开始（最右边是目标元素）
    let last_idx = parts.len() - 1;
    let (compound, _) = &parts[last_idx];

    // 首先检查目标元素是否匹配最后一个复合选择器
    if !matches_compound(doc, element, compound) {
        return false;
    }

    // 如果只有一个复合选择器，匹配成功
    if parts.len() == 1 {
        return true;
    }

    // 递归检查前面的复合选择器
    matches_selector_recursive(doc, element, parts, last_idx)
}

/// 递归检查选择器链的其余部分。
///
/// 从目标元素开始，沿 DOM 树向上查找匹配的祖先或兄弟。
fn matches_selector_recursive(
    doc: &Document,
    current: NodeId,
    parts: &[(CompoundSelector, Option<Combinator>)],
    part_idx: usize,
) -> bool {
    if part_idx == 0 {
        return true;
    }

    let (prev_compound, combinator) = &parts[part_idx - 1];

    match combinator {
        Some(Combinator::Descendant) => {
            // P-g2b 祖先链摘要预过滤：`prev_compound` 必含键不在 current 的祖先链
            // 并集（含自身——必要条件超集，误放行仅多走一次原遍历）⇒ 严格祖先
            // 全体不可匹配，O(1) 拒绝。摘要含自身故此处不会漏判「键在 current
            // 上」的形态（descendant 步本就只看严格祖先，多余命中安全）。
            if chain_impossible_on_chain(current, prev_compound) {
                return false;
            }
            // 后代组合器：在任何祖先中查找匹配
            let mut ancestor = doc.parent_node(current);
            while let Some(ancestor_id) = ancestor {
                if matches_compound(doc, ancestor_id, prev_compound)
                    && matches_selector_recursive(doc, ancestor_id, parts, part_idx - 1)
                {
                    return true;
                }
                ancestor = doc.parent_node(ancestor_id);
            }
            false
        }
        Some(Combinator::Child) => {
            // P-g2b 同款预过滤：summary(current) ⊇ parent ∪ ancestors(parent)，
            // 必含键全缺 ⇒ 直接父不可匹配。
            if chain_impossible_on_chain(current, prev_compound) {
                return false;
            }
            // 子组合器：只在直接父元素中查找
            if let Some(parent) = doc.parent_node(current)
                && matches_compound(doc, parent, prev_compound)
            {
                return matches_selector_recursive(doc, parent, parts, part_idx - 1);
            }
            false
        }
        Some(Combinator::NextSibling) => {
            // 相邻兄弟组合器：检查前一个元素兄弟（跳过文本节点）
            let mut sibling = doc.previous_sibling(current);
            while let Some(sib) = sibling {
                if is_element(doc, sib) {
                    if matches_compound(doc, sib, prev_compound) {
                        return matches_selector_recursive(doc, sib, parts, part_idx - 1);
                    }
                    // 找到了元素兄弟但不匹配，+ 组合器要求紧邻的前一个元素兄弟
                    return false;
                }
                sibling = doc.previous_sibling(sib);
            }
            false
        }
        Some(Combinator::SubsequentSibling) => {
            // 通用兄弟组合器：检查所有前面的元素兄弟（跳过文本节点）
            let mut sibling = doc.previous_sibling(current);
            while let Some(sibling_id) = sibling {
                if is_element(doc, sibling_id)
                    && matches_compound(doc, sibling_id, prev_compound)
                    && matches_selector_recursive(doc, sibling_id, parts, part_idx - 1)
                {
                    return true;
                }
                sibling = doc.previous_sibling(sibling_id);
            }
            false
        }
        None => {
            // 没有组合器（不应该发生），尝试继续
            matches_selector_recursive(doc, current, parts, part_idx - 1)
        }
    }
}

/// 检查元素是否匹配复合选择器。
fn matches_compound(doc: &Document, element: NodeId, compound: &CompoundSelector) -> bool {
    // 检查类型选择器（Universal 亦要求节点为元素——matches_type 内统一裁决）
    if let Some(type_sel) = &compound.type_selector
        && !matches_type(doc, element, type_sel)
    {
        return false;
    }

    // 检查所有子类选择器
    for sub in &compound.subclass_selectors {
        if !matches_subclass(doc, element, sub) {
            return false;
        }
    }

    true
}

/// 检查类型选择器是否匹配。
fn matches_type(doc: &Document, element: NodeId, type_sel: &TypeSelector) -> bool {
    let node = match doc.get(element) {
        Some(n) => n,
        None => return false,
    };

    match &node.kind {
        NodeKind::Element(elem) => match type_sel {
            TypeSelector::Universal => true,
            TypeSelector::Tag(tag) => elem.local_name().eq_ignore_ascii_case(tag),
            // R3757（CSS Namespaces 3 §3.1）：`prefix|name` / `*|name`。ns = Some(url)
            // 时按元素命名空间相等比较；ns = None（`*|`）时任意命名空间。空 name
            //（`prefix|*` / `*|*`）= 任意本地名。标签比较维持既有 ASCII 大小写不敏感
            //（HTML 文档语义）。
            TypeSelector::Namespaced { ns, name } => {
                let ns_ok = match ns {
                    Some(url) => elem.namespace() == url,
                    None => true,
                };
                ns_ok && (name.is_empty() || elem.local_name().eq_ignore_ascii_case(name))
            }
        },
        _ => false,
    }
}

/// 检查子类选择器是否匹配。
fn matches_subclass(doc: &Document, element: NodeId, sub: &SubclassSelector) -> bool {
    match sub {
        SubclassSelector::Id(id) => matches_id(doc, element, id),
        SubclassSelector::Class(cls) => matches_class(doc, element, cls),
        SubclassSelector::Attribute(attr) => matches_attribute(doc, element, attr),
        // `&` 嵌套选择器：编译后已被替换为父级化合物，正常路径不应到达此处。
        // 兜底返回 true（匹配任意）——仅未编译残余会命中，不影响正确编译的规则。
        SubclassSelector::Nesting => true,
        SubclassSelector::PseudoClass(pc) => matches_pseudo_class(doc, element, pc),
        SubclassSelector::PseudoElement(pe) => {
            // `::part(<ident-list>)` 不在常规链匹配（css-shadow §5.4：::part 只由
            // originating shadow host 的树上下文求值，常规链无 host 上下文）——
            // 拆解匹配由 `part_selector_matches` 自治（1.3 part 段专用通道）。
            // 这里恒 false 挡住 1.1 常规段收集 Part 形规则（否则其声明绕过
            // part 段出口过滤，见 k133 钉测 test_part_custom_property_decls_filtered）。
            if let zero_css_parser::ast::PseudoElementSelector::Part { .. } = pe {
                return false;
            }
            // 其余伪元素不匹配 DOM 元素
            false
        }
    }
}

/// 检查 ID 选择器是否匹配。
fn matches_id(doc: &Document, element: NodeId, id: &str) -> bool {
    // P11：零拷贝属性读取（每元素×候选选择器高频路径）
    doc.get_attribute_str(element, "id").is_some_and(|v| v == id)
}

/// 检查类选择器是否匹配。
fn matches_class(doc: &Document, element: NodeId, cls: &str) -> bool {
    let node = match doc.get(element) {
        Some(n) => n,
        None => return false,
    };

    match &node.kind {
        NodeKind::Element(elem) => elem.class_list.iter().any(|c| c == cls),
        _ => false,
    }
}

/// 检查属性选择器是否匹配。
fn matches_attribute(doc: &Document, element: NodeId, attr: &AttributeSelector) -> bool {
    // P11：零拷贝属性读取 + 零分配比较（每元素×候选选择器高频路径）。
    // k38393：ns 显式前缀形（CSS Namespaces §css-attr-selectors）经 dom
    // AttrNsScope 单点查找；`Bare` 旧形限定名查找语义不变（any-ns 缺省语义
    // FIXME 挂账）。
    let value = match &attr.namespace {
        AttrNamespace::Bare => match doc.get_attribute_str(element, &attr.name) {
            Some(v) => v,
            None => return false,
        },
        AttrNamespace::AnyNs => match doc.get_attribute_ns(element, &attr.name, AttrNsScope::AnyNs) {
            Some(v) => v,
            None => return false,
        },
        AttrNamespace::NoNs => match doc.get_attribute_ns(element, &attr.name, AttrNsScope::NoNs) {
            Some(v) => v,
            None => return false,
        },
        AttrNamespace::Url(u) => match doc.get_attribute_ns(element, &attr.name, AttrNsScope::Url(u)) {
            Some(v) => v,
            None => return false,
        },
    };

    // CSS Selectors Level 4 §6.3：大小写修饰符三态。
    //   `i` → 强制 ASCII 大小写不敏感（覆盖文档语言默认，无论 HTML/XML）。
    //   `s` → 强制大小写敏感（覆盖文档语言默认）。
    //   缺省 → 按文档语言默认（HTML 不敏感、XML/XHTML 敏感）。
    match attr.case {
        AttrCaseModifier::Insensitive => {
            return match_attr_value_ascii_ci(&attr.matcher, value);
        }
        AttrCaseModifier::Sensitive => {
            return match_attr_value_exact(&attr.matcher, value);
        }
        AttrCaseModifier::Default => {}
    }

    // CSS Selectors §6.3「case-sensitivity depends on the document language」：
    // - XML/XHTML 文档：大小写敏感（WPT attribute-value-selector-008/009 assert `[title="es"]`
    //   不应匹配 `title="ES"`；meta `nonHTML` flag）。
    // ZW 用 html5ever 统一按 HTML 解析，但 parser 检测 DOCTYPE public_id 含 "XHTML" 时置位
    // `content_is_xml`，此处据此分发大小写语义。
    if doc.content_is_xml() {
        return match_attr_value_exact(&attr.matcher, value);
    }

    // 刀k457：HTML 文档属性**值**缺省大小写语义按宿主语言规定（HTML Standard
    // §4.16.2「Case-sensitivity of selectors」）：
    // - HTML 命名空间元素 + 属性名 ∈ legacy ASCII case-insensitive 清单
    //   （lang/type/align/… 46 名）→ ASCII 大小写不敏感。driving：WPT
    //   css3-selectors-lang-024 `[lang|='es']` 匹配 `lang="ES"`；
    //   attribute-case value-case-sensitivity-svg HTML 子测 `[type="foo"]`
    //   匹配 `type="FOO"`。
    // - 其余一律大小写敏感：清单外属性（class/id/title，quirks 模式下也敏感——
    //   同节明确 class/id 选择器 quirks CI 不外溢到属性选择器）、非 HTML
    //   命名空间（SVG）与无命名空间元素上的任何属性。driving：rendering
    //   lists-styles 页 `ol[class=type-a]`/`ol[class=type-A]` 大小写碰撞对
    //   （ref 双规则误并 upper-alpha，4F/页实证）；value-case-sensitivity-svg
    //   SVG/空命名空间子测 `[type="foo"]` 不匹配 `type="FOO"`。
    // 属性**名**仍 ASCII 不敏感（get_attribute_str 查表折叠——HTML 词法面；
    // 清单判定同用 ASCII-ci 比较，选择器名面大小写不致误判）。
    // <https://html.spec.whatwg.org/multipage/semantics-other.html#case-sensitivity-of-selectors>
    if is_legacy_ascii_ci_attr(&attr.name) && element_namespace_is_html(doc, element) {
        return match_attr_value_ascii_ci(&attr.matcher, value);
    }
    match_attr_value_exact(&attr.matcher, value)
}

/// HTML Standard §4.16.2 legacy ASCII case-insensitive attribute 清单：HTML 命名
/// 空间元素上这些属性的选择器**值**匹配 ASCII 大小写不敏感。
/// <https://html.spec.whatwg.org/multipage/semantics-other.html#case-sensitivity-of-selectors>
const HTML_LEGACY_ASCII_CI_ATTRS: [&str; 46] = [
    "accept",
    "accept-charset",
    "align",
    "alink",
    "axis",
    "bgcolor",
    "charset",
    "checked",
    "clear",
    "codetype",
    "color",
    "compact",
    "declare",
    "defer",
    "dir",
    "direction",
    "disabled",
    "enctype",
    "face",
    "frame",
    "hreflang",
    "http-equiv",
    "lang",
    "language",
    "link",
    "media",
    "method",
    "multiple",
    "nohref",
    "noresize",
    "noshade",
    "nowrap",
    "readonly",
    "rel",
    "rev",
    "rules",
    "scope",
    "scrolling",
    "selected",
    "shape",
    "target",
    "text",
    "type",
    "valign",
    "valuetype",
    "vlink",
];

/// 判定属性名是否在 legacy ASCII CI 清单内（ASCII-ci 比较，零分配——先名后树，
/// 清单外属性选择器免 namespace 查询）。
fn is_legacy_ascii_ci_attr(name: &str) -> bool {
    HTML_LEGACY_ASCII_CI_ATTRS.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// 判定元素是否 HTML 命名空间（清单 CI 语义仅适用于 HTML 文档中的 HTML 命名
/// 空间元素；SVG/无命名空间元素上的属性一律值敏感）。
fn element_namespace_is_html(doc: &Document, element: NodeId) -> bool {
    const HTML_NS: &str = "http://www.w3.org/1999/xhtml";
    match doc.get(element) {
        Some(node) => matches!(&node.kind, NodeKind::Element(e) if e.namespace() == HTML_NS),
        None => false,
    }
}

/// ASCII 大小写不敏感的属性值匹配（`to_ascii_lowercase` 后比较的零分配等价——
/// to_ascii_lowercase 仅映射 A-Z 且逐字节，故 lower 后相等 ⇔ eq_ignore_ascii_case，
/// 前缀/后缀/子串同理）。P11：候选评估高频路径，旧实现每次评估 2-3 次堆分配。
fn match_attr_value_ascii_ci(matcher: &AttributeMatcher, value: &str) -> bool {
    match matcher {
        AttributeMatcher::Exists => true,
        AttributeMatcher::Exact(v) => value.eq_ignore_ascii_case(v),
        AttributeMatcher::Includes(v) => value.split_whitespace().any(|part| part.eq_ignore_ascii_case(v)),
        AttributeMatcher::DashMatch(v) => {
            // lower(value) == vl 或 lower(value).starts_with(vl + "-") 的等价：
            // 前缀 ASCII-ci 相等且随后字节恰为 '-'（'-' 不受大小写映射影响）。
            value.eq_ignore_ascii_case(v)
                || (value.len() > v.len()
                    && value.is_char_boundary(v.len())
                    && value.as_bytes()[..v.len()].eq_ignore_ascii_case(v.as_bytes())
                    && value.as_bytes()[v.len()] == b'-')
        }
        AttributeMatcher::Prefix(v) => value.get(..v.len()).is_some_and(|p| p.eq_ignore_ascii_case(v)),
        AttributeMatcher::Suffix(v) => {
            let (n, m) = (value.len(), v.len());
            n >= m && value.get(n - m..).is_some_and(|s| s.eq_ignore_ascii_case(v))
        }
        AttributeMatcher::Substring(v) => {
            // 空串子串恒真（str::contains("") 语义）；windows(0) 会 panic，须先挡。
            let (h, n) = (value.as_bytes(), v.as_bytes());
            n.is_empty() || (h.len() >= n.len() && h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n)))
        }
    }
}

/// 大小写敏感地比较属性值（清单外属性缺省 + XML 文档 + `s` 修饰符强制敏感）。
fn match_attr_value_exact(matcher: &AttributeMatcher, value: &str) -> bool {
    match matcher {
        AttributeMatcher::Exists => true,
        AttributeMatcher::Exact(v) => value == v.as_str(),
        AttributeMatcher::Includes(v) => value.split_whitespace().any(|part| part == v.as_str()),
        AttributeMatcher::DashMatch(v) => value == v.as_str() || value.starts_with(&format!("{v}-")),
        AttributeMatcher::Prefix(v) => value.starts_with(v.as_str()),
        AttributeMatcher::Suffix(v) => value.ends_with(v.as_str()),
        AttributeMatcher::Substring(v) => value.contains(v.as_str()),
    }
}

/// 检查伪类选择器是否匹配。
///
/// 支持有限集：`:first-child`, `:last-child`, `:root`, `:empty`, `:nth-child()`。
fn matches_pseudo_class(doc: &Document, element: NodeId, pc: &PseudoClassSelector) -> bool {
    match pc {
        PseudoClassSelector::Simple(name) => match name.as_str() {
            "first-child" => is_first_child(doc, element),
            "last-child" => is_last_child(doc, element),
            "root" => is_root_element(doc, element),
            "empty" => is_empty_element(doc, element),
            "only-child" => is_first_child(doc, element) && is_last_child(doc, element),
            "first-of-type" => is_first_of_type(doc, element),
            "last-of-type" => is_last_of_type(doc, element),
            "only-of-type" => is_first_of_type(doc, element) && is_last_of_type(doc, element),
            // 表单状态伪类：静态 HTML 下 checkedness/selectedness = 布尔属性存在性（无 JS 交互）
            "checked" => is_checked(doc, element),
            "disabled" => is_disabled(doc, element),
            "enabled" => is_enabled(doc, element),
            "required" => is_required(doc, element),
            "optional" => is_optional(doc, element),
            // `:autofill`/`:-webkit-autofill`——UA 自动填充运行时态（HTML §4.10.7.1），
            // CSS 级联静态面永不匹配（DOM query.rs `PseudoClass::Autofill` 同源；识别
            // 动机：autofill.html test_valid_selector/insertRule 接受面）。
            "autofill" | "-webkit-autofill" => false,
            "read-only" => is_read_only(doc, element),
            "read-write" => is_read_write(doc, element),
            "placeholder-shown" => is_placeholder_shown(doc, element),
            // `:blank`——值空或纯空白的文本输入控件（CSS UI L4 / Selectors L4 §12）。
            // R3300 DOM/CSS 同源：委派 Document::is_blank_element（与 :placeholder-shown 空值检测同源，
            // 但不要求 placeholder 属性）。
            "blank" => doc.is_blank_element(element),
            // :default / :indeterminate：HTML 静态语义（无 JS 交互状态）
            "default" => is_default(doc, element),
            "indeterminate" => is_indeterminate(doc, element),
            // :any-link / :link / :visited：超链接。R5382 起
            // :visited 窄臂匹配**同文档链接**（is_same_document_visited），:link 相应
            // 排除之（Selectors L4 §18：:link = 未访问超链接，与 :visited 互斥）。
            // 无文档 URL / 跨页目标维持全当未访问（隐私安全，见 helper 头注）。
            // 刀58：`:link` 与 DOM 查询引擎（zero-dom query.rs is_hyperlink）同源收窄——
            // HTML `<link>` 是外部资源链接非超链接（hyperlink），不属 `:link`（WPT
            // dom/nodes selectors "not matching link elements with href attributes" 钉面；
            // Chromium `link:link` 不命中）；`<link>` 仅归 `:any-link` 并集。
            "any-link" => is_any_link(doc, element),
            "link" => {
                is_hyperlink(doc, element) && !(visited_self_match_enabled() && is_same_document_visited(doc, element))
            }
            "visited" => {
                visited_self_match_enabled() && is_any_link(doc, element) && is_same_document_visited(doc, element)
            }
            // :scope：文档样式表中等价 :root（匹配文档根元素）。
            "scope" => is_root_element(doc, element),
            // :target：当前文档 URL fragment 指向的唯一元素（CSS Selectors L3 §6.6.2）。
            // 委派 Document 权威方法（R3283 与 DOM 选择器同源，逻辑在 dom/document/target.rs）。
            "target" => doc.is_target_element(element),
            // :focus / :focus-within：运行时焦点状态（CSS Selectors L4 §13/§14）。焦点由 engine
            // JS 桥（.focus()/.blur()）注入 Document，委派 focus 子模块权威判定（与 DOM 选择器
            // 同源）。:focus-visible 留 `_ => false`——键盘 vs 鼠标启发式无运行时交互信号。
            "focus" => doc.is_focus_element(element),
            "focus-within" => doc.has_focus_within(element),
            // `:modal`：运行时模态 dialog 状态（Selectors L4 `:modal-pseudo`；HTML
            // 渲染规范 #modal-dialogs——showModal 进入 top layer 的 dialog）。模态性
            // 只在 engine shim JS 栈，由管线逐帧注入 Document（镜像 :focus 通道），
            // 委派 `is_modal_dialog` 权威判定（与 `dialog:modal` UA 定位同源）。
            "modal" => doc.is_modal_dialog(element),
            // `:filtered`：filterable select 过滤态（whatwg/html #12050 谱系——
            // `<input filter=idref>` 关联 select，输入值变化时文本不匹配的 option
            // 进入过滤态）。过滤态只在 engine shim JS 栈，由桥线程局槽逐查询注入
            // Document（镜像 `:active` 的 `sync_active_state` 通道），委派
            // `is_filtered_option` 权威判定。
            "filtered" => doc.is_filtered_option(element),
            // `:open`/`:closed`——dialog/details open 属性态（CSS Selectors L4
            // #open-state；HTML §4.11.2 dialog / §4.11.1 details）。纯元素属性求值，
            // 复用 zero_dom 权威 helper（R3300 DOM/CSS 同源）。select 臂（刀 k509，
            // HTML §customizable select / css-ui-6）：picker 开合态经 engine 桥注入
            // Document（`set_select_picker_open` 通道，镜像 :filtered），委派
            // `is_select_picker_open` 权威判定（与 DOM 查询同源）。
            "open" | "closed" => {
                let elem = doc.get(element).and_then(|n| match &n.kind {
                    NodeKind::Element(e) => Some(e),
                    _ => None,
                });
                match elem {
                    Some(e) if matches!(e.local_name(), "dialog" | "details") => {
                        (name == "open") == zero_dom::is_open_state_element(e)
                    }
                    Some(e) if e.local_name() == "select" => (name == "open") == doc.is_select_picker_open(element),
                    _ => false,
                }
            }
            // 约束校验伪类（HTML §4.10.20 + CSS Selectors L4）：候选校验元素的约束状态。
            // 委派 Document 权威方法（R3284 与 DOM 选择器同源，逻辑在 dom/document/validation.rs）。
            "valid" => doc.is_valid_element(element),
            "invalid" => doc.is_invalid_element(element),
            "in-range" => doc.is_in_range_element(element),
            "out-of-range" => doc.is_out_of_range_element(element),
            // `:defined`——HTML §3.1.3：内置元素或已升级 custom element 匹配；未升级（合法 CE 名）不匹配。
            // R3299 DOM/CSS 同源；k210 升级为 registry 感知单点 `is_defined_element_state`
            // （非 HTML ns 恒 defined；is 值候选按注入的 registry 表；其余静态近似）——
            // iframe-doc gCS 通道（`__zw_iframe_computed_style`）逐查询注入文档 registry
            // 表，主文档静态级联空表 = 既有近似。
            "defined" => doc
                .get(element)
                .and_then(|n| match &n.kind {
                    zero_dom::NodeKind::Element(e) => Some(zero_dom::is_defined_element_state(e)),
                    _ => None,
                })
                .unwrap_or_default(),
            // `:has-slotted`（csswg-drafts #10586 tentative；css-shadow-1 §3.2.5）：
            // slot 元素有非空展平 slottables 即匹配（嵌套 slot 链递归＋fallback）。
            // k138 委派 Document 权威方法（与 DOM 选择器 HasSlotted 臂同源单源
            // `is_has_slotted_element`）——级联此前落 `_ => false` 使 `:has-slotted`
            // 规则样式永不生效（gCS/reftest 全黑）。非 slot 元素展平表恒空。
            "has-slotted" => doc.is_has_slotted_element(element),
            _ => false, // 不支持的伪类
        },
        // `:state(<ident>)`——HTML §custom-state-pseudo-class（k211）：元素 CustomStateSet
        // 含该 ident。单点 [`zero_dom::is_element_in_state`]（状态印记属性 percent-解码
        // 比对，与 DOM 查询引擎同源）；Part 缀后/Host 内层/nth-of 列表经各自求值臂
        // 复入本臂。
        PseudoClassSelector::State(state) => doc
            .get(element)
            .and_then(|n| match &n.kind {
                zero_dom::NodeKind::Element(e) => Some(zero_dom::is_element_in_state(e, state)),
                _ => None,
            })
            .unwrap_or_default(),
        PseudoClassSelector::Not(selectors) => {
            // :not() 匹配不满足任一选择器的元素
            !selectors.iter().any(|s| matches_selector(doc, element, s))
        }
        PseudoClassSelector::Is(selectors) => {
            // :is() 匹配满足任一选择器的元素
            selectors.iter().any(|s| matches_selector(doc, element, s))
        }
        PseudoClassSelector::Where(selectors) => {
            // :where() 匹配逻辑同 :is()
            selectors.iter().any(|s| matches_selector(doc, element, s))
        }
        PseudoClassSelector::Has(selectors) => {
            // :has() 匹配拥有满足条件的后代/子元素的元素
            selectors.iter().any(|s| matches_has_inner(doc, element, s))
        }
        PseudoClassSelector::NthChild(pattern) => matches_nth_child(doc, element, pattern),
        PseudoClassSelector::NthLastChild(pattern) => matches_nth_last_child(doc, element, pattern),
        PseudoClassSelector::NthChildOf(pattern, of) => matches_nth_child_of(doc, element, pattern, of),
        PseudoClassSelector::NthLastChildOf(pattern, of) => matches_nth_last_child_of(doc, element, pattern, of),
        PseudoClassSelector::NthOfType(pattern) => matches_nth_of_type(doc, element, pattern),
        PseudoClassSelector::NthLastOfType(pattern) => matches_nth_last_of_type(doc, element, pattern),
        // `:lang()`/`:dir()` 委派 Document 权威方法（R3281 与 DOM 选择器同源，逻辑提升见 dom/document/lang_dir.rs）。
        PseudoClassSelector::Lang(range) => doc.matches_lang(element, range),
        PseudoClassSelector::Dir(dir) => doc.matches_dir(element, dir),
        // `:host` / `:host(...)` / `:host-context(...)`（CSS Scoping §3/§4）：常规
        // 匹配路径恒不匹配——宿主段规则由 [`collect_host_declarations_with_media`]
        // 在宿主元素的独立 tree-context 级联段收集（45 号 shadow-dom-rendering M1）。
        // 文档表规则与 shadow 树内元素一律不得经本路径命中宿主段语义。
        PseudoClassSelector::Host(_) | PseudoClassSelector::HostContext(_) => false,
    }
}

/// 检查元素是否为第一个子元素。
fn is_first_child(doc: &Document, element: NodeId) -> bool {
    let parent = match doc.parent_node(element) {
        Some(p) => p,
        None => return false,
    };
    let children = doc.children_slice(parent);
    // 找到第一个元素子节点
    for &child in children {
        if is_element(doc, child) {
            return child == element;
        }
    }
    false
}

/// 检查元素是否为最后一个子元素。
fn is_last_child(doc: &Document, element: NodeId) -> bool {
    let parent = match doc.parent_node(element) {
        Some(p) => p,
        None => return false,
    };
    let children = doc.children_slice(parent);
    // 从后往前找到最后一个元素子节点
    for &child in children.iter().rev() {
        if is_element(doc, child) {
            return child == element;
        }
    }
    false
}

/// 检查元素是否为文档根元素（html）。
fn is_root_element(doc: &Document, element: NodeId) -> bool {
    let parent = match doc.parent_node(element) {
        Some(p) => p,
        None => return false,
    };
    // 父节点是文档根节点
    if let Some(node) = doc.get(parent) {
        matches!(node.kind, NodeKind::Document(_))
    } else {
        false
    }
}

/// 检查元素是否为空（没有子元素或文本节点）。
fn is_empty_element(doc: &Document, element: NodeId) -> bool {
    let children = doc.children_slice(element);
    if children.is_empty() {
        return true;
    }
    // CSS Selectors §:empty：元素无「有内容的子节点」即为空。注释、处理指令、属性、空字符串
    // 文本节点不计入；但**任何非空文本（含纯空白）**都使元素非空（WPT selectors-empty-001.xml
    // line 40 `<test6> </test6>` 在 :not(:empty) 块 → 纯空白文本使元素非空，与 Chromium 一致）。
    for &child in children {
        if let Some(node) = doc.get(child) {
            match &node.kind {
                NodeKind::Element(_) => return false,
                NodeKind::Text(data) if !data.content.is_empty() => return false,
                _ => {}
            }
        }
    }
    true
}

/// 检查元素是否匹配 nth-child 模式。
fn matches_nth_child(doc: &Document, element: NodeId, pattern: &zero_css_parser::ast::NthPattern) -> bool {
    let parent = match doc.parent_node(element) {
        Some(p) => p,
        None => return false,
    };
    let children = doc.children_slice(parent);

    // 计算元素在兄弟中的位置（1-indexed，只计算元素节点）
    let mut index = 0;
    for &child in children {
        if is_element(doc, child) {
            index += 1;
            if child == element {
                return matches_nth_pattern(index, pattern);
            }
        }
    }
    false
}

/// 检查元素是否匹配 nth-last-child 模式（从末尾计数）。
fn matches_nth_last_child(doc: &Document, element: NodeId, pattern: &zero_css_parser::ast::NthPattern) -> bool {
    let parent = match doc.parent_node(element) {
        Some(p) => p,
        None => return false,
    };
    let children = doc.children_slice(parent);

    // 从末尾计数（1-indexed）
    let mut index = 0;
    for &child in children.iter().rev() {
        if is_element(doc, child) {
            index += 1;
            if child == element {
                return matches_nth_pattern(index, pattern);
            }
        }
    }
    false
}

/// 元素是否匹配 `of S` 选择器列表中的任一选择器。
fn matches_any_selector(doc: &Document, element: NodeId, selectors: &[Selector]) -> bool {
    selectors.iter().any(|s| matches_selector(doc, element, s))
}

/// `:nth-child(an+b of S)`（Selectors L4）：元素须匹配 S，且在父元素子代中**仅计匹配 S
/// 的元素**的位置满足 an+b。
fn matches_nth_child_of(
    doc: &Document,
    element: NodeId,
    pattern: &zero_css_parser::ast::NthPattern,
    of_selectors: &[Selector],
) -> bool {
    if !matches_any_selector(doc, element, of_selectors) {
        return false;
    }
    let parent = match doc.parent_node(element) {
        Some(p) => p,
        None => return false,
    };
    let mut index = 0;
    for &child in doc.children_slice(parent) {
        if is_element(doc, child) && matches_any_selector(doc, child, of_selectors) {
            index += 1;
            if child == element {
                return matches_nth_pattern(index, pattern);
            }
        }
    }
    false
}

/// `:nth-last-child(an+b of S)`（Selectors L4）：从末尾仅计匹配 S 的兄弟。
fn matches_nth_last_child_of(
    doc: &Document,
    element: NodeId,
    pattern: &zero_css_parser::ast::NthPattern,
    of_selectors: &[Selector],
) -> bool {
    if !matches_any_selector(doc, element, of_selectors) {
        return false;
    }
    let parent = match doc.parent_node(element) {
        Some(p) => p,
        None => return false,
    };
    let mut index = 0;
    for &child in doc.children_slice(parent).iter().rev() {
        if is_element(doc, child) && matches_any_selector(doc, child, of_selectors) {
            index += 1;
            if child == element {
                return matches_nth_pattern(index, pattern);
            }
        }
    }
    false
}

/// 获取元素的标签名（小写）。
fn element_tag_name(doc: &Document, element: NodeId) -> Option<String> {
    let node = doc.get(element)?;
    match &node.kind {
        zero_dom::NodeKind::Element(e) => Some(e.local_name().to_ascii_lowercase()),
        _ => None,
    }
}

/// 零分配标签名借用：nth-of-type / first/last-of-type 热路径循环逐兄弟比较时避免
/// 每兄弟 `to_ascii_lowercase` 堆分配（tag 比较统一走 `eq_ignore_ascii_case`）。
fn element_local_name(doc: &Document, element: NodeId) -> Option<&str> {
    match &doc.get(element)?.kind {
        zero_dom::NodeKind::Element(e) => Some(e.local_name()),
        _ => None,
    }
}

/// `:checked` 匹配（HTML §4.15）：静态 HTML 下 checkedness/selectedness 由布尔属性决定。
/// 匹配 `<input type="checkbox"|"radio" checked>`（默认 type=text 不匹配）与
/// `<option selected>`；其他元素不匹配。
fn is_checked(doc: &Document, element: NodeId) -> bool {
    let tag = match element_tag_name(doc, element) {
        Some(t) => t,
        None => return false,
    };
    match tag.as_str() {
        "input" => {
            // P11：零拷贝属性读取
            let is_ck = doc
                .get_attribute_str(element, "type")
                .is_some_and(|ty| ty.eq_ignore_ascii_case("checkbox") || ty.eq_ignore_ascii_case("radio"));
            is_ck && doc.get_attribute_str(element, "checked").is_some()
        }
        "option" => doc.get_attribute_str(element, "selected").is_some(),
        _ => false,
    }
}

/// 可禁用元素（HTML spec `:disabled`/`:enabled` 适用集）。
/// 含 `fieldset`——其自身带 disabled 时匹配 `:disabled`（用于禁用态样式）。
fn is_disableable_tag(tag: &str) -> bool {
    matches!(
        tag,
        "input" | "button" | "select" | "textarea" | "optgroup" | "option" | "fieldset"
    )
}

/// 是否为表单控件（`<fieldset disabled>` 禁用传播的目标；不含 fieldset 自身）。
fn is_form_control_tag(tag: &str) -> bool {
    matches!(tag, "input" | "button" | "select" | "textarea" | "optgroup" | "option")
}

/// `:disabled` 匹配（HTML spec §4.10.18）。
/// - 表单控件：经 [`Document::is_effectively_disabled`]——含 `<fieldset disabled>` 祖先传播
///   （首个 `<legend>` 内除外），与 DOM `:disabled` 选择器一致；
/// - `<fieldset>` 自身：带 `disabled` 属性即匹配（用于禁用态样式，非传播）。
fn is_disabled(doc: &Document, element: NodeId) -> bool {
    let tag = match element_tag_name(doc, element) {
        Some(t) => t,
        None => return false,
    };
    if is_form_control_tag(&tag) {
        doc.is_effectively_disabled(element)
    } else {
        // fieldset 自身：按 disabled 属性直判。
        is_disableable_tag(&tag) && doc.get_attribute_str(element, "disabled").is_some()
    }
}

/// `:enabled` 匹配：可禁用元素且非 `:disabled`。
fn is_enabled(doc: &Document, element: NodeId) -> bool {
    let tag = match element_tag_name(doc, element) {
        Some(t) => t,
        None => return false,
    };
    if is_form_control_tag(&tag) {
        !doc.is_effectively_disabled(element)
    } else {
        is_disableable_tag(&tag) && doc.get_attribute_str(element, "disabled").is_none()
    }
}

/// input `type` 状态归一 + required 适用集（HTML §4.10.5.2.2 applies to 表）——
/// dom query.rs 同名助手同源镜像（style-system 与 dom crate 无依赖边，按既有
/// 表单 helper 双份惯例各持一份；未知状态 invalid value default → text）。
fn input_required_applies(doc: &Document, element: NodeId) -> bool {
    const KNOWN: &[&str] = &[
        "hidden",
        "text",
        "search",
        "tel",
        "url",
        "email",
        "password",
        "date",
        "month",
        "week",
        "time",
        "datetime-local",
        "number",
        "range",
        "color",
        "checkbox",
        "radio",
        "file",
        "submit",
        "image",
        "reset",
        "button",
    ];
    let raw = doc
        .get_attribute_str(element, "type")
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let state = if KNOWN.contains(&raw.as_str()) {
        raw
    } else {
        "text".to_string()
    };
    matches!(
        state.as_str(),
        "text"
            | "search"
            | "url"
            | "tel"
            | "email"
            | "password"
            | "date"
            | "month"
            | "week"
            | "time"
            | "datetime-local"
            | "number"
            | "checkbox"
            | "radio"
            | "file"
    )
}

/// `:required` 匹配：可约束元素带 `required` 属性且 required 适用其 input type
///（select/textarea 不按 type 门控；HTML §4.10.7.1）。
fn is_required(doc: &Document, element: NodeId) -> bool {
    let tag = match element_tag_name(doc, element) {
        Some(t) => t,
        None => return false,
    };
    match tag.as_str() {
        "input" => doc.get_attribute_str(element, "required").is_some() && input_required_applies(doc, element),
        "select" | "textarea" => doc.get_attribute_str(element, "required").is_some(),
        _ => false,
    }
}

/// `:optional` 匹配：required 适用的 input 无 `required` 属性；select/textarea 无
/// `required` 属性。required 不适用的 input type（hidden/submit 等）两者皆不匹配
///（HTML §4.10.7.1；required-optional-hidden 钉面同 dom query.rs）。
fn is_optional(doc: &Document, element: NodeId) -> bool {
    let tag = match element_tag_name(doc, element) {
        Some(t) => t,
        None => return false,
    };
    match tag.as_str() {
        // `:optional` = NOT `:required`（required 不适用 input type 恒 `:optional`
        //——WPT required-optional-hidden 钉面，与 dom query.rs 同源）。
        "input" => !(doc.get_attribute_str(element, "required").is_some() && input_required_applies(doc, element)),
        "select" | "textarea" => doc.get_attribute_str(element, "required").is_none(),
        _ => false,
    }
}

/// `:read-write` 匹配（CSS Basic UI）：可编辑表单文本控件——委派
/// [`Document::is_effectively_read_write`]（含 `<fieldset disabled>` 祖先传播禁用判定，
/// 与 DOM `:read-write` 选择器同源）。
fn is_read_write(doc: &Document, element: NodeId) -> bool {
    doc.is_effectively_read_write(element)
}

/// `:read-only` 匹配：非 `:read-write`（所有不可编辑元素，含 `<p>`/`<div>` 等非表单元素）。
fn is_read_only(doc: &Document, element: NodeId) -> bool {
    !is_read_write(doc, element)
}

/// `:placeholder-shown` 匹配（CSS UI）——委派 [`Document::is_placeholder_shown`]
///（与 DOM `:placeholder-shown` 选择器同源）。
fn is_placeholder_shown(doc: &Document, element: NodeId) -> bool {
    doc.is_placeholder_shown(element)
}

/// `:default` 匹配（HTML §4.15）——委派 [`Document::is_default_form_element`]
///（与 DOM `:default` 选择器同源）。
fn is_default(doc: &Document, element: NodeId) -> bool {
    doc.is_default_form_element(element)
}

/// `:indeterminate` 匹配（HTML §4.15 静态可判定子集）——委派 [`Document::is_indeterminate`]
///（与 DOM `:indeterminate` 选择器同源）。
fn is_indeterminate(doc: &Document, element: NodeId) -> bool {
    doc.is_indeterminate(element)
}

/// `:any-link` 匹配（CSS Selectors L4 §18）：超链接源锚并集——`<a>`/`<area>`/`<link>`
/// 带 `href` 属性。`:link` 的超链接窄集见 [`is_hyperlink`]。
fn is_any_link(doc: &Document, element: NodeId) -> bool {
    let Some(tag) = element_tag_name(doc, element) else {
        return false;
    };
    if !matches!(tag.as_str(), "a" | "area" | "link") {
        return false;
    }
    doc.get_attribute_str(element, "href").is_some()
}

/// `:link` 匹配（CSS Selectors L4 §18）：**超链接**元素——`<a>`/`<area>` 带 `href` 属性。
/// HTML `<link>` 是外部资源链接非超链接，不属 `:link`（仅归 `:any-link` 并集）——
/// 与 zero-dom `query::is_hyperlink` 同源（R3300 DOM/CSS 一致性；WPT dom/nodes
/// selectors 套件 "not matching link elements with href attributes" 钉面）。
fn is_hyperlink(doc: &Document, element: NodeId) -> bool {
    let Some(tag) = element_tag_name(doc, element) else {
        return false;
    };
    if !matches!(tag.as_str(), "a" | "area") {
        return false;
    }
    doc.get_attribute_str(element, "href").is_some()
}

/// `:visited` 同文档链接窄臂（CSS Selectors L4 §18；driving: css-color-5
/// color-mix-currentcolor-visited ✗1.15%——`<a href="">` 按 HTML 语义解析为文档
/// 自身 URL，而当前文档天然已访问，Chromium 同此；a:visited{green} 需命中，
/// :link 相应不匹配）。窄口径仅认 `href=""` 与纯 fragment href（文档 URL +
/// fragment，同为同文档引用）；其余相对/绝对跨页目标**维持不匹配**——完整 URL
/// 解析比对与浏览器历史源（宿主桥）未集成，Selectors L4 privacy 注记下跨页
/// visited 状态须历史集成后再开（FIXME，挂账 zero-web 流宿主桥；DOM 侧 query
/// 选择器 `PseudoClass::Visited => false` 镜像开臂同账）。文档 URL 未注入
/// （管线外直接 compute_styles 的测试/嵌入语境）→ 不匹配（维持 R3281 全当
/// 未访问，既有断言不翻转）。
fn is_same_document_visited(doc: &Document, element: NodeId) -> bool {
    // gCS 隐私通道生效期同文档 visited 一律按未访问回值——:visited 臂相应置
    // false，:link 臂经取反自动恢复全匹配（两臂公式共用本 helper，单点门）。
    // paint 管线不置位，a:visited 真匹配维持 R5382 reftest 面。
    !gcs_privacy_pass()
        && doc.url().is_some()
        && doc
            .get_attribute_str(element, "href")
            .is_some_and(|href| href.is_empty() || href.starts_with('#'))
}

/// R5382 kill-switch 读取（进程级缓存）：`ZW_VISITED_SELF_MATCH=0` 回退 :visited
/// 永不匹配 / :link 全匹配旧行为。OnceLock 同 intrinsic_sizing
/// `mc_contain_size_fix_enabled` 热路径口径（伪类臂逐元素求值，不耐受 env 扫描）。
fn visited_self_match_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ZW_VISITED_SELF_MATCH").as_deref() != Ok("0"))
}

// gCS 隐私谎报通道深度（刀k38442d）：Selectors L4 §18 privacy——getComputedStyle
// 须按未访问语义回值，禁止 visited 色经继承 currentcolor 泄漏进 gCS（css-color-5
// relative-currentcolor-visited-getcomputedstyle /
// color-mix-currentcolor-visited-getcomputedstyle ✗ 双案锚）。深度计数支持嵌套
// consult（gCS 咨询回调内再进同通道），归零即复位；每线程独立，同 computed.rs
// ACTIVE_VIEWPORT 口径。spec: https://drafts.csswg.org/selectors-4/#privacy
thread_local! {
    static GCS_PRIVACY_PASS_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// 进入 gCS 隐私谎报通道：作用域内 `:visited` 同文档臂按未访问回值（永不匹配）。
/// RAII 守卫 drop 即退栈，panic 安全；由 gCS 桥代际缓存入口（engine
/// `with_cached_document_styles`）包裹整个 compute+consult 作用域。
pub fn gcs_privacy_pass_enter() -> GcsPrivacyPassGuard {
    GCS_PRIVACY_PASS_DEPTH.with(|d| d.set(d.get().saturating_add(1)));
    GcsPrivacyPassGuard
}

/// [`gcs_privacy_pass_enter`] 的 RAII 守卫。
pub struct GcsPrivacyPassGuard;

impl Drop for GcsPrivacyPassGuard {
    fn drop(&mut self) {
        GCS_PRIVACY_PASS_DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

/// gCS 隐私通道是否生效（深度 > 0）。伪类臂逐元素读取，Cell 直读不经 env。
fn gcs_privacy_pass() -> bool {
    GCS_PRIVACY_PASS_DEPTH.with(|d| d.get() != 0)
}

/// 检查元素是否是同类型中的第一个。
fn is_first_of_type(doc: &Document, element: NodeId) -> bool {
    let Some(tag) = element_local_name(doc, element) else {
        return false;
    };
    let parent = match doc.parent_node(element) {
        Some(p) => p,
        None => return false,
    };
    let children = doc.children_slice(parent);

    // 找到第一个同类型的兄弟
    for &child in children {
        if is_element(doc, child)
            && let Some(child_tag) = element_local_name(doc, child)
            && child_tag.eq_ignore_ascii_case(tag)
        {
            return child == element;
        }
    }
    false
}

/// 检查元素是否是同类型中的最后一个。
fn is_last_of_type(doc: &Document, element: NodeId) -> bool {
    let Some(tag) = element_local_name(doc, element) else {
        return false;
    };
    let parent = match doc.parent_node(element) {
        Some(p) => p,
        None => return false,
    };
    let children = doc.children_slice(parent);

    // 找到最后一个同类型的兄弟
    for &child in children.iter().rev() {
        if is_element(doc, child)
            && let Some(child_tag) = element_local_name(doc, child)
            && child_tag.eq_ignore_ascii_case(tag)
        {
            return child == element;
        }
    }
    false
}

/// 检查元素是否匹配 nth-of-type 模式。
fn matches_nth_of_type(doc: &Document, element: NodeId, pattern: &zero_css_parser::ast::NthPattern) -> bool {
    let Some(tag) = element_local_name(doc, element) else {
        return false;
    };
    let parent = match doc.parent_node(element) {
        Some(p) => p,
        None => return false,
    };
    let children = doc.children_slice(parent);

    // 计算同类型兄弟中的位置（1-indexed）
    let mut index = 0;
    for &child in children {
        if is_element(doc, child)
            && let Some(child_tag) = element_local_name(doc, child)
            && child_tag.eq_ignore_ascii_case(tag)
        {
            index += 1;
            if child == element {
                return matches_nth_pattern(index, pattern);
            }
        }
    }
    false
}

/// 检查元素是否匹配 nth-last-of-type 模式（从末尾计数）。
fn matches_nth_last_of_type(doc: &Document, element: NodeId, pattern: &zero_css_parser::ast::NthPattern) -> bool {
    let Some(tag) = element_local_name(doc, element) else {
        return false;
    };
    let parent = match doc.parent_node(element) {
        Some(p) => p,
        None => return false,
    };
    let children = doc.children_slice(parent);

    // 从末尾计数（1-indexed，只数同类型元素）
    let mut index = 0;
    for &child in children.iter().rev() {
        if is_element(doc, child)
            && let Some(child_tag) = element_local_name(doc, child)
            && child_tag.eq_ignore_ascii_case(tag)
        {
            index += 1;
            if child == element {
                return matches_nth_pattern(index, pattern);
            }
        }
    }
    false
}

/// 检查 `:has()` 内部选择器是否匹配当前元素的某个后代或子元素。
///
/// 选择器的最后一个复合选择器是匹配目标。我们遍历元素的后代，
/// 找到匹配最后一个复合选择器的节点，然后验证组合器链。
fn matches_has_inner(doc: &Document, element: NodeId, selector: &Selector) -> bool {
    let parts = &selector.complex.parts;
    if parts.is_empty() {
        return false;
    }

    let last_idx = parts.len() - 1;
    let (last_compound, _) = &parts[last_idx];

    // 相对实参（k38359，Selectors L4 §4.5 <relative-selector>——`:has()` 以锚为
    // 隐式 `:scope`）：解析端（consume_selector）为先导组合器注入隐式主题
    // Universal——parts[0]＝主题、parts[0].1＝先导组合器。形状判据：链长 ≥2 且
    // parts[0] 为空 Universal（裸 `*` 开头的非相对实参形状同构，但空 Universal
    // 恒匹配、跳过验证无行为差）。无先导组合器的实参不注入主题，走非相对形。
    let leading = if parts.len() >= 2
        && matches!(
            parts[0].0.type_selector,
            Some(zero_css_parser::ast::TypeSelector::Universal)
        )
        && parts[0].0.subclass_selectors.is_empty()
    {
        parts[0].1
    } else {
        None
    };

    let mut search_candidates = Vec::new();
    match leading {
        // `+`：紧邻后元素兄弟及其子树（余链目标可在其子树内，如 `:has(+ .a .b)`）。
        Some(Combinator::NextSibling) => {
            let mut sib = doc.next_sibling(element);
            while let Some(s) = sib {
                if is_element(doc, s) {
                    search_candidates.push(s);
                    collect_descendants(doc, s, &mut search_candidates);
                    break;
                }
                sib = doc.next_sibling(s);
            }
        }
        // `~`：全部后元素兄弟及其子树（`:has(~ .a .b)` 同上）。
        Some(Combinator::SubsequentSibling) => {
            let mut sib = doc.next_sibling(element);
            while let Some(s) = sib {
                if is_element(doc, s) {
                    search_candidates.push(s);
                    collect_descendants(doc, s, &mut search_candidates);
                }
                sib = doc.next_sibling(s);
            }
        }
        _ => {
            // 非相对形／`>` 先导形：末前组合器 Child 只搜直接子元素，否则全部
            // 后代（`>` 链形精度由走臂停位锚关系回检兜住）。
            let search_direct_children_only =
                parts.len() >= 2 && matches!(parts[last_idx - 1].1, Some(Combinator::Child));
            if search_direct_children_only {
                for &child in doc.children_slice(element) {
                    if is_element(doc, child) {
                        search_candidates.push(child);
                    }
                }
            } else {
                collect_descendants(doc, element, &mut search_candidates);
            }
        }
    }

    // 停位：相对形停在实参首 compound（parts[1]，隐式主题已由停位锚关系回检
    // 替代）；非相对形停位 0（现行为）。
    let stop_idx = if leading.is_some() { 1 } else { 0 };

    // 检查每个候选元素是否匹配完整选择器
    for &candidate in &search_candidates {
        if matches_compound(doc, candidate, last_compound)
            && matches_has_selector_chain(doc, candidate, parts, last_idx, stop_idx, leading, element)
        {
            return true;
        }
    }

    false
}

/// 递归收集所有后代元素节点。
fn collect_descendants(doc: &Document, element: NodeId, result: &mut Vec<NodeId>) {
    for &child in doc.children_slice(element) {
        if is_element(doc, child) {
            result.push(child);
            collect_descendants(doc, child, result);
        }
    }
}

/// 验证 `:has()` 内部选择器的组合器链。
///
/// `candidate` 是匹配最后一个复合选择器的元素。`stop_idx`/`leading`/`anchor`
/// 服务相对实参（k38359，Selectors L4 §4.5 <relative-selector>）：走臂抵达
/// 实参首 compound（`stop_idx`）时按先导组合器 `leading` 回检停位元素与锚
/// `anchor` 的关系——`>` 须为锚直接子（补 `:has(> .a .b)` 链形此前无锚约束
/// 的假绿）、`+`/`~` 须为锚后继元素兄弟。非相对形 `stop_idx`＝0 恒真（现行为）。
fn matches_has_selector_chain(
    doc: &Document,
    candidate: NodeId,
    parts: &[(CompoundSelector, Option<Combinator>)],
    part_idx: usize,
    stop_idx: usize,
    leading: Option<Combinator>,
    anchor: NodeId,
) -> bool {
    if part_idx == stop_idx {
        return match leading {
            Some(Combinator::Child) => doc.parent_node(candidate) == Some(anchor),
            Some(Combinator::NextSibling) => next_element_sibling(doc, anchor) == Some(candidate),
            Some(Combinator::SubsequentSibling) => {
                let mut sib = doc.previous_sibling(candidate);
                while let Some(s) = sib {
                    if s == anchor {
                        return true;
                    }
                    sib = doc.previous_sibling(s);
                }
                false
            }
            _ => true,
        };
    }

    let (prev_compound, combinator) = &parts[part_idx - 1];

    match combinator {
        Some(Combinator::Descendant) => {
            // 后代：candidate 的某个祖先必须匹配 prev_compound
            let mut ancestor = doc.parent_node(candidate);
            while let Some(ancestor_id) = ancestor {
                if matches_compound(doc, ancestor_id, prev_compound)
                    && matches_has_selector_chain(doc, ancestor_id, parts, part_idx - 1, stop_idx, leading, anchor)
                {
                    return true;
                }
                ancestor = doc.parent_node(ancestor_id);
            }
            false
        }
        Some(Combinator::Child) => {
            // 子元素：candidate 的直接父元素必须匹配 prev_compound
            if let Some(parent) = doc.parent_node(candidate)
                && is_element(doc, parent)
                && matches_compound(doc, parent, prev_compound)
            {
                return matches_has_selector_chain(doc, parent, parts, part_idx - 1, stop_idx, leading, anchor);
            }
            false
        }
        Some(Combinator::NextSibling) => {
            // 相邻兄弟组合器：检查前一个元素兄弟（跳过文本节点）
            let mut sibling = doc.previous_sibling(candidate);
            while let Some(sib) = sibling {
                if is_element(doc, sib) {
                    if matches_compound(doc, sib, prev_compound) {
                        return matches_has_selector_chain(doc, sib, parts, part_idx - 1, stop_idx, leading, anchor);
                    }
                    return false;
                }
                sibling = doc.previous_sibling(sib);
            }
            false
        }
        Some(Combinator::SubsequentSibling) => {
            // 通用兄弟组合器：检查所有前面的元素兄弟（跳过文本节点）
            let mut sibling = doc.previous_sibling(candidate);
            while let Some(sibling_id) = sibling {
                if is_element(doc, sibling_id)
                    && matches_compound(doc, sibling_id, prev_compound)
                    && matches_has_selector_chain(doc, sibling_id, parts, part_idx - 1, stop_idx, leading, anchor)
                {
                    return true;
                }
                sibling = doc.previous_sibling(sibling_id);
            }
            false
        }
        None => matches_has_selector_chain(doc, candidate, parts, part_idx - 1, stop_idx, leading, anchor),
    }
}

/// 紧邻的后一个元素兄弟（`:has(+ …)` 停位锚关系回检；镜像既有
/// previous-sibling 行走模式，跳过文本节点）。
fn next_element_sibling(doc: &Document, node: NodeId) -> Option<NodeId> {
    let mut sib = doc.next_sibling(node);
    while let Some(s) = sib {
        if is_element(doc, s) {
            return Some(s);
        }
        sib = doc.next_sibling(s);
    }
    None
}

/// 检查位置是否匹配 an+b 模式。
fn matches_nth_pattern(index: i32, pattern: &zero_css_parser::ast::NthPattern) -> bool {
    let a = pattern.a;
    let b = pattern.b;

    if a == 0 {
        // 只有 b：精确匹配
        index == b
    } else {
        // an+b：检查 (index - b) 是否能被 a 整除且结果 >= 0
        let diff = index - b;
        if a > 0 {
            diff >= 0 && diff % a == 0
        } else {
            diff <= 0 && diff % a == 0
        }
    }
}

/// 检查节点是否为元素节点。
fn is_element(doc: &Document, node: NodeId) -> bool {
    doc.get(node)
        .map(|n| matches!(n.kind, NodeKind::Element(_)))
        .unwrap_or(false)
}

/// 容器查询评估上下文。
///
/// 包含查询所需的容器尺寸信息。
/// 在完整实现中，此上下文由布局引擎提供。
#[derive(Debug, Clone)]
pub struct ContainerContext {
    /// 容器宽度（px）。
    pub container_width: Option<f64>,
    /// 容器高度（px）。
    pub container_height: Option<f64>,
    /// R4582：style query 具名容器表——链上 container-name 非空条目的
    /// (name, 该容器 custom properties 快照)，**近端在后**。具名 style() 条件按名
    /// 从近到远取第一个同名容器（css-contain-3：style query 不要求 container-type，
    /// 具名即容器）。
    pub style_named: Vec<(String, Option<std::sync::Arc<HashMap<String, String>>>)>,
    /// R4582：链顶（最近容器，含 style-only 容器）custom properties 快照——
    /// 无名 `style(...)` 条件的求值对象。
    pub nearest_custom: Option<std::sync::Arc<HashMap<String, String>>>,
    /// k165：链顶容器元素属性快照（小写名→值）——style() Range 条件 attr()
    /// 操作数读取（无名条件取链顶；具名容器不走此通道）。
    pub nearest_attrs: Option<std::sync::Arc<HashMap<String, String>>>,
    /// k160：被查询尺寸容器的块流方向（vertical-rl/lr = true）——inline/block
    /// 尺寸特征轴换轴判定（装配自链上最近 is_size 条目的 vertical_flow）。
    pub container_vertical: bool,
}

/// R4124：容器链条目——一个查询容器祖先的可用信息。
///
/// `width`/`height` 为该容器的 content-box 尺寸（px）：静态可推（祖先显式 Px 宽减
/// 自身 border/padding）时 Some；auto/百分比等不可静态解析的轴为 None（该轴条件
/// unknown → false，规范行为）。`name` 为 container-name（无则 None）。
/// R4582：`is_size` = container-type ≠ normal（尺寸查询/cq 单位容器）；仅
/// container-name 的元素入链但 `is_size = false`（style query 容器，无尺寸遏制——
/// 其尺寸轴对尺寸查询恒 unknown）。
#[derive(Debug, Clone)]
pub struct ContainerEntry {
    /// container-name（`container: name size` / `container-name`）。
    pub name: Option<String>,
    /// 容器 content-box 宽（px）；不可静态解析为 None。
    pub width: Option<f64>,
    /// 容器 content-box 高（px）；不可静态解析为 None。
    pub height: Option<f64>,
    /// container-type ≠ normal（尺寸容器）。
    pub is_size: bool,
    /// R4582：该容器的 custom properties 快照（压链时刻，含其自身声明——style query
    /// 求值对象）。None = 压链处不可得（如伪元素 originating 入链路径），style 条件
    /// unknown → false。
    pub custom: Option<std::sync::Arc<HashMap<String, String>>>,
    /// k165：该容器的元素属性快照（小写名→值）——style() Range 条件 attr()
    /// 操作数读取。None = 无属性元素或压链处不可得（attr() 查缺席属性同
    /// invalid → false，观察等价零开销）。
    pub attrs: Option<std::sync::Arc<HashMap<String, String>>>,
    /// k160：容器块流是否垂直（writing-mode vertical-rl/lr）——css-contain-3
    /// `inline-size`/`block-size` 特征轴随书写模式换轴（vertical 容器 inline 轴＝高、
    /// block 轴＝宽）；width/height/aspect-ratio/orientation 恒物理轴。
    pub vertical_flow: bool,
}

impl ContainerContext {
    /// 创建空的容器上下文。
    pub fn new() -> Self {
        Self {
            container_width: None,
            container_height: None,
            style_named: Vec::new(),
            nearest_custom: None,
            nearest_attrs: None,
            container_vertical: false,
        }
    }

    /// 创建带尺寸的容器上下文。
    pub fn with_size(width: f64, height: f64) -> Self {
        Self {
            container_width: Some(width),
            container_height: Some(height),
            style_named: Vec::new(),
            nearest_custom: None,
            nearest_attrs: None,
            container_vertical: false,
        }
    }
}

impl Default for ContainerContext {
    fn default() -> Self {
        Self::new()
    }
}

/// 解析长度字符串为像素值。
///
/// 辅助函数，将 parse_length 结果提取为 f64 像素值。
/// R4582：style query 串等值的空白折叠（token 序列比较，css-conditional-5：
/// 非注册自定义属性按 token 流等值，连续空白视为单空格）。
fn collapse_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn length_to_px(value_str: &str) -> Option<f64> {
    use zero_css_parser::values::parse_length;
    parse_length(value_str.trim()).map(|l| match l {
        zero_css_parser::values::LengthValue::Px(n) => n,
        _ => 0.0,
    })
}

/// 根据特性名获取用于比较的容器尺寸（忽略 min-/max- 前缀）。
///
/// k160（css-contain-3 §container size features）：`inline-size`/`block-size`
/// 特征轴随容器书写模式——vertical-rl/lr 容器 inline 轴＝高、block 轴＝宽
/// （horizontal-tb 反之）；`width`/`height`/`aspect-ratio`/`orientation`
/// 恒物理轴（driving: size-feature-evaluation .vertical 六键）。
fn get_axis_size(ctx: &ContainerContext, feature: &str) -> Option<f64> {
    let base = feature.trim_start_matches("min-").trim_start_matches("max-");
    match base {
        "inline-size" => {
            if ctx.container_vertical {
                ctx.container_height
            } else {
                ctx.container_width
            }
        }
        "block-size" => {
            if ctx.container_vertical {
                ctx.container_width
            } else {
                ctx.container_height
            }
        }
        "width" => ctx.container_width,
        "height" => ctx.container_height,
        _ => None,
    }
}

/// 容器宽高比 w/h（css-contain-3 aspect-ratio 特征轴；高缺席或 ≤ 0 → None）。
fn container_aspect_ratio(ctx: &ContainerContext) -> Option<f64> {
    let w = ctx.container_width?;
    let h = ctx.container_height?;
    if h <= 0.0 {
        return None;
    }
    Some(w / h)
}

/// 比率值解析（css-values-4 `<ratio>`：`a/b` 或单数值，unitless）。
fn parse_ratio_value(v: &str) -> Option<f64> {
    let v = v.trim();
    if let Some((a, b)) = v.split_once('/') {
        let a = a.trim().parse::<f64>().ok()?;
        let b = b.trim().parse::<f64>().ok()?;
        (b != 0.0).then_some(a / b)
    } else {
        v.parse::<f64>().ok()
    }
}

/// 容器条件值解析（k160）——长度/计算值/比率/orientation 关键字统一入口。
/// 此前仅 parse_length：`calc()`/`max()` 值与 `1/2` 比率、`portrait` 关键字均
/// 不可解析＝unknown。`calc()`/`max()`/`min()`/`clamp()` 无元素语境按根 16px
/// 回落（k153 `eval_calc_with_default_font` 先例；% 无基准 fail-closed）；
/// `a/b` 比率仅 aspect-ratio 族特征接受；orientation 关键字返回判别哨
///（portrait=1.0/landscape=0.0，供 unknown-guard 放行，orientation 臂独立求值）。
fn cond_value_px(value: &str, feature: &str) -> Option<f64> {
    use zero_css_parser::values::{parse_calc, parse_math_function};
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    let base = feature.trim_start_matches("min-").trim_start_matches("max-");
    if base == "aspect-ratio" {
        if let Some(r) = parse_ratio_value(v) {
            return Some(r);
        }
    }
    if base == "orientation" {
        return match v.to_ascii_lowercase().as_str() {
            "portrait" => Some(1.0),
            "landscape" => Some(0.0),
            _ => None,
        };
    }
    // 计算值优先于 length_to_px——parse_length 会把 max()/min() 包成不透明
    // LengthValue::Calc 变体，length_to_px 非 Px 折 0.0 毒化比较（k160 钉测
    // `max(10px, 10em)` 实证）；求值失败（% 无基准 fail-closed）＝unknown。
    if let Some(expr) = parse_calc(v).or_else(|| parse_math_function(v)) {
        return zero_css_parser::values::eval_calc_with_default_font(&expr);
    }
    length_to_px(v)
}

/// 评估 @container 条件。
///
/// 基于 ContainerContext 中的容器尺寸评估容器查询条件。
/// 支持冒号语法 `(min-width: 400px)`、比较运算符 `(width > 300px)`、
/// 范围语法 `(200px <= width <= 500px)`。
/// 没有容器上下文时，@container 规则不应用。
///
/// R4124：规则带 name（`@container card (min-width: 100px)`）时按容器链向上找
/// 首个 name 匹配的容器（css-conditional-5 §container-queries：named container
/// lookup）；`ctx` 已由调用方按 name 选好（None = 无匹配容器 → false）。
pub(crate) fn evaluate_container_condition(
    container_rule: &zero_css_parser::ast::ContainerRule,
    container_ctx: Option<&ContainerContext>,
) -> bool {
    let Some(ctx) = container_ctx else {
        // 无容器上下文（无最近容器 / name 无匹配 / 无 viewport），不应用 @container 规则
        return false;
    };

    // R4126（css-conditional-5 §container-queries）：多条件逗号分隔 = OR——
    // `condition` 与 `extra_conditions` 任一为真即应用（任一段无法解析按 false 计）。
    let eval_one = |condition: &zero_css_parser::ast::ContainerCondition| -> bool {
        eval_container_cond_one(condition, &container_rule.name, ctx)
    };

    if eval_one(&container_rule.condition) {
        return true;
    }
    container_rule.extra_conditions.iter().any(&eval_one)
}

/// 条件树是否含 unknown 节点（css-contain-3 unknown 污染语义的整树判定——
/// k160 入口守卫 [`eval_container_cond_one`] 的谓词；Not/And/Or 递归下钻）。
/// unknown 源两类：AST Unknown 变体（general-enclosed，语法保留语义未知）＋
/// 尺寸叶在**当前容器语境**下不可求值（k160 修订 [`size_cond_unknown`]——轴
/// 未受支持/界值不可解析，or/and/not 组合内病毒传播）。Style/True 为已知叶。
fn cond_has_unknown(condition: &zero_css_parser::ast::ContainerCondition, ctx: &ContainerContext) -> bool {
    use zero_css_parser::ast::ContainerCondition as CC;
    match condition {
        CC::Unknown(_) => true,
        CC::Not(inner) => cond_has_unknown(inner, ctx),
        CC::And(l, r) | CC::Or(l, r) => cond_has_unknown(l, ctx) || cond_has_unknown(r, ctx),
        CC::Named(_, inner) => cond_has_unknown(inner, ctx),
        CC::Size(sc) | CC::InlineSize(sc) => size_cond_unknown(sc, ctx),
        CC::Style { .. } | CC::StyleRange { .. } | CC::True => false,
    }
}

/// 尺寸叶条件在当前容器语境下是否 unknown（css-contain-3：轴未受支持的特征/
/// 界值不可解析＝查询 unknown——`or`/`and`/`not` 组合内病毒传播，整查询不匹配。
/// k160 修订：此前尺寸叶仅 AST Unknown 变体入守卫，轴缺席（inline-size 容器查
/// block 轴）/orientation·aspect-ratio 双轴缺/值不可解析仅在 negated 前缀守卫
/// 早退——`or` 半段短路泄漏（`((height > 0px) or (width > 0px))` inline-size
/// 容器错判 true）与 `not (orientation)` 取反泄漏。driving: unsupported-axis
/// 5 键。
fn size_cond_unknown(sc: &zero_css_parser::ast::ContainerSizeCondition, ctx: &ContainerContext) -> bool {
    let feature = sc.feature.to_ascii_lowercase();
    let base = feature.trim_start_matches("min-").trim_start_matches("max-");
    let boolean_form = sc.operator.is_none() && sc.value.is_empty() && sc.range_min.is_none();
    if matches!(base, "aspect-ratio" | "orientation") {
        // 双轴特征：任一轴缺席（inline-size 容器 block 轴 unknown）＝unknown
        //（css-contain-3：orientation/aspect-ratio 需双轴可求值）。
        if ctx.container_width.is_none() || ctx.container_height.is_none() {
            return true;
        }
        if boolean_form {
            return false;
        }
        // 值域（比率/方向关键字）解析失败＝unknown（cond_value_px 统一入口）
        return cond_value_px(&sc.value, &feature).is_none();
    }
    let axis_known = get_axis_size(ctx, &feature).is_some();
    if boolean_form {
        return !axis_known;
    }
    if !axis_known {
        return true;
    }
    if let (Some(mn), Some(mx)) = (&sc.range_min, &sc.range_max) {
        return cond_value_px(mn, &feature).is_none() || cond_value_px(mx, &feature).is_none();
    }
    cond_value_px(&sc.value, &feature).is_none()
}

/// 单条件段求值（k158 自闭包提取为独立 fn——And 臂需递归调用本函数，闭包
/// 无法自引用）。语义与原 eval_one 闭包逐位恒等：Not 解包／Style 串等值／
/// And 递归 and／Size 尺寸三形（range/op/colon）。
fn eval_container_cond_one(
    condition: &zero_css_parser::ast::ContainerCondition,
    rule_name: &Option<String>,
    ctx: &ContainerContext,
) -> bool {
    // OPTIMIZATION：unknown 污染守卫只对整棵树做一次；And/Or/Named 递归子节点
    // 已由根守卫覆盖（整树无 unknown 才进入 eval_node），避免每层重复遍历条件树。
    if cond_has_unknown(condition, ctx) {
        return false;
    }
    eval_container_cond_node(condition, rule_name, ctx)
}

fn eval_container_cond_node(
    condition: &zero_css_parser::ast::ContainerCondition,
    rule_name: &Option<String>,
    ctx: &ContainerContext,
) -> bool {
    // k160 修订（css-conditional-5 §container-queries）：带段名条件——段名覆盖
    // rule_name 递归（style() 域按段名查链上具名容器；comma-separated-invalidation
    // `--container style(--container: yes)` 第二段此前按 rule_name=None 走
    // nearest-custom 通道错配容器）。其余维度（unknown/段内组合）由递归重入
    // 入口守卫/各臂承载。
    if let zero_css_parser::ast::ContainerCondition::Named(seg_name, inner) = condition {
        return eval_container_cond_node(inner, &Some(seg_name.clone()), ctx);
    }
    {
        // css-contain-3 §container queries：`not (...)` 前缀否定——解包计数取反
        // 后按内层求值（style() 域 not 由 Style 变体自带 negated 承载，解析端
        // 不产出 Not(Style)；防御式 while 兼容多层 not 叠加）。
        let mut negated_outer = false;
        let mut condition = condition;
        while let zero_css_parser::ast::ContainerCondition::Not(inner) = condition {
            negated_outer = !negated_outer;
            condition = &**inner;
        }
        // k160（css-conditional-5 §container-queries）：general-enclosed 未知条件
        // ——规则合法保留、求值恒 false（`not unknown` 亦不匹配，negated_outer
        // 无视——与 style 域 unknown 同语义）。driving: at-container-parsing
        // unknown 组 16 键（asdf/color/foo(width)/size(width)/方向翻转链等）。
        if let zero_css_parser::ast::ContainerCondition::Unknown(_) = condition {
            return false;
        }
        // k160（css-contain-3）：name-only 恒真形（`@container name {}`）——
        // k160 修订：恒真有名字存在性前提——调用方 ctx 装配不按名门控（链上
        // 最近任意尺寸容器），段名未命中链上任何具名容器（style_named）＝无
        // 该名容器 → **unknown**（css-contain-3 §3.2：无匹配容器查询 unknown
        // ——`not unknown` 仍不匹配非取反 true，与 Unknown 臂同语义；
        // query-container-name `--baz` 未用名/query-container-name-dynamic
        // 移除名后 none match 两键根因：此前无条件 true）。名字命中＝恒真
        //（`not` 包裹取反）。
        if matches!(condition, zero_css_parser::ast::ContainerCondition::True) {
            let exists = rule_name
                .as_ref()
                .is_some_and(|n| ctx.style_named.iter().any(|(nm, _)| nm == n));
            if !exists {
                return false;
            }
            return !negated_outer;
        }
        // R4582（css-conditional-5 §container style queries）：style() 条件——廉价子
        // 切片仅支持非注册自定义属性的串等值。求值语义：
        //   - 具名查询（`@container --n style(...)`）：按名从近到远取链上第一个同名
        //     容器的 custom 快照；无名查询取链顶。无匹配容器 → unknown → 不应用
        //     （`not style(...)` 对 unknown 仍不应用——not unknown ≠ true，规范行为）。
        //   - 非自定义属性（注册属性）：计算值等值（css-color-4 色等值等）未支持 →
        //     unknown → false。
        //   - `style(--p)` 无值 = 属性非 guaranteed-invalid 即真；`style(--p: v)` =
        //     token 序列空白折叠串等值。
        if let zero_css_parser::ast::ContainerCondition::Style {
            property,
            value,
            negated,
        } = condition
        {
            let custom = if let Some(name) = rule_name {
                ctx.style_named
                    .iter()
                    .rev()
                    .find(|(n, _)| n == name)
                    .and_then(|(_, c)| c.clone())
            } else {
                ctx.nearest_custom.clone()
            };
            let Some(custom) = custom else { return false };
            if !property.starts_with("--") {
                return false;
            }
            // 属性缺席（guaranteed-invalid）→ style 条件 **false**（非 unknown）——
            // not 参与取反（driving: --foo 容器无 --bar 声明 → not style(--bar: baz)
            // = true → 染 pink）。unknown 仅限无匹配容器 / 注册属性未支持。
            let matched = custom.get(property.as_str()).is_some_and(|actual| match value {
                Some(expected) => collapse_whitespace(actual) == expected.as_str(),
                None => true,
            });
            return (matched != *negated) != negated_outer;
        }

        // k164（css-conditional-5 style range / css-values-4 §10.3 数学比较）：
        // Range 叶——操作数求值（字面量/--custom/var()/calc()/env()；k165：
        // attr() 走链顶元素属性快照通道）→ kind 可比性门 → 链形源序两两比较
        // AND。invalid = false（查询不应用，规范行为）；快照缺席同 Style 臂
        // false。求值设施在 [`style_range`]（本文件超限拆出）。
        if let zero_css_parser::ast::ContainerCondition::StyleRange {
            left,
            ops,
            rights,
            negated,
        } = condition
        {
            let custom = if let Some(name) = rule_name {
                ctx.style_named
                    .iter()
                    .rev()
                    .find(|(n, _)| n == name)
                    .and_then(|(_, c)| c.clone())
            } else {
                ctx.nearest_custom.clone()
            };
            let attrs = ctx.nearest_attrs.clone();
            let matched = style_range::eval_style_range_chain(left, ops, rights, custom.as_ref(), attrs.as_ref());
            return (matched != *negated) != negated_outer;
        }

        // k158（css-contain-3）：`and` 逻辑组合——两半递归 eval_one 布尔化
        // and；unknown 半按既有惯例 false 传播（1205 区同语义）；not 包裹形
        // 经 negated_outer 尾取反（`not (a and b)` ＝ 两半 and 后取反）。
        if let zero_css_parser::ast::ContainerCondition::And(l, r) = condition {
            let both = eval_container_cond_node(l, rule_name, ctx) && eval_container_cond_node(r, rule_name, ctx);
            return both != negated_outer;
        }

        // k160（css-contain-3）：`or` 逻辑组合——任一半真即真；unknown 半经
        // 入口污染守卫整体 false（见 cond_has_unknown）；not 包裹形经
        // negated_outer 尾取反。
        if let zero_css_parser::ast::ContainerCondition::Or(l, r) = condition {
            let any = eval_container_cond_node(l, rule_name, ctx) || eval_container_cond_node(r, rule_name, ctx);
            return any != negated_outer;
        }

        let size_cond = match condition {
            zero_css_parser::ast::ContainerCondition::Size(s)
            | zero_css_parser::ast::ContainerCondition::InlineSize(s) => s,
            zero_css_parser::ast::ContainerCondition::Style { .. } => unreachable!("已在上方处理"),
            zero_css_parser::ast::ContainerCondition::StyleRange { .. } => unreachable!("已在上方处理"),
            zero_css_parser::ast::ContainerCondition::Not(_) => unreachable!("已在上方解包"),
            zero_css_parser::ast::ContainerCondition::And(..) => unreachable!("已在上方处理"),
            zero_css_parser::ast::ContainerCondition::Or(..) => unreachable!("已在上方处理"),
            zero_css_parser::ast::ContainerCondition::Named(..) => unreachable!("已在上方处理"),
            zero_css_parser::ast::ContainerCondition::True => unreachable!("已在上方处理"),
            zero_css_parser::ast::ContainerCondition::Unknown(_) => unreachable!("已在上方处理"),
        };

        let feature = size_cond.feature.to_ascii_lowercase();

        // 范围语法：200px <= width <= 500px（k160：界值解析升级 cond_value_px
        // ——`calc(10px + 10em) < width < max(30px, 30em)` calc/max 界）
        if let (Some(min_str), Some(max_str)) = (&size_cond.range_min, &size_cond.range_max) {
            let (Some(min_px), Some(max_px)) = (cond_value_px(min_str, &feature), cond_value_px(max_str, &feature))
            else {
                return false;
            };
            let Some(actual) = get_axis_size(ctx, &feature) else {
                return false;
            };
            return (actual >= min_px && actual <= max_px) != negated_outer;
        }

        // 比较运算符语法 / 冒号语法共用主臂（evaluate_size_condition）
        evaluate_size_condition(size_cond, ctx, &feature) != negated_outer
    }
}

/// 评估单个尺寸条件（比较运算符与冒号语法；范围语法已由调用方处理）。
/// k160：boolean 形/`orientation`/`aspect-ratio` 族/`calc()` 等计算值臂。
fn evaluate_size_condition(
    size_cond: &zero_css_parser::ast::ContainerSizeCondition,
    ctx: &ContainerContext,
    feature: &str,
) -> bool {
    // boolean 特征形（css-conditional-5 size features：无值＝轴/比率 > 0 存在性
    // 查询；value 空串标记由解析端承载）。未知特征解析端已不落 boolean 形
    //（→ Unknown），此处防御式 false。k160。
    if size_cond.operator.is_none() && size_cond.value.is_empty() && size_cond.range_min.is_none() {
        let base = feature.trim_start_matches("min-").trim_start_matches("max-");
        return match base {
            "aspect-ratio" => container_aspect_ratio(ctx).is_some_and(|r| r > 0.0),
            // k160 修订：orientation boolean 形＝双轴齐即 true（方向恒可求值，
            // 无方向存在性概念；此前防御式 false 使 `not (orientation)` 在
            // size 容器误 true）
            "orientation" => ctx.container_width.is_some() && ctx.container_height.is_some(),
            // k160：轴特征经 get_axis_size（vertical 容器 inline/block 换轴）
            "width" | "height" | "inline-size" | "block-size" => get_axis_size(ctx, base).is_some_and(|v| v > 0.0),
            _ => false,
        };
    }

    let base = feature.trim_start_matches("min-").trim_start_matches("max-");

    // orientation 特征（css-contain-3/(css-mediaqueries)：portrait = h >= w；
    // landscape = w > h）。关键字值非长度——先于 length 解析臂。k160。
    if base == "orientation" {
        let Some(w) = ctx.container_width else {
            return false;
        };
        let Some(h) = ctx.container_height else {
            return false;
        };
        return match size_cond.value.to_ascii_lowercase().as_str() {
            "portrait" => h >= w,
            "landscape" => w > h,
            _ => false,
        };
    }

    // 比较运算符语法：width > 300px
    if let Some(ref op) = size_cond.operator {
        // k160：值解析升级 cond_value_px——`(width < calc(10px + 10em))`/
        // `(width < max(10px, 10em))` 计算值形（此前恒 None＝unknown）
        let cond_px = match cond_value_px(&size_cond.value, feature) {
            Some(v) => v,
            None => return false,
        };
        let actual = match get_axis_size(ctx, feature) {
            Some(v) => v,
            None => return false,
        };
        return match op.as_str() {
            ">" => actual > cond_px,
            ">=" => actual >= cond_px,
            "<" => actual < cond_px,
            "<=" => actual <= cond_px,
            // R4126：= 等式比较符（css-values-4 media 查询语法；driving:
            // multiple-conditions-001 `(width = 200px)`）。
            "=" => (actual - cond_px).abs() < f64::EPSILON,
            _ => false,
        };
    }

    // 冒号语法：min-width: 400px（k160：值解析升级 cond_value_px——`(width:
    // calc(10px))`/`(min-aspect-ratio: 1/2)` 计算值/比率形）
    let cond_px = match cond_value_px(&size_cond.value, feature) {
        Some(v) => v,
        None => return false,
    };

    // 根据特性名称评估条件（k160：尺寸轴统一经 get_axis_size——vertical 容器
    // inline/block 特征换轴；aspect-ratio 族物理轴独立臂，先于通用 min-/max-
    // 前缀臂匹配）
    let axis = get_axis_size(ctx, feature);
    let result = match feature {
        "aspect-ratio" => container_aspect_ratio(ctx).map(|r| (r - cond_px).abs() < f64::EPSILON),
        "min-aspect-ratio" => container_aspect_ratio(ctx).map(|r| r >= cond_px),
        "max-aspect-ratio" => container_aspect_ratio(ctx).map(|r| r <= cond_px),
        f if f.starts_with("min-") => axis.map(|v| v >= cond_px),
        f if f.starts_with("max-") => axis.map(|v| v <= cond_px),
        "width" | "height" | "inline-size" | "block-size" => axis.map(|v| (v - cond_px).abs() < f64::EPSILON),
        _ => None,
    };

    result.unwrap_or(false)
}

/// 评估 @supports 条件。
///
/// 对于属性值测试 `(property: value)`，检查解析器是否能识别该属性和值。
/// 对于 `selector()`，检查解析器是否能解析该选择器。
/// 对于逻辑组合，递归评估子条件。
pub fn evaluate_supports_condition(condition: &zero_css_parser::ast::SupportsCondition) -> bool {
    use zero_css_parser::ast::SupportsCondition;

    match condition {
        SupportsCondition::Property(property, value) => is_property_supported(property, value),
        // k311：decl 原文形求值——冒号切分 trim 后与 Property 同语义。
        SupportsCondition::RawProperty(raw) => match raw.split_once(':') {
            Some((p, v)) => is_property_supported(p.trim(), v.trim()),
            None => false,
        },
        SupportsCondition::Selector(selector_text) => {
            // selector() 参数是单个 complex selector（CSS Conditional §11）；顶层逗号
            // （多选择器列表）为语法非法 → 不支持（driving: at-supports-selector-004
            // `selector(div, div)` 须 false）。括号内的逗号（如 `:is(div, span)`）合法。
            if has_top_level_comma(selector_text) {
                return false;
            }
            // 尝试解析选择器，能解析即为支持
            let css = format!("{selector_text} {{ }}");
            let stylesheet = zero_css_parser::Parser::parse_stylesheet(&css);
            if let Some(zero_css_parser::ast::Rule::Style(style_rule)) = stylesheet.rules.first() {
                // 额外验证：检查解析结果没有因为容错解析产生无效结构
                is_valid_selector_parse(selector_text, &style_rule.selectors)
                    // selector() 语义 = UA 支持「选择器的全部组成」。容错解析器把任意
                    // `::name` 收为 Standard(String)，未知伪元素/伪类（::-webkit-unknown-pseudo
                    // 等）会被误判为支持（CSS Conditional §11：不识别即不支持）。
                    // driving: at-supports-selector-003（not selector(::-webkit-unknown-pseudo)
                    // 须为 true）。R5359：`:is()`/`:where()`/`:has()` 实参也是「组成」——
                    // 容错解析已把非法实参从 AST 丢弃，须文本级逐实参严格裁决。
                    && logical_combo_args_supported(selector_text)
                    && style_rule.selectors.iter().all(selector_features_supported)
            } else {
                false
            }
        }
        SupportsCondition::FontFormat(format) => font_format_supported(format),
        SupportsCondition::FontTech(tech) => font_tech_supported(tech),
        SupportsCondition::And(conditions) => conditions.iter().all(evaluate_supports_condition),
        SupportsCondition::Or(conditions) => conditions.iter().any(evaluate_supports_condition),
        SupportsCondition::Not(inner) => !evaluate_supports_condition(inner),
        // k167：at-rule() 特征求值（css-conditional-5 §supports-at-rule）——
        // at-rule 名为引擎已识别集合即真（is_known_at_rule 单源）。
        // https://drafts.csswg.org/css-conditional-5/#supports-at-rule
        SupportsCondition::AtRule(name) => zero_css_parser::supports_condition::is_known_at_rule(name),
        // general-enclosed（`(@page)` / `()` 等）恒求值为 false（CSS Conditional §7）。
        SupportsCondition::GeneralEnclosed(_) => false,
        // k310：函数形 general-enclosed（`func()` 等）同恒 false；括号层级
        // [`SupportsCondition::Parens`] 求值透传（与内层恒等）。
        SupportsCondition::GeneralFunction(_) => false,
        SupportsCondition::Parens(inner) => evaluate_supports_condition(inner),
    }
}

/// selector() 文本级实参裁决：`:is()`/`:where()`/`:has()` 的实参也是选择器的「组成」
/// ——css-conditional-4 要求 UA 支持**全部**组成；selectors-4 的 forgiving 解析只在
/// 样式匹配时忽略非法实参，supports 判定仍须报不支持（chromium 对
/// `selector(:is(:foo, .a))` 报 false；driving:
/// at-supports-selector-detecting-invalid-in-logical-combinations）。容错解析已把
/// 非法实参从 AST 丢弃（`:is(:foo, .a)` 只剩 `.a`），AST 递归不可见 → 文本级找出全部
/// 逻辑组合伪类实参、逐个逗号段严格重解析 + 递归下探嵌套（`:not()` 非法实参在解析层
/// 已整链拒绝，此裁决对其冗余无害）。
fn logical_combo_args_supported(selector_text: &str) -> bool {
    for arg in logical_combo_args(selector_text) {
        if !logical_combo_args_supported(&arg) {
            return false;
        }
        for seg in split_top_level_commas(&arg) {
            let css = format!("{seg} {{ }}");
            let parsed = matches!(
                zero_css_parser::Parser::parse_stylesheet(&css).rules.first(),
                Some(zero_css_parser::ast::Rule::Style(style_rule))
                    if !style_rule.selectors.is_empty()
            );
            if !parsed {
                return false;
            }
        }
    }
    true
}

/// 抽取 selector 文本中 `:is(`/`:where(`/`:has(`/`:not(` 的实参：伪名 ASCII 大小写
/// 不敏感；方括号与引号内容不参与识别（`[title=":is("]`）；实参按括号平衡整体截取，
/// 嵌套组合由调用方递归下探处理。
fn logical_combo_args(selector_text: &str) -> Vec<String> {
    const COMBOS: [&str; 4] = ["is", "where", "has", "not"];
    let chars: Vec<char> = selector_text.chars().collect();
    let mut args = Vec::new();
    let mut i = 0;
    let mut quote: Option<char> = None;
    let mut bracket = 0i32;
    while i < chars.len() {
        let ch = chars[i];
        if let Some(q) = quote {
            if ch == '\\' {
                i += 2;
                continue;
            }
            if ch == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            ':' if bracket == 0 => {
                let mut j = i + 1;
                while j < chars.len() && (chars[j].is_ascii_alphabetic() || chars[j] == '-') {
                    j += 1;
                }
                let name: String = chars[i + 1..j].iter().collect();
                if COMBOS.contains(&name.to_ascii_lowercase().as_str()) {
                    let mut k = j;
                    while k < chars.len() && chars[k].is_whitespace() {
                        k += 1;
                    }
                    if k < chars.len() && chars[k] == '(' {
                        if let Some(end) = balanced_paren_end(&chars, k) {
                            args.push(chars[k + 1..end].iter().collect());
                            i = end + 1;
                            continue;
                        }
                    }
                }
                i = j;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    args
}

/// 从开括号位置截取配对闭括号下标（引号内容跳过；未闭合 → None）。
fn balanced_paren_end(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 1i32;
    let mut quote: Option<char> = None;
    for (off, &c) in chars.iter().enumerate().skip(open + 1) {
        if let Some(q) = quote {
            if c == '\\' {
                continue;
            }
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(off);
                }
            }
            _ => {}
        }
    }
    None
}

/// 顶层逗号切分（括号/方括号深度与引号感知）——`a, :foo` → `["a", ":foo"]`。
fn split_top_level_commas(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut segs = Vec::new();
    let mut start = 0usize;
    let mut paren = 0i32;
    let mut bracket = 0i32;
    let mut quote: Option<char> = None;
    for (i, &c) in chars.iter().enumerate() {
        if let Some(q) = quote {
            if c == '\\' {
                continue;
            }
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' => paren += 1,
            ')' => paren -= 1,
            '[' => bracket += 1,
            ']' => bracket -= 1,
            ',' if paren == 0 && bracket == 0 => {
                segs.push(chars[start..i].iter().collect::<String>().trim().to_string());
                start = i + 1;
            }
            _ => {}
        }
    }
    let tail: String = chars[start..].iter().collect();
    segs.push(tail.trim().to_string());
    segs.into_iter().filter(|s| !s.is_empty()).collect()
}

/// selector() 接受的伪元素名单（Chrome 定向探针矩阵，2026-09-01；R5359 复探
/// 2026-10-31：`::picker(select)` 已转正——本地 chrome 探针页绿，R3879 时点的
/// 「默认关」记录过时）。
///
/// 语义是「UA 是否识别该伪元素」（CSS Conditional §11），非 ZW 是否消费——
/// chrome 对 `selector(::placeholder)` 报 true（探针绿）即使实现层不同。名单外
/// （`::-webkit-asdf` 假名、`::details-content-before` 等不存在名）→ false；裸
/// `::picker` 不经本名单（解析层即非法，js 判据 CSS-supports-selector-picker）；
/// driving: at-supports-selector-003/004 等。
const SUPPORTED_PSEUDO_ELEMENTS: &[&str] = &[
    // 标准 ::before/::after/排版/UI/高亮/草案
    "before",
    "after",
    "first-line",
    "first-letter",
    "selection",
    "placeholder",
    "marker",
    "backdrop",
    "cue",
    "file-selector-button",
    "details-content",
    "picker-icon",
    "search-text",
    "target-text",
    "highlight",
    "grammar-error",
    "spelling-error",
    "view-transition",
    "view-transition-group",
    "view-transition-image-pair",
    "view-transition-new",
    "view-transition-old",
    // ::-webkit-* chrome 仍识别的滚动条/表单部件族（css-parser 容许 `-` 前缀通过解析，
    // 支持性由本名单按 chrome 探针矩阵裁决）
    "-webkit-scrollbar",
    "-webkit-scrollbar-button",
    "-webkit-scrollbar-thumb",
    "-webkit-scrollbar-track",
    "-webkit-scrollbar-track-piece",
    "-webkit-scrollbar-corner",
    "-webkit-resizer",
    "-webkit-inner-spin-button",
    "-webkit-search-cancel-button",
    "-webkit-search-decoration",
    "-webkit-search-results-button",
    "-webkit-slider-thumb",
    "-webkit-slider-runnable-track",
    "-webkit-progress-bar",
];

/// selector() 接受的简单伪类名单（Chrome 150 接受面：标准 Selectors L1-L4 伪类全集，
/// 含 `:hover`/`:focus` 等动态态伪类——selector() 语义是「UA 识别」，chrome 均接受；
/// ZW matcher 静态匹配面见 `PseudoClassSelector::Simple` match 臂，两者是不同问题）。
const SUPPORTED_SIMPLE_PSEUDO_CLASSES: &[&str] = &[
    "active",
    "any-link",
    "autofill",
    "blank",
    "checked",
    "default",
    "defined",
    "disabled",
    "empty",
    "enabled",
    "filtered",
    "open",
    "closed",
    "first-child",
    "first-of-type",
    "focus",
    "focus-visible",
    "focus-within",
    "hover",
    "in-range",
    "indeterminate",
    "invalid",
    "link",
    "last-child",
    "last-of-type",
    "modal",
    "only-child",
    "only-of-type",
    "optional",
    "out-of-range",
    "placeholder-shown",
    "read-only",
    "read-write",
    "required",
    "root",
    "scope",
    "target",
    "valid",
    "visited",
];

/// `@supports font-format()` 接受的字体格式（CSS Fonts 4 §11.1 `<font-format>`；
/// parse 侧已归一小写）。chrome 150 全接受；`svg`（已废弃格式关键字）不作支持。
const SUPPORTED_FONT_FORMATS: &[&str] = &["opentype", "truetype", "woff", "woff2", "collection"];

/// `@supports font-tech()` 接受的字体技术（CSS Fonts 4 §11.2 `<font-tech>`；
/// parse 侧已归一小写，`color-COLRv0` → `color-colrv0`）。chrome 150 支持 COLRv0/v1、
/// OpenType features 等主流项；AAT/Graphite 为非 chrome 主线技术 → 不支持。
const SUPPORTED_FONT_TECHS: &[&str] = &[
    "features-opentype",
    "color-colrv0",
    "color-colrv1",
    "color-sbix",
    "color-cbdt",
    "color-svg",
    "variations",
    "palettes",
    "incremental",
    "font-metrics-offset",
];

/// font-format() 谓词求值（CSS Fonts 4 §11.1）。
fn font_format_supported(format: &str) -> bool {
    SUPPORTED_FONT_FORMATS.contains(&format)
}

/// font-tech() 谓词求值（CSS Fonts 4 §11.2）。
fn font_tech_supported(tech: &str) -> bool {
    SUPPORTED_FONT_TECHS.contains(&tech)
}

/// 顶层（括号外）逗号检测——selector() 参数为单个 complex selector，选择器列表非法。
fn has_top_level_comma(input: &str) -> bool {
    let mut depth = 0i32;
    for ch in input.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

/// 检查单个选择器的全部组成是否为 ZW 支持（selector() 求值用）。
///
/// CSS Conditional §11：selector() 仅当「UA 对该选择器的支持与对整个样式表相同」
/// 时为 true——容错解析成功的未知伪类/伪元素不构成支持。
fn selector_features_supported(selector: &zero_css_parser::ast::Selector) -> bool {
    use zero_css_parser::ast::{PseudoClassSelector, SubclassSelector};
    for (compound, _) in &selector.complex.parts {
        for sub in &compound.subclass_selectors {
            match sub {
                SubclassSelector::PseudoElement(zero_css_parser::ast::PseudoElementSelector::Standard(name)) => {
                    if !SUPPORTED_PSEUDO_ELEMENTS.contains(&name.as_str()) {
                        return false;
                    }
                }
                SubclassSelector::PseudoClass(PseudoClassSelector::Simple(name))
                    if !SUPPORTED_SIMPLE_PSEUDO_CLASSES.contains(&name.as_str()) =>
                {
                    return false;
                }
                // 功能性伪类（:not/:is/:where/:has/nth-*/lang/dir）与 id/class/attr
                // 均已实现；其内部嵌套选择器不再递归（@supports 语境下边缘情形
                // `:has(::-webkit-x)` 影响可忽略）。
                _ => {}
            }
        }
    }
    true
}

/// 验证解析后的选择器是否忠实于输入文本。
///
/// 容错解析器可能将无效选择器（如 `>>>invalid`）解析为合法选择器链，
/// 因为 `>` 被当作子组合器处理。此函数检测此类无效解析结果。
fn is_valid_selector_parse(input: &str, selectors: &[zero_css_parser::ast::Selector]) -> bool {
    if selectors.is_empty() {
        return false;
    }

    // 检查输入中是否存在连续的组合器序列（如 `>>>`、`> +`、`~ >` 等）
    // 连续组合器不是有效的 CSS 选择器语法
    let trimmed = input.trim();

    // 遍历输入中所有非括号内的字符，检查组合器合法性
    let mut depth = 0i32;
    let mut chars_iter = trimmed.chars().peekable();
    while let Some(ch) = chars_iter.next() {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth = depth.saturating_sub(1);
        } else if depth == 0 {
            // 检查连续的组合器：> + ~ 后面紧跟空白再跟另一个组合器
            if ch == '>' || ch == '+' || ch == '~' {
                // 跳过空白
                while chars_iter.peek().is_some_and(|c| *c == ' ' || *c == '\t') {
                    chars_iter.next();
                }
                // 如果紧接着又是一个组合器，这是无效的
                if chars_iter.peek().is_some_and(|c| *c == '>' || *c == '+' || *c == '~') {
                    return false;
                }
            }
        }
    }

    // 检查选择器是否以组合器开头（不允许，除了在 :has() 等上下文中）
    !(trimmed.starts_with('>') || trimmed.starts_with('+') || trimmed.starts_with('~'))
}

fn supports_rect_values(value: &str, is_valid: fn(&str) -> bool) -> bool {
    let mut count = 0;
    for part in value.split_whitespace() {
        count += 1;
        if count > 4 || !is_valid(part) {
            return false;
        }
    }
    count > 0
}

fn supports_axis_values(value: &str, is_valid: fn(&str) -> bool) -> bool {
    let mut count = 0;
    for part in value.split_whitespace() {
        count += 1;
        if count > 2 || !is_valid(part) {
            return false;
        }
    }
    count > 0
}

fn supports_length_or_math(value: &str) -> Option<zero_css_parser::values::LengthValue> {
    zero_css_parser::values::parse_length(value).or_else(|| {
        zero_css_parser::values::parse_math_function(value)
            .map(Box::new)
            .map(zero_css_parser::values::LengthValue::Calc)
    })
}

fn finite_length_percentage_number(value: &zero_css_parser::values::LengthValue) -> Option<f64> {
    match value {
        zero_css_parser::values::LengthValue::Px(v)
        | zero_css_parser::values::LengthValue::Em(v)
        | zero_css_parser::values::LengthValue::Ex(v)
        | zero_css_parser::values::LengthValue::Rex(v)
        | zero_css_parser::values::LengthValue::Cap(v)
        | zero_css_parser::values::LengthValue::Rcap(v)
        | zero_css_parser::values::LengthValue::Rem(v)
        | zero_css_parser::values::LengthValue::Vh(v)
        | zero_css_parser::values::LengthValue::Vw(v)
        | zero_css_parser::values::LengthValue::Vmin(v)
        | zero_css_parser::values::LengthValue::Vmax(v)
        | zero_css_parser::values::LengthValue::Ch(v)
        | zero_css_parser::values::LengthValue::Rch(v)
        | zero_css_parser::values::LengthValue::Ic(v)
        | zero_css_parser::values::LengthValue::Ric(v)
        | zero_css_parser::values::LengthValue::Percentage(v)
            if v.is_finite() =>
        {
            Some(*v)
        }
        _ => None,
    }
}

fn supports_sizing_value(value: &str) -> bool {
    let value = value.trim();
    if matches!(
        value.to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "fit-content(thin)" | "fit-content(medium)" | "fit-content(thick)"
    ) {
        return false;
    }
    match supports_length_or_math(value).as_ref() {
        Some(v) if finite_length_percentage_number(v).is_some_and(|n| n >= 0.0) => true,
        Some(zero_css_parser::values::LengthValue::FitContent(inner)) => supports_sizing_length_value(value, inner),
        Some(zero_css_parser::values::LengthValue::Auto)
        | Some(zero_css_parser::values::LengthValue::MinContent)
        | Some(zero_css_parser::values::LengthValue::MaxContent)
        | Some(zero_css_parser::values::LengthValue::Calc(_)) => true,
        _ => false,
    }
}

fn supports_max_sizing_value(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("none") || supports_sizing_value(value)
}

fn supports_sizing_length_value(raw: &str, value: &zero_css_parser::values::LengthValue) -> bool {
    if matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "fit-content(thin)" | "fit-content(medium)" | "fit-content(thick)"
    ) {
        return false;
    }
    match value {
        v if finite_length_percentage_number(v).is_some_and(|n| n >= 0.0) => true,
        zero_css_parser::values::LengthValue::FitContent(inner) => supports_sizing_length_value("", inner),
        zero_css_parser::values::LengthValue::Auto
        | zero_css_parser::values::LengthValue::MinContent
        | zero_css_parser::values::LengthValue::MaxContent
        | zero_css_parser::values::LengthValue::Calc(_) => true,
        _ => false,
    }
}

fn supports_margin_value(value: &str) -> bool {
    supports_length_or_math(value)
        .as_ref()
        .is_some_and(|v| crate::property::margin_length_is_valid(value, v))
}

fn supports_positioned_offset_value(value: &str) -> bool {
    supports_length_or_math(value)
        .as_ref()
        .is_some_and(|v| crate::property::positioned_offset_length_is_valid(value, v))
}

fn supports_padding_value(value: &str) -> bool {
    supports_length_or_math(value)
        .as_ref()
        .is_some_and(|v| crate::property::padding_length_is_valid(value, v))
}

fn supports_border_width_value(value: &str) -> bool {
    supports_length_or_math(value)
        .as_ref()
        .is_some_and(|v| crate::property::border_width_length_is_valid(value, v))
}

// https://drafts.csswg.org/css-align-3/#gap-shorthand
fn supports_gap_values(value: &str) -> bool {
    let Some(parts) = split_top_level_whitespace(value) else {
        return false;
    };
    !parts.is_empty() && parts.len() <= 2 && parts.iter().all(|part| supports_gap_value(part))
}

fn supports_gap_value(value: &str) -> bool {
    let value = value.trim();
    if value.eq_ignore_ascii_case("normal") {
        return true;
    }
    supports_padding_value(value)
}

fn supports_letter_spacing_value(value: &str) -> bool {
    let value = value.trim();
    if value.eq_ignore_ascii_case("normal") {
        return true;
    }
    supports_length_or_math(value)
        .as_ref()
        .is_some_and(|v| crate::property::apply::letter_spacing_length_is_valid(value, v))
}

fn supports_text_length_percentage_value(value: &str) -> bool {
    supports_length_or_math(value)
        .as_ref()
        .is_some_and(|v| crate::property::apply::text_indent_length_is_valid(value, v))
}

fn supports_word_spacing_value(value: &str) -> bool {
    let value = value.trim();
    if value.eq_ignore_ascii_case("normal") {
        return true;
    }
    supports_text_length_percentage_value(value)
}

fn split_top_level_whitespace(value: &str) -> Option<Vec<&str>> {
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

fn supports_outline_offset_value(value: &str) -> bool {
    let value = value.trim();
    if value.eq_ignore_ascii_case("inset") {
        return true;
    }
    if matches!(
        value.to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return false;
    }
    match supports_length_or_math(value).as_ref() {
        Some(v) if finite_length_percentage_number(v).is_some_and(|n| n.is_finite()) => {
            !matches!(v, zero_css_parser::values::LengthValue::Percentage(_))
        }
        Some(zero_css_parser::values::LengthValue::Calc(_)) => true,
        _ => false,
    }
}

fn supports_scroll_margin_value(value: &str) -> bool {
    let value = value.trim();
    if matches!(
        value.to_ascii_lowercase().as_str(),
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

fn supports_scroll_padding_value(value: &str) -> bool {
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

/// 检查 CSS 属性值对是否受支持。
///
/// 已知属性且值能被解析即为"支持"。
fn is_property_supported(property: &str, value: &str) -> bool {
    use zero_css_parser::values::*;

    let lower = property.to_ascii_lowercase();
    // R4042（css-conditional-3 §7 + css-variables-1 §2）：自定义属性（`--*`）——ZW 已支持
    // css-variables（R2386+ 全套 var() 机制），任意非空值均支持（at-supports-044 test1：
    // `(--foo: whatever)` 须 true；旧实现落 extended 表未命中 → false）。条件级
    // `!important` 按 css-conditional-3「important flag 忽略」剥除（at-supports-044
    // test2：`(--foo: whatever !important)` 亦 true——pixel 实证 ZW 剥除语义与 chromium 一致）。
    let (lower, trimmed) = {
        let lower_full = value.to_ascii_lowercase();
        if let Some(bang) = lower_full.rfind('!') {
            if lower_full[bang + 1..].trim_start() == "important" {
                let stripped = value[..bang].trim_end();
                (property.to_ascii_lowercase(), stripped.trim().to_string())
            } else {
                (lower, value.trim().to_string())
            }
        } else {
            (lower, value.trim().to_string())
        }
    };
    let trimmed = trimmed.as_str();
    // CSS 全局关键字（inherit/initial/unset/revert/revert-layer）对所有属性合法——任意属性
    // 都可取全局关键字值，故 `(padding: inherit)` 须判支持（不能因 padding 的长度解析器不
    // 识别 inherit 而判 false）。driving: WPT at-supports-012 `(padding:inherit)` in conjunction。
    let lower_val = trimmed.to_ascii_lowercase();
    if matches!(
        lower_val.as_str(),
        "inherit" | "initial" | "unset" | "revert" | "revert-layer"
    ) {
        return true;
    }
    if lower.starts_with("--") {
        return !trimmed.is_empty();
    }

    match lower.as_str() {
        // 布尔特性：有值即为支持
        "display" => parse_display(trimmed).is_some(),
        "position" => parse_position(trimmed).is_some(),
        "float" => parse_float(trimmed).is_some(),
        "clear" => parse_clear(trimmed).is_some(),
        // https://drafts.csswg.org/css-lists-3/#list-style-property
        "list-style" => crate::shorthand::list_style_shorthand_supported(trimmed),
        "list-style-type" => parse_list_style_type(trimmed).is_some(),
        "list-style-position" => parse_list_style_position(trimmed).is_some(),
        "list-style-image" => parse_list_style_image(trimmed).is_some(),
        "overflow" => supports::shorthand_supported(lower.as_str(), trimmed),
        "overflow-x" | "overflow-y" => parse_overflow(trimmed).is_some(),
        "visibility" => parse_visibility(trimmed).is_some(),
        "box-sizing" => parse_box_sizing(trimmed).is_some(),
        "flex-direction" => parse_flex_direction(trimmed).is_some(),
        "flex-wrap" => parse_flex_wrap(trimmed).is_some(),
        // k38414（css-flexbox-2 §6.1）：flex-line-count <integer [1,∞]>
        "flex-line-count" => zero_css_parser::values::parse_flex_line_count(trimmed).is_some(),
        // https://www.w3.org/TR/css-flexbox-1/#flex-grow-property
        "flex-grow" | "flex-shrink" => trimmed.parse::<f64>().is_ok_and(|v| v.is_finite() && v >= 0.0),
        "flex-basis" => crate::property::parse_flex_basis(trimmed).is_some(),
        "order" => trimmed.parse::<i32>().is_ok(),
        // css-math-3 §math-depth：`auto-add | add( <integer> ) | <integer>`（kc5r92
        // 刀； Supports 二参门从简三形，与 order 门同口径——顶层数学函数形由
        // apply 面求值，此处不代 style 求值）。
        // <https://drafts.csswg.org/css-math-3/#propdef-math-depth>
        "math-depth" => {
            trimmed.eq_ignore_ascii_case("auto-add")
                || trimmed
                    .strip_prefix("add(")
                    .and_then(|s| s.strip_suffix(')'))
                    .map(str::trim)
                    .is_some_and(|s| s.parse::<i64>().is_ok())
                || trimmed.parse::<i64>().is_ok()
        }
        // css-view-transitions-1 §view-transition-name-prop（kc5r93 刀）：
        // `none | <custom-ident>`（serialize 转义形同裸 ident 通道）＋ident()
        // 外壳文法（css-values-5 §ident——arbitrary substitution function
        // 解析时只验外壳，ident-arg 外形无效判留给 computed 期；computed-
        // testcommon `CSS.supports(property, specified)` 前置门依赖此处放行
        // `ident(5px)` 解析时形）。
        // <https://drafts.csswg.org/css-values-5/#ident>
        "view-transition-name" => {
            trimmed.eq_ignore_ascii_case("none")
                || crate::property::ident::is_custom_ident_token(trimmed)
                || crate::property::ident::is_serialized_ident_form(trimmed)
                || crate::property::ident::ident_call_outer_args(trimmed)
                    .is_some_and(crate::property::ident::ident_declaration_value_valid)
        }
        // css-fonts-4 §font-palette-prop（wptfyi-css kc5r94 刀）：normal/light/
        // dark/`--dashed-ident`/palette-mix( 外壳。random() 形由
        // is_property_supported 之上的 random 词面放行（extended 表默认判定
        // 前置——random-computed CSS.supports 前置门 :430/:431）。
        // <https://drafts.csswg.org/css-fonts-4/#font-palette-prop>
        "font-palette" => {
            let lower = trimmed.to_ascii_lowercase();
            lower == "normal"
                || lower == "light"
                || lower == "dark"
                || crate::property::ident::is_custom_ident_token(trimmed)
                || lower.starts_with("palette-mix(")
        }
        // css-scroll-animations-1 §animation-timeline（wptfyi-css kc5r95 刀）：
        // auto/none/`--dashed-ident`/scroll( 与 view( 外壳。random() 形由
        // is_property_supported 之上的 random 词面放行（random-computed
        // CSS.supports 前置门 :432/:478）。
        // <https://drafts.csswg.org/css-scroll-animations-1/#animation-timeline>
        "animation-timeline" => {
            let lower = trimmed.to_ascii_lowercase();
            lower == "auto"
                || lower == "none"
                || crate::property::ident::is_custom_ident_token(trimmed)
                || lower.starts_with("scroll(")
                || lower.starts_with("view(")
        }
        "justify-content" | "align-items" | "align-content" | "align-self" => {
            parse_alignment_for(property, trimmed).is_some()
        }
        // https://drafts.csswg.org/css-grid-2/#line-placement
        "grid-column-start" | "grid-column-end" | "grid-row-start" | "grid-row-end" => {
            crate::property::parse_grid_line(trimmed).is_some()
        }
        "grid-column" | "grid-row" => crate::property::parse_grid_line_shorthand(trimmed).is_some(),
        "grid-area" => crate::property::parse_grid_area_shorthand(trimmed).is_some(),
        // https://drafts.csswg.org/css-grid-2/#propdef-grid-auto-flow
        "grid-auto-flow" => crate::property::parse_grid_auto_flow(trimmed).is_some(),
        "font-family" => !crate::property::parse_font_family(trimmed).is_empty(),
        "font-weight" => parse_font_weight(trimmed).is_some(),
        "font-style" => parse_font_style(trimmed).is_some(),
        "font-size" => supports::font_size_supported(trimmed),
        "color"
        | "background-color"
        | "border-top-color"
        | "border-right-color"
        | "border-bottom-color"
        | "border-left-color" => parse_color(trimmed).is_some(),
        // https://www.w3.org/TR/css-conditional-3/#at-supports
        // A declaration condition is true only when the declaration would parse as supported for
        // that property, so shared length parsing must be narrowed by each property grammar here.
        "width" | "height" | "inline-size" | "block-size" | "min-width" | "min-height" | "min-inline-size"
        | "min-block-size" => supports_sizing_value(trimmed),
        "max-width" | "max-height" | "max-inline-size" | "max-block-size" => supports_max_sizing_value(trimmed),
        "margin" => supports_rect_values(trimmed, supports_margin_value),
        "margin-block" | "margin-inline" => supports_axis_values(trimmed, supports_margin_value),
        "margin-top"
        | "margin-right"
        | "margin-bottom"
        | "margin-left"
        | "margin-block-start"
        | "margin-block-end"
        | "margin-inline-start"
        | "margin-inline-end" => supports_margin_value(trimmed),
        "padding" => supports_rect_values(trimmed, supports_padding_value),
        "padding-block" | "padding-inline" => supports_axis_values(trimmed, supports_padding_value),
        "padding-top"
        | "padding-right"
        | "padding-bottom"
        | "padding-left"
        | "padding-block-start"
        | "padding-block-end"
        | "padding-inline-start"
        | "padding-inline-end" => supports_padding_value(trimmed),
        "gap" => supports_gap_values(trimmed),
        "row-gap" | "column-gap" => supports_gap_value(trimmed),
        "inset" => supports_rect_values(trimmed, supports_positioned_offset_value),
        "inset-block" | "inset-inline" => supports_axis_values(trimmed, supports_positioned_offset_value),
        "top" | "right" | "bottom" | "left" | "inset-block-start" | "inset-block-end" | "inset-inline-start"
        | "inset-inline-end" => supports_positioned_offset_value(trimmed),
        "border-width" => supports_rect_values(trimmed, supports_border_width_value),
        "border-style" | "border-color" => supports::shorthand_supported(lower.as_str(), trimmed),
        "border" | "border-top" | "border-right" | "border-bottom" | "border-left" => {
            supports::shorthand_supported(lower.as_str(), trimmed)
        }
        "border-inline-width" | "border-block-width" => supports_axis_values(trimmed, supports_border_width_value),
        "border-top-width"
        | "border-right-width"
        | "border-bottom-width"
        | "border-left-width"
        | "border-inline-start-width"
        | "border-inline-end-width"
        | "border-block-start-width"
        | "border-block-end-width" => supports_border_width_value(trimmed),
        "border-radius" => supports_rect_values(trimmed, supports_padding_value),
        "border-top-left-radius"
        | "border-top-right-radius"
        | "border-bottom-right-radius"
        | "border-bottom-left-radius" => supports_padding_value(trimmed),
        "transform" => parse_transform(trimmed).is_some(),
        // https://drafts.csswg.org/css-backgrounds-3/#the-background
        // `@supports` declaration conditions follow each property's parser; keep the shorthand
        // path aligned with expand_background so invalid URL payloads stay atomic rejections.
        "background" => crate::shorthand::background_shorthand_supported(trimmed),
        "background-image" => parse_background_image_layers(trimmed).is_some(),
        "background-repeat" => parse_background_repeat_list(trimmed).is_some(),
        "background-position" => parse_background_position_list(trimmed).is_some(),
        "background-size" => parse_background_size_list(trimmed).is_some(),
        // R4350：多图层逗号列表（与 repeat/position/size list 解析同型）。
        "background-attachment" => crate::shorthand::background::split_bg_layer_list(trimmed)
            .iter()
            .all(|p| parse_background_attachment(p).is_some()),
        // k38400：clip 长手写面同收 border-area/text 双关键字对（css-backgrounds-4；
        // 两序皆收——读回 canonical 序由简写展开面裁决，round-trip 通道判官）。
        "background-clip" => {
            parse_background_clip(trimmed).is_some()
                || matches!(
                    trimmed.split_whitespace().collect::<Vec<_>>().as_slice(),
                    ["border-area", "text"] | ["text", "border-area"]
                )
        }
        // R5267：关键字集合与 mix-blend-mode 相同，复用其解析（css-compositing-1）。
        "background-blend-mode" => parse_mix_blend_mode(trimmed).is_some(),
        "background-origin" => parse_background_origin(trimmed).is_some(),
        "scroll-snap-type" => parse_scroll_snap_type(trimmed).is_some(),
        "scroll-snap-align" => parse_scroll_snap_align(trimmed).is_some(),
        "scroll-snap-stop" => parse_scroll_snap_stop(trimmed).is_some(),
        // https://drafts.csswg.org/css-scroll-snap-1/#margin-longhands-physical
        "scroll-margin" => supports_rect_values(trimmed, supports_scroll_margin_value),
        "scroll-margin-top" | "scroll-margin-right" | "scroll-margin-bottom" | "scroll-margin-left" => {
            supports_scroll_margin_value(trimmed)
        }
        // https://drafts.csswg.org/css-scroll-snap-1/#padding-longhands-physical
        "scroll-padding" => supports_rect_values(trimmed, supports_scroll_padding_value),
        "scroll-padding-top" | "scroll-padding-right" | "scroll-padding-bottom" | "scroll-padding-left" => {
            supports_scroll_padding_value(trimmed)
        }
        "container-type" => parse_container_type(trimmed).is_some(),
        "container-name" => crate::property::parse_container_name(trimmed).is_some(),
        // https://drafts.csswg.org/css-content-3/#content-property
        // Keep generated content support checks aligned with the direct declaration parsers.
        // sibling 哨兵 (1,1)：支持性判定与兄弟序无关（CSS Values 5 §tree-counting）。
        // counter-increment 走文法门（`reversed(` 形仅 counter-reset 文法合法
        // ——css-lists-3；with_sibling 变体供 reset 臂含 reversed 解析）。
        "counter-reset" => zero_css_parser::values::parse_counter_list_with_sibling(trimmed, Some((1, 1))).is_some(),
        "counter-increment" => zero_css_parser::values::parse_counter_list_grammar(trimmed).is_some(),
        "counter-set" => parse_counter_set(trimmed).is_some(),
        "content" => parse_content(trimmed).is_some(),
        "quotes" => parse_quotes(trimmed).is_some(),
        // 字体属性：auto/normal/none 为合法值
        "font-kerning" => {
            let v = trimmed.to_ascii_lowercase();
            v == "auto" || v == "normal" || v == "none"
        }
        "font-optical-sizing" => {
            let v = trimmed.to_ascii_lowercase();
            v == "auto" || v == "none"
        }
        "font-size-adjust" => crate::property::parse_font_size_adjust(trimmed).is_some(),
        "font-feature-settings" => parse_font_feature_settings(trimmed).is_some(),
        "font-variation-settings" => parse_font_variation_settings(trimmed).is_some(),
        "font-variant-ligatures" => parse_font_variant_ligatures(trimmed).is_some(),
        "font-variant-numeric" => parse_font_variant_numeric(trimmed).is_some(),
        "font-variant-caps" => parse_font_variant_caps(trimmed).is_some(),
        "font-variant-east-asian" => parse_font_variant_east_asian(trimmed).is_some(),
        "font-variant-position" => parse_font_variant_position(trimmed).is_some(),
        "font-variant" => crate::shorthand::font_variant_shorthand_supported(trimmed),
        "font-variant-alternates" => parse_font_variant_alternates(trimmed).is_some(),
        "font-stretch" | "font-width" => parse_font_stretch(trimmed).is_some(),
        // https://drafts.csswg.org/css-fonts-4/#font-synthesis
        "font-synthesis" => parse_font_synthesis(trimmed).is_some(),
        "font-synthesis-weight" | "font-synthesis-style" | "font-synthesis-small-caps" | "font-synthesis-position" => {
            let v = trimmed.to_ascii_lowercase();
            v == "auto" || v == "none"
        }
        // https://www.w3.org/TR/css-conditional-3/#at-supports
        // Reuse the direct apply parsers for table, UI, writing-mode and text alignment values.
        "text-align" => crate::property::parse_text_align(trimmed).is_some(),
        "text-align-last" => parse_text_align_last(trimmed).is_some(),
        "text-group-align" => zero_css_parser::values::parse_text_group_align(trimmed).is_some(),
        // 刀 k38365：white-space 组件文法支持面（css-text-4 §white-space-property
        // ——简写全形+三长手，与写面 validate/apply 臂同一解析单点；legacy
        // 单关键字形 parse_white_space_shorthand legacy 臂恒等覆盖）。
        // https://drafts.csswg.org/css-text-4/#propdef-white-space
        "white-space" => crate::property::parse_white_space_shorthand(trimmed).is_some(),
        "white-space-collapse" => crate::property::parse_white_space_collapse(trimmed).is_some(),
        "text-wrap-mode" => crate::property::parse_text_wrap_mode(trimmed).is_some(),
        "white-space-trim" => crate::property::parse_white_space_trim(trimmed).is_some(),
        "vertical-align" => parse_vertical_align(trimmed).is_some(),
        "table-layout" => parse_table_layout(trimmed).is_some(),
        "caption-side" => parse_caption_side(trimmed).is_some(),
        "border-collapse" => parse_border_collapse(trimmed).is_some(),
        "empty-cells" => parse_empty_cells(trimmed).is_some(),
        "border-spacing" => parse_border_spacing(trimmed).is_some(),
        "resize" => parse_resize(trimmed).is_some(),
        "direction" => parse_direction(trimmed).is_some(),
        "unicode-bidi" => parse_unicode_bidi(trimmed).is_some(),
        // https://www.w3.org/TR/css-conditional-3/#at-supports
        // Keep CSS UI and text decoration support checks aligned with the direct declaration parsers.
        "outline-width" => supports_border_width_value(trimmed),
        "outline-style" => crate::property::parse_outline_style(trimmed).is_some(),
        "outline-color" => parse_color(trimmed).is_some(),
        "outline-offset" => supports_outline_offset_value(trimmed),
        "content-visibility" => parse_content_visibility(trimmed).is_some(),
        "opacity" => trimmed.eq_ignore_ascii_case("auto") || parse_opacity(trimmed).is_some(),
        "cursor" => parse_cursor(trimmed).is_some(),
        "text-decoration" => crate::property::parse_text_decoration(trimmed).is_some(),
        "text-decoration-line" => crate::property::parse_text_decoration_line(trimmed).is_some(),
        "text-decoration-color" => parse_color(trimmed).is_some(),
        "text-decoration-style" => parse_text_decoration_style(trimmed).is_some(),
        "text-emphasis-style" => parse_text_emphasis_style(trimmed).is_some(),
        "text-emphasis-position" => parse_text_emphasis_position(trimmed).is_some(),
        "text-emphasis-color" => parse_color(trimmed).is_some(),
        "text-transform" => crate::property::parse_text_transform(trimmed).is_some(),
        "word-break" => crate::property::parse_word_break(trimmed).is_some(),
        "text-autospace" => crate::property::parse_text_autospace(trimmed).is_some(),
        "text-autospace-size" => crate::property::parse_text_autospace_size(trimmed).is_some(),
        // k38370：text-spacing 族 supports 门（css-text-4 §9.3/§9.4——computed
        // 页 CSS.supports 前置断言开闸）。
        "text-spacing" => crate::property::parse_text_spacing(trimmed).is_some(),
        "text-spacing-trim" => crate::property::parse_text_spacing_trim(trimmed).is_some(),
        // 刀 k38373：D2 三新属性 supports 门（computed 页 CSS.supports 前置
        // 断言开闸——与声明 parse 同源文法）。
        "wrap-inside" => crate::property::parse_wrap_inside(trimmed).is_some(),
        "hanging-punctuation" => crate::property::parse_hanging_punctuation(trimmed).is_some(),
        "text-fit" => crate::property::parse_text_fit(trimmed).is_some(),
        "line-break" => crate::property::parse_line_break(trimmed).is_some(),
        "writing-mode" => crate::property::parse_writing_mode(trimmed).is_some(),
        "text-overflow" => crate::property::parse_text_overflow(trimmed).is_some(),
        // https://drafts.csswg.org/css-conditional-3/#at-supports
        // CSS Text/Text Decoration declarations must parse using their property grammar, not the
        // narrower generic supports allow-list above.
        "line-height" => crate::property::parse_line_height(trimmed).is_some(),
        "letter-spacing" => supports_letter_spacing_value(trimmed),
        "word-spacing" => supports_word_spacing_value(trimmed),
        "text-indent" => supports_text_length_percentage_value(trimmed),
        "text-decoration-thickness" => parse_text_decoration_thickness(trimmed).is_some(),
        "text-decoration-inset" => parse_text_decoration_inset(trimmed).is_some(),
        "text-underline-offset" => parse_text_underline_offset(trimmed).is_some(),
        // font 简写：复用 expand_font 严格校验（须含 font-size + font-family 或系统字体关键字）。
        // driving: WPT css-supports-024 `(font: 16px serif)`。
        "font" => crate::shorthand::font_shorthand_supported(trimmed),
        // 刀 k38351（wptfyi-css，2026-12-20）：keyword_extras 文法表族 supports
        // 门——css-wide 关键字上方通用臂已放行，此处表查询裁决（apply 求值臂
        // /validate 写面臂同源 single-source [`crate::property::keyword_extras`]）。
        _ if crate::property::keyword_extras::is_keyword_extra(lower.as_str()) => {
            crate::property::keyword_extras::parse_keyword_extra(lower.as_str(), trimmed).is_some()
        }
        // 未知属性：默认不支持（安全保守策略）
        _ => supports::extended_visual_or_layout_property_supported(lower.as_str(), trimmed).unwrap_or(false),
    }
}

/// 从样式表中收集匹配指定元素的声明。
///
/// 遍历样式表中所有规则，检查每个选择器是否匹配元素，
/// 返回所有匹配的声明及其特异性。
///
/// 不评估媒体查询条件——使用 [`collect_matching_declarations_with_media`] 替代。
pub fn collect_matching_declarations(
    doc: &Document,
    element: NodeId,
    stylesheets: &[zero_css_parser::Stylesheet],
) -> Vec<MatchingDecl> {
    let index = build_stylesheet_index(stylesheets);
    collect_matching_declarations_with_media(doc, element, stylesheets, &index, None, None)
}

/// 从样式表中收集匹配指定元素的声明（带媒体查询评估）。
///
/// 遍历样式表中所有规则，检查每个选择器是否匹配元素，
/// 并在遇到 `@media` 规则时根据媒体上下文决定是否进入。
///
/// `@layer` 规则会为内部声明分配级联层索引。
///
/// 与伪元素变体 [`collect_pseudo_declarations_with_media`] 相对：本函数只收
/// 集无伪元素尾选择器的规则。特异性、源码顺序与层序语义同 [`collect_from_rules`]。
pub fn collect_matching_declarations_with_media(
    doc: &Document,
    element: NodeId,
    stylesheets: &[zero_css_parser::Stylesheet],
    index: &StylesheetIndex,
    media_ctx: Option<&zero_css_parser::media_query::MediaContext>,
    container_ctx: Option<&ContainerContext>,
) -> Vec<MatchingDecl> {
    let mut results = Vec::new();
    let mut layer_counter: usize = 0;
    // R4246：层名 → 层索引注册表（首次出现序，跨样式表共享）
    let mut layer_map: std::collections::HashMap<String, usize> = std::collections::HashMap::new();

    for (si, stylesheet) in stylesheets.iter().enumerate() {
        collect_from_rules(
            doc,
            element,
            &stylesheet.rules,
            Some(&index.sheets[si]),
            &mut results,
            media_ctx,
            container_ctx,
            None,
            &mut layer_counter,
            &mut layer_map,
            None,
        );
    }

    results
}

thread_local! {
    static PSEUDO_GATE_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct PseudoGateOnlyGuard(bool);

impl PseudoGateOnlyGuard {
    fn enter() -> Self {
        let prev = PSEUDO_GATE_ONLY.with(|c| c.replace(true));
        Self(prev)
    }
}

impl Drop for PseudoGateOnlyGuard {
    fn drop(&mut self) {
        PSEUDO_GATE_ONLY.with(|c| c.set(self.0));
    }
}

/// 当前规则表/嵌套块是否对该元素存在 gate 伪元素匹配（媒体条件保守不评估，
/// 命中交完整收集器裁定）。
fn gate_pseudo_candidate_present(
    rules: &[zero_css_parser::ast::Rule],
    idx: &RuleListIndex,
    doc: &Document,
    element: NodeId,
    key: &str,
    pseudo_name: &str,
) -> bool {
    if let Some(bucket) = idx.pseudo_gate_by_tail.get(key) {
        for (ri, si) in element_candidates(bucket, doc, element) {
            if let Some(zero_css_parser::ast::Rule::Style(style_rule)) = rules.get(ri)
                && let Some(selector) = style_rule.selectors.get(si)
                && matches_selector_for_pseudo(doc, element, selector, pseudo_name)
            {
                return true;
            }
        }
    }
    idx.nested.iter().any(|(ri, block)| {
        nested_block_inner_rules(&rules[*ri]).is_some_and(|inner_rules| {
            gate_pseudo_candidate_present(inner_rules, &block.index, doc, element, key, pseudo_name)
        })
    })
}

/// 只收集含伪元素存储门属性的规则声明——用于 attach_pseudo_elements 早筛；
/// 语义等价于全量收集后再 `pseudo_decls_affect_gate`，但零点规则候选大幅减少。
#[allow(clippy::too_many_arguments)]
pub fn collect_pseudo_gate_declarations_with_media(
    doc: &Document,
    element: NodeId,
    stylesheets: &[zero_css_parser::Stylesheet],
    index: &StylesheetIndex,
    media_ctx: Option<&zero_css_parser::media_query::MediaContext>,
    container_ctx: Option<&ContainerContext>,
    pseudo_name: &str,
) -> Vec<MatchingDecl> {
    let key = match pseudo_name.split_once('(') {
        Some((base, _)) => base,
        None => pseudo_name,
    };
    if !index.sheets.iter().zip(stylesheets).any(|(sheet, stylesheet)| {
        gate_pseudo_candidate_present(&stylesheet.rules, sheet, doc, element, key, pseudo_name)
    }) {
        return Vec::new();
    }
    let _guard = PseudoGateOnlyGuard::enter();
    collect_pseudo_declarations_with_media(doc, element, stylesheets, index, media_ctx, container_ctx, pseudo_name)
}

/// 从样式表中收集匹配元素指定伪元素（`::before`/`::after`）的声明。
///
/// 与 [`collect_matching_declarations_with_media`] 相同，但只收集选择器尾部
/// 伪元素等于 `pseudo_name` 的规则，且元素需匹配「去除尾部伪元素后的选择器主体」。
/// 特异性使用原选择器（含伪元素贡献）。用于伪元素级联（生成 `content` 文本等）。
pub fn collect_pseudo_declarations_with_media(
    doc: &Document,
    element: NodeId,
    stylesheets: &[zero_css_parser::Stylesheet],
    index: &StylesheetIndex,
    media_ctx: Option<&zero_css_parser::media_query::MediaContext>,
    container_ctx: Option<&ContainerContext>,
    pseudo_name: &str,
) -> Vec<MatchingDecl> {
    let mut results = Vec::new();
    let mut layer_counter: usize = 0;
    // R4246：层名 → 层索引注册表（首次出现序，跨样式表共享）
    let mut layer_map: std::collections::HashMap<String, usize> = std::collections::HashMap::new();

    for (si, stylesheet) in stylesheets.iter().enumerate() {
        collect_from_rules(
            doc,
            element,
            &stylesheet.rules,
            Some(&index.sheets[si]),
            &mut results,
            media_ctx,
            container_ctx,
            None,
            &mut layer_counter,
            &mut layer_map,
            Some(pseudo_name),
        );
    }

    results
}

/// 45 号 shadow-dom-rendering M1：`:host` / `:host(...)` / `:host-context(...)`
/// 宿主段声明收集（CSS Scoping §3/§4，https://drafts.csswg.org/css-scoping/#host-selector）。
///
/// shadow 树样式表中的 `:host` 族规则作用于宿主元素；作用域正确性由调用方保证——
/// 只传宿主自身 shadow root 的 sheets（文档表规则不得经此通道）。
///
/// 与常规收集（[`collect_matching_declarations_with_media`]）分道的理由：常规路径对
/// `:host` 族恒不匹配（见 [`matches_pseudo_class`]），宿主段声明由本收集器单独产出，
/// 以独立 tree-context 级联段参与排序（外树 author normal 声明胜 shadow 宿主段、
/// important 反转——[`crate::cascade::CascadeOrder`] tree_context 轴）。走查为直接
/// 规则遍历（无桶索引）：宿主元素每代至多数个、shadow sheets 低频小表，非热路径；
/// 层索引独立计数（tree-context 排序先于层序，跨树层比较由 tree-context 消解，
/// 段内自洽即可）。
pub fn collect_host_declarations_with_media(
    doc: &Document,
    host: NodeId,
    stylesheets: &[zero_css_parser::Stylesheet],
    media_ctx: Option<&zero_css_parser::media_query::MediaContext>,
    pseudo_name: Option<&str>,
) -> Vec<MatchingDecl> {
    let mut results = Vec::new();
    let mut layer_counter: usize = 0;
    let mut layer_map: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for stylesheet in stylesheets {
        collect_host_from_rules(
            doc,
            host,
            &stylesheet.rules,
            &mut results,
            media_ctx,
            None,
            &mut layer_counter,
            &mut layer_map,
            pseudo_name,
        );
    }
    results
}

/// [`collect_host_declarations_with_media`] 的规则走查（@media/@layer 递归语义同
/// [`collect_from_rules`]；`@supports` 现场求值；其余 at-rule 整体忽略——CSS 未知
/// at-rule body 不参与级联）。`pseudo_name` 为 `Some` 时只收集尾部伪元素等于该名
/// 的规则（`:host::before` 等宿主段伪元素，45 号 M2 扩面）。
#[allow(clippy::too_many_arguments)]
fn collect_host_from_rules(
    doc: &Document,
    host: NodeId,
    rules: &[zero_css_parser::ast::Rule],
    results: &mut Vec<MatchingDecl>,
    media_ctx: Option<&zero_css_parser::media_query::MediaContext>,
    current_layer: Option<usize>,
    layer_counter: &mut usize,
    layer_map: &mut std::collections::HashMap<String, usize>,
    pseudo_name: Option<&str>,
) {
    for rule in rules {
        match rule {
            zero_css_parser::ast::Rule::Style(style_rule) => {
                // 同规则多选择器只收集一次（collect_from_rules 的 last_matched_rule 语义）。
                let mut collected = false;
                for selector in &style_rule.selectors {
                    if !collected
                        && let Some(stripped) = selector_tail_for_pseudo(selector, pseudo_name)
                        && matches_host_target(doc, host, &stripped)
                    {
                        push_style_rule_decls(style_rule, selector, results, current_layer);
                        collected = true;
                    }
                }
            }
            zero_css_parser::ast::Rule::At(at_rule) => {
                if let zero_css_parser::ast::AtRuleBody::Block(inner_rules) = &at_rule.body
                    && at_rule.name.eq_ignore_ascii_case("media")
                {
                    let hit = media_ctx.is_some_and(|ctx| {
                        zero_css_parser::media_query::parse_media_query(&at_rule.prelude)
                            .unwrap_or_default()
                            .iter()
                            .any(|q| zero_css_parser::media_query::evaluate_media_query(q, ctx))
                    });
                    if hit {
                        collect_host_from_rules(
                            doc,
                            host,
                            inner_rules,
                            results,
                            media_ctx,
                            current_layer,
                            layer_counter,
                            layer_map,
                            pseudo_name,
                        );
                    }
                }
            }
            zero_css_parser::ast::Rule::Layer(layer_rule) => {
                // R4246：层名首次出现序注册；空语句只注册不递归（collect_from_rules 同语义）。
                if layer_rule.rules.is_empty() {
                    if layer_rule.name.is_empty() {
                        *layer_counter += 1;
                    } else {
                        for name in layer_rule.name.split(',') {
                            let name = name.trim();
                            if !name.is_empty() {
                                register_layer_name(layer_map, layer_counter, name);
                            }
                        }
                    }
                } else {
                    let layer_idx = if layer_rule.name.is_empty() {
                        let idx = *layer_counter;
                        *layer_counter += 1;
                        idx
                    } else {
                        register_layer_name(layer_map, layer_counter, layer_rule.name.trim())
                    };
                    collect_host_from_rules(
                        doc,
                        host,
                        &layer_rule.rules,
                        results,
                        media_ctx,
                        Some(layer_idx),
                        layer_counter,
                        layer_map,
                        pseudo_name,
                    );
                }
            }
            zero_css_parser::ast::Rule::Supports(supports_rule)
                if evaluate_supports_condition(&supports_rule.condition) =>
            {
                collect_host_from_rules(
                    doc,
                    host,
                    &supports_rule.rules,
                    results,
                    media_ctx,
                    current_layer,
                    layer_counter,
                    layer_map,
                    pseudo_name,
                );
            }
            _ => {
                // @keyframes/@import 等不参与匹配。
            }
        }
    }
}

/// k133（CSS Shadow §5.4，https://drafts.csswg.org/css-shadow-1/#part）：
/// `::part(<ident-list>)` 段声明收集。两个级联源共用本通道（作用域正确性由调用方
/// 保证）：①part 元素所属 shadow 树的 sheets——树内规则（裸 `::part(x)` /
/// `:host::part(x)` 形）；②文档表 sheets——判据主力形（`my-element::part(x)` /
/// `#c-e::part(x)::before` / 裸 `::part(x)`，css-shadow-1 §5.2 首例即文档表）。
/// `host`＝part 元素所属 ShadowRoot 的宿主（§5.4 originating element：复合段剥臂
/// 后对 host 求值，见 [`part_selector_matches`]）。`bare_form_matches`＝裸形
/// `::part(x)`（pre-Part 零前缀）是否可命中——仅文档表通道 `true`（§5.4 originating
/// element 为隐式全体现，host 均在文档树内）；shadow 树通道恒 `false`（§5.4「only
/// matches anything when the originating element is a shadow host」：树内裸形
/// originating element 是 part 元素自身、非 host，不命中——host-stylesheet 判据页
/// 形；树内命中走 `:host::part(x)`/宿主复合形）。
/// `pseudo_name` 为 `Some` 时只收集 `::part(...)::<name>` 缀后伪元素规则（缀后文法面
/// k132 已由 css-parser 白名单对齐 dom/query.rs 缀后表；`selector_tail_for_pseudo`
/// 尾剥对齐）。FIXME(k134+)：part 段 custom property 声明暂缓收集——
/// function-shadow-container 判据页形（`::part(t){--actual:--b()}`）依赖
/// @container unknown 语义（css-conditional-5 §5「no eligible query container →
/// unknown」）与 guaranteed-invalid 求值全链，恢复收集前先补该域。
#[allow(clippy::too_many_arguments)]
pub fn collect_part_declarations_with_media(
    doc: &Document,
    element: NodeId,
    host: Option<NodeId>,
    stylesheets: &[zero_css_parser::Stylesheet],
    media_ctx: Option<&zero_css_parser::media_query::MediaContext>,
    pseudo_name: Option<&str>,
    bare_form_matches: bool,
) -> Vec<MatchingDecl> {
    let mut results = Vec::new();
    let mut layer_counter: usize = 0;
    let mut layer_map: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for stylesheet in stylesheets {
        collect_part_from_rules(
            doc,
            element,
            host,
            &stylesheet.rules,
            &mut results,
            media_ctx,
            None,
            &mut layer_counter,
            &mut layer_map,
            pseudo_name,
            bare_form_matches,
        );
    }
    results.retain(|(prop, ..)| !prop.starts_with("--"));
    results
}

/// k133（CSS Shadow §5.4，https://drafts.csswg.org/css-shadow-1/#part）：`::part`
/// 选择器匹配判据——last 化合物中 Part 臂名单与元素 `part` 属性**全部命中**
///（§5.4 multiple idents = part element map 逐名交集）；pre-Part 前缀链剥臂后对
/// originating element（shadow host）常规求值（§5.4「only matches anything when the
/// originating element is a shadow host」——`my-element::part(x)`/`:host::part(x)`
/// 形）；裸 `::part(x)` 无前缀按 `bare_form_matches` 判（文档表通道 true、shadow
/// 树通道 false——树内裸形 originating element 非 host 不命中）；Part 臂之后同化
/// 合物缀后伪类（`::part(x):checked`，grouping-with-checked 判据页形）对 part 元素
/// 常规求值。尾部伪元素（`::part(x)::before`）已由 [`selector_tail_for_pseudo`]
/// 对齐剥除。剥臂模式同 [`matches_host_target`]（`:host` 族臂在 host 求值语境由
/// [`matches_compound_flat`] 分派）。
fn part_selector_matches(
    doc: &Document,
    element: NodeId,
    host: Option<NodeId>,
    selector: &Selector,
    bare_form_matches: bool,
) -> bool {
    use zero_css_parser::ast::PseudoElementSelector;
    let Some(last) = selector.complex.parts.last() else {
        return false;
    };
    let Some(idx) = last
        .0
        .subclass_selectors
        .iter()
        .position(|sub| matches!(sub, SubclassSelector::PseudoElement(PseudoElementSelector::Part { .. })))
    else {
        return false;
    };
    let SubclassSelector::PseudoElement(PseudoElementSelector::Part { names }) = &last.0.subclass_selectors[idx] else {
        unreachable!("position 判定已保证 Part 臂");
    };
    // part 名全中：§5.4 交集语义——元素 part 属性 token 对名单逐名命中。
    let name_matched = doc.get_attribute_str(element, "part").is_some_and(|v| {
        names
            .iter()
            .all(|n| v.split_ascii_whitespace().any(|t| t.eq_ignore_ascii_case(n)))
    });
    if !name_matched {
        return false;
    }
    // pre-Part 前缀链：剥 last 化合物 Part 臂及其后子类（缀后伪类不进 host 链）。
    let mut host_selector = selector.clone();
    let mut has_prefix = {
        let (compound, _) = host_selector.complex.parts.last_mut().expect("last 已判非空");
        compound.subclass_selectors.truncate(idx);
        compound.type_selector.is_some() || !compound.subclass_selectors.is_empty()
    };
    if !has_prefix && host_selector.complex.parts.len() > 1 {
        // 前缀链末化合物剥空（`:host::part(x)` 形）——弹掉悬空化合物，前缀全在
        // 前序化合物（`:host`/`:host(.tweak)` 对 host 求值）。
        host_selector.complex.parts.pop();
        has_prefix = true;
    }
    if !has_prefix && !bare_form_matches {
        // 裸形 `::part(x)`：originating element 是 part 元素自身（非 shadow host），
        // §5.4 不命中——仅文档表通道放行（host 全体在文档树内，host-stylesheet
        // 判据页形＝shadow 树通道拒判）。
        return false;
    }
    if has_prefix {
        let Some(host) = host else {
            return false;
        };
        // host 链含 `:host` 族 → 宿主段谓词（剥臂对 host 常规求值＋Host 参数按
        // host 正常上下文判定——常规 matches_pseudo_class 对 Host/HostContext
        // 恒 false，45 号 M1 宿主段同款分派）；纯常规链 → 常规匹配。
        let has_host_pseudo = host_selector.complex.parts.last().is_some_and(|(c, _)| {
            c.subclass_selectors.iter().any(|sub| {
                matches!(
                    sub,
                    SubclassSelector::PseudoClass(PseudoClassSelector::Host(_))
                        | SubclassSelector::PseudoClass(PseudoClassSelector::HostContext(_))
                )
            })
        });
        let hit = if has_host_pseudo {
            matches_host_target(doc, host, &host_selector)
        } else {
            matches_selector(doc, host, &host_selector)
        };
        if !hit {
            return false;
        }
    }
    // 缀后伪类对 part 元素常规求值（Part 臂之后子类）。
    last.0.subclass_selectors[idx + 1..]
        .iter()
        .all(|sub| matches_subclass(doc, element, sub))
}

/// [`collect_part_declarations_with_media`] 的规则走查（@media/@layer/@supports 递归
/// 语义同 [`collect_host_from_rules`]；匹配判据＝`selector_tail_for_pseudo` 尾对齐＋
/// [`part_selector_matches`] 拆解匹配）。
#[allow(clippy::too_many_arguments)]
fn collect_part_from_rules(
    doc: &Document,
    element: NodeId,
    host: Option<NodeId>,
    rules: &[zero_css_parser::ast::Rule],
    results: &mut Vec<MatchingDecl>,
    media_ctx: Option<&zero_css_parser::media_query::MediaContext>,
    current_layer: Option<usize>,
    layer_counter: &mut usize,
    layer_map: &mut std::collections::HashMap<String, usize>,
    pseudo_name: Option<&str>,
    bare_form_matches: bool,
) {
    for rule in rules {
        match rule {
            zero_css_parser::ast::Rule::Style(style_rule) => {
                // 同规则多选择器只收集一次（collect_from_rules 的 last_matched_rule 语义）。
                let mut collected = false;
                for selector in &style_rule.selectors {
                    if collected {
                        break;
                    }
                    let Some(stripped) = selector_tail_for_pseudo(selector, pseudo_name) else {
                        continue;
                    };
                    if part_selector_matches(doc, element, host, &stripped, bare_form_matches) {
                        push_style_rule_decls(style_rule, selector, results, current_layer);
                        collected = true;
                    }
                }
            }
            zero_css_parser::ast::Rule::At(at_rule) => {
                if let zero_css_parser::ast::AtRuleBody::Block(inner_rules) = &at_rule.body
                    && at_rule.name.eq_ignore_ascii_case("media")
                {
                    let hit = media_ctx.is_some_and(|ctx| {
                        zero_css_parser::media_query::parse_media_query(&at_rule.prelude)
                            .unwrap_or_default()
                            .iter()
                            .any(|q| zero_css_parser::media_query::evaluate_media_query(q, ctx))
                    });
                    if hit {
                        collect_part_from_rules(
                            doc,
                            element,
                            host,
                            inner_rules,
                            results,
                            media_ctx,
                            current_layer,
                            layer_counter,
                            layer_map,
                            pseudo_name,
                            bare_form_matches,
                        );
                    }
                }
            }
            zero_css_parser::ast::Rule::Layer(layer_rule) => {
                // R4246：层名首次出现序注册；空语句只注册不递归（collect_from_rules 同语义）。
                if layer_rule.rules.is_empty() {
                    if layer_rule.name.is_empty() {
                        *layer_counter += 1;
                    } else {
                        for name in layer_rule.name.split(',') {
                            let name = name.trim();
                            if !name.is_empty() {
                                register_layer_name(layer_map, layer_counter, name);
                            }
                        }
                    }
                } else {
                    let layer_idx = if layer_rule.name.is_empty() {
                        let idx = *layer_counter;
                        *layer_counter += 1;
                        idx
                    } else {
                        register_layer_name(layer_map, layer_counter, layer_rule.name.trim())
                    };
                    collect_part_from_rules(
                        doc,
                        element,
                        host,
                        &layer_rule.rules,
                        results,
                        media_ctx,
                        Some(layer_idx),
                        layer_counter,
                        layer_map,
                        pseudo_name,
                        bare_form_matches,
                    );
                }
            }
            zero_css_parser::ast::Rule::Supports(supports_rule)
                if evaluate_supports_condition(&supports_rule.condition) =>
            {
                collect_part_from_rules(
                    doc,
                    element,
                    host,
                    &supports_rule.rules,
                    results,
                    media_ctx,
                    current_layer,
                    layer_counter,
                    layer_map,
                    pseudo_name,
                    bare_form_matches,
                );
            }
            _ => {
                // @keyframes/@import 等不参与匹配。
            }
        }
    }
}

/// 伪元素尾对齐：`pseudo_name` 为 `None` 时要求选择器无尾部伪元素（元素路径规则）；
/// 为 `Some(name)` 时要求尾部伪元素键等于该名（`:host::before`/`::slotted(x)::after`
/// 等树上下文伪元素规则，45 号 M2）。命中时返回剥除尾部伪元素后的选择器副本。
fn selector_tail_for_pseudo(selector: &Selector, pseudo_name: Option<&str>) -> Option<Selector> {
    match (selector_pseudo_element(selector), pseudo_name) {
        (None, None) => Some(selector.clone()),
        (Some(tail), Some(name)) if tail == name => {
            let mut stripped = selector.clone();
            if let Some(last) = stripped.complex.parts.last_mut() {
                last.0.subclass_selectors.pop();
            }
            Some(stripped)
        }
        _ => None,
    }
}

/// 45 号 shadow-dom-rendering M2：`::slotted(<compound-selector>)` 段声明收集
///（CSS Shadow §3.2.4，https://drafts.csswg.org/css-shadow-1/#slotted-pseudo）。
///
/// shadow 树样式表中的 `::slotted` 规则作用于该树 slot 的已分配元素；作用域正确性
/// 由调用方保证——`slot` 必须是该 shadow 树内的 slot 元素，只传 slot 所在树的 sheets
///（文档表规则不得经此通道）。`element` 为被分配元素（匹配参数化合物），`slot` 为
/// 其 flat tree 父（前缀组合子从 slot 沿 flat tree 上行匹配）。
///
/// 与常规收集分道的理由同 [`collect_host_declarations_with_media`]：常规路径对
/// `::slotted` 恒不匹配（[`matches_subclass`] PseudoElement 臂），slotted 段声明由
/// 本收集器单独产出，以 tree_context=1 独立级联段参与排序（css-cascade-5 §6.1：
/// 外树 author normal 胜 shadow 树、important 反转）。`pseudo_name` 为 `Some` 时只
/// 收集 `::slotted(...)::<name>` 树驻留伪元素规则（CSS Shadow §3.2.4 缀后形态）。
#[allow(clippy::too_many_arguments)]
pub fn collect_slotted_declarations_with_media(
    doc: &Document,
    element: NodeId,
    slot: NodeId,
    stylesheets: &[zero_css_parser::Stylesheet],
    media_ctx: Option<&zero_css_parser::media_query::MediaContext>,
    pseudo_name: Option<&str>,
) -> Vec<MatchingDecl> {
    let mut results = Vec::new();
    let mut layer_counter: usize = 0;
    let mut layer_map: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for stylesheet in stylesheets {
        collect_slotted_from_rules(
            doc,
            element,
            slot,
            &stylesheet.rules,
            &mut results,
            media_ctx,
            None,
            &mut layer_counter,
            &mut layer_map,
            pseudo_name,
        );
    }
    results
}

/// [`collect_slotted_declarations_with_media`] 的规则走查（@media/@layer/@supports
/// 递归语义与 [`collect_host_from_rules`] 逐点一致）。
#[allow(clippy::too_many_arguments)]
fn collect_slotted_from_rules(
    doc: &Document,
    element: NodeId,
    slot: NodeId,
    rules: &[zero_css_parser::ast::Rule],
    results: &mut Vec<MatchingDecl>,
    media_ctx: Option<&zero_css_parser::media_query::MediaContext>,
    current_layer: Option<usize>,
    layer_counter: &mut usize,
    layer_map: &mut std::collections::HashMap<String, usize>,
    pseudo_name: Option<&str>,
) {
    for rule in rules {
        match rule {
            zero_css_parser::ast::Rule::Style(style_rule) => {
                // 同规则多选择器只收集一次（collect_from_rules 的 last_matched_rule 语义）。
                let mut collected = false;
                for selector in &style_rule.selectors {
                    if !collected
                        && let Some(stripped) = selector_tail_for_pseudo(selector, pseudo_name)
                        && matches_slotted_target(doc, slot, element, &stripped)
                    {
                        push_style_rule_decls(style_rule, selector, results, current_layer);
                        collected = true;
                    }
                }
            }
            zero_css_parser::ast::Rule::At(at_rule) => {
                if let zero_css_parser::ast::AtRuleBody::Block(inner_rules) = &at_rule.body
                    && at_rule.name.eq_ignore_ascii_case("media")
                {
                    let hit = media_ctx.is_some_and(|ctx| {
                        zero_css_parser::media_query::parse_media_query(&at_rule.prelude)
                            .unwrap_or_default()
                            .iter()
                            .any(|q| zero_css_parser::media_query::evaluate_media_query(q, ctx))
                    });
                    if hit {
                        collect_slotted_from_rules(
                            doc,
                            element,
                            slot,
                            inner_rules,
                            results,
                            media_ctx,
                            current_layer,
                            layer_counter,
                            layer_map,
                            pseudo_name,
                        );
                    }
                }
            }
            zero_css_parser::ast::Rule::Layer(layer_rule) => {
                if layer_rule.rules.is_empty() {
                    if layer_rule.name.is_empty() {
                        *layer_counter += 1;
                    } else {
                        for name in layer_rule.name.split(',') {
                            let name = name.trim();
                            if !name.is_empty() {
                                register_layer_name(layer_map, layer_counter, name);
                            }
                        }
                    }
                } else {
                    let layer_idx = if layer_rule.name.is_empty() {
                        let idx = *layer_counter;
                        *layer_counter += 1;
                        idx
                    } else {
                        register_layer_name(layer_map, layer_counter, layer_rule.name.trim())
                    };
                    collect_slotted_from_rules(
                        doc,
                        element,
                        slot,
                        &layer_rule.rules,
                        results,
                        media_ctx,
                        Some(layer_idx),
                        layer_counter,
                        layer_map,
                        pseudo_name,
                    );
                }
            }
            zero_css_parser::ast::Rule::Supports(supports_rule)
                if evaluate_supports_condition(&supports_rule.condition) =>
            {
                collect_slotted_from_rules(
                    doc,
                    element,
                    slot,
                    &supports_rule.rules,
                    results,
                    media_ctx,
                    current_layer,
                    layer_counter,
                    layer_map,
                    pseudo_name,
                );
            }
            _ => {
                // @keyframes/@import 等不参与匹配。
            }
        }
    }
}

/// 45 号 M2：slotted 段匹配谓词（CSS Shadow §3.2.4）。`selector` 已按
/// [`selector_tail_for_pseudo`] 对齐伪元素尾。选择器形态分解：
///
/// 1. 末化合物含 `Slotted(arg)` 子类：弹出 arg——**参数化合物匹配被分配元素**
///    （含 `:has` 等函数伪类，csswg-drafts#10586）；
/// 2. 末化合物剥除 Slotted 后的余部（类型选择器/其余子类）匹配 **slot 元素**
///    （`slot.x::slotted(div)`、裸 `::slotted(div)` ≡ `*::slotted(div)`）；
/// 3. 前缀组合子链沿**被分配元素**的 flat tree 上行匹配
///    （[`matches_selector_flat_recursive`]——`div.wrap ::slotted(x)` 的 `div.wrap`
///    是 slotted 元素的 flat 祖先，slot 作为其 flat 父入链；`:host` 族在 host
///    边界步 featureless 命中），如 `:host ::slotted(div)`（host-slotted-001）。
fn matches_slotted_target(doc: &Document, slot: NodeId, element: NodeId, selector: &Selector) -> bool {
    let parts = &selector.complex.parts;
    let Some((last_compound, _)) = parts.last() else {
        return false;
    };
    // 1. 末化合物的最后一个 Slotted 子类弹出（css-parser 保证 Slotted 只在末化合物）。
    let Some(idx) = last_compound.subclass_selectors.iter().rposition(|s| {
        matches!(
            s,
            SubclassSelector::PseudoElement(zero_css_parser::ast::PseudoElementSelector::Slotted(_))
        )
    }) else {
        return false;
    };
    let SubclassSelector::PseudoElement(zero_css_parser::ast::PseudoElementSelector::Slotted(arg)) =
        &last_compound.subclass_selectors[idx]
    else {
        return false;
    };
    // 2. 余部匹配 slot 元素（空化合物 = universal，恒过）。
    let rest = CompoundSelector {
        type_selector: last_compound.type_selector.clone(),
        subclass_selectors: last_compound
            .subclass_selectors
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != idx)
            .map(|(_, s)| s.clone())
            .collect(),
    };
    if !(rest.type_selector.is_none() && rest.subclass_selectors.is_empty()) && !matches_compound(doc, slot, &rest) {
        return false;
    }
    // 1'. 参数匹配被分配元素（单化合物 → 构造单 part 选择器复用常规匹配）。
    let arg_selector = Selector {
        complex: ComplexSelector {
            parts: vec![(arg.as_ref().clone(), None)],
        },
    };
    if !matches_selector(doc, element, &arg_selector) {
        return false;
    }
    // 3. 前缀链沿被分配元素的 flat tree 上行匹配：末化合物已在本元素求值完
    //（余部对 slot、参数对本元素），前缀按其与末化合物间的组合子自 slot 起
    // 继续（Descendant → slot 及以上祖先；Child → slot 本身）。
    if parts.len() > 1 {
        return matches_selector_flat_recursive(doc, element, parts, parts.len() - 1);
    }
    true
}

/// flat tree 父边（CSS Shadow §4.1 flat tree 构造的父语义）。
/// 返回 `(flat 父, 是否跨 shadow 边界落在 host 上)`：
/// - 节点已被分配到 slot → 该 slot（slotted 元素的 flat 父是 slot）；
/// - light 父是 ShadowRoot 节点 → 其宿主（shadow 根由宿主「顶替」——host 视图
///   从树内看是 featureless，见 [`matches_compound_flat`] 的 `featureless` 臂）；
/// - 其余 → light 父。
fn flat_tree_parent(doc: &Document, node: NodeId) -> Option<(NodeId, bool)> {
    if let Some(slot) = doc.assigned_slot(node) {
        return Some((slot, false));
    }
    let parent = doc.parent_node(node)?;
    if let Some(zero_dom::NodeKind::ShadowRoot(data)) = doc.get(parent).map(|n| &n.kind) {
        return data.host.map(|h| (h, true));
    }
    Some((parent, false))
}

/// 组合子链的 flat tree 匹配——[`matches_selector`] 的 flat tree 变体：组合子上行
/// 用 [`flat_tree_parent`] 替代 light `doc.parent_node`，化合物匹配用
/// [`matches_compound_flat`]（host 边界 featureless + `:host` 族臂）。兄弟组合器沿
/// light 边（前缀链的兄弟比较只发生在同一 shadow 树内——slot 及其树内祖先的 light
/// 兄弟即 flat 兄弟；slotted 元素只出现在参数化合物，不入前缀链）。
/// [`matches_selector_recursive`] 的 flat tree 变体（结构逐点镜像，父边换
/// [`flat_tree_parent`]）。调用约定：`parts[part_idx]` 化合物视为已在 `current`
/// 求值完毕（slotted 段由 [`matches_slotted_target`] 步骤 1/2 完成），本函数仅
/// 负责更深前缀的上行。
fn matches_selector_flat_recursive(
    doc: &Document,
    current: NodeId,
    parts: &[(CompoundSelector, Option<Combinator>)],
    part_idx: usize,
) -> bool {
    if part_idx == 0 {
        return true;
    }
    let (prev_compound, combinator) = &parts[part_idx - 1];
    match combinator {
        Some(Combinator::Descendant) => {
            // 后代组合器：flat tree 上行（slotted → slot → 树内链 → host → 外树）。
            // host 边界步（crossed）用 featureless 匹配 host 节点本身，其后继续上行
            // 用常规匹配（host 在自身树外照常匹配——CSS Shadow §3.2.2 只约束树内视图）。
            let mut ancestor = flat_tree_parent(doc, current);
            while let Some((ancestor_id, crossed)) = ancestor {
                if matches_compound_flat(doc, ancestor_id, prev_compound, crossed)
                    && matches_selector_flat_recursive(doc, ancestor_id, parts, part_idx - 1)
                {
                    return true;
                }
                ancestor = flat_tree_parent(doc, ancestor_id);
            }
            false
        }
        Some(Combinator::Child) => {
            if let Some((parent, crossed)) = flat_tree_parent(doc, current)
                && matches_compound_flat(doc, parent, prev_compound, crossed)
            {
                return matches_selector_flat_recursive(doc, parent, parts, part_idx - 1);
            }
            false
        }
        Some(Combinator::NextSibling) => {
            // 相邻兄弟（light 边，语义同 matches_selector_recursive——见函数注）。
            let mut sibling = doc.previous_sibling(current);
            while let Some(sib) = sibling {
                if is_element(doc, sib) {
                    if matches_compound_flat(doc, sib, prev_compound, false) {
                        return matches_selector_flat_recursive(doc, sib, parts, part_idx - 1);
                    }
                    return false;
                }
                sibling = doc.previous_sibling(sib);
            }
            false
        }
        Some(Combinator::SubsequentSibling) => {
            let mut sibling = doc.previous_sibling(current);
            while let Some(sibling_id) = sibling {
                if is_element(doc, sibling_id)
                    && matches_compound_flat(doc, sibling_id, prev_compound, false)
                    && matches_selector_flat_recursive(doc, sibling_id, parts, part_idx - 1)
                {
                    return true;
                }
                sibling = doc.previous_sibling(sibling_id);
            }
            false
        }
        None => matches_selector_flat_recursive(doc, current, parts, part_idx - 1),
    }
}

/// flat tree 化合物匹配：`featureless=true`（跨 shadow 边界落在 host 上）时宿主
/// featureless——只有 `:host` 族可命中（CSS Shadow §3.2.2），类型选择器与其余子类
/// 一律不匹配；否则镜像 [`matches_compound`]，仅 `:host` 族臂替换：常规路径恒 false，
/// 此处 host 节点上按参数形态求值（形态判定与 [`matches_host_target`] 一致：
/// `:host(args)` 参数照常匹配宿主 light 上下文，`:host-context(args)` 沿宿主 light
/// 祖先链上行——从树内前缀链跨出的宿主即「本树宿主」，语义同 M1 宿主段）。
fn matches_compound_flat(doc: &Document, element: NodeId, compound: &CompoundSelector, featureless: bool) -> bool {
    if let Some(ts) = &compound.type_selector {
        // featureless 宿主：类型选择器不匹配（含 `*`——selectors-4 §featureless）。
        if featureless || !matches_type(doc, element, ts) {
            return false;
        }
    }
    for sub in &compound.subclass_selectors {
        match sub {
            SubclassSelector::PseudoClass(PseudoClassSelector::Host(_) | PseudoClassSelector::HostContext(_)) => {
                // `:host` 族只命中 shadow host（树内普通元素上恒不命中——与常规路径同口径）。
                if doc.shadow_root(element).is_none() {
                    return false;
                }
                match sub {
                    SubclassSelector::PseudoClass(PseudoClassSelector::Host(None)) => {}
                    SubclassSelector::PseudoClass(PseudoClassSelector::Host(Some(args))) => {
                        if !args.iter().any(|s| matches_selector(doc, element, s)) {
                            return false;
                        }
                    }
                    SubclassSelector::PseudoClass(PseudoClassSelector::HostContext(args)) => {
                        let mut cur = doc.parent_node(element);
                        let mut hit = false;
                        while let Some(ancestor) = cur {
                            if doc
                                .get(ancestor)
                                .is_some_and(|n| matches!(n.kind, zero_dom::NodeKind::Element(_)))
                                && args.iter().any(|s| matches_selector(doc, ancestor, s))
                            {
                                hit = true;
                                break;
                            }
                            cur = doc.parent_node(ancestor);
                        }
                        if !hit {
                            return false;
                        }
                    }
                    _ => unreachable!(),
                }
            }
            // featureless 宿主：其余子类一律不匹配。
            _ if featureless => return false,
            _ => {
                if !matches_subclass(doc, element, sub) {
                    return false;
                }
            }
        }
    }
    true
}

/// 45 号 M1：宿主段匹配谓词。`:host` 族只允许出现在选择器末化合物（CSS Scoping
/// §3 host-selector 语法）；去除该子类后的选择器主体匹配宿主（组合器前体照常沿
/// light 域匹配，如 `body > :host`），且按形态判定参数：
/// - `:host(args)`：宿主匹配任一参数选择器；
/// - `:host-context(args)`：宿主沿 shadow-including 祖先链上行，任一**元素**祖先
///   匹配任一参数（物理父链上跳过 ShadowRoot 节点即穿出本 shadow 树，落到外层
///   宿主继续上行——css-scoping §4 祖先定义）。
fn matches_host_target(doc: &Document, host: NodeId, selector: &Selector) -> bool {
    let Some(last) = selector.complex.parts.last() else {
        return false;
    };
    let host_idx = last.0.subclass_selectors.iter().rposition(|sub| {
        matches!(
            sub,
            SubclassSelector::PseudoClass(PseudoClassSelector::Host(_))
                | SubclassSelector::PseudoClass(PseudoClassSelector::HostContext(_))
        )
    });
    let Some(idx) = host_idx else {
        return false;
    };
    let SubclassSelector::PseudoClass(pc) = &last.0.subclass_selectors[idx] else {
        return false;
    };
    let mut stripped = selector.clone();
    if let Some(stripped_last) = stripped.complex.parts.last_mut() {
        stripped_last.0.subclass_selectors.remove(idx);
    }
    if !matches_selector(doc, host, &stripped) {
        return false;
    }
    match pc {
        PseudoClassSelector::Host(None) => true,
        PseudoClassSelector::Host(Some(args)) => args.iter().any(|s| matches_selector(doc, host, s)),
        PseudoClassSelector::HostContext(args) => {
            let mut cur = doc.parent_node(host);
            while let Some(ancestor) = cur {
                // 祖先链上非元素节点（文本/注释）不参与匹配，继续上行。
                if doc
                    .get(ancestor)
                    .is_some_and(|n| matches!(n.kind, zero_dom::NodeKind::Element(_)))
                    && args.iter().any(|s| matches_selector(doc, ancestor, s))
                {
                    return true;
                }
                cur = doc.parent_node(ancestor);
            }
            false
        }
        _ => false,
    }
}

/// 返回选择器的尾部伪元素名（如 `"before"`/`"after"`），若无则 `None`。
///
/// 按 CSS 语法，伪元素总是最后一个复合选择器的最后一个子类选择器。
/// R4262：函数伪元素返回 `"name(arg)"` 复合键（如 `"scroll-button(block-end)"`），
/// 调用方（compute_element_style_internal 的 pseudo 参数）以同形式检索。
pub fn selector_pseudo_element(selector: &Selector) -> Option<String> {
    use zero_css_parser::ast::PseudoElementSelector;
    let (compound, _) = selector.complex.parts.last()?;
    match compound.subclass_selectors.last()? {
        SubclassSelector::PseudoElement(PseudoElementSelector::Standard(name)) => Some(name.clone()),
        SubclassSelector::PseudoElement(PseudoElementSelector::Functional { name, arg }) => {
            Some(format!("{name}({arg})"))
        }
        _ => None,
    }
}

/// R4262：`"scroll-button(<arg>)"` 检索键 → canonical 方向槽位（非 scroll-button 键 → None）。
fn scroll_button_key_slot(key: &str) -> Option<u8> {
    let (name, rest) = key.split_once('(')?;
    if name != "scroll-button" {
        return None;
    }
    let arg = rest.strip_suffix(')')?;
    crate::property::types::scroll_button_arg_to_slot(arg)
}

/// 检查元素是否匹配「以指定伪元素结尾」的选择器：尾部伪元素必须等于 `pseudo_name`
///（函数伪元素支持通配——`::scroll-button(*)` 匹配任意方向检索键），且元素匹配去除
/// 该尾部伪元素后的选择器主体。
fn matches_selector_for_pseudo(doc: &Document, element: NodeId, selector: &Selector, pseudo_name: &str) -> bool {
    let Some(sel_pseudo) = selector_pseudo_element(selector) else {
        return false;
    };
    // R4262：`::name(*)` 通配——匹配同 name 的任意检索键（`"name(arg)"` 或裸 name 探针键）。
    // Standard 伪元素名不含 `(`，`(*)` 后缀检测不误伤。函数伪元素另支持：①裸 name 键
    // 探针（style-system 仅以裸键做「是否有该函数伪元素规则」探针）；②方向别名等价——
    // `scroll-button(down)` 与检索键 `scroll-button(block-end)` 指向同一 canonical 槽位。
    let pseudo_matches = if let Some(base) = sel_pseudo.strip_suffix("(*)") {
        pseudo_name == base || pseudo_name.starts_with(&format!("{base}("))
    } else if sel_pseudo == pseudo_name || sel_pseudo.split('(').next() == Some(pseudo_name) {
        true
    } else {
        let sel_slot = scroll_button_key_slot(&sel_pseudo);
        let key_slot = scroll_button_key_slot(pseudo_name);
        sel_slot.is_some() && sel_slot == key_slot
    };
    if !pseudo_matches {
        return false;
    }
    // 克隆并移除尾部伪元素子类，得到「主体」选择器，复用常规匹配。
    let mut stripped = selector.clone();
    let last_compound = match stripped.complex.parts.last_mut() {
        Some(c) => c,
        None => return false,
    };
    last_compound.0.subclass_selectors.pop();
    matches_selector(doc, element, &stripped)
}

/// 单一规则列表（样式表顶层或某个 at-rule 块内）的候选桶。
///
/// P11（2026-10-11）：桶键从「仅 tag」扩展为「最右复合选择器主键」，优先级
/// id > class > tag。正确性依据：选择器最右复合选择器含直接子类选择器
/// `#id` / `.class` 或 `TypeSelector::Tag(t)` 时，匹配元素 E 的必要条件即
/// E 持有对应 id / class token / tag（大小写语义与 matches_id/matches_class/
/// matches_type 一致：id/class 精确串比较，tag 小写）——按主键分桶只减少
/// 候选、不改变匹配结果（零语义损失）。
///
/// 边界纪律：
/// - 只取最右复合选择器的**直接**子类选择器；`:not(.x)`/`:is(.x)` 参数内的
///   class 不是匹配必要条件（元素无 `.x` 反而可能匹配），不挖。
/// - `&`（Nesting）、`[attr]`、裸伪类等无 id/class/tag 主键 → universal 桶。
/// - 每个选择器恰好进一个桶（主键唯一）→ 候选天然无重复，按 (规则, 选择器)
///   升序拼接即为源码序。
///
/// P-g2b 第二级（2026-11-19，t-g2b impl-007 leg①）：右端键 × 祖先提示复合桶
/// [`Self::hinted`]——右端主键桶仍可能巨型（github 形态 `span`/通用 class 桶
/// 数千条目，p115 差分臂实测候选数×单次固定开销为级联臂主项、nth 逐位扫描与
/// 命中声明处理皆非主项）。当组合器为 descendant/child 时，前置复合选择器的
/// 首个 class（无 class 则其 type tag）是匹配的**祖先链必要条件**：child 限
/// 父、descendant 限任一祖先，按元素祖先链全部 (tag, class) 枚举查询即保守
/// 超集，不漏候选；提示复合上的其余条件（`:hover`/`[attr]`/`:has` 等）仍由
/// 精确匹配裁决（过包含只多尝试，不改变结果）。sibling 组合器（`+`/`~`）的
/// 前置复合约束在**兄弟**而非祖先，不适用祖先枚举，留平桶。桶互斥性不变：
/// 每选择器恰进 hinted 或平桶之一。
#[derive(Default)]
struct RuleListBuckets {
    /// 最右含 `#id`（无更高优先级键时）：id → 候选 (规则下标, 选择器下标)。
    ids: FastHashMap<String, Vec<(usize, usize)>>,
    /// 最右含 `.class`（无 `#id` 主键时）：class → 候选。
    classes: FastHashMap<String, Vec<(usize, usize)>>,
    /// 最右含 type selector tag（无 id/class 主键时）：tag（小写）→ 候选。
    tagged: FastHashMap<String, Vec<(usize, usize)>>,
    /// 无 id/class/tag 主键 → 任意元素候选。
    universal: Vec<(usize, usize)>,
    /// P-g2b 刀 7（t-g2b impl-010）：裸 `*` 直判桶——单 compound、无子类
    /// （attr/pc/pe 皆无）、右端 `TypeSelector::Universal`/隐式空 ⇒ 匹配恒真。
    /// drain 期免 `matches_selector`（普查：universal 系候选占 66%、命中率
    /// 1.4%，walk 主项）；与 univ_hinted/univ_attr/universal 互斥（每选择器
    /// 恰进一桶）。判据见 [`selector_is_bare_universal`]。
    universal_always: Vec<(usize, usize)>,
    /// P-g2b 刀 8（t-g2b impl-010）：直判充分型桶——descendant 组合器 + 前置
    /// 复合恰一 class/tag + 尾裸 universal（`.a *`/`div *` 形状）。探针命中即
    /// 匹配（descendant 语义下「任一祖先持该键」= 匹配充要条件），drain 免
    /// matches_selector；键 = [`prefix_compound_hint`] 与 univ_hinted 同源，
    /// 路由互斥（每选择器恰进一桶）。判据见 [`selector_univ_hint_direct`]。
    univ_hint_direct: FastHashMap<HintKey, Vec<(usize, usize)>>,
    /// P-g2b 刀 9（t-g2b impl-010）：univ_hinted 预筛分流——尾部直属
    /// `:first-child`/`:only-child` 伪类的条目（元素为首个元素子 = 匹配必要
    /// 条件，探针期先验）。普查（cut9 普查，bilibili 393KB 真 CSS）：uni_pc 系
    /// 占 univ_hinted 形状 78%，命中率 ~7%。
    univ_hinted_pc_first: FastHashMap<HintKey, Vec<(usize, usize)>>,
    /// 刀 9：尾部 `:last-child`/`:only-child`（元素为末个元素子 = 必要条件）。
    univ_hinted_pc_last: FastHashMap<HintKey, Vec<(usize, usize)>>,
    /// 刀 9：尾部直属 `Attribute` 子类（键 = hint × attr 名，元素自身属性名
    /// miss 即免全匹配；univ_attr 同款元素侧枚举探针，双门控版）。
    univ_hinted_attr: FastHashMap<HintKey, FastHashMap<u64, Vec<(usize, usize)>>>,
    /// P-g2b 刀 9b：尾部 `:nth-of-type(an+b)` 条目（hint × (a,b) 模式）。探针期
    /// 一次性算元素同 tag 位次，模式对位次不可满足的候选免进表（matches_nth_
    /// pattern 同语义 O(1) 判定；普查：nth-of-type 占 univ_hinted 尾形状 78%，
    /// b 偏移 5-35 大偏移模式对多数元素恒败）。
    univ_hinted_nth: FastHashMap<HintKey, Vec<(usize, usize, i32, i32)>>,
    /// P-g2b 第二级：右端键 × 祖先提示复合桶。两级键（外层提示 → 内层右端），
    /// 种别 `b'c'` = class / `b't'` = tag（小写），名称压缩为 u64（见 [`fnv1a64`]）。
    /// 仅 descendant/child 组合器且前置复合含 class 或 tag 时入桶（判据见
    /// [`selector_hint_keys`]），其余选择器走上方平桶——两域互斥。
    /// 名称哈希碰撞只会让查询多拿候选（精确匹配拒绝），不改变匹配结果。
    hinted: HintedBuckets,
    /// P-g2b 刀 5（t-g2b impl-010）：右端无主键选择器的祖先提示桶（单级：
    /// 提示键 → 候选）。`body *`/`.foo *`/`input > *` 形状——右端 universal 时
    /// 前置复合的 class/tag 仍是祖先链必要条件（descendant：任一祖先；child：
    /// 父 ⊂ 任一祖先，查询侧全祖先探测保持过包含），无命中祖先即不可能匹配。
    /// 与 `universal` 平桶互斥（每选择器恰进一桶）；判据见
    /// [`selector_univ_hint`]，键语义与 [`selector_hint_keys`] 同（名称 FNV
    /// 压缩，碰撞只多尝试不漏候选）。普查（p_g2b_univ_hint_census，github.com
    /// 快照）：平桶 930 条中 411 条可提取提示，真页投影候选 343→42（-87.5%）。
    /// 刀 9z-D2：条目尾增外层 class 需求集合（全部外层 compound 恰一 class 时 Some；复合外层 → None 走原探测零漂移）。
    univ_hinted: FastHashMap<HintKey, Vec<(usize, usize, Option<Vec<u64>>)>>,
    /// P-g2b 刀 6a（t-g2b impl-010）：右端直属属性需求桶（单级：属性名键 → 候选）。
    /// `[hidden]`/`[type=text]`/`[aria-x]` 形状——右端 compound 直属某 `Attribute`
    /// 子类时该属性名存在是匹配必要条件（无该属性 ⇒ 该 compound 必失败），元素侧
    /// 枚举自身属性名探桶即可跳过必不匹配候选。键 = `fnv1a64_ascii_lower(属性名)`：
    /// 精判路径（[`crate::matcher::matches_attribute`] 经 `get_attribute_str`）在
    /// HTML 文档按 ASCII-CI 合名、XML 按全名，两侧 lower 后相等 ⇔ 可匹配 ⇒ 同键，
    /// 故「应匹配 ⇒ 同键」成立、跳过无损；带 prefix 属性（`xlink:href`）在查询侧
    /// 投 full 与 local 双键覆盖（[`attr_full_name_eq` 在 `zero-dom`] 两路皆可命中）。
    /// 与 `univ_hinted`/`universal` 互斥（每选择器恰进一桶）；判据见
    /// [`selector_univ_attr`]。普查（p_g2b_univ_hint_census，github.com 快照，
    /// 刀 5 后剩余平桶 519 条）：attr_sub=271（52%）。
    univ_attr: FastHashMap<u64, Vec<(usize, usize)>>,
    /// 右端复合直接含 `:root`/`:scope` 的选择器（文档根元素唯一可匹配；`:root`
    /// 规则常见于主题变量声明）：仅对根元素投候选，避免每元素白枚举。
    root_only: Vec<(usize, usize)>,
}

/// 带内层规则表的块（@media/@layer/@supports/@container）的预建索引。
///
/// P11：旧实现内层规则递归传 `None` → 每元素全量扫所有嵌套块（github.com
/// 定价页 1,230 个 @media 块实测为 style 阶段热点的一半）。嵌套块随索引树
/// 一次建桶，递归查表。`media_queries` 为 @media 块的 prelude 预解析结果
///（None = 非 @media 块）——旧实现每元素每块重复 `parse_media_query`，
/// 12k 元素 × 1,230 块 = 千万次重复解析，预解析后仅剩布尔求值。
struct NestedBlock {
    index: RuleListIndex,
    /// @media 块：`Some(已解析查询列表)`（逗号分隔 OR；prelude 不可解析亦为 None）；
    /// 非 @media：None。
    media_queries: Option<Vec<zero_css_parser::media_query::MediaQuery>>,
    /// 子树含伪元素尾选择器（`::before`/`::after`/`::marker` 等）——P124 pseudo pass
    /// 的 @media 子树递归门禁（不含则候选必空，整棵跳过）。
    has_pseudo: bool,
    /// 子树（本层规则表或任意深度嵌套块）含 `@layer` 规则（语句或块形式）——
    /// P124/DEF-1：层名首次注册是遍历副作用（R4246 按 CSS Cascade 5 §6.4 首现
    /// 顺序建层序，layer_counter/layer_map 每次 collect 新建），pseudo pass 的
    /// `has_pseudo` 门跳过子树会连注册一起丢掉，伪元素级联层序相对 merge-base
    /// 翻转。含层子树禁用门禁，回退旧无条件递归。
    contains_layer: bool,
    /// @supports 块：`Some(条件求值结果)`——条件为元素无关纯函数（P124：旧路径
    /// 逐元素 × 逐 pass 现场求值，`is_property_supported` 每次值解析分配，GitHub
    /// 页实测热点），随索引构造求值一次；非 @supports：None（collect 侧回退现算）。
    supports_hit: Option<bool>,
}

/// 单一规则列表的索引（桶 + 嵌套块子索引）。
struct RuleListIndex {
    buckets: RuleListBuckets,
    /// P124 追加、P-g2b 分区：伪元素尾选择器规则**按尾名分区**的镜像桶（键 =
    /// 尾名基础名，函数伪元素去参——`::scroll-button(block-start)` 与裸探针键
    /// `"scroll-button"` 同桶）。桶内结构同 `buckets`，条目为对应尾选择器
    /// (ri, si)，按同一 `selector_rightmost_key` 分桶。pseudo pass 候选源——
    /// 选择器带伪元素尾时匹配主体为去尾复合选择器（CSS Selectors 4
    /// §pseudo-elements，伪元素只追加盒、不收紧主体匹配），主体键分桶对伪元素
    /// 选择器同样成立；按尾分区后每种探针只消费自己尾名的桶，尾部精判仍由
    /// `matches_selector_for_pseudo` 权威裁决（`(*)` 通配与方向槽位等价都在同
    /// 基础名桶内，裁决域不变，语义逐点一致）。此前单桶混装全部伪元素尾：
    /// github.com ~1150 条 `:before/:after/:placeholder/:selection` 规则使零
    /// 规则探针（scroll-button/first-letter/first-line）每元素白付全桶候选成本。
    pseudo_by_tail: FastHashMap<String, RuleListBuckets>,
    /// 与 `pseudo_by_tail` 同桶结构，但仅收录声明含伪元素存储门属性的规则
    ///（content/color/background/background-color/all/--*）——伪元素早筛专用。
    pseudo_gate_by_tail: FastHashMap<String, RuleListBuckets>,
    /// 规则下标 → 内层块索引（@media/@layer/@supports/@container 有内层规则的规则）。
    nested: FastHashMap<usize, NestedBlock>,
    /// P124：@media 规则下标 → 命中预计算（`build_stylesheet_index_with_media`
    /// 按渲染期 media_ctx 填充；空表 = 未预计算，collect_from_rules 回退现场求值）。
    media_hits: FastHashMap<usize, bool>,
    /// P124：含伪元素尾选择器的顶层规则下标（升序）——pseudo pass 候选门。
    pseudo_rule_set: Vec<usize>,
    /// P124：候选驱动走查需访问的规则下标（升序）——嵌套块（@media/@layer/
    /// @supports/@container 有内层规则）∪ 空 `@layer` 语句（层序注册副作用）。
    /// Style 规则候选只经桶产生，其下标必在 collect 侧由候选流按序消费。
    walk_ris: Vec<usize>,
    /// per-bucket hit 普查：规则下标 → 候选来源桶（B_* 常量；0=非候选源）
    bucket_by_rule: Vec<u8>,
}

/// 全样式表的选择器索引（compute_styles 每帧构建一次，元素共享）。
pub struct StylesheetIndex {
    sheets: Vec<RuleListIndex>,
}

/// 选择器最右复合选择器的分桶主键（优先级 id > class > tag）。
enum RightmostKey {
    Id(String),
    Class(String),
    Tag(String),
    None,
}

/// 提取分桶主键。type selector 部分沿用原 tag 语义（R3757：`prefix|name` 的
/// name 参与分桶，命名空间匹配在 matches_type 精判；`*|`/`prefix|*` 按 Universal）。
fn selector_rightmost_key(selector: &zero_css_parser::ast::Selector) -> RightmostKey {
    use zero_css_parser::ast::TypeSelector;
    let Some((compound, _)) = selector.complex.parts.last() else {
        return RightmostKey::None;
    };
    // 直接子类选择器：首个 id 即 Id 主键（扫完防 id 在 class 之后）；否则首个 class。
    let mut first_class: Option<&String> = None;
    for sub in &compound.subclass_selectors {
        match sub {
            zero_css_parser::ast::SubclassSelector::Id(id) => {
                return RightmostKey::Id(id.clone());
            }
            zero_css_parser::ast::SubclassSelector::Class(cls) if first_class.is_none() => {
                first_class = Some(cls);
            }
            _ => {}
        }
    }
    if let Some(cls) = first_class {
        return RightmostKey::Class(cls.clone());
    }
    match &compound.type_selector {
        Some(TypeSelector::Tag(tag)) => RightmostKey::Tag(tag.to_ascii_lowercase()),
        Some(TypeSelector::Namespaced { name, .. }) if !name.is_empty() => RightmostKey::Tag(name.to_ascii_lowercase()),
        Some(TypeSelector::Universal) | Some(TypeSelector::Namespaced { .. }) | None => RightmostKey::None,
    }
}

/// P-g2b 刀 7：裸 `*` 判据——单 compound、无子类、右端 Universal/隐式空
/// （Namespaced 空名）。真值 ⇒ 匹配恒真（drain 直判免匹配）；Namespaced
/// 非空名不入（namespace 过滤语义保守保留全匹配路径）。
/// P-g2b 刀 9c：选择器串的右端主键判定（id/class/tag → 位置无关匹配语义）。
/// 供引擎侧 collect selmiss 丢弃判定使用（冷路径：仅 collect miss 时解析一次）。
/// 右端有主键的选择器 miss = 视图 doc 内零匹配元素 = 目标已移除的 void 写，
/// 可安全跳过；右端无主键（位置链/nth 系）miss 可能是身份漂移的活节点，
/// 保守不丢弃（返回 false 走全量兜底）。解析失败同保守。
pub fn selector_str_rightmost_keyed(css_selector: &str) -> bool {
    let sheet = zero_css_parser::Parser::parse_stylesheet(&format!("{css_selector}{{}}"));
    let Some(zero_css_parser::ast::Rule::Style(sr)) = sheet.rules.first() else {
        return false;
    };
    let Some(sel) = sr.selectors.first() else {
        return false;
    };
    !matches!(selector_rightmost_key(sel), RightmostKey::None,)
}

fn selector_is_bare_universal(selector: &zero_css_parser::ast::Selector) -> bool {
    use zero_css_parser::ast::TypeSelector;
    let parts = &selector.complex.parts;
    if parts.len() != 1 {
        return false;
    }
    let compound = &parts[0].0;
    let universal_ty = match &compound.type_selector {
        None => true,
        Some(TypeSelector::Universal) => true,
        Some(TypeSelector::Namespaced { name, .. }) if name.is_empty() => true,
        _ => false,
    };
    universal_ty && compound.subclass_selectors.is_empty()
}

/// FNV-1a 64 位字符串压缩（进程内稳定、无分配、无 hasher 构造开销）——hinted
/// 桶键的名称压缩。t-g2b impl-010 刀 1：cand_build 主项是每对 (右端键, 提示)
/// 组合的 String clone + 全串哈希（github 每元素 ~900 对探测），压缩为 u64 后
/// 枚举/排序/去重/探测全程零 String 分配。
/// 碰撞方向安全：hinted 桶是过包含必要条件集（桶注），不同名称压到同一 u64
/// 只会让无关候选进入尝试、被精确匹配拒绝——只多尝试，不漏候选。
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// hinted 桶键：(种别, 名称 FNV-1a 压缩)。种别 `b'i'`/`b'c'`/`b't'` 精确比较
///（构造侧已归一小写），名称压缩见 [`fnv1a64`]。
type HintKey = (u8, u64);

/// FNV-1a 64 位逐字节 ASCII 小写变体——tag 名哈希借用化（免 `to_ascii_lowercase`
/// 临时 String）。与建桶侧 `to_ascii_lowercase` 后哈希逐字节同语义（非 ASCII 字节
/// 两版均原样参与）。碰撞安全方向同 [`fnv1a64`]。
fn fnv1a64_ascii_lower(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= u64::from(b.to_ascii_lowercase());
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// 两级 hinted 桶：外层提示键 → 内层右端键 → 候选。查询侧祖先链边走边探外层
///（hints 未去重，重复只多一次外层 miss），命中才探内层 rkeys——探测次数从
/// rkeys×hints 全积（github ~900 对/元素）降到 ~外层枚举+命中×rkeys（~340）。
type HintedBuckets = FastHashMap<HintKey, FastHashMap<HintKey, Vec<(usize, usize)>>>;

/// 右端主键 → hinted 桶键（名称压缩为 u64）。
/// `RightmostKey::None`（无主键）返 None——提示桶只收有主键的选择器。
fn rightmost_key_hint(key: &RightmostKey) -> Option<HintKey> {
    match key {
        RightmostKey::Id(s) => Some((b'i', fnv1a64(s.as_bytes()))),
        RightmostKey::Class(s) => Some((b'c', fnv1a64(s.as_bytes()))),
        RightmostKey::Tag(s) => Some((b't', fnv1a64(s.as_bytes()))),
        RightmostKey::None => None,
    }
}

/// P-g2b 第二级：选择器的右端键 × 祖先提示可提取性。
///
/// 判据（必要条件语义，见 [`RuleListBuckets.hinted`] 桶注）：
/// - 链长 ≥ 2 且前置复合到最右复合的组合器为 `Descendant`/`Child`——组合器挂在
///   左 part 上（`parts[i].1` 连接 `parts[i]` 与 `parts[i+1]`，matches_selector
///   同向），即 `parts[len-2].1`。提示约束落在祖先链上（child 限父 ⊂ 任一祖先）；
///   `NextSibling`/`SubsequentSibling` 约束在兄弟，返 None（留平桶）。
/// - 提示 = 前置复合的**直接**首个 class，无 class 则其 type tag（含非空命名
///   空本地名，与 [`selector_rightmost_key`] 同语义）；`:not(.x)`/`:is(.x)`
///   参数内 class 不挖（同平桶纪律——非匹配必要条件）；前置复合全无 → None。
/// - 右端键须有主键（id/class/tag）。
///
/// 提示是过包含必要条件：提示复合的其余条件（`:hover`/`[attr]`/`:has`、其余
/// class）在候选尝试时由精确匹配裁决，桶只减少候选、不改变匹配结果。
fn selector_hint_keys(selector: &Selector) -> Option<(HintKey, HintKey)> {
    let parts = &selector.complex.parts;
    if parts.len() < 2 {
        return None;
    }
    match parts[parts.len() - 2].1 {
        Some(Combinator::Descendant) | Some(Combinator::Child) => {}
        _ => return None,
    }
    let right = rightmost_key_hint(&selector_rightmost_key(selector))?;
    let hint = prefix_compound_hint(&parts[parts.len() - 2].0)?;
    Some((right, hint))
}

/// 前置复合的直接提示键（首个 class，无则 type tag 含非空命名空间本地名）——
/// [`selector_hint_keys`] 与 [`selector_univ_hint`] 共用的提取面。
/// `:not(.x)`/`:is(.x)` 参数内 class 不挖（非匹配必要条件，同平桶纪律）。
fn prefix_compound_hint(prev: &CompoundSelector) -> Option<HintKey> {
    prev.subclass_selectors
        .iter()
        .find_map(|sub| match sub {
            SubclassSelector::Class(c) => Some((b'c', fnv1a64(c.as_bytes()))),
            _ => None,
        })
        .or_else(|| match &prev.type_selector {
            Some(TypeSelector::Tag(tag)) => Some((b't', fnv1a64_ascii_lower(tag.as_bytes()))),
            Some(TypeSelector::Namespaced { name, .. }) if !name.is_empty() => {
                Some((b't', fnv1a64_ascii_lower(name.as_bytes())))
            }
            Some(TypeSelector::Universal) | Some(TypeSelector::Namespaced { .. }) | None => None,
        })
}

/// P-g2b 刀 5：右端**无**主键选择器的祖先提示键（[`RuleListBuckets.univ_hinted`]
/// 入桶判据）。与 [`selector_hint_keys`] 同组合器判据与提示提取面，仅免除右端
/// 主键要求——右端有主键的选择器走 hinted/平桶，不重复收。
fn selector_univ_hint(selector: &Selector) -> Option<HintKey> {
    let parts = &selector.complex.parts;
    if parts.len() < 2 {
        return None;
    }
    match parts[parts.len() - 2].1 {
        Some(Combinator::Descendant) | Some(Combinator::Child) => {}
        _ => return None,
    }
    if rightmost_key_hint(&selector_rightmost_key(selector)).is_some() {
        return None;
    }
    prefix_compound_hint(&parts[parts.len() - 2].0)
}

/// P-g2b 刀 6a：右端 compound 直属首个 `Attribute` 子类的属性名键
///（[`RuleListBuckets.univ_attr`] 入桶判据）。仅直属子类——`:not([x])` 的属性在
/// 伪类参数里非存在性要求，不挖。取首个即可无损：右端有多个属性时任一缺失即
/// 必不匹配，键上跳过只可能少拿「右端其余属性仍不满足」的必败候选。
/// 刀 9z-D2：univ_hinted_nth 条目的**外层 compound class 需求**——全部
/// 外层 compound 恰一 class（Descendant 链）时 Some(fnv64 列表)；复合外层
/// （tag/多 class/attr/伪类/多级）None 走原探测零漂移。消费：候选 extend
/// 前查祖先链 class 集包含全部（`.outer .inner > *:nth(N)` 族白费探测
/// 消除——container 桶 880 候选/0.7% 命中勘根）。
fn selector_nth_outer_class(selector: &Selector) -> Option<Vec<u64>> {
    use zero_css_parser::ast::{Combinator, SubclassSelector};
    let parts = &selector.complex.parts;
    if parts.len() < 2 {
        return None;
    }
    let mut out = Vec::new();
    for (cmp, comb) in &parts[..parts.len() - 1] {
        if *comb != Some(Combinator::Descendant) {
            return None;
        }
        if cmp.type_selector.is_some() || cmp.subclass_selectors.len() != 1 {
            return None;
        }
        match &cmp.subclass_selectors[0] {
            SubclassSelector::Class(cl) => out.push(fnv1a64(cl.as_bytes())),
            _ => return None,
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

fn selector_univ_attr(selector: &Selector) -> Option<u64> {
    let right = &selector.complex.parts.last()?.0;
    right.subclass_selectors.iter().find_map(|sub| match sub {
        SubclassSelector::Attribute(a) => Some(fnv1a64_ascii_lower(a.name.as_bytes())),
        _ => None,
    })
}

/// P-g2b 刀 8：直判充分型判据——`parts == 2`、descendant 组合器、尾裸
/// universal、前置 compound 恰一 class 或恰一 tag。descendant 语义下「任一
/// 祖先持该键」= 匹配充要条件——查询侧祖先遍历探针命中即直判，免
/// matches_selector。child 组合器不入（全祖先探测对 child 过包含，直判会
/// 误匹配）。键 = [`prefix_compound_hint`] 同源（univ_hinted 路由互斥）。
fn selector_univ_hint_direct(selector: &Selector) -> Option<HintKey> {
    use zero_css_parser::ast::{Combinator, SubclassSelector, TypeSelector};
    let parts = &selector.complex.parts;
    if parts.len() != 2 {
        return None;
    }
    if parts[0].1 != Some(Combinator::Descendant) {
        return None;
    }
    let tail = &parts[1].0;
    let tail_universal = match &tail.type_selector {
        None => true,
        Some(TypeSelector::Universal) => true,
        Some(TypeSelector::Namespaced { name, .. }) if name.is_empty() => true,
        _ => false,
    };
    if !tail_universal || !tail.subclass_selectors.is_empty() {
        return None;
    }
    let prev = &parts[0].0;
    let exact_one_class = prev.type_selector.is_none()
        && prev.subclass_selectors.len() == 1
        && matches!(&prev.subclass_selectors[0], SubclassSelector::Class(_));
    let exact_one_tag = matches!(&prev.type_selector, Some(TypeSelector::Tag(_))) && prev.subclass_selectors.is_empty();
    if exact_one_class {
        if let SubclassSelector::Class(cl) = &prev.subclass_selectors[0] {
            return Some((b'c', fnv1a64(cl.as_bytes())));
        }
    }
    if exact_one_tag {
        if let Some(TypeSelector::Tag(tag)) = &prev.type_selector {
            return Some((b't', fnv1a64_ascii_lower(tag.as_bytes())));
        }
    }
    None
}

/// P-g2b 刀 9：尾部预筛种别——右端 compound 直属伪类/属性中可提取的元素侧
/// 必要条件。`:first-child`/`:only-child` ⇒ FirstChild（only-child 蕴含
/// first，必要条件成立）；`:last-child`/`:only-child` ⇒ LastChild；首个
/// 直属 `Attribute` ⇒ Attr(attr 名键)。仅扫右端 compound（univ_hinted 的
/// 右端无主键面）；中间 compound 的伪类不预筛（保守）。无种别返 None。
fn selector_tail_prescreen(selector: &Selector) -> Option<TailPrescreen> {
    use zero_css_parser::ast::SubclassSelector;
    let right = &selector.complex.parts.last()?.0;
    let mut first_like = false;
    let mut last_like = false;
    for sub in &right.subclass_selectors {
        if let SubclassSelector::PseudoClass(zero_css_parser::ast::PseudoClassSelector::Simple(name)) = sub {
            let n = name.as_str();
            if n.eq_ignore_ascii_case("first-child") || n.eq_ignore_ascii_case("only-child") {
                first_like = true;
            }
            if n.eq_ignore_ascii_case("last-child") || n.eq_ignore_ascii_case("only-child") {
                last_like = true;
            }
        }
    }
    if first_like {
        return Some(TailPrescreen::FirstChild);
    }
    if last_like {
        return Some(TailPrescreen::LastChild);
    }
    for sub in &right.subclass_selectors {
        if let SubclassSelector::PseudoClass(zero_css_parser::ast::PseudoClassSelector::NthOfType(pattern)) = sub {
            return Some(TailPrescreen::NthOfType {
                a: pattern.a,
                b: pattern.b,
            });
        }
    }
    for sub in &right.subclass_selectors {
        if let SubclassSelector::Attribute(a) = sub {
            return Some(TailPrescreen::Attr(fnv1a64_ascii_lower(a.name.as_bytes())));
        }
    }
    None
}

/// 刀 9：尾部预筛种别（[`selector_tail_prescreen`] 返回值）。
enum TailPrescreen {
    FirstChild,
    LastChild,
    NthOfType { a: i32, b: i32 },
    Attr(u64),
}

/// 右端复合直接含 `:root`/`:scope`（静态匹配等价文档根元素，见
/// `matches_pseudo_class`）的选择器：只有根元素可能匹配；非根元素直接跳过候选。
/// 链式多复合选择器同样只对根元素投候选（精确匹配裁定链式不可能形态）。
fn selector_is_root_only(selector: &Selector) -> bool {
    let Some((compound, _)) = selector.complex.parts.last() else {
        return false;
    };
    compound.subclass_selectors.iter().any(|sub| {
        matches!(
            sub,
            SubclassSelector::PseudoClass(PseudoClassSelector::Simple(name))
                if name == "root" || name == "scope"
        )
    })
}

/// 直接子类伪类恒不匹配（静态级联无指针/交互信号：`matches_pseudo_class` 对
/// hover/active/focus-visible/autofill 恒返 false）。选择器任一复合直接含此类
/// 伪类则整条选择器永不匹配，构建索引时直接跳过——省去每次全量/增量匹配对
/// 此类候选的桶枚举与尝试。`:not(:hover)` 等嵌套在伪类参数内的形态不在此列，
/// 仍由精确匹配裁决。
fn subclass_never_matches_direct(sub: &SubclassSelector) -> bool {
    matches!(
        sub,
        SubclassSelector::PseudoClass(PseudoClassSelector::Simple(name))
            if matches!(
                name.as_str(),
                "hover" | "active" | "focus-visible" | "autofill" | "-webkit-autofill"
            )
    )
}

fn selector_never_matches(selector: &Selector) -> bool {
    selector
        .complex
        .parts
        .iter()
        .any(|(compound, _)| compound.subclass_selectors.iter().any(subclass_never_matches_direct))
}

/// 选择器入桶（平桶与 hinted 镜像共用）：有右端主键且有祖先提示 → hinted 复合
/// 桶；右端无主键但有祖先提示 → univ_hinted 单级桶；否则按主键进平桶（无主键
/// 无提示 → universal）。每选择器恰进一桶（hinted/univ_hinted 与平桶互斥）→
/// 候选无重复不变。
/// 候选来源桶常量（per-bucket hit 率普查探针用；0 = 非候选源/未知）
pub(crate) const B_OTHER: u8 = 0;
pub(crate) const B_IDS: u8 = 1;
pub(crate) const B_CLASSES: u8 = 2;
pub(crate) const B_TAGGED: u8 = 3;
pub(crate) const B_HINTED: u8 = 4;
pub(crate) const B_UNIV_HINTED: u8 = 5;
pub(crate) const B_UNIV_ATTR: u8 = 6;
pub(crate) const B_UNIVERSAL: u8 = 7;
pub(crate) const B_UNIVERSAL_ALWAYS: u8 = 8;
pub(crate) const B_UNIV_HINT_DIRECT: u8 = 9;
pub(crate) const B_UNIV_HINTED_PC_FIRST: u8 = 10;
pub(crate) const B_UNIV_HINTED_PC_LAST: u8 = 11;
pub(crate) const B_UNIV_HINTED_ATTR: u8 = 12;
pub(crate) const B_UNIV_HINTED_NTH: u8 = 13;

/// univ_hinted 桶 per-hint-key 普查（impl-010 RFC 第①步细分）：键 = (提示类型,
/// fnv64)，值 = (候选数, 命中数)。per-generation 快照（compute 入口清零）。
pub(crate) static DFS_DIAG_UH_CENSUS: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<(u8, u64), (u64, u64, Option<String>)>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

// 刀 9z-D：UH 命中选择器文本聚合——桶内规则形态第三层探针（container 桶
// 880 候选/6 命中的具体规则清单，impl-010 域桶分层下探材料）。
pub(crate) static DFS_DIAG_UH_SEL: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<(u8, u64), Vec<String>>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

pub(crate) fn uh_census_sel(hint: (u8, u64), text: String) {
    if crate::DFS_DIAG_ON.get().copied() == Some(true)
        && let Ok(mut m) = crate::DFS_DIAG_UH_SEL.lock()
    {
        let e = m.entry(hint).or_default();
        if !e.contains(&text) {
            e.push(text);
        }
    }
}

fn uh_census_cand(key: (u8, u64), n: usize, name: Option<&str>) {
    if crate::DFS_DIAG_ON.get().copied() == Some(true)
        && let Ok(mut m) = crate::DFS_DIAG_UH_CENSUS.lock()
    {
        let e = m.entry(key).or_insert((0, 0, None));
        e.0 += n as u64;
        if e.2.is_none() {
            e.2 = name.map(str::to_string);
        }
    }
}

fn uh_census_hit(key: (u8, u64)) {
    if crate::DFS_DIAG_ON.get().copied() == Some(true)
        && let Ok(mut m) = crate::DFS_DIAG_UH_CENSUS.lock()
    {
        m.entry(key).or_insert((0, 0, None)).1 += 1;
    }
}

/// impl-010 keyed skip probe data for this generation: (skip-set, observed-key)
/// snapshot. Installed at compute_styles entry (Rc shared), dropped at scope
/// end; absent = full probing (old behavior). Direct HashSet contains lookup --
/// no dynamic Fn dispatch on the probe hot path.
type UhProbeData = (
    std::collections::HashSet<(u8, u64)>,
    std::collections::HashSet<(u8, u64)>,
);
thread_local! {
    static UH_PROBE: std::cell::RefCell<Option<std::rc::Rc<UhProbeData>>> =
        const { std::cell::RefCell::new(None) };
}

pub(crate) struct UhProbeGuard;

pub(crate) fn install_uh_probe(
    skipped: std::rc::Rc<std::collections::HashSet<(u8, u64)>>,
    obs: std::rc::Rc<std::collections::HashSet<(u8, u64)>>,
) -> UhProbeGuard {
    UH_PROBE.with(|c| {
        *c.borrow_mut() = Some(std::rc::Rc::new(((*skipped).clone(), (*obs).clone())));
    });
    UhProbeGuard
}

fn uh_probing(key: (u8, u64)) -> bool {
    UH_PROBE.with(|c| {
        if let Some(data) = c.borrow().as_ref() {
            !data.0.contains(&key) || data.1.contains(&key)
        } else {
            true
        }
    })
}
// 刀 7 裸 `*` 直判桶先行 `return B_UNIVERSAL_ALWAYS` 后，刀 8/9 分流臂按「先到先
// 路由互斥」泊存于树（留 probe 复线与桶字段编译面）；unreachable 告警按泊存意图豁免。
#[allow(unreachable_code)]
fn push_selector_bucket(b: &mut RuleListBuckets, selector: &Selector, pair: (usize, usize)) -> u8 {
    if selector_never_matches(selector) {
        return B_OTHER;
    }
    if selector_is_root_only(selector) {
        b.root_only.push(pair);
        return B_OTHER;
    }
    if let Some((right, hint)) = selector_hint_keys(selector) {
        b.hinted.entry(hint).or_default().entry(right).or_default().push(pair);
        return B_HINTED;
    }
    match selector_rightmost_key(selector) {
        RightmostKey::Id(id) => {
            b.ids.entry(id).or_default().push(pair);
            B_IDS
        }
        RightmostKey::Class(cls) => {
            b.classes.entry(cls).or_default().push(pair);
            B_CLASSES
        }
        RightmostKey::Tag(tag) => {
            b.tagged.entry(tag).or_default().push(pair);
            B_TAGGED
        }
        // P-g2b 刀 5/6a：右端无主键时依次尝试祖先提示（univ_hinted）、直属属性
        // 需求（univ_attr）；两者皆无才进平桶。
        RightmostKey::None => {
            // 刀 7：裸 `*` 直判桶优先（最特异形状；hint/attr 判据对单 compound 恒 None）
            if selector_is_bare_universal(selector) {
                b.universal_always.push(pair);
                return B_UNIVERSAL_ALWAYS;
                // 刀 8：直判充分型桶次优先（与 univ_hinted 同键域，先到先路由互斥）
                if let Some(hint) = selector_univ_hint_direct(selector) {
                    b.univ_hint_direct.entry(hint).or_default().push(pair);
                    return B_UNIV_HINT_DIRECT;
                    // 刀 9：预筛分流——尾部结构伪类/直属 attr 的条目带元素侧必要条件，
                    // 探针期先验（miss 免候选进表）
                    if let Some(pre) = selector_tail_prescreen(selector) {
                        match pre {
                            TailPrescreen::FirstChild => {
                                b.univ_hinted_pc_first.entry(hint).or_default().push(pair);
                                return B_UNIV_HINTED_PC_FIRST;
                            }
                            TailPrescreen::LastChild => {
                                b.univ_hinted_pc_last.entry(hint).or_default().push(pair);
                                return B_UNIV_HINTED_PC_LAST;
                            }
                            TailPrescreen::NthOfType { a: na, b: nb } => {
                                b.univ_hinted_nth
                                    .entry(hint)
                                    .or_default()
                                    .push((pair.0, pair.1, na, nb));
                                return B_UNIV_HINTED_NTH;
                            }
                            TailPrescreen::Attr(attr_k) => {
                                b.univ_hinted_attr
                                    .entry(hint)
                                    .or_default()
                                    .entry(attr_k)
                                    .or_default()
                                    .push(pair);
                                return B_UNIV_HINTED_ATTR;
                            }
                        }
                    }
                }
            }
            if let Some(hint) = selector_univ_hint(selector) {
                // 刀 9z-D2：外层 class 需求集合随条目入桶（两级祖先预筛数据面）
                let outer_cls = selector_nth_outer_class(selector);
                b.univ_hinted.entry(hint).or_default().push((pair.0, pair.1, outer_cls));
                return B_UNIV_HINTED;
            }
            if let Some(key) = selector_univ_attr(selector) {
                b.univ_attr.entry(key).or_default().push(pair);
                return B_UNIV_ATTR;
            }
            b.universal.push(pair);
            B_UNIVERSAL
        }
    }
}

/// 构建单一规则列表的索引（含嵌套块递归；O(规则 × 选择器)，每帧一次）。
fn build_rule_list_index(rules: &[zero_css_parser::ast::Rule]) -> RuleListIndex {
    let mut buckets = RuleListBuckets::default();
    // P124 追加、P-g2b 分区：伪元素尾规则的镜像桶（pseudo pass 候选源，
    // 见 RuleListIndex.pseudo_by_tail）。
    let mut pseudo_by_tail: FastHashMap<String, RuleListBuckets> = FastHashMap::new();
    let mut pseudo_gate_by_tail: FastHashMap<String, RuleListBuckets> = FastHashMap::new();
    let mut nested: FastHashMap<usize, NestedBlock> = FastHashMap::new();
    let mut pseudo_rule_set: Vec<usize> = Vec::new();
    let mut bucket_by_rule = vec![0u8; rules.len()];
    for (ri, rule) in rules.iter().enumerate() {
        // 带内层规则表的块随走查预建子索引（@media 另预解析查询）。
        match rule {
            zero_css_parser::ast::Rule::At(at_rule) => {
                if let zero_css_parser::ast::AtRuleBody::Block(inner_rules) = &at_rule.body {
                    if at_rule.name.eq_ignore_ascii_case("media") {
                        let index = build_rule_list_index(inner_rules);
                        // P124：子树伪元素尾选择器存在性（pseudo pass 递归门禁）。
                        let has_pseudo =
                            !index.pseudo_rule_set.is_empty() || index.nested.values().any(|b| b.has_pseudo);
                        // P124/DEF-1：子树层注册副作用存在性（见 NestedBlock.contains_layer）。
                        let contains_layer = inner_rules
                            .iter()
                            .any(|r| matches!(r, zero_css_parser::ast::Rule::Layer(_)))
                            || index.nested.values().any(|b| b.contains_layer);
                        nested.insert(
                            ri,
                            NestedBlock {
                                index,
                                // parse_media_query 返回 Option<Vec<_>>：prelude 不可解析
                                // 时 None 与非 @media 块同义（collect 侧回退现场解析后同样跳过）。
                                media_queries: zero_css_parser::media_query::parse_media_query(&at_rule.prelude),
                                has_pseudo,
                                contains_layer,
                                supports_hit: None,
                            },
                        );
                    } else {
                        // 非 @media 的 Block at-rule：collect_from_rules 不递归
                        //（未知 at-rule body 不应用），不建子索引。
                    }
                }
            }
            zero_css_parser::ast::Rule::Layer(layer_rule) if !layer_rule.rules.is_empty() => {
                let index = build_rule_list_index(&layer_rule.rules);
                let has_pseudo = !index.pseudo_rule_set.is_empty() || index.nested.values().any(|b| b.has_pseudo);
                let contains_layer = layer_rule
                    .rules
                    .iter()
                    .any(|r| matches!(r, zero_css_parser::ast::Rule::Layer(_)))
                    || index.nested.values().any(|b| b.contains_layer);
                nested.insert(
                    ri,
                    NestedBlock {
                        index,
                        media_queries: None,
                        has_pseudo,
                        contains_layer,
                        supports_hit: None,
                    },
                );
            }
            zero_css_parser::ast::Rule::Supports(supports_rule) => {
                let index = build_rule_list_index(&supports_rule.rules);
                let has_pseudo = !index.pseudo_rule_set.is_empty() || index.nested.values().any(|b| b.has_pseudo);
                // P124：@supports 条件元素无关——构造时求值一次（旧路径逐元素 × 逐
                // pass 现场求值为 GitHub 页热点，见 NestedBlock.supports_hit 文档）。
                let supports_hit = Some(evaluate_supports_condition(&supports_rule.condition));
                let contains_layer = supports_rule
                    .rules
                    .iter()
                    .any(|r| matches!(r, zero_css_parser::ast::Rule::Layer(_)))
                    || index.nested.values().any(|b| b.contains_layer);
                nested.insert(
                    ri,
                    NestedBlock {
                        index,
                        media_queries: None,
                        has_pseudo,
                        contains_layer,
                        supports_hit,
                    },
                );
            }
            zero_css_parser::ast::Rule::Container(container_rule) => {
                let index = build_rule_list_index(&container_rule.rules);
                let has_pseudo = !index.pseudo_rule_set.is_empty() || index.nested.values().any(|b| b.has_pseudo);
                let contains_layer = container_rule
                    .rules
                    .iter()
                    .any(|r| matches!(r, zero_css_parser::ast::Rule::Layer(_)))
                    || index.nested.values().any(|b| b.contains_layer);
                nested.insert(
                    ri,
                    NestedBlock {
                        index,
                        media_queries: None,
                        has_pseudo,
                        contains_layer,
                        supports_hit: None,
                    },
                );
            }
            _ => {}
        }
        let zero_css_parser::ast::Rule::Style(style_rule) = rule else {
            continue; // At 规则不进选择器桶（collect_from_rules 原样遍历）
        };
        // P124：含伪元素尾选择器的规则进 pseudo_rule_set（pseudo pass 候选门判据，
        // 与 matches_selector_for_pseudo 的尾部检查同源——按规则粗粒度收录，
        // 尾部精判仍由 collect_style_rule_decls 做）。
        let is_pseudo_rule = style_rule
            .selectors
            .iter()
            .any(|s| selector_pseudo_element(s).is_some());
        if is_pseudo_rule {
            pseudo_rule_set.push(ri);
        }
        let rule_gate = style_rule.declarations.iter().any(|d| {
            let p = d.property.as_str();
            p.eq_ignore_ascii_case("content")
                || p.eq_ignore_ascii_case("color")
                || p.eq_ignore_ascii_case("background")
                || p.eq_ignore_ascii_case("background-color")
                || p.eq_ignore_ascii_case("all")
                || p.starts_with("--")
                || p.starts_with("margin")
                || p.starts_with("padding")
        });
        for (si, selector) in style_rule.selectors.iter().enumerate() {
            let tail = selector_pseudo_element(selector);
            // 伪元素尾选择器在常规元素匹配（matches_selector）恒不命中，不入主桶
            // （旧实现双入主桶+镜像桶，主 pass 每元素白枚举候选后由精确匹配拒绝）；
            // 仅入对应伪元素尾镜像桶供伪元素 pass 收集。
            if tail.is_none() {
                let bkt = push_selector_bucket(&mut buckets, selector, (ri, si));
                if bucket_by_rule[ri] == B_OTHER {
                    bucket_by_rule[ri] = bkt;
                }
            }
            // P-g2b：仅伪元素尾选择器入分区桶（键 = 尾名基础名，函数伪元素去参）。
            if let Some(tail) = tail {
                let key = match tail.split_once('(') {
                    Some((base, _)) => base,
                    None => tail.as_str(),
                };
                let mirror = pseudo_by_tail.entry(key.to_string()).or_default();
                push_selector_bucket(mirror, selector, (ri, si));
                if rule_gate {
                    let gate_mirror = pseudo_gate_by_tail.entry(key.to_string()).or_default();
                    push_selector_bucket(gate_mirror, selector, (ri, si));
                }
            }
        }
    }
    for bucket in buckets
        .ids
        .values_mut()
        .chain(buckets.classes.values_mut())
        .chain(buckets.tagged.values_mut())
        // 两级 hinted：外层提示键 → 内层右端键 → 候选（候选 Vec 仍需排序）。
        .chain(buckets.hinted.values_mut().flat_map(|m| m.values_mut()))
        .chain(buckets.univ_attr.values_mut())
    {
        bucket.sort_unstable();
    }
    // 刀 9z-D4：univ_hinted 3 元组专用排序（(ri,si) 头部序；Option 尾不影响）
    for b in buckets.univ_hinted.values_mut() {
        b.sort_unstable();
    }
    buckets.universal.sort_unstable();
    buckets.root_only.sort_unstable();
    for mirror in pseudo_by_tail.values_mut().chain(pseudo_gate_by_tail.values_mut()) {
        for bucket in mirror
            .ids
            .values_mut()
            .chain(mirror.classes.values_mut())
            .chain(mirror.tagged.values_mut())
            .chain(mirror.hinted.values_mut().flat_map(|m| m.values_mut()))
            .chain(mirror.univ_attr.values_mut())
        {
            bucket.sort_unstable();
        }
        // 刀 9z-D4：mirror 同款专用排序
        for b in mirror.univ_hinted.values_mut() {
            b.sort_unstable();
        }
        mirror.universal.sort_unstable();
        mirror.root_only.sort_unstable();
    }
    // P124：候选驱动走查的访问集（升序）——嵌套块下标 ∪ 空 @layer 语句下标
    //（`@layer a, b;` / 匿名空层不在 nested，但走查时承担层序注册副作用 R4246，
    // 候选驱动遍历必须显式覆盖）。
    let mut walk_ris: Vec<usize> = nested.keys().copied().collect();
    for (ri, rule) in rules.iter().enumerate() {
        if let zero_css_parser::ast::Rule::Layer(layer_rule) = rule
            && layer_rule.rules.is_empty()
        {
            walk_ris.push(ri);
        }
    }
    walk_ris.sort_unstable();
    RuleListIndex {
        buckets,
        bucket_by_rule,
        pseudo_by_tail,
        pseudo_gate_by_tail,
        nested,
        media_hits: FastHashMap::new(),
        pseudo_rule_set,
        walk_ris,
    }
}

/// 构建全样式表的选择器索引（每帧一次，元素共享）。
pub fn build_stylesheet_index(stylesheets: &[zero_css_parser::Stylesheet]) -> StylesheetIndex {
    bump_probe_generation();
    let sheets = stylesheets.iter().map(|s| build_rule_list_index(&s.rules)).collect();
    StylesheetIndex { sheets }
}

/// 同 [`build_stylesheet_index`]，并预计算全部 @media 块在 `media_ctx` 下的命中表。
///
/// P124（性能）：collect_from_rules 旧路径对每元素 × 每 @media 块现场求值
///（GitHub pricing 实测 ~12k 元素 × 1,230 块的求值热点）；一轮 compute_styles
/// 内 media_ctx 固定，命中与元素无关——预计算后 collect 侧 O(1) 查表。
/// compute_styles 主路径用本构造；测试与旧调用方用 [`build_stylesheet_index`]
///（空表 → collect 回退现场求值，语义逐点一致）。
pub fn build_stylesheet_index_with_media(
    stylesheets: &[zero_css_parser::Stylesheet],
    media_ctx: Option<&zero_css_parser::media_query::MediaContext>,
) -> StylesheetIndex {
    let mut index = build_stylesheet_index(stylesheets);
    for (sheet_index, sheet) in index.sheets.iter_mut().zip(stylesheets) {
        fill_media_hits(sheet_index, &sheet.rules, media_ctx);
    }
    index
}

/// 索引候选总条目（全桶族 + 伪元素镜像桶 + 伪元素门桶 + 伪元素顶层门集）。
/// 刀 9z-E walk_ris 形态普查专用：判定块子树是否可能贡献任何候选
///（主 pass 与 pseudo pass 双面零贡献才可整体剔除走查位）。
fn rule_list_index_candidate_total(idx: &RuleListIndex) -> usize {
    let b = &idx.buckets;
    let mut total = b.ids.values().map(Vec::len).sum::<usize>()
        + b.classes.values().map(Vec::len).sum::<usize>()
        + b.tagged.values().map(Vec::len).sum::<usize>()
        + b.universal.len()
        + b.universal_always.len()
        + b.univ_hint_direct.values().map(Vec::len).sum::<usize>()
        + b.univ_hinted_pc_first.values().map(Vec::len).sum::<usize>()
        + b.univ_hinted_pc_last.values().map(Vec::len).sum::<usize>()
        + b.univ_hinted_nth.values().map(Vec::len).sum::<usize>()
        + b.univ_hinted.values().map(Vec::len).sum::<usize>()
        + b.univ_attr.values().map(Vec::len).sum::<usize>()
        + b.hinted
            .values()
            .map(|m| m.values().map(Vec::len).sum::<usize>())
            .sum::<usize>()
        + b.univ_hinted_attr
            .values()
            .map(|m| m.values().map(Vec::len).sum::<usize>())
            .sum::<usize>()
        + b.root_only.len()
        + idx
            .pseudo_by_tail
            .values()
            .map(rule_list_buckets_candidate_total)
            .sum::<usize>()
        + idx
            .pseudo_gate_by_tail
            .values()
            .map(rule_list_buckets_candidate_total)
            .sum::<usize>()
        + idx.pseudo_rule_set.len();
    // 深层嵌套块可能经递归贡献候选（@layer/@container 等条件块）——含嵌套块
    // 的子树不算零贡献（调用方已先按 nested.is_empty() 分流）。
    total += idx.nested.len();
    total
}

/// 单一桶族组的候选总条目（pseudo_by_tail / pseudo_gate_by_tail 值类型）。
fn rule_list_buckets_candidate_total(b: &RuleListBuckets) -> usize {
    b.ids.values().map(Vec::len).sum::<usize>()
        + b.classes.values().map(Vec::len).sum::<usize>()
        + b.tagged.values().map(Vec::len).sum::<usize>()
        + b.universal.len()
        + b.universal_always.len()
        + b.univ_hint_direct.values().map(Vec::len).sum::<usize>()
        + b.univ_hinted_pc_first.values().map(Vec::len).sum::<usize>()
        + b.univ_hinted_pc_last.values().map(Vec::len).sum::<usize>()
        + b.univ_hinted_nth.values().map(Vec::len).sum::<usize>()
        + b.univ_hinted.values().map(Vec::len).sum::<usize>()
        + b.univ_attr.values().map(Vec::len).sum::<usize>()
        + b.hinted
            .values()
            .map(|m| m.values().map(Vec::len).sum::<usize>())
            .sum::<usize>()
        + b.univ_hinted_attr
            .values()
            .map(|m| m.values().map(Vec::len).sum::<usize>())
            .sum::<usize>()
        + b.root_only.len()
}

/// 递归预计算单一规则列表内所有 @media 块的命中表（P124）。
///
/// 本层 @media 块（`media_queries` Some，或 prelude 不可解析的 None）写入命中；
/// 随后**对全部嵌套块类型**（@media 命中时 / @layer、@supports、@container 恒时）
/// 递归下钻——内层规则表的 @media 块同样需要命中表（GitHub CSS 的 @media 大多
/// 嵌在 @layer 内，不下钻则内层 @media 逐元素回退求值，实测热点）。@media 未
/// 命中不下钻：元素走查遇该路径时父层已短路，不会查询内层块。
fn fill_media_hits(
    idx: &mut RuleListIndex,
    rules: &[zero_css_parser::ast::Rule],
    media_ctx: Option<&zero_css_parser::media_query::MediaContext>,
) {
    let RuleListIndex {
        buckets: _,
        pseudo_by_tail: _,
        pseudo_gate_by_tail: _,
        nested,
        media_hits,
        pseudo_rule_set: _,
        bucket_by_rule: _,
        walk_ris,
    } = idx;
    for (ri, block) in nested.iter_mut() {
        let hit = match block.media_queries.as_deref() {
            Some(queries) => media_ctx
                .map(|ctx| {
                    queries
                        .iter()
                        .any(|q| zero_css_parser::media_query::evaluate_media_query(q, ctx))
                })
                .unwrap_or(false),
            // prelude 不可解析的 @media（如含未知媒体特征 `(hover:…)`)：collect 回退
            // 路径 parse→None→空表→any=false，此处同样恒 false——缓存该结果，避免
            // 逐元素 × 逐 pass 重解析（GitHub 页 ~100 块 hover/forced-colors 系热点）。
            // 非 @media 块的条目不会进 @media 分支查询（按 ri 对应）。
            None => false,
        };
        media_hits.insert(*ri, hit);
        // 下钻判据：@media 仅命中时（未命中子树在 collect 侧不可达，不查内层表）；
        // @layer/@supports/@container 恒下钻（其内层 @media 同样需要命中表）。
        let is_media_block = matches!(
            &rules[*ri],
            zero_css_parser::ast::Rule::At(at_rule)
                if at_rule.name.eq_ignore_ascii_case("media")
                    && matches!(at_rule.body, zero_css_parser::ast::AtRuleBody::Block(_))
        );
        let descend = if is_media_block { hit } else { true };
        if descend && let Some(inner_rules) = nested_block_inner_rules(&rules[*ri]) {
            fill_media_hits(&mut block.index, inner_rules, media_ctx);
        }
    }
    // 本轮 media_ctx 已判定不命中的 @media 块从候选走查列表剔除：collect_from_rules
    // 每元素遍历 walk_ris 时无需再对恒 false 的媒体块做查表/匹配；未命中媒体块原本
    // 就不下钻（不产生层注册/候选），剔除后源码序与层序语义不变。
    walk_ris.retain(|&ri| {
        !(matches!(
            &rules[ri],
            zero_css_parser::ast::Rule::At(at_rule)
                if at_rule.name.eq_ignore_ascii_case("media")
                    && matches!(at_rule.body, zero_css_parser::ast::AtRuleBody::Block(_))
        ) && media_hits.get(&ri).copied() == Some(false))
    });
    // 刀 9z-E：walk_ris 块形态普查（At 位扁平化前置取证）。按可剔除性分列：
    // 0=media nested / 1=media flat / 2=media zero（可剔除：主/pseudo 双面零
    // 贡献）/ 3=media no-hit（未预计算，运行期求值）/ 4=sup nested / 5=sup flat
    // / 6=sup zero（可剔除）/ 7=sup false（可剔除，现路径已不下钻）/
    // 8=layer 语句（层序注册副作用）/ 9=layer 块 / 10=container（元素相关）/
    // 11=other。构建期每索引一次（零元素权重；元素权重 = 计数 × elems，
    // walk_ris 每元素重访）。diag 门控外零成本。
    if crate::DFS_DIAG_ON.get().copied() == Some(true) {
        for &ri in walk_ris.iter() {
            let hit_shape = |b: Option<&NestedBlock>| match b {
                Some(b) if b.index.nested.is_empty() => {
                    if rule_list_index_candidate_total(&b.index) == 0 {
                        2 // zero：平子树且全桶族（含 pseudo 面）零条目
                    } else {
                        1 // flat：平子树有候选，仍需逐元素递归
                    }
                }
                _ => 0, // nested：含嵌套块（层注册/条件块），不可剔除
            };
            let counter = match &rules[ri] {
                zero_css_parser::ast::Rule::Layer(lr) if lr.rules.is_empty() => &crate::DFS_DIAG_WR_LAYER_STMT,
                zero_css_parser::ast::Rule::Layer(_) => &crate::DFS_DIAG_WR_LAYER_BLOCK,
                zero_css_parser::ast::Rule::Container(_) => &crate::DFS_DIAG_WR_CONTAINER,
                zero_css_parser::ast::Rule::At(at_rule)
                    if at_rule.name.eq_ignore_ascii_case("media")
                        && matches!(at_rule.body, zero_css_parser::ast::AtRuleBody::Block(_)) =>
                {
                    match media_hits.get(&ri).copied() {
                        Some(true) => match hit_shape(nested.get(&ri)) {
                            2 => &crate::DFS_DIAG_WR_ZERO,
                            1 => &crate::DFS_DIAG_WR_FLAT,
                            _ => &crate::DFS_DIAG_WR_NESTED,
                        },
                        Some(false) => &crate::DFS_DIAG_WR_OTHER, // retain 后不可达（防御位）
                        None => &crate::DFS_DIAG_WR_NOHIT,
                    }
                }
                zero_css_parser::ast::Rule::Supports(_) => match nested.get(&ri).and_then(|b| b.supports_hit) {
                    Some(true) => match hit_shape(nested.get(&ri)) {
                        2 => &crate::DFS_DIAG_WR_SUP_ZERO,
                        1 => &crate::DFS_DIAG_WR_SUP_FLAT,
                        _ => &crate::DFS_DIAG_WR_NESTED,
                    },
                    Some(false) => &crate::DFS_DIAG_WR_SUP_FALSE,
                    None => &crate::DFS_DIAG_WR_OTHER,
                },
                _ => &crate::DFS_DIAG_WR_OTHER,
            };
            counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// 嵌套块规则的内层规则表（@media/@supports 的 At-Block 与 @layer/@container）。
fn nested_block_inner_rules(rule: &zero_css_parser::ast::Rule) -> Option<&[zero_css_parser::ast::Rule]> {
    match rule {
        zero_css_parser::ast::Rule::At(at_rule) => match &at_rule.body {
            zero_css_parser::ast::AtRuleBody::Block(inner_rules) => Some(inner_rules),
            _ => None,
        },
        zero_css_parser::ast::Rule::Layer(layer_rule) => Some(&layer_rule.rules),
        zero_css_parser::ast::Rule::Supports(supports_rule) => Some(&supports_rule.rules),
        zero_css_parser::ast::Rule::Container(container_rule) => Some(&container_rule.rules),
        _ => None,
    }
}

/// 元素在单一规则表内的候选 (规则, 选择器) 集：各主键精确桶 + universal，
/// 按 (规则, 选择器) 升序 = 源码序。collect_from_rules 与测试统计共用。
fn element_candidates(buckets: &RuleListBuckets, doc: &Document, element: NodeId) -> Vec<(usize, usize)> {
    // t-g2b impl-010：候选构建独立计时（与 drain 判定分开归因——构建含祖先提示
    // 枚举 String 克隆+排序，跨 sheet 重复）。
    let cand_diag = crate::DFS_DIAG_ON.get().copied() == Some(true);
    let cand_t = cand_diag.then(std::time::Instant::now);
    let r = element_candidates_inner(buckets, doc, element);
    if let Some(t) = cand_t {
        crate::DFS_DIAG_CAND_BUILD_US.fetch_add(t.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
    }
    r
}

/// 刀 9z-E2：祖先链快照——tag 提示键与 class 键序列（精确大小写 fnv1a64，
/// 与现行逐块重算同值）。walk_ris 命中块逐元素递归每块重走祖先链哈希，缓存后
/// 每元素一次。
struct AncestorProbeSnap {
    node: NodeId,
    tag_hint: HintKey,
    class_keys: Vec<HintKey>,
}

/// 刀 9z-E2：元素探针不变量缓存。49 个命中块（[style-dfs-wrcat] flat=49）的
/// 递归探针每块重复：id/tag String 分配、class 表克隆读、nth 位次 O(兄弟数)、
/// first/last O(兄弟数) Vec 分配、属性名键枚举、祖先链哈希——同一元素全部
/// 共享，缓存后每元素算一次。doc 在单次 compute_styles 内只读（样式重算不
/// 改 DOM），代际计数器在 collect 入口/索引构建递增作失效守卫。
struct ElementProbeCtx {
    id: Option<String>,
    tag: String,
    classes: Vec<String>,
    /// (local 名 fnv1a64_ascii_lower, prefix 全名键（与 local 同值时 None）)
    attr_keys: Vec<(u64, Option<u64>)>,
    nth_index: Option<u32>,
    is_first: bool,
    is_last: bool,
    is_root: bool,
    self_id_key: Option<HintKey>,
    self_class_keys: Vec<HintKey>,
    self_tag_key: Option<HintKey>,
    chain: Vec<AncestorProbeSnap>,
}

thread_local! {
    /// (代际, 元素, 上下文)——同代同元素命中复用，否则重建。
    static ELEMENT_PROBE: std::cell::RefCell<Option<(u64, NodeId, ElementProbeCtx)>> =
        const { std::cell::RefCell::new(None) };
}

/// 探针缓存代际计数器：compute_styles 入口与索引构建各递增一次（任一 doc
/// 状态可能变化的入口都换代，缓存仅在同代内复用）。
static PROBE_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// 刀 9z-E2：换代入口（lib.rs compute_styles 入口 + 索引构建）。
pub(crate) fn bump_probe_generation() {
    PROBE_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

fn build_element_probe_ctx(doc: &Document, element: NodeId) -> ElementProbeCtx {
    let id = doc.get_attribute_str(element, "id").map(|s| s.to_string());
    let tag = element_tag_name(doc, element).unwrap_or_default();
    let classes: Vec<String> = doc
        .get(element)
        .and_then(|n| match &n.kind {
            zero_dom::NodeKind::Element(e) => Some(e.class_list.clone()),
            _ => None,
        })
        .unwrap_or_default();
    let attr_keys: Vec<(u64, Option<u64>)> = doc
        .get(element)
        .and_then(|n| match &n.kind {
            zero_dom::NodeKind::Element(e) => Some(
                e.attributes
                    .iter()
                    .map(|a| {
                        let local_k = fnv1a64_ascii_lower(a.name.local.as_bytes());
                        let full_k = a
                            .name
                            .prefix
                            .as_ref()
                            .map(|p| fnv1a64_ascii_lower(format!("{}:{}", &**p, &*a.name.local).as_bytes()))
                            .filter(|&k| k != local_k);
                        (local_k, full_k)
                    })
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default();
    // 刀 9b nth 先验：元素同 tag 位次（1-indexed；matches_nth_of_type 同语义口径）
    let nth_index: Option<u32> = (|| {
        let tag = element_local_name(doc, element)?;
        let parent = doc.parent_node(element)?;
        let children = doc.children_slice(parent);
        let mut idx = 0u32;
        for &child in children {
            if is_element(doc, child)
                && let Some(child_tag) = element_local_name(doc, child)
                && child_tag.eq_ignore_ascii_case(tag)
            {
                idx += 1;
                if child == element {
                    return Some(idx);
                }
            }
        }
        None
    })();
    // 刀 9 预筛先验：元素为首个/末个元素子（O(1) 兄弟检查，元素不变量）
    let (is_first, is_last) = match doc.parent_node(element) {
        None => (false, false),
        Some(parent) => {
            let kids: Vec<NodeId> = doc
                .child_nodes(parent)
                .into_iter()
                .filter(|&k| matches!(doc.get(k).map(|n| &n.kind), Some(zero_dom::NodeKind::Element(_))))
                .collect();
            (kids.first() == Some(&element), kids.last() == Some(&element))
        }
    };
    let self_class_keys: Vec<HintKey> = classes.iter().map(|cl| (b'c', fnv1a64(cl.as_bytes()))).collect();
    let self_id_key = id.as_ref().map(|id| (b'i', fnv1a64(id.as_bytes())));
    let self_tag_key = if tag.is_empty() {
        None
    } else {
        Some((b't', fnv1a64_ascii_lower(tag.as_bytes())))
    };
    let mut chain: Vec<AncestorProbeSnap> = Vec::new();
    let mut cur = doc.parent_node(element);
    while let Some(a) = cur {
        if let Some(zero_dom::NodeKind::Element(anc)) = doc.get(a).map(|n| &n.kind) {
            chain.push(AncestorProbeSnap {
                node: a,
                tag_hint: (b't', fnv1a64_ascii_lower(anc.local_name().as_bytes())),
                class_keys: anc.class_list.iter().map(|cl| (b'c', fnv1a64(cl.as_bytes()))).collect(),
            });
        }
        cur = doc.parent_node(a);
    }
    ElementProbeCtx {
        id,
        tag,
        classes,
        attr_keys,
        nth_index,
        is_first,
        is_last,
        is_root: is_root_element(doc, element),
        self_id_key,
        self_class_keys,
        self_tag_key,
        chain,
    }
}

/// 刀 9z-E2：探针分发——同代同元素复用缓存上下文，否则重建后走 ctx 化探针体。
/// CELL 借用横跨探针全程安全：探针体不再进入本函数（drain 不探桶，递归探针
/// 在本调用返回后才发生）。
fn element_candidates_inner(buckets: &RuleListBuckets, doc: &Document, element: NodeId) -> Vec<(usize, usize)> {
    let generation = PROBE_GEN.load(std::sync::atomic::Ordering::Relaxed);
    ELEMENT_PROBE.with(|cell| {
        let stale = cell
            .borrow()
            .as_ref()
            .is_none_or(|(g, n, _)| *g != generation || *n != element);
        if stale {
            *cell.borrow_mut() = Some((generation, element, build_element_probe_ctx(doc, element)));
        }
        let slot = cell.borrow();
        let (_, _, ctx) = slot.as_ref().expect("probe ctx installed above");
        element_candidates_with_ctx(buckets, doc, element, ctx)
    })
}

fn element_candidates_with_ctx(
    buckets: &RuleListBuckets,
    doc: &Document,
    _element: NodeId,
    ctx: &ElementProbeCtx,
) -> Vec<(usize, usize)> {
    let cand_diag = crate::DFS_DIAG_ON.get().copied() == Some(true);
    // 刀 9z-E2：元素不变量自缓存上下文取（每元素一次，全部命中块共享）。
    let elem_tag: &str = &ctx.tag;
    let elem_id: Option<&String> = ctx.id.as_ref();
    // class 候选桶按元素 class_list token 精确取（matches_class 同语义：精确串比较）。
    let elem_classes: &[String] = &ctx.classes;
    // 候选 = 各精确桶 + universal，拼接后按 (规则,选择器) 排序即源码序。
    // 桶均为升序有序（构建期排序），候选总量为元素相关选择器数。
    let mut candidates: Vec<(usize, usize)> = Vec::with_capacity(buckets.universal.len() + 16);
    if let Some(id) = elem_id
        && let Some(b) = buckets.ids.get(id)
    {
        if cand_diag {
            crate::DFS_DIAG_SRC_IDS.fetch_add(b.len() as u64, std::sync::atomic::Ordering::Relaxed);
        }
        candidates.extend_from_slice(b);
    }
    for cls in elem_classes {
        if let Some(b) = buckets.classes.get(cls.as_str()) {
            if cand_diag {
                crate::DFS_DIAG_SRC_CLASSES.fetch_add(b.len() as u64, std::sync::atomic::Ordering::Relaxed);
            }
            candidates.extend_from_slice(b);
        }
    }
    if let Some(b) = buckets.tagged.get(elem_tag) {
        if cand_diag {
            crate::DFS_DIAG_SRC_TAGGED.fetch_add(b.len() as u64, std::sync::atomic::Ordering::Relaxed);
        }
        candidates.extend_from_slice(b);
    }
    // P-g2b 第二级：右端键 × 祖先提示桶。提示必要条件在祖先链上（descendant：
    // 任一祖先；child：父 ⊂ 任一祖先）——枚举祖先链全部 (tag, class) 作提示查询
    // 是保守超集，不漏候选；桶与平桶互斥（每选择器恰进一桶）→ 候选无重复不变。
    // 提示复合的其余条件（:hover/[attr]/:has 等）由候选尝试的精确匹配裁决。
    // P-g2b 刀 5：univ_hinted（右端 universal 的提示桶）同走本遍历——tag/class
    // 键既探两级 hinted 外层也探单级 univ_hinted，一次遍历两桶齐探。
    let pre_hinted_len = candidates.len();
    if !buckets.hinted.is_empty() || !buckets.univ_hinted.is_empty() {
        // t-g2b impl-010 刀 1c：两级桶融合单遍探测——祖先链边走边探外层（免提示
        // 枚举 Vec + 排序去重），命中 hint 才对 rkeys 探内层。重复提示（多祖先同
        // class）只多一次外层 miss（便宜），不改候选集。全程零 String 分配（tag
        // 借用 ASCII 小写哈希）。碰撞方向安全：两级键任一层碰撞只会多拿候选
        //（精确匹配拒绝），不改变匹配结果。
        let probe_t = cand_diag.then(std::time::Instant::now);
        let mut rkeys: Vec<HintKey> = Vec::with_capacity(elem_classes.len() + 2);
        if let Some(k) = ctx.self_id_key {
            rkeys.push(k);
        }
        for k in &ctx.self_class_keys {
            rkeys.push(*k);
        }
        if let Some(k) = ctx.self_tag_key {
            rkeys.push(k);
        }
        let mut univ_added: usize = 0;
        // 刀 9z-E2：first/last/nth 先验自缓存取（每元素一次）
        let (elem_is_first, elem_is_last) = (ctx.is_first, ctx.is_last);
        let elem_nth_index: Option<u32> = ctx.nth_index;
        for snap in &ctx.chain {
            {
                let tag_hint = snap.tag_hint;
                if let Some(inner) = buckets.hinted.get(&tag_hint) {
                    probe_hinted_inner(inner, &rkeys, &mut candidates);
                }
                let pre_univ = candidates.len();
                if uh_probing(tag_hint)
                    && let Some(b) = buckets.univ_hinted.get(&tag_hint)
                {
                    // 刀 9z-D4：外层状态分列计数（pass=归一放行/blocked=预筛拦截/
                    // none=无外层需求放行）——[incr-layout] 同期审计面。计数器
                    // 复用 MEDIA_HIT/MISS/EVAL_US（[style-dfs] 行输出）。
                    let (mut n_pass, mut n_blocked, mut n_none) = (0usize, 0usize, 0usize);
                    let diag = crate::DFS_DIAG_ON.get().copied() == Some(true);
                    let anc_class_set: Option<std::collections::HashSet<u64>> = if b.iter().any(|e| e.2.is_some()) {
                        Some(snap.class_keys.iter().map(|k| k.1).collect())
                    } else {
                        None
                    };
                    for (ri, si, outer) in b {
                        if let Some(outers) = outer {
                            let ok_outer = anc_class_set
                                .as_ref()
                                .is_some_and(|s| outers.iter().all(|o| s.contains(o)));
                            if ok_outer {
                                n_pass += 1;
                            } else {
                                n_blocked += 1;
                                continue;
                            }
                        } else {
                            n_none += 1;
                        }
                        candidates.push((*ri, *si));
                    }
                    if diag {
                        crate::DFS_DIAG_MEDIA_HIT.fetch_add(n_pass as u64, std::sync::atomic::Ordering::Relaxed);
                        crate::DFS_DIAG_MEDIA_MISS.fetch_add(n_blocked as u64, std::sync::atomic::Ordering::Relaxed);
                        crate::DFS_DIAG_MEDIA_EVAL_US.fetch_add(n_none as u64, std::sync::atomic::Ordering::Relaxed);
                    }
                }
                // 刀 9 预筛：元素侧先验通过才投候选（miss 免进表）
                if elem_is_first && let Some(b) = buckets.univ_hinted_pc_first.get(&tag_hint) {
                    candidates.extend_from_slice(b);
                }
                if elem_is_last && let Some(b) = buckets.univ_hinted_pc_last.get(&tag_hint) {
                    candidates.extend_from_slice(b);
                }
                // 刀 9b nth 快筛：模式对元素位次不可满足 → 免进表（matches_nth_pattern 同式）
                if let Some(list) = buckets.univ_hinted_nth.get(&tag_hint) {
                    for &(ri, si, pa, pb) in list {
                        let ok = match elem_nth_index {
                            Some(idx) => {
                                let idx = idx as i32;
                                if pa == 0 {
                                    idx == pb
                                } else {
                                    let diff = idx - pb;
                                    if pa > 0 {
                                        diff >= 0 && diff % pa == 0
                                    } else {
                                        diff <= 0 && diff % pa == 0
                                    }
                                }
                            }
                            None => false,
                        };
                        if ok {
                            candidates.push((ri, si));
                        }
                    }
                }
                if let Some(b) = buckets.univ_hint_direct.get(&tag_hint) {
                    candidates.extend_from_slice(b);
                }
                // 刀 9 attr 双门控：祖先 hint 命中 × 元素自身属性名（miss 免候选）
                if let Some(inner) = buckets.univ_hinted_attr.get(&tag_hint) {
                    for (ak, _) in &ctx.attr_keys {
                        if let Some(list) = inner.get(ak) {
                            candidates.extend_from_slice(list);
                        }
                    }
                }
                if cand_diag {
                    univ_added += candidates.len() - pre_univ;
                    let anc_name = doc.get(snap.node).and_then(|n| match &n.kind {
                        NodeKind::Element(e) => Some(e.local_name()),
                        _ => None,
                    });
                    uh_census_cand(tag_hint, candidates.len() - pre_univ, anc_name);
                }
                for ck in &snap.class_keys {
                    let ck = *ck;
                    if let Some(inner) = buckets.hinted.get(&ck) {
                        probe_hinted_inner(inner, &rkeys, &mut candidates);
                    }
                    let pre_univ = candidates.len();
                    if uh_probing(ck)
                        && let Some(b) = buckets.univ_hinted.get(&ck)
                    {
                        for (ri, si, _outer) in b {
                            candidates.push((*ri, *si));
                        }
                    }
                    if elem_is_first && let Some(b) = buckets.univ_hinted_pc_first.get(&ck) {
                        candidates.extend_from_slice(b);
                    }
                    if elem_is_last && let Some(b) = buckets.univ_hinted_pc_last.get(&ck) {
                        candidates.extend_from_slice(b);
                    }
                    // 刀 9b nth 快筛：模式对元素位次不可满足 → 免进表
                    if let Some(list) = buckets.univ_hinted_nth.get(&ck) {
                        for &(ri, si, pa, pb) in list {
                            let ok = match elem_nth_index {
                                Some(idx) => {
                                    let idx = idx as i32;
                                    if pa == 0 {
                                        idx == pb
                                    } else {
                                        let diff = idx - pb;
                                        if pa > 0 {
                                            diff >= 0 && diff % pa == 0
                                        } else {
                                            diff <= 0 && diff % pa == 0
                                        }
                                    }
                                }
                                None => false,
                            };
                            if ok {
                                candidates.push((ri, si));
                            }
                        }
                    }
                    if let Some(b) = buckets.univ_hint_direct.get(&ck) {
                        candidates.extend_from_slice(b);
                    }
                    if let Some(inner) = buckets.univ_hinted_attr.get(&ck) {
                        for (ak, _) in &ctx.attr_keys {
                            if let Some(list) = inner.get(ak) {
                                candidates.extend_from_slice(list);
                            }
                        }
                    }
                    if cand_diag {
                        univ_added += candidates.len() - pre_univ;
                        let cname = doc.get(snap.node).and_then(|n| match &n.kind {
                            NodeKind::Element(e) => e
                                .class_list
                                .iter()
                                .find(|cl| fnv1a64(cl.as_bytes()) == ck.1)
                                .map(|s| s.as_str()),
                            _ => None,
                        });
                        uh_census_cand(ck, candidates.len() - pre_univ, cname);
                    }
                }
            }
        }
        if let Some(t) = probe_t {
            crate::DFS_DIAG_PROBE_US.fetch_add(t.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
        }
        if cand_diag {
            // 刀 5 桶来源细分：SRC_HINTED 收敛为 hinted 桶专属增量（univ 增量归
            // SRC_UNIV_HINTED）——两桶同走一遍历后按增量差分拆分。
            let total_added = candidates.len() - pre_hinted_len;
            crate::DFS_DIAG_SRC_HINTED
                .fetch_add((total_added - univ_added) as u64, std::sync::atomic::Ordering::Relaxed);
            crate::DFS_DIAG_SRC_UNIV_HINTED.fetch_add(univ_added as u64, std::sync::atomic::Ordering::Relaxed);
        }
    }
    // P-g2b 刀 6a：属性需求桶（univ_attr）——枚举元素自身属性名探桶。键 = lower
    // 后 fnv：HTML 文档解析/编程设置的属性 local 已小写，prefix 属性（罕见）补投
    // full 名键（`xlink:href`）覆盖 attr_full_name_eq 的全名匹配路。同一选择器恰
    // 进一键 → 元素多属性多键探测候选无重复不变。
    if !buckets.univ_attr.is_empty() {
        let pre_attr = candidates.len();
        for (local_k, full_k) in &ctx.attr_keys {
            if let Some(b) = buckets.univ_attr.get(local_k) {
                candidates.extend_from_slice(b);
            }
            if let Some(full_k) = full_k {
                if let Some(b) = buckets.univ_attr.get(full_k) {
                    candidates.extend_from_slice(b);
                }
            }
        }
        if cand_diag {
            crate::DFS_DIAG_SRC_UNIV_ATTR.fetch_add(
                (candidates.len() - pre_attr) as u64,
                std::sync::atomic::Ordering::Relaxed,
            );
        }
    }
    if !buckets.root_only.is_empty() && ctx.is_root {
        candidates.extend_from_slice(&buckets.root_only);
    }
    candidates.extend_from_slice(buckets.universal_always.as_slice());
    candidates.extend_from_slice(buckets.universal.as_slice());
    if cand_diag {
        crate::DFS_DIAG_SRC_UNIVERSAL.fetch_add(buckets.universal.len() as u64, std::sync::atomic::Ordering::Relaxed);
    }
    let csort_t = cand_diag.then(std::time::Instant::now);
    candidates.sort_unstable();
    if let Some(t) = csort_t {
        crate::DFS_DIAG_CAND_SORT_US.fetch_add(t.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
    }
    candidates
}

/// hinted 两级桶的内层右端键探测：命中桶拼接候选（源码序由调用方终排序统一保证）。
fn probe_hinted_inner(
    inner: &FastHashMap<HintKey, Vec<(usize, usize)>>,
    rkeys: &[HintKey],
    candidates: &mut Vec<(usize, usize)>,
) {
    for r in rkeys {
        if let Some(b) = inner.get(r) {
            candidates.extend_from_slice(b);
        }
    }
}

impl StylesheetIndex {
    /// [cfg(test)] 索引规模统计：(选择器总条目, universal 条目, class 桶数,
    /// id 桶数, tag 桶数, 递归嵌套块数)。
    #[cfg(test)]
    pub(crate) fn stats(&self) -> (usize, usize, usize, usize, usize, usize) {
        fn walk(idx: &RuleListIndex, acc: &mut (usize, usize, usize, usize, usize, usize)) {
            let b = &idx.buckets;
            acc.0 += b.ids.values().map(Vec::len).sum::<usize>()
                + b.classes.values().map(Vec::len).sum::<usize>()
                + b.tagged.values().map(Vec::len).sum::<usize>()
                + b.universal.len()
                + b.univ_hinted.values().map(Vec::len).sum::<usize>()
                + b.univ_attr.values().map(Vec::len).sum::<usize>()
                + b.univ_hint_direct.values().map(Vec::len).sum::<usize>()
                + b.univ_hinted_pc_first.values().map(Vec::len).sum::<usize>()
                + b.univ_hinted_pc_last.values().map(Vec::len).sum::<usize>()
                + b.univ_hinted_attr
                    .values()
                    .map(|m| m.values().map(Vec::len).sum::<usize>())
                    .sum::<usize>()
                + b.univ_hinted_nth.values().map(Vec::len).sum::<usize>()
                + b.universal_always.len();
            acc.1 += b.universal.len();
            acc.2 += b.classes.len();
            acc.3 += b.ids.len();
            acc.4 += b.tagged.len();
            for nb in idx.nested.values() {
                acc.5 += 1;
                walk(&nb.index, acc);
            }
        }
        let mut acc = (0, 0, 0, 0, 0, 0);
        for sheet in &self.sheets {
            walk(sheet, &mut acc);
        }
        acc
    }

    /// [cfg(test)] 元素在顶层各样式表的候选总数（诊断抽样用）。
    #[cfg(test)]
    pub(crate) fn candidate_count(&self, doc: &Document, element: NodeId) -> usize {
        self.sheets
            .iter()
            .map(|s| element_candidates(&s.buckets, doc, element).len())
            .sum()
    }
}

/// 匹配单个选择器并收集其声明；返回是否匹配。
///
/// 被索引路径（候选选择器）与全量路径（@media 内层）共用，保持收集逻辑单一。
#[allow(clippy::too_many_arguments)]
fn collect_style_rule_decls(
    doc: &Document,
    element: NodeId,
    style_rule: &zero_css_parser::ast::StyleRule,
    selector: &Selector,
    results: &mut Vec<MatchingDecl>,
    current_layer: Option<usize>,
    pseudo: Option<&str>,
) -> bool {
    // pseudo=None: 常规元素匹配；
    // pseudo=Some(name): 仅收集尾部伪元素 == name 的选择器（伪元素声明）。
    // 刀 9z-C3：drain 段内部分层——verify（matches_selector）vs push（声明收集）
    // 分列（[style-dfs] verify_us/push_us），match_ms 下探第三层定向。
    let seg_diag = crate::DFS_DIAG_ON.get().copied() == Some(true);
    let verify_t = seg_diag.then(std::time::Instant::now);
    let matched = match pseudo {
        None => matches_selector(doc, element, selector),
        Some(name) => matches_selector_for_pseudo(doc, element, selector, name),
    };
    if let Some(t) = verify_t {
        crate::DFS_DIAG_VERIFY_US.fetch_add(t.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
    }
    if !matched {
        return false;
    }
    let push_t = seg_diag.then(std::time::Instant::now);
    push_style_rule_decls(style_rule, selector, results, current_layer);
    if let Some(t) = push_t {
        crate::DFS_DIAG_PUSH_US.fetch_add(t.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
    }
    true
}

/// 将已命中 Style 规则的声明推入收集结果（specificity 按命中选择器计）。
/// 45 号 M1 起 [`collect_host_declarations_with_media`] 与常规收集共用此出栈路径，
/// 保证 justify-all 双声明展开等收集层语义两边一致。
/// k272：入口 `results.len()` 快照为 `rule_seq`（同规则同值；选择器多次命中即
/// 多次出栈，各自成组——cascade 每个命中＝独立声明组）。
fn push_style_rule_decls(
    style_rule: &zero_css_parser::ast::StyleRule,
    selector: &Selector,
    results: &mut Vec<MatchingDecl>,
    current_layer: Option<usize>,
) {
    let spec = zero_css_parser::selector::specificity(selector);
    let rule_seq = results.len() as u32;
    for decl in &style_rule.declarations {
        // CSS Text 3 §7.1：`text-align: justify-all` = justify +
        // text-align-last: justify（末行也两端对齐）。在 declaration 收集层
        // 展开为两个 author declaration，使 cascade 把两者都当 author declaration。
        // apply 层单点特判会被 cascade「text-align-last 无 author declaration →
        // 继承 parent Auto」覆盖（R956 根因）；R955 已让存储路径消费 text-align-last。
        if decl.property.eq_ignore_ascii_case("text-align") && decl.value.trim().eq_ignore_ascii_case("justify-all") {
            results.push((
                "text-align".to_string(),
                "justify".to_string(),
                decl.important,
                spec,
                current_layer,
                rule_seq,
            ));
            results.push((
                "text-align-last".to_string(),
                "justify".to_string(),
                decl.important,
                spec,
                current_layer,
                rule_seq,
            ));
        } else {
            results.push((
                decl.property.clone(),
                decl.value.clone(),
                decl.important,
                spec,
                current_layer,
                rule_seq,
            ));
        }
    }
}

/// R4246：注册层名到层索引（首次出现序；已注册名返回既有索引）。
fn register_layer_name(
    layer_map: &mut std::collections::HashMap<String, usize>,
    layer_counter: &mut usize,
    name: &str,
) -> usize {
    if let Some(&idx) = layer_map.get(name) {
        return idx;
    }
    let idx = *layer_counter;
    *layer_counter += 1;
    layer_map.insert(name.to_string(), idx);
    idx
}

/// P124：候选流单条消费——定位候选 (ri, si) 指向的 Style 规则并尝试第 si 个
/// 选择器；同规则命中一次后其余选择器跳过（旧全量走查的 last_matched_rule 语义）。
#[allow(clippy::too_many_arguments)]
#[inline]
fn drain_style_candidate(
    rules: &[zero_css_parser::ast::Rule],
    doc: &Document,
    element: NodeId,
    (ri, si): (usize, usize),
    bucket: u8,
    results: &mut Vec<MatchingDecl>,
    current_layer: Option<usize>,
    pseudo: Option<&str>,
    last_matched_rule: &mut usize,
) {
    let Some(zero_css_parser::ast::Rule::Style(style_rule)) = rules.get(ri) else {
        return;
    };
    // t-g2b impl-010：命中计数诊断（候选拒绝率 = (cands-matched)/cands）。
    let cand_diag = crate::DFS_DIAG_ON.get().copied() == Some(true);
    let matched = ri != *last_matched_rule
        && if (bucket == crate::B_UNIVERSAL_ALWAYS || bucket == crate::B_UNIV_HINT_DIRECT)
            && pseudo.is_none()
            // bucket_by_rule 为 per-rule 单值：同规则多选择器跨桶时桶标签不可信，
            // 直判仅对单选择器规则生效（多选择器回落全匹配路径，无损正确性）
            && style_rule.selectors.len() == 1
        {
            // 刀 7/8：裸 `*` 与直判充分型——匹配恒真，免 matches_selector；声明
            // 照常出栈（specificity/级联序不受影响）。pseudo 臂不入（裸 `*` 无尾）。
            push_style_rule_decls(style_rule, &style_rule.selectors[si], results, current_layer);
            true
        } else {
            collect_style_rule_decls(
                doc,
                element,
                style_rule,
                &style_rule.selectors[si],
                results,
                current_layer,
                pseudo,
            )
        };
    if cand_diag && matched {
        crate::DFS_DIAG_WALK_HITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        crate::DFS_DIAG_BHITS[(bucket & 15) as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if bucket == crate::B_UNIV_HINTED
            && let Some(zero_css_parser::ast::Rule::Style(sr)) = rules.get(ri)
            && let Some(hint) = selector_univ_hint(&sr.selectors[si])
        {
            uh_census_hit(hint);
            // 刀 9z-D：命中选择器文本聚合（桶内规则形态第三层探针）
            let sel_text = format!("{:?}", sr.selectors[si]);
            uh_census_sel(hint, sel_text);
        }
    }
    if matched {
        *last_matched_rule = ri;
    }
}

/// 递归从规则中收集匹配的声明。
///
/// `current_layer` 为 `None` 表示未分层的声明，`Some(idx)` 表示当前级联层索引。
/// `layer_counter` 在遇到 `@layer` 规则时递增，用于分配层索引。
#[allow(clippy::too_many_arguments)]
fn collect_from_rules(
    doc: &Document,
    element: NodeId,
    rules: &[zero_css_parser::ast::Rule],
    index: Option<&RuleListIndex>,
    results: &mut Vec<MatchingDecl>,
    media_ctx: Option<&zero_css_parser::media_query::MediaContext>,
    container_ctx: Option<&ContainerContext>,
    current_layer: Option<usize>,
    layer_counter: &mut usize,
    layer_map: &mut std::collections::HashMap<String, usize>,
    pseudo: Option<&str>,
) {
    // R4024（CSS2 §6.4.1 源码顺序 + CSS Cascading 5 §6.4）：单趟源码序遍历。旧实现
    // 先收集全部顶层 Style 规则、再单独遍历 At 规则——@media 块内规则的级联位置被
    // 推到所有顶层规则之后，违反源码顺序（at-media-001：`@media all { .t2 { red } }`
    // 在前、`.t2 { green }` 在后，后者应胜出，旧实现前者胜出）。合并走查：候选流
    //（P11：id/class/tag 三桶按元素键取 + universal，各按 (规则,选择器) 有序）与
    // 规则流按规则下标归并，At 规则在其源码位置原位递归，声明收集顺序 = 真实源码顺序。
    // 索引候选：元素 id/class_list/tag 的精确桶 + 通用桶（无主键的选择器）。
    // 每个选择器只进一个桶（主键唯一）→ 候选无重复。
    // 同规则多选择器匹配时只收集一次（原语义 break）。
    match index {
        Some(idx) => {
            // P124（性能）：pseudo pass 候选源 = 伪元素尾规则镜像桶——只有含伪元素
            // 尾选择器的规则可能匹配（matches_selector_for_pseudo 尾部精判同源）。
            // OPTIMIZATION：伪元素选择器的匹配主体 = 去伪元素尾的复合选择器
            //（CSS Selectors 4 §pseudo-elements，
            // https://drafts.csswg.org/selectors-4/#pseudo-elements），按主体键
            // 预分桶后候选必含于镜像桶，逐元素构建全量候选再 retain 属纯浪费
            //——github.com 每探测 ~1.2k 候选构建+排序 × 每元素 ~7 探测，实测
            // 伪元素段 97% 时间耗在候选构建上；尾部精判仍由匹配权威裁决，
            // 语义逐点不变。
            // P-g2b：pseudo pass 候选源 = 按尾名分区桶（键 = 基础名，函数伪元素
            // 去参）；无该尾规则 → 空候选（层序注册走查不受影响）。尾部精判仍由
            // matches_selector_for_pseudo 权威裁决（(*) 通配与方向槽位等价在同
            // 基础名桶内裁决，域不变）。
            let candidates = if let Some(pseudo_name) = pseudo {
                let empty = RuleListBuckets::default();
                let key = match pseudo_name.split_once('(') {
                    Some((base, _)) => base,
                    None => pseudo_name,
                };
                let table = if PSEUDO_GATE_ONLY.with(|c| c.get()) {
                    &idx.pseudo_gate_by_tail
                } else {
                    &idx.pseudo_by_tail
                };
                // 刀 9z-C2：probe/drain 分段计时——[style-dfs] walk_us 全在
                // collect_matching_declarations，分段定谳下探点（桶收集 vs 候选
                // 验证+声明收集）。嵌套 @media 递归累计守恒。
                let probe_t = if crate::DFS_DIAG_ON.get().copied() == Some(true) {
                    Some(std::time::Instant::now())
                } else {
                    None
                };
                let c = element_candidates(table.get(key).unwrap_or(&empty), doc, element);
                if let Some(t) = probe_t {
                    crate::DFS_DIAG_PROBE_US
                        .fetch_add(t.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
                }
                c
            } else {
                let probe_t = if crate::DFS_DIAG_ON.get().copied() == Some(true) {
                    Some(std::time::Instant::now())
                } else {
                    None
                };
                let c = element_candidates(&idx.buckets, doc, element);
                if let Some(t) = probe_t {
                    crate::DFS_DIAG_PROBE_US
                        .fetch_add(t.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
                }
                c
            };
            // t-g2b impl-010：walk 候选总量诊断（DFS_DIAG_WALK_CANDS 门控累积）。
            if crate::DFS_DIAG_ON.get().copied() == Some(true) {
                crate::DFS_DIAG_WALK_CANDS.fetch_add(candidates.len() as u64, std::sync::atomic::Ordering::Relaxed);
            }
            let mut last_matched_rule = usize::MAX;
            let mut ci = 0usize; // 候选流游标
            // 刀 9z-C2：drain 段计时（候选消费 = matches_selector 验证 + 声明收集
            // + @media 递归；probe 段已单独计）。递归子级 probe/drain 累计守恒。
            let drain_t = if crate::DFS_DIAG_ON.get().copied() == Some(true) {
                Some(std::time::Instant::now())
            } else {
                None
            };
            // 刀 9z-C5：walk_ris 量级计数（At 位遍历成本第四层下探）。
            if crate::DFS_DIAG_ON.get().copied() == Some(true) {
                crate::DFS_DIAG_WALKRIS_LEN.fetch_add(idx.walk_ris.len() as u64, std::sync::atomic::Ordering::Relaxed);
            }
            let mut _k233at = 0usize;
            for &ri in &idx.walk_ris {
                if !matches!(rules[ri], zero_css_parser::ast::Rule::Style(_),) {
                    _k233at += 1;
                }
                while ci < candidates.len() && candidates[ci].0 < ri {
                    drain_style_candidate(
                        rules,
                        doc,
                        element,
                        candidates[ci],
                        idx.bucket_by_rule.get(candidates[ci].0).copied().unwrap_or(B_OTHER),
                        results,
                        current_layer,
                        pseudo,
                        &mut last_matched_rule,
                    );
                    ci += 1;
                }
                let rule = &rules[ri];
                match rule {
                    zero_css_parser::ast::Rule::Style(_) => {}
                    zero_css_parser::ast::Rule::At(at_rule) => {
                        if let zero_css_parser::ast::AtRuleBody::Block(inner_rules) = &at_rule.body {
                            if at_rule.name.eq_ignore_ascii_case("media") {
                                // @media 规则：需要评估媒体条件
                                // 逗号分隔的查询表示 OR 关系——任一匹配即通过
                                // P11：查询列表随索引预解析（NestedBlock.media_queries），
                                // 此处仅做布尔求值；索引缺失（无嵌套表的防御分支）回退
                                // 现场解析，语义不变。
                                if let Some(ctx) = media_ctx {
                                    // P124：@media 命中预计算（build_stylesheet_index_with_media
                                    // 填充，每帧一次）；未预计算（空表/旧调用方）回退现场求值，
                                    // 语义与旧 clone 版逐点相同。
                                    let hit = match idx.media_hits.get(&ri) {
                                        Some(hit) => {
                                            // 刀 9z-C4：@media 求值分段（预计算命中/miss
                                            // 现场求值审计——drain 主体下探第四层）。
                                            if crate::DFS_DIAG_ON.get().copied() == Some(true) {
                                                crate::DFS_DIAG_MEDIA_HIT
                                                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                            }
                                            *hit
                                        }
                                        None => {
                                            let eval_t = if crate::DFS_DIAG_ON.get().copied() == Some(true) {
                                                Some(std::time::Instant::now())
                                            } else {
                                                None
                                            };
                                            if crate::DFS_DIAG_ON.get().copied() == Some(true) {
                                                crate::DFS_DIAG_MEDIA_MISS
                                                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                            }
                                            let hit = match idx.nested.get(&ri).and_then(|b| b.media_queries.as_deref())
                                            {
                                                Some(queries) => queries.iter().any(|q| {
                                                    zero_css_parser::media_query::evaluate_media_query(q, ctx)
                                                }),
                                                None => {
                                                    zero_css_parser::media_query::parse_media_query(&at_rule.prelude)
                                                        .unwrap_or_default()
                                                        .iter()
                                                        .any(|q| {
                                                            zero_css_parser::media_query::evaluate_media_query(q, ctx)
                                                        })
                                                }
                                            };
                                            if let Some(t) = eval_t {
                                                crate::DFS_DIAG_MEDIA_EVAL_US.fetch_add(
                                                    t.elapsed().as_micros() as u64,
                                                    std::sync::atomic::Ordering::Relaxed,
                                                );
                                            }
                                            hit
                                        }
                                    };
                                    // P124：pseudo pass 额外要求子树含伪元素尾规则
                                    //（has_pseudo 预计算）——两者皆无则候选与副作用
                                    // 皆空，整棵跳过。被跳过的块不贡献候选，层号仅以
                                    // 相对序参与级联，删除非伪块不改变候选间相对序 →
                                    // 结果逐点一致。
                                    // P124/DEF-1：该论证只覆盖候选，不覆盖层名首次
                                    // 注册副作用（R4246，layer_map 每次 collect 新建
                                    // 无跨 pass 补偿）——含 `@layer` 子树必须照常下钻
                                    //（has_pseudo || contains_layer），保注册序与
                                    // merge-base 一致。
                                    // 索引缺失（防御分支无 has_pseudo）保持旧递归。
                                    let pseudo_subtree_possible = pseudo.is_none()
                                        || idx
                                            .nested
                                            .get(&ri)
                                            .map(|b| b.has_pseudo || b.contains_layer)
                                            .unwrap_or(true);
                                    if hit && pseudo_subtree_possible {
                                        let nested_index = idx.nested.get(&ri).map(|b| &b.index);
                                        collect_from_rules(
                                            doc,
                                            element,
                                            inner_rules,
                                            nested_index,
                                            results,
                                            media_ctx,
                                            container_ctx,
                                            current_layer,
                                            layer_counter,
                                            layer_map,
                                            pseudo,
                                        );
                                    }
                                }
                                // 没有 media_ctx 时，@media 规则不应用（安全默认值）
                            } else {
                                // 非 @media 的通用 AtRule（@charset/@foo/@unknown 等）：未知 at-rule
                                // 的 body **不得**作为样式应用（CSS：未知 at-rule 整体忽略，body 不
                                // 参与 cascade）。@supports/@container/@layer 等已知条件 at-rule 各有
                                // 专属 Rule 变体与处理分支（见下方 match），不进此通用 At 分支。
                                // 旧实现对未知 at-rule body 无条件递归→body 内规则泄漏应用
                                //（driving: at-rule-013 `@foo { #block { background: red; } }`）。
                            }
                        }
                    }
                    zero_css_parser::ast::Rule::Keyframes(_) => {
                        // @keyframes 规则不参与样式匹配，跳过
                    }
                    zero_css_parser::ast::Rule::Layer(layer_rule) => {
                        // R4246（CSS Cascade 5 §6.4）：层序 = 层名首次出现序。语句
                        //（`@layer foo, bar;`，parser 输出 name="foo,bar"、rules=[]）与命名空块
                        // 只注册名序不递归；命名块按注册索引，匿名块按计数器。旧实现按块
                        // 出现序分配且无视语句 → layer-media-toggle 的 foo,bar 序被无视，
                        // foo(red) 反胜 bar(green)。
                        if layer_rule.rules.is_empty() {
                            if layer_rule.name.is_empty() {
                                *layer_counter += 1; // 匿名空层也占层序位
                            } else {
                                for name in layer_rule.name.split(',') {
                                    let name = name.trim();
                                    if !name.is_empty() {
                                        register_layer_name(layer_map, layer_counter, name);
                                    }
                                }
                            }
                        } else {
                            let layer_idx = if layer_rule.name.is_empty() {
                                let idx = *layer_counter;
                                *layer_counter += 1;
                                idx
                            } else {
                                register_layer_name(layer_map, layer_counter, layer_rule.name.trim())
                            };
                            collect_from_rules(
                                doc,
                                element,
                                &layer_rule.rules,
                                // P11：内层规则表随索引树预分桶
                                idx.nested.get(&ri).map(|b| &b.index),
                                results,
                                media_ctx,
                                container_ctx,
                                Some(layer_idx),
                                layer_counter,
                                layer_map,
                                pseudo,
                            );
                        }
                    }
                    zero_css_parser::ast::Rule::Import(_) => {
                        // @import 规则不参与样式匹配，跳过（实际导入由引擎处理）
                    }
                    zero_css_parser::ast::Rule::Supports(supports_rule) => {
                        // @supports 规则：评估条件，条件为真时递归进入。
                        // P124：条件元素无关，优先查索引构造时预计算结果（构造点见
                        // build_rule_list_index @supports 分支）；索引缺失（防御分支）
                        // 回退现场求值，语义不变。pseudo pass 另要求子树含伪元素尾
                        // 规则（has_pseudo 门，与 @media 分支同论证：被跳过子树不
                        // 贡献候选，非伪块删除不改变候选相对序；含 @layer 子树因
                        // R4246 首现注册副作用必须照常下钻，析取式
                        // has_pseudo || contains_layer，见 NestedBlock.contains_layer）。
                        let block = idx.nested.get(&ri);
                        let supports_hit = block
                            .and_then(|b| b.supports_hit)
                            .unwrap_or_else(|| evaluate_supports_condition(&supports_rule.condition));
                        let pseudo_subtree_possible =
                            pseudo.is_none() || block.map(|b| b.has_pseudo || b.contains_layer).unwrap_or(true);
                        if supports_hit && pseudo_subtree_possible {
                            collect_from_rules(
                                doc,
                                element,
                                &supports_rule.rules,
                                // P11：内层规则表随索引树预分桶
                                block.map(|b| &b.index),
                                results,
                                media_ctx,
                                container_ctx,
                                current_layer,
                                layer_counter,
                                layer_map,
                                pseudo,
                            );
                        }
                    }
                    zero_css_parser::ast::Rule::Container(container_rule) => {
                        // @container 规则：基于 ContainerContext 评估容器条件
                        if evaluate_container_condition(container_rule, container_ctx) {
                            collect_from_rules(
                                doc,
                                element,
                                &container_rule.rules,
                                // P11：内层规则表随索引树预分桶
                                idx.nested.get(&ri).map(|b| &b.index),
                                results,
                                media_ctx,
                                container_ctx,
                                current_layer,
                                layer_counter,
                                layer_map,
                                pseudo,
                            );
                        }
                    }
                    zero_css_parser::ast::Rule::FontFace(_) => {
                        // @font-face 规则不参与样式匹配（自定义字体加载由 reftest/webview
                        // 调用方在渲染前从 CSS 提取并注入 FontLoader），跳过。
                    }
                    zero_css_parser::ast::Rule::FontFeatureValues(_) => {
                        // 文档级 font feature alias 由 StyleSystem 预扫描解析，不参与选择器匹配。
                    }
                    zero_css_parser::ast::Rule::Page(_) => {
                        // @page 规则不参与元素级样式匹配（页尺寸为文档级，由 render pipeline
                        // 从 CSS 提取并注入 print 分页），跳过。
                    }
                    zero_css_parser::ast::Rule::Property(_) => {
                        // @property 规则不参与元素级选择器匹配（注册的自定义属性初值由
                        // `compute_styles` 预扫描注入 `registered_properties`，在 var() 解析时
                        // 作兜底默认值），跳过。
                    }
                    zero_css_parser::ast::Rule::CounterStyle(_) => {
                        // @counter-style 规则不参与元素级选择器匹配（计数系统由 list-style
                        // 消费层从 CSS 提取并注入），跳过。
                    }
                    zero_css_parser::ast::Rule::PositionTry(_) => {
                        // @position-try 规则不参与元素级选择器匹配（fallback 声明由
                        // position fallback 应用面消费，当前 CSSOM wire 读面），跳过。
                    }
                    zero_css_parser::ast::Rule::FontPaletteValues(_) => {
                        // @font-palette-values 规则不参与元素级选择器匹配（调色板描述符
                        // 由字体调色板消费面使用，当前 CSSOM wire 读面），跳过。
                    }
                    zero_css_parser::ast::Rule::Function(_) => {
                        // @function 规则不参与元素级选择器匹配（k109：注册表由
                        // StyleSystem 预扫描填充，4.755 替换站消费），跳过。
                    }
                }
            }
            crate::DFS_DIAG_AT_RULES.fetch_add(_k233at as u64, std::sync::atomic::Ordering::Relaxed);
            // 最后一个 At 规则之后的 Style 候选余量
            while ci < candidates.len() {
                drain_style_candidate(
                    rules,
                    doc,
                    element,
                    candidates[ci],
                    idx.bucket_by_rule.get(candidates[ci].0).copied().unwrap_or(B_OTHER),
                    results,
                    current_layer,
                    pseudo,
                    &mut last_matched_rule,
                );
                ci += 1;
            }
            if let Some(t) = drain_t {
                crate::DFS_DIAG_DRAIN_US
                    .fetch_add(t.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
            }
        }
        None => {
            // 无索引（@media 内层规则）：全量遍历（旧行为，源码序天然成立）
            for rule in rules {
                if let zero_css_parser::ast::Rule::Style(style_rule) = rule {
                    for selector in &style_rule.selectors {
                        if collect_style_rule_decls(doc, element, style_rule, selector, results, current_layer, pseudo)
                        {
                            break; // 一个选择器匹配就够了
                        }
                    }
                } else {
                    self_at_rule_dispatch(
                        doc,
                        element,
                        rule,
                        results,
                        media_ctx,
                        container_ctx,
                        current_layer,
                        layer_counter,
                        layer_map,
                        pseudo,
                    );
                }
            }
        }
    }
}

/// 无索引路径的 At 规则分派（@media 内层 / @layer / @supports / @container 递归复用）。
/// 仅处理非 Style 规则；Style 规则由调用方全量遍历处理（源码序）。
#[allow(clippy::too_many_arguments)]
fn self_at_rule_dispatch(
    doc: &Document,
    element: NodeId,
    rule: &zero_css_parser::ast::Rule,
    results: &mut Vec<MatchingDecl>,
    media_ctx: Option<&zero_css_parser::media_query::MediaContext>,
    container_ctx: Option<&ContainerContext>,
    current_layer: Option<usize>,
    layer_counter: &mut usize,
    layer_map: &mut std::collections::HashMap<String, usize>,
    pseudo: Option<&str>,
) {
    match rule {
        zero_css_parser::ast::Rule::Style(_) => {}
        zero_css_parser::ast::Rule::At(at_rule) => {
            if let zero_css_parser::ast::AtRuleBody::Block(inner_rules) = &at_rule.body {
                if at_rule.name.eq_ignore_ascii_case("media") {
                    if let Some(ctx) = media_ctx
                        && let Some(queries) = zero_css_parser::media_query::parse_media_query(&at_rule.prelude)
                        && queries
                            .iter()
                            .any(|q| zero_css_parser::media_query::evaluate_media_query(q, ctx))
                    {
                        collect_from_rules(
                            doc,
                            element,
                            inner_rules,
                            None,
                            results,
                            media_ctx,
                            container_ctx,
                            current_layer,
                            layer_counter,
                            layer_map,
                            pseudo,
                        );
                    }
                }
            }
        }
        zero_css_parser::ast::Rule::Layer(layer_rule) => {
            // R4246：同上——语句/空块注册名序，命名块查注册表，匿名块走计数器。
            if layer_rule.rules.is_empty() {
                if layer_rule.name.is_empty() {
                    *layer_counter += 1;
                } else {
                    for name in layer_rule.name.split(',') {
                        let name = name.trim();
                        if !name.is_empty() {
                            register_layer_name(layer_map, layer_counter, name);
                        }
                    }
                }
            } else {
                let layer_idx = if layer_rule.name.is_empty() {
                    let idx = *layer_counter;
                    *layer_counter += 1;
                    idx
                } else {
                    register_layer_name(layer_map, layer_counter, layer_rule.name.trim())
                };
                collect_from_rules(
                    doc,
                    element,
                    &layer_rule.rules,
                    None,
                    results,
                    media_ctx,
                    container_ctx,
                    Some(layer_idx),
                    layer_counter,
                    layer_map,
                    pseudo,
                );
            }
        }
        zero_css_parser::ast::Rule::Supports(supports_rule) => {
            if evaluate_supports_condition(&supports_rule.condition) {
                collect_from_rules(
                    doc,
                    element,
                    &supports_rule.rules,
                    None,
                    results,
                    media_ctx,
                    container_ctx,
                    current_layer,
                    layer_counter,
                    layer_map,
                    pseudo,
                );
            }
        }
        zero_css_parser::ast::Rule::Container(container_rule)
            if evaluate_container_condition(container_rule, container_ctx) =>
        {
            collect_from_rules(
                doc,
                element,
                &container_rule.rules,
                None,
                results,
                media_ctx,
                container_ctx,
                current_layer,
                layer_counter,
                layer_map,
                pseudo,
            );
        }
        _ => {}
    }
}

mod supports;
#[cfg(test)]
mod tests;
