//! DOM 节点核心类型定义。

use slotmap::{Key, new_key_type};

// ── NodeId ──────────────────────────────────────────────────────────

new_key_type! {
    /// DOM 节点的唯一标识符。
    ///
    /// 由 `slotmap` 生成，保证在同一 `Document` 内唯一且稳定。
    /// 即使节点被删除后创建新节点，也不会复用相同的 `NodeId`。
    pub struct NodeId;
}

impl NodeId {
    /// 检查此 ID 是否为有效（非空）值。
    ///
    /// slotmap 的 key 在创建后始终有效，但对应的节点可能已被删除。
    /// 使用 `Document::get()` 检查节点是否存在。
    #[inline]
    pub fn is_valid(self) -> bool {
        true
    }

    /// k356（wptfyi-dom）：数值化＝slotmap KeyData as_ffi（同文档内唯一、删除槽
    /// 不复用）——流式 token 序侧表的 `fid`/`f` JSON 交叉引用键发射面。
    #[inline]
    pub fn as_ffi(self) -> u64 {
        self.data().as_ffi()
    }

    /// 刀 L-a（增量布局）：`as_ffi` 的逆变换——跨 crate 通道（style-system
    /// `LAST_CASCADE_CHANGED` Mutex 通道）传来的 u64 还原 NodeId。仅对 `as_ffi`
    /// 产出值无损（slotmap version 往返保证）；任意值不自等（`from_ffi(0)` ≠
    /// 有效节点——消费方须 `Document::get` 校验）。
    #[inline]
    pub fn from_ffi(data: u64) -> Self {
        use slotmap::Key;
        Self::from(slotmap::KeyData::from_ffi(data))
    }
}

// ── QuirksMode 重导出 ───────────────────────────────────────────────

/// 重导出 html5ever 的 QuirksMode 类型。
pub use markup5ever::interface::QuirksMode;

/// 重导出 html5ever 的 Attribute 类型（`ElementData.attributes` 元素类型——
/// 引擎侧深条目属性发射消费面免重复依赖声明）。
pub use markup5ever::Attribute;

// ── NodeKind ────────────────────────────────────────────────────────

/// DOM 节点类型枚举，对应 WHATWG DOM 规范中的节点类型。
#[derive(Debug, Clone)]
pub enum NodeKind {
    /// 文档根节点（Node.DOCUMENT_NODE = 9）
    Document(DocumentData),
    /// 元素节点（Node.ELEMENT_NODE = 1）
    Element(ElementData),
    /// 文本节点（Node.TEXT_NODE = 3）
    Text(TextData),
    /// 注释节点（Node.COMMENT_NODE = 8）
    Comment(CommentData),
    /// 文档类型声明（Node.DOCUMENT_TYPE_NODE = 10）
    DocumentType(DocumentTypeData),
    /// 文档片段（Node.DOCUMENT_FRAGMENT_NODE = 11）
    DocumentFragment,
    /// 处理指令（Node.PROCESSING_INSTRUCTION_NODE = 7）
    ProcessingInstruction(ProcessingInstructionData),
    /// Shadow DOM 根节点（行为类似 DocumentFragment，封装在宿主元素内部）。
    ShadowRoot(ShadowRootData),
}

// ── DocumentData ────────────────────────────────────────────────────

/// 文档节点数据。
#[derive(Debug, Clone)]
pub struct DocumentData {
    /// 文档的 quirks mode。
    pub quirks_mode: QuirksMode,
    /// 文档内容是否为 XML/XHTML 语义（影响选择器大小写敏感性等）。
    ///
    /// ZW 用 html5ever 统一按 HTML 解析，但 WPT corpus 含大量 `.xht`/`.xhtml` 文件：
    /// 这些文档在 chromium 中按 XML 解析，属性值选择器**大小写敏感**（CSS Selectors §6.3
    /// 「case-sensitivity depends on the document language」；HTML 大小写不敏感、XML 敏感）。
    /// 此标志由 parser 检测 DOCTYPE public_id 含 "XHTML" 时置位，供 style-system matcher 分支。
    pub content_is_xml: bool,
}

