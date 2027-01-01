//! IPC 消息类型定义。

use serde::{Deserialize, Serialize};

/// IPC 消息 — 浏览器进程与渲染进程之间的通信协议。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcMessage {
    /// 消息 ID（用于匹配请求/响应）。
    pub id: u64,
    /// 消息类型。
    pub kind: IpcMessageKind,
}

/// IPC 消息类型。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IpcMessageKind {
    // ── 导航命令（浏览器→渲染）──
    /// 加载 URL。
    Navigate(NavigateParams),
    /// 后退。
    GoBack,
    /// 前进。
    GoForward,
    /// 停止加载。
    StopLoading,
    /// 重新加载。
    Reload,
    /// 直接加载 HTML（浏览器→渲染，zero:// 等内联页面）。
    LoadHtml(LoadHtmlParams),
    /// 调整视口（浏览器→渲染）。
    SetViewport(SetViewportParams),
    /// 更新颜色方案（浏览器→渲染）。
    SetColorScheme(SetColorSchemeParams),
    /// 更新渲染媒体类型（浏览器→渲染，DC-12 @media print；R1993）。
    SetMediaType(SetMediaTypeParams),
    /// 更新用户打印页面设置（浏览器→渲染，T61 打印预览设置面板）。
    SetPrintPageSetup(SetPrintPageSetupParams),
    /// 更新页面 JavaScript 执行策略；不影响用户代理默认动作。
    SetJavascriptEnabled(bool),
    /// CDP `Page.addScriptToEvaluateOnNewDocument` 预注入脚本登记（浏览器→渲染）。
    ///
    /// renderer 持久存储（整体替换），此后每个新文档在**页面脚本执行前**执行全部
    /// 已登记脚本（Chromium 语义：文档创建时求值，早于任何页面脚本）。
    PreDocumentScripts(PreDocumentScriptsParams),
    /// 更新页面绘制帧的 Browser IPC 发布模式。
    SetFramePublishMode(FramePublishMode),
    /// 请求 renderer 立即从当前页面状态重新发布一帧。
    RequestFrame,

    // ── 页面事件（渲染→浏览器）──
    /// 页面标题变更。
    TitleChanged(String),
    /// URL 变更。
    UrlChanged(String),
    /// 页面加载完成。
    LoadComplete,
    /// DOM 解析与样式应用完成（HTML spec DCL 语义：文档可交互，图片/字体等
    /// 子资源可继续加载）。headless 自动化按此语义返回 Page.navigate，
    /// https://html.spec.whatwg.org/multipage/#the-end
    DomContentLoaded {
        /// 导航世代，用于丢弃上一文档的进度信号。
        navigation_epoch: u64,
        /// 当前文档中已解析的直接 iframe 数量。
        iframe_count: u32,
    },
    /// 页面加载失败。
    LoadFailed(String),
    /// 页面绘制快照（渲染→浏览器）。
    ///
    /// 装箱以缩小枚举体积（`PaintSnapshotParams` 含 10+ Vec 字段，
    /// 否则 `IpcMessageKind` 每个值都背上快照栈体积）。serde 透明，不影响 IPC 线格式。
    ViewPainted(Box<crate::paint_snapshot::PaintSnapshotParams>),
    /// 图片像素批量传输（渲染→浏览器→compositor）。
    ///
    /// 帧内 `image_payloads` 总量超过 `MAX_PAINT_IMAGE_BATCH_BYTES` 时，像素拆为
    /// 多个批消息经 regular FIFO（不被 latest-wins 替换）**先于帧**发送，帧本体仅
    /// 携带 key 引用；浏览器按 key 注入 ImageCache，与帧内携带等效。批与帧同
    /// navigation_epoch，过期批随帧一起失效。
    ImagePayloadBatch {
        /// 批目标 surface（compositor 发布模式必填；浏览器据此中继给 compositor
        /// 进程，由其在帧到达时按 epoch 注入 surface 缓存。Legacy 发布为 None）。
        surface_id: Option<u64>,
        /// 批所属导航世代（与目标帧一致，过期批被浏览器丢弃）。
        navigation_epoch: u64,
        /// 本批图片像素负载。
        payloads: Vec<crate::paint_snapshot::IpcImagePayload>,
    },
    /// 链接命中测试（浏览器→渲染）。
    HitTestLink(HitTestLinkParams),
    /// 链接命中测试结果（渲染→浏览器）。
    HitTestLinkResult(HitTestLinkResultParams),
    /// 元素命中测试（浏览器→渲染）。
    HitTestElement(HitTestLinkParams),
    /// 元素命中测试结果（渲染→浏览器）。
    HitTestElementResult(HitTestElementResultParams),
    /// 图片命中测试（浏览器→渲染）。
    HitTestImage(HitTestLinkParams),
    /// 图片命中测试结果（渲染→浏览器）。
    HitTestImageResult(HitTestLinkResultParams),
    /// DOM 事件派发（浏览器→渲染，同步响应）。
    DispatchDomEvent(DispatchDomEventParams),
    /// DOM 事件派发结果（渲染→浏览器）。
    DispatchDomEventResult(DispatchDomEventResultParams),
    /// 拖放输入（浏览器→渲染，dnd-compat M3；回执 `DragInputResult`）。
    DragInput(DragInputParams),
    /// 拖放输入回执（渲染→浏览器）。
    DragInputResult(DragInputResultParams),
    /// 指针锁定输入（浏览器→渲染，pointerlock-compat M3 s3；锁定态宿主指针改道
    /// 锁目标——无回执，ImeEvent 同款 fire-and-forget）。
    PointerLockInput(PointerLockInputParams),
    /// 指针锁定镜像跃迁回执（渲染→浏览器；转发门/Esc 分支判据——s4 消费，
    /// Commit 3 仅排队。tab_id 不内嵌——renderer 无 tab 身份，通道关联同
    /// FocusOwnerChanged 先例）。
    PointerLockChanged(PointerLockChangedParams),

    // ── 网络请求（渲染→浏览器→网络）──
    /// 发起网络请求。
    FetchRequest(FetchParams),
    /// 网络响应。
    FetchResponse(FetchResponseParams),

    // ── 图像解码（渲染→image-decoder 进程）──
    /// 解码请求（D1：PNG/JPEG/WebP 在独立进程解码，隔离编解码器漏洞）。
    ImageDecodeRequest(ImageDecodeParams),
    /// 解码结果。
    ImageDecodeResult(ImageDecodeResultParams),

    // ── 合成（渲染→compositor 进程，C2）──
    /// 帧提交（图元快照 → 合成器进程，BackingStore 双缓冲管理）。
    CompositorFrame {
        /// 页面 surface 的稳定标识。
        surface_id: u64,
        /// 提交帧所属的导航世代。
        navigation_epoch: u64,
        /// renderer 为该 surface 生成的单调帧序号。
        frame_id: u64,
        /// 页面绘制快照。
        paint: Box<crate::paint_snapshot::PaintSnapshotParams>,
    },
    /// 帧已合成确认（合成器 → 渲染）。
    CompositorFrameResult {
        /// 页面 surface 的稳定标识。
        surface_id: u64,
        /// 已合成帧所属的导航世代。
        navigation_epoch: u64,
        /// 已合成的 renderer 帧序号。
        frame_id: u64,
    },
    /// 拉取最新已合成帧（显示消费方 → 合成器）。
    GetCompositorFrame {
        /// 待读取页面 surface 的稳定标识。
        surface_id: u64,
        /// 显示消费方当前接受的导航世代。
        navigation_epoch: u64,
        /// 显示消费方当前已知的帧序号。
        frame_id: u64,
    },
    /// 释放指定页面 surface 的 backing store。
    ReleaseCompositorSurface {
        /// 待释放页面 surface 的稳定标识。
        surface_id: u64,
    },
    /// Browser → compositor：更新 surface 滚动偏移（RFC 4.2 异步滚动切片）。
    CompositorSetScroll {
        /// 页面 surface 的稳定标识。
        surface_id: u64,
        /// 水平滚动偏移（CSS 像素）。
        scroll_x: f32,
        /// 垂直滚动偏移（CSS 像素）。
        scroll_y: f32,
    },
    /// Browser → compositor：注册 Chrome UI 层 surface 元数据（RFC 4.4 切片）。
    CompositorRegisterUiSurface(crate::compositor_types::CompositorUiSurfaceInfo),
    /// Browser → compositor：登记最终窗口 surface（RFC 4.4-S4 Viz 所有权）。
    CompositorRegisterWindowSurface(crate::compositor_types::CompositorWindowSurfaceInfo),
    /// Browser → compositor：提交 Chrome UI 层位图（RFC 4.4-S2）。
    CompositorUiFrame {
        /// UI surface 的稳定标识。
        surface_id: u64,
        /// 宽度（像素）。
        width: u32,
        /// 高度（像素）。
        height: u32,
        /// RGBA 像素（shm 传输时为空）。
        rgba: Vec<u8>,
        /// POSIX shm buffer 名（不含 `zeroweb-cmp-` 前缀）。
        #[serde(default)]
        shm_name: Option<String>,
    },
    /// 拉取 UI surface 最新位图（显示消费方 → 合成器）。
    GetCompositorUiFrame {
        /// UI surface 的稳定标识。
        surface_id: u64,
    },
    /// 拉取 page+UI 合成 present 帧（RFC 4.4-S3 Viz present 切片）。
    GetCompositorPresentFrame {
        /// 输出宽度（像素）。
        width: u32,
        /// 输出高度（像素）。
        height: u32,
        /// 页面内容区原点 x（像素，相对窗口左上角）。
        #[serde(default)]
        page_x: u32,
        /// 页面内容区原点 y（像素，相对窗口左上角）。
        #[serde(default)]
        page_y: u32,
        /// 页面 surface 标识。
        page_surface_id: u64,
        /// UI surface 标识。
        ui_surface_id: u64,
    },
    /// 已合成帧数据（合成器 → 显示消费方）：front 缓冲像素。
    ///
    /// 默认内联 `rgba`；Linux shm 传输（默认开）时 `shm_name` 非空且 `rgba` 为空，
    /// 像素在 `/dev/shm/zeroweb-cmp-{shm_name}`（RFC 4.3 S1）。
    CompositorFrameData {
        /// 页面 surface 的稳定标识。
        surface_id: u64,
        /// front 缓冲所属的导航世代。
        navigation_epoch: u64,
        /// front 缓冲的 renderer 帧序号（无帧时为 0）。
        frame_id: u64,
        /// 宽度（像素）。
        width: u32,
        /// 高度（像素）。
        height: u32,
        /// RGBA 像素（width × height × 4；shm 传输时为空）。
        rgba: Vec<u8>,
        /// POSIX shm buffer 名（不含 `zeroweb-cmp-` 前缀）；None = 内联 `rgba`。
        #[serde(default)]
        shm_name: Option<String>,
        /// compositor 侧记录的水平滚动偏移（RFC 4.2；Browser 可选消费）。
        #[serde(default)]
        scroll_x: f32,
        /// compositor 侧记录的垂直滚动偏移（RFC 4.2；Browser 可选消费）。
        #[serde(default)]
        scroll_y: f32,
        /// GPU shared image 描述符（RFC 4.3-S2+）。
        #[serde(default)]
        gpu_image: Option<crate::compositor_types::GpuSharedImageDescriptor>,
        /// present 帧是否为 compositor 权威输出（RFC 4.4-S4）。
        #[serde(default)]
        present_authoritative: bool,
        /// M2-S1c（compositor-animation-continuity）：该 surface 是否仍有未完成的
        /// 可合成动画（flag 关/无声明/全部结束为 false）。浏览器据此保持 Get 轮询
        /// 节奏（S1d）；旧 peer 反序列化缺省 false，行为不变。
        #[serde(default)]
        animations_active: bool,
    },

    // ── 存储请求（渲染→浏览器→存储）──
    /// localStorage/sessionStorage 操作。
    StorageOp(StorageOpParams),

    // ── 输入事件（浏览器→渲染）──
    /// 鼠标事件。
    MouseEvent(MouseEventParams),
    /// 键盘事件。
    KeyboardEvent(KeyboardEventParams),
    /// 输入法合成事件。
    ImeEvent(ImeEventParams),
    /// 滚动事件。
    ScrollEvent(ScrollEventParams),

    // ── 进程管理 ──
    /// 进程心跳。
    Heartbeat,
    /// 进程崩溃通知。
    CrashNotification(String),

    // ── 通用响应 ──
    /// 成功响应。
    Ok,
    /// 错误响应。
    Error(String),

    // ── 焦点生命周期（渲染→浏览器）──
    // 纪律：bincode 1 按变体声明位置编码判别值，新变体只能 append 在本枚举**末尾**，
    // 严禁插入中间（否则跨版本 peer 静默错位，见审查 R3254-L6）。
    /// 页面焦点所有者变更（R3254-H1：同步 browser 的 event_targets / 文本控件守卫）。
    FocusOwnerChanged(FocusChangeInfo),
    /// 自动化请求（WebDriver/testdriver → live renderer）。
    AutomationRequest(AutomationRequest),
    /// 自动化响应（live renderer → WebDriver/testdriver）。
    AutomationResponse(AutomationResponse),
    /// IndexedDB 请求（renderer → browser storage owner）。
    IndexedDbRequest(IndexedDbRequestParams),
    /// IndexedDB 响应（browser storage owner → renderer）。
    IndexedDbResponse(IndexedDbResponseParams),
    /// 页面导航开始（renderer → browser storage-key authority）。
    NavigationStarted(NavigationStartedParams),
    /// 渲染端请求浏览器装载页面（zero:// GET 转交；T62-D1 返修）。
    TabNavigateRequest(TabNavigateRequestParams),
    /// 页面 history 遍历请求（renderer → browser；T5/P10——shim 本地栈越界的
    /// `history.back()/forward()/go(delta)` 移交宿主 shell 栈提交遍历）。
    ///
    /// `delta` 为遍历步长（back=-1、forward=+1、go(n)=n）；越界由宿主 shell 判界，
    /// 不可达时静默 no-op（R3004）。
    HistoryTraverse {
        /// 遍历步长（相对当前条目）。
        delta: i32,
    },
    /// 页面导航提交（renderer → browser storage-key authority）。
    NavigationCommitted(NavigationCommittedParams),
    /// IndexedDB connection 的 versionchange 通知（browser → renderer）。
    IndexedDbConnectionEvent(IndexedDbConnectionEventParams),
    /// IndexedDB connection event 已在 JS owner 执行（renderer → browser）。
    IndexedDbConnectionEventAck(IndexedDbConnectionEventAckParams),
    /// Service Worker 请求（renderer → browser owner）。
    ServiceWorkerRequest(ServiceWorkerRequestParams),
    /// Service Worker 响应（browser owner → renderer）。
    ServiceWorkerResponse(ServiceWorkerResponseParams),
    /// Service Worker runtime 托管命令（browser owner → renderer；脚本求值在
    /// renderer 进程执行，browser 主进程不链接 JS 引擎）。
    ServiceWorkerHostCommand(ServiceWorkerHostCommandParams),
    /// Service Worker runtime 事件（renderer → browser owner）。
    ServiceWorkerHostEvent(ServiceWorkerHostEventParams),

    /// 页面 console 输出（renderer → headless CDP 会话；`Runtime.consoleAPICalled` 事件源，
    /// cdp-protocol S11 value-only 面）。
    ConsoleLog(crate::message::ConsoleLogParams),
    /// 未捕获脚本错误（renderer → browser；headless 映射 `Runtime.exceptionThrown`，P3）。
    ScriptError(crate::message::ScriptErrorParams),
    /// 页面 fetch 观测（renderer → headless CDP 会话；`Network.requestWillBeSent`/
    /// `responseReceived`/`loadingFinished` 事件源，cdp-protocol S14）。
    FetchObserved(crate::message::FetchObservedParams),
    /// document.write 写周期落定（renderer → headless CDP 会话；`Page.loadEventFired`
    /// 生命周期重发事件源，cdp-protocol S16——PW page.setContent 在 console tag 后等待
    /// 新 load 生命周期）。
    DocumentWriteSettled(crate::message::DocumentWriteSettledParams),
    /// 合成器动画声明全集（renderer → compositor；M2-S1 最新生效：每 (surface, epoch)
    /// 以 generation 单调替换，旧代际丢弃。契约见 `crate::animation` 模块文档与
    /// goal 切片 RFC；`ZW_COMPOSITOR_ANIMATIONS` 关闭时不发送）。
    CompositorAnimationState(crate::animation::CompositorAnimationStateParams),
    /// 合成动画全部落定通知（browser → renderer；M2-S2b）——browser 侧
    /// `compositor_animations_active` 真→假翻转时（最新采纳帧应答报告无活跃动画）
    /// 发出，renderer 据此对活跃声明集做惰性终结复查并派发 `animationend`（恰一次，
    /// 幂等——无新终结时空回）。flag 关闭时 `animations_active` 恒假、无翻转、无消息
    /// （S2 FR-9）。追加于枚举末尾（bincode 判别值按声明序，protocol 纪律 FR-11）。
    NotifyAnimationsSettled,

    // ── Worker canvas patch（renderer worker 线程 → browser → compositor；M3-S1c）──
    // 三消息族（RFC `m3-slice-worker-canvas.md` §2.3）：worker 数据面经 SharedWriter
    // 直写 stdout（主线程阻塞期仍通——DC-4 (a) 结构性保证），browser 独立排队中继，
    // compositor 贴到注册矩形（冻结期基线帧之上）。fire-and-forget，compositor 静默
    // 消费不回执（声明中继同款——任何回执都会被判响应 id 错位断链）。
    // `ZW_WORKER_CANVAS_PATCH` 关闭时不发送。追加于枚举末尾（bincode 判别值按声明序，
    // protocol 纪律 FR-11；Android 通配安全）。
    /// patch 注册：登记贴片目标矩形（元素布局 rect，文档空间 CSS px）。矩形以注册
    /// 时刻为锚（冻结期布局恒定，M1 前提）；epoch 沿用注册时刻值，后续 Update/Destroy
    /// 同值（stale epoch 由 compositor 丢弃）。
    CompositorPatchRegister {
        /// 页面 surface 的稳定标识。
        surface_id: u64,
        /// 注册所属导航世代（换代清理语义同动画声明）。
        navigation_epoch: u64,
        /// patch 标识（shim `_zwXferKey` 序号——`transferControlToOffscreen` 一次一键）。
        patch_id: u64,
        /// 目标矩形：x（文档空间 CSS px）。
        x: f32,
        /// 目标矩形：y。
        y: f32,
        /// 目标矩形：宽。
        width: f32,
        /// 目标矩形：高。
        height: f32,
    },
    /// patch 位图更新：同 (surface, patch) 键最新生效（RGBA8 直传）。帧原子性契约：
    /// 发送侧单次锁持有内写完整帧（SharedWriter flush 语义），禁止跨锁分段——否则与
    /// 发布线程并发交错撕帧。
    CompositorPatchUpdate {
        /// 页面 surface 的稳定标识。
        surface_id: u64,
        /// 所属导航世代（与注册一致；stale 丢弃）。
        navigation_epoch: u64,
        /// patch 标识。
        patch_id: u64,
        /// 位图宽（像素）。
        width: u32,
        /// 位图高（像素）。
        height: u32,
        /// RGBA 像素（width × height × 4）。
        rgba: Vec<u8>,
    },
    /// patch 撤除（worker terminate/close）：compositor patch 转 detached——定格最后
    /// 位图、拒绝后续 Update（HTML spec canvas 保留位图语义）；导航换代/Release 随清。
    CompositorPatchDestroy {
        /// 页面 surface 的稳定标识。
        surface_id: u64,
        /// 所属导航世代（与注册一致）。
        navigation_epoch: u64,
        /// patch 标识。
        patch_id: u64,
    },
    /// 页面可见性差分通知（browser → renderer；后台资源生命周期 M3）。browser poll
    /// 前后台 tab 差分时发送，renderer 更新 `document.hidden`/`visibilityState` 并派发
    /// `visibilitychange`（HTML `Page visibility` API 的宿主驱动面；页面隐藏时 rAF 泵
    /// 门控停止泵帧）。追加于枚举末尾（bincode 判别值按声明序，protocol 纪律 FR-11）。
    SetVisibility(crate::message::SetVisibilityParams),

    // ── 媒体 host（renderer ↔ media-host 独立进程；方案 C C1 批次）──
    // wire format 契约见 `crate::media` 模块文档（IF-001~006）；载荷类型同域。
    // 全族追加于枚举末尾（bincode 判别值按声明序，protocol 纪律 FR-11）。
    /// 登记媒体源（renderer → host；超单源上限 → `MediaError{QuotaExceeded}`）。
    MediaRegisterSource(crate::media::MediaRegisterSourceParams),
    /// 源字节流分片（renderer → host；回执 `MediaDataAck`）。
    MediaDataChunk(crate::media::MediaDataChunkParams),
    /// 起播/重播（renderer → host；响应状态/错误面）。
    MediaPlay(crate::media::MediaPlayParams),
    /// 暂停（renderer → host）。
    MediaPause(crate::media::MediaPauseParams),
    /// 精确 seek（renderer → host；`MediaSeekResult{request_id}` 配对）。
    MediaSeek(crate::media::MediaSeekParams),
    /// 释放源（renderer → host；fire-and-forget）。
    MediaReleaseSource(crate::media::MediaReleaseSourceParams),
    /// 优雅退出（renderer → host；host 对 stdin EOF 亦自行退出）。
    MediaShutdown,
    /// 设置播放速率（renderer → host）。
    MediaSetRate(crate::media::MediaSetRateParams),
    /// 设置循环（renderer → host）。
    MediaSetLoop(crate::media::MediaSetLoopParams),
    /// 设置增益/静音（renderer → host）。
    MediaSetGain(crate::media::MediaSetGainParams),
    /// 握手（host → renderer；连接后首发，版本/能力校验）。
    MediaReady(crate::media::MediaReadyParams),
    /// 源就绪（host → renderer）。
    MediaSourceReady(crate::media::MediaSourceReadyParams),
    /// 数据回执（host → renderer；按 seq 累积确认）。
    MediaDataAck(crate::media::MediaDataAckParams),
    /// 状态/时钟推送（host → renderer；epoch 代际纪律）。
    MediaStateUpdate(crate::media::MediaStateUpdateParams),
    /// seek 结果（host → renderer）。
    MediaSeekResult(crate::media::MediaSeekResultParams),
    /// 解码帧（host → renderer；shm/内联双路径）。
    MediaFrame(crate::media::MediaFrameParams),
    /// 媒体错误（host → renderer）。
    MediaError(crate::media::MediaErrorParams),
    /// 清空 renderer 进程本地 HTTP Cookie jar（浏览器 → 渲染；renderer-trust-boundary：
    /// `zero://settings/clear/cookies` 等清理点与 browser 权威 jar 同步，防已清除
    /// cookie 继续附着 renderer 侧 WS 握手）。
    ClearHttpCookies,
}

