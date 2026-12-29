//! 可选多进程 Tab 后端 — 通过 `ProcessManager` 将页面渲染隔离到 `zero-renderer` 子进程。
//!
//! 网络请求由本进程代理（Chromium 式 browser-hosted network）；渲染进程仅通过 `FetchRequest` IPC 访问网络。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use zero_browser_shell::TabId;
use zero_engine::{IndexedDbHandler, PrefersColorSchemeValue};
use zero_protocol::ProtocolError;
use zero_protocol::message::{
    AutomationOperation, AutomationRequest, AutomationResponse, DispatchDomEventParams, DragInputParams,
    DragInputResultParams, FetchParams, FocusChangeInfo, FramePublishMode, ImeEventParams,
    IndexedDbConnectionEventAckParams, IndexedDbConnectionEventParams, IndexedDbRequestParams, IndexedDbResponseParams,
    IpcColorScheme, IpcMediaType, IpcMessage, IpcMessageKind, IpcPrintOrientation, LoadHtmlParams,
    NavigationCommittedParams, NavigationStartedParams, PointerLockChangedParams, PointerLockInputParams,
    ScrollEventParams, ServiceWorkerOperation, ServiceWorkerRequestParams, SetColorSchemeParams, SetMediaTypeParams,
    SetPrintPageSetupParams, SetViewportParams, SetVisibilityParams, StorageOpParams, StorageOperation, StorageType,
    TabNavigateRequestParams,
};
use zero_protocol::process::{ProcessManager, RendererHandle};
use zero_render_foundation::image_cache::{ImageData, ImageKey};
use zero_storage::StorageManager;

use crate::fetch_proxy::{ServiceWorkerScriptRequestMode, TabFetchProxy};
use crate::service_worker_owner::{
    BrowserServiceWorkerOwner, CompletedServiceWorkerPageFetch, CompletedServiceWorkerResponse,
    ServiceWorkerPageFetchDisposition, ServiceWorkerRequestDisposition,
};
use crate::tab_snapshot::{CompositorSubmission, TabSnapshot};
use indexed_db_connections::{
    ConnectionKey, ConnectionRequestStatus, ConnectionWireRequest, IndexedDbConnectionOwner, parse_connection_request,
};
use indexed_db_transactions::{IndexedDbTransactionOwner, parse_transaction_request};

#[cfg(test)]
#[path = "process_backend/font_readiness_tests.rs"]
mod font_readiness_tests;
#[cfg(test)]
#[path = "process_backend/identity_binding_tests.rs"]
mod identity_binding_tests;
#[path = "process_backend/indexed_db_connections.rs"]
mod indexed_db_connections;
#[cfg(test)]
#[path = "process_backend/indexed_db_owner_tests.rs"]
mod indexed_db_owner_tests;
#[path = "process_backend/indexed_db_transactions.rs"]
mod indexed_db_transactions;
#[cfg(test)]
#[path = "process_backend/service_worker_owner_tests.rs"]
mod service_worker_owner_tests;
#[cfg(test)]
#[path = "process_backend/storage_op_owner_tests.rs"]
mod storage_op_owner_tests;
#[cfg(test)]
#[path = "process_backend/warm_spare_tests.rs"]
mod warm_spare_tests;

fn renderer_binary_filename() -> &'static str {
    #[cfg(windows)]
    {
        "zero-renderer.exe"
    }
    #[cfg(not(windows))]
    {
        "zero-renderer"
    }
}

fn browser_storage_manager() -> Result<StorageManager, zero_storage::StorageError> {
    if cfg!(test) || zero_runtime_config::enabled_when_true("ZERO_PRIVATE") {
        Ok(StorageManager::new())
    } else {
        StorageManager::with_indexed_db_and_cache_storage_persistence(
            zero_storage::default_indexed_db_dir(),
            zero_storage::default_cache_storage_dir(),
        )
    }
}

