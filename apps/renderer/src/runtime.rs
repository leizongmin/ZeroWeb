//! Shared renderer role implementation.

#[path = "automation.rs"]
mod automation;
// t-p106 诊断：automation 仪拍辅助经 runtime 再导出，供 js_worker（ sibling 模块，
// automation 本身私有）走 `crate::runtime::automation_trace_*` 使用。
pub(crate) use automation::{automation_trace_enabled, automation_trace_epoch_ms, automation_trace_line};

use zero_page_runtime::{FormControlStateStore, FrameInvalidation, FrameTransaction, PageInteractionState};
use zero_webview::AsyncPageLoad;

use crate::ipc_fetch::{InflightIpcFetches, IpcAsyncFetchHost, StubAsyncFetchHost};
use crate::ipc_indexed_db::IndexedDbResponseRouter;
use crate::ipc_service_worker::{ServiceWorkerIpcClient, ServiceWorkerResponseRouter};
use crate::{compositor_publish_thread, error_page, ipc_indexed_db, page_scripts, paint_export, sandbox, text_metrics};

use crate::js_worker::RendererJsWorker;
use crate::page_scripts::{DomDispatchResult, PageScriptContext, dispatch_dom_event};
use crate::script_prefetch::{PendingDynamicScripts, PendingScriptPrefetch};
use crate::service_worker_host;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(test)]
use std::sync::mpsc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use std::io;
use zero_engine::animation::compositor_export::ExportedAnimationDeclaration;
use zero_engine::{
    DomEventDetail, MediaType, PrefersColorSchemeValue, query_text_from_html, script_set_ready_state,
    script_set_visibility, script_set_visibility_state, selector_from_element_hit, set_char_measure_fn,
    set_fallback_line_metrics_fn, set_hmtx_measure_fn, set_text_shape_fn, set_underline_metrics_fn,
};
use zero_protocol::IpcChannel;
use zero_protocol::message::{
    DispatchDomEventParams, DispatchDomEventResultParams, DragInputParams, DragInputPhase, DragInputResultParams,
    FetchParams, FetchResponseParams, FocusChangeInfo, FramePublishMode, HitTestElementResultParams, HitTestLinkParams,
    HitTestLinkResultParams, ImeEventParams, ImeEventType, IndexedDbConnectionEventAckParams,
    IndexedDbConnectionEventParams, IpcColorScheme, IpcMediaType, IpcMessage, IpcMessageKind, IpcPrintOrientation,
    KeyboardEventParams, LoadHtmlParams, MouseEventParams, NavigateParams, NavigationCommittedParams,
    NavigationStartedParams, PointerLockChangedParams, PointerLockInputParams, PointerLockInputPhase,
    ScrollEventParams, ServiceWorkerHostCommandParams, SetColorSchemeParams, SetMediaTypeParams,
    SetPrintPageSetupParams, SetViewportParams, StorageOpParams, TabNavigateRequestParams,
};
use zero_protocol::transport::PipeTransport;
use zero_protocol::{
    CompositorAnimationDeclaration, CompositorAnimationStateParams, ProcessRole, compositor_animations_enabled,
    is_disconnected_channel_message, monotonic_now_ns,
};

/// 渲染进程 → 浏览器 IPC 发送端（stdout）。
type IpcOutbound = PipeTransport<io::Empty, Box<dyn io::Write + Send>>;
type LoadedFontMetadata<'a> = (
    Option<&'a [zero_render_foundation::font::OpenTypeFeature]>,
    Option<&'a [zero_render_foundation::font::OpenTypeVariation]>,
    &'a [(u32, u32)],
    Option<f32>,
);

fn browser_ipc_disconnected(err: &str) -> bool {
    is_disconnected_channel_message(err)
}

/// ZW_RESIZE_TRACE=1 时启用窗口 resize 链路诊断（t11）。进程级快照：入口读一次，
/// 热路径只做 bool 判断（不做逐事件 getenv）。
static RESIZE_TRACE: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var("ZW_RESIZE_TRACE").is_ok());

/// ZW_RESIZE_TRACE=路径 时追加写该文件——桌面 renderer 的 stderr 被浏览器按
/// 16KB 截尾捕获，跨进程时序分析需要完整时间线；`=1` 时走 stderr（单测/headless）。
static RESIZE_TRACE_FILE: std::sync::LazyLock<std::sync::Mutex<Option<std::fs::File>>> =
    std::sync::LazyLock::new(|| match std::env::var("ZW_RESIZE_TRACE") {
        Ok(path) if path != "1" => {
            std::sync::Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(path).ok())
        }
        _ => std::sync::Mutex::new(None),
    });

/// t8 诊断基座：主循环消息分发计时（`ZW_MAINLOOP_TRACE` 启用，三态模式同上）。
/// 每次 dispatch_message 计墙钟，>200ms 落一行「消息 kind + 耗时」——用于把 DDG
/// 键入后 35s 无响应归因到具体 handle_* 分支（worker 长臂已被
/// ZW_JS_WORKER_CENSUS 排除：247 臂全 0-1ms，卡顿在主循环自身）。
static MAINLOOP_TRACE_FILE: std::sync::LazyLock<std::sync::Mutex<Option<std::fs::File>>> =
    std::sync::LazyLock::new(|| match std::env::var("ZW_MAINLOOP_TRACE") {
        Ok(path) if path != "1" => {
            std::sync::Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(path).ok())
        }
        _ => std::sync::Mutex::new(None),
    });

/// T36/H3 诊断：导航派发链路分段仪拍总门（`ZW_NAV_DISPATCH_TRACE=1` 启用）。
/// 进程级惰性快照——主循环/导航路径零 env 读取（同 [`MAINLOOP_TRACE_FILE`] 惯例）。
/// 开启后三处透出（均 tracing INFO，经 `ZW_RENDERER_STDERR_ECHO=1` 与 T30 装载
/// 里程碑同管道对时）：
/// ① 主循环逐迭代 busy 分段表（busy ≥2ms 才落行，`navtrace: iter`）；
/// ② 导航类消息主循环拾取行（含统一命令队列深度，`navtrace: nav-pickup`）；
/// ③ `navigate_with` 内部分段（worker 复位等待/发送/文档态准备，`navtrace: nav-internal`）。
static NAV_DISPATCH_TRACE: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| match std::env::var("ZW_NAV_DISPATCH_TRACE") {
        Ok(v) => !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("false"),
        Err(_) => false,
    });

/// T73/G2 诊断：帧发布仪拍总门（`ZW_FRAME_PUBLISH_TRACE=1` 启用）。
/// 进程级惰性快照——发布热路径零 env 读取（同 [`NAV_DISPATCH_TRACE`] 惯例）。
/// 开启后在 `publish_render_with_layout` 帧发送前透出一行 INFO（frame_id/
/// surface/epoch/进程相对时刻/发布模式），与 compositor 侧 `帧 #{frame_id}`
/// 日志对号即可判定帧提交→光栅的归属（H1/H2 分辨，claimtrace-result §5 E1）。
static FRAME_PUBLISH_TRACE: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| match std::env::var("ZW_FRAME_PUBLISH_TRACE") {
        Ok(v) => !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("false"),
        Err(_) => false,
    });

/// 刀 9z-H：帧发布时间线文件 sink（env 值=路径；仅 "1" 时落 tracing INFO。
/// renderer 子进程 stderr 不汇入浏览器管道——文件面为唯一可靠通道
/// （MODULE_TIMING_FILE 同型）。
static FRAME_PUBLISH_SINK: std::sync::LazyLock<std::sync::Mutex<Option<std::fs::File>>> =
    std::sync::LazyLock::new(|| match std::env::var("ZW_FRAME_PUBLISH_TRACE") {
        Ok(v) if !v.is_empty() && v != "1" => {
            std::sync::Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(v).ok())
        }
        _ => std::sync::Mutex::new(None),
    });

/// 帧发布仪拍的进程相对时刻基准（门开才读取，门关无系统调用）。
static FRAME_PUBLISH_T0: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);

/// T36/H3 仪拍辅助：门开取当前时刻，门关恒 `None`（热路径零系统调用）。
#[inline]
fn nav_trace_t0() -> Option<std::time::Instant> {
    if *NAV_DISPATCH_TRACE {
        Some(std::time::Instant::now())
    } else {
        None
    }
}

/// ZW_RESIZE_TRACE 诊断输出（epoch 毫秒时间戳，与 browser 侧 trace 对齐时序）。
fn resize_trace(msg: impl std::fmt::Display) {
    if !*RESIZE_TRACE {
        return;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    let line = format!("[ZW_RESIZE_TRACE] t={now} renderer {msg}\n");
    if let Ok(mut guard) = RESIZE_TRACE_FILE.lock()
        && let Some(file) = guard.as_mut()
    {
        use std::io::Write;
        let _ = file.write_all(line.as_bytes());
    } else {
        eprint!("{line}");
    }
}

/// Legacy DispatchDomEvent 键盘通道专用：判定 key 是否为单字符可打印键（向 input/
/// textarea 注入字符）。多字符 key 名（"Enter"/"Backspace"/"ArrowLeft"/"Shift"/"Tab"…）
/// 与控制字符排除。CDP KeyboardEvent 通道不再用此启发式（text 字段为忠实判据）。
fn is_printable_key(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(c) if !c.is_control() => chars.next().is_none(),
        _ => false,
    }
}

/// P1a change-on-blur：读表单元素的「当前值」用于失焦 change 比对。textarea 的 value 是其
/// **文本内容**（R2702 value↔内容映射，非 value 属性）；input 取 value 属性。select 不走此路径
/// （change 在 click 派发）。host 侧 blur_focused/focus_target/focus_via_tab 共用。
fn read_input_value_for_change(html: &str, selector: &str) -> String {
    if zero_engine::query_tag_from_html(html, selector).eq_ignore_ascii_case("textarea") {
        zero_engine::query_text_from_html(html, selector)
    } else {
        zero_engine::query_attr_from_html(html, selector, "value")
    }
}

use zero_render_foundation::font::loader::FontLoader;

/// 单帧渲染预算（ms）——与 tab_worker 对齐，每 tick 推进一小步后归还 IPC 循环。
const RENDER_FRAME_BUDGET_MS: f64 = 16.0;
/// 分阶段加载最长 wall-clock 时间（复杂页面如 qq.com 布局可能需数十秒）。
const PAGE_LOAD_DEADLINE: Duration = Duration::from_secs(120);
/// 无 IPC 消息时推进 pending load 的轮询间隔。
const LOAD_TICK_INTERVAL: Duration = Duration::from_millis(16);
/// renderer 的 parse/style/layout/paint 调用链在 Windows GUI 入口线程的默认栈上会溢出。
/// 使用固定的独立运行栈，保留 multi-process/compositor 路径，不因复杂页面退化为单进程。
/// 仅非 macOS 平台使用（macOS 上 run_on_renderer_stack 被 cfg 排除，避免 clippy 未使用告警）。
#[cfg(not(target_os = "macos"))]
const RENDERER_RUNTIME_STACK_SIZE: usize = 16 * 1024 * 1024;

/// 单个 renderer surface 的帧发布状态。
struct FramePublishState {
    /// 页面绘制帧的 Browser IPC 发布模式。
    mode: FramePublishMode,
    /// 由 renderer id 提供的稳定 surface 标识。
    surface_id: u64,
    /// 下一次实际页面绘制使用的单调帧序号。
    next_frame_id: u64,
}

impl FramePublishState {
    /// 为指定 renderer 创建帧发布状态。
    fn new(renderer_id: u64, mode: FramePublishMode) -> Self {
        Self {
            mode,
            surface_id: renderer_id,
            next_frame_id: 1,
        }
    }

    /// 更新后续页面帧的发布模式。
    fn set_mode(&mut self, mode: FramePublishMode) {
        self.mode = mode;
    }
}

fn epoch_ms_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
        * 1000.0
}

/// 当前文档的 Navigation Timing 采集状态（epoch 毫秒，发射时由 shim 换算为相对值）。
#[derive(Default)]
struct NavigationTimingState {
    nav_start_epoch_ms: f64,
    fetch_start_epoch_ms: f64,
    response_start_epoch_ms: f64,
    response_end_epoch_ms: f64,
    dom_loading_epoch_ms: f64,
    dom_interactive_epoch_ms: f64,
    dcl_event_epoch_ms: f64,
    dom_complete_epoch_ms: f64,
    load_event_start_epoch_ms: f64,
    load_event_end_epoch_ms: f64,
    protocol: String,
    encoded_body_size: u64,
    decoded_body_size: u64,
    status: u16,
}

impl NavigationTimingState {
    fn begin(now: f64) -> Self {
        Self {
            nav_start_epoch_ms: now,
            fetch_start_epoch_ms: now,
            dom_loading_epoch_ms: now,
            ..Default::default()
        }
    }

    fn js_update(&self) -> String {
        let values = serde_json::json!({
            "navigationStart": self.nav_start_epoch_ms,
            "fetchStart": self.fetch_start_epoch_ms,
            "domainLookupStart": self.fetch_start_epoch_ms,
            "domainLookupEnd": self.fetch_start_epoch_ms,
            "connectStart": self.fetch_start_epoch_ms,
            "connectEnd": self.fetch_start_epoch_ms,
            "secureConnectionStart": 0.0,
            "requestStart": self.fetch_start_epoch_ms,
            "responseStart": self.response_start_epoch_ms,
            "responseEnd": self.response_end_epoch_ms,
            "domLoading": self.dom_loading_epoch_ms,
            "domInteractive": self.dom_interactive_epoch_ms,
            "domContentLoadedEventStart": self.dcl_event_epoch_ms,
            "domContentLoadedEventEnd": self.dcl_event_epoch_ms,
            "domComplete": self.dom_complete_epoch_ms,
            "loadEventStart": self.load_event_start_epoch_ms,
            "loadEventEnd": self.load_event_end_epoch_ms,
            "protocol": self.protocol,
            "transferSize": self.encoded_body_size,
            "encodedBodySize": self.encoded_body_size,
            "decodedBodySize": self.decoded_body_size,
            "responseStatus": self.status,
        });
        format!("try{{if(globalThis.__zwPerfSetNavigationTiming)__zwPerfSetNavigationTiming({values})}}catch(_e){{}};")
    }
}

/// 进行中的分阶段页面加载（异步 tick，不阻塞 IPC 消息循环）。
struct PendingLoad {
    load: AsyncPageLoad,
    page_url: String,
    deadline: Instant,
    run_scripts_after: bool,
    emit_load_complete: bool,
    /// DCL 里程碑（样式应用、图片/字体未齐）是否已上报——每次加载至多一次。
    dcl_sent: bool,
    /// 协议层 NavigationCommitted/LoadComplete 是否已上报（lazy 图片/字体继续
    /// 加载时不重复上报，避免 load 事件无限推迟或重复）。
    load_complete_emitted: bool,
}

/// M2-S1b（compositor-animation-continuity）：renderer 侧合成动画导出状态——
/// 声明代际 + 已发送集合（变化检测）+ 单调钟锚点缓存 + S2b 终结判定面 + S3a 取消差分面。
struct AnimationExportState {
    /// 声明所属导航世代（与 renderer `navigation_epoch` 对齐；换代即重置）。
    epoch: u64,
    /// 已发送声明代际（同一 (surface, epoch) 内单调递增；声明集变化时 +1）。
    generation: u64,
    /// 最近一次发送的声明全集（`None` = 未发送过；协议契约全量替换，比较判变）。
    sent: Option<Vec<CompositorAnimationDeclaration>>,
    /// animation_id → 首次导出时刻（共享单调钟 ns；`start_monotonic_ns` = 锚点 +
    /// engine `start_time_s`*1e9，S1b 导出域 start 恒 0）。动画消失即剪除，重新
    /// 出现按重新开始记新锚点（CSS animation 重新触发语义）。
    anchors: HashMap<u64, u64>,
    /// M2-S2b：最近导出的 engine 域声明（终结事件需要的 name/element_selectors
    /// 不在协议声明上——按 animation_id 与 `sent` 配对）。
    engine_decls: Vec<ExportedAnimationDeclaration>,
    /// M2-S2b：已派发 animationend 的动画 id（exactly-once 去重，S2 FR-7）。
    /// 导航换代经 `Self::new` 整表清空——epoch 是状态体单值域（换代整体重置），
    /// 无 (epoch, id) 复合键必要；旧代声明随 `sent` 替换消失，跨代重放被双重阻断。
    finished_reported: HashSet<u64>,
    /// M2-S3a：已派发 animationcancel 的动画 id（exactly-once 去重，S3 场景 c；
    /// `finished_reported` 同款换代清空纪律，跨代无 cancel 回放）。
    cancelled_reported: HashSet<u64>,
    /// M2-S3a：代际差分检出的取消/补发终结事件（`advance` 内产出，
    /// [`Self::drain_animation_events`] 与惰性终结事件同点出队——事件派发时刻
    /// 与 publish 解耦，与 S2b 唤醒时点复用）。
    pending_events: Vec<zero_engine::AnimationEvent>,
    /// M2-S3b：暂停冻结态——animation_id → 冻结时刻的活跃时长（秒；键存在 = 暂停中）。
    /// play-state paused 翻转时冻结当刻活跃相位进声明 `frozen_phase_s`（墙钟无关 →
    /// 声明字节稳定零 churn，RFC §2.2 start 重映射否决案的协议承载）；恢复时重基
    /// 锚点（暂停时长不计入活跃时长）。消失剪除镜像 `anchors`，换代/域退出清空。
    paused_frozen: HashMap<u64, f64>,
}

impl AnimationExportState {
    /// 指定导航世代的新状态。
    fn new(epoch: u64) -> Self {
        Self {
            epoch,
            generation: 0,
            sent: None,
            anchors: HashMap::new(),
            engine_decls: Vec::new(),
            finished_reported: HashSet::new(),
            cancelled_reported: HashSet::new(),
            pending_events: Vec::new(),
            paused_frozen: HashMap::new(),
        }
    }

    /// 推进导出状态，返回本帧需发送的 protocol 声明全集（`None` = 与最近一次发送
    /// 相同，零消息）。
    ///
    /// `epoch` 换代重置代际与锚点（声明随 epoch 携带，compositor 按 (surface, epoch)
    /// 对齐丢弃旧代）；锚点按本帧声明集重建——保留既有 id 原锚点，新 id 记 `now`，
    /// 消失 id 剪除（重现按重新开始，CSS animation 重新触发语义）。换算失败的声明
    /// 整条丢弃（不发送部分声明）。
    fn advance(
        &mut self,
        epoch: u64,
        now: u64,
        declarations: &[ExportedAnimationDeclaration],
    ) -> Option<Vec<CompositorAnimationDeclaration>> {
        if self.epoch != epoch {
            *self = Self::new(epoch);
        }
        // M2-S3a：同代际导出集差分（取消判定单一权威；S2b 惰性终结同构——真实
        // renderer 走 `render_html`，引擎动画时钟冻结，engine 运行时对导出域动画的
        // 完成与取消均不可见）。「上代有、本代无」按上一条协议声明的采样结果分型：
        // 已终结 → 补发 animationend（样式移除与自然完成同帧时终态优先，不发 cancel）；
        // 未终结 → animationcancel（声明消失即取消：name 移除 / display:none / 导出
        // 规则拒绝，RFC §2.1 已知简化）。事件入 `pending_events` 恰一次去重，由
        // `drain_animation_events` 出队派发；换代重置后上代集为空，天然无跨代回放。
        let current_ids: HashSet<u64> = declarations.iter().map(|d| d.animation_id).collect();
        for previous in &self.engine_decls {
            if current_ids.contains(&previous.animation_id) {
                continue;
            }
            let id = previous.animation_id;
            if self.finished_reported.contains(&id) || self.cancelled_reported.contains(&id) {
                continue;
            }
            // 采样基准 = 上代已发送声明（与 compositor 同一采样器）；转换失败未发送
            // 过的消失声明无采样基准，按取消上报且 elapsedTime 取声明计时（R347 口径）。
            let sent_declaration = self
                .sent
                .as_ref()
                .and_then(|sent| sent.iter().find(|d| d.animation_id == id));
            let (kind, elapsed) = match sent_declaration {
                Some(declaration) => {
                    let total = declaration
                        .timing
                        .iterations
                        .map_or(f64::INFINITY, |it| it * declaration.timing.duration_ms / 1000.0);
                    if zero_protocol::animation::sample_declaration(declaration, now).finished {
                        // 有限动画必 Some（infinite 恒 finished=false）；防御 None 跳过。
                        match declaration.timing.iterations {
                            Some(iterations) => (
                                zero_engine::AnimationEventKind::End,
                                iterations * declaration.timing.duration_ms / 1000.0,
                            ),
                            None => continue,
                        }
                    } else {
                        // 取消时刻的活跃时长（CSS Animations §animationcancel，延迟
                        // 不计入；clamp 防声明时钟与采样钟的亚帧漂移出负/超总时长）。
                        // M2-S3b：暂停中的取消取冻结相位——暂停时长不计入活跃时长，
                        // 墙钟差会把整段暂停错记为活跃。
                        let active = declaration.frozen_phase_s.unwrap_or_else(|| {
                            (now as f64 - declaration.start_monotonic_ns as f64) / 1e9
                                - declaration.timing.delay_ms / 1000.0
                        });
                        (zero_engine::AnimationEventKind::Cancel, active.clamp(0.0, total))
                    }
                }
                None => {
                    let iterations = previous.iterations.unwrap_or(1.0);
                    (
                        zero_engine::AnimationEventKind::Cancel,
                        iterations * previous.duration_s,
                    )
                }
            };
            match kind {
                zero_engine::AnimationEventKind::End => {
                    self.finished_reported.insert(id);
                }
                _ => {
                    self.cancelled_reported.insert(id);
                }
            }
            let Some(selector) = previous.element_selectors.first() else {
                continue;
            };
            self.pending_events.push(zero_engine::AnimationEvent {
                kind,
                selector: selector.clone(),
                // renderer cssa 路径无 NodeId——node_key=0，flush 重锚原样保留（刀71）。
                node_key: 0,
                name: previous.name.clone(),
                elapsed,
            });
        }
        self.engine_decls = declarations.to_vec();
        let previous_anchors = std::mem::take(&mut self.anchors);
        self.anchors = declarations
            .iter()
            .map(|declaration| {
                let anchor = previous_anchors.get(&declaration.animation_id).copied().unwrap_or(now);
                (declaration.animation_id, anchor)
            })
            .collect();
        // M2-S3b：暂停态机（RFC §2.2，协议显式承载冻结相位）。false→true 翻转冻结
        // 当刻活跃相位（`frozen_phase_s` 恒定 → 声明字节稳定，发送闸门零 churn）；
        // true→false 重基锚点使采样自冻结相位继续且暂停时长不计入活跃时长。重基须
        // 先于换算（换算的 start 取自锚点），冻结附着后于换算。
        for declaration in declarations {
            let Some(anchor) = self.anchors.get(&declaration.animation_id).copied() else {
                continue;
            };
            if declaration.paused {
                let delay_s = declaration.delay_s;
                self.paused_frozen
                    .entry(declaration.animation_id)
                    .or_insert_with(|| (now as f64 - anchor as f64) / 1e9 - delay_s);
            } else if let Some(frozen) = self.paused_frozen.remove(&declaration.animation_id) {
                let rebased = now as f64 - declaration.delay_s * 1e9 - frozen * 1e9;
                self.anchors.insert(declaration.animation_id, rebased.max(0.0) as u64);
            }
        }
        // 消失剪除镜像 `anchors`（暂停中声明消失走 S3a 差分取消，冻结值随剪除回收）。
        self.paused_frozen.retain(|id, _| self.anchors.contains_key(id));
        let mut converted: Vec<CompositorAnimationDeclaration> = declarations
            .iter()
            .filter_map(|declaration| paint_export::animation_declaration_to_ipc(declaration, &self.anchors))
            .collect();
        // M2-S3b：冻结相位附着——暂停中的声明墙钟无关（采样器读 `frozen_phase_s`），
        // 后续帧集合判等稳定零消息；恢复帧 frozen 已移除，声明回落墙钟采样。
        for declaration in &mut converted {
            if let Some(frozen) = self.paused_frozen.get(&declaration.animation_id) {
                declaration.frozen_phase_s = Some(*frozen);
            }
        }
        // 集合判等：声明列按 animation_id 排序跨帧稳定（engine 导出契约），
        // Vec 逐元素判等即集合判等。
        if self.sent.as_ref() == Some(&converted) {
            return None;
        }
        self.generation += 1;
        self.sent = Some(converted.clone());
        Some(converted)
    }

    /// 退出导出域（flag 关 / Legacy 模式）的清理：发过声明才需要发空集（compositor
    /// 最新生效全量替换语义）。返回是否需要发送。
    fn deactivate(&mut self) -> bool {
        if self.sent.is_none() {
            return false;
        }
        self.generation += 1;
        self.sent = None;
        self.anchors.clear();
        self.engine_decls.clear();
        self.finished_reported.clear();
        // M2-S3a：域退出（flag 关 / Legacy）不派发积压事件（导出面整体消失不等于
        // 页面动画取消——compositor 侧回落基线由 deactivate 空集清理承接）。
        self.cancelled_reported.clear();
        self.pending_events.clear();
        self.paused_frozen.clear();
        true
    }

    /// M2-S2b/S3a：惰性动画事件出队——先出 `advance` 代际差分积压的取消/补发终结
    /// 事件，随后对最近发送的声明集按共享单调钟采样（与 compositor 同
    /// `sample_declaration`），新终结（finished 且未 reported）产出 `animationend`
    /// 并登记。重复调用/重复唤醒对同动画不重发（exactly-once，S2 FR-7 / S3 场景 c）。
    ///
    /// elapsedTime = duration × iterations（镜像 engine tick 结束分支，CSS Animations
    /// §animationend——延迟不计入，与派发时刻解耦，S2 FR-8）；selector 取声明选择器
    /// 候选首个（`unique_selector_for_node` 形态，与引擎既有事件选择器同函数）。
    fn drain_animation_events(&mut self, now: u64) -> Vec<zero_engine::AnimationEvent> {
        let mut events = std::mem::take(&mut self.pending_events);
        let Some(sent) = self.sent.as_ref() else {
            return events;
        };
        for declaration in sent {
            if !zero_protocol::animation::sample_declaration(declaration, now).finished {
                continue;
            }
            if !self.finished_reported.insert(declaration.animation_id) {
                continue;
            }
            let Some(engine) = self
                .engine_decls
                .iter()
                .find(|d| d.animation_id == declaration.animation_id)
            else {
                continue;
            };
            let Some(selector) = engine.element_selectors.first() else {
                continue;
            };
            // 已终结（finite）声明 iterations 必为 Some（infinite 恒 finished=false）；
            // 防御 None 跳过——不发错值事件。
            let Some(iterations) = declaration.timing.iterations else {
                continue;
            };
            events.push(zero_engine::AnimationEvent {
                kind: zero_engine::AnimationEventKind::End,
                selector: selector.clone(),
                // renderer cssa 路径无 NodeId——node_key=0，flush 重锚原样保留（刀71）。
                node_key: 0,
                name: engine.name.clone(),
                elapsed: iterations * declaration.timing.duration_ms / 1000.0,
            });
        }
        events
    }
}

