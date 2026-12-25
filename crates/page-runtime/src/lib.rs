//! # zero-page-runtime
//!
//! 三条页面路径（WPT / TabWorker / zero-renderer）共享的页面处理逻辑契约。
//!
//! 当前提供 [`PageLoadHost`]——分阶段页面加载的宿主抽象（资源抓取 + 绘制推送），
//! 供 in-process（webview / net_pool）与 IPC（renderer）两种宿主实现统一消费。
//! 详见 `docs/specs/runtime-unification.md`。

#![warn(missing_docs)]

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

pub mod fetch_meta;
pub use fetch_meta::ResourceFetchMeta;
pub mod frame_invalidation;
pub use frame_invalidation::{FrameInvalidation, FrameTransaction};
pub mod form_control;
pub use form_control::{
    BlurredFormControl, FormControlState, FormControlStateStore, PageInteractionState, PageNodeHandle, PageNodeRef,
    PageTarget, radio_activation_changes_checkedness,
};
pub mod html_actions;
pub use html_actions::{
    ActionNoopReason, ActionTargetState, EventDispatchResult, FormNavigationIntent, HtmlActionOutcome, HtmlActionPlan,
    HtmlActionRequest, HtmlUserAction, InvalidationKind, OptionActionState, PageEffect, PlannedEvent, PlannedMutation,
    RadioActionState, SummaryActionState, TextActionState, plan_html_action, resolve_html_action,
};
pub mod cache_storage_host;
pub mod indexed_db_host;
pub mod opfs_host;
pub use cache_storage_host::cache_storage_handler;
pub use indexed_db_host::indexed_db_handler;
pub use opfs_host::opfs_handler;
pub mod service_worker_manager;
pub use service_worker_manager::{
    LocalServiceWorkerHost, ServiceWorkerClientMessageDispatch, ServiceWorkerFetchDispatch,
    ServiceWorkerImportedScript, ServiceWorkerManager, ServiceWorkerManagerError, ServiceWorkerManagerEvent,
    ServiceWorkerPersistentRegistration, ServiceWorkerRegistrationKey, ServiceWorkerRuntimeHost,
    ServiceWorkerUpdateOutcome, ServiceWorkerVersionSlots,
};
pub mod service_worker_registration;
pub use service_worker_registration::{
    ServiceWorkerRegistrationError, ServiceWorkerRegistrationErrorKind, validate_service_worker_registration,
    validate_service_worker_registration_for_document,
    validate_service_worker_registration_for_document_with_allowed_scope,
    validate_service_worker_registration_with_allowed_scope,
};

use zero_engine::{DomMutation, HitTestCache, RenderResult};
use zero_render_foundation::primitive::{PaintAnimationScope, RenderPrimitives};

/// 异步抓取宿主：发起网络抓取并返回可轮询的接收器。
///
/// in-process 实现（webview）走 net_pool 线程池；IPC 实现（renderer）把阻塞 IPC 抓取
/// 封装到独立线程后返回接收器。供 webview `AsyncPageLoad` 消除 `net_pool` 硬编码，
/// 并为 renderer 复用同一加载器铺路（tick/轮询模型两端一致）。
pub trait AsyncFetchHost {
    /// 异步预热连接；默认忽略，供不具备网络权限的宿主安全降级。
    fn preconnect(&mut self, _origin: &str) {}

    /// 异步预解析 DNS；默认忽略，供不具备网络权限的宿主安全降级。
    fn dns_prefetch(&mut self, _origin: &str) {}

    /// 抓取主文档请求。默认宿主仅支持无 body GET；支持表单 POST 的宿主必须显式覆盖。
    fn fetch_document(&mut self, url: &str, method: &str, body: Option<&[u8]>) -> Receiver<Result<String, String>> {
        if method.eq_ignore_ascii_case("GET") && body.is_none() {
            return self.fetch_text_meta(url, ResourceFetchMeta::DOCUMENT);
        }
        let (tx, rx) = channel();
        let _ = tx.send(Err(format!("unsupported document request method: {method}")));
        rx
    }
    /// 抓取文本资源（主文档 / 外链 CSS）。
    fn fetch_text(&mut self, url: &str) -> Receiver<Result<String, String>> {
        self.fetch_text_meta(url, ResourceFetchMeta::DOCUMENT)
    }
    /// 抓取二进制资源（图片等）。
    fn fetch_bytes(&mut self, url: &str) -> Receiver<Result<Vec<u8>, String>> {
        self.fetch_bytes_meta(url, ResourceFetchMeta::IMAGE)
    }
    /// 带元数据的文本抓取。
    fn fetch_text_meta(&mut self, url: &str, meta: ResourceFetchMeta) -> Receiver<Result<String, String>>;
    /// 带元数据的二进制抓取。
    fn fetch_bytes_meta(&mut self, url: &str, meta: ResourceFetchMeta) -> Receiver<Result<Vec<u8>, String>>;

