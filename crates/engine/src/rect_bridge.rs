//! P1a layout-geometry 反馈 bridge——共享于 browser `tab_js_worker` 与 renderer `js_worker`。
//!
//! 持 [`RectLookupHandler`]（元素身份 → 布局 rect）；`register` 在 sandbox 注
//! `__zw_getBoundingClientRect(identity)` 同步回调。JS shim 的 `getBoundingClientRect()`
//! 传元素身份（handle `__n{n}` 或 selector），本回调锁内克隆 handler Option 后 inline 查询，
//! 返回 `"x,y,w,h"`（无 handler / 未命中 → 空串 → shim 回落零 rect，零回归）。
//!
//! 与 `FetchBridge`/`TimerBridge` 同 handler-cell 模式，但**同步**——rect 查询无网络/wait，
//! `register_callback` 契约 `&[String] -> String` 直接返，不需 `AsyncResolver`/子线程。
//! 元素身份 → NodeId 的解析（compound key）封装在 wiring 侧注入的 handler 闭包内，
//! 故 RectBridge 本身不依赖 DOM/layout 细节，保持通用。

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[cfg(feature = "script-runtime")]
use zero_script_sandbox::Sandbox;

use crate::hit_test::{HitTestLayoutSnapshot, node_id_to_u64};

// 阶段 3 布局读路径归因仪器（ZW_RECT_TIMING=<path> 门控）：pending gBCR 路径
// 逐事件聚合（count+累计 ns），500 事件整体重写 dump。事件名：fast_snapshot
// （无 pending 快路径）/ view_hit（handle 视图槽增量命中）/ cache_hit（单槽
// 布局缓存命中）/ compute（LayoutEngine::new+compute 全量布局）/ hitfill
// （HitTestCache::from_document+fill 全量填表）/ h_total/h_clone/h_resolve/
// h_view（handler 闭包总耗时与分段）。pub(crate)：computed_style_cache 的
// view_ensure/view_find 细分探针同用。
// 纯 std 实现（不依赖 script-runtime）：computed_style_cache 在无 script-runtime
// 构建（如 `cargo build -p zero-browser` 默认特性）同样引用探针，模块必须恒编译；
// 该特性组合下 JS 回调调用链不编译，探针仅被死代码引用，放行 dead_code。
#[cfg_attr(not(feature = "script-runtime"), allow(dead_code))]
pub(crate) mod rect_timing {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{LazyLock, Mutex};
    use std::time::Instant;

    pub(crate) static GATE: LazyLock<Option<String>> =
        LazyLock::new(|| std::env::var("ZW_RECT_TIMING").ok().filter(|p| p.as_str() != "1"));

    pub(crate) static AGGR: LazyLock<Mutex<HashMap<String, (u64, u64)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

    static EVENTS: AtomicU64 = AtomicU64::new(0);

    fn dump(aggr: &mut HashMap<String, (u64, u64)>) {
        let Some(path) = GATE.as_ref() else { return };
        let mut rows: Vec<_> = aggr.iter().map(|(k, (c, ns))| (k.clone(), *c, *ns)).collect();
        rows.sort_by_key(|a| std::cmp::Reverse(a.2));
        let mut body = String::from("# event count total_ms\n");
        for (k, c, ns) in rows {
            body.push_str(&format!("{k} {c} {:.3}\n", ns as f64 / 1e6));
        }
        if let Ok(mut f) = std::fs::File::create(path) {
            use std::io::Write;
            let _ = f.write_all(body.as_bytes());
        }
    }

    /// 仅计数（零时长事件：fast/view_hit/cache_hit/miss）
    pub(crate) fn count(name: &str) {
        if GATE.is_none() {
            return;
        }
        accumulate(name, 0);
    }

    pub(crate) fn accumulate(name: &str, ns: u64) {
        if let Ok(mut aggr) = AGGR.lock() {
            let e = aggr.entry(name.to_string()).or_insert((0, 0));
            e.0 += 1;
            e.1 += ns;
            let n = EVENTS.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_multiple_of(500) {
                dump(&mut aggr);
            }
        }
    }

    /// 计时段守卫（Drop 聚合）
    pub(crate) struct RTimer {
        name: &'static str,
        started: Instant,
    }

    impl RTimer {
        pub(crate) fn start(name: &'static str) -> Option<Self> {
            if GATE.is_none() {
                return None;
            }
            Some(Self {
                name,
                started: Instant::now(),
            })
        }
    }

    impl Drop for RTimer {
        fn drop(&mut self) {
            accumulate(self.name, self.started.elapsed().as_nanos() as u64);
        }
    }
}

#[cfg(feature = "script-runtime")]
use rect_timing::RTimer;
#[cfg(feature = "script-runtime")]
use rect_timing::count as rect_timing_count;

/// 布局 rect（x, y, w, h），序列化为 `"x,y,w,h"` 供 JS 解析。
pub type Rect4 = (f32, f32, f32, f32);

/// 元素身份 → 布局 rect 查询闭包。
///
/// 身份 = shim 元素 proxy 的 compound key（handle `__n{n}` 或 selector）。handler 由 wiring 侧
/// 注入，内部解析身份 → `NodeId` → 查 layout-rect snapshot。返回 `None` 表示未命中（回落零 rect）。
pub type RectLookupHandler = Arc<dyn Fn(&str) -> Option<Rect4> + Send + Sync>;

/// k217：元素身份 → scrollable overflow (sw, sh) 查询闭包（`None` = 未命中，shim 回落 client 近似）。
pub type ScrollLookupHandler = Arc<dyn Fn(&str) -> Option<(f32, f32)> + Send + Sync>;

/// 锁内克隆 handler Option 后调用（`register` 回调与 `lookup` 共用，避免逻辑重复）。
fn invoke_handler(handler_cell: &Mutex<Option<RectLookupHandler>>, identity: &str) -> Option<Rect4> {
    let handler_opt: Option<RectLookupHandler> = handler_cell.lock().ok().and_then(|c| c.as_ref().cloned());
    handler_opt.and_then(|h| h(identity))
}

/// P1a layout-geometry 反馈 bridge——`getBoundingClientRect` 真实化（unlock IntersectionObserver/
/// ResizeObserver 的共同基建）。
pub struct RectBridge {
    handler_cell: Arc<Mutex<Option<RectLookupHandler>>>,
    /// k217：scrollable-overflow handler cell（同 chicken-and-egg 延迟注入；`__zw_getScrollOverflowArea` 回调读）。
    scroll_cell: Arc<Mutex<Option<ScrollLookupHandler>>>,
}

impl RectBridge {
    /// 构造——handler 延后由 [`Self::set_handler`] 注入（chicken-and-egg：worker spawn 时
    /// layout-rect snapshot 未就绪）。
    pub fn new() -> Self {
        Self {
            handler_cell: Arc::new(Mutex::new(None)),
            scroll_cell: Arc::new(Mutex::new(None)),
        }
    }

    /// k217：注入生产 scrollable-overflow 查询 handler（wiring 侧在 snapshot 就绪后调）。
    pub fn set_scroll_handler(&self, handler: ScrollLookupHandler) {
        if let Ok(mut cell) = self.scroll_cell.lock() {
            *cell = Some(handler);
        }
    }

    /// 注入生产 rect 查询 handler（wiring 侧在 layout-rect snapshot 就绪后调）。
    /// 多次调用：后注入者覆盖前者。
    pub fn set_handler(&self, handler: RectLookupHandler) {
        if let Ok(mut cell) = self.handler_cell.lock() {
            *cell = Some(handler);
        }
    }