// ── ElementData ─────────────────────────────────────────────────────

/// ns 感知属性查找范围（k38393，CSS Namespaces §css-attr-selectors 属性选择器
/// 匹配面——css-parser `AttrNamespace` 显式前缀形经 style-system mapper 映射到此
/// 单点枚举；dom 保持 css 类型无关）。生命周期参数借住查询侧 ns URL，零拷贝。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttrNsScope<'a> {
    /// `*|attr`——按 local name 对任意 ns 命中。
    AnyNs,
    /// `|attr`——仅 null namespace。
    NoNs,
    /// `prefix|attr` 解析形——命名空间 URL 相等。
    Url(&'a str),
}

/// 元素节点数据。
#[derive(Debug, Clone)]
pub struct ElementData {
    /// 元素的限定名（含命名空间、前缀和本地名）。
    pub name: markup5ever::QualName,
    /// 元素的属性列表。
    pub attributes: Vec<markup5ever::Attribute>,
    /// 缓存的 id 属性值（如有）。
    pub id: Option<String>,
    /// 缓存的 class 列表（如有）。
    pub class_list: Vec<String>,
    // WC-M2：`<template>` contents 不入本 struct（NodeData 尺寸敏感——加 Option<NodeId>
    // 曾致 dom 微基准全线 +2-3x 的分配/layout 劣化），改 Document 层侧表
    //（`Document::template_contents_map`，仅 template 元素有条目——绝大多数文档空表）。
}

/// 辅助函数：比较 markup5ever LocalName 与 &str。
fn local_name_eq(local: &markup5ever::LocalName, s: &str) -> bool {
    &**local == s
}

/// R190（js-dom M4）：属性**限定名**比对——html5ever 解析 `xmlns:xlink`/`xlink:href` 时
/// QualName 拆 prefix(local=xlink/href)+ns，旧查找只比 local 使带前缀属性全链丢失前缀
///（`attribute_names` 返 "xlink"、`get_attribute("xmlns:xlink")` miss）。双形态匹配：
/// 传入名与「prefix:local 限定名」或「裸 local」任一相等即命中（限定名优先——同 local
/// 多 prefix 时限定名精确，裸 local 保住既有 setAttribute('x') 简单名路径）。
fn attr_full_name_eq(attr: &markup5ever::Attribute, s: &str) -> bool {
    if let Some(p) = attr.name.prefix.as_ref() {
        let full = format!("{}:{}", &**p, &*attr.name.local);
        if full == s {
            return true;
        }
    }
    &*attr.name.local == s
}

/// 刀k402（wptfyi-dom XML mime face）：any-ns local 比对。守卫在席且存储 local
/// 含 `:` 时按限定名 **local 部**拆分比对（HTML tokenizer 视 `:` 为名字字符，
/// `xml:lang` 的 local=`xml:lang` 整名存储——CSS Namespaces `[*|attr]` 按
/// localName 语义须拆）；守卫缺席（HTML face / 既有路径）逐点恒等（整名比对）。
/// 拆分规则单一来源 = [`crate::query::qualified_local_part`]。
fn any_ns_local_eq(stored: &str, name: &str) -> bool {
    if crate::query::qualified_split_active() && stored.contains(':') {
        crate::query::qualified_local_part(stored) == name
    } else {
        stored == name
    }
}