/// 渲染进程运行时状态。
pub(crate) struct RendererRuntime {
    /// 向浏览器写入 IPC（stdout）。
    outbound: IpcOutbound,
    /// 浏览器 → 渲染进程消息（stdin 读线程填充）。
    inbound_rx: Receiver<IpcMessage>,
    /// 持有 IPC reader/router 线程 JoinHandle（仅保活，不被读；drop 即分离线程）。
    #[allow(dead_code)]
    inbound_threads: Vec<JoinHandle<()>>,
    /// 当前视口（CSS 逻辑像素），随 SetViewport 更新；publish 用。
    viewport: (u32, u32),
    /// S11：宿主媒体上下文（matchMedia 用户偏好；js_worker `__zw_match_media` 消费）。
    media_ctx: Arc<std::sync::Mutex<zero_css_parser::media_query::MediaContext>>,
    /// 当前窗口设备缩放因子，仅用于 compositor 位图的光栅分辨率。
    device_scale_factor: f32,
    /// 页面运行时（B3：渲染/字体/脚本/hit-test 全经 WebView，与 tabworker 同一页面运行时）。
    webview: Option<zero_webview::WebView>,
    /// 字体加载器：为 paint 阶段提供真实字符 advance。
    font_loader: FontLoader,
    /// 基础字体字节共享，导航重置无需重复读取系统字体。
    base_font_loader: FontLoader,
    /// 当前文档下载字体；系统字体继续使用双方约定的基础字体表。
    downloaded_font_ids: std::collections::HashSet<u32>,
    /// 当前主字体 id。
    font_id: Option<u32>,
    /// 当前 URL。
    current_url: Option<String>,
    /// 消息 ID 计数器。
    next_msg_id: u64,
    /// Fetch 请求 ID 计数器。
    next_fetch_id: u64,
    /// 渲染进程 ID。
    renderer_id: u64,
    /// 当前 renderer surface 的页面帧发布状态。
    frame_publish: FramePublishState,
    /// 一个外部输入消息及其同步 JS 回调共享的帧事务。
    frame_transaction: FrameTransaction,
    /// 事务内最后一个非空标题；在事务边界与页面帧一起提交。
    pending_frame_title: Option<String>,
    /// 最近一次发送给 browser 的页面标题，用于脚本 title 变更去重。
    last_published_title: Option<String>,
    /// 事务内发布是否允许补抓图片资源。
    pending_frame_network_fetch: bool,
    /// 焦点变化触发的整页重绘待办：先处理已排队的输入（mouseup/click），队列空闲
    /// 或导航重置时再处理（对齐主流浏览器不在 mousedown 里同步整页重排/重绘阻塞点击）。
    pending_focus_repaint: bool,
    /// 导航历史栈。
    history: Vec<String>,
    /// 历史条目文档快照（索引 → outerHTML）：导航离开前派发 pagehide 后抓取，
    /// 回退/前进命中时直接恢复，近似 bfcache 的页面状态保留语义。
    history_pages: HashMap<usize, String>,
    /// 当前历史索引。
    history_index: usize,
    /// 等待处理的浏览器侧命令统一队列（fetch 阻塞 recv 时暂存）。T27 返修3（RC2-F1）：
    /// 元素从裸 `IpcMessage` 改为 [`DeferredCommand`]——等待窗扣压的 POST 导航意图按
    /// 到达时刻并入同一队列，主循环按单一 FIFO 回放，所有交错（先 POST 后导航/先导航
    /// 后 POST/多 POST 混合）终态=最后到达的导航意图。此前「独立 POST 队列 + drain
    /// 门控 deferred_inbound 为空」只保证积压先于 POST：POST 先暂存、导航后到时
    /// （导航先回放、drain 弹出 POST 反超），终态错。
    deferred_inbound: VecDeque<DeferredCommand>,
    /// T27-P35：在途阻塞 fetch 等待深度（0 = 无）。>0 时再入阻塞 fetch 返回 Err，
    /// 防输入派发触发嵌套等待吞走外层 FetchResponse。
    ipc_fetch_depth: u8,
    /// t2-pb1 fix#15：挂起中的自动化 Evaluate 回复（worker 长臂时主循环 2s 放行，
    /// 主循环每轮轮询补答；automation::PendingAutomationReply）。
    pending_automation_replies: Vec<automation::PendingAutomationReply>,
    /// RFC 4.1：compositor 帧 IPC 异步发布线程（默认启用，`=0` 可诊断性禁用）。
    compositor_publish: Option<compositor_publish_thread::CompositorPublishThread>,
    /// M2-S1b：合成动画导出状态（声明代际/锚点；随导航与发布模式维护）。
    animation_export: AnimationExportState,
    /// 当前页面 HTML（脚本执行后同步更新）。
    cached_html: String,
    /// 当前页面附加 CSS。
    cached_css: String,
    /// JS 执行 worker。
    js_worker: RendererJsWorker,
    /// T13 R1：延迟回收调度器——锚点 = webview loading 翻转沿（主循环 tick 消费
    /// 闩），D 后到点触发主侧批量回收并向 worker 投递延迟回收；窗口证据与命中
    /// 语义预注册见 bench/results/t13-rework-frozen.md。
    reclaim_sched: crate::mem_reclaim::DeferredReclaimScheduler,
    /// 是否允许执行 JavaScript。
    javascript_enabled: bool,
    /// 最近一次交互目标选择器（键盘事件）。
    /// 页面指针与键盘/IME 焦点的统一路由状态。
    interaction: PageInteractionState,
    /// 当前焦点是否来自键盘导航（Tab/Shift+Tab）——UA 默认键盘焦点环的绘制条件。
    focus_from_keyboard: bool,
    /// 与浏览器 TabSnapshot 对齐的导航世代。
    navigation_epoch: u64,
    /// M3-S1c patch Register：导航世代共享槽（worker patch 发送器 lazy 首拍读取；
    /// handle_navigate/handle_load_html 与本地 `navigation_epoch` 同步 store）。
    navigation_epoch_shared: Arc<std::sync::atomic::AtomicU64>,
    /// 当前导航内的 Document 世代；新建 Document 时递增。
    document_generation: u64,
    /// 已发送图片 key（S8）：browser 端 ImageCache 已存则不再重传像素；navigation 重置。
    sent_image_keys: std::collections::HashSet<u64>,
    /// 异步分阶段加载（与 tab_worker 相同 tick 模型）。
    pending_load: Option<PendingLoad>,
    /// 页面 HTML/CSS/图片加载完成后的非阻塞脚本预取。
    pending_script_prefetch: Option<PendingScriptPrefetch>,
    /// 运行中页面插入的动态外链脚本宿主取回队列（完成回调里执行 + 派 load/error）。
    pending_dynamic_scripts: Option<PendingDynamicScripts>,
    /// 本文档中已经开始执行的外链脚本绝对 URL（含解析期与动态插入脚本）。
    executed_external_scripts: HashSet<String>,
    /// t3 返修 D2（qq-20261016-r1）：上次 mutation 队列非空 drain 的时刻——
    /// [`MUTATION_DRAIN_MIN_INTERVAL`] 连续 apply 节流的时钟源。
    last_mutation_drain: Option<std::time::Instant>,
    /// CDP `Page.addScriptToEvaluateOnNewDocument` 已登记脚本（跨文档持久；每个新文档
    /// 在页面脚本执行前整体执行——Chromium 语义，见 `after_page_html_loaded_with_cache`）。
    pre_document_scripts: Vec<String>,
    /// 进行中的非阻塞 IPC fetch（request_id → Receiver 完成端）。
    inflight_fetches: InflightIpcFetches,
    /// 当前文档 Navigation Timing 采集状态。
    nav_timing: Option<NavigationTimingState>,
    /// K1（T98）：持久化图片批量取回状态——publish 的 resolve 非阻塞收取已到达
    /// 缺图响应，其余由主循环 tick 收齐后触发重发布（渐进 pop-in）；导航复位。
    image_batch: crate::ipc_image_batch::ImageBatchState,
    /// media-playback D4（获点名 2026-09-05）：renderer 播放泵时钟原点（与桥 play
    /// nowMs=0 同源——tab_worker pump_epoch 同契约）+ 泵毫秒钟（js_worker 桥注册）。
    pump_epoch: std::time::Instant,
    pump_clock: std::sync::Arc<AtomicU64>,
    /// in-process 测试无 browser 进程时，避免阻塞 IPC / 子资源永久 pending。
    stub_network: bool,
    /// [`StubAsyncFetchHost`] 的预置应答表（测试注入 Ok 应答，如动态脚本成功路径）。
    stub_fetch_responses: HashMap<String, Result<String, String>>,
    /// P1a Slice 2b：observer host-tick 重入守卫——`publish_webview` 末尾触发 tick，tick 回调
    /// 若改 DOM → rerender → 再次 `publish_webview`；depth>0 时跳过 tick，防 tick→rerender→tick
    /// 链（observer 仅在 cross/size-change 时派发，本身收敛；此守卫为兜底，单次外部触发最多 2 次 publish）。
    observer_tick_depth: u32,
    /// 页面级 retained 文本表单控件状态（值、选区、焦点和 change 基线）。
    form_controls: FormControlStateStore,
    /// 子资源 fetch/decode 失败 `(kind, url)`。load 完成时从
    /// `AsyncPageLoad.take_failed_resources` drain 并 stash，脚本阶段经 `finish_page_load` 派 window 'error'。
    pending_resource_errors: Vec<(String, String)>,
    /// FR-009：资源元素最终状态。load 完成时 drain，脚本阶段提交 IDL 状态与规范事件。
    pending_resource_element_events: Vec<zero_webview::ResourceElementEvent>,
    /// R2944 mirror：stylesheet 元素级 load/error `(绝对 URL, "load"/"error")`。load 完成时 drain 并 stash，
    /// 脚本阶段经 `finish_page_load` 派 `__zw_dispatch_link_event`。
    pending_link_events: Vec<(String, &'static str)>,
    /// R2947：@font-face 加载结果 `(family, "loaded"/"error")`。load 完成时从
    /// `AsyncPageLoad.take_font_events` drain 并 stash，脚本阶段经 `finish_page_load` 派 FontFaceSet
    /// 'loadingdone'/'loadingerror' + 解析 `document.fonts.ready`。
    pending_font_events: Vec<(String, &'static str)>,
    /// t8o：脚本阶段收尾（finish_page_load，四类事件 stash 的唯一正常消费者）已跑——
    /// 其后完成的 load 迟到事件在 drain 点立即派发，不再滞留 stash 永不派发。
    /// 新文档脚本阶段起点复位（收尾未跑即 false，维持既有 stash→finish 派发序）。
    page_load_finish_dispatched: bool,
    /// 后台资源生命周期 M3：宿主可见性差分态（browser poll 前后台 tab 差分经 SetVisibility
    /// IPC 更新）。true = 页面隐藏（后台 tab）——rAF 泵门控停泵；跨导航经裸 state 脚本
    /// 重注入（新文档全局初态可见，无事件）。缺省 false（单 tab 恒前台语义）。
    page_hidden: bool,
    /// SW runtime 托管：browser 命令由 IPC reader 线程直接投递托管线程（求值/派发/
    /// 停止在独立线程执行，事件由托管线程直接回传——不经主循环，避免与同步
    /// automation 请求互等死锁）。本字段仅持有托管句柄的生命周期（Drop 时停线程）。
    #[allow(dead_code)]
    service_worker_host: Arc<service_worker_host::RendererServiceWorkerHost>,
}

/// kill-switch 纯值核心（自 env 读取拆出以便值矩阵单测钉语义）：仅字面 `"0"` 关断；
/// 未设 / 任意其他值（`"1"`、`"00"`、`"false"`…）一律 on。
fn predoc_enabled_for(env_value: Option<&str>) -> bool {
    !matches!(env_value, Some("0"))
}

/// CDP 预注入脚本 kill-switch：默认 on；`ZW_CDP_PREDOC_SCRIPTS=0` 关闭（renderer 忽略
/// 登记列表，browser 侧回落导航后重放旧行为——零回归）。
pub(crate) fn pre_document_scripts_enabled() -> bool {
    predoc_enabled_for(std::env::var("ZW_CDP_PREDOC_SCRIPTS").as_deref().ok())
}

/// 宿主焦点治理 kill-switch（slice22 focus governance）：默认 on——宿主焦点迁移（mousedown
/// 默认动作 / Tab 焦点导航）经 shim `__zw_host_focus`/`__zw_host_blur` 同步页面可见焦点状态
///（`document.activeElement`）并派发焦点事件；`ZW_HOST_FOCUS_STATE_SYNC=0` 回落旧
///「只派事件不更状态」路径（逐字节旧行为面——`document.activeElement` 停留在页面 JS 最后
/// `focus()` 的元素）。规范锚：HTML §6.5.2 focusing steps
/// <https://html.spec.whatwg.org/multipage/interaction.html#focusing-steps>。
pub(crate) fn host_focus_state_sync() -> bool {
    predoc_enabled_for(std::env::var("ZW_HOST_FOCUS_STATE_SYNC").as_deref().ok())
}

/// UI Events keypress 合成 kill-switch（slice23 input events）：默认 on——keydown 未取消
/// 且产生字符值（`KeyboardEventParams.text`）时，在字符插入默认动作前派发 `keypress`
///（Chrome/154 同桶序 keydown→keypress→beforeinput→input→keyup）。`ZW_KEYPRESS_SYNTH=0`
/// 回落不派发（off = base 逐字节事件序）。规范锚：UI Events 键盘事件序
/// <https://w3c.github.io/uievents/#events-keyboard-event-order>。
pub(crate) fn keypress_synth_enabled() -> bool {
    predoc_enabled_for(std::env::var("ZW_KEYPRESS_SYNTH").as_deref().ok())
}

/// media march 提交门（A2 Fix 2 + bg02-media 基线 v2 边沿拍）：播放中每拍提交；
/// `any_playing` true→false 切换拍（registry 侧全部流末停播）补交一拍——shim 侧
/// 唯一能观察 isEnded 的时机（ended 派发/loop 回卷 seek(0)+play），纯电平门在停播
/// 拍自断供给（paused 卡 false、时钟冻结、loop 属性失效——bg02 腿实测形态）。此后
/// 停播稳态恢复零提交。
fn media_march_submittable(javascript_enabled: bool, any_playing: bool, prev_playing: bool) -> bool {
    javascript_enabled && (any_playing || prev_playing)
}

impl RendererRuntime {
    /// 创建新的渲染进程运行时。
    pub(crate) fn new(renderer_id: u64) -> Self {
        zero_webview::enable_isolated_image_decoder();
        let (inbound_rx, inbound_thread) = ipc_indexed_db::spawn_ipc_inbound(io::stdin());
        let mut rt = Self::with_io(
            renderer_id,
            FramePublishMode::Compositor,
            Box::new(io::stdout()),
            inbound_rx,
        );
        rt.inbound_threads.push(inbound_thread);
        rt
    }

    /// 用指定出站 writer + 入站通道构造（`new()` 走 stdin/stdout；本方法供 in-process 测试，
    /// 是 B3 cutover 回归门的基础——renderer 是 bin，否则 wiring 无法单测）。
    fn with_io(
        renderer_id: u64,
        frame_publish_mode: FramePublishMode,
        outbound: Box<dyn io::Write + Send>,
        inbound_rx: Receiver<IpcMessage>,
    ) -> Self {
        let indexed_db_responses = IndexedDbResponseRouter::new();
        let service_worker_responses = ServiceWorkerResponseRouter::new();
        let (shared_writer, writer) = compositor_publish_thread::SharedWriter::new(outbound);
        let sw_runtime_host = Arc::new(service_worker_host::RendererServiceWorkerHost::new(
            compositor_publish_thread::SharedWriter::from_arc(Arc::clone(&writer)),
        ));
        let (inbound_rx, inbound_thread) = ipc_indexed_db::route_browser_ipc_inbound(
            inbound_rx,
            Arc::clone(&indexed_db_responses),
            Arc::clone(&service_worker_responses),
            Arc::clone(&sw_runtime_host),
        );
        let compositor_publish = if compositor_publish_thread::compositor_publish_threading_enabled() {
            Some(compositor_publish_thread::CompositorPublishThread::spawn(Arc::clone(
                &writer,
            )))
        } else {
            None
        };
        let outbound = PipeTransport::new(io::empty(), Box::new(shared_writer) as Box<dyn io::Write + Send>);
        let indexed_db_handler = ipc_indexed_db::indexed_db_handler(
            compositor_publish_thread::SharedWriter::from_arc(Arc::clone(&writer)),
            indexed_db_responses,
        );
        // M3-S1c patch 呈现面：writer Arc 在 service worker 客户端 move 前克隆（同
        // 一 stdout 锁——patch 帧原子性契约同 publish 线程）。
        let patch_writer = compositor_publish_thread::SharedWriter::from_arc(Arc::clone(&writer));
        let service_worker_client = ServiceWorkerIpcClient::new(
            compositor_publish_thread::SharedWriter::from_arc(writer),
            service_worker_responses,
        );
        // M3-S1c：导航世代共享槽——导航路径 store，worker patch Register lazy 首拍读取
        //（renderer 本地 `navigation_epoch` 的共享镜像；详见 handle_navigate/handle_load_html）。
        let navigation_epoch_shared = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let (font_loader, font_id, font_resolver) = load_system_fonts();
        set_char_measure_fn(text_metrics::measure_char);
        set_text_shape_fn(text_metrics::shape_text);
        set_hmtx_measure_fn(text_metrics::measure_text_hmtx);
        // R5300：字体 post 表下划线度量回调（装饰线 auto 位置/厚度）。
        set_underline_metrics_fn(text_metrics::underline_metrics);
        // R4376：回退链垂直度量回调（消费门禁 ZW_FALLBACK_LINE_METRICS，默认 on）。
        set_fallback_line_metrics_fn(text_metrics::fallback_line_metrics);
        // js-dom canvas 显示链路：绘制侧 registry 单实例——页面 JS 线程（js_worker_main
        // 的 `__zw_canvas_op`）与下方 WebView painter 共享同一 Arc。此前页面线程自建
        // 孤儿 registry，多进程路径 canvas 2D 位图从不进入绘制结果（2026-10-22 comp04a
        // 脚手架批定位；进程内路径不受影响）。参照 fetch_observed 单实例纪律。
        let canvas_registry =
            std::sync::Arc::new(std::sync::Mutex::new(zero_engine::js_dom_bridge::CanvasRegistry::new()));
        let js_worker = RendererJsWorker::spawn_with_handlers(
            renderer_id,
            indexed_db_handler,
            Some(service_worker_client),
            Arc::clone(&canvas_registry),
        );
        // S11：宿主媒体上下文与 js_worker 共享 cell（SetColorScheme/SetMediaType 更新，
        // worker `__zw_match_media` 求值消费）。
        let media_ctx = js_worker.media_ctx();
        // S14：fetch 观测包装——page fetch（fetch()/XHR 均走 `__zw_fetch` 的 handler cell）
        // 的请求/响应/失败生命周期推入 worker 观测队列（单一 Arc，runtime 持同队列 drain）
        // → headless `Network.*` 事件。**队列所有权**：唯一实例在 js_worker spawn 内创建，
        // runtime 经 accessor 取同 Arc——严禁本侧另建（S13 双实例错接教训）。
        #[cfg(not(test))]
        {
            let fetch_observed = js_worker.fetch_observed_queue();
            let fetch_observed = Arc::clone(&fetch_observed);
            let fetch_seq = Arc::new(std::sync::atomic::AtomicU64::new(0));
            let inner = crate::js_worker::default_fetch_handler(js_worker.page_fetch_inflight_registry());
            let observer: zero_engine::FetchHandler = Arc::new(move |req: &zero_engine::FetchRequest| {
                let seq = fetch_seq.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                if let Ok(mut q) = fetch_observed.lock() {
                    q.push((0u8, seq, req.url.clone(), req.method.clone(), 0u16, 0u64));
                }
                match inner(req) {
                    Ok(resp) => {
                        if let Ok(mut q) = fetch_observed.lock() {
                            q.push((1u8, seq, req.url.clone(), String::new(), resp.status, 0u64));
                            // S17：loadingFinished 阶段携带 body 字节数（headless 映射
                            // `Network.dataReceived`；body 文本长度 ≈ 传输字节数，
                            // body_bytes 二进制路径按原始字节计）。
                            let data_len = resp
                                .body_bytes
                                .as_ref()
                                .map_or_else(|| resp.body.len() as u64, |bytes| bytes.len() as u64);
                            q.push((2u8, seq, req.url.clone(), String::new(), 0u16, data_len));
                        }
                        Ok(resp)
                    }
                    Err(e) => {
                        if let Ok(mut q) = fetch_observed.lock() {
                            q.push((2u8, seq, req.url.clone(), String::new(), 0u16, 0u64));
                        }
                        Err(e)
                    }
                }
            });
            js_worker.set_fetch_handler(observer);
        }
        // t8k：WebSocket 生产宿主（zero_net::WebSocket + 泵线程；renderer 直连网络与
        // fetch 同位——factory 消费 bridge emitter）。
        js_worker.set_ws_handler(Arc::new(zero_engine::ws_bridge::default_net_ws_host));
        // 视口提示初值：renderer 默认 1280x800（webview config 同源）——快照换代后 shim
        // innerWidth/innerHeight 校正（headless 经 SetViewport 覆写为真实值）。
        js_worker.set_viewport_hint(1280, 800);
        // B3：renderer 内部持有 WebView，渲染/字体/脚本全经 WebView（与 tabworker 同一页面运行时）。
        // external_script 委派 js_worker（避免双 V8）；font_resolver 设到 WebView（paint 字体面）。
        let mut webview = zero_webview::WebView::new(zero_webview::WebViewConfig {
            width: 1280,
            height: 800,
            external_script: Some(js_worker.executor()),
            canvas_registry: Some(canvas_registry),
            ..Default::default()
        });
        webview.set_iframe_paint_collect(Some(js_worker.iframe_paint_collect_executor()));
        webview.set_font_resolver(font_resolver);
        // R2202 U1b-wiring 生产接通：注入 per-family 行度量（env-gated ZW_PERFONT_LINEHEIGHT=1，
        // 默认 dormant 零回归；激活后 line-height:normal 走真实 ascent−descent+line_gap）。
        webview.set_font_metric_map(font_loader.build_line_metric_map());
        // M2-S1b：合成动画导出开关 = flag × Compositor 发布模式（构造期定值；模式
        // 切换经 SetFramePublishMode 重同步）。flag 关 = webview 不导出 = 零行为变更。
        webview.set_compositor_animations(
            compositor_animations_enabled() && frame_publish_mode == FramePublishMode::Compositor,
        );
        // M2-S2a：flag 开启时注册 gCS 查询覆盖 provider（进程级一次性；表随声明代际
        // 发布，未发布/清空时 provider 恒 None → 查询零干扰）。flag 关不注册（FR-9：
        // 查询路径零注入）。
        if compositor_animations_enabled() {
            crate::query_overrides::register_provider();
            // M2-S3c：命中修正 provider 同点注册（flag 关不注册——hit_test 槽恒 None，
            // 命中路径零注入，FR-9 同款）。
            crate::query_overrides::register_hit_provider();
        }
        // M3-S1a：真线程 worker 宿主装填（ZW_THREADED_WORKERS flag 开时；query_overrides
        // 同点）。装填 = engine 桥槽（`__zw_worker_host_op` 回调注册的前提）+ 宿主线程；
        // flag 关不装填——shim `typeof` 守卫回落 same-realm worker（零行为，
        // workers-compat 钉住）。
        if zero_runtime_config::enabled_when_true("ZW_THREADED_WORKERS") {
            crate::worker_host::install(
                js_worker.priority_submitter(),
                patch_writer,
                renderer_id,
                Arc::clone(&navigation_epoch_shared),
                js_worker.rect_lookup_handler(),
            );
        }
        // M2c 后续（镜像 browser tab_worker）：播放器注册表注入 js_worker——
        // `__zwVideoBridge` 宿主桥（多进程路径媒体播放真值面；async_load settle 写入
        // 与桥读取同一 Arc 实例）。
        // media-playback D4：泵时钟先于桥注册创建（原点 = 构造时刻）——桥 play 的
        // nowMs=0 翻译为泵时钟现值，registry play 锚与主循环泵 tick 同源（tab_worker
        // 泵时钟注入同款）。
        let pump_clock: Arc<AtomicU64> = Arc::new(AtomicU64::new(0));
        let pump_epoch = std::time::Instant::now();
        js_worker.set_video_players(webview.video_players(), Some(Arc::clone(&pump_clock)));
        // media-audio M3（镜像 browser tab_worker）：Web Audio 注册表注入 js_worker——
        // `__zwWA*` 宿主桥（多进程路径 AudioContext 最小面 NullSink 可观测；
        // 音频泵 advance 在 renderer 主循环节拍，与 tab 路径 1ms 泵同构）。
        js_worker.set_webaudio(webview.webaudio());
        Self {
            outbound,
            inbound_rx,
            inbound_threads: vec![inbound_thread],
            viewport: (1280, 800),
            media_ctx,
            device_scale_factor: 1.0,
            webview: Some(webview),
            base_font_loader: font_loader.duplicate(),
            font_loader,
            downloaded_font_ids: Default::default(),
            font_id,
            current_url: None,
            next_msg_id: 1,
            next_fetch_id: 1,
            renderer_id,
            frame_publish: FramePublishState::new(renderer_id, frame_publish_mode),
            frame_transaction: FrameTransaction::default(),
            pending_frame_title: None,
            last_published_title: None,
            pending_frame_network_fetch: false,
            pending_focus_repaint: false,
            history: Vec::new(),
            history_pages: HashMap::new(),
            history_index: 0,
            deferred_inbound: VecDeque::new(),
            ipc_fetch_depth: 0,
            pending_automation_replies: Vec::new(),
            compositor_publish,
            animation_export: AnimationExportState::new(0),
            cached_html: String::new(),
            cached_css: String::new(),
            pump_epoch,
            pump_clock,
            js_worker,
            reclaim_sched: crate::mem_reclaim::DeferredReclaimScheduler::default(),
            javascript_enabled: true,
            interaction: PageInteractionState::new(),
            focus_from_keyboard: false,
            navigation_epoch: 0,
            navigation_epoch_shared,
            document_generation: 0,
            // 性能门禁优化 S8（2026-08-08）：已发送图片 key——browser 端 ImageCache
            // 已存则不再重传像素（DOM 变更 publish 的 ViewPainted 体积大头）。navigation 重置。
            sent_image_keys: std::collections::HashSet::new(),
            pending_load: None,
            pending_script_prefetch: None,
            pending_dynamic_scripts: None,
            executed_external_scripts: HashSet::new(),
            last_mutation_drain: None,
            pre_document_scripts: Vec::new(),
            inflight_fetches: InflightIpcFetches::new(),
            nav_timing: None,
            image_batch: crate::ipc_image_batch::ImageBatchState::default(),
            stub_network: false,
            stub_fetch_responses: HashMap::new(),
            observer_tick_depth: 0,
            form_controls: FormControlStateStore::new(),
            pending_resource_errors: Vec::new(),
            pending_resource_element_events: Vec::new(),
            pending_link_events: Vec::new(),
            pending_font_events: Vec::new(),
            page_load_finish_dispatched: false,
            page_hidden: false,
            service_worker_host: sw_runtime_host,
        }
    }

    fn alloc_msg_id(&mut self) -> u64 {
        let id = self.next_msg_id;
        self.next_msg_id += 1;
        id
    }

    fn send(&mut self, kind: IpcMessageKind) -> Result<(), String> {
        let msg = IpcMessage {
            id: self.alloc_msg_id(),
            kind,
        };
        self.outbound.send(msg).map_err(|e| format!("IPC 发送失败: {e}"))
    }

    fn send_with_id(&mut self, id: u64, kind: IpcMessageKind) -> Result<(), String> {
        let msg = IpcMessage { id, kind };
        self.outbound.send(msg).map_err(|e| format!("IPC 发送失败: {e}"))
    }

    /// R3254-L1：regular 消息（Title/Url/LoadComplete/DispatchResult/FocusOwnerChanged）与帧
    /// 共享发布线程 FIFO（保序）；无发布线程或 worker 死亡时回退同步发送。
    fn send_regular(&mut self, kind: IpcMessageKind) -> Result<(), String> {
        let msg = IpcMessage {
            id: self.alloc_msg_id(),
            kind,
        };
        self.send_regular_msg(msg)
    }

    /// 同 [`Self::send_regular`]，但复用既有消息 id（DispatchDomEventResult 响应 dispatch）。
    fn send_regular_with_id(&mut self, id: u64, kind: IpcMessageKind) -> Result<(), String> {
        let msg = IpcMessage { id, kind };
        self.send_regular_msg(msg)
    }

    fn send_regular_msg(&mut self, msg: IpcMessage) -> Result<(), String> {
        send_regular_via(self.compositor_publish.as_ref(), &mut self.outbound, msg)
    }

    /// R3254-H1：焦点回执——browser 同步 `event_targets`（键盘事件路由）与文本控件守卫
    /// （滚动默认动作豁免）。`selector=None` 表示失焦。经 `send_regular` 与键盘派发结果
    /// 保持 FIFO（焦点迁移与 keydown 回执的相对顺序对 browser 路由正确性敏感）。
    fn send_focus_change(&mut self, selector: Option<String>) -> Result<(), String> {
        let text_input = selector
            .as_deref()
            .is_some_and(|sel| zero_engine::is_text_input(&self.cached_html, sel));
        self.send_regular(IpcMessageKind::FocusOwnerChanged(FocusChangeInfo {
            selector,
            text_input,
        }))
    }

    /// CDP `Page.addScriptToEvaluateOnNewDocument` 预注入执行（R5022）：
    /// 每个新文档在**页面脚本执行前**运行全部已登记脚本。
    ///
    /// https://chromedevtools.github.io/devtools-protocol/tot/Page/#method-addScriptToEvaluateOnNewDocument
    /// ——「evaluated in the frame whenever the document is created」，Chromium 实现于任何
    /// 页面脚本求值前（document readyState 仍为 loading）。旧实现于导航完成后在 browser 侧
    /// 重放（readyState=complete、晚于页面脚本），世界可见时序与 Chromium 相反——依赖注入
    /// 早于页面脚本（如站点 boot 插桩、框架 boot 探针）全部失真。kill-switch
    /// `ZW_CDP_PREDOC_SCRIPTS=0` 关闭（回落 browser 侧导航后重放的旧行为）。
    fn execute_pre_document_scripts(&mut self, js_enabled: bool, current_url: &str) {
        if !pre_document_scripts_enabled() {
            return;
        }
        // 与页面脚本同门槛：JS 关闭 / view-source 等跳过面不执行（无脚本执行面可注入）。
        if !js_enabled || page_scripts::should_skip_scripts(current_url) {
            return;
        }
        if self.pre_document_scripts.is_empty() {
            return;
        }
        for script in self.pre_document_scripts.clone() {
            if let Err(e) = self.js_worker.execute_script_direct(&script) {
                tracing::warn!("pre-document script 执行失败: {e}");
            }
        }
    }

    /// 页面脚本阶段（预取完成后）。返回 `false` = 阶段被导航命令让路中止（P-B1）：
    /// 命令已回灌 `deferred_inbound` 队首，收尾（动态脚本/发布/生命周期事件）全部跳过——
    /// 文档即将换代，对旧文档收尾是纯浪费。
    fn after_page_html_loaded_with_cache(&mut self, fetch_cache: HashMap<String, String>) -> Result<bool, String> {
        // t-p106 诊断：脚本阶段进出仪拍——本函数在主循环内同步执行整段页面脚本，
        // 是 deferred-reply 补答（主循环轮询）被阻塞的头号嫌疑面。
        let p106_phase_t0 = automation::automation_trace_enabled().then(std::time::Instant::now);
        if p106_phase_t0.is_some() {
            automation::automation_trace_line(&format!(
                "[areply] t={} r-phase-start",
                automation::automation_trace_epoch_ms()
            ));
        }
        let p106_phase_result = self.after_page_html_loaded_with_cache_inner(fetch_cache);
        if let Some(t0) = p106_phase_t0 {
            let dur_ms = t0.elapsed().as_millis();
            automation::automation_trace_line(&format!(
                "[areply] t={} r-phase-end dur_ms={dur_ms}",
                automation::automation_trace_epoch_ms()
            ));
        }
        p106_phase_result
    }

    fn after_page_html_loaded_with_cache_inner(
        &mut self,
        fetch_cache: HashMap<String, String>,
    ) -> Result<bool, String> {
        self.executed_external_scripts.extend(fetch_cache.keys().cloned());
        let js_enabled = self.javascript_enabled;
        let current_url = self.current_url.as_deref().unwrap_or("about:blank").to_string();
        let skip = page_scripts::should_skip_scripts(&current_url);
        // t8o：新文档脚本阶段起点复位迟到派发标记（本阶段收尾未跑前，load 完成事件
        // 维持既有 stash→finish 派发序；P-B1 让路中止时同样保持 false）。
        self.page_load_finish_dispatched = false;
        // t8m：页面脚本阶段起点——readyState 置 "loading"（shim readyState getter 读状态宿
        // 全局 `__zwReadyState`）。与阶段脚本同优先通道同步执行（execute_chunk 同款
        // `execute_script_direct_priority`），保证先于首条页面脚本；导航让路中止时新文档
        // 的阶段起点会再次无条件复位（同 isolate 跨文档天然复位）。
        if js_enabled && !skip {
            let script = script_set_ready_state("loading");
            if let Err(e) = self.js_worker.execute_script_direct_priority(&script) {
                tracing::warn!("set readyState loading: {e}");
            }
            // M3 可见性：跨导航重注入宿主可见性态——shim 全局初态可见，后台 tab 导航后
            // 上一文档的 hidden 值不会自动带过来；裸 state 脚本补写（同 readyState 宿主
            // 驱动先例）。无事件：导航产生新 Document，无可见性过渡语义（spec 只在
            // state 变化时 fire visibilitychange at the Document）。
            if self.page_hidden {
                let script = script_set_visibility_state(true);
                if let Err(e) = self.js_worker.execute_script_direct_priority(&script) {
                    tracing::warn!("reinject visibility state: {e}");
                }
            }
        }
        // 预注入先于本阶段（P-B1 让路中止时注册表跨文档持久，新文档会再次执行）。
        self.execute_pre_document_scripts(js_enabled, &current_url);
        // T27 返修3（RC2-F1）：阶段期间到达消息的暂存队列（借给 ScriptPhaseYield，
        // 收尾并入统一命令队列）——声明在块外供收尾合并。
        let mut phase_staging: VecDeque<IpcMessage> = VecDeque::new();
        let phase = {
            let mut ctx = PageScriptContext {
                html: &mut self.cached_html,
                url: &current_url,
                js_worker: &self.js_worker,
                webview: self.webview.as_mut(),
            };
            let fetch_from_cache = |url: &str| {
                fetch_cache
                    .get(url)
                    .cloned()
                    .ok_or_else(|| format!("script fetch failed: {url}"))
            };
            // P-B1 导航让路：脚本间扫描 staging 队列 + inbound，导航命令即中止剩余脚本。
            // 字段不相交：ctx 借 cached_html/js_worker/webview，yield 借 inbound_rx 与
            // 局部 staging 队列（返修3 起 deferred_inbound 不再直接出借，见下方注）。
            // t-p106：yield 另带自动化 hook 闭包——①阶段中到达的 staged eval 借
            // js_worker + 当前 html 快照直接 dispatch（宿主动作语义，DevTools/CDP 同款，
            // 详见 automation::dispatch_staged_automation_evals）；②挂起自动化回复交付
            // ——主循环被本阶段阻塞期间（16ms tick 的 poll 不可达），脚本间让路点是
            // 唯一及时送达机会。闭包只借 js_worker(共享)/pending_automation_replies/
            // compositor_publish/outbound/epoch/generation，与 ctx/yield 借用不相交。
            let (compositor_publish, outbound, navigation_epoch, document_generation) = (
                self.compositor_publish.as_ref(),
                &mut self.outbound,
                &self.navigation_epoch,
                &self.document_generation,
            );
            let js_worker = &self.js_worker;
            let mut send_regular = |msg| send_regular_via(compositor_publish, outbound, msg);
            let pending_replies = &mut self.pending_automation_replies;
            let mut automation_hook =
                move |staged: &mut std::collections::VecDeque<IpcMessage>, html: &str, url: &str| -> usize {
                    automation::dispatch_staged_automation_evals(staged, html, url, js_worker, pending_replies);
                    automation::deliver_ready_deferred_replies(
                        pending_replies,
                        &mut send_regular,
                        *navigation_epoch,
                        *document_generation,
                    )
                };
            // T27 返修3（RC2-F1）：deferred_inbound 元素已是统一命令队列，而
            // ScriptPhaseYield 契约为 `VecDeque<IpcMessage>`（page_scripts 侧只做
            // 扫描/暂存，不必感知命令包装）——阶段期间到达的消息先落块外声明的
            // staging 队列，收尾按到达序并入统一队列（staging 条目均晚于队列既有
            // 条目，append 即保序），page_scripts 零改动。
            let yield_to_commands = page_scripts::ScriptPhaseYield {
                inbound_rx: &self.inbound_rx,
                deferred: &mut phase_staging,
                automation_hook: Some(&mut automation_hook),
            };
            page_scripts::run_page_scripts_interruptible(
                &mut ctx,
                js_enabled,
                fetch_from_cache,
                Some(yield_to_commands),
            )
        };
        if !phase_staging.is_empty() {
            self.deferred_inbound
                .extend(phase_staging.into_iter().map(|m| DeferredCommand::Message(Box::new(m))));
        }
        if let Some(nav) = phase.aborted {
            // 回灌队首：主循环下一轮 recv 优先派发（先于阶段期间暂存的其他消息）。
            self.deferred_inbound
                .push_front(DeferredCommand::Message(Box::new(nav)));
            return Ok(false);
        }
        if phase.changed {
            self.execute_new_dynamic_scripts();
            self.publish_webview(None, true)?;
        }
        // R2940–R2944 mirror：脚本阶段收尾——派发页面生命周期（DOMContentLoaded + load）+ 子资源 fetch 失败
        // window 'error' + img/link 元素级 load/error。与 browser tab_scripts::PageScriptRunner::finish 对齐，
        // 使 renderer 路径具备事件 API parity。JS 关 / view-source 跳过。
        // 无脚本但 JS 启用的页面（仅 `<body onload>`）也派发——finish_page_load 内 lifecycle 无条件执行。
        if js_enabled && !skip {
            let resource_errors = std::mem::take(&mut self.pending_resource_errors);
            let resource_events = std::mem::take(&mut self.pending_resource_element_events);
            let link_events = std::mem::take(&mut self.pending_link_events);
            let font_events = std::mem::take(&mut self.pending_font_events);
            page_scripts::finish_page_load(
                &self.js_worker,
                resource_errors,
                resource_events,
                link_events,
                font_events,
            );
            // t8o：收尾里程碑已派发——其后 load 完成的迟到事件走 drain 点立即派发。
            self.page_load_finish_dispatched = true;
            let now = epoch_ms_now();
            self.mark_navigation_milestone("domInteractive", now);
            self.mark_navigation_milestone("domComplete", now);
            self.flush_navigation_timing();
            // 脚本阶段收尾与 finish_page_load 的 window load 对齐发协议 LoadComplete，
            // 不再让图片/字体等后续资源增长把 load 事件无限推迟（lazy/字体仍后台加载）。
            let pending_url = self.pending_load.as_mut().and_then(|pending| {
                if pending.emit_load_complete && !pending.load_complete_emitted {
                    pending.load_complete_emitted = true;
                    Some(pending.page_url.clone())
                } else {
                    None
                }
            });
            if let Some(page_url) = pending_url {
                self.send_regular(IpcMessageKind::NavigationCommitted(NavigationCommittedParams {
                    url: page_url.clone(),
                    navigation_epoch: self.navigation_epoch,
                }))?;
                self.send_regular(IpcMessageKind::LoadComplete)?;
                self.reclaim_sched.arm(std::time::Instant::now());
                tracing::info!("页面渲染完成: {page_url}");
            }
        }
        Ok(true)
    }

    /// 非阻塞推进脚本预取；完成后执行页面脚本。
    fn tick_script_prefetch(&mut self) -> Result<(), String> {
        self.tick_script_prefetch_inner()
    }

    fn tick_script_prefetch_inner(&mut self) -> Result<(), String> {
        self.drain_inflight_fetch_responses();
        let Some(mut prefetch) = self.pending_script_prefetch.take() else {
            return Ok(());
        };

        // 与外链脚本同源连接数（每源 6）一致，减少大量外链脚本串行等待。
        const SCRIPT_PREFETCH_PARALLEL: usize = 6;
        let _changed = if self.stub_network {
            let mut host = StubAsyncFetchHost::default();
            prefetch.tick(&mut host, SCRIPT_PREFETCH_PARALLEL)
        } else {
            let outbound = &mut self.outbound;
            let next_fetch_id = &mut self.next_fetch_id;
            let inflight = &mut self.inflight_fetches;
            let mut host = IpcAsyncFetchHost::new(outbound, next_fetch_id, inflight);
            prefetch.tick(&mut host, SCRIPT_PREFETCH_PARALLEL)
        };

        // 预取可与样式表并行，但脚本执行必须等文档样式与首帧就绪（StyledPaint 之后），
        // 且不能在文档仍在抓取阶段执行。预取先完成时保留缓存等门控打开。
        let styles_ready = match self.pending_load.as_ref() {
            Some(pending) => matches!(
                pending.load.stage(),
                zero_webview::PageLoadStage::StyledPaint
                    | zero_webview::PageLoadStage::FetchingImages
                    | zero_webview::PageLoadStage::Complete
            ),
            None => true,
        };
        if prefetch.is_active() || !styles_ready {
            self.pending_script_prefetch = Some(prefetch);
            return Ok(());
        }

        let cache = prefetch.finish();
        if !self.after_page_html_loaded_with_cache(cache)? {
            // 导航让路中止：跳过旧文档的收尾发布，主循环下一轮优先派发导航命令。
            return Ok(());
        }
        self.try_publish_progress(true)
    }

    /// t3 返修 D2（qq-20261016-r1）：mutation 队列非空臂连续 apply 的最小间隔。
    ///
    /// 该臂每 tick 全量克隆 HTML + apply + 渲染，主循环 16ms 节拍下重页实测 ~2-3x 劣化
    /// （has_async 臂另有 200ms 有界等待的 ~12x 上界，t2-pb1 fix#8 已接受的权衡面，不在
    /// 本节流内）。100ms 把连续提交节拍压到 ≤10/s，与「一轮 drain 内多次 apply 合并为
    /// 一次渲染」的批量边界同向（间隔内滞留的 mutation 合并进下一次 apply，渲染总量
    /// 反而减少）；提交延迟上界 100ms，按现有 timer 兼容水位不可感。自动化求值与页面
    /// 脚本执行边界不经本 tick 路径，不受影响。
    const MUTATION_DRAIN_MIN_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);

    /// 将定时器等异步页面任务产生的 DOM 变更提交到活文档。
    fn drain_pending_script_mutations(&mut self) -> Result<(), String> {
        self.drain_pending_script_mutations_inner()
    }

    fn drain_pending_script_mutations_inner(&mut self) -> Result<(), String> {
        if !self.javascript_enabled {
            return Ok(());
        }
        // D2 节流：仅约束「队列非空」的重臂；队列为空时早退与 has_async checkpoint 臂
        // 节奏不变。
        if !self
            .js_worker
            .mutations()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
        {
            if let Some(last) = self.last_mutation_drain
                && last.elapsed() < Self::MUTATION_DRAIN_MIN_INTERVAL
            {
                return Ok(());
            }
            self.last_mutation_drain = Some(std::time::Instant::now());
        }
        let current_url = self.current_url.as_deref().unwrap_or("about:blank").to_string();
        // T68 返修（缺陷首轮 D2 + TV 复核 RV1）：timer/异步回调 DOM mutation 主通道
        // 的**整段批量边界**（begin → drain（含逐次 apply 渲染）→ end_script_batch
        // 渲染）都在 measure ctx 内——批量 defer 下真正产帧点是 end_script_batch
        // （webview render_after_deferred_batch），只包 drain 段零可观测效果
        //（TV 复核 M2 实证）。ctx 已可重入，嵌套安全。
        let font_loader = self.font_loader.duplicate();
        let font_id = self.font_id;
        // T95：`phase mutationrender` = 批量 drain 整段耗时（begin → drain →
        // end_script_batch 渲染，T68 返修边界）——timer/异步回调驱动窗的
        // 无痕空隙分解面。mark 关闭时零行为差。
        let mutation_t0 = Instant::now();
        let changed = text_metrics::with_measure_ctx_opt(&font_loader, font_id, || {
            let mut ctx = PageScriptContext {
                html: &mut self.cached_html,
                url: &current_url,
                js_worker: &self.js_worker,
                webview: self.webview.as_mut(),
            };
            // 事件循环 drain 的批量渲染边界：一轮 drain 内多次 apply 合并为一次
            // 渲染（主循环 16ms 轮询节拍下逐次全量渲染会饿死消息处理，
            // 同 run_page_scripts 的批量语义）。
            if let Some(wv) = ctx.webview.as_deref_mut() {
                wv.begin_script_batch();
            }
            let changed = page_scripts::drain_pending_dom_mutations(&mut ctx);
            if let Some(wv) = ctx.webview.as_deref_mut()
                && let Err(e) = wv.end_script_batch()
            {
                tracing::warn!("end script batch render (drain): {e}");
            }
            changed
        });
        // iframe 子文档落定往往不改父 HTML，drain 会报未变更。收集到新文档后仍须发布。
        // 无 iframe 的页面跳过收集脚本，避免每个 timer 节拍都进 JS worker。
        // 收集改为有界等待后，上一拍未完成的结果也要在后续 drain 取回，不能只看 async 旗标。
        let iframe_changed = self.cached_html.to_ascii_lowercase().contains("iframe")
            && self.webview.as_mut().is_some_and(|wv| {
                text_metrics::with_measure_ctx_opt(&font_loader, font_id, || {
                    wv.repaint_if_iframe_paint_documents_changed()
                })
            });
        let changed = changed || iframe_changed;
        if crate::js_worker::nav_phase_mark_enabled() {
            crate::js_worker::nav_phase_mark_line(&crate::js_worker::phase_mark_line(&format!(
                "mutationrender elapsed_ms={}",
                mutation_t0.elapsed().as_millis()
            )));
        }
        if changed {
            // t-zinc（AsyncPageLoad.html 突变同步）：drain 已把活内容写入 cached_html——
            // 同步 loader 文档快照，使后续 rerender band（字体/资源到达触发的预算会话
            // 重建）从当前内容重渲染而非初始 fetch 原文（band 换代抹掉已应用突变 =
            // github.com/trending collapsed stale 根因，zinc-live2/4 活体证据）。
            if let Some(pending) = &mut self.pending_load {
                pending.load.sync_html(self.cached_html.clone());
            }
            self.execute_new_dynamic_scripts();
            // Timers can change the title after the initial load metadata is set.
            // Read the retained DOM without reparsing the serialized page.
            let title = self.webview.as_ref().and_then(|webview| webview.live_document_title());
            self.publish_webview(title, true)?;
        }
        Ok(())
    }

    /// 启动由运行中页面插入的经典外链脚本的宿主侧取回（纯入队）。
    ///
    /// https://html.spec.whatwg.org/multipage/scripting.html#the-script-element
    /// 脚本元素连入 document 后须取回并执行。script 取回是资源取回（no-cors 语义），不经
    /// 页面 `fetch()`（cors 语义 + CORS 检查——无 ACAO 的脚本源在此路径下永远失败，baidu
    /// a.js live）。经与初始脚本相同的宿主通路（`PendingDynamicScripts` + IpcAsyncFetchHost
    /// `ResourceFetchMeta::SCRIPT`）取回，`tick_dynamic_scripts` 完成后执行并派 load/error。
    /// 产生的 DOM 变更由下一轮 `drain_pending_script_mutations` 提交。
    fn execute_new_dynamic_scripts(&mut self) {
        let Some(base_url) = self.current_url.as_deref() else {
            return;
        };
        for script in zero_engine::extract_page_scripts(&self.cached_html) {
            let zero_engine::PageScript::External(src) = script else {
                continue;
            };
            let url = zero_engine::resolve_document_url(base_url, &src);
            if !self.executed_external_scripts.insert(url.clone()) {
                continue;
            }
            self.pending_dynamic_scripts
                .get_or_insert_with(PendingDynamicScripts::new)
                .push(url);
        }
    }

    /// 非阻塞推进动态外链脚本取回；完成即执行并派元素级 load/error 事件。
    fn tick_dynamic_scripts(&mut self) -> Result<(), String> {
        self.drain_inflight_fetch_responses();
        let Some(mut pending) = self.pending_dynamic_scripts.take() else {
            return Ok(());
        };

        const DYNAMIC_SCRIPT_PARALLEL: usize = 4;
        let mut completions: Vec<(String, Result<String, String>)> = Vec::new();
        if self.stub_network {
            let mut host = StubAsyncFetchHost {
                responses: self.stub_fetch_responses.clone(),
            };
            pending.tick(&mut host, DYNAMIC_SCRIPT_PARALLEL, |url, result| {
                completions.push((url.to_string(), result.map(str::to_string).map_err(str::to_string)));
            });
        } else {
            let outbound = &mut self.outbound;
            let next_fetch_id = &mut self.next_fetch_id;
            let inflight = &mut self.inflight_fetches;
            let mut host = IpcAsyncFetchHost::new(outbound, next_fetch_id, inflight);
            pending.tick(&mut host, DYNAMIC_SCRIPT_PARALLEL, |url, result| {
                completions.push((url.to_string(), result.map(str::to_string).map_err(str::to_string)));
            });
        }
        if pending.is_active() {
            self.pending_dynamic_scripts = Some(pending);
        }

        if !completions.is_empty() {
            // R2944 匹配面刷新：元素级 load/error 派发按宿主快照匹配（`__zw_query_all` 读
            // worker 持有的 dom_html 快照），mutation 落定（drain_pending_script_mutations）
            // 不自动换代快照——派发/执行前刷到当前 cached_html，动态插入的元素才可见
            //（镜像 run_page_scripts 每 chunk 执行前 set_dom_snapshot 的语义）。
            // t2-pb1 fix#19：刷新走优先通道（与下方执行/元素事件派发同通道 FIFO）——
            // 派发是优先队列 fire-and-forget（fix#12），快照留在普通通道时优先派发可在
            // 快照前执行（fix#18 分派环醒来再查加剧为必现），动态插入的元素尚不可见 →
            // 事件匹配 miss（error 事件丢失实测）。快照+执行+派发同通道保序。
            let current_url = self.current_url.as_deref().unwrap_or("about:blank").to_string();
            self.js_worker
                .set_dom_snapshot_priority(&self.cached_html, &current_url);
        }

        for (url, result) in completions {
            match result {
                // t2-pb1 fix#7：宿主节拍执行走优先队列——本 tick 在主循环上同步等 worker
                // reply，worker 被页面续体洪水（promise/timer 回调流）占住时主循环整体
                // 停摆，Navigate IPC 饿死（bilibili 二跳 15s 超时的第三级根因）。
                // 诊断可观测性：动态脚本以 URL 命名执行（见 page_scripts::append_source_url）。
                Ok(source) => {
                    let named = page_scripts::append_source_url(&source, &url);
                    // t10/P-D7：动态脚本执行前设 document.currentScript 指向该脚本元素——
                    // Turbopack/webpack chunk 加载器从 currentScript.src 派生 public path，
                    // null 导致 "chunk path empty"（DDG SPA 迁移中止）。取 getElementsByTagName
                    // 最后一个匹配 src 的脚本元素索引（动态 appendChild 后必为最后一个）。
                    let url_js = url.replace('\\', "\\\\").replace('\'', "\\'");
                    let setup = format!(
                        "(function(){{if(typeof __zw_set_current_script_by_src==='function'){{\
                         __zw_set_current_script_by_src('{}');return;}}\
                         var __s=document.getElementsByTagName('script');\
                         for(var i=__s.length-1;i>=0;i--){{if(__s[i].src==='{}'){{\
                         if(typeof __zw_set_current_script==='function')__zw_set_current_script(i);break;}}}}}})();",
                        url_js, url_js
                    );
                    let cleanup = "\n;if(typeof __zw_clear_current_script==='function')__zw_clear_current_script();";
                    let named = format!("{}{}{}", setup, named, cleanup);
                    match self.js_worker.execute_script_direct_priority(&named) {
                        Ok(_) => page_scripts::dispatch_script_event(&self.js_worker, &url, "load"),
                        // spec：脚本执行/解析错误走 window 错误报告，不派元素 error 事件。
                        Err(error) => tracing::warn!(%url, "dynamic script execute failed: {error}"),
                    }
                }
                Err(error) => {
                    // 取回失败 → 元素 error 事件（R2944 镜像；shim 按 src 绝对 URL 匹配派发）。
                    tracing::warn!(%url, "dynamic script load failed: {error}");
                    page_scripts::dispatch_script_event(&self.js_worker, &url, "error");
                }
            }
        }
        Ok(())
    }

    /// M2-S1b：合成动画导出是否活跃（flag × Compositor 发布模式；Legacy 帧无
    /// CompositorAnimationState 消费方，不导出）。
    fn compositor_animations_active(&self) -> bool {
        compositor_animations_enabled() && self.frame_publish.mode == FramePublishMode::Compositor
    }

    /// M2-S1b：发送合成器动画声明状态（`CompositorAnimationState`，全量替换契约）。
    ///
    /// 发送判据：声明集与最近一次发送不同（含首帧必发、退出导出域发空集清理）。
    /// 锚点维护随发送进行：新动画记首次导出时刻，消失动画剪除（重现按重新开始）。
    /// 导航换代重置代际与锚点（声明随 epoch 携带，compositor 按 (surface, epoch)
    /// 对齐丢弃旧代）。
    fn send_compositor_animation_state(
        &mut self,
        declarations: Vec<ExportedAnimationDeclaration>,
        scopes: &[zero_render_foundation::primitive::PaintAnimationScope],
        transforms: &[zero_render_foundation::primitive::TransformPrimitive],
    ) -> Result<(), String> {
        // 退出导出域（flag 关 / Legacy 模式）：发过才需要清理，否则零消息。
        if !self.compositor_animations_active() {
            if self.animation_export.deactivate() {
                // M2-S2a：退出导出域（flag 关 / Legacy 模式）同点清查询覆盖表。
                crate::query_overrides::clear_overrides();
                // M2-S3c：命中修正表同点清（provider 留驻——查空表恒 None，命中回落基线）。
                crate::query_overrides::clear_hit_overrides();
                tracing::debug!(
                    "renderer: animation state 清理发送（退出导出域）generation={}",
                    self.animation_export.generation
                );
                let params = CompositorAnimationStateParams {
                    surface_id: self.frame_publish.surface_id,
                    navigation_epoch: self.navigation_epoch,
                    generation: self.animation_export.generation,
                    declarations: Vec::new(),
                    finished: Vec::new(),
                };
                return self.send_regular(IpcMessageKind::CompositorAnimationState(params));
            }
            return Ok(());
        }
        let Some(converted) = self.animation_export.advance(
            self.navigation_epoch,
            monotonic_now_ns(),
            &paint_export::visible_declarations(&declarations, scopes, self.page_hidden),
        ) else {
            return Ok(());
        };
        // M2-S2a：查询覆盖表随声明代际发布（gCS 采样真相源 = 本声明集 + 共享单调钟，
        // RFC §2.1）。advance 判变才到达此处——表内容与已发送声明集恒一致；导航换代
        // 重置代际后新页声明在此发布，旧表被整表替换（路径键跨页残留不可能）。
        crate::query_overrides::publish_declarations(&declarations, &converted);
        // M2-S3c：命中修正表随声明代际发布（element_key 键控，origin 取自本帧
        // transform 快照——与 compositor 改写矩阵同源值）。
        crate::query_overrides::publish_hit_table(&declarations, &converted, scopes, transforms);
        // M2-S1e：声明集每次变化都记 debug（含空集清理）——DC-1 负载窗 keep-alive
        // 断续归因的直接证据（S1b 边界：budget/泵路径不导出，集合 2→0 变化在此显形）。
        tracing::debug!(
            "renderer: animation state 发送 declarations={} generation={}",
            converted.len(),
            self.animation_export.generation
        );
        let params = CompositorAnimationStateParams {
            surface_id: self.frame_publish.surface_id,
            navigation_epoch: self.navigation_epoch,
            generation: self.animation_export.generation,
            declarations: converted,
            finished: Vec::new(),
        };
        self.send_regular(IpcMessageKind::CompositorAnimationState(params))
    }

    /// 可见性翻转即刷新 compositor 动画声明采样意图（M4 GUI 腿轮缺口收口）。
    ///
    /// `visible_declarations` 的 page_hidden 维度只在发布路径消费（publish 末尾的
    /// 发送单点），而空闲 hidden 页翻转后无 rAF（泵按 hidden 门控停）、无 timer、
    /// 无输入——不会再有 publish，空声明集永远发不出去，`animations_active` 保持
    /// 置位，browser keep-alive 对不可见 surface 全速率空转（tab 切换与 close/
    /// reopen 两形态生产腿实测 ~5/0.6 cores 恒定带）。翻转时用最近一次渲染的声明
    /// 缓存走发送单点：advance 判变（hidden 发空集清理、恢复集合差分重现且
    /// generation 递增），不触发帧事务、无重渲染。恢复方向同样必要——隐藏期间
    /// compositor 声明已清空，无焦点事件的恢复（无 publish 源）否则动画冻结到
    /// 下一次输入。无渲染结果（未装载页面）无声明可刷新，直接跳过。
    fn refresh_compositor_animation_state(&mut self) -> Result<(), String> {
        let Some((declarations, scopes, transforms)) =
            self.webview.as_ref().and_then(|wv| wv.last_render()).map(|render| {
                (
                    render.animation_declarations.clone(),
                    render.animation_scopes.clone(),
                    render.primitives.transforms.clone(),
                )
            })
        else {
            return Ok(());
        };
        self.send_compositor_animation_state(declarations, &scopes, &transforms)
    }

    /// M2-S2b/S3a：惰性动画事件检查——新终结动画派发 `animationend`、代际差分检出
    /// 的取消派发 `animationcancel`（复用既有 AnimationEvent 管线；恰一次去重在
    /// [`AnimationExportState::drain_animation_events`]）。两个时点调用：每次 publish
    /// 组帧后（忙窗内/后自然覆盖）+ 浏览器 `NotifyAnimationsSettled` 唤醒（幂等——
    /// 无新事件零派发）。
    fn check_compositor_animation_finishures(&mut self) {
        if !self.compositor_animations_active() || !self.javascript_enabled {
            return;
        }
        let events = self.animation_export.drain_animation_events(monotonic_now_ns());
        for ev in &events {
            // M2-S2c/S3a：renderer 真相通道——每条终结/取消事件落一行（exactly-once
            // 计数与 elapsedTime 口径核对用；频率 = 动画终结或取消数，可忽略）。
            // `as_event_type()` 产出 animationend/animationcancel 串，S2c 证据的
            // animationend grep 口径不变。
            tracing::info!(
                "renderer: {} dispatched selector={} name={} elapsed={:.3}s",
                ev.kind.as_event_type(),
                ev.selector,
                ev.name,
                ev.elapsed
            );
        }
        if !events.is_empty() {
            page_scripts::dispatch_animation_events(&self.js_worker, &events);
        }
    }

    /// 请求发布当前页面帧。输入事务内只累计失效，在最外层边界实际发送一次。
    fn publish_webview(&mut self, title: Option<String>, allow_network_fetch: bool) -> Result<(), String> {
        if self.frame_transaction.is_active() {
            self.frame_transaction.invalidate(FrameInvalidation::NEEDS_PAINT);
            if title.is_some() {
                self.pending_frame_title = title;
            }
            self.pending_frame_network_fetch |= allow_network_fetch;
            return Ok(());
        }
        self.publish_webview_now(title, allow_network_fetch)
    }

    /// 把任意 DOM/style 回调标成保守的 style→layout→paint→publish 升级。
    fn invalidate_script_render(&mut self) {
        if self.frame_transaction.is_active() {
            self.frame_transaction.invalidate(FrameInvalidation::NEEDS_STYLE);
        }
    }

    /// 在一个平台输入消息边界内合并所有同步渲染和发布请求。
    fn run_frame_transaction(&mut self, handler: impl FnOnce(&mut Self) -> Result<(), String>) -> Result<(), String> {
        self.frame_transaction.begin();
        let result = handler(self);
        let work = self.frame_transaction.finish();
        if let Err(error) = result {
            self.pending_frame_title = None;
            self.pending_frame_network_fetch = false;
            return Err(error);
        }
        // pointerlock-compat M3 s3：帧事务内页面脚本可能 grant/exit 锁（§6.5 host 桥
        // 写镜像）——事务收尾排空跃迁报告，PointerLockChanged 上报浏览器（s4 转发门
        // /Esc 判据；Commit 3 仅浏览器排队）。
        if let Some(locked) = self.webview.as_mut().and_then(|w| w.take_pointer_lock_report()) {
            self.send_regular(IpcMessageKind::PointerLockChanged(PointerLockChangedParams { locked }))?;
        }
        let Some(work) = work else {
            return Ok(());
        };
        if !work.contains(FrameInvalidation::NEEDS_PUBLISH) {
            self.pending_frame_title = None;
            self.pending_frame_network_fetch = false;
            return Ok(());
        }
        let title = self.pending_frame_title.take();
        let allow_network_fetch = std::mem::take(&mut self.pending_frame_network_fetch);
        self.publish_webview_now(title, allow_network_fetch)
    }

    /// 从 WebView 当前渲染产出发布 IPC frame（ViewPainted + 可选 Title）。B3：发布源切到 WebView。
    fn publish_webview_now(&mut self, title: Option<String>, allow_network_fetch: bool) -> Result<(), String> {
        let publish_start = Instant::now();
        // R3254-M1：发布线程确认已写出的帧，其图片像素已在线上 → 标记 sent（不再重传）。
        // 被 latest-wins 替换、从未写出的帧不标记——下帧重传像素（保守，正确）。
        if let Some(thread) = &self.compositor_publish {
            self.sent_image_keys.extend(thread.drain_sent_image_keys());
        }
        let html = self.cached_html.clone();
        let current_title = title.unwrap_or_else(|| query_text_from_html(&html, "title"));
        let title = if self.last_published_title.as_deref() == Some(current_title.as_str()) {
            None
        } else {
            self.last_published_title = Some(current_title.clone());
            Some(current_title)
        };
        let url = self.current_url.clone().unwrap_or_else(|| "about:blank".into());
        // T95：暂存产生本帧的管线四相耗时（预算/mutation 两路径均经 absorb 填充），
        // 发布完成后随 `phase frame` 行落 sink——臂间无痕空隙的分解账。
        let frame_timings;
        let (
            vw,
            vh,
            document_height,
            primitives,
            dirty_rects,
            hit_test,
            mut image_cache,
            animation_declarations,
            animation_scopes,
        ) = {
            let wv = self.webview.as_ref().expect("webview");
            let render = wv.last_render().ok_or_else(|| "WebView 无渲染结果".to_string())?;
            frame_timings = render.timings.clone();
            // T78 域账面（读数式）：发布点录数——最新帧的分域保留字节，alloc-trace
            // dump 的 `ledger` 段消费（与 PSS/alloc 采样互校定位常驻构成）。在快照
            // 块内直读活缓存——快照 duplicate_for_snapshot 丢动画帧且不拷 svg 表，
            // 经快照读 animation/svg 两域结构性恒零（返修 df-F1：未测≠测得零）；
            // armed 门与 alloc_trace 同源；产品构建（无 feature）整块零代码。
            // T79 账外域仪拍：追加九域之外的管线保留面（DOM 树/样式/布局/taffy/
            // 指纹缓存/样式表/三字体缓存）与 V8 已用堆自报（isolate 在 js worker
            // 线程——ProbeHeap 命令边界采样，读数至多滞后一个队列深度）。
            #[cfg(feature = "alloc-trace")]
            if crate::alloc_trace::armed() {
                let canvas_bytes = wv
                    .pending_canvas_images()
                    .iter()
                    .map(|(_, _, _, rgba, _)| rgba.len() as u64)
                    .sum::<u64>();
                let cache = wv.image_cache_ref();
                let off = wv.offledger_readings();
                let _ = self.js_worker.request_v8_heap_probe();
                let ms = crate::malloc_stats::mallinfo2_snapshot().unwrap_or_default();
                crate::mem_ledger::record(&[
                    ("render_primitives_bytes", render.primitives.estimated_resident_bytes()),
                    ("image_cache_bytes", cache.total_bytes() as u64),
                    ("image_cache_entries", cache.len() as u64),
                    ("svg_rasterized_entries", cache.svg_rasterized_len() as u64),
                    ("animation_frames_bytes", cache.animation_frames_bytes() as u64),
                    ("canvas_images_bytes", canvas_bytes),
                    (
                        "runtime_cached_text_bytes",
                        (self.cached_html.len() + self.cached_css.len()) as u64,
                    ),
                    ("webview_cached_text_bytes", wv.cached_text_bytes()),
                    ("font_data_bytes", self.font_loader.font_data_bytes() as u64),
                    // T79 账外域（归因 ~87% PSS 的细分面）
                    ("dom_tree_bytes", off.dom_tree_bytes),
                    ("style_map_bytes", off.style_map_bytes),
                    ("layout_result_bytes", off.layout_result_bytes),
                    ("taffy_state_bytes", off.taffy_state_bytes),
                    ("fingerprint_cache_bytes", off.fingerprint_cache_bytes),
                    ("fingerprint_cache_entries", off.fingerprint_cache_entries),
                    ("stylesheets_bytes", off.stylesheets_bytes),
                    ("shape_cache_bytes", self.font_loader.shape_cache_bytes()),
                    ("hmtx_cache_bytes", self.font_loader.hmtx_cache_bytes()),
                    (
                        "fallback_metrics_cache_bytes",
                        self.font_loader.fallback_metrics_cache_bytes(),
                    ),
                    ("v8_heap_bytes", self.js_worker.latest_v8_heap_bytes().unwrap_or(0)),
                    // T79 残留劈分（glibc 分配器簿记，与域读数共面——聚合侧不相加）
                    ("malloc_arena_bytes", ms.arena_bytes),
                    ("malloc_hblkhd_bytes", ms.hblkhd_bytes),
                    ("malloc_in_use_bytes", ms.in_use_bytes),
                    ("malloc_free_bytes", ms.free_bytes),
                ]);
            }
            (
                self.viewport.0,
                self.viewport.1,
                wv.document_height().unwrap_or(self.viewport.1 as f32),
                render.primitives.clone(),
                render.dirty_rects.clone(),
                wv.build_hit_test_cache(),
                wv.snapshot_image_cache(),
                // M2-S1b：flag 关闭时恒空（空集发送经 sent 判等跳过，零消息）。
                render.animation_declarations.clone(),
                render.animation_scopes.clone(),
            )
        };
        // P1a gBCR：render 后用最新 layout 填 rect snapshot——js_worker 的 RectBridge handler
        // 经 identity(selector)→NodeId 查此 snapshot 返真实 DOMRect（未填/未命中→零 rect，零回归）。
        if let Some(cache) = hit_test.as_ref() {
            cache.fill_layout_rect_snapshot(&self.js_worker.rect_snapshot());
            // k217：render 后填 scrollable-overflow snapshot——`__zw_getScrollOverflowArea`
            // 回调读（scrollWidth/Height 真值面，css-overflow-3 §scrollable）。
            cache.fill_scroll_overflow_snapshot(&self.js_worker.scroll_overflow_snapshot());
            // P1a elementFromPoint：render 后 swap 最新 `Arc<HitTestCache>` 进共享槽（T102：
            // build 返回值本身即 Arc——此处引用计数克隆，逐帧深拷消失）。
            *self.js_worker.element_from_point_cache().lock().unwrap() = Some(cache.clone());
        }
        // R3248（§transitionend）/R3252（§transitionrun/§transitionstart）：render 后取出本轮新产生的过渡
        // 事件 → 派发进 shim。过渡跨多帧（run 创建帧 → start delay 过后 → end 完成），故每帧 render 后检查
        // （无过渡时 take 返空 Vec，零开销）。handler 改 DOM 的 mutation 由后续 render 周期应用。
        if self.javascript_enabled {
            let tevents = self
                .webview
                .as_mut()
                .map(|wv| wv.take_pending_transition_events())
                .unwrap_or_default();
            if !tevents.is_empty() {
                page_scripts::dispatch_transition_events(&self.js_worker, &tevents);
            }
            // R3249（animationend）/R3250（animationiteration）/R3251（animationstart）：同模式派发动画事件
            // （Start = 首次进入活跃间隔；End = 有限动画完成；Iteration = 迭代边界，infinite 循环回调靠此）。
            let aevents = self
                .webview
                .as_mut()
                .map(|wv| wv.take_pending_animation_events())
                .unwrap_or_default();
            if !aevents.is_empty() {
                page_scripts::dispatch_animation_events(&self.js_worker, &aevents);
            }
        }
        // S8：已发送图片 key（browser 端 ImageCache 已存）不重传像素。
        // P14（2026-10-25）：取回改两阶段批量——先非阻塞发起全部缺图，再统收响应。
        // 旧逐图阻塞闭包每次收单张，同 origin 图片并发恒为 1。
        // K1（T98，2026-11-23）：批状态跨 publish 持久化，resolve 非阻塞收取已到
        // 响应（不再内联等待全部缺图往返——T97 定谳 publish 重事件刀位）；未到
        // 部分由主循环 tick 收齐后重发布（渐进 pop-in）。
        // A staged document load owns its subresources. Publishing its paint must
        // not start a second request while the loader is still fetching the image.
        let payloads = if allow_network_fetch && self.pending_load.is_none() && !self.stub_network {
            let mut batch = crate::ipc_image_batch::IpcImageBatch::new(
                &mut self.outbound,
                &self.inbound_rx,
                &mut self.next_fetch_id,
                &mut self.deferred_inbound,
                &mut self.image_batch,
            );
            paint_export::fetch_image_payloads_with_cache(
                &html,
                &url,
                &mut image_cache,
                &mut batch,
                &self.sent_image_keys,
                &primitives.images,
            )
        } else {
            let mut no_fetch = paint_export::NoImageFetch;
            paint_export::fetch_image_payloads_with_cache(
                &html,
                &url,
                &mut image_cache,
                &mut no_fetch,
                &self.sent_image_keys,
                &primitives.images,
            )
        };
        // C4 修复：webview 暂存的 canvas_images（内联 SVG 栅格 / Canvas 位图 /
        // 滤镜 isolate 产物）此前从未发布——渲染侧 ImageCache 无对应 key，
        // ImagePrimitive 全部画空白（bing logo/图标不可见根因）。
        // 发送判定：new（sent_keys 未含）或 changed（同 key 内容变，如 Canvas
        // 稳定 ctx_id 键下的重绘——sent-once 去重对它不成立）必发；compositor
        // 断线回退的 RequestFrame 已清空 sent_keys，全部暂存自然重发。
        let mut payloads = payloads;
        {
            let sent_keys = &self.sent_image_keys;
            let items = self
                .webview
                .as_ref()
                .map(|wv| wv.pending_canvas_images())
                .unwrap_or_default();
            for (key, width, height, rgba, changed) in items {
                if !changed && sent_keys.contains(key) {
                    continue;
                }
                payloads.push(zero_protocol::IpcImagePayload {
                    image_key: *key,
                    width: *width,
                    height: *height,
                    rgba: rgba.clone(),
                });
            }
        }
        let frame = zero_page_runtime::FrameModel {
            viewport: (vw, vh),
            document_height,
            primitives,
            dirty_rects,
            hit_test,
            animation_scopes,
        };
        if *RESIZE_TRACE {
            // T102：hitreuse=1 表示本帧命中测试快照命中 pipeline 复用槽（零重建，
            // 仅 Arc 引用计数）——组装税摊销判读字段。
            let hitreuse = self
                .webview
                .as_ref()
                .map(|wv| wv.pipeline_hit_test_last_reuse())
                .unwrap_or(false);
            resize_trace(format!(
                "publish assemble {}x{} fills={} glyphs={} images={} hitreuse={} in {}us",
                vw,
                vh,
                frame.primitives.fills.len(),
                frame.primitives.glyphs.len(),
                frame.primitives.images.len(),
                hitreuse as u8,
                publish_start.elapsed().as_micros()
            ));
        }
        let sent_now = publish_render_with_layout(
            &mut self.outbound,
            self.compositor_publish.as_ref(),
            &mut self.next_msg_id,
            &mut self.frame_publish,
            &frame,
            self.device_scale_factor,
            title,
            payloads,
            self.navigation_epoch,
            self.document_generation,
            crate::font_payloads::for_primitives(&self.font_loader, &self.downloaded_font_ids, &frame.primitives)?,
        )?;
        // T95：`phase frame` = 本帧管线四相耗时（absorb 路径经 frame_timings 暂存的
        // PipelineTimings），`phase publish` = 发布段耗时——臂间无痕空隙分解账的两个
        // 终端行。与 nav_phase 臂行同 sink、同钟域；mark 关闭时零行为差。
        if crate::js_worker::nav_phase_mark_enabled() {
            crate::js_worker::nav_phase_mark_line(&crate::js_worker::phase_mark_line(&format!(
                "frame parse_ms={:.1} style_ms={:.1} layout_ms={:.1} paint_ms={:.1} commit_ms={:.1} total_ms={:.1}",
                frame_timings.parse_ms,
                frame_timings.style_ms,
                frame_timings.layout_ms,
                frame_timings.paint_ms,
                frame_timings.commit_ms,
                frame_timings.total_ms
            )));
            crate::js_worker::nav_phase_mark_line(&crate::js_worker::phase_mark_line(&format!(
                "publish elapsed_ms={}",
                publish_start.elapsed().as_millis()
            )));
        }
        // M2-S1b：帧上线后发动画声明状态（全量替换契约，集合未变则零消息）。顺序
        // 不构成正确性依赖：声明先到时 compositor 无新作用域即不采样（恒等基线），
        // 帧先到时作用域无声明同恒等——两侧收敛后同视觉，至多一 Get 的启动延迟。
        self.send_compositor_animation_state(
            animation_declarations,
            &frame.animation_scopes,
            &frame.primitives.transforms,
        )?;
        // M2-S2b：publish 后惰性终结检查（时点 a）——忙窗后恢复帧提交时自然覆盖。
        self.check_compositor_animation_finishures();
        resize_trace(format!(
            "publish {}x{} fills={} glyphs={} images={} in {}us",
            vw,
            vh,
            frame.primitives.fills.len(),
            frame.primitives.glyphs.len(),
            frame.primitives.images.len(),
            publish_start.elapsed().as_micros()
        ));
        // R3254-M1：legacy 同步路径写出的帧在此标记 sent（compositor 路径由发布线程回传）。
        self.sent_image_keys.extend(sent_now);
        // Reuse the glyph vector already cloned for frame publication.
        self.js_worker.caret_glyphs.replace(frame.primitives.glyphs);
        // P1a Slice 2b：render 填完 rect snapshot 后触发 observer 重算——IO `_crossed`（threshold
        // 越界）/ RO size-diff 仅在变化时派发，故 observe() 之后的真实 layout 变化能触发 observer 回调
        // （observe 仅派发 initial）。depth 守卫防 tick→rerender→publish→tick 反馈环（observer 本身
        // 收敛，此为兜底）；kill-switch：gBCR 关（ZW_REAL_RECT=0，rect 恒零）或 JS 关时跳过。
        if self.observer_tick_depth == 0 && self.javascript_enabled && crate::js_worker::real_rect_enabled() {
            self.observer_tick_depth += 1;
            let tick_res = self.tick_observers_inner();
            self.observer_tick_depth -= 1;
            tick_res?;
        }
        Ok(())
    }

    /// P1a Slice 2b：执行 observer tick（`__zw_observers_tick()`）并 apply 回调产生的 DOM mutation。
    /// 回调改了 DOM → 单次 rerender（rerender 再入 publish_webview，但 depth>0 跳过 tick，有界）。
    fn tick_observers_inner(&mut self) -> Result<(), String> {
        let url = self.current_url.as_deref().unwrap_or("about:blank").to_string();
        // T68：observer tick 的 mutation 应用含渲染（apply_recorded_mutations →
        // `apply_dom_mutations_and_render`），且在每次帧发布末尾运行——空 measure ctx
        // 下 paint 回退 estimate，产出整页字距错乱帧并取代发布帧（键入后首帧错乱的
        // 实际产生点，diag t63 第三发现）。与其余产帧路径同点包 measure ctx。
        let font_loader = &self.font_loader;
        let font_id = self.font_id;
        let changed = {
            let mut ctx = PageScriptContext {
                html: &mut self.cached_html,
                url: &url,
                js_worker: &self.js_worker,
                webview: self.webview.as_mut(),
            };
            text_metrics::with_measure_ctx_opt(font_loader, font_id, || page_scripts::tick_observers(&mut ctx))
        };
        if changed {
            // `apply_dom_mutations_and_render` 已在 live DOM 上完成增量渲染；这里只发布
            // 新快照。再次 reload_html_after_script 会把每个字符重复全量解析/布局一次。
            self.publish_webview(None, true)?;
        }
        Ok(())
    }

    /// P1a form input：向 selector 指向的焦点 input/textarea 注入一个字符（更新 value + 派发
    /// 'input' 事件）；回调改了 DOM 则单次 rerender。调用方须先判定 key 为可打印单字符。
    fn apply_text_input_at(&mut self, selector: &str, key: &str) -> Result<(), String> {
        tracing::debug!(selector, key, "text input insert");
        self.execute_shared_action(
            selector,
            zero_page_runtime::HtmlUserAction::InsertText { text: key.to_string() },
        )
        .map(|_| ())
    }

    /// P1a form input：Backspace 删焦点 input/textarea 末字符（value + input 事件）；改 DOM 则单次 rerender。
    fn apply_text_delete_at(&mut self, selector: &str) -> Result<(), String> {
        self.execute_shared_action(selector, zero_page_runtime::HtmlUserAction::DeleteBackward)
            .map(|_| ())
    }

    /// Ctrl/Cmd+A keydown 默认动作：选中目标文本控件全部内容（复用指针选区设定路径
    /// `set_pointer_text_selection` → shim setSelectionRange，UTF-16 偏移语义一致）。
    /// 非文本控件目标（无 form 状态）为 no-op。
    fn apply_select_all_at(&mut self, selector: &str) -> Result<(), String> {
        let Some(state) = self.form_controls.get(selector) else {
            return Ok(());
        };
        let len_utf16: usize = state.value.chars().map(char::len_utf16).sum();
        if len_utf16 == 0 {
            return Ok(());
        }
        // 控件 value 长度远低于 u32 上限；截断只发生在病态超大 value（不成立）。
        self.set_pointer_text_selection(selector, 0, len_utf16 as u32);
        Ok(())
    }

    fn execute_shared_action(
        &mut self,
        selector: &str,
        action: zero_page_runtime::HtmlUserAction,
    ) -> Result<Option<zero_webview::WebViewUserActionResult>, String> {
        // Error pages never run page scripts. Keep their disclosure working without
        // starting or consulting a worker for the failed document.
        if matches!(action, zero_page_runtime::HtmlUserAction::Activate)
            && self
                .current_url
                .as_deref()
                .is_some_and(|url| url.starts_with("error://"))
            && let Some(summary) = zero_engine::summary_activation_snapshot(&self.cached_html, selector)
            && let Some(webview) = self.webview.as_mut()
        {
            let mutation = if summary.open {
                zero_engine::DomMutation::RemoveAttr {
                    selector: summary.details_selector,
                    name: "open".into(),
                }
            } else {
                zero_engine::DomMutation::SetAttr {
                    selector: summary.details_selector,
                    name: "open".into(),
                    value: String::new(),
                }
            };
            text_metrics::with_measure_ctx_opt(&self.font_loader, self.font_id, || {
                webview.apply_dom_mutations_and_render(&[mutation])
            })?;
            self.sync_cached_html_from_webview();
            self.publish_webview(None, true)?;
            return Ok(Some(zero_webview::WebViewUserActionResult {
                changed: true,
                canceled: false,
                noop_reason: None,
                effects: Vec::new(),
                invalidation: zero_page_runtime::InvalidationKind::Paint,
            }));
        }
        let Some(target) = self
            .webview
            .as_ref()
            .and_then(|webview| webview.page_node_ref_for_selector(selector))
        else {
            return Ok(None);
        };
        let sync_text = matches!(
            &action,
            zero_page_runtime::HtmlUserAction::InsertText { .. } | zero_page_runtime::HtmlUserAction::DeleteBackward
        );
        let sync_focused_after_reset = matches!(&action, zero_page_runtime::HtmlUserAction::Reset)
            .then(|| self.interaction.focus_owner().map(str::to_string))
            .flatten();
        let request = zero_page_runtime::HtmlActionRequest {
            target,
            action,
            shift: false,
        };
        // T68：动作分发链在 webview 内 apply mutation 并渲染（`apply_dom_script_result`
        // → `render_with_dom_mutations`，纯表单值臂 `paint_form_value_mutations` 只重绘
        // 不重排）——paint 的 `shape_text_for_paint` 在空 measure ctx 下返回 None，整页
        // glyph 位置回退 estimate 启发式，与初始布局的 hmtx/shaping 分叉（键入/删除/
        // Reset 后首帧整页字距错乱，diag t63 第三发现）。与其余产帧路径（staged load
        // tick / rerender / resize republish）同点包 measure ctx。字段不相交借用：
        // font_loader/webview/js_worker 各自独立。
        let font_loader = &self.font_loader;
        let font_id = self.font_id;
        let result = {
            let wv = self.webview.as_mut().expect("webview");
            text_metrics::with_measure_ctx_opt(font_loader, font_id, || {
                wv.dispatch_external_user_action_with_javascript(&self.js_worker, self.javascript_enabled, request)
            })
        }
        .map_err(|error| error.to_string())?;
        self.sync_cached_html_from_webview();
        if sync_text {
            self.sync_text_control_state_from_worker(selector);
        }
        if let Some(focused) = sync_focused_after_reset {
            self.sync_text_control_state_from_worker(&focused);
        }
        let navigated = self.apply_webview_action_effects(&result.effects)?;
        if !navigated && result.changed {
            self.publish_webview(None, true)?;
        }
        Ok(Some(result))
    }

    fn sync_text_control_state_from_worker(&mut self, selector: &str) {
        let Some((value, selection_start, selection_end)) = self.text_control_state_from_worker(selector) else {
            return;
        };
        self.form_controls
            .update(selector, value, selection_start, selection_end);
    }

    fn set_pointer_text_selection(&mut self, selector: &str, start: u32, end: u32) {
        let Some(target) = self
            .webview
            .as_ref()
            .and_then(|webview| webview.page_node_ref_for_selector(selector))
        else {
            return;
        };
        let _ = self
            .webview
            .as_mut()
            .expect("webview")
            .set_external_text_control_selection(&self.js_worker, target, start as usize, end as usize);
        self.sync_text_control_state_from_worker(selector);
    }

    fn text_control_state_from_worker(&self, selector: &str) -> Option<(String, usize, usize)> {
        // t8：有界等待——本函数在键盘路径每键调用（is_composing_at/活值快照），无界等待
        // 在页面回调长臂下阻塞主循环（DDG 实测楔死变体）。
        zero_page_runtime::JsExecutor::execute_script_priority_bounded(
            &self.js_worker,
            &zero_engine::script_text_control_snapshot(selector),
            zero_page_runtime::USER_ACTION_SCRIPT_TIMEOUT,
        )
        .ok()
        .and_then(|snapshot| serde_json::from_str::<(String, usize, usize)>(&snapshot).ok())
    }

    fn apply_webview_action_effects(&mut self, effects: &[zero_page_runtime::PageEffect]) -> Result<bool, String> {
        let mut navigated = false;
        for effect in effects {
            match effect {
                zero_page_runtime::PageEffect::Focus(next) => {
                    let next = next.and_then(|node| {
                        self.webview
                            .as_ref()
                            .and_then(|webview| webview.selector_for_page_node_handle(node.node().get()))
                    });
                    self.blur_focused()?;
                    if let Some(next) = next {
                        self.focus_via_tab(&next)?;
                    }
                }
                zero_page_runtime::PageEffect::Navigate(intent) => {
                    self.navigate_with(
                        zero_protocol::message::NavigateParams {
                            url: intent.url.clone(),
                            referrer: self.current_url.clone(),
                            navigation_epoch: self.navigation_epoch.wrapping_add(1),
                        },
                        &intent.method,
                        intent.body.as_deref(),
                    )?;
                    navigated = true;
                }
                zero_page_runtime::PageEffect::SetFragment { .. } => {}
                // SubmitForm 到达此处必为兜底 no-op：webview 层 dispatch_user_action_impl
                // 已把 SubmitForm 无条件转换为 Navigate（user_actions.rs，form_navigation_intent
                // 构造 action?entry-list），导航经上方 Navigate 臂完成。
                zero_page_runtime::PageEffect::SubmitForm { .. } => {}
            }
        }
        Ok(navigated)
    }

    /// R3254-K5（M3 切片 2）：目标是否 radio（radio 方向键组内导航判据）。
    fn is_radio_target_html(html: &str, target: &str) -> bool {
        zero_engine::query_tag_from_html(html, target).eq_ignore_ascii_case("INPUT")
            && zero_engine::query_attr_from_html(html, target, "type").eq_ignore_ascii_case("radio")
    }

    /// 执行未取消 keydown 的用户代理默认动作；两条键盘 IPC 入口共用。
    /// `text` = 该键产生的字符值（UI Events character value；`None` = 纯物理键）——
    /// 字符插入仅发生在 text 在场时。此前以 `is_printable_key(key)` 为判据，CDP text
    /// 坍缩进 key 使 rawKeyDown+可打印 key 幻插入、keyDown 的 text 有无信息丢失
    ///（slice23 判别）。
    // https://w3c.github.io/uievents/#event-type-keydown
    fn apply_keydown_default(
        &mut self,
        target: &str,
        key: &str,
        text: Option<&str>,
        shift: bool,
        accel: bool,
    ) -> Result<(), String> {
        if key == "Tab" {
            self.execute_shared_action(target, zero_page_runtime::HtmlUserAction::MoveFocus { forward: !shift })?;
        } else if key == "Backspace" {
            self.apply_text_delete_at(target)?;
        } else if matches!(key, "Enter" | " " | "Space")
            && zero_engine::summary_activation_snapshot(&self.cached_html, target).is_some()
        {
            self.execute_shared_action(target, zero_page_runtime::HtmlUserAction::Activate)?;
        } else if key == "Enter" {
            // HTML §4.10.2 implicit submission：Enter 在表单控件上派发 submit 事件，未取消
            // 则按 §4.10.22 提交——SubmitForm 效果由 webview 层转换为 Navigate（Rust 端
            // form_get_submission_url_with_values 构造 action?entry-list），经
            // apply_webview_action_effects 的 Navigate 臂导航。
            // t7：恢复 #154 语义调用——此前合并中被首 form 启发式脚本取代且调用点丢失，
            // 该脚本走无界 `execute_script_direct`，页面回调长臂下永久阻塞主循环（DDG
            // 首页 Enter 实证 7/7 整机挂死）。textarea Enter 提交为已知偏离（规范默认
            // 换行），沿用 #154 的站点兼容决策。
            // https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#implicit-submission
            if let Err(e) = self.submit_form_on_enter_at(target) {
                // 有界超时按「结果未知」降级（fix#13 同语义）：动作不重试，主循环保持响应。
                tracing::warn!("enter implicit submission: {e}");
            }
        } else if key == "Escape" {
            // R3254-K3（keyboard-default-actions goal M2 切片 2）：Esc 默认动作——
            // open dialog 的 cancel/close（cancelable，preventDefault 阻断关闭）。
            let script = zero_engine::script_esc_dialog_cancel();
            // t8：有界（同键路径有界化）。
            if let Err(e) = zero_page_runtime::JsExecutor::execute_script_priority_bounded(
                &self.js_worker,
                &script,
                zero_page_runtime::USER_ACTION_SCRIPT_TIMEOUT,
            ) {
                tracing::debug!("esc dialog cancel: {e}");
            }
        } else if matches!(key, "ArrowDown" | "ArrowUp" | "Home" | "End")
            && (zero_engine::query_tag_from_html(&self.cached_html, target).eq_ignore_ascii_case("SELECT")
                || Self::is_radio_target_html(&self.cached_html, target))
        {
            // R3254-K5（keyboard-default-actions goal M3 切片 1/2）：SELECT 焦点上
            // 方向键/Home/End = 选项移动；radio 焦点上方向键 = 组内移动。均为
            // input+change 事件 JS 可观察面。arrow 键常规走滚动默认动作——可导航
            // 控件焦点时优先消费。
            let script = zero_engine::script_select_key_action(target, key);
            // t8：有界（同键路径有界化）。
            if let Err(e) = zero_page_runtime::JsExecutor::execute_script_priority_bounded(
                &self.js_worker,
                &script,
                zero_page_runtime::USER_ACTION_SCRIPT_TIMEOUT,
            ) {
                tracing::debug!("select key action: {e}");
            }
        } else if accel && key.eq_ignore_ascii_case("a") {
            // Ctrl/Cmd+A：选中文本控件全部内容（keydown 默认动作），不注入字符。
            self.apply_select_all_at(target)?;
        } else if let Some(text) = text.filter(|t| !t.is_empty()) {
            // 字符插入（产生字符值的键）。R3254-L5：IME 合成期间跳过，避免与 Commit 双写。
            if !self.is_composing_at(target) {
                self.apply_text_input_at(target, text)?;
            }
        }
        Ok(())
    }

    /// R3254-L5：焦点目标当前是否处于 IME 合成中（合成期间 keydown 可打印字符应进 IME
    /// 而非注入控件——防平台同一次击键同时投递 KeyboardInput 与 Ime::Commit 的双写）。
    fn is_composing_at(&self, selector: &str) -> bool {
        self.form_controls
            .get(selector)
            .is_some_and(|state| state.composition_text.is_some())
    }

    /// 更新焦点文本控件的临时 IME preedit；不写入 value，只触发 paint/publish。
    ///
    /// R3254-L3：消费平台 preedit 光标/选区（winit UTF-8 字节偏移）——组合内移动/选择
    /// 映射到 value 的替换区间（preedit 起点 = retained selection_start + preedit 内偏移）；
    /// 无 cursor 或单点光标时用 retained selection（与旧行为一致）。
    fn apply_ime_preedit_at(
        &mut self,
        selector: &str,
        text: String,
        cursor: Option<(usize, usize)>,
    ) -> Result<bool, String> {
        let Some(state) = self.form_controls.get(selector) else {
            return Ok(false);
        };
        let (selection_start, selection_end) = match cursor {
            Some((start, end)) if start != end => {
                let base = state.selection_start;
                (
                    base + zero_engine::utf8_byte_to_utf16_offset(&text, start.min(end)),
                    base + zero_engine::utf8_byte_to_utf16_offset(&text, start.max(end)),
                )
            }
            _ => (state.selection_start, state.selection_end),
        };
        if !self.form_controls.update_focused_composition(text.clone()) {
            return Ok(false);
        }
        let mutation = zero_engine::DomMutation::SetFormComposition {
            selector: selector.to_string(),
            text,
            selection_start,
            selection_end,
        };
        let Some(webview) = self.webview.as_mut() else {
            return Ok(false);
        };
        // T68：IME 组合输入同走 mutation 渲染（T68 修复同族）——包 measure ctx 防
        // paint 回退 estimate 致整页字距错乱（diag t63 第三发现「IME」面）。
        let font_loader = &self.font_loader;
        let font_id = self.font_id;
        let rendered = text_metrics::with_measure_ctx_opt(font_loader, font_id, || {
            webview.apply_dom_mutations_and_render(std::slice::from_ref(&mutation))
        });
        rendered?;
        Ok(true)
    }

    fn dispatch_composition_events_at(&mut self, selector: &str, events: &[(&str, &str)]) -> bool {
        let url = self.current_url.as_deref().unwrap_or("about:blank").to_string();
        // T68 返修（缺陷首轮 D5）：组合事件派发的 mutation 渲染与其余产帧路径同点
        // 包 measure ctx（preedit 臂已包、本臂曾裸跑——event_changed 且 paint 未变
        // 的窄窗口可发布 estimate 帧）。
        let font_loader = self.font_loader.duplicate();
        let font_id = self.font_id;
        let mut ctx = PageScriptContext {
            html: &mut self.cached_html,
            url: &url,
            js_worker: &self.js_worker,
            webview: self.webview.as_mut(),
        };
        text_metrics::with_measure_ctx_opt(&font_loader, font_id, || {
            page_scripts::dispatch_composition_events(&mut ctx, self.javascript_enabled, selector, events)
        })
    }

    fn handle_ime_event(&mut self, params: ImeEventParams) -> Result<(), String> {
        let Some(target) = self.interaction.focus_owner().map(str::to_string) else {
            return Ok(());
        };
        if self.form_controls.get(&target).is_none() {
            return Ok(());
        }
        match params.event_type {
            ImeEventType::Enabled => Ok(()),
            ImeEventType::Preedit => {
                let was_composing = self
                    .form_controls
                    .get(&target)
                    .is_some_and(|state| state.composition_text.is_some());
                let events = if params.text.is_empty() && was_composing {
                    vec![("compositionupdate", ""), ("compositionend", "")]
                } else if !params.text.is_empty() && !was_composing {
                    vec![
                        ("compositionstart", params.text.as_str()),
                        ("compositionupdate", params.text.as_str()),
                    ]
                } else {
                    vec![("compositionupdate", params.text.as_str())]
                };
                let event_changed = self.dispatch_composition_events_at(&target, &events);
                // R3254-L3：传平台光标/选区（组合内移动/选择反映到替换区间）。
                let paint_changed = self.apply_ime_preedit_at(
                    &target,
                    params.text,
                    Some((params.cursor_start.unwrap_or(0), params.cursor_end.unwrap_or(0))),
                )?;
                if event_changed || paint_changed {
                    self.publish_webview(None, true)?;
                }
                Ok(())
            }
            ImeEventType::Commit => {
                let was_composing = self
                    .form_controls
                    .get(&target)
                    .is_some_and(|state| state.composition_text.is_some());
                let event_changed = was_composing
                    && self.dispatch_composition_events_at(&target, &[("compositionend", params.text.as_str())]);
                if params.text.is_empty() {
                    let paint_changed = self.apply_ime_preedit_at(&target, String::new(), None)?;
                    if event_changed || paint_changed {
                        self.publish_webview(None, true)?;
                    }
                    Ok(())
                } else {
                    self.apply_text_input_at(&target, &params.text)
                }
            }
            ImeEventType::Disabled => {
                let was_composing = self
                    .form_controls
                    .get(&target)
                    .is_some_and(|state| state.composition_text.is_some());
                let event_changed =
                    was_composing && self.dispatch_composition_events_at(&target, &[("compositionend", "")]);
                let paint_changed = self.apply_ime_preedit_at(&target, String::new(), None)?;
                if event_changed || paint_changed {
                    self.publish_webview(None, true)?;
                }
                Ok(())
            }
        }
    }

    /// P1a form submit：Enter 在单行 input → 解析 enclosing `<form>` 派发 'submit' 事件。
    /// R3054：未 preventDefault 且 method=GET → 导航到 action?query（闭合 click 默认动作族）。
    /// t3-pd6：读取 shim 活值构造隐式表单提交 GET URL。
    /// 从 shim 读 target 的 name/value + enclosing form 的 action，
    /// 拼接 `action?name=value` 返回。target 不在表单中 → None。
    #[allow(dead_code)] // Enter 提交链路改造中间态（PR#158）
    fn build_implicit_submit_url(&mut self, selector: &str) -> Result<Option<String>, String> {
        // 1) 找 enclosing form 的 action
        let Some(form_sel) = zero_engine::enclosing_form_selector(&self.cached_html, selector) else {
            return Ok(None);
        };
        let action = zero_engine::query_attr_from_html(&self.cached_html, &form_sel, "action");
        if action.is_empty() {
            return Ok(None);
        }
        // 2) 从 shim 读 target 的 name 和 value（活值）
        let esc_sel = selector.replace('\\', "\\\\").replace('"', "\\\"");
        let info_script = format!(
            "(function(){{var el=document.querySelector(\"{esc_sel}\");\
if(!el)return null;\
var form=el.closest('form');\
if(!form)return null;\
var action=form.getAttribute('action')||'';\
var name=el.name||'';\
var val=el.value||'';\
return JSON.stringify({{action:action,name:name,val:val}});\
}})()"
        );
        let info_json = self.js_worker.execute_script_direct(&info_script)?;
        let parsed: serde_json::Value = serde_json::from_str(info_json.trim()).unwrap_or(serde_json::Value::Null);
        let name = parsed["name"].as_str().unwrap_or("").to_string();
        let val = parsed["val"].as_str().unwrap_or("").to_string();
        let form_action = parsed["action"].as_str().unwrap_or(&action).to_string();
        if form_action.is_empty() {
            return Ok(None);
        }
        // 3) 构造 URL：action + separator + name=val（UTF-16 安全的 encode）
        let encoded: String = val
            .bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' || b == b'~' {
                    (b as char).to_string()
                } else {
                    format!("%{:02X}", b)
                }
            })
            .collect();
        let sep = if form_action.contains('?') { '&' } else { '?' };
        let url = if name.is_empty() {
            format!("{form_action}{sep}{encoded}")
        } else {
            format!("{form_action}{sep}{name}={encoded}")
        };
        Ok(Some(url))
    }

    /// P1a form submit：Enter 在表单控件上 → 解析 enclosing `<form>` 派发 'submit' 事件。
    /// R3054：未 preventDefault 且 method=GET → 导航到 action?entry-list（SubmitForm 效果
    /// 由 [`Self::apply_webview_action_effects`] 统一消费，Enter 与 click 提交按钮同路）。
    fn submit_form_on_enter_at(&mut self, selector: &str) -> Result<(), String> {
        self.execute_shared_action(selector, zero_page_runtime::HtmlUserAction::Submit)
            .map(|_| ())
    }

    /// P1a form submit：click 命中 submit button → 解析 enclosing `<form>` 派发 'submit' 事件。
    /// R3054：未 preventDefault 且 method=GET → 导航到 action?query（submitter name=value 入 query）。
    fn submit_form_on_click_at(&mut self, selector: &str) -> Result<(), String> {
        if !zero_engine::is_submit_button(&self.cached_html, selector) {
            return Ok(());
        }
        self.execute_shared_action(selector, zero_page_runtime::HtmlUserAction::Submit)
            .map(|_| ())
    }

    /// P1a form reset（R3050）：click 命中 reset button → 解析 enclosing `<form>` 调 `form.reset()`
    ///（dispatch 'reset' + revert 控件，复用 R3048）。改 DOM 则 rerender。
    fn reset_form_on_click_at(&mut self, selector: &str) -> Result<(), String> {
        if !zero_engine::is_reset_button(&self.cached_html, selector) {
            return Ok(());
        }
        self.execute_shared_action(selector, zero_page_runtime::HtmlUserAction::Reset)
            .map(|_| ())
    }

    /// P1a 导航（R3053，闭合 R3052 限制③）：click 命中 hash 链接（`<a href="#sec">`）→
    /// `location.hash = hash`（R3006：更新 hash + history entry + 派 hashchange）。SPA hash 路由核心交互。
    /// 改 DOM（SPA router listener 切视图）则 rerender。headless 无 viewport → 不滚锚。
    fn set_hash_on_click_at(&mut self, selector: &str) -> Result<(), String> {
        if !self.javascript_enabled {
            return Ok(());
        }
        let url = self.current_url.as_deref().unwrap_or("about:blank").to_string();
        let changed = {
            let mut ctx = PageScriptContext {
                html: &mut self.cached_html,
                url: &url,
                js_worker: &self.js_worker,
                webview: self.webview.as_mut(),
            };
            page_scripts::apply_set_hash_on_click(&mut ctx, selector)
        };
        if changed {
            self.rerender_publish_webview()?;
        }
        Ok(())
    }

    /// P1a 导航（R3057，闭合 R3052 限制②）：click 命中 `<a href="javascript:...">` → 页面全局执行 JS 体
    ///（real browser 语义；与 onclick handler 同一 JS 执行通路，CSP 统辖）。改 DOM 则 rerender。
    fn eval_javascript_on_click_at(&mut self, selector: &str) -> Result<(), String> {
        if !self.javascript_enabled {
            return Ok(());
        }
        let url = self.current_url.as_deref().unwrap_or("about:blank").to_string();
        let changed = {
            let mut ctx = PageScriptContext {
                html: &mut self.cached_html,
                url: &url,
                js_worker: &self.js_worker,
                webview: self.webview.as_mut(),
            };
            page_scripts::apply_javascript_href(&mut ctx, selector)
        };
        if changed {
            self.rerender_publish_webview()?;
        }
        Ok(())
    }

    fn dispatch_activation_click(&mut self, target: String) -> Result<(DomDispatchResult, bool), String> {
        self.dispatch_activation_click_with_pointer(target, DomEventDetail::default())
    }

    /// [`Self::dispatch_activation_click`] 带指针坐标变体：click 事件携带 clientX/Y（CDP
    /// Input 面的 PW hit-target 拦截器读坐标复核；W3C WebDriver 面用缺省值）。
    fn dispatch_activation_click_with_pointer(
        &mut self,
        target: String,
        pointer_detail: DomEventDetail,
    ) -> Result<(DomDispatchResult, bool), String> {
        let tag = zero_engine::query_tag_from_html(&self.cached_html, &target);
        let shared_activation = tag.eq_ignore_ascii_case("summary")
            || (tag.eq_ignore_ascii_case("input") && {
                let input_type = zero_engine::query_attr_from_html(&self.cached_html, &target, "type");
                input_type.eq_ignore_ascii_case("checkbox") || input_type.eq_ignore_ascii_case("radio")
            });
        // A summary's owning details is resolved by the same activation plan as in WebView.
        // https://html.spec.whatwg.org/multipage/interactive-elements.html#the-summary-element
        if !shared_activation {
            return Ok((
                self.dispatch_dom_at(Some(target), 0.0, 0.0, "click", Some(pointer_detail)),
                false,
            ));
        }
        self.interaction.set_pointer_target(target.clone());
        let Some(result) = self.execute_shared_action(&target, zero_page_runtime::HtmlUserAction::Activate)? else {
            return Ok((
                self.dispatch_dom_at(Some(target), 0.0, 0.0, "click", Some(pointer_detail)),
                false,
            ));
        };
        if result.noop_reason == Some(zero_page_runtime::ActionNoopReason::AlreadySelected) {
            return Ok((
                self.dispatch_dom_at(Some(target), 0.0, 0.0, "click", Some(pointer_detail)),
                true,
            ));
        }
        Ok((
            DomDispatchResult {
                default_allowed: !result.canceled && result.noop_reason.is_none(),
                html_changed: result.changed,
            },
            true,
        ))
    }

    fn activate_form_control_at(&mut self, selector: &str) -> Result<bool, String> {
        if zero_engine::is_submit_button(&self.cached_html, selector) {
            self.submit_form_on_click_at(selector)?;
        } else if zero_engine::is_reset_button(&self.cached_html, selector) {
            self.reset_form_on_click_at(selector)?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    /// 执行 label 的用户代理默认动作：向关联控件派发一次 click 并激活一次。
    // https://html.spec.whatwg.org/multipage/forms.html#the-label-element
    fn activate_label_at(&mut self, label: &str) -> Result<bool, String> {
        let Some(control) = zero_engine::associated_label_control_selector(&self.cached_html, label) else {
            return Ok(false);
        };
        if self.interaction.focus_owner() != Some(control.as_str()) {
            self.blur_focused()?;
            self.focus_target(&control)?;
        }
        let (click, activation_handled) = self.dispatch_activation_click(control.clone())?;
        if click.default_allowed && !activation_handled {
            self.activate_form_control_at(&control)?;
        }
        Ok(true)
    }

    /// P1a change-on-blur：失焦——若 retained 状态中有文本输入焦点，派发 'blur'；若 value 自获焦以来
    /// 变化，再派发 'change'。清空 focus 状态。回调改 DOM 则单次 rerender。
    fn blur_focused(&mut self) -> Result<(), String> {
        let Some(old) = self.interaction.set_focus_owner(None) else {
            return Ok(());
        };
        self.focus_from_keyboard = false;
        self.sync_webview_focus_owner();
        // R3254-H1：焦点回执（仅实际失焦时）。
        self.send_focus_change(None)?;
        let value_changed = if self.form_controls.focused_selector() == Some(old.as_str()) {
            self.form_controls
                .blur_focused()
                .is_some_and(|control| control.value_changed)
        } else {
            false
        };
        if !self.javascript_enabled {
            // 失焦清除焦点环需要新帧（对照 focus_via_tab 先例）。
            self.schedule_focus_repaint();
            return Ok(());
        }
        let url = self.current_url.as_deref().unwrap_or("about:blank").to_string();
        let mut changed = false;
        {
            let mut ctx = PageScriptContext {
                html: &mut self.cached_html,
                url: &url,
                js_worker: &self.js_worker,
                webview: self.webview.as_mut(),
            };
            // https://w3c.github.io/uievents/#events-focusevent-event-order
            // slice22 焦点治理：默认经 `__zw_host_blur` 一次完成页面可见焦点状态同步
            //（`document.activeElement` 读的 shim `_activeElKey` 清空）+ focusout+blur 派发
            //（状态先更再派事件——HTML focusing steps）。kill-switch 关断回落旧双次派发。
            if host_focus_state_sync() {
                changed |=
                    page_scripts::dispatch_host_focus(&mut ctx, self.javascript_enabled, &old, false).html_changed;
            } else {
                changed |= page_scripts::dispatch_dom_event(&mut ctx, true, &old, "focusout", None).html_changed;
                changed |= page_scripts::dispatch_dom_event(&mut ctx, self.javascript_enabled, &old, "blur", None)
                    .html_changed;
            }
            if value_changed {
                // s128/s129 双账去重：shim `__zw_host_blur` change 臂已派（闩命中）则跳过，
                // 防同一失焦双 change（ZRG-2026-10-31 parity toggle/button events 门禁）。
                changed |= page_scripts::dispatch_change_on_blur(&mut ctx, self.javascript_enabled, &old).html_changed;
            }
        }
        // 失焦清除焦点环需要新帧——不止页面回调改 DOM 时（对照 focus_via_tab 先例）。
        let _ = changed;
        self.schedule_focus_repaint();
        Ok(())
    }

    /// 标记焦点环/失焦重绘待办（下一轮空闲时执行，避免同步整页 reload 阻塞点击输入）。
    fn schedule_focus_repaint(&mut self) {
        self.pending_focus_repaint = true;
    }

    /// 处理挂起的焦点重绘；主循环仅在无待处理输入时调用。
    fn flush_pending_focus_repaint(&mut self) -> Result<(), String> {
        if !std::mem::take(&mut self.pending_focus_repaint) {
            return Ok(());
        }
        self.invalidate_script_render();
        if let Some(webview) = self.webview.as_mut() {
            let font_loader = &self.font_loader;
            let font_id = self.font_id;
            text_metrics::with_measure_ctx_opt(font_loader, font_id, || webview.render_focus_update());
            self.publish_webview(None, true)?;
        }
        Ok(())
    }

    /// P1a change-on-blur：获焦——若 `selector` 是文本输入，建立 retained 值基线并派发 'focus'。
    fn focus_target(&mut self, selector: &str) -> Result<(), String> {
        if !zero_engine::is_focusable_selector(&self.cached_html, selector) {
            return Ok(());
        }
        let old = self.interaction.set_focus_owner(Some(selector.to_string()));
        // 键盘标记随焦点转移清零——focus_via_tab 在 Tab 路径成功后重新置位。
        self.focus_from_keyboard = false;
        self.sync_webview_focus_owner();
        if old.as_deref() != Some(selector) {
            // R3254-H1：焦点回执（仅焦点所有者实际变化时，避免重复聚焦刷屏）。
            self.send_focus_change(Some(selector.to_string()))?;
            // 焦点转移不改 DOM、不产生样式失效——不主动重发布则合成器沿用旧帧，
            // 点击聚焦的 UA 焦点环/插入 caret 不会出现（对照 focus_via_tab；HTML
            // https://html.spec.whatwg.org/multipage/interaction.html#focus-visible-heuristic）。
            // 重绘延后到输入队列空闲：mousedown 聚焦链接时同步 reload 整页会把
            // 紧随其后的 mouseup/click 导航延迟到整页重排/重绘之后（大页秒级）。
            self.schedule_focus_repaint();
        }
        if zero_engine::is_text_input(&self.cached_html, selector) {
            let val = self
                .form_controls
                .get(selector)
                .map(|state| state.value.clone())
                .unwrap_or_else(|| read_input_value_for_change(&self.cached_html, selector));
            let end = val.encode_utf16().count();
            self.form_controls.focus(selector, val, end, end);
            // t8：有界（指针选区路径，无界等待同族）。
            let _ = zero_page_runtime::JsExecutor::execute_script_priority_bounded(
                &self.js_worker,
                &zero_engine::script_set_text_control_selection(selector, end, end),
                zero_page_runtime::USER_ACTION_SCRIPT_TIMEOUT,
            );
        }
        let url = self.current_url.as_deref().unwrap_or("about:blank").to_string();
        let changed = {
            let mut ctx = PageScriptContext {
                html: &mut self.cached_html,
                url: &url,
                js_worker: &self.js_worker,
                webview: self.webview.as_mut(),
            };
            // https://w3c.github.io/uievents/#events-focusevent-event-order
            // slice22 焦点治理：默认经 `__zw_host_focus` 一次完成页面可见焦点状态同步
            //（`document.activeElement` = 获焦元素——focus handler 内已可见，HTML focusing
            // steps）+ focus+focusin 派发。kill-switch 关断回落旧双次派发（只派事件不更状态）。
            if host_focus_state_sync() {
                page_scripts::dispatch_host_focus(&mut ctx, self.javascript_enabled, selector, true).html_changed
            } else {
                let focus =
                    page_scripts::dispatch_dom_event(&mut ctx, self.javascript_enabled, selector, "focus", None);
                let focusin =
                    page_scripts::dispatch_dom_event(&mut ctx, self.javascript_enabled, selector, "focusin", None);
                focus.html_changed || focusin.html_changed
            }
        };
        if changed {
            // This render already includes the new focus. Do not repeat it in the idle loop.
            self.pending_focus_repaint = false;
            self.rerender_publish_webview()?;
        }
        Ok(())
    }

    /// R3254-M7'：drain 页面 JS `focus()`/`blur()` 变更并同步 retained 焦点状态。
    ///
    /// shim（part04.js）已在 V8 内派发过 focus/blur 事件，这里**只**更新
    /// `PageInteractionState` + `FormControlStateStore` 基线 + 焦点回执，不重复派发。
    /// 采纳前过 `is_focusable_selector` 校验（shim 明言不校验可聚焦性）——不可聚焦的
    /// JS focus 忽略（保持当前焦点，与 host 驱动路径的 focus_target 行为一致）。
    fn sync_focus_from_js(&mut self) {
        let changes = {
            let queue = self.js_worker.focus_changes();
            let mut queue = queue.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *queue)
        };
        for change in changes {
            let Some(selector) = change else {
                self.sync_js_blur();
                continue;
            };
            if !zero_engine::is_focusable_selector(&self.cached_html, &selector) {
                continue;
            }
            let old = self.interaction.set_focus_owner(Some(selector.clone()));
            if old.as_deref() == Some(selector.as_str()) {
                continue;
            }
            self.sync_webview_focus_owner();
            // 同步 form_controls 基线（同 focus_target；JS 已派发 focus 事件，无 DOM 派发）。
            if zero_engine::is_text_input(&self.cached_html, &selector)
                && let Some((value, selection_start, selection_end)) = self.text_control_state_from_worker(&selector)
            {
                self.form_controls
                    .focus(&selector, value, selection_start, selection_end);
            }
            if let Err(e) = self.send_focus_change(Some(selector)) {
                tracing::warn!("send focus change: {e}");
            }
            // 焦点转移不改 DOM——JS focus() 后同样需要新帧呈现焦点环/caret（对照 focus_via_tab）。
            if let Err(e) = self.rerender_publish_webview() {
                tracing::warn!("rerender after js focus: {e}");
            }
        }
    }

    /// JS `blur()` 的宿主侧同步：清焦点 + change-on-blur（blur 事件 shim 已派发，只补 change）。
    fn sync_js_blur(&mut self) {
        let Some(old) = self.interaction.set_focus_owner(None) else {
            return;
        };
        self.sync_webview_focus_owner();
        let value_changed = if self.form_controls.focused_selector() == Some(old.as_str()) {
            self.form_controls
                .blur_focused()
                .is_some_and(|control| control.value_changed)
        } else {
            false
        };
        if value_changed && self.javascript_enabled {
            let url = self.current_url.as_deref().unwrap_or("about:blank").to_string();
            let mut ctx = PageScriptContext {
                html: &mut self.cached_html,
                url: &url,
                js_worker: &self.js_worker,
                webview: self.webview.as_mut(),
            };
            // s128/s129 双账去重（同 blur_target）：shim blur() 臂已派则闩命中跳过。
            if page_scripts::dispatch_change_on_blur(&mut ctx, self.javascript_enabled, &old).html_changed {
                let _ = self.rerender_publish_webview();
            }
        }
        if let Err(e) = self.send_focus_change(None) {
            tracing::warn!("send focus change: {e}");
        }
        // 失焦清除焦点环需要新帧（对照 focus_via_tab 先例）。
        if let Err(e) = self.rerender_publish_webview() {
            tracing::warn!("rerender after js blur: {e}");
        }
    }

    fn sync_webview_focus_owner(&mut self) {
        let focused = self.interaction.focus_owner().map(str::to_string);
        if let Some(webview) = self.webview.as_mut() {
            webview.set_focused_selector_with_origin(focused.as_deref(), self.focus_from_keyboard);
        }
    }

    /// P1a Tab 焦点导航：更新唯一 focus owner 并派发 'focus'。
    fn focus_via_tab(&mut self, selector: &str) -> Result<(), String> {
        // 仅焦点实际移动到新目标时置位键盘标记（focus_target 默认清零）：
        // Tab 无下一可聚焦元素时焦点不变，标记保持原状。
        let moved = self.interaction.focus_owner() != Some(selector);
        self.focus_target(selector)?;
        if moved && self.interaction.focus_owner() == Some(selector) {
            self.focus_from_keyboard = true;
            self.sync_webview_focus_owner();
            // 焦点转移不改 DOM、不产生样式失效——不主动重发布则合成器沿用旧帧，
            // UA 键盘焦点环不会出现（键盘焦点必须可见，HTML §6.6.1 焦点反馈）。
            self.schedule_focus_repaint();
        }
        Ok(())
    }

    fn sync_cached_html_from_webview(&mut self) {
        if let Some(wv) = self.webview.as_ref() {
            let html = wv.html_content().to_string();
            if !html.is_empty() {
                self.cached_html = html;
                // t-zinc（AsyncPageLoad.html 突变同步）：pull 咽喉同点同步 loader 快照
                //（T68 表单动作等路径），使 rerender band 与活内容同源（drain 侧同步点
                // 见 drain_pending_script_mutations_inner）。
                if let Some(pending) = self.pending_load.as_mut() {
                    pending.load.sync_html(self.cached_html.clone());
                }
            }
            // P9-9/R5107：外部 CSS 同步进 js worker（progressive paint publish 咽喉——
            // fetch_page_images 装入 cached_css 后先于脚本阶段到达）。worker 在下一次
            // set_dom_snapshot 钉版下发；LoadHtml 内联形态 cached_css 为空，行为不变。
            self.js_worker.set_external_css(wv.cached_css());
            // s177：外链条目同点同步（webview `external_css_entries`——load_html 实际
            // 发布形态的镜像）。条目非空时 worker 臂走 entries 发布（文档序交错装配），
            // 空表回落 blob 通道；钉版/换代语义与上行 blob 通道一致。
            self.js_worker
                .set_external_css_entries(wv.external_css_entries().to_vec());
        }
    }

    fn try_publish_progress(&mut self, allow_network_fetch: bool) -> Result<(), String> {
        let title = self.webview.as_ref().and_then(|w| w.title().map(str::to_string));
        self.publish_webview(title, allow_network_fetch)
    }

    /// 非阻塞消化 inbound 中的 `FetchResponse`，避免 load tick 阻塞时 async 子资源无法完成。
    fn drain_inflight_fetch_responses(&mut self) {
        loop {
            let msg = if let Some(m) = self.deferred_inbound.pop_front() {
                match m {
                    // 扣压 POST 意图不能完成任何在途 fetch：原位放回并停——队首
                    // 不可越过（t3-pd6 同款保序），其执行仍按队列序位在主循环派发。
                    DeferredCommand::PostNav(_) => {
                        self.deferred_inbound.push_front(m);
                        break;
                    }
                    DeferredCommand::Message(m) => *m,
                }
            } else {
                match self.inbound_rx.try_recv() {
                    Ok(m) => m,
                    Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
                }
            };
            if self.inflight_fetches.try_complete(&msg) {
                continue;
            }
            // t3-pd6：push_front 保持 deferred 队列顺序——此前 push_back 将非 fetch
            // 消息移到队尾，负载下键盘事件被无限轮转延迟到尾部不可达（DDG 实测：
            // 键入 "rust" 仅落 "rs"，keyDown u/t 被 3 次旋转推到队尾永不消费）。
            self.deferred_inbound
                .push_front(DeferredCommand::Message(Box::new(msg)));
            break;
        }
        if let Some(final_url) = self.inflight_fetches.take_document_url() {
            if let Some(pending) = self.pending_load.as_mut() {
                pending.page_url = final_url.clone();
                pending.load.set_document_url(final_url.clone());
            }
            if self.current_url.as_deref() != Some(final_url.as_str()) {
                self.current_url = Some(final_url.clone());
                self.webview
                    .as_mut()
                    .expect("webview")
                    .prepare_document_state(&final_url);
                if let Err(error) = self.send_regular(IpcMessageKind::UrlChanged(final_url)) {
                    tracing::warn!("Failed to publish redirected document URL: {error}");
                }
            }
        }
        self.flush_resource_timings();
    }

    fn begin_navigation_timing(&mut self) {
        let now = epoch_ms_now();
        self.nav_timing = Some(NavigationTimingState::begin(now));
        let _ = self.js_worker.submit_script_priority(&format!(
            "try{{if(globalThis.__zwPerfResetForNavigation)__zwPerfResetForNavigation({now})}}catch(_e){{}};"
        ));
    }

    fn mark_navigation_milestone(&mut self, field: &str, now: f64) {
        let Some(state) = self.nav_timing.as_mut() else {
            return;
        };
        match field {
            "domInteractive" => {
                state.dom_interactive_epoch_ms = now;
                state.dcl_event_epoch_ms = now;
            }
            "domComplete" => {
                state.dom_complete_epoch_ms = now;
                state.load_event_start_epoch_ms = now;
                state.load_event_end_epoch_ms = now;
            }
            _ => {}
        }
    }

    fn flush_navigation_timing(&self) {
        if let Some(state) = &self.nav_timing {
            let _ = self.js_worker.submit_script_priority(&state.js_update());
        }
    }

    fn flush_resource_timings(&mut self) {
        let samples = self.inflight_fetches.take_resource_timings();
        if samples.is_empty() {
            return;
        }
        let mut script = String::new();
        let mut nav_updated = false;
        for sample in samples {
            if sample.resource_type == "document" {
                if let Some(state) = self.nav_timing.as_mut() {
                    state.response_start_epoch_ms = sample.end_epoch_ms;
                    state.response_end_epoch_ms = sample.end_epoch_ms;
                    state.protocol = sample.protocol.clone();
                    state.encoded_body_size = sample.encoded_body_size;
                    state.decoded_body_size = sample.encoded_body_size;
                    state.status = sample.status;
                }
                nav_updated = true;
                continue;
            }
            let meta = serde_json::json!({
                "nextHopProtocol": sample.protocol,
                "encodedBodySize": sample.encoded_body_size,
                "decodedBodySize": sample.encoded_body_size,
                "transferSize": sample.encoded_body_size,
                "responseStatus": sample.status,
            });
            let name = serde_json::to_string(&sample.url).unwrap_or_else(|_| "\"\"".into());
            let initiator = serde_json::to_string(sample.initiator_type).unwrap_or_else(|_| "\"other\"".into());
            script.push_str(&format!(
                "try{{if(globalThis.__zwPerfRecordResource)__zwPerfRecordResource({name},{initiator},{},{},{meta})}}catch(_e){{}};",
                sample.start_epoch_ms, sample.end_epoch_ms
            ));
        }
        if !script.is_empty() {
            let _ = self.js_worker.submit_script_priority(&script);
        }
        if nav_updated {
            self.flush_navigation_timing();
        }
    }

    /// K1（T98）：推进持久化图片批量取回——非阻塞收取已到达的缺图响应；新收齐
    /// 中存在未发送过的图片 key 即重发布（渐进 pop-in，终帧携带全部图片）。
    /// 已 sent（browser ImageCache 已存）的到达不触发重发布（避免交互期无谓全帧
    /// 重发布；其响应体留 collected，下次 publish 的 resolve 零等待收取）。
    fn tick_image_batch(&mut self) -> Result<(), String> {
        let arrived = {
            let mut batch = crate::ipc_image_batch::IpcImageBatch::new(
                &mut self.outbound,
                &self.inbound_rx,
                &mut self.next_fetch_id,
                &mut self.deferred_inbound,
                &mut self.image_batch,
            );
            batch.drain_ready()
        };
        let repaint = arrived.iter().any(|url| {
            !self
                .sent_image_keys
                .contains(&zero_engine::image_resource_key(url, None))
        });
        if repaint {
            self.try_publish_progress(true)?;
        }
        Ok(())
    }

    /// 推进 pending load 一步；加载完成时发布帧、LoadComplete 与可选脚本阶段。
    fn tick_pending_load(&mut self) -> Result<(), String> {
        self.drain_inflight_fetch_responses();
        self.tick_pending_load_with_budget(RENDER_FRAME_BUDGET_MS)
    }

    /// R2949 FontFace.load()：drain JS 投递的字体加载请求 → fetch_get 字节 → load_font +
    /// register_family_alias（复用既有 @font-face 加载逻辑）→ 刷新 resolver + 请求重绘 →
    /// async_resolver.resolve 解析 Promise。失败（fetch/load）resolve "err" 使 shim reject。
    /// 复用既有字体加载代码路径（与 drain_loaded_fonts 一致），仅触发条件不同（@font-face 由
    /// async_load poll_fonts 收集；FontFace.load() 由 JS __zw_load_font 投递）。
    fn tick_font_face_loads(&mut self) {
        if !zero_webview::live_fontface_enabled() {
            // 与 @font-face live 加载同 kill-switch；关闭时仍 resolve 各请求为 err（font 不会加载）。
            let pending: Vec<zero_engine::FontLoadRequest> = self
                .js_worker
                .pending_font_loads()
                .lock()
                .map(|mut q| std::mem::take(&mut *q))
                .unwrap_or_default();
            for req in pending {
                self.js_worker
                    .async_resolver()
                    .resolve(&req.resolve_id, "err:live-fontface-disabled");
            }
            return;
        }
        let pending: Vec<zero_engine::FontLoadRequest> = self
            .js_worker
            .pending_font_loads()
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        if pending.is_empty() {
            return;
        }
        let resolver = self.js_worker.async_resolver();
        let mut updated = false;
        for req in pending {
            // fetch_get 阻塞 IPC 取字节（与 image payload fetch 同机制；stub_network 时 Err）。
            let bytes = match self.fetch_get(&req.src) {
                Ok(b) => b,
                Err(e) => {
                    tracing::warn!(family = %req.family, src = %req.src, err = %e, "FontFace.load fetch failed");
                    resolver.resolve(&req.resolve_id, "err:fetch");
                    continue;
                }
            };
            match self.register_loaded_font(
                &req.family,
                req.weight,
                req.is_italic,
                None,
                (None, None, &[], None),
                &bytes,
            ) {
                true => {
                    updated = true;
                    resolver.resolve(&req.resolve_id, "ok");
                }
                false => {
                    resolver.resolve(&req.resolve_id, "err:load");
                }
            }
        }
        if updated {
            let font_resolver = self.font_loader.build_font_resolver();
            if let Some(wv) = self.webview.as_mut() {
                wv.set_font_resolver(font_resolver);
                wv.set_font_metric_map(self.font_loader.build_line_metric_map());
            }
            // 请求重绘使新字体生效——经 pending_load（若有）的 request_rerender，否则直接 try_publish。
            if let Some(pending) = self.pending_load.as_mut() {
                pending.load.request_rerender();
            } else {
                let _ = self.try_publish_progress(false);
            }
        }
    }

    /// R3058 JS 跨文档导航 drain——`location.href=/assign/replace` 跨文档变更经 `__zw_request_navigate`
    /// 投递的目标 URL。drain 队列取最后一条（多次导航后者覆盖前者，real browser 同）→ `handle_navigate`
    ///（GET，fetch 新文档 + 重载）。hash-only / 同 URL 不投递（shim 端已过滤）。
    fn tick_pending_navigation(&mut self) -> Result<(), String> {
        let pending: Vec<String> = self
            .js_worker
            .pending_navigations()
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        if let Some(url) = pending.into_iter().last() {
            // JS 发起的导航走 GET（fetch 新文档）。referrer = 当前页；epoch 递增（同 anchor 导航）。
            self.handle_navigate(zero_protocol::message::NavigateParams {
                url,
                referrer: self.current_url.clone(),
                navigation_epoch: self.navigation_epoch.wrapping_add(1),
            })?;
        }
        Ok(())
    }

    /// T5/P10 页面 history 遍历 drain——`history.back()/forward()/go(delta)` 在 shim 本地栈
    /// 越界时经 `__zw_request_history_traverse` 投递的 delta。drain 队列取最后一条（快速连点
    /// 合并为一次遍历，同 `tick_pending_navigation` 取 last 的既有取舍）→ `HistoryTraverse`
    /// IPC 发主进程 shell 栈提交遍历（遍历提交在宿主线程，复用既有返回路径；越界由宿主
    /// shell 判界静默 no-op）。
    fn tick_pending_history_traverse(&mut self) -> Result<(), String> {
        let pending: Vec<i32> = self
            .js_worker
            .pending_history_traverses()
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        if let Some(delta) = pending.into_iter().last() {
            self.send_regular(IpcMessageKind::HistoryTraverse { delta })?;
        }
        Ok(())
    }

    /// 加载字体字节并按 (weight, style) 注册 alias（R2417/R2493 键规则）。返 true=注册成功（需刷新 resolver）。
    /// 抽自 drain_loaded_fonts 字体加载块，供 @font-face（async_load）与 FontFace.load()（JS 投递）共用。
    fn register_loaded_font(
        &mut self,
        family: &str,
        weight: Option<u16>,
        is_italic: bool,
        stretch: Option<f32>,
        metadata: LoadedFontMetadata<'_>,
        bytes: &[u8],
    ) -> bool {
        let Ok(id) = self.font_loader.load_font(bytes) else {
            tracing::warn!(family = %family, "font load_font failed");
            return false;
        };
        self.downloaded_font_ids.insert(id);
        if let Some(features) = metadata.0 {
            self.font_loader.register_font_features(id, features.to_vec());
        }
        if zero_engine::font_variations_enabled()
            && let Some(variations) = metadata.1
        {
            self.font_loader.register_font_variations(id, variations.to_vec());
        }
        self.font_loader.register_unicode_ranges(id, metadata.2.to_vec());
        if let Some(scale) = metadata.3 {
            self.font_loader.register_font_size_adjust(id, scale);
        }
        for alias in zero_render_foundation::font::font_face_aliases(family, weight, is_italic, stretch) {
            self.font_loader.register_family_alias(&alias, id);
        }
        true
    }

    fn tick_pending_load_with_budget(&mut self, budget_ms: f64) -> Result<(), String> {
        let Some(mut pending) = self.pending_load.take() else {
            return Ok(());
        };

        if Instant::now() >= pending.deadline {
            if matches!(pending.load.stage(), zero_webview::PageLoadStage::FetchingImages) {
                tracing::warn!(url = %pending.page_url, "非关键子资源加载超时，保留已呈现页面");
                pending.load.abandon_pending_subresources();
                pending.deadline = Instant::now() + PAGE_LOAD_DEADLINE;
            } else {
                let url = pending.page_url;
                return self.show_error_page(&url, "页面加载超时（分阶段加载未完成）");
            }
        }

        // T95：`phase loadtick` = 载入推进预算步整段耗时（tick + 收尾判定）——
        // 臂间无痕空隙的头号候选分解面。mark 关闭时零行为差。
        let loadtick_t0 = Instant::now();
        let publish_after = {
            let webview = self.webview.as_mut().expect("webview");
            let font_loader = &self.font_loader;
            let font_id = self.font_id;
            text_metrics::with_measure_ctx_opt(font_loader, font_id, || {
                if self.stub_network {
                    let mut host = StubAsyncFetchHost::default();
                    let changed = pending.load.tick(webview, &mut host, budget_ms);
                    return changed
                        && webview.last_render().is_some()
                        && !matches!(pending.load.stage(), zero_webview::PageLoadStage::FetchingDocument);
                }
                let outbound = &mut self.outbound;
                let next_fetch_id = &mut self.next_fetch_id;
                let inflight = &mut self.inflight_fetches;
                let mut host = IpcAsyncFetchHost::new(outbound, next_fetch_id, inflight);
                let changed = pending.load.tick(webview, &mut host, budget_ms);
                changed
                    && webview.last_render().is_some()
                    && !matches!(pending.load.stage(), zero_webview::PageLoadStage::FetchingDocument)
            })
        };
        if crate::js_worker::nav_phase_mark_enabled() {
            crate::js_worker::nav_phase_mark_line(&crate::js_worker::phase_mark_line(&format!(
                "loadtick elapsed_ms={}",
                loadtick_t0.elapsed().as_millis()
            )));
        }

        // R2408+ slice 2：drain 已 fetch 的 @font-face 字节 → load_font + register_family_alias
        // → 刷新 webview font_resolver → 请求重绘。须在 with_measure_ctx_opt 闭包外（闭包内
        // font_loader 被不可变借做文本度量，此处可 &mut）。env `ZW_LIVE_FONTFACE` kill-switch
        // 默认开（=0/`false` 关闭，退回 R2406 前丢弃行为）。
        if zero_webview::live_fontface_enabled() {
            let loaded = pending.load.drain_loaded_fonts();
            if !loaded.is_empty() {
                let mut updated = false;
                for (family, weight, is_italic, stretch, size_adjust, features, variations, unicode_ranges, bytes) in
                    loaded
                {
                    // R2417/R2493（weight, style）注册键规则抽入 register_loaded_font，
                    // 与 FontFace.load()（tick_font_face_loads）共用——bold/italic face 不注册到 plain family
                    //（否则 build_font_resolver 的「second face=bold」启发式顺序依赖错配，R2417）。
                    if self.register_loaded_font(
                        &family,
                        weight,
                        is_italic,
                        stretch,
                        (Some(&features), Some(&variations), &unicode_ranges, size_adjust),
                        &bytes,
                    ) {
                        updated = true;
                    } else {
                        tracing::warn!(family = %family, "live @font-face load failed");
                    }
                }
                if updated {
                    let resolver = self.font_loader.build_font_resolver();
                    if let Some(wv) = self.webview.as_mut() {
                        wv.set_font_resolver(resolver);
                        wv.set_font_metric_map(self.font_loader.build_line_metric_map());
                    }
                    pending.load.request_rerender();
                }
            }
        }

        let stage = pending.load.stage();
        if pending.emit_load_complete && !pending.load_complete_emitted && pending.load.ready_for_load_event() {
            pending.load_complete_emitted = true;
            self.sync_cached_html_from_webview();
            self.try_publish_progress(false)?;
            let page_url = pending.page_url.clone();
            self.send_regular(IpcMessageKind::NavigationCommitted(NavigationCommittedParams {
                url: page_url.clone(),
                navigation_epoch: self.navigation_epoch,
            }))?;
            self.send_regular(IpcMessageKind::LoadComplete)?;
            self.reclaim_sched.arm(std::time::Instant::now());
            tracing::info!("页面渲染完成: {page_url}");
        }
        if publish_after {
            self.sync_cached_html_from_webview();
            tracing::info!(url = %pending.page_url, stage = ?stage, "progressive paint publish");
            // 加载过程中仅用已解码 cache，避免同步 IPC fetch 阻塞 async 子资源。
            self.try_publish_progress(false)?;
        }

        // Send the existing document-ready IPC on the tick that first reaches styled
        // paint. Waiting for the next tick can put the signal behind inline page scripts.
        if !pending.dcl_sent
            && matches!(
                stage,
                zero_webview::PageLoadStage::StyledPaint | zero_webview::PageLoadStage::FetchingImages
            )
        {
            pending.dcl_sent = true;
            let iframe_count = self
                .webview
                .as_ref()
                .map_or(0, zero_webview::WebView::document_iframe_count);
            self.send_regular(IpcMessageKind::DomContentLoaded {
                navigation_epoch: self.navigation_epoch,
                iframe_count,
            })?;
        }

        // 页面脚本预取尽早启动：HTML 一到就与样式表并行抓取（预加载扫描器语义），
        // 不再等 StyledPaint；实际执行仍等在 tick_script_prefetch 的样式/首帧门控。
        // https://html.spec.whatwg.org/multipage/parsing.html#the-end
        if pending.run_scripts_after
            && matches!(
                stage,
                zero_webview::PageLoadStage::FetchingStylesheets
                    | zero_webview::PageLoadStage::StyledPaint
                    | zero_webview::PageLoadStage::FetchingImages
                    | zero_webview::PageLoadStage::Complete
            )
            && self.pending_script_prefetch.is_none()
        {
            pending.run_scripts_after = false;
            if !page_scripts::should_skip_scripts(&pending.page_url) {
                self.sync_cached_html_from_webview();
                self.pending_script_prefetch =
                    Some(PendingScriptPrefetch::from_html(&pending.page_url, &self.cached_html));
            }
        }

        if stage == zero_webview::PageLoadStage::StyledPaint
            && !pending.run_scripts_after
            && self.pending_script_prefetch.is_none()
        {
            let webview = self.webview.as_mut().expect("webview");
            if self.stub_network {
                let mut host = StubAsyncFetchHost::default();
                pending.load.begin_noncritical_fetches(webview, &mut host);
            } else {
                let mut host =
                    IpcAsyncFetchHost::new(&mut self.outbound, &mut self.next_fetch_id, &mut self.inflight_fetches);
                pending.load.begin_noncritical_fetches(webview, &mut host);
            }
        }

        if pending.load.is_active() {
            self.pending_load = Some(pending);
            return Ok(());
        }

        if let Some(err) = pending.load.take_error() {
            let url = pending.page_url;
            return self.show_error_page(&url, &err);
        }

        let page_url = pending.page_url;
        let run_scripts = pending.run_scripts_after;
        let emit_complete = pending.emit_load_complete;

        // R2942/R2943/R2944 mirror：load 完成（!is_active 且无 error）时 drain 子资源加载结果，
        // stash 到 self 供后续脚本阶段 `finish_page_load` 派发（脚本阶段在 prefetch 完成后才跑，
        // 晚于本点，故须暂存）。drain 在 take_error 之后、error 分支已 return，确保仅成功 load 才 drain。
        self.pending_resource_errors = pending
            .load
            .take_failed_resources()
            .into_iter()
            .map(|r| (r.kind.to_string(), r.url))
            .collect();
        self.pending_resource_element_events = pending.load.take_resource_element_events();
        self.pending_link_events = pending.load.take_link_element_events();
        self.pending_font_events = pending.load.take_font_events();
        // t8o：脚本阶段收尾已跑（无外链脚本页面 prefetch 秒完，媒体资源其后才 fetch
        // 落定）时，事件滞留 stash 永不派发——唯一消费者 finish 已过场。迟到事件在
        // drain 点立即派资源面（不重派 DCL/load 一次性里程碑；t8o G1 活体证据
        // out-t8o-attr-diag3：fetch 200 落定、自然态零事件）。
        if self.page_load_finish_dispatched {
            let resource_errors = std::mem::take(&mut self.pending_resource_errors);
            let resource_events = std::mem::take(&mut self.pending_resource_element_events);
            let link_events = std::mem::take(&mut self.pending_link_events);
            let font_events = std::mem::take(&mut self.pending_font_events);
            page_scripts::dispatch_late_resource_events(
                &self.js_worker,
                resource_errors,
                resource_events,
                link_events,
                font_events,
            );
        }

        self.sync_cached_html_from_webview();
        self.try_publish_progress(false)?;
        if emit_complete && !pending.load_complete_emitted {
            self.send_regular(IpcMessageKind::NavigationCommitted(NavigationCommittedParams {
                url: page_url.clone(),
                navigation_epoch: self.navigation_epoch,
            }))?;
            self.send_regular(IpcMessageKind::LoadComplete)?;
            // T13 R1：LoadComplete = renderer 逐导航「文档渲染完成」沿（浏览器 tab
            // loading 态与 wait_idle settle 同源信号），延迟回收在此重锚 deadline。
            // webview loading 生命周期在预算渲染路径不走 set_loading(false)
            //（is_loading 唯一消费面 same_navigation），翻转沿闩在 CDP 导航流首载后
            // 不再置位（r2 冒烟 gg1 实证 1 fire/13 resets），故以本沿为主锚、翻转沿
            // 闩保留为初载相补充。窗口证据见 t13-rework-frozen.md。
            self.reclaim_sched.arm(std::time::Instant::now());
            tracing::info!("页面渲染完成: {page_url}");
        }
        if run_scripts && !page_scripts::should_skip_scripts(&page_url) {
            self.pending_script_prefetch = Some(PendingScriptPrefetch::from_html(&page_url, &self.cached_html));
        }
        Ok(())
    }

    fn start_pending_load(&mut self, mut pending: PendingLoad) -> Result<(), String> {
        // renderer 自行编排：字体/图片等非关键资源等页面脚本预取/执行完成后再发起，
        // 避免其占满同源连接而拖慢页面脚本（renderer 在 tick_pending_load 中显式触发）。
        pending.load.set_defer_noncritical_fetches(true);
        self.pending_load = Some(pending);
        self.tick_pending_load()
    }

    /// 补排干入站通道并把积压中的 Navigate 提升为下一个派发对象（fix#14 抢占半部 +
    /// ZRG-2026-10-03-01 陈旧加载丢弃）。返回提升/保序后的队首；`None` 仅当 `head` 为空
    /// 且排干与积压中均无 Navigate。见 [`promote_pending_navigation`]。
    fn promote_pending_navigation(
        head: Option<DeferredCommand>,
        deferred: &mut VecDeque<DeferredCommand>,
        mut drain_inbound: impl FnMut() -> Vec<IpcMessage>,
    ) -> Option<DeferredCommand> {
        // 队首已是导航命令：无需抢占（后续导航按 FIFO 依序处理，语义不变）。
        if matches!(
            head.as_ref(),
            Some(DeferredCommand::Message(m)) if matches!(m.kind, IpcMessageKind::Navigate(_))
        ) {
            return head;
        }
        for later in drain_inbound() {
            deferred.push_back(DeferredCommand::Message(Box::new(later)));
        }
        let Some(idx) = deferred
            .iter()
            .position(|d| matches!(d, DeferredCommand::Message(m) if matches!(m.kind, IpcMessageKind::Navigate(_))))
        else {
            return head;
        };
        let nav = match deferred.remove(idx).expect("idx 由 position 取得，必在界内") {
            DeferredCommand::Message(m) => *m,
            DeferredCommand::PostNav(_) => unreachable!("position 只匹配 Message 臂"),
        };
        // 先于被提升导航入队的加载命令全部陈旧（Chrome 导航语义：后到者胜），
        // 照常派发会用旧文档覆盖在途新文档的 pending load，其迟到生命周期报告
        // 又被宿主 pending 校验拒收——导航永不提交、零帧产出（parity smoke
        // 首帧 4/4 超时根因：welcome LoadHtml 覆盖 fixture Navigate）。
        // 输入等非加载消息保持相对顺序继续保留（fix#14 语义不变）。
        // T27 返修3（RC2-F1）：同窗更早到达的扣压 POST 意图同判陈旧——尚未上路
        //（未发任何请求），随被覆盖的导航命令一并放弃，终态仍=后到导航。
        let mut superseded = Vec::new();
        if let Some(head_cmd) = head {
            superseded.push(head_cmd);
        }
        superseded.extend(deferred.drain(..idx));
        for cmd in superseded.into_iter().rev() {
            match cmd {
                DeferredCommand::PostNav(_) => {
                    tracing::info!("被提升导航取代等待窗扣压 POST 意图（后到者胜），放弃提交");
                }
                DeferredCommand::Message(msg)
                    if matches!(msg.kind, IpcMessageKind::LoadHtml(_) | IpcMessageKind::Navigate(_)) => {}
                DeferredCommand::Message(msg) => {
                    deferred.push_front(DeferredCommand::Message(msg));
                }
            }
        }
        Some(DeferredCommand::Message(Box::new(nav)))
    }

    /// 把积压中的 AutomationRequest 提升为下一个派发对象（T79 二层：求值抢占）。
    /// 返回提升/保序后的队首；`None` 仅当 `head` 为空且排干与积压中均无
    /// AutomationRequest。见 [`promote_pending_automation_request`]。
    fn promote_pending_automation_request(
        head: Option<DeferredCommand>,
        deferred: &mut VecDeque<DeferredCommand>,
        mut drain_inbound: impl FnMut() -> Vec<IpcMessage>,
    ) -> Option<DeferredCommand> {
        // 队首已是求值：无需抢占（多条求值按 FIFO 依序处理，回执按消息 id 独立配对）。
        if matches!(
            head.as_ref(),
            Some(DeferredCommand::Message(m)) if matches!(m.kind, IpcMessageKind::AutomationRequest(_))
        ) {
            return head;
        }
        for later in drain_inbound() {
            deferred.push_back(DeferredCommand::Message(Box::new(later)));
        }
        let Some(idx) = deferred.iter().position(
            |d| matches!(d, DeferredCommand::Message(m) if matches!(m.kind, IpcMessageKind::AutomationRequest(_))),
        ) else {
            return head;
        };
        let request = match deferred.remove(idx).expect("idx 由 position 取得，必在界内") {
            DeferredCommand::Message(m) => *m,
            DeferredCommand::PostNav(_) => unreachable!("position 只匹配 Message 臂"),
        };
        // 求值不使任何消息陈旧（与导航「后到者胜」不同）：前置消息全部保到达序
        // 回填，仅改派发次序、不丢弃消息。
        let mut restored = Vec::new();
        if let Some(head_cmd) = head {
            restored.push(head_cmd);
        }
        restored.extend(deferred.drain(..idx));
        for cmd in restored.into_iter().rev() {
            deferred.push_front(cmd);
        }
        Some(DeferredCommand::Message(Box::new(request)))
    }

    fn recv_next_or_timeout(&mut self, timeout: Duration) -> Result<Option<DeferredCommand>, String> {
        let mut head = if let Some(cmd) = self.deferred_inbound.pop_front() {
            Some(cmd)
        } else {
            match self.inbound_rx.recv_timeout(timeout) {
                Ok(msg) => Some(DeferredCommand::Message(Box::new(msg))),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Err("IPC 通道已关闭".into()),
            }
        };
        // t2-pb1 fix#14：导航抢占挂起输入（Chrome 导航优先于输入的既有语义）。
        // b1 旅程实测：goto 前积压的注入/鼠标事件在普通通道逐个同步等 28-30s 脚本臂，
        // Navigate IPC 滞留 106s，宿主侧 15s 导航超时必炸。队首非 Navigate 时非阻塞排干
        // 入站通道（保持到达序），若队列中有 Navigate 则提前到队首先派发，其余消息相对
        // 顺序不变。输入事件不被丢弃，仅在导航后继续处理（导航本身会复位文档状态）。
        // T27 返修3（RC2-F1）：队首为扣压 POST 意图时不抢占——它是更早到达的导航
        // 意图，按统一 FIFO 先执行、后到导航随后执行即「终态=最后到达」；若提升
        // 后到导航反使旧 POST 终态反超。
        if let Some(DeferredCommand::Message(msg)) = head.as_ref()
            && !matches!(msg.kind, IpcMessageKind::Navigate(_))
        {
            head = Self::promote_pending_navigation(head, &mut self.deferred_inbound, || {
                let mut drained = Vec::new();
                while let Ok(later) = self.inbound_rx.try_recv() {
                    drained.push(later);
                }
                drained
            });
        }
        // T79 二层：载入洪流下 AutomationRequest 与渲染消息同队 FIFO，主循环每轮
        // 派发一条消息且每条经 run_frame_transaction 全量重排版，消费节拍 ~16ms/条
        // ——bilibili 载入积压下求值排队 22s（§399 判别：AutomationRequest 无优先
        // 权），headless automation_request 35s 磨窗超时冻 mux。队首非 Navigate/
        // 求值时非阻塞排干入站通道（保持到达序），取最早的 AutomationRequest 提前
        // 派发，其余消息相对顺序不变。Navigate 优先于求值：队首为 Navigate 或导航
        // 抢占已命中时不再提升——在即将被替换的文档上求值无意义；求值不使任何
        // 消息陈旧（fix#14 的导航陈旧丢弃语义不适用），前置消息仅回队不丢弃。
        if let Some(DeferredCommand::Message(msg)) = head.as_ref()
            && !matches!(
                msg.kind,
                IpcMessageKind::Navigate(_) | IpcMessageKind::AutomationRequest(_) | IpcMessageKind::SetViewport(_)
            )
        {
            head = Self::promote_pending_automation_request(head, &mut self.deferred_inbound, || {
                let mut drained = Vec::new();
                while let Ok(later) = self.inbound_rx.try_recv() {
                    drained.push(later);
                }
                drained
            });
        }
        // t11 resize 风暴（guideline #13）：连续 SetViewport 是可替代的完整视口状态，
        // 拖拽时 winit 以 vsync 级频率重发，而每条全量重排版 ~百 ms 级——不合并会让
        // 陈旧 resize 在入站队列线性堆积（1s 拖拽 → 级联数十秒追帧，"幻灯片"）。
        // 队首是 SetViewport 时吸收后续连续 SetViewport（latest-wins），遇首个非
        // SetViewport 消息即停（其后消息保持到达序，避免输入读到超前视口）。
        if let Some(DeferredCommand::Message(msg)) = head.as_ref()
            && matches!(msg.kind, IpcMessageKind::SetViewport(_))
        {
            let mut dropped = 0usize;
            loop {
                let front_is_set_viewport = self.deferred_inbound.front().is_some_and(
                    |d| matches!(d, DeferredCommand::Message(m) if matches!(m.kind, IpcMessageKind::SetViewport(_))),
                );
                if !front_is_set_viewport {
                    break;
                }
                head = self.deferred_inbound.pop_front();
                dropped += 1;
            }
            while let Ok(later) = self.inbound_rx.try_recv() {
                if matches!(later.kind, IpcMessageKind::SetViewport(_)) {
                    head = Some(DeferredCommand::Message(Box::new(later)));
                    dropped += 1;
                } else {
                    // 迟于 head 到达：排在 deferred 队尾，下一轮先于更新入站消息派发。
                    self.deferred_inbound
                        .push_back(DeferredCommand::Message(Box::new(later)));
                    break;
                }
            }
            if dropped > 0
                && let Some(DeferredCommand::Message(head_msg)) = head.as_ref()
                && let IpcMessageKind::SetViewport(params) = &head_msg.kind
            {
                resize_trace(format!(
                    "coalesced {dropped} stale SetViewport, latest {}x{}",
                    params.width, params.height
                ));
            }
        }
        Ok(head)
    }

    /// 用当前 cached_html/css 经 WebView 重绘并发布（脚本改 DOM 后的重渲染路径）。
    fn rerender_publish_webview(&mut self) -> Result<(), String> {
        self.invalidate_script_render();
        let html = self.cached_html.clone();
        let font_loader = &self.font_loader;
        let font_id = self.font_id;
        let wv = self.webview.as_mut().expect("webview");
        text_metrics::with_measure_ctx_opt(font_loader, font_id, || {
            // DOM 变更不能丢弃异步页面加载器已经加载的外链样式表。
            // https://html.spec.whatwg.org/multipage/semantics.html#the-link-element
            wv.reload_html_after_script(&html);
        });
        self.publish_webview(None, true)
    }

    fn dispatch_dom_at(
        &mut self,
        selector: Option<String>,
        x: f32,
        y: f32,
        event_type: &str,
        detail: Option<DomEventDetail>,
    ) -> DomDispatchResult {
        let selector = selector.or_else(|| {
            if matches!(event_type, "keydown" | "keyup" | "keypress") {
                self.interaction
                    .focus_owner()
                    .or_else(|| {
                        let target = self.interaction.pointer_target();
                        if target.is_empty() { None } else { Some(target) }
                    })
                    .map(str::to_string)
            } else {
                self.webview
                    .as_ref()
                    .and_then(|wv| wv.hit_test_element(x, y))
                    .map(|hit| selector_from_element_hit(&hit))
            }
        });
        if let Some(sel) = selector {
            if matches!(event_type, "mousedown" | "mouseup" | "mousemove" | "click" | "dblclick") {
                self.interaction.set_pointer_target(sel.clone());
            }
            let js_enabled = self.javascript_enabled;
            let current_url = self.current_url.as_deref().unwrap_or("about:blank").to_string();
            // T68 返修（缺陷首轮 D1）：onclick 等 DOM-mutating 派发的渲染与其余
            // 产帧路径同点包 measure ctx（menu/手风琴/Tab 点击曾产出 estimate 帧
            // 且持续到下次全量重排版）。
            let font_loader = self.font_loader.duplicate();
            let font_id = self.font_id;
            let mut ctx = PageScriptContext {
                html: &mut self.cached_html,
                url: &current_url,
                js_worker: &self.js_worker,
                webview: self.webview.as_mut(),
            };
            let result = text_metrics::with_measure_ctx_opt(&font_loader, font_id, || {
                dispatch_dom_event(&mut ctx, js_enabled, &sel, event_type, detail.as_ref())
            });
            if result.html_changed {
                // 事件回调产生的 mutation 已由 WebView 增量渲染，只需发布新帧。
                self.invalidate_script_render();
                let _ = self.publish_webview(None, true);
            }
            result
        } else {
            DomDispatchResult {
                default_allowed: true,
                html_changed: false,
            }
        }
    }

    /// 经浏览器 IPC 代理 GET 请求。
    fn fetch_get(&mut self, url: &str) -> Result<Vec<u8>, String> {
        if self.stub_network {
            return Err(format!("stub network (no browser process): {url}"));
        }
        self.ipc_fetch_via_browser(url, "GET", &[], None)
            .map(|(bytes, _)| bytes)
    }

    /// 经浏览器 IPC 代理 POST 请求（R3055 form POST 导航）。body = urlencoded form data，
    /// Content-Type=application/x-www-form-urlencoded（FetchParams 经浏览器侧 default_fetch_handler
    /// → HttpClient::send POST，与页面 fetch() API R2923 同通路）。
    fn fetch_post(&mut self, url: &str, body: &str) -> Result<Vec<u8>, String> {
        if self.stub_network {
            return Err(format!("stub network (no browser process): {url}"));
        }
        self.ipc_fetch_via_browser(
            url,
            "POST",
            &[("Content-Type", "application/x-www-form-urlencoded")],
            if body.is_empty() { None } else { Some(body) },
        )
        .map(|(bytes, _)| bytes)
    }

    /// 阻塞 fetch 生产入口（POST form 导航 / 后退前进整页重取 / FontFace.load 字节）。
    /// 发 `FetchRequest` 后进入 [`ipc_fetch_wait_step`] 等待循环：点击/输入类消息即时
    /// 让位 [`Self::dispatch_message`]（与主循环同款分发；字段借用随 step 返回结束，
    /// 此处 `&mut self` 合法），其余非目标消息与被扫到的扣压 POST 意图暂存
    /// `wait.skipped`，收尾按到达序回填 [`Self::deferred_inbound`] 队首。
    ///
    /// 深度守卫：输入派发可运行任意页面脚本，若再入阻塞 fetch，返回 Err 而非嵌套
    /// 等待——嵌套时内层可能吞走外层的 FetchResponse 到自己的 skipped，时序耦合
    /// 不可控；POST 重发还会二次提交表单。已知再入路径（等待期 POST 表单提交触发
    /// 的 POST 导航）已在 [`Self::navigate_with`] 顶部扣压至 [`Self::deferred_inbound`]，
    /// 本守卫仅防御未知页面行为。
    fn ipc_fetch_via_browser(
        &mut self,
        url: &str,
        method: &str,
        headers: &[(&str, &str)],
        body: Option<&str>,
    ) -> Result<(Vec<u8>, Option<String>), String> {
        if self.ipc_fetch_depth > 0 {
            return Err(format!("嵌套阻塞 fetch 被拒绝（在途 fetch 等待期内）: {url}"));
        }
        let request_id = self.next_fetch_id;
        self.next_fetch_id += 1;
        let msg = IpcMessage {
            id: 0,
            kind: IpcMessageKind::FetchRequest(FetchParams {
                request_id,
                url: url.to_string(),
                method: method.to_string(),
                headers: headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
                body: body.map(|b| b.as_bytes().to_vec()),
            }),
        };
        self.outbound.send(msg).map_err(|e| format!("IPC 发送失败: {e}"))?;
        let mut wait = IpcFetchWait {
            request_id,
            skipped: VecDeque::new(),
            deadline: Instant::now() + IPC_FETCH_WAIT_MAX,
        };
        self.ipc_fetch_depth += 1;
        let result = loop {
            match ipc_fetch_wait_step(
                &mut self.outbound,
                &self.inbound_rx,
                &mut self.deferred_inbound,
                &mut wait,
            ) {
                Ok(IpcFetchStep::Done(result)) => break result,
                Ok(IpcFetchStep::Yield(input)) => {
                    // 主循环同款分发路径；非断连错误只记录不中断（与主循环对派发
                    // 错误的容忍一致），fetch 继续等目标响应。
                    if let Err(e) = self.dispatch_message(*input) {
                        if browser_ipc_disconnected(&e) {
                            break Err(e);
                        }
                        tracing::warn!("fetch 等待期输入派发失败: {e}");
                    }
                }
                Err(e) => break Err(e),
            }
        };
        self.ipc_fetch_depth -= 1;
        // T27 返修3（RC2-F1）：按到达序回填队首——skipped 是本窗从队首扫出的条目，
        // 均早于窗收场后仍留在队列中的条目，须回到它们之前（append 会把早到者压到
        // 迟到者之后，终态错）。统一队列后 skipped 还可能含扣压 POST 意图（窗内
        // 输入派发暂存、下一步被扫出），与消息同序回填。
        for cmd in wait.skipped.into_iter().rev() {
            self.deferred_inbound.push_front(cmd);
        }
        result
    }

    fn push_history(&mut self, url: &str) {
        if self.history_index + 1 < self.history.len() {
            self.history.truncate(self.history_index + 1);
            let keep_through = self.history_index;
            self.history_pages.retain(|&index, _| index <= keep_through);
        }
        if self.history.last().map(String::as_str) != Some(url) {
            self.history.push(url.to_string());
            self.history_index = self.history.len().saturating_sub(1);
            self.history_pages.remove(&self.history_index);
        }
    }

    /// 离开当前文档前派发 pagehide 并保存当前历史条目的文档快照。
    fn snapshot_current_page_state(&mut self) {
        if self.current_url.is_none() {
            return;
        }
        let script = "(function(){try{var E=globalThis.PageTransitionEvent||globalThis.Event;window.dispatchEvent(new E('pagehide',{persisted:false}));}catch(e){}try{return JSON.stringify({html:document.documentElement.outerHTML});}catch(e2){return '';}})()";
        let Ok(raw) = zero_page_runtime::JsExecutor::execute_script_priority_bounded(
            &self.js_worker,
            script,
            zero_page_runtime::USER_ACTION_SCRIPT_TIMEOUT,
        ) else {
            return;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(raw.trim()) else {
            return;
        };
        if let Some(html) = value.get("html").and_then(|v| v.as_str())
            && !html.is_empty()
        {
            self.history_pages.insert(self.history_index, html.to_string());
        }
    }

    fn history_url(&self, index: usize) -> Option<&str> {
        self.history.get(index).map(String::as_str)
    }

    fn reset_document_fonts(&mut self) {
        // https://drafts.csswg.org/css-font-loading/#font-face-source
        // 下载字体属于文档；URL、LoadHtml 和历史导航共用这一释放边界。
        self.font_loader = self.base_font_loader.duplicate();
        self.downloaded_font_ids.clear();
        if let Some(wv) = self.webview.as_mut() {
            wv.set_font_resolver(self.font_loader.build_font_resolver());
            wv.set_font_metric_map(self.font_loader.build_line_metric_map());
        }
    }

    fn run_staged_load(
        &mut self,
        page_url: String,
        html: String,
        push_history: bool,
        send_complete: bool,
    ) -> Result<(), String> {
        self.reset_document_fonts();
        self.pending_script_prefetch = None;
        // 动态脚本队列随文档释放：其 inflight Receiver 的 Sender 在 inflight_fetches.clear()
        // 中被丢弃，滞留队列会因通道断开永不收口（tick 视 Disconnected 为完成，见
        // PendingDynamicScripts::tick）。
        self.pending_dynamic_scripts = None;
        self.executed_external_scripts.clear();
        self.inflight_fetches.clear();
        // K1：缺图批量状态随文档复位（旧文档在途/已收齐响应废弃；其迟到响应按
        // 未知 request_id 落主循环 dispatch 忽略臂）。
        self.image_batch.reset();
        self.js_worker.reset_document_state();
        self.begin_navigation_timing();
        if push_history {
            self.push_history(&page_url);
        }
        self.send_regular(IpcMessageKind::NavigationStarted(NavigationStartedParams {
            url: page_url.clone(),
            navigation_epoch: self.navigation_epoch,
        }))?;
        self.send_regular(IpcMessageKind::UrlChanged(page_url.clone()))?;
        self.current_url = Some(page_url.clone());
        self.cached_html = html.clone();
        self.cached_css = String::new();

        self.webview
            .as_mut()
            .expect("webview")
            .prepare_document_state(&page_url);
        self.start_pending_load(PendingLoad {
            load: AsyncPageLoad::from_html(page_url.clone(), html),
            page_url,
            deadline: Instant::now() + PAGE_LOAD_DEADLINE,
            run_scripts_after: true,
            emit_load_complete: send_complete,
            dcl_sent: false,
            load_complete_emitted: false,
        })
    }

    fn show_error_page(&mut self, page_url: &str, error: &str) -> Result<(), String> {
        tracing::error!("页面加载失败 ({page_url}): {error}");
        self.pending_load = None;
        self.send(IpcMessageKind::LoadFailed(error.to_string()))?;
        let html = error_page::generate_error_page(page_url, error);
        let error_url = format!("error://{page_url}");
        self.send_regular(IpcMessageKind::UrlChanged(error_url.clone()))?;
        self.current_url = Some(error_url.clone());
        self.cached_html = html.clone();
        self.cached_css.clear();
        self.webview
            .as_mut()
            .expect("webview")
            .prepare_document_state(&error_url);
        self.start_pending_load(PendingLoad {
            load: AsyncPageLoad::from_html(error_url.clone(), html),
            page_url: error_url,
            deadline: Instant::now() + PAGE_LOAD_DEADLINE,
            run_scripts_after: false,
            emit_load_complete: false,
            dcl_sent: false,
            load_complete_emitted: false,
        })?;
        self.send(IpcMessageKind::TitleChanged("加载失败".to_string()))
    }

    fn handle_navigate(&mut self, params: NavigateParams) -> Result<(), String> {
        self.navigate_with(params, "GET", None)
    }

    /// 执行等待窗扣压的 POST 导航意图（统一命令队列回放到 [`DeferredCommand::PostNav`]）。
    /// 此刻外层 fetch 已收场（depth 回 0），fetch_post 携完整 method+body 提交不落
    /// GET 回落（返修1）；epoch 取当前值重算（与 Navigate intent 构造点同式）。
    fn execute_deferred_post_nav(&mut self, nav: DeferredPostNav) -> Result<(), String> {
        let params = NavigateParams {
            url: nav.params.url,
            referrer: nav.params.referrer,
            navigation_epoch: self.navigation_epoch.wrapping_add(1),
        };
        self.navigate_with(params, &nav.method, nav.body.as_deref())
    }

    /// 导航内部核心（R3055 参数化 method+body）。共享导航态设置（history/URL/清缓存/焦点/epoch/document state），
    /// 然后按 method 取主文档：**GET** → [`AsyncPageLoad::start`]（异步主文档，既有路径）；
    /// **POST** → 同步 [`Self::fetch_post`] body → [`AsyncPageLoad::from_html`]（绕过异步主文档 GET 路径——
    /// 主文档 fetch host 不支持 method；POST 响应即文档 HTML，外链子资源仍经 host 异步抓取）。POST fetch 失败 →
    /// 回落 GET `start`（保 load 状态机一致，复用既有 load-failure 处理；documented）。
    /// 阻塞 fetch 等待期（depth>0）到达的 POST 导航先于此扣压（DF1-F1），见 [`Self::deferred_inbound`]。
    fn navigate_with(&mut self, params: NavigateParams, method: &str, body: Option<&str>) -> Result<(), String> {
        // T27 返修（DF1-F1）：阻塞 fetch 等待期（ipc_fetch_depth > 0）到达的 POST 导航会
        // 经下方 fetch_post 再入 ipc_fetch_via_browser，深度守卫必返 Err；此前 `let Ok(bytes)`
        // 把该 busy Err 混同真实 fetch 失败，落入尾部 GET 回落——表单 body 静默丢失（修复
        // 前该输入整体扣压、外层 fetch 完成后正常 POST）。busy 恢复扣压语义：意图按到达
        // 时刻入统一命令队列（T27 返修3 RC2-F1，见 [`DeferredCommand`]），主循环在队列
        // 序位回放执行；届时 depth == 0，fetch_post 携 body 正确提交。GET 导航走
        // AsyncPageLoad::start 异步主文档（不再入阻塞 fetch），维持 T27-P35 即时派发
        // 语义；判据仅为「该导航需要阻塞 fetch 臂」，无 URL/站点特判。
        if self.ipc_fetch_depth > 0 && method.eq_ignore_ascii_case("POST") {
            // T27 返修2（DF2-F3）：入队而非单槽覆盖——同窗第二个 POST 意图不再令首个
            // 静默丢失（修前基线两次回放各自发出），统一队列按到达序逐条执行。
            self.deferred_inbound
                .push_back(DeferredCommand::PostNav(DeferredPostNav {
                    params,
                    method: method.to_string(),
                    body: body.map(str::to_string),
                }));
            return Ok(());
        }
        // T62-D1 返修：zero:// 内部页由浏览器生成与装载（load_local_tab_url 分派），
        // 渲染端网络栈无 zero:// scheme 处理（fetch builder error → 错误页）。
        // GET 无 body 的 zero:// 导航转交浏览器（与单进程 worker 回执
        // pending_navigations 同语义）；带 body/非 GET 的 zero:// 维持原错误路径。
        if method.eq_ignore_ascii_case("GET") && body.is_none() && params.url.starts_with("zero://") {
            return self.send_regular(IpcMessageKind::TabNavigateRequest(TabNavigateRequestParams {
                url: params.url.clone(),
                method: method.to_string(),
                body: None,
                initiator: self.current_url.clone(),
            }));
        }
        // Android Chrome 对齐：file:// 本地文件导航不打开（Chrome Android 同样拒绝，
        // 避免 renderer 无差别直读本地文件的安全面）；也不送 reqwest（builder error
        // 技术性文案对用户无意义）——渲染专属双语说明页（2026-12-26）。
        if cfg!(target_os = "android") && params.url.starts_with("file://") {
            return self.show_error_page(&params.url, crate::error_page::local_file_unsupported_message());
        }
        self.snapshot_current_page_state();
        tracing::info!("导航到: {} ({})", params.url, method);
        // T91 导航相 mark（ZW_JS_WORKER_CENSUS sink 模式）：nav begin = 导航提交处锚
        // （POST 扣压与 zero:// 转交已在其上早退，不落 mark）——载入相（nav→首个
        // complete）起点；主线程 epoch 毫秒域，与 js worker 线程逐臂行可对齐。
        if crate::js_worker::nav_phase_mark_enabled() {
            crate::js_worker::nav_phase_mark_line(&format!(
                "nav begin navigate t={} url={}",
                automation_trace_epoch_ms(),
                params.url
            ));
        }
        // T36/H3 仪拍：导航内部分段时刻标（preclear→复位→发送→清态→世代→文档态→回收）。
        let nav_i_start = nav_trace_t0();
        // A submit/click may have dirtied the old document earlier in the same
        // input transaction. Never publish that stale snapshot under the new epoch.
        self.frame_transaction.discard_pending();
        self.pending_frame_title = None;
        self.last_published_title = None;
        self.pending_frame_network_fetch = false;
        self.pending_focus_repaint = false;
        self.pending_load = None;
        self.pending_script_prefetch = None;
        // 动态脚本队列随导航释放（同 run_staged_load：Sender 被 inflight_fetches.clear()
        // 丢弃，滞留条目依赖 tick 的 Disconnected 完成路径收口，这里直接清队）。
        self.pending_dynamic_scripts = None;
        self.executed_external_scripts.clear();
        self.inflight_fetches.clear();
        // K1：缺图批量状态随导航复位（同 run_staged_load；迟到响应按未知
        // request_id 落 dispatch 忽略臂）。
        self.image_batch.reset();
        let nav_i_reset = nav_trace_t0();
        self.js_worker.reset_document_state();
        self.begin_navigation_timing();
        let nav_i_send = nav_trace_t0();
        self.push_history(&params.url);
        self.send_regular(IpcMessageKind::NavigationStarted(NavigationStartedParams {
            url: params.url.clone(),
            navigation_epoch: params.navigation_epoch,
        }))?;
        self.send_regular(IpcMessageKind::UrlChanged(params.url.clone()))?;
        let nav_i_clear = nav_trace_t0();
        self.current_url = Some(params.url.clone());
        self.cached_html.clear();
        self.cached_css.clear();
        // S8：新页面图片 key 空间不同——清空已发送记录，确保新页图片像素被传输
        self.sent_image_keys.clear();
        self.reset_document_fonts();
        // P1a change-on-blur：导航清焦点状态（新页面无焦点）。
        self.form_controls.clear();
        self.interaction.clear();
        let nav_i_epoch = nav_trace_t0();

        self.navigation_epoch = params.navigation_epoch;
        // M3-S1c：共享槽同步（worker patch Register 世代快照源）。
        self.navigation_epoch_shared
            .store(self.navigation_epoch, std::sync::atomic::Ordering::Relaxed);
        self.document_generation = self.document_generation.wrapping_add(1).max(1);
        let nav_i_prepare = nav_trace_t0();
        let page_url = params.url.clone();
        self.webview
            .as_mut()
            .expect("webview")
            .prepare_document_state(&page_url);
        let nav_i_reclaim = nav_trace_t0();
        // T13 S2/S4/S6/S7：导航落定增量回收（worker 侧对称臂在 js_worker Reset 尾）。
        self.reclaim_after_document_reset();
        // T36/H3 仪拍：导航内部分段落行（门关恒跳过）。POST 阻塞 fetch 臂在本行之后，
        // 其网络时长不计入派发成本（见下方 POST 分支注释）。
        if *NAV_DISPATCH_TRACE
            && let (Some(a), Some(b), Some(c), Some(d), Some(e), Some(f), Some(g), Some(h)) = (
                nav_i_start,
                nav_i_reset,
                nav_i_send,
                nav_i_clear,
                nav_i_epoch,
                nav_i_prepare,
                nav_i_reclaim,
                nav_trace_t0(),
            )
        {
            let ms = |x: std::time::Instant, y: std::time::Instant| y.duration_since(x).as_secs_f64() * 1000.0;
            tracing::info!(
                total_ms = (ms(a, h) * 1000.0).round() / 1000.0,
                preclear_ms = (ms(a, b) * 1000.0).round() / 1000.0,
                reset_ms = (ms(b, c) * 1000.0).round() / 1000.0,
                send_ms = (ms(c, d) * 1000.0).round() / 1000.0,
                clear_ms = (ms(d, e) * 1000.0).round() / 1000.0,
                epoch_ms = (ms(e, f) * 1000.0).round() / 1000.0,
                prepare_ms = (ms(f, g) * 1000.0).round() / 1000.0,
                reclaim_ms = (ms(g, h) * 1000.0).round() / 1000.0,
                "navtrace: nav-internal"
            );
        }

        // R3055：POST 导航——同步 fetch POST body → from_html。POST fetch 失败（stub_network / 网络/HTTP
        // 错误）→ 不命中此分支，回落下方 GET `start`（保 load 状态机一致，复用既有 load-failure 处理）。
        if method.eq_ignore_ascii_case("POST")
            && let Ok(bytes) = self.fetch_post(&page_url, body.unwrap_or_default())
        {
            let html = String::from_utf8_lossy(&bytes).into_owned();
            let r = self.start_pending_load(PendingLoad {
                load: AsyncPageLoad::from_html(page_url.clone(), html),
                page_url,
                deadline: Instant::now() + PAGE_LOAD_DEADLINE,
                run_scripts_after: true,
                emit_load_complete: true,
                dcl_sent: false,
                load_complete_emitted: false,
            });
            return r;
        }
        if page_url.eq_ignore_ascii_case("about:blank") || page_url.to_ascii_lowercase().starts_with("about:") {
            let html = "<!doctype html><html><head><title></title></head><body></body></html>";
            return self.start_pending_load(PendingLoad {
                load: AsyncPageLoad::from_html(page_url.clone(), html.to_string()),
                page_url,
                deadline: Instant::now() + PAGE_LOAD_DEADLINE,
                run_scripts_after: true,
                emit_load_complete: true,
                dcl_sent: false,
                load_complete_emitted: false,
            });
        }
        if zero_net::is_file_url(&page_url) {
            match zero_net::read_file_url(&page_url) {
                Ok(response) => {
                    let html = String::from_utf8_lossy(&response.body).into_owned();
                    return self.start_pending_load(PendingLoad {
                        load: AsyncPageLoad::from_html(page_url.clone(), html),
                        page_url,
                        deadline: Instant::now() + PAGE_LOAD_DEADLINE,
                        run_scripts_after: true,
                        emit_load_complete: true,
                        dcl_sent: false,
                        load_complete_emitted: false,
                    });
                }
                Err(error) => return self.show_error_page(&page_url, &error.to_string()),
            }
        }
        self.start_pending_load(PendingLoad {
            load: AsyncPageLoad::start(page_url.clone()),
            page_url,
            deadline: Instant::now() + PAGE_LOAD_DEADLINE,
            run_scripts_after: true,
            emit_load_complete: true,
            dcl_sent: false,
            load_complete_emitted: false,
        })
    }

    /// T13：导航落定增量回收收口（设计卡 §3 推荐方案 A——只回收已 free 内存与
    /// cache-by-design 条目，零语义面；触发点 = `navigate_with` 的
    /// prepare_document_state 之后）。
    ///
    /// S4 主线程 thread_local 槽清空（worker 槽在 js_worker Reset 臂尾对称清）+
    /// S6 共享 HTTP 缓存预算收缩（disk 层兜底不动）+ S2 主侧 `malloc_trim`
    /// （`ZEROWEB_NAV_TRIM=0` 关）+ S7 探针打点（`ZEROWEB_MEM_PROBE=1`，观测腿）。
    fn reclaim_after_document_reset(&mut self) {
        // S4：主线程槽清空（单槽 cache 语义不变，下次查询重建）——µs 级，保持同步。
        zero_engine::clear_rect_doc_cache();
        zero_engine::js_dom_bridge::clear_view_doc_cache();
        // T13 R1：S6 收缩/S2 trim/S7 探针移出首载测窗（处置工单主控 M1）——此处只
        // 累计待回收代数，主循环 tick 在 loading 翻转沿重锚的 deadline 到点后经
        // `fire_deferred_reclaim` 统一执行（窗口证据见 t13-rework-frozen.md）。
        self.reclaim_sched.note_reset();
    }

    /// T13 R1：延迟回收到点触发（主循环 tick，settle+D）——S6/S2/S7 主侧批量 +
    /// 向 js worker 投递 `DeferredReclaim`（isolate 线程执行 S3 通知与 worker trim）。
    /// 相邻 reset 间距 < D 时合并为一次 fire（gens 累加；gens=0 的工厂态 fire 合法）。
    fn fire_deferred_reclaim(&mut self, gens: u32) {
        // S6：共享 default HTTP 缓存收缩至导航预算（poisoned 锁内数据仍有效，照常收缩）。
        let evicted = zero_net::shared_http_cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .shrink_to_bytes(zero_net::http_cache::HTTP_CACHE_NAV_SHRINK_BYTES);
        tracing::info!(target: "mem_reclaim", gens = gens as u64, evicted = evicted as u64, "http_shrink");
        // S2：主侧 trim——与 worker 延迟点统一；归还 DOM/cache 释放窗的 arena 页。
        // `ZEROWEB_NAV_TRIM=0` 关（token 全零面，预注册）。
        if crate::mem_reclaim::nav_trim_enabled() {
            crate::mem_reclaim::malloc_trim_now("nav_trim", gens);
        }
        // S7：填充量探针（svg 重栅格条目/shape 缓存条目/canvas 上下文/HTTP 字节/PSS）。
        if crate::mem_reclaim::mem_probe_enabled() {
            let (svg_len, canvas_len) = self.webview.as_ref().map_or((0, 0), |wv| wv.mem_probe_cache_lens());
            let shape_len = self.font_loader.shape_cache_len();
            let http_bytes = zero_net::shared_http_cache()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .total_bytes();
            let pss_kb = crate::mem_reclaim::read_process_pss_kb().unwrap_or(0);
            tracing::info!(
                target: "mem_probe",
                pss_kb,
                svg_len,
                shape_len,
                canvas_len,
                http_bytes,
                "nav settle probe"
            );
        }
        // worker 侧（S3 通知无条件维持首轮 OFF 面；S2 worker trim 随 NAV_TRIM 门）。
        if let Err(e) = self.js_worker.submit_deferred_reclaim(gens) {
            tracing::warn!(gens = gens as u64, "deferred worker reclaim submit failed: {e}");
        }
    }

    /// T104 G2：主环 busy 态判定（idle trim 活动沿面）——任一待办/播放/rAF 挂起
    /// 即非 idle。与主循环逐迭代消费面同源（run 顶部 busy 分支＋媒体/rAF 泵条件）。
    /// T104 返修 DF-1 增第 9 条件：worker 最近脚本执行 recency（DF-R1 勘定由执行中
    /// 计数旗标改窗读——首版是 16ms 采样下的瞬态脉冲读，稀疏定时器页窗锚定概率≈
    /// 占空比；recency 窗读使「连续无活动达 [`crate::mem_reclaim::IDLE_TRIM_DELAY`]」
    /// 为确定性判据）。isolate 只在脚本执行臂推进（`Execute`/`ExecuteModule`/
    /// `ResolveAsyncCallback` 的定时器/fetch/promise 续体求值），稳态活跃页的回调
    /// 均落在其中某臂内，acquire/Drop 双点刷新时刻戳（共享队列瞬时非空窗口窄，
    /// 不作信号）。
    fn idle_trim_busy(&self) -> bool {
        self.pending_load.is_some()
            || self.pending_script_prefetch.is_some()
            || self.pending_dynamic_scripts.is_some()
            || self.image_batch.has_pending()
            || !self.pending_automation_replies.is_empty()
            || !self.deferred_inbound.is_empty()
            || (self.javascript_enabled && !self.page_hidden && self.js_worker.raf_interest())
            || self
                .js_worker
                .script_activity_recent(crate::mem_reclaim::IDLE_TRIM_DELAY)
            || self
                .webview
                .as_ref()
                .map(|wv| {
                    wv.video_players()
                        .lock()
                        .map(|reg| reg.is_any_playing())
                        .unwrap_or(false)
                })
                .unwrap_or(false)
    }

    fn handle_load_html(&mut self, params: LoadHtmlParams) -> Result<(), String> {
        self.navigation_epoch = params.navigation_epoch;
        // M3-S1c：共享槽同步（同 handle_navigate）。
        self.navigation_epoch_shared
            .store(self.navigation_epoch, std::sync::atomic::Ordering::Relaxed);
        self.document_generation = self.document_generation.wrapping_add(1).max(1);
        self.last_published_title = None;
        self.pending_focus_repaint = false;
        // P1a change-on-blur：加载新 HTML 清焦点状态。
        self.form_controls.clear();
        self.interaction.clear();
        let page_url = params.url.clone().unwrap_or_else(|| "about:blank".to_string());
        tracing::info!("加载内联 HTML: {page_url}");
        // T91 导航相 mark（sink 模式）：LoadHtml 路径导航提交锚（同 navigate_with 的
        // nav begin；how=navigate/load_html 区分两入口）。
        if crate::js_worker::nav_phase_mark_enabled() {
            crate::js_worker::nav_phase_mark_line(&format!(
                "nav begin load_html t={} url={page_url}",
                automation_trace_epoch_ms()
            ));
        }
        self.snapshot_current_page_state();
        self.cached_css = params.css.clone().unwrap_or_default();
        let css = self.cached_css.as_str();
        let mut html = params.html;
        if !css.is_empty() {
            html.push_str("\n<style>\n");
            html.push_str(css);
            html.push_str("\n</style>\n");
        }
        self.run_staged_load(page_url, html, true, true)
    }

    fn try_republish_cached(&mut self) -> Result<(), String> {
        let republish_start = Instant::now();
        let font_loader = &self.font_loader;
        let font_id = self.font_id;
        let wv = self.webview.as_mut().expect("webview");
        text_metrics::with_measure_ctx_opt(font_loader, font_id, || {
            wv.render();
        });
        resize_trace(format!("full render in {}us", republish_start.elapsed().as_micros()));
        self.publish_webview(None, true)
    }

    fn handle_set_viewport(&mut self, params: SetViewportParams) -> Result<(), String> {
        let resize_trace_start = Instant::now();
        // g49 接线：shim innerWidth/媒体查询/getComputedStyle 视口同源（CSS px）。
        // Android 宿主此前未接线，gcs_viewport_dims 回落 1280×800 → @media
        // (max-width) 全按 1280 评估，响应式布局规则失效（2026-12-27 排查）。
        zero_engine::js_dom_bridge::set_pending_layout_viewport(params.width, params.height);
        resize_trace(format!(
            "set_viewport {}x{} dsf={:.2}",
            params.width, params.height, params.device_scale_factor
        ));
        self.viewport = (params.width, params.height);
        self.device_scale_factor = if params.device_scale_factor.is_finite() && params.device_scale_factor > 0.0 {
            params.device_scale_factor
        } else {
            1.0
        };
        // 同步 worker 视口提示（快照换代后 shim innerWidth/innerHeight 校正源）。
        self.js_worker.set_viewport_hint(params.width, params.height);
        if let Some(wv) = self.webview.as_mut() {
            wv.resize(params.width, params.height);
        }
        if self
            .webview
            .as_ref()
            .is_none_or(|webview| webview.last_render().is_none())
        {
            resize_trace(format!(
                "set_viewport done (no prior render) in {}us",
                resize_trace_start.elapsed().as_micros()
            ));
            return Ok(());
        }
        // R3254（CSSOM View §resizing / UI Events §resize）：视口尺寸变化注入 `__zw_user_resize(w,h)` →
        // 更新 innerWidth/innerHeight + 派 'resize' 到 window（响应式 JS / innerWidth watcher / matchMedia）。
        // gate javascript_enabled + best-effort（先于 republish，使本帧派发）。
        // Initial viewport setup already sets the worker's hint. There is no
        // loaded page to receive a resize event before the first navigation.
        if self.javascript_enabled && self.current_url.is_some() {
            let script = zero_engine::script_user_resize(params.width as f64, params.height as f64);
            // t8：有界（用户 resize 路径，t11 风暴面同族）。
            if let Err(e) = zero_page_runtime::JsExecutor::execute_script_priority_bounded(
                &self.js_worker,
                &script,
                zero_page_runtime::USER_ACTION_SCRIPT_TIMEOUT,
            ) {
                tracing::warn!("dispatch user resize: {e}");
            }
        }
        let result = self.try_republish_after_resize();
        resize_trace(format!(
            "set_viewport done in {}us (render+publish)",
            resize_trace_start.elapsed().as_micros()
        ));
        result
    }

    /// 后台资源生命周期 M3：browser 前后台 tab 差分可见性通知（HTML Page Visibility API
    /// <https://html.spec.whatwg.org/multipage/interaction.html#visibility-statens>）——
    /// 记宿主态（rAF 泵门控 + 跨导航重注入数据源）并提交「赋值 + visibilitychange 派发」
    /// 原子脚本（handler 内读到新值，事件恰一次）。差分发送方（browser poll）保证同态
    /// 不重发，本侧不再去重。
    fn handle_set_visibility(&mut self, hidden: bool) -> Result<(), String> {
        self.page_hidden = hidden;
        // M4 GUI 生产腿观测面：可见性翻转低频（poll 差分保证同态不重发），一行日志
        // 即「tab 切换 → SetVisibility 到达 renderer」链路激活的直接证据。
        tracing::info!("renderer: page visibility -> hidden={hidden}");
        // page_hidden 声明维度的消费点在发布路径，空闲 hidden 页翻转后不再有
        // publish——采样意图必须在翻转边界即刷新（JS 关闭同样生效，置于 JS 门控前）。
        self.refresh_compositor_animation_state()?;
        // T109 G2：页面隐藏沿 V8 压还（`ZEROWEB_V8_PRESSURE_RELEASE=1` 开，默认关）
        // ——tab 切后台即触发 isolate 全堆 GC（沿到达时本 tab 已隐藏＝非前台交互
        // 路径；同态不重发由 browser poll 差分保证，一次沿一次触发）。置于 JS 门控
        // 前：压还对象是持久 isolate，与 JS 开关正交。gate 关闭＝零投递零行为差。
        if hidden
            && crate::mem_reclaim::v8_pressure_release_enabled()
            && let Err(e) = self
                .js_worker
                .submit_v8_pressure_release(crate::js_worker::V8ReleaseSource::HiddenEdge)
        {
            tracing::warn!("hidden-edge v8 pressure release submit failed: {e}");
        }
        if !self.javascript_enabled || self.current_url.is_none() {
            return Ok(());
        }
        // 有界（宿主驱动 UI 态，同 handle_set_viewport resize 派发 t11 风暴面同族）。
        let script = script_set_visibility(hidden);
        if let Err(e) = zero_page_runtime::JsExecutor::execute_script_priority_bounded(
            &self.js_worker,
            &script,
            zero_page_runtime::USER_ACTION_SCRIPT_TIMEOUT,
        ) {
            tracing::warn!("dispatch visibilitychange: {e}");
        }
        Ok(())
    }

    /// resize 后的重发布：优先增量渲染（保留 DOM/CSS 解析缓存，免整页重解析——
    /// t11 resize "幻灯片"主根因之一），无缓存（首帧/导航中）时回退全量。
    fn try_republish_after_resize(&mut self) -> Result<(), String> {
        let republish_start = Instant::now();
        let font_loader = &self.font_loader;
        let font_id = self.font_id;
        let (incremental, timings) = {
            let wv = self.webview.as_mut().expect("webview");
            text_metrics::with_measure_ctx_opt(font_loader, font_id, || match wv.render_incremental() {
                Some(result) => (true, result.timings),
                None => {
                    let result = wv.render();
                    (false, result.timings)
                }
            })
        };
        resize_trace(format!(
            "{} render in {}us (parse={:.1}ms style={:.1}ms layout={:.1}ms paint={:.1}ms total={:.1}ms)",
            if incremental { "incremental" } else { "full" },
            republish_start.elapsed().as_micros(),
            timings.parse_ms,
            timings.style_ms,
            timings.layout_ms,
            timings.paint_ms,
            timings.total_ms
        ));
        self.publish_webview(None, true)
    }

    fn handle_set_color_scheme(&mut self, params: SetColorSchemeParams) -> Result<(), String> {
        // S11：同步宿主媒体上下文（matchMedia prefers-color-scheme 求值真值源）。
        if let Ok(mut ctx) = self.media_ctx.lock() {
            ctx.prefers_color_scheme = ipc_scheme_to_engine(params.scheme);
        }
        if let Some(wv) = self.webview.as_mut() {
            wv.set_prefers_color_scheme(ipc_scheme_to_engine(params.scheme));
        }
        self.try_republish_cached()
    }

    fn handle_set_media_type(&mut self, params: SetMediaTypeParams) -> Result<(), String> {
        // S11：同步宿主媒体上下文（matchMedia media type 求值真值源）。
        if let Ok(mut ctx) = self.media_ctx.lock() {
            ctx.media_type = ipc_media_to_engine(params.media_type);
        }
        if let Some(wv) = self.webview.as_mut() {
            wv.set_media_type(ipc_media_to_engine(params.media_type));
        }
        self.try_republish_cached()
    }

    fn handle_set_print_page_setup(&mut self, params: SetPrintPageSetupParams) -> Result<(), String> {
        // T61 打印预览设置：方向/边距下推 webview（matchMedia 无 page-setup 语义，媒体上下文不涉）。
        // present=false = 清除回默认（TV-2：与 in-process 路广播语义对齐，两路不分歧）。
        if let Some(wv) = self.webview.as_mut() {
            let setup = params.present.then(|| zero_engine::PrintPageSetup {
                orientation: ipc_print_orientation_to_engine(params.orientation),
                margin_mm: params.margin_mm,
            });
            wv.set_print_page_setup(setup);
        }
        self.try_republish_cached()
    }

    fn reload_history_entry(&mut self, index: usize) -> Result<(), String> {
        let url = self
            .history_url(index)
            .ok_or_else(|| "历史记录为空".to_string())?
            .to_string();
        // T27 返修2（DF2-F1）：捕获入臂 epoch。阻塞等待窗内让位输入可即时发起新导航
        //（此刻 cached_html 未清、页面可交互，仓内导航语义「后到者胜」——后发起者
        // 推进 navigation_epoch，见 navigate_with/handle_load_html），fetch 收场后若
        // epoch 已推进，说明本次 history 重载已被窗内导航取代，陈旧结果不得覆盖——
        // 修前基线该输入整体扣压 FIFO 回放、终态=窗内导航目标；无守卫则
        // run_staged_load/show_error_page 改写 current_url/pending_load，窗内点击
        // 静默丢失。error page 路径同判。
        let arm_epoch = self.navigation_epoch;
        self.snapshot_current_page_state();
        let saved_html = self.history_pages.get(&index).cloned();
        self.history_index = index;
        if let Some(html) = saved_html {
            return self.run_staged_load(url, html, false, true);
        }
        match self.fetch_get(&url) {
            Ok(body) => {
                if self.navigation_epoch != arm_epoch {
                    tracing::info!("history 重载被等待窗内新导航取代，放弃陈旧载入: {url}");
                    return Ok(());
                }
                let html = String::from_utf8_lossy(&body).into_owned();
                self.run_staged_load(url, html, false, true)
            }
            Err(e) => {
                if self.navigation_epoch != arm_epoch {
                    tracing::info!("history 重载被等待窗内新导航取代，放弃陈旧错误页: {url}");
                    return Ok(());
                }
                self.show_error_page(&url, &e)
            }
        }
    }

    fn handle_go_back(&mut self) -> Result<(), String> {
        if self.history_index == 0 {
            tracing::info!("已在历史栈起点，无法后退");
            return self.send(IpcMessageKind::Ok);
        }
        tracing::info!("后退导航");
        self.reload_history_entry(self.history_index - 1)
    }

    fn handle_go_forward(&mut self) -> Result<(), String> {
        if self.history_index + 1 >= self.history.len() {
            tracing::info!("已在历史栈末尾，无法前进");
            return self.send(IpcMessageKind::Ok);
        }
        tracing::info!("前进导航");
        self.reload_history_entry(self.history_index + 1)
    }

    fn handle_storage_op(&mut self, params: StorageOpParams) -> Result<(), String> {
        tracing::trace!("StorageOp 转发到浏览器: {:?}", params.operation);
        self.send(IpcMessageKind::StorageOp(params))
    }

    /// 清空 renderer 进程本地 HTTP Cookie jar（`ClearHttpCookies`，浏览器指令）。
    /// renderer-trust-boundary：jar 由 `FetchResponse` Set-Cookie 写入、WS 握手
    /// `ws_handshake_cookie` 消费；browser 权威 jar 清理时须同步，否则已清除
    /// cookie 继续附着后续 WS 握手。
    fn handle_clear_http_cookies(&mut self) -> Result<(), String> {
        let store = zero_net::shared_cookie_store();
        let mut jar = store.lock().expect("shared cookie store lock");
        jar.clear();
        tracing::info!("renderer 本地 cookie jar 已按浏览器指令清空");
        Ok(())
    }

    fn handle_heartbeat(&mut self) -> Result<(), String> {
        self.send(IpcMessageKind::Heartbeat)
    }

    fn handle_hit_test_link(&mut self, msg_id: u64, params: HitTestLinkParams) -> Result<(), String> {
        let href = self
            .webview
            .as_ref()
            .expect("webview")
            .hit_test_link(params.x, params.y);
        tracing::trace!("HitTestLink({msg_id}) -> {:?}", href.as_deref());
        self.send_with_id(
            msg_id,
            IpcMessageKind::HitTestLinkResult(HitTestLinkResultParams { href }),
        )
    }

    fn handle_hit_test_image(&mut self, msg_id: u64, params: HitTestLinkParams) -> Result<(), String> {
        let src = self
            .webview
            .as_ref()
            .expect("webview")
            .hit_test_image(params.x, params.y);
        tracing::trace!("HitTestImage({msg_id}) -> {:?}", src.as_deref());
        self.send_with_id(
            msg_id,
            IpcMessageKind::HitTestImageResult(HitTestLinkResultParams { href: src }),
        )
    }

    fn handle_hit_test_element(&mut self, msg_id: u64, params: HitTestLinkParams) -> Result<(), String> {
        let result = self
            .webview
            .as_ref()
            .expect("webview")
            .hit_test_element(params.x, params.y)
            .map(|hit| {
                let selector = selector_from_element_hit(&hit);
                HitTestElementResultParams {
                    navigation_epoch: self.navigation_epoch,
                    document_generation: self.document_generation,
                    node_handle: Some(hit.node_handle),
                    tag_name: Some(hit.tag_name),
                    id: hit.id,
                    class_name: hit.class_name,
                    x: hit.x,
                    y: hit.y,
                    width: hit.width,
                    height: hit.height,
                    selector: Some(selector),
                }
            })
            .unwrap_or(HitTestElementResultParams {
                navigation_epoch: self.navigation_epoch,
                document_generation: self.document_generation,
                node_handle: None,
                tag_name: None,
                id: None,
                class_name: None,
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
                selector: None,
            });
        self.send_with_id(msg_id, IpcMessageKind::HitTestElementResult(result))
    }

    /// 拖放输入（dnd-compat M3）：委托 zero-webview 拖放会话状态机（命中仲裁、drag* 事件序、
    /// 取消判定同 `apply_drag_input` 单入口），回执 `consumed`/`prevented` 供浏览器仲裁。
    fn handle_drag_input(&mut self, msg_id: u64, params: DragInputParams) -> Result<(), String> {
        let phase = match params.phase {
            DragInputPhase::Down => zero_webview::DragPointerPhase::Down,
            DragInputPhase::Move => zero_webview::DragPointerPhase::Move,
            DragInputPhase::Up => zero_webview::DragPointerPhase::Up,
            DragInputPhase::Cancel => zero_webview::DragPointerPhase::Cancel,
        };
        let report = self
            .webview
            .as_mut()
            .expect("webview")
            .apply_drag_input(phase, params.x, params.y)
            .map_err(|error| error.to_string())?;
        self.send_with_id(
            msg_id,
            IpcMessageKind::DragInputResult(DragInputResultParams {
                consumed: report.consumed,
                prevented: report.prevented,
            }),
        )
    }

    /// 指针锁定输入（pointerlock-compat M3 s3）：锁定态宿主指针改道——`apply_locked_pointer_move`
    /// /`apply_locked_pointer_button` 单入口（未锁定 no-op，镜像判据；ImeEvent 同款
    /// 无回执）。锁定跃迁（页面脚本 grant/exit 经 §6.5 host 桥写镜像）由
    /// `run_frame_transaction` 收尾排空上报。IPC 面（{phase,x,y}）仅主键（button=0）；
    /// runner 路径按物理键透传（back/forward mouseup 断言面）。
    fn handle_pointer_lock_input(&mut self, params: PointerLockInputParams) -> Result<(), String> {
        let webview = self.webview.as_mut().expect("webview");
        match params.phase {
            PointerLockInputPhase::Move => {
                webview
                    .apply_locked_pointer_move(params.x, params.y)
                    .map_err(|e| e.to_string())?;
            }
            PointerLockInputPhase::Down => {
                webview
                    .apply_locked_pointer_button(zero_webview::LockedButtonPhase::Down, 0, params.x, params.y)
                    .map_err(|e| e.to_string())?;
            }
            PointerLockInputPhase::Up => {
                webview
                    .apply_locked_pointer_button(zero_webview::LockedButtonPhase::Up, 0, params.x, params.y)
                    .map_err(|e| e.to_string())?;
            }
            PointerLockInputPhase::Exit => {
                // UA 手势释放（桌面 Esc，RFC §6.6）：走页面可见 API——shim exit
                // 清态 + 派 change，§6.5 host 桥回环关镜像（帧事务尾排空上报）。
                webview
                    .execute_script("document.exitPointerLock();")
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    fn handle_dispatch_dom_event(&mut self, msg_id: u64, params: DispatchDomEventParams) -> Result<(), String> {
        let event_type = params.event_type.clone();
        let key = params.key.clone();
        let detail = if params.key.is_some() || params.code.is_some() {
            Some(DomEventDetail {
                key: params.key,
                code: params.code,
                shift_key: params.shift,
                ctrl_key: params.ctrl,
                meta_key: params.meta,
                ..Default::default()
            })
        } else if event_type == "selectstart" {
            Some(DomEventDetail {
                client_x: Some(params.x),
                client_y: Some(params.y),
                ..Default::default()
            })
        } else {
            params.client_position.map(|[x, y]| DomEventDetail {
                client_x: Some(x),
                client_y: Some(y),
                document_drag_anchor: params.document_drag_anchor,
                ..Default::default()
            })
        };
        let (mut result, activation_handled) = if event_type == "click" {
            let target = params.selector.clone().or_else(|| {
                self.webview
                    .as_ref()
                    .and_then(|webview| webview.hit_test_element(params.x, params.y))
                    .map(|hit| selector_from_element_hit(&hit))
            });
            if let Some(target) = target {
                self.dispatch_activation_click(target)?
            } else {
                (
                    self.dispatch_dom_at(None, params.x, params.y, &event_type, detail),
                    false,
                )
            }
        } else {
            (
                self.dispatch_dom_at(params.selector, params.x, params.y, &event_type, detail),
                false,
            )
        };
        // 浏览器主进程通过 DispatchDomEvent 转发输入。该路径也必须执行与
        // KeyboardEvent/MouseEvent 相同的表单默认行为，否则多进程模式下
        // 点击输入框后无法聚焦、按键也不会更新 value。
        // https://html.spec.whatwg.org/multipage/input.html#the-input-element
        if result.default_allowed && event_type == "keydown" {
            let target = self
                .interaction
                .focus_owner()
                .unwrap_or_else(|| self.interaction.pointer_target())
                .to_string();
            let key = key.as_deref().unwrap_or_default();
            // Legacy DispatchDomEvent 键盘通道（浏览器主进程 tab_manager 转发，wire 无
            // text 字段）：以单字符可打印 key 回填字符值——桌面窗口模式既有插入行为
            // 逐字节保持。CDP KeyboardEvent 通道已走忠实 text 语义（slice23）。
            let text = is_printable_key(key).then(|| key.to_string());
            self.apply_keydown_default(&target, key, text.as_deref(), params.shift, params.ctrl || params.meta)?;
            if let Some(extend) = params.document_selection_active {
                if zero_engine::is_text_input(&self.cached_html, &target) {
                    result.default_allowed = false;
                } else if self.javascript_enabled
                    && let Some(webview) = self.webview.as_mut()
                {
                    let action = webview.select_document_text(Some(&self.js_worker), extend);
                    result.default_allowed = action.as_ref().is_ok_and(|selection| !selection.canceled);
                    if action.is_ok_and(|selection| selection.changed) {
                        self.sync_cached_html_from_webview();
                        self.invalidate_script_render();
                        self.publish_webview(None, true)?;
                    }
                }
            }
        } else if result.default_allowed && event_type == "mousedown" {
            // R3254-M8：焦点切换在 mousedown（UI Events：focus 是 mousedown 默认动作，与
            // Chrome/Firefox 一致——mousedown preventDefault 阻止聚焦）。blur/change/focus
            // 先于 click 执行且不受 click 的 preventDefault 影响（此前在 click 切换会被
            // 目标 click handler 的 preventDefault 吞掉）。click 分支保留作键盘触发点击兜底。
            let target = self.interaction.pointer_target().to_string();
            if self.interaction.focus_owner() != Some(target.as_str()) {
                self.blur_focused()?;
                self.focus_target(&target)?;
            }
            if let (Some(start), Some(end)) = (params.selection_start, params.selection_end) {
                self.set_pointer_text_selection(&target, start, end);
            }
        } else if result.default_allowed && event_type == "click" {
            let target = self.interaction.pointer_target().to_string();
            // 幂等兜底：键盘触发的 click、mousedown 未命中（selector=None 路径）时仍切焦点。
            if self.interaction.focus_owner() != Some(target.as_str()) {
                self.blur_focused()?;
                self.focus_target(&target)?;
            }
            if !activation_handled && !self.activate_form_control_at(&target)? {
                self.activate_label_at(&target)?;
            }
        }
        self.send_regular_with_id(
            msg_id,
            IpcMessageKind::DispatchDomEventResult(DispatchDomEventResultParams {
                default_allowed: result.default_allowed,
            }),
        )
    }

    /// S14：drain worker fetch 观测队列 → browser/headless IPC（`FetchObserved`）。
    /// phase/seq 语义见 protocol `FetchObservedParams`。
    fn tick_fetch_observed_drain(&mut self) {
        for (phase, seq, url, method, status, data_length) in self.js_worker.take_fetch_observed() {
            if let Err(e) = self.send_regular(IpcMessageKind::FetchObserved(
                zero_protocol::message::FetchObservedParams {
                    phase,
                    seq,
                    url,
                    method,
                    status,
                    data_length,
                },
            )) {
                tracing::debug!("forward fetch observed: {e}");
            }
        }
    }

    /// S11：drain worker console 队列 → browser/headless IPC（`ConsoleLog`）。
    /// level/text/args_json 语义见 shim `_zwConsoleEmit` 与 protocol `ConsoleLogParams`。
    fn tick_console_log_drain(&mut self) {
        for (level, text, args_json) in self.js_worker.take_console_logs() {
            if let Err(e) = self.send_regular(IpcMessageKind::ConsoleLog(zero_protocol::message::ConsoleLogParams {
                level,
                text,
                args_json,
            })) {
                tracing::debug!("forward console log: {e}");
            }
        }
    }

    /// R-baidu2/P3：drain 未捕获脚本错误 → browser/headless IPC
    /// （`Runtime.exceptionThrown` 事件源）。
    fn tick_script_error_drain(&mut self) {
        for params in self.js_worker.take_script_errors() {
            if let Err(e) = self.send_regular(IpcMessageKind::ScriptError(params)) {
                tracing::debug!("forward script error: {e}");
            }
        }
    }

    /// S16：drain worker document.write 落定信号 → browser/headless IPC（
    /// `DocumentWriteSettled`，headless 重发 `Page.loadEventFired` 族）。
    fn tick_document_write_drain(&mut self) {
        for _ in 0..self.js_worker.take_document_write_settled() {
            if let Err(e) = self.send_regular(IpcMessageKind::DocumentWriteSettled(
                zero_protocol::message::DocumentWriteSettledParams { generation: 0 },
            )) {
                tracing::debug!("forward document write settled: {e}");
            }
        }
    }

    fn handle_mouse_event(&mut self, params: MouseEventParams) -> Result<(), String> {
        use zero_protocol::message::MouseEventType;
        let event_type = match params.event_type {
            MouseEventType::Down => "mousedown",
            MouseEventType::Up => "mouseup",
            MouseEventType::Move => "mousemove",
            MouseEventType::Click => "click",
            MouseEventType::DblClick => "dblclick",
        };
        // 指针坐标随事件注入（UI Events MouseEventInit）——CDP Input 面 Playwright
        // hit-target 拦截器经 event.clientX/Y 复核命中点（S10 实测：缺坐标 → 误判
        // "html intercepts pointer events"）。
        let pointer_detail = DomEventDetail {
            client_x: Some(params.x),
            client_y: Some(params.y),
            ..Default::default()
        };
        let (dispatch_result, activation_handled) = if event_type == "click" {
            let target = self
                .webview
                .as_ref()
                .and_then(|webview| webview.hit_test_element(params.x, params.y))
                .map(|hit| selector_from_element_hit(&hit));
            if let Some(target) = target {
                self.dispatch_activation_click_with_pointer(target, pointer_detail)?
            } else {
                (
                    self.dispatch_dom_at(None, params.x, params.y, event_type, Some(pointer_detail)),
                    false,
                )
            }
        } else {
            // mousemove 照常派发（P1a 此前跳过——页面 hover 面与命中拦截面（PW hit-target
            // 拦截器挂 document mousemove 捕获）依赖其送达；未命中目标时 dispatch_dom_at
            // 内部无选择器即 no-op）。
            (
                self.dispatch_dom_at(None, params.x, params.y, event_type, Some(pointer_detail)),
                false,
            )
        };
        let click_default_allowed = dispatch_result.default_allowed;
        // P1a form submit：click 命中 submit button → 提交 enclosing form（submit 事件）。
        // P1a checkbox：click 命中 checkbox → 翻转 checked + 派发 change。
        // dispatch_dom_at 已据命中点更新 pointer target。
        if event_type == "mousedown" && click_default_allowed {
            // R3254-M8：焦点切换在 mousedown（与 DispatchDomEvent 主路径对称；mousedown
            // preventDefault 阻止聚焦，Chrome 语义）。
            let target = self.interaction.pointer_target().to_string();
            if self.interaction.focus_owner() != Some(target.as_str()) {
                self.blur_focused()?;
                self.focus_target(&target)?;
            }
        }
        if event_type == "click" {
            let target = self.interaction.pointer_target().to_string();
            // P1a change-on-blur：focus 变化优先（mousedown→focus→click 近似）——旧焦点失焦
            // （blur + change 若 value 变），新焦点获焦（focus 若 text input）。幂等兜底：
            // mousedown 已切换时此处跳过；键盘触发 click / mousedown 未命中时仍生效。
            if self.interaction.focus_owner() != Some(target.as_str()) {
                self.blur_focused()?;
                self.focus_target(&target)?;
            }
            // P1a form submit/checkbox/radio/reset/label：仅 click 未取消时执行默认动作。
            if activation_handled {
                // The shared activation plan handled the default action.
            } else if click_default_allowed && self.activate_form_control_at(&target)? {
                // 已激活。
            } else if click_default_allowed && self.activate_label_at(&target)? {
                // 已转发到关联控件。
            } else if let Some(url) = zero_engine::anchor_click_target(
                &self.cached_html,
                &target,
                self.current_url.as_deref().unwrap_or("about:blank"),
            ) {
                // R3052（slice29 契约更新）：anchor `<a href>` click → 导航（仅 click 未 preventDefault）。
                // target 非 submit/checkbox/radio/reset 且 anchor_click_target 解析出可导航 URL → handle_navigate。
                // referrer = 当前页；navigation_epoch 递增。javascript:/#/mailto: 等已在 helper 过滤；
                // target=_blank 不再 no-op——新建辅助上下文面嵌入态降级为当前 traversable 导航
                // （FIXME(tab-ipc)：新建 tab IPC 落地后新 tab 意图交宿主。见 anchor_click_target 文档注释）。
                if click_default_allowed {
                    let _ = self.handle_navigate(zero_protocol::message::NavigateParams {
                        url,
                        referrer: self.current_url.clone(),
                        navigation_epoch: self.navigation_epoch.wrapping_add(1),
                    });
                }
            } else if zero_engine::anchor_hash_target(&self.cached_html, &target).is_some() {
                // R3053：anchor `<a href="#sec">` click → location.hash 更新 + hashchange（SPA hash 路由）。
                // anchor_click_target 对 #hash 返 None（同文档锚不导航），故 hash 链接落到此分支。
                // 仅 click 未 preventDefault 时设 hash（spec：preventDefault 阻止 hash 变更）。
                if click_default_allowed {
                    let _ = self.set_hash_on_click_at(&target);
                }
            } else if zero_engine::anchor_javascript_target(&self.cached_html, &target).is_some() {
                // R3057：anchor `<a href="javascript:...">` click → 页面全局执行 JS 体（real browser 语义）。
                // 与 onclick handler 同一 JS 执行通路（CSP `script-src` 统辖内联/eval）。仅 click 未 preventDefault 时执行。
                if click_default_allowed {
                    let _ = self.eval_javascript_on_click_at(&target);
                }
            }
        }
        Ok(())
    }

    fn handle_keyboard_event(&mut self, params: KeyboardEventParams) -> Result<(), String> {
        use zero_protocol::message::KeyboardEventType;
        let event_type = match params.event_type {
            KeyboardEventType::Down => "keydown",
            KeyboardEventType::Up => "keyup",
            KeyboardEventType::Press => "keypress",
        };
        let detail = DomEventDetail {
            key: Some(params.key.clone()),
            code: Some(params.code.clone()),
            ..Default::default()
        };
        let target = self
            .interaction
            .focus_owner()
            .unwrap_or_else(|| self.interaction.pointer_target())
            .to_string();
        let result = self.dispatch_dom_at(Some(target.clone()), 0.0, 0.0, event_type, Some(detail));
        if matches!(params.event_type, KeyboardEventType::Down) && result.default_allowed {
            // UI Events 键序：keydown 未取消且该键产生字符值（`text` 非 None）→ 在字符插入
            // 默认动作（beforeinput/input）之前派发 `keypress`（legacy KeyboardEvent 面）。
            // 无 text（rawKeyDown/修饰键/导航键）不派——keypress 仅属于产生字符值的键；
            // IME 合成期间不派（同插入 guard）。keypress 自身取消不阻断插入（UI Events：
            // 字符插入的取消面在 beforeinput）。
            // https://w3c.github.io/uievents/#events-keyboard-event-order
            // https://w3c.github.io/uievents/#event-type-keypress
            if keypress_synth_enabled() && params.text.is_some() && !self.is_composing_at(&target) {
                let keypress_detail = DomEventDetail {
                    key: Some(params.key.clone()),
                    code: Some(params.code.clone()),
                    ..Default::default()
                };
                let _ = self.dispatch_dom_at(Some(target.clone()), 0.0, 0.0, "keypress", Some(keypress_detail));
            }
            let accel = params.ctrl || params.meta;
            self.apply_keydown_default(&target, &params.key, params.text.as_deref(), params.shift, accel)?;
        }
        Ok(())
    }

    fn handle_scroll_event(&mut self, params: ScrollEventParams) -> Result<(), String> {
        tracing::trace!(
            "滚动事件: delta=({}, {}) cursor=({}, {})",
            params.delta_x,
            params.delta_y,
            params.cursor_x,
            params.cursor_y
        );
        // R3253（UI Events §scroll via user input）：用户滚动（browser IPC ScrollEventParams）注入
        // `__zw_user_scroll(dx,dy)` → 更新 `_winScroll`（window.scrollY 跟踪）+ 派 'scroll' 事件。
        // 视觉滚动由 browser 侧 `TabScrollState` 独立处理；本处只补「页面 JS 可观察」半边（程序化滚动
        // 经 R3051 `_zwFireScroll` 已派发，用户滚动此前被吞）。gate javascript_enabled + best-effort。
        //
        // R3298（S1/S2，元素滚动 RFC）：`params.cursor_x`/`cursor_y`（滚轮视口坐标）现经 browser
        // 多进程链路透传至此。本处记录坐标（S2 链路验证），不改变滚动行为——元素级滚动（命中可滚动
        // 祖先容器 + 容器内偏移 + 派元素 'scroll'）依赖 S3 layout 几何暴露（渲染流域协调点，未实现），
        // 故当前仍走文档级 `__zw_user_scroll` 路径。cursor 默认 0.0（旧发送端）退化为既有行为。
        if self.javascript_enabled {
            let script = zero_engine::script_user_scroll(params.delta_x as f64, params.delta_y as f64);
            // t8：有界（用户滚动路径，无界等待同族）。
            if let Err(e) = zero_page_runtime::JsExecutor::execute_script_priority_bounded(
                &self.js_worker,
                &script,
                zero_page_runtime::USER_ACTION_SCRIPT_TIMEOUT,
            ) {
                tracing::warn!("dispatch user scroll: {e}");
            }
        }
        Ok(())
    }

    fn handle_indexed_db_connection_event(&mut self, params: IndexedDbConnectionEventParams) -> Result<(), String> {
        self.js_worker.dispatch_indexed_db_connection_event(
            params.connection_id,
            params.old_version,
            params.new_version,
        )?;
        self.send_regular(IpcMessageKind::IndexedDbConnectionEventAck(
            IndexedDbConnectionEventAckParams {
                connection_id: params.connection_id,
                request_id: params.request_id,
            },
        ))
    }

    /// SW runtime 托管命令已由 IPC reader 线程直接投递；到达此处即路由配置错误。
    fn handle_service_worker_host_command(&mut self, _params: ServiceWorkerHostCommandParams) -> Result<(), String> {
        tracing::warn!("渲染进程收到未经 reader 路由的 Service Worker 托管命令");
        Ok(())
    }

    fn dispatch_message(&mut self, msg: IpcMessage) -> Result<(), String> {
        match msg.kind {
            // console 输出是 renderer → browser 单向事件，本进程不消费。
            IpcMessageKind::ConsoleLog(_) => Ok(()),
            // ScriptError 仅 renderer → browser 单向（browser 不下发）。
            IpcMessageKind::ScriptError(_) => Ok(()),
            // fetch 观测是 renderer → browser 单向事件，本进程不消费。
            IpcMessageKind::FetchObserved(_) => Ok(()),
            // document.write 落定是 renderer → browser 单向事件，本进程不消费。
            IpcMessageKind::DocumentWriteSettled(_) => Ok(()),
            // 图片像素批是 renderer → browser 单向事件（P100），本进程不消费。
            IpcMessageKind::ImagePayloadBatch { .. } => Ok(()),
            // Compositor patch 三消息是 renderer worker → browser 单向（M3-S1c，
            // browser 转发 compositor），本进程不消费。
            IpcMessageKind::CompositorPatchRegister { .. }
            | IpcMessageKind::CompositorPatchUpdate { .. }
            | IpcMessageKind::CompositorPatchDestroy { .. } => Ok(()),
            IpcMessageKind::Navigate(params) => self.handle_navigate(params),
            IpcMessageKind::LoadHtml(params) => {
                // 可观测性探针：Android 帧陈旧排查（__android_log_write tag ZW-RENDERER）。
                #[cfg(target_os = "android")]
                crate::zw_android_log(&format!(
                    "LoadHtml url={:?} html_len={} epoch={}",
                    params.url,
                    params.html.len(),
                    params.navigation_epoch,
                ));
                self.handle_load_html(params)
            }
            IpcMessageKind::SetViewport(params) => self.handle_set_viewport(params),
            IpcMessageKind::SetColorScheme(params) => self.handle_set_color_scheme(params),
            IpcMessageKind::SetMediaType(params) => self.handle_set_media_type(params),
            IpcMessageKind::SetPrintPageSetup(params) => self.handle_set_print_page_setup(params),
            IpcMessageKind::TabNavigateRequest(_) => {
                // 浏览器→渲染方向不存在本请求（渲染端出站消息回环不入站）。
                Err("TabNavigateRequest is renderer-outbound only".to_string())
            }
            IpcMessageKind::SetJavascriptEnabled(enabled) => {
                self.javascript_enabled = enabled;
                Ok(())
            }
            // CDP addScriptToEvaluateOnNewDocument：整体替换登记列表（浏览器侧每次登记
            // 重发全量）。跨文档持久——不随导航清空（Chromium：注册对新文档持续生效）。
            IpcMessageKind::PreDocumentScripts(params) => {
                self.pre_document_scripts = params.sources;
                Ok(())
            }
            IpcMessageKind::SetFramePublishMode(mode) => {
                self.frame_publish.set_mode(mode);
                // M2-S1b：模式切换同步导出开关（Compositor→Legacy 退出导出域，下帧
                // publish 发空集清理 compositor 残留声明）。
                let active = self.compositor_animations_active();
                if let Some(webview) = self.webview.as_mut() {
                    webview.set_compositor_animations(active);
                }
                Ok(())
            }
            IpcMessageKind::RequestFrame => {
                if self
                    .webview
                    .as_ref()
                    .is_some_and(|webview| webview.last_render().is_some())
                {
                    self.sent_image_keys.clear();
                    self.publish_webview(None, true)?;
                }
                Ok(())
            }
            // M2-S2b：合成动画全部落定唤醒（browser 侧 animations_active 真→假翻转）——
            // 惰性终结复查（时点 b），无新终结幂等空回。
            IpcMessageKind::NotifyAnimationsSettled => {
                self.check_compositor_animation_finishures();
                Ok(())
            }
            // 后台资源生命周期 M3：browser 前后台 tab 差分可见性通知——更新宿主态 +
            // 派 visibilitychange（HTML Page Visibility 宿主驱动面）。
            IpcMessageKind::SetVisibility(params) => self.handle_set_visibility(params.hidden),
            IpcMessageKind::GoBack => self.handle_go_back(),
            IpcMessageKind::GoForward => self.handle_go_forward(),
            IpcMessageKind::StopLoading => {
                tracing::info!("停止加载");
                self.pending_load = None;
                self.inflight_fetches.clear();
                Ok(())
            }
            IpcMessageKind::Reload => {
                let live_url = self
                    .js_worker
                    .execute_script_direct("JSON.stringify({url:String(location.href)})")
                    .ok()
                    .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw.trim()).ok())
                    .and_then(|value| value.get("url").and_then(|url| url.as_str()).map(str::to_string))
                    .filter(|url| !url.is_empty() && !url.starts_with("error://"));
                if let Some(url) = live_url.or_else(|| self.current_url.clone()) {
                    self.handle_navigate(NavigateParams {
                        url,
                        referrer: None,
                        navigation_epoch: self.navigation_epoch.wrapping_add(1),
                    })
                } else {
                    Ok(())
                }
            }
            IpcMessageKind::Heartbeat => self.handle_heartbeat(),
            IpcMessageKind::MouseEvent(params) => {
                self.run_frame_transaction(|runtime| runtime.handle_mouse_event(params))
            }
            IpcMessageKind::KeyboardEvent(params) => {
                self.run_frame_transaction(|runtime| runtime.handle_keyboard_event(params))
            }
            IpcMessageKind::ImeEvent(params) => self.run_frame_transaction(|runtime| runtime.handle_ime_event(params)),
            IpcMessageKind::ScrollEvent(params) => self.handle_scroll_event(params),
            IpcMessageKind::StorageOp(params) => self.handle_storage_op(params),
            IpcMessageKind::ClearHttpCookies => self.handle_clear_http_cookies(),
            IpcMessageKind::IndexedDbConnectionEvent(params) => self.handle_indexed_db_connection_event(params),
            IpcMessageKind::ServiceWorkerHostCommand(params) => self.handle_service_worker_host_command(params),
            IpcMessageKind::HitTestLink(params) => self.handle_hit_test_link(msg.id, params),
            IpcMessageKind::HitTestElement(params) => self.handle_hit_test_element(msg.id, params),
            IpcMessageKind::HitTestImage(params) => self.handle_hit_test_image(msg.id, params),
            IpcMessageKind::DispatchDomEvent(params) => {
                self.run_frame_transaction(|runtime| runtime.handle_dispatch_dom_event(msg.id, params))
            }
            IpcMessageKind::DragInput(params) => {
                self.run_frame_transaction(|runtime| runtime.handle_drag_input(msg.id, params))
            }
            IpcMessageKind::PointerLockInput(params) => {
                self.run_frame_transaction(|runtime| runtime.handle_pointer_lock_input(params))
            }
            IpcMessageKind::AutomationRequest(request) => {
                self.run_frame_transaction(|runtime| runtime.handle_automation_request(msg.id, request))
            }
            IpcMessageKind::ServiceWorkerResponse(_) => {
                tracing::warn!("unmatched Service Worker response reached renderer dispatch");
                Ok(())
            }
            IpcMessageKind::FetchRequest(_)
            | IpcMessageKind::FetchResponse(_)
            | IpcMessageKind::ImageDecodeRequest(_)
            | IpcMessageKind::ImageDecodeResult(_)
            | IpcMessageKind::CompositorFrame { .. }
            | IpcMessageKind::CompositorFrameResult { .. }
            | IpcMessageKind::GetCompositorFrame { .. }
            | IpcMessageKind::ReleaseCompositorSurface { .. }
            | IpcMessageKind::CompositorSetScroll { .. }
            | IpcMessageKind::CompositorRegisterUiSurface(_)
            | IpcMessageKind::CompositorRegisterWindowSurface(_)
            | IpcMessageKind::CompositorUiFrame { .. }
            | IpcMessageKind::GetCompositorUiFrame { .. }
            | IpcMessageKind::GetCompositorPresentFrame { .. }
            | IpcMessageKind::CompositorFrameData { .. }
            | IpcMessageKind::TitleChanged(_)
            | IpcMessageKind::UrlChanged(_)
            | IpcMessageKind::LoadComplete
            | IpcMessageKind::DomContentLoaded { .. }
            | IpcMessageKind::LoadFailed(_)
            | IpcMessageKind::ViewPainted(_)
            | IpcMessageKind::HitTestLinkResult(_)
            | IpcMessageKind::HitTestElementResult(_)
            | IpcMessageKind::HitTestImageResult(_)
            | IpcMessageKind::DispatchDomEventResult(_)
            | IpcMessageKind::DragInputResult(_)
            | IpcMessageKind::PointerLockChanged(_)
            | IpcMessageKind::FocusOwnerChanged(_)
            | IpcMessageKind::AutomationResponse(_)
            | IpcMessageKind::IndexedDbRequest(_)
            | IpcMessageKind::IndexedDbResponse(_)
            | IpcMessageKind::IndexedDbConnectionEventAck(_)
            | IpcMessageKind::ServiceWorkerRequest(_)
            | IpcMessageKind::ServiceWorkerHostEvent(_)
            | IpcMessageKind::NavigationStarted(_)
            | IpcMessageKind::NavigationCommitted(_)
            // T5/P10 页面 history 遍历是 renderer 的发送方向，不接收。
            | IpcMessageKind::HistoryTraverse { .. }
            // 合成器动画声明是 renderer 的发送方向（M2-S1），不接收。
            | IpcMessageKind::CompositorAnimationState(_)
            // 媒体消息族走 webview proxy ↔ media-host 独立 stdio 通道（media-runtime-isolation
            // 方案 C C1），不经 renderer ↔ 主进程 IPC，两侧方向均不接收。
            | IpcMessageKind::MediaRegisterSource(_)
            | IpcMessageKind::MediaDataChunk(_)
            | IpcMessageKind::MediaPlay(_)
            | IpcMessageKind::MediaPause(_)
            | IpcMessageKind::MediaSeek(_)
            | IpcMessageKind::MediaReleaseSource(_)
            | IpcMessageKind::MediaShutdown
            | IpcMessageKind::MediaSetRate(_)
            | IpcMessageKind::MediaSetLoop(_)
            | IpcMessageKind::MediaSetGain(_)
            | IpcMessageKind::MediaReady(_)
            | IpcMessageKind::MediaSourceReady(_)
            | IpcMessageKind::MediaDataAck(_)
            | IpcMessageKind::MediaStateUpdate(_)
            | IpcMessageKind::MediaSeekResult(_)
            | IpcMessageKind::MediaFrame(_)
            | IpcMessageKind::MediaError(_)
            | IpcMessageKind::CrashNotification(_) => {
                tracing::warn!("渲染进程收到非预期消息类型（应从渲染进程发出）");
                Ok(())
            }
            IpcMessageKind::Ok | IpcMessageKind::Error(_) => Ok(()),
        }
    }

    pub(crate) fn run(&mut self) -> Result<(), String> {
        tracing::info!("渲染进程 {} 启动，等待 IPC 消息...", self.renderer_id);
        // bg02-media 基线 v2（media-runtime-isolation）：march 提交门 true→false
        // 边沿检测态（上一拍 any_playing——EOF 停播拍补交一拍 march，见下方门注释）。
        let mut prev_media_playing = false;
        // t-p106 诊断：主循环 tick 间隔仪拍——tick 间 >1s 即主循环被同步段（脚本阶段/
        // dispatch）阻塞的直接证据，与 deferred-reply 补答延迟对轴。
        let mut p106_last_tick: Option<std::time::Instant> = None;
        // T104 G2：主环 idle trim 调度器（活动沿重锚＋静默期周期触发，见下方 tick）。
        let mut idle_trim = crate::mem_reclaim::IdleTrimScheduler::new();
        // T109 G2：V8 压还 idle 沿调度器（idle trim 同构同窗；`ZEROWEB_V8_PRESSURE_RELEASE=1`
        // 开，默认关——关时 tick 恒 false，主行为与基线一致）。
        let mut v8_release_sched = crate::mem_reclaim::V8PressureReleaseScheduler::new();
        // T104 G2 半刀：mallinfo/V8 时序仪拍（原 js worker 线程随 tab 退出致 5s
        // 汇出窗 post-close 结构性饥饿，迁主环；env 门控不变，默认构建零影响）。
        let mut mem_trace = crate::mem_trace::RendererMemTrace::new();
        // T108 三通道仪拍（V8 per-space／malloc_info 分 arena 账／maps 差分；各
        // env 门控默认关——关时 tick 为三次布尔判断，主环行为与基线一致）。
        let mut mem_diag = crate::mem_diag::MemDiagChannels::new();
        loop {
            // T27 返修3（RC2-F1）：等待窗扣压的 POST 导航不再单独 drain——意图按到达
            // 时刻在统一命令队列（[`Self::deferred_inbound`]）中排队，主循环单一 FIFO
            // 回放：轮到即经下方 recv 派发臂执行（返修1/2 收益保持——depth 已归零
            // fetch_post 携 body 提交不落 GET 回落；同窗多意图全数执行；执行时点仍在
            // 前一拍窗口收场 staged load 之后，不被覆盖）。「独立队列 + 门控 drain」
            // 只保证积压先于 POST：POST 先暂存、导航后到时 drain 反超，终态错（case B）。
            if automation::automation_trace_enabled() {
                let now = std::time::Instant::now();
                if let Some(last) = p106_last_tick {
                    let gap = now.duration_since(last);
                    if gap >= std::time::Duration::from_secs(1) {
                        automation::automation_trace_line(&format!(
                            "[areply] t={} r-tickgap gap_ms={}",
                            automation::automation_trace_epoch_ms(),
                            gap.as_millis()
                        ));
                    }
                }
                p106_last_tick = Some(now);
            }
            // T36/H3 仪拍：逐迭代 busy 分段时刻标（门关恒 None，零开销）。
            let nav_t_load = nav_trace_t0();
            if self.pending_load.is_some()
                || self.pending_script_prefetch.is_some()
                || self.pending_dynamic_scripts.is_some()
                || self.image_batch.has_pending()
            {
                self.drain_inflight_fetch_responses();
                if self.pending_load.is_some()
                    && let Err(e) = self.tick_pending_load()
                {
                    if browser_ipc_disconnected(&e) {
                        tracing::info!("Browser IPC disconnected, renderer {} exiting", self.renderer_id);
                        return Ok(());
                    }
                    tracing::error!("页面加载 tick 错误: {e}");
                }
                if self.pending_script_prefetch.is_some()
                    && let Err(e) = self.tick_script_prefetch()
                {
                    if browser_ipc_disconnected(&e) {
                        tracing::info!("Browser IPC disconnected, renderer {} exiting", self.renderer_id);
                        return Ok(());
                    }
                    tracing::error!("脚本预取 tick 错误: {e}");
                }
                // R-baidu8：动态外链脚本宿主取回推进（完成即执行 + 派 load/error）。
                if self.pending_dynamic_scripts.is_some()
                    && let Err(e) = self.tick_dynamic_scripts()
                {
                    if browser_ipc_disconnected(&e) {
                        tracing::info!("Browser IPC disconnected, renderer {} exiting", self.renderer_id);
                        return Ok(());
                    }
                    tracing::error!("动态脚本取回 tick 错误: {e}");
                }
                // K1（T98）：缺图响应非阻塞收取，新收齐未发送过的图片即重发布
                // （渐进 pop-in；已 sent 的到达不触发无谓重发布）。
                if self.image_batch.has_pending()
                    && let Err(e) = self.tick_image_batch()
                {
                    if browser_ipc_disconnected(&e) {
                        tracing::info!("Browser IPC disconnected, renderer {} exiting", self.renderer_id);
                        return Ok(());
                    }
                    tracing::error!("图片批量取回 tick 错误: {e}");
                }
            }

            // R2949 FontFace.load()：drain JS 投递的字体加载请求（任意时刻可来，故每轮检查）。
            // fetch_get 字节 + load_font/register/set_resolver + async_resolver.resolve 解析 Promise。
            let nav_t_font = nav_trace_t0();
            self.tick_font_face_loads();

            // 异步页面脚本（例如 HTML5test 的后台检测）可在初始脚本边界之后改 DOM；每轮
            // 原子取出并提交，避免结果节点滞留在 JS worker。
            let nav_t_mut = nav_trace_t0();
            self.drain_pending_script_mutations()?;

            // R3058 JS 跨文档导航：drain location.href=/assign/replace 投递的导航 URL，handle_navigate（fetch 新文档）。
            // 多次导航取最后一条（real browser 亦取最后发起；前者被后者覆盖）。任意时刻可来，故每轮检查。
            let nav_t_drains = nav_trace_t0();
            self.tick_pending_navigation()?;

            // T5/P10 页面 history 遍历：drain history.back/forward/go 越界移交的 delta →
            // HistoryTraverse IPC 发主进程。任意页面脚本均可产生，故每轮检查（同上）。
            self.tick_pending_history_traverse()?;

            // S11（cdp-protocol value-only console 面）：drain page console 输出（任意脚本
            // 执行均可产生，故每轮检查）→ browser/headless（`Runtime.consoleAPICalled`）。
            self.tick_console_log_drain();
            // R-baidu2/P3：未捕获脚本错误同点 drain（→ `Runtime.exceptionThrown`）。
            self.tick_script_error_drain();
            // S16：document.write 落定信号同点 drain（→ `Page.loadEventFired` 族重发）。
            self.tick_document_write_drain();

            // S14（cdp-protocol network.events）：drain page fetch 观测 → browser/headless
            // （`Network.requestWillBeSent`/`responseReceived`/`loadingFinished`）。
            self.tick_fetch_observed_drain();

            // R3254-M7'：drain 页面 JS focus()/blur() 变更（任意脚本执行均可产生，故每轮检查）。
            self.sync_focus_from_js();
            let nav_t_pump = nav_trace_t0();

            // media-playback D4（获点名 2026-09-05，事件循环节拍——否决独立泵线程）：
            // 播放帧/音频泵挂在 renderer 主循环节拍上（16ms recv 超时即节拍；镜像
            // tab_worker 1ms 泵的 is_any_playing 门控——无播放时零开销）。帧更新则
            // render + publish 上屏（renderer 路径「登记但不推进」现状的消除——
            // 2026-09-02 深结构缺口块的修复面）。
            {
                let any_playing = self
                    .webview
                    .as_ref()
                    .map(|wv| {
                        wv.video_players()
                            .lock()
                            .map(|reg| reg.is_any_playing())
                            .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if any_playing {
                    let now_ms = self.pump_epoch.elapsed().as_millis() as u64;
                    self.pump_clock.store(now_ms, Ordering::Relaxed);
                    let changed = self
                        .webview
                        .as_mut()
                        .map(|wv| {
                            let changed = {
                                // 音频实时节奏解码（NullSink 写入；增益联动）——
                                // 不改变帧内容，不触发重渲染。
                                let players = wv.video_players();
                                let mut reg = players.lock().expect("video registry");
                                let frames = reg.tick_all(now_ms, wv.image_cache());
                                reg.audio_advance_all(now_ms);
                                frames
                            };
                            // Web Audio 图推进（同一节拍；无活跃源时 advance 内部
                            // 快速门零开销——tab_worker 同面）。
                            if let Ok(mut wa) = wv.webaudio().lock() {
                                wa.advance(now_ms);
                            }
                            changed
                        })
                        .unwrap_or(false);
                    if changed && self.webview.as_ref().is_some_and(|wv| wv.last_render().is_some()) {
                        self.try_republish_cached()?;
                    }
                }
                // A2 Fix 2（media-runtime-isolation DESIGN §6.3，spec#time-marches-on）：
                // 生产面 march 接线——shim 侧 march（桥时钟拉取/headless 时钟/played
                // ranges/timeupdate 250ms 节流/cue active/ended 面）此前仅 WPT runner
                // 泵调用（testharness.rs 泵 tick 同形提交），生产 renderer 主循环不调
                // → timeupdate/cue/ended 事件面无驱动。与 rAF 泵同通道同形态（下方
                // 先例）；门控 = any_playing + javascript_enabled，**不加 page_hidden**
                // ——播放推进不随可见性暂停（后台音频继续播是现行为，rAF 可见性门控
                // 语义不适用）。无播放零提交；钩子内 !ms.playing 早退 + timeupdate
                // 250ms 节流成本有界（M1 空 tick p50 431ns 同面）。
                // bg02-media 基线 v2 补边沿拍：any_playing true→false 切换拍（registry
                // 侧全部流末停播）**补交一拍** march——此刻恰是 shim 侧唯一能观察
                // isEnded 的时机（ended 派发/loop 回卷 seek(0)+play）；纯电平门在停播
                // 拍自断供给，paused 卡 false、时钟冻结、loop 属性失效（bg02 腿实测
                // 形态）。此后停播稳态恢复零提交。
                if media_march_submittable(self.javascript_enabled, any_playing, prev_media_playing) {
                    let _ = self.js_worker.submit_script_priority(
                        "if(globalThis._zwMediaTimeMarchesOn)globalThis._zwMediaTimeMarchesOn();",
                    );
                }
                prev_media_playing = any_playing;
            }

            // DC-2/M3（帧驱动 rAF 泵——镜像媒体泵「事件循环节拍，否决独立泵线程」）：
            // rAF 派发原本只挂帧发布末尾（publish_webview_now → tick_observers），纯 rAF
            // 循环不改 DOM 即无失效无发布，回调永久饥饿（M1 实测 30s 仅 2 tick）。shim
            // 在 rAF 注册/取消/tick 末经 `__zw_raf_interest` 回报挂起数（js_worker 无条件
            // 注册回调；OFF 模式 shim 不调用零开销），此处按挂起数门控提交裸
            // `__zw_raf_tick` 脚本（同 tick_observers_with 的派发脚本；不带每拍全量
            // SetDomSnapshot/observer tick——该重形态实测 6.7 cores，纯 rAF 页不可承受）。
            // 回调 mutation 由主循环既有 drain_pending_script_mutations 通道下一拍
            // apply+渲染+发布；回调链停止重注册挂起数归 0 泵自停，静态页零开销。
            // M3 可见性门控：页面隐藏（SetVisibility 后台态）停泵——后台 tab 的 rAF
            // 面本就不应驱动（spec rAF「when rendering opportunities」随可见性暂停）；
            // 恢复可见自动续泵（挂起数仍在）。
            if self.javascript_enabled && !self.page_hidden && self.js_worker.raf_interest() {
                let _ = self.js_worker.submit_script_priority(
                    "if(globalThis.__zw_raf_tick)globalThis.__zw_raf_tick(globalThis.performance?performance.now():0);",
                );
            }

            // t2-pb1 fix#15：补答挂起的自动化 Evaluate（优先队列中脚本完成或被导航
            // 复位清队后）；空表零开销。
            if !self.pending_automation_replies.is_empty()
                && let Err(e) = self.poll_deferred_automation_replies()
            {
                tracing::warn!("deferred automation reply send failed: {e}");
            }

            // T13 R1：延迟回收调度——LoadComplete 主锚 + loading 翻转沿补充（初载相）
            // 重锚 deadline（16ms tick 消费）；到点触发主侧批量回收 + worker 延迟回收。
            // S2/S3 成本移出首载测窗（t13-rework-frozen.md 窗口证据）。
            if self.webview.as_mut().is_some_and(|webview| webview.take_loading_flip()) {
                self.reclaim_sched.arm(std::time::Instant::now());
            }
            if let Some(gens) = self.reclaim_sched.due(std::time::Instant::now()) {
                self.fire_deferred_reclaim(gens);
            }

            // T104 G2：主环 idle trim（T13 调度器 defer＋到期同形态）——busy 待办/
            // 媒体/rAF 即活动沿重锚（防活跃期误 trim），静默超 D 触发 `malloc_trim(0)`
            // 归还滞留 free 页，静默期按 D 周期重触（close 后滞留分批到账）。
            // `ZEROWEB_IDLE_TRIM=0` 关。
            // T109 G2：V8 压还 idle 沿与 idle trim 共用同一 busy 判定与静默窗——
            // 静默超 D 投递 `V8PressureRelease`（isolate 线程全堆 GC）。gate 关闭
            // 调度器恒 false＝无命令投递，主行为与基线逐分支恒等。页面隐藏沿触发
            // 在 `handle_set_visibility`（独立于本块）。
            let idle_busy = self.idle_trim_busy();
            if idle_busy {
                idle_trim.note_activity();
                v8_release_sched.note_activity();
            } else {
                idle_trim.tick();
                if v8_release_sched.tick()
                    && let Err(e) = self
                        .js_worker
                        .submit_v8_pressure_release(crate::js_worker::V8ReleaseSource::IdleEdge)
                {
                    tracing::warn!("v8 pressure release submit failed: {e}");
                }
            }

            // T104 G2 半刀：mallinfo/V8 时序仪拍主环采样（env 门控不变）。
            mem_trace.maybe_flush(&self.js_worker);
            // T108 三通道仪拍采样点（各 env 门控，同上）。
            mem_diag.maybe_tick(&self.js_worker);

            // T36/H3 仪拍：recv 等待（含 16ms 空闲轮询）与派发分段时刻标。
            let nav_t_recv = nav_trace_t0();
            let mut nav_t_disp: Option<std::time::Instant> = None;
            // 焦点重绘待办：先处理已排队的输入消息（mouseup/click 导航可先于重绘），
            // 队列空闲时才做整页 reload（导航重置会清掉待办，避免重绘旧页）。
            let recv_result = if self.pending_focus_repaint {
                match self.recv_next_or_timeout(Duration::ZERO) {
                    Ok(Some(cmd)) => Ok(Some(cmd)),
                    Ok(None) => {
                        self.flush_pending_focus_repaint()?;
                        self.recv_next_or_timeout(LOAD_TICK_INTERVAL)
                    }
                    Err(e) => Err(e),
                }
            } else {
                self.recv_next_or_timeout(LOAD_TICK_INTERVAL)
            };
            // T104 G2：任到消息即活动沿（idle trim 静默重锚；含 inflight 换手臂）。
            if matches!(recv_result, Ok(Some(_))) {
                idle_trim.note_activity();
            }
            match recv_result {
                Ok(Some(DeferredCommand::PostNav(nav))) => {
                    nav_t_disp = nav_trace_t0();
                    // T27 返修3（RC2-F1）：统一队列回放到扣压 POST 意图——按到达序位
                    // 执行（此前返修1/2 为独立队列的主循环顶部 drain）。错误处置沿
                    // drain 语义：断连退出；其余记录不中断、不回错（POST 失败非协议
                    // 错误，宿主侧以导航超时感知）。
                    if let Err(e) = self.execute_deferred_post_nav(nav) {
                        if browser_ipc_disconnected(&e) {
                            tracing::info!("Browser IPC disconnected, renderer {} exiting", self.renderer_id);
                            return Ok(());
                        }
                        tracing::warn!("等待期扣压的 POST 导航执行失败: {e}");
                    }
                }
                Ok(Some(DeferredCommand::Message(msg))) => {
                    if self.inflight_fetches.try_complete(&msg) {
                        self.flush_resource_timings();
                        continue;
                    }
                    nav_t_disp = nav_trace_t0();
                    // T36/H3 仪拍：导航类消息主循环拾取（入泵→派发时刻）+ 统一命令队列
                    // 深度。此刻即 recv 返回点——拾取前的占用面看本迭代及此前迭代的
                    // `navtrace: iter` busy 分段，拾取后的内部段看 `navtrace: nav-internal`。
                    if *NAV_DISPATCH_TRACE {
                        let nav_kind: Option<(&str, &str)> = match &msg.kind {
                            IpcMessageKind::Navigate(p) => Some(("Navigate", p.url.as_str())),
                            IpcMessageKind::TabNavigateRequest(p) => Some(("TabNavigateRequest", p.url.as_str())),
                            IpcMessageKind::LoadHtml(p) => Some(("LoadHtml", p.url.as_deref().unwrap_or(""))),
                            _ => None,
                        };
                        if let Some((kind, url)) = nav_kind {
                            tracing::info!(
                                kind = kind,
                                url = url,
                                depth = self.deferred_inbound.len(),
                                "navtrace: nav-pickup"
                            );
                        }
                    }
                    // t8 诊断基座：分发计时——>200ms 落 kind+耗时（MAINLOOP_TRACE_FILE）。
                    let mainloop_t0 = MAINLOOP_TRACE_FILE.lock().is_ok().then(std::time::Instant::now);
                    let mainloop_kind =
                        mainloop_t0.map(|_| format!("{:?}", msg.kind).chars().take(64).collect::<String>());
                    let dispatch_result = self.dispatch_message(*msg);
                    if let Some(t0) = mainloop_t0 {
                        let elapsed = t0.elapsed();
                        if elapsed > std::time::Duration::from_millis(200)
                            && let Ok(mut guard) = MAINLOOP_TRACE_FILE.lock()
                            && let Some(sink) = guard.as_mut()
                            && let Some(kind) = &mainloop_kind
                        {
                            use std::io::Write as _;
                            let _ = writeln!(sink, "slow dispatch {elapsed:?} {kind}");
                        }
                    }
                    if let Err(e) = dispatch_result {
                        if browser_ipc_disconnected(&e) {
                            tracing::info!("Browser IPC disconnected, renderer {} exiting", self.renderer_id);
                            return Ok(());
                        }
                        tracing::error!("消息处理错误: {e}");
                        if let Err(se) = self.send(IpcMessageKind::Error(e))
                            && browser_ipc_disconnected(&se)
                        {
                            tracing::info!("Browser IPC disconnected, renderer {} exiting", self.renderer_id);
                            return Ok(());
                        }
                    }
                }
                Ok(None) => {}
                Err(e) if browser_ipc_disconnected(&e) => {
                    tracing::info!(
                        "Browser IPC disconnected, renderer {} exiting (err={e})",
                        self.renderer_id
                    );
                    return Ok(());
                }
                Err(e) => return Err(e),
            }
            // T36/H3 仪拍：逐迭代 busy 分段表（门关恒跳过；busy <2ms 不落行防刷屏）。
            // inflight 命中臂的 continue 会跳过本行——该臂仅 µs 级通道换手，负载并入
            // 下一迭代 load 段（iter 行序缺口时以此解释）。
            if *NAV_DISPATCH_TRACE
                && let (Some(t_load), Some(t_font), Some(t_mut), Some(t_drains), Some(t_pump), Some(t_recv)) =
                    (nav_t_load, nav_t_font, nav_t_mut, nav_t_drains, nav_t_pump, nav_t_recv)
            {
                let t_end = std::time::Instant::now();
                let ms = |a: std::time::Instant, b: std::time::Instant| b.duration_since(a).as_secs_f64() * 1000.0;
                let (load, font, mut_seg) = (ms(t_load, t_font), ms(t_font, t_mut), ms(t_mut, t_drains));
                let (drains, pump) = (ms(t_drains, t_pump), ms(t_pump, t_recv));
                let (recv, disp) = match nav_t_disp {
                    Some(t_d) => (ms(t_recv, t_d), ms(t_d, t_end)),
                    None => (ms(t_recv, t_end), 0.0),
                };
                let busy = load + font + mut_seg + drains + pump + disp;
                if busy >= 2.0 {
                    tracing::info!(
                        busy_ms = (busy * 1000.0).round() / 1000.0,
                        load_ms = (load * 1000.0).round() / 1000.0,
                        font_ms = (font * 1000.0).round() / 1000.0,
                        mut_ms = (mut_seg * 1000.0).round() / 1000.0,
                        drains_ms = (drains * 1000.0).round() / 1000.0,
                        pump_ms = (pump * 1000.0).round() / 1000.0,
                        recv_ms = (recv * 1000.0).round() / 1000.0,
                        disp_ms = (disp * 1000.0).round() / 1000.0,
                        depth = self.deferred_inbound.len(),
                        "navtrace: iter"
                    );
                }
            }
        }
    }
}

/// t-p106：regular 消息经发布线程/直写通道落盘——[`RendererRuntime::send_regular_msg`]
/// 与页面脚本阶段中交付闭包共用（闭包只借 `compositor_publish`/`outbound` 字段，
/// 不借整个 `self`：阶段同时借 cached_html/js_worker/webview/inbound_rx/staging 队列，
/// 字段不相交）。
fn send_regular_via(
    compositor_publish: Option<&compositor_publish_thread::CompositorPublishThread>,
    outbound: &mut IpcOutbound,
    msg: IpcMessage,
) -> Result<(), String> {
    if let Some(thread) = compositor_publish
        && thread.enqueue_regular(msg.clone())
    {
        return Ok(());
    }
    outbound.send(msg).map_err(|e| format!("IPC 发送失败: {e}"))
}

/// 经 FrameModel（统一帧契约，T5）打包 IPC PaintSnapshot + 可选 Title。
///
/// R3254-M1：返回「本次**同步写出**的帧携带的图片 key 列表」——调用方据此标记 sent。
/// compositor 异步路径（发布线程写出）不在此返回，由 `drain_sent_image_keys` 回传。
#[allow(clippy::too_many_arguments)]
fn publish_render_with_layout(
    outbound: &mut IpcOutbound,
    compositor_publish: Option<&compositor_publish_thread::CompositorPublishThread>,
    next_msg_id: &mut u64,
    publish_state: &mut FramePublishState,
    frame: &zero_page_runtime::FrameModel,
    device_scale_factor: f32,
    title: Option<String>,
    image_payloads: Vec<zero_protocol::IpcImagePayload>,
    navigation_epoch: u64,
    document_generation: u64,
    font_payloads: Vec<zero_protocol::IpcFontPayload>,
) -> Result<Vec<u64>, String> {
    // P100：帧内图片总量超过单批上限时拆为 `ImagePayloadBatch` regular 消息
    // （FIFO、不被 latest-wins 替换）先于帧发送，帧本体置空——否则超大全页
    // 图片帧被 transport 64MiB 帧上限整体拒绝且 key 永不标记 sent，每次 publish
    // 全量重试、图片永久缺失。批写出成功的 key 同样走 sent 标记（R3254-M1）。
    //
    // compositor 发布模式即使未超上限也拆批：帧走 latest-wins，首帧刚带上
    // canvas/iframe 位图时，紧随其后的无载荷帧会把首帧换掉。像素若只在帧内，
    // sent_keys 已标记，合成器缓存永远缺图，iframe 内容盒保持空白。
    let total_image_bytes = image_payloads.iter().map(|p| p.rgba.len()).sum::<usize>();
    let compositor_fifo_batch = publish_state.mode == FramePublishMode::Compositor && !image_payloads.is_empty();
    let (image_batches, frame_image_payloads) =
        if compositor_fifo_batch || total_image_bytes > zero_protocol::MAX_PAINT_IMAGE_BATCH_BYTES {
            let (batches, _skipped) =
                paint_export::split_image_payload_batches(image_payloads, zero_protocol::MAX_PAINT_IMAGE_BATCH_BYTES);
            (batches, Vec::new())
        } else {
            (Vec::new(), image_payloads)
        };
    // R3254-M1：同步写出成功后才标记这些 key（sent 标记 = 实际在线上）。
    // 按帧实际携带的 payload 取 key：拆批时帧载荷为空，批 key 由各批发送路径补齐。
    let sync_sent_keys = frame_image_payloads
        .iter()
        .map(|payload| payload.image_key)
        .collect::<Vec<u64>>();
    let mut paint = paint_export::paint_snapshot_from_primitives(
        frame.viewport.0,
        frame.viewport.1,
        device_scale_factor,
        frame.document_height,
        &frame.primitives,
        &frame.dirty_rects,
        frame_image_payloads,
        frame.hit_test.clone(),
        navigation_epoch,
        document_generation,
        // M2-S1b：paint 动画作用域随帧发布（flag 关恒空）。
        &frame.animation_scopes,
    );
    paint.font_payloads = font_payloads;
    let frame_id = publish_state.next_frame_id;
    publish_state.next_frame_id += 1;
    // 取证探针：Android 帧陈旧排查（__android_log_write tag ZW-RENDERER）。
    #[cfg(target_os = "android")]
    crate::zw_android_log(&format!(
        "frame published surface={} epoch={} frame={frame_id}",
        publish_state.surface_id, paint.navigation_epoch,
    ));
    if *FRAME_PUBLISH_TRACE {
        let mode = match publish_state.mode {
            FramePublishMode::Legacy => "legacy",
            FramePublishMode::Compositor => "compositor",
        };
        tracing::info!(
            "FRAME_PUBLISH_TRACE frame_id={frame_id} surface={} epoch={} elapsed_ms={} mode={mode}",
            publish_state.surface_id,
            paint.navigation_epoch,
            (Instant::now() - *FRAME_PUBLISH_T0).as_millis()
        );
    }
    if let Ok(mut guard) = FRAME_PUBLISH_SINK.lock()
        && let Some(f) = guard.as_mut()
    {
        use std::io::Write as _;
        let mode = match publish_state.mode {
            FramePublishMode::Legacy => "legacy",
            FramePublishMode::Compositor => "compositor",
        };
        let _ = writeln!(
            f,
            "[frame-publish] frame_id={frame_id} surface={} epoch={} elapsed_ms={} mode={mode}",
            publish_state.surface_id,
            paint.navigation_epoch,
            (Instant::now() - *FRAME_PUBLISH_T0).as_millis()
        );
    }
    if std::env::var("ZERO_BROWSER_PRODUCT_SMOKE").as_deref() == Ok("1") {
        let (mode, event) = match publish_state.mode {
            FramePublishMode::Legacy => ("legacy", "ViewPainted"),
            FramePublishMode::Compositor => ("compositor", "CompositorFrame"),
        };
        tracing::info!(
            "SMOKE_EVENT component=zero-renderer event=frame_published mode={mode} kind={event} surface={} epoch={} frame={frame_id}",
            publish_state.surface_id,
            paint.navigation_epoch
        );
    }
    let msg = IpcMessage {
        id: {
            let id = *next_msg_id;
            *next_msg_id += 1;
            id
        },
        kind: match publish_state.mode {
            FramePublishMode::Legacy => IpcMessageKind::ViewPainted(Box::new(paint)),
            FramePublishMode::Compositor => IpcMessageKind::CompositorFrame {
                surface_id: publish_state.surface_id,
                navigation_epoch: paint.navigation_epoch,
                frame_id,
                paint: Box::new(paint),
            },
        },
    };
    // P100：批消息先于帧上线（regular FIFO 保序）。异步入队逐条尝试，任一失败
    // （发布线程死亡/关闭）即对剩余批回退同步直发——已入队但未写出的批随死信箱
    // 丢失，其 key 不标记 sent，下帧 publish 幂等重发（browser 侧缓存按 key 注入）。
    let mut batch_msgs: std::collections::VecDeque<IpcMessage> = image_batches
        .into_iter()
        .map(|payloads| {
            let id = *next_msg_id;
            *next_msg_id += 1;
            IpcMessage {
                id,
                kind: IpcMessageKind::ImagePayloadBatch {
                    // compositor 发布模式下批与帧同 surface：浏览器收到批后按
                    // surface_id 中继给 compositor 进程，帧到达时按 epoch 注入。
                    surface_id: (publish_state.mode == FramePublishMode::Compositor)
                        .then_some(publish_state.surface_id),
                    navigation_epoch,
                    payloads,
                },
            }
        })
        .collect();
    let mut sync_batch_keys: Vec<u64> = Vec::new();
    if !batch_msgs.is_empty() {
        let mut async_enqueued = false;
        if let Some(thread) = compositor_publish
            && publish_state.mode == FramePublishMode::Compositor
        {
            async_enqueued = true;
            while let Some(front) = batch_msgs.front() {
                if !thread.enqueue_regular(front.clone()) {
                    async_enqueued = false;
                    break;
                }
                batch_msgs.pop_front();
            }
        }
        if !async_enqueued {
            for msg in batch_msgs {
                let IpcMessageKind::ImagePayloadBatch { payloads, .. } = &msg.kind else {
                    continue;
                };
                let keys = payloads.iter().map(|p| p.image_key).collect::<Vec<u64>>();
                outbound.send(msg).map_err(|e| format!("IPC 发送失败: {e}"))?;
                sync_batch_keys.extend(keys);
            }
        }
    }
    let compositor_async_sent = publish_state.mode == FramePublishMode::Compositor
        && compositor_publish.is_some_and(|thread| thread.try_enqueue(msg.clone()));
    if !compositor_async_sent {
        // R3254-M1：同步写出成功后才标记该帧图片 key（sent 标记 = 实际在线上）。
        outbound.send(msg).map_err(|e| format!("IPC 发送失败: {e}"))?;
        let mut sent_now = sync_batch_keys;
        sent_now.extend(sync_sent_keys);
        if let Some(title) = title {
            let msg = IpcMessage {
                id: {
                    let id = *next_msg_id;
                    *next_msg_id += 1;
                    id
                },
                kind: IpcMessageKind::TitleChanged(title),
            };
            outbound.send(msg).map_err(|e| format!("IPC 发送失败: {e}"))?;
        }
        return Ok(sent_now);
    }
    // R3254-L1：Title 与帧共享发布线程 FIFO（保序），不再主线程直发。
    if let Some(title) = title {
        let msg = IpcMessage {
            id: {
                let id = *next_msg_id;
                *next_msg_id += 1;
                id
            },
            kind: IpcMessageKind::TitleChanged(title),
        };
        if let Some(thread) = compositor_publish
            && !thread.enqueue_regular(msg.clone())
        {
            outbound.send(msg).map_err(|e| format!("IPC 发送失败: {e}"))?;
        }
    }
    // P100：批经同步直发（异步入队部分失败回退）而帧走异步时，已写出的批 key
    // 同样标记 sent（R3254-M1：实际写出即标记）；纯异步路径此集合为空。
    Ok(sync_batch_keys)
}

fn ipc_fetch_error(status_code: u16, body: &[u8]) -> String {
    if status_code == 0 {
        let msg = String::from_utf8_lossy(body).trim().to_string();
        if msg.is_empty() {
            "网络请求失败（浏览器未能完成 HTTP 抓取）".to_string()
        } else {
            msg
        }
    } else {
        format!("HTTP {status_code}")
    }
}

/// fetch 等待期单次 `recv_timeout` 切片：到期复核总上限。点击/输入类消息由通道
/// 唤醒即刻让位，切片本身只约束空通道时的复核节奏。
const IPC_FETCH_WAIT_SLICE: Duration = Duration::from_millis(250);

/// 单次 fetch 等待总上限。browser 侧每臂 ~30s 超时（fetch_proxy），2 倍余量封顶
/// 渲染主循环被单条 fetch 冻结的时长——T27-P35 定谳：此处原为无界 `recv()`，是
/// 点击链路上唯一无界低 CPU 等待点（实测 12s POST 臂扣压点击 8.1s、20s 字体串行窗
/// 冻结期间输入全部滞留，30s×N ≈ 分钟级）。超限按 fetch 失败收场（字体 Promise
/// reject / 错误页），主循环不再无限冻结。
const IPC_FETCH_WAIT_MAX: Duration = Duration::from_secs(60);

/// 经浏览器 IPC 代理 fetch 的等待期可恢复状态：目标 request_id + 已扣压的非目标
/// 消息 + 总上限时点。点击/输入类消息让位派发后携本状态续等同一 `FetchResponse`
///（请求已发出，续等不重发——POST 重发会二次提交表单）。
struct IpcFetchWait {
    request_id: u64,
    skipped: VecDeque<DeferredCommand>,
    deadline: Instant,
}

/// 等待窗扣压的 POST 导航意图（`Navigate` IPC 消息固定走 GET，无法承载 method+body，
/// 故以专用结构暂存）。T27 返修（DF1-F1）引入；返修2（DF2-F3）队列化防覆盖；返修3
/// （RC2-F1）并入统一命令队列 [`DeferredCommand`]，按到达序位在主循环回放执行。
pub(crate) struct DeferredPostNav {
    params: NavigateParams,
    method: String,
    body: Option<String>,
}

/// 统一命令队列元素（T27 返修3 RC2-F1）：浏览器侧消息回放或等待窗扣压的 POST 导航
/// 意图。两者同队按到达序 FIFO 回放，保证任意交错下终态=最后到达的导航意图。
pub(crate) enum DeferredCommand {
    /// 装箱压变体尺寸（IpcMessage ≈368B，PostNav 臂仅 104B；同 IpcFetchStep::Yield 先例）。
    Message(Box<IpcMessage>),
    PostNav(DeferredPostNav),
}

/// [`ipc_fetch_wait_step`] 的单步结果。
enum IpcFetchStep {
    /// 等到目标 `FetchResponse`（非 2xx 已转 Err）或等待超过总上限（Err）。
    Done(Result<(Vec<u8>, Option<String>), String>),
    /// 点击/输入类消息到达（优先通道）：fetch 让位，调用方派发后携原状态续等。
    /// 装箱压变体尺寸（IpcMessage ≈368B，Done 臂仅 48B）。
    Yield(Box<IpcMessage>),
}

/// 等待循环单步：先耗尽 `deferred`，再有界等待入站通道，直到 [`IpcFetchStep`] 就绪。
/// 目标 `FetchResponse` 与心跳在本步内消费；点击/输入类即时让位；其余非目标消息与
/// 被扫到的扣压 POST 意图（窗内输入派发暂存、下一步被扫出）扣入 `wait.skipped`
///（由调用方收尾按到达序回填 `deferred` 队首——若直接放回 `deferred`，下一轮会立刻
/// pop 出同一条消息并再次放回，永远无法等待目标 FetchResponse，导致单核自旋）。
fn ipc_fetch_wait_step(
    outbound: &mut IpcOutbound,
    inbound_rx: &Receiver<IpcMessage>,
    deferred: &mut VecDeque<DeferredCommand>,
    wait: &mut IpcFetchWait,
) -> Result<IpcFetchStep, String> {
    loop {
        // T27 返修（DF1-F4）：总上限在任意消息流下复核——此前仅在 250ms 空闲切片
        // 超时臂检查，非让位消息以 <250ms 间隔持续到达（或滞留 deferred 待搬运）
        // 期间永不触发，「总上限」实为静默时长上限。
        if Instant::now() >= wait.deadline {
            return Ok(IpcFetchStep::Done(Err(format!(
                "fetch 等待超过 {IPC_FETCH_WAIT_MAX:?} 上限（rid={}）",
                wait.request_id
            ))));
        }
        let msg = if let Some(cmd) = deferred.pop_front() {
            match cmd {
                DeferredCommand::Message(m) => *m,
                // 扣压 POST 意图不能在等待窗内执行（depth>0，执行即再暂存自旋）：
                // 与非目标消息同入 skipped，收尾按到达序回填，主循环统一回放执行。
                DeferredCommand::PostNav(_) => {
                    wait.skipped.push_back(cmd);
                    continue;
                }
            }
        } else {
            match inbound_rx.recv_timeout(IPC_FETCH_WAIT_SLICE) {
                Ok(msg) => msg,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Err("IPC 接收失败".into()),
            }
        };
        match msg.kind {
            IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: rid,
                status_code,
                body,
                headers: response_headers,
            }) if rid == wait.request_id => {
                if !(200..300).contains(&status_code) {
                    return Ok(IpcFetchStep::Done(Err(ipc_fetch_error(status_code, &body))));
                }
                let final_url = response_headers
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case("x-zero-final-url"))
                    .map(|(_, value)| value.clone());
                return Ok(IpcFetchStep::Done(Ok((body, final_url))));
            }
            IpcMessageKind::Heartbeat => {
                let reply = IpcMessage {
                    id: msg.id,
                    kind: IpcMessageKind::Heartbeat,
                };
                outbound.send(reply).map_err(|e| format!("IPC 发送失败: {e}"))?;
            }
            // T27-P35 优先通道（t2-pb1 fix#14 Navigate 抢占的输入版）：点击/输入类
            // IPC 在 fetch 等待期即时让位主循环派发，不再扣压到 fetch 链走完——否则
            // 点击反馈冻结整条 fetch 链（症状：点击后数分钟无反应且低 CPU）。
            IpcMessageKind::DispatchDomEvent(_)
            | IpcMessageKind::KeyboardEvent(_)
            | IpcMessageKind::MouseEvent(_)
            | IpcMessageKind::ImeEvent(_) => return Ok(IpcFetchStep::Yield(Box::new(msg))),
            other => {
                wait.skipped.push_back(DeferredCommand::Message(Box::new(IpcMessage {
                    id: msg.id,
                    kind: other,
                })));
            }
        }
    }
}

fn ipc_scheme_to_engine(scheme: IpcColorScheme) -> PrefersColorSchemeValue {
    match scheme {
        IpcColorScheme::Light => PrefersColorSchemeValue::Light,
        IpcColorScheme::Dark => PrefersColorSchemeValue::Dark,
    }
}

/// IPC 媒体类型 → engine MediaType（DC-12 @media print；R1993）。
fn ipc_media_to_engine(media: IpcMediaType) -> MediaType {
    match media {
        IpcMediaType::Screen => MediaType::Screen,
        IpcMediaType::Print => MediaType::Print,
    }
}

/// IPC 打印方向 → engine PrintOrientation（T61 打印预览）。
fn ipc_print_orientation_to_engine(orientation: IpcPrintOrientation) -> zero_engine::PrintOrientation {
    match orientation {
        IpcPrintOrientation::Portrait => zero_engine::PrintOrientation::Portrait,
        IpcPrintOrientation::Landscape => zero_engine::PrintOrientation::Landscape,
    }
}

fn load_system_fonts() -> (FontLoader, Option<u32>, HashMap<String, u32>) {
    let platform = zero_render_foundation::font::system::load_platform_fonts();
    let resolver = platform.loader.build_font_resolver();
    (platform.loader, platform.primary_id, resolver)
}

/// Parses the desktop renderer process role and instance identifier.
pub fn parse_renderer_launch() -> (ProcessRole, u64) {
    let mut role = ProcessRole::Renderer;
    let mut instance_id = 0u64;
    for arg in std::env::args() {
        if let Some(value) = arg.strip_prefix("--type=") {
            role = match value {
                "renderer" => ProcessRole::Renderer,
                "browser" => ProcessRole::Browser,
                "network" => ProcessRole::Network,
                other => {
                    tracing::error!("未知子进程类型: {other}");
                    std::process::exit(2);
                }
            };
        }
        if let Some(id_str) = arg.strip_prefix("--instance-id=")
            && let Ok(id) = id_str.parse::<u64>()
        {
            instance_id = id;
        }
        // 兼容旧参数
        if let Some(id_str) = arg.strip_prefix("--renderer-id=")
            && let Ok(id) = id_str.parse::<u64>()
        {
            instance_id = id;
        }
    }
    (role, instance_id)
}

// use std::thread::{self, ...}：`self` 仅本函数使用，门卫随函数走——否则 macOS
//（本函数被剔除）上 import 变 unused，CI -D warnings 挂（2026-08-18 实修）
#[cfg(not(target_os = "macos"))]
use std::thread;

#[cfg(not(target_os = "macos"))]
fn run_on_renderer_stack<T: Send + 'static>(
    renderer_id: u64,
    task: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    thread::Builder::new()
        .name(format!("renderer-runtime-{renderer_id}"))
        .stack_size(RENDERER_RUNTIME_STACK_SIZE)
        .spawn(task)
        .map_err(|error| format!("无法启动 renderer 运行线程: {error}"))?
        .join()
        .map_err(|_| "renderer 运行线程异常终止".to_string())
}