    /// 查询元素身份的布局 rect（handler 未注入或未命中 → `None`）。可单测（不依赖 sandbox）。
    pub fn lookup(&self, identity: &str) -> Option<Rect4> {
        invoke_handler(&self.handler_cell, identity)
    }

    /// k217：注册 `__zw_getScrollOverflowArea(identity)` 同步回调——shim scrollWidth/Height
    /// 先探此回调（CSSOM View §scrollWidth：scrolling area 尺寸）。返 `"sw,sh"`；handler 未
    /// 注入或未命中 → 空串（shim 回落 client 近似，零回归）。
    #[cfg(feature = "script-runtime")]
    pub fn register_scroll_overflow(&self, sandbox: &mut dyn Sandbox) {
        let scroll_cell = Arc::clone(&self.scroll_cell);
        register_scroll_overflow_callback(
            sandbox,
            Arc::new(move |identity: &str| -> Option<(f32, f32)> {
                let handler_opt: Option<ScrollLookupHandler> =
                    scroll_cell.lock().ok().and_then(|c| c.as_ref().cloned());
                handler_opt.and_then(|h| h(identity))
            }),
        );
    }

    /// 注册 `__zw_getBoundingClientRect(identity)` 同步回调——shim 的 `getBoundingClientRect` 调此。
    /// 返回 `"x,y,w,h"`；handler 未注入或未命中 → 空串（shim 回落零 rect，零回归）。
    #[cfg(feature = "script-runtime")]
    pub fn register(&self, sandbox: &mut dyn Sandbox) {
        let handler_cell = Arc::clone(&self.handler_cell);
        sandbox.register_callback(
            "__zw_getBoundingClientRect",
            Box::new(move |args: &[String]| -> String {
                let identity = args.first().map(String::as_str).unwrap_or("");
                match invoke_handler(&handler_cell, identity) {
                    Some((x, y, w, h)) => format!("{x},{y},{w},{h}"),
                    None => String::new(),
                }
            }),
        );
    }

    /// 注册 `__zw_getBoundingClientRect_batch(identities)` 批量同步回调——IO 派发微任务
    /// 内 N 个 target 的 rect 一次往返读（bilibili 装载轮：`_io_rectFromSel` 逐 target
    /// host 往返为执行期最大浏览器侧切片，tick 采样 ~13%）。identities 为 [`RECT_BATCH_SEP`]
    /// 分隔的身份串，返同序同分隔的 `"x,y,w,h"` 列表（miss 项空段 → shim 回落零 rect）。
    /// 同步回调内逐项调同一 handler——同 turn 布局不可变（派发微任务无 DOM 变更），
    /// 批量与逐项读恒等。shim 侧无此回调名时逐项回落（`_io_rectFromSelBatch`），零回归。
    #[cfg(feature = "script-runtime")]
    pub fn register_batch(&self, sandbox: &mut dyn Sandbox) {
        let handler_cell = Arc::clone(&self.handler_cell);
        sandbox.register_callback(
            "__zw_getBoundingClientRect_batch",
            Box::new(move |args: &[String]| -> String {
                let idents = args.first().map(String::as_str).unwrap_or("");
                if idents.is_empty() {
                    return String::new();
                }
                rect_batch_string(&handler_cell, idents)
            }),
        );
    }
}

/// 批量 rect 查询分隔符（`\u{1f}`——selector/handle/`@p:` JSON 身份不含原始 0x1F 字节）。
pub(crate) const RECT_BATCH_SEP: char = '\u{1f}';

/// 批量 rect 查询共享实现：idents 按 [`RECT_BATCH_SEP`] 分隔，逐项调同一 handler，
/// 返同序同分隔的 `"x,y,w,h"` 列表（miss 项空段）。与单读回调共用 handler-cell 语义。
fn rect_batch_string(handler_cell: &Mutex<Option<RectLookupHandler>>, idents: &str) -> String {
    let mut out = Vec::new();
    for ident in idents.split(RECT_BATCH_SEP) {
        let s = match invoke_handler(handler_cell, ident) {
            Some((x, y, w, h)) => format!("{x},{y},{w},{h}"),
            None => String::new(),
        };
        out.push(s);
    }
    out.join(&RECT_BATCH_SEP.to_string())
}

impl Default for RectBridge {
    fn default() -> Self {
        Self::new()
    }
}

// ── 共享 layout-rect snapshot（render 写 / JS worker 读，跨线程）──

/// 共享 layout-rect snapshot：`NodeId`(u64) → rect。
///
/// renderer 主循环 render 后从 `HitTestCache` 填充；js_worker 的 RectBridge handler 读它
/// （经 identity → NodeId 解析后查 rect）。`Arc<Mutex<>>` 跨 render 线程 / js_worker 线程共享。
pub type LayoutRectSnapshot = Arc<Mutex<HashMap<u64, Rect4>>>;

/// 新建空 snapshot。
pub fn new_layout_rect_snapshot() -> LayoutRectSnapshot {
    Arc::new(Mutex::new(HashMap::new()))
}

/// k217：共享 scrollable-overflow snapshot：`NodeId`(u64) → (scrollWidth, scrollHeight)。
///
/// renderer 主循环 render 后从 `HitTestCache::fill_scroll_overflow_snapshot` 填充（scroll
/// container 聚合，css-overflow-3 §scrollable）；js_worker 的 `__zw_getScrollOverflowArea`
/// 回调读它（identity → NodeId 同 rect 桥解析）。`Arc<Mutex<>>` 跨 render 线程 / js_worker
/// 线程共享。
pub type ScrollOverflowSnapshot = Arc<Mutex<HashMap<u64, (f32, f32)>>>;

/// 新建空 scrollable-overflow snapshot。
pub fn new_scroll_overflow_snapshot() -> ScrollOverflowSnapshot {
    Arc::new(Mutex::new(HashMap::new()))
}

/// k217：构造 scrollable-overflow 查询 handler——identity(selector 或 handle) → NodeId →
/// 查 [`ScrollOverflowSnapshot`]，返回 `"sw,sh"`；未注入/未命中 → `None`（shim 回落 client
/// 近似，零回归）。解析链与 [`make_dom_html_rect_handler`] 同构（doc 缓存/handle map 复用）。
pub fn make_dom_html_scroll_overflow_handler(
    dom_html: Arc<Mutex<String>>,
    snapshot: ScrollOverflowSnapshot,
    handle_map: HandleSelectorMap,
) -> ScrollLookupHandler {
    Arc::new(move |identity: &str| -> Option<(f32, f32)> {
        let html = dom_html.lock().ok()?.clone();
        let selector: String = if is_handle_identity(identity) {
            let _t = RTimer::start("h_map");
            handle_map.lock().ok()?.get(identity).cloned()?
        } else {
            identity.to_string()
        };
        let node_id = resolve_selector_node_cached(&html, &selector)?;
        let snap = snapshot.lock().ok()?;
        snap.get(&node_id_to_u64(node_id)).copied()
    })
}

/// k217：注册 `__zw_getScrollOverflowArea(identity)` 同步回调（handler 直配形——进程内
/// webview 路径注册点即 handler 构造点；多进程 renderer 走 [`RectBridge::register_scroll_overflow`]
/// 延迟注入形，经本函数共用回调底座）。返 `"sw,sh"`；handler 判未命中 → 空串（shim 回落
/// client 近似，零回归）。
#[cfg(feature = "script-runtime")]
pub fn register_scroll_overflow_callback(sandbox: &mut dyn Sandbox, handler: ScrollLookupHandler) {
    sandbox.register_callback(
        "__zw_getScrollOverflowArea",
        Box::new(move |args: &[String]| -> String {
            let identity = args.first().map(String::as_str).unwrap_or("");
            handler(identity)
                .map(|(sw, sh)| format!("{sw},{sh}"))
                .unwrap_or_default()
        }),
    );
}

