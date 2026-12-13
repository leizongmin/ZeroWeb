//! Document 表单状态伪类判定 —— 拆自 `mod.rs`（rule 5 单文件 <2000 行，R3280）。
//!
//! 本模块为 [`super::Document`] 的表单状态面（`:disabled`/`:enabled`/`:read-write`/
//! `:read-only`/`:placeholder-shown`/`:indeterminate`/`:default` 的权威判定）。R3277-R3279
//! 为闭合 DOM 选择器与 style-system CSS 的一致性，把表单状态伪类逻辑提升为 Document 权威
//! 方法（DOM `query.rs` `element_matches_selector` 与 style-system matcher 共享之）。
//!
//! 作为 `document` 模块的**子模块**，可访问 [`super::Document`] 的私有字段（`nodes`）与
//! `mod.rs` 的私有查询助手（`parent_element_node` 等）——Rust 隐私规则：私有项对定义模块及
//! 其后代可见，故无需任何可见性改动（行为不变重组，镜像 R3164 `shadow.rs` 拆分模式）。

use crate::node::{NodeId, NodeKind};

use super::Document;

impl Document {
    /// `:disabled` 的权威判定（HTML spec §4.10.18「禁用」概念）。
    ///
    /// 表单控件（button/input/select/textarea/option/optgroup）在以下任一情形被视为禁用：
    /// ① 自身带 `disabled` 布尔属性；② `<option>`/`<optgroup>` 落入 select/optgroup
    /// 边界集传播（见 [`Self::option_boundary_disabled`]）；③ 位于带 `disabled` 属性的
    /// `<fieldset>` 内（spec：首个 `<legend>` 内豁免，且豁免仅对**该** fieldset 生效——
    /// 豁免后继续上行，更外层 disabled fieldset 仍禁用）。边界集模型与 s212 语料验证过的
    /// JS shim `_zwFeDisabled` 参考模型一致
    ///（https://html.spec.whatwg.org/multipage/form-elements.html#concept-option-disabled）。
    /// 沿祖先链求值（须 Document 上下文，故 [`crate::query`] `matches_full` 延后返 true，
    /// 由本方法复评）。
    ///
    /// 供 DOM `:disabled`/`:enabled` 选择器（`element_matches_selector`）与
    /// style-system `:disabled` CSS 匹配共享，保证选择器与样式一致。
    pub fn is_effectively_disabled(&self, node: NodeId) -> bool {
        let tag = match self.nodes.get(node).and_then(|n| match &n.kind {
            NodeKind::Element(e) => Some(e.local_name().to_string()),
            _ => None,
        }) {
            Some(t) => t,
            None => return false,
        };
        // 仅表单控件适用 `:disabled`（fieldset 自身的禁用态由样式系统按 disabled 属性直判）。
        if !is_disableable_tag(&tag) {
            return false;
        }
        // ① 自身 disabled 属性。
        if self.get_attribute(node, "disabled").is_some() {
            return true;
        }
        // ② option/optgroup 边界集传播（一次性邻接语义）。
        if matches!(tag.as_str(), "option" | "optgroup") && self.option_boundary_disabled(node, &tag) {
            return true;
        }
        // ③ fieldset 祖先传播：走查位（链上下方直接元素子）为该 fieldset 首个
        // <legend> 元素子时**该 fieldset** 豁免，继续上行（外层 disabled fieldset 仍生效）。
        let mut current = node;
        while let Some(parent) = self.parent_element_node(current) {
            if self.element_local_name(parent) == Some("fieldset")
                && self.get_attribute(parent, "disabled").is_some()
                && !self.is_first_legend_of(parent, current)
            {
                return true;
            }
            current = parent;
        }
        false
    }

