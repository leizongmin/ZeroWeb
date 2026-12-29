//! DOM Document 实现 — 节点容器和树操作 API。

use crate::event::{Event, EventListenerFn, EventPhase, ListenerEntry};
use crate::mutation::{MutationObserver, MutationRecord, MutationType};
use crate::node::*;
use hashbrown::HashMap;
use slotmap::SlotMap;

mod filtered;
mod focus;
mod form_state;
mod lang_dir;
mod modal;
mod popover;
mod quirks;
mod shadow;
mod snapshot;
mod stats;
mod target;
mod validation;

pub use quirks::quirks_mode_from_markup;

// ── 查询位置索引（p125）──────────────────────────────────────────────

/// p125 位置索引：元素父 → (元素子 → sibling 位置)（type_complexity 拆别名）。
type QueryPosIndex = HashMap<NodeId, HashMap<NodeId, crate::query::ElementPosition>>;

/// selector 解析缓存容量上界（`selector_chain_cache`/`simple_selector_cache`
/// 共用）：超限整体 clear 而非 LRU——防 pathological 页面（脚本逐次构造唯一
/// selector 文本）驻留无界；正常页面查询集远小于此。
const SELECTOR_CACHE_CAP: usize = 256;

// sibling 位置索引：`元素父 → (元素子 → ElementPosition)`，字段化驻留于
// [`Document`]（T63 churn 治理——旧实现为 thread_local 每查询装/卸，每次查询
// 全弃重建，采样归因的 hashbrown churn 主导面）。
//
// 查询族（`query_selector`/`query_selector_all` 含 shadow 变体、嵌套查询
// `:has()`/`:nth-child(an+b of S)` 延后复评）共享同一常驻索引；
// [`Document::compute_element_position`] 首次访问某个元素父即一次批量计算其
// **全部**元素子的位置并回填——宽兄弟页面（github trending select-menu 846 个
// 同父 `<a>`）的链选择器 DFS 从「每节点 O(兄弟) 两次遍历 + Vec 分配」塌缩为
// 摊销 O(1)/节点。结构变化全清（[`Self::invalidate_query_pos_index`] 调用点
// 全集，宁过勿漏）；slotmap NodeId 世代键跨文档可数值碰撞，故不进全局/TLS，
// 随 Document 实例生命周期隔离。

// ── DocumentPosition ─────────────────────────────────────────────────

/// `compare_document_position` 返回的节点位置掩码常量。
///
/// 遵循 WHATWG DOM 规范中 `Node.compareDocumentPosition()` 的返回值定义。
/// 多个标志可以组合（如 `CONTAINS | PRECEDING`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentPosition(u8);

impl DocumentPosition {
    /// 两个节点在不同的文档或未连接的树中。
    pub const DISCONNECTED: u8 = 0x01;
    /// node2 在 node1 之前（文档顺序）。
    pub const PRECEDING: u8 = 0x02;
    /// node2 在 node1 之后（文档顺序）。
    pub const FOLLOWING: u8 = 0x04;
    /// node2 是 node1 的祖先。
    pub const CONTAINS: u8 = 0x08;
    /// node2 是 node1 的后代。
    pub const CONTAINED_BY: u8 = 0x10;

    /// 从原始 u8 值创建。
    #[inline]
    pub fn from_bits(bits: u8) -> Self {
        Self(bits)
    }

    /// 获取原始 u8 值。
    #[inline]
    pub fn bits(self) -> u8 {
        self.0
    }

    /// 检查是否包含指定标志。
    #[inline]
    pub fn contains(self, flag: u8) -> bool {
        (self.0 & flag) != 0
    }
}

// ── Document ────────────────────────────────────────────────────────

/// DOM 文档，所有节点数据的容器。
///
/// 每个 `Document` 实例拥有独立的节点存储空间。
/// 通过 [`NodeId`] 引用节点，提供 O(1) 的节点查找性能。
pub struct Document {
    /// 节点存储（slotmap 提供稳定 ID 和 O(1) 查找）。
    nodes: SlotMap<NodeId, NodeData>,
    /// 文档根节点。
    root: NodeId,
    /// ID → NodeId 索引（用于 getElementById 快速查找）。
    ///
    /// 重复 id（非法但解析器不拒）保注册序 Vec——spec getElementById 返回**树序
    /// 首个**元素（HTML §dom-document-getelementbyid：「first」）；单值 HashMap
    /// 后写覆盖＝last-wins，`<tr id=t><tr id=t>` 形查询命中第二者（getter.html
    /// innerText「No newline on table-row itself」got 第二 tr 根因）。移除按
    /// NodeId 精确摘除（裸 remove 会把首个的映射随第二个节点的删除一并丢）。
    /// 树序近似为注册序：同批 parse 按 NodeId 升序重建＝树序；跨批插入（appendChild
    /// 等追加注册）时后注册者若在树中先于已注册者（insertBefore 到前）查询序偏离
    /// 树序——FIXME(k191+)：查询时按树序排序的成本面（当前全语料无判据页）。
    id_map: HashMap<String, Vec<NodeId>>,
    /// 文档 URL（页面地址，导航层注入；`document.URL`/`documentURI` 读）。
    /// 解析时不设（HTML 字节无 URL 信息），由 engine 在页面加载后 `set_url` 注入。
    url: Option<String>,
    /// 文档 referrer（来源页 URL，导航层注入；`document.referrer` 读）。
    /// 解析时不设，由 engine 在页面加载后 `set_referrer` 注入（referrer = 导航前的页面 URL）。
    referrer: Option<String>,
    /// 文档编码标签（`document.characterSet` 读）——解析期由 `<meta charset>` 预扫描
    ///（spec encoding sniffing 的 meta prescan 片段）注入；None → 消费方回落 UTF-8。
    encoding_label: Option<String>,
    /// 文档 scripting 旗标（spec「scripting is enabled for the node」）：noscript 的解析
    /// 形态（enabled → raw text；disabled → markup）与序列化转义分流（enabled → literal）。
    /// 页面文档 true；DOMParser / createHTMLDocument / template content 等 inert 文档 false。
    scripting_enabled: bool,
    /// XML 文档形态旗标（刀k448）：语料以 XML 文档形态载入（.xht/.xhtml 页，MIME
    /// `*/*+xml` 等价面）。语言解析消费（[`Document::element_language`]）——XML 形态
    /// `xml:lang` 全 ns 生效（XML 规范；lang-pseudoclass-002.xht 钉面），HTML 形态走
    /// per-node ns 规则。解析入口默认 false（快照恒 html5ever HTML 文档）；真 XML
    /// 解析器（ns/DTD 语义）仍缺——FIXME 旗标是 MIME 形态信号非解析器形态。
    xml_form: bool,
    /// 已注册的 MutationObserver 列表。
    observers: Vec<MutationObserver>,
    /// 待处理的 mutation 记录。
    pending_mutations: Vec<MutationRecord>,
    /// 事件监听器存储：键为 (NodeId, event_type)，值为监听器列表。
    event_listeners: HashMap<(NodeId, String), Vec<ListenerEntry>>,
    /// 宿主元素 → ShadowRoot 节点映射。
    shadow_roots: HashMap<NodeId, NodeId>,
    /// WC-M2（web-components goal）：`<template>` → contents fragment 映射（spec
    /// the-template-element——内容是独立 inert DocumentFragment）。侧表而非 ElementData
    /// 字段（NodeData 尺寸敏感：ElementData 加 Option<NodeId> 曾致 dom 微基准全线 +2-3x
    /// 劣化——分配/layout 阈值效应）；仅 template 元素有条目，绝大多数文档空表。
    template_contents_map: HashMap<NodeId, NodeId>,
    /// 解析期 form 元素指针关联侧表（HTML §13.2.4.4 form element pointer）：
    /// html5ever 在 form-associated 元素创建时按指针约束检查通过经
    /// `TreeSink::associate_with_form` 上报（parser.rs），覆盖坏标记位——表格 foster
    /// parenting 的 `<form>`（form 非 input 祖先）与 `<form>` 被隐式闭合后指针未清
    /// 的兄弟控件。同 template_contents_map 侧表理由（NodeData 尺寸敏感）；常规嵌套
    /// 两路同判不写表。动态创建（createElement/appendChild）不经解析器无条目。
    form_owner_map: HashMap<NodeId, NodeId>,
    /// 刀㊽（sanitizer-api）：customized built-in「is value」侧表（HTML §4.13.3——
    /// 元素创建时首个裸 `is` 内容属性的值随元素存储，与内容属性生命期解耦：
    /// removeAttribute('is') 后序列化仍重物化 `is="value"`）。仅带 `is` 属性的 HTML
    /// ns 元素有条目（侧表同 template_contents_map 尺寸敏感理由）；写面两路：
    /// 解析期 DomBuilder `create_element`（搬移通道同上两表）＋ engine
    /// `copy_subtree_from` 片段拷贝移植（frag 文档侧表 → 目标文档，NodeId 换代）。
    /// 动态创建（createElement 无 options.is）无条目。
    /// https://html.spec.whatwg.org/multipage/custom-elements.html#customized-built-in-element
    is_value_map: HashMap<NodeId, String>,
    /// k434（wptfyi-html）：SVG 命名空间 script「已按 appropriate `</script>` end
    /// tag 闭合（或 self-closing 起始标签创建）」标记侧表（HTML §13.2.6.5 foreign
    /// content——SVG script 仅在 end tag 弹栈时点执行，EOF/父级 end tag/HTML
    /// breakout 中途出栈的 script 元素不执行）。html5ever-local 树构建器在两闭合
    /// 时点经 `TreeSink::add_attrs_if_missing` 上报哨兵属性（`data-zw-svg-script-closed`，
    /// DomBuilder 拦截落本表、不入内容属性），仅 unclosed-svg-script 语料族页面有
    /// 条目。同 template_contents_map 侧表理由（NodeData 尺寸敏感）；动态创建
    /// （createElement('script')）不经解析器无条目＝JS 动态 svg script 照常执行。
    /// https://html.spec.whatwg.org/multipage/parsing.html#parsing-main-inforeign
    svg_script_closed: std::collections::HashSet<NodeId>,
    /// k356（wptfyi-dom）：流式 token 序侧表（[crate::parser::TokenMeta] 侧表注）——
    /// 仅 opt-in fragment 解析（parse_html_fragment_with_scripting_meta）携带 Some；
    /// 常规解析/DOM API 创建恒 None（Option 包裹＝NodeData 尺寸零负担）。消费端：
    /// js_dom_bridge 深条目 JSON per-node `to`/`f`/`fid` 字段发射。
    token_meta: Option<HashMap<NodeId, crate::parser::TokenMeta>>,
    /// Slot 分配：键为 (slot 元素 NodeId, slot 名)，值为已分配的 NodeId 列表。
    slot_assignments: HashMap<(NodeId, String), Vec<NodeId>>,
    /// 45 号 shadow-dom-rendering M3 手动臂：`slotAssignment: 'manual'` shadow root
    /// 内 slot 的 `assign()` 原始列表（spec assign slottables 的 manually assigned
    /// nodes，键控 slot 元素 NodeId）。仅 manual root 的 slot 有条目（named root 走
    /// [`Self::slot_assignments`] 自动分配表，[`Document::resolve_slots`] 跳过
    /// manual host 不写本表）；读取面经 [`Document::get_assigned_nodes`] 活过滤
    /// parent==host——assign 后节点被移出宿主（006 host4/5 形态）分配随树态失效。
    manual_slot_assignments: HashMap<NodeId, Vec<NodeId>>,
    /// 运行时焦点元素（`element.focus()`/`element.blur()` 设/清；Selectors L4 §14 `:focus`/
    /// `:focus-within` 判定源）。解析不携带（焦点是运行时状态），由 engine JS 桥注入；
    /// CSS matcher 与 DOM `querySelector` 复评共享同一权威（`:target` 的 URL 同模式）。
    focus_element: Option<NodeId>,
    /// 运行时模态 dialog 集合（`showModal()`/`close()` 时由管线注入；Selectors L4
    /// `:modal` 判定源 + 渲染规范 `dialog:modal` UA 定位开关）。解析不携带（模态性
    /// 只存在于 engine shim JS 栈，DOM 序列化不携带），镜像 `focus_element` 注入通道；
    /// CSS matcher 共享同一权威。判定面见 `modal` 子模块（`is_modal_dialog`）。
    modal_dialogs: Vec<NodeId>,
    /// 运行时 popover showing 集合（`showPopover()`/`hidePopover()` 时由管线/shim
    /// 同步通道注入；HTML §6.12 popover showing state 判定源 + 渲染规范
    /// `menulist:not(:popover-open)` 关态 UA display 开关）。解析不携带（showing 态
    /// 只存在于 engine shim JS top-layer 表，DOM 序列化不携带），镜像 `modal_dialogs`
    /// 注入通道。判定面见 `popover` 子模块（`is_popover_showing`）。
    popover_showing: Vec<NodeId>,
    /// 运行时按压态元素（`:active`，CSS Selectors L4 §15）。trusted UA 按压面
    /// （shim 键盘 Space/指针 down 序列）经 engine 桥注入；解析不携带（交互态）。
    /// 判定面见 `focus` 子模块（`is_active_element`）。FIXME（渲染面挂账）：CSS
    /// matcher 走每帧重建的 render Document，本字段不随 HTML 序列化 → 渲染样式面
    /// 须镜像 `inject_focus_state` 逐帧注入后才有真值（语料现只钉 DOM qSA 面）。
    active_element: Option<NodeId>,
    /// 运行时过滤 option 集合（filterable select 的 `:filtered` 判定源，
    /// whatwg/html #12050 谱系：`<input filter=idref>` 关联 select 的输入过滤）。
    /// 解析不携带（过滤态只在 engine shim JS 栈），镜像 `active_element` 注入通道
    /// （engine 桥线程局槽逐查询注入）；CSS matcher 与 DOM `querySelector` 共享
    /// 同一权威。判定面见 `filtered` 子模块（`is_filtered_option`）。FIXME（渲染
    /// 面挂账，同 `active_element`）：CSS 样式面（UA `option:filtered{display:none}`
    /// 呈现 + getComputedStyle）待渲染流 A2 appearance:base-select 交付后镜像
    /// `inject_focus_state` 逐帧注入，语料现只钉 DOM 查询面。
    filtered_options: Vec<NodeId>,
    /// 运行时文档级编辑模式（`document.designMode`，HTML §6.8.2）。shim setter 经
    /// engine 桥线程局槽逐查询注入（镜像 `filtered_options` 通道）；解析不携带
    ///（编辑态只在 engine shim JS 栈）。判定面见 `form_state` 子模块
    ///（`is_effectively_read_write` 编辑宿主臂）。FIXME（渲染面挂账，同
    /// `active_element`）：CSS 样式面无注入通道，语料现只钉 DOM 查询面。
    /// https://html.spec.whatwg.org/multipage/interaction.html#designMode
    design_mode: bool,
    /// 当前 picker 开启中的 customizable select（`appearance:base-select` 单开
    /// 注册表，HTML §customizable select / css-ui-6；刀 k509）。shim picker 状态
    /// 机（`_zwSelPickerSetOpen`）经 engine 桥线程局槽逐查询注入（镜像
    /// `filtered_options` 通道）；解析不携带（开合态只在 engine shim JS 栈）。
    /// 判定面：CSS matcher（`:open`/`:closed` SELECT 臂）与 DOM `querySelector`
    /// 共享同一权威。`Option<NodeId>` 同时承载单开互斥（新开挤掉旧开）。
    /// FIXME（渲染面挂账，同 `active_element`）：picker 实际 toplevel 展示待渲染
    /// 流 A2 交付后接 top-layer 注入，语料现钉查询/gCS 面。
    select_picker_open: Option<NodeId>,
    /// p125 位置索引的字段化驻留（T63 churn 治理，见模块顶 [`QueryPosIndex`] 注）。
    /// 失效契约：结构变化（children 写点）调 [`Self::invalidate_query_pos_index`]
    /// 全清——宁过勿漏（索引是纯缓存，重算恢复，清空无语义风险；漏清则伪类
    /// 位置评估读到过期 sibling 序，正确性红线）。
    query_pos_index: std::cell::RefCell<QueryPosIndex>,
    /// selector 文本 → 已解析链缓存（T63 churn 治理）：`parse_selector_chain`
    /// 为纯文本→AST（无 DOM 引用、无内部可变），同文本恒同产物，Arc 共享免
    /// 逐查询重解析（采样归因第三主导面）。键=trim 后真实输入文本；容量上界
    /// [`SELECTOR_CACHE_CAP`] 超限整体 clear（pathological 动态 selector 文本
    /// 不驻留）；解析失败不缓存（失败路径罕见，不占驻留）。
    selector_chain_cache: std::cell::RefCell<HashMap<Box<str>, std::sync::Arc<crate::query::SelectorChain>>>,
    /// 同 [`Self::selector_chain_cache`]，单 compound 形（`matches`/`closest`/
    /// `:has` inner/`:nth-child(of S)`/shadow 查询）。
    simple_selector_cache: std::cell::RefCell<HashMap<Box<str>, std::sync::Arc<crate::query::SimpleSelector>>>,
    /// 刀127（wptfyi-dom）：选择器可观测内容代际。bump 面两类：结构 children
    /// 写点经 [`Self::invalidate_query_pos_index`] 失效契约统一 bump（调用点
    /// 全集见其文档）；属性写点（`set_attribute`/`remove_attribute` 元素分支）
    /// 就地 bump（id/class 等内容属性进选择器匹配面）。文本值变化不 bump——
    /// 选择器匹配只遍历元素，CharacterData 内容与任何 selector 结果无关。
    /// 消费方：engine 侧查询缓存键域（`UniqSelCtx`）以此替代原 pending 队列
    /// 长度键——重变异页（Range-mutations-*）队列每变异翻新曾致唯一性索引
    /// 逐查询 O(n) 重建。Cell 与 [`Self::invalidate_query_pos_index`] 同式
    ///（&self 写点）。
    content_rev: std::cell::Cell<u64>,
    /// Revision of parent-child relationships, independent of attribute changes.
    tree_revision: std::cell::Cell<u64>,
    /// 刀127：进程级单调实例号（构造点铸造，见 [`DOC_INSTANCE_SEQ`]）。engine
    /// 侧查询缓存键域用其做 `Document` 实例身份——重解析/换代必然换号，杜绝
    /// Arc 地址复用与重解析 ABA 下的伪键命中（旧 node_count 指纹域的残留面）。
    instance_id: u64,
}