/// js-dom M4 R124：HTML class 属性分词——分隔符仅 **ASCII whitespace**（space / `\t` /
/// `\n` / `\f` / `\r`，spec html-infrastructure「ascii whitespace」）。Rust
/// [`str::split_whitespace`] 是 Unicode 空白集（U+00A0 / U+2000-200A / U+3000 等），
/// 会把「单个 Unicode 空白字符作类名」的合法形态误切成空（WPT
/// dom/nodes/getElementsByClassName-whitespace-class-names.html 19F 簇：
/// `<span class="&#x00A0;">` 的 class 是合法单字符类名）。
pub(crate) fn split_ascii_whitespace(value: &str) -> Vec<String> {
    value
        .split([' ', '\t', '\n', '\u{000C}', '\r'])
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

impl ElementData {
    /// 创建新的元素数据。
    pub fn new(name: markup5ever::QualName, attributes: Vec<markup5ever::Attribute>) -> Self {
        let id = attributes
            .iter()
            .find(|a| local_name_eq(&a.name.local, "id"))
            .map(|a| a.value.to_string());

        let class_list = attributes
            .iter()
            .find(|a| local_name_eq(&a.name.local, "class"))
            .map(|a| split_ascii_whitespace(&a.value))
            .unwrap_or_default();

        Self {
            name,
            attributes,
            id,
            class_list,
        }
    }

    /// 获取元素的本地名（不含命名空间前缀）。
    pub fn local_name(&self) -> &str {
        &self.name.local
    }

    /// 获取元素的命名空间。
    pub fn namespace(&self) -> &str {
        &self.name.ns
    }

    /// 获取元素的 `tagName` / `nodeName`（spec DOM `dom-element-tagname`）。
    ///
    /// **HTML-uppercased local name**：HTML 命名空间元素（`http://www.w3.org/1999/xhtml`）
    /// 返回 ASCII 大写 local_name（如 `<div>` → `"DIV"`）；SVG / MathML 等非 HTML 命名空间
    /// 元素返回 local_name **原样**（大小写敏感，如 `<svg>` → `"svg"`、`<rect>` → `"rect"`）。
    /// headless 简化：不含 prefix（qualified name 的 prefix 部分省略，仅 local）。
    pub fn tag_name(&self) -> String {
        const HTML_NS: &str = "http://www.w3.org/1999/xhtml";
        if self.namespace() == HTML_NS {
            self.local_name().to_ascii_uppercase()
        } else {
            self.local_name().to_string()
        }
    }

    /// 属性有效名：HTML 命名空间元素 ASCII 小写（DOM spec 属性名 case-insensitive），
    /// 非 HTML（SVG / MathML）原样保留（大小写敏感）。依据 DOM spec「get an attribute by name」
    /// step 1（HTML 文档小写 name）与 `setAttribute` step 2（HTML 命名空间小写 qualifiedName）。
    /// spec：https://dom.spec.whatwg.org/#concept-element-attributes-get-by-name
    pub(crate) fn attr_name_effective<'a>(&self, name: &'a str) -> std::borrow::Cow<'a, str> {
        const HTML_NS: &str = "http://www.w3.org/1999/xhtml";
        // 仅当 HTML 命名空间**且** name 含 ASCII 大写字母时才分配（罕见——大写属性名编程创建）；
        // 常见情况（lowercase name）零分配 Cow::Borrowed，避免超高频属性访问的 per-call 堆分配。
        if self.namespace() == HTML_NS && name.bytes().any(|b| b.is_ascii_uppercase()) {
            std::borrow::Cow::Owned(name.to_ascii_lowercase())
        } else {
            std::borrow::Cow::Borrowed(name)
        }
    }

    /// 获取指定属性值。
    pub fn get_attribute(&self, name: &str) -> Option<String> {
        let name = self.attr_name_effective(name);
        self.attributes
            .iter()
            .find(|a| attr_full_name_eq(a, &name))
            .map(|a| a.value.to_string())
    }

    /// 获取指定属性值的零拷贝借用（P11：样式匹配每元素×候选选择器的高频路径，
    /// `get_attribute` 的 String 分配在十万级调用下成为热点）。
    pub fn get_attribute_str(&self, name: &str) -> Option<&str> {
        let name = self.attr_name_effective(name);
        self.attributes
            .iter()
            .find(|a| attr_full_name_eq(a, &name))
            .map(|a| &*a.value)
    }

    /// 设置属性值。如属性已存在则更新，否则添加。
    pub fn set_attribute(&mut self, name: &str, value: &str) {
        use markup5ever::{LocalName, Namespace, QualName};
        use tendril::StrTendril;

        let name = self.attr_name_effective(name);

        if let Some(attr) = self.attributes.iter_mut().find(|a| attr_full_name_eq(a, &name)) {
            attr.value = StrTendril::from(value);
        } else {
            self.attributes.push(markup5ever::Attribute {
                name: QualName::new(None, Namespace::from(""), LocalName::from(&*name)),
                value: StrTendril::from(value),
            });
        }

        // 更新缓存（用 effective name：HTML 已小写，SVG 原样——SVG/XML "id"/"class" 大小写敏感）
        if name == "id" {
            self.id = Some(value.to_string());
        } else if name == "class" {
            self.class_list = split_ascii_whitespace(value);
        }
    }

    /// 移除指定属性。
    pub fn remove_attribute(&mut self, name: &str) -> Option<String> {
        let name = self.attr_name_effective(name);
        let idx = self.attributes.iter().position(|a| attr_full_name_eq(a, &name))?;
        let attr = self.attributes.remove(idx);

        // 更新缓存
        if name == "id" {
            self.id = None;
        } else if name == "class" {
            self.class_list.clear();
        }

        Some(attr.value.to_string())
    }

    /// 检查是否有指定属性。
    pub fn has_attribute(&self, name: &str) -> bool {
        let name = self.attr_name_effective(name);
        self.attributes.iter().any(|a| attr_full_name_eq(a, &name))
    }

    /// 刀k392（wptfyi-dom）：any-ns 分派形属性查找——`any_ns=true` 时按 **local
    /// name** 对任意命名空间命中（CSS Namespaces §attribute selectors `[*|attr]`
    /// 语义；限定名 `xlink:href` 的 local=href 命中），`false` 走既有限定名
    /// [`Self::get_attribute`]。local 比对沿用 [`Self::attr_name_effective`]（HTML
    /// 元素查询名 ASCII 小写；SVG/MathML 原样大小写敏感）。刀k402：守卫域内
    /// 存储 local 含 `:` 时按 local 部拆分（[`any_ns_local_eq`]——HTML tokenizer
    /// 视 `:` 为名字字符不拆前缀）。
    /// https://www.w3.org/TR/css-namespaces/#css-attr-selectors
    pub fn get_attribute_any_ns(&self, name: &str, any_ns: bool) -> Option<String> {
        if !any_ns {
            return self.get_attribute(name);
        }
        let name = self.attr_name_effective(name);
        self.attributes
            .iter()
            .find(|a| any_ns_local_eq(a.name.local.as_ref(), &name))
            .map(|a| a.value.to_string())
    }

    /// [`Self::get_attribute_any_ns`] 的存在性判定形（`[*|attr]` Exists 臂）。
    pub fn has_attribute_any_ns(&self, name: &str, any_ns: bool) -> bool {
        if !any_ns {
            return self.has_attribute(name);
        }
        let name = self.attr_name_effective(name);
        self.attributes
            .iter()
            .any(|a| any_ns_local_eq(a.name.local.as_ref(), &name))
    }

    /// ns 感知零拷贝属性查找（k38393，CSS Namespaces §css-attr-selectors 属性选择器
    /// 匹配面——style-system matcher 经此单点分派，避免逐 crate 重复 attr 遍历）。
    /// `AnyNs` 同 [`Self::get_attribute_any_ns`] 语义；`NoNs` 仅 null namespace
    ///（HTML 解析属性与 `setAttributeNS("", …)`——[`Self::set_attribute`] 存储形
    /// `Namespace::from("")`）；`Url(u)` 要求命名空间 URL 相等。local 比对沿用
    /// [`Self::attr_name_effective`]（HTML 查询名 ASCII 小写）＋[`any_ns_local_eq`]
    /// guard 域拆分。
    pub fn get_attribute_ns<'a>(&self, name: &str, scope: AttrNsScope<'a>) -> Option<&str> {
        let name = self.attr_name_effective(name);
        self.attributes
            .iter()
            .find(|a| match scope {
                AttrNsScope::AnyNs => any_ns_local_eq(a.name.local.as_ref(), &name),
                AttrNsScope::NoNs => a.name.ns.is_empty() && any_ns_local_eq(a.name.local.as_ref(), &name),
                AttrNsScope::Url(u) => &*a.name.ns == u && any_ns_local_eq(a.name.local.as_ref(), &name),
            })
            .map(|a| &*a.value)
    }

    /// 获取所有属性名。
    pub fn attribute_names(&self) -> Vec<String> {
        // R190：限定名输出（prefix:local）——旧只返 local 使 `xmlns:xlink` 变 "xlink"
        //（WPT Node-cloneNode-svg 的克隆属性 name 断言）。
        self.attributes
            .iter()
            .map(|a| match a.name.prefix.as_ref() {
                Some(p) => format!("{}:{}", &**p, &*a.name.local),
                None => a.name.local.to_string(),
            })
            .collect()
    }
}

