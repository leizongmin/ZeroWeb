//! 表单控件激活事务所需的纯 DOM 查询。

use super::*;

/// details 首个 summary 激活所需状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryActivationSnapshot {
    /// owning details 的唯一选择器。
    pub details_selector: String,
    /// 激活前 open 状态。
    pub open: bool,
}

/// 解析 summary 默认动作；仅 details 的首个 summary 元素子可激活。
/// https://html.spec.whatwg.org/multipage/interactive-elements.html#the-summary-element
pub fn summary_activation_snapshot(html: &str, selector: &str) -> Option<SummaryActivationSnapshot> {
    let doc = parse_html(html);
    let summary = find_by_selector(&doc, selector)?;
    if element_local_name(&doc, summary) != "summary" {
        return None;
    }
    let details = doc.parent_node(summary)?;
    if element_local_name(&doc, details) != "details" {
        return None;
    }
    let first_summary = doc
        .child_nodes(details)
        .iter()
        .copied()
        .find(|child| element_local_name(&doc, *child) == "summary")?;
    if first_summary != summary {
        return None;
    }
    Some(SummaryActivationSnapshot {
        details_selector: unique_selector_for_node(&doc, details)?,
        open: doc.get_attribute(details, "open").is_some(),
    })
}

/// 返回 owner 为指定 form 的 listed controls 唯一选择器，保持文档序。
/// https://html.spec.whatwg.org/multipage/forms.html#category-listed
///
/// FV M3：`input[type=image]` 排除（WPT form-requestsubmit 的 oracle——
/// "<input type=image> is not in form.elements"，与 Chromium 一致）。
///
/// 刀k469：`rangegroup` 入 listed 集（OpenUI enhanced-range tentative 语料——
/// 外部 `form=` 关联组入 form.elements；listed-but-not-submittable，FormData
/// 成功控件列表不含本 tag，shim `_formControlTags` part05 同步）。
pub fn form_control_selectors(html: &str, form_selector: &str) -> Vec<String> {
    let doc = parse_html(html);
    form_control_selectors_doc(&doc, form_selector)
}

/// [`form_control_selectors`] 的 doc 版（js-dom M1 L2 R102：调用方经
/// `with_query_doc_live_aware` 供 doc——live 读 or 快照缓存）。
pub fn form_control_selectors_doc(doc: &Document, form_selector: &str) -> Vec<String> {
    let Some(form) = find_by_selector(doc, form_selector) else {
        return Vec::new();
    };
    if element_local_name(doc, form) != "form" {
        return Vec::new();
    }
    doc.collect_descendants(doc.root())
        .into_iter()
        .filter(|node| {
            let tag = element_local_name(doc, *node);
            matches!(
                tag,
                "button" | "fieldset" | "input" | "object" | "output" | "rangegroup" | "select" | "textarea"
            ) && form_owner_node(doc, *node) == Some(form)
                && !(tag == "input"
                    && doc
                        .get_attribute(*node, "type")
                        .is_some_and(|value| value.eq_ignore_ascii_case("image")))
        })
        .filter_map(|node| unique_selector_for_node(doc, node))
        .collect()
}

/// 解析期 form 元素指针关联查询：控件的 owner form 唯一选择器（无关联返空串）。
/// 供 shim `.form` getter 在本地 form 属性/祖先两路落空后的兜底——指针位覆盖
/// 表格 foster-parented `<form>`（form 是 table 的兄弟，非控件祖先）与被隐式闭合
/// `<form>` 的指针残留（HTML §13.2.4.4 form element pointer）。form 属性与祖先
/// 关联 shim 本地已判（`_zwFormGet`），本桥仅补指针位。
pub fn parse_form_owner_selector_doc(doc: &Document, control_selector: &str) -> String {
    let Some(control) = find_by_selector(doc, control_selector) else {
        return String::new();
    };
    let Some(owner) = form_owner_node(doc, control) else {
        return String::new();
    };
    unique_selector_for_node(doc, owner).unwrap_or_default()
}

/// 解析期 parent 唯一选择器：控件在解析树中父节点的唯一选择器（无父返空串）。
/// 供 shim 指针关联的 reset-on-move 门——指针关联（foster 非祖先位）只在控件
/// 未被脚本移动时成立：任何 insertion/removing/moving steps 触发的
/// "reset the form owner" 都使非祖先指针关联失效（不满足「owner 是变更后最近
/// form 祖先」早退条件）。live parent 选择器与解析期 parent 不一致即视为已重置。
/// https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#form-owner
pub fn parse_form_parent_selector_doc(doc: &Document, control_selector: &str) -> String {
    let Some(control) = find_by_selector(doc, control_selector) else {
        return String::new();
    };
    let Some(parent) = doc.parent_node(control) else {
        return String::new();
    };
    unique_selector_for_node(doc, parent).unwrap_or_default()
}

/// 返回目标 radio 同组中当前 checked 项的唯一选择器。
///
/// 无 name 的 radio 只与自身成组；无选中项返回 `None`。
/// https://html.spec.whatwg.org/multipage/input.html#radio-button-group
pub fn checked_radio_group_selector(html: &str, target_selector: &str) -> Option<String> {
    let doc = parse_html(html);
    let target = find_by_selector(&doc, target_selector)?;
    if !is_radio_node(&doc, target) {
        return None;
    }
    let name = doc.get_attribute(target, "name");
    doc.query_selector_all(doc.root(), "input[type=radio]")
        .into_iter()
        .filter(|node| {
            if name.is_none() {
                *node == target
            } else {
                doc.get_attribute(*node, "name") == name
            }
        })
        .find(|node| doc.get_attribute(*node, "checked").is_some())
        .and_then(|node| unique_selector_for_node(&doc, node))
}

fn is_radio_node(doc: &Document, node: NodeId) -> bool {
    doc.get(node).is_some_and(|node| match &node.kind {
        NodeKind::Element(element) => {
            element.local_name().eq_ignore_ascii_case("input")
                && element
                    .get_attribute("type")
                    .is_some_and(|value| value.eq_ignore_ascii_case("radio"))
        }
        _ => false,
    })
}