/// 页面可见性差分通知参数（浏览器→渲染）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SetVisibilityParams {
    /// true = 页面隐藏（tab 切到后台）；false = 恢复可见。
    pub hidden: bool,
}

/// 焦点变更信息（渲染→浏览器）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FocusChangeInfo {
    /// 新焦点所有者稳定选择器；None 表示失焦（blur）。
    pub selector: Option<String>,
    /// 焦点是否在可编辑文本控件（input 文本类 / textarea）——browser 侧滚动守卫用。
    pub text_input: bool,
}

/// 自动化请求。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutomationRequest {
    /// 要在 live renderer owner 上执行的操作。
    pub operation: AutomationOperation,
}

/// 自动化操作。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AutomationOperation {
    /// 在当前 live document 中定位第一个元素。
    FindElement {
        /// 定位策略。
        using: AutomationLocatorStrategy,
        /// 定位值。
        value: String,
    },
    /// 在当前 live document 中定位全部匹配元素（W3C Find Elements）。
    FindElements {
        /// 定位策略。
        using: AutomationLocatorStrategy,
        /// 定位值。
        value: String,
    },
    /// 从已有元素（`in_shadow=false`）或该元素宿主下的 shadow root
    /// （`in_shadow=true`）查找单个元素。
    FindElementFrom {
        /// 起始元素或 shadow root 宿主元素引用。
        root: AutomationElementRef,
        /// 是否在 root 元素的 shadow root 内查找。
        in_shadow: bool,
        /// 定位策略。
        using: AutomationLocatorStrategy,
        /// 定位值。
        value: String,
    },
    /// 从已有元素 / shadow root 查找全部匹配元素。
    FindElementsFrom {
        /// 起始元素或 shadow root 宿主元素引用。
        root: AutomationElementRef,
        /// 是否在 root 元素的 shadow root 内查找。
        in_shadow: bool,
        /// 定位策略。
        using: AutomationLocatorStrategy,
        /// 定位值。
        value: String,
    },
    /// 激活一个已定位元素。
    ElementClick {
        /// 带文档作用域的元素引用。
        element: AutomationElementRef,
    },
    /// 向一个已定位元素发送文本或特殊键。
    SendKeys {
        /// 带文档作用域的元素引用。
        element: AutomationElementRef,
        /// 按顺序执行的键序列。
        keys: Vec<AutomationKey>,
    },
    /// 查询已定位元素的状态（W3C 元素状态族：text/rect/enabled/selected/attribute/
    /// property/css value）。状态查询在 renderer 侧按唯一选择器经页面脚本上下文求值，
    /// 结果为 JSON 兼容 AutomationValue。
    ElementState {
        /// 带文档作用域的元素引用。
        element: AutomationElementRef,
        /// 要查询的状态项。
        query: AutomationStateQuery,
    },
    /// 清空可编辑/可勾选元素的值（W3C Element Clear）。
    ElementClear {
        /// 带文档作用域的元素引用。
        element: AutomationElementRef,
    },
    /// 查询当前焦点元素。
    GetActiveElement,
    /// 在当前页面脚本上下文执行同步脚本。
    ExecuteScript {
        /// 脚本源码。
        script: String,
        /// 传给脚本的 JSON 兼容参数。
        arguments: Vec<AutomationValue>,
    },
    /// 在页面脚本上下文执行表达式，并把对象/函数结果保留在 renderer 注册表中，
    /// 以 [`AutomationValue::Handle`] 引用返回（CDP `Runtime.evaluate` 的
    /// `returnByValue:false` 语义）。
    ///
    /// https://chromedevtools.github.io/devtools-protocol/tot/Runtime/#method-evaluate
    EvaluateRetaining {
        /// 表达式源码。
        script: String,
        /// object group 名（CDP `objectGroup`；同组句柄可经
        /// [`AutomationOperation::ReleaseObjectGroup`] 整体释放）。
        group: Option<String>,
        /// `returnByValue`：true 时对象结果按值深序列化（不保留句柄）。
        return_by_value: bool,
    },
    /// 以保留句柄指向的对象为 `this` 调用函数（CDP `Runtime.callFunctionOn` 的
    /// `objectId` 语义）。参数中的 [`AutomationValue::Handle`] 在页面侧还原为
    /// 保留对象引用。
    ///
    /// https://chromedevtools.github.io/devtools-protocol/tot/Runtime/#method-callFunctionOn
    CallFunctionOnHandle {
        /// 目标对象句柄。
        handle: u64,
        /// 函数声明（CDP `functionDeclaration`）。
        function_declaration: String,
        /// 函数参数（含值与句柄引用）。
        arguments: Vec<AutomationValue>,
        /// `returnByValue`：true 时结果按值深序列化，false 时对象结果保留为新句柄。
        return_by_value: bool,
        /// `awaitPromise`：结果为 thenable 时等待其落定后再返回。
        await_promise: bool,
        /// 结果对象的 object group。
        group: Option<String>,
    },
    /// 释放一个保留句柄（CDP `Runtime.releaseObject`）。
    ///
    /// https://chromedevtools.github.io/devtools-protocol/tot/Runtime/#method-releaseObject
    ReleaseHandle {
        /// 要释放的句柄。
        handle: u64,
    },
    /// 释放一个 object group 内的全部保留句柄（CDP `Runtime.releaseObjectGroup`）。
    ///
    /// https://chromedevtools.github.io/devtools-protocol/tot/Runtime/#method-releaseObjectGroup
    ReleaseObjectGroup {
        /// object group 名。
        group: String,
    },
    /// 显式表示适配层尚未支持的命令；renderer 只返回错误，不执行名称内容。
    Unsupported {
        /// 未支持命令名。
        name: String,
    },
    /// 向 `<input type=file>` 上传文件（W3C Element Send Keys 文件路径语义）；
    /// 文件内容由 webdriver 宿主进程读取后随协议传入 renderer。
    UploadFiles {
        /// 带文档作用域的元素引用。
        element: AutomationElementRef,
        /// 上传文件列表（名称 + 内容字节）。
        files: Vec<AutomationFile>,
        /// strictFileInteractability：为 true 时校验可见性并聚焦文件控件。
        strict_interactability: bool,
    },
}

