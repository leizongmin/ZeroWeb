//! Browser 侧 fetch 代理 — 优先级、HTTP 缓存、安全策略、导航 cancel。

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use tokio::sync::Semaphore;

use std::path::Path;

use zero_browser_shell::TabId;
use zero_net::{
    CacheLookup, FetchPriority, HttpCache, HttpClient, HttpMethod, HttpRequest, HttpResponse, ResourceLoader,
    ResourceRequest, file_url_to_path, is_file_url, read_file_url,
};
use zero_protocol::message::FetchParams;
use zero_script_sandbox::ServiceWorkerFetchRequest;
use zero_security::{ResourceCheckResult, SecurityContext, SharedHstsStore};

/// 已完成、待回传 renderer 的 fetch 结果。
pub struct CompletedFetch {
    /// 目标 Tab。
    pub tab_id: TabId,
    /// IPC request_id（与 renderer 侧 inflight 表匹配）。
    pub request_id: u64,
    /// HTTP 状态码（失败时为 0）。
    pub status: u16,
    /// 响应头；流式块以内部 `X-Zero-Stream-Chunk` 标记区分于最终响应。
    pub headers: Vec<(String, String)>,
    /// 响应体。
    pub body: Vec<u8>,
}

/// file:// 直读请求的发起面（范围策略按面分级，见 [`check_file_url_scope`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileFetchFace {
    /// 主文档导航（renderer `X-Zero-Resource-Type: document`）。
    Document,
    /// 页面子资源（图片/样式/字体等）。
    Subresource,
    /// Service Worker 拦截的页面 fetch（document 性未知，按保守组合面）。
    ServiceWorker,
}

/// file:// 直读臂范围策略（DC-2 缺口修复，2026-11-02；设计与实证见
/// `docs/goal/archive/renderer-trust-boundary/evidence/2026-11-02-file-url-ipc-arm-scope-finding.md`）。
///
/// 锚点全部取 browser 自身知情面（renderer 自报 initiator 不采信——被攻破
/// renderer 可伪造）：
/// - `sanctioned_nav_url`：browser 主动导航登记（地址栏/历史/会话恢复/CDP，经
///   `process_backend::navigate`；headless 侧为会话 `pending_navigation`）；
/// - `last_document_url`：browser 最近一次**实际服务过**的 document（响应钩子
///   记录，renderer 无法伪造）。
///
/// 规则（Chrome parity）：Document 面 = sanctioned 命中 或 当前已提交文档为
/// file://（页内链接/JS 导航）；Subresource 面 = 已提交文档为 file:// 且请求
/// 路径在其目录子树内（same-dir-or-below）；ServiceWorker 面 = sanctioned 命中
/// 或子树规则（SW 拦截的导航 fetch 走 sanctioned，普通 fetch 走子树）。
pub(crate) fn check_file_url_scope(
    url: &str,
    face: FileFetchFace,
    last_document_url: Option<&str>,
    sanctioned_nav_url: Option<&str>,
) -> Result<(), String> {
    let sanctioned_hit = sanctioned_nav_url.is_some_and(|sanctioned| sanctioned == url);
    match face {
        FileFetchFace::Document => {
            if sanctioned_hit {
                return Ok(());
            }
            if last_document_url.is_some_and(is_file_url) {
                // file 页内导航（链接/JS location.href）：Chrome 允许 file→file 顶层导航。
                return Ok(());
            }
            Err("file navigation requires browser-initiated navigation or file:// committed document".into())
        }
        FileFetchFace::Subresource | FileFetchFace::ServiceWorker => {
            if face == FileFetchFace::ServiceWorker && sanctioned_hit {
                return Ok(());
            }
            let Some(doc_url) = last_document_url.filter(|doc| is_file_url(doc)) else {
                return Err("file subresource requires file:// committed document".into());
            };
            let request_path = match file_url_to_path(url) {
                Ok(path) => path,
                Err(e) => return Err(format!("file URL unparseable: {e}")),
            };
            let Ok(doc_path) = file_url_to_path(doc_url) else {
                return Err("committed file document URL unparseable".into());
            };
            let Some(doc_dir) = doc_path.parent().map(Path::to_path_buf) else {
                return Err("committed file document has no parent directory".into());
            };
            // same-dir-or-below：PathBuf 组件级前缀比较（`..` 已被 url crate
            // WHATWG 规范化，R3367 属性钉在案）。
            if request_path.starts_with(&doc_dir) {
                Ok(())
            } else {
                Err(format!(
                    "file subresource outside committed document directory subtree: {}",
                    doc_dir.display()
                ))
            }
        }
    }
}

struct PendingFetch {
    tab_id: TabId,
    request_id: u64,
    url: String,
    resource_type: &'static str,
    rx: Receiver<Result<HttpResponse, String>>,
}

struct ImageStreamCache {
    loader: Arc<ResourceLoader>,
    request: ResourceRequest,
}

const MAX_IPC_STREAM_CHUNK_BYTES: usize = 64 * 1024;
// Bound the extra body copy retained for cache insertion while images stream to the renderer.
const MAX_STREAM_IMAGE_CACHE_BODY_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy)]
pub(crate) enum ServiceWorkerScriptRequestMode {
    SameOrigin,
    Cors,
    NoCors,
}

impl ServiceWorkerScriptRequestMode {
    fn header_value(self) -> &'static str {
        match self {
            Self::SameOrigin => "same-origin",
            Self::Cors => "cors",
            Self::NoCors => "no-cors",
        }
    }
}

/// 多进程 browser 进程的 fetch 调度状态。
pub struct TabFetchProxy {
    /// 普通 profile 与 WebView 共用的资源加载器。
    normal_loader: Arc<ResourceLoader>,
    /// 无痕 profile 的独立内存缓存/调度上下文。
    private_loader: Arc<ResourceLoader>,
    private_tabs: HashSet<TabId>,
    pending: Vec<PendingFetch>,
    stream_tx: Sender<CompletedFetch>,
    stream_rx: Receiver<CompletedFetch>,
    stream_pending: HashSet<(TabId, u64)>,
    stream_limiter: Arc<Semaphore>,
    tab_epochs: HashMap<TabId, u64>,
    security: HashMap<TabId, SecurityContext>,
    /// per-tab 最近一次 browser 实际服务过的 document URL（file:// 范围策略锚点，
    /// 响应钩子记录——renderer 无法伪造；见 [`check_file_url_scope`]）。
    last_document_urls: HashMap<TabId, String>,
    /// per-tab browser 主动导航登记（地址栏/历史/会话恢复/CDP；file:// 范围策略
    /// sanctioned 锚点，命中即消费）。
    sanctioned_navs: HashMap<TabId, String>,
    /// 普通 tab 共享的 HSTS 全局存储（真浏览器 per-profile 语义；无痕 tab
    /// 独立存储不接入）。首个普通 tab 装配时捕获。
    global_hsts: Option<SharedHstsStore>,
}

impl TabFetchProxy {
    /// 创建 fetch 代理。
    pub fn new() -> Self {
        let (stream_tx, stream_rx) = channel();
        Self {
            normal_loader: ResourceLoader::shared(),
            private_loader: Arc::new(ResourceLoader::new(Arc::new(Mutex::new(HttpCache::new())), "private")),
            private_tabs: HashSet::new(),
            pending: Vec::new(),
            stream_tx,
            stream_rx,
            stream_pending: HashSet::new(),
            stream_limiter: Arc::new(Semaphore::new(zero_net::max_connections_total())),
            tab_epochs: HashMap::new(),
            security: HashMap::new(),
            last_document_urls: HashMap::new(),
            sanctioned_navs: HashMap::new(),
            global_hsts: None,
        }
    }

    /// 标记 Tab 为无痕（仅内存缓存，不写磁盘）。
    pub fn set_tab_private(&mut self, tab_id: TabId, private: bool) {
        if private {
            self.private_tabs.insert(tab_id);
            // 转无痕即摘离全局 HSTS 存储（若已接入）：后续注册留在独立
            // 存储、随无痕会话丢弃，不外泄全局面。
            if let Some(ctx) = self.security.get_mut(&tab_id) {
                ctx.detach_hsts_store();
            }
        } else {
            self.private_tabs.remove(&tab_id);
        }
    }

    /// Tab 关闭时清理状态。
    pub fn remove_tab(&mut self, tab_id: TabId) {
        self.private_tabs.remove(&tab_id);
        self.tab_epochs.remove(&tab_id);
        self.security.remove(&tab_id);
        self.last_document_urls.remove(&tab_id);
        self.sanctioned_navs.remove(&tab_id);
        self.stream_pending.retain(|(pending_tab, _)| *pending_tab != tab_id);
    }

    /// 登记 browser 主动导航目标（file:// 范围策略 sanctioned 锚点）。仅在
    /// browser 发起导航的路径调用（地址栏/历史/会话恢复/CDP，经
    /// `process_backend::navigate`）；renderer 自报导航不登记。
    pub fn note_sanctioned_navigation(&mut self, tab_id: TabId, url: &str) {
        self.sanctioned_navs.insert(tab_id, url.to_string());
    }

    /// 登记 browser 本地生成的 document（zero:// 内部页：不经 enqueue document
    /// 响应钩子，装载点显式记录，保持「最近服务文档」锚点不落陈旧值）。
    pub fn note_browser_document(&mut self, tab_id: TabId, url: &str) {
        self.last_document_urls.insert(tab_id, url.to_string());
    }

    fn loader_for(&self, tab_id: TabId) -> Arc<ResourceLoader> {
        if self.private_tabs.contains(&tab_id) {
            Arc::clone(&self.private_loader)
        } else {
            Arc::clone(&self.normal_loader)
        }
    }

    /// 新 Tab 或首次 fetch 前初始化安全上下文。
    ///
    /// 普通 tab 接入共享 HSTS 全局存储（首个普通 tab 的存储成为全局面，
    /// 后续 tab 以句柄接入，动态注册跨 tab 生效——真浏览器 per-profile
    /// 语义）；无痕 tab 维持独立存储：不读全局注册，注册也不外泄。
    pub fn ensure_tab(&mut self, tab_id: TabId) {
        self.tab_epochs.entry(tab_id).or_insert(0);
        if self.private_tabs.contains(&tab_id) {
            self.security.entry(tab_id).or_default();
            return;
        }
        if let Some(shared) = self.global_hsts.clone() {
            self.security.entry(tab_id).or_default().share_hsts_store(shared);
            return;
        }
        // 首个普通 tab 以全新上下文落座：既有上下文可能携带无痕会话的注册，
        // 不得提升为全局（无痕注册随会话丢弃，退出无痕不回灌全局面）。
        let fresh = SecurityContext::new();
        self.global_hsts = Some(fresh.hsts_store_handle());
        self.security.insert(tab_id, fresh);
    }

    /// 导航开始：更新页面源并 cancel 该 Tab 旧 fetch。
    pub fn on_navigate(&mut self, tab_id: TabId, page_url: &str) {
        self.ensure_tab(tab_id);
        self.cancel_tab(tab_id);
        if let Some(ctx) = self.security.get_mut(&tab_id) {
            ctx.set_page_origin(page_url);
        }
    }