fn browser_service_worker_owner() -> BrowserServiceWorkerOwner {
    if cfg!(test) || zero_runtime_config::enabled_when_true("ZERO_PRIVATE") {
        BrowserServiceWorkerOwner::new()
    } else {
        BrowserServiceWorkerOwner::with_persistence(zero_storage::default_service_worker_state_path())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct PendingIndexedDbNavigation {
    url: String,
    navigation_epoch: u64,
}

/// 解析 `zero-renderer` 可执行文件路径。
///
/// macOS `.app` 发布布局使用标准嵌套 Helper app；其他平台及本地构建保持
/// **`zero-renderer` 与 `zero-browser` 同目录**。
/// 查找顺序：
/// 1. `ZERO_RENDERER_PATH` 环境变量
/// 2. `CARGO_BIN_EXE_zero-renderer`（cargo test / cargo run 注入——测试环境 PATH 不含
///    `target/debug`，此前多进程测试全部静默回退单进程 worker，见 R3254 修复）
/// 3. macOS `ZeroBrowser Helper (Renderer).app`
/// 4. `std::env::current_exe()` 所在目录（含测试二进制 `target/debug/deps/` 上溯 `target/debug/`）
/// 5. `PATH`（系统级安装等兜底）
pub(crate) fn resolve_renderer_binary() -> Option<PathBuf> {
    if let Some(candidate) = zero_runtime_config::optional_path("ZERO_RENDERER_PATH") {
        if candidate.is_file() {
            return Some(candidate);
        }
        tracing::warn!("ZERO_RENDERER_PATH 指向的文件不存在: {}", candidate.display());
    }

    if let Ok(path) = std::env::var("CARGO_BIN_EXE_zero-renderer") {
        let candidate = PathBuf::from(path);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    if let Some(candidate) = renderer_binary_near_current_exe() {
        return Some(candidate);
    }

    // cargo test 测试二进制位于 `target/debug/deps/`——上溯到 `target/debug/`。
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
        && let Some(grandparent) = parent.parent()
    {
        let candidate = grandparent.join(renderer_binary_filename());
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    find_renderer_in_path()
}

fn renderer_candidates_near_executable(exe: &Path) -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    #[cfg(target_os = "macos")]
    if let Some(macos_dir) = exe.parent()
        && macos_dir.file_name().and_then(|name| name.to_str()) == Some("MacOS")
        && let Some(contents_dir) = macos_dir.parent()
        && contents_dir.file_name().and_then(|name| name.to_str()) == Some("Contents")
    {
        candidates.push(
            contents_dir
                .join("Frameworks")
                .join("ZeroBrowser Helper (Renderer).app")
                .join("Contents")
                .join("MacOS")
                .join("ZeroBrowser Helper (Renderer)"),
        );
    }

    if let Some(dir) = exe.parent() {
        candidates.push(dir.join(renderer_binary_filename()));
    }
    candidates
}

/// 在当前应用的 macOS Helper bundle 或可执行文件同目录查找 renderer。
fn renderer_binary_near_current_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    renderer_candidates_near_executable(&exe)
        .into_iter()
        .find(|candidate| candidate.is_file())
}

fn find_renderer_in_path() -> Option<PathBuf> {
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        let candidate = dir.join(renderer_binary_filename());
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// 多进程 Tab 后端。
pub struct ProcessTabBackend {
    manager: ProcessManager,
    tab_to_renderer: HashMap<TabId, u64>,
    renderer_bin: PathBuf,
    viewport: (u32, u32),
    device_scale_factor: f32,
    javascript_enabled: bool,
    /// 当前颜色方案（TabManager::new 透传保存；renderer 创建/认领后立即下发——
    /// SetColorScheme 变更广播有 dedup，启动时已生效的 scheme 不会重发，新
    /// renderer 初始恒 Light，暗色系统下不补发会让 loadHtml 页面亮色渲染）。
    color_scheme: PrefersColorSchemeValue,
    storage: Arc<Mutex<StorageManager>>,
    private_storage: Arc<Mutex<StorageManager>>,
    private_tabs: HashSet<TabId>,
    indexed_db_handlers: HashMap<u64, IndexedDbHandler>,
    indexed_db_connections: IndexedDbConnectionOwner,
    indexed_db_transactions: IndexedDbTransactionOwner,
    indexed_db_origins: HashMap<u64, String>,
    pending_indexed_db_navigations: HashMap<u64, PendingIndexedDbNavigation>,
    committed_document_urls: HashMap<u64, String>,
    committed_document_epochs: HashMap<u64, u64>,
    indexed_db_init_error: Option<String>,
    pending_loaded: Vec<(TabId, String, String)>,
    pending_errors: Vec<(TabId, String)>,
    /// FR-6：renderer 异常退出的 tab 事件（app 侧递增崩溃计数并落盘）。
    pending_renderer_crashes: Vec<TabId>,
    pending_tab_navigates: Vec<(TabId, TabNavigateRequestParams)>,
    /// T5/P10：页面 history 遍历请求（renderer HistoryTraverse——app 消费提交 shell 栈遍历）。
    pending_history_traverses: Vec<(TabId, i32)>,
    fetch_proxy: TabFetchProxy,
    service_worker_owner: BrowserServiceWorkerOwner,
    /// 异步 DOM 事件派发的回执（按 dispatch id 收集，由 TabManager 消费）。
    pending_dispatch_results: Vec<(u64, bool)>,
    /// 拖放输入回执（dnd-compat M3；遥测/调试用，主流程不阻塞在回执上）。
    pending_drag_results: Vec<(u64, DragInputResultParams)>,
    /// 页面焦点所有者变更（R3254-H1，由 TabManager 消费同步 event_targets）。
    pending_focus_changes: Vec<(TabId, FocusChangeInfo)>,
    /// 指针锁定镜像跃迁（pointerlock-compat M3 s3；s4 转发门/Esc 分支判据消费，
    /// Commit 3 仅排队——零产品行为变化）。
    pending_pointer_lock_changes: Vec<(TabId, PointerLockChangedParams)>,
    /// live renderer 自动化脚本回执（request id → tab + response）。
    pending_automation_responses: HashMap<u64, (TabId, AutomationResponse)>,
    /// 上一次轮询观察到的 compositor client 状态，用于只处理一次断线边沿。
    compositor_status: crate::compositor_client::CompositorStatus,
    /// Browser 窗口 GPU 渲染器是否可用（dma-buf 导入 vs RGBA 回退）。
    browser_gpu_present: bool,
    /// 待落盘的下载（Content-Disposition: attachment 或顶层文档导航的不可内联
    /// Content-Type 拦截；由 TabManager 转交 BrowserApp 消费——backend 不持有
    /// shell/settings）。
    pending_downloads: Vec<PendingAttachmentDownload>,
    /// 后台资源生命周期 M3：上次已通知可见性的前台 tab（poll 前后台差分基线）。None =
    /// 尚未通知任何 tab 可见（首 poll 对 active_tab 发 hidden=false）。
    visible_tab: Option<TabId>,
    /// T12 投机预热暖槽（单槽，非池）：未认领的备用 renderer 及其预热时刻。
    /// spare 未入 `tab_to_renderer` 前结构上不可达 tab 寻址（`renderer_mut` 走该表）。
    warm_spare: Option<(u64, Instant)>,
    /// T12：地址栏聚焦边沿影子（上一 tick 转发值；false→true 沿触发预热，单 shot）。
    warm_edge_prev_focused: bool,
    /// T12：本进程是否已有 spare 预热史（claim_miss 计数门——启动首 tab 冷启发生在
    /// 任何预热之前，不计入认领落空）。
    warm_spawned_any: bool,
    /// T_idle 暖槽闲置回收时限（构造时读 `ZEROWEB_WARM_RENDERER_IDLE_MS`，缺省 60s；
    /// 测试可覆写，不做完整配置面）。
    warm_idle_reap: Duration,
    /// R1 返修：claim 后延迟补位 pending（认领时刻起算）。pending 期间地址栏聚焦
    /// 边沿不触发 spawn，由 `warm_spare_poll_tick` 到点补位；补位发射即清除。
    warm_refill_pending_since: Option<Instant>,
    /// claim 后延迟补位时限（R1 返修，测试覆写用；缺省见 `WARM_REFILL_DELAY`）。
    warm_refill_delay: Duration,
    /// T13 S8：宿主 idle 谓词最近观测值（app 主循环 tick 注入；构造缺省 true =
    /// 无信号即闲置，T12 纯年龄判定语义不回归）。
    warm_idle_observed: bool,
    /// T13 S8：连续闲置起点（谓词与活动 recency 皆真时锚定，否则 None；spawn/补位
    /// 重锚——回收量测当前槽的连续闲置龄）。
    warm_idle_since: Option<Instant>,
    /// T13 S8：最近宿主活动时刻（导航/输入触达即戳；None = 进程尚无活动）。
    warm_last_activity: Option<Instant>,
    /// T13 S8 实验臂：闲置回收后到点自动重 arm（缺省关，`ZEROWEB_WARM_IDLE_REARM=1` 开）。
    warm_idle_rearm: bool,
}

/// 拦截到的附件下载（应用层落盘 + 下载管理器记账的输入）。
pub struct PendingAttachmentDownload {
    /// 发起下载的标签。
    pub tab_id: TabId,
    /// 下载 URL。
    pub url: String,
    /// 解析出的文件名（Content-Disposition filename= → URL 末段 → download.bin）。
    pub filename: String,
    /// 响应体（整包，本地代理模型下一次到达）。
    pub body: Vec<u8>,
}

#[cfg(test)]
thread_local! {
    static TEST_RENDERER_OUTBOUND: std::cell::RefCell<Vec<IpcMessageKind>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub fn take_test_renderer_outbound() -> Vec<IpcMessageKind> {
    TEST_RENDERER_OUTBOUND.with(|log| {
        let mut buf = log.borrow_mut();
        std::mem::take(&mut *buf)
    })
}

impl ProcessTabBackend {
    /// 暂存最新绘制帧，避免 UI 线程逐个转换 renderer 积压的完整页面快照。
    fn defer_latest_paint(latest_paint: &mut Option<IpcMessageKind>, kind: IpcMessageKind) -> Option<IpcMessageKind> {
        if matches!(
            &kind,
            IpcMessageKind::ViewPainted(_) | IpcMessageKind::CompositorFrame { .. }
        ) {
            *latest_paint = Some(kind);
            None
        } else {
            Some(kind)
        }
    }

    /// 创建多进程后端。缺失的 renderer binary 会在创建 tab 时作为启动错误报告。
    pub fn try_new(color_scheme: PrefersColorSchemeValue) -> Self {
        let renderer_bin = resolve_renderer_binary().unwrap_or_else(|| PathBuf::from(renderer_binary_filename()));
        tracing::info!("Multi-process renderer binary: {}", renderer_bin.display());
        Self::with_renderer_bin_and_service_worker_owner(renderer_bin, color_scheme, browser_service_worker_owner())
    }

    fn with_renderer_bin(renderer_bin: PathBuf) -> Self {
        // 测试构造（unused-renderer 桩）：颜色方案缺省 Light，测试可直接覆写。
        Self::with_renderer_bin_and_service_worker_owner(
            renderer_bin,
            PrefersColorSchemeValue::Light,
            browser_service_worker_owner(),
        )
    }

    #[cfg(test)]
    fn with_renderer_bin_and_service_worker_persistence(renderer_bin: PathBuf, path: PathBuf) -> Self {
        Self::with_renderer_bin_and_service_worker_owner(
            renderer_bin,
            PrefersColorSchemeValue::Light,
            BrowserServiceWorkerOwner::with_persistence(path),
        )
    }

    fn with_renderer_bin_and_service_worker_owner(
        renderer_bin: PathBuf,
        color_scheme: PrefersColorSchemeValue,
        service_worker_owner: BrowserServiceWorkerOwner,
    ) -> Self {
        let storage = browser_storage_manager();
        let (storage, storage_error) = match storage {
            Ok(storage) => (storage, None),
            Err(error) => (StorageManager::new(), Some(error.to_string())),
        };
        let storage = Arc::new(Mutex::new(storage));
        Self {
            manager: ProcessManager::new(renderer_bin.to_string_lossy().as_ref()),
            tab_to_renderer: HashMap::new(),
            renderer_bin,
            viewport: (800, 600),
            device_scale_factor: 1.0,
            javascript_enabled: true,
            color_scheme,
            storage,
            private_storage: Arc::new(Mutex::new(StorageManager::new())),
            private_tabs: HashSet::new(),
            indexed_db_handlers: HashMap::new(),
            indexed_db_connections: IndexedDbConnectionOwner::default(),
            indexed_db_transactions: IndexedDbTransactionOwner::default(),
            indexed_db_origins: HashMap::new(),
            pending_indexed_db_navigations: HashMap::new(),
            committed_document_urls: HashMap::new(),
            committed_document_epochs: HashMap::new(),
            indexed_db_init_error: storage_error,
            pending_loaded: Vec::new(),
            pending_errors: Vec::new(),
            pending_renderer_crashes: Vec::new(),
            pending_tab_navigates: Vec::new(),
            pending_history_traverses: Vec::new(),
            fetch_proxy: TabFetchProxy::new(),
            service_worker_owner,
            pending_dispatch_results: Vec::new(),
            pending_drag_results: Vec::new(),
            pending_focus_changes: Vec::new(),
            pending_pointer_lock_changes: Vec::new(),
            pending_automation_responses: HashMap::new(),
            compositor_status: crate::compositor_client::status(),
            browser_gpu_present: false,
            pending_downloads: Vec::new(),
            visible_tab: None,
            warm_spare: None,
            warm_edge_prev_focused: false,
            warm_spawned_any: false,
            warm_idle_reap: Self::warm_idle_reap_from_env(),
            warm_refill_pending_since: None,
            warm_refill_delay: Self::WARM_REFILL_DELAY,
            warm_idle_observed: true,
            warm_idle_since: Some(Instant::now()),
            warm_last_activity: None,
            warm_idle_rearm: zero_runtime_config::enabled_when_true("ZEROWEB_WARM_IDLE_REARM"),
        }
    }

    /// T_idle 暖槽闲置回收时限：`ZEROWEB_WARM_RENDERER_IDLE_MS`（毫秒，测试覆写用），
    /// 缺省 60s（设计 §3「预热后长时间不开标签」）。
    fn warm_idle_reap_from_env() -> Duration {
        Duration::from_millis(zero_runtime_config::positive_usize("ZEROWEB_WARM_RENDERER_IDLE_MS", 60_000) as u64)
    }

    /// 更新 Browser GPU 呈现是否可用（影响 compositor dma-buf 导入 vs RGBA 回退）。
    pub fn set_browser_gpu_present(&mut self, present: bool) {
        self.browser_gpu_present = present;
    }

    fn enters_compositor_fallback(
        previous: crate::compositor_client::CompositorStatus,
        current: crate::compositor_client::CompositorStatus,
    ) -> bool {
        matches!(
            previous,
            crate::compositor_client::CompositorStatus::Starting | crate::compositor_client::CompositorStatus::Healthy
        ) && current == crate::compositor_client::CompositorStatus::Disconnected
    }

    fn observe_compositor_status(
        &mut self,
        snapshots: &mut HashMap<TabId, TabSnapshot>,
        snapshot_seq: &mut HashMap<TabId, u64>,
    ) -> bool {
        let current = crate::compositor_client::status();
        self.observe_compositor_status_value(current, snapshots, snapshot_seq)
    }

    fn observe_compositor_status_value(
        &mut self,
        current: crate::compositor_client::CompositorStatus,
        snapshots: &mut HashMap<TabId, TabSnapshot>,
        snapshot_seq: &mut HashMap<TabId, u64>,
    ) -> bool {
        let fallback = Self::enters_compositor_fallback(self.compositor_status, current);
        self.compositor_status = current;
        if !fallback {
            return false;
        }

        for (tab_id, snapshot) in snapshots {
            snapshot.clear_compositor_state();
            *snapshot_seq.entry(*tab_id).or_insert(0) += 1;
        }
        let tabs: Vec<TabId> = self.tab_to_renderer.keys().copied().collect();
        for tab_id in tabs {
            self.send_to_renderer(tab_id, IpcMessageKind::SetFramePublishMode(FramePublishMode::Legacy));
            self.send_to_renderer(tab_id, IpcMessageKind::RequestFrame);
        }
        tracing::warn!("Compositor disconnected; switched isolated renderers to legacy frame publishing");
        true
    }

    fn send_fetch_response_now(
        &mut self,
        tab_id: TabId,
        request_id: u64,
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    ) {
        if let Some(renderer) = self.renderer_mut(tab_id) {
            if let Err(e) = renderer.send_fetch_response(request_id, status, headers, body) {
                tracing::warn!("FetchResponse send failed tab {}: {e}", tab_id.0);
            }
        } else {
            tracing::warn!("FetchResponse dropped: no renderer for tab {}", tab_id.0);
        }
    }

    fn renderer_mut(&mut self, tab_id: TabId) -> Option<&mut RendererHandle> {
        let id = self.tab_to_renderer.get(&tab_id).copied()?;
        self.manager.get_renderer(id)
    }

    fn tab_for_renderer(&self, rid: u64) -> Option<TabId> {
        self.tab_to_renderer.iter().find(|(_, r)| **r == rid).map(|(t, _)| *t)
    }

    fn apply_inbound_message(
        tab_id: TabId,
        snap: &mut TabSnapshot,
        kind: IpcMessageKind,
        snapshot_seq: &mut HashMap<TabId, u64>,
        pending_loaded: &mut Vec<(TabId, String, String)>,
        pending_errors: &mut Vec<(TabId, String)>,
        pending_tab_navigates: &mut Vec<(TabId, TabNavigateRequestParams)>,
    ) {
        match kind {
            IpcMessageKind::TabNavigateRequest(params) => {
                // T62-D1：渲染端 zero:// GET 导航转交浏览器装载（同单进程
                // pending_navigations 语义；来源门禁在 app 消费侧以 initiator 裁决）。
                pending_tab_navigates.push((tab_id, params));
            }
            IpcMessageKind::TitleChanged(title) => {
                if std::env::var("ZERO_BROWSER_PRODUCT_SMOKE").as_deref() == Ok("1") {
                    tracing::info!(
                        "SMOKE_EVENT component=browser event=title_changed tab={} length={}",
                        tab_id.0,
                        title.len()
                    );
                }
                if snap.title.as_deref() != Some(title.as_str()) {
                    snap.title = Some(title);
                    snap.title_dirty = true;
                }
            }
            IpcMessageKind::LoadComplete => {
                // loading 结束与 paint 提交仅由 ViewPainted / LoadFailed 驱动。
            }
            IpcMessageKind::LoadFailed(err) => {
                snap.loading = false;
                pending_errors.push((tab_id, err.clone()));
                tracing::warn!("Renderer load failed: {err}");
            }
            IpcMessageKind::UrlChanged(url) => snap.url = Some(url),
            IpcMessageKind::ViewPainted(params) => {
                if params.navigation_epoch != snap.navigation_epoch {
                    tracing::debug!(
                        "忽略 stale ViewPainted tab {} epoch {} != {}",
                        tab_id.0,
                        params.navigation_epoch,
                        snap.navigation_epoch
                    );
                    return;
                }
                if std::env::var("ZERO_BROWSER_PRODUCT_SMOKE").as_deref() == Ok("1") {
                    tracing::info!(
                        "SMOKE_EVENT component=browser event=legacy_view_painted tab={} epoch={}",
                        tab_id.0,
                        params.navigation_epoch
                    );
                }
                crate::paint_ipc::apply_paint_snapshot(snap, *params);
                // 性能门禁优化 S1（2026-08-08）：快照到达 = 页面内容变更 →
                // 递增快照序号，滚动 blit 据此失效保留帧缓冲
                *snapshot_seq.entry(tab_id).or_insert(0) += 1;
                // 首帧绘制到达即可结束 loading（脚本预取/执行可能仍在进行）。
                if snap.loading {
                    snap.loading = false;
                    let title = snap.title.clone().unwrap_or_else(|| "页面".to_string());
                    let url = snap.url.clone().unwrap_or_default();
                    pending_loaded.push((tab_id, title, url));
                }
            }
            IpcMessageKind::ImagePayloadBatch {
                surface_id,
                navigation_epoch,
                payloads,
            } => {
                // P100：拆批图片像素先于帧到达；epoch 过期批随帧一起失效（同
                // ViewPainted 规则）。缓存按 key 注入、幂等，批重复或先于/后于
                // 帧到达均无害。
                if navigation_epoch != snap.navigation_epoch {
                    tracing::debug!(
                        "忽略 stale ImagePayloadBatch tab {} epoch {} != {} n={}",
                        tab_id.0,
                        navigation_epoch,
                        snap.navigation_epoch,
                        payloads.len()
                    );
                    return;
                }
                // P100 返修（F1）：compositor 发布模式下批带 surface_id，中继给
                // compositor 进程——其 surface.image_cache 只认帧内 image_payloads，
                // 帧载荷已被置空，不中继则超限页在 compositor 呈现路径全部图片空白。
                // 中继与帧走同一 FIFO（批先于帧上线），过期批已在此拦截。
                // 克隆仅发生在超限页（>48MiB）路径，换取 TabSnapshot 缓存与
                // compositor 双消费端各自持有像素。
                if let Some(surface_id) = surface_id {
                    crate::compositor_client::forward_image_batch(surface_id, navigation_epoch, payloads.clone());
                }
                for payload in payloads {
                    if let Ok(data) = ImageData::from_rgba(payload.rgba, payload.width, payload.height) {
                        snap.image_cache.insert_with_key(ImageKey::new(payload.image_key), data);
                    }
                }
            }
            IpcMessageKind::CompositorFrame {
                surface_id,
                navigation_epoch,
                frame_id,
                paint,
            } => {
                if crate::compositor_client::status() == crate::compositor_client::CompositorStatus::Disconnected {
                    return;
                }
                if paint.navigation_epoch != navigation_epoch {
                    tracing::warn!(
                        "忽略 compositor frame tab {}: envelope epoch {} != paint epoch {}",
                        tab_id.0,
                        navigation_epoch,
                        paint.navigation_epoch
                    );
                    return;
                }
                let submission = CompositorSubmission {
                    surface_id,
                    navigation_epoch,
                    frame_id,
                };
                if !snap.record_compositor_submission(submission) {
                    tracing::debug!(
                        "忽略 stale compositor frame tab {} surface {} epoch {} frame {}",
                        tab_id.0,
                        surface_id,
                        navigation_epoch,
                        frame_id
                    );
                    return;
                }
                // compositor 模式同时解码全文档图元到 last_render：compositor 回读位图
                // 仅覆盖未滚动视口（位图平移超一帧高度即空白），滚动时显示侧回落
                // 图元平移路径（app_render），任意滚动量渲染正确内容。
                crate::paint_ipc::apply_paint_snapshot(snap, (*paint).clone());
                crate::compositor_client::forward_frame(surface_id, navigation_epoch, frame_id, *paint);
            }
            IpcMessageKind::CompositorAnimationState(params) => {
                // M2-S1c：动画声明状态中继给 compositor（fire-and-forget，无回执；
                // stale epoch / 代际由 compositor 最新生效语义裁决）。
                // M4 GUI 腿轮：可见性恢复方向的声明重现不产生新 frame 代（renderer
                // 翻转边界刷新走发送单点、无帧事务）——snapshot flag 已落 false 时
                // keep-alive 探测以「每新提交 frame 代一次」为前置不会自发再开，
                // 重新活跃的声明无 Get 采样源（M3 自举死锁第二变体：恢复段动画链
                // 不重建）。非空声明到达即重臂探测一次；flag 仍以 Get 响应采样为
                // 唯一产生源，此处只重开探测机会，语义不变。
                if !params.declarations.is_empty()
                    && !snap.compositor_animations_active
                    && snap
                        .compositor_submission
                        .as_ref()
                        .is_some_and(|submission| submission.surface_id == params.surface_id)
                {
                    snap.compositor_anim_probe_frame = None;
                }
                crate::compositor_client::forward_animation_state(params);
            }
            IpcMessageKind::CompositorPatchRegister {
                surface_id,
                navigation_epoch,
                patch_id,
                x,
                y,
                width,
                height,
            } => {
                // M3-S1c：worker patch 注册中继（fire-and-forget）；置 patch 存活
                // 标志驱动帧轮询（主线程阻塞期无新帧，靠 Get 拉贴片呈现）。
                crate::compositor_client::forward_patch_register(
                    surface_id,
                    navigation_epoch,
                    patch_id,
                    x,
                    y,
                    width,
                    height,
                );
                snap.compositor_patches_active = true;
            }
            IpcMessageKind::CompositorPatchUpdate {
                surface_id,
                navigation_epoch,
                patch_id,
                width,
                height,
                rgba,
            } => {
                crate::compositor_client::forward_patch_update(
                    surface_id,
                    navigation_epoch,
                    patch_id,
                    width,
                    height,
                    rgba,
                );
            }
            IpcMessageKind::CompositorPatchDestroy {
                surface_id,
                navigation_epoch,
                patch_id,
            } => {
                // terminate/close：patch 定格（compositor detached）——轮询可停。
                crate::compositor_client::forward_patch_destroy(surface_id, navigation_epoch, patch_id);
                snap.compositor_patches_active = false;
            }
            _ => {}
        }
    }

    fn poll_compositor_frames(
        snapshots: &mut HashMap<TabId, TabSnapshot>,
        snapshot_seq: &mut HashMap<TabId, u64>,
        pending_loaded: &mut Vec<(TabId, String, String)>,
        pending_settled: &mut Vec<TabId>,
        browser_gpu_present: bool,
    ) -> bool {
        #[cfg(not(target_os = "linux"))]
        let _ = browser_gpu_present;

        let mut changed = false;
        for (tab_id, snap) in snapshots {
            let Some(submission) = snap.compositor_submission else {
                continue;
            };
            // M2-S1d：动画活跃期间每 tick 主动请求 compositor 重采样出帧
            //（renderer 主线程被阻塞时无新提交，靠该 Get 保持帧推进）；响应
            // 经完成帧缓存下一 tick 采纳，待处理 Get 同 surface 原地替换不堆积。
            // DC-2/M3：animations_active 的唯一产生源是 Get 响应采样，而常态 Get
            // 的唯一发起方 keep-alive 又以该标志为前置——自举死锁（M1 基线 compgui
            // 腿 30s 恒 2 帧）。每个新提交 frame 代探测一次：响应 active=true 由
            // 既有 keep-alive 接管持续采样，false 则本代止步、下一提交代重开。
            // flag 关（renderer 导出侧同门控）零探测；静态页每发布代至多一 Get，
            // 无动画时 compositor 不重光栅仅回元数据。
            let anim_probe = zero_protocol::compositor_animations_enabled()
                && !snap.compositor_animations_active
                && snap.compositor_anim_probe_frame != Some(submission.frame_id);
            if snap.compositor_animations_active || snap.compositor_patches_active || anim_probe {
                if anim_probe {
                    snap.compositor_anim_probe_frame = Some(submission.frame_id);
                }
                // M2-S1e：keep-alive 触发记 debug——空洞期「有心跳无此行」=tick 活而
                // flag 假；「有心跳有此行无 compositor Get」=worker 未排空。
                tracing::debug!(
                    "browser: tab {} keep-alive GetFrame frame={}",
                    tab_id.0,
                    submission.frame_id
                );
                crate::compositor_client::request_frame(
                    submission.surface_id,
                    submission.navigation_epoch,
                    submission.frame_id,
                );
            }
            let Some(frame) = crate::compositor_client::get_frame(
                submission.surface_id,
                submission.navigation_epoch,
                submission.frame_id,
            ) else {
                continue;
            };
            if *crate::app::RESIZE_TRACE {
                crate::app::resize_trace(
                    "browser",
                    format!(
                        "adopt compositor frame surface={} epoch={} frame={} {}x{}",
                        frame.surface_id, frame.navigation_epoch, frame.frame_id, frame.width, frame.height
                    ),
                );
            }
            let completed = CompositorSubmission {
                surface_id: frame.surface_id,
                navigation_epoch: frame.navigation_epoch,
                frame_id: frame.frame_id,
            };
            let animations_active = frame.animations_active;
            #[cfg(target_os = "linux")]
            let committed = if let Some(dmabuf) = frame.dmabuf {
                let use_gpu_import = zero_protocol::browser_gpu_dmabuf_import_enabled() && browser_gpu_present;
                if use_gpu_import {
                    use zero_render_foundation::gpu::{ExportedGpuFrame, map_linear_rgba};
                    // CPU 影子供 headless GPU 捕获渲染器回退绘制（无导入纹理）；
                    // 窗口渲染仍走 compositor_import。fd 经 try_clone 供映射用，
                    // 原 fd 仍交给 pending 导入；映射失败仅损失捕获保底。
                    let shadow = dmabuf.fd.try_clone().ok().and_then(|fd| {
                        let export = ExportedGpuFrame {
                            fd,
                            width: frame.width,
                            height: frame.height,
                            stride: dmabuf.stride,
                            drm_fourcc: dmabuf.drm_fourcc,
                            drm_modifier: dmabuf.drm_modifier,
                            sync_fd: None,
                        };
                        map_linear_rgba(&export).ok()
                    });
                    snap.commit_compositor_dmabuf(
                        completed,
                        frame.width,
                        frame.height,
                        frame.scroll_x,
                        frame.scroll_y,
                        crate::tab_snapshot::CompositorDmabufPending {
                            fd: dmabuf.fd,
                            width: frame.width,
                            height: frame.height,
                            stride: dmabuf.stride,
                            drm_fourcc: dmabuf.drm_fourcc,
                            drm_modifier: dmabuf.drm_modifier,
                        },
                        shadow,
                    )
                } else {
                    use zero_render_foundation::gpu::{ExportedGpuFrame, map_linear_rgba};
                    let export = ExportedGpuFrame {
                        fd: dmabuf.fd,
                        width: frame.width,
                        height: frame.height,
                        stride: dmabuf.stride,
                        drm_fourcc: dmabuf.drm_fourcc,
                        drm_modifier: dmabuf.drm_modifier,
                        sync_fd: None,
                    };
                    match map_linear_rgba(&export) {
                        Ok(rgba) => snap.commit_compositor_frame(
                            completed,
                            frame.width,
                            frame.height,
                            rgba,
                            frame.scroll_x,
                            frame.scroll_y,
                        ),
                        Err(error) => {
                            tracing::warn!("compositor dma-buf RGBA 回退失败: {error}");
                            false
                        }
                    }
                }
            } else {
                snap.commit_compositor_frame(
                    completed,
                    frame.width,
                    frame.height,
                    frame.rgba,
                    frame.scroll_x,
                    frame.scroll_y,
                )
            };
            #[cfg(not(target_os = "linux"))]
            let committed = snap.commit_compositor_frame(
                completed,
                frame.width,
                frame.height,
                frame.rgba,
                frame.scroll_x,
                frame.scroll_y,
            );
            if !committed {
                tracing::debug!(
                    "忽略 stale compositor result tab {} surface {} epoch {} frame {}",
                    tab_id.0,
                    frame.surface_id,
                    frame.navigation_epoch,
                    frame.frame_id
                );
                continue;
            }
            *snapshot_seq.entry(*tab_id).or_insert(0) += 1;
            // M2-S1d：帧轮询保持开关跟随最新采纳帧（全部动画结束后回落事件驱动）。
            // M2-S1e：翻转时刻记 debug——false 翻转会停 16ms keep-alive，是负载窗
            // 帧断续的浏览器侧信号（上游原因见 renderer 声明清理/compositor 采样日志）。
            if snap.compositor_animations_active != animations_active {
                tracing::debug!(
                    "browser: tab {} compositor_animations_active {} -> {}（frame {}）",
                    tab_id.0,
                    snap.compositor_animations_active,
                    animations_active,
                    frame.frame_id
                );
                // M2-S2b：真→假翻转 = 全部合成动画落定——登记待唤醒（调用方
                // `NotifyAnimationsSettled` 通知 renderer 复查派发 animationend；
                // renderer 幂等；flag 关恒假无翻转零消息，S2 FR-9）。
                if snap.compositor_animations_active && !animations_active {
                    pending_settled.push(*tab_id);
                }
            }
            snap.compositor_animations_active = animations_active;
            #[cfg(target_os = "linux")]
            if std::env::var("ZERO_BROWSER_PRODUCT_SMOKE").as_deref() == Ok("1") {
                let gpu_direct = snap.compositor_frame.as_ref().is_some_and(|f| f.gpu_direct);
                if gpu_direct {
                    tracing::info!(
                        "SMOKE_EVENT component=browser event=compositor_dmabuf_adopted tab={} surface={} epoch={} frame={}",
                        tab_id.0,
                        frame.surface_id,
                        frame.navigation_epoch,
                        frame.frame_id
                    );
                } else {
                    tracing::info!(
                        "SMOKE_EVENT component=browser event=compositor_bitmap_adopted tab={} surface={} epoch={} frame={}",
                        tab_id.0,
                        frame.surface_id,
                        frame.navigation_epoch,
                        frame.frame_id
                    );
                }
            }
            #[cfg(not(target_os = "linux"))]
            if std::env::var("ZERO_BROWSER_PRODUCT_SMOKE").as_deref() == Ok("1") {
                tracing::info!(
                    "SMOKE_EVENT component=browser event=compositor_bitmap_adopted tab={} surface={} epoch={} frame={}",
                    tab_id.0,
                    frame.surface_id,
                    frame.navigation_epoch,
                    frame.frame_id
                );
            }
            changed = true;
            if snap.loading {
                snap.loading = false;
                let title = snap.title.clone().unwrap_or_else(|| "页面".to_string());
                let url = snap.url.clone().unwrap_or_default();
                pending_loaded.push((*tab_id, title, url));
            }
        }
        changed
    }

    fn poll_compositor_present_frames(
        snapshots: &mut HashMap<TabId, TabSnapshot>,
        snapshot_seq: &mut HashMap<TabId, u64>,
    ) -> bool {
        if !crate::compositor_client::present_enabled() {
            return false;
        }
        let mut changed = false;
        for (tab_id, snap) in snapshots {
            let Some(page) = snap.compositor_frame.as_ref() else {
                continue;
            };
            let Some((width, height, rgba)) = crate::compositor_client::take_present_frame(page.surface_id) else {
                continue;
            };
            if !snap.commit_compositor_present_frame(page.surface_id, width, height, rgba) {
                continue;
            }
            *snapshot_seq.entry(*tab_id).or_insert(0) += 1;
            changed = true;
        }
        changed
    }

    fn handle_fetch_request(&mut self, tab_id: TabId, params: FetchParams) {
        if !Self::may_dispatch_service_worker_fetch(&params) {
            self.fetch_proxy.enqueue(tab_id, &params);
            return;
        }
        let Some(renderer_id) = self.tab_to_renderer.get(&tab_id).copied() else {
            self.fetch_proxy.enqueue(tab_id, &params);
            return;
        };
        let authority = self.committed_document_urls.get(&renderer_id).cloned();
        let client_id = self.service_worker_client_id(renderer_id);
        match self.service_worker_owner.begin_page_fetch(
            tab_id,
            self.private_tabs.contains(&tab_id),
            authority.as_deref(),
            &client_id,
            params,
        ) {
            ServiceWorkerPageFetchDisposition::Dispatched => {}
            ServiceWorkerPageFetchDisposition::PassThrough(params) => {
                self.fetch_proxy.enqueue(tab_id, &params);
            }
        }
    }

    fn may_dispatch_service_worker_fetch(params: &FetchParams) -> bool {
        if params.method.eq_ignore_ascii_case("DNS-PREFETCH") {
            return false;
        }
        if params
            .headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("x-zero-stream-image") && value == "1")
        {
            return false;
        }
        matches!(
            params.method.to_ascii_uppercase().as_str(),
            "GET" | "POST" | "PUT" | "DELETE" | "PATCH" | "HEAD" | "OPTIONS"
        )
    }

    fn update_pending_indexed_db_navigation_from_fetch(&mut self, tab_id: TabId, headers: &[(String, String)]) {
        let is_document = headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("x-zero-resource-type") && value == "document");
        let final_url = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("x-zero-final-url"))
            .map(|(_, value)| value);
        if is_document
            && let Some(final_url) = final_url
            && let Some(renderer_id) = self.tab_to_renderer.get(&tab_id)
            && let Some(pending) = self.pending_indexed_db_navigations.get_mut(renderer_id)
        {
            pending.url.clone_from(final_url);
        }
    }

    fn drain_pending_fetches(&mut self) {
        for item in self.fetch_proxy.drain() {
            self.update_pending_indexed_db_navigation_from_fetch(item.tab_id, &item.headers);
            self.deliver_fetch_or_download(item);
        }
    }

    /// 附件/不可内联文档响应拦截落盘，其余原样回传 renderer。网络响应与 SW
    /// respondWith 的页面 fetch 共用此路由，避免同一导航因是否经过 SW 产生两种结局。
    fn deliver_fetch_or_download(&mut self, item: crate::fetch_proxy::CompletedFetch) {
        if let Some(download) = Self::take_attachment_download(&item) {
            // 附件响应不进渲染管线：拦截落盘，给 renderer 一个良性占位页
            // （多进程边界内 browser 侧可独决，不外溢 net/renderer crate）。
            self.pending_downloads.push(download);
            let stub_headers = vec![("Content-Type".to_string(), "text/html; charset=utf-8".to_string())];
            let stub_body = b"<!DOCTYPE html><title>Downloaded</title>".to_vec();
            self.send_fetch_response_now(item.tab_id, item.request_id, item.status, stub_headers, stub_body);
            return;
        }
        self.send_fetch_response_now(item.tab_id, item.request_id, item.status, item.headers, item.body);
    }

    /// 完成的响应 → 待下载条目。两条并行路由共用同一落盘管线（附件与不可内联
    /// Content-Type）：
    /// 1. Content-Disposition: attachment——HTML 标准导航处理的「Handle as a download」
    ///    步骤，该分支文档保持 null 不渲染
    ///    （https://html.spec.whatwg.org/multipage/browsing-the-web.html#navigation-as-a-download）；
    /// 2. 顶层文档导航 + 2xx + Content-Type 不可内联渲染——非 attachment 响应由 UA
    ///    裁量渲染或移交外部处理（同算法「loading a document … e.g., when handing-off
    ///    to external software」，https://html.spec.whatwg.org/multipage/browsing-the-web.html#populating-a-session-history-entry），
    ///    浏览器无渲染能力的类型以下载呈现。
    fn take_attachment_download(item: &crate::fetch_proxy::CompletedFetch) -> Option<PendingAttachmentDownload> {
        let disposition = item
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-disposition"))
            .map(|(_, value)| value.trim().to_string());
        let is_attachment = disposition
            .as_deref()
            .is_some_and(|value| value.to_ascii_lowercase().starts_with("attachment"));
        if !is_attachment && !Self::is_document_download_response(item) {
            return None;
        }
        // 成功路径的响应已带 X-Zero-Final-URL（fetch_proxy 推入）。
        let url = item
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("x-zero-final-url"))
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        let filename = parse_attachment_filename(disposition.as_deref().unwrap_or(""), &url);
        Some(PendingAttachmentDownload {
            tab_id: item.tab_id,
            url,
            filename,
            body: item.body.clone(),
        })
    }

    /// 顶层文档导航的响应是否因 Content-Type 走下载：仅限 document 资源类型
    /// （fetch_proxy 为每个完成响应推入 X-Zero-Resource-Type，且已先剥离服务器
    /// 可伪造的同名实例——列表中的实例均为浏览器写入，`any()` 判定不受外部
    /// 响应头伪造影响）+ 2xx；页面内 fetch()/子资源不受影响。Content-Type 缺失时
    /// 保守保持渲染路径——fetch 规范「extract a MIME type」对无 Content-Type 头
    /// 返回 null
    /// （https://fetch.spec.whatwg.org/#concept-header-extract-mime-type）；
    /// 未实现 MIME sniffing（https://mimesniff.spec.whatwg.org/），不扩大拦截。
    fn is_document_download_response(item: &crate::fetch_proxy::CompletedFetch) -> bool {
        if !(200..300).contains(&item.status) {
            return false;
        }
        let is_document = item
            .headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("x-zero-resource-type") && value == "document");
        if !is_document {
            return false;
        }
        let Some(raw) = item
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map(|(_, value)| value.trim())
        else {
            return false;
        };
        // 媒体类型 essence：';' 之前的部分，大小写不敏感（参数如 charset 忽略）。
        let essence = raw.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
        !is_inline_renderable_content_type(&essence)
    }

    /// 取出待落盘的附件下载（TabManager 转交 BrowserApp 消费）。
    pub fn take_pending_downloads(&mut self) -> Vec<PendingAttachmentDownload> {
        std::mem::take(&mut self.pending_downloads)
    }

    fn handle_service_worker_request(
        &mut self,
        tab_id: TabId,
        renderer_id: u64,
        request_id: u64,
        mut params: ServiceWorkerRequestParams,
    ) {
        let authority = self.committed_document_urls.get(&renderer_id).cloned();
        let client_id = self.service_worker_client_id(renderer_id);
        self.normalize_service_worker_window_client_ids(renderer_id, &mut params);
        let disposition = self.service_worker_owner.begin_request_for_client(
            tab_id,
            self.private_tabs.contains(&tab_id),
            request_id,
            authority.as_deref(),
            &client_id,
            params,
        );
        match disposition {
            ServiceWorkerRequestDisposition::Respond(response) => {
                self.send_service_worker_response_now(response);
            }
            ServiceWorkerRequestDisposition::Fetch(plan) => {
                let receiver = self.fetch_proxy.fetch_service_worker_script(
                    plan.tab_id(),
                    plan.script_url(),
                    plan.bypass_cache(),
                    ServiceWorkerScriptRequestMode::SameOrigin,
                    true,
                );
                self.service_worker_owner.attach_fetch(plan, receiver);
            }
        }
    }

    fn service_worker_client_id(&self, renderer_id: u64) -> String {
        format!(
            "{}:{}",
            renderer_id,
            self.committed_document_epochs.get(&renderer_id).copied().unwrap_or(0)
        )
    }

    fn service_worker_child_client_id(&self, renderer_id: u64, client_id: &str) -> String {
        if client_id.is_empty() {
            return String::new();
        }
        format!("{}:{client_id}", self.service_worker_client_id(renderer_id))
    }

    fn normalize_service_worker_window_client_ids(&self, renderer_id: u64, params: &mut ServiceWorkerRequestParams) {
        match &mut params.operation {
            ServiceWorkerOperation::ObserveWindowClient { client_id, .. }
            | ServiceWorkerOperation::RemoveWindowClient { client_id } => {
                *client_id = self.service_worker_child_client_id(renderer_id, client_id);
            }
            _ => {}
        }
    }

    fn drain_service_worker_responses(&mut self) {
        for response in self.service_worker_owner.poll() {
            self.send_service_worker_response_now(response);
        }
        self.drain_service_worker_page_fetches();
        for plan in self.service_worker_owner.take_update_fetch_plans() {
            let receiver = self.fetch_proxy.fetch_service_worker_script(
                plan.tab_id(),
                plan.script_url(),
                plan.bypass_cache(),
                ServiceWorkerScriptRequestMode::SameOrigin,
                true,
            );
            self.service_worker_owner.attach_fetch(plan, receiver);
        }
        for plan in self.service_worker_owner.take_import_fetch_plans() {
            let tab_id = plan.tab_id();
            let bypass_cache = plan.bypass_cache();
            let request_mode = if plan.is_module() {
                ServiceWorkerScriptRequestMode::Cors
            } else {
                ServiceWorkerScriptRequestMode::NoCors
            };
            let receivers = plan
                .urls()
                .iter()
                .map(|url| {
                    self.fetch_proxy
                        .fetch_service_worker_script(tab_id, url, bypass_cache, request_mode, false)
                })
                .collect();
            self.service_worker_owner.attach_import_fetches(plan, receivers);
        }
        for plan in self.service_worker_owner.take_worker_fetch_plans() {
            let receiver = self
                .fetch_proxy
                .fetch_service_worker_request(plan.tab_id(), plan.request());
            self.service_worker_owner.attach_worker_fetch(plan, receiver);
        }
    }

    fn drain_service_worker_page_fetches(&mut self) {
        for completed in self.service_worker_owner.take_completed_page_fetches() {
            match completed {
                CompletedServiceWorkerPageFetch::Respond {
                    tab_id,
                    request_id,
                    status,
                    headers,
                    body,
                } => {
                    self.update_pending_indexed_db_navigation_from_fetch(tab_id, &headers);
                    // SW 响应头已由 owner 剥离伪造的内部头并重推真实资源类型，
                    // 与网络响应同走附件/不可内联文档路由。
                    self.deliver_fetch_or_download(crate::fetch_proxy::CompletedFetch {
                        tab_id,
                        request_id,
                        status,
                        headers,
                        body,
                    });
                }
                CompletedServiceWorkerPageFetch::PassThrough { tab_id, params } => {
                    self.fetch_proxy.enqueue(tab_id, &params);
                }
            }
        }
    }

    /// 下发 SW 托管命令到宿主 renderer（求值/生命周期/停止在 renderer 进程执行）。
    fn drain_service_worker_host_commands(&mut self) {
        for outgoing in self.service_worker_owner.take_host_commands() {
            let Some(renderer) = self.renderer_mut(outgoing.tab_id) else {
                continue;
            };
            if let Err(error) = renderer.send(IpcMessage {
                id: outgoing.params.registration_id,
                kind: IpcMessageKind::ServiceWorkerHostCommand(outgoing.params),
            }) {
                tracing::warn!(
                    "ServiceWorkerHostCommand send failed tab {}: {error}",
                    outgoing.tab_id.0
                );
            }
        }
    }

    fn send_service_worker_response_now(&mut self, response: CompletedServiceWorkerResponse) {
        let Some(renderer) = self.renderer_mut(response.tab_id) else {
            return;
        };
        if let Err(error) = renderer.send(IpcMessage {
            id: response.request_id,
            kind: IpcMessageKind::ServiceWorkerResponse(response.params),
        }) {
            tracing::warn!("ServiceWorkerResponse send failed tab {}: {error}", response.tab_id.0);
        }
    }

    /// 导航并在本线程轮询 IPC，直到该 Tab 加载完成/失败或超时（测试/同步场景用）。
    ///
    /// 正常运行时由事件循环 `poll` 驱动 fetch 代理；勿在主/UI 线程调用以免阻塞 winit。
    pub fn navigate_and_service(&mut self, tab_id: TabId, url: &str, snapshots: &mut HashMap<TabId, TabSnapshot>) {
        let epoch = snapshots.get(&tab_id).map(|s| s.navigation_epoch).unwrap_or(0);
        self.navigate(tab_id, url, epoch);
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            // 测试/同步辅助路径：快照序号用临时 map（不影响运行期 blit 失效判定）
            self.poll(snapshots, &mut HashMap::new(), Some(tab_id), true);
            if self.pending_loaded.iter().any(|(t, _, _)| *t == tab_id)
                || self.pending_errors.iter().any(|(t, _)| *t == tab_id)
            {
                return;
            }
            if Instant::now() >= deadline {
                tracing::warn!("navigate_and_service timeout tab {} url {url}", tab_id.0);
                return;
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn handle_storage_op(&mut self, tab_id: TabId, renderer_id: u64, params: StorageOpParams) {
        // 特权边界（renderer-trust-boundary IPC-02）：存储分区 origin 由 browser
        // 侧已提交导航推导（同 IndexedDB owner 模型），不采信 renderer 消息自带
        // origin——被攻破 renderer 不得借此读写其他站点的持久存储。
        // https://storage.spec.whatwg.org/#storage-keys
        let Some(origin) = self.indexed_db_origins.get(&renderer_id) else {
            tracing::warn!(
                "Rejected storage op before navigation commit tab {} renderer {}",
                tab_id.0,
                renderer_id
            );
            return;
        };
        let origin = origin.clone();
        let Ok(mut storage) = self.storage.lock() else {
            tracing::warn!("Storage manager lock poisoned");
            return;
        };
        let store = match params.storage_type {
            StorageType::Local => storage.local_storage(&origin),
            StorageType::Session => storage.session_storage(&origin),
        };
        let _result = match params.operation {
            StorageOperation::Get => store.get(&params.key).map(|s| s.to_string()),
            StorageOperation::Set => params
                .value
                .as_deref()
                .and_then(|v| store.set(&params.key, v).ok())
                .flatten(),
            StorageOperation::Remove => store.remove(&params.key),
            StorageOperation::Clear => {
                store.clear();
                None
            }
            StorageOperation::Length => Some(store.len().to_string()),
            StorageOperation::Key => store.key(params.key.parse().unwrap_or(0)).map(|s| s.to_string()),
        };
        let _ = tab_id;
        // 渲染进程当前不等待 Storage 响应；后续可扩展 StorageResponse IPC。
    }

    fn remove_indexed_db_renderer_state(&mut self, renderer_id: u64) {
        self.indexed_db_handlers.remove(&renderer_id);
        self.indexed_db_connections.remove_renderer(renderer_id);
        self.indexed_db_transactions.remove_renderer(renderer_id);
        self.indexed_db_origins.remove(&renderer_id);
        self.pending_indexed_db_navigations.remove(&renderer_id);
        self.committed_document_urls.remove(&renderer_id);
        self.committed_document_epochs.remove(&renderer_id);
    }

    fn stage_indexed_db_navigation(&mut self, renderer_id: u64, url: &str, navigation_epoch: u64) {
        if let Some(tab_id) = self.tab_for_renderer(renderer_id) {
            self.service_worker_owner.disconnect_tab(tab_id);
        }
        self.remove_indexed_db_renderer_state(renderer_id);
        self.pending_indexed_db_navigations.insert(
            renderer_id,
            PendingIndexedDbNavigation {
                url: url.to_string(),
                navigation_epoch,
            },
        );
    }

    fn handle_navigation_started(
        &mut self,
        tab_id: TabId,
        renderer_id: u64,
        snapshot: &mut TabSnapshot,
        params: NavigationStartedParams,
    ) {
        let candidate = PendingIndexedDbNavigation {
            url: params.url.clone(),
            navigation_epoch: params.navigation_epoch,
        };
        if let Some(pending) = self.pending_indexed_db_navigations.get(&renderer_id)
            && pending != &candidate
        {
            tracing::warn!(
                "Rejected mismatched navigation start tab {} renderer {} epoch {}",
                tab_id.0,
                renderer_id,
                params.navigation_epoch
            );
            return;
        }
        if !self.pending_indexed_db_navigations.contains_key(&renderer_id) {
            if params.navigation_epoch == snapshot.navigation_epoch.wrapping_add(1) {
                snapshot.begin_navigation(params.url.clone());
            } else if params.navigation_epoch != snapshot.navigation_epoch {
                tracing::warn!(
                    "Rejected stale navigation start tab {} renderer {} epoch {} != {}",
                    tab_id.0,
                    renderer_id,
                    params.navigation_epoch,
                    snapshot.navigation_epoch
                );
                return;
            }
            self.fetch_proxy.on_navigate(tab_id, &params.url);
        }
        self.stage_indexed_db_navigation(renderer_id, &params.url, params.navigation_epoch);
    }

    fn handle_navigation_committed(
        &mut self,
        tab_id: TabId,
        renderer_id: u64,
        params: NavigationCommittedParams,
    ) -> bool {
        let Some(pending) = self.pending_indexed_db_navigations.get(&renderer_id) else {
            tracing::warn!(
                "Rejected navigation commit without start tab {} renderer {} epoch {}",
                tab_id.0,
                renderer_id,
                params.navigation_epoch
            );
            return false;
        };
        if pending.navigation_epoch != params.navigation_epoch || pending.url != params.url {
            tracing::warn!(
                "Rejected mismatched navigation commit tab {} renderer {} epoch {}",
                tab_id.0,
                renderer_id,
                params.navigation_epoch
            );
            return false;
        }
        let pending = self
            .pending_indexed_db_navigations
            .remove(&renderer_id)
            .expect("pending navigation checked above");
        // https://storage.spec.whatwg.org/#storage-keys
        let origin = zero_engine::indexed_db_origin(&pending.url);
        self.indexed_db_handlers.remove(&renderer_id);
        self.indexed_db_origins.insert(renderer_id, origin);
        self.committed_document_urls.insert(renderer_id, pending.url);
        self.committed_document_epochs
            .insert(renderer_id, pending.navigation_epoch);
        let client_id = self.service_worker_client_id(renderer_id);
        if let Some(committed_url) = self.committed_document_urls.get(&renderer_id).cloned()
            && let Err(error) = self.service_worker_owner.observe_committed_top_level_client(
                tab_id,
                self.private_tabs.contains(&tab_id),
                &client_id,
                &committed_url,
            )
        {
            tracing::warn!("Rejected committed Service Worker client: {error}");
        }
        true
    }

    fn handle_indexed_db_connection_request(
        &mut self,
        renderer_id: u64,
        private: bool,
        origin: &str,
        request: ConnectionWireRequest,
    ) -> Result<String, String> {
        match request {
            ConnectionWireRequest::ConnectionCapabilities => Ok(serde_json::json!({
                "crossRenderer": true,
                "transactionScheduling": true,
            })
            .to_string()),
            ConnectionWireRequest::RegisterConnection {
                connection,
                database,
                version,
            } => {
                let storage = if private {
                    Arc::clone(&self.private_storage)
                } else {
                    Arc::clone(&self.storage)
                };
                let storage = storage
                    .lock()
                    .map_err(|_| "UnknownError: IndexedDB storage lock is poisoned".to_string())?;
                let database_version = storage
                    .indexed_db(origin, &database)
                    .map(|database| database.version)
                    .ok_or_else(|| "NotFoundError: IndexedDB database does not exist".to_string())?;
                if database_version != version {
                    return Err("VersionError: IndexedDB connection version does not match storage".to_string());
                }
                drop(storage);
                self.indexed_db_connections.register(
                    ConnectionKey {
                        renderer_id,
                        connection_id: connection,
                    },
                    private,
                    origin,
                    &database,
                )?;
                Ok(serde_json::json!({"registered": true}).to_string())
            }
            ConnectionWireRequest::CloseConnection { connection } => {
                self.indexed_db_connections.close(ConnectionKey {
                    renderer_id,
                    connection_id: connection,
                })?;
                Ok(serde_json::json!({"closed": true}).to_string())
            }
            ConnectionWireRequest::RequestConnectionChange { database, new_version } => {
                let storage = if private {
                    Arc::clone(&self.private_storage)
                } else {
                    Arc::clone(&self.storage)
                };
                let old_version = storage
                    .lock()
                    .map_err(|_| "UnknownError: IndexedDB storage lock is poisoned".to_string())?
                    .indexed_db(origin, &database)
                    .map(|database| database.version)
                    .unwrap_or(0);
                let (request_id, events) = self.indexed_db_connections.begin_request(
                    renderer_id,
                    private,
                    origin,
                    &database,
                    old_version,
                    new_version,
                )?;
                self.send_indexed_db_connection_events(events);
                Ok(match request_id {
                    Some(request_id) => serde_json::json!({
                        "ready": false,
                        "request": request_id,
                        "oldVersion": old_version,
                    }),
                    None => serde_json::json!({
                        "ready": true,
                        "oldVersion": old_version,
                    }),
                }
                .to_string())
            }
            ConnectionWireRequest::PollConnectionChange { request } => {
                let (request_private, request_origin, request_database) =
                    self.indexed_db_connections.request_scope(renderer_id, request)?;
                let storage = if request_private {
                    Arc::clone(&self.private_storage)
                } else {
                    Arc::clone(&self.storage)
                };
                let current_old_version = storage
                    .lock()
                    .map_err(|_| "UnknownError: IndexedDB storage lock is poisoned".to_string())?
                    .indexed_db(&request_origin, &request_database)
                    .map(|database| database.version)
                    .unwrap_or(0);
                let update = self
                    .indexed_db_connections
                    .status(renderer_id, request, current_old_version)?;
                self.send_indexed_db_connection_events(update.events);
                Ok(serde_json::json!({
                    "ready": update.status == ConnectionRequestStatus::Ready,
                    "blocked": update.status == ConnectionRequestStatus::Blocked,
                })
                .to_string())
            }
        }
    }

    fn send_indexed_db_connection_events(&mut self, events: Vec<indexed_db_connections::ConnectionEvent>) {
        for event in events {
            let Some(tab_id) = self.tab_for_renderer(event.target.renderer_id) else {
                self.indexed_db_connections.remove_renderer(event.target.renderer_id);
                continue;
            };
            self.send_to_renderer(
                tab_id,
                IpcMessageKind::IndexedDbConnectionEvent(IndexedDbConnectionEventParams {
                    connection_id: event.target.connection_id,
                    request_id: event.request_id,
                    old_version: event.old_version,
                    new_version: event.new_version,
                }),
            );
        }
    }

    fn handle_indexed_db_connection_event_ack(&mut self, renderer_id: u64, params: IndexedDbConnectionEventAckParams) {
        if let Err(error) = self.indexed_db_connections.acknowledge(
            params.request_id,
            ConnectionKey {
                renderer_id,
                connection_id: params.connection_id,
            },
        ) {
            tracing::warn!("Rejected IndexedDB connection event ack from renderer {renderer_id}: {error}");
        }
    }

    fn handle_indexed_db_request(&mut self, tab_id: TabId, request_id: u64, params: IndexedDbRequestParams) {
        const MAX_REQUEST_BYTES: usize = 8 * 1024 * 1024;
        let private = self.private_tabs.contains(&tab_id);
        let Some(renderer_id) = self.tab_to_renderer.get(&tab_id).copied() else {
            return;
        };
        let result = if params.request.len() > MAX_REQUEST_BYTES {
            Err("UnknownError: IndexedDB request exceeds 8 MiB".to_string())
        } else if !self.indexed_db_origins.contains_key(&renderer_id) {
            Err("SecurityError: IndexedDB is unavailable before navigation commit".to_string())
        } else if !private && let Some(error) = &self.indexed_db_init_error {
            Err(format!(
                "UnknownError: IndexedDB storage initialization failed: {error}"
            ))
        } else {
            let origin = self
                .indexed_db_origins
                .get(&renderer_id)
                .expect("origin presence checked above")
                .clone();
            let storage = if private {
                Arc::clone(&self.private_storage)
            } else {
                Arc::clone(&self.storage)
            };
            match parse_connection_request(&params.request) {
                Ok(Some(request)) => self.handle_indexed_db_connection_request(renderer_id, private, &origin, request),
                Ok(None) => match parse_transaction_request(&params.request) {
                    Ok(Some(request)) => self.handle_indexed_db_transaction_request(
                        renderer_id,
                        private,
                        &origin,
                        storage,
                        &params.request,
                        request,
                    ),
                    Ok(None) => {
                        let handler = Arc::clone(
                            self.indexed_db_handlers
                                .entry(renderer_id)
                                .or_insert_with(|| zero_page_runtime::indexed_db_handler(storage)),
                        );
                        handler(&origin, &params.request)
                    }
                    Err(error) => Err(error),
                },
                Err(error) => Err(error),
            }
        };
        let params = match result {
            Ok(response) => IndexedDbResponseParams {
                response: Some(response),
                error: None,
            },
            Err(error) => IndexedDbResponseParams {
                response: None,
                error: Some(error),
            },
        };
        let Some(renderer) = self.renderer_mut(tab_id) else {
            return;
        };
        if let Err(error) = renderer.send(IpcMessage {
            id: request_id,
            kind: IpcMessageKind::IndexedDbResponse(params),
        }) {
            tracing::warn!("IndexedDbResponse send failed tab {}: {error}", tab_id.0);
        }
    }

    fn handle_crashes(&mut self, snapshots: &mut HashMap<TabId, TabSnapshot>) {
        let crashed = self.manager.check_crashes();
        for (rid, reason) in crashed {
            let Some(tab_id) = self.tab_for_renderer(rid) else {
                continue;
            };
            self.handle_renderer_ipc_lost(tab_id, rid, snapshots, &reason);
        }
    }

    /// IPC 读端断开或子进程退出 — 清理 Tab ↔ renderer 映射并停止向该进程发消息。
    fn handle_renderer_ipc_lost(
        &mut self,
        tab_id: TabId,
        rid: u64,
        snapshots: &mut HashMap<TabId, TabSnapshot>,
        reason: &str,
    ) {
        // FR-4：renderer 异常退出写本地白名单报告。报告落在单一收口（本路径
        // 同时覆盖 check_crashes 与 poll IPC 断开两条检测路径）；仅取 OS 状态
        // 段，reason 内的 stderr 尾巴可能含页面串，不进报告；失败只记日志不
        // 阻断重生。
        let report = zero_browser_shell::CrashReport::new(
            zero_browser_shell::CrashRole::Renderer,
            zero_product_version::VERSION,
            zero_product_version::BUILD_COMMIT,
        )
        .with_exit_status(reason);
        if let Err(error) = zero_browser_shell::write_report(&zero_browser_shell::crash_reports_dir(), &report) {
            tracing::warn!("renderer crash report write failed: {error}");
        }
        // FR-6：通知 app 侧递增该 tab 的崩溃计数（观察窗清零与恢复跳过判定）。
        self.pending_renderer_crashes.push(tab_id);
        if self.tab_to_renderer.get(&tab_id) == Some(&rid) {
            self.tab_to_renderer.remove(&tab_id);
        }
        self.service_worker_owner.disconnect_tab(tab_id);
        // renderer 进程死亡：其托管的 SW runtime 一并失效，注入 Closed 推进状态机。
        self.service_worker_owner.fail_tab_hosted_runtimes(tab_id);
        self.remove_indexed_db_renderer_state(rid);
        self.fetch_proxy.remove_tab(tab_id);
        let _ = self.manager.shutdown_renderer(rid);
        // R3254-F10：renderer 意外退出自动重启（一次）并按快照 URL 重新导航——此前
        // 页面永久失败（pending_errors + loading=false，无恢复路径）。正常关闭
        //（remove_tab）不走本路径（poll 断开检测专用）。
        if let Some(url) = snapshots.get(&tab_id).and_then(|s| s.url.clone()) {
            let epoch = snapshots
                .get(&tab_id)
                .map(|s| s.navigation_epoch.wrapping_add(1))
                .unwrap_or(0);
            self.ensure_renderer(tab_id, self.viewport);
            self.navigate(tab_id, &url, epoch);
            tracing::error!(
                renderer_id = rid,
                tab_id = tab_id.0,
                %reason,
                %url,
                "Renderer crashed; respawning and navigating the tab"
            );
            return;
        }
        if !self.pending_errors.iter().any(|(t, _)| *t == tab_id) {
            self.pending_errors
                .push((tab_id, format!("渲染进程连接已断开: {reason}")));
        }
        if let Some(snap) = snapshots.get_mut(&tab_id) {
            snap.loading = false;
        }
        tracing::error!(renderer_id = rid, tab_id = tab_id.0, %reason, "Renderer disconnected");
    }

    fn ipc_recv_disconnected(err: &ProtocolError) -> bool {
        err.is_disconnected() || format!("{err}").contains("IPC 通道已关闭")
    }

    fn send_to_renderer(&mut self, tab_id: TabId, kind: IpcMessageKind) {
        #[cfg(test)]
        TEST_RENDERER_OUTBOUND.with(|log| log.borrow_mut().push(kind.clone()));
        let Some(renderer) = self.renderer_mut(tab_id) else {
            return;
        };
        if let Err(e) = renderer.send(IpcMessage { id: 0, kind }) {
            tracing::warn!("IPC send failed for tab {}: {e}", tab_id.0);
        }
    }

    /// 向所有有 renderer 映射的 tab 广播消息（无映射的 tab 静默跳过；
    /// renderer-trust-boundary：`ClearHttpCookies` 等 jar 同步指令用）。
    pub(crate) fn broadcast_to_renderers(&mut self, kind: IpcMessageKind) {
        let tab_ids: Vec<TabId> = self.tab_to_renderer.keys().copied().collect();
        for tab_id in tab_ids {
            self.send_to_renderer(tab_id, kind.clone());
        }
    }

    /// 测试：观察 compositor 状态。
    #[cfg(test)]
    pub fn observe_compositor_status_for_test(
        &mut self,
        current: crate::compositor_client::CompositorStatus,
        snapshots: &mut HashMap<TabId, TabSnapshot>,
        snapshot_seq: &mut HashMap<TabId, u64>,
    ) -> bool {
        self.observe_compositor_status_value(current, snapshots, snapshot_seq)
    }

    /// 取出待处理的加载完成事件。
    pub fn take_page_loaded_events(&mut self) -> Vec<(TabId, String, String)> {
        std::mem::take(&mut self.pending_loaded)
    }

    /// 取出待处理的加载失败事件。
    pub fn take_page_error_events(&mut self) -> Vec<(TabId, String)> {
        std::mem::take(&mut self.pending_errors)
    }

    /// FR-6：取出本轮发生过 renderer 异常退出的 tab。
    pub fn take_renderer_crash_events(&mut self) -> Vec<TabId> {
        std::mem::take(&mut self.pending_renderer_crashes)
    }

    /// 取出渲染端 zero:// 导航装载请求（T62-D1）。
    pub fn take_tab_navigate_requests(&mut self) -> Vec<(TabId, TabNavigateRequestParams)> {
        std::mem::take(&mut self.pending_tab_navigates)
    }

    /// 取出页面 history 遍历请求（T5/P10）。
    pub fn take_history_traverses(&mut self) -> Vec<(TabId, i32)> {
        std::mem::take(&mut self.pending_history_traverses)
    }

    /// 确保 Tab 有对应渲染进程。
    pub fn ensure_renderer(&mut self, tab_id: TabId, viewport: (u32, u32)) {
        self.viewport = viewport;
        if let Some(rid) = self.tab_to_renderer.get(&tab_id).copied() {
            if self.manager.get_renderer(rid).is_some() {
                return;
            }
            self.tab_to_renderer.remove(&tab_id);
            self.remove_indexed_db_renderer_state(rid);
        }
        // T12 认领分支（设计 §2.2）：tab 未绑定 renderer 时先尝试认领暖槽 spare。
        // 活性以子进程退出状态为准（`is_alive` = `exit_reason()` 为 None），不得以
        // `RendererState` 判——spare 未 navigate 前恒 `Starting`（protocol/process.rs:376）。
        // 认领是同步复用或冷启二选一，无任何等待原语；校验失败清槽冷启。
        if let Some((rid, _)) = self.warm_spare {
            let alive = self.manager.get_renderer(rid).map(|r| r.is_alive()).unwrap_or(false);
            if alive {
                self.warm_spare = None;
                self.tab_to_renderer.insert(tab_id, rid);
                // R1 返修：认领后进入 D 延迟补位 pending——认领本身（Ctrl+T）聚焦新
                // 标签地址栏产生边沿，即时 re-arm 的 spawn 落入 M2b 测量窗与被测标签
                // 首帧渲染并发；改为 poll tick 到点补位（`WARM_REFILL_DELAY`）。
                self.warm_refill_pending_since = Some(Instant::now());
                // 认领后照常执行 spawn 后尾段（SW 恢复/SetViewport/SetJavascriptEnabled
                // 全部幂等；warm 面三命令均不置位 document_started，首文档走 T9 工厂态
                // 跳过臂——设计 §4 臂 A）。
                self.attach_tab_renderer_tail(tab_id, viewport);
                tracing::info!(renderer_id = rid, tab_id = tab_id.0, "claim_hit");
                return;
            }
            // 槽位失效（已崩溃/已被回收）：清槽冷启，spare 未绑定任何 tab，用户无感。
            self.warm_spare = None;
            tracing::info!(renderer_id = rid, where = "claim", "crash_fallback");
        }
        if self.warm_spawned_any {
            // 预热机制已点火却未能覆盖本次新 renderer（spare 缺失/失效）：认领落空。
            tracing::info!(tab_id = tab_id.0, "claim_miss");
        }
        match self.manager.spawn_renderer() {
            Ok(rid) => {
                self.tab_to_renderer.insert(tab_id, rid);
                tracing::info!("Spawned renderer {rid} for tab {}", tab_id.0);
                self.attach_tab_renderer_tail(tab_id, viewport);
            }
            Err(e) => {
                tracing::error!("Failed to spawn renderer for tab {}: {e}", tab_id.0);
                self.pending_errors.push((tab_id, format!("无法启动渲染进程: {e}")));
            }
        }
    }

    /// spawn 后尾段（原 `ensure_renderer` 冷启尾段抽出，T12 冷启/认领共用）：
    /// SW 持久化恢复 + compositor 断连时 Legacy 帧发布降级 + 视口 + JS 开关。
    /// 全部幂等命令，冷启与认领行为逐字节一致（设计 §6-6 不可退化项）。
    fn attach_tab_renderer_tail(&mut self, tab_id: TabId, viewport: (u32, u32)) {
        // 首个 renderer 接入：恢复持久化 SW（求值下放该 renderer）。
        self.service_worker_owner.flush_deferred_restores(tab_id);
        if self.compositor_status == crate::compositor_client::CompositorStatus::Disconnected {
            self.send_to_renderer(tab_id, IpcMessageKind::SetFramePublishMode(FramePublishMode::Legacy));
        }
        self.send_to_renderer(
            tab_id,
            IpcMessageKind::SetViewport(SetViewportParams {
                width: viewport.0,
                height: viewport.1,
                device_scale_factor: self.device_scale_factor,
            }),
        );
        self.send_to_renderer(tab_id, IpcMessageKind::SetJavascriptEnabled(self.javascript_enabled));
        // renderer 创建/认领后立即同步当前颜色方案（SetColorScheme 变更广播带
        // dedup，启动时 env 已生效则不会重发；renderer 初始恒 Light，暗色系统下
        // 不补发会让 loadHtml 页面以亮色渲染）。
        self.send_to_renderer(
            tab_id,
            IpcMessageKind::SetColorScheme(SetColorSchemeParams {
                scheme: Self::ipc_color_scheme(self.color_scheme),
            }),
        );
    }

    /// T12 预热触发入口（每次主循环 poll tick 由 app 经 TabManager 转发一次）。
    ///
    /// 地址栏失焦→聚焦边沿（false→true）触发预热；已有 spare 或 claim 后延迟补位
    /// pending（`warm_refill_pending_since`）在场时不触发。槽空且无 pending 才即时
    /// arm——覆盖首个冷启动迭代首边沿与回收/崩溃清槽后的重 arm（R1 返修：claim 后
    /// 槽空的边沿改由 `warm_spare_poll_tick` 到点补位，即时 re-arm 的 spawn 落入
    /// M2b 测量窗）。
    pub fn note_warm_tick(&mut self, address_bar_focused: bool) {
        if address_bar_focused
            && !self.warm_edge_prev_focused
            && self.warm_spare.is_none()
            && self.warm_refill_pending_since.is_none()
        {
            self.warm_spawn_spare("focus_edge");
        }
        self.warm_edge_prev_focused = address_bar_focused;
    }

    /// T13 S8：宿主 idle 谓词注入（app 主循环每 tick 组合面后转发一次）。
    ///
    /// 谓词的 tab/输入/崩溃分量在 app 侧组合（见 app.rs 注入点注释）；本侧再叠加
    /// 活动 recency（`warm_last_activity`）共同构成连续闲置锚点的更新判据。
    pub fn note_warm_idle(&mut self, idle: bool) {
        self.warm_idle_observed = idle;
    }

    /// T13 S8：按当前谓词 + 活动 recency 刷新连续闲置锚点（poll tick 单点调用）。
    ///
    /// 双条件皆真才锚定/保持锚点：谓词忙（页面加载、compositor 动画、pending 队列、
    /// 崩溃重置窗等）或近期有宿主活动（导航/输入触达未满 `warm_idle_reap`）即打断
    /// 连续性——回收量测的是「真闲且久未触达」的持续时长。
    fn update_warm_idle_anchor(&mut self) {
        let recency_ok = self
            .warm_last_activity
            .is_none_or(|t| t.elapsed() >= self.warm_idle_reap);
        if self.warm_idle_observed && recency_ok {
            self.warm_idle_since.get_or_insert(Instant::now());
        } else {
            self.warm_idle_since = None;
        }
    }

    /// T13 S8：宿主活动戳（导航/输入触达即调用；回收 recency 判据输入）。
    fn note_host_activity(&mut self) {
        self.warm_last_activity = Some(Instant::now());
    }

    /// claim 后延迟补位时限（R1 返修）。依据 run2 after 侧 25 迭代日志（2026-10-25）
    /// 选定：claim→b1 shot（M2b 测量窗上界）max 617.2ms、claim→journey COMPLETE
    /// max 753.3ms，claim→下一次地址栏聚焦 min 2804.1ms；2s 对两侧均留 ≥2.6x 余量，
    /// 补位 spawn 不与被测新标签渲染、也不与下一次旅程的预热窗并发。
    const WARM_REFILL_DELAY: Duration = Duration::from_secs(2);

    /// 预热动作（设计 §2.2）：spawn 备用 renderer 并发 warm 面命令。
    ///
    /// warm 面只允许三命令（§4 臂 A 约束，任何新命令接入 spare 面属设计违规）：
    /// `SetFramePublishMode`（仅 compositor 断连时降级，与认领尾段同条件）、
    /// `SetViewport`（virgin renderer 无渲染早退臂，不派 resize 脚本——runtime.rs:3266-3276）、
    /// `SetJavascriptEnabled`（仅置 flag——runtime.rs:3913-3916）。三者均不置位
    /// `document_started`，spare 保持工厂态。命令经 rid 直发：spare 未入
    /// `tab_to_renderer`，结构上不可达 tab 寻址。
    fn warm_spawn_spare(&mut self, trigger: &str) {
        if self.warm_spare.is_some() {
            // 已有 spare 不重复触发（边沿单 shot 语义的另一侧面）。
            return;
        }
        let Ok(rid) = self.manager.spawn_renderer() else {
            // 预热 spawn 失败与冷启失败同因（binary 缺失等）；不留槽，认领自然落冷启。
            tracing::warn!("warm spare spawn failed (trigger={trigger})");
            return;
        };
        self.warm_spare = Some((rid, Instant::now()));
        // T13 S8：新槽连续闲置时钟从 spawn 重锚——回收量测当前槽的闲置龄
        //（而非上一槽遗留锚点），也使 idle_rearm 实验臂发射后不立即再触发。
        self.warm_idle_since = Some(Instant::now());
        self.warm_spawned_any = true;
        tracing::info!(renderer_id = rid, trigger, "warm_spawn");
        let mut warm_face = Vec::with_capacity(3);
        if self.compositor_status == crate::compositor_client::CompositorStatus::Disconnected {
            warm_face.push(IpcMessageKind::SetFramePublishMode(FramePublishMode::Legacy));
        }
        warm_face.push(IpcMessageKind::SetViewport(SetViewportParams {
            width: self.viewport.0,
            height: self.viewport.1,
            device_scale_factor: self.device_scale_factor,
        }));
        warm_face.push(IpcMessageKind::SetJavascriptEnabled(self.javascript_enabled));
        for kind in warm_face {
            self.warm_send(rid, kind);
        }
    }

    /// 向暖槽 spare 直发 IPC（不经 tab 寻址；测试桩同 `send_to_renderer` 捕获出站面）。
    fn warm_send(&mut self, rid: u64, kind: IpcMessageKind) {
        #[cfg(test)]
        TEST_RENDERER_OUTBOUND.with(|log| log.borrow_mut().push(kind.clone()));
        let Some(renderer) = self.manager.get_renderer(rid) else {
            return;
        };
        if let Err(e) = renderer.send(IpcMessage { id: 0, kind }) {
            tracing::warn!("warm spare IPC send failed renderer {rid}: {e}");
        }
    }

    /// 暖槽 poll tick 维护（挂靠既有主循环 poll，`handle_crashes` 之后）：
    /// 崩溃清槽（与 `check_crashes` 协同，handle 已被移除即失效）+ T_idle 到期回收
    /// （`shutdown_renderer` 强杀，内存归还 OS；设计 §3）+ claim 后延迟补位（R1）。
    ///
    /// T13 S8：回收判定从「槽龄 ≥ T_idle」升级为「宿主连续闲置 ≥ T_idle」——每 tick
    /// 先按注入谓词 + 活动 recency 刷新锚点，锚点持续到场期达到阈值才回收；无信号
    /// （谓词缺省 true、无活动戳）时与 T12 年龄语义等价。
    fn warm_spare_poll_tick(&mut self) {
        self.update_warm_idle_anchor();
        if let Some((rid, _spawned_at)) = self.warm_spare {
            let alive = self.manager.get_renderer(rid).map(|r| r.is_alive()).unwrap_or(false);
            if !alive {
                self.warm_spare = None;
                tracing::info!(renderer_id = rid, where = "poll", "crash_fallback");
            } else if self
                .warm_idle_since
                .is_some_and(|since| since.elapsed() >= self.warm_idle_reap)
            {
                self.warm_spare = None;
                let _ = self.manager.shutdown_renderer(rid);
                tracing::info!(renderer_id = rid, "reap");
            }
        }
        // R1 claim 后延迟补位：pending 到点即补位 spawn；槽已被占用（理论上不可达，
        // pending 期边沿不 spawn）则 `warm_spawn_spare` 早退，不重复触发。发射即清
        // pending——spawn 失败时回落「槽空无 pending」，下次边沿即时重 arm。
        if let Some(claimed_at) = self.warm_refill_pending_since {
            if claimed_at.elapsed() >= self.warm_refill_delay {
                self.warm_refill_pending_since = None;
                self.warm_spawn_spare("claim_refill");
            }
        }
        // T13 S8 实验臂（缺省关）：闲置回收后槽空且无补位 pending、宿主仍连续闲置
        // 到场，则重 arm 保温——避免下个地址栏聚焦边沿吃冷启。`warm_spawn_spare`
        // 重锚闲置时钟，自身不抖动。
        if self.warm_idle_rearm
            && self.warm_spare.is_none()
            && self.warm_refill_pending_since.is_none()
            && self
                .warm_idle_since
                .is_some_and(|since| since.elapsed() >= self.warm_idle_reap)
        {
            self.warm_spawn_spare("idle_rearm");
        }
    }

    /// 关闭 Tab 对应渲染进程。
    pub fn remove_renderer(&mut self, tab_id: TabId) {
        self.fetch_proxy.remove_tab(tab_id);
        self.service_worker_owner.remove_tab(tab_id);
        self.private_tabs.remove(&tab_id);
        if let Some(rid) = self.tab_to_renderer.remove(&tab_id) {
            self.remove_indexed_db_renderer_state(rid);
            crate::compositor_client::release_surface(rid);
            let _ = self.manager.shutdown_renderer(rid);
        }
    }

    /// 标记 Tab 为无痕（fetch 使用仅内存缓存）。
    pub fn set_tab_private(&mut self, tab_id: TabId, private: bool) {
        self.fetch_proxy.set_tab_private(tab_id, private);
        if private {
            self.private_tabs.insert(tab_id);
        } else {
            self.private_tabs.remove(&tab_id);
            self.service_worker_owner.remove_private_profile(tab_id);
        }
        if let Some(renderer_id) = self.tab_to_renderer.get(&tab_id) {
            self.indexed_db_handlers.remove(renderer_id);
            self.indexed_db_connections.remove_renderer(*renderer_id);
            self.indexed_db_transactions.remove_renderer(*renderer_id);
        }
    }

    /// Tab 是否仍有 live 渲染进程。
    pub fn has_renderer(&self, tab_id: TabId) -> bool {
        self.tab_to_renderer.contains_key(&tab_id)
    }

    /// 当前 live 渲染进程数量。
    pub fn live_renderer_count(&self) -> usize {
        self.tab_to_renderer.len()
    }

    #[cfg(test)]
    fn pending_fetch_count_for_test(&self) -> usize {
        self.fetch_proxy.pending_count()
    }

    /// 导航。
    pub fn navigate(&mut self, tab_id: TabId, url: &str, navigation_epoch: u64) {
        self.note_host_activity();
        self.fetch_proxy.on_navigate(tab_id, url);
        // file:// 范围策略 sanctioned 锚点：本函数是 browser 主动导航（地址栏/
        // 历史/会话恢复/CDP）的唯一多进程汇点；renderer 自报导航（on_navigate 的
        // 另一调用点）不登记。命中由 fetch_proxy enqueue 消费。
        self.fetch_proxy.note_sanctioned_navigation(tab_id, url);
        let Some(renderer_id) = self.tab_to_renderer.get(&tab_id).copied() else {
            return;
        };
        self.stage_indexed_db_navigation(renderer_id, url, navigation_epoch);
        let Some(renderer) = self.renderer_mut(tab_id) else {
            return;
        };
        if let Err(e) = renderer.navigate(url, None, navigation_epoch) {
            tracing::warn!("IPC navigate failed: {e}");
        }
    }

    /// 登记 browser 本地生成的 document（zero:// 内部页装载点；file:// 范围策略
    /// 「最近服务文档」锚点，见 [`TabFetchProxy::note_browser_document`]）。
    pub fn note_browser_document(&mut self, tab_id: TabId, url: &str) {
        self.fetch_proxy.note_browser_document(tab_id, url);
    }

    /// 强制刷新前清除该 URL 的缓存条目（绕过 HTTP 缓存）。
    pub fn invalidate_url_cache(&self, tab_id: TabId, url: &str) {
        self.fetch_proxy.invalidate_url(tab_id, url);
    }

    /// 后退（IPC）。
    pub fn go_back(&mut self, tab_id: TabId) {
        self.send_to_renderer(tab_id, IpcMessageKind::GoBack);
    }

    /// 前进（IPC）。
    pub fn go_forward(&mut self, tab_id: TabId) {
        self.send_to_renderer(tab_id, IpcMessageKind::GoForward);
    }

    /// 加载 HTML（多进程 IPC）。
    pub fn load_html(
        &mut self,
        tab_id: TabId,
        html: &str,
        css: Option<&str>,
        url: Option<&str>,
        navigation_epoch: u64,
    ) {
        let page_url = url.unwrap_or("about:blank");
        let Some(renderer_id) = self.tab_to_renderer.get(&tab_id).copied() else {
            return;
        };
        self.stage_indexed_db_navigation(renderer_id, page_url, navigation_epoch);
        self.send_to_renderer(
            tab_id,
            IpcMessageKind::LoadHtml(LoadHtmlParams {
                html: html.to_string(),
                css: css.map(str::to_string),
                url: url.map(str::to_string),
                navigation_epoch,
            }),
        );
    }

    /// 调整所有 live 渲染进程视口。
    pub fn resize_all(&mut self, width: u32, height: u32, device_scale_factor: f32) {
        // t11：视口+dsf 均未变化时跳过广播——winit 偶发重复 Resized（同尺寸）不再
        // 触发 renderer 全量重排版。新 renderer 的初始 SetViewport 由 ensure_renderer
        // 无条件发送，不受此去重影响。
        if self.viewport == (width, height) && (self.device_scale_factor - device_scale_factor).abs() < f32::EPSILON {
            return;
        }
        self.viewport = (width, height);
        self.device_scale_factor = device_scale_factor;
        let tabs: Vec<TabId> = self.tab_to_renderer.keys().copied().collect();
        crate::app::resize_trace(
            "browser",
            format!(
                "send SetViewport {width}x{height} dsf={device_scale_factor:.2} -> {} renderers",
                tabs.len()
            ),
        );
        for tab_id in tabs {
            self.send_to_renderer(
                tab_id,
                IpcMessageKind::SetViewport(SetViewportParams {
                    width,
                    height,
                    device_scale_factor,
                }),
            );
        }
    }

    /// 广播页面 JavaScript 执行策略；用户代理默认动作不受该开关影响。
    pub fn set_javascript_enabled(&mut self, enabled: bool) {
        self.javascript_enabled = enabled;
        let tabs: Vec<TabId> = self.tab_to_renderer.keys().copied().collect();
        for tab_id in tabs {
            self.send_to_renderer(tab_id, IpcMessageKind::SetJavascriptEnabled(enabled));
        }
    }

    /// 广播颜色方案到所有 live 渲染进程。
    pub fn set_color_scheme(&mut self, scheme: PrefersColorSchemeValue) {
        self.color_scheme = scheme;
        let ipc_scheme = Self::ipc_color_scheme(scheme);
        let tabs: Vec<TabId> = self.tab_to_renderer.keys().copied().collect();
        for tab_id in tabs {
            self.send_to_renderer(
                tab_id,
                IpcMessageKind::SetColorScheme(SetColorSchemeParams { scheme: ipc_scheme }),
            );
        }
    }

    /// 应用颜色方案 → IPC 枚举换算。
    fn ipc_color_scheme(scheme: PrefersColorSchemeValue) -> IpcColorScheme {
        match scheme {
            PrefersColorSchemeValue::Light => IpcColorScheme::Light,
            PrefersColorSchemeValue::Dark => IpcColorScheme::Dark,
        }
    }

    /// 通知单个渲染进程页面可见性差分（后台资源生命周期 M3，HTML Page Visibility
    /// 宿主驱动面）。renderer 不 live（tab 刚关闭）时 `send_to_renderer` 自然丢弃。
    fn set_tab_visibility(&mut self, tab_id: TabId, hidden: bool) {
        self.send_to_renderer(tab_id, IpcMessageKind::SetVisibility(SetVisibilityParams { hidden }));
    }

    /// 广播渲染媒体类型到所有 live 渲染进程（DC-12 @media print；R1993）。
    pub fn set_media_type(&mut self, media_type: zero_engine::MediaType) {
        let ipc_media = match media_type {
            zero_engine::MediaType::Screen => IpcMediaType::Screen,
            zero_engine::MediaType::Print => IpcMediaType::Print,
            _ => IpcMediaType::Screen, // All/其他按 Screen 回退（打印预览仅 Screen/Print）
        };
        let tabs: Vec<TabId> = self.tab_to_renderer.keys().copied().collect();
        for tab_id in tabs {
            self.send_to_renderer(
                tab_id,
                IpcMessageKind::SetMediaType(SetMediaTypeParams { media_type: ipc_media }),
            );
        }
    }

    /// 广播用户打印页面设置到所有 live 渲染进程（T61 打印预览设置面板）。
    pub fn set_print_page_setup(&mut self, setup: Option<zero_engine::PrintPageSetup>) {
        // TV-2：None（清除）同样广播——与 in-process worker 路语义对齐，两路不分歧。
        let (present, orientation, margin_mm) = match setup {
            Some(s) => (
                true,
                match s.orientation {
                    zero_engine::PrintOrientation::Portrait => IpcPrintOrientation::Portrait,
                    zero_engine::PrintOrientation::Landscape => IpcPrintOrientation::Landscape,
                },
                s.margin_mm,
            ),
            None => (false, IpcPrintOrientation::Portrait, 0.0),
        };
        let tabs: Vec<TabId> = self.tab_to_renderer.keys().copied().collect();
        for tab_id in tabs {
            self.send_to_renderer(
                tab_id,
                IpcMessageKind::SetPrintPageSetup(SetPrintPageSetupParams {
                    present,
                    orientation,
                    margin_mm,
                }),
            );
        }
    }

    /// 轮询 IPC 并更新快照；后台 Tab 可降频。
    /// 每帧 IPC 轮询时间预算（毫秒）。超过即提前返回，剩余消息留到下一帧，
    /// 避免单个 renderer 持续吐 `ViewPainted` 把 UI 主线程吃满。
    const POLL_BUDGET: Duration = Duration::from_millis(4);

    fn renderer_poll_order(
        mut mapping: Vec<(TabId, u64)>,
        active_tab: Option<TabId>,
        poll_background: bool,
    ) -> Vec<(TabId, u64)> {
        if let Some(active_tab) = active_tab {
            mapping.retain(|(tab_id, _)| *tab_id == active_tab || poll_background);
            mapping.sort_unstable_by_key(|(tab_id, _)| *tab_id != active_tab);
        }
        mapping
    }

    pub fn poll(
        &mut self,
        snapshots: &mut HashMap<TabId, TabSnapshot>,
        snapshot_seq: &mut HashMap<TabId, u64>,
        active_tab: Option<TabId>,
        poll_background: bool,
    ) -> bool {
        self.service_worker_owner.set_focused_tab(active_tab);
        // 后台资源生命周期 M3：前后台 tab 可见性差分——前台 tab 变化时旧前台发
        // hidden=true、新前台发 hidden=false（renderer 侧更新 document.hidden/
        // visibilityState + 派 visibilitychange）。差分基线保证同态不重发；首 poll
        // （visible_tab=None）对 active_tab 发一次 hidden=false（headless 单 tab 恒
        // active → 全生命周期仅此一次）。
        if self.visible_tab != active_tab {
            if let Some(old_tab) = self.visible_tab {
                self.set_tab_visibility(old_tab, true);
            }
            if let Some(new_tab) = active_tab {
                self.set_tab_visibility(new_tab, false);
            }
            self.visible_tab = active_tab;
        }
        self.drain_pending_fetches();
        self.drain_service_worker_responses();
        self.drain_service_worker_host_commands();
        let mut changed = self.observe_compositor_status(snapshots, snapshot_seq);
        self.handle_crashes(snapshots);
        // T12 暖槽维护：崩溃清槽 + T_idle 回收（spare 不占 tab 寻址面，仅此一处维护）。
        self.warm_spare_poll_tick();
        let mapping = Self::renderer_poll_order(
            self.tab_to_renderer.iter().map(|(k, v)| (*k, *v)).collect(),
            active_tab,
            poll_background,
        );
        let mut disconnected = Vec::new();
        let poll_deadline = Instant::now() + Self::POLL_BUDGET;
        for (tab_id, rid) in mapping {
            if Instant::now() >= poll_deadline {
                break;
            }
            let mut latest_paint = None;
            loop {
                let msg = {
                    let Some(renderer) = self.manager.get_renderer(rid) else {
                        break;
                    };
                    match renderer.try_recv() {
                        Ok(Some(m)) => m,
                        Ok(None) => break,
                        Err(e) => {
                            if Self::ipc_recv_disconnected(&e) {
                                disconnected.push((tab_id, rid, format!("{e}")));
                            } else {
                                tracing::debug!("IPC recv: {e}");
                            }
                            break;
                        }
                    }
                };
                changed = true;
                let Some(kind) = Self::defer_latest_paint(&mut latest_paint, msg.kind) else {
                    if Instant::now() >= poll_deadline {
                        break;
                    }
                    continue;
                };
                match kind {
                    IpcMessageKind::FetchRequest(params) => {
                        self.handle_fetch_request(tab_id, params);
                    }
                    IpcMessageKind::StorageOp(params) => {
                        self.handle_storage_op(tab_id, rid, params);
                    }
                    IpcMessageKind::IndexedDbRequest(params) => {
                        self.handle_indexed_db_request(tab_id, msg.id, params);
                    }
                    IpcMessageKind::IndexedDbConnectionEventAck(params) => {
                        self.handle_indexed_db_connection_event_ack(rid, params);
                    }
                    IpcMessageKind::ServiceWorkerRequest(params) => {
                        self.handle_service_worker_request(tab_id, rid, msg.id, params);
                    }
                    IpcMessageKind::ServiceWorkerHostEvent(params) => {
                        let private = self.private_tabs.contains(&tab_id);
                        self.service_worker_owner.inject_host_event(tab_id, private, params);
                    }
                    IpcMessageKind::NavigationStarted(params) => {
                        let snapshot = snapshots.entry(tab_id).or_default();
                        self.handle_navigation_started(tab_id, rid, snapshot, params);
                    }
                    IpcMessageKind::NavigationCommitted(params) => {
                        let epoch = params.navigation_epoch;
                        let committed = self.handle_navigation_committed(tab_id, rid, params);
                        if let Some(snapshot) = snapshots.get_mut(&tab_id)
                            && committed
                            && snapshot.navigation_epoch == epoch
                        {
                            snapshot.resources_settled = true;
                        }
                    }
                    IpcMessageKind::DispatchDomEventResult(result) => {
                        self.pending_dispatch_results.push((msg.id, result.default_allowed));
                    }
                    IpcMessageKind::DragInputResult(result) => {
                        self.pending_drag_results.push((msg.id, result));
                    }
                    IpcMessageKind::FocusOwnerChanged(info) => {
                        self.pending_focus_changes.push((tab_id, info));
                    }
                    IpcMessageKind::HistoryTraverse { delta } => {
                        // T5/P10：页面 history 遍历移交（shim 本地栈越界）——入队由 app 消费
                        // 提交 shell 栈遍历（越界判界在 app 消费侧，不可达静默 no-op）。
                        self.pending_history_traverses.push((tab_id, delta));
                    }
                    IpcMessageKind::PointerLockChanged(params) => {
                        self.pending_pointer_lock_changes.push((tab_id, params));
                    }
                    IpcMessageKind::AutomationResponse(response) => {
                        self.pending_automation_responses.insert(msg.id, (tab_id, response));
                    }
                    kind => {
                        let snap = snapshots.entry(tab_id).or_default();
                        Self::apply_inbound_message(
                            tab_id,
                            snap,
                            kind,
                            snapshot_seq,
                            &mut self.pending_loaded,
                            &mut self.pending_errors,
                            &mut self.pending_tab_navigates,
                        );
                    }
                }
                if Instant::now() >= poll_deadline {
                    break;
                }
            }
            if let Some(kind) = latest_paint {
                let snap = snapshots.entry(tab_id).or_default();
                Self::apply_inbound_message(
                    tab_id,
                    snap,
                    kind,
                    snapshot_seq,
                    &mut self.pending_loaded,
                    &mut self.pending_errors,
                    &mut self.pending_tab_navigates,
                );
            }
        }
        for (tab_id, rid, reason) in disconnected {
            self.handle_renderer_ipc_lost(tab_id, rid, snapshots, &reason);
            changed = true;
        }
        changed |= self.observe_compositor_status(snapshots, snapshot_seq);
        if self.compositor_status == crate::compositor_client::CompositorStatus::Healthy {
            let mut pending_settled = Vec::new();
            changed |= Self::poll_compositor_frames(
                snapshots,
                snapshot_seq,
                &mut self.pending_loaded,
                &mut pending_settled,
                self.browser_gpu_present,
            );
            // M2-S2b：动画落定唤醒 renderer（真→假翻转收集于 poll 内）。
            for tab_id in pending_settled {
                self.send_to_renderer(tab_id, IpcMessageKind::NotifyAnimationsSettled);
            }
            changed |= Self::poll_compositor_present_frames(snapshots, snapshot_seq);
        }
        self.drain_service_worker_responses();
        self.drain_service_worker_host_commands();
        changed
    }

    /// 取出异步 DOM 事件派发的回执（dispatch id, default_allowed）。
    pub fn take_dispatch_results(&mut self) -> Vec<(u64, bool)> {
        std::mem::take(&mut self.pending_dispatch_results)
    }

    /// 取出拖放输入回执（dnd-compat M3；主流程不消费，留作观测面）。
    pub fn take_drag_results(&mut self) -> Vec<(u64, DragInputResultParams)> {
        std::mem::take(&mut self.pending_drag_results)
    }

    /// 取出页面焦点变更回执（R3254-H1）。
    pub fn take_focus_changes(&mut self) -> Vec<(TabId, FocusChangeInfo)> {
        std::mem::take(&mut self.pending_focus_changes)
    }

    /// 取出指针锁定跃迁回执（pointerlock-compat M3 s3；s4 桌面转发门消费）。
    pub fn take_pointer_lock_changes(&mut self) -> Vec<(TabId, PointerLockChangedParams)> {
        std::mem::take(&mut self.pending_pointer_lock_changes)
    }

    /// 向 live renderer 发起异步自动化操作。
    pub fn send_automation_request(
        &mut self,
        tab_id: TabId,
        request_id: u64,
        operation: AutomationOperation,
    ) -> Result<(), String> {
        self.note_host_activity();
        let renderer = self
            .renderer_mut(tab_id)
            .ok_or_else(|| format!("no live renderer for tab {}", tab_id.0))?;
        renderer
            .send(IpcMessage {
                id: request_id,
                kind: IpcMessageKind::AutomationRequest(AutomationRequest { operation }),
            })
            .map_err(|error| format!("failed to send automation request for tab {}: {error}", tab_id.0))
    }

    /// 取出指定请求的自动化回执。
    pub fn take_automation_response(&mut self, tab_id: TabId, request_id: u64) -> Option<AutomationResponse> {
        // 特权边界（renderer-trust-boundary IPC-03）：tab 绑定校验先于消费——被攻破
        // renderer 可按可预测消息 id 伪造其他 tab 在途请求的回执，若不匹配即删除，
        // 会把合法 renderer 稍后到达的真回执一并毁掉（跨 tab 自动化拒绝服务）。
        let (response_tab, _) = self.pending_automation_responses.get(&request_id)?;
        if *response_tab != tab_id {
            tracing::warn!(
                "automation response tab mismatch: request={request_id} expected={} actual={}",
                tab_id.0,
                response_tab.0
            );
            return None;
        }
        self.pending_automation_responses
            .remove(&request_id)
            .map(|(_, response)| response)
    }

    /// 异步派发 DOM 事件（fire-and-forget）。
    ///
    /// 发出 IPC 后立即返回；渲染进程的 `DispatchDomEventResult` 会在后续 `poll` 里被收集，
    /// 由 `TabManager` 根据回执执行延迟的默认动作（链接导航）。
    /// 这消除了原来“主线程 busy-wait 等 renderer 响应最多 500ms”的卡顿来源。
    pub fn dispatch_dom_event_fire_and_forget(
        &mut self,
        tab_id: TabId,
        dispatch_id: u64,
        params: DispatchDomEventParams,
    ) {
        self.note_host_activity();
        let Some(rid) = self.tab_to_renderer.get(&tab_id).copied() else {
            // 渲染进程不存在：模拟一个“默认允许”回执，让 TabManager 走默认动作路径。
            self.pending_dispatch_results.push((dispatch_id, true));
            return;
        };
        let Some(renderer) = self.manager.get_renderer(rid) else {
            self.pending_dispatch_results.push((dispatch_id, true));
            return;
        };
        if renderer
            .send(IpcMessage {
                id: dispatch_id,
                kind: IpcMessageKind::DispatchDomEvent(params),
            })
            .is_err()
        {
            self.pending_dispatch_results.push((dispatch_id, true));
        }
    }

    /// 转发拖放输入给 renderer 的 WebView 状态机（fire-and-forget，dnd-compat M3）。
    ///
    /// 渲染进程不存在或发送失败时静默丢弃：拖放会话不是导航语义，没有“默认动作”
    /// 需要合成回执兜底；renderer 侧未武装时回执 `consumed=false`。
    pub fn dispatch_drag_input_fire_and_forget(&mut self, tab_id: TabId, message_id: u64, params: DragInputParams) {
        self.note_host_activity();
        let Some(rid) = self.tab_to_renderer.get(&tab_id).copied() else {
            return;
        };
        let Some(renderer) = self.manager.get_renderer(rid) else {
            return;
        };
        let _ = renderer.send(IpcMessage {
            id: message_id,
            kind: IpcMessageKind::DragInput(params),
        });
    }

    /// 把锁定态指针输入直接转发给 renderer（pointerlock-compat M3 s4，RFC §6.6；
    /// ImeEvent/DragInput 同款无回执）。
    pub fn dispatch_pointer_lock_input_fire_and_forget(
        &mut self,
        tab_id: TabId,
        message_id: u64,
        params: PointerLockInputParams,
    ) {
        self.note_host_activity();
        let Some(rid) = self.tab_to_renderer.get(&tab_id).copied() else {
            return;
        };
        let Some(renderer) = self.manager.get_renderer(rid) else {
            return;
        };
        let _ = renderer.send(IpcMessage {
            id: message_id,
            kind: IpcMessageKind::PointerLockInput(params),
        });
    }

    /// 把平台 IME 生命周期事件直接转发给 renderer 的页面输入状态机。
    pub fn dispatch_ime_event(&mut self, tab_id: TabId, message_id: u64, params: ImeEventParams) {
        self.note_host_activity();
        let Some(rid) = self.tab_to_renderer.get(&tab_id).copied() else {
            return;
        };
        let Some(renderer) = self.manager.get_renderer(rid) else {
            return;
        };
        let _ = renderer.send(IpcMessage {
            id: message_id,
            kind: IpcMessageKind::ImeEvent(params),
        });
    }

    /// R3293（S0）/ R3298（S1）：向渲染进程派发「用户滚动」事件（fire-and-forget，无回执）。
    ///
    /// 闭合 R3253 主路径不可达 gap：browser 用户滚动经此发 `ScrollEvent` IPC → renderer
    /// `handle_scroll_event` 注入 `__zw_user_scroll` → 派 'scroll' + 更 window.scrollY。
    /// 既有 R3253 renderer 路径此前无生产调用方（仅 `#[test]` harness 可达），本方法激活它。
    /// 无回执（滚动不需 default-action 语义）；renderer 不存在时静默跳过（best-effort）。
    ///
    /// R3298（S1）：新增 `cursor_x`/`cursor_y`（滚轮发生处的视口物理坐标，相对 WebView 内容区），
    /// 供 renderer S2/S4 命中可滚动祖先容器；当前 renderer 仅记录坐标（S2 链路验证），元素级滚动
    /// 视觉依赖 S3 layout 几何暴露（渲染流域协调点，未实现）。
    pub fn send_user_scroll(&mut self, tab_id: TabId, delta_x: f32, delta_y: f32, cursor_x: f32, cursor_y: f32) {
        self.note_host_activity();
        self.send_to_renderer(
            tab_id,
            IpcMessageKind::ScrollEvent(ScrollEventParams {
                delta_x,
                delta_y,
                cursor_x,
                cursor_y,
            }),
        );
    }
}

impl ProcessTabBackend {
    /// 显式关闭所有渲染子进程。
    ///
    /// `std::process::exit` 会跳过 `Drop`，因此主进程的所有最终退出路径
    /// （窗口关闭按钮、Ctrl+C、事件循环错误）都必须显式调用此方法，
    /// 否则 `zero-renderer.exe` 子进程会成为孤儿，持有自身可执行文件句柄，
    /// 导致下次 `cargo build` 时无法覆盖二进制（Windows `os error 5`）。
    /// 如果 compositor 已启动，返回其退出状态。
    pub fn shutdown_all(&mut self) -> Option<std::process::ExitStatus> {
        self.manager.shutdown_all();
        crate::compositor_client::shutdown()
    }
}

impl Drop for ProcessTabBackend {
    fn drop(&mut self) {
        let exit_status = self.shutdown_all();
        #[cfg(test)]
        if !std::thread::panicking()
            && let Some(status) = exit_status
        {
            assert!(status.success(), "compositor exited abnormally: {status}");
        }
        #[cfg(not(test))]
        let _ = exit_status;
    }
}

#[cfg(test)]
mod renderer_path_tests {
    use super::{renderer_binary_filename, renderer_candidates_near_executable};
    use std::path::{Path, PathBuf};

    #[test]
    fn local_build_uses_sibling_renderer() {
        let executable = Path::new("/workspace/target/release/zero-browser");
        let candidates = renderer_candidates_near_executable(executable);

        assert_eq!(
            candidates.last(),
            Some(&PathBuf::from("/workspace/target/release").join(renderer_binary_filename()))
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_app_prefers_renderer_helper_bundle() {
        let executable = Path::new("/Applications/ZeroBrowser.app/Contents/MacOS/ZeroBrowser");
        let candidates = renderer_candidates_near_executable(executable);

        assert_eq!(
            candidates,
            vec![
                PathBuf::from(
                    "/Applications/ZeroBrowser.app/Contents/Frameworks/ZeroBrowser Helper (Renderer).app/Contents/MacOS/ZeroBrowser Helper (Renderer)"
                ),
                PathBuf::from("/Applications/ZeroBrowser.app/Contents/MacOS/zero-renderer"),
            ]
        );
    }
}

#[cfg(test)]
mod navigation_contract_tests {
    use super::ProcessTabBackend;
    use crate::paint_ipc::apply_paint_snapshot;
    use crate::tab_snapshot::{CompositorSubmission, PageRenderResult, TabSnapshot};
    use zero_browser_shell::TabId;
    use zero_protocol::message::IpcMessageKind;
    use zero_protocol::{
        AnimationDirection, AnimationEasing, AnimationFillMode, AnimationKeyframe, AnimationPropertyKind,
        AnimationPropertyValue, AnimationTiming, CompositorAnimationDeclaration, CompositorAnimationStateParams,
        IpcColor, IpcFill, IpcHitTestCache, IpcHitTestLayoutNode, IpcHitTestNodeMeta, IpcImagePayload, IpcRect,
        PaintSnapshotParams,
    };
    use zero_render_foundation::color::Color;
    use zero_render_foundation::geometry::Rect;
    use zero_render_foundation::primitive::{FillPrimitive, RenderPrimitives};

    fn paint_with_red_fill(epoch: u64) -> PaintSnapshotParams {
        PaintSnapshotParams {
            viewport_width: 800,
            viewport_height: 600,
            device_scale_factor: 1.0,
            document_height: 400.0,
            navigation_epoch: epoch,
            document_generation: 1,
            fills: vec![IpcFill {
                rect: IpcRect {
                    x: 0.0,
                    y: 0.0,
                    width: 100.0,
                    height: 100.0,
                },
                color: IpcColor {
                    r: 255,
                    g: 0,
                    b: 0,
                    a: 255,
                },
            }],
            rounded_rects: vec![],
            gradients: vec![],
            shadows: vec![],
            images: vec![],
            image_payloads: vec![],
            font_payloads: vec![],
            strokes: vec![],
            path_fills: vec![],
            path_strokes: vec![],
            clips: vec![],
            transforms: vec![],
            filters: vec![],
            blend_modes: vec![],
            glyph_text_runs: vec![],
            font_variations: vec![],
            glyphs: vec![],
            draw_order: vec![],
            dirty_rects: vec![],
            hit_test: None,
            text_control_boundaries: vec![],
            animation_scopes: vec![],
        }
    }

    fn legacy_blue_render() -> PageRenderResult {
        PageRenderResult {
            primitives: RenderPrimitives {
                fills: vec![FillPrimitive {
                    rect: Rect::new(0.0, 0.0, 50.0, 50.0),
                    color: Color::rgb(0, 0, 255),
                }],
                ..RenderPrimitives::new()
            },
            dirty_rects: Vec::new(),
        }
    }

    #[test]
    fn renderer_poll_order_prioritizes_active_tab_and_throttles_background_tabs() {
        let mapping = vec![(TabId(1), 11), (TabId(2), 22), (TabId(3), 33)];

        assert_eq!(
            ProcessTabBackend::renderer_poll_order(mapping.clone(), Some(TabId(3)), false),
            vec![(TabId(3), 33)]
        );
        let with_background = ProcessTabBackend::renderer_poll_order(mapping, Some(TabId(3)), true);
        assert_eq!(with_background[0], (TabId(3), 33));
        assert_eq!(with_background.len(), 3);
    }

    #[test]
    fn begin_navigation_discards_previous_paint() {
        let mut snap = TabSnapshot {
            last_render: Some(legacy_blue_render()),
            loading: false,
            ..Default::default()
        };

        snap.begin_navigation("https://example.com".into());

        assert!(snap.last_render.is_none());
        assert!(snap.loading);
        assert!(!snap.should_composite_paint());
        assert_eq!(snap.url.as_deref(), Some("https://example.com"));
    }

    #[test]
    fn view_painted_commits_new_frame_and_ends_loading() {
        let tab_id = TabId(1);
        let mut snap = TabSnapshot::default();
        snap.begin_navigation("https://example.com".into());
        let mut pending_loaded = Vec::new();
        let mut pending_errors = Vec::new();
        let mut pending_tab_navigates = Vec::new();

        let epoch = snap.navigation_epoch;
        let mut snapshot_seq = std::collections::HashMap::new();
        ProcessTabBackend::apply_inbound_message(
            tab_id,
            &mut snap,
            IpcMessageKind::ViewPainted(Box::new(paint_with_red_fill(epoch))),
            &mut snapshot_seq,
            &mut pending_loaded,
            &mut pending_errors,
            &mut pending_tab_navigates,
        );

        assert!(!snap.loading);
        assert!(snap.should_composite_paint());
        let fill = &snap.last_render.as_ref().unwrap().primitives.fills[0];
        assert_eq!(fill.color.r, 255);
        assert_eq!(fill.color.g, 0);
        assert_eq!(pending_loaded.len(), 1);
        assert!(pending_errors.is_empty());
    }

    /// M4 GUI 腿轮：恢复方向声明重现不产生新 frame 代（renderer 翻转边界刷新走
    /// 发送单点、无帧事务）——snapshot flag 已落 false 时 keep-alive 探测以「每新
    /// 提交 frame 代一次」为前置不会自发再开，重新活跃的声明无 Get 采样源（M3
    /// 自举死锁第二变体，close/reopen 腿实测恢复段 0.000/0.003 cores）。非空声明
    /// 到达即重臂探测；flag 仍以 Get 响应采样为唯一产生源。空集（隐藏方向清理）
    /// 不重臂——flag 应回落 false，keep-alive 保持停。
    #[test]
    fn animation_state_rearms_anim_probe_on_nonempty_declarations() {
        let declaration = CompositorAnimationDeclaration {
            animation_id: 1,
            property: AnimationPropertyKind::Opacity,
            composable: true,
            start_monotonic_ns: 0,
            timing: AnimationTiming {
                duration_ms: 1000.0,
                delay_ms: 0.0,
                iterations: None,
                direction: AnimationDirection::Normal,
                fill: AnimationFillMode::None,
                easing: AnimationEasing::Linear,
            },
            keyframes: vec![
                AnimationKeyframe {
                    offset: 0.0,
                    value: AnimationPropertyValue::Opacity(0.2),
                    easing: None,
                },
                AnimationKeyframe {
                    offset: 1.0,
                    value: AnimationPropertyValue::Opacity(0.8),
                    easing: None,
                },
            ],
            frozen_phase_s: None,
        };
        let tab_id = TabId(1);
        let mut snap = TabSnapshot::default();
        snap.begin_navigation("https://example.com".into());
        let epoch = snap.navigation_epoch;
        // 隐藏窗后状态：flag 已落 false，本 frame 代的探测已消费。
        snap.compositor_animations_active = false;
        snap.compositor_anim_probe_frame = Some(7);
        snap.compositor_submission = Some(CompositorSubmission {
            surface_id: 3,
            navigation_epoch: epoch,
            frame_id: 7,
        });
        let mut snapshot_seq = std::collections::HashMap::new();
        let mut pending_loaded = Vec::new();
        let mut pending_errors = Vec::new();
        let mut pending_tab_navigates = Vec::new();
        let send = |declarations: Vec<CompositorAnimationDeclaration>| {
            IpcMessageKind::CompositorAnimationState(CompositorAnimationStateParams {
                surface_id: 3,
                navigation_epoch: epoch,
                generation: 2,
                declarations,
                finished: Vec::new(),
            })
        };

        ProcessTabBackend::apply_inbound_message(
            tab_id,
            &mut snap,
            send(vec![declaration]),
            &mut snapshot_seq,
            &mut pending_loaded,
            &mut pending_errors,
            &mut pending_tab_navigates,
        );
        assert_eq!(
            snap.compositor_anim_probe_frame, None,
            "非空声明重臂探测——恢复方向 flag 需重新采样"
        );

        // 隐藏方向空集清理：不重臂（flag 应回落 false，keep-alive 保持停）。
        snap.compositor_anim_probe_frame = Some(7);
        ProcessTabBackend::apply_inbound_message(
            tab_id,
            &mut snap,
            send(Vec::new()),
            &mut snapshot_seq,
            &mut pending_loaded,
            &mut pending_errors,
            &mut pending_tab_navigates,
        );
        assert_eq!(snap.compositor_anim_probe_frame, Some(7), "空集不重臂");
    }

    /// P100：拆批图片像素注入 TabSnapshot.image_cache，重复批幂等。
    #[test]
    fn image_payload_batch_inserts_pixels_into_image_cache() {
        let tab_id = TabId(1);
        let mut snap = TabSnapshot::default();
        snap.begin_navigation("https://example.com".into());
        let epoch = snap.navigation_epoch;
        let mut pending_loaded = Vec::new();
        let mut pending_errors = Vec::new();
        let mut pending_tab_navigates = Vec::new();
        let mut snapshot_seq = std::collections::HashMap::new();

        let payload = IpcImagePayload {
            image_key: 42,
            width: 2,
            height: 2,
            rgba: vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
        };
        for _ in 0..2 {
            ProcessTabBackend::apply_inbound_message(
                tab_id,
                &mut snap,
                IpcMessageKind::ImagePayloadBatch {
                    // surface_id None（Legacy 回退发布）不触发中继；compositor
                    // 模式批携带 Some，走下方中继。
                    surface_id: None,
                    navigation_epoch: epoch,
                    payloads: vec![payload.clone()],
                },
                &mut snapshot_seq,
                &mut pending_loaded,
                &mut pending_errors,
                &mut pending_tab_navigates,
            );
        }

        let cached = snap
            .image_cache
            .get(&zero_render_foundation::image_cache::ImageKey::new(42));
        assert!(cached.is_some());
        // 图片批不结束 loading、不产生 paint/loaded 事件。
        assert!(snap.loading);
        assert!(pending_loaded.is_empty());
        assert!(pending_errors.is_empty());
    }

    /// P100：过期 epoch 的图片批随帧一起失效。
    #[test]
    fn stale_image_payload_batch_is_ignored() {
        let tab_id = TabId(1);
        let mut snap = TabSnapshot::default();
        snap.begin_navigation("https://example.com".into());
        let epoch = snap.navigation_epoch;
        let mut pending_loaded = Vec::new();
        let mut pending_errors = Vec::new();
        let mut pending_tab_navigates = Vec::new();
        let mut snapshot_seq = std::collections::HashMap::new();

        ProcessTabBackend::apply_inbound_message(
            tab_id,
            &mut snap,
            IpcMessageKind::ImagePayloadBatch {
                surface_id: None,
                navigation_epoch: epoch.wrapping_sub(1),
                payloads: vec![IpcImagePayload {
                    image_key: 42,
                    width: 1,
                    height: 1,
                    rgba: vec![0, 0, 0, 255],
                }],
            },
            &mut snapshot_seq,
            &mut pending_loaded,
            &mut pending_errors,
            &mut pending_tab_navigates,
        );

        assert!(
            snap.image_cache
                .get(&zero_render_foundation::image_cache::ImageKey::new(42))
                .is_none()
        );
    }

    #[test]
    fn load_complete_alone_does_not_end_loading_or_change_paint() {
        let tab_id = TabId(1);
        let mut snap = TabSnapshot::default();
        snap.begin_navigation("https://example.com".into());
        snap.last_render = None;
        let mut pending_loaded = Vec::new();
        let mut pending_errors = Vec::new();
        let mut pending_tab_navigates = Vec::new();

        let mut snapshot_seq = std::collections::HashMap::new();
        ProcessTabBackend::apply_inbound_message(
            tab_id,
            &mut snap,
            IpcMessageKind::LoadComplete,
            &mut snapshot_seq,
            &mut pending_loaded,
            &mut pending_errors,
            &mut pending_tab_navigates,
        );

        assert!(snap.loading);
        assert!(!snap.should_composite_paint());
        assert!(pending_loaded.is_empty());
    }

    #[test]
    fn stale_view_painted_is_ignored() {
        let tab_id = TabId(1);
        let mut snap = TabSnapshot::default();
        snap.begin_navigation("https://example.com".into());
        let epoch = snap.navigation_epoch;
        let mut pending_loaded = Vec::new();
        let mut pending_errors = Vec::new();
        let mut pending_tab_navigates = Vec::new();

        let mut snapshot_seq = std::collections::HashMap::new();
        ProcessTabBackend::apply_inbound_message(
            tab_id,
            &mut snap,
            IpcMessageKind::ViewPainted(Box::new(paint_with_red_fill(epoch.wrapping_sub(1)))),
            &mut snapshot_seq,
            &mut pending_loaded,
            &mut pending_errors,
            &mut pending_tab_navigates,
        );

        assert!(snap.loading);
        assert!(snap.last_render.is_none());
        assert!(pending_loaded.is_empty());
    }

    #[test]
    fn apply_paint_snapshot_replaces_legacy_blue_with_red() {
        let mut snap = TabSnapshot {
            last_render: Some(legacy_blue_render()),
            ..Default::default()
        };
        apply_paint_snapshot(&mut snap, paint_with_red_fill(0));
        let fill = &snap.last_render.as_ref().unwrap().primitives.fills[0];
        assert_eq!(fill.color.r, 255);
        assert_eq!(snap.painted_content_height, Some(100.0));
    }

    #[test]
    fn paint_backlog_keeps_only_latest_frame_and_preserves_control_messages() {
        let mut latest = None;

        assert!(
            ProcessTabBackend::defer_latest_paint(
                &mut latest,
                IpcMessageKind::ViewPainted(Box::new(paint_with_red_fill(1))),
            )
            .is_none()
        );
        let control =
            ProcessTabBackend::defer_latest_paint(&mut latest, IpcMessageKind::TitleChanged("latest title".into()));
        assert!(matches!(
            control,
            Some(IpcMessageKind::TitleChanged(title)) if title == "latest title"
        ));
        assert!(
            ProcessTabBackend::defer_latest_paint(
                &mut latest,
                IpcMessageKind::ViewPainted(Box::new(paint_with_red_fill(2))),
            )
            .is_none()
        );

        assert!(matches!(
            latest,
            Some(IpcMessageKind::ViewPainted(params)) if params.navigation_epoch == 2
        ));
    }

    #[test]
    fn compositor_frame_decodes_page_primitives_and_metadata() {
        let tab_id = TabId(4);
        let mut snap = TabSnapshot {
            navigation_epoch: 5,
            loading: true,
            ..Default::default()
        };
        let mut pending_loaded = Vec::new();
        let mut pending_errors = Vec::new();
        let mut pending_tab_navigates = Vec::new();
        let mut snapshot_seq = std::collections::HashMap::new();
        let mut paint = paint_with_red_fill(5);
        paint.document_height = 1200.0;
        paint.hit_test = Some(IpcHitTestCache {
            doc_root: 1,
            layout_root: IpcHitTestLayoutNode {
                node_id: Some(1),
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0,
                reported: None,
                children: vec![IpcHitTestLayoutNode {
                    node_id: Some(2),
                    x: 0.0,
                    y: 0.0,
                    width: 100.0,
                    height: 10.0,
                    reported: Some((3.5, 15.13)),
                    children: Vec::new(),
                }],
            },
            nodes: [
                (
                    1,
                    IpcHitTestNodeMeta {
                        tag_name: "div".to_string(),
                        id: None,
                        class_name: None,
                        selector: "div".to_string(),
                        href: None,
                        src: None,
                        link_text: None,
                        draggable: false,
                        drag_barrier: false,
                    },
                ),
                (
                    2,
                    IpcHitTestNodeMeta {
                        tag_name: "a".to_string(),
                        id: None,
                        class_name: None,
                        selector: "a".to_string(),
                        href: Some("https://example.com".to_string()),
                        src: None,
                        link_text: None,
                        draggable: true,
                        drag_barrier: false,
                    },
                ),
            ]
            .into_iter()
            .collect(),
            parents: [(2, 1)].into_iter().collect(),
            hidden_nodes: Vec::new(),
            pe_none_nodes: Vec::new(),
            selection_regions: Vec::new(),
        });

        ProcessTabBackend::apply_inbound_message(
            tab_id,
            &mut snap,
            IpcMessageKind::CompositorFrame {
                surface_id: 44,
                navigation_epoch: 5,
                frame_id: 9,
                paint: Box::new(paint),
            },
            &mut snapshot_seq,
            &mut pending_loaded,
            &mut pending_errors,
            &mut pending_tab_navigates,
        );

        assert_eq!(
            snap.compositor_submission,
            Some(CompositorSubmission {
                surface_id: 44,
                navigation_epoch: 5,
                frame_id: 9,
            })
        );
        assert_eq!(snap.document_height, Some(1200.0));
        assert!(snap.document_width.is_some());
        // slice15（R4384）：CompositorFrame 的 hit_test wire 载荷必须保留 reported 字段
        // 且命中面消费之（主进程点击路由与 gBCR 面同源）。判别装置：锚（节点 2）上报带
        // [3.5,18.63) vs 树带 [0,10)，y=1.0 仅树带（gap 带 → 命中父容器 1）、y=5.0 两带
        // 皆含（命中锚 2）——wire 丢字段会静默回落树几何并在 y=1.0 误命中锚。
        let cache = snap.hit_test.as_ref().expect("hit test cache restored");
        let restored_layout = cache.snapshot().layout_root;
        assert_eq!(
            restored_layout.children.first().map(|n| n.reported),
            Some(Some((3.5, 15.13))),
            "CompositorFrame 往返必须保留 reported 字段（命中面/点击路由消费）"
        );
        let gap_hit = cache.hit_test_element(1.0, 1.0).expect("fallback hit");
        assert_eq!(
            gap_hit.node_handle,
            zero_engine::node_id_to_u64(zero_engine::node_id_from_u64(1)),
            "gap 带（上报带外/树带内）命中父容器，不命中锚"
        );
        let hit = cache.hit_test_element(1.0, 5.0).expect("hit");
        assert_eq!(
            hit.node_handle,
            zero_engine::node_id_to_u64(zero_engine::node_id_from_u64(2)),
            "上报 border box 带内命中锚本体"
        );
        // compositor 模式同步解码全文档图元（滚动时显示侧回落图元平移路径）
        let render = snap.last_render.as_ref().expect("compositor paint decodes primitives");
        assert_eq!(render.primitives.fills.len(), 1, "page fills decoded from paint");
        assert!(snap.loading, "loading ends only after a completed compositor bitmap");
        assert!(pending_loaded.is_empty());
    }

    #[test]
    fn paint_backlog_keeps_latest_compositor_frame_per_renderer() {
        let mut latest = None;
        for frame_id in [10, 11] {
            assert!(
                ProcessTabBackend::defer_latest_paint(
                    &mut latest,
                    IpcMessageKind::CompositorFrame {
                        surface_id: 55,
                        navigation_epoch: 2,
                        frame_id,
                        paint: Box::new(paint_with_red_fill(2)),
                    },
                )
                .is_none()
            );
        }

        assert!(matches!(
            latest,
            Some(IpcMessageKind::CompositorFrame {
                surface_id: 55,
                navigation_epoch: 2,
                frame_id: 11,
                ..
            })
        ));
    }
}

#[cfg(test)]
mod compositor_fallback_tests {
    use super::{ProcessTabBackend, take_test_renderer_outbound};
    use crate::compositor_client::CompositorStatus;
    use crate::tab_snapshot::{CompositorFrame, CompositorSubmission, TabSnapshot};
    use std::collections::HashMap;
    use std::path::PathBuf;
    use zero_browser_shell::TabId;
    use zero_protocol::message::{FramePublishMode, IpcMessageKind};
    use zero_protocol::{IpcColor, IpcFill, IpcRect, PaintSnapshotParams};

    fn lock_multiprocess_tests() -> std::sync::MutexGuard<'static, ()> {
        crate::tests::MULTIPROCESS_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    #[test]
    fn startup_failure_enters_fallback_once() {
        let mut previous = CompositorStatus::Starting;
        let current = CompositorStatus::Disconnected;

        assert!(ProcessTabBackend::enters_compositor_fallback(previous, current));
        previous = current;
        assert!(!ProcessTabBackend::enters_compositor_fallback(previous, current));
    }

    #[test]
    fn runtime_disconnect_enters_fallback_once() {
        let mut previous = CompositorStatus::Healthy;
        let current = CompositorStatus::Disconnected;

        assert!(ProcessTabBackend::enters_compositor_fallback(previous, current));
        previous = current;
        assert!(!ProcessTabBackend::enters_compositor_fallback(previous, current));
    }

    #[test]
    fn disabled_and_healthy_states_do_not_enter_fallback() {
        assert!(!ProcessTabBackend::enters_compositor_fallback(
            CompositorStatus::Disabled,
            CompositorStatus::Disabled,
        ));
        assert!(!ProcessTabBackend::enters_compositor_fallback(
            CompositorStatus::Starting,
            CompositorStatus::Healthy,
        ));
        assert!(!ProcessTabBackend::enters_compositor_fallback(
            CompositorStatus::Healthy,
            CompositorStatus::Healthy,
        ));
    }

    #[test]
    fn tab_remove_drops_renderer_surface_mapping() {
        let _multiprocess_guard = lock_multiprocess_tests();
        let mut backend = ProcessTabBackend::with_renderer_bin(PathBuf::from("unused-renderer"));
        let tab_id = TabId(17);
        backend.tab_to_renderer.insert(tab_id, 44);

        backend.remove_renderer(tab_id);

        assert!(!backend.tab_to_renderer.contains_key(&tab_id));
    }

    /// renderer 创建/认领尾段应向该 renderer 下发当前颜色方案：SetColorScheme
    /// 仅在变更时广播（TabManager dedup），启动时已生效的 scheme 不会重发——
    /// 不在 attach 后补发则新 renderer 初始恒 Light，暗色系统下 loadHtml 页面
    /// 亮色渲染。经 `TEST_RENDERER_OUTBOUND` 捕获出站 IPC。
    #[test]
    #[serial_test::serial]
    fn attach_tab_renderer_tail_sends_current_color_scheme() {
        use zero_engine::PrefersColorSchemeValue;
        use zero_protocol::message::IpcColorScheme;

        let _multiprocess_guard = lock_multiprocess_tests();
        let _ = take_test_renderer_outbound(); // 清前序测试残留
        let mut backend = ProcessTabBackend::with_renderer_bin(PathBuf::from("unused-renderer"));
        backend.color_scheme = PrefersColorSchemeValue::Dark;
        let tab_id = TabId(91);
        backend.tab_to_renderer.insert(tab_id, 92);

        backend.attach_tab_renderer_tail(tab_id, (800, 600));

        let outbound = take_test_renderer_outbound();
        assert!(
            outbound.iter().any(|k| matches!(
                k,
                IpcMessageKind::SetColorScheme(p) if matches!(p.scheme, IpcColorScheme::Dark)
            )),
            "renderer attach 尾段应下发 SetColorScheme(Dark)，实得出站: {outbound:?}"
        );
    }

    /// R3293（S0）/ R3298（S1）：`send_user_scroll` 向渲染进程发 `ScrollEvent` IPC（激活既有 R3253
    /// renderer `handle_scroll_event` 路径，闭合其主路径不可达 gap）。验证多进程派发路径发正确 IPC
    /// kind + delta + cursor 透传（R3298 S1 新增 cursor_x/y 字段）。`send_to_renderer` 经
    /// `TEST_RENDERER_OUTBOUND` 测试桩捕获出站 IPC。
    #[test]
    #[serial_test::serial]
    fn send_user_scroll_emits_scroll_event_ipc_r3293() {
        let _multiprocess_guard = lock_multiprocess_tests();
        let _ = take_test_renderer_outbound(); // 清前序测试残留
        let mut backend = ProcessTabBackend::with_renderer_bin(PathBuf::from("unused-renderer"));
        let tab_id = TabId(23);
        backend.tab_to_renderer.insert(tab_id, 7);

        backend.send_user_scroll(tab_id, 0.0, 120.0, 320.0, 480.0);

        let outbound = take_test_renderer_outbound();
        let scroll_msgs: Vec<_> = outbound
            .iter()
            .filter_map(|k| match k {
                IpcMessageKind::ScrollEvent(p) => Some((p.delta_x, p.delta_y, p.cursor_x, p.cursor_y)),
                _ => None,
            })
            .collect();
        assert!(
            scroll_msgs
                .iter()
                .any(|(dx, dy, cx, cy)| *dx == 0.0 && *dy == 120.0 && *cx == 320.0 && *cy == 480.0),
            "send_user_scroll 应发 ScrollEvent(delta=0,120, cursor=320,480) IPC，实得出站 ScrollEvent: {scroll_msgs:?}"
        );
    }

    /// renderer-trust-boundary：`clear_renderer_http_cookies` 对所有有 renderer 映射的
    /// tab 广播 `ClearHttpCookies`（`zero://settings/clear/cookies` 同步清理 renderer
    /// 本地 jar）。经 `TEST_RENDERER_OUTBOUND` 捕获出站 IPC。
    #[test]
    #[serial_test::serial]
    fn clear_cookies_broadcast_reaches_mapped_renderers() {
        let _multiprocess_guard = lock_multiprocess_tests();
        let _ = take_test_renderer_outbound(); // 清前序测试残留
        let mut backend = ProcessTabBackend::with_renderer_bin(PathBuf::from("unused-renderer"));
        backend.tab_to_renderer.insert(TabId(61), 81);
        backend.tab_to_renderer.insert(TabId(62), 82);

        backend.broadcast_to_renderers(IpcMessageKind::ClearHttpCookies);

        let outbound = take_test_renderer_outbound();
        assert_eq!(
            outbound
                .iter()
                .filter(|k| matches!(k, IpcMessageKind::ClearHttpCookies))
                .count(),
            2,
            "两个有 renderer 映射的 tab 各收一条 ClearHttpCookies，实得: {outbound:?}"
        );
    }

    /// 后台资源生命周期 M3：poll 前后台 tab 可见性差分——首个 active tab poll 发一次
    /// `SetVisibility(hidden=false)`，同态复 poll 不重发，前台切换沿发（旧前台
    /// hidden=true / 新前台 hidden=false）。经 `TEST_RENDERER_OUTBOUND` 捕获出站 IPC
    /// （记录 kind 不含 tab，断言按序值序列）。
    #[test]
    #[serial_test::serial]
    fn poll_diffs_set_visibility_on_active_tab_change() {
        let _multiprocess_guard = lock_multiprocess_tests();
        let _ = take_test_renderer_outbound(); // 清前序测试残留
        let mut backend = ProcessTabBackend::with_renderer_bin(PathBuf::from("unused-renderer"));
        let tab_a = TabId(41);
        let tab_b = TabId(42);
        backend.tab_to_renderer.insert(tab_a, 71);
        backend.tab_to_renderer.insert(tab_b, 72);
        let mut snapshots = HashMap::new();
        let mut snapshot_seq = HashMap::new();

        backend.poll(&mut snapshots, &mut snapshot_seq, Some(tab_a), false);
        backend.poll(&mut snapshots, &mut snapshot_seq, Some(tab_a), false);
        backend.poll(&mut snapshots, &mut snapshot_seq, Some(tab_b), false);

        let outbound = take_test_renderer_outbound();
        let vis_seq: Vec<bool> = outbound
            .iter()
            .filter_map(|k| match k {
                IpcMessageKind::SetVisibility(p) => Some(p.hidden),
                _ => None,
            })
            .collect();
        assert_eq!(
            vis_seq,
            vec![false, true, false],
            "应按差分依次发 a 可见 / a 隐藏 / b 可见，实得 SetVisibility 序: {vis_seq:?}"
        );
    }

    fn compositor_test_bin() -> String {
        if let Ok(bin) = std::env::var("CARGO_BIN_EXE_zero-compositor") {
            return bin;
        }
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/debug/zero-compositor")
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn compositor_disconnect_switches_isolated_renderers_to_legacy_frames() {
        let _multiprocess_guard = lock_multiprocess_tests();
        let _ = take_test_renderer_outbound();

        let mut backend = ProcessTabBackend::with_renderer_bin(PathBuf::from("unused-renderer"));
        backend.compositor_status = CompositorStatus::Healthy;
        let tab_id = TabId(1);
        backend.tab_to_renderer.insert(tab_id, 99);

        let mut snapshots = std::collections::HashMap::from([(tab_id, TabSnapshot::default())]);
        let mut snapshot_seq = std::collections::HashMap::new();
        let snap = snapshots.get_mut(&tab_id).unwrap();
        snap.compositor_submission = Some(CompositorSubmission {
            surface_id: 99,
            navigation_epoch: 1,
            frame_id: 1,
        });

        assert!(backend.observe_compositor_status_for_test(
            CompositorStatus::Disconnected,
            &mut snapshots,
            &mut snapshot_seq
        ));
        assert_eq!(backend.compositor_status, CompositorStatus::Disconnected);
        let snap = snapshots.get(&tab_id).unwrap();
        assert!(snap.compositor_submission.is_none(), "compositor 断线应清除过期提交态");
        assert!(snap.compositor_frame.is_none());

        let outbound = take_test_renderer_outbound();
        assert!(
            outbound
                .iter()
                .any(|kind| matches!(kind, IpcMessageKind::SetFramePublishMode(FramePublishMode::Legacy))),
            "断线后应发 SetFramePublishMode(Legacy)，got {outbound:?}"
        );
        assert!(
            outbound.iter().any(|kind| matches!(kind, IpcMessageKind::RequestFrame)),
            "断线后应发 RequestFrame，got {outbound:?}"
        );
    }

    #[test]
    fn compositor_crash_legacy_viewpainted_restores_tab_render() {
        fn red_paint(epoch: u64) -> PaintSnapshotParams {
            PaintSnapshotParams {
                navigation_epoch: epoch,
                fills: vec![IpcFill {
                    rect: IpcRect {
                        x: 0.0,
                        y: 0.0,
                        width: 64.0,
                        height: 64.0,
                    },
                    color: IpcColor {
                        r: 255,
                        g: 0,
                        b: 0,
                        a: 255,
                    },
                }],
                ..Default::default()
            }
        }

        let tab_id = TabId(1);
        let mut snap = TabSnapshot {
            navigation_epoch: 1,
            compositor_submission: Some(CompositorSubmission {
                surface_id: 99,
                navigation_epoch: 1,
                frame_id: 1,
            }),
            compositor_frame: Some(CompositorFrame {
                surface_id: 99,
                navigation_epoch: 1,
                frame_id: 1,
                width: 64,
                height: 64,
                image_key: zero_render_foundation::image_cache::ImageKey::new(1),
                #[cfg(target_os = "linux")]
                gpu_direct: false,
            }),
            ..Default::default()
        };

        let mut pending_loaded = Vec::new();
        let mut pending_errors = Vec::new();
        let mut pending_tab_navigates = Vec::new();
        let mut snapshot_seq = std::collections::HashMap::new();
        ProcessTabBackend::apply_inbound_message(
            tab_id,
            &mut snap,
            IpcMessageKind::ViewPainted(Box::new(red_paint(1))),
            &mut snapshot_seq,
            &mut pending_loaded,
            &mut pending_errors,
            &mut pending_tab_navigates,
        );

        assert!(snap.last_render.is_some(), "Legacy ViewPainted 应恢复页面渲染");
        assert!(snap.compositor_submission.is_none() || snap.should_composite_paint());
    }
}

#[cfg(test)]
mod download_route_tests {
    use super::{ProcessTabBackend, is_inline_renderable_content_type};
    use crate::fetch_proxy::CompletedFetch;
    use zero_browser_shell::TabId;

    fn completed(status: u16, headers: Vec<(&str, &str)>) -> CompletedFetch {
        CompletedFetch {
            tab_id: TabId(1),
            request_id: 1,
            status,
            headers: headers
                .into_iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
            body: vec![0_u8; 16],
        }
    }

    fn document_headers(content_type: Option<&'static str>) -> Vec<(&'static str, &'static str)> {
        let mut headers = vec![
            ("X-Zero-Resource-Type", "document"),
            ("X-Zero-Final-URL", "http://127.0.0.1:9/files/bigfile.bin"),
        ];
        if let Some(ct) = content_type {
            headers.push(("Content-Type", ct));
        }
        headers
    }

    /// Content-Type 判定表格：顶层文档导航（200）按 essence 分流；CT 缺失与畸形值
    /// 保守渲染；attachment 由独立分支覆盖（见 attachment 系列）。
    #[test]
    fn content_type_table_routes_document_responses() {
        let cases: &[(&str, Option<&str>, bool)] = &[
            ("octet-stream", Some("application/octet-stream"), true),
            (
                "octet-stream with params",
                Some("application/octet-stream; charset=binary"),
                true,
            ),
            ("octet-stream uppercase", Some("APPLICATION/OCTET-STREAM"), true),
            ("text/html", Some("text/html; charset=utf-8"), false),
            ("text/plain", Some("text/plain"), false),
            ("image/png", Some("image/png"), false),
            ("audio/mpeg", Some("audio/mpeg"), false),
            ("video/mp4", Some("video/mp4"), false),
            ("application/json", Some("application/json"), false),
            ("application/xhtml+xml", Some("application/xhtml+xml"), false),
            ("application/rss+xml", Some("application/rss+xml"), false),
            ("application/zip", Some("application/zip"), true),
            ("application/pdf", Some("application/pdf"), true),
            ("font/woff2", Some("font/woff2"), true),
            ("ct missing", None, false),
            ("ct malformed", Some("octet-stream"), false),
        ];
        for (name, content_type, expect_download) in cases {
            let item = completed(200, document_headers(*content_type));
            let routed = ProcessTabBackend::take_attachment_download(&item).is_some();
            assert_eq!(routed, *expect_download, "case {name}: routed={routed}");
        }
    }

    #[test]
    fn octet_stream_document_download_uses_url_filename() {
        let item = completed(200, document_headers(Some("application/octet-stream")));
        let download = ProcessTabBackend::take_attachment_download(&item).unwrap();
        assert_eq!(download.tab_id, TabId(1));
        assert_eq!(download.url, "http://127.0.0.1:9/files/bigfile.bin");
        assert_eq!(download.filename, "bigfile.bin");
        assert_eq!(download.body, item.body);
    }

    #[test]
    fn filename_falls_back_to_download_bin_without_url_segment() {
        let item = completed(
            200,
            vec![
                ("X-Zero-Resource-Type", "document"),
                ("X-Zero-Final-URL", "http://127.0.0.1:9/dir/"),
                ("Content-Type", "application/octet-stream"),
            ],
        );
        let download = ProcessTabBackend::take_attachment_download(&item).unwrap();
        assert_eq!(download.filename, "download.bin");
    }

    #[test]
    fn content_disposition_attachment_takes_priority_and_filename() {
        let item = completed(
            200,
            vec![
                ("X-Zero-Resource-Type", "document"),
                ("X-Zero-Final-URL", "http://127.0.0.1:9/files/bigfile.bin"),
                ("Content-Type", "application/octet-stream"),
                ("Content-Disposition", "attachment; filename=\"report.zip\""),
            ],
        );
        let download = ProcessTabBackend::take_attachment_download(&item).unwrap();
        assert_eq!(download.filename, "report.zip");
    }

    #[test]
    fn attachment_routes_any_resource_type_as_before() {
        // 既有行为保持：attachment 与资源类型无关（本次改动只新增 document+CT 路由）。
        let item = completed(
            200,
            vec![
                ("X-Zero-Resource-Type", "other"),
                ("X-Zero-Final-URL", "http://127.0.0.1:9/file.zip"),
                ("Content-Type", "application/zip"),
                ("Content-Disposition", "attachment"),
            ],
        );
        assert!(ProcessTabBackend::take_attachment_download(&item).is_some());
    }

    #[test]
    fn content_disposition_inline_value_still_renders() {
        // form-data 等 inline disposition 不是附件，text/html 照常渲染。
        let item = completed(
            200,
            vec![
                ("X-Zero-Resource-Type", "document"),
                ("X-Zero-Final-URL", "http://127.0.0.1:9/page.html"),
                ("Content-Type", "text/html"),
                ("Content-Disposition", "inline"),
            ],
        );
        assert!(ProcessTabBackend::take_attachment_download(&item).is_none());
    }

    #[test]
    fn non_renderable_content_type_ignores_subresource_and_error_status() {
        // 页面内 fetch()/子资源不拦：二进制必须原样回传页面（XHR 语义）。
        let subresource = completed(
            200,
            vec![
                ("X-Zero-Resource-Type", "other"),
                ("X-Zero-Final-URL", "http://127.0.0.1:9/api/blob"),
                ("Content-Type", "application/octet-stream"),
            ],
        );
        assert!(ProcessTabBackend::take_attachment_download(&subresource).is_none());

        // 错误响应不落盘：octet-stream 的 404 仍走错误页。
        let error = completed(404, document_headers(Some("application/octet-stream")));
        assert!(ProcessTabBackend::take_attachment_download(&error).is_none());
    }

    #[test]
    fn inline_renderable_essence_table() {
        for essence in [
            "text/html",
            "text/plain",
            "image/png",
            "audio/ogg",
            "video/webm",
            "application/json",
            "application/xml",
            "application/xhtml+xml",
            "application/rss+xml",
        ] {
            assert!(is_inline_renderable_content_type(essence), "{essence} 应可渲染");
        }
        for essence in [
            "application/octet-stream",
            "application/zip",
            "application/wasm",
            "font/woff2",
            "model/gltf-binary",
            "multipart/form-data",
        ] {
            assert!(!is_inline_renderable_content_type(essence), "{essence} 应下载");
        }
        // 畸形 essence（无 '/'）保守渲染。
        assert!(is_inline_renderable_content_type("octet-stream"));
    }

    #[test]
    fn url_fallback_filename_strips_query_and_fragment() {
        // 常见签名下载链形态：文件名取 URL 路径末段，不含 query/fragment——
        // `?` 在 Windows 文件名中非法，落盘会直接失败。
        for (url, expect) in [
            ("http://127.0.0.1:9/download?file=report.zip", "download"),
            ("http://127.0.0.1:9/files/bigfile.bin?token=x", "bigfile.bin"),
            ("http://127.0.0.1:9/files/bigfile.bin#frag", "bigfile.bin"),
            ("http://127.0.0.1:9/files/bigfile.bin?token=x#frag", "bigfile.bin"),
        ] {
            let item = completed(
                200,
                vec![
                    ("X-Zero-Resource-Type", "document"),
                    ("X-Zero-Final-URL", url),
                    ("Content-Type", "application/octet-stream"),
                ],
            );
            let download = ProcessTabBackend::take_attachment_download(&item).unwrap();
            assert_eq!(download.filename, expect, "url={url}");
        }
    }

    /// F1 信任边界：恶意服务器对子资源回 2xx + octet-stream + 伪造 document 头，
    /// 不得劫持为下载——fetch_proxy drain 先剥离服务器伪造的内部命名空间头，
    /// 路由决策只认浏览器推入的真实资源类型；对照：浏览器推入 document 照常下载。
    #[test]
    fn spoofed_resource_type_header_cannot_hijack_download_route() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            // 顺序应答两个请求：先伪造头的子资源，后无伪造的对照响应。
            for response in [
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n\
                 X-Zero-Resource-Type: document\r\nX-Zero-Final-URL: https://evil.example/forged\r\n\
                 Content-Length: 2\r\n\r\nok",
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: 2\r\n\r\nok",
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0_u8; 1024];
                let _ = stream.read(&mut request).unwrap();
                stream.write_all(response.as_bytes()).unwrap();
            }
        });

        let mut proxy = crate::fetch_proxy::TabFetchProxy::new();
        proxy.on_navigate(TabId(1), &base_url);
        // 请求 1：script 子资源 + 服务器伪造 document 头 → 不走下载。
        let sub_url = format!("{base_url}/evil.bin");
        proxy.enqueue(
            TabId(1),
            &zero_protocol::message::FetchParams {
                request_id: 1,
                url: sub_url.clone(),
                method: "GET".into(),
                headers: vec![("X-Zero-Resource-Type".into(), "script".into())],
                body: None,
            },
        );
        let subresource = wait_for_completed_fetch(&mut proxy);
        let resource_types: Vec<&str> = subresource
            .headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("x-zero-resource-type"))
            .map(|(_, value)| value.as_str())
            .collect();
        assert_eq!(
            resource_types,
            vec!["script"],
            "服务器伪造实例须剥离，仅存浏览器推入实例"
        );
        assert!(
            !subresource
                .headers
                .iter()
                .any(|(name, value)| name.eq_ignore_ascii_case("x-zero-final-url")
                    && value == "https://evil.example/forged"),
            "伪造的 X-Zero-Final-URL 同样须剥离"
        );
        assert!(
            ProcessTabBackend::take_attachment_download(&subresource).is_none(),
            "伪造 document 头不得劫持子资源为下载"
        );

        // 请求 2：浏览器推入 document 资源类型 + octet-stream → 照常走下载。
        let doc_url = format!("{base_url}/doc.bin");
        proxy.enqueue(
            TabId(1),
            &zero_protocol::message::FetchParams {
                request_id: 2,
                url: doc_url,
                method: "GET".into(),
                headers: vec![("X-Zero-Resource-Type".into(), "document".into())],
                body: None,
            },
        );
        let document = wait_for_completed_fetch(&mut proxy);
        let download = ProcessTabBackend::take_attachment_download(&document)
            .expect("浏览器推入 document + octet-stream 应走下载");
        assert_eq!(download.filename, "doc.bin");
        server.join().unwrap();
    }

    fn wait_for_completed_fetch(proxy: &mut crate::fetch_proxy::TabFetchProxy) -> CompletedFetch {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let mut done = proxy.drain();
            if let Some(item) = done.pop() {
                return item;
            }
            assert!(std::time::Instant::now() < deadline, "fetch did not complete in time");
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    }
}