/// 自动化元素定位策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutomationLocatorStrategy {
    /// CSS selector。
    CssSelector,
    /// Tag name。
    TagName,
    /// Link text（精确匹配）。
    LinkText,
    /// Partial link text（子串匹配）。
    PartialLinkText,
    /// XPath 表达式。
    XPath,
}

/// 元素状态查询项（W3C 元素状态族 endpoint 到单操作的映射）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AutomationStateQuery {
    /// GET …/text — 元素可见文本（渲染文本近似：textContent）。
    Text,
    /// GET …/rect — 布局矩形（x/y/width/height）。
    Rect,
    /// GET …/enabled — 是否可交互（表单控件 disabled 取反；非控件恒 true）。
    Enabled,
    /// GET …/selected — option/checkbox/radio 选中态。
    Selected,
    /// GET …/attribute/{name} — 内容属性。
    Attribute(String),
    /// GET …/property/{name} — DOM 属性。
    Property(String),
    /// GET …/css/{name} — 计算样式值。
    CssValue(String),
    /// GET …/computedlabel — 计算可访问名称（aria-label/labelledby/label/text）。
    ComputedLabel,
    /// GET …/computedrole — 计算可访问角色（role 属性或元素默认角色）。
    ComputedRole,
}

/// 带 live document 作用域的自动化元素引用。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AutomationElementRef {
    /// 所属导航 epoch。
    pub navigation_epoch: u64,
    /// 所属 document generation。
    pub document_generation: u64,
    /// 当前 document 内的 opaque node handle。
    pub node_handle: u64,
    /// 创建引用时的唯一选择器；结构性 DOM mutation 触发整树重解析后 NodeId 会
    /// 换代，元素引用以选择器重新锚定当前 live node，保持元素身份并识别移除。
    #[serde(default)]
    pub selector: Option<String>,
}

/// WebDriver 上传文件载荷（文件名 + 内容）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationFile {
    /// 文件名（basename）。
    pub name: String,
    /// 文件内容字节。
    pub bytes: Vec<u8>,
}

/// 自动化发送键。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutomationKey {
    /// 一段 Unicode 文本。
    Text(String),
    /// Tab。
    Tab,
    /// Shift+Tab。
    ShiftTab,
    /// Backspace。
    Backspace,
    /// Enter。
    Enter,
}

/// 自动化响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutomationResponse {
    /// renderer 处理请求时的导航 epoch。
    pub navigation_epoch: u64,
    /// renderer 处理请求时的 document generation。
    pub document_generation: u64,
    /// 操作结果或确定性错误。
    pub result: Result<AutomationResult, AutomationError>,
}

/// 自动化成功结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AutomationResult {
    /// 无返回值。
    Empty,
    /// 元素引用；`None` 表示当前无焦点元素。
    Element(Option<AutomationElementRef>),
    /// 元素引用列表（Find Elements；空 = 无匹配）。
    Elements(Vec<AutomationElementRef>),
    /// JSON 兼容脚本返回值。
    Value(AutomationValue),
}

/// renderer 未捕获脚本错误（CDP `Runtime.exceptionThrown` 事件源；P3）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptErrorParams {
    /// 错误消息（`Error.stack` 首行或 message）。
    pub text: String,
    /// 脚本来源 URL（页面 URL——宿主侧执行错误无独立 script 文件）。
    pub source: String,
    /// 行号（宿主执行粒度缺失时为 0）。
    pub line_number: u32,
    /// 列号（同上）。
    pub column_number: u32,
}

/// renderer 页面 console 输出（CDP `Runtime.consoleAPICalled` 事件源；value-only 面）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsoleLogParams {
    /// console 方法名（log/info/warn/error/debug/trace）。
    pub level: String,
    /// 序列化后的单行文本（既有 tracing 面，与 shim `_zwSerializeConsoleArg` 拼接一致）。
    pub text: String,
    /// 逐参值的 JSON 数组（shim `_zwSerializeConsoleValue`；`__zw_undefined__` 标记
    /// undefined）——headless 侧映射为 value-only remoteObject 列表。
    pub args_json: String,
}

/// renderer 页面 fetch 观测（cdp-protocol S14）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FetchObservedParams {
    /// 观测阶段（0=requestWillBeSent / 1=responseReceived / 2=loadingFinished|failed）。
    pub phase: u8,
    /// 同一 fetch 的关联序号（三阶段共用，headless 作 requestId）。
    pub seq: u64,
    /// 请求 URL。
    pub url: String,
    /// HTTP 方法（request 阶段）。
    pub method: String,
    /// 响应状态码（response 阶段；其余 0）。
    pub status: u16,
    /// 响应体字节数（loadingFinished 阶段携带，headless 映射 `Network.dataReceived`；
    /// S17 加入——失败路径/请求阶段为 0）。
    pub data_length: u64,
}

/// renderer document.write 写周期落定信号（cdp-protocol S16）。
///
// https://html.spec.whatwg.org/multipage/dynamic.html#dom-document-close
// `document.close()` 解析结束即触发 load 生命周期（Chromium 同款软导航语义）；
// headless 据此重发 `Page.lifecycleEvent`/`loadEventFired`（Playwright setContent
// 在 console tag 清 lifecycle 后等待新 load）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentWriteSettledParams {
    /// 预留关联字段（当前无载荷；空结构保 serde 契约可扩展）。
    pub generation: u64,
}

/// 自动化脚本值。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AutomationValue {
    /// JavaScript null/undefined。
    Null,
    /// 布尔值。
    Bool(bool),
    /// 数值。
    Number(f64),
    /// 字符串。
    String(String),
    /// 数组。
    Array(Vec<AutomationValue>),
    /// 对象键值列表。
    Object(Vec<(String, AutomationValue)>),
    /// renderer 侧保留 JS 对象注册表条目的引用（CDP remoteObject `objectId` 语义）。
    /// 仅由 [`AutomationOperation::EvaluateRetaining`] /
    /// [`AutomationOperation::CallFunctionOnHandle`] 产出、
    /// [`AutomationOperation::CallFunctionOnHandle`] 消费；经既有
    /// `ExecuteScript` 传参时按 `null` 降级（WebDriver/WPT 面不产出此变体）。
    Handle(AutomationHandleRef),
    /// WebDriver 脚本参数中的元素引用（W3C Execute Script element argument）：
    /// renderer 在 ExecuteScript 参数装配时经元素 selector 注册表解析为 DOM 元素。
    Element(AutomationElementRef),
}

/// 保留句柄引用及其节点性（CDP remoteObject `subtype:"node"`——Playwright 据
/// 此把返回值生成 ElementHandle 而非 JSHandle，locator/adopt 管线的分叉点）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationHandleRef {
    /// 注册表句柄 id。
    pub id: u64,
    /// 保留值是否为 DOM 节点（shim 元素具 `nodeType`）。
    pub node: bool,
}

/// 自动化错误。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationError {
    /// 稳定错误分类。
    pub code: AutomationErrorCode,
    /// 面向调用方的错误消息。
    pub message: String,
}

/// 自动化错误分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutomationErrorCode {
    /// 当前文档中没有匹配元素。
    NoSuchElement,
    /// 元素引用不属于当前 live document，或其节点已被替换。
    StaleElementReference,
    /// 请求参数不合法。
    InvalidArgument,
    /// 元素定位表达式语法非法（W3C invalid selector）。
    InvalidSelector,
    /// 元素状态不允许该操作（W3C invalid element state，如清空只读/禁用/非可编辑元素）。
    InvalidElementState,
    /// 元素不可交互（W3C element not interactable，如不可见/视口外/被禁用交互）。
    ElementNotInteractable,
    /// 点击点被其他元素遮挡（W3C element click intercepted）。
    ElementClickIntercepted,
    /// 操作不在当前支持面内。
    UnsupportedOperation,
    /// 页面脚本执行失败。
    JavascriptError,
    /// 自动化请求超时。
    Timeout,
    /// renderer 内部错误。
    Internal,
}

/// 导航参数。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavigateParams {
    /// 目标 URL。
    pub url: String,
    /// 来源页面 URL。
    pub referrer: Option<String>,
    /// 浏览器侧导航世代（`begin_navigation` 递增）；ViewPainted 须携带同值。
    #[serde(default)]
    pub navigation_epoch: u64,
}

/// CDP `Page.addScriptToEvaluateOnNewDocument` 预注入脚本登记参数（浏览器→渲染）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreDocumentScriptsParams {
    /// 全量已登记脚本（renderer 侧整体替换既有列表）。
    pub sources: Vec<String>,
}