    /// 多进程 HSTS 响应头注册（M1 矩阵在册「多进程 HSTS 不注册」兼容缺口：单进程
    /// 导航路在 `webview::note_hsts_response` 登记，多进程 document 响应此前不落表）。
    /// 最终 URL 为 HTTPS 且携带 `Strict-Transport-Security` 头时，按最终 URL 的
    /// host 登记普通 tab 共享的全局存储（无痕 tab 落独立存储），后续
    /// `check_resource_url` 对该 host
    /// 强制 HTTP→HTTPS 升级。浏览器侧消费面无条件执行 HSTS 升级（无
    /// `mixed_content_enforcement` 开关），故仅保留 https-only 门；非 HTTPS、
    /// 无 STS 头、坏头静默跳过。spec https://tools.ietf.org/html/rfc6797#section-6.1
    /// （host 只认最终 URL）。
    fn note_hsts_response(&mut self, tab_id: TabId, final_url: &str, headers: &[(String, String)]) {
        if !final_url.starts_with("https://") {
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
        if let Some(ctx) = self.security.get_mut(&tab_id) {
            if ctx.register_hsts(&host, &value) {
                tracing::info!("HSTS registered for {host}: {value}");
            }
        }
    }

    /// 强制刷新前清除指定 URL 的缓存条目（绕过 HTTP 缓存）。
    /// 仅清除该 tab 对应缓存（普通/无痕）中的主资源条目。
    pub fn invalidate_url(&self, tab_id: TabId, url: &str) {
        self.loader_for(tab_id).invalidate_after_unsafe(url);
    }

    /// 取消 Tab 当前 pending fetch。
    ///
    /// BG-03 M2-S1：除丢弃 IPC 应答端点外，按 URL 取消底层在途网络任务（排队回错、
    /// 在途断连）——此前被导航放弃的加载继续占用 per-origin 槽位直至 client 级超时。
    /// 同 URL 的其他 Tab 合并订阅会被一并取消（调度器合并语义无法区分发起方，见
    /// [`PerOriginFetchScheduler::cancel_by_url`]）；流式图片路径无取消句柄（任务自跑
    /// 至完成），不在本覆盖内。
    pub fn cancel_tab(&mut self, tab_id: TabId) {
        let epoch = self.tab_epochs.entry(tab_id).or_insert(0);
        *epoch += 1;
        let before = self.pending.len();
        let mut cancelled_urls: Vec<String> = Vec::new();
        self.pending.retain(|p| {
            if p.tab_id == tab_id {
                if !cancelled_urls.contains(&p.url) {
                    cancelled_urls.push(p.url.clone());
                }
                false
            } else {
                true
            }
        });
        self.stream_pending.retain(|(pending_tab, _)| *pending_tab != tab_id);
        let dropped = before.saturating_sub(self.pending.len());
        let mut cancelled = 0usize;
        for url in &cancelled_urls {
            cancelled += self.loader_for(tab_id).cancel_inflight_url(url);
        }
        if dropped > 0 || cancelled > 0 {
            tracing::info!(
                "fetch cancel tab {} dropped {dropped} pending IPC fetches, cancelled {cancelled} network tasks",
                tab_id.0
            );
        }
    }

    /// 受理 renderer 的 `FetchRequest`。
    pub fn enqueue(&mut self, tab_id: TabId, params: &FetchParams) {
        self.ensure_tab(tab_id);
        let mut url = params.url.clone();
        let mut request_headers = params.headers.clone();
        let (priority, resource_type) = FetchPriority::from_fetch_headers(&request_headers, &url);
        let stream_image = request_headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("x-zero-stream-image") && value == "1");
        // Renderer routing hints are browser-internal metadata, never origin request headers.
        request_headers.retain(|(name, _)| !name.to_ascii_lowercase().starts_with("x-zero-"));

        if let Some(ctx) = self.security.get_mut(&tab_id) {
            match ctx.check_resource_url(&url, resource_type) {
                ResourceCheckResult::Allow => {}
                ResourceCheckResult::Upgraded(https_url) => {
                    tracing::info!("fetch upgraded tab {}: {url} -> {https_url}", tab_id.0);
                    url = https_url;
                }
                ResourceCheckResult::Blocked(reason) => {
                    tracing::warn!(
                        "fetch blocked tab {} req_id={} {url}: {reason}",
                        tab_id.0,
                        params.request_id
                    );
                    self.pending.push(PendingFetch {
                        tab_id,
                        request_id: params.request_id,
                        url,
                        resource_type,
                        rx: immediate_err(format!("资源被安全策略阻止: {reason}")),
                    });
                    return;
                }
            }
        }

        if is_file_url(&url) {
            // DC-2 范围策略（2026-11-02）：file:// 直读臂原对 renderer 请求无
            // origin/范围校验——http 页面可 `<img src=file://>` 读本地文件、JS 导航
            // file:// 渲染本地文件全文（headless 实证在册）。按面分级放行，锚点
            // 为 browser 自证面（sanctioned 导航 + 最近服务文档）。
            let last_document = self.last_document_urls.get(&tab_id).map(String::as_str);
            let sanctioned = self.sanctioned_navs.get(&tab_id).map(String::as_str);
            let face = if resource_type == "document" {
                FileFetchFace::Document
            } else {
                FileFetchFace::Subresource
            };
            if let Err(reason) = check_file_url_scope(&url, face, last_document, sanctioned) {
                tracing::warn!(
                    "file fetch blocked tab {} req_id={} {url}: {reason}",
                    tab_id.0,
                    params.request_id
                );
                self.pending.push(PendingFetch {
                    tab_id,
                    request_id: params.request_id,
                    url,
                    resource_type,
                    rx: immediate_err(format!("资源被安全策略阻止: {reason}")),
                });
                return;
            }
            if face == FileFetchFace::Document && sanctioned == Some(url.as_str()) {
                // sanctioned 目标命中即消费：一次性凭证，防陈旧登记被后续请求复用。
                self.sanctioned_navs.remove(&tab_id);
            }
            let (tx, rx) = channel();
            let _ = tx.send(read_file_url(&url).map_err(|error| error.to_string()));
            self.pending.push(PendingFetch {
                tab_id,
                request_id: params.request_id,
                url,
                resource_type,
                rx,
            });
            return;
        }

        if params.method.eq_ignore_ascii_case("DNS-PREFETCH") {
            self.pending.push(PendingFetch {
                tab_id,
                request_id: params.request_id,
                url: url.clone(),
                resource_type,
                rx: dns_prefetch(url),
            });
            return;
        }

        // 性能门禁优化 S6（2026-08-08）：失败 URL 负缓存——renderer 每次 publish 会
        // 重请求「未缓存/解码失败」的图片（paint_export fetch_image_payloads_with_cache），
        // 冷却期内直接拒绝，不再每 publish 重试网络。
        if zero_net::shared_negative_cache()
            .lock()
            .unwrap()
            .is_recently_failed(&url)
        {
            tracing::debug!(
                "fetch negative-cache reject tab {} req_id={} {url}",
                tab_id.0,
                params.request_id
            );
            let (tx, rx) = channel();
            let _ = tx.send(Err("negative cache (recent failure)".to_string()));
            self.pending.push(PendingFetch {
                tab_id,
                request_id: params.request_id,
                url,
                resource_type,
                rx,
            });
            return;
        }

        if stream_image && resource_type == "image" && params.method.eq_ignore_ascii_case("GET") {
            let partition = self
                .security
                .get(&tab_id)
                .and_then(|context| context.page_origin())
                .map(|origin| format!("{}://{}:{}", origin.scheme, origin.host, origin.port))
                .unwrap_or_else(|| "default".to_string());
            let mut cache_request = ResourceRequest::get(url.clone(), priority)
                .with_headers(request_headers.clone())
                .with_partition(partition)
                .with_destination(resource_type);
            if let Some(navigation_id) = self.tab_epochs.get(&tab_id).copied() {
                cache_request = cache_request.with_navigation_id(navigation_id);
            }
            let loader = self.loader_for(tab_id);
            match loader.lookup_cache(&cache_request) {
                CacheLookup::Hit(cached) => {
                    self.pending.push(PendingFetch {
                        tab_id,
                        request_id: params.request_id,
                        url,
                        resource_type,
                        rx: immediate_response(cached.into_response()),
                    });
                    return;
                }
                CacheLookup::Revalidate { .. } => {
                    let rx = loader.submit(cache_request);
                    self.pending.push(PendingFetch {
                        tab_id,
                        request_id: params.request_id,
                        url,
                        resource_type,
                        rx,
                    });
                    return;
                }
                CacheLookup::Miss if request_requires_only_if_cached(&request_headers) => {
                    let rx = loader.submit(cache_request);
                    self.pending.push(PendingFetch {
                        tab_id,
                        request_id: params.request_id,
                        url,
                        resource_type,
                        rx,
                    });
                    return;
                }
                CacheLookup::Miss => {
                    self.start_image_stream(
                        tab_id,
                        params.request_id,
                        url,
                        request_headers,
                        priority,
                        ImageStreamCache {
                            loader,
                            request: cache_request,
                        },
                    );
                }
            }
            return;
        }

        tracing::info!(
            "fetch IPC enqueue tab {} req_id={} priority={priority:?} type={resource_type} {url}",
            tab_id.0,
            params.request_id
        );

        let method = match params.method.to_ascii_uppercase().as_str() {
            "GET" => HttpMethod::Get,
            "POST" => HttpMethod::Post,
            "PUT" => HttpMethod::Put,
            "DELETE" => HttpMethod::Delete,
            "PATCH" => HttpMethod::Patch,
            "HEAD" => HttpMethod::Head,
            "OPTIONS" => HttpMethod::Options,
            _ => {
                self.pending.push(PendingFetch {
                    tab_id,
                    request_id: params.request_id,
                    url,
                    resource_type,
                    rx: immediate_err(format!("unsupported HTTP method: {}", params.method)),
                });
                return;
            }
        };
        let partition = self
            .security
            .get(&tab_id)
            .and_then(|context| context.page_origin())
            .map(|origin| format!("{}://{}:{}", origin.scheme, origin.host, origin.port))
            .unwrap_or_else(|| "default".to_string());
        let navigation_id = self.tab_epochs.get(&tab_id).copied();
        let rx = self.loader_for(tab_id).submit_http_with_context_in_partition(
            HttpRequest {
                method,
                url: url.clone(),
                headers: request_headers,
                body: params.body.clone(),
                cache_mode: zero_net::CacheMode::Default,
            },
            priority,
            partition,
            navigation_id,
            resource_type,
        );
        self.pending.push(PendingFetch {
            tab_id,
            request_id: params.request_id,
            url,
            resource_type,
            rx,
        });
    }