#[cfg(not(target_os = "macos"))]
fn run_renderer_runtime(renderer_id: u64) -> Result<(), String> {
    run_on_renderer_stack(renderer_id, move || RendererRuntime::new(renderer_id).run())?
}

/// Runs the renderer role with the desktop stdio bootstrap.
pub fn run_desktop_role(renderer_id: u64) -> Result<(), String> {
    // ④ renderer fail 语义（fail-closed）：沙箱安装失败即拒绝运行，浏览器侧呈现
    // 为 renderer 启动失败；操作员出口 ZW_RENDERER_SANDBOX/_SECCOMP/_LANDLOCK。
    sandbox::apply_early_if_enabled()?;
    #[cfg(feature = "alloc-trace")]
    crate::alloc_trace::start_dump_thread_after_sandbox();

    #[cfg(target_os = "macos")]
    let result = if crate::macos_app::is_bundled_app_executable() {
        crate::macos_app::run_renderer(renderer_id)
    } else {
        RendererRuntime::new(renderer_id).run()
    };
    #[cfg(not(target_os = "macos"))]
    let result = run_renderer_runtime(renderer_id);
    result
}

/// Runs the renderer role against an Android-owned full-duplex socket FD.
///
/// Kotlin transfers ownership with `ParcelFileDescriptor.detachFd()`. The
/// reader thread and the shared outbound writer then use the same runtime,
/// message router and page pipeline as desktop stdio.
#[cfg(target_os = "android")]
pub fn run_android_role(
    renderer_id: u64,
    fd: std::os::unix::io::RawFd,
    javascript_enabled: bool,
) -> Result<(), String> {
    use std::os::unix::io::FromRawFd;

    if fd < 0 {
        return Err("Android renderer socket FD must be non-negative".to_string());
    }

    // Android renderer V8 heap 上限（内存防护）：复杂页 old space 到限触发全面
    // GC 而非 RSS 无限膨胀——多 renderer 并存的多标签内存治理（Chrome Android
    // 同款 per-renderer 上限防护，2026-12-27）。ZW_V8_FLAGS 经
    // ensure_v8_initialized 的 env 直透臂注入（进程早期、线程 spawn 前设置）。
    // SAFETY: 进程早期单线程调用，此后无并发 env 读取。
    #[allow(unsafe_code)]
    unsafe {
        std::env::set_var("ZW_V8_FLAGS", "--max-old-space-size=256");
    }

    run_on_renderer_stack(renderer_id, move || {
        // SAFETY: ownership was transferred by ParcelFileDescriptor.detachFd().
        let reader = unsafe { std::os::unix::net::UnixStream::from_raw_fd(fd) };
        let writer = reader
            .try_clone()
            .map_err(|error| format!("duplicate Android renderer socket failed: {error}"))?;
        let (inbound_rx, inbound_thread) = ipc_indexed_db::spawn_ipc_inbound(reader);
        let mut runtime =
            RendererRuntime::with_io(renderer_id, FramePublishMode::Compositor, Box::new(writer), inbound_rx);
        // Android 设置页 JS 开关：renderer 启动参数注入（变更经 renderer 重启生效）
        runtime.javascript_enabled = javascript_enabled;
        runtime.inbound_threads.push(inbound_thread);
        runtime.run()
    })?
}