    /// `<option>`/`<optgroup>` 的 select/optgroup 邻接传播判定（concept-option-disabled
    /// 边界集，镜像 s212 shim `_zwFeDisabled` 边界臂）——自父元素起上行走查：
    /// - SELECT：带 `disabled` 即传播禁用，否则截断；
    /// - OPTGROUP：仅向 option 传播——自身 `disabled` 直判，无属性时取 computed
    ///   （其 select 链上首个 SELECT 的 `disabled`；嵌套 optgroup 不级联）；对
    ///   optgroup 自身不传播；
    /// - HR/DATALIST/OPTION：截断；
    /// - 其余包裹层（div 等）穿行。fieldset 传染由 [`Self::is_effectively_disabled`]
    ///   的 fieldset 臂独立承担（两臂相加）。
    fn option_boundary_disabled(&self, node: NodeId, self_tag: &str) -> bool {
        let Some(mut boundary) = self.parent_element_node(node) else {
            return false;
        };
        for _ in 0..64 {
            match self.element_local_name(boundary) {
                Some("select") => return self.get_attribute(boundary, "disabled").is_some(),
                Some("optgroup") => {
                    if self_tag != "option" {
                        return false; // OPTGROUP 不从 OPTGROUP 级联
                    }
                    if self.get_attribute(boundary, "disabled").is_some() {
                        return true;
                    }
                    // computed 两级：optgroup 自身无属性 → 查其 select 链（同边界集）。
                    let Some(mut chain) = self.parent_element_node(boundary) else {
                        return false;
                    };
                    for _ in 0..64 {
                        match self.element_local_name(chain) {
                            Some("select") => return self.get_attribute(chain, "disabled").is_some(),
                            Some("optgroup" | "option" | "hr" | "datalist") => return false,
                            _ => {}
                        }
                        let Some(next) = self.parent_element_node(chain) else {
                            return false;
                        };
                        chain = next;
                    }
                    return false;
                }
                Some("hr" | "datalist" | "option") => return false,
                _ => {}
            }
            let Some(next) = self.parent_element_node(boundary) else {
                return false;
            };
            boundary = next;
        }
        false
    }

    /// `:read-write` 权威判定（HTML spec selector-read-write，CSS Basic UI 同源）。
    /// spec 三类 user-alterable：
    /// ① `readonly` 属性适用的 `input` 且 mutable（无 `readonly` 且非 disabled，含
    ///    `<fieldset disabled>` 祖先传播，经 [`Self::is_effectively_disabled`]）；
    /// ② 无 `readonly` 且非 disabled 的 `textarea`；
    /// ③ editing host 或 editable 的元素且**非 input/textarea**（spec 原文「and are
    ///    neither input elements nor textarea elements」——编辑宿主臂对表单文本控件
    ///    不生效，readonly/disabled 判定独占；WPT readwrite-readonly set5：编辑宿主内
    ///    readonly/disabled input 仍 ：read-only）。其余全部 HTML 元素归 `:read-only`
    ///（调用方 complement 语义）。与 style-system CSS `:read-write` 同源（保证 DOM
    /// 选择器与 CSS 一致）。
    /// https://html.spec.whatwg.org/multipage/semantics-other.html#selector-read-write
    pub fn is_effectively_read_write(&self, node: NodeId) -> bool {
        let (tag, has_readonly, has_disabled_attr, input_type) =
            match self.nodes.get(node).and_then(|n| match &n.kind {
                NodeKind::Element(e) => Some((
                    e.local_name().to_string(),
                    e.has_attribute("readonly"),
                    e.has_attribute("disabled"),
                    e.get_attribute("type").unwrap_or_default().to_ascii_lowercase(),
                )),
                _ => None,
            }) {
                Some(t) => t,
                None => return false,
            };
        match tag.as_str() {
            // ①/②：input/textarea 由表单规则独占判定（③ 明确排除二者——编辑宿主内
            // readonly/disabled 或非文本型 input 仍 ：read-only，WPT set5 ci1/ci2 面）。
            "input" | "textarea" => {
                if has_readonly {
                    return false;
                }
                // input：readonly 仅适用文本型 type（[`is_text_editable_input_type`] 即
                // spec「readonly applies」集，含 date/number）；其余 type 非 user-alterable。
                if tag == "input" && !is_text_editable_input_type(&input_type) {
                    return false;
                }
                // 禁用控件只读（含 fieldset 传播禁用）。
                if has_disabled_attr || self.is_effectively_disabled(node) {
                    return false;
                }
                true
            }
            // ③：editing host 或 editable（其余全部 HTML 元素归 ：read-only 补集）。
            _ => self.is_editing_host_or_editable(node),
        }
    }