/// 内联 HTML 加载参数（浏览器→渲染）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadHtmlParams {
    /// HTML 文档。
    pub html: String,
    /// 可选附加 CSS。
    pub css: Option<String>,
    /// 逻辑页面 URL（用于相对链接解析与 ImageCache 键）。
    pub url: Option<String>,
    /// 浏览器侧导航世代（与 Navigate 一致）。
    #[serde(default)]
    pub navigation_epoch: u64,
}

/// 视口调整参数（浏览器→渲染）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SetViewportParams {
    /// 视口宽度（CSS 逻辑像素）。
    pub width: u32,
    /// 视口高度（CSS 逻辑像素）。
    pub height: u32,
    /// 设备缩放因子；仅影响 compositor 位图的光栅分辨率，不改变 CSS 视口。
    pub device_scale_factor: f32,
}

/// IPC 颜色方案（对应 `prefers-color-scheme`）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum IpcColorScheme {
    /// 亮色。
    Light,
    /// 暗色。
    Dark,
}

/// 颜色方案更新参数（浏览器→渲染）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SetColorSchemeParams {
    /// 用户偏好颜色方案。
    pub scheme: IpcColorScheme,
}

/// IPC 媒体类型（对应 `@media print/screen`；R1993）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum IpcMediaType {
    /// screen。
    Screen,
    /// print。
    Print,
}

/// 媒体类型更新参数（浏览器→渲染，DC-12 @media print）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SetMediaTypeParams {
    /// 渲染媒体类型。
    pub media_type: IpcMediaType,
}

/// IPC 打印页面方向（T61 打印预览；对应 CSS Paged Media `size` 方向分量）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum IpcPrintOrientation {
    /// 纵向。
    Portrait,
    /// 横向。
    Landscape,
}

/// 用户打印页面设置参数（浏览器→渲染，T61）。
///
/// 优先级（引擎 `extract_print_page_geometry` 裁决）：`@page { size/margin }` 显式声明
/// > 本设置 > A4 纵向 + 0 边距默认。份数不参与渲染，不经 IPC。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SetPrintPageSetupParams {
    /// 是否携带设置（false = 清除回默认；清除路径当前 UI 无入口，广播保持两路一致）。
    pub present: bool,
    /// 页面方向。
    pub orientation: IpcPrintOrientation,
    /// 四边统一页边距（毫米）。
    pub margin_mm: f32,
}

/// 渲染端请求浏览器装载页面（渲染→浏览器，T62-D1 返修）。
///
/// 渲染端表单 GET 提交等页面发起的导航对 `zero://` 无 fetch 能力（网络栈无该
/// scheme 处理，直接落错误页）；内部页由浏览器侧生成与装载（`load_local_tab_url`
/// 分派），故渲染端把 zero:// GET 导航转交浏览器，与单进程 worker 回执
/// （`pending_navigations`）同语义。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabNavigateRequestParams {
    /// 目标 URL（当前仅 zero:// GET）。
    pub url: String,
    /// HTTP 方法（恒 "GET"）。
    pub method: String,
    /// 请求体（zero:// GET 恒 None）。
    pub body: Option<String>,
    /// 发起导航时渲染端的当前页 URL（来源门禁判别器：内部页的 shell 侧
    /// tab URL 因 try_apply 早退不更新而不可靠，渲染端 current_url 权威）。
    pub initiator: Option<String>,
}

/// 页面绘制帧的 Browser IPC 发布模式。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum FramePublishMode {
    /// 兼容路径：renderer 直接发布 `ViewPainted`。
    Legacy,
    /// 合成器主链路：renderer 发布 `CompositorFrame`。
    Compositor,
}

/// 网络请求参数。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FetchParams {
    /// 请求 ID。
    pub request_id: u64,
    /// 请求 URL。
    pub url: String,
    /// HTTP 方法。
    pub method: String,
    /// 请求头。
    pub headers: Vec<(String, String)>,
    /// 请求体。
    pub body: Option<Vec<u8>>,
}

/// 网络响应参数。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FetchResponseParams {
    /// 对应的请求 ID。
    pub request_id: u64,
    /// HTTP 状态码。
    pub status_code: u16,
    /// 响应头。
    pub headers: Vec<(String, String)>,
    /// 响应体。
    pub body: Vec<u8>,
}

/// 图像解码请求（D1：image-decoder 独立进程）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageDecodeParams {
    /// 请求 ID（响应中回带，用于匹配）。
    pub request_id: u64,
    /// 图像 MIME（如 image/png、image/jpeg、image/webp；SVG 不进本通道）。
    pub mime: String,
    /// 图像原始字节。
    pub bytes: Vec<u8>,
}

/// 图像解码结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageDecodeResultParams {
    /// 与请求一致的 ID。
    pub request_id: u64,
    /// 解码成功时的宽。
    pub width: u32,
    /// 解码成功时的高。
    pub height: u32,
    /// 解码成功时的 RGBA 像素（width × height × 4）。
    pub rgba: Vec<u8>,
    /// 解码失败信息（成功时为空）。
    pub error: Option<String>,
}

/// 存储操作参数。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageOpParams {
    /// 存储类型。
    pub storage_type: StorageType,
    /// 操作类型。
    pub operation: StorageOperation,
    /// 键。
    pub key: String,
    /// 值。
    pub value: Option<String>,
    /// 来源。
    pub origin: String,
}

/// IndexedDB 同步 host 请求。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexedDbRequestParams {
    /// 页面产生的 IndexedDB JSON wire；origin 由 browser 根据 tab URL 推导。
    pub request: String,
}

/// IndexedDB 同步 host 响应。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexedDbResponseParams {
    /// 成功时的 JSON wire。
    pub response: Option<String>,
    /// 失败时的具名错误。
    pub error: Option<String>,
}

/// Browser owner 向 renderer connection 投递的版本变更事件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedDbConnectionEventParams {
    /// Renderer realm 内 connection 标识。
    pub connection_id: u64,
    /// Browser owner 分配的 connection request 标识。
    pub request_id: u64,
    /// 变更前版本。
    pub old_version: u64,
    /// 目标版本；删除数据库时为 `None`。
    pub new_version: Option<u64>,
}

/// Renderer 完成 versionchange event dispatch 后的确认。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedDbConnectionEventAckParams {
    /// Renderer realm 内 connection 标识。
    pub connection_id: u64,
    /// Browser owner 分配的 connection request 标识。
    pub request_id: u64,
}

/// Renderer 发往 browser Service Worker owner 的请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerRequestParams {
    /// 请求操作。
    pub operation: ServiceWorkerOperation,
}

impl ServiceWorkerRequestParams {
    /// Validate untrusted renderer strings before browser-side processing.
    pub fn validate(&self) -> Result<(), &'static str> {
        const MAX_URL_BYTES: usize = 64 * 1024;
        match &self.operation {
            ServiceWorkerOperation::Register {
                script_url,
                scope,
                document_url,
                ..
            } => {
                if script_url.is_empty() || document_url.is_empty() {
                    return Err("Service Worker script and document URL are required");
                }
                if script_url.len() > MAX_URL_BYTES
                    || document_url.len() > MAX_URL_BYTES
                    || scope.as_ref().is_some_and(|value| value.len() > MAX_URL_BYTES)
                {
                    return Err("Service Worker URL exceeds the length limit");
                }
                Ok(())
            }
            ServiceWorkerOperation::Snapshot { .. }
            | ServiceWorkerOperation::Unregister { .. }
            | ServiceWorkerOperation::ActivateWaiting { .. }
            | ServiceWorkerOperation::GetRegistrations
            | ServiceWorkerOperation::Controller
            | ServiceWorkerOperation::StateChanges { .. }
            | ServiceWorkerOperation::Update { .. } => Ok(()),
            ServiceWorkerOperation::ObserveWindowClient {
                client_id,
                client_url,
                frame_type,
            } => {
                if client_id.is_empty() || client_url.is_empty() {
                    return Err("Service Worker window client id and URL are required");
                }
                if client_id.len() > MAX_URL_BYTES || client_url.len() > MAX_URL_BYTES {
                    return Err("Service Worker window client fields exceed the length limit");
                }
                if !matches!(frame_type.as_str(), "top-level" | "auxiliary" | "nested") {
                    return Err("Service Worker window client frame type is invalid");
                }
                Ok(())
            }
            ServiceWorkerOperation::RemoveWindowClient { client_id } => {
                if client_id.is_empty() {
                    return Err("Service Worker window client id is required");
                }
                if client_id.len() > MAX_URL_BYTES {
                    return Err("Service Worker window client id exceeds the length limit");
                }
                Ok(())
            }
            ServiceWorkerOperation::PostMessage {
                data_json,
                transferred_port_ids,
                data_port_index,
                target_port_id,
                ..
            } => {
                const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
                const MAX_MESSAGE_PORTS: usize = 16;
                if data_json.len() > MAX_MESSAGE_BYTES {
                    return Err("Service Worker message exceeds the size limit");
                }
                if transferred_port_ids.len() > MAX_MESSAGE_PORTS
                    || transferred_port_ids.contains(&0)
                    || transferred_port_ids
                        .iter()
                        .collect::<std::collections::HashSet<_>>()
                        .len()
                        != transferred_port_ids.len()
                    || data_port_index.is_some_and(|index| index >= transferred_port_ids.len())
                    || *target_port_id == Some(0)
                {
                    return Err("Service Worker message has invalid MessagePort metadata");
                }
                Ok(())
            }
            ServiceWorkerOperation::ClientMessages { .. } => Ok(()),
            ServiceWorkerOperation::GetRegistration { client_url } => {
                if client_url.is_empty() {
                    return Err("Service Worker client URL is required");
                }
                if client_url.len() > MAX_URL_BYTES {
                    return Err("Service Worker client URL exceeds the length limit");
                }
                Ok(())
            }
        }
    }
}

/// Service Worker owner operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceWorkerOperation {
    /// Register a fetched/evaluated worker for the current document.
    Register {
        /// Script URL, relative or absolute.
        script_url: String,
        /// Optional scope URL.
        scope: Option<String>,
        /// Renderer document URL; browser validates it against tab authority.
        document_url: String,
        /// Script update HTTP cache policy.
        update_via_cache: ServiceWorkerUpdateViaCacheWire,
        /// Top-level script type.
        script_type: ServiceWorkerScriptTypeWire,
    },
    /// Read one registration version snapshot.
    Snapshot {
        /// Browser-assigned registration version ID.
        registration_id: u64,
    },
    /// Remove one registration version.
    Unregister {
        /// Browser-assigned registration version ID.
        registration_id: u64,
    },
    /// Activate a waiting replacement.
    ActivateWaiting {
        /// Browser-assigned registration version ID.
        registration_id: u64,
    },
    /// Find the registration whose scope contains one client URL.
    GetRegistration {
        /// Absolute or document-relative client URL.
        client_url: String,
    },
    /// List the current document origin's registrations.
    GetRegistrations,
    /// Read lifecycle states after a renderer-owned sequence cursor.
    StateChanges {
        /// Browser-assigned registration version ID.
        registration_id: u64,
        /// Number of state changes already observed by this renderer.
        after_sequence: u64,
    },
    /// Read the active controller for the committed document.
    Controller,
    /// Dispatch a JSON-compatible message to one worker version.
    PostMessage {
        /// Browser-assigned registration version ID.
        registration_id: u64,
        /// Serialized structured payload.
        data_json: String,
        /// MessagePort endpoint IDs transferred into the worker.
        transferred_port_ids: Vec<u64>,
        /// Index of the transferred port used as the payload itself.
        data_port_index: Option<usize>,
        /// Existing worker-side port endpoint addressed by this message.
        target_port_id: Option<u64>,
    },
    /// Read worker messages addressed to the committed document.
    ClientMessages {
        /// Browser-assigned registration version ID.
        registration_id: u64,
        /// Number of completed message-event batches already observed by this renderer.
        after_sequence: u64,
    },
    /// Fetch and compare the current registration's top-level script.
    Update {
        /// Browser-assigned current registration version ID.
        registration_id: u64,
    },
    /// Observe one renderer-owned window client for worker `clients.*`.
    ObserveWindowClient {
        /// Renderer-local stable client identity.
        client_id: String,
        /// Absolute or document-relative client URL.
        client_url: String,
        /// Window frame type (`top-level`, `auxiliary`, or `nested`).
        frame_type: String,
    },
    /// Remove one renderer-owned window client after its browsing context is destroyed.
    RemoveWindowClient {
        /// Renderer-local stable client identity.
        client_id: String,
    },
}