// ── 共享 handle→selector map（path A handle-identity）──

/// 持久 handle → 唯一稳定选择器映射（P1a gBCR path A）。
///
/// `createElement` 元素（JS shim 持 handle `__n{n}`）经 `apply_dom_mutations` 建立后，
/// 其唯一稳定选择器由生产 apply 路径（renderer `apply_recorded_mutations`）merge 进此 map。
/// RectBridge handler 收到 handle-identity 时查此 map → selector → `find_by_selector` → NodeId
/// → snapshot rect。`Arc<Mutex<>>` 跨 apply 线程（renderer 主）与 js_worker 线程（handler 读）共享。
/// 导航（`SetDomSnapshot` url 变化）时由 worker 清空——旧页 handle 在新页无效。
pub type HandleSelectorMap = Arc<Mutex<HashMap<String, String>>>;

/// 新建空 handle→selector map。
pub fn new_handle_selector_map() -> HandleSelectorMap {
    Arc::new(Mutex::new(HashMap::new()))
}

/// 从 `HitTestCache` 的 layout 树遍历填 snapshot——每个有 `node_id` 的节点 → `(x,y,width,height)`。
///
/// 在 render 后调（renderer 主循环）。锁内递归遍历；无 `node_id` 的匿名盒跳过。
pub fn fill_layout_rect_snapshot(root: &HitTestLayoutSnapshot, snapshot: &LayoutRectSnapshot) {
    if let Ok(mut map) = snapshot.lock() {
        map.clear();
        fill_rect_recursive(root, &mut map);
    }
}

fn fill_rect_recursive(node: &HitTestLayoutSnapshot, map: &mut HashMap<u64, Rect4>) {
    if let Some(id) = node.node_id {
        // slice13（CSS2 §10.6.2）：gBCR rect 桥填表消费上报值（content area）；
        // 快照 y/height 保持布局树行盒几何（命中面字段），不在此消费。
        let (reported_y, reported_h) = node.reported.unwrap_or((node.y, node.height));
        map.insert(node_id_to_u64(id), (node.x, reported_y, node.width, reported_h));
    }
    for child in &node.children {
        fill_rect_recursive(child, map);
    }
}

/// 构造生产 rect 查询 handler——`identity`(selector 或 handle) → 解析 `dom_html` →
/// [`find_by_selector`] → `NodeId` → 查 `snapshot`。
///
/// **为何可行（gBCR path C 的地基）**：渲染管线每次 render 都 fresh-`parse_html` 同一 html 字符串
/// （`pipeline_budget.rs:106/197`），js_worker 持有的 `dom_html` 是同一字符串；slotmap fresh-map +
/// 相同插入顺序 → 确定性 `NodeId`（见 `test_node_id_determinism_across_fresh_parses`），故 handler
/// 的 `find_by_selector` 解析出的 `NodeId` 与 snapshot 键一致。
///
/// **Document 缓存（thread-local）**：`zero_dom::Document` 非 `Send`，无法跨调用缓存于
/// `Send + Sync` handler 闭包；改用 [`RECT_DOC_CACHE`]（per-thread）——每个 js_worker 线程独立槽，
/// html 字符串变化才重 parse（同 render 帧多次 gBCR 复用同一 Document，消除循环调用的 parse 陡坡）。
///
/// **identity 两种形态**：
/// - selector-identity（`querySelector`/`getElementById`，`sel`=stable_selector）：直接
///   `find_by_selector(identity)`。
/// - handle-identity（`createElement` 节点，`__n{n}`，P1a path A）：先查 [`handle_map`] → selector，
///   再 `find_by_selector(selector)`。map 由生产 apply 路径 merge；未命中/空 map → `None` → 零 rect。
pub fn make_dom_html_rect_handler(
    dom_html: Arc<Mutex<String>>,
    snapshot: LayoutRectSnapshot,
    handle_map: HandleSelectorMap,
) -> RectLookupHandler {
    Arc::new(move |identity: &str| -> Option<Rect4> {
        let html = dom_html.lock().ok()?.clone();
        // handle-identity（__n{n}）→ 查持久 handle→selector map（path A）；否则当 selector 直用。
        // map 未命中（handle 未创建/歧义跳过/未 merge）→ None → 零 rect（= 旧行为，零回归）。
        let selector: String = if is_handle_identity(identity) {
            let _t = RTimer::start("h_map");
            handle_map.lock().ok()?.get(identity).cloned()?
        } else {
            identity.to_string()
        };
        let node_id = resolve_selector_node_cached(&html, &selector)?;
        let snap = snapshot.lock().ok()?;
        snap.get(&node_id_to_u64(node_id)).copied()
    })
}

/// identity(selector) → NodeId——[`RECT_DOC_CACHE`] 复用（html 变化才重 parse；同 html
/// 复用缓存的 Document，消除每 query 一次 parse）。两个 rect handler 共享。
fn resolve_selector_node_cached(html: &str, selector: &str) -> Option<zero_dom::NodeId> {
    RECT_DOC_CACHE.with(|cache| {
        {
            let mut c = cache.borrow_mut();
            let stale = c.as_ref().is_none_or(|(h, _)| h != html);
            if stale {
                *c = Some((html.to_string(), zero_dom::parse_html(html)));
            }
        } // 释放 borrow_mut
        let c = cache.borrow();
        let (_, doc) = c.as_ref().expect("cache populated above");
        crate::js_dom_bridge::find_by_selector(doc, selector)
    })
}

/// handle-identity 判定：shim `createElement` 返的 handle 形如 `__n{n}`（见 `_wrapHandle`）。
/// 与 shim `_mo_id`/`__zwHandle` 一致——handle 以 `__n` 开头，selector 不以此开头。
fn is_handle_identity(identity: &str) -> bool {
    identity.starts_with("__n")
}

// gBCR handler 的 Document 缓存（per-thread）。Document 非 Send，不能用 Arc<Mutex<>> 跨
// Send + Sync 闭包；thread_local 是 per-thread，每个 js_worker 线程独立槽，无 Send 约束。
// 键 = html 字符串；html 变化（render 后 dom_html 更新）触发重 parse。线程退出时随 thread_local 释放。
thread_local! {
    static RECT_DOC_CACHE: RefCell<Option<(String, zero_dom::Document)>> = const { RefCell::new(None) };
}