    /// 取出主文档响应的最终 URL（30x 重定向追完后的 response URL；无重定向或宿主
    /// 不支持时为 None，取出即清）。
    ///
    /// bing-t3（site-optimizer bing-20261010-r1 簇 C1，2026-10-11）：HTML fetch 标准
    /// ——response URL 即 document URL
    /// （https://html.spec.whatwg.org/multipage/browsers.html#document-requested-url），
    /// 加载器据此把 location/子资源 base 同步到最终 URL。
    fn take_document_final_url(&mut self) -> Option<String> {
        None
    }
}

/// 阻塞抓取宿主：把一个**同步阻塞**的 fetch（如 renderer 的 IPC 抓取）适配成 [`AsyncFetchHost`]。
///
/// 每次 `fetch_*` 同步调用内部 fetch 取得结果，再包进一次性 `Receiver`（立即可读）。
/// renderer 无头、加载期阻塞可接受；tabworker 侧不用本类型（用 webview 的 `InProcessFetchHost`）。
/// renderer（B3）经 per-tick 构造 `BlockingFetchHost::new(\|url\| fetch_get(...))` 复用 webview 的 `AsyncPageLoad`。
pub struct BlockingFetchHost<F> {
    /// 同步阻塞 fetch 回调（返回字节）。
    fetch: F,
}

impl<F> BlockingFetchHost<F>
where
    F: FnMut(&str) -> Result<Vec<u8>, String>,
{
    /// 用阻塞 fetch 回调构造。
    pub fn new(fetch: F) -> Self {
        Self { fetch }
    }
}

impl<F> AsyncFetchHost for BlockingFetchHost<F>
where
    F: FnMut(&str) -> Result<Vec<u8>, String>,
{
    fn fetch_text_meta(&mut self, url: &str, _meta: ResourceFetchMeta) -> Receiver<Result<String, String>> {
        let (tx, rx) = channel();
        let result = (self.fetch)(url).and_then(|b| String::from_utf8(b).map_err(|e| e.to_string()));
        let _ = tx.send(result);
        rx
    }

    fn fetch_bytes_meta(&mut self, url: &str, _meta: ResourceFetchMeta) -> Receiver<Result<Vec<u8>, String>> {
        let (tx, rx) = channel();
        let _ = tx.send((self.fetch)(url));
        rx
    }
}

/// 统一绘制帧契约（FrameModel）——三路径 frame 输出的抽象接缝（T5）。
///
/// renderer（IPC）从 WebView 读后由此打包成 `PaintSnapshotParams`；tabworker（in-process）
/// 从 WebView 读后填入 `TabSnapshot`。统一「视口 + 文档高度 + 图元 + hit-test」的产出契约，
/// 让两侧不再各自散列这些字段。
pub struct FrameModel {
    /// 视口（CSS 逻辑像素）。
    pub viewport: (u32, u32),
    /// 文档内容高度。
    pub document_height: f32,
    /// 渲染图元。
    pub primitives: RenderPrimitives,
    /// 本帧脏区域（视口 CSS 像素 `(x,y,w,h)`；空 = 全量光栅化）。
    pub dirty_rects: Vec<(f32, f32, f32, f32)>,
    /// 主线程 hit-test 缓存（可选）。T102：`Arc` 共享——renderer 发布链
    /// （P1a 槽/IPC 导出）与 engine 复用槽共享同一快照，逐帧深拷消失。
    pub hit_test: Option<std::sync::Arc<HitTestCache>>,
    /// M2-S1b（compositor-animation-continuity）：本帧 paint 动画作用域（engine 域；
    /// renderer 发布时换算 protocol `IpcAnimationScope`）。flag 关闭恒空。
    pub animation_scopes: Vec<PaintAnimationScope>,
}

/// 统一脚本执行器契约（T4）——renderer（`RendererJsWorker`）与 tabworker（`TabJsWorkerHandle`）
/// 走同一套脚本调度语义：设 DOM 快照 → 执行脚本/module → 读回 DOM 变更。两侧方法签名一致，
/// 本 trait 把它们抽象成同一契约，使脚本派发逻辑可跨进程/进程内共享。
pub trait JsExecutor {
    /// 执行前设置当前 DOM 快照（HTML + URL）。
    fn set_dom_snapshot(&self, html: &str, url: &str);
    /// 同步执行一段脚本，返回结果字符串。
    fn execute_script_direct(&self, script: &str) -> Result<String, String>;
    /// 执行 ES module（含依赖注册表）。`url` 为模块自身 URL（相对 import 解析基准）；
    /// `cache_key` 为 `__moduleCache` 记忆化键——内联 module 每元素独立键（不得落在页面
    /// URL 上，否则同文档第二枚被首枚短路）、外链为 src 绝对 URL（同 src 恰好一次）。
    /// https://html.spec.whatwg.org/multipage/webappapis.html#module-map
    fn execute_module(
        &self,
        source: &str,
        url: &str,
        cache_key: &str,
        deps: &[(String, String)],
    ) -> Result<String, String>;
    /// 取回执行期间记录的 DOM 变更。
    fn mutations(&self) -> Arc<std::sync::Mutex<Vec<DomMutation>>>;