    /// ③ 臂：元素是 editing host 或 editable（HTML §6.8「contenteditable」状态机 +
    /// `designMode`）。editing host = `contenteditable` 处 **true / plaintext-only /
    /// 空（empty value default = True）** 状态的 HTML 元素，或 designMode on 文档的
    /// 子元素（html）——后者整树 editable（后代沿编辑宿主继承）。属性状态机：
    /// 缺省/invalid 值 = Inherit（沿父链继续上行），`false` = 不编辑且**截断继承**。
    /// https://html.spec.whatwg.org/multipage/interaction.html#contenteditable
    /// https://html.spec.whatwg.org/multipage/interaction.html#editing-hosts
    fn is_editing_host_or_editable(&self, node: NodeId) -> bool {
        // designMode on：html 为 editing host → 全文档元素均 user-alterable。
        if self.design_mode {
            return true;
        }
        let mut cur = Some(node);
        while let Some(n) = cur {
            match self.get_attribute(n, "contenteditable").map(|v| v.to_ascii_lowercase()) {
                // true / plaintext-only / 空 → editing host（含 empty value default）。
                Some(ref v) if v.is_empty() || v == "true" || v == "plaintext-only" => return true,
                // false → 本元素不可编辑，且更深的祖先编辑宿主不再传导（inherit 截断）。
                Some(v) if v == "false" => return false,
                // 缺省（None）或 invalid 值 → Inherit 状态，沿父链上行。
                _ => {}
            }
            cur = self.parent_element_node(n);
        }
        false
    }

    /// 元素 local_name（小写原始 tag）；非元素返 None。多处表单状态伪类求值共用。
    /// `pub(super)`：R3284 validation.rs 子模块（同 document 模块后代）复用此 helper。
    pub(super) fn element_local_name(&self, node: NodeId) -> Option<&str> {
        self.nodes.get(node).and_then(|n| match &n.kind {
            NodeKind::Element(e) => Some(e.local_name()),
            _ => None,
        })
    }

    /// 元素直接子文本节点是否有非空（非纯空白）内容。
    /// `pub(super)`：R3284 validation.rs 子模块复用（textarea value_missing 求值）。
    pub(super) fn element_has_text_content(&self, node: NodeId) -> bool {
        for &child in &self.child_nodes(node) {
            if let Some(n) = self.nodes.get(child)
                && let NodeKind::Text(data) = &n.kind
                && !data.content.trim().is_empty()
            {
                return true;
            }
        }
        false
    }

    /// `:placeholder-shown`（CSS UI）：input/textarea 正在显示 placeholder。
    /// = 有 `placeholder` 属性 且 当前无值：`<input>` 的 `value` 属性为空/缺省；
    /// `<textarea>` 的文本内容为空/纯空白。`<input>` 另按 type 状态门控
    ///（HTML §4.10.5.2.3 placeholder「applies to」表——submit/hidden 等状态不适用，
    /// placeholder-shown-type-change 钉面）。供 DOM `:placeholder-shown` 选择器与 CSS 同源。
    pub fn is_placeholder_shown(&self, node: NodeId) -> bool {
        let tag = match self.element_local_name(node) {
            Some(t) => t,
            None => return false,
        };
        if self.get_attribute(node, "placeholder").is_none() {
            return false;
        }
        match tag {
            "input" => {
                crate::query::input_placeholder_applies(&crate::query::normalized_input_state(
                    self.get_attribute(node, "type").as_deref(),
                )) && self.get_attribute(node, "value").is_none_or(|v| v.is_empty())
            }
            "textarea" => !self.element_has_text_content(node),
            _ => false,
        }
    }

    /// `:blank`（CSS UI L4 / Selectors L4 §12）：值空或纯空白的文本输入控件。
    /// `<input>` 的 `value` 属性空/缺省；`<textarea>` 的文本内容空/纯空白。与
    /// [`Self::is_placeholder_shown`] 的空值检测同源，但**不要求** `placeholder` 属性
    /// （`:blank` 为无条件空值匹配，`:placeholder-shown` 须 placeholder 存在）。
    /// 供 DOM `:blank` 选择器与 CSS matcher 同源（R3300）。
    ///
    /// **语义范围**：当前仅文本输入控件（input/textarea）。Selectors L4 草案的 `:blank` 原始定义更宽
    /// （任何空内容元素，与 `:empty` 相近但容忍纯空白），但现实浏览器实现聚焦空输入控件
    /// （Firefox 仅 `:blank`/`:placeholder-shown` 在 input 上）。本实现取可静态判定且高频的子集。
    pub fn is_blank_element(&self, node: NodeId) -> bool {
        let tag = match self.element_local_name(node) {
            Some(t) => t,
            None => return false,
        };
        match tag {
            "input" => self.get_attribute(node, "value").is_none_or(|v| v.is_empty()),
            "textarea" => !self.element_has_text_content(node),
            _ => false,
        }
    }