#[cfg(test)]
#[path = "activation_tests.rs"]
mod activation_tests;
#[cfg(test)]
#[path = "animation_export_tests.rs"]
mod animation_export_tests;
#[cfg(test)]
#[path = "compositor_publish_tests.rs"]
mod compositor_publish_tests;
#[cfg(test)]
#[path = "cookie_clear_tests.rs"]
mod cookie_clear_tests;
#[cfg(test)]
#[path = "fetch_cancel_on_reset_tests.rs"]
mod fetch_cancel_on_reset_tests;
#[cfg(test)]
#[path = "keyboard_input_tests.rs"]
mod keyboard_input_tests;
#[cfg(test)]
#[path = "media_march_tests.rs"]
mod media_march_tests;
#[cfg(test)]
#[path = "navigation_preemption_tests.rs"]
mod navigation_preemption_tests;
#[cfg(test)]
#[path = "predoc_script_tests.rs"]
mod predoc_script_tests;
#[cfg(test)]
#[path = "t27_history_pins.rs"]
mod t27_history_pins;
#[cfg(test)]
#[path = "tick_per_task_tests.rs"]
mod tick_per_task_tests;
#[cfg(test)]
#[path = "visibility_tests.rs"]
mod visibility_tests;

#[cfg(test)]
mod runtime_smoke {
    use super::*;
    use std::io::Write;

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn renderer_runtime_stack_handles_deep_render_call_chain() {
        fn consume_stack(depth: usize) -> usize {
            let frame = [0u8; 1024];
            if depth == 0 {
                std::hint::black_box(frame[0] as usize)
            } else {
                std::hint::black_box(frame[0] as usize) + consume_stack(depth - 1)
            }
        }

        let result = run_on_renderer_stack(0, || consume_stack(4_096));
        assert_eq!(result.expect("renderer stack thread"), 0);
    }