/// T13 S4：清空当前线程的 gBCR Document 缓存槽（文档代际复位收口调用）。
///
/// 槽内 `Document` 属上一文档代际，滞留至同线程下次同 html 键查询前；导航复位时
/// 显式置空提前释放（单槽 cache 语义不变，下次查询重建）。
pub fn clear_rect_doc_cache() {
    RECT_DOC_CACHE.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

// ── 缺陷1（M3）：pending mutations 下 gBCR 的 worker 侧有效视图布局 ──

/// pending-布局 kill-switch：默认 on；`ZW_RECT_PENDING_LAYOUT=0` 关闭 worker 侧有效视图
/// 布局（整面回落 [`make_dom_html_rect_handler`] 纯 snapshot 旧行为）。工厂构造期读一次，
/// 不进逐查询热路径（准则 #9）。
#[cfg(feature = "script-runtime")]
fn rect_pending_layout_enabled() -> bool {
    std::env::var("ZW_RECT_PENDING_LAYOUT").as_deref() != Ok("0")
}

// 单槽 pending-布局 rect 缓存（per-js_worker-thread TLS，与 computed_style_cache
// `GENERATION_CACHE` 同线程域）。键 = (html, drain_gen, style_version, vw, vh)；
// css/adopted/外链条目分量经 [`crate::js_dom_bridge::generation_cache_matches`] 对
// 代际槽校验（其键含这些分量）。槽值 = NodeId(u64) → rect（Send 纯值）。
#[cfg(feature = "script-runtime")]
thread_local! {
    static RECT_LAYOUT_CACHE: RefCell<Option<(String, usize, usize, f32, f32, HashMap<u64, Rect4>)>> =
        const { RefCell::new(None) };
}

/// 滚动偏移变更时失效当前线程的 pending rect 布局缓存，使 `position: sticky` 几何读回最新位置。
#[cfg(feature = "script-runtime")]
pub(crate) fn invalidate_rect_layout_cache() {
    RECT_LAYOUT_CACHE.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

/// 缺陷1（M3）修复入口：gBCR 反映 pending 样式写。
///
/// CSSOM View `getBoundingClientRect` 须先 run the update style and layout steps——即返回前
/// 反映未提交的样式变更。旧 [`make_dom_html_rect_handler`] 读 renderer 渲染后 snapshot，
/// JS 同任务内 `style.X=` → gBCR 读到渲染前旧 rect（computed style 正确而 rect stale，
/// dom-ops DC-1 `geom.write_read.thrash` 语义 FAIL）。修复：mutation 队列存在**未应用尾**
/// （`queue.len() > applied cursor`；webview 发布游标，renderer 直连恒 0 → 队列非空即
/// pending）时，worker 线程以有效视图（基座 html + 幂等 replay pending）现算布局取 rect；
/// 队列已 drain（renderer apply + 重渲染后）回落 snapshot 快路径——与现状逐字节一致，零回归。
///
/// **复用面**：有效视图 parse/cascade 走
/// [`crate::js_dom_bridge::with_cached_document_styles_lazy`]（与 getComputedStyle 同一代际
/// 缓存——键 (html, drain_gen, style_version) + css/adopted 分量，同代际 gCS/gBCR 共享一次
/// parse+cascade）；布局 = `zero_layout_engine::LayoutEngine::compute`（renderer 管线同款
/// 布局相位）；rect 填表 = `HitTestCache::fill_layout_rect_snapshot`（生产渲染同款填表语义，
/// inline reported rect 消费一致）。布局结果单槽缓存于 [`RECT_LAYOUT_CACHE`]——同代际第二次
/// 查询起 O(1) 查表。
///
/// **已知边界**（pending 路径限定，快路径不受影响）：worker 侧布局不带 renderer 的字体
/// 度量注入（`FontMetricMap` 随 font-load 事件异步入管线）与图片内在尺寸——pending 窗口内
/// 文本/图片相关几何可能与其后 snapshot 快路径不同源；renderer apply + 重渲染后自愈。
/// JS 新建元素（pending CreateElement）的 handle 身份在 apply 前未入 handle→selector map，
/// 沿旧零 rect 回落（与现状一致）。FIXME(M3 后续)：字体度量快照跨线程共享后闭合文本边界。
///
/// https://drafts.csswg.org/cssom-view/#ref-for-getboundingclientrect
// pending 判定读 script-runtime 门控的 callbacks 模块状态（[`crate::js_dom_bridge::MUT_DRAIN_GEN`]
// / `applied_mutations_cursor`）——本工厂与那两项同门控；无 JS 特性组合走下方回落变体。
#[cfg(feature = "script-runtime")]
pub fn make_effective_dom_rect_handler(
    dom_html: Arc<Mutex<String>>,
    mutations: Arc<Mutex<Vec<crate::js_dom_bridge::DomMutation>>>,
    snapshot: LayoutRectSnapshot,
    handle_map: HandleSelectorMap,
    viewport: Arc<Mutex<(u32, u32)>>,
) -> RectLookupHandler {
    if !rect_pending_layout_enabled() {
        return make_dom_html_rect_handler(dom_html, snapshot, handle_map);
    }
    Arc::new(move |identity: &str| -> Option<Rect4> {
        let _t_total = RTimer::start("h_total");
        let html = {
            let _t = RTimer::start("h_clone");
            dom_html.lock().ok()?.clone()
        };
        let selector: String = if is_handle_identity(identity) {
            let _t = RTimer::start("h_map");
            handle_map.lock().ok()?.get(identity).cloned()?
        } else {
            identity.to_string()
        };
        let node_id = {
            let _t = RTimer::start("h_resolve");
            resolve_selector_node_cached(&html, &selector)?
        };
        let (mlen, applied, has_layout_changes) = {
            use crate::js_dom_bridge::DomMutation;

            let pending = mutations.lock().ok()?;
            let mlen = pending.len();
            let applied = crate::js_dom_bridge::applied_mutations_cursor().min(mlen);
            // Flush markers and identity bindings affect replay but do not dirty geometry by themselves.
            let has_layout_changes = pending[applied..].iter().any(|mutation| {
                !matches!(
                    mutation,
                    DomMutation::StyleFlushBarrier
                        | DomMutation::BindHandleByPath { .. }
                        | DomMutation::BindHandleToSel { .. }
                )
            });
            (mlen, applied, has_layout_changes)
        };
        if !has_layout_changes {
            // 快路径：无未应用尾 → renderer 渲染后 snapshot 是真值（旧行为逐字节）。
            rect_timing_count("fast_snapshot");
            let snap = snapshot.lock().ok()?;
            return snap.get(&node_id_to_u64(node_id)).copied();
        }
        // s437-follow：img 目标 pending 期直接取渲染快照真值。视图 re-parse 只有
        // DOM+CSS、无解码固有尺寸（渲染泵 image_sizes 注入面），img 会在视图臂被
        // 排除（s437）→ 回落 selector 槽：代际变更即全量 parse+cascade（归因实测
        // ~150ms/次、装载窗 2 次 ≈ 300ms），且视图估计是占位满填。快照 = 上个渲染
        // 布局 = LRS 语义（css-sizing-4 #last-remembered），与无 pending 快路径同
        // 答案，O(1) 查表。同源规格依据见 pending_view_selector_rect s437 注释。
        {
            // 判定源 = RECT_DOC_CACHE 的渲染快照解析树（上方 resolve 刚填充，同线程同键）
            let is_img = RECT_DOC_CACHE.with(|cache| {
                cache.borrow().as_ref().is_some_and(|(_, doc)| {
                    matches!(
                        doc.get(node_id).map(|n| &n.kind),
                        Some(zero_dom::NodeKind::Element(e)) if e.local_name() == "img"
                    )
                })
            });
            if is_img {
                let snap = snapshot.lock().ok()?;
                if let Some(rect) = snap.get(&node_id_to_u64(node_id)).copied() {
                    rect_timing_count("img_snap_hit");
                    return Some(rect);
                }
                rect_timing_count("img_snap_miss");
            }
        }
        // pending：worker 侧有效视图布局。视口取宿主共享 cell（renderer SetViewportHint 同步；
        // 0 未同步 → shim 缺省 1280x800 同源回落）。
        let (vw_raw, vh_raw) = *viewport.lock().ok()?;
        let vw = if vw_raw == 0 { 1280.0 } else { vw_raw as f32 };
        let vh = if vh_raw == 0 { 800.0 } else { vh_raw as f32 };
        let drain_gen = crate::js_dom_bridge::MUT_DRAIN_GEN.load(std::sync::atomic::Ordering::Relaxed);
        // pending 布局视口与 handler 同源（webview 路径注册期已同步；renderer worker 经
        // SetViewportHint/本处同步，保证视图槽级联与 rect 布局用同一视口）。
        crate::js_dom_bridge::set_pending_layout_viewport(vw_raw, vh_raw);
        // 优先走 handle 视图槽的增量/分代视图 + rect 缓存：与 gCS handle 通道共享同一
        // 视图 doc/styles，pending 句柄/结构写按增量级联或 drain 记录推进，避免每次
        // gBCR 都经选择器槽全量 parse+cascade + 整文档 layout。img/CV 等被视图槽排除
        // 的目标返回 None，继续走下方原有 selector 槽布局路径保持语义不变。
        let view_gen = crate::js_dom_bridge::DOM_VIEW_GEN.load(std::sync::atomic::Ordering::Relaxed);
        let view_rect = {
            let _t = RTimer::start("h_view");
            crate::js_dom_bridge::pending_view_selector_rect(
                &html,
                drain_gen,
                mlen,
                view_gen,
                applied,
                &selector,
                |from| {
                    mutations
                        .lock()
                        .ok()
                        .map(|g| g[from.min(g.len())..].to_vec())
                        .unwrap_or_default()
                },
                // 身份传递：renderer 快照 doc 解析的节点（findmiss 时视图 doc 按
                // NodeId 稳定性契约同址寻址）
                Some(node_id),
            )
        };
        if let Some(rect) = view_rect {
            rect_timing_count("view_hit");
            return Some(rect);
        }
        let _t_hsel = RTimer::start("h_sel_slot");
        RECT_LAYOUT_CACHE.with(|slot| {
            {
                let s = slot.borrow();
                // css/adopted/外链条目分量由 generation_cache_matches 对代际槽校验——
                // 任一单独变化即判失效（同 computed_style_cache 预检语义）。
                if let Some((h, g, v, w, ht, _)) = s.as_ref()
                    && h == &html
                    && *g == drain_gen
                    && *v == mlen
                    && *w == vw
                    && *ht == vh
                    && crate::js_dom_bridge::generation_cache_matches(&html, drain_gen, mlen)
                {
                    rect_timing_count("cache_hit");
                    return s
                        .as_ref()
                        .expect("guarded Some above")
                        .5
                        .get(&node_id_to_u64(node_id))
                        .copied();
                }
            } // 释放 borrow
            rect_timing_count("miss");
            let mlist = mutations.lock().ok()?.clone();
            let map = crate::js_dom_bridge::with_cached_document_styles_lazy(
                &html,
                drain_gen,
                mlen,
                || mlist.clone(),
                |doc, styles| {
                    // f 体纯计算（无 JS/宿主回流）——满足代际缓存「f 不得重入」契约。
                    let mut engine = zero_layout_engine::LayoutEngine::new(vw, vh);
                    let mut layout = {
                        let _t = RTimer::start("compute");
                        engine.compute(doc, styles)
                    };
                    // CSS Position 3 §3.3 (https://www.w3.org/TR/css-position-3/#sticky-pos):
                    // 让 offsetTop/offsetLeft/getBoundingClientRect 反映当前滚动下的粘性定位偏移。
                    if crate::paint::painter::sticky::has_sticky_box(&layout.root) {
                        crate::js_dom_bridge::apply_sticky_offsets_with_runner_scroll(
                            doc,
                            styles,
                            std::sync::Arc::make_mut(&mut layout.root),
                            vw,
                            vh,
                        );
                    }
                    // 阶段 3（布局读路径）：单节点 rect 提取替代 O(doc) 全量填表——
                    // hydration 写读抖动下单槽缓存摊销率≈0（实测 miss 摊销 <1%），
                    // 每 miss 只取查询节点 rect。svg 形状子元素布局盒为退化体（视觉
                    // 盒 = viewBox 合成覆盖，M2-S201）——祖先链含 svg 时保留全量路径。
                    let target = node_id_to_u64(node_id);
                    let mut cur = doc.get(node_id).and_then(|n| n.parent);
                    let mut inside_svg = false;
                    while let Some(pid) = cur {
                        match doc.get(pid) {
                            Some(pn) => {
                                if let zero_dom::NodeKind::Element(e) = &pn.kind
                                    && e.local_name() == "svg"
                                {
                                    inside_svg = true;
                                    break;
                                }
                                cur = pn.parent;
                            }
                            None => break,
                        }
                    }
                    let store = new_layout_rect_snapshot();
                    if inside_svg {
                        let _t = RTimer::start("hitfill");
                        let cache = crate::hit_test::HitTestCache::from_document(doc, &layout.root, styles);
                        cache.fill_layout_rect_snapshot(&store);
                    } else {
                        let _t = RTimer::start("singlerect");
                        if let Ok(mut map) = store.lock()
                            && let Some(r) = crate::hit_test::find_layout_rect_for_node(&layout.root, 0.0, 0.0, target)
                        {
                            map.insert(target, r);
                        }
                    }
                    store.lock().ok().map(|g| g.clone())
                },
            );
            *slot.borrow_mut() = Some((html.clone(), drain_gen, mlen, vw, vh, map?));
            slot.borrow().as_ref()?.5.get(&node_id_to_u64(node_id)).copied()
        })
    })
}

/// 无 script-runtime 变体（如 `cargo build -p zero-browser` 默认特性）：无 JS 侧样式写源，
/// mutation 队列 pending 尾恒空——纯 snapshot 旧行为即完整语义，与快路径逐字节一致。
/// 与 kill-switch-off 臂同款回落（避免引用 script-runtime 门控的 callbacks 模块状态）。
#[cfg(not(feature = "script-runtime"))]
pub fn make_effective_dom_rect_handler(
    dom_html: Arc<Mutex<String>>,
    _mutations: Arc<Mutex<Vec<crate::js_dom_bridge::DomMutation>>>,
    snapshot: LayoutRectSnapshot,
    handle_map: HandleSelectorMap,
    _viewport: Arc<Mutex<(u32, u32)>>,
) -> RectLookupHandler {
    make_dom_html_rect_handler(dom_html, snapshot, handle_map)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// handler 未注入 → lookup 永远 None（shim 回落零 rect，零回归）。
    #[test]
    fn test_no_handler_returns_none() {
        let bridge = RectBridge::new();
        assert_eq!(bridge.lookup("div"), None);
        assert_eq!(bridge.lookup(""), None);
    }

    /// 注入 handler 后命中身份返 rect、未命中返 None。
    #[test]
    fn test_handler_hit_and_miss() {
        let bridge = RectBridge::new();
        bridge.set_handler(Arc::new(|id: &str| {
            if id == "__n1" {
                Some((10.0, 20.0, 100.0, 50.0))
            } else {
                None
            }
        }));
        assert_eq!(bridge.lookup("__n1"), Some((10.0, 20.0, 100.0, 50.0)));
        assert_eq!(bridge.lookup("__n2"), None); // 未命中
    }

    /// 多次 set_handler：后注入者覆盖前者（layout 更新后换 handler）。
    #[test]
    fn test_set_handler_overrides() {
        let bridge = RectBridge::new();
        bridge.set_handler(Arc::new(|_| Some((1.0, 2.0, 3.0, 4.0))));
        assert_eq!(bridge.lookup("any"), Some((1.0, 2.0, 3.0, 4.0)));
        bridge.set_handler(Arc::new(|_| Some((9.0, 8.0, 7.0, 6.0))));
        assert_eq!(bridge.lookup("any"), Some((9.0, 8.0, 7.0, 6.0)));
    }

    /// handler 可读身份字符串内容（模拟 compound key：handle vs selector 分支）。
    #[test]
    fn test_handler_reads_identity() {
        let bridge = RectBridge::new();
        bridge.set_handler(Arc::new(|id: &str| {
            if let Some(n) = id.strip_prefix("__n") {
                let v: f32 = n.parse().unwrap_or(0.0);
                Some((0.0, 0.0, v, v))
            } else if id.starts_with("div") {
                Some((5.0, 5.0, 200.0, 100.0))
            } else {
                None
            }
        }));
        assert_eq!(bridge.lookup("__n42"), Some((0.0, 0.0, 42.0, 42.0)));
        assert_eq!(bridge.lookup("div.main"), Some((5.0, 5.0, 200.0, 100.0)));
        assert_eq!(bridge.lookup("span"), None);
    }

    /// 批量查询共享实现：`\u{1f}` 分隔身份串 → 同序 `"x,y,w,h"` 列表（miss 项空段）。
    /// 批量回调与单读回调共用同一 handler-cell（IO 批量预读面，见 `register_batch`）。
    #[test]
    fn test_rect_batch_string_hit_and_miss() {
        let bridge = RectBridge::new();
        bridge.set_handler(Arc::new(|id: &str| {
            if id == "__n1" {
                Some((10.0, 20.0, 100.0, 50.0))
            } else if id == "div.x" {
                Some((1.0, 2.0, 3.0, 4.0))
            } else {
                None
            }
        }));
        let out = rect_batch_string(&bridge.handler_cell, "__n1\u{1f}missing\u{1f}div.x");
        assert_eq!(
            out, "10,20,100,50\u{1f}\u{1f}1,2,3,4",
            "批量返同序列表，miss 项空段（shim 回落零 rect）"
        );
        // 空入参由回调臂拦截（register_batch 空串即返）；此处验证单 ident 直通。
        assert_eq!(rect_batch_string(&bridge.handler_cell, "div.x"), "1,2,3,4");
    }

    /// fill_layout_rect_snapshot：从 HitTestLayoutSnapshot 树填 NodeId→rect；无 node_id 的盒跳过。
    /// 键 = `node_id_to_u64(node_id)`（与 handler 查询同变换），非原始 ffi 整数。
    #[test]
    fn test_fill_layout_rect_snapshot() {
        use crate::hit_test::{HitTestLayoutSnapshot, node_id_from_u64, node_id_to_u64};
        let id1 = node_id_from_u64(1);
        let id2 = node_id_from_u64(2);
        let root = HitTestLayoutSnapshot {
            node_id: Some(id1),
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
            reported: None,
            children: vec![
                HitTestLayoutSnapshot {
                    node_id: Some(id2),
                    x: 10.0,
                    y: 20.0,
                    width: 100.0,
                    height: 50.0,
                    reported: None,
                    children: vec![],
                },
                HitTestLayoutSnapshot {
                    // 匿名盒：无 node_id，应跳过
                    node_id: None,
                    x: 5.0,
                    y: 5.0,
                    width: 5.0,
                    height: 5.0,
                    reported: None,
                    children: vec![],
                },
            ],
        };
        let snap = new_layout_rect_snapshot();
        fill_layout_rect_snapshot(&root, &snap);
        let map = snap.lock().unwrap();
        assert_eq!(map.len(), 2, "应有 2 个有 node_id 的节点（匿名盒跳过）");
        assert_eq!(map.get(&node_id_to_u64(id1)), Some(&(0.0, 0.0, 800.0, 600.0)));
        assert_eq!(map.get(&node_id_to_u64(id2)), Some(&(10.0, 20.0, 100.0, 50.0)));
        assert!(
            map.get(&node_id_to_u64(node_id_from_u64(999))).is_none(),
            "未填的 node_id 应缺席"
        );
    }

    /// slice13（CSS2 §10.6.2）：inline 盒 gBCR y/h 上报 = content area（主字体 A+D +
    /// padding/border，与 line-height 无关）。布局树 y/h 保持行盒几何（流 bookkeeping/
    /// 绘制不动，见 inline_finalization 记录处）；sync 记录 `inline_reported_rect`，
    /// rect 桥（gBCR 单一出口）据此填表。slice15（R4384）起命中面经 `hit_extent`
    /// 同消费上报值（快照 y/height 字段本身仍为行盒树几何，作子盒坐标累积锚，
    /// 上报值随 `reported` 字段单独携带）。
    /// 负控制：记录缺席（跨行 wrap / kill-switch `ZW_INLINE_CONTENT_AREA=0`）时回退
    /// 布局树行盒几何（旧行为）。
    /// https://www.w3.org/TR/CSS22/visudet.html#inline-non-replaced
    #[test]
    fn test_inline_reported_rect_flows_to_gcr_snapshot() {
        use crate::hit_test::HitTestCache;
        use zero_layout_engine::LayoutBox;

        let mut doc = zero_dom::Document::new();
        let container = doc.create_element("div");
        let span = doc.create_element("span");
        doc.append_child(container, span).unwrap();

        // 布局树：span y=0（行盒顶）h=23（行高）；上报记录 = content area（5, 15.132）。
        let layout = LayoutBox {
            node_id: Some(container),
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 23.0,
            children: vec![LayoutBox {
                inline_reported_rect: Some((5.0, 15.132)),
                node_id: Some(span),
                x: 0.0,
                y: 0.0,
                width: 26.0,
                height: 23.0,
                ..LayoutBox::default()
            }],
            ..LayoutBox::default()
        };
        let cache = HitTestCache::from_document(&doc, &layout, &HashMap::new());
        let snap = cache.snapshot();
        let span_snap = &snap.layout_root.children[0];
        // 快照 y/height = 行盒树几何（子盒坐标累积锚；命中面消费 reported，见 hit_extent）。
        assert_eq!(span_snap.y, 0.0, "快照 y = 布局树行盒几何");
        assert_eq!(span_snap.height, 23.0, "快照 h = 布局树行盒几何");
        assert_eq!(span_snap.x, 0.0, "x 无上报覆写 = 布局值");
        // 上报值单独携带（rect 桥 gBCR 与命中面同消费）。
        assert_eq!(span_snap.reported, Some((5.0, 15.132)), "上报值随 reported 字段走");

        // rect 桥填表：gBCR 读到的即上报值；无记录的盒（容器）= 行盒几何（负控制臂）。
        let rect_snap = new_layout_rect_snapshot();
        fill_layout_rect_snapshot(&snap.layout_root, &rect_snap);
        let map = rect_snap.lock().unwrap();
        assert_eq!(map.get(&node_id_to_u64(span)), Some(&(0.0, 5.0, 26.0, 15.132)));
        assert_eq!(
            map.get(&node_id_to_u64(container)),
            Some(&(0.0, 0.0, 200.0, 23.0)),
            "无 inline_reported_rect 记录的盒回退布局树几何"
        );
    }

    /// gBCR path (C) 的地基：同一 HTML 字符串两次 fresh `parse_html` 对同一 selector 返回相同 NodeId。
    ///
    /// 渲染管线每次 render 都 fresh-parse 同一 html 字符串（`pipeline_budget.rs:106/197`），
    /// js_worker 的 RectBridge handler 也 fresh-parse 它持有的 `dom_html`。两者 NodeId 必须一致，
    /// handler 才能用 `find_by_selector` 解析身份 → 查 NodeId-keyed snapshot。slotmap fresh-map
    /// 配合相同插入顺序 → 确定性 NodeId；本测试守护该不变量（若 dom crate 改动破坏确定性，
    /// gBCR 会静默回落零 rect）。
    #[test]
    fn test_node_id_determinism_across_fresh_parses() {
        use zero_dom::parse_html;
        let html = "<!DOCTYPE html><html><body>\
                    <div id='t' style='width:100px;height:50px'>hi</div>\
                    <span class='c'>x</span>\
                    </body></html>";
        let doc_a = parse_html(html);
        let doc_b = parse_html(html);
        for sel in ["#t", "span.c", "span", "div"] {
            let id_a = crate::js_dom_bridge::find_by_selector(&doc_a, sel)
                .unwrap_or_else(|| panic!("selector {sel} should match in doc_a"));
            let id_b = crate::js_dom_bridge::find_by_selector(&doc_b, sel)
                .unwrap_or_else(|| panic!("selector {sel} should match in doc_b"));
            assert_eq!(
                node_id_to_u64(id_a),
                node_id_to_u64(id_b),
                "NodeId for {sel} must be deterministic across fresh parses (gBCR path-C foundation)"
            );
        }
    }

    /// make_dom_html_rect_handler：identity(selector) → 解析 dom_html → NodeId → snapshot rect。
    /// 验证 handler 闭包逻辑（parse + find_by_selector + 缓存命中复用 + snapshot 查询 + 未命中 None）。
    #[test]
    fn test_make_dom_html_rect_handler_resolves_selector_to_rect() {
        use crate::js_dom_bridge::find_by_selector;
        use zero_dom::parse_html;
        let html = "<!DOCTYPE html><html><body>\
                    <div id='t' style='width:100px;height:50px'>hi</div>\
                    </body></html>";
        // snapshot 键 = 「同一 html fresh-parse」的 NodeId（模拟渲染管线填充）。
        let doc = parse_html(html);
        let id_t = find_by_selector(&doc, "#t").expect("#t");
        let snapshot = new_layout_rect_snapshot();
        snapshot
            .lock()
            .unwrap()
            .insert(node_id_to_u64(id_t), (10.0, 20.0, 100.0, 50.0));

        let dom_html = Arc::new(Mutex::new(html.to_string()));
        let handler = make_dom_html_rect_handler(dom_html, snapshot, new_handle_selector_map());

        assert_eq!(
            handler("#t"),
            Some((10.0, 20.0, 100.0, 50.0)),
            "selector identity → rect"
        );
        assert_eq!(
            handler("#nonexistent"),
            None,
            "未命中 selector → None（shim 回落零 rect）"
        );
        assert_eq!(handler("__n1"), None, "handle-identity 空 map 未命中 → None（零回落）");
    }

    /// thread-local Document 缓存：dom_html 变化时缓存失效重 parse（否则 gBCR 会查旧 Document 返错/漏）。
    /// 验证 html1→html2 切换后 handler 用新 Document 解析（#b 命中、#a 不再存在）。
    #[test]
    fn test_dom_html_rect_handler_cache_invalidates_on_html_change() {
        use crate::js_dom_bridge::find_by_selector;
        use zero_dom::parse_html;
        let snapshot = new_layout_rect_snapshot();
        let dom_html: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
        let handler =
            make_dom_html_rect_handler(Arc::clone(&dom_html), Arc::clone(&snapshot), new_handle_selector_map());

        // html1: <div id='a'>——首查询触发 parse + 缓存。
        let html1 = "<html><body><div id='a'>A</div></body></html>";
        *dom_html.lock().unwrap() = html1.to_string();
        // R358/R3243：测试模拟就地换代 → 同步 bump 宿主视图缓存代际。
        crate::js_dom_bridge::bump_dom_view_gen();
        let id_a = find_by_selector(&parse_html(html1), "#a").expect("#a in html1");
        snapshot
            .lock()
            .unwrap()
            .insert(node_id_to_u64(id_a), (1.0, 2.0, 3.0, 4.0));
        assert_eq!(handler("#a"), Some((1.0, 2.0, 3.0, 4.0)));

        // html2: <span id='b'>（结构不同）→ 缓存须失效重 parse。
        let html2 = "<html><body><span id='b'>B</span></body></html>";
        *dom_html.lock().unwrap() = html2.to_string();
        // R358/R3243：测试模拟就地换代 → 同步 bump 宿主视图缓存代际。
        crate::js_dom_bridge::bump_dom_view_gen();
        let id_b = find_by_selector(&parse_html(html2), "#b").expect("#b in html2");
        let mut snap = snapshot.lock().unwrap();
        snap.clear();
        snap.insert(node_id_to_u64(id_b), (5.0, 6.0, 7.0, 8.0));
        drop(snap);
        assert_eq!(handler("#b"), Some((5.0, 6.0, 7.0, 8.0)), "html 切换后新 selector 命中");
        // #a 在 html2 不存在 → None（证缓存已切到 html2 的 Document，非沿用 html1）。
        assert_eq!(handler("#a"), None, "旧 selector 在新 html 应不存在（缓存已失效）");
    }

    /// path A handle-identity：handle `__n1` → 查 handle_map 得 selector → 解析 dom_html → NodeId → rect。
    /// 验证 handle 分支（map 命中返真实 rect；未注册/未命中/空 map → None 零回落）。
    #[test]
    fn test_make_dom_html_rect_handler_resolves_handle_identity() {
        use crate::js_dom_bridge::find_by_selector;
        use zero_dom::parse_html;
        let html = "<!DOCTYPE html><html><body>\
                    <div id='host'><p id='dyn'>x</p></div>\
                    </body></html>";
        // 模拟「createElement+append+setId 后 apply 产出的 map」：__n1 → #dyn。
        // snapshot 键 = fresh-parse dom_html 中 #dyn 的 NodeId。
        let doc = parse_html(html);
        let id_dyn = find_by_selector(&doc, "#dyn").expect("#dyn");
        let snapshot = new_layout_rect_snapshot();
        snapshot
            .lock()
            .unwrap()
            .insert(node_id_to_u64(id_dyn), (30.0, 40.0, 100.0, 50.0));

        let dom_html = Arc::new(Mutex::new(html.to_string()));
        let handle_map = new_handle_selector_map();
        handle_map
            .lock()
            .unwrap()
            .insert("__n1".to_string(), "#dyn".to_string());
        let handler = make_dom_html_rect_handler(dom_html, snapshot, handle_map);

        // handle-identity 命中 → 经 #dyn 解析到真实 rect。
        assert_eq!(
            handler("__n1"),
            Some((30.0, 40.0, 100.0, 50.0)),
            "handle __n1 → map → #dyn → rect"
        );
        // selector-identity 仍直工作（同一元素）。
        assert_eq!(handler("#dyn"), Some((30.0, 40.0, 100.0, 50.0)));
        // 未注册的 handle → None（零回落）。
        assert_eq!(handler("__n999"), None, "未注册 handle → None");
    }

    /// path A：空 handle_map（如 browser in-process 未接线 population）→ 所有 handle 回落 None。
    #[test]
    fn test_make_dom_html_rect_handler_empty_map_handle_falls_back() {
        use crate::js_dom_bridge::find_by_selector;
        use zero_dom::parse_html;
        let html = "<html><body><div id='d'></div></body></html>";
        let doc = parse_html(html);
        let id_d = find_by_selector(&doc, "#d").expect("#d");
        let snapshot = new_layout_rect_snapshot();
        snapshot
            .lock()
            .unwrap()
            .insert(node_id_to_u64(id_d), (1.0, 2.0, 3.0, 4.0));
        let dom_html = Arc::new(Mutex::new(html.to_string()));
        // 空 map（browser 路径暂未 merge）→ handle-identity 全回落 None（= 旧行为，零回归）。
        let handler = make_dom_html_rect_handler(dom_html, snapshot, new_handle_selector_map());
        assert_eq!(handler("__n1"), None, "空 map → handle 回落 None");
        assert_eq!(handler("#d"), Some((1.0, 2.0, 3.0, 4.0)), "selector 路径不受影响");
    }

    /// fill_layout_rect_snapshot 二次填充：clear 后重填（render 更新后换新 rect）。
    #[test]
    fn test_fill_layout_rect_snapshot_clears_before_refill() {
        use crate::hit_test::{HitTestLayoutSnapshot, node_id_from_u64, node_id_to_u64};
        let snap = new_layout_rect_snapshot();
        let id1 = node_id_from_u64(1);
        let id2 = node_id_from_u64(2);
        // 首次填：node 1
        fill_layout_rect_snapshot(
            &HitTestLayoutSnapshot {
                node_id: Some(id1),
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0,
                reported: None,
                children: vec![],
            },
            &snap,
        );
        assert_eq!(snap.lock().unwrap().len(), 1);
        // 二次填：node 2（node 1 应被 clear 掉）
        fill_layout_rect_snapshot(
            &HitTestLayoutSnapshot {
                node_id: Some(id2),
                x: 5.0,
                y: 5.0,
                width: 50.0,
                height: 50.0,
                reported: None,
                children: vec![],
            },
            &snap,
        );
        let map = snap.lock().unwrap();
        assert_eq!(map.len(), 1, "二次填充前应 clear");
        assert!(map.get(&node_id_to_u64(id1)).is_none(), "旧 node_id 应被 clear");
        assert_eq!(map.get(&node_id_to_u64(id2)), Some(&(5.0, 5.0, 50.0, 50.0)));
    }

    /// 缺陷1（M3）：pending 样式写 → gBCR 反映新宽度（CSSOM View update style and layout
    /// steps）。写前 snapshot 持旧值（100），drain 后快路径持 renderer 新渲染值（44,51——
    /// 布局现算不会产出的标记值，证明走的是 snapshot 快路径而非布局）。
    /// https://drafts.csswg.org/cssom-view/#ref-for-getboundingclientrect
    #[test]
    fn test_effective_rect_handler_reflects_pending_style_write() {
        use crate::js_dom_bridge::DomMutation;
        let html = "<html><body><div id='box' style='width:100px;height:50px'></div></body></html>".to_string();
        let doc = zero_dom::parse_html(&html);
        let id_box = crate::js_dom_bridge::find_by_selector(&doc, "#box").expect("#box");
        let snapshot = new_layout_rect_snapshot();
        // renderer 渲染后的写前 rect（100 宽）。
        snapshot
            .lock()
            .unwrap()
            .insert(node_id_to_u64(id_box), (0.0, 0.0, 100.0, 50.0));

        let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![DomMutation::SetStyle {
            selector: "#box".to_string(),
            property: "width".to_string(),
            value: "33px".to_string(),
        }]));
        let handler = make_effective_dom_rect_handler(
            Arc::new(Mutex::new(html.clone())),
            Arc::clone(&mutations),
            Arc::clone(&snapshot),
            new_handle_selector_map(),
            Arc::new(Mutex::new((1280, 800))),
        );
        // pending：写后宽 33px（有效视图现算布局），高度不受写影响。
        let r = handler("#box").expect("pending gBCR 应命中");
        assert!(
            (r.2 - 33.0).abs() < 0.01,
            "pending 样式写应反映到 gBCR 宽度，实际 {}",
            r.2
        );
        assert!((r.3 - 50.0).abs() < 0.01, "高度不受宽度写影响，实际 {}", r.3);

        // drain 后（队列空，renderer 已按新 html 渲染）→ 快路径返回 snapshot 真值。
        mutations.lock().unwrap().clear();
        snapshot
            .lock()
            .unwrap()
            .insert(node_id_to_u64(id_box), (7.0, 9.0, 44.0, 51.0));
        let r = handler("#box").expect("drained gBCR 应命中");
        assert_eq!(r, (7.0, 9.0, 44.0, 51.0), "drained 后应走 snapshot 快路径（标记值）");
    }

    /// 缺陷1（M3）：pending 布局缓存键含视口——同代际视口变化须重算（width:50% 几何随
    /// 视口宽走，1280→800 宽度减半；tolerance 覆盖 UA body margin 0/8px 两口径）。
    #[test]
    fn test_effective_rect_handler_layout_follows_viewport() {
        use crate::js_dom_bridge::DomMutation;
        let html = "<html><body><div id='box' style='width:10px;height:10px'></div></body></html>".to_string();
        let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![DomMutation::SetStyle {
            selector: "#box".to_string(),
            property: "width".to_string(),
            value: "50%".to_string(),
        }]));
        let viewport: Arc<Mutex<(u32, u32)>> = Arc::new(Mutex::new((1280, 800)));
        let handler = make_effective_dom_rect_handler(
            Arc::new(Mutex::new(html)),
            Arc::clone(&mutations),
            new_layout_rect_snapshot(),
            new_handle_selector_map(),
            Arc::clone(&viewport),
        );
        let wide = handler("#box").expect("1280 gBCR 应命中").2;
        assert!(
            (600.0..650.0).contains(&wide),
            "width:50% 在 1280 视口应约 640（±body margin），实际 {wide}"
        );
        *viewport.lock().unwrap() = (800, 600);
        let narrow = handler("#box").expect("800 gBCR 应命中").2;
        assert!(
            (390.0..410.0).contains(&narrow),
            "视口换 800 后应重算约 400，实际 {narrow}"
        );
        // 50% 宽差 = 视口差之半：(1280-16)/2 − (800-16)/2 = 240（margin 常数项相消）。
        assert!(
            (wide - narrow - 240.0).abs() < 1.0,
            "50% 宽度应随视口精确缩放（{wide}−{narrow} 应为 240）"
        );
    }

    /// pending 视图 rect 表命中但目标元素无布局盒（display:none / display:contents）时，
    /// 必须直接返回零矩形而不是重算整棵布局；CSSOM View gBCR 对无盒元素返回全零矩形。
    /// https://drafts.csswg.org/cssom-view/#dom-element-getboundingclientrect
    #[test]
    fn test_effective_rect_handler_no_layout_box_returns_zero_without_recompute() {
        use crate::js_dom_bridge::DomMutation;
        let html = "<html><body>\
            <div id='box' style='width:100px;height:50px'></div>\
            <div id='hidden' style='display:none;width:80px;height:20px'></div>\
            <div id='contents' style='display:contents'><span id='inner' style='display:block;width:10px;height:10px'>x</span></div>\
            </body></html>"
            .to_string();
        let mutations: Arc<Mutex<Vec<DomMutation>>> = Arc::new(Mutex::new(vec![DomMutation::SetStyle {
            selector: "#box".to_string(),
            property: "width".to_string(),
            value: "33px".to_string(),
        }]));
        let handler = make_effective_dom_rect_handler(
            Arc::new(Mutex::new(html)),
            Arc::clone(&mutations),
            new_layout_rect_snapshot(),
            new_handle_selector_map(),
            Arc::new(Mutex::new((1280, 800))),
        );
        let box_rect = handler("#box").expect("有布局盒目标应命中 pending 视图");
        assert!(
            (box_rect.2 - 33.0).abs() < 0.01,
            "pending 宽度应为 33，实际 {}",
            box_rect.2
        );
        for selector in ["#hidden", "#contents"] {
            assert_eq!(
                handler(selector),
                Some((0.0, 0.0, 0.0, 0.0)),
                "{selector} 无布局盒应直接返回零矩形（禁止回落重算整棵布局）"
            );
            assert_eq!(
                handler(selector),
                Some((0.0, 0.0, 0.0, 0.0)),
                "{selector} 重复读取仍应为零矩形"
            );
        }
        let inner_rect = handler("#inner").expect("display:contents 后代布局盒应命中");
        assert!(
            (inner_rect.2 - 10.0).abs() < 0.01,
            "后代布局盒宽度应为 10，实际 {}",
            inner_rect.2
        );
    }
}
