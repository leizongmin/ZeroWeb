//! 分阶段异步页面加载 — 首帧 HTML、CSS、图片子资源分步推进。

use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use zero_engine::image_resource_key;
use zero_engine::preload::{ResourceHintType, ResourceType, scan_html_resource_hints};
use zero_engine::{
    BudgetAdvance, BudgetedRenderSession, MediaResourceElementKind, extract_css_image_urls, extract_font_faces,
    extract_html_css_image_urls, extract_html_style_text, extract_img_resources, extract_import_urls,
    extract_media_resources, extract_stylesheet_links,
};
use zero_page_runtime::{AsyncFetchHost, ResourceFetchMeta};
use zero_render_foundation::font::{OpenTypeFeature, OpenTypeVariation};
use zero_render_foundation::image_cache::{ImageKey, decode_data_uri_bytes};

use crate::image_decoder::{decode_data_uri_animation, decode_image_with_animation, insert_image_decoded};

use crate::net_pool::{
    dns_prefetch_async, fetch_bytes_async_meta, fetch_bytes_stream_async_meta, fetch_document_async_with_capture,
    fetch_text_async_meta, preconnect_async,
};
use crate::webview::WebView;

/// 图片抓取异步接收器（net_pool 线程 → 加载器轮询）。
type BytesFetchRx = Receiver<Result<Vec<u8>, String>>;
type PendingElementResource = (usize, MediaResourceElementKind, String, BytesFetchRx);
type FontFeatures = Vec<OpenTypeFeature>;
type FontVariations = Vec<OpenTypeVariation>;
type PendingFont = (
    String,
    Option<u16>,
    bool,
    Option<f32>,
    Option<f32>,
    FontFeatures,
    FontVariations,
    Vec<(u32, u32)>,
    String,
    BytesFetchRx,
);
/// 已抓取字体 `(family, weight, italic, stretch, face features, unicode ranges, bytes)`。
pub type LoadedFont = (
    String,
    Option<u16>,
    bool,
    Option<f32>,
    Option<f32>,
    Vec<OpenTypeFeature>,
    Vec<OpenTypeVariation>,
    Vec<(u32, u32)>,
    Vec<u8>,
);

/// 页面加载阶段（供 UI 展示进度）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageLoadStage {
    /// 正在抓取主文档。
    FetchingDocument,
    /// 无样式首帧（HTML only）。
    FirstPaint,
    /// 正在抓取外链样式表。
    FetchingStylesheets,
    /// 已应用 CSS，等待图片。
    StyledPaint,
    /// 正在抓取/解码图片。
    FetchingImages,
    /// 加载完成。
    Complete,
    /// 加载失败（主文档或致命错误）。
    Failed,
}

/// 资源元素一次加载尝试的最终结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceElementOutcome {
    /// 资源已获取并完成本层所需处理（图片还包括成功解码）。
    Loaded,
    /// 资源已获取，但本里程碑不执行媒体解码。
    Available,
    /// 获取或图片解码失败。
    Error,
}

impl ResourceElementOutcome {
    /// JS shim 协议使用的稳定字符串。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Loaded => "loaded",
            Self::Available => "available",
            Self::Error => "error",
        }
    }
}

/// 提交给页面脚本环境的资源元素最终状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceElementEvent {
    /// 目标元素标签名。
    pub tag: &'static str,
    /// 资源绝对 URL。
    pub url: String,
    /// 最终结果。
    pub outcome: ResourceElementOutcome,
    /// 图片解码成功后的固有宽度，其他元素或失败为 0。
    pub natural_width: u32,
    /// 图片解码成功后的固有高度，其他元素或失败为 0。
    pub natural_height: u32,
    /// media-playback M2a：video 资源容器声明时长（毫秒，解码器头部读取；真实
    /// duration 真值喂语义层）。非 video / 非 webm-VP9 / 解码失败为 `None`
    /// （语义层回落 headless 近似值——零回归）。
    pub media_duration_ms: Option<u64>,
}

/// media-playback M2a：video 资源的容器时长/首帧探针（容器头 + 首帧解码）。
/// 非 webm/mp4（或无候选 codec）返 `None`（语义层回落 headless 近似、渲染侧保持
/// 占位）。M3 codec 自路由（D-RFC-2/D-RFC-3）：webm 覆盖 V_VP9（rusty_vp9）与
/// V_AV1（dav1d，feature `decode-av1`）；mp4 覆盖 H.264（openh264，feature
/// `decode-h264`）——与播放面 `video_registry.play` 同一入口（`open_media`
/// 容器嗅探），消除「play 可路由而 settle 探针单格式」的分叉。
/// 首帧 RGBA 供生产侧帧注入（`insert_with_key` 与 painter `image_resource_key`
/// 同键——canvas/img 同款两段式上屏）。
fn probe_video_media_meta(bytes: &[u8]) -> Option<(u64, u32, u32, Vec<u8>)> {
    let mut decoder = zero_media::VideoTrackDecoder::open_media(bytes).ok()?;
    let duration_ms = decoder.duration_ms()?;
    // 容器头无固有尺寸——取首帧（2s@24fps fixture 解码 ~10ms 级，可接受；
    // 真实流面 M2b 背压优化时改为读 TrackEntry 像素维）。
    let frame = decoder.next_frame().ok()??;
    Some((duration_ms, frame.width, frame.height, frame.rgba))
}

/// in-process 异步抓取宿主：经 webview net_pool 线程池抓取（tabworker 默认）。
/// 进程内抓取宿主（tab worker / 单进程路径）：主文档抓取时捕获 30x 重定向追完后的
/// 最终 URL，供 [`AsyncPageLoad::tick`] 经 `take_document_final_url` 同步文档 URL
///（bing-t3，簇 C1）。
#[derive(Default)]
pub struct InProcessFetchHost {
    /// 最近一次主文档响应的最终 URL（net 跟随重定向后的 response URL）。
    document_final_url: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}

impl AsyncFetchHost for InProcessFetchHost {
    fn preconnect(&mut self, origin: &str) {
        preconnect_async(origin.to_string());
    }

    fn dns_prefetch(&mut self, origin: &str) {
        dns_prefetch_async(origin.to_string());
    }

    fn fetch_document(&mut self, url: &str, method: &str, body: Option<&[u8]>) -> Receiver<Result<String, String>> {
        fetch_document_async_with_capture(
            url.to_string(),
            method,
            body,
            Some(std::sync::Arc::clone(&self.document_final_url)),
        )
    }

    fn take_document_final_url(&mut self) -> Option<String> {
        self.document_final_url.lock().ok().and_then(|mut slot| slot.take())
    }

    fn fetch_text_meta(&mut self, url: &str, meta: ResourceFetchMeta) -> Receiver<Result<String, String>> {
        fetch_text_async_meta(url.to_string(), meta)
    }

    fn fetch_bytes_meta(&mut self, url: &str, meta: ResourceFetchMeta) -> Receiver<Result<Vec<u8>, String>> {
        if meta.resource_type == "image" {
            fetch_bytes_stream_async_meta(url.to_string(), meta)
        } else {
            fetch_bytes_async_meta(url.to_string(), meta)
        }
    }
}

/// 生产 @font-face 异步加载是否启用（env `ZW_LIVE_FONTFACE`；默认启用，`0`/`false` 关闭）。
///
/// kill-switch：关闭后宿主跳过 drain→load→register→resolver 刷新，行为退回 R2406 前
/// （字节抓取后丢弃）。读取方式与其他运行时配置保持一致。
pub fn live_fontface_enabled() -> bool {
    match std::env::var("ZW_LIVE_FONTFACE") {
        Ok(v) => v != "0" && !v.eq_ignore_ascii_case("false"),
        Err(_) => true,
    }
}

/// 使用即取字体抓取门禁是否启用（env `ZW_FONT_USE_GATE`；默认启用，`0`/`false` 关闭）。
///
/// kill-switch：关闭后 `begin_font_fetch` 回退「声明即取」（抓取全部 `@font-face` source），
/// 供真实站点回退定位。开启时门禁做两个维度的跳过，且各自有保守停用条件——族维度
/// 仅在静态提取可信时启用（脚本不触达字体 API 且无 var() 污染声明；静态
/// inline `style` 属性已纳入族名提取）；unicode-range 维度与渲染侧
/// `ZW_FONT_UNICODE_RANGE` 开关配对（见 [`font_unicode_range_gate_enabled`]），文本侧
/// 取渲染可见文本（跳过脚本/样式/注释/隐藏子树）。读取方式与
/// [`live_fontface_enabled`] 一致；调用点为每页一次的加载路径，非逐节点热路径。
pub fn font_use_gate_enabled() -> bool {
    match std::env::var("ZW_FONT_USE_GATE") {
        Ok(v) => v != "0" && !v.eq_ignore_ascii_case("false"),
        Err(_) => true,
    }
}

/// unicode-range 维度门禁是否启用（env `ZW_FONT_UNICODE_RANGE`；仅 `0` 关闭）。
///
/// 与渲染侧配对：`0` 时 [`FontLoader::register_unicode_ranges`](zero_render_foundation::font::loader::FontLoader::register_unicode_ranges)
/// 不登记范围、face 匹配不受 unicode-range 限制——门禁若仍按 range 跳过抓取，会出现
/// 「渲染侧本可用而资源未抓取」的缺口。判定与 FontLoader 完全一致（仅认 `0`，不认
/// `false`）；每页读取一次，非热路径。
fn font_unicode_range_gate_enabled() -> bool {
    std::env::var("ZW_FONT_UNICODE_RANGE").as_deref() != Ok("0")
}

/// T32/G1：加载带内连续推进是否启用（env `ZW_LOAD_CONTIGUOUS_ADVANCE`；默认启用，仅 `0` 关闭）。
///
/// kill-switch：关闭后各渲染带回退单次 `advance_render`（剩余步沿主循环 16ms recv
/// 节拍逐拍续推，T32 改前行为），供调度行为回退定位。每 tick 读取一次，非热路径
///（[`Self::advance_session_contiguous`] 入口一次）。
fn load_contiguous_advance_enabled() -> bool {
    std::env::var("ZW_LOAD_CONTIGUOUS_ADVANCE").as_deref() != Ok("0")
}

/// T32/G1：带内连续推进的墙钟帽（毫秒）——单次 tick 调用内连续推进渲染步的上界；
/// 到帽即退，剩余步沿既有逐拍路径续推（防病态页面无限占用主循环）。
///
/// DF-F1 口径：帽按调用点各自计（每次进入 [`advance_session_contiguous`] 重置），
/// 同一 tick 内两个调用点（styled 带启动与图像重绘续推）都触发时最坏连续占用
/// ~2×帽，仍有限不失控；若需 tick 级总帽另行加预算门，不在此常量上扩义。
const LOAD_ADVANCE_CONTIGUOUS_CAP_MS: u128 = 300;

/// T20/G1：取 `css_pending` 队首表的 fetch 结果——已决（Ok 值或 Err 失败）返回
/// `Some(result)`；未决（`Empty`）或通道关闭无值（`Disconnected`，宿主异常中止）与
/// 队列空均返回 `None`（前缀门控下统一视为「前缀到头」）。借用仅限本调用表达式，
/// 便于调用方随后 `remove(0)` 消费队首。
fn front_pending_decided(pending: &mut [(String, Receiver<Result<String, String>>)]) -> Option<Result<String, String>> {
    match pending.first_mut() {
        Some((_, rx)) => rx.try_recv().ok(),
        None => None,
    }
}

/// 使用即取门禁的每页输入快照（`begin_font_fetch` 边界构造一次，不进逐 face 循环——
/// 环境变量与文档解析均只读一次）。
struct FontUseGate {
    /// 族维度是否启用：脚本未触达字体 API 时 `true`（否则 JS 可在加载后引用任何
    /// 已声明族，静态提取不可信）。
    family_dimension: bool,
    used: zero_engine::UsedFontFamilies,
    page_text: String,
}