    /// `:indeterminate`（HTML §4.15）静态可判定子集——
    /// - `<progress>` 无 `value` 属性（不确定进度条）；
    /// - `<input type="radio">` 其组（同 name + 同 form 宿主）内无任何 checked 成员。
    ///   checkbox 的 indeterminate 为动态 IDL 状态（无内容属性），静态不可知，不匹配。
    pub fn is_indeterminate(&self, node: NodeId) -> bool {
        let tag = match self.element_local_name(node) {
            Some(t) => t,
            None => return false,
        };
        match tag {
            "progress" => self.get_attribute(node, "value").is_none(),
            "input" => {
                let ty = self
                    .get_attribute(node, "type")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if ty != "radio" {
                    return false;
                }
                let name = self.get_attribute(node, "name").unwrap_or_default();
                let owner = self.form_owner(node);
                let scope = owner.unwrap_or_else(|| self.root());
                !self.radio_group_has_checked(scope, &name, owner)
            }
            _ => false,
        }
    }

    /// 表单宿主：解析期 form 元素指针关联（HTML §13.2.4.4，[`Document::parse_form_owner`]）
    /// 优先，未命中回落最近 `<form>` 祖先。指针侧表覆盖坏标记位——表格 foster parenting
    /// 的 `<form>`（form 非 input 祖先）与 `<form>` 被隐式闭合（如 `</div>` 弹栈）后指针
    /// 未清的兄弟控件；常规嵌套两路同判。`form` 属性跨树关联（spec owner 算法首查项）
    /// 在 engine shim 层实现（js_dom_bridge `form_owner_node`），本查询不含。
    /// `pub(super)`：R3284 validation.rs 子模块复用（radio required 组求值）。
    pub(super) fn form_owner(&self, node: NodeId) -> Option<NodeId> {
        if let Some(owner) = self.parse_form_owner(node) {
            return Some(owner);
        }
        let mut cur = self.parent_node(node);
        while let Some(p) = cur {
            if self.element_local_name(p) == Some("form") {
                return Some(p);
            }
            cur = self.parent_node(p);
        }
        None
    }

    /// `<input type="radio">` 且属于组（同 name + 同 form 宿主）。
    fn is_radio_in_group(&self, node: NodeId, name: &str, group_owner: Option<NodeId>) -> bool {
        if self.element_local_name(node) != Some("input") {
            return false;
        }
        let ty = self
            .get_attribute(node, "type")
            .unwrap_or_default()
            .to_ascii_lowercase();
        ty == "radio"
            && self.get_attribute(node, "name").unwrap_or_default() == name
            && self.form_owner(node) == group_owner
    }

    /// 树序扫描子树，组内是否有 checked 成员。
    /// `pub(super)`：R3284 validation.rs 子模块复用（radio required 组 valueMissing 求值）。
    pub(super) fn radio_group_has_checked(&self, root: NodeId, name: &str, group_owner: Option<NodeId>) -> bool {
        if self.is_radio_in_group(root, name, group_owner) && self.get_attribute(root, "checked").is_some() {
            return true;
        }
        for &child in &self.child_nodes(root) {
            if self
                .nodes
                .get(child)
                .is_some_and(|n| matches!(n.kind, NodeKind::Element(_)))
                && self.radio_group_has_checked(child, name, group_owner)
            {
                return true;
            }
        }
        false
    }

    /// `:default`（HTML §4.15）：默认表单元素——
    /// `<option selected>` / `<input type=checkbox|radio>` 带 `checked` / form 内首个 submit 按钮。
    /// 供 DOM `:default` 选择器与 CSS 同源。
    pub fn is_default_form_element(&self, node: NodeId) -> bool {
        let tag = match self.element_local_name(node) {
            Some(t) => t,
            None => return false,
        };
        match tag {
            "option" => self.get_attribute(node, "selected").is_some(),
            "input" => {
                let ty = self
                    .get_attribute(node, "type")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                match ty.as_str() {
                    "checkbox" | "radio" => self.get_attribute(node, "checked").is_some(),
                    _ => self.is_default_submit_button(node),
                }
            }
            "button" => self.is_default_submit_button(node),
            _ => false,
        }
    }

    /// submit 默认按钮判定：submit 候选（`<button>` 非 button/reset/menu，或 `<input type=submit|image>`）
    /// + 有 form 宿主 + 为该 form 内树序首个 submit 候选。
    fn is_default_submit_button(&self, node: NodeId) -> bool {
        if !self.is_submit_button_candidate(node) {
            return false;
        }
        match self.form_owner(node) {
            Some(form) => self.first_submit_button_in(form) == Some(node),
            None => false,
        }
    }