    #[test]
    fn read_input_value_for_change_textarea_uses_content() {
        // R2703：change-on-blur 值比对——textarea 取文本内容（非 value 属性，R2702 value↔内容），
        // input 取 value 属性。修复前 host 读 value 属性，textarea 无 value 属性 → 获焦基线/当前值
        // 均 '' → textarea change-on-blur 永不触发。
        let ta = "<html><body><textarea id=\"t\">hello</textarea></body></html>";
        assert_eq!(
            read_input_value_for_change(ta, "#t"),
            "hello",
            "textarea value 取文本内容"
        );
        let inp = "<html><body><input id=\"i\" value=\"world\"></body></html>";
        assert_eq!(
            read_input_value_for_change(inp, "#i"),
            "world",
            "input value 取 value 属性"
        );
        // textarea 带 value 属性（非标准但存在）仍取内容（spec：textarea value 是内容）。
        let ta2 = "<html><body><textarea id=\"t\" value=\"ignored\">real</textarea></body></html>";
        assert_eq!(
            read_input_value_for_change(ta2, "#t"),
            "real",
            "textarea 忽略 value 属性取内容"
        );
    }

    /// 测试驱动：单步 [`ipc_fetch_wait_step`]，Done 取结果；出现让位即失败
    ///（让位续等由 t27p35 让位钉单独验证）。
    fn step_until_done(
        outbound: &mut IpcOutbound,
        rx: &Receiver<IpcMessage>,
        deferred: &mut VecDeque<DeferredCommand>,
        wait: &mut IpcFetchWait,
    ) -> Result<(Vec<u8>, Option<String>), String> {
        match ipc_fetch_wait_step(outbound, rx, deferred, wait)? {
            IpcFetchStep::Done(result) => result,
            IpcFetchStep::Yield(msg) => panic!("非预期让位: {:?}", msg.kind),
        }
    }

