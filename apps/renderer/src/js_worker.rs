//! 渲染进程 JS 线程 — V8 与页面渲染分离。

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use zero_engine::{
    AsyncResolver, DomMutation, ElementFromPointBridge, ElementFromPointCache, FetchBridge, FetchHandler, FetchRequest,
    FetchResponse, HandleSelectorMap, LayoutRectSnapshot, RectBridge, TimerBridge, WsBridge, counter_plugin_script,
    generate_js_dom_shim, make_effective_dom_rect_handler, new_element_from_point_cache, new_handle_selector_map,
    new_layout_rect_snapshot, register_dom_callbacks, shim_test_mode_enabled,
};
use zero_net::{CacheMode, FetchPriority, HttpMethod, HttpRequest, ResourceLoader, ResourceRequest};
use zero_script_sandbox::{
    ImportMap, ImportMapResolution, ModuleRegistry, SandboxConfig, build_module_runtime_prelude,
    compile_dependency_iife, compile_module_script, extract_static_module_import_specifiers,
};

use crate::ipc_service_worker::ServiceWorkerIpcClient;

// P7b：15s 在真实站点长回调上误杀（html5test.co 出分后站点回调单次 execute >15s 被
// 看门狗强停 → pageerror「Execution timeout」+ 回调副作用截断，修复前旅程窗口 7 跑
// 5 命中、全数据集 5/8；Chrome 同页无硬杀）。30s 保留死循环防护（真死循环 tab 仍可
// 恢复）同时覆盖实测长尾。
const TAB_JS_EXEC_TIMEOUT_MS: u64 = 30_000;
const TAB_JS_CHANNEL_TIMEOUT: Duration = Duration::from_millis(TAB_JS_EXEC_TIMEOUT_MS + 5_000);

/// t2-pb1 fix#5：worker 空闲轮询间隔——普通通道空闲时以本间隔醒来检查优先通道
/// （`recv_timeout` 轮询环）。队列流动时优先命令在命令边界即时处理；仅空闲时最多
/// 延迟一个间隔（导航里程碑派发对此不敏感）。20 次/秒的空转开销可忽略。
const WORKER_IDLE_POLL: Duration = Duration::from_millis(50);

/// t-p103 D2-1：单次批决议最多吸取的连续 ResolveAsyncCallback 兄弟数——上限防
/// 密集风暴期间其他命令（eval/快照/导航）长时间得不到命令边界。
const RESOLVE_BATCH_MAX: usize = 64;

/// T86 FIX A（OP-127）：批决议切片执行——每次 sandbox 批调用的决议条数上限与
/// 单臂时间预算。T86 定谳（evidence/t86/t86-hotspot-report.md）：批吸取把至多
/// 64 条重型 fetch/timer continuation 集中成单次 `resolve_async_callbacks_batch`
/// 不可中断巨臂（bilibili 钉相位实测 27.2s/43.0s），优先通道生命周期派发
/// （DCL/load）整臂饿死、M1 ready 被拖到 30s 窗外。批内本就逐条 call + 每条
/// microtask checkpoint，分片调用语义精确等价；预算超限余量按 DEF-1 语义压回
/// deferred_normal，优先通道在臂间获得命令边界。
const RESOLVE_SLICE: usize = 4;
const RESOLVE_BUDGET: Duration = Duration::from_millis(250);

/// 看门狗超时错误附加脚本上下文（长度+头部片段）——页面回调超时（P7b 家族）定性
/// 需要脚本身份；`ScriptError` 本体不携带脚本信息（沙箱边界隔离），只能在 worker
/// 侧错误转字符串时附加。非超时错误原样透传（不污染既有错误文本消费方）。
fn annotate_timeout_error(message: &str, script: &str) -> String {
    if !message.contains("Execution timeout") {
        return message.to_string();
    }
    let head: String = script.chars().take(80).collect();
    format!("{message} [script_len={} head={head:?}]", script.len())
}

/// P1a gBCR kill-switch：默认 on；`ZW_REAL_RECT=0` 关闭 RectBridge（`__zw_getBoundingClientRect`
/// 不注册 → shim 回落零 rect = 当前行为，零回归）。snapshot 为空 / identity 未命中同样回落零 rect。
/// P1a Slice 2b：亦用作 observer host-tick 的 kill-switch（gBCR 关 → rect 恒零 → tick 无意义）。
pub(crate) fn real_rect_enabled() -> bool {
    !matches!(std::env::var("ZW_REAL_RECT").as_deref(), Ok("0"))
}

/// IO rect 批量读 kill-switch：默认 on；`ZW_IO_RECT_BATCH=0` 不注册
/// `__zw_getBoundingClientRect_batch`（shim `_io_rectFromSelBatch` 逐项回落单读，零回归）。
pub(crate) fn io_rect_batch_enabled() -> bool {
    !matches!(std::env::var("ZW_IO_RECT_BATCH").as_deref(), Ok("0"))
}

/// S-A.0 原生路由实验面开关（native-dom-routing-rfc §5.1 S-A）：`ZW_NATIVE_ROUTE=1`
/// 时 shim 装载后置 `globalThis.__ZW_NATIVE_ROUTE = 1`——shim 引导臂据此外布原生
/// document 单例引用（`__zwNativeDoc`），供 flip 臂（className/getAttribute）消费。
/// **默认关（回退，652d155c9 → 本提交）**：默认 on 曾实测 bilibili 同批交错 A/B
/// ~1.1s loadMs 收敛（§6.5），但 renderer_js_worker_range_mutation_ops_r2929
/// 暴露 route ON + Range 变异 + 未 drain 快照换代流程下 getElementById/
/// querySelector 对变异元素 miss（shim 查询层交互，native/wire 面已证健康，
/// 根因待闭合——见学习文档同日条目）。回退 opt-in，flip 面保留可复测。
pub(crate) fn native_route_enabled() -> bool {
    std::env::var("ZW_NATIVE_ROUTE").as_deref() == Ok("1")
}

/// P1a 事件循环 slice 1（R2713b）：帧驱动 rAF 开关。默认 on（P9b 产品默认翻转：rAF 停摆
/// 消除）——shim rAF 注册队列，render 后 `tick_observers` 调 `__zw_raf_tick` 派发；
/// `ZW_RAF_FRAME_DRIVEN=0/false/off` 显式 opt-out 回落同步 stub，用于诊断与对照测量
///（reftest 宿主直驱 sandbox，不经本开关）。详见 p1a-event-loop-raf-slice-design-2026-08-05.md。
/// [`raf_frame_driven_enabled`] 的纯函数形态（env 值注入）——开关语义测试不碰进程级
/// env（set_var 并行竞态规避，同 rAF 帧驱动测试 JS 侧注入惯用法）。
fn raf_frame_driven_enabled_from(env: Option<&str>) -> bool {
    !matches!(env, Some("0") | Some("false") | Some("off"))
}

pub(crate) fn raf_frame_driven_enabled() -> bool {
    raf_frame_driven_enabled_from(std::env::var("ZW_RAF_FRAME_DRIVEN").ok().as_deref())
}

type ScriptFn = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;
type ModuleFn = Arc<dyn Fn(&str, &str, &str, &[(String, String)]) -> Result<String, String> + Send + Sync>;
type IframePaintCollectPending = Arc<std::sync::Mutex<Option<Receiver<Result<String, String>>>>>;

enum JsWorkerCommand {
    Execute {
        script: String,
        reply: Sender<Result<String, String>>,
        /// t2-pb1 F1：文档代际序号（提交顺序单调递增）——ResetDocumentState 清队按
        /// `seq > reset_seq` 判定新文档命令，不再按「Reset 处理时刻」误清新文档队列。
        seq: u64,
    },
    ExecuteModule {
        source: String,
        url: String,
        /// s94 附带修复：`__moduleCache` 记忆化键由发送方按模块记录语义计算
        /// （内联 = 页面 URL 挂 ordinal 片段；外链 = src 绝对 URL），见
        /// [`execute_module_in_sandbox`]。
        cache_key: String,
        deps: Vec<(String, String)>,
        reply: Sender<Result<String, String>>,
        /// t2-pb1 F1：文档代际序号（同 [`JsWorkerCommand::Execute`]）。
        seq: u64,
    },
    SetDomSnapshot {
        html: String,
        url: String,
        /// P9-9/R5107：本代外部样式表文本（webview cached_css 发送时钉版）——js worker
        /// 线程装填线程局部，getComputedStyle 合成源与布局管线同源。空串 = 无外部 CSS。
        external_css: std::sync::Arc<str>,
        /// s177：本代外链结构化条目（webview `external_css_entries` 发送时钉版）——
        /// 非空时 worker 臂经 `set_active_external_css_entries` 发布（collector 文档序
        /// 交错装配，派生 blob 同步装 blob 槽，回落面不变）；空表回落 `external_css`
        /// blob 通道（既有文档化回落——嵌入者 custom-css / LoadHtml 内联形态）。
        external_css_entries: std::sync::Arc<Vec<(String, String)>>,
        /// t2-pb1 fix#21：应用完成回执（None = fire-and-forget，优先通道快照用）。
        reply: Option<Sender<()>>,
        /// t2-pb1 F1：文档代际序号（同 [`JsWorkerCommand::Execute`]）。
        seq: u64,
    },
    /// t-g2b R4：自动化求值原子命令——独立通道提交，分派环在屏障 drain 之前最先
    /// 检查（retained 之后）：eval 不被屏障臂链 stash 饿死（p64 定谳：51 条气球臂
    /// stash 期间 prio_rx 全程不被检查，eval 全窗死区）。`snapshot` 非 None 时单臂
    /// 内 apply→execute（锚定提交时宿主视图，不依赖与快照命令的通道 FIFO 成对序）；
    /// lazy-supersede 见 js_worker_main `automation_snapshot_seq`。交互路径
    ///（HandleOp/点击族）仍走 prio 快照+执行对不变。
    AutomationEval {
        snapshot: Option<AutomationEvalSnapshot>,
        script: String,
        reply: Sender<Result<String, String>>,
        /// 文档代际序号（同 [`JsWorkerCommand::Execute`]）——Reset 清队按代际存活。
        seq: u64,
    },
    /// P1b S1：跨线程异步回调 resolve（marshal channel）。任意线程经
    /// [`RendererJsWorker::async_resolver`] 投递 (id, result)，JS worker 收到后调
    /// `sandbox.resolve_async_callback`（执行 shim 的 `__zwResolveCallback` resolve Promise）。
    ResolveAsyncCallback {
        id: String,
        result: String,
    },
    /// P1b S3：注入 fetch handler（renderer 在 WebView 初始化后发送；测试用合成 handler）。
    SetFetchHandler {
        handler: FetchHandler,
    },
    /// t8k：注入 WebSocket 宿主工厂（renderer 启动后发送）。factory 消费 bridge 的
    /// [`WsEmitter`] 造生产宿主（chicken-and-egg 解同 fetch handler cell——js_worker
    /// spawn 时 emitter 未就绪，宿主又必须持 emitter 推事件）。
    SetWsHandler {
        factory: zero_engine::ws_bridge::WsHostFactory,
    },
    /// media-playback M2c 后续：注入播放器注册表（镜像 browser tab_js_worker 同名命令
    /// ——多进程路径的 `__zwVideoBridge` 宿主桥一致性；renderer 主循环在 WebView 初始化
    /// 后发送）。
    SetVideoPlayers {
        registry: std::sync::Arc<std::sync::Mutex<zero_webview::video_registry::VideoPlayerRegistry>>,
        /// M3 切片 2（D4 获点名）：宿主泵时钟（renderer 主循环节拍 store）——桥 play
        /// 的 nowMs=0 翻译为泵时钟现值（registry play 锚与泵 tick 同源；tab_worker
        /// 泵时钟注入同款，扩批 XXV 的原点错位缺陷在 renderer 路径的消除）。
        pump_clock: Option<std::sync::Arc<std::sync::atomic::AtomicU64>>,
    },
    SetWebAudio {
        registry: std::sync::Arc<std::sync::Mutex<zero_webview::webaudio_registry::WebAudioRegistry>>,
    },
    ResetDocumentState {
        reply: Sender<()>,
        /// t2-pb1 F1：本次复位的代际界——提交序 `seq` 更大的命令是新文档工作，清队存活。
        seq: u64,
    },
    /// 视口提示（renderer 真实窗口尺寸）：快照换代后 shim `innerWidth/innerHeight` 缺省
    /// 1280x800 与真实视口不一致——首次 install 后按 hint 校正（幂等 guard，仅在失配时
    /// 调 `__zw_user_resize`）。CDP 面 PW fullPage 尺寸测量（scrollWidth 族）依赖真值。
    SetViewportHint {
        width: u32,
        height: u32,
    },
    DispatchIndexedDbConnectionEvent {
        connection_id: u64,
        old_version: u64,
        new_version: Option<u64>,
        reply: Sender<Result<(), String>>,
    },
    /// T66（键入延迟根因修复）：优先通道唤醒令牌。分派环空闲时阻塞在普通通道
    /// `recv_timeout(WORKER_IDLE_POLL)`，优先命令到达不会中断该等待——交互路径
    /// （键入/选区/焦点同步）每次优先脚本往返都要等满 50ms 轮询（ui_driver 实测
    /// 每键 4 次往返 ~220ms，连打呈「丢字」）。等待回复的优先发送端投递后向普通
    /// 通道同步发本令牌即时唤醒分派环；令牌自身是 no-op，picked 即丢弃，不参与
    /// 快照屏障与 fix#18 搁置序。
    WakePrio,
    /// T13 R1：延迟回收（settle+D 到点，主循环 fire）——isolate 线程命令边界执行
    /// S3 `low_memory_notification`（无条件，维持首轮 OFF 面）与 S2 worker trim
    ///（`ZEROWEB_NAV_TRIM=0` 关）。gens = 本次 fire 覆盖的文档代数（合并 fire >1，
    /// 预注册命中语义按 Σgens ≥ reset_count 判定；工厂态 fire gens=0 合法）。
    DeferredReclaim {
        gens: u32,
    },
    /// T79 账外域仪拍：isolate 线程自报 V8 已用堆——worker 命令边界调
    /// `heap_used_bytes()` 写入共享槽（V8 cage 不经 System 分配器，dump 线程
    /// 不触沙箱；主线程发布点读最近读数）。
    ProbeHeap {
        slot: Arc<AtomicU64>,
    },
    /// T108 仪拍 A：isolate 线程 per-space 堆统计自报——命令边界调
    /// `heap_space_stats()` 把 stats JSON 对象体写入共享缓冲（容量复用，稳态
    /// 零新增分配；QuickJS 默认实现恒 None，缓冲保持空）。仅
    /// `ZW_RENDERER_V8_SPACE_TRACE` 仪拍路径发送（门关时不达）。
    ProbeHeapSpaces {
        out: Arc<std::sync::Mutex<String>>,
    },
    /// T109 G2：V8 主动内存压还（`ZEROWEB_V8_PRESSURE_RELEASE=1` 开，默认关）——
    /// isolate 线程命令边界执行 `low_memory_notification`（全堆 GC，毫秒级；同
    /// [`JsWorkerCommand::DeferredReclaim`] S3 臂的执行面，触发时机不同：页面
    /// 隐藏沿/主环静默沿）。次数/源/耗时入 worker 本地压还账，由
    /// [`JsWorkerCommand::ProbeHeapSpaces`] 仪拍臂随 v8spaces 行落盘（判据⑤披露面）。
    V8PressureRelease {
        source: V8ReleaseSource,
    },
    Shutdown,
}

/// t-g2b R4：自动化求值的提交时宿主视图钉版——与 [`JsWorkerCommand::SetDomSnapshot`]
/// 载荷同源（reply 除外）。由 [`RendererJsWorker::automation_eval_snapshot`] 组装
///（外部 CSS 取发送时钉版，同代快照/脚本读到一致版本），随 AutomationEval 原子进
/// worker：单臂内 apply→execute，锚定不依赖通道 FIFO 成对序。
pub struct AutomationEvalSnapshot {
    html: String,
    url: String,
    /// P9-9/R5107：本代外部样式表文本（钉版语义同 SetDomSnapshot）。
    external_css: std::sync::Arc<str>,
    /// s177：本代外链结构化条目（钉版语义同 SetDomSnapshot）。
    external_css_entries: std::sync::Arc<Vec<(String, String)>>,
}

/// T109 G2：V8 压还触发源（账面披露用；沿语义见 [`JsWorkerCommand::V8PressureRelease`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum V8ReleaseSource {
    /// 主环静默沿（busy 判定转假连续 ≥5s，同 idle trim 静默窗）。
    IdleEdge,
    /// SetVisibility hidden=true 沿（tab 切后台，沿到达即触发）。
    HiddenEdge,
}

impl V8ReleaseSource {
    /// 账面/日志源标识。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::IdleEdge => "idle",
            Self::HiddenEdge => "hidden",
        }
    }
}

/// S14：fetch 观测记录 `(phase, seq, url, method, status)`——phase 0=request /
/// 1=response / 2=finished|failed；seq 三阶段关联。
pub type FetchObservedRecord = (u8, u64, String, String, u16, u64);

/// 最近一次提交给 worker 的 DOM 快照身份（供优先通道快照去重；html 内容直接与
/// worker 共享槽 `dom_html` 比对，不保留第二份 HTML 副本）。
#[derive(Clone)]
struct DomSnapshotIdentity {
    url: String,
    external_css_rev: u64,
    external_css_entries_rev: u64,
}

/// 渲染进程 JS worker 句柄。
pub struct RendererJsWorker {
    cmd_tx: Sender<JsWorkerCommand>,
    /// t2-pb1 fix#9：优先通道发送端——宿主发起的自动化求值与 DOM 快照成对经此入队
    /// （`set_dom_snapshot_priority` + `execute_script_direct_priority`），不排在页面
    /// 回调积压之后。
    prio_tx: Sender<JsWorkerCommand>,
    /// t-g2b R4：自动化求值独立通道发送端——AutomationEval 原子命令（快照+脚本）
    /// 专用入口，worker 分派环在屏障 drain 之前最先检查（js_worker_main step-2）；
    /// 与 prio 交互对（HandleOp/点击族）通道分离，互不阻塞。
    automation_tx: Sender<JsWorkerCommand>,
    /// t2-pb1 F1：文档代际序号源——文档类命令提交时在此分配单调 seq（宿主侧顺序即
    /// 代际顺序；ResetDocumentState 携带自己的 seq 作清队界）。
    cmd_seq: Arc<AtomicU64>,
    /// P9-9/R5107：当前外部样式表文本（webview cached_css 经 runtime sync 推入）。
    /// set_dom_snapshot 提交时钉版进命令（同代快照/脚本读到一致版本，无撕裂）。
    external_css: Arc<std::sync::Mutex<String>>,
    /// s177：当前外链结构化条目（webview `external_css_entries` 经 runtime sync 同点
    /// 推入，钉版/换代语义同 [`Self::external_css`]）。空表 = 无条目（快照臂回落
    /// blob 通道）。
    external_css_entries: Arc<std::sync::Mutex<Vec<(String, String)>>>,
    /// S11：page console 输出队列（worker 回调推入，runtime drain）。
    console_logs: Arc<std::sync::Mutex<Vec<(String, String, String)>>>,
    /// R-baidu2/P3：未捕获脚本错误队列（page_scripts 推入，runtime drain 后
    /// 经 IPC `ScriptError` 转发 browser/headless——`Runtime.exceptionThrown` 源）。
    script_errors: Arc<std::sync::Mutex<Vec<zero_protocol::message::ScriptErrorParams>>>,
    /// S16：document.write 落定信号队列（worker 回调推入，runtime drain）。
    doc_write_settled: Arc<std::sync::Mutex<Vec<()>>>,
    /// S11：宿主媒体上下文（matchMedia 求值的用户偏好源）。
    media_ctx: Arc<std::sync::Mutex<zero_css_parser::media_query::MediaContext>>,
    /// S14：renderer fetch 观测队列（worker 观测 handler 推入，runtime drain）。
    fetch_observed: Arc<std::sync::Mutex<Vec<FetchObservedRecord>>>,
    /// BG-03 M2-S1：挂起 page fetch 的 URL 登记（fetch 观测包装进出时增减计数；
    /// ResetDocumentState 臂 drain 后逐 URL 触发网络层取消，连接不再滞留至 client
    /// 超时）。计数形态：同 URL 并发 fetch 共享一条登记，最后一个完成者移除。
    page_fetch_inflight: Arc<std::sync::Mutex<HashMap<String, usize>>>,
    /// DC-2/M3：帧驱动 rAF 挂起数——shim `__zw_raf_interest` 回调回报（注册/取消/tick 末
    /// 三点），renderer 主循环节拍泵据此决定是否派发 `__zw_raf_tick`（镜像媒体泵门控；
    /// 无注册 rAF 时恒 0，泵零开销）。
    raf_interest: Arc<AtomicU64>,
    /// T79 账外域仪拍：V8 isolate 线程自报槽——worker 线程在命令边界响应
    /// [`JsWorkerCommand::ProbeHeap`] 调 `heap_used_bytes()` 写入（0 = 无读数）；
    /// 主线程发布点读最近一次读数（isolate 在 worker 线程，dump 线程不触沙箱）。
    heap_probe_slot: Arc<AtomicU64>,
    /// T108 仪拍 A：V8 per-space 自报缓冲——worker 线程在命令边界响应
    /// [`JsWorkerCommand::ProbeHeapSpaces`] 写 stats JSON 对象体（容量复用）；
    /// 主线程仪拍窗读快照（空串 = 尚无读数，QuickJS 恒空）。门关时无读写，
    /// 仅 ~100 B 启动常驻（与 `heap_probe_slot` 同款无条件槽）。
    v8_space_slot: Arc<std::sync::Mutex<String>>,
    /// T104 G2 返修 DF-1/DF-R1：最近页面脚本执行时刻（epoch ms，0 = 无记录）——脚本
    /// 执行臂 acquire/Drop 双点刷新（嵌套幂等；panic 面经 Drop 刷新），宿主读面
    /// [`RendererJsWorker::script_activity_recent`] 供 runtime 主环 idle trim busy 面做
    /// recency 窗读。isolate 只在脚本执行臂推进（`Execute`/`ExecuteModule` 主体与
    /// `ResolveAsyncCallback` 的定时器/fetch/promise 续体求值，RC-F1 复核勘定）：稳态
    /// 活跃页 setInterval/fetch 回调均落在其中某臂内。DF-R1 勘定首版「执行中计数旗标」
    /// 是瞬态脉冲读（臂时长 ~0.24ms vs 主环 16ms 采样，5s 窗锚定概率≈占空比），改
    /// recency 窗读后「连续无活动达 D」为确定性判据（任意占空比均覆盖）。
    script_last_activity_ms: Arc<AtomicU64>,
    join: Option<JoinHandle<()>>,
    executor: ScriptFn,
    /// t2-pb1 fix#5：优先执行器——页面生命周期派发（`execute_script_direct_priority`）
    /// 专用通道，worker 在命令边界优先于普通 FIFO 队列消费。
    prio_executor: ScriptFn,
    module_executor: ModuleFn,
    mutations: Arc<std::sync::Mutex<Vec<DomMutation>>>,
    /// 缺陷2（M3）：mutation 历史收件箱——宿主 apply（renderer 主线程 `apply_recorded_mutations`）
    /// drain 前 append 本批，js_worker 线程读回调（engine `sync_mutation_history_inbox`）搬运进
    /// 线程本地 MUTATION_HISTORY 作 handle 属性读回落（R100 宿主半边；thread_local 只在
    /// worker 线程可见，收件箱是主线程→worker 线程的桥）。
    history_inbox: Arc<std::sync::Mutex<Vec<DomMutation>>>,
    /// P1a gBCR：共享 layout-rect snapshot——renderer 主循环 render 后填充，
    /// js_worker 的 RectBridge handler 读取（经 identity→NodeId 解析后查 rect）。
    rect_snapshot: LayoutRectSnapshot,
    /// k217：共享 scrollable-overflow snapshot——render 后 `fill_scroll_overflow_snapshot`
    /// 填充，`__zw_getScrollOverflowArea` 回调读（scrollWidth/Height 真值面）。
    scroll_overflow_snapshot: zero_engine::ScrollOverflowSnapshot,
    /// M3-S1c patch Register：worker 侧 DOM 快照共享槽（js_worker `install_worker_native_dom_bindings`
    /// 写入；patch 面经 `rect_lookup_handler` fresh-parse 查元素矩形）。原在 js_worker_main
    /// 内创建，提升到 spawn 供宿主侧 handler 与 worker 桥共享同一真相源。
    dom_html: Arc<std::sync::Mutex<String>>,
    /// P1a gBCR path A：持久 handle→唯一选择器映射——生产 apply 路径（`apply_recorded_mutations`）
    /// merge 进此 map，js_worker 的 RectBridge handler 读它解析 handle-identity（`__n{n}`）。
    handle_selector_map: HandleSelectorMap,
    /// P1a elementFromPoint：共享 hit-test 缓存槽——renderer 主循环 render 后 swap 最新
    /// `Arc<HitTestCache>`，js_worker 的 `ElementFromPointBridge` 读它求 `(x,y)` 命中元素。
    element_from_point_cache: ElementFromPointCache,
    pub(crate) caret_glyphs: crate::caret_glyphs::CaretGlyphs,
    /// R2949 FontFace.load() 请求队列——`__zw_load_font` 回调（worker 线程）push，renderer 主循环
    /// drain 后 fetch_get 字节 + load_font/register/set_resolver + async_resolver.resolve 解析 Promise。
    font_loads: Arc<std::sync::Mutex<Vec<zero_engine::FontLoadRequest>>>,
    /// R3058 JS 发起跨文档导航请求队列——`__zw_request_navigate` 回调（worker 线程）push，renderer
    /// 主循环 drain 后 handle_navigate（fetch 新文档 + 重载）。location.href=/assign/replace 跨文档触发。
    navigations: Arc<std::sync::Mutex<Vec<String>>>,
    /// T5/P10 页面 history 遍历请求队列——`__zw_request_history_traverse` 回调（worker 线程）
    /// push，renderer 主循环 drain 后 `HistoryTraverse` IPC 发主进程 shell 栈提交遍历。
    history_traverses: Arc<std::sync::Mutex<Vec<i32>>>,
    /// R3254-M7'：页面 JS `focus()`/`blur()` 变更队列——`apply_recorded_mutations` 从 mutations
    /// 分离后 push（主线程），renderer 事件循环在事务边界 drain 同步 retained 焦点状态。
    focus_changes: Arc<std::sync::Mutex<Vec<Option<String>>>>,
    /// 已由 JS worker resolve、等待 renderer 执行 microtask checkpoint 的异步回调。
    async_callbacks_ready: Arc<AtomicBool>,
    /// t3 返修 D1（qq-20261016-r1）：最近一次 `reset_document_state` 的 reply 接收端——
    /// worker 忙臂（bilibili timer 级联 16-30s 级）时 250ms 有界等待超时，复位命令滞留
    /// 优先队列尚未被 worker 消费。receiver 就绪（worker 侧 Reset 臂清队后回信）即「复位
    /// 落定」，见 [`Self::document_reset_settled`]。
    pending_document_reset: Arc<std::sync::Mutex<Option<mpsc::Receiver<()>>>>,
    /// 外部样式表版本：`set_external_css` 实际改写时递增（与槽同锁，版本与内容一致）。
    external_css_rev: Arc<AtomicU64>,
    /// 外链样式条目版本：`set_external_css_entries` 实际改写时递增。
    external_css_entries_rev: Arc<AtomicU64>,
    /// 最近一次提交给 worker 的 DOM 快照身份（url/样式版本，html 直接与 `dom_html`
    /// 比对）——`set_dom_snapshot_priority` 命中同快照时跳过多余快照命令，避免
    /// mousedown/mouseup/click 三次全量重装 DOM。
    last_dom_snapshot: Arc<std::sync::Mutex<Option<DomSnapshotIdentity>>>,
    /// T9（perf-mem M2b）：是否已有页面/文档载荷命令提交过 worker（Execute 族 /
    /// ExecuteModule / SetDomSnapshot 任一通道置位）。首次提交前 worker 尚处启动工厂态
    /// （QuickJS context + shim 刚建、无任何旧文档命令可清），`reset_document_state`
    /// 的复位往返与首快照的 reply 有界等待可安全跳过——否则新标签首载会把 worker
    /// 启动全程串行进导航关键路径（冷启动探针实测复位等待 ~91ms + 重建 ~21ms）。
    /// 置位面共 10 处（T9 返修 DF-F1 补齐后 4 处）：执行器三闭包
    /// （executor/module_executor/prio_executor）、`PrioritySubmitter::submit`、
    /// `set_dom_snapshot` 的 swap、`set_dom_snapshot_priority`、
    /// `execute_script_direct_bounded`、`submit_script_priority`、
    /// `execute_script_priority_deferrable`、`JsExecutor::execute_script_priority_bounded`。
    /// 多写单读：写方为主循环各提交入口/快照 setter + worker-runtime-host 宿主线程
    /// （`PrioritySubmitter`），读方仅主循环（复位跳过门/首快照免等待，worker 不读）；
    /// 单调布尔、仅建议性判定（最坏方向 = 误跳过一次真臂复位），happens-before 由
    /// 命令通道承载，Relaxed 足够。
    document_started: Arc<AtomicBool>,
    #[cfg(test)]
    execution_count: Arc<AtomicU64>,
}

/// M3-S1a：优先队列 fire-and-forget 提交器——[`RendererJsWorker::priority_submitter`]
/// 产出，worker 宿主线程（`worker_host.rs`）持一只，把 worker 事件派发脚本提交进
/// 页面优先队列。语义同 `submit_script_priority`（reply 即刻丢弃，入队即返回；
/// 主线程阻塞期命令天然排队 = worker 事件任务粒度延迟投递的固有语义）。
/// `Clone` 廉价（`Sender` + `Arc`）。
#[derive(Clone)]
pub struct PrioritySubmitter {
    prio_tx: Sender<JsWorkerCommand>,
    cmd_seq: Arc<AtomicU64>,
    /// T9（perf-mem M2b）：同 [`RendererJsWorker::document_started`]——宿主事件派发
    /// 脚本提交同样使 worker 脱离启动工厂态。
    document_started: Arc<AtomicBool>,
}

impl PrioritySubmitter {
    /// fire-and-forget 提交脚本；通道关闭（worker 退出/导航复位）静默丢弃。
    pub fn submit(&self, script: &str) {
        let (reply_tx, reply_rx) = mpsc::channel();
        drop(reply_rx);
        self.document_started.store(true, Ordering::Relaxed);
        let _ = self.prio_tx.send(JsWorkerCommand::Execute {
            script: script.to_string(),
            reply: reply_tx,
            seq: self.cmd_seq.fetch_add(1, Ordering::Relaxed),
        });
    }
}

impl RendererJsWorker {
    /// 启动 JS 专用线程。
    #[allow(dead_code)] // 独立 worker 测试使用本地 owner；生产 renderer 注入 browser IPC handler。
    pub fn spawn(renderer_id: u64) -> Self {
        let indexed_db_handler =
            zero_page_runtime::indexed_db_handler(Arc::new(std::sync::Mutex::new(zero_storage::StorageManager::new())));
        let canvas_registry =
            std::sync::Arc::new(std::sync::Mutex::new(zero_engine::js_dom_bridge::CanvasRegistry::new()));
        Self::spawn_with_indexed_db_handler(renderer_id, indexed_db_handler, canvas_registry)
    }

    pub(crate) fn spawn_with_indexed_db_handler(
        renderer_id: u64,
        indexed_db_handler: zero_engine::IndexedDbHandler,
        canvas_registry: std::sync::Arc<std::sync::Mutex<zero_engine::js_dom_bridge::CanvasRegistry>>,
    ) -> Self {
        Self::spawn_with_handlers(renderer_id, indexed_db_handler, None, canvas_registry)
    }

    pub(crate) fn spawn_with_handlers(
        renderer_id: u64,
        indexed_db_handler: zero_engine::IndexedDbHandler,
        service_worker_client: Option<ServiceWorkerIpcClient>,
        canvas_registry: std::sync::Arc<std::sync::Mutex<zero_engine::js_dom_bridge::CanvasRegistry>>,
    ) -> Self {
        let mutations: Arc<std::sync::Mutex<Vec<DomMutation>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        // 缺陷2（M3）：mutation 历史收件箱（spawn 期创建——宿主 apply 与 worker 读回调共享）。
        let history_inbox: Arc<std::sync::Mutex<Vec<DomMutation>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        let history_inbox_for_worker = Arc::clone(&history_inbox);
        let rect_snapshot = new_layout_rect_snapshot();
        let scroll_overflow_snapshot = zero_engine::new_scroll_overflow_snapshot();
        let scroll_overflow_snapshot_for_worker = Arc::clone(&scroll_overflow_snapshot);
        let handle_selector_map = new_handle_selector_map();
        let element_from_point_cache = new_element_from_point_cache();
        // R2949 FontFace.load() 桥——queue 与 runtime 共享，bridge 移入 worker 线程注册 __zw_load_font。
        let font_bridge = zero_engine::FontLoadBridge::new();
        let font_loads = font_bridge.queue();
        // R3058 JS 跨文档导航桥——queue 与 runtime 共享，bridge 移入 worker 线程注册 __zw_request_navigate。
        let nav_bridge = zero_engine::NavigationBridge::new();
        let navigations = nav_bridge.queue();
        // T5/P10 页面 history 遍历桥——queue 与 runtime 共享，bridge 移入 worker 线程注册 __zw_request_history_traverse。
        let hist_bridge = zero_engine::HistoryBridge::new();
        let history_traverses = hist_bridge.queue();
        let focus_changes: Arc<std::sync::Mutex<Vec<Option<String>>>> = Arc::default();
        // P6 import map：页面 `<script type="importmap">` 解析产物共享槽——仅 worker
        // 线程使用（SetDomSnapshot 换代写入；ExecuteModule 编译与 __zw_compile_module
        // 动态 import 读取）。宿主侧预取（page_scripts）从同一份 HTML 经
        // parse_page_import_map 自行解析同型 map（同源确定性，不经共享槽）。
        let import_map_for_worker: Arc<std::sync::Mutex<Option<ImportMap>>> = Arc::default();
        // S11（cdp-protocol value-only console 面）：page console 输出队列——worker 回调
        // 推入，runtime 主循环 drain → browser/headless（`Runtime.consoleAPICalled`）。
        let console_logs: Arc<std::sync::Mutex<Vec<(String, String, String)>>> = Arc::default();
        let script_errors: Arc<std::sync::Mutex<Vec<zero_protocol::message::ScriptErrorParams>>> = Arc::default();
        let script_errors_for_worker = Arc::clone(&script_errors);
        let console_logs_for_worker = Arc::clone(&console_logs);
        // S14（cdp-protocol network.events）：renderer fetch 观测队列——**唯一实例在本
        // spawn 内创建**，worker 侧观测 handler 推入、runtime 经 accessor 持同 Arc drain
        // → browser/headless（`Network.*` 事件源）。S13 教训：双实例 Arc 错接致事件丢失。
        let fetch_observed: Arc<std::sync::Mutex<Vec<FetchObservedRecord>>> = Arc::default();
        // BG-03 M2-S1：page fetch 在途登记——唯一实例在本 spawn 内创建，fetch 观测
        // 包装（runtime 注入）增减、worker Reset 臂 drain（S13 双实例错接教训同款约束）。
        let page_fetch_inflight: Arc<std::sync::Mutex<HashMap<String, usize>>> = Arc::default();
        let page_fetch_inflight_for_worker = Arc::clone(&page_fetch_inflight);
        // DC-2/M3：帧驱动 rAF 兴趣挂起数——worker 回调回报，runtime 主循环泵读。
        let raf_interest = Arc::new(AtomicU64::new(0));
        let raf_interest_for_worker = Arc::clone(&raf_interest);
        // S16（cdp-protocol page.setContent）：document.write 写周期落定队列——worker 侧
        // `__zw_document_write_settled` 回调推入，runtime 主循环 drain → browser/headless
        // （`Page.loadEventFired` 族重发事件源）。
        let doc_write_settled: Arc<std::sync::Mutex<Vec<()>>> = Arc::default();
        let doc_write_settled_for_worker = Arc::clone(&doc_write_settled);
        // T79 账外域仪拍：V8 已用堆自报槽——ProbeHeap 命令臂写入，主线程发布点读
        // （0 = 尚无读数；isolate 在 worker 线程，dump 线程不触沙箱）。
        let heap_probe_slot = Arc::new(AtomicU64::new(0));
        // T108 仪拍 A：V8 per-space 自报缓冲（ProbeHeapSpaces 命令臂写，主线程
        // 仪拍窗读；门关时无读写，仅 ~100 B 启动常驻）。
        let v8_space_slot = Arc::new(std::sync::Mutex::new(String::new()));
        // T104 G2 返修 DF-1/DF-R1：最近页面脚本执行时刻（epoch ms，0 = 无记录）——脚本
        // 执行臂 acquire/Drop 双点刷新，runtime 主环 idle trim busy 面做 recency 窗读
        // （稳态活跃页 setInterval/fetch 回调均在某次脚本执行臂的 isolate 推进内）。
        let script_last_activity_ms = Arc::new(AtomicU64::new(0));
        let script_last_activity_ms_for_worker = Arc::clone(&script_last_activity_ms);
        // S11（emulation.media）：宿主媒体上下文共享 cell——renderer SetColorScheme/
        // SetMediaType/SetViewport 更新；`__zw_match_media` 重注册（后注册者胜）后
        // prefers-color-scheme 等用户偏好进 matchMedia 求值。
        let media_ctx: Arc<std::sync::Mutex<zero_css_parser::media_query::MediaContext>> = Arc::new(
            std::sync::Mutex::new(zero_css_parser::media_query::MediaContext::new(0.0, 0.0)),
        );
        let media_ctx_for_worker = Arc::clone(&media_ctx);
        let async_callbacks_ready = Arc::new(AtomicBool::new(false));
        #[cfg(test)]
        let execution_count = Arc::new(AtomicU64::new(0));
        let (cmd_tx, cmd_rx) = mpsc::channel();
        // t2-pb1 fix#5：优先通道——页面生命周期派发专用（见 js_worker_main 分派环注释）。
        let (prio_tx, prio_rx) = mpsc::channel();
        // t-g2b R4：自动化求值独立通道——AutomationEval 原子命令专用（见
        // JsWorkerCommand::AutomationEval 与分派环 step-2 注释）。
        let (automation_tx, automation_rx) = mpsc::channel();
        // t2-pb1 F1：文档代际序号源（struct 方法与三个执行器闭包共享同一计数器）。
        let cmd_seq = Arc::new(AtomicU64::new(0));
        let seq_for_exec = Arc::clone(&cmd_seq);
        let seq_for_module = Arc::clone(&cmd_seq);
        let seq_for_prio = Arc::clone(&cmd_seq);
        // T9（perf-mem M2b）：首文档/首命令踪迹——执行器闭包与快照 setter 置位，
        // reset_document_state / set_dom_snapshot 读取（见字段文档）。
        let document_started = Arc::new(AtomicBool::new(false));
        let document_started_for_exec = Arc::clone(&document_started);
        let document_started_for_module = Arc::clone(&document_started);
        let document_started_for_prio = Arc::clone(&document_started);
        let prio_tx_for_struct = prio_tx.clone();
        let cmd_for_exec = cmd_tx.clone();
        let cmd_for_module = cmd_tx.clone();
        let cmd_for_worker = cmd_tx.clone();
        let mutations_for_worker = Arc::clone(&mutations);
        let rect_snapshot_for_worker = Arc::clone(&rect_snapshot);
        // 缺陷1（M3）：pending gBCR 布局视口 cell——SetViewportHint 命令臂与本线程 rect
        // handler 共享（renderer 真实视口同步源，runtime 启动/SetViewport 各发一次）。
        let rect_viewport: Arc<std::sync::Mutex<(u32, u32)>> = Arc::new(std::sync::Mutex::new((0, 0)));
        let rect_viewport_for_worker = Arc::clone(&rect_viewport);
        // M3-S1c patch Register：dom_html 提升到 spawn（worker 桥与宿主 rect handler 共享）。
        let dom_html = Arc::new(std::sync::Mutex::new(String::new()));
        let dom_html_for_worker = Arc::clone(&dom_html);
        let handle_selector_map_for_worker = Arc::clone(&handle_selector_map);
        let caret_glyphs = crate::caret_glyphs::CaretGlyphs::default();
        let caret_glyphs_for_worker = caret_glyphs.clone();
        let element_from_point_cache_for_worker = Arc::clone(&element_from_point_cache);
        let async_callbacks_ready_for_worker = Arc::clone(&async_callbacks_ready);
        #[cfg(test)]
        let execution_count_for_worker = Arc::clone(&execution_count);

        let join = thread::Builder::new()
            .name(format!("renderer-js-{}", renderer_id))
            // R5000 live 侧同类加固（2026-10-02 slice20 实证）：本线程承载页面脚本 eval，
            // shim/站点脚本深递归帧贴近 Rust 默认 2MiB 线程栈边际——baidu 首页脚本管线
            // 实测 `thread 'renderer-js-N' has overflowed its stack`（SIGABRT，整 renderer
            // 随崩）。测试侧 R5000 已用 32MiB 缓解（Makefile RUST_MIN_STACK）；真修
            //（递归帧瘦身）仍归渲染流域碰头账。
            .stack_size(32 * 1024 * 1024)
            .spawn(move || {
                js_worker_main(
                    cmd_rx,
                    cmd_for_worker,
                    prio_rx,
                    automation_rx,
                    console_logs_for_worker,
                    script_errors_for_worker,
                    doc_write_settled_for_worker,
                    media_ctx_for_worker,
                    mutations_for_worker,
                    history_inbox_for_worker,
                    rect_snapshot_for_worker,
                    scroll_overflow_snapshot_for_worker,
                    handle_selector_map_for_worker,
                    element_from_point_cache_for_worker,
                    caret_glyphs_for_worker,
                    font_bridge,
                    nav_bridge,
                    hist_bridge,
                    indexed_db_handler,
                    service_worker_client,
                    async_callbacks_ready_for_worker,
                    import_map_for_worker,
                    dom_html_for_worker,
                    rect_viewport_for_worker,
                    page_fetch_inflight_for_worker,
                    raf_interest_for_worker,
                    script_last_activity_ms_for_worker,
                    canvas_registry,
                    #[cfg(test)]
                    execution_count_for_worker,
                )
            })
            .expect("spawn renderer js worker");

        let executor: ScriptFn = Arc::new(move |script: &str| {
            let (reply_tx, reply_rx) = mpsc::channel();
            document_started_for_exec.store(true, Ordering::Relaxed);
            cmd_for_exec
                .send(JsWorkerCommand::Execute {
                    script: script.to_string(),
                    reply: reply_tx,
                    seq: seq_for_exec.fetch_add(1, Ordering::Relaxed),
                })
                .map_err(|e| e.to_string())?;
            reply_rx
                .recv_timeout(TAB_JS_CHANNEL_TIMEOUT)
                .map_err(|e| e.to_string())?
        });

        let module_executor: ModuleFn = Arc::new(
            move |source: &str, url: &str, cache_key: &str, deps: &[(String, String)]| {
                let (reply_tx, reply_rx) = mpsc::channel();
                document_started_for_module.store(true, Ordering::Relaxed);
                cmd_for_module
                    .send(JsWorkerCommand::ExecuteModule {
                        source: source.to_string(),
                        url: url.to_string(),
                        cache_key: cache_key.to_string(),
                        deps: deps.to_vec(),
                        reply: reply_tx,
                        seq: seq_for_module.fetch_add(1, Ordering::Relaxed),
                    })
                    .map_err(|e| e.to_string())?;
                reply_rx
                    .recv_timeout(TAB_JS_CHANNEL_TIMEOUT)
                    .map_err(|e| e.to_string())?
            },
        );

        // t2-pb1 fix#5：优先执行器——与 `executor` 同命令语义（Execute + reply），
        // 仅入队通道不同（worker 命令边界优先消费）。
        let prio_executor: ScriptFn = Arc::new(move |script: &str| {
            let (reply_tx, reply_rx) = mpsc::channel();
            document_started_for_prio.store(true, Ordering::Relaxed);
            prio_tx
                .send(JsWorkerCommand::Execute {
                    script: script.to_string(),
                    reply: reply_tx,
                    seq: seq_for_prio.fetch_add(1, Ordering::Relaxed),
                })
                .map_err(|e| e.to_string())?;
            reply_rx
                .recv_timeout(TAB_JS_CHANNEL_TIMEOUT)
                .map_err(|e| e.to_string())?
        });

        Self {
            cmd_tx,
            prio_tx: prio_tx_for_struct,
            automation_tx,
            cmd_seq,
            external_css: Arc::default(),
            external_css_entries: Arc::default(),
            external_css_rev: Arc::default(),
            external_css_entries_rev: Arc::default(),
            last_dom_snapshot: Arc::default(),
            join: Some(join),
            executor,
            prio_executor,
            module_executor,
            console_logs,
            script_errors,
            doc_write_settled,
            media_ctx,
            fetch_observed,
            page_fetch_inflight,
            raf_interest,
            script_last_activity_ms,
            heap_probe_slot,
            v8_space_slot,
            mutations,
            history_inbox,
            rect_snapshot,
            scroll_overflow_snapshot,
            dom_html,
            handle_selector_map,
            element_from_point_cache,
            caret_glyphs,
            font_loads,
            navigations,
            history_traverses,
            focus_changes,
            async_callbacks_ready,
            pending_document_reset: Arc::default(),
            document_started,
            #[cfg(test)]
            execution_count,
        }
    }

    /// 供 WebView 注入的外部脚本执行器（T4 脚本桥接统一后评估是否保留）。
    #[allow(dead_code)]
    pub fn executor(&self) -> ScriptFn {
        Arc::clone(&self.executor)
    }

    /// iframe 绘制收集执行器：worker 忙时最多等一小段，未完成的收集留到下一拍取回。
    ///
    /// 普通 [`Self::executor`] 会等到 [`TAB_JS_CHANNEL_TIMEOUT`]。预算渲染若走那条路，
    /// Disqus 长回调期间主循环停摆，评论帧画完也发布不出去。
    pub fn iframe_paint_collect_executor(&self) -> ScriptFn {
        const COLLECT_WAIT: Duration = Duration::from_millis(200);
        let cmd_tx = self.cmd_tx.clone();
        let cmd_seq = Arc::clone(&self.cmd_seq);
        let document_started = Arc::clone(&self.document_started);
        let pending: IframePaintCollectPending = Arc::new(std::sync::Mutex::new(None));
        Arc::new(move |script: &str| {
            let mut slot = pending.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(rx) = slot.as_ref() {
                match rx.try_recv() {
                    Ok(result) => {
                        *slot = None;
                        return result;
                    }
                    Err(TryRecvError::Empty) => {
                        return Err("iframe paint collect pending".to_string());
                    }
                    Err(TryRecvError::Disconnected) => {
                        *slot = None;
                    }
                }
            }
            let (reply_tx, reply_rx) = mpsc::channel();
            document_started.store(true, Ordering::Relaxed);
            cmd_tx
                .send(JsWorkerCommand::Execute {
                    script: script.to_string(),
                    reply: reply_tx,
                    seq: cmd_seq.fetch_add(1, Ordering::Relaxed),
                })
                .map_err(|e| e.to_string())?;
            match reply_rx.recv_timeout(COLLECT_WAIT) {
                Ok(result) => result,
                Err(_) => {
                    *slot = Some(reply_rx);
                    Err("iframe paint collect pending".to_string())
                }
            }
        })
    }

    /// 执行 ES module（含依赖注册表）。`cache_key` 语义见 [`JsExecutor::execute_module`]。
    pub fn execute_module(
        &self,
        source: &str,
        url: &str,
        cache_key: &str,
        deps: &[(String, String)],
    ) -> Result<String, String> {
        (self.module_executor)(source, url, cache_key, deps)
    }

    /// 在 JS 线程执行脚本（不经 WebView 包装）。
    pub fn execute_script_direct(&self, script: &str) -> Result<String, String> {
        (self.executor)(script)
    }

    /// t2-pb1 fix#8：有界等待执行——与 [`Self::execute_script_direct`] 同命令语义（普通
    /// FIFO 通道，保证运行在已入队异步回调 resolve 之后），但等待 reply 有上限。
    /// 页面回调积压（bilibili timer 臂级联单窗 ~16s）时 checkpoint 不阻塞 renderer 主循环：
    /// 超时即放弃本轮执行机会（滞留命令是空脚本 no-op，worker 照常消费；ready 旗标由
    /// worker 继续处理的回调重新置位，下一轮重试），主循环回到 recv 保持导航 IPC 响应。
    pub fn execute_script_direct_bounded(&self, script: &str, timeout: Duration) -> Result<String, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        // T9 返修（DF-F1）：有界等待求值同为文档载荷提交——置位首文档踪迹。
        self.document_started.store(true, Ordering::Relaxed);
        self.cmd_tx
            .send(JsWorkerCommand::Execute {
                script: script.to_string(),
                reply: reply_tx,
                seq: self.cmd_seq.fetch_add(1, Ordering::Relaxed),
            })
            .map_err(|e| e.to_string())?;
        match reply_rx.recv_timeout(timeout) {
            Ok(result) => result,
            Err(_) => Err("js worker execute wait timeout".to_string()),
        }
    }

    /// t2-pb1 fix#5：优先队列执行——页面生命周期派发（DOMContentLoaded/load、资源 settle
    /// 事件族）专用入口。worker 在命令边界优先于普通 FIFO 队列消费，使导航里程碑派发不被
    /// 脚本阶段遗留的 promise/timer 续体级联压住（bilibili 导航 15s 超时根因）。仅生命周期
    /// 派发使用；普通脚本/timer/回调仍走 FIFO 通道，相互相对顺序不变。
    pub fn execute_script_direct_priority(&self, script: &str) -> Result<String, String> {
        (self.prio_executor)(script)
    }

    /// t2-pb1 fix#12：fire-and-forget 优先提交——脚本入优先队列执行，但调用方不等待结果。
    /// 适用于全部 best-effort 派发（生命周期/资源/字体/脚本元素级事件、observer tick 等，
    /// 返回值被忽略或仅告警）：页面回调单臂可达 28-30s（bilibili 实测），即使是优先队列
    /// 同步往返，主循环也要等当前臂跑完才拿 reply，期间 Navigate IPC 饿死。reply 接收端
    /// 即刻丢弃——worker 照常执行并尝试回信（发送失败静默），入队边界与 FIFO/优先语义
    /// 与同步版完全一致（同通道提交顺序 = 执行顺序，如字体批处理先于 font settle）。
    pub fn submit_script_priority(&self, script: &str) -> Result<(), String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        drop(reply_rx);
        // T9 返修（DF-F1）：fire-and-forget 优先派发同为文档载荷提交——置位首文档踪迹。
        self.document_started.store(true, Ordering::Relaxed);
        self.prio_tx
            .send(JsWorkerCommand::Execute {
                script: script.to_string(),
                reply: reply_tx,
                seq: self.cmd_seq.fetch_add(1, Ordering::Relaxed),
            })
            .map_err(|e| e.to_string())
    }

    /// P105：普通队列 fire-and-forget 提交器（与 [`Self::submit_script_priority`]
    /// 同形，走 `cmd_tx`）。批量资源事件派发（link 分片等站点 handler 计算型负载）
    /// 由此入普通通道——prio 让给 automation eval 等交互请求，避免 30s 看门狗臂
    /// 垄断期饿死 prio FIFO 后续者；普通通道内 FIFO 原序不变。
    pub fn submit_script(&self, script: &str) -> Result<(), String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        drop(reply_rx);
        self.cmd_tx
            .send(JsWorkerCommand::Execute {
                script: script.to_string(),
                reply: reply_tx,
                seq: self.cmd_seq.fetch_add(1, Ordering::Relaxed),
            })
            .map_err(|e| e.to_string())
    }

    /// T13 R1：延迟回收提交（fire-and-forget，普通通道）——worker 在命令边界执行
    /// S3 通知与 worker trim（isolate 线程，处置工单约束 4）。跨文档命令（复位清队
    /// 存活面）：归还的是当时已 free 页，随新文档执行同样安全。
    pub fn submit_deferred_reclaim(&self, gens: u32) -> Result<(), String> {
        self.cmd_tx
            .send(JsWorkerCommand::DeferredReclaim { gens })
            .map_err(|e| e.to_string())
    }

    /// T109 G2：V8 主动压还提交（fire-and-forget，普通通道）——worker 在命令边界
    /// 执行全堆 GC（isolate 线程纪律同 [`Self::submit_deferred_reclaim`]）。仅
    /// `ZEROWEB_V8_PRESSURE_RELEASE=1` 时由触发沿（页面隐藏/主环静默）发送。
    pub fn submit_v8_pressure_release(&self, source: V8ReleaseSource) -> Result<(), String> {
        self.cmd_tx
            .send(JsWorkerCommand::V8PressureRelease { source })
            .map_err(|e| e.to_string())
    }

    /// T79 账外域仪拍：请求 V8 已用堆自报（fire-and-forget——worker 命令边界
    /// 执行 `heap_used_bytes()` 写共享槽；主线程随后读
    /// [`Self::latest_v8_heap_bytes`]，读数至多滞后一个命令队列深度）。
    pub fn request_v8_heap_probe(&self) -> Result<(), String> {
        self.cmd_tx
            .send(JsWorkerCommand::ProbeHeap {
                slot: Arc::clone(&self.heap_probe_slot),
            })
            .map_err(|e| e.to_string())
    }

    /// 最近一次 V8 已用堆读数（字节；`None` = 尚无读数——ProbeHeap 未达
    /// isolate 线程或沙箱无堆统计）。
    pub fn latest_v8_heap_bytes(&self) -> Option<u64> {
        let v = self.heap_probe_slot.load(std::sync::atomic::Ordering::Relaxed);
        (v != 0).then_some(v)
    }

    /// T108 仪拍 A：请求 V8 per-space 堆统计自报（fire-and-forget——worker 命令
    /// 边界执行 `heap_space_stats()` 写共享缓冲；主线程随后读
    /// [`Self::latest_v8_space_line`]，读数至多滞后一个命令队列深度）。仅
    /// `ZW_RENDERER_V8_SPACE_TRACE` 仪拍路径调用。
    pub(crate) fn request_v8_space_probe(&self) -> Result<(), String> {
        self.cmd_tx
            .send(JsWorkerCommand::ProbeHeapSpaces {
                out: Arc::clone(&self.v8_space_slot),
            })
            .map_err(|e| e.to_string())
    }

    /// T108 仪拍 A：最近一次 per-space stats JSON 对象体（`"key":val,…` 形式；
    /// `None` = 尚无读数——ProbeHeapSpaces 未达 isolate 线程或 QuickJS 构建）。
    pub(crate) fn latest_v8_space_line(&self) -> Option<String> {
        let buf = self
            .v8_space_slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (!buf.is_empty()).then(|| buf.clone())
    }

    /// t2-pb1 fix#15：优先通道执行 + 有界等待，超时把 reply 通道交还调用方挂起续答。
    /// 脚本已入优先队列照常执行（结果晚至）；worker 忙于长臂（bilibili timer 回调
    /// 28-30s）时调用方主循环至多等 `timeout` 即可放行导航等 IPC，回复由调用方轮询
    /// `rx` 补答。通道关闭（导航复位清队 fix#11 / worker 退出）→ `Ok(Err)`。
    pub fn execute_script_priority_deferrable(
        &self,
        script: &str,
        timeout: std::time::Duration,
    ) -> Result<Result<String, String>, mpsc::Receiver<Result<String, String>>> {
        let (reply_tx, reply_rx) = mpsc::channel();
        // T9 返修（DF-F1）：可挂起优先求值同为文档载荷提交——置位首文档踪迹。
        self.document_started.store(true, Ordering::Relaxed);
        if let Err(e) = self.prio_tx.send(JsWorkerCommand::Execute {
            script: script.to_string(),
            reply: reply_tx,
            seq: self.cmd_seq.fetch_add(1, Ordering::Relaxed),
        }) {
            return Ok(Err(format!("js worker prio send failed: {e}")));
        }
        // T8/P7：与 [`Self::execute_script_priority_bounded`] 同一唤醒义务——分派环
        // 空闲时阻塞在普通通道 `recv_timeout(WORKER_IDLE_POLL)`，优先命令到达不会
        // 中断该等待（std mpsc 无跨通道 select）。CDP evaluate 串行负载下每次求值
        // 都等满 50ms 量子（headless 实测 RTT 恒定 ~51ms，本仓 mux slow conn step
        // 54–75ms 同源）；令牌即时唤醒，picked 时 no-op，见 `JsWorkerCommand::WakePrio`。
        let _ = self.cmd_tx.send(JsWorkerCommand::WakePrio);
        match reply_rx.recv_timeout(timeout) {
            Ok(result) => Ok(result),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(reply_rx),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Ok(Err("js worker dropped reply".to_string())),
        }
    }

    /// M3-S1a：优先队列 fire-and-forget 提交器（worker 宿主事件派发用，见
    /// [`PrioritySubmitter`]）——克隆发送端 + 代际序号源，供 worker_host 宿主线程
    /// 持有（`&RendererJsWorker` 借用不可跨线程常驻）。
    pub fn priority_submitter(&self) -> PrioritySubmitter {
        PrioritySubmitter {
            prio_tx: self.prio_tx.clone(),
            cmd_seq: Arc::clone(&self.cmd_seq),
            document_started: Arc::clone(&self.document_started),
        }
    }

    /// 注入真实视口尺寸提示（shim `innerWidth/innerHeight` 缺省 1280x800 的校正源；
    /// renderer 启动与 `SetViewport` 时各发一次，worker 在快照换代后按需校正）。
    pub fn set_viewport_hint(&self, width: u32, height: u32) {
        let _ = self.cmd_tx.send(JsWorkerCommand::SetViewportHint { width, height });
    }

    /// S11：宿主媒体上下文 cell（`SetColorScheme`/`SetMediaType`/`SetViewport` 更新，
    /// `__zw_match_media` 求值消费）。
    pub fn media_ctx(&self) -> Arc<std::sync::Mutex<zero_css_parser::media_query::MediaContext>> {
        Arc::clone(&self.media_ctx)
    }

    /// S14：fetch 观测队列句柄（runtime 持同 Arc；观测 handler 包装经此推入）。
    pub fn fetch_observed_queue(&self) -> Arc<std::sync::Mutex<Vec<FetchObservedRecord>>> {
        Arc::clone(&self.fetch_observed)
    }

    /// BG-03 M2-S1：page fetch 在途登记句柄（fetch 观测包装进出时增减；Reset 臂 drain）。
    pub fn page_fetch_inflight_registry(&self) -> Arc<std::sync::Mutex<HashMap<String, usize>>> {
        Arc::clone(&self.page_fetch_inflight)
    }

    /// DC-2/M3：帧驱动 rAF 是否有挂起回调（shim `__zw_raf_interest` 回报；主循环节拍泵门控，
    /// 无注册 rAF 恒 false）。
    pub fn raf_interest(&self) -> bool {
        self.raf_interest.load(Ordering::Relaxed) > 0
    }

    /// T104 G2 返修 DF-1/DF-R1：最近 `window` 内是否有页面脚本执行（脚本执行臂
    /// acquire/Drop 双点刷新的 recency 窗读）。runtime 主环 idle trim busy 面的 worker
    /// 侧活动沿：isolate 只在脚本执行臂推进（`Execute`/`ExecuteModule` 主体与
    /// `ResolveAsyncCallback` 的定时器/fetch/promise 续体求值），稳态活跃页
    /// （setInterval/DOM 变更/fetch 回调驱动）的每次 isolate 推进均刷新时刻戳——busy()
    /// 据此重锚静默计时，「连续无活动达 D」为确定性判据，防活跃期误 trim（DF-R1：
    /// 首版执行中旗标是 16ms 采样下的瞬态脉冲读，稀疏定时器页窗锚定概率≈占空比）。
    pub fn script_activity_recent(&self, window: Duration) -> bool {
        script_activity_stamp_within(
            self.script_last_activity_ms.load(Ordering::Relaxed),
            window,
            crate::runtime::automation_trace_epoch_ms() as u64,
        )
    }

    /// S14：原子取出 fetch 观测记录（`(phase, seq, url, method, status)`），供 runtime 主
    /// 循环转发 browser/headless（`Network.*` 事件源）。
    pub fn take_fetch_observed(&self) -> Vec<FetchObservedRecord> {
        self.fetch_observed
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default()
    }

    /// R-baidu2/P3：推入一条未捕获脚本错误（页面脚本执行失败时由 page_scripts 调用）。
    pub fn push_script_error(&self, params: zero_protocol::message::ScriptErrorParams) {
        if let Ok(mut q) = self.script_errors.lock() {
            q.push(params);
        }
    }

    /// R-baidu2/P3：原子取出未捕获脚本错误，供 runtime 主循环转发 browser/headless
    /// （`Runtime.exceptionThrown` 事件源）。
    pub fn take_script_errors(&self) -> Vec<zero_protocol::message::ScriptErrorParams> {
        self.script_errors
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default()
    }

    /// S11：原子取出 page console 输出（`(level, text, args_json)`），供 runtime 主循环
    /// 转发 browser/headless（`Runtime.consoleAPICalled` 事件源）。
    pub fn take_console_logs(&self) -> Vec<(String, String, String)> {
        self.console_logs
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default()
    }

    /// S16：原子取出 document.write 落定信号数（本 tick 内 close() 次数），供 runtime
    /// 主循环转发 browser/headless（`Page.loadEventFired` 族重发事件源）。
    pub fn take_document_write_settled(&self) -> usize {
        self.doc_write_settled
            .lock()
            .map(|mut q| {
                let n = q.len();
                q.clear();
                n
            })
            .unwrap_or(0)
    }

    /// P9-9/R5107：更新当前外部样式表文本（webview `cached_css`，runtime 同步咽喉推入）。
    /// 不立即下发——由下一次 `set_dom_snapshot` 钉版随命令进 worker（快照/同批脚本
    /// 读到一致版本；无快照则无 gCS 新代，无需独立命令）。
    pub fn set_external_css(&self, css: &str) {
        if let Ok(mut slot) = self.external_css.lock()
            && slot.as_str() != css
        {
            *slot = css.to_string();
            self.external_css_rev.fetch_add(1, Ordering::Release);
        }
    }

    /// 当前外部 CSS 的钉版快照（发送时读，进 SetDomSnapshot 命令）。
    fn pinned_external_css(&self) -> std::sync::Arc<str> {
        self.external_css
            .lock()
            .map(|css| -> std::sync::Arc<str> { Arc::from(css.as_str()) })
            .unwrap_or_default()
    }

    /// 外部 CSS 钉版 + 版本号（版本与钉版内容同锁读取）。
    fn pin_external_css(&self) -> (std::sync::Arc<str>, u64) {
        match self.external_css.lock() {
            Ok(css) => (Arc::from(css.as_str()), self.external_css_rev.load(Ordering::Acquire)),
            Err(_) => (Arc::default(), self.external_css_rev.load(Ordering::Acquire)),
        }
    }

    /// 外链样式条目钉版 + 版本号（版本与钉版内容同锁读取）。
    fn pin_external_css_entries(&self) -> (std::sync::Arc<Vec<(String, String)>>, u64) {
        match self.external_css_entries.lock() {
            Ok(entries) => (
                std::sync::Arc::new(entries.clone()),
                self.external_css_entries_rev.load(Ordering::Acquire),
            ),
            Err(_) => (
                std::sync::Arc::default(),
                self.external_css_entries_rev.load(Ordering::Acquire),
            ),
        }
    }

    /// s177：更新当前外链结构化条目（webview `external_css_entries`，runtime 同步
    /// 咽喉推入，与 [`Self::set_external_css`] 同点）。不立即下发——由下一次
    /// `set_dom_snapshot` 钉版随命令进 worker。空表 = 清空（快照臂回落 blob 通道）。
    pub fn set_external_css_entries(&self, entries: Vec<(String, String)>) {
        if let Ok(mut slot) = self.external_css_entries.lock()
            && *slot != entries
        {
            *slot = entries;
            self.external_css_entries_rev.fetch_add(1, Ordering::Release);
        }
    }

    /// 当前外链条目的钉版快照（发送时读，进 SetDomSnapshot 命令）。
    fn pinned_external_css_entries(&self) -> std::sync::Arc<Vec<(String, String)>> {
        self.external_css_entries
            .lock()
            .map(|entries| std::sync::Arc::new(entries.clone()))
            .unwrap_or_default()
    }

    /// 脚本执行前更新 DOM HTML 快照与页面 URL。
    pub fn set_dom_snapshot(&self, html: &str, url: &str) {
        // T9（perf-mem M2b）：首文档快照免 reply 等待。worker 冷启动（QuickJS context +
        // shim eval）尚未完成时，等待会把启动全程串行进导航关键路径（冷启动探针实测
        // ~70ms）。快照先于后续优先派发的次序不变式由 worker 端 r2946 快照屏障保证
        // （普通队列 FIFO + 优先命令屏障扫描），reply 等待本身即为「worker 忙臂时超时
        // 放行」的 best-effort 惯用法；首文档无旧页回调积压，屏障不变式已足够。
        let first_document = !self.document_started.swap(true, Ordering::Relaxed);
        // 同快照去重：上一提交已应用到 worker 且 html/url/外部 CSS 版本均未变时直接
        // 返回，避免空闲帧发布/observer tick 每帧重发全量 HTML 并同步等待回执
        // （页面回调长臂时白等 250-500ms）。仅当 worker 侧 dom_html 已是同一内容
        //（快照已落地）才跳过，未落地/超时窗仍照常提交。
        let css_rev = self.external_css_rev.load(Ordering::Acquire);
        let entries_rev = self.external_css_entries_rev.load(Ordering::Acquire);
        let snapshot_applied = self
            .dom_html
            .try_lock()
            .map(|current| current.as_str() == html)
            .unwrap_or(false);
        if snapshot_applied {
            let last = self.last_dom_snapshot.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(last) = last.as_ref()
                && last.url == url
                && last.external_css_rev == css_rev
                && last.external_css_entries_rev == entries_rev
            {
                return;
            }
        }
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        let (external_css, external_css_rev) = self.pin_external_css();
        let (external_css_entries, external_css_entries_rev) = self.pin_external_css_entries();
        if self
            .cmd_tx
            .send(JsWorkerCommand::SetDomSnapshot {
                html: html.to_string(),
                url: url.to_string(),
                external_css,
                external_css_entries,
                reply: Some(reply_tx),
                seq: self.cmd_seq.fetch_add(1, Ordering::Relaxed),
            })
            .is_err()
        {
            return;
        }
        self.record_dom_snapshot(url, external_css_rev, external_css_entries_rev);
        // t2-pb1 fix#21：有界等待快照应用——后续优先通道派发（fix#12 生命周期
        // fire-and-forget）依赖快照已生效：body onload 反射按页 URL 去重，抢跑一次
        // （快照尚在普通通道、worker 忙于 bootstrap/旧臂）即整页反射被去重丢弃，
        // <body onload> 永不触发（r2946 单测实证；无脚本页生产窗口同源）。同
        // reset_document_state 的有界等待惯用法；worker 忙臂时超时放行不阻塞导航，
        // 此时快照已排普通队列，后续普通往返天然保持先快照后脚本的顺序。
        //
        // T36 双审 DF2 补偿：复位滞留（pending 槽在，即忙臂未被 5ms 复位等待吸收）
        // 时确认等待扩至 500ms——旧码 250ms 复位等待顺带预烧忙臂，本窗覆盖带达
        // A ≤ f+500ms；缩界后靠本扩窗恢复原覆盖面（忙臂 A ≤ f+500ms 内确认必达，
        // body-onload 反射不被抢跑）。回信到达即提前返回，已覆盖场景等待不变；
        // 超带（A > f+500ms）超时放行，与旧码同边界。
        if !first_document {
            let reset_pending = self
                .pending_document_reset
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some();
            let wait = if reset_pending {
                std::time::Duration::from_millis(500)
            } else {
                std::time::Duration::from_millis(250)
            };
            let _ = reply_rx.recv_timeout(wait);
        }
    }

    /// 记录最近一次提交给 worker 的 DOM 快照身份。
    fn record_dom_snapshot(&self, url: &str, external_css_rev: u64, external_css_entries_rev: u64) {
        if let Ok(mut slot) = self.last_dom_snapshot.lock() {
            *slot = Some(DomSnapshotIdentity {
                url: url.to_string(),
                external_css_rev,
                external_css_entries_rev,
            });
        }
    }

    /// t2-pb1 fix#9：优先通道快照——与 [`Self::set_dom_snapshot`] 同命令，入优先队列。
    /// 供自动化求值路径与 `execute_script_direct_priority` 成对使用（同通道 FIFO 保持
    /// 快照先于执行的顺序），使宿主求值不被页面回调积压（普通队列）挡住。
    ///
    /// 快照内容（html/url/外部样式版本）与最近一次已提交快照一致时跳过下发：worker 侧
    /// DOM 已是同一文档态（上一帧发布或上一事件已应用），每次 mousedown/mouseup/click
    /// 重复全量重装 DOM 会把普通链接点击拖到数百毫秒至秒级（对齐主流浏览器即时响应）。
    pub fn set_dom_snapshot_priority(&self, html: &str, url: &str) {
        // T9（perf-mem M2b）：优先通道快照同为文档提交——置位首文档踪迹（fire-and-forget
        // 通道本无 reply 等待可跳）。
        self.document_started.store(true, Ordering::Relaxed);
        let css_guard = self.external_css.lock().unwrap_or_else(|e| e.into_inner());
        let entries_guard = self.external_css_entries.lock().unwrap_or_else(|e| e.into_inner());
        let css_rev = self.external_css_rev.load(Ordering::Acquire);
        let entries_rev = self.external_css_entries_rev.load(Ordering::Acquire);
        let snapshot_applied = self
            .dom_html
            .try_lock()
            .map(|current| current.as_str() == html)
            .unwrap_or(false);
        {
            let last = self.last_dom_snapshot.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(last) = last.as_ref()
                && snapshot_applied
                && last.url == url
                && last.external_css_rev == css_rev
                && last.external_css_entries_rev == entries_rev
            {
                return;
            }
        }
        let external_css: std::sync::Arc<str> = Arc::from(css_guard.as_str());
        let external_css_entries = std::sync::Arc::new(entries_guard.clone());
        drop(css_guard);
        drop(entries_guard);
        let _ = self.prio_tx.send(JsWorkerCommand::SetDomSnapshot {
            html: html.to_string(),
            url: url.to_string(),
            external_css,
            external_css_entries,
            reply: None,
            seq: self.cmd_seq.fetch_add(1, Ordering::Relaxed),
        });
        self.record_dom_snapshot(url, css_rev, entries_rev);
    }

    /// t-g2b R4：组装自动化求值的提交时快照（html/url + 外部 CSS 钉版）——与
    /// [`Self::set_dom_snapshot`] 同源钉版语义，交 [`Self::execute_automation_eval`]
    /// 族随命令原子进 worker。
    pub fn automation_eval_snapshot(&self, html: &str, url: &str) -> AutomationEvalSnapshot {
        AutomationEvalSnapshot {
            html: html.to_string(),
            url: url.to_string(),
            external_css: self.pinned_external_css(),
            external_css_entries: self.pinned_external_css_entries(),
        }
    }

    /// t-g2b R4：自动化求值可挂起形态——AutomationEval 原子命令入独立通道（worker
    /// 分派环在屏障 drain 之前最先检查，不被快照屏障臂链 stash 饿死；p64 定谳），
    /// 有界等待超时把 reply 通道交还调用方挂起续答（语义同
    /// [`Self::execute_script_priority_deferrable`]）。交互路径的 prio 对不经此入口。
    pub fn execute_automation_eval_deferrable(
        &self,
        script: &str,
        snapshot: Option<AutomationEvalSnapshot>,
        timeout: std::time::Duration,
    ) -> Result<Result<String, String>, mpsc::Receiver<Result<String, String>>> {
        let (reply_tx, reply_rx) = mpsc::channel();
        // 文档载荷提交——置位首文档踪迹（T9 返修 DF-F1 同款）。
        self.document_started.store(true, Ordering::Relaxed);
        if let Err(e) = self.automation_tx.send(JsWorkerCommand::AutomationEval {
            snapshot,
            script: script.to_string(),
            reply: reply_tx,
            seq: self.cmd_seq.fetch_add(1, Ordering::Relaxed),
        }) {
            return Ok(Err(format!("js worker automation send failed: {e}")));
        }
        // T8/P7 同款唤醒义务：分派环空闲时阻塞在普通通道 recv_timeout，独立通道
        // 到达不会中断该等待——令牌经普通通道即时唤醒（picked 即 no-op 丢弃）。
        let _ = self.cmd_tx.send(JsWorkerCommand::WakePrio);
        match reply_rx.recv_timeout(timeout) {
            Ok(result) => Ok(result),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(reply_rx),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Ok(Err("js worker dropped reply".to_string())),
        }
    }

    /// t-g2b R4：自动化求值同步形态——独立通道提交后阻塞等待（超时面与
    /// [`Self::execute_script_direct_priority`] 同：TAB_JS_CHANNEL_TIMEOUT 内未答
    /// 即错误返回，脚本仍会在 worker 执行、结果晚至丢弃）。
    pub fn execute_automation_eval(
        &self,
        script: &str,
        snapshot: Option<AutomationEvalSnapshot>,
    ) -> Result<String, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.document_started.store(true, Ordering::Relaxed);
        self.automation_tx
            .send(JsWorkerCommand::AutomationEval {
                snapshot,
                script: script.to_string(),
                reply: reply_tx,
                seq: self.cmd_seq.fetch_add(1, Ordering::Relaxed),
            })
            .map_err(|e| format!("js worker automation send failed: {e}"))?;
        let _ = self.cmd_tx.send(JsWorkerCommand::WakePrio);
        reply_rx
            .recv_timeout(TAB_JS_CHANNEL_TIMEOUT)
            .map_err(|e| e.to_string())?
    }

    /// 清除前一 document 留下的异步页面状态。
    ///
    /// renderer 保持同一个 JS worker，但导航不能让旧 document 的 timer、DOM mutation 或
    /// deferred navigation 在新 document 中继续执行。
    pub fn reset_document_state(&self) {
        self.caret_glyphs.replace(Vec::new());
        if let Ok(mut mutations) = self.mutations.lock() {
            mutations.clear();
        }
        // 文档复位后 worker 侧 DOM 由新文档快照重建——快照去重缓存失效。
        if let Ok(mut snapshot) = self.last_dom_snapshot.lock() {
            *snapshot = None;
        }
        // R-baidu3：drain 代际递增——查询视图增量链（query_view_entry prev_base）
        // 只在本批（无 drain）内成立。
        zero_engine::js_dom_bridge::bump_mut_drain_gen();
        if let Ok(mut loads) = self.font_loads.lock() {
            loads.clear();
        }
        if let Ok(mut navigations) = self.navigations.lock() {
            navigations.clear();
        }
        if let Ok(mut focus_changes) = self.focus_changes.lock() {
            focus_changes.clear();
        }
        // slice18（site-compat baidu 建议链 /sugrec）：handle→selector 表同为文档域状态——
        // handle/listener store 随导航销毁重建，陈旧条目使宿主元素事件反查
        //（`__zw_handle_for_selector`）命中上一文档的死 handle 键 → onload IDL 静默不达。
        // webview 侧同表文档换代即清（`publish_forward_handle_map(None)`），此处补齐。
        // https://html.spec.whatwg.org/multipage/browsers.html#navigate
        if let Ok(mut map) = self.handle_selector_map.lock() {
            map.clear();
        }
        // P9-9 返修（DEF-1）：external_css 槽同为文档域状态——旧页外部 CSS 跨导航残留
        // 会在「复位后、下一次 sync_cached_html_from_webview 覆盖前」的窗口被新文档 gCS
        // 读到。镜像 runtime 侧 cached_css 复位，于此共享复位路径统一清空。
        self.set_external_css("");
        // s177：条目槽同域文档状态——镜像清空（旧页条目跨导航残留会在「复位后、
        // 下一次 sync 覆盖前」窗口被新文档 gCS 读到；空表快照臂回落 blob 通道）。
        self.set_external_css_entries(Vec::new());
        self.async_callbacks_ready.store(false, Ordering::Release);
        // T9（perf-mem M2b）：首命令前跳过 worker 复位往返。worker 线程启动即建 QuickJS
        // context + 全量装 shim（工厂新态），尚无任何页面载荷命令可清；照发
        // ResetDocumentState 会让主线程在 250ms 有界窗内空等 worker 启动完成（冷启动探针
        // 实测 ~91ms，恰覆盖启动全程），worker 臂再重复 reset_context + shim 重装
        // （~21ms）。首文档即用启动 context，与复位臂重建后的新全局对象同构：
        // https://html.spec.whatwg.org/multipage/browsing-the-web.html#navigate
        // （cross-document navigation creates a new global object——首文档无旧全局可弃）。
        // 文档域副作用（external_css / async_callbacks_ready / 各队列清空）已在上方主侧
        // 完成；复位命令本臂的 worker 侧清队对空队列是 no-op。Execute 族/ExecuteModule/
        // 快照任一入口提交即置 `document_started`（置位面 10 处见字段文档，含首文档前
        // 的 automation Evaluate 与 SetViewport/SetVisibility 类交互求值）→ 复位照走
        // 真臂，宿主求值残留不被本跳过路径放过。
        if !self.document_started.load(Ordering::Relaxed) {
            tracing::debug!("first-document worker reset skipped (factory-fresh context)");
            return;
        }
        // t2-pb1 fix#11：复位命令走优先队列（跳过页面回调积压；同通道 FIFO 保证新文档
        // 的优先命令排在其后）+ 有界等待——页面回调饱和 / 单臂 30s 级（bilibili timer
        // 实测）时同步 reply 等待曾把导航初始化整体挂住（二跳 ERR_FAILED 根因链末级）。
        // 超时放弃等待：复位命令滞留优先队列照常执行（worker 端清队 + reset_context），
        // 主循环继续导航流程（新文档取回/解析不依赖 worker）。
        //
        // T36/H3（perf-mem-20261023）：250ms 界本身成为热窗导航派发主成本——worker 忙臂
        // 典型 ~139ms（cnblogs 旧页 timer/promise 回调）小于界，同步等待整段吞臂：热 P0
        // 中位 143.6ms（reset_ms 139.7ms 占 97%）、冷 69.8ms（reset_ms 65.9ms 占 94%），
        // 12/12 launch 逐样本一致。该等待不承载复位自身的排序与正确性：复位命令已按
        // FIFO 排在新文档优先命令之前，滞留臂语义由 deferred-settle 全权兜底（下方 else
        // 臂；t3 返修 D1 封门 + t8 返修 defect-r1 D1 worker 侧清队，qq-20261016-r1 生产
        // 验证）。故界缩至 5ms：worker 空闲/短臂仍几乎必然内联落定（拾取 µs 级，冷窗
        // 快路径保持），忙臂 5ms 即放行导航，热窗只承担固定 5ms 而非整臂。
        //
        // T36 双审 DF2（perf-mem-20261023）：旧 250ms 等待在忙臂 A > 250ms 时顺带预烧
        // 忙臂，使 fix#21 快照确认窗（250ms 自快照提交起算）覆盖带达 A ≤ f+500ms；缩至
        // 5ms 后收窄到 A ≤ f+255ms——带内（臂 0.3-0.6s 旧页 → 无脚本 onload 新页）
        // body-onload 反射会被优先通道生命周期派发抢跑丢弃（fix#21 机制）。补偿：复位
        // 滞留（pending 槽在）期间 `set_dom_snapshot` 确认等待扩至 500ms（= 旧码
        // 「复位等待 min(A,250) + 确认 250」最坏总预算），恢复原覆盖面且不恢复复位阻塞；
        // 确认回信到达即提前返回，已覆盖场景等待不变。
        let (reply_tx, reply_rx) = mpsc::channel();
        if self
            .prio_tx
            .send(JsWorkerCommand::ResetDocumentState {
                reply: reply_tx,
                seq: self.cmd_seq.fetch_add(1, Ordering::Relaxed),
            })
            .is_ok()
        {
            if reply_rx.recv_timeout(Duration::from_millis(5)).is_ok() {
                // worker 空闲/短臂：复位已在本等待窗内消费——落定，清掉更早滞留的
                // pending（若有；其 reply 发送端已随 stash 替换丢弃，worker 端
                // `let _ = reply.send` 静默失败，无碍）。
                *self.pending_document_reset.lock().unwrap_or_else(|e| e.into_inner()) = None;
            } else {
                // t2-pb1 fix#11 惯用法：worker 忙长臂时超时放行，复位命令滞留优先队列
                // 照常执行。t3 返修 D1（qq-20261016-r1）：滞留窗内「复位尚未落定」——
                // 当前臂早于导航，其后续 mutation 推入全属旧文档；receiver 留槽，
                // `document_reset_settled` 据此让 drain 门封臂（worker 侧 Reset 臂清队
                // 后回信，槽内 receiver 就绪即自动落定）。
                *self.pending_document_reset.lock().unwrap_or_else(|e| e.into_inner()) = Some(reply_rx);
            }
        }
    }

    /// t3 返修 D1（qq-20261016-r1）：最近一次导航复位是否已被 worker 消费（落定）。
    ///
    /// 排队中的 `ResetDocumentState` 未消费 ⇒ worker 正跑导航前的旧臂 ⇒ mutation 队列
    /// 现有内容与其后直到复位臂为止的一切推入全属**旧文档**（`DomMutation` 只带 selector
    /// 无文档代际，apply 进新 `cached_html` 即跨文档污染）。落定信号 = worker 侧复位臂
    /// 执行（先清队列再回信，t8 返修 defect-r1 D1 清队语义）后 reply 可读；此刻起队列
    /// 只可能再收到新文档 mutation。
    pub(crate) fn document_reset_settled(&self) -> bool {
        let mut pending = self.pending_document_reset.lock().unwrap_or_else(|e| e.into_inner());
        let Some(rx) = pending.as_ref() else {
            return true;
        };
        match rx.try_recv() {
            Ok(_) | Err(mpsc::TryRecvError::Disconnected) => {
                *pending = None;
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
        }
    }

    /// 脚本执行期间记录的 DOM 变更（由 `__zw_*` 回调写入）。
    pub fn mutations(&self) -> Arc<std::sync::Mutex<Vec<DomMutation>>> {
        Arc::clone(&self.mutations)
    }

    /// 缺陷2（M3）：把一批即将 apply 的 mutations append 进历史收件箱（宿主主线程调用）。
    ///
    /// R100 宿主半边：生产 apply（`apply_recorded_mutations`）drain 后当前批清空，worker
    /// 线程 handle 属性读回落依赖 MUTATION_HISTORY——thread_local 只在 worker 线程可见，
    /// 本收件箱是主线程 → worker 线程的搬运桥（worker 侧消费见 engine
    /// `sync_mutation_history_inbox`）。装配序（part46/48 钉①镜像）：drain → append 本方法
    /// → apply。
    pub fn append_applied_mutation_history(&self, batch: &[DomMutation]) {
        self.history_inbox
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend(batch.iter().cloned());
    }

    /// 清空 DOM 变更队列并递增 drain 代际——「脚本执行前归账清零」的统一入口
    /// （`drain ⇒ bump_mut_drain_gen` 不变式，PR #33 返修确立、R-baidu3
    /// `reset_document_state` 同款）：查询视图增量链（callbacks.rs `prev_base` /
    /// VIEW_DOC_CACHE）以「队列只增长 + drain 代际未变」为前提，旁路 bump 的
    /// clear 会让缓存的 `key.count` 与实际队列脱钩——automation eval 竞窗实测
    /// renderer panic（siteopt t2-pb3nm 集成验收，`mut_guard[prev_count..count]`
    /// 越界）。凡要清队列一律走本方法，禁止直接 `.lock().clear()`。
    pub fn clear_mutations_fresh(&self) {
        // 中毒锁强制清（into_inner）——与被替换调用点原语义一致（PR #77 审查 D3）：
        // 毒锁跳过 clear 会让残留 mutations 被 drain 后 apply 到错误页。
        self.mutations.lock().unwrap_or_else(|e| e.into_inner()).clear();
        zero_engine::js_dom_bridge::bump_mut_drain_gen();
    }

    /// R2949 FontFace.load() 请求队列句柄——`__zw_load_font` 回调（worker 线程）push，renderer 主循环
    /// drain 后处理（fetch_get 字节 + load_font/register/set_resolver + async_resolver.resolve）。
    pub fn pending_font_loads(&self) -> Arc<std::sync::Mutex<Vec<zero_engine::FontLoadRequest>>> {
        Arc::clone(&self.font_loads)
    }

    /// R3058 JS 跨文档导航请求队列句柄——`__zw_request_navigate` 回调（worker 线程）push，renderer
    /// 主循环 drain 后 handle_navigate（fetch 新文档 + 重载）。
    pub fn pending_navigations(&self) -> Arc<std::sync::Mutex<Vec<String>>> {
        Arc::clone(&self.navigations)
    }

    /// T5/P10 页面 history 遍历请求队列句柄——`__zw_request_history_traverse` 回调（worker 线程）
    /// push，renderer 主循环 drain 后 `HistoryTraverse` IPC 发主进程 shell 栈提交遍历。
    pub fn pending_history_traverses(&self) -> Arc<std::sync::Mutex<Vec<i32>>> {
        Arc::clone(&self.history_traverses)
    }

    /// R3254-M7'：页面 JS `focus()`/`blur()` 变更队列句柄——主线程 drain 后同步焦点状态。
    pub fn focus_changes(&self) -> Arc<std::sync::Mutex<Vec<Option<String>>>> {
        Arc::clone(&self.focus_changes)
    }

    /// P1a gBCR：共享 layout-rect snapshot 句柄——renderer 主循环 render 后经
    /// `fill_layout_rect_snapshot` 填充，js_worker 的 RectBridge handler 读取。
    pub fn rect_snapshot(&self) -> LayoutRectSnapshot {
        Arc::clone(&self.rect_snapshot)
    }

    /// k217：scrollable-overflow snapshot getter——runtime render 后
    /// `fill_scroll_overflow_snapshot` 填充（scrollWidth/Height 真值面）。
    pub fn scroll_overflow_snapshot(&self) -> zero_engine::ScrollOverflowSnapshot {
        Arc::clone(&self.scroll_overflow_snapshot)
    }

    /// M3-S1c patch Register lazy rect 查询句柄——与 js_worker RectBridge 同一真相源
    ///（fresh-parse `dom_html` → NodeId → 查 `rect_snapshot`；`make_dom_html_rect_handler`
    /// 同款语义）。每次调用构造新 handler（三 Arc clone，轻量）。
    pub fn rect_lookup_handler(&self) -> zero_engine::RectLookupHandler {
        zero_engine::make_dom_html_rect_handler(
            Arc::clone(&self.dom_html),
            Arc::clone(&self.rect_snapshot),
            Arc::clone(&self.handle_selector_map),
        )
    }

    /// P1a gBCR path A：持久 handle→唯一选择器映射句柄——生产 apply 路径
    /// （`page_scripts::apply_recorded_mutations`）merge 进此 map，js_worker 的 RectBridge
    /// handler 读它解析 handle-identity（`__n{n}`，createElement 元素）。
    pub fn handle_selector_map(&self) -> HandleSelectorMap {
        Arc::clone(&self.handle_selector_map)
    }

    /// P1a elementFromPoint：共享 hit-test 缓存槽句柄——renderer 主循环 render 后 swap 最新
    /// `Arc<HitTestCache>`，js_worker 的 `ElementFromPointBridge` 读它求 `(x,y)` 命中元素。
    pub fn element_from_point_cache(&self) -> ElementFromPointCache {
        Arc::clone(&self.element_from_point_cache)
    }

    /// 返回异步回调 resolver（P1b S1）。克隆供跨线程异步完成方（fetch host / 定时器）持有，
    /// `resolver.resolve(id, result)` 经 cmd channel marshal 回 JS worker 线程，由 worker 调
    /// `sandbox.resolve_async_callback` resolve 对应 Promise。
    #[allow(dead_code)] // 未来 setTimeout / MutationObserver 跨线程完成方消费（S5/S2）。
    pub fn async_resolver(&self) -> AsyncResolver {
        let tx = Arc::new(std::sync::Mutex::new(self.cmd_tx.clone()));
        AsyncResolver::new(move |id, result| {
            let _ = tx.lock().unwrap().send(JsWorkerCommand::ResolveAsyncCallback {
                id: id.to_string(),
                result: result.to_string(),
            });
        })
    }

    /// 领取一次已就绪异步回调的 microtask checkpoint 执行机会。
    ///
    /// JS worker 仅在实际处理 `ResolveAsyncCallback` 后置位，避免 renderer 在空闲时反复
    /// 编译空脚本。worker 串行执行命令，因此 checkpoint 执行期间新处理的回调会重新置位。
    pub fn take_pending_async_callbacks(&self) -> bool {
        self.async_callbacks_ready.swap(false, Ordering::AcqRel)
    }

    /// 异步回调是否已就绪。只读，不消费 drain 旗标。
    pub fn has_pending_async_callbacks(&self) -> bool {
        self.async_callbacks_ready.load(Ordering::Acquire)
    }

    #[cfg(test)]
    pub fn execution_count_for_test(&self) -> u64 {
        self.execution_count.load(Ordering::Acquire)
    }

    /// P1b S3：注入 fetch handler（renderer 在 WebView 初始化后调用；测试用合成实现）。
    /// `__zw_fetch` 回调读此 handler 抓取后 resolve Promise。
    pub fn set_fetch_handler(&self, handler: FetchHandler) {
        let _ = self.cmd_tx.send(JsWorkerCommand::SetFetchHandler { handler });
    }

    /// t8k：注入 WebSocket 宿主工厂（renderer 启动后调用）。factory 消费 bridge 的
    /// emitter 造生产宿主（[`zero_engine::ws_bridge::default_net_ws_host`] 或测试合成实现）。
    pub fn set_ws_handler(&self, factory: zero_engine::ws_bridge::WsHostFactory) {
        let _ = self.cmd_tx.send(JsWorkerCommand::SetWsHandler { factory });
    }

    /// media-playback M2c 后续：注入播放器注册表（renderer 主循环 WebView 初始化后调用；
    /// worker 注册 `__zwVideoBridge` 宿主桥——镜像 browser tab_js_worker，多进程路径
    /// 与 tabworker 路径的媒体播放真值面一致）。
    pub fn set_video_players(
        &self,
        registry: std::sync::Arc<std::sync::Mutex<zero_webview::video_registry::VideoPlayerRegistry>>,
        pump_clock: Option<std::sync::Arc<std::sync::atomic::AtomicU64>>,
    ) {
        let _ = self
            .cmd_tx
            .send(JsWorkerCommand::SetVideoPlayers { registry, pump_clock });
    }

    /// media-audio M3：注入 Web Audio 注册表（镜像 browser tab_js_worker 同名方法；
    /// worker 注册 `__zwWA*` 宿主桥——多进程路径 AudioContext 最小面 NullSink 可观测）。
    pub fn set_webaudio(
        &self,
        registry: std::sync::Arc<std::sync::Mutex<zero_webview::webaudio_registry::WebAudioRegistry>>,
    ) {
        let _ = self.cmd_tx.send(JsWorkerCommand::SetWebAudio { registry });
    }

    pub fn dispatch_indexed_db_connection_event(
        &self,
        connection_id: u64,
        old_version: u64,
        new_version: Option<u64>,
    ) -> Result<(), String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.cmd_tx
            .send(JsWorkerCommand::DispatchIndexedDbConnectionEvent {
                connection_id,
                old_version,
                new_version,
                reply: reply_tx,
            })
            .map_err(|error| error.to_string())?;
        reply_rx
            .recv_timeout(TAB_JS_CHANNEL_TIMEOUT)
            .map_err(|error| error.to_string())?
    }

    /// 关闭 JS 线程。
    pub fn shutdown(&mut self) {
        let _ = self.cmd_tx.send(JsWorkerCommand::Shutdown);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for RendererJsWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// js-dom R386：worker 沙箱装原生 DOM 绑定（[`js_worker_main`] bootstrap 调用）。
///
/// 经 `Sandbox::install_native_bindings*` escape-hatch 进入持久 Context 安装
/// `dom_bindings`/`quickjs_dom_bindings`（与 webview `install_native_dom_bindings` 同一
/// 生产路径形态）。worker 无 live Document，从 `dom_html` 快照 re-parse——后续快照换代
/// 由 [`refresh_worker_native_dom_source`] 刷新 DOM 源（与 tab_js_worker 镜像）。
fn install_worker_native_dom_bindings(
    sandbox: &mut dyn zero_script_sandbox::Sandbox,
    dom_html: &std::sync::Mutex<String>,
) {
    let html = dom_html.lock().map(|s| s.clone()).unwrap_or_default();
    #[cfg(feature = "v8")]
    {
        let installed = sandbox.install_native_bindings(Box::new(move |scope, ctx| {
            zero_engine::dom_bindings::install_dom_bindings_from_html(scope, ctx, &html);
        }));
        if !installed {
            tracing::debug!("renderer worker: native DOM bindings install unavailable (non-persistent context)");
        }
    }
    #[cfg(all(feature = "quickjs", not(feature = "v8")))]
    {
        let installed = sandbox.install_native_bindings_quickjs(Box::new(move |ctx| {
            zero_engine::quickjs_dom_bindings::install_dom_bindings_quickjs_from_html(ctx, &html);
        }));
        if !installed {
            tracing::debug!("renderer worker: QuickJS native DOM bindings install unavailable");
        }
    }
}

/// js-dom R386：快照换代刷新 worker 原生绑定的 DOM 源（`SetDomSnapshot`/`ResetDocumentState`
/// 消费方调用；镜像 tab_js_worker 同名 helper）。
///
/// 同代际（绑定全局已装）走 refresh-only 快路径（仅换 DOM 源，**不重跑全局注册**——
/// quickjs 全量 install 会重挂 `globalThis.Event` 等 JS 胶水构造器覆盖 shim 同名全局，
/// shim `_dispatchWithBubble` 读 native 实例缺失的 `_defaultPrevented` 恒 true →
/// form.reset() 的 preventDefault 失效；R386 renderer 测试实证）。跨代际
/// （`reset_context` 后 context 重建、全局工厂丢失）重新全量 install。
fn refresh_worker_native_dom_source(
    sandbox: &mut dyn zero_script_sandbox::Sandbox,
    html: &str,
    native_installed: &mut bool,
) {
    // OPTIMIZATION（perf-mem bilibili 装载轮）：同代际刷新改**惰性**——只登记快照
    // 文本（`defer_dom_source_refresh`），下一次原生 DOM 源访问（`gc::with_dom`/
    // `with_dom_mut` 入口）才 parse 换入。装载期 ~10 次快照 × ~15ms 全量 parse 的
    // 税只在「换代间确有原生绑定读」时支付，语义与 eager 逐位一致（读前必刷新）。
    // kill-switch `ZW_DOM_LAZY_REFRESH=0` 回退 eager re-parse 旧行为（工厂单读）。
    #[cfg(feature = "v8")]
    static LAZY_DOM_REFRESH: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_DOM_LAZY_REFRESH").as_deref() != Ok("0"));
    #[cfg(feature = "v8")]
    {
        if *native_installed {
            if *LAZY_DOM_REFRESH {
                zero_engine::dom_bindings::defer_dom_source_refresh(html.to_string());
                return;
            }
            // 同代际：全局工厂/模板在位，仅刷新 DOM 源（re-parse 快照 → Rc 交换）。
            zero_engine::dom_bindings::refresh_dom_source_from_html(html);
            return;
        }
        let html_owned = html.to_string();
        let installed = sandbox.install_native_bindings(Box::new(move |scope, ctx| {
            zero_engine::dom_bindings::install_dom_bindings_from_html(scope, ctx, &html_owned);
        }));
        *native_installed = installed;
    }
    #[cfg(all(feature = "quickjs", not(feature = "v8")))]
    {
        if *native_installed {
            zero_engine::quickjs_dom_bindings::refresh_quickjs_dom_source_from_html(html);
            return;
        }
        let html_owned = html.to_string();
        let installed = sandbox.install_native_bindings_quickjs(Box::new(move |ctx| {
            zero_engine::quickjs_dom_bindings::install_dom_bindings_quickjs_from_html(ctx, &html_owned);
        }));
        *native_installed = installed;
    }
}

/// t2-pb1 F1：导航复位清队的存活判定——命令提交代际（seq）晚于本次复位（`seq >
/// reset_seq`）即为新文档工作，存活；早于复位的文档类命令（Execute/ExecuteModule/
/// SetDomSnapshot/AutomationEval/更早的 Reset 之前的同类）随旧文档丢弃。ResolveAsyncCallback 一律
/// 丢弃：晚至的旧页回调解析在新 context 无对应 id（t8 返修既有语义；新页回调解析
/// 恰入队的极端窗与其一同牺牲，与复位前行为一致）。其余为跨文档配置/生命周期命令
/// （handler 注入、注册表、视口提示、IndexedDb 事件、Shutdown），一律存活。
fn survives_document_reset(cmd: &JsWorkerCommand, reset_seq: u64) -> bool {
    match cmd {
        JsWorkerCommand::Execute { seq, .. }
        | JsWorkerCommand::ExecuteModule { seq, .. }
        | JsWorkerCommand::SetDomSnapshot { seq, .. }
        | JsWorkerCommand::AutomationEval { seq, .. }
        | JsWorkerCommand::ResetDocumentState { seq, .. } => *seq > reset_seq,
        JsWorkerCommand::ResolveAsyncCallback { .. } => false,
        _ => true,
    }
}

/// 首次导航复用 bootstrap 上下文优化：判定命令是否真正脏化了文档/JS 上下文
/// （执行过页面脚本或落地过文档快照）。仅空 Execute、无页面回调可解析的
/// ResolveAsyncCallback 与宿主配置/生命周期命令不弄脏——bootstrap 装入的
/// shim/原生绑定仍等价于 ResetDocumentState 重建后的 pristine 状态。
fn command_dirties_document_context(cmd: &JsWorkerCommand) -> bool {
    match cmd {
        JsWorkerCommand::Execute { script, .. } => !script.trim().is_empty(),
        JsWorkerCommand::ExecuteModule { .. }
        | JsWorkerCommand::AutomationEval { .. }
        | JsWorkerCommand::SetDomSnapshot { .. }
        | JsWorkerCommand::DispatchIndexedDbConnectionEvent { .. } => true,
        _ => false,
    }
}

/// r2946 快照屏障的适用命令——优先通道中需要「先提交的普通快照先应用」不变式的命令。
/// `ResetDocumentState` 不适用：其复位臂自带按提交代际的清队判定（t2-pb1 F1），早于
/// 复位的快照会被 `survives_document_reset` 正确丢弃，屏障反而会把旧文档快照提前应用。
/// 其余优先命令（无 seq 的注入/注册类）不经本通道或无文档语义，返回 None 即跳过屏障。
/// t-g2b R4：AutomationEval 不适用——独立通道提交 + 自带提交时快照（单臂内
/// apply→execute），无「先提交普通快照先应用」依赖；分派环在屏障 drain 之前消费。
fn prio_snapshot_barrier_seq(cmd: &JsWorkerCommand) -> Option<u64> {
    match cmd {
        JsWorkerCommand::Execute { seq, .. } | JsWorkerCommand::SetDomSnapshot { seq, .. } => Some(*seq),
        _ => None,
    }
}

/// r2946（F1 返修；t-g2b R1 修订）：非阻塞 drain 普通通道，切出「屏障前缀」。优先
/// 命令 picked 时，普通通道里**提交序更早**（seq 更小）的 SetDomSnapshot 必须先应用。
/// 在**最后一个**此类快照（切点）处把 drain 序列切成两段：
/// `prefix` = 仅切点快照本身（R1 修订前为「截至该快照的全部命令」——渲染循环持续发
/// 快照的真实页面（github）上切点总在臂链尾部，全量前缀把优先 eval 压到 19-30s 级
/// 页面脚本臂链之后 75s+（g9/g11 三轮实证），自动化求值全窗死区）。快照应用不被早
/// 提交臂阻塞 = 宿主动作中间态语义（CDP Runtime.evaluate 同款，automation.rs 自动化
/// 求值注释）；早提交普通命令的 mutation 在臂末收集、经宿主 drain 由后续快照回流，
/// 不被切点快照覆盖丢失，反而消除「臂 mutation 未及 drain 即被快照清账」的既有窗口。
/// `post` = 其余全部命令（**通道原序不变**：切点之前的早命令在前、切点之后的晚命令
/// 在后），优先通道清空后补跑，长回调级联不重新压住优先派发。切点之前的中间快照
/// 不进 post 而是直接跳过（R2 latest-wins：全量状态消息被切点快照覆盖，应用反而以
/// 旧态覆盖新态）。
/// `held` = 已出队未派发的普通命令（fix#18 搁置件），提交序早于通道内容，置于序列头部。
/// 无此类快照时 prefix 为空、post 即整个 drain，优先命令照常立即派发。
/// 通道 try_recv 失败（空/断连）即停止——断连由阻塞 recv 路径统一处理。
fn take_snapshot_barrier(
    prio_seq: u64,
    cmd_rx: &Receiver<JsWorkerCommand>,
    held: Option<JsWorkerCommand>,
) -> (VecDeque<JsWorkerCommand>, VecDeque<JsWorkerCommand>) {
    let seq: VecDeque<JsWorkerCommand> = held.into_iter().chain(cmd_rx.try_iter()).collect();
    // rposition 取最后一个更早快照作切点。R1：prefix 仅收切点快照，其余命令原序进
    // post；R2：切点之前的中间快照被切点（更晚提交的全量态）latest-wins 覆盖，跳过
    // 不应用——落入 post 反而会在优先命令之后以旧态覆盖新态（DOM 回归窗）。
    // 已入通道的匹配快照不可能落到切点之后（rposition 语义）；真实的退化窗是
    // 「扫描时尚未入通道的更晚发送快照」——跨发送方 fetch_add→send 间隙使其对本轮
    // 扫描不可见，优先命令越过它先跑，与屏障前行为一致。反向错位（seq/通道序交错）
    // 只会把 seq≥prio_seq 的命令过度拉入切点之后，仅扩大屏障窗、原序仍安全。
    // 两个方向都不劣于屏障前，不为此引入跨线程定序。
    let Some(split) = seq
        .iter()
        .rposition(|c| matches!(c, JsWorkerCommand::SetDomSnapshot { seq, .. } if *seq < prio_seq))
    else {
        return (VecDeque::new(), seq);
    };
    let mut prefix = VecDeque::new();
    let mut post = VecDeque::new();
    for (i, cmd) in seq.into_iter().enumerate() {
        if i < split
            && let JsWorkerCommand::SetDomSnapshot { reply, .. } = cmd
        {
            // R2：切点前的中间快照是全量状态消息，被切点快照 latest-wins 覆盖
            //（learning #13），跳过不应用；生命周期 fix#12 的语义锚 =「最后一个更早
            // 快照」即切点，中间快照无独立消费面。fix#21 回执义务同步（与
            // SetDomSnapshot 臂 lazy-supersede 分支同语义）：跳过快照照发 reply，
            // 有界等待方立即释放，不白等跑满 250ms 窗。
            if let Some(reply) = reply {
                let _ = reply.send(());
            }
            continue;
        }
        if i == split {
            // R1：prefix 仅留切点快照本身——快照应用不被早提交臂阻塞（宿主动作
            // 中间态语义），优先命令派发后其余命令按通道原序补跑。
            prefix.push_back(cmd);
        } else {
            post.push_back(cmd);
        }
    }
    (prefix, post)
}

/// A reset retains priority commands before normal commands. Restore the snapshot barrier
/// before executing any retained script, including when the host's confirmation wait timed out.
fn take_retained_snapshot_before(
    retained: &mut VecDeque<JsWorkerCommand>,
    execute_seq: u64,
) -> Option<JsWorkerCommand> {
    let (index, newest_seq) = retained
        .iter()
        .enumerate()
        .filter_map(|(index, cmd)| match cmd {
            JsWorkerCommand::SetDomSnapshot { seq, .. } if *seq < execute_seq => Some((index, *seq)),
            _ => None,
        })
        .max_by_key(|&(_, seq)| seq)?;
    let newest = retained.remove(index);
    retained.retain(|cmd| {
        if let JsWorkerCommand::SetDomSnapshot { seq, reply, .. } = cmd
            && *seq < newest_seq
        {
            if let Some(reply) = reply {
                let _ = reply.send(());
            }
            return false;
        }
        true
    });
    newest
}

/// t7 诊断基座：js worker 命令成本普查（`ZW_JS_WORKER_CENSUS` 启用）。
/// 按命令类型累计「执行次数 / 累计耗时 / 单次最大耗时」，窗口 ≥5s 输出一行，
/// 用于把稳态满核分解为可排序的成本桶。纯观测：默认关闭，关闭时每命令仅一次
/// bool 判断；开启时每命令开销为两次 `Instant::now` + 一次哈希增量。
/// 输出三态：值 `1`/`true` → tracing INFO（renderer stderr 在多进程下进有界 tail
/// 缓冲，平时不可见）；空串与 `0`/`false`/`off`（任意大小写）→ 关闭；其余非空值
/// 视为路径 → 追加写该文件（诊断采集用侧信道）。
struct WorkerCensus {
    enabled: bool,
    sink: Option<std::path::PathBuf>,
    window_start: std::time::Instant,
    buckets: HashMap<&'static str, (u64, u128, u128)>,
}

// P105 诊断：ZW_EXEC_TIMING 侧信道（ZW_MAINLOOP_TRACE 同型）——Execute 臂
// 分段耗时（exec / 收尾），≥1s 落一行。30s 看门狗臂定位用（详见臂内 FIXME 注释）。
static EXEC_TIMING_FILE: std::sync::LazyLock<std::sync::Mutex<Option<std::fs::File>>> =
    std::sync::LazyLock::new(|| match std::env::var("ZW_EXEC_TIMING") {
        Ok(path) if path != "1" => {
            std::sync::Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(path).ok())
        }
        _ => std::sync::Mutex::new(None),
    });

/// `ZW_MODULE_TIMING` 侧信道 sink（P105 `ZW_EXEC_TIMING` 同形制）：`ExecuteModule` 臂
/// `execute_module_in_sandbox` 的三段耗时（prelude 构建 / import-map transform / V8
/// 顶层执行）逐模块落一行。页面 JS 运行时归因（perf-mem bilibili 轮）：单模块
/// ExecuteModule 臂 594ms，需要拆分定位 prelude/transform/V8 三段占比。env 未设/
/// 值 `1` → `None`（关闭，热路径零开销——仅一次 `Mutex<Option<File>>` 读）。
static MODULE_TIMING_FILE: std::sync::LazyLock<std::sync::Mutex<Option<std::fs::File>>> =
    std::sync::LazyLock::new(|| match std::env::var("ZW_MODULE_TIMING") {
        Ok(path) if path != "1" => {
            std::sync::Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(path).ok())
        }
        _ => std::sync::Mutex::new(None),
    });

/// `ZW_JS_WORKER_CENSUS` 值 → sink 路径。三态语义：truthy（`1`/`true`）→ `None`
/// （tracing 模式）；falsy（`0`/`false`/`off`，任意大小写）与空值 → `None`（关闭）；
/// 其余非空值 → `Some(路径)`（追加写文件）。truthy 值与 falsy 值都不当作 sink 路径——
/// 否则 `CENSUS=0` 意外启用文件写、`CENSUS=1` 会在 cwd 留下名为 `1` 的垃圾文件
/// （PR90 复核发现）。
fn census_sink_path(value: Option<&str>) -> Option<std::path::PathBuf> {
    let truthy = value.is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
    value
        .filter(|v| !truthy && !(*v == "0" || v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("off")))
        .map(std::path::PathBuf::from)
}

impl WorkerCensus {
    fn new() -> Self {
        let value = zero_runtime_config::optional_string("ZW_JS_WORKER_CENSUS");
        let truthy = value
            .as_deref()
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        let sink = census_sink_path(value.as_deref());
        Self {
            // 与重构前同语义：truthy（tracing 模式）或 sink 路径模式才启用；
            // falsy（`0`/`false`/`off`）整体关闭——若按 `value.is_some()` 判定，
            // `CENSUS=0` 会退化为 tracing 采集（PR90 三态语义回归面）。
            enabled: truthy || sink.is_some(),
            sink,
            window_start: std::time::Instant::now(),
            buckets: HashMap::new(),
        }
    }

    /// 追加一行到 census sink 文件（truthy 模式无 sink，静默跳过）。整行含换行
    /// 单次写入（[`write_line_once`]，DF-1）——worker 线程臂行与主线程 nav mark
    /// 双写者并发下行不撕裂。
    fn write_sink(&self, line: &str) {
        if let Some(path) = &self.sink
            && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path)
        {
            let _ = write_line_once(&mut f, line);
        }
    }

    fn kind(cmd: &JsWorkerCommand) -> &'static str {
        match cmd {
            JsWorkerCommand::Execute { .. } => "Execute",
            JsWorkerCommand::ExecuteModule { .. } => "ExecuteModule",
            JsWorkerCommand::SetDomSnapshot { .. } => "SetDomSnapshot",
            JsWorkerCommand::AutomationEval { .. } => "AutomationEval",
            // 响应派发按 payload 规模分桶——区分「少量巨大响应」与「每个响应都贵」。
            JsWorkerCommand::ResolveAsyncCallback { result, .. } => resolve_async_kind(result.len()),
            JsWorkerCommand::SetFetchHandler { .. } => "SetFetchHandler",
            JsWorkerCommand::SetWsHandler { .. } => "SetWsHandler",
            JsWorkerCommand::SetVideoPlayers { .. } => "SetVideoPlayers",
            JsWorkerCommand::SetWebAudio { .. } => "SetWebAudio",
            JsWorkerCommand::ResetDocumentState { .. } => "ResetDocumentState",
            JsWorkerCommand::SetViewportHint { .. } => "SetViewportHint",
            JsWorkerCommand::DispatchIndexedDbConnectionEvent { .. } => "DispatchIndexedDbConnectionEvent",
            JsWorkerCommand::WakePrio => "WakePrio",
            JsWorkerCommand::DeferredReclaim { .. } => "DeferredReclaim",
            JsWorkerCommand::ProbeHeap { .. } => "ProbeHeap",
            JsWorkerCommand::ProbeHeapSpaces { .. } => "ProbeHeapSpaces",
            JsWorkerCommand::V8PressureRelease { .. } => "V8PressureRelease",
            JsWorkerCommand::Shutdown => "Shutdown",
        }
    }

    /// T91 导航相逐臂行适用的 kind——载入相归因（T90 挂账）的五类相位臂：Execute /
    /// ExecuteModule / SetDomSnapshot / ResolveAsyncCallback / ResetDocumentState。
    /// 其余 kind（WakePrio 唤醒令牌、handler 注入等）不落逐臂行，sink 行量与既有
    /// 形制同量级。
    fn arm_line_kind(cmd: &JsWorkerCommand) -> Option<&'static str> {
        match cmd {
            JsWorkerCommand::Execute { .. }
            | JsWorkerCommand::ExecuteModule { .. }
            | JsWorkerCommand::SetDomSnapshot { .. }
            | JsWorkerCommand::ResolveAsyncCallback { .. }
            | JsWorkerCommand::ResetDocumentState { .. } => Some(Self::kind(cmd)),
            _ => None,
        }
    }
}

/// T91 导航相 mark sink：复用 `ZW_JS_WORKER_CENSUS` 的 sink 文件（路径解析同
/// [`census_sink_path`]）。进程内 LazyLock 单次读 env——mark 调用点在导航边界
/// （非热路径），未配置 sink 时每次调用仅一次 `Option` 判断即返回。
static NAV_PHASE_SINK: std::sync::LazyLock<Option<std::path::PathBuf>> = std::sync::LazyLock::new(|| {
    census_sink_path(zero_runtime_config::optional_string("ZW_JS_WORKER_CENSUS").as_deref())
});

/// T91 导航相 mark 是否启用（仅 sink 文件模式；truthy tracing 模式不落导航 mark，
/// 与既有 arm 行同口径）。调用点先查本函数再 format，零格式化开销。
pub(crate) fn nav_phase_mark_enabled() -> bool {
    NAV_PHASE_SINK.is_some()
}

/// DF-1 返修：整行（含结尾 `\n`）单次 [`std::io::Write::write_all`] 落盘。
/// `writeln!` 经 `write_fmt` 把行体与换行拆成两次 `write(2)`——sink 双写者
/// （renderer 主线程 nav mark 与 js worker 线程臂行）并发时，写者切换落缝间
/// 即产生撕裂合并行，下游解析器对不匹配行静默跳过（归因证据静默丢失）；
/// `O_APPEND` 只原子化单次 `write`，不覆盖跨 `write` 缝。常规文件上整行单次
/// `write_all` 即单 `write(2)` 原子追加，行不交错。
fn write_line_once<W: std::io::Write>(out: &mut W, line: &str) -> std::io::Result<()> {
    let mut buf = String::with_capacity(line.len() + 1);
    buf.push_str(line);
    buf.push('\n');
    out.write_all(buf.as_bytes())
}

/// T91：追加一行导航相 mark 到 census sink。导航边界 mark 在 renderer 主线程发射
/// （navigate_with / handle_load_html / finish_page_load），与 js worker 线程的逐臂
/// 行同文件追加——每行独立 `open(O_APPEND)`、整行含换行经 [`write_line_once`]
/// 单次 `write`（DF-1 返修：`writeln!` 双 `write` 缝隙可被另一写者撕裂），无共享
/// 句柄、无锁；写失败静默跳过（诊断侧信道，同 [`WorkerCensus::write_sink`]）。
pub(crate) fn nav_phase_mark_line(line: &str) {
    if let Some(path) = &*NAV_PHASE_SINK
        && let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path)
    {
        let _ = write_line_once(&mut file, line);
    }
}

/// T95：renderer 管线相 mark 行构造——`phase <body> t=<epoch 毫秒>`，与导航相臂行
/// 同 sink、同宿主钟域（[`crate::runtime::automation_trace_epoch_ms`]）。`body` 为
/// 相名与字段段（如 `loadtick elapsed_ms=5`、`frame parse_ms=… style_ms=…`）；
/// `t=` 统一为发射时刻。mark 关闭时调用点先查 [`nav_phase_mark_enabled`]，
/// 本函数不被触达（零格式化开销同臂行口径）。
pub(crate) fn phase_mark_line(body: &str) -> String {
    format!("phase {body} t={}", crate::runtime::automation_trace_epoch_ms())
}

/// T91：臂 start 行（sink 模式）。Execute 携既有 identity（len+head），其余导航相
/// kind 仅 kind 名；`t=` 为发射时刻 epoch 毫秒——统一宿主钟域，与 ZW_EXEC_TIMING /
/// ZW_AUTOMATION_TRACE / worker-mem 的 `t=` 同源可对齐（禁沙箱 JS 钟，T90 教训）。
fn arm_start_line(kind: &str, identity: Option<&str>) -> String {
    let epoch = crate::runtime::automation_trace_epoch_ms();
    match identity {
        Some(identity) => format!("arm start Execute {identity} t={epoch}"),
        None => format!("arm start {kind} t={epoch}"),
    }
}

/// T91：臂 done 行（sink 模式）——`t=` 为臂完成时刻，与 start 行配对出逐臂起止；
/// `elapsed_ms` 语义不变（`Instant` 单调钟差，不受墙钟步进影响）。
fn arm_done_line(kind: &str, identity: Option<&str>, elapsed_ms: u128) -> String {
    let epoch = crate::runtime::automation_trace_epoch_ms();
    match identity {
        Some(identity) => format!("arm done {kind} {identity} elapsed_ms={elapsed_ms} t={epoch}"),
        None => format!("arm done {kind} elapsed_ms={elapsed_ms} t={epoch}"),
    }
}

/// 借用普查表，在作用域结束（该命令处理完成）时入账；窗口期满即输出并重置。
/// 输出按累计耗时降序——饱和大头一眼可见；busy% = Σ执行耗时 / 墙钟。
struct WorkerCensusGuard<'a> {
    census: &'a mut WorkerCensus,
    kind: &'static str,
    /// P102 诊断：Execute 臂的脚本标识（len+head）；非 Execute 或无 sink 时为 None。
    identity: Option<String>,
    /// T91：导航相逐臂行 kind（[`WorkerCensus::arm_line_kind`]）；sink 关闭或非五类
    /// 臂时为 None——identity 与 mark_kind 皆为 None 时不落任何臂行（WakePrio 等）。
    mark_kind: Option<&'static str>,
    started: std::time::Instant,
}

impl WorkerCensusGuard<'_> {
    fn report(census: &mut WorkerCensus) {
        let wall = census.window_start.elapsed();
        if wall < std::time::Duration::from_secs(5) || census.buckets.is_empty() {
            return;
        }
        let mut rows: Vec<(&'static str, (u64, u128, u128))> = census.buckets.drain().collect();
        rows.sort_by_key(|(_, (_, total, _))| std::cmp::Reverse(*total));
        let mut total_ns: u128 = 0;
        let mut parts: Vec<String> = Vec::with_capacity(rows.len());
        for (name, (n, total, max)) in rows {
            total_ns += total;
            parts.push(format!(
                "{name}{{n={n},t={}ms,max={}ms}}",
                total / 1_000_000,
                max / 1_000_000
            ));
        }
        let busy = 100 * total_ns / wall.as_nanos().max(1);
        let line = format!("worker busy={busy}% wall={}ms {}", wall.as_millis(), parts.join(" "));
        tracing::info!(target: "js_worker_census", "{line}");
        census.write_sink(&line);
        census.window_start = std::time::Instant::now();
    }

    /// t-p103 D2-1：批决议附加条目入账——n= 计真实决议总量（耗时归批首命令臂）。
    fn record_batch_extras(&mut self, kinds: &[&'static str]) {
        for kind in kinds {
            let entry = self.census.buckets.entry(kind).or_insert((0, 0, 0));
            entry.0 += 1;
        }
    }
}

/// P102 诊断：Execute 臂脚本标识——长度 + 头部片段（控制字符折空格，Debug 转义保单行）。
/// 仅 census sink 模式落盘，用于把 30s 看门狗臂归因到提交方（scroll 脚本 / observer
/// tick / 页面回调 / 自动化求值）。
fn execute_script_label(script: &str) -> String {
    let head: String = script
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(120)
        .collect();
    format!("len={} head={head:?}", script.len())
}

/// t-p103 D2-1：决议响应按 payload 规模分桶——区分「少量巨大响应」与「每个响应都贵」。
/// [`WorkerCensus::kind`] 与批决议附加条目入账共用同一阈值。
fn resolve_async_kind(result_len: usize) -> &'static str {
    if result_len < 1_000 {
        "ResolveAsyncCallback[<1KB]"
    } else if result_len < 10_000 {
        "ResolveAsyncCallback[1-10KB]"
    } else if result_len < 100_000 {
        "ResolveAsyncCallback[10-100KB]"
    } else {
        "ResolveAsyncCallback[>100KB]"
    }
}

impl Drop for WorkerCensusGuard<'_> {
    fn drop(&mut self) {
        let elapsed = self.started.elapsed();
        let entry = self.census.buckets.entry(self.kind).or_insert((0, 0, 0));
        entry.0 += 1;
        entry.1 += elapsed.as_nanos();
        entry.2 = entry.2.max(elapsed.as_nanos());
        // P102 诊断：臂完成行与 `arm start` 成对——只有 start 没有 done = 卡在
        // 原生宿主回调（V8 terminate_execution 不中断原生代码，看门狗无法终止）。
        // T91：Execute（identity 既有形制）之外，导航相五类臂（mark_kind）同样落
        // done 行并带完成时刻 `t=`（epoch 毫秒，与 start 行配对出逐臂起止）。
        if self.identity.is_some() || self.mark_kind.is_some() {
            let line = arm_done_line(
                self.mark_kind.unwrap_or(self.kind),
                self.identity.as_deref(),
                elapsed.as_millis(),
            );
            self.census.write_sink(&line);
        }
        Self::report(self.census);
    }
}

/// WebDriver iframe 上下文：当页面设置 `globalThis.__zwWdFramePath` 时，把自动化
/// 脚本包在 frame 窗口/文档作用域内执行（局部 document/window/selector 解析），
/// 帧已移除时抛 `__zwWdNoSuchWindow__` 供 WebDriver 映射 no such window。
fn wrap_automation_frame_script(script: &str) -> String {
    if script.contains("__zwWdTopLevelBypass") {
        return script.to_string();
    }
    format!(
        r#"(function(){{
  var __zwDoc = document, __zwWin = window;
  var __zwPath = globalThis.__zwWdFramePath;
  var __zwInFrame = !!(__zwPath && __zwPath.length);
  function __zwFrames(doc) {{
    var out = [];
    try {{
      var q = doc.querySelectorAll('iframe, frame');
      for (var qi = 0; qi < q.length; qi++) out.push(q[qi]);
      return out;
    }} catch (e0) {{}}
    try {{ var a = doc.getElementsByTagName('iframe'); for (var i = 0; i < a.length; i++) out.push(a[i]); }} catch (e) {{}}
    try {{ var b = doc.getElementsByTagName('frame'); for (var j = 0; j < b.length; j++) out.push(b[j]); }} catch (e2) {{}}
    return out;
  }}
  if (__zwInFrame) {{
    for (var __zwI = 0; __zwI < __zwPath.length; __zwI++) {{
      var __zwList = __zwFrames(__zwDoc);
      var __zwNode = __zwList[__zwPath[__zwI]];
      if (!__zwNode) throw new Error('__zwWdNoSuchWindow__');
      var __zwCW = null, __zwCD = null;
      try {{ __zwCW = __zwNode.contentWindow; __zwCD = __zwNode.contentDocument; }} catch (e3) {{}}
      if (!__zwCW || !__zwCD) throw new Error('__zwWdFrameLoading__');
      __zwWin = __zwCW; __zwDoc = __zwCD;
    }}
  }}
  var __zwSelectorProxy = function (sel) {{
    if (typeof sel === 'string' && sel.indexOf('__zwf') === 0) {{
      var bar = sel.indexOf('|');
      if (bar >= 0) sel = sel.slice(bar + 1);
    }}
    if (typeof sel === 'string' && sel.indexOf('zwsh') === 0) {{
      var __zwShColon = sel.indexOf(':'), __zwShBar = sel.indexOf('|');
      if (__zwShColon > 4 && __zwShBar > __zwShColon) {{
        var __zwHostLen = parseInt(sel.slice(4, __zwShColon), 10);
        if (__zwHostLen >= 0 && sel.slice(__zwShColon + 1, __zwShColon + 1 + __zwHostLen).length === __zwHostLen) {{
          var __zwHostSel = sel.slice(__zwShColon + 1, __zwShColon + 1 + __zwHostLen);
          var __zwLocalSel = sel.slice(__zwShColon + 1 + __zwHostLen + 1);
          try {{
            var __zwHost = __zwDoc.querySelector(__zwHostSel);
            var __zwShadow = __zwHost ? (typeof globalThis.__zw_shadow_root_of === 'function' ? globalThis.__zw_shadow_root_of(__zwHost) : __zwHost.shadowRoot) : null;
            if (__zwShadow) {{
              var __zwShEl = __zwShadow.querySelector(__zwLocalSel);
              if (__zwShEl) return __zwShEl;
            }}
          }} catch (eShLocal) {{}}
        }}
      }}
      try {{ return globalThis.__zwSelectorProxy(sel); }} catch (e4) {{ return null; }}
    }}
    try {{ return __zwDoc.querySelector(sel); }} catch (e5) {{ return null; }}
  }};
  var __zwHadActiveW = Object.prototype.hasOwnProperty.call(globalThis, '__zwActiveIframeWin');
  var __zwHadActiveD = Object.prototype.hasOwnProperty.call(globalThis, '__zwActiveIframeDoc');
  var __zwPrevActiveW = globalThis.__zwActiveIframeWin;
  var __zwPrevActiveD = globalThis.__zwActiveIframeDoc;
  if (__zwInFrame) {{
    var __zwActiveW = __zwWin;
    try {{
      if (typeof globalThis.__zwFrameWinOfShell43 === 'function') {{
        var __zwRawW = globalThis.__zwFrameWinOfShell43(__zwWin);
        if (__zwRawW) __zwActiveW = __zwRawW;
      }}
    }} catch (eActive) {{}}
    globalThis.__zwActiveIframeWin = __zwActiveW;
    globalThis.__zwActiveIframeDoc = __zwDoc;
  }}
  try {{
    return (function(window, document, self, location, frames, parent, top, __zwSelectorProxy) {{
      try {{ with (__zwInFrame ? __zwWin : {{}}) {{ return ({script}
      ); }} }} catch (err) {{
        var __zwMsg = err && (String(err.message || '') + ' ' + String(err.stack || ''));
        if (__zwMsg.indexOf('__zwWdNoSuchWindow__') >= 0) throw new Error('__zwWdNoSuchWindow__');
        if (__zwMsg.indexOf('__zwWdFrameLoading__') >= 0) throw new Error('__zwWdFrameLoading__');
        throw err;
      }}
    }}).call(__zwWin, __zwWin, __zwDoc, __zwWin, __zwWin.location, __zwWin.frames, __zwWin.parent, __zwWin.top, __zwSelectorProxy);
  }} finally {{
    if (__zwHadActiveW) globalThis.__zwActiveIframeWin = __zwPrevActiveW;
    else {{ try {{ delete globalThis.__zwActiveIframeWin; }} catch (eRestoreW) {{}} }}
    if (__zwHadActiveD) globalThis.__zwActiveIframeDoc = __zwPrevActiveD;
    else {{ try {{ delete globalThis.__zwActiveIframeDoc; }} catch (eRestoreD) {{}} }}
  }}
}})()"#
    )
}

/// t-g2b R4：Execute 臂体提取（AutomationEval 臂共用同一执行序列）——begin_script
/// 包装、超时注解、慢执行告警、未捕获错误汇出与 reply 回信；census 由调用方守卫
/// 入账，w-send 仪拍（ZW_AUTOMATION_TRACE 门控）随臂保留。
fn run_script_arm(
    sandbox: &mut dyn zero_script_sandbox::Sandbox,
    script: &str,
    reply: Sender<Result<String, String>>,
    seq: u64,
    page_url: &Arc<std::sync::Mutex<String>>,
    script_errors_for_worker: &Arc<std::sync::Mutex<Vec<zero_protocol::message::ScriptErrorParams>>>,
) {
    let full = format!("__zw_begin_script && __zw_begin_script();\n{script}");
    let exec_started = std::time::Instant::now();
    let result = sandbox
        .execute(&full)
        .map(|r| r.value)
        .map_err(|e| annotate_timeout_error(&e.to_string(), script));
    // P7b 可观测性：长执行（>1s）记耗时与脚本长度——页面回调超时定性
    // 需要执行面数据（此前 ScriptErrorParams 只有页面 URL 无脚本上下文）。
    if exec_started.elapsed() >= std::time::Duration::from_secs(1) {
        tracing::warn!(
            target: "js_worker",
            elapsed_ms = exec_started.elapsed().as_millis() as u64,
            script_len = script.len(),
            "slow js execute"
        );
    }
    // R-baidu2/P3：未捕获脚本错误统一在此汇出（页面脚本/定时器/事件回调
    // 的异常都经某次 execute 的 Err 冒出）→ `Runtime.exceptionThrown`。
    // P105 诊断：臂内分段计时——census 只见臂总耗时 30s，而
    // ZW_HOST_CALL_TRACE 无慢宿主调用、tracing::warn 进 renderer stderr
    // tail 缓冲不可见。execute / 收尾分段落盘 ZW_EXEC_TIMING，把 30s
    // 归因到 execute 内还是臂内收尾段。
    let exec_ms = exec_started.elapsed().as_millis() as u64;
    let tail_started = std::time::Instant::now();
    if let Err(ref message) = result {
        let source = page_url.lock().map(|mut g| std::mem::take(&mut *g)).unwrap_or_default();
        if let Ok(mut q) = script_errors_for_worker.lock() {
            q.push(zero_protocol::message::ScriptErrorParams {
                text: message.clone(),
                source,
                line_number: 0,
                column_number: 0,
            });
        }
    }
    // R-baidu2/P3 slice-2：排空未捕获异常报告（promise-reject 回调收集）。
    for (text, line, column) in sandbox.take_uncaught_reports() {
        let source = page_url.lock().map(|g| g.clone()).unwrap_or_default();
        if let Ok(mut q) = script_errors_for_worker.lock() {
            q.push(zero_protocol::message::ScriptErrorParams {
                text,
                source,
                line_number: line,
                column_number: column,
            });
        }
    }
    let _ = reply.send(result);
    // t-p106 诊断：worker reply.send 点仪拍（ZW_AUTOMATION_TRACE 门控，零默认
    // 开销）——每臂一条（len+seq+head），与 renderer poll / headless 匹配点
    // 时间轴对齐，锁定回复在哪一段丢失。
    if crate::runtime::automation_trace_enabled() {
        let head: String = script.chars().take(60).collect();
        crate::runtime::automation_trace_line(&format!(
            "[areply] t={} w-send seq={seq} len={} head={head:?}",
            crate::runtime::automation_trace_epoch_ms(),
            script.len(),
        ));
    }
    // P105 诊断：分段落盘（见上注释）——≥1s 才写行，epoch 毫秒对齐。
    {
        let tail_ms = tail_started.elapsed().as_millis() as u64;
        if exec_ms >= 1000 || tail_ms >= 1000 {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or_default();
            let line = format!(
                "[exec-timing] t={now} exec={exec_ms}ms tail={tail_ms}ms len={} head={}\n",
                script.len(),
                script.chars().take(60).collect::<String>()
            );
            if let Ok(mut guard) = EXEC_TIMING_FILE.lock()
                && let Some(file) = guard.as_mut()
            {
                use std::io::Write;
                let _ = file.write_all(line.as_bytes());
            }
        }
    }
}

/// T104 G2 返修 DF-1/DF-R1：脚本执行活动 RAII 守卫——acquire 与作用域结束（含 panic
/// 面）Drop 各刷新一次「最近脚本执行时刻」（epoch ms，[`automation_trace_epoch_ms`]
/// 同源钟域）。挂脚本执行臂（`Execute`/`ExecuteModule`/`ResolveAsyncCallback`，isolate
/// 的全部推进面）；嵌套安全（store 幂等刷新，时刻不减即锚后移）。Drop 也刷新是
/// DF-R1/N4 长臂语义：臂长超过静默窗 D 时，窗锚定从臂尾（真实活动沿）起算而非臂中
/// 过期点；宿主读面 [`RendererJsWorker::script_activity_recent`] recency 窗读。已知
/// 局限：时刻取 wall-clock epoch ms，与 automation 踪迹同钟域；时钟回拨使窗读保守
/// 判活跃（见 [`script_activity_stamp_within`]），不影响安全方向（最坏是少 trim 一次）。
struct ScriptActivityGuard {
    last_activity_ms: Arc<AtomicU64>,
}

/// recency 判读纯函数：stamp 非 0（有过执行）且距 `now_ms` 未超窗。时钟回拨
/// （`stamp > now_ms`）时 `saturating_sub` 归 0 落窗内——保守判活跃，不因回拨提前
/// trim；stamp = 0（无记录）恒 false。
fn script_activity_stamp_within(stamp: u64, window: Duration, now_ms: u64) -> bool {
    stamp != 0 && now_ms.saturating_sub(stamp) < window.as_millis() as u64
}

impl ScriptActivityGuard {
    /// 刷新最近执行时刻并持有守卫；与 [`Drop`] 成对，不可手动复制（复制不破坏语义，
    /// 禁止是为守卫职责单一）。
    fn acquire(last_activity_ms: &Arc<AtomicU64>) -> Self {
        last_activity_ms.store(crate::runtime::automation_trace_epoch_ms() as u64, Ordering::Relaxed);
        Self {
            last_activity_ms: Arc::clone(last_activity_ms),
        }
    }
}

/// t-g2b R4：SetDomSnapshot 臂体提取（AutomationEval 快照应用共用同一序列）——
/// 外部 CSS 装填 → adopted 恢复 → import map 换代 → 视口校正 → 动态脚本旗标 →
/// DOM 源刷新 → HTMLElement 桥重申 → 视图换代 → named access 重装 → page_url
/// 换代与表单/history/handle 清理。快照应用回执由调用臂负责（lazy-supersede 跳过
/// 路径同样要回执，释放有界等待）。
#[allow(clippy::too_many_arguments)]
fn apply_dom_snapshot_arm(
    sandbox: &mut dyn zero_script_sandbox::Sandbox,
    html: String,
    url: String,
    external_css: std::sync::Arc<str>,
    external_css_entries: std::sync::Arc<Vec<(String, String)>>,
    import_map: &Arc<std::sync::Mutex<Option<ImportMap>>>,
    viewport_hint: (u32, u32),
    page_url: &Arc<std::sync::Mutex<String>>,
    dom_html: &Arc<std::sync::Mutex<String>>,
    handle_selector_map: &HandleSelectorMap,
    native_installed: &mut bool,
) {
    // P9-9/R5107：装本代外部 CSS 线程局部——getComputedStyle 合成源
    // （collect_stylesheets css 参数）与布局管线同源。每快照无条件覆盖
    //（含清空，跨文档残留不可能存活）；先于同代 gCS（同通道 FIFO）。
    // s177：条目非空走 entries 发布（collector 文档序交错装配——link 在
    // `<style>` 之后的页同特异度后到后胜；派生 blob 同步装 blob 槽，回落
    // 面不变，blob 字段被覆盖条目为权威源）。空表回落 blob 通道（既有
    // 文档化回落：嵌入者 custom-css / LoadHtml 内联形态）。
    if external_css_entries.is_empty() {
        zero_engine::js_dom_bridge::set_active_external_css(&external_css);
    } else {
        zero_engine::js_dom_bridge::set_active_external_css_entries(external_css_entries.to_vec());
    }
    // R-t2qq 二轮返修 D2：adopted 槽随 SetDomSnapshot **恢复而非清空**。
    // 防回归（为什么清空必须挂 Reset 而不是这里）：生产 renderer
    // tick_observers_with（page_scripts.rs）**每帧**都发 SetDomSnapshot
    //（runtime.rs publish_webview → tick_observers，real_rect_enabled 缺省
    // true），首轮返修把清空挂本臂 ⇒ 页面设 document.adoptedStyleSheets 后
    // 最多一帧即被清空（级联与 gCS 回落，qq.com 详情页复现）。SetDomSnapshot
    // 主体是同文档快照刷新——sandbox 不重建、shim 闭包 `_zwDocAdoptedSheets`
    // 仍持页面真值——故经 `__zw_adopted_restore` 宿主回调把 shim 汇总文本装回
    // 进程槽；shim 已随 ResetDocumentState 重建时文本为空串 = 清空，跨代残留
    // 同样闭合。真跨文档代际清空挂下方 ResetDocumentState 臂。钩子缺函数
    //（旧 shim / shim eval 失败）→ 传空串保守清空（同旧行为）。
    let _ = sandbox.execute(
        "__zw_adopted_restore(typeof __zw_adopted_restore_text === 'function' ? __zw_adopted_restore_text() : '');",
    );
    // 同文档 pushState/hash 导航会在 worker 内更新 page_url，而宿主提交快照仍
    // 携带载入时的基 URL；两者仅 fragment 不同时保留 worker 当前 URL，避免下一次
    // 自动化求值把同文档 history 重置回初始条目。
    let prev_page_url = page_url.lock().map(|u| u.clone()).unwrap_or_default();
    let fragment_only_url =
        !prev_page_url.is_empty() && prev_page_url != url && prev_page_url.split('#').next() == url.split('#').next();
    let effective_url = if fragment_only_url { prev_page_url } else { url };
    // P6 import map：快照换代即从页面 HTML 重取 `<script type="importmap">`——
    // 后续 ExecuteModule 编译与动态 import 均按本代 map 解析。每代无条件清空
    // 重设（无 map/解析失败 → None，按规范整张不注册；保留上一代会跨页污染）。
    if let Ok(mut slot) = import_map.lock() {
        *slot = parse_page_import_map(&html, &effective_url);
    }
    // 视口提示校正：shim 缺省 innerWidth/innerHeight 1280x800 与真实视口失配时
    // （首次 install 后必失配）按 hint 校正（幂等——匹配即 no-op，零事件噪声）。
    if viewport_hint.0 > 0 && viewport_hint.1 > 0 {
        let guard = format!(
            "if (typeof __zw_user_resize === 'function' && (globalThis.innerWidth !== {w} || globalThis.innerHeight !== {h})) __zw_user_resize({w}, {h});",
            w = viewport_hint.0,
            h = viewport_hint.1
        );
        let _ = sandbox.execute(&guard);
    }
    // slice18（site-compat baidu 建议链 /sugrec，R-baidu8 接管收尾）：renderer 上下文
    // 声明动态 src 脚本单点归属宿主管线——shim R387b 页面 fetch 通道（cors 语义）
    // 整体跳过：no-cors classic script 在 cors 语义下恒败误派元素 error（跨域无
    // ACAO CDN 脚本，AMD 加载器常态），同源则与 PendingDynamicScripts（no-cors
    // IPC 取回，tick_dynamic_scripts）双通道双执行。幂等；每快照换代重设
    //（reset_context 销毁重建后由下一快照重新置位，见本 arm 首行执行序）。
    // https://html.spec.whatwg.org/multipage/scripting.html#fetch-a-classic-script
    let _ = sandbox.execute("globalThis.__zwHostOwnsDynamicScripts = true;");
    // P1a form input：URL 变化（导航）→ 清 shim value 缓存，防跨页同选择器 stale value。
    let url_changed = page_url.lock().map(|u| *u != effective_url).unwrap_or(true);
    let was_native_installed = *native_installed;
    if let Ok(mut snap) = dom_html.lock() {
        // js-dom R386：快照换代同步刷新原生绑定 DOM 源（native 路径与 polyfill
        // 桥同源读到新快照；首代 bootstrap 已 install → 走 refresh 快路径）。
        refresh_worker_native_dom_source(sandbox, &html, native_installed);
        *snap = html;
    }
    // JHD 影子重建（js-heap-dom-rfc §5.5 迁移期并存）：每次快照换代以当前 html
    // 重建 JHD 树——影子对照验证域等价性；页面仍用 shim document，零行为影响。
    if zero_engine::js_dom_jhd::jhd_enabled()
        && let Err(e) = sandbox.execute("__jhdBootstrapFromHost();")
    {
        tracing::warn!(error = %e, "JHD shadow bootstrap failed");
    }
    // js-dom R384 不变式（github home exc1 根因修复，2026-10-09）：跨代际全量
    // native install（上臂 `refresh_worker_native_dom_source` 走 install 分支）
    // 之后**重申 shim HTMLElement ctor 桥**。native install 无条件
    // `global.set("HTMLElement")`（html_element.rs build_and_register）覆盖
    // reset 臂刚重放的 shim 桥 → 页面 `class X extends HTMLElement` 的
    // super() 落到 native ctor（this 预分配 + polyfill 路径 upgrade ffi 空 →
    // 新建 detached div 绑定），shim `_ceRunCtor` 丢弃构造产物 → ctor 体 own
    // property（turbo FrameElement 的 delegate 等）全部落空 →
    // `Object.getPrototypeOf(undefined)` TypeError。重申的是 reset 臂 shim
    // eval 登记的**同一函数对象**（`__zwShimHTMLElementCtor`，见 part03.js
    // 桥块）：同代唯一 closure，`_zwCeExisting` 消费与 WC-M1 分支语义原样
    // 保留；不可用二次 eval 整体补装（`customElements || ` 存在守卫产生
    // closure 割裂）。Event 等其余 native 全局覆盖与 bootstrap 序（native 先
    // shim 后）一致，无需重申——R384 唯一必须 shim 独占的全局名就是
    // HTMLElement（桥注释原文）。
    if !was_native_installed {
        let _ = sandbox.execute(
            "if (typeof __zwShimHTMLElementCtor === 'function') globalThis.HTMLElement = __zwShimHTMLElementCtor;",
        );
    }
    // R358/R3243：就地换代（Arc 被回调捕获不可换装）→ bump 宿主视图缓存代际，
    // 防同 count 查询命中换代前解析的视图文档/备忘。
    zero_engine::js_dom_bridge::bump_dom_view_gen();
    // R358（js-dom M1）：快照换代即清 JS 侧 pending 记账（与 tab_js_worker 同款）。
    // slice33（RP-3 跨文档残影）：清算必须先于下方 slice27 named access 重装——
    // 旧序（重装 → 清算）把新装入 `_zwLiveCollections` 的集合随即抹除，注册表
    // 恒空，slice32 live 维护（childList/id·name 变异同步 + dead 冻结）在 renderer
    // 永不生效，集合成员冻结在安装时点视图上（残影放大器：安装后任何 stale
    // 成员都无人再校正）。换代先清、重装后注册，集合才真正 live。
    let _ = sandbox.execute("__zw_reset_pending_state && __zw_reset_pending_state();");
    // slice27（site-compat baidu 建议链 su 注册，2026-10-04）：**快照落地即同步
    // Window named access**。shim 的 install 自调用仅发生在 shim eval——bootstrap
    // 时 dom_html 恒空、reset 时读到的是**上一文档**快照——首载快照落地后无人
    // 注册，`window.su`/`window.kw` 永不出现（活体 B 臂 702336f67 首载实测，
    // baidu 建议链静默死）。此处于 `*snap = html` + 视图换代后执行注册，并维护
    // 「本特性已注册面」登记（`__zwNamedAccessInstalled`，随 reset_context 重建
    // 归零）：换代后消失的 id 元素全局回收（不留上一文档悬挂元素）；新 context
    // 首快照（登记未建、页面脚本未跑）全量扫除元素全局后重注；脚本自建
    // 同名全局不被遮蔽（spec：脚本 own property 位于 WindowProperties 命名属性
    // 层之下）。与 shim eval 自调用互补，幂等；每次快照换代各执行一遍。
    // slice28（RP-1）：`__zw_collect_ids` 同收 name 面（embed/form/img/
    // object 非空 name；iframe 委托 shim R139）——本处 cur 登记/换代回收/
    // install 全链路对 name 面自动生效，无须另改（登记口径 = collect 返回全集）。
    // https://html.spec.whatwg.org/multipage/window-object.html#named-access-on-the-window-object
    let _ = sandbox.execute(
        r#"(function () {
  if (typeof __zw_collect_ids !== 'function') return;
  var ids = __zw_collect_ids();
  var cur = {};
  if (ids) {
    var parts = ids.split('|');
    for (var i = 0; i < parts.length; i++) {
      var id = parts[i];
      if (id && /^[A-Za-z_$][A-Za-z0-9_$]*$/.test(id)) cur[id] = true;
    }
  }
  // slice30（RP-1）：named access 安装值判别——元素（nodeType 1）或多命中集合
  //（HTMLCollection，__zwHC 内部标记）。换代回收/换代登记两口径同扩：集合无
  // nodeType，修前不在回收扫描内 → 跨换代悬挂。
  var _isNA = function (v) {
    if (!v || typeof v !== 'object') return false;
    if (v.nodeType === 1) return true;
    try { return typeof v.__zwHC === 'function'; } catch (e) { return false; }
  };
  var installed = globalThis.__zwNamedAccessInstalled;
  // slice30（RP-1）：集合值换代重装——登记在案的 named access 所有值中，①集合值
  //（多命中安装）随快照换代必删，交由 install 重装（成员随新快照刷新；形态切换
  // 多命中↔单命中同此闭合——旧集合不删则 install 的「不覆盖已存在全局」守卫跳过，
  // 残留旧形态）；②仍在多命中清单的名重装（集合成员刷新）。单命中元素值保持
  // slice27 口径（选择器 wrapper 再解析，不重装）。脚本自有全局（无登记）不动。
  // slice32（RP-3）：同代内集合 live 语义已落地（shim liveSpec 设施：childList/
  // id·name 属性变异同步维护 + 旧集合重装即 dead 冻结）；FIXME(live-collection)
  // 收窄至**动态取值面**——安装时点不存在的名（脚本后建）window.N 不解析
  //（WindowProperties 每读动态查找在数据属性安装全局上不可达，RP-3 池后续）。
  try {
    var mnames30 = typeof __zw_collect_ids_multi === 'function' ? __zw_collect_ids_multi() : '';
    var multiNow = {};
    if (mnames30) {
      var mp30 = mnames30.split('|');
      for (var mi30 = 0; mi30 < mp30.length; mi30++) if (mp30[mi30]) multiNow[mp30[mi30]] = true;
    }
    for (var k30 in cur) {
      if (!(installed && installed[k30])) continue;
      var ex30;
      // slice37（NPO 收口）：安装值读面 = __zwNAGet（wired：backing own「本面登记值」
      // 口径——globalThis 读经原型链也能解析，但脚本 expando 不得混入；quickjs 不接链：
      // globalThis own raw 读，slice36 口径，引擎分叉见 part05 接线处申报）。
      try { ex30 = __zwNAGet(k30); } catch (e30) { continue; }
      if (!_isNA(ex30)) continue;
      if (!(ex30.nodeType === 1) || multiNow[k30]) {
        try { __zwNADelete(k30); } catch (e30d) {}
      }
    }
  } catch (e30m) {}
  if (!installed) {
    // 新 context（reset 后首快照）：快照先于页面脚本执行，本 context 尚无脚本自建
    // 全局——shim eval 自调用此刻登记的「上一文档」元素全局全部回收（否则跨站
    // 导航/重载会把旧页元素残留进新文档，且 id 撞车时遮蔽新页注册）。
    // slice37（NPO 收口）：枚举面 = __zwNAOwnKeys（wired：backing own keys——原
    // for-in globalThis 在 NPO 化后枚举不到安装值；quickjs：getOwnPropertyNames
    // globalThis own——较 slice36 的 for-in（仅可枚举）为安全方向放宽，多覆盖
    // 非可枚举 own 残留，快照先于页面脚本故无越界回收面）。
    var ks37 = typeof __zwNAOwnKeys === 'function' ? __zwNAOwnKeys() : [];
    for (var ki37 = 0; ki37 < ks37.length; ki37++) {
      var k = ks37[ki37];
      if (cur[k]) continue;
      var v0;
      try { v0 = __zwNAGet(k); } catch (e) { continue; }
      if (_isNA(v0)) {
        try { __zwNADelete(k); } catch (e) {}
      }
    }
  } else {
    for (var k in installed) {
      if (cur[k]) continue;
      var old;
      try { old = __zwNAGet(k); } catch (e) { continue; }
      if (_isNA(old)) {
        try { __zwNADelete(k); } catch (e) {}
      }
    }
  }
  if (typeof __zwInstallNamedAccess === 'function') __zwInstallNamedAccess();
  var next = {};
  for (var id in cur) {
    var v;
    try { v = __zwNAGet(id); } catch (e) { continue; }
    if (_isNA(v)) next[id] = true;
  }
  globalThis.__zwNamedAccessInstalled = next;
})()"#,
    );
    if let Ok(mut u) = page_url.lock() {
        *u = effective_url;
    }
    if url_changed {
        let _ = sandbox.execute("__zw_reset_form_state && __zw_reset_form_state();");
        // d57（wptfyi-editing 刀 C-view）：查询粘性 canonical 表随导航清空
        //（engine thread_local 与 webview load_html 文档换代块同语义）。
        zero_engine::js_dom_bridge::reset_sticky_query();
        // R3059：导航 → 清旧页 _hist_entries（pushState/hash-setter 残留），新页 location.href
        // 读 page_url fallback（= 新文档 url），history.length=1。闭合 SPA-then-redirect stale。
        let _ = sandbox.execute("__zw_reset_history && __zw_reset_history();");
        // P1a gBCR path A：导航 → 旧页 handle 在新页无效，清 handle→selector map
        // （apply 路径会在新页 createElement 时重新 merge）。
        if let Ok(mut map) = handle_selector_map.lock() {
            map.clear();
        }
    }
}

impl Drop for ScriptActivityGuard {
    fn drop(&mut self) {
        self.last_activity_ms
            .store(crate::runtime::automation_trace_epoch_ms() as u64, Ordering::Relaxed);
    }
}

/// T109 G2：V8 压还账（js worker 线程本地）——次数/末次源/末次耗时/末次时点。
/// 由 `V8PressureRelease` 命令臂累计，`ProbeHeapSpaces` 仪拍臂经
/// [`crate::mem_diag::append_v8_release_fields`] 随 v8spaces 行落盘
///（`ZW_RENDERER_V8_SPACE_TRACE` sink 开时）；`count == 0`（gate 关闭）不落任何字段。
#[derive(Default)]
pub(crate) struct V8ReleaseAccount {
    /// 已执行压还次数。
    pub(crate) count: u64,
    /// 末次触发源（None = 尚未触发）。
    pub(crate) last_source: Option<V8ReleaseSource>,
    /// 末次压还耗时（µs；全堆 GC 停顿窗上界读数）。
    pub(crate) last_elapsed_us: u64,
    /// 末次压还完成时点（epoch ms）。
    pub(crate) last_t: u128,
}

#[allow(clippy::too_many_arguments)] // Thread-owned bridges are explicit at the single worker bootstrap boundary.
fn js_worker_main(
    cmd_rx: Receiver<JsWorkerCommand>,
    cmd_tx: Sender<JsWorkerCommand>,
    prio_rx: Receiver<JsWorkerCommand>,
    // t-g2b R4：自动化求值独立通道（AutomationEval 原子命令消费端；分派环 step-2
    // 最先检查——屏障 drain 期间抢占执行，p64 定谳饿死面的结构性修复）。
    automation_rx: Receiver<JsWorkerCommand>,
    console_logs_for_worker: Arc<std::sync::Mutex<Vec<(String, String, String)>>>,
    script_errors_for_worker: Arc<std::sync::Mutex<Vec<zero_protocol::message::ScriptErrorParams>>>,
    doc_write_settled_for_worker: Arc<std::sync::Mutex<Vec<()>>>,
    media_ctx_for_worker: Arc<std::sync::Mutex<zero_css_parser::media_query::MediaContext>>,
    mutations: Arc<std::sync::Mutex<Vec<DomMutation>>>,
    // 缺陷2（M3）：mutation 历史收件箱（spawn 期创建传入）——本线程启动时发布给 engine
    // 读回调（publish_mutation_history_inbox），宿主 apply 批经此桥进本线程 MUTATION_HISTORY。
    history_inbox: Arc<std::sync::Mutex<Vec<DomMutation>>>,
    rect_snapshot: LayoutRectSnapshot,
    // k217：scrollable-overflow snapshot（spawn 期创建传入——runtime render 后 fill，
    // 本线程 `__zw_getScrollOverflowArea` 回调读）。
    scroll_overflow_snapshot: zero_engine::ScrollOverflowSnapshot,
    handle_selector_map: HandleSelectorMap,
    element_from_point_cache: ElementFromPointCache,
    caret_glyphs: crate::caret_glyphs::CaretGlyphs,
    font_bridge: zero_engine::FontLoadBridge,
    nav_bridge: zero_engine::NavigationBridge,
    hist_bridge: zero_engine::HistoryBridge,
    indexed_db_handler: zero_engine::IndexedDbHandler,
    service_worker_client: Option<ServiceWorkerIpcClient>,
    async_callbacks_ready: Arc<AtomicBool>,
    import_map: Arc<std::sync::Mutex<Option<ImportMap>>>,
    // M3-S1c：DOM 快照共享槽（spawn 期创建传入——宿主 rect handler 与本线程桥共享）。
    dom_html: Arc<std::sync::Mutex<String>>,
    // 缺陷1（M3）：pending gBCR 布局视口 cell（spawn 期创建传入；SetViewportHint 命令臂写，
    // rect handler pending 分支读。renderer 真实视口同步源，(0,0) 未同步回落 shim 缺省）。
    rect_viewport: Arc<std::sync::Mutex<(u32, u32)>>,
    // BG-03 M2-S1：page fetch 在途登记（fetch 观测包装增减，本线程 Reset 臂 drain）。
    page_fetch_inflight: Arc<std::sync::Mutex<HashMap<String, usize>>>,
    // DC-2/M3：帧驱动 rAF 挂起数（shim `__zw_raf_interest` 回报，本线程 Reset 臂清零）。
    raf_interest: Arc<AtomicU64>,
    // T104 G2 返修 DF-1/DF-R1：最近页面脚本执行时刻（脚本执行臂 RAII 双点刷新）。
    script_last_activity_ms: Arc<AtomicU64>,
    // js-dom canvas 显示链路：与 WebView painter 共享的绘制侧 registry（runtime 构造期
    // 单实例注入）。此前本线程自建孤儿实例，页面 `__zw_canvas_op` 绘制恒不可见
    // （多进程路径 canvas 2D 位图从不进入绘制结果，2026-10-22 comp04a 脚手架批定位）。
    canvas_registry: std::sync::Arc<std::sync::Mutex<zero_engine::js_dom_bridge::CanvasRegistry>>,
    #[cfg(test)] execution_count: Arc<AtomicU64>,
) {
    // Stage 0 测量基建（perf-mem bilibili 装载轮）：`ZW_PROF_HIGH_RES_TIMER=1` 时把
    // Windows 系统定时器分辨率提到 1ms——`--prof` 的 tick 采样器走 OS 定时器，默认
    // 15.6ms 分辨率下实测 tick 间隔中位 15.7ms（p90 62ms）且 load 窗中段整段饿死
    //（target/v8prof-attr.mjs 密度图；Chrome Profiler 同窗 500µs 采样 9,065 个对照）。
    // 1ms 分辨率恢复采样密度后，函数级归因才有统计功效。进程级副作用（全局定时器
    // 加速）：仅显式 env 门控的测量运行启用，生产零变化；进程生命周期内不归还
    //（timeEndPeriod 省略——测量进程随退出销毁）。
    #[cfg(windows)]
    if std::env::var("ZW_PROF_HIGH_RES_TIMER").as_deref() == Ok("1") {
        #[link(name = "winmm")]
        unsafe extern "system" {
            fn timeBeginPeriod(ms: u32) -> u32;
        }
        // SAFETY: winmm timeBeginPeriod 为进程级定时器分辨率请求，单线程启动期调用，
        // 参数恒 1（合法范围 1-15）；无返回值消费面。
        unsafe {
            timeBeginPeriod(1);
        }
        tracing::info!("profiling high-res timer enabled (ZW_PROF_HIGH_RES_TIMER=1)");
    }
    let js_config = SandboxConfig {
        persistent_context: true,
        timeout_ms: TAB_JS_EXEC_TIMEOUT_MS,
        ..Default::default()
    };
    // js-dom R386：v8+quickjs 组合态（workspace feature 并集）下 `js_config` 双 move——
    // v8 分支 clone（镜像 tab_js_worker R84 同款修法；CI 单 feature 矩阵掩盖组合态编译断）。
    #[cfg(feature = "v8")]
    let mut sandbox: Box<dyn zero_script_sandbox::Sandbox> =
        Box::new(zero_script_sandbox::V8Sandbox::with_config(js_config.clone()).expect("V8 sandbox init"));
    #[cfg(all(feature = "quickjs", not(feature = "v8")))]
    let mut sandbox: Box<dyn zero_script_sandbox::Sandbox> =
        Box::new(zero_script_sandbox::QuickJSSandbox::with_config(js_config).expect("QuickJS sandbox init"));
    let page_url: Arc<std::sync::Mutex<String>> = Arc::new(std::sync::Mutex::new(String::from("about:blank")));
    register_dom_callbacks(&mut *sandbox, &mutations, &dom_html, &page_url, &canvas_registry, None);
    // handle→selector 正置表发布：renderer worker 的 handle 视图槽（gCS/gBCR pending
    // 增量级联）经 `sel_handle_map_snapshot` 预解析既有 handle，与 webview 侧发布通道
    // 同源；runtime apply 路径合并进同一 `handle_selector_map` Arc，worker 线程读到最新表。
    zero_engine::js_dom_bridge::publish_forward_handle_map(Some(Arc::clone(&handle_selector_map)));
    // 缺陷2（M3）：发布本线程 mutation 历史收件箱——此后 handle 属性/text/tag 读回调在
    // 当前批 miss 时经 sync_mutation_history_inbox 收宿主已应用批（R100 宿主半边接线；
    // 未接线前 drain 后 handle 属性读恒落空，probe7 实证）。
    zero_engine::js_dom_bridge::publish_mutation_history_inbox(Arc::clone(&history_inbox));
    // js-dom R100/R145 identity 桥（renderer 侧）：`__zw_handle_for_selector` selector→handle
    // 反查——createElement/cloneNode 产物（__zwHandle 锚定 listener store）在宿主按 selector
    // 派发（R2944 元素级 load/error、宿主事件）时经此命中 handle key。镜像 webview
    // `register_identity_bridge_callback`。worker 的 `handle_selector_map` 是 handle→selector
    // **正置**表（webview selector_handle_map 的倒置镜像，生产方 =
    // page_scripts::apply_recorded_mutations 的 handle_selectors merge）——反查按值匹配
    //（表随 createElement 数量线性，宿主派发低频，O(n) 扫描可接受）。
    // 已知边界：多个 handle 映射到同一 selector 时，HashMap 迭代序不定 → 命中任意一个
    //（webview 正置表为 last-write-wins，语义不同但同属「多孪生元素未定义锚定」；如需
    // 确定性，须在 merge 时维护 selector→handle 索引）。
    // 缺此注册时 renderer 宿主派发对动态创建元素恒 miss。
    {
        let sel_map = Arc::clone(&handle_selector_map);
        sandbox.register_callback(
            "__zw_handle_for_selector",
            Box::new(move |args: &[String]| -> String {
                let sel = args.first().map(String::as_str).unwrap_or("");
                sel_map
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .iter()
                    .find(|(_, mapped_sel)| mapped_sel.as_str() == sel)
                    .map(|(handle, _)| handle.clone())
                    .unwrap_or_default()
            }),
        );
    }
    // slice45：`__zw_selector_for_handle` handle→selector 正置桥——镜像 webview
    // `register_forward_identity_bridge_callback`。shim R51c 消零谓词
    //（`_zwHandleInHostSnapshot`：apply 后 remove 的 handle 节点按「host 快照真含」
    // 判定是否照常入 removed 表，part45 钉
    // handle_form_remove_document_query_stale_s45）依赖此向把 handle 锚回 selector
    // 后走 `__zw_contains` 核验；缺注册时谓词恒返 false（消零保持 = 修复前行为）。
    // worker 的 `handle_selector_map` 本就是 handle→selector 正置表，O(1) get。
    {
        let fwd_map = Arc::clone(&handle_selector_map);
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
    // S11（cdp-protocol value-only console 面）：覆盖引擎的 `__zw_console_log`（后注册者
    // 胜——execute 边界按注册序 re-bind 全局），tracing 行为保持 + 逐条推入共享队列供
    // renderer 主循环 drain → browser/headless（`Runtime.consoleAPICalled` 事件源）。
    {
        let console_queue = Arc::clone(&console_logs_for_worker);
        sandbox.register_callback(
            "__zw_console_log",
            Box::new(move |args: &[String]| -> String {
                let level = args.first().cloned().unwrap_or_else(|| "log".into());
                let text = args.get(1).cloned().unwrap_or_default();
                let args_json = args.get(2).cloned().unwrap_or_else(|| "[]".into());
                match level.as_str() {
                    "error" => tracing::error!("[console] {text}"),
                    "warn" => tracing::warn!("[console] {text}"),
                    "info" | "log" | "table" => tracing::info!("[console] {text}"),
                    _ => tracing::debug!("[console.{level}] {text}"),
                }
                if let Ok(mut q) = console_queue.lock() {
                    q.push((level, text, args_json));
                    if q.len() > 512 {
                        let drop = q.len() - 512;
                        q.drain(..drop);
                    }
                }
                String::new()
            }),
        );
    }
    // S16（cdp-protocol page.setContent）：`__zw_document_write_settled`——shim document.close()
    // 应用写内容后调用（spec：close() 解析结束触发 load 生命周期）；推入共享队列供 runtime
    // drain → browser/headless 重发 `Page.loadEventFired` 族（PW setContent 等待新 load）。
    {
        let settled_queue = Arc::clone(&doc_write_settled_for_worker);
        sandbox.register_callback(
            "__zw_document_write_settled",
            Box::new(move |_args: &[String]| -> String {
                tracing::debug!("document.write cycle settled");
                if let Ok(mut q) = settled_queue.lock() {
                    q.push(());
                }
                String::new()
            }),
        );
    }
    // `__zw_match_media` 宿主媒体上下文重注册（覆盖 register_dom_callbacks 的缺省 Light 版）——
    // renderer SetColorScheme/SetMediaType/SetViewport 更新共享 cell，matchMedia 求值即得
    // 用户偏好真值（CDP Emulation 面；S11 emulation.media）。
    {
        let media_ctx = Arc::clone(&media_ctx_for_worker);
        sandbox.register_callback(
            "__zw_match_media",
            Box::new(move |args: &[String]| -> String {
                let query = args.first().map(String::as_str).unwrap_or("");
                let width = args.get(1).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
                let height = args.get(2).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
                zero_engine::match_media_to_json_ctx(query, width, height, &media_ctx)
            }),
        );
    }
    // js-dom R386（DC-1 多进程生产路径收口）：worker 沙箱装原生 DOM 绑定——镜像 webview
    // `install_native_dom_bindings`（R384 default-on），使 renderer worker 的页面 JS↔DOM
    // 桥不再只走 polyfill 字符串桥。worker 的 DOM 真相是 `dom_html` 快照字符串（live
    // `Rc<RefCell<Document>>` 属 renderer 进程 webview 线程，不能跨线程），故从快照
    // re-parse（与 RectBridge handler 的确定性同源）。快照换代经 `SetDomSnapshot`/
    // `ResetDocumentState` 消费方刷新。
    install_worker_native_dom_bindings(&mut *sandbox, &dom_html);
    // S-B.0（native-dom-routing-rfc §5.1 B-0）：pending-aware attr 读源注入——原生
    // accessor（dom_bindings `read_reflected_attr` 非 id 面）经 `attr_fresh_attr_read`
    // 消费（零 marshaling 保 R3030 读后写）。Arc 身份跨导航 reset 稳定，bootstrap
    // 注入一次。v8 专属：dom_bindings 原生管线无 quickjs 等价导出（quickjs 走
    // polyfill 字符串桥，见 quickjs_dom_bindings 面）。
    #[cfg(feature = "v8")]
    {
        zero_engine::dom_bindings::set_pending_attr_read_source(
            std::sync::Arc::clone(&dom_html),
            std::sync::Arc::clone(&mutations),
        );
        // S-C.0（native-dom-routing-rfc §6.2）：原生写面 mutation 记录漏斗注入——原生
        // setAttribute/removeAttribute 写经 `record_attr_write` 以 unique selector 域
        // DomMutation 入队（renderer drain apply 消费契约同 shim 写面）。
        zero_engine::dom_bindings::set_mutation_record_sink(std::sync::Arc::clone(&mutations));
        // S-C.2（native-dom-routing-rfc §5.1）：身份桥 map 注入——原生 __zwHandle/
        // __zwSelector getter 反查 shim 身份（handle_selector_map 同源 Arc）。
        zero_engine::dom_bindings::set_identity_bridge_maps(std::sync::Arc::clone(&handle_selector_map));
    }
    let indexed_db_bridge = zero_engine::IndexedDbBridge::new(indexed_db_handler);
    indexed_db_bridge.register(&mut *sandbox, &page_url);
    if let Some(client) = service_worker_client {
        client.register_callbacks(&mut *sandbox);
    }
    register_module_compile_callback(&mut *sandbox, Arc::clone(&import_map));
    // Worker 外链脚本 / 动态 import 源：shim `__zw_fetch_script(pageUrl, src)` 同步取源
    // （data:/blob: 由 shim 自行处理）。直联 ResourceLoader 同 media_http_bytes，JS
    // worker 线程阻塞等待；未命中或非 JavaScript MIME 返回空串。缺此回调时
    // Worker 构造器静默不执行脚本（PDF.js 等依赖外链 worker 的页面永久挂起）。
    {
        let page_url_for_script = Arc::clone(&page_url);
        sandbox.register_callback(
            "__zw_fetch_script",
            Box::new(move |args: &[String]| -> String {
                let page = args.first().map(String::as_str).unwrap_or("");
                let src = args.get(1).map(String::as_str).unwrap_or("");
                let base = if page.is_empty() {
                    page_url_for_script.lock().map(|url| url.clone()).unwrap_or_default()
                } else {
                    page.to_string()
                };
                let resolved = zero_engine::resolve_document_url(&base, src);
                script_http_source(&resolved).unwrap_or_default()
            }),
        );
    }
    // P1a gBCR（Slice 1）：RectBridge 注 `__zw_getBoundingClientRect(identity)` 同步回调。
    // handler 解析 identity(selector) → NodeId（fresh-parse dom_html，与渲染管线确定性一致）
    // → 查 rect_snapshot。kill-switch `ZW_REAL_RECT=0` 关闭（回落零 rect = 当前行为，零回归）。
    if real_rect_enabled() {
        let rect_bridge = RectBridge::new();
        rect_bridge.register(&mut *sandbox);
        // IO rect 批量读（perf-mem bilibili 装载轮）：`__zw_getBoundingClientRect_batch`
        // 同步回调——IO 派发微任务内 N target 一次往返。同 turn 布局不可变（派发循环
        // 无 DOM 变更），批量与逐项读恒等；shim 无此回调名时逐项回落零回归。
        // kill-switch `ZW_IO_RECT_BATCH=0` 不注册（回落单读路径）。
        if io_rect_batch_enabled() {
            rect_bridge.register_batch(&mut *sandbox);
        }
        // 缺陷1（M3）：pending 样式写下 worker 侧有效视图布局（CSSOM View update style and
        // layout steps——同任务 style.X= 后 gBCR 不再读渲染前旧 rect）；无 pending 时与旧纯
        // snapshot 路径逐字节一致。kill-switch `ZW_RECT_PENDING_LAYOUT=0` 整面回落旧 handler。
        rect_bridge.set_handler(make_effective_dom_rect_handler(
            Arc::clone(&dom_html),
            Arc::clone(&mutations),
            Arc::clone(&rect_snapshot),
            Arc::clone(&handle_selector_map),
            Arc::clone(&rect_viewport),
        ));
        // k217：`__zw_getScrollOverflowArea(identity)` 同步回调——shim scrollWidth/Height
        // 先探此回调取 scrolling area 真值（css-overflow-3 §scrollable）；未命中回落 client
        // 近似（零回归）。kill-switch `ZW_SCROLL_OVERFLOW=0` 时 fill 产空表（同回落）。
        rect_bridge.register_scroll_overflow(&mut *sandbox);
        rect_bridge.set_scroll_handler(zero_engine::make_dom_html_scroll_overflow_handler(
            Arc::clone(&dom_html),
            Arc::clone(&scroll_overflow_snapshot),
            Arc::clone(&handle_selector_map),
        ));
    }
    // P1a elementFromPoint：`ElementFromPointBridge` 注 `__zw_elementFromPoint(x, y)` 同步回调。
    // 回调锁内 clone `Arc<HitTestCache>`（renderer render 后 swap 进共享槽）→ `hit_test_element`
    // + `selector_from_element_hit` → 稳定选择器。未注入 cache / 无命中 → 空串（shim 返 null）。
    let element_from_point_bridge = ElementFromPointBridge::new(element_from_point_cache);
    element_from_point_bridge.register(&mut *sandbox);
    sandbox.register_callback("__zw_paintedCaret", Box::new(move |args| caret_glyphs.lookup(args)));
    // P1b S1/S3：AsyncResolver（跨线程 resolve Promise）+ FetchBridge（__zw_fetch 注册 +
    // handler cell）。fetch_bridge 经 SetFetchHandler 命令在 WebView 初始化后注入生产 handler
    // （chicken-and-egg——js_worker spawn 早于 WebView）；未注入时 __zw_fetch resolve 错误 Promise。
    let resolver = AsyncResolver::new({
        let tx = Arc::new(std::sync::Mutex::new(cmd_tx));
        move |id, result| {
            let _ = tx.lock().unwrap().send(JsWorkerCommand::ResolveAsyncCallback {
                id: id.to_string(),
                result: result.to_string(),
            });
        }
    });
    let fetch_bridge = FetchBridge::new(resolver.clone());
    fetch_bridge.register(&mut *sandbox);
    // t8k：WebSocket bridge——__zw_ws_connect/send/close/next 注册。生产宿主经 SetWsHandler
    // factory 注入（host 需 bridge 的 emitter 推事件，两步构造解 chicken-and-egg）；未注入时
    // 连接快速失败（err+close，fetch no-handler 同型）。
    let ws_bridge = WsBridge::new(resolver.clone());
    ws_bridge.register(&mut *sandbox);
    // R2949 FontFace.load() 桥——__zw_load_font 回调 push 请求到共享队列（runtime drain 后 fetch+register+resolve）。
    font_bridge.register(&mut *sandbox);
    // R3058 JS 跨文档导航桥——__zw_request_navigate 回调 push URL 到共享队列（runtime drain 后 handle_navigate）。
    nav_bridge.register(&mut *sandbox);
    // T5/P10 页面 history 遍历桥——__zw_request_history_traverse 回调 push delta 到共享队列
    //（runtime drain 后 HistoryTraverse IPC 发主进程 shell 栈提交遍历）。
    hist_bridge.register(&mut *sandbox);
    // P1b S5：TimerBridge 注 __zw_setTimeout——shim setTimeout/setInterval 真实延迟
    // （子线程 sleep + resolver.resolve → __zwResolveCallback 调用 JS 回调）。
    let timer_bridge = TimerBridge::new(resolver);
    timer_bridge.register(&mut *sandbox);
    // DC-2/M3：帧驱动 rAF 兴趣登记——shim 在 rAF 注册/取消/tick 末回报挂起数（参数 0 =
    // 无挂起）。无条件注册（开关在 shim `__ZW_RAF_FRAME_DRIVEN` 分支，OFF 模式不调用
    // 零开销；同 TimerBridge 先例），使测试可 JS 侧注 flag 直驱（env set_var 并行竞态规避，
    // renderer_js_worker_raf_tick_fires_frame_driven_callbacks 同款）。主循环节拍泵读
    // 同一 Arc（spawn 期创建）决定是否派发 `__zw_raf_tick`。
    let raf_interest_for_cb = Arc::clone(&raf_interest);
    sandbox.register_callback(
        "__zw_raf_interest",
        Box::new(move |args: &[String]| -> String {
            let n: u64 = args.first().and_then(|s| s.parse().ok()).unwrap_or(0);
            raf_interest_for_cb.store(n, Ordering::Relaxed);
            String::new()
        }),
    );
    // R2713b：帧驱动 rAF 开关——execute shim 前注入 globalThis.__ZW_RAF_FRAME_DRIVEN
    //（shim 据此分支 rAF 同步 stub / 帧驱动）。默认注入（P9b 产品默认）；显式 opt-out
    //（=0/false/off，诊断/对照测量）不注入 → shim `|| false` → 同步 stub。
    if raf_frame_driven_enabled() {
        let _ = sandbox.execute("globalThis.__ZW_RAF_FRAME_DRIVEN = true;");
    }
    // js-dom R386：原生绑定 install 踪迹（bootstrap install 置 true）。renderer worker 的
    // `ResetDocumentState` 走 `sandbox.reset_context()`（context 销毁重建）→ 置 false，
    // 下一快照换代全量重 install。
    let mut native_installed = true;
    // t8n：`__zwVideoBridge` 门面武装踪迹——SetVideoPlayers 到达时置位；ResetDocumentState
    // 的 context 重建会丢一次性 execute 的门面全局（native 回调表自动重挂，门面不会），
    // shim 重装后按此踪迹补挂（`video_bridge_facade_script`）。
    let mut video_bridge_armed = false;
    // S-A.0（native-dom-routing-rfc §5 S-A）：原生路由实验面 flag——**shim 装载前置位**
    //（part01c 尾引导臂在 shim 装载时读 `__ZW_NATIVE_ROUTE` 外布 `__zwNativeDoc`）。
    // 默认关零变化；context 重建重装载处同款（下方 ResetDocumentState 臂）。
    if native_route_enabled() {
        let _ = sandbox.execute("globalThis.__ZW_NATIVE_ROUTE = 1;");
    }
    // JHD 影子装载前置（js-heap-dom-rfc §5.5 迁移期并存形态）：kernel 装载 + host
    // 桥回调注册；页面仍用 shim document，JHD 树经 `__jhdBootstrapFromHost` 每次
    // 快照换代重建（apply_dom_snapshot_arm）——影子对照验证域等价性。默认关。
    if zero_engine::js_dom_jhd::jhd_enabled() {
        let _ = sandbox.execute("globalThis.__ZW_JHD = 1;");
        if let Err(e) = sandbox.execute(zero_engine::js_dom_jhd::kernel_script()) {
            tracing::error!("JHD kernel init failed: {e}");
        }
        zero_engine::js_dom_jhd::install_jhd_host_bridge(&mut *sandbox, &dom_html);
    }
    let shim = generate_js_dom_shim();
    if let Err(e) = sandbox.execute(shim) {
        tracing::error!("JS DOM shim init failed: {e}");
    }
    // ②C'（renderer 信任边界 ②）：非测试模式在页面脚本前删除 `__zw*` 特权 mutator 页面
    // 可见全局（counter-plugin；shim 定义保留、内部消费闭包化）。测试模式（runner/自动
    // 化派生链 env）跳过，testdriver stub 钩子原样。context 重建的重装载处同款（下方）。
    if !shim_test_mode_enabled()
        && let Err(e) = sandbox.execute(counter_plugin_script())
    {
        tracing::error!("JS DOM privilege counter-plugin init failed: {e}");
    }
    // t2-pb1 fix#19：动态外链脚本由宿主通路取回（runtime execute_new_dynamic_scripts/
    // tick_dynamic_scripts——no-cors 脚本语义 + 元素事件派发）；shim R387b 的页面 fetch
    //（cors 语义）分支让位，避免双执行/双事件（part04 R387b 读此旗标；reset 重建后重置，
    // 见 ResetDocumentState 臂。browser 单进程路径不置旗标，R387b 照常）。
    let _ = sandbox.execute("globalThis.__zwHostDynamicScripts = true;");
    let mut viewport_hint: (u32, u32) = (0, 0);

    // t2-pb1 fix#5：命令分派环——优先通道（页面生命周期派发）在每条命令边界先于普通
    // 队列被处理。真实浏览器中 DOMContentLoaded/load 在解析/资源 settle 即派发，不被脚本
    // 发起的异步续体推迟；本 worker 原先单 FIFO 通道，bilibili 脚本阶段遗留的 promise/
    // timer 续体级联（单臂最长 2.6s）把已入队的 DCL Execute 压 7-25s → 导航 15s 超时
    // ERR_FAILED。仅调序不并行：生命周期派发仍在本 worker 串行执行。
    // fix#18：被「醒来再查」搁置的普通命令与快照屏障扫描出的普通命令——优先通道
    // 清空后立即按原序补跑（r2946 屏障前 held_normal 单槽，屏障需要多槽 stash）。
    let mut deferred_normal: VecDeque<JsWorkerCommand> = VecDeque::new();
    // r2946 快照屏障：优先命令 picked 时，普通通道里**提交序更早**（seq 更小）的
    // SetDomSnapshot 必须先应用。fix#21 的有界等待（250ms）在 worker 忙臂/bootstrap
    // 超时放行后，快照滞留普通通道，而 fix#12 fire-and-forget 生命周期派发 + fix#18
    // 醒来再查让优先命令先于快照执行——body onload 反射（按页 URL 去重）在安装前
    // 的空 DOM 上跑一次即被钉死，<body onload> 永不触发（r2946 单测全量腿实证：
    // solo 0.06s 恒过、239 连跑必挂 30s 窗）。屏障在 worker 端恢复「优先命令不越过
    // 更早提交快照」不变式，
    // 一个 guard 覆盖全部 fire-and-forget 优先派发（生命周期/资源/字体/动画/过渡）。
    // F1 返修：屏障不只是快照本身——是 drain 序列截至最后一个更早快照的**前缀**
    // （含此前提交的普通命令，通道原序；跨轮再归并 deferred_normal 于头部），随后
    // 才是 barrier_prio；post 部分（提交序晚于屏障）保持优先先取。
    // t-g2b R1+R2 修订（2026-11-13）：prefix 收缩为**仅切点快照本身**——切点前提交的
    // 普通命令（Execute 臂链）改落 deferred_normal 原序补跑，切点前的中间快照按
    // latest-wins 跳过（落 post 会在优先命令后以旧态覆盖新态）。F1 的全量前缀在
    // 渲染循环持续发快照的真实页面（github）上把 prio eval 压到 19-30s 级臂链之后
    // （g9/g11 三轮实证 75s+ 死区）；快照应用不被早提交臂阻塞 = DevTools 宿主动作
    // 中间态语义。fix#12 生命周期语义不变（优先命令仍等**最新**早快照，r2946 单测钉）；
    // 早臂 mutation 经臂末 drain 由后续快照回流，无覆盖丢失。
    let mut barrier_prefix: VecDeque<JsWorkerCommand> = VecDeque::new();
    let mut barrier_prio: Option<JsWorkerCommand> = None;
    // t2-pb1 F1：复位臂存活的滞留命令本地续派队列。不经通道回送（fix#20 的自馈送
    // 教训在此结构性免疫），且通道回送会让复位臂执行期间新到的命令插队到回送命令
    // 之前、破坏快照+执行的成对序——本地队列保持原相对序，下一轮分派最先消费。
    let mut retained_after_reset: VecDeque<JsWorkerCommand> = VecDeque::new();
    // t-g2b R4：自动化求值快照的 lazy-supersede 标记——最近一次 AutomationEval
    // 应用快照的提交代际。其后到达的更早提交 SetDomSnapshot 按 latest-wins 跳过
    // 应用（eval 快照更新，旧快照落地会以旧态覆盖新态）；Reset 臂清零。
    let mut automation_snapshot_seq: Option<u64> = None;
    let mut census = WorkerCensus::new();
    // T109 G2：压还账（worker 线程本地）——[`JsWorkerCommand::V8PressureRelease`] 臂
    // 写、[`JsWorkerCommand::ProbeHeapSpaces`] 仪拍臂读，同线程命令边界顺序执行，
    // plain struct 足够。gate 关闭恒零值＝仪拍行不追加字段（与基线字节恒等）。
    let mut v8_release_account = V8ReleaseAccount::default();
    // OPTIMIZATION：首次导航复用 bootstrap 已装入 shim 的 pristine 上下文——
    // bootstrap 已完成原生绑定 install + shim/counter-plugin 装载 + 宿主旗标注入；
    // 在无页面脚本/快照落地前 ResetDocumentState 重建 context 再重放 17MB shim 与
    // 现有状态等价（实测 shim 重装 ~95ms/bilibili fresh profile 首载）。
    // 任何脏化命令置 false；Reset 臂处理后恢复 true（新文档 pristine 起点）。
    let mut document_context_pristine = true;
    loop {
        let next_cmd = 'dispatch: loop {
            // F1：复位臂存活的滞留命令按原序先于一切新到命令续派。
            if let Some(cmd) = retained_after_reset.pop_front() {
                if let JsWorkerCommand::Execute { seq, .. } = &cmd
                    && let Some(snapshot) = take_retained_snapshot_before(&mut retained_after_reset, *seq)
                {
                    retained_after_reset.push_front(cmd);
                    break 'dispatch Some(snapshot);
                }
                break 'dispatch Some(cmd);
            }
            // t-g2b R4：自动化求值独立通道——retained 之后、屏障 drain 之前最先检查。
            // p64 定谳：barrier_prefix 非空期间分派环每轮只 pop 一条臂即回顶，prio_rx
            // 在整个 drain 期间不被检查（51 条 3.8-24.7s 气球臂 stash ≈200s 饿死后续
            // eval）。求值自带提交时快照单臂内 apply→execute，此处抢占不被臂链阻塞；
            // 交互路径（HandleOp/点击族）的 prio 对仍走既有屏障序不变。
            if let Ok(cmd) = automation_rx.try_recv() {
                break 'dispatch Some(cmd);
            }
            // r2946 屏障前缀（t-g2b R1）：仅切点快照本身先应用，随后才是被屏障让位
            // 的优先命令；快照前提交的普通命令已随 post 归入 deferred_normal 原序补跑。
            if let Some(cmd) = barrier_prefix.pop_front() {
                break 'dispatch Some(cmd);
            }
            if let Some(cmd) = barrier_prio.take() {
                break 'dispatch Some(cmd);
            }
            // 优先命令先取（每轮一条；循环回到顶部即继续清空）。picked 时做快照屏障
            // 扫描：普通通道非阻塞 drain，按最后一个更早快照切前缀；有前缀时连同
            // deferred_normal 先派发，post 部分（优先通道清空后补跑）入 deferred_normal。
            if let Ok(cmd) = prio_rx.try_recv() {
                if let Some(prio_seq) = prio_snapshot_barrier_seq(&cmd) {
                    let (prefix, post) = take_snapshot_barrier(prio_seq, &cmd_rx, None);
                    if !prefix.is_empty() {
                        // F1 返修：deferred_normal 是前轮 drain 的尾部，提交序先于本轮
                        // drain 全部内容（通道 FIFO 跨 drain 单调），故整体排在新前缀
                        // 头部——新发现的快照只越过它之后提交的命令，不越前轮 stash。
                        let mut merged = std::mem::take(&mut deferred_normal);
                        merged.extend(prefix);
                        barrier_prefix = merged;
                        deferred_normal = post;
                        barrier_prio = Some(cmd);
                        continue 'dispatch;
                    }
                    deferred_normal.extend(post);
                }
                break 'dispatch Some(cmd);
            }
            if let Some(cmd) = deferred_normal.pop_front() {
                break 'dispatch Some(cmd);
            }
            match cmd_rx.recv_timeout(WORKER_IDLE_POLL) {
                Ok(cmd) => {
                    // t2-pb1 fix#18：recv 醒来后必须再查一次优先通道。原实现只在阻塞前
                    // 查 prio（check-then-block 竞态窗口）：fix#12 把生命周期派发改为
                    // fire-and-forget 后，紧随优先提交到达的普通命令（单测探针、页面
                    // 后续脚本）可越过 DCL/load 先行执行——r2943 类单测探针读到
                    // 「提交顺序即执行顺序」破坏后的旧状态，四例齐失败。搁置普通命令
                    // 一轮，下一轮循环优先队列清空后在此处补跑。
                    // r2946：刚醒来的普通命令本身可能就是更早提交的快照——与通道 drain
                    // 内容一起切前缀，不落 held 单槽。
                    // t-g2b R4：唤醒再查先让自动化求值（优先级高于 prio 对——屏障
                    // drain 期间求值本就抢占）；醒来的普通命令搁置回 stash 尾，其
                    // 提交序晚于 stash 既有内容，push_back 保持 FIFO 归并（DEF-1）。
                    if let Ok(auto_cmd) = automation_rx.try_recv() {
                        deferred_normal.push_back(cmd);
                        break 'dispatch Some(auto_cmd);
                    }
                    if let Ok(prio_cmd) = prio_rx.try_recv() {
                        if let Some(prio_seq) = prio_snapshot_barrier_seq(&prio_cmd) {
                            let (prefix, post) = take_snapshot_barrier(prio_seq, &cmd_rx, Some(cmd));
                            if !prefix.is_empty() {
                                // F1 返修：归并规则同上——前轮 stash 先于本轮前缀。
                                let mut merged = std::mem::take(&mut deferred_normal);
                                merged.extend(prefix);
                                barrier_prefix = merged;
                                deferred_normal = post;
                                barrier_prio = Some(prio_cmd);
                                continue 'dispatch;
                            }
                            deferred_normal.extend(post);
                        } else {
                            deferred_normal.push_back(cmd);
                        }
                        break 'dispatch Some(prio_cmd);
                    }
                    break 'dispatch Some(cmd);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue 'dispatch,
                Err(mpsc::RecvTimeoutError::Disconnected) => break 'dispatch None,
            }
        };
        let Some(cmd) = next_cmd else { break };
        if document_context_pristine && command_dirties_document_context(&cmd) {
            document_context_pristine = false;
        }
        // t7 诊断基座：命令处理全程计时，Drop 入账（关闭时零开销跳过）。
        // P102 诊断：Execute 臂起始即落脚本标识（len+head），完成时落耗时——
        // 30s 看门狗臂归因到提交方；start 无配对 done = 卡在原生宿主回调。
        // T91：sink 模式下导航相五类臂逐臂落 start/done 行并带 epoch 毫秒时间戳
        // （载入相归因，T90 挂账）；sink 关闭时仅一次 bool 分支，无 format / Instant。
        let sink_on = census.sink.is_some();
        let identity = match (&cmd, sink_on) {
            (JsWorkerCommand::Execute { script, .. } | JsWorkerCommand::AutomationEval { script, .. }, true) => {
                Some(execute_script_label(script))
            }
            _ => None,
        };
        let mark_kind = if sink_on {
            WorkerCensus::arm_line_kind(&cmd)
        } else {
            None
        };
        if let Some(kind) = mark_kind {
            census.write_sink(&arm_start_line(kind, identity.as_deref()));
        }
        // t-p103 D2-1：批决议附加条目经 as_mut 入账，故需 mut。
        let mut _census = census.enabled.then(|| WorkerCensusGuard {
            census: &mut census,
            kind: WorkerCensus::kind(&cmd),
            identity,
            mark_kind,
            started: std::time::Instant::now(),
        });
        match cmd {
            // T66：唤醒令牌本身无工作——分派环回顶先清优先队列（令牌唯一职责）。
            // census 守卫已在上方建账，走 Drop 入账（零耗时）。
            JsWorkerCommand::WakePrio => {}
            JsWorkerCommand::Execute { script, reply, seq } => {
                #[cfg(test)]
                execution_count.fetch_add(1, Ordering::Relaxed);
                // T104 G2 返修 DF-1/DF-R1：脚本执行活动沿——RAII 守卫包裹 isolate 推进
                // （脚本主体；定时器/fetch/promise 续体走 ResolveAsyncCallback 臂，同
                // recency 锚——RC-F1 复核勘定），acquire/Drop 双点刷新最近执行时刻。
                let _script_activity = ScriptActivityGuard::acquire(&script_last_activity_ms);
                run_script_arm(&mut *sandbox, &script, reply, seq, &page_url, &script_errors_for_worker);
            }
            JsWorkerCommand::AutomationEval {
                snapshot,
                script,
                reply,
                seq,
            } => {
                // t-g2b R4：单臂内 apply→execute 原子序——eval 锚定提交时宿主视图，
                // 不依赖与快照命令的通道 FIFO 成对序（p64：屏障 drain 中抢占执行即
                // 此语义）。快照应用置 lazy-supersede 标记（见 SetDomSnapshot 臂）。
                if let Some(AutomationEvalSnapshot {
                    html,
                    url,
                    external_css,
                    external_css_entries,
                }) = snapshot
                {
                    apply_dom_snapshot_arm(
                        &mut *sandbox,
                        html,
                        url,
                        external_css,
                        external_css_entries,
                        &import_map,
                        viewport_hint,
                        &page_url,
                        &dom_html,
                        &handle_selector_map,
                        &mut native_installed,
                    );
                    automation_snapshot_seq = Some(seq);
                }
                // DF-1 扩臂：AutomationEval 同为 isolate 推进面（快照 apply + 脚本执行），
                // 与 Execute 臂同 recency 锚。
                let script = wrap_automation_frame_script(&script);
                let _script_activity = ScriptActivityGuard::acquire(&script_last_activity_ms);
                run_script_arm(&mut *sandbox, &script, reply, seq, &page_url, &script_errors_for_worker);
            }
            JsWorkerCommand::ExecuteModule {
                source,
                url,
                cache_key,
                deps,
                reply,
                ..
            } => {
                // T104 G2 返修 DF-1：模块执行同属脚本执行（编译+求值推进 isolate），
                // 与 Execute 臂同 recency 锚——trim 面不区分脚本形态。
                let _script_activity = ScriptActivityGuard::acquire(&script_last_activity_ms);
                // P6：按本代页面 import map 编译（裸说明符 import 经映射键命中注册模块）。
                let map_opt = import_map.lock().ok().and_then(|g| g.clone());
                let result =
                    execute_module_in_sandbox(&mut *sandbox, &source, &url, &cache_key, &deps, map_opt.as_ref());
                let _ = reply.send(result);
            }
            JsWorkerCommand::SetDomSnapshot {
                html,
                url,
                external_css,
                external_css_entries,
                reply,
                seq,
            } => {
                // t-g2b R4 lazy supersede：更新代际的自动化快照已应用时，更早提交的
                // 全量快照按 latest-wins 跳过应用（落地会以旧态覆盖新态）；有界等待
                // 回执照发（fire-and-forget 优先快照无 reply，无释放义务）。
                if automation_snapshot_seq.is_some_and(|mark| seq < mark) {
                    if let Some(reply) = reply {
                        let _ = reply.send(());
                    }
                } else {
                    apply_dom_snapshot_arm(
                        &mut *sandbox,
                        html,
                        url,
                        external_css,
                        external_css_entries,
                        &import_map,
                        viewport_hint,
                        &page_url,
                        &dom_html,
                        &handle_selector_map,
                        &mut native_installed,
                    );
                    // t2-pb1 fix#21：快照应用完成回执（set_dom_snapshot 有界等待此应答）。
                    if let Some(reply) = reply {
                        let _ = reply.send(());
                    }
                }
            }
            JsWorkerCommand::ResolveAsyncCallback { id, result } => {
                // T104 G2 返修 RC-F1/DF-R1：定时器（TimerBridge）/fetch/Ws 共用
                // AsyncResolver，回调与 promise 续体 JS（__zwResolveCallback＋microtask
                // checkpoint）在本臂推进 isolate——与 Execute/ExecuteModule 同 recency 锚，
                // 覆盖批吸取＋切片执行＋压回全程；缺此守卫则 setInterval 稳态活跃页窗内
                // 不锚定（定时器腿误 trim）。
                let _script_activity = ScriptActivityGuard::acquire(&script_last_activity_ms);
                // P1b S1：跨线程 marshal 到此——在 JS worker 线程调 resolve_async_callback
                // （执行 shim 的 __zwResolveCallback resolve Promise）。
                // t-p103 D2-1：promise 密集页面（fetch/定时器续体链）每跳 = 一次命令
                // 往返 + 一次完整 shim 求值（~0.24ms/跳），密集期 5s 窗 ~2 万跳把
                // worker 顶到 busy=99%，eval/定时器/帧发布全部饿死。此处先把连续
                // 兄弟决议吸取成一批（上限 [`RESOLVE_BATCH_MAX`] 防饿死其他命令；
                // 先收集后处理——2026-10-02 排空循环自馈送 learning 模板），切片批
                // 执行（T86 FIX A，见下）；批内保序 = FIFO 提交序。吸取遇非 Resolve
                // 命令即停，
                // 压回 deferred_normal 队尾（P103 返修 DEF-1）：deferred_normal 存的是
                // 前轮屏障扫描 stash 的命令，提交序先于本轮从通道 drain 到的一切
                // （含本 aside，见 F1 返修注释），aside 必须排在其后；该命令相对
                // 之后才 drain 到的命令仍更早（FIFO），push_back 同时保持这一侧序
                // （禁同通道重排队）。census n= 经 record_batch_extras 入账（T86 FIX A
                // 起：只计本臂实际执行条数，压回余量在重入臂自计）。
                let mut batch = vec![(id, result)];
                // T86 FIX A：重入臂先批量吸取 stash 前部连续决议（上轮预算超限的
                // 压回余量）——否则 stash 每轮分派只消费 1 条，决议风暴期 stash
                // 后继命令长期滞留。遇非 Resolve 保持原位即停：其提交序早于本臂
                // 通道吸取内容，必须先于本臂派发。决议越过 stash 中更晚提交的
                // 非决议命令与 DEF-1 现行语义一致（批化本就允许批内决议越过
                // aside 执行）。
                let mut stash_len = 0usize;
                while batch.len() < RESOLVE_BATCH_MAX {
                    match deferred_normal.pop_front() {
                        Some(JsWorkerCommand::ResolveAsyncCallback { id, result }) => {
                            batch.push((id, result));
                            stash_len += 1;
                        }
                        Some(other) => {
                            deferred_normal.push_front(other);
                            break;
                        }
                        None => break,
                    }
                }
                let mut aside = None;
                while batch.len() < RESOLVE_BATCH_MAX {
                    match cmd_rx.try_recv() {
                        Ok(JsWorkerCommand::ResolveAsyncCallback { id, result }) => batch.push((id, result)),
                        Ok(other) => {
                            aside = Some(other);
                            break;
                        }
                        Err(_) => break,
                    }
                }
                // T86 FIX A：切片执行 + 时间预算（evidence/t86/ 定谳：64 条一臂实测
                // 27-43s 不可中断，优先通道生命周期派发整臂饿死）。按 [`RESOLVE_SLICE`]
                // 分片调用 sandbox 批（批内本就逐条 call + 每条 microtask checkpoint，
                // 分片语义精确等价），预算超限即停；至少执行 1 片（单决议级联成本
                // 属 T87 范畴，切片不拆单决议）。
                let arm_start = std::time::Instant::now();
                let mut done = 0usize;
                while done < batch.len() {
                    let end = (done + RESOLVE_SLICE).min(batch.len());
                    sandbox.resolve_async_callbacks_batch(&batch[done..end]);
                    done = end;
                    if arm_start.elapsed() >= RESOLVE_BUDGET {
                        break;
                    }
                }
                async_callbacks_ready.store(true, Ordering::Release);
                // census 只计本臂实际执行条数：压回余量在重入臂自计，stash 重入不双计。
                if let Some(guard) = _census.as_mut() {
                    let kinds: Vec<&'static str> = batch[1..done]
                        .iter()
                        .map(|(_, r)| resolve_async_kind(r.len()))
                        .collect();
                    guard.record_batch_extras(&kinds);
                }
                // 预算超限余量按来源分段压回（DEF-1 侧序不变式）：dn 段占
                // batch[1..=stash_len]（含末端 batch[stash_len]），提交序早于既有
                // stash 尾部内容（含屏障扫描 sweep 进来的非决议命令）——未执行余量
                // 原序插回队首；通道段 batch[stash_len+1..] 提交序晚于全部既有
                // stash（同一 FIFO 通道先收先处理）——余量 push_back，aside（更晚
                // 收到）其后。边界 off-by-one 会把 dn 段末端件误判为通道段压到既有
                // stash 之后（T86 实证 ords R12/R11 换序：dn=[R1..R12,E1] 吸取停于
                // E1 后，R12 误压至 E1 后、R11 连锁换序）。batch[0] 恒在首片执行
                // （done ≥ 1），不落入任何余量段。
                if done <= stash_len {
                    for (id, result) in batch[done..stash_len + 1].iter().rev() {
                        deferred_normal.push_front(JsWorkerCommand::ResolveAsyncCallback {
                            id: id.clone(),
                            result: result.clone(),
                        });
                    }
                }
                for (id, result) in batch[done.max(stash_len + 1)..].iter() {
                    deferred_normal.push_back(JsWorkerCommand::ResolveAsyncCallback {
                        id: id.clone(),
                        result: result.clone(),
                    });
                }
                if let Some(other) = aside {
                    // DEF-1：aside 提交序晚于 deferred_normal 既有 stash（前轮 drain
                    // 尾部），只能 push_back；push_front 会让更晚提交的命令先执行
                    // （实测 ords 逆序 3/3 复现）。
                    deferred_normal.push_back(other);
                }
            }
            JsWorkerCommand::SetFetchHandler { handler } => {
                // P1b S3：注入 fetch handler（renderer 在 WebView 初始化后发送）。
                fetch_bridge.set_handler(handler);
            }
            JsWorkerCommand::SetWsHandler { factory } => {
                // t8k：注入生产 WS 宿主（factory 消费 bridge emitter）。
                let host = factory(ws_bridge.emitter());
                ws_bridge.set_host(host);
            }
            JsWorkerCommand::SetVideoPlayers { registry, pump_clock } => {
                // M2c 后续：注册宿主桥回调族 + 注入 __zwVideoBridge JS 门面（镜像
                // browser tab_js_worker 同名分支——多进程路径媒体播放真值面）。
                // M3 切片 2（D4）：pump_clock 注入——桥 play 锚与 renderer 主循环
                // 泵 tick 同源（扩批 XXV 原点错位缺陷的 renderer 路径消除）。
                // t8o：媒体源供给方在位——IDL setter 形态动态 src 经 provider 直联
                // GET 补登记（renderer 进程直接联网，同 default_fetch_handler）。
                video_bridge_armed = true;
                zero_webview::video_registry::register_video_bridge_callbacks(
                    &mut *sandbox,
                    registry,
                    Some(renderer_media_source_provider()),
                    pump_clock,
                );
            }
            JsWorkerCommand::SetWebAudio { registry } => {
                // media-audio M3：注册 Web Audio 宿主桥（`__zwWA*` 回调族——多进程
                // 路径 AudioContext 最小面 NullSink 可观测，镜像 browser 路径）。
                zero_webview::webaudio_registry::register_webaudio_bridge_callbacks(&mut *sandbox, registry);
            }
            JsWorkerCommand::SetViewportHint { width, height } => {
                viewport_hint = (width, height);
                // 缺陷1（M3）：同步 pending gBCR 布局视口 cell（rect handler 读）。
                if let Ok(mut cell) = rect_viewport.lock() {
                    *cell = (width, height);
                }
                zero_engine::js_dom_bridge::set_pending_layout_viewport(width, height);
                let guard = format!(
                    "if (typeof __zw_user_resize === 'function' && (globalThis.innerWidth !== {width} || globalThis.innerHeight !== {height})) __zw_user_resize({width}, {height});"
                );
                let _ = sandbox.execute(&guard);
            }
            JsWorkerCommand::ResetDocumentState { reply, seq: reset_seq } => {
                // t2-pb1 fix#11：导航复位清队——旧文档残留的命令随 context 重建一并丢弃
                // （real browser：新文档的任务队列不继承旧文档队列；被丢弃 Execute 的
                // reply 通道随之关闭，调用方即刻得到错误而非排队悬挂）。
                // t2-pb1 F1（首轮缺陷审查 2026-10-02）：清队按命令**提交代际**（seq）判定，
                // 不按「Reset 处理时刻」——Reset 滞留长臂之后时，复位提交**之后**入队的新
                // 文档快照/脚本/生命周期命令排在 Reset 之后，按时刻清队会把它们当残留丢弃
                // （连 reply 一起），新文档 JS 整体静默死亡（video 页 ready:false/videoCount:0
                // 证据吻合）。存活判定见 `survives_document_reset`；丢弃即 drop 整条命令，
                // 其 reply 发送端随之关闭（fix#21 等待方即刻放行）。
                while let Ok(cmd) = prio_rx.try_recv() {
                    if survives_document_reset(&cmd, reset_seq) {
                        retained_after_reset.push_back(cmd);
                    }
                }
                // t-g2b R4：自动化通道同款清队——快照携带求值按提交代际存活/丢弃
                //（新文档求值续派，旧文档求值连 reply 一起丢弃）；lazy-supersede
                // 标记随文档代际清零（存活续派件经 AutomationEval 臂重新置位）。
                while let Ok(cmd) = automation_rx.try_recv() {
                    if survives_document_reset(&cmd, reset_seq) {
                        retained_after_reset.push_back(cmd);
                    }
                }
                automation_snapshot_seq = None;
                // fix#18/r2946：搁置普通命令与快照屏障暂存命令（屏障前缀、被让位的
                // 优先命令、drain 尾部）同属复位时刻的旧队列，按同代际判定
                // 续派或丢弃——屏障不改变复位清队语义。
                for cmd in barrier_prefix
                    .drain(..)
                    .chain(barrier_prio.take())
                    .chain(deferred_normal.drain(..))
                {
                    if survives_document_reset(&cmd, reset_seq) {
                        retained_after_reset.push_back(cmd);
                    }
                }
                while let Ok(cmd) = cmd_rx.try_recv() {
                    if survives_document_reset(&cmd, reset_seq) {
                        retained_after_reset.push_back(cmd);
                    }
                }
                // BG-03 M2-S1：旧文档放弃的挂起 page fetch 逐 URL 触发网络层取消（排队
                // 回错、在途断连）——连接不再滞留至 client 级超时占用 per-origin 槽位与
                // launch 名额。置于 context 重建前：此后新文档的登记不受本次复位影响。
                // 已提交未 launch 的极小窗口仍逃逸（launch 线程异步登记），best-effort，
                // 30s client 超时兜底。
                let abandoned_fetches: Vec<String> = page_fetch_inflight
                    .lock()
                    .map(|mut inflight| std::mem::take(&mut *inflight))
                    .unwrap_or_default()
                    .into_keys()
                    .collect();
                for url in &abandoned_fetches {
                    let cancelled = ResourceLoader::shared().cancel_inflight_url(url);
                    if cancelled > 0 {
                        tracing::debug!(url = %url, cancelled, "cancelled page fetch on document reset");
                    }
                }
                // BG-03 M2-S3 文档残留计数：复位收口后记录各代际残留注册表规模——
                // timer 堆（per-worker 单例，不清队，entry 滞留至 expiry）、放弃的挂起
                // page fetch、按代际保留的命令。观测腿经 browser.log 验证旧文档回调/
                // 资源释放面：fetch 应归零、retained 应有界、timer 应受 expiry 上界。
                let (timer_pending, timer_nearest_ms) = timer_bridge.pending_stats();
                tracing::info!(
                    seq = reset_seq,
                    timers_pending = timer_pending,
                    timer_nearest_expiry_ms = timer_nearest_ms,
                    fetch_abandoned = abandoned_fetches.len(),
                    commands_retained = retained_after_reset.len(),
                    "document reset residue stats"
                );
                // https://html.spec.whatwg.org/multipage/browsing-the-web.html#navigate
                // A cross-document navigation creates a new global object. Keeping the
                // renderer worker is an implementation detail, not page-visible state.
                // T13 S3 顺序调整：竞态窗清队提前到 reset_context 之前——S3 起复位尾带
                // `low_memory_notification`（全堆 GC，毫秒级），清队若排其后会迟滞同等
                // 时长（t8 d1 时序余量即被打穿）。两位置间无任何 mutation 推入源（旧页
                // 脚本已结束、shim 未重装、GC 不跑页面回调），清队语义不变、污染窗只缩不增。
                if let Ok(mut pending) = mutations.lock() {
                    pending.clear();
                }
                // 缺陷2（M3）：历史与收件箱同文档域状态——旧页已应用记录在新页无效
                //（webview load_html clear_mutation_history 同契约；handle 名跨文档不复用
                // 但清理同时封住内存无界增长）。本臂在 worker 线程，thread_local 清理
                // 与收件箱清空同点收口。
                zero_engine::js_dom_bridge::clear_mutation_history();
                if let Ok(mut inbox) = history_inbox.lock() {
                    inbox.clear();
                }
                // 首次导航（上下文 pristine）跳过 context 销毁/重建与 17MB shim 重装：
                // bootstrap 已装入等价 shim/原生绑定/counter-plugin/宿主旗标，后续首次
                // SetDomSnapshot 走同代 refresh 快路。任何页面脚本/快照已执行则照旧复位。
                let reuse_bootstrap_context = document_context_pristine;
                // 新文档复位后清空旧页 URL 槽，避免下一次快照把同为 base 的
                // fragment-only 导航误判为同文档 pushState 而保留旧 URL。
                if let Ok(mut u) = page_url.lock() {
                    u.clear();
                }
                if !reuse_bootstrap_context {
                    sandbox.reset_context();
                    // WHATWG HTML navigate：cross-document navigation creates a new global
                    // object——新文档在页面 JS 设置前无 adopted 表，槽须清空；shim 闭包列表
                    // 随 context 销毁重建自然失效（下方重新 eval shim 后 `_zwDocAdoptedSheets`
                    // 全新为空），无须 `__zw_adopted_reset`。防回归：清空不得挂 SetDomSnapshot
                    // ——生产 tick_observers_with 每帧发快照（page_scripts.rs），挂那里
                    // adopted 最多存活一帧（首轮返修缺陷根因，qq.com 详情页级联回落）。
                    // https://html.spec.whatwg.org/multipage/browsing-the-web.html#navigate
                }
                zero_engine::js_dom_bridge::set_active_adopted_css("");
                // t8k 返修（defect-r1 D1）：WS 宿主状态以 worker 生命周期存活，而 shim 连接
                // 计数器随上下文重建归零——不推进代际，新文档首个连接（同名 ws1）事件被旧代
                // 残留 pending 吞掉、旧泵终态可误删新槽位。作废旧代际事件面（WHATWG HTML：
                // 文档销毁其 WebSocket 连接随之作废）。
                ws_bridge.reset_generation();
                // t8 返修（defect-r1 D1）：reset 竞态窗加固——主线程 `reset_document_state`
                // 已先清一次队列，但 worker 串行处理下，旧页脚本/timer 回调
                // （ResolveAsyncCallback 的 microtask checkpoint）可能在其之后、本 arm 之前
                // 继续写入；本 arm 执行时旧页执行已全部结束，此处再清一次，确保跨导航残留
                // mutation 不被新文档的 tick/drain apply（跨文档污染）。（T13 S3：清队执行
                // 点已上移至 reset_context 之前，见该处注释。）
                // DC-2/M3：跨导航清 rAF 兴趣——旧文档挂起回调随 global object 销毁
                // （同上方 mutations 清队语义）；不清则计数残留使泵对新文档空转 tick。
                raf_interest.store(0, Ordering::Relaxed);
                if !reuse_bootstrap_context {
                    // js-dom R386：QuickJS context 丢弃即释放其对象——绑定线程局部
                    // （NODE_OBJECTS 等 Persistent）持已释放对象引用（webview Drop R3334/R74
                    // 同族悬垂），须随 context 重建清空；下一快照换代全量重 install。
                    #[cfg(all(feature = "quickjs", not(feature = "v8")))]
                    zero_engine::quickjs_dom_bindings::reset_quickjs_state();
                    // js-dom R386：context 重建后全局工厂丢失，标记失效——下一快照换代
                    // 全量重 install（V8 线程局部缓存仍属本 Isolate，复用安全）。
                    native_installed = false;
                    if raf_frame_driven_enabled() {
                        let _ = sandbox.execute("globalThis.__ZW_RAF_FRAME_DRIVEN = true;");
                    }
                    // S-A.0：原生路由实验面 flag **shim 重装载前置位**（引导臂装载时读）；
                    // S-A.2 路由对象缓存随换代清（sel→原生对象映射随快照换代失效）。
                    if native_route_enabled() {
                        let _ = sandbox.execute("globalThis.__ZW_NATIVE_ROUTE = 1;");
                    }
                    let _ = sandbox.execute("globalThis.__zwNativeRouteReset && globalThis.__zwNativeRouteReset();");
                    if let Err(e) = sandbox.execute(generate_js_dom_shim()) {
                        tracing::error!("JS DOM shim reinit failed after document reset: {e}");
                    }
                    // ②C'：context 重建重新定义钩子全局，counter-plugin 须随每次 shim 装载
                    // 再执行（同 bootstrap）。
                    if !shim_test_mode_enabled()
                        && let Err(e) = sandbox.execute(counter_plugin_script())
                    {
                        tracing::error!("JS DOM privilege counter-plugin reinit failed: {e}");
                    }
                    // t8n：门面补挂——context 重建丢弃一次性 execute 的 `__zwVideoBridge` 全局
                    //（native 回调随回调表自动重挂，门面不会）；不补挂则新文档页面侧
                    // feature-detect（play 真值路径 / MSE isTypeSupported）恒回落 headless
                    // 近似。重复注册 native 回调会令回调表无界增长，故仅重执行门面脚本。
                    if video_bridge_armed {
                        let _ = sandbox.execute(&zero_webview::video_registry::video_bridge_facade_script());
                    }
                    // t2-pb1 fix#19：context 重建即重置宿主动态脚本旗标（见 bootstrap 处注释）。
                    let _ = sandbox.execute("globalThis.__zwHostDynamicScripts = true;");
                }
                // context 重建后的 shim 初始化可能仍读到上一文档的 dom_html 并登记
                // 收养选择器；必须在重装完成后清空收养身份表，防止旧页选择器污染新页
                // querySelector 的 canonical 结果。
                zero_engine::js_dom_bridge::adopt_reset_for_new_page();
                document_context_pristine = true;
                async_callbacks_ready.store(false, Ordering::Release);
                // T13 S4：worker 线程 thread_local 槽清空——rect gBCR Document 缓存与
                // 查询视图文档缓存都活在执行 JS 的本线程，条目持上一文档整棵 DOM
                //（主线程槽在 runtime 导航落定收口对称清空）。
                zero_engine::clear_rect_doc_cache();
                zero_engine::js_dom_bridge::clear_view_doc_cache();
                // T13 S3/S7 探针：复位后 V8 已用堆打点（low_memory_notification 已在
                // reset_context 内触发；观测腿 `ZEROWEB_MEM_PROBE=1`，不进判据样本）。
                if crate::mem_reclaim::mem_probe_enabled()
                    && let Some(heap_bytes) = sandbox.heap_used_bytes()
                {
                    tracing::info!(target: "mem_probe", v8_heap_bytes = heap_bytes as u64, "worker reset probe");
                }
                // T13 R1：Reset 臂尾不再同步 trim/S3 通知——成本移出首载测窗（处置
                // 工单主控 M1），改由主循环 settle+D 到点的 `DeferredReclaim` 臂执行
                //（窗口证据见 t13-rework-frozen.md）。此处仅回信复位完成。
                let _ = reply.send(());
            }
            JsWorkerCommand::DispatchIndexedDbConnectionEvent {
                connection_id,
                old_version,
                new_version,
                reply,
            } => {
                let new_version = new_version.map_or_else(|| "null".to_string(), |version| version.to_string());
                let script = format!(
                    "globalThis.__zw_idb_connection_event && \
                     globalThis.__zw_idb_connection_event({connection_id}, {old_version}, {new_version});"
                );
                let result = sandbox.execute(&script).map(|_| ()).map_err(|error| error.to_string());
                let _ = reply.send(result);
            }
            JsWorkerCommand::DeferredReclaim { gens } => {
                // T13 R1：延迟回收臂（isolate 线程命令边界，处置工单约束 4 的定时点）。
                // S3：复位尾移来的 `low_memory_notification`——旧 Context 垃圾的全堆
                // GC 触发（无条件：首轮 OFF 面通知即无条件执行，仅时机后移）。
                sandbox.low_memory_reclaim();
                // T13 S2：归还 glibc arena free 页（`ZEROWEB_NAV_TRIM=0` 关，token 全零）。
                if crate::mem_reclaim::nav_trim_enabled() {
                    crate::mem_reclaim::malloc_trim_now("worker_trim", gens);
                }
            }
            JsWorkerCommand::ProbeHeap { slot } => {
                // T79 账外域仪拍：isolate 线程自报 V8 已用堆（heap_used_bytes 内部
                // enter/exit 配对；quickjs 沙箱 trait 默认 None → 槽保持 0 = 无读数）。
                if let Some(heap_bytes) = sandbox.heap_used_bytes() {
                    slot.store(heap_bytes as u64, std::sync::atomic::Ordering::Relaxed);
                }
            }
            JsWorkerCommand::ProbeHeapSpaces { out } => {
                // T108 仪拍 A：isolate 线程 per-space 堆统计自报（heap_space_stats
                // 内部 enter/exit 配对；quickjs 沙箱 trait 默认 None → 缓冲保持空
                // = 无读数）。写共享缓冲，容量复用（clear+push，稳态零新增分配）。
                if let Some(stats) = sandbox.heap_space_stats() {
                    let mut buf = out.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    crate::mem_diag::format_v8_space_stats(&mut buf, &stats, crate::mem_trace::epoch_ms());
                    // T109 G2：压还账随行（count=0 不追加——gate 关闭时仪拍行与
                    // 基线字节恒等）。
                    crate::mem_diag::append_v8_release_fields(&mut buf, &v8_release_account);
                }
            }
            JsWorkerCommand::V8PressureRelease { source } => {
                // T109 G2：V8 主动压还臂（isolate 线程命令边界）——`low_memory_notification`
                // 全堆 GC（毫秒级，DeferredReclaim S3 臂同执行面）。耗时/源/时点入压还账
                //（v8spaces 仪拍行携带＝判据⑤披露面），tracing 同记（renderer stderr 不入
                // 腿日志，账行是腿内唯一触发证据）。
                let started = std::time::Instant::now();
                sandbox.low_memory_reclaim();
                v8_release_account.count += 1;
                v8_release_account.last_source = Some(source);
                v8_release_account.last_elapsed_us = started.elapsed().as_micros() as u64;
                v8_release_account.last_t = crate::mem_trace::epoch_ms();
                tracing::info!(
                    target: "mem_reclaim",
                    stage = "v8_pressure_release",
                    source = source.as_str(),
                    count = v8_release_account.count,
                    elapsed_us = v8_release_account.last_elapsed_us,
                    "v8 low memory notification done"
                );
            }
            JsWorkerCommand::Shutdown => {
                // js-dom R386：worker 退出前清原生绑定线程局部（镜像 webview Drop
                // R3334/R74——QuickJS Runtime/V8 Isolate 随沙箱销毁，线程局部残留
                // 指向已释放对象；本进程后续 worker 线程仍需干净 DOM 源）。
                #[cfg(feature = "v8")]
                zero_engine::dom_bindings::reset_native_state();
                #[cfg(all(feature = "quickjs", not(feature = "v8")))]
                zero_engine::quickjs_dom_bindings::reset_quickjs_state();
                break;
            }
        }
    }
}

/// t8o：生产媒体源供给方——`__zw_video_play` 桥 miss 且源未登记时同步补登记。IDL setter
/// 形态（`video.src=` 动态赋值）不经初始 HTML 提取（extract_media_resources 只扫解析期
/// 元素），此前 renderer 路径无生产 fetch/登记通路 → shim 退避重试 5000 次永空、合成
/// march w0h0 冻结。直联 [`ResourceLoader`] GET（同 [`default_fetch_handler`] 模式：
/// recv() 阻塞调用线程、无 IPC 往返，#24 主循环互等死锁面不适用）；失败 URL 记负缓存
/// ——shim 重试循环内 provider 秒回 None 不重复打网。成功字节交 registry 登记（重试时
/// 源已 present，不再调 provider），首次命中后零额外成本。
pub fn renderer_media_source_provider() -> zero_webview::MediaSourceProvider {
    media_source_provider_with_fetcher(Arc::new(media_http_bytes)).0
}

/// 外链脚本源取回（Worker / 动态 import）：仅 2xx 且 JavaScript MIME 视为有效。
fn script_http_source(url: &str) -> Option<String> {
    let req = HttpRequest {
        method: HttpMethod::Get,
        url: url.to_string(),
        headers: Vec::new(),
        body: None,
        cache_mode: CacheMode::Default,
    };
    let resp = ResourceLoader::shared()
        .submit_http(req, FetchPriority::MEDIUM)
        .recv()
        .ok()?
        .ok()?;
    if !(200..300).contains(&resp.status_code) {
        return None;
    }
    let content_type = resp
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .map(|(_, value)| value.as_str())
        .unwrap_or("");
    if !zero_net::is_javascript_mime(content_type) {
        return None;
    }
    Some(String::from_utf8_lossy(&resp.body).into_owned())
}

/// 媒体取字节通路：URL → 字节；None = 失败（进负缓存）。
type MediaBytesFetcher = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// t8o 返修 D3：负缓存条目存活窗口。shim 重试泵窗口（重试 5000 次 × 2ms ≈ 10s 量级）远
/// 小于该值——负缓存防打网目的不受影响；瞬态失败（503/超时/空 2xx）60s 后可重试，不再
/// 随进程生命周期毒化（同一 URL 后续导航恒不可播）。
const MEDIA_NEGATIVE_CACHE_TTL: Duration = Duration::from_secs(60);

/// 生产取字节通路：直联 GET，仅接受非空 2xx 体（空 2xx 体不可能是有效媒体，按失败处理
/// 进负缓存，避免登记空源后 play 恒 miss）。返回 None 的一切分支都进负缓存。
fn media_http_bytes(url: &str) -> Option<Vec<u8>> {
    let req = HttpRequest {
        method: HttpMethod::Get,
        url: url.to_string(),
        headers: Vec::new(),
        body: None,
        cache_mode: CacheMode::Default,
    };
    match ResourceLoader::shared().submit_http(req, FetchPriority::MEDIUM).recv() {
        Ok(Ok(resp)) if media_http_response_ok(resp.status_code, &resp.body) => Some(resp.body),
        _ => None,
    }
}

/// provider 成功判据：非空 2xx。独立纯函数便于钉测（空 2xx / 非 2xx → false）。
fn media_http_response_ok(status_code: u16, body: &[u8]) -> bool {
    (200..300).contains(&status_code) && !body.is_empty()
}

/// 负缓存语义与取字节通路解耦：fetch 失败记 URL → 当前时刻，TTL 内同 URL 秒回 None
/// （重试循环内不打网）；过期条目清除并重新 fetch。返回供给方与负缓存状态句柄——
/// 后者仅测试观测/过期态注入用（生产侧丢弃）。
fn media_source_provider_with_fetcher(
    fetch: MediaBytesFetcher,
) -> (
    zero_webview::MediaSourceProvider,
    Arc<std::sync::Mutex<HashMap<String, std::time::Instant>>>,
) {
    let fetch_failed: Arc<std::sync::Mutex<HashMap<String, std::time::Instant>>> = Arc::default();
    let cache = fetch_failed.clone();
    let provider: zero_webview::MediaSourceProvider = Arc::new(move |url: &str| {
        {
            let mut failed = cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(t) = failed.get(url) {
                if t.elapsed() < MEDIA_NEGATIVE_CACHE_TTL {
                    return None;
                }
                failed.remove(url);
            }
        }
        match fetch(url) {
            Some(body) => Some(body),
            None => {
                cache
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(url.to_string(), std::time::Instant::now());
                None
            }
        }
    });
    (provider, fetch_failed)
}

/// R2923 fetch 完整化：生产 fetch handler——经 `zero_net::ResourceLoader` 发起真实 HTTP 请求，
/// 支持全方法（GET/POST/PUT/DELETE/PATCH/HEAD/OPTIONS）、请求头、请求体，返 [`FetchResponse`]（status/
/// status_text/headers/body）。renderer 进程直接联网（与 browser `tab_js_worker::default_fetch_handler`
/// 同实现；BG-03 M2-S1 后本侧多出 URL 登记参数，browser 单进程侧跟进见控制面）。GET 行为零回归
///（method 默认 GET、body=None）。
///
/// BG-03 M2-S1：`page_fetch_inflight` 为本 worker 的挂起 fetch URL 登记（同 URL 并发
/// fetch 共享计数）——提交前增计、返回后减计；文档卸载时 ResetDocumentState 臂 drain
/// 后逐 URL 触发网络层取消。
///
/// `FetchBridge::register` 在**子线程**调本 handler（等待加载器结果时阻塞子线程，非 JS worker），故 JS worker
/// 不在 fetch 期间冻结。Response 对象 spec-compliance 由 shim `_makeResponseFromWire` 在 JS 侧包装。
pub fn default_fetch_handler(page_fetch_inflight: Arc<std::sync::Mutex<HashMap<String, usize>>>) -> FetchHandler {
    Arc::new(move |req: &FetchRequest| {
        let method = match req.method.to_ascii_uppercase().as_str() {
            "POST" => HttpMethod::Post,
            "PUT" => HttpMethod::Put,
            "DELETE" => HttpMethod::Delete,
            "PATCH" => HttpMethod::Patch,
            "HEAD" => HttpMethod::Head,
            "OPTIONS" => HttpMethod::Options,
            _ => HttpMethod::Get,
        };
        let http_req = HttpRequest {
            method,
            url: req.url.clone(),
            headers: req.headers.clone(),
            // R3020：二进制 body 优先（Blob/FormData multipart 字节保真）；否则文本 body → 字节。
            body: req
                .body_bytes
                .clone()
                .or_else(|| req.body.as_ref().map(|b| b.as_bytes().to_vec())),
            // http-cache goal M2：init.cache 六态 → 缓存模式（显式模式权威——
            // fetch spec 模式态仅来自 init.cache；None/default → Default 且保留
            // 请求头 CC 启发式，见 CacheMode::from_request_cache 与 submit 优先级）。
            cache_mode: CacheMode::from_request_cache(req.cache.as_deref()).unwrap_or(CacheMode::Default),
        };
        // 登记先于 submit：任务一旦进入调度器即可被文档卸载取消。
        if let Ok(mut inflight) = page_fetch_inflight.lock() {
            *inflight.entry(req.url.clone()).or_insert(0) += 1;
        }
        let submitted = ResourceLoader::shared()
            .submit_http(http_req, FetchPriority::MEDIUM)
            .recv();
        if let Ok(mut inflight) = page_fetch_inflight.lock()
            && let Some(count) = inflight.get_mut(&req.url)
        {
            *count -= 1;
            if *count == 0 {
                inflight.remove(&req.url);
            }
        }
        let resp = submitted
            .map_err(|_| "fetch loader worker exited".to_string())?
            .map_err(|e| format!("fetch send: {e}"))?;
        Ok(FetchResponse {
            status: resp.status_code,
            status_text: status_reason(resp.status_code).to_string(),
            headers: resp.headers,
            body: String::from_utf8_lossy(&resp.body).to_string(),
            // R3021：携原始字节——bridge 对非 UTF-8 body 经 byte-wire 传 JS（response.blob()/arrayBuffer() 保真）。
            body_bytes: Some(resp.body),
        })
    })
}

/// 常见 HTTP 状态码 → 标准原因短语（供 `response.statusText`）；未知 → "OK"。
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

fn execute_module_in_sandbox(
    sandbox: &mut dyn zero_script_sandbox::Sandbox,
    source: &str,
    url: &str,
    cache_key: &str,
    deps: &[(String, String)],
    import_map: Option<&ImportMap>,
) -> Result<String, String> {
    let mut registry = ModuleRegistry::new();
    for (spec, src) in deps {
        registry.register(spec, src);
    }
    // P6：模块体内裸说明符 import 的解析面（transform_import 单钩子）同按本代 map。
    if let Some(map) = import_map {
        registry.set_import_map(map.clone());
    }
    // R5182：入口（当前 script 元素的模块）不在 prelude 急切求值——由 transformed 体承担，
    // 模块体恰好执行一次；__moduleCache 挂 globalThis 跨元素共享、随 reset_context 按文档复位。
    let t_all = std::time::Instant::now();
    let prelude = build_module_runtime_prelude(&registry, Some(url)).map_err(|e| e.to_string())?;
    let t_prelude = t_all.elapsed();
    // s94 附带修复（DF2-1 返修）：`cache_key` 由发送方按模块记录语义计算——本函数每枚
    // module script 元素各执行一次，键不得复用 `url`（页面 URL）：同文档第二枚内联
    // module 会被首枚的记忆化命中短路、模块体零次求值（webview 路径 s94 定谳）。
    // https://html.spec.whatwg.org/multipage/webappapis.html#module-map
    let transformed = compile_module_script(source, url, cache_key, &registry).map_err(|e| e.to_string())?;
    let t_transform = t_all.elapsed();
    let full = format!("{prelude}\n{transformed}");
    let t_exec0 = std::time::Instant::now();
    let result = sandbox.execute(&full).map(|r| r.value).map_err(|e| e.to_string());
    let t_exec = t_exec0.elapsed();
    if let Ok(mut guard) = MODULE_TIMING_FILE.lock()
        && guard.is_some()
    {
        use std::io::Write as _;
        if let Some(f) = guard.as_mut() {
            let _ = writeln!(
                f,
                "[module-timing] url={url} len={} prelude_ms={:.1} transform_ms={:.1} exec_ms={:.1} total_ms={:.1} t={}",
                source.len(),
                t_prelude.as_secs_f64() * 1000.0,
                (t_transform - t_prelude).as_secs_f64() * 1000.0,
                t_exec.as_secs_f64() * 1000.0,
                t_all.elapsed().as_secs_f64() * 1000.0,
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0),
            );
        }
    }
    result
}

/// 模块体仅对 2xx 有效：404 等错误响应的 HTML 错误页若被当 JS 编译，会以难定位的
/// SyntaxError 形式失败（github.com lazy chunk 404 实测，2026-10-09 t2h 轮）；
/// 非 2xx 一律按 fetch 失败处理，交上层报错。304 不经此路径：ResourceLoader 在
/// 条件命中时展开缓存体并带回原始 200 状态。
fn module_body_from_response(status_code: u16, body: &[u8]) -> Result<String, String> {
    if !(200..300).contains(&status_code) {
        return Err(format!("module fetch: HTTP {status_code}"));
    }
    Ok(String::from_utf8_lossy(body).into_owned())
}

fn register_module_compile_callback(
    sandbox: &mut dyn zero_script_sandbox::Sandbox,
    import_map: Arc<std::sync::Mutex<Option<ImportMap>>>,
) {
    // 静态模块依赖由主线程 prefetch + collect_module_deps 经 IPC 加载；动态 import 经 ResourceLoader。
    let runtime_iifes: Arc<std::sync::Mutex<HashMap<String, String>>> = Arc::new(std::sync::Mutex::new(HashMap::new()));

    // s257（承 s254 挂账——renderer/tab 多进程宿主 import.meta.resolve 接线）：宿主回调
    // 与 webview 进程内路径（s254 五刀）同形——map 在本代槽位，回调时刻锁定读取（与
    // `__zw_compile_module` 同模式，SetDomSnapshot 每代无条件重设后新 map 即生效）。
    // 返空 = resolution failure（裸说明符未映射/阻断）→ prelude `__zwImportMapResolve`
    // JS 桥抛 TypeError（es_module 守卫臂，回调缺席同落点）。
    // https://html.spec.whatwg.org/multipage/webappapis.html#dom-import-meta-resolve
    let map_resolve = Arc::clone(&import_map);
    sandbox.register_callback(
        "__zw_importmap_resolve",
        Box::new(move |args| {
            let spec = args.first().map(String::as_str).unwrap_or("");
            let base = args.get(1).map(String::as_str).unwrap_or("about:blank");
            let empty = ImportMap::default();
            let map_opt = map_resolve.lock().ok().and_then(|g| g.clone());
            let map = map_opt.as_ref().unwrap_or(&empty);
            match map.resolve(spec, base) {
                ImportMapResolution::Resolved(url) => zero_engine::resolve_document_url(base, &url),
                ImportMapResolution::Miss | ImportMapResolution::Blocked => String::new(),
            }
        }),
    );

    sandbox.register_callback(
        "__zw_compile_module",
        Box::new(move |args| {
            if args.is_empty() {
                return String::new();
            }
            let spec = &args[0];
            let parent = args.get(1).map(String::as_str).unwrap_or("about:blank");
            // P6：动态 import 同样先过本代页面 import map（仅实际命中映射键时改写；
            // 未命中保持 resolve_document_url 原路径）。s260：Blocked → 空串契约
            //（TypeError 拒绝面，与 fetch/collect/compile 失败臂同通道）。
            let map_opt = import_map.lock().ok().and_then(|g| g.clone());
            let Some(url) = resolve_import_dep(map_opt.as_ref(), spec, parent) else {
                tracing::warn!("module specifier {spec} blocked by import map null entry");
                return String::new();
            };

            // t8j-r2（D1）：回传 `resolved\x1fcode`——JS 侧 `__moduleCache` 以宿主解析键为缓存
            // 键（ECMA-262 §sec-hostresolveimportedmodule），跨目录同名相对 spec 不再碰撞。
            if let Ok(cache) = runtime_iifes.lock() {
                if let Some(iife) = cache.get(&url) {
                    return format!("{url}\u{1f}{iife}");
                }
                if let Some(iife) = cache.get(spec) {
                    return format!("{spec}\u{1f}{iife}");
                }
            }

            let fetch = |u: &str| -> Result<String, String> {
                let response = if zero_net::is_file_url(u) {
                    zero_net::HttpClient::new().get(u).map_err(|e| e.to_string())?
                } else {
                    ResourceLoader::shared()
                        .submit(ResourceRequest::get(u, FetchPriority::HIGH).with_destination("script"))
                        .recv()
                        .map_err(|_| "module loader worker exited".to_string())?
                        .map_err(|e| format!("module fetch: {e}"))?
                };
                module_body_from_response(response.status_code, &response.body)
            };

            let mut registry = HashMap::new();
            let src = match fetch(&url) {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!("fetch module {url}: {e}");
                    return String::new();
                }
            };
            if let Err(e) = collect_module_deps(&fetch, &url, &src, &mut registry, map_opt.as_ref()) {
                tracing::warn!("module deps {url}: {e}");
                return String::new();
            }
            let mut reg = ModuleRegistry::new();
            for (spec, body) in &registry {
                reg.register(spec, body);
            }
            // P6C：依赖图内裸说明符（如 chunk 的 `import*as r from"react"`）的解析面
            // （transform_import → resolve_registered_specifier 的 map 阶段）同按本代 map，
            // 与 execute_module_in_sandbox 静态路径一致；否则 registry.get("react") miss。
            if let Some(map) = map_opt.as_ref() {
                reg.set_import_map(map.clone());
            }
            let iife = match compile_dependency_iife(&url, &reg) {
                Ok(i) => i,
                Err(e) => {
                    tracing::warn!("compile module {url}: {e}");
                    return String::new();
                }
            };
            if let Ok(mut cache) = runtime_iifes.lock() {
                cache.insert(url.clone(), iife.clone());
            }
            format!("{url}\u{1f}{iife}")
        }),
    );
}

/// 页面 import map 依赖说明符解析（renderer 三面共享：静态依赖收集 / 动态编译
/// 回调 / 脚本预取）：映射命中 → 映射 URL；未命中 → 按基址 join 原路径（URL
/// 形态说明符零漂移）；Blocked（null 条目）→ `None`——调用方按解析失败终止
/// （s260：不回退 parent-join 抓取被阻断 URL；spec 要求 null 条目终止全部回退）。
/// https://html.spec.whatwg.org/multipage/webappapis.html#resolve-a-module-specifier
pub(crate) fn resolve_import_dep(import_map: Option<&ImportMap>, spec: &str, base_url: &str) -> Option<String> {
    match import_map.map(|m| m.resolve_mapped(spec, base_url)) {
        Some(ImportMapResolution::Resolved(mapped)) => Some(mapped),
        Some(ImportMapResolution::Blocked) => None,
        _ => Some(zero_engine::resolve_document_url(base_url, spec)),
    }
}

/// 递归抓取模块依赖图（specifier URL → 源码）。
///
/// `import_map` 为本代页面 import map：裸说明符先经映射（仅实际命中映射键时改写，
/// 见 [`ImportMap::resolve_mapped`]），未命中保持 `resolve_document_url` 原路径
/// （URL 形态说明符零漂移）；Blocked（null 条目）→ 解析错误终止（s260）。
pub fn collect_module_deps(
    fetch: &dyn Fn(&str) -> Result<String, String>,
    entry_url: &str,
    source: &str,
    registry: &mut HashMap<String, String>,
    import_map: Option<&ImportMap>,
) -> Result<(), String> {
    if registry.contains_key(entry_url) {
        return Ok(());
    }
    registry.insert(entry_url.to_string(), source.to_string());
    // t8j：只预取**静态** import 依赖——动态 import() 是运行时行为（R3093 同款语义：留给
    // `__zw_load_module → __zw_compile_module` 运行时 fetch，失败以 rejection 呈现），不得
    // 作为硬依赖中止模块执行。全量提取器把 `import("_")` 能力探测（Vite 现代浏览器检测
    // `import("_").catch(()=>1)`）当静态依赖 → 预取 cache miss → 模块整体不执行。
    for spec in extract_static_module_import_specifiers(source) {
        let Some(dep_url) = resolve_import_dep(import_map, &spec, entry_url) else {
            return Err(format!(
                "module specifier '{spec}' is blocked by a null entry in the import map"
            ));
        };
        if !registry.contains_key(&dep_url) {
            let dep_src = fetch(&dep_url)?;
            collect_module_deps(fetch, &dep_url, &dep_src, registry, import_map)?;
        }
    }
    Ok(())
}

/// 从页面 HTML 提取并解析第一张合法 import map；无 map 或全部解析失败 → `None`。
/// FIXME(spec)：多张 import map 的规范合并（merge-existing-and-new-import-maps）
/// 暂未实现——当前取第一张解析成功的 map，其余忽略并告警。
pub(crate) fn parse_page_import_map(html: &str, base_url: &str) -> Option<ImportMap> {
    for json in zero_engine::extract_import_map_json(html) {
        match ImportMap::parse_from_page(&json, base_url) {
            Ok(map) => return Some(map),
            Err(e) => tracing::warn!("invalid import map ignored: {e}"),
        }
    }
    None
}

/// renderer 的 JS worker 实现统一脚本执行器契约（T4）。
impl zero_page_runtime::JsExecutor for RendererJsWorker {
    fn set_dom_snapshot(&self, html: &str, url: &str) {
        self.set_dom_snapshot(html, url)
    }
    fn execute_script_direct(&self, script: &str) -> Result<String, String> {
        self.execute_script_direct(script)
    }
    fn execute_module(
        &self,
        source: &str,
        url: &str,
        cache_key: &str,
        deps: &[(String, String)],
    ) -> Result<String, String> {
        self.execute_module(source, url, cache_key, deps)
    }
    fn mutations(&self) -> Arc<std::sync::Mutex<Vec<zero_engine::DomMutation>>> {
        self.mutations()
    }
    // t2-pb1 fix#13：用户交互路径走优先通道 + 有界等待（快照与脚本同通道 FIFO 防倒置；
    // 超时脚本滞留优先队列照常执行，结果晚至）。详见 trait 方法文档与分派环注释。
    fn set_dom_snapshot_priority(&self, html: &str, url: &str) {
        RendererJsWorker::set_dom_snapshot_priority(self, html, url)
    }
    fn execute_script_priority_bounded(&self, script: &str, timeout: std::time::Duration) -> Result<String, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        // T9 返修（DF-F1）：交互优先求值同为文档载荷提交——置位首文档踪迹。
        self.document_started.store(true, Ordering::Relaxed);
        self.prio_tx
            .send(JsWorkerCommand::Execute {
                script: script.to_string(),
                reply: reply_tx,
                seq: self.cmd_seq.fetch_add(1, Ordering::Relaxed),
            })
            .map_err(|e| e.to_string())?;
        // T66：优先通道不唤醒阻塞在普通通道 recv_timeout(WORKER_IDLE_POLL) 的分派环
        // （std mpsc 无跨通道 select），同步令牌即时唤醒；见 JsWorkerCommand::WakePrio。
        let _ = self.cmd_tx.send(JsWorkerCommand::WakePrio);
        match reply_rx.recv_timeout(timeout) {
            Ok(result) => result,
            Err(_) => Err("js worker execute wait timeout".to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 依赖 env 的测试首行持锁（形制同 animation_export_tests::env_guard）——覆盖
    /// 构造→断言→恢复全程，防并行测试 env 串扰。
    fn env_guard() -> std::sync::MutexGuard<'static, ()> {
        use std::sync::{Mutex, OnceLock};
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    /// 测试专用 sink 临时路径（pid + 纳秒唯一，防并发测试互写）。
    fn t91_sink_path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "zw-t91-census-{}-{}.sink",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ))
    }

    /// 从 sink 行取行尾 ` t=` 时间戳（字段恒为行尾；identity head 内的 ` t=` 文本
    /// 经 Debug 转义含引号，rsplit_once 取最后一处即真字段）。
    fn t91_line_epoch(line: &str) -> u128 {
        line.rsplit_once(" t=")
            .unwrap_or_else(|| panic!("行无 t= 字段: {line}"))
            .1
            .parse()
            .unwrap_or_else(|e| panic!("t= 非数字（行：{line}）: {e}"))
    }

    /// T104 G2 返修 DF-1/DF-R1：脚本执行 recency 判读语义——stamp=0 恒 false（无记录）、
    /// 窗内 true、过期 false、时钟回拨保守判 true；守卫 acquire/Drop 双点刷新时刻
    /// （嵌套不减、Drop 后锚不早于 acquire 前——DF-R1/N4 长臂语义）。
    #[test]
    fn script_activity_recency_window_and_guard_refresh() {
        let win = Duration::from_millis(5_000);
        let now = 10_000u64;
        // 无记录（0）：恒 false——进程启动后未执行过任何脚本的页不得判活跃。
        assert!(!script_activity_stamp_within(0, win, now));
        // 窗内/边界：now-stamp < win 为 true；恰好达窗（=win）为过期 false。
        assert!(script_activity_stamp_within(10_000, win, now), "同刻必须窗内");
        assert!(script_activity_stamp_within(5_001, win, now), "窗内 1ms 必须真");
        assert!(!script_activity_stamp_within(5_000, win, now), "恰满窗必须过期");
        assert!(!script_activity_stamp_within(4_999, win, now), "超窗必须过期");
        // 时钟回拨（stamp > now）：保守判活跃，不因回拨提前 trim。
        assert!(script_activity_stamp_within(10_001, win, now), "回拨必须保守判真");

        // 守卫刷新：acquire 落时刻、嵌套 store 幂等不减、Drop 再刷新（≥acquire 前）。
        let recency = Arc::new(AtomicU64::new(0));
        let before = crate::runtime::automation_trace_epoch_ms() as u64;
        let guard_a = ScriptActivityGuard::acquire(&recency);
        assert!(
            recency.load(Ordering::Relaxed) >= before,
            "acquire 必须刷新最近执行时刻"
        );
        assert!(
            script_activity_stamp_within(
                recency.load(Ordering::Relaxed),
                win,
                crate::runtime::automation_trace_epoch_ms() as u64
            ),
            "acquire 后必须窗内（活跃锚定）"
        );
        let after_acquire = recency.load(Ordering::Relaxed);
        let guard_b = ScriptActivityGuard::acquire(&recency);
        assert!(
            recency.load(Ordering::Relaxed) >= after_acquire,
            "嵌套 acquire 只许锚后移（store 幂等刷新，不减）"
        );
        drop(guard_b);
        assert!(
            recency.load(Ordering::Relaxed) >= after_acquire,
            "嵌套 Drop 刷新后锚不得早于 acquire（N4 长臂：窗从臂尾起算）"
        );
        drop(guard_a);
        assert!(
            recency.load(Ordering::Relaxed) >= after_acquire,
            "全 Drop 后仍保留最近执行时刻（recency 语义不归零）"
        );
    }

    /// T91：`census_sink_path` 三态语义（truthy/falsy 不当路径，PR90 语义不回退）+
    /// env 未设时 census 关闭（sink 不产生、行为不变的面）。
    #[test]
    fn census_sink_path_semantics_and_env_off_disables() {
        let _env = env_guard();
        unsafe { std::env::remove_var("ZW_JS_WORKER_CENSUS") };
        let census = WorkerCensus::new();
        assert!(!census.enabled, "env 未设时 census 必须关闭");
        assert!(census.sink.is_none(), "env 未设时不得产生 sink 路径");

        // truthy → tracing 模式（无文件）；falsy → 关闭（无文件）；空值已由
        // optional_string 过滤为 None；其余 → sink 路径。
        assert_eq!(census_sink_path(Some("1")), None);
        assert_eq!(census_sink_path(Some("TRUE")), None);
        assert_eq!(census_sink_path(Some("0")), None);
        assert_eq!(census_sink_path(Some("False")), None);
        assert_eq!(census_sink_path(Some("off")), None);
        assert_eq!(census_sink_path(None), None);
        assert_eq!(
            census_sink_path(Some("/tmp/zw-census.sink")),
            Some(std::path::PathBuf::from("/tmp/zw-census.sink"))
        );

        // enabled 全局语义钉：falsy 值整体关闭（不得退化为 tracing 采集），路径值
        // 启用，truthy 值启用（tracing 模式、无文件）。
        unsafe { std::env::set_var("ZW_JS_WORKER_CENSUS", "0") };
        let census = WorkerCensus::new();
        assert!(!census.enabled, "CENSUS=0 必须整体关闭");
        assert!(census.sink.is_none(), "CENSUS=0 不得产生 sink 路径");
        unsafe { std::env::set_var("ZW_JS_WORKER_CENSUS", "1") };
        let census = WorkerCensus::new();
        assert!(census.enabled, "CENSUS=1（tracing 模式）必须启用");
        assert!(census.sink.is_none(), "CENSUS=1 不得产生 sink 路径");
        unsafe { std::env::set_var("ZW_JS_WORKER_CENSUS", "/tmp/zw-census.sink") };
        let census = WorkerCensus::new();
        assert!(census.enabled, "sink 路径值必须启用");
        assert_eq!(
            census.sink.as_deref(),
            Some(std::path::Path::new("/tmp/zw-census.sink"))
        );
        unsafe { std::env::remove_var("ZW_JS_WORKER_CENSUS") };
    }

    /// T91：逐臂行 kind 覆盖面钉——载入相归因五类臂 Some，其余 kind（唤醒令牌、
    /// handler 注入、Shutdown 等）None 不落行。变异验证：改 arm_line_kind 覆盖集即红。
    #[test]
    fn census_arm_line_kind_covers_nav_phase_arms_only() {
        // Execute/ExecuteModule 臂用 Result<String,String> 回执通道；ResetDocumentState
        // 臂用 () 回执通道——两通道独立，按变体字段类型分流。
        let (tx, _rx) = mpsc::channel::<Result<String, String>>();
        let (tx_unit, _rx_unit) = mpsc::channel::<()>();
        let kind_of = |cmd: &JsWorkerCommand| WorkerCensus::arm_line_kind(cmd);
        assert_eq!(
            kind_of(&JsWorkerCommand::Execute {
                script: String::new(),
                reply: tx.clone(),
                seq: 0
            }),
            Some("Execute")
        );
        assert_eq!(
            kind_of(&JsWorkerCommand::ExecuteModule {
                source: String::new(),
                url: String::new(),
                cache_key: String::new(),
                deps: Vec::new(),
                reply: tx.clone(),
                seq: 0,
            }),
            Some("ExecuteModule")
        );
        assert_eq!(
            kind_of(&JsWorkerCommand::SetDomSnapshot {
                html: String::new(),
                url: String::new(),
                external_css: std::sync::Arc::from(""),
                external_css_entries: std::sync::Arc::new(Vec::new()),
                reply: None,
                seq: 0,
            }),
            Some("SetDomSnapshot")
        );
        assert_eq!(
            kind_of(&JsWorkerCommand::ResolveAsyncCallback {
                id: String::new(),
                result: String::new()
            }),
            Some("ResolveAsyncCallback[<1KB]")
        );
        assert_eq!(
            kind_of(&JsWorkerCommand::ResetDocumentState {
                reply: tx_unit.clone(),
                seq: 0
            }),
            Some("ResetDocumentState")
        );
        // 非导航相 kind：不落逐臂行。
        assert_eq!(kind_of(&JsWorkerCommand::WakePrio), None);
        assert_eq!(kind_of(&JsWorkerCommand::Shutdown), None);
        assert_eq!(kind_of(&JsWorkerCommand::DeferredReclaim { gens: 0 }), None);
    }

    /// T91：臂行构造与配对（确定性单线程）——start/done 行携带 `t=` 且按发射序
    /// 单调不减；mark_kind=None 且 identity=None 的臂（WakePrio 形态）不落任何行；
    /// Execute 保留既有 identity（len+head）形制。变异验证：移除 t= 字段或 done
    /// 行发射即红。
    #[test]
    fn census_arm_lines_timestamped_and_ordered() {
        let sink = t91_sink_path();
        let mut census = WorkerCensus {
            enabled: true,
            sink: Some(sink.clone()),
            window_start: std::time::Instant::now(),
            buckets: HashMap::new(),
        };
        // 臂 1：SetDomSnapshot 形态（无 identity）。
        census.write_sink(&arm_start_line("SetDomSnapshot", None));
        drop(WorkerCensusGuard {
            census: &mut census,
            kind: "SetDomSnapshot",
            identity: None,
            mark_kind: Some("SetDomSnapshot"),
            started: std::time::Instant::now(),
        });
        // 臂 2：Execute 形态（identity = len+head）。
        let identity = "len=8 head=\"1+1;2+2\"".to_string();
        census.write_sink(&arm_start_line("Execute", Some(&identity)));
        drop(WorkerCensusGuard {
            census: &mut census,
            kind: "Execute",
            identity: Some(identity.clone()),
            mark_kind: Some("Execute"),
            started: std::time::Instant::now(),
        });
        // 臂 3：WakePrio 形态（identity 与 mark_kind 皆 None）——零臂行。
        drop(WorkerCensusGuard {
            census: &mut census,
            kind: "WakePrio",
            identity: None,
            mark_kind: None,
            started: std::time::Instant::now(),
        });
        let text = std::fs::read_to_string(&sink).expect("sink 应已落盘");
        let _ = std::fs::remove_file(&sink);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4, "WakePrio 臂不得落行；实得 {lines:?}");
        assert!(lines[0].starts_with("arm start SetDomSnapshot t="), "{}", lines[0]);
        assert!(
            lines[1].starts_with("arm done SetDomSnapshot elapsed_ms=") && lines[1].contains(" t="),
            "{}",
            lines[1]
        );
        assert!(
            lines[2].starts_with("arm start Execute len=8 head=\"1+1;2+2\" t="),
            "{}",
            lines[2]
        );
        assert!(
            lines[3].starts_with("arm done Execute len=8 head=\"1+1;2+2\" elapsed_ms=") && lines[3].contains(" t="),
            "{}",
            lines[3]
        );
        // start→done 配对时序：同臂 done.t ≥ start.t；跨臂按发射序单调不减。
        let epochs: Vec<u128> = lines.iter().map(|l| t91_line_epoch(l)).collect();
        assert!(epochs[1] >= epochs[0], "done 早于 start：{:?}", lines);
        assert!(epochs[2] >= epochs[1], "臂间回退：{:?}", lines);
        assert!(epochs[3] >= epochs[2], "done 早于 start：{:?}", lines);
    }

    /// T91 集成钉：env 开启 sink 后真实 worker 循环的导航相臂行携带逐臂时间戳——
    /// SetDomSnapshot（无 identity 形态）与 Execute（identity 形态）各一臂，sink 内
    /// t= 序单调不回退（跨写者 1ms 容差：同进程并行测试的其他 worker 可能同窗写
    /// 入，捕获→追加 µs 窗口可致 ≤1ms 抖动；真实时序缺陷为秒级量级必红）。
    /// 变异验证：移除循环内 mark_kind 发射或 t= 字段即红。env 形制见 [`env_guard`]。
    #[test]
    fn census_sink_nav_phase_arms_carry_timestamps() {
        let _env = env_guard();
        let sink = t91_sink_path();
        unsafe { std::env::set_var("ZW_JS_WORKER_CENSUS", sink.to_str().expect("utf8 temp path")) };
        let worker = RendererJsWorker::spawn(6145);
        worker.set_dom_snapshot_priority(
            "<html><body><p>t91 nav phase marks</p></body></html>",
            "https://zero.test/t91-nav-phase-marks",
        );
        let value = zero_page_runtime::JsExecutor::execute_script_priority_bounded(
            &worker,
            "String(6*7)",
            Duration::from_secs(5),
        );
        assert_eq!(value.as_deref(), Ok("42"), "execute failed: {value:?}");
        drop(worker);
        // done 行在 reply 之后落（guard Drop 于命令 match 结束）——有界轮询等期望行齐。
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let text = loop {
            let text = std::fs::read_to_string(&sink).unwrap_or_default();
            let ready = text.contains("arm start SetDomSnapshot t=")
                && text.contains("arm done SetDomSnapshot elapsed_ms=")
                && text.contains("arm start Execute len=")
                && text.contains("String(6*7)")
                && text.contains("arm done Execute len=");
            if ready {
                break text;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "sink 5s 内未出现期望臂行，实得：\n{text}"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        unsafe { std::env::remove_var("ZW_JS_WORKER_CENSUS") };
        let _ = std::fs::remove_file(&sink);
        let lines: Vec<&str> = text.lines().filter(|l| l.contains(" t=")).collect();
        assert!(
            lines.iter().any(|l| l.starts_with("arm start SetDomSnapshot t=")),
            "缺 SetDomSnapshot start 行：{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("arm done SetDomSnapshot elapsed_ms=")),
            "缺 SetDomSnapshot done 行：{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("arm start Execute len=") && l.contains("String(6*7)")),
            "缺本测 Execute start 行：{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("arm done Execute len=") && l.contains("String(6*7)")),
            "缺本测 Execute done 行：{lines:?}"
        );
        // t= 序单调不回退（1ms 容差，理由见测试 doc）。
        let mut prev = 0u128;
        for line in lines {
            let t = t91_line_epoch(line);
            assert!(t + 1 >= prev, "sink 内 t= 回退：prev={prev} now={t}（行：{line}）");
            prev = t;
        }
    }

    /// DF-1：整行单次 write 语义钉——一行恰好一次 `write` 调用且载荷为整行含
    /// 尾换行的单块。变异验证：`write_line_once` 回退为 `writeln!` 形态即产生
    /// 2 次调用、载荷无尾换行，双断言皆红（并发撕裂的确定性判据）。
    #[test]
    fn write_line_once_emits_single_write_with_newline() {
        struct CountingWriter {
            writes: Vec<Vec<u8>>,
        }
        impl std::io::Write for CountingWriter {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.writes.push(buf.to_vec());
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut w = CountingWriter { writes: Vec::new() };
        write_line_once(&mut w, "arm done Execute elapsed_ms=7 t=123").expect("write ok");
        assert_eq!(
            w.writes.len(),
            1,
            "一行必须恰好一次 write（DF-1：writeln! 双 write 撕裂面回退判据）"
        );
        assert_eq!(
            w.writes[0], b"arm done Execute elapsed_ms=7 t=123\n",
            "载荷必须是整行含尾换行的单块"
        );
    }

    /// T95：管线相 mark 行形制——`phase <body> t=<epoch>` 前缀与 t= 数字；三时长相
    /// 与 frame 六字段形制逐一钉住（调用点在 runtime.rs 四处发布路径，端到端落盘由
    /// 真实导航 sink 覆盖）。变异验证：[`phase_mark_line`] 丢 `phase ` 前缀或 ` t=`
    /// 即红。
    #[test]
    fn phase_mark_line_carry_prefix_and_epoch() {
        for body in [
            "loadtick elapsed_ms=5",
            "mutationrender elapsed_ms=0",
            "publish elapsed_ms=1",
            "frame parse_ms=0.5 style_ms=1.0 layout_ms=2.0 paint_ms=3.0 commit_ms=0.0 total_ms=6.5",
        ] {
            let line = phase_mark_line(body);
            assert!(line.starts_with(&format!("phase {body} t=")), "行形制错：{line}");
            assert!(t91_line_epoch(&line) > 0, "t= 必须是正 epoch 毫秒：{line}");
        }
    }

    /// DF-1：sink 双写者并发行完整性——两线程按生产形制（每行独立
    /// `open(create+append)` + [`write_line_once`]）各写 500 行到同一文件，
    /// 读回行集合必须恰为写入多集（无撕裂合并行、无丢行）。`writeln!` 形态下
    /// 本测试为概率红（撕裂窗约 0.1% 量级），故以单写语义钉
    /// [`write_line_once_emits_single_write_with_newline`] 为主判据，本测试
    /// 为行为面完整性覆盖。
    #[test]
    fn census_sink_concurrent_writers_lines_intact() {
        let sink = std::env::temp_dir().join(format!(
            "zw-t91-torn-{}-{}.sink",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock before epoch")
                .as_nanos()
        ));
        let per_thread = 500usize;
        let spawn_writer = |tag: &'static str, sink: std::path::PathBuf| {
            std::thread::spawn(move || {
                for i in 0..per_thread {
                    let mut f = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&sink)
                        .expect("open sink");
                    write_line_once(&mut f, &format!("arm done {tag} i={i} t=1")).expect("write line");
                }
            })
        };
        let a = spawn_writer("A", sink.clone());
        let b = spawn_writer("B", sink.clone());
        a.join().expect("writer A panic");
        b.join().expect("writer B panic");
        let mut expected: Vec<String> = (0..per_thread)
            .map(|i| format!("arm done A i={i} t=1"))
            .chain((0..per_thread).map(|i| format!("arm done B i={i} t=1")))
            .collect();
        expected.sort();
        let mut actual: Vec<String> = std::fs::read_to_string(&sink)
            .expect("read sink")
            .lines()
            .map(str::to_owned)
            .collect();
        actual.sort();
        assert_eq!(actual, expected, "sink 行集合撕裂/丢失（DF-1 双写者完整性）");
        let _ = std::fs::remove_file(&sink);
    }

    /// canvas registry 共享注入：宿主预建 Arc 经 spawn_with_handlers 下推，页面脚本
    /// `getContext('2d')` 经 `__zw_canvas_op` 写入**同一**实例（多进程应用路径孤儿
    /// registry 修复——修复前线程内自建，painter 持 webview 侧另一实例恒读空）。
    #[test]
    fn injected_canvas_registry_receives_page_context_registrations() {
        let registry: std::sync::Arc<std::sync::Mutex<zero_engine::js_dom_bridge::CanvasRegistry>> =
            std::sync::Arc::new(std::sync::Mutex::new(zero_engine::js_dom_bridge::CanvasRegistry::new()));
        let worker = RendererJsWorker::spawn_with_handlers(
            6144,
            zero_page_runtime::indexed_db_handler(Arc::new(std::sync::Mutex::new(zero_storage::StorageManager::new()))),
            None,
            Arc::clone(&registry),
        );
        let result = worker
            .execute_script_direct_bounded(
                "String(document.createElement('canvas').getContext('2d') !== null);",
                Duration::from_secs(5),
            )
            .expect("canvas context script should execute");
        assert_eq!(result, "true", "getContext('2d') 应成功");
        let contexts = registry.lock().unwrap().contexts.len();
        assert!(contexts >= 1, "共享 registry 应收到 ctx 注册，got {contexts}");
    }

    /// T66 回归钉：空闲 worker 上等待回复的优先脚本必须被 WakePrio 即时唤醒，
    /// 不能等满 WORKER_IDLE_POLL 轮询量子。键入路径每次优先脚本往返（插入原子脚本、
    /// 活值快照、选区同步）都走本通道；缺唤醒时每次往返固定叠加 ~50ms（ui_driver
    /// 实测每键 4 次往返 ~220ms，连打呈「丢字」）。变异验证：移除
    /// execute_script_priority_bounded 的 WakePrio 发送，10 次连发总耗时超 100ms 上限即红。
    #[test]
    fn priority_execute_wakes_idle_dispatch_loop() {
        let worker = RendererJsWorker::spawn(6143);
        // 预热：首条优先执行强制 worker 完成 spawn 侧 setup（shim 安装等）并进入分派环；
        // 再静置两个轮询量子，worker 必已驻留在 recv_timeout(WORKER_IDLE_POLL) 等待。
        let warmup =
            zero_page_runtime::JsExecutor::execute_script_priority_bounded(&worker, "1+1", Duration::from_secs(2));
        assert_eq!(warmup.as_deref(), Ok("2"), "warmup execute failed: {warmup:?}");
        std::thread::sleep(Duration::from_millis(150));
        // 无唤醒时每条优先执行要等满 [0, 50ms] 均匀分布的轮询量子（期望 25ms/条），
        // 单次采样判据不红；连发 10 条取总耗时——唤醒路径 ~2ms/条（总 ~20ms），
        // 缺唤醒期望 ~250ms，100ms 上限两侧均有 ≥4 倍余量，变异必红（二项汇聚）。
        let started = std::time::Instant::now();
        for _ in 0..10 {
            let result =
                zero_page_runtime::JsExecutor::execute_script_priority_bounded(&worker, "2+2", Duration::from_secs(2));
            assert_eq!(result.as_deref(), Ok("4"), "priority execute failed: {result:?}");
        }
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_millis(100),
            "10 priority executes took {elapsed:?} on idle worker; WakePrio wake is missing \
             (WORKER_IDLE_POLL quantum leaked into the interactive path)"
        );
    }

    /// The idle dispatcher blocks on the normal channel, so a deferrable priority execute must wake it there.
    #[test]
    fn priority_deferrable_execute_wakes_idle_dispatch_loop() {
        let mut worker = RendererJsWorker::spawn(6142);
        worker.shutdown();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (prio_tx, prio_rx) = mpsc::channel();
        worker.cmd_tx = cmd_tx;
        worker.prio_tx = prio_tx;

        let reply_rx = worker
            .execute_script_priority_deferrable("2+2", Duration::ZERO)
            .expect_err("execute should park while the reply is pending");
        assert!(matches!(cmd_rx.try_recv(), Ok(JsWorkerCommand::WakePrio)));
        let JsWorkerCommand::Execute { script, reply, .. } = prio_rx.try_recv().unwrap() else {
            panic!("expected a priority execution command");
        };
        assert_eq!(script, "2+2");
        reply.send(Ok("4".to_string())).unwrap();
        assert_eq!(reply_rx.try_recv().unwrap().as_deref(), Ok("4"));
    }

    fn install_resolve_order_probe(worker: &RendererJsWorker, work_ms: u32) {
        worker
            .execute_script_direct(&format!(
                r#"globalThis.__ords = [];
                   const originalResolve = globalThis.__zwResolveCallback;
                   globalThis.__zwResolveCallback = function(id, value) {{
                     if (!/^(?:[ab]|R)\d+$/.test(id)) return originalResolve.call(this, id, value);
                     globalThis.__ords.push(id);
                     if (id === 'R1' && {work_ms} > 0) console.log('resolve-slice-started');
                     const deadline = Date.now() + {work_ms};
                     while (Date.now() < deadline) {{}}
                   }};"#
            ))
            .expect("install synthetic resolver probe");
    }

    /// t-p103 D2-1：决议批吸取行为钉——保序（= FIFO 提交序）、普通通道非 Resolve
    /// 兄弟不丢（吸取遇非 Resolve 停下走 deferred_normal aside）、其余决议照常
    /// 处理、checkpoint 置位契约（P1b S2）延续。批吞吐由 script-sandbox 批实现
    /// 单测兜底；此处钉 worker 侧编排语义。
    #[test]
    fn resolve_batch_drain_preserves_order_and_keeps_aside_command_p103() {
        let worker = RendererJsWorker::spawn(6143);
        let resolver = worker.async_resolver();
        install_resolve_order_probe(&worker, 0);
        // 风暴夹普通通道 Execute：吸取若在此处撞上非 Resolve 命令，必须停下且不丢。
        for i in 0..50 {
            resolver.resolve(&format!("a{i}"), "v");
        }
        worker
            .execute_script_direct("globalThis.__zw_aside_seen=true;")
            .expect("普通通道 Execute 必须执行（aside 不丢）");
        for i in 0..50 {
            resolver.resolve(&format!("b{i}"), "v");
        }
        // 有界等待全部决议到位（worker 串行消费，到达序 = 提交序）。
        let expected: String = (0..50)
            .map(|i| format!("a{i}"))
            .chain((0..50).map(|i| format!("b{i}")))
            .collect::<Vec<_>>()
            .join(",");
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut joined = String::new();
        while std::time::Instant::now() < deadline {
            joined = worker
                .execute_script_direct("globalThis.__ords.join(',')")
                .expect("探针执行");
            if joined == expected {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(joined, expected, "批吸取必须保序且全量到达");
        let aside = worker
            .execute_script_direct("String(globalThis.__zw_aside_seen===true)")
            .expect("aside 探针执行");
        assert_eq!(aside, "true", "夹在风暴中的普通通道命令必须被执行");
        // P1b S2 契约：worker 实际处理决议后置位 microtask checkpoint 机会。
        assert!(
            worker.take_pending_async_callbacks(),
            "批处理后须置位 async checkpoint 机会"
        );
    }

    /// t-p103 返修 DEF-1：aside 不得越过 deferred_normal 既有 stash——屏障扫描把
    /// 提交序更早的普通命令（Z）切进 deferred_normal（无更早快照时 prefix 为空、
    /// drain 尾部整体 extend），随后 Resolve 臂吸取撞见的 aside（A，提交序晚于 Z）
    /// 必须 push_back 排在 Z 之后（FIFO 提交序；与 F1 屏障合流「旧 stash 在前」
    /// 同向）。改前 push_front 实测 ords="P,R1,A,Z"（A 晚提交却先执行，3/3 稳定），
    /// 修复后应为 "P,R1,Z,A"。
    #[test]
    fn resolve_aside_preserves_fifo_behind_stash_p103() {
        let worker = std::sync::Arc::new(RendererJsWorker::spawn(6141));
        let resolver = worker.async_resolver();
        install_resolve_order_probe(&worker, 0);
        // t0：优先通道 busy(400ms) 占住 worker——保证 R1/Z 在 worker 空闲前排齐。
        worker
            .submit_script_priority("const t0=Date.now();while(Date.now()-t0<400){}")
            .expect("提交 busy 占位");
        std::thread::sleep(Duration::from_millis(50));
        // t≈50：R1（决议）入普通通道。
        resolver.resolve("R1", "v");
        // t≈90：Z（普通 Execute）入普通通道；有界等待只放弃 reply，命令照常排队。
        let _ = worker.execute_script_direct_bounded("globalThis.__ords.push('Z');", Duration::from_millis(30));
        // A 在 P 的执行臂内（P 臂约 415-815ms，A 于 ≈595ms 到达）进入普通通道——
        // 独立线程提交，落点取臂中段留 ±180ms 调度容差。
        let aside_worker = std::sync::Arc::clone(&worker);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            aside_worker
                .execute_script_direct("globalThis.__ords.push('A');")
                .expect("aside 提交");
        });
        // t≈95：worker 空闲后，优先 Execute P（带 seq）触发屏障扫描：drain [R1,Z]
        // 无更早快照 → deferred_normal=[R1,Z]，P 开始 busy(400ms)。
        worker
            .execute_script_direct_priority(
                "globalThis.__ords.push('P');const t1=Date.now();while(Date.now()-t1<400){}",
            )
            .expect("优先屏障触发执行");
        // 期望序（push_back 修复）：P（优先）→ R1（deferred 队首，吸取批）→
        // Z（既有 stash，提交序早于 A）→ A（aside）。push_front 缺陷序为 P,R1,A,Z。
        let expected = "P,R1,Z,A";
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut joined = String::new();
        while std::time::Instant::now() < deadline {
            joined = worker
                .execute_script_direct("globalThis.__ords.join(',')")
                .expect("探针执行");
            if joined == expected {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(joined, expected, "aside 必须按 FIFO 提交序排在既有 stash 之后");
    }

    /// T86 FIX A：预算超限切片必须让优先通道在臂间获得命令边界——12 条贵决议
    /// （各 ~300ms 页面 continuation，模拟 bilibili 钉相位级联）吸取成批后，首片
    /// （[`RESOLVE_SLICE`] 条）超 [`RESOLVE_BUDGET`] 即停，余量压回 deferred_normal，
    /// 臂间派发优先通道 P2。改前单次批执行 12×300ms 不可中断，ords=
    /// "R1..R12,P2"（P2 整臂饿死）；修复后 ords="R1,R2,R3,R4,P2,R5..R12"。
    #[test]
    fn resolve_slice_yields_prio_boundary_t86() {
        let worker = RendererJsWorker::spawn(6143);
        let resolver = worker.async_resolver();
        install_resolve_order_probe(&worker, 300);
        // t0：优先通道 busy(400ms) 占住 worker——R1..R12 在 worker 空闲前排齐通道。
        worker
            .submit_script_priority("const t0=Date.now();while(Date.now()-t0<400){}")
            .expect("提交 busy 占位");
        std::thread::sleep(Duration::from_millis(50));
        for i in 1..=12 {
            resolver.resolve(&format!("R{i}"), "v");
        }
        // Wait for the first resolver to enter its slice before enqueuing priority work.
        let started = std::time::Instant::now();
        loop {
            if worker
                .take_console_logs()
                .iter()
                .any(|(_, text, _)| text == "resolve-slice-started")
            {
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "first resolver did not start"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        worker
            .execute_script_direct_priority("globalThis.__ords.push('P2');")
            .expect("priority command");
        // 期望序：首片 R1..R4 → 预算切断 → P2（臂间优先派发）→ 余量 R5..R12
        // 经 stash 重入臂（4 条/臂 × 3 臂，每臂内首片即超预算）。
        let expected = "R1,R2,R3,R4,P2,R5,R6,R7,R8,R9,R10,R11,R12";
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        let mut joined = String::new();
        while std::time::Instant::now() < deadline {
            joined = worker
                .execute_script_direct("globalThis.__ords.join(',')")
                .expect("探针执行");
            if joined == expected {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            joined, expected,
            "预算超限后优先命令必须在臂间派发（P2 不得落后于余量决议）"
        );
    }

    /// T86 FIX A 回归钉：压回分段边界——dn 段占 batch[1..=stash_len]，末端件
    /// （batch[stash_len]）不得误判为通道段压到既有 stash 尾之后。确定性构造满载
    /// 标本形制（evidence/t86 两次 ords R12/R11 换序的机制）：①优先 busy 占住
    /// worker；②R1..R12 + 静默 eval E 按通道序排齐；③busy 结束即拾取的优先
    /// Execute Q，其快照屏障扫描把 [R1..R12, E] 确定性 sweep 进 deferred_normal；
    /// ④R1 臂吸取 R2..R12 停于 E（stash_len=11）→ 首片 R1..R4 预算切断。边界
    /// off-by-one 时 R12 落 back 段排到 E 之后、R11 连锁换序（ords 尾
    /// "R10,R12,R11"）；修复后 dn 段整体插回 E 之前，ords="Q,R1..R12" 全序。
    #[test]
    fn resolve_slice_preserves_dn_tail_order_t86() {
        let worker = std::sync::Arc::new(RendererJsWorker::spawn(6144));
        let resolver = worker.async_resolver();
        install_resolve_order_probe(&worker, 300);
        // ①busy(400ms) 占住 worker：后续通道内容在其执行期内排齐。
        worker
            .submit_script_priority("const t0=Date.now();while(Date.now()-t0<400){}")
            .expect("提交 busy 占位");
        std::thread::sleep(Duration::from_millis(50));
        // ②R1..R12（决议）+ 静默 eval E——同一线程按序发送，E 恒在 R12 之后。
        for i in 1..=12 {
            resolver.resolve(&format!("R{i}"), "v");
        }
        let _ = worker.execute_script_direct_bounded("globalThis.__ords.join(',')", Duration::from_millis(1));
        // ③t≈200ms：Q（优先 Execute）入优先通道——busy 结束（≈450ms）即被拾取，
        // 其屏障扫描将通道 [R1..R12, E] 确定性 sweep 进 deferred_normal。
        worker
            .execute_script_direct_priority("globalThis.__ords.push('Q');")
            .expect("Q 提交（busy 尾拾取并执行）");
        // ④期望序：Q（busy 后立即执行）→ R1 臂首片 R1..R4 → 预算切断 → 余量
        // R5..R12 经 stash 重入臂全序执行（E 静默，不出现于 ords）。
        let expected = "Q,R1,R2,R3,R4,R5,R6,R7,R8,R9,R10,R11,R12";
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        let mut joined = String::new();
        while std::time::Instant::now() < deadline {
            joined = worker
                .execute_script_direct("globalThis.__ords.join(',')")
                .expect("探针执行");
            if joined == expected {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            joined, expected,
            "压回 dn 段末端件必须插回既有 stash（静默 eval E）之前——R12/R11 不得换序"
        );
    }

    /// R342（siteopt t2-pb3nm）：clear_mutations_fresh 的 drain⇒bump 不变式钉——
    /// 队列清空同时 MUT_DRAIN_GEN 前进（查询视图增量链的「只增长+代际未变」前提
    /// 靠本方法维持；automation eval 旁路 bump 的 clear 曾致 callbacks.rs 切片竞窗
    /// renderer panic）。
    #[test]
    fn clear_mutations_fresh_bumps_drain_gen_r342() {
        let worker = RendererJsWorker::spawn(6142);
        worker
            .mutations()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(zero_engine::DomMutation::SetAttr {
                selector: "#x".to_string(),
                name: "a".to_string(),
                value: "b".to_string(),
            });
        assert_eq!(worker.mutations().lock().unwrap().len(), 1, "前置：队列 1 条");
        let gen_before = zero_engine::js_dom_bridge::MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed);
        worker.clear_mutations_fresh();
        let gen_after = zero_engine::js_dom_bridge::MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed);
        assert_eq!(worker.mutations().lock().unwrap().len(), 0, "清空语义");
        // R342 返修（PR #77 审查 D2）：MUT_DRAIN_GEN 是进程级全局原子，libtest 并行
        // 测试可在两 load 之间 bump——断言「必须前进」而非恰好 +1（免 flake；对
        // 「禁 bump」变异同等灵敏：不变式本体即前进）。
        assert!(gen_after > gen_before, "clear 必须 bump drain 代际（不变式本体）");
    }

    /// t8j（site-compat bilibili laputa-home）：模块依赖收集只取**静态** import——动态
    /// `import()` spec（如 Vite 现代浏览器探测 `import("_").catch(()=>1)`）不得作为硬依赖
    /// 预取。红态：全量提取器把 `_` 提为依赖 → fetch cache miss → `Err("script fetch
    /// failed: …/_")` 中止整个模块执行 → Vite `__vite_is_modern_browser` 永不置位、站点
    /// 误回落 legacy 加载路径（真站 `vite: loading legacy chunks` ×4 同构）。
    #[test]
    fn collect_module_deps_skips_dynamic_import_specs() {
        let calls: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let fetch = |url: &str| -> Result<String, String> {
            calls.lock().unwrap().push(url.to_string());
            Ok("export default 1".to_string())
        };
        let mut reg = HashMap::new();
        let source = "import { a } from './static-dep.js'\nimport('_').catch(function () {})\nexport default a";
        collect_module_deps(&fetch, "https://zero.test/m.js", source, &mut reg, None).unwrap();
        let calls = calls.into_inner().unwrap();
        assert!(
            calls.contains(&"https://zero.test/static-dep.js".to_string()),
            "静态依赖仍被收集预取：{calls:?}"
        );
        assert!(
            !calls.iter().any(|u| u.ends_with("/_")),
            "动态 import spec 不得当依赖收集（红态：'_ ' 被提取为依赖硬失败中止模块）：{calls:?}"
        );
    }

    /// t8o 返修 G-1（PR #126 审查缺口，R9 负控证明生产登记通路零判别覆盖）：provider
    /// 负缓存语义钉——失败 URL 在 TTL 内秒回 None 不重复打网（防 shim 重试泵打网），
    /// 过期后清除条目重新 fetch（D3：不再随进程生命周期毒化）；成功不进负缓存。
    #[test]
    fn media_source_provider_negative_cache_ttl_t8o() {
        let calls = Arc::new(AtomicU64::new(0));
        let calls_c = calls.clone();
        let fetch: MediaBytesFetcher = Arc::new(move |_url| {
            calls_c.fetch_add(1, Ordering::Relaxed);
            None
        });
        let (provider, state) = media_source_provider_with_fetcher(fetch);
        let url = "https://zero.test/v.webm";
        assert_eq!(provider(url), None, "失败首查返 None");
        assert_eq!(provider(url), None, "TTL 内秒回 None");
        assert_eq!(calls.load(Ordering::Relaxed), 1, "负缓存命中不重复打网");
        assert!(
            state.lock().unwrap_or_else(|e| e.into_inner()).contains_key(url),
            "失败 URL 进负缓存"
        );
        // 过期态注入（不等真实 60s）：条目时刻回拨到 TTL 之前 → 重新 fetch。
        state.lock().unwrap_or_else(|e| e.into_inner()).insert(
            url.to_string(),
            std::time::Instant::now() - MEDIA_NEGATIVE_CACHE_TTL - Duration::from_secs(1),
        );
        assert_eq!(provider(url), None);
        assert_eq!(
            calls.load(Ordering::Relaxed),
            2,
            "过期条目清除并重新 fetch（D3 前恒 1）"
        );
    }

    /// t8o 返修 G-1：成功取字节不进负缓存（毒化面只覆盖失败）。
    #[test]
    fn media_source_provider_success_not_negatively_cached_t8o() {
        let calls = Arc::new(AtomicU64::new(0));
        let calls_c = calls.clone();
        let fetch: MediaBytesFetcher = Arc::new(move |_url| {
            calls_c.fetch_add(1, Ordering::Relaxed);
            Some(b"media-bytes".to_vec())
        });
        let (provider, state) = media_source_provider_with_fetcher(fetch);
        let url = "https://zero.test/v.webm";
        assert_eq!(provider(url), Some(b"media-bytes".to_vec()), "成功返字节");
        assert!(
            state.lock().unwrap_or_else(|e| e.into_inner()).is_empty(),
            "成功不进负缓存"
        );
        assert_eq!(provider(url), Some(b"media-bytes".to_vec()));
        assert_eq!(
            calls.load(Ordering::Relaxed),
            2,
            "成功态无负缓存条目，每次调用都打网（生产由 registry present 门挡第二跳）"
        );
    }

    /// t8o 返修 G-1：provider 成功判据钉——空 2xx 体按失败处理（负缓存短路，避免登记
    /// 空源后 play 恒 miss），非 2xx 同败。
    #[test]
    fn media_http_response_ok_requires_nonempty_2xx_t8o() {
        assert!(media_http_response_ok(200, b"x"), "非空 2xx 是有效媒体");
        assert!(!media_http_response_ok(200, b""), "空 2xx 体按失败（负缓存）");
        assert!(!media_http_response_ok(204, b""), "空 2xx 体按失败（负缓存）");
        assert!(!media_http_response_ok(404, b"x"), "非 2xx 失败");
        assert!(!media_http_response_ok(503, b"x"), "非 2xx 失败");
    }

    /// P6 import map：预取路径把裸说明符经映射键解析为映射 URL 抓取；无命中保持
    /// resolve_document_url 原路径（判别：同一 import 无 map 时抓相对解析 URL）。
    #[test]
    fn collect_module_deps_resolves_bare_specifier_via_import_map() {
        let calls: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let fetch = |url: &str| -> Result<String, String> {
            calls.lock().unwrap().push(url.to_string());
            Ok("export default 1".to_string())
        };
        let map = ImportMap::parse_from_page(
            r#"{"imports": {"react": "https://assets.test/react.js"}}"#,
            "https://zero.test/",
        )
        .unwrap();
        let mut reg = HashMap::new();
        collect_module_deps(&fetch, "https://zero.test/m.js", "import 'react'", &mut reg, Some(&map)).unwrap();
        let calls = calls.into_inner().unwrap();
        assert!(
            calls.contains(&"https://assets.test/react.js".to_string()),
            "裸说明符按映射 URL 抓取：{calls:?}"
        );

        // 判别臂：无 map 同一 import → 相对解析路径抓取（旧路径，可检出误回退）。
        let calls2: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let fetch2 = |url: &str| -> Result<String, String> {
            calls2.lock().unwrap().push(url.to_string());
            Ok("export default 1".to_string())
        };
        let mut reg2 = HashMap::new();
        collect_module_deps(&fetch2, "https://zero.test/m.js", "import 'react'", &mut reg2, None).unwrap();
        let calls2 = calls2.into_inner().unwrap();
        assert!(
            calls2.contains(&"https://zero.test/react".to_string()),
            "无 map 保持相对解析原路径：{calls2:?}"
        );
    }

    /// P6：parse_page_import_map——首张合法 map 生效；解析失败忽略（多张时取后续合法张）。
    #[test]
    fn parse_page_import_map_first_valid_wins() {
        let html = r#"<script type="importmap">not json</script>
<script type="importmap">{"imports": {"react": "https://assets.test/react.js"}}</script>"#;
        let map = parse_page_import_map(html, "https://zero.test/page").expect("第二张合法 map 生效");
        assert_eq!(
            map.resolve_mapped("react", "https://zero.test/page"),
            ImportMapResolution::Resolved("https://assets.test/react.js".into())
        );
        // 无 map 页面 → None。
        assert!(parse_page_import_map("<p>no map</p>", "https://zero.test/page").is_none());
    }

    /// s260：null 条目（Blocked）终止依赖解析——collect_module_deps 对被阻断
    /// 说明符返 Err 且不回退 parent-join 抓取（此前 Blocked 按 None 降级 →
    /// 按导入方基址 join 继续抓取被阻断 URL，fetchable 即误装载）。
    /// https://html.spec.whatwg.org/multipage/webappapis.html#resolve-a-module-specifier
    #[test]
    fn collect_module_deps_blocked_entry_terminates_s260() {
        let calls: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let fetch = |url: &str| -> Result<String, String> {
            calls.lock().unwrap().push(url.to_string());
            Ok("export default 1".to_string())
        };
        let map =
            ImportMap::parse_from_page(r#"{"imports": {"https://x.test/gone.js": null}}"#, "https://x.test/").unwrap();
        let mut reg = HashMap::new();
        let err = collect_module_deps(
            &fetch,
            "https://x.test/m.js",
            "import 'https://x.test/gone.js';",
            &mut reg,
            Some(&map),
        )
        .expect_err("被阻断依赖应以解析错误终止");
        assert!(
            err.contains("gone.js") && err.contains("null entry"),
            "被阻断依赖以 null-entry 错误终止：{err}"
        );
        let calls = calls.into_inner().unwrap();
        assert!(
            !calls.iter().any(|u| u.contains("gone.js")),
            "被阻断 URL 不得回退抓取：{calls:?}"
        );
    }

    /// s260 伴随钉（resolve_mapped 三态化的共享路径）：resolve_import_dep 三态——
    /// 映射命中返映射 URL、未命中返 base join 原路径、Blocked → None（collect/handler
    /// 调用点按 None 终止）；无 map 全走 join passthrough。
    #[test]
    fn resolve_import_dep_trinity_s260() {
        let map = ImportMap::parse_from_page(
            r#"{"imports": {"react": "https://assets.test/react.js", "blocked": null}}"#,
            "https://x.test/",
        )
        .unwrap();
        assert_eq!(
            resolve_import_dep(Some(&map), "react", "https://x.test/page").as_deref(),
            Some("https://assets.test/react.js"),
            "映射命中 → 映射 URL"
        );
        assert_eq!(
            resolve_import_dep(Some(&map), "./dep.js", "https://x.test/dir/m.js").as_deref(),
            Some("https://x.test/dir/dep.js"),
            "未命中 → base join passthrough"
        );
        assert_eq!(
            resolve_import_dep(Some(&map), "blocked", "https://x.test/page"),
            None,
            "Blocked → None，调用点终止"
        );
        assert_eq!(
            resolve_import_dep(None, "./dep.js", "https://x.test/dir/m.js").as_deref(),
            Some("https://x.test/dir/dep.js"),
            "无 map → join passthrough"
        );
    }

    /// s257（承 s254 挂账）：多进程宿主 import.meta.resolve 接线——`__zw_importmap_resolve`
    /// 回调按本代 map 解析（精确键映射 / 尾斜杠前缀键组合 / URL-like 未命中 asURL 回退 /
    /// 裸说明符未映射返空 = prelude 桥 TypeError 守卫臂），快照换代重设后旧键失效。
    /// 镜像 webview 进程内路径（s254 五刀）与 tab_js_worker 同名钉。
    #[test]
    fn renderer_js_worker_importmap_resolve_wired_s257() {
        let mut worker = RendererJsWorker::spawn(6138);
        worker.set_dom_snapshot(
            r#"<script type="importmap">{"imports": {"react": "https://assets.test/react.js", "utils/": "https://assets.test/utils/"}}</script>"#,
            "https://zero.test/page",
        );
        // 精确键命中 → 映射 URL（绝对值原样）。
        assert_eq!(
            worker
                .execute_script_direct("__zw_importmap_resolve('react', 'https://zero.test/page')")
                .unwrap(),
            "https://assets.test/react.js",
            "裸键经本代 map 精确命中"
        );
        // 尾斜杠前缀键 → 子路径在映射目标下组合。
        assert_eq!(
            worker
                .execute_script_direct("__zw_importmap_resolve('utils/a.js', 'https://zero.test/page')")
                .unwrap(),
            "https://assets.test/utils/a.js",
            "前缀键组合子路径"
        );
        // URL-like 未命中 → asURL 回退（按 base 解析原路径）。
        assert_eq!(
            worker
                .execute_script_direct("__zw_importmap_resolve('./missing.js', 'https://zero.test/page')")
                .unwrap(),
            "https://zero.test/missing.js",
            "URL-like 未命中 asURL 回退"
        );
        // 裸说明符未映射 → 空串 = resolution failure（prelude 桥抛 TypeError）。
        assert_eq!(
            worker
                .execute_script_direct("__zw_importmap_resolve('unmapped', 'https://zero.test/page')")
                .unwrap(),
            "",
            "裸说明符未映射返空"
        );
        // 快照换代重设（无 map 页面）→ 旧键失效，跨代残留不可能存活。
        worker.set_dom_snapshot("<p>no map</p>", "https://zero.test/page");
        assert_eq!(
            worker
                .execute_script_direct("__zw_importmap_resolve('react', 'https://zero.test/page')")
                .unwrap(),
            "",
            "换代重设后旧映射键失效"
        );
        worker.shutdown();
    }

    /// fix ⑥（PR #114 审查 A1）：模块 fetch 非 2xx 拒绝——404 错误页 HTML 不得被当
    /// JS 源码编译（旧行为：body 原样进入 compile_dependency_iife，失败形态为误导性
    /// SyntaxError + chunk 3 次重试）。
    #[test]
    fn module_body_rejects_non_2xx_status() {
        let err = module_body_from_response(404, b"<html>Not Found</html>").unwrap_err();
        assert_eq!(err, "module fetch: HTTP 404");
        assert!(module_body_from_response(500, b"err").is_err());
        // 2xx 与边界值通过
        assert_eq!(
            module_body_from_response(200, b"export default 1").unwrap(),
            "export default 1"
        );
        assert!(module_body_from_response(299, b"ok").is_ok());
        // 199/304 拒绝（304 实际不经此路径，防御性拒绝）
        assert!(module_body_from_response(199, b"").is_err());
        assert!(module_body_from_response(304, b"").is_err());
    }

    /// js-dom R386（DC-1 多进程生产路径）：RendererJsWorker 沙箱装原生 DOM 绑定——
    /// `__zw_native_*` 工厂在 worker context 可用，且读 `set_dom_snapshot` 快照 +
    /// 换代刷新。镜像 tab_js_worker `tab_js_worker_native_bindings_installed_r386`。
    #[test]
    fn renderer_js_worker_native_bindings_installed_r386() {
        let mut worker = RendererJsWorker::spawn(61);
        worker.set_dom_snapshot(
            "<html><body><div id='main' class='c'>t</div></body></html>",
            "about:blank",
        );
        assert_eq!(
            worker
                .execute_script_direct("typeof __zw_native_element_for_id")
                .unwrap(),
            "function",
            "worker 沙箱须装原生绑定工厂"
        );
        assert_eq!(
            worker
                .execute_script_direct("__zw_native_element_for_id('main').nodeType")
                .unwrap(),
            "1",
            "native 工厂读快照 DOM 元素"
        );
        assert_eq!(
            worker
                .execute_script_direct("__zw_native_element_for_id('main').tagName")
                .unwrap(),
            "DIV"
        );
        // 快照换代刷新 DOM 源。
        worker.set_dom_snapshot("<html><body><p id='next'>n</p></body></html>", "about:blank");
        assert_eq!(
            worker
                .execute_script_direct("__zw_native_element_for_id('next').tagName")
                .unwrap(),
            "P",
            "快照换代后 native DOM 源刷新"
        );
        // ResetDocumentState 销毁重建 context → 下一快照换代全量重 install。
        worker.reset_document_state();
        worker.set_dom_snapshot("<html><body><span id='post'>s</span></body></html>", "about:blank");
        assert_eq!(
            worker
                .execute_script_direct("__zw_native_element_for_id('post').tagName")
                .unwrap(),
            "SPAN",
            "reset_context 后下一快照重 install 原生绑定"
        );
        worker.shutdown();
    }

    // T9（perf-mem M2b）：首文档快速路径——worker 启动工厂态（QuickJS context + shim
    // 刚建、尚无任何 Execute/快照命令提交）下，`reset_document_state` 跳过复位往返，
    // 首个 `set_dom_snapshot` 跳过 reply 有界等待（均不等 worker 启动完成）；任何
    // 文档/脚本载荷提交后的复位照旧走真臂（context 销毁重建 → 宿主求值全局被清，
    // 与既有导航语义一致——renderer_js_worker_document_reset_drops_old_async_page_state
    // 同款不变式）。冷启动探针实测：新标签首载的复位等待 ~91ms + 重建 ~21ms 串行在
    // 导航关键路径，本快速路径消除之。变异判别：移除 reset 侧跳过 → 启动窗内复位
    // 阻塞至启动完（时长断言转红，非跳过方向恒 ≥ QuickJS 启动量级）；移除快照侧
    // 跳过 → 启动窗内快照同理转红。
    #[test]
    fn renderer_js_worker_first_document_skips_reset_and_snapshot_wait_t9() {
        let mut worker = RendererJsWorker::spawn(9141);
        // 启动窗内复位：跳过往返即刻返回（真臂须等 worker 启动 + 重建）。
        let t0 = std::time::Instant::now();
        worker.reset_document_state();
        assert!(
            t0.elapsed() < std::time::Duration::from_millis(25),
            "工厂态复位应跳过 worker 往返即刻返回，实际 {:?}",
            t0.elapsed()
        );
        // 启动窗内首文档快照：免 reply 等待，send 即返。
        let t1 = std::time::Instant::now();
        worker.set_dom_snapshot(
            "<html><body><p id='t9fast'>f</p></body></html>",
            "https://zero.test/t9fast",
        );
        assert!(
            t1.elapsed() < std::time::Duration::from_millis(50),
            "首文档快照应免 reply 等待即刻返回，实际 {:?}",
            t1.elapsed()
        );
        // 快照照常应用（普通队列 FIFO；此求值自身有界等待，读到新文档即证应用）。
        assert_eq!(
            worker
                .execute_script_direct("__zw_native_element_for_id('t9fast').tagName")
                .unwrap(),
            "P",
            "跳过等待不改变快照应用语义"
        );
        // 文档/脚本已提交：复位走真臂 → context 销毁重建 → 宿主求值全局被清（既有
        // 导航复位语义不变，见 drops_old_async_page_state）。
        worker
            .execute_script_direct("globalThis.__t9_keep = 1;")
            .expect("preset global");
        worker.reset_document_state();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__t9_keep)").unwrap(),
            "undefined",
            "载荷提交后的复位仍销毁重建 context"
        );
        worker.set_dom_snapshot(
            "<html><body><span id='t9post'>s</span></body></html>",
            "https://zero.test/t9post",
        );
        assert_eq!(
            worker
                .execute_script_direct("__zw_native_element_for_id('t9post').tagName")
                .unwrap(),
            "SPAN",
            "真臂复位后下一快照重装原生绑定（既有语义不变）"
        );
        worker.shutdown();
    }

    // T9（perf-mem M2b）：首文档快照免等待的判别窗口——spawn 后立刻快照（worker 仍在
    // QuickJS 启动），有等待实现会阻塞至启动完成（实测 ~40-120ms），跳过实现 send 即返。
    // 阈值 25ms 对齐姊妹钉口径（低于启动窗下缘，等待型变异不留假绿窗；T9 返修 TV-F3）。
    // 快照应用语义由后续有界等待求值钉住（读新文档元素即证应用）。
    #[test]
    fn renderer_js_worker_first_snapshot_returns_during_worker_startup_t9() {
        let mut worker = RendererJsWorker::spawn(9142);
        let t0 = std::time::Instant::now();
        worker.set_dom_snapshot(
            "<html><body><b id='t9boot'>b</b></body></html>",
            "https://zero.test/t9boot",
        );
        assert!(
            t0.elapsed() < std::time::Duration::from_millis(25),
            "首文档快照不得等待 worker 启动（跳过 reply 等待），实际 {:?}",
            t0.elapsed()
        );
        assert_eq!(
            worker
                .execute_script_direct("__zw_native_element_for_id('t9boot').tagName")
                .unwrap(),
            "B",
            "启动窗内提交的快照仍须照常应用"
        );
        worker.shutdown();
    }

    /// P9-9/R5107（多进程生产路径）：`set_external_css`（runtime 同步咽喉的消费端）
    /// → `set_dom_snapshot` 钉版下发 → worker 线程局部装填 → 页面脚本 getComputedStyle
    /// 读外部 CSS，与布局管线（pipeline render 的同一 cached_css）合成源同源。
    #[test]
    fn renderer_js_worker_external_css_feeds_computed_style_p99() {
        let mut worker = RendererJsWorker::spawn(62);
        let html = "<html><head><style></style></head><body><h1>t</h1></body></html>";
        // css 未同步（LoadHtml 内联形态 / webview 尚未产出外部表）：合成源仅内联。
        worker.set_dom_snapshot(html, "https://zero.test/p99");
        assert_eq!(
            worker
                .execute_script_direct("getComputedStyle(document.querySelector('h1')).getPropertyValue('font-family')")
                .unwrap(),
            "",
            "未同步外部 CSS 时合成源不变"
        );
        // runtime sync 咽喉推入 → 下一次快照钉版 → gCS 反映（含换代失效：同 html 新 css）。
        worker.set_external_css("h1 { font-family: GithubMono, monospace; }");
        worker.set_dom_snapshot(html, "https://zero.test/p99");
        assert_eq!(
            worker
                .execute_script_direct("getComputedStyle(document.querySelector('h1')).getPropertyValue('font-family')")
                .unwrap(),
            "GithubMono, monospace",
            "外部 CSS 经快照钉版进 gCS 合成源"
        );
        // 跨文档清空：worker 臂每次快照无条件覆盖 → 残留不可能存活。
        worker.set_external_css("");
        worker.set_dom_snapshot("<html><body><h1>u</h1></body></html>", "https://zero.test/p99b");
        assert_eq!(
            worker
                .execute_script_direct("getComputedStyle(document.querySelector('h1')).getPropertyValue('font-family')")
                .unwrap(),
            "",
            "跨文档 css 清空后旧规则不得残留"
        );
        // P9-9 返修（DEF-1）第四相：导航复位路径（reset_document_state）必须镜像清槽——
        // 不经显式 set_external_css("")，装过外部 CSS 的文档导航后旧规则不得进新文档 gCS。
        worker.set_external_css("h1 { font-family: GithubMono, monospace; }");
        worker.reset_document_state();
        worker.set_dom_snapshot("<html><body><h1>v</h1></body></html>", "https://zero.test/p99c");
        assert_eq!(
            worker
                .execute_script_direct("getComputedStyle(document.querySelector('h1')).getPropertyValue('font-family')")
                .unwrap(),
            "",
            "reset_document_state 后旧页外部 CSS 不得残留到新文档 gCS"
        );
        worker.shutdown();
    }

    /// s177（多进程生产路径）：`set_external_css_entries`（runtime 同步咽喉的消费端）
    /// → `set_dom_snapshot` 钉版下发 → worker 臂 entries 发布 → 页面脚本 gCS 按
    /// **文档序**交错装配：link 在文档 `<style>` 之前 → 文档表后到后胜 → Arial 胜。
    /// blob 字段与条目文本刻意分歧（BlobFont）——若臂退化回 blob 发布（整体前置），
    /// BlobFont 反超文档表，断言即红：同时钉「条目为权威源、blob 字段被忽略」。
    /// 锚失配条目尾接（collector 回落）使复位残留显形为 GithubMono，空槽显形为 ""。
    #[test]
    fn renderer_js_worker_external_css_entries_document_order_s177() {
        let mut worker = RendererJsWorker::spawn(63);
        let html = "<html><head><link rel=\"stylesheet\" href=\"late.css\" id=\"ext\">\
                    <style>#h { font-family: Arial, serif; }</style></head>\
                    <body><h1 id=\"h\">t</h1></body></html>";
        // runtime sync 咽喉推入（条目 + 分歧 blob）→ 快照钉版 → 交错装配。
        worker.set_external_css("#h { font-family: BlobFont, monospace; }");
        worker.set_external_css_entries(vec![(
            "#ext".to_string(),
            "#h { font-family: GithubMono, monospace; }".to_string(),
        )]);
        worker.set_dom_snapshot(html, "https://zero.test/s177");
        assert_eq!(
            worker
                .execute_script_direct("getComputedStyle(document.getElementById('h')).getPropertyValue('font-family')")
                .unwrap(),
            "Arial, serif",
            "条目按文档序交错：link 先于文档 <style>，同特异度后到后胜"
        );
        // P9-9（DEF-1）复位相镜像：reset_document_state 清条目槽——新文档锚失配的
        // 旧条目若残留会尾接进级联（GithubMono 显形），清空则合成源仅文档（"" 显形）。
        worker.reset_document_state();
        worker.set_dom_snapshot(
            "<html><body><h1 id=\"h\">u</h1></body></html>",
            "https://zero.test/s177b",
        );
        assert_eq!(
            worker
                .execute_script_direct("getComputedStyle(document.getElementById('h')).getPropertyValue('font-family')")
                .unwrap(),
            "",
            "reset_document_state 后旧页条目不得残留到新文档 gCS"
        );
        worker.shutdown();
    }

    // slice27（site-compat baidu 建议链 su 注册，2026-10-04）：**Window named access
    // 须随快照落地注册**。spec：文档树内带 id 的元素可作 `window.<id>` 裸标识符访问，
    // 且随文档换代更新。缺陷形态（活体 B/702336f67 首载实测）：shim 的 install 自调用
    // 仅发生在 shim eval（bootstrap 时 dom_html 恒空；reset 时读到的是**上一文档**的
    // 快照）——首载快照落地后无人注册 → `window.su`/`window.kw` 永不出现，baidu 建议
    // 链静默死。钉：快照落地后 id 元素立即可裸访问；页面脚本自建同名全局不被遮蔽
    //（spec：脚本 own property 位于 WindowProperties 之下）；文档换代后消失的 id 全局
    // 被回收（不留上一文档悬挂元素）。
    // https://html.spec.whatwg.org/multipage/window-object.html#named-access-on-the-window-object
    #[test]
    fn renderer_js_worker_named_access_registers_after_snapshot_s27() {
        let mut worker = RendererJsWorker::spawn(63);
        // 首载：快照落地即注册（修复前此处 undefined——install 只在 shim eval 跑过、
        // 当时 dom_html 尚空）。
        worker.set_dom_snapshot(
            "<html><body><div id='s27target'></div><span id='s27gone'></span>\
             <div id='s27-not-ident'></div></body></html>",
            "https://example.test/",
        );
        assert_eq!(
            worker.execute_script_direct("typeof globalThis.s27target").unwrap(),
            "object",
            "快照落地后 id 元素须可裸标识符访问（spec named access）"
        );
        // 负控制 1：页面脚本自建同名全局不被遮蔽（装后设置——own property 优先）。
        worker
            .execute_script_direct("globalThis.s27target = 'page-owned'")
            .unwrap();
        // 负控制 2：非标识符形态 id 不注册（spec 仅合法标识符可裸访问）。
        // slice28（RP-2 补强）：此前仅注释宣称、无断言（幽灵注释）——落断言。
        assert_eq!(
            worker
                .execute_script_direct("String(globalThis['s27-not-ident'] === undefined)")
                .unwrap(),
            "true",
            "非标识符 id（含连字符）不注册为全局"
        );
        // 换代：s27target id 保留、s27gone 移除、s27added 新增（slice28 RP-2 正向注册
        // 断言——换代新增 id 须随快照落地出现）、脚本自有全局保留。
        worker.set_dom_snapshot(
            "<html><body><div id='s27target'></div><div id='s27added'></div></body></html>",
            "https://example.test/",
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.s27target)").unwrap(),
            "page-owned",
            "脚本自建同名全局不被 named access 覆盖"
        );
        assert_eq!(
            worker.execute_script_direct("typeof globalThis.s27added").unwrap(),
            "object",
            "换代新增 id 元素随快照落地注册（空洞 A）"
        );
        assert_eq!(
            worker
                .execute_script_direct("String(globalThis.s27gone === undefined)")
                .unwrap(),
            "true",
            "换代后消失的 id 元素全局被回收（不留上一文档悬挂元素）"
        );
        // 二次换代到空 id 文档：注册面清空，重建 context 后（reset）仍随快照恢复。
        worker.reset_document_state();
        worker.set_dom_snapshot("<html><body></body></html>", "https://example.test/");
        assert_eq!(
            worker.execute_script_direct("typeof globalThis.s27target").unwrap(),
            "undefined",
            "reset 后无 id 文档不残留命名属性"
        );
        worker.shutdown();
    }

    // slice28（site-compat Window named access name 属性面，RP-1）：name 面注册钉。
    // spec named access 除 id 面外覆盖 embed/form/img/object 四元素的非空
    // name 内容属性（树序合并；iframe 属 navigable target name 源，委托 shim R139
    // contentWindow 注册，不入本面）；快照落地注册须同达 name 面，换代回收口径与
    // id 面一致（不留上一文档悬挂 name 全局）。修前形态：name-only 元素不可裸访问
    //（collect 仅收 [id]，RP-1 缺陷轮 S1）。
    // https://html.spec.whatwg.org/multipage/window-object.html#named-access-on-the-window-object
    #[test]
    fn renderer_js_worker_named_access_name_face_registers_s28() {
        let mut worker = RendererJsWorker::spawn(64);
        worker.set_dom_snapshot(
            "<html><body>\
             <form name='s28form'></form>\
             <input name='s28q'>\
             <img id='s28img' name='s28imgname'>\
             <iframe name='s28fr'></iframe>\
             </body></html>",
            "https://example.test/",
        );
        assert_eq!(
            worker.execute_script_direct("typeof globalThis.s28form").unwrap(),
            "object",
            "name 面注册：form name= 可裸访问（修前 undefined）"
        );
        assert_eq!(
            worker.execute_script_direct("typeof globalThis.s28imgname").unwrap(),
            "object",
            "name+id 并存元素两名字均可裸访问"
        );
        assert_eq!(
            worker.execute_script_direct("typeof globalThis.s28img").unwrap(),
            "object",
            "id 面不回归（同页 id 元素照常注册）"
        );
        // iframe name= 不入快照注册面（spec：iframe 属 child navigable target name 源
        // ——shim R139 已以 contentWindow 值注册 named iframe 全局；本面若以元素先占
        // 名会压制 R139 注册，值类型倒退）。断言形态=非元素（R139 触发时序不定：
        // load 派发早则已注册 contentWindow[object Object]、晚则 undefined——两者都
        // 是「未以元素占名」的正确边界形态）。
        assert_eq!(
            worker
                .execute_script_direct("String(!!(window.s28fr && window.s28fr.nodeType === 1))")
                .unwrap(),
            "false",
            "iframe name 不被本面以元素占名（R139 contentWindow 委托保持）"
        );
        assert_eq!(
            worker
                .execute_script_direct("String(globalThis.s28q === undefined)")
                .unwrap(),
            "true",
            "负面：input 非 name-able 元素不注册"
        );
        // 换代：s28form 移除 → name 全局回收；保留 name 元素持续可用。
        worker.set_dom_snapshot(
            "<html><body><img id='s28img' name='s28imgname'></body></html>",
            "https://example.test/",
        );
        assert_eq!(
            worker
                .execute_script_direct("String(globalThis.s28form === undefined)")
                .unwrap(),
            "true",
            "换代后消失的 name 元素全局被回收（不留悬挂 name 全局）"
        );
        assert_eq!(
            worker.execute_script_direct("typeof globalThis.s28imgname").unwrap(),
            "object",
            "换代保留的 name 元素全局持续可用"
        );
        worker.shutdown();
    }

    // slice30（RP-1 同名多命中 HTMLCollection 面，2026-10-04）：同名多命中时 spec 要求
    // 返 HTMLCollection——WindowProperties 命名属性取值算法：唯一 named object 返元素
    // 本身，多命中返以文档为根、含全部同名 named object 的 HTMLCollection（树序）。
    // named object = 文档树内带 id 元素 + embed/form/img/object 非空 name 元素（同元素
    // id/name 同值只算一个）。修前形态：getElementById/querySelector 均首命中 → 单元素
    //（slice28 缺陷轮 I-1 定性、slice29 testeff I-6 核实守卫空缺）。
    // https://html.spec.whatwg.org/multipage/window-object.html#named-access-on-the-window-object
    // https://webidl.spec.whatwg.org/#WindowProperties
    #[test]
    fn renderer_js_worker_named_access_multi_match_collection_s30() {
        let mut worker = RendererJsWorker::spawn(65);
        worker.set_dom_snapshot(
            "<html><body>\
             <img name='s30mm' data-mark='img-a'>\
             <img name='s30mm' data-mark='img-b'>\
             <div id='s30mm' data-mark='div-c'></div>\
             </body></html>",
            "https://example.test/",
        );
        // 多命中 → HTMLCollection（修前：id 面查无 → name 面 querySelector 首命中单元素）。
        assert_eq!(
            worker
                .execute_script_direct("String(window.s30mm instanceof window.HTMLCollection)")
                .unwrap(),
            "true",
            "同名多命中须返 HTMLCollection（修前单元素）"
        );
        assert_eq!(
            worker.execute_script_direct("String(window.s30mm.length)").unwrap(),
            "3",
            "集合长度 = named object 命中数（2 img name 面 + 1 div id 面）"
        );
        // 树序 + 成员 identity（data-mark 判别，不依赖 tag 启发）。
        assert_eq!(
            worker
                .execute_script_direct(
                    "window.s30mm[0].getAttribute('data-mark') + '|' + \
                     window.s30mm[1].getAttribute('data-mark') + '|' + \
                     window.s30mm[2].getAttribute('data-mark')"
                )
                .unwrap(),
            "img-a|img-b|div-c",
            "集合成员按树序排列（spec named objects tree order）"
        );
        // namedItem 接口成员可用（HTMLCollection 专有，id/name 首匹配）。
        assert_eq!(
            worker
                .execute_script_direct("String(window.s30mm.namedItem('s30mm') === window.s30mm[0])")
                .unwrap(),
            "true",
            "多命中集合具 namedItem 接口成员（首匹配）"
        );
        worker.shutdown();
    }

    // slice30 单命中回归守卫：唯一 named object 时仍返元素本身（RP-1 不改单命中语义
    // ——slice27/28 修复面保持）。id 面 + name 面各一例。
    #[test]
    fn renderer_js_worker_named_access_single_match_element_regression_s30() {
        let mut worker = RendererJsWorker::spawn(66);
        worker.set_dom_snapshot(
            "<html><body>\
             <div id='s30single'></div>\
             <form name='s30f'></form>\
             </body></html>",
            "https://example.test/",
        );
        assert_eq!(
            worker
                .execute_script_direct("String(window.s30single && window.s30single.nodeType === 1)")
                .unwrap(),
            "true",
            "单命中 id 元素仍为元素（回归守卫）"
        );
        assert_eq!(
            worker
                .execute_script_direct("String(window.s30f && window.s30f.nodeType === 1)")
                .unwrap(),
            "true",
            "单命中 name 元素仍为元素（回归守卫）"
        );
        assert_eq!(
            worker
                .execute_script_direct("String(window.s30single instanceof window.HTMLCollection)")
                .unwrap(),
            "false",
            "单命中不被误装为集合（元素形态保持）"
        );
        worker.shutdown();
    }

    // slice30 负控 + 换代回收：① 非 name-able 元素（input）多命中不注册（spec name 面
    // 仅 embed/form/img/object）；② name 面多命中 collection 形态；③ 换代多命中→单命中
    // 集合回收、元素重装；④ 名消失后 collection 全局同在回收口径（修前 collection 无
    // nodeType 标记、不在换代回收扫描内——悬挂全局）。
    #[test]
    fn renderer_js_worker_named_access_multi_negative_and_reclaim_s30() {
        let mut worker = RendererJsWorker::spawn(67);
        worker.set_dom_snapshot(
            "<html><body>\
             <input name='s30q'><input name='s30q'>\
             <img name='s30m1'><img name='s30m1'>\
             </body></html>",
            "https://example.test/",
        );
        assert_eq!(
            worker
                .execute_script_direct("String(window.s30q === undefined)")
                .unwrap(),
            "true",
            "负面：input 非 name-able，多命中也不注册"
        );
        assert_eq!(
            worker
                .execute_script_direct(
                    "String(window.s30m1 instanceof window.HTMLCollection && window.s30m1.length === 2)"
                )
                .unwrap(),
            "true",
            "name 面多命中（双 form/img 同名）为 collection"
        );
        // 换代：多命中 → 单命中：collection 回收、单元素重装（生命周期跟快照）。
        worker.set_dom_snapshot("<html><body><img name='s30m1'></body></html>", "https://example.test/");
        assert_eq!(
            worker
                .execute_script_direct("String(window.s30m1 && window.s30m1.nodeType === 1)")
                .unwrap(),
            "true",
            "多命中转单命中后为元素（集合不残留）"
        );
        // 再换代：名消失 → 全局回收（collection 与元素同口径，不留悬挂）。
        worker.set_dom_snapshot(
            "<html><body><img name='s30m1'><img name='s30m1'></body></html>",
            "https://example.test/",
        );
        worker.set_dom_snapshot("<html><body><div></div></body></html>", "https://example.test/");
        assert_eq!(
            worker
                .execute_script_direct("String(window.s30m1 === undefined)")
                .unwrap(),
            "true",
            "换代后消失的多命中名全局回收（collection 在回收口径内）"
        );
        worker.shutdown();
    }

    // r2s2（导航后 TITLE 一致性）：document.title 随快照换代重读——同 worker 就地换文档
    // （表单提交/location.assign 等渲染进程内导航的落地形态）后，getter 不得返回旧文档
    // 缓存。修前形态：getter 首读惰性缓存（part06 `_doc_title`）后永久驻留，导航后仍返回
    // 上一文档标题（baidu 表单提交旅程实测：提交后 title 滞留首页标题）；占位文档期首读
    // 则缓存空串，真文档换入后仍读空。修法：`__zw_reset_pending_state`（SetDomSnapshot
    // 每次安装调用，含同 URL 重载形态）置 `_doc_title = null`。
    // https://html.spec.whatwg.org/multipage/dom.html#document.title
    #[test]
    fn renderer_js_worker_document_title_refreshes_on_snapshot_swap_r2s2() {
        let mut worker = RendererJsWorker::spawn(69);
        // 文档 A：读一次 title（缓存落「PAGE1-TITLE」——旅程/埋点导航前读 title 的常态）。
        worker.set_dom_snapshot(
            "<html><head><title>PAGE1-TITLE</title></head><body></body></html>",
            "https://example.test/p1.html",
        );
        assert_eq!(
            worker.execute_script_direct("String(document.title)").unwrap(),
            "PAGE1-TITLE",
            "文档 A title getter 读首 <title> 文本"
        );
        // 导航：URL 变化换文档 B → title 须重读为新文档值（修前残留 PAGE1-TITLE）。
        // 镜像 navigate_with 序列：先 reset_document_state（清旧文档 pending mutations/
        // timer 桥状态），后 SetDomSnapshot 安装新文档。
        worker.reset_document_state();
        worker.set_dom_snapshot(
            "<html><head><title>SERP-TITLE</title></head><body></body></html>",
            "https://example.test/p2.html",
        );
        assert_eq!(
            worker.execute_script_direct("String(document.title)").unwrap(),
            "SERP-TITLE",
            "导航换文档后 document.title 反映新文档（缓存随换代失效）"
        );
        // 变体：显式 set 过的缓存同样随换代失效（新文档值非 setter 残留）。
        worker.execute_script_direct("document.title = 'SCRIPT-SET';").unwrap();
        worker.reset_document_state();
        worker.set_dom_snapshot(
            "<html><head><title>POST-TITLE</title></head><body></body></html>",
            "https://example.test/p3.html",
        );
        assert_eq!(
            worker.execute_script_direct("String(document.title)").unwrap(),
            "POST-TITLE",
            "显式 set 后导航，document.title 反映新文档（setter 缓存不跨文档）"
        );
        // 变体：同 URL 快照替换（重载形态）——服务端标题可能已变，title 同步重读。
        worker.set_dom_snapshot(
            "<html><head><title>RELOAD-TITLE</title></head><body></body></html>",
            "https://example.test/p3.html",
        );
        assert_eq!(
            worker.execute_script_direct("String(document.title)").unwrap(),
            "RELOAD-TITLE",
            "同 URL 快照替换后 document.title 重读（重载语义）"
        );
        worker.shutdown();
    }

    // example.com /s.js 同构复刻（2026-12-27）：insertAdjacentHTML 动态插入多语言段 →
    // querySelectorAll + spread 取段 → body.prepend(p) **移动**选中段。修前 prepend 走
    // `_insertAdjacentVariadic` 文本兜底 `String(item)`＝'[object Element]' 文本入树
    //（截图实锤：页面顶部出现字面 "[object Element]"，段落未被移动）。R4200 只接住
    // `__zwSelector` 项；本钉钉动态插入（insertAdjacentHTML 产物）经 QSA 取回后的
    // prepend 面无泄漏且节点真实移动。
    #[test]
    fn renderer_js_worker_prepend_qsa_element_moves_not_stringifies_r4200b() {
        let mut worker = RendererJsWorker::spawn(69);
        worker.set_dom_snapshot("<html><body><p id='en'>EN</p></body></html>", "https://example.com/");
        let out = worker
            .execute_script_direct(
                "var B = document.body;\
                 B.children[0].insertAdjacentHTML('afterend', '<p lang=zh>ZH-TXT</p><p lang=fr>FR-TXT</p>');\
                 var P = [...B.querySelectorAll('p')];\
                 var p = null;\
                 for (var i = 0; i < P.length; i++) { if (P[i].lang === 'zh') { p = P[i]; break; } }\
                 B.prepend(p);\
                 var t = String(B.textContent);\
                 (t.indexOf('object Element') >= 0 ? 'LEAK' : (t.indexOf('ZH-TXT') >= 0 ? 'OK' : 'MISS'))",
            )
            .unwrap();
        assert_eq!(
            out, "OK",
            "prepend 应移动节点而非字符串化（textContent 含 ZH-TXT、无 [object Element]）"
        );
        worker.shutdown();
    }

    // 刀㊻（2026-12-27）无标记元素项禁入文本兜底——example.com /s.js body.prepend 页面
    // 顶部 '[object Element]' 字面泄漏（设备探针 id=UU：QSA R309 融合重建返回的 R304
    // pending-overlay wrapper 无 handle/__zwSelector，全分支脱落进 `String(item)` 文本
    // 兜底异步入树）的回归钉：元素形态对象（nodeType 1 无标记）prepend 后 body 文本
    // 不得出现字面泄漏；null 维持 R117 'null' DOMString 语义。
    #[test]
    fn renderer_js_worker_prepend_markerless_element_never_stringifies_r4200c() {
        let mut worker = RendererJsWorker::spawn(70);
        worker.set_dom_snapshot(
            "<html><body><p id='base'>BASE</p></body></html>",
            "https://example.com/",
        );
        // sel 宿主：元素形态对象 prepend → 不得铸 '[object Element]' 文本。
        assert_eq!(
            worker
                .execute_script_direct(
                    "document.body.prepend({ nodeType: 1 });\
                     var t = String(document.body.textContent);\
                     (t.indexOf('object Element') >= 0 ? 'LEAK' : 'OK')",
                )
                .unwrap(),
            "OK",
            "无标记元素项 prepend 禁入文本兜底（sel 宿主）"
        );
        // handle 容器：同形态对象 → 不得铸文本；null 仍走 'null' 文本（R117 不回退）。
        assert_eq!(
            worker
                .execute_script_direct(
                    "var c = document.createElement('div');\
                     c.prepend({ nodeType: 1 });\
                     document.body.appendChild(c);\
                     var t1 = String(document.body.textContent).indexOf('object Element') < 0 ? 'OK1' : 'LEAK1';\
                     var c2 = document.createElement('div');\
                     c2.prepend(null);\
                     document.body.appendChild(c2);\
                     var t2 = String(document.body.textContent).indexOf('null') >= 0 ? 'OK2' : 'MISS2';\
                     t1 + t2",
                )
                .unwrap(),
            "OK1OK2",
            "handle 容器元素对象跳过铸文本；null 维持 'null' 文本"
        );
        worker.shutdown();
    }

    // slice32（RP-3）renderer 面 live 钉：重装（登记·回收链路等价形态：删全局 +
    // __zwInstallNamedAccess）产出的 live 集合同代内接棒维护——appendChild 即时 +1。
    // 原 PD（ledger 在快照落地时点安装的集合对同代脚本 childList 变异聋化——probe 实证
    // 集合存在、__zwHC 可读、注册表空）已由 slice33 Fix A 收口（`__zw_reset_pending_state`
    // 先于 slice27 重装，注册表存活，见 SetDomSnapshot 臂次序注释），快照臂面由 s34 钉
    // `renderer_js_worker_snapshot_collection_live_mutation_s34` 常驻直断；本钉保留
    // 手工重装形态的证立价值（修前无 liveSpec：重装后 append 仍恒 2）。
    #[test]
    fn renderer_js_worker_named_access_reinstall_collection_live_s32() {
        let mut worker = RendererJsWorker::spawn(68);
        worker.set_dom_snapshot(
            "<html><body><div id='s32lv'></div><div id='s32lv'></div></body></html>",
            "https://example.test/",
        );
        assert_eq!(
            worker.execute_script_direct("String(window.s32lv.length)").unwrap(),
            "2",
            "安装时点多命中集合（slice30 基线）"
        );
        // 重装：删全局 + install（renderer 换代登记·重装链路的同代缩影）→ live 集合。
        worker
            .execute_script_direct("delete globalThis.s32lv; __zwInstallNamedAccess();")
            .unwrap();
        worker
            .execute_script_direct(
                "window.__s32add = document.createElement('div');\
             window.__s32add.setAttribute('id', 's32lv');\
             document.body.appendChild(window.__s32add);",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(window.s32lv.length)").unwrap(),
            "3",
            "重装集合同代内 live：appendChild 即时 +1（修前静态恒 2）"
        );
        worker
            .execute_script_direct("document.body.removeChild(window.__s32add);")
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(window.s32lv.length)").unwrap(),
            "2",
            "removeChild 即时 -1（live）"
        );
        worker.shutdown();
    }

    // slice34（RP-3 修复面钉债收口，slice33 testeff 评审 S-1）：**聋集合探针常驻钉**——
    // 快照臂（ledger 路径）装出的多命中集合同代内 live。slice33 Fix A（SetDomSnapshot 臂
    // `__zw_reset_pending_state` 先于 slice27 重装）的回退形态（重装 → 清算旧序）把新装入
    // `_zwLiveCollections` 的集合随即抹除（part05.js reset 内 `_zwLiveCollections.length = 0`），
    // 注册表恒空、slice32 live 维护在 renderer 永不生效：appendChild 后 len 恒 2（聋）。
    // 本钉以「set_dom_snapshot 装集合 → 同代脚本 appendChild → len 即时 +1」直断次序修复面
    //——s32 钉的手工重装形态（delete + __zwInstallNamedAccess）绕开快照臂、Fix A 回退下
    // 仍绿，与本钉互补。RED→GREEN 归档：diag/evidence/slice34/red-mutation/fixA-reset-order/。
    #[test]
    fn renderer_js_worker_snapshot_collection_live_mutation_s34() {
        let mut worker = RendererJsWorker::spawn(69);
        worker.set_dom_snapshot(
            "<html><body><div id='s34lc'>a</div><div id='s34lc'>b</div></body></html>",
            "https://example.test/",
        );
        assert_eq!(
            worker.execute_script_direct("String(window.s34lc.length)").unwrap(),
            "2",
            "安装时点多命中集合（快照臂 ledger 路径，slice30 基线）"
        );
        // 同代变异：appendChild → 集合即时 +1（Fix A 回退时注册表被 reset 抹除 → 恒 2 聋）。
        worker
            .execute_script_direct(
                "window.__s34add = document.createElement('div');\
             window.__s34add.setAttribute('id', 's34lc');\
             document.body.appendChild(window.__s34add);",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(window.s34lc.length)").unwrap(),
            "3",
            "快照臂集合同代 live：appendChild 即时 +1（Fix A 回退时恒 2 聋）"
        );
        assert_eq!(
            worker
                .execute_script_direct("String(window.s34lc[2] === window.__s34add)")
                .unwrap(),
            "true",
            "集合新成员即变异节点（identity，非重建副本）"
        );
        worker
            .execute_script_direct("document.body.removeChild(window.__s34add);")
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(window.s34lc.length)").unwrap(),
            "2",
            "removeChild 即时 -1（live 双向）"
        );
        worker.shutdown();
    }

    // slice34（ghost 面 gate 资产化，timeline2 12/12 配方的确定性核心常驻化）：跨文档
    // 换代集合无残影——gen1 快照装集合 → 跨文档导航 gen2（同 id 同位重建、内容换代）→
    // 集合成员整体随新快照刷新（无 gen1 残留成员）→ 换代后同代 append 仍 live。对应
    // timeline2 每轮「同位重建 → 失效 → 重装 → append 后无残影」链；webview 双表残影面
    //（handle 残端复活）由 webview.rs evict 单测 s34 钉守，本钉守 renderer 集合视图面。
    // 修前 Fix A 回退时 append 腿红（重装出的集合被 reset 抹除注册 → 聋化恒 2）。
    #[test]
    fn renderer_js_worker_cross_document_collection_no_ghost_s34() {
        let mut worker = RendererJsWorker::spawn(70);
        worker.set_dom_snapshot(
            "<html><body><div id='s34cd' data-phase='gen1'>x</div>\
             <div id='s34cd' data-phase='gen1'>y</div></body></html>",
            "https://example.test/doc1",
        );
        assert_eq!(
            worker.execute_script_direct("String(window.s34cd.length)").unwrap(),
            "2",
            "gen1 安装时点集合"
        );
        // 跨文档导航（url 换代）：同 id 同位重建、内容 gen2 → 集合随新快照重装。
        worker.set_dom_snapshot(
            "<html><body><div id='s34cd' data-phase='gen2'>x2</div>\
             <div id='s34cd' data-phase='gen2'>y2</div></body></html>",
            "https://example.test/doc2",
        );
        assert_eq!(
            worker.execute_script_direct("String(window.s34cd.length)").unwrap(),
            "2",
            "换代后集合长度随新快照（不累积旧文档成员）"
        );
        assert_eq!(
            worker
                .execute_script_direct(
                    "window.s34cd[0].getAttribute('data-phase') + '|' + \
                     window.s34cd[1].getAttribute('data-phase')"
                )
                .unwrap(),
            "gen2|gen2",
            "集合成员整体换代（无 gen1 残影成员）"
        );
        // 换代后同代 append 仍 live（重装出的集合接棒 live 维护）。
        worker
            .execute_script_direct(
                "window.__s34cd3 = document.createElement('div');\
             window.__s34cd3.setAttribute('id', 's34cd');\
             window.__s34cd3.setAttribute('data-phase', 'gen3');\
             document.body.appendChild(window.__s34cd3);",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(window.s34cd.length)").unwrap(),
            "3",
            "换代后集合 live：append 即时 +1（Fix A 回退时聋化恒 2）"
        );
        worker.shutdown();
    }

    // slice36（RP-3 动态名面）renderer 钉：脚本后建名（createElement + id + appendChild）
    // 访问时解析——同 execute 内（_mo_notify 注册面即时）与跨 execute（宿主批应用后，
    // `__zwNADynElsStore` 账本 + `__zwNamedAccessInstalled` 换代登记存活）；移除注销。
    // 修前脚本后建名恒 undefined（slice32 边界钉申报面）。
    #[test]
    fn renderer_js_worker_named_access_dynamic_resolve_s36() {
        let mut worker = RendererJsWorker::spawn(71);
        worker.set_dom_snapshot("<html><body></body></html>", "https://example.test/");
        // 脚本后建：pending 节点 appendChild → _mo_notify 注册（spec named property
        // visibility 每次访问对当前文档树求值，shim 以注册表增量维护近似）。
        worker
            .execute_script_direct(
                "window.__s36d = document.createElement('div');\
             window.__s36d.setAttribute('id', 's36dyn');\
             document.body.appendChild(window.__s36d);",
            )
            .unwrap();
        assert_eq!(
            worker
                .execute_script_direct("String(window.s36dyn === window.__s36d)")
                .unwrap(),
            "true",
            "同 execute 内访问时解析（修前恒 undefined）"
        );
        // 跨 execute（宿主批应用后）：动态安装值不因换代账本缺席而悬挂。
        assert_eq!(
            worker
                .execute_script_direct("String(window.s36dyn && window.s36dyn.nodeType === 1)")
                .unwrap(),
            "true",
            "跨 execute 仍解析（账本 + 换代登记存活）"
        );
        // 移除注销：removeChild → 真离树 → 全局回收（脚本自有改写不追删口径不变）。
        worker
            .execute_script_direct("document.body.removeChild(window.__s36d);")
            .unwrap();
        assert_eq!(
            worker
                .execute_script_direct("String(window.s36dyn === undefined)")
                .unwrap(),
            "true",
            "移除后名注销（spec：离树 named object 退出 WindowProperties）"
        );
        worker.shutdown();
    }

    // slice40（RP-3 残余②）：换文档重置全链路钉——同 context 快照换代（文档 A → 文档
    // B）后：旧文档静态名与脚本动态名全部回收（spec：document 替换后 named property
    // 按新文档重算，不留上一文档悬挂）、新文档静态名重装、动态注册面对新文档照常
    // 工作（不聋化）。engine 面（part38 named_access_reset_registry_functional_s40）
    // 锁 shim 换代钩子；本钉锁 js_worker SetDomSnapshot 臂全序（回收 → 重装 → 登记）。
    // https://html.spec.whatwg.org/multipage/window-object.html#named-access-on-the-window-object
    #[test]
    fn renderer_js_worker_named_access_document_reset_s40() {
        let mut worker = RendererJsWorker::spawn(79);
        // 文档 A：静态 id 名 + 脚本动态名。
        worker.set_dom_snapshot(
            "<html><body><div id='da40'></div></body></html>",
            "https://example.test/a",
        );
        worker
            .execute_script_direct(
                "window.__da40d = document.createElement('div');\
             window.__da40d.setAttribute('id', 'dyna40');\
             document.body.appendChild(window.__da40d);",
            )
            .unwrap();
        assert_eq!(
            worker
                .execute_script_direct("String(window.dyna40 === window.__da40d)")
                .unwrap(),
            "true",
            "文档 A 动态名解析（基线）"
        );
        assert_eq!(
            worker
                .execute_script_direct("String(window.da40 && window.da40.nodeType === 1)")
                .unwrap(),
            "true",
            "文档 A 静态名解析（基线）"
        );
        // 文档 B：快照换代（同 context，SPA 形态）。
        worker.set_dom_snapshot(
            "<html><body><div id='db40'></div></body></html>",
            "https://example.test/b",
        );
        assert_eq!(
            worker
                .execute_script_direct("String(typeof window.dyna40 === 'undefined')")
                .unwrap(),
            "true",
            "旧文档动态名跨换代回收（不留悬挂）"
        );
        assert_eq!(
            worker
                .execute_script_direct("String(typeof window.da40 === 'undefined')")
                .unwrap(),
            "true",
            "旧文档静态名跨换代回收（新文档无同名 id）"
        );
        assert_eq!(
            worker
                .execute_script_direct("String(window.db40 && window.db40.nodeType === 1)")
                .unwrap(),
            "true",
            "新文档静态名重装"
        );
        worker
            .execute_script_direct(
                "window.__db40d = document.createElement('div');\
             window.__db40d.setAttribute('id', 'dynb40');\
             document.body.appendChild(window.__db40d);",
            )
            .unwrap();
        assert_eq!(
            worker
                .execute_script_direct("String(window.dynb40 === window.__db40d)")
                .unwrap(),
            "true",
            "新文档动态注册面照常工作（换文档不聋化）"
        );
        worker.shutdown();
    }

    // slice18（site-compat baidu 建议链 /sugrec，R-baidu8 接管收尾）：SetDomSnapshot 置位
    // `__zwHostOwnsDynamicScripts`——动态 src 脚本单点归属宿主管线，shim R387b 页面 fetch
    // 通道（cors 语义）整体跳过，动态脚本归 PendingDynamicScripts no-cors 取回。
    // 负控制：无本置位时 R387b 对跨域 classic script 误派 error、同源与宿主 tick 双执行
    //（engine part25 r387b 两段钉双向覆盖）；reset_context 销毁重建 context 后下一快照
    // 须重新置位。
    // https://html.spec.whatwg.org/multipage/scripting.html#fetch-a-classic-script
    #[test]
    fn renderer_js_worker_snapshot_declares_host_owns_dynamic_scripts() {
        let mut worker = RendererJsWorker::spawn(62);
        worker.set_dom_snapshot("<html><body><div id='a'></div></body></html>", "about:blank");
        assert_eq!(
            worker
                .execute_script_direct("String(globalThis.__zwHostOwnsDynamicScripts === true)")
                .unwrap(),
            "true",
            "SetDomSnapshot 后宿主动态脚本所有权标志置位"
        );
        // ResetDocumentState 销毁重建 context → 下一快照换代重新置位。
        worker.reset_document_state();
        assert_eq!(
            worker
                .execute_script_direct("String(globalThis.__zwHostOwnsDynamicScripts === true)")
                .unwrap(),
            "false",
            "reset_context 后标志随 context 销毁（未置位态回到 R387b 原行为）"
        );
        worker.set_dom_snapshot("<html><body><span id='b'></span></body></html>", "about:blank");
        assert_eq!(
            worker
                .execute_script_direct("String(globalThis.__zwHostOwnsDynamicScripts === true)")
                .unwrap(),
            "true",
            "换代后标志重新置位（先于页面脚本就位）"
        );
        worker.shutdown();
    }

    // js-dom R384 不变式钉（github home exc1 根因修复，2026-10-09）：跨文档导航 =
    // ResetDocumentState（reset_context，native 工厂随 context 销毁）→ 下一
    // SetDomSnapshot 跨代际全量 native install。native HTMLElement FunctionTemplate
    // build_and_register 无条件 `global.set("HTMLElement")`；修复前 reset 臂先重放
    // shim、本序列 native 后至覆盖之 → 页面 CE 类 `class X extends HTMLElement` 的
    // 升级走 shim `_ceRunCtor` class 分支（依赖 shim ctor 桥消费 `_zwCeExisting` 注入
    // this 为既有元素）时 base 落到 native ctor：this 预分配（polyfill 路径 upgrade
    // ffi 空 → `or_else` 新建 detached div 绑定），ctor 体 own property 落到被
    // `_ceRunCtor` 丢弃的构造产物 → createElement 产物仅原型正确、字段全空。live 复现：
    // turbo FrameElement `this.delegate = new h.delegateConstructor(this)` 缺失 →
    // `Object.getPrototypeOf(undefined)` TypeError（behaviors SANDBOX-ERR，beacon 链
    // 见 .acceptance/site-optimizer/20261008-github/evidence/t2-series-diagnosis.md §t2g）。
    #[test]
    fn renderer_js_worker_ce_upgrade_survives_cross_gen_native_install() {
        let mut worker = RendererJsWorker::spawn(6143);
        worker.set_dom_snapshot("<html><body><p>p1</p></body></html>", "https://zero.test/p1");
        worker.reset_document_state();
        worker.set_dom_snapshot("<html><body><p>p2</p></body></html>", "https://zero.test/p2");
        assert_eq!(
            worker
                .execute_script_direct(
                    "(function(){try{class XFoo extends HTMLElement{constructor(){super();this.marker='ok';}}\
                     customElements.define('x-foo',XFoo);\
                     var el=document.createElement('x-foo');\
                     return String(el && el.marker === 'ok');}catch(e){return 'ERR: '+String(e&&(e.stack||e.message)||e).slice(0,200);}})()",
                )
                .unwrap(),
            "true",
            "跨代导航（reset→快照全量 native install）后 shim 必须后于 native 补装：CE 升级保 ctor 体 own property（红态：native 覆盖 shim 桥 → marker 落到被丢弃的构造产物）"
        );
        worker.shutdown();
    }

    // slice18（site-compat baidu 建议链 /sugrec）：`handle_selector_map` 是**文档域**状态——
    // handle/listener store 随导航销毁重建，陈旧 handle→selector 条目使宿主元素事件
    //（R2944 script load/error 按 selector 反查 handle）经 `__zw_handle_for_selector`
    // find 有概率命中上一文档的死 handle 键 → listener store 无监听 → 派发落空。
    // webview 侧同表在文档换代时显式清空（`publish_forward_handle_map(None)`），renderer
    // 侧补齐同语义。已知边界：清表为必要非充分——活体（矩阵/复刻页）元素事件对目标
    // onload 的派送仍有不达成分（快照/apply 代际 × shim 视图一致性，slice18 汇报为
    // 独立待修缺口），本钉只锁「文档换代不留陈旧条目」这一不变式。
    // https://html.spec.whatwg.org/multipage/browsers.html#navigate
    #[test]
    fn renderer_js_worker_reset_document_state_clears_handle_selector_map() {
        use zero_engine::apply_mutations_to_html_with_handles;
        let mut worker = RendererJsWorker::spawn(64);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__el = document.createElement('div');\
                 document.body.appendChild(globalThis.__el);",
            )
            .unwrap();
        let recorded = worker.mutations().lock().unwrap().clone();
        let (_html1, handle_map) =
            apply_mutations_to_html_with_handles("<html><body></body></html>", &recorded).unwrap();
        assert_eq!(handle_map.len(), 1, "一个 createElement handle 映射");
        worker.handle_selector_map().lock().unwrap().extend(handle_map);
        assert_eq!(
            worker.handle_selector_map().lock().unwrap().len(),
            1,
            "merge 后表含本文档条目"
        );
        worker.reset_document_state();
        assert_eq!(
            worker.handle_selector_map().lock().unwrap().len(),
            0,
            "文档换代须清空 handle→selector 表（陈旧条目使宿主派发命中死键）"
        );
        worker.shutdown();
    }

    /// T36/H3 回归钉（perf-mem-20261023）：忙臂跨越导航时，`reset_document_state` 的
    /// 同步 reply 等待须以 5ms 界放行，导航初始化不得被旧文档臂整段阻塞——修复前
    /// 250ms 界把 ~139ms 的热窗 busy 臂整段吞进导航派发（cnblogs 热窗 P0 中位 143.6ms、
    /// reset_ms 139.7ms 占 97%，12/12 launch 一致）。放行与落定解耦：滞留由
    /// deferred-settle 兜底（正确性另见 page_scripts
    /// `mutation_arm_does_not_apply_across_document_reset_window` 钉）。
    #[test]
    fn nav_path_reset_does_not_block_on_busy_worker_arm() {
        let mut worker = RendererJsWorker::spawn(64);
        worker.set_dom_snapshot(
            r#"<html><body><div id="m">old-doc</div></body></html>"#,
            "https://zero.test/list",
        );
        // 忙臂 800ms 占住 worker（50ms 有界放行，r2946 忙臂惯用法）：远超 5ms 界，
        // 回退到 250ms 界或任何长界同步等待都会在本钉的 100ms 断言上失败。
        let _ = worker.execute_script_direct_bounded(
            "const __t_t36 = Date.now(); while (Date.now() - __t_t36 < 800) {}",
            std::time::Duration::from_millis(50),
        );
        // 200ms 裕量确保臂确然在跑（与 page_scripts 忙臂钉同惯用法）。
        std::thread::sleep(std::time::Duration::from_millis(200));
        let t0 = std::time::Instant::now();
        worker.reset_document_state();
        let elapsed = t0.elapsed();
        assert!(
            elapsed < Duration::from_millis(100),
            "导航复位同步等待被旧文档忙臂阻塞: {elapsed:?}（界应为 5ms）"
        );
        // 放行 ≠ 落定：复位命令滞留优先队列等臂跑完，期间未落定。
        assert!(
            !worker.document_reset_settled(),
            "前置：忙臂下复位命令滞留，未落定（若已落定说明臂提前结束，时序假设失效）"
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !worker.document_reset_settled() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(worker.document_reset_settled(), "10s 内复位未落定（臂悬挂）");
        worker.shutdown();
    }

    /// T36 双审 DF2 返修钉（perf-mem-20261023）：忙臂带内（A ∈ (f+255ms, f+500ms]）
    /// 时快照确认窗须仍覆盖到位——5ms 复位放行取消了对忙臂的预烧，`set_dom_snapshot`
    /// 确认等待在复位滞留期扩至 500ms 恢复旧覆盖面。回归形态（窗口退回 250ms）下
    /// 确认在臂结束前超时放行，紧随的优先通道求值抢在滞留快照前被 worker 消费，
    /// 读到旧文档（即 fix#21 body-onload 反射被抢跑丢弃的机制）→ 本钉红。
    #[test]
    fn snapshot_confirm_window_survives_long_busy_arm() {
        let mut worker = RendererJsWorker::spawn(64);
        worker.set_dom_snapshot(
            r#"<html><body><div id="m">old-doc</div></body></html>"#,
            "https://zero.test/list",
        );
        assert_eq!(
            worker
                .execute_script_direct("document.getElementById('m').textContent")
                .unwrap(),
            "old-doc"
        );
        // 忙臂 450ms：sleep 100ms 后臂剩 ~345ms ∈ (255, 500] 带内——250ms 窗超时、
        // 500ms 窗确认到达（50ms 有界放行惯用法同上钉）。
        let _ = worker.execute_script_direct_bounded(
            "const __t_df2 = Date.now(); while (Date.now() - __t_df2 < 450) {}",
            std::time::Duration::from_millis(50),
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
        worker.reset_document_state();
        worker.set_dom_snapshot(
            r#"<html><body><div id="np">new-doc</div></body></html>"#,
            "https://zero.test/detail",
        );
        // 确认到达 ⇒ worker 空闲后已先消费快照（普通），本求值见新文档。确认超时
        // 放行 ⇒ 本求值（优先通道，同 fix#12 生命周期派发路径）在臂结束后先于滞留
        // 快照（普通队列）被消费 → 抢跑见旧文档。
        let seen = worker
            .execute_script_direct_priority("String(document.getElementById('np') != null)")
            .unwrap_or_default();
        assert_eq!(
            seen, "true",
            "快照确认窗未覆盖忙臂带内场景：求值抢跑读到旧文档（body-onload 反射将同机制丢失）"
        );
        worker.shutdown();
    }

    /// P1b S3 incr-d（镜像 browser tab_js_worker）：非阻塞 fetch 的 resolve 时机异步——
    /// 轮询 `globalThis.{key}` 直到非 undefined（或超时返当前值）。子线程抓取 → generous
    /// 超时下可靠（非 flaky）。
    fn wait_for_global(worker: &RendererJsWorker, key: &str, timeout_ms: u64) -> String {
        let start = std::time::Instant::now();
        let probe = format!("String(globalThis.{key})");
        loop {
            if let Ok(v) = worker.execute_script_direct(&probe)
                && v != "undefined"
            {
                return v;
            }
            if start.elapsed().as_millis() >= timeout_ms as u128 {
                return worker.execute_script_direct(&probe).unwrap_or_default();
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    // P1a Slice 2b：轮询直到 `globalThis.{key}` === want。observer tick 回调经 `_defer`
    // （queueMicrotask）在 execute 末尾 checkpoint drain；probe 本身触发 drain，故即便 drain
    // 跨 execute 也能在下一轮 probe 捕获。带超时兜底。
    fn wait_eq(worker: &RendererJsWorker, key: &str, want: &str, timeout_ms: u64) -> String {
        let start = std::time::Instant::now();
        let probe = format!("String(globalThis.{key})");
        loop {
            if let Ok(v) = worker.execute_script_direct(&probe)
                && v == want
            {
                return v;
            }
            if start.elapsed().as_millis() >= timeout_ms as u128 {
                return worker.execute_script_direct(&probe).unwrap_or_default();
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn renderer_js_worker_document_reset_drops_old_async_page_state() {
        let mut worker = RendererJsWorker::spawn(0);
        worker
            .execute_script_direct(
                "globalThis.__zw_pending.old_page_timer = function() {};\
                 globalThis.__zw_timer_trace = ['old'];\
                 globalThis.__zw_test_runner = { stale: true };\
                 globalThis.old_page_global = 42;\
                 let document_scoped_score = 1;",
            )
            .unwrap();

        worker.reset_document_state();

        assert_eq!(
            worker.execute_script_direct("typeof globalThis.__zw_pending").unwrap(),
            "object"
        );
        assert_eq!(
            worker
                .execute_script_direct("Object.keys(globalThis.__zw_pending).length")
                .unwrap(),
            "0"
        );
        assert_eq!(
            worker
                .execute_script_direct("typeof globalThis.__zw_timer_trace")
                .unwrap(),
            "undefined"
        );
        assert_eq!(
            worker
                .execute_script_direct("typeof globalThis.__zw_test_runner")
                .unwrap(),
            "undefined"
        );
        assert_eq!(
            worker
                .execute_script_direct("typeof globalThis.old_page_global")
                .unwrap(),
            "undefined"
        );
        assert_eq!(
            worker
                .execute_script_direct("let document_scoped_score = 1; document_scoped_score")
                .unwrap(),
            "1",
            "a refreshed document must be able to redeclare its top-level lexical bindings"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_async_resolver_delivers_cross_command() {
        // P1b S1（镜像 browser）：跨命令 marshal 验证。JS 建 pending Promise → 主线程经
        // async_resolver().resolve() 投递 ResolveAsyncCallback → worker FIFO 后于该命令的
        // 下一条 Execute 读到已 resolve 的 __result。
        let mut worker = RendererJsWorker::spawn(1);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        let init = worker.execute_script_direct(
            "new Promise(function(resolve){ globalThis.__zw_pending['r1'] = resolve; })
                 .then(function(v){ globalThis.__result = v; });",
        );
        assert!(init.is_ok(), "init script should succeed: {:?}", init.err());
        assert_eq!(
            worker.execute_script_direct("typeof globalThis.__result").unwrap(),
            "undefined"
        );
        let resolver = worker.async_resolver();
        resolver.resolve("r1", "delivered!");
        // FIFO：resolve 命令先于下一条 Execute 入队 → worker 先 resolve 后读。
        assert_eq!(
            worker.execute_script_direct("globalThis.__result").unwrap(),
            "delivered!"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_marks_resolved_async_callbacks_for_renderer_drain() {
        let mut worker = RendererJsWorker::spawn(2);
        assert!(!worker.take_pending_async_callbacks());

        worker.async_resolver().resolve("unknown-id", "value");
        // Resolve and direct execution share the normal FIFO. The reply proves resolve ran.
        worker.execute_script_direct("0").unwrap();

        assert!(
            worker.take_pending_async_callbacks(),
            "resolved callback should wake the renderer drain"
        );
        assert!(!worker.take_pending_async_callbacks(), "wake is consumed once");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_async_resolver_safe_for_unknown_id() {
        // 未知 id（无 pending resolver）经 shim 防御分支静默 no-op，不报错/不崩溃。
        let mut worker = RendererJsWorker::spawn(2);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker.async_resolver().resolve("nonexistent-id", "v");
        assert_eq!(worker.execute_script_direct("1 + 2").unwrap(), "3");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_async_resolver_usable_from_other_thread() {
        // AsyncResolver: Send（可 move 到子线程）+ Arc<Mutex> clone 跨线程工作
        // （仿真实 fetch host / 定时器跨线程完成）。
        let mut worker = RendererJsWorker::spawn(3);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "new Promise(function(r){ globalThis.__zw_pending['t1'] = r; })
                 .then(function(v){ globalThis.__result = v; });",
            )
            .unwrap();
        let resolver = worker.async_resolver();
        let handle = std::thread::spawn(move || {
            resolver.resolve("t1", "from-thread!");
        });
        handle.join().unwrap();
        assert_eq!(
            worker.execute_script_direct("globalThis.__result").unwrap(),
            "from-thread!"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_fetch_resolves_via_handler() {
        // P1b S3（镜像 browser）：fetch 经 __zw_fetch 回调 + handler 抓取 + resolver.resolve
        // 端到端。合成 handler 返 body:<url>；resolve Response 对象（r.text() 取 body）。
        let mut worker = RendererJsWorker::spawn(4);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker.set_fetch_handler(Arc::new(|req: &FetchRequest| {
            let mut response = FetchResponse::ok(format!("body:{}", req.url));
            response
                .headers
                .push(("Access-Control-Allow-Origin".to_string(), "*".to_string()));
            Ok(response)
        }));
        worker
            .execute_script_direct(
                // 绝对 URL——文档快照 URL 为 about:blank（cannot-be-a-base），相对 URL
                // 自 net-api M2-S3 起经 fetch 构造校验恒 reject（spec 一致），非本测管路。
                "fetch('https://wpt.test/hello').then(function(r){ return r.text(); })
                 .then(function(t){ globalThis.__result = t; });",
            )
            .unwrap();
        let r = wait_for_global(&worker, "__result", 1000);
        assert_eq!(r, "body:https://wpt.test/hello");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_fetch_without_handler_rejects_typeerror() {
        // 未注入 handler 时 __zw_fetch resolve 错误标记（`__zw_fetch_error:no-handler`），
        // shim settleFetch 按 fetch spec network error 转 reject(TypeError)——错误 wire 恒
        // 不 resolve status-0 伪 Response（c6dcbce0a http-cache M2 起的 spec 对齐；object-nav/
        // script-fetch 等内部标记消费方直读 wire 不受影响）。旧期望 resolve(ok=false) 是
        // c6dcbce0a 前行为，测试自此恒红。
        //   https://fetch.spec.whatwg.org/#fetching
        let mut worker = RendererJsWorker::spawn(5);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker
            .execute_script_direct(
                // 绝对 URL（about:blank 基不可解析相对 URL——同 resolves_via_handler 注记）。
                "fetch('https://wpt.test/x').then(function(r){ globalThis.__result = 'OK'; }, function(e){ globalThis.__result = (e instanceof TypeError) ? 'ERR' : 'OTHER:' + e; });",
            )
            .unwrap();
        let r = wait_for_global(&worker, "__result", 1000);
        assert_eq!(r, "ERR");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_fetch_response_object_shape_and_json() {
        // P1b S3 incr-c（镜像 browser）：Response 对象 spec-compliance（ok/status/text()/json()）。
        let mut worker = RendererJsWorker::spawn(7);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker.set_fetch_handler(Arc::new(|_req: &FetchRequest| {
            let mut response = FetchResponse::ok("{\"key\":\"value\",\"n\":42}".to_string());
            response
                .headers
                .push(("Access-Control-Allow-Origin".to_string(), "*".to_string()));
            Ok(response)
        }));
        worker
            .execute_script_direct(
                // 绝对 URL（about:blank 基不可解析相对 URL——同 resolves_via_handler 注记）。
                "fetch('https://wpt.test/j').then(function(r){
                   globalThis.__shape = r.ok + ':' + r.status;
                   return r.json();
                 }).then(function(o){ globalThis.__result = o.key + '/' + o.n; });",
            )
            .unwrap();
        assert_eq!(wait_for_global(&worker, "__shape", 1000), "true:200");
        assert_eq!(wait_for_global(&worker, "__result", 1000), "value/42");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_default_fetch_handler_real_http() {
        // P1b S3（镜像 browser）：生产 default_fetch_handler 经 net pool 真实 HTTP GET。
        // 本地 HTTP server（127.0.0.1）服务固定 body——不依赖外部网络。非阻塞：子线程 recv
        // （不冻结 JS worker）。全仓并发构建/字体加载会挤占 runtime，使用 15s 墙钟预算。
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local server");
        let port = listener.local_addr().expect("local addr").port();
        let server = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf); // 丢弃请求行
                let body = "hello-from-renderer";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        let mut worker = RendererJsWorker::spawn(6);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker.set_fetch_handler(default_fetch_handler(worker.page_fetch_inflight_registry()));
        let url = format!("http://127.0.0.1:{port}/data");
        worker
            .execute_script_direct(&format!(
                "fetch({:?}).then(function(r){{ return r.text(); }})
                 .then(function(t){{ globalThis.__result = t; }});",
                url
            ))
            .unwrap();
        let r = wait_for_global(&worker, "__result", 15_000);
        assert_eq!(r, "hello-from-renderer");
        worker.shutdown();
        let _ = server.join();
    }

    #[test]
    fn renderer_js_worker_settimeout_fires_after_real_delay() {
        // P1b S5（镜像 browser）：setTimeout 真实延迟。host __zw_setTimeout → 子线程 sleep
        // 后 resolve → __zwResolveCallback 调用回调。
        let mut worker = RendererJsWorker::spawn(8);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker
            .execute_script_direct("setTimeout(function(){ globalThis.__fired = 'yes'; }, 50);")
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("typeof globalThis.__fired").unwrap(),
            "undefined"
        );
        let r = wait_for_global(&worker, "__fired", 1000);
        assert_eq!(r, "yes");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_cleartimeout_cancels_callback() {
        // P1b S5（镜像 browser）：clearTimeout 删 pending → 回调永不触发。
        let mut worker = RendererJsWorker::spawn(9);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "var h = setTimeout(function(){ globalThis.__fired = 'yes'; }, 30);
                 clearTimeout(h);",
            )
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert_eq!(
            worker.execute_script_direct("typeof globalThis.__fired").unwrap(),
            "undefined"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_setinterval_repeats_then_clear() {
        // P1b S5（镜像 browser）：setInterval re-arm 重复触发；clearInterval 断链。
        let mut worker = RendererJsWorker::spawn(10);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__n = 0;
                 globalThis.__iv = setInterval(function(){ globalThis.__n++; }, 20);",
            )
            .unwrap();
        // 轮询等待 setInterval 至少触发 2 次（R2149：原固定 sleep 120ms 在 `make test` 全
        // workspace 并行负载下偶发 worker 线程饿死 → n1<2 false-fail；改条件式轮询
        // robust-to-starvation，1000ms 充分覆盖调度延迟）。镜像 browser 侧同名测试。
        let mut n1: u32 = 0;
        let poll_start = std::time::Instant::now();
        while n1 < 2 && poll_start.elapsed().as_millis() < 1000 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            n1 = worker
                .execute_script_direct("String(globalThis.__n)")
                .unwrap()
                .parse::<u32>()
                .unwrap_or(0);
        }
        assert!(n1 >= 2, "setInterval should repeat at least twice, got {n1}");
        worker.execute_script_direct("clearInterval(globalThis.__iv);").unwrap();
        // R3092：clearInterval 生效验证（robust-to-starvation）。原固定 120ms sleep + assert_eq!(n2,n1)
        // 在 make test 并行负载下撞上 clearInterval 前已调度的尾 tick（re-arm 模型：尾 setTimeout 回调
        // 已入队）→ n2=n1+1 false-fail。改轮询确认 n 收敛（3 次连续不变 = clearInterval 生效，容忍尾 tick）。
        let mut last = n1;
        let mut stable = 0u32;
        let conv = std::time::Instant::now();
        while conv.elapsed().as_millis() < 500 && stable < 3 {
            std::thread::sleep(std::time::Duration::from_millis(30));
            let n_now = worker
                .execute_script_direct("String(globalThis.__n)")
                .unwrap()
                .parse::<u32>()
                .unwrap_or(last);
            if n_now == last {
                stable += 1;
            } else {
                last = n_now;
                stable = 0;
            }
        }
        assert!(
            stable >= 3,
            "clearInterval 后 n 应收敛稳定（n1={n1}, last={last}, stable={stable}）"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_mutation_observer_childlist() {
        // P1b S2 incr1（镜像 browser）：MutationObserver handle-based，JS 创建子树。
        let mut worker = RendererJsWorker::spawn(11);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__seen = null;
                 var obs = new MutationObserver(function(records){
                   globalThis.__seen = records[0].type + ':' + records[0].addedNodes.length;
                 });
                 var root = document.createElement('div');
                 obs.observe(root, { childList: true });
                 root.appendChild(document.createElement('span'));",
            )
            .unwrap();
        let r = wait_for_global(&worker, "__seen", 1000);
        assert_eq!(r, "childList:1");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_mutation_observer_attributes() {
        // P1b S2 incr1（镜像 browser）：attributes 观测。
        let mut worker = RendererJsWorker::spawn(12);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__seen = null;
                 var obs = new MutationObserver(function(records){
                   globalThis.__seen = records[0].type + ':' + records[0].attributeName;
                 });
                 var el = document.createElement('div');
                 obs.observe(el, { attributes: true });
                 el.setAttribute('data-x', '1');",
            )
            .unwrap();
        let r = wait_for_global(&worker, "__seen", 1000);
        assert_eq!(r, "attributes:data-x");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_mutation_observer_disconnect() {
        // P1b S2 incr1（镜像 browser）：disconnect 后不再派发。
        let mut worker = RendererJsWorker::spawn(13);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__seen = null;
                 var obs = new MutationObserver(function(records){ globalThis.__seen = 'fired'; });
                 var el = document.createElement('div');
                 obs.observe(el, { attributes: true });
                 obs.disconnect();
                 el.setAttribute('data-x', '1');",
            )
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__seen)").unwrap(),
            "null"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_mutation_observer_existing_dom_attributes() {
        // P1b S2 incr2（镜像 browser）：观测现有 DOM attributes（selector 身份）。
        let mut worker = RendererJsWorker::spawn(14);
        worker.set_dom_snapshot("<html><body><div id='t'></div></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__seen = null;
                 var obs = new MutationObserver(function(records){
                   globalThis.__seen = records[0].type + ':' + records[0].attributeName;
                 });
                 var el = document.querySelector('#t');
                 obs.observe(el, { attributes: true });
                 el.setAttribute('data-x', '1');",
            )
            .unwrap();
        let r = wait_for_global(&worker, "__seen", 1000);
        assert_eq!(r, "attributes:data-x");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_mutation_observer_existing_dom_childlist() {
        // P1b S2 incr2（镜像 browser）：观测现有 DOM childList。
        let mut worker = RendererJsWorker::spawn(15);
        worker.set_dom_snapshot("<html><body><ul id='list'></ul></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__seen = null;
                 var obs = new MutationObserver(function(records){
                   globalThis.__seen = records[0].type + ':' + records[0].addedNodes.length;
                 });
                 var list = document.querySelector('#list');
                 obs.observe(list, { childList: true });
                 list.appendChild(document.createElement('li'));",
            )
            .unwrap();
        let r = wait_for_global(&worker, "__seen", 1000);
        assert_eq!(r, "childList:1");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_element_identity_stable_proxy() {
        // P1b S2 incr3（镜像 browser）：=== node identity——Proxy 缓存。
        let mut worker = RendererJsWorker::spawn(16);
        worker.set_dom_snapshot("<html><body><div id='t'></div></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "var a = document.querySelector('#t');
                 var b = document.querySelector('#t');
                 globalThis.__same = (a === b);
                 var c1 = document.createElement('div');
                 var c2 = document.createElement('div');
                 globalThis.__diff = (c1 !== c2);",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__same)").unwrap(),
            "true"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__diff)").unwrap(),
            "true"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_element_from_point_r2924() {
        // R2924 elementFromPoint：`document.elementFromPoint(x, y)` → 视口 (x,y) 命中的最深元素。
        // 注入合成 HitTestCache（root div + 子 p#inner），shim 经 `__zw_elementFromPoint` 求命中选择器
        // → `_wrapSelector` → `.tagName`（`_realTag` 经 `__zw_get_tag` 查 dom_html 真实 tag）。
        use std::sync::Arc;
        use zero_engine::{
            HitTestCache, HitTestCacheSnapshot, HitTestLayoutSnapshot, HitTestNodeSnapshot, node_id_from_u64,
        };
        let mut worker = RendererJsWorker::spawn(31);
        // dom_html 须含 #inner（`_realTag("#inner")` 经 `__zw_get_tag` 查它返 "p" → tagName "P"）。
        let html = "<html><body><div><p id='inner'>x</p></div></body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        // 合成 HitTestCache：root div(0,0,800,600) + 子 p#inner(10,20,100,50)（坐标相对父内容区）。
        let id0 = node_id_from_u64(0); // Document 节点（非元素，落空时 hit_test_element 返 None）
        let id1 = node_id_from_u64(1); // div
        let id2 = node_id_from_u64(2); // p#inner
        let cache = HitTestCache::from_snapshot(HitTestCacheSnapshot {
            doc_root: id0,
            layout_root: HitTestLayoutSnapshot {
                node_id: Some(id1),
                x: 0.0,
                y: 0.0,
                width: 800.0,
                height: 600.0,
                reported: None,
                children: vec![HitTestLayoutSnapshot {
                    node_id: Some(id2),
                    x: 10.0,
                    y: 20.0,
                    width: 100.0,
                    height: 50.0,
                    reported: None,
                    children: vec![],
                }],
            },
            nodes: vec![
                (
                    id1,
                    HitTestNodeSnapshot {
                        tag_name: "div".into(),
                        id: None,
                        class_name: None,
                        selector: "div".into(),
                        href: None,
                        src: None,
                        link_text: None,
                        draggable: false,
                        drag_barrier: false,
                    },
                ),
                (
                    id2,
                    HitTestNodeSnapshot {
                        tag_name: "p".into(),
                        id: Some("inner".into()),
                        class_name: None,
                        selector: "#inner".into(),
                        href: None,
                        src: None,
                        link_text: None,
                        draggable: false,
                        drag_barrier: false,
                    },
                ),
            ],
            parents: vec![(id2, id1)],
            hidden_nodes: Vec::new(),
            pe_none_nodes: Vec::new(),
            selection_regions: Vec::new(),
        });
        *worker.element_from_point_cache().lock().unwrap() = Some(Arc::new(cache));
        worker
            .execute_script_direct(
                "var hit = document.elementFromPoint(50, 40);\
                 globalThis.__t1 = hit ? hit.tagName : 'null';\
                 var root = document.elementFromPoint(5, 5);\
                 globalThis.__t2 = root ? root.tagName : 'null';\
                 var miss = document.elementFromPoint(900, 900);\
                 globalThis.__t3 = miss ? miss.tagName : 'null';",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__t1)").unwrap(),
            "P",
            "(50,40) 命中最深子元素 p#inner"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__t2)").unwrap(),
            "DIV",
            "(5,5) 仅落在 root div 内（子外）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__t3)").unwrap(),
            "null",
            "(900,900) 落在所有元素外 → null（spec）"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_elements_from_point_r2925() {
        // R2925 elementsFromPoint（镜像 browser）：`document.elementsFromPoint(x, y)` → 视口 (x,y)
        // 处全部元素（绘制序，最前在前）。注入合成 HitTestCache（root div + 子 p#inner），断言命中栈。
        use std::sync::Arc;
        use zero_engine::{
            HitTestCache, HitTestCacheSnapshot, HitTestLayoutSnapshot, HitTestNodeSnapshot, node_id_from_u64,
        };
        let mut worker = RendererJsWorker::spawn(32);
        let html = "<html><body><div><p id='inner'>x</p></div></body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        // 合成 HitTestCache：root div(0,0,800,600) + 子 p#inner(10,20,100,50)（坐标相对父内容区）。
        let id0 = node_id_from_u64(0);
        let id1 = node_id_from_u64(1);
        let id2 = node_id_from_u64(2);
        let cache = HitTestCache::from_snapshot(HitTestCacheSnapshot {
            doc_root: id0,
            layout_root: HitTestLayoutSnapshot {
                node_id: Some(id1),
                x: 0.0,
                y: 0.0,
                width: 800.0,
                height: 600.0,
                reported: None,
                children: vec![HitTestLayoutSnapshot {
                    node_id: Some(id2),
                    x: 10.0,
                    y: 20.0,
                    width: 100.0,
                    height: 50.0,
                    reported: None,
                    children: vec![],
                }],
            },
            nodes: vec![
                (
                    id1,
                    HitTestNodeSnapshot {
                        tag_name: "div".into(),
                        id: None,
                        class_name: None,
                        selector: "div".into(),
                        href: None,
                        src: None,
                        link_text: None,
                        draggable: false,
                        drag_barrier: false,
                    },
                ),
                (
                    id2,
                    HitTestNodeSnapshot {
                        tag_name: "p".into(),
                        id: Some("inner".into()),
                        class_name: None,
                        selector: "#inner".into(),
                        href: None,
                        src: None,
                        link_text: None,
                        draggable: false,
                        drag_barrier: false,
                    },
                ),
            ],
            parents: vec![(id2, id1)],
            hidden_nodes: Vec::new(),
            pe_none_nodes: Vec::new(),
            selection_regions: Vec::new(),
        });
        *worker.element_from_point_cache().lock().unwrap() = Some(Arc::new(cache));
        worker
            .execute_script_direct(
                "var list = document.elementsFromPoint(50, 40);\
                 globalThis.__n1 = list.length;\
                 globalThis.__f1 = list.length ? list[0].tagName : 'null';\
                 globalThis.__s1 = list.length > 1 ? list[1].tagName : 'null';\
                 globalThis.__n2 = document.elementsFromPoint(5, 5).length;\
                 globalThis.__n3 = document.elementsFromPoint(900, 900).length;",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__n1)").unwrap(),
            "2",
            "(50,40) 命中栈 = 2 元素（p#inner + root div）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__f1)").unwrap(),
            "P",
            "首元素 = p#inner（最前/最深）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__s1)").unwrap(),
            "DIV",
            "次元素 = root div（最后/最浅）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__n2)").unwrap(),
            "1",
            "(5,5) 仅 root div → 1 元素"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__n3)").unwrap(),
            "0",
            "(900,900) 落空 → 空数组"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_attach_shadow_r2926() {
        // R2926 attachShadow / shadowRoot（Tier 2 Web Components 地基，镜像 browser）：
        // `element.attachShadow({mode})` 返 ShadowRoot（nodeType 11 / nodeName '#shadow-root' /
        // mode / host）；shadowRoot getter（open 返 root / closed 返 null）；已挂载→抛 NotSupportedError；
        // 非法 mode→抛 TypeError。shadow root 复用 DocumentFragment handle（不渲染，fidelity defer）。
        let mut worker = RendererJsWorker::spawn(33);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "var host = document.createElement('div');\
                 var sr = host.attachShadow({ mode: 'open' });\
                 globalThis.__nt = sr.nodeType;\
                 globalThis.__nn = sr.nodeName;\
                 globalThis.__mode = sr.mode;\
                 globalThis.__host = (sr.host === host);\
                 globalThis.__sr = (host.shadowRoot === sr);\
                 var host2 = document.createElement('div');\
                 host2.attachShadow({ mode: 'closed' });\
                 globalThis.__closed = (host2.shadowRoot === null);\
                 var host3 = document.createElement('div');\
                 host3.attachShadow({ mode: 'open' });\
                 var threw = false;\
                 try { host3.attachShadow({ mode: 'open' }); } catch (e) { threw = true; }\
                 globalThis.__threw = threw;\
                 var host4 = document.createElement('div');\
                 var threwMode = false;\
                 try { host4.attachShadow({ mode: 'bad' }); } catch (e) { threwMode = true; }\
                 globalThis.__threwMode = threwMode;",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__nt)").unwrap(),
            "11",
            "ShadowRoot nodeType = 11"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__nn)").unwrap(),
            "#shadow-root",
            "ShadowRoot nodeName = '#shadow-root'"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__mode)").unwrap(),
            "open",
            "ShadowRoot.mode 反映 init.mode"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__host)").unwrap(),
            "true",
            "shadowRoot.host === 宿主元素（同一 proxy）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__sr)").unwrap(),
            "true",
            "element.shadowRoot（open）=== attachShadow 返回的 root"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__closed)").unwrap(),
            "true",
            "closed mode → element.shadowRoot === null（spec）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__threw)").unwrap(),
            "true",
            "已挂 shadow 的 host 再次 attachShadow → 抛异常（spec NotSupportedError）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__threwMode)").unwrap(),
            "true",
            "非法 mode → 抛异常（spec TypeError）"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_handle_children_registry_r2927() {
        // R2927 handle-children registry：容器 handle（shadow root / fragment）经 appendChild 记录子节点
        // → childNodes/firstChild/firstElementChild/childElementCount 可观察（旧实现 handle-only 恒返 []）。
        // shadow 构建模式（imperative custom element）自测解锁。removeChild 同步更新；fragment flatten
        // 进非容器父后清空（spec）。
        let mut worker = RendererJsWorker::spawn(34);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "var host = document.createElement('div');\
                 var sr = host.attachShadow({ mode: 'open' });\
                 var span1 = document.createElement('span');\
                 sr.appendChild(span1);\
                 globalThis.__cn1 = sr.childNodes.length;\
                 globalThis.__ff1 = (sr.firstChild === span1);\
                 globalThis.__fe1 = (sr.firstElementChild === span1);\
                 globalThis.__ec1 = sr.childElementCount;\
                 var tn = document.createTextNode('hi');\
                 sr.appendChild(tn);\
                 globalThis.__cn2 = sr.childNodes.length;\
                 globalThis.__ec2 = sr.childElementCount;\
                 sr.removeChild(span1);\
                 globalThis.__cn3 = sr.childNodes.length;\
                 var frag = document.createDocumentFragment();\
                 frag.appendChild(document.createElement('b'));\
                 globalThis.__fc = frag.childNodes.length;\
                 document.body.appendChild(frag);\
                 globalThis.__fc2 = frag.childNodes.length;",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__cn1)").unwrap(),
            "1",
            "appendChild 1 子 → childNodes 1"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__ff1)").unwrap(),
            "true",
            "firstChild === span1"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__fe1)").unwrap(),
            "true",
            "firstElementChild === span1"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__ec1)").unwrap(),
            "1",
            "childElementCount 1"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__cn2)").unwrap(),
            "2",
            "append textNode → childNodes 2"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__ec2)").unwrap(),
            "1",
            "childElementCount 仍 1（text 过滤）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__cn3)").unwrap(),
            "1",
            "removeChild span1 → childNodes 1（剩 textNode）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__fc)").unwrap(),
            "1",
            "fragment appendChild → fragment.childNodes 1"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__fc2)").unwrap(),
            "0",
            "fragment flatten 进 body 后清空 → childNodes 0（spec）"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_handle_subtree_query_selector_r2928() {
        // R2928 handle 子树 querySelector/querySelectorAll——JS 端 registry 树搜索 + 客户端选择器匹配。
        // handle 元素（shadow root / createElement）无 sel，host `__zw_query_*_sub` 不可用 → registry DFS
        // + compound（tag/id/class/attr）/ 后代组合器 / 逗号列表 匹配。覆盖 Lit `sr.querySelector('#x')`
        // shadow 构建模式自测。querySelector 不穿透 shadow 边界（host.querySelector 查 light-DOM 子树）。
        let mut worker = RendererJsWorker::spawn(35);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "var host = document.createElement('div');\
                 var sr = host.attachShadow({ mode: 'open' });\
                 var wrap = document.createElement('div'); wrap.id = 'wrap'; wrap.className = 'outer';\
                 var btn = document.createElement('button'); btn.id = 'go';\
                 btn.className = 'btn primary'; btn.setAttribute('type', 'submit');\
                 var span = document.createElement('span'); span.className = 'label';\
                 wrap.appendChild(btn); wrap.appendChild(span); sr.appendChild(wrap);\
                 globalThis.__byTag = (sr.querySelector('button') === btn);\
                 globalThis.__byId = (sr.querySelector('#go') === btn);\
                 globalThis.__byClass = (sr.querySelector('.btn') === btn);\
                 globalThis.__compound = (sr.querySelector('button.btn') === btn);\
                 globalThis.__compound2 = (sr.querySelector('button.primary#go') === btn);\
                 globalThis.__desc = (sr.querySelector('div button') === btn);\
                 globalThis.__desc2 = (sr.querySelector('div span') === span);\
                 globalThis.__descClass = (sr.querySelector('div .primary') === btn);\
                 globalThis.__attr = (sr.querySelector('[type=submit]') === btn);\
                 globalThis.__comma = (sr.querySelector('button, span') === btn);\
                 globalThis.__allBtnSpan = sr.querySelectorAll('button, span').length;\
                 globalThis.__allClass = sr.querySelectorAll('.btn, .label').length;\
                 globalThis.__wildcard = (sr.querySelector('*') === wrap);\
                 globalThis.__nomatch = (sr.querySelector('input') === null);\
                 globalThis.__nomatchAll = sr.querySelectorAll('input').length;\
                 globalThis.__boundary = (host.querySelector('button') === null);\
                 var sec = document.createElement('section');\
                 var p = document.createElement('p'); p.id = 'p1';\
                 sec.appendChild(p);\
                 globalThis.__elQs = (sec.querySelector('#p1') === p);\
                 globalThis.__elQsTag = (sec.querySelector('p') === p);",
            )
            .unwrap();
        let cases = [
            ("__byTag", "true", "shadow querySelector('button') === btn（tag）"),
            ("__byId", "true", "shadow querySelector('#go') === btn（id）"),
            ("__byClass", "true", "shadow querySelector('.btn') === btn（class）"),
            ("__compound", "true", "shadow querySelector('button.btn')（复合）"),
            (
                "__compound2",
                "true",
                "shadow querySelector('button.primary#go')（多 class + id）",
            ),
            ("__desc", "true", "shadow querySelector('div button')（后代）"),
            ("__desc2", "true", "shadow querySelector('div span')（后代，另支）"),
            (
                "__descClass",
                "true",
                "shadow querySelector('div .primary')（后代 + class）",
            ),
            ("__attr", "true", "shadow querySelector('[type=submit]')（属性 =）"),
            (
                "__comma",
                "true",
                "shadow querySelector('button, span')（逗号列表，文档序首匹配）",
            ),
            (
                "__allBtnSpan",
                "2",
                "shadow querySelectorAll('button, span').length === 2",
            ),
            (
                "__allClass",
                "2",
                "shadow querySelectorAll('.btn, .label').length === 2",
            ),
            (
                "__wildcard",
                "true",
                "shadow querySelector('*') === wrap（通配，DFS 首元素）",
            ),
            ("__nomatch", "true", "shadow querySelector('input') === null（无匹配）"),
            (
                "__nomatchAll",
                "0",
                "shadow querySelectorAll('input').length === 0（无匹配）",
            ),
            (
                "__boundary",
                "true",
                "host.querySelector('button') === null（不穿透 shadow 边界）",
            ),
            (
                "__elQs",
                "true",
                "created element querySelector('#p1') === p（非容器 handle）",
            ),
            ("__elQsTag", "true", "created element querySelector('p') === p（tag）"),
        ];
        for (key, expect, msg) in cases {
            assert_eq!(
                worker
                    .execute_script_direct(&format!("String(globalThis.{key})"))
                    .unwrap(),
                expect,
                "{msg}"
            );
        }
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_range_mutation_ops_r2929() {
        // R2929 Range 变更操作：deleteContents/extractContents/insertNode/真实 cloneContents（既有 _makeRange
        // 这几项原为 defer / 仅文本）。经既有 mutation-emitting proxy（child.remove() → __zw_remove、
        // insertBefore/appendChild、cloneNode deep）真实变更，emit DomMutation。精确覆盖 start==end 元素容器的
        // offset 区间（selectNode/selectNodeContents 后），sel/handle 子均支持。
        // 验证：① fragment 内容（in-script 同步）；② apply_mutations_to_html → re-snapshot → 结构反映变更。
        use zero_engine::apply_mutations_to_html;
        let mut worker = RendererJsWorker::spawn(36);
        let html = "<html><body>\
                    <div id='cc'><span>A</span><span>B</span><span>C</span></div>\
                    <div id='ec'><span>A</span><span>B</span><span>C</span></div>\
                    <div id='dc'><span>A</span><span>B</span><span>C</span></div>\
                    <div id='ic'><p>0</p></div>\
                    </body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        worker
            .execute_script_direct(
                "var r1 = document.createRange(); r1.selectNodeContents(document.getElementById('cc'));\
                 var cc = r1.cloneContents();\
                 globalThis.__ccN = cc.childNodes.length;\
                 globalThis.__ccT = cc.childNodes[0].tagName;\
                 var r2 = document.createRange(); r2.selectNodeContents(document.getElementById('ec'));\
                 var ec = r2.extractContents();\
                 globalThis.__ecN = ec.childNodes.length;\
                 globalThis.__ecT = ec.childNodes[1].tagName;\
                 var r3 = document.createRange(); r3.selectNodeContents(document.getElementById('dc'));\
                 r3.deleteContents();\
                 var r4 = document.createRange(); r4.selectNodeContents(document.getElementById('ic'));\
                 r4.collapse(true);\
                 var ins = document.createElement('b');\
                 globalThis.__insRet = (r4.insertNode(ins) === ins);",
            )
            .unwrap();
        // ① fragment 内容（同步）
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__ccN)").unwrap(),
            "3",
            "cloneContents fragment 3 子"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__ccT)").unwrap(),
            "SPAN",
            "cloneContents [0].tagName SPAN（真实克隆非文本）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__ecN)").unwrap(),
            "3",
            "extractContents fragment 3 子"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__ecT)").unwrap(),
            "SPAN",
            "extractContents [1].tagName SPAN"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__insRet)").unwrap(),
            "true",
            "insertNode 返回插入的节点（spec）"
        );
        // ② apply mutations → re-snapshot → 结构反映变更（用 .children.length 测元素子数；`> *` 选择器
        // 在 host querySelectorAll 路径不稳定，避免）
        let recorded = worker.mutations().lock().unwrap().clone();
        let html1 = apply_mutations_to_html(html, &recorded).expect("apply range mutations");
        worker.set_dom_snapshot(&html1, "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__dcN = document.getElementById('dc').children.length;\
                 globalThis.__ecSrc = document.getElementById('ec').children.length;\
                 globalThis.__ccSrc = document.getElementById('cc').children.length;\
                 globalThis.__icN = document.getElementById('ic').children.length;\
                 globalThis.__icFirst = document.getElementById('ic').children[0].tagName;",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__dcN)").unwrap(),
            "0",
            "deleteContents 后 #dc 0 子"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__ecSrc)").unwrap(),
            "0",
            "extractContents 后 #ec 0 子（内容移走）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__ccSrc)").unwrap(),
            "3",
            "cloneContents 不改源 → #cc 仍 3 子"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__icN)").unwrap(),
            "2",
            "insertNode 后 #ic 2 子（b 插在 p 前）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__icFirst)").unwrap(),
            "B",
            "insertNode 插在首位 → #ic 首子为 B"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_range_surround_contents_r2930() {
        // R2930 Range surroundContents：selectNodeContents 包整元素内容（覆盖块延伸到容器末尾）→ clone 内容进
        // newParent + 逆序删原件 + appendChild newParent。headline 用法（rich-text wrap）。验证 apply 后结构：
        // 容器仅含 newParent（1 子），newParent 含克隆内容。
        use zero_engine::apply_mutations_to_html;
        let mut worker = RendererJsWorker::spawn(37);
        let html = "<html><body><div id='sc'><span>A</span><span>B</span></div></body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        worker
            .execute_script_direct(
                "var r = document.createRange();\
                 r.selectNodeContents(document.getElementById('sc'));\
                 var wrap = document.createElement('div'); wrap.id = 'w';\
                 globalThis.__ret = r.surroundContents(wrap);",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__ret)").unwrap(),
            "undefined",
            "surroundContents 返回 undefined（spec）"
        );
        let recorded = worker.mutations().lock().unwrap().clone();
        let html1 = apply_mutations_to_html(html, &recorded).expect("apply surround mutations");
        worker.set_dom_snapshot(&html1, "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__scN = document.getElementById('sc').children.length;\
                 globalThis.__scChildTag = document.getElementById('sc').children[0].tagName;\
                 globalThis.__scChildId = document.getElementById('sc').children[0].id;\
                 globalThis.__wN = document.getElementById('w').children.length;\
                 globalThis.__wFirst = document.getElementById('w').children[0].tagName;",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__scN)").unwrap(),
            "1",
            "surroundContents 后 #sc 仅 1 子（wrap）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__scChildTag)").unwrap(),
            "DIV",
            "#sc 唯一子为 wrap（DIV）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__scChildId)").unwrap(),
            "w",
            "#sc 子 id=w"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__wN)").unwrap(),
            "2",
            "wrap 含 2 个克隆子（原 span A/B）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__wFirst)").unwrap(),
            "SPAN",
            "wrap 首子为 SPAN"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_page_lifecycle_r2931() {
        // R2931 页面生命周期/分析簇：navigator.sendBeacon（卸载 beacon，fire-and-forget
        // accept-and-return-true；page-state-compat M2 spec 化——缺参 TypeError，URL 校验面
        // 须绝对 http(s) 地址因 snapshot 页锚为 about:blank）+
        // PageTransitionEvent 构造器 + pageshow 首次注册 _defer 派发（window + document 路径）。
        // PageTransitionEvent 是 modern non-createable interface，须通过构造器创建。
        let mut worker = RendererJsWorker::spawn(38);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__beacon1 = navigator.sendBeacon('https://example.com/analytics', { x: 1 });\
                 try { navigator.sendBeacon(); globalThis.__beacon2 = 'no-throw'; } catch (e) { globalThis.__beacon2 = String(e instanceof TypeError); }\
                 globalThis.__pt1 = new PageTransitionEvent('pageshow', { persisted: true }).persisted;\
                 globalThis.__pt2 = new PageTransitionEvent('pageshow').persisted;\
                 globalThis.__ev = (new PageTransitionEvent('').constructor === globalThis.PageTransitionEvent);\
                 globalThis.__ps = 'no'; globalThis.__ps2 = 'no';\
                 window.addEventListener('pageshow', function (e) {\
                   globalThis.__ps = e.type + ':' + String(e.persisted);\
                 });\
                 document.addEventListener('pageshow', function (e) {\
                   globalThis.__ps2 = e.type;\
                 });",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__beacon1)").unwrap(),
            "true",
            "sendBeacon(url, data) → true（accept）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__beacon2)").unwrap(),
            "true",
            "sendBeacon() 缺 url → TypeError（spec 化：WebIDL 必选参）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__pt1)").unwrap(),
            "true",
            "PageTransitionEvent persisted:true → persisted true"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__pt2)").unwrap(),
            "false",
            "PageTransitionEvent 默认 persisted false"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__ev)").unwrap(),
            "true",
            "new PageTransitionEvent() 构造器匹配"
        );
        // pageshow 经首次注册 _defer 派发（execute 末 drain）；window + document 两路径 listener 均收。
        let ps = wait_eq(&worker, "__ps", "pageshow:false", 2000);
        assert_eq!(
            ps, "pageshow:false",
            "window pageshow listener 触发（type + persisted:false）"
        );
        let ps2 = wait_eq(&worker, "__ps2", "pageshow", 2000);
        assert_eq!(ps2, "pageshow", "document pageshow listener 亦触发（同一次 dispatch）");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_window_on_handlers_r2932() {
        // R2932 window IDL on-event handler：on* setter 经 _globalAddEventListener 注册为 listener（移除旧），
        // getter 返存储 fn；=null 移除。window.dispatchEvent 合成派发可触 handler。onpageshow 触发 R2931 派发。
        let mut worker = RendererJsWorker::spawn(39);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__c1 = 0; globalThis.__c2 = 0; globalThis.__id = 'no';\
                 globalThis.__null = 'no'; globalThis.__ps = 'no';\
                 function h1() { globalThis.__c1++; }\
                 function h2() { globalThis.__c2++; }\
                 window.onload = h1;\
                 globalThis.__id = (window.onload === h1);\
                 window.dispatchEvent(new Event('load'));\
                 window.onload = h2;\
                 window.dispatchEvent(new Event('load'));\
                 window.onload = null;\
                 globalThis.__null = (window.onload === null);\
                 window.dispatchEvent(new Event('load'));\
                 window.onpageshow = function (e) {\
                   globalThis.__ps = e.type + ':' + String(e.persisted);\
                 };",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__id)").unwrap(),
            "true",
            "window.onload = h1 → getter 返同一 fn（identity）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__c1)").unwrap(),
            "1",
            "dispatch load → h1 触发一次"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__c2)").unwrap(),
            "1",
            "重赋 onload=h2 → h2 触发一次（h1 已移除不再触发，c1 仍 1）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__null)").unwrap(),
            "true",
            "window.onload = null → getter 返 null（移除）"
        );
        // onpageshow 经 setter→_globalAddEventListener 触发 R2931 首次注册 _defer 派发。
        let ps = wait_eq(&worker, "__ps", "pageshow:false", 2000);
        assert_eq!(ps, "pageshow:false", "onpageshow setter 触发 pageshow 派发");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_element_on_handlers_r2933() {
        // R2933 element 级 IDL on-event handler：onclick/oninput setter 路由到 per-element listener store
        //（先于 set trap 末尾属性 fallthrough，否则 fn 被当字符串属性写）；getter 返存储 fn；=null 移除；
        // dispatchEvent 触发。parsed 元素（sel-based）+ created 元素（handle-based）均覆盖。
        let mut worker = RendererJsWorker::spawn(40);
        worker.set_dom_snapshot("<html><body><div id='d'></div></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "var d = document.getElementById('d');\
                 globalThis.__dc = 0; globalThis.__did = 'no'; globalThis.__dnull = 'no';\
                 function dh(e) { if (e && e.type === 'click') globalThis.__dc++; }\
                 d.onclick = dh;\
                 globalThis.__did = (d.onclick === dh);\
                 d.dispatchEvent(new Event('click'));\
                 d.onclick = null;\
                 globalThis.__dnull = (d.onclick === null);\
                 d.dispatchEvent(new Event('click'));\
                 var btn = document.createElement('button');\
                 globalThis.__bc = 0;\
                 function bh() { globalThis.__bc++; }\
                 btn.oninput = bh;\
                 globalThis.__bid = (btn.oninput === bh);\
                 btn.dispatchEvent(new Event('input'));",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__did)").unwrap(),
            "true",
            "parsed 元素 d.onclick = dh → getter 返同一 fn（identity）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__dc)").unwrap(),
            "1",
            "dispatchEvent click → onclick 触发一次（=null 后不再触发）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__dnull)").unwrap(),
            "true",
            "d.onclick = null → getter 返 null（移除）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__bid)").unwrap(),
            "true",
            "created 元素 btn.oninput = bh → getter 返同一 fn"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__bc)").unwrap(),
            "1",
            "created 元素 dispatchEvent input → oninput 触发"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_inline_html_handlers_r2934() {
        // R2934 inline HTML event handler：`<button onclick="...">` on* 属性编译为函数（new Function + with(this)
        // scope），on* getter 返编译 fn；dispatchEvent/click 触发；JS 设值覆盖 inline；无 inline 元素 onclick===null。
        let mut worker = RendererJsWorker::spawn(41);
        let html = "<html><body>\
                    <button id='b' onclick=\"globalThis.__inline='yes'\">\
                      <span id='s' onclick=\"globalThis.__tag=this.tagName\"></span>\
                    </button>\
                    <button id='b2' onclick=\"globalThis.__cfired='yes'\"></button>\
                    <div id='d'></div>\
                    </body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        worker
            .execute_script_direct(
                "var b = document.getElementById('b');\
                 globalThis.__typeof = typeof b.onclick;\
                 globalThis.__inline = 'no';\
                 b.dispatchEvent(new Event('click'));\
                 var s = document.getElementById('s');\
                 globalThis.__tag = 'no';\
                 s.dispatchEvent(new Event('click'));\
                 b.onclick = function () { globalThis.__js = 'yes'; };\
                 globalThis.__js = 'no';\
                 b.dispatchEvent(new Event('click'));\
                 globalThis.__cfired = 'no';\
                 document.getElementById('b2').click();\
                 var d = document.getElementById('d');\
                 globalThis.__disnull = (d.onclick === null);",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__typeof)").unwrap(),
            "function",
            "inline onclick → getter 返编译的 function"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__inline)").unwrap(),
            "yes",
            "dispatchEvent click → inline handler 触发"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__tag)").unwrap(),
            "SPAN",
            "inline handler with(this) scope → this.tagName === 'SPAN'"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__js)").unwrap(),
            "yes",
            "JS 覆盖 inline → JS handler 触发"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__cfired)").unwrap(),
            "yes",
            "click() 方法触发 inline handler"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__disnull)").unwrap(),
            "true",
            "无 inline 无 JS → onclick === null"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_inline_handler_ancestor_bubble_r2935() {
        // R2935 祖先 inline handler 冒泡触发：R2934 仅 target 阶段 ensure；补 capture/bubble 祖先阶段 →
        // <div onclick><button> 点 button 冒泡到 div 触发其 inline handler（this=祖先 currentTarget）。
        // 非 bubbles 事件不触发祖先 inline。
        let mut worker = RendererJsWorker::spawn(42);
        let html = "<html><body>\
                    <div id='outer' onclick=\"globalThis.__outer=this.id\">\
                      <div id='inner' onclick=\"globalThis.__inner=this.id\">\
                        <button id='btn'>x</button>\
                      </div>\
                    </div>\
                    <div id='o2' onclick=\"globalThis.__o2='yes'\"><button id='b2'>x</button></div>\
                    </body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__outer = 'no'; globalThis.__inner = 'no';\
                 document.getElementById('btn').dispatchEvent(new Event('click', { bubbles: true }));\
                 globalThis.__o2 = 'no';\
                 document.getElementById('b2').dispatchEvent(new Event('click', { bubbles: false }));",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__inner)").unwrap(),
            "inner",
            "祖先 inner inline handler 冒泡触发（this=inner）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__outer)").unwrap(),
            "outer",
            "祖父 outer inline handler 冒泡触发（this=outer）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__o2)").unwrap(),
            "no",
            "非 bubbles 事件不触发祖先 inline handler"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_clipboard_events_r2936() {
        // R2936 剪贴板事件：ClipboardEvent 构造器 + document.execCommand('copy') 派发 ClipboardEvent 到
        // document.activeElement（焦点元素，bubbles+cancelable）→ copy listener + oncopy handler + 冒泡到 window。
        // ClipboardEvent 是 modern non-createable interface，须通过构造器创建。
        let mut worker = RendererJsWorker::spawn(43);
        let html = "<html><body><input id='inp'></body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__cd = new ClipboardEvent('copy', { clipboardData: 'dt' }).clipboardData;\
                 globalThis.__evc = (new ClipboardEvent('').constructor === globalThis.ClipboardEvent);\
                 var inp = document.getElementById('inp');\
                 inp.focus();\
                 globalThis.__copy = 'no';\
                 inp.addEventListener('copy', function (e) {\
                   globalThis.__copy = e.type + ':' + (e.constructor === globalThis.ClipboardEvent);\
                 });\
                 globalThis.__oncopy = 'no';\
                 inp.oncopy = function (e) { globalThis.__oncopy = e.type; };\
                 globalThis.__wcopy = 'no';\
                 window.addEventListener('copy', function (e) { globalThis.__wcopy = e.type; });\
                 document.execCommand('copy');",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__cd)").unwrap(),
            "dt",
            "ClipboardEvent clipboardData:'dt' → clipboardData 字段"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__evc)").unwrap(),
            "true",
            "new ClipboardEvent() 构造器匹配"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__copy)").unwrap(),
            "copy:true",
            "execCommand('copy') → 焦点元素 copy listener 触发（type + ClipboardEvent）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__oncopy)").unwrap(),
            "copy",
            "execCommand('copy') → oncopy handler 触发（R2933 on* 路由）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__wcopy)").unwrap(),
            "copy",
            "copy 事件冒泡到 window listener"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_drag_and_drop_r2937() {
        // R2937 Drag & Drop API：DataTransfer（setData/getData/types）+ DragEvent（extends MouseEvent +
        // dataTransfer）+ createEvent 注册。drag 事件类型经 generic addEventListener/ondrop（R2933）+ dispatchEvent
        // 触发。headless 无真拖拽源，但库 / drop handler 经合成 DragEvent + dataTransfer 读写 payload。
        let mut worker = RendererJsWorker::spawn(44);
        let html = "<html><body><div id='dz'></div></body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        worker
            .execute_script_direct(
                "var dt = new DataTransfer();\
                 dt.setData('text/plain', 'hello');\
                 dt.setData('text/html', '<b>hi</b>');\
                 globalThis.__dt1 = dt.getData('text/plain');\
                 globalThis.__dt2 = dt.getData('text/html');\
                 globalThis.__dt3 = dt.getData('text/missing');\
                 globalThis.__types = dt.types.join(',');\
                 globalThis.__evc = (document.createEvent('DragEvent').constructor === globalThis.DragEvent);\
                 var dz = document.getElementById('dz');\
                 globalThis.__drop = 'no';\
                 dz.addEventListener('drop', function (e) {\
                   globalThis.__drop = e.type + ':' + e.dataTransfer.getData('text/plain') + ':'\
                     + (e.constructor === globalThis.DragEvent);\
                 });\
                 globalThis.__ondrop = 'no';\
                 dz.ondrop = function (e) { globalThis.__ondrop = e.type; };\
                 var dt2 = new DataTransfer();\
                 dt2.setData('text/plain', 'payload');\
                 dz.dispatchEvent(new DragEvent('drop', { dataTransfer: dt2, bubbles: true, cancelable: true }));",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__dt1)").unwrap(),
            "hello",
            "DataTransfer.setData/getData text/plain"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__dt2)").unwrap(),
            "<b>hi</b>",
            "DataTransfer.setData/getData text/html"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__dt3)").unwrap(),
            "",
            "getData 未设格式 → ''"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__types)").unwrap(),
            "text/plain,text/html",
            "DataTransfer.types（插入序）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__evc)").unwrap(),
            "true",
            "createEvent('DragEvent') 构造器匹配"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__drop)").unwrap(),
            "drop:payload:true",
            "dispatchEvent DragEvent('drop') → drop listener 触发（dataTransfer.getData + 构造器）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__ondrop)").unwrap(),
            "drop",
            "ondrop handler 触发（R2933 on* 路由）"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_get_bounding_client_rect_real_rect() {
        // P1a gBCR path C：selector-identity 元素的 getBoundingClientRect 返真实 DOMRect。
        // shim `__zw_getBoundingClientRect(sel)` → handler fresh-parse dom_html → find_by_selector
        // → NodeId → 查 rect_snapshot。本测试用「同一 html fresh-parse」的 NodeId 填 snapshot
        // （模拟 renderer 主循环 render 后填充；NodeId 确定性由 engine 的
        // `test_node_id_determinism_across_fresh_parses` 保证 = 渲染管线会用同一 NodeId）。
        use zero_dom::parse_html;
        use zero_engine::{find_by_selector, node_id_to_u64};
        let mut worker = RendererJsWorker::spawn(18);
        let html = "<html><body><div id='t' style='width:100px;height:50px'>hi</div></body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        // 填 snapshot：解析同一 html 取 #t 的 NodeId（= 渲染管线会用的 NodeId），插入其 rect。
        let doc = parse_html(html);
        let id_t = find_by_selector(&doc, "#t").expect("#t");
        let snap = worker.rect_snapshot();
        snap.lock()
            .unwrap()
            .insert(node_id_to_u64(id_t), (10.0, 20.0, 100.0, 50.0));
        // 读 gBCR：width/left/top 应反映 snapshot（rect 反映「上次 render」，此处 snapshot 即该 render）。
        worker
            .execute_script_direct(
                "var r = document.querySelector('#t').getBoundingClientRect();\
                 globalThis.__w = r.width; globalThis.__l = r.left; globalThis.__t = r.top;",
            )
            .unwrap();
        assert_eq!(worker.execute_script_direct("String(globalThis.__w)").unwrap(), "100");
        assert_eq!(worker.execute_script_direct("String(globalThis.__l)").unwrap(), "10");
        assert_eq!(worker.execute_script_direct("String(globalThis.__t)").unwrap(), "20");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_get_bounding_client_rect_empty_snapshot_zero() {
        // 零回归：snapshot 未填（无 render / 未命中）→ handler 返 None → shim 回落零 rect
        // （= 旧行为；作 reflow 触发器语义仍正确，返回值多被丢弃）。
        let mut worker = RendererJsWorker::spawn(19);
        worker.set_dom_snapshot("<html><body><div id='t'>hi</div></body></html>", "about:blank");
        worker
            .execute_script_direct("globalThis.__w = document.querySelector('#t').getBoundingClientRect().width;")
            .unwrap();
        assert_eq!(worker.execute_script_direct("String(globalThis.__w)").unwrap(), "0");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_get_bounding_client_rect_handle_identity_create_element() {
        // P1a gBCR path A：createElement 元素（JS 持 handle `__n{n}`，sel 空）的 getBoundingClientRect
        // 返真实 rect。流程模拟生产 apply 路径：脚本1 createElement+setId+append（记录 mutations）
        // → apply_mutations_to_html_with_handles 产出 handle→selector map → merge 进 worker 持久 map
        // → set_dom_snapshot 新 html（含已 append 元素）→ 填 snapshot → 脚本2 经 handle 测量返真实 rect。
        use zero_dom::parse_html;
        use zero_engine::{apply_mutations_to_html_with_handles, find_by_selector, node_id_to_u64};
        let mut worker = RendererJsWorker::spawn(22);
        let html0 = "<html><body id='b'></body></html>";
        worker.set_dom_snapshot(html0, "about:blank");
        // 脚本1：创建 div、设 id、append（handle 持于 globalThis.__el）。
        worker
            .execute_script_direct(
                "globalThis.__el = document.createElement('div');\
                 globalThis.__el.id = 'dyn';\
                 document.body.appendChild(globalThis.__el);",
            )
            .unwrap();
        // 模拟 apply_recorded_mutations：取记录的 mutations 应用到 html0，得新 html + handle→selector map。
        let recorded = worker.mutations().lock().unwrap().clone();
        // 生产 apply 是 drain（consume-once）+ bump_mut_drain_gen 不变式（page_scripts 同款）——
        // 缺陷1（M3）pending gBCR 判定以「队列空 = 已应用」为前提，模拟须同步收口。
        worker.mutations().lock().unwrap().clear();
        zero_engine::js_dom_bridge::bump_mut_drain_gen();
        let (html1, handle_map) = apply_mutations_to_html_with_handles(html0, &recorded).unwrap();
        assert!(
            html1.contains("<div id=\"dyn\">"),
            "createElement+setId+append 应产出 <div id=\"dyn\">，got: {html1}"
        );
        assert_eq!(handle_map.len(), 1, "唯一选择器映射应只含一个 createElement handle");
        assert_eq!(
            handle_map.values().next(),
            Some(&"#dyn".to_string()),
            "handle → #dyn（id 唯一）"
        );
        // merge map 进 worker 持久 map（= page_scripts::apply_recorded_mutations 的行为）。
        worker.handle_selector_map().lock().unwrap().extend(handle_map);
        // 更新 dom_html 为含已 append 元素的新 html（= 下一次 set_dom_snapshot）。
        worker.set_dom_snapshot(&html1, "about:blank");
        // 填 snapshot：fresh-parse html1 取 #dyn NodeId（= 渲染管线会用同一 NodeId）。
        let doc = parse_html(&html1);
        let id_dyn = find_by_selector(&doc, "#dyn").expect("#dyn in html1");
        worker
            .rect_snapshot()
            .lock()
            .unwrap()
            .insert(node_id_to_u64(id_dyn), (30.0, 40.0, 100.0, 50.0));
        // 脚本2：经 handle（sel 空）测量 → path A 解析 handle→#dyn→NodeId→snapshot rect。
        worker
            .execute_script_direct(
                "var r = globalThis.__el.getBoundingClientRect();\
                 globalThis.__w = r.width; globalThis.__l = r.left;",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__w)").unwrap(),
            "100",
            "handle-identity gBCR width 应反映 snapshot"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__l)").unwrap(),
            "30",
            "handle-identity gBCR left 应反映 snapshot"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_get_bounding_client_rect_handle_identity_ambiguous_tag() {
        // P1a gBCR path A + nth-child 结构路径：无 id/class 的 createElement 元素，文档已有同 tag
        // 元素（歧义）→ stable_selector 不唯一 → 回落 nth-child 结构路径 → 仍返真实 rect
        // （path A 限制①「tag-only 歧义→零 rect」的收尾）。
        use zero_dom::parse_html;
        use zero_engine::{apply_mutations_to_html_with_handles, find_by_selector, node_id_to_u64};
        let mut worker = RendererJsWorker::spawn(23);
        // body 已有一个 div（使新 div 的 "div" 选择器歧义）。
        let html0 = "<html><body id='b'><div>existing</div></body></html>";
        worker.set_dom_snapshot(html0, "about:blank");
        // 脚本1：创建无 id/class 的 div 并 append（歧义 tag）。
        worker
            .execute_script_direct(
                "globalThis.__el = document.createElement('div');\
                 document.body.appendChild(globalThis.__el);",
            )
            .unwrap();
        let recorded = worker.mutations().lock().unwrap().clone();
        // 生产 apply 是 drain（consume-once）+ bump_mut_drain_gen 不变式（同 create_element 臂）。
        worker.mutations().lock().unwrap().clear();
        zero_engine::js_dom_bridge::bump_mut_drain_gen();
        let (html1, handle_map) = apply_mutations_to_html_with_handles(html0, &recorded).unwrap();
        // Reading the existing sibling may also bind a handle. Follow the newly created node.
        let handle = recorded
            .iter()
            .find_map(|mutation| match mutation {
                DomMutation::CreateElement { handle, .. } => Some(handle),
                _ => None,
            })
            .expect("createElement mutation");
        let sel = handle_map.get(handle).expect("new element selector").clone();
        assert!(
            sel.contains("nth-child"),
            "歧义 tag 应回落 nth-child 结构路径，got handle={handle} sel={sel}"
        );
        // merge + 更新 dom_html。
        worker.handle_selector_map().lock().unwrap().extend(handle_map);
        worker.set_dom_snapshot(&html1, "about:blank");
        // 用结构路径解析出该 handle 的 NodeId（= 渲染管线会用同一 NodeId），填 snapshot。
        let doc = parse_html(&html1);
        let id_el = find_by_selector(&doc, &sel).expect("结构路径须可解析");
        worker
            .rect_snapshot()
            .lock()
            .unwrap()
            .insert(node_id_to_u64(id_el), (5.0, 6.0, 80.0, 40.0));
        // 脚本2：经 handle 测量歧义元素 → 结构路径解析 → 真实 rect（非零）。
        worker
            .execute_script_direct(
                "var r = globalThis.__el.getBoundingClientRect();\
                 globalThis.__w = r.width; globalThis.__h = r.height;",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__w)").unwrap(),
            "80",
            "歧义 tag 经结构路径应返真实 width"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__h)").unwrap(),
            "40",
            "歧义 tag 经结构路径应返真实 height"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_handle_attr_read_survives_drain_via_history_inbox_m3d2() {
        // 缺陷2（M3，R100 宿主半边接线端到端）：脚本1 createElement+dataset 写（当前批
        // 可见）→ 模拟生产 apply 装配：drain → `append_applied_mutation_history`（收件箱桥，
        // page_scripts::apply_recorded_mutations 生产调用点同参，append 在 clear 后 apply
        // 位——装配序 drain → append → apply 镜像 part46/48 钉①）→ bump（drain ⇒ bump
        // 不变式）→ 脚本2（新 execute，当前批空）读 dataset/getAttribute/枚举——经收件箱
        // → MUTATION_HISTORY 回落存活（接线前恒落空，probe7 实证 dataset.seq 翻转 null）。
        // 不推新快照：证明回落不依赖快照换代（生产 await 循环内 timer 回调同形态）。
        let mut worker = RendererJsWorker::spawn(97);
        worker.set_dom_snapshot("<html><body id='b'></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__el = document.createElement('div');\
                 globalThis.__el.className = 'item';\
                 globalThis.__el.dataset.seq = '7';\
                 document.body.appendChild(globalThis.__el);",
            )
            .unwrap();
        let recorded = worker.mutations().lock().unwrap().clone();
        worker.mutations().lock().unwrap().clear();
        // 生产 apply（apply_recorded_mutations）drain 后 append 历史收件箱（宿主半边）。
        worker.append_applied_mutation_history(&recorded);
        zero_engine::js_dom_bridge::bump_mut_drain_gen();
        worker
            .execute_script_direct(
                "globalThis.__r = __el.getAttribute('data-seq') + '|' + Object.keys(__el.dataset).join(',') + '|' + __el.className;",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__r)").unwrap(),
            "7|seq|item",
            "drain 后 handle 属性读经收件箱→历史回落存活（缺陷2 语义）"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_select_value_read_and_setter() {
        // P1a select：<select>.value 读（选中 option 的 value）+ selectedIndex + option.selected，
        // + 编程设 select.value=x（SelectOption mutation，apply 后反映）。
        use zero_engine::apply_mutations_to_html;
        let mut worker = RendererJsWorker::spawn(24);
        // option b 默认 selected。
        let html = "<html><body><select id='s'>\
                    <option value='a'>A</option>\
                    <option value='b' selected>B</option>\
                    <option value='c'>C</option>\
                    </select></body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        // 读：value='b'、selectedIndex=1、option b selected=true / a selected=false。
        worker
            .execute_script_direct(
                "var s = document.querySelector('#s');\
                 globalThis.__v = s.value;\
                 globalThis.__i = s.selectedIndex;\
                 globalThis.__sb = document.querySelector('#s > option:nth-of-type(2)').selected;\
                 globalThis.__sa = document.querySelector('#s > option:nth-of-type(1)').selected;",
            )
            .unwrap();
        assert_eq!(worker.execute_script_direct("String(globalThis.__v)").unwrap(), "b");
        assert_eq!(worker.execute_script_direct("String(globalThis.__i)").unwrap(), "1");
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__sb)").unwrap(),
            "true",
            "option b 应 selected"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__sa)").unwrap(),
            "false",
            "option a 应未 selected"
        );
        // 编程设 select.value='c'（记录 SelectOption mutation）→ apply → 反映。
        worker
            .execute_script_direct("document.querySelector('#s').value = 'c';")
            .unwrap();
        let recorded = worker.mutations().lock().unwrap().clone();
        let html1 = apply_mutations_to_html(html, &recorded).unwrap();
        worker.set_dom_snapshot(&html1, "about:blank");
        worker
            .execute_script_direct("globalThis.__v2 = document.querySelector('#s').value;")
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__v2)").unwrap(),
            "c",
            "setter 后 select.value 应为 c"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_jhd_shadow_bootstrap_wiring() {
        // JHD 影子接线（js-heap-dom-rfc §5.5 迁移期并存形态）：ZW_JHD=1 时 kernel
        // 装载 + 每次快照换代影子重建——`__jhdDoc()` 返回 JHD 树且 body 形态正确；
        // 页面 shim document 照常（零行为影响）。env_guard 持锁防并行 env 串扰。
        let _guard = env_guard();
        // 前置清残留（并行 env_guard 串行化下安全）
        unsafe { std::env::remove_var("ZW_JHD") };
        let mut worker_off = RendererJsWorker::spawn(96);
        worker_off.set_dom_snapshot("<html><body id='off'></body></html>", "about:blank");
        assert_eq!(
            worker_off.execute_script_direct("String(globalThis.__jhdDoc)").unwrap(),
            "undefined",
            "ZW_JHD 未设：kernel 不装载（零变化守卫）"
        );
        worker_off.shutdown();

        unsafe { std::env::set_var("ZW_JHD", "1") };
        let mut worker = RendererJsWorker::spawn(97);
        worker.set_dom_snapshot(
            "<html><body id='jhd-p1'><div id='d1'>t</div></body></html>",
            "about:blank",
        );
        assert_eq!(
            worker
                .execute_script_direct(
                    "var j = globalThis.__jhdDoc; \
                     (typeof j === 'function' && j() && j().body) ? \
                     j().body.tagName + '/' + j().body.id + '/' + j().body.children.length + '/' + \
                     String(j().getElementById('d1') !== null) : 'kernel-missing'"
                )
                .unwrap(),
            "BODY/jhd-p1/1/true",
            "ZW_JHD=1：影子 JHD 树随快照装载（body 形态 + idIndex）"
        );
        worker.shutdown();
        unsafe { std::env::remove_var("ZW_JHD") };
    }

    #[test]
    fn renderer_js_worker_query_selector_all_unique_identity() {
        // P1a querySelectorAll 唯一选择器：`querySelectorAll('option')` 每元素返唯一身份（nth-child
        // 结构路径），各 `.value`/`.selected` 读对（此前全返 "option"→全指向首个 option，读全错）。
        let mut worker = RendererJsWorker::spawn(25);
        let html = "<html><body><select id='s'>\
                    <option value='a'>A</option>\
                    <option value='b' selected>B</option>\
                    <option value='c'>C</option>\
                    </select></body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        worker
            .execute_script_direct(
                "var opts = document.querySelectorAll('#s option');\
                 globalThis.__n = opts.length;\
                 globalThis.__vals = Array.from(opts, function(o){ return o.value; }).join(',');\
                 globalThis.__sels = Array.from(opts, function(o){ return o.selected ? '1':'0'; }).join(',');",
            )
            .unwrap();
        assert_eq!(worker.execute_script_direct("String(globalThis.__n)").unwrap(), "3");
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__vals)").unwrap(),
            "a,b,c",
            "各 option.value 应读对（唯一身份）"
        );
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__sels)").unwrap(),
            "0,1,0",
            "各 option.selected 应读对（b 选中）"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_select_options_collection() {
        // P1a select：`select.options` 集合（length/索引/value/selectedIndex）+
        // `select.selectedOptions`（选中 option 数组）。
        let mut worker = RendererJsWorker::spawn(26);
        let html = "<html><body><select id='s'>\
                    <option value='a'>A</option>\
                    <option value='b' selected>B</option>\
                    <option value='c'>C</option>\
                    </select></body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        worker
            .execute_script_direct(
                "var s = document.querySelector('#s');\
                 globalThis.__len = s.options.length;\
                 globalThis.__v0 = s.options[0].value;\
                 globalThis.__v2 = s.options[2].value;\
                 globalThis.__ov = s.options.value;\
                 globalThis.__oi = s.options.selectedIndex;\
                 globalThis.__item = s.options.item(1).value;\
                 globalThis.__selN = s.selectedOptions.length;\
                 globalThis.__selV = s.selectedOptions[0].value;",
            )
            .unwrap();
        assert_eq!(worker.execute_script_direct("String(globalThis.__len)").unwrap(), "3");
        assert_eq!(worker.execute_script_direct("String(globalThis.__v0)").unwrap(), "a");
        assert_eq!(worker.execute_script_direct("String(globalThis.__v2)").unwrap(), "c");
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__ov)").unwrap(),
            "b",
            "options.value 应 = select.value（选中 b）"
        );
        assert_eq!(worker.execute_script_direct("String(globalThis.__oi)").unwrap(), "1");
        assert_eq!(worker.execute_script_direct("String(globalThis.__item)").unwrap(), "b");
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__selN)").unwrap(),
            "1",
            "selectedOptions 应含 1 个（b）"
        );
        assert_eq!(worker.execute_script_direct("String(globalThis.__selV)").unwrap(), "b");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_intersection_observer_intersecting() {
        // P1a Slice 2a：observe 视口内元素 → spec initial notification 派发，isIntersecting=true、
        // ratio≈1（target 完全在 viewport 内）。复用 gBCR：snapshot 填 #t rect，IO 经
        // `__zw_getBoundingClientRect(sel)` 算与 viewport 重叠（sel = `__zw_query_match('#t')` 返回值，
        // 与本测试 `find_by_selector(&doc, "#t")` 同 NodeId，见 gBCR test 既有验证）。
        use zero_dom::parse_html;
        use zero_engine::{find_by_selector, node_id_to_u64};
        let mut worker = RendererJsWorker::spawn(20);
        let html = "<html><body><div id='t' style='width:100px;height:50px'>hi</div></body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        let doc = parse_html(html);
        let id_t = find_by_selector(&doc, "#t").expect("#t");
        worker
            .rect_snapshot()
            .lock()
            .unwrap()
            .insert(node_id_to_u64(id_t), (10.0, 20.0, 100.0, 50.0)); // 视口内（innerWidth/Height=1280/800）
        worker
            .execute_script_direct(
                "globalThis.__seen = null;\
                 var el = document.querySelector('#t');\
                 var obs = new IntersectionObserver(function(entries){\
                   var e = entries[0];\
                   globalThis.__seen = String(e.isIntersecting) + ':' + String(e.target === el)\
                     + ':' + (e.intersectionRatio > 0.99 ? 'full' : 'partial');\
                 });\
                 obs.observe(el);",
            )
            .unwrap();
        let r = wait_for_global(&worker, "__seen", 1000);
        assert_eq!(r, "true:true:full");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_intersection_observer_not_intersecting_initial() {
        // P1a Slice 2a：observe 视口外元素 → spec 仍派发 initial notification，isIntersecting=false、ratio=0。
        // （旧 shim 无 IO → `new IntersectionObserver` 抛 ReferenceError 中断脚本；本切片消除之。）
        use zero_dom::parse_html;
        use zero_engine::{find_by_selector, node_id_to_u64};
        let mut worker = RendererJsWorker::spawn(21);
        let html = "<html><body><div id='t' style='width:10px;height:10px'>hi</div></body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        let doc = parse_html(html);
        let id_t = find_by_selector(&doc, "#t").expect("#t");
        worker
            .rect_snapshot()
            .lock()
            .unwrap()
            .insert(node_id_to_u64(id_t), (2000.0, 2000.0, 10.0, 10.0)); // 视口外（>1280/800）
        worker
            .execute_script_direct(
                "globalThis.__seen = null;\
                 var obs = new IntersectionObserver(function(entries){\
                   globalThis.__seen = String(entries[0].isIntersecting) + ':' + String(entries[0].intersectionRatio);\
                 });\
                 obs.observe(document.querySelector('#t'));",
            )
            .unwrap();
        let r = wait_for_global(&worker, "__seen", 1000);
        assert_eq!(r, "false:0");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_intersection_observer_disconnect() {
        // P1a Slice 2a：observe 后 disconnect（microtask 派发前）→ _targets 清空 → callback 不派发。
        use zero_dom::parse_html;
        use zero_engine::{find_by_selector, node_id_to_u64};
        let mut worker = RendererJsWorker::spawn(22);
        let html = "<html><body><div id='t' style='width:100px;height:50px'>hi</div></body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        let doc = parse_html(html);
        let id_t = find_by_selector(&doc, "#t").expect("#t");
        worker
            .rect_snapshot()
            .lock()
            .unwrap()
            .insert(node_id_to_u64(id_t), (10.0, 20.0, 100.0, 50.0));
        worker
            .execute_script_direct(
                "globalThis.__seen = null;\
                 var obs = new IntersectionObserver(function(_entries){ globalThis.__seen = 'fired'; });\
                 obs.observe(document.querySelector('#t'));\
                 obs.disconnect();",
            )
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__seen)").unwrap(),
            "null"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_resize_observer_initial() {
        // P1a Slice 3：observe → spec initial notification 派发，contentRect.width/height 匹配
        // snapshot 尺寸（复用 gBCR：snapshot 填 #t rect，RO 经 `__zw_getBoundingClientRect(sel)` 读取）。
        // sel = `__zw_query_match('#t')` 返回值，与本测试 `find_by_selector(&doc, "#t")` 同 NodeId
        // （见 gBCR test 既有确定性验证）。
        use zero_dom::parse_html;
        use zero_engine::{find_by_selector, node_id_to_u64};
        let mut worker = RendererJsWorker::spawn(23);
        let html = "<html><body><div id='t' style='width:100px;height:50px'>hi</div></body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        let doc = parse_html(html);
        let id_t = find_by_selector(&doc, "#t").expect("#t");
        worker
            .rect_snapshot()
            .lock()
            .unwrap()
            .insert(node_id_to_u64(id_t), (10.0, 20.0, 100.0, 50.0));
        worker
            .execute_script_direct(
                "globalThis.__seen = null;\
                 var el = document.querySelector('#t');\
                 var obs = new ResizeObserver(function(entries){\
                   var e = entries[0];\
                   globalThis.__seen = String(e.target === el) + ':' + String(e.contentRect.width)\
                     + 'x' + String(e.contentRect.height) + ':' + String(e.borderBoxSize[0].inlineSize);\
                 });\
                 obs.observe(el);",
            )
            .unwrap();
        let r = wait_for_global(&worker, "__seen", 1000);
        assert_eq!(r, "true:100x50:100");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_resize_observer_zero_fallback() {
        // P1a Slice 3：gBCR 未命中（snapshot 空）→ contentRect 为零，仍派发 initial notification（no-throw）。
        // （旧 shim 无 RO → `new ResizeObserver` 抛 ReferenceError 中断脚本；本切片消除之。）
        let mut worker = RendererJsWorker::spawn(24);
        worker.set_dom_snapshot("<html><body><div id='t'></div></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__seen = null;\
                 var obs = new ResizeObserver(function(entries){\
                   globalThis.__seen = String(entries[0].contentRect.width) + 'x'\
                     + String(entries[0].contentRect.height);\
                 });\
                 obs.observe(document.querySelector('#t'));",
            )
            .unwrap();
        let r = wait_for_global(&worker, "__seen", 1000);
        assert_eq!(r, "0x0");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_resize_observer_disconnect() {
        // P1a Slice 3：observe 后 disconnect（microtask 派发前）→ _targets 清空 → callback 不派发。
        let mut worker = RendererJsWorker::spawn(25);
        worker.set_dom_snapshot("<html><body><div id='t'></div></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__seen = null;\
                 var obs = new ResizeObserver(function(_entries){ globalThis.__seen = 'fired'; });\
                 obs.observe(document.querySelector('#t'));\
                 obs.disconnect();",
            )
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__seen)").unwrap(),
            "null"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_observer_tick_refires_on_size_change() {
        // P1a Slice 2b：observe（initial 派发，snapshot v1 100x50）→ 更新 snapshot（size 变化 200x80）
        // → `__zw_observers_tick` → RO size-diff 再次派发回调（__calls 1→2，__last 200x80）。
        // size 未变再 tick → 不派发（_lastSize 守，__calls 仍 2）。证明 host render-loop tick 机制。
        use zero_dom::parse_html;
        use zero_engine::{find_by_selector, node_id_to_u64};
        let mut worker = RendererJsWorker::spawn(26);
        let html = "<html><body><div id='t' style='width:100px;height:50px'>hi</div></body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        let doc = parse_html(html);
        let id_t = find_by_selector(&doc, "#t").expect("#t");
        let snap = worker.rect_snapshot();
        snap.lock()
            .unwrap()
            .insert(node_id_to_u64(id_t), (0.0, 0.0, 100.0, 50.0)); // v1
        worker
            .execute_script_direct(
                "globalThis.__calls = 0;\
                 globalThis.__last = '';\
                 var obs = new ResizeObserver(function(entries){\
                   globalThis.__calls = (globalThis.__calls | 0) + 1;\
                   globalThis.__last = String(entries[0].contentRect.width) + 'x' + String(entries[0].contentRect.height);\
                 });\
                 obs.observe(document.querySelector('#t'));",
            )
            .unwrap();
        // initial 派发（microtask 在 execute 末尾 checkpoint drain；wait_eq probe 兜底）。
        assert_eq!(wait_eq(&worker, "__calls", "1", 1000), "1");
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__last)").unwrap(),
            "100x50"
        );
        // 更新 snapshot → size 变化 → tick 再次派发。
        snap.lock()
            .unwrap()
            .insert(node_id_to_u64(id_t), (0.0, 0.0, 200.0, 80.0));
        worker
            .execute_script_direct("if(globalThis.__zw_observers_tick)globalThis.__zw_observers_tick();")
            .unwrap();
        assert_eq!(wait_eq(&worker, "__calls", "2", 1000), "2");
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__last)").unwrap(),
            "200x80"
        );
        // size 未变再 tick → 不派发（_lastSize 守，__calls 仍 2）。
        worker
            .execute_script_direct("if(globalThis.__zw_observers_tick)globalThis.__zw_observers_tick();")
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(80));
        assert_eq!(worker.execute_script_direct("String(globalThis.__calls)").unwrap(), "2");
        worker.shutdown();
    }

    #[test]
    fn raf_frame_driven_switch_semantics_pinned() {
        // P9b 返修 TV-1：开关语义纯函数钉扎（不碰进程级 env，并行测试无竞态）——
        // None（env 未设）/Some("")（env 设为空串）/Some("1")/Some("其他") 均开启
        // （默认 on，任意非 opt-out 值不关闭）；
        // Some("0")/Some("false")/Some("off") 显式 opt-out。大小写敏感且不 trim
        // 的行为按实现钉住（"OFF"/" off" 视为非 opt-out，仍开启）。
        assert!(raf_frame_driven_enabled_from(None), "env 未设 → 默认 on");
        assert!(raf_frame_driven_enabled_from(Some("")), "env 设空串 → 默认 on");
        assert!(raf_frame_driven_enabled_from(Some("1")));
        assert!(raf_frame_driven_enabled_from(Some("其他")));
        assert!(!raf_frame_driven_enabled_from(Some("0")), "显式 opt-out");
        assert!(!raf_frame_driven_enabled_from(Some("false")), "显式 opt-out");
        assert!(!raf_frame_driven_enabled_from(Some("off")), "显式 opt-out");
        assert!(raf_frame_driven_enabled_from(Some("OFF")), "大小写敏感：OFF 非 opt-out");
        assert!(raf_frame_driven_enabled_from(Some(" off")), "不 trim：带空白非 opt-out");
    }

    #[test]
    fn renderer_js_worker_raf_tick_fires_frame_driven_callbacks() {
        // R2713b：renderer worker 帧驱动 rAF——__ZW_RAF_FRAME_DRIVEN=true 时 requestAnimationFrame
        // 注册延后到 __zw_raf_tick（renderer `tick_observers` 在 post-render 调 `__zw_raf_tick`；
        // 本测试 JS 侧直调验证 shim 在 renderer worker 上下文正确，env set_var 在并行测试下有竞态
        // 故 JS 侧注入 flag）。tick 前不 fire，tick 后按序 fire。
        let mut worker = RendererJsWorker::spawn(28);
        worker.set_dom_snapshot("<html><body><div id='t'>hi</div></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__ZW_RAF_FRAME_DRIVEN = true;\
                 globalThis.__count = 0;\
                 requestAnimationFrame(function(){ globalThis.__count++; });\
                 requestAnimationFrame(function(){ globalThis.__count++; });",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__count)").unwrap(),
            "0",
            "帧驱动：tick 前回调不应 fire"
        );
        worker
            .execute_script_direct("if(globalThis.__zw_raf_tick)globalThis.__zw_raf_tick(0);")
            .unwrap();
        assert_eq!(
            wait_eq(&worker, "__count", "2", 1000),
            "2",
            "tick 后按注册序 fire 两个回调"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_raf_interest_reports_and_converges() {
        // DC-2/M3：帧驱动 rAF 兴趣桥契约——注册置位、tick 无重注册归零（泵自停）、
        // tick 内重注册维持（泵续下一帧）、取消最后挂起归零。env set_var 并行竞态规避
        //（同 raf_tick_fires 测试）：host 回调无条件注册，JS 侧注 flag 即全链生效。
        let mut worker = RendererJsWorker::spawn(48);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__ZW_RAF_FRAME_DRIVEN = true;\
                 requestAnimationFrame(function(){});",
            )
            .unwrap();
        assert!(worker.raf_interest(), "注册即置兴趣（host 泵据此刻画派发）");
        worker
            .execute_script_direct("if(globalThis.__zw_raf_tick)globalThis.__zw_raf_tick(0);")
            .unwrap();
        assert!(!worker.raf_interest(), "tick 末无重注册应归零（泵自停）");
        worker
            .execute_script_direct(
                "globalThis.__h = requestAnimationFrame(function(){ requestAnimationFrame(function(){}); });",
            )
            .unwrap();
        assert!(worker.raf_interest());
        worker
            .execute_script_direct("if(globalThis.__zw_raf_tick)globalThis.__zw_raf_tick(0);")
            .unwrap();
        assert!(worker.raf_interest(), "tick 内重注册应维持兴趣（泵继续下一帧）");
        worker
            .execute_script_direct("if(globalThis.__zw_raf_tick)globalThis.__zw_raf_tick(0);")
            .unwrap();
        assert!(!worker.raf_interest(), "回调链停止重注册后归零（泵自停）");
        worker
            .execute_script_direct("globalThis.__c = requestAnimationFrame(function(){});")
            .unwrap();
        assert!(worker.raf_interest());
        worker
            .execute_script_direct("cancelAnimationFrame(globalThis.__c);")
            .unwrap();
        assert!(!worker.raf_interest(), "取消最后挂起回调应归零");
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_performance_now_available() {
        // R2769：renderer worker 上下文 performance.now() 可用（register_dom_callbacks 注册
        // __zw_performance_now，R2768 land）——证明 tick_observers 的
        // `__zw_raf_tick(performance.now())`（page_scripts.rs）真 ts 参数在 renderer 路径有效。
        let mut worker = RendererJsWorker::spawn(33);
        worker.set_dom_snapshot("<html><body></body></html>", "about:blank");
        assert_eq!(
            worker.execute_script_direct("typeof performance.now").unwrap(),
            "function",
            "performance.now 应为 function"
        );
        assert_eq!(
            worker.execute_script_direct("String(performance.now() >= 0)").unwrap(),
            "true",
            "performance.now() 非负（renderer 上下文真单调时钟）"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_intersection_observer_refires_on_threshold_cross() {
        // R2714：IO 持续跟踪（Slice 2b 已就绪——post-render `__zw_observers_tick` → IO `_schedule`
        // → `_crossed` threshold 越界 → 再派发）。observe（initial：target 在 root 外 ratio 0）→
        // 更新 snapshot（target 移入 root，ratio 跨 threshold 0.5）→ tick → 再派发（isIntersecting
        // false→true，__calls 1→2）。显式 root + threshold 0.5 使几何确定（不受 viewport 影响）。
        use zero_dom::parse_html;
        use zero_engine::{find_by_selector, node_id_to_u64};
        let mut worker = RendererJsWorker::spawn(29);
        let html = "<html><body><div id='root'><div id='t'>hi</div></div></body></html>";
        worker.set_dom_snapshot(html, "about:blank");
        let doc = parse_html(html);
        let id_root = find_by_selector(&doc, "#root").expect("#root");
        let id_t = find_by_selector(&doc, "#t").expect("#t");
        let snap = worker.rect_snapshot();
        // v1：root 200x200，target 在 root 外（1000,1000）→ ratio 0、isIntersecting false。
        snap.lock()
            .unwrap()
            .insert(node_id_to_u64(id_root), (0.0, 0.0, 200.0, 200.0));
        snap.lock()
            .unwrap()
            .insert(node_id_to_u64(id_t), (1000.0, 1000.0, 100.0, 100.0));
        worker
            .execute_script_direct(
                "globalThis.__calls = 0;\
                 globalThis.__intersecting = null;\
                 var obs = new IntersectionObserver(function(entries){\
                   globalThis.__calls = (globalThis.__calls | 0) + 1;\
                   globalThis.__intersecting = String(entries[0].isIntersecting);\
                 }, { root: document.querySelector('#root'), threshold: 0.5 });\
                 obs.observe(document.querySelector('#t'));",
            )
            .unwrap();
        // initial 派发（ratio 0，isIntersecting false）。
        assert_eq!(wait_eq(&worker, "__calls", "1", 1000), "1");
        assert_eq!(
            worker
                .execute_script_direct("String(globalThis.__intersecting)")
                .unwrap(),
            "false",
            "initial：target 在 root 外 → isIntersecting false"
        );
        // v2：target 移入 root（10,10）→ ratio 1.0 跨 threshold 0.5 → tick 再派发。
        snap.lock()
            .unwrap()
            .insert(node_id_to_u64(id_t), (10.0, 10.0, 100.0, 100.0));
        worker
            .execute_script_direct("if(globalThis.__zw_observers_tick)globalThis.__zw_observers_tick();")
            .unwrap();
        assert_eq!(wait_eq(&worker, "__calls", "2", 1000), "2");
        assert_eq!(
            worker
                .execute_script_direct("String(globalThis.__intersecting)")
                .unwrap(),
            "true",
            "tick 后 target 移入 root → isIntersecting true"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_form_text_input_updates_value_and_fires_input() {
        // P1a form input：`__zw_text_input(sel, ch)` 对 input 元素 append char 到 `.value`（缓存，
        // listener 立即可见新值）+ 派发 'input' 事件。`.value` lazy-init 自 value 属性（"ab"），
        // 注入 "c" → "abc"，input listener 读 `el.value` 见 "abc"（不滞后 mutation-apply）。
        // 非 input/textarea 目标 → no-op（不派发 input）。
        let mut worker = RendererJsWorker::spawn(27);
        worker.set_dom_snapshot("<html><body><input id='i' value='ab'></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__seen = null;\
                 var el = document.querySelector('#i');\
                 el.addEventListener('input', function(_e){ globalThis.__seen = 'input:' + el.value; });\
                 __zw_text_input('#i', 'c');",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__seen)").unwrap(),
            "input:abc"
        );
        // 第二次注入 "d" → "abcd"（缓存跨 execute 存活，多键 typing 成立）。
        worker
            .execute_script_direct(
                "globalThis.__seen = null;\
                 __zw_text_input('#i', 'd');",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__seen)").unwrap(),
            "input:abcd"
        );
        // 非 input 目标（body）→ no-op，无 input 派发。
        worker
            .execute_script_direct(
                "globalThis.__seen2 = 'unchanged';\
                 __zw_text_input('body', 'x');",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__seen2)").unwrap(),
            "unchanged"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_form_textarea_newline_via_text_input() {
        // P1a form input：textarea 的 Enter 经 host 路由为 `__zw_text_input('#ta', '\n')`
        //（main.rs handle_keyboard_event：textarea Enter → 换行，非 submit）。验证 '\n' append 到
        // textarea value + 派发 'input'。修复前 textarea Enter 为 no-op（多行输入断裂）。
        let mut worker = RendererJsWorker::spawn(31);
        worker.set_dom_snapshot(
            "<html><body><textarea id='ta'>ab</textarea></body></html>",
            "about:blank",
        );
        worker
            .execute_script_direct(
                "globalThis.__seen = null;\
                 var el = document.querySelector('#ta');\
                 el.addEventListener('input', function(_e){ globalThis.__seen = 'input:' + el.value; });\
                 __zw_text_input('#ta', '\\n');",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__seen)").unwrap(),
            "input:ab\n"
        );
        // 再加 'c' → "ab\nc"（缓存跨 execute 存活，多行 typing 成立）。
        worker
            .execute_script_direct(
                "globalThis.__seen = null;\
                 __zw_text_input('#ta', 'c');",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__seen)").unwrap(),
            "input:ab\nc"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_form_text_delete_removes_last_char_and_fires_input() {
        // P1a form input 编辑互补：`__zw_text_delete(sel)` 删 value 末字符 + 派发 'input'。
        // "abcd" → backspace → "abc"，listener 见新值。空值 backspace → 无变化不派发（同 real browser）。
        let mut worker = RendererJsWorker::spawn(28);
        worker.set_dom_snapshot("<html><body><input id='i' value='abcd'></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__seen = null;\
                 var el = document.querySelector('#i');\
                 el.addEventListener('input', function(_e){ globalThis.__seen = 'input:' + el.value; });\
                 __zw_text_delete('#i');",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__seen)").unwrap(),
            "input:abc"
        );
        // 再删 → "ab"（多键成立）。
        worker
            .execute_script_direct(
                "globalThis.__seen = null;\
                 __zw_text_delete('#i');",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__seen)").unwrap(),
            "input:ab"
        );
        // 删到空后再删 → 无 input 派发（__seen 保持 null）。
        worker.execute_script_direct("__zw_text_delete('#i');").unwrap(); // "a"
        worker.execute_script_direct("__zw_text_delete('#i');").unwrap(); // ""
        worker
            .execute_script_direct("globalThis.__seen = 'sentinel'; __zw_text_delete('#i');")
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__seen)").unwrap(),
            "sentinel"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_form_text_edit_respects_selection() {
        let mut worker = RendererJsWorker::spawn(32);
        worker.set_dom_snapshot("<html><body><input id='i' value='abcd'></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "var el = document.querySelector('#i');\
                 el.setSelectionRange(1, 3);\
                 __zw_text_input('#i', '中');\
                 globalThis.__edit = el.value + '|' + el.selectionStart + ':' + el.selectionEnd;",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__edit)").unwrap(),
            "a中d|2:2"
        );

        worker
            .execute_script_direct(
                "var el = document.querySelector('#i');\
                 el.setSelectionRange(1, 1);\
                 __zw_text_delete('#i');\
                 globalThis.__delete = el.value + '|' + el.selectionStart + ':' + el.selectionEnd;",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__delete)").unwrap(),
            "中d|0:0"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_form_backspace_deletes_one_unicode_scalar() {
        let mut worker = RendererJsWorker::spawn(33);
        worker.set_dom_snapshot("<html><body><input id='i' value='A😀中'></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "var el = document.querySelector('#i');\
                 el.setSelectionRange(3, 3);\
                 __zw_text_delete('#i');\
                 globalThis.__unicode = el.value + '|' + el.selectionStart + ':' + el.selectionEnd;",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__unicode)").unwrap(),
            "A中|1:1"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_form_submit_dispatches_submit_event() {
        // P1a form submit：apply_submit_on_enter 经 script_dispatch_dom_event(form_sel,"submit")
        // → 即 `__zw_dispatch_event(form_sel, 'submit', null)`。本 driving test 验证 submit 事件
        // 经 shim 派发命中 form 的 submit listener（form-resolution 由 engine 单测覆盖）。
        let mut worker = RendererJsWorker::spawn(29);
        worker.set_dom_snapshot(
            "<html><body><form id='f'><input id='i'></form></body></html>",
            "about:blank",
        );
        worker
            .execute_script_direct(
                "globalThis.__seen = null;\
                 document.querySelector('#f').addEventListener('submit', function(_e){\
                   globalThis.__seen = 'submit-fired';\
                 });\
                 __zw_dispatch_event('#f', 'submit', null);",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__seen)").unwrap(),
            "submit-fired"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_checkbox_checked_reflection_and_change_dispatch() {
        // P1a checkbox：`el.checked` getter 经 `__zw_has_attr` 反映 boolean 属性存在性；
        // change 事件经 shim 派发命中 listener（toggle 由 host `apply_toggle_checkbox` 覆盖，
        // engine 单测覆盖 RemoveAttr/has_attribute/is_checkbox）。
        let mut worker = RendererJsWorker::spawn(30);
        worker.set_dom_snapshot(
            "<html><body><input id='on' type='checkbox' checked><input id='off' type='checkbox'></body></html>",
            "about:blank",
        );
        // el.checked 反映存在性。
        assert_eq!(
            worker
                .execute_script_direct("String(document.querySelector('#on').checked)")
                .unwrap(),
            "true"
        );
        assert_eq!(
            worker
                .execute_script_direct("String(document.querySelector('#off').checked)")
                .unwrap(),
            "false"
        );
        // change 派发命中 listener（e.target.checked 读当前状态）。
        worker
            .execute_script_direct(
                "globalThis.__seen = null;\
                 document.querySelector('#off').addEventListener('change', function(e){\
                   globalThis.__seen = 'change:' + String(e.target.checked);\
                 });\
                 __zw_dispatch_event('#off', 'change', null);",
            )
            .unwrap();
        assert_eq!(
            worker.execute_script_direct("String(globalThis.__seen)").unwrap(),
            "change:false"
        );
        worker.shutdown();
    }

    #[test]
    fn renderer_js_worker_mutation_observer_property_set() {
        // P1b S2 incr3（镜像 browser）：property set（el.className='x'）触发 attributes 记录。
        let mut worker = RendererJsWorker::spawn(17);
        worker.set_dom_snapshot("<html><body><div id='t'></div></body></html>", "about:blank");
        worker
            .execute_script_direct(
                "globalThis.__seen = null;
                 var obs = new MutationObserver(function(records){
                   globalThis.__seen = records[0].type + ':' + records[0].attributeName;
                 });
                 var el = document.querySelector('#t');
                 obs.observe(el, { attributes: true });
                 el.className = 'active';",
            )
            .unwrap();
        let r = wait_for_global(&worker, "__seen", 1000);
        assert_eq!(r, "attributes:class");
        worker.shutdown();
    }

    #[test]
    fn timeout_error_annotation_includes_script_context() {
        // P7b：超时错误必须带脚本身份（长度+头部），否则页面回调超时无法定位。
        let m = annotate_timeout_error("Execution timeout: 30000ms", "detect(); // site callback");
        assert!(m.starts_with("Execution timeout: 30000ms"), "{m}");
        assert!(m.contains("script_len=26"), "{m}");
        assert!(m.contains("\"detect(); // site callback\""), "{m}");
    }

    #[test]
    fn non_timeout_error_passes_through_untouched() {
        // 非超时错误原样透传——不污染既有错误文本消费方。
        assert_eq!(
            annotate_timeout_error("ReferenceError: x is not defined", "x()"),
            "ReferenceError: x is not defined"
        );
    }

    #[test]
    fn tab_js_exec_timeout_pinned_with_channel_order() {
        // P7b 回归钉：阈值回退（如回 15s 误杀长回调）或 CHANNEL 次序被改走样
        // 必须在此变红——核心行为的常驻自动化防线（testval 首轮 B1/B6 缺口）。
        assert_eq!(TAB_JS_EXEC_TIMEOUT_MS, 30_000);
        assert_eq!(
            TAB_JS_CHANNEL_TIMEOUT,
            Duration::from_millis(TAB_JS_EXEC_TIMEOUT_MS + 5_000)
        );
    }

    /// t2-pb1 fix#15：可挂起优先执行——worker 空闲时有界等待内同步完成。
    #[test]
    fn execute_script_priority_deferrable_done_path() {
        let worker = RendererJsWorker::spawn(72);
        match worker.execute_script_priority_deferrable("1+2", std::time::Duration::from_secs(5)) {
            Ok(Ok(value)) => assert_eq!(value, "3"),
            other => panic!("worker 空闲时须同步完成，实际 {other:?}"),
        }
    }

    /// t2-pb1 fix#15：worker 长臂期间挂起（返回通道），臂结束后脚本照常执行、结果晚至。
    #[test]
    fn execute_script_priority_deferrable_parks_then_completes() {
        let worker = RendererJsWorker::spawn(73);
        let (busy_tx, busy_rx) = mpsc::channel();
        // 占住 worker 的长臂：稠密循环（v8 ~1-2s；quickjs 30s 上限截断亦不破坏断言）。
        worker
            .prio_tx
            .send(JsWorkerCommand::Execute {
                script: "var s=0;for(var i=0;i<5e8;i++)s+=i;String(s)".to_string(),
                reply: busy_tx,
                seq: 0,
            })
            .expect("长臂入队");
        std::thread::sleep(std::time::Duration::from_millis(120));
        // 门控：确认 worker 确在长臂中（1ms 有界等待必须挂起）。
        let rx = match worker.execute_script_priority_deferrable("6*7", std::time::Duration::from_millis(1)) {
            Err(rx) => rx,
            Ok(Ok(value)) => panic!("长臂期间应挂起，实际同步返回 {value}"),
            Ok(Err(e)) => panic!("长臂期间应挂起，实际错误 {e}"),
        };
        // 挂起脚本在臂后照常执行：先等长臂收尾（结果/30s 截断错误均可），再收晚至值。
        let _ = busy_rx.recv_timeout(Duration::from_secs(35));
        let value = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("挂起脚本须在臂后执行")
            .expect("挂起脚本须成功");
        assert_eq!(value, "42");
    }

    /// t2-pb1 fix#15 + F1 语义修订（首轮缺陷审查 2026-10-02）：**复位提交之前**挂起的
    /// 优先通道求值在 prio FIFO 中先于 Reset 出队——臂结束后照常对旧文档（当时仍是
    /// 当前文档）执行并回值，不被复位取消；复位清队只吞排在其后的旧代际残留。复位
    /// 之后提交的脚本属新文档，复位不清（见
    /// [`reset_purge_keeps_commands_submitted_after_reset`]）；worker 退出（shutdown）
    /// 丢弃全部滞留 reply 的取消面不变。
    #[test]
    fn execute_script_priority_deferrable_before_reset_completes_not_cancelled() {
        let mut worker = RendererJsWorker::spawn(74);
        let (busy_tx, busy_rx) = mpsc::channel();
        worker
            .prio_tx
            .send(JsWorkerCommand::Execute {
                script: "var s=0;for(var i=0;i<5e8;i++)s+=i;String(s)".to_string(),
                reply: busy_tx,
                seq: 0,
            })
            .expect("长臂入队");
        std::thread::sleep(std::time::Duration::from_millis(120));
        // 复位提交之前挂起的求值：排长臂之后（prio FIFO），1ms 有界等待挂起。
        let rx = match worker.execute_script_priority_deferrable(
            "String(globalThis.__preNav = 'x') || globalThis.__preNav",
            std::time::Duration::from_millis(1),
        ) {
            Err(rx) => rx,
            _ => panic!("长臂期间应挂起"),
        };
        // 复位命令排挂起求值之后（prio FIFO）；reply 有界等待 250ms 在长臂期间超时，命令滞留队列。
        worker.reset_document_state();
        worker.shutdown();
        let _ = busy_rx.recv_timeout(Duration::from_secs(35));
        let value = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("先于复位挂起的求值须在臂后照常执行")
            .expect("先于复位挂起的求值不被复位取消");
        assert_eq!(value, "x");
    }

    /// t2-pb1 F1 回归：Reset 滞留长臂之后时，**复位提交之后**入队的新文档快照+脚本
    /// 不得被清队。修复前按「Reset 处理时刻」清队——滞留 Reset 处理时把队列里排在
    /// 它后面的新文档命令连 reply 一起丢弃，新文档 JS 整体静默死亡（bilibili video 页
    /// ready:false/videoCount:0 证据吻合）。代际判定下快照先于脚本续派（成对序保持）。
    #[test]
    fn reset_purge_keeps_commands_submitted_after_reset() {
        let mut worker = RendererJsWorker::spawn(75);
        // T9 返修（TV-F1）：前置一次经置位入口的载荷——下方裸 cmd_tx 长臂不置位
        // `document_started`，缺此前置时复位走首文档跳过臂、F1 清队场景空转。
        worker
            .execute_script_direct_bounded("", Duration::from_secs(5))
            .expect("置位载荷执行");
        let (busy_tx, busy_rx) = mpsc::channel();
        // 长臂占住 worker（普通通道；复位/新文档命令排优先队列）。
        worker
            .cmd_tx
            .send(JsWorkerCommand::Execute {
                script: "var s=0;for(var i=0;i<5e8;i++)s+=i;String(s)".to_string(),
                reply: busy_tx,
                seq: 0,
            })
            .expect("长臂入队");
        std::thread::sleep(std::time::Duration::from_millis(120));
        // 复位提交（滞留优先队列；有界等待在长臂期间超时放行）。
        worker.reset_document_state();
        // 新文档工作在复位提交之后入队：快照 + 脚本（优先通道成对，fix#10 语义）。
        worker.set_dom_snapshot_priority("<html><body></body></html>", "https://example.test/");
        let rx = match worker.execute_script_priority_deferrable(
            "globalThis.__newdoc = (typeof document !== 'undefined' && document.body) ? 42 : 0; String(globalThis.__newdoc)",
            std::time::Duration::from_millis(1),
        ) {
            Err(rx) => rx,
            _ => panic!("长臂期间应挂起"),
        };
        worker.shutdown();
        let _ = busy_rx.recv_timeout(Duration::from_secs(35));
        let value = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("复位后提交的新文档脚本须照常执行")
            .expect("新文档脚本须成功");
        assert_eq!(value, "42", "新文档快照+脚本须在滞留复位之后按序执行");
    }

    /// t-g2b R4：automation eval 独立通道 idle 往返——空闲 worker 经唤醒令牌
    /// （WakePrio 经普通通道打断 recv_timeout 空轮询）亚秒级完成。
    #[test]
    fn automation_eval_idle_roundtrip() {
        let worker = RendererJsWorker::spawn(90);
        // Wait for the worker to install the DOM shim using the regular script timeout.
        // The idle round trip below has its own latency budget.
        assert_eq!(worker.execute_script_direct("1+1").as_deref(), Ok("2"));
        let started = std::time::Instant::now();
        let value = worker.execute_automation_eval("1+2", None).expect("idle eval 完成");
        assert_eq!(value, "3");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "idle 往返须亚秒级（唤醒令牌生效），实际 {:?}",
            started.elapsed()
        );
    }

    /// t-g2b R4 核心序钉：气球臂执行期间提交的 automation eval 在臂结束后的分派环
    /// step-2（retained 之后、prio/普通通道之前）抢占执行——先于被 r2946 快照屏障
    /// 搁置的 prio 求值（pre-R4 同路径为 FIFO「b,p,a」）。p64 饿死面的结构性回归钉。
    #[test]
    fn automation_eval_preempts_barrier_stash() {
        let worker = RendererJsWorker::spawn(91);
        worker
            .execute_script_direct_bounded("", Duration::from_secs(5))
            .expect("置位载荷执行");
        let (busy_tx, busy_rx) = mpsc::channel();
        // B1 气球臂（普通通道）记录 'b' 并占住 worker（稠密循环 v8 ~1-2s）。
        worker
            .cmd_tx
            .send(JsWorkerCommand::Execute {
                script: "globalThis.__r4order='b';var s=0;for(var i=0;i<5e8;i++)s+=i;String(s)".to_string(),
                reply: busy_tx,
                seq: 0,
            })
            .expect("气球臂入队");
        std::thread::sleep(Duration::from_millis(120));
        // S1 快照滞留普通通道（气球臂之后）；prio 求值 1ms 有界等待挂起（屏障搁置面）。
        worker.set_dom_snapshot(
            "<html><body><div id=m>old</div></body></html>",
            "https://example.test/r4b",
        );
        let prio_rx = match worker.execute_script_priority_deferrable(
            "globalThis.__r4order+='p';globalThis.__r4order",
            Duration::from_millis(1),
        ) {
            Err(rx) => rx,
            other => panic!("气球臂期间 prio 求值应挂起，实际 {other:?}"),
        };
        // automation 求值（无快照，记录 'a'）——臂后 step-2 抢占执行。
        let auto_rx = match worker.execute_automation_eval_deferrable(
            "globalThis.__r4order+='a';globalThis.__r4order",
            None,
            Duration::from_millis(1),
        ) {
            Err(rx) => rx,
            other => panic!("气球臂期间 automation 求值应挂起，实际 {other:?}"),
        };
        let _ = busy_rx.recv_timeout(Duration::from_secs(35));
        let auto_value = auto_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("automation 求值须在臂后执行")
            .expect("automation 求值须成功");
        assert_eq!(
            auto_value, "ba",
            "automation 求值须先于被屏障搁置的 prio 求值执行（pre-R4 FIFO 为 bpa）"
        );
        let prio_value = prio_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("prio 求值须照常执行")
            .expect("prio 求值须成功");
        assert_eq!(prio_value, "bap", "prio 求值不被抢占丢弃，序为 b,a,p");
    }

    /// t-g2b 返修 fix-B 钉：take_snapshot_barrier R2 分支跳过的中间快照必须消费
    /// reply（与 SetDomSnapshot 臂 lazy-supersede 分支同语义 fix#21 回执义务）——
    /// set_dom_snapshot 有界等待方立即释放，不白等跑满 250ms 窗。
    #[test]
    fn snapshot_barrier_r2_skip_consumes_reply() {
        let (tx, rx) = mpsc::channel();
        let (mid_tx, mid_rx) = mpsc::channel();
        let (cut_tx, cut_rx) = mpsc::channel();
        // 中间快照（seq 1，带 reply）→ 切点快照（seq 2）→ 尾随命令；屏障 prio_seq=5
        // 越过两者，rposition 切点 = seq2 快照。
        tx.send(JsWorkerCommand::SetDomSnapshot {
            html: "<html><body><div id=m>mid</div></body></html>".to_string(),
            url: "https://example.test/r2mid".to_string(),
            external_css: std::sync::Arc::from(""),
            external_css_entries: std::sync::Arc::new(vec![]),
            reply: Some(mid_tx),
            seq: 1,
        })
        .expect("中间快照入队");
        tx.send(JsWorkerCommand::SetDomSnapshot {
            html: "<html><body><div id=m>cut</div></body></html>".to_string(),
            url: "https://example.test/r2cut".to_string(),
            external_css: std::sync::Arc::from(""),
            external_css_entries: std::sync::Arc::new(vec![]),
            reply: Some(cut_tx),
            seq: 2,
        })
        .expect("切点快照入队");
        tx.send(JsWorkerCommand::Execute {
            script: "1".to_string(),
            reply: mpsc::channel().0,
            seq: 3,
        })
        .expect("尾随命令入队");
        let (prefix, post) = take_snapshot_barrier(5, &rx, None);
        // R2 跳过的中间快照 reply 已同步消费（扫描期发送，不待任何应用）。
        mid_rx
            .recv_timeout(Duration::from_millis(200))
            .expect("R2 跳过的中间快照必须照发 reply（fix#21 回执义务）");
        // prefix 仅含切点快照（R1）；其 reply 未被扫描代发（由应用臂发送）。
        assert_eq!(prefix.len(), 1, "prefix 仅切点快照");
        assert!(
            matches!(prefix.front(), Some(JsWorkerCommand::SetDomSnapshot { seq: 2, .. })),
            "切点快照入 prefix"
        );
        assert!(cut_rx.try_recv().is_err(), "切点快照 reply 由应用臂发送，扫描不代发");
        // post 保持尾随命令原序（Execute seq3）。
        assert_eq!(post.len(), 1, "post 含切点后命令");
        assert!(
            matches!(post.front(), Some(JsWorkerCommand::Execute { seq: 3, .. })),
            "尾随命令原序入 post"
        );
    }

    /// t-g2b R4 lazy-supersede 钉：气球臂后 step-2 抢占的 eval#1 原子应用自身更新的
    /// 快照 S2（e2）并置代际标记；其后从普通通道出队的更旧滞留快照 S1（e1，提交序
    /// 更小）按 latest-wins 跳过应用——无标记时 S1 会以旧态覆盖新态，eval#2 将见 e1。
    #[test]
    fn automation_eval_lazy_supersede_skips_stale_snapshot() {
        let worker = RendererJsWorker::spawn(92);
        worker
            .execute_script_direct_bounded("", Duration::from_secs(5))
            .expect("置位载荷执行");
        let (busy_tx, busy_rx) = mpsc::channel();
        worker
            .cmd_tx
            .send(JsWorkerCommand::Execute {
                script: "var s=0;for(var i=0;i<5e8;i++)s+=i;String(s)".to_string(),
                reply: busy_tx,
                seq: 0,
            })
            .expect("气球臂入队");
        std::thread::sleep(Duration::from_millis(120));
        // S1（e1，提交序更小）滞留普通通道。
        worker.set_dom_snapshot(
            "<html><body><div id=m>e1</div></body></html>",
            "https://example.test/r4c1",
        );
        // eval#1 原子携带更新的快照 S2（e2）。
        let rx1 = match worker.execute_automation_eval_deferrable(
            "document.getElementById('m').textContent",
            Some(worker.automation_eval_snapshot(
                "<html><body><div id=m>e2</div></body></html>",
                "https://example.test/r4c2",
            )),
            Duration::from_millis(1),
        ) {
            Err(rx) => rx,
            other => panic!("气球臂期间应挂起，实际 {other:?}"),
        };
        let _ = busy_rx.recv_timeout(Duration::from_secs(35));
        let v1 = rx1
            .recv_timeout(Duration::from_secs(10))
            .expect("eval#1 须执行")
            .expect("eval#1 须成功");
        assert_eq!(v1, "e2", "eval#1 须见自身原子快照 S2（滞留的更旧 S1 不得先行应用）");
        let v2 = worker
            .execute_automation_eval("document.getElementById('m').textContent", None)
            .expect("eval#2 完成");
        assert_eq!(v2, "e2", "更旧滞留快照 S1 须被 latest-wins 跳过，终态保持 eval#1 的 e2");
    }

    /// t-g2b R4 复位语义钉：复位后快照+eval 跨通道成对与原子快照两条路径均正常；
    /// 气球臂期间挂起的 automation eval 在复位前后均不被丢弃（step-2 先于 prio 复位
    /// 出队，rx 必达不悬挂）。
    #[test]
    fn automation_eval_reset_semantics() {
        let worker = RendererJsWorker::spawn(93);
        worker
            .execute_script_direct_bounded("", Duration::from_secs(5))
            .expect("置位载荷执行");
        worker.reset_document_state();
        worker.set_dom_snapshot(
            "<html><body><div id=m>e1</div></body></html>",
            "https://example.test/r4d1",
        );
        let v1 = worker
            .execute_automation_eval("document.getElementById('m').textContent", None)
            .expect("复位后 eval 完成");
        assert_eq!(v1, "e1", "复位后快照+eval 跨通道成对语义保持");
        let v2 = worker
            .execute_automation_eval(
                "document.getElementById('m').textContent",
                Some(worker.automation_eval_snapshot(
                    "<html><body><div id=m>e2</div></body></html>",
                    "https://example.test/r4d2",
                )),
            )
            .expect("带快照 eval 完成");
        assert_eq!(v2, "e2", "带快照 eval 单臂内原子应用并执行");
        // 滞留 eval 必达：气球臂期间挂起的 eval 在复位提交后仍先于复位出队执行。
        let (busy_tx, busy_rx) = mpsc::channel();
        worker
            .cmd_tx
            .send(JsWorkerCommand::Execute {
                script: "var s=0;for(var i=0;i<5e8;i++)s+=i;String(s)".to_string(),
                reply: busy_tx,
                seq: 0,
            })
            .expect("气球臂入队");
        std::thread::sleep(Duration::from_millis(120));
        let rx = match worker.execute_automation_eval_deferrable(
            "globalThis.__r4d='kept';globalThis.__r4d",
            None,
            Duration::from_millis(1),
        ) {
            Err(rx) => rx,
            other => panic!("气球臂期间应挂起，实际 {other:?}"),
        };
        worker.reset_document_state();
        let _ = busy_rx.recv_timeout(Duration::from_secs(35));
        let value = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("滞留 eval 须送达（rx 必达不悬挂）")
            .expect("滞留 eval 须成功");
        assert_eq!(value, "kept");
    }

    /// t2-pb1 fix#20 断言级回归：复位清队的滞留配置命令须跨复位保留并生效、复位后
    /// worker 须继续服务后续命令（修复前排空循环内向同通道重排队自馈送——Reset 时
    /// cmd_rx 含后续命令即 100% CPU 自旋，Shutdown 永不处理，join 挂死由包裹器杀树
    /// 才暴露；本测试给出断言级证据而非挂死形态）。
    #[test]
    fn reset_purge_retains_config_commands_and_worker_keeps_serving() {
        let mut worker = RendererJsWorker::spawn(76);
        // T9 返修（TV-F1）：前置一次经置位入口的载荷——下方裸 cmd_tx 长臂与
        // set_viewport_hint 均不置位 `document_started`，缺此前置时复位走首文档跳过臂、
        // 滞留配置跨复位存活场景空转。
        worker
            .execute_script_direct_bounded("", Duration::from_secs(5))
            .expect("置位载荷执行");
        let (busy_tx, busy_rx) = mpsc::channel();
        // 长臂占住 worker。
        worker
            .cmd_tx
            .send(JsWorkerCommand::Execute {
                script: "var until = Date.now() + 2000; while (Date.now() < until) {} 'done'".to_string(),
                reply: busy_tx,
                seq: 0,
            })
            .expect("长臂入队");
        std::thread::sleep(std::time::Duration::from_millis(120));
        // 配置命令（视口提示）滞留普通队列——跨复位存活。
        worker.set_viewport_hint(1000, 700);
        worker.reset_document_state();
        // 复位后 worker 继续服务：快照换代使滞留视口提示生效（shim 缺省 1280x800 失配校正）。
        worker.set_dom_snapshot("<html><body></body></html>", "https://example.test/");
        // Wall time keeps the in-flight window comparable across V8 and QuickJS.
        // The longer reply bound still detects a worker stalled by reset.
        let value = worker
            .execute_script_direct_bounded("String(globalThis.innerWidth)", Duration::from_secs(30))
            .expect("复位后 worker 须继续服务");
        assert_eq!(value, "1000", "滞留配置命令（视口提示）须跨复位保留并生效");
        worker.shutdown();
        let _ = busy_rx.recv_timeout(Duration::from_secs(35));
    }

    /// t2-pb1 T3（首轮测试有效性审查缺口，2026-10-02）：`__zwHostDynamicScripts`
    /// bootstrap 旗标黑盒钉——spawn 后置位（R387b shim 页面 fetch 让位 renderer 宿主
    /// 通路，part04 分支 gate 读取）；ResetDocumentState 重建 sandbox 后须重臂（缺此
    /// 重臂则首个导航后动态脚本双执行/双事件回归）。置位语义本身由 engine
    /// r387b2_host_dynamic_scripts_bootstrap_flag_skips_shim_fetch 钉。
    #[test]
    fn host_dynamic_scripts_flag_set_at_bootstrap_and_rearmed_after_reset() {
        let mut worker = RendererJsWorker::spawn(77);
        let value = worker
            .execute_script_direct_bounded(
                "String(globalThis.__zwHostDynamicScripts === true)",
                Duration::from_secs(5),
            )
            .expect("bootstrap 后 worker 可执行");
        assert_eq!(value, "true", "bootstrap 须置位 __zwHostDynamicScripts");
        worker.reset_document_state();
        let value = worker
            .execute_script_direct_bounded(
                "String(globalThis.__zwHostDynamicScripts === true)",
                Duration::from_secs(5),
            )
            .expect("复位后 worker 可执行");
        assert_eq!(value, "true", "复位重建 sandbox 后须重臂旗标");
        worker.shutdown();
    }

    // slice37（NPO 收口）：renderer 腿（真实快照臂路径，同一份 shim JS）named access
    // 语义钉，按 shim 自身引擎分叉（`__zwNPO.wired`——part05 接线处 FIXME 申报）分支：
    // wired（V8/Chrome 语义）= NPO 面——①named prop 不在 globalThis own（hasOwnProperty
    // 假）而 gsp 描述符 {w:true,e:false,c:true}；②gPN(npo) 不含 named prop；③window 级
    // delete 再读复活（slice36 FIXME ⑥ 收口面）；quickjs（不接链）= slice36 安装面——
    // globalThis own 非可枚举数据属性、delete 即清除（引擎 C 层 get_property 短路，
    // 如实申报）。共用面：for-in 可枚举守恒 + 换代快照回收重装。Chrome 154 对照：
    // diag/evidence/slice37/repro/。
    #[test]
    fn renderer_js_worker_npo_faces_s37() {
        let mut worker = RendererJsWorker::spawn(78);
        worker.set_dom_snapshot("<html><body><img name='s37r'></body></html>", "https://example.test/");
        let wired = worker
            .execute_script_direct("String(globalThis.__zwNPO && globalThis.__zwNPO.wired === true)")
            .unwrap()
            == "true";
        if wired {
            assert_eq!(
                worker
                    .execute_script_direct("String(Object.prototype.hasOwnProperty.call(globalThis, 's37r'))")
                    .unwrap(),
                "false",
                "named prop 不在 globalThis own（NPO 化本量）"
            );
            assert_eq!(
                worker
                    .execute_script_direct(
                        "var gsp=Object.getPrototypeOf(Object.getPrototypeOf(window));\
                         var d=Object.getOwnPropertyDescriptor(gsp,'s37r');\
                         String(d && d.writable===true && d.enumerable===false && d.configurable===true)"
                    )
                    .unwrap(),
                "true",
                "NPO gsp 描述符 writable/!enumerable/configurable（WebIDL §3.7.4.1）"
            );
            assert_eq!(
                worker
                    .execute_script_direct(
                        "var gsp=Object.getPrototypeOf(Object.getPrototypeOf(window));\
                         String(Object.getOwnPropertyNames(gsp).indexOf('s37r')===-1 && gsp.hasOwnProperty('s37r'))"
                    )
                    .unwrap(),
                "true",
                "gPN 不含 named prop 而 hasOwnProperty 真（Chrome 同款并存面）"
            );
            assert_eq!(
                worker
                    .execute_script_direct("delete window.s37r; String(window.s37r && window.s37r.nodeType === 1)")
                    .unwrap(),
                "true",
                "window 级 delete 后再读复活（FIXME ⑥ 收口，Chrome 同款）"
            );
        } else {
            // quickjs（引擎分叉申报）：slice36 安装面——own 非可枚举数据属性在位，
            // window 级 delete 命中 own 即清除（再读 undefined，无复活——NPO 层缺席）。
            assert_eq!(
                worker
                    .execute_script_direct(
                        "var d=Object.getOwnPropertyDescriptor(globalThis,'s37r');\
                         String(!!d && d.writable===true && d.enumerable===false && d.configurable===true && d.value.nodeType===1)"
                    )
                    .unwrap(),
                "true",
                "quickjs 安装面：globalThis own 非可枚举数据属性=元素（slice36 口径）"
            );
            assert_eq!(
                worker
                    .execute_script_direct("delete window.s37r; String(window.s37r === undefined)")
                    .unwrap(),
                "true",
                "quickjs：window 级 delete 命中 own 清除（slice36 口径，无 NPO 复活面）"
            );
        }
        assert_eq!(
            worker
                .execute_script_direct(
                    "String(typeof window.s37r === 'undefined' || (window.s37r && window.s37r.nodeType === 1))"
                )
                .unwrap(),
            "true",
            "named access 取值面在位（双腿：NPO 值/own 数据属性）"
        );
        assert_eq!(
            worker
                .execute_script_direct(
                    "var bad=[]; for (var k in window) { if (k==='s37r'||k==='__zwNPO'||k==='__zwNAGet'||k==='__zwNADelete'||k==='__zwNAOwnKeys') bad.push(k); } String(bad.join(','))"
                )
                .unwrap(),
            "",
            "for-in(window) 不暴露 named prop 与 NPO 内部全局（可枚举守恒）"
        );
        // 换代：同名换新元素——wired 走 NPO backing 重装 + 回收链路；quickjs 走
        // slice36 own 重装（快照换代同款，双腿同 JS 臂）。
        worker.set_dom_snapshot(
            "<html><body><img name='s37r' id='s37r2'></body></html>",
            "https://example.test/",
        );
        assert_eq!(
            worker
                .execute_script_direct(
                    "String(window.s37r && window.s37r.nodeType === 1 && window.s37r.id === 's37r2')"
                )
                .unwrap(),
            "true",
            "换代后 named prop 重装为新元素（回收链路双腿不失效）"
        );
        worker.shutdown();
    }

    /// T13 R1 TV-F4 调度门钉（js_worker 面）：Reset 臂不得同步 trim——复位臂内若
    /// 回退为首帧 trim（绕过延迟调度）本测即红（计数 >0）。先执行脚本造堆再复位，
    /// 留足复位臂处理时间后校验计数不变；`ZEROWEB_NAV_TRIM=0` 关断面由 fire 臂
    /// 的 env 门分支保证（调度器整体不布防，token 缺失为日志断言面）。
    #[test]
    fn reset_arm_does_not_trim_synchronously() {
        let _guard = crate::mem_reclaim::test_trim_lock();
        let mut worker = RendererJsWorker::spawn(6140);
        let warm = worker
            .execute_script_direct_bounded(
                "Array.from({length: 4096}, (_, i) => i).join(',').length > 0;",
                Duration::from_secs(5),
            )
            .expect("warmup execute failed");
        assert_eq!(warm, "true");
        let before = crate::mem_reclaim::test_trim_count();
        worker.reset_document_state();
        // 复位臂在普通 FIFO 通道串行处理；空闲 worker 上毫秒级完成，300ms 余量后
        // 计数必须不变（同步 trim 回退即在此窗内现形）。
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(
            crate::mem_reclaim::test_trim_count(),
            before,
            "Reset 臂出现了同步 trim——延迟调度门被绕过（TV-F4）"
        );
        worker.shutdown();
    }

    /// T13 R1 TV-F4 调度门钉（js_worker 面）：`DeferredReclaim` 臂必须执行 trim
    /// （gens 载荷面）与 S3 通知——移除该臂或延迟调度整体缺失时本测红（计数不增）。
    /// 先造堆再投递，300ms 余量后计数必须 +≥1。
    #[test]
    fn deferred_reclaim_arm_executes_trim() {
        let _guard = crate::mem_reclaim::test_trim_lock();
        let mut worker = RendererJsWorker::spawn(6139);
        let warm = worker
            .execute_script_direct_bounded(
                "Array.from({length: 4096}, (_, i) => i).join(',').length > 0;",
                Duration::from_secs(5),
            )
            .expect("warmup execute failed");
        assert_eq!(warm, "true");
        let before = crate::mem_reclaim::test_trim_count();
        worker
            .submit_deferred_reclaim(2)
            .expect("deferred reclaim submit failed");
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            crate::mem_reclaim::test_trim_count() > before,
            "DeferredReclaim 臂未执行 trim——延迟回收执行面缺失（TV-F4）"
        );
        worker.shutdown();
    }
}