    /// submit 按钮候选（HTML §4.10.22）。
    fn is_submit_button_candidate(&self, node: NodeId) -> bool {
        let Some(tag) = self.element_local_name(node) else {
            return false;
        };
        let ty = self
            .get_attribute(node, "type")
            .unwrap_or_default()
            .to_ascii_lowercase();
        match tag {
            "button" => match ty.as_str() {
                // Submit Button state：恒候选（父 select 门只约束 Auto 态，见下）。
                "submit" => true,
                "button" | "reset" | "menu" => false,
                // Auto 态（缺省/无效值默认）：父节点为 select 时不作 submit 按钮——
                // select 首子 button 为 inert、非提交面（whatwg/html #9799 谱系，
                // Chromium CL 6004443 / issue 498095295），不参与默认按钮计算。
                // https://html.spec.whatwg.org/multipage/form-elements.html#concept-button
                // FIXME: spec Auto 态还要求无 `command`/`commandfor` 属性，本引擎
                // command 面未参与提交候选判定，语料出现时再接。
                _ => !self.parent_is_select(node),
            },
            "input" => matches!(ty.as_str(), "submit" | "image"),
            _ => false,
        }
    }

    /// `node` 的父元素是否为 `select`（submit 候选的 select 父门）。
    fn parent_is_select(&self, node: NodeId) -> bool {
        match self.parent_element_node(node) {
            Some(parent) => self.element_local_name(parent) == Some("select"),
            None => false,
        }
    }

    /// 树序扫描 form 子树，首个 submit 按钮候选（document order）。
    fn first_submit_button_in(&self, form: NodeId) -> Option<NodeId> {
        if self.is_submit_button_candidate(form) {
            return Some(form);
        }
        for &child in &self.child_nodes(form) {
            if self
                .nodes
                .get(child)
                .is_some_and(|n| matches!(n.kind, NodeKind::Element(_)))
                && let Some(found) = self.first_submit_button_in(child)
            {
                return Some(found);
            }
        }
        None
    }

    /// `node` 是否为 `fieldset` 的首个 `<legend>` 元素后代（HTML spec：fieldset 的首个 legend
    /// 子元素，其内控件不随 fieldset disabled 禁用）。legend 须为 fieldset 的**直接元素子**且
    /// 为首个 legend 类型元素子。
    fn is_first_legend_of(&self, fieldset: NodeId, legend: NodeId) -> bool {
        let children = self
            .nodes
            .get(fieldset)
            .map(|n| n.children.to_vec())
            .unwrap_or_default();
        for c in children {
            let is_legend = self
                .nodes
                .get(c)
                .and_then(|n| match &n.kind {
                    NodeKind::Element(e) => Some(e.local_name() == "legend"),
                    _ => None,
                })
                .unwrap_or(false);
            if is_legend {
                return c == legend;
            }
        }
        false
    }
}

/// HTML spec 可禁用元素 tag 集（`:enabled`/`:disabled` 适用范围；HTML §4.10.18）。
/// 含 `fieldset`——spec `:disabled` 匹配「a fieldset element that is a disabled
/// fieldset」（自身带 disabled 属性或经祖先 disabled fieldset 传播——后者由本函数
/// 门后 ③ 臂通用覆盖）；disabled.html 语料 `qSA(':disabled')` 期望集含 fieldset2
/// 钉面（刀177）。style-system `:disabled` 的 fieldset 直判臂（matcher
/// is_form_control_tag 不含 fieldset）分流不受本表影响。
/// https://html.spec.whatwg.org/multipage/#selector-disabled
pub(super) fn is_disableable_tag(tag: &str) -> bool {
    matches!(
        tag,
        "button" | "input" | "select" | "textarea" | "option" | "optgroup" | "fieldset"
    )
}

/// `:enabled` 用——node 是否为可禁用元素（NodeId 版）。
pub(super) fn is_disableable_tag_of_node(doc: &Document, node: NodeId) -> bool {
    doc.nodes
        .get(node)
        .and_then(|n| match &n.kind {
            NodeKind::Element(e) => Some(is_disableable_tag(e.local_name())),
            _ => None,
        })
        .unwrap_or(false)
}

/// 文本可编辑 input type（HTML spec「mutable」文本输入集；与 style-system / query.rs 同源）。
pub(super) fn is_text_editable_input_type(ty: &str) -> bool {
    matches!(
        ty,
        "" | "text"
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
    )
}
