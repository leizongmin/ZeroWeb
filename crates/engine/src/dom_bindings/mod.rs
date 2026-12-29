//! P1b 原生 DOM 绑定——替换 polyfill 字符串桥（S1 生产化）。
//!
//! 把 Rust DOM 的 `NodeId` 包装为 V8 对象（`ObjectTemplate` + internal slot[0] 存
//! NodeId），`nodeType`/`tagName` 经原生 accessor getter 直接读 Rust DOM，**不经 shim
//! 字符串桥**（值传递：`v8::Integer`/`v8::String` 原生返回）。
//!
//! - RFC：`docs/specs/p1b-v8-native-bindings-rfc.md`（方案 C 混合 DOM-Node）。
//! - 架构决策：绑定置于 `engine`（拥有 DOM），engine 加 feature-gated `v8` dep；getter
//!   经线程局部 DOM 源（`gc.rs`）读真实 DOM。
//! - 接线：webview `install_native_dom_bindings`（双引擎 default-on，kill-switch 已删 @ R384）；
//!   run_page_scripts 生产接线（live Document 共享 + V8Sandbox 上下文安装）为下一切片。
//!
//! spec：`nodeType` https://dom.spec.whatwg.org/#dom-node-nodetype（Element=1）；
//! `tagName` https://dom.spec.whatwg.org/#dom-element-tagname（HTML 大写）。

// anchor 族批次（wptfyi-css 组 F）：`js_dom_bridge::callbacks` 宿主回调
//（`__zw_anchor_normalize_decl`/`__zw_anchor_computed`/`__zw_anchor_func_check`）
// 与 `CSS.supports` decl_supported 臂同源复用——crate 内可见即可。
pub(crate) mod anchor_props;

// background 批次（wptfyi-css k38400）：`__zw_style_shorthand_expand`/
// `__zw_style_shorthand_reconstruct` 分派臂同源复用——crate 内可见即可。
pub(crate) mod background_cssom;
// box-shadow 写面门（wptfyi-css k38420 F-B/F-C）：单属性严格文法＋canonical
// 串化单源。
pub(crate) mod box_shadow_cssom;
// border 批次（wptfyi-css k38412 F-A）：border 家族简写展开/读重组单源。
pub(crate) mod border_cssom;
pub(crate) mod css_style_declaration;
mod custom_elements;
mod dataset;
mod document;
mod dom_exception;
mod dom_token_list;
mod element;
mod event;
mod event_target;
mod factories;
mod gc;

// grid 批次（wptfyi-css DC-2）：`js_dom_bridge::callbacks` 宿主回调
//（`__zw_grid_normalize_decl`/`__zw_style_supported_prop`）与 native setter 同源
// 复用——crate 内可见即可，不外泄 API 面。
pub(crate) mod grid_cssom;
pub(crate) mod grid_lanes_cssom;
mod html_element;
mod namednodemap;
mod node;
pub(crate) mod position_area;

use std::cell::RefCell;
use std::rc::Rc;

use zero_dom::{Document, NodeId};

// s151：compatMode 字符串求值导出（js_dom_bridge `__zw_get_compat_mode` 桥消费——
// shim headless 通道 document.compatMode 真值化）。
pub(crate) use document::document_compat_mode_string;

// gc 的线程局部访问器（crate-private）。
// R3116/R3117：NNM + EventTarget 相关 gc 助手（cache/cached/namednodemap_template_local/
// set_namednodemap_template + add_listener/listeners_local/remove_listener）迁对应子模块，不再于此导入。
// R3119/R3120：Node/Element 全部 getter/invoke 迁子模块，with_dom/with_dom_mut 用者随之移出，
// 仅 slot 映射助手（cache/cached/encode/decode/node_exists/element_template_local + 模板/DOM 源 setter）留此。
use gc::{
    cache_native_element, cached_native_element, decode_node_id, drop_cached_native_element, element_template_local,
    encode_node_id, node_exists, set_dom_source, set_element_template, upgrade_node_id, with_dom,
};

// R384（js-dom M5 收尾）：kill-switch `ZW_NATIVE_DOM` env 与 `install_dom_bindings_if_enabled`
// 门控已删——双引擎 default-on 后原生绑定是唯一生产路径（DC-1；用户 2026-08-19/30 批复）。
/// 从 HTML 文本解析 `Document` + 安装原生绑定（webview 接线封装 parse）。
///
/// 供 webview `run_page_scripts` 经 `Sandbox::install_native_bindings` escape-hatch 调用，
/// 避免 webview 直接依赖 `zero_dom`——Document 创建封装于 engine。read-only 快照
/// （re-parse 入参 html；不随页面 mutation 同步，写入切片后续）。
pub fn install_dom_bindings_from_html(scope: &mut v8::PinScope, ctx: v8::Local<v8::Context>, html: &str) {
    let dom = Rc::new(RefCell::new(zero_dom::parse_html(html)));
    // 惰性刷新登记与本源同 HTML——装入即同代，清登记免后续双 parse。
    clear_pending_dom_refresh();
    install_dom_bindings(scope, ctx, dom);
}

/// R3334：清空原生 DOM 绑定的全部线程局部状态（DOM 源 + ObjectTemplate 缓存 + 对象身份映射）。
///
/// 供 [`zero_webview::WebView`] 在 `native_dom=true` 时于 Drop 调用——V8 `Isolate` 随 WebView 销毁，
/// 但线程局部仍持指向**已销毁 Isolate** 的 `v8::Global`/`v8::Weak` Handle；同线程建第二个 native WebView
/// 时 getter 经线程局部读到旧 Handle → `v8::handle.rs "Handle hosted by disposed Isolate"` panic
///（R3332 实测定位，多标签生产 = 多 WebView 同进程）。本函数 Drop 时清空，使下一个 WebView 干净启动。
///
/// 默认关路径（`native_dom=false`）不调本函数——shim 无 Rust↔V8 Handle 生命周期耦合，零回归。
pub fn reset_native_state() {
    gc::reset();
    clear_pending_dom_refresh();
    NATIVE_STATE_GEN.with(|epoch| epoch.set(epoch.get() + 1));
}

// S-B.0（native-dom-routing-rfc §5.1 B-0）：pending-aware attr 读源注入面
//（element.rs 定义，本层 re-export 供 js_worker bootstrap 注入）。
pub use element::{set_identity_bridge_maps, set_mutation_record_sink, set_pending_attr_read_source};

/// 线程局部绑定状态代际（R384，js-dom M5）——每次 [`reset_native_state`] 递增。
///
/// M5 flip 后同线程多 WebView 全部 native：V8 模板/身份缓存线程局部（gc.rs）持有的
/// `Global` Handle 绑定**创建它的 Isolate**——WebView B install 时若缓存还是 WebView A
/// 的 Isolate 产物，`Local::new(scope, old_global)` 即 "Handle hosted by disposed
/// Isolate" panic（webview cache_storage/indexed_db_owner 双 WebView 共存测试实测）。
/// WebView 侧持自身见过的代际：install 前代际不符 → 先 reset 再装（旧 Isolate 的缓存
/// 清掉、当前 Isolate 重建）；代际相符 → 缓存复用（同 WebView 跨 execute 的对象 identity
/// 语义保留，R3107/R3117 断言面）。
///
/// 代际计数本身也须线程局部（原 `AtomicU64` 进程共享版在并行 runner 下破防）：
/// 它守护的缓存是 thread_local，Drop 又只在 WebView 拥有线程执行（`WebView` !Send、
/// js_worker 单线程）——计数跨线程共享时，别的线程 Drop 的 bump 会让本线程在跑案
/// 的下一次 install 误判「缓存属于已销毁 Isolate」走 reset+全量重装，打碎在跑案
/// JS 已捕获对象的模板/身份映射（实测 label clicking 案 `cloneNode is not a
/// function` 6 子测确定性 Fail）。全部调用方（webview install/Drop、js_worker
/// 换代）都在对应线程内读写，thread_local 语义即正确语义。
pub fn state_generation() -> u64 {
    NATIVE_STATE_GEN.with(std::cell::Cell::get)
}