/// Browser Service Worker owner response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerResponseParams {
    /// Typed operation result or stable error.
    pub result: Result<ServiceWorkerResult, ServiceWorkerError>,
}

/// Successful Service Worker owner result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceWorkerResult {
    /// Registration started and script evaluation succeeded.
    Registered {
        /// Browser-assigned registration version ID.
        registration_id: u64,
    },
    /// Current registration snapshot.
    Snapshot(ServiceWorkerSnapshot),
    /// Boolean operation result.
    Boolean(bool),
    /// Operation completed without a value.
    Empty,
    /// Optional registration snapshot.
    OptionalSnapshot(Option<ServiceWorkerSnapshot>),
    /// Registration snapshots for one origin.
    Snapshots(Vec<ServiceWorkerSnapshot>),
    /// Ordered lifecycle states after a renderer-owned cursor.
    StateChanges(ServiceWorkerStateChanges),
    /// Worker messages addressed to one committed document.
    ClientMessages(ServiceWorkerClientMessages),
    /// Result of a registration update job.
    Updated {
        /// Existing or newly installing registration version ID.
        registration_id: u64,
        /// Whether the fetched script bytes started a replacement version.
        changed: bool,
    },
}

/// Immutable worker-to-client message log suffix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerClientMessages {
    /// Total number of completed message-event batches at response time.
    pub latest_sequence: u64,
    /// Structured messages after the request cursor.
    pub messages: Vec<ServiceWorkerMessage>,
}

/// One typed Service Worker message crossing the page/worker boundary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerMessage {
    /// JSON-compatible structured payload.
    pub data_json: String,
    /// Existing MessagePort endpoint addressed by this message.
    pub port_id: Option<u64>,
    /// MessagePort endpoint IDs transferred with this message.
    pub transferred_port_ids: Vec<u64>,
    /// Index of the transferred port used as the payload itself.
    pub data_port_index: Option<usize>,
    /// Browser-owned target client identity for `Client.postMessage()`.
    pub target_client_id: Option<String>,
}

impl From<&str> for ServiceWorkerMessage {
    fn from(data_json: &str) -> Self {
        Self {
            data_json: data_json.to_string(),
            port_id: None,
            transferred_port_ids: Vec::new(),
            data_port_index: None,
            target_client_id: None,
        }
    }
}

/// IPC-safe projection of a Service Worker client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerClientInfoWire {
    /// Browser-owned stable identity for the current Document.
    pub id: String,
    /// Current committed client URL.
    pub url: String,
    /// Client type (`window`, `worker`, or `sharedworker`).
    pub client_type: String,
    /// Window frame type.
    pub frame_type: String,
    /// Window visibility state.
    pub visibility_state: String,
    /// Whether the client currently has focus.
    pub focused: bool,
}

/// Pure-value registration snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerSnapshot {
    /// Registration version ID.
    pub registration_id: u64,
    /// Normalized script URL.
    pub script_url: String,
    /// Normalized scope URL.
    pub scope: String,
    /// Script update HTTP cache policy.
    pub update_via_cache: ServiceWorkerUpdateViaCacheWire,
    /// Top-level script type.
    pub script_type: ServiceWorkerScriptTypeWire,
    /// Current worker lifecycle state.
    pub state: ServiceWorkerStateWire,
}

/// IPC-safe projection of one Service Worker object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerPeerInfoWire {
    /// Registration version ID represented by the worker object.
    pub id: u64,
    /// Worker script URL.
    pub script_url: String,
    /// Worker lifecycle state.
    pub state: ServiceWorkerStateWire,
}

/// IPC-safe registration slot projection for a worker global.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerRegistrationPeersWire {
    /// Installing worker projection.
    pub installing: Option<ServiceWorkerPeerInfoWire>,
    /// Waiting worker projection.
    pub waiting: Option<ServiceWorkerPeerInfoWire>,
    /// Active worker projection.
    pub active: Option<ServiceWorkerPeerInfoWire>,
}

/// IPC-safe Service Worker update cache policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceWorkerUpdateViaCacheWire {
    /// Main script bypasses cache; imported scripts may use cache.
    Imports,
    /// Main and imported scripts may use cache.
    All,
    /// Main and imported scripts bypass cache.
    None,
}

/// IPC-safe Service Worker top-level script type.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceWorkerScriptTypeWire {
    /// Classic script.
    #[default]
    Classic,
    /// JavaScript module graph.
    Module,
}

/// IPC-safe Service Worker lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceWorkerStateWire {
    /// Script is evaluating or install event is running.
    Installing,
    /// Install fulfilled; version is waiting.
    Installed,
    /// Activate event is running.
    Activating,
    /// Version is active.
    Activated,
    /// Version failed or was replaced/unregistered.
    Redundant,
}

/// Immutable lifecycle log suffix for one Service Worker version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerStateChanges {
    /// Total number of recorded changes at response time.
    pub latest_sequence: u64,
    /// States strictly after the request cursor, in transition order.
    pub states: Vec<ServiceWorkerStateWire>,
    /// Whether this version requested control of matching clients.
    pub claim_clients: bool,
}

/// Service Worker owner error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerError {
    /// Stable error category.
    pub code: ServiceWorkerErrorCode,
    /// Diagnostic safe for renderer exposure.
    pub message: String,
}

/// Stable Service Worker IPC error category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceWorkerErrorCode {
    /// URL, scope, security context, or request shape is invalid.
    InvalidArgument,
    /// Requested registration does not exist.
    NotFound,
    /// Operation conflicts with current lifecycle state.
    InvalidState,
    /// Script fetch failed.
    Network,
    /// Script compile/evaluation or lifecycle event failed.
    Script,
    /// Browser owner reached a resource limit.
    Capacity,
    /// Browser owner failed internally.
    Internal,
    /// Registration violates secure-context, origin, or scope-path policy.
    Security,
}

/// Browser → renderer 的 Service Worker runtime 托管命令参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerHostCommandParams {
    /// Browser 分配的 registration version ID。
    pub registration_id: u64,
    /// 命令内容。
    pub command: ServiceWorkerHostCommand,
}

impl ServiceWorkerHostCommandParams {
    /// Validate command strings before renderer-side processing.
    pub fn validate(&self) -> Result<(), &'static str> {
        const MAX_URL_BYTES: usize = 64 * 1024;
        const MAX_SCRIPT_BYTES: usize = 16 * 1024 * 1024;
        match &self.command {
            ServiceWorkerHostCommand::Evaluate {
                script_url,
                scope_url,
                script,
                initial_peers,
                ..
            } => {
                if script_url.is_empty() {
                    return Err("Service Worker host script URL is required");
                }
                if scope_url.is_empty() {
                    return Err("Service Worker host scope URL is required");
                }
                if script_url.len() > MAX_URL_BYTES {
                    return Err("Service Worker host script URL exceeds the length limit");
                }
                if scope_url.len() > MAX_URL_BYTES {
                    return Err("Service Worker host scope URL exceeds the length limit");
                }
                if script.len() > MAX_SCRIPT_BYTES {
                    return Err("Service Worker host script exceeds the size limit");
                }
                validate_service_worker_registration_peers(initial_peers)?;
                Ok(())
            }
            ServiceWorkerHostCommand::DispatchMessage {
                data_json,
                client_id,
                client_url,
                client_frame_type,
                transferred_port_ids,
                data_port_index,
                target_port_id,
                ..
            } => {
                const MAX_MESSAGE_PORTS: usize = 16;
                if client_id.is_empty() {
                    return Err("Service Worker host message client id is required");
                }
                if client_id.len() > MAX_URL_BYTES || client_url.len() > MAX_URL_BYTES {
                    return Err("Service Worker host message client fields exceed the length limit");
                }
                if !matches!(client_frame_type.as_str(), "top-level" | "auxiliary" | "nested") {
                    return Err("Service Worker host message client frame type is invalid");
                }
                if data_json.len() > MAX_SCRIPT_BYTES {
                    return Err("Service Worker host message payload exceeds the size limit");
                }
                if transferred_port_ids.len() > MAX_MESSAGE_PORTS
                    || transferred_port_ids.contains(&0)
                    || transferred_port_ids
                        .iter()
                        .collect::<std::collections::HashSet<_>>()
                        .len()
                        != transferred_port_ids.len()
                    || data_port_index.is_some_and(|index| index >= transferred_port_ids.len())
                    || *target_port_id == Some(0)
                {
                    return Err("Service Worker host message has invalid MessagePort metadata");
                }
                Ok(())
            }
            ServiceWorkerHostCommand::DispatchFetch { request, .. } => validate_service_worker_fetch_request(request),
            ServiceWorkerHostCommand::CompleteImportScripts { request_id, result } => {
                if *request_id == 0 {
                    return Err("Service Worker import request id is required");
                }
                match result {
                    Ok(sources) => {
                        if sources.len() > 64 {
                            return Err("Service Worker import response has too many scripts");
                        }
                        let total = sources.iter().try_fold(0usize, |total, source| {
                            (source.len() <= MAX_SCRIPT_BYTES)
                                .then(|| total.checked_add(source.len()))
                                .flatten()
                        });
                        if total.is_none_or(|bytes| bytes > MAX_SCRIPT_BYTES) {
                            return Err("Service Worker import response exceeds the size limit");
                        }
                    }
                    Err(message) if message.len() > MAX_URL_BYTES => {
                        return Err("Service Worker import error exceeds the size limit");
                    }
                    Err(_) => {}
                }
                Ok(())
            }
            ServiceWorkerHostCommand::CompleteUpdate { request_id, result } => {
                if *request_id == 0 {
                    return Err("Service Worker update request id is required");
                }
                if let Err(error) = result
                    && (error.exception_name.len() > 64 || error.message.len() > MAX_URL_BYTES)
                {
                    return Err("Service Worker update error exceeds the length limit");
                }
                Ok(())
            }
            ServiceWorkerHostCommand::CompleteUnregister { request_id, result } => {
                if *request_id == 0 {
                    return Err("Service Worker unregister request id is required");
                }
                if let Err(error) = result
                    && (error.exception_name.len() > 64 || error.message.len() > MAX_URL_BYTES)
                {
                    return Err("Service Worker unregister error exceeds the length limit");
                }
                Ok(())
            }
            ServiceWorkerHostCommand::CompleteClientsMatchAll { request_id, result } => {
                if *request_id == 0 {
                    return Err("Service Worker clients request id is required");
                }
                match result {
                    Ok(clients) => {
                        if clients.len() > 128
                            || clients.iter().any(|client| {
                                client.id.is_empty()
                                    || client.id.len() > MAX_URL_BYTES
                                    || client.url.len() > MAX_URL_BYTES
                                    || !matches!(client.client_type.as_str(), "window" | "worker" | "sharedworker")
                                    || !matches!(
                                        client.frame_type.as_str(),
                                        "top-level" | "auxiliary" | "nested" | "none"
                                    )
                                    || !matches!(client.visibility_state.as_str(), "visible" | "hidden")
                            })
                        {
                            return Err("Service Worker clients response is invalid");
                        }
                    }
                    Err(message) if message.len() > MAX_URL_BYTES => {
                        return Err("Service Worker clients error exceeds the size limit");
                    }
                    Err(_) => {}
                }
                Ok(())
            }
            ServiceWorkerHostCommand::CompleteClientsGet { request_id, result } => {
                if *request_id == 0 {
                    return Err("Service Worker clients request id is required");
                }
                match result {
                    Ok(Some(client)) => {
                        if client.id.is_empty()
                            || client.id.len() > MAX_URL_BYTES
                            || client.url.len() > MAX_URL_BYTES
                            || !matches!(client.client_type.as_str(), "window" | "worker" | "sharedworker")
                            || !matches!(
                                client.frame_type.as_str(),
                                "top-level" | "auxiliary" | "nested" | "none"
                            )
                            || !matches!(client.visibility_state.as_str(), "visible" | "hidden")
                        {
                            return Err("Service Worker clients response is invalid");
                        }
                    }
                    Ok(None) => {}
                    Err(message) if message.len() > MAX_URL_BYTES => {
                        return Err("Service Worker clients error exceeds the size limit");
                    }
                    Err(_) => {}
                }
                Ok(())
            }
            ServiceWorkerHostCommand::CompleteCacheStorage { request_id, result } => {
                if *request_id == 0 {
                    return Err("Service Worker cache request id is required");
                }
                match result {
                    Ok(ServiceWorkerCacheStorageResultWire::Done) => Ok(()),
                    Ok(ServiceWorkerCacheStorageResultWire::Open {
                        cache_name,
                        cache_name_units,
                        cache_id,
                    }) => {
                        if *cache_id == 0 || cache_name_units.is_empty() {
                            return Err("Service Worker cache open response is invalid");
                        }
                        validate_service_worker_cache_name(cache_name)
                    }
                    Ok(ServiceWorkerCacheStorageResultWire::Match(Some(response))) => {
                        validate_service_worker_cache_response(response)
                    }
                    Ok(ServiceWorkerCacheStorageResultWire::Match(None)) => Ok(()),
                    Ok(ServiceWorkerCacheStorageResultWire::MatchAll(responses)) => {
                        if responses.len() > MAX_SERVICE_WORKER_CACHE_RESULTS {
                            return Err("Service Worker cache response list exceeds the size limit");
                        }
                        for response in responses {
                            validate_service_worker_cache_response(response)?;
                        }
                        Ok(())
                    }
                    Ok(ServiceWorkerCacheStorageResultWire::Keys(requests)) => {
                        if requests.len() > MAX_SERVICE_WORKER_CACHE_RESULTS {
                            return Err("Service Worker cache request list exceeds the size limit");
                        }
                        for request in requests {
                            validate_service_worker_fetch_request(request)?;
                        }
                        Ok(())
                    }
                    Ok(ServiceWorkerCacheStorageResultWire::Bool(_)) => Ok(()),
                    Ok(ServiceWorkerCacheStorageResultWire::StorageKeys(cache_names)) => {
                        if cache_names.len() > MAX_SERVICE_WORKER_CACHE_RESULTS {
                            return Err("Service Worker cache name list exceeds the size limit");
                        }
                        for cache_name in cache_names {
                            validate_service_worker_cache_name(cache_name)?;
                        }
                        Ok(())
                    }
                    Err(message) if message.len() > MAX_URL_BYTES => {
                        Err("Service Worker cache error exceeds the size limit")
                    }
                    Err(_) => Ok(()),
                }
            }
            ServiceWorkerHostCommand::CompleteFetch { request_id, result } => {
                if *request_id == 0 {
                    return Err("Service Worker fetch request id is required");
                }
                match result {
                    Ok(response) => validate_service_worker_fetch_response(response),
                    Err(message) if message.len() > MAX_URL_BYTES => {
                        Err("Service Worker fetch error exceeds the size limit")
                    }
                    Err(_) => Ok(()),
                }
            }
            ServiceWorkerHostCommand::DispatchLifecycle { peers, .. } => {
                validate_service_worker_registration_peers(peers)
            }
            ServiceWorkerHostCommand::Shutdown => Ok(()),
        }
    }
}

