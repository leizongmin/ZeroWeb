//! 基础选择器解析与匹配。
//!
//! 支持的简单选择器格式：
//! - 标签名：`"div"`, `"span"`
//! - ID 选择器：`"#myid"`
//! - 类选择器：`".myclass"`
//! - 属性选择器：`"[attr]"`, `"[attr=value]"`, `"[attr~=value]"`

use crate::node::ElementData;

/// R159：type selector 命名空间限定形态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NsKind {
    /// 缺省（无 ns 限定——任意 ns 的同名 localName，与既有引擎行为一致）。
    #[default]
    Default,
    /// `*|div`——任意 ns。
    AnyNs,
    /// `|div`——仅显式空 ns（namespace 为空串）。
    EmptyNs,
}

// 刀k402（wptfyi-dom）：XML qualified-name 拆分守卫——DOMParser XML mime 文档经
// `__zw_parse_html_query` 以 HTML 解析器重解析，`cp:coreProperties` 元素与
// `xml:lang` 属性的前缀不拆（HTML tokenizer 视 `:` 为名字字符，local 即限定名）。
// 守卫开启时 tag 与 any-ns 属性匹配按最后一个 `:` 后的 local 部分命中
//（CSS Selectors §type selector / CSS Namespaces §attribute selector 的 local
// name 语义）。仅查询匹配消费（thread-local，query 面进出），产品树/序列化零变化；
// 守卫缺席（HTML 面全部调用点）逐点恒等。
// https://www.w3.org/TR/selectors-4/#type-selectors
thread_local! {
    static QUALIFIED_SPLIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 在 `f` 执行期间开启 qualified-name 拆分匹配（XML mime 重解析查询面专用，
/// 见 [`QUALIFIED_SPLIT`]）。嵌套安全（恢复先前值）。
pub fn with_qualified_name_split<T>(f: impl FnOnce() -> T) -> T {
    QUALIFIED_SPLIT.with(|c| {
        let prev = c.replace(true);
        let out = f();
        c.set(prev);
        out
    })
}

/// 守卫现值（node.rs any-ns 属性臂读取）。
pub fn qualified_split_active() -> bool {
    QUALIFIED_SPLIT.with(std::cell::Cell::get)
}

/// [`with_qualified_name_split`] 的条件形——`on=false` 直调（守卫缺席路径，
/// 不进 thread-local）。
pub fn with_qualified_name_split_if<T>(on: bool, f: impl FnOnce() -> T) -> T {
    if on { with_qualified_name_split(f) } else { f() }
}

/// 限定名的 local 部分（最后一个 `:` 之后；无 `:` 原样返回）。
pub(crate) fn qualified_local_part(name: &str) -> &str {
    match name.rfind(':') {
        Some(i) => &name[i + 1..],
        None => name,
    }
}

/// 简单选择器（仅支持单层选择器，不支持组合器）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimpleSelector {
    /// 标签名匹配（大小写不敏感）。
    pub tag: Option<String>,
    /// R159：type selector 的命名空间限定（WPT Namespace selector 簇）：
    /// `div` 缺省（HTML 文档默认 ns 语义——本引擎按「任意 ns 中的同名 localName」
    /// 近似，与既有行为一致）、`*|div` AnyNs（任意 ns）、`|div` EmptyNs（仅
    /// namespace 为空串的元素——WPT `#no-namespace |div` expect 仅 createElementNS
    /// ("", div) 产物）。
    pub ns_kind: NsKind,
    /// ID 匹配。
    pub id: Option<String>,
    /// 类名匹配列表（支持多个类选择器，如 `.a.b`）。
    pub classes: Vec<String>,
    /// 属性匹配。
    pub attribute: Option<AttributeSelector>,
    /// 伪类列表（`:nth-child(n)` / `:first-child` 等，AND 语义；需 sibling 位置上下文，由
    /// [`SimpleSelector::matches_full`] 配合 [`ElementPosition`] 评估，`matches` 自身不检查）。
    pub pseudos: Vec<PseudoClass>,
}

/// 伪类（需 sibling/树位置上下文，非元素自身属性）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PseudoClass {
    /// `:nth-child(an+b)`——在所有元素兄弟中第 n 个。
    NthChild(Nth),
    /// `:nth-of-type(an+b)`——在同 tag 元素兄弟中第 n 个。
    NthOfType(Nth),
    /// `:nth-last-child(an+b)`——在所有元素兄弟中倒数第 n 个。
    NthLastChild(Nth),
    /// `:nth-last-of-type(an+b)`——在同 tag 元素兄弟中倒数第 n 个。
    NthLastOfType(Nth),
    /// `:nth-child(an+b of S)`（Selectors L4 §16）：元素须匹配 `of` 列表 S 中任一选择器，且
    /// 在父元素**仅计匹配 S 的元素兄弟**中的位置满足 `an+b`。`of_selectors` 为简单选择器字符串
    /// 列表（`,` 分隔，每个由 `parse_simple_selector` 解析），需兄弟枚举 + S 过滤，由
    /// `Document::matches_nth_child_of` 求值（`matches_full` 延后返 true）。
    NthChildOf(Nth, Vec<String>),
    /// `:nth-last-child(an+b of S)`（Selectors L4）：从末尾仅计匹配 S 的兄弟。同 [`NthChildOf`]
    /// 由 `Document::matches_nth_last_child_of` 求值。
    NthLastChildOf(Nth, Vec<String>),
    /// `:first-child`——首个元素兄弟。
    FirstChild,
    /// `:last-child`——末个元素兄弟。
    LastChild,
    /// `:only-child`——唯一元素兄弟。
    OnlyChild,
    /// `:first-of-type`——同 tag 首个。
    FirstOfType,
    /// `:last-of-type`——同 tag 末个。
    LastOfType,
    /// `:only-of-type`——同 tag 唯一。
    OnlyOfType,
    /// `:root`——文档根元素（`<html>`）。
    Root,
    /// R159：伪元素（`:before`/`:after`/`:first-line`/`:first-letter` 一冒号 legacy
    /// 与 `::before` 等二冒号 modern，及 `::slotted(...)`）——**合法但恒不匹配**
    /// （spec DOM querySelector 不匹配伪元素；WPT 期望 expect: [] 不抛）。
    PseudoElement,
    /// `:host` / `:host(<compound>)`（css-scoping-1 §host-rule：
    /// https://drafts.csswg.org/css-scoping/#host-rule）——shadow host 匹配仅在
    /// shadow 树语境有效；document 级 querySelector **合法解析、恒不匹配**（k132
    /// selector-validity 刀：host-parsing 判据面 bare/单 compound 实参合法形）。
    Host(Option<Box<SimpleSelector>>),
    /// `:host-context(<compound>)`（css-scoping-1 §host-context-rule）——同
    /// [`PseudoClass::Host`]：合法解析、恒不匹配。
    HostContext(Option<Box<SimpleSelector>>),
    /// 宽纳伪类（k132 selector-validity 刀）：`::part()` 后缀域放行的非结构性
    /// 伪类中本引擎无求值通道的具名集（autofill/future/past/paused/playing/
    /// picture-in-picture/popover-open/xr-overlay/active-view-transition(-type())/
    /// state() 等——css-shadow-1 §part 后缀允许「不依赖文档树语境的伪类」开放集，
    /// https://drafts.csswg.org/css-shadow/#part）。合法解析、恒不匹配（判据只考
    /// 文法；匹配面按「document 级无该状态信号」零命中语义与 :fullscreen/:modal
    /// 同型）。值为归一化 `name(args)` 原文形。
    Other(String),
    /// `:empty`——无子节点（含文本；spec：无 element/text 子，注释允许，本实现简化为无任何子）。
    Empty,
    /// `:not(<selector-list>)`——否定伪类（Selectors L4 §4.3 <negation>，
    /// https://www.w3.org/TR/selectors-4/#negation）：实参为 selector list，
    /// **任一内层命中即否决**，全不命中才通过。内层为 compound simple selector
    /// （可含伪类，如 `:not(:first-child)`）。complex 实参（含顶层组合器/空白）
    /// 与函数式伪类嵌套 conservative 不支持——解析失败 → 整个选择器 unsupported
    /// （与 shim handle 面语义对齐，不宽松吞错）。
    /// FIXME(selectors-4): complex 实参（`.a > .b`）规范允许，待选择器引擎升级放开。
    Not(Vec<SimpleSelector>),
    /// complex 实参否定（Selectors L4 §4.3 <negation> 允许 complex selector，
    /// k38360）：实参 selector list 按顶层逗号拆分的原串列表——任一实参含组合器
    /// （tokenize 多段）即整列表走此形，求值延后至 Document 复评
    /// （[`SimpleSelector::matches_full`] 无 Document 访问，同 `Has` 延后形；
    /// 延后真值＝复评缺位处 over-match——matches_full 无裸消费者，权威消费链
    /// `Document::element_matches_selector` 复评臂覆盖）。strict 语义：非法实参
    /// 在 parse 端整选择器拒收（与旧 `Not` 同）。
    NotComplex(Vec<String>),
    /// `:is(s1, s2, …)` / `:where(…)`——选择器列表，匹配满足**任一**内嵌简单选择器的元素。
    /// `:where` 语义同 `:is`（区别仅在特异性，本引擎无特异性概念，故共用）。
    Is(Vec<SimpleSelector>),
    /// complex 实参并集（Selectors L4 §4.1，k38360）：同 [`PseudoClass::NotComplex`]
    /// 的延后求值形，任一实参命中即真。forgiving 语义（`:is`/`:where`）：非法实参
    /// parse 端丢弃，全非法（空表）＝合法零匹配（csswg-drafts #413；空表 `any`
    /// 恒 false 自然成立）。
    IsComplex(Vec<String>),
    /// `:has(inner)` / `:has(> inner)`——关系伪类，匹配拥有匹配 `inner` 的后代（默认）或直接子
    /// （`> ` 前缀）的元素。`inner` 为选择器字符串（可为含组合器的链）。需 Document 子树求值——
    /// [`SimpleSelector::matches_full`] 对 `Has` 延后返 `true`，由
    /// `Document::element_matches_selector` 实际评估。
    Has {
        /// 内嵌选择器字符串（可为含组合器的链，如 `.a .b`）。由 Document 子树求值。
        inner: String,
        /// `true` = `:has(> inner)` 直接子作用域；`false` = `:has(inner)` 后代作用域。
        child_scope: bool,
    },
    /// `:has-slotted`（css-scoping-1 has-slotted，csswg-drafts #10586 tentative——
    /// https://github.com/w3c/csswg-drafts/pull/10586）：匹配有已分配节点的
    /// `<slot>` 元素（语义对齐 `HTMLSlotElement/assignedNodes()`——manual 根取
    /// `assign()` 手动表、auto 根取自动分配表；文本节点计入，故非 `:has-slotted(*)`
    /// 别名）。函数形 `:has-slotted(<compound>)` query 域暂不识别（wptfyi-css
    /// k137 刀域＝manual-assignment 判据页 bare 形 4 键）。需 Document 分配表
    /// 求值——`matches_full` 延后返 `true`，由 `Document::element_matches_selector`
    /// 实际评估。
    HasSlotted,
    /// `:checked`——选中态表单元素（`<input type=checkbox|radio>` 带 `checked` 属性，或
    /// `<option>` 带 `selected` 属性）。纯元素属性求值（`matches_full` 内）。
    Checked,
    /// `:disabled`——禁用态表单控件（button/input/select/textarea/option/optgroup 带
    /// `disabled` 属性，或位于带 `disabled` 的 `<fieldset>` 后代——HTML spec §4.10.18 禁用
    /// 传播，首个 `<legend>` 内除外）。祖先链传播由
    /// [`crate::Document::is_effectively_disabled`] 求值（matches_full 延后返 true）。
    Disabled,
    /// `:enabled`——启用态表单控件（表单控件且非 [`PseudoClass::Disabled`]）。
    Enabled,
    /// `:required`——可约束表单控件（input/select/textarea）带 `required` 属性。纯元素属性求值。
    Required,
    /// `:optional`——可约束表单控件无 `required` 属性（`:required` 在可约束元素上的补集）。
    Optional,
    /// `:read-write`——可编辑文本控件（文本可编辑 type 的 input 或 textarea），无 `readonly`/`disabled`。
    /// 纯元素属性求值（注：`contenteditable` 未实现）。
    ReadWrite,
    /// `:read-only`——非 `:read-write`（所有不可编辑元素，含 `<p>`/`<div>` 等非表单元素）。
    ReadOnly,
    /// `:placeholder-shown`——input/textarea 正在显示 placeholder（有 `placeholder` 且当前无值）。
    /// 需读子文本节点（textarea），延后至 `Document::is_placeholder_shown` 复评。
    PlaceholderShown,
    /// `:indeterminate`——`<progress>` 无 `value`，或 `<input type=radio>` 其组内无 checked 成员。
    /// 需子树扫描（radio 组），延后至 `Document::is_indeterminate` 复评。
    Indeterminate,
    /// `:default`——默认表单元素：`<option selected>` / checkbox/radio 带 `checked` / form 内首个 submit 按钮。
    /// 需 form owner 子树扫描，延后至 `Document::is_default_form_element` 复评。
    Default,
    /// `:any-link`——超链接源锚元素并集（`<a>`/`<area>`/`<link>` 带 `href` 属性，CSS Selectors
    /// L4 §18：any-link = link 与 visited 的并集，HTML 里 a/area/link[href] 皆算）。
    /// 纯元素属性求值（`matches_full` 内）。
    AnyLink,
    /// `:link`——**超链接**元素（`<a>`/`<area>` 带 `href` 属性，CSS Selectors L4 §18）。
    /// 与 `:any-link` 的分工：HTML 的 `<link>` 是外部资源链接（external resource link）
    /// 而非超链接（hyperlink），不属 `:link`——WPT dom/nodes selectors 套件
    /// "not matching link elements with href attributes" 钉面（Chromium 同此）；
    /// `<link>` 仅归 `:any-link`。静态下等价（全当未访问，隐私安全）。
    Link,
    /// `:visited`——已访问超链接。出于隐私安全（CSS Selectors L4 §18：`:visited` 在样式表外
    /// 恒不匹配），本引擎静态永不匹配（`matches_full` 内返 false）。
    Visited,
    /// `:scope`——文档样式表作用域根（`<html>`，等价 `:root`，镜像 style-system 语义）。
    /// 需 Document 知道元素是否文档根，延后至 `Document::is_scope_element` 复评。
    Scope,
    /// `:lang(ranges)`——元素语言匹配（CSS Selectors L4 §14）：自身或最近祖先 `xml:lang`/`lang`
    /// 属性，逗号分隔 BCP 47 语言范围列表 OR 匹配。需祖先链 + BCP 47 匹配，延后至
    /// `Document::matches_lang` 复评。
    Lang(Vec<String>),
    /// `:dir(ltr|rtl)`——元素方向性匹配（CSS Selectors L4 §14）：按 HTML §3.2.6.4
    /// the-directionality 算法（`dir` 属性态 switch——Auto 态表单关联元素 value 面、
    /// Undefined 态 bdi/input-tel/父继承分路）。需祖先链 + 子树扫描，延后至
    /// `Document::matches_dir` 复评。
    Dir(String),
    /// `:target`——当前文档 URL fragment（百分号解码）指向的唯一元素（CSS Selectors L3 §6.6.2）。
    /// 需读文档 URL，延后至 `Document::is_target_element` 复评。
    Target,
    /// `:valid`——候选校验元素（input/select/textarea，非 disabled/readonly）无约束失败
    /// （HTML §4.10.20）。静态子集：valueMissing + range 越界；patternMismatch/typeMismatch 不
    /// 在静态范围（permissive valid，与 engine shim ValidityState 同哲学）。延后至
    /// `Document::is_valid_element` 复评。
    Valid,
    /// `:invalid`——候选校验元素存在任一静态约束失败（`:valid` 补集）。延后至
    /// `Document::is_invalid_element` 复评。
    Invalid,
    /// `:in-range`——range-applicable input（number/range/date 等）有 value 且落在 [min,max]。
    /// 延后至 `Document::is_in_range_element` 复评。
    InRange,
    /// `:out-of-range`——range-applicable input 有 value 但 <min 或 >max。延后至
    /// `Document::is_out_of_range_element` 复评。
    OutOfRange,
    /// `:defined`——元素已定义（HTML §3.1.3 + CSS Selectors §10）：内置元素或**已升级**的自定义元素
    /// 匹配；**未升级**的自定义元素（标签为合法 custom element 名但尚未 `customElements.define`）
    /// 不匹配。Web Components 高频特征检测（`:not(:defined)` 隐藏未升级组件、`:defined` 触发升级后逻辑）。
    ///
    /// **静态近似（dom crate 无 customElements registry）**：合法 custom element 名（含连字符、
    /// 首字符小写 ASCII 字母、无大写）的元素在 parse 时视为**未升级**（registry 在 engine 层，
    /// dom crate 不可见）→ `:defined` 返 false；其余（原生 HTML 元素、含大写或无连字符的 tag）
    /// → `:defined` 返 true。镜像 R3271 fast-path 的连字符启发式（更精确的 PotentialCustomElementName
    /// 见 [`is_valid_custom_element_name`]）。registry-aware 精确化（engine 注入已注册名集）为 follow-up。
    Defined,
    /// `:state(<ident>)`——HTML §custom-state-pseudo-class（k211）：元素
    /// CustomStateSet（`elementInternals.states`）含该 ident 时匹配。值为**转义
    /// 消解后**的 ident 原文（解析时经 [`parse_css_ident_arg`] 解 `\` 转义，如
    /// `\(escaped\ state` → `(escaped state`）；求值单点 [`is_element_in_state`]——
    /// 读 JS CustomStateSet 包装面写入元素的状态印记属性（[`STATE_MARK_ATTR`]，
    /// percent-编码成员集；真平台 states 是 internals 内部状态非内容属性，印记是
    /// matches/级联/离线 gCS 三求值面的统一数据通道）。
    /// https://html.spec.whatwg.org/multipage/custom-elements.html#custom-state-pseudo-class
    State(String),
    /// `:blank`——值空或纯空白的文本输入控件（CSS UI L4 / Selectors L4 §12）：`<input>` 的 `value`
    /// 属性空/缺省，或 `<textarea>` 的文本内容空/纯空白。与 [`PseudoClass::PlaceholderShown`] 的空值
    /// 检测同源，但**不要求** `placeholder` 属性（无条件空值匹配）。延后至
    /// [`crate::Document::is_blank_element`] 复评（须读 textarea 子文本，matches_full 无 Document 访问）。
    Blank,
    /// `:fullscreen`——处于全屏态的元素（Fullscreen API
    /// https://fullscreen.spec.whatwg.org/#dom-element-requestfullscreen）。全屏须 JS
    /// `requestFullscreen()` 激活（运行时状态），静态解析的 DOM 不可知 → 静态永不匹配
    /// （镜像 [`PseudoClass::Visited`] 永不匹配模式）。识别此伪类使复合选择器如 `div:not(:fullscreen)`
    /// 不再被当无效（静默返空），与 CSS matcher（`_ => false`）一致。
    Fullscreen,
    /// `:modal`——以模态方式运行的 top-layer `<dialog>`（HTML §3.4.2，经 JS `showModal()` 激活）。
    /// 模态须运行时 `showModal()` 调用（非 `<dialog open>`，后者经 `show()` 非模态），静态解析的 DOM
    /// 不可知 → 静态永不匹配（镜像 [`PseudoClass::Visited`]）。识别此伪类使复合选择器如
    /// `dialog:not(:modal)` 不再被当无效，与 CSS matcher 一致。
    Modal,
    /// `:popover-open`/`:popover-closed`——popover 显示/隐藏态（HTML §6.12.2
    /// https://html.spec.whatwg.org/multipage/popover.html#the-popover-open-pseudo-class）。
    /// showing 态由 JS `showPopover()`/`hidePopover()` 激活（top-layer 成员资格），静态解析的
    /// DOM 不可知 → 静态永不匹配（镜像 [`PseudoClass::Fullscreen`]/[`PseudoClass::Modal`]）。
    /// 识别目的：`querySelectorAll(':popover-open')` 等裸/复合查询不再抛 SyntaxError
    ///（light-dismiss-event-ordering 22F 红因），复合形落合法解析零命中语义；真实匹配在
    /// engine shim JS 特判臂（R5233 matches + 刀180 qSA 裸形特判，运行时态不进静态引擎）。
    PopoverOpen,
    /// `:popover-closed`——popover 非显示态（HTML §6.12.2，与 [`PseudoClass::PopoverOpen`]
    /// 同源识别动机：静态解析不可知 → 恒不匹配，识别使查询不抛 SyntaxError）。
    PopoverClosed,
    /// `:autofill`/`:-webkit-autofill`——正被浏览器自动填充的表单控件（HTML §4.10.7.1
    /// https://html.spec.whatwg.org/multipage/#selector-autofill）。自动填充是 UA 交互
    /// 运行时状态，headless 解析流程无填充引擎 → 静态永不匹配（镜像
    /// [`PseudoClass::Fullscreen`]/[`PseudoClass::PopoverOpen`] 识别动机：autofill.html
    /// `test_valid_selector(":autofill")` 断言 querySelector/insertRule 不抛）。
    /// FIXME: 无 autofill 引擎接入计划；保持永不匹配语义。
    Autofill,
    /// `:focus`——当前获得焦点的元素（CSS Selectors L3 §6.6.2 / DOM §3.3 Focus）。焦点为运行时
    /// 状态（engine JS 桥 `.focus()`/`.blur()` 注入 `Document`，`set_focus_element`），DOM 静态
    /// 解析不可知 → `querySelector` 恒不匹配（镜像 [`PseudoClass::Visited`]/[`PseudoClass::Fullscreen`]）。
    /// CSS 渲染路径不受此限：style-system matcher 持 Document，经 focus 子模块
    ///（`is_focus_element`/`has_focus_within`）真实匹配 `:focus`/`:focus-within`。
    Focus,
    /// `:focus-visible`——键盘导航获得焦点的元素（CSS Selectors L4 §14）。焦点启发式（键盘 vs 鼠标）
    /// 须运行时交互信号，静态不可知 → 静态永不匹配（镜像 [`PseudoClass::Focus`]；CSS matcher 侧
    /// 亦留恒不匹配——无键盘/鼠标信号源）。
    FocusVisible,
    /// `:focus-within`——自身或后代获得焦点的元素（CSS Selectors L4 §14）。运行时焦点状态，
    /// DOM 静态解析不可知 → 恒不匹配（镜像 [`PseudoClass::Focus`]；CSS 渲染路径经 focus 子模块
    /// `has_focus_within` 真实匹配）。
    FocusWithin,
    /// `:active`——用户按下（pointerdown/键盘激活按压间）的元素（CSS Selectors L4 §15）。
    /// M2-S196（html-semantics focus 时序域，2026-11-01）起为运行时真匹配：shim trusted
    /// UA 按压面（键盘 Space 激活族 / 指针 down 序列——label 路由到 labeled control）
    /// 经 `Document::set_active_element` 注入，`Document::element_matches_selector`
    /// 延后复评（同 `:target`/`:valid` 两阶段模式）。与 `:focus` 家族的静态永不匹配
    /// 不同——正匹配面（WPT checkable-active-onblur 族 `input:active` 查询）是语料
    /// 钉面；`:not(:active)` 否定嵌套无复评通道（延后 true 在 matches_full 内层泄漏）
    /// 为该两阶段模型已知局限（同 `:not(:target)`）。CSS 渲染路径暂无逐帧注入通道
    ///（render Document 每帧重建）→ 样式面另行挂账。
    Active,
    /// `:hover`——指针悬停下的元素（CSS Selectors L4 §15）。悬停为运行时交互状态，
    /// DOM 静态解析不可知 → 静态永不匹配（镜像 [`PseudoClass::Active`]）。识别理由同上：
    /// selector validity 接受面与 style-system `SUPPORTED_SIMPLE_PSEUDO_CLASSES` 对齐。
    Hover,
    /// `:filtered`——filterable select 过滤态（whatwg/html #12050 谱系：`<input
    /// filter=idref>` 关联 select，输入值变化时文本不匹配的 option 进入过滤态）。
    /// s326（html-semantics M2 切片 326）起为运行时真匹配：shim 过滤算法经
    /// `Document::set_filtered_options` 注入，`Document::element_matches_selector`
    /// 延后复评（镜像 [`PseudoClass::Active`] 两阶段模式；`:not(:filtered)` 否定
    /// 嵌套局限同 `:not(:active)`）。识别理由：`option:not(:filtered)` 语料查询
    /// 合法性 + selector validity 接受面与 style-system
    /// `SUPPORTED_SIMPLE_PSEUDO_CLASSES` 对齐。
    Filtered,
    /// `:open`——处于打开态的元素（CSS Selectors L4 #open-state；HTML §4.11.2
    /// dialog / §4.11.1 details——带 `open` 属性）。纯元素属性求值（静态可判，无
    /// 运行时注入）。select 的 picker 打开态（customizable-select 谱系）为运行时
    /// shim 状态，静态 DOM 不可知 → select 上 `:open` 恒不匹配（真值通道随 picker
    /// 态注入面挂账）。无 open/closed 状态的元素（非 dialog/details）两者均不匹配
    ///（Chromium 同面）。
    Open,
    /// `:closed`——处于关闭态的 dialog/details 元素（[`PseudoClass::Open`] 补集，
    /// 同限定 dialog/details；非 open-state 元素两者均不匹配）。
    Closed,
}

/// `:nth-*` 的 `an+b` 表达式（a=系数，b=常量；匹配条件：存在 k≥0 使 position = a*k+b）。
/// `odd`=(2,1)、`even`=(2,0)、纯整数 `5`=(0,5)、`n`=(1,0)、`2n+1`=(2,1)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nth {
    /// 系数 a（`n` 的倍数）。
    pub a: i32,
    /// 常量 b。
    pub b: i32,
}

impl Nth {
    /// position（1-based）是否匹配 `an+b`：存在非负整数 k 使 position = a*k + b。
    pub fn matches(self, position: i32) -> bool {
        if self.a == 0 {
            position == self.b
        } else {
            let diff = position - self.b;
            diff % self.a == 0 && diff / self.a >= 0
        }
    }
}

/// 元素在兄弟中的位置上下文（伪类评估用，由 `Document` 计算后传入）。
#[derive(Debug, Clone, Copy, Default)]
pub struct ElementPosition {
    /// 在所有元素兄弟中的 1-based 序号。
    pub child_index: usize,
    /// 元素兄弟总数（含自身）。
    pub child_count: usize,
    /// 在同 tag 元素兄弟中的 1-based 序号。
    pub type_index: usize,
    /// 同 tag 元素兄弟总数（含自身）。
    pub type_count: usize,
    /// 是否文档根元素（`<html>`，无元素父）。
    pub is_root: bool,
    /// 是否无子节点（`:empty`）。
    pub is_empty: bool,
}

/// 属性选择器。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeSelector {
    /// 属性名。
    pub name: String,
    /// 属性值匹配模式。
    pub matcher: AttributeMatcher,
    /// R200（js-dom M4）：**大小写不敏感标志**（CSS Selectors L4 §attribute-selectors
    /// 的 `[attr=value i]` / `[attr=value s]` 尾标志）——`i`/`I` 置 true（比较双側
    /// ASCII 小写），`s`/`S` 置 false（显式敏感，HTML 属性本就敏感，恒等）。
    /// WPT ParentNode-querySelector-case-insensitive 的 `input[name*=user i]`。
    pub ci: bool,
    /// 刀k392（wptfyi-dom）：显式 `*|` 任意命名空间前缀（CSS Namespaces §attribute
    /// selectors——`[*|attr]` 按 **local name** 对任意 ns 属性命中，含带前缀限定名
    /// `xlink:href`（local=href）；无前缀 `[attr]` 旧形仍按限定名比对（L4 any-ns
    /// 缺省语义 FIXME 挂账，改动面收敛本钉）。语料 sanitizer-javascript-url 段 4
    /// `div.querySelector("[*|href]")` fallback 实证。
    pub any_ns: bool,
}

/// 属性值匹配模式。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttributeMatcher {
    /// 仅存在：`[attr]`
    Exists,
    /// 精确匹配：`[attr=value]`
    Exact(String),
    /// 空格分隔列表包含：`[attr~=value]`
    Includes(String),
    /// 前缀匹配：`[attr^=value]`（CSS3，值前缀）
    Prefix(String),
    /// 后缀匹配：`[attr$=value]`（CSS3，值后缀）
    Suffix(String),
    /// 子串匹配：`[attr*=value]`（CSS3，值含子串）
    Substring(String),
    /// 连字符匹配：`[attr|=value]`（CSS3，值相等或以 `value-` 开头，用于 lang/区域）
    DashMatch(String),
}