    /// Submit a Service Worker main script through the browser-owned loader.
    ///
    /// The caller owns response correlation, so this returns a dedicated
    /// receiver instead of entering the renderer FetchRequest queue.
    pub fn fetch_service_worker_script(
        &mut self,
        tab_id: TabId,
        script_url: &str,
        bypass_cache: bool,
        request_mode: ServiceWorkerScriptRequestMode,
        is_main_script: bool,
    ) -> Receiver<Result<HttpResponse, String>> {
        self.ensure_tab(tab_id);
        let url = match self.security.get_mut(&tab_id) {
            Some(context) => match context.check_resource_url(script_url, "script") {
                ResourceCheckResult::Allow => script_url.to_string(),
                ResourceCheckResult::Upgraded(url) => url,
                ResourceCheckResult::Blocked(reason) => {
                    return immediate_err(format!("resource blocked by security policy: {reason}"));
                }
            },
            None => script_url.to_string(),
        };
        let partition = self
            .security
            .get(&tab_id)
            .and_then(|context| context.page_origin())
            .map(|origin| format!("{}://{}:{}", origin.scheme, origin.host, origin.port))
            .unwrap_or_else(|| "default".to_string());
        let mut headers = vec![("Sec-Fetch-Mode".into(), request_mode.header_value().into())];
        if is_main_script {
            headers.push(("Service-Worker".into(), "script".into()));
        }
        if bypass_cache {
            headers.push(("Cache-Control".into(), "no-cache".into()));
        }
        self.loader_for(tab_id).submit_http_with_context_in_partition(
            HttpRequest {
                method: HttpMethod::Get,
                url,
                headers,
                body: None,
                cache_mode: zero_net::CacheMode::Default,
            },
            FetchPriority::HIGH,
            partition,
            self.tab_epochs.get(&tab_id).copied(),
            "serviceworker",
        )
    }

    /// Submit an ordinary worker-global `fetch()` through the browser-owned loader.
    ///
    /// This is intentionally separate from Service Worker script fetches: ordinary fetches are
    /// request/response traffic and must not inherit script MIME or redirect checks.
    pub fn fetch_service_worker_request(
        &mut self,
        tab_id: TabId,
        request: &ServiceWorkerFetchRequest,
    ) -> Receiver<Result<HttpResponse, String>> {
        self.ensure_tab(tab_id);
        let mut url = request.url.clone();
        if let Some(context) = self.security.get_mut(&tab_id) {
            match context.check_resource_url(&url, "connect") {
                ResourceCheckResult::Allow => {}
                ResourceCheckResult::Upgraded(upgraded) => url = upgraded,
                ResourceCheckResult::Blocked(reason) => {
                    return immediate_err(format!("resource blocked by security policy: {reason}"));
                }
            }
        }
        if is_file_url(&url) {
            // DC-2 范围策略（2026-11-02）：SW 拦截的页面 fetch 同受 file:// 范围
            // 约束（document 性未知，保守组合面 = sanctioned 命中或子树规则）。
            let last_document = self.last_document_urls.get(&tab_id).map(String::as_str);
            let sanctioned = self.sanctioned_navs.get(&tab_id).map(String::as_str);
            if let Err(reason) = check_file_url_scope(&url, FileFetchFace::ServiceWorker, last_document, sanctioned) {
                tracing::warn!("sw file fetch blocked tab {}: {url}: {reason}", tab_id.0);
                return immediate_err(format!("resource blocked by security policy: {reason}"));
            }
            let (tx, rx) = channel();
            let _ = tx.send(read_file_url(&url).map_err(|error| error.to_string()));
            return rx;
        }
        let method = match request.method.to_ascii_uppercase().as_str() {
            "GET" => HttpMethod::Get,
            "POST" => HttpMethod::Post,
            "PUT" => HttpMethod::Put,
            "DELETE" => HttpMethod::Delete,
            "PATCH" => HttpMethod::Patch,
            "HEAD" => HttpMethod::Head,
            "OPTIONS" => HttpMethod::Options,
            _ => return immediate_err(format!("unsupported HTTP method: {}", request.method)),
        };
        let priority = FetchPriority::from_fetch_headers(&request.headers, &url).0;
        let partition = self
            .security
            .get(&tab_id)
            .and_then(|context| context.page_origin())
            .map(|origin| format!("{}://{}:{}", origin.scheme, origin.host, origin.port))
            .unwrap_or_else(|| "default".to_string());
        self.loader_for(tab_id).submit_http_with_context_in_partition(
            HttpRequest {
                method,
                url,
                headers: request.headers.clone(),
                body: request.body.as_ref().map(|body| body.as_bytes().to_vec()),
                cache_mode: zero_net::CacheMode::Default,
            },
            priority,
            partition,
            self.tab_epochs.get(&tab_id).copied(),
            "connect",
        )
    }

    /// 非阻塞轮询 pending fetch。
    pub fn drain(&mut self) -> Vec<CompletedFetch> {
        let mut still_pending = Vec::new();
        let mut completed = Vec::new();
        let drained = std::mem::take(&mut self.pending);
        for pending in drained {
            match pending.rx.try_recv() {
                Ok(Ok(mut resp)) => {
                    tracing::info!(
                        "fetch IPC done tab {} req_id={} {} status={} bytes={}",
                        pending.tab_id.0,
                        pending.request_id,
                        pending.url,
                        resp.status_code,
                        resp.body.len()
                    );
                    // 信任边界：响应头来自外部服务器，内部命名空间头（x-zero-*）先剥离
                    // 再推入浏览器实例，保证下游按「唯一浏览器推入实例」做路由决策。
                    strip_spoofed_internal_headers(&mut resp.headers);
                    // 多进程 HSTS 注册：仅 document（导航）响应登记，对齐单进程
                    // 导航路（子资源不落表）。
                    if pending.resource_type == "document" {
                        self.note_hsts_response(pending.tab_id, &resp.url, &resp.headers);
                        // file:// 范围策略锚点：browser 实际服务过的 document
                        //（最终 URL；renderer 无法伪造）。
                        self.last_document_urls.insert(pending.tab_id, resp.url.clone());
                    }
                    resp.headers.push(("X-Zero-Final-URL".to_string(), resp.url.clone()));
                    resp.headers
                        .push(("X-Zero-Resource-Type".to_string(), pending.resource_type.to_string()));
                    completed.push(CompletedFetch {
                        tab_id: pending.tab_id,
                        request_id: pending.request_id,
                        status: resp.status_code,
                        headers: resp.headers,
                        body: resp.body,
                    });
                }
                Ok(Err(e)) => {
                    tracing::warn!(
                        "fetch IPC failed tab {} req_id={} {}: {e}",
                        pending.tab_id.0,
                        pending.request_id,
                        pending.url
                    );
                    completed.push(CompletedFetch {
                        tab_id: pending.tab_id,
                        request_id: pending.request_id,
                        status: 0,
                        headers: Vec::new(),
                        body: format!("网络请求失败: {e}").into_bytes(),
                    });
                }
                Err(TryRecvError::Empty) => still_pending.push(pending),
                Err(TryRecvError::Disconnected) => {
                    completed.push(CompletedFetch {
                        tab_id: pending.tab_id,
                        request_id: pending.request_id,
                        status: 0,
                        headers: Vec::new(),
                        body: "网络请求失败: fetch worker exited".as_bytes().to_vec(),
                    });
                }
            }
        }
        self.pending = still_pending;
        while let Ok(mut item) = self.stream_rx.try_recv() {
            let key = (item.tab_id, item.request_id);
            if self.stream_pending.contains(&key) {
                // 流式完成块（含最终头）同样先剥离可伪造头；分块头由本地构造、仅含
                // X-Zero-Stream-Chunk，剥离对其无影响（该路径不推入内部资源类型头）。
                strip_spoofed_internal_headers(&mut item.headers);
                if !is_stream_chunk(&item.headers) {
                    self.stream_pending.remove(&key);
                }
                completed.push(item);
            }
        }
        completed
    }

    /// 仍在等待 HTTP 结果的 in-flight 数量。
    pub fn pending_count(&self) -> usize {
        self.pending.len() + self.stream_pending.len()
    }

    fn start_image_stream(
        &mut self,
        tab_id: TabId,
        request_id: u64,
        url: String,
        request_headers: Vec<(String, String)>,
        priority: FetchPriority,
        cache: ImageStreamCache,
    ) {
        let max_pending = zero_net::max_connections_total().saturating_mul(16).clamp(64, 1024);
        if self.stream_pending.len() >= max_pending {
            self.pending.push(PendingFetch {
                tab_id,
                request_id,
                url,
                resource_type: "image",
                rx: immediate_err("image stream queue is full".to_string()),
            });
            return;
        }
        self.stream_pending.insert((tab_id, request_id));
        let tx = self.stream_tx.clone();
        let limiter = Arc::clone(&self.stream_limiter);
        zero_net::client::spawn_network_task(async move {
            let Ok(_permit) = limiter.acquire_owned().await else {
                let _ = tx.send(CompletedFetch {
                    tab_id,
                    request_id,
                    status: 0,
                    headers: Vec::new(),
                    body: b"network request failed: image stream scheduler closed".to_vec(),
                });
                return;
            };
            let mut headers: Vec<_> = request_headers
                .into_iter()
                .filter(|(name, _)| !name.to_ascii_lowercase().starts_with("x-zero-"))
                .collect();
            if zero_net::connect::http2_enabled()
                && !headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("priority"))
            {
                headers.push(("Priority".into(), priority.rfc9218_header_value().into()));
            }
            let chunk_tx = tx.clone();
            let mut cache_body = Vec::new();
            let mut cache_body_within_limit = true;
            let result = HttpClient::send_async_stream_with_timeout(
                30,
                HttpRequest {
                    method: HttpMethod::Get,
                    url: url.clone(),
                    headers,
                    body: None,
                    cache_mode: zero_net::CacheMode::Default,
                },
                |chunk| {
                    if cache_body_within_limit {
                        if cache_body.len().saturating_add(chunk.len()) <= MAX_STREAM_IMAGE_CACHE_BODY_BYTES {
                            cache_body.extend_from_slice(chunk);
                        } else {
                            cache_body.clear();
                            cache_body_within_limit = false;
                        }
                    }
                    for part in chunk.chunks(MAX_IPC_STREAM_CHUNK_BYTES) {
                        let _ = chunk_tx.send(CompletedFetch {
                            tab_id,
                            request_id,
                            status: 200,
                            headers: vec![("X-Zero-Stream-Chunk".into(), "1".into())],
                            body: part.to_vec(),
                        });
                    }
                },
            )
            .await;
            let completed = match result {
                Ok(head) => {
                    if cache_body_within_limit && (200..300).contains(&head.status_code) {
                        let response = HttpResponse {
                            status_code: head.status_code,
                            headers: head.headers.clone(),
                            body: std::mem::take(&mut cache_body),
                            url: head.url.clone(),
                            redirect_count: head.redirect_count,
                        };
                        let _ = cache.loader.store_streamed_response(&cache.request, &response);
                    }
                    CompletedFetch {
                        tab_id,
                        request_id,
                        status: head.status_code,
                        headers: head.headers,
                        body: Vec::new(),
                    }
                }
                Err(error) => CompletedFetch {
                    tab_id,
                    request_id,
                    status: 0,
                    headers: Vec::new(),
                    body: format!("网络请求失败: {error}").into_bytes(),
                },
            };
            let _ = tx.send(completed);
        });
    }
}