fn validate_service_worker_registration_peers(peers: &ServiceWorkerRegistrationPeersWire) -> Result<(), &'static str> {
    const MAX_URL_BYTES: usize = 64 * 1024;
    for peer in [&peers.installing, &peers.waiting, &peers.active].into_iter().flatten() {
        if peer.script_url.is_empty() || peer.script_url.len() > MAX_URL_BYTES {
            return Err("Service Worker peer script URL is invalid");
        }
    }
    Ok(())
}

fn validate_service_worker_fetch_request(request: &ServiceWorkerFetchRequestWire) -> Result<(), &'static str> {
    const MAX_URL_BYTES: usize = 64 * 1024;
    const MAX_FETCH_METHOD_BYTES: usize = 128;
    const MAX_FETCH_HEADERS: usize = 128;
    const MAX_FETCH_HEADER_BYTES: usize = 64 * 1024;
    const MAX_FETCH_BODY_BYTES: usize = 16 * 1024 * 1024;
    if request.url.is_empty() || request.url.len() > MAX_URL_BYTES {
        return Err("Service Worker fetch request URL is invalid");
    }
    if request.method.is_empty() || request.method.len() > MAX_FETCH_METHOD_BYTES {
        return Err("Service Worker fetch request method is invalid");
    }
    if request
        .credentials
        .as_deref()
        .is_some_and(|credentials| !matches!(credentials, "omit" | "same-origin" | "include"))
    {
        return Err("Service Worker fetch request credentials mode is invalid");
    }
    if request.headers.len() > MAX_FETCH_HEADERS
        || request
            .headers
            .iter()
            .any(|(name, value)| name.len().saturating_add(value.len()) > MAX_FETCH_HEADER_BYTES)
    {
        return Err("Service Worker fetch request headers are invalid");
    }
    if request
        .body
        .as_ref()
        .is_some_and(|body| body.len() > MAX_FETCH_BODY_BYTES)
        || request
            .client_id
            .as_ref()
            .is_some_and(|client_id| client_id.len() > MAX_URL_BYTES)
        || request
            .resulting_client_id
            .as_ref()
            .is_some_and(|client_id| client_id.len() > MAX_URL_BYTES)
        || request
            .referrer
            .as_ref()
            .is_some_and(|referrer| referrer.len() > MAX_URL_BYTES)
    {
        return Err("Service Worker fetch request fields exceed the size limit");
    }
    Ok(())
}

fn validate_service_worker_fetch_response(response: &ServiceWorkerFetchResponseWire) -> Result<(), &'static str> {
    validate_service_worker_response_fields(response)?;
    if response.status < 200 || response.status > 599 {
        return Err("Service Worker fetch response is invalid");
    }
    Ok(())
}

fn validate_service_worker_cache_response(response: &ServiceWorkerFetchResponseWire) -> Result<(), &'static str> {
    validate_service_worker_response_fields(response)?;
    if !(response.status == 0 || (200..=599).contains(&response.status)) {
        return Err("Service Worker cache response is invalid");
    }
    Ok(())
}

fn validate_service_worker_response_fields(response: &ServiceWorkerFetchResponseWire) -> Result<(), &'static str> {
    const MAX_FIELD_BYTES: usize = 64 * 1024;
    const MAX_FETCH_HEADERS: usize = 128;
    const MAX_FETCH_HEADER_BYTES: usize = 64 * 1024;
    const MAX_FETCH_BODY_BYTES: usize = 16 * 1024 * 1024;
    if response.status_text.len() > MAX_FIELD_BYTES
        || response.response_type.len() > MAX_FIELD_BYTES
        || response.body.len() > MAX_FETCH_BODY_BYTES
        || response.headers.len() > MAX_FETCH_HEADERS
        || response
            .headers
            .iter()
            .any(|(name, value)| name.len().saturating_add(value.len()) > MAX_FETCH_HEADER_BYTES)
    {
        return Err("Service Worker response fields are invalid");
    }
    for (name, value) in &response.headers {
        validate_service_worker_header_name(name)?;
        validate_service_worker_header_value(value)?;
    }
    Ok(())
}

// https://fetch.spec.whatwg.org/#concept-header-name
fn validate_service_worker_header_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() || !name.bytes().all(is_http_token_byte) {
        return Err("Service Worker response header name is invalid");
    }
    Ok(())
}

// https://fetch.spec.whatwg.org/#concept-header-value
fn validate_service_worker_header_value(value: &str) -> Result<(), &'static str> {
    if value.bytes().any(|byte| (byte < 0x20 && byte != b'\t') || byte == 0x7f) {
        return Err("Service Worker response header value is invalid");
    }
    Ok(())
}

fn is_http_token_byte(byte: u8) -> bool {
    matches!(
        byte,
        b'0'..=b'9'
            | b'A'..=b'Z'
            | b'a'..=b'z'
            | b'!'
            | b'#'
            | b'$'
            | b'%'
            | b'&'
            | b'\''
            | b'*'
            | b'+'
            | b'-'
            | b'.'
            | b'^'
            | b'_'
            | b'`'
            | b'|'
            | b'~'
    )
}

fn validate_service_worker_cache_name(name: &str) -> Result<(), &'static str> {
    const MAX_CACHE_NAME_BYTES: usize = 1024;
    if name.len() > MAX_CACHE_NAME_BYTES {
        return Err("Service Worker cache name exceeds the size limit");
    }
    Ok(())
}

const MAX_SERVICE_WORKER_CACHE_RESULTS: usize = 1024;

fn validate_service_worker_cache_storage_request(
    request: &ServiceWorkerCacheStorageRequestWire,
) -> Result<(), &'static str> {
    match request {
        ServiceWorkerCacheStorageRequestWire::Open { cache_name } => validate_service_worker_cache_name(cache_name),
        ServiceWorkerCacheStorageRequestWire::Match {
            cache_name, request, ..
        } => {
            if let Some(cache_name) = cache_name {
                validate_service_worker_cache_name(cache_name)?;
            }
            validate_service_worker_fetch_request(request)
        }
        ServiceWorkerCacheStorageRequestWire::MatchAll {
            cache_name, request, ..
        } => {
            validate_service_worker_cache_name(cache_name)?;
            if let Some(request) = request {
                validate_service_worker_fetch_request(request)?;
            }
            Ok(())
        }
        ServiceWorkerCacheStorageRequestWire::Keys {
            cache_name, request, ..
        } => {
            validate_service_worker_cache_name(cache_name)?;
            if let Some(request) = request {
                validate_service_worker_fetch_request(request)?;
            }
            Ok(())
        }
        ServiceWorkerCacheStorageRequestWire::Delete {
            cache_name, request, ..
        } => {
            validate_service_worker_cache_name(cache_name)?;
            validate_service_worker_fetch_request(request)
        }
        ServiceWorkerCacheStorageRequestWire::Put {
            cache_name,
            cache_id: _,
            request,
            response,
        } => {
            validate_service_worker_cache_name(cache_name)?;
            validate_service_worker_fetch_request(request)?;
            validate_service_worker_cache_response(response)
        }
        ServiceWorkerCacheStorageRequestWire::StorageHas { cache_name }
        | ServiceWorkerCacheStorageRequestWire::StorageDelete { cache_name } => {
            validate_service_worker_cache_name(cache_name)
        }
        ServiceWorkerCacheStorageRequestWire::StorageKeys => Ok(()),
    }
}

/// Service Worker runtime 托管命令。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceWorkerHostCommand {
    /// 创建 runtime 并求值脚本。
    Evaluate {
        /// 脚本 URL（事件回传关联用）。
        script_url: String,
        /// Registration scope URL exposed through `self.registration.scope`.
        scope_url: String,
        /// Registration slots visible before top-level script evaluation.
        initial_peers: ServiceWorkerRegistrationPeersWire,
        /// 脚本源码（browser 已完成网络抓取与安全校验）。
        script: String,
        /// Top-level script type.
        script_type: ServiceWorkerScriptTypeWire,
    },
    /// 派发 install / activate 生命周期事件。
    DispatchLifecycle {
        /// 生命周期阶段。
        phase: ServiceWorkerLifecycleWire,
        /// Whether `clients.claim()` is allowed for this dispatched event.
        clients_claim_allowed: bool,
        /// Registration slots visible during this lifecycle event.
        peers: ServiceWorkerRegistrationPeersWire,
    },
    /// 派发页面到 worker 的 JSON 结构化消息。
    DispatchMessage {
        /// 宿主分配的事件 ID。
        event_id: u64,
        /// JSON 结构化消息载荷。
        data_json: String,
        /// 发起消息的 client 标识。
        client_id: String,
        /// 发起消息的 client URL。
        client_url: String,
        /// Frame type of the originating window client.
        client_frame_type: String,
        /// Whether the originating window client currently has focus.
        client_focused: bool,
        /// MessagePort endpoint IDs transferred into the worker.
        transferred_port_ids: Vec<u64>,
        /// Index of the transferred port used as the payload itself.
        data_port_index: Option<usize>,
        /// Existing worker-side port endpoint addressed by this message.
        target_port_id: Option<u64>,
        /// Whether `clients.claim()` is allowed for this dispatched event.
        clients_claim_allowed: bool,
    },
    /// Dispatch a fetch event into the worker global.
    DispatchFetch {
        /// Host-assigned event ID.
        event_id: u64,
        /// Pure-value fetch request.
        request: ServiceWorkerFetchRequestWire,
        /// Whether `clients.claim()` is allowed for this dispatched event.
        clients_claim_allowed: bool,
    },
    /// 停止并回收 runtime。
    Shutdown,
    /// 完成一个阻塞的 `importScripts()` 请求。
    CompleteImportScripts {
        /// Renderer runtime 分配的 request ID。
        request_id: u64,
        /// 按调用顺序排列的脚本 source，或 browser fetch 错误。
        result: Result<Vec<String>, String>,
    },
    /// Complete a blocking worker-global `registration.update()` request.
    CompleteUpdate {
        /// Renderer runtime assigned request ID.
        request_id: u64,
        /// Success or DOMException-shaped failure.
        result: Result<(), ServiceWorkerUpdateError>,
    },
    /// Complete a blocking worker-global `registration.unregister()` request.
    CompleteUnregister {
        /// Renderer runtime assigned request ID.
        request_id: u64,
        /// Removal result or DOMException-shaped failure.
        result: Result<bool, ServiceWorkerUpdateError>,
    },
    /// Complete a blocking worker-global `clients.matchAll()` request.
    CompleteClientsMatchAll {
        /// Renderer runtime assigned request ID.
        request_id: u64,
        /// Browser-owned client snapshot or a safe diagnostic.
        result: Result<Vec<ServiceWorkerClientInfoWire>, String>,
    },
    /// Complete a blocking worker-global `clients.get()` request.
    CompleteClientsGet {
        /// Renderer runtime assigned request ID.
        request_id: u64,
        /// Optional browser-owned client snapshot or a safe diagnostic.
        result: Result<Option<ServiceWorkerClientInfoWire>, String>,
    },
    /// Complete a blocking worker-global CacheStorage request.
    CompleteCacheStorage {
        /// Renderer runtime assigned request ID.
        request_id: u64,
        /// Browser-owned cache operation result or a safe diagnostic.
        result: Result<ServiceWorkerCacheStorageResultWire, String>,
    },
    /// Complete a blocking worker-global `fetch()` request.
    CompleteFetch {
        /// Renderer runtime assigned request ID.
        request_id: u64,
        /// Browser-owned fetch response or a safe diagnostic.
        result: Result<ServiceWorkerFetchResponseWire, String>,
    },
}