// ── TextData ────────────────────────────────────────────────────────

/// 文本节点数据。
#[derive(Debug, Clone)]
pub struct TextData {
    /// 文本内容。
    pub content: String,
}

impl TextData {
    /// 创建新的文本节点数据。
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
        }
    }
}

// ── CommentData ─────────────────────────────────────────────────────

/// 注释节点数据。
#[derive(Debug, Clone)]
pub struct CommentData {
    /// 注释内容。
    pub content: String,
}

impl CommentData {
    /// 创建新的注释节点数据。
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
        }
    }
}

// ── DocumentTypeData ────────────────────────────────────────────────

/// 文档类型声明数据。
#[derive(Debug, Clone)]
pub struct DocumentTypeData {
    /// DOCTYPE 名称（如 "html"）。
    pub name: String,
    /// 公共标识符。
    pub public_id: Option<String>,
    /// 系统标识符。
    pub system_id: Option<String>,
}

// ── ProcessingInstructionData ───────────────────────────────────────

/// 处理指令数据。
#[derive(Debug, Clone)]
pub struct ProcessingInstructionData {
    /// 处理指令目标。
    pub target: String,
    /// 处理指令数据。
    pub data: String,
}

// ── ShadowRootMode ──────────────────────────────────────────────────

/// Shadow DOM 的封装模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShadowRootMode {
    /// 开放模式：外部 JavaScript 可通过 `element.shadowRoot` 访问。
    Open,
    /// 关闭模式：`element.shadowRoot` 返回 `null`。
    Closed,
}