/// R384 快路径：仅刷新线程局部 DOM 源（`Rc` 交换，ns 级）——不重建模板/不重注册全局。
///
/// WebView 每 `execute_script` 前调 install 的原语义中，模板重建是主要开销（M5 flip 后
/// 每次 install 都跑，webview_render/load 系微基准 2-4× 退化实测）。代际相符时（同一
/// Isolate、绑定已装）调用方改走本函数：live Document 指针照常刷新（getter 读当前文档），
/// 模板与全局复用首次 install 产物。
pub fn refresh_dom_source(dom: Rc<RefCell<Document>>) {
    gc::set_dom_source(dom);
}

/// R386（js-dom 多进程 worker 路径）：从 HTML 文本刷新线程局部 DOM 源（封装 parse）。
///
/// worker 沙箱（tab_js_worker / renderer js_worker）的 DOM 真相是快照字符串，快照换代
/// 时经本函数重建 `Document` 并 `Rc` 交换——同 [`refresh_dom_source`] 但不要求调用方
/// 依赖 `zero_dom`（镜像 [`install_dom_bindings_from_html`] 的依赖边界理由）。
pub fn refresh_dom_source_from_html(html: &str) {
    gc::set_dom_source(Rc::new(RefCell::new(zero_dom::parse_html(html))));
}

// TLS 去 Drop 包装：带 dtor 的 thread_local! 每个 Android 上耗一个 pthread_key
//（bionic PTHREAD_KEYS_MAX=128 已耗尽 → std rtabort SIGABRT）；状态随线程
//（≈进程）生命周期结束由 OS 回收，语义不变。
type TlsMemo<T> = std::mem::ManuallyDrop<Option<T>>;