impl SimpleSelector {
    /// 检查元素是否匹配此选择器的**自身部分**（tag/id/class/attr）。
    ///
    /// **不检查伪类**——`:nth-child`/`:first-child` 等需 sibling 位置上下文（`ElementPosition`），
    /// 由 [`Self::matches_full`] 配合 `Document` 计算的位置评估。仅当无伪类时 `matches` 与
    /// `matches_full` 等价；有伪类时调用方须用 `matches_full`（经 `Document::element_matches_selector`）。
    pub fn matches(&self, elem: &ElementData) -> bool {
        // 标签名匹配（R157：`*` universal——任意 tag 命中，spec selectors-4 §6.2
        // universal selector；旧版把 "*" 当字面 tag 比对恒 miss，
        // querySelectorAll("*") 全空——WPT Universal selector 簇根源）。
        if let Some(tag) = &self.tag
            && tag != "*"
        {
            // 刀k402：qualified-split 守卫（XML mime 重解析面）——元素 local 为
            // 前缀限定形（`cp:coreproperties`）时按 `:` 后 local 部分比对；
            // 守卫缺席逐点恒等（含 HTML `<a:b>` 形——全名比对不受扰）。
            let ln = elem.local_name();
            let hit = if ln == tag.as_str() {
                true
            } else if qualified_split_active() && ln.contains(':') {
                qualified_local_part(ln).eq_ignore_ascii_case(tag)
            } else {
                ln.eq_ignore_ascii_case(tag)
            };
            if !hit {
                return false;
            }
        }
        // R159：`|div` 显式空 ns——元素 namespace 须为空串（WPT `#no-namespace |div`
        // expect 仅 createElementNS("", div) 产物；HTML 解析产物 namespace 是
        // HTMLNS 非空 → 不命中）。`*|div` AnyNs 对 namespace 无约束（localName 已
        // 比对）——无需额外判定。
        if self.ns_kind == NsKind::EmptyNs && !elem.namespace().is_empty() {
            return false;
        }

        // ID 匹配
        if let Some(id) = &self.id
            && elem.id.as_deref() != Some(id.as_str())
        {
            return false;
        }

        // 类名匹配（所有指定的类名都必须存在）
        for class in &self.classes {
            if !elem.class_list.iter().any(|c| c == class) {
                return false;
            }
        }

        // 属性匹配
        if let Some(attr_sel) = &self.attribute {
            // R200：ci 标志（`[attr=value i]`）——比较前双侧 ASCII 小写。属性值的
            // 读取走 `get_attribute` 原值；ci 时统一小写后再进各分支比较（Exists
            // 无值比较不受影响）。
            let ci = attr_sel.ci;
            match &attr_sel.matcher {
                AttributeMatcher::Exists => {
                    if !elem.has_attribute_any_ns(&attr_sel.name, attr_sel.any_ns) {
                        return false;
                    }
                }
                AttributeMatcher::Exact(value) => {
                    let attr = elem.get_attribute_any_ns(&attr_sel.name, attr_sel.any_ns);
                    let hit = match (&attr, ci) {
                        (Some(v), true) => v.eq_ignore_ascii_case(value),
                        (Some(v), false) => v.as_str() == value.as_str(),
                        (None, _) => false,
                    };
                    if !hit {
                        return false;
                    }
                }
                AttributeMatcher::Includes(value) => {
                    let attr_val = match elem.get_attribute_any_ns(&attr_sel.name, attr_sel.any_ns) {
                        Some(v) => v,
                        None => return false,
                    };
                    // R124：~= 的词分隔符同 class 域（ASCII whitespace——Unicode 空白
                    // 是字面字符非分隔符，spec attribute selector words）。
                    // R200：ci 时词与参数双双小写比较。
                    if ci {
                        let want = value.to_ascii_lowercase();
                        if !crate::node::split_ascii_whitespace(&attr_val)
                            .iter()
                            .any(|v| v.to_ascii_lowercase() == want)
                        {
                            return false;
                        }
                    } else if !crate::node::split_ascii_whitespace(&attr_val)
                        .iter()
                        .any(|v| v == value)
                    {
                        return false;
                    }
                }
                AttributeMatcher::Prefix(value) => {
                    // R158：空值 ^= 恒不匹配（WPT `[class^=""]` expect 0——
                    // spec 属性和参数均为空串时不匹配；旧版 starts_with("") 恒真）。
                    if value.is_empty() {
                        return false;
                    }
                    let attr_val = match elem.get_attribute_any_ns(&attr_sel.name, attr_sel.any_ns) {
                        Some(v) => v,
                        None => return false,
                    };
                    // R200：ci 双侧小写。
                    let hit = if ci {
                        attr_val.to_ascii_lowercase().starts_with(&value.to_ascii_lowercase())
                    } else {
                        attr_val.starts_with(value)
                    };
                    if !hit {
                        return false;
                    }
                }
                AttributeMatcher::Suffix(value) => {
                    // R158：空值 $= 恒不匹配（同 ^=——WPT `[class$=""]` expect 0）。
                    if value.is_empty() {
                        return false;
                    }
                    let attr_val = match elem.get_attribute_any_ns(&attr_sel.name, attr_sel.any_ns) {
                        Some(v) => v,
                        None => return false,
                    };
                    // R200：ci 双侧小写。
                    let hit = if ci {
                        attr_val.to_ascii_lowercase().ends_with(&value.to_ascii_lowercase())
                    } else {
                        attr_val.ends_with(value)
                    };
                    if !hit {
                        return false;
                    }
                }
                AttributeMatcher::Substring(value) => {
                    // R158：空值 *= 恒不匹配（同 ^=/$=——contains("") 恒真）。
                    if value.is_empty() {
                        return false;
                    }
                    let attr_val = match elem.get_attribute_any_ns(&attr_sel.name, attr_sel.any_ns) {
                        Some(v) => v,
                        None => return false,
                    };
                    // R200：ci 双侧小写。
                    let hit = if ci {
                        attr_val.to_ascii_lowercase().contains(&value.to_ascii_lowercase())
                    } else {
                        attr_val.contains(value)
                    };
                    if !hit {
                        return false;
                    }
                }
                AttributeMatcher::DashMatch(value) => {
                    let attr_val = match elem.get_attribute_any_ns(&attr_sel.name, attr_sel.any_ns) {
                        Some(v) => v,
                        None => return false,
                    };
                    // `[attr|=val]`：值等于 val，或以 `val-` 开头（如 `en` 匹配 `en-US`）。
                    // R200：ci 双侧小写。
                    let hit = if ci {
                        let av = attr_val.to_ascii_lowercase();
                        let want = value.to_ascii_lowercase();
                        av == want || av.starts_with(&format!("{want}-"))
                    } else {
                        attr_val == *value || attr_val.starts_with(&format!("{value}-"))
                    };
                    if !hit {
                        return false;
                    }
                }
            }
        }

        true
    }

    /// 检查元素是否匹配此选择器（**含伪类**），需 `Document` 计算的 [`ElementPosition`]。
    /// 无伪类时退化为 [`Self::matches`]。
    pub fn matches_full(&self, elem: &ElementData, pos: ElementPosition) -> bool {
        if !self.matches(elem) {
            return false;
        }
        // 多伪类 AND 语义（如 `li:first-child:last-child`）。
        self.pseudos.iter().all(|p| match p {
            PseudoClass::NthChild(nth) => nth.matches(pos.child_index as i32),
            PseudoClass::NthOfType(nth) => nth.matches(pos.type_index as i32),
            // 倒序位置：nth-last-child 从末尾数（child_count - child_index + 1）。
            PseudoClass::NthLastChild(nth) => nth.matches((pos.child_count - pos.child_index + 1) as i32),
            PseudoClass::NthLastOfType(nth) => nth.matches((pos.type_count - pos.type_index + 1) as i32),
            // `:nth-child(an+b of S)` / `:nth-last-child(an+b of S)`——须仅计匹配 S 的兄弟，
            // matches_full 无 Document 访问无法枚举兄弟，延后返 true，由
            // Document::element_matches_selector 经 matches_nth_child_of/_last_child_of 复评。
            PseudoClass::NthChildOf(_, _) | PseudoClass::NthLastChildOf(_, _) => true,
            PseudoClass::FirstChild => pos.child_index == 1,
            PseudoClass::LastChild => pos.child_index == pos.child_count,
            PseudoClass::OnlyChild => pos.child_count == 1,
            PseudoClass::FirstOfType => pos.type_index == 1,
            PseudoClass::LastOfType => pos.type_index == pos.type_count,
            PseudoClass::OnlyOfType => pos.type_count == 1,
            PseudoClass::Root => pos.is_root,
            PseudoClass::Empty => pos.is_empty,
            // R159：伪元素——DOM querySelector **恒不匹配**（spec 伪元素不是元素）。
            PseudoClass::PseudoElement => false,
            // k132：:host/:host-context 仅 shadow 树语境匹配——document 级 query
            // 零命中（合法解析不抛）；::part() 后缀宽纳伪类无 document 级求值
            // 通道——恒不匹配（同 :fullscreen/:modal 静态不可知语义）。
            PseudoClass::Host(_) | PseudoClass::HostContext(_) | PseudoClass::Other(_) => false,
            // :not(<selector-list>)——任一内层命中即否决（Selectors L4 <negation>）。
            // s326：任一内层含 `:filtered`（运行时注入态）时延后返 true——deferred-true
            // 在 Not 内层泄漏会使 `:not(:filtered)`（filterable select 语料主消费面
            // `visibleOptions()`）恒 false；延后由 Document::element_matches_selector
            // 复评（镜像 :active 顶层面）。k137：`:has-slotted`（csswg-drafts #10586
            // tentative，Document 分配表求值）内层同型延后——否则 `:not(:has-slotted)`
            // 恒否决。其余内层维持既有直评（:not(:target) 等否定嵌套局限不变——
            // 泛化修复超本切片范围）。
            PseudoClass::Not(list) => {
                if list.iter().any(|inner| {
                    inner
                        .pseudos
                        .iter()
                        .any(|p| matches!(p, PseudoClass::Filtered | PseudoClass::HasSlotted))
                }) {
                    true
                } else {
                    !list.iter().any(|inner| inner.matches_full(elem, pos))
                }
            }
            // complex 实参否定/并集（k38360）：实参 selector list 需 SelectorChain
            // 匹配（组合器求值须祖先/兄弟遍历），matches_full 无 Document 访问，
            // 延后由 Document::element_matches_selector 复评（镜像 `Has` 形）。
            PseudoClass::NotComplex(_) | PseudoClass::IsComplex(_) => true,
            // :is/:where(list)——任一内嵌匹配则真。
            // FIXME(k138+): `:is(:has-slotted)`/`:where(:has-slotted)` 内层走
            // matches_full 延后真值恒命中（over-match）——需 Document 侧 Is 复评
            // 臂（同 Not s326 形）；wptfyi-css k137 刀域不含该组合。
            PseudoClass::Is(list) => list.iter().any(|inner| inner.matches_full(elem, pos)),
            // :has(inner)——需 Document 子树求值，matches_full 无 Document 访问，延后返 true。
            // 由 Document::element_matches_selector 在 matches_full 后额外评估。
            PseudoClass::Has { .. } => true,
            // `:has-slotted` 需 Document 分配表求值（assignedNodes 语义），此处
            // 延后返 true，由 Document::element_matches_selector 实际评估。
            PseudoClass::HasSlotted => true,
            // 表单状态伪类——纯元素 tag+属性求值（无 Document/position 依赖）。
            PseudoClass::Checked => is_checked(elem),
            PseudoClass::Required => is_required(elem),
            PseudoClass::Optional => is_optional(elem),
            // `:open`/`:closed`——dialog/details open 属性态直评（判定 helper 与
            // style-system matcher 共用，R3300 DOM/CSS 同源）+ select picker 开合态
            // 延后（刀 k509，HTML §customizable select / css-ui-6）。select 臂须
            // Document 注入通道（`set_select_picker_open`），matches_full 无
            // Document 访问 → 延后返 true，由 Document::element_matches_selector
            // 复评；dialog/details 维持纯属性直评（零行为变化）。
            PseudoClass::Open | PseudoClass::Closed => match elem.local_name() {
                "dialog" | "details" => matches!(p, PseudoClass::Open) == is_open_state_element(elem),
                // select 等延后族标记位（复评见 document/mod.rs Open/Closed 臂）。
                _ => true,
            },
            // `:read-write`/`:read-only` 须含 disabled 态判定（spec：禁用控件只读）——
            // `<fieldset disabled>` 传播禁用须祖先链求值（matches_full 无 Document 访问），
            // 故延后返 true，由 Document::element_matches_selector 经
            // `is_effectively_read_write` 复评（镜像 :has()/:disabled 两阶段模式）。
            PseudoClass::ReadWrite | PseudoClass::ReadOnly => true,
            // `:placeholder-shown`/`:indeterminate`/`:default` 须 Document 子树/属性上下文，
            // 延后返 true，由 Document::element_matches_selector 复评。
            PseudoClass::PlaceholderShown | PseudoClass::Indeterminate | PseudoClass::Default => true,
            // `:blank` 须读 textarea 子文本（Document 上下文），延后返 true，由
            // Document::element_matches_selector 经 `is_blank_element` 复评。
            PseudoClass::Blank => true,
            // `:any-link`/`:link`——纯元素属性求值；`:any-link` = a/area/link 带 href 并集，
            // `:link` 收窄为超链接（a/area 带 href，排除外部资源链接 `<link>`——见枚举注记）。
            PseudoClass::AnyLink => is_any_link(elem),
            PseudoClass::Link => is_hyperlink(elem),
            // `:visited`——静态永不匹配（隐私安全，防历史探测）。
            PseudoClass::Visited => false,
            // `:fullscreen`/`:modal`——运行时 top-layer 状态（JS requestFullscreen/showModal），
            // 静态解析的 DOM 不可知 → 永不匹配（matches_full=false，非延后——line 1604 早返）。
            PseudoClass::Fullscreen | PseudoClass::Modal => false,
            // `:popover-open`/`:popover-closed`——运行时 top-layer 显示态（JS showPopover/
            // hidePopover），静态不可知 → 永不匹配（同 :fullscreen/:modal；真实匹配在
            // engine shim JS 特判臂 R5233/刀180）。
            PseudoClass::PopoverOpen | PseudoClass::PopoverClosed => false,
            // `:autofill`/`:-webkit-autofill`——UA 自动填充运行时态，静态不可知 → 永不
            // 匹配（同 :fullscreen/:modal；真实匹配语义未接入，见枚举注记）。
            PseudoClass::Autofill => false,
            // `:focus`/`:focus-visible`/`:focus-within`——运行时焦点状态（JS .focus()/用户交互），
            // 静态解析的 DOM 不可知（matches_full=false，非延后——延后会在 `:not(:focus)` 等否定
            // 嵌套里把「延后 true」泄漏成真匹配，同 :target/:valid 家族的两阶段模型局限）。
            // CSS 渲染路径（style-system matcher）不受此限：matcher 持 Document，直接读焦点
            // 状态（`Document::is_focus_element`/`has_focus_within`，focus 子模块权威判定）。
            PseudoClass::Focus | PseudoClass::FocusVisible | PseudoClass::FocusWithin => false,
            // `:active`——运行时按压态（M2-S196 起有真通道）：延后返 true，由
            // Document::element_matches_selector 经 `is_active_element` 复评（镜像
            // :target/:valid 延后族；`:not(:active)` 否定嵌套局限见枚举注记）。
            PseudoClass::Active => true,
            // `:filtered`——filterable select 过滤态（s326，whatwg/html #12050 谱系）：
            // 延后返 true，由 Document::element_matches_selector 经 `is_filtered_option`
            // 复评（镜像 :active 两阶段；`:not(:filtered)` 否定嵌套局限同上）。
            PseudoClass::Filtered => true,
            // `:hover`——运行时指针悬停状态，静态解析的 DOM 不可知 → 永不匹配
            //（headless 无悬停信号源；:active 的按压通道不覆盖 hover）。
            PseudoClass::Hover => false,
            // `:defined`——HTML §3.1.3 custom element state 求值（k210 单点
            // [`is_defined_element_state`]：非 HTML ns 恒 defined；带 is 值 →
            // customized built-in 候选按 registry 表；其余按合法 CE 名静态近似）。
            PseudoClass::Defined => is_defined_element_state(elem),
            // `:state(<ident>)`——HTML §custom-state-pseudo-class（k211）：元素
            // CustomStateSet 含该 ident。单点 [`is_element_in_state`]——印记属性
            // percent-解码逐项比对（CSS ident 转义已在解析时消解），纯属性求值
            // 无需 Document 语境，matches_full 直接判定（非延后族）。
            PseudoClass::State(state) => is_element_in_state(elem, state),
            // `:scope`/`:lang()`/`:dir()`/`:target`/`:valid`/`:invalid`/`:in-range`/`:out-of-range`
            // 需 Document 祖先链/根/URL/约束属性上下文，延后返 true，由 Document::element_matches_selector
            // 复评（镜像 :disabled 两阶段模式）。
            PseudoClass::Scope
            | PseudoClass::Lang(_)
            | PseudoClass::Dir(_)
            | PseudoClass::Target
            | PseudoClass::Valid
            | PseudoClass::Invalid
            | PseudoClass::InRange
            | PseudoClass::OutOfRange => true,
            // `:disabled`/`:enabled`——HTML spec `<fieldset disabled>` 向后代传播禁用态
            // 须沿祖先链求值（matches_full 无 Document 访问），故此处延后返 true，
            // 由 Document::element_matches_selector 经 `is_effectively_disabled` 复评
            // （镜像 :has() 的两阶段评估模式）。
            PseudoClass::Disabled | PseudoClass::Enabled => true,
        })
    }
}

/// 选择器组合器（连接两个简单选择器）。与 CSS Selectors L3 §14 对齐——style-system
/// CSS matcher 同支持全部四种（zero_css_parser::ast::Combinator），DOM querySelector
/// 选择器引擎须与之同源（R3285 闭合 `+`/`~` 缺口，延续 R3277-R3284 DOM/CSS 一致化系列）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Combinator {
    /// 后代选择器（空格）。
    Descendant,
    /// 子选择器（`>`）。
    Child,
    /// 相邻兄弟选择器（`+`）——紧邻的前一个元素兄弟。
    NextSibling,
    /// 通用兄弟选择器（`~`）——任一在先的元素兄弟。
    SubsequentSibling,
}

/// 由简单选择器与组合器构成的选择器链（如 `div > span.foo`）。
#[derive(Debug, Clone)]
pub struct SelectorChain {
    /// 从左到右的简单选择器序列。
    pub parts: Vec<SimpleSelector>,
    /// `combinators[i]` 连接 `parts[i]` 与 `parts[i + 1]`。
    pub combinators: Vec<Combinator>,
}

/// 解析含组合器的选择器链（` ` 后代 / `>` 子 / `+` 相邻兄弟 / `~` 通用兄弟）；单段时退化为简单选择器。
///
/// 与 CSS Selectors L3 §14 四组合器对齐——style-system CSS matcher 同源（R3285）。
/// 忽略 `()`/`[]` 内的组合器边界（如 `:is(a > b)` 内嵌组合器、`[a>b]` 属性值、
/// `:nth-child(2n+1)` 参数内的 `+`、`:not(.a~.b)` 内嵌 `~`）。
pub fn parse_selector_chain(selector: &str) -> Option<SelectorChain> {
    parse_selector_chain_mode(selector, ValidMode::Query)
}

/// [`parse_selector_chain`] 的模式化版本——k132 刀引入 `mode` 通道（Query/
/// Supports），供 [`selector_is_valid_mode`] 双通道共用；非宽容 Supports
/// 模式下 `:is()`/`:where()` 实参递归收紧（css-conditional-3 §supports-general）。
fn parse_selector_chain_mode(selector: &str, mode: ValidMode) -> Option<SelectorChain> {
    // R199：输入预处理（NUL→FFFD，css-syntax §5.3.3）——见 preprocess_selector 注记。
    let selector = &preprocess_selector(selector);
    // R124：ASCII-only trim（内部同源——`str::trim` 的 Unicode 空白集会剥掉单个
    // Unicode 空白字符类名的字符本体，见 trim_ascii_ws 注记）。
    let trimmed = trim_ascii_ws(selector);
    if trimmed.is_empty() {
        return None;
    }
    // 扫描出 (子选择器段文本, 指向**下一**段的组合器) 序列。组合器 `>`/`+`/`~` 与空白
    // 均为边界，但忽略 `()`/`[]` 内的出现。多个连续边界（如 `a > b` 中 `>` 两侧空白、
    // 或 `a   b` 多空白）压缩为单一组合器：显式符号（>`/`+`/`~）优先于隐式空白（后代）。
    let tokens = tokenize_combinators(trimmed);
    if tokens.is_empty() {
        return None;
    }

    // k132：影子伪元素域链级门——`::part()`/`::slotted()` 所在复合选择器后不得再接
    // 组合器（css-shadow-1 §part：`::part(mypart) span` 非法；判据页 slotted-parsing
    // 「::slotted(*) span」等链形）。尾复合合法（复合选择器本身可以是链尾）。
    let mut pending_suffix = ShadowSuffix::Free;
    let mut parts = Vec::new();
    let mut combinators = Vec::new();
    for (idx, (seg, comb)) in tokens.iter().enumerate() {
        if pending_suffix != ShadowSuffix::Free {
            return None;
        }
        let (sel, suffix) = parse_simple_selector_ctx(trim_ascii_ws(seg), mode, ShadowSuffix::Free)?;
        pending_suffix = suffix;
        parts.push(sel);
        if idx + 1 < tokens.len() {
            combinators.push(*comb);
        }
    }

    if parts.len() == 1 {
        combinators.clear();
    }

    Some(SelectorChain { parts, combinators })
}

/// 顶层逗号拆分选择器列表（spec `querySelector(All)` 接受逗号分隔列表——
/// `input, button`；旧实现把整串当单选择器解析失败 → 空结果）。忽略 `[]`/`()`
/// 内逗号（属性值 / `:not(a,b)`）。返回 `None` 表示无顶层逗号（单选择器）。
/// R156（js-dom M4）：选择器**有效性**判定（spec `dom-element-matches` /
/// `querySelector` 对非法选择器抛 SyntaxError DOMException——WPT Element-matches
/// invalidSelectors 簇）。与 `Document::matches`（best-effort 返 false）不同，
/// 本函数区分「解析失败」与「无匹配」。词法预检（裸括号/花括号/`<`、`[...]`/`(...)`
/// 配对、`ns|` 命名空间前缀、`::` 伪元素、逗号列表边界、组合器首尾）+ 结构
/// parse 双层：预检拒词法非法形态（parse 对 `]` 等裸符号容错不判非法），
/// parse 拒组合器/伪类结构错误。
pub fn selector_is_valid(selector: &str) -> bool {
    selector_is_valid_mode(selector, ValidMode::Query)
}

/// 刀k402（wptfyi-dom XML mime face）：querySelector 严格有效性门。与
/// [`selector_is_valid`]（主 face）的差异：主 face 词法层对元素段 `ns|` 前缀
/// 不看括号域（`selector_lexically_valid` 简单 `|` 臂），`:is(cp|tag)` 这种
/// **实参域**内的前缀被误判非法——而 forgiving list 语义（selectors-4 §4.5）
/// 下实参内容本就不校验（非法条目丢弃、全非法也合法零匹配）。本函数把
/// `:is(`/`:where(` 实参整体中性化为 `*` 后走既有全链：实参内容不校验
/// （forgiving 语义），其余成分严格（含 attr 命名 ns 前缀拒）。仅供 XML mime
/// face 门（`__zw_selector_valid_strict`）消费；主 face 既有 6 处 throw 面
/// （Element.matches 等）零变化。已知简化：引号内字面 `:is(` 也会被中性化
/// （语料无此形态，有效性判定结果不受影响）。
/// https://www.w3.org/TR/selectors-4/#forgiving-selector-list
pub fn selector_is_valid_dom_strict(selector: &str) -> bool {
    match neutralize_forgiving_args(selector) {
        Some(s) => selector_is_valid(&s),
        None => false,
    }
}

/// [`selector_is_valid_dom_strict`] 辅助：把每个 `:is(`／`:where(` 实参段整体
/// 替换为 `*` 占位。括号深度感知配对（[`find_matching_paren`]）；伪类名按
/// CSS ASCII case-insensitive 匹配。未配对 `(` 返 `None`（非法，直传）。
fn neutralize_forgiving_args(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    loop {
        let lower = rest.to_ascii_lowercase();
        let is_pos = lower.find(":is(");
        let where_pos = lower.find(":where(");
        let Some(pos) = [is_pos, where_pos].into_iter().flatten().min() else {
            out.push_str(rest);
            return Some(out);
        };
        // `paren_at` 必须指向 `(` 本身（[`find_matching_paren`] 契约：
        // `s.starts_with('(')`——实参首字节可自成 `:is(` 内嵌形）。
        let paren_at = pos
            + if lower[pos..].starts_with(":is(") {
                ":is".len()
            } else {
                ":where".len()
            };
        let close = find_matching_paren(&rest[paren_at..])?;
        out.push_str(&rest[..pos]);
        out.push('*');
        rest = &rest[paren_at + close + 1..];
    }
}

/// k132 selector-validity 刀：`CSS.supports('selector(…)')` 语义通道（css-conditional-3
/// §supports-general：selector() 按**非宽容**文法求值——`:is()`/`:where()` 实参以同域
/// 约束递归判定，非宽容合法形才 true）。与 [`selector_is_valid`]（Query 模式：`:is()`/
/// `:where()` 按宽容语义放行）的差异仅此一处；判据形 `::part(x):is(:first-child)`
/// Query 合法／Supports 非法（pseudo-classes-after-part forgiving 臂 driving）。
/// 影子伪元素域外的选择器两模式同判（调用方按域分派，零行为漂移）。
pub fn selector_is_supports_valid(selector: &str) -> bool {
    selector_is_valid_mode(selector, ValidMode::Supports)
}

/// [`selector_is_valid`]／[`selector_is_supports_valid`] 共同体——`mode` 区分
/// Query（querySelector/insertRule 文法）与 Supports（CSS.supports selector()）。
fn selector_is_valid_mode(selector: &str, mode: ValidMode) -> bool {
    // R199：输入预处理（NUL→FFFD，css-syntax §5.3.3）——见 preprocess_selector 注记。
    let selector = &preprocess_selector(selector);
    let trimmed = trim_ascii_ws(selector);
    if trimmed.is_empty() {
        return false;
    }
    if !selector_lexically_valid(trimmed) {
        return false;
    }
    match split_top_level_selector_list(trimmed) {
        Some(parts) => parts.iter().all(|p| parse_selector_chain_mode(p, mode).is_some()),
        None => parse_selector_chain_mode(trimmed, mode).is_some(),
    }
}

/// R156：词法层预检——裸 `(`/`)`/`{`/`}`/`<`、未配对 `[`/`]`/`(`/`)`、
/// `ns|` 命名空间前缀（未声明 ns 的选择器在本引擎一律非法——WPT Undeclared
/// namespace 簇）、`::` 伪元素（选择器匹配语义不支持）、空段逗号列表
///（`div,` / `,div`）、顶层组合器开头（`>*`）。
/// R156：`[` 后的属性名段字节（到首个关系符号 `=` 族或 `]` 止，去除首尾空白）。
fn attr_name_segment(bytes: &[u8], open: usize) -> &[u8] {
    let mut j = open + 1;
    let end = bytes.len();
    while j < end {
        match bytes[j] {
            b'=' => break,
            b'~' | b'|' | b'^' | b'$' | b'*' if bytes.get(j + 1) == Some(&b'=') => break,
            b']' => break,
            _ => j += 1,
        }
    }
    let mut seg = &bytes[open + 1..j];
    while let Some((&f, rest)) = seg.split_first() {
        if f == b' ' || f == b'\t' || f == b'\n' || f == b'\r' {
            seg = rest;
        } else {
            break;
        }
    }
    while let Some((&l, rest)) = seg.split_last() {
        if l == b' ' || l == b'\t' || l == b'\n' || l == b'\r' {
            seg = rest;
        } else {
            break;
        }
    }
    seg
}

/// R156：`[...]` 内 `=`/`~=`/`|=`/`^=`/`$=`/`*=` 之后的未引用值不得含空白。
fn attr_values_wellformed(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'[' {
            // 找匹配的 ]
            let mut j = i + 1;
            let mut depth = 1;
            while j < b.len() && depth > 0 {
                if b[j] == b'[' {
                    depth += 1;
                } else if b[j] == b']' {
                    depth -= 1;
                }
                j += 1;
            }
            let seg = &b[i + 1..j.saturating_sub(1)];
            // 段内找首个关系符号
            let mut k = 0usize;
            while k < seg.len() {
                let c = seg[k];
                if c == b'=' || (matches!(c, b'~' | b'|' | b'^' | b'$' | b'*') && seg.get(k + 1) == Some(&b'=')) {
                    // 值起点（跳过符号）
                    let vs = if c == b'=' { k + 1 } else { k + 2 };
                    let mut m = vs;
                    while m < seg.len() && (seg[m] == b' ' || seg[m] == b'\t') {
                        m += 1;
                    }
                    if m >= seg.len() {
                        return false; // `[a=]` 空值
                    }
                    // R157：**substring 族运算符**（~= ^= $= *= |=）的 unquoted 值
                    // 内部空白不拒绝——WPT Selectors-API 用例（`[class*= banana ]`，
                    // expect 命中）对 op/value 两端空白宽容，匹配端 trim 后语义等价。
                    // 精确 `=`（Exact）保持严格（`[class= space unquoted ]` 在
                    // invalidSelectors 列表——unquoted 精确值含空白非法）。
                    if c == b'=' && seg[m] != b'"' && seg[m] != b'\'' {
                        let mut e = m;
                        while e < seg.len() && seg[e] != b']' {
                            if seg[e] == b' ' || seg[e] == b'\t' {
                                // 刀k38392 slice-2（wptfyi-css）：值后空白 + 单个
                                // case-flag token（selectors-4 §attribute-selectors
                                // 文法 `[attr=value i/s]`——flag 是独立 ident token，
                                // 尾空白不算值内空白。余段剥空白后恰为单字符
                                // i/I/s/S 才放行；`[a=b i x]` 余段多 token 仍拒）。
                                let tail: Vec<u8> = seg[e + 1..]
                                    .iter()
                                    .copied()
                                    .filter(|&c| c != b' ' && c != b'\t')
                                    .collect();
                                if !(tail.len() == 1 && matches!(tail[0], b'i' | b'I' | b's' | b'S')) {
                                    return false;
                                }
                                break;
                            }
                            e += 1;
                        }
                    }
                    break;
                }
                k += 1;
            }
            i = j;
        } else {
            i += 1;
        }
    }
    true
}