// ── SlotAssignment ─────────────────────────────────────────────────

/// Shadow DOM slot 的分配策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotAssignment {
    /// 命名分配：根据 slot 属性自动分配。
    Named,
    /// 手动分配：通过 `assign()` 方法手动分配。
    Manual,
}

// ── ShadowRootData ─────────────────────────────────────────────────

/// ShadowRoot 节点数据。
#[derive(Debug, Clone)]
pub struct ShadowRootData {
    /// 宿主元素（ShadowRoot 附加到的元素）。
    pub host: Option<NodeId>,
    /// Shadow DOM 的封装模式。
    pub mode: ShadowRootMode,
    /// Slot 分配策略。
    pub slot_assignment: SlotAssignment,
    /// 是否为声明式 shadow root（`<template shadowrootmode>` 物化产物）——
    /// 序列化与 getHTML 以声明式模板形态回写的资格标记（whatwg/dom#831）。
    pub declarative: bool,
    /// delegatesFocus（声明式：`shadowrootdelegatesfocus` 布尔属性存在；
    /// 命令式：attachShadow init 同名字段）。
    pub delegates_focus: bool,
    /// clonable（声明式：`shadowrootclonable` 布尔属性存在；命令式：init 同名字段）。
    pub clonable: bool,
    /// serializable（声明式：`shadowrootserializable` 布尔属性存在；
    /// 命令式：init 同名字段）——getHTML({serializableShadowRoots}) 翻转与
    /// 序列化回写 `shadowrootserializable` 的资格标记。
    pub serializable: bool,
    /// referenceTarget（声明式：`shadowrootreferencetarget` 属性值原样捕获，
    /// 空值属性捕获为空串；命令式：init `referenceTarget`）——None 不回写，
    /// Some(v) 序列化为 `shadowrootreferencetarget="v"`（spec 序在 clonable
    /// 之后、customelementregistry 之前）。
    /// https://dom.spec.whatwg.org/#shadowroot-reference-target
    pub reference_target: Option<String>,
    /// `shadowrootcustomelementregistry` 布尔属性存在性（s10-registries 刀③，
    /// whatwg/html#10854 系）：仅声明式物化捕获——属性声明该 DSR 拥有独立
    /// registry 槽（initialize 前为 null registry 粘滞面，adopt 跨文档不重钉；
    /// 无属性 DSR 无显式槽，live 解析节点文档默认）。命令式 attachShadow 的
    /// {customElementRegistry} 选项不走本位（shim JS 槽直记）。
    pub custom_element_registry: bool,
    /// 刀205（wptfyi-dom）：`shadowrootadoptedstylesheets` 属性值原样捕获
    ///（whatwg/html#12339：模板属性声明 DSR 初始 adoptedStyleSheets——说明符
    /// 空白分隔列表经 import map 解析装表）。None＝属性缺席（序列化不回写）；
    /// Some(v) 含 present-and-empty 空串形（序列化回写原值，shim hydrate 解析）。
    /// 命令式 attachShadow 无本属性对影（spec 仅声明式）。
    /// https://github.com/whatwg/html/pull/12339
    pub adopted_stylesheets: Option<String>,
}