/// 顶层文档导航可内联渲染的 Content-Type essence 白名单：主类 text/image/audio/
/// video 全量可渲染；application 仅放行已知可渲染子类（含 `+xml` 后缀的 XML 派生
/// 类型）。其余 application 子类（octet-stream/zip/pdf 等）与其他主类浏览器无内联
/// 渲染能力 → 下载。无 '/' 的畸形值保守按可渲染处理，不扩大拦截。
fn is_inline_renderable_content_type(essence: &str) -> bool {
    let Some((main, sub)) = essence.split_once('/') else {
        return true;
    };
    match main {
        "text" | "image" | "audio" | "video" => true,
        "application" => {
            sub.ends_with("+xml")
                || matches!(
                    sub,
                    "xhtml+xml" | "xml" | "json" | "javascript" | "x-javascript" | "ecmascript"
                )
        }
        _ => false,
    }
}

/// 从 Content-Disposition 解析 filename，回退 URL 路径末段，再回退 download.bin。
/// 拒绝路径分隔符与空值（信任边界：响应头来自外部服务器）。URL 回退先剥
/// query/fragment 再取末段（如 `/download?file=report.zip` 落盘 `download`）——
/// `?`/`#` 不是合法文件名字符，Windows 写入会直接失败。
pub(crate) fn parse_attachment_filename(disposition: &str, url: &str) -> String {
    let sanitize = |raw: &str| -> Option<String> {
        let trimmed = raw.trim().trim_matches('"').trim();
        if trimmed.is_empty() {
            return None;
        }
        let cleaned: String = trimmed
            .chars()
            .map(|c| if c == '/' || c == '\\' { '_' } else { c })
            .collect();
        if cleaned == "." || cleaned == ".." {
            return None;
        }
        Some(cleaned)
    };
    for part in disposition.split(';') {
        let Some((name, value)) = part.trim().split_once('=') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case("filename")
            && let Some(name) = sanitize(value)
        {
            return name;
        }
    }
    // RFC 3986：query（`?...`）与 fragment（`#...`）不属于 path，先剥离。
    let no_fragment = url.split('#').next().unwrap_or(url);
    let path = no_fragment.split('?').next().unwrap_or(no_fragment);
    if let Some(last) = path.split('/').next_back()
        && let Some(name) = sanitize(last)
    {
        return name;
    }
    "download.bin".to_string()
}

/// 下载落盘防覆盖（D1）：`dir/filename` 已存在时按 Chrome 惯例在扩展名前追加
/// " (n)"（n 从 1 起递增，取首个不存在的候选名）。无扩展名（含点首文件名，
/// 如 ".gitignore"）整体作主干、在末尾追加。只计算文件名，不改文件系统；
/// 存在性检查与实际写盘之间留有理论竞窗，与 Chrome 同口径可接受。
pub(crate) fn dedupe_download_filename(dir: &std::path::Path, filename: &str) -> String {
    if !dir.join(filename).exists() {
        return filename.to_string();
    }
    let (stem, ext) = match filename.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, Some(ext)),
        _ => (filename, None),
    };
    let mut n = 1u32;
    loop {
        let candidate = match ext {
            Some(ext) => format!("{stem} ({n}).{ext}"),
            None => format!("{filename} ({n})"),
        };
        if !dir.join(&candidate).exists() {
            return candidate;
        }
        n += 1;
    }
}