thread_local! {
    /// 惰性 DOM 源刷新（perf-mem bilibili 装载轮）：worker 快照换代本应每代
    /// `refresh_dom_source_from_html` 全量 parse 170KB HTML（装载期 ~10 次快照
    /// × ~15ms ≈ 150ms）。defer 形式只存文本；下一次 `gc::with_dom`/`with_dom_mut`
    /// 进入时才 parse 换入——两次换代间无原生绑定读时零 parse 成本，有读时读前
    /// 刷新（语义与 eager 逐位一致）。`reset()` 清空（复位后读回落 None 旧行为）；
    /// `install_dom_bindings_from_html` 装入时清空（同 HTML 双 parse 免除）。
    static PENDING_DOM_HTML: std::cell::RefCell<TlsMemo<String>> = const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// 惰性 DOM 源刷新的登记侧（见 [`PENDING_DOM_HTML`]）。kill-switch
/// `ZW_DOM_LAZY_REFRESH=0` 时由调用方回退 eager 路径，本函数不被调用。
pub fn defer_dom_source_refresh(html: impl Into<String>) {
    PENDING_DOM_HTML.with(|c| **c.borrow_mut() = Some(html.into()));
}

/// 进入原生 DOM 源访问前消费待刷新文本（无待刷/已同源零成本）。
pub(crate) fn take_pending_dom_refresh() -> Option<String> {
    // 显式 mem::take 到内层 Option（`.take()` 方法会静默命中 ManuallyDrop::take——
    // 掏走包装值后槽位留 undefined 态，后续读 UB）。
    PENDING_DOM_HTML.with(|c| std::mem::take(&mut **c.borrow_mut()))
}

/// 清空待刷新登记（`reset` / install 装入时调用——装入即同源，双 parse 免除）。
pub(crate) fn clear_pending_dom_refresh() {
    PENDING_DOM_HTML.with(|c| **c.borrow_mut() = None);
}

/// 在当前原生 DOM 源上执行只读闭包（未安装/已复位返回 `None`）。
///
/// 宿主查询回调（如 `__zw_script_selector_at`）复用 worker 快照换代时
/// [`refresh_dom_source_from_html`] 已解析的 Document，避免 `with_query_view_doc`
/// 在每次快照换代后再次 parse 整页 HTML。
pub(crate) fn with_native_dom<R>(f: impl FnOnce(&zero_dom::Document) -> R) -> Option<R> {
    gc::with_dom(f)
}

thread_local! {
    /// 见 [`state_generation`] 文档注：守护 thread_local 模板缓存的同线程代际计数。
    static NATIVE_STATE_GEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// 安装原生 DOM 绑定到指定 V8 上下文。
///
/// - 注入 DOM 源（线程局部，供 getter 读）。
/// - 创建 Element `ObjectTemplate`（internal_field_count=1 + `nodeType`/`tagName`
///   accessor getter），缓存供工厂实例化。
/// - 注册全局工厂 `__zw_native_element_for_id(idStr)`：`get_element_by_id` 解析 →
///   NodeId → 创建/查找 native element 对象（NodeId↔对象身份映射）。
///
/// 幂等：重复调用重置 DOM 源 + 模板（导航/重载场景）。
///
/// **单文件 ≤ 2000 行**：本模块仅首组 getter（nodeType/tagName），后续属性族按 RFC §4
/// S1 只读 / S2 写入拆分扩展（element.rs / document.rs 等子模块）。
pub fn install_dom_bindings(scope: &mut v8::PinScope, ctx: v8::Local<v8::Context>, dom: Rc<RefCell<Document>>) {
    // 1. DOM 源注入（getter 经线程局部读真实 DOM，不经序列化 HTML 串）。
    set_dom_source(dom);

    // 2. Element ObjectTemplate：internal slot[0] 存 NodeId + 只读属性 accessor + 方法。
    // 注意：accessor getter / FunctionTemplate 回调须为 ZST fn **项**（UnitType，size=0），
    // 不能 cast 成 fn 指针（size=8，触发 v8 UnitValue size_must_be_0），故逐成员注册。
    let tmpl = v8::ObjectTemplate::new(scope);
    tmpl.set_internal_field_count(1);
    // spec 只读属性 accessor（状态经 gc.rs 线程局部，镜像 HOST_CALLBACKS）。
    if let Some(k) = v8::String::new(scope, "nodeType") {
        tmpl.set_accessor(k.into(), node::native_node_type_getter);
    }
    if let Some(k) = v8::String::new(scope, "tagName") {
        tmpl.set_accessor(k.into(), element::native_tag_name_getter);
    }
    // S-A.1 身份桥（native-dom-routing-rfc §3 混合分派）：`__zwShimSel` getter——
    // 本元素 shim 身份域唯一选择器（unique_selector_for_node），未迁移 API 面的
    // shim wire 回落分派键。
    if let Some(k) = v8::String::new(scope, "__zwShimSel") {
        tmpl.set_accessor(k.into(), element::native_shim_sel_getter);
    }
    // S-C.2 身份桥：__zwHandle/__zwSelector getter（shim 互操作面，RFC §6.2）。
    if let Some(k) = v8::String::new(scope, "__zwHandle") {
        tmpl.set_accessor(k.into(), element::native_identity_handle_getter);
    }
    if let Some(k) = v8::String::new(scope, "__zwSelector") {
        tmpl.set_accessor(k.into(), element::native_identity_selector_getter);
    }
    // R3165 `namespaceURI` getter（spec `dom-node-namespaceuri`）：元素命名空间 URI 字符串
    //（空 namespace → null）。闭合 R3163 限制②，使 namespace 检查经原生可达。
    if let Some(k) = v8::String::new(scope, "namespaceURI") {
        tmpl.set_accessor(k.into(), element::native_namespace_uri_getter);
    }
    if let Some(k) = v8::String::new(scope, "nodeName") {
        tmpl.set_accessor(k.into(), node::native_node_name_getter);
    }
    if let Some(k) = v8::String::new(scope, "ownerDocument") {
        tmpl.set_accessor(k.into(), node::native_owner_document_getter);
    }
    if let Some(k) = v8::String::new(scope, "id") {
        tmpl.set_accessor_with_setter(k.into(), element::native_id_getter, element::native_id_setter);
    }
    if let Some(k) = v8::String::new(scope, "className") {
        tmpl.set_accessor_with_setter(
            k.into(),
            element::native_class_name_getter,
            element::native_class_name_setter,
        );
    }
    // R3155 `tabIndex` getter/setter（spec HTML `tabIndex`，`tabindex` content 反射 long）：a11y 焦点序
    // 核心属性——getter 解析 content 属性为 i32（缺省/非法 → -1，headless 简化），setter 经 ToInt32
    // 强转写回。补充 R3148 焦点工作（focus/blur + activeElement）。
    if let Some(k) = v8::String::new(scope, "tabIndex") {
        tmpl.set_accessor_with_setter(
            k.into(),
            element::native_tab_index_getter,
            element::native_tab_index_setter,
        );
    }
    // R3156 `hidden` getter/setter（spec HTML `hidden`，content 反射 boolean）：条件显隐组件高频——
    // getter 属性在且非 `"until-found"` → true，setter 经 ToBoolean 强转 set `""` / remove。
    if let Some(k) = v8::String::new(scope, "hidden") {
        tmpl.set_accessor_with_setter(k.into(), element::native_hidden_getter, element::native_hidden_setter);
    }
    // R3167 `contentEditable`（枚举反射，setter 非法值抛 SyntaxError）+ `isContentEditable`（继承走查）
    // + `spellcheck`（带继承 boolean）——富文本编辑器核心 contenteditable API + 拼写检查开关。
    if let Some(k) = v8::String::new(scope, "contentEditable") {
        tmpl.set_accessor_with_setter(
            k.into(),
            element::native_content_editable_getter,
            element::native_content_editable_setter,
        );
    }
    if let Some(k) = v8::String::new(scope, "isContentEditable") {
        tmpl.set_accessor(k.into(), element::native_is_content_editable_getter);
    }
    if let Some(k) = v8::String::new(scope, "spellcheck") {
        tmpl.set_accessor_with_setter(
            k.into(),
            element::native_spellcheck_getter,
            element::native_spellcheck_setter,
        );
    }
    // R3157 通用字符串反射属性（spec HTML title/lang/accessKey）：IDL 名经 to_ascii_lowercase 映射
    // content 属性名（accessKey→accesskey，余 identity）。共用 [`element::native_string_reflected_getter`/
    // `_setter`]（经 accessor name 分派 + 复用 read/write_reflected_attr，零 per-attr 逻辑）。
    // `dir` 不在此列——其为 enumerated attribute，getter 需规范化 + invalid/missing→空串（见下专用注册）。
    for prop in ["title", "lang", "accessKey"] {
        if let Some(k) = v8::String::new(scope, prop) {
            tmpl.set_accessor_with_setter(
                k.into(),
                element::native_string_reflected_getter,
                element::native_string_reflected_setter,
            );
        }
    }
    // `dir`（spec HTML enumerated attribute，关键字 ltr/rtl/auto）：getter 经 [`element::native_dir_getter`]
    // 规范化（case-insensitive 命中→小写，invalid/missing→空串）；setter 复用 plain 字符串反射 setter
    // （ToString；dir 非 LegacyNull）。闭合 R3185 已知限制①。spec `dom-dir`。
    if let Some(k) = v8::String::new(scope, "dir") {
        tmpl.set_accessor_with_setter(
            k.into(),
            element::native_dir_getter,
            element::native_string_reflected_setter,
        );
    }
    // R3157 `inert` getter/setter（spec HTML `inert`，content 反射 boolean）：modal 背景子树非交互高频——
    // getter 属性在 → true（无 until-found，区别 hidden），setter 经 ToBoolean 强转 set `""` / remove。
    if let Some(k) = v8::String::new(scope, "inert") {
        tmpl.set_accessor_with_setter(k.into(), element::native_inert_getter, element::native_inert_setter);
    }
    // R3158 `draggable` getter/setter（spec HTML `draggable`，enumerated content 反射 boolean）：DnD 高频——
    // 第四种反射子类型（enumerated-boolean，content 取 `"true"`/`"false"` 字面值，区别 pure-boolean 空串
    // 存在性）。getter 值 == `"true"` → true 余 false，setter 经 ToBoolean 写字面串。
    if let Some(k) = v8::String::new(scope, "draggable") {
        tmpl.set_accessor_with_setter(
            k.into(),
            element::native_draggable_getter,
            element::native_draggable_setter,
        );
    }
    // R3153/R3154 aria* / role 反射属性（spec WAI-ARIA IDL reflection）：`el.ariaLabel`↔`aria-label`、
    // `el.role`↔`role` 等。共用 [`element::native_aria_reflected_getter`/`_setter`]（经 accessor name
    // 分派 + [`element::idl_to_attr`] 转 content 属性名）。注册标准 ARIA IDL 集（global + widget + value
    // 族，~47 属性——a11y reflection 实质完整；[`element::idl_to_attr`] 机械转所有 aria* 名，低风险扩列）。
    for prop in [
        "role",
        // 标签 / 描述。
        "ariaLabel",
        "ariaLabelledBy",
        "ariaDescribedBy",
        "ariaDescription",
        "ariaDetails",
        // 全局状态 / 关系。
        "ariaHidden",
        "ariaDisabled",
        "ariaCurrent",
        "ariaHasPopup",
        "ariaControls",
        "ariaOwns",
        "ariaFlowTo",
        "ariaLive",
        "ariaAtomic",
        "ariaBusy",
        "ariaRelevant",
        "ariaInvalid",
        "ariaErrorMessage",
        "ariaKeyShortcuts",
        "ariaRoleDescription",
        "ariaBrailleLabel",
        "ariaBrailleRoleDescription",
        "ariaGrabbed",
        "ariaDropEffect",
        // widget 状态。
        "ariaPressed",
        "ariaSelected",
        "ariaChecked",
        "ariaExpanded",
        "ariaModal",
        "ariaMultiLine",
        "ariaMultiSelectable",
        "ariaOrientation",
        "ariaSort",
        "ariaAutoComplete",
        "ariaReadOnly",
        "ariaRequired",
        "ariaPlaceholder",
        "ariaLevel",
        // value 族（slider / progress / spinbutton）。
        "ariaValueNow",
        "ariaValueMin",
        "ariaValueMax",
        "ariaValueText",
        // 集合 / size-pos（list / grid / tree / tab）。
        "ariaSetSize",
        "ariaPosInSet",
        "ariaRowCount",
        "ariaRowIndex",
        "ariaColCount",
        "ariaColIndex",
        "ariaRowSpan",
        "ariaColSpan",
    ] {
        if let Some(k) = v8::String::new(scope, prop) {
            tmpl.set_accessor_with_setter(
                k.into(),
                element::native_aria_reflected_getter,
                element::native_aria_reflected_setter,
            );
        }
    }
    // R3145 `classList` getter（spec `dom-element-classlist`）：返元素 class 集合 DOMTokenList
    //（live，同元素返同对象——gc.rs DOMTOKENLIST_OBJECTS 缓存；internal slot[0] = owner element NodeId）。
    if let Some(k) = v8::String::new(scope, "classList") {
        tmpl.set_accessor(k.into(), dom_token_list::native_class_list_getter);
    }
    // R3151 `style` getter（spec `dom-element-style`）：返元素内联样式 CSSStyleDeclaration
    //（live，同元素返同对象——gc.rs STYLE_OBJECTS 缓存；cssText/length/item/getPropertyValue/setProperty/
    // removeProperty + named-property-handler 拦 camelCase 动态属性）。
    if let Some(k) = v8::String::new(scope, "style") {
        tmpl.set_accessor(k.into(), css_style_declaration::native_style_getter);
    }
    // R3152 `dataset` getter（spec `dom-dataset`）：返 data-* 属性 camelCase 键 DOMStringMap
    //（live，同元素返同对象——gc.rs DATASET_OBJECTS 缓存；named-property-handler 拦 camelCase ↔ data-* 属性）。
    if let Some(k) = v8::String::new(scope, "dataset") {
        tmpl.set_accessor(k.into(), dataset::native_dataset_getter);
    }
    // `children` getter（spec `dom-parentnode-children`）：元素**子元素**（跳过文本/注释）
    // → V8 Array of native 对象（文档序）。
    if let Some(k) = v8::String::new(scope, "children") {
        tmpl.set_accessor(k.into(), element::native_children_getter);
    }
    // `textContent` getter/setter（spec `dom-node-textcontent`）：读=子树文本拼接；写=清子 + 文本节点。
    if let Some(k) = v8::String::new(scope, "textContent") {
        tmpl.set_accessor_with_setter(
            k.into(),
            node::native_text_content_getter,
            node::native_text_content_setter,
        );
    }
    // `childNodes` getter（spec `dom-node-childnodes`）：**全部子节点**（含文本/注释）→ V8 Array of
    // native 对象。区别于 `children`（仅元素）——解锁 R3103 textContent 写的文本节点可见性。
    // 文本/注释节点包同一模板：nodeType(3/8)/nodeName(#text/#comment)/textContent(=data) 经
    // 既有 node-type-aware getter 正确返回。
    if let Some(k) = v8::String::new(scope, "childNodes") {
        tmpl.set_accessor(k.into(), node::native_child_nodes_getter);
    }
    // `nodeValue` getter/setter（spec `dom-node-nodevalue`）：读=Text/Comment/PI=data，其余=null；
    // 写=Text/Comment/PI 改 content/data（`Document::set_node_value`），其余 no-op（spec）。
    if let Some(k) = v8::String::new(scope, "nodeValue") {
        tmpl.set_accessor_with_setter(k.into(), node::native_node_value_getter, node::native_node_value_setter);
    }
    // `ProcessingInstruction.target`/`.data`（spec `dom-processinginstruction`）：PI 专用，注册于共享
    // 模板（仅 PI 节点返值，非 PI → undefined/空）。R7 createProcessingInstruction 配套。
    if let Some(k) = v8::String::new(scope, "target") {
        tmpl.set_accessor(k.into(), node::native_pi_target_getter);
    }
    if let Some(k) = v8::String::new(scope, "data") {
        tmpl.set_accessor(k.into(), node::native_pi_data_getter);
    }
    // spec 方法（FunctionTemplate，args.this 读 NodeId）：getAttribute / hasAttribute /
    // setAttribute / removeAttribute。ObjectTemplate::set 须传 **Template**（非 Function 实例）——
    // FunctionTemplate 是 Template，实例化时各对象共享，args.this() 取回实例。
    let get_attr_tmpl = v8::FunctionTemplate::builder(element::native_get_attribute_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "getAttribute") {
        tmpl.set(k.into(), get_attr_tmpl.into());
    }
    let has_attr_tmpl = v8::FunctionTemplate::builder(element::native_has_attribute_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "hasAttribute") {
        tmpl.set(k.into(), has_attr_tmpl.into());
    }
    let set_attr_tmpl = v8::FunctionTemplate::builder(element::native_set_attribute_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "setAttribute") {
        tmpl.set(k.into(), set_attr_tmpl.into());
    }
    let rm_attr_tmpl = v8::FunctionTemplate::builder(element::native_remove_attribute_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "removeAttribute") {
        tmpl.set(k.into(), rm_attr_tmpl.into());
    }
    // R3146 element.toggleAttribute(name, force?)（spec `dom-element-toggleattribute`）：切换属性存在性，
    // 返切换后是否在。补全 attribute 族（getAttribute/hasAttribute/setAttribute/removeAttribute/toggleAttribute）。
    let toggle_attr_tmpl = v8::FunctionTemplate::builder(element::native_toggle_attribute_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "toggleAttribute") {
        tmpl.set(k.into(), toggle_attr_tmpl.into());
    }
    // R3150 element.hasAttributes() / getAttributeNames()（spec `dom-element-hasattributes` /
    // `-getattributenames`）：是否有任意属性 / 全部属性名（文档序 Array）。attribute 族收尾。
    let has_attrs_tmpl = v8::FunctionTemplate::builder(element::native_has_attributes_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "hasAttributes") {
        tmpl.set(k.into(), has_attrs_tmpl.into());
    }
    let attr_names_tmpl = v8::FunctionTemplate::builder(element::native_get_attribute_names_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "getAttributeNames") {
        tmpl.set(k.into(), attr_names_tmpl.into());
    }
    // element 子树作用域查询（spec `dom-parentnode-queryselector(-all)`）：`args.this()` 取
    // 元素 NodeId 作 root，**仅后代**（排除元素自身，见 [`element::native_element_query_selector_invoke`]）。
    let eqs_tmpl = v8::FunctionTemplate::builder(element::native_element_query_selector_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "querySelector") {
        tmpl.set(k.into(), eqs_tmpl.into());
    }
    let eqsa_tmpl = v8::FunctionTemplate::builder(element::native_element_query_selector_all_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "querySelectorAll") {
        tmpl.set(k.into(), eqsa_tmpl.into());
    }
    // R3140 element.matches(selector) / element.closest(selector)（spec `dom-element-matches` /
    // `-closest`）：本元素/祖先链复合选择器匹配 → bool / native 元素或 null。事件代理/框架高频。
    let matches_tmpl = v8::FunctionTemplate::builder(element::native_element_matches_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "matches") {
        tmpl.set(k.into(), matches_tmpl.into());
    }
    let closest_tmpl = v8::FunctionTemplate::builder(element::native_element_closest_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "closest") {
        tmpl.set(k.into(), closest_tmpl.into());
    }
    // spec 树 mutation 方法（`args.this()` = parent NodeId，参为 native element 对象读 internal slot）：
    // appendChild / insertBefore / removeChild。Document 写经 with_dom_mut。
    let append_tmpl = v8::FunctionTemplate::builder(node::native_append_child_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "appendChild") {
        tmpl.set(k.into(), append_tmpl.into());
    }
    let insert_before_tmpl = v8::FunctionTemplate::builder(node::native_insert_before_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "insertBefore") {
        tmpl.set(k.into(), insert_before_tmpl.into());
    }
    let remove_child_tmpl = v8::FunctionTemplate::builder(node::native_remove_child_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "removeChild") {
        tmpl.set(k.into(), remove_child_tmpl.into());
    }
    // `replaceChild(newChild, oldChild)`（spec `dom-node-replace-child`）——补全树 mutation 集
    //（appendChild/insertBefore/removeChild/replaceChild）。成功返 oldChild（spec）。
    let replace_child_tmpl = v8::FunctionTemplate::builder(node::native_replace_child_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "replaceChild") {
        tmpl.set(k.into(), replace_child_tmpl.into());
    }
    // R3142 `element.remove()`（spec `dom-childnode-remove`，自移除——ChildNode mixin，高频现代 DOM API）。
    let remove_tmpl = v8::FunctionTemplate::builder(node::native_element_remove_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "remove") {
        tmpl.set(k.into(), remove_tmpl.into());
    }
    // R3143 `element.prepend/append/before/after/replaceWith`（spec ParentNode.prepend/append +
    //    ChildNode.before/after/replaceWith，现代插入/替换族，variadic 节点+字符串）。
    let prepend_tmpl = v8::FunctionTemplate::builder(node::native_element_prepend_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "prepend") {
        tmpl.set(k.into(), prepend_tmpl.into());
    }
    let append_tmpl = v8::FunctionTemplate::builder(node::native_element_append_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "append") {
        tmpl.set(k.into(), append_tmpl.into());
    }
    let before_tmpl = v8::FunctionTemplate::builder(node::native_element_before_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "before") {
        tmpl.set(k.into(), before_tmpl.into());
    }
    let after_tmpl = v8::FunctionTemplate::builder(node::native_element_after_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "after") {
        tmpl.set(k.into(), after_tmpl.into());
    }
    let replace_with_tmpl = v8::FunctionTemplate::builder(node::native_element_replace_with_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "replaceWith") {
        tmpl.set(k.into(), replace_with_tmpl.into());
    }
    // R3146 element.insertAdjacentElement(position, element) / insertAdjacentText(position, string)
    //（spec `dom-element-insertadjacent*`）：按 position（beforebegin/afterbegin/beforeend/afterend）
    // 相对 this 插入既有节点 / 字面文本节点。补全 adjacent 族（insertAdjacentHTML R3123 + 本轮）。
    let iae_tmpl = v8::FunctionTemplate::builder(node::native_element_insert_adjacent_element_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "insertAdjacentElement") {
        tmpl.set(k.into(), iae_tmpl.into());
    }
    let iat_tmpl = v8::FunctionTemplate::builder(node::native_element_insert_adjacent_text_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "insertAdjacentText") {
        tmpl.set(k.into(), iat_tmpl.into());
    }
    // S4 EventTarget（spec `dom-eventtarget-add-event-listener` 等）：addEventListener /
    // removeEventListener / dispatchEvent 原生——监听器存线程局部（gc.rs LISTENERS，键=(NodeId
    // ffi, 事件类型)），dispatchEvent 在当前 scope 复活 Local 调用（不冒泡，最小切片）。
    let add_evt_tmpl = v8::FunctionTemplate::builder(event_target::native_add_event_listener_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "addEventListener") {
        tmpl.set(k.into(), add_evt_tmpl.into());
    }
    let rm_evt_tmpl = v8::FunctionTemplate::builder(event_target::native_remove_event_listener_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "removeEventListener") {
        tmpl.set(k.into(), rm_evt_tmpl.into());
    }
    let disp_evt_tmpl = v8::FunctionTemplate::builder(event_target::native_dispatch_event_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "dispatchEvent") {
        tmpl.set(k.into(), disp_evt_tmpl.into());
    }
    // R3147 element.click()（spec `dom-element-click`）：派发合成 click MouseEvent（bubbles+cancelable），
    // 复用 dispatchEvent 三阶段派发核心（dispatch_event_impl）。程序化 click 高频（表单提交/下载链接/按钮激活）。
    let click_tmpl = v8::FunctionTemplate::builder(event_target::native_element_click_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "click") {
        tmpl.set(k.into(), click_tmpl.into());
    }
    // R3148 element.focus() / element.blur()（spec `dom-element-focus` / `-blur`）：焦点更新/失焦步骤——
    // 派发非冒泡 focus/blur 事件 + 追踪 document.activeElement（gc.rs ACTIVE_ELEMENT）。polyfill 旧不派发
    // focus/blur 事件为已知限制，native 闭合之。
    let focus_tmpl = v8::FunctionTemplate::builder(event_target::native_element_focus_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "focus") {
        tmpl.set(k.into(), focus_tmpl.into());
    }
    let blur_tmpl = v8::FunctionTemplate::builder(event_target::native_element_blur_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "blur") {
        tmpl.set(k.into(), blur_tmpl.into());
    }
    // R3110 节点导航 getter（spec `dom-node-parent-node` 等 / `dom-node-has-child-nodes`）：
    // parentNode / firstChild / lastChild / nextSibling / previousSibling → native 节点或 null；
    // hasChildNodes() → bool。读 Document 树关系（`with_dom`），结果包 native 节点对象。
    if let Some(k) = v8::String::new(scope, "parentNode") {
        tmpl.set_accessor(k.into(), node::native_parent_node_getter);
    }
    if let Some(k) = v8::String::new(scope, "firstChild") {
        tmpl.set_accessor(k.into(), node::native_first_child_getter);
    }
    if let Some(k) = v8::String::new(scope, "lastChild") {
        tmpl.set_accessor(k.into(), node::native_last_child_getter);
    }
    if let Some(k) = v8::String::new(scope, "nextSibling") {
        tmpl.set_accessor(k.into(), node::native_next_sibling_getter);
    }
    if let Some(k) = v8::String::new(scope, "previousSibling") {
        tmpl.set_accessor(k.into(), node::native_previous_sibling_getter);
    }
    let hcn_tmpl = v8::FunctionTemplate::builder(node::native_has_child_nodes_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "hasChildNodes") {
        tmpl.set(k.into(), hcn_tmpl.into());
    }
    // R3112 `attributes` getter（spec `dom-element-attributes`）：返元素属性集合 NamedNodeMap
    //（live，同元素返同对象——gc.rs NAMEDNODEMAP_OBJECTS 缓存；internal slot[0] = owner element NodeId）。
    if let Some(k) = v8::String::new(scope, "attributes") {
        tmpl.set_accessor(k.into(), namednodemap::native_attributes_getter);
    }
    // R3113 `innerHTML` / `outerHTML` getter + R3123 setter（spec `dom-element-innerhtml` / `-outerhtml`）：
    // 读=子节点 outer_html 拼接 / 本元素 outer_html；写=解析 HTML 片段清子替换（innerHTML）或整体
    // 替换自身（outerHTML）。setter 复用 `js_dom_bridge` fragment parse，经 with_dom_mut 写 live DOM。
    if let Some(k) = v8::String::new(scope, "innerHTML") {
        tmpl.set_accessor_with_setter(
            k.into(),
            element::native_inner_html_getter,
            element::native_inner_html_setter,
        );
    }
    if let Some(k) = v8::String::new(scope, "outerHTML") {
        tmpl.set_accessor_with_setter(
            k.into(),
            element::native_outer_html_getter,
            element::native_outer_html_setter,
        );
    }
    // R3114 `cloneNode(deep)`（spec `dom-node-clonenode`）：复用 `Document::clone_node`（克隆元素+属性，
    // deep 递归子树）；返新 native 元素（未挂载）。
    let clone_tmpl = v8::FunctionTemplate::builder(node::native_clone_node_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "cloneNode") {
        tmpl.set(k.into(), clone_tmpl.into());
    }
    // R3115 `contains(node)`（spec `dom-node-contains`）：node 是否为本元素或其后代
    //（含自身：`el.contains(el)===true`）；walk parent 链。
    let contains_tmpl = v8::FunctionTemplate::builder(node::native_contains_invoke).build(scope);
    if let Some(k) = v8::String::new(scope, "contains") {
        tmpl.set(k.into(), contains_tmpl.into());
    }
    set_element_template(scope, tmpl);

    // R3112 NamedNodeMap ObjectTemplate（element.attributes 集合）——R3116 拆到 namednodemap 子模块。
    namednodemap::build_and_cache_template(scope);

    // R3145 DOMTokenList ObjectTemplate（element.classList 集合）——dom_token_list 子模块。
    dom_token_list::build_and_cache_template(scope);

    // R3151 CSSStyleDeclaration ObjectTemplate（element.style）——css_style_declaration 子模块。
    css_style_declaration::build_and_cache_template(scope);

    // R3152 DOMStringMap ObjectTemplate（element.dataset）——dataset 子模块。
    dataset::build_and_cache_template(scope);

    // R3159 `document` ObjectTemplate——document 子模块（escape-hatch 铺路：把文档级 factories 绑为
    // `document` 方法 + live Document 读为 getter）。`__zw_native_get_document()` 工厂实例化。
    document::build_and_cache_template(scope);

    // 3. 全局工厂 __zw_native_element_for_id(idStr) → native element 对象。
    let global = ctx.global(scope);
    let factory = v8::FunctionTemplate::builder(factories::native_element_factory_invoke).build(scope);
    let Some(f) = factory.get_function(scope) else {
        return;
    };
    let Some(key) = v8::String::new(scope, "__zw_native_element_for_id") else {
        return;
    };
    let _ = global.set(scope, key.into(), f.into());

    // 4. 全局工厂 __zw_native_query_selector(sel) / __zw_native_query_selector_all(sel)
    //    —— spec `dom-parentnode-queryselector(-all)`：文档根下按**全量选择器引擎**
    //    （[`zero_dom::Document::query_selector`] / `query_selector_all`，消费 tag/`*`/
    //    `#id`/`.class`/`[attr]`+6 运算符/伪类/后代·子组合器/逗号列表）匹配 → native 对象
    //    （单）/ V8 Array（复，文档序）。R3098 工厂仅 `get_element_by_id`，本切片把
    //    querySelector 族从 polyfill 字符串桥搬到 native（返 NodeId→对象，无 String 往返）。
    let qs = v8::FunctionTemplate::builder(factories::native_query_selector_invoke).build(scope);
    let qs_fn = qs.get_function(scope);
    let qs_key = v8::String::new(scope, "__zw_native_query_selector");
    if let (Some(f), Some(key)) = (qs_fn, qs_key) {
        let _ = global.set(scope, key.into(), f.into());
    }
    let qsa = v8::FunctionTemplate::builder(factories::native_query_selector_all_invoke).build(scope);
    let qsa_fn = qsa.get_function(scope);
    let qsa_key = v8::String::new(scope, "__zw_native_query_selector_all");
    if let (Some(f), Some(key)) = (qsa_fn, qsa_key) {
        let _ = global.set(scope, key.into(), f.into());
    }

    // 5. 全局工厂 __zw_native_create_element(tag) —— spec `dom-document-createelement`：
    //    `Document::create_element` 造新 Element NodeId → native 对象（未挂载，appendChild 落位）。
    //    解锁原生树构建（createElement + appendChild 全 native，无 polyfill String 桥）。
    // 5b. M2-S4O（navigation-compat）__zw_native_set_document_url(url)——同文档内存导航的
    //     live doc URL 同步（`:target` 判定读 doc.url；导航 shim chokepoint 调用）。
    let sdu = v8::FunctionTemplate::builder(factories::native_set_document_url_invoke).build(scope);
    let sdu_fn = sdu.get_function(scope);
    let sdu_key = v8::String::new(scope, "__zw_native_set_document_url");
    if let (Some(f), Some(key)) = (sdu_fn, sdu_key) {
        let _ = global.set(scope, key.into(), f.into());
    }
    let ce = v8::FunctionTemplate::builder(factories::native_create_element_invoke).build(scope);
    let ce_fn = ce.get_function(scope);
    let ce_key = v8::String::new(scope, "__zw_native_create_element");
    if let (Some(f), Some(key)) = (ce_fn, ce_key) {
        let _ = global.set(scope, key.into(), f.into());
    }

    // 6. R3131 全局 createTextNode / createComment / createDocumentFragment 工厂——闭合 native 树
    //    构建集（createElement + createText/Comment/Fragment + appendChild 全 native，无 polyfill 桥）。
    //    Text/Comment/Fragment 节点共用 Element 包装模板（nodeType getter 经 NodeKind 读 DOM → 3/8/11）。
    //    注意：FunctionTemplate::builder 须传 ZST fn **项**（不能 `as fn(...)` 转函数指针——size=8 触发
    //    v8 UnitValue size_must_be_0），故逐工厂显式注册（镜像 create_element），非循环。
    let ctn = v8::FunctionTemplate::builder(factories::native_create_text_node_invoke).build(scope);
    let ctn_fn = ctn.get_function(scope);
    let ctn_key = v8::String::new(scope, "__zw_native_create_text_node");
    if let (Some(f), Some(key)) = (ctn_fn, ctn_key) {
        let _ = global.set(scope, key.into(), f.into());
    }
    let cc = v8::FunctionTemplate::builder(factories::native_create_comment_invoke).build(scope);
    let cc_fn = cc.get_function(scope);
    let cc_key = v8::String::new(scope, "__zw_native_create_comment");
    if let (Some(f), Some(key)) = (cc_fn, cc_key) {
        let _ = global.set(scope, key.into(), f.into());
    }
    let cdf = v8::FunctionTemplate::builder(factories::native_create_document_fragment_invoke).build(scope);
    let cdf_fn = cdf.get_function(scope);
    let cdf_key = v8::String::new(scope, "__zw_native_create_document_fragment");
    if let (Some(f), Some(key)) = (cdf_fn, cdf_key) {
        let _ = global.set(scope, key.into(), f.into());
    }

    // 7. R3136 全局文档级只读属性工厂——documentElement / body / head（spec
    //    `dom-document-(documentelement|body|head)`）：返 native 元素或 null。扩展 native API 面
    //    （polyfill-only → native）。逐工厂显式注册（镜像 create_* 模式）。
    let gde = v8::FunctionTemplate::builder(factories::native_get_document_element_invoke).build(scope);
    let gde_fn = gde.get_function(scope);
    let gde_key = v8::String::new(scope, "__zw_native_get_document_element");
    if let (Some(f), Some(key)) = (gde_fn, gde_key) {
        let _ = global.set(scope, key.into(), f.into());
    }
    let gbody = v8::FunctionTemplate::builder(factories::native_get_body_invoke).build(scope);
    let gbody_fn = gbody.get_function(scope);
    let gbody_key = v8::String::new(scope, "__zw_native_get_body");
    if let (Some(f), Some(key)) = (gbody_fn, gbody_key) {
        let _ = global.set(scope, key.into(), f.into());
    }
    let ghead = v8::FunctionTemplate::builder(factories::native_get_head_invoke).build(scope);
    let ghead_fn = ghead.get_function(scope);
    let ghead_key = v8::String::new(scope, "__zw_native_get_head");
    if let (Some(f), Some(key)) = (ghead_fn, ghead_key) {
        let _ = global.set(scope, key.into(), f.into());
    }
    // R3137 全局 getElementsByTagName——文档根下按标签名（`*` 通配）收集 → V8 Array of native 元素。
    let gebtn = v8::FunctionTemplate::builder(factories::native_get_elements_by_tag_name_invoke).build(scope);
    let gebtn_fn = gebtn.get_function(scope);
    let gebtn_key = v8::String::new(scope, "__zw_native_get_elements_by_tag_name");
    if let (Some(f), Some(key)) = (gebtn_fn, gebtn_key) {
        let _ = global.set(scope, key.into(), f.into());
    }
    // R3138 全局 getElementsByClassName——空格分隔类名列表（含全部类）→ V8 Array of native 元素。
    let gebcn = v8::FunctionTemplate::builder(factories::native_get_elements_by_class_name_invoke).build(scope);
    let gebcn_fn = gebcn.get_function(scope);
    let gebcn_key = v8::String::new(scope, "__zw_native_get_elements_by_class_name");
    if let (Some(f), Some(key)) = (gebcn_fn, gebcn_key) {
        let _ = global.set(scope, key.into(), f.into());
    }
    // R3139 全局 document.title getter/setter——读/写首个 <title> textContent。
    let gtitle = v8::FunctionTemplate::builder(factories::native_get_document_title_invoke).build(scope);
    let gtitle_fn = gtitle.get_function(scope);
    let gtitle_key = v8::String::new(scope, "__zw_native_get_document_title");
    if let (Some(f), Some(key)) = (gtitle_fn, gtitle_key) {
        let _ = global.set(scope, key.into(), f.into());
    }
    let stitle = v8::FunctionTemplate::builder(factories::native_set_document_title_invoke).build(scope);
    let stitle_fn = stitle.get_function(scope);
    let stitle_key = v8::String::new(scope, "__zw_native_set_document_title");
    if let (Some(f), Some(key)) = (stitle_fn, stitle_key) {
        let _ = global.set(scope, key.into(), f.into());
    }
    // R3148 全局 activeElement——当前焦点元素（element.focus/blur 追踪，gc.rs ACTIVE_ELEMENT）。
    let gactive = v8::FunctionTemplate::builder(factories::native_get_active_element_invoke).build(scope);
    let gactive_fn = gactive.get_function(scope);
    let gactive_key = v8::String::new(scope, "__zw_native_get_active_element");
    if let (Some(f), Some(key)) = (gactive_fn, gactive_key) {
        let _ = global.set(scope, key.into(), f.into());
    }

    // R3159 全局 `__zw_native_get_document()` → `document` 对象（单例身份缓存；方法复用 factories +
    // getter 读 live Document）。escape-hatch 铺路：escape-hatch 路由 `document` 到本对象后，
    // `document.getElementById(...)` / `document.body` 等经原生直读 live Document。
    let gdoc = v8::FunctionTemplate::builder(document::native_get_document_invoke).build(scope);
    let gdoc_fn = gdoc.get_function(scope);
    let gdoc_key = v8::String::new(scope, "__zw_native_get_document");
    if let (Some(f), Some(key)) = (gdoc_fn, gdoc_key) {
        let _ = global.set(scope, key.into(), f.into());
    }

    // 8. R3127 全局 Event / CustomEvent 构造器——`new Event(type, opts)` 产标准 event 对象
    //    （instanceof Event 成立），stop/preventDefault 上原型（共享，非每次派发注入）。
    //    闭合 R3124 限制③ + R3126 限制③。详见 `event` 子模块。
    event::build_and_register(scope, global);
    // 全局 DOMException 构造器（spec webidl#idl-DOMException）——DOM API 校验失败抛此类型
    // （classList token 校验 / appendChild 闭环等）。WPT assert_throws_dom 按 name 判定，
    // 故 native 侧须抛真正 DOMException 实例（非 v8::Exception::type_error）。
    dom_exception::build_and_register(scope, global);
    // P1b S5a（R3264）：原生 HTMLElement 构造器——`class X extends HTMLElement` 子类化基础。
    // kill-switch：随 native_dom 安装（默认关 → 零回归）。
    html_element::build_and_register(scope, global);
    // R367（js-dom M1/M4 CE registry 专项 slice 3）：`__zw_native_doc_root_id()` → 当前 live
    // Document root 的 NodeId(ffi) 字符串。polyfill `__zw_native_ce_lookup` 的 per-realm 判据——
    // host 元素的 ownerDocument root ≠ 本文档 root 时该元素属另一 doc（iframe 工厂），查表走该 doc
    // 的 `_zwCERegistry` 槽而非主 registry（R364/R365 接线）。主文档单源架构下的最小域探针。
    let gdri = v8::FunctionTemplate::builder(native_doc_root_id_invoke).build(scope);
    let gdri_fn = gdri.get_function(scope);
    let gdri_key = v8::String::new(scope, "__zw_native_doc_root_id");
    if let (Some(f), Some(key)) = (gdri_fn, gdri_key) {
        let _ = global.set(scope, key.into(), f.into());
    }
    // R384（js-dom M5）：`__zw_native_upgrade_ffi()` → S5b upgrade 在途 NodeId 的 ffi
    // 字符串（无在途 → 空串）。shim HTMLElement ctor 桥消费：native factory 的 CE
    // upgrade 经 Reflect.construct(用户 ctor) 时，ctor 链的 super() = shim ctor（页面
    // 类 extends shim HTMLElement——M5 flip 后 shim 无条件重申全局），shim ctor 读本
    // 探针在途即取 native 元素对象返回（derived-ctor 返回值注入 this）——双 ctor 语义
    // 合流（native slot 承载 + shim 返回值语义）。
    let nuf = v8::FunctionTemplate::builder(native_upgrade_ffi_invoke).build(scope);
    let nuf_fn = nuf.get_function(scope);
    let nuf_key = v8::String::new(scope, "__zw_native_upgrade_ffi");
    if let (Some(f), Some(key)) = (nuf_fn, nuf_key) {
        let _ = global.set(scope, key.into(), f.into());
    }
    // R384：`__zw_native_element_for_ffi(ffiStr)` → NodeId(ffi) 对应 native 元素对象
    //（get_or_create 语义：weak 缓存命中复用 / 重建）。shim ctor 桥的 S5b 委托消费面。
    let nef = v8::FunctionTemplate::builder(native_element_for_ffi_invoke).build(scope);
    let nef_fn = nef.get_function(scope);
    let nef_key = v8::String::new(scope, "__zw_native_element_for_ffi");
    if let (Some(f), Some(key)) = (nef_fn, nef_key) {
        let _ = global.set(scope, key.into(), f.into());
    }
}

/// `__zw_native_element_for_ffi(ffiStr)`（R384）：ffi 字符串 → native 元素（stale/非法 → null）。
fn native_element_for_ffi_invoke(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let s = string_arg(scope, &args, 0);
    let id = decode_node_id(s.parse::<u64>().unwrap_or(0));
    if !node_exists(id) {
        rv.set(v8::null(scope).into());
        return;
    }
    if let Some(obj) = get_or_create_native_element(scope, id) {
        rv.set(obj.into());
    } else {
        rv.set(v8::null(scope).into());
    }
}

/// `__zw_native_upgrade_ffi()`（R384）：S5b upgrade 在途 NodeId 的 ffi 字符串（无 → 空）。
fn native_upgrade_ffi_invoke(
    scope: &mut v8::PinScope,
    _args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let s = upgrade_node_id()
        .map(|id| encode_node_id(id).to_string())
        .unwrap_or_default();
    if let Some(v) = v8::String::new(scope, &s) {
        rv.set(v.into());
    }
}

/// `__zw_native_doc_root_id()`（R367）：当前 live Document root 的 NodeId(ffi) 字符串——
/// polyfill per-realm registry 查表的域判据（见 install 内注释）。无 DOM 源返空串。
fn native_doc_root_id_invoke(
    scope: &mut v8::PinScope,
    _args: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let s = with_dom(|d| encode_node_id(d.root()).to_string()).unwrap_or_default();
    if let Some(v) = v8::String::new(scope, &s) {
        rv.set(v.into());
    }
}

// ── 共享助手（slot 读写 / 字符串参 / 值转换）─────────────────────
// 供各子模块（element / node / factories / namednodemap / event_target）经 `super::` 引用。
// Element 特有 accessor / 方法 / 子树查询 / innerHTML·outerHTML 拆到 element 子模块（本轮 R3120）；
// Node 基类拆到 node 子模块（R3119）。

/// 取任意 `Local<Value>` 经 JS ToString → Rust String（缺省空串）。
/// spec reflected attribute setter 把值强转字符串后存。
fn local_value_to_string(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> String {
    value
        .to_string(scope)
        .map(|s| s.to_rust_string_lossy(scope))
        .unwrap_or_default()
}

/// 同 [`local_value_to_string`]，但 **null → 空串**（spec `LegacyNullToEmptyString`：textContent /
/// innerHTML / outerHTML setter 把 null 视作空串，而非通用 JS ToString 的 `"null"`）。undefined 仍经
/// ToString → `"undefined"`（spec：仅 null 特判）。
fn local_value_to_string_null_as_empty(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> String {
    if value.is_null() {
        return String::new();
    }
    local_value_to_string(scope, value)
}

/// 取 FunctionCallbackArguments 第 `idx` 参为 Rust String（缺省空串）。
fn string_arg(scope: &mut v8::PinScope, args: &v8::FunctionCallbackArguments, idx: i32) -> String {
    args.get(idx)
        .to_string(scope)
        .map(|s| s.to_rust_string_lossy(scope))
        .unwrap_or_default()
}

/// spec DOM `validate`（qualified name / Name production，`dom-document-createelement`）。
///
/// 判定 `String(tag)` 后的名是否合法 createElement 标签名。规则（对齐 WPT `dom/nodes/
/// Document-createElement.html` valid/invalid 列表）：
/// - 空串 → 非法
/// - 首字符须是 **name-start char**：ASCII 字母 / `_` / `:` 或非 ASCII（`+`，含 İ/K/ Tamil 等）
/// - 后续字符须是 **name char**：name-start char 或 ASCII 数字 / `-` / `.`
/// - 任何位置含 `<` / `>` / 空白 / `}` 等非法字符 → 非法
///
/// 注：`createElement(undefined)`/`(null)` 经 JS ToString → `"undefined"`/`"null"`（首字符字母）
/// 故合法通过（WPT valid 列表含之）。与 polyfill part06.js `createElement` 校验逻辑对齐（A/B 等价）。
fn is_valid_qualified_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false; // 空串非法
    };
    if !is_name_start_char(first) {
        return false;
    }
    chars.all(is_name_char)
}

/// Name production 首字符（name-start char）：ASCII 字母 / `_` / `:` / 非 ASCII。
fn is_name_start_char(c: char) -> bool {
    matches!(c, 'a'..='z' | 'A'..='Z' | '_' | ':') || (c as u32) >= 0x80
}

/// Name production 后续字符（name char）：name-start char 或 ASCII 数字 / `-` / `.`。
fn is_name_char(c: char) -> bool {
    is_name_start_char(c) || matches!(c, '0'..='9' | '-' | '.')
}

/// 从任意 `Value` 取其 internal slot NodeId（若为 native element 对象）；否则 `None`
/// （非 native 对象误作参 → best-effort 忽略）。`args.get(idx)` 取参后经此读 NodeId。
///
/// null/undefined 先短路返 `None`：`to_object` 对 undefined/null 会**抛 JS 异常**
/// （"Cannot convert undefined or null to object"），即便 `?` 给 Rust 返 `None`，挂起异常
/// 仍令脚本失败。insertBefore 缺省 refChild（null → 末尾追加）等合法用法依赖此处静默返 `None`。
fn node_id_from_value(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> Option<NodeId> {
    if value.is_null() || value.is_undefined() {
        return None;
    }
    let obj = value.to_object(scope)?;
    read_node_id(scope, &obj)
}

// ── NodeId ↔ internal slot 读写 + 对象身份映射 ────────────────────

/// 从对象 internal slot[0] 读 NodeId（`v8::External` ptr 值 → u64 → NodeId）。
///
/// 无 slot 值（非 native element 对象误用 accessor）→ `None`（getter 留 undefined）。
fn read_node_id(scope: &mut v8::PinScope, obj: &v8::Local<v8::Object>) -> Option<NodeId> {
    let data = obj.get_internal_field(scope, 0)?;
    let ext = data.cast::<v8::External>();
    Some(decode_node_id(ext.value() as usize as u64))
}

/// 创建或复用 native element 对象（NodeId↔对象身份映射 + stale 重建）。
///
/// - 缓存命中（weak 仍活）且节点仍存在 → 返同一对象（spec identity）。
/// - 缓存命中但 stale（节点离场 arena）→ 移除缓存 + 重建。
/// - 未命中 / weak 死（包装器被 GC）→ 清残留 empty Weak + 重建。
///
/// R3133：缓存为 weak（[`cache_native_element`] 注终结器）。weak 死时此处惰性清 empty Weak 条目
/// + 重建（新包装器 + 新终结器）；reattach 期间 JS 仍持引用 → weak 活 → 命中，身份保持。
fn get_or_create_native_element<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    node_id: NodeId,
) -> Option<v8::Local<'s, v8::Object>> {
    let ffi = encode_node_id(node_id);
    // 缓存命中（weak 活）+ 节点仍在 arena → 复用（spec 身份）。
    if let Some(cached) = cached_native_element(scope, ffi)
        && node_exists(node_id)
    {
        return Some(cached);
    }
    // 未命中 / weak 死 / 节点离场：清残留（empty Weak 或 stale）+ 重建。
    drop_cached_native_element(ffi);
    // 实例化 Element 模板 + 存 NodeId。
    let tmpl = element_template_local(scope)?;
    let obj = tmpl.new_instance(scope)?;
    // NodeId 经 External ptr 值存 internal slot[0]（无堆分配，镜像 S0 PoC）。
    let ptr = ffi as usize as *mut std::ffi::c_void;
    let external = v8::External::new(scope, ptr);
    let _ = obj.set_internal_field(0, external.into());
    cache_native_element(scope, ffi, obj);
    Some(obj)
}

#[cfg(test)]
mod tests;
// 扩展 API 表面 + 生命周期测试（拆自 tests.rs，rule 5 <2000 行；R3136+）。共享 tests::run_script。
#[cfg(test)]
mod tests_dom_api;
// named-property-handler 集合面测试（classList R3145；拆自 tests_dom_api.rs，rule 5 <2000 行）。共享 tests::run_script。
#[cfg(test)]
mod tests_collections;
// 行为方法 + 事件族测试（拆自 tests_dom_api.rs，rule 5 <2000 行；R3147+）。共享 tests::run_script。
#[cfg(test)]
mod tests_events;
// textContent/innerHTML/outerHTML setter spec 边界测试（R3184 LegacyNullToEmptyString）。
// 拆为独立模块避免 tests_dom_api.rs（2631 行）继续膨胀；共享 tests::run_script。
#[cfg(test)]
mod tests_html_setters;
// polyfill vs native A/B 行为对照门骨架（js-dom goal M0 must-complete 项 5）。
// v8 门控：polyfill 路径经 V8Sandbox + generate_js_dom_shim（与 js_dom_bridge_tests 一致）。
#[cfg(test)]
#[cfg(feature = "v8")]
mod tests_ab_compare;
// customElements lifecycle 派发覆盖（R362 覆盖率提升：custom_elements.rs 89.0%→91.9%）。
// v8 门控：run_script 直接建 V8 Isolate（quickjs 矩阵不编译）。
#[cfg(test)]
#[cfg(feature = "v8")]
mod tests_ce;

// 惰性 DOM 源刷新（perf-mem bilibili 装载轮）——defer/读前刷新/reset 清空钉面。
// 不依赖 V8（纯 DOM 源槽语义），全 feature 矩阵编译。
#[cfg(test)]
mod lazy_refresh_tests {
    use super::{clear_pending_dom_refresh, defer_dom_source_refresh, reset_native_state};
    use std::cell::RefCell;
    use std::rc::Rc;

    fn text_of(sel: &str) -> Option<String> {
        super::gc::with_dom(|d| {
            d.query_selector(d.root(), sel)
                .and_then(|id| d.text_content(id))
                .unwrap_or_default()
        })
    }

    #[test]
    fn with_dom_reads_refreshed_source_after_defer() {
        super::gc::set_dom_source(Rc::new(RefCell::new(zero_dom::parse_html(
            "<html><body><div id=\"a\">1</div></body></html>",
        ))));
        assert_eq!(text_of("#a").as_deref(), Some("1"), "基线源内容");

        // defer 新快照（#a 文本已变）——无显式 refresh，下一次读必须看到新值。
        defer_dom_source_refresh("<html><body><div id=\"a\">2</div></body></html>".to_string());
        assert_eq!(text_of("#a").as_deref(), Some("2"), "defer 后读前必须刷新");

        // 二次读不再刷新（登记已消费）——内容稳定即等价证明。
        assert_eq!(text_of("#a").as_deref(), Some("2"));
        super::gc::reset();
        clear_pending_dom_refresh();
    }

    #[test]
    fn reset_clears_pending_refresh() {
        // 预置源 + 登记，reset 后（源 None 且登记清空）with_dom 返 None。
        super::gc::set_dom_source(Rc::new(RefCell::new(zero_dom::parse_html(
            "<html><body></body></html>",
        ))));
        defer_dom_source_refresh("<html><body></body></html>".to_string());
        reset_native_state();
        let after = super::gc::with_dom(|d| d.root());
        assert!(after.is_none(), "reset 后源 None 且登记清空（旧行为：读 None）");
        clear_pending_dom_refresh();
    }
}