fn selector_lexically_valid(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut bracket = 0i32;
    let mut paren = 0i32;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        let idx = i;
        // R157：CSS 转义对（`\x`——结构字符的转义形态 `\[`, `\]`, `\ `, `\.`）
        // 整对跳过，不参与结构判定（`.test\.foo\[5\]bar` 的 `\[` 不是 attr 括号；
        // hex 长转义 `\e9 ` 的空白终结符不构成词边界误判——按 `\`+1char 保守近似，
        // hex 尾随空白仅理论歧义，WPT 形态全覆盖）。
        if b == b'\\' {
            i += 2;
            continue;
        }
        i += 1;
        // R157：`[...]` 属性上下文内的 `|`（`|=` 运算符）与 `.`/`#`（unquoted 值
        // 字符，如 `.example.`）是合法形态——ns 前缀/class ident 校验只对元素
        // 选择器段生效（bracket > 0 跳过这三类；`:` 伪类段保持全域校验——
        // `[a=b]:not(.x)` 的 `::` 判定不受 attr 影响）。
        let in_attr = bracket > 0;
        match b {
            b'[' => {
                bracket += 1;
                // R156：属性名段校验（`[*=test]` 裸 `*=`、`[*|*=test]` 的 `*|*` 局部
                // 名 `*` 全非法）。名段（`[` 到首个关系符号）形态：`name` / `*|name` /
                // `ns|name`（ns 本引擎无声明，仅 `*|` 与空前缀合法——由 `|` 分支判）。
                // 局部 name 不得为 `*` 且须 ident 首字符（字母/_/-/转义/非 ASCII）。
                let name = attr_name_segment(bytes, idx);
                if name.is_empty() {
                    return false;
                }
                let nb = name;
                let local = match nb.iter().position(|&c| c == b'|') {
                    Some(pos) => &nb[pos + 1..],
                    None => nb,
                };
                let first = local.first().copied().unwrap_or(0);
                if local.is_empty()
                    || first == b'*'
                    || !(first == b'-'
                        || first == b'_'
                        || first == b'\\'
                        || first.is_ascii_alphabetic()
                        || first >= 0x80)
                {
                    return false;
                }
            }
            b']' => {
                bracket -= 1;
                if bracket < 0 {
                    return false;
                }
            }
            b'(' => paren += 1,
            b')' => {
                paren -= 1;
                if paren < 0 {
                    return false;
                }
            }
            // `{`/`}`/`<` 在选择器语法中无位置（块级语法 / legacy `>` 裸形态）
            b'{' | b'}' | b'<' => return false,
            // R156：`%` 非法组合器（WPT Invalid combinator `div % address`）。
            b'%' => return false,
            b'>' | b'+' | b'~' => {
                // R156：连续显式组合器（`div ++ address` / `div ~~ address`——两符号
                // 间无段字符）非法。跳过其间空白看前一字节是否同类符号。
                let mut j = idx;
                while j > 0 {
                    match bytes[j - 1] {
                        b' ' | b'\t' | b'\n' | b'\r' => j -= 1,
                        b'>' | b'+' | b'~' => return false,
                        _ => break,
                    }
                }
            }
            // R156：`.`/`#` 后必须跟 ident 首字符（字母/下划线/转义/非 ASCII——
            // `.5cm` 数字开头、`..test`/`.foo..quux` 连点、`.bar.` 尾点、裸 `.`/
            // `#` 全非法；括号内（`:not(.5cm)` 等）同规）。`-` 开头 ident 允许。
            b'.' | b'#' if !in_attr => {
                let nxt = bytes.get(idx + 1).copied().unwrap_or(0);
                // R158：U+000B（VT）按 R124 语义算**字面类名字符**（ASCII 空白分词
                // 域不含 VT；`querySelector('.'+VT)` 查询合法返 null 不抛）。
                let ident_start = nxt == b'-'
                    || nxt == b'_'
                    || nxt == b'\\'
                    || nxt == 0x0B
                    || nxt.is_ascii_alphabetic()
                    || nxt >= 0x80;
                if !ident_start {
                    return false;
                }
            }
            // `ns|type` 前缀 / `::` 伪元素（idx>0 防 `||` 误判——本引擎无 column 组合器）
            b'|' if !in_attr => {
                // R172：`|*`/`|div` 段首裸形态（idx==0）= 显式空 ns 前缀，合法
                //（`||` 仍是非法 column 组合器）。
                if idx > 0 && bytes[idx - 1] == b'|' {
                    return false;
                }
                // `|=` / `~=` 等运算符形态由 attr 分支处理；此分支只管元素段的
                // ns 前缀（`ns|div`）。
                // R156：ns 前缀选择器（`ns|div` / `^|div` / `$|div`）——本引擎未实现
                // namespace 声明（@namespace / Parses NS 变量），任何「| 前有内容」的
                // 形态一律非法（`*|div` 的任意 ns 与 `|div` 的显式空 ns 除外——
                // 前缀位是 `*` 或段首）。WPT Undeclared namespace / Invalid namespace 簇。
                // R172（js-dom M4）：`|` 的**显式空前缀**（`|div`/`|*`——`|` 是段内
                // 首字符）在**任意段位置**合法（spec selectors-4：默认 ns 声明缺省时
                // `|name` = 显式无 ns）——`#id |div` 的后代段同样合法。段首判定
                // 放宽：`|` 前回溯（跳空白/组合器符号）到段边界即放行；「| 前有
                // **非空白内容**」（`ns|div`）仍非法。
                let p = if idx == 0 { b' ' } else { bytes[idx - 1] };
                // R172：`|` 前是空白/组合器符号（`#id |div` 的后代段首）→ 显式空
                // ns 前缀，放行（回溯确认 | 与段边界之间**只有空白/组合器**——
                // `ns|div` 的 | 前是 ident 字符，回溯立即停在非空白处 j<idx 且
                // bytes[j..idx] 非全空白/符号 → 仍拒）。
                let is_segment_start = p == b' '
                    || p == b'\t'
                    || p == b'\n'
                    || p == b'\r'
                    || p == b'>'
                    || p == b'+'
                    || p == b'~'
                    || p == b',';
                if p != b'*' && !is_segment_start {
                    return false;
                }
            }
            // `::` 伪元素（idx+1 是第二冒号）——选择器匹配语义不支持
            // R159：`::` 伪元素不再词法拒绝——WPT 期望 `#x::before` 等**合法但
            // 匹配零元素**（DOM querySelector 不匹配伪元素——spec selectors-
            // matching 伪元素永不命中）。match 侧 PseudoElement 匹配恒 false；
            // `::` 后必须跟合法伪元素名（空名在 parse 层拒）。
            b':' => {}
            _ => {}
        }
    }
    // R157：**尾部未闭合 `[` 宽容**（WPT validSelectors 的 `#a [align="center"`
    // expect 命中——Selectors-API 层浏览器自动补 `]`；只有 `]` 多余（负 bracket，
    // 已在循环内拒）或 `(` 不配对仍非法。`[` 尾余 = 段尾截断，parse 端 find(']')
    // 返 None → 整链 None……须同步在 parse 端补 `]`（见 parse_simple_selector 的
    // R157 补尾），此处只做词法放行。
    // R159：**伪类参数内**的尾部未闭合 `(` 宽容（`::slotted(foo`——WPT 期望合法
    // 零匹配；`(` 后有 `:name(` 形态即伪参上下文）。顶层裸 `(` / `)` 仍非法
    //（WPT invalidSelectors）。parse 端 find(')') miss 时 args 取到串尾。
    if bracket < 0 || paren < 0 {
        return false;
    }
    if paren > 0 {
        // `:name(` 伪参上下文判定：最后一个 `:` 之后存在 `(`。无 `:`（顶层裸括号
        // 形态）→ 不合法（WPT invalidSelectors 的 `(`）。
        let paren_ctx_ok = s.rfind(':').map(|c| s[c..].contains('(')).unwrap_or(false);
        if !paren_ctx_ok {
            return false;
        }
    }
    // R156：`[attr= unquoted value ]` 未引用属性值含内部空白非法（spec 属性值
    // 未引用形态不允许空白；引用形态 `"a b"` 合法）。逐 `[...]` 段扫：`=` 后
    //（无引号包裹）遇空白即非法。
    if !attr_values_wellformed(s) {
        return false;
    }
    // 顶层逗号列表：空段非法（`div,` / `,a` / `a,,b`）。
    if let Some(parts) = split_top_level_selector_list(s) {
        for p in parts {
            if trim_ascii_ws(p).is_empty() {
                return false;
            }
        }
    }
    // 顶层以组合器符号开头（`>*` / `+a` / `~a`）——相对选择器形态，matches 不接受。
    let first = s.bytes().next().unwrap();
    !matches!(first, b'>' | b'+' | b'~' | b',')
}

pub(crate) fn split_top_level_selector_list(s: &str) -> Option<Vec<&str>> {
    let mut out: Vec<&str> = Vec::new();
    let mut start = 0usize;
    let mut depth = 0i32;
    let mut found = false;
    let bytes = s.as_bytes();
    let mut idx = 0usize;
    while idx < bytes.len() {
        let b = bytes[idx];
        // R158：转义对整对跳过（`\,` 是字面逗号——WPT escapes `#\.\,\:\!` 的
        // 逐字符转义 id；旧版在此切列表 → 残段以 `\` 开头 parse None → 整链误判非法）。
        if b == b'\\' {
            idx += 2;
            continue;
        }
        match b {
            b'(' | b'[' => depth += 1,
            b')' | b']' => {
                if depth > 0 {
                    depth -= 1;
                }
            }
            b',' if depth == 0 => {
                out.push(s[start..idx].trim());
                start = idx + 1;
                found = true;
            }
            _ => {}
        }
        idx += 1;
    }
    if !found {
        return None;
    }
    out.push(s[start..].trim());
    Some(out)
}

/// 扫描选择器，按组合器边界（`>`/`+`/`~`/空白，忽略 `()`/`[]` 内）切分为
/// `(段文本, 指向下一段的组合器)` 序列。末段的组合器无意义（填占位 `Descendant`，调用方不读）。
/// 多个连续边界压缩为显式符号优先（`>`/`+`/`~` 优先于空白后代）。
/// R156：符号串起点——从符号字节向前跳过紧邻空白（` +` 的起点是空白字节）。
/// 切分左段时用（左段 = 段首..符号串起点，不含空白与符号）。
fn seg_char_run_start(bytes: &[u8], sym_idx: usize) -> usize {
    let mut j = sym_idx;
    while j > 0 {
        match bytes[j - 1] {
            b' ' | b'\t' | b'\n' | b'\r' => j -= 1,
            _ => break,
        }
    }
    j
}

fn tokenize_combinators(s: &str) -> Vec<(&str, Combinator)> {
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut depth = 0i32;
    // 先收集所有顶层（depth==0）边界位置及类型。`pending_comb`：上一边界后待定的组合器，
    // 显式符号（>`/`+`/`~`）覆盖隐式空白（后代）；连续空白不重复计。
    // 边界 = (边界后的下一段起始字节 idx, 组合器)。
    let mut boundaries: Vec<(usize, Combinator)> = Vec::new();
    let mut i = 0usize;
    // 跟踪「自上一非空白字符以来是否已有待定组合器」，用于空白边界仅在词际触发。
    let mut last_was_segment_char = false; // 上一字节是否为段内普通字符（非边界、非边界后空白）
    let mut pending_explicit: Option<Combinator> = None;
    // R156（js-dom M4）：待定显式符号的**起始字节 idx**（符号可能带前导空白——
    // `#a1 +div` 的符号串是 " +"，起点是空白）。边界推送用符号起点切分，
    // 保证左段不含符号本体（旧版用段首 idx 切分，`#a1+div` 的左段切出 "#a1+"——
    // id 标识吞 `+`，无空格组合器全形态 miss，WPT Element-matches sibling 簇根源）。
    let mut pending_explicit_idx: usize = 0;

    while i < len {
        match bytes[i] {
            b'(' | b'[' => {
                // 刀181（wptfyi-html popover-focus-3/4）：组合器后紧邻括号开启
                //（`#a>[b]`/`#a > [b]` 形——`[attr]` 可作 compound 首成分）——显式
                // 组合器 pending 只在「段内普通字符」臂冲刷，括号臂原先不冲刷，
                // 边界永不入列 → 整串当单 compound 解析失败 → 查询恒空。
                // depth==0 进入括号前先冲刷 pending 显式符号；depth>0 的括号是
                // 属性值/伪类实参内部，与段边界无关。
                // https://drafts.csswg.org/selectors-4/#complex（compound 可仅含
                // 属性选择器，组合器后紧邻合法）。
                if depth == 0
                    && let Some(comb) = pending_explicit.take()
                {
                    boundaries.push((pending_explicit_idx, comb));
                }
                depth += 1;
                last_was_segment_char = true;
            }
            b')' | b']' => {
                if depth > 0 {
                    depth -= 1;
                }
                last_was_segment_char = true;
            }
            b'\\' if depth == 0 => {
                // 刀69：转义字节对感知（css-syntax §4.3.1 escape 的非 hex 简形——生成侧
                // js_dom_bridge escape_css_ident 对 class token 的 `>` 等边界字符转义为
                // `\>`；成分层 find_unescaped_delim/unescape_css_ident 已感知，本层原先
                // 无感知使 `span.a\>b` 在未转义 `>` 处拆链（左段尾悬挂 `\` 解析 miss）
                // ——querySelector 元素定位空壳（attributes.html Entities 案 class 值
                // "a>b" 形元素 getElementsByTagName 产物丢属性）。`\x` 两字节均段内
                // 普通字符；悬挂 `\`（串尾）只计自身，段尾成分解析 None 拒语义不变。
                // k443r2：hex 升级——`\` + hex(1-6) 后的可选单个尾随空白属转义序列
                // 本体（css-syntax §4.3.7 consume escaped code point），不作组合器
                // 空白边界。旧简形只跳 1 字节，`#sp\61\tc\65\fs` 的 `\61` 尾随 TAB
                // 被当后代边界劈分——单 compound 错拆两段、段2 落 tag 校验拒 0x0C
                // → SyntaxError 误抛（escapes 页 TAB 形）。CRLF 形零扰动：`\65` 吞
                // CR 后 LF 仍是边界，段界与旧简形恒等（消费语义与 unescape_css_string
                // 一致——单码点）。
                last_was_segment_char = true;
                if i + 1 < len {
                    i += 1;
                    if bytes[i].is_ascii_hexdigit() {
                        let mut n = 1;
                        while i + 1 < len && n < 6 && bytes[i + 1].is_ascii_hexdigit() {
                            i += 1;
                            n += 1;
                        }
                        if matches!(
                            bytes.get(i + 1),
                            Some(b' ') | Some(b'\t') | Some(b'\r') | Some(b'\n') | Some(0x0C)
                        ) {
                            i += 1;
                        }
                    }
                }
            }
            b'>' | b'+' | b'~' if depth == 0 => {
                let comb = match bytes[i] {
                    b'>' => Combinator::Child,
                    b'+' => Combinator::NextSibling,
                    b'~' => Combinator::SubsequentSibling,
                    _ => unreachable!(),
                };
                // 若紧前的边界是「空白触发的后代」且其间无段字符（符号紧随空白），
                // 显式符号覆盖该后代边界（如 `h1 + p` 中 `+` 前的空白误记为后代 → 改为相邻兄弟）。
                let mut upgraded = false;
                if !last_was_segment_char
                    && let Some(last) = boundaries.last_mut()
                    && last.1 == Combinator::Descendant
                {
                    last.1 = comb;
                    upgraded = true;
                }
                if !upgraded {
                    pending_explicit = Some(comb);
                    pending_explicit_idx = seg_char_run_start(bytes, i);
                } else {
                    pending_explicit = None;
                }
                last_was_segment_char = false;
            }
            b' ' | b'\t' | b'\n' | b'\r' if depth == 0 => {
                // 空白边界：仅在「上一字节是段内字符」**且**「无待定显式符号」时构成后代边界。
                // 若已有 pending_explicit（如 `h1 +` 中的 `+`），符号本身才是边界，空白仅被吸收。
                if last_was_segment_char && pending_explicit.is_none() {
                    boundaries.push((i, Combinator::Descendant));
                    last_was_segment_char = false;
                }
                // 否则跳过连续空白（含显式符号前后的空白，pending_explicit 保留待覆盖）。
            }
            _ if depth == 0 => {
                // 段内普通字符：若此前有 pending 显式符号（符号分隔了两段），在此记录边界
                //（位置 = 当前 i，组合器 = pending 显式符号），随后开启新段。
                if pending_explicit.is_some() {
                    boundaries.push((pending_explicit_idx, pending_explicit.unwrap()));
                    pending_explicit = None;
                }
                last_was_segment_char = true;
            }
            _ => {
                // `()`/`[]` 内部字符：不计边界，但维持段字符状态以便括号闭合后正确处理。
                last_was_segment_char = true;
            }
        }
        i += 1;
    }
    // 丢弃尾部任何 pending（选择器不应以组合器结尾；若如此，下一段为空，调用方 parse 返回 None）。

    // 按 boundaries 切分字符串为段序列，每段附「指向下一段的组合器」。
    // R156：边界 idx = 符号串（含前导空白）起点；段起点 = 从边界向后跳过符号/空白，
    // 用 max 保证单调（连续符号 `a > > b` 等病态形态下边界序可追上段起点——
    // 旧版 slice [seg_start..b_idx] 可 start>end panic；现空段以 "" 占位 →
    // parse_simple_selector 返 None → 整链拒绝（非法选择器语义，不 panic）。
    let mut out = Vec::new();
    let mut seg_start = 0usize;
    for (b_idx, comb) in &boundaries {
        if *b_idx >= len {
            break;
        }
        let end = (*b_idx).max(seg_start);
        out.push((trim_ascii_ws(&s[seg_start..end]), *comb));
        let mut j = *b_idx;
        while j < len {
            match bytes[j] {
                b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'+' | b'~' => j += 1,
                _ => break,
            }
        }
        seg_start = seg_start.max(j);
    }
    out.push((trim_ascii_ws(&s[seg_start..]), Combinator::Descendant));
    out
}

/// 解析 `:nth-child(an+b)` 的 `an+b` 参数 → `(a, b)`。
///
/// 支持：`odd`→(2,1)、`even`→(2,0)、纯整数 `5`→(0,5)、`n`→(1,0)、`2n`→(2,0)、
/// `2n+1`→(2,1)、`-n+3`→(-1,3)、`n+2`→(1,2)。无法解析 → `None`。
pub fn parse_nth(arg: &str) -> Option<Nth> {
    // R162：nth 公式内空白全剥（spec CSS microgrammar 允许 an+b 记号间任意
    // ASCII whitespace——WPT `2n \t\r\n+ \t\r\n4` 形态；trim 只去两端，
    // `+` 与数之间的内部空白致 parse fail → None → 整选择器非法）。
    let s: String = arg
        .chars()
        .filter(|c| !matches!(c, ' ' | '\t' | '\r' | '\n' | '\u{c}'))
        .collect();
    let s = s.as_str();
    match s {
        "odd" => return Some(Nth { a: 2, b: 1 }),
        "even" => return Some(Nth { a: 2, b: 0 }),
        _ => {}
    }
    if let Some(n_pos) = s.find('n') {
        // 形如 [a]n[+/-b]
        let left = s[..n_pos].trim();
        let a: i32 = match left {
            "" | "+" => 1,
            "-" => -1,
            other => other.parse().ok()?,
        };
        let right = s[n_pos + 1..].trim();
        let b: i32 = if right.is_empty() {
            0
        } else {
            // right 形如 "+1"/"-3"/"1"——i32::parse 不接受前导 '+'，规范化处理。
            let r = right.replacen('+', "", 1);
            r.parse().ok()?
        };
        Some(Nth { a, b })
    } else {
        // 纯整数 b
        Some(Nth {
            a: 0,
            b: s.parse().ok()?,
        })
    }
}

/// 解析 `:nth-child(...)` / `:nth-last-child(...)` 参数——支持 Selectors L4 `an+b of S` 语法。
///
/// `arg` 形如 `even`、`2n+1`、`even of .item`、`-n+3 of .a, .b`。`of` 关键字（大小写不敏感，
/// 两侧须有空格——CSS tokenization：`of` 为独立 ident，前后空白分隔）切分 `an+b` 与 `of S`
/// 选择器列表。无 `of` → 纯 [`PseudoClass::NthChild`]/[`PseudoClass::NthLastChild`]；有 `of`
/// → [`PseudoClass::NthChildOf`]/[`PseudoClass::NthLastChildOf`]（`of_selectors` 为 `,` 分隔
/// 的简单选择器字符串列表，延后至 `Document` 求值）。`last` 控制变体方向。
fn parse_nth_or_nth_of(arg: &str, last: bool) -> Option<PseudoClass> {
    // ` of ` 分隔符大小写不敏感查找（CSS tokenization：`of` 为独立 ident，前后须有空格）。
    let lower = arg.to_ascii_lowercase();
    let of_idx = lower.find(" of ");
    let Some(of_idx) = of_idx else {
        // 无 `of` → 纯 nth-*。
        let nth = parse_nth(arg)?;
        return Some(if last {
            PseudoClass::NthLastChild(nth)
        } else {
            PseudoClass::NthChild(nth)
        });
    };
    let nth_part = &arg[..of_idx];
    let of_part = &arg[of_idx + 4..]; // 跳过 " of "
    let nth = parse_nth(nth_part)?;
    // `of S`：逗号分隔简单选择器列表（与 `:is()` 同 parse_simple_selector）。
    let of_selectors: Vec<String> = of_part
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if of_selectors.is_empty() {
        // `of ` 后无选择器（如 `even of`）→ 非法，视为不匹配。
        return None;
    }
    Some(if last {
        PseudoClass::NthLastChildOf(nth, of_selectors)
    } else {
        PseudoClass::NthChildOf(nth, of_selectors)
    })
}

// 解析伪类名（+可选括号参数）→ `PseudoClass`。`name` 为 `:` 之后、`(` 或下一个分隔符之前的部分。
// `args` 为括号内原始字符串（`nth-*` 用），无括号时为 `None`。
// 注：`:disabled`/`:enabled` 的元素级判定（含 `<fieldset disabled>` / `<select disabled>` /
// `<optgroup disabled>` 祖先传播）由 `Document::is_effectively_disabled` 负责（需祖先链
// 上下文），`matches_full` 对二者延后返 true，由 `Document::element_matches_selector` 复评。

/// `:checked`——checkbox/radio（带 `checked` 属性）或 option（带 `selected` 属性）。
/// `type` 属性值按 HTML ASCII 大小写不敏感比较。
fn is_checked(elem: &ElementData) -> bool {
    match elem.local_name() {
        "input" => {
            elem.get_attribute("type")
                .is_some_and(|t| t.eq_ignore_ascii_case("checkbox") || t.eq_ignore_ascii_case("radio"))
                && elem.has_attribute("checked")
        }
        "option" => elem.has_attribute("selected"),
        _ => false,
    }
}

/// input `type` 内容属性归一（HTML §4.10.5.4 type 状态映射表）：小写化后命中已知
/// 状态名原样返回；未知/缺失按 invalid value default 落 `text` 状态
///（JS shim `_zwNormalizeInputType` 同源，Rust 侧静态权威一致）。
pub(crate) fn normalized_input_state(raw: Option<&str>) -> &'static str {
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
    let t = raw.unwrap_or("").trim().to_ascii_lowercase();
    for k in KNOWN {
        if *k == t {
            return k;
        }
    }
    "text"
}

/// `required` 内容属性适用的 input type 状态集（HTML §4.10.5.2.2「applies to」表；
/// hidden/submit/image/reset/button/range/color 不适用——required-optional-hidden
/// 钉面：hidden input 不匹配 `:required` 但仍 `:optional`〔= NOT `:required`〕）。
pub(crate) fn input_required_applies(state: &str) -> bool {
    matches!(
        state,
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

/// `placeholder` 内容属性适用的 input type 状态集（HTML §4.10.5.2.3「applies to」表；
/// checkbox/radio/file/range/color/hidden/submit/image/reset/button 不适用）。
pub(crate) fn input_placeholder_applies(state: &str) -> bool {
    matches!(
        state,
        "text"
            | "search"
            | "url"
            | "tel"
            | "email"
            | "password"
            | "number"
            | "date"
            | "month"
            | "week"
            | "time"
            | "datetime-local"
    )
}

/// `:required`——可约束元素带 `required` 属性且 required 适用该 input type
///（select/textarea 不按 type 门控；HTML §4.10.7.1 selector 定义）。
fn is_required(elem: &ElementData) -> bool {
    match elem.local_name() {
        "input" => {
            elem.has_attribute("required")
                && input_required_applies(normalized_input_state(elem.get_attribute_str("type")))
        }
        "select" | "textarea" => elem.has_attribute("required"),
        _ => false,
    }
}

/// `:optional`——NOT `:required`（`:required` = required 适用 input 带属性 /
/// select·textarea 带 `required`）。required 不适用 input type（hidden 等）恒
/// `:optional`——WPT required-optional-hidden 钉面：hidden+required 仍 `:optional`
///（`:not(:optional)` 不命中，sibling 保持粉底）。
fn is_optional(elem: &ElementData) -> bool {
    match elem.local_name() {
        "input" => {
            !(elem.has_attribute("required")
                && input_required_applies(normalized_input_state(elem.get_attribute_str("type"))))
        }
        "select" | "textarea" => !elem.has_attribute("required"),
        _ => false,
    }
}

/// `:any-link`（CSS Selectors L4 §18）——超链接源锚并集：`<a>`/`<area>`/`<link>` 带 `href`
/// 属性。纯元素 tag+属性求值。`:link` 的超链接窄集见 [`is_hyperlink`]。
fn is_any_link(elem: &ElementData) -> bool {
    matches!(elem.local_name(), "a" | "area" | "link") && elem.has_attribute("href")
}

/// `:link`（CSS Selectors L4 §18）——**超链接**元素：`<a>`/`<area>` 带 `href` 属性。
/// HTML `<link>` 是外部资源链接（external resource link）非超链接，不属 `:link`
///（WPT dom/nodes selectors 套件 "not matching link elements with href attributes"
/// 钉面；Chromium 同此——`link:link` 不命中）。`<link>` 仅归 `:any-link` 并集。
fn is_hyperlink(elem: &ElementData) -> bool {
    matches!(elem.local_name(), "a" | "area") && elem.has_attribute("href")
}

/// `:open` 的判定（CSS Selectors L4 #open-state；HTML §4.11.2 dialog / §4.11.1
/// details——`open` 属性在场即打开态）。
///
/// `pub`：style-system matcher 的 `:open`/`:closed` 求值复用（R3300 DOM/CSS
/// 同源一致性——两通道共享同一 helper，避免判定分叉）。select picker 打开态
///（customizable-select 谱系）无运行时信号，静态近似恒 false（见
/// [`PseudoClass::Open`] 注记）。
pub fn is_open_state_element(elem: &ElementData) -> bool {
    matches!(elem.local_name(), "dialog" | "details") && elem.has_attribute("open")
}

/// `:defined` 的 registry 感知求值表（刀k210，wptfyi-dom）：autonomous 已定义名 +
/// customized built-in `(is 值, localName)` 对。由 engine iframe-doc gCS 通道按
/// 文档关联 registry 注入（`with_defined_tables` 守卫）；主文档静态通道不注入，
/// 空表 = 既有静态近似。
#[derive(Debug, Default, Clone)]
pub struct DefinedTables {
    /// autonomous custom element 定义名（小写）。
    pub auto: Vec<String>,
    /// customized built-in 定义对 `(is 值, extends localName)`（小写）。
    pub custom: Vec<(String, String)>,
}

// TLS 去 Drop 包装：带 dtor 的 thread_local! 每个 Android 上耗一个 pthread_key
//（bionic PTHREAD_KEYS_MAX=128 已耗尽 → std rtabort SIGABRT）；缓存随线程
//（≈进程）生命周期结束由 OS 回收，语义不变。
type TlsMemo<T> = std::mem::ManuallyDrop<Option<T>>;

thread_local! {
    /// 查询线程级 `:defined` registry 表（镜像 [`crate::document::Document` active]
    /// 注入同型：per-document 状态逐查询注入，runner 多 job 并发下 thread_local
    /// 即正确归属）。守卫 Drop 复位——宿主回调 `__zw_iframe_computed_style` 在
    /// compute 边界成对。
    static DEFINED_TABLES: std::cell::RefCell<TlsMemo<DefinedTables>> =
        const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// 查询期注入 `:defined` registry 表，返回 RAII 守卫（Drop 复位为空）。
pub fn with_defined_tables(tables: DefinedTables) -> DefinedTablesGuard {
    DEFINED_TABLES.with(|slot| **slot.borrow_mut() = Some(tables));
    DefinedTablesGuard
}

/// [`with_defined_tables`] 的 RAII 守卫。
pub struct DefinedTablesGuard;

impl Drop for DefinedTablesGuard {
    fn drop(&mut self) {
        DEFINED_TABLES.with(|slot| **slot.borrow_mut() = None);
    }
}

/// `:defined` 状态求值单点（HTML §3.1.3 custom element state + CSS Selectors §10）：
/// 非 HTML 命名空间元素（SVG/MathML 等）不可被 custom 化 → 恒 defined；
/// HTML 命名空间带 `is` 值 → customized built-in 候选，definition 命中（registry 表
/// `(is, localName)` 对）才 defined；autonomous 定义名命中 → defined；否则按
/// [`is_valid_custom_element_name`] 静态近似（合法 CE 名 → 未升级 → 不定义）。
///
/// spec 顺序：custom element state 由「look up a custom element definition」驱动，
/// is 值候选仅对 HTML 命名空间存在（concept-create-element 的 is 值登记门）。
/// 无 registry 表（静态通道）时 is 值元素近似为未升级（definition 不可知）。
///
/// https://html.spec.whatwg.org/multipage/semantics-other.html#selector-defined
/// https://dom.spec.whatwg.org/#concept-create-element
pub fn is_defined_element_state(elem: &ElementData) -> bool {
    const HTML_NS: &str = "http://www.w3.org/1999/xhtml";
    // k210：iframe gCS 瞬时重放窗的 ns 印记还原——R291 M-world 序列化只反射
    // tag/attr 不携带命名空间，SVG/MathML 元素重放后落回 HTML ns；JS 侧以瞬时
    // `data-zw210ns` 属性印记原 ns，仅在 [`DEFINED_TABLES`] 守卫活跃（宿主
    // `__zw_iframe_computed_style` 重放窗）时读取。守卫缺席（活文档）不读页面
    // 可控属性——活元素命名空间由 namespace() 直接判，不受印记影响。
    // FIXME(iframe-gCS): 序列化层原生携带 ns 后移除本印记通道。
    if let Some(ns) = elem.get_attribute("data-zw210ns") {
        let marked_foreign = DEFINED_TABLES.with(|slot| slot.borrow().is_some() && ns != HTML_NS && !ns.is_empty());
        if marked_foreign {
            return true;
        }
    }
    if elem.namespace() != HTML_NS {
        return true;
    }
    let local = elem.local_name();
    if let Some(is_val) = elem.get_attribute("is") {
        return DEFINED_TABLES.with(|slot| {
            slot.borrow()
                .as_ref()
                .is_some_and(|t| t.custom.iter().any(|(name, ln)| name == &is_val && ln == local))
        });
    }
    if DEFINED_TABLES.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|t| t.auto.iter().any(|n| n == local))
    }) {
        return true;
    }
    !is_valid_custom_element_name(local)
}