fn request_requires_only_if_cached(headers: &[(String, String)]) -> bool {
    headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("cache-control"))
        .flat_map(|(_, value)| value.split(','))
        .any(|directive| directive.trim().eq_ignore_ascii_case("only-if-cached"))
}

fn is_stream_chunk(headers: &[(String, String)]) -> bool {
    headers
        .iter()
        .any(|(name, value)| name.eq_ignore_ascii_case("x-zero-stream-chunk") && value == "1")
}

/// 剥离外部服务器可伪造的内部命名空间响应头（信任边界：响应头来自外部服务器）。
/// `X-Zero-Resource-Type` / `X-Zero-Final-URL` 只承载浏览器自身写入的路由元数据，
/// 下游 `any()` / `find()` 判定必须只见到浏览器推入的实例；ServiceWorker 响应侧
/// 有同样的剥离再重推处理（service_worker_owner 完成页 fetch 时）。
fn strip_spoofed_internal_headers(headers: &mut Vec<(String, String)>) {
    headers.retain(|(name, _)| {
        !name.eq_ignore_ascii_case("x-zero-resource-type") && !name.eq_ignore_ascii_case("x-zero-final-url")
    });
}

impl Default for TabFetchProxy {
    fn default() -> Self {
        Self::new()
    }
}

fn immediate_response(response: HttpResponse) -> Receiver<Result<HttpResponse, String>> {
    let (tx, rx) = channel();
    let _ = tx.send(Ok(response));
    rx
}

fn immediate_err(msg: String) -> Receiver<Result<HttpResponse, String>> {
    let (tx, rx) = channel();
    let _ = tx.send(Err(msg));
    rx
}

/// 在 browser 进程预解析 DNS；成功以空 204 响应回收 renderer 的内部请求槽。
fn dns_prefetch(origin: String) -> Receiver<Result<HttpResponse, String>> {
    let (tx, rx) = channel();
    zero_net::client::spawn_network_task(async move {
        let response = HttpClient::dns_prefetch_origin_async(&origin)
            .await
            .map_err(|error| error.to_string())
            .map(|()| HttpResponse {
                status_code: 204,
                headers: Vec::new(),
                body: Vec::new(),
                url: origin,
                redirect_count: 0,
            });
        let _ = tx.send(response);
    });
    rx
}

#[cfg(test)]
mod tests {
    /// streamed/图片缓存系列测试共用真实 TcpListener mock（非阻塞 accept 轮询 +
    /// 固定 deadline），并行调度下 writer/reader 时序抖动互相干扰成 flaky
    /// （单跑全绿、并行漂移失败）——进程级互斥锁串行化。
    static TCP_MOCK_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    use super::*;
    use std::io::{Read, Write};
    use std::net::{Shutdown, TcpListener};
    use std::process::{Command, Output, Stdio};
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Duration;
    use zero_protocol::message::FetchParams;

    const STREAMED_IMAGE_CACHE_CHILD_MODE: &str = "ZERO_STREAMED_IMAGE_CACHE_CHILD_MODE";
    const STREAMED_IMAGE_CACHE_CHILD_DIR: &str = "ZERO_STREAMED_IMAGE_CACHE_CHILD_DIR";
    const STREAMED_IMAGE_CACHE_CHILD_URL: &str = "ZERO_STREAMED_IMAGE_CACHE_CHILD_URL";
    const STREAMED_IMAGE_CACHE_RESTART_TEST: &str =
        "fetch_proxy::tests::streamed_image_disk_cache_survives_process_restart";

    fn params(request_id: u64, url: &str) -> FetchParams {
        FetchParams {
            request_id,
            url: url.to_string(),
            method: "GET".into(),
            headers: Vec::new(),
            body: None,
        }
    }

    fn with_persistent_cache_dir(root: &std::path::Path) -> TabFetchProxy {
        let cache = Arc::new(Mutex::new(HttpCache::open_persistent_at(root)));
        let mut proxy = TabFetchProxy::new();
        proxy.normal_loader = Arc::new(ResourceLoader::new(cache, "default"));
        proxy
    }

    fn streamed_image_params(request_id: u64, url: &str, extra_headers: Vec<(String, String)>) -> FetchParams {
        let mut request = params(request_id, url);
        request.headers = vec![
            ("X-Zero-Resource-Type".into(), "image".into()),
            ("X-Zero-Stream-Image".into(), "1".into()),
        ];
        request.headers.extend(extra_headers);
        request
    }