/// Worker-global update failure projected into the Service Worker realm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerUpdateError {
    /// DOMException name.
    pub exception_name: String,
    /// Safe diagnostic message.
    pub message: String,
}

/// IPC-safe Service Worker fetch request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerFetchRequestWire {
    /// Absolute request URL.
    pub url: String,
    /// HTTP method.
    pub method: String,
    /// Request headers in wire order.
    pub headers: Vec<(String, String)>,
    /// UTF-8 request body for the current Service Worker fetch MVP.
    pub body: Option<String>,
    /// Fetch credentials mode, when known.
    #[serde(default)]
    pub credentials: Option<String>,
    /// Browser-owned source client identity, when known.
    pub client_id: Option<String>,
    /// Browser-owned resulting client identity for navigation requests, when known.
    pub resulting_client_id: Option<String>,
    /// Fetch request referrer exposed to `FetchEvent.request`, when known.
    pub referrer: Option<String>,
    /// Whether this request was created by a reload navigation.
    #[serde(default)]
    pub is_reload_navigation: bool,
    /// Whether this request was created by a history navigation.
    #[serde(default)]
    pub is_history_navigation: bool,
}

/// IPC-safe Service Worker fetch response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerFetchResponseWire {
    /// HTTP status code.
    pub status: u16,
    /// HTTP status text.
    pub status_text: String,
    /// Fetch response type (`default` unless a filtered response is represented).
    #[serde(default = "default_service_worker_response_type")]
    pub response_type: String,
    /// Response headers in worker-created order.
    pub headers: Vec<(String, String)>,
    /// UTF-8 response body for the current Service Worker fetch MVP.
    pub body: String,
}

fn default_service_worker_response_type() -> String {
    "default".to_string()
}

/// IPC-safe Service Worker Cache API query options.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerCacheQueryOptionsWire {
    /// Ignore URL query parameters while matching requests.
    pub ignore_search: bool,
    /// Ignore request method while matching requests.
    pub ignore_method: bool,
    /// Ignore Vary headers while matching requests.
    pub ignore_vary: bool,
}

/// IPC-safe Service Worker CacheStorage operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceWorkerCacheStorageRequestWire {
    /// Open or create one named cache.
    Open {
        /// Cache name.
        cache_name: String,
    },
    /// Match a request across all caches or within one named cache.
    Match {
        /// Optional cache name for `Cache.match()`.
        cache_name: Option<String>,
        /// Optional instance ID for an already-opened `Cache`.
        cache_id: Option<u64>,
        /// Request to match.
        request: ServiceWorkerFetchRequestWire,
        /// Query matching options.
        options: ServiceWorkerCacheQueryOptionsWire,
    },
    /// Match all responses in one named cache, optionally filtering by request.
    MatchAll {
        /// Cache name.
        cache_name: String,
        /// Optional instance ID for an already-opened `Cache`.
        cache_id: Option<u64>,
        /// Optional request filter.
        request: Option<ServiceWorkerFetchRequestWire>,
        /// Query matching options.
        options: ServiceWorkerCacheQueryOptionsWire,
    },
    /// List all request keys in one named cache.
    Keys {
        /// Cache name.
        cache_name: String,
        /// Optional instance ID for an already-opened `Cache`.
        cache_id: Option<u64>,
        /// Optional request filter.
        request: Option<ServiceWorkerFetchRequestWire>,
        /// Query matching options.
        options: ServiceWorkerCacheQueryOptionsWire,
    },
    /// Delete matching entries in one named cache.
    Delete {
        /// Cache name.
        cache_name: String,
        /// Optional instance ID for an already-opened `Cache`.
        cache_id: Option<u64>,
        /// Request key.
        request: ServiceWorkerFetchRequestWire,
        /// Query matching options.
        options: ServiceWorkerCacheQueryOptionsWire,
    },
    /// Store one response in one named cache.
    Put {
        /// Cache name.
        cache_name: String,
        /// Optional instance ID for an already-opened `Cache`.
        cache_id: Option<u64>,
        /// Request key.
        request: ServiceWorkerFetchRequestWire,
        /// Response value.
        response: ServiceWorkerFetchResponseWire,
    },
    /// Test whether one named cache exists.
    StorageHas {
        /// Cache name.
        cache_name: String,
    },
    /// Delete one named cache.
    StorageDelete {
        /// Cache name.
        cache_name: String,
    },
    /// List cache names in creation order.
    StorageKeys,
}

/// IPC-safe Service Worker CacheStorage operation result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceWorkerCacheStorageResultWire {
    /// Operation completed without a payload.
    Done,
    /// CacheStorage.open result.
    Open {
        /// Cache name.
        cache_name: String,
        /// Cache name as UTF-16 code units.
        cache_name_units: String,
        /// Registration-local cache instance ID.
        cache_id: u64,
    },
    /// Cache match result.
    Match(Option<ServiceWorkerFetchResponseWire>),
    /// Cache matchAll result.
    MatchAll(Vec<ServiceWorkerFetchResponseWire>),
    /// Cache keys result.
    Keys(Vec<ServiceWorkerFetchRequestWire>),
    /// Boolean result.
    Bool(bool),
    /// CacheStorage keys result.
    StorageKeys(Vec<String>),
}

/// Renderer → browser 的 Service Worker runtime 事件参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceWorkerHostEventParams {
    /// Browser 分配的 registration version ID。
    pub registration_id: u64,
    /// 事件内容。
    pub event: ServiceWorkerHostEvent,
}

impl ServiceWorkerHostEventParams {
    /// Validate renderer-owned event payloads before browser processing.
    pub fn validate(&self) -> Result<(), &'static str> {
        const MAX_FIELD_BYTES: usize = 64 * 1024;
        const MAX_OUTBOUND_MESSAGES: usize = 1024;
        const MAX_OUTBOUND_BYTES: usize = 16 * 1024 * 1024;
        match &self.event {
            ServiceWorkerHostEvent::ClientsMatchAllRequested {
                request_id,
                client_type,
                ..
            } => {
                if *request_id == 0 || !matches!(client_type.as_str(), "window" | "worker" | "sharedworker" | "all") {
                    return Err("Service Worker clients request is invalid");
                }
            }
            ServiceWorkerHostEvent::ClientsGetRequested { request_id, client_id } => {
                if *request_id == 0 || client_id.is_empty() || client_id.len() > MAX_FIELD_BYTES {
                    return Err("Service Worker clients.get request is invalid");
                }
            }
            ServiceWorkerHostEvent::UpdateRequested { request_id }
            | ServiceWorkerHostEvent::UnregisterRequested { request_id } => {
                if *request_id == 0 {
                    return Err("Service Worker request id is required");
                }
            }
            ServiceWorkerHostEvent::CacheStorageRequested { request_id, request } => {
                if *request_id == 0 {
                    return Err("Service Worker cache request id is required");
                }
                validate_service_worker_cache_storage_request(request)?;
            }
            ServiceWorkerHostEvent::FetchRequested { request_id, request } => {
                if *request_id == 0 {
                    return Err("Service Worker fetch request id is required");
                }
                validate_service_worker_fetch_request(request)?;
            }
            ServiceWorkerHostEvent::ClientMessagesEmitted { outbound }
            | ServiceWorkerHostEvent::MessageDispatched { outbound, .. } => {
                if outbound.len() > MAX_OUTBOUND_MESSAGES {
                    return Err("Service Worker outbound message count exceeds the size limit");
                }
                let total = outbound.iter().try_fold(0usize, |total, message| {
                    if message.data_json.len() > MAX_OUTBOUND_BYTES
                        || message.transferred_port_ids.len() > 16
                        || message.transferred_port_ids.contains(&0)
                        || message
                            .transferred_port_ids
                            .iter()
                            .collect::<std::collections::HashSet<_>>()
                            .len()
                            != message.transferred_port_ids.len()
                        || message
                            .data_port_index
                            .is_some_and(|index| index >= message.transferred_port_ids.len())
                        || message.port_id == Some(0)
                        || message
                            .target_client_id
                            .as_ref()
                            .is_some_and(|id| id.is_empty() || id.len() > MAX_FIELD_BYTES)
                    {
                        return None;
                    }
                    total.checked_add(message.data_json.len())
                });
                if total.is_none_or(|bytes| bytes > MAX_OUTBOUND_BYTES) {
                    return Err("Service Worker outbound message payload is invalid");
                }
            }
            ServiceWorkerHostEvent::FetchSettled {
                event_id,
                request_url,
                response,
                message,
                ..
            } => {
                if *event_id == 0 || request_url.is_empty() || request_url.len() > MAX_FIELD_BYTES {
                    return Err("Service Worker fetch event is invalid");
                }
                if message.len() > MAX_FIELD_BYTES {
                    return Err("Service Worker fetch diagnostic exceeds the size limit");
                }
                if let Some(response) = response {
                    validate_service_worker_fetch_response(response)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// Service Worker runtime 事件 wire 形态（镜像 script-sandbox `ServiceWorkerEvent`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceWorkerHostEvent {
    /// 脚本求值成功。
    Evaluated {
        /// 求值脚本 URL。
        script_url: String,
    },
    /// 脚本求值失败。
    ScriptError {
        /// 失败脚本 URL。
        script_url: String,
        /// 稳定错误类别。
        kind: ServiceWorkerScriptErrorKindWire,
        /// 引擎诊断信息（不含脚本源码）。
        message: String,
    },
    /// 生命周期事件及全部 `waitUntil()` promise 已 settle。
    LifecycleSettled {
        /// 生命周期阶段。
        phase: ServiceWorkerLifecycleWire,
        /// 派发与全部 lifetime promise 是否成功。
        succeeded: bool,
        /// worker 是否在 settle 前调用了 `skipWaiting()`。
        skip_waiting: bool,
        /// worker 是否在本生命周期事件期间调用了 `clients.claim()`。
        claim_clients: bool,
        /// 拒绝或派发错误诊断。
        message: String,
    },
    /// 页面到 worker 的消息事件已派发，携带 worker 回发给该 client 的消息。
    MessageDispatched {
        /// 宿主分配的事件 ID。
        event_id: u64,
        /// 目标 client 标识。
        client_id: String,
        /// worker 回发给该 client 的结构化消息列表。
        outbound: Vec<ServiceWorkerMessage>,
    },
    /// 页面到 worker 的消息 handler 抛错。
    MessageFailed {
        /// 宿主分配的事件 ID。
        event_id: u64,
        /// 目标 client 标识。
        client_id: String,
        /// handler 诊断。
        message: String,
    },
    /// Fetch event settled after optional `respondWith()` handling.
    FetchSettled {
        /// Host-assigned event ID.
        event_id: u64,
        /// Request URL associated with this fetch event.
        request_url: String,
        /// Response supplied through `respondWith()`, or `None` for pass-through/failure.
        response: Option<ServiceWorkerFetchResponseWire>,
        /// True when `respondWith()` was called but failed, producing a network error.
        failed: bool,
        /// Handler or response-conversion diagnostic. Empty means success or pass-through.
        message: String,
    },
    /// runtime 线程退出。
    Closed,
    /// classic worker `importScripts()` 等待 browser-owned fetch。
    ImportScriptsRequested {
        /// Renderer runtime 分配的 request ID。
        request_id: u64,
        /// String-converted URL 参数，保持调用顺序。
        specifiers: Vec<String>,
    },
    /// Module worker 静态依赖等待 browser-owned fetch。
    ModuleScriptsRequested {
        /// Renderer runtime 分配的 request ID。
        request_id: u64,
        /// 包含这些 import specifier 的 canonical module URL。
        referrer_url: String,
        /// Static import specifier，保持源码顺序。
        specifiers: Vec<String>,
    },
    /// Worker global called `registration.update()`.
    UpdateRequested {
        /// Renderer runtime assigned request ID.
        request_id: u64,
    },
    /// Worker global called `registration.unregister()`.
    UnregisterRequested {
        /// Renderer runtime assigned request ID.
        request_id: u64,
    },
    /// Worker global called `clients.matchAll()`.
    ClientsMatchAllRequested {
        /// Renderer runtime assigned request ID.
        request_id: u64,
        /// Whether uncontrolled clients are included.
        include_uncontrolled: bool,
        /// Requested client type.
        client_type: String,
    },
    /// Worker global called `clients.get()`.
    ClientsGetRequested {
        /// Renderer runtime assigned request ID.
        request_id: u64,
        /// Browser-owned client identity.
        client_id: String,
    },
    /// Worker global called a CacheStorage operation.
    CacheStorageRequested {
        /// Renderer runtime assigned request ID.
        request_id: u64,
        /// Pure-value CacheStorage operation.
        request: ServiceWorkerCacheStorageRequestWire,
    },
    /// Worker global called ordinary `fetch()`.
    FetchRequested {
        /// Renderer runtime assigned request ID.
        request_id: u64,
        /// Pure-value network request.
        request: ServiceWorkerFetchRequestWire,
    },
    /// Worker emitted messages outside a page-originated message event.
    ClientMessagesEmitted {
        /// Messages carrying explicit target client identities.
        outbound: Vec<ServiceWorkerMessage>,
    },
    /// Worker called `clients.claim()` outside lifecycle settlement.
    ClientsClaimRequested,
}

/// IPC-safe Service Worker 生命周期阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceWorkerLifecycleWire {
    /// install 事件。
    Install,
    /// activate 事件。
    Activate,
}

/// IPC-safe Service Worker 脚本错误类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceWorkerScriptErrorKindWire {
    /// JavaScript 编译失败。
    Compile,
    /// JavaScript 运行时抛错。
    Runtime,
    /// 执行超时。
    Timeout,
    /// 宿主输入非法。
    InvalidInput,
    /// 引擎不可用。
    EngineUnavailable,
}

/// Renderer 页面导航开始信号。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavigationStartedParams {
    /// 待加载文档 URL。
    pub url: String,
    /// Browser 分配或 renderer 递增的导航世代。
    pub navigation_epoch: u64,
}