    #[test]
    fn ipc_fetch_get_skips_deferred_messages_without_spinning() {
        let mut outbound = PipeTransport::new(std::io::empty(), Box::new(std::io::sink()) as Box<dyn Write + Send>);
        let (tx, rx) = mpsc::channel();
        let mut deferred = VecDeque::from([DeferredCommand::Message(Box::new(IpcMessage {
            id: 11,
            kind: IpcMessageKind::SetViewport(SetViewportParams {
                width: 1024,
                height: 768,
                device_scale_factor: 1.0,
            }),
        }))]);
        tx.send(IpcMessage {
            id: 12,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 7,
                status_code: 200,
                headers: Vec::new(),
                body: b"image".to_vec(),
            }),
        })
        .unwrap();
        let mut wait = IpcFetchWait {
            request_id: 7,
            skipped: VecDeque::new(),
            deadline: Instant::now() + IPC_FETCH_WAIT_MAX,
        };

        let (body, _) = step_until_done(&mut outbound, &rx, &mut deferred, &mut wait).expect("target fetch response");

        assert_eq!(body, b"image");
        // 扣压在 wait.skipped，由调用方（ipc_fetch_via_browser）收尾按到达序回填队首。
        assert!(deferred.is_empty());
        deferred.append(&mut wait.skipped);
        assert!(matches!(
            deferred.pop_front(),
            Some(DeferredCommand::Message(m)) if matches!(m.kind, IpcMessageKind::SetViewport(
                SetViewportParams { width: 1024, height: 768, device_scale_factor: 1.0 }
            ))
        ));
        assert!(deferred.is_empty());
    }

    /// bing-t3（C1）：POST→30x 重定向后，等待循环须捕获 fetch_proxy 附加的
    /// `X-Zero-Final-URL` 响应头（navigate_with POST 分支以此作为文档 URL；
    /// 修复前该头被整体丢弃，文档 URL 停在请求 URL）。
    #[test]
    fn ipc_fetch_post_final_url_captured_on_redirect() {
        let mut outbound = PipeTransport::new(std::io::empty(), Box::new(std::io::sink()) as Box<dyn Write + Send>);
        let (tx, rx) = mpsc::channel();
        let mut deferred = VecDeque::new();
        tx.send(IpcMessage {
            id: 4,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 3,
                status_code: 200,
                headers: vec![
                    ("Content-Type".to_string(), "text/html".to_string()),
                    (
                        "X-Zero-Final-URL".to_string(),
                        "https://example.test/session/after-redirect".to_string(),
                    ),
                ],
                body: b"<html>redirected</html>".to_vec(),
            }),
        })
        .unwrap();
        let mut wait = IpcFetchWait {
            request_id: 3,
            skipped: VecDeque::new(),
            deadline: Instant::now() + IPC_FETCH_WAIT_MAX,
        };

        let (body, final_url) =
            step_until_done(&mut outbound, &rx, &mut deferred, &mut wait).expect("target fetch response");

        assert_eq!(body, b"<html>redirected</html>");
        assert_eq!(
            final_url.as_deref(),
            Some("https://example.test/session/after-redirect"),
            "C1：POST→30x 重定向后的最终 URL 须经 X-Zero-Final-URL 捕获"
        );
    }

    /// 无重定向（响应无 X-Zero-Final-URL 头）时 final_url 为 None——navigate_with
    /// 据此保持请求 URL 不变。
    #[test]
    fn ipc_fetch_post_final_url_none_without_redirect() {
        let mut outbound = PipeTransport::new(std::io::empty(), Box::new(std::io::sink()) as Box<dyn Write + Send>);
        let (tx, rx) = mpsc::channel();
        let mut deferred = VecDeque::new();
        tx.send(IpcMessage {
            id: 6,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 5,
                status_code: 200,
                headers: Vec::new(),
                body: b"ok".to_vec(),
            }),
        })
        .unwrap();
        let mut wait = IpcFetchWait {
            request_id: 5,
            skipped: VecDeque::new(),
            deadline: Instant::now() + IPC_FETCH_WAIT_MAX,
        };

        let (_, final_url) =
            step_until_done(&mut outbound, &rx, &mut deferred, &mut wait).expect("target fetch response");

        assert_eq!(final_url, None);
    }

    /// T27-P35 优先通道钉：fetch 等待期到达的鼠标/键盘类消息即时让位（Yield），
    /// 而非扣压到 fetch 完成才放行——修复前无界 `recv()` 把点击扣进 skipped，
    /// 12s POST 臂实测扣压 8.1s、20s 字体串行窗输入全部滞留。续等不重发请求
    ///（request_id 不变），目标响应仍可到达。
    #[test]
    fn t27p35_input_yields_during_fetch_wait() {
        use zero_protocol::message::MouseEventType;

        let mut outbound = PipeTransport::new(std::io::empty(), Box::new(std::io::sink()) as Box<dyn Write + Send>);
        let (tx, rx) = mpsc::channel();
        let mut deferred = VecDeque::new();
        // 先一条点击（须让位），再一条目标响应（续等后 Done）。
        tx.send(IpcMessage {
            id: 21,
            kind: IpcMessageKind::MouseEvent(MouseEventParams {
                x: 100.0,
                y: 30.0,
                button: 0,
                event_type: MouseEventType::Down,
            }),
        })
        .unwrap();
        tx.send(IpcMessage {
            id: 22,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: 9,
                status_code: 200,
                headers: Vec::new(),
                body: b"late".to_vec(),
            }),
        })
        .unwrap();
        let mut wait = IpcFetchWait {
            request_id: 9,
            skipped: VecDeque::new(),
            deadline: Instant::now() + IPC_FETCH_WAIT_MAX,
        };

        let yielded = ipc_fetch_wait_step(&mut outbound, &rx, &mut deferred, &mut wait).expect("step ok");
        let IpcFetchStep::Yield(click) = yielded else {
            panic!("点击应即时让位而非扣压");
        };
        assert!(matches!(click.kind, IpcMessageKind::MouseEvent(_)), "让位的是点击本身");
        assert!(wait.skipped.is_empty(), "点击不进 skipped");

        let (body, _) = step_until_done(&mut outbound, &rx, &mut deferred, &mut wait).expect("续等拿到目标响应");
        assert_eq!(body, b"late", "让位派发后续等拿到同一 request_id 的响应");
    }

    /// T27-P35 有界等待钉：通道既无目标响应也无让位消息时，等待在总上限收场
    ///（Err），渲染主循环不再无限冻结（deadline 已过 + 首个 250ms 切片超时即触发）。
    #[test]
    fn t27p35_fetch_wait_deadline_bounds_idle_channel() {
        let mut outbound = PipeTransport::new(std::io::empty(), Box::new(std::io::sink()) as Box<dyn Write + Send>);
        let (_tx, rx) = mpsc::channel::<IpcMessage>();
        let mut deferred = VecDeque::new();
        let mut wait = IpcFetchWait {
            request_id: 1,
            skipped: VecDeque::new(),
            deadline: Instant::now(),
        };

        let started = Instant::now();
        let result = step_until_done(&mut outbound, &rx, &mut deferred, &mut wait);
        let elapsed = started.elapsed();

        assert!(result.is_err(), "空通道超总上限须 Err 收场");
        assert!(
            elapsed < IPC_FETCH_WAIT_SLICE * 2,
            "deadline 已过时首个切片超时即收场，实测 {elapsed:?}"
        );
    }

    /// T27 返修钉（DF1-F4）：总上限在任意消息流下生效——非让位消息滞留 deferred
    /// （模拟消息风暴期间的持续供给）时，deadline 到点须立即 Err 收场，不得先逐条
    /// 搬运滞留消息、再等一个空闲切片超时。修复前 deadline 仅在 250ms 切片超时臂
    /// 复核：本钉断言「零搬运、零切片等待」在修前翻红（skipped 被填入 3 条滞留
    /// 消息且耗时 ≥1 个切片）。
    #[test]
    fn t27p35_fetch_wait_deadline_holds_under_pending_traffic() {
        let mut outbound = PipeTransport::new(std::io::empty(), Box::new(std::io::sink()) as Box<dyn Write + Send>);
        let (_tx, rx) = mpsc::channel::<IpcMessage>();
        let foreign = |id: u64, rid: u64| IpcMessage {
            id,
            kind: IpcMessageKind::FetchResponse(FetchResponseParams {
                request_id: rid,
                status_code: 200,
                headers: Vec::new(),
                body: b"foreign".to_vec(),
            }),
        };
        let mut deferred = VecDeque::from([
            DeferredCommand::Message(Box::new(foreign(1, 999))),
            DeferredCommand::Message(Box::new(foreign(2, 998))),
            DeferredCommand::Message(Box::new(foreign(3, 997))),
        ]);
        let mut wait = IpcFetchWait {
            request_id: 1,
            skipped: VecDeque::new(),
            deadline: Instant::now(),
        };

        let started = Instant::now();
        let result = step_until_done(&mut outbound, &rx, &mut deferred, &mut wait);
        let elapsed = started.elapsed();

        assert!(result.is_err(), "deadline 已过须立即 Err 收场");
        assert!(
            wait.skipped.is_empty(),
            "deadline 已过不得再消费滞留消息（修前 skipped 被填入 3 条）"
        );
        assert!(
            elapsed < IPC_FETCH_WAIT_SLICE,
            "deadline 已过不得等切片超时才收场，实测 {elapsed:?}"
        );
    }
}