impl ShadowRootData {
    /// 创建新的 ShadowRoot 数据。
    pub fn new(mode: ShadowRootMode) -> Self {
        Self {
            host: None,
            mode,
            slot_assignment: SlotAssignment::Named,
            declarative: false,
            delegates_focus: false,
            clonable: false,
            serializable: false,
            reference_target: None,
            custom_element_registry: false,
            adopted_stylesheets: None,
        }
    }
}

// ── NodeData ────────────────────────────────────────────────────────

/// 节点的完整数据（含树结构信息）。
#[derive(Debug, Clone)]
pub struct NodeData {
    /// 节点类型及类型特定数据。
    pub kind: NodeKind,
    /// 父节点（文档根节点和 DocumentFragment 的 parent 为 None）。
    pub parent: Option<NodeId>,
    /// 子节点列表（按文档顺序）。
    pub children: Vec<NodeId>,
    /// 合成节点（渲染注入的 ::before/::after 伪元素替身——`zw-pseudo` 盒、伪文本
    /// 子、content:url 图片等）。伪元素不属于文档树（CSS Pseudo-Elements §1，
    /// https://www.w3.org/TR/css-pseudo-4/#generating-pseudo-elements）：不进
    /// innerHTML/outerHTML 序列化。2026-11-04 zinc 定谳：无标记时序列化把合成节点
    /// 写进 html 快照，re-parse 后成为真实布局参与者（github trending 100+ 幽灵
    /// `zw-pseudo` 灌进 flex 容器 → 右侧下拉 114×8 塌缩），与原始字节渲染分歧。
    pub synthetic: bool,
}

impl NodeData {
    /// 创建新的节点数据。
    pub fn new(kind: NodeKind) -> Self {
        Self {
            kind,
            parent: None,
            children: Vec::new(),
            synthetic: false,
        }
    }

    /// 检查是否有子节点。
    pub fn has_children(&self) -> bool {
        !self.children.is_empty()
    }

    /// 获取第一个子节点。
    pub fn first_child(&self) -> Option<NodeId> {
        self.children.first().copied()
    }

    /// 获取最后一个子节点。
    pub fn last_child(&self) -> Option<NodeId> {
        self.children.last().copied()
    }
}