/// Renderer 页面导航提交信号。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavigationCommittedParams {
    /// 已提交文档 URL，Browser 必须与 pending navigation 逐项匹配。
    pub url: String,
    /// 已提交文档的导航世代。
    pub navigation_epoch: u64,
}

/// 存储类型。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StorageType {
    /// localStorage。
    Local,
    /// sessionStorage。
    Session,
}

/// 存储操作。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StorageOperation {
    /// 读取。
    Get,
    /// 写入。
    Set,
    /// 删除。
    Remove,
    /// 清空。
    Clear,
    /// 获取长度。
    Length,
    /// 按索引获取键名。
    Key,
}

/// 鼠标事件参数。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MouseEventParams {
    /// X 坐标。
    pub x: f32,
    /// Y 坐标。
    pub y: f32,
    /// 鼠标按键。
    pub button: u8,
    /// 事件类型。
    pub event_type: MouseEventType,
}

/// 鼠标事件类型。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MouseEventType {
    /// 按下。
    Down,
    /// 释放。
    Up,
    /// 移动。
    Move,
    /// 单击。
    Click,
    /// 双击。
    DblClick,
}

/// 键盘事件参数。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyboardEventParams {
    /// 按键值。
    pub key: String,
    /// 物理键码。
    pub code: String,
    /// 该次按键产生的字符值（CDP `Input.dispatchKeyEvent` 的 `text` / winit
    /// `KeyEvent.text`）。`Some` = 产生字符值（UI Events character value）——keypress
    /// 派发与字符插入判据；`None` = 纯物理键（rawKeyDown/修饰键/导航键，无文本产出）。
    #[serde(default)]
    pub text: Option<String>,
    /// Ctrl 键是否按下。
    pub ctrl: bool,
    /// Shift 键是否按下。
    pub shift: bool,
    /// Alt 键是否按下。
    pub alt: bool,
    /// Meta 键是否按下。
    pub meta: bool,
    /// 事件类型。
    pub event_type: KeyboardEventType,
}

/// 键盘事件类型。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum KeyboardEventType {
    /// 按下。
    Down,
    /// 释放。
    Up,
    /// 输入。
    Press,
}

/// 输入法事件参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImeEventParams {
    /// 输入法生命周期阶段。
    pub event_type: ImeEventType,
    /// Preedit 或 Commit 文本；Enabled/Disabled 为空。
    pub text: String,
    /// Preedit 光标/选区起点（UTF-8 字节偏移，沿用 winit 契约）。
    pub cursor_start: Option<usize>,
    /// Preedit 光标/选区终点（UTF-8 字节偏移，沿用 winit 契约）。
    pub cursor_end: Option<usize>,
}

/// 输入法生命周期阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImeEventType {
    /// 平台输入法已启用。
    Enabled,
    /// 合成文本更新，尚未写入控件值。
    Preedit,
    /// 合成文本提交为一次编辑批次。
    Commit,
    /// 输入法已禁用；未提交合成文本必须取消。
    Disabled,
}

/// 滚动事件参数。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScrollEventParams {
    /// 水平滚动量。
    pub delta_x: f32,
    /// 垂直滚动量。
    pub delta_y: f32,
    /// 滚轮发生处的光标视口坐标 x（物理像素，相对 WebView 内容区）。
    ///
    /// R3298（元素滚动 RFC S1，非破坏性扩展）：默认 `0.0` 以向后兼容旧发送端。
    /// renderer 侧 `handle_scroll_event` 用此 + `cursor_y` 命中可滚动祖先容器；
    /// 缺省 `0.0` 时退化为既有文档级滚动路径（S0/R3294 行为不变）。
    /// 元素级滚动视觉（命中可滚动容器 + 容器内偏移）依赖 S3 layout 几何暴露（渲染流域）。
    pub cursor_x: f32,
    /// 滚轮发生处的光标视口坐标 y（物理像素，相对 WebView 内容区）。见 `cursor_x`。
    pub cursor_y: f32,
}

/// 链接命中测试参数（浏览器→渲染）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HitTestLinkParams {
    /// 文档坐标 x。
    pub x: f32,
    /// 文档坐标 y。
    pub y: f32,
}

/// 链接命中测试结果（渲染→浏览器）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HitTestLinkResultParams {
    /// 命中链接 href；未命中为 `None`。
    pub href: Option<String>,
}

/// 元素命中测试结果（渲染→浏览器）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HitTestElementResultParams {
    /// 所属导航 epoch。
    #[serde(default)]
    pub navigation_epoch: u64,
    /// 所属 Document 世代。
    #[serde(default)]
    pub document_generation: u64,
    /// 当前 Document 内的 opaque DOM 节点句柄。
    #[serde(default)]
    pub node_handle: Option<u64>,
    /// 命中元素标签名（小写）。
    pub tag_name: Option<String>,
    /// `id` 属性。
    pub id: Option<String>,
    /// `class` 属性。
    pub class_name: Option<String>,
    /// 布局盒左上角 X。
    pub x: f32,
    /// 布局盒左上角 Y。
    pub y: f32,
    /// 布局盒宽度。
    pub width: f32,
    /// 布局盒高度。
    pub height: f32,
    /// 用于 JS 事件派发的稳定选择器。
    pub selector: Option<String>,
}

/// DOM 事件派发参数（浏览器→渲染）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DispatchDomEventParams {
    /// 目标选择器；为 `None` 时在 `(x, y)` 处命中测试。
    pub selector: Option<String>,
    /// 文档坐标 x（选择器为空时使用）。
    pub x: f32,
    /// 文档坐标 y。
    pub y: f32,
    /// Viewport CSS coordinates for a physical mouse event.
    #[serde(default)]
    pub client_position: Option<[f32; 2]>,
    /// Viewport anchor for the completed native document drag, when the page allowed selection.
    #[serde(default)]
    pub document_drag_anchor: Option<[f32; 2]>,
    /// 事件类型（`click`、`keydown` 等）。
    pub event_type: String,
    /// `KeyboardEvent.key`
    pub key: Option<String>,
    /// `KeyboardEvent.code`
    pub code: Option<String>,
    /// Shift 键是否按下（Tab 反向焦点导航等默认行为）。
    #[serde(default)]
    pub shift: bool,
    /// Keyboard Control modifier.
    #[serde(default)]
    pub ctrl: bool,
    /// Keyboard Meta modifier.
    #[serde(default)]
    pub meta: bool,
    /// Keyboard select-all request. The value reports a preexisting native range.
    #[serde(default)]
    pub document_selection_active: Option<bool>,
    /// 指针定位得到的文本控件 UTF-16 selection 起点。
    #[serde(default)]
    pub selection_start: Option<u32>,
    /// 指针定位得到的文本控件 UTF-16 selection 终点。
    #[serde(default)]
    pub selection_end: Option<u32>,
}

/// DOM 事件派发结果（渲染→浏览器）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DispatchDomEventResultParams {
    /// `preventDefault()` 未被调用。
    pub default_allowed: bool,
}

/// dragstart 触发位移阈值（CSS 逻辑像素，自武装点起算）——Armed 后位移小于该值不启动拖拽。
///
/// 渲染端 `DragInputState` 与浏览器宿主点击仲裁共用同一阈值（宿主镜像判定是否已起拖）。
pub const DRAG_START_THRESHOLD_PX: f32 = 2.0;

/// 拖放输入相位（dnd-compat M3）。
///
/// `Down` 供 renderer 侧状态机按命中 `drag_source`（最近可拖祖先或自身）仲裁武装；`Move`/`Up` 驱动
/// drag* 事件序（HTML dnd processing model）；`Cancel` = Esc 等宿主取消。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DragInputPhase {
    /// mousedown。
    Down,
    /// mousemove。
    Move,
    /// mouseup。
    Up,
    /// 宿主取消（Esc）。
    Cancel,
}

/// 拖放输入（浏览器→渲染）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DragInputParams {
    /// 输入相位。
    pub phase: DragInputPhase,
    /// 视口 CSS 逻辑像素 x。
    pub x: f32,
    /// 视口 CSS 逻辑像素 y。
    pub y: f32,
}

/// 拖放输入回执（渲染→浏览器）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DragInputResultParams {
    /// 状态机是否派发了 drag* 事件（true → 宿主抑制 click 合成 / scroll-drag 手势）。
    pub consumed: bool,
    /// 最后派发的可取消事件是否被页面取消（dragstart 取消 = 会话未启动）。
    pub prevented: bool,
}

/// 指针键相位（pointerlock-compat M3 s3 锁定态改道面——与 webview
/// `LockedButtonPhase` 对应，Move 走位移入口）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PointerLockInputPhase {
    /// 移动 → `apply_locked_pointer_move`（delta 由镜像态算）。
    Move,
    /// 按下 → 改道派 mousedown。
    Down,
    /// 抬起 → 改道派 mouseup。
    Up,
    /// UA 手势释放（桌面 Esc，RFC §6.6）→ renderer 触发 `exitPointerLock`
    /// 语义（shim 清态 + 派 change，§6.5 通道回环关镜）。
    Exit,
}

/// 指针锁定输入（浏览器→渲染）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PointerLockInputParams {
    /// 输入相位。
    pub phase: PointerLockInputPhase,
    /// 视口 CSS 逻辑像素 x。
    pub x: f32,
    /// 视口 CSS 逻辑像素 y。
    pub y: f32,
}

/// 指针锁定镜像跃迁回执（渲染→浏览器）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PointerLockChangedParams {
    /// 跃迁后的锁定布尔（true = 页面元素持锁；仅在锁定布尔变化时上报）。
    pub locked: bool,
}