    fn drain_streamed_image(proxy: &mut TabFetchProxy, tab_id: TabId, request: &FetchParams) -> Vec<CompletedFetch> {
        proxy.enqueue(tab_id, request);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut completed = Vec::new();
        while std::time::Instant::now() < deadline {
            completed.extend(proxy.drain());
            if completed
                .iter()
                .any(|item| item.request_id == request.request_id && !is_stream_chunk(&item.headers))
            {
                return completed;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("streamed image request {} did not complete", request.request_id);
    }

    fn streamed_image_body(completed: &[CompletedFetch]) -> Vec<u8> {
        completed
            .iter()
            .filter(|item| is_stream_chunk(&item.headers))
            .flat_map(|item| item.body.iter().copied())
            .chain(
                completed
                    .iter()
                    .find(|item| !is_stream_chunk(&item.headers) && (200..300).contains(&item.status))
                    .into_iter()
                    .flat_map(|item| item.body.iter().copied()),
            )
            .collect()
    }

    fn run_streamed_image_cache_child(cache_dir: &std::path::Path, url: &str, mode: &str) -> Result<Output, String> {
        let mut child = Command::new(std::env::current_exe().map_err(|error| error.to_string())?)
            .args(["--exact", STREAMED_IMAGE_CACHE_RESTART_TEST, "--nocapture"])
            .env(STREAMED_IMAGE_CACHE_CHILD_MODE, mode)
            .env(STREAMED_IMAGE_CACHE_CHILD_DIR, cache_dir)
            .env(STREAMED_IMAGE_CACHE_CHILD_URL, url)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("failed to spawn cache test child: {error}"))?;
        let deadline = std::time::Instant::now() + Duration::from_secs(12);
        loop {
            let status = match child.try_wait() {
                Ok(status) => status,
                Err(error) => {
                    let kill_result = child.kill();
                    let wait_result = child.wait();
                    return Err(format!(
                        "failed to inspect cache test child status: {error}; kill: {kill_result:?}; wait: {wait_result:?}"
                    ));
                }
            };
            if status.is_some() {
                let output = child.wait_with_output().map_err(|error| error.to_string())?;
                if output.status.success() {
                    return Ok(output);
                }
                return Err(format!(
                    "cache test child exited with {}; stderr: {}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                let output = child.wait_with_output().map_err(|error| error.to_string())?;
                return Err(format!(
                    "cache test child exceeded 12 seconds; stderr: {}",
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn serve_persistent_image_until_stopped(listener: TcpListener, stop: Receiver<()>) -> usize {
        let body = b"process-persistent-image";
        let stop_deadline = std::time::Instant::now() + Duration::from_secs(15);
        let mut stop_quiet_deadline = None;
        let mut requests = 0;
        loop {
            if stop_quiet_deadline.is_none() && stop.try_recv().is_ok() {
                stop_quiet_deadline = Some(std::time::Instant::now() + Duration::from_millis(200));
            }
            let now = std::time::Instant::now();
            if now >= stop_deadline || stop_quiet_deadline.is_some_and(|deadline| now >= deadline) {
                return requests;
            }
            match listener.accept() {
                Ok((mut stream, _)) => {
                    requests += 1;
                    stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                    stream.set_write_timeout(Some(Duration::from_secs(2))).unwrap();
                    let mut request = [0_u8; 4096];
                    let _ = stream.read(&mut request);
                    let headers = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: max-age=3600\r\nETag: \"process-cache\"\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                        body.len()
                    );
                    if stream.write_all(headers.as_bytes()).is_ok() {
                        let _ = stream.write_all(body);
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("persistent image server accept failed: {error}"),
            }
        }
    }

    #[test]
    fn enqueue_returns_immediately_with_pending_entry() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut proxy = TabFetchProxy::new();
        proxy.enqueue(TabId(1), &params(10, "http://127.0.0.1:1/res"));
        assert_eq!(proxy.pending_count(), 1);
        assert!(proxy.drain().is_empty());
    }

    #[test]
    fn cancel_tab_drops_pending_without_complete() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut proxy = TabFetchProxy::new();
        proxy.enqueue(TabId(1), &params(1, "http://127.0.0.1:1/slow"));
        proxy.cancel_tab(TabId(1));
        assert_eq!(proxy.pending_count(), 0);
        assert!(proxy.drain().is_empty());
    }

    #[test]
    fn cancel_tab_closes_in_flight_subresource_connection() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // BG-03 M2-S1 回归钉：挂起服务端让 IPC 子资源阻塞在等响应；cancel_tab（导航
        // 时 on_navigate 触发）后底层连接应对端观测到干净 EOF。旧行为只丢应答端点，
        // 连接滞留至 client 级 30s 超时（M1 基线 §DC-3）。
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind hanging server");
        let port = listener.local_addr().expect("local addr").port();
        let (request_seen_tx, request_seen_rx) = channel();
        let (closed_tx, closed_rx) = channel();
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(60)))
                .expect("set read timeout");
            let mut buf = [0_u8; 4096];
            if let Ok(n) = stream.read(&mut buf)
                && n > 0
            {
                let _ = request_seen_tx.send(());
                let _ = closed_tx.send(stream.read(&mut buf));
            }
        });
        let mut proxy = TabFetchProxy::new();
        proxy.enqueue(TabId(7), &params(1, &format!("http://127.0.0.1:{port}/stall.css")));
        request_seen_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("request bytes reach hanging server");

        proxy.cancel_tab(TabId(7));
        assert_eq!(proxy.pending_count(), 0);
        let observed = closed_rx
            .recv_timeout(Duration::from_secs(15))
            .expect("server observes connection close after cancel_tab");
        assert_eq!(
            observed.map_err(|error| error.to_string()),
            Ok(0usize),
            "in-flight IPC subresource connection must close on cancel_tab"
        );
    }

    #[test]
    fn drain_delivers_completed_fetch_with_matching_request_id() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut proxy = TabFetchProxy::new();
        proxy.enqueue(TabId(2), &params(42, "http://127.0.0.1:1/asset.css"));
        let mut done = Vec::new();
        // 连接失败错误经 reqwest/scheduler 链路传播在本机（安全软件 loopback
        // 拒绝延迟 ~2s）实测 ~10.5s 才到达——deadline 须远大于裸连接拒绝时延。
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while done.is_empty() && std::time::Instant::now() < deadline {
            done.extend(proxy.drain());
            if done.is_empty() {
                std::thread::sleep(Duration::from_millis(30));
            }
        }
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].request_id, 42);
        assert_eq!(done[0].tab_id, TabId(2));
    }

    /// 多进程 HSTS 全局存储对齐回归（真浏览器为 per-profile 全局存储，
    /// RFC6797 注册对后续连接生效；取代切片 5 的 per-tab 隔离语义）：普通
    /// tab 动态注册跨 tab 生效、includeSubDomains 覆盖子域；无痕 tab 独立
    /// 存储（不读全局、注册不外泄、转无痕即摘离、退出无痕不回灌全局）；
    /// 非 HTTPS/无头/坏头不注册。
    #[test]
    fn hsts_document_response_registration_propagates_across_normal_tabs() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut proxy = TabFetchProxy::new();
        // http 页面源：无混合内容噪声，Allow/Upgraded 信号纯由 HSTS 决定。
        proxy.on_navigate(TabId(1), "http://tabs.example/");

        proxy.note_hsts_response(
            TabId(1),
            "https://secure.example.com/page",
            &[(
                "Strict-Transport-Security".into(),
                "max-age=31536000; includeSubDomains".into(),
            )],
        );
        assert_eq!(
            proxy
                .security
                .get_mut(&TabId(1))
                .unwrap()
                .check_resource_url("http://secure.example.com/api", "connect"),
            ResourceCheckResult::Upgraded("https://secure.example.com/api".to_string()),
            "已注册 host 的 HTTP 资源必须升级 HTTPS"
        );
        assert_eq!(
            proxy
                .security
                .get_mut(&TabId(1))
                .unwrap()
                .check_resource_url("http://sub.secure.example.com/x", "script"),
            ResourceCheckResult::Upgraded("https://sub.secure.example.com/x".to_string()),
            "includeSubDomains 须覆盖子域"
        );

        // 全局共享：未注册的普通 tab 同 host 资源同样升级。
        proxy.ensure_tab(TabId(2));
        assert_eq!(
            proxy
                .security
                .get_mut(&TabId(2))
                .unwrap()
                .check_resource_url("http://secure.example.com/api", "connect"),
            ResourceCheckResult::Upgraded("https://secure.example.com/api".to_string()),
            "HSTS 为 per-profile 全局存储，动态注册须跨普通 tab 生效"
        );

        // 无痕 tab 独立存储：不读全局注册，自身注册不外泄全局。
        proxy.set_tab_private(TabId(3), true);
        proxy.on_navigate(TabId(3), "http://private.example/");
        proxy.note_hsts_response(
            TabId(3),
            "https://private-only.example/",
            &[("Strict-Transport-Security".into(), "max-age=31536000".into())],
        );
        assert_eq!(
            proxy
                .security
                .get_mut(&TabId(3))
                .unwrap()
                .check_resource_url("http://private-only.example/x", "document"),
            ResourceCheckResult::Upgraded("https://private-only.example/x".to_string()),
            "无痕 tab 自身注册在独立存储内生效"
        );
        assert_eq!(
            proxy
                .security
                .get_mut(&TabId(3))
                .unwrap()
                .check_resource_url("http://secure.example.com/api", "connect"),
            ResourceCheckResult::Allow,
            "无痕 tab 不读全局注册"
        );
        assert_eq!(
            proxy
                .security
                .get_mut(&TabId(1))
                .unwrap()
                .check_resource_url("http://private-only.example/x", "document"),
            ResourceCheckResult::Allow,
            "无痕注册不得外泄全局存储"
        );

        // 已接入全局的 tab 转无痕即摘离：后续注册不落全局。
        proxy.ensure_tab(TabId(4));
        proxy.set_tab_private(TabId(4), true);
        proxy.on_navigate(TabId(4), "http://late.example/");
        proxy.note_hsts_response(
            TabId(4),
            "https://late-private.example/",
            &[("Strict-Transport-Security".into(), "max-age=31536000".into())],
        );
        assert_eq!(
            proxy
                .security
                .get_mut(&TabId(1))
                .unwrap()
                .check_resource_url("http://late-private.example/x", "document"),
            ResourceCheckResult::Allow,
            "转无痕后注册不得落入全局存储"
        );

        // 非 HTTPS 响应不注册；无 STS 头静默跳过；坏头不注册。
        proxy.note_hsts_response(
            TabId(1),
            "http://plain.example.com/",
            &[("Strict-Transport-Security".into(), "max-age=31536000".into())],
        );
        proxy.note_hsts_response(TabId(1), "https://headerless.example.com/", &[]);
        proxy.note_hsts_response(
            TabId(1),
            "https://bad.example.com/",
            &[("Strict-Transport-Security".into(), "garbage".into())],
        );
        for (host, url) in [
            ("plain", "http://plain.example.com/x"),
            ("headerless", "http://headerless.example.com/x"),
            ("bad", "http://bad.example.com/x"),
        ] {
            assert_eq!(
                proxy
                    .security
                    .get_mut(&TabId(1))
                    .unwrap()
                    .check_resource_url(url, "document"),
                ResourceCheckResult::Allow,
                "{host} host 不得被注册"
            );
        }

        // 退出无痕的首个普通 tab：无痕会话注册不得被提升为全局（真浏览器
        // 退出无痕即丢弃会话内状态；既有上下文随退出丢弃，落座全新存储）。
        let mut proxy = TabFetchProxy::new();
        proxy.set_tab_private(TabId(1), true);
        proxy.on_navigate(TabId(1), "http://seasoned.example/");
        proxy.note_hsts_response(
            TabId(1),
            "https://seasoned.example/",
            &[("Strict-Transport-Security".into(), "max-age=31536000".into())],
        );
        proxy.set_tab_private(TabId(1), false);
        proxy.on_navigate(TabId(1), "http://fresh.example/");
        assert_eq!(
            proxy
                .security
                .get_mut(&TabId(1))
                .unwrap()
                .check_resource_url("http://seasoned.example/x", "document"),
            ResourceCheckResult::Allow,
            "退出无痕后无痕会话注册不得保留，更不得升为全局"
        );
        // 落座的全新全局存储照常工作：后续普通 tab 注册跨 tab 生效。
        proxy.note_hsts_response(
            TabId(1),
            "https://post-exit.example/",
            &[("Strict-Transport-Security".into(), "max-age=31536000".into())],
        );
        proxy.ensure_tab(TabId(2));
        assert_eq!(
            proxy
                .security
                .get_mut(&TabId(2))
                .unwrap()
                .check_resource_url("http://post-exit.example/x", "document"),
            ResourceCheckResult::Upgraded("https://post-exit.example/x".to_string()),
            "退出无痕落座的全局存储正常承接后续普通 tab"
        );
    }

    /// drain 接线回归：document 响应确实流经 HSTS 登记点，但 HTTP 响应
    /// （https-only 门）不注册——真实回环 HTTP 服务端发 STS 头端到端验证。
    #[test]
    fn drain_document_response_does_not_register_hsts_over_http() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut conn, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = std::io::Read::read(&mut conn, &mut buf);
            let _ = conn.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\
                  Strict-Transport-Security: max-age=31536000\r\n\r\nhi",
            );
            let _ = conn.flush();
        });

        let mut proxy = TabFetchProxy::new();
        let page_url = format!("http://127.0.0.1:{port}/");
        proxy.on_navigate(TabId(1), &page_url);
        let mut request = params(9, &page_url);
        request.headers = vec![("X-Zero-Resource-Type".into(), "document".into())];
        proxy.enqueue(TabId(1), &request);

        let mut done = Vec::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while done.is_empty() && std::time::Instant::now() < deadline {
            done.extend(proxy.drain());
            if done.is_empty() {
                std::thread::sleep(Duration::from_millis(30));
            }
        }
        server.join().unwrap();
        // status 200 钉住 Ok(Ok(resp)) 完成路径——失败臂不走 HSTS 登记点，
        // 不钉则本测试在取流失败时假绿。
        assert_eq!(done.len(), 1, "document fetch 必须在超时内完成");
        assert_eq!(done[0].status, 200);
        assert_eq!(
            proxy
                .security
                .get_mut(&TabId(1))
                .unwrap()
                .check_resource_url(&format!("http://127.0.0.1:{port}/x"), "document"),
            ResourceCheckResult::Allow,
            "HTTP 响应的 STS 头不得注册（https-only 门）"
        );
    }

    #[test]
    fn multiple_concurrent_fetches_keep_distinct_request_ids() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut proxy = TabFetchProxy::new();
        for (id, path) in [(1_u64, "a.css"), (2, "b.css"), (3, "c.png")] {
            proxy.enqueue(TabId(1), &params(id, &format!("http://127.0.0.1:1/{path}")));
        }
        assert_eq!(proxy.pending_count(), 3);
        let mut seen = Vec::new();
        // 同 drain_delivers：本机连接拒绝延迟 ~2s，错误传播实测 ~10s+/条。
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while seen.len() < 3 && std::time::Instant::now() < deadline {
            for item in proxy.drain() {
                seen.push(item.request_id);
            }
            if seen.len() < 3 {
                std::thread::sleep(Duration::from_millis(30));
            }
        }
        seen.sort_unstable();
        assert_eq!(seen, vec![1, 2, 3]);
    }

    #[test]
    fn file_url_fetch_reads_local_file_without_http_scheduler() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let file = std::env::temp_dir().join("zero_browser_fetch_proxy_file_url_test.html");
        std::fs::write(&file, b"<html><body>local file</body></html>").unwrap();
        let url = url::Url::from_file_path(&file).unwrap().to_string();

        // 导航文档请求经 AsyncFetchHost::fetch_document 显式携带 document 类型头
        //（URL 推断不再兜底 document），与真实 file:// 导航流量同型。
        let mut request = params(7, &url);
        request.headers = vec![("X-Zero-Resource-Type".into(), "document".into())];
        let mut proxy = TabFetchProxy::new();

        // DC-2 范围策略：无 browser 登记凭证（sanctioned 导航/最近服务文档）时
        // document 面 file:// 拒绝——renderer 不可自证导航合法性。
        proxy.enqueue(TabId(1), &request);
        let denied = proxy.drain();
        assert_eq!(denied.len(), 1);
        assert_eq!(denied[0].status, 0, "无凭证 file:// document 不得放行");

        // 登记 browser 发起导航（process_backend.navigate 服务端锚点）后放行：
        // file:// 直读臂不经 HTTP 调度器，响应带 Final-URL/Resource-Type 回执。
        proxy.note_sanctioned_navigation(TabId(1), &url);
        proxy.enqueue(TabId(1), &request);
        let completed = proxy.drain();

        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].request_id, 7);
        assert_eq!(completed[0].status, 200);
        assert_eq!(completed[0].body, b"<html><body>local file</body></html>");
        assert!(
            completed[0]
                .headers
                .iter()
                .any(|(name, value)| name == "X-Zero-Final-URL" && value == &url)
        );
        assert!(
            completed[0]
                .headers
                .iter()
                .any(|(name, value)| name == "X-Zero-Resource-Type" && value == "document")
        );

        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn dns_prefetch_completes_without_an_http_connection() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // hint origin 形如 `scheme://host/`（async_load 以 origin.ascii_serialization
        // + "/" 下发），根路径无扩展名——推断兜底面即此形态。
        let mut request = params(8, "http://localhost:9/");
        request.method = "DNS-PREFETCH".into();
        let mut proxy = TabFetchProxy::new();
        proxy.enqueue(TabId(1), &request);

        let mut done = Vec::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while done.is_empty() && std::time::Instant::now() < deadline {
            done.extend(proxy.drain());
            if done.is_empty() {
                std::thread::sleep(Duration::from_millis(30));
            }
        }
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].request_id, 8);
        assert_eq!(done[0].status, 204);
        assert!(done[0].body.is_empty());
        // P11 回归钉：hint 完成的合成 204 不得带 document 印章——renderer 与
        // IndexedDB 导航跟踪都以该头采信 document 完成，兜底推断 document 会让
        // 根路径 hint 劫持地址栏（juejin p2-jj.byteimg.com 实证）。
        let stamp = |name: &str| {
            done[0]
                .headers
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        assert_eq!(stamp("X-Zero-Resource-Type"), "other");
        assert_eq!(stamp("X-Zero-Final-URL"), "http://localhost:9/");
    }

    #[test]
    fn preconnect_head_completion_is_not_stamped_document() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // P11 邻近变体：preconnect HEAD 无显式类型头，裸 origin 的 2xx 完成同样
        // 不得推断为 document（与 dns-prefetch 同一污染面）。
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}/", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0_u8; 1024];
            let _ = stream.read(&mut request).unwrap();
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .unwrap();
        });
        let mut request = params(9, &origin);
        request.method = "HEAD".into();
        // issue_preconnect 不携带任何 x-zero- 头（renderer 侧 hint 语义）。
        request.headers = Vec::new();

        let mut proxy = TabFetchProxy::new();
        proxy.enqueue(TabId(2), &request);
        let mut done = Vec::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while done.is_empty() && std::time::Instant::now() < deadline {
            done.extend(proxy.drain());
            if done.is_empty() {
                std::thread::sleep(Duration::from_millis(30));
            }
        }
        server.join().unwrap();

        assert_eq!(done.len(), 1);
        assert_eq!(done[0].status, 200);
        assert!(
            done[0]
                .headers
                .iter()
                .any(|(name, value)| name == "X-Zero-Resource-Type" && value == "other"),
            "无显式类型的 preconnect HEAD 完成不得被打 document 印章"
        );
        assert!(
            !done[0]
                .headers
                .iter()
                .any(|(name, value)| name == "X-Zero-Resource-Type" && value == "document")
        );
    }

    #[test]
    fn service_worker_script_uses_browser_owned_loader() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/sw.js", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0_u8; 1024];
            let size = stream.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..size]);
            assert!(request.starts_with("GET /sw.js "));
            assert!(request.to_ascii_lowercase().contains("\r\nservice-worker: script\r\n"));
            assert!(
                request
                    .to_ascii_lowercase()
                    .contains("\r\nsec-fetch-mode: same-origin\r\n")
            );
            assert!(request.to_ascii_lowercase().contains("\r\ncache-control: no-cache\r\n"));
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/javascript\r\nContent-Length: 7\r\n\r\nvoid 0;",
                )
                .unwrap();
        });

        let mut proxy = TabFetchProxy::new();
        proxy.on_navigate(TabId(4), &url);
        let receiver =
            proxy.fetch_service_worker_script(TabId(4), &url, true, ServiceWorkerScriptRequestMode::SameOrigin, true);
        let response = receiver.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
        server.join().unwrap();

        assert_eq!(response.status_code, 200);
        assert_eq!(response.url, url);
        assert_eq!(response.body, b"void 0;");
    }

    #[test]
    fn service_worker_script_cache_mode_bypasses_or_reuses_fresh_entry() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/sw-cache.js", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for (index, body) in ["version-1", "version-2"].into_iter().enumerate() {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0_u8; 1024];
                let size = stream.read(&mut request).unwrap();
                let request = String::from_utf8_lossy(&request[..size]).to_ascii_lowercase();
                assert!(request.starts_with("get /sw-cache.js "));
                assert!(request.contains("\r\nservice-worker: script\r\n"));
                assert!(request.contains("\r\nsec-fetch-mode: same-origin\r\n"));
                assert!(request.contains("\r\ncache-control: no-cache\r\n"));
                if index == 1 {
                    assert!(request.contains("\r\nif-none-match: etag\r\n"));
                }
                let response = format!(
                    "HTTP/1.1 200 OK\r\nCache-Control: max-age=3600\r\nETag: etag\r\n\
                     Content-Length: {}\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(response.as_bytes()).unwrap();
            }
        });

        let mut proxy = TabFetchProxy::new();
        proxy.on_navigate(TabId(14), &url);
        let first = proxy
            .fetch_service_worker_script(TabId(14), &url, true, ServiceWorkerScriptRequestMode::SameOrigin, true)
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .unwrap();
        let cached = proxy
            .fetch_service_worker_script(TabId(14), &url, false, ServiceWorkerScriptRequestMode::SameOrigin, true)
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .unwrap();
        let refreshed = proxy
            .fetch_service_worker_script(TabId(14), &url, true, ServiceWorkerScriptRequestMode::SameOrigin, true)
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .unwrap();
        server.join().unwrap();

        assert_eq!(first.body, b"version-1");
        assert_eq!(cached.body, b"version-1");
        assert_eq!(refreshed.body, b"version-2");
    }

    #[test]
    fn image_stream_waits_for_global_connection_permit() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/queued.png", listener.local_addr().unwrap());
        let limiter = Arc::new(Semaphore::new(1));
        let permit = Arc::clone(&limiter).try_acquire_owned().unwrap();
        let mut proxy = TabFetchProxy::new();
        proxy.stream_limiter = limiter;
        let mut request = params(16, &url);
        request.headers = vec![
            ("X-Zero-Resource-Type".into(), "image".into()),
            ("X-Zero-Stream-Image".into(), "1".into()),
        ];

        proxy.enqueue(TabId(3), &request);
        std::thread::sleep(Duration::from_millis(100));
        assert!(
            matches!(listener.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock),
            "stream must not open a socket before acquiring a permit"
        );

        drop(permit);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let (mut stream, _) = loop {
            match listener.accept() {
                Ok(connection) => break connection,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(std::time::Instant::now() < deadline, "stream did not acquire permit");
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => panic!("accept failed: {error}"),
            }
        };
        let mut incoming = [0_u8; 1024];
        let _ = stream.read(&mut incoming).unwrap();
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\nx")
            .unwrap();

        let mut completed = Vec::new();
        while std::time::Instant::now() < deadline {
            completed.extend(proxy.drain());
            if completed.iter().any(|item| !is_stream_chunk(&item.headers)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(completed.iter().any(|item| item.status == 200));
    }

    #[test]
    fn image_stream_queue_rejects_requests_above_bound() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut proxy = TabFetchProxy::new();
        let max_pending = zero_net::max_connections_total().saturating_mul(16).clamp(64, 1024);
        for request_id in 0..max_pending as u64 {
            proxy.stream_pending.insert((TabId(1), request_id));
        }

        let loader = proxy.loader_for(TabId(1));
        let cache_request = ResourceRequest::get("http://127.0.0.1/overflow.png", FetchPriority::MEDIUM);
        proxy.start_image_stream(
            TabId(1),
            max_pending as u64,
            "http://127.0.0.1/overflow.png".to_string(),
            Vec::new(),
            FetchPriority::MEDIUM,
            ImageStreamCache {
                loader,
                request: cache_request,
            },
        );

        let completed = proxy.drain();
        assert_eq!(proxy.stream_pending.len(), max_pending);
        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].status, 0);
        assert!(String::from_utf8_lossy(&completed[0].body).contains("queue is full"));
    }

    #[test]
    fn image_stream_forwards_chunks_then_a_final_response() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/image.png", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0_u8; 1024];
            let _ = stream.read(&mut request).unwrap();
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\nfirst")
                .unwrap();
            stream.write_all(b"second").unwrap();
        });

        let mut request = params(17, &url);
        request.headers = vec![
            ("X-Zero-Resource-Type".into(), "image".into()),
            ("X-Zero-Stream-Image".into(), "1".into()),
        ];
        let mut proxy = TabFetchProxy::new();
        proxy.enqueue(TabId(3), &request);
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut completed = Vec::new();
        while std::time::Instant::now() < deadline {
            completed.extend(proxy.drain());
            if completed.iter().any(|item| !is_stream_chunk(&item.headers)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        server.join().unwrap();

        assert!(completed.iter().any(|item| is_stream_chunk(&item.headers)));
        let body: Vec<u8> = completed
            .iter()
            .filter(|item| is_stream_chunk(&item.headers))
            .flat_map(|item| item.body.iter().copied())
            .collect();
        assert_eq!(body, b"firstsecond");
        assert!(
            completed
                .iter()
                .any(|item| !is_stream_chunk(&item.headers) && item.status == 200)
        );
    }

    #[test]
    fn repeated_streamed_image_reuses_fresh_http_cache_entry() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/cached.png", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_millis(750);
            let mut request_count = 0;
            while std::time::Instant::now() < deadline {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        request_count += 1;
                        let mut request = [0_u8; 1024];
                        let _ = stream.read(&mut request).unwrap();
                        stream
                            .write_all(
                                b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: max-age=3600\r\nETag: \"image-v1\"\r\nConnection: close\r\nContent-Length: 7\r\n\r\nimgdata",
                            )
                            .unwrap();
                        if request_count > 1 {
                            break;
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("accept failed: {error}"),
                }
            }
            request_count
        });

        let mut proxy = TabFetchProxy::new();
        proxy.on_navigate(TabId(23), &url);
        for request_id in [101, 102] {
            let mut request = params(request_id, &url);
            request.headers = vec![
                ("X-Zero-Resource-Type".into(), "image".into()),
                ("X-Zero-Stream-Image".into(), "1".into()),
                ("X-Zero-Priority".into(), "high".into()),
            ];
            proxy.enqueue(TabId(23), &request);

            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let mut completed = Vec::new();
            while std::time::Instant::now() < deadline {
                completed.extend(proxy.drain());
                if completed.iter().any(|item| !is_stream_chunk(&item.headers)) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let final_response = completed
                .iter()
                .find(|item| !is_stream_chunk(&item.headers))
                .expect("image response completes");
            assert_eq!(final_response.request_id, request_id);
            assert_eq!(final_response.status, 200);
            let body: Vec<u8> = completed
                .iter()
                .filter(|item| is_stream_chunk(&item.headers))
                .flat_map(|item| item.body.iter().copied())
                .chain(final_response.body.iter().copied())
                .collect();
            assert_eq!(body, b"imgdata");
        }

        assert_eq!(
            server.join().unwrap(),
            1,
            "fresh image should be reused without a second request"
        );
    }

    #[test]
    fn streamed_image_disk_cache_survives_loader_recreation_and_is_partitioned() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/partitioned.png", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for body in ["site-a", "site-b"] {
                let deadline = std::time::Instant::now() + Duration::from_secs(5);
                let (mut stream, _) = loop {
                    match listener.accept() {
                        Ok(accepted) => break accepted,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(
                                std::time::Instant::now() < deadline,
                                "request for {body} was not received"
                            );
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("accept failed: {error}"),
                    }
                };
                // accepted stream 继承 listener 的 non-blocking 标志：read 会
                // 在请求字节到达前返回 WouldBlock（Windows 时序必现，Linux 竞态
                // 侥幸）——恢复阻塞模式再读。
                stream.set_nonblocking(false).unwrap();
                let mut request = [0_u8; 2048];
                let _ = stream.read(&mut request).unwrap();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: max-age=3600\r\nETag: \"{body}\"\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).unwrap();
            }
        });

        let cache_dir = std::env::temp_dir().join(format!(
            "zero-stream-image-cache-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut site_a = with_persistent_cache_dir(&cache_dir);
        site_a.on_navigate(TabId(91), "http://site-a.example/page");
        let first = drain_streamed_image(&mut site_a, TabId(91), &streamed_image_params(9101, &url, Vec::new()));
        assert_eq!(streamed_image_body(&first), b"site-a");
        drop(site_a);

        let mut reopened_site_a = with_persistent_cache_dir(&cache_dir);
        reopened_site_a.on_navigate(TabId(92), "http://site-a.example/another-page");
        let reopened = drain_streamed_image(
            &mut reopened_site_a,
            TabId(92),
            &streamed_image_params(9102, &url, Vec::new()),
        );
        assert_eq!(streamed_image_body(&reopened), b"site-a");
        drop(reopened_site_a);

        let mut site_b = with_persistent_cache_dir(&cache_dir);
        site_b.on_navigate(TabId(93), "http://site-b.example/page");
        let isolated = drain_streamed_image(&mut site_b, TabId(93), &streamed_image_params(9103, &url, Vec::new()));
        assert_eq!(streamed_image_body(&isolated), b"site-b");
        drop(site_b);

        server.join().unwrap();
        let _ = std::fs::remove_dir_all(cache_dir);
    }

    #[test]
    fn streamed_image_disk_cache_survives_process_restart() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Ok(mode) = std::env::var(STREAMED_IMAGE_CACHE_CHILD_MODE) {
            assert!(mode == "write-cache" || mode == "read-cache");
            let cache_dir = std::path::PathBuf::from(
                std::env::var_os(STREAMED_IMAGE_CACHE_CHILD_DIR).expect("cache directory is required"),
            );
            let url = std::env::var(STREAMED_IMAGE_CACHE_CHILD_URL).expect("image URL is required");
            let mut proxy = with_persistent_cache_dir(&cache_dir);
            proxy.on_navigate(TabId(94), "http://site-a.example/process-restart");
            let completed = drain_streamed_image(&mut proxy, TabId(94), &streamed_image_params(9401, &url, Vec::new()));
            assert_eq!(streamed_image_body(&completed), b"process-persistent-image");
            return;
        }

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/process-restart.png", listener.local_addr().unwrap());
        let (stop_tx, stop_rx) = channel();
        let server = std::thread::spawn(move || serve_persistent_image_until_stopped(listener, stop_rx));
        let cache_dir = std::env::temp_dir().join(format!(
            "zero-stream-image-process-restart-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));

        let writer = run_streamed_image_cache_child(&cache_dir, &url, "write-cache");
        let reader = run_streamed_image_cache_child(&cache_dir, &url, "read-cache");
        let _ = stop_tx.send(());
        let origin_requests = server.join().unwrap();
        let _ = std::fs::remove_dir_all(cache_dir);

        assert!(writer.is_ok(), "cache writer process failed: {writer:?}");
        assert!(reader.is_ok(), "cache reader process failed: {reader:?}");
        assert_eq!(origin_requests, 1, "a fresh process must reuse the disk cache");
    }

    #[test]
    fn expired_streamed_image_revalidates_and_uses_cached_body_on_304() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/revalidated.png", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for index in 0..2 {
                let deadline = std::time::Instant::now() + Duration::from_secs(3);
                let (mut stream, _) = loop {
                    match listener.accept() {
                        Ok(accepted) => break accepted,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(std::time::Instant::now() < deadline, "request {index} was not received");
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("accept failed: {error}"),
                    }
                };
                let mut request = [0_u8; 2048];
                let size = stream.read(&mut request).unwrap();
                let request = String::from_utf8_lossy(&request[..size]).to_ascii_lowercase();
                assert!(
                    !request.contains("\r\nx-zero-resource-type:")
                        && !request.contains("\r\nx-zero-stream-image:")
                        && !request.contains("\r\nx-zero-priority:"),
                    "browser-internal headers must not reach the origin: {request}"
                );
                if index == 0 {
                    stream
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: no-cache\r\nETag: \"image-v1\"\r\nConnection: close\r\nContent-Length: 7\r\n\r\nimgdata",
                        )
                        .unwrap();
                } else {
                    assert!(
                        request.contains("\r\nif-none-match: \"image-v1\"\r\n"),
                        "revalidation request was missing the validator: {request}"
                    );
                    stream
                        .write_all(
                            b"HTTP/1.1 304 Not Modified\r\nCache-Control: max-age=3600\r\nETag: \"image-v1\"\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
                        )
                        .unwrap();
                }
            }
        });

        let mut proxy = TabFetchProxy::new();
        proxy.on_navigate(TabId(24), &url);
        let mut final_responses = Vec::new();
        for request_id in [201, 202] {
            let mut request = params(request_id, &url);
            request.headers = vec![
                ("X-Zero-Resource-Type".into(), "image".into()),
                ("X-Zero-Stream-Image".into(), "1".into()),
            ];
            proxy.enqueue(TabId(24), &request);

            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let mut completed = Vec::new();
            while std::time::Instant::now() < deadline {
                completed.extend(proxy.drain());
                if completed.iter().any(|item| !is_stream_chunk(&item.headers)) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            final_responses.push(
                completed
                    .into_iter()
                    .find(|item| !is_stream_chunk(&item.headers))
                    .expect("image response completes"),
            );
        }
        server.join().unwrap();

        assert_eq!(final_responses[0].status, 200);
        assert_eq!(final_responses[1].request_id, 202);
        assert_eq!(final_responses[1].status, 200);
        assert_eq!(final_responses[1].body, b"imgdata");
        assert!(
            final_responses[1]
                .headers
                .iter()
                .any(|(name, value)| { name.eq_ignore_ascii_case("cache-control") && value == "max-age=3600" })
        );
    }

    #[test]
    fn fresh_streamed_image_no_cache_request_revalidates_before_using_body() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/no-cache.png", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for index in 0..2 {
                let deadline = std::time::Instant::now() + Duration::from_secs(3);
                let (mut stream, _) = loop {
                    match listener.accept() {
                        Ok(accepted) => break accepted,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(std::time::Instant::now() < deadline, "request {index} was not received");
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("accept failed: {error}"),
                    }
                };
                let mut request = [0_u8; 2048];
                let size = stream.read(&mut request).unwrap();
                let request = String::from_utf8_lossy(&request[..size]).to_ascii_lowercase();
                assert!(
                    !request.contains("\r\nx-zero-resource-type:")
                        && !request.contains("\r\nx-zero-stream-image:")
                        && !request.contains("\r\nx-zero-priority:"),
                    "browser-internal headers must not reach the origin: {request}"
                );
                if index == 0 {
                    stream
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: max-age=3600\r\nETag: \"image-v1\"\r\nConnection: close\r\nContent-Length: 7\r\n\r\nimgdata",
                        )
                        .unwrap();
                } else {
                    assert!(request.contains("\r\ncache-control: no-cache\r\n"));
                    assert!(request.contains("\r\nif-none-match: \"image-v1\"\r\n"));
                    stream
                        .write_all(
                            b"HTTP/1.1 304 Not Modified\r\nCache-Control: max-age=3600\r\nETag: \"image-v1\"\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
                        )
                        .unwrap();
                }
            }
        });

        let mut proxy = TabFetchProxy::new();
        proxy.on_navigate(TabId(27), &url);
        let first = drain_streamed_image(
            &mut proxy,
            TabId(27),
            &streamed_image_params(501, &url, vec![("X-Zero-Priority".into(), "high".into())]),
        );
        let second = drain_streamed_image(
            &mut proxy,
            TabId(27),
            &streamed_image_params(
                502,
                &url,
                vec![
                    ("Cache-Control".into(), "no-cache".into()),
                    ("X-Zero-Priority".into(), "high".into()),
                ],
            ),
        );
        server.join().unwrap();

        assert_eq!(
            first
                .iter()
                .find(|item| !is_stream_chunk(&item.headers))
                .unwrap()
                .status,
            200
        );
        let final_response = second.iter().find(|item| !is_stream_chunk(&item.headers)).unwrap();
        assert_eq!(final_response.status, 200);
        assert_eq!(streamed_image_body(&first), b"imgdata");
        assert_eq!(streamed_image_body(&second), b"imgdata");
    }

    #[test]
    fn streamed_image_cache_respects_vary_request_headers() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/vary.png", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for (language, body) in [("en", "english"), ("zh", "chinese")] {
                let deadline = std::time::Instant::now() + Duration::from_secs(3);
                let (mut stream, _) = loop {
                    match listener.accept() {
                        Ok(accepted) => break accepted,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(
                                std::time::Instant::now() < deadline,
                                "Vary request {language} was not received"
                            );
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("accept failed: {error}"),
                    }
                };
                let mut request = [0_u8; 2048];
                let size = stream.read(&mut request).unwrap();
                let request_text = String::from_utf8_lossy(&request[..size]).to_ascii_lowercase();
                assert!(request_text.contains(&format!("\r\naccept-language: {language}\r\n")));
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: max-age=3600\r\nVary: Accept-Language\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).unwrap();
            }
        });

        let mut proxy = TabFetchProxy::new();
        proxy.on_navigate(TabId(28), &url);
        let english = drain_streamed_image(
            &mut proxy,
            TabId(28),
            &streamed_image_params(601, &url, vec![("Accept-Language".into(), "en".into())]),
        );
        let chinese = drain_streamed_image(
            &mut proxy,
            TabId(28),
            &streamed_image_params(602, &url, vec![("Accept-Language".into(), "zh".into())]),
        );
        server.join().unwrap();

        assert_eq!(streamed_image_body(&english), b"english");
        assert_eq!(streamed_image_body(&chinese), b"chinese");
    }

    #[test]
    fn streamed_image_cache_isolated_by_top_level_site_and_private_context() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/partitioned.png", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for body in ["site-a", "site-b", "private"] {
                let deadline = std::time::Instant::now() + Duration::from_secs(3);
                let (mut stream, _) = loop {
                    match listener.accept() {
                        Ok(accepted) => break accepted,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(
                                std::time::Instant::now() < deadline,
                                "partition request {body} was not received"
                            );
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("accept failed: {error}"),
                    }
                };
                let mut request = [0_u8; 2048];
                let _ = stream.read(&mut request).unwrap();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: max-age=3600\r\nETag: {body}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).unwrap();
            }
        });

        let mut proxy = TabFetchProxy::new();
        proxy.on_navigate(TabId(29), "http://site-a.example/page");
        let site_a = drain_streamed_image(&mut proxy, TabId(29), &streamed_image_params(701, &url, Vec::new()));
        proxy.on_navigate(TabId(29), "http://site-b.example/page");
        let site_b = drain_streamed_image(&mut proxy, TabId(29), &streamed_image_params(702, &url, Vec::new()));
        proxy.set_tab_private(TabId(29), true);
        let private = drain_streamed_image(&mut proxy, TabId(29), &streamed_image_params(703, &url, Vec::new()));
        server.join().unwrap();

        assert_eq!(streamed_image_body(&site_a), b"site-a");
        assert_eq!(streamed_image_body(&site_b), b"site-b");
        assert_eq!(streamed_image_body(&private), b"private");
    }

    #[test]
    fn partial_stream_failure_is_not_cached_and_later_retry_completes() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/interrupted.png", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut first, _) = listener.accept().unwrap();
            let mut request = [0_u8; 2048];
            let _ = first.read(&mut request).unwrap();
            first
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: max-age=3600\r\nETag: partial-v1\r\nConnection: close\r\nContent-Length: 16\r\n\r\npart",
                )
                .unwrap();
            first.flush().unwrap();
            first.shutdown(Shutdown::Write).unwrap();
            drop(first);

            let (mut retry, _) = listener.accept().unwrap();
            let mut request = [0_u8; 2048];
            let size = retry.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..size]).to_ascii_lowercase();
            assert!(
                !request.contains("\r\nif-none-match:"),
                "a partial transfer must not leave a cache validator"
            );
            retry
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: max-age=3600\r\nConnection: close\r\nContent-Length: 8\r\n\r\ncomplete",
                )
                .unwrap();
        });

        let mut proxy = TabFetchProxy::new();
        proxy.on_navigate(TabId(30), &url);
        let failed = drain_streamed_image(&mut proxy, TabId(30), &streamed_image_params(801, &url, Vec::new()));
        let failed_chunks: Vec<_> = failed.iter().filter(|item| is_stream_chunk(&item.headers)).collect();
        let failure = failed.iter().find(|item| !is_stream_chunk(&item.headers)).unwrap();
        assert!(
            !failed_chunks.is_empty(),
            "the server should deliver at least one partial chunk"
        );
        assert_eq!(failure.status, 0, "short body must complete as a network failure");
        assert_eq!(
            failed_chunks
                .iter()
                .flat_map(|item| item.body.iter().copied())
                .collect::<Vec<_>>(),
            b"part"
        );

        let retry = drain_streamed_image(&mut proxy, TabId(30), &streamed_image_params(802, &url, Vec::new()));
        server.join().unwrap();
        assert_eq!(
            retry
                .iter()
                .find(|item| !is_stream_chunk(&item.headers))
                .unwrap()
                .status,
            200
        );
        assert_eq!(streamed_image_body(&retry), b"complete");
    }

    #[test]
    fn no_store_streamed_image_is_requested_again() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/no-store.png", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for index in 0..2 {
                let deadline = std::time::Instant::now() + Duration::from_secs(3);
                let (mut stream, _) = loop {
                    match listener.accept() {
                        Ok(accepted) => break accepted,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(std::time::Instant::now() < deadline, "request {index} was not received");
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("accept failed: {error}"),
                    }
                };
                let mut request = [0_u8; 1024];
                let _ = stream.read(&mut request).unwrap();
                stream
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: max-age=3600\r\nConnection: close\r\nContent-Length: 7\r\n\r\nimgdata",
                    )
                    .unwrap();
            }
        });

        let mut proxy = TabFetchProxy::new();
        proxy.on_navigate(TabId(25), &url);
        for request_id in [301, 302] {
            let mut request = params(request_id, &url);
            request.headers = vec![
                ("X-Zero-Resource-Type".into(), "image".into()),
                ("X-Zero-Stream-Image".into(), "1".into()),
                ("Cache-Control".into(), "no-store".into()),
            ];
            proxy.enqueue(TabId(25), &request);

            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let mut completed = Vec::new();
            while std::time::Instant::now() < deadline {
                completed.extend(proxy.drain());
                if completed.iter().any(|item| !is_stream_chunk(&item.headers)) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(completed.iter().any(|item| {
                !is_stream_chunk(&item.headers) && item.request_id == request_id && item.status == 200
            }));
        }
        server.join().unwrap();
    }

    #[test]
    fn revalidated_304_no_store_does_not_keep_streamed_image_cached() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/revalidated-no-store.png", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for index in 0..3 {
                let deadline = std::time::Instant::now() + Duration::from_secs(3);
                let (mut stream, _) = loop {
                    match listener.accept() {
                        Ok(accepted) => break accepted,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(std::time::Instant::now() < deadline, "request {index} was not received");
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("accept failed: {error}"),
                    }
                };
                let mut request = [0_u8; 2048];
                let size = stream.read(&mut request).unwrap();
                let request = String::from_utf8_lossy(&request[..size]).to_ascii_lowercase();
                match index {
                    0 => {
                        assert!(!request.contains("\r\nif-none-match:"));
                        stream
                            .write_all(
                                b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: max-age=3600\r\nETag: \"image-v1\"\r\nConnection: close\r\nContent-Length: 7\r\n\r\nimgdata",
                            )
                            .unwrap();
                    }
                    1 => {
                        assert!(request.contains("\r\ncache-control: no-cache\r\n"));
                        assert!(request.contains("\r\nif-none-match: \"image-v1\"\r\n"));
                        stream
                            .write_all(
                                b"HTTP/1.1 304 Not Modified\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                            )
                            .unwrap();
                    }
                    _ => {
                        assert!(
                            !request.contains("\r\nif-none-match:"),
                            "no-store 304 must invalidate the old validator"
                        );
                        stream
                            .write_all(
                                b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: 7\r\n\r\nnewdata",
                            )
                            .unwrap();
                    }
                }
            }
        });

        let mut proxy = TabFetchProxy::new();
        proxy.on_navigate(TabId(32), &url);
        let first = drain_streamed_image(&mut proxy, TabId(32), &streamed_image_params(901, &url, Vec::new()));
        let revalidated = drain_streamed_image(
            &mut proxy,
            TabId(32),
            &streamed_image_params(902, &url, vec![("Cache-Control".into(), "no-cache".into())]),
        );
        let after_no_store = drain_streamed_image(&mut proxy, TabId(32), &streamed_image_params(903, &url, Vec::new()));
        server.join().unwrap();

        assert_eq!(streamed_image_body(&first), b"imgdata");
        assert_eq!(streamed_image_body(&revalidated), b"imgdata");
        assert_eq!(streamed_image_body(&after_no_store), b"newdata");
    }

    #[test]
    fn only_if_cached_image_miss_does_not_start_network_request() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/offline.png", listener.local_addr().unwrap());
        let mut request = params(401, &url);
        request.headers = vec![
            ("X-Zero-Resource-Type".into(), "image".into()),
            ("X-Zero-Stream-Image".into(), "1".into()),
            ("Cache-Control".into(), "only-if-cached".into()),
        ];
        let mut proxy = TabFetchProxy::new();
        proxy.on_navigate(TabId(26), &url);
        proxy.enqueue(TabId(26), &request);

        let completed = proxy.drain();
        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].status, 0);
        assert!(String::from_utf8_lossy(&completed[0].body).contains("504"));
        assert!(matches!(
            listener.accept(),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock
        ));
    }

    // ── file:// 范围策略（check_file_url_scope，DC-2 2026-11-02）──

    #[test]
    fn file_scope_document_face_requires_sanctioned_or_file_document() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let url = "file:///C:/tmp/zw/doc.html";
        // sanctioned 命中即放行（browser 发起导航，服务端登记凭证）。
        assert!(
            check_file_url_scope(
                url,
                FileFetchFace::Document,
                Some("http://example.test/page"),
                Some(url)
            )
            .is_ok()
        );
        // 无 sanctioned 且最近服务文档是 file:// → 放行（file 文档间的页面内导航）。
        assert!(check_file_url_scope(url, FileFetchFace::Document, Some("file:///C:/tmp/zw/other.html"), None).is_ok());
        // 无 sanctioned 且最近文档是 http → 拒绝（http 页面 JS 导航 file://）。
        let err =
            check_file_url_scope(url, FileFetchFace::Document, Some("http://example.test/page"), None).unwrap_err();
        assert!(err.contains("browser-initiated"), "{err}");
    }

    #[test]
    fn file_scope_subresource_confined_to_document_directory_subtree() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let doc = "file:///C:/tmp/zw/page.html";
        // 同目录与子目录放行（Chrome same-dir-or-below 对齐）。
        assert!(check_file_url_scope("file:///C:/tmp/zw/img.png", FileFetchFace::Subresource, Some(doc), None).is_ok());
        assert!(
            check_file_url_scope(
                "file:///C:/tmp/zw/assets/img.png",
                FileFetchFace::Subresource,
                Some(doc),
                None
            )
            .is_ok()
        );
        // 目录外拒绝；PathBuf 组件级前缀使 /tmp/zw2 这类近亲目录同样拒绝。
        for outside in ["file:///C:/tmp/zw2/secret.txt", "file:///C:/tmp/secret.txt"] {
            let err = check_file_url_scope(outside, FileFetchFace::Subresource, Some(doc), None).unwrap_err();
            assert!(err.contains("subtree"), "{err}");
        }
    }

    #[test]
    fn file_scope_subresource_requires_file_document_anchor() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // 锚点缺失或为 http 文档：子资源面 file:// 一律拒绝。
        let err =
            check_file_url_scope("file:///C:/tmp/zw/img.png", FileFetchFace::Subresource, None, None).unwrap_err();
        assert!(err.contains("committed document"), "{err}");
        let err = check_file_url_scope(
            "file:///C:/tmp/zw/img.png",
            FileFetchFace::Subresource,
            Some("http://example.test/page"),
            None,
        )
        .unwrap_err();
        assert!(err.contains("committed document"), "{err}");
    }

    #[test]
    fn file_scope_service_worker_face_follows_document_or_sanctioned() {
        let _tcp_mock_guard = TCP_MOCK_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let url = "file:///C:/tmp/zw/sw.js";
        let doc = "file:///C:/tmp/zw/page.html";
        // SW 面 sanctioned 命中放行（sw 注册由导航面引出）。
        assert!(
            check_file_url_scope(
                url,
                FileFetchFace::ServiceWorker,
                Some("http://example.test/"),
                Some(url)
            )
            .is_ok()
        );
        // sanctioned 未命中时落子资源同款目录树限制：目录内放行、锚点非 file 拒绝。
        assert!(
            check_file_url_scope(
                "file:///C:/tmp/zw/scope/worker.js",
                FileFetchFace::ServiceWorker,
                Some(doc),
                None
            )
            .is_ok()
        );
        let err = check_file_url_scope(
            url,
            FileFetchFace::ServiceWorker,
            Some("http://example.test/"),
            Some("file:///tmp/other/sw.js"),
        )
        .unwrap_err();
        assert!(err.contains("committed document"), "{err}");
    }
}