/// k211 `:state()` 求值的状态印记属性名——JS CustomStateSet 包装面（engine shim
/// part16 `add`/`delete`/`clear` 包装）在成员变化时以 percent-编码、空白分隔的成员
/// 集印入。真平台 states 是 elementInternals 内部状态非内容属性；印记属性是 Rust
/// 求值面（[`PseudoClass::State`] matches_full / style-system matcher / 离线 gCS
/// 文档）唯一可见的数据通道——序列化天然携带、属性变更走标准 mutation 失效面
/// （无独立缓存失效钩）。
/// FIXME(internals): 序列化层原生携带 internals 状态后移除印记通道。
pub const STATE_MARK_ATTR: &str = "data-zw211states";

/// 判定元素 CustomStateSet 是否含 `state`（HTML §custom-state-pseudo-class，k211）。
///
/// 读状态印记属性（[`STATE_MARK_ATTR`]，JS CustomStateSet 包装面写入），percent-解码
/// 逐项比对。`state` 为转义消解后的 ident 原文（解析时 [`parse_css_ident_arg`] 已解）；
/// 比对大小写敏感（判据钉面 `:state(foo)` 不命中 `innerfoo` 族）。印记缺席（无
/// internals 元素 / states 从未触及）→ 不匹配。
///
/// `pub`：style-system matcher 的 CSS 级联求值复用（与 DOM 查询引擎同源单点）。
pub fn is_element_in_state(elem: &ElementData, state: &str) -> bool {
    let Some(mark) = elem.get_attribute(STATE_MARK_ATTR) else {
        return false;
    };
    mark.split_ascii_whitespace()
        .any(|enc| percent_decode_utf8(enc).as_deref() == Some(state))
}

/// percent-解码（UTF-8；`%XX` 十六进制字节对；非法 `%` 序列按字面保留）。
///
/// JS 侧印记用 `encodeURIComponent`（转义除 `A-Za-z0-9-_.!~*'()` 外全部字节——含
/// 空白/引号/括号，空白分隔可靠），此处为其逆运算。
fn percent_decode_utf8(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 3 <= bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            if let Ok(b) = u8::from_str_radix(hex, 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok()
}

/// 解析 `:state()` 实参的 CSS ident 文法（CSS Syntax §4.3.3 ident token 产文法，
/// k211）：返回转义消解后的 ident 值；非单 ident 形 → None。
///
/// 文法要点：首字符 nmstart（`_`/ASCII 字母/≥U+0080）或 `-`（后随不得为 digit——
/// `-16px` 是 dimension 非 ident；`--16px`、`--` 合法 custom-ident 形）或 `\` 转义；
/// 后续 nmchar（nmstart ∪ digit ∪ `-`）；`\` 转义 = 1-6 位 hex（可后随单个空白，
/// CSS Syntax §4.3.10 consume-escaped-code-point）或任意单个其余字符——`\(escaped\ state`
/// → `(escaped state`。未转义空白/`(`/`)`/`=` 等特殊字符、digit 首字符（`16px`
/// dimension 形）、空串均非法（判据 `:state( foo bar)`/`:state(16px)`/`:state()` 钉面）。
fn parse_css_ident_arg(raw: &str) -> Option<String> {
    #[inline]
    fn is_nmstart(c: char) -> bool {
        c == '_' || c.is_ascii_alphabetic() || c >= '\u{80}'
    }
    #[inline]
    fn is_nmchar(c: char) -> bool {
        is_nmstart(c) || c.is_ascii_digit() || c == '-'
    }
    let mut chars = raw.chars().peekable();
    let mut out = String::with_capacity(raw.len());
    // 首字符段：digit 首字符（`16px`）直接非法；`-` 首后随不得 digit；转义形落
    // 下方主循环统一处理。
    match chars.peek().copied() {
        None => return None,
        Some('\\') => {}
        Some('-') => {
            chars.next();
            match chars.peek().copied() {
                None => return None,
                Some(n) if n.is_ascii_digit() => return None,
                _ => out.push('-'),
            }
        }
        Some(c) if is_nmstart(c) => {
            chars.next();
            out.push(c);
        }
        Some(_) => return None,
    }
    while let Some(&c) = chars.peek() {
        if c == '\\' {
            chars.next();
            let nc = chars.next()?;
            if nc.is_ascii_hexdigit() {
                let mut hex = String::new();
                hex.push(nc);
                while hex.len() < 6 && matches!(chars.peek(), Some(&h) if h.is_ascii_hexdigit()) {
                    hex.push(chars.next().unwrap());
                }
                // hex 转义后至多单个空白被消费（CSS Syntax §4.3.10）。
                if matches!(chars.peek(), Some(&w) if matches!(w, ' ' | '\t' | '\n' | '\r' | '\u{C}')) {
                    chars.next();
                }
                let cp = u32::from_str_radix(&hex, 16).ok()?;
                if cp == 0 || (0xD800..=0xDFFF).contains(&cp) {
                    out.push('\u{FFFD}');
                } else {
                    out.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
                }
            } else {
                out.push(nc);
            }
        } else if is_nmchar(c) {
            chars.next();
            out.push(c);
        } else {
            return None;
        }
    }
    Some(out)
}

/// 判定 tag 名是否为**合法 custom element 名**（HTML spec PotentialCustomElementName，
/// https://html.spec.whatwg.org/multipage/custom-elements.html#prod-potentialcustomelementname）。
///
/// 用于 `:defined` 静态近似：合法 CE 名（首字符小写 ASCII 字母、含 ASCII 连字符、仅小写字母/数字/`-`/`.`）
/// 在 dom crate parse 时视为未升级 custom element；非合法名（原生 HTML 元素、含大写或无连字符）视为已定义。
///
/// 镜像 engine `dom_bindings/custom_elements.rs` R3271 fast-path 的连字符启发式，并补精确字符集校验
/// （排除含大写的 tag——HTML 解析器已小写化，故含大写者非 HTML 元素，按 SVG/MathML/未知处理为 defined）。
/// spec 保留名 8 个（`annotation-xml`/`color-profile`/`font-face` 族 5 名/`missing-glyph`）显式
/// 排除——其中 font-face 五名含连字符且全 PCEN_Char，纯字符集校验无法自然排除，须按
/// PotentialCustomElementName 产文法的保留名排除面单列（k117i 修正；此前 `font-face` 连字符
/// 于 index 4 误判合法 CE 名 → `:defined` 不匹配 → pseudo-class-defined font-face 族全红）。
///
/// `pub`：style-system matcher 的 `:defined` 求值复用（R3299 DOM/CSS 同源一致性）。
pub fn is_valid_custom_element_name(tag: &str) -> bool {
    // 刀117i：spec 保留名排除（PotentialCustomElementName 产文法显式排除面）。
    // https://html.spec.whatwg.org/multipage/custom-elements.html#valid-custom-element-name
    if matches!(
        tag,
        "annotation-xml"
            | "color-profile"
            | "font-face"
            | "font-face-src"
            | "font-face-uri"
            | "font-face-format"
            | "font-face-name"
            | "missing-glyph"
    ) {
        return false;
    }
    // PCEN_Char 集合（ASCII 子集）：小写字母 a-z、数字 0-9、连字符 `-`、句点 `.`。
    // 不含大写（HTML tag 已小写化；含大写 → 非本集 → 非合法 CE 名）。
    fn is_pcen_char(c: char) -> bool {
        matches!(c, 'a'..='z' | '0'..='9' | '-' | '.')
    }
    let mut chars = tag.chars();
    // 首字符须为小写 ASCII 字母（spec: CustomElementProductionStartChar = lower-case ASCII letter）。
    let Some(first) = chars.next() else {
        return false; // 空串非合法名。
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    // 须含至少一个连字符（CE 名核心要求；`div`/`svg`/`a` 等无连字符 → 非合法 CE 名）。
    // 其余字符须属 PCEN_Char 集。
    let rest = chars.as_str();
    rest.contains('-') && rest.chars().all(is_pcen_char)
}

// `:read-write`/`:read-only` 含 disabled 态判定（含 `<fieldset disabled>` 祖先传播），
// 须 Document 上下文，由 `Document::is_effectively_read_write` 负责。

/// 属性选择器运算符（CSS3 属性选择器全部 6 种）。
#[derive(Clone, Copy)]
enum AttrOp {
    /// `[attr~=value]`
    Includes,
    /// `[attr=value]`
    Exact,
    /// `[attr^=value]`
    Prefix,
    /// `[attr$=value]`
    Suffix,
    /// `[attr*=value]`
    Substring,
    /// `[attr|=value]`
    DashMatch,
}

/// 解析属性选择器运算符。`content` 为 `[` 与 `]` 之间的内容（如 `href^="https"`）。
/// 返回 `(运算符, 属性名, 值原始串)`；仅存在（`[attr]`，无运算符）返回 `None`。
///
/// 两字符运算符（`~=` `^=` `$=` `*=` `|=`）先于单字符 `=` 检测——属性名不含这些字符，
/// 且 CSS 语法恒为 `name op value`，故 `find` 命中的首个运算符即真运算符（值内相同字符
/// 序列位于运算符之后，不会被先命中）。值内引号由 [`strip_attr_quotes`] 处理。
/// 刀k402（wptfyi-dom）：attr 名段命名 ns 前缀判定——首个非运算符 `|`（其后非
/// `=`）之前有非 `*` 非空前缀即未声明前缀（spec selectors-4 §attribute
/// selectors：前缀须 @namespace 声明，本引擎无声明机制 → `[xml|lang]` /
/// `[cp|href]` 非法；`*|name` 任意 ns 与 `|name` 显式空 ns 保留，`[a|=v]`
/// DashMatch 运算符不受扰）。parse 层拒（返 None）使 match 面结果不变（仍零
/// 命中）而 validity 面变 invalid——XML face gate 抛 SyntaxError，主 face R156
/// 门同 spec 语义；`:is()` forgiving list 自然丢弃非法条目（WPT
/// "does not throw on specified namespace attribute selector if forgiven"）。
/// https://www.w3.org/TR/selectors-4/#attr-ns-prefix
fn attr_name_has_named_prefix(seg: &str) -> bool {
    let b = seg.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'|' && b.get(i + 1) != Some(&b'=') {
            let pre = seg[..i].trim();
            return !pre.is_empty() && pre != "*";
        }
        i += 1;
    }
    false
}

/// 刀k38395：属性段运算符检测——**引号感知**左→右扫描：字符串 token 内的
/// `=`/`~=`/`|=` 不构成运算符（css-syntax §4 string token 边界），`[title="a=b"]`
/// 的运算符 `=` 在引号外层正确切出 name/value；旧 `str::find` 裸扫引号内
/// `=` → name 残留 `title="a` junk。两字符运算符（~= ^= $= *= |=）在扫描序上
/// 先于同位单 `=`（`[a~=b]` 的 `=` 不再二次命中）。返回 None = 无运算符
///（`[attr]` 存在形）。
fn parse_attr_operator(content: &str) -> Option<(AttrOp, &str, &str)> {
    let bytes = content.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'\'' => {
                // 跳过字符串 token（`\x` 转义对同吃；引号不成对消费到串尾）
                let quote = bytes[i];
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        i += 2;
                    } else {
                        let c = bytes[i];
                        i += 1;
                        if c == quote {
                            break;
                        }
                    }
                }
            }
            b'~' | b'^' | b'$' | b'*' | b'|' if bytes.get(i + 1) == Some(&b'=') => {
                let op = match bytes[i] {
                    b'~' => AttrOp::Includes,
                    b'^' => AttrOp::Prefix,
                    b'$' => AttrOp::Suffix,
                    b'*' => AttrOp::Substring,
                    _ => AttrOp::DashMatch,
                };
                return Some((op, &content[..i], &content[i + 2..]));
            }
            b'=' => return Some((AttrOp::Exact, &content[..i], &content[i + 1..])),
            _ => i += 1,
        }
    }
    None
}

/// R157（js-dom M4）：CSS 字符串/标识符**规范转义反解**（CSS Syntax §4.3.2
/// "consume an escaped code point"）：`\` + 1–6 个十六进制数字 + 可选单个空白
/// = 码点（`\e9`→`é`、`\0000e9 `→`é`）；`\` + 非十六进制字符 = 字面字符
///（`\.`→`.`）。无效十六进制 → U+FFFD。供属性值反解（WPT Element-matches /
/// ParentNode-querySelector 的 `[data-attr-value="\e9"]` 簇——旧版无反解，
/// 转义值按原串比对全 miss）。
pub(crate) fn unescape_css_string(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        // \ + 十六进制序列（最多 6 位）
        let mut hex = String::new();
        while hex.len() < 6 {
            match chars.peek() {
                Some(&c) if c.is_ascii_hexdigit() => {
                    hex.push(c);
                    chars.next();
                }
                _ => break,
            }
        }
        if !hex.is_empty() {
            let cp = u32::from_str_radix(&hex, 16).unwrap_or(0xFFFD);
            out.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
            // 可选单个消费空白（码点转义终结符——`\e9 x` 的空格被吃掉，`\e9  x` 留一个）
            if matches!(
                chars.peek(),
                Some(' ') | Some('\t') | Some('\n') | Some('\r') | Some('\u{c}')
            ) {
                chars.next();
            }
        } else if let Some(&c) = chars.peek() {
            // \ + 非十六进制字符 = 字面字符（\n 不换行——CSS 转义的 n 是字面 'n'）
            out.push(c);
            chars.next();
        }
        // 行尾裸 \ 由 CSS 字符串层处理（选择器值内不出现），此处忽略
    }
    out
}

/// 去除属性值两端一对匹配引号（`"` 或 `'`）。无引号或不成对则原样返回。
/// 让 `[attr="value"]` / `[attr^='https']` 的带引号形式与裸 `[attr=value]` 等价。
fn strip_attr_quotes(s: &str) -> String {
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && (bytes[0] == b'"' || bytes[0] == b'\'') && bytes[0] == bytes[s.len() - 1] {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

/// R200（js-dom M4）：剥离属性选择器值的**大小写标志**（CSS Selectors L4
/// §attribute-selectors）：`[attr=value i]` 的值后单个 `i`/`I`（不敏感）或
/// `s`/`S`（显式敏感——HTML 文档属性比较本就大小写敏感，恒等）。返回
/// `(净 value, ci)`；无标志 `(原值, false)`。值本体为裸 `i`/`s`（如 `[attr=i]`）
/// **不是标志**——单 token 值不判 flag（`[lang~= i]` 空值 + flag 形经
/// `[a=i]` 单 token 同判非 flag，值本体 "i"）。
/// 刀k38395：判据由字符串级启发（尾字符 i/I/s/S 剥离）升级为 token 基文法
///（[`crate::query_attr`]）——空白分隔（`bar i`）、引号紧邻（`'bar'i`）、
/// 转义解码（`\i`/`\69`/`\49`/`\s`/`\73`/`\53`）同判；junk 尾段（`ii`、`1`、
/// `'i'`、`İ`/`ı` 非 ASCII 折叠、`i\0`→FFFD 解码）不误判为 flag。
fn strip_attr_case_flag(value: &str) -> (String, bool) {
    match crate::query_attr::attr_flag_strip(value) {
        Some((head, ci)) => (head, ci),
        None => (value.to_string(), false),
    }
}

/// k132 selector-validity 刀：伪类实参判定模式——
/// - **Query**（querySelector/insertRule 文法）：`:is()`/`:where()` 按**宽容**
///   语义（css-selectors-4 §forgiving：实参解析失败项丢弃，全弃/空实参仍合法）；
/// - **Supports**（`CSS.supports('selector(…)')`，css-conditional-3
///   §supports-general）：实参按**非宽容**递归判定，任一非法即整选择器非法。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ValidMode {
    Query,
    Supports,
}

/// k132 selector-validity 刀：影子伪元素（`::part()`/`::slotted()`）后缀文法
/// 状态机（css-shadow-1 §part/§slotted-pseudo）。复合选择器内影子伪元素之后
/// 的成分按状态收紧：
/// - [`ShadowSuffix::Free`]——无影子伪元素（域外成分文法不变，零回归面）；
/// - [`ShadowSuffix::AfterPart`]——`::part()` 后：结构伪类/@page 伪类/树语境
///   伪类拒，其余伪类与 tree-abiding 伪元素表开放；
/// - [`ShadowSuffix::AfterSlotted`]——`::slotted()` 后：Query 模式仅宽容
///   `:is()`/`:where()`，伪元素仅 tree-abiding 表 + `::picker()` 函数形；
/// - [`ShadowSuffix::Sealed`]——后缀伪元素之后（含 `::part`/`::slotted` 链）
///   复合选择器内一律非法。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ShadowSuffix {
    Free,
    AfterPart,
    AfterSlotted,
    /// `::view-transition`（裸无参）：后缀复合成分一律非法。
    AfterViewTransition,
    /// `::view-transition-group(...)` 等函数形：仅可跟一个 `:only-child`。
    AfterViewTransitionFn,
    Sealed,
}

/// `::part()` 后禁用伪类名表（css-shadow-1 §part：@page 伪类 + 结构伪类 +
/// 树语境伪类；`:has()` 树结构判定、`:scope` 树语境同拒）。
const FORBIDDEN_AFTER_PART: &[&str] = &[
    // @page 伪类（css-page-3 §at-page-rules——伪元素后缀域不可用）
    "left",
    "right",
    "first",
    // 结构伪类（css-selectors-4 §structural-pseudos——文档树结构语义）
    "empty",
    "first-child",
    "first-of-type",
    "last-child",
    "last-of-type",
    "nth-child",
    "nth-last-child",
    "nth-last-of-type",
    "nth-of-type",
    "only-child",
    "only-of-type",
    // 树语境伪类（css-shadow-1 §part + css-selectors-4 §relational）
    "host",
    "host-context",
    "has",
    "scope",
];

/// `::part()` 后放行伪元素表（css-shadow-1 §part：tree-abiding + page 列表，
/// 含 `::highlight()`/`::view-transition-*()` 函数形）。
const PSEUDO_ELEMENTS_AFTER_PART: &[&str] = &[
    "after",
    "backdrop",
    "before",
    "cue",
    "details-content",
    "file-selector-button",
    "first-letter",
    "first-line",
    "grammar-error",
    "highlight",
    "marker",
    "placeholder",
    "search-text",
    "selection",
    "spelling-error",
    "target-text",
    "view-transition",
    "view-transition-group",
    "view-transition-image-pair",
    "view-transition-new",
    "view-transition-old",
];

/// `::slotted()` 后放行伪元素表（css-shadow-1 §slotted-pseudo：tree-abiding
/// 伪元素；`::picker()` 函数形单列——须带闭合非空实参）。
const PSEUDO_ELEMENTS_AFTER_SLOTTED: &[&str] = &[
    "before",
    "after",
    "marker",
    "placeholder",
    "file-selector-button",
    "details-content",
    "picker-icon",
    "scroll-marker",
    "scroll-marker-group",
    "scroll-button",
];

/// 宽容选择器列表实参（css-selectors-4 §forgiving）：拆顶层逗号逐项解析，
/// 失败项丢弃——全弃/空串得空列表（调用方接受空列表＝合法零匹配）。
fn forgiving_selector_list(a: &str, mode: ValidMode, suffix: ShadowSuffix) -> Vec<SimpleSelector> {
    match split_top_level_selector_list(a) {
        Some(parts) => parts
            .iter()
            .filter_map(|p| parse_simple_selector_ctx(trim_ascii_ws(p), mode, suffix).map(|(s, _)| s))
            .collect(),
        None => parse_simple_selector_ctx(trim_ascii_ws(a), mode, suffix)
            .map(|(s, _)| vec![s])
            .unwrap_or_default(),
    }
}

/// 非宽容选择器列表实参（css-conditional-3 §supports-general）：任一项非法
/// 即整体非法；无顶层逗号按单段；空实参（空列表）非法。
fn strict_selector_list(a: &str, mode: ValidMode, suffix: ShadowSuffix) -> Option<Vec<SimpleSelector>> {
    match split_top_level_selector_list(a) {
        Some(parts) => {
            let mut list = Vec::with_capacity(parts.len());
            for p in parts {
                list.push(parse_simple_selector_ctx(trim_ascii_ws(p), mode, suffix)?.0);
            }
            if list.is_empty() { None } else { Some(list) }
        }
        None => Some(vec![parse_simple_selector_ctx(trim_ascii_ws(a), mode, suffix)?.0]),
    }
}