    /// t2-pb1 fix#13：用户交互路径的优先 + 有界执行——快照与脚本成对走优先通道
    /// （同通道 FIFO 保证快照先于脚本），同步等待 reply 至多 `timeout`，超时返回 Err
    /// （脚本仍留在队列照常执行，结果晚至；调用方按「结果未知」降级）。默认实现退化为
    /// [`JsExecutor::execute_script_direct`] + [`JsExecutor::set_dom_snapshot`]（tabworker
    /// 单页 worker 无页面回调洪水，无优先通道概念）。renderer 侧覆写：bilibili 实测页面
    /// timer 回调单臂 28-30s，用户事件同步派发在普通通道逐个等臂（b1 旅程：一次 goto 前
    /// 的输入事件累计让 Navigate IPC 滞留 106s，15s 导航超时必炸）。
    fn execute_script_priority_bounded(&self, script: &str, timeout: std::time::Duration) -> Result<String, String> {
        let _ = timeout;
        self.execute_script_direct(script)
    }

    /// t2-pb1 fix#13：[`Self::execute_script_priority_bounded`] 的配套快照（优先通道，
    /// 与脚本同通道 FIFO 防顺序倒置）。默认退化为 [`JsExecutor::set_dom_snapshot`]。
    fn set_dom_snapshot_priority(&self, html: &str, url: &str) {
        self.set_dom_snapshot(html, url);
    }
}

/// 用户交互路径脚本的同步等待上限（t2-pb1 fix#13）。正常页面事件处理器毫秒级完成，
/// 此上限只在页面被长臂（28-30s 级 timer 回调）占住时封顶单次派发的主循环等待。
pub const USER_ACTION_SCRIPT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

/// 分阶段页面加载宿主：网络抓取 + 绘制推送。
///
/// 这是 WPT / TabWorker / zero-renderer 三条路径统一的 spine：加载算法
/// （FirstPaint → FetchingStylesheets → StyledPaint → FetchingImages → Complete）
/// 经此 trait 与具体宿主解耦，差异只留在实现（如 `InProcessHttpHost` vs `IpcHost`）。
pub trait PageLoadHost {
    /// 抓取 URL 对应字节（CSS / 图片 / 脚本等子资源）。
    fn fetch_bytes(&mut self, url: &str) -> Result<Vec<u8>, String>;

    /// 推送中间或最终绘制结果。
    ///
    /// `is_final` 为 `true` 表示加载完成后的最终帧；宿主可据此决定是否附带
    /// hit-test 缓存 / 图片 payload 等。
    fn publish(&mut self, result: &RenderResult, title: Option<String>, is_final: bool) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BlockingFetchHost 同步抓取后须立即预填 Receiver（try_recv 立即可读），
    /// 这样 webview 的 AsyncPageLoad 轮询模型能无缝消费阻塞 fetch（renderer IPC 场景）。
    #[test]
    fn blocking_fetch_host_prefills_receiver() {
        let mut host = BlockingFetchHost::new(|url: &str| Ok(format!("body:{url}").into_bytes()));

        let rx = host.fetch_bytes("http://x");
        assert_eq!(rx.try_recv().unwrap().unwrap(), b"body:http://x");

        let rx = host.fetch_text("http://y");
        assert_eq!(rx.try_recv().unwrap().unwrap(), "body:http://y");
    }

    /// fetch 回调返回 Err 时，Receiver 须透传错误。
    #[test]
    fn blocking_fetch_host_propagates_error() {
        let mut host = BlockingFetchHost::new(|_: &str| Err("net down".to_string()));
        let rx = host.fetch_bytes("http://x");
        assert!(rx.try_recv().unwrap().is_err());
    }

    /// BlockingFetchHost 可作为 `&mut dyn AsyncFetchHost` 使用（trait object，B3 per-tick 传入 tick 所需）。
    #[test]
    fn blocking_fetch_host_is_object_safe() {
        let mut host = BlockingFetchHost::new(|url: &str| Ok(url.as_bytes().to_vec()));
        let dyn_host: &mut dyn AsyncFetchHost = &mut host;
        let rx = dyn_host.fetch_bytes("http://z");
        assert_eq!(rx.try_recv().unwrap().unwrap(), b"http://z");
    }
}
