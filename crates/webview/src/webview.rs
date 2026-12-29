//! WebView 主类型 — 可嵌入的网页渲染表面。

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;

use zero_engine::animation::compositor_export::ExportedAnimationDeclaration;
use zero_engine::{
    BudgetAdvance, BudgetedRenderSession, DomEventDetail, DomMutation, HandleRebindOutcome, MediaType, PipelineTimings,
    PrefersColorSchemeValue, RenderPipeline, RenderResult, extract_css_image_urls, extract_first_csp_meta_end,
    extract_html_style_text, extract_img_plain_srcs, extract_img_srcs, extract_input_image_srcs,
    extract_meta_csp_policies, extract_meta_csp_report_only_policies, extract_modulepreload_urls,
    extract_page_scripts_sched, extract_script_before_csp_meta_flags, extract_script_credentials,
    extract_script_crossorigin_any, extract_script_csp_info, extract_script_first_code_lines,
    extract_script_referrer_policies, extract_script_source_positions, extract_style_attribute_elements_csp,
    extract_style_elements_csp, extract_stylesheet_link_anchors, generate_js_dom_shim, image_resource_key,
    register_dom_callbacks, resolve_document_url, script_classic_catch_tail, script_clear_current_script,
    script_dispatch_dom_event, script_dispatch_img_event, script_dispatch_link_event, script_dispatch_script_event,
    script_dispatch_script_event_by_ordinal, script_dispatch_securitypolicyviolation,
    script_dispatch_securitypolicyviolation_report, script_dispatch_style_event_by_ordinal, script_module_cache_probe,
    script_module_entry_precheck, script_module_eval_error_report, script_report_module_failure,
    script_report_module_failure_cached, script_set_current_script,
};
// R3150（闭合 R3121 latent）：script_dispatch_native_event 唯一用法（dispatch_event native_dom 分支）
// 受 `#[cfg(feature = "v8")]` 门控——quickjs feature 下 unused import。独立 gated import 消 latent warning。
#[cfg(feature = "v8")]
use zero_engine::script_dispatch_native_event;
use zero_net::file_url::check_file_subresource_scope;
use zero_net::{
    FetchPriority, HttpClient, HttpResponse, NetError, ResourceLoader, ResourceRequest, is_file_url, is_javascript_mime,
};
use zero_render_foundation::image_cache::{AnimationData, ImageCache, ImageData, ImageKey};

use crate::image_decoder::{decode_data_uri_animation, decode_image_with_animation, insert_image_decoded};
use zero_page_runtime::{
    ServiceWorkerImportedScript, ServiceWorkerManager, ServiceWorkerManagerEvent, ServiceWorkerRegistrationErrorKind,
    ServiceWorkerRegistrationKey, ServiceWorkerVersionSlots, validate_service_worker_registration_for_document,
    validate_service_worker_registration_for_document_with_allowed_scope,
};
use zero_render_foundation::primitive::{PaintAnimationScope, RenderPrimitives};
use zero_script_sandbox::{
    SandboxConfig, ServiceWorkerFetchRequest, ServiceWorkerFetchResponse, ServiceWorkerMessagePorts, WorkerEvent,
    WorkerRuntime,
};
use zero_security::{ResourceCheckResult, SecurityContext};
use zero_storage::{
    CacheRequest, FetchInterceptResult, ServiceWorkerRegistry, ServiceWorkerScriptType, ServiceWorkerUpdateViaCache,
};
use zero_wasm_sandbox::WasmInstance;

use crate::{IndexedDbOwner, WebViewError};

mod user_actions;
pub use user_actions::WebViewUserActionResult;

mod drag_input;
pub use drag_input::{DRAG_START_THRESHOLD_PX, DragApplyReport, DragEventPlan, DragInputState, DragPointerPhase};

mod pointer_lock;
pub use pointer_lock::{LockedButtonPhase, PointerLockState};

static NEXT_WEBVIEW_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_IN_PROCESS_FETCH_EVENT_ID: AtomicU64 = AtomicU64::new(1);
/// 刀 GENFAM 电池 A/B 烙印（b0 剥 face 时随父版消失；零引用，`#[used]` 保证
/// rodata 携带勿 deref）——电池判别只认代码字面 ASCII（VRL_STACK_FACE_MARKER 先例）。
#[used]
pub(crate) static GENFAM_FACE_MARKER: &str = "GENFAM quoted-generic-alias-split";
const MAX_SERVICE_WORKER_SCRIPT_BYTES: usize = 16 * 1024 * 1024;
/// 可反传 body cancel 的在册 in-process fetch 事件上限（FIFO 淘汰）。
const SERVICE_WORKER_FETCH_EVENT_REGISTRY_CAP: usize = 256;

/// T71 返修（TV-1 可观测性）：handle 注册表换代侧的轻量原因分类计数器——
/// lenient skip/掉项的分解构成，挂 [`Self::handle_registry_counters`] 读取，
/// 不产生热路径日志（只有真掉项仍走既有聚合 warn）。
#[derive(Debug, Default, Clone)]
pub struct HandleRegistryCounters {
    /// 换代后 ledger 补注册被豁免计数的掉项：本批合法移除（RemoveHandle 含子树
    /// 后代柄 / `Remove { selector }` 反查命中，R2 语义钉钉⑤）。
    pub rollover_legal_removal_exempt: u64,
    /// 换代后真掉项（豁免后仍无落点的 ledger 键）——与聚合 warn 行数对应。
    pub rollover_dropped: u64,
    /// 补注册命中节点但被其他 handle 持久锚定（DF-1 所有权检查 lenient skip）。
    pub reregister_claimed_by_other: u64,
    /// 补注册 selector 无命中（死目标）——lenient skip。
    pub reregister_dead_target: u64,
    /// 补注册 selector 非唯一命中（editing-compat 守卫）——lenient skip。
    pub reregister_non_unique: u64,
    /// 补注册前置守卫跳过（selector_handle_map 无该键时 ledger 项走不到
    /// rebind）——lenient skip。
    pub reregister_guard_skip: u64,
}

enum ServiceWorkerEvaluationResult {
    Evaluated,
    UpdateChecked { registration_id: u64, changed: bool },
}

struct ServiceWorkerMainScriptFetchError {
    message: String,
    exception_name: &'static str,
}

impl ServiceWorkerMainScriptFetchError {
    fn type_error(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            exception_name: "TypeError",
        }
    }

    fn security_error(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            exception_name: "SecurityError",
        }
    }
}

impl std::fmt::Display for ServiceWorkerMainScriptFetchError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

fn status_reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "OK",
    }
}

impl From<String> for ServiceWorkerMainScriptFetchError {
    fn from(message: String) -> Self {
        Self::type_error(message)
    }
}

impl From<&str> for ServiceWorkerMainScriptFetchError {
    fn from(message: &str) -> Self {
        Self::type_error(message)
    }
}

fn update_via_cache_name(value: ServiceWorkerUpdateViaCache) -> &'static str {
    match value {
        ServiceWorkerUpdateViaCache::Imports => "imports",
        ServiceWorkerUpdateViaCache::All => "all",
        ServiceWorkerUpdateViaCache::None => "none",
    }
}

/// 外部 JS 执行器类型（浏览器 Tab JS 线程注入；为 None 时使用进程内 V8）。
pub type ExternalScriptExecutor = std::sync::Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

/// 外链脚本源获取器类型（进程内/headless 路径：fetch 外链 `<script src>` / `<script type=module src>` 源）。
/// 入参 `(page_url, script_src)`，返回脚本源（或错误 → 该脚本跳过）。为 None 时外链脚本跳过（离线语义，
/// 与 reftest 一致）。与 `external_script`（多进程执行委托，互斥）独立——本获取器仅进程内 sandbox 路径消费。
pub type ScriptSourceFetcher = std::sync::Arc<dyn Fn(&str, &str) -> Result<String, String> + Send + Sync>;

/// media-playback M3 切片 2：媒体源字节按需供给方（绝对 URL → 字节；None = 无法供给）。
pub type MediaSourceProvider = std::sync::Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// Service Worker script response fetcher for embedded/headless hosts.
///
/// Unlike [`ScriptSourceFetcher`], this preserves status, headers, final URL, and redirect metadata
/// so imported classic scripts pass through the same response validation as network responses.
pub type ServiceWorkerScriptFetcher = std::sync::Arc<dyn Fn(&str, &str) -> Result<HttpResponse, String> + Send + Sync>;

#[derive(Clone)]
struct ServiceWorkerFetchers {
    source: Option<ScriptSourceFetcher>,
    response: Option<ServiceWorkerScriptFetcher>,
    worker: Option<zero_engine::fetch_bridge::FetchHandler>,
}

struct ServiceWorkerHostContext {
    manager: std::sync::Arc<std::sync::Mutex<ServiceWorkerManager>>,
    fetchers: ServiceWorkerFetchers,
    page_url: std::sync::Arc<std::sync::Mutex<String>>,
    client_id: String,
    client_generation: std::sync::Arc<AtomicU64>,
    event_backlog: std::sync::Arc<std::sync::Mutex<Vec<ServiceWorkerManagerEvent>>>,
    timeout_secs: u64,
}

/// R34xx：图片源获取器（headless/testharness 路径 fetch `<img src>` / CSS `url()` 图片；
/// None → 走 HTTP 网络）。返回图片字节；返回 None 表示该 URL 无法本地提供（回退网络）。
pub type ImageSourceFetcher = std::sync::Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// s293（html-semantics M2）：运行核 settle 已补同步的图片布局信号表。IDL 信号门
/// （s292 `__zwImgHasIntrinsicSignal`）在注册期克隆 cached_* 快照，运行时对 cached_*
/// 本体的插入对闭包不可见——补表同时写本容器，门按同键并列查询。字段口径同
/// cached_image_ratios / cached_image_sizes / cached_image_no_ratio（R717 分类）。
#[derive(Default)]
struct RuntimeImageSignalTables {
    sizes: HashMap<u64, (f32, f32)>,
    ratios: HashMap<u64, f32>,
    no_ratio: HashMap<u64, (Option<f32>, Option<f32>)>,
}

/// s256（动态 import 延迟决议）：外链动态 `import()` 取回延迟提供器（毫秒；
/// 输入为宿主解析后的 URL）。headless/runner 路径建模 trickle 类慢模块源；
/// `None` = 无延迟（同步契约照旧）。
pub type DynamicImportFetchDelay = std::sync::Arc<dyn Fn(&str) -> u64 + Send + Sync>;

/// WebView 配置。
#[derive(Clone)]
pub struct WebViewConfig {
    /// 视口宽度。
    pub width: u32,
    /// 视口高度。
    pub height: u32,
    /// 是否透明背景。
    pub transparent: bool,
    /// 用户代理字符串。
    pub user_agent: Option<String>,
    /// 初始 URL。
    pub url: Option<String>,
    /// 是否启用开发者工具。
    pub devtools: bool,
    /// HTTP 请求超时（秒），`None` 使用默认（30s）。
    ///
    /// 默认超时对真实网络合理，但依赖超时路径的测试（黑洞地址）会实等
    /// 30s；嵌入者可设短超时加快失败反馈。
    pub http_timeout_secs: Option<u64>,
    /// 外部 JS 执行器（浏览器 Tab JS 线程注入；为 None 时使用进程内 V8）。
    #[doc(hidden)]
    pub external_script: Option<ExternalScriptExecutor>,
    /// 外链脚本源获取器（进程内/headless 路径 fetch 外链脚本源；None → 外链脚本跳过，离线语义）。
    pub script_source_fetcher: Option<ScriptSourceFetcher>,
    /// s256（动态 import 延迟决议——delay-load/trickle 慢模块时序族）：native
    /// 通道动态 `import()` 取回延迟提供器（classic 上下文；None = 无延迟）。
    ///
    /// 语义：宿主 resolver 在 CSP 检查后同步算好契约，按本回调对解析 URL 的
    /// 返回值（毫秒）以包裹契约挂起——import() promise 在延迟窗内保持 pending，
    /// 宿主执行探针（execute 头部 / 排空点）经 `poll_pending_dynamic_imports`
    /// 完成决议。建模 WPT trickle 管道（`?pipe=trickle(dN)`）等慢模块源——
    /// runner 同步 fetcher 忽略 trickle（真网络延迟缺席），不经此字段慢模块
    /// 时序族（delay-load-event）不可观察。
    pub dynamic_import_fetch_delay: Option<DynamicImportFetchDelay>,
    /// Structured Service Worker script responses for embedded/headless hosts.
    ///
    /// When set, Service Worker main and imported script fetches use this callback before
    /// [`Self::script_source_fetcher`].
    pub service_worker_script_fetcher: Option<ServiceWorkerScriptFetcher>,
    /// R34xx：图片源获取器（headless/testharness 路径；None → HTTP 网络）。
    pub image_source_fetcher: Option<ImageSourceFetcher>,
    /// R34xx：fetch 处理器（headless/testharness 路径；None → 不注册 `__zw_fetch`，shim 落
    /// ok:false stub——浏览器路径由 app 层 `FetchBridge` 注册异步 `__zw_fetch`，二者互斥）。
    /// 经本配置注册的 `__zw_fetch` 走**同步返回**契约（回调直接返 wire；shim R34xx 支持）。
    pub fetch_handler: Option<zero_engine::fetch_bridge::FetchHandler>,
    /// t8k：WebSocket 宿主工厂（进程内路径——webview-demo / 嵌入宿主；None → 不注册
    /// `__zw_ws_*`，shim 宿主缺失优雅降级 error+close(1006)）。浏览器路径由 renderer/tab
    /// js_worker `SetWsHandler` 注入，与本字段互斥——`fetch_handler` 同款分野。CSP
    /// enforcement on 时宿主外套 connect-src 门（与 fetch/XHR/beacon/eventsource 同位）。
    pub ws_host_factory: Option<zero_engine::ws_bridge::WsHostFactory>,
    /// js-dom canvas 显示链路：外部执行器路径与 painter 共享的 CanvasRegistry。
    ///
    /// 多进程宿主（renderer 进程）页面 JS 跑在独立线程（external_script 执行器），
    /// 该线程 `__zw_canvas_op` 的绘制必须落入 painter 读取的同一 registry 实例，
    /// 否则画布位图从不进入绘制结果（2026-10-22 双实例缺陷：页面线程孤儿 registry，
    /// `reg_contexts=0`，应用路径 canvas 2D 全空白）。`None`（默认）自建实例——
    /// 进程内路径（run_page_scripts/reftest/WPT）经 WebView 自身注册面共享同实例，
    /// 无需注入。构造期绑定：无 post-construction 置换窗口，管道与页面线程自首个
    /// 瞬间起共享同一实例。
    pub canvas_registry: Option<std::sync::Arc<std::sync::Mutex<zero_engine::js_dom_bridge::CanvasRegistry>>>,
    // R384（js-dom M5 收尾）：kill-switch `native_dom` 字段已删——双引擎 default-on 后
    // 原生绑定是唯一生产路径（DC-1；用户 2026-08-19/30 批复）。原生 DOM 绑定安装见
    // `install_native_dom_bindings`（`engine::dom_bindings` / `quickjs_dom_bindings`，
    // 经 `Sandbox::install_native_bindings*` escape-hatch，从 live Document 直读）。
    /// js-dom R201：页面脚本执行的 V8 看门狗超时（毫秒，0 = 无超时，默认）。
    ///
    /// 每次脚本执行（`run_page_scripts` 的每段 `<script>` / `execute_script`）经
    /// V8 `terminate_execution` 看门狗强制截断——页面脚本层的死循环（WPT mega-case
    /// 解锁后暴露的 mutation 视图失同步自旋，如 dom/ranges/Range-mutations-insertBefore
    /// 的 `indexOf` while 自旋）不再卡死整个 runner/测试套件，而是返回
    /// `ScriptError::Timeout`。仅测试/headless 宿主应设置（真实浏览器语义不截断）。
    pub script_timeout_ms: u64,
    /// 文档级 CSP 强制开关（security-hardening M2-s1；**default-on**——M5 A/B 零
    /// 回归门禁后落定，见 evidence/2026-09-25-m5-ab-default-on.md）。
    ///
    /// 开启后：load 文档装配 `<meta http-equiv="content-security-policy">` 政策集，
    /// 页面脚本/图片/样式/connect 面检查点接入，被阻止资源跳过加载并派发
    /// `SecurityPolicyViolationEvent`。无 CSP 文档零影响（装配/检查点均以政策存在
    /// 为前提）；运行时宿主可置 false 回退（kill-switch 语义保留）。
    pub csp_enforcement: bool,
    /// script 内容位置表（security-hardening M2-s2，runner 专用覆盖面）。
    ///
    /// CSP 违规 lineNumber/columnNumber 的源——正常（生产/无注入）路径 gate 从
    /// cached_html 自算（装配后文档即投递文档）；WPT runner 因 harness 内联扭曲了
    /// 行号，从**原始 case 源**预计算后经此传入（ordinal 对齐全量 script 序）。
    /// `None`（默认）→ 自算。
    pub csp_script_positions: Option<Vec<(u32, u32)>>,
    /// k270（s336 报告位置保真）：catch 片行号偏移基的位置源——每 `<script>` 内容
    /// 首非空白字符文档行（1-based）。语义与 [`Self::csp_script_positions`] 同型：
    /// 正常路径从 cached_html 自算；WPT runner 从**原始 case 源**预计算传入
    ///（harness 内联扭曲装配后文档行号——window-onerror-* 期望原始源行号口径），
    /// ordinal 同一 prepared 空间（被移除标签剔除重映射同 `csp_script_positions`）。
    /// `None`（默认）→ 自算。
    pub csp_script_first_code_lines: Option<Vec<u32>>,
    /// Mixed Content 分级阻止开关（security-hardening M3；**default-on**）。
    ///
    /// 开启后：HTTPS 页面加载 HTTP 子资源按分级处理——阻塞型（script/style 等阻止
    /// 加载）、可选阻塞型（img 等自动升级 HTTPS）；同时 HTTPS 导航响应的
    /// `Strict-Transport-Security` 头注册进 HSTS store（后续导航/子资源强制升级）。
    /// 仅影响安全页面（`https://`）上的 `http://` 子资源——file:// 页面零影响；
    /// 运行时宿主可置 false 回退（kill-switch 语义，同 `csp_enforcement`；环境
    /// `ZW_MIXED_CONTENT_ENFORCEMENT=0` 为默认值侧的回退入口）。
    pub mixed_content_enforcement: bool,
}

impl Default for WebViewConfig {
    fn default() -> Self {
        Self {
            width: 800,
            height: 600,
            transparent: false,
            user_agent: None,
            url: None,
            devtools: false,
            http_timeout_secs: None,
            script_timeout_ms: 0,
            // security-hardening M5：CSP 强制 default-on（A/B 零回归门禁后落定；
            // kill-switch 语义保留——宿主可显式置 false 回退）。
            csp_enforcement: true,
            csp_script_positions: None,
            csp_script_first_code_lines: None,
            // security-hardening M3：Mixed Content 分级阻止 default-on（仅影响
            // https 页面的 http 子资源，file:// 工作区零影响）；kill-switch 语义
            // 保留——宿主可显式置 false，或环境 `ZW_MIXED_CONTENT_ENFORCEMENT=0`
            // 回退（A/B off 臂入口，照 `ZW_MO_HOST_TRIGGER` 先例）。
            mixed_content_enforcement: std::env::var("ZW_MIXED_CONTENT_ENFORCEMENT").as_deref() != Ok("0"),
            canvas_registry: None,
            external_script: None,
            script_source_fetcher: None,
            dynamic_import_fetch_delay: None,
            service_worker_script_fetcher: None,
            image_source_fetcher: None,
            fetch_handler: None,
            ws_host_factory: None,
            // R384（js-dom M5/M7 收尾）：kill-switch 字段已删，原生绑定无条件安装。
        }
    }
}

impl std::fmt::Debug for WebViewConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebViewConfig")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("transparent", &self.transparent)
            .field("user_agent", &self.user_agent)
            .field("url", &self.url)
            .field("devtools", &self.devtools)
            .field("http_timeout_secs", &self.http_timeout_secs)
            .field("external_script", &self.external_script.is_some())
            .field("script_source_fetcher", &self.script_source_fetcher.is_some())
            .field("dynamic_import_fetch_delay", &self.dynamic_import_fetch_delay.is_some())
            .field(
                "service_worker_script_fetcher",
                &self.service_worker_script_fetcher.is_some(),
            )
            .field("image_source_fetcher", &self.image_source_fetcher.is_some())
            .field("fetch_handler", &self.fetch_handler.is_some())
            .field("ws_host_factory", &self.ws_host_factory.is_some())
            .field("canvas_registry", &self.canvas_registry.is_some())
            .finish()
    }
}

/// WebView 渲染结果。
#[derive(Debug, Clone)]
pub struct WebViewRenderResult {
    /// 渲染图元。
    pub primitives: RenderPrimitives,
    /// 本帧脏区域（S3；空 = 全量光栅化）。
    pub dirty_rects: Vec<(f32, f32, f32, f32)>,
    /// 管线耗时。
    pub timings: PipelineTimings,
    /// M2-S1b（compositor-animation-continuity）：本帧可合成动画声明集（engine 域；
    /// renderer 换算 protocol 并维护单调钟锚点）。flag 关闭恒空。
    pub animation_declarations: Vec<ExportedAnimationDeclaration>,
    /// M2-S1b：本帧 paint 动画作用域（已过视口剔除区间修复）。flag 关闭恒空。
    pub animation_scopes: Vec<PaintAnimationScope>,
}

impl WebViewRenderResult {
    /// 本帧图元（`primitives` 字段的便捷访问）。
    ///
    /// 与 engine `RenderResult::primitives()` API 对称：调用方可对 engine 渲染结果与
    /// WebView 渲染结果统一以 `result.primitives()` 取图元，无需区分类型（字段仍保留供
    /// 需要按值取得 `RenderPrimitives` 的调用方使用）。
    pub fn primitives(&self) -> &RenderPrimitives {
        &self.primitives
    }
}

/// canvas_images 逐键内容指纹（发布侧 changed 判定；与键域无关，仅比较像素）。
fn pixel_fingerprint(rgba: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    rgba.hash(&mut hasher);
    hasher.finish()
}

fn render_result_to_webview(result: &RenderResult) -> WebViewRenderResult {
    WebViewRenderResult {
        primitives: result.display_list.primitives.clone(),
        dirty_rects: result.display_list.dirty_rects.clone(),
        timings: result.timings.clone(),
        animation_declarations: result.animation_declarations.clone(),
        animation_scopes: result.animation_scopes.clone(),
    }
}

/// [`WebView::apply_dom_mutations_and_render`] 的返回值：
/// `(渲染结果（脚本批量 defer 时为 `None`）, 新 HTML 快照, handle→唯一选择器映射)`。
type AppliedMutations = (Option<WebViewRenderResult>, String, HashMap<String, String>);

/// WebView 事件回调。
#[derive(Debug, Clone)]
pub enum WebViewEvent {
    /// 页面开始加载。
    LoadStart(String),
    /// 页面加载完成。
    LoadEnd(String),
    /// 页面加载失败。
    LoadFailed(String, String),
    /// 标题变更。
    TitleChanged(String),
    /// URL 变更。
    UrlChanged(String),
}

/// 事件回调函数类型。
pub type EventCallback = Rc<RefCell<dyn FnMut(&WebViewEvent)>>;

/// security-hardening M2-s8：violation 元素站 selector 的 JS 字符串转义（单引号/
/// 反斜杠——querySelector 字面量嵌入）。
fn escape_js_selector(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\'', "\\'")
}

/// s248：ImageData → canvas wire 串编码（`"w:h;r,g,b,a,..."`——shim drawImage/
/// createPattern/createImageBitmap 的 img 源消费形态，`__zw_get_image_wire`
/// 返回值契约）。
fn encode_image_wire(img: &ImageData) -> String {
    let mut out = format!("{}:{};", img.width, img.height);
    let mut first = true;
    for b in &img.pixels {
        if !first {
            out.push(',');
        }
        first = false;
        out.push_str(&b.to_string());
    }
    out
}

/// security-hardening M2-s3：待派发的 style 面 CSP 违规（元素站 target + 可选 link
/// error 事件载荷）。
struct PendingCspStyleViolation {
    effective_directive: String,
    blocked_uri: String,
    original_policy: String,
    /// 元素站 tag（"style" / "link" / 刀rpcsp-ss 动态 tag——shim getElementsByTagName 解析序号）。
    target_tag: String,
    /// 全量同名元素文档序序号。
    target_ordinal: usize,
    /// 元素站 selector（security-hardening M2-s8——运行时 img：createElement 产物
    /// 携带 `__zwSelector`，querySelector 解析目标元素）。
    target_selector: Option<String>,
    /// 刀spvsmp（style-sample 族）：元素站 handle（createElement 产物插入后仍
    /// handle-keyed——无 `__zwSelector`，querySelector 不可达；派发侧以
    /// `targetKeyHandle` 直传元素站，`__zw_dispatch_securitypolicyviolation`
    /// key 分支消费）。selector 在场时忽略（selector 优先）。
    target_handle: Option<String>,
    /// 外链 stylesheet 附带 link error 事件（abs href）。
    link_error: Option<String>,
    /// s412：被阻止的声明式 CSS module（`<style type=module>`）附带 error 事件
    ///（按 target_tag/target_ordinal 元素站派发——module 语义，普通 style 阻断
    /// 无 error 面；同元素双臂违规只在首个入队条目置位，防 error 双派）。
    style_error: bool,
    /// 刀rpvpos：SPV 位置归因（doc 行列 + sourceFile 覆盖）——img 运行时面经
    /// shim 捕获包解析（lane base 换算后 doc 行列 / 外链帧文件坐标）；其余面
    /// 0/None（派发侧 `|| 0`/documentURI 缺省回落旧形）。
    line: u32,
    column: u32,
    source_file: Option<String>,
    /// 刀rpvpos：statusCode 面值——blocked 元素取报 200（语料锚定近似：取报
    /// 脸面无真响应，runner 恒 200 服役形；FIXME: 真实响应状态随 fetch 管线
    /// 接入）；其余面 0（旧形）。
    status_code: u16,
    /// 刀spvsmp（script-sample 族）：SPV sample 字段（inline style 文本前 40 字符
    /// ——'report-sample' 门控由入队侧预裁）。None ＝ 无 sample 段（生成器省略
    /// 字段，既有页面 e.sample 默认 '' 零变化）；Some("") ＝ 政策无 opt-in 的
    /// no-opt-in 断言面。
    sample: Option<String>,
}

/// security-hardening M2-s2：被 CSP 阻止的 markup img（刀imgwild 起携违规面字段
/// ——SPV 随 error 事件同点派发）。blockedURI 按 report violation 语义：非
/// http(s) scheme 上报 scheme 名（CSP2/3 §report violation，Chrome 对齐
/// `data`），http(s) 保留完整 URL（icon-blocked / img-src-targeting 判据
/// `blockedURI.endsWith('/support/fail.png')`）。
struct PendingCspImgBlock {
    /// 绝对 URL（error 事件按 src 定位 img 元素）。
    url: String,
    effective_directive: String,
    blocked_uri: String,
    original_policy: String,
}

/// t8k：webview 进程内 WS 宿主的 connect-src 门（security-hardening M2-s5 同位——
/// fetch/XHR/beacon/eventsource 统一桥后的第四 connect-src 消费者；csp.rs
/// `is_connect_allowed` 已覆盖 ws/wss scheme）。拒绝 → violation 入共享队列（run 尾
/// document 站派发）+ err/close(1006) 快速失败（shim 收到即页面可见 onerror/onclose）。
struct CspGateWsHost {
    inner: std::sync::Arc<dyn zero_engine::ws_bridge::WsHost>,
    emitter: zero_engine::ws_bridge::WsEmitter,
    ctx: SecurityContext,
    page_url: std::sync::Arc<std::sync::Mutex<String>>,
    violations: std::sync::Arc<std::sync::Mutex<Vec<PendingCspStyleViolation>>>,
}

impl zero_engine::ws_bridge::WsHost for CspGateWsHost {
    fn connect(&self, id: &str, url: &str, protocols: &[String], origin: &str, cookie: &str) {
        let page = self.page_url.lock().map(|u| u.clone()).unwrap_or_default();
        let abs = zero_engine::resolve_document_url(&page, url);
        if let Some(violation) = self.ctx.check_connect(&abs) {
            if let Ok(mut queue) = self.violations.lock() {
                queue.push(PendingCspStyleViolation {
                    effective_directive: violation.effective_directive,
                    blocked_uri: violation.blocked_uri,
                    original_policy: violation.original_policy,
                    target_tag: String::new(),
                    target_ordinal: usize::MAX,
                    target_selector: None,
                    target_handle: None,
                    link_error: None,
                    style_error: false,
                    line: 0,
                    column: 0,
                    source_file: None,
                    status_code: 0,
                    sample: None,
                });
            }
            self.emitter.emit(
                id,
                zero_engine::ws_bridge::WsEvent::Error("csp-connect-src-blocked".to_string()),
            );
            self.emitter.emit(
                id,
                zero_engine::ws_bridge::WsEvent::Close {
                    code: 1006,
                    reason: String::new(),
                    clean: false,
                },
            );
            return;
        }
        self.inner.connect(id, url, protocols, origin, cookie);
    }
    fn send(&self, id: &str, data: &zero_engine::ws_bridge::WsData) {
        self.inner.send(id, data);
    }
    fn close(&self, id: &str, code: u16, reason: &str) {
        self.inner.close(id, code, reason);
    }
}

/// WebView — 可嵌入的网页渲染表面。
pub struct WebView {
    /// 配置。
    config: WebViewConfig,
    /// 渲染管线。
    pipeline: RenderPipeline,
    /// R3268 canvas 显示链路：CanvasRegistry（JS getContext 与 painter 共享）。
    canvas_registry: std::sync::Arc<std::sync::Mutex<zero_engine::js_dom_bridge::CanvasRegistry>>,
    /// js-dom M3 R100：持久 selector→handle 反查表（**倒置**的 handle→selector map）。
    ///
    /// 每次 mutation 应用后，把 `render_with_dom_mutations` 返回的 handle→唯一选择器
    /// 映射 merge 进来（key 取 selector）。JS 侧 `document.querySelector`/
    /// `getElementById` 命中后经 `__zw_handle_for_selector` 反查——命中则返回原
    /// handle proxy（`_proxyCache['@'+handle]` 同对象 identity），使跨 execute 的
    /// 元素引用（Vue `vm.$el` 持有的 `__n0` proxy vs 重新 query 的新 sel proxy）
    /// 身份统一，事件监听器（注册在 handle proxy 的 `_listenerStore` key 下）可达。
    /// 导航/load_html 换代时清空（旧页 handle 在新页无效，镜像 rect_bridge
    /// `HandleSelectorMap` 语义）。R77 验证的反查三件套形态，反查限定在 query
    /// 返回点（不做全局 `_wrapSelector` 前置——R77 教训 #7）。
    selector_handle_map: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>,
    /// js-dom M4 R145：[`Self::selector_handle_map`] 的**正置镜像**（handle→selector）。
    /// merge/清空与倒置表同步维护——`__zw_selector_for_handle` 回调（testdriver stub
    /// 对 handle-identity 元素解析稳定选择器）读取。
    handle_selector_forward: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>,
    /// T71（G1 Gap A 根修）：应用史 ledger——历批 apply 产出的 handle→唯一 selector
    ///（`end_script_batch` 逐批并入，latest-wins；512 键软上限，溢出清空——shim
    /// `_zwEvictedIdentBySel` 同款收缩约定）。换代重锚的跨批记忆：批内 apply 的
    /// ephemeral 预植让存活子树每批自愈重锚，但换代批里被摘除的 handle 族子树
    ///（R346 游离节点不产出 selector）从此不在任何批清单——同 sel 重挂后旧 handle
    /// 永久失锚（T69 caseG 根因）。本表保留其最后已知锚点，导航清零（随身份表
    /// 同点）。
    handle_selector_ledger: std::collections::HashMap<String, String>,
    /// T71 返修（R2/DF-2）：本 script batch 内合法移除的 handle 集（RemoveHandle
    /// 含子树后代柄、`Remove { selector }` apply 前反查命中）——换代掉项 warn 的
    /// 豁免集。`begin_script_batch` 清空，`end_script_batch` 取走消费。
    batch_removed_handles: std::collections::HashSet<String>,
    /// T71 返修（TV-1）：换代侧原因分类累计（跨批累加，诊断入口读取）。
    handle_registry_counters: HandleRegistryCounters,
    /// js-dom M3 R100：**共享 append-only** mutations 队列（页面生命周期内单实例）。
    ///
    /// 所有 `register_dom_callbacks` 调用（run_page_scripts / execute_script_with_dom /
    /// dispatch_event）都传**同一 Arc**——读回调（`__zw_get_text_handle` 等）天然看到
    /// 全量历史（HEAD 的「未清空 Vec」语义），写回调 append。apply 按
    /// [`Self::applied_mutations`] 游标只取**新增尾部**（旧批已应用到活 DOM，重放会
    /// 重复建节点）。导航/load_html 换代清空 + 游标归零 + 清 engine 历史。
    shared_mutations: std::sync::Arc<std::sync::Mutex<Vec<DomMutation>>>,
    /// [`Self::shared_mutations`] 的已应用游标（apply 尾部的起点）。
    applied_mutations: usize,
    /// 桥侧回调当前持有的 dom_html 快照 Arc——最近一次 `register_dom_callbacks`
    /// 站点发布（同名单重注册后者胜）。快照 Arc 被回调闭包捕获、无法换装新 Arc
    ///（engine `DOM_VIEW_GEN` 文档），apply/native 同步经 [`Self::sync_dom_html_bridge`]
    /// 就地写内容 + bump 宿主视图缓存代际。`None` = 尚无站点注册（同步 no-op）。
    dom_html_bridge: Option<std::sync::Arc<std::sync::Mutex<String>>>,
    /// T26（DF1-F1）：apply 重入护栏——[`Self::apply_pending_shared_mutations`] 整体
    /// 执行期间置位（round 2 DF2-F1 起：单步与两步路径都覆盖，见该函数入口注记）。
    ///
    /// 该函数尾部经 [`Self::execute_script`] 下发换代通知，而 execute_script 的 Ok
    /// 尾部会再触发本函数自身；无护栏时嵌套 execute 会把此刻排队的 mutation 抢先
    /// 应用——两步切分下样式子批先于 before-change 基线落地、外层再重复应用同批，
    /// `applied_mutations` 游标永久超前 M（同代后续 mutation 被 min() 钳制静默跳过
    /// 直到导航换代）；单步路径下换代钩子若再排队 mutation 即逐层重入（mutation-
    /// writing 定时器链无界递归直至栈耗尽）。execute_script 尾部见置位即跳过（外层
    /// 自会应用其尾部；嵌套脚本新排队的 mutation 留给下次 apply，既有生产者语义）。
    /// Arc + 原子而非裸 bool：Drop 守卫（round 2 DF2-F2）持 owned 克隆不借用 `self`
    /// 字段，守卫存活期间 flush 主体照常调用 `&mut self` 方法（尾部 execute_script
    /// 换代通知等）。
    applying_mutations: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// js-dom R150（M4）：布局 rect 快照（NodeId→rect，render 后刷新）——进程内
    /// `__zw_getBoundingClientRect` 回调的读取源。多进程路径由 renderer 的共享
    /// `rect_bridge::LayoutRectSnapshot` 承担；进程内 webview 此前无该桥（gBCR 恒零
    /// rect），testharness 用例的 `getBoundingClientRect`/MouseEvent offsetX 计算不可用。
    layout_rect_snapshot: zero_engine::rect_bridge::LayoutRectSnapshot,
    /// k217：共享 scrollable-overflow snapshot（scroll container NodeId → (scrollWidth,
    /// scrollHeight)）——render/apply 后 `refresh_layout_rect_snapshot` 从 HitTestCache
    /// 聚合填充（css-overflow-3 §scrollable），进程内 `__zw_getScrollOverflowArea` 回调读。
    /// 未填/未命中 → shim 回落 client 近似（零回归）。
    scroll_overflow_snapshot: zero_engine::rect_bridge::ScrollOverflowSnapshot,
    /// uievents-compat M3 尾簇 4：runner 探测环上一次结构性刷新的 shim html 基线
    /// （`refresh_if_html_changed` 差分基线——remove→re-append 的净零变更须经历两个
    /// 状态各刷新一次，cached_html 等值判定会漏掉回程）。
    runner_probe_html: Option<String>,
    /// HTTP 客户端。
    http_client: HttpClient,
    /// 进程内 JavaScript 沙箱（`external_script` 为 None 时使用）。
    js_sandbox: Option<Box<dyn zero_script_sandbox::Sandbox>>,
    /// 裸 [`Self::execute_script`] 入口的 shim host 桥是否已武装（T26 修复的
    /// 逐调用重注册回归，2026-10-31）：`register_dom_callbacks` 以新 Arc 重绑
    /// shim DOM 桥状态，runner 探测环高频调用下会打断 iframe 文档异步物化
    /// （form-url-encoding 面 iframe onload 全体不达、encode-form 0P）。
    /// 武装一次后跳过；`ensure_sandbox` 重建沙箱时复位，每页 `run_page_scripts`
    /// 的常规武装不受此旗标影响。
    dom_bridge_host_armed: bool,
    /// IndexedDB 同步宿主桥（进程内 sandbox 路径）。
    indexed_db_bridge: zero_engine::IndexedDbBridge,
    /// CacheStorage 同步宿主桥（进程内 sandbox 路径）。
    cache_storage_bridge: zero_engine::CacheStorageBridge,
    opfs_bridge: zero_engine::OpfsBridge,
    /// IndexedDB origin 的可信页面 URL 来源。
    page_url_wire: std::sync::Arc<std::sync::Mutex<String>>,
    /// Stable in-process client identity for Service Worker message routing.
    service_worker_client_id: String,
    /// Current Document generation used to isolate worker message queues.
    service_worker_client_generation: std::sync::Arc<AtomicU64>,
    /// Host-completed async JS callbacks queued by synchronous sandbox callbacks.
    async_callback_rx: mpsc::Receiver<(String, String)>,
    async_callback_tx: mpsc::Sender<(String, String)>,
    pending_timer_callbacks: std::sync::Arc<AtomicUsize>,
    /// Serializes async iframe navigation fetches through the one-fetch-per-worker runtime slot.
    async_navigation_fetch_lock: std::sync::Arc<std::sync::Mutex<()>>,
    /// Number of async iframe navigation fetches waiting for host completion.
    async_navigation_fetches_in_flight: std::sync::Arc<AtomicUsize>,
    async_navigation_results: std::sync::Arc<std::sync::Mutex<HashMap<String, String>>>,
    /// Manager events observed by one in-process Service Worker waiter but
    /// still owned by another caller.
    service_worker_event_backlog: std::sync::Arc<std::sync::Mutex<Vec<ServiceWorkerManagerEvent>>>,
    /// In-process Service Worker fetch events still eligible for page-side body
    /// cancel/abort back-propagation（event_id → registration_id；有界 FIFO）。
    service_worker_fetch_event_registry: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<(u64, u64)>>>,
    /// DOM shim（generate_js_dom_shim）是否已注入沙箱（M2：幂等保护——
    /// 重复执行会重置 _nodeMap 丢失监听器，故只注入一次）。
    js_shim_initialized: bool,
    /// performance-api-compat M2-S1：long task 观察槽（ensure_js_shim 装配）——sandbox
    /// 观察器推入超阈值执行耗时，任务边界处 [`Self::drain_long_task_entries`] 排空发射。
    long_task_slot: Option<std::sync::Arc<std::sync::Mutex<Vec<f64>>>>,
    /// event-loop-spec M2 MO-S1：host 侧 mutation 通知排空开关（`drain_native_mutations_to_mo`）。
    /// 2026-09-12 ②b default-on（opt-out `ZW_MO_HOST_TRIGGER=0`）：MO 通知是行为时序变更，
    /// 经 DC-3 门禁（kill-switch 下 A/B 零回归 + 全量 make test ON 臂绿，见
    /// evidence/2026-09-12-m2-mo-host-trigger-default-on.md）后翻默认。测试经
    /// [`WebView::set_mo_host_trigger`] 直设（避免进程级 env 竞态）。
    mo_host_trigger: bool,
    /// R384（js-dom M5）：本 WebView 最近一次 install 时的引擎 native 线程局部代际
    ///（`dom_bindings::state_generation`）。install 前不符 → 缓存属于别的 Isolate，
    /// 先 reset 再装（跨 WebView 双缓存 panic 闭合）；相符 → 复用（同 WebView 跨
    /// execute 的 native 对象 identity 保留）。仅 V8 路径消费（QuickJS 绑定无
    /// Isolate 绑定模板缓存，安装即全量重建）。
    #[cfg(feature = "v8")]
    native_state_gen: Option<u64>,
    /// Native DOM bindings are installed for the current sandbox context.
    #[cfg(any(feature = "v8", feature = "quickjs"))]
    native_installed_for_gen: bool,
    /// 外部 JS 执行器（专用 JS 线程）。
    external_script: Option<ExternalScriptExecutor>,
    /// iframe 绘制收集专用执行器。页面脚本占住 JS worker 时不能等满通道超时。
    iframe_paint_collect: Option<ExternalScriptExecutor>,
    /// 外链脚本源获取器（进程内/headless 路径 fetch 外链脚本源）。
    script_source_fetcher: Option<ScriptSourceFetcher>,
    /// s256：native 通道动态 `import()` 取回延迟提供器（headless/runner 建模
    /// trickle 慢模块源；None = 无延迟）。
    dynamic_import_fetch_delay: Option<DynamicImportFetchDelay>,
    /// Structured Service Worker script response fetcher.
    service_worker_script_fetcher: Option<ServiceWorkerScriptFetcher>,
    image_source_fetcher: Option<ImageSourceFetcher>,
    /// R34xx：同步 `__zw_fetch` 处理器（headless/testharness 本地资源路径）。
    fetch_handler: Option<zero_engine::fetch_bridge::FetchHandler>,
    /// 当前 URL。
    current_url: Option<String>,
    /// T13 S5：上次 CanvasRegistry 代际清理时的文档 URL（代际门锚）。
    ///
    /// `prepare_document_state` 每次进入都递增 document_generation/navigation_epoch
    /// ——代际数无法判别 same-navigation 误判重入（lazy 尾图 is_loading()==false 窗，
    /// 见该方法内注释），门取「上次清理 URL 恒等」：同 URL 重入落在活文档上不清，
    /// 旧文档条目延至下一异址导航回收（新文档 getContext 取新 id，旧条目不可达，
    /// 仅延迟回收、无语义面）。
    canvas_cleared_url: Option<String>,
    /// 当前导航 epoch（user-action node identity scope）。
    navigation_epoch: u64,
    /// 当前 live Document generation。
    document_generation: u64,
    /// 当前 focus owner。
    focus_owner: Option<zero_page_runtime::PageNodeRef>,
    /// uievents-compat M2 片 1：指针悬停目标唯一选择器（合成指针——宿主激活/驱动
    /// pointer_move 前置跨界序的基准；导航经导航重置点清空，与 shim 悬停态同生命周期）。
    pointer_over: Option<String>,
    /// uievents-compat M2 片 1：同目标连击计数（dblclick 判定——UI Events §5.2.2
    /// detail 按连击计数；目标变化即重置；headless 无时间窗，同目标连击近似）。
    click_streak_target: Option<String>,
    /// dnd-compat M3：宿主拖放会话状态机（mousedown 命中可拖元素武装，move/up/cancel
    /// 驱动 drag* 事件序——`apply_drag_input` 单入口；导航经导航重置点随会话废弃）。
    drag_input: DragInputState,
    /// pointerlock-compat M3 s3：宿主指针锁定镜像（shim grant/exit 经 §6.5 host 桥
    /// 通知写；锁定态宿主指针输入 `apply_locked_pointer_move` 单入口改道锁目标；
    /// 导航随导航重置点清零）。Arc 共享形同 selector_handle_map——host 桥闭包持
    /// 同一副本，三武装点（execute_script_with_dom / run_page_scripts / dispatch）
    /// 并列注册，浏览器与 runner 路径无分叉。
    pointer_lock: std::sync::Arc<std::sync::Mutex<PointerLockState>>,
    /// 同上——当前连击计数。
    click_streak_count: u32,
    /// 当前文档页面脚本是否已经执行。
    page_scripts_initialized: bool,
    /// security-hardening M2-s2：被 CSP 阻止的 markup img 队列——fetch 阶段
    /// （load_html）sandbox 未装且页面 listener 未注册，error 事件延后到
    /// run_page_scripts 起点（shim 就绪后）统一派发；刀imgwild 起随附违规面字段
    /// （SPV 事件同点派发——report-blocked-data-uri / icon-blocked /
    /// img-src-targeting 判据）。
    pending_csp_img_blocks: Vec<PendingCspImgBlock>,
    /// 刀imgrt（wptfyi-network 刀117 imageset 顶层面）：解析期 `<img>` plain src
    /// 成功取回的 Resource Timing 待发射 URL 队列——fetch 阶段（load_html 前）
    /// sandbox 未装，条目延后到 [`Self::drain_pending_csp_events`] 统一发射
    ///（刀st-script-rt 沙箱 execute 发射形同构；spec 条目 name = 请求 URL，
    /// mixed 升级替身不换名——原始 markup 可见 URL）。
    /// https://w3c.github.io/resource-timing/#processing-model
    pending_img_rt_urls: Vec<String>,
    /// security-hardening M2-s3：被 CSP 阻止的 style 面（inline `<style>` / 外链
    /// stylesheet）violation 队列——元素站派发需 shim 就绪 + 页面 listener 注册，
    /// 延后到 run_page_scripts 页面脚本之后统一派发。
    pending_csp_style_violations: Vec<PendingCspStyleViolation>,
    /// s413（html-semantics M2）：被 CSP 阻止的 `<style>` 元素全量文档序序号——
    /// 声明式 module map 注册排除面（阻止的 module 不可 import）。gate_inline_styles
    /// 每载赋值重置（CSP 关闭分支清空）。刀rpcsp-ss：Arc 化共享 shim
    /// `__zwCspBlockedStyleOrds` 检查点（styleSheets 列表排除被阻止 sheet——被阻止
    /// `<style>` 不产 sheet，Chrome 同真值），门写入与 JS 读同代即见。
    csp_blocked_style_ordinals: std::sync::Arc<std::sync::Mutex<Vec<usize>>>,
    /// s413（html-semantics M2）：声明式 CSS module map——parse 期 `<style
    /// type=module specifier>` 注册（首遇为准，CSP 阻止者排除），键 = specifier
    /// 属性按页面 URL 解析。静态/动态 import 命中免 fetch 直接合成 CSSStyleSheet
    /// 模块（Arc：shim/native 回调闭包 'static 捕获）。load_html 每载重建。
    /// https://github.com/MicrosoftEdge/MSEdgeExplainers/blob/main/ShadowDOM/explainer.md
    declarative_css_modules: std::sync::Arc<Vec<(String, String)>>,
    /// security-hardening M2-s5：connect 面被阻止 violation 共享队列（Arc——`__zw_fetch`
    /// 回调为 'static 闭包，运行期推入；run 尾统一元素站/document 站派发）。
    pending_csp_connect_violations: std::sync::Arc<std::sync::Mutex<Vec<PendingCspStyleViolation>>>,
    /// 刀rpvpos：SPV 位置归因 lane base——run_page_scripts 交付循环按当前执行的
    /// inline 脚本 first_code_line−1 置位（k270 catch_doc_line_base 同源换算基；
    /// 外链/module/runner data-inline 投递形清零——行号属脚本自身文件坐标不换
    /// 算）。shim 捕获窗经 `__zwSpvLineBase` 回调同步读。Arc+Atomic：shim 回调
    /// 闭包不能借 &mut self；base 只在脚本同步执行窗精确（跨脚本存留不回零，
    /// timer/promise 窗触发按最后车道近似——corpus 位置面均为同步体）。
    csp_lane_line_base: std::sync::Arc<std::sync::atomic::AtomicI64>,
    /// 来源页 URL（导航前的 current_url；`document.referrer` 读，sync 到 pipeline）。
    referrer: Option<String>,
    /// 页面标题。
    title: Option<String>,
    /// 是否正在加载。
    loading: bool,
    /// T13 R1：loading 翻转沿闩——值实际变化时置位，`take_loading_flip` 消费；
    /// renderer 主循环 tick 据此重锚延迟回收 deadline（初载相补充锚；CDP 导航流
    /// 的主锚是 LoadComplete——预算渲染路径不走 `set_loading(false)`，翻转沿首载
    /// 后不再置位）。单 pending 槽合并语义。
    loading_flip: bool,
    /// 上次渲染结果。
    last_render: Option<WebViewRenderResult>,
    /// 最新帧的 canvas_images（内联 SVG 栅格 / Canvas 位图 / 滤镜 isolate 产物），
    /// bool = 相对上一帧内容是否变化（新 key 或像素指纹不同）。
    /// 每次渲染整体替换（不 drain）：稳态帧发布侧只取 new/changed；compositor
    /// 断线回退的 RequestFrame 会清 sent_image_keys 全量重发布，此时必须仍有
    /// 完整暂存可取——drain 语义会让回退后 SVG/Canvas 永久空白。
    pending_canvas_images: Vec<(u64, u32, u32, Vec<u8>, bool)>,
    /// canvas_images 逐键像素指纹（上一次渲染的 simple_hash(rgba)），驱动 changed 标记。
    canvas_fingerprints: HashMap<u64, u64>,
    /// 缓存的 HTML（用于 inject_css 重新渲染）。
    cached_html: String,
    /// 刀k324（wptfyi-html）：装载原文（load_html 入参——run_page_scripts 发布给
    /// head 写流源码尾合并的 token 流基面）。cached_html 会被 mutation 快照
    /// apply_mutations 的再序列化形覆盖（`</head><body>` 边界插入＋实体转义毁
    /// 写流合并所需的原始 token 序），本字段不复位＝原文面；每文档装载点重置。
    page_source_original: String,
    /// 缓存的 CSS（用于 render 重新渲染）。
    cached_css: String,
    /// s174：子资源抓取期暂存的外链 CSS 结构化条目（`(位次结构路径, 表文本)`，文档
    /// 序），配对本代 document_generation——`load_html` 换代后仅消费同代暂存（直接
    /// load_html 不受旧页残留影响），发布进 engine entries 槽（collector 文档序交错
    /// 装配，s167 槽语义）。None = 本代无静态外链条目（`load_html` css 参数回落
    /// blob 发布，嵌入者自定义 CSS 通道不变）。
    pending_external_css_entries: Option<(u64, Vec<(String, String)>)>,
    /// s177：最近一次 [`Self::load_html`] 实际向 engine 发布的外链条目镜像——条目
    /// 发布时为条目表，blob 回落时为空。多进程 renderer runtime 同步咽喉读取
    /// （[`Self::external_css_entries`]），随 js worker SetDomSnapshot 钉版下发；
    /// 每次加载无条件覆盖（含清空），跨文档残留不可能存活。
    published_external_css_entries: Vec<(String, String)>,
    /// 事件回调列表。
    event_callbacks: Vec<Option<EventCallback>>,
    /// Service Worker 注册表。
    sw_registry: ServiceWorkerRegistry,
    /// 真实 Service Worker runtime/registration 单一 owner。
    sw_manager: std::sync::Arc<std::sync::Mutex<ServiceWorkerManager>>,
    /// Web Worker 实例（Dedicated Worker）。
    workers: HashMap<u64, WorkerRuntime>,
    /// Worker ID 生成器。
    next_worker_id: u64,
    /// WASM 实例缓存 — JS 端 WebAssembly.instantiate() 自动桥接到 wasm-sandbox。
    wasm_instances: HashMap<u64, WasmInstance>,
    /// WASM 导出函数签名缓存（按 instance_id）— 桥接层按声明类型做 JS ↔ wasm
    /// 值转换（i64 ↔ BigInt、f32/f64 ↔ Number），不再把一切参数按 i32 截断
    /// （page-wasm M1 切片 2）。
    wasm_descriptors: HashMap<u64, Vec<zero_wasm_sandbox::ExportDescriptor>>,
    // HTTP 响应缓存（性能门禁优化 S6，2026-08-08）：统一走
    // zero_net::shared_http_cache()——webview / fetch_proxy / net_pool 共享一份，
    // 避免同一 URL 在不同路径反复走网络。
    /// 已解码图片子资源缓存（`<img src>` 等）。
    ///
    /// 由 `fetch_url` 在导航时抓取 + 解码填充（见 `fetch_image_subresources`），
    /// 供下游渲染器（browser 的 render_cpu/render_gpu）绘制时消费——`<img>` 才能
    /// 显示真实像素而非占位（goal doc DC-13 P1「图片子资源 / ImageCache 未贯通」）。
    image_cache: ImageCache,
    /// media-playback M2a 切片 5：生产侧播放器注册表（settle 登记源字节；宿主桥
    /// play/pause/currentTime 真值 + 渲染泵 tick_all 帧推进——后续接线消费）。
    video_players: std::sync::Arc<std::sync::Mutex<crate::video_registry::VideoPlayerRegistry>>,
    /// media-playback M3 切片 2（2026-09-03，WPT runner 注册竞态消除）：媒体源字节
    /// 按需供给方——宿主桥 play 未命中（源未登记）时同步取字节补登记，消除「重试
    /// 等下一 tick」的时序依赖（fixture-mounted runner 形态：嵌入方持 wpt-data 根
    /// 路径知识，registry/webview 不感知文件系统布局）。
    media_source_provider: std::sync::Mutex<Option<MediaSourceProvider>>,
    /// media-audio M3 切片 2（D1 批复）：Web Audio 最小面注册表（AudioContext
    /// 图推进 + NullSink 可观测；宿主桥 __zwWA* 回调 + 音频泵 advance 消费）。
    webaudio: std::sync::Arc<std::sync::Mutex<crate::webaudio_registry::WebAudioRegistry>>,
    /// 已抓取图片的固有尺寸（url hash → (w,h)），resize/render 时回填 pipeline。
    cached_image_sizes: HashMap<u64, (f32, f32)>,
    /// 脚本批量渲染进行中（`begin_script_batch`…`end_script_batch`）——apply 跳过
    /// 渲染消费与图片子资源扫描，批量边界统一执行（见 [`Self::begin_script_batch`]）。
    script_batch_active: bool,
    /// t2-pb1 F2（首轮缺陷审查 2026-10-02）：本批是否 apply 过任何 DOM 变更。
    /// `end_script_batch` 无变更时不重渲染——事件循环每 16ms tick 都会开/合批量边界，
    /// 无脏标记时有内容页面每 tick 全量 render_html（解析+样式+布局+绘制）+ 图片
    /// 子资源扫描（首页 tEvidence 2750ms→14997ms 回退根因）。
    script_batch_dirty: bool,
    /// 批量期间各次 apply 产出的 handle→唯一选择器累积（`end_script_batch` 重锚用）。
    batch_handle_selectors: HashMap<String, String>,
    /// 批量期间图片子资源异步预取在途表（fetch_url → ResourceLoader 接收端）。
    /// `apply_dom_mutations_and_render` 批量臂快照产出后立即提交，`end_script_batch`
    /// 的 `fetch_image_subresources` 统一收包解码，避免图片网络等待独占批量收尾。
    batch_image_prefetch: HashMap<String, mpsc::Receiver<zero_net::FetchJobResult>>,
    /// ratio-only 图片信号（url hash → width/height 比，CSS §10.3.2 仅 SVG 出现）。
    /// %-dim / viewBox-only SVG 无确定固有尺寸、仅有 viewBox 宽高比，布局仅设 aspect_ratio。
    cached_image_ratios: HashMap<u64, f32>,
    /// no-ratio 图片信号（url hash → (真实固有宽, 真实固有高)，各 Option，CSS §10.3.2 仅 SVG）。
    /// width/height 非双绝对且无 viewBox 的 SVG 既无确定固有尺寸也无固有宽高比，布局不设
    /// aspect_ratio，缺失维按 default object size（宽 300 / 高 150）回退。
    cached_image_no_ratio: HashMap<u64, (Option<f32>, Option<f32>)>,
    /// s293（html-semantics M2）：运行核 settle 待补同步的 img 选中源 URL 队列。shim
    /// 位图 settle 臂经 `__zwImgSyncRuntimeTable` 入队（回调闭包持 Arc 克隆，&mut 排空
    /// 在 [`Self::apply_runtime_image_syncs`]——异步回调泵轮内逐 resolve 后调用）。
    runtime_img_sync_pending: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    /// s293：已补同步进 cached_* 三表的运行时图片信号。IDL 布局信号门（s292
    /// `__zwImgHasIntrinsicSignal`）注册期快照冻结，运行时 cached_* 插入对它不可见——
    /// 门经本容器并列查询补表增量。
    runtime_img_sync_applied: std::sync::Arc<std::sync::Mutex<RuntimeImageSignalTables>>,
    /// CSS font-family → font_id，供 paint 解析 font-weight 粗体 face。
    font_resolver: std::collections::HashMap<String, u32>,
    /// per-family 行度量与 `ex`/`ch` aspect 映射。字体相对单位默认启用；
    /// `line-height:normal` 默认对显式族名使用真实度量。
    font_metric_map: zero_render_foundation::font::FontFamilyMetricMap,
    /// 用户颜色方案偏好。
    prefers_color_scheme: PrefersColorSchemeValue,
    /// 渲染媒体类型（DC-12 @media print/screen；R1992）。默认 `Screen` = 零行为变更。
    media_type: MediaType,
    /// 用户打印页面设置（T61 打印预览设置面板；None = 沿用 `@page`/引擎默认）。
    print_page_setup: Option<zero_engine::PrintPageSetup>,
    /// 是否跳过调试属性指示器（R1996）。默认 true：指示器不属于网页内容。
    /// 持久化到字段，resize 重建 pipeline 后按下推，避免设置丢失。
    skip_indicators: bool,
    /// M2-S1b（compositor-animation-continuity）：合成动画导出开关。默认 false =
    /// 零行为变更；开启后全量渲染帧导出可合成动画声明与 paint 作用域
    /// （镜像 `set_media_type` 的持久化 + 即时下推模式）。
    compositor_animations: bool,
    /// 安全上下文（HSTS + 混合内容 + CSP）。
    security_context: SecurityContext,
}

/// T26 round 2（DF2-F2）：[`WebView::applying_mutations`] 护栏的 Drop 守卫——构造
/// 置位，drop 清除；panic unwind 经 drop 路径同样复位，任何出口都不残留置位卡死
/// 后续 flush。持 [`std::sync::Arc`] 克隆而非借用 `self` 字段（借用会在守卫存活
/// 期间封死 flush 主体的 `&mut self` 调用——尾部 execute_script 换代通知等）。
struct ApplyingMutationsGuard(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl ApplyingMutationsGuard {
    /// 置位并持有护栏（单层即可：置位期间嵌套 flush 的唯一入口 execute_script
    /// 尾部见置位即跳过，不会嵌套构造）。
    fn arm(flag: &std::sync::Arc<std::sync::atomic::AtomicBool>) -> Self {
        flag.store(true, Ordering::Relaxed);
        Self(flag.clone())
    }
}

impl Drop for ApplyingMutationsGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

impl WebView {
    /// 创建新的 WebView。
    pub fn new(config: WebViewConfig) -> Self {
        Self::new_with_indexed_db_owner(config, IndexedDbOwner::in_memory())
    }

    /// 使用宿主提供的 IndexedDB owner 创建 WebView。
    ///
    /// 同一 browsing context 的 WebView 可共享一个 owner；private context 应使用独立的
    /// [`IndexedDbOwner::in_memory`] owner。
    pub fn new_with_indexed_db_owner(config: WebViewConfig, indexed_db_owner: IndexedDbOwner) -> Self {
        let mut pipeline = RenderPipeline::new(config.width as f32, config.height as f32);
        let canvas_registry: std::sync::Arc<std::sync::Mutex<zero_engine::js_dom_bridge::CanvasRegistry>> =
            match config.canvas_registry.clone() {
                Some(shared) => shared,
                None => std::sync::Arc::new(std::sync::Mutex::new(zero_engine::js_dom_bridge::CanvasRegistry::new())),
            };
        pipeline.set_canvas_registry(Some(canvas_registry.clone()));
        // R1996：调试属性指示器（border-collapse/border-spacing/break/overflow-wrap 等，
        // 绘制于元素边角的彩色标记）默认**跳过**——WebView 是生产嵌入 API，不应显示
        // 调试标记。需要指示器的嵌入者（dev 工具）可调 `set_skip_indicators(false)`
        // 开启；该选择持久化在 WebView 字段中，resize 重建 pipeline 后会重新下推。
        pipeline.set_skip_indicators(true);
        let http_client = match config.http_timeout_secs {
            Some(secs) => HttpClient::with_timeout(secs),
            None => HttpClient::new(),
        };
        let external_script = config.external_script.clone();
        let script_source_fetcher = config.script_source_fetcher.clone();
        let dynamic_import_fetch_delay = config.dynamic_import_fetch_delay.clone();
        let service_worker_script_fetcher = config.service_worker_script_fetcher.clone();
        let image_source_fetcher = config.image_source_fetcher.clone();
        let fetch_handler = config.fetch_handler.clone();
        let indexed_db_handler = indexed_db_owner.handler();
        let cache_storage_handler = indexed_db_owner.cache_storage_handler();
        let opfs_handler = indexed_db_owner.opfs_handler();
        let indexed_db_bridge = zero_engine::IndexedDbBridge::new(indexed_db_handler);
        let cache_storage_bridge = zero_engine::CacheStorageBridge::new(cache_storage_handler);
        let opfs_bridge = zero_engine::OpfsBridge::new(opfs_handler);
        let page_url_wire = std::sync::Arc::new(std::sync::Mutex::new(String::from("about:blank")));
        let service_worker_client_id = format!("webview-{}", NEXT_WEBVIEW_ID.fetch_add(1, Ordering::Relaxed));
        let service_worker_client_generation = std::sync::Arc::new(AtomicU64::new(0));
        let (async_callback_tx, async_callback_rx) = mpsc::channel();
        let pending_timer_callbacks = std::sync::Arc::new(AtomicUsize::new(0));
        let async_navigation_fetch_lock = std::sync::Arc::new(std::sync::Mutex::new(()));
        let async_navigation_fetches_in_flight = std::sync::Arc::new(AtomicUsize::new(0));
        let async_navigation_results = std::sync::Arc::new(std::sync::Mutex::new(HashMap::new()));
        let service_worker_event_backlog = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let service_worker_fetch_event_registry =
            std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new()));
        // 懒创建：js_sandbox 延后到首次实际执行脚本时初始化（见 ensure_sandbox）。
        // 无脚本页面（多数 WebView 页面）不创建 V8 isolate，显著降低常驻内存
        // （RSS ~0.2G/实例）；首次执行脚本时才有初始化成本，行为等价。
        let js_sandbox = None;
        Self {
            config,
            pipeline,
            canvas_registry,
            dom_bridge_host_armed: false,
            selector_handle_map: std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            handle_selector_forward: std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            handle_selector_ledger: std::collections::HashMap::new(),
            batch_removed_handles: std::collections::HashSet::new(),
            handle_registry_counters: HandleRegistryCounters::default(),
            shared_mutations: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            applied_mutations: 0,
            dom_html_bridge: None,
            applying_mutations: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            layout_rect_snapshot: zero_engine::rect_bridge::new_layout_rect_snapshot(),
            scroll_overflow_snapshot: zero_engine::rect_bridge::new_scroll_overflow_snapshot(),
            runner_probe_html: None,
            http_client,
            js_sandbox,
            indexed_db_bridge,
            cache_storage_bridge,
            opfs_bridge,
            page_url_wire,
            service_worker_client_id,
            service_worker_client_generation,
            async_callback_rx,
            async_callback_tx,
            pending_timer_callbacks,
            async_navigation_fetch_lock,
            async_navigation_fetches_in_flight,
            async_navigation_results,
            service_worker_event_backlog,
            service_worker_fetch_event_registry,
            js_shim_initialized: false,
            long_task_slot: None,
            mo_host_trigger: std::env::var("ZW_MO_HOST_TRIGGER").as_deref() != Ok("0"),
            #[cfg(feature = "v8")]
            native_state_gen: None,
            #[cfg(any(feature = "v8", feature = "quickjs"))]
            native_installed_for_gen: false,
            external_script,
            iframe_paint_collect: None,
            script_source_fetcher,
            dynamic_import_fetch_delay,
            service_worker_script_fetcher,
            image_source_fetcher,
            fetch_handler,
            current_url: None,
            canvas_cleared_url: None,
            navigation_epoch: 0,
            document_generation: 0,
            focus_owner: None,
            pointer_over: None,
            click_streak_target: None,
            click_streak_count: 0,
            drag_input: DragInputState::new(),
            pointer_lock: std::sync::Arc::new(std::sync::Mutex::new(PointerLockState::new())),
            page_scripts_initialized: false,
            pending_csp_img_blocks: Vec::new(),
            pending_img_rt_urls: Vec::new(),
            pending_csp_style_violations: Vec::new(),
            pending_csp_connect_violations: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            csp_lane_line_base: std::sync::Arc::new(std::sync::atomic::AtomicI64::new(0)),
            csp_blocked_style_ordinals: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            declarative_css_modules: std::sync::Arc::new(Vec::new()),
            referrer: None,
            title: None,
            loading: false,
            loading_flip: false,
            last_render: None,
            pending_canvas_images: Vec::new(),
            canvas_fingerprints: HashMap::new(),
            cached_html: String::new(),
            page_source_original: String::new(),
            cached_css: String::new(),
            pending_external_css_entries: None,
            published_external_css_entries: Vec::new(),
            event_callbacks: Vec::new(),
            sw_registry: ServiceWorkerRegistry::new(),
            sw_manager: std::sync::Arc::new(std::sync::Mutex::new(ServiceWorkerManager::new())),
            workers: HashMap::new(),
            next_worker_id: 1,
            wasm_instances: HashMap::new(),
            wasm_descriptors: HashMap::new(),
            image_cache: ImageCache::default(),
            video_players: std::sync::Arc::new(
                std::sync::Mutex::new(crate::video_registry::VideoPlayerRegistry::new()),
            ),
            media_source_provider: std::sync::Mutex::new(None),
            webaudio: std::sync::Arc::new(std::sync::Mutex::new(crate::webaudio_registry::WebAudioRegistry::new())),
            cached_image_sizes: HashMap::new(),
            script_batch_active: false,
            script_batch_dirty: false,
            batch_handle_selectors: HashMap::new(),
            batch_image_prefetch: HashMap::new(),
            cached_image_ratios: HashMap::new(),
            cached_image_no_ratio: HashMap::new(),
            runtime_img_sync_pending: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            runtime_img_sync_applied: std::sync::Arc::new(std::sync::Mutex::new(RuntimeImageSignalTables::default())),
            font_resolver: HashMap::new(),
            font_metric_map: HashMap::new(),
            prefers_color_scheme: PrefersColorSchemeValue::Light,
            media_type: MediaType::Screen,
            print_page_setup: None,
            skip_indicators: true,
            compositor_animations: false,
            security_context: SecurityContext::new(),
        }
    }

    /// 注册事件回调。
    ///
    /// 回调在 load_html / load_url / fetch_url 等操作触发状态变更时调用。
    /// 返回回调的索引，可用于后续移除。
    pub fn on_event(&mut self, callback: impl FnMut(&WebViewEvent) + 'static) -> usize {
        // CSS-07: 使用 Option 槽位，避免 remove 后索引偏移
        let callback = Rc::new(RefCell::new(callback)) as Rc<RefCell<dyn FnMut(&WebViewEvent)>>;
        // 尝试复用已移除的空槽位
        if let Some(empty_slot) = self.event_callbacks.iter().position(|s| s.is_none()) {
            self.event_callbacks[empty_slot] = Some(callback);
            return empty_slot;
        }
        let idx = self.event_callbacks.len();
        self.event_callbacks.push(Some(callback));
        idx
    }

    /// 移除事件回调。
    ///
    /// 传入 `on_event` 返回的索引。返回 `true` 表示成功移除。
    pub fn remove_event_callback(&mut self, index: usize) -> bool {
        if index < self.event_callbacks.len() && self.event_callbacks[index].is_some() {
            self.event_callbacks[index] = None;
            true
        } else {
            false
        }
    }

    /// 内部：分发事件到所有已注册的回调。
    fn emit_event(&self, event: &WebViewEvent) {
        for slot in self.event_callbacks.iter().flatten() {
            let mut cb = slot.borrow_mut();
            cb(event);
        }
    }

    /// 抓取外链 CSS 与 `<img>` 子资源，并设置 pipeline 文档 URL。
    fn prepare_page_subresources(&mut self, html: &str, page_url: &str) -> String {
        self.pipeline.set_document_url(Some(page_url));
        self.pipeline.set_referrer(self.referrer.as_deref());
        let (external_entries, external_css) = self.resolve_external_css(html, page_url);
        // s174：条目随本代 generation 暂存，`load_html` 换代后配对消费发布（直接
        // load_html 无同代暂存 → css 参数回落 blob 发布，通道不变）。
        self.pending_external_css_entries = Some((self.document_generation, external_entries));
        // R1794：外链 CSS + inline `<style>` 块中的 `url()` 图片引用一并抓取。
        let mut combined_css = external_css.clone();
        combined_css.push('\n');
        combined_css.push_str(&extract_html_style_text(html));
        let css_image_urls = extract_css_image_urls(&combined_css);
        let (image_sizes, image_ratios, image_no_ratio, image_natural_sizes) =
            self.fetch_image_subresources(html, page_url, &css_image_urls);
        self.cached_image_sizes = image_sizes.clone();
        self.cached_image_ratios = image_ratios.clone();
        self.cached_image_no_ratio = image_no_ratio.clone();
        self.pipeline.set_image_sizes(image_sizes);
        self.pipeline.set_image_natural_sizes(image_natural_sizes);
        // R34xx：@font-face 字体同步加载（headless/testharness 路径——canvas 文本像素光栅
        // 与页面文本的字体栈）。经 image_source_fetcher（wpt-data 文件映射）取字节 →
        // load_font + register_family_alias 进 canvas 注册表共享加载器。浏览器路径
        // （fetcher=None）跳过（async_load 既有 live 字体路径不变）。
        self.load_page_font_faces(&combined_css, page_url);
        self.pipeline.set_image_ratios(image_ratios);
        self.pipeline.set_image_no_ratio(image_no_ratio);
        external_css
    }

    /// R34xx：把系统 sans-serif（DejaVu/Liberation 等带 kern 数据的真字体）预载入 canvas
    /// 注册表共享 FontLoader 并注册为 'sans-serif'（canvas 默认字体的 kerning 面——
    /// 2d.text.drawing.style.fontKerning 的 measure 宽度对比依赖默认字体有 kern 数据；
    /// 镜像 reftest 路径的 load_system_fonts）。headless/testharness 专用；无匹配字体
    /// 或浏览器路径（fetcher=None 场景同样走，无 fetcher 依赖）静默跳过。
    pub fn load_canvas_system_sans_font(&mut self) {
        const CANDIDATES: [&str; 5] = [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
        ];
        let Some(path) = CANDIDATES.iter().find(|p| std::path::Path::new(p).exists()) else {
            return;
        };
        let Ok(bytes) = std::fs::read(path) else {
            return;
        };
        let Ok(reg) = self.canvas_registry.lock() else {
            return;
        };
        let Ok(mut loader) = reg.font_loader.lock() else {
            return;
        };
        if let Ok(id) = loader.load_font(&bytes) {
            loader.register_family_alias("sans-serif", id);
            loader.register_family_alias("sans-serif:700", id);
            loader.register_family_alias("serif", id);
            loader.register_family_alias("monospace", id);
        }
    }

    /// 注入 iframe 绘制收集执行器。
    ///
    /// 多进程 renderer 用有界等待，避免预算重渲染和 mutation drain 在 JS worker
    /// 忙时卡住主循环。未设置时回落到 [`Self::external_script`]。
    pub fn set_iframe_paint_collect(&mut self, executor: Option<ExternalScriptExecutor>) {
        self.iframe_paint_collect = executor;
    }

    /// 脚本执行后收集 iframe live 文档，供绘制嵌套内容。
    ///
    /// 父 HTML 序列化不含 `contentDocument`。收集失败或子文档尚未物化时保留已有表。
    fn refresh_iframe_paint_documents(&mut self) {
        let script = zero_engine::iframe_paint_collect_script();
        let json = if let Some(ext) = self.iframe_paint_collect.as_ref().or(self.external_script.as_ref()) {
            ext(script).ok()
        } else if let Some(sandbox) = self.js_sandbox.as_mut() {
            sandbox.execute(script).ok().map(|result| result.value)
        } else {
            None
        };
        if let Some(json) = json {
            zero_engine::set_iframe_paint_documents_json(&json);
        }
    }

    /// iframe 导航在父 DOM 不变时落定后，收集子文档并重绘。
    ///
    /// 父 HTML 不含 `contentDocument`。若只在父 mutation 时收集，静态 `src` iframe
    /// 或 Disqus 这类后插入帧会停在空白盒。指纹未变时不重绘。
    /// https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
    pub fn repaint_if_iframe_paint_documents_changed(&mut self) -> bool {
        if self.cached_html.is_empty() {
            return false;
        }
        let before = zero_engine::iframe_paint_documents_fingerprint();
        self.refresh_iframe_paint_documents();
        let after = zero_engine::iframe_paint_documents_fingerprint();
        if before == after {
            return false;
        }
        self.repaint_after_runtime_image_sync();
        true
    }

    /// resize / render 前把文档 URL 与图片固有尺寸同步回 pipeline。
    fn sync_pipeline_page_state(&mut self) {
        self.sync_pipeline_page_state_with_iframe_collect(true);
    }

    /// 预算渲染步进只同步已收集的 iframe 文档，不再进 JS。
    ///
    /// 收集脚本要等页面 worker。Disqus 这类长回调期间，每个 16ms 预算步若同步
    /// 等待，主循环会停到通道超时，已画好的评论帧也发不出去。
    fn sync_pipeline_page_state_without_iframe_collect(&mut self) {
        self.sync_pipeline_page_state_with_iframe_collect(false);
    }

    fn sync_pipeline_page_state_with_iframe_collect(&mut self, collect_iframes: bool) {
        if collect_iframes {
            self.refresh_iframe_paint_documents();
        }
        self.pipeline.set_document_url(self.current_url.as_deref());
        self.pipeline.set_referrer(self.referrer.as_deref());
        if !self.cached_image_sizes.is_empty() {
            self.pipeline.set_image_sizes(self.cached_image_sizes.clone());
        }
        if !self.cached_image_ratios.is_empty() {
            self.pipeline.set_image_ratios(self.cached_image_ratios.clone());
        }
        if !self.cached_image_no_ratio.is_empty() {
            self.pipeline.set_image_no_ratio(self.cached_image_no_ratio.clone());
        }
    }

    /// R34xx：headless 路径（testharness/wpt-runner 用 load_html 直接渲染）抓取外链 CSS
    /// 与 `<img>` 子资源——load_html 本身只渲染不抓图（图片抓取在导航路径）；
    /// 嵌入者可用本方法补抓。返回外链 CSS。
    pub fn fetch_page_images(&mut self, html: &str, page_url: &str) -> String {
        // security-hardening M2-s2：CSP 装配先于子资源抓取（img 检查点在 fetch 侧
        // 需要政策集；run_page_scripts 侧对同一 html 幂等重装，结果一致）。
        if self.config.csp_enforcement {
            let policies = extract_meta_csp_policies(html);
            self.security_context.set_document_csp(&policies);
        }
        // 本轮子资源抓取的 CSP 阻止队列重建（调用序在 load_html 之前——队列随本轮
        // fetch 结果重建，load_html 不再清）。
        self.pending_csp_img_blocks.clear();
        self.pending_img_rt_urls.clear();
        let external_css = self.prepare_page_subresources(html, page_url);
        self.cached_css = external_css.clone();
        external_css
    }

    /// security-hardening M2-s3：inline `<style>` 检查（nonce/hash/unsafe-inline）——
    /// 被阻止元素内容 span 原地置空白（保留字节长度以免影响其余原文偏移消费方）+
    /// violation 入队（元素站 target = style 元素全量序号）。放行面零改动。
    /// s412：声明式 CSS module（`type=module`）双臂检查——module 具 module script +
    /// style 双重身份，除 style-src（style 臂）外还须过 script-src（script 臂，
    /// 内容 raw 文本 sha256 与 inline script 检查同口径）；任一臂阻止即 block +
    /// error 事件入队（`style_error`，同元素只在首个条目置位防双派）。
    fn gate_inline_styles<'a>(&mut self, html: &'a str) -> std::borrow::Cow<'a, str> {
        let infos = extract_style_elements_csp(html);
        // s413：被阻止元素序号随每次载入重建（声明式 module map 注册排除面消费）。
        let mut blocked_ordinals: Vec<usize> = Vec::new();
        if infos.is_empty() {
            if let Ok(mut slot) = self.csp_blocked_style_ordinals.lock() {
                slot.clear();
            }
            return std::borrow::Cow::Borrowed(html);
        }
        let mut owned = html.to_string();
        let mut blocked_spans: Vec<(usize, usize)> = Vec::new();
        for (ordinal, info) in infos.iter().enumerate() {
            let content = info.content.trim();
            let hashes = [
                zero_security::csp::style_hash_base64("sha256", content),
                zero_security::csp::style_hash_base64("sha384", content),
                zero_security::csp::style_hash_base64("sha512", content),
            ];
            let violation = self
                .security_context
                .check_style_hashes(info.nonce.as_deref(), &hashes, None);
            // s412 script 臂：module 的 script 身份检查（raw 文本 sha256——与 inline
            // script 检查同口径，hash 源含缘空白）。
            // FIXME(compat): 单 sha256 候选——sha384/sha512 政策源放行面待补
            // （静态 inline 面已三算法，刀cspwild-hashalg；语料无驱动页）。
            let script_violation = if info.is_module {
                let script_hash = zero_security::csp::script_hash_sha256_base64(&info.content);
                self.security_context
                    .check_script(info.nonce.as_deref(), Some(&script_hash), None, true, false)
            } else {
                None
            };

            if violation.is_none() && script_violation.is_none() {
                continue;
            }
            blocked_spans.push((info.content_start, info.content_end));
            blocked_ordinals.push(ordinal);
            let mut first_of_element = true;
            for v in [violation, script_violation].into_iter().flatten() {
                self.pending_csp_style_violations.push(PendingCspStyleViolation {
                    effective_directive: v.effective_directive,
                    blocked_uri: v.blocked_uri,
                    original_policy: v.original_policy,
                    target_tag: "style".to_string(),
                    target_ordinal: ordinal,
                    target_selector: None,
                    target_handle: None,
                    link_error: None,
                    // 刀rpcsp-ss2：error 面扩至全部被阻 style——语料判据
                    // style-src-error-event-fires t2 / nonce-blocked-error-event
                    // step1（被阻 `<style>` onerror 派发）；仅首条目置位，防同元素
                    // 双臂违规 error 双派。shim 侧 load 派发对被阻序号静默（s162
                    // 尾扫跳过），error 所有权归本派发面。
                    style_error: first_of_element,
                    line: 0,
                    column: 0,
                    source_file: None,
                    status_code: 0,
                    sample: None,
                });
                first_of_element = false;
            }
        }
        if let Ok(mut slot) = self.csp_blocked_style_ordinals.lock() {
            *slot = blocked_ordinals;
        }
        if blocked_spans.is_empty() {
            return std::borrow::Cow::Borrowed(html);
        }
        // 等长空白替换（偏移不受影响；CSS 解析得空样式表）。
        for (start, end) in blocked_spans {
            owned.replace_range(start..end, " ".repeat(end - start).as_str());
        }
        std::borrow::Cow::Owned(owned)
    }

    /// s413（html-semantics M2）：声明式 CSS module parse 期处理（载入期一次）——
    /// ① module map 注册：`<style type=module specifier=X>` 按文档序首遇为准注册
    /// specifier→内联 CSS（键 = specifier 按页面 URL 解析；CSP 阻止序号排除——
    /// 阻止的 module 不可 import，提案「阻断即加载失败」语义）；missing/空 specifier
    /// 不注册。② parse 期身份标记：全部 type=module style 元素开标签插
    /// `data-zw-declmod`（tentative 提案 kind 在 parse 期固定——后续移除
    /// type/specifier、移除重插均不使元素转回普通 style；本引擎突变渲染路径重
    /// parse html 快照、NodeId 不跨代，标记以属性载体随序列化存活）。标记不参与
    /// CSP hash/nonce 检查（gate 先于此运行，标记后不再有 CSP 检查点）。
    /// https://github.com/MicrosoftEdge/MSEdgeExplainers/blob/main/ShadowDOM/explainer.md
    fn prepare_declarative_style_modules<'a>(&mut self, html: &'a str) -> std::borrow::Cow<'a, str> {
        let infos = extract_style_elements_csp(html);
        let module_ordinals: Vec<usize> = infos
            .iter()
            .enumerate()
            .filter(|(_, info)| info.is_module)
            .map(|(ordinal, _)| ordinal)
            .collect();
        if module_ordinals.is_empty() {
            self.declarative_css_modules = std::sync::Arc::new(Vec::new());
            return std::borrow::Cow::Borrowed(html);
        }
        let page_url = self.current_url.as_deref().unwrap_or("about:blank").to_string();
        let blocked = self
            .csp_blocked_style_ordinals
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let mut entries: Vec<(String, String)> = Vec::new();
        for (ordinal, info) in infos.iter().enumerate() {
            if !info.is_module || blocked.contains(&ordinal) {
                continue;
            }
            let Some(spec) = info.specifier.as_deref() else {
                continue;
            };
            let key = resolve_document_url(&page_url, spec);
            if !entries.iter().any(|(k, _)| *k == key) {
                entries.push((key, info.content.clone()));
            }
        }
        self.declarative_css_modules = std::sync::Arc::new(entries);
        // 标记插入倒序进行（前序插入不扰后序偏移）；已标记开标签跳过（幂等——
        // 已标记 html 再入 load_html 的重载形态不重复插入）。
        let mut owned = html.to_string();
        for ordinal in module_ordinals.iter().rev() {
            let info = &infos[*ordinal];
            let open_tag = &html[info.open_tag_start..info.open_tag_end];
            if open_tag.to_ascii_lowercase().contains("data-zw-declmod") {
                continue;
            }
            owned.insert_str(info.open_tag_end - 1, " data-zw-declmod=\"\"");
        }
        std::borrow::Cow::Owned(owned)
    }

    /// 刀rpcsp-ss：parse 期 `style="..."` CSP 检查点（style-src-attr 面）——被阻止
    /// 元素属性值原地置空（`style=""`，属性保留：语料 getAttribute("style")===""
    /// 判据 + CSSOM 后续写经空属性合并）+ violation 入队（元素站 target =
    /// tag+文档序）。提取先于 gate_inline_styles（值剥离变更字节长度——后继
    /// style 元素门重提取，span/ordinal 不跨门共享）。空值属性不检查（幂等——
    /// mutation 重 parse 的已剥形不重复入队）。CSSOM 写路径（`el.style.x=…`）不经
    /// 本门（spec 豁免——inline-style-allowed-while-cloning-objects 判据族：CSSOM
    /// 置样式不受 style-src-attr 约束，仅 parse 期属性本体检查）。
    /// https://w3c.github.io/webappsec-csp/#directive-style-src-attr
    fn gate_style_attributes<'a>(&mut self, html: &'a str) -> std::borrow::Cow<'a, str> {
        let infos = extract_style_attribute_elements_csp(html);
        if infos.is_empty() {
            return std::borrow::Cow::Borrowed(html);
        }
        // meta 位置语义（CSP3 §meta-element）：meta 前的 style 属性不受文档级政策
        // 约束——值起点在首个生效 CSP meta 开标签尾前的项跳过检查。
        // https://www.w3.org/TR/CSP3/#delivery-html-meta-element
        let meta_end = extract_first_csp_meta_end(html);
        let mut blocked: Vec<(usize, usize, PendingCspStyleViolation)> = Vec::new();
        for info in &infos {
            if meta_end.is_some_and(|meta| info.value_start < meta) {
                continue;
            }
            // CSP3 §6.6.2.6：hash 源匹配按属性值**原文**（引号内不 trim）sha256——
            // 语料判据 unsafe-hashes/style_attribute_allowed（hash+'unsafe-hashes'
            // 放行）。FIXME(compat)：策略侧仅 sha256 源形态匹配；sha384/sha512 attr
            // hash 语料缺席，随语料补齐。
            let attr_hash = zero_security::csp::script_hash_sha256_base64(&html[info.value_start..info.value_end]);
            let Some(violation) = self.security_context.check_style_attr(Some(&attr_hash)) else {
                continue;
            };
            blocked.push((
                info.value_start,
                info.value_end,
                PendingCspStyleViolation {
                    effective_directive: violation.effective_directive,
                    blocked_uri: violation.blocked_uri,
                    original_policy: violation.original_policy,
                    target_tag: info.tag.clone(),
                    target_ordinal: info.tag_ordinal,
                    target_selector: None,
                    target_handle: None,
                    link_error: None,
                    style_error: false,
                    line: 0,
                    column: 0,
                    source_file: None,
                    status_code: 0,
                    sample: None,
                },
            ));
        }
        if blocked.is_empty() {
            return std::borrow::Cow::Borrowed(html);
        }
        // 值剥离按 span 升序拼接（值区间互不重叠——逐开标签扫描保证）。
        blocked.sort_by_key(|(start, _, _)| *start);
        let mut out = String::with_capacity(html.len());
        let mut cursor = 0usize;
        for (start, end, _) in &blocked {
            out.push_str(&html[cursor..*start]);
            cursor = *end;
        }
        out.push_str(&html[cursor..]);
        for (_, _, violation) in blocked {
            self.pending_csp_style_violations.push(violation);
        }
        std::borrow::Cow::Owned(out)
    }

    /// 加载 HTML 内容。
    pub fn load_html(&mut self, html: &str, css: Option<&str>) -> WebViewRenderResult {
        self.reset_service_worker_document_projection();
        self.remove_current_service_worker_client();
        // security-hardening M2-s3：inline `<style>` CSP 检查点——被阻止的 style 元素
        // **原地清空内容**（元素保留：targeting corpus 断言 violation target 为该
        // style 元素；清空即样式不生效）。装配幂等（fetch_page_images 侧同装）。
        // 刀rpcsp-ss：style 属性门先行（值剥离变更字节长度——元素门在剥离后串上
        // 重提取，span/ordinal 各自新鲜；剥离产物转入外层作用域存活，元素门返回
        // Cow 的借形才有界）。
        let html_owned;
        let html = if self.config.csp_enforcement {
            let policies = extract_meta_csp_policies(html);
            self.security_context.set_document_csp(&policies);
            html_owned = self.gate_style_attributes(html).into_owned();
            self.gate_inline_styles(&html_owned)
        } else {
            if let Ok(mut slot) = self.csp_blocked_style_ordinals.lock() {
                slot.clear();
            }
            std::borrow::Cow::Borrowed(html)
        };
        // s413（html-semantics M2）：声明式 CSS module parse 期处理——type=module
        // style 元素插身份标记（kind 固定跨 mutation 重 parse 存活）+ map 注册
        //（首遇为准，CSP 阻止者排除；先 CSP 后标记，标记不参与 hash/nonce 检查）。
        let html = self.prepare_declarative_style_modules(&html);
        self.document_generation = self.document_generation.wrapping_add(1);
        self.service_worker_client_generation
            .store(self.document_generation, Ordering::Relaxed);
        self.focus_owner = None;
        // uievents-compat M2 片 1：导航丢弃悬停/连击态（per-document 生命周期）。
        self.pointer_over = None;
        self.click_streak_target = None;
        // dnd-compat M3：导航废弃进行中的拖放会话（drag* 事件序不跨 document）。
        self.drag_input = DragInputState::new();
        // pointerlock-compat M3 s3：导航清锁镜像（锁不跨 document——RFC §6.4；
        // 解锁跃迁挂报告随渲染循环上报）。
        self.pointer_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_unlocked();
        self.click_streak_count = 0;
        self.pipeline.set_focused_selector(None);
        self.page_scripts_initialized = false;
        // R100：文档换代——旧页 handle 在新页无效，清 selector→handle 反查表
        //（镜像 rect_bridge HandleSelectorMap 的导航清理语义）+ engine 正置表 +
        // 共享 mutations 队列/游标/历史。
        self.selector_handle_map
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        // R145：正置镜像同批清空。
        self.handle_selector_forward
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        // T71（G1 Gap A）：应用史 ledger 随身份表同批清零（旧页 handle 对新页无效
        // ——换代重锚的跨批记忆不得跨文档存活）。
        self.handle_selector_ledger.clear();
        {
            let mut guard = self.shared_mutations.lock().unwrap_or_else(|e| e.into_inner());
            guard.clear();
        }
        // drain ⇒ bump 不变式（PR #94 审查 D1）：本站点曾是全仓唯一就地 clear 不
        // bump 的清队点——队列键消费方（HANDLE_TAG_MEMO 等）跨文档水位失明。视图
        // 缓存靠重注册新 dom_html Arc 免疫，队列键消费方必须靠代际。
        zero_engine::js_dom_bridge::bump_mut_drain_gen();
        // d57（wptfyi-editing 刀 C-view）：查询粘性 canonical 表随文档换代清空
        //（per-page 作用域，同上批导航清理语义；页面内 drain 不清）。
        zero_engine::js_dom_bridge::reset_sticky_query();
        // 刀k233（wptfyi-html）：收养四表随文档换代清空（per-page 作用域）。挂文档
        // 换代站点而非 register_dom_callbacks——runner 泵每 tick 的换代 bump execute
        // 开 fresh realm 反复触发注册路径，页中态收养表被清＝fresh 反查恒空（diag
        // v6 dedupe 二次注册 __n10-12 实证）。
        zero_engine::js_dom_bridge::adopt_reset_for_new_page();
        self.applied_mutations = 0;
        // s143：队列清空对齐桥侧已应用前缀镜像（新页查询视图重放自 0 起——见桥侧
        // MUT_APPLIED_CURSOR）。
        zero_engine::js_dom_bridge::publish_mut_applied_cursor(0);
        zero_engine::js_dom_bridge::publish_forward_handle_map(None);
        zero_engine::js_dom_bridge::clear_mutation_history();
        // js-dom M1 L2 R102：清 live 查询源（旧页 Rc 失效；render_html 后由
        // apply/注册路径重新发布新 doc 句柄）。
        zero_engine::js_dom_bridge::publish_live_query_doc(None);
        // uievents-compat M3 尾簇 4：导航边界清跨批 detached 片段 stash（跨页 stale
        // 片段不复活；页内 remove→re-append 间隔的宿主管线全量重建不清——片段
        // 跨重建有效，见 [`DetachedNodeStash`]）。
        self.pipeline.clear_detached_sel_nodes();
        // s80：跨批 id 改名 journal 同批清空（旧文档 selector 迁移史不跨页）。
        self.pipeline.clear_sel_renames();
        self.cached_html = html.to_string();
        self.page_source_original = html.to_string();
        let css_str = css.unwrap_or("");
        self.cached_css = css_str.to_string();
        // s89（execution-timing 106-*）：getComputedStyle 级联与布局级联同源——管线
        // 拿到的外链样式表文本同步发布给 computed-style 桥（P9-9 `active_external_css`
        // 装填点此前只有单测调用，生产恒空 → 外链规则对 `__zw_get_computed_style`
        // 不可见）。css-less 页传空串复位（旧页规则不跨文档泄漏）。
        // s174：同代抓取暂存的条目（prepare_page_subresources 配对 generation）→
        // entries 发布（collector 文档序交错装配——link 在 `<style>` 之后的页同特异
        // 度后到后胜，s167 槽语义；派生 blob 同步装 blob 槽，render 线程回落面不
        // 变）。无同代暂存（直接 `load_html` / 嵌入者自定义 css 参数）→ 旧 blob
        // 发布逐位保留。
        let entries = match self.pending_external_css_entries.take() {
            Some((stashed_gen, entries)) if stashed_gen.wrapping_add(1) == self.document_generation => Some(entries),
            _ => None,
        };
        match entries {
            Some(entries) => {
                self.published_external_css_entries = entries.clone();
                zero_engine::js_dom_bridge::set_active_external_css_entries(entries);
            }
            None => {
                self.published_external_css_entries.clear();
                zero_engine::js_dom_bridge::set_active_external_css(css_str);
            }
        }
        self.sync_pipeline_page_state();
        self.pipeline.set_prefers_color_scheme(self.prefers_color_scheme);
        self.pipeline.set_media_type(self.media_type);
        // T61：用户打印页面设置随媒体类型同点重放（render 入口状态重放纪律）。
        self.pipeline.set_print_page_setup(self.print_page_setup);
        let result = self.pipeline.render_html(&html, css_str);
        let render_result = self.absorb_render_result(&result);
        self.last_render = Some(render_result.clone());
        // R150：render 后刷新布局 rect 快照（gBCR 回调读取源）。
        self.refresh_layout_rect_snapshot();
        render_result
    }

    /// uievents-compat M3 尾簇 4：runner 探测环的结构性刷新——JS shim 是自含 DOM
    /// 实现（页内 remove/appendChild 只落 shim 内部状态，不产 DomMutation/native 写），
    /// 宿主管线布局停留在导航时点。探测环传 shim 序列化 html：变化 → `render_html`
    /// 全量重布局 + handle 重绑 + gBCR 快照刷新（gBCR/命中测试对 re-append 节点立即可
    /// 用——WPT pointerevents after_target_removed 族断言面）。shim DOM 为唯一真相，
    /// 管线 doc 仅布局/绘制镜像——重建无身份风险（sel 域查询/派发走 shim 表）。
    pub fn refresh_if_html_changed(&mut self, html: &str) -> bool {
        if html.is_empty() {
            return false;
        }
        // s401(html-semantics M2)：shim 序列化以 `<html>` 为根（documentElement.outerHTML
        // 按规范不含 doctype——https://dom.spec.whatwg.org/#dom-element-outerhtml），整页
        // 替换重建丢 doctype 声明会让 re-parse 落 Quirks（compatMode / scrollingElement
        // quirks 分派等怪癖行为全族翻转，无 doctype 即 quirks 判定见
        // https://html.spec.whatwg.org/multipage/syntax.html#the-initial-insertion-mode）。
        // 入差分与替换前从活文档补回 doctype；活文档无 doctype（真 quirks 页）原样透传。
        let repaired = self.restore_live_doctype(html);
        let html = repaired.as_str();
        // 差分基线 = 上次探测 html（非 cached_html——remove→re-append 净零变更的
        // 「回程」也要刷新一次，否则布局停留在移除态）。
        let changed = match &self.runner_probe_html {
            Some(prev) => prev != html,
            None => html != self.cached_html,
        };
        self.runner_probe_html = Some(html.to_string());
        if !changed {
            return false;
        }
        self.cached_html = html.to_string();
        self.page_source_original = html.to_string();
        // s168c：shim 真相同步进桥 Arc——仅队列无 pending 时安全：shim 序列化已含
        // `[applied..count)` 的效果，重放会双计（take_probe 在 flush 后调用本函数，
        // 恒满足；pending 非空的宿主维持既有滞后基座行为）。
        if self.applied_mutations >= self.shared_mutations.lock().unwrap_or_else(|e| e.into_inner()).len() {
            self.sync_dom_html_bridge();
        }
        // 刀k316（wptfyi-html）：探针刷新换代走共享重锚方法——裸 render() 清
        // persistent_handle_nodes 后仅按选择器重绑，frozen/fresh 位置漂移即失绑
        // （收养 handle 无回入路径＝身份丢失，popover-top-layer-combinations ex4/ex5
        // NotSupportedError 定谳链）。k314 marker 机制按 NodeId 身份寻址，漂移免疫；
        // pn 重绑与 adopt 表随换代重锚在方法内完成。状态重放与渲染吸收沿用
        // render() 纪律（T61 媒体设置重放/s168c 同点吸收）。
        {
            self.sync_pipeline_page_state();
            self.pipeline.set_prefers_color_scheme(self.prefers_color_scheme);
            self.pipeline.set_media_type(self.media_type);
            self.pipeline.set_print_page_setup(self.print_page_setup);
            let rescued = self.pipeline.handle_reanchor_pairs();
            if let Some(old_doc) = self.pipeline.take_cached_doc() {
                let (result, _fresh_pairs) =
                    self.pipeline
                        .render_html_with_handle_reanchor(old_doc, html, &self.cached_css, &rescued);
                let render_result = self.absorb_render_result(&result);
                self.last_render = Some(render_result);
            } else {
                self.render();
            }
        }
        // R100：全量重建清 persistent_handle_nodes——按 shim 侧正置表（selector→handle）
        // 重绑，页内 createElement 产物的后续 handle 型 mutation 不失配（keyboard
        // keydown-input-events 的「unknown handle __n0」回归面）。重锚方法已按
        // NodeId 重绑 pn 内 handle，此处覆盖倒置表里的 shim 注册柄（未入 pn 类）。
        let pairs: Vec<(String, String)> = {
            let sel_map = self.selector_handle_map.lock().unwrap_or_else(|e| e.into_inner());
            sel_map.iter().map(|(s, h)| (h.clone(), s.clone())).collect()
        };
        for (handle, selector) in &pairs {
            self.pipeline.rebind_handle_node(handle, selector);
        }
        // 刀k316：收养绑定补重绑——k233 出版过滤把收养 handle 挡在倒置表
        // `selector_handle_map` 外（r145 键域劫持防护，维持不变），上方 pairs 不含
        // 它们。重锚方法后收养 handle 已随 pn 重绑；此循环兜底未 drain 进 pn 的
        // 注册章（fresh 优先、冻结章回落供 drain 前窗口）；rebind_handle_node 自带
        // 唯一命中＋所有权检查（ClaimedByOtherHandle lenient skip——同节点
        // runtime/sel 双身份宁漏勿错）。
        for (handle, selector) in zero_engine::js_dom_bridge::adopt_forward_pairs() {
            self.pipeline.rebind_handle_node(&handle, &selector);
        }
        self.refresh_layout_rect_snapshot();
        true
    }

    /// s401：入参序列化缺 doctype 前缀且活文档有 doctype 子节点 → 前缀补回（探针环
    /// `documentElement.outerHTML` 的重建源保 quirks 态不失真）。补回后的串同时入
    /// `runner_probe_html` 差分基线与 `cached_html`，前后迭代比对形态稳定。
    fn restore_live_doctype(&self, html: &str) -> String {
        let trimmed = html.trim_start();
        if trimmed.len() >= 9 && trimmed.as_bytes()[..9].eq_ignore_ascii_case(b"<!doctype") {
            return html.to_string();
        }
        let Some(doc_rc) = self.pipeline.cached_doc_shared() else {
            return html.to_string();
        };
        let doc = doc_rc.borrow();
        for &child in &doc.get(doc.root()).map(|n| n.children.clone()).unwrap_or_default() {
            if matches!(
                doc.get(child).map(|n| &n.kind),
                Some(zero_dom::NodeKind::DocumentType(_))
            ) {
                return format!("{}{}", doc.outer_html(child), html);
            }
        }
        html.to_string()
    }

    /// js-dom R150：从当前布局树刷新 `layout_rect_snapshot`（render/apply 后调用——
    /// gBCR 回调读到最新几何）。无缓存布局时清空（快照与布局一致性优先）。
    fn refresh_layout_rect_snapshot(&mut self) {
        let snapshot = self.layout_rect_snapshot.clone();
        let scroll_snapshot = self.scroll_overflow_snapshot.clone();
        if let Some(cache) = self.pipeline.build_hit_test_cache() {
            cache.fill_layout_rect_snapshot(&snapshot);
            // k217：同点聚合 scrollable overflow 表（scrollWidth/Height 真值面，
            // css-overflow-3 §scrollable）——kill-switch `ZW_SCROLL_OVERFLOW=0` 时
            // fill 产空表（shim 回落 client 近似）。
            cache.fill_scroll_overflow_snapshot(&scroll_snapshot);
        } else if let Ok(mut map) = snapshot.lock() {
            map.clear();
            if let Ok(mut smap) = scroll_snapshot.lock() {
                smap.clear();
            }
        }
    }

    /// s176（html-semantics M2）：`(x, y)` 处命中元素的稳定选择器——进程内原生
    /// elementFromPoint。多进程宿主经 [`zero_engine::ElementFromPointBridge`] 注册的
    /// 回调走同源 [`zero_engine::selector_at_point`]；runner headless 无该桥——宿主
    /// 命中解析（resolve_pointer_target）直接调本方法（现点现建缓存，布局树为准）。
    /// 无缓存布局 / 无命中 → `None`。shadow 内容命中返 compound 定位选择器（
    /// [`zero_engine::selector_at_point`] → hit_test s176 回落）。
    pub fn element_from_point(&self, x: f32, y: f32) -> Option<String> {
        let cache = self.pipeline.build_hit_test_cache()?;
        zero_engine::selector_at_point(&cache, x, y)
    }

    /// 脚本修改 DOM 后重新加载 HTML（保留已缓存 CSS，并刷新图片子资源）。
    pub fn reload_html_after_script(&mut self, html: &str) -> WebViewRenderResult {
        self.document_generation = self.document_generation.wrapping_add(1);
        self.focus_owner = None;
        self.cached_html = html.to_string();
        self.page_source_original = html.to_string();
        if let Some(page_url) = self.current_url.clone() {
            // R1794：脚本改 DOM 后刷新图片子资源，CSS url() 引用随 cached_css + inline <style> 一起重抓。
            let mut combined_css = self.cached_css.clone();
            combined_css.push('\n');
            combined_css.push_str(&extract_html_style_text(html));
            let css_image_urls = extract_css_image_urls(&combined_css);
            let (image_sizes, image_ratios, image_no_ratio, image_natural_sizes) =
                self.fetch_image_subresources(html, &page_url, &css_image_urls);
            self.cached_image_sizes = image_sizes.clone();
            self.cached_image_ratios = image_ratios.clone();
            self.cached_image_no_ratio = image_no_ratio.clone();
            self.pipeline.set_image_sizes(image_sizes);
            self.pipeline.set_image_natural_sizes(image_natural_sizes);
            self.pipeline.set_image_ratios(image_ratios);
            self.pipeline.set_image_no_ratio(image_no_ratio);
        }
        self.sync_pipeline_page_state();
        self.pipeline.set_prefers_color_scheme(self.prefers_color_scheme);
        self.pipeline.set_media_type(self.media_type);
        // T61：用户打印页面设置随媒体类型同点重放（render 入口状态重放纪律）。
        self.pipeline.set_print_page_setup(self.print_page_setup);
        let result = self.pipeline.render_html(html, &self.cached_css);
        let render_result = self.absorb_render_result(&result);
        self.last_render = Some(render_result.clone());
        render_result
    }

    /// 应用 JS 侧 DOM 变更并渲染（M3-S9 生产路径入口，供浏览器 Tab JS worker）。
    ///
    /// 与 `run_page_scripts` 的进程内 mutation 应用同机制（直接改活 DOM，免 HTML
    /// 往返），但额外：① 同步 `cached_html`；② 刷新图片子资源（对齐
    /// `reload_html_after_script` 语义——新插入 `<img>`/CSS url() 需要固有尺寸）；
    /// ③ 返回 handle→唯一选择器映射（P1a gBCR path A，worker 持久 map）。
    /// 脚本批量期间（[`Self::begin_script_batch`]）渲染被 defer，`RenderResult`
    /// 为 `None`，由 [`Self::end_script_batch`] 在批量边界统一渲染。
    pub fn apply_dom_mutations_and_render(&mut self, mutations: &[DomMutation]) -> Result<AppliedMutations, String> {
        // t2-pb1 F2：批内 apply 置脏——`end_script_batch` 只在本批有变更时渲染。
        // 刀k233：BindHandleToSel-only 批不入脏账（纯记账零渲染增量——pipeline
        // all_bookkeeping_only 同款定性）；否则批末空 reparse 换代 slotmap。
        let bookkeeping_only = mutations
            .iter()
            .all(|m| matches!(m, DomMutation::BindHandleToSel { .. }));
        if self.script_batch_active && !mutations.is_empty() && !bookkeeping_only {
            self.script_batch_dirty = true;
            // T71 返修（R2/DF-2）：apply **前**预解析本批合法移除的柄集（换代掉项
            // warn 的豁免集）。`Remove`/`RemoveHandle` 应用后节点游离（R346 不产出
            // selector），须趁节点仍在册/可寻时反查指名柄及其子树后代柄；非移除
            // 变更零开销穿透。
            for m in mutations {
                match m {
                    DomMutation::RemoveHandle { handle } => {
                        self.batch_removed_handles.insert(handle.clone());
                        for descendant in self.pipeline.handles_anchored_to_handle_subtree(handle) {
                            self.batch_removed_handles.insert(descendant);
                        }
                    }
                    DomMutation::Remove { selector } => {
                        for anchored in self.pipeline.handles_anchored_to_selector_subtree(selector) {
                            self.batch_removed_handles.insert(anchored);
                        }
                    }
                    _ => {}
                }
            }
        }
        // 生产 renderer 的脚本变更走 mutation 重绘。画之前收集 live iframe 文档。
        if !self.script_batch_active {
            self.refresh_iframe_paint_documents();
        }
        // renderer drain 路径的 `selector_handle_map` 原先不参与 apply。文档换代后
        // NodeId handle 失效，Disqus 后续 `style.height` 会被跳过，评论 iframe 停在 0。
        // 把 ledger / 批量账里的 handle→selector 交给 persistent 翻译。
        // https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
        let forward = self.persistent_handle_forward();
        let (result, html_snapshot, handle_selectors) =
            self.pipeline
                .render_with_dom_mutations_persistent(mutations, &self.cached_css, Some(&forward))?;
        self.merge_handle_selectors(&handle_selectors);
        // slice33：apply 成功即履行 R100 失效契约（见 evict_removed_identities 文档）。
        self.evict_removed_identities(mutations, &handle_selectors);
        // R1794：只有内容 DOM 改变才刷新图片子资源。文本控件当前值由 retained 状态持有，
        // 不改变 HTML 快照，也不应让每个字符重扫整页图片。
        // 脚本批量期间（`script_batch_active`）跳过图片扫描与渲染消费——渲染管线
        // 由 `end_script_batch` 统一执行一次（HTML「update the rendering」批量语义，
        // 2026-10-02 bilibili 取证：逐脚本全量渲染 ~1s/次 × 8 占死主循环 9s+）。
        // OPTIMIZATION：批量快照已含新插入的 `<img>`/CSS 图源时立即提交网络预取（不等
        // 解码），使图片下载与后续脚本执行、批量收尾渲染重叠；收尾统一收包入表。
        if self.script_batch_active
            && let Some(mutated) = html_snapshot.as_deref()
            && let Some(page_url) = self.current_url.clone()
        {
            self.prefetch_image_subresources_async(mutated, &page_url);
        }
        if !self.script_batch_active
            && let (Some(mutated), Some(page_url)) = (html_snapshot.as_deref(), self.current_url.clone())
        {
            let mut combined_css = self.cached_css.clone();
            combined_css.push('\n');
            combined_css.push_str(&extract_html_style_text(mutated));
            let css_image_urls = extract_css_image_urls(&combined_css);
            let (image_sizes, image_ratios, image_no_ratio, image_natural_sizes) =
                self.fetch_image_subresources(mutated, &page_url, &css_image_urls);
            self.cached_image_sizes = image_sizes.clone();
            self.cached_image_ratios = image_ratios.clone();
            self.cached_image_no_ratio = image_no_ratio.clone();
            self.pipeline.set_image_sizes(image_sizes);
            self.pipeline.set_image_natural_sizes(image_natural_sizes);
            self.pipeline.set_image_ratios(image_ratios);
            self.pipeline.set_image_no_ratio(image_no_ratio);
        }
        if let Some(mutated) = html_snapshot {
            self.cached_html = mutated;
        }
        if !handle_selectors.is_empty() {
            self.batch_handle_selectors
                .extend(handle_selectors.iter().map(|(h, s)| (h.clone(), s.clone())));
        }
        let render_result = result.as_ref().map(|r| self.absorb_render_result(r));
        if let Some(render_result) = &render_result {
            self.last_render = Some(render_result.clone());
        }
        Ok((render_result, self.cached_html.clone(), handle_selectors))
    }

    /// 脚本批量渲染边界开始（HTML Standard event loop「update the rendering」批量
    /// 语义——同步脚本阶段的 DOM 变更在批量边界统一渲染，不逐脚本全量
    /// style/layout/paint）。批量期间 [`Self::apply_dom_mutations_and_render`] 只应用
    /// DOM/更新快照/累积 handle 映射，跳过渲染管线与图片子资源扫描。
    pub fn begin_script_batch(&mut self) {
        self.script_batch_active = true;
        self.script_batch_dirty = false;
        self.batch_handle_selectors.clear();
        self.batch_removed_handles.clear();
        self.batch_image_prefetch.clear();
        self.pipeline.set_defer_render(true);
    }

    /// 脚本批量渲染边界结束：对本批 apply 过变更时统一渲染一次（含 handle
    /// 重锚、表单 live value 保留与图片子资源扫描），消费 [`Self::begin_script_batch`]
    /// 以来累积的全部 DOM 变更。批量未产生变更时仅复位开关——文档初渲染在装载时
    ///（`last_render` 已是当前文档），事件循环 tick 的空批量不重渲染（t2-pb1 F2）。
    /// 返回是否实际渲染（Ok(rendered)；测试与调用方可观测）。
    pub fn end_script_batch(&mut self) -> Result<bool, String> {
        self.script_batch_active = false;
        self.pipeline.set_defer_render(false);
        let mut reanchor: Vec<(String, String)> = self.batch_handle_selectors.drain().collect();
        // 刀k316：收养绑定补入批量边界 reanchor 集（engine adopt_forward_pairs 文档
        // ——batch_handle_selectors 只含 apply 返出条目，收养 handle 仅被本批触碰
        // 才在册；缺席＝render_after_deferred_batch slotmap 换代后收养表不回填、
        // 坐标注入熄火，popover-top-layer-combinations ex4/ex5 定谳）。fresh 优先
        // （reparse 快照保位次，current canonical 重解析命中；冻结章回落供 drain
        // 前窗口）。
        for pair in zero_engine::js_dom_bridge::adopt_forward_pairs() {
            if !reanchor.iter().any(|(h, _)| h == &pair.0) {
                reanchor.push(pair);
            }
        }
        // T71 返修（R2/DF-2）：取走本批合法移除豁免集（无论后续是否渲染都消费，
        // 防残留跨批）。
        let batch_removed = std::mem::take(&mut self.batch_removed_handles);
        if !self.script_batch_dirty || self.cached_html.is_empty() {
            self.batch_image_prefetch.clear();
            return Ok(false);
        }
        self.script_batch_dirty = false;
        let html = self.cached_html.clone();
        // 批量边界才真正重绘。iframe 可能在本批脚本里才插入或完成导航。
        self.refresh_iframe_paint_documents();
        // T71（G1 Gap A 根修）：换代前在册快照——`render_html` 全量重建（slotmap
        // 换代，R100）清 `persistent_handle_nodes`，快照用于补注册后判定「换代导致
        // 注册表掉项」的实际掉项集（T69 §6.3 可观测性判定基础）。
        let pre_registry = self.pipeline.registered_handle_ids();
        let result = self
            .pipeline
            .render_after_deferred_batch(&html, &self.cached_css, &reanchor);
        // T71（G1 Gap A 根修）：本批 pairs 并入应用史 ledger，再按子树整体补注册
        // 跨批失锚 handle（细节见 [`Self::reregister_handle_subtrees`]）。
        for (handle, selector) in &reanchor {
            // 旧实现超过 512 项就清空整张 ledger。Disqus 评论树一次就能超过这个数，
            // 创建 iframe 的 handle 随之失锚，后续高度写入被跳过。
            self.handle_selector_ledger.insert(handle.clone(), selector.clone());
        }
        self.reregister_handle_subtrees(&reanchor, &pre_registry, &batch_removed);
        if let Some(page_url) = self.current_url.clone() {
            let mut combined_css = self.cached_css.clone();
            combined_css.push('\n');
            combined_css.push_str(&extract_html_style_text(&html));
            let css_image_urls = extract_css_image_urls(&combined_css);
            let (image_sizes, image_ratios, image_no_ratio, image_natural_sizes) =
                self.fetch_image_subresources(&html, &page_url, &css_image_urls);
            self.cached_image_sizes = image_sizes.clone();
            self.cached_image_ratios = image_ratios.clone();
            self.cached_image_no_ratio = image_no_ratio.clone();
            self.pipeline.set_image_sizes(image_sizes);
            self.pipeline.set_image_natural_sizes(image_natural_sizes);
            self.pipeline.set_image_ratios(image_ratios);
            self.pipeline.set_image_no_ratio(image_no_ratio);
        }
        self.batch_image_prefetch.clear();
        self.last_render = Some(self.absorb_render_result(&result));
        // s425：批量边界渲染承载页内脚本排队的结构变更（createElement/appendChild
        // 经共享 mutation 队列）——渲染后刷新布局 rect 快照（gBCR/offset* 回调读取
        // 源）。此前快照停留在导航时点，动态插入元素几何恒空（positioned-grid
        // descendants 族 3,200 子测 width=0 根因之一；take_probe 的 html 差分门因
        // apply 已同步 cached_html 恒 no-op，不会经 refresh_if_html_changed 补刷）。
        self.refresh_layout_rect_snapshot();
        Ok(true)
    }

    /// T71（G1 Gap A 根修）：换代后按应用史 ledger 补注册跨批失锚的 handle 子树
    ///（DOM §4.2.2 concept-node-pre-insert adopted-children 语义——节点插入宿主
    /// 子树后身份随子树存活，引擎换代（全量重解析）不得丢失其锚，
    /// https://dom.spec.whatwg.org/#concept-node-pre-insert）。批内 apply 的
    /// ephemeral 预植让存活子树每批自愈重锚；本补注册只处理「本批重锚后仍不在册」
    /// 的失锚者——ledger 最后已知 selector 在新 doc 唯一命中才重绑
    ///（rebind_handle_node 歧义跳过，不按猜测锚定），目标节点已被其他 handle
    /// 持久锚定的候选跳过（T71 返修 DF-1：注册表唯一所有权，防双柄同锚）。
    /// 重锚后仍不在册的换代前在册 handle 先豁免本批合法移除（`batch_removed`，
    /// R2/DF-2），再聚合为单条 warn（T69 §6.3：换代导致注册表掉项须可观测，不再
    /// 状态推断）；lenient skip 逐原因计数进 [`Self::handle_registry_counters`]
    ///（TV-1 可观测性），仅真掉项或所有权冲突时发日志（死目标等高频噪声类只
    /// 计数，防热路径日志洪水）。
    // OPTIMIZATION：长期被移除永不重挂的 ledger 残项每批各付一次 selector 查询
    // 失配成本；如活体探针显示热点，可加连续失配计数淘汰（现取最小实现）。
    fn reregister_handle_subtrees(
        &mut self,
        batch_reanchor: &[(String, String)],
        pre_registry: &[String],
        batch_removed: &std::collections::HashSet<String>,
    ) {
        let batch_set: std::collections::HashSet<&str> = batch_reanchor.iter().map(|(h, _)| h.as_str()).collect();
        let current: std::collections::HashSet<String> = self.pipeline.registered_handle_ids().into_iter().collect();
        let mut candidates: Vec<(String, String)> = Vec::new();
        let mut conflicted_handles = Vec::new();
        let mut guard_skip = 0u64;
        {
            let sel_map = self.selector_handle_map.lock().unwrap_or_else(|e| e.into_inner());
            for (handle, selector) in &self.handle_selector_ledger {
                if batch_set.contains(handle.as_str()) || current.contains(handle) {
                    continue;
                }
                if sel_map.get(selector).is_some_and(|cur| cur != handle) {
                    // 前置守卫跳过（flush 路径有效；drain 路径该表不 merge，ledger
                    // 项天然走到 rebind 由 outcome 分类）。
                    guard_skip += 1;
                    conflicted_handles.push(handle.clone());
                    continue;
                }
                candidates.push((handle.clone(), selector.clone()));
            }
        }
        // 本批 skip 分类（warn 行用批内值——计数器是跨批累计，行内报累计会只增
        // 不降、逐批不可读）。
        let (mut dead_target, mut claimed_by_other, mut non_unique) = (0u64, 0u64, 0u64);
        for (handle, selector) in &candidates {
            match self.pipeline.rebind_handle_node(handle, selector) {
                HandleRebindOutcome::Bound => {}
                HandleRebindOutcome::TargetMissing => dead_target += 1,
                HandleRebindOutcome::Ambiguous => non_unique += 1,
                HandleRebindOutcome::ClaimedByOtherHandle => {
                    // T71 返修（DF-1 根修）：唯一命中节点已被其他 handle 持久锚定
                    // ——lenient skip（宁漏勿错），死引用写保持不可见基线。
                    claimed_by_other += 1;
                    conflicted_handles.push(handle.clone());
                }
            }
        }
        // A replacement can reuse a selector without inheriting the old handle. Drop
        // the conflicting ledger entry so the next batch cannot bypass the check via
        // the selector fallback in persistent_handle_forward().
        for handle in conflicted_handles {
            self.handle_selector_ledger.remove(&handle);
        }
        self.handle_registry_counters.reregister_guard_skip += guard_skip;
        self.handle_registry_counters.reregister_dead_target += dead_target;
        self.handle_registry_counters.reregister_claimed_by_other += claimed_by_other;
        self.handle_registry_counters.reregister_non_unique += non_unique;
        let final_registry: std::collections::HashSet<String> =
            self.pipeline.registered_handle_ids().into_iter().collect();
        // T71 返修（R2/DF-2）：换代掉项先豁免本批合法移除（RemoveHandle 含子树
        // 后代柄 / `Remove { selector }` apply 前反查命中），只报真正无落点的掉项。
        let mut dropped: Vec<&String> = Vec::new();
        let mut exempt = 0u64;
        for h in pre_registry.iter().filter(|h| !final_registry.contains(*h)) {
            if batch_removed.contains(h) {
                exempt += 1;
            } else {
                dropped.push(h);
            }
        }
        self.handle_registry_counters.rollover_legal_removal_exempt += exempt;
        self.handle_registry_counters.rollover_dropped += dropped.len() as u64;
        if !dropped.is_empty() || claimed_by_other > 0 {
            let sample = dropped.iter().take(5).map(|h| h.as_str()).collect::<Vec<_>>().join(",");
            tracing::warn!(
                "handle registry generation rollover dropped {} entries (legal-removal exempt {}; \
                 ledger reregister skip: dead-target {} claimed-by-other {} non-unique {} guard {}); \
                 sample: {sample}",
                dropped.len(),
                exempt,
                dead_target,
                claimed_by_other,
                non_unique,
                guard_skip
            );
        }
    }

    /// T71 返修（TV-1 可观测性）：换代侧 lenient skip / 掉项的原因分类累计
    ///（跨批；诊断入口读取，逐批分解见 rollover warn 行的批内值）。
    pub fn handle_registry_counters(&self) -> &HandleRegistryCounters {
        &self.handle_registry_counters
    }

    /// 中止脚本批量渲染边界（导航让路，P-B1）：解除 defer、丢弃累积的 handle
    /// 重锚表，但**不渲染**——剩余脚本已丢弃，旧文档即将被导航替换，批量边界
    /// 渲染是纯浪费。与 [`Self::end_script_batch`] 二选一配对 `begin_script_batch`。
    pub fn abort_script_batch(&mut self) {
        self.script_batch_active = false;
        self.script_batch_dirty = false;
        self.batch_handle_selectors.clear();
        self.batch_removed_handles.clear();
        self.batch_image_prefetch.clear();
        self.pipeline.set_defer_render(false);
    }

    /// 从 URL 中提取 origin（scheme + host + port）。
    ///
    /// `"https://example.com:8443/path?q=1"` → `"https://example.com:8443"`
    pub fn extract_origin(url: &str) -> Option<String> {
        url::Url::parse(url).ok().map(|u| u.origin().ascii_serialization())
    }

    /// 加载 URL（同步 HTTP GET）。
    ///
    /// 通过 zero-net 发起 HTTP 请求，获取 HTML 并渲染。
    /// 整个过程是同步阻塞的。
    /// 如果请求失败，加载状态会被重置，并返回错误。
    /// 抓取 HTML 中所有外链 `<link rel="stylesheet">` 引用的 CSS。
    ///
    /// goal doc P1 缺口「外部样式表加载缺失」修复：URL 导航路径下，按 base URL
    /// 解析每个外链 href，逐个抓取。s174：返回 `(结构化条目, 合并文本)`——条目为
    /// `(位次结构路径, 表文本)` 按文档序（engine collector 文档序交错装配，s167
    /// 槽语义），合并文本 = 各 link 桶文本拼接（图片/字体子资源提取与 css 参数
    /// 回落面消费）。href 解析与抓取由 webview 层（持有 base URL 与 http client）
    /// 负责，DOM 内 link 提取（含锚定路径）由 `zero_engine::extract_stylesheet_link_anchors`
    /// 负责，保持 engine 不直接耦合网络。任一链接抓取失败仅记录日志、不阻断页面
    /// 加载（与浏览器宽松行为一致）。
    ///
    /// s89 @import 归属（本刀收紧）：导入子表文本归入**根 link 的桶**（队列项携带
    /// 根 link 序号并逐层传播）——旧合并通道里子表文本落在全队列尾部（可能与导入
    /// 表隔着后续 link），条目化后子表与导入表同桶同位次（s89「级联顺序近似：导入
    /// 子表追加在导入表文本之后」的逐字落实）。
    fn resolve_external_css(&mut self, html: &str, base_url: &str) -> (Vec<(String, String)>, String) {
        let links = extract_stylesheet_link_anchors(html);
        if links.is_empty() {
            return (Vec::new(), String::new());
        }
        let base = url::Url::parse(base_url).ok();
        // s315：`<base href>` 前移基准（HTML document-base-url——文档序首个带 href 的
        // base；相对 href 按其 join，样式表与脚本既有 `script_effective_base_urls` 面
        // 对齐）。driving：stylesheet-with-base。页未声明 base（或 join 失败）时维持
        // 文档 URL 基准——不得清空（zip 对 None 直接得 None 会丢基准）。
        let base = match (base, zero_engine::extract_document_base_href(html)) {
            (Some(u), Some(b)) => u.join(&b).ok().or(Some(u)),
            (base, _) => base,
        };
        // 每 link 一个桶（按 links 文档序）；@import 子表文本进根 link 桶。
        let mut buckets: Vec<String> = vec![String::new(); links.len()];
        // s89：@import 递归抓取（对齐 async_load `poll_stylesheets` R2411 语义——相对
        // **导入表 URL** 解析、`css_seen` 防环；FIFO 保级联文档序）。此前进程内路径只抓
        // 顶层 link，@import 链规则缺失（WPT execution-timing 106-import 面
        // import.css→background.css 规则不入级联）。FIXME：@import 臂不走 CSP/Mixed
        // Content 门（async_load 既有同态；violation 元素站对导入规则无 link 序号可锚）。
        let mut css_seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut queue: std::collections::VecDeque<(usize, String)> = std::collections::VecDeque::new();
        for (link_ordinal, (_sel, href, media, _root_nonce)) in links.iter().enumerate() {
            // s161（html-semantics M2）media 门：media 属性非空且非 'all'（ASCII
            // 大小写不敏感）→ 按媒体查询列表对默认 screen 环境求值，全不匹配 → 不抓取
            // 不并入 combined（sheet 不应用）。求值语义与 s160 style 元素 media 门同款
            //（1280×800 默认视口 FIXME 同——会话真 viewport 未传入）。media 变更后的
            // 应用翻转走 shim overlay 重算通道（__zw_set_external_css 槽级联键换代）。
            // https://html.spec.whatwg.org/multipage/semantics.html#processing-the-media-attribute
            let media = media.trim();
            if !media.is_empty() && !media.eq_ignore_ascii_case("all") {
                let ctx = zero_css_parser::media_query::MediaContext::new(1280.0, 800.0);
                let matches = zero_css_parser::media_query::parse_media_query(media).is_some_and(|qs| {
                    qs.iter()
                        .any(|q| zero_css_parser::media_query::evaluate_media_query(q, &ctx))
                });
                if !matches {
                    continue;
                }
            }
            let abs = match base.as_ref().and_then(|b| b.join(href).ok()) {
                Some(u) => u.to_string(),
                None => href.clone(),
            };
            if css_seen.insert(abs.clone()) {
                queue.push_back((link_ordinal, abs));
            }
        }
        while let Some((link_ordinal, fetch_url)) = queue.pop_front() {
            // security-hardening M2-s3：外链 stylesheet CSP 检查点（style-src-elem 源
            // 匹配）——被阻止 href 不 fetch/不并入 combined；violation 入队（元素站
            // target = link 元素）+ link error 事件（abs href）随 run 尾统一派发。
            // 刀rpcsp-ss：link nonce 穿检（style-src nonce 源对 sheet 加载面放行——
            // style-src-stylesheet-nonce-allowed 语料判据；nonce 缺席 = None 同旧形。
            // 队列项序号回查根 link nonce——@import 子表沿根项传播）。
            let link_nonce = links.get(link_ordinal).and_then(|l| l.3.as_deref());
            if self.config.csp_enforcement
                && self.security_context.has_document_csp()
                && let Some(violation) = self.security_context.check_style(link_nonce, None, Some(&fetch_url))
            {
                self.pending_csp_style_violations.push(PendingCspStyleViolation {
                    effective_directive: violation.effective_directive,
                    blocked_uri: violation.blocked_uri,
                    original_policy: violation.original_policy,
                    target_tag: "link".to_string(),
                    target_ordinal: link_ordinal,
                    target_selector: None,
                    target_handle: None,
                    link_error: Some(fetch_url.clone()),
                    style_error: false,
                    line: 0,
                    column: 0,
                    source_file: None,
                    status_code: 0,
                    sample: None,
                });
                continue;
            }
            // security-hardening M3：外链 stylesheet Mixed Content 检查点（阻塞型——
            // HTTPS 页面 HTTP 样式表阻止加载；HSTS 预载域 HTTP 样式表升级后抓取）。
            // 抓取/解析均以 fetch URL 为基准（升级后 url() 相对引用按升级 URL 解析）。
            // spec https://w3c.github.io/webappsec-mixed-content/#should-block-fetch。
            let fetch_url = if self.config.mixed_content_enforcement {
                match self.security_context.check_resource_url(&fetch_url, "style") {
                    ResourceCheckResult::Allow => fetch_url,
                    ResourceCheckResult::Upgraded(upgraded) => upgraded,
                    ResourceCheckResult::Blocked(reason) => {
                        tracing::warn!("mixed content blocked stylesheet {fetch_url}: {reason}");
                        continue;
                    }
                }
            } else {
                fetch_url
            };
            if is_file_url(&fetch_url) && check_file_subresource_scope(&fetch_url, Some(base_url)).is_err() {
                continue;
            }
            // R34xx：headless/testharness 路径外链样式表经 image_source_fetcher 本地提供
            //（wpt-data 文件映射，与图片子资源同款；None → 回退 HTTP 网络）。
            let resp = if let Some(fetcher) = self.image_source_fetcher.as_ref()
                && let Some(bytes) = fetcher(&fetch_url)
            {
                Ok(HttpResponse {
                    status_code: 200,
                    headers: vec![("content-type".into(), "text/css".into())],
                    body: bytes,
                    url: fetch_url.clone(),
                    redirect_count: 0,
                })
            } else {
                self.resource_get(&fetch_url, FetchPriority::CRITICAL, "style")
            };
            match resp {
                Ok(resp) => {
                    // CSS Syntax §6.2 charset determination：按 BOM / @charset / Content-Type
                    // charset 优先级解码（file:// 下 Content-Type charset 来自 `.headers`
                    // sidecar，file_url.rs 已注入）。旧 `resp.text()` 强制 UTF-8 致
                    // ISO-8859-1/UTF-16BE 等编码的 CSS 非 ASCII 字节变 U+FFFD，选择器失配
                    // （WPT at-charset-071~077 / character-encoding-031~037,041）。
                    let css = zero_net::charset::decode_css_bytes(&resp.body, resp.content_type());
                    // R34xx：外链样式表 url() 相对引用按**样式表 URL** 解析为绝对（CSS
                    // url() 的基准 = 引用它的样式表，非页面 URL）。此前相对 src 混入
                    // combined 后按页面 URL 解析 → 外链 @font-face 字体/背景图 404
                    // （driving: 2d.text.variationSelectors 的 variation-sequences.css
                    // `url(../../resources/vs/...)` 字体引用）。data:/绝对/占位符不动。
                    let css = crate::css_urls::absolutize_css_urls(&css, &fetch_url);
                    // R2411：@import 引用先入队（相对本样式表 URL 解析；css_seen 命中
                    // 即跳过——循环 @import A→B→A 因 seen 止）。
                    for imp in zero_engine::extract_import_urls(&css) {
                        if imp.starts_with("data:") {
                            continue;
                        }
                        let abs = match url::Url::parse(&fetch_url).ok().and_then(|b| b.join(&imp).ok()) {
                            Some(u) => u.to_string(),
                            None => imp,
                        };
                        if css_seen.insert(abs.clone()) {
                            // s174：子表携带根 link 序号——文本归入根 link 桶（同位次）。
                            queue.push_back((link_ordinal, abs));
                        }
                    }
                    // s89：拼接前剥离 @import 语句——子表内容已经队列单独抓取，
                    // 语句文本留在合并文本里会在无分号形态（上游 import.css 即无
                    // `;`）把下一张表的首条规则吞进 at-rule 块（106-import 面：
                    // `#test{position:fixed}` 恒缺级联）。级联顺序近似：导入子表
                    // 文本归入根 link 桶（s174，同位次）。
                    let css = crate::css_urls::strip_import_statements(&css);
                    buckets[link_ordinal].push_str(&css);
                    buckets[link_ordinal].push('\n');
                }
                Err(e) => tracing::warn!("external stylesheet {fetch_url} fetch failed: {e}"),
            }
        }
        // s174：结构化条目 = 取回成功的 link 桶（文档序，选择器锚定原 link 元素）；
        // 合并文本 = 桶拼接（图片/字体提取与 css 参数回落面消费）。CSP 阻止 link
        // 不 fetch（上方 continue）不入列——document.styleSheets 的「阻止 link 仍
        // 计空表」语义由 shim pending-entry 模型承担（`_zwSsExtSheetEntries` 对
        // 表无键的 live link 入列空 sheet，刀rpcsp-ss），宿主通道不承载。
        let entries: Vec<(String, String)> = links
            .iter()
            .zip(&buckets)
            .enumerate()
            .filter(|(_, (_, text))| !text.is_empty())
            .map(|(_, ((sel, _, _, _), text))| (sel.clone(), text.clone()))
            .collect();
        let combined = buckets.concat();
        (entries, combined)
    }

    /// 脚本批量期间图片子资源的异步预取：快照生成后立刻按与
    /// [`Self::fetch_image_subresources`] 相同的 CSP/mixed-content/data:/ImageCache/
    /// image_source_fetcher/本地文件判定筛选 HTTP 图源并提交 ResourceLoader，接收端
    /// 存入 `batch_image_prefetch`；批量收尾统一收包解码（复用同一在途请求，不重复提交）。
    fn prefetch_image_subresources_async(&mut self, html: &str, base_url: &str) {
        if self.image_source_fetcher.is_some() {
            return;
        }
        if !html.contains("<img")
            && !html.contains("<image")
            && !html.contains("srcset")
            && !html.contains("<source")
            && !html.contains("<input")
            && !html.contains("url(")
        {
            return;
        }
        let srcs = extract_img_srcs(html);
        let input_image_srcs = extract_input_image_srcs(html);
        let mut combined_css = self.cached_css.clone();
        combined_css.push('\n');
        combined_css.push_str(&extract_html_style_text(html));
        let css_image_urls = extract_css_image_urls(&combined_css);
        let mut all_urls: Vec<&String> = srcs
            .iter()
            .chain(input_image_srcs.iter())
            .chain(css_image_urls.iter())
            .collect();
        all_urls.sort();
        all_urls.dedup();
        let base = url::Url::parse(base_url).ok();
        for src in all_urls {
            if src.starts_with("data:") {
                continue;
            }
            if self.config.csp_enforcement && self.security_context.has_document_csp() {
                let check_url = base
                    .as_ref()
                    .and_then(|b| b.join(src).ok())
                    .map(|u| u.to_string())
                    .unwrap_or_else(|| src.clone());
                if self.security_context.check_image(&check_url).is_some() {
                    continue;
                }
            }
            let abs = match base.as_ref().and_then(|b| b.join(src).ok()) {
                Some(u) => u.to_string(),
                None => src.clone(),
            };
            let fetch_url = if self.config.mixed_content_enforcement {
                match self.security_context.check_resource_url(&abs, "img") {
                    ResourceCheckResult::Allow => abs.clone(),
                    ResourceCheckResult::Upgraded(upgraded) => upgraded,
                    ResourceCheckResult::Blocked(_) => continue,
                }
            } else {
                abs.clone()
            };
            let key_hash = image_resource_key(&abs, None);
            if self.image_cache.get(&ImageKey::new(key_hash)).is_some() {
                continue;
            }
            if is_file_url(&fetch_url) || self.batch_image_prefetch.contains_key(&fetch_url) {
                continue;
            }
            let request = ResourceRequest::get(&fetch_url, FetchPriority::MEDIUM)
                .with_destination("image")
                .with_timeout_secs(self.http_client.timeout_secs);
            let rx = ResourceLoader::shared().submit(request);
            self.batch_image_prefetch.insert(fetch_url, rx);
        }
    }

    /// 抓取并解码 HTML 中所有 `<img src>` 引用的图片子资源。
    ///
    /// goal doc P1 缺口「图片子资源 / ImageCache 未贯通」修复：按 base URL 解析每个
    /// `<img src>`，逐个 HTTP 抓取，解码为 `ImageData`（按魔数字节分发 PNG/JPEG；
    /// SVG 栅格化同模式后续），写入 `self.image_cache`（键 = `simple_hash(abs_url)`，
    /// 与 pipeline 的 image_sizes
    /// 及渲染器查找一致），并返回 `image_sizes`（url hash → (w,h)）供 pipeline 对无
    /// width/height 属性的 `<img>` 注入固有尺寸（DC-11 替换元素固有尺寸）。
    /// `data:` URI 暂不支持（跳过）；抓取/解码失败仅 warn 不阻断（宽松降级）。
    #[allow(clippy::type_complexity)]
    fn fetch_image_subresources(
        &mut self,
        html: &str,
        base_url: &str,
        css_image_urls: &[String],
    ) -> (
        HashMap<u64, (f32, f32)>,
        HashMap<u64, f32>,
        HashMap<u64, (Option<f32>, Option<f32>)>,
        HashMap<u64, (f32, f32)>,
    ) {
        // R1794：合并 `<img src>` 与 CSS `url()` 图片引用（background-image /
        // list-style-image / border-image-source）。两类共用同一条 fetch+decode+key 路径：
        // 按绝对 URL 解析后 `image_resource_key` 入 image_sizes/ratios/no_ratio/cache，
        // painter 改后亦按 `image_resource_key(url, document_url)` 查找，端到端一致。
        let srcs = extract_img_srcs(html);
        // 刀k530：input type=image src 一并进抓取面（此前 input-image 不抓取不解码
        // ——layout-engine broken-image 基线臂的失败定谳集由此产生；解码成功条目
        // 无消费方（build_img_intrinsic_tables/painter 均不走 input），零行为面）。
        let input_image_srcs = extract_input_image_srcs(html);
        let mut all_urls: Vec<&String> = srcs
            .iter()
            .chain(input_image_srcs.iter())
            .chain(css_image_urls.iter())
            .collect();
        all_urls.sort();
        all_urls.dedup();
        let mut image_sizes = HashMap::new();
        let mut image_ratios = HashMap::new();
        let mut image_no_ratio = HashMap::new();
        // R3906：自然位图尺寸（含 ratio-only SVG），paint 层 border-image 9-slice 用。
        let mut image_natural_sizes = HashMap::new();
        // 刀k530：抓取/解码确定失败的 src 原始串哈希集（槽键 = markup 原始串
        // djb2，与 layout-engine `image_state::image_src_hash` 同串同哈希——
        // `image_resource_key(src, None)` 对未解析串即 trim 后 djb2）。
        let mut broken_src_hashes = std::collections::HashSet::new();
        if all_urls.is_empty() {
            zero_layout_engine::image_state::set_broken_image_src_hashes(std::sync::Arc::new(broken_src_hashes));
            return (image_sizes, image_ratios, image_no_ratio, image_natural_sizes);
        }
        let base = url::Url::parse(base_url).ok();
        // 刀imgrt：RT 条目面 = `<img>` plain src（extract_img_plain_srcs——srcset
        // s70 候选 over-collection 面零条目，见提取器注释）。键 = 文档基解析绝对
        // URL（RT name = 请求 URL；mixed 升级替身不换名——原始 markup 可见 URL，
        // imageset 页判据 getEntriesByName(http src) 面）。
        let rt_plain_srcs: std::collections::HashSet<String> = extract_img_plain_srcs(html)
            .into_iter()
            .map(|s| {
                base.as_ref()
                    .and_then(|b| b.join(&s).ok())
                    .map(|u| u.to_string())
                    .unwrap_or(s)
            })
            .collect();
        // OPTIMIZATION: 图像子资源原先逐个同步 resource_get（每图阻塞等待网络），
        // bilibili 首页 50+ 图串行等待约 2.5s；网络未命中项先统一向 ResourceLoader
        // 提交（并发在途），再按提交序收结果并解码，语义与逐图同步取回一致。
        #[allow(clippy::type_complexity, clippy::too_many_arguments)]
        fn record_decoded_image(
            image_cache: &mut ImageCache,
            image_sizes: &mut HashMap<u64, (f32, f32)>,
            image_ratios: &mut HashMap<u64, f32>,
            image_no_ratio: &mut HashMap<u64, (Option<f32>, Option<f32>)>,
            image_natural_sizes: &mut HashMap<u64, (f32, f32)>,
            key_hash: u64,
            img: ImageData,
            anim: Option<AnimationData>,
            from_cache: bool,
        ) {
            let key = ImageKey::new(key_hash);
            // R717：ratio-only SVG（%-dim / viewBox-only）无确定固有尺寸，仅有 viewBox 比——
            // 进 image_ratios，**不**进 image_sizes（任何确定 size 都会被 taffy 当作固有高度，
            // 阻止 flex ratio-derivation）。no-ratio SVG（CSS §10.3.2，width/height 非双绝对且
            // 无 viewBox）进 image_no_ratio（真实固有维，布局不设 aspect_ratio）——亦保留在
            // image_sizes 供背景图 background-size:auto 读 pixmap 尺寸。其余图像走 image_sizes。
            image_natural_sizes.insert(key_hash, (img.size().width, img.size().height));
            if let Some(ratio) = img.intrinsic_ratio() {
                image_ratios.insert(key_hash, ratio);
            } else {
                // R1438：一维 abs + 另一维缺失 + viewBox 的 SVG，usvg pixmap 对缺失维用原始
                // viewBox 值（bogus），须用计算的 computed_intrinsic 覆盖 pixmap 用于 image_sizes。
                let (w, h) = img
                    .computed_intrinsic()
                    .unwrap_or((img.width as f32, img.height as f32));
                image_sizes.insert(key_hash, (w, h));
                if let Some(dims) = img.no_ratio_intrinsic() {
                    image_no_ratio.insert(key_hash, dims);
                }
            }
            // s310：缓存 dedup 命中不重插（get 已刷 LRU 面且重插会冻结动画条目）。
            if !from_cache {
                insert_image_decoded(image_cache, key, img, anim);
            }
        }
        struct PendingNetworkImage<'a> {
            src: &'a String,
            abs: String,
            key_hash: u64,
            rx: mpsc::Receiver<zero_net::FetchJobResult>,
        }
        let mut pending_network_images: Vec<PendingNetworkImage> = Vec::new();
        for src in &all_urls {
            // security-hardening M2-s2：markup img CSP 检查点（img-src/default-src 源
            // 匹配，data: URI 原样受检）。被阻止 src 不 fetch/不入缓存；error 事件在
            // run_page_scripts 起点统一派发（此时 sandbox/shim 就绪）。刀imgwild：
            // SPV 同点派发（违规面字段随队列携带；listener 页面脚本注册后可达）。
            if self.config.csp_enforcement && self.security_context.has_document_csp() {
                let check_url = if src.starts_with("data:") {
                    (*src).clone()
                } else {
                    base.as_ref()
                        .and_then(|b| b.join(src).ok())
                        .map(|u| u.to_string())
                        .unwrap_or_else(|| (*src).clone())
                };

                if let Some(violation) = self.security_context.check_image(&check_url) {
                    let blocked_uri = if check_url.starts_with("data:")
                        || check_url.starts_with("blob:")
                        || check_url.starts_with("filesystem:")
                    {
                        check_url.split(':').next().unwrap_or("").to_string()
                    } else {
                        // 报告 URL = 请求 URL（无 fragment——CSS `filter: url(f.svg#bar)`
                        // 引用形资源 URL 剥元素 id fragment，css-filter-blocked 判据
                        // `blockedURI.endsWith("filter.svg")`；query 属请求 URL 保留）。
                        check_url.split('#').next().unwrap_or("").to_string()
                    };
                    self.pending_csp_img_blocks.push(PendingCspImgBlock {
                        url: check_url,
                        effective_directive: violation.effective_directive,
                        blocked_uri,
                        original_policy: violation.original_policy,
                    });
                    // 刀k530：CSP 阻止 = 永不加载 = broken 定谳（键 = markup 原始串）。
                    broken_src_hashes.insert(image_resource_key(src, None));
                    continue;
                }
            }
            if src.starts_with("data:") {
                match decode_data_uri_animation(src) {
                    Ok((img, anim)) => {
                        record_decoded_image(
                            &mut self.image_cache,
                            &mut image_sizes,
                            &mut image_ratios,
                            &mut image_no_ratio,
                            &mut image_natural_sizes,
                            image_resource_key(src, None),
                            img,
                            anim,
                            false,
                        );
                    }
                    Err(e) => {
                        tracing::warn!("data: URI image decode failed: {e}");
                        // 刀k530：data: 解码失败 = broken 定谳（键 = markup 原始串）。
                        broken_src_hashes.insert(image_resource_key(src, None));
                    }
                }
                continue;
            }
            let abs = match base.as_ref().and_then(|b| b.join(src).ok()) {
                Some(u) => u.to_string(),
                None => src.to_string(),
            };
            // security-hardening M3：img Mixed Content 检查点（可选阻塞型——HTTPS
            // 页面 HTTP 图片自动升级 HTTPS 后抓取；阻塞/HSTS 判定同走
            // check_resource_url）。缓存键仍按 markup 可见的原始 abs（painter 按
            // 原始 src 解析查找，升级键会失配）。spec
            // https://w3c.github.io/webappsec-mixed-content/#should-block-fetch。
            let fetch_url = if self.config.mixed_content_enforcement {
                match self.security_context.check_resource_url(&abs, "img") {
                    ResourceCheckResult::Allow => abs.clone(),
                    ResourceCheckResult::Upgraded(upgraded) => upgraded,
                    ResourceCheckResult::Blocked(reason) => {
                        tracing::warn!("mixed content blocked image {abs}: {reason}");
                        // 刀k530：mixed-content 阻止 = 永不加载 = broken 定谳。
                        broken_src_hashes.insert(image_resource_key(src, None));
                        continue;
                    }
                }
            } else {
                abs.clone()
            };
            if is_file_url(&fetch_url) && check_file_subresource_scope(&fetch_url, Some(base_url)).is_err() {
                broken_src_hashes.insert(image_resource_key(src, None));
                continue;
            }
            // 性能门禁优化 S5（2026-08-08）：ImageCache 命中即跳过网络——DOM 变更后
            // reload_html_after_script 每次全页同步重抓图片（webview.rs:452 每图
            // 全新 TCP+TLS，UI 线程阻塞）是「日志资源请求不断」的最大来源。
            let key_hash = image_resource_key(&abs, None);
            if let Some(cached) = self.image_cache.get(&ImageKey::new(key_hash)).cloned() {
                record_decoded_image(
                    &mut self.image_cache,
                    &mut image_sizes,
                    &mut image_ratios,
                    &mut image_no_ratio,
                    &mut image_natural_sizes,
                    key_hash,
                    cached,
                    None,
                    true,
                );
                continue;
            }
            // R34xx：headless/testharness 路径经 image_source_fetcher 本地提供
            //（wpt-data 文件映射）；None → 回退 HTTP 网络。
            if let Some(bytes) = self.image_source_fetcher.as_ref().and_then(|f| f(&fetch_url)) {
                match decode_image_with_animation(&bytes) {
                    Ok((img, anim)) => {
                        record_decoded_image(
                            &mut self.image_cache,
                            &mut image_sizes,
                            &mut image_ratios,
                            &mut image_no_ratio,
                            &mut image_natural_sizes,
                            key_hash,
                            img,
                            anim,
                            false,
                        );
                        // 刀imgrt：plain src 成功取回入 RT 发射队（cache-hit 臂
                        // 不入——无新事务面，同 URL 多 img 走 all_urls dedup 单条）。
                        if rt_plain_srcs.contains(&abs) {
                            self.pending_img_rt_urls.push(abs.clone());
                        }
                    }
                    Err(e) => {
                        tracing::warn!("image {abs} decode failed (PNG/JPEG/WebP): {e}");
                        // 刀k530：位图解码失败 = broken 定谳（键 = markup 原始串）。
                        broken_src_hashes.insert(image_resource_key(src, None));
                    }
                }
                continue;
            }
            if is_file_url(&fetch_url) {
                let bytes = match self.http_client.get(&fetch_url) {
                    Ok(resp) => resp.body,
                    Err(_) => {
                        tracing::warn!("image {abs} fetch failed");
                        broken_src_hashes.insert(image_resource_key(src, None));
                        continue;
                    }
                };
                match decode_image_with_animation(&bytes) {
                    Ok((img, anim)) => {
                        record_decoded_image(
                            &mut self.image_cache,
                            &mut image_sizes,
                            &mut image_ratios,
                            &mut image_no_ratio,
                            &mut image_natural_sizes,
                            key_hash,
                            img,
                            anim,
                            false,
                        );
                        // 刀imgrt：plain src 成功取回入 RT 发射队（file URL 与网络臂同判据面）。
                        if rt_plain_srcs.contains(&abs) {
                            self.pending_img_rt_urls.push(abs.clone());
                        }
                    }
                    Err(e) => {
                        tracing::warn!("image {abs} decode failed (PNG/JPEG/WebP): {e}");
                        broken_src_hashes.insert(image_resource_key(src, None));
                    }
                }
                continue;
            }
            let rx = if let Some(rx) = self.batch_image_prefetch.remove(&fetch_url) {
                rx
            } else {
                let request = ResourceRequest::get(&fetch_url, FetchPriority::MEDIUM)
                    .with_destination("image")
                    .with_timeout_secs(self.http_client.timeout_secs);
                ResourceLoader::shared().submit(request)
            };
            pending_network_images.push(PendingNetworkImage { src, abs, key_hash, rx });
        }
        // OPTIMIZATION: 解码（单帧约 5–6ms × 数十图）与其余图片网络在途等待原为串行；
        // 改为非阻塞轮询接收端，完成即收包解码，把解码开销隐藏在其他图下载窗口内。
        let mut pending_network_images = pending_network_images;
        while !pending_network_images.is_empty() {
            let mut progressed = false;
            let mut idx = 0usize;
            while idx < pending_network_images.len() {
                match pending_network_images[idx].rx.try_recv() {
                    Ok(res) => {
                        let pending = pending_network_images.swap_remove(idx);
                        progressed = true;
                        let bytes = match res.ok().map(|resp| resp.body) {
                            Some(bytes) => bytes,
                            None => {
                                tracing::warn!("image {} fetch failed", pending.abs);
                                // 刀k530：fetch 失败 = broken 定谳（键 = markup 原始串）。
                                broken_src_hashes.insert(image_resource_key(pending.src, None));
                                continue;
                            }
                        };
                        match decode_image_with_animation(&bytes) {
                            Ok((img, anim)) => {
                                record_decoded_image(
                                    &mut self.image_cache,
                                    &mut image_sizes,
                                    &mut image_ratios,
                                    &mut image_no_ratio,
                                    &mut image_natural_sizes,
                                    pending.key_hash,
                                    img,
                                    anim,
                                    false,
                                );
                                // 刀imgrt：网络臂成功取回入 RT 发射队（batch 预取命中
                                // rx 复用同一收包面，不重复判——URL 键已在 rt_plain_srcs）。
                                if rt_plain_srcs.contains(&pending.abs) {
                                    self.pending_img_rt_urls.push(pending.abs.clone());
                                }
                            }
                            Err(e) => {
                                tracing::warn!("image {} decode failed (PNG/JPEG/WebP): {e}", pending.abs);
                                // 刀k530：位图解码失败 = broken 定谳（键 = markup 原始串）。
                                broken_src_hashes.insert(image_resource_key(pending.src, None));
                            }
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => idx += 1,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        let pending = pending_network_images.swap_remove(idx);
                        progressed = true;
                        tracing::warn!("image {} fetch failed", pending.abs);
                        // 刀k530：fetch 失败 = broken 定谳（键 = markup 原始串）。
                        broken_src_hashes.insert(image_resource_key(pending.src, None));
                    }
                }
            }
            if !progressed && !pending_network_images.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        // 刀k530：失败定谳集发布（空集同样发布——每次页面装载重发布，防上一页
        // 残留跨页污染；线程内槽，发布与消费同 webview 主线程）。
        zero_layout_engine::image_state::set_broken_image_src_hashes(std::sync::Arc::new(broken_src_hashes));
        (image_sizes, image_ratios, image_no_ratio, image_natural_sizes)
    }

    /// s293（html-semantics M2）：运行核 settle 补同步排空——shim 位图 settle 臂经
    /// `__zwImgSyncRuntimeTable` 入队的选中源 URL（load 期 `extract_img_srcs` 清单外的
    /// 运行时 img：script 注入 / srcset 换源），逐条补走 load 期同款解码 + R717 分类入
    /// `cached_*` 三表 + `runtime_img_sync_applied`（IDL 信号门可见，快照冻结故并列容器）
    /// + `image_cache`（paint 像素查找同键）。
    ///
    /// 时序契约：异步回调泵轮内逐 `resolve_async_callback` 后调用——settle 与紧随的
    /// timer 载荷（`loadStep5275` 等待循环 → window load 断言）之间落表 + 重绘
    /// （[`Self::repaint_after_runtime_image_sync`]），断言窗内 gBCR/IDL 读到真实布局。
    /// runner 无渲染循环，此前 settle→load 之间无任何渲染点（探针全时点 gBCR=0x0，
    /// naturalWidth 族 srcset 克隆 12F 勘根 2026-11-05）。
    ///
    /// 键/抓取口径同 [`Self::fetch_image_subresources`]（data: 原样解码入键、其余按
    /// 文档 base join 绝对化）；运行时 fetch 已过 shim 侧 CSP 检查点（`__zwCspImgCheck`）
    /// 与 CORS 态判定——此处不再复核，仅补布局表。已知边界：`image_natural_sizes`
    /// 不补（pipeline 侧整表替换语义，border-image 9-slice 对运行时图暂缺——目标域
    /// img 面不消费，与 load 期口径的差异仅此一处）。返回补表条数（0 = 无待补，
    /// 调用方免重绘）。
    fn apply_runtime_image_syncs(&mut self) -> usize {
        let pending: Vec<String> = std::mem::take(&mut *self.runtime_img_sync_pending.lock().unwrap());
        if pending.is_empty() {
            return 0;
        }
        let base_url = self.current_url.clone().unwrap_or_default();
        let mut applied = 0usize;
        let mut seen = std::collections::HashSet::new();
        for src in &pending {
            if !seen.insert(src.as_str()) {
                continue;
            }
            // s310：(首帧, 动画时间线, 来自缓存)——装载纪律同 fetch_image_subresources
            //（data: 恒进程内动画感知解码；from_cache 置位时尾部不重插，防动画条目被冻结）。
            let (img, anim, key_hash, from_cache): (ImageData, Option<AnimationData>, u64, bool) =
                if src.starts_with("data:") {
                    match decode_data_uri_animation(src) {
                        Ok((d, anim)) => (d, anim, image_resource_key(src, None), false),
                        Err(e) => {
                            tracing::debug!("runtime image sync decode failed: {e}");
                            continue;
                        }
                    }
                } else {
                    let abs = url::Url::parse(&base_url)
                        .ok()
                        .and_then(|b| b.join(src).ok())
                        .map(|u| u.to_string())
                        .unwrap_or_else(|| src.clone());
                    if is_file_url(&abs) && check_file_subresource_scope(&abs, Some(&base_url)).is_err() {
                        continue;
                    }
                    let key_hash = image_resource_key(&abs, None);
                    match self.image_cache.get(&ImageKey::new(key_hash)) {
                        Some(cached) => (cached.clone(), None, key_hash, true),
                        None => {
                            let fetched = self.image_source_fetcher.as_ref().and_then(|f| f(&abs)).or_else(|| {
                                self.resource_get(&abs, FetchPriority::MEDIUM, "image")
                                    .ok()
                                    .map(|resp| resp.body)
                            });
                            let bytes = match fetched {
                                Some(bytes) => bytes,
                                None => {
                                    tracing::debug!("runtime image sync fetch failed: {abs}");
                                    continue;
                                }
                            };
                            match decode_image_with_animation(&bytes) {
                                Ok((img, anim)) => (img, anim, key_hash, false),
                                Err(e) => {
                                    tracing::debug!("runtime image sync decode failed ({abs}): {e}");
                                    continue;
                                }
                            }
                        }
                    }
                };
            // R717 分类（口径同 fetch_image_subresources）：ratio-only SVG 进 ratios、
            // no-ratio SVG 进 no_ratio + sizes、其余图像走 sizes。
            if let Some(ratio) = img.intrinsic_ratio() {
                self.runtime_img_sync_applied
                    .lock()
                    .unwrap()
                    .ratios
                    .insert(key_hash, ratio);
                self.cached_image_ratios.insert(key_hash, ratio);
            } else {
                let (w, h) = img
                    .computed_intrinsic()
                    .unwrap_or((img.width as f32, img.height as f32));
                {
                    let mut signal = self.runtime_img_sync_applied.lock().unwrap();
                    signal.sizes.insert(key_hash, (w, h));
                    if let Some(dims) = img.no_ratio_intrinsic() {
                        signal.no_ratio.insert(key_hash, dims);
                    }
                }
                self.cached_image_sizes.insert(key_hash, (w, h));
                if let Some(dims) = img.no_ratio_intrinsic() {
                    self.cached_image_no_ratio.insert(key_hash, dims);
                }
            }
            // s310：缓存 dedup 命中不重插（同 fetch_image_subresources）。
            if !from_cache {
                insert_image_decoded(&mut self.image_cache, ImageKey::new(key_hash), img, anim);
            }
            applied += 1;
        }
        applied
    }

    /// s293：补表后的重绘收口——补表入 pipeline + cached viewport 重算（style/layout/
    /// paint）+ gBCR 快照刷新。口径同 `sync_render_after_native_dom` 重绘块（live DOM
    /// 未变，仅布局输入更新——不整表 render_html，保 shim 元素身份不换代）。
    fn repaint_after_runtime_image_sync(&mut self) {
        self.sync_pipeline_page_state();
        if let Some(result) = self.pipeline.repaint_cached_viewport(&self.cached_css) {
            // repaint 只读不改 Document，cached_html/桥接换代不触发。
            self.last_render = Some(self.absorb_render_result(&result));
            // R150：补表后 repaint——刷新 gBCR 快照（布局随新表变化）。
            self.refresh_layout_rect_snapshot();
        }
    }

    /// R34xx：@font-face 字体同步加载（headless/testharness 路径）。从 CSS 提取 font-face，
    /// 取首个 URL 源（wpt.test → image_source_fetcher 本地字节；其他 URL / 无 fetcher 跳过），
    /// load_font + register_family_alias 进 canvas 注册表共享 FontLoader（canvas 文本像素
    /// 光栅与页面字体栈共用）。浏览器路径（fetcher=None）跳过——async_load 的 live 字体
    /// 路径不变（零回归）。
    fn load_page_font_faces(&mut self, css: &str, base_url: &str) {
        let Some(fetcher) = self.image_source_fetcher.clone() else {
            return;
        };
        let faces = zero_engine::extract_font_faces(css);
        if faces.is_empty() {
            return;
        }
        let base = url::Url::parse(base_url).ok();
        let reg_guard = match self.canvas_registry.lock() {
            Ok(g) => g,
            Err(e) => {
                tracing::warn!("canvas registry lock failed: {e}");
                return;
            }
        };
        let mut loader = match reg_guard.font_loader.lock() {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!("font loader lock failed: {e}");
                return;
            }
        };
        let mut registered_any = false;
        for (family, sources, weight, is_italic, stretch, size_adjust, features, variations, unicode_ranges) in faces {
            // 源选择与 async_load live 路径同径（.ttf/.otf → .woff → first）：
            // `local(…)` 项无扩展名自然落选，取首个 url 载荷——此前 first() 直取
            // local 项当 URL fetch 必败 → 整条 face 未注册（generic-family-keywords
            // quoted 臂全灭根因之一）。
            // https://drafts.csswg.org/css-fonts-4/#descdef-font-face-src
            let Some(src) = sources
                .iter()
                .find(|src| {
                    src.to_ascii_lowercase()
                        .split('?')
                        .next()
                        .is_some_and(|url| url.ends_with(".ttf") || url.ends_with(".otf"))
                })
                .or_else(|| {
                    sources.iter().find(|src| {
                        src.to_ascii_lowercase()
                            .split('?')
                            .next()
                            .is_some_and(|url| url.ends_with(".woff"))
                    })
                })
                .or_else(|| sources.first())
            else {
                continue;
            };
            let abs = match base.as_ref().and_then(|b| b.join(src).ok()) {
                Some(u) => u.to_string(),
                None => src.clone(),
            };
            let Some(bytes) = fetcher(&abs) else {
                tracing::warn!(src = %src, "font fetch failed");
                continue;
            };
            match loader.load_font(&bytes) {
                Ok(id) => {
                    registered_any = true;
                    loader.register_font_features(id, zero_engine::font_feature_settings_to_opentype(&features));
                    if zero_engine::font_variations_enabled() {
                        loader.register_font_variations(
                            id,
                            zero_engine::font_variation_settings_to_opentype(&variations),
                        );
                    }
                    loader.register_unicode_ranges(id, unicode_ranges);
                    if let Some(scale) = size_adjust {
                        loader.register_font_size_adjust(id, scale);
                    }
                    // css-fonts-4 #descdef-font-family：generic 名（quoted 声明
                    // 合法）的 alias 键带引号注册——与 build_font_resolver 的
                    // generic 映射基础键隔离：unquoted 引用恒查 generic 映射、
                    // quoted 引用经带引号键命中 alias face（quoted-generic-ignored
                    // reftest 语义 R3249-F + generic-family-keywords quoted 臂）。
                    let alias_family = if zero_render_foundation::font::is_generic_family_keyword(&family) {
                        format!("\"{family}\"")
                    } else {
                        family.clone()
                    };
                    for alias in
                        zero_render_foundation::font::font_face_aliases(&alias_family, weight, is_italic, stretch)
                    {
                        loader.register_family_alias(&alias, id);
                    }
                }
                Err(e) => tracing::warn!(family = %family, err = %e, "@font-face load failed"),
            }
        }
        // 刀k325：页内 @font-face 装载成功后增量回写 style-system 度量双通道
        //（pipeline 实例 + 进程级兜底）——旧版只登记 resolver/canvas loader，style
        // 侧 font_relative_metrics 恒无页内 face 键，`from-font` 计算值解析与
        // ex/ch/ic 等按 first available font 求值的相对单位对该族恒 miss 兜底
        //（生产 renderer `drain_loaded_fonts` 后有同款双刷新，headless/testharness
        // 直驱路径此前缺位）。合并语义：页 face 同名键覆盖宿主基表键＝css-fonts-4
        // #first-available-font（元素引用的 face 即其 first available font）。
        // https://drafts.csswg.org/css-fonts-4/#first-available-font
        if registered_any {
            let page_map = loader.build_line_metric_map();
            drop(loader);
            drop(reg_guard);
            let mut merged = self.font_metric_map.clone();
            merged.extend(page_map);
            zero_engine::set_process_font_relative_metrics(&zero_engine::relative_metrics_from_family_map(&merged));
            self.set_font_metric_map(merged);
        }
    }

    /// 获取已解码图片子资源缓存的可变引用，供下游渲染器绘制时消费。
    ///
    /// browser 的 render_cpu / render_gpu 应在绘制帧时传入 `Some(&mut webview.image_cache())`
    /// 而非 `None`，使 `<img>` 渲染真实像素。
    pub fn image_cache(&mut self) -> &mut ImageCache {
        &mut self.image_cache
    }

    /// 图片缓存只读引用（快照用）。
    pub fn image_cache_ref(&self) -> &ImageCache {
        &self.image_cache
    }

    /// media-playback M2a 切片 5：播放器注册表共享句柄（宿主桥回调注册 /
    /// 渲染泵 tick 消费；settle 侧经 async_load 写入）。
    pub fn video_players(&self) -> std::sync::Arc<std::sync::Mutex<crate::video_registry::VideoPlayerRegistry>> {
        std::sync::Arc::clone(&self.video_players)
    }

    /// canvas 注册表共享句柄（config 注入或自建实例——宿主下推脚本线程用；
    /// 页面 JS 线程与 painter 同一注册表，见 `WebViewConfig::canvas_registry`）。
    pub fn canvas_registry(&self) -> std::sync::Arc<std::sync::Mutex<zero_engine::js_dom_bridge::CanvasRegistry>> {
        std::sync::Arc::clone(&self.canvas_registry)
    }

    /// T13 S7 探针：缓存填充量观测（`ZEROWEB_MEM_PROBE=1` 导航落定打点）——
    /// SVG 重栅格缓存条目数 + canvas 上下文数。
    pub fn mem_probe_cache_lens(&self) -> (usize, usize) {
        let svg_len = self.image_cache.svg_rasterized_len();
        let canvas_len = self
            .canvas_registry
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contexts
            .len();
        (svg_len, canvas_len)
    }

    /// media-audio M3 切片 2：Web Audio 注册表共享句柄（宿主桥回调注册 /
    /// 音频泵 advance 消费）。
    pub fn webaudio(&self) -> std::sync::Arc<std::sync::Mutex<crate::webaudio_registry::WebAudioRegistry>> {
        std::sync::Arc::clone(&self.webaudio)
    }

    /// M3 扩批（2026-09-02，fixture-mounted 播放切片）：在 WebView 沙箱上注册
    /// 播放宿主桥（`__zwVideoBridge` 门面 + `__zw_video_*` 回调族）。
    ///
    /// 生产路径（tab_worker/renderer）经 `SetVideoPlayers` 命令注入；本方法是
    /// **同进程嵌入方**（wpt-runner testharness / 测试）的等价入口——run_page_scripts
    /// 首次调用后沙箱已初始化，此后注册即被 shim feature-detect 消费。
    pub fn set_media_source_provider(&mut self, provider: impl Fn(&str) -> Option<Vec<u8>> + Send + Sync + 'static) {
        *self.media_source_provider.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::sync::Arc::new(provider));
    }

    /// media-playback M3 切片 2：在 WebView 沙箱上注册播放宿主桥（含源供给方注入）。
    ///
    /// # Errors
    /// 沙箱未初始化（run_page_scripts 前调用）或门面注入执行失败。
    pub fn install_playback_bridge(&mut self) -> Result<(), WebViewError> {
        self.install_playback_bridge_with_clock(None)
    }

    /// 同 [`Self::install_playback_bridge`]，附宿主泵时钟（毫秒）：桥 play 的
    /// `nowMs<=0`（shim 无钟恒 0）翻译为泵时钟现值——registry 播放锚与泵 tick
    /// 同源（M3 扩批 XXV 原点错位修复）。tab_worker/renderer 自持泵时钟的宿主
    /// 经此注入；无泵时钟面用 [`Self::install_playback_bridge`]（nowMs 透传）。
    pub fn install_playback_bridge_with_clock(
        &mut self,
        clock_ms: Option<std::sync::Arc<AtomicU64>>,
    ) -> Result<(), WebViewError> {
        self.ensure_sandbox()?;
        let Some(sandbox) = self.js_sandbox.as_mut() else {
            return Err(WebViewError::Script("no js sandbox".to_string()));
        };
        let registry = std::sync::Arc::clone(&self.video_players);
        let provider = self
            .media_source_provider
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        crate::video_registry::register_video_bridge_callbacks(&mut **sandbox, registry, provider, clock_ms);
        Ok(())
    }

    /// 转换 engine 渲染结果并暂存 canvas_images（逐键像素指纹标记 changed）。
    ///
    /// C4 根因修复：engine 的 canvas_images（paint_svg_element 的内联 SVG 栅格、
    /// Canvas 位图、滤镜 isolate 回注产物）是 `ImagePrimitive` 引用的像素来源，
    /// 此前在 webview 边界被整体丢弃——multi-process 发布链不含这些像素，渲染侧
    /// ImageCache 查不到 key，内联 SVG/Canvas 全部画空白。
    ///
    /// 暂存**不 drain**（见字段注释）；changed = 本帧指纹图中的新 key 或像素指纹
    /// 与上一帧不同（Canvas 稳定 ctx_id 键下内容会变，sent-once 去重对它不成立，
    /// 发布侧据此重发）。指纹表每帧裁剪到当前键集，导航换代自然收敛。
    fn absorb_render_result(&mut self, result: &RenderResult) -> WebViewRenderResult {
        let mut fingerprints = HashMap::with_capacity(result.canvas_images.len());
        let mut staged = Vec::with_capacity(result.canvas_images.len());
        for (key, width, height, rgba) in &result.canvas_images {
            let fp = pixel_fingerprint(rgba);
            let changed = self.canvas_fingerprints.get(key) != Some(&fp);
            fingerprints.insert(*key, fp);
            staged.push((*key, *width, *height, rgba.clone(), changed));
        }
        self.canvas_fingerprints = fingerprints;
        self.pending_canvas_images = staged;
        render_result_to_webview(result)
    }

    /// 借用最新帧暂存的 canvas_images（含 changed 标记）。
    ///
    /// 调用方（renderer 发布路径）过滤后并入 IpcImagePayload：new（sent_keys 未含）
    /// 或 changed（同 key 内容变，如 Canvas 重绘）必发；RequestFrame 重发布时
    /// sent_keys 已被清空，全部暂存自然重发。key 与
    /// [`zero_render_foundation::image_cache::ImageKey`] 同域（engine
    /// `simple_hash(source)` / ctx_id，与 ImagePrimitive.image_key 一致）。
    pub fn pending_canvas_images(&self) -> &[(u64, u32, u32, Vec<u8>, bool)] {
        &self.pending_canvas_images
    }

    /// 复制图片缓存供 UI 线程快照。
    pub fn snapshot_image_cache(&self) -> ImageCache {
        self.image_cache.duplicate_for_snapshot()
    }

    /// WebView 侧缓存文本常驻字节（T78 域账面仪拍：`cached_html` + `cached_css`
    /// 全页副本——renderer runtime 另持同名副本，两处独立保留面分列读数）。
    /// env 门测量读数，非行为路径。
    pub fn cached_text_bytes(&self) -> u64 {
        (self.cached_html.len() + self.cached_css.len()) as u64
    }

    /// 管线账外域读数（T79 账外域仪拍：T78 九域之外——DOM 树/计算样式/布局树/
    /// taffy 状态/帧指纹缓存/样式表缓存，字节口径见
    /// [`zero_engine::OffLedgerReadings`] 字段文档）。env 门测量读数，非行为
    /// 路径；主线程发布点直读（engine 与 WebView 同进程，无 IPC 面）。
    pub fn offledger_readings(&self) -> zero_engine::OffLedgerReadings {
        self.pipeline.offledger_readings()
    }

    /// 加载 URL（同步 HTTP GET）。
    ///
    /// 通过 zero-net 发起 HTTP 请求，获取 HTML 并渲染。
    /// 整个过程是同步阻塞的。
    /// 如果请求失败，加载状态会被重置，并返回错误。
    ///
    /// 子资源加载（goal doc DC-13）：
    /// - 外链样式表：抓取 `<link rel="stylesheet">` 引用的 CSS（按 base URL 解析、
    ///   逐个 HTTP 抓取、合并），随页面 HTML 一并注入级联（见 `resolve_external_css`）。
    /// - 图片子资源：抓取并解码 `<img src>` 引用的图片（见 `fetch_image_subresources`），
    ///   填充 `image_cache` 供下游渲染器绘制，并设 `image_sizes` 供 `<img>` 固有尺寸布局。
    ///
    /// 任一子资源抓取/解码失败仅记录日志、不阻断页面加载（宽松降级）。
    pub fn fetch_url(&mut self, url: &str) -> Result<WebViewRenderResult, WebViewError> {
        tracing::info!("Fetching URL: {url}");

        // 设置加载状态
        self.navigation_epoch = self.navigation_epoch.wrapping_add(1);
        self.focus_owner = None;
        // uievents-compat M2 片 1：导航丢弃悬停/连击态（per-document 生命周期）。
        self.pointer_over = None;
        self.click_streak_target = None;
        // dnd-compat M3：导航废弃进行中的拖放会话（drag* 事件序不跨 document）。
        self.drag_input = DragInputState::new();
        // pointerlock-compat M3 s3：导航清锁镜像（锁不跨 document——RFC §6.4；
        // 解锁跃迁挂报告随渲染循环上报）。
        self.pointer_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_unlocked();
        self.click_streak_count = 0;
        self.pipeline.set_focused_selector(None);
        self.page_scripts_initialized = false;
        let old_url = self.current_url.clone();
        // R3176：referrer = 导航前的页面 URL（document.referrer 读）。
        self.referrer = old_url.clone();
        self.current_url = Some(url.to_string());
        self.set_page_url_wire(url);
        self.set_loading(true);
        self.emit_event(&WebViewEvent::LoadStart(url.to_string()));

        if old_url.as_deref() != Some(url) {
            self.emit_event(&WebViewEvent::UrlChanged(url.to_string()));
        }

        // 更新安全上下文的页面源
        self.security_context.set_page_origin(url);

        // 安全检查：HSTS 升级 + 混合内容阻止
        let effective_url = match self.security_context.check_resource_url(url, "document") {
            ResourceCheckResult::Allow => url.to_string(),
            ResourceCheckResult::Upgraded(https_url) => {
                tracing::info!("Security upgrade: {url} → {https_url}");
                self.current_url = Some(https_url.clone());
                self.set_page_url_wire(&https_url);
                https_url
            }
            ResourceCheckResult::Blocked(reason) => {
                self.set_loading(false);
                self.emit_event(&WebViewEvent::LoadFailed(url.to_string(), reason.clone()));
                return Err(WebViewError::Navigation(reason));
            }
        };

        // 尝试 Service Worker 拦截
        if let Some(origin) = Self::extract_origin(&effective_url) {
            let request = CacheRequest::new(&effective_url);
            match self.sw_registry.intercept_fetch(&request, &origin) {
                FetchInterceptResult::Cached(response) | FetchInterceptResult::Responded(response) => {
                    tracing::info!("Service Worker intercepted fetch for {effective_url}");
                    let html = String::from_utf8(response.body).map_err(|e| {
                        self.set_loading(false);
                        self.emit_event(&WebViewEvent::LoadFailed(
                            effective_url.to_string(),
                            format!("SW response body is not valid UTF-8: {e}"),
                        ));
                        WebViewError::Navigation(format!("SW response body is not valid UTF-8: {e}"))
                    })?;
                    let external_css = self.prepare_page_subresources(&html, &effective_url);
                    let render_result = self.load_html(&html, Some(&external_css));
                    self.set_loading(false);
                    self.emit_event(&WebViewEvent::LoadEnd(effective_url.to_string()));
                    return Ok(render_result);
                }
                _ => {
                    // PassThrough / NoWorker / Error — 继续正常网络请求
                }
            }
        }

        // `ResourceLoader` 统一执行 private cache、条件再验证、在途合并和调度。
        match self.resource_get(&effective_url, FetchPriority::CRITICAL, "document") {
            Ok(response) => {
                let html = response.text().map_err(|e| {
                    self.set_loading(false);
                    self.emit_event(&WebViewEvent::LoadFailed(
                        effective_url.to_string(),
                        format!("Failed to decode response body: {e}"),
                    ));
                    WebViewError::Navigation(format!("Failed to decode response body: {e}"))
                })?;

                tracing::info!("Fetched {} bytes from {effective_url}", html.len());

                // security-hardening M3：HSTS 响应头注册（按最终响应 URL 的 host；
                // 重定向后以 `response.url` 为准）。
                let final_url = if response.url.is_empty() {
                    effective_url.as_str()
                } else {
                    response.url.as_str()
                };
                self.note_hsts_response(final_url, &response.headers);

                // bing-t3（site-optimizer bing-20261010-r1 簇 C1，2026-10-11）：30x
                // 重定向后文档 URL 状态须同步到**最终 URL**——location/地址栏 wire、
                // 安全上下文源、子资源相对解析 base、LoadEnd 事件此前全部停留在
                // 请求 URL（HTML fetch 标准：response 的 URL 即 document URL，
                // https://html.spec.whatwg.org/multipage/browsers.html#document-requested-url）。
                // 症状：www.bing.com 302→cn.bing.com 后渲染 cn 内容但
                // location.href/子资源 base 停在 www（本地 302 fixture 复现）。
                if final_url != effective_url.as_str() {
                    self.adopt_redirect_final_url(final_url);
                }

                // 抓取外链样式表（`<link rel="stylesheet">`），合并后注入级联。
                let external_css = self.prepare_page_subresources(&html, final_url);

                // 渲染 HTML
                let render_result = self.load_html(&html, Some(&external_css));
                self.set_loading(false);
                self.emit_event(&WebViewEvent::LoadEnd(final_url.to_string()));
                Ok(render_result)
            }
            Err(NetError::Timeout) => {
                self.set_loading(false);
                let msg = format!("Request to {effective_url} timed out");
                self.emit_event(&WebViewEvent::LoadFailed(effective_url.to_string(), msg.clone()));
                Err(WebViewError::Navigation(msg))
            }
            Err(NetError::Proxy(detail)) => {
                self.set_loading(false);
                let msg = format!("Proxy error fetching {effective_url}: {detail}");
                self.emit_event(&WebViewEvent::LoadFailed(effective_url.to_string(), msg.clone()));
                Err(WebViewError::Navigation(msg))
            }
            Err(e) => {
                self.set_loading(false);
                let msg = format!("Failed to fetch {effective_url}: {e}");
                self.emit_event(&WebViewEvent::LoadFailed(effective_url.to_string(), msg.clone()));
                Err(WebViewError::Navigation(msg))
            }
        }
    }

    /// 加载 URL（非阻塞 — 仅设置状态）。
    ///
    /// 仅更新 URL 和 loading 标志，不发起网络请求。
    /// 用于需要异步/外部驱动的加载场景。
    /// 调用方应随后调用 `fetch_url` 或 `complete_load` 来完成加载。
    pub fn load_url(&mut self, url: &str) {
        self.navigation_epoch = self.navigation_epoch.wrapping_add(1);
        self.remove_current_service_worker_client();
        self.document_generation = self.document_generation.wrapping_add(1);
        self.service_worker_client_generation
            .store(self.document_generation, Ordering::Relaxed);
        self.focus_owner = None;
        // uievents-compat M2 片 1：导航丢弃悬停/连击态（per-document 生命周期）。
        self.pointer_over = None;
        self.click_streak_target = None;
        // dnd-compat M3：导航废弃进行中的拖放会话（drag* 事件序不跨 document）。
        self.drag_input = DragInputState::new();
        // pointerlock-compat M3 s3：导航清锁镜像（锁不跨 document——RFC §6.4；
        // 解锁跃迁挂报告随渲染循环上报）。
        self.pointer_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_unlocked();
        self.click_streak_count = 0;
        self.pipeline.set_focused_selector(None);
        self.page_scripts_initialized = false;
        let old_url = self.current_url.clone();
        // R3176：referrer = 导航前的页面 URL（document.referrer 读）。
        self.referrer = old_url.clone();
        self.current_url = Some(url.to_string());
        self.set_page_url_wire(url);
        self.set_loading(true);
        self.emit_event(&WebViewEvent::LoadStart(url.to_string()));
        if old_url.as_deref() != Some(url) {
            self.emit_event(&WebViewEvent::UrlChanged(url.to_string()));
        }
    }

    /// 外部已获取 HTML 后完成加载（抓取 CSS/图片子资源并渲染）。
    ///
    /// 供浏览器异步 HTTP fetch 路径使用，行为与 [`Self::fetch_url`] 的子资源处理一致。
    pub fn complete_fetched_page(&mut self, html: &str, page_url: &str) -> WebViewRenderResult {
        // R3176：referrer = 导航前的页面 URL（document.referrer 读）。
        self.referrer = self.current_url.clone();
        self.current_url = Some(page_url.to_string());
        self.set_page_url_wire(page_url);
        // security-hardening M3：页面源登记与 fetch_url 对齐——子资源 Mixed Content/
        // HSTS 判定（prepare_page_subresources 侧）以页面源为前提。
        self.security_context.set_page_origin(page_url);
        let external_css = self.prepare_page_subresources(html, page_url);
        let result = self.load_html(html, Some(&external_css));
        self.set_loading(false);
        self.emit_event(&WebViewEvent::LoadEnd(page_url.to_string()));
        result
    }

    /// 完成加载（手动标记加载结束并渲染 HTML）。
    ///
    /// 用于配合 `load_url` 使用：先 `load_url` 设置状态，
    /// 外部获取到 HTML 内容后调用 `complete_load` 渲染并结束加载。
    pub fn complete_load(&mut self, html: &str, css: Option<&str>) -> WebViewRenderResult {
        let url = self.current_url.clone().unwrap_or_default();
        let result = self.load_html(html, css);
        self.set_loading(false);
        self.emit_event(&WebViewEvent::LoadEnd(url));
        result
    }

    /// 标记加载失败。
    pub fn fail_load(&mut self, error: &str) {
        let url = self.current_url.clone().unwrap_or_default();
        self.set_loading(false);
        self.emit_event(&WebViewEvent::LoadFailed(url, error.to_string()));
    }

    /// 重新渲染（用于 resize 等场景）。
    pub fn render(&mut self) -> WebViewRenderResult {
        self.sync_pipeline_page_state();
        self.pipeline.set_prefers_color_scheme(self.prefers_color_scheme);
        self.pipeline.set_media_type(self.media_type);
        // T61：用户打印页面设置随媒体类型同点重放（render 入口状态重放纪律）。
        self.pipeline.set_print_page_setup(self.print_page_setup);
        let result = self.pipeline.render_html(&self.cached_html, &self.cached_css);
        let render_result = self.absorb_render_result(&result);
        self.last_render = Some(render_result.clone());
        render_result
    }

    /// 在已有 DOM/布局缓存上增量重绘视口（resize 等场景）；无缓存时返回 `None`。
    pub fn render_incremental(&mut self) -> Option<WebViewRenderResult> {
        if self.cached_html.is_empty() {
            return None;
        }
        self.sync_pipeline_page_state();
        self.pipeline.set_prefers_color_scheme(self.prefers_color_scheme);
        self.pipeline.set_media_type(self.media_type);
        // T61：用户打印页面设置随媒体类型同点重放（render 入口状态重放纪律）。
        self.pipeline.set_print_page_setup(self.print_page_setup);
        let result = self.pipeline.repaint_cached_viewport(&self.cached_css)?;
        let render_result = self.absorb_render_result(&result);
        self.last_render = Some(render_result.clone());
        Some(render_result)
    }

    /// Repaint a focus change while preserving live form values and document identity.
    #[doc(hidden)]
    pub fn render_focus_update(&mut self) -> WebViewRenderResult {
        if let Some(doc) = self.pipeline.cached_doc_shared() {
            let mut doc = doc.borrow_mut();
            // Selectors Level 4 §9.3: author focus styles match the focused element in the live DOM.
            // https://drafts.csswg.org/selectors/#the-focus-pseudo
            let owner = self
                .pipeline
                .focused_selector()
                .and_then(|selector| zero_engine::js_dom_bridge::find_by_selector(&doc, selector));
            doc.set_focus_element(owner);
        }
        self.render_incremental().unwrap_or_else(|| self.render())
    }

    /// 导航前设置文档 URL 与 pipeline 状态（供异步加载使用）。
    ///
    /// 必须丢弃上一文档的 `last_render` / 缓存，否则多进程增量 publish 会把旧帧 IPC 到浏览器。
    pub fn prepare_document_state(&mut self, page_url: &str) {
        self.navigation_epoch = self.navigation_epoch.wrapping_add(1);
        self.remove_current_service_worker_client();
        self.document_generation = self.document_generation.wrapping_add(1);
        self.service_worker_client_generation
            .store(self.document_generation, Ordering::Relaxed);
        self.focus_owner = None;
        // uievents-compat M2 片 1：导航丢弃悬停/连击态（per-document 生命周期）。
        self.pointer_over = None;
        self.click_streak_target = None;
        // dnd-compat M3：导航废弃进行中的拖放会话（drag* 事件序不跨 document）。
        self.drag_input = DragInputState::new();
        // pointerlock-compat M3 s3：导航清锁镜像（锁不跨 document——RFC §6.4；
        // 解锁跃迁挂报告随渲染循环上报）。
        self.pointer_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_unlocked();
        self.click_streak_count = 0;
        self.pipeline.set_focused_selector(None);
        self.page_scripts_initialized = false;
        self.last_render = None;
        self.cached_html.clear();
        self.cached_css.clear();
        self.cached_image_sizes.clear();
        self.cached_image_ratios.clear();
        self.cached_image_no_ratio.clear();
        self.image_cache.clear();
        // media-playback DC-4 资源生命周期：导航离开释放解码资源（player/音频解码器/
        // 源字节）——旧页媒体不跨文档泄漏（注册表 Arc 共享给宿主桥/帧泵，就地清空）。
        if let Ok(mut reg) = self.video_players.lock() {
            reg.clear();
        }
        // T13 S5：CanvasRegistry 代际门清理（真跨文档才清；门锚见 `canvas_cleared_url`
        // 字段文档）。活 canvas 像素 buffer 是页面可寻址状态，误清即丢；同 URL 重入
        // （same_navigation 误判窗/同址 reload）跳过，旧文档上下文延至下一异址导航
        // 回收。命中事件 token `canvas_gen_clear`（A/B 命中语义计数面）。
        if self.canvas_cleared_url.as_deref() != Some(page_url) {
            if let Ok(mut reg) = self.canvas_registry.lock() {
                reg.clear_for_new_document();
            }
            self.canvas_cleared_url = Some(page_url.to_string());
            tracing::info!(target: "mem_reclaim", "canvas_gen_clear");
            // T80 G4（峰域刀）：跨文档换代清帧指纹缓存，与 canvas 代际门同门——
            // 真跨文档才清（same_navigation 误判窗不清活文档热帧）；同址重入同键
            // 覆盖，滞留无害。
            self.pipeline.clear_frame_fingerprint_cache();
            tracing::info!(target: "mem_reclaim", "frame_fingerprint_gen_clear");
        }
        // S1 指纹 canvas 基线：文档换代起点 registry 长度（上方清理/保留决策已定）。
        // 同址重入跳过清理时遗留死文档 context 计入基线——S1 键只对本文档代内新增
        // getContext 禁用（`frame_fingerprint` 模块注记）。锁失败取 usize::MAX =
        // 恒偏离 → 禁用（保守回退全量）。
        self.pipeline.set_canvas_ctx_baseline(
            self.canvas_registry
                .lock()
                .map(|reg| reg.contexts.len())
                .unwrap_or(usize::MAX),
        );
        let same_document = self.current_url.as_deref() == Some(page_url);
        self.current_url = Some(page_url.to_string());
        self.set_page_url_wire(page_url);
        self.set_loading(true);
        // 同址重入（加载完成后的预算重渲染）仍是当前文档。清掉 live iframe 表会让
        // 这一帧按空子文档绘制，评论区在截图窗口里变成空白。
        // https://html.spec.whatwg.org/multipage/iframe-embed-object.html#the-iframe-element
        if !same_document {
            zero_engine::clear_iframe_paint_documents();
        }
        self.pipeline.set_document_url(Some(page_url));
        // slice37（mm-regression 根修）：文档换代清 handle→NodeId 持久表——预算渲染
        // 路径（AsyncPageLoad → advance_budgeted_render）不经过 render_html 的 slotmap
        // 换代清零（R100），旧文档条目经下一文档首个 apply 的预植/handle_selectors
        // 返出 re-pollute 反查表（详见 `Pipeline::clear_persistent_handle_nodes` 文档；
        // 预算路径内部的 cached_doc 换代点已在 advance_budgeted_render Done 步对齐清零）。
        // 已知边界（审查 F2，先行存在）：lazy 尾图到达的 is_loading()==false 窗口会
        // 同文档重复进入本函数（same_navigation 误判），清零随之落在活文档上——当前
        // 该时点 renderer 脚本未启/session 随即重绘，无实际损害；script-during-load
        // 路径落地时须先修 same_navigation 语义。
        self.pipeline.clear_persistent_handle_nodes();
        // s80：跨批 id 改名 journal 同批清空（旧文档 selector 迁移史不跨页）。
        self.pipeline.clear_sel_renames();
        self.security_context.set_page_origin(page_url);
        self.emit_event(&WebViewEvent::LoadStart(page_url.to_string()));
    }

    /// 推进预算渲染会话。
    pub fn advance_budget_session(&mut self, session: &mut BudgetedRenderSession, budget_ms: f64) -> BudgetAdvance {
        self.sync_pipeline_page_state_without_iframe_collect();
        self.pipeline.set_prefers_color_scheme(self.prefers_color_scheme);
        self.pipeline.set_media_type(self.media_type);
        // T61：用户打印页面设置随媒体类型同点重放（render 入口状态重放纪律）。
        self.pipeline.set_print_page_setup(self.print_page_setup);
        self.pipeline.advance_budgeted_render(session, budget_ms)
    }

    /// 应用预算渲染结果到 WebView 状态。
    pub fn apply_render_result(&mut self, result: RenderResult, page_url: &str, finished: bool) {
        let render_result = self.absorb_render_result(&result);
        self.last_render = Some(render_result);
        if finished {
            self.set_loading(false);
            self.emit_event(&WebViewEvent::LoadEnd(page_url.to_string()));
        }
    }

    /// 设置缓存 HTML/CSS（异步管线渲染前调用）。
    pub fn set_cached_content(&mut self, html: &str, css: &str) {
        self.cached_html = html.to_string();
        self.page_source_original = html.to_string();
        self.cached_css = css.to_string();
        // uievents-compat M3 尾簇 4：新页面内容到达 = 导航边界——跨批 detached 片段
        // stash 清空（同 load 路径；防跨页 stale 片段复活）。
        self.pipeline.clear_detached_sel_nodes();
        // s80：跨批 id 改名 journal 同批清空（旧文档 selector 迁移史不跨页）。
        self.pipeline.clear_sel_renames();
    }

    /// 当前外部样式表文本（P9-9/R5107：renderer 同步进 js worker，getComputedStyle
    /// 合成源与布局管线同源——读侧不触发渲染，纯字段访问）。
    pub fn cached_css(&self) -> &str {
        &self.cached_css
    }

    /// s177：最近一次加载实际向 engine 发布的外链条目（条目发布时非空，blob 回落
    /// 时空——与 [`Self::cached_css`] 同点由 renderer runtime 同步咽喉读取，随
    /// js worker SetDomSnapshot 钉版下发；读侧不触发渲染，纯字段访问）。
    pub fn external_css_entries(&self) -> &[(String, String)] {
        &self.published_external_css_entries
    }

    /// 已缓存图片固有尺寸。
    pub fn cached_image_sizes(&self) -> &HashMap<u64, (f32, f32)> {
        &self.cached_image_sizes
    }

    /// 更新图片固有尺寸并同步到 pipeline。
    pub fn set_image_sizes(&mut self, sizes: HashMap<u64, (f32, f32)>) {
        self.cached_image_sizes = sizes.clone();
        self.pipeline.set_image_sizes(sizes);
    }

    /// R3906：设置图像自然位图尺寸缓存（paint 层 border-image 9-slice 源矩形用）。
    pub fn set_image_natural_sizes(&mut self, sizes: HashMap<u64, (f32, f32)>) {
        self.pipeline.set_image_natural_sizes(sizes);
    }

    /// 更新 ratio-only 图片信号并同步到 pipeline（CSS §10.3.2，仅 SVG 出现）。
    pub fn set_image_ratios(&mut self, ratios: HashMap<u64, f32>) {
        self.cached_image_ratios = ratios.clone();
        self.pipeline.set_image_ratios(ratios);
    }

    /// 获取已抓取图片的 ratio-only 信号快照（供增量加载合并）。
    pub fn cached_image_ratios(&self) -> &HashMap<u64, f32> {
        &self.cached_image_ratios
    }

    /// 更新 no-ratio 图片信号并同步到 pipeline（CSS §10.3.2，仅 no-ratio SVG 出现）。
    pub fn set_image_no_ratio(&mut self, no_ratio: HashMap<u64, (Option<f32>, Option<f32>)>) {
        self.cached_image_no_ratio = no_ratio.clone();
        self.pipeline.set_image_no_ratio(no_ratio);
    }

    /// 获取已抓取图片的 no-ratio 信号快照（供增量加载合并）。
    pub fn cached_image_no_ratio(&self) -> &HashMap<u64, (Option<f32>, Option<f32>)> {
        &self.cached_image_no_ratio
    }

    /// 获取当前 URL。
    pub fn url(&self) -> Option<&str> {
        self.current_url.as_deref()
    }

    /// 设置页面标题（触发 TitleChanged 事件）。
    pub fn set_title(&mut self, title: &str) {
        self.title = Some(title.to_string());
        self.emit_event(&WebViewEvent::TitleChanged(title.to_string()));
    }

    /// 获取页面标题。
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// Returns the title from the retained DOM after applying script mutations.
    ///
    /// An empty title means the document has no title. `None` means that no live
    /// document is available yet.
    pub fn live_document_title(&self) -> Option<String> {
        let document = self.pipeline.cached_doc_shared()?;
        let document = document.try_borrow().ok()?;
        Some(zero_engine::js_dom_bridge::query_text_from_html_doc(&document, "title"))
    }

    /// 当前缓存的 HTML 源码（用于提取 `<title>` 等）。
    pub fn html_content(&self) -> &str {
        &self.cached_html
    }

    /// 返回当前文档中文本表单控件的 live value 覆盖表。
    pub fn form_control_value_overrides(&self) -> HashMap<String, String> {
        self.pipeline.form_control_value_overrides()
    }

    /// 测试用：按当前 HTML 重解析文档，故意不重锚 handle。
    ///
    /// 生产换代会清掉 NodeId handle。页面脚本仍可能拿着旧 `__n{n}` 写样式。
    #[cfg(test)]
    pub(crate) fn reparse_html_dropping_handles_for_test(&mut self, css: &str) {
        let snapshot = self.cached_html.clone();
        self.pipeline.render_html(&snapshot, css);
    }

    /// 测试用：模拟查询把同一 selector 绑到新 handle，并丢掉创建 handle 的 ledger 项。
    ///
    /// 生产里 `selector_handle_map` 只留一个 handle；ledger 溢出清空后，创建时的
    /// `__n{n}` 只能靠 `handle_selector_forward` 找回。
    #[cfg(test)]
    pub(crate) fn rebind_selector_and_drop_ledger_for_test(
        &mut self,
        selector: &str,
        new_handle: &str,
        old_handle: &str,
    ) {
        {
            let mut sel_map = self.selector_handle_map.lock().unwrap_or_else(|e| e.into_inner());
            sel_map.insert(selector.to_string(), new_handle.to_string());
        }
        self.handle_selector_ledger.remove(old_handle);
    }

    /// 同步宿主持有的页面焦点 selector，供原生控件状态外观使用。
    #[doc(hidden)]
    pub fn set_focused_selector(&mut self, selector: Option<&str>) {
        self.pipeline.set_focused_selector(selector);
    }

    /// 同步页面焦点 selector 及其来源（是否键盘导航）。仅键盘焦点绘制 UA 默认
    /// 焦点环（pipeline `set_focused_from_keyboard` 透传 painter）。
    #[doc(hidden)]
    pub fn set_focused_selector_with_origin(&mut self, selector: Option<&str>, from_keyboard: bool) {
        self.pipeline.set_focused_selector(selector);
        self.pipeline.set_focused_from_keyboard(from_keyboard);
    }

    /// R-s31：同步运行时模态 dialog selector 列表（runner 探测环轮询 shim
    /// `_zwDialogModalAllSels()`）——`:modal` 判定与 `dialog:modal` UA 定位的
    /// render 注入源（pipeline `set_modal_dialog_selectors` 透传）。
    #[doc(hidden)]
    pub fn set_modal_dialog_selectors(&mut self, selectors: Vec<String>) {
        self.pipeline.set_modal_dialog_selectors(selectors);
    }

    /// 刀k215：同步运行时 popover showing selector 列表（runner 探测环轮询 shim
    /// `_zwPopShowingAllSels()`）——menulist 关态 UA display:none 的 render 注入源
    ///（pipeline `set_popover_showing_selectors` 透传）。
    #[doc(hidden)]
    pub fn set_popover_showing_selectors(&mut self, selectors: Vec<String>) {
        self.pipeline.set_popover_showing_selectors(selectors);
    }

    /// 刀k215：runtime showing 态变化后的布局同步（runner 探测环专用）——popover
    /// show/hide 无 DOM mutation，`refresh_if_html_changed` 的 HTML 差分门恒 no-op；
    /// showing 态只在 shim JS 栈（`_zwTopLayer` 表），须强制 render＋布局矩形快照
    /// 刷新才能让 menulist 关态 UA display:none ↔ 开态切换落到 gBCR 命中面。
    #[doc(hidden)]
    pub fn refresh_runtime_state(&mut self) {
        self.render();
        self.refresh_layout_rect_snapshot();
        // 刀k215：快照已承载现 showing 集（调用方均先推 pipeline 注入源再刷新）
        // ——回写同步，gBCR 现算臂门关（bridge mark_runner_showing_snapshot_synced）。
        zero_engine::js_dom_bridge::mark_runner_showing_snapshot_synced();
    }

    /// R4353：脚本化滚动偏移（reftest harness scrollTop/scrollLeft 记录回流）。
    pub fn set_scroll_offsets(&mut self, offsets: Vec<(String, f32, f32)>) {
        self.pipeline.set_scroll_offsets(offsets);
    }

    /// R5052：脚本化文本选区回流（reftest harness shim `_textSelection` 记录，
    /// ≡ set_scroll_offsets 同型透传）。
    pub fn set_text_selections(&mut self, selections: Vec<(String, usize, usize)>) {
        self.pipeline.set_text_selections(selections);
    }

    /// R5384：Selection 插入点回流（css-ui-4 caret 定位；照 [`Self::set_text_selections`]
    /// 同口径——reftest harness 注入，产品路径回流挂账）。
    pub fn set_ce_caret(&mut self, spec: Option<(String, Vec<usize>, usize, bool)>) {
        self.pipeline.set_ce_caret(spec);
    }

    /// 从当前 live Document 查询 selector 对应的 opaque node handle。
    pub fn page_node_handle_for_selector(&self, selector: &str) -> Option<u64> {
        self.pipeline.page_node_handle_for_selector(selector)
    }

    /// 从当前 live Document 查询 selector 匹配的全部 opaque node handle（文档序）。
    pub fn page_node_handles_for_selector(&self, selector: &str) -> Vec<u64> {
        self.pipeline.page_node_handles_for_selector(selector)
    }

    /// 将当前 live Document 的 opaque node handle 解析为唯一选择器。
    pub fn selector_for_page_node_handle(&self, handle: u64) -> Option<String> {
        self.pipeline.selector_for_page_node_handle(handle)
    }

    /// 获取配置。
    pub fn config(&self) -> &WebViewConfig {
        &self.config
    }

    /// 是否正在加载。
    pub fn is_loading(&self) -> bool {
        self.loading
    }

    /// T13 R1：loading 赋值统一入口——值实际翻转时置位 [`Self::take_loading_flip`]
    /// 闩（同值赋值不置位）。所有 `self.loading` 直赋点必须走此入口。
    fn set_loading(&mut self, loading: bool) {
        if self.loading != loading {
            self.loading = loading;
            self.loading_flip = true;
        }
    }

    /// T13 R1：取走翻转沿闩（有未消费翻转沿即 `true`，取后清零）。
    pub fn take_loading_flip(&mut self) -> bool {
        std::mem::take(&mut self.loading_flip)
    }

    /// 获取上次渲染结果。
    pub fn last_render(&self) -> Option<&WebViewRenderResult> {
        self.last_render.as_ref()
    }

    /// 调整大小。
    pub fn resize(&mut self, width: u32, height: u32) {
        // 同尺寸 no-op：重设视口会丢弃渲染状态、触发重解析与图片重解码（解码完成
        // 不保证触发重绘——曾致 parity 采集位图回退到缺图帧且永不恢复）。视口未变时
        // 无需任何处理。
        if self.config.width == width && self.config.height == height {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        // t11 resize 性能：仅更新视口尺寸，保留管线缓存（cached_doc/cached_stylesheets/
        // cached_layout 等）——后续 `render_incremental()` 才能命中免重解析的增量路径。
        // 旧实现整管 `RenderPipeline::new` 重建，每次 resize 全量重解析 HTML+CSS；
        // 拖拽窗口时每步 ~数百 ms，是页面适应滞后（"幻灯片"）的主根因之一。
        // URL/字体/图片等管线状态由 `render()` 入口的 `sync_pipeline_page_state`
        // 与 resize 后调用方的 render 路径重新下推，无需在此重放。
        self.pipeline.set_viewport(width as f32, height as f32);
    }

    /// 设置 CSS font-family 查找表（由宿主从 `FontLoader::build_font_resolver()` 构建）。
    pub fn set_font_resolver(&mut self, resolver: std::collections::HashMap<String, u32>) {
        self.font_resolver = resolver;
        self.pipeline.set_font_resolver(self.font_resolver.clone());
    }

    /// 设置 per-family 行度量与字体相对单位映射。
    ///
    /// 由宿主从 `FontLoader::build_line_metric_map()` 构建并传入。`ex`/`ch` 默认下推；
    /// `line-height:normal` 默认消费显式族名的真实度量。
    pub fn set_font_metric_map(&mut self, map: zero_render_foundation::font::FontFamilyMetricMap) {
        self.font_metric_map = map.clone();
        self.pipeline.set_font_metric_map(map);
    }

    /// 设置用户颜色方案偏好（影响 `prefers-color-scheme` 媒体查询）。
    pub fn set_prefers_color_scheme(&mut self, scheme: PrefersColorSchemeValue) {
        self.prefers_color_scheme = scheme;
        self.pipeline.set_prefers_color_scheme(scheme);
    }

    /// 设置渲染媒体类型（DC-12 @media print/screen 级联；R1992 生产接线）。
    ///
    /// `Print` 使 `@media print` 规则在级联中生效——供浏览器打印预览 / 外部嵌入者
    /// 切换媒体类型。默认 `Screen` = 零行为变更。镜像 `set_prefers_color_scheme`：
    /// 持久化字段 + 即时下推 pipeline，后续 render 入口重放（见各 render 方法）。
    pub fn set_media_type(&mut self, media_type: MediaType) {
        self.media_type = media_type;
        self.pipeline.set_media_type(media_type);
    }

    /// M2-S1b（compositor-animation-continuity）：设置合成动画导出开关。
    ///
    /// 默认 false = 零行为变更；true 时全量渲染帧（`render()` 等 render_html 路径）
    /// 额外导出可合成动画声明（`WebViewRenderResult::animation_declarations`）与
    /// paint 动画作用域（`animation_scopes`），供 renderer 换算 protocol 后经
    /// CompositorAnimationState 发往合成器。镜像 `set_media_type`：持久化字段 +
    /// 即时下推 pipeline，后续 render 入口重放。
    pub fn set_compositor_animations(&mut self, enabled: bool) {
        self.compositor_animations = enabled;
        self.pipeline.set_compositor_animations(enabled);
    }

    /// 设置用户打印页面设置（T61 打印预览：方向 + 页边距；`None` 清除回默认链）。
    ///
    /// 镜像 `set_media_type`：持久化字段 + 即时下推 pipeline，后续 render 入口重放。
    /// 真实优先级（`@page` > 用户设置 > A4/0 默认）由引擎
    /// `extract_print_page_geometry` 统一裁决。
    pub fn set_print_page_setup(&mut self, setup: Option<zero_engine::PrintPageSetup>) {
        self.print_page_setup = setup;
        self.pipeline.set_print_page_setup(setup);
    }

    /// 设置是否跳过调试属性指示器（R1996）。
    ///
    /// 默认 `true`（跳过，生产嵌入干净渲染）。dev 工具需要可视化 CSS 属性指示器
    ///（border-collapse/break/overflow-wrap 等元素边角标记）时可传 `false` 开启；
    /// 设置持久化，resize 重建 pipeline 后仍然生效。
    pub fn set_skip_indicators(&mut self, skip: bool) {
        self.skip_indicators = skip;
        self.pipeline.set_skip_indicators(skip);
    }

    /// 命中测试链接，坐标为 WebView 视口内的 CSS 逻辑像素。
    ///
    /// 若存在当前页面 URL，会将相对 `href` 解析为绝对 URL 后再返回。
    pub fn hit_test_link(&self, x: f32, y: f32) -> Option<String> {
        let href = self.pipeline.hit_test_link(x, y)?;
        Some(match self.current_url.as_deref() {
            Some(base) => resolve_document_url(base, &href),
            None => href,
        })
    }

    /// 命中测试图片，返回绝对化后的 `src`。
    pub fn hit_test_image(&self, x: f32, y: f32) -> Option<String> {
        let src = self.pipeline.hit_test_image(x, y)?;
        Some(match self.current_url.as_deref() {
            Some(base) => resolve_document_url(base, &src),
            None => src,
        })
    }

    /// 命中测试元素，坐标为 WebView 视口内的 CSS 逻辑像素。
    pub fn hit_test_element(&self, x: f32, y: f32) -> Option<zero_engine::ElementHit> {
        self.pipeline.hit_test_element(x, y)
    }

    /// 构建主线程命中测试快照（与最近一次渲染一致）。T102：返回 `Arc` 共享句柄
    /// （pipeline 复用槽命中时与上一次发布共享同一快照，深拷消失）。
    pub fn build_hit_test_cache(&self) -> Option<std::sync::Arc<zero_engine::HitTestCache>> {
        self.pipeline.build_hit_test_cache()
    }

    /// T102：最近一次 [`Self::build_hit_test_cache`] 是否命中复用槽（publish
    /// assemble 遥测读数）。
    pub fn pipeline_hit_test_last_reuse(&self) -> bool {
        self.pipeline.hit_test_last_reuse()
    }

    /// 抓取 URL 文本资源（用于外链脚本等）。
    pub fn fetch_text_at(&self, url: &str) -> Result<String, WebViewError> {
        if is_file_url(url) {
            check_file_subresource_scope(url, self.current_url.as_deref()).map_err(WebViewError::Navigation)?;
        }
        let resp = self
            .resource_get(url, FetchPriority::HIGH, "script")
            .map_err(|e| WebViewError::Navigation(format!("fetch {url}: {e}")))?;
        resp.text()
            .map_err(|e| WebViewError::Navigation(format!("decode {url}: {e}")))
    }

    /// 经统一资源加载器同步取得 HTTP 子资源；`file:` 保持本地读取语义。
    /// security-hardening M3：HTTPS 导航响应的 HSTS 注册（`mixed_content_enforcement`
    /// 门内——与 Mixed Content 分级阻止同一策略面）。解析最终响应 URL 的 host +
    /// `Strict-Transport-Security` 头 → `register_hsts`；解析失败/非 HTTPS/无头
    /// 静默跳过。spec https://w3c.github.io/webappsec-secure-contexts/ 与
    /// https://tools.ietf.org/html/rfc6797#section-6.1（host 只认最终 URL）。
    pub(crate) fn note_hsts_response(&mut self, final_url: &str, headers: &[(String, String)]) {
        if !self.config.mixed_content_enforcement || !final_url.starts_with("https://") {
            return;
        }
        let Some(value) = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("strict-transport-security"))
            .map(|(_, value)| value.clone())
        else {
            return;
        };
        let Some(host) = url::Url::parse(final_url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_string))
        else {
            return;
        };
        if self.security_context.register_hsts(&host, &value) {
            tracing::info!("HSTS registered for {host}: {value}");
        }
    }

    fn resource_get(&self, url: &str, priority: FetchPriority, destination: &str) -> Result<HttpResponse, NetError> {
        if is_file_url(url) {
            return self.http_client.get(url);
        }
        ResourceLoader::shared()
            .submit(
                ResourceRequest::get(url, priority)
                    .with_destination(destination)
                    .with_timeout_secs(self.http_client.timeout_secs),
            )
            .recv()
            .map_err(|_| NetError::Network("resource loader worker exited".to_string()))?
            .map_err(|error| {
                if error == NetError::Timeout.to_string() {
                    NetError::Timeout
                } else {
                    NetError::Network(error)
                }
            })
    }

    /// Count the parsed document's iframe elements, including frames hidden by CSS.
    pub fn document_iframe_count(&self) -> u32 {
        self.pipeline.cached_doc_shared().map_or(0, |document| {
            let document = document.borrow();
            u32::try_from(document.get_elements_by_tag_name("iframe").len()).unwrap_or(u32::MAX)
        })
    }

    /// 文档布局高度（CSS 逻辑像素）。
    pub fn document_height(&self) -> Option<f32> {
        self.pipeline.document_height()
    }

    /// 取出「自上次 render 后新产生」的过渡事件（R3248 transitionend + R3252 transitionrun/transitionstart）。
    /// 返回 [`zero_engine::TransitionEvent`] 列表（`kind` 区分 Run/Start/End）；每次调用清空缓冲。宿主据此向
    /// JS 派发 `new TransitionEvent(kind.as_event_type(), {propertyName, elapsedTime, bubbles:true})`。
    pub fn take_pending_transition_events(&mut self) -> Vec<zero_engine::TransitionEvent> {
        self.pipeline.take_pending_transition_events()
    }

    /// 取出「自上次 render 后新产生」的动画事件（R3249 animationend + R3250 animationiteration + R3251
    /// animationstart）。返回 [`zero_engine::AnimationEvent`] 列表（`kind` 区分 Start/End/Iteration）；每次调用
    /// 清空缓冲。宿主据此向 JS 派发
    /// `new AnimationEvent(kind.as_event_type(), {animationName, elapsedTime, bubbles:true})`。
    pub fn take_pending_animation_events(&mut self) -> Vec<zero_engine::AnimationEvent> {
        self.pipeline.take_pending_animation_events()
    }

    /// js-dom R342：动画时钟推进泵（runner 动画用例基建）——先应用页面脚本排队的
    /// mutation（style 写入等，否则 tick 看不到样式变化），再对缓存文档重算样式并推进
    /// transition/animation 时钟，事件进 pipeline 的 pending 缓冲，随后
    /// [`Self::take_pending_transition_events`] / [`Self::take_pending_animation_events`]
    /// 取用派发。`current_time` 为动画时钟时间（秒）。未渲染过（无缓存文档）时 no-op。
    pub fn pump_animation_clock(&mut self, current_time: f64) -> bool {
        // 页面脚本（含 promise_test 回调、事件 listener 回调）设置的 style/mutation
        // 先落到活 DOM——否则时钟 tick 看不到样式变化，过渡/动画永不推进（R342 实测）。
        // apply 内部对混合批做「结构→基线→样式」两步切分（见
        // [`Self::apply_pending_shared_mutations`]），保证 before-change style 基线。
        // 失败（如 stale handle）时该 mutation 丢弃——时钟 tick 继续对当前活 DOM 推进，
        // 不因单条坏 mutation 阻塞后续帧（与 runner 探针循环的容错语义一致）。
        let _ = self.apply_pending_shared_mutations();
        self.pipeline.tick_animation_clock(current_time)
    }

    /// uievents-compat M3 尾簇 7：pending 共享 mutation 队列的显式 flush（探测轮首
    /// 调用）。真实浏览器里页内 DOM 变更同步可见（同一 JS 堆）；runner 的 shim 把
    /// 结构变更拆成 shim 树（同步）+ 宿主 wire（异步 drain）两层——wire 只在
    /// `pump_animation_clock`（探测轮尾）等 drain 点落活 DOM，使「上一轮 JS 末尾
    /// re-append → 本轮 JS 首个 getElementById」断代一轮（mouseover-at-removing
    /// 30 迭代链 i1 起整链 microtask 塌缩进单轮、永不自愈的根因）。探测轮首先
    /// drain，本轮 JS（timer/rAF 回调、事件 listener）查询即读到上一轮变异的当下
    /// 真相；队列空时零成本（cursor 早退）。
    pub fn flush_pending_shared_mutations(&mut self) -> Result<(), WebViewError> {
        self.apply_pending_shared_mutations()
    }

    /// R342：应用 mutation 子集（不触发渲染增量分支——泵随后统一 tick 重算）。
    /// 更新 `applied_mutations` 游标并同步 handle 映射（与
    /// [`Self::apply_pending_shared_mutations`] 同机制，按给定子集切分）。
    fn apply_mutations_subset(&mut self, subset: &[zero_engine::js_dom_bridge::DomMutation]) {
        // t2-pb1 F2：共享队列路径（动画泵/tick observer）批内 apply 同样置脏。
        // 刀k233：BindHandleToSel-only 批不入脏账（同 apply_dom_mutations_and_render
        // 口径——纯记账零渲染增量）。
        if self.script_batch_active
            && !subset.is_empty()
            && !subset
                .iter()
                .all(|m| matches!(m, zero_engine::js_dom_bridge::DomMutation::BindHandleToSel { .. }))
        {
            self.script_batch_dirty = true;
        }
        if subset.is_empty() {
            return;
        }
        let html_snapshot = {
            let forward = self.persistent_handle_forward();
            // R344：失败不再静默——单条坏 mutation（如跨重建失配的 handle）中止整批
            // apply 会让后续 Create/Append 全部丢失（元素凭空消失），warn 留痕供归因。
            if !self.script_batch_active {
                self.refresh_iframe_paint_documents();
            }
            match self
                .pipeline
                .render_with_dom_mutations_persistent(subset, &self.cached_css, Some(&forward))
            {
                Ok((_, snap, handles)) => {
                    self.merge_handle_selectors(&handles);
                    // slice33：apply 成功即履行 R100 失效契约（见 evict_removed_identities 文档）。
                    self.evict_removed_identities(subset, &handles);
                    snap
                }
                Err(error) => {
                    tracing::warn!("apply_mutations_subset: {error}");
                    None
                }
            }
        };
        self.applied_mutations += subset.len();
        // R383a 配对发布（同 apply_pending_shared_mutations：apply 与游标发布之间的
        // 同 turn 窗口使跨代际桶判定读到滞后前缀）。
        zero_engine::js_dom_bridge::publish_mut_applied_cursor(self.applied_mutations);
        if let Some(mutated) = html_snapshot {
            self.cached_html = mutated;
            // s168c：基座就地换代（游标发布配对——见 sync_dom_html_bridge 文档）。
            self.sync_dom_html_bridge();
            // s425：非批量路径的 apply 已就地渲染（批量期间 defer 到
            // `end_script_batch` 统一渲染并刷新）——同点刷新布局 rect 快照，动态
            // 插入元素的 gBCR/offset* 读不再停在导航时点。
            if !self.script_batch_active {
                self.refresh_layout_rect_snapshot();
            }
        }
        // R379/pa2b：与 apply_pending_shared_mutations 同款换代通知（两步 apply 的结构
        // 批/样式批各通知一次——第二次 no-op 幂等，标记表已空）。T26（DF1-F1）：通知
        // 期间嵌套 execute_script 尾部 apply 跳过——护栏由 flush 入口
        // （apply_pending_shared_mutations，round 2 DF2-F1 起单步与两步全程持有）
        // 统一置位/清除，本函数不再自管。
        let bump = self.execute_script(
            "if (typeof globalThis.__zw_apply_generation_bump === 'function') globalThis.__zw_apply_generation_bump();",
        );
        let _ = bump;
    }

    /// 执行 JavaScript。
    ///
    /// 需要 zero-script-sandbox 后端引擎（V8/QuickJS）。
    /// 当前尚未集成 JS 引擎，返回 `WebViewError::NotImplemented`。
    /// 执行 JavaScript 脚本。
    ///
    /// 在 WebView 的 JavaScript 沙箱中执行脚本，返回结果的字符串表示。
    ///
    /// # 错误
    ///
    /// - [`WebViewError::Script`] — 脚本编译或运行时错误
    /// - [`WebViewError::InvalidInput`] — 脚本为空
    pub fn execute_script(&mut self, script: &str) -> Result<String, WebViewError> {
        tracing::debug!("execute_script called: {} bytes", script.len());

        if let Some(ext) = &self.external_script {
            return ext(script).map_err(WebViewError::Script);
        }

        self.ensure_sandbox()?;
        // P1b L1b（R3108）：执行前安装/刷新原生 DOM 绑定（native_dom=true 时），确保脚本
        // 可用 `__zw_native_element_for_id` 且 DOM 源为当前 live Document。
        // js-dom M6 S0q：quickjs feature 下走 QuickJS 原生绑定（quickjs_dom_bindings）。
        #[cfg(any(feature = "v8", feature = "quickjs"))]
        self.install_native_dom_bindings();
        // R3295：确保 DOM shim（`window`/`document`/`addEventListener`/`__zw_user_scroll` 等）
        // 已注入。此前仅 `run_page_scripts_impl` / `dispatch_event` 装 shim，**独立 `execute_script`
        // 调用（外部 embedder 或 BrowserApp 单进程无 js_worker 时的内联脚本路径）shim 未初始化** →
        // 脚本中 `window.addEventListener(...)` 抛 ReferenceError、`__zw_user_scroll` typeof='undefined'。
        // 仿 `dispatch_event`（webview.rs:1486）既定幂等模式（`js_shim_initialized` 守卫，仅首次装一次）。
        // 生产多进程 js_worker 路径经 `external_script` 早 return（:1110），不触此分支，零回归。
        self.ensure_js_shim()?;
        // js-dom R344：刷新 live 查询源——pipeline 结构性 apply（render_html 重建）会替换
        // cached_doc 的 Rc，不刷新则 shim 的 LIVE_QUERY_DOC 停留在旧代 Document，跨帧
        // dispatch 脚本的 querySelector 查不到新元素（动画事件派发对新建元素静默丢事件）。
        // 镜像 dispatch_event（:2181）的既定发布模式。
        zero_engine::js_dom_bridge::publish_live_query_doc(self.pipeline.cached_doc_shared());
        if script.trim().is_empty() {
            return Err(WebViewError::Script("script is empty".into()));
        }
        // T26（P33 主干回归）：本入口自 R3295 起注入 js_dom shim，但 shim 全局
        //（`new URL`/`Request`/`Response`/Cache API…）依赖 `register_dom_callbacks`
        // 武装的 host 桥（`__zw_parse_url` 等，js_dom_bridge/callbacks.rs 注册区）——
        // 此前仅 run_page_scripts / execute_script_with_dom / dispatch_event 注册，
        // 独立 execute_script 的 shim 全局停在缺桥状态：页面脚本 `cache.put(绝对URL)`
        // 经 `new Request` → `_zwRequestValidate` → `new URL` 恒抛 TypeError。
        // 镜像 execute_script_with_dom 的武装集：mutation 游标发布 + DOM 回调 +
        // identity/pointer 桥（嵌入宿主桥面与页面 runtime 契约逐脚本执行入口对齐）。
        // 回归修（2026-10-31，form-url-encoding CI 面 0P）：武装只做一次——本入口被
        // runner 探测环每轮多次调用，逐调用重注册以新 Arc（dom_html 快照等）重绑
        // shim DOM 桥状态，会打断 iframe 文档异步物化（form.submit 后 iframe onload
        // 永不派发，encode-form 全体挂到页级超时）。旗标见
        // [`Self::dom_bridge_host_armed`]；每页 run_page_scripts 的常规重武装
        // 不走本入口、不受影响。
        let arm_bridge_now = !self.dom_bridge_host_armed;
        if arm_bridge_now {
            zero_engine::js_dom_bridge::publish_mut_applied_cursor(self.applied_mutations);
            {
                let mutations = self.shared_mutations.clone();
                let dom_html: std::sync::Arc<std::sync::Mutex<String>> =
                    std::sync::Arc::new(std::sync::Mutex::new(self.cached_html.clone()));
                self.dom_html_bridge = Some(std::sync::Arc::clone(&dom_html));
                let page_url = self.page_url_wire.clone();
                let sandbox = self.js_sandbox.as_mut().expect("js sandbox");
                register_dom_callbacks(
                    &mut **sandbox,
                    &mutations,
                    &dom_html,
                    &page_url,
                    &self.canvas_registry,
                    Some(&self.layout_rect_snapshot),
                );
                // k217：scrollWidth/Height 真值面回调（shim 先探，未命中回落 client 近似）。
                Self::register_scroll_overflow_bridge(
                    &self.scroll_overflow_snapshot,
                    &dom_html,
                    &self.handle_selector_forward,
                    &mutations,
                    &mut **sandbox,
                );
                Self::register_identity_bridge_callback(&self.selector_handle_map, &mut **sandbox);
                Self::register_pointer_lock_state_callback(&self.pointer_lock, &mut **sandbox);
                Self::register_forward_identity_bridge_callback(&self.handle_selector_forward, &mut **sandbox);
                Self::register_evicted_reanchor_callback(
                    &self.selector_handle_map,
                    &self.handle_selector_forward,
                    &mut **sandbox,
                );
            }
            self.dom_bridge_host_armed = true;
        }
        self.poll_pending_dynamic_imports();
        self.drain_next_async_callback_if_pending(std::time::Duration::from_millis(20));
        let sandbox = self.js_sandbox.as_mut().expect("js sandbox");
        sandbox
            .execute("__zw_begin_script&&__zw_begin_script();")
            .map_err(|e| WebViewError::Script(format!("{e}")))?;
        match sandbox.execute(script) {
            Ok(result) => {
                tracing::debug!("execute_script completed in {:.2}ms", result.execution_time_ms);
                // P1b L1b（R3108）：native 写经此路径直改 live cached_doc（不经 polyfill
                // DomMutation 队列）→ 检测并重渲染，使 native 写入可见于渲染。
                // event-loop-spec M2：gate 扩 quickjs（M6 S0q 起双引擎均有 native 绑定——
                // quickjs native 写此前既无重渲染也无 MO 排空，DC-7 对等收口）。
                #[cfg(any(feature = "v8", feature = "quickjs"))]
                self.sync_render_after_native_dom();
                // T26：本入口已武装 shim 写桥，执行期记录的新增 DOM 变更在此应用
                //（游标尾部；不 apply 会把变更滞留共享队列——镜像 execute_script_with_dom）。
                // 回归修（2026-10-31）：与入口武装同门——只在本次调用完成武装时收尾
                // apply；稳态调用不触碰共享队列（对齐 T26 之前的裸入口语义，探测环
                // 不再逐轮打扰异步文档物化）。
                // T26（DF1-F1）：apply 重入护栏——本调用可能处于 apply_pending_shared_
                // mutations 尾部换代通知的嵌套栈内（applying_mutations 置位，round 2
                // DF2-F1 起单步与两步路径全程持有）。此时外层 apply 尚未收口，此处 apply
                // 会把外层未落地的子批抢先应用（两步切分下样式先于 before-change 基线 +
                // 外层随后重复应用同批，游标永久超前 M，同代后续 mutation 被钳制静默
                // 跳过；单步下换代钩子再排队 mutation 即逐层重入直至栈耗尽）。跳过：
                // 外层自会应用其尾部；嵌套脚本新排队的 mutation 留给下次 apply（既有
                // 生产者语义）。
                if !self.applying_mutations.load(Ordering::Relaxed) {
                    self.apply_pending_shared_mutations()?;
                }
                // performance-api-compat M2-S1：本 execute 即一次任务边界——超阈值执行
                // 的 longtask 条目在此发射（runner 探测环 timer 回调经此路径覆盖）。
                self.drain_long_task_entries();
                Ok(result.value)
            }
            Err(e) => Err(WebViewError::Script(format!("{e}"))),
        }
    }

    fn execute_script_raw(&mut self, script: &str) -> Result<String, WebViewError> {
        let sandbox = self
            .js_sandbox
            .as_mut()
            .ok_or_else(|| WebViewError::Script("no js sandbox".to_string()))?;
        sandbox
            .execute(script)
            .map(|result| result.value)
            .map_err(|error| WebViewError::Script(format!("{error}")))
    }

    /// 惰性初始化进程内 JS 沙箱（V8/QuickJS isolate）。
    ///
    /// WebView 创建时不再无条件初始化沙箱（无脚本页面无需 V8 isolate）；
    /// 首次实际执行脚本时（execute_script / run_page_scripts / dispatch_event）
    /// 才创建。`external_script` 模式保持 None（与旧行为一致：无进程内沙箱）。
    ///
    /// https://html.spec.whatwg.org/#scripting — 页面无脚本时跳过脚本执行环境
    /// 初始化是合规优化（脚本执行语义不变，仅延后环境创建时机）。
    fn ensure_sandbox(&mut self) -> Result<(), WebViewError> {
        if self.external_script.is_some() {
            return Err(WebViewError::Script("no js sandbox".to_string()));
        }
        if self.js_sandbox.is_some() {
            return Ok(());
        }
        let js_config = zero_script_sandbox::SandboxConfig {
            persistent_context: true,
            // 嵌入式页面多为轻 JS：初始堆限小（128MB），避免 V8 按系统内存
            // 预提交大堆；堆按需增长，上限仍由 heap_limit（默认无限制）控制。
            initial_heap_size: 128 * 1024 * 1024,
            ..Default::default()
        };
        // js-dom R84：v8+quickjs 组合态（workspace 单 cargo 调用 feature 并集）下双分支
        // 都编译 → `js_config` 被 move 两次（E0382）。v8 分支 clone 持有；单 feature
        // 语义不变。
        #[cfg(feature = "v8")]
        let mut sandbox: Box<dyn zero_script_sandbox::Sandbox> = Box::new(
            zero_script_sandbox::V8Sandbox::with_config(js_config.clone())
                .map_err(|e| WebViewError::Script(format!("V8 sandbox init: {e}")))?,
        );
        #[cfg(all(feature = "quickjs", not(feature = "v8")))]
        let mut sandbox: Box<dyn zero_script_sandbox::Sandbox> = Box::new(
            zero_script_sandbox::QuickJSSandbox::with_config(js_config)
                .map_err(|e| WebViewError::Script(format!("QuickJS sandbox init: {e}")))?,
        );
        let timer_callback_tx = self.async_callback_tx.clone();
        let pending_timer_callbacks = self.pending_timer_callbacks.clone();
        sandbox.register_callback(
            "__zw_setTimeout",
            Box::new(move |args| {
                let id = args.first().cloned().unwrap_or_default();
                if id.is_empty() {
                    return String::new();
                }
                let delay_ms = args.get(1).and_then(|delay| delay.parse::<u64>().ok()).unwrap_or(0);
                let timer_callback_tx = timer_callback_tx.clone();
                let pending_timer_callbacks = pending_timer_callbacks.clone();
                pending_timer_callbacks.fetch_add(1, Ordering::Release);
                std::thread::spawn(move || {
                    if delay_ms > 0 {
                        std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                    }
                    let _ = timer_callback_tx.send((id, String::new()));
                    pending_timer_callbacks.fetch_sub(1, Ordering::Release);
                });
                String::new()
            }),
        );
        let iframe_drain_results = self.async_navigation_results.clone();
        sandbox.register_callback(
            "__zw_drain_async_iframe",
            Box::new(move |args| {
                let id = args.first().map(String::as_str).unwrap_or("");
                if id.is_empty() {
                    return String::new();
                }
                let deadline = std::time::Instant::now() + std::time::Duration::from_millis(50);
                loop {
                    if let Ok(mut results) = iframe_drain_results.lock()
                        && let Some(result) = results.remove(id)
                    {
                        return result;
                    }
                    if std::time::Instant::now() >= deadline {
                        return String::new();
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            }),
        );
        Self::register_service_worker_host_callbacks(
            &mut *sandbox,
            ServiceWorkerHostContext {
                manager: self.sw_manager.clone(),
                fetchers: ServiceWorkerFetchers {
                    source: self.script_source_fetcher.clone(),
                    response: self.service_worker_script_fetcher.clone(),
                    worker: self.fetch_handler.clone(),
                },
                page_url: self.page_url_wire.clone(),
                client_id: self.service_worker_client_id.clone(),
                client_generation: self.service_worker_client_generation.clone(),
                event_backlog: self.service_worker_event_backlog.clone(),
                timeout_secs: self.http_client.timeout_secs,
            },
        );
        self.indexed_db_bridge.register(&mut *sandbox, &self.page_url_wire);
        self.cache_storage_bridge.register(&mut *sandbox, &self.page_url_wire);
        self.opfs_bridge.register(&mut *sandbox, &self.page_url_wire);
        // js-dom R201：V8 看门狗超时（0 = 无——生产默认不截断；测试宿主设非零后
        // 页面脚本死循环经 terminate_execution 截断为 ScriptError::Timeout）。
        if self.config.script_timeout_ms > 0 {
            sandbox.set_timeout_ms(self.config.script_timeout_ms);
        }
        self.js_sandbox = Some(sandbox);
        self.dom_bridge_host_armed = false;
        Ok(())
    }

    /// bing-t3（C1）：重定向追完后采纳最终 URL 为文档 URL——同步 current_url、
    /// location wire（page_url_wire）、安全上下文源并公告 UrlChanged。供 fetch_url
    /// 成功路径与 tab worker（InProcessFetchHost 捕获）共用。
    pub fn adopt_redirect_final_url(&mut self, final_url: &str) {
        self.current_url = Some(final_url.to_string());
        self.set_page_url_wire(final_url);
        self.security_context.set_page_origin(final_url);
        self.emit_event(&WebViewEvent::UrlChanged(final_url.to_string()));
    }

    fn set_page_url_wire(&self, page_url: &str) {
        if let Ok(mut current) = self.page_url_wire.lock() {
            *current = page_url.to_string();
        }
    }

    fn remove_current_service_worker_client(&self) {
        let client_id = format!(
            "{}:{}",
            self.service_worker_client_id,
            self.service_worker_client_generation.load(Ordering::Relaxed)
        );
        if let Ok(mut manager) = self.sw_manager.lock() {
            manager.remove_client(&client_id);
        }
    }

    fn reset_service_worker_document_projection(&mut self) {
        if !self.js_shim_initialized {
            return;
        }
        let Some(sandbox) = self.js_sandbox.as_mut() else {
            return;
        };
        if let Err(error) = sandbox.execute(
            "if (typeof globalThis.__zwServiceWorkerDocumentCommit === 'function') {
               globalThis.__zwServiceWorkerDocumentCommit();
             }",
        ) {
            tracing::warn!("Service Worker document projection reset failed: {error}");
        }
    }

    /// P1b L1b（R3108）：在持久 V8 Context 安装/刷新原生 DOM 绑定（kill-switch `native_dom`
    /// 默认关 → 零回归）。
    ///
    /// 每次脚本执行前调用：经 `cached_doc_shared` 取**当前** live Document（`render_html`
    /// 会替换 `cached_doc` 的 `Rc`，须每次刷新 DOM 源，避免 native 绑定指向旧 Document），
    /// 未渲染时回落 re-parse `cached_html` 快照（R3097 行为）。闭合 R3107：此前 native 绑定
    /// 仅 `run_page_scripts_impl` 非空脚本路径安装，`execute_script` 直接调用路径未安装
    /// （`__zw_native_element_for_id` 未定义 → R3107 de-inert 测试 red）。详见 RFC §3.7。
    #[cfg(feature = "v8")]
    fn install_native_dom_bindings(&mut self) {
        // R384（js-dom M5）：线程局部代际校验——缓存属别的 Isolate 时先 reset 再装
        // （跨 WebView 模板 Global 复用 panic 闭合）；相符则复用（同 WebView 跨
        // execute identity 保留）。
        let state_gen = zero_engine::dom_bindings::state_generation();
        if self.native_state_gen != Some(state_gen) {
            zero_engine::dom_bindings::reset_native_state();
        }
        let Some(sandbox) = self.js_sandbox.as_mut() else {
            return;
        };
        let live = self.pipeline.cached_doc_shared();
        let html = self.cached_html.clone();
        let live_some = live.is_some();
        // R384 性能：同代际 + 本 WebView 已装过 → 仅刷 DOM 源（Rc 交换，ns 级），
        // 跳过模板重建 + 全局重注册（webview_render/load 系微基准 2-4× 退化的根因——
        // flip 后每次 execute_script 都走全量 install）。跨代际/首次 → 全量 install。
        if self.native_state_gen == Some(state_gen) && self.native_installed_for_gen {
            if let Some(doc) = live {
                zero_engine::dom_bindings::refresh_dom_source(doc);
            }
            return;
        }
        let _ = sandbox.install_native_bindings(Box::new(move |scope, ctx| {
            if let Some(doc) = live {
                zero_engine::dom_bindings::install_dom_bindings(scope, ctx, doc);
            } else {
                zero_engine::dom_bindings::install_dom_bindings_from_html(scope, ctx, &html);
            }
        }));
        tracing::debug!(live = live_some, "native DOM bindings installed (native_dom=true)");
        // R384：记录装完后的代际（install 本身不 bump——只有 reset 才 bump）。
        self.native_state_gen = Some(zero_engine::dom_bindings::state_generation());
        self.native_installed_for_gen = true;
    }

    /// js-dom goal M6 S0q：QuickJS 版 [`Self::install_native_dom_bindings`]（镜像 V8 逻辑，
    /// kill-switch `native_dom` 默认关 → 零回归）。经 `install_native_bindings_quickjs`
    /// escape-hatch 在持久 QuickJS Context 安装 `quickjs_dom_bindings`（`__zw_native_element_for_id`
    /// 工厂 + nodeType/tagName/nodeName/id 原生 getter，S0q PoC 面）。
    /// js-dom R84：v8+quickjs 组合态同名方法重复定义（E0592）——not(v8) 门控，quickjs-only
    /// 构建不变。
    #[cfg(all(feature = "quickjs", not(feature = "v8")))]
    fn install_native_dom_bindings(&mut self) {
        let Some(sandbox) = self.js_sandbox.as_mut() else {
            return;
        };
        let live = self.pipeline.cached_doc_shared();
        if self.native_installed_for_gen {
            let document = live.unwrap_or_else(|| Rc::new(RefCell::new(zero_dom::parse_html(&self.cached_html))));
            zero_engine::quickjs_dom_bindings::replace_quickjs_dom_source(document);
            return;
        }
        let html = self.cached_html.clone();
        let live_some = live.is_some();
        let installed = sandbox.install_native_bindings_quickjs(Box::new(move |ctx| {
            if let Some(doc) = live {
                zero_engine::quickjs_dom_bindings::install_dom_bindings_quickjs(ctx, doc);
            } else {
                zero_engine::quickjs_dom_bindings::install_dom_bindings_quickjs_from_html(ctx, &html);
            }
        }));
        if installed {
            self.native_installed_for_gen = true;
            tracing::debug!(
                live = live_some,
                "QuickJS native DOM bindings installed (native_dom=true)"
            );
        }
    }

    /// 幂等确保 DOM shim（[`generate_js_dom_shim`]）已注入进程内沙箱。
    ///
    /// shim 提供 `window`/`document`/`addEventListener`/`__zw_user_scroll` 等 web 全局，
    /// 是页面脚本与独立 `execute_script` 调用的基础。重复注入会重置内部 `_nodeMap` 丢失监听器，
    /// 故 `js_shim_initialized` 守卫仅装一次（与 `run_page_scripts_impl` 同款幂等语义）。
    ///
    /// 调用方须先 `ensure_sandbox`（保证 `js_sandbox = Some`）。生产多进程路径经 `external_script`
    /// 早 return，不触此方法。R3295 引入以闭合「独立 `execute_script` 调用缺 shim」gap。
    fn ensure_js_shim(&mut self) -> Result<(), WebViewError> {
        if self.js_shim_initialized {
            return Ok(());
        }
        #[cfg(all(feature = "quickjs", not(feature = "v8")))]
        if !self.native_installed_for_gen {
            self.install_native_dom_bindings();
        }
        let sandbox = self
            .js_sandbox
            .as_mut()
            .ok_or_else(|| WebViewError::Script("no js sandbox".to_string()))?;
        sandbox
            .execute(generate_js_dom_shim())
            .map_err(|e| WebViewError::Script(format!("DOM shim init: {e}")))?;
        // ②C'（renderer 信任边界 ②）：库嵌入进程内路径同款 counter-plugin——非测试模式
        // 在页面脚本前删除 `__zw*` 特权 mutator 页面可见全局。本 crate 单测直调钩子
        // （pointer_lock 激活门用例），cfg(test) 保留；外部自动化宿主经
        // ZW_RENDERER_AUTOMATION=1（runner 启动自置）保留。
        if !cfg!(test) && !zero_engine::shim_test_mode_enabled() {
            sandbox
                .execute(zero_engine::counter_plugin_script())
                .map_err(|e| WebViewError::Script(format!("privilege counter-plugin init: {e}")))?;
        }
        // 刀k133（wptfyi-network referrer css-integration 簇）：CSS url() 子资源
        // 扫描车道 runner 门标——测试模式（ZW_RENDERER_AUTOMATION=1，runner 启动
        // 自置）置 shim 全局，shim 扫描臂 typeof 判门。产品面 Rust 侧
        // fetch_image_subresources 已承担 CSS 图源取回（R1794），shim 车道开启即
        // 同 URL 双取回——产品进程恒 undefined 车道休眠零行为面。页面可自置该
        // 全局自开车道＝仅自身页面多发取回，无特权面（counter-plugin 特权 mutator
        // 不可类比），接受残余。
        if zero_engine::shim_test_mode_enabled() {
            let _ = sandbox.execute("globalThis.__zwAutomationHost = true;");
        }
        // 先置位再同步：sync 失败不可触发下次调用重装 shim（重复注入重置 _nodeMap 丢失监听器）。
        self.js_shim_initialized = true;
        // viewport 真值同步（event-loop-spec ④ runner viewport 校准）：shim 常量 stub
        // 1280×800 与实际布局 viewport（config，默认 800×600）永久错位——innerWidth/innerHeight/
        // documentElement.client* 与 rootBounds 系统性偏差。安装后经 R3254 `__zw_user_resize`
        // 桥接真值（inner/outer ← config；screen 保持设备常量语义）。此时页面脚本未运行，
        // 无 resize 监听器/MQL，事件派发与 matchMedia 重评为 no-op。
        let (w, h) = (self.config.width as f64, self.config.height as f64);
        // s421：pending 视图 rect 布局 viewport 同步（引擎 handle 视图槽）——动态元素
        // pending 窗口几何与渲染管线同视口（runner 进程内路径；多进程 renderer 走
        // rect_bridge 自有视口 cell）。
        zero_engine::js_dom_bridge::set_pending_layout_viewport(self.config.width, self.config.height);
        let sync = zero_engine::script_user_resize(w, h);
        sandbox
            .execute(&sync)
            .map_err(|e| WebViewError::Script(format!("viewport sync: {e}")))?;
        // performance-api-compat M2-S1：shim 就绪后订阅 long task 观察（shim 引导的
        // 大脚本执行不产生伪 longtask——只观察其后的页面任务）。观察器仅把耗时推入
        // 共享槽（不重入沙箱）；条目在任务边界由 [`Self::drain_long_task_entries`]
        // 统一经 `__zwEmitLongtask` 发射。
        let slot: std::sync::Arc<std::sync::Mutex<Vec<f64>>> = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = std::sync::Arc::clone(&slot);
        sandbox.set_long_task_observer(Some(std::sync::Arc::new(move |elapsed_ms: f64| {
            if let Ok(mut queue) = sink.lock() {
                queue.push(elapsed_ms);
            }
        })));
        self.long_task_slot = Some(slot);
        Ok(())
    }

    /// performance-api-compat M2-S1：排空 long task 观察槽，把每个超阈值执行的耗时
    /// 经 shim `__zwEmitLongtask(durationMs)` 回注为 `PerformanceLongTaskTiming` 条目
    /// （startTime = now - duration，taskattribution 归 containerType 'window'）。
    /// 发射走 `execute_script_raw`（无 begin 钩子/重渲染，非任务边界）；页面无 shim
    /// （`typeof` 守卫）时静默跳过。调用点 = 页面任务执行的边界（execute_script /
    /// execute_script_with_dom / run_page_scripts_impl / dispatch_event 尾部）。
    fn drain_long_task_entries(&mut self) {
        let Some(slot) = &self.long_task_slot else {
            return;
        };
        let durations = match slot.lock() {
            Ok(mut queue) => std::mem::take(&mut *queue),
            Err(_) => return,
        };
        if durations.is_empty() {
            return;
        }
        let Some(sandbox) = self.js_sandbox.as_mut() else {
            return;
        };
        for duration in durations {
            let js = format!("typeof __zwEmitLongtask==='function'&&__zwEmitLongtask({duration});");
            let _ = sandbox.execute(&js);
        }
    }

    /// s256（动态 import 延迟决议）：到期挂起条目完成泵（native 通道延迟包裹面）。
    /// 执行探针头部（execute_script / execute_script_with_dom）与定时器排空点调用
    /// ——到期条目逐条 settle 并排空 `.then` 链，后续探测脚本即见完整事件序列。
    /// 仅进程内 sandbox 路径生效（external_script 多进程 js_worker 无 pending 态，
    /// 早退不动）；无延迟配置时 poll 队列恒空零成本。
    fn poll_pending_dynamic_imports(&mut self) {
        if let Some(sandbox) = self.js_sandbox.as_mut() {
            let _ = sandbox.poll_pending_dynamic_imports();
        }
    }

    /// M3 扩批 LI（2026-09-05）：排空挂起的 host 定时器回调直至队列空/超时。
    ///
    /// runner 静态提交链（execute_script 触发的 media settle → 加载序列 setTimeout 链）的
    /// 单次 20ms drain 窗口可能未及排空整链（线程 send 与 pending 计数竞态），后续媒体任务
    /// （canplaythrough 等）滞留队列——测试宿主在静态提交后调用本方法集中排空。
    /// 生产 tab_worker 路径有自己的事件循环 tick，不依赖此入口（零影响）。
    pub fn drain_pending_timers_until_idle(&mut self, timeout_ms: u64) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms);
        loop {
            self.poll_pending_dynamic_imports();
            let queued = self.pending_timer_callbacks.load(Ordering::Acquire);
            if queued == 0 {
                // 队列计数为 0 仍短等一拍，收尾竞态窗口内迟到的注册（注册→send 间隙）。
                match self.async_callback_rx.try_recv() {
                    Ok((id, result)) => {
                        if let Some(sandbox) = self.js_sandbox.as_mut() {
                            sandbox.resolve_async_callback(&id, &result);
                        }
                        // s293：同 drain_next_async_callback_if_pending——resolve 落地即
                        // 排空运行核图片补表（runner 静态提交后的集中排空入口，settle
                        // 多在此落地）。
                        if self.apply_runtime_image_syncs() > 0 {
                            self.repaint_after_runtime_image_sync();
                        }
                        continue;
                    }
                    _ => {}
                }
                return;
            }
            if std::time::Instant::now() >= deadline {
                return;
            }
            match self.async_callback_rx.recv_timeout(std::time::Duration::from_millis(5)) {
                Ok((id, result)) => {
                    if let Some(sandbox) = self.js_sandbox.as_mut() {
                        sandbox.resolve_async_callback(&id, &result);
                    }
                    // s293：同 drain_next_async_callback_if_pending——resolve 落地即排空
                    // 运行核图片补表。
                    if self.apply_runtime_image_syncs() > 0 {
                        self.repaint_after_runtime_image_sync();
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn drain_async_callbacks(&mut self) {
        {
            let Some(sandbox) = self.js_sandbox.as_mut() else {
                return;
            };
            let mut callbacks = Vec::new();
            while let Ok((id, result)) = self.async_callback_rx.try_recv() {
                callbacks.push((id, result));
            }
            for (id, result) in callbacks {
                sandbox.resolve_async_callback(&id, &result);
            }
        }
        // s293：bulk 排空后统一补表+重绘（批内 settle 在后续泵轮/timer 载荷前可见）。
        // 泵量子刀（wptfyi-network，2026-12-26）：重绘双臂按几何读旗门控
        //（[`zero_engine::js_dom_bridge::geom_read_pending`]）。本方法仅 runner 探测
        // 泵（`poll_service_worker_runtime_events`）与测试宿主触达，生产 tab_worker
        // 事件循环不依赖此入口（drain_pending_timers_until_idle 文档同口径）；reftest
        // 走 `render_to_framebuffer_*` 一次性渲染不经本路径。无几何读页面（CSP 纯
        // async 断言页）的子帧文档逐拍漂移令指纹门恒开：无门控时每拍付子文档收集
        // JS eval + 整页 repaint（实测 ~42ms/拍）＝testharness 页悬崖主汇。旗 sticky
        // 不清零——首个几何读后恢复旧行为（读几何页面零变化）。
        if self.apply_runtime_image_syncs() > 0 && zero_engine::js_dom_bridge::geom_read_pending() {
            self.repaint_after_runtime_image_sync();
        }
        if zero_engine::js_dom_bridge::geom_read_pending() {
            // iframe 导航完成通常不改父 HTML。子文档落定后须再收集并重绘。
            let _ = self.repaint_if_iframe_paint_documents_changed();
        }
    }

    fn drain_next_async_callback_if_pending(&mut self, timeout: std::time::Duration) {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            // 排水预算对每次迭代生效：回调可以 setTimeout(fn, 0) 自续（service
            // worker 轮询链每跳含宿主调用，解析耗时大于定时器线程 spawn），多条
            // 并行链的供给会让通道永无空档——仅在 `try_recv` 空档检查 deadline
            // 会让本循环在 `Ok` 分支无限消耗，execute_script 永不返回。
            if std::time::Instant::now() >= deadline {
                return;
            }
            let callback = match self.async_callback_rx.try_recv() {
                Ok(callback) => Some(callback),
                Err(mpsc::TryRecvError::Empty)
                    if self.pending_timer_callbacks.load(Ordering::Acquire) > 0
                        || self.async_navigation_fetches_in_flight.load(Ordering::Acquire) > 0 =>
                {
                    let now = std::time::Instant::now();
                    if now >= deadline {
                        None
                    } else {
                        self.async_callback_rx.recv_timeout(deadline - now).ok()
                    }
                }
                Err(mpsc::TryRecvError::Empty | mpsc::TryRecvError::Disconnected) => None,
            };
            let Some((id, result)) = callback else {
                return;
            };
            let is_interval = id.starts_with("__zwint:");
            // s293：sandbox 借用收窄到 resolve 本体——resolve 落地后需 &mut self 排空
            // 运行核图片补表（见下）。
            let Some(sandbox) = self.js_sandbox.as_mut() else {
                return;
            };
            sandbox.resolve_async_callback(&id, &result);
            // s293：settle 位图臂经 __zwImgSyncRuntimeTable 入队的补表在本回调落地后
            // 立即排空+重绘——同 execute 入口泵轮的 resolve 与其后脚本侧
            // `__zw_fire_due_timers` 的 timer 载荷（loadStep5275 等待循环 → window
            // load 断言）之间必须完成落表，断言窗才能读到真实布局几何（runner 无
            // 渲染循环，settle→load 间原本无任何渲染点）。无 pending 时一次锁判空
            // 早退，零开销。
            if self.apply_runtime_image_syncs() > 0 {
                self.repaint_after_runtime_image_sync();
            }
            if is_interval {
                return;
            }
        }
    }

    fn drain_async_navigation_callbacks_until_idle(&mut self, timeout: std::time::Duration) {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            self.drain_async_callbacks();
            if self.async_navigation_fetches_in_flight.load(Ordering::Acquire) == 0 {
                return;
            }
            let now = std::time::Instant::now();
            if now >= deadline {
                return;
            }
            let wait_for = (deadline - now).min(std::time::Duration::from_millis(10));
            let Some(sandbox) = self.js_sandbox.as_mut() else {
                return;
            };
            match self.async_callback_rx.recv_timeout(wait_for) {
                Ok((id, result)) => sandbox.resolve_async_callback(&id, &result),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// event-loop-spec M2 MO-S1：host 侧 mutation 通知排空开关（2026-09-12 ②b default-on，
    /// opt-out env `ZW_MO_HOST_TRIGGER=0`）。测试/嵌入方经此直设，避免进程级 env 竞态。
    pub fn set_mo_host_trigger(&mut self, enabled: bool) {
        self.mo_host_trigger = enabled;
    }

    /// P1b L1b（R3108）：native 写触发重渲染，闭合 R3107 caveat ①（native 写「live 且渲染」）。
    ///
    /// native 绑定直接改 live `cached_doc`（不经 `DomMutation` 队列），polyfill 增量路径
    /// （`render_with_dom_mutations`）不会感知。本方法序列化 live Document 一次，比对
    /// `cached_html`：不一致 → 全量重渲染（`repaint_cached_viewport` 重算 style+layout+paint，
    /// native mutation 可任意——属性/树/文本，无法像 polyfill 那样分类增量）+ 同步
    /// `cached_html`/`last_render`，使 native 写入可见于渲染。polyfill 路径已同步（一致）
    /// 或 native 未改 → no-op（零额外开销）。详见 `docs/specs/p1b-v8-native-bindings-rfc.md` §3.7。
    /// event-loop-spec M2：gate 扩 quickjs（双引擎 native 绑定均直改 live doc——M6 S0q 起
    /// quickjs native 写此前既无重渲染也无 MO 排空，DC-7 对等收口）。
    #[cfg(any(feature = "v8", feature = "quickjs"))]
    fn sync_render_after_native_dom(&mut self) {
        let live_html = match self.pipeline.cached_doc_shared() {
            Some(doc_rc) => {
                let doc = doc_rc.borrow();
                let root = doc.root();
                doc.outer_html(root)
            }
            None => return,
        };
        if live_html == self.cached_html {
            return;
        }
        self.refresh_iframe_paint_documents();
        if let Some(result) = self.pipeline.repaint_cached_viewport(&self.cached_css) {
            // repaint 只读不改 Document，live_html（repaint 前序列化）仍等于当前 DOM。
            self.cached_html = live_html;
            // s168c：native 写不经共享队列（无重放双计面），基座可安全就地换代。
            self.sync_dom_html_bridge();
            self.last_render = Some(self.absorb_render_result(&result));
            // R150：native 写后 repaint——刷新 gBCR 快照（布局可能已变）。
            self.refresh_layout_rect_snapshot();
        }
        // event-loop-spec M2 MO-S1：native 写检测后排空 dom 层 mutation 队列（见 drain 注释）。
        self.drain_native_mutations_to_mo();
    }

    /// event-loop-spec M2 MO-S1（方案 C hybrid，设计片
    /// `docs/goal/zero-web/p1b-mutationobserver-host-trigger-design-2026-08-10.md` §4）：
    /// dom 层 `pending_mutations` 通知端接活。native 写检测（live outerHTML ≠
    /// cached_html）后排队列，逐条经 NodeId→稳定 selector 桥
    /// （`unique_selector_for_node`，唯一性校验防 tag 歧义误投）投递 polyfill MO
    /// 共享注册表（`__zw_mo_notify_native` → `_mo_notify`，options/subtree/oldValue
    /// 语义复用）。与 polyfill Proxy-trap 路径去重：polyfill apply 路径自更
    /// cached_html，不进 `sync_render_after_native_dom` 分支（设计 §3 风险项消解）。
    /// kill-switch `ZW_MO_HOST_TRIGGER=0`（2026-09-12 ②b default-on——opt-out 门禁，
    /// 翻默认依据：kill-switch 下 A/B 零回归 + 全量 make test ON 臂绿）。重入安全：投递前已刷
    /// cached_html，`execute_script` 尾部再进 `sync_render_after_native_dom` 时
    /// live==cached 早退；MO 回调内再写 → 该轮尾部再排空（与事件派发同收敛）。
    /// 无唯一身份的 record 丢弃（设计 §7：unobserved target 不通知语义）。
    /// 开关初值 = env `ZW_MO_HOST_TRIGGER`（[`WebView::new`]）；嵌入方可经
    /// [`Self::set_mo_host_trigger`] 运行时切换。
    fn drain_native_mutations_to_mo(&mut self) {
        if !self.mo_host_trigger {
            return;
        }
        let Some(doc_rc) = self.pipeline.cached_doc_shared() else {
            return;
        };
        // 排空 + 身份解析在同一 borrow 窗口完成；投递在窗口外（execute_script 需 &mut self）。
        let drained: Vec<DrainedMutation> = {
            let mut doc = match doc_rc.try_borrow_mut() {
                Ok(d) => d,
                Err(_) => return,
            };
            doc.take_mutation_records()
                .into_iter()
                .filter_map(|r| {
                    let sel = zero_engine::js_dom_bridge::unique_selector_for_node(&doc, r.target)?;
                    let typ = match r.mutation_type {
                        zero_engine::MutationType::Attributes => "attributes",
                        zero_engine::MutationType::CharacterData => "characterData",
                        zero_engine::MutationType::ChildList => "childList",
                    };
                    // 在树节点（added/sibling/attr target）走唯一 selector；removed 节点已
                    // 脱树——query 唯一性校验必败——回落 `stable_selector_for_node` 的
                    // '#id' 形态（属性派生、不依赖树位置）；非 id 形态丢弃（tag.class/
                    // nth-child 在脱树语境无稳定语义，误配比缺失更糟）。
                    let resolve_in_tree =
                        |n: &zero_engine::NodeId| zero_engine::js_dom_bridge::unique_selector_for_node(&doc, *n);
                    let resolve_detached = |n: &zero_engine::NodeId| {
                        zero_engine::js_dom_bridge::stable_selector_for_node(&doc, *n).filter(|s| s.starts_with('#'))
                    };
                    let added = r
                        .added_nodes
                        .iter()
                        .filter_map(resolve_in_tree)
                        .collect::<Vec<_>>()
                        .join("|");
                    let removed = r
                        .removed_nodes
                        .iter()
                        .filter_map(|n| resolve_in_tree(n).or_else(|| resolve_detached(n)))
                        .collect::<Vec<_>>()
                        .join("|");
                    let prev = r.previous_sibling.and_then(|n| resolve_in_tree(&n));
                    // nextSibling 推导（dom 层 MutationRecord 无 next_sibling 字段）：childList
                    // 记录从当前树 + record 自身数据反推——prev 存在 → prev 的下一兄弟（移除后
                    // 即被移除节点的旧 next；插入后即插入点的旧 next）；prev None 且有 added →
                    // added[0] 的下一兄弟；首子移除型（prev None + removed 非空）→ 移除后的新
                    // 首子即旧 next。非 childList 恒 None（spec：attributes/characterData 无
                    // sibling 语义）。
                    let next = if r.mutation_type == zero_engine::MutationType::ChildList {
                        if let Some(p) = r.previous_sibling {
                            doc.next_sibling(p)
                        } else if let Some(first) = r.added_nodes.first() {
                            doc.next_sibling(*first)
                        } else {
                            doc.child_nodes(r.target).first().copied()
                        }
                    } else {
                        None
                    };
                    let next_sel = next.and_then(|n| resolve_in_tree(&n));
                    Some((
                        sel,
                        typ,
                        r.attribute_name.clone(),
                        r.old_value.clone(),
                        added,
                        removed,
                        prev,
                        next_sel,
                    ))
                })
                .collect()
        };
        for (sel, typ, attr, old, added, removed, prev, next) in drained {
            let js_str = |s: &str| format!("'{}'", escape_js_string(s));
            let js_opt = |v: &Option<String>| match v {
                Some(s) => js_str(s),
                None => "null".to_string(),
            };
            let script = format!(
                "if(typeof globalThis.__zw_mo_notify_native==='function')globalThis.__zw_mo_notify_native({},{},{},{},{},{},{},{});",
                js_str(&sel),
                js_str(typ),
                js_opt(&attr),
                js_opt(&old),
                js_str(&added),
                js_str(&removed),
                js_opt(&prev),
                js_opt(&next),
            );
            let _ = self.execute_script(&script);
        }
    }

    /// 执行带有 DOM API 环境的 JavaScript。
    ///
    /// 在执行用户脚本前，先注入 DOM API polyfill，
    /// 使得脚本可以使用 `document.getElementById` 等 DOM 操作。
    /// 同时自动桥接 `WebAssembly.instantiate()` 到 wasm-sandbox。
    ///
    /// # 错误
    ///
    /// 与 [`execute_script`](Self::execute_script) 相同。
    pub fn execute_script_with_dom(&mut self, script: &str) -> Result<String, WebViewError> {
        tracing::debug!("execute_script_with_dom called: {} bytes", script.len());

        let polyfill = zero_engine::generate_dom_api_polyfill();
        let full_script = format!("{polyfill}\n{script}");

        // js-dom M3 R100：**mutation 收集 + 应用**——execute 路径此前只跑脚本不应用
        // DOM 变更（`__zw_*` 回调未注册 → JS 侧写静默丢失，或回调仍指向
        // run_page_scripts 已结束的旧 Arc——变更记录进不可达队列永不应用；Vue
        // mount 后 host 侧 querySelector 全 miss 的根因）。镜像
        // `run_page_scripts_impl` 的机制：注册回调 → 执行 → 应用变更
        // （直接改活 DOM + 快照同步）。R100 共享队列：与 run_page_scripts 共用
        // `shared_mutations`（append-only，读回调天然看全量历史），apply 只取新增尾部。
        let mutations = self.shared_mutations.clone();
        let dom_html: std::sync::Arc<std::sync::Mutex<String>> =
            std::sync::Arc::new(std::sync::Mutex::new(self.cached_html.clone()));
        self.dom_html_bridge = Some(std::sync::Arc::clone(&dom_html));
        let page_url = self.page_url_wire.clone();
        // R100：惰性沙箱先行——直接调用方（未跑过 run_page_scripts 的 WebView，如
        // wasm_bridge 集成测试）此前经 execute_script→ensure_sandbox 建沙箱；本函数
        // 现在先注册回调，须先 ensure_sandbox（幂等，已有则 no-op）。
        self.ensure_sandbox()?;
        {
            let sandbox = self
                .js_sandbox
                .as_mut()
                .ok_or_else(|| WebViewError::Script("no js sandbox".to_string()))?;
            // js-dom M1 L2 R102：发布 live 查询源（pipeline cached_doc 共享句柄——查询回调
            // 无 pending structural mutations 时直读 live，消 re-parse；None 回落快照路径）。
            zero_engine::js_dom_bridge::publish_live_query_doc(self.pipeline.cached_doc_shared());
            // s143：共享队列全史注册 → 发布已应用前缀作查询视图重放起点（见桥侧
            // MUT_APPLIED_CURSOR）。
            zero_engine::js_dom_bridge::publish_mut_applied_cursor(self.applied_mutations);
            register_dom_callbacks(
                &mut **sandbox,
                &mutations,
                &dom_html,
                &page_url,
                &self.canvas_registry,
                Some(&self.layout_rect_snapshot),
            );
            // k217：scrollWidth/Height 真值面回调（shim 先探，未命中回落 client 近似）。
            Self::register_scroll_overflow_bridge(
                &self.scroll_overflow_snapshot,
                &dom_html,
                &self.handle_selector_forward,
                &mutations,
                &mut **sandbox,
            );
            // js-dom M3 R100：selector→handle 反查回调——JS 侧 query 命中后按唯一选择器
            // 反查「本元素是否是 createElement 建立的 handle 节点」，命中则包装回原
            // handle proxy（identity 统一，见 WebView.selector_handle_map 文档）。
            Self::register_identity_bridge_callback(&self.selector_handle_map, &mut **sandbox);
            Self::register_pointer_lock_state_callback(&self.pointer_lock, &mut **sandbox);
            Self::register_forward_identity_bridge_callback(&self.handle_selector_forward, &mut **sandbox);
            Self::register_evicted_reanchor_callback(
                &self.selector_handle_map,
                &self.handle_selector_forward,
                &mut **sandbox,
            );
        }

        self.poll_pending_dynamic_imports();
        self.drain_next_async_callback_if_pending(std::time::Duration::from_millis(20));
        // uievents-compat 回归修复（2026-10-19）：本路径此前缺 native 绑定安装——runner
        // 预热线改走本变体（webcrypto M6）后，warmup 先装 shim（shim 构造器定义全局
        // 胜出），页脚本路径 run_page_scripts_impl 首次 install_native_dom_bindings
        // 全量 register_ctor 覆盖 Event/MouseEvent/KeyboardEvent 全局，而 ensure_js_shim
        // 幂等不再重装 → shim 事件面（getModifierState / init* 0 参 TypeError / 派发
        // composed 字段）在生产 realm 失效（WPT event-getmodifierstate 16F +
        // keyboardevent-composed 3F + Event-subclasses-init 2F + mouse/attributes
        // composed 1F）。与 `execute_script` 和页脚本路径收敛同一「native 先装、shim
        // 后覆盖」次序；install 幂等（同代际仅刷 DOM 源），DOM 回调（含 page-url →
        // isSecureContext）先于本调用的注册序不变——webcrypto [SecureContext] 门禁
        // 语义保持。
        #[cfg(any(feature = "v8", feature = "quickjs"))]
        self.install_native_dom_bindings();
        self.ensure_js_shim()?;
        let result = {
            let sandbox = self
                .js_sandbox
                .as_mut()
                .ok_or_else(|| WebViewError::Script("no js sandbox".to_string()))?;
            sandbox
                .execute("__zw_begin_script&&__zw_begin_script();")
                .map_err(|e| WebViewError::Script(format!("{e}")))?;
            sandbox
                .execute(&full_script)
                .map_err(|e| WebViewError::Script(format!("{e}")))?
                .value
        };

        // 应用本 execute 新增的 DOM 变更（游标尾部；与 run_page_scripts_impl 同机制：
        // 活 DOM 直改 + cached_html 快照同步 + 重渲染）。
        self.apply_pending_shared_mutations()?;

        // performance-api-compat M2-S1：本 execute 即一次任务边界。
        self.drain_long_task_entries();

        // 检查是否有 WASM 桥接请求
        let bridge_result = self.process_wasm_bridge(&result)?;
        Ok(bridge_result)
    }

    /// 执行页面 `<script>`（M2：真实 DOM 桥——与 wpt-runner reftest 同机制：
    /// generate_js_dom_shim + register_dom_callbacks，DOM 操作记录为 mutation
    /// 后应用回 HTML 并重新渲染）。
    ///
    /// 注意：本方法执行的是**页面真实 DOM 桥**（mutation 应用机制），与
    /// `execute_script_with_dom`（JS 侧虚拟 DOM polyfill）不同——页面交互
    /// （事件监听器注册等）须用本方法。
    pub fn run_page_scripts(&mut self) -> Result<String, WebViewError> {
        self.run_page_scripts_impl(false)
    }

    /// 严格模式页面脚本执行——与 [`run_page_scripts`](Self::run_page_scripts) 一致，但**首个内联脚本抛异常时
    /// 返 `Err`**（非 warn+continue）。供 WPT runner 等「脚本必须无异常」语义的调用方用（闭合 web_api/js_dom
    /// 测试用例「空洞通过」——既不执行内联 JS，故 API 真损/行为错不会被发现）。
    ///
    /// M2-S4W（navigation-compat）收窄：外链脚本/模块 **fetch 失败不再 abort**（含 strict）——
    /// spec fetch-a-classic-script 失败派 script 元素 error 后页面继续；原 strict abort 使
    /// WPT 上游资产缺失（helpers.js pin/master 双 404）的用例以 declared=0 全页 Fail，
    /// 掩盖内联测试真断言。
    pub fn run_page_scripts_strict(&mut self) -> Result<String, WebViewError> {
        self.run_page_scripts_impl(true)
    }

    fn run_page_scripts_impl(&mut self, strict: bool) -> Result<String, WebViewError> {
        if self.page_scripts_initialized {
            return Ok(self.cached_html.clone());
        }
        let cached_html = self.cached_html.clone();
        // 刀k324（wptfyi-html）：投递文档源发布——head 写流会话臂的源码尾合并
        // 数据面。**装载原文优先**：cached_html 在交付前会被 mutation 快照
        // apply_mutations 的再序列化形覆盖（写流合并所需原始 token 流被毁）；
        // 抑制界同口复位（跨文档残留清零）。
        // 刀k434（wptfyi-html）：脚本投递/sidecar 提取源同切**装载原文**——
        // native 写与快照臂（`sync_render_after_native_dom`/apply_mutations）会把
        // cached_html 覆写为 live DOM 再序列化形，序列化补 `</script>` 使 SVG
        // script 未闭合面（EOF/父级 end tag/HTML breakout 闭合——DOM 同形，仅
        // 解析期哨兵可辨）在投递期再解析落 appropriate end tag 闭合＝惰性面被
        // 复活执行（unclosed-svg-script 2F 实证）。投递一次性发生于脚本执行前，
        // 装载原文是唯一保真源；CSP/positions/referrer/credentials/bases sidecar
        // 同源切，保序号对齐。无装载记录时（旧路径）回落 cached_html。
        let page_source = std::mem::take(&mut self.page_source_original);
        let delivery_html = if page_source.is_empty() {
            cached_html.clone()
        } else {
            page_source
        };
        zero_engine::js_dom_bridge::publish_page_source(&delivery_html);
        // security-hardening M2-s1：文档 CSP 装配（kill-switch `csp_enforcement`，
        // default off → 生产零变更）。装配按文档执行序派生（cached_html 纯函数），
        // 与下方逐脚本 nonce 取值同源同序（extract 家族同一枚举口径）。
        // M2-s2 FIXME 脚本车道已收口（刀cspmeta）：meta 政策「插入点」作用域按
        // before_csp_meta 旗标逐脚本豁免（script 车道；style 车道刀rpcsp-ss 同语义
        // 已收——见 gate_style_attributes）。残 FIXME：多 meta 链式作用域（meta1 后
        // meta2 前元素应只受 meta1 约束）仍近似全链（语料单 meta 形态无差异面，
        // 见 extract_first_csp_meta_end 注）。
        let (
            script_csp_info,
            script_positions,
            script_first_code_lines,
            script_before_csp_meta,
            script_ro_csp_policies,
        ) = if self.config.csp_enforcement {
            let policies = extract_meta_csp_policies(&delivery_html);
            self.security_context.set_document_csp(&policies);
            // 位置表：runner 覆盖面优先（harness 内联扭曲行号——见 config 字段注记），
            // 否则从 cached_html 自算（装配后文档即投递文档）。
            let positions = self
                .config
                .csp_script_positions
                .clone()
                .unwrap_or_else(|| extract_script_source_positions(&delivery_html));
            // k270（s336 报告位置保真）：内容首非空白字符文档行表——catch 片行号
            // 偏移基（内联脚本 V8 message 行 = trim 后内容坐标，加本表值 − 1 =
            // 文档行）。runner 覆盖面优先（原始 case 源坐标——harness 内联扭曲装配
            // 后文档行号，同 positions 口径），否则从 cached_html 自算。
            let first_code_lines = self
                .config
                .csp_script_first_code_lines
                .clone()
                .unwrap_or_else(|| extract_script_first_code_lines(&delivery_html));
            (
                extract_script_csp_info(&delivery_html),
                positions,
                first_code_lines,
                // 刀cspmeta：meta 插入点作用域旗标（序号对齐 script_csp_info——同
                // 一 delivery_html 同一解析器同一文档序）。政策装配唯一喂源是上方
                // extract_meta_csp_policies（header 面缺席），meta 缺席 = 空 vec =
                // 恒不豁免，无越界豁免面。
                extract_script_before_csp_meta_flags(&delivery_html),
                // 刀rpscr：RO meta 政策快照（同 delivery_html 同解析器——runner
                // sidecar 头转注入与页内 meta 双面；enforce 提取器只认
                // content-security-policy 键，RO 独立通道不混并）。空 vec = 无
                // RO 政策 = 静态门 RO 臂短路零开销。位置语义同 enforce 旗标表
                //（RO meta 与 enforce meta 同位注入的 sidecar 形恰等价；页内
                // RO-only 形共享首个 enforce-meta 插入点近似，多 meta 链式作用域
                // FIXME 同源）。
                extract_meta_csp_report_only_policies(&delivery_html),
            )
        } else {
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new())
        };
        // 刀mpre：modulepreload 信任面快照（HTML link-type-modulepreload → module
        // map）。同 delivery_html 同解析器提取（与 script_csp_info 同口径）；仅
        // strict-dynamic 消费（dispatch 面放行形），非 strict-dynamic 政策零扰动。
        // https://html.spec.whatwg.org/multipage/links.html#link-type-modulepreload
        let modulepreload_urls = if self.config.csp_enforcement {
            extract_modulepreload_urls(&delivery_html)
        } else {
            Vec::new()
        };
        // s268（html-semantics）：script 元素级 referrerpolicy（module 静态 import 图
        // 的取回 Referer 策略通道——fetcher 契约无策略形参，s124 `__zw_lp` 同法以内部
        // 标记查询参数穿入）。与 CSP info 同为序号对齐 sidecar（全 script 元素文档序
        // ），无条件提取（referrer 族页面无 CSP 配置）。
        let script_referrer_policies = extract_script_referrer_policies(&delivery_html);
        // s338（html-semantics）：script 元素级 credentials mode（`crossorigin` 属性——
        // 内联模块元素动态 import() 的取回 credentials；序号对齐 sidecar 同上两表）。
        // 无条件提取（credentials 族页面无 CSP/referrer 配置）。
        let script_credentials = extract_script_credentials(&delivery_html);
        // 刀k576b：script 元素 `crossorigin` **在场**布尔（classic 外链脚本基 URL 消毒
        // 判据——credentials 表只区分 use-credentials，anonymous/空值与缺失同 None，
        // classic no-cors 车道判定需在场性）。序号对齐 sidecar 同上表，无条件提取。
        let script_crossorigin_any = extract_script_crossorigin_any(&delivery_html);
        let csp_active = self.config.csp_enforcement && self.security_context.has_document_csp();
        // security-hardening M2-s6：eval 门禁快照（v8 crate 无 codegen 写入面——shim 层
        // eval/Function 包装抛 EvalError + violation 入 connect 共享队列）。
        let eval_blocked_snapshot = self
            .config
            .csp_enforcement
            .then(|| self.security_context.eval_violation())
            .flatten();
        let (scripts, blocking_count) = {
            // s342：解析器插入调度序——deferred（外链/内联 `defer` classic、无 `async`
            // module）整体移 batch 尾按文档序执行（spec 文档解析完后执行的 deferred
            // 列表——module 脚本隐式 defer 语义；charset-01 实证外链 module 在引擎
            // batch 内阻塞串行执行，挪位即改执行序，parse 位只留会打乱与内联 module
            // 的文档序交错）。async module 保持 Blocking 槽（s343 面）。稳定分桶保各组
            // 内文档序；script_index 原样透传（CSP/referrer/credentials sidecar 表按
            // 序号取，与执行序解耦）。取回发起随执行位后移为已知偏差（spec prepare 时
            // 取回即发起，A/B 无案面依赖）。
            // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
            let mut blocking: Vec<_> = Vec::new();
            let mut deferred: Vec<_> = Vec::new();
            for (script, idx, sched) in extract_page_scripts_sched(&delivery_html) {
                if matches!(sched, zero_engine::pipeline::ScriptSched::Deferred) {
                    deferred.push((script, idx));
                } else {
                    blocking.push((script, idx));
                }
            }
            // s365（html-semantics M2 切片 365）：交付水位线分界——deferred 相位（the-end，
            // 全文档已解析）与阻塞交付窗（spec tokenizer 停在阻塞脚本 end tag）的边界。
            // 循环头据此判相位：阻塞段逐脚本前推 `__zwParseCeiling`（shim script 枚举
            // 交付门，052 面），进入 deferred 尾与循环毕清 -1（全文档可见）。
            // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
            let blocking_count = blocking.len();
            blocking.extend(deferred);
            (blocking, blocking_count)
        };
        // s90（string-compilation base URL 面）：每脚本 parse 时刻的文档基 URL 捕获
        // 表（DOM 文档序，与 script_index 同序号空间；纯函数于原文，动态 `<base>`
        // 变更天然不回溯）。外链脚本不经此表（referrer 用自身 src，见循环内）。
        let script_bases = zero_engine::script_effective_base_urls(
            &delivery_html,
            self.current_url.as_deref().unwrap_or("about:blank"),
        );
        // M2-s2：无脚页面若仍有被 CSP 阻止的 img 待派发 error，不早退（下方派发点
        // 需 sandbox/shim 就绪；有脚页面照常走全量装配）。
        if scripts.is_empty() && !(self.config.csp_enforcement && !self.pending_csp_img_blocks.is_empty()) {
            self.page_scripts_initialized = true;
            return Ok(delivery_html.clone());
        }
        self.ensure_sandbox()?;
        // P1b L1b（R3108）：原生 DOM 绑定安装抽到 `install_native_dom_bindings`（与
        // `execute_script` 路径共用；每次刷新 live Document 源）。须在下方 `sandbox` 长
        // 借用前调用（helper 内部短暂借 js_sandbox 后释放）。kill-switch 默认关 → 零回归。
        // js-dom M6 S0q：quickjs feature 下走 QuickJS 原生绑定（quickjs_dom_bindings）。
        #[cfg(any(feature = "v8", feature = "quickjs"))]
        self.install_native_dom_bindings();
        let sandbox = self
            .js_sandbox
            .as_mut()
            .ok_or_else(|| WebViewError::Script("no js sandbox".to_string()))?;

        // R5182-D1：进程内路径无 reset_context（js_sandbox 持久、load_html 不触沙箱），
        // 文档脚本阶段起点显式复位模块缓存——跨文档导航后同 URL 模块须在新文档重新求值
        //（不复位则零次求值：模块级初始化/事件绑定静默缺失）。与 renderer ResetDocumentState
        // 臂的 sandbox.reset_context、tab 路径 script_phase_begin 构成三宿主一致的每文档复位面。
        // best-effort：复位失败仅告警不中止脚本阶段（与相邻 SW commit 臂同策略）。spec：
        // https://html.spec.whatwg.org/multipage/browsing-the-web.html#navigate
        if let Err(error) = sandbox.execute(zero_script_sandbox::MODULE_CACHE_RESET_SCRIPT) {
            tracing::warn!("module cache reset at page script phase begin: {error}");
        }

        // R100：共享 append-only 队列（读回调全量历史语义，apply 取游标尾部）+
        // identity 反查回调。
        let mutations = self.shared_mutations.clone();
        let dom_html: std::sync::Arc<std::sync::Mutex<String>> =
            std::sync::Arc::new(std::sync::Mutex::new(cached_html.clone()));
        self.dom_html_bridge = Some(std::sync::Arc::clone(&dom_html));
        let page_url = self.page_url_wire.clone();
        // js-dom M1 L2 R102：发布 live 查询源（pipeline cached_doc 共享句柄——查询回调
        // 无 pending structural mutations 时直读 live，消 re-parse；None 回落快照路径）。
        zero_engine::js_dom_bridge::publish_live_query_doc(self.pipeline.cached_doc_shared());
        // s143：共享队列全史注册 → 发布已应用前缀作查询视图重放起点（见桥侧
        // MUT_APPLIED_CURSOR）。
        zero_engine::js_dom_bridge::publish_mut_applied_cursor(self.applied_mutations);
        register_dom_callbacks(
            &mut **sandbox,
            &mutations,
            &dom_html,
            &page_url,
            &self.canvas_registry,
            Some(&self.layout_rect_snapshot),
        );
        // k217：scrollWidth/Height 真值面回调（shim 先探，未命中回落 client 近似）。
        Self::register_scroll_overflow_bridge(
            &self.scroll_overflow_snapshot,
            &dom_html,
            &self.handle_selector_forward,
            &mutations,
            &mut **sandbox,
        );
        Self::register_identity_bridge_callback(&self.selector_handle_map, &mut **sandbox);
        Self::register_pointer_lock_state_callback(&self.pointer_lock, &mut **sandbox);
        Self::register_forward_identity_bridge_callback(&self.handle_selector_forward, &mut **sandbox);
        Self::register_evicted_reanchor_callback(
            &self.selector_handle_map,
            &self.handle_selector_forward,
            &mut **sandbox,
        );

        // 原生 DOM 绑定已在 ensure_sandbox 后经 `install_native_dom_bindings` 安装（见上）。

        // R34xx：__zw_get_image_wire —— shim drawImage/createPattern img 元素源（G5）：
        // 按 src 查 image_cache 快照 → 编码 canvas ImageData wire（"w:h;r,g,b,a,..."）。
        let image_data_snapshot = self.image_cache.snapshot_entries();
        let page_url_wire = page_url.clone();
        // R56h：运行时 img（`new Image().src`）——快照 miss 时现场抓取 + 解码
        //（2d.drawImage.svg / zerosource.image 的 loadImage 运行时加载；fetch 经
        // 同一 fetch_handler——wpt-data 本地映射，无网络）。
        let fetch_handler_for_wire = self.fetch_handler.clone();
        sandbox.register_callback(
            "__zw_get_image_wire",
            Box::new(move |args| {
                let src = args.first().map(String::as_str).unwrap_or("");
                if src.is_empty() {
                    return String::new();
                }
                // s248：data: URL 图像源（security.dataURI）——data URI 处理器语义
                //（fetch §data-url-processor）现场解码为字节再交图像解码；键表/抓取
                // 清单均无 data: 形态条目，快照路径不适用。绘制侧不污染由 shim
                // `_zwCanvasSrcCrossOrigin` 的 data:/blob: 豁免承接。
                if src.starts_with("data:") {
                    let bytes = match zero_render_foundation::image_cache::decode_data_uri_bytes(src) {
                        Ok(bytes) => bytes,
                        Err(_) => return String::new(),
                    };
                    let img = match zero_render_foundation::image_cache::decode_image_bytes(&bytes) {
                        Ok(img) => img,
                        Err(_) => return String::new(),
                    };
                    return encode_image_wire(&img);
                }
                let base = page_url_wire.lock().unwrap();
                let abs = zero_engine::resolve_document_url(&base, src);
                let key = zero_engine::image_resource_key(&abs, None);
                let img = match image_data_snapshot.get(&key) {
                    Some(img) => img.clone(),
                    None => {
                        // R56h：运行时图片快照 miss → fetch handler 现场抓取 + 解码。
                        drop(base);
                        let fetched = fetch_handler_for_wire.as_ref().and_then(|handler| {
                            // s248：跟随 3xx 重定向（canvas security `.redirect` 族——
                            // 同源 redirect.py 302 → 跨源终跳；shim settle fetch 自行
                            // 跟随，本 host 直连路径缺重定向语义 → 终图 0 字节解不出）。
                            // 上限 4 跳（HTTP-redirect fetch 上限 20 的直连面收窄——
                            // 语料重定向链单跳）。location 相对值按请求 URL 解析。
                            let mut current = abs.clone();
                            for _hop in 0..4 {
                                let req = zero_engine::fetch_bridge::FetchRequest {
                                    method: "GET".into(),
                                    url: current.clone(),
                                    headers: Vec::new(),
                                    body: None,
                                    body_bytes: None,
                                    credentials: None,
                                    mode: None,
                                    redirect: None,
                                    cache: None,
                                    js_lane: false,
                                };
                                let resp = match handler(&req).ok() {
                                    Some(resp) => resp,
                                    None => return None,
                                };
                                if !(300..400).contains(&resp.status) {
                                    return Some(resp);
                                }
                                let loc = resp
                                    .headers
                                    .iter()
                                    .find(|(n, _)| n.eq_ignore_ascii_case("location"))
                                    .map(|(_, v)| v.clone())
                                    .unwrap_or_default();
                                if loc.is_empty() {
                                    return Some(resp);
                                }
                                current = if loc.starts_with("http://") || loc.starts_with("https://") {
                                    loc
                                } else {
                                    let base_wire = page_url_wire.lock().unwrap();
                                    zero_engine::resolve_document_url(&base_wire, &loc)
                                };
                            }
                            None
                        });
                        match fetched.and_then(|resp| resp.body_bytes) {
                            Some(bytes) => match zero_render_foundation::image_cache::decode_image_bytes(&bytes) {
                                Ok(img) => img,
                                Err(_) => return String::new(),
                            },
                            None => return String::new(),
                        }
                    }
                };
                encode_image_wire(&img)
            }),
        );
        // R34xx：__zw_get_image_size —— shim img naturalWidth/naturalHeight 查询（G5）。
        // 图片尺寸由 fetch_image_subresources（load_html 时）填入 cached_image_sizes；
        // 注册时 clone 快照（脚本执行在 load_html 后）。
        let image_sizes_snapshot = self.cached_image_sizes.clone();
        let page_url_sizes = page_url.clone();
        sandbox.register_callback(
            "__zw_get_image_size",
            Box::new(move |args| {
                let src = args.first().map(String::as_str).unwrap_or("");
                if src.is_empty() {
                    return String::new();
                }
                let base = page_url_sizes.lock().unwrap();
                let abs = zero_engine::resolve_document_url(&base, src);
                let key = zero_engine::image_resource_key(&abs, None);
                match image_sizes_snapshot.get(&key) {
                    Some((w, h)) => format!("{w},{h}"),
                    None => String::new(),
                }
            }),
        );
        // s292（html-semantics M2）：__zwImgHasIntrinsicSignal —— shim img width/height
        // IDL 渲染维臂的布局信号门。运行时创建/换源的 img（script 注入、srcset 换源）
        // 不在 load 期 fetch_image_subresources 清单里，cached_* 布局表无该资源键——
        // 此时布局盒走无信号 auto 回落（CB − margin 拉伸），真实渲染维与 corpus 期望
        // （固有维/default object size）背离，IDL 读几何会把该布局缺口泄进断言面
        // （naturalWidth 族 srcset 克隆 62 P→F 勘根 2026-11-05，s292 replica 探针；
        // 表缺口 s293 运行时表同步收口）。门 = 三表任一含该键（快照口径同
        // __zw_get_image_size）+ s293 补表容器（`runtime_img_sync_applied`——快照冻结，
        // 运行时 cached_* 插入对闭包不可见，补表增量按同键并列查询）：命中 → 布局按
        // 真实固有信号 sizing，几何臂可信；未命中 / 契约沙箱未注册 → shim 侧回落
        // naturalDim 近似（旧行为）。
        let img_signal_sizes = self.cached_image_sizes.clone();
        let img_signal_ratios = self.cached_image_ratios.clone();
        let img_signal_no_ratio = self.cached_image_no_ratio.clone();
        let img_signal_runtime = std::sync::Arc::clone(&self.runtime_img_sync_applied);
        let page_url_img_signal = page_url.clone();
        sandbox.register_callback(
            "__zwImgHasIntrinsicSignal",
            Box::new(move |args| {
                let src = args.first().map(String::as_str).unwrap_or("");
                if src.is_empty() {
                    return "0".to_string();
                }
                let base = page_url_img_signal.lock().unwrap();
                let abs = zero_engine::resolve_document_url(&base, src);
                let key = zero_engine::image_resource_key(&abs, None);
                let runtime = img_signal_runtime.lock().unwrap();
                let hit = img_signal_sizes.contains_key(&key)
                    || img_signal_ratios.contains_key(&key)
                    || img_signal_no_ratio.contains_key(&key)
                    || runtime.sizes.contains_key(&key)
                    || runtime.ratios.contains_key(&key)
                    || runtime.no_ratio.contains_key(&key);
                if hit { "1".to_string() } else { "0".to_string() }
            }),
        );
        // s293（html-semantics M2）：__zwImgSyncRuntimeTable —— shim 运行核位图 settle 臂
        // 把选中源 URL 入待补队列。load 期清单来自 extract_img_srcs（静态 HTML 源解析 +
        // R5275 模板 walk），运行时创建/换源的 img 不在其中——cached_* 布局三表无键：
        // 布局零盒 + 信号门关（探针 zz-s293-probe 全时点 gBCR=0x0，IDL 回落 naturalDim）。
        // 仅入队（Arc<Mutex> 回调闭包持克隆；&mut 排空/解码/分类在
        // [`Self::apply_runtime_image_syncs`]——异步回调泵轮钩子）。256 上限丢旧：
        // runner 泵轮逐 resolve 排空永不触顶；无泵消费的环境封顶防滞留增长。
        let runtime_img_pending = std::sync::Arc::clone(&self.runtime_img_sync_pending);
        sandbox.register_callback(
            "__zwImgSyncRuntimeTable",
            Box::new(move |args| {
                if let Some(src) = args.first().filter(|s| !s.is_empty()) {
                    let mut queue = runtime_img_pending.lock().unwrap();
                    queue.push(src.clone());
                    if queue.len() > 256 {
                        let excess = queue.len() - 256;
                        queue.drain(0..excess);
                    }
                }
                String::new()
            }),
        );

        // t8k：WebSocket——config.ws_host_factory 注入时注册 WsBridge（__zw_ws_connect/
        // send/close/next 回调族）+ 宿主（默认 default_net_ws_host）。事件经 webview
        // 异步回调通路（async_callback_tx → 泵循环 resolve_async_callback——timer 同款）；
        // None → 不注册（shim 宿主缺失优雅降级：异步 error+close(1006)，不 ReferenceError）。
        // CSP enforcement on 时宿主外套 connect-src 门（CspGateWsHost）；off → 零变更。
        if let Some(factory) = &self.config.ws_host_factory {
            let ws_resolver = zero_engine::AsyncResolver::new({
                let tx = self.async_callback_tx.clone();
                move |id: &str, result: &str| {
                    let _ = tx.send((id.to_string(), result.to_string()));
                }
            });
            let ws_bridge = zero_engine::WsBridge::new(ws_resolver);
            let inner = factory(ws_bridge.emitter());
            let host: std::sync::Arc<dyn zero_engine::ws_bridge::WsHost> =
                match self.config.csp_enforcement.then(|| self.security_context.clone()) {
                    Some(ctx) => std::sync::Arc::new(CspGateWsHost {
                        inner,
                        emitter: ws_bridge.emitter(),
                        ctx,
                        page_url: std::sync::Arc::clone(&self.page_url_wire),
                        violations: std::sync::Arc::clone(&self.pending_csp_connect_violations),
                    }),
                    None => inner,
                };
            ws_bridge.set_host(host);
            ws_bridge.register(sandbox.as_mut());
        }

        // R34xx：__zw_fetch（同步契约）——headless/testharness 宿主经 config.fetch_handler 提供
        // 本地资源（wpt-data 文件映射：/images/*、/fonts/* 等）。None → 不注册（shim typeof-check
        // 落 ok:false stub；浏览器路径由 app 层 FetchBridge 注册异步 __zw_fetch，互斥不重叠）。
        // 回调同步执行 handler 并直接返 fetch_bridge wire（shim R34xx 支持同步返回）。
        // security-hardening M2-s8：运行时 img src-set 检查点快照（`__zwCspImgCheck`
        // 原生回调：resolve abs → check_image → 阻止 → violation 入共享队列
        // [targetSelector 元素站——shim 侧传元素 __zwSelector] + '1'；shim 侧跳过
        // 加载并派 error）。快照随文档代际更新（同 connect 检查快照口径）。
        let img_csp_ctx = self.config.csp_enforcement.then(|| self.security_context.clone());
        let img_page_url = std::sync::Arc::clone(&self.page_url_wire);
        let img_violations = std::sync::Arc::clone(&self.pending_csp_connect_violations);
        // 刀rpvpos：SPV 位置换算基回调——shim `__zwSpvPosPack` 捕获窗同步读
        // `__zwSpvLineBase`（交付循环按当前 inline 脚本置位，见字段注）。
        let spv_line_base = std::sync::Arc::clone(&self.csp_lane_line_base);
        sandbox.register_callback(
            "__zwSpvLineBase",
            Box::new(move |_args: &[String]| -> String {
                spv_line_base.load(std::sync::atomic::Ordering::Relaxed).to_string()
            }),
        );
        sandbox.register_callback(
            "__zwCspImgCheck",
            Box::new(move |args: &[String]| -> String {
                let Some(ctx) = img_csp_ctx.as_ref() else {
                    return "0".to_string();
                };
                let src = args.first().cloned().unwrap_or_default();
                if src.is_empty() {
                    return "0".to_string();
                }
                // 刀rpvpos：位置包第 3 参 `file\u001fL\u001fC`（shim 捕获窗已按
                // lane base 换算 doc 行列 / 外链帧文件坐标定形；file 空 = 内联页
                // 脚本——sourceFile 缺省回落 documentURI）。selector 第 2 参空串
                //（IDL setter 臂占位）过滤回 None = document 站，原形不变。
                // statusCode 200：语料锚定近似——blocked 元素取报脸面无真响应
                //（spec create-violation-for-global 的 response 槽，runner 恒 200
                // 服役形）；FIXME: 真实响应状态随 fetch 管线接入。
                let mut v_line = 0u32;
                let mut v_column = 0u32;
                let mut v_source: Option<String> = None;
                if let Some(pack) = args.get(2)
                    && !pack.is_empty()
                {
                    let mut fields = pack.split('\u{1f}');
                    let file = fields.next().unwrap_or("");
                    if let (Some(l), Some(c)) = (
                        fields.next().and_then(|x| x.parse::<u32>().ok()),
                        fields.next().and_then(|x| x.parse::<u32>().ok()),
                    ) {
                        v_line = l;
                        v_column = c;
                        if !file.is_empty() {
                            v_source = Some(file.to_string());
                        }
                    }
                }
                let selector = args.get(1).filter(|s| !s.is_empty()).cloned();
                let page = img_page_url.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let abs = zero_engine::resolve_document_url(&page, &src);
                match ctx.check_image(&abs) {
                    Some(violation) => {
                        // 刀rpvpos：blockedURI 保留原始绝对形——resolve/URL 归一化剥
                        // 显式默认端口（语料 cross-origin 面模板写死 :443，断言按请求
                        // URL 原始序列化形）；src 已带 scheme → 原样上报，相对形维持
                        // 解析后 abs。
                        // 刀xo-imgrd（wptfyi-network img-src-redirect 簇）：第 4 参
                        // report override——重定向 hop 重查臂（shim part03 响应链）以
                        // 终跳 URL 判定、violation blockedURI 取原始 request URL
                        //（CSP3 create-violation-for-global 的 request 槽；语料断言
                        // blockedURI === 原始 redirect.py 全形，Chromium 同口径）。
                        // 缺省维持 raw 保留臂语义（既有调用面零变化）。
                        //   https://www.w3.org/TR/CSP3/#create-violation-for-global
                        let report_override = args.get(3).filter(|s| !s.is_empty()).cloned();
                        let blocked_for_event = match report_override {
                            Some(report) => report,
                            None => {
                                if src.contains("://") {
                                    src.clone()
                                } else {
                                    violation.blocked_uri.clone()
                                }
                            }
                        };
                        if let Ok(mut queue) = img_violations.lock() {
                            queue.push(PendingCspStyleViolation {
                                effective_directive: violation.effective_directive,
                                blocked_uri: blocked_for_event,
                                original_policy: violation.original_policy,
                                target_tag: String::new(),
                                target_ordinal: usize::MAX,
                                target_selector: selector,
                                target_handle: None,
                                link_error: None,
                                style_error: false,
                                line: v_line,
                                column: v_column,
                                source_file: v_source,
                                status_code: 200,
                                sample: None,
                            });
                        }
                        "1".to_string()
                    }
                    None => "0".to_string(),
                }
            }),
        );
        // 刀xo-pageshow（wptfyi-network）：帧自有 meta 政策 img 检查点快照
        //（`__zwCspImgCheckMeta` 原生回调：第二参＝shim 扫描的现行帧 meta 政策串
        //（\u{1e} join，同 `__zwCspFrameSrcCheck` 形）→ check_image_with_meta_policies
        // 并集判，阻止返 '1\u{1f}dir\u{1f}policy\u{1f}blockedURI' / 放行 '0'——
        // blob/data/srcdoc 帧 settle 臂专用；violation 事件面由 shim 消费 packed
        // 真值帧站派发（刀xo-metaspv，同 media/frame 门 packed 契约形）。
        // https://www.w3.org/TR/CSP3/#meta-element
        let img_meta_csp_ctx = self.config.csp_enforcement.then(|| self.security_context.clone());
        let img_meta_page_url = std::sync::Arc::clone(&self.page_url_wire);
        sandbox.register_callback(
            "__zwCspImgCheckMeta",
            Box::new(move |args: &[String]| -> String {
                let Some(ctx) = img_meta_csp_ctx.as_ref() else {
                    return "0".to_string();
                };
                let src = args.first().cloned().unwrap_or_default();
                if src.is_empty() {
                    return "0".to_string();
                }
                let meta_policies: Vec<String> = args
                    .get(1)
                    .map(|packed| {
                        packed
                            .split('\u{1e}')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                // 刀jspoltgt：第 3 参 '1'＝自有容器帧（网络交付/js: 完成值保留
                // target 容器）——跳过宿主 `enforced_csp` 前置判，仅并集判 shim
                // 传入 meta/槽政策（CSP3 策略容器：顶页政策不外溢自有容器帧）。
                let own_only = args.get(2).is_some_and(|value| value == "1");
                let page = img_meta_page_url.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let abs = zero_engine::resolve_document_url(&page, &src);
                match ctx.check_image_with_meta_policies(&abs, &meta_policies, own_only) {
                    Some(violation) => format!(
                        "1\u{1f}{}\u{1f}{}\u{1f}{}",
                        violation.effective_directive, violation.original_policy, violation.blocked_uri
                    ),
                    None => "0".to_string(),
                }
            }),
        );
        // 刀xo-objspv（wptfyi-network object-src blocked 簇）：主窗静态 object/embed
        // object-src 检查点快照（shim part04 settle 扫描臂调用——解析产料直入树无
        // 元素工厂检查点，img settle 扫描同点搭挂）。第 1 参＝元素 data/src 属性
        // raw（空串＝无 url 形），第 2 参＝shim 扫描的现行 meta 政策串（\u{1e}
        // join，同 `__zwCspImgCheckMeta` 形）。阻断返
        // '1\u{1f}dir\u{1f}policy\u{1f}blockedURI' / 放行 '0'——violation 事件面
        // 由 shim 消费 packed 经 `_zwFrameSrcDispatchViolation` 文档站
        // setTimeout(0) FIFO 派发（frame-src 门同契约形）。空 url 形走
        // `check_object_empty_url_with_meta_policies`（Chromium 形——空 url 只被
        // 全拦形源列表拦，blockedURI 空串）；非空 url 先按 CSP3
        // should-request-be-blocked 的 about: 空白页豁免放行
        //（child-src/frame-src allowed-by-default 姊妹页 meta `object-src 'none'`
        // + `data="about:blank"` 断言零 SPV），再走
        // `check_object_with_meta_policies`（blockedURI＝resolve 后绝对形——svg
        // foreignObject 页按 {{location}} 模板断言绝对串）。
        // https://www.w3.org/TR/CSP3/#should-request-be-blocked
        let obj_csp_ctx = self.config.csp_enforcement.then(|| self.security_context.clone());
        let obj_page_url = std::sync::Arc::clone(&self.page_url_wire);
        sandbox.register_callback(
            "__zwCspObjectAllowed",
            Box::new(move |args: &[String]| -> String {
                let Some(ctx) = obj_csp_ctx.as_ref() else {
                    return "0".to_string();
                };
                let raw = args.first().cloned().unwrap_or_default();
                let meta_policies: Vec<String> = args
                    .get(1)
                    .map(|packed| {
                        packed
                            .split('\u{1e}')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                if raw.is_empty() {
                    return match ctx.check_object_empty_url_with_meta_policies(&meta_policies) {
                        Some(violation) => format!(
                            "1\u{1f}{}\u{1f}{}\u{1f}",
                            violation.effective_directive, violation.original_policy
                        ),
                        None => "0".to_string(),
                    };
                }
                let page = obj_page_url.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let abs = zero_engine::resolve_document_url(&page, &raw);
                if abs == "about:blank" || abs == "about:srcdoc" {
                    return "0".to_string();
                }
                match ctx.check_object_with_meta_policies(&abs, &meta_policies) {
                    Some(violation) => format!(
                        "1\u{1f}{}\u{1f}{}\u{1f}{}",
                        violation.effective_directive, violation.original_policy, violation.blocked_uri
                    ),
                    None => "0".to_string(),
                }
            }),
        );
        // 刀uir-imgro（wptfyi-network img-src-redirect-upgrade-reporting 簇）：img
        // report-only 检查点（`__zwCspImgCheckReportOnly` 原生回调：RO meta 政策对
        // img 请求 URL 同构判定但不阻止装载——violation 由 shim 以
        // disposition='report' 派发，同 `__zwCspFrameSrcCheckReportOnly` 契约形）。
        // 契约 '1\u{1f}dir\u{1f}policy\u{1f}blockedURI' / '0'，第二参＝RO meta 串
        //（\u001e join），第 3 参＝位置包（file\u001fL\u001fC，初检臂捕窗），第 4 参
        //＝report override——重定向 hop 臂以**升级前** hop URL 判定（UIR 升级臂在
        // fetch wrapper hop 循环后置）、violation blockedURI 取原始 request URL
        //（CSP3 create-violation-for-global 的 request 槽；语料
        // img-src-redirect-upgrade-reporting 断言原始 redirect.py 全形，Chromium
        // 同口径）。缺省＝raw 保留臂语义（同 `__zwCspImgCheck` 刀rpvpos 注）。
        // https://www.w3.org/TR/CSP3/#report-only
        let img_ro_csp_ctx = self.config.csp_enforcement.then(|| self.security_context.clone());
        let img_ro_page_url = std::sync::Arc::clone(&self.page_url_wire);
        sandbox.register_callback(
            "__zwCspImgCheckReportOnly",
            Box::new(move |args: &[String]| -> String {
                let Some(ctx) = img_ro_csp_ctx.as_ref() else {
                    return "0".to_string();
                };
                let src = args.first().cloned().unwrap_or_default();
                if src.is_empty() {
                    return "0".to_string();
                }
                let ro_policies: Vec<String> = args
                    .get(1)
                    .map(|packed| {
                        packed
                            .split('\u{1e}')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let page = img_ro_page_url.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let abs = zero_engine::resolve_document_url(&page, &src);
                match ctx.check_image_report_only_with_meta_policies(&abs, &ro_policies) {
                    Some(violation) => {
                        let report_override = args.get(3).filter(|s| !s.is_empty()).cloned();
                        let blocked_for_event = match report_override {
                            Some(report) => report,
                            None => {
                                if src.contains("://") {
                                    src.clone()
                                } else {
                                    violation.blocked_uri.clone()
                                }
                            }
                        };
                        format!(
                            "1\u{1f}{}\u{1f}{}\u{1f}{}",
                            violation.effective_directive, violation.original_policy, blocked_for_event
                        )
                    }
                    None => "0".to_string(),
                }
            }),
        );
        // 刀rpcsp-media：media-src 检查点快照（`__zwCspMediaCheck` 原生回调：resolve
        // abs → check_media → 阻止返 '1\u{1f}dir\u{1f}policy\u{1f}blockedURI'，放行
        // '0'——shim 媒体装载车道即时派 violation + error settle，runner 静态车道同查
        // 后 commit 'error'。快照随文档代际更新（同 img/connect 检查快照口径）。
        let media_csp_ctx = self.config.csp_enforcement.then(|| self.security_context.clone());
        let media_page_url = std::sync::Arc::clone(&self.page_url_wire);
        sandbox.register_callback(
            "__zwCspMediaCheck",
            Box::new(move |args: &[String]| -> String {
                let Some(ctx) = media_csp_ctx.as_ref() else {
                    return "0".to_string();
                };
                let src = args.first().cloned().unwrap_or_default();
                if src.is_empty() {
                    return "0".to_string();
                }
                let page = media_page_url.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let abs = zero_engine::resolve_document_url(&page, &src);
                match ctx.check_media(&abs) {
                    Some(violation) => format!(
                        "1\u{1f}{}\u{1f}{}\u{1f}{}",
                        violation.effective_directive, violation.original_policy, violation.blocked_uri
                    ),
                    None => "0".to_string(),
                }
            }),
        );
        // 刀fscheck（wptfyi-network）：frame-src 导航检查点快照（`__zwCspFrameSrcCheck`
        // 原生回调：resolve abs → check_frame → 阻止返 '1\u{1f}<directive>\u{1f}
        // <policy>\u{1f}<blockedURI>'（media 门同契约），放行 '0'——shim
        // `_zwLoadIframeEntry` 检查臂即时派 violation + 帧保持既有文档不派 load
        //（此前零检查点＝frame-src 指令完全不执法，语料 frame-src-blocked-path-matching
        // 三案根因）。快照随文档代际更新（同 media/connect 检查快照口径）。
        // https://www.w3.org/TR/CSP3/#directive-frame-src
        let frame_csp_check_ctx = self.config.csp_enforcement.then(|| self.security_context.clone());
        let frame_csp_check_page_url = std::sync::Arc::clone(&self.page_url_wire);
        sandbox.register_callback(
            "__zwCspFrameSrcCheck",
            Box::new(move |args: &[String]| -> String {
                let Some(ctx) = frame_csp_check_ctx.as_ref() else {
                    return "0".to_string();
                };
                let src = args.first().cloned().unwrap_or_default();
                if src.is_empty() {
                    return "0".to_string();
                }
                // 刀fscheck：第二参＝shim 扫描的现行 meta 政策串（\u001e join——
                // 动态插入 head 的 CSP meta 在交付时 enforced_csp 快照外，并入
                // check_frame_with_meta_policies 并集判）。
                let meta_policies: Vec<String> = args
                    .get(1)
                    .map(|packed| {
                        packed
                            .split('\u{1e}')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let page = frame_csp_check_page_url
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                let abs = zero_engine::resolve_document_url(&page, &src);
                match ctx.check_frame_with_meta_policies(&abs, &meta_policies) {
                    Some(violation) => format!(
                        "1\u{1f}{}\u{1f}{}\u{1f}{}",
                        violation.effective_directive, violation.original_policy, violation.blocked_uri
                    ),
                    None => "0".to_string(),
                }
            }),
        );
        // 刀fsredirect（wptfyi-network）：frame-src report-only 检查点快照
        //（`__zwCspFrameSrcCheckReportOnly` 原生回调：RO meta 政策对导航 URL 同构
        // 判定但不阻止装载——violation 由 shim 以 disposition='report' 派发；
        // frame-src-redirect.html 语料案 1/2 判据面：RO 政策 frame-src http://foo.test
        // 对首跳与重定向终跳各派一 violation，页 waitForViolation 判
        // originalPolicy + blockedURI origin）。契约同 `__zwCspFrameSrcCheck`
        //（'1\u{1f}dir\u{1f}policy\u{1f}blockedURI' / '0'），第二参为 RO meta 串
        //（\u001e join）。快照随文档代际更新（同 frame-src 检查快照口径）。
        // https://www.w3.org/TR/CSP3/#report-only
        let frame_ro_csp_ctx = self.config.csp_enforcement.then(|| self.security_context.clone());
        let frame_ro_page_url = std::sync::Arc::clone(&self.page_url_wire);
        sandbox.register_callback(
            "__zwCspFrameSrcCheckReportOnly",
            Box::new(move |args: &[String]| -> String {
                let Some(ctx) = frame_ro_csp_ctx.as_ref() else {
                    return "0".to_string();
                };
                let src = args.first().cloned().unwrap_or_default();
                if src.is_empty() {
                    return "0".to_string();
                }
                let ro_policies: Vec<String> = args
                    .get(1)
                    .map(|packed| {
                        packed
                            .split('\u{1e}')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let page = frame_ro_page_url.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let abs = zero_engine::resolve_document_url(&page, &src);
                match ctx.check_frame_report_only_with_meta_policies(&abs, &ro_policies) {
                    Some(violation) => format!(
                        "1\u{1f}{}\u{1f}{}\u{1f}{}",
                        violation.effective_directive, violation.original_policy, violation.blocked_uri
                    ),
                    None => "0".to_string(),
                }
            }),
        );
        // 刀baseuri：base-uri 检查点快照（`__zwCspBaseUriCheck` 原生回调：resolve
        // abs → check_base_uri → 阻止 violation 入共享 connect 队列 [document 站
        //——`<base>` 车道无元素站判据] + '1'，放行 '0'；shim `_zwDocBaseURL` 阻断
        // 回落 fallback base URL——语料 base-uri-deny 断言 blockedURI 全形 +
        // violatedDirective）。契约同 `__zwCspImgCheck`（'1'=违规已入队，'0'=放行）。
        // 快照随文档代际更新（同 media/connect 检查快照口径）。
        // https://www.w3.org/TR/CSP3/#directive-base-uri
        let baseuri_csp_ctx = self.config.csp_enforcement.then(|| self.security_context.clone());
        let baseuri_page_url = std::sync::Arc::clone(&self.page_url_wire);
        let baseuri_violations = std::sync::Arc::clone(&self.pending_csp_connect_violations);
        sandbox.register_callback(
            "__zwCspBaseUriCheck",
            Box::new(move |args: &[String]| -> String {
                let Some(ctx) = baseuri_csp_ctx.as_ref() else {
                    return "0".to_string();
                };
                let href = args.first().cloned().unwrap_or_default();
                if href.is_empty() {
                    return "0".to_string();
                }
                let page = baseuri_page_url.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let abs = zero_engine::resolve_document_url(&page, &href);
                match ctx.check_base_uri(&abs) {
                    Some(v) => {
                        if let Ok(mut queue) = baseuri_violations.lock() {
                            queue.push(PendingCspStyleViolation {
                                effective_directive: v.effective_directive,
                                blocked_uri: v.blocked_uri,
                                original_policy: v.original_policy,
                                target_tag: String::new(),
                                target_ordinal: usize::MAX,
                                target_selector: None,
                                target_handle: None,
                                link_error: None,
                                style_error: false,
                                line: 0,
                                column: 0,
                                source_file: None,
                                status_code: 200,
                                sample: None,
                            });
                        }
                        "1".to_string()
                    }
                    None => "0".to_string(),
                }
            }),
        );
        // 刀srcdoc：srcdoc 子文档 base-uri 门打包回传（`__zwCspBaseUriCheckPacked`
        // 原生回调：check_base_uri 直判 shim 传入的解析候选全形（'0\x1f<directive>
        // \x1f<policy>\x1f<blockedURI>'，attr/inline 桥同契约），'1' = 放行。无宿主
        // 队列——violation 由 shim 在子站派发（frame win 直派，
        // _zwDispatchFrameSpvFromPacked），主文档排水面零触碰（spec
        // report-the-violation：violation document = 子文档，父站不达）。srcdoc
        // 文档继承父政策容器（enforced_csp 快照即父政策，HTML spec
        // initialize-a-document）；网络交付帧自有政策容器不走此门（shim 侧 srcdoc
        // URL 判）。无政策时 check_base_uri 返 None 恒放行（零路径变化）。
        // https://www.w3.org/TR/CSP3/#directive-base-uri
        // https://html.spec.whatwg.org/multipage/document-lifecycle.html#initialize-a-document
        let srcdocbase_csp_ctx = self.security_context.clone();
        sandbox.register_callback(
            "__zwCspBaseUriCheckPacked",
            Box::new(move |args: &[String]| -> String {
                let href = args.first().cloned().unwrap_or_default();
                if href.is_empty() {
                    return "1".to_string();
                }
                match srcdocbase_csp_ctx.check_base_uri(&href) {
                    Some(v) => format!(
                        "0\u{1f}{}\u{1f}{}\u{1f}{}",
                        v.effective_directive, v.original_policy, v.blocked_uri
                    ),
                    None => "1".to_string(),
                }
            }),
        );
        // 刀fa：frame-ancestors 检查点（`__zwCspFrameCheck` 原生回调：args =
        // [子响应 CSP 头原文, childUrl, 祖先链 origin \x1f 拼串, childSandboxed]——
        // 子政策即席 `ContentSecurityPolicy::parse`（网络交付帧为自有政策容器，刀㊹b
        // 同判；宿主快照 enforced_csp 是父容器不含子响应头），spec frame-ancestors
        // 为全称量词：**每个**祖先 origin 皆被政策允许方放行，任一不匹配（含
        // sandboxed 祖先的 'null' opaque 段——`Origin::parse` 失败即 false）即阻止。
        // 刀fa3：childSandboxed='1'（child 帧带 sandbox 且无 allow-same-origin）时
        // child 文档 origin opaque——'self' 相对 opaque 恒不匹配；语料 sandbox 面
        // policy 均为 'self'/URL（无 '*'），近似按恒阻止收口。阻止返 '1'，放行返
        // '0'。无 SPV 派发（frame-ancestors 无 violation 事件面）；无
        // csp_enforcement 快照恒放行（'0'，语义缺位不收紧门面）。
        // https://www.w3.org/TR/CSP3/#directive-frame-ancestors
        let frame_csp_ctx = self.config.csp_enforcement.then(|| self.security_context.clone());
        sandbox.register_callback(
            "__zwCspFrameCheck",
            Box::new(move |args: &[String]| -> String {
                if frame_csp_ctx.is_none() {
                    return "0".to_string();
                }
                let (Some(policy_raw), Some(child_url), Some(ancestors_raw)) = (args.first(), args.get(1), args.get(2))
                else {
                    return "0".to_string();
                };
                if policy_raw.is_empty() || child_url.is_empty() {
                    return "0".to_string();
                }
                // 刀fa3：child 帧沙箱化 → opaque origin → 'self'/host-source 语义
                // 恒不匹配（语料无 sandbox×star 面，'*' 放行近似不展开）。
                if args.get(3).map(|s| s.as_str()) == Some("1") {
                    return "1".to_string();
                }
                let Ok(child_origin) = zero_security::Origin::parse(child_url) else {
                    return "0".to_string();
                };
                let policy = zero_security::ContentSecurityPolicy::parse(policy_raw);
                let allowed = ancestors_raw.split('\u{1f}').all(|origin_str| {
                    !origin_str.is_empty()
                        && zero_security::Origin::parse(origin_str)
                            .map(|ancestor| policy.is_frame_ancestor_allowed_for(&ancestor, &child_origin))
                            .unwrap_or(false)
                });
                if allowed { "0".to_string() } else { "1".to_string() }
            }),
        );
        // 刀rpcsp-ss：被阻止 `<style>` 元素序号检查点（`__zwCspBlockedStyleOrds` 原生
        // 回调：返逗号分隔文档序序号串，无阻止返 ''——shim `document.styleSheets`
        // 列表排除被阻止 sheet（被阻止 `<style>` 无 sheet，Chrome 同真值：
        // inline-style-blocked 语料 length 0 判据；被阻止 **link** 仍注册空 sheet，
        // style-blocked 语料 length 1 判据——link 面不读本表）。Arc 快照随文档代际
        // 更新（gate_inline_styles 门写入，同 img/connect 检查快照口径）。
        let blocked_style_ords = std::sync::Arc::clone(&self.csp_blocked_style_ordinals);
        sandbox.register_callback(
            "__zwCspBlockedStyleOrds",
            Box::new(move |_args: &[String]| -> String {
                blocked_style_ords
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .iter()
                    .map(|o| o.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            }),
        );
        // 刀rpcsp-ss2：动态 style-src 检查点（`__zwCspStyleElemCheck` 原生回调——
        // shim 动态车道同步查询 elem 链：createElement link 注入、@import 内层取回、
        // createElement style 注入。入参 (nonce, url, text, queue[, sel, handle])：
        // url 非空走 resolved_url 臂（link sheet / 取回源），否则 text 非空走 inline
        // hash 臂（sha256 原文，与 parse 门同口径）；queue='1' 时阻止即 violation 入
        // 共享队列（run 尾统一派发，同 img/connect 形），queue 缺省纯查询（docwrite
        // 车道登记判读用——SPV 所有权在宿主 re-extract 门，双查双派形）。阻止返 '1'、
        // 放行返 '0'。快照随文档代际更新（同 img/connect 检查快照口径）。
        // 刀spvsmp（style-sample 族）：第 5/6 参 = 检查点现场元素 key（__zwSelector/
        // __zwHandle，createElement style 注入车道传入）——在场且 inline 臂被阻时
        // 入队条目带 target_selector（元素站，style-sample 断言 target = style 元素）
        // ＋sample（inline 文本前 40 字符，'report-sample' 门控；URL 臂无 sample）。
        // 缺席（@import/link 车道既有四参调用）维持 document 站无 sample 旧形。
        // https://w3c.github.io/webappsec-csp/#should-block-style-elem
        let stylecheck_csp_ctx = self.config.csp_enforcement.then(|| self.security_context.clone());
        let stylecheck_page_url = std::sync::Arc::clone(&self.page_url_wire);
        let stylecheck_violations = std::sync::Arc::clone(&self.pending_csp_connect_violations);
        sandbox.register_callback(
            "__zwCspStyleElemCheck",
            Box::new(move |args: &[String]| -> String {
                let Some(ctx) = stylecheck_csp_ctx.as_ref() else {
                    return "0".to_string();
                };
                let nonce = args.first().map(String::as_str).filter(|s| !s.is_empty());
                let url = args.get(1).map(String::as_str).filter(|s| !s.is_empty());
                let text = args.get(2).cloned().unwrap_or_default();
                let queue = args.get(3).map(String::as_str) == Some("1");
                let target_sel = args.get(4).map(String::as_str).filter(|s| !s.is_empty());
                let target_hdl = args.get(5).map(String::as_str).filter(|s| !s.is_empty());
                let page = stylecheck_page_url.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let violation = if let Some(src) = url {
                    let abs = zero_engine::resolve_document_url(&page, src);
                    ctx.check_style(nonce, None, Some(&abs))
                } else if !text.is_empty() {
                    let hash = zero_security::csp::script_hash_sha256_base64(&text);
                    ctx.check_style(nonce, Some(&hash), None)
                } else {
                    // 空文本无 hash 面（parse 门已剥空的静态重入形）——不阻不查。
                    None
                };
                let Some(v) = violation else {
                    return "0".to_string();
                };
                if queue && let Ok(mut q) = stylecheck_violations.lock() {
                    let wants_sample = url.is_none()
                        && v.original_policy
                            .split_whitespace()
                            .any(|t| t.trim_end_matches(';') == "'report-sample'");
                    let sample = if wants_sample {
                        Some(text.chars().take(40).collect::<String>())
                    } else {
                        None
                    };
                    q.push(PendingCspStyleViolation {
                        effective_directive: v.effective_directive,
                        blocked_uri: v.blocked_uri,
                        original_policy: v.original_policy,
                        target_tag: String::new(),
                        target_ordinal: usize::MAX,
                        target_selector: target_sel.map(|s| s.to_string()),
                        target_handle: target_hdl.map(|s| s.to_string()),
                        link_error: None,
                        style_error: false,
                        line: 0,
                        column: 0,
                        source_file: None,
                        status_code: 0,
                        sample,
                    });
                }
                "1".to_string()
            }),
        );
        // 刀spvsmp（style-sample 族 style 属性腿）：动态 style 属性 CSP 检查桥——
        // shim part04 setAttribute 陷阱对 `style` 名同步查询（CSP3 §6.6.2.6
        // style-src-attr 属性集面——parse 门 [`Self::gate_style_attributes`] 只覆盖
        // 静态 markup，DOM set 车道此前零检查点）。入参 (value)＝属性值原文；
        // 返 '1' 放行，阻止返打包违规
        // `"0\x1f<directive>\x1f<policy>\x1f<blockedURI>\x1f<sample>"`（shim
        // `__zwAttrSpvFromPacked` 元素站 task FIFO 派发）。sample ＝ 属性值前 40
        // 字符（'report-sample' 门控——style-sample / -no-opt-in 断言面）。无文档级
        // CSP 早退（非 CSP 页零 sha256 零路径）。
        // https://w3c.github.io/webappsec-csp/#directive-style-src-attr
        let styleattr_csp_ctx = self.security_context.clone();
        sandbox.register_callback(
            "__zwCspStyleAttrAllowed",
            Box::new(move |args: &[String]| -> String {
                let value = args.first().map(String::as_str).unwrap_or("");
                if !styleattr_csp_ctx.has_document_csp() || value.is_empty() {
                    return "1".to_string();
                }
                let attr_hash = zero_security::csp::script_hash_sha256_base64(value);
                match styleattr_csp_ctx.check_style_attr(Some(&attr_hash)) {
                    None => "1".to_string(),
                    Some(violation) => {
                        let wants_sample = violation
                            .original_policy
                            .split_whitespace()
                            .any(|t| t.trim_end_matches(';') == "'report-sample'");
                        let sample = if wants_sample {
                            value.chars().take(40).collect::<String>()
                        } else {
                            String::new()
                        };
                        format!(
                            "0\x1f{}\x1f{}\x1f{}\x1f{}",
                            violation.effective_directive, violation.original_policy, violation.blocked_uri, sample
                        )
                    }
                }
            }),
        );
        if let Some(fetch_handler) = self.fetch_handler.clone() {
            let sw_manager = self.sw_manager.clone();
            let sw_page_url = self.page_url_wire.clone();
            let sw_client_id = self.service_worker_client_id.clone();
            let sw_client_generation = self.service_worker_client_generation.clone();
            let sw_fetchers = ServiceWorkerFetchers {
                source: self.script_source_fetcher.clone(),
                response: self.service_worker_script_fetcher.clone(),
                worker: self.fetch_handler.clone(),
            };
            let async_callback_tx = self.async_callback_tx.clone();
            let async_navigation_fetch_lock = self.async_navigation_fetch_lock.clone();
            let async_navigation_fetches_in_flight = self.async_navigation_fetches_in_flight.clone();
            let async_navigation_results = self.async_navigation_results.clone();
            let service_worker_event_backlog = self.service_worker_event_backlog.clone();
            let service_worker_fetch_event_registry = self.service_worker_fetch_event_registry.clone();
            let timeout_secs = self.http_client.timeout_secs;
            // 页面侧 fetch body cancel/abort 反传（in-process SW 路径）：shim 在
            // response.body.cancel() / signal abort 时携 X-Zero-Sw-Fetch-Id 调本回调 →
            // 查 event→registration 在册表 → manager → runtime 调 worker stream cancel。
            let sw_cancel_manager = self.sw_manager.clone();
            let sw_cancel_registry = self.service_worker_fetch_event_registry.clone();
            sandbox.register_callback(
                "__zw_sw_fetch_body_cancel",
                Box::new(move |args: &[String]| -> String {
                    let event_id = args.first().and_then(|value| value.parse::<u64>().ok());
                    let reason = args.get(1).cloned().unwrap_or_default();
                    let Some(event_id) = event_id else {
                        return "0".to_string();
                    };
                    let registration_id = sw_cancel_registry.lock().ok().and_then(|registry| {
                        registry
                            .iter()
                            .rev()
                            .find(|(registered_event, _)| *registered_event == event_id)
                            .map(|(_, registration)| *registration)
                    });
                    let Some(registration_id) = registration_id else {
                        return "0".to_string();
                    };
                    if let Ok(mut manager) = sw_cancel_manager.lock() {
                        manager.cancel_fetch_body(registration_id, event_id, &reason);
                        return "1".to_string();
                    }
                    "0".to_string()
                }),
            );
            // security-hardening M2-s5：connect 检查快照（'static 回调捕获——SecurityContext
            // 克隆随文档代际更新；is_navigation 判定在闭包内需 String 形）。
            let connect_csp_ctx = self.config.csp_enforcement.then(|| self.security_context.clone());
            let connect_csp_active = connect_csp_ctx.is_some();
            sandbox.register_callback(
                "__zw_fetch",
                Box::new(move |args: &[String]| -> String {
                    let fetch_id = args.first().map(String::as_str).unwrap_or("");
                    let method = args.get(1).cloned().unwrap_or_else(|| "GET".to_string());
                    let url = args.get(2).cloned().unwrap_or_default();
                    let headers =
                        zero_engine::fetch_bridge::decode_headers(args.get(3).map(String::as_str).unwrap_or(""));
                    let body_raw = args.get(4).cloned().unwrap_or_default();
                    let (body, body_bytes) =
                        if let Some(bytes) = zero_engine::fetch_bridge::decode_body_bytes_raw(&body_raw) {
                            (None, Some(bytes))
                        } else if body_raw.is_empty() {
                            (None, None)
                        } else {
                            (Some(body_raw), None)
                        };
                    let req = zero_engine::fetch_bridge::FetchRequest {
                        url: url.clone(),
                        method: method.clone(),
                        headers: headers.clone(),
                        body,
                        body_bytes,
                        credentials: args.get(9).filter(|value| !value.is_empty()).cloned(),
                        mode: (!fetch_id.starts_with("r115iframe:"))
                            .then(|| args.get(7).filter(|value| !value.is_empty()).cloned())
                            .flatten(),
                        redirect: (!fetch_id.starts_with("r115iframe:"))
                            .then(|| args.get(8).filter(|value| !value.is_empty()).cloned())
                            .flatten(),
                        // http-cache goal M2：init.cache 六态 wire 解码（fetch_bridge
                        // 同序 index 11；iframe 通道不吃 cache 语义——r115 藏体加载面）。
                        cache: (!fetch_id.starts_with("r115iframe:"))
                            .then(|| args.get(11).filter(|value| !value.is_empty()).cloned())
                            .flatten(),
                        // 刀k371：JS fetch() 包装器车道印（`__zwfid:` id）——shim 侧
                        // setTimeout 已承载 trickle hold（part01），宿主静态臂跳过
                        // 同步 sleep（同步契约下 sleep 冻结 JS 泵——zz-k371 probe 定谳）。
                        js_lane: fetch_id.starts_with("__zwfid:"),
                    };
                    let page_url = sw_page_url.lock().map(|url| url.clone()).unwrap_or_default();
                    let fetch_client_id = args.get(5).filter(|value| !value.is_empty()).cloned();
                    let fetch_referrer = args.get(6).filter(|value| !value.is_empty()).cloned();
                    let is_navigation = fetch_id.starts_with("r115iframe:");
                    let is_reload_navigation = is_navigation && args.get(7).is_some_and(|value| value == "1");
                    let is_history_navigation = is_navigation && args.get(8).is_some_and(|value| value == "1");
                    // security-hardening M2-s5：connect-src 检查点（fetch/XHR/beacon/
                    // eventsource 统一桥）。导航面（r115iframe:）不受 connect-src 约束
                    //（frame-src/navigation 面）。被阻止 → __zw_fetch_error（fetch
                    // promise reject / XHR error 语义）+ violation 入共享队列（run 尾
                    // document 站派发——回调为同步原生栈，不能重入执行 JS）。
                    // 刀㉖：script 车道分流（wire arg 12 = 'script'，part03 s110 臂前置
                    // 旗标，part01 impl 头一次性捕获透传）——CSP3 fetch 指令映射：元素
                    // 发起的 script 取归 script-src 族（fallback default-src）而非
                    // connect-src（connect 面只覆盖 fetch/XHR/WS/beacon/eventsource）。
                    // 语料 trusted-types-report-only 实证：connect-src 'none' 页动态
                    // script.src 后设取归错门 → 违规假阳性破坏 csp-violations helper
                    // 收集契约。检查类别替换而非跳过（信任边界不移除）；元素 nonce
                    // 槽已补（刀sdprop2 wire arg 15）。
                    // https://www.w3.org/TR/CSP3/#directive-script-src-elem
                    let is_script_lane = args.get(12).is_some_and(|value| value == "script");
                    // 刀prefetch-union（wptfyi-network resource-hints 分片）：wire
                    // arg 12 = 'prefetch'——`<link rel=prefetch>` 取归车道按语料
                    // 并集语义分流（csp.rs is_prefetch_union_allowed＋context.rs
                    // check_prefetch 注），不落 connect-src/default-src 常规门。
                    let is_prefetch_lane = args.get(12).is_some_and(|value| value == "prefetch");
                    // 刀sdprop：wire arg 13 = 创建者信任态（shim s110 臂按
                    // document.currentScript 非空快照——HTML spec 传播锚＝当前
                    // 正在运行的经典脚本；被 CSP 阻止的脚本不会成为 currentScript）。
                    let creator_trusted = args.get(13).is_some_and(|value| value == "1");
                    // 刀sdprop2：wire arg 14 = parser-inserted 态——document.write
                    // 产物 script 经动态 prepare 面取回（spec：写入时 parser 在执行
                    // → 元素 parser-inserted），strict-dynamic 丢弃语义必须按
                    // parser-inserted 判（传播不救 parser-inserted）。普通动态臂
                    //（createElement/appendChild）旗标缺席 → false 同旧。
                    // https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#document-write-steps
                    let parser_inserted_lane = args.get(14).is_some_and(|value| value == "1");
                    // 刀sdprop2：wire arg 15 = 元素 nonce 槽（刀㉖ FIXME 补槽）——
                    // nonce 源匹配的外链 script 不受源清单限制（double_policy 语料：
                    // strict-dynamic 政策 1 传播放行＋nonce-only 政策 2 nonce 放行
                    // 交汇；''＝缺席 → None）。
                    // https://w3c.github.io/webappsec-csp/#match-element-to-source-list
                    let lane_nonce = args.get(15).map(String::as_str).filter(|value| !value.is_empty());
                    if connect_csp_active && !is_navigation {
                        let abs = zero_engine::resolve_document_url(&page_url, &url);
                        let check_result = match connect_csp_ctx.as_ref() {
                            // 动态外链（createElement/appendChild 形）＝非
                            // parser-inserted（刀sdprop 传播分支）；document.write
                            // 产物携 parser-inserted 旗标（刀sdprop2 wire arg 14）；
                            // 元素 nonce 槽（刀sdprop2 wire arg 15）。
                            Some(ctx) if is_script_lane => {
                                // 刀sridom：wire arg 16 = 元素 integrity 元数据——
                                // 外链 integrity 放行道候选（全部 parsed 表达式，
                                // unsupported 算法解析期丢弃；''＝缺席 → 空候选落
                                // URL 源匹配）。
                                // https://w3c.github.io/webappsec-csp/#match-element-to-source-list
                                let lane_integrity = args
                                    .get(16)
                                    .map(|meta| integrity_hash_candidates(meta))
                                    .unwrap_or_default();
                                ctx.check_script_hashes(
                                    lane_nonce,
                                    &lane_integrity,
                                    Some(&abs),
                                    parser_inserted_lane,
                                    creator_trusted,
                                )
                            }
                            // 刀prefetch-union：prefetch 车道并集语义门（先并集臂
                            // 后逐政策兜底臂，check_prefetch 注）。
                            Some(ctx) if is_prefetch_lane => ctx.check_prefetch(&abs),
                            Some(ctx) => ctx.check_connect(&abs),
                            None => None,
                        };
                        if let Some(violation) = check_result {
                            // 刀①（wptfyi-network DC-2 分片二）：script 车道阻止改
                            // shim 即时派发——wire 携带违规三字段（\u001f 四段打包，
                            // inline 门 part03 刀㉘ 同约定），part01 `_makeResponse`
                            // 认 tag 后 setTimeout(0) FIFO 派发。宿主队列派发只在
                            // run_page_scripts_impl 轮尾——promise_test 后置轮的动
                            // 态 script 阻止（gen script-tag blocked 臂）永不派发
                            // ＝语料「One violation event expected 1 got 0」假红根
                            // 因（探针实证：初轮插入的元素宿主派发在账，后置轮元
                            // 素恒零）。spec report-violation：queue a task 于阻止
                            // 时点——shim 阻止时点入列先于测试页 await 链后续的
                            // resolve 定时器，一 tick 窗口内事件齐备。
                            //   https://w3c.github.io/webappsec-csp/#report-violation
                            if is_script_lane {
                                return format!(
                                    "__zw_fetch_error:csp-script-src-blocked\u{1f}{}\u{1f}{}\u{1f}{}",
                                    violation.effective_directive, violation.original_policy, violation.blocked_uri,
                                );
                            }
                            // 刀prefetch-union：prefetch 车道同款 shim 即时派发
                            // 契约（违规三字段 wire，settleFetch 认 tag 后派 SPV
                            // ＋reject——语料 helper 以 RT 条目判 blocked 面，事件
                            // 面并行语义不缺）。
                            if is_prefetch_lane {
                                return format!(
                                    "__zw_fetch_error:csp-prefetch-blocked\u{1f}{}\u{1f}{}\u{1f}{}",
                                    violation.effective_directive, violation.original_policy, violation.blocked_uri,
                                );
                            }
                            // 刀rpcsp-cs（wptfyi-network connect-src 分片）：connect 车
                            // 道同改 shim 即时派发（wire 携带违规三字段；宿主队列 push
                            // 撤除防双派发）——宿主队列 drain 仅 run_page_scripts_impl
                            // 返回时一次，初轮静默后 promise_test 后置轮/logTest 2s 窗
                            // 内的 fetch/XHR/beacon 阻止永不派发＝connect-src-xhr-bloc
                            // ked 语料「Logging timeout … not sent」假红根因（探针实证：
                            // fetch 违规测试间才到账、xhr 违规永缺）。WS/img/import/
                            // eval/attr 车道宿主队列派发语义保留。
                            //   https://w3c.github.io/webappsec-csp/#report-violation
                            return format!(
                                "__zw_fetch_error:csp-connect-src-blocked\u{1f}{}\u{1f}{}\u{1f}{}",
                                violation.effective_directive, violation.original_policy, violation.blocked_uri,
                            );
                        }
                    }
                    let resulting_client_id = is_navigation
                        .then(|| args.get(10).filter(|value| !value.is_empty()).cloned())
                        .flatten();
                    if let Ok(page) = url::Url::parse(&page_url)
                        && let Ok(request_url) = url::Url::parse(&url)
                        && page.origin() == request_url.origin()
                        && matches!(page.scheme(), "http" | "https")
                        && matches!(request_url.scheme(), "http" | "https")
                    {
                        let client_id = if is_navigation {
                            fetch_client_id
                        } else {
                            Some(fetch_client_id.unwrap_or_else(|| {
                                format!("{}:{}", sw_client_id, sw_client_generation.load(Ordering::Relaxed))
                            }))
                        };
                        let sw_request = ServiceWorkerFetchRequest {
                            url: request_url.as_str().to_string(),
                            method: method.clone(),
                            headers: headers.clone(),
                            body: req.body.clone(),
                            credentials: req.credentials.clone(),
                            client_id,
                            resulting_client_id,
                            referrer: fetch_referrer.or_else(|| is_navigation.then_some(page_url.clone())),
                            is_reload_navigation,
                            is_history_navigation,
                        };
                        if is_navigation {
                            let sw_manager = sw_manager.clone();
                            let sw_fetchers = sw_fetchers.clone();
                            let page_url = page_url.clone();
                            let fetch_id = fetch_id.to_string();
                            let async_callback_tx = async_callback_tx.clone();
                            let async_navigation_fetch_lock = async_navigation_fetch_lock.clone();
                            let async_navigation_fetches_in_flight = async_navigation_fetches_in_flight.clone();
                            let async_navigation_results = async_navigation_results.clone();
                            let service_worker_event_backlog = service_worker_event_backlog.clone();
                            let service_worker_fetch_event_registry = service_worker_fetch_event_registry.clone();
                            let fallback_fetch_handler = fetch_handler.clone();
                            let fallback_req = req.clone();
                            async_navigation_fetches_in_flight.fetch_add(1, Ordering::Release);
                            std::thread::spawn(move || {
                                let _guard = async_navigation_fetch_lock.lock().ok();
                                let result = match Self::dispatch_in_process_service_worker_fetch(
                                    &sw_manager,
                                    &service_worker_event_backlog,
                                    &service_worker_fetch_event_registry,
                                    &sw_fetchers,
                                    &page_url,
                                    sw_request,
                                    timeout_secs,
                                ) {
                                    Ok(Some((response, sw_event_id))) => {
                                        zero_engine::fetch_bridge::serialize_response(
                                            &zero_engine::fetch_bridge::FetchResponse {
                                                status: response.status,
                                                status_text: response.status_text,
                                                headers: {
                                                    let mut headers = response.headers;
                                                    // 页面 body cancel/abort 反传锚：sw fetch 事件 id
                                                    //（shim 消费后隐藏，不出现在 response.headers）。
                                                    headers.push((
                                                        "X-Zero-Sw-Fetch-Id".to_string(),
                                                        sw_event_id.to_string(),
                                                    ));
                                                    headers
                                                },
                                                body: response.body,
                                                body_bytes: None,
                                            },
                                        )
                                    }
                                    Ok(None) => match fallback_fetch_handler(&fallback_req) {
                                        Ok(resp) => zero_engine::fetch_bridge::serialize_response(&resp),
                                        Err(msg) => format!("__zw_fetch_error:{msg}"),
                                    },
                                    Err(error) => {
                                        tracing::warn!("Service Worker fetch dispatch failed: {error}");
                                        format!("__zw_fetch_error:{error}")
                                    }
                                };
                                if let Ok(mut results) = async_navigation_results.lock() {
                                    results.insert(fetch_id.clone(), result.clone());
                                }
                                let _ = async_callback_tx.send((fetch_id, result));
                                async_navigation_fetches_in_flight.fetch_sub(1, Ordering::Release);
                            });
                            return String::new();
                        }
                        match Self::dispatch_in_process_service_worker_fetch(
                            &sw_manager,
                            &service_worker_event_backlog,
                            &service_worker_fetch_event_registry,
                            &sw_fetchers,
                            &page_url,
                            sw_request,
                            timeout_secs,
                        ) {
                            Ok(Some((response, sw_event_id))) => {
                                let mut headers = response.headers;
                                // 页面 body cancel/abort 反传锚：sw fetch 事件 id
                                //（shim 消费后隐藏，不出现在 response.headers）。
                                headers.push(("X-Zero-Sw-Fetch-Id".to_string(), sw_event_id.to_string()));
                                return zero_engine::fetch_bridge::serialize_response(
                                    &zero_engine::fetch_bridge::FetchResponse {
                                        status: response.status,
                                        status_text: response.status_text,
                                        headers,
                                        body: response.body,
                                        body_bytes: None,
                                    },
                                );
                            }
                            Ok(None) => {}
                            Err(error) => {
                                tracing::warn!("Service Worker fetch dispatch failed: {error}");
                                return format!("__zw_fetch_error:{error}");
                            }
                        }
                    }
                    match fetch_handler(&req) {
                        Ok(resp) => zero_engine::fetch_bridge::serialize_response(&resp),
                        Err(msg) => format!("__zw_fetch_error:{msg}"),
                    }
                }),
            );
        }
        // R34xx：__zw_load_font（同步契约——headless/testharness 的 FontFace.load() 路径；
        // 与 __zw_fetch 同款：回调同步加载并直接返 'ok'/'err'，shim 同步 resolve）。
        // 源 'url("/fonts/CanvasTest.ttf")' → 提取 URL → image_source_fetcher（wpt-data）
        // → registry font_loader load + register_family_alias（weight/italic 键）。
        if let Some(font_fetcher) = self.image_source_fetcher.clone() {
            let reg = self.canvas_registry.clone();
            let page_url_fonts = page_url.clone();
            sandbox.register_callback(
                "__zw_load_font",
                Box::new(move |args: &[String]| -> String {
                    let family = args.first().cloned().unwrap_or_default();
                    let src = args.get(1).cloned().unwrap_or_default();
                    let weight_num = args.get(3).and_then(|s| s.trim().parse::<u16>().ok());
                    let is_italic = args.get(4).map(|s| s == "true").unwrap_or(false);
                    // 提取 url(...) 内的 URL。
                    let url = match src.find("url(") {
                        Some(i) => {
                            let rest = &src[i + 4..];
                            let rest = rest.trim_start();
                            let quote = rest.chars().next().unwrap_or('"');
                            let inner = if quote == '"' || quote == '\'' {
                                rest.get(1..).and_then(|r| r.split(quote).next()).unwrap_or("")
                            } else {
                                rest.split(|c: char| c == ')' || c.is_whitespace()).next().unwrap_or("")
                            };
                            inner.to_string()
                        }
                        None => src.clone(),
                    };
                    if url.is_empty() || family.is_empty() {
                        return "err".to_string();
                    }
                    let base = page_url_fonts.lock().unwrap();
                    let abs = zero_engine::resolve_document_url(&base, &url);
                    let Some(bytes) = font_fetcher(&abs) else {
                        return "err".to_string();
                    };
                    let Ok(reg_guard) = reg.lock() else {
                        return "err".to_string();
                    };
                    let Ok(mut loader) = reg_guard.font_loader.lock() else {
                        return "err".to_string();
                    };
                    match loader.load_font(&bytes) {
                        Ok(id) => {
                            let weight = weight_num.unwrap_or(400);
                            let key = if is_italic {
                                format!("{}:italic:{}", family.to_ascii_lowercase(), weight)
                            } else {
                                format!("{}:{}", family.to_ascii_lowercase(), weight)
                            };
                            loader.register_family_alias(&key, id);
                            loader.register_family_alias(&family, id);
                            "ok".into()
                        }
                        Err(_) => "err".into(),
                    }
                }),
            );
        }
        // s254（import maps 进程内接线）：`<script type="importmap">` 首张合法 map 注册
        //（spec register an import map——首张 JSON 非法 → 告警整张不注册）。静态收集经
        // registry（resolve_registered_specifier map 阶段）、动态 import 经两 resolver
        //（__zw_compile_module / V8 原生）、import.meta.resolve 经宿主回调同源；
        // renderer/tab 多进程宿主既有形态对齐（js_worker parse_page_import_map）。
        // https://html.spec.whatwg.org/multipage/webappapis.html#registering-an-import-map
        // s413：声明式 CSS module map 同点位取用（静态图收集 + shim/native 动态
        // import 回调闭包捕获——load_html parse 期注册的只读快照）。
        let decl_css_modules = std::sync::Arc::clone(&self.declarative_css_modules);
        let page_import_map = zero_engine::extract_import_map_json(&delivery_html)
            .into_iter()
            .find_map(|json| {
                match zero_script_sandbox::ImportMap::parse_from_page(
                    &json,
                    self.current_url.as_deref().unwrap_or("about:blank"),
                ) {
                    Ok(map) => Some(map),
                    Err(e) => {
                        tracing::warn!("invalid import map ignored: {e}");
                        None
                    }
                }
            });
        // 刀㊽（s10k49）：运行时共享 import map 槽——静态首图 seed，动态 importmap
        // 型脚本（shim part03 注册臂 → __zwRegisterImportmap）依序 merge。三
        // resolver（下方 import.meta.resolve / shim __zw_compile_module / V8 原生
        // 动态 import）改在调用时点读本槽——注册同步完成于 prepare，同任务后续
        // import 即可见（006 two-importmaps 面两图两键判据）。
        // https://html.spec.whatwg.org/multipage/webappapis.html#registering-an-import-map
        let runtime_import_map =
            std::sync::Arc::new(std::sync::Mutex::new(page_import_map.clone().unwrap_or_default()));
        // s254：import.meta.resolve 宿主回调——HTML import.meta.resolve()：入参 ToString
        // 在 JS 桥完成后走 resolve a module specifier 全算法（map 命中 → 映射 URL 绝对
        // 化；URL-like 未命中 → asURL 回退）。返空 = resolution failure（裸说明符未映射/
        // 阻断）→ JS 桥抛 TypeError。刀㊽：map 改读运行时共享槽（调用时点快照）。
        // https://html.spec.whatwg.org/multipage/webappapis.html#dom-import-meta-resolve
        let map_resolve = std::sync::Arc::clone(&runtime_import_map);
        sandbox.register_callback(
            "__zw_importmap_resolve",
            Box::new(move |args| {
                let spec = args.first().map(String::as_str).unwrap_or("");
                let base = args.get(1).map(String::as_str).unwrap_or("about:blank");
                let map = map_resolve.lock().map(|g| g.clone()).unwrap_or_default();
                match map.resolve(spec, base) {
                    zero_script_sandbox::ImportMapResolution::Resolved(url) => resolve_document_url(base, &url),
                    zero_script_sandbox::ImportMapResolution::Miss
                    | zero_script_sandbox::ImportMapResolution::Blocked => String::new(),
                }
            }),
        );
        // 刀㊽（s10k49）：__zwRegisterImportmap——shim importmap 型 prepare 臂
        //（part03 s10k49 拦截臂）注册入口。体文本已过 TT 门/CSP 门（变换后 JSON）；
        // parse 失败 → 返 ''（shim 臂按失败派元素 error）；成功 merge 进共享槽并
        // 返 '1'。多张 importmap 依序合并、同键后注册覆盖（registering an import
        // map 的 merge 语义）。基址取注册时点页面 URL（同静态 parse 口径）。
        // https://html.spec.whatwg.org/multipage/webappapis.html#registering-an-import-map
        let map_register = std::sync::Arc::clone(&runtime_import_map);
        let base_register = self.current_url.clone();
        sandbox.register_callback(
            "__zwRegisterImportmap",
            Box::new(move |args| {
                let json = args.first().map(String::as_str).unwrap_or("");
                let parsed = zero_script_sandbox::ImportMap::parse_from_page(
                    json,
                    base_register.as_deref().unwrap_or("about:blank"),
                );
                match parsed {
                    Ok(map) => match map_register.lock() {
                        Ok(mut slot) => {
                            slot.merge(map);
                            "1".to_string()
                        }
                        Err(_) => String::new(),
                    },
                    Err(e) => {
                        tracing::warn!("invalid dynamic import map ignored: {e}");
                        String::new()
                    }
                }
            }),
        );
        // 刀k438（wptfyi-dom）：__zwPerformMicrotaskCheckpoint——流链 script end
        // tag 处理点的微任务检查点桥（spec scriptEndTagT1Body：end tag → perform
        // a microtask checkpoint → prepare the script element）。shim 无自排水
        // 面（V8 微任务队列只在宿主 execute 边界逐跳排空），MO/queueMicrotask
        // 在该窗发起的 writer.abort() 须先到位，prepare 分类链与执行点 gate 才
        // 能拦住本 script。Scoped 形取调用窗 HandleScope 排水；宿主桥缺席（非
        // V8 通道）时 shim 臂静默跳过＝既有行为。
        // https://html.spec.whatwg.org/multipage/parsing.html#scriptEndTagT1Body
        #[cfg(feature = "v8")]
        sandbox.register_scoped_callback(
            "__zwPerformMicrotaskCheckpoint",
            Box::new(|scope, _args| {
                scope.perform_microtask_checkpoint();
                "1".to_string()
            }),
        );
        // Inline event handlers are subject to CSP even without an external script fetcher.
        // https://w3c.github.io/webappsec-csp/#should-block-inline
        let attr_ctx = self.config.csp_enforcement.then(|| self.security_context.clone());
        sandbox.register_callback(
            "__zwCspAttrAllowed",
            Box::new(move |args: &[String]| -> String {
                let code = args.first().map(String::as_str).unwrap_or("");
                match attr_ctx.as_ref().and_then(|ctx| ctx.check_script_attr(code)) {
                    None => "1".to_string(),
                    Some(violation) => {
                        // 刀rpcsp-attr：违规打包回传 shim 即派——旧入队
                        // pending_csp_connect_violations 形两处断链：①该队列只在
                        // page_scripts_initialized 轮尾一次排水，attr 编译发生在
                        // 事件后置轮（img error → handler 编译）永不排水＝刀
                        // rpcsp-cs 同形；②队目无 target（target_tag 空/selector
                        // None），语料断言 violation.target 站元素。'0\x1f' 前缀
                        // 打包 directive/policy/blockedURI/sample，shim 检查点解包
                        // 即派（非 '1' 判定形各检查点照旧阻断，零变化）。sample =
                        // policy 含 'report-sample' → handler 前按 CSP3
                        // §create-violation-for-inline-script 取 40 字符，否则空串
                        //（script-sample no-opt-in 断言面）。
                        let wants_sample = violation
                            .original_policy
                            .split_whitespace()
                            .any(|t| t.trim_end_matches(';') == "'report-sample'");
                        let sample = if wants_sample {
                            code.chars().take(40).collect::<String>()
                        } else {
                            String::new()
                        };
                        format!(
                            "0\x1f{}\x1f{}\x1f{}\x1f{}",
                            violation.effective_directive, violation.original_policy, violation.blocked_uri, sample
                        )
                    }
                }
            }),
        );

        // R3091：__zw_fetch_script（进程内路径，backed by ScriptSourceFetcher）—— 供 shim Worker 构造器
        //（外链 URL）/ 动态 import() fetch 外链脚本源。fetcher 未配 → 不注册（shim typeof-check no-op）。
        if let Some(fetcher) = self.script_source_fetcher.clone() {
            let fetcher_compile = fetcher.clone();
            let fetcher_native_import = fetcher.clone();
            // s250：__zw_compile_inline_module（动态内联 module prepare）第三消费方。
            let fetcher_inline_module = fetcher.clone();
            sandbox.register_callback(
                "__zw_fetch_script",
                Box::new(move |args| {
                    let page = args.first().map(String::as_str).unwrap_or("");
                    let src = args.get(1).map(String::as_str).unwrap_or("");
                    fetcher(page, src).unwrap_or_default()
                }),
            );
            // R3093：__zw_compile_module（动态 import() 外链 module）—— module prelude 的 __zw_load_module
            // 对未缓存 spec 调此回调。fetch 源经 fetcher + compile_dependency_iife（imports 空存根，transitive
            // fetch defer）→ 返 IIFE（__zw_load_module eval 为 namespace）。browser/renderer 多进程模式各自注册
            //（http fetch + collect_module_deps 递归）；本进程内路径用 fetcher + 单层 imports 空存根。
            let map_compile = std::sync::Arc::clone(&runtime_import_map);
            // s413：声明式 CSS module map 穿动态 import shim 回调（Arc clone，'static）。
            let decl_compile = std::sync::Arc::clone(&decl_css_modules);
            // s373：module 变体负例通道——scoped 形态（回调窗 scope 转借 parse gate，
            // `HostCallback::Scoped`）优先，module goal parse 预检在回调窗内完成；
            // 非 v8 构建（quickjs-only）无 scoped 通道，Plain 形态预检缺席维持既有
            // 放行（cfg 互斥分支，fetcher/map 单分支 move）。
            // R3093：__zw_compile_module（动态 import() 外链 module）—— module prelude 的 __zw_load_module
            // 对未缓存 spec 调此回调。fetch 源经 fetcher + compile_dependency_iife（imports 空存根，transitive
            // fetch defer）→ 返 IIFE（__zw_load_module eval 为 namespace）。browser/renderer 多进程模式各自注册
            //（http fetch + collect_module_deps 递归）；本进程内路径用 fetcher + 单层 imports 空存根。
            #[cfg(feature = "v8")]
            sandbox.register_scoped_callback(
                "__zw_compile_module",
                Box::new(move |scope, args| {
                    // 刀㊽：map 调用时点读共享槽（快照 clone 小表零成本）。
                    let map_snapshot = map_compile.lock().map(|g| g.clone()).unwrap_or_default();
                    zw_compile_module_shim_body(args, &fetcher_compile, &Some(map_snapshot), &decl_compile, Some(scope))
                }),
            );
            #[cfg(not(feature = "v8"))]
            sandbox.register_callback(
                "__zw_compile_module",
                Box::new(move |args| {
                    let map_snapshot = map_compile.lock().map(|g| g.clone()).unwrap_or_default();
                    zw_compile_module_shim_body(args, &fetcher_compile, &Some(map_snapshot), &decl_compile, None)
                }),
            );
            // s88：V8 原生动态 import() 解析器（classic 上下文——eval 字符串/Function
            // 构造器/事件处理器上下文源码重写不可达）。复用同一编译契约（三态标记）。
            // s92（string-compilation CSP nonce 面）：resolve 前按 nonce 槽位做
            // script-src 检查（spec 动态 import 继承触发脚本 nonce；事件处理器窗
            // shim 换 None → 检查阻止）——violation 入 connect 共享队列（run 尾
            // document 站派发），返空串 → reject TypeError（WPT nonce must-not-
            // inherit 判据族）。
            // https://html.spec.whatwg.org/multipage/webappapis.html#hostimportmoduledynamically-retrieval
            let csp_ctx = self.security_context.clone();
            let import_violations = std::sync::Arc::clone(&self.pending_csp_connect_violations);
            // s256：native 通道取回延迟提供器（headless/runner 建模 trickle 慢模块源；
            // shim `__zw_compile_module` 面不包裹——无语料目标，渲染管线零变化）。
            let fetch_delay = self.dynamic_import_fetch_delay.clone();
            // 刀k573：首次取回挂起记账（provider 在场面专用）——spec fetch a single
            // module script 恒异步，取回窗内 microtask 队列须可排水（microtasks/basic
            // ticker 判据：新模块 import() 挂起期自续 microtask 跑满上限；缓存命中
            // import 不产生窗）。provider 在场时对每 URL 首次取回包 `1\x1f0\x1f` 挂起
            // 0ms（v8_runtime 回调臂入 pending，回合尾 microtask 排水后 poll settle），
            // 同 URL 再取回同步契约（settle 层 `__moduleCache` 记忆化快路径保持）。
            // 产品嵌入无 provider 维持同步近似零漂移。
            let first_fetch_seen: std::sync::Arc<std::sync::Mutex<std::collections::HashSet<String>>> =
                std::sync::Arc::default();
            // s254：原生通道 import map 应用（shim __zw_compile_module 同形）。
            // s260：Blocked → 返空串 → v8_runtime TypeError reject
            //（与 CSP violation 拒绝同通道；不回退 parent-join）。
            let map_native = std::sync::Arc::clone(&runtime_import_map);
            // s413：声明式 CSS module map 穿 V8 原生 resolver（Arc clone，'static）。
            let decl_native = std::sync::Arc::clone(&decl_css_modules);
            sandbox.set_dynamic_import_resolver(std::sync::Arc::new(
                move |spec: &str, parent: &str, nonce: &str, type_attr: &str, credentials: &str, element_rp: &str| {
                    if spec.is_empty() {
                        return String::new();
                    }
                    // 刀㊽：map 调用时点读共享槽（动态 importmap 注册同任务后续
                    // import 即可见）。
                    let map_snapshot = map_native.lock().map(|g| g.clone()).unwrap_or_default();
                    let Some(spec_eff) = apply_import_map(&Some(map_snapshot), parent, spec) else {
                        return String::new();
                    };
                    let abs = resolve_document_url(parent, &spec_eff);
                    let nonce_opt = if nonce.is_empty() { None } else { Some(nonce) };
                    // 刀rpcsp-cs（wptfyi-network connect-src 分片）：数据模块取回
                    // destination 非 script——json/text module（`import … with
                    // {type}`）落 connect-src 治理，script-src 不咨询。旧形一律
                    // check_script 双向假判：allowed 语料（connect-src 'self' +
                    // 收紧 script-src 仅 harness URL）dummy.json 被误拦 → import
                    // TypeError 假拒；blocked 语料（script-src 'self' 放行同源）
                    // 绕过 connect-src 'none' → import 假 resolve。connect-src
                    // 命中 → 违规入 connect 共享队列（run 尾 document 站派发——
                    // 语料 import() 均初轮同步发起，drain 先于测试完成，s92 nonce
                    // 族同通道先例）→ 返空串 → v8_runtime TypeError 拒绝。
                    // text 模块 spec 未收编（提案态，shim s249 既支持），CSP 车道
                    // 同 json（语料判据 text-plain.txt SPV）。css module
                    // destination style 归 style-src 族（刀rpcsp-ss：check_style
                    // URL 臂 = style 源匹配；语料判据 blocked.css SPV——directive
                    // 值语料不断言，effective_style_directive 缺省面即可）。三车道
                    // 同入 connect 共享队列 run 尾派发。
                    // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
                    // https://w3c.github.io/webappsec-csp/#directive-connect-src
                    // https://w3c.github.io/webappsec-csp/#directive-style-src
                    let violation = if type_attr == "json" || type_attr == "text" {
                        csp_ctx.check_connect(&abs)
                    } else if type_attr == "css" {
                        csp_ctx.check_style(None, None, Some(&abs))
                    } else {
                        // FIXME(sdprop)：动态 import() 的 strict-dynamic 传播判定
                        // 未接线（parser_inserted_module/non_parser_inserted_module
                        // 语料面，Step B 开闸时随 wire 槽补）；当前恒无创建者信任。
                        csp_ctx.check_script(nonce_opt, None, Some(&abs), false, false)
                    };
                    if let Some(violation) = violation {
                        if let Ok(mut queue) = import_violations.lock() {
                            queue.push(PendingCspStyleViolation {
                                effective_directive: violation.effective_directive,
                                blocked_uri: violation.blocked_uri,
                                original_policy: violation.original_policy,
                                target_tag: String::new(),
                                target_ordinal: usize::MAX,
                                target_selector: None,
                                target_handle: None,
                                link_error: None,
                                style_error: false,
                                line: 0,
                                column: 0,
                                source_file: None,
                                status_code: 0,
                                sample: None,
                            });
                        }
                        return String::new();
                    }
                    // s249：V8 原生 import() 属性通道（回调 import_attributes 提取、
                    // module type map 校验在 v8_runtime 侧）——type 串空 = 无属性。
                    let contract = compile_module_contract(
                        &fetcher_native_import,
                        parent,
                        &spec_eff,
                        if type_attr.is_empty() { None } else { Some(type_attr) },
                        &decl_native,
                        // 刀⑤c（wptfyi-network DC-2 分片二）：调用窗 active script
                        // 元素 referrerpolicy（resolver 第 6 参，v8_runtime 读全局
                        // `__zwActiveScriptRp` 穿入——shim 外链 script 求值窗置位，
                        // part03 `_zwExecFetchedImpl`）。非空 = 元素属性解析的合法
                        // label，随图取回 `__zw_lp` 标记穿 fetcher（runner script.py
                        // 臂消费剥离）；空串 = 元素未投递政策，文档缺省链回落。shim
                        // 面（下方 `__zw_compile_module` 回调）仍 s268 挂账——重写
                        // 模块体发射链无元素上下文，语料钉面（classic data:-wrapper
                        // dynamic-import）走本臂。
                        // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
                        // https://w3c.github.io/webappsec-referrer-policy/#referrer-policy-attribute
                        if element_rp.is_empty() { None } else { Some(element_rp) },
                        // s340：调用窗 active script credentials mode（resolver 第 5
                        // 参，v8_runtime 读全局 `__zwActiveScriptCred` 穿入——shim 子
                        // 文档合并体段序置位 + 注册包装体执行窗恢复）。空串/same-origin
                        // 缺省**不带标记**（取回 src 逐字节零漂移，`__zw_compile_module`
                        // 第 4 参同规）；include（use-credentials）附 `__zw_cred` 查询
                        // 标记穿 fetcher——经典上下文 import() 触发窗与槽窗同步（注册
                        // 包装捕获体执行窗值，延迟 promise_test 调用不再打破槽位）。
                        // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
                        if credentials.is_empty() || credentials == "same-origin" {
                            None
                        } else {
                            Some(credentials)
                        },
                        // s373：classic native resolver 面无 scope 通道（DynamicImportResolver
                        // 纯字符串契约）——预检缺席维持既有放行（该面 WPT 负例已由 IIFE
                        // classic 编译面覆盖，dynamic-import 941 对拍锁定）。
                        None,
                    );
                    // s256：延迟包裹 `1\x1f<delay_ms>\x1f<contract>`——延迟 >0 时挂起
                    // resolver 到期 settle（v8_runtime 回调臂）。契约已同步算好，包裹
                    // 只声明延迟时长；CSP 阻止面维持同步（阻止即拒绝，不延迟）。取回
                    // 失败契约（空串/图失败）同样延迟——慢源失败照慢语义。
                    if let Some(delay_fn) = fetch_delay.as_ref() {
                        let delay_ms = delay_fn(&abs);
                        if delay_ms > 0 {
                            return format!("1\u{1f}{delay_ms}\u{1f}{contract}");
                        }
                        // 刀k573：首次取回挂起 0ms（见注册处注记）——挂起窗＝回合尾
                        // microtask 排水，poll settle 恢复；同 URL 再取回同步。空契约
                        //（specifier 解析失败/取回失败）不挂起——同步 reject 无取回窗
                        //（microtasks/basic 判据一：resolution 失败不排水；k440 失败
                        // 态①内联臂 join 语义同路）。
                        // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
                        let seen = !contract.is_empty()
                            && first_fetch_seen
                                .lock()
                                .map(|mut set| set.insert(abs.clone()))
                                .unwrap_or(true);
                        if seen {
                            return format!("1\u{1f}0\u{1f}{contract}");
                        }
                    }
                    contract
                },
            ));
            // 刀㉘（s10k28）：动态内联脚本 CSP script-src-elem 检查桥（shim part03
            // prepare 运行期门调用）——nonce/hash/URL 语义同解析侧检查点（M2-s1
            // check_script）。返 '1' 放行；阻止返打包违规
            // `"0\u{1f}<directive>\u{1f}<policy>\u{1f}<blockedURI>"`，由 shim 侧入
            // setTimeout(0) task FIFO 派发（与 TT sink/connect-src 违规同队列——
            // csp-violations helper 以 connect-src 为收集边界、violations 保序，
            // run 尾共享队列派发会晚于该边界致 helper 断言 0 违规）。无政策时
            // check_script 返 None 恒放行（零路径变化）。
            // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
            let csp_inline_ctx = self.security_context.clone();
            sandbox.register_callback(
                "__zwCspInlineScriptAllowed",
                Box::new(move |args: &[String]| -> String {
                    let nonce = args.first().map(String::as_str).unwrap_or("");
                    let code = args.get(1).map(String::as_str).unwrap_or("");
                    let nonce_opt = if nonce.is_empty() { None } else { Some(nonce) };
                    // hash 源＝变换后执行体原文（不 trim——与解析侧 raw_text 口径同源，
                    // script-text-modifications-csp pin 实证）。
                    // FIXME(compat): 单 sha256 候选——语料无动态 inline hash 驱动页，
                    // sha384/sha512 政策源放行面待补（静态面已三算法，刀cspwild-hashalg）。
                    let hash = if code.is_empty() {
                        None
                    } else {
                        Some(zero_security::csp::script_hash_sha256_base64(code))
                    };
                    // 刀sdprop：wire arg 2 = 创建者信任态（shim 动态 prepare 臂按
                    // document.currentScript 非空快照）；动态 prepare 形恒非
                    // parser-inserted（createElement+textContent/appendChild）。
                    // https://w3c.github.io/webappsec-csp/#strict-dynamic-usage
                    let creator_trusted = args.get(2).is_some_and(|value| value == "1");
                    // 刀cspmeta：wire arg 3 = parser-inserted 快照（document.write
                    // 写流产物 parse 期物化——刀sdprop2/3 同语义盖章面）。缺席 =
                    // '0' = 旧契约（动态 prepare 臂三参调用语义不变）。
                    let parser_inserted = args.get(3).is_some_and(|value| value == "1");
                    // 刀cspreport（wptfyi-network blob-url 继承族）：wire arg 4 =
                    // 帧继承政策原文槽（blob/data 载荷文档政策容器继承——shim
                    // Face B 快照落 doc 槽透传）。在场走即席解析判定（jsnav3
                    // `__zwCspJsUrlAllowed` 第 2 参先例同构——单文档通道主
                    // SecurityContext 无帧政策）；缺席维持主窗政策链旧形零变化
                    //（srcdoc 段主窗政策同源语义保持）。
                    let frame_policy_raw = args.get(4).map(String::as_str).unwrap_or("");
                    let violation = if !frame_policy_raw.is_empty() {
                        let hash_slice: Vec<&str> = hash.as_deref().into_iter().collect();
                        let policies = vec![(
                            zero_security::ContentSecurityPolicy::parse(frame_policy_raw),
                            frame_policy_raw.to_string(),
                        )];
                        csp_inline_ctx.check_script_in(
                            &policies,
                            nonce_opt,
                            &hash_slice,
                            None,
                            parser_inserted,
                            creator_trusted,
                        )
                    } else {
                        csp_inline_ctx.check_script(nonce_opt, hash.as_deref(), None, parser_inserted, creator_trusted)
                    };
                    match violation {
                        None => "1".to_string(),
                        Some(violation) => {
                            // 刀spvsmp（script-sample 族）：sample 段随打包（'0\x1f' 打包
                            // 可选第 5 段）——CSP3 §create-violation-for-inline-script：
                            // 政策含 'report-sample' 时取执行体前 40 字符，否则空串
                            //（script-sample / script-sample-no-opt-in 断言面）。
                            let wants_sample = violation
                                .original_policy
                                .split_whitespace()
                                .any(|t| t.trim_end_matches(';') == "'report-sample'");
                            let sample = if wants_sample {
                                code.chars().take(40).collect::<String>()
                            } else {
                                String::new()
                            };
                            format!(
                                "0\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
                                violation.effective_directive, violation.original_policy, violation.blocked_uri, sample
                            )
                        }
                    }
                }),
            );
            // 刀sdprop2：module 动态臂 script-src 检查桥（shim part03 `_msArm355`
            // 臂首调用——appendChild/document.write 形 module script 元素取回走
            // `__zw_compile_module` host 通道，不经 classic script lane fetch，此前
            // 零 CSP 检查点）。返 '1' 放行；阻止返打包违规
            // `"0\u{1f}<directive>\u{1f}<policy>\u{1f}<blockedURI>"`（与 inline 桥同
            // 契约），shim 侧入 setTimeout(0) FIFO 派发＋module fail 臂（error 事件）。
            // 无政策时 check_script 返 None 恒放行（零路径变化）。
            // https://w3c.github.io/webappsec-csp/#directive-script-src-elem
            let csp_module_ctx = self.security_context.clone();
            let csp_module_page_url = self.page_url_wire.clone();
            sandbox.register_callback(
                "__zwCspScriptSrcCheck",
                Box::new(move |args: &[String]| -> String {
                    let nonce = args.first().map(String::as_str).unwrap_or("");
                    let url = args.get(1).map(String::as_str).unwrap_or("");
                    let parser_inserted = args.get(2).is_some_and(|value| value == "1");
                    let creator_trusted = args.get(3).is_some_and(|value| value == "1");
                    let nonce_opt = if nonce.is_empty() { None } else { Some(nonce) };
                    let base_url = csp_module_page_url.lock().map(|url| url.clone()).unwrap_or_default();
                    let abs = zero_engine::resolve_document_url(&base_url, url);
                    match csp_module_ctx.check_script(nonce_opt, None, Some(&abs), parser_inserted, creator_trusted) {
                        None => "1".to_string(),
                        Some(violation) => format!(
                            "0\u{1f}{}\u{1f}{}\u{1f}{}",
                            violation.effective_directive, violation.original_policy, violation.blocked_uri
                        ),
                    }
                }),
            );
            // 刀rpjsnav：javascript: URL 导航求值 CSP 门（shim `_navAnchorNavigate`
            // javascript: 臂调用——锚激活共享面）——`check_javascript_url` 导航型
            // inline 判定（hash 需 'unsafe-hashes' 在场放行、nonce 不适用导航面；
            // hash 输入＝整条 URL 串含 scheme 前缀——语料 'sha256-l0Wx...' =
            // sha256("javascript:navigated();")）。返 '1' 放行；阻止返打包违规
            // `"0\u{1f}<directive>\u{1f}<policy>\u{1f}<blockedURI>"`（与 inline 桥同
            // 契约），shim `__zwAttrSpvFromPacked` setTimeout(0) FIFO 派发。无政策
            // 恒放行（零路径变化）。
            // https://html.spec.whatwg.org/multipage/nav-history-apis.html#javascript-protocol
            // https://w3c.github.io/webappsec-csp/#should-block-inline
            let csp_jsurl_ctx = self.security_context.clone();
            sandbox.register_callback(
                "__zwCspJsUrlAllowed",
                Box::new(move |args: &[String]| -> String {
                    let url = args.first().map(String::as_str).unwrap_or("");
                    // 刀jsnav3：第 2 参＝帧政策原文（javascript: 导航继承发起帧
                    // 政策容器——window_location 族子窗 meta 政策槽透传）。在场走
                    // 即席解析判定（`__zwCspFrameCheck` 同形——单文档通道主
                    // SecurityContext 无帧政策）；缺席维持主窗政策链旧形零变化。
                    // 判定语义同 `check_javascript_url`：hash 输入＝整条 URL 串、
                    // 'unsafe-hashes'+hash 放行、directive 口径 script-src-elem。
                    let frame_policy_raw = args.get(1).map(String::as_str).unwrap_or("");
                    if !frame_policy_raw.is_empty() {
                        let hash = zero_security::csp::script_hash_sha256_base64(url);
                        let policy = zero_security::ContentSecurityPolicy::parse(frame_policy_raw);
                        if !policy.is_javascript_url_allowed(Some(&hash)) {
                            let wants_sample = frame_policy_raw
                                .split_whitespace()
                                .any(|t| t.trim_end_matches(';') == "'report-sample'");
                            let sample = if wants_sample {
                                url.chars().take(40).collect::<String>()
                            } else {
                                String::new()
                            };
                            return format!(
                                "0\u{1f}{}\u{1f}{}\u{1f}inline\u{1f}{}",
                                policy.effective_script_directive(),
                                frame_policy_raw,
                                sample
                            );
                        }
                        return "1".to_string();
                    }
                    match csp_jsurl_ctx.check_javascript_url(url) {
                        None => "1".to_string(),
                        Some(violation) => {
                            // 刀spvsmp（script-sample 族 iframe javascript: 腿）：sample =
                            // URL 串原文前 40 字符（CSP3 §create-violation-for-javascript-url
                            // ——语料断言 sample 即完整 src 串，'report-sample' 门控）。
                            let wants_sample = violation
                                .original_policy
                                .split_whitespace()
                                .any(|t| t.trim_end_matches(';') == "'report-sample'");
                            let sample = if wants_sample {
                                url.chars().take(40).collect::<String>()
                            } else {
                                String::new()
                            };
                            format!(
                                "0\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
                                violation.effective_directive, violation.original_policy, violation.blocked_uri, sample
                            )
                        }
                    }
                }),
            );
            // s250：__zw_compile_inline_module（动态内联 module prepare）——shim 动态
            // 插入 type=module 内联脚本（s109 FIXME 收口）按静态面同链编译：属性校验
            //（s105）→ 静态 import 收集（s107 带属性）→ 依赖图递归（is_dep=true，s103
            // 失败分类）→ 入口 IIFE。契约五态（\u{1f} 分隔，shim 按态分派事件）：
            //   ""               依赖图取回失败（网络错误 → 元素 fire error）
            //   "1\u{1f}"        依赖 specifier 解析失败（静态面 ② 同判——元素 fire
            //                    load；window TypeError 报告动态面未建模 FIXME）
            //   "2\u{1f}<msg>"   属性校验违例（静态面 s105 同判——window 报告 + 元素
            //                    fire load、体不执行；报告 ctor 保真动态面 FIXME）
            //   "3\u{1f}<msg>"   链接失败（s381——缺导出/图链接错，静态面 s102 同判：
            //                    window 报 SyntaxError + 元素 fire load、体不执行）
            //   "1\u{1f}<iife>"  编译成功（shim eval 求值；内联模块不 fire load/error）
            // 入口键 = `{parent}#!zw-dyn-inline`（s94 内联缓存键同形——模块体相对
            // import 的解析基不变；跨调用无 memoization，每次插入为独立模块记录）。
            // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
            // s413：声明式 CSS module map 捕获（Arc clone——move 闭包 'static）。
            let decl_inline = std::sync::Arc::clone(&decl_css_modules);
            // 刀k437：运行时 import map 共享槽第四消费方——流式/动态插入的
            // importmap 型脚本先经 __zwRegisterImportmap 入槽，其后 drain 的
            // inline module 编译（依赖收集 resolve_registered_specifier 与入口
            // transform 同一 registry）按调用时点快照读槽，同任务后续 import
            // 即可见（刀㊽ 三 resolver 同形）。旧形全新 registry 无 map：`#` 裸
            // 说明符 map 阶段 Miss 落 parent join 取回失败 → 元素 fire error、
            // 模块体不执行（stream-html-defer-async test4 双子测 Timeout 形）。
            // https://html.spec.whatwg.org/multipage/webappapis.html#resolve-a-module-specifier
            let map_inline = std::sync::Arc::clone(&runtime_import_map);
            sandbox.register_callback(
                "__zw_compile_inline_module",
                Box::new(move |args| {
                    let body = args.first().map(String::as_str).unwrap_or("");
                    let parent = args.get(1).map(String::as_str).unwrap_or("about:blank");
                    if body.is_empty() {
                        return String::new();
                    }
                    if let Err(e) = zero_script_sandbox::validate_static_import_attributes(body) {
                        return format!("2\u{1f}{}", e.message);
                    }
                    let specs = zero_script_sandbox::extract_static_module_imports_with_attributes(body);
                    let mut registry = zero_script_sandbox::ModuleRegistry::new();
                    // 刀k437：空槽不入册（is_empty 门）——无动态 importmap 页面
                    // 保持 registry 无 map 的既有解析形态零漂移。
                    let map_snapshot = map_inline.lock().map(|g| g.clone()).unwrap_or_default();
                    if !map_snapshot.is_empty() {
                        registry.set_import_map(map_snapshot);
                    }
                    let mut visited = std::collections::HashSet::new();
                    for (spec, type_attr) in &specs {
                        match collect_module_deps_recursive(
                            &fetcher_inline_module,
                            parent,
                            spec,
                            true,
                            type_attr.as_deref(),
                            // s413：声明式 CSS module map 同源命中（动态插入内联
                            // module 的静态 import 同免 fetch）。
                            &decl_inline,
                            // s268：动态插入内联 module 无元素策略属性——doc 默认链
                            // 回落（同动态 import 面）。
                            None,
                            // s338：动态插入 module 无元素 credentials 上下文——
                            // same-origin 缺省（语料无钉面）。
                            None,
                            &mut registry,
                            &mut visited,
                        ) {
                            Ok(()) => {}
                            Err(ModuleGraphFailure::DepResolution) => return "1\u{1f}".to_string(),
                            Err(_) => return String::new(),
                        }
                    }
                    let entry = format!("{parent}#!zw-dyn-inline");
                    registry.register(&entry, body);
                    match zero_script_sandbox::compile_dependency_iife(&entry, &registry) {
                        Ok(iife) => format!("1\u{1f}{iife}"),
                        // s381（html-semantics）：链接失败（缺导出/图链接错）单列态 ③——
                        // spec fetch 成功后的失败类，window 报 SyntaxError + 元素照常
                        // fire load（仅网络级取回失败才元素 error，s102 静态面同判）。
                        // 旧版折叠进空态按网络错误处理（元素 fire error 不冒泡），动态
                        // 插入 module 的实例化失败从不达 window（instantiation-error-8
                        // 第二相根因）。
                        // https://html.spec.whatwg.org/multipage/webappapis.html#run-a-module-script
                        Err(zero_script_sandbox::ScriptError::CompileError(msg)) => {
                            format!("3\u{1f}{msg}")
                        }
                        Err(_) => {
                            tracing::warn!("compile dynamic inline module (parent {parent})");
                            String::new()
                        }
                    }
                }),
            );
            // s90：__zwSwapImportReferrer——inline/反射事件处理器求值窗换基
            //（shim 侧 _zwCallHandlerDocBase 调用：求值时刻文档基 URL 进 referrer
            // 槽位，finally 换回，零外溢）。s92：__zwSwapImportNonce 同形——事件
            // 处理器窗换 None（不继承 nonce）、字符串 timer fire 窗换注册期捕获值。
            sandbox.register_dynamic_import_referrer_swapper();
            sandbox.register_dynamic_import_nonce_swapper();
        }

        // DOM shim 只注入一次（重复执行会重置 _nodeMap 丢失监听器）；含安装后 viewport
        // 真值同步（见 `ensure_js_shim`）——两处安装点收敛到同一 helper。
        self.ensure_js_shim()?;
        // s108：strict 首错聚合——内联 classic 体抛错记录后继续执行后续脚本（真浏览器
        // 语义：script 元素相互独立，一个抛错其余照跑；旧行为整页 abort 使其后的
        // onload 赋值等独立脚本不执行——execution-timing 143 的 onload 断言因此挂
        // pending）。循环末聚合返回 Err：runner 层 declared==0 维持短路防假绿不变，
        // declared>0 放行收集（uncaught exception 不降级 test status）。
        // https://html.spec.whatwg.org/multipage/webappapis.html#report-the-error
        let mut first_strict_error: Option<String> = None;
        // s349（html-semantics M2 切片 349）：解析交付集预盖章——spec already-started
        // 在 prepare（parser 遇到元素）即置位，求值被「a style sheet that is blocking
        // scripts」推迟不改变该事实。页面脚本阶段起点把交付索引表穿沙箱，shim 按索引
        // 盖 `_zwParserDelivered[sel]`（part06 __zw_stamp_parser_scripts）——script0
        // 在样式表等待窗内被改写 textContent 时，s109 childList 触发臂按已交付拦截，
        // 不按 LIVE 文本重 prepare（script-text-modifications 双案）。索引与
        // currentScript 同号空间（全 script 元素文档序，extract_page_scripts_sched
        // 透传）。best-effort：盖章失败只重开等待窗触发面，不中止脚本阶段。与
        // `_zwScriptStarted` 分表——s110 async getter 的执行事实臂（sc2 执行前读
        // false、122 reinsert 前读真）不被预盖章污染。
        // s365（html-semantics M2 切片 365）：交付水位线复位——持久沙箱跨文档存活
        //（R5182-D1 同源），上一文档的 ceiling/序号键表不得落穿。-1 = 门未激活
        //（枚举全量视图）；键表由下方 stamp 入口在本阶段起点重建（ceiling 未激活
        // 时枚举=全量，序号对应正确）。复位必须先于 stamp——stamp 建表在后，
        // 顺序颠倒会把新表清回 null（门 fail-open 退化为全量视图）。
        // s366：写面 excess `</script>` 消费记账同步复位（`__zwParserConsumed`
        // 序号 = 前缀源表，写面 part06 `__zwParserConsumeExcess` 记、交付循环
        // 逐脚本探测消费——跨文档残留会使新文档同序号脚本误以前缀源投递）。
        let _ = self.js_sandbox.as_mut().map(|sb| {
            sb.execute(
                "globalThis.__zwParseCeiling = -1; globalThis.__zwParseScriptSelMap = null; \
                            globalThis.__zwParserConsumed = null; \
                            globalThis.__zwScParseHold = true;",
            )
        });
        // 刀k493：解析期 multiple 门置位——shim multiple 模式 sc 更新在 hold 期只入
        // 欠账（`__zwScParseHold`，part03 `_zwScParseHoldOn`），deferred 相位入口／
        // 下方交付毕清水位线调 `__zwScParsePhaseEnd()` 施放 clone-all。spec 解析期
        // sc 停更、解析完施 clone-all（selectedcontent multiple 语义）；hold 在宿主
        // 复位点统一置位，跨文档残留同点复位。旧 shim（无该全局消费）零影响。
        // https://html.spec.whatwg.org/multipage/form-elements.html#the-select-element
        // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
        if !scripts.is_empty() {
            let stamp_js = format!(
                "if(typeof globalThis.__zw_stamp_parser_scripts==='function')\
                 globalThis.__zw_stamp_parser_scripts([{}]);",
                scripts.iter().map(|(_, i)| i.to_string()).collect::<Vec<_>>().join(",")
            );
            let _ = self.js_sandbox.as_mut().map(|sb| sb.execute(&stamp_js));
        }
        // s355（html-semantics M2 切片 355）：交付排水门置位——页脚本交付循环期间
        // 动态插入的 classic/module src 脚本由 shim gate 挂起（part03 s355 臂），
        // 循环毕 flush 发起。spec 动态 src 取回为异步任务，让后于 parser 交付窗
        // 内后继脚本（051 alt B：count-script-tags.js 在 inline#2 后执行；
        // module 同门——execorder dynamic async-ordered 的 FIFO 交错序）。
        // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
        let _ = self
            .js_sandbox
            .as_mut()
            .map(|sb| sb.execute("globalThis.__zwDeliveryDrainActive = true;"));
        let mut deferred_phase_cleared = blocking_count == 0;
        let total_scripts = scripts.len();
        for (script_pos, (script, script_index)) in scripts.into_iter().enumerate() {
            // 刀k324（wptfyi-html）：head 写流源码尾合并抑制——会话臂接管页（writer
            // 后源尾切片已发布）把 writer 之后的解析脚本裁出投递循环（spec 解析位
            // 执行后 tokenizer 停驻，其后源随解析流继续——尾合并重解析替代执行，
            // 不裁则断言脚本双执行 async_test done() ×2 FAIL）。u32::MAX = 无抑制
            //（写流非接管页零变化）；抑制界在 writer 执行期由会话臂置放。
            if script_index >= zero_engine::js_dom_bridge::docwrite_session_suppress_threshold() as usize {
                continue;
            }
            // 刀k493：末脚本投递前施放解析期 multiple sc 欠账——testharness 语料页
            // 的动态测试体（fragment 解析即克隆、同步断言）在末脚本 execute 末微任务
            // 泵内运行，释放必须先于末脚本执行；解析期读点（multiple-parsing 的
            // const 捕获）全在前序脚本不受影响。deferred 尾槽同点覆盖（deferred
            // 脚本属 the-end 后相位，先施放语义正确）。幂等：deferred 清点臂与交付
            // 毕清点重入时 hold 已 false、欠账已空，零行为差。无 shim/旧 shim（无
            // 钩子）typeof 守卫静默。
            // https://html.spec.whatwg.org/multipage/form-elements.html#the-select-element
            if script_pos + 1 == total_scripts {
                let _ = self.js_sandbox.as_mut().map(|sb| {
                    sb.execute(
                        "if (typeof globalThis.__zwScParsePhaseEnd === 'function') \
                         globalThis.__zwScParsePhaseEnd();",
                    )
                });
            }
            // s365：阻塞交付窗逐脚本前推水位线（shim 侧单调取 max——s106 end-tag 序
            // 执行时祖先脚本文档序小于已执行的子脚本，ceiling 不回退）；进入 deferred
            // 尾（the-end 相位，全文档已解析）清 -1。非阻塞探测/事件枚举在门内取
            // 已交付前缀视图（052：外链脚本执行时 getElementsByTagName('script') 不得
            // 含其后内联脚本）。
            // https://html.spec.whatwg.org/multipage/parsing.html#script-parser-executing
            if script_pos < blocking_count {
                let _ = self.js_sandbox.as_mut().map(|sb| {
                    sb.execute(&format!(
                        "globalThis.__zwParseCeiling = (typeof globalThis.__zwParseCeiling === 'number' \
                         && globalThis.__zwParseCeiling > {script_index}) ? globalThis.__zwParseCeiling : {script_index};"
                    ))
                });
            } else if !deferred_phase_cleared {
                deferred_phase_cleared = true;
                // 刀k493：deferred 相位入口（the-end，全文档已解析）——施放解析期
                // multiple sc 欠账（clone-all）后清水位线；无 shim/旧 shim（无钩子）
                // typeof 守卫静默。
                let _ = self.js_sandbox.as_mut().map(|sb| {
                    sb.execute(
                        "if (typeof globalThis.__zwScParsePhaseEnd === 'function') \
                         globalThis.__zwScParsePhaseEnd(); \
                         globalThis.__zwParseCeiling = -1; // VIa: release 回启",
                    )
                });
            }
            self.drain_async_navigation_callbacks_until_idle(std::time::Duration::from_millis(50));
            // security-hardening M3：外链 script Mixed Content 检查点（阻塞型——HTTPS
            // 页面 HTTP 脚本不执行；HSTS 预载域 HTTP 脚本升级 HTTPS 后执行，
            // `mc_script_fetch_src` 携升级 URL 给 fetch 面）。内联脚本非混合内容不受检。
            // spec https://w3c.github.io/webappsec-mixed-content/#should-block-fetch。
            // s336（报告位置保真）：filename=script src——外链按 src 绝对化；data:
            // 为绝对形原样；取回内联页（runner 投递）用 inlined_src 原始 URL
            //（spec report the exception 的 source 面取脚本 settings base URL——
            // 内联脚本即页面 URL，data-url 断言 url 非空非 'Script error.'）。
            let strict_report_src: Option<String> = match &script {
                zero_engine::pipeline::PageScript::External(src)
                | zero_engine::pipeline::PageScript::ExternalModule { src, .. } => Some(resolve_document_url(
                    self.current_url.as_deref().unwrap_or("about:blank"),
                    src,
                )),
                _ => script_csp_info
                    .get(script_index)
                    .and_then(|info| info.inlined_src.clone())
                    .map(|src| {
                        // 刀㊺c（wptfyi-dom s10k53）：s367 同款双形态归一——runner 投递
                        // data-inline = 语料根相对裸路径，页相对解析 → 页目录下再拼一级
                        // case_dir = sourceURL 路径翻倍（S3 违规位置 sourceFile 断言
                        // 实证：期望 .../trusted-types/support/x.js 实测 doubled）。
                        // 取回内联页（绝对 URL 形）原样解析。刀k269 S11：data: src
                        //（runner s247 内联投递保留原文）是绝对 URL 形，不加 `/` 前缀——
                        // 加前缀后被当根相对路径 join 到页面 base
                        //（compile-error-data-url 钉面：filename 期望原样
                        // `data:text/javascript,…`，实测 `https://wpt.test/data:…%7B%7D`）。
                        // https://html.spec.whatwg.org/multipage/webappapis.html#report-the-exception
                        let normalized = if src.contains("://") || src.starts_with('/') || src.starts_with("data:") {
                            src
                        } else {
                            format!("/{src}")
                        };
                        resolve_document_url(self.current_url.as_deref().unwrap_or("about:blank"), &normalized)
                    }),
            };
            let mc_script_fetch_src: Option<String> = if self.config.mixed_content_enforcement {
                let external_src = match &script {
                    zero_engine::pipeline::PageScript::External(src)
                    | zero_engine::pipeline::PageScript::ExternalModule { src, .. } => Some(src.as_str()),
                    _ => None,
                };
                match external_src {
                    Some(src) => {
                        let base = self.current_url.as_deref().unwrap_or("about:blank");
                        let abs = resolve_document_url(base, src);
                        match self.security_context.check_resource_url(&abs, "script") {
                            ResourceCheckResult::Allow => None,
                            ResourceCheckResult::Upgraded(upgraded) => Some(upgraded),
                            ResourceCheckResult::Blocked(reason) => {
                                tracing::warn!("mixed content blocked script {abs}: {reason}");
                                continue;
                            }
                        }
                    }
                    None => None,
                }
            } else {
                None
            };
            // security-hardening M2-s1：CSP script 检查点（decision 先于 sandbox 借用
            // 计算，避免双重 self 借用）。被阻止的脚本跳过执行，并在其 script 元素上
            // 派发 securitypolicyviolation（元素缺失回落 document）。runner 基础设施
            // 脚本（data-zw-harness——投递形态差异，非页面内容）豁免检查、照常执行；
            // 投递内联页面脚本（data-zw-inlined + data-inline 原始 src，s261）不豁免
            // ——按原始 src 走外链 URL 检查路径（真浏览器对外链脚本的源匹配语义），
            // 不按内联 hash 路径误判。
            // 刀cspmeta：meta 插入点作用域豁免（CSP3 §meta-element）——meta 前
            // 解析的 parser-inserted script 不受该 meta 政策约束，照常执行（
            // default-src/default-src-inline-blocked 判据面：meta 前 SPV listener
            // 注册 inline 必须放行）。旗标表空/缺位 = 无 meta 或非 enforcement
            // 路径，恒不豁免。
            // https://www.w3.org/TR/CSP3/#delivery-html-meta-element
            // 刀rpscr：enforce＋RO 双面判定——门条件含 RO 快照面（RO-only 页
            // enforce 政策缺席时 RO 判定照走；enforce 判定对空政策恒 None 无害）。
            let (csp_violation, ro_script_violation) = if (csp_active || !script_ro_csp_policies.is_empty())
                && !script_csp_info.get(script_index).is_some_and(|i| i.zw_harness)
                && !script_before_csp_meta.get(script_index).copied().unwrap_or(false)
            {
                let info = script_csp_info.get(script_index);
                // 刀nonceable：CSP3 §6.7.3.1 is-element-nonceable——任一属性名/值
                // 含 ASCII 大小写不敏感 `<script`/`<style`/`<link` 的 script 元素
                // nonce 源不采信（传 None），nonce-only 政策下照常阻断 + SPV 派发
                //（non-nonceable-elements 语料判据：scriptTest1-9 须不执行）。
                let nonce = info.and_then(|i| if i.nonce_poisoned { None } else { i.nonce.as_deref() });
                let external_src = match &script {
                    zero_engine::pipeline::PageScript::External(src)
                    | zero_engine::pipeline::PageScript::ExternalModule { src, .. } => Some(src.as_str()),
                    _ => None,
                };
                // s261：内联投递页面脚本按 data-inline 原始 src 检查（外链语义面）。
                // 刀㊺c：s367 同款双形态归一——runner 投递 = 语料根相对裸路径 →
                // root-absolute（页相对解析使检查 URL 路径翻倍）；页相对外链 src
                // 原样（真 attr 形已按文档基正确）。
                let inlined_src = info.and_then(|i| i.inlined_src.as_deref()).map(|src| {
                    // data: src 豁免同上方 k269 S11 形（刀cspattr：s261 归一漏
                    // data: 面——`/`+ 前缀把 data: src join 成同源路径 URL，
                    // `script-src 'self'` 恰匹配＝script-src-1_10 data: 脚本逃检）。
                    if src.contains("://") || src.starts_with('/') || src.starts_with("data:") {
                        src.to_string()
                    } else {
                        format!("/{src}")
                    }
                });
                match external_src.or(inlined_src.as_deref()) {
                    Some(src) => {
                        let base = self.current_url.as_deref().unwrap_or("about:blank");
                        let abs = resolve_document_url(base, src);
                        // 刀sridom：外链 integrity 属性作 CSP hash 候选（CSP3
                        // §match-element-to-source-list integrity 放行道，外链无须
                        // 取回响应体）——候选 = metadata 全部 parsed 表达式（SRI
                        // grammar：空白分隔 `alg-b64`，unsupported 算法解析期丢弃，
                        // 空候选 = 无放行道落 URL 源匹配）。
                        // https://w3c.github.io/webappsec-csp/#match-element-to-source-list
                        // https://w3c.github.io/webappsec-sri/#integrity-metadata
                        let integrity_hashes = info
                            .and_then(|i| i.integrity.as_deref())
                            .map(integrity_hash_candidates)
                            .unwrap_or_default();
                        // 静态解析/script 单元＝parser-inserted（document.write 注入
                        // 同形）；无创建者执行栈。strict-dynamic 分支落 nonce/丢弃
                        // 语义（刀sdprop）。
                        // 刀mpre：modulepreload 信任传递——CSP3 strict-dynamic 判据
                        // 页：parser-inserted module src 与本页 rel=modulepreload
                        // href 精确同 URL → 进入 module map，放行；generic
                        // `preload as=script`（classic fetch，不产 module map 条目）
                        // 与异 URL modulepreload 不放行。放行形走既有 creator 传播
                        // 通道（parser_inserted=false + creator_trusted=true 仅被
                        // strict-dynamic 分支消费，非 strict-dynamic 政策零扰动）。
                        // FIXME：静态 link 的取回/解析面未实现（s124 动态插入臂有
                        // fetch 触发，静态 parse link 无）——信任判定纯 URL 匹配。
                        // https://html.spec.whatwg.org/multipage/links.html#link-type-modulepreload
                        // https://w3c.github.io/webappsec-csp/#strict-dynamic-usage
                        // href 归一：link 元素投递原文承载（相对/根相对/绝对均按
                        // 文档基解析——与 script 检查面 abs 同链），不走 data-inline
                        // 的语料根相对 `/` 前缀形（link 无投递改写，前缀即异 URL）。
                        let modulepreload_trusted = matches!(
                            &script,
                            zero_engine::pipeline::PageScript::InlineModule(_)
                                | zero_engine::pipeline::PageScript::ExternalModule { .. }
                        ) && modulepreload_urls
                            .iter()
                            .any(|href| resolve_document_url(base, href) == abs);
                        let violation = self.security_context.check_script_hashes(
                            nonce,
                            &integrity_hashes,
                            Some(&abs),
                            !modulepreload_trusted,
                            modulepreload_trusted,
                        );
                        // 刀rpscr：RO 判定——enforce 放行时按 RO 快照同构再判，违规
                        // 仅上报不执法（消费侧 disposition='report' 派发后照常执行）。
                        // FIXME(approx)：enforce 亦阻的真浏览器双事件面（enforce +
                        // report 各一）未实现——现语料「enforce 阻＋RO 判据」零页，
                        // 判据页 enforce 全放行无差异面。
                        let ro_violation = if violation.is_none() && !script_ro_csp_policies.is_empty() {
                            self.security_context.check_script_report_only_with_meta_policies(
                                &script_ro_csp_policies,
                                nonce,
                                &integrity_hashes,
                                Some(&abs),
                                true,
                                false,
                            )
                        } else {
                            None
                        };
                        (violation, ro_violation)
                    }
                    None => {
                        // 内联 hash（CSP source-list hash matching：hash 源 = 元素
                        // child text content 原文，不做 trim；s349
                        // script-text-modifications-csp 语料 pin = 含首换行原文摘要
                        // 实证——旧口径对 trim 后执行体摘要使带缘空白/多行内联恒失配
                        // 误阻。提取侧执行体为 trim 后文本（JS 语义等价），hash 源取
                        // csp_info.raw_text 原文；单行脚本 trim==raw，既有案零漂移）。
                        // https://w3c.github.io/webappsec-csp/#source-list-hash-matching-algorithm
                        // https://html.spec.whatwg.org/multipage/scripting.html#prepare-a-script
                        let is_inline = matches!(
                            &script,
                            zero_engine::pipeline::PageScript::Inline(_)
                                | zero_engine::pipeline::PageScript::InlineModule(_)
                        );
                        // hash 候选按 CSP3 §source-list-hash-matching 三算法族全算
                        //（刀cspwild-hashalg：语料 scripthash-case-insensitive /
                        // scripthash-base64url 政策 sha256/sha384/sha512 各源对应不同
                        // script——旧单 sha256 候选使 sha384/sha512 放行面恒失配误拦
                        // 4/6 script）。输入 = raw_text 原文（含缘空白，上方 s349 口
                        // 径）；style_hash_base64 三算法泛化 helper 复用（style 面
                        // M2-s3 同底座）。
                        // https://www.w3.org/TR/CSP3/#source-list-hash-matching
                        let hashes: Vec<String> = if is_inline {
                            script_csp_info
                                .get(script_index)
                                .and_then(|info| info.raw_text.as_deref())
                                .filter(|text| !text.is_empty())
                                .map(|text| {
                                    ["sha256", "sha384", "sha512"]
                                        .iter()
                                        .map(|alg| zero_security::csp::style_hash_base64(alg, text))
                                        .collect()
                                })
                                .unwrap_or_default()
                        } else {
                            Vec::new()
                        };
                        let hash_refs: Vec<&str> = hashes.iter().map(String::as_str).collect();
                        let violation = self
                            .security_context
                            .check_script_hashes(nonce, &hash_refs, None, true, false);
                        // 刀rpscr：RO 判定同外链臂（enforce 放行前提——见上 FIXME）。
                        let ro_violation = if violation.is_none() && !script_ro_csp_policies.is_empty() {
                            self.security_context.check_script_report_only_with_meta_policies(
                                &script_ro_csp_policies,
                                nonce,
                                &hash_refs,
                                None,
                                true,
                                false,
                            )
                        } else {
                            None
                        };
                        (violation, ro_violation)
                    }
                }
            } else {
                (None, None)
            };
            let sandbox = self.js_sandbox.as_mut().expect("js sandbox");
            // s152（html-semantics M2 切片 152）：静态 link rel=stylesheet 文档序交错
            // 触发——parser 流物化的 link 不经动态 mutation 臂（part01 只覆盖运行期
            // 插入），静态树 link 零 fetch 零 load/error 事件。spec 的 script-blocking
            // stylesheet 只阻塞文档序位于其后的 pending parsing-blocking script，故每
            // 脚本体求值前按序号触发其之前的静态 link（v1「全部脚本前一次触发全部
            // link」推迟了 link 之前的 var 声明 script，onerror 内 t.step 撞
            // ReferenceError——WPT link-{error,load}-fired-before-scripting-unblocked
            // 判式面）。独立 execute：`__zw_fetch` 同步契约 + fetch promise 微任务同
            // 求值清空 → load/error 先于本脚本体 fire（__zw_begin_script 与体同求值
            // 不可用）。序号与 shim getElementsByTagName('script') 文档序在册对齐
            //（extract_page_scripts_indexed 过滤前递增口径）。幂等：shim 侧交错表
            // 单次建表 + fired 前缀游标单调推进。
            // FIXME(compat): 交错表为首次调用时的快照，脚本执行期动态插入 link/script
            // 的序移未追踪；CSP/混合内容拦截 script 的序号仍占位（游标随下一执行脚本
            // 补齐触发，仅触发时机提前，无漏触发）。
            // https://html.spec.whatwg.org/multipage/scripting.html#prepare-a-script
            // https://html.spec.whatwg.org/multipage/semantics.html#the-link-element
            let scan_js = format!(
                "if (typeof globalThis._zwStylesheetStaticScanUpto === 'function') \
                 globalThis._zwStylesheetStaticScanUpto({idx});",
                idx = script_index
            );
            let _ = sandbox.execute(&scan_js);
            if let Some(violation) = csp_violation {
                let document_uri = self.current_url.clone().unwrap_or_else(|| "about:blank".to_string());
                // 刀nonceline：line/column 只对真内联形态取位置表——CSP3
                // §create-violation-for-global 第 2 步（「正在执行脚本且可提取」才
                // 设置）：内联阻断时 = 内容首字符文档行列；外链 script 的阻断发生
                // 在取回门（create-violation-for-request 路径，无脚本在执行）→
                // 行列保持 0（Chrome 同形；nonce-enforce-blocked 外链臂按
                // e.lineNumber 假值走 blockedURI URL 分支）。runner 投递把外链页
                // 脚本内联化（data-zw-inlined，s261——检查路径按 inlined_src 原始
                // src 走同一外链 URL 门），违规面同取回门 → 与外链同 (0,0)；判据
                // 与上方检查分支 external_src.or(inlined_src) 对齐，不用枚举形
                //（solo111 判例：投递形态枚举 = Inline，行号断言 75 误入内联分支）。
                // https://w3c.github.io/webappsec-csp/#create-violation-for-global
                let inline_sementics = matches!(
                    &script,
                    zero_engine::pipeline::PageScript::Inline(_) | zero_engine::pipeline::PageScript::InlineModule(_)
                ) && script_csp_info
                    .get(script_index)
                    .is_none_or(|i| i.inlined_src.is_none());
                let (line, column) = if inline_sementics {
                    script_positions.get(script_index).copied().unwrap_or((0, 0))
                } else {
                    (0, 0)
                };
                let snippet = script_dispatch_securitypolicyviolation(
                    script_index,
                    &document_uri,
                    &violation.effective_directive,
                    &violation.original_policy,
                    &violation.blocked_uri,
                    line,
                    column,
                    None,
                    0,
                    None,
                );
                let _ = sandbox.execute(&snippet);
                continue;
            }
            // 刀rpscr：RO 违规消费——disposition='report' 派发后**不 continue**
            //（RO 只上报不执法，脚本照常执行；派发位 = spec 违规生成点「run a
            // script」门前，体执行前上报）。
            // https://www.w3.org/TR/CSP3/#report-violation
            if let Some(violation) = ro_script_violation {
                let document_uri = self.current_url.clone().unwrap_or_else(|| "about:blank".to_string());
                // 刀nonceline：外链语义面（枚举外链或 s261 投递内联化）行列保持 0
                // （同上 enforce 面——§2.4.1 第 2 步「正在执行脚本」约束对 RO 违规
                // 生成点同构）。
                let inline_sementics = matches!(
                    &script,
                    zero_engine::pipeline::PageScript::Inline(_) | zero_engine::pipeline::PageScript::InlineModule(_)
                ) && script_csp_info
                    .get(script_index)
                    .is_none_or(|i| i.inlined_src.is_none());
                let (line, column) = if inline_sementics {
                    script_positions.get(script_index).copied().unwrap_or((0, 0))
                } else {
                    (0, 0)
                };
                let snippet = script_dispatch_securitypolicyviolation_report(
                    script_index,
                    &document_uri,
                    &violation.effective_directive,
                    &violation.original_policy,
                    &violation.blocked_uri,
                    line,
                    column,
                    None,
                    0,
                    None,
                );
                let _ = sandbox.execute(&snippet);
            }
            // s349（html-semantics M2 切片 349）：script-blocking stylesheet 等待窗
            // ——runner 交错扫描窗保留 trickle 延迟（part01 fetch wrapper s349 面）
            // 后，取回在飞的 media 匹配 sheet 挂起其后 pending script 求值：等待泵
            // 以 runner timer wheel（__zw_fire_due_timers，真实时钟）驱动 trickle
            // 取回发行与页面 timer（script-text-modifications 500ms 改写窗），
            // sheet settle（load/error 均在 _zwSsVisitCss settle 点计数归零）即放行。
            // spec：a style sheet that is blocking scripts 阻塞其后 parser-inserted
            // script 的求值，timer 窗照常运转。探测以 runner wheel 在场为前提
            //（非 runner 车道扫描窗折叠基线不变，计数非零亦零等待）；30s 封顶
            //（part01 trickle 上限同源）防挂死，封顶后照常求值（红而非悬）。
            // https://html.spec.whatwg.org/multipage/scripting.html#prepare-a-script
            // https://html.spec.whatwg.org/multipage/semantics.html#the-link-element
            let blocking_probe_js = "(typeof globalThis.__zwScriptBlockingSheetsPending === 'function') \
                 && (typeof globalThis.__zw_fire_due_timers === 'function') \
                 && globalThis.__zwScriptBlockingSheetsPending()";
            if sandbox
                .execute(blocking_probe_js)
                .map(|r| r.value.trim() == "true")
                .unwrap_or(false)
            {
                let wait_deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    let _ = sandbox.execute(
                        "if (typeof globalThis.__zw_fire_due_timers === 'function') \
                         globalThis.__zw_fire_due_timers();",
                    );
                    let settled = !sandbox
                        .execute(blocking_probe_js)
                        .map(|r| r.value.trim() == "true")
                        .unwrap_or(true);
                    if settled {
                        break;
                    }
                    if std::time::Instant::now() >= wait_deadline {
                        tracing::warn!(
                            "script-blocking stylesheet 等待封顶（30s）: {}",
                            self.current_url.clone().unwrap_or_else(|| "about:blank".to_string())
                        );
                        break;
                    }
                }
            }
            // s90（string-compilation base URL 面）：spec 脚本基 URL = 创建时刻的
            // 文档基 URL（后续 `<base>` 变更不回溯）——内联脚本用捕获表；外链经典
            // 脚本用自身 src 绝对 URL（spec 外链脚本基 URL = 自身 URL）。先于下方
            // `match script` 的 move 计算。
            // https://html.spec.whatwg.org/multipage/webappapis.html#concept-scripts-base-url
            let doc_url = self.current_url.clone().unwrap_or_else(|| "about:blank".to_string());
            let referrer = match &script {
                // 刀k576b：外链经典脚本 referrer 源 = **response URL**（fetch a classic
                // script 步 7：classic script 以 response's URL 创建；ECMA-262
                // HostLoadImportedModule 的 fetchReferrer = referencingScript 基 URL——
                // redirect.py 链先预解析），再按 mutedErrors 消毒面落 about:blank（跨源
                // no-cors 经典脚本基 URL 不暴露——base-url.sub sanitized 臂：gamma 体
                // import 相对解析拒 → dynamic import 网络错误）。真跨源严格判定的
                // runner 域形见 classic_script_base_url_sanitized 注记。
                // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-classic-script
                zero_engine::pipeline::PageScript::External(src) => {
                    let response_url = resolve_wpt_redirect_chain(&resolve_document_url(&doc_url, src));
                    if classic_script_base_url_sanitized(
                        &response_url,
                        &doc_url,
                        script_crossorigin_any.get(script_index).copied().unwrap_or(false),
                    ) {
                        "about:blank".to_string()
                    } else {
                        response_url
                    }
                }
                // s367：runner 内联投递的外链经典脚本（s261 data-inline）以**原 src 解析
                // 绝对 URL** 恢复 s88 动态 import() 解析基——classic 上下文 import() 走
                // 原生宿主回调读槽位 referrer（s88 注记），spec 的解析基准 = 调用脚本
                // 基 URL（外链脚本 = 自身 URL；ECMA-262 HostResolveImportedModule 的
                // referencingScript 基）。旧值 = 页面基：内联体相对 spec 解析到页目录
                // → 取回 404 → `Failed to fetch module`（code-cache-base-url 六子测
                // 实证；s336 同形修复只覆盖了模块 lane 的 _importMeta/依赖收集基，
                // classic 槽位面缺位）。真内联脚本（无 data-inline）维持脚本基快照
                //（spec 内联脚本基 = 文档基，零漂移）。
                // https://html.spec.whatwg.org/multipage/webappapis.html#script-settings-for-scripts
                zero_engine::pipeline::PageScript::Inline(_) => script_csp_info
                    .get(script_index)
                    .and_then(|info| info.inlined_src.as_deref())
                    .map(|src| {
                        // s336 同款双形态归一（s261/s101）：runner 语料投递 = 语料根
                        // 相对裸路径归一为 root-absolute；取回内联页 = 绝对 URL 原样解析。
                        let normalized = if src.contains("://") || src.starts_with('/') {
                            src
                        } else {
                            &format!("/{src}")
                        };
                        resolve_document_url(&doc_url, normalized)
                    })
                    .unwrap_or_else(|| {
                        script_bases
                            .get(script_index)
                            .cloned()
                            .unwrap_or_else(|| doc_url.clone())
                    }),
                _ => script_bases
                    .get(script_index)
                    .cloned()
                    .unwrap_or_else(|| doc_url.clone()),
            };
            // s101：外链模块静态 import 的收集基 = 模块自身绝对 URL（spec：import 语句
            // 相对 requesting module 解析，referrer 为模块自身）；内联模块基 = 页面 URL。
            // 旧版一律页面 URL——模块体在 resources/ 子目录时其相对 import 解析到页目录
            // → 取回 404 → 空存根 → 假「Module does not provide an export」编译错
            //（nomodule-set-on-external-module-script 实证；strict 下整页 abort）。
            // s336（内联投递模块解析基恢复）：runner 内联投递的外链模块（InlineModule +
            // data-inline 原始 src）以模块自身 URL 恢复解析基——内联默认基 = 页面 URL，
            // 模块体在 resources/ 子目录时动态 import() 兄弟 spec 解析到页目录 → 取回
            // 404 → TopFetch「Failed to fetch module」（microtasks/evaluation-order-3
            // 实证；order-4 TLA await import() 同根）。静态 import 面 spec 已被 runner
            // 重写为 root-absolute `/…`（s101，基无关），基恢复零漂移；动态 import()
            // 的 helper parent = _importMeta.url（= 本基），随基恢复落正确目录。
            // 真内联模块（无 data-inline）维持页面基。
            // https://tc39.es/ecma262/#sec-hostresolveimportedmodule
            // s336：外链模块错误事件按 R2944 src 键派发的判定面（独立于解析基——
            // 内联投递模块 s336 起也有解析基，但元素无 src 键，仍走文档序派发）。
            let external_module_error_face =
                matches!(&script, zero_engine::pipeline::PageScript::ExternalModule { .. });
            let module_dep_base = match &script {
                // 刀k576b：外链模块基 URL = **response URL**（fetch a single module
                // script 步 9 注：module map 以 request URL 键控、基 URL 落 response
                // URL——redirect.py 链预解析后落终跳；engine 侧记忆化键同挂本值，
                // redirect 收敛同目标的重复取回合并为一次求值，runner 世界无案面依赖
                // 该差异）。
                // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
                zero_engine::pipeline::PageScript::ExternalModule { src, .. } => {
                    Some(resolve_wpt_redirect_chain(&resolve_document_url(&doc_url, src)))
                }
                zero_engine::pipeline::PageScript::InlineModule(_) => script_csp_info
                    .get(script_index)
                    .and_then(|info| info.inlined_src.as_deref())
                    .map(|src| {
                        // data-inline 原始 src 双形态（s261/s101）：runner 语料投递 =
                        // 语料根相对裸路径（`html/…`，无 scheme 无前导斜杠——host-root
                        // join 语义），其他取回内联页 = 绝对 URL（webview.rs:4665 面，
                        // 原样解析）。裸路径归一为 root-absolute 后解析，消除页目录
                        // 双拼（probe 实证 parent=…/microtasks/html/semantics/…）。
                        let normalized = if src.contains("://") || src.starts_with('/') {
                            src
                        } else {
                            &format!("/{src}")
                        };
                        resolve_document_url(&doc_url, normalized)
                    }),
                _ => None,
            };
            // s94 附带修复（module 缓存键）：R5182 `__moduleCache` 文档级记忆化键旧一律传
            // 页面 URL——同文档第二枚 module script（内联/外链皆然）被首枚的记忆化命中
            // 短路，模块体零次求值（currentScript-null 双内联 module 定谳：testharness
            // "completed without reporting registered tests"；probe-csn-d 双纯内联最小复现）。
            // s344（module 记录键恢复）：runner 内联投递的外链模块（InlineModule +
            // data-inline）旧键 = 页面 URL 挂 ordinal 片段——同 src 多元素各持独立键，
            // 入口记忆化恒 miss，模块体逐元素重求值/重抛新错误对象（single-evaluation-1
            // 实测 this.js 求值 4 次入 log；evaluation-error/compilation-error 同对象
            // 判据全数翻转）。记录键改挂解析基 = 模块自身绝对 URL（module_dep_base），
            // 与 ExternalModule/spec module map 同 URL 同键恰好一次求值；真内联模块
            //（无 data-inline，spec 每元素独立模块记录）维持 ordinal 键（s94 语义不变）。
            // 错误/成功元素事件派发键（s336/s107）不受扰——error 臂以 external_module_
            // error_face 门控（内联投递走序号面）；load 臂（s107）刀k571 起对内联投递
            // 单元整面豁免（k269 S13 src 回灌后 src 匹配可命中投递元素，与 runner 尾片
            // /s344-r2 双发——见 s107 臂注记）。
            // https://html.spec.whatwg.org/multipage/webappapis.html#module-map
            let module_cache_key = match &script {
                zero_engine::pipeline::PageScript::InlineModule(_) => module_dep_base
                    .clone()
                    .unwrap_or_else(|| format!("{doc_url}#!zw-inline-module-{script_index}")),
                zero_engine::pipeline::PageScript::ExternalModule { .. } => {
                    module_dep_base.clone().unwrap_or_else(|| doc_url.clone())
                }
                _ => doc_url.clone(),
            };
            // s343（html-semantics M2 切片 343）：外链 classic 成功取回面标记——元素
            // fire load 派发锚（下方 match 按 src 消费后 lose 绑定；fetch Err 臂
            // continue 已带 error 派发，不落 load）。
            let classic_external_src_343 = match &script {
                zero_engine::pipeline::PageScript::External(src) => Some(src.clone()),
                _ => None,
            };
            // s366（html-semantics M2 切片 366）：写面 excess `</script>` 消费探测
            // ——shim 写面（part06 `__zwParserConsumeExcess`）把 write 注入串中超出
            // 开标签数的闭合按序弹出最近开放祖先 SVG script（143：嵌套 write 的
            // 第二个闭合提前终结外层），记账 `__zwParserConsumed[序号] = 前缀源`。
            // 宿主投递到被消费脚本时以**前缀源**（消费时点 child text content——
            // 尾段文本尚未标记化）替代提取期全量源（全量源含尾段文本，SVG 嵌套
            // 语料 143 尾段带故意笔误，全量执行 SyntaxError 缺 #3 日志）。命中面
            // 仅 classic 内联（module/外链消费形语料 0 形，FIXME 在册）。
            // https://html.spec.whatwg.org/multipage/parsing.html#the-rules-for-parsing-tokens-in-foreign-content
            let consumed_prefix = match &script {
                zero_engine::pipeline::PageScript::Inline(_) => sandbox
                    .execute_json(&format!(
                        "(globalThis.__zwParserConsumed \
                         && typeof globalThis.__zwParserConsumed[{script_index}] === 'string') \
                         ? globalThis.__zwParserConsumed[{script_index}] : null"
                    ))
                    .ok()
                    .and_then(|r| serde_json::from_str::<Option<String>>(&r.value).ok())
                    .flatten(),
                _ => None,
            };
            // k270（s336 报告位置保真）：内联非取回投递判定先于 `match script` move
            //（Inline 臂 move 后枚举不可再借；inlined_src 有值 = runner data-inline
            // 取回内联，体行号属脚本自身文件坐标，偏移基 0）。
            let catch_inline_script = matches!(script, zero_engine::pipeline::PageScript::Inline(_));
            // 刀rpvpos：SPV 位置归因 lane base——与 k270 catch_doc_line_base 同源
            // 换算基（内联脚本 = 内容首非空白字符文档行 − 1；外链 src / runner
            // data-inline 取回内联 / module 体行号属脚本自身文件坐标，基 0）。执行
            // 前置位、跨脚本存留不回零：脚本同步执行窗内 shim 捕获（img setter/
            // eval 门/javascript: 导航）读基换算 doc 行；timer/promise 窗触发为已
            // 接受近似（corpus 位置面均为同步体）。表空（csp 关/索引越界）回落
            // 基 0 = 旧行号形（生产嵌入零变更）。
            let csp_lane_line_base: i64 = if catch_inline_script
                && script_csp_info
                    .get(script_index)
                    .and_then(|i| i.inlined_src.as_ref())
                    .is_none()
            {
                script_first_code_lines.get(script_index).copied().unwrap_or(1) as i64 - 1
            } else {
                0
            };
            self.csp_lane_line_base
                .store(csp_lane_line_base, std::sync::atomic::Ordering::Relaxed);
            // 刀st-script-rt（wptfyi-network DC-2）：静态 parse-time 脚本单元的
            // Resource Timing 发射 URL——runner 内联投递（data-inline 原始 src）与
            // engine 直取外链单元均不经 shim fetch 漏斗（part01 s96 通道只覆盖运行期
            // 变更触发），初始文档静态 script 此前零条目（server-timing
            // resource_timing_idl `getEntriesByType('resource')[0]` undefined 实证）。
            // 外链按 s356 文档基解析（与取回臂 fetch_src 同形，含 mc 升级替身）；
            // 内联投递按 data-inline 原始 src（s261/s101 双形态归一）。data: src 无
            // 网络事务不产条目；真内联（无 data-inline）spec 无条目。
            // https://w3c.github.io/resource-timing/#processing-model
            let rt_script_url: Option<String> = match &script {
                zero_engine::pipeline::PageScript::External(src)
                | zero_engine::pipeline::PageScript::ExternalModule { src, .. } => {
                    let base = script_bases
                        .get(script_index)
                        .map(String::as_str)
                        .unwrap_or(self.current_url.as_deref().unwrap_or("about:blank"));
                    // 刀k576b：RT resource name = response URL（重定向跟随终值，与取回
                    // 臂同源——redirect.py 链预解析；spec RT resource name 为最终 URL）。
                    // https://w3c.github.io/resource-timing/#processing-model
                    Some(resolve_wpt_redirect_chain(&resolve_document_url(
                        base,
                        mc_script_fetch_src.as_deref().unwrap_or(src.as_str()),
                    )))
                }
                _ => script_csp_info
                    .get(script_index)
                    .and_then(|info| info.inlined_src.clone())
                    .filter(|s| !s.starts_with("data:"))
                    .map(|src| {
                        let normalized = if src.contains("://") || src.starts_with('/') {
                            src
                        } else {
                            format!("/{src}")
                        };
                        resolve_document_url(&doc_url, &normalized)
                    }),
            };
            let (code, is_module) = match script {
                zero_engine::pipeline::PageScript::Inline(c) => (consumed_prefix.unwrap_or(c), false),
                // R3083：`<script type="module">` 经 compile_module_script 转 import/export 为经典可执行
                // 代码后执行（旧 InlineModule 与 Inline 同走经典路径→`import` 抛 SyntaxError）。headless 进程内
                // 模式不 fetch 外链模块，故把模块源中引用的 import 标识符预注册为**空存根**（副作用导入 no-op，
                // 命名导入得 undefined/empty namespace）——使模块自身 body 可执行。spec ES Modules Tier 1。
                zero_engine::pipeline::PageScript::InlineModule(c) => (c, true),
                zero_engine::pipeline::PageScript::External(src) => {
                    // R3090：外链经典脚本。若配 script_source_fetcher，fetch 源后按经典脚本执行；
                    // 否则跳过（离线/headless 语义，与 reftest 一致）。external_script 多进程模式不走此路径。
                    match &self.script_source_fetcher {
                        Some(fetch) => {
                            let page_url = self.current_url.as_deref().unwrap_or("about:blank");
                            // s356：src 相对面按**文档基 URL** 解析（spec prepare-the-script-element
                            // src 步——encoding-parsing a URL given src, relative to el's node
                            // document；`<base href>` 前移基准）。script_bases = s90 parse 时刻
                            // 快照表（script_index 同空间），即 spec 基；绝对形（HSTS 升级/根
                            // 绝对/绝对 src）join 恒等零漂移。fetch-src/alpha/base 判据：基下
                            // `test.js` 须解析到 beta/test.js。动态面不走此缝（shim fetch 经
                            // `_zwResolveFetchUrl` M5-S7 已基解析）。
                            // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
                            let fetch_src_base = script_bases.get(script_index).map(String::as_str).unwrap_or(page_url);
                            let fetch_src = mc_script_fetch_src.as_deref().unwrap_or(src.as_str());
                            // 刀k576b：runner 直取车道无重定向跟随——redirect.py 链预解析
                            // 后直取终跳 response URL（真实网络车道 fetcher 跟随重定向，
                            // 非链面 resolve 恒等零漂移）。
                            // https://html.spec.whatwg.org/multipage/scripting.html#fetch-a-classic-script
                            let resolved_fetch_src =
                                resolve_wpt_redirect_chain(&resolve_document_url(fetch_src_base, fetch_src));
                            // 刀corb-script（wptfyi-network）：classic 元素车道识别标记——fetcher
                            // 车道分流面。spec fetch a classic script 无 MIME 检查步（CT 无关取回
                            // 执行；MIME 门属 fetch a single module script 与 worker script
                            // fetch），runner fetcher 借本查询对识别 classic 臂：非 scripty CT
                            // 放行＋CORB nosniff 门（XCO nosniff＋非 JS CT → Err＝block→元素
                            // error）；module/worker/动态 import 车道（无标记）scripty 门语义零
                            // 变化（__zw_fetch_script/__zw_compile_module/native import 均不带
                            // 本标记）。
                            // https://html.spec.whatwg.org/multipage/scripting.html#fetch-a-classic-script
                            let fetch_src = if resolved_fetch_src.contains('?') {
                                format!("{resolved_fetch_src}&__zw_lane=classic")
                            } else {
                                format!("{resolved_fetch_src}?__zw_lane=classic")
                            };
                            match fetch(page_url, &fetch_src) {
                                Ok(code) => (code, false),
                                Err(e) => {
                                    // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-classic-script
                                    // fetch 失败 → script 元素 error + 页面继续（不 abort）——strict 亦不例外：
                                    // strict 门面收窄为**内联抛错**（WPT runner 的「空洞通过」闭合目标）；
                                    // 外链 404 abort 会以 declared=0 掩盖内联用例真断言（WPT 上游
                                    // helpers.js pin/master 双 404 家族实测）。非 strict 行为不变。
                                    // s102：补元素 error 投递（R2944 src 匹配派发——旧版注释声称
                                    // spec error 面但实现仅 warn 静默跳过）。
                                    let abs = resolve_document_url(&doc_url, &src);
                                    let _ = sandbox.execute(&script_dispatch_script_event(&abs, "error"));
                                    tracing::warn!("外链脚本 fetch 失败 {src}: {e}");
                                    continue;
                                }
                            }
                        }
                        None => continue,
                    }
                }
                zero_engine::pipeline::PageScript::ExternalModule { src, integrity } => {
                    // R3090：外链模块脚本。fetch 源后 is_module=true → 走 InlineModule 编译路径
                    //（预注册空存根 + compile_module_script，外链模块的进一步 import 仍为空存根，defer 递归 fetch）。
                    match &self.script_source_fetcher {
                        Some(fetch) => {
                            let page_url = self.current_url.as_deref().unwrap_or("about:blank");
                            // s356：同 classic 臂——external module src 按文档基 URL 解析
                            //（spec prepare src 步同段：fetch an external module script graph
                            // given url，url 同基解析；语料 module src 恒根绝对，join 恒等）。
                            let fetch_src_base = script_bases.get(script_index).map(String::as_str).unwrap_or(page_url);
                            let fetch_src = mc_script_fetch_src.as_deref().unwrap_or(src.as_str());
                            // 刀k576b：同 classic 臂——redirect.py 链预解析直取终跳。
                            let fetch_src =
                                &resolve_wpt_redirect_chain(&resolve_document_url(fetch_src_base, fetch_src));
                            match fetch(page_url, fetch_src) {
                                Ok(code) => {
                                    // s107（SRI）：integrity 属性在场 → 按响应字节校验
                                    // integrity metadata；不匹配 → 网络错误语义（元素 fire
                                    // error + 体不执行，与取回失败同面）。classic 外链脚本
                                    // 未建模（FIXME）。
                                    // https://w3c.github.io/webappsec-subresource-integrity/#verify-integrity-metadata-algorithm
                                    // https://html.spec.whatwg.org/multipage/semantics.html#integrity-metadata-attribute
                                    if let Some(expected) = integrity.as_deref()
                                        && !integrity_metadata_matches(&code, expected)
                                    {
                                        let abs = resolve_document_url(&doc_url, &src);
                                        let _ = sandbox.execute(&script_dispatch_script_event(&abs, "error"));
                                        tracing::warn!("外链模块 integrity 校验失败 {src}");
                                        continue;
                                    }
                                    (code, true)
                                }
                                Err(e) => {
                                    // 同外链经典脚本：fetch 失败页面继续（strict 门面收窄为内联抛错）。
                                    // s102：补元素 error 投递（spec 网络级取回失败 → fire error；
                                    // WPT module/load-error-events 404 臂判据——旧版仅 warn 静默跳过）。
                                    // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
                                    let abs = resolve_document_url(&doc_url, &src);
                                    let _ = sandbox.execute(&script_dispatch_script_event(&abs, "error"));
                                    tracing::warn!("外链模块 fetch 失败 {src}: {e}");
                                    continue;
                                }
                            }
                        }
                        None => continue,
                    }
                }
            };
            // 刀st-script-rt：发射点＝体求值前（spec 装载完成即入缓冲，测试体运行前
            // 落地）；initiatorType 'script'，时长窗取发射时刻（内联投递/直取均无
            // 网络事务）。失败取回臂（上方 fetch Err continue）与无 fetcher 跳过臂
            // 不发射——load-error 语料无 RT 断言面（FIXME: spec 失败取回也入缓冲）。
            // https://w3c.github.io/resource-timing/#processing-model
            if let Some(rt_url) = rt_script_url {
                let _ = sandbox.execute(&format!(
                    "try {{ if (typeof __zwEmitResourceTiming === 'function') \
                     __zwEmitResourceTiming('{}', 'script', performance.now(), performance.now()); }} \
                     catch (_eRtScript) {{}}",
                    escape_js_string(&rt_url)
                ));
            }
            // s344-r2：入口图注册键（s102 包装级 parse 失败报告的失败扫描清单——
            // compile Ok 臂填装；编译 Err 臂 continue 不达 s102，恒空）。
            let mut module_dep_keys: Vec<String> = Vec::new();
            // s348：registry 与入口转换基 url 提升到元素循环域——s102 臂归属扫描
            // （module_parse_failure_owner）在 execute 失败后消费，需图注册态与入口键。
            let mut registry = zero_script_sandbox::ModuleRegistry::new();
            // 刀k576：真内联模块（无 data-inline）基 = parse 时刻文档基快照
            //（script_bases——`<base href>` 前移基准）。spec：内联模块脚本基 URL =
            // 文档基 URL，图内 import 相对解析与 descendant 取回 referrer 源同基
            //（module-import-referrer-base-url 判据：referrer = document.baseURI
            // 非 document.URL）。无 `<base>` 文档快照 = 页面 URL，零漂移。
            // https://html.spec.whatwg.org/multipage/webappapis.html#concept-scripts-base-url
            let url = module_dep_base.clone().unwrap_or_else(|| {
                script_bases
                    .get(script_index)
                    .cloned()
                    .unwrap_or_else(|| doc_url.clone())
            });
            // 刀㊾（s10k50）：armed 页（TT enforced／meta-RO／meta script-src 无
            // 'unsafe-eval'，三臂条件同 part14 装置）交付体文本变换——runner 车道
            // 脚本文本取自原始 HTML（extract_page_scripts_sched），part03 prepare
            // 钩只及 shim 车道（动态插入/钉测域）；体求值前经沙箱门改写裸 eval
            // 调用点（语法 callee 保持原生 eval＝直接性保形本体，三 face 见 part14
            // __zwTtEvalArg；旧刀㉙ 全包装为运行时全局拦不限车道，arg-transform 形
            // 必须逐车道落点）。装置先行（幂等＋meta 指纹重扫——动态注入 meta 于
            // 交付时点生效，与 6152 前缀臂同条件双保险）；armed 查询单独 execute
            //（非 armed 页零额外传串）。SRI 完整性（上方）与 inline CSP hash（shim
            // prepare k28）判定对象保持变换前交付体；变换 parse 中性（只插标识符
            // 包裹），module 预检/import 提取不受扰。fail-safe：变换异常/空返交付
            // 原文＝armed 页该文本退未门控域（FIXME 边界，语料 eval 页全裸形扫描
            // 无异常路径）。
            // https://w3c.github.io/webappsec-trusted-types/dist/spec/#eval-dom
            let _ = sandbox.execute("globalThis.__zwMaybeInstallEvalGate&&globalThis.__zwMaybeInstallEvalGate();");
            let code = if sandbox
                .execute("globalThis.__zwEvalArgArmed===true")
                .map(|r| r.value == "true")
                .unwrap_or(false)
            {
                match sandbox.execute(&format!(
                    "globalThis.__zwEvalArgTransform('{}')",
                    escape_js_string(&code)
                )) {
                    Ok(r) if !r.value.is_empty() => r.value,
                    _ => code,
                }
            } else {
                code
            };
            // 刀rpvpos：SPV 位置归因车道源槽——shim 捕获窗列回移（`=` 位置→赋值
            // LHS 起点，见 part14 __zwSpvPosPack/_zwSpvLhsCol）的行文本源。内联道
            // = trim 后交付体（V8 编译源首行 = 内容首非空白字符行，k270 同基）；
            // 外链道 = 取回原文（帧行 = 文件坐标）。arm 门控（csp 关零额外传串）；
            // 动态取回体由 part03 求值窗快照-复原同槽覆盖。
            if self.config.csp_enforcement {
                let lane_src = if catch_inline_script {
                    code.trim_start()
                } else {
                    code.as_str()
                };
                let _ = sandbox.execute(&format!("globalThis.__zwSpvLaneSrc='{}';", escape_js_string(lane_src)));
            }
            let mut full = if is_module {
                // s105（html-semantics-compat）：import attributes 静态校验（parse 面，
                // 先于图收集——属性键 SyntaxError 优先于 specifier 解析错误的 TypeError，
                // WPT invalid-import-errors-order 判据；type 值 ∉ module type map →
                // TypeError，WPT invalid-type-attribute-error 判据 js/javascript 亦非法）。
                // 违例 → window 报对应实例 + 元素照常 fire load + 体不执行（s102 报告面
                // 既有语义；continue 连 prelude 依赖预热一并跳过，s103 同口径）。
                // https://tc39.es/proposal-import-attributes/
                // https://html.spec.whatwg.org/multipage/webappapis.html#module-type-map
                if let Err(e) = zero_script_sandbox::validate_static_import_attributes(&code) {
                    let _ = sandbox.execute(&script_report_module_failure(&e.message, script_index, e.error_ctor));
                    tracing::warn!("import attributes 校验失败，模块体不执行: {}", e.message);
                    continue;
                }
                // s373（wptfyi-runtime DC-2）：module goal parse 预检——IIFE 转换把
                // 模块体降为 classic function 上下文，module-only 早期错误（escaped
                // keyword StringValue 归一、dup export、await-as-identifier、strict
                // with 等）在转换面放行，test262 负例（negative phase=parse）依赖
                // 引擎原生拒绝；转换前对入口源做原生 ParseModule 检查。未发布提案
                // 静态形式（import defer/source，s360 超集承接面）由 sandbox 腿豁免。
                // 失败 → 复用 s102 报告面（window 报 SyntaxError + 元素照常 fire
                // load + 失败记账，同下方编译 Err 臂）；位置在依赖收集前——spec 的
                // parse 失败先于取回（escape-sequence-import 判据：入口 parse 失败
                // 直接 SyntaxError，误 fetch 不发生）。
                // https://tc39.es/ecma262/#sec-parsemodule
                // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
                // Engines without native module parse checking still use the module
                // transformer's validation and their normal compile/evaluate path.
                if let Err(e) = sandbox.module_parse_check(&code, &module_cache_key)
                    && !matches!(e, zero_script_sandbox::ScriptError::EngineUnavailable(_))
                {
                    let _ = sandbox.execute(&script_report_module_failure_cached(
                        &format!("{e}"),
                        script_index,
                        "SyntaxError",
                        &module_cache_key,
                        // clippy 1.99 cloned_ref_to_slice_refs：单元素借用切片免 clone。
                        std::slice::from_ref(&module_cache_key),
                    ));
                    tracing::warn!("module parse 预检失败，模块体不执行: {e}");
                    continue;
                }
                // 预注册空存根 + 编译（import→空 namespace、export→_exports；动态 import() 经 prelude）。
                // R3093：fetcher 配置时只用**静态** import 预存根（动态 import() 留给运行时 __zw_compile_module
                // fetch，避免预存根 empty namespace 短路）；无 fetcher 仍用全量（动态 import 预存根返空 namespace）。
                // M2-S4E（navigation-compat）：fetcher 配置时静态 import 拉**真实源**（旧为空存根——
                // ensure_module_export 对空源报「does not provide an export」，模块化 corpus 的命名
                // 导入全数 compile error；WPT focus-reset basic/multiple-intercept 首证）。递归收集
                // （transitive deps 一并入册）；单 spec 失败回落空存根（保旧「不阻塞模块 body 执行」语义）。
                // s254：页面 import map 入册——静态依赖收集的 resolve_registered_specifier
                // map 阶段生效（多进程宿主 js_worker 同形态）。刀㊽注：保持页载
                // 快照——动态 importmap 注册只入运行时共享槽（三动态 resolver），
                // 静态图收集未接（FIXME 随实证簇接入；语料无静态图×动态注册目标）。
                if let Some(map) = &page_import_map {
                    registry.set_import_map(map.clone());
                }
                // s107：fetcher 路径带 with-type 属性提取（JSON module 按属性分派合成）。
                let specs = if self.script_source_fetcher.is_some() {
                    zero_script_sandbox::extract_static_module_imports_with_attributes(&code)
                } else {
                    zero_script_sandbox::extract_module_import_specifiers(&code)
                        .into_iter()
                        .map(|spec| (spec, None))
                        .collect::<Vec<_>>()
                };
                if let Some(fetcher_m) = self.script_source_fetcher.clone() {
                    // s101：外链模块以模块自身 URL 为收集基（module_dep_base）；
                    // 内联模块基 = 页面 URL（import 相对文档解析，语义不变）。
                    // 刀k576：收集基与入口转换基同源（s252 口径）——真内联模块基 =
                    // parse 时刻文档基快照（`<base href>` 前移），referrer 源随基
                    //（fetcher 首参 = 本基，route_script_referrer_checker_module
                    // compute_module_referer 源）。无 `<base>` 零漂移。
                    let dep_base_m = module_dep_base.clone().unwrap_or_else(|| {
                        script_bases
                            .get(script_index)
                            .cloned()
                            .unwrap_or_else(|| doc_url.clone())
                    });
                    let mut visited_m = std::collections::HashSet::new();
                    // s103：此路径的 spec 均为**被运行模块的依赖**（模块自身已取回/内联，
                    // 不经此处），按 is_dep=true 收集——裸 specifier 归 DepResolution、取回
                    // 失败归 DepFetch（旧版 is_dep=false：裸 specifier 误作相对 URL 取回、
                    // 任一失败回落空存根、模块体照常执行）。spec 失败语义：
                    // ① 图内取回失败 → 元素 fire error + 体不执行 + 无 window 报告（网络
                    //   错误优先于 parse 错误——WPT module/error-type-1「network error has
                    //   higher priority than parse error」判据：第二模块图内 404 dep 只
                    //   fire 元素 error，其已取回依赖的 parse 错误不报）；
                    // ② 图内 specifier 解析失败 → 向 window 报 TypeError + 元素照常 fire
                    //   load + 体不执行（WPT module/specifier-error log.length==1 判据）。
                    // 体不执行必须连 prelude 急切求值一并跳过（非入口依赖在 prelude 预热，
                    // continue 于编译前斩断——否则已取回依赖的 parse 错误经 prelude 抛出，
                    // 多报一次 window error）。
                    // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
                    // https://html.spec.whatwg.org/multipage/webappapis.html#resolve-a-module-specifier
                    let mut graph_failure: Option<(ModuleGraphFailure, String)> = None;
                    for (spec, type_attr) in &specs {
                        // s268：元素级 referrerpolicy 穿入静态 import 图（spec：图内各
                        // 请求的 Referrer 策略 = 发起取回的 script 元素策略——即顶层元
                        // 素属性；descendant 继承同源）。
                        // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
                        // https://github.com/whatwg/html/pull/9210
                        let script_referrer = script_referrer_policies.get(script_index).and_then(|p| p.as_deref());
                        // FIXME(s339)：外链模块元素 crossorigin credentials 未穿（语料
                        // 无钉面；内联模块动态 import 面经 compile_module_script_with_
                        // credentials + `__zw_cred` 标记已收口）。
                        match collect_module_deps_recursive(
                            &fetcher_m,
                            &dep_base_m,
                            spec,
                            true,
                            type_attr.as_deref(),
                            &decl_css_modules,
                            script_referrer,
                            None,
                            &mut registry,
                            &mut visited_m,
                        ) {
                            Ok(()) => {}
                            Err(failure) => {
                                graph_failure = Some((failure, spec.clone()));
                                break;
                            }
                        }
                    }
                    if let Some((failure, fail_spec)) = graph_failure {
                        match failure {
                            ModuleGraphFailure::DepResolution => {
                                let _ = sandbox.execute(&script_report_module_failure(
                                    &format!("Failed to resolve module specifier \"{fail_spec}\""),
                                    script_index,
                                    "TypeError",
                                ));
                            }
                            ModuleGraphFailure::TopFetch | ModuleGraphFailure::DepFetch => {
                                // 元素 error 派发目标：外链模块按 R2944 src 匹配派发
                                //（module_cache_key = src 绝对化）；内联模块无 src，按文
                                // 档序 script 序号派发（script_report_module_failure 同口
                                // 径）。s336：判定用外链面 bool 而非 module_dep_base——
                                // 内联投递模块起也有解析基（元素键仍内联序号面）。
                                if external_module_error_face {
                                    let _ = sandbox.execute(&script_dispatch_script_event(&module_cache_key, "error"));
                                } else {
                                    let _ = sandbox
                                        .execute(&script_dispatch_script_event_by_ordinal(script_index, "error"));
                                }
                            }
                        }
                        tracing::warn!("module graph 失败 ({failure:?})，模块体不执行: {fail_spec}");
                        continue;
                    }
                } else {
                    for (spec, _) in &specs {
                        registry.register(spec, "");
                    }
                }
                // s252：入口转换基 = 模块自身绝对 URL（外链；内联 = 页面 URL），与收集基
                // module_dep_base 同源（spec：import 相对 requesting module 解析）。abs 键
                // 口径下入口体 import 经 resolve_registered_specifier URL-join 归一到依赖
                // 注册键——基错即 join 落页目录 → 假 Module not found（s101 钉实证）。
                // https://tc39.es/ecma262/#sec-hostresolveimportedmodule
                // s338：入口转换穿元素 credentials mode（crossorigin → include，缺省
                // same-origin）——重写发射的 `_importCred` 由该值发射，动态 import() 取
                // 回经 `__zw_dynamic_import` → `__zw_load_module` → `__zw_compile_module`
                // 第 4 参 → `__zw_cred` 查询标记穿 fetcher（runner check-cookie 臂消费）。
                // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
                let script_credentials_mode = script_credentials
                    .get(script_index)
                    .and_then(|c| c.as_deref())
                    .unwrap_or("same-origin");
                match zero_script_sandbox::compile_module_script_with_credentials(
                    &code,
                    &url,
                    &module_cache_key,
                    &registry,
                    script_credentials_mode,
                ) {
                    Ok(transformed) => {
                        // R5182：入口（当前 script 元素）不在 prelude 急切求值——由 transformed 体承担，
                        // 模块体恰好执行一次（__moduleCache 挂 globalThis，跨元素共享、随导航重建复位）。
                        // s344：入口模块记录入册（prelude 按既有语义跳过入口急切求值）——
                        // module_graph_postorder 以入口为根（s255 依赖求值序 = 入口图源内
                        // 声明序）；旧入口不在 registry，postorder 从入口不可达 → 全依赖落
                        // leftovers 字典序追加，duplicated-imports-1/2 实测
                        // export-default 抢跑（'export-default' < 'export-something'）。
                        registry.register(&url, &code);
                        // s344-r2：装填 s102 失败扫描清单（图注册键 + 入口键，字典序
                        // 定序——compilation-error-1 判据：syntaxerror-nested.js 的
                        // 包装级 parse 失败源于依赖 syntaxerror.js，复报该键既有的
                        // 失败对象）。
                        module_dep_keys = registry.specifiers().into_iter().map(str::to_string).collect();
                        if !module_dep_keys.iter().any(|k| k == &module_cache_key) {
                            module_dep_keys.push(module_cache_key.clone());
                        }
                        module_dep_keys.sort_unstable();
                        let prelude = zero_script_sandbox::build_module_runtime_prelude(&registry, Some(&url))
                            .unwrap_or_default();
                        // s255（求值错原值报告面）：try/catch 哨兵暂存**原值抛出对象**
                        // （execute 的 Rust Err 只剩文本，对象身份/属性丢失——error-type-3
                        // 判据 `log[1].foo` 对 `throw {foo:true}` 断言；报告经 post-check
                        // `script_module_eval_error_report` 在 JS 侧取哨兵原样上报）。
                        // 包装级 parse 失败（体语法错）时整体 execute 仍 Err → 下方
                        // s102 臂照旧，语义不变。
                        // s344-r2（入口预检前缀）：失败/缓存两表先于 prelude 查访——入口键
                        // 已持失败记录（首元素图中止 + 中间祖先记账，spec 求值错误中间缓存）
                        // → 复抛同对象零 prelude 零体求值（choice-of-error-3 第二元素若照
                        // 跑 prelude 会重求值图外 fresh 模块 throw?3c，log 翻倍 6≠5）；入口
                        // 键已缓存 → 跳过 prelude（依赖必然已完成，重复发射仅空转记忆化）。
                        // https://html.spec.whatwg.org/multipage/webappapis.html#run-a-module-script
                        let entry_precheck = script_module_entry_precheck(&module_cache_key);
                        format!(
                            "__zw_begin_script && __zw_begin_script();\ntry {{\n{entry_precheck}\n{prelude}\n}}\n{transformed}\n}} catch (__zwModEvalErr) {{ globalThis.__zwModEvalErrObj = __zwModEvalErr; }}"
                        )
                    }
                    Err(e) => {
                        // s102（module 错误报告面）：编译/链接失败属 fetch 成功后的失败——
                        // spec：向 window 报异常（report the exception——window error 事件
                        // ev.error 为 SyntaxError 实例）且元素照常 fire load（仅网络级取回
                        // 失败才 fire error，WPT module/error-type-1 判据）；页面继续，
                        // strict 亦不 abort——与外链取回失败同属 prepare 阶段失败面而非
                        // 内联体抛错（旧版 strict 整页 abort 以 declared tests: 0 掩盖
                        // 页面其余用例——runner「空洞」面）。
                        // s344：失败记账入 module map——**本入口键**缓存（同 src 后续
                        // 元素复报同对象：instantiation-error-3 判据 log[0] === log[4]
                        // 同根两元素同源；不同根不共享——spec 链接失败逐记录独立，
                        // log[0] !== log[2] 异根新对象）。跨键扫描在本臂翻车（不同根
                        // 共享失败依赖被并成同对象，error-type-2/3、choice-of-error-2、
                        // instantiation-error-3/5 全红）——扫描语义属 **s102 臂**（包装级
                        // parse 错误源于依赖源文件，见下方 s102 处）。
                        // https://html.spec.whatwg.org/multipage/webappapis.html#run-a-module-script
                        let _ = sandbox.execute(&script_report_module_failure_cached(
                            &format!("{e}"),
                            script_index,
                            "SyntaxError",
                            &module_cache_key,
                            // clippy 1.99 cloned_ref_to_slice_refs：单元素借用切片免 clone。
                            std::slice::from_ref(&module_cache_key),
                        ));
                        tracing::warn!("模块脚本编译警告: {e}");
                        continue;
                    }
                }
            } else {
                // Classic scripts must execute in the global script scope. Wrapping them in a
                // block changes top-level async function and lexical declaration visibility.
                // s360（import.defer 面）：bundled V8 默认关 --js-import-defer 旗，classic
                // 源内 `import.defer(` parse 即 SyntaxError——源码面重写到 shim
                // `__zwClassicImportDefer`（`import(` 走 V8 原生宿主回调不重写，无匹配
                // 时源逐字节原样）。classic 车道动态延迟导入 spec：defer 动态形式返回
                // 延迟命名空间 promise，依赖图急切求值、入口体延迟到属性访问。
                // https://tc39.es/proposal-defer-import-eval/
                let classic_code = zero_script_sandbox::rewrite_classic_deferred_imports(&code);
                if strict {
                    // s369（strict 车道 SCRIPT 直编译迁移）：全量 classic 脚本走 **SCRIPT
                    // 直编译**（sandbox `execute_classic` = `Script::compile`，体求值前原生
                    // GDI 建 var/fn 全局绑定——eval wrapper 车道 strict 间接 var 绑定 eval
                    // 局部、accessor 导出在**源尾**（体后）才发布，write 面 mid-body eval
                    // 对同脚本 var ReferenceError（load-error-events-3 判据，s368 已按
                    // write 探测路由收口，本刀全量收编 retire 探测分叉）。指令序言原生
                    // 生效（源首 directive 不被前置行破坏）；R147/R198/R201 accessor 导出
                    // 机器对本车道自然退役（GDI 原生语义）。抛错报告面 = s335 契约
                    // （in-execute catch：reportError 原值透传 + 元素 load 微任务派发，
                    // 序 `[error, 体内微任务, load]` 精确同构——catch 片经
                    // [`script_classic_catch_tail`] 供给，`__zw_e` 名 sandbox 侧契约）。
                    // currentScript 设索引在执行前宿主侧单独 execute（R3258 预备路径），
                    // 清理沿用既有无条件 clear（配对不变）；sentinel（`__zw_pgerr__`）
                    // 尾读随 wrapper 撤出本车道（sentinel 读取臂已撤）。
                    // sourceURL 注注释于源真末尾（s336 报告位置保真同源；换行先行——
                    // bing 教训：源尾行注释会把同行后缀整体吞掉）。
                    // https://tc39.es/ecma262/#sec-globaldeclarationinstantiation
                    // https://html.spec.whatwg.org/multipage/webappapis.html#run-a-classic-script
                    let mut direct = classic_code;
                    if let Some(src) = strict_report_src.as_deref() {
                        direct.push('\n');
                        direct.push_str("//# sourceURL=");
                        direct.extend(src.chars().filter(|c| !c.is_control()));
                    }
                    direct
                } else {
                    format!(
                        "{set}\n__zw_begin_script&&__zw_begin_script();\n{classic_code}",
                        set = script_set_current_script(script_index),
                    )
                }
            };
            // security-hardening M2-s6：Function 门禁 per-script 作用域（非 harness
            // 脚本执行前后装/卸 Function Proxy——harness/shim 自身经 new Function
            // 运行，持久包装会折断装配链；violation 入 connect 共享队列——run 尾
            // document 站派发；v8 crate 无 codegen 写入面，shim 层实现）。
            // 刀㉙（s10k29）：eval 包装半边退役——页面 eval 面由 SHIMW universal
            // eval 门（part14 §5.5）持久接管（TT face ＋ CSP face ＋ native 透传
            // 三域收敛；该门读 `__zwCspEvalBlockedQuery` 决策回调，无派发副作用）。
            // Function Proxy 半边保留：`__zwCspEvalBlocked` 零参调用形态＝决策＋
            // 违规入队一体（构造器 CSP 违规无语料 sample 断言面，沿用）。
            let eval_wrap_active =
                eval_blocked_snapshot.is_some() && !script_csp_info.get(script_index).is_some_and(|i| i.zw_harness);
            if eval_wrap_active {
                let _ = sandbox.execute(
                    "globalThis.__zwRealFunction=globalThis.Function;\
globalThis.Function=new Proxy(globalThis.Function,{construct:function(t,args){if(typeof __zwCspEvalBlocked==='function'&&__zwCspEvalBlocked()==='1'){if(globalThis.__zwAttrClear===true){return Reflect.construct(globalThis.__zwRealFunction||t,args);}throw new EvalError('EvalError: call to Function() blocked by CSP');}return Reflect.construct(t,args);},apply:function(t,thisArg,args){if(typeof __zwCspEvalBlocked==='function'&&__zwCspEvalBlocked()==='1'){if(globalThis.__zwAttrClear===true){return Reflect.apply(globalThis.__zwRealFunction||t,thisArg,args);}throw new EvalError('EvalError: call to Function() blocked by CSP');}return Reflect.apply(t,thisArg,args);}});",
                );
                // 原生违例回调（Function Proxy 内每次构造/调用尝试触发——零参
                // 调用形态＝决策＋violation 入队一体）。
                let eval_violations = std::sync::Arc::clone(&self.pending_csp_connect_violations);
                let violation_for_cb = eval_blocked_snapshot.clone().unwrap();
                sandbox.register_callback(
                    "__zwCspEvalBlocked",
                    Box::new(move |_args: &[String]| -> String {
                        if let Ok(mut queue) = eval_violations.lock() {
                            queue.push(PendingCspStyleViolation {
                                effective_directive: violation_for_cb.effective_directive.clone(),
                                blocked_uri: violation_for_cb.blocked_uri.clone(),
                                original_policy: violation_for_cb.original_policy.clone(),
                                target_tag: String::new(),
                                target_ordinal: usize::MAX,
                                target_selector: None,
                                target_handle: None,
                                link_error: None,
                                style_error: false,
                                line: 0,
                                column: 0,
                                source_file: None,
                                status_code: 0,
                                sample: None,
                            });
                        }
                        "1".to_string()
                    }),
                );
                // 刀㉙：SHIMW eval 门决策回调——只判定不入队（违规由门内
                // _zwTtViolation 派发，携带 'script-src' directive 与 clip sample；
                // 本回调若入队会同案双派，撞 csp-violations helper 的
                // violations.length === 1 断言）。同快照同门（注册点在
                // eval_wrap_active 块内）：eval_blocked 在场恒 '1'。
                sandbox.register_callback(
                    "__zwCspEvalBlockedQuery",
                    Box::new(move |_args: &[String]| -> String { "1".to_string() }),
                );
                // 刀㉙返修二：eval-blocked 脚本显式装置 SHIMW 门（shim 装配期不
                // 安装——包装在位会退化页面直接 eval 语义，WPT Range 框架
                // strict 闭包 eval 域）。
                let _ = sandbox.execute("globalThis.__zwInstallEvalGate&&globalThis.__zwInstallEvalGate();");
            } else {
                // 刀㉙返修：eval 门决策回调非阻塞复位——SHIMW 门持久读本回调，
                // 前一 eval-blocked 脚本注册的 '1' 桩不复位会跨脚本/跨导航泄漏
                // 阻断本文档 eval。每脚本执行前复位＝per-script 新鲜度（harness
                // 脚本/非 eval-blocked 脚本的 eval 不受阻）；meta scriptSrc 兜底
                // 面在引擎侧（runner 语料无宿主回调）。
                sandbox.register_callback(
                    "__zwCspEvalBlockedQuery",
                    Box::new(move |_args: &[String]| -> String { "0".to_string() }),
                );
                // 刀㉙返修二：非 eval-blocked 脚本卸门——上一 blocked 脚本/文档
                // 装置的包装不复位会退化本文档页面直接 eval 语义（同 M2-s6
                // per-script 装/卸节奏）。meta 面（TT enforced/meta-RO/meta
                // script-src 无 'unsafe-eval'）的装置由体前检查点承载（strict
                // 直编译车道见下方返修三f 独立 execute；非 strict wrapper 车道
                // 见 script_run_classic_page 前缀）——返修三c 曾在本臂
                // per-script uninstall+reinstall，bisect 定谳其涉
                // SVGScriptElement-internal-slot 确定性 Timeout（深层机制＝装门
                // 后 part06 写面 `(0, eval)` 执行体过 TT eval 门 EvalError 吞，
                // 见 part06 返修三f 注记——返修三f 配套写面遮蔽后本臂
                // uninstall-only 形即稳），故本臂保持 uninstall-only。
                let _ = sandbox.execute("globalThis.__zwUninstallEvalGate&&globalThis.__zwUninstallEvalGate();");
            }
            // s88：动态 import() referrer（classic 路径无 ScriptOrigin，每脚本前刷新
            // ——模块路径经 prelude `.call({referrer})` 自带，不受此影响）。s90：
            // referrer 升为脚本基 URL（上方按 PageScript 形态计算）。s92：nonce 同
            // 刷新（spec 动态 import 继承触发脚本 nonce——eval/Function 同步窗直读
            // 槽位；事件处理器/timer 窗由 shim 换入）。
            // https://html.spec.whatwg.org/multipage/webappapis.html#hostimportmoduledynamically-retrieval
            sandbox.set_dynamic_import_nonce(script_csp_info.get(script_index).and_then(|i| i.nonce.as_deref()));
            sandbox.set_dynamic_import_referrer(&referrer);
            // s337（async 入口模块元素 load 面）：runner 投递的 from-external 内联
            // 模块（data-inline 在案）async 入口面（await / import( 谓词，与 es_module
            // async_body 同源）——体尾 load 尾片（runner 面）位于 async 体 await 之后，
            // 拒绝路径（TLA rejection）永不可达；catch 桥 reportError 又在 execute 内
            // 检查点末触发 window error → testDone 即席断言——检查点后派发（旧 s107
            // sync 端臂）load 恒迟到（evaluation-order-4 定谳：6 条无 script-load）。
            // 本面把 load 派发 queueMicrotask **append 在 execute 之前**——sync 端入队
            // = 检查点 gen1 位次（mt-4.1 后、动态依赖体前，corpus 判据序）；TLA 成功
            // 路径亦由本面单发。非 async 面维持 runner 体尾 / s107 双臂零漂移；真作者
            // 内联（无 data-inline）不发射，load-error-events-inline 判据不动。
            // https://html.spec.whatwg.org/multipage/webappapis.html#run-a-module-script
            let inlined_from_external = script_csp_info
                .get(script_index)
                .is_some_and(|info| info.inlined_src.is_some());
            let async_module_face = is_module
                && (code.contains("await")
                    || code.contains("import(")
                    // s361：静态 defer import 声明传染 async IIFE 形态（es_module
                    // build_dep_iife / compile_module_script 同谓词）——load 派发臂
                    // 须随编译形态走，否则 async 体 load 尾片回退 sync 端臂。
                    || zero_script_sandbox::source_has_deferred_import_decl(&code));
            if is_module && inlined_from_external && async_module_face {
                full.push_str(&format!(
                    "\nPromise.resolve().then(function () {{ {} }});",
                    script_dispatch_script_event_by_ordinal(script_index, "load")
                ));
            }

            // s344-r2（缓存命中探测）：执行前查入口键缓存态——命中 = 本单元体不再调用
            // （记忆化短路），runner 体尾 load 尾片死代码。仅限 runner 投递的内联模块
            // 面（真作者内联 load/error 不适用——load-error-events-inline 判据）；async
            // 面单元由上方 s337 微任务臂承担（命中与否恒发，再发即双发）；首评单元
            // 缓存未命中探测为假，load 由体尾承担无双发。
            // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
            let module_cache_hit = is_module
                && inlined_from_external
                && !async_module_face
                && sandbox
                    .execute(&script_module_cache_probe(&module_cache_key))
                    .map(|r| r.value == "true")
                    .unwrap_or(false);

            // s369：SCRIPT 直编译车道（strict 全量 classic）currentScript 设索引
            // （wrapper 内首行的宿主侧等价，R3258 typeof 守卫 shim 缺席即 no-op）——
            // 体求值前设、既有无条件 clear 清，write 面 mid-body eval 与事件处理器
            // 编译窗的可见性同构。体 + 抛错报告面一次 execute_classic 完成（in-execute
            // catch：s335 序契约，见 classic 臂注记）。
            let execution = if strict && !is_module {
                // 设索引先于体（wrapper 首行的宿主侧等价）；非 strict 车道前置串自带、
                // 模块车道不设（既有口径）。
                let _ = sandbox.execute(&script_set_current_script(script_index));
                // 刀k272：每个 classic 脚本体执行前 emit body 反射探测——shim 侧判
                // currentScript 元素 body 子树归属，首个体内脚本触发反射（重置 runner
                // bootstrap 窗已消费的 memo；attr 登记替换 head 脚本已设 handler 值，
                // get-the-current-value 步 7 编译失败置 null）。体内判定锚快照 DOM——
                // runner 组装文档原文位置表与 DOM 序错位（harness 注释假 `<script>`/
                // 注入空 script 实证），位置比较不可用。独立 execute 不拼源（体行坐标
                // 不动，k270）。
                // https://html.spec.whatwg.org/multipage/webappapis.html#window-reflecting-body-element-event-handler-set
                let _ = sandbox.execute(zero_engine::script_body_reflect_probe());
                // 刀㉙返修三f（k29 配置 F 判读）：strict 直编译车道不经 classic
                // wrapper——script_run_classic_page 前缀检查点（返修四）对本车道
                // 永不触发（runner 语料全走本道），TT/CSP meta 页 eval 门装置点
                // 在体求值前补齐（install-only 幂等；非 harness 脚本——镜像下方
                // eval_wrap_active 的 harness 排除）。else 臂 uninstall-only 保持
                //（返修三c per-script reinstall 被 bisect 定谳毒化写面动态流，
                // 不复活）；独立 execute 不拼源，体指令序言（'use strict'）位置
                // 不动。写面 `(0, eval)` 执行体漏网配套修（part06 三处
                // __zwNativeEval 遮蔽）——无此配套时装置的 eval 门拦写面脚本体
                //（part06 9765 间接 eval 过门 EvalError 吞，internal-slot 双页
                // 零 postMessage Timeout 实证）。
                if !script_csp_info.get(script_index).is_some_and(|i| i.zw_harness) {
                    let _ =
                        sandbox.execute("globalThis.__zwMaybeInstallEvalGate&&globalThis.__zwMaybeInstallEvalGate();");
                }
                // k270（s336 报告位置保真）：catch 片文档行基偏移——内联脚本 = 内容
                // 首非空白字符文档行 − 1（V8 message 行是 trim 后编译源坐标，加基 =
                // 文档行）；外链 src / runner data-inline 取回内联（inlined_src 有值）
                // 脚本体行号属脚本自身文件坐标，基 0。表空（csp 关闭/索引越界）回落
                // 基 0 = 旧行号形（生产嵌入零变更）。
                // https://html.spec.whatwg.org/multipage/webappapis.html#report-the-error
                let catch_doc_line_base = if catch_inline_script
                    && script_csp_info
                        .get(script_index)
                        .and_then(|i| i.inlined_src.as_ref())
                        .is_none()
                {
                    script_first_code_lines.get(script_index).copied().unwrap_or(1) as i64 - 1
                } else {
                    0
                };
                let catch_tail = script_classic_catch_tail(strict_report_src.as_deref(), catch_doc_line_base);
                // 刀emptysrc：纯空白体内联脚本体（s349 交付口径保留 raw 非空空体进
                // 执行集作 already-started 盖章载体）按 spec 空执行体语义 no-op，不投
                // 沙箱——沙箱空输入拒收 Err 会被 strict 首错记账，declared==0 页形
                // （如 CSP 阻断面吞后续测试脚本的页杀形态）短路整页 Fail。非空体零
                // 路径变化；非 strict 车道前置串自带恒非空不设门。
                // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
                if full.trim().is_empty() {
                    Ok(())
                } else {
                    sandbox.execute_classic(&full, &catch_tail).map(|_| ())
                }
            } else {
                sandbox.execute(&full).map(|_| ())
            };
            if eval_wrap_active {
                let _ =
                    sandbox.execute("if(globalThis.__zwRealFunction)globalThis.Function=globalThis.__zwRealFunction;");
            }
            // 刀k573（harness 注册包装——动态 import() referrer 注册窗捕获）：runner
            // 页面的 harness PageScript（data-zw-harness 标记）执行后注入
            // test/async_test/promise_test 注册包装——注册窗快照 `__zwSwapImportReferrer`
            // 当前值，体执行窗（harness 微任务链，挂起相位可后移到轮尾残留窗）swap
            // 换入、finally 恢复零外溢。spec：字符串编译/Function 构造器产物的动态
            // import() referrer = 创建时 settings object 基 URL（crbug 990810 修复
            // 语义——同源码 Function 不因 host defined options 不同共享缓存）。
            // 非 harness 页零注入零漂移；子文档合并体面由 s339 注入段同形承载。
            // https://html.spec.whatwg.org/multipage/webappapis.html#hostimportmoduledynamically-retrieval
            // https://crbug.com/990810
            if script_csp_info.get(script_index).is_some_and(|i| i.zw_harness) {
                let _ = sandbox.execute(
                    "(function () {\n\
                     \x20 var _zwPTk = globalThis.promise_test, _zwTk = globalThis.test, _zwATk = globalThis.async_test;\n\
                     \x20 if (typeof _zwPTk !== 'function' || typeof _zwTk !== 'function' || typeof _zwATk !== 'function') return;\n\
                     \x20 function _zwScopeBodyK(fn) {\n\
                     \x20   if (typeof fn !== 'function') return fn;\n\
                     \x20   var _zwRefK = (typeof globalThis.__zwSwapImportReferrer === 'function') ? globalThis.__zwSwapImportReferrer() : null;\n\
                     \x20   return function () {\n\
                     \x20     var _zwPrevK = (typeof globalThis.__zwSwapImportReferrer === 'function') ? globalThis.__zwSwapImportReferrer(_zwRefK) : null;\n\
                     \x20     try { return fn.apply(this, arguments); }\n\
                     \x20     finally { if (_zwPrevK !== null) globalThis.__zwSwapImportReferrer(_zwPrevK); }\n\
                     \x20   };\n\
                     \x20 }\n\
                     \x20 promise_test = function (f, n, p) { return _zwPTk.call(this, _zwScopeBodyK(f), n, p); };\n\
                     \x20 test = function (f, n, p) { return _zwTk.call(this, _zwScopeBodyK(f), n, p); };\n\
                     \x20 async_test = function (f, n, p) { return _zwATk.call(this, _zwScopeBodyK(f), n, p); };\n\
                     })();",
                );
            }
            // s255（求值错原值报告面）：post-check 取哨兵原样上报（reportError 原值
            // 对象 + 元素照常 fire load）。返回 '1' = 求值抛错已报告——s107 成功臂
            // 须跳过（防 load 双发）；'' = 无抛错。execute Err（包装级 parse 失败）
            // 时哨兵臂不达，下方 s102 臂照旧。
            // s347（报告位置）：内联模块 lineno = 开标签在**原始源**中的行号——复用
            // M2-s2 CSP 位置表（runner 经 config.csp_script_positions 注入 prepared
            // 空间原始源行号，避开 harness 内联扭曲；csp 关闭面表空回落 0 = 旧行为）。
            // 判据 evaluation-error-5：文档 16 行 `<script type="module">a</script>`
            // 求值抛错 lineno 16。外链模块体行号属模块自身 URL 内坐标（runner 投递
            // 内联面同，非页面文档坐标），维持 0（FIXME：语料无钉面）。
            // https://html.spec.whatwg.org/multipage/webappapis.html#report-the-error
            let eval_err_lineno = if is_module && module_dep_base.is_none() && !inlined_from_external {
                script_positions.get(script_index).map(|pos| pos.0).unwrap_or(0)
            } else {
                0
            };
            let eval_err_reported = if is_module {
                sandbox
                    .execute(&script_module_eval_error_report(script_index, eval_err_lineno))
                    .map(|r| r.value)
                    .unwrap_or_default()
            } else {
                String::new()
            };
            // s107（module 元素 load 面）：**外链**模块取回+编译+求值成功 → 元素 fire
            // load（spec load 事件属 fetch 完成路径——此前仅失败面有派发：s102 report
            // 面附 load、s103/图网络失败面附 error，成功路径无 load）。内联模块成功
            // **不** fire load（load-error-events-inline 四臂判据 assert_unreached
            // 「Load event should not be fired」；内联无 fetch，load/error 不适用）。
            // 求值抛错走上方 s102 面（其附 load），此处仅外链成功臂，按 src 匹配派发
            //（R2944 同口径）；s255 哨兵已报告的求值抛错不再进本臂。
            // 刀k571：runner 投递单元（inlined_from_external）整面豁免——k269 S13
            // 把原始 src 回灌投递 shell（querySelector('script[src]')/
            // currentScript.src 保真）后，本臂 src 匹配派发对投递元素从 no-op
            //（webview s336 注记「内联投递元素无 src 属性」）变为命中，与既有四
            // load 面重叠双发（k571 实勘三页：首评单元 runner 体尾尾片 + 本臂各发
            // 一次 [exn,1,6c,6d,6b,2,2]；缓存命中单元 s344-r2 + 本臂双发
            // nested-imports expected 2 got 4）。投递单元的 load 由 runner 尾片
            //（首评）/s344-r2（缓存命中）/s337（async 入口）/s255（求值抛错）
            // 四面各自承担，本臂保留引擎取回车道（生产嵌入外链模块：无尾片，
            // 跳过即 load 缺席——s107 面零漂移）。
            // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
            if is_module
                && execution.is_ok()
                && module_dep_base.is_some()
                && !inlined_from_external
                && eval_err_reported.is_empty()
            {
                let _ = sandbox.execute(&script_dispatch_script_event(&module_cache_key, "load"));
            }
            // s344-r2（缓存命中 load 补派发）：spec load 属元素 fetch 完成路径而非求值
            // ——module map 去重只作用求值，每元素各自 fire（nested-imports 判据
            // log=["1","2"]，命中单元体尾死代码致 "2" 缺席）。探测命中 + 无哨兵 +
            // 体正常完成才派发（求值抛错由 s255 post-check 附 load 不进本臂；包装级
            // parse 失败 execute Err 同不进）。
            // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
            if module_cache_hit && execution.is_ok() && eval_err_reported.is_empty() {
                let _ = sandbox.execute(&script_dispatch_script_event_by_ordinal(script_index, "load"));
            }
            // s369：sentinel（`__zw_pgerr__` 尾读）随 wrapper 撤出 strict 车道——直编译
            // 抛错走 execution Err→combined_err 面归 first_strict_error（t5 消息头+
            // 帧行同契约）；browser/renderer 车道仍走各自身份的 wrapper+sentinel 链。
            // clear 无论成败都执行（R3258 currentScript 清理的 try-finally 等价——
            // 9ef914d10 改顺序执行后用 `execution.or(clear)` 误吞 strict 错误：execution
            // Err 时 .or() 取 clear 的 Ok → 抛错脚本在 strict 路径返回 Ok（js-dom R139
            // 归因：js_executes_ok_detects_throw_r3076 红灯根因）。改为独立执行 + 以
            // execution 的错误为准（clear 失败仅在 execution 成功时才有观测面）。
            let clear_err = if is_module {
                None
            } else {
                sandbox.execute(script_clear_current_script()).map(|_| ()).err()
            };
            let combined_err: Result<(), _> = execution.err().or(clear_err).map_or_else(|| Ok(()), Err);
            if let Err(e) = combined_err {
                if strict && !is_module {
                    // s108：首错记录 + 继续后续脚本（同上——旧行为整页 abort）。
                    first_strict_error.get_or_insert_with(|| format!("page script: {e}"));
                    continue;
                }
                if is_module {
                    // s102：模块执行期异常（求值抛错/变换后代码 parse 失败——WPT
                    // module/error-type-1 的 syntaxerror.js 臂实证：compile 变换为词法
                    // 面不做全量 parse，'%' 体过变换、sandbox parse 期炸 Compile error）。
                    // spec 评估失败语义与编译失败同类：向 window 报异常 + 元素照常
                    // fire load + 页面继续（strict 亦不 abort——模块失败非内联 classic
                    // 体抛错，上游页面继续运行、其余用例照报）。
                    // s344-r2（包装级 parse 失败记账 + 依赖图失败扫描）：此臂的错误
                    // 多为**包装级 parse**（坏源码经变换存活、在 V8 parse 期炸）——
                    // spec：parse error 缓存于 module map，同 src 后续元素复报同对象
                    // 且依赖其的模块（入口语法合法）复报**同一依赖记录错误**
                    //（compilation-error-1 判据 log.every(exn => exn === log[0])，
                    // 5 元素 3 src 全同源；syntaxerror-nested 的扫描清单 = 依赖键 +
                    // 入口键，字典序定序）。求值错误原值上报走 s255 哨兵面，本臂仅
                    // 接哨兵未达的包装级失败。
                    // s348（记录归属扫描）：spec parse error 属**失败模块自身记录**，
                    // 非入口键——嵌套首元素（compilation-error-2）旧口径把新记录落
                    // 入口键，后续直连元素复建第二对象（every(exn===log[0]) 红）；
                    // 循环双根（choice-of-error-1）字典序 dep-scan 把双根并成同对象
                    //（assert_not_equals 红）。沿入口图 postorder（求值序）归属扫描
                    // 定位失败模块键（parse 优先于既有记录、build Err/空源跳过），
                    // 命中 → 按属主键记账报告（复用旧报告面的缓存/新建语义）；扫描
                    // 不达（非 parse 失败面）→ 回落旧口径（入口键记账 + 字典序
                    // dep-scan，语义不变）。后端支持先经 trivial 编译探测：无
                    // parse_check 面（QuickJS 默认）→ 整个扫描跳过落旧口径（车道
                    // 行为与 s344 基线逐位一致）。快照取 __moduleFailures 键集
                    //（parse_check 无副作用，扫描中途无新记录，快照即扫描期真值）。
                    // https://html.spec.whatwg.org/multipage/webappapis.html#run-a-module-script
                    // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
                    let mut parse_err: Option<String> = None;
                    let parse_supported = !matches!(
                        sandbox.parse_check("1"),
                        Err(zero_script_sandbox::ScriptError::EngineUnavailable(_))
                    );
                    let owner = if parse_supported {
                        let recorded_failures: std::collections::HashSet<String> = sandbox
                            .execute_json("Object.keys(globalThis.__moduleFailures || {})")
                            .ok()
                            .and_then(|r| serde_json::from_str(&r.value).ok())
                            .unwrap_or_default();
                        let mut check = |unit: &str| -> Result<(), String> {
                            match sandbox.parse_check(unit) {
                                Ok(()) => Ok(()),
                                Err(zero_script_sandbox::ScriptError::EngineUnavailable(_)) => Ok(()),
                                Err(other) => {
                                    let msg = format!("{other}");
                                    parse_err = Some(msg.clone());
                                    Err(msg)
                                }
                            }
                        };
                        let owner = zero_script_sandbox::module_parse_failure_owner(
                            Some(&url),
                            &registry,
                            &recorded_failures,
                            &mut check,
                        );
                        drop(check);
                        owner
                    } else {
                        None
                    };
                    let report_msg = parse_err.unwrap_or_else(|| format!("{e}"));
                    if let Some(owner_key) = owner {
                        let _ = sandbox.execute(&script_report_module_failure_cached(
                            &report_msg,
                            script_index,
                            "SyntaxError",
                            &owner_key,
                            &[],
                        ));
                    } else {
                        let _ = sandbox.execute(&script_report_module_failure_cached(
                            &report_msg,
                            script_index,
                            "SyntaxError",
                            &module_cache_key,
                            &module_dep_keys,
                        ));
                    }
                }
                tracing::warn!("页面脚本执行警告: {e}");
            }
            // s343（html-semantics M2 切片 343）：外链 classic 取回+执行完成 → 元素
            // fire load（spec load 事件属 fetch 完成路径——s102 只补了失败 error 面，
            // 成功 load 此前缺席；runner s343 plain defer 透传后 load-error-events-1
            // test1_load（defer 200 onload 臂）元素 load 恒缺 → 页面 Timeout 定谳）。
            // 执行体抛错仍 fire load（spec report the exception 与 load 解耦，同模块
            // s102「元素照常 fire load」口径）。runner 投递内联单元（Inline 形）不经
            // 本臂，s100 体尾 load 投递无双发；动态 src 通道（shim prepare 家族）另
            // 派，非本臂消费面。
            // https://html.spec.whatwg.org/multipage/scripting.html#fetch-a-classic-script
            if let Some(src_343) = classic_external_src_343 {
                let abs = resolve_document_url(&doc_url, &src_343);
                let _ = sandbox.execute(&script_dispatch_script_event(&abs, "load"));
            }
            self.drain_async_navigation_callbacks_until_idle(std::time::Duration::from_millis(50));
        }
        // s365：交付毕清水位线——纯阻塞页（无 deferred 尾清点）在此恢复全量枚举视图
        //（后续排水/收口段与事件派发不受门限）。刀k493：同一时点施放解析期 multiple
        // sc 欠账（deferred 相位清点未经过的纯阻塞页在此释放，两清点覆盖全部页形）。
        let _ = self.js_sandbox.as_mut().map(|sb| {
            sb.execute(
                "if (typeof globalThis.__zwScParsePhaseEnd === 'function') \
                 globalThis.__zwScParsePhaseEnd(); \
                 globalThis.__zwParseCeiling = -1;",
            )
        });
        // s355：交付排水门 flush——循环毕清旗标并逐臂发起挂起的动态 src fetch
        //（shim `__zwFlushDrainPendingSrc`：fetch promise 微任务同求值排空，取回
        // 体在本 execute 内求值；trickle 慢源由 runner timer wheel + loadStep5275
        // in-flight 等待承接）。空队列 + 清旗标为常量开销。
        let _ = self.js_sandbox.as_mut().map(|sb| {
            sb.execute(
                "if (typeof globalThis.__zwFlushDrainPendingSrc === 'function') \
                 globalThis.__zwFlushDrainPendingSrc();",
            )
        });
        // s157（html-semantics M2 切片 157）：尾随静态 link 触发收口——per-script
        // 交错扫描只覆盖「script 之前的 link」（spec：script-blocking stylesheet
        // 只阻塞其后 pending script），最后一个 script 之后的尾随 link
        //（link-load-event.html 形态：trickle(d3) stylesheet + window load 断言）
        // 零触发零事件——onload 恒不 fire。脚本流末尾补扫：序号传 i32::MAX，shim
        // 侧越界收敛为全部 link（游标幂等——已触发段零成本返回）。spec 时序不变式：
        // 尾随 stylesheet 不阻塞任何已执行 script，只 delay document load event
        //（loadStep5275 经 __zwStylesheetFetchPending 轮询在飞取回）。
        // https://html.spec.whatwg.org/multipage/semantics.html#the-link-element
        {
            let sandbox = self
                .js_sandbox
                .as_mut()
                .ok_or_else(|| WebViewError::Script("no js sandbox".to_string()))?;
            let _ = sandbox.execute(
                "if (typeof globalThis._zwStylesheetStaticScanUpto === 'function') \
                 globalThis._zwStylesheetStaticScanUpto(2147483647);",
            );
        }
        self.page_scripts_initialized = true;
        // security-hardening M2-s2/s3/s5 ＋刀iconspv：CSP pending 面统一收口点——
        // 排水体抽 [`Self::drain_pending_csp_events`]（runner 等待轮询双点消费同体）。
        self.drain_pending_csp_events();
        let pending = {
            let guard = self.shared_mutations.lock().unwrap_or_else(|e| e.into_inner());
            guard.len() > self.applied_mutations
        };
        if pending {
            // M3-S9：DOM 变更直接应用到活 DOM（pipeline.cached_doc），不再回写 HTML 重 parse
            //（旧路径 apply_mutations_to_html → load_html 全量重建，大页面 parse 占 ~30%）。
            // repaint 后返回新 HTML 快照同步 cached_html（DOM 查询消费的快照须与活 DOM 一致）。
            // R100：共享队列游标尾部（见 apply_pending_shared_mutations 文档）。
            self.apply_pending_shared_mutations()?;
        } else {
            // P1b L1b（R3108）：polyfill 无变更，但 native 绑定可能已直改 live doc → 检测并重渲染
            //（helper 内部比对 live-doc vs cached_html；一致则 no-op）。返回最新 cached_html 快照。
            // event-loop-spec M2：gate 扩 quickjs（同 execute_script 注记）。
            #[cfg(any(feature = "v8", feature = "quickjs"))]
            self.sync_render_after_native_dom();
        }
        // performance-api-compat M2-S1：页面脚本执行完 = 初始脚本任务边界（mutation 应用路径同）。
        self.drain_long_task_entries();
        // s108：strict 首错聚合返回——收尾段（CSP img/violation 派发、mutation 应用）
        // 已全部执行，抛错不影响其运行；Err 仅承载错误信息供 runner 防假绿短路判定。
        // 聚合判定须在**两条**收尾分支汇合后的单一出口：旧 !pending 早退 return Ok
        // 绕过聚合——无 DOM 变更的纯断言页（execution-timing 主体形态）首错被静默吞掉。
        if let Some(e) = first_strict_error {
            return Err(WebViewError::Script(e));
        }
        Ok(self.cached_html.clone())
    }

    /// CSP pending 面统一排水（security-hardening M2-s2/s3/s5 ＋刀iconspv）：
    /// ①被阻止的 markup img——error 事件（onerror 语义：上游 error 于文档序内
    /// 触发，页面测试句柄须已就位；fetch 阶段 sandbox 未装故延后）＋ SPV document
    /// 站同点派发（刀imgwild：report-blocked-data-uri 断言 violatedDirective，
    /// icon-blocked / img-src-targeting / none-blocks-css-background-image 断言
    /// target document + blockedURI）；静态 markup 无脚本帧 → 位置 0/None。
    /// ②style 面（元素站）+ connect 面（document 站）violation + link/style error
    /// 事件统一派发。
    ///
    /// 消费点双置：[`Self::run_page_scripts`] 尾（初始相位，单次）＋ runner 等待
    /// 轮询每轮（刀iconspv：DCL/load/计时器相位的动态资源检查 push——icon-blocked
    /// 语料在 DCL listener createElement link icon → `__zwCspImgCheck` 落队——
    /// 落 run 尾消费块之后即 rpcsp-ss3 判例的恒丢形，轮询点补收使 t_spv 可达）。
    /// 队列空为零开销 no-op；已派发条目消费即出队（不重派）。
    pub fn drain_pending_csp_events(&mut self) {
        // 刀imgrt：解析期 img plain src RT 条目发射（置顶于各 CSP 臂的
        // sandbox-missing early return 之前——臂内 `return` 会饿死后续臂）。
        // 发射形同 刀st-script-rt 沙箱 execute 形（escape_js_string 防注入）；
        // 条目 name = 请求 URL，initiatorType 'img'。
        let img_rt_urls = std::mem::take(&mut self.pending_img_rt_urls);
        if !img_rt_urls.is_empty() {
            match self.js_sandbox.as_mut() {
                Some(sandbox) => {
                    for rt_url in &img_rt_urls {
                        let _ = sandbox.execute(&format!(
                            "try {{ if (typeof __zwEmitResourceTiming === 'function') \
                             __zwEmitResourceTiming('{}', 'img', performance.now(), performance.now()); }} \
                             catch (_eRtImg) {{}}",
                            escape_js_string(rt_url)
                        ));
                    }
                }
                None => {
                    // sandbox 未装（早于 ensure_sandbox 的排水窗）——条目留队延后发射。
                    self.pending_img_rt_urls = img_rt_urls;
                }
            }
        }
        let csp_img_blocks = std::mem::take(&mut self.pending_csp_img_blocks);
        if !csp_img_blocks.is_empty() {
            let Some(sandbox) = self.js_sandbox.as_mut() else {
                return;
            };
            let doc_uri = self.current_url.clone().unwrap_or_else(|| "about:blank".to_string());
            for block in &csp_img_blocks {
                let _ = sandbox.execute(&script_dispatch_img_event(&block.url, "error"));
                let _ = sandbox.execute(&script_dispatch_securitypolicyviolation(
                    usize::MAX,
                    &doc_uri,
                    &block.effective_directive,
                    &block.original_policy,
                    &block.blocked_uri,
                    0,
                    0,
                    None,
                    200,
                    None,
                ));
            }
        }
        let connect_violations = std::mem::take(
            &mut *self
                .pending_csp_connect_violations
                .lock()
                .unwrap_or_else(|e| e.into_inner()),
        );
        let style_violations = {
            let mut v = std::mem::take(&mut self.pending_csp_style_violations);
            v.extend(connect_violations);
            v
        };
        if !style_violations.is_empty() {
            let Some(sandbox) = self.js_sandbox.as_mut() else {
                return;
            };
            for item in &style_violations {
                if let Some(href) = &item.link_error {
                    let _ = sandbox.execute(&script_dispatch_link_event(href, "error"));
                }
                // s412：被阻止的声明式 CSS module error 事件（元素站，target 序号与
                // extract_style_elements_csp 全量文档序同口径；同元素只在首个条目置位）。
                if item.style_error && item.target_tag == "style" {
                    let _ = sandbox.execute(&script_dispatch_style_event_by_ordinal(item.target_ordinal, "error"));
                }
                let snippet = script_dispatch_securitypolicyviolation(
                    usize::MAX,
                    &self.current_url.clone().unwrap_or_else(|| "about:blank".to_string()),
                    &item.effective_directive,
                    &item.original_policy,
                    &item.blocked_uri,
                    item.line,
                    item.column,
                    item.source_file.as_deref(),
                    item.status_code,
                    item.sample.as_deref(),
                );
                // 元素站 target 经通用 tag/ordinal 形态传参（scriptOrdinal=usize::MAX
                // 即「无 script ordinal」哨兵，shim 侧以 targetTag 优先）。
                let snippet = if let Some(selector) = &item.target_selector {
                    snippet.replacen(
                        "scriptOrdinal:18446744073709551615,",
                        &format!("targetSelector:'{}',", escape_js_selector(selector)),
                        1,
                    )
                } else if let Some(handle) = &item.target_handle {
                    // 刀spvsmp（style-sample 族）：handle-keyed 元素（createElement 产物
                    // 插入后无 __zwSelector，querySelector 不可达）——key 直传元素站
                    //（shim key 分支 _elKey 反解 '@'+handle，先于 selector/tag 臂）。
                    snippet.replacen(
                        "scriptOrdinal:18446744073709551615,",
                        &format!("targetKeyHandle:'{}',", escape_js_selector(handle)),
                        1,
                    )
                } else {
                    snippet.replacen(
                        "scriptOrdinal:18446744073709551615,",
                        &format!("targetTag:'{}',targetOrdinal:{},", item.target_tag, item.target_ordinal),
                        1,
                    )
                };
                let _ = sandbox.execute(&snippet);
            }
        }
    }

    /// 向页面元素派发 DOM 事件（M2：如 click/submit），触发页面注册的
    /// 监听器（addEventListener / onclick 属性经 shim 桥接）。基于
    /// `__zw_dispatch_event` shim（reftest 已验证的机制），mutation 应用
    /// 后重新渲染。
    ///
    /// **P1b host→page native 派发（R3121）**：`native_dom` 开启时，页面经 native
    /// `addEventListener` 注册的监听器存于 engine `dom_bindings::gc::LISTENERS`，
    /// polyfill `__zw_dispatch_event` 不达——额外经 `__zw_native_query_selector` +
    /// 原生 `dispatchEvent` 派发（[`script_dispatch_native_event`]）。闭合 S4 host 驱动
    /// 半边；`native_dom` 关（默认）→ 仅 polyfill 路径，零回归。
    pub fn dispatch_event(&mut self, selector: &str, event_type: &str) -> Result<(), WebViewError> {
        self.dispatch_dom_event_inner(selector, event_type, None).map(|_| ())
    }

    /// [`Self::dispatch_event`] 的共享实现体（dnd-compat M3 抽出）：接受附加 detail 并返回
    /// shim 派发值（`'ok'`/`'prevented'`——可取消事件的 defaultPrevented 面，drag 会话状态机
    /// 依赖）。派发步骤与既有语义逐行保留：shim 通道（`__zw_dispatch_event`）+ P1b native
    /// 通道 + 共享 mutation 队列 apply。
    fn dispatch_dom_event_inner(
        &mut self,
        selector: &str,
        event_type: &str,
        detail: Option<&DomEventDetail>,
    ) -> Result<String, WebViewError> {
        self.run_page_scripts()?; // 确保监听器已注册
        let script = script_dispatch_dom_event(selector, event_type, detail);
        self.ensure_sandbox()?;
        let sandbox = self
            .js_sandbox
            .as_mut()
            .ok_or_else(|| WebViewError::Script("no js sandbox".to_string()))?;

        // R100：共享 append-only 队列（读回调全量历史语义，apply 取游标尾部）。
        let mutations = self.shared_mutations.clone();
        let dom_html: std::sync::Arc<std::sync::Mutex<String>> =
            std::sync::Arc::new(std::sync::Mutex::new(self.cached_html.clone()));
        self.dom_html_bridge = Some(std::sync::Arc::clone(&dom_html));
        let page_url = self.page_url_wire.clone();
        // js-dom M1 L2 R102：发布 live 查询源（pipeline cached_doc 共享句柄——查询回调
        // 无 pending structural mutations 时直读 live，消 re-parse；None 回落快照路径）。
        zero_engine::js_dom_bridge::publish_live_query_doc(self.pipeline.cached_doc_shared());
        // s143：共享队列全史注册 → 发布已应用前缀作查询视图重放起点（R55 本路径每次
        // 换新 Arc = 最新 cached_html；无此发布则重放已应用前缀双计——见桥侧
        // MUT_APPLIED_CURSOR）。
        zero_engine::js_dom_bridge::publish_mut_applied_cursor(self.applied_mutations);
        register_dom_callbacks(
            &mut **sandbox,
            &mutations,
            &dom_html,
            &page_url,
            &self.canvas_registry,
            Some(&self.layout_rect_snapshot),
        );
        // k217：scrollWidth/Height 真值面回调（shim 先探，未命中回落 client 近似）。
        Self::register_scroll_overflow_bridge(
            &self.scroll_overflow_snapshot,
            &dom_html,
            &self.handle_selector_forward,
            &mutations,
            &mut **sandbox,
        );
        Self::register_identity_bridge_callback(&self.selector_handle_map, &mut **sandbox);
        Self::register_pointer_lock_state_callback(&self.pointer_lock, &mut **sandbox);
        Self::register_forward_identity_bridge_callback(&self.handle_selector_forward, &mut **sandbox);
        Self::register_evicted_reanchor_callback(
            &self.selector_handle_map,
            &self.handle_selector_forward,
            &mut **sandbox,
        );

        // 确保 shim 已注入（无页面脚本时 run_page_scripts 提前返回，shim 未初始化）
        // R3295：改用共享 `ensure_js_shim` helper（与 `execute_script` 同款幂等语义）。
        let sandbox = {
            let _ = sandbox; // 结束上一段 js_sandbox 借用
            self.ensure_js_shim()?;
            self.js_sandbox
                .as_mut()
                .ok_or_else(|| WebViewError::Script("no js sandbox".to_string()))?
        };

        let value = sandbox
            .execute(&script)
            .map_err(|e| WebViewError::Script(format!("dispatch {event_type}: {e}")))
            .map(|result| result.value)?;
        // P1b host→page native 派发（R3121）：经原生绑定派发到 native LISTENERS
        //（polyfill __zw_dispatch_event 不达）。native 回调直改 live doc，下方 apply 空尾
        // 分支的 sync_render_after_native_dom 拾取重渲染。（js-dom M5 收尾：无条件执行。）
        #[cfg(feature = "v8")]
        let _ = sandbox.execute(&script_dispatch_native_event(selector, event_type));
        let pending = {
            let guard = self.shared_mutations.lock().unwrap_or_else(|e| e.into_inner());
            guard.len() > self.applied_mutations
        };
        if !pending {
            // P1b L1b（R3108）：事件处理器经 native 绑定可能已直改 live doc → 检测并重渲染。
            // event-loop-spec M2：gate 扩 quickjs（同 execute_script 注记）。
            #[cfg(any(feature = "v8", feature = "quickjs"))]
            self.sync_render_after_native_dom();
            // performance-api-compat M2-S1：事件监听器任务边界。
            self.drain_long_task_entries();
            return Ok(value);
        }
        // M3-S9：DOM 变更直接应用到活 DOM（见 run_page_scripts_impl 同款注释）。
        self.apply_pending_shared_mutations()?;
        // performance-api-compat M2-S1：事件监听器任务边界（mutation 应用路径）。
        self.drain_long_task_entries();
        Ok(value)
    }

    /// k217：进程内注册 `__zw_getScrollOverflowArea(identity)` 同步回调——shim
    /// scrollWidth/Height 先探此回调取 scrollable overflow 真值（css-overflow-3 §scrollable；
    /// CSSOM View §scrollWidth/§scrollHeight scrolling area 尺寸）。identity 形与 gBCR 桥
    /// 同源（shim `_zwRectIdent`：selector 优先、`__n` handle 回落）；selector→NodeId 走
    /// dom_html re-parse 缓存，handle 臂查正置表（handle→selector，同 rect_bridge 约定）。
    /// 未命中 → 空串（shim 回落 client 近似，零回归）。
    fn register_scroll_overflow_bridge(
        scroll_snapshot: &zero_engine::rect_bridge::ScrollOverflowSnapshot,
        dom_html: &std::sync::Arc<std::sync::Mutex<String>>,
        handle_map: &std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>,
        mutations: &std::sync::Arc<std::sync::Mutex<Vec<DomMutation>>>,
        sandbox: &mut dyn zero_script_sandbox::Sandbox,
    ) {
        let base = zero_engine::make_dom_html_scroll_overflow_handler(
            std::sync::Arc::clone(dom_html),
            std::sync::Arc::clone(scroll_snapshot),
            std::sync::Arc::clone(handle_map),
        );
        let dom_html = std::sync::Arc::clone(dom_html);
        let handle_map = std::sync::Arc::clone(handle_map);
        let mutations = std::sync::Arc::clone(mutations);
        let handler: zero_engine::rect_bridge::ScrollLookupHandler = std::sync::Arc::new(move |identity: &str| {
            // 同 turn style mutation 未 drain：按 pending 视图现算 scrollable overflow，
            // 覆盖旧 render 快照（或回落 client 近似）；空窗口/未命中回落快照 handler。
            let html_opt = dom_html.lock().ok().map(|g| g.clone());
            if let Some(html) = html_opt {
                let m_guard = mutations.lock().ok();
                if let Some(m) = m_guard.as_deref()
                    && zero_engine::js_dom_bridge::pending_style_mutations_active(m.len())
                {
                    let selector = handle_map
                        .lock()
                        .ok()
                        .and_then(|hm| hm.get(identity).cloned())
                        .unwrap_or_else(|| identity.to_string());
                    if let Some(pair) =
                        zero_engine::js_dom_bridge::pending_scroll_overflow_for_selector(&html, m, &selector)
                    {
                        return Some(pair);
                    }
                }
            }
            base(identity)
        });
        zero_engine::rect_bridge::register_scroll_overflow_callback(sandbox, handler);
    }

    /// js-dom M3 R100：注册 selector→handle 反查回调（JS 侧 query 返回点 identity 统一，
    /// 见 `selector_handle_map` 文档）。三个注册路径（run_page_scripts /
    /// execute_script_with_dom / dispatch_event）统一调用。收 map Arc（调用方先 clone，
    /// 避免与 js_sandbox 可变借用冲突）。
    /// js-dom M4 R145：追加正置（handle→selector）回调 `__zw_selector_for_handle`——
    /// testdriver stub 对 handle-identity 元素解析稳定选择器。
    fn register_identity_bridge_callback(
        sel_map: &std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>,
        sandbox: &mut dyn zero_script_sandbox::Sandbox,
    ) {
        let sel_map = sel_map.clone();
        let sel_map_all = std::sync::Arc::clone(&sel_map);
        sandbox.register_callback(
            "__zw_handle_for_selector",
            Box::new(move |args: &[String]| -> String {
                let sel = args.first().map(String::as_str).unwrap_or("");
                sel_map
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(sel)
                    .cloned()
                    .unwrap_or_default()
            }),
        );
        // R331b：批表形态——一次往返倒出全量倒置表（`sel\x1fhandle|…`，`\x1f`/`|`
        // 不出现在引擎生成的唯一选择器与 `__n0` 形 handle 中，同 tagged payload
        // 约定）。getElementsByTagName 返回点升格据此在 shim 本地完成，免逐元素
        // 单查往返（R-baidu3 全文档枚举面的往返风暴保守）。
        sandbox.register_callback(
            "__zw_handle_for_selector_all",
            Box::new(move |_args: &[String]| -> String {
                let map = sel_map_all.lock().unwrap_or_else(|e| e.into_inner());
                let mut out = String::new();
                for (sel, handle) in map.iter() {
                    if !out.is_empty() {
                        out.push('|');
                    }
                    out.push_str(sel);
                    out.push('\x1f');
                    out.push_str(handle);
                }
                out
            }),
        );
    }

    /// js-dom M4 R145：注册正置 handle→selector 反查回调（与
    /// [`Self::register_identity_bridge_callback`] 的倒置方向互补——同一 map 的镜像）。
    /// testdriver stub 的 `selectorFor(element)` 对 handle-identity 元素
    /// （`__zwHandle` 有值——createElement/cloneNode 产物）优先经此解析稳定选择器。
    fn register_forward_identity_bridge_callback(
        fwd_map: &std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>,
        sandbox: &mut dyn zero_script_sandbox::Sandbox,
    ) {
        let fwd_map = fwd_map.clone();
        sandbox.register_callback(
            "__zw_selector_for_handle",
            Box::new(move |args: &[String]| -> String {
                let handle = args.first().map(String::as_str).unwrap_or("");
                fwd_map
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(handle)
                    .cloned()
                    .unwrap_or_default()
            }),
        );
    }

    /// T70-R1（返修 DF-1 写丢失根修）：evict 双向清表（[`Self::evict_removed_identities`]）
    /// 后，part05 `_zwQueryWrapIdentity` T70 回收臂在重挂态返回原 handle proxy——
    /// 其写 journal `SetAttrOnHandle{死 handle}` 在 apply 翻译臂（js_dom_bridge
    /// `persistent_sel`）miss → lenient warn+skip，写静默丢失、getAttribute 读空；
    /// base 同查询返 sel proxy 写可落地，行为分叉（钉测
    /// t70_evict_remount_recycled_proxy_write_lands 红检实证）。回收即重锚：把
    /// sel↔handle 双表回填（键已存在不覆盖——同批重注册的新绑定优先，与 evict 的
    /// batch 守卫同向），下一 apply 起 `apply_pending_shared_mutations` 构建的
    /// `persistent`（本表倒置视图）恢复 handle→sel 翻译，全部 `*OnHandle` 写经
    /// selector 变体命中当前持有该 sel 的重挂节点；journal 形态不变（读
    /// latest-wins replay 与落地恒一致）。规范语义：DOM §4.4 childNodes
    /// [SameObject]（https://dom.spec.whatwg.org/#interface-nodelist）+ §4.2.2
    /// live 反射（https://dom.spec.whatwg.org/#collections）——evict→同 sel 重挂
    /// 后旧 proxy 等价新 live proxy，写不可丢读不漂移（R5010「锚回同 sel 可能读
    /// 到同位新元素」先例同款取舍）。仅回收臂调用（查询返回点，sel 此刻活）；
    /// 空串参数 no-op。后续再次移除走既有 RemoveHandle 翻译+evict 生命周期闭环。
    fn register_evicted_reanchor_callback(
        sel_map: &std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>,
        fwd_map: &std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>,
        sandbox: &mut dyn zero_script_sandbox::Sandbox,
    ) {
        let re_sel_map = std::sync::Arc::clone(sel_map);
        let re_fwd_map = std::sync::Arc::clone(fwd_map);
        sandbox.register_callback(
            "__zw_reanchor_evicted_handle",
            Box::new(move |args: &[String]| -> String {
                let handle = args.first().map(String::as_str).unwrap_or("");
                let sel = args.get(1).map(String::as_str).unwrap_or("");
                if !handle.is_empty() && !sel.is_empty() {
                    let mut fwd = re_fwd_map.lock().unwrap_or_else(|e| e.into_inner());
                    if !fwd.contains_key(handle) {
                        fwd.insert(handle.to_string(), sel.to_string());
                    }
                    drop(fwd);
                    let mut smap = re_sel_map.lock().unwrap_or_else(|e| e.into_inner());
                    if !smap.contains_key(sel) {
                        smap.insert(sel.to_string(), handle.to_string());
                    }
                }
                "ok".into()
            }),
        );
    }

    /// s168c：apply/native 同步的基座换代写入点——`cached_html` 更新后把内容就地
    /// 写进回调当前持有的快照 Arc 并 bump `DOM_VIEW_GEN`。快照 Arc 被回调闭包捕获
    /// 无法换装（engine `DOM_VIEW_GEN` 文档），基座刷新此前只发生在「重注册换新
    /// Arc」站点；runner 探测环武装一次化（form-url-encoding 回归修）后 apply 到
    /// 下一脚本之间无重注册——s143 契约「查询基座 = 最新 cached_html（已含已应用
    /// 前缀的落地效果）」在游标已发布、基座滞后的窗口失配：handle 视图重放区间
    /// `[applied..count)` 为空、基座缺动态元素，gCS-by-handle 恒返空串（WPT
    /// stylesheet-media-change-no-fetch 实证：drain 后 `gCS(p).color === ''`）。
    /// 内容相同跳过（差分基线刷新的等值回程不空转换代）。
    fn sync_dom_html_bridge(&self) {
        let Some(arc) = self.dom_html_bridge.as_ref() else {
            return;
        };
        let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
        if *guard == self.cached_html {
            return;
        }
        *guard = self.cached_html.clone();
        drop(guard);
        zero_engine::js_dom_bridge::bump_dom_view_gen();
    }

    /// js-dom M3 R100：应用共享队列的**新增尾部**（`applied_mutations` 游标起）。
    ///
    /// 共享 append-only 队列使读回调（`__zw_get_text_handle` 等 latest-wins 查询）在
    /// 任意后续 execute 中都能看到全量历史——HEAD 的「run_page_scripts 队列不清空」
    /// 语义的显式化。apply 只取尾部（旧批已应用到活 DOM，重放会重复建节点/重复插入）。
    /// 正置 handle→selector 表作为 apply 的持久翻译层（跨 execute 旧 handle 的写
    /// mutation 锚定回 selector）。apply 后 merge handle map + 双表发布。
    fn apply_pending_shared_mutations(&mut self) -> Result<(), WebViewError> {
        // T26（DF1-F1）：重入护栏在 flush 入口持有、函数出口（Drop）清除——单步与
        // 两步路径整体覆盖。round 2（DF2-F1）：护栏此前只在两步路径的
        // apply_mutations_subset 内部置位，单步路径（纯结构/纯样式批）尾部的换代
        // 通知 execute_script 在护栏 false 下重入本函数——换代钩子若再排队 mutation
        // （或 mutation-writing 定时器链每层被 drain 一个 pending 回调补给），嵌套
        // apply 逐层递归（每层整管线 render + execute）直至栈耗尽。置位期间嵌套
        // 尾部 apply 跳过：嵌套脚本新排队的 mutation 留给下次 flush（既有生产者
        // 语义）。round 2（DF2-F2）：守卫经 Drop 清除——空批早退、批硬错 Err 分支、
        // panic unwind 全部出口复位，不残留置位卡死后续 flush。
        let _flush_guard = ApplyingMutationsGuard::arm(&self.applying_mutations);
        let tail: Vec<DomMutation> = {
            let guard = self.shared_mutations.lock().unwrap_or_else(|e| e.into_inner());
            guard[self.applied_mutations.min(guard.len())..].to_vec()
        };
        if tail.is_empty() {
            return Ok(());
        }
        // R342：批内混合「结构 + 样式」mutation 时走两步 apply——结构先落，重算样式作
        // 过渡基线（css-transitions §starting-of-transitions 的 before-change style；
        // ≈ 真浏览器 gCS flush 的强制样式更新），样式后落并把基线预置给动画时钟泵的
        // 首次 tick。WPT 事件用例（Event-dispatch-on-disabled-elements 等）在一个脚本
        // 轮次内「建元素 + 写 transition/animation」排队同批，单步 apply 会把终态样式
        // 写进检测基线（old==new），transition/animation 永不启动。纯结构或纯样式批
        // 走原单步路径（零行为变化）。
        let is_style = |m: &DomMutation| {
            matches!(
                m,
                DomMutation::SetStyle { .. }
                    | DomMutation::RemoveStyle { .. }
                    | DomMutation::SetStyleOnHandle { .. }
                    | DomMutation::RemoveStyleOnHandle { .. }
            )
        };
        let has_style = tail.iter().any(is_style);
        let has_structure = tail.iter().any(|m| !is_style(m));
        // 刀72：barrier 批不入两步切分——partition 会重排 mutation 把 barrier 挪出
        // 原位（flush 点位置语义丢失），交下方分段路径按队列序处理。
        let has_barrier = tail.iter().any(|m| matches!(m, DomMutation::StyleFlushBarrier));
        if has_style && has_structure && !has_barrier {
            let (structure, styles_only): (Vec<_>, Vec<_>) = tail.iter().cloned().partition(|m| !is_style(m));
            self.apply_mutations_subset(&structure);
            self.pipeline.restyle_cached_baseline();
            let baseline = self.pipeline.cached_styles_snapshot();
            self.apply_mutations_subset(&styles_only);
            self.pipeline.seed_transition_baseline(baseline);
            return Ok(());
        }
        // R100：未 load_html 的直接调用方（wasm_bridge/edge 类测试）——pipeline 无
        // cached_doc，先按当前 cached_html（空则最小空页）初始化渲染一次，使 apply
        // 有活 DOM 可落（旧行为：execute 路径不 apply，无此需求；本函数引入 apply 后
        // 补的等价初始化）。
        if self.pipeline.cached_doc_shared().is_none() {
            let html = if self.cached_html.is_empty() {
                "<html><body></body></html>".to_string()
            } else {
                self.cached_html.clone()
            };
            let result = self.pipeline.render_html(&html, &self.cached_css);
            self.last_render = Some(self.absorb_render_result(&result));
        }
        // 刀72：StyleFlushBarrier 分段 apply——barrier 是 gCS 强制样式更新（style
        // change event 边界，css-transitions §starting-of-transitions）在共享队列里
        // 的落点：段经 [`Self::apply_mutations_subset`] 落 DOM（render 路径把该段
        // 计算值写入 cached_styles），段间快照作下段 before-change 基线，尾段 seed
        // 给动画钟首次 tick 的过渡检测。缺此分段时同轮「建元素+gCS flush+改类」批
        // （WPT dom/events webkit-transition-end-event 形）单步 apply 把终态样式
        // 写进基线（old==new），transition 永不启动＝页级 Timeout。无 barrier 批
        // 走原单步/两步路径零漂移。barrier 本身不落 DOM，游标按条数补推进
        // （空段 apply_mutations_subset 早退不推进）。
        if has_barrier {
            let mut segments: Vec<Vec<DomMutation>> = vec![Vec::new()];
            let mut barrier_count = 0usize;
            for m in tail {
                if matches!(m, DomMutation::StyleFlushBarrier) {
                    segments.push(Vec::new());
                    barrier_count += 1;
                } else if let Some(last) = segments.last_mut() {
                    last.push(m);
                }
            }
            let seg_total = segments.len();
            // 边界快照逐段收集后按「节点最早出现界」折叠成 seed 基线：一次 drain 可
            // 含多个测试各自的 gCS 边界（EventListener-invoke-legacy 形，elem1 的
            // before-change 在界 1、elem2 在界 2），任何单一 vintage 快照都顾此失彼
            // ——取尾界快照会让早界变更节点的 old==new（过渡永不启动＝测试挂死）。
            // 每节点的正确 before-change vintage 恰是含该节点的最早界快照值（其后
            // 各界该节点值恒等于终态，直至其样式变更段）；尾段新建节点不入任何界
            // 快照＝无 before-change（css-transitions：新建元素不起过渡）。
            let mut boundary_snaps = Vec::with_capacity(seg_total.saturating_sub(1));
            for (i, seg) in segments.iter().enumerate() {
                self.apply_mutations_subset(seg);
                if i + 1 < seg_total {
                    boundary_snaps.push(self.pipeline.cached_styles_snapshot());
                }
            }
            self.applied_mutations += barrier_count;
            zero_engine::js_dom_bridge::publish_mut_applied_cursor(self.applied_mutations);
            if !boundary_snaps.is_empty() {
                let mut merged = HashMap::new();
                for snap in &boundary_snaps {
                    for (nid, style) in snap {
                        merged.entry(*nid).or_insert_with(|| style.clone());
                    }
                }
                self.pipeline.seed_transition_baseline(merged);
            }
            return Ok(());
        }
        let forward = self.persistent_handle_forward();
        if !self.script_batch_active {
            self.refresh_iframe_paint_documents();
        }
        let applied = match self
            .pipeline
            .render_with_dom_mutations_persistent(&tail, &self.cached_css, Some(&forward))
        {
            Ok(applied) => applied,
            Err(e) => {
                // uievents-compat 尾簇 9：批硬错（如悬垂 child handle——apply_dom_mutations_full
                // 的 P19 钉死语义不 lenient）不再**吞咽重试**。旧路径 Err 上抛后被探测环
                // `let _` 吞掉、游标不推进，同批每轮 flush 重选重败——共享队列从此永久
                // 卡死（批尾全部 mutation 连带丢失 + 后续批永远轮不到）。改 warn + 丢弃
                // 本批并推进游标：单批可恢复性让位队列整体活性；镜像侧由 shim html 刷新
                // （refresh_if_html_changed）按 shim 真相（唯一真相源）重建兜底。
                tracing::warn!("apply_pending_shared_mutations: batch dropped: {e}");
                self.applied_mutations += tail.len();
                return Ok(());
            }
        };
        let (render_result, html_snapshot, handles) = applied;
        if let Some(mutated) = html_snapshot {
            self.cached_html = mutated;
            // s168c：基座就地换代（游标发布配对——见 sync_dom_html_bridge 文档）。
            self.sync_dom_html_bridge();
        }
        self.applied_mutations += tail.len();
        // R383a 配对发布（editing-compat attr 门轮，2026-10-31）：游标此前只在 R348
        // 重绑注册站发布——apply 换代（`__zw_apply_generation_bump`）与游标发布之间
        // 存在同 turn 窗口：shim 侧跨代际桶判定（R383/R383a）在该窗口读到的已应用
        // 前缀滞后一批，已落基座的条目被当 pending 重并（语料 inline-host 多子测页
        // 实证 60 案退化）。apply 即发布同值（随后的注册站发布幂等），窗口收口。
        zero_engine::js_dom_bridge::publish_mut_applied_cursor(self.applied_mutations);
        self.merge_handle_selectors(&handles);
        // slice33：apply 成功即履行 R100 失效契约（见 evict_removed_identities 文档）。
        self.evict_removed_identities(&tail, &handles);
        if let Some(render_result) = &render_result {
            self.last_render = Some(self.absorb_render_result(render_result));
        }
        // R150：apply 后重渲染，布局已变——刷新 gBCR 快照。
        self.refresh_layout_rect_snapshot();
        // R379/pa2b（js-dom M4，pending-apply RFC）：apply 代际换代通知——host 真相
        // 已更新，shim 侧同步补偿状态（移除标记 + 融合基底缓存）整体作废。此前
        // apply 完成对 shim 完全无感（pa1 审计 §4.3 实证的空白；SetDomSnapshot 钩子
        // 只覆盖导航形态）。失败静默（钩子缺失 = 旧 shim 版本，零影响）。
        let _ = self.execute_script(
            "if (typeof globalThis.__zw_apply_generation_bump === 'function') globalThis.__zw_apply_generation_bump();",
        );
        Ok(())
    }

    /// 汇总当前仍可用于 handle 回落的 selector。
    ///
    /// renderer 的 `apply_dom_mutations_and_render` 也走这张表：换代后 NodeId
    /// 失效时，`SetStyleOnHandle` 仍能按唯一 selector 落到原 iframe。
    /// `selector_handle_map` 是 selector→handle，同一 selector 只留一个 handle。
    /// 页面稍后用新 handle 查询同一 iframe 时，创建时的 `__n{n}` 会从倒置表消失。
    /// `handle_selector_forward` 按 handle 保留创建时的 selector，回落必须读它。
    fn persistent_handle_forward(&self) -> std::collections::HashMap<String, String> {
        let mut forward = self.handle_selector_ledger.clone();
        {
            let fwd = self.handle_selector_forward.lock().unwrap_or_else(|e| e.into_inner());
            for (handle, selector) in fwd.iter() {
                forward.insert(handle.clone(), selector.clone());
            }
        }
        {
            let sel_map = self.selector_handle_map.lock().unwrap_or_else(|e| e.into_inner());
            for (selector, handle) in sel_map.iter() {
                forward.entry(handle.clone()).or_insert_with(|| selector.clone());
            }
        }
        for (handle, selector) in &self.batch_handle_selectors {
            forward.insert(handle.clone(), selector.clone());
        }
        for (handle, selector) in zero_engine::js_dom_bridge::adopt_forward_pairs() {
            forward.entry(handle).or_insert(selector);
        }
        forward
    }

    /// js-dom M3 R100：把 apply 返回的 handle→selector 映射 merge 进持久反查表
    /// （`selector_handle_map`，倒置）并发布正置表到 engine thread-local
    /// （`publish_forward_handle_map`——host 回调如 `__zw_get_tag_handle` 的跨
    /// execute 回落查询源）。apply 底座三路径（`apply_dom_mutations_and_render`
    /// 的 renderer drain、`apply_mutations_subset`——flush 与
    /// `execute_script_with_dom` 共用；`apply_pending_shared_mutations`——
    /// pending 共享变更臂）统一走此 helper，保证任一路径建立的 handle 后续
    /// 可锚定。R145：正置镜像（`handle_selector_forward`）同批 merge——
    /// `__zw_selector_for_handle` 回调的读取源。刀k409：出版 forward 与 `fwd`
    /// 另补收养 fresh 对（`adopt_forward_pairs`）——收养 handle 不进倒置表
    /// （k233 过滤），宿主读回调的正置地址源由此保持 fresh。
    fn merge_handle_selectors(&mut self, handles: &std::collections::HashMap<String, String>) {
        if handles.is_empty() {
            return;
        }
        let mut fwd = self.handle_selector_forward.lock().unwrap_or_else(|e| e.into_inner());
        let forward = {
            let mut sel_map = self.selector_handle_map.lock().unwrap_or_else(|e| e.into_inner());
            for (handle, sel) in handles {
                // 刀k233：收养绑定不进 JS 反查视图（sel→handle 倒置表）。收养句柄
                //（BindHandleToSel wire，knife228 案卷）的唯一职责是坐标刷新——
                // apply 局部 handle_selectors 喂 `adopt_after_apply` 重算 fresh 坐标，
                // 正置 `fwd` 保留供宿主回落查询；进倒置表则把收养 sel 从
                // `__zw_handle_for_selector` 的 base miss 翻成 hit，激活全部既有
                // 反查消费面的 handle 域分支：UA 指针/键盘派发的 r145 键域选择
                //（part06 `r145Handle = __zw_handle_for_selector(sel)`）把整条派发
                // 劫到 handle 域 listener store（页面 listener 注册在 sel 域 proxy
                // 上）→ 事件静默丢失（disabled-event-dispatch「parent received
                // pointerdown expected true got false」＋focus-keyboard/interestfor/
                // menuitem/popover-focus 同签名，全量腿 -22 实证）。k233 自有消费面
                // （R100 part05:2332、tag-enum part06:758）已各自 gate；本过滤在
                // 出版点收口，k233 之前就存在的消费面与未来新增面按 base 语义命中。
                // 判据走 engine `adopt_is_registered_sel`（ADOPT_HANDLE_BY_SEL 注册
                // 章——与 apply 同线程 thread-local，merge 时点已含本批注册）。
                if zero_engine::js_dom_bridge::adopt_is_registered_sel(sel) {
                    fwd.insert(handle.clone(), sel.clone());
                    continue;
                }
                sel_map.insert(sel.clone(), handle.clone());
                fwd.insert(handle.clone(), sel.clone());
            }
            // 刀k409（wptfyi-html）：出版 forward 补入收养 fresh 对——出版表此前仅由
            // sel_map 倒置投影派生，收养 handle 被 k233 过滤挡在 sel_map 外＝宿主读
            // 回调（`__zw_get_attr_handle`/`__zw_has_attr_handle`/text/tag 的 doc 回
            // 落层与 `__zw_resolve_handle_selector`）对收养元素恒 miss／stale：注册
            // 冻结章是注册时刻位次 canonical，fixture remove+re-append 后位次漂移，
            // 冻结章解析落空或落错元素（popover-focus 隐 popover walk 三层假阴定谳，
            // evidence/2026-12-16-k408-popover-focus-cascade-diagnosis.md——K408D
            // adoptLv 持 fresh 而 r5247/宿主通道全空）。`adopt_forward_pairs`（k316）
            // 产 fresh 优先、注册冻结章回落对；ADOPT_FRESH_BY_HANDLE 由
            // adopt_after_apply／reanchor 随 NodeId 换代维护、死绑定批尾修剪（生命
            // 周期属主，已移除节点不入出版表）。`fwd` 同步覆写刷新——`fwd` 跨批累计
            // 不重建，stale 冻结章会在 `__zw_selector_for_handle`（R5247）面滞留。
            // 仅扩正置视图；倒置表过滤（r145 键域劫持防护）不受扰。
            let mut forward = sel_map
                .iter()
                .map(|(s, h)| (h.clone(), s.clone()))
                .collect::<std::collections::HashMap<String, String>>();
            for (handle, sel) in zero_engine::js_dom_bridge::adopt_forward_pairs() {
                forward.insert(handle.clone(), sel.clone());
                fwd.insert(handle, sel);
            }
            forward
        };
        zero_engine::js_dom_bridge::publish_forward_handle_map(Some(std::sync::Arc::new(std::sync::Mutex::new(
            forward,
        ))));
    }

    /// slice33（RP-3 跨文档残影）：Remove/RemoveHandle 应用成功后，清除被移除节点
    /// 在 `selector_handle_map`（sel→handle）的绑定——`apply_dom_mutations_full`
    /// 契约文档（js-dom M4 R100）明确「调用方在结构性 Remove/RemoveHandle 应用后
    /// 应失效对应条目」，此前三个 apply 路径均未履行。不清除的后果：unique
    /// selector 按文档位次生成（同 id 多命中元素、同位次重建元素都复用同一条
    /// 结构选择器），新节点经 `__zw_handle_for_selector` 命中被移除节点的残端
    /// handle，query wrap（`_zwQueryWrapIdentity`）复活死 identity——移除后同位
    /// 重建的同 id 元素读到旧节点内容（gamma 换血残影根因，跨文档探针
    /// zw33-timeline2.mjs 实证 `__zw_handle_for_selector(div:nth-child(7))` 在
    /// γ2 移除、γ3 同位落位后仍返 `__n0`）。
    /// `handle_selector_forward`（handle→sel）只清反向可锚定的条目：JS 已持有的
    /// 旧 proxy 读回落（R3029 removedNodes 语义）不受影响。
    /// slice33 缺陷轮 S-2：`Remove { selector }` 臂与 RemoveHandle 臂同款「同批
    /// rebuild 且等值则跳过」守卫——`batch_handles` 为本次 apply 重建的 handle→sel
    /// 账（render_with_dom_mutations 第 3 元，仅含 apply 后仍在树内的 handle）：同批
    /// 先 Remove 旧位又重建同选择器新节点时，post-apply 绑定已指向新 handle，无条件
    /// 删会误杀新绑定。batch 成员仅 post-apply-live，同批建又删的 handle 不在内，
    /// 不会守卫穿透。
    fn evict_removed_identities(
        &mut self,
        mutations: &[DomMutation],
        batch_handles: &std::collections::HashMap<String, String>,
    ) {
        if mutations.is_empty() {
            return;
        }
        let mut fwd = self.handle_selector_forward.lock().unwrap_or_else(|e| e.into_inner());
        let mut sel_map = self.selector_handle_map.lock().unwrap_or_else(|e| e.into_inner());
        for mutation in mutations {
            match mutation {
                DomMutation::Remove { selector } => {
                    if sel_map.get(selector).is_some_and(|cur| batch_handles.contains_key(cur)) {
                        continue;
                    }
                    sel_map.remove(selector);
                }
                DomMutation::RemoveHandle { handle } => {
                    if let Some(sel) = fwd.remove(handle)
                        && sel_map.get(&sel).map(|h| h == handle).unwrap_or(false)
                    {
                        sel_map.remove(&sel);
                    }
                }
                _ => {}
            }
        }
    }

    /// 注入 CSS（重新渲染）。
    pub fn inject_css(&mut self, css: &str) -> WebViewRenderResult {
        if !self.cached_css.is_empty() {
            self.cached_css.push('\n');
        }
        self.cached_css.push_str(css);
        self.sync_pipeline_page_state();
        let html = if self.cached_html.is_empty() {
            "<html><body></body></html>"
        } else {
            &self.cached_html
        };
        let result = self.pipeline.render_html(html, &self.cached_css);
        let render_result = self.absorb_render_result(&result);
        self.last_render = Some(render_result.clone());
        render_result
    }

    /// 注册 Service Worker。
    ///
    /// 返回新注册的 ID。
    pub fn register_service_worker(&mut self, script_url: &str, scope: &str, origin: &str) -> u64 {
        self.sw_registry.register(script_url, scope, origin)
    }

    /// 安装 Service Worker。
    ///
    /// 将指定 ID 的 SW 推进到 `Installed` 状态。
    pub fn install_service_worker(&mut self, id: u64) -> bool {
        self.sw_registry.install(id)
    }

    /// 激活 Service Worker。
    ///
    /// 将指定 ID 的 SW 推进到 `Activated` 状态，使其可以拦截 fetch 请求。
    pub fn activate_service_worker(&mut self, id: u64) -> bool {
        self.sw_registry.activate(id)
    }

    /// 注销 Service Worker。
    pub fn unregister_service_worker(&mut self, id: u64) -> bool {
        self.sw_registry.unregister(id)
    }

    /// 获取 Service Worker 注册表（只读）。
    pub fn service_worker_registry(&self) -> &ServiceWorkerRegistry {
        &self.sw_registry
    }

    /// 获取 Service Worker 注册表（可变）。
    pub fn service_worker_registry_mut(&mut self) -> &mut ServiceWorkerRegistry {
        &mut self.sw_registry
    }

    /// Fetch, evaluate, install, and activate a Service Worker through the
    /// in-process [`ServiceWorkerManager`].
    ///
    /// `document_url` supplies the registration client's security context.
    /// Script and scope URLs are resolved against it and must remain same-origin.
    pub fn register_service_worker_runtime(
        &mut self,
        script_url: &str,
        scope: Option<&str>,
        document_url: &str,
    ) -> Result<u64, WebViewError> {
        let (script_url, scope, origin) = Self::validate_service_worker_registration(script_url, scope, document_url)?;
        let client_id = format!(
            "{}:{}",
            self.service_worker_client_id,
            self.service_worker_client_generation.load(Ordering::Relaxed)
        );
        {
            let mut manager = self
                .sw_manager
                .lock()
                .map_err(|_| WebViewError::Script("Service Worker manager lock poisoned".into()))?;
            manager
                .observe_window_client(&client_id, document_url)
                .map_err(|error| WebViewError::Script(error.to_string()))?;
            if let Some(registration_id) = manager
                .matching_registration(
                    script_url.as_str(),
                    scope.as_str(),
                    &origin,
                    ServiceWorkerScriptType::Classic,
                    ServiceWorkerUpdateViaCache::Imports,
                )
                .map_err(|error| WebViewError::Script(error.to_string()))?
            {
                return Ok(registration_id);
            }
        }
        let script = Self::fetch_service_worker_main_script(
            script_url.as_str(),
            document_url,
            self.service_worker_script_fetcher.as_ref(),
            self.script_source_fetcher.as_ref(),
            self.http_client.timeout_secs,
            true,
        )
        .map_err(|error| WebViewError::Script(format!("Service Worker fetch failed: {error}")))?;
        let source_fetcher = self.script_source_fetcher.clone();
        let response_fetcher = self.service_worker_script_fetcher.clone();
        let mut manager = self
            .sw_manager
            .lock()
            .map_err(|_| WebViewError::Script("Service Worker manager lock poisoned".into()))?;
        let registration_id = manager
            .start_evaluation(script_url.as_str(), scope.as_str(), &origin, &script)
            .map_err(|error| WebViewError::Script(error.to_string()))?;
        Self::wait_for_service_worker_evaluation(
            &mut manager,
            &self.service_worker_event_backlog,
            registration_id,
            source_fetcher.as_ref(),
            response_fetcher.as_ref(),
            self.fetch_handler.as_ref(),
            30,
        )
        .map_err(WebViewError::Script)?;
        Ok(registration_id)
    }

    /// Drain Service Worker manager events and advance lifecycle state.
    pub fn poll_service_worker_runtime_events(&mut self) -> Vec<ServiceWorkerManagerEvent> {
        self.drain_async_callbacks();
        let fetchers = ServiceWorkerFetchers {
            source: self.script_source_fetcher.clone(),
            response: self.service_worker_script_fetcher.clone(),
            worker: self.fetch_handler.clone(),
        };
        let events = self
            .sw_manager
            .lock()
            .ok()
            .and_then(|mut manager| {
                Self::poll_service_worker_manager(&mut manager, &fetchers, self.http_client.timeout_secs).ok()
            })
            .unwrap_or_default();
        Self::store_service_worker_fetch_events(&self.service_worker_event_backlog, events)
    }

    /// Inspect one real Service Worker registration version.
    pub fn service_worker_runtime_registration(
        &self,
        registration_id: u64,
    ) -> Option<zero_storage::ServiceWorkerRegistration> {
        self.sw_manager
            .lock()
            .ok()
            .and_then(|manager| manager.registration(registration_id).cloned())
    }

    /// Inspect real version slots for an origin/scope key.
    pub fn service_worker_runtime_slots(
        &self,
        key: &ServiceWorkerRegistrationKey,
    ) -> Option<ServiceWorkerVersionSlots> {
        self.sw_manager.lock().ok().and_then(|manager| manager.slots(key))
    }

    /// Activate a waiting real Service Worker replacement.
    pub fn activate_waiting_service_worker_runtime(&mut self, registration_id: u64) -> Result<(), WebViewError> {
        self.sw_manager
            .lock()
            .map_err(|_| WebViewError::Script("Service Worker manager lock poisoned".into()))?
            .activate_waiting(registration_id)
            .map_err(|error| WebViewError::Script(error.to_string()))
    }

    fn validate_service_worker_registration(
        script_url: &str,
        scope: Option<&str>,
        document_url: &str,
    ) -> Result<(url::Url, url::Url, String), WebViewError> {
        validate_service_worker_registration_for_document(script_url, scope, document_url)
            .map_err(|error| WebViewError::Script(error.to_string()))
    }

    fn register_service_worker_host_callbacks(
        sandbox: &mut dyn zero_script_sandbox::Sandbox,
        context: ServiceWorkerHostContext,
    ) {
        let ServiceWorkerHostContext {
            manager,
            fetchers,
            page_url,
            client_id,
            client_generation,
            event_backlog,
            timeout_secs,
        } = context;
        let source_fetcher = fetchers.source;
        let response_fetcher = fetchers.response;
        let worker_fetcher = fetchers.worker;
        let poll_fetchers = ServiceWorkerFetchers {
            source: source_fetcher.clone(),
            response: response_fetcher.clone(),
            worker: worker_fetcher.clone(),
        };
        let controller_page_url = page_url.clone();
        let register_manager = manager.clone();
        let register_page_url = page_url.clone();
        let register_client_id = client_id.clone();
        let register_client_generation = client_generation.clone();
        let register_source_fetcher = source_fetcher.clone();
        let register_response_fetcher = response_fetcher.clone();
        let register_worker_fetcher = worker_fetcher.clone();
        let register_event_backlog = event_backlog.clone();
        sandbox.register_callback(
            "__zw_sw_register",
            Box::new(move |args| {
                let script_input = args.first().map(String::as_str).unwrap_or("");
                let scope_input = (args.get(3).map(String::as_str) == Some("true"))
                    .then(|| args.get(1).map(String::as_str).unwrap_or(""));
                let update_via_cache = match args.get(4).map(String::as_str) {
                    Some("all") => ServiceWorkerUpdateViaCache::All,
                    Some("none") => ServiceWorkerUpdateViaCache::None,
                    _ => ServiceWorkerUpdateViaCache::Imports,
                };
                let script_type = match args.get(5).map(String::as_str) {
                    Some("module") => ServiceWorkerScriptType::Module,
                    _ => ServiceWorkerScriptType::Classic,
                };
                let top_level_document_url = match register_page_url.lock() {
                    Ok(url) => url.clone(),
                    Err(_) => {
                        return serde_json::json!({
                            "ok": false,
                            "error": "page URL lock poisoned",
                            "errorName": "TypeError",
                        })
                        .to_string();
                    }
                };
                let requested_document_url = args.get(2).map(String::as_str).unwrap_or("");
                let document_url = if requested_document_url.is_empty() {
                    top_level_document_url.clone()
                } else {
                    // https://w3c.github.io/ServiceWorker/#service-worker-container-register
                    // The registration client URL comes from the invoking global; inherited
                    // `about:blank` has no independent registration origin, so use the host
                    // document URL while still rejecting explicit cross-origin client URLs.
                    let requested = url::Url::parse(requested_document_url).ok();
                    let is_inherited_blank = requested
                        .as_ref()
                        .is_some_and(|url| url.scheme() == "about" && url.path() == "blank");
                    if requested.is_none() || is_inherited_blank {
                        top_level_document_url.clone()
                    } else {
                        let allowed = url::Url::parse(&top_level_document_url)
                            .ok()
                            .zip(requested.as_ref())
                            .is_some_and(|(top_level, requested)| top_level.origin() == requested.origin());
                        if !allowed {
                            return serde_json::json!({
                                "ok": false,
                                "error": "Service Worker document URL origin mismatch",
                                "errorName": "SecurityError",
                            })
                            .to_string();
                        }
                        requested_document_url.to_string()
                    }
                };
                let (script_url, scope, origin, needs_allowed_scope) =
                    match validate_service_worker_registration_for_document(script_input, scope_input, &document_url) {
                        Ok((script_url, scope, origin)) => (script_url, scope, origin, false),
                        Err(error)
                            if error.kind == ServiceWorkerRegistrationErrorKind::Security
                                && error.message == "Service Worker scope exceeds the script directory" =>
                        {
                            // Service-Worker-Allowed header 可在主脚本响应里放宽 scope 上限；
                            // 先以允许根路径的宽松上限解析 URL，取回响应头后再按实际响应复核。
                            match validate_service_worker_registration_for_document_with_allowed_scope(
                                script_input,
                                scope_input,
                                &document_url,
                                Some("/"),
                            ) {
                                Ok((script_url, scope, origin)) => (script_url, scope, origin, true),
                                Err(error) => {
                                    return serde_json::json!({
                                        "ok": false,
                                        "error": error.message,
                                        "errorName": error.kind.exception_name(),
                                    })
                                    .to_string();
                                }
                            }
                        }
                        Err(error) => {
                            return serde_json::json!({
                                "ok": false,
                                "error": error.message,
                                "errorName": error.kind.exception_name(),
                            })
                            .to_string();
                        }
                    };
                let result = (|| -> Result<(u64, bool), ServiceWorkerMainScriptFetchError> {
                    let current_client_id = format!(
                        "{}:{}",
                        register_client_id,
                        register_client_generation.load(Ordering::Relaxed)
                    );
                    {
                        let mut manager = register_manager
                            .lock()
                            .map_err(|_| "Service Worker manager lock poisoned".to_string())?;
                        manager
                            .observe_window_client(&current_client_id, &document_url)
                            .map_err(|error| error.to_string())?;
                        if let Some(registration_id) = manager
                            .matching_registration(
                                script_url.as_str(),
                                scope.as_str(),
                                &origin,
                                script_type,
                                update_via_cache,
                            )
                            .map_err(|error| error.to_string())?
                        {
                            return Ok((registration_id, true));
                        }
                    }
                    let (source, allowed_scope_header) = Self::fetch_service_worker_main_script_with_headers(
                        script_url.as_str(),
                        &document_url,
                        register_response_fetcher.as_ref(),
                        register_source_fetcher.as_ref(),
                        timeout_secs,
                        true,
                    )?;
                    if needs_allowed_scope
                        && let Err(error) = validate_service_worker_registration_for_document_with_allowed_scope(
                            script_input,
                            scope_input,
                            &document_url,
                            allowed_scope_header.as_deref(),
                        )
                    {
                        return Err(ServiceWorkerMainScriptFetchError {
                            message: error.message.to_string(),
                            exception_name: error.kind.exception_name(),
                        });
                    }
                    let mut manager = register_manager
                        .lock()
                        .map_err(|_| "Service Worker manager lock poisoned".to_string())?;
                    let registration_id = manager
                        .start_registration(
                            script_url.as_str(),
                            scope.as_str(),
                            &origin,
                            &source,
                            script_type,
                            update_via_cache,
                        )
                        .map_err(|error| error.to_string())?;
                    let completed = Self::wait_for_service_worker_evaluation(
                        &mut manager,
                        &register_event_backlog,
                        registration_id,
                        register_source_fetcher.as_ref(),
                        register_response_fetcher.as_ref(),
                        register_worker_fetcher.as_ref(),
                        timeout_secs,
                    )?;
                    Ok(match completed {
                        ServiceWorkerEvaluationResult::UpdateChecked {
                            registration_id,
                            changed,
                        } => (registration_id, !changed),
                        ServiceWorkerEvaluationResult::Evaluated => (registration_id, false),
                    })
                })();
                match result {
                    Ok((id, existing)) => serde_json::json!({
                        "ok": true,
                        "id": id,
                        "existing": existing,
                    })
                    .to_string(),
                    Err(error) => serde_json::json!({
                        "ok": false,
                        "error": error.message,
                        "errorName": error.exception_name,
                    })
                    .to_string(),
                }
            }),
        );

        let push_manager = manager.clone();
        sandbox.register_callback(
            "__zw_sw_push",
            Box::new(move |args| {
                let scope = args.first().map(String::as_str).unwrap_or("");
                let data_arg = args.get(1).map(String::as_str).unwrap_or("__zw_null__");
                let data = if data_arg == "__zw_null__" {
                    None
                } else if data_arg.is_empty() {
                    Some(Vec::new())
                } else {
                    let mut bytes = Vec::new();
                    for part in data_arg.split(',') {
                        match part.parse::<u8>() {
                            Ok(byte) => bytes.push(byte),
                            Err(_) => {
                                return serde_json::json!({
                                    "ok": false,
                                    "error": "invalid push data byte",
                                })
                                .to_string();
                            }
                        }
                    }
                    Some(bytes)
                };
                match push_manager.lock() {
                    Ok(mut manager) => match manager.dispatch_push(scope, data) {
                        Ok(Some(id)) => serde_json::json!({"ok": true, "id": id}).to_string(),
                        Ok(None) => serde_json::json!({
                            "ok": false,
                            "error": "no active Service Worker for scope",
                        })
                        .to_string(),
                        Err(error) => serde_json::json!({
                            "ok": false,
                            "error": error.to_string(),
                        })
                        .to_string(),
                    },
                    Err(_) => serde_json::json!({
                        "ok": false,
                        "error": "Service Worker manager lock poisoned",
                    })
                    .to_string(),
                }
            }),
        );

        let background_fetch_manager = manager.clone();
        sandbox.register_callback(
            "__zw_sw_background_fetch",
            Box::new(move |args| {
                let scope = args.first().map(String::as_str).unwrap_or("");
                let event_type = args.get(1).map(String::as_str).unwrap_or("");
                let payload_json = args.get(2).map(String::as_str).unwrap_or("");
                match background_fetch_manager.lock() {
                    Ok(mut manager) => match manager.dispatch_background_fetch(scope, event_type, payload_json) {
                        Ok(Some(id)) => serde_json::json!({"ok": true, "id": id}).to_string(),
                        Ok(None) => serde_json::json!({
                            "ok": false,
                            "error": "no active Service Worker for scope",
                        })
                        .to_string(),
                        Err(error) => serde_json::json!({
                            "ok": false,
                            "error": error.to_string(),
                        })
                        .to_string(),
                    },
                    Err(_) => serde_json::json!({
                        "ok": false,
                        "error": "Service Worker manager lock poisoned",
                    })
                    .to_string(),
                }
            }),
        );

        let observe_client_manager = manager.clone();
        sandbox.register_callback(
            "__zw_sw_observe_window_client",
            Box::new(move |args| {
                let client_id = args.first().map(String::as_str).unwrap_or("");
                let client_url = args.get(1).map(String::as_str).unwrap_or("");
                let frame_type = args.get(2).map(String::as_str).unwrap_or("top-level");
                let result = observe_client_manager
                    .lock()
                    .map_err(|_| "Service Worker manager lock poisoned".to_string())
                    .and_then(|mut manager| {
                        manager
                            .observe_window_client_with_frame_type(client_id, client_url, frame_type)
                            .map_err(|error| error.to_string())
                    });
                match result {
                    Ok(()) => serde_json::json!({"ok": true}).to_string(),
                    Err(error) => serde_json::json!({"ok": false, "error": error}).to_string(),
                }
            }),
        );

        let remove_client_manager = manager.clone();
        sandbox.register_callback(
            "__zw_sw_remove_window_client",
            Box::new(move |args| {
                let client_id = args.first().map(String::as_str).unwrap_or("");
                if let Ok(mut manager) = remove_client_manager.lock() {
                    manager.remove_client(client_id);
                }
                serde_json::json!({"ok": true}).to_string()
            }),
        );

        let update_manager = manager.clone();
        let update_page_url = page_url.clone();
        let update_worker_fetcher = worker_fetcher.clone();
        let update_event_backlog = event_backlog.clone();
        sandbox.register_callback(
            "__zw_sw_update",
            Box::new(move |args| {
                let Some(registration_id) = args.first().and_then(|value| value.parse::<u64>().ok()) else {
                    return serde_json::json!({"ok": false, "error": "invalid registration id"}).to_string();
                };
                let document_url = match update_page_url.lock() {
                    Ok(url) => url.clone(),
                    Err(_) => {
                        return serde_json::json!({"ok": false, "error": "page URL lock poisoned"}).to_string();
                    }
                };
                let result = (|| -> Result<(u64, bool), ServiceWorkerMainScriptFetchError> {
                    let document = url::Url::parse(&document_url).map_err(|_| "invalid Service Worker document URL")?;
                    let (script_url, bypass_cache) = {
                        let manager = update_manager
                            .lock()
                            .map_err(|_| "Service Worker manager lock poisoned".to_string())?;
                        if let Some((candidate_id, changed)) = manager
                            .coalesced_update_candidate(registration_id)
                            .map_err(|error| error.to_string())?
                        {
                            return Ok((candidate_id, changed));
                        }
                        let registration = manager
                            .update_target(registration_id)
                            .map_err(|error| error.to_string())?;
                        if registration.origin != document.origin().ascii_serialization() {
                            return Err("Service Worker registration does not exist".into());
                        }
                        (
                            registration.script_url.clone(),
                            registration.update_via_cache != ServiceWorkerUpdateViaCache::All,
                        )
                    };
                    let source = Self::fetch_service_worker_main_script(
                        &script_url,
                        &document_url,
                        response_fetcher.as_ref(),
                        source_fetcher.as_ref(),
                        timeout_secs,
                        bypass_cache,
                    )?;
                    let mut manager = update_manager
                        .lock()
                        .map_err(|_| "Service Worker manager lock poisoned".to_string())?;
                    match manager
                        .start_update(registration_id, &source)
                        .map_err(|error| error.to_string())?
                    {
                        zero_page_runtime::ServiceWorkerUpdateOutcome::Unchanged { registration_id } => {
                            Ok((registration_id, false))
                        }
                        zero_page_runtime::ServiceWorkerUpdateOutcome::Started { registration_id } => {
                            match Self::wait_for_service_worker_evaluation(
                                &mut manager,
                                &update_event_backlog,
                                registration_id,
                                source_fetcher.as_ref(),
                                response_fetcher.as_ref(),
                                update_worker_fetcher.as_ref(),
                                timeout_secs,
                            )? {
                                ServiceWorkerEvaluationResult::UpdateChecked {
                                    registration_id,
                                    changed,
                                } => Ok((registration_id, changed)),
                                ServiceWorkerEvaluationResult::Evaluated => {
                                    Err("Service Worker update comparison result is missing".into())
                                }
                            }
                        }
                    }
                })();
                match result {
                    Ok((registration_id, changed)) => serde_json::json!({
                        "ok": true,
                        "id": registration_id,
                        "changed": changed,
                    })
                    .to_string(),
                    Err(error) => serde_json::json!({
                        "ok": false,
                        "error": error.message,
                        "errorName": error.exception_name,
                    })
                    .to_string(),
                }
            }),
        );

        let snapshot_manager = manager.clone();
        let snapshot_fetchers = poll_fetchers.clone();
        let snapshot_event_backlog = event_backlog.clone();
        sandbox.register_callback(
            "__zw_sw_snapshot",
            Box::new(move |args| {
                let Some(registration_id) = args.first().and_then(|value| value.parse::<u64>().ok()) else {
                    return serde_json::json!({"ok": false, "error": "invalid registration id"}).to_string();
                };
                let Ok(mut manager) = snapshot_manager.lock() else {
                    return serde_json::json!({"ok": false, "error": "manager lock poisoned"}).to_string();
                };
                match Self::poll_service_worker_manager(&mut manager, &snapshot_fetchers, timeout_secs) {
                    Ok(events) => {
                        Self::store_service_worker_fetch_events(&snapshot_event_backlog, events);
                    }
                    Err(error) => {
                        return serde_json::json!({"ok": false, "error": error}).to_string();
                    }
                }
                let Some(registration) = manager.registration(registration_id) else {
                    return serde_json::json!({"ok": false, "error": "registration not found"}).to_string();
                };
                serde_json::json!({
                    "ok": true,
                    "id": registration.id,
                    "scriptURL": registration.script_url,
                    "scope": registration.scope,
                    "updateViaCache": update_via_cache_name(registration.update_via_cache),
                    "state": registration.state.to_string(),
                })
                .to_string()
            }),
        );

        let get_registration_manager = manager.clone();
        let get_registration_fetchers = poll_fetchers.clone();
        let get_registration_event_backlog = event_backlog.clone();
        sandbox.register_callback(
            "__zw_sw_get_registration",
            Box::new(move |args| {
                let client_url = args.first().map(String::as_str).unwrap_or("");
                let Ok(url) = url::Url::parse(client_url) else {
                    return serde_json::json!({"ok": false, "error": "invalid Service Worker client URL"}).to_string();
                };
                let Ok(mut manager) = get_registration_manager.lock() else {
                    return serde_json::json!({"ok": false, "error": "manager lock poisoned"}).to_string();
                };
                match Self::poll_service_worker_manager(&mut manager, &get_registration_fetchers, timeout_secs) {
                    Ok(events) => {
                        Self::store_service_worker_fetch_events(&get_registration_event_backlog, events);
                    }
                    Err(error) => {
                        return serde_json::json!({"ok": false, "error": error}).to_string();
                    }
                }
                let origin = url.origin().ascii_serialization();
                let registration = manager.registration_for_url(&origin, url.as_str());
                serde_json::json!({
                    "ok": true,
                    "registration": registration.map(|registration| serde_json::json!({
                        "id": registration.id,
                        "scriptURL": registration.script_url,
                        "scope": registration.scope,
                        "updateViaCache": update_via_cache_name(registration.update_via_cache),
                        "state": registration.state.to_string(),
                    })),
                })
                .to_string()
            }),
        );

        let state_changes_manager = manager.clone();
        let state_changes_fetchers = poll_fetchers.clone();
        let state_changes_event_backlog = event_backlog.clone();
        sandbox.register_callback(
            "__zw_sw_state_changes",
            Box::new(move |args| {
                let Some(registration_id) = args.first().and_then(|value| value.parse::<u64>().ok()) else {
                    return serde_json::json!({"ok": false, "error": "invalid registration id"}).to_string();
                };
                let after_sequence = args.get(1).and_then(|value| value.parse::<u64>().ok()).unwrap_or(0);
                let Ok(mut manager) = state_changes_manager.lock() else {
                    return serde_json::json!({"ok": false, "error": "manager lock poisoned"}).to_string();
                };
                match Self::poll_service_worker_manager(&mut manager, &state_changes_fetchers, timeout_secs) {
                    Ok(events) => {
                        Self::store_service_worker_fetch_events(&state_changes_event_backlog, events);
                    }
                    Err(error) => {
                        return serde_json::json!({"ok": false, "error": error}).to_string();
                    }
                }
                let Some((latest_sequence, states)) = manager.state_changes_since(registration_id, after_sequence)
                else {
                    return serde_json::json!({"ok": false, "error": "registration not found"}).to_string();
                };
                let claim_clients = manager.claims_clients(registration_id);
                serde_json::json!({
                    "ok": true,
                    "latestSequence": latest_sequence,
                    "states": states.iter().map(ToString::to_string).collect::<Vec<_>>(),
                    "claimClients": claim_clients,
                })
                .to_string()
            }),
        );

        let activate_waiting_manager = manager.clone();
        sandbox.register_callback(
            "__zw_sw_activate_waiting",
            Box::new(move |args| {
                let Some(registration_id) = args.first().and_then(|value| value.parse::<u64>().ok()) else {
                    return serde_json::json!({"ok": false, "error": "invalid registration id"}).to_string();
                };
                let result = activate_waiting_manager
                    .lock()
                    .map_err(|_| "Service Worker manager lock poisoned".to_string())
                    .and_then(|mut manager| {
                        manager
                            .activate_waiting(registration_id)
                            .map_err(|error| error.to_string())
                    });
                match result {
                    Ok(()) => serde_json::json!({"ok": true}).to_string(),
                    Err(error) => serde_json::json!({"ok": false, "error": error}).to_string(),
                }
            }),
        );

        let controlled_client_manager = manager.clone();
        sandbox.register_callback(
            "__zw_sw_has_controlled_client",
            Box::new(move |args| {
                let Some(registration_id) = args.first().and_then(|value| value.parse::<u64>().ok()) else {
                    return serde_json::json!({"ok": false, "error": "invalid registration id"}).to_string();
                };
                let result = controlled_client_manager
                    .lock()
                    .map_err(|_| "Service Worker manager lock poisoned".to_string())
                    .and_then(|manager| {
                        manager
                            .has_controlled_client(registration_id)
                            .map_err(|error| error.to_string())
                    });
                match result {
                    Ok(controlled) => serde_json::json!({"ok": true, "controlled": controlled}).to_string(),
                    Err(error) => serde_json::json!({"ok": false, "error": error}).to_string(),
                }
            }),
        );

        let post_message_manager = manager.clone();
        let post_message_client_id = client_id.clone();
        let post_message_generation = client_generation.clone();
        let post_message_page_url = controller_page_url.clone();
        sandbox.register_callback(
            "__zw_sw_post_message",
            Box::new(move |args| {
                let Some(registration_id) = args.first().and_then(|value| value.parse::<u64>().ok()) else {
                    return serde_json::json!({"ok": false, "error": "invalid registration id"}).to_string();
                };
                let data_json = args.get(1).map(String::as_str).unwrap_or("");
                let transferred_port_ids = args
                    .get(2)
                    .and_then(|value| serde_json::from_str::<Vec<u64>>(value).ok())
                    .unwrap_or_default();
                let data_port_index = args.get(3).and_then(|value| value.parse::<usize>().ok());
                let target_port_id = args.get(4).and_then(|value| value.parse::<u64>().ok());
                let default_client_id = format!(
                    "{}:{}",
                    post_message_client_id,
                    post_message_generation.load(Ordering::Relaxed)
                );
                let client_id = args
                    .get(5)
                    .filter(|value| !value.is_empty())
                    .cloned()
                    .unwrap_or(default_client_id);
                let default_client_url = match post_message_page_url.lock() {
                    Ok(url) => url.clone(),
                    Err(_) => {
                        return serde_json::json!({"ok": false, "error": "page URL lock poisoned"}).to_string();
                    }
                };
                let client_url = args
                    .get(6)
                    .filter(|value| !value.is_empty())
                    .cloned()
                    .unwrap_or(default_client_url);
                let result = post_message_manager
                    .lock()
                    .map_err(|_| "manager lock poisoned".to_string())
                    .and_then(|mut manager| {
                        manager
                            .post_message_with_ports(
                                registration_id,
                                registration_id,
                                data_json,
                                &client_id,
                                &client_url,
                                &ServiceWorkerMessagePorts {
                                    transferred_port_ids,
                                    data_port_index,
                                    target_port_id,
                                },
                            )
                            .map_err(|error| error.to_string())
                    });
                match result {
                    Ok(()) => serde_json::json!({"ok": true}).to_string(),
                    Err(error) => serde_json::json!({"ok": false, "error": error}).to_string(),
                }
            }),
        );

        let client_messages_manager = manager.clone();
        let client_messages_fetchers = poll_fetchers.clone();
        let client_messages_event_backlog = event_backlog.clone();
        let client_messages_generation = client_generation;
        sandbox.register_callback(
            "__zw_sw_client_messages",
            Box::new(move |args| {
                let Some(registration_id) = args.first().and_then(|value| value.parse::<u64>().ok()) else {
                    return serde_json::json!({"ok": false, "error": "invalid registration id"}).to_string();
                };
                let after_sequence = args.get(1).and_then(|value| value.parse::<u64>().ok()).unwrap_or(0);
                let Ok(mut manager) = client_messages_manager.lock() else {
                    return serde_json::json!({"ok": false, "error": "manager lock poisoned"}).to_string();
                };
                match Self::poll_service_worker_manager(&mut manager, &client_messages_fetchers, timeout_secs) {
                    Ok(events) => {
                        Self::store_service_worker_fetch_events(&client_messages_event_backlog, events);
                    }
                    Err(error) => {
                        return serde_json::json!({"ok": false, "error": error}).to_string();
                    }
                }
                let default_client_id = format!("{}:{}", client_id, client_messages_generation.load(Ordering::Relaxed));
                let current_client_id = args
                    .get(2)
                    .filter(|value| !value.is_empty())
                    .unwrap_or(&default_client_id);
                let (latest_sequence, message_wires) =
                    manager.client_messages_since(registration_id, current_client_id, after_sequence);
                let messages = message_wires
                    .into_iter()
                    .filter_map(|message| {
                        Some(serde_json::json!({
                            "data": serde_json::from_str::<serde_json::Value>(&message.data_json).ok()?,
                            "portId": message.port_id,
                            "transferredPortIds": message.transferred_port_ids,
                            "dataPortIndex": message.data_port_index,
                            "targetClientId": message.target_client_id,
                        }))
                    })
                    .collect::<Vec<_>>();
                serde_json::json!({
                    "ok": true,
                    "latestSequence": latest_sequence,
                    "messages": messages,
                })
                .to_string()
            }),
        );

        let controller_manager = manager.clone();
        let controller_fetchers = poll_fetchers;
        let controller_event_backlog = event_backlog;
        sandbox.register_callback(
            "__zw_sw_controller",
            Box::new(move |args| {
                let document_url = if let Some(url) = args.first().filter(|value| !value.is_empty()) {
                    url.clone()
                } else {
                    match controller_page_url.lock() {
                        Ok(url) => url.clone(),
                        Err(_) => {
                            return serde_json::json!({"ok": false, "error": "page URL lock poisoned"}).to_string();
                        }
                    }
                };
                let Ok(document) = url::Url::parse(&document_url) else {
                    return serde_json::json!({"ok": true, "controller": null}).to_string();
                };
                let client_id = args.get(1).filter(|value| !value.is_empty()).cloned();
                let Ok(mut manager) = controller_manager.lock() else {
                    return serde_json::json!({"ok": false, "error": "manager lock poisoned"}).to_string();
                };
                match Self::poll_service_worker_manager(&mut manager, &controller_fetchers, timeout_secs) {
                    Ok(events) => {
                        Self::store_service_worker_fetch_events(&controller_event_backlog, events);
                    }
                    Err(error) => {
                        return serde_json::json!({"ok": false, "error": error}).to_string();
                    }
                }
                let origin = document.origin().ascii_serialization();
                let controller = if let Some(client_id) = client_id.as_deref() {
                    manager.controller_registration_for_client(&origin, client_id)
                } else {
                    manager.active_registration_for_url(&origin, document.as_str())
                };
                serde_json::json!({
                    "ok": true,
                    "controller": controller.map(|registration| serde_json::json!({
                        "id": registration.id,
                        "scriptURL": registration.script_url,
                        "scope": registration.scope,
                        "updateViaCache": update_via_cache_name(registration.update_via_cache),
                        "state": registration.state.to_string(),
                    })),
                })
                .to_string()
            }),
        );

        sandbox.register_callback(
            "__zw_sw_unregister",
            Box::new(move |args| {
                let removed = args
                    .first()
                    .and_then(|value| value.parse::<u64>().ok())
                    .and_then(|registration_id| {
                        manager
                            .lock()
                            .ok()
                            .map(|mut manager| manager.unregister(registration_id))
                    })
                    .unwrap_or(false);
                if removed { "true" } else { "false" }.to_string()
            }),
        );
    }

    fn wait_for_service_worker_evaluation(
        manager: &mut ServiceWorkerManager,
        event_backlog: &std::sync::Arc<std::sync::Mutex<Vec<ServiceWorkerManagerEvent>>>,
        registration_id: u64,
        source_fetcher: Option<&ScriptSourceFetcher>,
        response_fetcher: Option<&ServiceWorkerScriptFetcher>,
        worker_fetcher: Option<&zero_engine::fetch_bridge::FetchHandler>,
        timeout_secs: u64,
    ) -> Result<ServiceWorkerEvaluationResult, String> {
        let fetchers = ServiceWorkerFetchers {
            source: source_fetcher.cloned(),
            response: response_fetcher.cloned(),
            worker: worker_fetcher.cloned(),
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let events = Self::store_service_worker_fetch_events(
                event_backlog,
                Self::poll_service_worker_manager(manager, &fetchers, timeout_secs)?,
            );
            if let Some(result) = events.iter().find_map(|event| match event {
                ServiceWorkerManagerEvent::UpdateChecked {
                    candidate_registration_id,
                    registration_id: returned_id,
                    changed,
                } if *candidate_registration_id == registration_id => {
                    Some(ServiceWorkerEvaluationResult::UpdateChecked {
                        registration_id: *returned_id,
                        changed: *changed,
                    })
                }
                _ => None,
            }) {
                return Ok(result);
            }
            if events.iter().any(|event| {
                matches!(
                    event,
                    ServiceWorkerManagerEvent::ScriptEvaluated {
                        registration_id: id
                    } if *id == registration_id
                )
            }) {
                return Ok(ServiceWorkerEvaluationResult::Evaluated);
            }
            if let Some(error) = events.iter().find_map(|event| match event {
                ServiceWorkerManagerEvent::ScriptFailed {
                    registration_id: id,
                    message,
                    ..
                } if *id == registration_id => Some(message.clone()),
                ServiceWorkerManagerEvent::CoordinationFailed {
                    registration_id: id,
                    message,
                } if *id == registration_id => Some(message.clone()),
                _ => None,
            }) {
                return Err(error);
            }
            if std::time::Instant::now() >= deadline {
                return Err("Service Worker script evaluation timed out".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    fn poll_service_worker_manager(
        manager: &mut ServiceWorkerManager,
        fetchers: &ServiceWorkerFetchers,
        timeout_secs: u64,
    ) -> Result<Vec<ServiceWorkerManagerEvent>, String> {
        let mut output = Vec::new();
        for _ in 0..64 {
            let events = manager.poll();
            if events.is_empty() {
                break;
            }
            for event in &events {
                if let ServiceWorkerManagerEvent::WorkerUpdateRequested {
                    caller_registration_id,
                    request_id,
                    target_registration_id,
                } = event
                {
                    let registration = manager
                        .registration(*target_registration_id)
                        .ok_or_else(|| "Service Worker update registration is missing".to_string())?
                        .clone();
                    let result = Self::fetch_service_worker_main_script(
                        &registration.script_url,
                        &registration.script_url,
                        fetchers.response.as_ref(),
                        fetchers.source.as_ref(),
                        timeout_secs,
                        registration.update_via_cache != ServiceWorkerUpdateViaCache::All,
                    )
                    .map_err(|error| (error.exception_name.to_string(), error.message));
                    manager
                        .complete_worker_update_fetch(*caller_registration_id, *request_id, result)
                        .map_err(|error| error.to_string())?;
                    continue;
                }
                if let ServiceWorkerManagerEvent::WorkerFetchRequested {
                    registration_id,
                    request_id,
                    request,
                } = event
                {
                    let result = Self::fetch_service_worker_request(request, fetchers.worker.as_ref(), timeout_secs);
                    manager
                        .complete_worker_fetch(*registration_id, *request_id, result)
                        .map_err(|error| error.to_string())?;
                    continue;
                }
                let (registration_id, request_id, urls, is_module) = match event {
                    ServiceWorkerManagerEvent::ImportScriptsRequested {
                        registration_id,
                        request_id,
                        urls,
                        ..
                    } => (registration_id, request_id, urls, false),
                    ServiceWorkerManagerEvent::ModuleScriptsRequested {
                        registration_id,
                        request_id,
                        urls,
                        ..
                    } => (registration_id, request_id, urls, true),
                    _ => continue,
                };
                let context_url = manager
                    .registration(*registration_id)
                    .ok_or_else(|| "Service Worker import registration is missing".to_string())?
                    .script_url
                    .clone();
                let scripts = urls
                    .iter()
                    .map(
                        |url| match fetchers.response.as_ref().filter(|_| !url.starts_with("data:")) {
                            Some(fetcher) => fetcher(&context_url, url).and_then(|response| {
                                Self::validate_service_worker_imported_script_response(
                                    url,
                                    &context_url,
                                    is_module,
                                    response,
                                )
                            }),
                            None => match fetchers.source.as_ref().filter(|_| !url.starts_with("data:")) {
                                Some(fetcher) => fetcher(&context_url, url).map(|source| ServiceWorkerImportedScript {
                                    url: url.clone(),
                                    source,
                                }),
                                None => Self::fetch_service_worker_imported_script(
                                    url,
                                    &context_url,
                                    is_module,
                                    timeout_secs,
                                ),
                            },
                        },
                    )
                    .collect::<Result<Vec<_>, _>>();
                manager
                    .complete_import_scripts(*registration_id, *request_id, scripts)
                    .map_err(|error| error.to_string())?;
            }
            output.extend(events);
        }
        Ok(output)
    }

    fn dispatch_in_process_service_worker_fetch(
        manager: &std::sync::Arc<std::sync::Mutex<ServiceWorkerManager>>,
        event_backlog: &std::sync::Arc<std::sync::Mutex<Vec<ServiceWorkerManagerEvent>>>,
        fetch_event_registry: &std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<(u64, u64)>>>,
        fetchers: &ServiceWorkerFetchers,
        page_url: &str,
        request: ServiceWorkerFetchRequest,
        timeout_secs: u64,
    ) -> Result<Option<(ServiceWorkerFetchResponse, u64)>, String> {
        let authority =
            url::Url::parse(page_url).map_err(|_| "Service Worker fetch document URL is invalid".to_string())?;
        if !matches!(authority.scheme(), "http" | "https") {
            return Ok(None);
        }
        let request_url =
            url::Url::parse(&request.url).map_err(|_| "Service Worker fetch request URL is invalid".to_string())?;
        if !matches!(request_url.scheme(), "http" | "https") {
            return Ok(None);
        }
        let origin = authority.origin().ascii_serialization();
        let event_id = NEXT_IN_PROCESS_FETCH_EVENT_ID.fetch_add(1, Ordering::Relaxed);
        let dispatch = {
            let mut manager = manager
                .lock()
                .map_err(|_| "Service Worker manager lock poisoned".to_string())?;
            manager
                .dispatch_fetch(&origin, event_id, request)
                .map_err(|error| error.to_string())?
        };
        match dispatch {
            zero_page_runtime::ServiceWorkerFetchDispatch::PassThrough => Ok(None),
            zero_page_runtime::ServiceWorkerFetchDispatch::Dispatched {
                registration_id,
                event_id,
            } => {
                // 登记 event → registration（页面 body cancel/abort 反传查表；有界 FIFO）。
                if let Ok(mut registry) = fetch_event_registry.lock() {
                    registry.push_back((event_id, registration_id));
                    while registry.len() > SERVICE_WORKER_FETCH_EVENT_REGISTRY_CAP {
                        registry.pop_front();
                    }
                }
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout_secs.max(1));
                loop {
                    if let Some(event) =
                        Self::take_backlogged_service_worker_fetch_event(event_backlog, registration_id, event_id)
                    {
                        return Self::resolve_service_worker_fetch_event(
                            manager,
                            event_backlog,
                            fetchers,
                            timeout_secs,
                            event,
                        )
                        .map(|response| response.map(|resolved| (resolved, event_id)));
                    }
                    let events = {
                        let mut manager = manager
                            .lock()
                            .map_err(|_| "Service Worker manager lock poisoned".to_string())?;
                        Self::poll_service_worker_manager(&mut manager, fetchers, timeout_secs)?
                    };
                    for event in events {
                        match event {
                            ServiceWorkerManagerEvent::FetchSettled {
                                registration_id: settled_registration_id,
                                event_id: settled_event_id,
                                ..
                            } if settled_registration_id == registration_id && settled_event_id == event_id => {
                                return Self::resolve_service_worker_fetch_event(
                                    manager,
                                    event_backlog,
                                    fetchers,
                                    timeout_secs,
                                    event,
                                )
                                .map(|response| response.map(|resolved| (resolved, event_id)));
                            }
                            ServiceWorkerManagerEvent::FetchSettled { .. } => {
                                if let Ok(mut backlog) = event_backlog.lock() {
                                    backlog.push(event);
                                }
                            }
                            _ => {}
                        }
                    }
                    if std::time::Instant::now() >= deadline {
                        return Err("Service Worker fetch event timed out".into());
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            }
        }
    }

    fn store_service_worker_fetch_events(
        event_backlog: &std::sync::Arc<std::sync::Mutex<Vec<ServiceWorkerManagerEvent>>>,
        events: Vec<ServiceWorkerManagerEvent>,
    ) -> Vec<ServiceWorkerManagerEvent> {
        let mut output = Vec::new();
        let mut fetch_events = Vec::new();
        for event in events {
            if matches!(event, ServiceWorkerManagerEvent::FetchSettled { .. }) {
                fetch_events.push(event);
            } else {
                output.push(event);
            }
        }
        if !fetch_events.is_empty()
            && let Ok(mut backlog) = event_backlog.lock()
        {
            backlog.extend(fetch_events);
        }
        output
    }

    fn take_backlogged_service_worker_fetch_event(
        event_backlog: &std::sync::Arc<std::sync::Mutex<Vec<ServiceWorkerManagerEvent>>>,
        registration_id: u64,
        event_id: u64,
    ) -> Option<ServiceWorkerManagerEvent> {
        let mut backlog = event_backlog.lock().ok()?;
        let index = backlog.iter().position(|event| {
            matches!(
                event,
                ServiceWorkerManagerEvent::FetchSettled {
                    registration_id: settled_registration_id,
                    event_id: settled_event_id,
                    ..
                } if *settled_registration_id == registration_id && *settled_event_id == event_id
            )
        })?;
        Some(backlog.remove(index))
    }

    fn resolve_service_worker_fetch_event(
        manager: &std::sync::Arc<std::sync::Mutex<ServiceWorkerManager>>,
        event_backlog: &std::sync::Arc<std::sync::Mutex<Vec<ServiceWorkerManagerEvent>>>,
        fetchers: &ServiceWorkerFetchers,
        timeout_secs: u64,
        event: ServiceWorkerManagerEvent,
    ) -> Result<Option<ServiceWorkerFetchResponse>, String> {
        let ServiceWorkerManagerEvent::FetchSettled {
            response,
            failed,
            message,
            ..
        } = event
        else {
            return Err("Service Worker fetch waiter received a non-fetch event".into());
        };
        if failed {
            let diagnostic = if message.is_empty() {
                "Service Worker fetch failed".to_string()
            } else {
                message
            };
            tracing::warn!("Service Worker fetch produced a network error: {diagnostic}");
            if let Ok(mut manager) = manager.lock()
                && let Ok(events) = Self::poll_service_worker_manager(&mut manager, fetchers, timeout_secs)
            {
                Self::store_service_worker_fetch_events(event_backlog, events);
            }
            return Err(diagnostic);
        }
        if response.is_none() && !message.is_empty() {
            tracing::warn!("Service Worker fetch fell back to host fetch: {message}");
        }
        if let Ok(mut manager) = manager.lock()
            && let Ok(events) = Self::poll_service_worker_manager(&mut manager, fetchers, timeout_secs)
        {
            Self::store_service_worker_fetch_events(event_backlog, events);
        }
        Ok(response)
    }

    fn fetch_service_worker_request(
        request: &ServiceWorkerFetchRequest,
        fetcher: Option<&zero_engine::fetch_bridge::FetchHandler>,
        timeout_secs: u64,
    ) -> Result<ServiceWorkerFetchResponse, String> {
        if let Some(fetcher) = fetcher {
            let response = fetcher(&zero_engine::fetch_bridge::FetchRequest {
                url: request.url.clone(),
                method: request.method.clone(),
                headers: request.headers.clone(),
                body: request.body.clone(),
                body_bytes: request.body.as_ref().map(|body| body.as_bytes().to_vec()),
                credentials: request.credentials.clone(),
                mode: None,
                redirect: None,
                cache: None,
                js_lane: false,
            })?;
            return Ok(ServiceWorkerFetchResponse {
                status: response.status,
                status_text: response.status_text,
                response_type: "default".into(),
                headers: response.headers,
                body: response.body,
            });
        }
        let method = match request.method.to_ascii_uppercase().as_str() {
            "GET" => zero_net::HttpMethod::Get,
            "POST" => zero_net::HttpMethod::Post,
            "PUT" => zero_net::HttpMethod::Put,
            "DELETE" => zero_net::HttpMethod::Delete,
            "PATCH" => zero_net::HttpMethod::Patch,
            "HEAD" => zero_net::HttpMethod::Head,
            "OPTIONS" => zero_net::HttpMethod::Options,
            _ => return Err(format!("unsupported HTTP method: {}", request.method)),
        };
        let (priority, _) = FetchPriority::from_fetch_headers(&request.headers, &request.url);
        let request_body = request.body.as_ref().map(|body| body.as_bytes().to_vec());
        let response = if method == zero_net::HttpMethod::Get && request_body.is_none() {
            ResourceLoader::shared()
                .submit(
                    ResourceRequest::get(&request.url, priority)
                        .with_headers(request.headers.clone())
                        .with_destination("connect")
                        .with_timeout_secs(timeout_secs),
                )
                .recv()
                .map_err(|_| "resource loader worker exited".to_string())?
                .map_err(|error| error.to_string())?
        } else {
            HttpClient::with_timeout(timeout_secs)
                .send(zero_net::HttpRequest {
                    method,
                    url: request.url.clone(),
                    headers: request.headers.clone(),
                    body: request_body,
                    cache_mode: zero_net::CacheMode::Default,
                })
                .map_err(|error| error.to_string())?
        };
        let body = String::from_utf8(response.body)
            .map_err(|_| "Service Worker fetch response body is not valid UTF-8".to_string())?;
        Ok(ServiceWorkerFetchResponse {
            status: response.status_code,
            status_text: status_reason(response.status_code).to_string(),
            response_type: "default".into(),
            headers: response.headers,
            body,
        })
    }

    fn fetch_service_worker_main_script(
        url: &str,
        document_url: &str,
        response_fetcher: Option<&ServiceWorkerScriptFetcher>,
        source_fetcher: Option<&ScriptSourceFetcher>,
        timeout_secs: u64,
        bypass_cache: bool,
    ) -> Result<String, ServiceWorkerMainScriptFetchError> {
        Self::fetch_service_worker_main_script_with_headers(
            url,
            document_url,
            response_fetcher,
            source_fetcher,
            timeout_secs,
            bypass_cache,
        )
        .map(|(source, _)| source)
    }

    fn fetch_service_worker_main_script_with_headers(
        url: &str,
        document_url: &str,
        response_fetcher: Option<&ServiceWorkerScriptFetcher>,
        source_fetcher: Option<&ScriptSourceFetcher>,
        timeout_secs: u64,
        bypass_cache: bool,
    ) -> Result<(String, Option<String>), ServiceWorkerMainScriptFetchError> {
        if let Some(fetcher) = response_fetcher {
            let response = fetcher(document_url, url).map_err(ServiceWorkerMainScriptFetchError::type_error)?;
            return Self::validate_service_worker_main_script_response(url, response);
        }
        if let Some(fetcher) = source_fetcher {
            return fetcher(document_url, url)
                .map(|source| (source, None))
                .map_err(ServiceWorkerMainScriptFetchError::type_error);
        }
        let response = Self::fetch_service_worker_script(url, timeout_secs, bypass_cache)
            .map_err(ServiceWorkerMainScriptFetchError::type_error)?;
        Self::validate_service_worker_main_script_response(url, response)
    }

    fn fetch_service_worker_script(url: &str, timeout_secs: u64, bypass_cache: bool) -> Result<HttpResponse, String> {
        let mut headers = vec![
            ("Service-Worker".into(), "script".into()),
            ("Sec-Fetch-Mode".into(), "same-origin".into()),
        ];
        if bypass_cache {
            headers.push(("Cache-Control".into(), "no-cache".into()));
        }
        ResourceLoader::shared()
            .submit(
                ResourceRequest::get(url, FetchPriority::HIGH)
                    .with_headers(headers)
                    .with_destination("serviceworker")
                    .with_timeout_secs(timeout_secs),
            )
            .recv()
            .map_err(|_| "resource loader worker exited".to_string())?
            .map_err(|error| error.to_string())
    }

    fn validate_service_worker_main_script_response(
        requested_url: &str,
        response: HttpResponse,
    ) -> Result<(String, Option<String>), ServiceWorkerMainScriptFetchError> {
        if !response.is_success() {
            return Err(ServiceWorkerMainScriptFetchError::type_error(format!(
                "Service Worker script fetch returned HTTP {}",
                response.status_code
            )));
        }
        if response.redirect_count != 0
            || url::Url::parse(&response.url)
                .ok()
                .zip(url::Url::parse(requested_url).ok())
                .is_none_or(|(final_url, requested_url)| {
                    final_url.origin() != requested_url.origin() || final_url.fragment().is_some()
                })
        {
            return Err(ServiceWorkerMainScriptFetchError::type_error(
                "Service Worker script fetch redirected",
            ));
        }
        let mime = response.content_type_mime().ok_or_else(|| {
            ServiceWorkerMainScriptFetchError::security_error("Service Worker main script has no JavaScript MIME type")
        })?;
        if !is_javascript_mime(mime) {
            return Err(ServiceWorkerMainScriptFetchError::security_error(format!(
                "Service Worker main script has unsupported MIME type {mime}"
            )));
        }
        if response.body.len() > MAX_SERVICE_WORKER_SCRIPT_BYTES {
            return Err(ServiceWorkerMainScriptFetchError::type_error(
                "Service Worker script exceeds the size limit",
            ));
        }
        let allowed_scope = response
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("service-worker-allowed"))
            .map(|(_, value)| value.clone());
        let source = String::from_utf8(response.body)
            .map_err(|_| ServiceWorkerMainScriptFetchError::type_error("Service Worker script is not valid UTF-8"))?;
        Ok((source, allowed_scope))
    }

    fn fetch_service_worker_imported_script(
        url: &str,
        document_url: &str,
        is_module: bool,
        timeout_secs: u64,
    ) -> Result<ServiceWorkerImportedScript, String> {
        let response = ResourceLoader::shared()
            .submit(
                ResourceRequest::get(url, FetchPriority::HIGH)
                    .with_destination("serviceworker")
                    .with_timeout_secs(timeout_secs),
            )
            .recv()
            .map_err(|_| "resource loader worker exited".to_string())?
            .map_err(|error| error.to_string())?;
        Self::validate_service_worker_imported_script_response(url, document_url, is_module, response)
    }

    fn validate_service_worker_imported_script_response(
        url: &str,
        document_url: &str,
        is_module: bool,
        response: HttpResponse,
    ) -> Result<ServiceWorkerImportedScript, String> {
        if !response.is_success() {
            return Err(format!(
                "Service Worker import fetch returned HTTP {}",
                response.status_code
            ));
        }
        if response.body.len() > MAX_SERVICE_WORKER_SCRIPT_BYTES {
            return Err("Service Worker imported script exceeds the size limit".into());
        }
        let final_url =
            url::Url::parse(&response.url).map_err(|_| "Service Worker import fetch returned an invalid final URL")?;
        if !matches!(final_url.scheme(), "http" | "https" | "data")
            || !final_url.username().is_empty()
            || final_url.password().is_some()
        {
            return Err("Service Worker import fetch returned a disallowed final URL".into());
        }
        if matches!(final_url.scheme(), "http" | "https") {
            let document =
                url::Url::parse(document_url).map_err(|_| "invalid Service Worker document URL".to_string())?;
            if document.scheme() == "https" && final_url.scheme() == "http" {
                return Err("Service Worker import redirect downgraded a secure context".into());
            }
            if is_module && final_url.origin() != document.origin() {
                let allow_origin = response
                    .headers
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case("access-control-allow-origin"))
                    .map(|(_, value)| value.trim());
                let document_origin = document.origin().ascii_serialization();
                if !matches!(allow_origin, Some("*")) && allow_origin != Some(document_origin.as_str()) {
                    return Err("Service Worker module response failed CORS validation".into());
                }
            }
        }
        let mime = response
            .content_type_mime()
            .ok_or_else(|| "Service Worker imported script has no JavaScript MIME type".to_string())?;
        if !is_javascript_mime(mime) {
            return Err(format!(
                "Service Worker imported script has unsupported MIME type {mime}"
            ));
        }
        let source =
            String::from_utf8(response.body).map_err(|_| "Service Worker imported script is not valid UTF-8")?;
        Ok(ServiceWorkerImportedScript {
            url: url.to_string(),
            source,
        })
    }

    /// 处理 JS 端 WebAssembly 桥接请求。
    ///
    /// 支持 `__WASM_BRIDGE__:`（实例化）和 `__WASM_COMPILE__:`（编译）两种桥接命令。
    /// 实例化时自动执行 `_start`/`_initialize` 导出函数，
    /// 读取 WASM 内存状态，并将可调用的导出函数注入回 JS 环境。
    fn process_wasm_bridge(&mut self, script_output: &str) -> Result<String, WebViewError> {
        // 先处理挂起的 WASM 导出调用队列
        self.process_wasm_calls()?;

        // 探测 JS 端是否有挂起的 WASM 桥接请求
        let probe_script = r#"
            (function() {
                if (typeof WebAssembly !== 'undefined' && WebAssembly._pendingBridge) {
                    var bridge = WebAssembly._pendingBridge;
                    WebAssembly._pendingBridge = null;
                    return bridge;
                }
                return '';
            })()
        "#;

        let probe_result = self
            .js_sandbox
            .as_mut()
            .and_then(|sandbox| sandbox.execute(probe_script).ok())
            .map(|result| result.value)
            .unwrap_or_default();

        if probe_result.is_empty() {
            return Ok(script_output.to_string());
        }

        // 处理实例化桥接命令
        if let Some(json_str) = probe_result.strip_prefix("__WASM_BRIDGE__:") {
            return self.handle_wasm_instantiate_bridge(json_str, script_output);
        }

        // 处理编译桥接命令
        if let Some(json_str) = probe_result.strip_prefix("__WASM_COMPILE__:") {
            return self.handle_wasm_compile_bridge(json_str, script_output);
        }

        // 未知桥接前缀，忽略
        Ok(script_output.to_string())
    }

    /// 处理 WASM 实例化桥接命令。
    ///
    /// 编译 WASM 字节码，创建实例，自动执行 _start/_initialize，
    /// 读取内存状态，注入可调用的导出函数回 JS。
    fn handle_wasm_instantiate_bridge(&mut self, json_str: &str, script_output: &str) -> Result<String, WebViewError> {
        let parsed: serde_json::Value = match serde_json::from_str(json_str) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("WASM bridge: invalid JSON from polyfill: {e}");
                return Ok(script_output.to_string());
            }
        };

        let instance_id = parsed["id"].as_u64().unwrap_or(0);
        // 模块 ID（page-wasm M1 切片 3：`WebAssembly.Module.exports()` 描述面按模块 ID 注入）
        let module_id = parsed["moduleId"].as_u64().unwrap_or(0);
        let b64_bytes = match parsed["bytes"].as_str() {
            Some(b) => b,
            None => {
                tracing::warn!("WASM bridge: missing bytes field");
                return Ok(script_output.to_string());
            }
        };

        let wasm_bytes = match base64_decode(b64_bytes) {
            Ok(b) => b,
            Err(e) => {
                tracing::warn!("WASM bridge: base64 decode error: {e}");
                return Ok(script_output.to_string());
            }
        };

        tracing::debug!(
            "WASM bridge: compiling {} bytes, instance_id={}",
            wasm_bytes.len(),
            instance_id
        );

        // 通过 wasm-sandbox 编译
        let sandbox = zero_wasm_sandbox::WasmSandbox::new();
        let module = match sandbox.compile(&wasm_bytes) {
            Ok(m) => m,
            Err(e) => {
                tracing::warn!("WASM bridge: compile error: {e}");
                // SEC-08: 转义错误消息中的 JS 特殊字符，防止注入。
                // 错误分类面（page-wasm M2 切片 3）：注入 spec 错误类实例而非字符串，
                // JS 侧可 instanceof 判别（编译失败 → CompileError）
                let err_msg = escape_js_string(&format!("{e}"));
                let err_script = format!(
                    "if (!globalThis.__wasm_errors__) globalThis.__wasm_errors__ = {{}}; \
                     globalThis.__wasm_errors__[{instance_id}] = new WebAssembly.CompileError('{err_msg}')"
                );
                let _ = self.execute_script_raw(&err_script);
                return Ok(script_output.to_string());
            }
        };

        let export_names = module.exports();
        // 导出函数签名（page-wasm M1 切片 2：桥接层按声明类型做值转换）
        let descriptors = module.export_descriptors();

        // importObject 函数链接（page-wasm M3 切片 1b，spec-rfc §8.4）：签名以模块声明
        // 为权威（import_signatures 反查），JS 侧只传函数 id；HostFn 经线程局部重入
        // 通道同步回调 JS 并按声明类型编组。非函数导入不注册——实例化以 unknown
        // import 失败 → M2 切片 3 的 LinkError 面（FR-004 显式失败）。
        let import_sigs = module.import_signatures();
        let js_imports: Vec<(String, String, u64)> = parsed["imports"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| {
                        Some((
                            v["module"].as_str()?.to_string(),
                            v["name"].as_str()?.to_string(),
                            v["id"].as_u64()?,
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut linker_config = zero_wasm_sandbox::LinkerConfig::new();
        for sig in &import_sigs {
            let matched = js_imports
                .iter()
                .find(|(m, n, _)| m == &sig.module && n == &sig.name)
                .map(|(_, _, id)| *id);
            let Some(import_id) = matched else {
                // JS 未提供该函数——不注册，实例化按 unknown import 失败（LinkError 面）
                continue;
            };
            let params = sig.params.clone();
            let result_types = sig.results.clone();
            linker_config.define(zero_wasm_sandbox::HostFunction::new(
                sig.module.clone(),
                sig.name.clone(),
                params.clone(),
                result_types.clone(),
                move |wasm_params, results_out| {
                    // wasm→JS 编组：WasmValue → JSON 线格式（FR-003，复用线格式语义）
                    let wire: Vec<serde_json::Value> = wasm_params.iter().map(wasm_value_to_wire_json).collect();
                    let args_json = serde_json::to_string(&wire)
                        .map_err(|e| zero_wasm_sandbox::WasmError::CallError(e.to_string()))?;
                    let response = nested_invoke_import(import_id, &escape_js_string(&args_json))
                        .ok_or_else(|| zero_wasm_sandbox::WasmError::CallError("import re-entry unavailable".into()))?;
                    let parsed: serde_json::Value = serde_json::from_str(&response)
                        .map_err(|e| zero_wasm_sandbox::WasmError::CallError(e.to_string()))?;
                    if let Some(err) = parsed["e"].as_str() {
                        return Err(zero_wasm_sandbox::WasmError::CallError(format!(
                            "js import threw: {err}"
                        )));
                    }
                    // JS→wasm 解编：按声明结果类型严格解编（类型不符 → trap，
                    // FR-001 签名不匹配场景）；多结果按序
                    let wire_results = if result_types.len() <= 1 {
                        vec![parsed["v"].clone()]
                    } else {
                        parsed["v"]
                            .as_array()
                            .cloned()
                            .unwrap_or_else(|| vec![parsed["v"].clone()])
                    };
                    // HostFn 约定：结果按序 PUSH（wasm-sandbox 包装层以空 Vec 接收，
                    // 既有主机函数用例同款——索引赋值会被空 Vec 静默吞掉 → wasm 读到 0）
                    for (i, ty) in result_types.iter().enumerate() {
                        let Some(w) = wire_results.get(i) else {
                            return Err(zero_wasm_sandbox::WasmError::CallError(format!(
                                "import returned too few results: raw={response}"
                            )));
                        };
                        let value = strict_wire_result(w, *ty).map_err(|e| match e {
                            zero_wasm_sandbox::WasmError::CallError(msg) => {
                                zero_wasm_sandbox::WasmError::CallError(format!("{msg} raw={response}"))
                            }
                            other => other,
                        })?;
                        results_out.push(value);
                    }
                    Ok(())
                },
            ));
        }

        // 实例化（_start 期间的 import 调用同样需要重入通道——作用域守卫覆盖；
        // 守卫在错误处理前结束，LinkError 注入路径可自由借用 js_sandbox）
        let instantiate_result = {
            let Some(js) = self.js_sandbox.as_mut() else {
                return Ok(script_output.to_string());
            };
            let _scope = set_nested_js_sandbox(js.as_mut());
            module.instantiate_with_linker(&sandbox, &linker_config)
        };
        let mut instance = match instantiate_result {
            Ok(i) => i,
            Err(e) => {
                tracing::warn!("WASM bridge: instantiate error: {e}");
                // SEC-08: 转义错误消息中的 JS 特殊字符，防止注入。
                // 错误分类面（page-wasm M2 切片 3）：spec 语义——import 缺失/签名
                // 不匹配等链接失败 → LinkError（wasmi 缺失 import 归 InstantiationError，
                // 此处统一映射 LinkError）
                let err_msg = escape_js_string(&format!("{e}"));
                let err_script = format!(
                    "if (!globalThis.__wasm_errors__) globalThis.__wasm_errors__ = {{}}; \
                     globalThis.__wasm_errors__[{instance_id}] = new WebAssembly.LinkError('{err_msg}')"
                );
                let _ = self.execute_script_raw(&err_script);
                return Ok(script_output.to_string());
            }
        };

        // 自动执行 WASM 初始化函数（_start 或 _initialize）
        if instance.has_func("_start") {
            if let Err(e) = instance.call("_start", &[]) {
                tracing::debug!("WASM bridge: _start error (may be expected): {e}");
            }
        } else if instance.has_func("_initialize") && instance.call("_initialize", &[]).is_err() {
            tracing::debug!("WASM bridge: _initialize error (may be expected)");
        }

        // R3352：用实例的**真实内存字节数**计算 JS 侧 ArrayBuffer 大小。旧实现从 256 字节探测
        //（`read_memory(.., 256)` 上限）推导页数——探测长度恒 ≤256 → `256/65536+1 = 1` 页，
        // 致**任何**带 memory 导出的模块 JS memory.buffer 恒为 65536（1 页），与真实多页内存不符：
        // JS 写偏移 >65536 越界，`grow()` 返回值基线也错。`memory_size` 直接问实例取字节大小。
        let memory_len = if export_names.iter().any(|n| n == "memory") {
            instance.memory_size("memory").filter(|&sz| sz > 0).unwrap_or(65536)
        } else {
            65536
        };

        // Global/Table 导出接 JS 面（page-wasm M2 切片 2，DC-2）：Global 注入快照值
        // 对象（i64 → BigInt；**不可变全局精确，可变全局 wasm 侧写入后不回读**——
        // 桥异步协议无同步 getter 通道，live 值需后续协议扩展）；Table 注入 length 快照。
        // 必须在实例移入缓存前查询。
        let mut global_table_scripts = Vec::new();
        for d in &descriptors {
            match d.kind {
                zero_wasm_sandbox::WasmExternKind::Global => {
                    if let Some(value) = instance.get_global_export(&d.name) {
                        let escaped_name = d.name.replace('\'', "\\'");
                        let literal = js_result_literal(&value);
                        global_table_scripts.push(format!(
                            r#"'{escaped_name}': (function() {{ var v = {literal}; return {{ value: v, valueOf: function() {{ return v; }}, toString: function() {{ return String(v); }} }}; }})()"#
                        ));
                    }
                }
                zero_wasm_sandbox::WasmExternKind::Table => {
                    if let Some(len) = instance.table_size(&d.name) {
                        let escaped_name = d.name.replace('\'', "\\'");
                        global_table_scripts.push(format!(r#"'{escaped_name}': {{ length: {len} }}"#));
                    }
                }
                _ => {}
            }
        }
        // 前置逗号拼接（紧随 export_fns 之后；为空时零注入，避免对象字面量语法错误）
        let global_table_fns = if global_table_scripts.is_empty() {
            String::new()
        } else {
            format!(",\n{}", global_table_scripts.join(",\n"))
        };

        // 缓存 WASM 实例与导出描述（page-wasm M1 切片 2/3：签名驱动类型化协议 + 导出面）
        self.wasm_instances.insert(instance_id, instance);
        self.wasm_descriptors.insert(instance_id, descriptors.clone());

        // 构建可调用的导出函数
        let exports_json = serde_json::to_string(&export_names).unwrap_or_else(|_| "[]".to_string());

        // `WebAssembly.Module.exports()` 描述数组（page-wasm M1 切片 3）
        let descriptors_json = js_descriptors_literal(&descriptors);

        // 生成每个导出函数的 JS 可调用包装（按声明签名做参数/返回值类型化：
        // i32 → number、i64 → 十进制字符串线格式（JSON 不支持 BigInt）/ BigInt 字面量
        // 返回、f32/f64 → number）
        let mut export_fn_scripts = Vec::new();
        for export_name in &export_names {
            // 跳过特殊导出
            if export_name == "memory" || export_name == "_start" || export_name == "_initialize" {
                continue;
            }
            let name = export_name.as_str();
            let escaped_name = name.replace('\'', "\\'");
            let signature = descriptors.iter().find(|s| s.name == *name);
            // 参数线格式化表达式——按声明类型逐位生成
            let coercions: Vec<String> = signature
                .map(|sig| {
                    sig.params
                        .iter()
                        .enumerate()
                        .map(|(i, ty)| js_arg_coercion(*ty, i))
                        .collect()
                })
                .unwrap_or_default();
            let coercions = if coercions.is_empty() {
                "[]".to_string()
            } else {
                format!("[{}]", coercions.join(", "))
            };
            export_fn_scripts.push(format!(
                r#"'{escaped_name}': function() {{
                    var callId = WebAssembly._nextCallId++;
                    var args = Array.prototype.slice.call(arguments);
                    var wire = {coercions};
                    WebAssembly._callQueue.push({{instanceId: {instance_id}, name: '{escaped_name}', args: wire, callId: callId}});
                    // 结果由 host 在下一次桥接排空时注入 _callResults（异步桥协议）；
                    // callId 未命中时无已缓存值可回（不再回错误的 0——结果类型随签名变化）
                    if (WebAssembly._callResults[callId] !== undefined) {{
                        var r = WebAssembly._callResults[callId];
                        delete WebAssembly._callResults[callId];
                        return r;
                    }}
                    return undefined;
                }}"#
            ));
        }
        let export_fns = export_fn_scripts.join(",\n");

        // 注入完整的实例对象到 JS 环境
        let inject_script = format!(
            r#"
            (function() {{
                if (!globalThis.__wasm_results__) globalThis.__wasm_results__ = {{}};
                var exports = {{
                    memory: {{
                        buffer: new ArrayBuffer({memory_len}),
                        grow: function(delta) {{
                            // 真实 grow 走桥接队列（page-wasm M2 切片 1）：host 增长
                            // wasm 线性内存后注入新页数与替换 buffer；桥异步协议下
                            // 调用点无已缓存值可回（返回 undefined 非伪造值）
                            var callId = WebAssembly._nextCallId++;
                            WebAssembly._callQueue.push({{instanceId: {instance_id}, grow: (typeof delta === 'number' ? (delta|0) : 0), callId: callId}});
                            if (WebAssembly._callResults[callId] !== undefined) {{
                                var r = WebAssembly._callResults[callId];
                                delete WebAssembly._callResults[callId];
                                return r;
                            }}
                            return undefined;
                        }},
                        byteLength: {memory_len}
                    }},
                    __wasm_export_names__: {exports_json},
                    __host_backed__: true,
                    {export_fns}{global_table_fns}
                }};
                // 如果有内存数据，写入 buffer
                // （注意：JS 侧通过 DataView 写入 base64 解码后的字节）
                globalThis.__wasm_results__[{instance_id}] = {{
                    _id: {instance_id},
                    _hostBacked: true,
                    exports: exports
                }};
                // 同时更新 _instances 中的 stub
                if (typeof WebAssembly !== 'undefined' && WebAssembly._instances[{instance_id}]) {{
                    WebAssembly._instances[{instance_id}].stub = globalThis.__wasm_results__[{instance_id}];
                }}
                // 模块导出描述（WebAssembly.Module.exports(module) 静态面）
                if (typeof WebAssembly !== 'undefined' && WebAssembly._moduleExports) {{
                    WebAssembly._moduleExports[{module_id}] = {descriptors_json};
                }}
            }})();
            "#,
        );
        let _ = self.execute_script_raw(&inject_script);

        tracing::debug!(
            "WASM bridge: instance {} created, {} exports: {:?}",
            instance_id,
            export_names.len(),
            export_names
        );

        Ok(script_output.to_string())
    }

    /// 处理 WASM 编译桥接命令。
    ///
    /// 仅编译 WASM 字节码为模块（不实例化），缓存模块信息供后续 instantiate 使用。
    fn handle_wasm_compile_bridge(&mut self, json_str: &str, script_output: &str) -> Result<String, WebViewError> {
        let parsed: serde_json::Value = match serde_json::from_str(json_str) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("WASM compile bridge: invalid JSON: {e}");
                return Ok(script_output.to_string());
            }
        };

        let module_id = parsed["id"].as_u64().unwrap_or(0);
        let b64_bytes = match parsed["bytes"].as_str() {
            Some(b) => b,
            None => return Ok(script_output.to_string()),
        };

        let wasm_bytes = match base64_decode(b64_bytes) {
            Ok(b) => b,
            Err(_) => return Ok(script_output.to_string()),
        };

        let sandbox = zero_wasm_sandbox::WasmSandbox::new();
        let module = match sandbox.compile(&wasm_bytes) {
            Ok(m) => m,
            Err(e) => {
                tracing::warn!("WASM compile bridge: compile error: {e}");
                // 错误分类面（page-wasm M2 切片 3）：编译失败注入 CompileError 实例
                let err_msg = escape_js_string(&format!("{e}"));
                let err_script = format!(
                    "if (!globalThis.__wasm_errors__) globalThis.__wasm_errors__ = {{}}; \
                     globalThis.__wasm_errors__[{module_id}] = new WebAssembly.CompileError('{err_msg}')"
                );
                let _ = self.execute_script_raw(&err_script);
                return Ok(script_output.to_string());
            }
        };

        let descriptors = module.export_descriptors();
        // `WebAssembly.Module.exports()` 描述数组（page-wasm M1 切片 3：
        // `{name, kind}` 对象数组，取代旧的纯名字字符串数组）
        let descriptors_json = js_descriptors_literal(&descriptors);

        // 不需要实例化，仅注入编译结果
        let inject_script = format!(
            r#"
            if (!globalThis.__wasm_compiled__) globalThis.__wasm_compiled__ = {{}};
            globalThis.__wasm_compiled__[{module_id}] = {{
                _id: {module_id},
                _bytes: globalThis.WebAssembly._modules[{module_id}],
                _compiled: true,
                exports: function() {{ return {descriptors_json}; }}
            }};
            if (typeof WebAssembly !== 'undefined' && WebAssembly._moduleExports) {{
                WebAssembly._moduleExports[{module_id}] = {descriptors_json};
            }}
            "#,
        );
        let _ = self.execute_script_raw(&inject_script);

        Ok(script_output.to_string())
    }

    /// 处理 JS 端挂起的 WASM 导出函数调用队列。
    ///
    /// JS 侧每次调用导出函数时，将参数存入 `WebAssembly._callQueue`。
    /// 此方法读取队列，通过 wasm-sandbox 执行调用，将结果注入回 JS。
    fn process_wasm_calls(&mut self) -> Result<(), WebViewError> {
        // 探测调用队列
        let probe_script = r#"
            (function() {
                if (typeof WebAssembly === 'undefined' || !WebAssembly._callQueue || WebAssembly._callQueue.length === 0) {
                    return '[]';
                }
                var queue = WebAssembly._callQueue.slice();
                WebAssembly._callQueue = [];
                return JSON.stringify(queue);
            })()
        "#;

        let queue_json = self
            .execute_script_raw(probe_script)
            .unwrap_or_else(|_| "[]".to_string());

        let calls: Vec<serde_json::Value> = match serde_json::from_str(&queue_json) {
            Ok(v) => v,
            Err(_) => return Ok(()),
        };

        if calls.is_empty() {
            return Ok(());
        }

        tracing::debug!("WASM bridge: processing {} pending export calls", calls.len());

        // 排空作用域（page-wasm M3 切片 1b）：本次排空内 HostFn 经线程局部指针
        // 重入 JS（guard Drop 清除；期间不持有 js_sandbox 的其他借用）
        let _reentry_scope = self.js_sandbox.as_mut().map(|js| set_nested_js_sandbox(js.as_mut()));

        // 执行每个调用并收集结果
        let mut results_script = String::from(
            "if (typeof WebAssembly !== 'undefined') WebAssembly._callResults = WebAssembly._callResults || {};\n",
        );

        for call in &calls {
            let instance_id = call["instanceId"].as_u64().unwrap_or(0);
            let name = call["name"].as_str().unwrap_or("");
            let call_id = call["callId"].as_u64().unwrap_or(0);
            let args_array = call["args"].as_array();

            // Memory.grow 线调用（page-wasm M2 切片 1）：`grow` 字段标记（与导出
            // 函数调用区分，避免魔法导出名碰撞）。host 增长线性内存，注入增长前
            // 页数（spec 返回值）并替换 JS 侧 buffer（ArrayBuffer 定长，grow 后
            // 按新字节数重建——spec 语义：buffer getter 返回新 buffer）
            if let Some(delta) = call["grow"].as_i64() {
                if let Some(instance) = self.wasm_instances.get_mut(&instance_id) {
                    match instance.grow_memory("memory", delta.clamp(0, u32::MAX as i64) as u32) {
                        Ok(prev_pages) => {
                            // 新字节数直接问实例取（避免页数算术溢出/与后端上限漂移）
                            let new_bytes = instance
                                .memory_size("memory")
                                .filter(|&sz| sz > 0)
                                .unwrap_or(prev_pages as usize * 65536);
                            results_script.push_str(&format!("WebAssembly._callResults[{call_id}] = {prev_pages};\n"));
                            results_script.push_str(&format!(
                                "(function(){{ var inst = globalThis.__wasm_results__ && globalThis.__wasm_results__[{instance_id}]; \
                                 if (inst && inst.exports && inst.exports.memory) {{ \
                                 inst.exports.memory.buffer = new ArrayBuffer({new_bytes}); \
                                 inst.exports.memory.byteLength = {new_bytes}; }} }})();\n"
                            ));
                        }
                        Err(e) => {
                            tracing::debug!("WASM memory.grow error: {e}");
                            results_script.push_str(&format!("WebAssembly._callResults[{call_id}] = null;\n"));
                        }
                    }
                } else {
                    results_script.push_str(&format!("WebAssembly._callResults[{call_id}] = null;\n"));
                }
                continue;
            }

            // 构造 WASM 参数——按导出签名声明的类型解析线格式（page-wasm M1 切片 2：
            // i64 线格式为十进制字符串、f32/f64 为 number；无签名（旧协议）回落全 i32）
            let param_types = self
                .wasm_descriptors
                .get(&instance_id)
                .and_then(|sigs| sigs.iter().find(|s| s.name == name))
                .map(|s| s.params.clone());
            let wasm_args: Vec<zero_wasm_sandbox::WasmValue> = match &param_types {
                Some(types) => args_array
                    .map(|arr| {
                        arr.iter()
                            .enumerate()
                            .map(|(i, v)| {
                                parse_wire_arg(
                                    v,
                                    types.get(i).copied().unwrap_or(zero_wasm_sandbox::WasmValueType::I32),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                // 旧协议兼容：无签名实例按全 i32 解析
                None => args_array
                    .map(|arr| {
                        arr.iter()
                            .map(|v| zero_wasm_sandbox::WasmValue::I32(v.as_i64().unwrap_or(0) as i32))
                            .collect()
                    })
                    .unwrap_or_default(),
            };

            // 执行调用
            if let Some(instance) = self.wasm_instances.get_mut(&instance_id) {
                match instance.call(name, &wasm_args) {
                    Ok(results) => {
                        // 结果按声明类型注入 JS 字面量（i64 → BigInt 字面量、
                        // 多返回值 → Array、无返回值 → undefined——WebAssembly JS API
                        // 语义：0 结果 undefined、1 结果值本身、N 结果数组）
                        let result_val = match results.len() {
                            0 => "undefined".to_string(),
                            1 => js_result_literal(&results[0]),
                            _ => {
                                let items: Vec<String> = results.iter().map(js_result_literal).collect();
                                format!("[{}]", items.join(", "))
                            }
                        };
                        results_script.push_str(&format!("WebAssembly._callResults[{call_id}] = {result_val};\n"));
                    }
                    Err(e) => {
                        tracing::debug!("WASM call error for {name}: {e}");
                        results_script.push_str(&format!("WebAssembly._callResults[{call_id}] = null;\n"));
                    }
                }
            } else {
                results_script.push_str(&format!("WebAssembly._callResults[{call_id}] = null;\n"));
            }
        }

        // 注入结果回 JS
        let _ = self.execute_script_raw(&results_script);

        Ok(())
    }

    /// 调用已实例化的 WASM 模块的导出函数。
    ///
    /// 配合 `execute_script_with_dom` 的自动桥接使用：
    /// JS 调用 WebAssembly.instantiate() 后，WASM 模块被缓存，
    /// 通过此方法调用其导出函数。
    ///
    /// # 参数
    /// - `instance_id`: JS 端 WebAssembly._instances 中的实例 ID
    /// - `function_name`: 导出函数名
    /// - `args`: 传递给函数的参数
    pub fn call_wasm_export(
        &mut self,
        instance_id: u64,
        function_name: &str,
        args: &[zero_wasm_sandbox::WasmValue],
    ) -> Result<String, WebViewError> {
        let instance = self
            .wasm_instances
            .get_mut(&instance_id)
            .ok_or_else(|| WebViewError::Script(format!("WASM instance {instance_id} not found")))?;

        let results = instance
            .call(function_name, args)
            .map_err(|e| WebViewError::Script(format!("WASM call error: {e}")))?;

        if results.is_empty() {
            Ok("void".to_string())
        } else {
            Ok(results.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(", "))
        }
    }

    /// 编译并执行 WASM 模块。
    ///
    /// 使用 zero-wasm-sandbox 编译 WASM 字节码，实例化后调用指定的导出函数。
    /// 返回函数调用结果的字符串表示。
    ///
    /// # 参数
    /// - `wasm_bytes`: WASM 模块的二进制字节
    /// - `function_name`: 要调用的导出函数名
    /// - `args`: 传递给函数的参数
    ///
    /// # 错误
    /// - [`WebViewError::Script`] — WASM 编译、实例化或调用错误
    pub fn execute_wasm(
        &self,
        wasm_bytes: &[u8],
        function_name: &str,
        args: &[zero_wasm_sandbox::WasmValue],
    ) -> Result<String, WebViewError> {
        tracing::debug!("execute_wasm: {} bytes, function: {}", wasm_bytes.len(), function_name);

        let sandbox = zero_wasm_sandbox::WasmSandbox::new();
        let module = sandbox
            .compile(wasm_bytes)
            .map_err(|e| WebViewError::Script(format!("WASM compile error: {e}")))?;

        let mut instance = module
            .instantiate(&sandbox)
            .map_err(|e| WebViewError::Script(format!("WASM instantiate error: {e}")))?;

        let results = instance
            .call(function_name, args)
            .map_err(|e| WebViewError::Script(format!("WASM call error: {e}")))?;

        if results.is_empty() {
            Ok("void".to_string())
        } else {
            Ok(results.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(", "))
        }
    }

    // ── Web Worker 管理 ──

    /// 创建 Dedicated Web Worker。
    ///
    /// Worker 在独立线程中运行自己的 V8 持久上下文。
    /// 通过 [`post_message_to_worker`](Self::post_message_to_worker) 发送消息，
    /// 通过 [`poll_worker_events`](Self::poll_worker_events) 接收消息。
    ///
    /// # 参数
    ///
    /// - `script` — Worker 初始化时执行的脚本代码
    ///
    /// # 返回
    ///
    /// Worker ID（用于后续操作）。
    pub fn create_worker(&mut self, script: &str) -> Result<u64, WebViewError> {
        let config = SandboxConfig {
            heap_limit: 0,
            timeout_ms: 0,
            persistent_context: false,
            ..Default::default()
        };
        let worker = WorkerRuntime::new(script, config)
            .map_err(|e| WebViewError::Script(format!("Failed to create worker: {e}")))?;
        let id = self.next_worker_id;
        self.next_worker_id += 1;
        self.workers.insert(id, worker);
        Ok(id)
    }

    /// 创建 Dedicated Web Worker（自定义配置）。
    ///
    /// 与 [`create_worker`](Self::create_worker) 相同，但允许指定堆限制等配置。
    pub fn create_worker_with_config(&mut self, script: &str, config: SandboxConfig) -> Result<u64, WebViewError> {
        let worker = WorkerRuntime::new(script, config)
            .map_err(|e| WebViewError::Script(format!("Failed to create worker: {e}")))?;
        let id = self.next_worker_id;
        self.next_worker_id += 1;
        self.workers.insert(id, worker);
        Ok(id)
    }

    /// 向 Worker 发送消息。
    ///
    /// 消息以 JSON 字符串形式传递，Worker 端通过 `onmessage` 回调接收。
    pub fn post_message_to_worker(&mut self, worker_id: u64, message: &str) -> Result<(), WebViewError> {
        let worker = self
            .workers
            .get_mut(&worker_id)
            .ok_or_else(|| WebViewError::Script(format!("Worker {worker_id} not found")))?;
        worker
            .post_message(message)
            .map_err(|e| WebViewError::Script(format!("Failed to post message to worker {worker_id}: {e}")))
    }

    /// 向 Worker 发送额外脚本执行请求。
    pub fn execute_worker_script(&mut self, worker_id: u64, code: &str) -> Result<(), WebViewError> {
        let worker = self
            .workers
            .get_mut(&worker_id)
            .ok_or_else(|| WebViewError::Script(format!("Worker {worker_id} not found")))?;
        worker
            .execute_script(code)
            .map_err(|e| WebViewError::Script(format!("Failed to execute script on worker {worker_id}: {e}")))
    }

    /// 非阻塞地轮询 Worker 发出的事件。
    ///
    /// 返回 `(worker_id, event)` 对的列表。调用后内部缓冲被清空。
    pub fn poll_worker_events(&mut self) -> Vec<(u64, WorkerEvent)> {
        let mut events = Vec::new();
        let ids: Vec<u64> = self.workers.keys().copied().collect();
        for id in ids {
            if let Some(worker) = self.workers.get_mut(&id) {
                while let Some(event) = worker.try_recv() {
                    events.push((id, event));
                }
            }
        }
        events
    }

    /// 终止 Worker。
    ///
    /// Worker 线程会被强制停止，已终止的 Worker 不能再使用。
    pub fn terminate_worker(&mut self, worker_id: u64) -> bool {
        if let Some(mut worker) = self.workers.remove(&worker_id) {
            worker.terminate();
            true
        } else {
            false
        }
    }

    /// 获取 Worker 数量。
    pub fn worker_count(&self) -> usize {
        self.workers.len()
    }

    /// 检查 Worker 是否存在且仍在运行。
    pub fn is_worker_running(&self, worker_id: u64) -> bool {
        self.workers.get(&worker_id).is_some_and(|w| w.is_running())
    }

    /// 终止所有 Worker。
    pub fn terminate_all_workers(&mut self) {
        let ids: Vec<u64> = self.workers.keys().copied().collect();
        for id in ids {
            if let Some(mut worker) = self.workers.remove(&id) {
                worker.terminate();
            }
        }
    }

    /// 清空 HTTP 响应缓存（共享缓存，S6）。
    pub fn clear_http_cache(&mut self) {
        zero_net::shared_http_cache().lock().unwrap().clear();
    }

    /// 返回 HTTP 缓存条目数（共享缓存，S6）。
    pub fn http_cache_len(&self) -> usize {
        zero_net::shared_http_cache().lock().unwrap().len()
    }

    /// 返回 HTTP 缓存总字节数。
    pub fn http_cache_bytes(&self) -> usize {
        zero_net::shared_http_cache().lock().unwrap().total_bytes()
    }

    /// 获取安全上下文（只读）。
    ///
    /// 安全上下文包含 HSTS 存储和混合内容策略。
    pub fn security_context(&self) -> &SecurityContext {
        &self.security_context
    }

    /// 获取安全上下文（可变）。
    pub fn security_context_mut(&mut self) -> &mut SecurityContext {
        &mut self.security_context
    }

    /// 检查子资源 URL 是否可以安全加载。
    ///
    /// 执行 HSTS 升级 + 混合内容检测。用于页面内的 CSS/JS/图片等子资源加载。
    pub fn check_subresource_url(&mut self, url: &str, resource_type: &str) -> ResourceCheckResult {
        self.security_context.check_resource_url(url, resource_type)
    }
}

/// s87：module graph 抓取失败分类——进程内 `__zw_compile_module` 失败回传两态（返空 /
/// `resolved\x1f` 空码标记）的判定输入。语义对齐 HTML spec
/// fetch-a-single-module-script 的 module map 失败记账：parse 期失败随顶层记账
/// （JS 侧复抛同对象），fetch 期失败不入 map（JS 侧逐次新 TypeError）。
#[derive(Debug)]
enum ModuleGraphFailure {
    /// 顶层模块自身取回失败（文件缺失/MIME/跨源/空源）。
    TopFetch,
    /// 依赖 specifier 解析失败（裸 specifier——runner 路径宿主无 import map 恒失败；
    /// spec resolve-a-module-specifier）。
    DepResolution,
    /// 依赖取回失败（相对/绝对路径 404/MIME/跨源）。
    DepFetch,
}

/// s88：进程内 module 编译契约——`__zw_compile_module` 宿主回调与 V8 原生动态
/// import() 解析器（classic 上下文）共用。R3094：递归 fetch transitive deps（闭合
/// module graph），s252 起 registry 与入口编译键统一按**解析后 URL**（跨拼写查找经
/// resolve_registered_specifier URL-join 归一）、循环防护按解析后 URL。回传四态标记：
/// `resolved\x1fcode`（取回成功）/ `resolved\x1f` 空码（依赖解析失败）/ 空串（fetch
/// 期失败）/ `3\x1fresolved\x1fmessage`（链接/instantiation 期失败——逐次新
/// SyntaxError，不入 module map）。s87 失败语义（WPT dynamic-imports-fetch-error/
/// script-error 对象身份判据——HTML spec fetch-a-single-module-script module map
/// 失败记账）见 es_module `__zw_load_module` 与 v8_runtime `dynamic_import_callback`
/// 两侧消费。
/// s249：`type_attr` = 动态 import 属性 `with.type`（顶层模块的记账类型——css/text
/// 合成臂与 json 臂同源；依赖图的属性随各 import 语句自带，见递归内的
/// `extract_static_module_imports_with_attributes` 通道）。
/// s254：动态 import / 编译契约的 import map 应用——map 阶段命中才改写说明符
/// （映射值按 referring script base join 绝对化；键归一在 `ImportMap::resolve_mapped`
/// 内按同基址进行），未命中原样返回（既有 parent-join 路径零漂移）。s260：
/// Blocked 条目（null）→ `None`——调用方按解析失败终止（shim 契约空串 /
/// native resolver 空串均落 TypeError reject 面；spec：null 条目终止全部回退，
/// 不得落回 parent-join 抓取被阻断 URL）。
/// https://html.spec.whatwg.org/multipage/webappapis.html#resolve-a-module-specifier
/// 刀k576b：wptserve redirect handler（`…/redirect.py?location=U`）链预解析——script
/// 取回车道引擎侧直取**终跳 response URL**（spec fetch 跟随重定向；脚本基 URL、模块
/// 图基、RT resource name 均落 response URL——base-url.sub 判据：外链经 redirect.py
/// 取回的脚本，其动态 import() 相对解析基 = 目标目录非 redirect.py 所在目录）。逐跳解
/// `location`（query 值 percent 解码 + 相对当前跳 join，≤4 跳同 runner
/// metadata_record_chain 先例界）；非 redirect.py 终点 / 无 location 参数 / join 失败
/// → 原样返回零漂移（真实网络车道由 fetcher 跟随；本面只服务 runner 无重定向跟随的
/// 直取车道）。
/// https://wptserve.readthedocs.io/en/stable/handlers.html
fn resolve_wpt_redirect_chain(url: &str) -> String {
    let mut current = url.to_string();
    for _ in 0..4 {
        // clean path（去 scheme/authority/query）以 /redirect.py 结尾才进门——
        // 其他路径的 redirect.py 同名巧合零扰。
        let clean_path = match url::Url::parse(&current) {
            Ok(parsed) => parsed.path().trim_start_matches('/').to_string(),
            Err(_) => return current,
        };
        if !clean_path.ends_with("/redirect.py") {
            return current;
        }
        let location = url::Url::parse(&current)
            .ok()
            .and_then(|parsed| parsed.query().and_then(|q| wpt_redirect_query_value(q, "location")));
        let Some(location) = location else {
            return current;
        };
        let next = resolve_document_url(&current, &location);
        if next == current {
            return current;
        }
        current = next;
    }
    current
}

/// redirect.py `location` query 值提取（percent 解码——wptserve `?location=%3Fpipe=…`
/// 形；runner `wpt_query_value` 同语义的 webview 侧镜像）。
fn wpt_redirect_query_value(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if key != name {
            return None;
        }
        Some(
            percent_encoding::percent_decode_str(value)
                .decode_utf8_lossy()
                .to_string(),
        )
    })
}

/// 刀k576b：classic 外链脚本基 URL 消毒判定——spec fetch a classic script 步 6：
/// response 为 CORS-cross-origin（跨源且 mode no-cors，即无 `crossorigin` 属性）→
/// mutedErrors = true；create a classic script 步 1：mutedErrors → base URL 消毒为
/// about:blank（跨源 response URL 不暴露给 JS——消毒后 import() 相对解析按
/// cannot-be-a-base join 失败拒，base-url.sub sanitized 臂判据）。host 判定（scheme/
/// 端口不比）：runner 页锚 https://wpt.test 与模板替换 http://{{host}}:{{ports[http][0]}}
/// 同 host 同源族（上游同物理 origin 服务），严格 scheme+port 判定会误消毒
/// same-host 臂。任一 URL 无 authority（about:、data:）→ 不消毒零漂移。
/// https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-classic-script
/// https://html.spec.whatwg.org/multipage/webappapis.html#creating-a-classic-script
fn classic_script_base_url_sanitized(response_url: &str, page_url: &str, crossorigin_present: bool) -> bool {
    if crossorigin_present {
        return false;
    }
    let hosts = (|| -> Option<(String, String)> {
        let response_host = url::Url::parse(response_url).ok()?.host_str().map(str::to_string)?;
        let page_host = url::Url::parse(page_url).ok()?.host_str().map(str::to_string)?;
        Some((response_host, page_host))
    })();
    match hosts {
        Some((response_host, page_host)) => !response_host.eq_ignore_ascii_case(&page_host),
        None => false,
    }
}

fn apply_import_map(map: &Option<zero_script_sandbox::ImportMap>, base: &str, spec: &str) -> Option<String> {
    match map.as_ref().map(|m| m.resolve_mapped(spec, base)) {
        Some(zero_script_sandbox::ImportMapResolution::Resolved(mapped)) => Some(resolve_document_url(base, &mapped)),
        Some(zero_script_sandbox::ImportMapResolution::Blocked) => None,
        _ => Some(spec.to_string()),
    }
}

/// s373：module goal parse 预检回调窗的 scope 类型按 feature 归一——v8 形状为
/// scoped 回调窗转借的 `PinScope`；quickjs 形状无 V8 scope，恒以 `None` 穿透
///（注册点 cfg 互斥分支传 `None`，预检/探针窗缺席维持既有放行）。
#[cfg(feature = "v8")]
type CompileParseGateScope<'a, 'b> = zero_script_sandbox::v8::PinScope<'a, 'b>;
#[cfg(not(feature = "v8"))]
type CompileParseGateScope<'a, 'b> = ();

/// s373：`__zw_compile_module` 回调体（Plain/Scoped 两注册形态共享——宿主参数
/// 解析、import map 应用、deferred/eager 分派、契约调用）。`parse_gate` 穿 eager
/// 契约（scoped 回调窗 scope 转借，module goal parse 预检，见
/// [`compile_module_contract`]）；Plain 形态传 `None`（预检缺席维持既有放行）。
/// deferred 臂不预检（defer 超集承接面，test262 defer 语义桶无 parse 负例需求）。
/// s413：`declarative_css` = 声明式 CSS module map（load_html parse 期注册快照，
/// 收集链顶部命中免 fetch，eager/deferred 契约同穿）。
#[allow(clippy::type_complexity)] // 镜像 HostCallback 闭包形态（parse gate scope 转借）
fn zw_compile_module_shim_body(
    args: &[String],
    fetcher: &ScriptSourceFetcher,
    import_map: &Option<zero_script_sandbox::ImportMap>,
    declarative_css: &[(String, String)],
    parse_gate: Option<&mut CompileParseGateScope<'_, '_>>,
) -> String {
    let spec = args.first().map(String::as_str).unwrap_or("");
    let parent = args.get(1).map(String::as_str).unwrap_or("about:blank");
    if spec.is_empty() {
        return String::new();
    }
    // s249：第三参 = 动态 import 属性 `with.type`（prelude 校验后的
    // type 串；空串 = 无属性，JS 模块语义）。
    let type_attr = args.get(2).map(String::as_str).unwrap_or("");
    // s338：第四参 = 调用点模块 credentials mode（prelude `__zw_load_module`
    // 穿入：include/same-origin；空 = 旧宿主/直调形态，same-origin 缺省）。
    let credentials = args.get(3).map(String::as_str).unwrap_or("");
    // s254：import map 应用（map 阶段命中才改写；未命中既有 parent-join
    // 路径零漂移）。s260：Blocked → 空契约（TypeError 拒绝面，
    // 不回退 parent-join 抓取被阻断 URL）。
    let Some(spec_eff) = apply_import_map(import_map, parent, spec) else {
        return String::new();
    };
    // s360：第五参 = defer 标记（shim `__zw_load_module_deferred` 穿 '1'）
    // ——入口走延迟求值发射（build_module_script_deferred：depsPromise 急切
    // 依赖图 + runBody 延迟体），产物记录对象 IIFE 由 shim 门面化。合同
    // 失败回落空串（shim 顶层取回失败面 TypeError——与 eager 契约空串同
    // 语义；链接失败 tag 3 由该函数自带）。
    // https://tc39.es/proposal-defer-import-eval/
    let deferred = args.get(4).map(String::as_str) == Some("1");
    if deferred {
        return compile_module_contract_deferred(
            fetcher,
            parent,
            &spec_eff,
            declarative_css,
            if credentials.is_empty() || credentials == "same-origin" {
                None
            } else {
                Some(credentials)
            },
            // s374：defer 面 TLA 探针窗同 parse_gate 槽（Scoped 回调窗转借）。
            parse_gate,
        )
        .unwrap_or_default();
    }
    compile_module_contract(
        fetcher,
        parent,
        &spec_eff,
        if type_attr.is_empty() { None } else { Some(type_attr) },
        declarative_css,
        // s268：动态 import() 元素级 referrerpolicy 未穿（回调契约
        // 无元素上下文；doc 默认链回落）——语料无钉面，spec 动态面
        // 挂账（s116 module-import-referrer 同域）。
        None,
        // s338：credentials 经 `__zw_cred` 查询标记穿 fetcher 契约
        //（fetcher 无 credentials 形参，s124 `__zw_lp` 同法；真实 HTTP
        // 宿主忽略未知查询参数，renderer/tab 旧宿主第 4 参缺省
        // same-origin 面）。registry/缓存记账键取原始 spec，不带标记。
        // same-origin 缺省面**不带标记**（取回 src 逐字节零漂移——既有
        // 精确 src 匹配 fetcher/端点臂不受扰，s124 有值才附标记同规）；
        // fetcher 臂无标记 = same-origin 缺省语义。
        // FIXME(s339)：classic 车道（native resolver）无 credentials
        // 槽——延迟 promise_test 调用打破槽位刷新（s124 同形挂账）。
        if credentials.is_empty() || credentials == "same-origin" {
            None
        } else {
            Some(credentials)
        },
        parse_gate,
    )
}

#[allow(clippy::too_many_arguments)] // s413：声明式 map 穿参 +1 形参（8 参——s338 同法既有面）
#[cfg_attr(not(feature = "v8"), allow(unused_mut))] // quickjs 形状预检/探针窗缺席，mut 无消费点
fn compile_module_contract(
    fetcher: &ScriptSourceFetcher,
    parent: &str,
    spec: &str,
    type_attr: Option<&str>,
    // s413：声明式 CSS module map（收集链顶部命中免 fetch——静态图收集同源）。
    declarative_css: &[(String, String)],
    referrer_policy: Option<&str>,
    credentials: Option<&str>,
    // s373：module goal parse 预检的调用窗 scope（`HostCallback::Scoped` 回调窗转借；
    // None = 无预检通道——classic native resolver 面与降级 Plain 形态，维持既有放行）。
    // s374：同一窗复用 TLA 探针注入（gate 后 reborrow，见 Ok 臂）。
    mut parse_gate: Option<&mut CompileParseGateScope<'_, '_>>,
) -> String {
    let mut reg = zero_script_sandbox::ModuleRegistry::new();
    let mut visited = std::collections::HashSet::new();
    match collect_module_deps_recursive(
        fetcher,
        parent,
        spec,
        false,
        type_attr,
        declarative_css,
        referrer_policy,
        credentials,
        &mut reg,
        &mut visited,
    ) {
        Ok(()) => {
            // s252：入口编译键 = 解析后 URL（registry 同键形，见 collect 注册口径）——
            // 依赖查找经 resolve_registered_specifier 统一归一到解析 URL，跨拼写命中。
            let resolved = resolve_document_url(parent, spec);
            // s373：module goal parse 预检——IIFE 转换把模块体降为 classic function
            // 上下文，module-only 早期错误（escaped keyword StringValue 归一、dup
            // export、await-as-identifier、strict with 等）在转换面放行，test262
            // module 变体负例（negative phase=parse）依赖引擎原生拒绝；IIFE 编译前
            // 对取回源做原生 ParseModule 检查（scope 窗形态，见 module_parse_gate）。
            // 失败 → tag 5 契约（s397：parse 失败按 module map 失败记账语义走缓存
            // 复抛同对象，shim `__zw_load_module` 态⑤；旧 tag 3 逐次新 SyntaxError
            // 违 spec——WPT dynamic-imports-script-error「the same error object for
            // parse error」钉面）——spec：parse 失败先于依赖求值，误 fetch 已发生
            // 但取回源不再执行（escape-sequence-import 判据：入口 parse 失败直接
            // SyntaxError）。未发布提案静态形式（import defer/source，s360 超集承接
            // 面）由 gate 腿豁免。tag 5 仅本臂发射（native resolver 路径
            // parse_gate=None，v8_runtime 契约解析器不暴露新态）。
            // https://tc39.es/ecma262/#sec-parsemodule
            // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
            // quickjs 形状无 scoped 通道（parse_gate 恒 None），预检块整体缺席
            //（cfg 门控，语义同 Plain 形态既有放行）。
            #[cfg(feature = "v8")]
            if let Some(scope) = parse_gate.as_deref_mut()
                && let Some(source) = reg.get(&resolved)
                && let Some(msg) = zero_script_sandbox::module_parse_gate(scope, source, &resolved)
            {
                tracing::warn!("module parse 预检拒绝，契约按 tag 5 缓存失败面拒绝: {resolved}");
                return format!("5\u{1f}{resolved}\u{1f}{msg}");
            }
            // s374：TLA 判定注入（同 parse_gate 回调窗）——依赖图全源预判定后经
            // `set_tla_overrides` 穿给转换层 is_async 判定。**单调不减设计
            //（s374-r3）**：扫描器命中源（含 `await <模板串/正则>` 等 classic 腿
            // sloppy 语义误合法形态——tagged template 调用/除法链）恒保持 true
            //（v1 行为零翻红面）；扫描器未命中源才交 V8 原生探针仲裁
            //（module_tla_probe 双腿函数体编译）回收深度门漏检面（裸块/if 块
            // await）。转换段结束 clear 恢复扫描器判定路径。无窗路径
            //（native resolver/classic 面，parse_gate=None）不注入，维持扫描器现状。
            // s374 探针窗同 parse_gate cfg 门控——quickjs 形状无窗路径，维持
            // 扫描器判定现状（无窗路径不注入，见上注）。
            #[cfg(feature = "v8")]
            if let Some(scope) = parse_gate.as_deref_mut() {
                let tla_map = reg
                    .iter()
                    .filter_map(|(key, source)| {
                        if zero_script_sandbox::module_source_has_top_level_await(source) {
                            Some((key.to_string(), true))
                        } else {
                            zero_script_sandbox::module_tla_probe(scope, source)
                                .map(|verdict| (key.to_string(), verdict))
                        }
                    })
                    .collect::<std::collections::HashMap<_, _>>();
                zero_script_sandbox::set_tla_overrides(tla_map);
            }
            let tla_injected = parse_gate.is_some();
            let contract = match zero_script_sandbox::compile_dependency_iife(&resolved, &reg) {
                // s361：产物前拼动态 import helper 段（语句包立即执行函数后接 iife
                // 表达式——契约 eval 是 `(code)` 表达式求值形态）——嵌套 `import()`
                // 内联体在非 module 页面（prelude 从未执行）的 eval 上下文缺
                // `__zw_dynamic_import`（cyclic 页 ReferenceError 红态实证面）；
                // helper 定义幂等，module 页面包重定义零行为漂移。
                Ok(iife) => format!(
                    "{resolved}\u{1f}(function(){{{}return ({iife});}})()",
                    zero_script_sandbox::module_dynamic_import_helpers_prelude()
                ),
                // s252：链接/instantiation 期失败（缺导出等 CompileError）→ tag 3 逐次新
                // SyntaxError（spec：link 失败不入 module map、不记账，逐次新错误对象——
                // WPT dynamic-imports-script-error「instantiation error」判据 SyntaxError
                // + differentErrorObjects）。其余（RuntimeError 等）维持空串 TypeError 面。
                Err(e @ zero_script_sandbox::ScriptError::CompileError(_)) => {
                    tracing::warn!("compile module {spec} (transitive fetch): {e}");
                    format!("3\u{1f}{resolved}\u{1f}{e}")
                }
                Err(_) => {
                    tracing::warn!("compile module {spec} (transitive fetch)");
                    String::new()
                }
            };
            if tla_injected {
                zero_script_sandbox::clear_tla_overrides();
            }
            contract
        }
        Err(ModuleGraphFailure::DepResolution) => format!("{}\u{1f}", resolve_document_url(parent, spec)),
        Err(failure @ (ModuleGraphFailure::TopFetch | ModuleGraphFailure::DepFetch)) => {
            tracing::warn!("collect module {spec} (transitive fetch): {failure:?}");
            String::new()
        }
    }
}

/// s360：defer 契约（[`compile_module_contract`] 的延迟求值变体）——入口以
/// [`zero_script_sandbox::compile_dependency_iife_deferred`] 编译为记录对象 IIFE
///（`{exports, depsPromise, runBody}`），依赖图急切求值、入口体延迟。失败面镜像
/// eager 契约：链接失败 tag 3 逐次新 SyntaxError、其余空串 TypeError。
/// s413：声明式 CSS module map 同穿（入口 type_attr=None 面下 map 命中仅
/// type=css 的 import 语句自带属性臂生效——defer 语料无 css 面，机制对齐 eager）。
/// https://tc39.es/proposal-defer-import-eval/
#[cfg_attr(not(feature = "v8"), allow(unused_mut))] // 同上：quickjs 形状窗缺席
fn compile_module_contract_deferred(
    fetcher: &ScriptSourceFetcher,
    parent: &str,
    spec: &str,
    declarative_css: &[(String, String)],
    credentials: Option<&str>,
    // s374：同 eager 变体的回调窗 scope（defer 面 TLA 探针注入；None = 无窗路径
    // 维持扫描器判定）。defer 面暂不接 module parse 预检（defer 簇 test262 71 案
    // 已定性 V8 引擎侧不回收，见 dc2-test262-cluster-triage 证据文）。
    mut parse_gate: Option<&mut CompileParseGateScope<'_, '_>>,
) -> Option<String> {
    let mut reg = zero_script_sandbox::ModuleRegistry::new();
    let mut visited = std::collections::HashSet::new();
    match collect_module_deps_recursive(
        fetcher,
        parent,
        spec,
        false,
        None,
        declarative_css,
        None,
        credentials,
        &mut reg,
        &mut visited,
    ) {
        Ok(()) => {
            let resolved = resolve_document_url(parent, spec);
            // s374：TLA 判定注入（同 eager 变体的单调不减设计，s374-r3，见
            // compile_module_contract 注记）——defer 面 is_async 判定同漏检面。
            // s374 探针窗同 eager 变体 cfg 门控（quickjs 形状无窗，见上注）。
            #[cfg(feature = "v8")]
            if let Some(scope) = parse_gate.as_deref_mut() {
                let tla_map = reg
                    .iter()
                    .filter_map(|(key, source)| {
                        if zero_script_sandbox::module_source_has_top_level_await(source) {
                            Some((key.to_string(), true))
                        } else {
                            zero_script_sandbox::module_tla_probe(scope, source)
                                .map(|verdict| (key.to_string(), verdict))
                        }
                    })
                    .collect::<std::collections::HashMap<_, _>>();
                zero_script_sandbox::set_tla_overrides(tla_map);
            }
            let tla_injected = parse_gate.is_some();
            let contract = match zero_script_sandbox::compile_dependency_iife_deferred(&resolved, &reg) {
                // s361：helper 段同拼（见 compile_module_contract Ok 臂注记）——defer
                // 契约 eval 上下文的嵌套 `import()` 内联体同缺 helper 面。
                Ok(iife) => Some(format!(
                    "{resolved}\u{1f}(function(){{{}return ({iife});}})()",
                    zero_script_sandbox::module_dynamic_import_helpers_prelude()
                )),
                Err(e @ zero_script_sandbox::ScriptError::CompileError(_)) => {
                    tracing::warn!("compile defer module {spec} (transitive fetch): {e}");
                    Some(format!("3\u{1f}{resolved}\u{1f}{e}"))
                }
                Err(_) => {
                    tracing::warn!("compile defer module {spec} (transitive fetch)");
                    None
                }
            };
            if tla_injected {
                zero_script_sandbox::clear_tla_overrides();
            }
            contract
        }
        Err(ModuleGraphFailure::DepResolution) => Some(format!("{}\u{1f}", resolve_document_url(parent, spec))),
        Err(failure @ (ModuleGraphFailure::TopFetch | ModuleGraphFailure::DepFetch)) => {
            tracing::warn!("collect defer module {spec} (transitive fetch): {failure:?}");
            None
        }
    }
}

/// 递归抓取 module graph（transitive deps），供进程内 `__zw_compile_module`（R3094）闭合 module graph。
/// s252 起 registry 按**解析后 URL**注册源（与入口编译键、动态面 `__moduleCache` 记账键
/// 同键形——HTML spec module map 按 URL 记账、同一模块唯一；importer 侧跨拼写查找由
/// resolve_registered_specifier 的 URL-join 臂统一归一）。循环防护按**解析后 URL**
/// （同一 module 经不同 raw spec 引用视为同一，避免死循环）。
/// fetcher 解析 spec 相对 parent_url。`is_dep` 区分顶层/递归调用——失败分类的归属面。
/// s101（钻石依赖/自导入）语义由 URL 归一自然覆盖：同 module 经不同拼写引用 →
/// 解析后同 URL → visited 命中一次取回，两导入方查找同落该键
///（module/imports.html imports-self-inner 实证面）。
/// https://html.spec.whatwg.org/multipage/webappapis.html#module-map
/// s249/s413：CSS 数据模块合成源（fetch 通道与声明式 map 通道同形）——
/// `export default (function(){ … new CSSStyleSheet().replaceSync(<literal>) … })();`
/// sheet 构造复用页面 shim CSSOM（R2809 constructable sheet），default 导入得
/// constructable CSSStyleSheet 实例。literal 用 serde_json 字符串转义（String 形态
/// 序列化无错误路径，Err 不可达时回落空串字面量——原 fetch 通道 map_err 同效）。
/// https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
fn css_module_synth_source(css: &str) -> String {
    let literal = serde_json::to_string(css).unwrap_or_else(|_| "\"\"".to_string());
    format!("export default (function(){{var s=new CSSStyleSheet();s.replaceSync({literal});return s;}})();")
}

#[allow(clippy::too_many_arguments)] // s413：声明式 map 穿参 +1 形参（10 参——s338 同法既有面）
fn collect_module_deps_recursive(
    fetcher: &ScriptSourceFetcher,
    parent_url: &str,
    spec: &str,
    is_dep: bool,
    type_attr: Option<&str>,
    // s413（html-semantics M2）：声明式 CSS module map（load_html parse 期注册快照）。
    declarative_css: &[(String, String)],
    referrer_policy: Option<&str>,
    credentials: Option<&str>,
    registry: &mut zero_script_sandbox::ModuleRegistry,
    visited: &mut std::collections::HashSet<String>,
) -> Result<(), ModuleGraphFailure> {
    // s413（html-semantics M2）：声明式 CSS module map 命中 → 免 fetch 直接合成
    // CSSStyleSheet 模块（s249 fetch 通道同形合成源）。插在裸名失败检查**之前**——
    // 静态 `import "foo" with {type:"css"}`（is_dep=true 裸名）经 map 命中放行，
    // 未命中维持既有 DepResolution。查键 = specifier 按 import 基解析（内联模块基 =
    // 页面 URL，与注册侧口径一致）；**外链模块基不同面为已知限制**（注册键按页面
    // URL，语料 import 全部内联模块承载，无钉面）。
    // https://github.com/MicrosoftEdge/MSEdgeExplainers/blob/main/ShadowDOM/explainer.md
    if type_attr == Some("css") {
        let key = resolve_document_url(parent_url, spec);
        if let Some((_, css)) = declarative_css.iter().find(|(k, _)| *k == key) {
            registry.register(&key, &css_module_synth_source(css));
            return Ok(());
        }
    }
    // s87：裸 specifier（无 `./` `../` `/` 前缀、非绝对 URL）无 import map 即解析失败
    // （依赖面归属 DepResolution——parse 期失败随顶层记账；顶层裸 specifier 由 JS 侧
    // 按取回失败逐次新对象处理，对齐 WPT bad-module-specifier 行判据）。
    // 刀k437：裸 specifier 先过 import map 的 map 阶段（resolve a module specifier
    // 规范序——map 查找先于「不可按 URL 解析即失败」；s87 时代 registry 无 map 面，
    // 命中按映射 URL 继续共享流程、Blocked/Miss 维持既有 DepResolution。
    // resolve_mapped 而非 resolve：Miss 不得落 asURL 回退（'#' 裸名会被 fragment
    // join 伪命中为自 URL），且 Blocked 终止全部回退。流式 importmap（
    // stream-html-defer-async test4 双子测）的 `#streamed-dep` 静态 import 即栽在
    // 此门——依赖收集先于 transform/链接的 resolve_registered_specifier map 阶段，
    // 旧形裸名在此即 DepResolution，map 永不被咨询）。
    // https://html.spec.whatwg.org/multipage/webappapis.html#resolve-a-module-specifier
    let is_bare =
        !spec.starts_with("./") && !spec.starts_with("../") && !spec.starts_with('/') && !spec.contains("://");
    let bare_mapped: Option<String> = if is_dep && is_bare {
        let mapped = registry
            .import_map()
            .map(|map| map.resolve_mapped(spec, parent_url))
            .unwrap_or(zero_script_sandbox::ImportMapResolution::Miss);
        match mapped {
            zero_script_sandbox::ImportMapResolution::Resolved(mapped_url) => Some(mapped_url),
            zero_script_sandbox::ImportMapResolution::Blocked | zero_script_sandbox::ImportMapResolution::Miss => {
                return Err(ModuleGraphFailure::DepResolution);
            }
        }
    } else {
        None
    };
    let spec: &str = bare_mapped.as_deref().unwrap_or(spec);
    let url = resolve_document_url(parent_url, spec);
    if visited.contains(&url) {
        // 循环防护（解析后 URL）；s101 钻石依赖/自导入：同 URL 异拼写引用到此即止，
        // 导入方查找经 URL-join 归一到同键（s252 abs 键口径，无须按拼写补注册）。
        return Ok(());
    }
    visited.insert(url.clone());
    // s249：数据模块类型穿参——fetcher 契约 `(page_url, src)` 无类型形参，以内部
    // 标记查询参数携带（s124 `__zw_lp` 同法；runner fetcher 消费后剥离，真实 HTTP
    // 宿主忽略未知查询参数）。k275：json 面同入标记通道——无标记请求 = JS 意图
    // （fetch JavaScript MIME type 门），JSON 数据意图与 JS 意图对同一 .json URL
    // 在 fetcher 侧不可分（intent-blind），不标记则 JSON MIME 静态文件被 JS 判型
    // 误接管（json-module/repeated-imports 测 1 判据：无 type 引 .json 应拒
    // TypeError）。css/text 既有标记同通道。
    // s268：元素级 referrerpolicy 同通道穿参（`__zw_lp`，runner fetcher 端点臂消费
    // 剥离）——spec：图内请求 Referrer 策略 = 发起元素策略，逐层继承。
    let fetch_spec = match type_attr {
        Some(t @ ("css" | "text" | "json")) => {
            let sep = if spec.contains('?') { '&' } else { '?' };
            format!("{spec}{sep}__zw_mtype={t}")
        }
        _ => spec.to_string(),
    };
    let fetch_spec = match referrer_policy {
        Some(policy) => {
            let sep = if fetch_spec.contains('?') { '&' } else { '?' };
            format!("{fetch_spec}{sep}__zw_lp={policy}")
        }
        None => fetch_spec,
    };
    // s338：credentials 同通道穿参（`__zw_cred=<mode>`，runner fetcher check-cookie
    // 端点臂消费；真实 HTTP 宿主忽略未知查询参数）。静态图 descendant 继承入口
    // mode（下方递归透传——spec 图内取回沿顶层 fetch options）。值恒 same-origin/
    // include 内部常量，无转义面。
    // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
    let fetch_spec = match credentials {
        Some(mode) => {
            let sep = if fetch_spec.contains('?') { '&' } else { '?' };
            format!("{fetch_spec}{sep}__zw_cred={mode}")
        }
        None => fetch_spec,
    };
    // 刀k575：module 通道标记——fetcher 契约 `(page_url, src)` 无 module 形参，以
    // 内部标记查询参数携带（s249 `__zw_mtype`/s268 `__zw_lp`/s338 `__zw_cred`
    // 同通道先例；真实 HTTP 宿主忽略未知查询参数）。本函数是静态图/动态 import
    // 根与依赖/元素图的单一 fetch 点，全 module 请求统一携带；runner fetcher
    // 消费：module 请求恒 CORS 模式（request mode "cors"），跨源无有效
    // Access-Control-Allow-Origin 响应按网络错误失败 → import() 拒 TypeError /
    // 元素 error 事件。注册/visited 键 = 解析后 URL（无标记），module map 口径
    // 零漂移。
    // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
    let fetch_spec = {
        let sep = if fetch_spec.contains('?') { '&' } else { '?' };
        format!("{fetch_spec}{sep}__zw_mod=1")
    };
    let source = fetcher(parent_url, &fetch_spec).map_err(|_| {
        if is_dep {
            ModuleGraphFailure::DepFetch
        } else {
            ModuleGraphFailure::TopFetch
        }
    })?;
    if source.is_empty() && type_attr != Some("text") {
        // s268：text 数据模块空体合法（上游 referrer-checker 端点 no-referrer 臂回
        // 裸空 Referer——`export default "";` 合成面照常成立）；其余类型空体维持
        // 取回失败语义（fetcher 契约既有防线，语料无空体 .js/.json/.css 钉面）。
        return Err(if is_dep {
            ModuleGraphFailure::DepFetch
        } else {
            ModuleGraphFailure::TopFetch
        });
    }
    // s252：key = 解析后 URL（module map 记账口径；importer 侧按原拼写写的 import 由
    // resolve_registered_specifier URL-join 臂归一到本键）。
    registry.register(&url, &source);
    // s107（JSON module）：`import … with { type: "json" }` → 响应体校验为合法 JSON
    // 后合成 JS 模块源 `export default <字面量>;`（serde_json 规范化内嵌；default
    // 导入经既有 export transform/导出扫描自动成立）。
    // s249：parse 失败改判——旧版按网络错误（Err(TopFetch)，元素 fire error）；
    // spec 口径 parse 失败属 internalize 期失败，以 SyntaxError 报告（WPT
    // json-module/parse-error 判据：window error 事件 error instanceof SyntaxError；
    // crossorigin-import-parse-error 双页无类型断言，语义变更零位移）。synth 体
    // throw → 静态面经 prelude 急切求值向 window 报错；动态面经 `__zw_load_module`
    // catch 入 `__moduleFailures` 复抛同对象（parse 失败入 map 记账，s87 ③ 同口径）。
    // 数据模块无依赖不递归。charset 转换未建模（fetcher 按 UTF-8 lossy 交付）——
    // charset 域页面维持非 P 挂账。
    // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
    if type_attr == Some("json") {
        let fetch_failure = || {
            if is_dep {
                ModuleGraphFailure::DepFetch
            } else {
                ModuleGraphFailure::TopFetch
            }
        };
        let synth = match serde_json::from_str::<serde_json::Value>(&source) {
            Ok(value) => {
                let literal = serde_json::to_string(&value).map_err(|_| fetch_failure())?;
                format!("export default {literal};")
            }
            Err(e) => {
                let message = serde_json::to_string(&e.to_string()).map_err(|_| fetch_failure())?;
                let url_js = serde_json::to_string(&url).map_err(|_| fetch_failure())?;
                // s359（报告位置 file 坐标）：parse 失败的 SyntaxError 携带**本数据模块
                // URL**（`fileName` 自有属性）——求值抛错经 s255 哨兵上报时 reportError
                // 第二参从原值读取，WPT json-module/parse-error-location 判据
                // `e.filename === parse-error.json 的绝对 URL`。spec extract error
                // information 的 filename 属 implementation-defined derived values，
                // 按抛出模块定位（浏览器一致行为）。
                // 首行补 `export default undefined;`——纯 throw 体无导出面，入口静态
                // import 的 compile 期 export 扫描（ensure_module_export）会先于本体
                // 求值以「does not provide an export named default」链接失败短路
                //（probe17 实证），SyntaxError 永不执行；补 default 导出后链接成立，
                // 抛错在求值期发生（spec：JSON parse 失败属 internalize 期失败，
                // 经模块记录传播 SyntaxError——parse-error/parse-error-location 双判据）。
                // https://html.spec.whatwg.org/multipage/webappapis.html#extract-error
                format!(
                    "export default undefined;var __zwJsonParseErr=new SyntaxError({message});__zwJsonParseErr.fileName={url_js};throw __zwJsonParseErr;"
                )
            }
        };
        registry.register(&url, &synth);
        return Ok(());
    }
    // s249（CSS module）：`with { type: "css" }` → 响应体（UTF-8 文本）合成 JS 模块
    // 源 `export default (function(){ … new CSSStyleSheet().replaceSync(原文) … })();`
    // ——sheet 构造与 CSS 解析全部复用页面 shim CSSOM（R2809 constructable sheet：
    // cssRules/insertRule/replaceSync + adoptedStyleSheets 生效链），default 导入得
    // constructable CSSStyleSheet 实例。CSS parse 错误不拒模块（CSSOM best-effort
    // 容错，WPT css-module-parse-error 判据）；MIME 校验在 runner fetcher 数据模块
    // intent 臂（`__zw_mtype` 标记消费侧）。合成 literal 用 serde_json 字符串转义
    //（合法 JS 字符串字面量）。多行 CSS 原文经转义内嵌单行。s413：合成源抽共享
    // helper（fetch 通道与声明式 map 通道同形）。
    // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
    if type_attr == Some("css") {
        registry.register(&url, &css_module_synth_source(&source));
        return Ok(());
    }
    // s249（text module）：`with { type: "text" }` → 响应体作字符串字面量合成
    // `export default <literal>;`（WPT text-module/module 判据：default = 原文串）。
    // https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
    if type_attr == Some("text") {
        let fetch_failure = || {
            if is_dep {
                ModuleGraphFailure::DepFetch
            } else {
                ModuleGraphFailure::TopFetch
            }
        };
        let literal = serde_json::to_string(&source).map_err(|_| fetch_failure())?;
        let synth = format!("export default {literal};");
        registry.register(&url, &synth);
        return Ok(());
    }
    for (imp, attr) in zero_script_sandbox::extract_static_module_imports_with_attributes(&source) {
        // s268：descendant 逐层继承顶层元素的策略（图内请求 Referrer 策略 = 发起
        // 取回的 script 元素策略；嵌套模块自身属性面语料无钉 FIXME——spec 各请求
        // 按其发起元素就近取属性，本通道先按顶层继承口径收口三数据模块 face）。
        // s338：credentials 同口径逐层继承入口 mode。s413：声明式 map 同穿
        // （嵌套模块内的 css import 同源命中——查键按嵌套模块自身 URL 基解析）。
        collect_module_deps_recursive(
            fetcher,
            &url,
            &imp,
            true,
            attr.as_deref(),
            declarative_css,
            referrer_policy,
            credentials,
            registry,
            visited,
        )?;
    }
    Ok(())
}

/// s107（SRI）：按 integrity metadata 属性校验响应字节——属性为空格分隔的
/// `algo-digest` 列表，任一项命中即通过；algo 大小写不敏感（sha256/sha384/sha512，
/// corpus sha384 单项）。digest 选项（`?XX`）与 classic 外链脚本面未建模（FIXME）。
/// https://w3c.github.io/webappsec-subresource-integrity/#verify-integrity-metadata-algorithm
/// integrity 元数据 hash 候选解析（刀sridom，SRI grammar）——空白分隔
/// `alg-b64` 表达式取裸 b64；unsupported 算法（sha256/384/512 外）解析期丢弃
///（SRI §parse metadata：不识别的算法不入候选，「matching plus unsupported
/// integrity」语料判据）；空 b64 表达式丢弃。候选供 CSP integrity 放行道
///（[`SecurityContext::check_script_hashes`]）全量匹配判定。
/// https://w3c.github.io/webappsec-sri/#parse-metadata
fn integrity_hash_candidates(meta: &str) -> Vec<&str> {
    meta.split_whitespace()
        .filter_map(|expr| match expr.split_once('-') {
            Some((alg, b64))
                if matches!(alg.to_ascii_lowercase().as_str(), "sha256" | "sha384" | "sha512") && !b64.is_empty() =>
            {
                Some(b64)
            }
            _ => None,
        })
        .collect()
}

fn integrity_metadata_matches(source: &str, attr: &str) -> bool {
    use sha2::Digest;
    let bytes = source.as_bytes();
    attr.split_whitespace().any(|entry| {
        let Some((algo, digest)) = entry.split_once('-') else {
            return false;
        };
        let computed = match algo.to_ascii_lowercase().as_str() {
            "sha256" => base64_encode(&sha2::Sha256::digest(bytes)),
            "sha384" => base64_encode(&sha2::Sha384::digest(bytes)),
            "sha512" => base64_encode(&sha2::Sha512::digest(bytes)),
            _ => return false,
        };
        computed == digest.trim()
    })
}

/// 将字节编码为 base64 字符串。
///
/// WASM 桥接使用 base64 在 JS 和 Rust 之间传递内存数据。
pub(crate) fn base64_encode(data: &[u8]) -> String {
    const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::with_capacity(data.len() * 4 / 3 + 4);
    for chunk in data.chunks(3) {
        let a = chunk[0];
        let b = if chunk.len() > 1 { chunk[1] } else { 0 };
        let c = if chunk.len() > 2 { chunk[2] } else { 0 };
        result.push(B64[(a >> 2) as usize] as char);
        result.push(B64[(((a & 3) << 4) | (b >> 4)) as usize] as char);
        result.push(if chunk.len() > 1 {
            B64[(((b & 0xF) << 2) | (c >> 6)) as usize] as char
        } else {
            '='
        });
        result.push(if chunk.len() > 2 {
            B64[(c & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    result
}

/// 将 base64 字符串解码为字节。
///
/// WASM 桥接使用 base64 在 JS 和 Rust 之间传递 WASM 字节码。
pub(crate) fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    let input = input.trim();
    if input.is_empty() {
        return Ok(Vec::new());
    }

    // 查找表
    let mut lookup = [0u8; 256];
    for (i, &b) in B64.iter().enumerate() {
        lookup[b as usize] = i as u8;
    }

    let input_bytes = input.as_bytes();
    let mut result = Vec::with_capacity(input.len() * 3 / 4);

    let mut i = 0;
    while i + 4 <= input_bytes.len() {
        let a = lookup[input_bytes[i] as usize] as u32;
        let b = lookup[input_bytes[i + 1] as usize] as u32;
        let c = if input_bytes[i + 2] == b'=' {
            0
        } else {
            lookup[input_bytes[i + 2] as usize] as u32
        };
        let d = if input_bytes[i + 3] == b'=' {
            0
        } else {
            lookup[input_bytes[i + 3] as usize] as u32
        };

        result.push(((a << 2) | (b >> 4)) as u8);
        if input_bytes[i + 2] != b'=' {
            result.push((((b & 0xF) << 4) | (c >> 2)) as u8);
        }
        if input_bytes[i + 3] != b'=' {
            result.push((((c & 0x3) << 6) | d) as u8);
        }

        i += 4;
    }

    Ok(result)
}

/// 转义字符串中的 JavaScript 特殊字符，防止注入。
///
/// 替换 `'`、`\`、`</script>` 等字符为安全序列。
/// event-loop-spec M2 MO-S1 排空批条目：(target sel, record type, attributeName,
/// oldValue, added 节点 selector 串，removed 节点 selector 串, previousSibling sel,
/// nextSibling sel)。（MO-S2 扩展 prev/next 臂——next 由当前树反推，见 drain 注释。）
type DrainedMutation = (
    String,
    &'static str,
    Option<String>,
    Option<String>,
    String,
    String,
    Option<String>,
    Option<String>,
);

fn escape_js_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\'' => out.push_str("\\'"),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '<' => {
                // 检查是否为 </script> 序列（不区分大小写）
                out.push('\\');
                out.push('x');
                out.push('3');
                out.push('c');
            }
            _ => out.push(ch),
        }
    }
    out
}

// ── WASM 桥接类型化协议助手（page-wasm M1 切片 2）──
//
// 线格式（JS ↔ host 协议字符串，JSON 兼容）：
// - i32 → number；f32/f64 → number（宿主侧按声明类型收敛到 WasmValue）
// - i64 → 十进制字符串（JSON.stringify 不支持 BigInt）
// - 返回值注入为 JS 字面量：i64 → `Nn`（BigInt 字面量）、NaN/±Infinity → JS 同名
//   字面量（Rust Display 的 `inf` 不是合法 JS 标识）

/// 按声明类型把 JS 侧线格式值解析为 `WasmValue`。
fn parse_wire_arg(v: &serde_json::Value, ty: zero_wasm_sandbox::WasmValueType) -> zero_wasm_sandbox::WasmValue {
    use zero_wasm_sandbox::{WasmValue, WasmValueType};
    match ty {
        WasmValueType::I32 => WasmValue::I32(v.as_i64().unwrap_or(0) as i32),
        WasmValueType::I64 => WasmValue::I64(v.as_str().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0)),
        WasmValueType::F32 => WasmValue::F32(v.as_f64().unwrap_or(0.0) as f32),
        WasmValueType::F64 => WasmValue::F64(v.as_f64().unwrap_or(0.0)),
    }
}

/// 生成 JS 实参（按声明类型）转线格式值的表达式（在导出包装函数体内求值，
/// `args` 为 arguments 数组）。
fn js_arg_coercion(ty: zero_wasm_sandbox::WasmValueType, index: usize) -> String {
    use zero_wasm_sandbox::WasmValueType;
    match ty {
        WasmValueType::I32 => format!("(typeof args[{index}] === 'number' ? (args[{index}]|0) : 0)"),
        WasmValueType::I64 => {
            format!("(typeof args[{index}] === 'bigint' ? args[{index}].toString() : String(args[{index}]))")
        }
        WasmValueType::F32 | WasmValueType::F64 => format!("Number(args[{index}])"),
    }
}

/// 导出描述列表 → JS 字面量（`WebAssembly.Module.exports()` 的
/// `{name, kind}` 描述数组；名字经 JSON 转义防注入）。
fn js_descriptors_literal(descriptors: &[zero_wasm_sandbox::ExportDescriptor]) -> String {
    let items: Vec<String> = descriptors
        .iter()
        .map(|d| {
            let name = serde_json::to_string(&d.name).unwrap_or_else(|_| "\"\"".into());
            format!("{{name: {}, kind: '{}'}}", name, d.kind.as_js_kind())
        })
        .collect();
    format!("[{}]", items.join(", "))
}

// ── WASM 桥 import 重入通道（page-wasm M3 切片 1b）──
//
// HostFn 要求 Send+Sync，而 `Box<dyn Sandbox>` 两者皆无——HostFn 闭包只捕获 import
// id，JS 沙箱经线程局部指针在**排空作用域**内传递（WebView 单线程；set → call →
// clear 严格作用域，期间宿主代码不持有 js_sandbox 的其他 Rust 借用）。
thread_local! {
    static NESTED_JS_SANDBOX: std::cell::RefCell<Option<*mut dyn zero_script_sandbox::Sandbox>> =
        const { std::cell::RefCell::new(None) };
}

/// 排空作用域守卫——Drop 时清除线程局部指针。
struct NestedJsGuard;

impl Drop for NestedJsGuard {
    fn drop(&mut self) {
        clear_nested_js_sandbox();
    }
}

/// 在排空作用域内置入 JS 沙箱指针（作用域内 HostFn 可经 [`nested_invoke_import`] 重入）。
/// 返回的 guard 存活期即作用域。
fn set_nested_js_sandbox(sandbox: &mut dyn zero_script_sandbox::Sandbox) -> NestedJsGuard {
    // 生命周期擦除：指针仅在 set→clear 同线程作用域内解引用（见 nested_invoke_import
    // 文档）；guard 存活期即作用域边界。
    let ptr: *mut (dyn zero_script_sandbox::Sandbox + 'static) =
        unsafe { std::mem::transmute::<*mut dyn zero_script_sandbox::Sandbox, _>(sandbox) };
    NESTED_JS_SANDBOX.with(|cell| *cell.borrow_mut() = Some(ptr));
    NestedJsGuard
}

/// 结束排空作用域（RAII 或显式调用；指针立即失效）。
fn clear_nested_js_sandbox() {
    NESTED_JS_SANDBOX.with(|cell| *cell.borrow_mut() = None);
}

/// HostFn 调用侧：同步嵌套执行 JS import 回调，返回 `_invokeImport` 的 JSON 线格式
/// （`{v: ...}` / `{e: msg}`）。作用域未置入（返回 None）或执行失败时返回 None。
///
/// SAFETY: 解引用 [`set_nested_js_sandbox`] 置入的裸指针——指针在 set→clear 严格
/// 同线程作用域内有效，期间宿主不重新借用 `js_sandbox` 字段（WebView 单线程执行模型）。
fn nested_invoke_import(import_id: u64, args_json_escaped: &str) -> Option<String> {
    // _invokeImport 自身返回 JSON 字符串（execute 对字符串结果按 to_string 透传，
    // 不再包一层 JSON.stringify——双重编码曾致响应解析为 JSON String、["v"] 取 Null）
    let script = format!("WebAssembly._invokeImport({import_id}, '{args_json_escaped}')");
    NESTED_JS_SANDBOX.with(|cell| {
        let ptr = cell.borrow().as_ref().copied()?;
        // SAFETY: 见函数文档——作用域内指针有效且无其他别名借用
        let sandbox = unsafe { &mut *ptr };
        sandbox.execute(&script).ok().map(|result| result.value)
    })
}

/// `WasmValue` → JSON 线格式（wasm→JS 参数方向；i64 走十进制字符串——JSON 无 BigInt；
/// 非有限浮点走字符串字面量——JSON 无 NaN/Infinity）。
fn wasm_value_to_wire_json(v: &zero_wasm_sandbox::WasmValue) -> serde_json::Value {
    match v {
        zero_wasm_sandbox::WasmValue::I32(x) => serde_json::Value::Number((*x).into()),
        zero_wasm_sandbox::WasmValue::I64(x) => serde_json::Value::String(x.to_string()),
        zero_wasm_sandbox::WasmValue::F32(x) => match serde_json::Number::from_f64(*x as f64) {
            Some(n) => serde_json::Value::Number(n),
            // JSON 无 NaN/Infinity——回落 JS 字面量同名字符串（"NaN"/"Infinity"）
            None => serde_json::Value::String(format_js_float(*x as f64)),
        },
        zero_wasm_sandbox::WasmValue::F64(x) => match serde_json::Number::from_f64(*x) {
            Some(n) => serde_json::Value::Number(n),
            None => serde_json::Value::String(format_js_float(*x)),
        },
    }
}

/// JS→wasm 结果严格解编（按声明类型；类型不符 → Err，wasm 侧表现为 trap——
/// FR-001 签名不匹配场景）。注意：JS 侧 NaN 经 JSON.stringify 变 null → 此处报
/// 非有限结果错误（v1 边界，spec 允许 NaN 语义后续协议扩展再接）。
fn strict_wire_result(
    w: &serde_json::Value,
    ty: zero_wasm_sandbox::WasmValueType,
) -> Result<zero_wasm_sandbox::WasmValue, zero_wasm_sandbox::WasmError> {
    use zero_wasm_sandbox::{WasmError, WasmValue, WasmValueType};
    let mismatch = || {
        WasmError::CallError(format!(
            "import result type mismatch: expected {ty:?}, got {w}, wire={w:?}"
        ))
    };
    Ok(match ty {
        WasmValueType::I32 => w.as_i64().map(|x| WasmValue::I32(x as i32)).ok_or_else(mismatch)?,
        WasmValueType::I64 => w
            .as_str()
            .and_then(|s| s.parse::<i64>().ok())
            .map(WasmValue::I64)
            .ok_or_else(mismatch)?,
        WasmValueType::F32 => w.as_f64().map(|x| WasmValue::F32(x as f32)).ok_or_else(mismatch)?,
        WasmValueType::F64 => w.as_f64().map(WasmValue::F64).ok_or_else(mismatch)?,
    })
}

/// 把 `WasmValue` 序列化为注入脚本中的 JS 字面量。
fn js_result_literal(v: &zero_wasm_sandbox::WasmValue) -> String {
    match v {
        zero_wasm_sandbox::WasmValue::I32(x) => format!("{x}"),
        zero_wasm_sandbox::WasmValue::I64(x) => format!("{x}n"),
        zero_wasm_sandbox::WasmValue::F32(x) => format_js_float(*x as f64),
        zero_wasm_sandbox::WasmValue::F64(x) => format_js_float(*x),
    }
}

/// f64 → JS 数字字面量（NaN/±Infinity 用 JS 同名字面量，Rust Display 的 `inf` 非法）。
fn format_js_float(x: f64) -> String {
    if x.is_nan() {
        "NaN".to_string()
    } else if x.is_infinite() {
        if x > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    } else {
        format!("{x}")
    }
}

// R3334：native_dom=true 的 WebView Drop 时清空 engine dom_bindings 的线程局部状态。
//
// V8 Isolate 随 WebView 销毁，但线程局部（gc.rs：DOM 源 / ObjectTemplate 缓存 / 对象身份映射）
// 仍持指向**已销毁 Isolate** 的 `v8::Global`/`v8::Weak` Handle；同线程建第二个 native WebView 时
// getter 经线程局部读到旧 Handle → `v8::handle.rs "Handle hosted by disposed Isolate"` panic
//（R3332 实测定位；多标签生产 = 多 WebView 同进程）。Drop 时 reset 使下一
// WebView 干净启动。（js-dom M5 收尾：native 为唯一生产路径，无条件 reset。）
#[cfg(feature = "v8")]
impl Drop for WebView {
    fn drop(&mut self) {
        zero_engine::dom_bindings::reset_native_state();
        // js-dom R84：v8+quickjs 组合态时 QuickJS reset 并入此处（独立 quickjs Drop
        // impl 会重复定义）。
        #[cfg(feature = "quickjs")]
        zero_engine::quickjs_dom_bindings::reset_quickjs_state();
    }
}

// js-dom goal M6 S0q：QuickJS 版 Drop reset（镜像 V8 侧 R3334 语义）。QuickJS Runtime 随
// WebView 销毁，但 quickjs_dom_bindings 的线程局部（DOM 源 / Persistent 对象身份缓存）仍持
// 指向**已销毁 Runtime** 的 Persistent 值；同线程建第二个 native WebView 时 restore 读旧值
// → UnrelatedRuntime/悬垂。Drop 时清空使下一 WebView 干净启动。（M7 收尾：无条件 reset。）
// js-dom R84：v8+quickjs 组合态 Drop 重复实现（E0119）——并入 v8 版 Drop（两 reset 都调，
// feature 各自 gate），quickjs-only 构建保留独立 Drop。
#[cfg(all(feature = "quickjs", not(feature = "v8")))]
impl Drop for WebView {
    fn drop(&mut self) {
        zero_engine::quickjs_dom_bindings::reset_quickjs_state();
    }
}

// slice34（RP-3 修复面钉债收口，slice33 testeff 评审 S-2）：`evict_removed_identities`
// 全臂单测——evict 为纯 map 逻辑（双表 + recorded 列表 + batch_handles 入参），此前
// 零断言（本文件无测试模块）。守卫语义见方法文档（slice33 缺陷轮 S-2 同批等值守卫 +
// RemoveHandle 臂既有等值守卫）。webview.rs 内联模块（非 src/tests/ 目录）：evict 与
// 双表字段均私有，子模块方可触达，不改产品可见性。
#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(feature = "quickjs", not(feature = "v8")))]
    #[test]
    fn quickjs_document_refresh_preserves_trusted_event_dispatch() {
        let mut webview = WebView::new(WebViewConfig::default());
        webview.load_html("<iframe id='frame'></iframe>", None);
        webview
            .execute_script(
                "globalThis.initialEventConstructor = Event;
                 globalThis.iframeLoadTrusted = false;
                 document.getElementById('frame').addEventListener('load', (event) => {
                     globalThis.iframeLoadTrusted = event.isTrusted;
                 }, { once: true });",
            )
            .unwrap();
        let result = webview
            .execute_script(
                "document.getElementById('frame').dispatchEvent(__zwMakeTrustedEvent('load'));
                 JSON.stringify([Event === globalThis.initialEventConstructor, globalThis.iframeLoadTrusted]);",
            )
            .unwrap();
        assert_eq!(result, "[true,true]");
    }

    /// s260 伴随钉（签名变更同伴，红态证据承 renderer/tab collect 钉）：apply_import_map
    /// 三态——映射命中按 base 绝对化、未命中 passthrough、Blocked → None（两个调用点
    /// let-else 落空契约：shim `__zw_compile_module` 与 native resolver 均返空串 →
    /// v8_runtime TypeError reject 面；规范：null 条目按解析失败终止，不得回退父 join）。
    #[test]
    fn apply_import_map_trinity_s260() {
        let base = url::Url::parse("https://x.test/page.html").unwrap();
        let map = Some(
            zero_script_sandbox::ImportMap::parse(
                r#"{"imports":{"react":"https://assets.test/react.js","blocked":null}}"#,
                &base,
            )
            .unwrap(),
        );
        assert_eq!(
            apply_import_map(&map, "https://x.test/page.html", "react").as_deref(),
            Some("https://assets.test/react.js"),
            "映射命中 → 映射 URL"
        );
        assert_eq!(
            apply_import_map(&map, "https://x.test/page.html", "./dep.js").as_deref(),
            Some("./dep.js"),
            "未命中 → 原样 passthrough（fetch 侧按 referrer join，本函数只改写映射命中）"
        );
        assert_eq!(
            apply_import_map(&map, "https://x.test/page.html", "blocked"),
            None,
            "Blocked（null 条目）→ None，调用点终止不回退"
        );
    }

    /// C4 钉测：内联 `<svg>` 的栅格像素必须经 webview 暂存暴露给发布侧。
    ///
    /// 回归背景：engine `RenderResult.canvas_images`（paint_svg_element 产
    /// ImagePrimitive + canvas_images 两段式）此前在 webview 边界被丢弃，
    /// multi-process 发布链无像素 → 渲染侧 ImageCache MISS → 内联 SVG 全画空白
    /// （bing logo/搜索图标不可见根因）。契约：load_html 后 pending 非空、key 与
    /// 图元 image_key 同域、首帧 changed=true；暂存**不 drain**（compositor 断线
    /// 回退的 RequestFrame 清 sent_keys 全量重发布依赖完整暂存）；同源重渲染
    /// changed 翻转为 false（发布侧 sent-once 去重对不变内容成立）。
    #[test]
    fn c4_inline_svg_canvas_images_staged_for_publish() {
        let mut wv = wv();
        let html = r#"<html><body style="margin:0"><svg viewBox="0 0 20 20" style="width:48px;height:48px;display:block"><rect width="20" height="20" fill="red"/></svg></body></html>"#;
        let render = wv.load_html(html, Some(""));
        // 图元侧：svg 产 1 个 ImagePrimitive
        assert_eq!(render.primitives.images.len(), 1, "内联 svg 应产 1 个 ImagePrimitive");
        let prim_key = render.primitives.images[0].image_key.0;
        // 像素侧：暂存非空、同 key、首帧 changed
        {
            let staged = wv.pending_canvas_images();
            assert!(
                !staged.is_empty(),
                "canvas_images 必须经 webview 暂存暴露（修复前为空 = 渲染侧全空白）"
            );
            let (_, w, h, rgba, changed) = staged
                .iter()
                .find(|(k, _, _, _, _)| *k == prim_key)
                .expect("暂存应含图元同 key 的像素条目");
            assert!(*w > 0 && *h > 0 && rgba.len() == (*w as usize) * (*h as usize) * 4);
            assert!(changed, "首帧应为 changed（发布侧必发）");
        }
        // 不 drain：借用后暂存仍在（RequestFrame 重发布语义依赖）
        assert!(!wv.pending_canvas_images().is_empty(), "暂存不得被借用清空");
        // 同源重渲染：同 key 再暂存，changed 翻转为 false（稳态去重依据）
        wv.load_html(html, Some(""));
        let staged = wv.pending_canvas_images();
        let entry = staged
            .iter()
            .find(|(k, _, _, _, _)| *k == prim_key)
            .expect("重渲染后暂存仍应含同 key 条目");
        assert!(
            !entry.4,
            "同 key 同像素重渲染应标记 changed=false（否则 sent-once 去重失效，每帧重发）"
        );
    }

    fn wv() -> WebView {
        WebView::new(WebViewConfig::default())
    }

    fn seed(wv: &WebView, sel_map: &[(&str, &str)], fwd: &[(&str, &str)]) {
        wv.selector_handle_map
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend(sel_map.iter().map(|(s, h)| (s.to_string(), h.to_string())));
        wv.handle_selector_forward
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend(fwd.iter().map(|(h, s)| (h.to_string(), s.to_string())));
    }

    // 刀72 回归（2026-11-28）：StyleFlushBarrier（gCS 强制样式更新，css-transitions
    // §starting-of-transitions）分段 apply 的 before-change 基线按「节点最早出现界
    // 快照」折叠——同一 drain 批两个元素各有 gCS 边界时（WPT
    // dom/events/EventListener-invoke-legacy 形），取尾界快照会让先变更元素的
    // old==new、过渡永不启动（测试挂死＝页级 Timeout）。断言 a、b 各自 Run 与 End
    // 齐备（修复前 Run 仅 1）。
    // https://drafts.csswg.org/css-transitions-1/#starting-of-transitions
    #[test]
    fn test_style_flush_barrier_multi_boundary_per_node_baseline() {
        let mut wv = wv();
        wv.load_html("<html><body><div id=a></div><div id=b></div></body></html>", Some(""));
        // 一轮脚本内 a、b 各自 gCS→变色→挂 transition（两道 barrier 同批入队）
        wv.execute_script(
            "var a=document.getElementById('a');var b=document.getElementById('b');\
             getComputedStyle(a).color;a.style.color='rgb(0,128,0)';a.style.transition='color 30ms';\
             getComputedStyle(b).color;b.style.color='rgb(0,128,0)';b.style.transition='color 30ms';",
        )
        .expect("脚本执行");
        assert!(wv.pump_animation_clock(10.0), "首轮泵应推进");
        let ev1 = wv.take_pending_transition_events();
        let runs = ev1
            .iter()
            .filter(|e| e.kind == zero_engine::TransitionEventKind::Run && e.property == "color")
            .count();
        assert_eq!(runs, 2, "a、b 各启动一个 color 过渡（Run×2）：{:?}", ev1);
        assert!(wv.pump_animation_clock(10.2), "次轮泵应推进");
        let ev2 = wv.take_pending_transition_events();
        let ends = ev2
            .iter()
            .filter(|e| e.kind == zero_engine::TransitionEventKind::End && e.property == "color")
            .count();
        assert_eq!(ends, 2, "a、b 各完成一个 color 过渡（End×2）：{:?}", ev2);
    }

    // T13 S5：CanvasRegistry 换代清走 URL 同一性门——真异址导航清空注册表
    //（`canvas_gen_clear`）；同 URL 重入（same_navigation 误判窗/同址 reload）
    // 跳过不清（活 canvas 像素是页面可寻址状态，误清即丢；旧文档上下文延至
    // 下一异址导航回收，见 `canvas_cleared_url` 字段文档）。探针读取面
    // `mem_probe_cache_lens` 同步反映注册表长度。
    #[test]
    fn prepare_document_state_clears_canvas_registry_cross_url_only_t13() {
        let mut wv = wv();
        let seed_ctx = |wv: &WebView| {
            let mut reg = wv.canvas_registry.lock().unwrap_or_else(|e| e.into_inner());
            zero_engine::canvas_context_op(
                &mut reg,
                "0",
                "getContext2d",
                &["8".to_string(), "8".to_string(), String::new(), String::new()],
            );
        };
        seed_ctx(&wv);
        assert_eq!(wv.mem_probe_cache_lens(), (0, 1), "前置：canvas 上下文就位");

        // 首次异址导航：清空注册表。
        wv.prepare_document_state("http://t13.test/doc1");
        assert_eq!(
            wv.mem_probe_cache_lens().1,
            0,
            "异址导航清 canvas 上下文（旧文档死句柄不得跨文档存活）"
        );

        // 同 URL 重入（same_navigation 误判窗）：注册表不清。
        seed_ctx(&wv);
        wv.prepare_document_state("http://t13.test/doc1");
        assert_eq!(
            wv.mem_probe_cache_lens().1,
            1,
            "同 URL 重入跳过清理（误判窗不清活文档 canvas）"
        );

        // 再次异址导航：重新清理。
        wv.prepare_document_state("http://t13.test/doc2");
        assert_eq!(wv.mem_probe_cache_lens().1, 0, "异址导航再次清 canvas 上下文");
    }

    // Remove 臂（非同批）：stale 绑定照删（同位重建残影通道关闭的本体语义）；
    // fwd（handle→sel）保留——Remove 臂只清 sel→handle 反查账，JS 已持旧 proxy
    // 读回落（R3029 removedNodes 语义）不受影响。
    #[test]
    fn evict_remove_selector_clears_stale_binding_out_of_batch_s34() {
        let mut wv = wv();
        seed(&wv, &[("div.g", "h1")], &[("h1", "div.g")]);
        wv.evict_removed_identities(
            &[DomMutation::Remove {
                selector: "div.g".to_string(),
            }],
            &HashMap::new(),
        );
        assert!(
            !wv.selector_handle_map
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key("div.g"),
            "非同批 Remove：sel→handle 残账必须清除"
        );
        assert!(
            wv.handle_selector_forward
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key("h1"),
            "Remove 臂不清 fwd（JS 已持旧 proxy 读回落保留）"
        );
    }

    // slice33 缺陷轮 S-2 守卫：同批「Remove{S} + 同位重建注册 S→H2」（merge 先行，
    // batch_handles 即本次 apply 重建账）下新绑定存活。守卫删行（回退无条件删）本断言红
    // ——误杀新注册且双表不对称（fwd 仍留 H2→S）。
    #[test]
    fn evict_remove_selector_same_batch_rebuild_keeps_new_binding_s34() {
        let mut wv = wv();
        seed(&wv, &[("div.g", "h2")], &[("h2", "div.g")]);
        let mut batch = HashMap::new();
        batch.insert("h2".to_string(), "div.g".to_string());
        wv.evict_removed_identities(
            &[DomMutation::Remove {
                selector: "div.g".to_string(),
            }],
            &batch,
        );
        assert_eq!(
            wv.selector_handle_map
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get("div.g")
                .map(String::as_str),
            Some("h2"),
            "同批等值重建：新绑定存活（守卫跳过删除）"
        );
    }

    // 守卫异值面：当前绑定的 handle 不在本批重建账（batch 只含他 selector 的重建）
    // → 照删；他 selector 的同批绑定不受扰动。
    #[test]
    fn evict_remove_selector_clears_binding_absent_from_batch_s34() {
        let mut wv = wv();
        seed(
            &wv,
            &[("div.g", "h_old"), ("p.q", "h9")],
            &[("h_old", "div.g"), ("h9", "p.q")],
        );
        let mut batch = HashMap::new();
        batch.insert("h9".to_string(), "p.q".to_string());
        wv.evict_removed_identities(
            &[DomMutation::Remove {
                selector: "div.g".to_string(),
            }],
            &batch,
        );
        assert!(
            !wv.selector_handle_map
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key("div.g"),
            "当前绑定不在 batch 重建账：残账照删"
        );
        assert_eq!(
            wv.selector_handle_map
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get("p.q")
                .map(String::as_str),
            Some("h9"),
            "他 selector 的同批重建绑定不受扰动"
        );
    }

    // RemoveHandle 臂：fwd + sel_map 成对清除（handle 的 selector 绑定整体失效）。
    #[test]
    fn evict_remove_handle_clears_pair_s34() {
        let mut wv = wv();
        seed(&wv, &[("div.g", "h1")], &[("h1", "div.g")]);
        wv.evict_removed_identities(
            &[DomMutation::RemoveHandle {
                handle: "h1".to_string(),
            }],
            &HashMap::new(),
        );
        assert!(
            !wv.handle_selector_forward
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key("h1"),
            "RemoveHandle：fwd 条目清除"
        );
        assert!(
            !wv.selector_handle_map
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key("div.g"),
            "RemoveHandle：sel_map 成对清除"
        );
    }

    // RemoveHandle 臂等值守卫：sel_map 已重绑新 handle（h2）时，旧 handle（h1）的
    // 移除只清自己的 fwd 条目，不误删新绑定（`sel_map[sel] == handle` 才删）。
    #[test]
    fn evict_remove_handle_keeps_rebound_selector_s34() {
        let mut wv = wv();
        seed(&wv, &[("div.g", "h2")], &[("h1", "div.g")]);
        wv.evict_removed_identities(
            &[DomMutation::RemoveHandle {
                handle: "h1".to_string(),
            }],
            &HashMap::new(),
        );
        assert!(
            !wv.handle_selector_forward
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key("h1"),
            "旧 handle fwd 条目清除"
        );
        assert_eq!(
            wv.selector_handle_map
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get("div.g")
                .map(String::as_str),
            Some("h2"),
            "sel_map 已重绑新 handle：不被旧 handle 移除误杀（等值守卫）"
        );
    }

    #[test]
    fn live_document_title_reads_the_mutated_dom() {
        let mut wv = wv();
        wv.load_html("<!doctype html><title>Initial</title><p>Page</p>", None);
        assert_eq!(wv.live_document_title().as_deref(), Some("Initial"));

        wv.apply_dom_mutations_and_render(&[DomMutation::SetText {
            selector: "title".into(),
            text: "Updated".into(),
        }])
        .unwrap();
        assert_eq!(wv.live_document_title().as_deref(), Some("Updated"));
    }

    // slice35（slice34 testeff I-1 二阶盲区收口·调用点面）：apply_dom_mutations_and_render
    // 路径的 evict 调用点行为钉。slice34 的 5 根钉全在函数体级（直呼 evict），任一 apply
    // 路径的调用点被重构删行则残影通道重开而函数体钉全绿。本钉走真实 apply 路径（浏览器
    // Tab JS worker 生产入口）：预置 stale 绑定 → Remove 变异 apply → 断言绑定清除。
    #[test]
    fn apply_dom_mutations_and_render_evicts_removed_identities_s35() {
        let mut wv = wv();
        wv.load_html("<html><body><p class='s35a'>t</p></body></html>", None);
        seed(&wv, &[("p.s35a", "h_stale")], &[("h_stale", "p.s35a")]);
        let applied = wv.apply_dom_mutations_and_render(&[DomMutation::Remove {
            selector: "p.s35a".to_string(),
        }]);
        assert!(applied.is_ok(), "Remove 变异 apply 成功：{applied:?}");
        assert!(
            !wv.selector_handle_map
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key("p.s35a"),
            "apply_dom_mutations_and_render 路径 Remove 后 sel→handle 残账必须清除——本路径 evict 调用点删行时残影通道重开"
        );
    }

    // slice37（mm-regression 根修）：prepare_document_state 文档换代清
    // persistent_handle_nodes。预算渲染路径（AsyncPageLoad → advance_budgeted_render，
    // renderer 生产导航的渲染入口）不像 render_html 那样 slotmap 换代清零——旧文档
    // handle→NodeId 残留，下一文档首个 apply 预植旧 handle 并经 handle_selectors 返出，
    // re-pollute worker/webview 反查表（slice37 diag 实证：同 URL 重导航逐迭代累积
    // __n0..__n10，__zw_handle_for_selector 值扫描命中任意一个 → gEBI 包装绑死旧
    // identity、mm 判定 div 读成空 proxy）。本钉走真实生产序列（prepare → 预算渲染 →
    // apply）。红条件（第二轮审查 F-A 订正，两清零点分工）：仅删预算 Done 步清零
    // （B 线，pipeline_budget）→ 第二代段 `!hs3.contains_key("h2")` 红；仅删本处
    // （A 线）→ B 线已先行清 pn，测试保持绿——A 线定位双保险（当前被 B 线遮蔽，
    // 价值在 F2 挂账的 script-during-load 未来窗口）；两处全删 → 首段
    // `!hs2.contains_key("h1")` 方红。
    #[test]
    fn prepare_document_state_clears_persistent_handle_nodes_s37() {
        let mut wv = wv();
        // doc1：createElement + appendChild apply——persistent_handle_nodes 回填 h1
        //（结构性 apply 的 rescue/backfill 语义）。
        wv.load_html("<html><body></body></html>", None);
        let (_, _, hs1) = wv
            .apply_dom_mutations_and_render(&[
                DomMutation::CreateElement {
                    handle: "h1".to_string(),
                    tag: "div".to_string(),
                },
                DomMutation::AppendChild {
                    parent_selector: "body".to_string(),
                    child_handle: "h1".to_string(),
                },
            ])
            .expect("doc1 apply 成功");
        assert!(hs1.contains_key("h1"), "doc1 apply 产出 h1→selector 绑定");

        // doc2：导航边界（被测清零点）+ 预算渲染路径（同 AsyncPageLoad::advance_render，
        // 不经过 render_html 的 R100 清零）。
        wv.prepare_document_state("http://s37.test/doc2");
        let mut session = BudgetedRenderSession::new("<html><body></body></html>", "");
        loop {
            match wv.advance_budget_session(&mut session, 10_000.0) {
                BudgetAdvance::Complete => break,
                BudgetAdvance::InProgress => continue,
            }
        }
        let result = session.take_result().expect("预算渲染产出结果");
        wv.apply_render_result(result, "http://s37.test/doc2", true);

        // doc2 首个 apply：handle_selectors 只含本批 h2——清零删行时 h1 经预植返出，
        // 本断言红（regression pin）。
        let (_, _, hs2) = wv
            .apply_dom_mutations_and_render(&[
                DomMutation::CreateElement {
                    handle: "h2".to_string(),
                    tag: "div".to_string(),
                },
                DomMutation::AppendChild {
                    parent_selector: "body".to_string(),
                    child_handle: "h2".to_string(),
                },
            ])
            .expect("doc2 apply 成功");
        assert!(
            !hs2.contains_key("h1"),
            "文档换代后 handle_selectors 不得夹带上一文档 handle（persistent_handle_nodes 未清）"
        );
        assert!(hs2.contains_key("h2"), "doc2 apply 产出 h2→selector 绑定");

        // F1 钉（PR #93 审查）：同文档内的预算换代（子资源到达重绘——AsyncPageLoad
        // 反复走 advance_budgeted_render Done 步换 cached_doc，不经 prepare_document_state）
        // 同样必须清 persistent_handle_nodes。本段刻意不调 prepare_document_state：
        // 清零删行时 doc2 apply 回填的 h2 经预植返出，下方断言红。
        let mut session2 = BudgetedRenderSession::new("<html><body></body></html>", "");
        loop {
            match wv.advance_budget_session(&mut session2, 10_000.0) {
                BudgetAdvance::Complete => break,
                BudgetAdvance::InProgress => continue,
            }
        }
        let result2 = session2.take_result().expect("二代预算渲染产出结果");
        wv.apply_render_result(result2, "http://s37.test/doc2", true);
        let (_, _, hs3) = wv
            .apply_dom_mutations_and_render(&[
                DomMutation::CreateElement {
                    handle: "h3".to_string(),
                    tag: "div".to_string(),
                },
                DomMutation::AppendChild {
                    parent_selector: "body".to_string(),
                    child_handle: "h3".to_string(),
                },
            ])
            .expect("gen3 apply 成功");
        assert!(
            !hs3.contains_key("h2"),
            "预算换代后 handle_selectors 不得夹带上一代 handle（advance_budgeted_render 换代未清 persistent_handle_nodes）"
        );
        assert!(!hs3.contains_key("h1"), "更早文档 handle 亦不得复现");
        assert!(hs3.contains_key("h3"), "gen3 apply 产出 h3→selector 绑定");
    }

    // slice38（PR #93 同族收口）：预算渲染 Done 步换 cached_doc 时 form live value 表
    // （form_control_values）必须与 handle 表同点同清。表单提交快照/reset（
    // form_control_value_overrides 消费方）、结构性 apply 的 retained 抢救、下一次
    // render_html 的 painter 灌值三条路径都会把旧代键对新代文档解析——slotmap 换代
    // ABA 命中同槽无关节点即 ghost 值落无关 selector（slice37 复核 §5 备案的同型
    // 缺口）。本钉走真实生产序列：load_html → apply SetFormValue（paint-only 臂）→
    // prepare_document_state → 不同结构文档预算渲染（Done 步换代=被测清零点）。
    // 红条件：仅删 Done 步 form 表清零 → doc2 从未置值而 overrides 非空（旧代键
    // 经 ABA 落 doc2 节点 selector）。prepare_document_state 刻意不清 form 表（导航
    // 开始 ≠ 内容换代；导航失败旧文档存活时用户输入必须保留），故本钉不被 A 线遮蔽。
    // https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#concept-fe-value
    #[test]
    fn budget_done_step_clears_form_control_values_cross_document_s38() {
        let mut wv = wv();
        // doc1：load_html（render_html 路径）+ apply SetFormValue（纯当前值，不换代，
        // 值入表键 = doc1 代 NodeId）。
        wv.load_html("<html><body><input id=\"a\"></body></html>", None);
        wv.apply_dom_mutations_and_render(&[DomMutation::SetFormValue {
            selector: "#a".to_string(),
            value: "typed".to_string(),
        }])
        .expect("doc1 表单值 apply 成功");
        assert_eq!(
            wv.form_control_value_overrides().get("#a").map(String::as_str),
            Some("typed"),
            "前置：doc1 live value 已入表"
        );

        // doc2：导航边界（prepare 不清 form 表——按 slice38 设计卡语义判断）+ 不同
        // 结构文档预算渲染（AsyncPageLoad 同入口；Done 步换 cached_doc）。
        wv.prepare_document_state("http://s38.test/doc2");
        let mut session =
            BudgetedRenderSession::new("<html><body><div id=\"x\">pad</div><input id=\"b\"></body></html>", "");
        loop {
            match wv.advance_budget_session(&mut session, 10_000.0) {
                BudgetAdvance::Complete => break,
                BudgetAdvance::InProgress => continue,
            }
        }
        let result = session.take_result().expect("doc2 预算渲染产出结果");
        wv.apply_render_result(result, "http://s38.test/doc2", true);

        // doc2 从未置过表单值：任何非空都是旧代键经换代 ABA 落到 doc2 无关节点。
        let overrides = wv.form_control_value_overrides();
        assert!(
            overrides.is_empty(),
            "文档换代后 live value 覆盖表不得残留上一代 ghost 值（advance_budgeted_render 换代未清 form_control_values）：{overrides:?}"
        );
    }

    // slice38（testeff S1）：prepare_document_state 刻意不清 form live value 表的
    // 守恒钉（负空间）。清零失效点唯一地是内容换代（cached_doc 换代四点：预算
    // Done 步 / render_html 尾 / render_html_animated 尾 / render_html_in_rect）；
    // prepare 只翻标志与清 webview 层缓存、不换 doc——导航开始 ≠ 内容换代，导航
    // 失败旧文档存活时用户输入必须保留。红条件：prepare 经任何可达路径误清 form
    // 表 → 导航后 overrides 变空，断言红（与上一钉构成正/负两半，互不遮蔽）。
    // https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#concept-fe-value
    #[test]
    fn prepare_document_state_keeps_form_control_values_s38() {
        let mut wv = wv();
        wv.load_html("<html><body><input id=\"a\"></body></html>", None);
        wv.apply_dom_mutations_and_render(&[DomMutation::SetFormValue {
            selector: "#a".to_string(),
            value: "typed".to_string(),
        }])
        .expect("doc1 表单值 apply 成功");
        assert_eq!(
            wv.form_control_value_overrides().get("#a").map(String::as_str),
            Some("typed"),
            "前置：doc1 live value 已入表"
        );

        // 导航边界：只翻标志/清缓存，form live value 表必须原样保留。
        wv.prepare_document_state("http://s38.test/nav2");
        assert_eq!(
            wv.form_control_value_overrides().get("#a").map(String::as_str),
            Some("typed"),
            "prepare_document_state 不得清 form live value 表（导航失败旧文档存活时用户输入必须保留）"
        );
    }

    // slice35：apply_pending_shared_mutations 单步路径（tail 纯结构批）的 evict +
    // R379/pa2b 换代通知调用点行为钉。通知是 fire-and-forget execute_script（结果被
    // `let _` 吞），删行后 map 语义不变、无任何函数体钉可抓——本钉以 external_script
    // spy 截获下发脚本断言通知发生；evict 删行以双表状态断言。
    #[test]
    fn flush_shared_mutations_single_step_evicts_and_notifies_s35() {
        let scripts: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let spy = scripts.clone();
        let mut wv = WebView::new(WebViewConfig {
            external_script: Some(std::sync::Arc::new(move |script: &str| {
                spy.lock().unwrap_or_else(|e| e.into_inner()).push(script.to_string());
                Ok(String::new())
            })),
            ..WebViewConfig::default()
        });
        wv.load_html("<html><body><p class='s35b'>t</p></body></html>", None);
        seed(&wv, &[("p.s35b", "h_stale")], &[("h_stale", "p.s35b")]);
        wv.shared_mutations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(DomMutation::Remove {
                selector: "p.s35b".to_string(),
            });
        wv.flush_pending_shared_mutations().expect("单步 tail flush 成功");
        assert!(
            !wv.selector_handle_map
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key("p.s35b"),
            "单步 tail apply 后残账清除（本路径 evict 调用点删行即红）"
        );
        assert!(
            scripts
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .any(|s| s.contains("__zw_apply_generation_bump")),
            "apply 后必须向 shim 下发 __zw_apply_generation_bump 换代通知（通知调用点删行即红）"
        );
    }

    // slice35：两步切分路径（tail 混合结构+样式批 → apply_mutations_subset）的 evict +
    // 换代通知调用点行为钉——动画泵/共享队列混合批的生产路径（R342 两步 apply），
    // 子批 evict 与子批通知各一次，删任一即红。
    #[test]
    fn flush_shared_mutations_two_step_subset_evicts_and_notifies_s35() {
        let scripts: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let spy = scripts.clone();
        let mut wv = WebView::new(WebViewConfig {
            external_script: Some(std::sync::Arc::new(move |script: &str| {
                spy.lock().unwrap_or_else(|e| e.into_inner()).push(script.to_string());
                Ok(String::new())
            })),
            ..WebViewConfig::default()
        });
        wv.load_html("<html><body><p class='s35c'>t</p></body></html>", None);
        seed(&wv, &[("p.s35c", "h_stale")], &[("h_stale", "p.s35c")]);
        wv.shared_mutations.lock().unwrap_or_else(|e| e.into_inner()).extend([
            DomMutation::Remove {
                selector: "p.s35c".to_string(),
            },
            DomMutation::SetStyle {
                selector: "p.s35c".to_string(),
                property: "color".to_string(),
                value: "red".to_string(),
            },
        ]);
        wv.flush_pending_shared_mutations().expect("两步 tail flush 成功");
        assert!(
            !wv.selector_handle_map
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key("p.s35c"),
            "两步切分后结构子批经 apply_mutations_subset 清残账（子批 evict 调用点删行即红）"
        );
        assert!(
            scripts
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .any(|s| s.contains("__zw_apply_generation_bump")),
            "两步切分子批 apply 后同样下发换代通知（子批通知调用点删行即红）"
        );
    }

    // T26 round 2（DF2-F1 回归钉）：单步 flush 尾部换代 bump 的无界重入。换代钩子自身
    // 每次调用排队一条 SetText（非样式），触发批为纯结构（Create+Append）→
    // execute_script 尾部 apply 走单步路径。护栏只在两步路径（apply_mutations_subset）
    // 内部置位时，单步尾部的 bump execute_script 在护栏 false 下嵌套重入 flush：钩子
    // 刚排队的 mutation 被抢先应用 → 再次 bump → 每层整管线 render + execute 递归
    // （mutation-writing setInterval/setTimeout 链还会经每层 drain 各补给一个 pending
    // 回调）直至栈耗尽。钉：单次 execute_script 内换代钩子恰好执行 1 次（队列增量
    // len-cursor==1）、游标恰好推进触发批、钩子排队的 mutation 完整留在队列（既有
    // 生产者语义），随后每次显式 flush 恰好应用 1 条。观察全部走游标/队列长度/html
    // 快照——不直读 applying_mutations 字段（本钉须能在护栏改制前后两种字段形态下
    // 编译运行取红；直读断言在 flush_reentry_guard_clears_on_every_exit_t26df2f2）。
    #[test]
    fn flush_single_step_bump_hook_mutation_stays_queued_t26df2f1() {
        let mut wv = wv();
        wv.load_html(r#"<html><body><main id="probe">base</main></body></html>"#, None);
        wv.execute_script(
            r#"
            globalThis.__zwBumpCount = 0;
            globalThis.__zw_apply_generation_bump = function () {
              globalThis.__zwBumpCount++;
              document.getElementById('probe').textContent = 'gen-' + globalThis.__zwBumpCount;
            };
            "#,
        )
        .expect("换代钩子安装成功");
        let assert_queued_text = |wv: &WebView, expected: &str| {
            let queue = wv.shared_mutations.lock().unwrap_or_else(|e| e.into_inner());
            assert!(
                matches!(
                    &queue[wv.applied_mutations..],
                    [DomMutation::SetText { text, .. } | DomMutation::SetTextOnHandle { text, .. }]
                        if text == expected
                ),
                "预期恰好一条未应用的文本变更 {expected}，队列为 {:?}",
                &queue[wv.applied_mutations..]
            );
        };

        // 纯结构触发批 → 单步路径。护栏缺位时该调用无界重入（实测修复前单次
        // execute 内嵌套重入 ~100 层、游标推进 101，V8 栈限是唯一刹车）。
        wv.execute_script(
            r#"
            (function () {
              document.body.appendChild(document.createElement('div'));
            })();
            "#,
        )
        .expect("单步 flush 必须终止（护栏缺位时此处无界重入）");
        assert!(wv.html_content().contains("<div></div>"), "触发批已应用");
        assert_queued_text(&wv, "gen-1");
        assert!(
            !wv.html_content().contains("gen-1"),
            "钩子 mutation 不得在本次 execute 内被嵌套 apply 抢先落 DOM"
        );

        // 每次显式 flush 恰好应用一条：gen-1 落 DOM，flush 尾部 bump 钩子再排队
        // gen-2 留队（等待下一次 flush）。
        let applied = wv.applied_mutations;
        wv.flush_pending_shared_mutations().expect("显式 flush 成功");
        assert_eq!(wv.applied_mutations, applied + 1, "显式 flush 恰好应用钩子排队的 1 条");
        assert!(wv.html_content().contains("gen-1"), "显式 flush 后钩子 mutation 落 DOM");
        assert_queued_text(&wv, "gen-2");
        wv.flush_pending_shared_mutations().expect("第二次显式 flush 成功");
        assert_eq!(
            wv.applied_mutations,
            applied + 2,
            "第二条钩子 mutation 同样一次 flush 恰好一条"
        );
        assert!(wv.html_content().contains("gen-2"), "每次显式 flush 恰好推进一代");
    }

    // T26 round 2（DF2-F2 守卫生命周期钉）：护栏任何出口都必须复位——空批早退、
    // 批硬错 Err 分支（warn + 推游标 + Ok 返回）、正常 Ok 尾部。unwind 安全由 Drop
    // 守卫保证（panic 展开经 drop 复位；`&mut self` 上 catch_unwind 不可用，该路径
    // 以 Drop 实现兜底，不另设注入断言）。护栏卡死的表现是后续 execute_script 尾部
    // apply 见置位静默跳过——故除直读标志外，末尾以一次真实 execute 尾部 flush 的
    // 游标推进钉活性。
    #[test]
    fn flush_reentry_guard_clears_on_every_exit_t26df2f2() {
        let mut wv = wv();
        wv.load_html("<html><body><p class='g1'>t</p></body></html>", None);
        // 出口 1：空批早退（tail 空早退先于任何 apply 工作）。
        wv.flush_pending_shared_mutations().expect("空批 flush 成功");
        assert!(
            !wv.applying_mutations.load(Ordering::Relaxed),
            "空批早退后护栏必须复位（Drop 出口）"
        );
        // 出口 2：批硬错 Err 分支——悬垂 child handle 触发 apply_dom_mutations_full
        // 的 unknown handle 硬错（P19 不 lenient），flush 吞错推游标返回 Ok，护栏
        // 不得残留。
        wv.shared_mutations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(DomMutation::AppendChildByHandle {
                parent_handle: "__nMissingParent".to_string(),
                child_handle: "__nMissingChild".to_string(),
            });
        wv.flush_pending_shared_mutations()
            .expect("硬错批 flush 仍返回 Ok（批丢弃语义）");
        assert_eq!(
            wv.applied_mutations, 1,
            "硬错批同样推游标（队列整体活性让位单批可恢复性）"
        );
        assert!(
            !wv.applying_mutations.load(Ordering::Relaxed),
            "Err 分支返回后护栏必须复位（Drop 出口）"
        );
        // 活性：护栏若卡死，此处 execute_script 尾部 apply 被静默跳过、游标不再推进。
        wv.execute_script("document.querySelector('p.g1').textContent = 'alive';")
            .unwrap();
        let queued = wv.shared_mutations.lock().unwrap_or_else(|e| e.into_inner()).len();
        assert_eq!(
            wv.applied_mutations, queued,
            "后续 execute 尾部 flush 必须消费全部已入队变更"
        );
        assert!(wv.html_content().contains(">alive</p>"), "后续文本变更必须成功应用");
        assert!(!wv.applying_mutations.load(Ordering::Relaxed));
    }

    // slice35：第 4 应用路径（execute_dom_script，user_actions.rs 子模块）的 evict
    // 调用点存在性钉（源码扫描）。该路径需 JS 沙箱驱动（js_sandbox.execute），行为钉
    // 成本高；include_str! 编译期内嵌产品源码——调用点删行 → 重编译内嵌随之变 → 计数
    // 失配即红。断言出现次数而非行号（行号漂移鲁棒）；`self.` 前缀区分产品调用点与
    // 测试直呼（测试内均为 `wv.` 形）。
    // PR #84 testeff 轮 S-1 加固：注释化删行（`// self.evict_…` 惯用禁用手法）原文
    // 计数不变形——先剔除整行 `//` 注释再计数，注释化与硬删行同判红。
    /// t2-pd2a：文本控件编辑原子路径钉——InsertText/DeleteBackward 必须经
    /// `__zw_text_input`/`__zw_text_delete` 单脚本活状态执行（旧「快照计划→内嵌全值
    /// SetText」三段管线在击键重叠时按陈旧快照整值覆盖，lost-update 丢字）。
    /// 删行/注释化本分支即红。
    #[test]
    fn text_edit_atomic_path_present_t2pd2a() {
        let src = include_str!("webview/user_actions.rs");
        let live = src
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            live.matches("script_text_input(&selector, text)").count(),
            1,
            "Text 臂 InsertText 原子脚本调用点必须存在（t2-pd2a）"
        );
        assert_eq!(
            live.matches("script_text_delete(&selector)").count(),
            1,
            "Text 臂 DeleteBackward 原子脚本调用点必须存在（t2-pd2a）"
        );
    }

    #[test]
    fn execute_dom_script_path_evict_call_site_present_s35() {
        let src = include_str!("webview/user_actions.rs");
        let live = src
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            live.matches("self.evict_removed_identities(").count(),
            1,
            "execute_dom_script 第 4 应用路径的 evict_removed_identities 调用点必须存在（删行/注释化即红）"
        );
    }

    // R379/pa2b（editing-compat D2 簇补账）：第 4 应用路径（apply_dom_script_result /
    // execute_dom_script 尾批）apply+换基座后必须补发 `__zw_apply_generation_bump`
    // 换代通知——漏发则 base 已含 apply 结果而 `_zwApplyGeneration` 未换代，R380/R381
    // 桶级代际门前提破坏，本脚本尾批入桶条目被当同 turn 并入融合视图（CE join 语料
    // 实证 div1 双 span）。与其余 3 条应用路径（s35 两钉 + webview.rs 直 apply）对齐。
    #[test]
    fn execute_dom_script_path_generation_bump_call_site_present_d2() {
        let src = include_str!("webview/user_actions.rs");
        let live = src
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            // 判别子串取独立脚本形态（`();",` 结尾）——s143 的 format! 前拼形态是
            // `();{}",`（`{}` 占位），不混计。当前 3 处 = 0920f3fd8 join 轮扩展后的
            // 三条应用路径（executor 分支 / sandbox 直执分支 / 第 4 应用路径），
            // 每处 apply 后均须配对换代通知，任何一处删行/注释化即红。
            live.matches("globalThis.__zw_apply_generation_bump();\"").count() >= 3,
            "user_actions.rs 三条应用路径 apply 后的 __zw_apply_generation_bump 换代通知调用点必须齐备（删行/注释化即红）"
        );
    }
}

#[cfg(test)]
mod redirect_tests {
    use super::*;
    use crate::{AsyncPageLoad, InProcessFetchHost, PageLoadStage};
    use std::io::{Read, Write};

    /// 起一个极简 HTTP 服务：`/a` 302→`/b`；`/b` 200 HTML。返回监听地址。
    fn redirect_server() -> std::net::SocketAddr {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for _ in 0..4 {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                if req.starts_with("GET /a") {
                    let resp = "HTTP/1.1 302 Found\r\nLocation: /b\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    stream.write_all(resp.as_bytes()).unwrap();
                } else {
                    let body = "<!doctype html><html><head><title>target</title></head><body><p id=p>target-page</p></body></html>";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    stream.write_all(resp.as_bytes()).unwrap();
                }
            }
        });
        address
    }

    /// bing-t3（C1）：302 重定向后文档 URL 状态（current_url / page_url_wire /
    /// LoadEnd 事件）须为最终 URL `/b`，而非请求 URL `/a`。
    #[test]
    fn fetch_url_302_document_url_is_final_target() {
        let address = redirect_server();
        let mut wv = WebView::new(WebViewConfig {
            http_timeout_secs: Some(5),
            ..Default::default()
        });
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
        let sink = std::rc::Rc::clone(&events);
        wv.on_event(move |event: &WebViewEvent| {
            if let WebViewEvent::LoadEnd(u) | WebViewEvent::UrlChanged(u) = event {
                sink.borrow_mut().push(u.clone());
            }
        });

        let result = wv.fetch_url(&format!("http://{address}/a"));
        assert!(result.is_ok(), "重定向导航应成功：{:?}", result.err());

        let final_url = format!("http://{address}/b");
        assert_eq!(
            wv.current_url.as_deref(),
            Some(final_url.as_str()),
            "C1：重定向后 current_url 须为最终 URL（修复前停请求 URL /a）"
        );
        let wire = wv.page_url_wire.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(
            wire.as_str(),
            final_url,
            "C1：page_url_wire（location/子资源 base 数据源）须为最终 URL"
        );
        assert!(
            events.borrow().iter().any(|u| u == &final_url),
            "LoadEnd/UrlChanged 事件须携带最终 URL：{:?}",
            events.borrow()
        );
    }

    /// bing-t3（TV-1，测试有效性首轮）：tab worker 生产路径——AsyncPageLoad::start
    /// + InProcessFetchHost + tick 循环驱动本地 302 文档，断言文档 URL（load.url 与
    /// pipeline document_url）与 webview 状态（current_url）均采纳最终 URL。
    /// 变异 C（禁用 tick 采纳块）/ 捕获槽禁用均应使本钉红。
    #[test]
    fn async_page_load_tick_adopts_redirect_final_url_tv1() {
        let address = redirect_server();
        let mut wv = WebView::new(WebViewConfig {
            http_timeout_secs: Some(5),
            ..Default::default()
        });
        wv.prepare_document_state(&format!("http://{address}/a"));
        let mut load = AsyncPageLoad::start(format!("http://{address}/a"));
        let mut host = InProcessFetchHost::default();

        // tick 至越过多文档阶段（FetchingDocument → FirstPaint），预算上限防挂。
        for _ in 0..500 {
            let changed = load.tick(&mut wv, &mut host, 16.0);
            std::thread::sleep(std::time::Duration::from_millis(10));
            let stage = load.stage();
            if !matches!(stage, PageLoadStage::FetchingDocument) && !changed {
                break;
            }
        }
        let final_url = format!("http://{address}/b");
        assert_eq!(
            wv.current_url.as_deref(),
            Some(final_url.as_str()),
            "TV-1：tick 采纳须同步 webview current_url 到最终 URL"
        );
        assert!(
            !matches!(load.stage(), PageLoadStage::FetchingDocument | PageLoadStage::Failed),
            "文档应完成抓取（302 跟随成功）；实际 stage={:?}",
            load.stage()
        );
    }

    /// s101 回归钉：外链模块静态 import 的收集基 = 模块自身绝对 URL（非页面 URL）。
    /// spec：import 语句相对 requesting module 解析（HostResolveImportedModule
    /// referrer 为模块自身）。语料 nomodule-set-on-external-module-script 实证：
    /// 模块在 resources/ 子目录时 `./dep.js` 被按页面 URL 解析到页目录 → 取回 404 →
    /// 空存根 → 假「Module does not provide an export」编译错（strict 整页 abort，
    /// declared tests: 0）。钉法：dep 仅在模块相对位置可达，模块体执行成功即基正确。
    /// https://tc39.es/ecma262/#sec-hostresolveimportedmodule
    #[test]
    fn external_module_dep_base_is_module_url_s101() {
        let cfg = WebViewConfig {
            script_source_fetcher: Some(std::sync::Arc::new(|parent: &str, spec: &str| {
                if spec.ends_with("entry.js") {
                    return Ok("import X from './dep.js';\nglobalThis.__s101 = X;".to_string());
                }
                let resolved = resolve_document_url(parent, spec);
                if resolved.contains("/resources/dep.js") {
                    Ok("export default 41;".to_string())
                } else {
                    Err(format!("404 at {resolved}"))
                }
            })),
            ..WebViewConfig::default()
        };
        let mut wv = WebView::new(cfg);
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body><script type=\"module\" src=\"./resources/entry.js\"></script></body>",
            None,
        );
        wv.run_page_scripts_strict()
            .expect("模块图收集基正确时编译必须成功（旧版页面基解析 → dep 404 → 编译错 abort）");
        assert_eq!(
            wv.execute_script("String(globalThis.__s101)").unwrap(),
            "41",
            "模块体须执行且 default 导入到位"
        );
    }

    /// s101 回归钉：同 module 异 raw spec 拼写按当前拼写补注册（钻石/自导入）。
    /// 顶层体以 root-absolute 拼写引用 inner，inner 体以 `./` 拼写自引用——两拼写
    /// 解析同一 URL，旧版循环防护命中即跳过注册 → inner 体内按 `./` 拼写 lookup
    /// 落空 → 编译 abort（module/imports.html imports-self-inner 实证）。
    /// https://html.spec.whatwg.org/multipage/webappapis.html#module-map
    #[test]
    fn module_graph_spelling_alias_registers_current_spec_s101() {
        let cfg = WebViewConfig {
            script_source_fetcher: Some(std::sync::Arc::new(|_parent: &str, spec: &str| {
                let path = spec.split_once('?').map_or(spec, |(path, _)| path);
                if path.ends_with("entry.js") {
                    return Ok("import I from '/t/inner.js';\nglobalThis.__alias = I;".to_string());
                }
                let resolved = resolve_document_url("https://wpt.test/a/page.html", path);
                if resolved.ends_with("/t/inner.js") {
                    return Ok("import S from './inner.js';\nexport default 'aliased';".to_string());
                }
                Err(format!("404 at {resolved}"))
            })),
            ..WebViewConfig::default()
        };
        let mut wv = WebView::new(cfg);
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body><script type=\"module\" src=\"./e/entry.js\"></script></body>",
            None,
        );
        wv.run_page_scripts_strict()
            .expect("同 URL 异拼写须按当前拼写补注册（旧版循环命中跳过 → inner 自导入 lookup 落空）");
        assert_eq!(
            wv.execute_script("String(globalThis.__alias)").unwrap(),
            "aliased",
            "inner 体须按 ./ 拼写取到自身导出"
        );
    }

    /// s336 回归钉：内联投递的外链模块以 data-inline 原始 src 恢复解析基。
    /// runner 内联投递（engine 侧 InlineModule + data-inline 语料根相对裸路径）后，
    /// 内联模块默认基 = 页面 URL——resources/ 子目录模块体的动态 import() 兄弟 spec
    /// 解析到页目录 → 宿主取回 404 →「Failed to fetch module」（microtasks/
    /// evaluation-order-3 实证；order-4 TLA await import 同根挂账 s337）。钉法：dep
    /// 仅在模块自身相对位置可达，动态 import 的 helper parent 由 _importMeta.url
    /// （= 本钉恢复的模块 URL）决定——模块体执行成功且 import 兑现即基正确。
    /// https://tc39.es/ecma262/#sec-hostresolveimportedmodule
    #[test]
    fn inlined_module_dep_base_restored_from_data_inline_s336() {
        let cfg = WebViewConfig {
            script_source_fetcher: Some(std::sync::Arc::new(|parent: &str, spec: &str| {
                let path = spec.split_once('?').map_or(spec, |(path, _)| path);
                let resolved = resolve_document_url(parent, path);
                if resolved.ends_with("/resources/dep.js") {
                    Ok("globalThis.__s336Dep = 41;".to_string())
                } else {
                    Err(format!("404 at {resolved}"))
                }
            })),
            ..WebViewConfig::default()
        };
        let mut wv = WebView::new(cfg);
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body><script type=\"module\" data-zw-inlined data-inline=\"a/resources/entry.mjs\">\
             import('./dep.js').then(function () { globalThis.__s336 = String(globalThis.__s336Dep); },\
             function () { globalThis.__s336 = 'rejected'; });</script></body>",
            None,
        );
        wv.run_page_scripts_strict()
            .expect("内联投递模块解析基恢复后动态 import 必须兑现（旧页面基 → dep 404 → rejected）");
        assert_eq!(
            wv.execute_script("String(globalThis.__s336)").unwrap(),
            "41",
            "动态 import 兑现且 dep 体已执行（基 = 模块自身 URL）"
        );
    }

    /// s102 回归钉：module 编译失败错误报告面——spec「run a module script」失败语义：
    /// fetch 成功后的编译/链接失败向 window 报异常（ev.error 为 SyntaxError 实例）且
    /// 元素照常 fire load、页面继续（strict 亦不 abort——旧版整页 abort 以 declared
    /// tests: 0 掩盖页面其余用例）。
    /// https://html.spec.whatwg.org/multipage/webappapis.html#run-a-module-script
    #[test]
    fn module_compile_failure_reports_window_error_and_continues_s102() {
        let mut wv = WebView::new(WebViewConfig::default());
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body>\
             <script>window.addEventListener('error', function (ev) {\
             globalThis.__errCtor = ev.error ? ev.error.constructor.name : 'none'; });</script>\
             <script type=\"module\" onload=\"globalThis.__modLoad = 1\">import X from './nope.js';</script>\
             <script>globalThis.__after = 1;</script>\
             </body>",
            None,
        );
        wv.run_page_scripts_strict()
            .expect("模块编译失败页面须继续（旧版 strict 整页 abort）");
        assert_eq!(
            wv.execute_script("String(globalThis.__after)").unwrap(),
            "1",
            "失败模块之后的 classic 脚本须照常执行"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__errCtor)").unwrap(),
            "SyntaxError",
            "编译失败须向 window 报 SyntaxError 实例（ev.error）"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__modLoad)").unwrap(),
            "1",
            "元素须照常 fire load（fetch 成功后的失败面）"
        );
    }

    /// s102 回归钉：外链模块取回失败 → 元素 error 投递 + 页面继续（旧版仅 warn 静默
    /// 跳过，spec 网络级失败面缺失）。
    /// https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
    #[test]
    fn external_module_fetch_failure_fires_element_error_s102() {
        let cfg = WebViewConfig {
            script_source_fetcher: Some(std::sync::Arc::new(
                |_parent: &str, spec: &str| -> Result<String, String> { Err(format!("404 at {spec}")) },
            )),
            ..WebViewConfig::default()
        };
        let mut wv = WebView::new(cfg);
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body>\
             <script type=\"module\" src=\"./missing.js\" onerror=\"globalThis.__modErr = 1\"></script>\
             <script>globalThis.__after = 1;</script>\
             </body>",
            None,
        );
        wv.run_page_scripts_strict()
            .expect("外链模块取回失败页面须继续（strict 不 abort）");
        assert_eq!(
            wv.execute_script("String(globalThis.__modErr)").unwrap(),
            "1",
            "取回失败须在元素上 fire error（onerror 内容属性可达）"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__after)").unwrap(),
            "1",
            "失败模块之后的 classic 脚本须照常执行"
        );
    }

    /// s103 回归钉：module 依赖取回失败 → 元素 error + 模块体不执行 + 无 window 报告
    /// （spec：网络错误优先于 parse 错误——图内 404 dep 只 fire 元素 error，已取回依赖
    /// 的既有错误不报、入口体与 prelude 依赖预热一并跳过；旧版空存根兜底使模块体照常
    /// 执行、失败面丢失）。
    /// https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
    #[test]
    fn module_dep_fetch_failure_fires_element_error_and_skips_body_s103() {
        let cfg = WebViewConfig {
            script_source_fetcher: Some(std::sync::Arc::new(
                |_parent: &str, spec: &str| -> Result<String, String> {
                    let path = spec.split_once('?').map_or(spec, |(path, _)| path);
                    if path.ends_with("missing-dep.js") {
                        Err(format!("404 at {spec}"))
                    } else {
                        Ok("import './missing-dep.js';\nglobalThis.__bodyRan = 1;".to_string())
                    }
                },
            )),
            ..WebViewConfig::default()
        };
        let mut wv = WebView::new(cfg);
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body>\
             <script>window.addEventListener('error', function () {\
             globalThis.__winErr = (globalThis.__winErr || 0) + 1; });</script>\
             <script type=\"module\" src=\"./entry.js\" onerror=\"globalThis.__modErr = 1\"></script>\
             <script>globalThis.__after = 1;</script>\
             </body>",
            None,
        );
        wv.run_page_scripts_strict()
            .expect("依赖取回失败页面须继续（strict 不 abort）");
        assert_eq!(
            wv.execute_script("String(globalThis.__modErr)").unwrap(),
            "1",
            "依赖取回失败须在入口元素上 fire error（onerror 可达）"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__bodyRan)").unwrap(),
            "undefined",
            "图内取回失败模块体须不执行（旧版空存根兜底照跑）"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__winErr)").unwrap(),
            "undefined",
            "网络级失败不向 window 报告（元素 error 已足）"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__after)").unwrap(),
            "1",
            "失败模块之后的 classic 脚本须照常执行"
        );
    }

    /// s103 回归钉：module 依赖 specifier 解析失败（裸 specifier）→ 向 window 报
    /// TypeError + 元素照常 fire load + 体不执行（WPT module/specifier-error
    /// log.length==1 判据——旧版按相对 URL 取回落空存根、体照跑）。
    /// https://html.spec.whatwg.org/multipage/webappapis.html#resolve-a-module-specifier
    #[test]
    fn module_dep_resolution_failure_reports_typeerror_and_skips_body_s103() {
        let cfg = WebViewConfig {
            script_source_fetcher: Some(std::sync::Arc::new(
                |_parent: &str, _spec: &str| -> Result<String, String> { Ok("export const ok = 1;".to_string()) },
            )),
            ..WebViewConfig::default()
        };
        let mut wv = WebView::new(cfg);
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body>\
             <script>window.addEventListener('error', function (ev) {\
             globalThis.__errCtor = ev.error ? ev.error.constructor.name : 'none'; });</script>\
             <script type=\"module\" onload=\"globalThis.__modLoad = 1\">\
             import 'bare-without-prefix';globalThis.__bodyRan = 1;</script>\
             <script>globalThis.__after = 1;</script>\
             </body>",
            None,
        );
        wv.run_page_scripts_strict()
            .expect("依赖解析失败页面须继续（strict 不 abort）");
        assert_eq!(
            wv.execute_script("String(globalThis.__errCtor)").unwrap(),
            "TypeError",
            "裸 specifier 须向 window 报 TypeError 实例（ev.error）"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__modLoad)").unwrap(),
            "1",
            "解析失败属 fetch 成功后的失败面——元素照常 fire load"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__bodyRan)").unwrap(),
            "undefined",
            "图内解析失败模块体须不执行"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__after)").unwrap(),
            "1",
            "失败模块之后的 classic 脚本须照常执行"
        );
    }

    /// s105 回归钉：import attributes 非法 type 值 → window 报 TypeError 实例 +
    /// 元素照常 fire load + 体不执行（WPT invalid-type-attribute-error 四值判据；
    /// HTML module type map 不注册 "js"/"javascript"，JS 模块以无属性为默认形态）。
    /// https://tc39.es/proposal-import-attributes/
    /// https://html.spec.whatwg.org/multipage/webappapis.html#module-type-map
    #[test]
    fn import_attribute_invalid_type_reports_typeerror_and_skips_body_s105() {
        let mut wv = WebView::new(WebViewConfig::default());
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body>\
             <script>window.addEventListener('error', function (ev) {\
             globalThis.__errCtor = ev.error ? ev.error.constructor.name : 'none'; });</script>\
             <script type=\"module\" onload=\"globalThis.__modLoad = 1\">\
             import './dep.js' with { type: \"js\" }; globalThis.__bodyRan = 1;</script>\
             <script>globalThis.__after = 1;</script>\
             </body>",
            None,
        );
        wv.run_page_scripts_strict()
            .expect("属性校验失败页面须继续（strict 不 abort）");
        assert_eq!(
            wv.execute_script("String(globalThis.__errCtor)").unwrap(),
            "TypeError",
            "非法 type 值须向 window 报 TypeError 实例（ev.error）"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__modLoad)").unwrap(),
            "1",
            "校验失败属 fetch 成功后的失败面——元素照常 fire load"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__bodyRan)").unwrap(),
            "undefined",
            "校验失败模块体须不执行"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__after)").unwrap(),
            "1",
            "失败模块之后的 classic 脚本须照常执行"
        );
    }

    /// s105 回归钉：未知属性键 → SyntaxError 且**先于** specifier 解析错误
    /// （WPT invalid-import-errors-order：`import BAD with { unknown: "foo" }` 判
    /// SyntaxError 而非图收集裸 specifier 的 TypeError；体不执行 + 元素照常 load）。
    /// https://tc39.es/proposal-import-attributes/
    #[test]
    fn import_attribute_unknown_key_precedes_specifier_error_s105() {
        let cfg = WebViewConfig {
            script_source_fetcher: Some(std::sync::Arc::new(
                |_parent: &str, _spec: &str| -> Result<String, String> { Err("no fetch".to_string()) },
            )),
            ..WebViewConfig::default()
        };
        let mut wv = WebView::new(cfg);
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body>\
             <script>window.addEventListener('error', function (ev) {\
             globalThis.__errCtor = ev.error ? ev.error.constructor.name : 'none'; });</script>\
             <script type=\"module\" onload=\"globalThis.__modLoad = 1\">\
             import \"BAD\" with { unknown: \"foo\" }; globalThis.__bodyRan = 1;</script>\
             <script>globalThis.__after = 1;</script>\
             </body>",
            None,
        );
        wv.run_page_scripts_strict()
            .expect("属性校验失败页面须继续（strict 不 abort）");
        assert_eq!(
            wv.execute_script("String(globalThis.__errCtor)").unwrap(),
            "SyntaxError",
            "属性键校验（parse 面）须先于图收集 specifier 解析（TypeError）"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__modLoad)").unwrap(),
            "1",
            "元素照常 fire load（fetch 成功后的失败面）"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__bodyRan)").unwrap(),
            "undefined",
            "校验失败模块体须不执行"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__after)").unwrap(),
            "1",
            "失败模块之后的 classic 脚本须照常执行"
        );
    }

    /// s107 回归钉：`import v from './module.json' with { type: "json" }` → fetcher
    /// 交付 JSON 原文，合成 `export default <字面量>;` 模块源，default 导入经既有
    /// export transform 成立（WPT json-module/module.html `v.test === true` 判据）。
    /// https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script
    #[test]
    fn json_module_default_import_executes_with_synthetic_source_s107() {
        let cfg = WebViewConfig {
            script_source_fetcher: Some(std::sync::Arc::new(
                |_parent: &str, spec: &str| -> Result<String, String> {
                    // k275：JSON 数据意图带 `__zw_mtype=json` 标记穿 fetcher（runner
                    // 侧 mtype intent 臂消费；stub 契约钉标记在场＋路径仍 .json）。
                    assert!(
                        spec.split('?').next().is_some_and(|p| p.ends_with(".json"))
                            && spec.contains("__zw_mtype=json"),
                        "JSON 意图请求须带 k275 标记: {spec}"
                    );
                    Ok("{\"test\": true}".to_string())
                },
            )),
            ..WebViewConfig::default()
        };
        let mut wv = WebView::new(cfg);
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body>\
             <script type=\"module\" onload=\"globalThis.__modLoad = 1\">\
             import v from './module.json' with { type: \"json\" }; globalThis.__v = v.test;</script>\
             <script>globalThis.__after = 1;</script>\
             </body>",
            None,
        );
        wv.run_page_scripts_strict().expect("JSON module 页面须正常执行");
        assert_eq!(
            wv.execute_script("String(globalThis.__v)").unwrap(),
            "true",
            "JSON module default 导入须合成成立（v.test === true）"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__modLoad)").unwrap(),
            "undefined",
            "内联模块成功不 fire 元素 load（load 事件属外链 fetch 完成路径——\
             load-error-events-inline 判据）"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__after)").unwrap(),
            "1",
            "模块之后的 classic 脚本须照常执行"
        );
    }

    /// s107 回归钉：JSON 响应体语法非法 → 网络错误语义（元素 fire error、不 fire
    /// load、体不执行，与取回失败同面——WPT parse-error 族错误事件面）。
    #[test]
    fn json_module_parse_failure_reports_syntax_error_s249() {
        let cfg = WebViewConfig {
            script_source_fetcher: Some(std::sync::Arc::new(
                |_parent: &str, _spec: &str| -> Result<String, String> { Ok("{\"test\": true".to_string()) },
            )),
            ..WebViewConfig::default()
        };
        let mut wv = WebView::new(cfg);
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body>\
             <script>window.addEventListener('error', function (e) {\
               globalThis.__errCtor = e.error && e.error.constructor && e.error.constructor.name; });</script>\
             <script type=\"module\" onload=\"globalThis.__modLoad = 1\"\
             onerror=\"globalThis.__modError = 1\">\
             import v from './module.json' with { type: \"json\" }; globalThis.__bodyRan = 1;</script>\
             <script>globalThis.__after = 1;</script>\
             </body>",
            None,
        );
        // s249：JSON parse 失败改判 spec 语义——取回成功、internalize 失败，synth 体
        // throw SyntaxError（WPT json-module/parse-error 判据）；引擎走 s102 模块
        // 执行期异常面：window 报 SyntaxError + 元素 fire load + 页面继续（strict
        // 不 abort——模块失败非 classic 体抛错，不聚合首错）。
        wv.run_page_scripts_strict()
            .expect("JSON parse 失败页面须继续（strict 不 abort）");
        assert_eq!(
            wv.execute_script("String(globalThis.__errCtor)").unwrap(),
            "SyntaxError",
            "parse 失败向 window 报 SyntaxError（s102 report 面）"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__modError)").unwrap(),
            "undefined",
            "取回成功仅 internalize 失败不属网络错误——元素不 fire error"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__modLoad)").unwrap(),
            "1",
            "parse 失败属执行期异常面——元素照常 fire load（s102 同口径）"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__bodyRan)").unwrap(),
            "undefined",
            "parse 失败依赖 IIFE 抛错，导入方模块体须不执行"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__after)").unwrap(),
            "1",
            "失败模块之后的 classic 脚本须照常执行"
        );
    }

    /// s108 回归钉：strict 下内联 classic 体抛错不中止后续脚本（真浏览器语义：
    /// script 元素相互独立，一个抛错其余照跑——execution-timing 143 的 onload 赋值
    /// script 在抛错的外层 SVG script 之后，整页 abort 使其 onload 断言挂 pending）。
    /// run_page_scripts_strict 仍聚合返回首错（runner declared==0 防假绿短路依据不变）。
    /// https://html.spec.whatwg.org/multipage/webappapis.html#report-the-error
    #[test]
    fn dynamic_css_module_import_yields_stylesheet_s249() {
        let cfg = WebViewConfig {
            script_source_fetcher: Some(std::sync::Arc::new(
                |_parent: &str, spec: &str| -> Result<String, String> {
                    assert!(spec.contains("__zw_mtype=css"), "数据模块标记须随取回: {spec}");
                    Ok("#test { background-color: red; }\n".to_string())
                },
            )),
            ..WebViewConfig::default()
        };
        let mut wv = WebView::new(cfg);
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body>\
             <script type=\"module\">\
             import('./basic.css', { with: { type: 'css' } }).then(function (m) {\
               globalThis.__kind = m.default instanceof CSSStyleSheet ? 'sheet' : ('bad:' + typeof m.default);\
               globalThis.__text = m.default.cssRules[0].cssText;\
             }, function (e) { globalThis.__kind = 'reject:' + e; });</script>\
             </body>",
            None,
        );
        wv.run_page_scripts_strict().expect("页面不 abort");
        assert_eq!(
            wv.execute_script("String(globalThis.__kind)").unwrap(),
            "sheet",
            "动态 import type:css 得 CSSStyleSheet default 导出"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__text)").unwrap(),
            "#test { background-color: red; }",
            "sheet 规则经 shim CSSOM 解析（命名色逐字——T45 撤回 s249 归一：Blink 活体 style/rule cssText 持 named 形，rgb() 形属 getComputedStyle 计算管线；CSSOM §serialize-a-declaration-block）"
        );
    }

    /// s413 回归钉（双相单测——adopted css 槽是进程级全局（R-t2qq D1），并行测试
    /// 线程间互染，拆两 #[test] 必 flake；同进程顺序两相 + 相间清槽）：
    /// 相 A（basic-import 面锚）——声明式 CSS module parse 期 map 注册 + import 命中
    /// map 免 fetch（fetcher 探针空 = 零取回）、初始不入级联黑、`.sheet` 不暴露
    /// undefined、同 specifier first-wins、adopt 应用蓝；
    /// 相 B（fixed 面锚）——kind 固定（fixed-at-parse-time）：type 属性移除后元素不
    /// 复活为普通 style（级联仍黑：parse 期 `data-zw-declmod` 标记随 html 快照跨
    /// mutation re-parse 存活，级联门按标记排除；NodeId 旗标方案在 re-parse 即死，
    /// 标记在 html TEXT 所以存活）；parse 期 map 注册不受属性移除影响——动态
    /// import('m') 仍命中（fetcher 取回即 Err = map miss 快速失败）。
    /// https://github.com/MicrosoftEdge/MSEdgeExplainers/blob/main/ShadowDOM/style-modules.md
    #[test]
    fn declarative_style_module_map_and_kind_fixation_s413() {
        // 相 A：map 注册 + 静态 import 零 fetch + first-wins + adopt 应用。
        zero_engine::js_dom_bridge::set_active_adopted_css("");
        let fetched: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let fetched_c = std::sync::Arc::clone(&fetched);
        let cfg = WebViewConfig {
            script_source_fetcher: Some(std::sync::Arc::new(
                move |_parent: &str, spec: &str| -> Result<String, String> {
                    fetched_c.lock().unwrap().push(spec.to_string());
                    Ok(String::new())
                },
            )),
            ..WebViewConfig::default()
        };
        let mut wv = WebView::new(cfg);
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body>\
             <style type=module specifier=foo>#test {color:blue}</style>\
             <style type=module specifier=foo>#test {color:red}</style>\
             <div id=test>t</div>\
             <script>globalThis.__init = getComputedStyle(document.getElementById('test')).color;</script>\
             <script type=\"module\">\
             import sheet from \"foo\" with { type: \"css\" };\
             globalThis.__text = sheet.cssRules[0].cssText;\
             globalThis.__sheet = String(document.querySelector('style').sheet);\
             document.adoptedStyleSheets = [sheet];\
             globalThis.__after = getComputedStyle(document.getElementById('test')).color;\
             </script>\
             </body>",
            None,
        );
        wv.run_page_scripts_strict().expect("页面不 abort");
        assert!(
            fetched.lock().unwrap().is_empty(),
            "map 命中免 fetch——声明式 specifier 不落取回路径: {:?}",
            fetched.lock().unwrap()
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__init)").unwrap(),
            "rgb(0, 0, 0)",
            "声明式 module style 不入级联——初始色默认黑"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__sheet)").unwrap(),
            "undefined",
            "声明式 module 元素不暴露 .sheet（undefined 非 null）"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__text)").unwrap(),
            "#test { color: blue; }",
            "first-wins——同 specifier 首个元素内容入 map"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__after)").unwrap(),
            "rgb(0, 0, 255)",
            "import 产 sheet 经 adoptedStyleSheets 应用"
        );
        drop(wv);
        // 相 A 收尾清槽：adopted 槽进程级共享，蓝规则文本不跨相泄漏（part56 复位法）。
        zero_engine::js_dom_bridge::set_active_adopted_css("");

        // 相 B：kind 固定 + 动态 import map 命中。fetcher 取回即 map miss（R3091
        // 门：动态 import 机制仅 fetcher 配置时注册，缺省配置 import() 落 V8 默认
        // reject 测不到命中面）。
        let cfg_b = WebViewConfig {
            script_source_fetcher: Some(std::sync::Arc::new(
                |_parent: &str, spec: &str| -> Result<String, String> {
                    Err(format!("s413: map miss——声明式 specifier 不落取回路径: {spec}"))
                },
            )),
            ..WebViewConfig::default()
        };
        let mut wv = WebView::new(cfg_b);
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body>\
             <style type=module specifier=m id=mod>#test {color:red}</style>\
             <div id=test>t</div>\
             <script>globalThis.__init = getComputedStyle(document.getElementById('test')).color;</script>\
             <script type=\"module\">\
             import('m', { with: { type: 'css' } }).then(function (m2) {\
               globalThis.__dyn = m2.default.cssRules[0].cssText;\
             }, function (e) { globalThis.__dyn = 'reject:' + e; });</script>\
             </body>",
            None,
        );
        wv.run_page_scripts_strict().expect("页面不 abort");
        assert_eq!(
            wv.execute_script("String(globalThis.__init)").unwrap(),
            "rgb(0, 0, 0)",
            "声明式 module style 不入级联——初始色默认黑"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__dyn)").unwrap(),
            "#test { color: red; }",
            "动态 import 命中 parse 期 map 免 fetch"
        );
        // type 移除（元素表面转普通 style 形）→ 标记存活 → 级联门仍排除。
        wv.apply_dom_mutations_and_render(&[DomMutation::RemoveAttr {
            selector: "#mod".to_string(),
            name: "type".to_string(),
        }])
        .expect("type 移除 apply 成功");
        assert_eq!(
            wv.execute_script("getComputedStyle(document.getElementById('test')).color")
                .unwrap(),
            "rgb(0, 0, 0)",
            "kind 固定——type 移除后不复活为普通 style（标记跨 re-parse 存活）"
        );
        zero_engine::js_dom_bridge::set_active_adopted_css("");
    }

    /// s268 回归钉：script 元素级 referrerpolicy 穿入静态 import 图（`__zw_lp` 标记
    /// 随取回）+ text 数据模块空体合法（上游 referrer-checker no-referrer 臂裸空
    /// Referer 面——`export default "";` 照常合成，其余类型空体维持取回失败）。
    /// https://w3c.github.io/webappsec-referrer-policy/#referrer-policy-attribute
    #[test]
    fn script_referrerpolicy_graph_marker_and_empty_text_module_s268() {
        let seen: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let seen_c = std::sync::Arc::clone(&seen);
        let cfg = WebViewConfig {
            script_source_fetcher: Some(std::sync::Arc::new(
                move |_parent: &str, spec: &str| -> Result<String, String> {
                    seen_c.lock().unwrap().push(spec.to_string());
                    if spec.contains("__zw_mtype=text") {
                        Ok(String::new())
                    } else {
                        Ok("x".to_string())
                    }
                },
            )),
            ..WebViewConfig::default()
        };
        let mut wv = WebView::new(cfg);
        wv.prepare_document_state("http://wpt.test:8000/h/s/referrer-policies.sub.html");
        wv.load_html(
            "<!doctype html><body>\
             <script type=\"module\" referrerpolicy=\"no-referrer\">\
             import t from \"./checker.py?name=n\" with { type: \"text\" };\
             globalThis.__t = t;</script>\
             </body>",
            None,
        );
        wv.run_page_scripts_strict().expect("空体 text 模块页面须正常执行");
        let specs = seen.lock().unwrap().join("|");
        assert!(
            specs.contains("__zw_lp=no-referrer"),
            "元素级 referrerpolicy 须随图取回穿参: {specs}"
        );
        assert!(specs.contains("__zw_mtype=text"), "数据模块类型标记须随取回: {specs}");
        assert_eq!(
            wv.execute_script("String(globalThis.__t)").unwrap(),
            "",
            "text 数据模块空体 default 导出 = 空串"
        );
    }

    #[test]
    fn strict_classic_throw_continues_remaining_scripts_s108() {
        let mut wv = WebView::new(WebViewConfig::default());
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body>\
             <script>globalThis.__before = 1;</script>\
             <script>var x = ();</script>\
             <script>globalThis.__after = 1;</script>\
             </body>",
            None,
        );
        let result = wv.run_page_scripts_strict();
        assert!(result.is_err(), "strict 须聚合返回首错: {result:?}");
        assert_eq!(
            wv.execute_script("String(globalThis.__before)").unwrap(),
            "1",
            "抛错之前的脚本照常"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__after)").unwrap(),
            "1",
            "抛错之后的 classic 脚本须照常执行（不整页 abort）"
        );
    }

    /// s107 回归钉（SRI）：外链模块 integrity 属性摘要命中 → 正常执行 + fire load
    ///（WPT json-module/integrity.html matches 臂「allow it to execute」判据）。
    /// https://w3c.github.io/webappsec-subresource-integrity/#verify-integrity-metadata-algorithm
    #[test]
    fn external_module_integrity_match_executes_s107() {
        use sha2::Digest;
        let source = "export const ok = 1; globalThis.__bodyRan = 1;";
        let digest = base64_encode(&sha2::Sha384::digest(source.as_bytes()));
        let cfg = WebViewConfig {
            script_source_fetcher: Some(std::sync::Arc::new(
                move |_parent: &str, _spec: &str| -> Result<String, String> { Ok(source.to_string()) },
            )),
            ..WebViewConfig::default()
        };
        let mut wv = WebView::new(cfg);
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            &format!(
                "<!doctype html><body>\
                 <script type=\"module\" src=\"./mod.js\" integrity=\"sha384-{digest}\"\
                 onload=\"globalThis.__modLoad = 1\" onerror=\"globalThis.__modError = 1\"></script>\
                 <script>globalThis.__after = 1;</script>\
                 </body>"
            ),
            None,
        );
        wv.run_page_scripts_strict().expect("integrity 命中页面须正常执行");
        assert_eq!(
            wv.execute_script("String(globalThis.__bodyRan)").unwrap(),
            "1",
            "integrity 命中外链模块体须执行"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__modLoad)").unwrap(),
            "1",
            "integrity 命中须 fire 元素 load"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__modError)").unwrap(),
            "undefined",
            "integrity 命中不 fire 元素 error"
        );
    }

    /// s107 回归钉（SRI）：integrity 摘要不匹配 → 网络错误语义（元素 fire error、
    /// 不 fire load、体不执行，与取回失败同面——WPT integrity.html mismatches 臂
    /// 「not allow it to execute」判据：log 空保持 + events=["error"]）。
    #[test]
    fn external_module_integrity_mismatch_fires_error_and_skips_body_s107() {
        let cfg = WebViewConfig {
            script_source_fetcher: Some(std::sync::Arc::new(
                |_parent: &str, _spec: &str| -> Result<String, String> { Ok("globalThis.__bodyRan = 1;".to_string()) },
            )),
            ..WebViewConfig::default()
        };
        let mut wv = WebView::new(cfg);
        wv.prepare_document_state("https://wpt.test/a/page.html");
        wv.load_html(
            "<!doctype html><body>\
             <script type=\"module\" src=\"./mod.js\" integrity=\"sha384-doesnotmatch\"\
             onload=\"globalThis.__modLoad = 1\" onerror=\"globalThis.__modError = 1\"></script>\
             <script>globalThis.__after = 1;</script>\
             </body>",
            None,
        );
        wv.run_page_scripts_strict()
            .expect("integrity 失配页面须继续（strict 不 abort）");
        assert_eq!(
            wv.execute_script("String(globalThis.__modError)").unwrap(),
            "1",
            "integrity 失配属网络错误语义——元素 fire error"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__modLoad)").unwrap(),
            "undefined",
            "integrity 失配元素不 fire load"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__bodyRan)").unwrap(),
            "undefined",
            "integrity 失配模块体须不执行"
        );
        assert_eq!(
            wv.execute_script("String(globalThis.__after)").unwrap(),
            "1",
            "失败模块之后的 classic 脚本须照常执行"
        );
    }
    /// body element = html 元素的**第一个 body 或 frameset 子元素**（frameset 文档的
    /// body element 是 frameset）。引擎解析树（html5ever spec 树构造）frameset 文档无
    /// body 元素——旧 shim 恒返 body selector proxy 报 BODY（WPT execution-timing/116
    /// 判据）；普通文档形态保持不变。
    /// https://html.spec.whatwg.org/multipage/dom.html#dom-document-body
    #[test]
    fn frameset_document_body_is_frameset_s104() {
        let mut wv = WebView::new(WebViewConfig::default());
        wv.prepare_document_state("https://wpt.test/a/fs.html");
        // 探针脚本置于 head 内（frameset 文档合法位；置于 </html> 后会触发解析器
        // 建隐式 body，document.body 合法地是 body——116 同形取证）。
        wv.load_html(
            "<!doctype html><html><head><title>t</title>\
             <script>globalThis.__bodyTag = document.body ? document.body.localName : 'null';</script>\
             </head><frameset><frame src=\"about:blank\"></frameset></html>",
            None,
        );
        wv.run_page_scripts_strict().expect("frameset 文档页面脚本须正常执行");
        assert_eq!(
            wv.execute_script("String(document.body && document.body.localName)")
                .unwrap(),
            "frameset",
            "frameset 文档的 document.body 须是 frameset 元素（旧报 BODY）"
        );
        let mut wv2 = WebView::new(WebViewConfig::default());
        wv2.prepare_document_state("https://wpt.test/a/plain.html");
        wv2.load_html("<!doctype html><body><p>x</p></body>", None);
        wv2.run_page_scripts_strict().expect("普通文档页面脚本须正常执行");
        assert_eq!(
            wv2.execute_script("String(document.body && document.body.localName)")
                .unwrap(),
            "body",
            "普通文档的 document.body 须仍是 body（getter 分派零扰动）"
        );
        assert_eq!(
            wv2.execute_script("String(document.body === document.body)").unwrap(),
            "true",
            "document.body 跨访问须同对象（proxy 按选择器缓存）"
        );
    }
}