/// 深度感知括号配对（k132）：`s` 首字符须为 `(`，返回与其配对的 `)` 的
/// 相对偏移；未闭合返 `None`。嵌套实参形（`::slotted(:not(.a))`——内层伪类
/// 括号）不再被首闭括号截断。无引号感知（FIXME 同 parse 点注记）。
fn find_matching_paren(s: &str) -> Option<usize> {
    debug_assert!(s.starts_with('('));
    let mut depth = 0i32;
    for (i, b) in s.bytes().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// k564 css-view-transitions-1/2 §view-transition-pseudo-elements：
/// `<pt-name-selector>` 参数文法——`*` 或 `<custom-ident>`（排除 CSS-wide/
/// default），可跟零或多个 `.class` 类后缀（`*.class`/`\\*.class`/
/// `foo.bar.baz` 合法；空白/逗号/组合器/`*.*`/空参非法）。
fn vt_parse_ident(s: &str, i: &mut usize) -> Option<String> {
    let bytes = s.as_bytes();
    if *i >= bytes.len() {
        return None;
    }
    let first = bytes[*i];
    let start_ok = first == b'-' || first == b'_' || first == b'\\' || first.is_ascii_alphabetic() || first >= 0x80;
    if !start_ok {
        return None;
    }
    let start = *i;
    let mut out = String::new();
    while *i < bytes.len() {
        let b = bytes[*i];
        if b == b'\\' {
            if *i + 1 >= bytes.len() {
                return None;
            }
            out.push(bytes[*i + 1] as char);
            *i += 2;
            continue;
        }
        if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b >= 0x80 {
            out.push(b as char);
            *i += 1;
            continue;
        }
        break;
    }
    if *i == start { None } else { Some(out) }
}

fn valid_view_transition_arg(arg: &str) -> bool {
    if arg.is_empty() || arg.chars().any(char::is_whitespace) {
        return false;
    }
    let bytes = arg.as_bytes();
    let mut i = 0usize;
    if bytes[0] == b'*' {
        i = 1;
    } else {
        let Some(id) = vt_parse_ident(arg, &mut i) else {
            return false;
        };
        let low = id.to_ascii_lowercase();
        if matches!(
            low.as_str(),
            "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "revert-rule" | "default"
        ) {
            return false;
        }
    }
    while i < bytes.len() {
        if bytes[i] != b'.' {
            return false;
        }
        i += 1;
        if vt_parse_ident(arg, &mut i).is_none() {
            return false;
        }
    }
    true
}

/// k132：`::` 伪元素名按后缀状态分派（状态机核心）。返回升级后的
/// [`ShadowSuffix`]；伪元素身份统一以 [`PseudoClass::PseudoElement`] 记账
///（匹配恒 false——本刀只管**文法**判定，不引入匹配语义）。
fn parse_shadow_pseudo_element_ctx(
    result: &mut SimpleSelector,
    name_lc: &str,
    name: &str,
    args: Option<&str>,
    closed: bool,
    mode: ValidMode,
    suffix: ShadowSuffix,
) -> Option<ShadowSuffix> {
    match suffix {
        ShadowSuffix::Free => match name_lc {
            // ::part(<ident-list>)——闭合非空实参（css-shadow-1 §part：裸形/
            // 空实参非法；实参为空白分隔 ident 表——逗号/括号/属性符等形状拒）。
            "part" => {
                let a = args?;
                if !closed {
                    return None;
                }
                let a = trim_ascii_ws(a);
                if a.is_empty()
                    || a.bytes()
                        .any(|b| matches!(b, b'(' | b')' | b'[' | b']' | b'{' | b'}' | b',' | b'>'))
                {
                    return None;
                }
                result.pseudos.push(PseudoClass::PseudoElement);
                Some(ShadowSuffix::AfterPart)
            }
            // ::slotted(<compound>)——裸形/空实参非法；实参须单复合选择器
            //（组合器链拒，css-shadow-1 §slotted-pseudo）；未闭合实参保留
            // R159 宽容（合法零匹配，状态不升级）。
            "slotted" => {
                let a = args?;
                if !closed {
                    result.pseudos.push(PseudoClass::PseudoElement);
                    return Some(ShadowSuffix::Free);
                }
                let a = trim_ascii_ws(a);
                if a.is_empty() || tokenize_combinators(a).len() > 1 {
                    return None;
                }
                parse_simple_selector_ctx(a, mode, ShadowSuffix::Free)?;
                result.pseudos.push(PseudoClass::PseudoElement);
                Some(ShadowSuffix::AfterSlotted)
            }
            // ::view-transition（裸：无参；后缀只允许函数形对应规则）
            "view-transition" => {
                if args.is_some() {
                    return None;
                }
                result.pseudos.push(PseudoClass::PseudoElement);
                Some(ShadowSuffix::AfterViewTransition)
            }
            // ::view-transition-group/image-pair/old/new(<pt-name-selector>)
            "view-transition-group" | "view-transition-image-pair" | "view-transition-old" | "view-transition-new" => {
                let a = args?;
                if !closed || !valid_view_transition_arg(trim_ascii_ws(a)) {
                    return None;
                }
                result.pseudos.push(PseudoClass::PseudoElement);
                Some(ShadowSuffix::AfterViewTransitionFn)
            }
            // 域外伪元素名——老路径（parse_pseudo 表；实名大小写敏感性原样
            // 保留，零回归面），状态不升级。
            _ => {
                result.pseudos.push(parse_pseudo(name, args)?);
                Some(ShadowSuffix::Free)
            }
        },
        ShadowSuffix::AfterPart => {
            if PSEUDO_ELEMENTS_AFTER_PART.contains(&name_lc) {
                // 函数形（::highlight()/::view-transition-*()）须带闭合非空实参
                if args.is_some() && (!closed || trim_ascii_ws(args.unwrap()).is_empty()) {
                    return None;
                }
                result.pseudos.push(PseudoClass::PseudoElement);
                Some(ShadowSuffix::Sealed)
            } else {
                None // ::part 链 / 未知名伪元素（css-shadow-1 §part）
            }
        }
        ShadowSuffix::AfterSlotted => {
            if PSEUDO_ELEMENTS_AFTER_SLOTTED.contains(&name_lc) {
                result.pseudos.push(PseudoClass::PseudoElement);
                Some(ShadowSuffix::Sealed)
            } else if name_lc == "picker" {
                // ::picker(<compound-list>)——裸形/空实参非法（css-shadow-1
                // §slotted-pseudo；判据页 `::slotted(*)::picker` 非法）
                let a = args?;
                if !closed || trim_ascii_ws(a).is_empty() {
                    return None;
                }
                result.pseudos.push(PseudoClass::PseudoElement);
                Some(ShadowSuffix::Sealed)
            } else {
                None // first-line/first-letter/selection/::slotted 链等
            }
        }
        ShadowSuffix::Sealed => None, // 后缀伪元素后再接伪元素一律非法
        ShadowSuffix::AfterViewTransition | ShadowSuffix::AfterViewTransitionFn => None,
    }
}

/// k132：单冒号伪类按后缀状态分派（状态机伪类半面）。
fn parse_pseudo_class_ctx(
    name: &str,
    name_lc: &str,
    args: Option<&str>,
    mode: ValidMode,
    suffix: ShadowSuffix,
) -> Option<PseudoClass> {
    match suffix {
        ShadowSuffix::Free => {
            // :host / :host-context(<compound>)——css-shadow-1 §host：宿主态
            // 匹配文法（空实参/组合器实参/列表实参非法），解析恒不匹配
            //（本引擎无 shadow 匹配域）。实参可选性分野：`:host` 裸形合法、
            // `:host-context` 裸形**非法**（css-shadow-1 §host-context 闭括号
            // 必带——WPT host-context-parsing invalid 臂 driving）。
            if name_lc == "host" || name_lc == "host-context" {
                if name_lc == "host-context" && args.is_none() {
                    return None;
                }
                let arg = match args {
                    None => None,
                    Some(a) => {
                        let a = trim_ascii_ws(a);
                        if a.is_empty()
                            || tokenize_combinators(a).len() > 1
                            || split_top_level_selector_list(a).is_some()
                        {
                            return None;
                        }
                        // :host() 实参 <compound-selector-list>（css-shadow-1 §host）
                        // 仅 compound——实参伪类含 complex 延后形（NotComplex/
                        // IsComplex，k38360 起可解析）即非法（WPT parse-not
                        // `:host(:not(.a .b))` invalid 臂；组合器只许藏在函数实参
                        // 内不改变宿主实参的 compound 约束）。
                        let parsed = parse_simple_selector_ctx(a, mode, ShadowSuffix::Free)?.0;
                        if parsed
                            .pseudos
                            .iter()
                            .any(|p| matches!(p, PseudoClass::NotComplex(_) | PseudoClass::IsComplex(_)))
                        {
                            return None;
                        }
                        Some(Box::new(parsed))
                    }
                };
                Some(if name_lc == "host" {
                    PseudoClass::Host(arg)
                } else {
                    PseudoClass::HostContext(arg)
                })
            } else if name_lc == "has-slotted" {
                // :has-slotted（css-scoping-1 has-slotted，csswg-drafts #10586
                // tentative）——bare 形合法（ASCII 大小写不敏感）；函数形
                // `:has-slotted(<compound>)` query 域暂不识别（ shipped 引擎
                // 默认态，走未知函数伪类拒臂）。求值延后至 Document 分配表。
                if args.is_some() {
                    return None;
                }
                Some(PseudoClass::HasSlotted)
            } else {
                // 老路径（实名大小写敏感性原样保留——零回归面）。
                parse_pseudo(name, args)
            }
        }
        ShadowSuffix::AfterPart => {
            if name_lc == "not" {
                // :not 实参恒严格（css-selectors-4 §negation 非宽容伪类；
                // 内层按 AfterPart 同域约束递归）。
                let a = args?;
                let parts = split_top_level_selector_list(a).unwrap_or_else(|| vec![a]);
                let mut list = Vec::with_capacity(parts.len());
                for part in parts {
                    let part = trim_ascii_ws(part);
                    if tokenize_combinators(part).len() > 1 {
                        return None;
                    }
                    list.push(parse_simple_selector_ctx(part, mode, ShadowSuffix::AfterPart)?.0);
                }
                Some(PseudoClass::Not(list))
            } else if name_lc == "is" || name_lc == "where" {
                let a = args?;
                match mode {
                    // Query：宽容实参（css-selectors-4 §forgiving）
                    ValidMode::Query => Some(PseudoClass::Is(forgiving_selector_list(
                        a,
                        mode,
                        ShadowSuffix::AfterPart,
                    ))),
                    // Supports：非宽容递归（css-conditional-3 §supports-general）
                    ValidMode::Supports => {
                        Some(PseudoClass::Is(strict_selector_list(a, mode, ShadowSuffix::AfterPart)?))
                    }
                }
            } else if FORBIDDEN_AFTER_PART.contains(&name_lc) {
                None
            } else {
                // 其余伪类按 parse_pseudo 表收；表外开放放行（css-shadow-1
                // §part：:autofill/:future/:past/:paused/:playing/:state() 等
                // 宽纳面——原文形记账，匹配恒 false）。
                parse_pseudo(name_lc, args).or_else(|| {
                    Some(PseudoClass::Other(match args {
                        Some(a) => format!("{name_lc}({a})"),
                        None => name_lc.to_string(),
                    }))
                })
            }
        }
        ShadowSuffix::AfterSlotted => {
            // ::slotted 后缀域仅宽容 :is()/:where()（Query）——其余伪类全拒
            //（css-shadow-1 §slotted-pseudo：复合实参后不得再接伪类）。
            if mode == ValidMode::Query && (name_lc == "is" || name_lc == "where") {
                let a = args?;
                Some(PseudoClass::Is(forgiving_selector_list(
                    a,
                    mode,
                    ShadowSuffix::AfterSlotted,
                )))
            } else {
                None
            }
        }
        ShadowSuffix::Sealed => None,
        ShadowSuffix::AfterViewTransition => None,
        ShadowSuffix::AfterViewTransitionFn => {
            if name_lc == "only-child" && args.is_none() {
                Some(PseudoClass::OnlyChild)
            } else {
                None
            }
        }
    }
}

fn parse_pseudo(name: &str, args: Option<&str>) -> Option<PseudoClass> {
    match name {
        "nth-child" => parse_nth_or_nth_of(args?, false),
        "nth-of-type" => Some(PseudoClass::NthOfType(parse_nth(args?)?)),
        "nth-last-child" => parse_nth_or_nth_of(args?, true),
        "nth-last-of-type" => Some(PseudoClass::NthLastOfType(parse_nth(args?)?)),
        "first-child" => Some(PseudoClass::FirstChild),
        "last-child" => Some(PseudoClass::LastChild),
        "only-child" => Some(PseudoClass::OnlyChild),
        "first-of-type" => Some(PseudoClass::FirstOfType),
        "last-of-type" => Some(PseudoClass::LastOfType),
        "only-of-type" => Some(PseudoClass::OnlyOfType),
        "root" => Some(PseudoClass::Root),
        // R159：伪元素族——合法解析 + 恒不匹配（matches 侧 false；WPT
        // `#pseudo-element:before` expect [] 不抛）。`::slotted(foo`（未闭合括号）
        // `::slotted(foo`（未闭合括号）同为合法形态——args 原样吞（匹配恒 false
        // 无需解析）。
        "before" | "after" | "first-line" | "first-letter" | "slotted" | "selection" | "marker" | "placeholder"
        | "backdrop" => Some(PseudoClass::PseudoElement),
        "empty" => Some(PseudoClass::Empty),
        // :not(<selector-list>)——Selectors L4 §4.3 <negation>
        //（https://www.w3.org/TR/selectors-4/#negation）：实参按顶层逗号拆
        // selector list（复用转义对/`(`/`[` 深度感知拆分器），**任一内层命中即
        // 否决**，全不命中才通过。修前按单复合宽松解析——类名段分隔集不含逗号，
        // `.x,.missing` 吞成单类名 `x,missing` → 内层恒不匹配 → 否定失效全通过
        //（T56/P28 RC-1 根因）。
        "not" => {
            let a = args?;
            if a.to_ascii_lowercase().contains("::view-transition") {
                return None;
            }
            let parts = split_top_level_selector_list(a).unwrap_or_else(|| vec![a]);
            // complex 实参路由（k38360，Selectors L4 §4.3 <negation> 实参允许
            // complex selector，FIXME 撤销）：任一实参含顶层组合器（tokenize 多段；
            // 深度感知，`[title="a b"]` 引号/括号内空白不算）即整列表走 NotComplex
            // 原串延后形。strict 语义与旧 simple 路径一致：非法段整选择器拒收。
            if parts.iter().any(|p| tokenize_combinators(trim_ascii_ws(p)).len() > 1) {
                let list: Vec<String> = parts
                    .iter()
                    .map(|p| trim_ascii_ws(p))
                    .map(|p| parse_selector_chain(p).map(|_| p.to_string()))
                    .collect::<Option<Vec<_>>>()?;
                return Some(PseudoClass::NotComplex(list));
            }
            let mut list = Vec::with_capacity(parts.len());
            for part in parts {
                let part = trim_ascii_ws(part);
                list.push(parse_simple_selector(part)?);
            }
            // parts 恒非空（无顶层逗号落单段、空段经上方 `?` 早退），list 同。
            Some(PseudoClass::Not(list))
        }
        // :is()/:where()——选择器列表（按 `,` 拆为多个 SimpleSelector，任一匹配）。
        // `:where` 语义同 `:is`（区别仅特异性，本引擎无特异性概念）。
        "is" | "where" => {
            let a = args?;
            // complex 实参路由（k38360，Selectors L4 §4.1）：任一实参含组合器即整
            // 列表走 IsComplex 延后形（paren-aware 拆分）；forgiving 语义——非法
            // 实参丢弃，全非法（列表空）＝合法零匹配（csswg-drafts #413 决议，
            // 与 k402 selector_is_valid_dom_strict「实参不校验、全非法合法零匹配」
            // 同语义；WPT forgiving-selector-list `:is(:unknown-pseudo(…) .b)`
            // assert_false＋querySelector null 钉面）。
            let parts = split_top_level_selector_list(a).unwrap_or_else(|| vec![a]);
            if parts.iter().any(|p| tokenize_combinators(trim_ascii_ws(p)).len() > 1) {
                let list: Vec<String> = parts
                    .iter()
                    .map(|p| trim_ascii_ws(p))
                    .filter(|p| parse_selector_chain(p).is_some())
                    .map(|p| p.to_string())
                    .collect();
                return Some(PseudoClass::IsComplex(list));
            }
            let list: Vec<SimpleSelector> = a.split(',').filter_map(|s| parse_simple_selector(s.trim())).collect();
            if list.is_empty() {
                None
            } else {
                Some(PseudoClass::Is(list))
            }
        }
        // :has(inner) / :has(> inner)——关系伪类。`> ` 前缀 = 直接子作用域，否则后代作用域。
        // inner 为选择器字符串（含组合器），由 Document 子树求值（paren-aware 切分已就绪）。
        "has" => {
            let a = args?;
            if a.to_ascii_lowercase().contains("::view-transition") {
                return None;
            }
            let t = a.trim();
            let (child_scope, inner) = if let Some(rest) = t.strip_prefix('>') {
                (true, rest.trim().to_string())
            } else {
                (false, t.to_string())
            };
            if inner.is_empty() {
                None
            } else {
                Some(PseudoClass::Has { inner, child_scope })
            }
        }
        // 表单状态伪类（无参，纯元素属性求值）。与 style-system CSS 匹配同源。
        "checked" => Some(PseudoClass::Checked),
        "disabled" => Some(PseudoClass::Disabled),
        "enabled" => Some(PseudoClass::Enabled),
        "required" => Some(PseudoClass::Required),
        "optional" => Some(PseudoClass::Optional),
        // `:autofill`/`:-webkit-autofill`（HTML §4.10.7.1 + WebKit 别名）——识别为
        // 合法伪类（autofill.html test_valid_selector 两断言面；-webkit- 前缀按
        // CSS 名单同款直收）。静态永不匹配（[`PseudoClass::Autofill`] 注记）。
        "autofill" | "-webkit-autofill" => Some(PseudoClass::Autofill),
        "read-write" => Some(PseudoClass::ReadWrite),
        "read-only" => Some(PseudoClass::ReadOnly),
        "placeholder-shown" => Some(PseudoClass::PlaceholderShown),
        "indeterminate" => Some(PseudoClass::Indeterminate),
        "default" => Some(PseudoClass::Default),
        // 超链接伪类（CSS Selectors L4 §18）：`:any-link` = a/area/link[href] 并集，
        // `:link` 收窄为超链接（a/area[href]，排除 `<link>` 外部资源链接——WPT
        // "not matching link elements with href attributes" 钉面），静态等价（全当
        // 未访问，隐私安全）；`:visited` 永不匹配（样式表外恒 false，防历史探测）。
        "any-link" => Some(PseudoClass::AnyLink),
        "link" => Some(PseudoClass::Link),
        "visited" => Some(PseudoClass::Visited),
        // `:scope`——文档样式表等价 `:root`，延后至 Document 复评。
        "scope" => Some(PseudoClass::Scope),
        // `:target`——当前文档 URL fragment 指向的唯一元素，延后至 Document 复评。
        "target" => Some(PseudoClass::Target),
        // 约束校验伪类（HTML §4.10.20，无参）：候选校验元素的约束状态，延后至 Document 复评。
        "valid" => Some(PseudoClass::Valid),
        "invalid" => Some(PseudoClass::Invalid),
        "in-range" => Some(PseudoClass::InRange),
        "out-of-range" => Some(PseudoClass::OutOfRange),
        // `:lang(ranges)`——逗号分隔 BCP 47 语言范围列表（如 `en, fr`/`*-CA`），延后至 Document 复评。
        "lang" => {
            let a = args?;
            let list: Vec<String> = a
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if list.is_empty() {
                None
            } else {
                Some(PseudoClass::Lang(list))
            }
        }
        // `:dir(ltr|rtl)`——方向性，参数归一化小写；非 ltr/rtl 延后求值时自然不匹配。
        "dir" => Some(PseudoClass::Dir(args.unwrap_or("").trim().to_ascii_lowercase())),
        // `:defined`——HTML §3.1.3 元素已定义（内置或已升级 custom element）。无参，纯元素 tag 名求值
        //（matches_full 内经 [`is_valid_custom_element_name`] 静态近似：合法 CE 名 → 未升级 → 不匹配）。
        "defined" => Some(PseudoClass::Defined),
        // `:state(<ident>)`——HTML §custom-state-pseudo-class（k211）。实参文法 = 单个
        // CSS ident token（可 `--` 开头、可含 `\` 转义——`\(escaped\ state` 合法；空参/
        // 多 token（`foo bar`）/digit 首字符（`16px` dimension 形）等非法 → None → 上层
        // SyntaxError）。值存转义消解后的 ident 原文。
        // https://html.spec.whatwg.org/multipage/custom-elements.html#custom-state-pseudo-class
        "state" => Some(PseudoClass::State(parse_css_ident_arg(trim_ascii_ws(args?))?)),
        // `:blank`——值空或纯空白的文本输入控件（CSS UI L4 / Selectors L4 §12）。无参，延后至
        // Document::is_blank_element 复评（须读 textarea 子文本）。
        "blank" => Some(PseudoClass::Blank),
        // `:fullscreen`/`:modal`——运行时 top-layer 状态（JS requestFullscreen/showModal 激活），
        // 静态解析不可知 → 识别为合法伪类但静态永不匹配（matches_full 内 false，镜像 :visited）。
        // 识别目的：使 `dialog:not(:modal)` 等复合选择器不被当无效（静默返空），与 CSS matcher 一致。
        "fullscreen" => Some(PseudoClass::Fullscreen),
        "modal" => Some(PseudoClass::Modal),
        // `:popover-open`/`:popover-closed`——popover 显示/隐藏态（HTML §6.12.2），
        // 运行时 top-layer 状态（JS showPopover/hidePopover 激活），静态解析不可知 →
        // 识别为合法伪类但静态永不匹配（镜像 :fullscreen/:modal）。识别目的：使
        // `querySelectorAll(':popover-open')` 不再抛 SyntaxError（light-dismiss
        // event-ordering 22F 红因），真实匹配在 engine shim JS 特判臂。
        "popover-open" => Some(PseudoClass::PopoverOpen),
        "popover-closed" => Some(PseudoClass::PopoverClosed),
        // `:open`/`:closed`——dialog/details open 属性态（CSS Selectors L4
        // #open-state）。纯元素属性求值（matches_full 内直评）；select picker 态
        // 静态近似恒 false，见 PseudoClass::Open 注记。
        "open" => Some(PseudoClass::Open),
        "closed" => Some(PseudoClass::Closed),
        // `:focus`/`:focus-visible`/`:focus-within`——运行时焦点状态（JS .focus() / 用户交互激活），
        // 静态解析不可知 → 识别为合法伪类但静态永不匹配（matches_full 内 false，镜像 :visited/:fullscreen）。
        // 识别目的：使 `input:not(:focus)` 等复合选择器不被当无效（静默返空），与 CSS matcher 一致。
        "focus" => Some(PseudoClass::Focus),
        "focus-visible" => Some(PseudoClass::FocusVisible),
        "focus-within" => Some(PseudoClass::FocusWithin),
        // `:active`/`:hover`——运行时指针交互状态（按下/悬停），静态解析不可知 → 识别为合法
        // 伪类但静态永不匹配（matches_full 内 false，镜像 :focus 家族）。识别目的：querySelector
        // validity 与 style-system `SUPPORTED_SIMPLE_PSEUDO_CLASSES` 对齐（WPT
        // checkable-active-space：`input:active` 期望合法 + 零匹配，不抛 SyntaxError）。
        "active" => Some(PseudoClass::Active),
        "hover" => Some(PseudoClass::Hover),
        // `:filtered`——filterable select 过滤态（whatwg/html #12050 谱系），运行时
        // 注入真匹配（镜像 :active 两阶段；parse 无 Document 上下文只识别合法性）。
        "filtered" => Some(PseudoClass::Filtered),
        _ => None, // 未识别伪类 → 视为不匹配该 compound（保守）
    }
}
/// R3254-L7：扫描到第一个**未转义**分隔符的位置（反斜杠后的字符跳过——CSS 转义序列，与生成端 `stable_selector_for_node` 成对）。
fn find_unescaped_delim(s: &str, delims: &[char]) -> Option<usize> {
    let mut chars = s.char_indices();
    while let Some((index, ch)) = chars.next() {
        if ch == '\\' {
            chars.next(); // 跳过被转义字符
        } else if delims.contains(&ch) {
            return Some(index);
        }
    }
    None
}

/// R3254-L7：去掉 CSS 转义前缀（`\x` → `x`）——与生成端 `escape_css_ident` 成对。
/// js-dom M4 R124：选择器串首尾空白裁剪——仅 **ASCII whitespace**（CSS 语法域空白；
/// Rust `str::trim` 是 Unicode 空白集，会把 `.\u{000B}` / `.\u{00A0}` 这类「单个
/// Unicode 空白字符类名」选择器的类名字符本身裁掉——WPT
/// getElementsByClassName-whitespace 19F 簇根因之一）。
pub fn trim_ascii_ws(s: &str) -> &str {
    s.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\u{000C}' | '\r'))
}

/// R199（js-dom M4）：选择器**输入预处理**——CSS Syntax §5.3.3 "input
/// preprocessing"：把输入中的每个 U+0000 NULL 替换为 U+FFFD。真浏览器在词法层
/// 之前统一做这步——`#<NUL>` 与 `#\fffd` 等价、`#ab<NUL>c` 匹配 id `"ab�"c"`
///（WPT ParentNode-querySelector-escapes 的 `testMatched("\u{fffd}", "#\u{0}")` /
/// `testMatched("ab\u{fffd}c", "#ab\u{0}c")`）。旧版无此步：裸 NUL 落进
/// `selector_lexically_valid` 的 ident 首字符判定（NUL 非 ident 字符）→ 整串判
/// 非法抛 SyntaxError。**应用面**：三个公开解析入口（`selector_is_valid` /
/// `parse_selector_chain` / `parse_simple_selector`）统一前置——所有查询消费方
///（document/shadow/dom_bridge/factories）经这三者继承，无需逐点改。`unescape`
/// 层不动（`\0` 转义序列的 NUL→FFFD 由 `char::from_u32` 后的既有归一覆盖）。
pub(crate) fn preprocess_selector(selector: &str) -> String {
    let has_nul = selector.as_bytes().contains(&0);
    // 快路径：无注释且无 NUL 零分配原样返回（查询热路径每串一次）。
    if !has_nul && !selector.contains("/*") {
        return selector.to_string();
    }
    // 刀k38392 slice-2（wptfyi-css）：CSS 注释剥离（css-syntax-3 §5.2——注释
    // 产生**无 token**，可出现于任意两 token 之间；不嵌套，首个 `*/` 终止，
    // 未闭合形消费到 EOF；字符串 token 内 `/*` 是字面量非注释）。WPT
    // css/selectors/attribute-selectors/attribute-case 两页在选择器内嵌注释
    // 形（`[foo='BAR'] /* sanity check (match) */`、`[foo='bar'/**/i/**/]`），
    // 旧版整串落词法预检拒（SyntaxError）——620F+361F 页级根因。
    // 串级实现的两点近似（token 化器级保真需结构化重写，超本刀域）：
    // ①注释两侧均为 ident 连续字符时插入单空格作 token 边界（`[foo=bar/**/i]`
    // →`bar i` 双 ident——真 token 流即两 token；其余形剥空——`div/**/.cls`
    // →`div.cls` 复合，真 token 流同形）；②`#a/**/b` 类 ident 相邻真形非法、
    // 本实现判合法——语料无此形，有效性结果不涉。
    // 字符串感知（引号内 `/`/`*`/`\` 字面量不误剥）；字符串外 `\` 转义序列头
    // 原样保留防 `\/*` 误判；k443 `//` 行注释形仍非法（`//` 非 CSS 注释不剥）。
    let chars: Vec<char> = selector.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(selector.len());
    let mut in_str: Option<char> = None;
    let mut i = 0;
    while i < n {
        let c = chars[i];
        if let Some(q) = in_str {
            out.push(c);
            if c == '\\' && i + 1 < n {
                i += 1;
                out.push(chars[i]);
            } else if c == q {
                in_str = None;
            }
            i += 1;
            continue;
        }
        if c == '\\' && i + 1 < n {
            out.push(c);
            i += 1;
            out.push(chars[i]);
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < n && chars[i + 1] == '*' {
            let mut end = n;
            let mut j = i + 2;
            while j + 1 < n {
                if chars[j] == '*' && chars[j + 1] == '/' {
                    end = j + 2;
                    break;
                }
                j += 1;
            }
            // token 边界启发：两侧 ident 连续字符则插空格防跨注释合并。
            if out.chars().next_back().is_some_and(is_ident_continue_char)
                && end < n
                && is_ident_continue_char(chars[end])
            {
                out.push(' ');
            }
            i = end;
            continue;
        }
        if c == '"' || c == '\'' {
            in_str = Some(c);
        }
        out.push(c);
        i += 1;
    }
    if out.contains('\u{0}') {
        return out.replace('\u{0}', "\u{FFFD}");
    }
    out
}

/// 刀k38392 slice-2：ident token 连续字符判（css-syntax-3 §4.3.3/§4.3.5——
/// ident/数字 token 的 continuation 集）。注释边界启发（[`preprocess_selector`]）
/// 用——两侧均此集时真 token 流不合并。
fn is_ident_continue_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-' || c >= '\u{80}'
}

pub(crate) fn unescape_css_ident(s: &str) -> String {
    // R157：与字符串值同源的规范反解（十六进制码点转义）——`#t\\e9` 命中 id "té"
    //（spec CSS Syntax escaped code point；旧逐字符版把 `\\e9` 反解成 "e9"）。
    // wire 侧 escape_css_ident 只转义非 [a-zA-Z0-9_-] 字符（均非 ASCII 十六进制
    // 数字），hex 升级对既有 wire 对（`\.`→`.`）向后兼容。
    unescape_css_string(s)
}

/// 解析单个简单选择器。
///
/// 支持格式：
/// - `"div"` — 标签名
/// - `"#myid"` — ID
/// - `".myclass"` — 类名
/// - `"[attr]"` — 属性存在
/// - `"[attr=value]"` — 属性精确匹配
/// - `"[attr~=value]"` — 属性空格分隔匹配
/// - `":nth-child(2)"` / `":first-child"` 等 — 伪类（多伪类 AND）
/// - `"div#id.class[attr=val]:first-child"` — 组合
pub fn parse_simple_selector(selector: &str) -> Option<SimpleSelector> {
    parse_simple_selector_ctx(selector, ValidMode::Query, ShadowSuffix::Free).map(|(s, _)| s)
}

/// k443（wptfyi-dom 簇③）：类型选择器组件 ident 文法校验（css-syntax-3 §4.3.3
/// ident-token）。旧实现把复合段「首个 `#.[:` 之前的全部字符」直接当 tag 名不
/// 校验——注释形选择器（前导 `//`、裸 `(...)`、孤立 `//` 段）整段解析成垃圾 tag
/// 全部放行，WPT ParentNode-querySelector-invalid-comment-like（jsdom#1214 回归
/// 页，querySelector/querySelectorAll/matches 三面对
/// `" //MAIN MENU - (used …) // #id"` 应抛 SyntaxError）恒不抛。universal `*`
/// （`*`／`*|*` 经 ns 前缀剥离后的形态）非 ident 但合法，显式放行；`\` 转义面
/// 按 escape 序列消费（k443r2 订正——见函数体内注）。
fn selector_tag_ident_ok(raw: &str) -> bool {
    if raw == "*" {
        return true;
    }
    let ident_start = |c: u8| c.is_ascii_alphabetic() || c == b'_' || c == b'\\' || c >= 0x80;
    let ident_char = |c: u8| ident_start(c) || c.is_ascii_digit() || c == b'-';
    let b = raw.as_bytes();
    let mut i = 0;
    if b[i] == b'-' {
        i += 1;
        // `-` 后须 ident-start 或第二个 `-`（`--…` 双连字符前缀形；`-0a` 单 `-`
        // 后数字非法）。
        if i >= b.len() || (b[i] != b'-' && !ident_start(b[i])) {
            return false;
        }
    } else if !ident_start(b[i]) {
        return false;
    }
    // k443r2：escape 序列消费扫描——`\` + hex(1-6)＋可选单个尾随空白，或 `\` +
    // 非 hex 单字符（css-syntax-3 §4.3.7）。旧版逐字节白名单把合法 escape 序列
    //（如 qSA-escapes 的 `c\65<FF>s`——hex 尾随 FF 是合法终结空白）与铸造端
    // escape_css_ident 产物 `x\<` 逐字节落非 ident_char 误拒——前者 SyntaxError
    // 误抛、后者 adoptNode `x<` 元素唯一选择器（unique_selector→find_by_selector
    // 反查链）断链。串尾悬挂 `\` 按 EOF→U+FFFD 仍合法（css-syntax §4.3.7）。
    while i < b.len() {
        let c = b[i];
        if c == b'\\' {
            i += 1;
            if i >= b.len() {
                break;
            }
            if b[i].is_ascii_hexdigit() {
                let mut n = 0;
                while i < b.len() && n < 6 && b[i].is_ascii_hexdigit() {
                    i += 1;
                    n += 1;
                }
                // 尾随空白集与 unescape_css_string 消费臂一致（space/TAB/LF/CR/FF）。
                if i < b.len() && matches!(b[i], b' ' | b'\t' | b'\r' | b'\n' | 0x0C) {
                    i += 1;
                }
            } else {
                // 非 hex 简形：`\ ` 解码出空白字面——tag 组件含空白非 ident（k443
                // 既钉口径 `\ A` 拒，css ident-token 的字面空白解码值不作组成）。
                if matches!(b[i], b' ' | b'\t' | b'\r' | b'\n' | 0x0C) {
                    return false;
                }
                i += 1;
            }
            continue;
        }
        if !ident_char(c) {
            return false;
        }
        i += 1;
    }
    true
}

/// [`parse_simple_selector`] 的状态机版本——k132 selector-validity 刀：`mode`
/// 定伪类实参判定模式、`entry` 定复合选择器内影子伪元素后缀状态（复合选择器
/// 起点恒 [`ShadowSuffix::Free`]；`::slotted()` 实参递归同起点）。返回
/// `(复合选择器, 升级后的后缀状态)`。
fn parse_simple_selector_ctx(
    selector: &str,
    mode: ValidMode,
    entry: ShadowSuffix,
) -> Option<(SimpleSelector, ShadowSuffix)> {
    // R199：输入预处理（NUL→FFFD，css-syntax §5.3.3）——见 preprocess_selector 注记。
    let selector = &preprocess_selector(selector);
    let s = trim_ascii_ws(selector);
    if s.is_empty() {
        return None;
    }

    let mut result = SimpleSelector {
        tag: None,
        ns_kind: NsKind::Default,
        id: None,
        classes: Vec::new(),
        attribute: None,
        pseudos: Vec::new(),
    };

    let mut rest = s;

    // 解析标签名（开头的连续非特殊字符）
    // R59：`*|name`（任意 ns）/ `|name`（显式空 ns）前缀剥离 + NsKind 记账
    //（WPT Namespace selector 簇；`ns|name` 有名前缀已在词法层拒）。
    fn strip_ns(rest: &str) -> (&str, NsKind) {
        if let Some(r) = rest.strip_prefix("*|") {
            (r, NsKind::AnyNs)
        } else if let Some(r) = rest.strip_prefix('|') {
            (r, NsKind::EmptyNs)
        } else {
            (rest, NsKind::Default)
        }
    }
    if let Some(pos) = rest.find(['#', '.', '[', ':']) {
        if pos > 0 {
            let (raw, kind) = strip_ns(&rest[..pos]);
            result.ns_kind = kind;
            if !raw.is_empty() {
                // k443：tag 组件按 ident 文法拒（[`selector_tag_ident_ok`]——垃圾
                // tag 形注释选择器在此判非法）。
                if !selector_tag_ident_ok(raw) {
                    return None;
                }
                // k443r2：tag 匹配端 unescape——ID/class 臂（2693/2705 同款）已按
                // css 语义反解，tag 臂原存 raw 使铸造端 `escape_css_ident` 产物
                //（`x\<`）与 local_name `x<` 比较恒 miss。常规 ident tag unescape
                // 恒等，零行为变化。
                result.tag = Some(unescape_css_ident(raw));
            }
        } else {
            // 段首即特殊字符——ns 前缀可能在 `*|` 后（`*|div` 的 find 命中 0 因 `*` 非
            // 特殊字符——实际此分支只进 `|div` 形态：`|` 非特殊字符集，段首特殊字符
            // 只有 #.[: —— `|div` 走 else 分支。此处保空 tag + Default。
        }
        rest = &rest[pos..];
    } else {
        let (raw, kind) = strip_ns(rest);
        result.ns_kind = kind;
        if !raw.is_empty() {
            // k443：同上——tag 组件 ident 文法拒。
            if !selector_tag_ident_ok(raw) {
                return None;
            }
            // k443r2：同上——匹配端 unescape。
            result.tag = Some(unescape_css_ident(raw));
        }
        return Some((result, entry));
    }

    // k132：影子伪元素后缀状态（复合选择器内随 `::` 成分升级）。
    let mut suffix = entry;

    // 解析后续的选择器部分
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('#') {
            // k132：影子伪元素后缀域内禁止 ID 成分（css-shadow-1 §part/
            // §slotted-pseudo——`::slotted(*)#foo` 判非法）。
            if suffix != ShadowSuffix::Free {
                return None;
            }
            // ID 选择器（R3254-L7：段边界跳过转义序列，段内容 unescape）
            let end = find_unescaped_delim(r, &['.', '[', ':']).unwrap_or(r.len());
            if end == 0 {
                return None; // 空的 ID 选择器
            }
            result.id = Some(unescape_css_ident(&r[..end]));
            rest = &r[end..];
        } else if let Some(r) = rest.strip_prefix('.') {
            // k132：同上——类成分拒（`::slotted(*).class` 判非法）。
            if suffix != ShadowSuffix::Free {
                return None;
            }
            // 类选择器（R3254-L7：同上）
            let end = find_unescaped_delim(r, &['#', '.', '[', ':']).unwrap_or(r.len());
            if end == 0 {
                return None; // 空的类选择器
            }
            result.classes.push(unescape_css_ident(&r[..end]));
            rest = &r[end..];
        } else if let Some(r0) = rest.strip_prefix(':') {
            // 伪类：名字直到首个特殊字符，首个字符是 `(` 时为含参伪类（`:nth-child(...)`）。
            // R159：`::` 双冒号伪元素语法（`::before`——WPT 期望合法但零匹配）；
            // k132：单/双冒号分野——`::` 进入影子伪元素后缀状态机
            //（css-selectors-4 §pseudo-elements），`:` 伪类按状态收紧。
            let double_colon = r0.starts_with(':');
            let r = r0.strip_prefix(':').unwrap_or(r0);
            // R5272：名字边界取 `(`/`#`/`.`/`[`/`:` 的最早命中，仅当该字符是 `(` 才
            // 按含参伪类取 args——旧实现 `r.find('(')` 扫过整段余串，复合伪类
            // `:root:lang(de-DE)` 会把 `root:lang` 当名字（SyntaxError，WPT
            // http-equiv-and-name-2 钉定）。
            let name_end = r.find(['(', '#', '.', '[', ':']).unwrap_or(r.len());
            // k132：`)` 闭合标记——影子伪元素实参形态判定须区分闭合/未闭合
            //（R159 未闭合宽容仅保留 `::slotted(foo` 旧形）。
            let mut closed = false;
            let (name, args, next_rest): (&str, Option<&str>, &str) = if r.as_bytes().get(name_end) == Some(&b'(') {
                // k132：`)` 配对分域——`::` 影子伪元素深度感知（嵌套实参
                // `::slotted(:not(.a))`——裸 find(')') 在内层伪类闭括号截断，
                // 残余 `)` 成分尾垃圾 → 整选择器误判非法；css-shadow-1
                // §slotted-pseudo 判据页 driving）；单冒号伪类老路径原样
                //（裸 find——Free 域零漂移，`:not(:is(.a))` 等保守拒形不变）。
                // R159：未闭合 `)` 宽容——args 取到串尾（`::slotted(foo` WPT
                // 期望合法零匹配；伪元素匹配恒 false 无需完整 args）。
                // FIXME(selectors-4): 深度扫描无引号感知——`[title=")"]` 形值内
                // 括号仍会误配（与既有 find 行为同级，属性值实参语料未见）。
                // k211：单冒号伪类实参同样深度感知配对——裸 find(')') 在内层
                // 函数伪类（`:is(:state(foo))`/`:host(:state(green))`）首闭括号截断
                // 实参、残余 `)` 成分尾垃圾 → 整选择器误判非法（k211 探针定谳；
                // k132 双冒号已深度感知，单冒号从此同制——嵌套函数伪类 spec 合法形，
                // Selectors L4 §4.3/§4.5）。R159 未闭合宽容保持（None → args 到串尾）。
                // https://html.spec.whatwg.org/multipage/custom-elements.html#custom-state-pseudo-class
                let close = find_matching_paren(&r[name_end..]);
                match close {
                    Some(close) => {
                        closed = true;
                        let arg_end = name_end + close;
                        (&r[..name_end], Some(&r[name_end + 1..arg_end]), &r[arg_end + 1..])
                    }
                    None => (&r[..name_end], Some(&r[name_end + 1..]), ""),
                }
            } else {
                (&r[..name_end], None, &r[name_end..])
            };
            if name.is_empty() {
                return None; // 空伪类名
            }
            let name_lc = name.to_ascii_lowercase();
            if double_colon {
                suffix = parse_shadow_pseudo_element_ctx(&mut result, &name_lc, name, args, closed, mode, suffix)?;
            } else {
                let was_vt_fn = suffix == ShadowSuffix::AfterViewTransitionFn;
                result
                    .pseudos
                    .push(parse_pseudo_class_ctx(name, &name_lc, args, mode, suffix)?);
                if was_vt_fn {
                    suffix = ShadowSuffix::Sealed;
                }
            }
            rest = next_rest;
        } else {
            let r = rest.strip_prefix('[')?;
            // k132：同上——属性成分拒（`::slotted(*)[attr]` 判非法）。
            if suffix != ShadowSuffix::Free {
                return None;
            }
            // 属性选择器
            // R157：尾部未闭合 `[` 宽容（WPT validSelectors `#a [align="center"`
            // expect 命中——Selectors-API 浏览器自动补 `]`；词法层已放行尾余）。
            let end_bracket = match r.find(']') {
                Some(pos) => pos,
                // R157：截断段（前导 `[` 已 strip，`r` 内无 `]`）宽容到串尾——
                // Selectors-API 浏览器自动补 `]` 语义。
                None => r.len(),
            };
            let attr_content = &r[..end_bracket];

            // 属性运算符检测：两字符运算符（~= ^= $= *= |=）须先于单字符 `=` 检测，
            // 否则 `[attr^=v]` 的 `=` 会先命中单字符分支。值去引号（`[a="v"]`→`v`）。
            // 返回 (运算符, name, value)——运算符为 None 表示 `[attr]` 仅存在。
            let attr_sel = if let Some((op, name, value)) = parse_attr_operator(attr_content) {
                // 刀k402：命名 ns 前缀拒（见 attr_name_has_named_prefix 注）。
                if attr_name_has_named_prefix(name.trim()) {
                    return None;
                }
                // R157：`*|` any-ns 前缀剥离（WPT `[TiTlE]` case-insensitive / `[*|TiTlE]`
                // 形态——本引擎属性无 ns 域，`*|name` 等价 name；ns|name 前缀已在
                // 词法层拒）。刀k38395：name 位单 ident token 门在剥前缀后的
                // local 名上判（validity 面拒 junk）；`|` NoNs 前缀**只用于门判定
                // 不落存储名**——shim 序列化桥对带 ns 属性按 local 名键控互相
                // 覆写（`<div foo="x" {a}foo="BAR">` 序列化塌缩成 `foo="BAR"`），
                // 存储名剥 `|` 会让 NoNs 选择器 ns-blind 命中塌缩属性＝语义页
                // nomatch 簇假阳性（实测 quirks/XML ×2 flips）。字面 `|foo` 名
                // 恒 miss＝既有行为（ns 保真匹配挂账 后刀 JS face）。
                let name_t = name.trim();
                let gate_name = name_t
                    .strip_prefix("*|")
                    .or_else(|| name_t.strip_prefix('|'))
                    .unwrap_or(name_t);
                // 刀k38395：name 位单 ident token 门——junk 名拒＝qSA 抛
                // SyntaxError（selectors-4 §attribute-selectors：attr 名恰一个
                // ident token；`[i foo='bar']` 首段残 i、`[a.b=v]`、`[9a=v]` 族）。
                if !crate::query_attr::attr_name_single_ident(gate_name) {
                    return None;
                }
                let name = unescape_css_string(name_t.strip_prefix("*|").unwrap_or(name_t));
                // R157：值反解 CSS 转义（先去引号——转义在引号内层）；
                // R200：剥离值尾的大小写标志（`[attr=value i]`——空白 + i/I/s/S 收尾，
                // spec 值后的可选 flag，进入值本体即误匹配）。
                // 刀176（wptfyi-dom）：**先旗标后引号**——`[a="v" i]` 引号值带尾旗标
                // 形，先剥引号因末字符非引号失配 → 值本体残留字面引号恒 miss（WPT
                // Element-matches `#attr-value [align="center"]` 群实证：k176 门开
                // （帧子文档 contentType 真值化）后 k165 CI 重写旗标首达本路径；k175
                // 前旗标在此路径零可达＝潜伏面）。旗标判据刀k38395 起 token 基
                //（见 strip_attr_case_flag 注）。
                let (value_pre, ci) = strip_attr_case_flag(value.trim());
                // 刀k38395：value 区 junk 门——flag 剥离后多 token 值仅放行
                // Ident/Num/Delim('.') 宽容 run（R157 裸值 run `[a*=b c]`/
                // `[a=.pdf]` 零漂移保留）；引号后残余（`'bar' ii`/`'bar' 1`/
                // `'bar' 'i'`）、函数形（`url(i)`）、结构标点（`( ) { } [ ] ,`）
                // 拒＝qSA 抛 SyntaxError。
                if !crate::query_attr::attr_value_region_ok(&value_pre) {
                    return None;
                }
                let value = unescape_css_string(&strip_attr_quotes(&value_pre));
                let matcher = match op {
                    AttrOp::Includes => AttributeMatcher::Includes(value),
                    AttrOp::Exact => AttributeMatcher::Exact(value),
                    AttrOp::Prefix => AttributeMatcher::Prefix(value),
                    AttrOp::Suffix => AttributeMatcher::Suffix(value),
                    AttrOp::Substring => AttributeMatcher::Substring(value),
                    AttrOp::DashMatch => AttributeMatcher::DashMatch(value),
                };
                AttributeSelector {
                    name,
                    matcher,
                    ci,
                    any_ns: attr_content.trim().starts_with("*|"),
                }
            } else {
                // 刀k402：裸 `[attr]` 形同款命名 ns 前缀拒（无运算符时竖线只能
                // 是前缀分隔）。
                if attr_name_has_named_prefix(attr_content.trim()) {
                    return None;
                }
                // 刀k38395：name 位单 ident token 门在剥前缀后的 local 名上判；
                // `*|` 剥离落存储名（any-ns 等价），`|` NoNs 仅门判定不落存储名
                //（理由见 op 分支注——序列化桥 ns 塌缩，字面名恒 miss＝既有行为，
                // ns 保真挂账 后刀）。junk 名（`[foo i]`、`[i]`、`[]`、`[a.b]`
                // 族）拒＝qSA 抛 SyntaxError。
                let t = attr_content.trim();
                let gate_name = t.strip_prefix("*|").or_else(|| t.strip_prefix('|')).unwrap_or(t);
                if !crate::query_attr::attr_name_single_ident(gate_name) {
                    return None;
                }
                AttributeSelector {
                    name: unescape_css_string(t.strip_prefix("*|").unwrap_or(t)),
                    matcher: AttributeMatcher::Exists,
                    // `[attr]` 仅存在判定无值比较——无标志面（`[attr i]` 非法，
                    // 浏览器同拒；k38395 起 name 位文法门拒整段）。
                    ci: false,
                    any_ns: t.starts_with("*|"),
                }
            };

            result.attribute = Some(attr_sel);
            // R157：截断段（end_bracket = r.len()）rest 归空；正常路径跳过 `]`。
            rest = if end_bracket < r.len() {
                &r[end_bracket + 1..]
            } else {
                ""
            };
        }
    }

    Some((result, suffix))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Document;

    // R174（js-dom M4）：no-ns 标记属性还原协议——`apply_empty_ns_markers` 把带
    // `data-zw-empty-ns` 的元素 ns 置空并剔标记属性，使 `|div`（NsKind::EmptyNs）
    // 在 shim 序列化 → re-parse 往返后仍可命中（WPT ParentNode ns 簇的
    // createElementNS("", "div") 产物）。HTML 解析产物 ns 恒 HTMLNS → 不标记
    // 的元素不受影响（零回归护栏）。
    #[test]
    fn zz_r174_empty_ns_marker_roundtrip() {
        let mut doc =
            crate::parse_html("<body><div id=\"plain\"></div><div id=\"nons\" data-zw-empty-ns=\"\"></div></body>");
        doc.apply_empty_ns_markers();
        let root = doc.root();
        // 标记元素：ns 置空 + 标记属性剔除
        let hits = doc.query_selector_all(root, "|div");
        assert_eq!(hits.len(), 1, "only the marked element should match |div");
        let got = doc.get(hits[0]).unwrap();
        let crate::NodeKind::Element(e) = &got.kind else {
            panic!("not an element");
        };
        assert_eq!(e.id.as_deref(), Some("nons"));
        assert!(
            !e.attributes.iter().any(|a| a.name.local.as_ref() == "data-zw-empty-ns"),
            "marker attribute must be stripped"
        );
        // 未标记元素：ns 保持 HTMLNS（`|div` 不命中，普通 `div` 命中）
        let plain = doc.query_selector_all(root, "div");
        assert_eq!(plain.len(), 2, "plain tag selector matches both");
    }

    // R172（js-dom M4）：ns 组合形态的 validity 回归——`|div`/`|*`（显式空 ns）
    // 与 `*|div`（任意 ns）在**任意段位置**合法（含 `#id |div` 后代段）；`ns|div`
    // 有名前缀仍非法（无 @namespace 声明表）。WPT ParentNode-querySelector-All
    // Namespace selector 簇（旧词法层把 `#id |div` 的段首 `|` 误判 ns 前缀拒）。
    #[test]
    fn zz_r172_ns_forms_validity() {
        for s in [
            "#no-namespace |*",
            "#no-namespace |div",
            "#any-namespace *|div",
            "|*",
            "|div",
            "*|div",
            "div |p",
            "#x > |div",
        ] {
            assert!(selector_is_valid(s), "should be valid: {s}");
            assert!(parse_selector_chain(s).is_some(), "should parse: {s}");
        }
        for bad in ["ns|div", "a b|c", "||div"] {
            assert!(!selector_is_valid(bad), "should be invalid: {bad}");
        }
    }

    // k443（wptfyi-dom 簇③）：类型选择器组件 ident 文法——注释形选择器判非法
    //（jsdom#1214 回归页 ParentNode-querySelector-invalid-comment-like 的
    // querySelector/querySelectorAll/matches 三面）；既有合法 tag/universal/
    // ns 剥离形零回归。
    #[test]
    fn zz_k443_tag_ident_validity() {
        assert!(!selector_is_valid(
            " //MAIN MENU - (used to keep mobile menu options hidden) // \
             #tncms-region-nav-main-nav-right-nav"
        ));
        for bad in ["//MAIN", "(used)", "hidden)", "//", "-", "-0a", "0a", "\\ A"] {
            assert!(!selector_is_valid(bad), "should be invalid: {bad:?}");
        }
        for ok in [
            "div",
            "h1",
            "custom-el",
            "_x",
            "--x",
            "---",
            "a-b.c",
            "*",
            "*|*",
            "|*",
            "|div",
            "*|div",
            "linearGradient",
            "日本語",
            "a\\.b",
            "#i div",
            "div:hover",
        ] {
            assert!(selector_is_valid(ok), "should be valid: {ok:?}");
        }
    }

    // k443r2：escape 序列消费——tag 组件与 tokenize 组合链切分的 hex 转义感知。
    // WPT ParentNode-querySelector-escapes 的 `#sp\61\tc\65\fs`（TAB/FF 是 `\61`/
    // `\65` hex escape 的尾随终结空白，非组合器边界——单 compound `#spaces`）旧版
    // 被 tokenize 劈分＋tag 逐字节校验拒 0x0C 误抛 SyntaxError；铸造端 escape_css_ident
    // 产物（异名元素唯一选择器 `x\<`）同族拒——adoptNode 'x<' 反查链断（NEW-F r1
    // 双 REG）。`\<`/`\6` 拒面保持 k443 既钉口径（解码空白非 ident 组成）。
    #[test]
    fn zz_k443r2_escape_sequence_validity() {
        for ok in [
            "#sp\\61\tc\\65\u{c}s",
            "#spac\\65\r\ns",
            "x\\<",
            "x\\3c",
            "body > x\\<:nth-child(3)",
            "a\\.b",
            "\\g",
            "\\-minus",
            "#\\30 nextIsWhiteSpace",
        ] {
            assert!(selector_is_valid(ok), "should be valid: {ok:?}");
            assert!(parse_selector_chain(ok).is_some(), "should parse: {ok:?}");
        }
        for bad in ["\\ A", "\\ b", "//MAIN"] {
            assert!(!selector_is_valid(bad), "should be invalid: {bad:?}");
        }
    }

    // 刀k38392 slice-2（wptfyi-css）：选择器 CSS 注释剥离＋attr 引号值紧邻
    // case-flag。判据页 css/selectors/attribute-selectors/attribute-case 两页
    // （semantics 620F＋syntax 361F 页级根因：`[foo='BAR'] /* sanity */` 注释
    // 形整串词法拒；`[foo='bar'i]` 引号值紧邻 flag 无空白不判标志）。
    // css-syntax-3 §5.2：注释产生无 token、不嵌套、EOF 终止、字符串内字面量。

    #[test]
    fn zz_k38392_comment_and_quoted_flag() {
        // 注释形合法且 parse 保持（sanity check 尾注释——判据页主形）。
        for ok in [
            "[foo='BAR'] /* sanity check (match) */",
            "[foo='bar' /**/ i]",
            "[foo='bar'/**/i/**/]",
            "[foo=bar/**/i]",
            "div /* c */ .x",
            "div/**/.x",
            "[foo=\"/* not a comment */\"]",
        ] {
            assert!(selector_is_valid(ok), "should be valid: {ok:?}");
            assert!(parse_selector_chain(ok).is_some(), "should parse: {ok:?}");
        }
        // 未闭合注释消费到 EOF（css-syntax §5.2，parse error 但不产 token）：
        // 余下 token 流按规范照常判——`/*` 起头吞全串留空→非法；`div /*` 留
        // `div`→合法。`//` 行注释形仍非法（CSS 无行注释，k443）。
        assert!(selector_is_valid("div /*"), "should be valid: 'div /*'");
        assert!(parse_selector_chain("div /*").is_some(), "should parse");
        for bad in ["/*", "//MAIN"] {
            assert!(!selector_is_valid(bad), "should be invalid: {bad:?}");
        }
        // 引号值紧邻 flag：合法＋ci 语义（i 不敏感、s 显式敏感）。
        for ok in ["[foo='bar'i]", "[foo='bar'i ]", "[foo='bar'/**/i]", "[foo='bar's]"] {
            assert!(selector_is_valid(ok), "should be valid: {ok:?}");
            assert!(parse_selector_chain(ok).is_some(), "should parse: {ok:?}");
        }
        // 裸值紧邻 ident 不判 flag（值本体 "bi"）。
        let (value, ci) = strip_attr_case_flag("bi");
        assert_eq!(value, "bi");
        assert!(!ci);
        // flag 语义锚：解析产物 ci 位（i 真 / s 与缺省假）。
        let sel = parse_selector_chain("[foo='bar'i]").unwrap();
        assert!(format!("{sel:?}").contains("ci: true"));
        let sel_s = parse_selector_chain("[foo='bar's]").unwrap();
        assert!(!format!("{sel_s:?}").contains("ci: true"));
    }

    // 刀k38395（wptfyi-css）：attr 段 token 级文法矩阵——判据页
    // attribute-case/syntax.html 的 valid 转义/NoNs 形放行＋invalid 38 形全拒
    //（qSA SyntaxError 语义＝selector_is_valid false）。selectors-4
    // §attribute-selectors：name/value 位单 token 文法、flag 位单 ident token
    //（解码后 ASCII 折叠恰 i/I/s/S）、flag 后至 `]` 仅空白。
    #[test]
    fn zz_k38395_attr_token_grammar_matrix() {
        // valid：转义解码 flag（\i/\69/\49/\s/\73/\53）＋ NoNs/AnyNs 前缀。
        for ok in [
            "[foo='bar' \\i]",
            "[foo='bar' \\69]",
            "[foo='bar' \\49]",
            "[baz='quux' \\s]",
            "[baz='quux' \\73]",
            "[baz='quux' \\53]",
            "[|foo='bar' i]",
            "[*|foo='bar' i]",
            "[|foo]",
            "[*|foo]",
            "[foo=bar/**/i]",
            "[foo='bar'i]",
            "[foo='bar' i]",
            "[foo='bar'\ti\t]",
        ] {
            assert!(selector_is_valid(ok), "should be valid: {ok:?}");
            assert!(parse_selector_chain(ok).is_some(), "should parse: {ok:?}");
        }
        // ci 语义锚：\69 解码 'i' → 不敏感命中 foo="BAR"；\73 解码 's' →
        // 显式敏感 miss；junk 形不命中。NoNs 前缀匹配面挂账 后刀（存储名
        // 字面 `|foo` 恒 miss——见 parse 分支注）。
        let mut doc = crate::parse_html("<body><div id=t foo=\"BAR\"></div></body>");
        let root = doc.root();
        assert_eq!(doc.query_selector_all(root, "[foo='bar' \\69]").len(), 1);
        assert_eq!(doc.query_selector_all(root, "[foo='bar' \\73]").len(), 0);
        assert_eq!(doc.query_selector_all(root, "[foo='bar' ii]").len(), 0);
        // invalid 38 形矩阵（syntax.html invalid 数组逐形，JS 转义已译）。
        for bad in [
            "[foo[ /* sanity check (invalid) */",
            "[foo='bar' i i]",
            "[foo i ='bar']",
            "[foo= i 'bar']",
            "[i foo='bar']",
            "[foo='bar' i\u{0}]",
            "[foo='bar' \u{130}]",
            "[foo='bar' \u{131}]",
            "[foo='bar' ii]",
            "[foo='bar' ij]",
            "[foo='bar' j]",
            // `\\i`/`\\69`（CSS 双反斜杠）：解码 ident `\i`/`\69` 非 flag。
            "[foo='bar' \\\\i]",
            "[foo='bar' \\\\69]",
            "[foo='bar' i()]",
            "[foo='bar' i ()]",
            "[foo='bar' () i]",
            "[foo='bar' (i)]",
            "[foo='bar' i []]",
            "[foo='bar' [] i]",
            "[foo='bar' [i]]",
            "[foo='bar' i {}]",
            "[foo='bar' {} i]",
            "[foo='bar' {i}]",
            "[foo='bar' 1i]",
            "[foo='bar' 1]",
            "[foo='bar' 'i']",
            "[foo='bar' url(i)]",
            "[foo='bar' ,i]",
            "[foo='bar' i,]",
            "[foo='bar']i",
            "[foo='bar' |i]",
            "[foo='bar' \\|i]",
            "[foo='bar' *|i]",
            "[foo='bar' \\*|i]",
            "[foo='bar' *]",
            "[foo='bar' \\*]",
            "[foo i]",
            "[foo/**/i]",
        ] {
            assert!(!selector_is_valid(bad), "should be invalid: {bad:?}");
            assert!(parse_selector_chain(bad).is_none(), "should not parse: {bad:?}");
        }
    }

    // 刀k38395：NoNs 三态匹配面——`|foo` 仅 null namespace、`*|foo` 任意 ns、
    // `foo` 既有限定名查找。语义页 nomatch 簇 `[|foo='bar' i]` vs
    // `<div foo="x" {a}foo="BAR">` 的回归钉（旧形名段字面 `|foo` 恒 miss 恰好
    // 骗过 nomatch；剥前缀后无 NoNs 态则 ns-blind 命中 {a}foo 假阳性）。
    #[test]
    fn zz_k38395_no_ns_attr_scope() {
        // NoNs 前缀 validity/parse 放行；存储名保留字面 `|foo`（匹配面恒 miss
        // ＝既有行为——shim 序列化桥 ns 塌缩见 op 分支注，ns 保真挂账 后刀
        // JS face）。本钉只锁 validity/parse 面。
        for ok in ["[|foo='bar' i]", "[|foo]"] {
            assert!(selector_is_valid(ok), "NoNs form should be valid: {ok:?}");
            assert!(parse_selector_chain(ok).is_some(), "NoNs form should parse: {ok:?}");
        }
    }

    // R5272：复合伪类名字边界 + pragma-set default language 回落（WPT
    // the-meta-element/http-equiv-and-name-2 钉定）——`<meta http-equiv=content-language
    // content=de-DE>` 后 `:root:lang(de-DE)` 须命中 `<html>`。旧实现两处断链：
    // ①`parse_selector_chain` 把 `root:lang` 当名字（`r.find('(')` 扫过整段余串）→
    // SyntaxError；②`matches_lang` 无 pragma 回落（spec「language of a node」Otherwise
    // 分支，dom.html#language）。
    #[test]
    fn zz_r5272_root_lang_meta_pragma() {
        for s in [
            ":root:lang(de-DE)",
            "div:hover:focus",
            "a:first-child:last-child",
            ":not(.x):lang(en)",
        ] {
            assert!(selector_is_valid(s), "should be valid: {s}");
            assert!(parse_selector_chain(s).is_some(), "should parse: {s}");
        }
        let doc = crate::parse_html(
            "<html><head><meta http-equiv=\"content-language\" content=\"de-DE\">\
             </head><body><p>x</p></body></html>",
        );
        let root = doc.root();
        let hits = doc.query_selector_all(root, ":root:lang(de-DE)");
        assert_eq!(hits.len(), 1, "html matches :root:lang(de-DE) via pragma");
        // 后代无 lang 同吃 pragma（language of a node Otherwise 分支）
        assert_eq!(doc.query_selector_all(root, "p:lang(de-DE)").len(), 1);
        assert!(doc.query_selector_all(root, "p:lang(en)").is_empty());
    }

    // R5272：pragma 合格性（含逗号失效）+ 文档序最后合格 meta 胜出 + 祖先 lang
    // 压制 + 空 lang = explicitly unknown 不回落（dom.html#language 同段）。
    #[test]
    fn zz_r5272_pragma_lang_eligibility() {
        // spec 步骤 2：content 含逗号 → pragma 失效
        let doc = crate::parse_html(
            "<head><meta http-equiv=\"content-language\" content=\"de-DE, en\">\
             </head><body><p>x</p></body></html>",
        );
        assert!(doc.query_selector_all(doc.root(), ":root:lang(de-DE)").is_empty());

        // 文档序最后一个合格 meta 胜出
        let doc = crate::parse_html(
            "<head><meta http-equiv=\"content-language\" content=\"fr\">\
             <meta http-equiv=\"content-language\" content=\"de-DE\">\
             </head><body><p>x</p></body></html>",
        );
        assert_eq!(doc.query_selector_all(doc.root(), ":root:lang(de-DE)").len(), 1);
        assert!(doc.query_selector_all(doc.root(), ":root:lang(fr)").is_empty());

        // 祖先 lang 压制 pragma
        let doc = crate::parse_html(
            "<html lang=\"en\"><head><meta http-equiv=\"content-language\" \
             content=\"de-DE\"></head><body><p>x</p></body></html>",
        );
        assert_eq!(doc.query_selector_all(doc.root(), "html:lang(en)").len(), 1);
        assert!(doc.query_selector_all(doc.root(), "html:lang(de-DE)").is_empty());
        assert!(doc.query_selector_all(doc.root(), "p:lang(de-DE)").is_empty());

        // 空 lang = explicitly unknown，不再回落
        let doc = crate::parse_html(
            "<html lang=\"\"><head><meta http-equiv=\"content-language\" \
             content=\"de-DE\"></head><body><p>x</p></body></html>",
        );
        assert!(doc.query_selector_all(doc.root(), "html:lang(de-DE)").is_empty());
    }

    #[test]
    fn test_parse_tag_selector() {
        let sel = parse_simple_selector("div").unwrap();
        assert_eq!(sel.tag.as_deref(), Some("div"));
        assert!(sel.id.is_none());
        assert!(sel.classes.is_empty());
    }

    #[test]
    fn test_parse_id_selector() {
        let sel = parse_simple_selector("#myid").unwrap();
        assert!(sel.tag.is_none());
        assert_eq!(sel.id.as_deref(), Some("myid"));
    }

    #[test]
    fn test_parse_class_selector() {
        let sel = parse_simple_selector(".myclass").unwrap();
        assert!(sel.tag.is_none());
        assert_eq!(sel.classes, vec!["myclass"]);
    }

    /// R3254-L7：转义 round-trip——`id="a.b"` 生成 `#a\.b`，解析回 `a.b` 且不被
    /// `.` 截断成 id=a + class=b。
    #[test]
    fn test_parse_escaped_id_and_class() {
        let sel = parse_simple_selector(r#"#a\.b"#).unwrap();
        assert_eq!(sel.id.as_deref(), Some("a.b"));
        assert!(sel.classes.is_empty());

        let sel = parse_simple_selector(r#"div.x\:y"#).unwrap();
        assert_eq!(sel.tag.as_deref(), Some("div"));
        assert_eq!(sel.classes, vec!["x:y"]);

        let sel = parse_simple_selector(r#"#a\ b"#).unwrap();
        assert_eq!(sel.id.as_deref(), Some("a b"));

        // 转义不破坏普通选择器。
        let sel = parse_simple_selector("#plain").unwrap();
        assert_eq!(sel.id.as_deref(), Some("plain"));
        assert_eq!(unescape_css_ident("plain"), "plain");
        assert_eq!(unescape_css_ident(r#"a\.b"#), "a.b");
    }

    #[test]
    fn test_parse_attribute_selector_exists() {
        let sel = parse_simple_selector("[data-test]").unwrap();
        assert!(sel.attribute.is_some());
        let attr = sel.attribute.unwrap();
        assert_eq!(attr.name, "data-test");
        assert!(matches!(attr.matcher, AttributeMatcher::Exists));
    }

    #[test]
    fn test_parse_attribute_selector_exact() {
        let sel = parse_simple_selector("[type=text]").unwrap();
        let attr = sel.attribute.unwrap();
        assert_eq!(attr.name, "type");
        assert!(matches!(attr.matcher, AttributeMatcher::Exact(v) if v == "text"));
    }

    #[test]
    fn test_parse_combined_selector() {
        let sel = parse_simple_selector("div#myid.myclass").unwrap();
        assert_eq!(sel.tag.as_deref(), Some("div"));
        assert_eq!(sel.id.as_deref(), Some("myid"));
        assert_eq!(sel.classes, vec!["myclass"]);
    }

    #[test]
    fn test_parse_multiple_class_selector() {
        let sel = parse_simple_selector(".foo.bar").unwrap();
        assert!(sel.tag.is_none());
        assert_eq!(sel.classes, vec!["foo", "bar"]);
    }

    #[test]
    fn test_parse_tag_with_multiple_classes() {
        let sel = parse_simple_selector("div.a.b").unwrap();
        assert_eq!(sel.tag.as_deref(), Some("div"));
        assert_eq!(sel.classes, vec!["a", "b"]);
    }

    #[test]
    fn test_parse_empty_selector() {
        assert!(parse_simple_selector("").is_none());
        assert!(parse_simple_selector("  ").is_none());
    }

    #[test]
    fn test_parse_nth_expr() {
        assert_eq!(parse_nth("odd"), Some(Nth { a: 2, b: 1 }));
        assert_eq!(parse_nth("even"), Some(Nth { a: 2, b: 0 }));
        assert_eq!(parse_nth("5"), Some(Nth { a: 0, b: 5 }));
        assert_eq!(parse_nth("n"), Some(Nth { a: 1, b: 0 }));
        assert_eq!(parse_nth("2n"), Some(Nth { a: 2, b: 0 }));
        assert_eq!(parse_nth("2n+1"), Some(Nth { a: 2, b: 1 }));
        assert_eq!(parse_nth("-n+3"), Some(Nth { a: -1, b: 3 }));
        assert_eq!(parse_nth("n+2"), Some(Nth { a: 1, b: 2 }));
        assert!(parse_nth("abc").is_none());
        // matches：position = a*k + b（k≥0）。
        assert!(Nth { a: 0, b: 3 }.matches(3) && !Nth { a: 0, b: 3 }.matches(2));
        assert!(Nth { a: 2, b: 1 }.matches(1) && Nth { a: 2, b: 1 }.matches(3) && !Nth { a: 2, b: 1 }.matches(2));
        assert!(Nth { a: -1, b: 3 }.matches(1) && Nth { a: -1, b: 3 }.matches(3) && !Nth { a: -1, b: 3 }.matches(4));
    }

    #[test]
    fn test_parse_pseudo_selectors() {
        let sel = parse_simple_selector("li:nth-child(2)").unwrap();
        assert_eq!(sel.tag.as_deref(), Some("li"));
        assert_eq!(sel.pseudos, vec![PseudoClass::NthChild(Nth { a: 0, b: 2 })]);

        let sel = parse_simple_selector(":first-child").unwrap();
        assert_eq!(sel.pseudos, vec![PseudoClass::FirstChild]);

        let sel = parse_simple_selector("tr:nth-of-type(odd)").unwrap();
        assert_eq!(sel.pseudos, vec![PseudoClass::NthOfType(Nth { a: 2, b: 1 })]);

        // 多伪类 AND + 与 tag/attr 组合。
        let sel = parse_simple_selector("li.x:first-child:last-child").unwrap();
        assert_eq!(sel.tag.as_deref(), Some("li"));
        assert_eq!(sel.classes, vec!["x"]);
        assert_eq!(sel.pseudos, vec![PseudoClass::FirstChild, PseudoClass::LastChild]);

        // `:hover`/`:active`（R3902b）——识别为合法伪类，静态永不匹配（运行时指针
        // 交互状态，headless 无信号源；querySelector validity 与 style-system 白名单对齐）。
        let sel = parse_simple_selector("a:hover").unwrap();
        assert_eq!(sel.pseudos, vec![PseudoClass::Hover]);
        let sel = parse_simple_selector("input:active").unwrap();
        assert_eq!(sel.pseudos, vec![PseudoClass::Active]);

        // 未识别伪类 → 解析失败（保守，避免静默误匹配）。
        assert!(parse_simple_selector("a:unknown-pseudo").is_none());

        // 空伪类名 → None。
        assert!(parse_simple_selector("div:").is_none());
    }

    #[test]
    fn test_parse_not_pseudo() {
        // :not(.skip) → Not(SimpleSelector{classes:[skip]})。
        let sel = parse_simple_selector("div:not(.skip)").unwrap();
        assert_eq!(sel.tag.as_deref(), Some("div"));
        assert_eq!(sel.pseudos.len(), 1);
        match &sel.pseudos[0] {
            PseudoClass::Not(list) => {
                assert_eq!(list.len(), 1);
                let inner = &list[0];
                assert!(inner.tag.is_none());
                assert_eq!(inner.classes, vec!["skip"]);
            }
            other => panic!("expected Not, got {other:?}"),
        }
        // :not(:first-child)——内嵌含伪类。
        let sel = parse_simple_selector("li:not(:first-child)").unwrap();
        match &sel.pseudos[0] {
            PseudoClass::Not(list) => assert_eq!(list[0].pseudos, vec![PseudoClass::FirstChild]),
            other => panic!("expected Not, got {other:?}"),
        }
        // 空 :not() → None。
        assert!(parse_simple_selector("div:not()").is_none());
    }

    #[test]
    fn test_parse_selector_chain_descendant() {
        let chain = parse_selector_chain("div .child").unwrap();
        assert_eq!(chain.parts.len(), 2);
        assert_eq!(chain.combinators, vec![Combinator::Descendant]);
    }

    #[test]
    fn test_parse_selector_chain_child() {
        let chain = parse_selector_chain("div > span").unwrap();
        assert_eq!(chain.parts.len(), 2);
        assert_eq!(chain.combinators, vec![Combinator::Child]);
    }

    #[test]
    fn test_parse_selector_chain_next_sibling() {
        // 相邻兄弟组合器 `+`（CSS Selectors L3 §14.3）。
        let chain = parse_selector_chain("h1 + p").unwrap();
        assert_eq!(chain.parts.len(), 2);
        assert_eq!(chain.combinators, vec![Combinator::NextSibling]);
    }

    #[test]
    fn test_parse_selector_chain_subsequent_sibling() {
        // 通用兄弟组合器 `~`（CSS Selectors L3 §14.4）。
        let chain = parse_selector_chain("h1 ~ p").unwrap();
        assert_eq!(chain.parts.len(), 2);
        assert_eq!(chain.combinators, vec![Combinator::SubsequentSibling]);
    }

    #[test]
    fn test_parse_selector_chain_mixed_combinators() {
        // 混合四种组合器：`div > h1 + p ~ span`。
        let chain = parse_selector_chain("div > h1 + p ~ span").unwrap();
        assert_eq!(chain.parts.len(), 4);
        assert_eq!(
            chain.combinators,
            vec![
                Combinator::Child,
                Combinator::NextSibling,
                Combinator::SubsequentSibling,
            ]
        );
    }

    #[test]
    fn test_parse_selector_chain_sibling_no_spaces() {
        // 无空格 `h1+p` 与 `h1~p` 须同样解析。
        let chain = parse_selector_chain("h1+p").unwrap();
        assert_eq!(chain.combinators, vec![Combinator::NextSibling]);
        let chain = parse_selector_chain("h1~p").unwrap();
        assert_eq!(chain.combinators, vec![Combinator::SubsequentSibling]);
    }

    #[test]
    fn test_parse_selector_chain_plus_inside_pseudo_ignored() {
        // `:nth-child(2n+1)` 内的 `+` 非组合器边界——须忽略 `()` 内出现。
        let chain = parse_selector_chain("li:nth-child(2n+1) + p").unwrap();
        assert_eq!(chain.parts.len(), 2);
        assert_eq!(chain.combinators, vec![Combinator::NextSibling]);
    }

    #[test]
    fn test_parse_selector_chain_tilde_inside_is_ignored() {
        // `:is(.a ~ .b)` 内嵌的 `~` 非顶层组合器——须忽略 `()` 内出现。
        let chain = parse_selector_chain("div :is(.a ~ .b)").unwrap();
        assert_eq!(chain.parts.len(), 2);
        assert_eq!(chain.combinators, vec![Combinator::Descendant]);
    }

    #[test]
    fn test_tokenize_combinators_basic() {
        let toks = tokenize_combinators("h1 + p");
        assert_eq!(toks.len(), 2);
        assert_eq!(toks[0].0.trim(), "h1");
        assert_eq!(toks[0].1, Combinator::NextSibling);
        assert_eq!(toks[1].0.trim(), "p");
    }

    #[test]
    fn test_tokenize_combinators_descendant_collapses_whitespace() {
        // 多空白压缩为单一后代组合器。
        let toks = tokenize_combinators("a    b");
        assert_eq!(toks.len(), 2);
        assert_eq!(toks[0].1, Combinator::Descendant);
    }

    // 刀181（wptfyi-html popover-focus-3/4）：组合器后紧邻括号开启的段切分——
    // `[attr]` 作 compound 首成分时（`#id>[popover]`），显式组合器 pending 原先
    // 不在括号开启臂冲刷 → 整串单 compound 解析失败 → 查询恒空。
    #[test]
    fn test_tokenize_combinators_bracket_after_combinator_k181() {
        // `>` 紧邻 `[`（无空格）。
        let toks = tokenize_combinators("#a>[b]");
        assert_eq!(toks.len(), 2, "close-coupled: {toks:?}");
        assert_eq!(toks[0].0, "#a");
        assert_eq!(toks[0].1, Combinator::Child);
        assert_eq!(toks[1].0, "[b]");
        // `>` 前带空白（`#a > [b]`）——符号起点含前导空白，左段不得吞符号。
        let toks = tokenize_combinators("#a > [b]");
        assert_eq!(toks.len(), 2, "spaced: {toks:?}");
        assert_eq!(toks[0].0, "#a");
        assert_eq!(toks[0].1, Combinator::Child);
        assert_eq!(toks[1].0, "[b]");
        // 链中段：`[b] > span` 与 `#a > [b] > span`（首段括号开启不再误吞）。
        let toks = tokenize_combinators("[b] > span");
        assert_eq!(toks.len(), 2);
        assert_eq!(toks[0].1, Combinator::Child);
        assert_eq!(toks[1].0, "span");
        let toks = tokenize_combinators("#a > [b] > span");
        assert_eq!(toks.len(), 3);
        assert_eq!(toks[0].0, "#a");
        assert_eq!(toks[1].0, "[b]");
        assert_eq!(toks[2].0, "span");
        assert_eq!(toks[1].1, Combinator::Child);
        // `+`/`~` 同面（组合器三符号共享 pending 通道）。
        assert_eq!(tokenize_combinators("a + [b]")[0].1, Combinator::NextSibling);
        assert_eq!(tokenize_combinators("a ~ [b]")[0].1, Combinator::SubsequentSibling);
        // 链级解析 + 文档级行为：`#id>[popover]` 两段 Child，且查询命中。
        let chain = parse_selector_chain("#wrap>[popover]").unwrap();
        assert_eq!(chain.parts.len(), 2);
        assert_eq!(chain.combinators, vec![Combinator::Child]);
        let doc = crate::parse_html(
            "<html><body><div id=\"wrap\"><button></button>\
             <div popover id=\"wrap-p\"></div></div></body></html>",
        );
        let root = doc.root();
        let hits = doc.query_selector_all(root, "#wrap>[popover]");
        assert_eq!(hits.len(), 1, "#wrap>[popover] should hit the popover div");
        assert!(doc.query_selector(root, "#wrap>[popover]").is_some());
        // 无该属性的子元素不误命中（谓词真实评估）。
        assert!(doc.query_selector_all(root, "#wrap>[nonexist]").is_empty());
    }

    /// R3299：`is_valid_custom_element_name` 字符集校验（HTML spec PotentialCustomElementName）。
    #[test]
    fn test_is_valid_custom_element_name_r3299() {
        // 合法 CE 名（首字符小写字母 + 含连字符 + 仅 PCEN_Char）。
        assert!(is_valid_custom_element_name("my-widget"));
        assert!(is_valid_custom_element_name("x-foo-bar"));
        assert!(is_valid_custom_element_name("a-")); // 单字母 + 尾连字符（spec 允许）。
        assert!(is_valid_custom_element_name("a.b-c")); // 含句点（PCEN_Char 允许 `.`）。
        assert!(is_valid_custom_element_name("my-widget2")); // 含数字。
        // 非法：无连字符（原生 HTML 元素名）。
        assert!(!is_valid_custom_element_name("div"));
        assert!(!is_valid_custom_element_name("svg"));
        assert!(!is_valid_custom_element_name("a"));
        // k117i：spec 保留名 8 个显式排除（font-face 族含连字符，非字符集可自然排除面）。
        assert!(!is_valid_custom_element_name("annotation-xml"));
        assert!(!is_valid_custom_element_name("color-profile"));
        assert!(!is_valid_custom_element_name("font-face"));
        assert!(!is_valid_custom_element_name("font-face-src"));
        assert!(!is_valid_custom_element_name("font-face-uri"));
        assert!(!is_valid_custom_element_name("font-face-format"));
        assert!(!is_valid_custom_element_name("font-face-name"));
        assert!(!is_valid_custom_element_name("missing-glyph"));
        // 非法：首字符非小写 ASCII 字母。
        assert!(!is_valid_custom_element_name("-foo"));
        assert!(!is_valid_custom_element_name("1-foo"));
        assert!(!is_valid_custom_element_name("A-foo"));
        // 非法：含大写（HTML tag 已小写化；含大写 → 非 HTML 元素，按 defined 处理）。
        assert!(!is_valid_custom_element_name("my-Widget"));
        // 非法：含非 PCEN_Char（下划线、冒号等）。
        assert!(!is_valid_custom_element_name("my_widget"));
        assert!(!is_valid_custom_element_name("my:widget"));
        // 非法：空串。
        assert!(!is_valid_custom_element_name(""));
    }

    /// R3299：`:defined` parse_pseudo 识别（不再落 `_ => None` 致整选择器无效）。
    #[test]
    fn test_parse_pseudo_defined_r3299() {
        let sel = parse_simple_selector(":defined").expect(":defined 应解析为合法伪类");
        assert_eq!(sel.pseudos.len(), 1);
        assert!(matches!(sel.pseudos[0], PseudoClass::Defined));
        // 复合选择器含 :defined 应整体有效（此前 :defined 落 None 致 parse_simple_selector 返 None）。
        let comp = parse_simple_selector("my-widget:defined").expect("my-widget:defined 应解析成功");
        assert_eq!(comp.pseudos.len(), 1);
        assert_eq!(comp.tag.as_deref(), Some("my-widget"));
    }

    /// R3300：`:blank` parse_pseudo 识别（不再落 `_ => None` 致整选择器无效）。
    #[test]
    fn test_parse_pseudo_blank_r3300() {
        let sel = parse_simple_selector(":blank").expect(":blank 应解析为合法伪类");
        assert_eq!(sel.pseudos.len(), 1);
        assert!(matches!(sel.pseudos[0], PseudoClass::Blank));
        // 复合 `input:blank` 应整体有效（此前 :blank 落 None 致返 None）。
        let comp = parse_simple_selector("input:blank").expect("input:blank 应解析成功");
        assert_eq!(comp.pseudos.len(), 1);
        assert_eq!(comp.tag.as_deref(), Some("input"));
    }

    /// R3301：`:fullscreen`/`:modal` parse_pseudo 识别（不再落 `_ => None` 致复合选择器无效）。
    #[test]
    fn test_parse_pseudo_fullscreen_modal_r3301() {
        let fs = parse_simple_selector(":fullscreen").expect(":fullscreen 应解析为合法伪类");
        assert_eq!(fs.pseudos.len(), 1);
        assert!(matches!(fs.pseudos[0], PseudoClass::Fullscreen));
        let modal = parse_simple_selector(":modal").expect(":modal 应解析为合法伪类");
        assert_eq!(modal.pseudos.len(), 1);
        assert!(matches!(modal.pseudos[0], PseudoClass::Modal));
        // 复合 `dialog:not(:modal)` 应整体有效（此前 :modal 落 None 致整 :not() 解析失败）。
        // :not 内嵌经 parse_simple_selector——:modal 识别后 :not(:modal) 应解析为合法 Not。
        let not_modal = parse_simple_selector(":not(:modal)").expect(":not(:modal) 应解析成功");
        assert_eq!(not_modal.pseudos.len(), 1);
        assert!(matches!(&not_modal.pseudos[0], PseudoClass::Not(_)));
    }

    /// R3302：`:focus`/`:focus-visible`/`:focus-within` parse_pseudo 识别（不再落 `_ => None` 致复合选择器无效）。
    #[test]
    fn test_parse_pseudo_focus_family_r3302() {
        for (sel_str, expect) in [
            (":focus", "focus"),
            (":focus-visible", "focus-visible"),
            (":focus-within", "focus-within"),
        ] {
            let sel = parse_simple_selector(sel_str).unwrap_or_else(|| panic!("{sel_str} 应解析为合法伪类"));
            assert_eq!(sel.pseudos.len(), 1, "{sel_str} 应含 1 伪类");
            let ok = match expect {
                "focus" => matches!(sel.pseudos[0], PseudoClass::Focus),
                "focus-visible" => matches!(sel.pseudos[0], PseudoClass::FocusVisible),
                "focus-within" => matches!(sel.pseudos[0], PseudoClass::FocusWithin),
                _ => false,
            };
            assert!(ok, "{sel_str} 应解析为 {expect} 变体");
        }
        // 复合 `input:not(:focus)` 应整体有效（此前 :focus 落 None 致整 :not() 解析失败）。
        let not_focus = parse_simple_selector("input:not(:focus)").expect("input:not(:focus) 应解析成功");
        assert_eq!(not_focus.tag.as_deref(), Some("input"));
        assert_eq!(not_focus.pseudos.len(), 1);
        assert!(matches!(&not_focus.pseudos[0], PseudoClass::Not(_)));
    }
    #[test]
    fn test_ascii_whitespace_class_tokenization_r124() {
        let mut doc = Document::new();
        let span = doc.create_element("span");
        doc.set_attribute(span, "class", "\u{00A0}");
        let elem = doc.get(span).unwrap();
        if let crate::NodeKind::Element(e) = &elem.kind {
            assert_eq!(
                e.class_list,
                vec!["\u{00A0}".to_string()],
                "U+00A0 是字面类名字符（非分隔符）"
            );
        }
        doc.set_attribute(span, "class", "a\u{2003}b c");
        let elem2 = doc.get(span).unwrap();
        if let crate::NodeKind::Element(e) = &elem2.kind {
            // U+2003（EM SPACE）在类名内部是字面字符 → 与 'a' 连成一个 token 'a\u{2003}b'；
            // ASCII space 分隔出 'c'。
            assert_eq!(e.class_list.len(), 2);
            assert_eq!(e.class_list[0], "a\u{2003}b");
            assert_eq!(e.class_list[1], "c");
        }
        // 选择器 trim：'.<U+000B>' 的类名字符不被剥（Rust str::trim 会剥成 '.'）。
        assert_eq!(
            parse_simple_selector(".\u{000B}").unwrap().classes,
            vec!["\u{000B}".to_string()]
        );
        assert_eq!(trim_ascii_ws("  .a  "), ".a");
        assert_eq!(trim_ascii_ws("\u{00A0}.a"), "\u{00A0}.a", "U+00A0 非裁剪集");
    }

    // s373：`:open`/`:closed` parse 识别 + dialog/details 属性态求值（CSS Selectors
    // L4 #open-state）。此前落 `_ => None` → shim matches(':open') 走
    // `__zw_selector_valid` 先验门抛 SyntaxError（customizable-select dialog-mode
    // 语料两案红态）。select picker 打开态静态近似恒不匹配（运行时 shim 态无注入
    // 通道，见 PseudoClass::Open 注记）；div 等非 open-state 元素两者均不匹配。
    #[test]
    fn zz_s373_open_closed_pseudo_parse_and_eval() {
        // parse：两伪类合法且复合形式整体有效。
        for sel_str in [":open", ":closed", "dialog:open", "details:closed", "select:open"] {
            let sel = parse_simple_selector(sel_str).unwrap_or_else(|| panic!("{sel_str} 应解析为合法伪类"));
            assert_eq!(sel.pseudos.len(), 1, "{sel_str} 应含 1 伪类");
            assert!(
                matches!(sel.pseudos[0], PseudoClass::Open | PseudoClass::Closed),
                "{sel_str} 应解析为 Open/Closed 变体"
            );
        }

        let mut doc = crate::parse_html(
            "<body>\
             <dialog id=\"d-open\" open></dialog>\
             <dialog id=\"d-closed\"></dialog>\
             <details id=\"det-open\" open><summary>s</summary></details>\
             <details id=\"det-closed\"></details>\
             <div id=\"plain\"></div>\
             <select id=\"sel\" open></select>\
             </body>",
        );
        let root = doc.root();
        let ids = |sel: &str| -> Vec<String> {
            doc.query_selector_all(root, sel)
                .into_iter()
                .map(|id| {
                    doc.get(id)
                        .and_then(|n| match &n.kind {
                            crate::NodeKind::Element(e) => e.get_attribute("id").map(|s| s.to_string()),
                            _ => None,
                        })
                        .unwrap_or_default()
                })
                .collect()
        };

        assert_eq!(
            ids("dialog:open"),
            vec!["d-open".to_string()],
            "dialog[open] 匹配 :open"
        );
        assert_eq!(
            ids("dialog:closed"),
            vec!["d-closed".to_string()],
            "dialog（无 open）匹配 :closed"
        );
        assert_eq!(ids("details:open"), vec!["det-open".to_string()]);
        assert_eq!(ids("details:closed"), vec!["det-closed".to_string()]);
        // 非 open-state 元素（div）两者均不匹配（Chromium 同面）。
        assert!(ids("div:open").is_empty(), "div 不匹配 :open");
        assert!(ids("div:closed").is_empty(), "div 不匹配 :closed");
        // k509 后 select 臂接入运行时注入通道：未开启 picker 的 select 匹配
        // :closed（与 shim `_zwSelPickerIsOpen` 真值同源，R3300），不匹配 :open
        //（select 上的 `open` 属性无关——picker 态非属性驱动）。
        assert!(ids("select:open").is_empty(), "select 不匹配 :open（未注入开态）");
        assert_eq!(
            ids("select:closed"),
            vec!["sel".to_string()],
            "select 匹配 :closed（picker 未开）"
        );
        // k509：运行时注入通道（`set_select_picker_open`）翻转 select 臂——单开
        // 注册表换主（Some(other) 挤掉旧开）即回闭态，None 全闭。CSS matcher
        // （style-system）经 `is_select_picker_open` 同源共享。
        let sel_node = doc
            .query_selector_all(root, "select")
            .into_iter()
            .next()
            .expect("select 应在文档中");
        let dialog_open_node = doc.query_selector_all(root, "#d-open").into_iter().next().unwrap();
        doc.set_select_picker_open(Some(sel_node));
        assert_eq!(
            doc.query_selector_all(root, "select:open"),
            vec![sel_node],
            "注入后 :open 命中"
        );
        assert!(doc.query_selector_all(root, "select:closed").is_empty());
        doc.set_select_picker_open(Some(dialog_open_node));
        assert!(
            doc.query_selector_all(root, "select:open").is_empty(),
            "单开注册表换主后旧 picker 回闭态"
        );
        doc.set_select_picker_open(None);
        assert!(doc.query_selector_all(root, "select:open").is_empty());
        // selector validity 门（shim matches 先验消费面）：合法选择器不再抛 SyntaxError。
        assert!(selector_is_valid("dialog:open") && selector_is_valid("select:closed"));
    }
}

// js-dom M4 R124：class 域 ASCII whitespace 语义（spec html-infrastructure「ascii
// whitespace」——分隔符仅 space/\t/\n/\f/\r，U+00A0/U+2000 系/U+3000 等是字面类名字符）。
// WPT dom/nodes/getElementsByClassName-whitespace-class-names.html 19F 簇驱动：
// `<span class="&#x00A0;">` 的 class 是合法单字符类名，gEBCN/NBSP) 须命中该 span。

#[cfg(test)]
mod zz_r156_tests {
    use crate::parser::parse_html;

    // R156（js-dom M4）：无空格组合器回归（`#a1+div` 旧把左段切成 "#a1+" —— id 标识
    // 吞符号，全形态 miss；WPT Element-matches sibling 簇 + no-refNodes 大簇根源）。
    #[test]
    fn zz_r156_invalid_forms_rejected() {
        let invalid = [
            "",
            "[",
            "]",
            "(",
            ")",
            "{",
            "}",
            "<",
            ">",
            "#",
            "div,",
            ".",
            ".5cm",
            "..test",
            ".foo..quux",
            ".bar.",
            "div % address, p",
            "div ++ address, p",
            "div ~~ address, p",
            "[*=test]",
            "[*|*=test]",
            "[class= space unquoted ]",
            "div:example",
            ":example",
            "div:linkexample",
            "div::example",
            "::example",
            ":::before",
            ":: before",
            "ns|div",
            ":not(ns|div)",
            "^|div",
            "$|div",
            ">*",
        ];
        for s in invalid {
            assert!(!crate::query::selector_is_valid(s), "should be INVALID: {s:?}");
        }
        let valid = ["div", "#a1+div", ".x.y", "[a=b]", "* ", "a , b", "div:not(.x)"];
        for s in valid {
            assert!(crate::query::selector_is_valid(s), "should be VALID: {s:?}");
        }
    }

    // R157（js-dom M4）：属性值 CSS 转义反解回归（`[data-x="t\\e9"]`——`\\e9` 是
    // 十六进制码点转义 = "é"；旧版无反解按原串比对全 miss，WPT Element-matches /
    // ParentNode-querySelector 的 escaped value 簇根源）。运算符形态（~=/|=/^=/$=/*=
    // /quoted/unquoted）同步覆盖。
    #[test]
    fn zz_r157_attr_escaped_values() {
        let html = "<body><div id=\"d1\" title=\"a b c\" lang=\"en-US\" data-x=\"té\" data-y=\"é x\"></div><a id=\"a1\" href=\"https://example.com/x?y=z\"></a></body>";
        let doc = crate::parse_html(html);
        let root = doc.root();
        // 转义值（引号内）：\e9 → é
        assert_eq!(doc.query_selector_all(root, "[data-x=\"t\\e9\"]").len(), 1);
        // 码点转义 + 空白终结符（\0000e9 后第一个空格被吃掉；"é x" 需双空格）
        assert_eq!(doc.query_selector_all(root, "[data-y=\"\\0000e9  x\"]").len(), 1);
        // \ + 非十六进制 = 字面字符（\e9 之外的形态：\\2e = '.'）
        assert_eq!(
            doc.query_selector_all(root, "[data-x=\"t\\e9\"],[href*=example]").len(),
            2
        );
        // 运算符族形态回归
        assert_eq!(doc.query_selector_all(root, "[title~=b]").len(), 1);
        assert_eq!(doc.query_selector_all(root, "[title~=\"b\"]").len(), 1);
        assert_eq!(doc.query_selector_all(root, "[lang|=en]").len(), 1);
        assert_eq!(doc.query_selector_all(root, "[href*=example]").len(), 1);
        assert_eq!(doc.query_selector_all(root, "[href^=\"https:\"]").len(), 1);
        assert_eq!(doc.query_selector_all(root, "[href$=z]").len(), 1);
        assert_eq!(doc.query_selector_all(root, "[data-x=\"té\"]").len(), 1);
    }

    // R158：转义 id 形态不误杀——`#,\,\:\!`（逐字符转义）合法。
    #[test]
    fn zz_r158_escaped_id_valid() {
        // R158：转义 id 形态不误杀（engine r118 / WPT escapes 族——`#\.comma`、
        // `#\30 nextIsWhiteSpace`（hex+空白终结符）、逐字符转义混合形态）。
        for s in [
            "#\\.comma",
            "#\\.\\,\\:\\!",
            "#\\30 nextIsWhiteSpace",
            "#\\000030 spaceMoreThan6Hex",
            "#\\61 BMPRegular",
            "#spac\\65\r\ns",
            "#hel\\6C o",
        ] {
            assert!(crate::query::selector_is_valid(s), "valid: {s:?}");
        }
    }

    // R158：invalid 形态在词法层的再验证——`[` 裸括号（自动补 `]` 后空名）须拒。
    #[test]
    fn zz_r158_bare_bracket_rejected() {
        for s in ["[", "]", "(", ")"] {
            assert!(!crate::query::selector_is_valid(s), "invalid: {s:?}");
        }
        assert!(crate::query::selector_is_valid("#a [align=\"center\""));
    }

    // R160：`:empty` spec 语义（注释/PI 子节点不影响空判定；文本/元素子节点非空）
    // + `:target` fragment 判定（parse_html_element_json_with_url 的 Rust 侧
    // 基础——doc.set_url 后 is_target_element 命中 id 元素）。
    #[test]
    fn zz_r160_empty_semantics() {
        let html = "<body><div id=\"pe\"><p id=\"p1\"></p><p id=\"p2\"><!-- c --></p><p id=\"p3\"> </p><p id=\"p4\">T</p><span id=\"s1\"></span></div></body>";
        let doc = crate::parse_html(html);
        let root = doc.root();
        let ids: Vec<String> = doc
            .query_selector_all(root, "#pe :empty")
            .into_iter()
            .filter_map(|id| doc.get_attribute(id, "id"))
            .collect();
        assert_eq!(
            ids,
            vec!["p1".to_string(), "p2".to_string(), "s1".to_string()],
            ":empty = no children or comments only"
        );
        // :target 无 URL → 无命中
        assert_eq!(doc.query_selector_all(root, ":target").len(), 0);
    }

    // R159：伪元素（合法但零匹配）+ ns type selector（`*|div` 任意 / `|div` 空 ns）回归。
    #[test]
    fn zz_r159_pseudo_element_and_ns() {
        let html = "<body><div id=\"a\" class=\"x\"><p id=\"p1\">t</p></div></body>";
        let doc = crate::parse_html(html);
        let root = doc.root();
        // 伪元素：合法解析 + 恒零匹配（一/二冒号 + slotted 未闭合括号）
        assert!(crate::query::selector_is_valid("#a::before"));
        assert!(crate::query::selector_is_valid("#a:before"));
        assert!(crate::query::selector_is_valid("::slotted(foo"));
        assert_eq!(doc.query_selector_all(root, "#a::before").len(), 0);
        assert_eq!(doc.query_selector_all(root, "#a:before").len(), 0);
        assert_eq!(doc.query_selector_all(root, "::slotted(foo").len(), 0);
        // `*|div` 任意 ns：HTML 元素命中（HTMLNS 非空亦任意）
        assert_eq!(doc.query_selector_all(root, "*|div").len(), 1);
        assert_eq!(doc.query_selector_all(root, "*|p").len(), 1);
        // `|div` 显式空 ns：HTML 解析产物 namespace 是 HTMLNS → 不命中
        assert_eq!(doc.query_selector_all(root, "|div").len(), 0);
        // `ns|div` 有名前缀仍非法（无 @namespace 声明表）
        assert!(!crate::query::selector_is_valid("ns|div"));
    }

    // R157：`*` universal 回归——`<body>` 片段 querySelectorAll("*") 全命中。
    #[test]
    fn zz_r157_universal_star() {
        let html = "<body><div id=\"universal\"><p id=\"p1\">x</p></div></body>";
        let doc = crate::parse_html(html);
        let root = doc.root();
        // `<body>` 片段解析补全 html/body 等（html5ever 容错）——计数用包含式断言
        let star_hits = doc.query_selector_all(root, "*").len();
        assert!(star_hits >= 4, "universal star hits {} >= 4", star_hits);
        assert_eq!(doc.query_selector_all(root, "div *").len(), 1, "descendant star");
        assert_eq!(doc.query_selector_all(root, "#universal *").len(), 1, "scoped star");
    }

    #[test]
    fn zz_r157_unclosed_and_star_pipe() {
        let html = "<body><div id=\"a\" title=\"t\"><div id=\"a1\" align=\"center\"></div></div></body>";
        let doc = crate::parse_html(html);
        let root = doc.root();
        assert!(crate::query::selector_is_valid("#a [align=\"center\""));
        assert_eq!(
            doc.query_selector_all(root, "#a [align=\"center\"").len(),
            1,
            "unclosed auto-close"
        );
        assert_eq!(doc.query_selector_all(root, "[*|TiTlE]").len(), 1, "star-pipe");
        assert_eq!(doc.query_selector_all(root, "[TiTlE]").len(), 1, "case-insensitive");
    }

    #[test]
    fn zz_r157_lexical_false_positives() {
        // R157：词法校验误杀回归——`|=` 运算符（attr 内 `|` 非命名空间前缀）与
        // attr 值内的 `.`（`.example.` 是合法 unquoted 值）。
        let valid = [
            "[lang|=\"fr\"]",
            "#a[lang|=en]",
            "#attr-contains a[href*=\".example.\"]",
            "[href*=example]",
            "[class~=foo]",
            "[lang|=en-US]",
        ];
        for s in valid {
            assert!(crate::query::selector_is_valid(s), "should be VALID: {s:?}");
        }
    }

    #[test]
    fn zz_r156_fuzz_no_panic() {
        // R156：符号切分不 panic 回归（旧 pending 符号起点可早于段起点 → slice 越界）。
        let sels = [
            "a+b",
            "a+ b",
            "a +b",
            "a + b",
            "a~b",
            "a>b",
            "a > b",
            "a> b",
            "a >b",
            ".x+.y",
            "#i+p",
            "*+*",
            "a+b>c",
            "a>b~c+d",
            ":not(a)+b",
            ":not(a+invalid)>b",
            "[x=a b]+c",
            "[x=+]+c",
            "a,, +b",
            "+a",
            "a+",
            "a >",
            " ~ ",
            "a~ ~b",
            "a+ +b",
            "a > > b",
            "p:not(#a1)+div",
            "div:not(.x)~p",
        ];
        let doc = parse_html(
            "<body><div id=\"adjacent\"><div id=\"a1\" class=\"x\"></div><div id=\"a2\" class=\"x\"></div><p id=\"p3\"></p></div></body>",
        );
        let root = doc.root();
        for s in sels {
            let _ = doc.query_selector_all(root, s);
            let _ = doc.query_selector(root, s);
        }
    }

    #[test]
    fn zz_r156_sibling_combinators_no_space() {
        let html = "<body><div id=\"adjacent\"><div id=\"a1\" class=\"x\"></div><div id=\"a2\" class=\"x\"></div><p id=\"p3\"></p></div></body>";
        let doc = crate::parse_html(html);
        let root = doc.root();
        assert_eq!(doc.query_selector_all(root, "#a1+div").len(), 1, "v1 id+tag nospace");
        assert_eq!(doc.query_selector_all(root, "#a2+p").len(), 1, "v1b cross-tag");
        assert_eq!(doc.query_selector_all(root, ".x+p").len(), 1, "v2 class+tag nospace");
        assert_eq!(doc.query_selector_all(root, "div+p").len(), 1, "v3 tag+tag nospace");
        assert_eq!(doc.query_selector_all(root, "#a1~p").len(), 1, "v4 tilde id");
        assert_eq!(doc.query_selector_all(root, "div~p").len(), 1, "v5 tilde tag");
        assert_eq!(
            doc.query_selector_all(root, "#a1 + div").len(),
            1,
            "v6 spaced still works"
        );
        assert_eq!(
            doc.query_selector_all(root, "#adjacent>div").len(),
            2,
            "v7 child nospace"
        );
        assert_eq!(
            doc.query_selector_all(root, "#a1+div, #nope").len(),
            1,
            "v8 selector list"
        );
        assert_eq!(
            doc.query_selector_all(root, "#a1:not(#nope)+div").len(),
            1,
            "v9 pseudo then combinator"
        );
    }

    /// R199（js-dom M4）：选择器输入预处理 NUL→U+FFFD（css-syntax §5.3.3 input
    /// preprocessing）。WPT ParentNode-querySelector-escapes：
    /// `testMatched("\u{fffd}", "#\u{0}")` / `testMatched("ab\u{fffd}c", "#ab\u{0}c")`
    /// ——裸 NUL 选择器旧版落进 ident 首字符判定判非法（"not a valid selector"）；
    /// 预处理后 `#<FFFD>` 与 id 的 U+FFFD 正常命中。
    #[test]
    fn zz_r199_nul_preprocessing() {
        let html =
            "<body><span id=\"a\u{FFFD}b\"></span><span id=\"ab\u{FFFD}c\"></span><span id=\"\u{FFFD}\"></span></body>";
        let doc = crate::parse_html(html);
        let root = doc.root();
        // 裸 NUL 选择器不再判非法（selector_is_valid 经预处理）。
        assert!(
            crate::query::selector_is_valid("#a\u{0}b"),
            "R199 raw-NUL id selector valid after preprocessing"
        );
        // 命中 U+FFFD id（与 #\u{FFFD} 转义形态等价——unescape 层同归一）。
        assert_eq!(
            doc.query_selector_all(root, "#a\u{0}b").len(),
            1,
            "R199 raw-NUL matches FFFD id"
        );
        assert_eq!(
            doc.query_selector_all(root, "#ab\u{0}c").len(),
            1,
            "R199 mid-ident raw-NUL matches FFFD id"
        );
        // 无 NUL 选择器零变化（回归守卫）。
        assert_eq!(
            doc.query_selector_all(root, "#a\u{FFFD}b").len(),
            1,
            "R199 plain FFFD unaffected"
        );
        // 裸 `#` + NUL 预处理后 = `#<FFFD>`——非 ASCII ident 字符，**合法**且命中
        // U+FFFD id（test 121 的正断言形态；浏览器同判合法）。
        assert_eq!(
            doc.query_selector_all(root, "#\u{0}").len(),
            1,
            "R199 bare hash + NUL == #FFFD matches FFFD-only id"
        );
    }

    /// R200（js-dom M4）：属性选择器**大小写标志**（CSS Selectors L4
    /// `[attr=value i]`）。WPT ParentNode-querySelector-case-insensitive 的
    /// `input[name*=user i]` 命中 name="User"。
    #[test]
    fn zz_r200_attr_case_flag() {
        let html = "<body><input name=\"User\" id=\"a\"></input><input name=\"other\" id=\"b\"></input><p lang=\"en-US\" id=\"c\"></p></body>";
        let doc = crate::parse_html(html);
        let root = doc.root();
        // *= + i：大小写不敏感子串。
        assert_eq!(
            doc.query_selector_all(root, "input[name*=user i]").len(),
            1,
            "R200 substring ci"
        );
        assert_eq!(
            doc.query_selector(root, "input[name*=user i]"),
            doc.query_selector(root, "#a"),
            "R200 hits the right input"
        );
        // 无标志：敏感（旧值语义零回归）。
        assert_eq!(
            doc.query_selector_all(root, "input[name*=user]").len(),
            0,
            "R200 without flag stays case-sensitive"
        );
        // = + i / ^= + i / $= + i / ~= + i / |= + i 全运算符面。
        assert_eq!(
            doc.query_selector_all(root, "input[name=user i]").len(),
            1,
            "R200 exact ci"
        );
        assert_eq!(
            doc.query_selector_all(root, "input[name^=USE i]").len(),
            1,
            "R200 prefix ci"
        );
        assert_eq!(
            doc.query_selector_all(root, "input[name$=SER i]").len(),
            1,
            "R200 suffix ci"
        );
        assert_eq!(
            doc.query_selector_all(root, "p[lang=en-us i]").len(),
            1,
            "R200 dashmatch exact ci"
        );
        assert_eq!(
            doc.query_selector_all(root, "p[lang|=EN i]").len(),
            1,
            "R200 dashmatch prefix ci"
        );
        // 裸 i 值不是标志（`[name=i]` 匹配字面 "i"——无分隔空白）。
        assert_eq!(
            doc.query_selector_all(root, "input[name=i]").len(),
            0,
            "R200 bare-i value is not a flag"
        );
        // s 标志：显式敏感（恒等于无标志语义）。
        assert_eq!(
            doc.query_selector_all(root, "input[name*=user s]").len(),
            0,
            "R200 s-flag explicit sensitive"
        );
    }

    // ── k132 selector-validity 刀（css-shadow-1 §part/§slotted-pseudo 判据页钉）──
    // 判据页：css/css-shadow/part/pseudo-classes-after-part.html（67 文法键）、
    // part/pseudo-elements-after-part.html（23 键）、slotted-parsing.html（29 键）。
    // 文法面：::part()/::slotted() 后缀状态机 + Query/Supports 双模式 + :host 族。
    use crate::{selector_is_supports_valid, selector_is_valid};

    #[test]
    fn kc5r132_part_grammar_matrix() {
        // 合法基线（判据页 valid 臂主干）。
        for sel in [
            "::part(mypart)",
            "::part(mypart inner)",
            "::part(mypart):hover",
            "::part(mypart):autofill",
            "::part(mypart):future",
            "::part(mypart)::before",
            "::part(mypart)::after",
            "::part(mypart)::highlight(search)",
            "::part(mypart)::view-transition-group(*)",
            "::part(mypart)::marker",
            "::part(mypart)::selection",
        ] {
            assert!(selector_is_valid(sel), "::part valid: {sel}");
        }
        // 后缀禁伪类（结构性/@page/树语境表——判据页 invalid 臂）。
        for sel in [
            "::part(mypart):first-child",
            "::part(mypart):last-of-type",
            "::part(mypart):only-child",
            "::part(mypart):nth-child(2)",
            "::part(mypart):nth-of-type(2n+1)",
            "::part(mypart):empty",
            "::part(mypart):left",
            "::part(mypart):right",
            "::part(mypart):first",
            "::part(mypart):has(a)",
            "::part(mypart):host",
            "::part(mypart):host-context(.x)",
            "::part(mypart):scope",
        ] {
            assert!(!selector_is_valid(sel), "::part forbidden suffix: {sel}");
        }
        // ::part 形态门：裸形/空实参/未闭合/逗号实参非法。
        for sel in ["::part", "::part()", "::part(mypart", "::part(a,b)", "::part([x])"] {
            assert!(!selector_is_valid(sel), "::part shape: {sel}");
        }
    }

    #[test]
    fn kc5r132_part_is_where_forgiving_and_not_strict() {
        // Query 模式：:is()/:where() 宽容——禁形实参丢弃仍合法；:not 恒严格。
        assert!(selector_is_valid("::part(mypart):is(:hover)"));
        assert!(selector_is_valid("::part(mypart):where(:hover)"));
        assert!(
            selector_is_valid("::part(mypart):is(:first-child)"),
            "forgiving empty list valid"
        );
        assert!(selector_is_valid("::part(mypart):is(:hover, :first-child)"));
        assert!(selector_is_valid("::part(mypart):is()"), "empty args valid (forgiving)");
        assert!(selector_is_valid("::part(mypart):not(:hover)"));
        assert!(!selector_is_valid("::part(mypart):not(:first-child)"), ":not strict");
        // Supports 模式：:is()/:where() 递归非宽容（css-conditional-3 §supports-general）。
        assert!(selector_is_supports_valid("::part(mypart):is(:hover)"));
        assert!(!selector_is_supports_valid("::part(mypart):is(:first-child)"));
        assert!(!selector_is_supports_valid("::part(mypart):where(:first-child)"));
        assert!(
            !selector_is_supports_valid("::part(mypart):is()"),
            "empty args strict invalid"
        );
    }

    #[test]
    fn kc5r132_part_pseudo_element_suffix_and_chain_gate() {
        // 后缀伪元素表 + 表外拒 + ::part 链拒（判据页 pseudo-elements-after-part）。
        for sel in [
            "::part(outer)::before",
            "::part(outer)::first-line",
            "::part(outer)::cue",
            "::part(outer)::details-content",
            "::part(outer)::grammar-error",
        ] {
            assert!(selector_is_valid(sel), "::part + pseudo-element: {sel}");
        }
        for sel in [
            "::part(outer)::part(inner)",
            "::part(outer)::notarealpseudoelement",
            "::part(outer)::slotted(*)",
            "::part(outer)::first-line::before",
        ] {
            assert!(!selector_is_valid(sel), "::part suffix reject: {sel}");
        }
        // 链级门：::part 所在复合后不得接组合器。
        assert!(!selector_is_valid("::part(mypart) span"));
        assert!(!selector_is_valid("::part(mypart) > div"));
    }

    #[test]
    fn kc5r132_slotted_grammar_matrix() {
        // 合法：闭合单复合实参 + 宽容 :is/:where + tree-abiding 伪元素 + ::picker()。
        for sel in [
            "::slotted(*)",
            "::slotted(div)",
            "::slotted(.cls#id)",
            "::slotted(*):is(:hover)",
            "::slotted(*):where(:any-thing)",
            "::slotted(*)::before",
            "::slotted(*)::after",
            "::slotted(*)::marker",
            "::slotted(*)::picker(div, p)",
        ] {
            assert!(selector_is_valid(sel), "::slotted valid: {sel}");
        }
        // 非法：裸形/空实参/组合器链/复合后成分/后缀禁伪类/禁伪元素。
        for sel in [
            "::slotted",
            "::slotted()",
            "::slotted(*) span",
            "::slotted(*) > div",
            "::slotted(*).class",
            "::slotted(*)#foo",
            "::slotted(*)[attr]",
            "::slotted(*):hover",
            "::slotted(*):first-child",
            "::slotted(*)::first-line",
            "::slotted(*)::first-letter",
            "::slotted(*)::selection",
            "::slotted(*)::slotted(*)",
            "::slotted(*)::picker",
            "::slotted(*)::notarealpseudoelement",
            "::slotted(*)::part(x)",
        ] {
            assert!(!selector_is_valid(sel), "::slotted reject: {sel}");
        }
        // R159 宽容保留：未闭合实参恒合法零匹配。
        assert!(selector_is_valid("::slotted(foo"), "R159 unclosed lax preserved");
        // 深度感知实参（k132：嵌套伪类实参不被内层闭括号截断）。
        assert!(selector_is_valid("::slotted(:not(.a))"), "nested arg depth-aware");
        assert!(selector_is_supports_valid("::slotted(:not(.a))"));
        // 单冒号老路径 k211 起同制：`:not(:is(.a))` 嵌套函数伪类实参深度感知
        // 配对（原「首个 `)` 截断 → dangling 段拒绝」保守形随勘废，T56 同步）。
        assert!(selector_is_valid(":not(:is(.a))"), "nested arg depth-aware (k211)");
    }

    #[test]
    fn kc5r132_slotted_supports_mode_strict() {
        // Supports 模式：AfterSlotted 域任何伪类拒（:is 也拒——非宽容）。
        assert!(!selector_is_supports_valid("::slotted(*):is(:hover)"));
        assert!(selector_is_supports_valid("::slotted(*)"));
        assert!(selector_is_supports_valid("::slotted(*)::before"));
    }

    #[test]
    fn kc5r132_host_family_grammar_and_zero_match() {
        assert!(selector_is_valid(":host"));
        assert!(selector_is_valid(":host(.a)"));
        assert!(selector_is_valid(":host(div.a)"));
        assert!(selector_is_valid(":host-context(.x)"));
        assert!(selector_is_valid(":host-context(#y:hover)"));
        for sel in [
            ":host()",
            ":host(.a, .b)",
            ":host(.a .b)",
            ":host(.a > .b)",
            ":host-context()",
        ] {
            assert!(!selector_is_valid(sel), "host arg shape: {sel}");
        }
        // 判据页 host-parsing/host-context-parsing invalid 臂（k132 残键账）：
        // 裸 :host-context 非法（闭括号必带）+ 组合器/列表实参形全拒。
        for sel in [
            ":host-context",
            ":host(.a + .b)",
            ":host(.a + .b, #c > #d)",
            ":host(.a, .b)",
            ":host-context(.a + .b)",
            ":host-context(.a + .b, #c > #d)",
            ":host-context(.a, .b)",
        ] {
            assert!(!selector_is_valid(sel), "host judged invalid: {sel}");
            assert!(
                !selector_is_supports_valid(sel),
                "host judged invalid (supports): {sel}"
            );
        }
        // 合法形 supports 通道恒 true（host-parsing valid 臂五通道一致）。
        for sel in [":host", ":host(.a)", ":host-context(.a)"] {
            assert!(selector_is_supports_valid(sel), "host valid supports: {sel}");
        }
        // 语义面：解析恒不匹配（无 shadow 匹配域——querySelector 恒 []不抛）。
        let mut doc = crate::parse_html("<div class=a><p>hi</p></div>");
        let root = doc.root();
        assert_eq!(doc.query_selector_all(root, ":host").len(), 0);
        assert_eq!(doc.query_selector_all(root, ":host(.a)").len(), 0);
        assert_eq!(doc.query_selector_all(root, "::part(mypart)").len(), 0);
        assert_eq!(doc.query_selector_all(root, "::slotted(*)").len(), 0);
        assert_eq!(doc.query_selector_all(root, "div:future").len(), 0);
    }

    #[test]
    fn kc5r132_free_state_regression_guard() {
        // 域外零回归护栏：Free 状态既有文法不变（element-matches/WPT selectors 域）。
        for sel in [
            "div",
            ".cls",
            "#id",
            "div.cls#id[attr=val]:hover",
            "div > p + a ~ span",
            ":is(a, b)",
            ":where(div, p)",
            ":not(.x)",
            "::before",
            "::after",
            "::first-line",
            ":slotted(x)",
            "div::before",
            ":host",
            "*|div",
        ] {
            assert!(selector_is_valid(sel), "free-state unchanged: {sel}");
        }
        // k132 翻转钉：裸 ::slotted 由 lax 合法改为非法（判据页 slotted-parsing）。
        assert!(!selector_is_valid("::slotted"));
    }

    // 刀k402（wptfyi-dom）：XML mime face 限定名选择器——tag/attr local 拆分
    // （thread-local 守卫域内）+ attr 命名 ns 前缀 parse 层拒 + `:is()`/`:where()`
    // forgiving 实参中性化严格门。语料 dom/nodes/ParentNode-querySelector-
    // namespace-tagname-attribute.html 的 8 selector 形（k394 parked 5F）。
    #[test]
    fn zz_k402_qualified_name_selector() {
        // —— validity：strict 门 8 语料形（selector, 期望）——
        let validity = [
            ("coreProperties", true),         // 无前缀 type selector
            ("*|coreProperties", true),       // any-ns type selector
            ("cp|coreProperties", false),     // 未绑定命名前缀 → SyntaxError
            (":is(cp|coreProperties)", true), // forgiving 实参丢弃 → 合法
            ("[lang]", true),                 // 合法（仅无命中）
            ("[*|lang]", true),               // any-ns attr
            ("[xml|lang]", false),            // 命名 ns 前缀 attr → SyntaxError
            (":is([xml|lang])", true),        // forgiving 实参丢弃 → 合法
        ];
        for (sel, want) in validity {
            assert_eq!(crate::query::selector_is_valid_dom_strict(sel), want, "strict {sel}");
        }
        // 中性化只放行实参域——顶层命名前缀仍拒
        assert!(!crate::query::selector_is_valid_dom_strict("cp|coreProperties:is(x)"));
        // 伪类名 CSS ASCII case-insensitive
        assert!(crate::query::selector_is_valid_dom_strict(":IS(cp|coreProperties)"));
        // 未配对 `(` 仍非法
        assert!(!crate::query::selector_is_valid_dom_strict(":is(cp|coreProperties"));

        // —— 匹配：语料 XML 源 + 守卫开（production XML mime face 组合）——
        let xml = "<cp:coreProperties xmlns:cp=\"urn:x\" xml:lang=\"en\" id=\"target\">\
                   <dc:title></dc:title></cp:coreProperties>";
        let mut doc = crate::parse_html_with_scripting_unmaterialized(xml, false);
        doc.apply_empty_ns_markers();
        let root = doc.root();
        crate::query::with_qualified_name_split(|| {
            let hits = doc.query_selector_all(root, "coreProperties");
            assert_eq!(hits.len(), 1, "qualified tag local split");
            let got = doc.get(hits[0]).unwrap();
            let crate::NodeKind::Element(e) = &got.kind else {
                panic!("not an element");
            };
            assert_eq!(e.id.as_deref(), Some("target"), "hit = cp:coreProperties root");
            assert_eq!(doc.query_selector_all(root, "*|coreProperties").len(), 1);
            assert_eq!(
                doc.query_selector_all(root, "COREPROPERTIES").len(),
                1,
                "ascii-case-insensitive local"
            );
            // 无前缀 type selector 按 localName any-ns 语义：dc:title 也命中 title
            assert_eq!(doc.query_selector_all(root, "title").len(), 1);
            assert_eq!(
                doc.query_selector_all(root, "[*|lang]").len(),
                1,
                "any-ns attr local split"
            );
            assert!(
                doc.query_selector_all(root, "[lang]").is_empty(),
                "bare lang must not hit xml:lang"
            );
            // universal 不受扰：html/head/body 解析壳 + cp:coreProperties + dc:title
            assert_eq!(doc.query_selector_all(root, "*").len(), 5, "universal unaffected");
        });
        // —— 守卫缺席负控（guard-off 逐点恒等）：限定名整体比对不拆 ——
        assert!(
            doc.query_selector_all(root, "coreProperties").is_empty(),
            "guard-off: full qualified name miss"
        );
        assert!(
            doc.query_selector_all(root, "[*|lang]").is_empty(),
            "guard-off: xml:lang local miss"
        );

        // —— HTML `<a:b>`（guard-off 面恒等）：全名不拆 ——
        let hdoc = crate::parse_html_with_scripting_unmaterialized("<body><a:b id=\"x\"></a:b></body>", false);
        let hroot = hdoc.root();
        assert!(
            hdoc.query_selector_all(hroot, "b").is_empty(),
            "HTML face keeps qualified name whole"
        );
    }

    #[test]
    fn k564_view_transition_pseudo_grammar_matrix() {
        for sel in [
            "::view-transition",
            ":root::view-transition",
            ".a::view-transition",
            "div ::view-transition",
            "::view-transition-group(*)",
            "::view-transition-image-pair(valid)",
            "::view-transition-old(dashed-ident)",
            "::view-transition-new(\\*)",
            "::view-transition-group(*.class)",
            "::view-transition-group(\\*.class.class)",
            "::view-transition-image-pair(foo.bar.baz)",
            "::view-transition-old(dash-id.dash-id)",
            "::view-transition-new(*.class):only-child",
        ] {
            assert!(selector_is_valid(sel), "view-transition valid: {sel}");
            assert!(selector_is_supports_valid(sel), "view-transition supports valid: {sel}");
        }
        for sel in [
            "::view-transition.a",
            "::view-transition div",
            "::view-transition:hover",
            "::view-transition:only-child",
            ":not(::view-transition)",
            ":has(::view-transition)",
            "::view-transition(*)",
            "::view-transition-group",
            "::view-transition-group()",
            "::view-transition-group(default)",
            "::view-transition-group(unset)",
            "::view-transition-group(foo, bar)",
            "::view-transition-group(foo bar)",
            "::view-transition-group(#bar)",
            "::view-transition-group(*.*)",
            "::view-transition-group(*. cls)",
            "::view-transition-group(*.cls.foo.*)",
            "::view-transition-group(*.cls>cls)",
        ] {
            assert!(!selector_is_valid(sel), "view-transition invalid: {sel}");
        }
    }
}