/// [`Document::instance_id`] 的铸造序列（进程级单调；u64 回卷不可达）。
static DOC_INSTANCE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Document {
    /// 创建一个新的空文档。
    pub fn new() -> Self {
        let mut nodes = SlotMap::with_key();
        let root = nodes.insert(NodeData::new(NodeKind::Document(DocumentData {
            quirks_mode: QuirksMode::NoQuirks,
            content_is_xml: false,
        })));

        Self {
            nodes,
            root,
            form_owner_map: HashMap::new(),
            id_map: HashMap::new(),
            url: None,
            referrer: None,
            encoding_label: None,
            scripting_enabled: true,
            xml_form: false,
            observers: Vec::new(),
            pending_mutations: Vec::new(),
            event_listeners: HashMap::new(),
            shadow_roots: HashMap::new(),
            template_contents_map: HashMap::new(),
            slot_assignments: HashMap::new(),
            manual_slot_assignments: HashMap::new(),
            is_value_map: HashMap::new(),
            svg_script_closed: std::collections::HashSet::new(),
            token_meta: None,
            focus_element: None,
            modal_dialogs: Vec::new(),
            popover_showing: Vec::new(),
            active_element: None,
            filtered_options: Vec::new(),
            design_mode: false,
            select_picker_open: None,
            query_pos_index: std::cell::RefCell::new(HashMap::new()),
            selector_chain_cache: std::cell::RefCell::new(HashMap::new()),
            simple_selector_cache: std::cell::RefCell::new(HashMap::new()),
            content_rev: std::cell::Cell::new(0),
            tree_revision: std::cell::Cell::new(0),
            instance_id: DOC_INSTANCE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        }
    }

    /// 从 HTML 解析器（`DomBuilder`）直接搬移节点表构造——NodeId 与树结构
    /// （parent/children）保持有效，零克隆（旧实现逐节点 clone 重建双树，是
    /// `parse_html` 30-40% 的开销）。仅 parser 内部使用。
    pub(crate) fn from_builder_parts(
        nodes: SlotMap<NodeId, NodeData>,
        root: NodeId,
        template_contents_map: HashMap<NodeId, NodeId>,
        form_owner_map: HashMap<NodeId, NodeId>,
        is_value_map: HashMap<NodeId, String>,
        svg_script_closed: std::collections::HashSet<NodeId>,
    ) -> Self {
        let mut doc = Self {
            nodes,
            root,
            template_contents_map,
            form_owner_map,
            is_value_map,
            svg_script_closed,
            token_meta: None,
            id_map: HashMap::new(),
            url: None,
            referrer: None,
            encoding_label: None,
            scripting_enabled: true,
            xml_form: false,
            observers: Vec::new(),
            pending_mutations: Vec::new(),
            event_listeners: HashMap::new(),
            shadow_roots: HashMap::new(),
            slot_assignments: HashMap::new(),
            manual_slot_assignments: HashMap::new(),
            focus_element: None,
            modal_dialogs: Vec::new(),
            popover_showing: Vec::new(),
            active_element: None,
            filtered_options: Vec::new(),
            design_mode: false,
            select_picker_open: None,
            query_pos_index: std::cell::RefCell::new(HashMap::new()),
            selector_chain_cache: std::cell::RefCell::new(HashMap::new()),
            simple_selector_cache: std::cell::RefCell::new(HashMap::new()),
            content_rev: std::cell::Cell::new(0),
            tree_revision: std::cell::Cell::new(0),
            instance_id: DOC_INSTANCE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        };
        // 重建 id 索引（builder 的 TreeSink 不维护 id_map；成本与旧实现（builder 的 TreeSink 不维护 id_map；成本与旧实现
        // create_element_with_qname 注册相同——O(E) 遍历 + 哈希插入）
        let mut id_map: HashMap<String, Vec<NodeId>> = HashMap::with_capacity(doc.nodes.len() / 4);
        for (id, node) in doc.nodes.iter() {
            if let NodeKind::Element(elem) = &node.kind
                && let Some(id_attr) = &elem.id
            {
                // NodeId 升序遍历＝树序（slotmap 创建序）；first-wins（见字段注）。
                id_map.entry(id_attr.clone()).or_default().push(id);
            }
        }
        doc.id_map = id_map;
        doc
    }

    /// 获取文档根节点 ID。
    #[inline]
    pub fn root(&self) -> NodeId {
        self.root
    }

    /// 获取文档中的节点总数。
    #[inline]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// 文档常驻字节估算（T79 账外域仪拍：env 门测量读数，非行为路径）。
    ///
    /// 口径：节点表 slotmap 槽位容量（capacity × `size_of::<NodeData>()`）+
    /// O(nodes) 堆面走查（children 向量容量、属性向量容量与属性值串、id/class
    /// 缓存串、text/comment/doctype/PI 内容串）+ 侧表槽位（id_map、事件监听器
    /// 及其回调槽、shadow/template/form/slot 四映射）+ 查询索引与两 selector
    /// 解析缓存（键串字节；`SelectorChain`/`SimpleSelector` AST 堆面不计——
    /// 有 `SELECTOR_CACHE_CAP` 上界的纯缓存域）。markup5ever `QualName` 原子
    /// 串为全局共享 intern，不计入节点私有面。估算服务域级归因（MB 量级排序），
    /// 非 allocator 级精确核算。
    pub fn estimated_resident_bytes(&self) -> u64 {
        fn vec_cap<T>(v: &Vec<T>) -> u64 {
            (std::mem::size_of::<T>().saturating_mul(v.capacity())) as u64
        }
        fn map_cap<K, V>(m: &HashMap<K, V>) -> u64 {
            (std::mem::size_of::<K>()
                .saturating_add(std::mem::size_of::<V>())
                .saturating_mul(m.capacity())) as u64
        }
        let mut total: u64 = (std::mem::size_of::<NodeData>().saturating_mul(self.nodes.capacity())) as u64;
        total = total
            .saturating_add(map_cap(&self.id_map))
            .saturating_add(self.id_map.keys().map(|k| k.len() as u64).sum::<u64>())
            // k191：id_map 值改 Vec<NodeId> 后计堆容量（slotmap NodeId 4 字节）。
            .saturating_add(
                self.id_map
                    .values()
                    .map(|v| (v.capacity().saturating_mul(std::mem::size_of::<NodeId>())) as u64)
                    .sum::<u64>(),
            );
        for node in self.nodes.values() {
            total = total.saturating_add(vec_cap(&node.children));
            match &node.kind {
                NodeKind::Element(el) => {
                    total = total.saturating_add(vec_cap(&el.attributes));
                    for attr in &el.attributes {
                        total = total.saturating_add(attr.value.len() as u64);
                    }
                    total = total.saturating_add(el.id.as_ref().map_or(0, |s| s.len() as u64));
                    total = total.saturating_add(vec_cap(&el.class_list));
                    for class in &el.class_list {
                        total = total.saturating_add(class.len() as u64);
                    }
                }
                NodeKind::Text(t) => {
                    total = total.saturating_add(t.content.len() as u64);
                }
                NodeKind::Comment(c) => {
                    total = total.saturating_add(c.content.len() as u64);
                }
                NodeKind::DocumentType(dt) => {
                    total = total.saturating_add(dt.name.len() as u64);
                    total = total.saturating_add(dt.public_id.as_ref().map_or(0, |s| s.len() as u64));
                    total = total.saturating_add(dt.system_id.as_ref().map_or(0, |s| s.len() as u64));
                }
                NodeKind::ProcessingInstruction(pi) => {
                    total = total
                        .saturating_add(pi.target.len() as u64)
                        .saturating_add(pi.data.len() as u64);
                }
                _ => {}
            }
        }
        // 事件监听器：键槽 + 类型串 + 回调列表容量（含回调槽位）。
        total = total.saturating_add(map_cap(&self.event_listeners));
        for (key, listeners) in &self.event_listeners {
            total = total.saturating_add(key.1.len() as u64 + vec_cap(listeners));
        }
        // Shadow/template/form/slot 侧表与 slot 分配列表。
        total = total
            .saturating_add(map_cap(&self.shadow_roots))
            .saturating_add(map_cap(&self.template_contents_map))
            .saturating_add(map_cap(&self.form_owner_map))
            .saturating_add(map_cap(&self.slot_assignments))
            .saturating_add(map_cap(&self.manual_slot_assignments));
        for v in self.slot_assignments.values() {
            total = total.saturating_add(vec_cap(v));
        }
        for v in self.manual_slot_assignments.values() {
            total = total.saturating_add(vec_cap(v));
        }
        // 杂项文档级持有：URL/referrer/编码标签、observer/mutation/交互态列表。
        total = total
            .saturating_add(self.url.as_ref().map_or(0, |s| s.len() as u64))
            .saturating_add(self.referrer.as_ref().map_or(0, |s| s.len() as u64))
            .saturating_add(self.encoding_label.as_ref().map_or(0, |s| s.len() as u64))
            .saturating_add(vec_cap(&self.observers))
            .saturating_add(vec_cap(&self.pending_mutations))
            .saturating_add(vec_cap(&self.modal_dialogs))
            .saturating_add(vec_cap(&self.popover_showing))
            .saturating_add(vec_cap(&self.filtered_options));
        // 查询位置索引（外层键槽 + 内层 per-element 位置表槽位）+ selector 解析
        // 缓存（键串字节；AST 堆面见 doc 注记）。
        {
            let qpi = self.query_pos_index.borrow();
            total = total.saturating_add(map_cap(&*qpi));
            for inner in qpi.values() {
                total = total.saturating_add(map_cap(inner));
            }
        }
        {
            let cache = self.selector_chain_cache.borrow();
            total = total.saturating_add(map_cap(&*cache));
            for key in cache.keys() {
                total = total.saturating_add(key.len() as u64);
            }
        }
        {
            let cache = self.simple_selector_cache.borrow();
            total = total.saturating_add(map_cap(&*cache));
            for key in cache.keys() {
                total = total.saturating_add(key.len() as u64);
            }
        }
        total
    }

    // ── 节点查找 ────────────────────────────────────────────────

    /// 根据 NodeId 获取节点数据的不可变引用。
    ///
    /// 如果节点不存在（已被删除或 ID 无效），返回 `None`。
    #[inline]
    pub fn get(&self, id: NodeId) -> Option<&NodeData> {
        self.nodes.get(id)
    }

    /// 根据 NodeId 获取节点数据的可变引用。
    #[inline]
    pub fn get_mut(&mut self, id: NodeId) -> Option<&mut NodeData> {
        self.nodes.get_mut(id)
    }

    /// 检查指定 NodeId 是否存在（节点未被删除）。
    #[inline]
    pub fn contains(&self, id: NodeId) -> bool {
        self.nodes.contains_key(id)
    }

    // ── 节点创建 ────────────────────────────────────────────────

    /// 创建一个新的元素节点（HTML 命名空间）。
    ///
    /// spec `dom-document-createelement` step 2：HTML 文档须将 localName ASCII 小写后创建
    ///（`createElement('DIV')` → local_name "div"）。本 crate 的 `Document` 恒为 HTML 文档，
    /// 故此处无条件小写。HTML 序列化（serializer）原样输出 local_name，故小写职责在此处而非
    /// serializer（spec §13.3 注："For HTML elements created by ... createElement(), tagname will
    /// be lowercase"）。对照 [`create_element_ns`]——`createElementNS` 大小写敏感，**不**小写。
    pub fn create_element(&mut self, name: &str) -> NodeId {
        use markup5ever::{LocalName, Namespace, QualName};

        let qual_name = QualName::new(
            None,
            Namespace::from("http://www.w3.org/1999/xhtml"),
            LocalName::from(name.to_ascii_lowercase()),
        );
        self.create_element_with_qname(qual_name, Vec::new())
    }

    /// 创建一个带命名空间的元素节点（spec `dom-document-createelementns`）。
    ///
    /// `namespace` 为命名空间 URI（如 SVG `"http://www.w3.org/2000/svg"`）；空串 = 无命名空间。
    /// `qualified_name` 可含前缀（`"svg:rect"` → prefix=svg / local=rect）或裸名（`"svg"` → prefix=None）。
    /// 复用 [`create_element_with_qname`]（ElementData 存 QualName，`namespace()` 可读回）。
    /// best-effort：不校验 qualified name 合法性（spec 非法应抛 InvalidCharacterError/NamespaceError）。
    pub fn create_element_ns(&mut self, namespace: &str, qualified_name: &str) -> NodeId {
        use markup5ever::{LocalName, Namespace, Prefix, QualName};

        let (prefix, local) = match qualified_name.split_once(':') {
            Some((p, l)) => (Some(Prefix::from(p)), LocalName::from(l)),
            None => (None, LocalName::from(qualified_name)),
        };
        let qual_name = QualName::new(prefix, Namespace::from(namespace), local);
        self.create_element_with_qname(qual_name, Vec::new())
    }

    /// 使用限定名和属性创建元素节点（内部使用）。
    pub(crate) fn create_element_with_qname(
        &mut self,
        name: markup5ever::QualName,
        attrs: Vec<markup5ever::Attribute>,
    ) -> NodeId {
        let elem_data = ElementData::new(name, attrs);
        let node_id = self.nodes.insert(NodeData::new(NodeKind::Element(elem_data)));

        // 注册 id 映射（first-wins——同 id 已有映射不覆盖，见 id_map 字段注）
        if let Some(NodeKind::Element(elem)) = self.nodes.get(node_id).map(|n| &n.kind)
            && let Some(id) = &elem.id
        {
            self.id_map.entry(id.clone()).or_default().push(node_id);
        }

        node_id
    }

    /// 创建一个新的文本节点。
    pub fn create_text_node(&mut self, text: &str) -> NodeId {
        self.nodes.insert(NodeData::new(NodeKind::Text(TextData::new(text))))
    }

    /// 创建一个新的注释节点。
    pub fn create_comment(&mut self, text: &str) -> NodeId {
        self.nodes
            .insert(NodeData::new(NodeKind::Comment(CommentData::new(text))))
    }

    /// 创建一个新的文档片段。
    pub fn create_document_fragment(&mut self) -> NodeId {
        self.nodes.insert(NodeData::new(NodeKind::DocumentFragment))
    }

    /// 创建一个文档类型声明节点。
    pub fn create_document_type(&mut self, name: &str, public_id: Option<String>, system_id: Option<String>) -> NodeId {
        self.nodes
            .insert(NodeData::new(NodeKind::DocumentType(DocumentTypeData {
                name: name.to_string(),
                public_id,
                system_id,
            })))
    }

    /// 创建一个处理指令节点。
    pub fn create_processing_instruction(&mut self, target: &str, data: &str) -> NodeId {
        self.nodes.insert(NodeData::new(NodeKind::ProcessingInstruction(
            ProcessingInstructionData {
                target: target.to_string(),
                data: data.to_string(),
            },
        )))
    }

    // ── 树操作 ──────────────────────────────────────────────────

    /// 将子节点追加到父节点的子列表末尾。
    ///
    /// 如果子节点已有父节点，会先从原父节点中移除。
    ///
    /// # 错误
    ///
    /// - 父节点或子节点不存在
    /// - 试图将文档根节点作为子节点追加
    /// - 试图将一个节点的祖先作为其子节点追加（循环检测）
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), DomError> {
        if !self.contains(parent) {
            return Err(DomError::NodeNotFound(parent));
        }
        if !self.contains(child) {
            return Err(DomError::NodeNotFound(child));
        }
        if child == self.root {
            return Err(DomError::CannotInsertDocumentRoot);
        }
        if self.is_ancestor(child, parent) {
            return Err(DomError::WouldCreateCycle);
        }

        // children 结构变化 → 位置索引全清（失效契约见 invalidate_query_pos_index）。
        self.invalidate_query_pos_index();

        // 如果 child 已有父节点，先从原父节点移除
        self.detach(child);

        // 设置新父节点
        if let Some(child_data) = self.nodes.get_mut(child) {
            child_data.parent = Some(parent);
        }

        // 追加到父节点的子列表
        if let Some(parent_data) = self.nodes.get_mut(parent) {
            parent_data.children.push(child);
        }

        // 注册 id 映射（将 child 及其后代的 id 注册到 id_map）
        self.register_id_map_recursive(child);

        // 记录 mutation
        self.record_mutation(MutationRecord {
            mutation_type: MutationType::ChildList,
            target: parent,
            added_nodes: vec![child],
            removed_nodes: vec![],
            previous_sibling: self.prev_sibling_of_last_child(parent),
            attribute_name: None,
            old_value: None,
        });

        Ok(())
    }

    /// 从父节点中移除指定的子节点。
    ///
    /// 返回被移除的节点 ID。
    ///
    /// # 错误
    ///
    /// - 父节点或子节点不存在
    /// - 子节点不是父节点的子节点
    pub fn remove_child(&mut self, parent: NodeId, child: NodeId) -> Result<NodeId, DomError> {
        if !self.contains(parent) {
            return Err(DomError::NodeNotFound(parent));
        }
        if !self.contains(child) {
            return Err(DomError::NodeNotFound(child));
        }

        // 验证 child 确实是 parent 的子节点
        let is_child = self
            .nodes
            .get(parent)
            .map(|p| p.children.contains(&child))
            .unwrap_or(false);

        if !is_child {
            return Err(DomError::NotAChild { parent, child });
        }

        // 记录 mutation（在移除前）
        self.record_mutation(MutationRecord {
            mutation_type: MutationType::ChildList,
            target: parent,
            added_nodes: vec![],
            removed_nodes: vec![child],
            previous_sibling: self.prev_sibling_of(child),
            attribute_name: None,
            old_value: None,
        });

        // children 结构变化 → 位置索引全清（失效契约见 invalidate_query_pos_index）。
        self.invalidate_query_pos_index();

        // 从父节点子列表中移除
        if let Some(parent_data) = self.nodes.get_mut(parent) {
            parent_data.children.retain(|&id| id != child);
        }

        // 从 id_map 中移除被删除节点（及其后代）的 id 映射
        self.remove_id_map_recursive(child);

        // 清除子节点的父引用
        if let Some(child_data) = self.nodes.get_mut(child) {
            child_data.parent = None;
        }

        Ok(child)
    }

    /// 在参考节点之前插入新节点。
    ///
    /// # 错误
    ///
    /// - 父节点、新节点或参考节点不存在
    /// - 参考节点不是父节点的子节点
    /// - 循环检测
    pub fn insert_before(&mut self, parent: NodeId, new_node: NodeId, ref_node: NodeId) -> Result<(), DomError> {
        if !self.contains(parent) || !self.contains(new_node) || !self.contains(ref_node) {
            return Err(DomError::NodeNotFound(parent));
        }
        if new_node == self.root {
            return Err(DomError::CannotInsertDocumentRoot);
        }
        if self.is_ancestor(new_node, parent) {
            return Err(DomError::WouldCreateCycle);
        }

        // 验证 ref_node 确实是 parent 的子节点（spec「pre-insert」ensure pre-insertion validity）。
        if !self.nodes.get(parent).is_some_and(|p| p.children.contains(&ref_node)) {
            return Err(DomError::NotAChild {
                parent,
                child: ref_node,
            });
        }

        // R3350：new_node == ref_node 时为 no-op（spec：把节点插到「它自己之前」无效果，
        // 节点保持原位且无 mutation 触发——与 Chrome/Firefox 行为一致）。须在 detach 前判。
        if new_node == ref_node {
            return Ok(());
        }

        // 如果 new_node 已有父节点，先从原父节点移除（spec pre-insert step：adopt 前先移除旧位置）。
        // R3350：必须在**计算 ref_idx 之前** detach——当 new_node 本身就是 parent 的子节点时，
        // detach 会把它从 parent.children 移除，使 ref_node 的索引左移；若先算 ref_idx 再 detach，
        // 得到的索引指向错误位置（如 `insert_before(parent, A, D)` 在 [A,B,C,D] 上得 A 末尾而非 D 前）。
        // children 结构变化 → 位置索引全清（失效契约见 invalidate_query_pos_index）。
        self.invalidate_query_pos_index();
        self.detach(new_node);

        // detach 后重新查找 ref_node 的位置——此时 children 已反映移除 new_node 后的真实状态。
        let ref_idx = self
            .nodes
            .get(parent)
            .and_then(|p| p.children.iter().position(|&id| id == ref_node))
            .ok_or(DomError::NotAChild {
                parent,
                child: ref_node,
            })?;

        // 设置新父节点
        if let Some(node_data) = self.nodes.get_mut(new_node) {
            node_data.parent = Some(parent);
        }

        // 插入到参考节点之前
        if let Some(parent_data) = self.nodes.get_mut(parent) {
            parent_data.children.insert(ref_idx, new_node);
        }

        // 注册 id 映射
        self.register_id_map_recursive(new_node);

        // 记录 mutation
        self.record_mutation(MutationRecord {
            mutation_type: MutationType::ChildList,
            target: parent,
            added_nodes: vec![new_node],
            removed_nodes: vec![],
            previous_sibling: self.prev_sibling_of(new_node),
            attribute_name: None,
            old_value: None,
        });

        Ok(())
    }

    /// 用新节点替换旧节点。
    ///
    /// 返回被替换的旧节点 ID。
    pub fn replace_child(&mut self, parent: NodeId, new_child: NodeId, old_child: NodeId) -> Result<NodeId, DomError> {
        if !self.contains(parent) || !self.contains(new_child) || !self.contains(old_child) {
            return Err(DomError::NodeNotFound(parent));
        }
        if new_child == self.root {
            return Err(DomError::CannotInsertDocumentRoot);
        }
        if self.is_ancestor(new_child, parent) {
            return Err(DomError::WouldCreateCycle);
        }

        // 验证 old_child 确实是 parent 的子节点。
        if !self.nodes.get(parent).is_some_and(|p| p.children.contains(&old_child)) {
            return Err(DomError::NotAChild {
                parent,
                child: old_child,
            });
        }

        // R3350：new_child == old_child 时为 no-op（用节点替换它自己），直接返回 old_child。
        if new_child == old_child {
            return Ok(old_child);
        }

        // 如果 new_child 已有父节点，先从原父节点移除。
        // R3350：必须在**计算 old_idx 之前** detach——当 new_child 本身就是 parent 的子节点且位于
        // old_child 之前时，detach 使列表左移，old_idx 越界（`children[old_idx]` panic）。
        // children 结构变化 → 位置索引全清（失效契约见 invalidate_query_pos_index）。
        self.invalidate_query_pos_index();
        self.detach(new_child);

        // detach 后重新查找 old_child 的位置——此时 children 已反映移除 new_child 后的真实状态。
        let old_idx = self
            .nodes
            .get(parent)
            .and_then(|p| p.children.iter().position(|&id| id == old_child))
            .ok_or(DomError::NotAChild {
                parent,
                child: old_child,
            })?;

        // 记录 mutation（在替换前）
        self.record_mutation(MutationRecord {
            mutation_type: MutationType::ChildList,
            target: parent,
            added_nodes: vec![new_child],
            removed_nodes: vec![old_child],
            previous_sibling: None,
            attribute_name: None,
            old_value: None,
        });

        // 从父节点子列表中移除 old_child
        if let Some(parent_data) = self.nodes.get_mut(parent) {
            parent_data.children[old_idx] = new_child;
        }

        // 设置新节点的父引用
        if let Some(node_data) = self.nodes.get_mut(new_child) {
            node_data.parent = Some(parent);
        }

        // 清除旧节点的父引用
        if let Some(node_data) = self.nodes.get_mut(old_child) {
            node_data.parent = None;
        }

        // 更新 id_map：移除旧节点的 id 映射，注册新节点的 id 映射
        self.remove_id_map_recursive(old_child);
        self.register_id_map_recursive(new_child);

        Ok(old_child)
    }

    /// 克隆节点。如果 `deep` 为 true，递归克隆所有子孙节点。
    pub fn clone_node(&mut self, node: NodeId, deep: bool) -> NodeId {
        let cloned_kind = match self.nodes.get(node).map(|n| n.kind.clone()) {
            Some(kind) => kind,
            None => return node, // fallback: 如果节点不存在，返回自身
        };

        // synthetic 标记随克隆保留（伪元素替身克隆后仍是替身——序列化排除等语义
        // 不变，否则 cloneNode(true) 会把合成节点物化成真实节点）。
        let synthetic = self.nodes.get(node).map(|n| n.synthetic).unwrap_or(false);
        let new_id = self.nodes.insert(NodeData::new(cloned_kind));
        if let Some(nd) = self.nodes.get_mut(new_id) {
            nd.synthetic = synthetic;
        }

        // WC-M2（spec clone a node 步骤 6.7）：template 克隆须把 contents 深复制进
        // 新 template 的 contents（新 fragment 节点，不在新 template 的 children）。
        if deep {
            let contents_src = self.template_contents(node);
            if let Some(frag_src) = contents_src {
                let frag_copy = self.nodes.insert(NodeData::new(NodeKind::DocumentFragment));
                if let Some(nd) = self.nodes.get_mut(frag_copy) {
                    nd.parent = Some(new_id);
                }
                for child in self.child_nodes(frag_src) {
                    let cc = self.clone_node(child, true);
                    if let Some(nd) = self.nodes.get_mut(frag_copy) {
                        nd.children.push(cc);
                    }
                    if let Some(cd) = self.nodes.get_mut(cc) {
                        cd.parent = Some(frag_copy);
                    }
                }
                self.set_template_contents(new_id, frag_copy);
            }
        }

        // 注意：克隆节点的 id 不注册到 id_map。
        // 原因：id 在文档中必须唯一，克隆节点与原始节点共享相同的 id 值，
        // 如果都注册会导致 id_map 条目被覆盖。
        // 调用方应在将克隆节点插入文档后手动设置新的唯一 id。

        if deep && let Some(children) = self.nodes.get(node).map(|n| n.children.clone()) {
            for child in children {
                let cloned_child = self.clone_node(child, true);
                // 直接追加（不触发 mutation）
                if let Some(node_data) = self.nodes.get_mut(new_id) {
                    node_data.children.push(cloned_child);
                }
                if let Some(child_data) = self.nodes.get_mut(cloned_child) {
                    child_data.parent = Some(new_id);
                }
            }
        }

        new_id
    }

    /// 从外部文档导入节点。如果 `deep` 为 true，递归导入所有子孙节点。
    ///
    /// 与 `clone_node` 类似，但强调语义：导入的节点是独立的副本，
    /// 没有父节点（未附着到任何树），可安全地插入到当前文档中。
    pub fn import_node(&mut self, node_id: NodeId, deep: bool) -> NodeId {
        let cloned_kind = match self.nodes.get(node_id).map(|n| n.kind.clone()) {
            Some(kind) => kind,
            None => return node_id,
        };

        // synthetic 标记随导入保留（同 clone_node：替身导入后仍是替身）。
        let synthetic = self.nodes.get(node_id).map(|n| n.synthetic).unwrap_or(false);
        let new_id = self.nodes.insert(NodeData::new(cloned_kind));
        if let Some(nd) = self.nodes.get_mut(new_id) {
            nd.synthetic = synthetic;
        }

        // WC-M2：template contents 随导入深复制（同 clone_node）。
        if deep {
            let contents_src = self.template_contents(node_id);
            if let Some(frag_src) = contents_src {
                let frag_copy = self.nodes.insert(NodeData::new(NodeKind::DocumentFragment));
                if let Some(nd) = self.nodes.get_mut(frag_copy) {
                    nd.parent = Some(new_id);
                }
                for child in self.child_nodes(frag_src) {
                    let cc = self.import_node(child, true);
                    if let Some(nd) = self.nodes.get_mut(frag_copy) {
                        nd.children.push(cc);
                    }
                    if let Some(cd) = self.nodes.get_mut(cc) {
                        cd.parent = Some(frag_copy);
                    }
                }
                self.set_template_contents(new_id, frag_copy);
            }
        }

        if deep && let Some(children) = self.nodes.get(node_id).map(|n| n.children.clone()) {
            for child in children {
                let cloned_child = self.import_node(child, true);
                if let Some(node_data) = self.nodes.get_mut(new_id) {
                    node_data.children.push(cloned_child);
                }
                if let Some(child_data) = self.nodes.get_mut(cloned_child) {
                    child_data.parent = Some(new_id);
                }
            }
        }

        new_id
    }

    // ── 遍历 ────────────────────────────────────────────────────

    /// 获取父节点 ID。
    pub fn parent_node(&self, id: NodeId) -> Option<NodeId> {
        self.nodes.get(id).and_then(|n| n.parent)
    }

    /// 获取第一个子节点 ID。
    pub fn first_child(&self, id: NodeId) -> Option<NodeId> {
        self.nodes.get(id).and_then(|n| n.first_child())
    }

    /// 获取最后一个子节点 ID。
    pub fn last_child(&self, id: NodeId) -> Option<NodeId> {
        self.nodes.get(id).and_then(|n| n.last_child())
    }

    /// 获取下一个兄弟节点 ID。
    pub fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.nodes.get(id).and_then(|n| n.parent)?;
        let siblings = &self.nodes.get(parent)?.children;
        let idx = siblings.iter().position(|&s| s == id)?;
        siblings.get(idx + 1).copied()
    }

    /// 获取上一个兄弟节点 ID。
    pub fn previous_sibling(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.nodes.get(id).and_then(|n| n.parent)?;
        let siblings = &self.nodes.get(parent)?.children;
        let idx = siblings.iter().position(|&s| s == id)?;
        if idx > 0 { Some(siblings[idx - 1]) } else { None }
    }

    /// 获取所有子节点 ID 列表（按文档顺序）。
    pub fn child_nodes(&self, id: NodeId) -> Vec<NodeId> {
        self.nodes.get(id).map(|n| n.children.clone()).unwrap_or_default()
    }

    /// 获取节点子节点 ID 切片的零拷贝借用（按文档顺序）；节点不存在时为空切片。
    ///
    /// 供 CSS 选择器匹配等只读遍历热路径使用，避免 `child_nodes` 每查复制 Vec。
    #[inline]
    pub fn children_slice(&self, id: NodeId) -> &[NodeId] {
        self.nodes.get(id).map(|n| n.children.as_slice()).unwrap_or(&[])
    }

    /// 检查节点是否有子节点。
    pub fn has_child_nodes(&self, id: NodeId) -> bool {
        self.nodes.get(id).map(|n| n.has_children()).unwrap_or(false)
    }

    // ── 遍历扩展 ──────────────────────────────────────────────

    /// 检查 `container` 是否包含 `node`（即 node 是 container 自身或其后代）。
    pub fn node_contains(&self, container: NodeId, node: NodeId) -> bool {
        if container == node {
            return true;
        }
        self.is_ancestor(container, node)
    }

    /// 比较两个节点在文档中的相对位置，返回位置掩码。
    ///
    /// 遵循 WHATWG DOM 规范 `Node.compareDocumentPosition()` 语义。
    /// 如果任一节点不存在，返回 `None`。
    pub fn compare_document_position(&self, node1: NodeId, node2: NodeId) -> Option<DocumentPosition> {
        if !self.contains(node1) || !self.contains(node2) {
            return None;
        }
        if node1 == node2 {
            return Some(DocumentPosition::from_bits(0));
        }

        // 检查包含关系
        let node1_contains_node2 = self.is_ancestor(node1, node2);
        let node2_contains_node1 = self.is_ancestor(node2, node1);

        if node1_contains_node2 {
            // node2 是 node1 的后代 → node2 在 node1 之后，且被 node1 包含
            return Some(DocumentPosition::from_bits(
                DocumentPosition::CONTAINED_BY | DocumentPosition::FOLLOWING,
            ));
        }
        if node2_contains_node1 {
            // node2 是 node1 的祖先 → node2 在 node1 之前，且包含 node1
            return Some(DocumentPosition::from_bits(
                DocumentPosition::CONTAINS | DocumentPosition::PRECEDING,
            ));
        }

        // 既不包含也不被包含：找最近公共祖先，比较在兄弟列表中的顺序
        let pos = self.compare_tree_position(node1, node2);
        Some(DocumentPosition::from_bits(pos))
    }

    /// 收集 `root` 的所有后代节点，按文档顺序返回。
    pub fn collect_descendants(&self, root: NodeId) -> Vec<NodeId> {
        let mut result = Vec::new();
        self.collect_descendants_recursive(root, &mut result);
        result
    }

    /// 获取节点到文档根的距离（根节点深度为 0）。
    pub fn depth(&self, node: NodeId) -> Option<usize> {
        if !self.contains(node) {
            return None;
        }
        let mut depth = 0;
        let mut current = node;
        while let Some(parent) = self.nodes.get(current).and_then(|n| n.parent) {
            depth += 1;
            current = parent;
        }
        Some(depth)
    }

    /// 获取节点的直接子节点数量。
    pub fn child_count(&self, node: NodeId) -> usize {
        self.nodes.get(node).map(|n| n.children.len()).unwrap_or(0)
    }

    /// 获取 WHATWG 节点类型编号。
    ///
    /// 返回值：1=Element, 3=Text, 7=ProcessingInstruction,
    /// 8=Comment, 9=Document, 10=DocumentType, 11=DocumentFragment。
    /// 节点不存在时返回 `None`。
    pub fn node_type(&self, node: NodeId) -> Option<u8> {
        self.nodes.get(node).map(|n| match &n.kind {
            NodeKind::Element(_) => 1,
            NodeKind::Text(_) => 3,
            NodeKind::ProcessingInstruction(_) => 7,
            NodeKind::Comment(_) => 8,
            NodeKind::Document(_) => 9,
            NodeKind::DocumentType(_) => 10,
            NodeKind::DocumentFragment => 11,
            NodeKind::ShadowRoot(_) => 11,
        })
    }

    /// 获取节点所属的文档根节点 ID。
    ///
    /// 沿 parent 链向上走到顶端，返回该根节点。
    /// 节点不存在时返回 `None`。
    pub fn owner_document(&self, node: NodeId) -> Option<NodeId> {
        if !self.contains(node) {
            return None;
        }
        let mut current = node;
        while let Some(parent) = self.nodes.get(current).and_then(|n| n.parent) {
            current = parent;
        }
        Some(current)
    }

    // ── 文本内容 ────────────────────────────────────────────────

    /// 获取节点及其子孙的文本内容（递归拼接所有文本节点）。
    pub fn text_content(&self, id: NodeId) -> Option<String> {
        let node_data = self.nodes.get(id)?;
        match &node_data.kind {
            NodeKind::Text(data) => Some(data.content.clone()),
            NodeKind::Comment(data) => Some(data.content.clone()),
            NodeKind::ProcessingInstruction(data) => Some(data.data.clone()),
            NodeKind::Element(_) | NodeKind::Document(_) | NodeKind::DocumentFragment | NodeKind::ShadowRoot(_) => {
                let mut result = String::new();
                self.collect_text(id, &mut result);
                Some(result)
            }
            NodeKind::DocumentType(_) => None,
        }
    }

    /// 获取节点**直接子**文本节点的内容拼接（spec child text content——不含后代
    /// 元素内文本）。与 [`Self::text_content`]（textContent 递归语义）相对：脚本源
    /// 文本 = script 元素的 child text content（HTML spec prepare-the-script-element
    /// 「source text」）；SVG script（foreign content 按 markup 解析）可嵌套 script
    /// 子元素，二者不同——递归版会把嵌套脚本文本吞进外层源（WPT execution-timing
    /// 138/139/143 判据）。
    /// https://html.spec.whatwg.org/multipage/infrastructure.html#child-text-content
    pub fn child_text_content(&self, id: NodeId) -> Option<String> {
        let node_data = self.nodes.get(id)?;
        match &node_data.kind {
            NodeKind::Text(data) => Some(data.content.clone()),
            NodeKind::Comment(data) => Some(data.content.clone()),
            NodeKind::ProcessingInstruction(data) => Some(data.data.clone()),
            NodeKind::Element(_) | NodeKind::Document(_) | NodeKind::DocumentFragment | NodeKind::ShadowRoot(_) => {
                let mut result = String::new();
                let mut current = self.first_child(id);
                while let Some(child) = current {
                    if let Some(NodeData {
                        kind: NodeKind::Text(text),
                        ..
                    }) = self.nodes.get(child)
                    {
                        result.push_str(&text.content);
                    }
                    current = self.next_sibling(child);
                }
                Some(result)
            }
            NodeKind::DocumentType(_) => None,
        }
    }

    /// 设置节点的 `nodeValue`（spec `dom-node-nodevalue` setter）。
    ///
    /// Text/Comment/ProcessingInstruction 改 content/data；其余（Element/Document/
    /// DocumentFragment/ShadowRoot/DocumentType）no-op——spec：设这些节点 nodeValue 无效
    ///（`nodeValue` getter 对它们返 null，setter 对应 no-op）。
    pub fn set_node_value(&mut self, id: NodeId, value: &str) {
        if let Some(node_data) = self.nodes.get_mut(id) {
            match &mut node_data.kind {
                NodeKind::Text(t) => t.content = value.to_string(),
                NodeKind::Comment(c) => c.content = value.to_string(),
                NodeKind::ProcessingInstruction(p) => p.data = value.to_string(),
                _ => {} // Element/Document/...：spec no-op
            }
        }
    }

    /// 设置节点的文本内容。
    ///
    /// 对于元素节点，会清除所有子节点并创建一个文本节点。
    /// 对于文本节点，直接更新内容。
    pub fn set_text_content(&mut self, id: NodeId, text: &str) {
        if let Some(node_data) = self.nodes.get(id) {
            match &node_data.kind {
                NodeKind::Text(_) => {
                    if let Some(NodeKind::Text(data)) = self.nodes.get_mut(id).map(|n| &mut n.kind) {
                        data.content = text.to_string();
                    }
                }
                NodeKind::Comment(_) => {
                    if let Some(NodeKind::Comment(data)) = self.nodes.get_mut(id).map(|n| &mut n.kind) {
                        data.content = text.to_string();
                    }
                }
                NodeKind::Element(_) | NodeKind::DocumentFragment | NodeKind::ShadowRoot(_) => {
                    // children 结构变化 → 位置索引全清（失效契约见 invalidate_query_pos_index）。
                    self.invalidate_query_pos_index();
                    // 清除所有子节点
                    let children: Vec<NodeId> = self.nodes.get(id).map(|n| n.children.clone()).unwrap_or_default();

                    for child in &children {
                        // 先清理被移除子节点及其后代的 id_map
                        self.remove_id_map_recursive(*child);
                        if let Some(child_data) = self.nodes.get_mut(*child) {
                            child_data.parent = None;
                        }
                    }

                    if let Some(node_data) = self.nodes.get_mut(id) {
                        node_data.children.clear();
                    }

                    // 如果文本非空，创建新的文本节点
                    if !text.is_empty() {
                        let text_id = self.create_text_node(text);
                        if let Some(node_data) = self.nodes.get_mut(id) {
                            node_data.children.push(text_id);
                        }
                        if let Some(text_data) = self.nodes.get_mut(text_id) {
                            text_data.parent = Some(id);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // ── 属性操作（便捷方法） ─────────────────────────────────────

    /// 获取元素节点的指定属性值。
    pub fn get_attribute(&self, id: NodeId, name: &str) -> Option<String> {
        self.nodes.get(id).and_then(|n| match &n.kind {
            NodeKind::Element(elem) => elem.get_attribute(name),
            _ => None,
        })
    }

    /// 获取元素节点指定属性值的零拷贝借用（P11 高频样式匹配路径）。
    pub fn get_attribute_str(&self, id: NodeId, name: &str) -> Option<&str> {
        self.nodes.get(id).and_then(|n| match &n.kind {
            NodeKind::Element(elem) => elem.get_attribute_str(name),
            _ => None,
        })
    }

    /// ns 感知零拷贝属性查找（k38393，[`ElementData::get_attribute_ns`] 的
    /// Document 级形——style-system matcher 样式匹配路径）。
    pub fn get_attribute_ns<'a>(&self, id: NodeId, name: &str, scope: crate::node::AttrNsScope<'a>) -> Option<&str> {
        self.nodes.get(id).and_then(|n| match &n.kind {
            NodeKind::Element(elem) => elem.get_attribute_ns(name, scope),
            _ => None,
        })
    }

    /// 设置元素节点的属性值。
    pub fn set_attribute(&mut self, id: NodeId, name: &str, value: &str) {
        let old_value = self.get_attribute(id, name);

        // HTML 命名空间元素属性名 case-insensitive：effective name 决定 id 属性检测 **和** mutation
        // record 的 attributeName（HTML 小写，与已小写的属性存储一致；SVG/XML 大小写敏感保留）。
        let mut attr_name = name.to_string();
        if let Some(NodeKind::Element(elem)) = self.nodes.get_mut(id).map(|n| &mut n.kind) {
            attr_name = elem.attr_name_effective(name).into_owned();
            elem.set_attribute(name, value);

            // 刀127：内容属性进选择器匹配面 → 内容代际 bump（字段注记）。
            self.content_rev.set(self.content_rev.get().wrapping_add(1));

            // 更新 id 映射
            if attr_name == "id" {
                if let Some(old_id) = &old_value {
                    // k191：精确摘除本节点条目（重复 id 互不误删——id_map 字段注）。
                    if let Some(vec) = self.id_map.get_mut(old_id) {
                        vec.retain(|&n| n != id);
                        if vec.is_empty() {
                            self.id_map.remove(old_id);
                        }
                    }
                }
                // 空字符串不注册到 id_map
                if !value.is_empty() {
                    self.id_map.entry(value.to_string()).or_default().push(id);
                }
            }
        }

        // 记录 mutation（attributeName = effective name；spec HTML 元素为小写 qualified name）
        self.record_mutation(MutationRecord {
            mutation_type: MutationType::Attributes,
            target: id,
            added_nodes: vec![],
            removed_nodes: vec![],
            previous_sibling: None,
            attribute_name: Some(attr_name),
            old_value,
        });
    }

    /// 移除元素节点的指定属性。
    pub fn remove_attribute(&mut self, id: NodeId, name: &str) {
        let old_value = self.get_attribute(id, name);

        let mut attr_name = name.to_string();
        if let Some(NodeKind::Element(elem)) = self.nodes.get_mut(id).map(|n| &mut n.kind) {
            attr_name = elem.attr_name_effective(name).into_owned();
            elem.remove_attribute(name);

            // 刀127：内容属性进选择器匹配面 → 内容代际 bump（字段注记）。
            self.content_rev.set(self.content_rev.get().wrapping_add(1));

            // 更新 id 映射
            if attr_name == "id"
                && let Some(old_id) = &old_value
            {
                // k191：精确摘除本节点条目（同 set_attribute 注）。
                if let Some(vec) = self.id_map.get_mut(old_id) {
                    vec.retain(|&n| n != id);
                    if vec.is_empty() {
                        self.id_map.remove(old_id);
                    }
                }
            }
        }

        if old_value.is_some() {
            self.record_mutation(MutationRecord {
                mutation_type: MutationType::Attributes,
                target: id,
                added_nodes: vec![],
                removed_nodes: vec![],
                previous_sibling: None,
                attribute_name: Some(attr_name),
                old_value,
            });
        }
    }

    /// 检查元素节点是否有指定属性。
    pub fn has_attribute(&self, id: NodeId, name: &str) -> bool {
        self.nodes
            .get(id)
            .map(|n| match &n.kind {
                NodeKind::Element(elem) => elem.has_attribute(name),
                _ => false,
            })
            .unwrap_or(false)
    }

    /// 获取元素节点的所有属性名。
    pub fn attribute_names(&self, id: NodeId) -> Vec<String> {
        self.nodes
            .get(id)
            .map(|n| match &n.kind {
                NodeKind::Element(elem) => elem.attribute_names(),
                _ => vec![],
            })
            .unwrap_or_default()
    }

    // ── 查询 ────────────────────────────────────────────────────

    /// 根据 ID 查找元素节点（O(1) 通过索引）。
    pub fn get_element_by_id(&self, id: &str) -> Option<NodeId> {
        // k191：保序 Vec 取首个＝树序首个（spec getElementById「first」；字段注）。
        let hit = self.id_map.get(id).and_then(|v| v.first().copied())?;
        // s168 封装边界：shadow 树内的 id 不参与 light DOM getElementById（spec
        // shadow tree 查询封装）。shadow_roots 空表快门——现有页零成本；命中后才
        // 沿父链判定 enclosure。
        if self.shadow_roots.is_empty() {
            return Some(hit);
        }
        let mut cur = Some(hit);
        while let Some(node) = cur {
            if matches!(self.nodes.get(node).map(|n| &n.kind), Some(NodeKind::ShadowRoot(_))) {
                return None;
            }
            cur = self.parent_node(node);
        }
        Some(hit)
    }

    /// 根据标签名查找所有匹配的元素节点。
    pub fn get_elements_by_tag_name(&self, tag: &str) -> Vec<NodeId> {
        let mut result = Vec::new();
        self.collect_by_tag_name(self.root, tag, &mut result);
        result
    }

    /// 单次 DFS 收集多个 tag 的元素（合并多次 `get_elements_by_tag_name` 的全树
    /// 遍历——pipeline 每帧对 meta/style/img 等多次遍历，合并后遍历次数减半）。
    pub fn get_elements_by_tag_names(&self, tags: &[&str]) -> Vec<NodeId> {
        let mut result = Vec::new();
        self.collect_by_tag_names(self.root, tags, &mut result);
        result
    }

    /// 根据命名空间和标签名查找所有匹配的元素节点。
    ///
    /// - `namespace` 为 `Some(ns)` 时匹配指定命名空间，为 `None` 时匹配任意命名空间（通配）。
    /// - `local_name` 为 `"*"` 时匹配所有元素（通配），否则匹配指定标签名。
    pub fn get_elements_by_tag_name_ns(&self, namespace: Option<&str>, local_name: &str) -> Vec<NodeId> {
        let mut result = Vec::new();
        self.collect_by_tag_name_ns(self.root, namespace, local_name, &mut result);
        result
    }

    /// 根据类名查找所有匹配的元素节点。
    pub fn get_elements_by_class_name(&self, class: &str) -> Vec<NodeId> {
        let mut result = Vec::new();
        self.collect_by_class_name(self.root, class, &mut result);
        result
    }

    /// 在指定节点的子树中查找第一个匹配选择器的元素。
    ///
    /// 支持简单选择器及后代（空格）、子（`>`）组合器，以及**逗号分隔的选择器列表**
    ///（spec `querySelector` 接受列表——R57 FV M3：`form.querySelectorAll('input, button')`
    /// 等子树/文档级列表查询；旧实现把列表当单选择器解析失败 → 空结果）。
    pub fn query_selector(&self, root: NodeId, selector: &str) -> Option<NodeId> {
        if let Some(parts) = crate::query::split_top_level_selector_list(crate::trim_ascii_ws(selector))
            && parts.len() > 1
        {
            // 列表：单次 DFS 文档序，首个命中任一段（chain 解析失败的段跳过）。
            let chains: Vec<std::sync::Arc<crate::query::SelectorChain>> =
                parts.iter().filter_map(|p| self.cached_selector_chain(p)).collect();
            // R145：任一段显式寻址 template → direct-address 例外（不跳过 template 子树）。
            let skip = !chains.iter().any(|c| Self::chain_addresses_template(c));
            return self.find_first_matching_chains_opt(root, &chains, skip);
        }
        let chain = self.cached_selector_chain(crate::trim_ascii_ws(selector))?;
        if chain.parts.len() == 1 {
            return self.find_first_matching_opt(root, &chain.parts[0], true);
        }
        // R145：单 compound 不可能是 template 直下寻址（无组合器），恒跳过；组合链按
        // 是否显式含 template 段决定。
        let skip = !Self::chain_addresses_template(&chain);
        self.find_first_matching_chain_opt(root, &chain, skip)
    }

    /// 在指定节点的子树中查找所有匹配选择器的元素。
    ///
    /// 支持逗号分隔的选择器列表（spec 语义；文档序、去重——每个节点只判一次）。
    pub fn query_selector_all(&self, root: NodeId, selector: &str) -> Vec<NodeId> {
        if let Some(parts) = crate::query::split_top_level_selector_list(crate::trim_ascii_ws(selector))
            && parts.len() > 1
        {
            let chains: Vec<std::sync::Arc<crate::query::SelectorChain>> =
                parts.iter().filter_map(|p| self.cached_selector_chain(p)).collect();
            let mut result = Vec::new();
            // R145：同 query_selector 的 template direct-address 例外。
            let skip = !chains.iter().any(|c| Self::chain_addresses_template(c));
            self.collect_matching_chains_opt(root, &chains, &mut result, skip);
            return result;
        }
        let chain = match self.cached_selector_chain(crate::trim_ascii_ws(selector)) {
            Some(c) => c,
            None => return vec![],
        };
        if chain.parts.len() == 1 {
            let mut result = Vec::new();
            self.collect_matching_opt(root, &chain.parts[0], &mut result, true);
            return result;
        }
        // R145：组合链候选收集按是否显式含 template 段决定跳过策略（chain 过滤本体
        // 逐候选判定，无需跳过语义）。
        let skip = !Self::chain_addresses_template(&chain);
        let mut candidates = Vec::new();
        self.collect_matching_opt(root, &chain.parts[chain.parts.len() - 1], &mut candidates, skip);
        candidates
            .into_iter()
            .filter(|id| self.node_matches_selector_chain(*id, &chain))
            .collect()
    }

    /// 元素是否匹配选择器（spec `dom-element-matches` / `Element.prototype.matches`）。
    ///
    /// 支持**复合选择器**（tag/`*`/`#id`/`.class`/`[attr]`+运算符/复合/伪类——经 `parse_simple_selector`
    /// 解析单 compound + `element_matches_selector` 含伪类位置评估）。**不支持组合器**（`>`/` `/
    /// `+`/`~`）——spec matches 须以元素为 scope 评估组合器链，本实现 best-effort 仅 compound
    ///（常见用法，如 `el.matches('.btn')`/`'div.active'`）；非法/组合器选择器 → `false`（不 panic）。
    /// 非 Element 节点 → `false`。
    pub fn matches(&self, node: NodeId, selector: &str) -> bool {
        let Some(simple) = self.cached_simple_selector(crate::trim_ascii_ws(selector)) else {
            return false;
        };
        self.element_matches_selector(node, &simple)
    }

    /// 最近匹配选择器的祖先（含自身）（spec `dom-element-closest` / `Element.prototype.closest`）。
    ///
    /// 从 `node` 沿 parent 链上溯（含自身），返首个匹配**复合选择器**的节点 NodeId；无匹配 → `None`。
    /// 同 [`Self::matches`]：仅 compound（无组合器）；非法选择器 → `None`。
    pub fn closest(&self, node: NodeId, selector: &str) -> Option<NodeId> {
        let simple = self.cached_simple_selector(crate::trim_ascii_ws(selector))?;
        let mut cur = Some(node);
        while let Some(c) = cur {
            if self.element_matches_selector(c, &simple) {
                return Some(c);
            }
            cur = self.parent_node(c);
        }
        None
    }

    // ── 规范化 ──────────────────────────────────────────────────

    /// 规范化指定节点的子树。
    ///
    /// 遵循 WHATWG DOM 规范中 `Node.normalize()` 的语义：
    /// - 合并相邻的 Text 节点（将后续文本内容追加到第一个文本节点，然后移除后续节点）
    /// - 移除空的 Text 节点（内容为 `""` 的文本节点）
    /// - 递归处理 Element 类型的子节点
    pub fn normalize(&mut self, node_id: NodeId) {
        if !self.contains(node_id) {
            return;
        }

        let children = self.child_nodes(node_id);

        // 第一遍：递归处理 Element 子节点（先处理深层，再处理浅层）
        for &child in &children {
            let is_element = self
                .nodes
                .get(child)
                .map(|n| matches!(n.kind, NodeKind::Element(_)))
                .unwrap_or(false);
            if is_element {
                self.normalize(child);
            }
        }

        // 第二遍：收集需要移除和合并的文本节点信息
        // 遍历子节点列表，合并相邻文本节点，移除空文本节点
        let mut to_remove: Vec<NodeId> = Vec::new();
        let mut i = 0;
        let len = children.len();

        while i < len {
            let child = children[i];
            let is_text = self
                .nodes
                .get(child)
                .map(|n| matches!(n.kind, NodeKind::Text(_)))
                .unwrap_or(false);

            if is_text {
                let is_empty = self
                    .nodes
                    .get(child)
                    .and_then(|n| match &n.kind {
                        NodeKind::Text(d) => Some(d.content.is_empty()),
                        _ => None,
                    })
                    .unwrap_or(false);

                if is_empty {
                    // 空文本节点，标记移除
                    to_remove.push(child);
                } else {
                    // 收集后续相邻的文本节点，合并到当前节点。
                    // synthetic 边界屏障（见 [`NodeData::synthetic`]）：伪元素替身文本
                    // 不与真实文本互相合并——替身内容并进真实节点会经 textContent/
                    // 序列化泄漏；真实内容并进替身则随替身从序列化消失，双侧都是丢失。
                    let child_synthetic = self.nodes.get(child).map(|n| n.synthetic).unwrap_or(false);
                    let mut j = i + 1;
                    while j < len {
                        let next = children[j];
                        let next_is_text = self
                            .nodes
                            .get(next)
                            .map(|n| matches!(n.kind, NodeKind::Text(_)))
                            .unwrap_or(false);
                        if !next_is_text {
                            break;
                        }
                        let next_synthetic = self.nodes.get(next).map(|n| n.synthetic).unwrap_or(false);
                        if next_synthetic != child_synthetic {
                            break;
                        }
                        // 追加文本内容到当前节点
                        let next_content = self
                            .nodes
                            .get(next)
                            .and_then(|n| match &n.kind {
                                NodeKind::Text(d) => Some(d.content.clone()),
                                _ => None,
                            })
                            .unwrap_or_default();
                        if let Some(NodeKind::Text(data)) = self.nodes.get_mut(child).map(|n| &mut n.kind) {
                            data.content.push_str(&next_content);
                        }
                        to_remove.push(next);
                        j += 1;
                    }
                    i = j;
                    continue;
                }
            }
            i += 1;
        }

        // 第三遍：从父节点子列表中移除标记的节点，清除父引用
        // （有移除才失效——children 结构变化契约见 invalidate_query_pos_index）
        if !to_remove.is_empty() {
            self.invalidate_query_pos_index();
        }
        for &id in &to_remove {
            if let Some(parent_data) = self.nodes.get_mut(node_id) {
                parent_data.children.retain(|&c| c != id);
            }
            if let Some(child_data) = self.nodes.get_mut(id) {
                child_data.parent = None;
            }
        }
    }

    // ── quirks mode ─────────────────────────────────────────────

    /// 获取文档的 quirks mode。
    pub fn quirks_mode(&self) -> QuirksMode {
        match &self.nodes.get(self.root).map(|n| &n.kind) {
            Some(NodeKind::Document(data)) => data.quirks_mode,
            _ => QuirksMode::NoQuirks,
        }
    }

    /// 设置文档的 quirks mode。
    pub fn set_quirks_mode(&mut self, mode: QuirksMode) {
        if let Some(NodeKind::Document(data)) = self.nodes.get_mut(self.root).map(|n| &mut n.kind) {
            data.quirks_mode = mode;
        }
    }

    // ── document URL（页面地址，导航层注入）──────────────────────

    /// 获取文档 URL（`document.URL`/`documentURI` 读）。未注入 → `None`。
    pub fn url(&self) -> Option<&str> {
        self.url.as_deref()
    }

    /// 注入文档 URL（engine 在页面加载后调，来自导航层）。
    pub fn set_url(&mut self, url: Option<String>) {
        self.url = url;
    }

    /// XML 文档形态旗标读（语言解析消费面，见字段注）。
    pub fn xml_form(&self) -> bool {
        self.xml_form
    }

    /// 注入 XML 文档形态旗标（runner 语料载入按页面 MIME 形态调）。
    pub fn set_xml_form(&mut self, on: bool) {
        self.xml_form = on;
    }

    /// 文档编码标签（`document.characterSet` 消费；spec meta prescan 产物——label 原值，
    /// 名称归一由消费方完成）。
    pub fn encoding_label(&self) -> Option<&str> {
        self.encoding_label.as_deref()
    }

    /// 注入文档编码标签（解析期 prescan 调）。
    pub fn set_encoding_label(&mut self, label: Option<String>) {
        self.encoding_label = label;
    }

    /// 文档 scripting 旗标（noscript 解析/序列化分流消费）。
    pub fn scripting_enabled(&self) -> bool {
        self.scripting_enabled
    }

    /// 注入文档 scripting 旗标（解析期按文档形态调：inert 文档 false）。
    pub fn set_scripting_enabled(&mut self, enabled: bool) {
        self.scripting_enabled = enabled;
    }

    /// k356（wptfyi-dom）：注入流式 token 序侧表（DomBuilder opt-in 记账 →
    /// `into_document` 搬移通道）；读取面 [`Self::token_meta`]。
    pub fn set_token_meta(&mut self, meta: HashMap<NodeId, crate::parser::TokenMeta>) {
        self.token_meta = Some(meta);
    }

    /// k356（wptfyi-dom）：流式 token 序侧表读取面（仅 opt-in fragment 解析携带）。
    pub fn token_meta(&self) -> Option<&HashMap<NodeId, crate::parser::TokenMeta>> {
        self.token_meta.as_ref()
    }

    /// 注入运行时焦点元素（engine JS 桥在 `element.focus()`/`element.blur()` 时调）。
    /// 判定面见 `focus` 子模块（`is_focus_element`/`has_focus_within`）。
    pub fn set_focus_element(&mut self, id: Option<NodeId>) {
        self.focus_element = id;
        // M2-S196（html-semantics focus 时序域，2026-11-01）：焦点迁移终结按压态
        //（:active 单槽——Space 按住 Tab 离开 / pointer 按住 Tab 离开的清除面，
        // WPT checkable-active-onblur 族钉面；无 keyup/pointerup 到达前 blur 即
        // 终结）。同元素 no-op 由调用方守卫（`native_element_focus_invoke` 已聚焦
        // 早返；shim focus `_activeElKey` 同守卫），不在此复判。
        self.active_element = None;
    }

    /// 注入运行时按压态元素（`:active`；shim trusted UA 按压面经 engine 桥调）。
    /// 判定面见 `focus` 子模块（`is_active_element`）。
    pub fn set_active_element(&mut self, id: Option<NodeId>) {
        self.active_element = id;
    }

    /// 注入运行时模态 dialog 集合（engine 管线 render 后 fresh-parse 时从 retained
    /// 模态 selector 列表注入，镜像 `set_focus_element` 通道）。判定面见 `modal`
    /// 子模块（`is_modal_dialog`）。
    pub fn set_modal_dialogs(&mut self, ids: Vec<NodeId>) {
        self.modal_dialogs = ids;
    }

    /// 读当前运行时模态 dialog 集合（s377：gCS 代际槽注入面比对新旧集用——
    /// modal 态变化才付定向重算，见 engine `apply_runner_modal_state`）。
    pub fn modal_dialogs(&self) -> &[NodeId] {
        &self.modal_dialogs
    }

    /// 注入运行时 popover showing 集合（engine 管线 render fresh-parse 从 retained
    /// showing selector 列表注入 / shim 同步通道经 gCS 代际槽注入，镜像
    /// `set_modal_dialogs` 通道）。判定面见 `popover` 子模块（`is_popover_showing`）。
    pub fn set_popover_showing(&mut self, ids: Vec<NodeId>) {
        self.popover_showing = ids;
    }

    /// 读当前运行时 popover showing 集合（镜像 `modal_dialogs` 读形：gCS 代际槽
    /// 注入面比对新旧集用，showing 态变化才付定向重算，见 engine
    /// `apply_runner_popover_showing_state`）。
    pub fn popover_showing(&self) -> &[NodeId] {
        &self.popover_showing
    }

    /// 注入运行时过滤 option 集合（filterable select `:filtered`；shim 过滤算法
    /// 经 engine 桥线程局槽逐查询注入，镜像 `set_active_element` 通道）。判定面见
    /// `filtered` 子模块（`is_filtered_option`）。
    pub fn set_filtered_options(&mut self, ids: Vec<NodeId>) {
        self.filtered_options = ids;
    }

    /// 注入 customizable select picker 开合态（刀 k509；shim `_zwSelPickerSetOpen`
    /// 经 engine 桥线程局槽逐查询注入，镜像 `set_filtered_options` 通道）。`Some`
    /// 即单开注册表换主（spec：同一时刻至多一个 picker 开启，css-ui-6 §picker），
    /// `None` 关闭。判定面见 `is_select_picker_open`。
    pub fn set_select_picker_open(&mut self, id: Option<NodeId>) {
        self.select_picker_open = id;
    }

    /// 判定 `node` 是否当前 picker 开启中的 customizable select（`:open` SELECT 臂
    /// 权威；CSS matcher 与 DOM 查询共享）。未注入/非开启 → false。
    pub fn is_select_picker_open(&self, node: NodeId) -> bool {
        self.select_picker_open == Some(node)
    }

    /// 当前 picker 开启节点（如有）——shim 状态机对账用（k509）。
    pub fn select_picker_open_node(&self) -> Option<NodeId> {
        self.select_picker_open
    }

    /// 注入运行时文档级编辑模式（`document.designMode`；shim setter 经 engine 桥
    /// 线程局槽逐查询注入，镜像 `set_filtered_options` 通道）。判定面见 `form_state`
    /// 子模块（`is_effectively_read_write` 编辑宿主臂）。
    /// https://html.spec.whatwg.org/multipage/interaction.html#designMode
    pub fn set_design_mode(&mut self, on: bool) {
        self.design_mode = on;
    }

    /// 获取文档 referrer（`document.referrer` 读，spec `dom-document-referrer`）。
    /// 来源页 URL（导航前的页面）；未注入 → `None`。
    pub fn referrer(&self) -> Option<&str> {
        self.referrer.as_deref()
    }

    /// 注入文档 referrer（engine 在页面加载后调，来自导航层 = 导航前的页面 URL）。
    pub fn set_referrer(&mut self, referrer: Option<String>) {
        self.referrer = referrer;
    }

    /// R174（js-dom M4）：按标记属性把元素命名空间置空（shim 序列化协议——
    /// `_zwMSerialize` 对无 ns 元素（`!namespaceURI`——WebIDL 下 null/"" 归一）
    /// 输出 `data-zw-empty-ns` 内部属性，engine re-parse 后经此还原，使
    /// `|div`/`|*`（NsKind::EmptyNs）可命中）。扫全树：带标记的元素 ns 置空 +
    /// 剔标记属性（对快照零污染）。spec 依据 selectors-4 §6.1 type selector
    /// 的 empty namespace 语义。
    pub fn apply_empty_ns_markers(&mut self) {
        let ids: Vec<NodeId> = self.collect_descendants(self.root());
        for id in ids {
            let Some(node) = self.get_mut(id) else { continue };
            let NodeKind::Element(elem) = &mut node.kind else {
                continue;
            };
            let Some(marker_idx) = elem
                .attributes
                .iter()
                .position(|attr| attr.name.local.as_ref() == "data-zw-empty-ns")
            else {
                continue;
            };
            elem.attributes.remove(marker_idx);
            elem.name.ns = markup5ever::Namespace::from("");
        }
    }

    // ── content is XML / XHTML ──────────────────────────────────

    /// 文档内容是否按 XML/XHTML 语义处理（影响选择器大小写敏感性等）。
    ///
    /// ZW 用 html5ever 统一按 HTML 解析，但对 WPT `.xht`/`.xhtml` 文档须按 XML 语义
    /// 处理选择器大小写（CSS Selectors §6.3：HTML 不敏感、XML 敏感）。
    pub fn content_is_xml(&self) -> bool {
        match &self.nodes.get(self.root).map(|n| &n.kind) {
            Some(NodeKind::Document(data)) => data.content_is_xml,
            _ => false,
        }
    }

    /// 设置文档的 XML/XHTML 内容语义标志。
    pub fn set_content_is_xml(&mut self, is_xml: bool) {
        if let Some(NodeKind::Document(data)) = self.nodes.get_mut(self.root).map(|n| &mut n.kind) {
            data.content_is_xml = is_xml;
        }
    }

    /// 检测文档是否为 XHTML 并设置 `content_is_xml` 标志。
    ///
    /// 判据：根的子节点中存在 `DocumentType`，且其 `public_id` 含 "XHTML"（大小写不敏感，
    /// 匹配 `-//W3C//DTD XHTML 1.0//EN` 等所有 XHTML DOCTYPE）。这是 WPT `.xht`/`.xhtml`
    /// 文件的标准标记（10618/10633 含此信号）。
    ///
    /// 在 `DomBuilder::into_document` 收尾处调用；对纯 HTML 文档（无 DOCTYPE 或 HTML5 DOCTYPE）
    /// 保持 `false`，行为不变。
    pub fn detect_and_set_content_is_xml(&mut self) {
        let is_xml = self
            .child_nodes(self.root)
            .iter()
            .any(|child| match self.get(*child).map(|n| &n.kind) {
                Some(NodeKind::DocumentType(dt)) => dt
                    .public_id
                    .as_deref()
                    .is_some_and(|pid| pid.to_ascii_lowercase().contains("xhtml")),
                _ => false,
            });
        self.set_content_is_xml(is_xml);
        if is_xml {
            self.split_prefixed_foreign_element_names();
        }
    }

    /// R3932（XML QName）：XHTML 文档中带前缀的元素名拆分——html5ever HTML 模式把
    /// `<svg:svg>` 整体存为 `local = "svg:svg"`（前缀不拆），CSS 类型选择器 `svg` 与
    /// `get_elements_by_tag_name("svg")` 均不命中 → 元素样式全丢
    /// （absolute-replaced-width-038：svg 的 position:absolute/height 全丢，渲成流内 0 高）。
    /// XML 模式（content_is_xml）下前缀 tag 是合法 QName，local 应为 `:` 后段
    ///（XML Namespaces §3：QName = prefix `:` local）。仅修正 local，ns/prefix 不动
    ///（matcher 按 local 比较，与既有 namespace 语义正交）。仅 content_is_xml 文档启用，
    /// 纯 HTML 文档中 `<svg:svg>` 本是未知元素（chromium text/html 同样不识别），不拆。
    fn split_prefixed_foreign_element_names(&mut self) {
        fn walk(doc: &mut Document, id: NodeId) {
            if let Some(NodeKind::Element(elem)) = doc.get_mut(id).map(|n| &mut n.kind) {
                // 零分配快路径：绝大多数元素名无 ':'（ borrow 检查用裸字节扫描），
                // 仅含 ':' 时才拆（XHTML 前缀元素是少数）。
                let local = &elem.name.local;
                let bytes = local.as_bytes();
                if let Some(colon) = bytes.iter().position(|&b| b == b':')
                    && colon + 1 < bytes.len()
                {
                    let after = local[colon + 1..].to_string();
                    elem.name.local = markup5ever::LocalName::from(after);
                }
            }
            for c in doc.child_nodes(id) {
                walk(doc, c);
            }
        }
        walk(self, self.root);
    }

    // ── MutationObserver ────────────────────────────────────────

    /// 注册 MutationObserver。
    pub fn add_observer(&mut self, observer: MutationObserver) {
        self.observers.push(observer);
    }

    /// 获取待处理的 mutation 记录。
    pub fn take_mutation_records(&mut self) -> Vec<MutationRecord> {
        std::mem::take(&mut self.pending_mutations)
    }

    /// 处理待处理的 mutation 记录（通知所有 observer）。
    pub fn process_mutations(&mut self) {
        let records: Vec<MutationRecord> = std::mem::take(&mut self.pending_mutations);
        for observer in &self.observers {
            observer.notify(&records);
        }
    }

    /// 移除所有已注册的 MutationObserver（相当于 disconnect）。
    pub fn clear_observers(&mut self) {
        self.observers.clear();
    }

    // ── 事件系统 ─────────────────────────────────────────────────

    /// 为指定节点添加事件监听器。
    ///
    /// `event_type` 是事件类型名（如 "click"、"input"）。
    /// `callback` 是事件触发时的回调函数。
    /// `capture` 为 true 时监听器在捕获阶段触发，否则在冒泡阶段触发。
    pub fn add_event_listener(&mut self, node: NodeId, event_type: &str, callback: EventListenerFn, capture: bool) {
        let key = (node, event_type.to_string());
        self.event_listeners
            .entry(key)
            .or_default()
            .push(ListenerEntry { callback, capture });
    }

    /// 移除指定节点上的所有指定类型的事件监听器。
    ///
    /// 返回被移除的监听器数量。
    pub fn remove_event_listener(&mut self, node: NodeId, event_type: &str) -> usize {
        let key = (node, event_type.to_string());
        self.event_listeners.remove(&key).map(|v| v.len()).unwrap_or(0)
    }

    /// 移除指定节点上的所有事件监听器。
    pub fn remove_all_event_listeners(&mut self, node: NodeId) {
        self.event_listeners.retain(|(n, _), _| *n != node);
    }

    /// 向指定节点派发事件。
    ///
    /// 根据 `event.bubbles()` 决定是否冒泡传播：
    /// 1. 捕获阶段：从文档根到目标节点的路径上，触发 `capture = true` 的监听器
    /// 2. 目标阶段：在目标节点上触发所有监听器
    /// 3. 冒泡阶段：从目标节点到文档根的路径上，触发 `capture = false` 的监听器
    ///
    /// 返回 `true` 表示事件未被取消（默认行为可执行），`false` 表示 `preventDefault()` 被调用。
    pub fn dispatch_event(&self, target: NodeId, event: &mut Event) -> bool {
        event.init_for_dispatch(target);

        // 构建从根到目标的祖先路径（不含目标自身）
        let path = self.ancestor_path(target);

        // 1. 捕获阶段：从根向目标方向（path 已是从根到目标的顺序）
        event.phase = EventPhase::Capturing;
        for &node in &path {
            event.current_target = Some(node);
            self.invoke_listeners(node, event, true);
            if event.propagation_stopped() {
                break;
            }
        }

        // 2. 目标阶段
        if !event.propagation_stopped() {
            event.phase = EventPhase::AtTarget;
            event.current_target = Some(target);
            self.invoke_listeners(target, event, false);
        }

        // 3. 冒泡阶段：从目标向根方向（反序遍历 path）
        if event.bubbles() && !event.propagation_stopped() {
            event.phase = EventPhase::Bubbling;
            for &node in path.iter().rev() {
                event.current_target = Some(node);
                self.invoke_listeners(node, event, false);
                if event.propagation_stopped() {
                    break;
                }
            }
        }

        event.current_target = None;
        !event.default_prevented()
    }

    /// 获取指定节点上已注册的指定类型监听器数量。
    pub fn listener_count(&self, node: NodeId, event_type: &str) -> usize {
        let key = (node, event_type.to_string());
        self.event_listeners.get(&key).map(|v| v.len()).unwrap_or(0)
    }

    /// 调用节点上的监听器。
    ///
    /// `capture_only` 为 true 时只调用捕获阶段的监听器，
    /// 为 false 时在目标阶段调用所有监听器、在冒泡阶段只调用非捕获监听器。
    ///
    /// `stopPropagation` 允许当前节点上剩余的监听器继续执行，但阻止传播到其他节点。
    /// `stopImmediatePropagation` 立即停止，不再调用当前节点上的后续监听器。
    fn invoke_listeners(&self, node: NodeId, event: &mut Event, capture_only: bool) {
        let key = (node, event.event_type().to_string());
        let listeners = match self.event_listeners.get(&key) {
            Some(l) => l,
            None => return,
        };

        for entry in listeners {
            // 捕获阶段只调用 capture=true 的监听器
            // 目标和冒泡阶段只调用 capture=false 的监听器
            // 但在目标阶段（AtTarget），两种都调用
            let at_target = event.phase() == EventPhase::AtTarget;
            if capture_only && !entry.capture {
                continue;
            }
            if !capture_only && !at_target && entry.capture {
                continue;
            }

            // stopImmediatePropagation 已设置则不再调用后续监听器
            if event.immediate_propagation_stopped() {
                break;
            }

            (entry.callback)(event);
        }
    }

    /// 获取从节点到文档根的祖先路径（不含文档根，不含节点自身）。
    fn ancestor_path(&self, node: NodeId) -> Vec<NodeId> {
        let mut path = Vec::new();
        let mut current = node;
        while let Some(parent) = self.nodes.get(current).and_then(|n| n.parent) {
            path.push(parent);
            current = parent;
        }
        path.reverse();
        path
    }

    // ── 内部辅助方法 ────────────────────────────────────────────

    /// 递归移除节点及其后代在 id_map 中的条目。
    ///
    /// 当节点从文档树中移除时调用，确保 `get_element_by_id` 不再返回已移除的节点。
    /// WC-M2（web-components goal）：摘除单节点的 id 索引条目（contents 子的 id 不入
    /// 文档索引——spec the-template-element，contents 不在文档树）。
    pub fn remove_id_entry(&mut self, id_val: &str, node: NodeId) {
        // k191：Vec 保序表按 NodeId 精确摘除（同 id 多条目互不误删）。
        if let Some(vec) = self.id_map.get_mut(id_val) {
            vec.retain(|&n| n != node);
            if vec.is_empty() {
                self.id_map.remove(id_val);
            }
        }
    }

    fn remove_id_map_recursive(&mut self, id: NodeId) {
        // 收集当前节点的 id（如果有）
        let node_id_value = self.nodes.get(id).and_then(|n| match &n.kind {
            NodeKind::Element(elem) => elem.id.clone(),
            _ => None,
        });
        if let Some(ref id_val) = node_id_value {
            // k191：按 NodeId 精确摘除——重复 id 时裸 remove 会把首个映射随第二
            // 个节点的删除一并丢（id_map 字段注）。
            if let Some(vec) = self.id_map.get_mut(id_val) {
                vec.retain(|&n| n != id);
                if vec.is_empty() {
                    self.id_map.remove(id_val);
                }
            }
        }
        // 递归处理子节点
        let children = self.nodes.get(id).map(|n| n.children.clone()).unwrap_or_default();
        for child in children {
            self.remove_id_map_recursive(child);
        }
    }

    /// 递归注册节点及其后代的 id 到 id_map。
    ///
    /// 当节点插入文档树时调用，使 `get_element_by_id` 能找到新插入的节点。
    fn register_id_map_recursive(&mut self, node_id: NodeId) {
        // 收集当前节点的 id（如果有）
        let id_value = self.nodes.get(node_id).and_then(|n| match &n.kind {
            NodeKind::Element(elem) => elem.id.clone(),
            _ => None,
        });
        if let Some(ref id_val) = id_value {
            // k191：first-wins 注册（同 id 已有映射不覆盖——id_map 字段注）。
            self.id_map.entry(id_val.clone()).or_default().push(node_id);
        }
        // 递归处理子节点
        let children = self.nodes.get(node_id).map(|n| n.children.clone()).unwrap_or_default();
        for child in children {
            self.register_id_map_recursive(child);
        }
    }

    /// 从父节点分离节点（不删除节点本身）。
    fn detach(&mut self, id: NodeId) {
        let old_parent = self.nodes.get(id).and_then(|n| n.parent);
        if let Some(parent) = old_parent
            && let Some(parent_data) = self.nodes.get_mut(parent)
        {
            parent_data.children.retain(|&c| c != id);
        }
        if let Some(node_data) = self.nodes.get_mut(id) {
            node_data.parent = None;
        }
    }

    /// 检查 `ancestor` 是否是 `descendant` 的祖先。
    fn is_ancestor(&self, ancestor: NodeId, descendant: NodeId) -> bool {
        let mut current = descendant;
        let mut visited = 0;
        let max_depth = self.nodes.len();

        while let Some(node) = self.nodes.get(current) {
            if current == ancestor {
                return true;
            }
            match node.parent {
                Some(p) => {
                    current = p;
                    visited += 1;
                    if visited > max_depth {
                        break; // 防止循环
                    }
                }
                None => break,
            }
        }
        false
    }

    /// 递归收集文本内容。
    fn collect_text(&self, id: NodeId, result: &mut String) {
        let node_data = match self.nodes.get(id) {
            Some(n) => n,
            None => return,
        };

        match &node_data.kind {
            NodeKind::Text(data) => {
                result.push_str(&data.content);
            }
            NodeKind::Element(_) | NodeKind::Document(_) | NodeKind::DocumentFragment | NodeKind::ShadowRoot(_) => {
                for &child in &node_data.children {
                    self.collect_text(child, result);
                }
            }
            _ => {}
        }
    }

    /// 递归收集指定标签名的元素。
    fn collect_by_tag_names(&self, id: NodeId, tags: &[&str], result: &mut Vec<NodeId>) {
        let node_data = match self.nodes.get(id) {
            Some(n) => n,
            None => return,
        };
        if let NodeKind::Element(elem) = &node_data.kind
            && tags.iter().any(|t| elem.local_name().eq_ignore_ascii_case(t))
        {
            result.push(id);
        }
        for &child in &node_data.children {
            if self.is_shadow_root_node(child) {
                continue;
            }
            self.collect_by_tag_names(child, tags, result);
        }
    }

    fn collect_by_tag_name(&self, id: NodeId, tag: &str, result: &mut Vec<NodeId>) {
        let node_data = match self.nodes.get(id) {
            Some(n) => n,
            None => return,
        };

        if let NodeKind::Element(elem) = &node_data.kind
            && elem.local_name().eq_ignore_ascii_case(tag)
        {
            result.push(id);
        }

        for &child in &node_data.children {
            if self.is_shadow_root_node(child) {
                continue;
            }
            self.collect_by_tag_name(child, tag, result);
        }
    }

    /// 递归收集指定命名空间和标签名的元素。
    fn collect_by_tag_name_ns(&self, id: NodeId, namespace: Option<&str>, local_name: &str, result: &mut Vec<NodeId>) {
        let node_data = match self.nodes.get(id) {
            Some(n) => n,
            None => return,
        };

        if let NodeKind::Element(elem) = &node_data.kind {
            let ns_match = match namespace {
                Some(ns) => elem.namespace() == ns,
                None => true,
            };
            let name_match = local_name == "*" || elem.local_name().eq_ignore_ascii_case(local_name);
            if ns_match && name_match {
                result.push(id);
            }
        }

        let children: Vec<NodeId> = node_data.children.to_vec();
        for child in children {
            if self.is_shadow_root_node(child) {
                continue;
            }
            self.collect_by_tag_name_ns(child, namespace, local_name, result);
        }
    }

    /// 递归收集指定类名的元素。
    fn collect_by_class_name(&self, id: NodeId, class: &str, result: &mut Vec<NodeId>) {
        let node_data = match self.nodes.get(id) {
            Some(n) => n,
            None => return,
        };

        if let NodeKind::Element(elem) = &node_data.kind
            && elem.class_list.iter().any(|c| c == class)
        {
            result.push(id);
        }

        let children: Vec<NodeId> = node_data.children.to_vec();
        for child in children {
            if self.is_shadow_root_node(child) {
                continue;
            }
            self.collect_by_class_name(child, class, result);
        }
    }

    /// 获取节点的上一个兄弟节点（内部）。
    fn prev_sibling_of(&self, id: NodeId) -> Option<NodeId> {
        self.previous_sibling(id)
    }

    /// 获取父节点最后一个子节点的上一个兄弟（用于 mutation 记录）。
    fn prev_sibling_of_last_child(&self, parent: NodeId) -> Option<NodeId> {
        let children = self.nodes.get(parent).map(|n| &n.children)?;
        if children.len() >= 2 {
            Some(children[children.len() - 2])
        } else {
            None
        }
    }

    /// 记录 mutation（内部）。
    fn record_mutation(&mut self, record: MutationRecord) {
        self.pending_mutations.push(record);
    }

    /// js-dom M4 R145：节点子树是否对 light-DOM 查询**不可见**。
    ///
    /// `<template>` 的子按 spec（HTML §4.7.4 the-template-element）放 inert
    /// DocumentFragment（template contents），**不是 template 元素的文档树后代**——
    /// `querySelector(All)` 不进入 template 子树（template 元素自身可命中）。ZW 解析器
    /// 暂把 contents 内联为 template 子（`get_template_contents` 返目标自身，见
    /// parser.rs），故在查询遍历处等效排除。WPT dom/events/pointer-event-document-move：
    /// `document.querySelector('p')` 误命中 template 内解析产物 `<p>` 而非 body 上
    /// append 的真 `<p>`（文档序 template 在前），click 打到错误节点。
    ///
    /// **例外**：`enter_templates` 路径（选择器显式含 `template` 段——结构路径
    /// `body > template > p:nth-child(1)` 等 direct-address 语义）不跳过——shim 的
    /// `template.content` 子代理（`__zw_child_nodes` 生成的 sel）依赖该路径可解析。
    /// https://html.spec.whatwg.org/multipage/scripting.html#the-template-element
    fn is_query_opaque(&self, id: NodeId) -> bool {
        // WC-M2 收敛：`get_template_contents` 真实化后，解析产物进 contents fragment
        //（不在 children），查询遍历天然不进入；children 中的节点是真 light-DOM 子
        //（appendChild），查询**应**命中。恒 false（R145 例外规则随数据面真实化自然消亡；
        // 函数与调用点保留——skip_templates 形态留给 shim 老路径过渡期）。
        let _ = id;
        false
    }

    /// s168：节点是否为 ShadowRoot（文档域查询/收集的封装边界门——ShadowRoot 挂
    /// 宿主 children 下，裸递归会穿透；spec shadow tree 不参与 light DOM 查询，
    /// https://dom.spec.whatwg.org/#shadow-trees）。查询族在子代下降处跳过整个
    /// shadow 子树；`collect_descendants` 为裸工具不设门（消费者自决）。
    fn is_shadow_root_node(&self, id: NodeId) -> bool {
        self.nodes
            .get(id)
            .is_some_and(|n| matches!(n.kind, NodeKind::ShadowRoot(_)))
    }

    /// 节点是否为 `<template>` 元素（R328，供 engine 提取层判定 template 内容
    /// inert——脚本不执行、脚本计数仍按文档序递增）。
    pub fn is_template_element(&self, id: NodeId) -> bool {
        matches!(
            self.nodes.get(id),
            Some(NodeData { kind: NodeKind::Element(e), .. }) if e.local_name() == "template"
        )
    }

    /// WC-M2（web-components goal）：`<template>` 的 contents fragment（无 → None）。
    /// spec the-template-element——内容是独立 inert DocumentFragment，不在文档树。
    pub fn template_contents(&self, id: NodeId) -> Option<NodeId> {
        self.template_contents_map.get(&id).copied()
    }

    /// WC-M2：登记/更新 template 的 contents fragment（parser/克隆/导入）。
    pub fn set_template_contents(&mut self, template: NodeId, frag: NodeId) {
        self.template_contents_map.insert(template, frag);
    }

    /// 解析期 form 元素指针关联查询（HTML §13.2.4.4 form element pointer：
    /// "points to the last `form` element that was opened and whose end tag has not
    /// yet been seen"）。仅解析器上报的对（§13.2.6.1 create an element step 21），
    /// 覆盖坏标记位——表格 foster parenting 的 form 与被隐式闭合 form 的指针残留；
    /// 未命中由调用方回落祖先链（常规嵌套两路同判）。动态创建控件无条目（spec
    /// 动态插入只认 `form` 属性）。
    pub fn parse_form_owner(&self, id: NodeId) -> Option<NodeId> {
        self.form_owner_map.get(&id).copied()
    }

    /// 刀㊽（sanitizer-api）：customized built-in「is value」读（无 → None）。序列化
    /// 面在 `is` 内容属性缺席时重物化 `is="value"`（HTML §4.13.1.4——「the `is`
    /// attribute will not be present in the DOM... will be added to the output when
    /// serializing」；corpus sanitizer-custom-elements-is kept 套件 removeAttribute
    /// 后断言面）。
    /// https://html.spec.whatwg.org/multipage/custom-elements.html#customized-built-in-element
    pub fn is_value(&self, id: NodeId) -> Option<&str> {
        self.is_value_map.get(&id).map(String::as_str)
    }

    /// 刀㊽：is-value 写（engine `copy_subtree_from` 片段拷贝移植——frag 文档侧表 →
    /// 目标文档，NodeId 换代）。解析面由 DomBuilder `create_element` 直落本表
    ///（`from_builder_parts` 搬移），不经本 setter。
    pub fn set_is_value(&mut self, id: NodeId, value: String) {
        self.is_value_map.insert(id, value);
    }

    /// k434：SVG script 是否按 appropriate `</script>` end tag 闭合（或 self-closing
    /// 创建）——foreign content 脚本执行门（字段注见 [`Self::svg_script_closed`])。
    /// 解析面由 DomBuilder `add_attrs_if_missing` 哨兵拦截直落本表。
    pub fn svg_script_closed(&self, id: NodeId) -> bool {
        self.svg_script_closed.contains(&id)
    }

    /// WC-M2：template contents 的子节点列表（无 contents/无 template → 空）。
    /// 供 serializer/序列化面与 host 桥（shim content 视图数据源）。
    pub fn template_contents_children(&self, id: NodeId) -> Vec<NodeId> {
        match self.template_contents(id) {
            Some(frag) => self.child_nodes(frag),
            None => Vec::new(),
        }
    }

    /// 选择器链是否显式寻址 `template` 段（任一部分 tag 为 template）——direct-address
    /// 例外开关（见 [`Self::is_query_opaque`] 文档）。
    fn chain_addresses_template(chain: &crate::query::SelectorChain) -> bool {
        chain
            .parts
            .iter()
            .any(|p| p.tag.as_deref().is_some_and(|t| t.eq_ignore_ascii_case("template")))
    }

    /// 查找第一个匹配的节点。
    fn find_first_matching_opt(
        &self,
        id: NodeId,
        selector: &crate::query::SimpleSelector,
        skip_templates: bool,
    ) -> Option<NodeId> {
        let node_data = self.nodes.get(id)?;
        if let NodeKind::Element(_) = &node_data.kind
            && self.element_matches_selector(id, selector)
        {
            return Some(id);
        }
        if skip_templates && self.is_query_opaque(id) {
            return None;
        }
        // OPTIMIZATION(T63)：借用迭代替代 to_vec（每访问节点一个 Vec 分配——DFS
        // churn 归因面之二）；全链 &self 共享借用，迭代期 children 不变。
        for &child in &node_data.children {
            if self.is_shadow_root_node(child) {
                continue;
            }
            if let Some(found) = self.find_first_matching_opt(child, selector, skip_templates) {
                return Some(found);
            }
        }
        None
    }

    fn find_first_matching_chain_opt(
        &self,
        id: NodeId,
        chain: &crate::query::SelectorChain,
        skip_templates: bool,
    ) -> Option<NodeId> {
        let node_data = self.nodes.get(id)?;
        if let NodeKind::Element(_) = &node_data.kind
            && chain.parts.last().is_some_and(|s| self.element_matches_selector(id, s))
            && self.node_matches_selector_chain(id, chain)
        {
            return Some(id);
        }
        if skip_templates && self.is_query_opaque(id) {
            return None;
        }
        // OPTIMIZATION(T63)：借用迭代替代 to_vec（同上）。
        for &child in &node_data.children {
            if self.is_shadow_root_node(child) {
                continue;
            }
            if let Some(found) = self.find_first_matching_chain_opt(child, chain, skip_templates) {
                return Some(found);
            }
        }
        None
    }

    /// 选择器列表：单次 DFS 文档序，首个命中任一段（R57 FV M3——逗号列表支持）。
    fn find_first_matching_chains_opt(
        &self,
        id: NodeId,
        chains: &[std::sync::Arc<crate::query::SelectorChain>],
        skip_templates: bool,
    ) -> Option<NodeId> {
        let node_data = self.nodes.get(id)?;
        if let NodeKind::Element(_) = &node_data.kind
            && chains.iter().any(|c| self.node_matches_selector_chain(id, c))
        {
            return Some(id);
        }
        if skip_templates && self.is_query_opaque(id) {
            return None;
        }
        // OPTIMIZATION(T63)：借用迭代替代 to_vec（同上）。
        for &child in &node_data.children {
            if self.is_shadow_root_node(child) {
                continue;
            }
            if let Some(found) = self.find_first_matching_chains_opt(child, chains, skip_templates) {
                return Some(found);
            }
        }
        None
    }

    fn node_matches_selector_chain(&self, node: NodeId, chain: &crate::query::SelectorChain) -> bool {
        let parts = &chain.parts;
        if parts.is_empty() {
            return false;
        }
        self.matches_chain_prefix(node, chain, parts.len() - 1)
    }

    /// 右到左链前缀求值（k38359）：node 须匹配 parts[idx]，其余前缀经组合器
    /// 回溯满足。Descendant／SubsequentSibling 臂对全部候选祖先／在先元素兄弟
    /// 迭代重试整段前缀（CSS Selectors L4 §17.3 组合器语义；镜像 style-system
    /// matches_selector_recursive 的全候选回溯）——此前首匹配即断，多候选祖先
    /// 结构（如同类名 `.d` 祖先链）下余链在次近祖先才成立的形恒假阴，
    /// `:has()`/`:not(complex)` 实参经 [`Self::element_matches_complex_part`]
    /// 走臂的 matches()/querySelector 判定连带失真。
    fn matches_chain_prefix(&self, node: NodeId, chain: &crate::query::SelectorChain, mut idx: usize) -> bool {
        let mut current = node;
        if !self.element_matches_selector(current, &chain.parts[idx]) {
            return false;
        }
        while idx > 0 {
            let comb = chain.combinators[idx - 1];
            idx -= 1;
            match comb {
                crate::query::Combinator::Child => match self.parent_element_node(current) {
                    Some(p) => current = p,
                    None => return false,
                },
                crate::query::Combinator::Descendant => {
                    // 全祖先迭代重试：任一匹配 parts[idx] 的祖先处整段前缀成立即真。
                    let mut ancestor = self.parent_node(current);
                    while let Some(ancestor_id) = ancestor {
                        if self.matches_chain_prefix(ancestor_id, chain, idx) {
                            return true;
                        }
                        ancestor = self.parent_node(ancestor_id);
                    }
                    return false;
                }
                // `+` 相邻兄弟：取紧邻的前一个**元素**兄弟（CSS Selectors L3 §14.3）。
                // 跳过 Text/Comment 等非元素节点——兄弟组合器只计元素兄弟。
                crate::query::Combinator::NextSibling => match self.previous_element_sibling_node(current) {
                    Some(p) => current = p,
                    None => return false,
                },
                // `~` 通用兄弟：任一在先的**元素**兄弟（CSS Selectors L3 §14.4）——
                // 全兄弟迭代重试整段前缀。
                crate::query::Combinator::SubsequentSibling => {
                    let mut sibling = self.previous_sibling(current);
                    while let Some(sibling_id) = sibling {
                        if self
                            .nodes
                            .get(sibling_id)
                            .is_some_and(|n| matches!(n.kind, NodeKind::Element(_)))
                            && self.matches_chain_prefix(sibling_id, chain, idx)
                        {
                            return true;
                        }
                        sibling = self.previous_sibling(sibling_id);
                    }
                    return false;
                }
            };
            if !self.element_matches_selector(current, &chain.parts[idx]) {
                return false;
            }
        }
        true
    }

    /// 前向相对链求值（k38359，Selectors L4 §4.5 <relative-selector>——`:has()`
    /// 实参以锚为隐式 `:scope` 的余链段）：cand 匹配 parts[idx]，其余
    /// parts[idx+1..] 经 combinators[idx] 连接的后继候选满足（Child＝元素子、
    /// Descendant＝严格后代、Next/Subsequent＝后继元素兄弟）。
    fn relative_chain_matches_forward(&self, cand: NodeId, chain: &crate::query::SelectorChain, idx: usize) -> bool {
        if !self.element_matches_selector(cand, &chain.parts[idx]) {
            return false;
        }
        if idx + 1 >= chain.parts.len() {
            return true;
        }
        match chain.combinators[idx] {
            crate::query::Combinator::Child => {
                if let Some(node_data) = self.nodes.get(cand) {
                    for &c in &node_data.children {
                        if self
                            .nodes
                            .get(c)
                            .is_some_and(|n| matches!(n.kind, NodeKind::Element(_)))
                            && self.relative_chain_matches_forward(c, chain, idx + 1)
                        {
                            return true;
                        }
                    }
                }
                false
            }
            crate::query::Combinator::Descendant => self.descendant_matches_forward(cand, chain, idx + 1),
            crate::query::Combinator::NextSibling => match self.next_element_sibling_node(cand) {
                Some(s) => self.relative_chain_matches_forward(s, chain, idx + 1),
                None => false,
            },
            crate::query::Combinator::SubsequentSibling => {
                let mut sib = self.next_sibling(cand);
                while let Some(s) = sib {
                    if self
                        .nodes
                        .get(s)
                        .is_some_and(|n| matches!(n.kind, NodeKind::Element(_)))
                        && self.relative_chain_matches_forward(s, chain, idx + 1)
                    {
                        return true;
                    }
                    sib = self.next_sibling(s);
                }
                false
            }
        }
    }

    /// 严格后代前向 DFS（[`Self::relative_chain_matches_forward`] 的 Descendant
    /// 臂；跳过 shadow root，镜像查询走臂的遮挡约定）。
    fn descendant_matches_forward(&self, root: NodeId, chain: &crate::query::SelectorChain, idx: usize) -> bool {
        if let Some(node_data) = self.nodes.get(root) {
            for &c in &node_data.children {
                if self.is_shadow_root_node(c) {
                    continue;
                }
                if self.relative_chain_matches_forward(c, chain, idx) || self.descendant_matches_forward(c, chain, idx)
                {
                    return true;
                }
            }
        }
        false
    }

    // 表单状态伪类权威判定（`:disabled`/`:enabled`/`:read-write`/`:read-only`/
    // `:placeholder-shown`/`:indeterminate`/`:default`）已拆至 `form_state` 子模块
    //（R3280，rule 5 单文件 <2000 行）。下方 `element_matches_selector` 经这些 pub 方法
    // 复评延后的伪类；style-system CSS 匹配亦共享之（R3277-R3279 一致化）。

    fn element_matches_selector(&self, node: NodeId, selector: &crate::query::SimpleSelector) -> bool {
        // OPTIMIZATION(p125)：廉价成分（tag/#id/.class/[attr]）先行——失败即返，免
        // O(兄弟) `compute_element_position`（matches_full 首步本就是 matches，语义
        // 等价）。宽兄弟页面（如 846 个同父 `<a>`）链选择器全 DFS miss 从每节点两次
        // 兄弟遍历的 64ms（github trending 楔死根因）塌缩为亚毫秒级；另一半是
        // compute_element_position 的每查询位置索引。
        let elem = match self.nodes.get(node).map(|n| &n.kind) {
            Some(NodeKind::Element(elem)) => elem,
            _ => return false,
        };
        if !selector.matches(elem) {
            return false;
        }
        if selector.pseudos.is_empty() {
            return true;
        }
        let pos = self.compute_element_position(node);
        if !selector.matches_full(elem, pos) {
            return false;
        }
        // :has() 需 Document 子树求值（matches_full 延后返 true），此处额外评估。
        // :disabled/:enabled 需祖先链传播（matches_full 延后返 true），此处经
        // is_effectively_disabled 复评。其余伪类已由 matches_full 评估，一律 true。
        selector.pseudos.iter().all(|p| match p {
            crate::query::PseudoClass::Has { inner, child_scope } => {
                self.element_has_matching(node, inner, *child_scope)
            }
            // `:has-slotted`（csswg-drafts #10586 tentative；css-shadow-1 §3.2.5）
            // ——slot 元素有非空**展平** slottables 即匹配（k138：
            // [`Self::get_flattened_slottables`] 嵌套 slot 链递归＋fallback；
            // k137 直连 [`Self::get_assigned_nodes`] 对「分配了嵌套 slot 而链尾
            // 为空」恒非空＝空态误匹配）。非 slot 元素展平表恒空 → 不匹配。
            // 委派 [`Self::is_has_slotted_element`] 单源（style-system 级联同源）。
            crate::query::PseudoClass::HasSlotted => self.is_has_slotted_element(node),
            crate::query::PseudoClass::Disabled => self.is_effectively_disabled(node),
            crate::query::PseudoClass::Enabled => {
                form_state::is_disableable_tag_of_node(self, node) && !self.is_effectively_disabled(node)
            }
            // `:read-write`/`:read-only` 含 disabled 态（含 fieldset 传播），延后至此经
            // is_effectively_read_write 复评。
            crate::query::PseudoClass::ReadWrite => self.is_effectively_read_write(node),
            crate::query::PseudoClass::ReadOnly => !self.is_effectively_read_write(node),
            // `:placeholder-shown`/`:indeterminate`/`:default` 须子树/form-owner 上下文，延后至此复评。
            crate::query::PseudoClass::PlaceholderShown => self.is_placeholder_shown(node),
            crate::query::PseudoClass::Indeterminate => self.is_indeterminate(node),
            crate::query::PseudoClass::Default => self.is_default_form_element(node),
            // `:blank` 须读 textarea 子文本，延后至此经 `is_blank_element` 复评（R3300 与 :placeholder-shown
            // 空值检测同源，但不要求 placeholder 属性）。
            crate::query::PseudoClass::Blank => self.is_blank_element(node),
            // `:scope`/`:lang()`/`:dir()` 须祖先链/根上下文，延后至此经 lang_dir 子模块复评。
            crate::query::PseudoClass::Scope => self.is_scope_element(node),
            crate::query::PseudoClass::Lang(ranges) => self.matches_lang(node, ranges),
            crate::query::PseudoClass::Dir(dir) => self.matches_dir(node, dir),
            // `:target` 须读文档 URL fragment，延后至此经 target 子模块复评（CSS Selectors L3 §6.6.2）。
            crate::query::PseudoClass::Target => self.is_target_element(node),
            // `:active` 运行时按压态（M2-S196），延后至此经 focus 子模块复评
            //（CSS Selectors L4 §15；注入通道见 set_active_element 注记）。
            crate::query::PseudoClass::Active => self.is_active_element(node),
            // `:filtered` filterable select 过滤态（s326，whatwg/html #12050 谱系），
            // 延后至此经 filtered 子模块复评（注入通道见 set_filtered_options 注记）。
            crate::query::PseudoClass::Filtered => self.is_filtered_option(node),
            // `:open`/`:closed`——dialog/details 属性态直评 + select picker 开合态
            // 刀 k509（HTML §customizable select / css-ui-6；注入通道见
            // set_select_picker_open 注记）。query.rs matches_full 对非 dialog/details
            // 延后至此复评；其余标签两伪类恒不匹配（Selectors L4 #open-state 只挂
            // dialog/details/select）。
            crate::query::PseudoClass::Open | crate::query::PseudoClass::Closed => {
                let want_open = matches!(p, crate::query::PseudoClass::Open);
                match elem.local_name() {
                    "dialog" | "details" => want_open == crate::query::is_open_state_element(elem),
                    "select" => want_open == self.is_select_picker_open(node),
                    _ => false,
                }
            }
            // `:not(...:filtered...)` 否定嵌套（s326）——matches_full 对任一内层含
            // `:filtered` 的 Not 延后至此（deferred-true 否则泄漏成恒 false，见
            // query.rs Not 臂注）；k137 扩 `:has-slotted` 内层（csswg-drafts #10586
            // tentative——同 deferred-true，matches_full 直评恒命中 → 恒否决），
            // 经 [`Self::element_matches_selector`] 递归复评（分配表求值与顶层
            // matches 同语义）。守卫臂只接此两形，其余内层维持直评语义。
            // 任一内层命中即否决（Selectors L4 <negation>）：`:filtered` 内层静态
            // 成分（tag/class/attr）直评 + is_filtered_option 经 Document 复评；
            // 其余内层 matches_full(elem, pos) 完整直评（含伪类位置语义——DF-T56-1：
            // 静态 matches 丢伪类使 `:not(:filtered, :first-child)` 恒否决）。
            crate::query::PseudoClass::Not(list)
                if list.iter().any(|inner| {
                    inner.pseudos.iter().any(|p| {
                        matches!(
                            p,
                            crate::query::PseudoClass::Filtered | crate::query::PseudoClass::HasSlotted
                        )
                    })
                }) =>
            {
                let veto = list.iter().any(|inner| {
                    if inner
                        .pseudos
                        .iter()
                        .any(|p| matches!(p, crate::query::PseudoClass::HasSlotted))
                    {
                        // `:has-slotted` 内层——递归复评（matches_full 对 HasSlotted
                        // 延后真值，静态直评恒命中）。
                        return self.element_matches_selector(node, inner);
                    }
                    let static_hit = self
                        .nodes
                        .get(node)
                        .and_then(|n| match &n.kind {
                            NodeKind::Element(elem) => Some(elem),
                            _ => None,
                        })
                        .map(|elem| inner.matches_full(elem, pos))
                        .unwrap_or(false);
                    if inner
                        .pseudos
                        .iter()
                        .any(|p| matches!(p, crate::query::PseudoClass::Filtered))
                    {
                        static_hit && self.is_filtered_option(node)
                    } else {
                        static_hit
                    }
                });
                !veto
            }
            // `:valid`/`:invalid`/`:in-range`/`:out-of-range` 须约束属性上下文，延后至此经
            // validation 子模块复评（HTML §4.10.20 + CSS Selectors L4）。
            crate::query::PseudoClass::Valid => self.is_valid_element(node),
            crate::query::PseudoClass::Invalid => self.is_invalid_element(node),
            crate::query::PseudoClass::InRange => self.is_in_range_element(node),
            crate::query::PseudoClass::OutOfRange => self.is_out_of_range_element(node),
            // `:nth-child(an+b of S)` / `:nth-last-child(an+b of S)` 须仅计匹配 S 的兄弟，
            // 延后至此经 matches_nth_child_of/_last_child_of 复评。
            crate::query::PseudoClass::NthChildOf(nth, of) => self.matches_nth_child_of(node, nth, of, false),
            crate::query::PseudoClass::NthLastChildOf(nth, of) => self.matches_nth_child_of(node, nth, of, true),
            // `:defined`——HTML §3.1.3 custom element state 求值（k210 单点
            // [`crate::query::is_defined_element_state`]，与 matches_full/CSS matcher
            // 同源：非 HTML ns 恒 defined；is 值候选按 registry 表；其余静态近似）。
            // matches_full 已评估此值；此处复评保持一致（all() 对每个伪类重判，须显式处理非延后项，
            // 否则落 `_ => true` 会错误覆盖 matches_full 的 false 判定）。
            crate::query::PseudoClass::Defined => self
                .nodes
                .get(node)
                .and_then(|n| match &n.kind {
                    NodeKind::Element(e) => Some(crate::query::is_defined_element_state(e)),
                    _ => None,
                })
                .unwrap_or(false),
            // complex 实参否定（k38360，Selectors L4 §4.3 <negation>）：实参 selector
            // list 任一 complex 实参命中即否决——matches_full 延后（无 Document 访问，
            // 镜像 `Has` 形），经 [`Self::element_matches_complex_part`] 复评。
            crate::query::PseudoClass::NotComplex(list) => {
                !list.iter().any(|part| self.element_matches_complex_part(node, part))
            }
            // complex 实参并集（k38360，Selectors L4 §4.1 `:is`/`:where`）：任一
            // complex 实参命中即真。
            crate::query::PseudoClass::IsComplex(list) => {
                list.iter().any(|part| self.element_matches_complex_part(node, part))
            }
            _ => true,
        })
    }

    /// complex 实参单段求值（k38360）——候选 node 是否匹配 complex selector 原串
    /// （如 `.a .b` 右到左：node 命中 `.b` 且祖先命中 `.a`）。复用
    /// [`Self::cached_selector_chain`]（缓存读-解析）＋
    /// [`Self::node_matches_selector_chain`]（右到左组合器遍历）——与
    /// query_selector_all 同一匹配管线；解析失败（parse 端已验，防御位）不匹配。
    fn element_matches_complex_part(&self, node: NodeId, part: &str) -> bool {
        match self.cached_selector_chain(part) {
            Some(chain) => self.node_matches_selector_chain(node, &chain),
            None => false,
        }
    }

    /// `:has(inner)` 求值——node 是否拥有匹配 inner 的后代（默认）或直接子（`child_scope`）。
    ///
    /// 相对实参先导组合器（k38359，Selectors L4 §4.5 <relative-selector>——
    /// `:has()` 以锚为隐式 `:scope`）：`>` 由 parse 端剥前缀交 `child_scope`；
    /// `+`/`~` 原串留在 inner，此处剥前缀按后继元素兄弟域求值。链形实参经
    /// [`Self::relative_chain_matches_forward`] 前向求值（补 `:has(> .a .b)`
    /// 链形此前 parse_simple_selector 拒收恒 false 的缺口）。
    fn element_has_matching(&self, node: NodeId, inner: &str, child_scope: bool) -> bool {
        if !child_scope {
            let t = inner.trim();
            let rel = t
                .strip_prefix('+')
                .map(|r| (true, r))
                .or_else(|| t.strip_prefix('~').map(|r| (false, r)));
            if let Some((next_only, rest)) = rel {
                // `:has(+ rest)`／`:has(~ rest)`——rest 匹配锚的后继元素兄弟
                //（`+` 仅紧邻一个），余链前向求值。
                let Some(chain) = self.cached_selector_chain(rest.trim()) else {
                    return false;
                };
                let mut cur = self.next_element_sibling_node(node);
                while let Some(s) = cur {
                    if self.relative_chain_matches_forward(s, &chain, 0) {
                        return true;
                    }
                    if next_only {
                        return false;
                    }
                    cur = self.next_element_sibling_node(s);
                }
                return false;
            }
        }
        if child_scope {
            // :has(> inner)——直接元素子 c **自身**匹配 inner（单简单选择器，常见 `:has(> .foo)`）。
            // 不搜 c 的后代（那会是 `:has(> * inner)` 语义，致假阳性）。链形 inner
            //（如 `:has(> .a .b)`，k38359）走直接子锚定的前向链求值——含空白一律
            // 路由链通道（cached_simple_selector 的类/ID 成分边界集不含空白，对
            // 含空白串返回整段吞入的 Some 形，不可作链形判别依据）。
            // OPTIMIZATION(T63)：借用迭代替代 to_vec（同上）。
            let chain = if inner.contains(char::is_whitespace) {
                self.cached_selector_chain(inner)
            } else {
                None
            };
            let sel = if chain.is_none() {
                self.cached_simple_selector(inner)
            } else {
                None
            };
            if let Some(node_data) = self.nodes.get(node) {
                for &c in &node_data.children {
                    let is_elem = self
                        .nodes
                        .get(c)
                        .is_some_and(|n| matches!(n.kind, NodeKind::Element(_)));
                    if !is_elem {
                        continue;
                    }
                    if let Some(chain) = &chain {
                        if self.relative_chain_matches_forward(c, chain, 0) {
                            return true;
                        }
                    } else if let Some(sel) = &sel
                        && self.element_matches_selector(c, sel)
                    {
                        return true;
                    }
                }
            }
            false
        } else {
            // :has(inner)——后代匹配（query_selector_all 在 node 子树求值，含组合器链）。
            !self.query_selector_all(node, inner).is_empty()
        }
    }

    /// `:nth-child(an+b of S)` / `:nth-last-child(an+b of S)` 权威求值（Selectors L4 §16）。
    ///
    /// 元素须匹配 `of_selectors` 列表中任一选择器，且在父元素的**仅计匹配 S 的元素兄弟**中
    /// 的位置（`last=false` 正序 / `last=true` 倒序）满足 `an+b`。`of_selectors` 为简单选择器
    /// 字符串列表（`,` 分隔），每个经 `parse_simple_selector` 解析为 compound 后用
    /// `element_matches_selector` 评估（复用 `:nth-child`/`:scope` 等共享的复合选择器路径）。
    ///
    /// 供 DOM `:nth-child(an+b of S)` / `:nth-last-child(an+b of S)` 选择器（`element_matches_selector`
    /// 延后复评）；style-system `:nth-child(an+b of S)` CSS 匹配为独立实现（matcher::matches_nth_child_of）。
    fn matches_nth_child_of(&self, node: NodeId, nth: &crate::query::Nth, of_selectors: &[String], last: bool) -> bool {
        // 元素自身须匹配 of S（否则不参与计数）。
        let of_compiled: Vec<std::sync::Arc<crate::query::SimpleSelector>> = of_selectors
            .iter()
            .filter_map(|s| self.cached_simple_selector(s))
            .collect();
        if of_compiled.is_empty() {
            return false; // of S 全非法 → 无元素可计数。
        }
        let self_matches = of_compiled.iter().any(|sel| self.element_matches_selector(node, sel));
        if !self_matches {
            return false;
        }
        let Some(parent) = self.parent_element_node(node) else {
            // 根元素：唯一元素兄弟，匹配 S 时位置=1。
            return nth.matches(1);
        };
        // 仅计元素兄弟中匹配 S 的。
        // OPTIMIZATION(T63)：借用迭代替代 to_vec（同上）。
        let mut matched: Vec<NodeId> = Vec::new();
        if let Some(parent_data) = self.nodes.get(parent) {
            for &sib in &parent_data.children {
                if self
                    .nodes
                    .get(sib)
                    .is_some_and(|n| matches!(n.kind, NodeKind::Element(_)))
                    && of_compiled.iter().any(|sel| self.element_matches_selector(sib, sel))
                {
                    matched.push(sib);
                }
            }
        }
        let target = if last {
            // 倒序：从末尾数的位置。
            matched.iter().rev().position(|&c| c == node).map(|i| (i + 1) as i32)
        } else {
            // 正序：1-based 序号。
            matched.iter().position(|&c| c == node).map(|i| (i + 1) as i32)
        };
        target.is_some_and(|pos| nth.matches(pos))
    }

    /// 结构变化后清空位置索引（T63 字段化驻留的失效契约，宁过勿漏）。
    ///
    /// 调用点全集 = children 结构写点：`append_child`/`remove_child`/
    /// `insert_before`/`replace_child`/`set_text_content`（元素类分支）/
    /// `normalize`（有移除时）/`attach_shadow_full`（shadow.rs）/`clear_children`
    ///（selectedcontent.rs）。`clone_node`/`import_node` 的 push 目标为克隆新树
    ///（新 NodeId 不入索引）无需失效；解析期写点在 builder 表（Document 尚未
    /// 构造）无需失效。索引是纯缓存，重算恢复，清空无语义风险。
    pub(crate) fn invalidate_query_pos_index(&self) {
        // 刀127：内容代际同点 bump（选择器可观测面与位置索引同域，见字段注记）。
        self.content_rev.set(self.content_rev.get().wrapping_add(1));
        self.tree_revision.set(self.tree_revision.get().wrapping_add(1));
        self.query_pos_index.borrow_mut().clear();
    }

    /// 刀127：当前选择器可观测内容代际（bump 面见 [`Self::content_rev`] 字段注记）。
    /// 纯只读快照，无失效语义。
    pub fn content_rev(&self) -> u64 {
        self.content_rev.get()
    }

    /// Revision used by consumers which cache the document tree's structure.
    pub fn tree_revision(&self) -> u64 {
        self.tree_revision.get()
    }

    /// 刀127：进程级单调实例号（铸造面见 [`Self::instance_id`] 字段注记）。纯只读。
    pub fn instance_id(&self) -> u64 {
        self.instance_id
    }

    /// 回归钉测专用：位置索引当前父键条目数（0 = 已失效清空）。
    ///
    /// `#[doc(hidden)]`：仅供 `crates/dom/tests/t63_mutation_index_invalidation.rs`
    /// 直断 children 写点的失效契约——集成测试是独立 crate，`pub(crate)`/
    /// `#[cfg(test)]` 可见性对其不可达，只能以只读 helper 最小暴露。只读快照，
    /// 无生产语义，不构成公开 API 契约面。
    #[doc(hidden)]
    pub fn query_pos_index_len(&self) -> usize {
        self.query_pos_index.borrow().len()
    }

    /// selector 文本 → 已解析链（T63 解析缓存）：命中免逐查询重 parse（采样归因
    /// 第三主导面）。`parse_selector_chain` 为纯文本→AST，同文本恒同产物，Arc
    /// 共享安全。慢路径先 parse 后借写（borrow 纪律：读借放/写借放不跨评估）。
    fn cached_selector_chain(&self, text: &str) -> Option<std::sync::Arc<crate::query::SelectorChain>> {
        if let Some(hit) = self.selector_chain_cache.borrow().get(text) {
            return Some(std::sync::Arc::clone(hit));
        }
        let chain = crate::query::parse_selector_chain(text)?;
        let arc = std::sync::Arc::new(chain);
        let mut cache = self.selector_chain_cache.borrow_mut();
        if cache.len() >= SELECTOR_CACHE_CAP {
            cache.clear();
        }
        cache.insert(Box::from(text), std::sync::Arc::clone(&arc));
        Some(arc)
    }

    /// 同 [`Self::cached_selector_chain`]，单 compound 形。
    fn cached_simple_selector(&self, text: &str) -> Option<std::sync::Arc<crate::query::SimpleSelector>> {
        if let Some(hit) = self.simple_selector_cache.borrow().get(text) {
            return Some(std::sync::Arc::clone(hit));
        }
        let sel = crate::query::parse_simple_selector(text)?;
        let arc = std::sync::Arc::new(sel);
        let mut cache = self.simple_selector_cache.borrow_mut();
        if cache.len() >= SELECTOR_CACHE_CAP {
            cache.clear();
        }
        cache.insert(Box::from(text), std::sync::Arc::clone(&arc));
        Some(arc)
    }

    /// 计算元素的 sibling 位置上下文（伪类评估用）。
    ///
    /// - `child_index`/`child_count`：在元素父节点的**元素**子中 1-based 序号 / 总数。
    /// - `type_index`/`type_count`：在同 tag 元素子中的序号 / 总数。
    /// - `is_root`：无元素父（`<html>`）。
    /// - `is_empty`：无任何子节点（`:empty`）。
    fn compute_element_position(&self, node: NodeId) -> crate::query::ElementPosition {
        let mut pos = crate::query::ElementPosition::default();
        let node_data = match self.nodes.get(node) {
            Some(n) => n,
            None => return pos,
        };
        // R160（js-dom M4）：`:empty` spec 语义（CSS Selectors L4 §boolean-
        // selectors）——元素无子节点，或所有子节点均为**注释/处理指令**（文本
        // 节点即使空白也非空——WPT `#pseudo-empty p:empty` expect p1（零子）+
        // p2（仅注释），p3（空白文本）不中；旧版 any-children 判空把 p2 漏掉）。
        pos.is_empty = node_data.children.iter().all(|&c| {
            matches!(
                self.nodes.get(c).map(|n| &n.kind),
                Some(NodeKind::Comment(_)) | Some(NodeKind::ProcessingInstruction(_))
            )
        });
        if !matches!(&node_data.kind, NodeKind::Element(_)) {
            return pos;
        }
        let Some(parent) = self.parent_element_node(node) else {
            // 根元素（html）：唯一兄弟、唯一同 tag、是根。恒定位置，不入批量索引。
            pos.is_root = true;
            pos.child_index = 1;
            pos.child_count = 1;
            pos.type_index = 1;
            pos.type_count = 1;
            return pos;
        };
        // OPTIMIZATION(p125 + T63)：常驻索引先查、miss 则一次批量回填该父的全部
        // 元素子位置，免逐节点重算（宽兄弟页面每节点两次全兄弟遍历 + Vec 分配，
        // 846 同父锚点单查询 64ms 的放大器）；跨查询复用（T63 字段化驻留）后，
        // matches/closest 单调用同样命中此前查询留下的表。borrow 纪律：读/写
        // 各自单表达式借放，不跨评估（避免与嵌套查询重入冲突）。
        let cached = self
            .query_pos_index
            .borrow()
            .get(&parent)
            .and_then(|children| children.get(&node))
            .copied();
        if let Some(pos) = cached {
            return pos;
        }
        let built = self.build_child_positions(parent);
        let built_pos = built.get(&node).copied();
        self.query_pos_index.borrow_mut().insert(parent, built);
        match built_pos {
            Some(p) => p,
            None => {
                // p125r1(TV-1) 返修：索引 miss = node 不是 parent 的直接元素子（如
                // ShadowRoot 直接子：`parent_element_node` 越过非元素父取 host）。旧
                // 逐节点两遍遍历此时对 parent 子列表跑满（`sib == node` 永不命中不
                // break），得 {ci=cc=元素子总数, ti=tc=同 tag 数}；这里单遍回填同值，
                // 与 merge-base 逐值一致（冻结判据见
                // crates/dom/tests/p125_shadow_position_pseudo.rs）。不写入索引——
                // 该父的批量表不含 node，写入反而会污染同父成员的缓存查询。
                // FIXME(selectors-l4)：规范语义应按实际父容器（含 ShadowRoot 等非
                // 元素父）计位，merge-base 与本路径均未实现，另立任务。
                let Some(NodeKind::Element(node_el)) = self.nodes.get(node).map(|n| &n.kind) else {
                    return pos;
                };
                let Some(parent_data) = self.nodes.get(parent) else {
                    return pos;
                };
                let lname = node_el.local_name();
                let mut total = 0usize;
                let mut same_tag = 0usize;
                for &child in &parent_data.children {
                    if let Some(NodeKind::Element(child_el)) = self.nodes.get(child).map(|n| &n.kind) {
                        total += 1;
                        if child_el.local_name().eq_ignore_ascii_case(lname) {
                            same_tag += 1;
                        }
                    }
                }
                pos.child_index = total;
                pos.child_count = total;
                pos.type_index = same_tag;
                pos.type_count = same_tag;
                pos
            }
        }
    }

    /// 一次批量计算 `parent` 全部**元素**子的 sibling 位置（p125 每查询索引的回填
    /// 单元）。逐字段与逐节点两遍遍历同值（child/type 序号与总数；`is_root` 恒
    /// false；`is_empty` 按各子自身子节点求值——R160 语义与单点路径同源）。
    fn build_child_positions(&self, parent: NodeId) -> HashMap<NodeId, crate::query::ElementPosition> {
        let mut positions: HashMap<NodeId, crate::query::ElementPosition> = HashMap::new();
        let Some(parent_data) = self.nodes.get(parent) else {
            return positions;
        };
        // 第一遍：元素子总数 + 同 tag 总数（eq_ignore_ascii_case 同域，按归一 tag
        // 分桶；同 tag 兄弟仅首个分配 String）。
        let mut child_total = 0usize;
        let mut tag_totals: Vec<(String, usize)> = Vec::new();
        for &child in &parent_data.children {
            if let Some(NodeKind::Element(e)) = self.nodes.get(child).map(|n| &n.kind) {
                child_total += 1;
                let lname = e.local_name();
                match tag_totals.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(lname)) {
                    Some((_, n)) => *n += 1,
                    None => tag_totals.push((lname.to_ascii_lowercase(), 1)),
                }
            }
        }
        // 第二遍：定位各元素子的 child/type 序号（与旧逐节点循环同序同值）。
        let mut child_idx = 0usize;
        let mut tag_seen: Vec<(String, usize)> = Vec::new();
        for &child in &parent_data.children {
            let Some(child_data) = self.nodes.get(child) else {
                continue;
            };
            let NodeKind::Element(e) = &child_data.kind else {
                continue;
            };
            child_idx += 1;
            let lname = e.local_name();
            let type_idx = match tag_seen.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(lname)) {
                Some((_, n)) => {
                    *n += 1;
                    *n
                }
                None => {
                    tag_seen.push((lname.to_ascii_lowercase(), 1));
                    1
                }
            };
            let type_count = tag_totals
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(lname))
                .map(|(_, n)| *n)
                .unwrap_or(0);
            // R160（js-dom M4）：`:empty` spec 语义（CSS Selectors L4 §boolean-
            // selectors）——与 compute_element_position 单点路径同源。
            let pos = crate::query::ElementPosition {
                is_empty: child_data.children.iter().all(|&c| {
                    matches!(
                        self.nodes.get(c).map(|n| &n.kind),
                        Some(NodeKind::Comment(_)) | Some(NodeKind::ProcessingInstruction(_))
                    )
                }),
                child_index: child_idx,
                child_count: child_total,
                type_index: type_idx,
                type_count,
                is_root: false,
            };
            positions.insert(child, pos);
        }
        positions
    }

    fn parent_element_node(&self, node: NodeId) -> Option<NodeId> {
        let mut current = self.parent_node(node);
        while let Some(pid) = current {
            if self
                .nodes
                .get(pid)
                .is_some_and(|n| matches!(n.kind, NodeKind::Element(_)))
            {
                return Some(pid);
            }
            current = self.parent_node(pid);
        }
        None
    }

    /// 紧邻的前一个**元素**兄弟（CSS 兄弟组合器只计元素兄弟，跳过 Text/Comment 等）。
    /// 镜像 [`Self::parent_element_node`] 的元素过滤模式（R3285 `+`/`~` 组合器）。
    fn previous_element_sibling_node(&self, node: NodeId) -> Option<NodeId> {
        let mut current = self.previous_sibling(node);
        while let Some(sid) = current {
            if self
                .nodes
                .get(sid)
                .is_some_and(|n| matches!(n.kind, NodeKind::Element(_)))
            {
                return Some(sid);
            }
            current = self.previous_sibling(sid);
        }
        None
    }

    /// 紧邻的后一个**元素**兄弟（镜像 [`Self::previous_element_sibling_node`]；
    /// `:has(+ …)`/`:has(~ …)` 相对后继兄弟域，k38359）。
    fn next_element_sibling_node(&self, node: NodeId) -> Option<NodeId> {
        let mut current = self.next_sibling(node);
        while let Some(sid) = current {
            if self
                .nodes
                .get(sid)
                .is_some_and(|n| matches!(n.kind, NodeKind::Element(_)))
            {
                return Some(sid);
            }
            current = self.next_sibling(sid);
        }
        None
    }

    /// 收集所有匹配的节点。
    fn collect_matching_opt(
        &self,
        id: NodeId,
        selector: &crate::query::SimpleSelector,
        result: &mut Vec<NodeId>,
        skip_templates: bool,
    ) {
        let node_data = match self.nodes.get(id) {
            Some(n) => n,
            None => return,
        };

        if let NodeKind::Element(_) = &node_data.kind
            && self.element_matches_selector(id, selector)
        {
            result.push(id);
        }
        if skip_templates && self.is_query_opaque(id) {
            return;
        }

        // OPTIMIZATION(T63)：借用迭代替代 to_vec（同上）。
        for &child in &node_data.children {
            if self.is_shadow_root_node(child) {
                continue;
            }
            self.collect_matching_opt(child, selector, result, skip_templates);
        }
    }

    /// 选择器列表：单次 DFS 文档序收集命中任一段的节点（天然去重，R57 FV M3）。
    fn collect_matching_chains_opt(
        &self,
        id: NodeId,
        chains: &[std::sync::Arc<crate::query::SelectorChain>],
        result: &mut Vec<NodeId>,
        skip_templates: bool,
    ) {
        let node_data = match self.nodes.get(id) {
            Some(n) => n,
            None => return,
        };

        if let NodeKind::Element(_) = &node_data.kind
            && chains.iter().any(|c| self.node_matches_selector_chain(id, c))
        {
            result.push(id);
        }
        if skip_templates && self.is_query_opaque(id) {
            return;
        }

        // OPTIMIZATION(T63)：借用迭代替代 to_vec（同上）。
        for &child in &node_data.children {
            if self.is_shadow_root_node(child) {
                continue;
            }
            self.collect_matching_chains_opt(child, chains, result, skip_templates);
        }
    }

    /// 在 shadow DOM 内查找第一个匹配的元素，不穿透嵌套的 ShadowRoot 边界。
    fn find_first_matching_shadow(&self, id: NodeId, selector: &crate::query::SimpleSelector) -> Option<NodeId> {
        let node_data = self.nodes.get(id)?;
        if let NodeKind::Element(_) = &node_data.kind
            && self.element_matches_selector(id, selector)
        {
            return Some(id);
        }
        // OPTIMIZATION(T63)：借用迭代替代 to_vec（同上）。
        for &child in &node_data.children {
            // 不进入嵌套的 ShadowRoot
            if let Some(child_data) = self.nodes.get(child)
                && matches!(child_data.kind, NodeKind::ShadowRoot(_))
            {
                continue;
            }
            if let Some(found) = self.find_first_matching_shadow(child, selector) {
                return Some(found);
            }
        }
        None
    }

    /// 在 shadow DOM 内收集所有匹配的元素，不穿透嵌套的 ShadowRoot 边界。
    fn collect_matching_shadow(&self, id: NodeId, selector: &crate::query::SimpleSelector, result: &mut Vec<NodeId>) {
        let node_data = match self.nodes.get(id) {
            Some(n) => n,
            None => return,
        };

        if let NodeKind::Element(_) = &node_data.kind
            && self.element_matches_selector(id, selector)
        {
            result.push(id);
        }

        // OPTIMIZATION(T63)：借用迭代替代 to_vec（同上）。
        for &child in &node_data.children {
            // 不进入嵌套的 ShadowRoot
            if let Some(child_data) = self.nodes.get(child)
                && matches!(child_data.kind, NodeKind::ShadowRoot(_))
            {
                continue;
            }
            self.collect_matching_shadow(child, selector, result);
        }
    }

    /// 收集 shadow 树中所有 `<slot>` 元素。
    ///
    /// 返回 `(NodeId, Option<name属性值>)` 列表。
    /// 不穿透嵌套的 ShadowRoot 边界。
    fn collect_slot_elements(&self, root: NodeId) -> Vec<(NodeId, Option<String>)> {
        let mut result = Vec::new();
        self.collect_slot_elements_recursive(root, &mut result);
        result
    }

    /// 递归收集 `<slot>` 元素。
    fn collect_slot_elements_recursive(&self, node_id: NodeId, result: &mut Vec<(NodeId, Option<String>)>) {
        let node_data = match self.nodes.get(node_id) {
            Some(n) => n,
            None => return,
        };

        // 检查当前节点是否为 <slot> 元素
        if let NodeKind::Element(elem) = &node_data.kind
            && elem.local_name() == "slot"
        {
            let name = elem.get_attribute("name");
            result.push((node_id, name));
        }

        // 递归遍历子节点，不穿透嵌套的 ShadowRoot
        let children = node_data.children.clone();
        for child in children {
            if let Some(child_data) = self.nodes.get(child)
                && matches!(child_data.kind, NodeKind::ShadowRoot(_))
            {
                continue;
            }
            self.collect_slot_elements_recursive(child, result);
        }
    }

    /// 递归收集所有后代节点（按文档顺序，不含 root 自身）。
    fn collect_descendants_recursive(&self, node: NodeId, result: &mut Vec<NodeId>) {
        let children = match self.nodes.get(node).map(|n| n.children.clone()) {
            Some(c) => c,
            None => return,
        };
        for child in children {
            result.push(child);
            self.collect_descendants_recursive(child, result);
        }
    }

    /// 比较两个不互为祖先的节点在文档树中的相对位置。
    ///
    /// 返回 PRECEDING 或 FOLLOWING 位掩码。
    fn compare_tree_position(&self, node1: NodeId, node2: NodeId) -> u8 {
        // 获取从节点到根的祖先路径
        let path1 = self.ancestor_path_with_self(node1);
        let path2 = self.ancestor_path_with_self(node2);

        // 找最近公共祖先
        let mut i = 0;
        while i < path1.len() && i < path2.len() && path1[i] == path2[i] {
            i += 1;
        }

        // i 现在指向分歧点；i-1 是最近公共祖先
        // path1[i] 和 path2[i] 是 LCA 的不同子节点
        if i < path1.len() && i < path2.len() {
            // 在 LCA 的子列表中比较顺序
            let lca = path1[i - 1];
            if let Some(lca_data) = self.nodes.get(lca) {
                let idx1 = lca_data.children.iter().position(|&c| c == path1[i]);
                let idx2 = lca_data.children.iter().position(|&c| c == path2[i]);
                if let (Some(p1), Some(p2)) = (idx1, idx2) {
                    if p1 < p2 {
                        // node1 在 node2 之前 → node2 在 node1 之后
                        return DocumentPosition::FOLLOWING;
                    } else {
                        return DocumentPosition::PRECEDING;
                    }
                }
            }
        }

        // 回退：无法确定位置，标记为 disconnected
        DocumentPosition::DISCONNECTED
    }

    /// 获取从文档根到节点自身的路径（含节点自身）。
    fn ancestor_path_with_self(&self, node: NodeId) -> Vec<NodeId> {
        let mut path = vec![node];
        let mut current = node;
        while let Some(parent) = self.nodes.get(current).and_then(|n| n.parent) {
            path.push(parent);
            current = parent;
        }
        path.reverse();
        path
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

// ── DomError ────────────────────────────────────────────────────────

/// DOM 操作错误类型。
#[derive(Debug, Clone, thiserror::Error)]
pub enum DomError {
    /// 指定的节点不存在。
    #[error("节点不存在: {0:?}")]
    NodeNotFound(NodeId),
    /// 指定的节点不是目标父节点的子节点。
    #[error("节点 {child:?} 不是 {parent:?} 的子节点")]
    NotAChild {
        /// 父节点 ID。
        parent: NodeId,
        /// 子节点 ID。
        child: NodeId,
    },
    /// 操作会导致循环（将祖先作为子孙插入）。
    #[error("操作会导致 DOM 树中出现循环")]
    WouldCreateCycle,
    /// 试图将文档根节点作为子节点插入。
    #[error("不能将文档根节点作为子节点插入")]
    CannotInsertDocumentRoot,
    /// 试图对非元素节点附加 ShadowRoot。
    #[error("只能对元素节点附加 ShadowRoot")]
    NotAnElement,
    /// 试图对已有 ShadowRoot 的元素重复附加。
    #[error("该元素已有 ShadowRoot")]
    AlreadyHasShadowRoot,
}

#[cfg(test)]
mod t79_resident_bytes_tests {
    use super::*;
    use crate::parse_html;

    /// 文档树字节读数为正；追加文本节点后增长（堆面走查覆盖 text 内容串）。
    #[test]
    fn resident_bytes_positive_and_grows_with_content() {
        let empty = Document::new();
        let empty_bytes = empty.estimated_resident_bytes();
        assert!(empty_bytes > 0, "empty doc slotmap root should count");
        let doc = parse_html("<html><body><p id=a class=x>hello</p></body></html>");
        let bytes = doc.estimated_resident_bytes();
        assert!(
            bytes > empty_bytes,
            "parsed doc should exceed empty: {bytes} vs {empty_bytes}"
        );
        let mut grown = parse_html("<html><body><p id=a class=x>hello</p></body></html>");
        let text = grown.create_text_node(&"0123456789".repeat(64));
        let _ = grown.append_child(grown.root(), text);
        assert!(
            grown.estimated_resident_bytes() > bytes,
            "text payload should increase reading"
        );
    }
}