/// 分阶段异步加载协调器。
pub struct AsyncPageLoad {
    url: String,
    document_method: String,
    document_body: Option<Vec<u8>>,
    stage: PageLoadStage,
    html: Option<String>,
    css: String,
    css_pending: Vec<(String, Receiver<Result<String, String>>)>,
    /// R2411：已 fetch 的样式表绝对 URL 集合（含 `<link>` 与递归 `@import`），防 @import 环。
    css_seen: HashSet<String>,
    img_pending: Vec<(String, u64, BytesFetchRx)>,
    lazy_img_pending: Vec<(String, u64, BytesFetchRx)>,
    resource_pending: Vec<PendingElementResource>,
    resource_settled: Vec<(usize, ResourceElementEvent)>,
    font_pending: Vec<PendingFont>,
    /// R2408+ slice 2：poll_fonts 收集的已就绪 @font-face 字节 `(family, weight, bytes)`，
    /// 供宿主在 tick 后经 `drain_loaded_fonts()` 取出并 load+register（drain pattern）。
    /// weight（R2417）供宿主按 weight 构 `{family}:700` 粗体键；is_italic（R2493）供宿主
    /// 按 font-style 构 `{family}:italic` italic 键。
    font_loaded: Vec<LoadedFont>,
    /// R2947：@font-face 加载结果 `(family, "loaded"/"error")`，供宿主派发 FontFaceSet
    /// 'loadingdone'/'loadingerror' 事件 + 解析 `document.fonts.ready` Promise。poll_fonts 收集
    /// （成功 + 失败，失败此前仅 warn 丢弃）；经 `take_font_events()` drain。
    font_events: Vec<(String, &'static str)>,
    lazy_urls: Vec<String>,
    document_rx: Option<Receiver<Result<String, String>>>,
    render_session: Option<BudgetedRenderSession>,
    budget_pending: bool,
    /// 宿主自行编排非关键资源（字体/图片）抓取时机：`true` 时加载器不在样式表完成点
    /// 自动发起，改由宿主在页面脚本预取/执行完成后调用 [`Self::begin_noncritical_fetches`]。
    /// renderer 置位（脚本优先，不让字体/图片占满同源连接）；tab worker 默认 `false`
    /// 维持自动推进。
    defer_noncritical_fetches: bool,
    last_error: Option<String>,
    /// 子资源 fetch/decode 失败记录，供宿主派发 window error 事件。
    failed_resources: Vec<FailedResource>,
    /// FR-009：img/audio/video/source/track 最终状态，供宿主提交 IDL 状态与元素事件。
    resource_element_events: Vec<ResourceElementEvent>,
    /// R2944：stylesheet 元素级 load/error 事件 `(绝对 URL, "load"/"error")`，供宿主经
    /// `__zw_dispatch_link_event` 派发到匹配 href 的 `<link>` 元素（link.onload/onerror）。成功 → "load"，
    /// fetch 失败 → "error"；经 `take_link_element_events()` drain。
    link_element_events: Vec<(String, &'static str)>,
}

/// 子资源 fetch/decode 失败记录。`kind` 标识 stylesheet/image/audio/video/source/track。
/// 宿主在页面脚本注册 handler 后、window load 前派发 window error。外部 `<script src>` fetch
/// 失败不经此（在 tab_scripts tick 即时派发）。
pub struct FailedResource {
    /// 资源类型。
    pub kind: &'static str,
    /// 资源绝对 URL。
    pub url: String,
}

impl AsyncPageLoad {
    /// 开始加载 URL（主文档在首 tick 经 host 抓取，tabworker 默认 InProcessFetchHost）。
    pub fn start(url: impl Into<String>) -> Self {
        Self::start_request(url, "GET", None)
    }

    /// 开始加载带方法和 body 的主文档请求。
    pub fn start_request(url: impl Into<String>, method: impl Into<String>, body: Option<Vec<u8>>) -> Self {
        Self {
            url: url.into(),
            document_method: method.into(),
            document_body: body,
            stage: PageLoadStage::FetchingDocument,
            html: None,
            css: String::new(),
            css_pending: Vec::new(),
            css_seen: HashSet::new(),
            img_pending: Vec::new(),
            lazy_img_pending: Vec::new(),
            resource_pending: Vec::new(),
            resource_settled: Vec::new(),
            font_pending: Vec::new(),
            font_loaded: Vec::new(),
            font_events: Vec::new(),
            lazy_urls: Vec::new(),
            document_rx: None,
            render_session: None,
            budget_pending: false,
            defer_noncritical_fetches: false,
            last_error: None,
            failed_resources: Vec::new(),
            resource_element_events: Vec::new(),
            link_element_events: Vec::new(),
        }
    }

    /// Replace the document URL with the final URL reported after redirects.
    ///
    /// <https://fetch.spec.whatwg.org/#concept-response-url>
    ///
    /// Call this while the document response is still pending, before relative
    /// subresources are discovered from the response body.
    pub fn set_document_url(&mut self, url: impl Into<String>) {
        if self.stage == PageLoadStage::FetchingDocument {
            self.url = url.into();
        }
    }

    /// 取出并清除加载失败原因（主文档抓取失败等）。
    pub fn take_error(&mut self) -> Option<String> {
        self.last_error.take()
    }

    /// 取出并清除子资源 fetch/decode 失败记录。
    pub fn take_failed_resources(&mut self) -> Vec<FailedResource> {
        std::mem::take(&mut self.failed_resources)
    }

    /// 取出并清除所有资源元素最终状态。
    pub fn take_resource_element_events(&mut self) -> Vec<ResourceElementEvent> {
        std::mem::take(&mut self.resource_element_events)
    }

    /// 兼容旧宿主：只取出 img 元素的 load/error，不携带固有尺寸。
    pub fn take_img_element_events(&mut self) -> Vec<(String, &'static str)> {
        let mut events = Vec::new();
        self.resource_element_events.retain(|event| {
            if event.tag != "img" {
                return true;
            }
            let ty = match event.outcome {
                ResourceElementOutcome::Loaded => "load",
                ResourceElementOutcome::Error => "error",
                ResourceElementOutcome::Available => return false,
            };
            events.push((event.url.clone(), ty));
            false
        });
        events
    }

    /// R2944：取出并清除 stylesheet 元素级 load/error 事件 `(绝对 URL, "load"/"error")`，供宿主经
    /// `__zw_dispatch_link_event` 派发到匹配 href 的 `<link>` 元素。
    pub fn take_link_element_events(&mut self) -> Vec<(String, &'static str)> {
        std::mem::take(&mut self.link_element_events)
    }

    /// 是否因错误结束。
    pub fn failed(&self) -> bool {
        self.stage == PageLoadStage::Failed
    }

    /// 从已有 HTML 开始（跳过主文档网络，外链子资源经 host 抓取）。
    pub fn from_html(url: impl Into<String>, html: String) -> Self {
        Self {
            url: url.into(),
            document_method: "GET".to_string(),
            document_body: None,
            stage: PageLoadStage::FirstPaint,
            html: Some(html),
            css: String::new(),
            css_pending: Vec::new(),
            css_seen: HashSet::new(),
            img_pending: Vec::new(),
            lazy_img_pending: Vec::new(),
            resource_pending: Vec::new(),
            resource_settled: Vec::new(),
            font_pending: Vec::new(),
            font_loaded: Vec::new(),
            font_events: Vec::new(),
            lazy_urls: Vec::new(),
            document_rx: None,
            render_session: None,
            budget_pending: true,
            defer_noncritical_fetches: false,
            last_error: None,
            failed_resources: Vec::new(),
            resource_element_events: Vec::new(),
            link_element_events: Vec::new(),
        }
    }

    /// 当前加载阶段（宿主用于 DOMContentLoaded 里程碑判定：进入
    /// `StyledPaint` 即文档已解析且样式已应用，图片/字体可继续加载）。
    pub fn stage(&self) -> PageLoadStage {
        self.stage
    }

    /// 由宿主控制字体/图片抓取时机：启用后样式就绪只进入 `StyledPaint`，非关键资源
    /// 等宿主的页面脚本阶段结束后显式调用 [`Self::begin_noncritical_fetches`] 启动。
    pub fn set_defer_noncritical_fetches(&mut self, defer: bool) {
        self.defer_noncritical_fetches = defer;
    }

    /// 主文档及渲染阻塞资源是否已收口可发 load 里程碑（延迟加载的 lazy 图片、
    /// 后台字体/重绘不阻塞 load）。
    pub fn ready_for_load_event(&self) -> bool {
        self.stage == PageLoadStage::Complete
            && !self.budget_pending
            && self.render_session.is_none()
            && self.img_pending.is_empty()
            && self.resource_pending.is_empty()
    }

    /// 是否仍在加载。
    pub fn is_active(&self) -> bool {
        if self.stage == PageLoadStage::Failed {
            return false;
        }
        if self.stage != PageLoadStage::Complete {
            return true;
        }
        // R2408+ slice 2：budget_pending 亦视作活跃——字体加载后 request_rerender 置位，
        // 须保留 load 至该重绘 tick 完成后再判定结束（否则末个字体到达即 complete 会
        // 丢弃 request_rerender，最终帧用 fallback 字体）。
        !self.font_pending.is_empty()
            || !self.lazy_img_pending.is_empty()
            || !self.resource_pending.is_empty()
            || self.budget_pending
    }

    /// 请求下一 tick 重渲染（外部状态变化后调用，如宿主加载 @font-face 后更新 resolver）。
    ///
    /// 仅在有 HTML 时置 `budget_pending`，使下一 tick 的 `advance_render` 用新 resolver 重绘。
    pub fn request_rerender(&mut self) {
        if self.html.is_some() {
            self.budget_pending = true;
        }
    }

    /// 同步 loader 文档快照到当前活内容（DOM 突变 drain 后调用）。
    ///
    /// `self.html` 在 document fetch 完成后写定为**初始 fetch 原文**且此前从不随页面
    /// 脚本突变更新——后续 rerender band（字体/资源到达）经 [`Self::advance_render`]
    /// 从该原文换代 `cached_doc` 并回写 `cached_html`，把已应用的 JS 注入内容整体抹掉
    /// （2026-11-04 github.com/trending stale 定谳：collapsed 态 75s 不自愈，resize 经
    /// 突变 drain 才归位）。宿主在每次突变 drain 后调用本方法，使 band 重渲染与
    /// 突变/resize 路径同源（同一活内容快照）。仅当文档已装载（`html` 为 Some）时
    /// 覆盖——装载早期不伪造。
    pub fn sync_html(&mut self, html: String) {
        if self.html.is_some() {
            self.html = Some(html);
        }
    }

    /// 放弃仍未返回的非关键子资源，并完成当前文档的最终渲染。
    ///
    /// 文档和样式已经成功呈现后，卡住的图片或字体不应把可用页面替换为宿主错误页。
    /// https://html.spec.whatwg.org/multipage/urls-and-fetching.html#fetching-resources
    pub fn abandon_pending_subresources(&mut self) {
        self.font_pending.clear();
        self.img_pending.clear();
        self.lazy_urls.clear();
        self.lazy_img_pending.clear();
        self.resource_pending.clear();
        self.stage = PageLoadStage::Complete;
        self.budget_pending = true;
    }

    /// 取出并清空已就绪的 @font-face 字节 `(family, weight, bytes)`（drain pattern）。
    ///
    /// 宿主在 `tick` 返回后调用——`poll_fonts` 把 fetch 成功的字节收集到此处，不再丢弃。
    /// 宿主据此 `load_font` + `register_family_alias`（weight≥600 时另构 `{family}:700`
    /// 粗体键 R2417；is_italic 时另构 `{family}:italic` italic 键 R2493）+ 刷新 resolver
    /// + `request_rerender`。
    pub fn drain_loaded_fonts(&mut self) -> Vec<LoadedFont> {
        std::mem::take(&mut self.font_loaded)
    }

    /// R2947：取出并清空 @font-face 加载结果 `(family, "loaded"/"error")`（drain pattern）。
    /// 宿主在 load 完成时 drain，据此派发 FontFaceSet 'loadingdone'/'loadingerror' + 解析
    /// `document.fonts.ready` Promise（字体加载库 / icon font / FOUT 处理高频 hook）。
    pub fn take_font_events(&mut self) -> Vec<(String, &'static str)> {
        std::mem::take(&mut self.font_events)
    }

    fn log_stage(&self, label: &str) {
        tracing::info!(url = %self.url, stage = ?self.stage, "{label}");
    }

    /// 在 `budget_ms` 内推进加载与渲染；返回 `true` 表示状态有更新。
    ///
    /// `host` 按需发起子资源抓取（per-tick 借用——供 renderer 经 IPC 复用同一加载器，
    /// 无需在构造时绑定 host）。
    pub fn tick(&mut self, webview: &mut WebView, host: &mut dyn AsyncFetchHost, budget_ms: f64) -> bool {
        let mut changed = false;

        // 首次进入 FetchingDocument 时发起主文档抓取（per-tick host，不在构造时抓取）。
        if self.stage == PageLoadStage::FetchingDocument && self.document_rx.is_none() {
            let url = self.url.clone();
            tracing::info!(url = %url, "page load: fetch document");
            self.document_rx = Some(host.fetch_document(&url, &self.document_method, self.document_body.as_deref()));
        }

        if let Some(rx) = self.document_rx.as_ref()
            && let Ok(result) = rx.try_recv()
        {
            self.document_rx = None;
            match result {
                Ok(html) => {
                    // bing-t3（C1）：重定向追完后的最终 URL 先行替换文档 URL——
                    // 后续 preload hints / 子资源 base / location 全以最终 URL 为准；
                    // 并同步 webview URL 状态（current_url/wire/安全源/UrlChanged，
                    // 快照与地址栏随之更新）。
                    if let Some(final_url) = host.take_document_final_url()
                        && final_url != self.url
                    {
                        self.set_document_url(final_url.clone());
                        self.url = final_url.clone();
                        webview.adopt_redirect_final_url(&final_url);
                    }
                    if let Some(title) = extract_document_title(&html) {
                        webview.set_title(&title);
                    }
                    self.begin_preload_hints(&html, host);
                    self.html = Some(html);
                    self.stage = PageLoadStage::FirstPaint;
                    self.budget_pending = true;
                    self.log_stage("document ready, HTML skeleton render");
                    changed = true;
                }
                Err(e) => {
                    tracing::warn!("document fetch failed: {e}");
                    self.last_error = Some(e);
                    self.stage = PageLoadStage::Failed;
                    changed = true;
                }
            }
        }

        if self.budget_pending {
            // T32：骨架/styled 各带的续推点（budget_pending 跨拍保持）——带内连续
            // 推进消步间逐拍等待。
            changed |= self.advance_session_contiguous(webview, budget_ms);
        }

        if self.stage == PageLoadStage::FirstPaint && !self.budget_pending && self.render_session.is_none() {
            self.begin_stylesheet_fetch(webview, host);
            changed = true;
        }

        self.poll_stylesheets(webview, host, budget_ms, &mut changed);
        self.poll_images(webview, budget_ms, &mut changed);
        self.poll_element_resources(webview, budget_ms, &mut changed);
        self.poll_fonts(&mut changed);
        self.poll_lazy_images(webview, budget_ms, &mut changed);

        if self.stage == PageLoadStage::Complete && self.lazy_img_pending.is_empty() && !self.lazy_urls.is_empty() {
            self.begin_lazy_image_fetch(host);
            changed = true;
        }

        // 图片分批到达后需在本 tick 内重绘，否则 publish 会用到上一帧。
        if self.budget_pending && matches!(self.stage, PageLoadStage::FetchingImages | PageLoadStage::Complete) {
            changed |= self.advance_session_contiguous(webview, budget_ms);
        }
        changed
    }

    fn begin_preload_hints(&mut self, html: &str, host: &mut dyn AsyncFetchHost) {
        let preloader = scan_html_resource_hints(html);
        let base = url::Url::parse(&self.url).ok();
        let mut count = 0usize;
        for hint in preloader.pending_resources() {
            let abs = match base.as_ref().and_then(|b| b.join(&hint.url).ok()) {
                Some(u) => u.to_string(),
                None => hint.url.clone(),
            };
            if matches!(
                hint.hint_type,
                ResourceHintType::Preconnect | ResourceHintType::DnsPrefetch
            ) {
                let origin = match url::Url::parse(&abs) {
                    Ok(url)
                        if matches!(url.scheme(), "http" | "https")
                            && url.username().is_empty()
                            && url.password().is_none()
                            && url.host().is_some() =>
                    {
                        format!("{}/", url.origin().ascii_serialization())
                    }
                    _ => continue,
                };
                if hint.hint_type == ResourceHintType::Preconnect {
                    host.preconnect(&origin);
                } else {
                    host.dns_prefetch(&origin);
                }
                count += 1;
                continue;
            }
            if hint.hint_type != ResourceHintType::Preload {
                continue;
            }
            let mut meta = match hint.resource_type {
                ResourceType::Style => ResourceFetchMeta::STYLESHEET,
                ResourceType::Script => ResourceFetchMeta::SCRIPT,
                ResourceType::Font => ResourceFetchMeta::FONT,
                ResourceType::Image => ResourceFetchMeta::IMAGE,
                _ => ResourceFetchMeta::preload("fetch"),
            };
            // https://html.spec.whatwg.org/multipage/urls-and-fetching.html#attr-fetchpriority
            meta.priority = hint.priority as u8;
            match hint.resource_type {
                ResourceType::Style | ResourceType::Script => {
                    let _ = host.fetch_text_meta(&abs, meta);
                }
                _ => {
                    let _ = host.fetch_bytes_meta(&abs, meta);
                }
            }
            count += 1;
        }
        if count > 0 {
            tracing::info!(url = %self.url, count, "page load: speculative preload hints");
        }
    }

    /// T32/G1：带内连续推进——budget 预算步原子执行（style/layout 单步常远超单帧
    /// 预算，步中不可抢占），单次 [`Self::advance_render`] 后剩余步要等主循环下一拍
    ///（16ms recv 节拍，runtime.rs LOAD_TICK_INTERVAL）才续推，步间等待是纯调度间隙
    /// （T32 r1+r2 24 样本：cnblogs styled 带墙钟 299ms vs 管线内计时 215ms，~84ms
    /// 为 3 个 tick 边界等待；骨架带同机制 ~45ms）。本方法以新预算重复推进直到会话
    /// 完成或墙钟帽（[`LOAD_ADVANCE_CONTIGUOUS_CAP_MS`]）到期；只收敛调度间隙，步序
    /// 与渲染输出不变（每步输入相同 → 输出逐位相同）。帽到期即退，防病态页面无限
    /// 占用主循环；连续推进期间输入/IPC 消息排队，帽即最大派发延迟上界（加载窗长
    /// 任务语义，与 Chrome 加载期行为同级）。
    fn advance_session_contiguous(&mut self, webview: &mut WebView, budget_ms: f64) -> bool {
        if !load_contiguous_advance_enabled() {
            return self.advance_render(webview, budget_ms);
        }
        let started = Instant::now();
        let mut changed = self.advance_render(webview, budget_ms);
        while self.render_session.is_some() && started.elapsed().as_millis() < LOAD_ADVANCE_CONTIGUOUS_CAP_MS {
            changed |= self.advance_render(webview, budget_ms);
        }
        changed
    }

    fn advance_render(&mut self, webview: &mut WebView, budget_ms: f64) -> bool {
        let html = match self.html.as_ref() {
            Some(h) => h.clone(),
            None => return false,
        };

        if self.render_session.is_none() {
            let same_navigation = webview.is_loading() && webview.url().is_some_and(|u| u == self.url.as_str());
            if !same_navigation {
                webview.prepare_document_state(&self.url);
            }
            webview.set_cached_content(&html, &self.css);
            tracing::info!(url = %self.url, stage = ?self.stage, "page load: budget render start");
            // 首个渲染预算会话在此创建（R5081 修复恢复：e776d6875「移除 T5DIAG」误删本行
            // ——render_session 恒 None → 下方 expect("session") 首渲染即 panic，renderer
            // 进程退出（webdriver 导航族 IPC 通道已关闭 ×8 即此根因）。原引入见
            // bing-t5 budget session 落地提交。
            // css-variables-1 §3：会话用 raw css——var() 由 style-system 原生级联解析
            //（resolve_var_in_cascaded + R2873 pending 简写）。bing-t5 期此处的文本级
            // var() 预替换（无冲突门/@property 跳过，比 render_html 更激进）已随
            // render_html 侧一同移除：替换形态三路不一致（预算会话/repaint 路径）使
            // 同 DOM 渲染出不同几何（2026-11-04 github.com/trending 资源带重渲染
            // stale 定谳）。全路径同源收敛。
            self.render_session = Some(BudgetedRenderSession::new(html, self.css.clone()));
        }

        let session = self.render_session.as_mut().expect("session");
        match webview.advance_budget_session(session, budget_ms) {
            BudgetAdvance::Complete => {
                // T32 四级分解带：per-level 计时随完成日志透出，供 styled 带冷热分解
                // 测量（parse/style/layout/paint 四段步边界见 engine pipeline_budget.rs
                // 各 BudgetStep 臂；commit = 绘制后管线内收尾；apply = webview 侧
                // absorb+发布，本层计时）。total_ms 语义 = 四段和（不含 commit）。
                let timings = session.timings().clone();
                let mut apply_ms = 0.0;
                if let Some(result) = session.take_result() {
                    let done = matches!(self.stage, PageLoadStage::FetchingImages | PageLoadStage::Complete)
                        && self.img_pending.is_empty()
                        && self.lazy_img_pending.is_empty()
                        && self.resource_pending.is_empty()
                        && self.font_pending.is_empty();
                    let apply_start = Instant::now();
                    webview.apply_render_result(result, &self.url, done);
                    apply_ms = apply_start.elapsed().as_secs_f64() * 1000.0;
                }
                tracing::info!(
                    url = %self.url,
                    stage = ?self.stage,
                    parse_ms = timings.parse_ms,
                    style_ms = timings.style_ms,
                    layout_ms = timings.layout_ms,
                    paint_ms = timings.paint_ms,
                    commit_ms = timings.commit_ms,
                    total_ms = timings.total_ms,
                    apply_ms,
                    "page load: budget render complete"
                );
                // 残余竞态封口（2026-11-04 zinc 定谳的内容分量）：带推进期间 drain
                // 应用的 DOM 突变经 sync_html 写入 self.html，但本带渲染的是会话
                // 起点快照——完成换代直接丢弃会报废这些突变（活 cached_doc 不受影响，
                // 故 resize 即归位而 band 后几何回退 stale，zinc-live4 在案）。检测
                // 源漂移则再排一带，用最新 html 重渲染收敛；等不到下一带的资源有限
                // 页面由此不再滞留 stale 帧。
                let source_drifted = self.html.as_deref() != Some(session.source_html());
                self.render_session = None;
                self.budget_pending = false;
                if source_drifted {
                    self.budget_pending = true;
                }
                match self.stage {
                    // 留在 FirstPaint，由 tick() 调用 begin_stylesheet_fetch。
                    PageLoadStage::FirstPaint => {}
                    // 宿主延后非关键抓取时，StyledPaint 由 `begin_image_fetch` 收口
                    //（此时字体/图片尚未发起，不能提前把加载器判 Complete）。
                    PageLoadStage::StyledPaint if self.defer_noncritical_fetches => {}
                    PageLoadStage::StyledPaint | PageLoadStage::FetchingImages
                        if self.css_pending.is_empty()
                            && self.img_pending.is_empty()
                            && self.resource_pending.is_empty()
                            && self.font_pending.is_empty() =>
                    {
                        self.stage = PageLoadStage::Complete;
                    }
                    _ => {}
                }
                true
            }
            BudgetAdvance::InProgress => false,
        }
    }

    fn begin_stylesheet_fetch(&mut self, webview: &mut WebView, host: &mut dyn AsyncFetchHost) {
        let html = match self.html.as_ref() {
            Some(h) => h.as_str(),
            None => return,
        };
        let links = extract_stylesheet_links(html);
        // s315：`<base href>` 前移基准（≡ webview `resolve_external_css` 同款——HTML
        // document-base-url，相对 href 按文档序首个带 href 的 base join）。页未声明
        // base（或 join 失败）时维持文档 URL 基准——不得清空（zip 对 None 直接得
        // None 会丢基准）。
        let base = url::Url::parse(&self.url).ok();
        let base = match (base, zero_engine::extract_document_base_href(html)) {
            (Some(u), Some(b)) => u.join(&b).ok().or(Some(u)),
            (base, _) => base,
        };
        for (href, media) in links {
            // s161（html-semantics M2）media 门：media 非空且非 'all' → 求值全不匹配
            // 不取回不入级联（与 webview `resolve_external_css` 门同款语义/视口）。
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
            let abs = match base.as_ref().and_then(|b| b.join(&href).ok()) {
                Some(u) => u.to_string(),
                None => href,
            };
            // R2411：记录已 fetch 的样式表 URL（@import 递归防环用）。
            self.css_seen.insert(abs.clone());
            self.css_pending
                .push((abs.clone(), host.fetch_text_meta(&abs, ResourceFetchMeta::STYLESHEET)));
        }
        if self.css_pending.is_empty() {
            if self.defer_noncritical_fetches {
                // 无外链 CSS：样式已随 HTML 首帧应用，停在 StyledPaint 等宿主在页面
                // 脚本完成后统一发起字体/图片抓取。
                self.stage = PageLoadStage::StyledPaint;
            } else {
                // R2408+ slice 2：无外链 CSS 也须抓 @font-face（含 inline `<style>` 声明）。
                // 旧版仅经 poll_stylesheets（FetchingStylesheets 阶段）调用 begin_font_fetch，
                // 致纯 inline @font-face 页（无 <link>）从不抓字体。
                self.begin_font_fetch(host);
                self.begin_image_fetch(webview, host);
            }
        } else {
            tracing::info!(
                url = %self.url,
                count = self.css_pending.len(),
                "page load: fetch stylesheets"
            );
            self.stage = PageLoadStage::FetchingStylesheets;
        }
    }

    fn poll_stylesheets(
        &mut self,
        webview: &mut WebView,
        host: &mut dyn AsyncFetchHost,
        budget_ms: f64,
        changed: &mut bool,
    ) {
        if self.stage != PageLoadStage::FetchingStylesheets {
            return;
        }
        // R2411：到达样式表的 @import URL 先收集到局部（队首推进中 css_pending 正被
        // 逐个移除，不能在此 fetch）。每个 @import 相对**该样式表 url** 解析（非文档 url）。
        let mut import_urls: Vec<String> = Vec::new();
        // T20/G1：文档序前缀门控追加——级联序规范要求多张外部样式表按文档序级联
        // （https://drafts.csswg.org/css-cascade-5/#cascade-order）。旧实现在 retain 闭包内
        // 谁先完成谁先 push_str，拼接序 = fetch 完成序（受表大小/连接/缓存时序摆布，
        // 同页两次加载级联束可不同）。此处从队首起 Kleene 式推进 ready 前缀：已决者
        // 按队列序处理入束，遇首个未决者停止本轮——束内容恒为入队序列的前缀，而入队
        // 序 = `<link>` 文档序 + 父表入束后按发现序追加的 @import 子表，故拼接序确定为
        // 文档序 DFS，与完成时序解耦。失败表按既有失败路径记账后视为已决，前缀照常
        // 推进。stage 推进条件不变（仍等全 drain，无延迟回归面）。
        while let Some(result) = front_pending_decided(&mut self.css_pending) {
            let (url, _) = self.css_pending.remove(0);
            match result {
                Ok(css) => {
                    // https://drafts.csswg.org/css-values-4/#relative-urls
                    let css = crate::css_urls::absolutize_css_urls(&css, &url);
                    self.link_element_events.push((url.clone(), "load"));
                    for imp in extract_import_urls(&css) {
                        if imp.starts_with("data:") {
                            continue;
                        }
                        let abs = match url::Url::parse(&url).ok().and_then(|b| b.join(&imp).ok()) {
                            Some(u) => u.to_string(),
                            None => imp,
                        };
                        import_urls.push(abs);
                    }
                    // s89：@import 语句剥离后再入合并级联——子表内容经上方
                    // import_urls 单独抓取追加，语句文本残留会在无分号形态把
                    // 后续拼接表的首条规则吞进 at-rule 块（与
                    // resolve_external_css 同刀）。子表序确定化见上方前缀门控注释：
                    // 子表仅在父表入束后入队，前缀门控令其在先入队的兄弟表之后、
                    // 按发现序追加（https://drafts.csswg.org/css-cascade-5/#imports）。
                    let css = crate::css_urls::strip_import_statements(&css);
                    self.css.push_str(&css);
                    self.css.push('\n');
                }
                Err(e) => {
                    tracing::warn!("stylesheet {url} fetch failed: {e}");
                    self.failed_resources.push(FailedResource {
                        kind: "stylesheet",
                        url: url.clone(),
                    });
                    self.link_element_events.push((url.clone(), "error"));
                }
            }
            *changed = true;
        }
        // R2411：递归 fetch @import 引入的样式表（css_seen 防环——每个 url 仅 fetch 一次；
        // 循环 @import A→B→A 因 css_seen 命中而止）。stage 保持 FetchingStylesheets 直到全部
        //（含递归）drain 完，再进入 StyledPaint。
        for abs in import_urls {
            if self.css_seen.insert(abs.clone()) {
                self.css_pending
                    .push((abs.clone(), host.fetch_text_meta(&abs, ResourceFetchMeta::STYLESHEET)));
            }
        }
        if self.css_pending.is_empty() {
            tracing::info!(url = %self.url, "page load: stylesheets ready, styled render");
            self.stage = PageLoadStage::StyledPaint;
            self.budget_pending = true;
            *changed = true;
            // T32：styled 带起点同走连续推进（整带收敛进本 tick，消 3 个 tick 边界等待）。
            let _ = self.advance_session_contiguous(webview, budget_ms);
            if !self.defer_noncritical_fetches {
                self.begin_font_fetch(host);
            }
        }
    }

    /// 页面脚本预取/执行完成后才开始非关键字体与图片抓取，避免其占满同源连接而饿死页面脚本。
    pub fn begin_noncritical_fetches(&mut self, webview: &mut WebView, host: &mut dyn AsyncFetchHost) {
        if self.stage == PageLoadStage::StyledPaint {
            self.begin_font_fetch(host);
            self.begin_image_fetch(webview, host);
        }
    }

    fn begin_font_fetch(&mut self, host: &mut dyn AsyncFetchHost) {
        // 合并外链 CSS + inline `<style>`（对齐 begin_image_fetch；修 R2406 次要 bug：
        // 旧版仅扫 self.css，漏 inline @font-face）。extract_font_faces 保留 family（CSS 声明族名）。
        let mut css = self.css.clone();
        if let Some(html) = self.html.as_ref() {
            css.push('\n');
            css.push_str(&extract_html_style_text(html));
        }
        let faces = extract_font_faces(&css);
        let base = url::Url::parse(&self.url).ok();
        // 使用即取门禁（modern-page-unneeded-font-face-fetches）：CSS Fonts Level 4 §5.2
        // （https://drafts.csswg.org/css-fonts-4/#font-style-matching）字体匹配只在元素
        // computed font-family 引用该族且文本码点命中 unicode-range（§4）时选中 face——
        // 声明而从未被引用 / 范围与全文零交集的 face 不再抓取（MDN 等现代页按语言子集
        // 声明 5-10 个 face，旧「声明即取」全部下载）。
        //
        // 族维度仅在静态提取可信时启用：脚本触达字体 API（el.style.fontFamily /
        // canvas ctx.font / FontFace / document.fonts 等动态引用，静态提取不可见）或
        // 存在 var() 污染声明（computed value 阶段替换，静态解析不到最终族名）时停用
        // ——宁多抓勿漏抓；静态 inline `style` 属性的字体声明已经
        // extract_html_style_text 纳入 css/used 提取，不单独触发停用。语义保留：data:
        // face 豁免（无网络成本且 canvas `ctx.font` 按族名直取已注册 face，使用点可能
        // 不经 CSS 声明）；FontFace.load() 显式加载走 runtime `__zw_load_font` 独立路径
        // 不经此处；unicode-range 子集选择在抓取后的 FontLoader 匹配层不变。
        let gate = if font_use_gate_enabled() {
            self.html.as_ref().map(|html| FontUseGate {
                family_dimension: !zero_engine::html_has_dynamic_font_sources(html),
                used: zero_engine::extract_used_font_families_in_context(
                    &css,
                    &zero_css_parser::media_query::MediaContext::new(1280.0, 800.0),
                ),
                page_text: zero_engine::extract_html_text(html),
            })
        } else {
            None
        };
        // unicode-range 维度与渲染侧开关配对（ZW_FONT_UNICODE_RANGE=0 时渲染侧不限制）。
        let range_dimension = font_unicode_range_gate_enabled();
        for (
            family,
            sources,
            weight,
            is_italic,
            stretch,
            size_adjust,
            feature_settings,
            variation_settings,
            unicode_ranges,
        ) in faces
        {
            let features = zero_engine::font_feature_settings_to_opentype(&feature_settings);
            let variations = zero_engine::font_variation_settings_to_opentype(&variation_settings);
            // 一个 @font-face 只请求最适合当前解码器的 source；并发抓取所有格式会占满
            // 同源连接，阻塞 parser-discovered scripts。fontdue 优先支持 TrueType/OpenType。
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
            if let Some(gate) = &gate
                && !src.get(..5).is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:"))
            {
                // 族名比较与 resolver 一致取 ASCII 小写；@font-face 声明名与使用处引号差异
                // 由 extract_used_font_families 的去引号归一吸收。
                if gate.family_dimension && !gate.used.may_reference(&family.to_ascii_lowercase()) {
                    tracing::debug!(family = %family, "page load: font face family never referenced, skip fetch");
                    continue;
                }
                if range_dimension {
                    let range_hit = unicode_ranges.is_empty()
                        || gate.page_text.chars().any(|c| {
                            let code_point = c as u32;
                            unicode_ranges
                                .iter()
                                .any(|&(start, end)| (start..=end).contains(&code_point))
                        });
                    if !range_hit {
                        tracing::debug!(family = %family, "page load: font face unicode-range unmatched, skip fetch");
                        continue;
                    }
                }
            }
            if src.get(..5).is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:")) {
                if std::env::var("ZW_DATA_FONT").as_deref() != Ok("0") {
                    match decode_data_uri_bytes(src) {
                        Ok(bytes) => {
                            self.font_loaded.push((
                                family.clone(),
                                weight,
                                is_italic,
                                stretch,
                                size_adjust,
                                features,
                                variations,
                                unicode_ranges,
                                bytes,
                            ));
                            self.font_events.push((family, "loaded"));
                        }
                        Err(error) => {
                            tracing::warn!(family, %error, "page load: data font decode failed");
                            self.font_events.push((family, "error"));
                        }
                    }
                }
                continue;
            }
            let abs = match base.as_ref().and_then(|b| b.join(src).ok()) {
                Some(u) => u.to_string(),
                None => src.clone(),
            };
            self.font_pending.push((
                family,
                weight,
                is_italic,
                stretch,
                size_adjust,
                features,
                variations,
                unicode_ranges,
                abs.clone(),
                host.fetch_bytes_meta(&abs, ResourceFetchMeta::FONT),
            ));
        }
        if !self.font_pending.is_empty() {
            tracing::info!(url = %self.url, count = self.font_pending.len(), "page load: fetch fonts");
        }
    }

    fn poll_fonts(&mut self, changed: &mut bool) {
        self.font_pending.retain(
            |(
                family,
                weight,
                is_italic,
                stretch,
                size_adjust,
                feature_settings,
                variation_settings,
                unicode_ranges,
                url,
                rx,
            )| {
                if let Ok(result) = rx.try_recv() {
                    match result {
                        Ok(bytes) => {
                            tracing::info!(url, bytes = bytes.len(), "page load: font fetched");
                            // R2408+ slice 2：保留字节供宿主 drain 后 load+register（drain pattern），
                            // 不再丢弃。family 用于 register_family_alias；weight（R2417）用于按
                            // weight 构 {family}:700 粗体键；is_italic（R2493）用于按 font-style 构
                            // {family}:italic italic 键。
                            self.font_loaded.push((
                                family.clone(),
                                *weight,
                                *is_italic,
                                *stretch,
                                *size_adjust,
                                feature_settings.clone(),
                                variation_settings.clone(),
                                unicode_ranges.clone(),
                                bytes,
                            ));
                            // R2947：记录加载成功，供宿主派发 FontFaceSet 'loadingdone' + 解析 ready。
                            self.font_events.push((family.clone(), "loaded"));
                        }
                        Err(e) => {
                            tracing::warn!("font {url} fetch failed: {e}");
                            // R2947：记录加载失败，供宿主派发 FontFaceSet 'loadingerror'。
                            self.font_events.push((family.clone(), "error"));
                        }
                    }
                    *changed = true;
                    false
                } else {
                    true
                }
            },
        );
    }

    fn begin_image_fetch(&mut self, webview: &mut WebView, host: &mut dyn AsyncFetchHost) {
        let html = match self.html.as_ref() {
            Some(h) => h.as_str(),
            None => return,
        };
        let imgs = extract_img_resources(html);
        let base = url::Url::parse(&self.url).ok();
        // 性能门禁优化 S6（2026-08-08）：`<img src>` 与 CSS `url()` 共用同一去重集合——
        // 旧实现仅 CSS 循环去重（且 O(n²) 线性扫描），N 个相同 `<img src>` 会重复
        // push + 重复 decode；HashSet 使两循环均 O(1) 查重。
        let mut seen: std::collections::HashSet<String> = self
            .img_pending
            .iter()
            .map(|(a, _, _)| a.clone())
            .chain(self.lazy_urls.iter().cloned())
            .collect();
        for img in imgs {
            if img.src.starts_with("data:") {
                // R1987：data: URI（PNG/JPEG/WebP/SVG）无 HTTP fetch，直接解码并入缓存
                // （in-scope img 子资源，goal line 118；与 sync 路径 fetch_image_subresources 对齐）。
                // s310：动画感知装载——data: 通道恒进程内解码（decode_image 契约），
                // 动画 GIF/WebP 携带时间线（首帧位图不变，单帧零行为面外移）。
                match decode_data_uri_animation(&img.src) {
                    Ok((data, anim)) => {
                        let key = image_resource_key(&img.src, None);
                        self.resource_element_events.push(ResourceElementEvent {
                            tag: "img",
                            url: img.src.clone(),
                            outcome: ResourceElementOutcome::Loaded,
                            natural_width: data.width,
                            natural_height: data.height,
                            media_duration_ms: None,
                        });
                        insert_image_decoded(webview.image_cache(), ImageKey::new(key), data, anim);
                    }
                    Err(e) => {
                        tracing::warn!("data: URI image decode failed: {e}");
                        self.failed_resources.push(FailedResource {
                            kind: "image",
                            url: img.src.clone(),
                        });
                        self.resource_element_events.push(ResourceElementEvent {
                            tag: "img",
                            url: img.src,
                            outcome: ResourceElementOutcome::Error,
                            natural_width: 0,
                            natural_height: 0,
                            media_duration_ms: None,
                        });
                    }
                }
                continue;
            }
            let abs = match base.as_ref().and_then(|b| b.join(&img.src).ok()) {
                Some(u) => u.to_string(),
                None => img.src,
            };
            if !seen.insert(abs.clone()) {
                // 重复引用（重复 <img src> 或已由 CSS url()/lazy 提交）→ 跳过
                continue;
            }
            let key = image_resource_key(&abs, None);
            if let Some(image) = webview.image_cache().get(&ImageKey::new(key)) {
                self.resource_element_events.push(ResourceElementEvent {
                    tag: "img",
                    url: abs,
                    outcome: ResourceElementOutcome::Loaded,
                    natural_width: image.width,
                    natural_height: image.height,
                    media_duration_ms: None,
                });
                continue;
            }
            if img.lazy {
                self.lazy_urls.push(abs);
                continue;
            }
            // https://html.spec.whatwg.org/multipage/urls-and-fetching.html#attr-fetchpriority
            let mut meta = ResourceFetchMeta::IMAGE;
            match img.fetchpriority.as_deref().map(str::trim) {
                Some(value) if value.eq_ignore_ascii_case("high") => meta.priority = 3,
                Some(value) if value.eq_ignore_ascii_case("low") => meta.priority = 1,
                _ => {}
            }
            self.img_pending
                .push((abs.clone(), key, host.fetch_bytes_meta(&abs, meta)));
        }
        // R1795：CSS `url()` 图片引用（background-image / list-style-image /
        // border-image-source）一并异步抓取——与 sync 路径（webview.rs fetch_image_subresources）
        // 对齐。外链 CSS 与文档内 CSS 分开扫：文档内侧走 extract_html_css_image_urls
        // 逐块 EOF 边界（块尾未终止 url() 恢复——拼接扫描靠分隔符终止，注释分隔符对
        // tokenizer 不可见即丢块尾 url），extract_css_image_urls 已排除 @font-face
        //（data: 自 R5357 起不再排除，下方 R1987 分支真正收到流）。CSS url 非 lazy，
        // 直接入 img_pending；fetch+decode+key 复用 poll_images
        // 现有路径（painter 查找经 R1794 Part A 已按 image_resource_key 对齐）。
        let css_urls: Vec<String> = extract_css_image_urls(&self.css)
            .into_iter()
            .chain(extract_html_css_image_urls(html))
            .collect();
        for src in css_urls {
            if src.starts_with("data:") {
                // R1987：CSS url(data:) 同 <img src=data:>，直接解码入缓存（无 fetch）。
                // s310：data: 恒进程内解码，动画资产携带时间线装载（同 img src 臂）。
                if let Ok((data, anim)) = decode_data_uri_animation(&src) {
                    let key = image_resource_key(&src, None);
                    insert_image_decoded(webview.image_cache(), ImageKey::new(key), data, anim);
                }
                continue;
            }
            let abs = match base.as_ref().and_then(|b| b.join(&src).ok()) {
                Some(u) => u.to_string(),
                None => src,
            };
            // <img src> 与 CSS url() 可能指向同一资源：去重（S6：与 img 循环共用 seen 集合）
            if !seen.insert(abs.clone()) {
                continue;
            }
            let key = image_resource_key(&abs, None);
            if webview.image_cache().get(&ImageKey::new(key)).is_some() {
                continue;
            }
            self.img_pending
                .push((abs.clone(), key, host.fetch_bytes_meta(&abs, ResourceFetchMeta::IMAGE)));
        }
        self.begin_element_resource_fetch(host);
        if self.img_pending.is_empty() && self.lazy_urls.is_empty() && self.resource_pending.is_empty() {
            self.stage = PageLoadStage::Complete;
        } else if !self.img_pending.is_empty() || !self.resource_pending.is_empty() {
            tracing::info!(
                url = %self.url,
                count = self.img_pending.len(),
                resources = self.resource_pending.len(),
                lazy = self.lazy_urls.len(),
                "page load: fetch images and resource elements"
            );
            self.stage = PageLoadStage::FetchingImages;
        } else {
            self.begin_lazy_image_fetch(host);
        }
    }

    fn begin_lazy_image_fetch(&mut self, host: &mut dyn AsyncFetchHost) {
        if self.lazy_urls.is_empty() {
            return;
        }
        tracing::info!(url = %self.url, count = self.lazy_urls.len(), "page load: fetch lazy images");
        for abs in self.lazy_urls.drain(..) {
            let key = image_resource_key(&abs, None);
            // `loading=lazy` 仅在初始关键资源完成后启动，且不应与可见图片竞争。
            let mut meta = ResourceFetchMeta::IMAGE;
            meta.priority = 1;
            self.lazy_img_pending
                .push((abs.clone(), key, host.fetch_bytes_meta(&abs, meta)));
        }
    }

    fn begin_element_resource_fetch(&mut self, host: &mut dyn AsyncFetchHost) {
        let Some(html) = self.html.as_deref() else {
            return;
        };
        let base = url::Url::parse(&self.url).ok();
        for (index, resource) in extract_media_resources(html).into_iter().enumerate() {
            let abs = match base.as_ref().and_then(|base| base.join(&resource.src).ok()) {
                Some(url) => url.to_string(),
                None => resource.src,
            };
            self.resource_pending.push((
                index,
                resource.kind,
                abs.clone(),
                host.fetch_bytes_meta(&abs, ResourceFetchMeta::MEDIA),
            ));
        }
    }

    fn poll_lazy_images(&mut self, webview: &mut WebView, budget_ms: f64, changed: &mut bool) {
        if self.lazy_img_pending.is_empty() {
            if self.stage == PageLoadStage::Complete && !self.lazy_urls.is_empty() {
                return;
            }
            return;
        }
        let mut sizes: HashMap<u64, (f32, f32)> = webview.cached_image_sizes().clone();
        let mut ratios: HashMap<u64, f32> = webview.cached_image_ratios().clone();
        let mut no_ratio: HashMap<u64, (Option<f32>, Option<f32>)> = webview.cached_image_no_ratio().clone();
        self.lazy_img_pending.retain(|(url, key, rx)| {
            if let Ok(result) = rx.try_recv() {
                match result {
                    Ok(bytes) => {
                        match decode_image_with_animation(&bytes) {
                            Ok((img, anim)) => {
                                // 非 BothAbs SVG 进 no_ratio（default object size sizing）；其余进 sizes。
                                let intrinsic_ratio = img.intrinsic_ratio();
                                if let Some(r) = intrinsic_ratio {
                                    ratios.insert(*key, r);
                                } else {
                                    let (w, h) = (img.width as f32, img.height as f32);
                                    sizes.insert(*key, (w, h));
                                    if let Some(dims) = img.no_ratio_intrinsic() {
                                        no_ratio.insert(*key, dims);
                                    }
                                }
                                self.resource_element_events.push(ResourceElementEvent {
                                    tag: "img",
                                    url: url.clone(),
                                    outcome: ResourceElementOutcome::Loaded,
                                    natural_width: img.width,
                                    natural_height: img.height,
                                    media_duration_ms: None,
                                });
                                // s310：动画资产携带时间线装载（帧推进由 paint 侧
                                // cache get() 墙钟臂承接，见 image_decoder 装载臂注释）。
                                insert_image_decoded(webview.image_cache(), ImageKey::new(*key), img, anim);
                            }
                            Err(e) => {
                                tracing::warn!("lazy image {url} decode failed: {e}");
                                self.failed_resources.push(FailedResource {
                                    kind: "image",
                                    url: url.clone(),
                                });
                                self.resource_element_events.push(ResourceElementEvent {
                                    tag: "img",
                                    url: url.clone(),
                                    outcome: ResourceElementOutcome::Error,
                                    natural_width: 0,
                                    natural_height: 0,
                                    media_duration_ms: None,
                                });
                            }
                        }
                    }
                    Err(e) => {
                        tracing::warn!("lazy image {url} fetch failed: {e}");
                        self.failed_resources.push(FailedResource {
                            kind: "image",
                            url: url.clone(),
                        });
                        self.resource_element_events.push(ResourceElementEvent {
                            tag: "img",
                            url: url.clone(),
                            outcome: ResourceElementOutcome::Error,
                            natural_width: 0,
                            natural_height: 0,
                            media_duration_ms: None,
                        });
                    }
                }
                *changed = true;
                false
            } else {
                true
            }
        });
        if !sizes.is_empty() {
            webview.set_image_sizes(sizes);
            self.budget_pending = true;
        }
        if !ratios.is_empty() {
            webview.set_image_ratios(ratios);
        }
        if !no_ratio.is_empty() {
            webview.set_image_no_ratio(no_ratio);
        }
        if self.lazy_img_pending.is_empty() {
            let _ = self.advance_render(webview, budget_ms);
        }
    }

    fn poll_images(&mut self, webview: &mut WebView, budget_ms: f64, changed: &mut bool) {
        if self.stage != PageLoadStage::FetchingImages {
            return;
        }
        let mut image_changed = false;
        let mut sizes: HashMap<u64, (f32, f32)> = webview.cached_image_sizes().clone();
        let mut ratios: HashMap<u64, f32> = webview.cached_image_ratios().clone();
        let mut no_ratio: HashMap<u64, (Option<f32>, Option<f32>)> = webview.cached_image_no_ratio().clone();
        self.img_pending.retain(|(url, key, rx)| {
            if let Ok(result) = rx.try_recv() {
                match result {
                    Ok(bytes) => match decode_image_with_animation(&bytes) {
                        Ok((img, anim)) => {
                            let natural_width = img.width;
                            let natural_height = img.height;
                            // 非 BothAbs SVG 进 no_ratio（default object size sizing）；其余进 sizes。
                            if let Some(r) = img.intrinsic_ratio() {
                                ratios.insert(*key, r);
                            } else {
                                let (w, h) = (img.width as f32, img.height as f32);
                                sizes.insert(*key, (w, h));
                                if let Some(dims) = img.no_ratio_intrinsic() {
                                    no_ratio.insert(*key, dims);
                                }
                            }
                            // s310：动画资产携带时间线装载（同 poll_lazy_images 臂）。
                            insert_image_decoded(webview.image_cache(), ImageKey::new(*key), img, anim);
                            self.resource_element_events.push(ResourceElementEvent {
                                tag: "img",
                                url: url.clone(),
                                outcome: ResourceElementOutcome::Loaded,
                                natural_width,
                                natural_height,
                                media_duration_ms: None,
                            });
                        }
                        Err(e) => {
                            tracing::warn!("image {url} decode failed: {e}");
                            self.failed_resources.push(FailedResource {
                                kind: "image",
                                url: url.clone(),
                            });
                            self.resource_element_events.push(ResourceElementEvent {
                                tag: "img",
                                url: url.clone(),
                                outcome: ResourceElementOutcome::Error,
                                natural_width: 0,
                                natural_height: 0,
                                media_duration_ms: None,
                            });
                        }
                    },
                    Err(e) => {
                        tracing::warn!("image {url} fetch failed: {e}");
                        self.failed_resources.push(FailedResource {
                            kind: "image",
                            url: url.clone(),
                        });
                        self.resource_element_events.push(ResourceElementEvent {
                            tag: "img",
                            url: url.clone(),
                            outcome: ResourceElementOutcome::Error,
                            natural_width: 0,
                            natural_height: 0,
                            media_duration_ms: None,
                        });
                    }
                }
                image_changed = true;
                false
            } else {
                true
            }
        });
        *changed |= image_changed;
        if !sizes.is_empty() {
            webview.set_image_sizes(sizes);
        }
        if !ratios.is_empty() {
            webview.set_image_ratios(ratios);
        }
        if !no_ratio.is_empty() {
            webview.set_image_no_ratio(no_ratio);
        }
        if image_changed && self.stage == PageLoadStage::FetchingImages {
            let remaining = self.img_pending.len();
            tracing::info!(
                url = %self.url,
                remaining,
                "page load: image batch ready, incremental render"
            );
            self.budget_pending = true;
        }
        if self.img_pending.is_empty() && self.resource_pending.is_empty() {
            tracing::info!(url = %self.url, "page load: all eager images ready, final render");
            self.stage = PageLoadStage::Complete;
            self.budget_pending = true;
            *changed = true;
            let _ = self.advance_render(webview, budget_ms);
        }
    }

    fn poll_element_resources(&mut self, webview: &mut WebView, budget_ms: f64, changed: &mut bool) {
        if self.stage != PageLoadStage::FetchingImages {
            return;
        }
        self.resource_pending.retain(|(index, kind, url, rx)| {
            let Ok(result) = rx.try_recv() else {
                return true;
            };
            let (outcome, fetched) = match &result {
                Ok(bytes) => (ResourceElementOutcome::Available, Some(bytes)),
                Err(_) => (ResourceElementOutcome::Error, None),
            };
            if let Err(error) = &result {
                tracing::warn!(tag = kind.tag_name(), "resource {url} fetch failed: {error}");
                self.failed_resources.push(FailedResource {
                    kind: kind.tag_name(),
                    url: url.clone(),
                });
            }
            // media-playback M2a：video 资源 fetch 成功 → 容器时长/首帧真值探针
            //（webm/VP9 头 + 首帧；其余格式 None/0——语义层回落 headless 近似）。
            // 真值经 ResourceElementEvent 链喂语义层 duration/videoWidth（RFC §3.1）；
            // 首帧 RGBA 注入 ImageCache（painter video 通路同键）——生产侧出图。
            // M2c 后续：settle 同时登记播放注册表——video 源字节（video 面）+ audio
            // 源（symphonia 面内 mp3/vorbis；`<audio>` 与纯音频 video 共用）——切片 5a
            // 契约落地（此前生产调用方缺失，桥 play 仅测试面可达）。
            let (media_duration_ms, natural_width, natural_height) = match (fetched, kind) {
                (Some(bytes), MediaResourceElementKind::Video) => {
                    if let Ok(mut reg) = webview.video_players().lock() {
                        reg.register_source(url, bytes.clone());
                        reg.register_audio_source(url, bytes.clone());
                    }
                    match probe_video_media_meta(bytes) {
                        Some((duration_ms, w, h, rgba)) => {
                            // 帧上屏注入（M1b harness 同款两段式）：键 = image_resource_key
                            //（绝对 URL，与 painter document_url 解析后一致）。
                            let frame_key = ImageKey::new(image_resource_key(url, None));
                            if let Ok(data) = zero_render_foundation::image_cache::ImageData::from_rgba(rgba, w, h) {
                                webview.image_cache().insert_with_key(frame_key, data);
                                *changed = true;
                            }
                            (Some(duration_ms), w, h)
                        }
                        None => (None, 0, 0),
                    }
                }
                (Some(bytes), MediaResourceElementKind::Audio) => {
                    if let Ok(mut reg) = webview.video_players().lock() {
                        reg.register_audio_source(url, bytes.clone());
                    }
                    (None, 0, 0)
                }
                _ => (None, 0, 0),
            };
            self.resource_settled.push((
                *index,
                ResourceElementEvent {
                    tag: kind.tag_name(),
                    url: url.clone(),
                    outcome,
                    natural_width,
                    natural_height,
                    media_duration_ms,
                },
            ));
            *changed = true;
            false
        });
        if self.resource_pending.is_empty() {
            self.resource_settled.sort_by_key(|(index, _)| *index);
            self.resource_element_events
                .extend(self.resource_settled.drain(..).map(|(_, event)| event));
        }
        if self.resource_pending.is_empty() && self.img_pending.is_empty() {
            self.stage = PageLoadStage::Complete;
            self.budget_pending = true;
            *changed = true;
            let _ = self.advance_render(webview, budget_ms);
        }
    }
}

/// 从原始 HTML 中提取首个 `<title>` 文本（首帧解析前快速设置标签页标题）。
///
/// R3351：修复三项静默错误（旧实现 `find("<title")` + 首 `>` 截断）：
/// ① **HTML 注释内的 `<title>`**——旧实现命中注释里的 `<title>old</title>`
///   （SSR 模板 / CMS 元数据注释高频），误把注释文本当标题。真实页面如
///   `<!-- <title>old</title> --><title>new</title>` 旧得 "old"（静默错误标签页标题）。
/// ② **`<title>` 起始标签属性中的 `>`**——如 `<title data-x="a>b">` 旧把属性内 `>` 当
///   标签结束，截断错误。
/// ③ **大小写不敏感的结束标签**——旧用 `lower_rest.find("</title>")` 已小写化故已正确，
///   本实现沿用（`</TITLE>` 等同匹配）。
///
/// 实现：手写轻量扫描器——跳过 `<!-- ... -->` 注释块后定位首个 `<title` 起始标签，
/// 经「引号感知」跳过属性找到标签闭合 `>`，再取到 `</title>` 间的文本（trim）。
/// 仅做首帧快速路径，不替代完整解析后的权威标题（DOM `<title>` 元素）。
fn extract_document_title(html: &str) -> Option<String> {
    let bytes = html.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        // 跳过 HTML 注释块 `<!-- ... -->`——注释内的 `<title>` 不应被当作标题元素。
        if bytes[i..].starts_with(b"<!--") {
            // 找匹配的 `-->`；未闭合则视为无标题（注释吞噬到末尾）。
            let end = html[i + 4..].find("-->")?;
            i = (i + 4 + end + 3).min(len);
            continue;
        }
        // 命中 `<title` 起始标签（大小写不敏感；后须跟空白 / `>` / `/`，避免误匹配
        // `<titlebar` 等自定义串）。HTML tag 名 ASCII 大小写不敏感（spec）。
        let is_title_start = bytes.get(i..i + 6).is_some_and(|t| t.eq_ignore_ascii_case(b"<title"))
            && bytes
                .get(i + 6)
                .is_some_and(|c| c.is_ascii_whitespace() || *c == b'>' || *c == b'/');
        if is_title_start {
            // 经「引号感知」扫描找到起始标签的闭合 `>`——属性值内的 `>`（如 `data-x="a>b"`）不计。
            let mut j = i + 6;
            let mut in_quote: Option<u8> = None;
            while j < len {
                let c = bytes[j];
                match in_quote {
                    Some(q) if c == q => in_quote = None,
                    Some(_) => {}
                    None if c == b'"' || c == b'\'' => in_quote = Some(c),
                    None if c == b'>' => break,
                    _ => {}
                }
                j += 1;
            }
            if j >= len {
                return None; // 起始标签未闭合
            }
            let content_start = j + 1;
            // 取内容到闭合 `</title>`（大小写不敏感）。
            let rest = html.get(content_start..)?;
            let lower_rest = rest.to_ascii_lowercase();
            let end_rel = lower_rest.find("</title>")?;
            let title = rest[..end_rel].trim();
            return if title.is_empty() {
                None
            } else {
                Some(title.to_string())
            };
        }
        // 单字节推进（ASCII 安全——`<` 只匹配单字节，UTF-8 多字节序列不含 ASCII 字节）。
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::sync::mpsc::{Receiver, Sender, channel};

    use crate::{WebView, WebViewConfig};
    use zero_page_runtime::{AsyncFetchHost, ResourceFetchMeta};
    use zero_render_foundation::font::loader::FontLoader;
    use zero_render_foundation::primitive::FontId;

    /// 读写进程级环境变量（`ZW_FONT_UNICODE_RANGE`）的测试互斥锁——Rust test harness
    /// 同进程并行跑用例，env 是全局资源，须跨测试串行（guidelines #19）。
    static ENV_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// 进程级 env 的 RAII 还原——测试 panic 时也能恢复默认（变量未设）状态。
    struct EnvVarGuard(&'static str);

    impl EnvVarGuard {
        fn set(name: &'static str, value: &str) -> Self {
            // edition 2024：env 修改为 unsafe；调用方持 ENV_TEST_LOCK 期间无并发读者。
            unsafe { std::env::set_var(name, value) };
            Self(name)
        }
    }

    impl Drop for EnvVarGuard {
        fn drop(&mut self) {
            unsafe { std::env::remove_var(self.0) };
        }
    }

    /// 记录 fetch 调用并立即返回结果的 mock 宿主。
    struct MockFetchHost {
        calls: Vec<String>,
        preconnects: Vec<String>,
        dns_prefetches: Vec<String>,
        text_body: Result<String, String>,
        bytes_body: Result<Vec<u8>, String>,
    }

    impl MockFetchHost {
        fn new() -> Self {
            Self {
                calls: Vec::new(),
                preconnects: Vec::new(),
                dns_prefetches: Vec::new(),
                text_body: Ok(String::new()),
                bytes_body: Ok(Vec::new()),
            }
        }

        fn with_text(mut self, body: impl Into<String>) -> Self {
            self.text_body = Ok(body.into());
            self
        }

        fn with_bytes(mut self, body: Vec<u8>) -> Self {
            self.bytes_body = Ok(body);
            self
        }
    }

    impl AsyncFetchHost for MockFetchHost {
        fn preconnect(&mut self, origin: &str) {
            self.preconnects.push(origin.to_string());
        }

        fn dns_prefetch(&mut self, origin: &str) {
            self.dns_prefetches.push(origin.to_string());
        }

        fn fetch_text_meta(&mut self, url: &str, _: ResourceFetchMeta) -> Receiver<Result<String, String>> {
            self.calls.push(url.to_string());
            let (tx, rx) = channel();
            let _ = tx.send(self.text_body.clone());
            rx
        }

        fn fetch_bytes_meta(&mut self, url: &str, _: ResourceFetchMeta) -> Receiver<Result<Vec<u8>, String>> {
            self.calls.push(url.to_string());
            let (tx, rx) = channel();
            let _ = tx.send(self.bytes_body.clone());
            rx
        }
    }

    /// 完成时序可控的文本抓取宿主：fetch 仅登记 URL 并返回未发送的 channel，测试按
    /// 任意顺序 `release` 触发完成——模拟真实网络乱序回包（表大小/缓存时序摆布完成序）。
    struct DeferredTextFetchHost {
        calls: Vec<String>,
        /// 未决 fetch 的 `(绝对 URL, sender)`，release 按 URL 后缀取用。
        senders: Vec<(String, Sender<Result<String, String>>)>,
    }

    impl DeferredTextFetchHost {
        fn new() -> Self {
            Self {
                calls: Vec::new(),
                senders: Vec::new(),
            }
        }

        /// 让 url 以 `url_suffix` 结尾的未决 fetch 完成（同一 URL 仅 fetch 一次）。
        fn release(&mut self, url_suffix: &str, result: Result<String, String>) {
            let idx = self
                .senders
                .iter()
                .position(|(u, _)| u.ends_with(url_suffix))
                .unwrap_or_else(|| panic!("no pending text fetch ending with {url_suffix}: {:?}", self.senders));
            let (_, tx) = self.senders.remove(idx);
            let _ = tx.send(result);
        }

        /// tick 推进到 `FetchingStylesheets`（外链样式表 fetch 已全部发出）。
        fn tick_to_fetching_stylesheets(load: &mut AsyncPageLoad, wv: &mut WebView, host: &mut Self) {
            for _ in 0..10 {
                if load.stage() == PageLoadStage::FetchingStylesheets {
                    return;
                }
                let _ = load.tick(wv, host, 500.0);
            }
            panic!("did not reach FetchingStylesheets");
        }
    }

    impl AsyncFetchHost for DeferredTextFetchHost {
        fn fetch_text_meta(&mut self, url: &str, _: ResourceFetchMeta) -> Receiver<Result<String, String>> {
            self.calls.push(url.to_string());
            let (tx, rx) = channel();
            self.senders.push((url.to_string(), tx));
            rx
        }

        fn fetch_bytes_meta(&mut self, url: &str, _: ResourceFetchMeta) -> Receiver<Result<Vec<u8>, String>> {
            self.calls.push(url.to_string());
            let (tx, rx) = channel();
            let _ = tx.send(Err("no bytes expected in this test".to_string()));
            rx
        }
    }

    #[test]
    fn font_fetch_uses_one_decodable_source_per_face() {
        // p 引用 Test 族（使用即取门禁下 source 选择只在被引用 face 上验证）。
        let html = r#"<style>@font-face { font-family: Test; src: url(test.eot), url(test.woff), url(test.ttf), url(test.svg); } p { font-family: Test; }</style>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/page", html.to_string());
        let mut host = MockFetchHost::new();

        load.begin_font_fetch(&mut host);

        assert_eq!(host.calls, ["https://example.com/test.ttf"]);
        assert_eq!(load.font_pending.len(), 1);
    }

    /// 使用即取门禁——family 从未被任何 font-family 声明引用的 @font-face 不抓取。
    /// CSS Fonts 4 §5.2（https://drafts.csswg.org/css-fonts-4/#font-descendant-match-era）：
    /// face 只有被元素 computed font-family 引用才可能被选中，从未引用的 face 永不加载。
    #[test]
    fn font_fetch_skips_family_never_referenced_by_css() {
        let html = r#"<html><head><style>
            @font-face { font-family: UnusedFont; src: url(unused.woff); }
            @font-face { font-family: UsedFont; src: url(used.woff); }
            p { font-family: UsedFont; }
            </style></head><body><p>hello</p></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(vec![1, 2, 3]);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert!(
            host.calls.iter().any(|u| u.ends_with("used.woff")),
            "被引用 family 应抓取: {:?}",
            host.calls
        );
        assert!(
            !host.calls.iter().any(|u| u.ends_with("unused.woff")),
            "未被引用 family 不应抓取: {:?}",
            host.calls
        );
    }

    /// 使用即取门禁的 unicode-range 侧——页面文本无码点命中的范围子集不抓取，命中子集照常。
    /// CSS Fonts 4 §4（https://drafts.csswg.org/css-fonts-4/#unicode-range-desc）：unicode-range
    /// 把 face 限制到码点区间，文本不出现在区间内的子集永不参与匹配。
    /// 依赖 `ZW_FONT_UNICODE_RANGE` 默认值，与改写该变量的测试经 ENV_TEST_LOCK 串行。
    #[test]
    fn font_fetch_skips_unicode_range_subsets_without_matching_text() {
        let _env_lock = ENV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let html = r#"<html><head><style>
            @font-face { font-family: Subset; src: url(latin.woff); unicode-range: U+0-7F; }
            @font-face { font-family: Subset; src: url(cyrillic.woff); unicode-range: U+400-4FF; }
            p { font-family: Subset; }
            </style></head><body><p>latin only</p></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(vec![1, 2, 3]);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert!(
            host.calls.iter().any(|u| u.ends_with("latin.woff")),
            "文本命中范围子集应抓取: {:?}",
            host.calls
        );
        assert!(
            !host.calls.iter().any(|u| u.ends_with("cyrillic.woff")),
            "文本未命中范围子集不应抓取: {:?}",
            host.calls
        );
    }

    /// D1/TV-01：font-family 声明含 var()（直接或与合法兄弟族名混列）时保守处理——
    /// var() 在 computed value 阶段替换、静态提取解析不到最终族名，该声明视为「可能
    /// 引用任何已声明族」：var() 间接引用的 face 与同列表兄弟族 face 均不跳过抓取。
    #[test]
    fn font_fetch_fetches_faces_referenced_via_var() {
        let html = r#"<html><head><style>
            @font-face { font-family: VarFace; src: url(varface.woff); }
            @font-face { font-family: SiblingFace; src: url(sibling.woff); }
            :root { --sans: VarFace; }
            p { font-family: var(--sans); }
            q { font-family: SiblingFace, var(--mixed); }
            </style></head><body><p>hello</p></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(vec![1, 2, 3]);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert!(
            host.calls.iter().any(|u| u.ends_with("varface.woff")),
            "var() 间接引用的 face 应抓取: {:?}",
            host.calls
        );
        assert!(
            host.calls.iter().any(|u| u.ends_with("sibling.woff")),
            "var() 污染声明中的合法兄弟族 face 应抓取: {:?}",
            host.calls
        );
    }

    /// 普通脚本不含字体 API 时不构成动态字体来源：族维度照常启用，未引用 face 跳过。
    #[test]
    fn font_fetch_skips_unreferenced_family_for_script_without_font_api() {
        let html = r#"<html><head><style>
            @font-face { font-family: UnusedFont; src: url(unused.woff); }
            @font-face { font-family: UsedFont; src: url(used.woff); }
            p { font-family: UsedFont; }
            </style></head><body><p>hello</p><script>var injected = 1;</script></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(vec![1, 2, 3]);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert!(
            !host.calls.iter().any(|u| u.ends_with("unused.woff")),
            "脚本不触达字体 API 时未引用 face 应跳过: {:?}",
            host.calls
        );
        assert!(
            host.calls.iter().any(|u| u.ends_with("used.woff")),
            "静态引用 face 照常抓取: {:?}",
            host.calls
        );
    }

    /// 脚本触达字体 API（style.fontFamily）→ 族维度停用，未引用 face 照常抓取。
    #[test]
    fn font_fetch_keeps_unreferenced_family_when_script_uses_font_api() {
        let html = r#"<html><head><style>
            @font-face { font-family: UnusedFont; src: url(unused.woff); }
            </style></head><body><p>hello</p><script>document.body.style.fontFamily = "UnusedFont";</script></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(vec![1, 2, 3]);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert!(
            host.calls.iter().any(|u| u.ends_with("unused.woff")),
            "脚本触达字体 API 时族维度停用，未被静态引用的 face 照常抓取: {:?}",
            host.calls
        );
    }

    /// 静态 `style` 属性不构成动态来源：无脚本时族维度照常启用，未引用 face 跳过；
    /// inline style 的 `font-family` 引用经 extract_html_style_text 被族名提取覆盖。
    #[test]
    fn font_fetch_style_attribute_does_not_disable_family_gate() {
        let html = r#"<html><head><style>
            @font-face { font-family: UnusedFont; src: url(unused.woff); }
            @font-face { font-family: UsedFont; src: url(used.woff); }
            @font-face { font-family: InlineFont; src: url(inline.woff); }
            p { font-family: UsedFont; }
            </style></head><body>
            <p style="color: red">hello</p>
            <span style="font-family: InlineFont">inline</span>
            </body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(vec![1, 2, 3]);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert!(
            !host.calls.iter().any(|u| u.ends_with("unused.woff")),
            "静态 style 属性不停用族维度，未引用 face 应跳过: {:?}",
            host.calls
        );
        assert!(
            host.calls.iter().any(|u| u.ends_with("used.woff")),
            "CSS 引用的 face 应抓取: {:?}",
            host.calls
        );
        assert!(
            host.calls.iter().any(|u| u.ends_with("inline.woff")),
            "inline style 声明的族引用应纳入使用侧提取: {:?}",
            host.calls
        );
    }

    /// unicode-range 文本侧只取渲染可见文本：脚本/样式/注释里的码点不命中分片子集。
    #[test]
    fn font_fetch_unicode_range_ignores_script_and_style_text() {
        let _env_lock = ENV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let html = r#"<html><head><style>
            @font-face { font-family: Subset; src: url(visible.woff); unicode-range: U+2605-2606; }
            @font-face { font-family: Subset; src: url(scriptonly.woff); unicode-range: U+2607-2608; }
            p { font-family: Subset; }
            </style></head><body>
            <p>★</p>
            <script>var s = "☇";</script>
            <div hidden>☇</div>
            <div style="display: none">☇</div>
            </body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(vec![1, 2, 3]);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert!(
            host.calls.iter().any(|u| u.ends_with("visible.woff")),
            "可见文本命中的 unicode-range 分片应抓取: {:?}",
            host.calls
        );
        assert!(
            !host.calls.iter().any(|u| u.ends_with("scriptonly.woff")),
            "仅出现在脚本/隐藏节点的码点不应触发分片抓取: {:?}",
            host.calls
        );
    }

    /// D3：`ZW_FONT_UNICODE_RANGE=0`（渲染侧 FontLoader 不登记 unicode-range、face 不受限）
    /// 时门禁不再按 range 维度跳过——两开关配对，否则「渲染侧本可用而资源未抓取」。
    #[test]
    fn font_fetch_unicode_range_dimension_follows_renderer_switch() {
        // 进程级 env 与读同一变量的测试互斥（跨模块串行，guidelines #19）。
        let _env_lock = ENV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVarGuard::set("ZW_FONT_UNICODE_RANGE", "0");
        let html = r#"<html><head><style>
            @font-face { font-family: Subset; src: url(latin.woff); unicode-range: U+0-7F; }
            @font-face { font-family: Subset; src: url(cyrillic.woff); unicode-range: U+400-4FF; }
            p { font-family: Subset; }
            </style></head><body><p>latin only</p></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(vec![1, 2, 3]);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert!(
            host.calls.iter().any(|u| u.ends_with("cyrillic.woff")),
            "渲染侧解除 range 限制后门禁不得按 range 跳过: {:?}",
            host.calls
        );
    }

    /// TV-02：unicode-range 端点为闭区间（CSS Fonts 4 §4.5 "inclusive start and end
    /// codepoints"）——文本命中区间端点的 face 抓取；文本在区间外的不抓取；非法 range
    /// 使整条声明被忽略 → face 视为无范围限制照常抓取。区间取 U+26xx 避开文档全部
    /// ASCII 字符（即便文本侧含样式文本也不得落入区间）。依赖 `ZW_FONT_UNICODE_RANGE`
    /// 默认值，经 ENV_TEST_LOCK 串行。
    #[test]
    fn font_fetch_unicode_range_endpoints_inclusive_and_invalid_range_unrestricted() {
        let _env_lock = ENV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let html = r#"<html><head><style>
            @font-face { font-family: Incl; src: url(incl.woff); unicode-range: U+2605-2606; }
            @font-face { font-family: Excl; src: url(excl.woff); unicode-range: U+2607-2608; }
            @font-face { font-family: BadRange; src: url(bad.woff); unicode-range: U+GG; }
            p { font-family: Incl; }
            q { font-family: Excl; }
            r { font-family: BadRange; }
            </style></head><body><p>★</p><q>★</q><r>★</r></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(vec![1, 2, 3]);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert!(
            host.calls.iter().any(|u| u.ends_with("incl.woff")),
            "文本命中区间端点（★ U+2605 ∈ U+2605-2606）应抓取: {:?}",
            host.calls
        );
        assert!(
            !host.calls.iter().any(|u| u.ends_with("excl.woff")),
            "文本在区间外（U+2605 ∉ U+2607-2608）不应抓取: {:?}",
            host.calls
        );
        assert!(
            host.calls.iter().any(|u| u.ends_with("bad.woff")),
            "非法 range 整条声明被忽略，face 无范围限制应照常抓取: {:?}",
            host.calls
        );
    }

    #[test]
    fn preconnect_hint_is_submitted_without_fetching_a_resource() {
        let mut load = AsyncPageLoad::from_html("https://example.com/page", String::new());
        let mut host = MockFetchHost::new();

        load.begin_preload_hints(r#"<link rel="preconnect" href="https://cdn.example.test">"#, &mut host);

        assert_eq!(host.preconnects, ["https://cdn.example.test/"]);
        assert!(host.calls.is_empty());
    }

    #[test]
    fn dns_prefetch_hint_is_submitted_without_fetching_a_resource() {
        let mut load = AsyncPageLoad::from_html("https://example.com/page", String::new());
        let mut host = MockFetchHost::new();

        load.begin_preload_hints(
            r#"<link rel="dns-prefetch" href="https://cdn.example.test/path">"#,
            &mut host,
        );

        assert_eq!(host.dns_prefetches, ["https://cdn.example.test/"]);
        assert!(host.calls.is_empty());
    }

    struct ErrFetchHost;

    impl AsyncFetchHost for ErrFetchHost {
        fn fetch_text_meta(&mut self, url: &str, _: ResourceFetchMeta) -> Receiver<Result<String, String>> {
            let (tx, rx) = channel();
            let _ = tx.send(Err(format!("fail: {url}")));
            rx
        }

        fn fetch_bytes_meta(&mut self, url: &str, _: ResourceFetchMeta) -> Receiver<Result<Vec<u8>, String>> {
            let (tx, rx) = channel();
            let _ = tx.send(Err(format!("fail: {url}")));
            rx
        }
    }

    /// 保持字节请求为 pending，用于验证等待资源期间不会重复重绘。
    struct PendingBytesFetchHost {
        senders: Vec<std::sync::mpsc::Sender<Result<Vec<u8>, String>>>,
    }

    impl AsyncFetchHost for PendingBytesFetchHost {
        fn fetch_text_meta(&mut self, _: &str, _: ResourceFetchMeta) -> Receiver<Result<String, String>> {
            let (_tx, rx) = channel();
            rx
        }

        fn fetch_bytes_meta(&mut self, _: &str, _: ResourceFetchMeta) -> Receiver<Result<Vec<u8>, String>> {
            let (tx, rx) = channel();
            self.senders.push(tx);
            rx
        }
    }

    struct DocumentRequestHost {
        request: Option<(String, String, Option<Vec<u8>>)>,
    }

    impl AsyncFetchHost for DocumentRequestHost {
        fn fetch_document(&mut self, url: &str, method: &str, body: Option<&[u8]>) -> Receiver<Result<String, String>> {
            self.request = Some((url.to_string(), method.to_string(), body.map(Vec::from)));
            let (tx, rx) = channel();
            let _ = tx.send(Ok(
                "<html><head><title>posted</title></head><body></body></html>".to_string()
            ));
            rx
        }

        fn fetch_text_meta(&mut self, _: &str, _: ResourceFetchMeta) -> Receiver<Result<String, String>> {
            let (_tx, rx) = channel();
            rx
        }

        fn fetch_bytes_meta(&mut self, _: &str, _: ResourceFetchMeta) -> Receiver<Result<Vec<u8>, String>> {
            let (_tx, rx) = channel();
            rx
        }
    }

    #[test]
    fn redirected_document_url_replaces_base_before_response_processing() {
        let mut load = AsyncPageLoad::start("https://start.example/page");
        load.set_document_url("https://final.example/page");
        assert_eq!(load.url, "https://final.example/page");
        load.stage = PageLoadStage::FirstPaint;
        load.set_document_url("https://too-late.example/page");
        assert_eq!(load.url, "https://final.example/page");
    }

    #[test]
    fn document_request_forwards_method_and_body() {
        let mut load =
            AsyncPageLoad::start_request("https://example.com/submit", "POST", Some(b"name=zero&go=1".to_vec()));
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = DocumentRequestHost { request: None };
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert_eq!(
            host.request,
            Some((
                "https://example.com/submit".to_string(),
                "POST".to_string(),
                Some(b"name=zero&go=1".to_vec()),
            ))
        );
        assert_eq!(wv.title(), Some("posted"));
    }

    #[test]
    fn begin_stylesheet_fetch_issues_parallel_requests() {
        let html = r#"<html><head>
            <link rel="stylesheet" href="a.css">
            <link rel="stylesheet" href="b.css">
            </head><body></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_text("x");
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert_eq!(host.calls.len(), 2);
        let expected: HashSet<_> = ["https://example.com/a.css", "https://example.com/b.css"]
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(host.calls.into_iter().collect::<HashSet<_>>(), expected);
    }

    #[test]
    fn begin_image_fetch_issues_parallel_requests() {
        let html = r#"<html><body>
            <img src="i1.png"><img src="i2.png">
            </body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new();
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert_eq!(host.calls.len(), 2);
        assert!(host.calls.iter().any(|u| u.ends_with("i1.png")));
        assert!(host.calls.iter().any(|u| u.ends_with("i2.png")));
    }

    /// 宿主延后模式：样式就绪后停在 StyledPaint，字体/图片不在自动路径发起，直到
    /// 宿主脚本阶段结束后显式调用 begin_noncritical_fetches。
    #[test]
    fn deferred_noncritical_fetches_wait_for_host_trigger() {
        let html = r#"<html><head><style>
            @font-face { font-family: DeferredFont; src: url(deferred.woff); }
            p { font-family: DeferredFont; }
            </style></head><body><p>hi</p><img src="deferred.png"></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        load.set_defer_noncritical_fetches(true);
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(vec![1, 2, 3]);
        for _ in 0..10 {
            let _ = load.tick(&mut wv, &mut host, 500.0);
            if load.stage() == PageLoadStage::StyledPaint && !load.budget_pending {
                break;
            }
        }
        assert_eq!(load.stage(), PageLoadStage::StyledPaint, "延后模式应停在 StyledPaint");
        for _ in 0..3 {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert!(
            host.calls.is_empty(),
            "宿主未触发前不得自动抓取字体/图片: {:?}",
            host.calls
        );
        assert!(load.is_active(), "延后模式下非关键资源未启动不得判完成");

        load.begin_noncritical_fetches(&mut wv, &mut host);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert!(
            host.calls.iter().any(|u| u.ends_with("deferred.woff")),
            "触发后应抓取字体: {:?}",
            host.calls
        );
        assert!(
            host.calls.iter().any(|u| u.ends_with("deferred.png")),
            "触发后应抓取图片: {:?}",
            host.calls
        );
    }

    #[test]
    fn pending_images_do_not_trigger_repeated_renders() {
        let html = r#"<html><body><img src="pending.png"></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = PendingBytesFetchHost { senders: Vec::new() };

        for _ in 0..10 {
            let _ = load.tick(&mut wv, &mut host, 500.0);
            if load.stage == PageLoadStage::FetchingImages && load.render_session.is_none() && !load.budget_pending {
                break;
            }
        }

        assert_eq!(load.stage, PageLoadStage::FetchingImages);
        assert!(load.render_session.is_none());
        assert!(!load.budget_pending);
        assert!(!load.tick(&mut wv, &mut host, 500.0));
        assert!(!load.budget_pending);
    }

    /// t-zinc 常驻回归：预算会话推进期间经 [`AsyncPageLoad::sync_html`] 同步进
    /// loader 的 DOM 突变，不因会话完成换代报废——完成点检测源漂移重挂
    /// `budget_pending`，下一带从最新 html 重渲染（2026-11-04 github.com/trending
    /// collapsed stale 75s 不自愈形态：band 后几何回退、resize 才归位，zinc-live4
    /// 活体证据）。
    #[test]
    fn budget_band_after_source_drift_renders_latest_html() {
        let html = r#"<html><body><p>seed</p></body></html>"#;
        let mutated = r#"<html><body><p>seed</p><p>drained</p></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());

        // 会话建立但不推进（0 预算：deadline 即到期，步进不执行）。
        load.advance_render(&mut wv, 0.0);
        assert!(load.render_session.is_some(), "预算会话应建立");
        assert_eq!(
            load.render_session.as_ref().unwrap().source_html(),
            html,
            "会话源应为初始 fetch 原文"
        );

        // 宿主在突变 drain 后同步活内容进 loader（sync_html 契约）。
        load.sync_html(mutated.to_string());

        // 本带以会话起点快照完成 → 源漂移应重挂 budget_pending 再排一带。
        load.advance_render(&mut wv, 5000.0);
        assert!(load.render_session.is_none(), "会话应完成换代");
        assert!(load.budget_pending, "源漂移应重挂 budget_pending");

        // 重排带从 sync 后最新 html 渲染（fresh WebView 无指纹缓存，必走全量）。
        load.advance_render(&mut wv, 0.0);
        assert!(load.render_session.is_some(), "漂移重挂后应重建会话");
        assert_eq!(
            load.render_session.as_ref().unwrap().source_html(),
            mutated,
            "重排带应从 sync 后最新 html 渲染"
        );

        // 收敛带完成后无漂移则不再重挂（防无限带）。
        load.advance_render(&mut wv, 5000.0);
        assert!(load.render_session.is_none());
        assert!(!load.budget_pending, "无漂移时不应重挂");
    }

    /// R1795：CSS `url()` 图片引用（background-image）在 async 路径亦被抓取。
    /// inline `<style>` 块内的相对 url 按 base 解析为绝对后请求。
    #[test]
    fn begin_image_fetch_includes_css_url_references() {
        let html = r#"<html><head>
            <style>.hero { background-image: url("bg.png"); }</style>
            </head><body>
            <img src="photo.png">
            </body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new();
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        // <img> photo.png + CSS url() bg.png 各 1 次字节请求。
        assert!(host.calls.iter().any(|u| u.ends_with("photo.png")), "img src fetched");
        assert!(host.calls.iter().any(|u| u.ends_with("bg.png")), "CSS url() fetched");
    }

    #[test]
    fn stub_errors_do_not_block_load_completion() {
        let html = r#"<html><head><link rel="stylesheet" href="x.css"></head><body></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = ErrFetchHost;
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert_eq!(load.stage(), PageLoadStage::Complete);
    }

    /// R2942：stylesheet fetch 失败收集到 failed_resources（供宿主派发 window 'error'），drain 后清空。
    #[test]
    fn failed_resources_collects_stylesheet_fetch_failure() {
        let html = r#"<html><head>
            <link rel="stylesheet" href="a.css">
            <link rel="stylesheet" href="b.css">
            </head><body></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = ErrFetchHost;
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        let failed = load.take_failed_resources();
        assert_eq!(
            failed.iter().filter(|r| r.kind == "stylesheet").count(),
            2,
            "两条 stylesheet fetch 失败均收集"
        );
        let urls: HashSet<String> = failed.iter().map(|r| r.url.clone()).collect();
        assert!(urls.contains("https://example.com/a.css"), "{urls:?}");
        assert!(urls.contains("https://example.com/b.css"), "{urls:?}");
        assert!(load.take_failed_resources().is_empty(), "drain 后清空");
    }

    /// R2942：image fetch 失败收集到 failed_resources（kind "image"）。
    #[test]
    fn failed_resources_collects_image_fetch_failure() {
        let html = r#"<html><body><img src="broken.png"></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = ErrFetchHost;
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        let failed = load.take_failed_resources();
        assert_eq!(failed.len(), 1, "一条 image fetch 失败");
        assert_eq!(failed[0].kind, "image");
        assert!(failed[0].url.ends_with("broken.png"));
    }

    /// R2943：img 元素级 load/error 事件收集——fetch 失败 → "error"（decode 成功的 "load" 路径为对称单行
    /// push，经 code review 正确；此处用 ErrFetchHost 验证 error 收集 + drain 清空，无需有效图字节）。
    #[test]
    fn img_element_events_collect_fetch_error() {
        let html = r#"<html><body><img src="a.png"><img src="b.png"></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = ErrFetchHost;
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        let events = load.take_img_element_events();
        let errors: Vec<&String> = events.iter().filter(|(_, t)| *t == "error").map(|(u, _)| u).collect();
        assert_eq!(errors.len(), 2, "两条 img fetch 失败均收集为 error: {events:?}");
        assert!(errors.iter().any(|u| u.ends_with("a.png")));
        assert!(errors.iter().any(|u| u.ends_with("b.png")));
        assert!(load.take_img_element_events().is_empty(), "drain 后清空");
    }

    /// R2944：stylesheet 元素级 load/error 事件收集——fetch 失败 → "error"，成功 → "load"。
    #[test]
    fn link_element_events_collect_load_and_error() {
        // ErrFetchHost：两条样式表均 fetch 失败 → 两条 "error"。
        let html = r#"<html><head>
            <link rel="stylesheet" href="a.css">
            <link rel="stylesheet" href="b.css">
            </head><body></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = ErrFetchHost;
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        let events = load.take_link_element_events();
        let errors: Vec<&String> = events.iter().filter(|(_, t)| *t == "error").map(|(u, _)| u).collect();
        assert_eq!(errors.len(), 2, "两条 stylesheet fetch 失败均收集为 error: {events:?}");
        assert!(errors.iter().any(|u| u.ends_with("a.css")));
        assert!(errors.iter().any(|u| u.ends_with("b.css")));
        assert!(load.take_link_element_events().is_empty(), "drain 后清空");
    }

    /// R2408+ slice 2 / FR-003：fetch 成功的 @font-face 字节经 drain 回传（不再丢弃），且 drain 后清空。
    /// 同时验证 FR-002：family 被保留（"TestFont"），fetch 以 FONT meta 发起。
    #[test]
    fn drain_loaded_fonts_returns_fetched_font_bytes_and_family() {
        let html = r#"<html><head>
            <style>@font-face {
                font-family: "TestFont";
                src: url(test.woff);
                font-stretch: condensed;
                size-adjust: 150%;
                font-feature-settings: "liga" off;
                font-variation-settings: "wdth" 125;
                unicode-range: U+41-5A;
            } p { font-family: "TestFont"; }</style>
            </head><body><p>ABC</p></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let font_bytes = vec![0xDE, 0xAD, 0xBE, 0xEF];
        let mut host = MockFetchHost::new().with_bytes(font_bytes.clone());
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        // fetch 以 ResourceFetchMeta::FONT 发起（test.woff 一次）。
        assert!(
            host.calls.iter().any(|u| u.ends_with("test.woff")),
            "font url fetched: {:?}",
            host.calls
        );
        let drained = load.drain_loaded_fonts();
        assert_eq!(
            drained,
            vec![(
                "TestFont".to_string(),
                None,
                false,
                Some(75.0),
                Some(1.5),
                vec![OpenTypeFeature::new(*b"liga", 0)],
                vec![OpenTypeVariation::new(*b"wdth", 125.0)],
                vec![(0x41, 0x5A)],
                font_bytes,
            )],
            "family + weight + is_italic + stretch + features + bytes 回传"
        );
        assert!(load.drain_loaded_fonts().is_empty(), "drain 清空");
    }

    /// R2408+ slice 2 / FR-002：纯 inline `<style>` @font-face（无外链 CSS）亦被抓取
    /// （修复 begin_font_fetch 仅经 FetchingStylesheets 调用的遗漏）。
    #[test]
    fn begin_font_fetch_inline_style_without_external_css() {
        let html = r#"<html><head>
            <style>@font-face { font-family: InlineFont; src: url(i.woff); }</style>
            </head><body><p style="font-family: InlineFont">hi</p></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(vec![1, 2, 3]);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert!(
            host.calls.iter().any(|u| u.ends_with("i.woff")),
            "inline @font-face fetched"
        );
        assert_eq!(
            load.drain_loaded_fonts(),
            vec![(
                "InlineFont".to_string(),
                None,
                false,
                None,
                None,
                Vec::new(),
                Vec::new(),
                Vec::new(),
                vec![1, 2, 3],
            )],
            "inline family drained"
        );
    }

    /// `@font-face src:data:` 不发起 fetch，解码后直接进入字体 drain。
    #[test]
    fn begin_font_fetch_decodes_data_uri_src() {
        let html = r#"<html><head>
            <style>@font-face { font-family: DFont; src: url(data:application/font-woff;base64,AAAA); }</style>
            </head><body></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(vec![9]);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert!(
            !host.calls.iter().any(|u| u.contains("data:")),
            "data: src 不应被抓取: {:?}",
            host.calls
        );
        assert_eq!(
            load.drain_loaded_fonts(),
            vec![(
                "DFont".to_string(),
                None,
                false,
                None,
                None,
                Vec::new(),
                Vec::new(),
                Vec::new(),
                vec![0, 0, 0],
            )]
        );
        assert_eq!(load.take_font_events(), vec![("DFont".to_string(), "loaded")]);
    }

    /// R2408+ slice 2：fetch 失败的字体不污染 drain（仅 log，drain 为空）。
    #[test]
    fn drain_loaded_fonts_empty_on_font_fetch_failure() {
        let html = r#"<html><head>
            <style>@font-face { font-family: BadFont; src: url(bad.woff); } p { font-family: BadFont; }</style>
            </head><body><p>x</p></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = ErrFetchHost;
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert_eq!(load.stage(), PageLoadStage::Complete);
        assert!(load.drain_loaded_fonts().is_empty(), "失败字体不进 drain");
    }

    /// R2408+ slice 3 / FR-005：生产 drain 合约端到端代理验证。
    ///
    /// 驱动 AsyncPageLoad（生产 async 路径）+ 宿主 drain→load+register+set_resolver
    /// （镜像 renderer `tick_pending_load_with_budget` / tab_worker 的 drain 块），返回
    /// 渲染 glyph 的 font_id 集合。product-smoke 走 harness 路径（load_font_faces_into）
    /// 不覆盖生产 async 路径（R2406 分叉），故本测试是 live-browser 行为的确定性代理。
    ///
    /// decoy 先占 id 0（fallback 槽），使 @font-face "MyAhem"（Ahem.ttf）取 id ≥ 1——
    /// 镜像生产（renderer 先 load_system_fonts 占 id 0+），令声明字体 id 与 fallback 可区分。
    fn render_glyph_font_ids(live_enabled: bool) -> Vec<u32> {
        let ahem_path = format!("{}/../../tests/wpt-runner/fonts/Ahem.ttf", env!("CARGO_MANIFEST_DIR"));
        let ahem = std::fs::read(&ahem_path).expect("Ahem.ttf must exist");
        let html = r#"<html><head>
            <style>@font-face { font-family: "MyAhem"; src: url(ahem.ttf); }</style>
            </head><body><p style="font-family: MyAhem; font-size: 20px">ABC</p></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(ahem.clone());
        let mut loader = FontLoader::new();
        let _decoy = loader.load_font(&ahem); // id 0：fallback 槽（镜像生产系统字体先载）
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
            if live_enabled {
                for (family, _weight, _is_italic, _stretch, _size_adjust, _features, _variations, ranges, bytes) in
                    load.drain_loaded_fonts()
                {
                    if let Ok(id) = loader.load_font(&bytes) {
                        loader.register_unicode_ranges(id, ranges);
                        loader.register_family_alias(&family, id);
                        wv.set_font_resolver(loader.build_font_resolver());
                        load.request_rerender();
                    }
                }
            } else {
                // kill-switch 关：丢弃字节（镜像 R2406 前 / ZW_LIVE_FONTFACE=0）。
                let _ = load.drain_loaded_fonts();
            }
        }
        let result = wv.last_render().expect("render result");
        result.primitives.glyphs.iter().map(|g| g.font_id.0).collect()
    }

    #[test]
    fn live_fontface_renders_declared_font_when_enabled() {
        let ids = render_glyph_font_ids(true);
        assert!(!ids.is_empty(), "ABC 应产出 glyph，got {ids:?}");
        // 声明字体 MyAhem（Ahem）已加载为 id ≥ 1，glyph 全用之而非 fallback id 0。
        assert!(ids.iter().all(|&id| id >= 1), "glyph 应用声明字体 id≥1，got {ids:?}");
    }

    #[test]
    fn live_fontface_falls_back_when_disabled() {
        let ids = render_glyph_font_ids(false);
        assert!(!ids.is_empty(), "ABC 应产出 glyph，got {ids:?}");
        // kill-switch 关：MyAhem 未注册，glyph 回落 FontId(0)（fallback）。
        assert!(ids.iter().all(|&id| id == 0), "glyph 应回落 id 0，got {ids:?}");
    }

    #[test]
    fn fontid_is_zero_fallback_constant() {
        // 显式锚点：FontId(0) 是 resolve_font_id 的 fallback（painter/mod.rs:331）。
        assert_eq!(FontId(0).0, 0u32);
    }

    /// R2417：生产 drain 合约下 font-weight matching——regular + bold 同族 @font-face，
    /// `<p style="font-family: MyAhem; font-weight: bold">` 的 glyph 用**粗体 face id**（≠ regular）。
    /// 镜像 renderer/tab_worker drain（bold→`{family}:700`，regular→plain family）。
    #[test]
    fn live_fontface_bold_weight_uses_bold_face() {
        let ahem_path = format!("{}/../../tests/wpt-runner/fonts/Ahem.ttf", env!("CARGO_MANIFEST_DIR"));
        let ahem = std::fs::read(&ahem_path).expect("Ahem.ttf");
        let html = r#"<html><head><style>
            @font-face { font-family: "MyAhem"; src: url(reg.woff); }
            @font-face { font-family: "MyAhem"; src: url(bold.woff); font-weight: bold; }
            </style></head><body>
            <p style="font-family: MyAhem; font-weight: bold; font-size: 20px">ABC</p>
            </body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(ahem.clone());
        let mut loader = FontLoader::new();
        let _decoy = loader.load_font(&ahem); // id 0：fallback 槽（镜像生产系统字体先载）
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
            for (family, weight, _is_italic, stretch, _size_adjust, _features, _variations, ranges, bytes) in
                load.drain_loaded_fonts()
            {
                if let Ok(id) = loader.load_font(&bytes) {
                    loader.register_unicode_ranges(id, ranges);
                    for alias in zero_render_foundation::font::font_face_aliases(&family, weight, false, stretch) {
                        loader.register_family_alias(&alias, id);
                    }
                    wv.set_font_resolver(loader.build_font_resolver());
                    load.request_rerender();
                }
            }
        }
        let resolver = loader.build_font_resolver();
        let bold_id = *resolver.get("MyAhem:700").expect("粗体 face 注册到 MyAhem:700");
        let reg_id = *resolver.get("MyAhem").expect("regular face 注册到 MyAhem");
        assert_ne!(bold_id, reg_id, "bold id ≠ regular id");
        // 渲染的 "ABC"（font-weight:bold）glyph 用粗体 face id。
        let result = wv.last_render().expect("render result");
        assert!(
            result.primitives.glyphs.iter().any(|g| g.font_id.0 == bold_id),
            "ABC (bold) 应以粗体 face id={bold_id} 渲染，glyph ids: {:?}",
            result.primitives.glyphs.iter().map(|g| g.font_id.0).collect::<Vec<_>>()
        );
        let _ = reg_id;
    }

    /// R2493：live browser italic @font-face matching——同族 regular + italic 两个 face，
    /// `<p style="font-family: MyAhem; font-style: italic">` 的 glyph 用**italic face id**（≠ regular）。
    /// 镜像 renderer/tab_worker drain（italic→`{family}:italic`，regular→plain family）。
    #[test]
    fn live_fontface_italic_style_uses_italic_face() {
        let ahem_path = format!("{}/../../tests/wpt-runner/fonts/Ahem.ttf", env!("CARGO_MANIFEST_DIR"));
        let ahem = std::fs::read(&ahem_path).expect("Ahem.ttf");
        let html = r#"<html><head><style>
            @font-face { font-family: "MyAhem"; src: url(reg.woff); }
            @font-face { font-family: "MyAhem"; src: url(italic.woff); font-style: italic; }
            </style></head><body>
            <p style="font-family: MyAhem; font-style: italic; font-size: 20px">ABC</p>
            </body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(ahem.clone());
        let mut loader = FontLoader::new();
        let _decoy = loader.load_font(&ahem); // id 0：fallback 槽
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
            // 镜像生产 drain：按 (weight, is_italic) 构注册键。
            for (family, weight, is_italic, stretch, _size_adjust, _features, _variations, ranges, bytes) in
                load.drain_loaded_fonts()
            {
                if let Ok(id) = loader.load_font(&bytes) {
                    loader.register_unicode_ranges(id, ranges);
                    for alias in zero_render_foundation::font::font_face_aliases(&family, weight, is_italic, stretch) {
                        loader.register_family_alias(&alias, id);
                    }
                    wv.set_font_resolver(loader.build_font_resolver());
                    load.request_rerender();
                }
            }
        }
        let resolver = loader.build_font_resolver();
        let italic_id = *resolver.get("MyAhem:italic").expect("italic face 注册到 MyAhem:italic");
        let reg_id = *resolver.get("MyAhem").expect("regular face 注册到 MyAhem");
        assert_ne!(italic_id, reg_id, "italic id ≠ regular id");
        // 渲染的 "ABC"（font-style:italic）glyph 用 italic face id。
        let result = wv.last_render().expect("render result");
        assert!(
            result.primitives.glyphs.iter().any(|g| g.font_id.0 == italic_id),
            "ABC (italic) 应以 italic face id={italic_id} 渲染，glyph ids: {:?}",
            result.primitives.glyphs.iter().map(|g| g.font_id.0).collect::<Vec<_>>()
        );
        let _ = reg_id;
    }

    /// R2411：外链样式表内的 `@import` 被递归抓取，URL 相对**该样式表**解析（非文档）。
    #[test]
    fn import_url_fetched_recursively_relative_to_stylesheet() {
        let html = r#"<html><head><link rel="stylesheet" href="a.css"></head><body></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        // a.css 内容含 @import theme.css；MockFetchHost 对所有 text fetch 返回同一 body。
        let body = "@import url(theme.css); .a { color: red; }";
        let mut host = MockFetchHost::new().with_text(body);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert_eq!(load.stage(), PageLoadStage::Complete);
        // a.css + 递归 theme.css（相对 a.css 解析为 https://example.com/theme.css）均被抓取。
        assert!(host.calls.iter().any(|u| u.ends_with("a.css")), "a.css fetched");
        assert!(
            host.calls.iter().any(|u| u == "https://example.com/theme.css"),
            "@import theme.css 递归抓取且相对样式表 url 解析: {:?}",
            host.calls
        );
    }

    /// R2411：循环/重复 @import 不会无限抓取（css_seen 防环），加载终止于 Complete。
    #[test]
    fn import_cycle_safe_terminates() {
        let html = r#"<html><head><link rel="stylesheet" href="a.css"></head><body></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        // body 自指 @import b.css；b.css fetch 返回同一 body 又 @import b.css——css_seen 命中止。
        let body = "@import url(b.css); .a { color: red; }";
        let mut host = MockFetchHost::new().with_text(body);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert_eq!(load.stage(), PageLoadStage::Complete, "循环 @import 须终止");
        // a.css + b.css 各至多一次（css_seen 去重；@import url 不被当图片重复抓取）。
        let a_count = host.calls.iter().filter(|u| u.ends_with("a.css")).count();
        let b_count = host.calls.iter().filter(|u| u.ends_with("b.css")).count();
        assert_eq!(a_count, 1, "a.css 仅一次");
        assert_eq!(b_count, 1, "b.css 仅一次（css_seen 防环）");
    }

    // ── T20/G1：级联拼接序确定性（文档序前缀门控）─────────────────────────

    /// 外链样式表按**文档序**拼接，与 fetch 完成序无关。级联序规范：多张外部样式表
    /// 按文档序参与级联（https://drafts.csswg.org/css-cascade-5/#cascade-order）。
    /// 旧实现 `poll_stylesheets` 的 retain 闭包内谁先完成谁先 `push_str`——拼接序 =
    /// fetch 完成序，同页两次加载可产生不同级联束（T19 实测 cnblogs 冷/热导航束字节
    /// 序不同）。本测按逆序完成（缓存小表先回、大表后回的高发时序）复现非确定性。
    #[test]
    fn stylesheet_concat_follows_document_order_under_out_of_order_completion() {
        let html = r#"<html><head>
            <link rel="stylesheet" href="a.css">
            <link rel="stylesheet" href="b.css">
            <link rel="stylesheet" href="c.css">
            </head><body></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = DeferredTextFetchHost::new();
        DeferredTextFetchHost::tick_to_fetching_stylesheets(&mut load, &mut wv, &mut host);
        // 逆序完成：c 最先回、a 最后回。
        host.release("c.css", Ok("/*C*/".to_string()));
        let _ = load.tick(&mut wv, &mut host, 500.0);
        host.release("b.css", Ok("/*B*/".to_string()));
        let _ = load.tick(&mut wv, &mut host, 500.0);
        host.release("a.css", Ok("/*A*/".to_string()));
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert_eq!(load.stage(), PageLoadStage::Complete);
        assert_eq!(load.css, "/*A*/\n/*B*/\n/*C*/\n", "拼接序须为文档序，不受完成序摆布");
    }

    /// 完成序恰为文档序时（低负载常态）拼接结果不变——修复对零变化面的保护。
    #[test]
    fn stylesheet_concat_unchanged_when_completion_matches_document_order() {
        let html = r#"<html><head>
            <link rel="stylesheet" href="a.css">
            <link rel="stylesheet" href="b.css">
            </head><body></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = DeferredTextFetchHost::new();
        DeferredTextFetchHost::tick_to_fetching_stylesheets(&mut load, &mut wv, &mut host);
        host.release("a.css", Ok("/*A*/".to_string()));
        let _ = load.tick(&mut wv, &mut host, 500.0);
        host.release("b.css", Ok("/*B*/".to_string()));
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert_eq!(load.stage(), PageLoadStage::Complete);
        assert_eq!(load.css, "/*A*/\n/*B*/\n");
    }

    /// 失败表按既有失败路径记账（failed_resources + link "error" 事件）后视为已决，
    /// 前缀照常推进——不阻塞后续表、不改变文档序。元素事件序亦随拼接序确定化：
    /// 按文档序派发（旧实现 = 完成序）。
    #[test]
    fn stylesheet_fetch_failure_is_decided_and_prefix_advances() {
        let html = r#"<html><head>
            <link rel="stylesheet" href="a.css">
            <link rel="stylesheet" href="bad.css">
            </head><body></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = DeferredTextFetchHost::new();
        DeferredTextFetchHost::tick_to_fetching_stylesheets(&mut load, &mut wv, &mut host);
        // 失败先于队首成功表完成：旧实现立即记账 bad（完成序），成功表照常拼接；
        // 本测同时锁定拼接束与事件序的文档序确定性。
        host.release("bad.css", Err("boom".to_string()));
        let _ = load.tick(&mut wv, &mut host, 500.0);
        host.release("a.css", Ok("/*A*/".to_string()));
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert_eq!(load.stage(), PageLoadStage::Complete);
        assert_eq!(load.css, "/*A*/\n", "失败表不入束，成功表按文档序拼接");
        let failed = load.take_failed_resources();
        assert_eq!(failed.len(), 1, "失败表记入 failed_resources");
        assert_eq!(failed[0].kind, "stylesheet");
        assert_eq!(failed[0].url, "https://example.com/bad.css");
        assert_eq!(
            load.take_link_element_events(),
            vec![
                ("https://example.com/a.css".to_string(), "load"),
                ("https://example.com/bad.css".to_string(), "error"),
            ],
            "元素事件按文档序派发"
        );
    }

    /// @import 子表沿用 s89 近似：父表（剥 @import 语句）先入束，子表按发现序追加
    /// （https://drafts.csswg.org/css-cascade-5/#imports）。前缀门控使该序确定化：
    /// 子表仅在父表入束后入队，且队首未决时队尾不越序——无论 b/a1 相对完成时序
    /// 如何，束序恒为 a→b→a1（文档序 DFS）。旧实现 = 完成序（b 先回即拼出 b a a1）。
    #[test]
    fn import_child_sheet_order_is_deterministic_under_out_of_order_completion() {
        let html = r#"<html><head>
            <link rel="stylesheet" href="a.css">
            <link rel="stylesheet" href="b.css">
            </head><body></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = DeferredTextFetchHost::new();
        DeferredTextFetchHost::tick_to_fetching_stylesheets(&mut load, &mut wv, &mut host);
        // b 先完成（旧实现立即拼接 → b 在 a 前）；a 完成后 a1 才被 fetch。
        host.release("b.css", Ok("/*B*/".to_string()));
        let _ = load.tick(&mut wv, &mut host, 500.0);
        host.release("a.css", Ok("@import url(a1.css);/*A*/".to_string()));
        let _ = load.tick(&mut wv, &mut host, 500.0);
        assert!(
            host.calls.iter().any(|u| u.ends_with("a1.css")),
            "a 处理后 @import 子表 a1 已发起 fetch: {:?}",
            host.calls
        );
        host.release("a1.css", Ok("/*A1*/".to_string()));
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert_eq!(load.stage(), PageLoadStage::Complete);
        assert_eq!(load.css, "/*A*/\n/*B*/\n/*A1*/\n", "@import 子表按发现序追加在父表之后");
    }

    // ── R3351：extract_document_title 注释/属性鲁棒性回归 ──────────────────

    /// R3351：HTML 注释内的 `<title>` 不应被当作标题元素——SSR 模板 / CMS 元数据注释高频
    /// 含 `<title>old</title>` 文本。旧实现 `find("<title")` 命中注释内 title，误返回注释文本。
    #[test]
    fn extract_title_skips_html_comment_r3351() {
        let html = "<!-- <title>old</title> --><title>new</title>";
        assert_eq!(extract_document_title(html).as_deref(), Some("new"));
    }

    /// R3351：注释内的空 title + 注释外的真实 title——旧实现命中注释内 title（trim 空→None），
    /// 但若注释内 title 非空则返回注释文本。本测验证注释整体跳过后取真实标题。
    #[test]
    fn extract_title_comment_then_real_r3351() {
        let html = r#"<html><head>
            <!-- generated by SSR: <title>stale template</title> -->
            <title>Actual Page</title>
        </head></html>"#;
        assert_eq!(extract_document_title(html).as_deref(), Some("Actual Page"));
    }

    /// R3351：`<title>` 起始标签属性值内的 `>`——旧实现把属性内 `>` 当标签闭合，截断错误。
    /// 引号感知扫描后正确取属性后的内容。
    #[test]
    fn extract_title_attr_gt_in_quote_r3351() {
        let html = r#"<title data-x="a>b">Real Title</title>"#;
        assert_eq!(extract_document_title(html).as_deref(), Some("Real Title"));
        // 单引号同。
        let html2 = r#"<title data-y='x>y'>SingleQuote</title>"#;
        assert_eq!(extract_document_title(html2).as_deref(), Some("SingleQuote"));
    }

    /// R3351：`<titlebar` 等含 "title" 前缀的自定义标签不应误匹配——`<title` 后须跟
    /// 空白 / `>` / `/`（本测确认边界检查生效）。
    #[test]
    fn extract_title_word_boundary_r3351() {
        let html = "<titlebar>X</titlebar><title>Real</title>";
        assert_eq!(extract_document_title(html).as_deref(), Some("Real"));
    }

    /// R3351：大小写不敏感的结束标签（`</TITLE>`）仍正确（旧实现 lower_rest 已正确，回归保护）。
    #[test]
    fn extract_title_uppercase_close_tag_r3351() {
        assert_eq!(extract_document_title("<title>Mixed</TITLE>").as_deref(), Some("Mixed"));
        assert_eq!(
            extract_document_title("<TITLE>Upper open</title>").as_deref(),
            Some("Upper open")
        );
    }

    /// R3351：无闭合标签、空标题、无 title 元素——边界保持 None（回归保护）。
    #[test]
    fn extract_title_edge_none_r3351() {
        assert_eq!(extract_document_title("<title>Unclosed"), None);
        assert_eq!(extract_document_title("<title>   </title>"), None); // 空白 trim 后空
        assert_eq!(extract_document_title("<html><body>no title</body></html>"), None);
        // 未闭合注释后含 title——视为无标题（注释吞噬到末尾）。
        assert_eq!(extract_document_title("<!-- never closed <title>X</title>"), None);
    }

    /// R3351：首个 `<title>` 元素胜出（DOM spec：document.title 取第一个 title 子元素）。
    #[test]
    fn extract_title_first_wins_r3351() {
        let html = "<title>First</title><title>Second</title>";
        assert_eq!(extract_document_title(html).as_deref(), Some("First"));
    }

    /// R3351：端到端经 AsyncPageLoad 的文档抓取路径设置 webview 标题——注释场景下取真实
    /// 标题（非注释文本）。`extract_document_title` 仅在文档抓取完成路径调用（from_html 跳过），
    /// 故用内联 host 模拟抓取返回含注释的 HTML。
    #[test]
    fn async_load_title_skips_comment_end_to_end_r3351() {
        struct CommentTitleHost;
        impl AsyncFetchHost for CommentTitleHost {
            fn fetch_document(&mut self, _: &str, _: &str, _: Option<&[u8]>) -> Receiver<Result<String, String>> {
                let (tx, rx) = channel();
                let _ = tx.send(Ok(
                    "<html><head><!-- <title>wrong</title> --><title>correct</title></head><body></body></html>"
                        .to_string(),
                ));
                rx
            }
            fn fetch_text_meta(&mut self, _: &str, _: ResourceFetchMeta) -> Receiver<Result<String, String>> {
                let (_tx, rx) = channel();
                rx
            }
            fn fetch_bytes_meta(&mut self, _: &str, _: ResourceFetchMeta) -> Receiver<Result<Vec<u8>, String>> {
                let (_tx, rx) = channel();
                rx
            }
        }
        let mut load = AsyncPageLoad::start("https://example.com/");
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = CommentTitleHost;
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        assert_eq!(wv.title(), Some("correct"));
    }

    #[cfg(test)]
    fn media_fixture_bytes(name: &str) -> Vec<u8> {
        let mut p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.pop(); // crates/
        p.pop(); // workspace root
        p.push("tests/fixtures/media");
        p.push(name);
        std::fs::read(p).expect("media fixture present")
    }

    #[test]
    fn video_settle_injects_first_frame_and_truth_m2a() {
        // media-playback M2a 切片 4：video 资源 settle → 首帧注入 ImageCache（键与
        // painter image_resource_key 同源）+ 时长/固有尺寸真值进 ResourceElementEvent
        //（喂语义层 duration/videoWidth）。真实 webm fixture 驱动（非 mock 充数）。
        let webm = media_fixture_bytes("sample-webm-vp9.webm");
        let html = r#"<html><body><video src="sample-webm-vp9.webm"></video></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/media/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(webm);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }

        // ① settle 事件真值面：duration 2000ms + 固有尺寸 320x240（M1a 实测锚点）。
        let events = load.take_resource_element_events();
        assert_eq!(events.len(), 1, "video settle 应产出恰好一个事件");
        let event = &events[0];
        assert_eq!(event.tag, "video");
        assert_eq!(event.outcome, ResourceElementOutcome::Available);
        assert_eq!(event.media_duration_ms, Some(2000), "容器时长真值");
        assert_eq!(
            (event.natural_width, event.natural_height),
            (320, 240),
            "首帧固有尺寸真值"
        );

        // ② 帧注入面：ImageCache 在 painter 同键上持有 320x240 RGBA。
        // 键 = image_resource_key(绝对 URL, None)（async_load 与 painter document_url
        // 解析后同串同哈希）。
        let frame_key = ImageKey::new(image_resource_key(
            "https://example.com/media/sample-webm-vp9.webm",
            None,
        ));
        let data = wv.image_cache().get(&frame_key).expect("首帧应已注入 ImageCache");
        assert_eq!((data.width, data.height), (320, 240));
        assert_eq!(data.pixels.len(), 320 * 240 * 4, "RGBA 面完整");
    }

    // decode-av1 关闭时 open_webm 对 V_AV1 回落 NoVideoTrack（占位面）——本测试
    // 验证 feature 开启态的 settle 全链（media crate 测试同款 gating）。
    // 注：webview 的 decode-av1 经 zero-media feature 转发（Cargo.toml zero-media
    // optional 转发面）——CI 矩阵主线（默认 feature）不含本测试。
    #[cfg(feature = "decode-av1")]
    #[test]
    fn video_settle_av1_first_frame_and_truth_m3() {
        // media-playback M3 AV1（D-RFC-2）：V_AV1 源 settle → 探针经 open_webm
        // codec 自路由（与播放面同入口）——duration/尺寸真值 + 首帧注入与 VP9
        // 面同契约（修复 settle 探针 VP9-only 的分叉缺陷）。
        let webm = media_fixture_bytes("sample-webm-av1.webm");
        let html = r#"<html><body><video src="sample-webm-av1.webm"></video></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/media/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(webm);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        let events = load.take_resource_element_events();
        assert_eq!(events.len(), 1, "AV1 video settle 应产出恰好一个事件");
        let event = &events[0];
        assert_eq!(event.tag, "video");
        assert_eq!(event.outcome, ResourceElementOutcome::Available);
        assert_eq!(event.media_duration_ms, Some(2000), "AV1 容器时长真值");
        assert_eq!(
            (event.natural_width, event.natural_height),
            (320, 240),
            "AV1 首帧固有尺寸真值"
        );
        let frame_key = ImageKey::new(image_resource_key(
            "https://example.com/media/sample-webm-av1.webm",
            None,
        ));
        let data = wv.image_cache().get(&frame_key).expect("AV1 首帧应已注入 ImageCache");
        assert_eq!((data.width, data.height), (320, 240));
    }

    // M3 切片 1（D-RFC-3 获批）：H.264 mp4 源 settle → 探针经 open_media 容器
    // 嗅探（与播放面同入口）——duration/尺寸真值 + 首帧注入，与 VP9/AV1 面同契约。
    // 注：webview 的 decode-h264 经 zero-media feature 转发——CI 矩阵主线（默认
    // feature）不含本测试。
    #[cfg(feature = "decode-h264")]
    #[test]
    fn video_settle_h264_first_frame_and_truth_m3() {
        let mp4 = media_fixture_bytes("sample-mp4-h264.mp4");
        let html = r#"<html><body><video src="sample-mp4-h264.mp4"></video></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/media/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(mp4);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        let events = load.take_resource_element_events();
        assert_eq!(events.len(), 1, "H.264 video settle 应产出恰好一个事件");
        let event = &events[0];
        assert_eq!(event.tag, "video");
        assert_eq!(event.outcome, ResourceElementOutcome::Available);
        assert_eq!(event.media_duration_ms, Some(2000), "mp4 容器时长真值");
        assert_eq!(
            (event.natural_width, event.natural_height),
            (320, 240),
            "H.264 首帧固有尺寸真值"
        );
        let frame_key = ImageKey::new(image_resource_key(
            "https://example.com/media/sample-mp4-h264.mp4",
            None,
        ));
        let data = wv.image_cache().get(&frame_key).expect("H.264 首帧应已注入 ImageCache");
        assert_eq!((data.width, data.height), (320, 240));
    }

    // 默认 feature 面的负例（decode-h264 关闭 → 占位渲染契约）。开启态走上方
    // H.264 settle e2e 正例。
    #[cfg(not(feature = "decode-h264"))]
    #[test]
    fn video_settle_non_webm_stays_headless_and_placeholder() {
        // 负例（默认 feature 面）：mp4/H.264 → decode-h264 关闭 → open_media
        // NoVideoTrack → 探针失败 → 无真值（None/0）+ 无帧注入（渲染保持占位，
        // painter gate 不发图元）。feature 开启态的正例见下方 H.264 settle e2e。
        let mp4 = media_fixture_bytes("sample-mp4-h264.mp4");
        let html = r#"<html><body><video src="clip.mp4"></video></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/media/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(mp4);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        let events = load.take_resource_element_events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].media_duration_ms, None, "非 webm-VP9 无时长真值");
        assert_eq!((events[0].natural_width, events[0].natural_height), (0, 0));
        let frame_key = ImageKey::new(image_resource_key("https://example.com/media/clip.mp4", None));
        assert!(wv.image_cache().get(&frame_key).is_none(), "非 webm 不注入帧");
    }

    #[test]
    fn media_settle_registers_playback_registry_m2c() {
        // M2c 后续：settle → 播放注册表登记（切片 5a 契约的生产链路补全）——
        // video settle 后 `play` 即成功（帧面 + 音频面双登记）；`<audio>` settle 后
        // 音频条目可 play；非 symphonia 面内音频（oga-opus）不登记（headless 回落）。
        // 导航清理（clear）由 webview prepare_document_state 面（tab_worker 导航
        // 命令消费），registry_clear_drops_all_for_navigation 单测覆盖。
        let webm = media_fixture_bytes("sample-webm-vp9.webm");
        let html = r#"<html><body><video src="sample-webm-vp9.webm"></video></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/media/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(webm);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        let video_url = "https://example.com/media/sample-webm-vp9.webm";
        {
            let registry = wv.video_players();
            let mut reg = registry.lock().unwrap_or_else(|e| e.into_inner());
            assert!(reg.play(video_url, 0), "video settle 后 play 即成功（切片 5a 契约）");
            assert!(reg.is_playing(video_url));
        }
        // `<audio>` settle：symphonia 面内 mp3 → 音频条目登记 + play。
        let mp3 = media_fixture_bytes("sample-mp3.mp3");
        let html = r#"<html><body><audio src="tone.mp3"></audio></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/media/", html.to_string());
        let mut host = MockFetchHost::new().with_bytes(mp3);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        let audio_url = "https://example.com/media/tone.mp3";
        {
            let registry = wv.video_players();
            let mut reg = registry.lock().unwrap_or_else(|e| e.into_inner());
            assert!(reg.audio_play(audio_url, 0), "audio settle 后音频 play 成功");
            assert!(reg.audio_is_playing(audio_url));
        }
        // opus（非 symphonia 面内）：M2c opus 接线后经 opus-decoder 纯 Rust 面登记
        // → settle 后 play 可达（泵推进写 sink）。
        let opus = media_fixture_bytes("sample-ogg-opus.oga");
        let html = r#"<html><body><audio src="song.oga"></audio></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/media/", html.to_string());
        let mut host = MockFetchHost::new().with_bytes(opus);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        let registry = wv.video_players();
        let mut reg = registry.lock().unwrap_or_else(|e| e.into_inner());
        assert!(
            reg.audio_play("https://example.com/media/song.oga", 0),
            "opus 纯 Rust 面登记成功（settle → 桥 play 可达）"
        );
        assert!(reg.audio_advance_all(500), "opus 泵推进应写 sink");
    }

    // 默认构建无 decode-h264（open_media 对 ftyp 回 NoVideoTrack → play 占位回落
    // ——零回归契约）；本 e2e 仅在 feature 开启态编译运行。
    #[cfg(feature = "decode-h264")]
    #[test]
    fn media_settle_mp4_h264_play_companion_aac_advances() {
        // H.264 切片 2（D-RFC-3c AAC 随期）：mp4（H.264+AAC）settle → play 真值
        // 路由（切片 1 open_media）→ 伴生 AAC 轨登记（WebmAudioTrackKind::Mp4Aac
        // ——symphonia probe）→ 泵推进写 sink（audio_advance_all 写入面）。
        let mp4 = media_fixture_bytes("sample-mp4-h264.mp4");
        let html = r#"<html><body><video src="sample-mp4-h264.mp4"></video></body></html>"#;
        let mut load = AsyncPageLoad::from_html("https://example.com/media/", html.to_string());
        let mut wv = WebView::new(WebViewConfig::default());
        let mut host = MockFetchHost::new().with_bytes(mp4);
        while load.is_active() {
            let _ = load.tick(&mut wv, &mut host, 500.0);
        }
        let video_url = "https://example.com/media/sample-mp4-h264.mp4";
        let registry = wv.video_players();
        let mut reg = registry.lock().unwrap_or_else(|e| e.into_inner());
        assert!(reg.play(video_url, 0), "mp4/H.264 settle 后 play 真值成功");
        assert!(reg.is_playing(video_url));
        // 伴生 AAC 轨推进（NullSink 写入面——av_audio_entries 登记后的泵行为）。
        assert!(reg.audio_advance_all(200), "mp4 伴生 AAC 轨泵推进应写 sink");
    }
}
